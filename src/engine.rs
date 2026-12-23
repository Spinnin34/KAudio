use std::{
    collections::{BTreeMap, HashMap, HashSet},
    path::{Path, PathBuf},
    sync::{Arc, Mutex, mpsc},
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use anyhow::Result;

use crate::{
    audio::{Audio, Outputs, Session},
    boost::{BoostStatus, Bridge},
    config::{Config, Ledger, matches, patterns},
    dsp::{SILENCE_DB, db},
    media::Service,
    mix::{Gain, OutputMix, Role, relative_gain},
    platform::Apartment,
};

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub enum Mode {
    #[default]
    Monitor,
    Simulate,
    Active,
}

#[derive(Clone, PartialEq)]
pub struct Channel {
    /// Nombre del ejecutable. Es la clave con la que se guardan sus ajustes.
    pub name: Arc<str>,
    pub title: Arc<str>,
    pub path: Option<Arc<Path>>,
    pub game: bool,
    /// Juego que no cede volumen a otras aplicaciones.
    pub protected: bool,
    /// Volumen elegido a mano: KAudio no lo nivela.
    pub manual: bool,
    pub peak_db: f32,
    pub gain_db: f32,
    pub volume: f32,
    /// Volumen elegido por la persona, antes de los ajustes de KAudio.
    pub base: f32,
    /// Su tope está bajando el volumen elegido.
    pub capped: bool,
    /// Callada porque otra aplicación suena sola.
    pub hushed: bool,
    pub included: bool,
    pub settling: bool,
    pub ducked: bool,
    pub focus_name: Option<Arc<str>>,
    pub peak_limited: bool,
    pub crowded: bool,
    pub role: Role,
    pub muted: bool,
    pub sessions: usize,
}

impl Channel {
    fn view_changed(&self, other: &Self) -> bool {
        self.name != other.name
            || (self.peak_db * 2.0).round() != (other.peak_db * 2.0).round()
            || (self.gain_db * 2.0).round() != (other.gain_db * 2.0).round()
            || (self.volume * 100.0).round() != (other.volume * 100.0).round()
            || (self.base * 100.0).round() != (other.base * 100.0).round()
            || self.capped != other.capped
            || self.hushed != other.hushed
            || self.included != other.included
            || self.settling != other.settling
            || self.ducked != other.ducked
            || self.focus_name != other.focus_name
            || self.peak_limited != other.peak_limited
            || self.crowded != other.crowded
            || self.role != other.role
            || self.muted != other.muted
            || self.manual != other.manual
            || self.protected != other.protected
            || self.sessions != other.sessions
    }
}

#[derive(Clone, Default)]
pub struct Snapshot {
    pub output: String,
    pub output_count: usize,
    pub output_volume: Option<f32>,
    pub output_error: Option<String>,
    pub active_priority: Option<Role>,
    pub channels: Vec<Channel>,
    /// Aplicación que suena sola.
    pub solo: Option<Arc<str>>,
    pub priority: String,
    pub boost: BoostStatus,
    pub error: Option<String>,
    pub revision: u64,
}

impl Snapshot {
    pub fn view_changed(&self, other: &Self, show_master_meters: bool) -> bool {
        self.channels.len() != other.channels.len()
            || self
                .channels
                .iter()
                .zip(&other.channels)
                .any(|(a, b)| a.view_changed(b))
            || self.solo != other.solo
            || self.output != other.output
            || self.output_count != other.output_count
            || self.output_volume != other.output_volume
            || self.output_error != other.output_error
            || self.priority != other.priority
            || self.active_priority != other.active_priority
            || self.boost.running != other.boost.running
            || self.boost.error != other.boost.error
            || self.boost.destination_name != other.boost.destination_name
            || (show_master_meters && self.boost != other.boost)
            || self.error != other.error
            || (self.revision == 0) != (other.revision == 0)
    }

    pub fn peak(&self) -> f32 {
        self.channels
            .iter()
            .map(|channel| channel.peak_db)
            .fold(SILENCE_DB, f32::max)
    }
}

pub(crate) enum Command {
    Apply(Box<Config>, Mode),
    /// Windows ha creado una sesión o ha cambiado un dispositivo.
    Refresh,
    /// Vuelve a nivelar una aplicación con volumen manual.
    Resume(Arc<str>),
    Volume(Arc<str>, f32),
    Mute(Arc<str>, bool),
    /// Los atajos parten del estado del motor: con la ventana oculta la vista va retrasada.
    Nudge(Arc<str>, f32),
    ToggleMute(Arc<str>),
    ToggleSolo(Arc<str>),
    Solo(Option<Arc<str>>),
    Visible(bool),
    Compare(bool),
    Stop,
}

pub struct Engine {
    send: mpsc::Sender<Command>,
    state: Arc<Mutex<Arc<Snapshot>>>,
    thread: Option<JoinHandle<()>>,
}

impl Engine {
    /// `volumes` guarda los volúmenes originales para recuperarlos tras un cierre inesperado.
    pub fn start(
        config: Config,
        mode: Mode,
        visible: bool,
        volumes: Option<PathBuf>,
    ) -> Result<Self> {
        let (send, commands) = mpsc::channel();
        let state = Arc::new(Mutex::new(Arc::new(Snapshot::default())));
        let output = state.clone();
        let wake = send.clone();
        let thread = thread::Builder::new()
            .name("kaudio-core-audio".into())
            .spawn(move || {
                if let Err(error) =
                    Worker::run(config, mode, visible, volumes, wake, commands, &output)
                {
                    Arc::make_mut(&mut output.lock().expect("estado de audio")).error =
                        Some(format!("{error:#}"));
                }
            })?;
        Ok(Self {
            send,
            state,
            thread: Some(thread),
        })
    }

    pub fn apply(&self, config: &Config, mode: Mode) {
        let _ = self
            .send
            .send(Command::Apply(Box::new(config.clone()), mode));
    }

    pub fn visible(&self, visible: bool) {
        let _ = self.send.send(Command::Visible(visible));
    }

    pub fn compare(&self, enabled: bool) {
        let _ = self.send.send(Command::Compare(enabled));
    }

    pub fn resume(&self, name: Arc<str>) {
        let _ = self.send.send(Command::Resume(name));
    }

    /// Cambia el volumen de una aplicación. Con la nivelación activa pasa a ser manual.
    pub fn volume(&self, name: Arc<str>, volume: f32) {
        let _ = self.send.send(Command::Volume(name, volume));
    }

    pub fn mute(&self, name: Arc<str>, muted: bool) {
        let _ = self.send.send(Command::Mute(name, muted));
    }

    /// Sube o baja el volumen de una aplicación desde el que tenga ahora.
    pub fn nudge(&self, name: Arc<str>, step: f32) {
        let _ = self.send.send(Command::Nudge(name, step));
    }

    pub fn toggle_mute(&self, name: Arc<str>) {
        let _ = self.send.send(Command::ToggleMute(name));
    }

    /// Deja sonar solo esta aplicación. Si ya había una sola, vuelven todas.
    pub fn toggle_solo(&self, name: Arc<str>) {
        let _ = self.send.send(Command::ToggleSolo(name));
    }

    /// Deja sonar solo una aplicación. Con `None` vuelven todas.
    pub fn solo(&self, name: Option<Arc<str>>) {
        let _ = self.send.send(Command::Solo(name));
    }

    pub fn snapshot(&self) -> Snapshot {
        self.view().as_ref().clone()
    }

    pub fn view(&self) -> Arc<Snapshot> {
        self.state.lock().expect("estado de audio").clone()
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        let _ = self.send.send(Command::Stop);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

struct Worker {
    config: Config,
    mode: Mode,
    visible: bool,
    mixes: HashMap<Arc<str>, OutputMix>,
    output_status_at: Instant,
    output_volume: Option<f32>,
    output_error: Option<String>,
    voice: Vec<String>,
    music: Vec<String>,
    sessions: HashMap<String, Session>,
    ledger: Ledger,
    /// Sesiones silenciadas por «solo», para devolverles el sonido tras un cierre inesperado.
    silenced: Ledger,
    solo: Option<Arc<str>>,
    /// Aplicaciones cuyo volumen se eligió en KAudio. Se recuerda al pausar y al reabrirse la sesión.
    manual: HashSet<Arc<str>>,
    media: Option<Service>,
    retiring_media: Vec<Service>,
    bridge: Option<Bridge>,
    bridge_config: Option<Config>,
    boost_error: Option<String>,
    media_error: Option<String>,
    revision: u64,
}

impl Worker {
    fn new(config: Config, mode: Mode, visible: bool, ledger: Ledger, silenced: Ledger) -> Self {
        let mut worker = Self {
            mixes: HashMap::new(),
            output_status_at: Instant::now(),
            output_volume: None,
            output_error: None,
            voice: vec![],
            music: vec![],
            sessions: HashMap::new(),
            ledger,
            silenced,
            solo: None,
            manual: HashSet::new(),
            media: None,
            retiring_media: vec![],
            bridge: None,
            bridge_config: None,
            boost_error: None,
            media_error: None,
            config,
            mode,
            visible,
            revision: 0,
        };
        worker.configure();
        worker
    }

    fn run(
        config: Config,
        mode: Mode,
        visible: bool,
        volumes: Option<PathBuf>,
        wake: mpsc::Sender<Command>,
        commands: mpsc::Receiver<Command>,
        state: &Mutex<Arc<Snapshot>>,
    ) -> Result<()> {
        let _apartment = Apartment::open()?;
        let audio = Audio::open_watched(wake)?;
        let silenced = volumes
            .as_ref()
            .map(|path| path.with_extension("muted.json"));
        let mut worker = Self::new(
            config,
            mode,
            visible,
            Ledger::open(volumes),
            Ledger::open(silenced),
        );
        let mut next_tick = Instant::now();
        let mut next_refresh = next_tick;
        let mut next_publish = next_tick;
        let mut last_tick = next_tick;
        let mut outputs = Outputs::default();
        let mut error = None;

        loop {
            let now = Instant::now();
            if now >= next_tick {
                if now >= next_refresh {
                    error = worker
                        .refresh(&audio, &mut outputs)
                        .err()
                        .map(|error| format!("{error:#}"));
                    // Los avisos de Windows adelantan esta revisión cuando hay cambios.
                    next_refresh = now
                        + if error.is_some() {
                            Duration::from_secs(1)
                        } else {
                            millis(worker.config.refresh_interval_ms)
                        };
                }
                let publish = now >= next_publish;
                let elapsed_ms = now.duration_since(last_tick).as_secs_f32() * 1000.0;
                last_tick = now;
                if let Some(snapshot) = worker.tick(
                    now,
                    elapsed_ms.min(300.0),
                    publish,
                    &outputs,
                    error.as_deref(),
                ) {
                    *state.lock().expect("estado de audio") = Arc::new(snapshot);
                    next_publish = now + worker.publish_interval();
                }
                worker.ledger.flush();
                worker.silenced.flush();
                next_tick = now + worker.poll_interval(now);
            }

            let mut command =
                commands.recv_timeout(next_tick.saturating_duration_since(Instant::now()));
            // Un cambio de dispositivo produce muchos avisos seguidos: se atienden juntos.
            while let Ok(next) = command {
                match next {
                    Command::Refresh => {
                        // La sesión nueva tarda un instante en aparecer en la lista.
                        let soon = Instant::now() + Duration::from_millis(60);
                        next_refresh = next_refresh.min(soon);
                        next_tick = next_tick.min(soon);
                        next_publish = next_publish.min(soon);
                    }
                    Command::Apply(config, mode) => {
                        worker.apply(*config, mode);
                        next_tick = Instant::now();
                        next_publish = next_tick;
                    }
                    Command::Visible(visible) => {
                        worker.visible = visible;
                        next_tick = Instant::now();
                        next_publish = next_tick;
                    }
                    Command::Compare(enabled) => {
                        if worker.mode == Mode::Active
                            && let Some(bridge) = &worker.bridge
                        {
                            bridge.compare(enabled);
                        }
                    }
                    Command::Resume(name) => {
                        worker.manual.remove(&*name.to_lowercase());
                        for session in worker.sessions.values_mut() {
                            if session.is(&name) {
                                session.mix.manual = false;
                            }
                        }
                        next_publish = Instant::now();
                    }
                    Command::Volume(name, volume) => {
                        worker.set_volume(&name, volume);
                        next_tick = Instant::now();
                        next_publish = next_tick;
                    }
                    Command::Mute(name, muted) => {
                        worker.set_muted(&name, muted);
                        next_tick = Instant::now();
                        next_publish = next_tick;
                    }
                    Command::Nudge(name, step) => {
                        worker.nudge(&name, step);
                        next_tick = Instant::now();
                        next_publish = next_tick;
                    }
                    Command::ToggleMute(name) => {
                        worker.toggle_mute(&name);
                        next_tick = Instant::now();
                        next_publish = next_tick;
                    }
                    Command::ToggleSolo(name) => {
                        worker.toggle_solo(name);
                        next_tick = Instant::now();
                        next_publish = next_tick;
                    }
                    Command::Solo(name) => {
                        worker.set_solo(name);
                        next_tick = Instant::now();
                        next_publish = next_tick;
                    }
                    Command::Stop => return Ok(()),
                }
                command = commands.try_recv().map_err(|error| match error {
                    mpsc::TryRecvError::Empty => mpsc::RecvTimeoutError::Timeout,
                    mpsc::TryRecvError::Disconnected => mpsc::RecvTimeoutError::Disconnected,
                });
            }
            if matches!(command, Err(mpsc::RecvTimeoutError::Disconnected)) {
                return Ok(());
            }
        }
    }

    fn refresh(&mut self, audio: &Audio, outputs: &mut Outputs) -> Result<()> {
        let result = audio.refresh(outputs, &mut self.sessions, &mut self.ledger);
        if self.mode != Mode::Active && self.config.restore_on_exit {
            // Un cierre inesperado pudo dejar volúmenes reducidos: se devuelven ya.
            for session in self.sessions.values_mut() {
                session.release(&mut self.ledger);
            }
        }
        for session in self.sessions.values_mut() {
            session.mix.manual |= self.manual.contains(&session.app.lower);
        }
        self.sync_solo();
        result
    }

    fn set_volume(&mut self, name: &str, volume: f32) {
        let lower = name.to_lowercase();
        let active = self.mode == Mode::Active;
        let cap = self.config.cap(&lower).filter(|_| active);
        let manual = active && self.config.manages(name);
        if manual {
            self.manual.insert(lower.into());
        }
        for session in self.sessions.values_mut().filter(|s| s.is(name)) {
            session.set_volume(volume, cap, &mut self.ledger);
            session.mix.manual |= manual;
        }
    }

    fn present(&self, name: &str) -> impl Iterator<Item = &Session> {
        self.sessions
            .values()
            .filter(move |session| session.present && session.is(name))
    }

    fn nudge(&mut self, name: &str, step: f32) {
        let cap = self
            .config
            .cap(&name.to_lowercase())
            .filter(|_| self.mode == Mode::Active);
        if let Some(volume) = self
            .present(name)
            .map(|session| session.base(cap))
            .reduce(f32::max)
        {
            self.set_volume(name, (volume + step).clamp(0.0, cap.unwrap_or(1.0)));
        }
    }

    fn toggle_mute(&mut self, name: &str) {
        let audible = self.present(name).any(|session| !session.is_muted);
        self.set_muted(name, audible);
    }

    fn toggle_solo(&mut self, name: Arc<str>) {
        if self.solo.is_some() {
            self.set_solo(None);
        } else if self.present(&name).next().is_some() {
            self.set_solo(Some(name));
        }
    }

    fn set_muted(&mut self, name: &str, muted: bool) {
        // Devolver el sonido a una aplicación callada por «solo» termina el modo.
        if !muted
            && self
                .solo
                .as_ref()
                .is_some_and(|solo| !solo.eq_ignore_ascii_case(name))
        {
            self.set_solo(None);
        }
        for session in self.sessions.values_mut().filter(|s| s.is(name)) {
            session.set_muted(muted, &mut self.silenced);
        }
    }

    fn set_solo(&mut self, name: Option<Arc<str>>) {
        self.solo = name;
        self.sync_solo();
        if let Some(solo) = &self.solo {
            for session in self.sessions.values_mut().filter(|s| s.is(solo)) {
                session.set_muted(false, &mut self.silenced);
            }
        }
    }

    /// Aplica «solo» a las sesiones nuevas y lo termina si su aplicación se cierra.
    fn sync_solo(&mut self) {
        if let Some(solo) = &self.solo
            && !self.sessions.values().any(|s| s.present && s.is(solo))
        {
            self.solo = None;
        }
        for session in self.sessions.values_mut() {
            session.adopt_hush(&self.silenced);
        }
        for session in self.sessions.values_mut() {
            match &self.solo {
                Some(solo) if !session.is(solo) => session.hush(&mut self.silenced),
                _ if session.hushed => session.set_muted(false, &mut self.silenced),
                _ => {}
            }
        }
    }

    fn poll_interval(&self, now: Instant) -> Duration {
        let audible = || {
            self.sessions
                .values()
                .any(|session| session.present && session.active(now))
        };
        millis(match (self.mode, self.visible) {
            (Mode::Monitor, false) => 5000.0,
            (Mode::Monitor, true) => self.config.poll_interval_ms.max(80.0),
            _ if audible() => self.config.poll_interval_ms,
            _ => self.config.poll_interval_ms.max(200.0),
        })
    }

    fn publish_interval(&self) -> Duration {
        Duration::from_millis(if self.visible { 75 } else { 5000 })
    }

    fn apply(&mut self, config: Config, mode: Mode) {
        let scope_changed = config.include_only != self.config.include_only
            || config.exclude != self.config.exclude;
        if mode != self.mode || scope_changed {
            for session in self.sessions.values_mut() {
                let excluded = !config.manages(&session.app.exe);
                if mode != self.mode || excluded {
                    if excluded || mode == Mode::Simulate || self.config.restore_on_exit {
                        session.release(&mut self.ledger);
                    } else if self.mode == Mode::Active {
                        session.relinquish(&mut self.ledger);
                    }
                    session.mix = Default::default();
                    session.mix.manual = self.manual.contains(&session.app.lower);
                }
            }
        }
        if mode != self.mode
            || scope_changed
            || config.app_priorities != self.config.app_priorities
            || config.priorities_enabled != self.config.priorities_enabled
        {
            self.mixes.clear();
        }
        let leaving_active = self.mode == Mode::Active && mode != Mode::Active;
        if leaving_active || !config.autopause_enabled {
            if let Some(media) = self.media.take() {
                media.request_stop();
                self.retiring_media.push(media);
            }
        } else if let Some(media) = &self.media {
            media.configure(&config);
        }
        let route_wanted = config.boost_enabled
            && (mode == Mode::Active || mode == Mode::Monitor && config.keep_output_on_pause);
        if !route_wanted || !config.same_boost(&self.config) {
            self.bridge = None;
            self.bridge_config = None;
            self.boost_error = None;
        }
        if self.config.output_limit_percent != config.output_limit_percent
            || mode != self.mode
            || !config.same_boost(&self.config)
        {
            self.output_status_at = Instant::now();
        }
        if mode != self.mode
            && let Some(bridge) = &self.bridge
        {
            bridge.compare(mode != Mode::Active);
        }
        self.config = config;
        self.mode = mode;
        self.configure();
    }

    fn configure(&mut self) {
        self.voice = self.config.voice_patterns();
        self.music = patterns(&self.config.autopause_music);
        if self.config.boost_enabled
            && (self.mode == Mode::Active
                || self.mode == Mode::Monitor && self.config.keep_output_on_pause)
            && self.bridge_config.is_none()
        {
            self.bridge_config = Some(self.config.clone());
            match Bridge::start_in_mode(&self.config, self.mode != Mode::Active) {
                Ok(bridge) => self.bridge = Some(bridge),
                Err(error) => self.boost_error = Some(format!("{error:#}")),
            }
        }
        if self.mode != Mode::Active {
            self.media_error = None;
            return;
        }
        if self.config.autopause_enabled && self.media.is_none() && self.retiring_media.is_empty() {
            match Service::start(&self.config) {
                Ok(service) => {
                    self.media = Some(service);
                    self.media_error = None;
                }
                Err(error) => self.media_error = Some(format!("{error:#}")),
            }
        } else if !self.config.autopause_enabled {
            self.media_error = None;
        }
    }

    fn tick(
        &mut self,
        now: Instant,
        elapsed: f32,
        publish: bool,
        outputs: &Outputs,
        error: Option<&str>,
    ) -> Option<Snapshot> {
        if !self.retiring_media.is_empty() {
            self.retiring_media.retain(|service| !service.is_finished());
            if self.retiring_media.is_empty() {
                self.configure();
            }
        }
        let media = self.media.as_ref().map(Service::status).unwrap_or_default();
        if now >= self.output_status_at {
            let output = (self.config.boost_enabled
                && !self.config.boost_output_device.trim().is_empty())
            .then_some(self.config.boost_output_device.trim());
            let output2 = (self.config.boost_enabled
                && !self.config.boost_output_device2.trim().is_empty())
            .then_some(self.config.boost_output_device2.trim());
            (self.output_volume, self.output_error) = match self.config.output_limit_percent {
                Some(limit) if self.mode == Mode::Active => {
                    match outputs.limit(limit, output, output2) {
                        Ok(value) => (Some(value), None),
                        Err(error) => (None, Some(format!("{error:#}"))),
                    }
                }
                _ => (None, None),
            };
            self.output_status_at = now + Duration::from_millis(1000);
        }
        self.mixes.values_mut().for_each(OutputMix::begin);
        for session in self.sessions.values_mut().filter(|session| session.present) {
            let included = self.config.manages(&session.app.exe);
            if !publish && (self.mode == Mode::Monitor || !included) {
                continue;
            }
            session.sample(now, self.visible);
            if self.mode == Mode::Monitor || !included {
                continue;
            }
            let measured = if session.is_muted {
                SILENCE_DB
            } else {
                session.peak_db
            };
            let baseline = session.base(self.config.cap(&session.app.lower));
            let signal_db = measured + db(baseline);
            session.mix.game = self.config.protect_games && session.app.game;
            let planned_db = session
                .mix
                .prepare(&self.config, measured, baseline, elapsed);
            if session.is_muted {
                continue;
            }
            let output = match self.mixes.get_mut(&session.endpoint) {
                Some(output) => output,
                None => self.mixes.entry(session.endpoint.clone()).or_default(),
            };
            output.observe(
                &session.app.lower,
                self.config.role(&session.app.lower),
                signal_db,
                planned_db,
            );
            if signal_db >= self.config.autopause_voice_gate_db
                && let Some(service) = &self.media
                && matches(&session.app.lower, &self.voice)
                && !matches(&session.app.lower, &self.music)
            {
                service.voice(&session.app.title, now);
            }
        }
        let mut active_priority = None;
        self.mixes.retain(|_, output| {
            output.update(elapsed, &self.config);
            active_priority = active_priority.max(output.active_priority);
            !output.empty()
        });
        let mut rows = BTreeMap::<Arc<str>, Channel>::new();
        let titles: HashMap<Arc<str>, Arc<str>> = if publish {
            self.sessions
                .values()
                .map(|session| (session.app.lower.clone(), session.app.title.clone()))
                .collect()
        } else {
            HashMap::new()
        };
        for session in self.sessions.values_mut().filter(|session| session.present) {
            let included = self.config.manages(&session.app.exe);
            let role = self.config.role(&session.app.lower);
            let working = included && self.mode != Mode::Monitor;
            let protected = session.app.game
                && self.config.protect_games
                && !self.config.has_manual_role(&session.app.lower);
            // En pausa KAudio no toca ningún volumen, tampoco por el tope.
            let cap = self
                .config
                .cap(&session.app.lower)
                .filter(|_| self.mode != Mode::Monitor);
            let mut gain_db = 0.0;
            let mut settling = false;
            let mut ducked = false;
            let mut peak_limited = false;
            let mut crowded = false;
            let mut priority_reason = false;
            if working {
                let (role_duck, density) = self
                    .mixes
                    .get(&session.endpoint)
                    .filter(|_| !protected)
                    .map_or((0.0, 0.0), |output| {
                        output.adjustments(&session.app.lower, &self.config)
                    });
                let media_duck = if media.duck && matches(&session.app.lower, &self.music) {
                    self.config
                        .autopause_duck_db
                        .max(self.config.priority_duck_db)
                } else {
                    0.0
                };
                let gain =
                    session
                        .mix
                        .finish(&self.config, role_duck.min(media_duck), density, elapsed);
                if self.mode == Mode::Active {
                    session.apply(gain, cap, now, &mut self.ledger);
                }
                if publish {
                    let baseline = session.baseline();
                    gain_db = relative_gain(
                        baseline,
                        if self.mode == Mode::Simulate {
                            gain.target(session.base(cap))
                        } else {
                            session.observed
                        },
                    );
                    settling = gain.settling;
                    peak_limited = gain.limits_peak();
                    ducked = !peak_limited && gain.ducking;
                    priority_reason = role_duck <= media_duck && role_duck < 0.0;
                    crowded = !peak_limited && gain.crowded;
                }
            } else if !included {
                // El tope también vale para una aplicación que no se nivela.
                if cap.is_some() && self.mode == Mode::Active {
                    session.apply(Gain::default(), cap, now, &mut self.ledger);
                } else {
                    session.release(&mut self.ledger);
                }
            }
            if !publish {
                continue;
            }
            let row = Channel {
                name: session.app.exe.clone(),
                title: session.app.title.clone(),
                path: session.app.path.clone(),
                game: session.app.game,
                protected,
                manual: session.mix.manual,
                peak_db: session.peak_db,
                gain_db,
                volume: session.observed,
                base: session.base(cap),
                capped: cap.is_some_and(|cap| session.baseline() > cap),
                hushed: session.hushed,
                included,
                settling,
                ducked,
                focus_name: if ducked && priority_reason {
                    self.mixes
                        .get(&session.endpoint)
                        .and_then(|m| m.focus_name())
                        .and_then(|name| titles.get(name).cloned())
                } else {
                    None
                },
                peak_limited,
                crowded,
                role,
                muted: session.is_muted,
                sessions: 1,
            };
            rows.entry(session.app.lower.clone())
                .and_modify(|previous| {
                    let count = previous.sessions + 1;
                    let limited = previous.peak_limited || row.peak_limited;
                    let ducked = previous.ducked || row.ducked;
                    let crowded = previous.crowded || row.crowded;
                    let manual = previous.manual || row.manual;
                    if row.peak_db > previous.peak_db {
                        *previous = row.clone();
                    }
                    previous.sessions = count;
                    previous.peak_limited = limited;
                    previous.ducked = ducked;
                    previous.crowded = crowded;
                    previous.manual = manual;
                })
                .or_insert(row);
        }
        if !publish {
            return None;
        }
        self.revision += 1;
        let mut boost = self.bridge.as_ref().map(Bridge::status).unwrap_or_default();
        if let Some(error) = &self.boost_error {
            boost.error = Some(error.clone());
        }
        Some(Snapshot {
            output: outputs.default_name().to_owned(),
            output_count: outputs.count(),
            output_volume: self.output_volume,
            output_error: self.output_error.clone(),
            active_priority,
            channels: rows.into_values().collect(),
            solo: self.solo.clone(),
            priority: self.media_error.clone().unwrap_or(media.label),
            boost,
            error: error.map(str::to_owned),
            revision: self.revision,
        })
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        // «Solo» es temporal: al salir vuelven a sonar todas.
        self.solo = None;
        self.sync_solo();
        self.silenced.flush();
        if self.config.restore_on_exit {
            for session in self.sessions.values_mut() {
                session.release(&mut self.ledger);
            }
        }
        self.ledger.flush();
    }
}

fn millis(millis: f32) -> Duration {
    Duration::from_secs_f32(millis / 1000.0)
}

pub fn observe(config: &Config) -> Result<Snapshot> {
    let _apartment = Apartment::open()?;
    let audio = Audio::open()?;
    let mut monitor = config.clone();
    monitor.keep_output_on_pause = false;
    let mut worker = Worker::new(
        monitor,
        Mode::Monitor,
        true,
        Ledger::default(),
        Ledger::default(),
    );
    let mut outputs = Outputs::default();
    worker.refresh(&audio, &mut outputs)?;
    Ok(worker
        .tick(Instant::now(), 0.0, true, &outputs, None)
        .expect("observación publicada"))
}
