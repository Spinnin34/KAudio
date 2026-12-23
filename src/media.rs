use std::{
    collections::{HashMap, HashSet},
    sync::{Arc, Mutex, mpsc},
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use anyhow::{Result, bail};
use windows::{
    Media::Control::{
        GlobalSystemMediaTransportControlsSession as Session,
        GlobalSystemMediaTransportControlsSessionManager as Manager,
        GlobalSystemMediaTransportControlsSessionPlaybackStatus as Playback,
    },
    Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize},
};
use windows_future::{AsyncStatus, IAsyncOperation};

use crate::config::{Config, Response, matches, patterns};

struct Runtime;
impl Runtime {
    fn open() -> Result<Self> {
        unsafe {
            RoInitialize(RO_INIT_MULTITHREADED)?;
        }
        Ok(Self)
    }
}
impl Drop for Runtime {
    fn drop(&mut self) {
        unsafe { RoUninitialize() };
    }
}

fn finish<T: windows::core::RuntimeType + 'static>(operation: IAsyncOperation<T>) -> Result<T> {
    let start = Instant::now();
    while operation.Status()? == AsyncStatus::Started {
        if start.elapsed() >= Duration::from_millis(800) {
            let _ = operation.Cancel();
            bail!("Windows tardó demasiado en responder al control multimedia.");
        }
        thread::sleep(Duration::from_millis(12));
    }
    Ok(operation.GetResults()?)
}

struct MediaSession {
    raw: Session,
    id: String,
    lower: String,
    state: Playback,
    can_pause: bool,
}

fn sessions(manager: &Manager) -> Result<Vec<MediaSession>> {
    let collection = manager.GetSessions()?;
    let mut sessions = Vec::new();
    for index in 0..collection.Size()? {
        let item = (|| -> Result<MediaSession> {
            let raw = collection.GetAt(index)?;
            let id = raw.SourceAppUserModelId()?.to_string();
            let playback = raw.GetPlaybackInfo()?;
            let state = playback.PlaybackStatus()?;
            let can_pause = playback.Controls()?.IsPauseEnabled()?;
            Ok(MediaSession {
                raw,
                lower: id.to_lowercase(),
                id,
                state,
                can_pause,
            })
        })();
        if let Ok(item) = item {
            sessions.push(item);
        }
    }
    Ok(sessions)
}

pub fn list() -> Result<Vec<(String, String)>> {
    let _runtime = Runtime::open()?;
    let manager = finish(Manager::RequestAsync()?)?;
    Ok(sessions(&manager)?
        .into_iter()
        .map(|item| {
            let label = match item.state {
                Playback::Closed => "Cerrada",
                Playback::Opened => "Abierta",
                Playback::Changing => "Cambiando",
                Playback::Stopped => "Detenida",
                Playback::Playing => "Reproduciendo",
                Playback::Paused => "En pausa",
                _ => "Desconocido",
            };
            (item.id, label.to_owned())
        })
        .collect())
}

#[derive(Default)]
struct Debounce {
    on: bool,
    started: Option<Instant>,
    stopped: Option<Instant>,
    label: String,
}

impl Debounce {
    fn update(&mut self, signal: Option<&str>, now: Instant, config: &Config) {
        if let Some(label) = signal {
            self.stopped = None;
            let since = *self.started.get_or_insert(now);
            if now.duration_since(since).as_secs_f32() >= config.autopause_trigger_min_s {
                self.on = true;
                if self.label != label {
                    self.label = label.to_owned();
                }
            }
        } else {
            self.started = None;
            if self.on
                && now
                    .duration_since(*self.stopped.get_or_insert(now))
                    .as_secs_f32()
                    >= config.autopause_resume_delay_s
            {
                self.on = false;
            }
        }
    }
}

#[derive(Default)]
struct Priority {
    video: Debounce,
    voice: Debounce,
    response: Option<(bool, Response)>,
    paused: HashMap<String, (Session, Instant)>,
    retry_at: HashMap<String, Instant>,
    overridden: HashSet<String>,
}

impl Priority {
    fn release(&mut self) {
        for (_, (session, _)) in self.paused.drain() {
            resume_if_paused(&session);
        }
        self.overridden.clear();
        self.retry_at.clear();
    }

    fn update(&mut self, input: &Input, sessions: &[MediaSession], manager_ok: bool) -> String {
        let now = Instant::now();
        let video = sessions.iter().find(|item| {
            item.state == Playback::Playing
                && matches(&item.lower, &input.video)
                && !matches(&item.lower, &input.music)
        });
        let voice = input.voice.as_ref().filter(|(_, last)| {
            now.duration_since(*last).as_secs_f32() <= input.config.autopause_voice_hold_s
        });
        self.video
            .update(video.map(|item| item.id.as_str()), now, &input.config);
        self.voice
            .update(voice.map(|(name, _)| name.as_str()), now, &input.config);
        let response = if self.video.on {
            Some((true, input.config.autopause_action))
        } else if self.voice.on {
            Some((false, input.config.autopause_voice_action))
        } else {
            None
        };
        let old_action = self.response.map(|(_, action)| action);
        let next_action = response.map(|(_, action)| action);
        if old_action != next_action {
            self.release();
        }
        self.response = response;
        self.paused.retain(|id, (session, _)| {
            if matches(&id.to_lowercase(), &input.music) {
                true
            } else {
                resume_if_paused(session);
                false
            }
        });
        let Some((is_video, response)) = self.response else {
            return if manager_ok {
                "Prioridad preparada".into()
            } else {
                "Control multimedia de Windows no disponible".into()
            };
        };
        let label = if is_video {
            &self.video.label
        } else {
            &self.voice.label
        };
        if response == Response::Duck {
            return format!("Música atenuada · {label}");
        }
        if !manager_ok {
            return "Windows no pudo acceder a los controles de reproducción".into();
        }

        let mut failed = false;
        for item in sessions
            .iter()
            .filter(|item| matches(&item.lower, &input.music))
        {
            if let Some((_, since)) = self.paused.get(&item.id) {
                if item.state == Playback::Stopped
                    || (item.state == Playback::Playing
                        && now.duration_since(*since) > Duration::from_millis(900))
                {
                    self.paused.remove(&item.id);
                    self.overridden.insert(item.id.clone());
                }
                continue;
            }
            if item.state != Playback::Playing || self.overridden.contains(&item.id) {
                continue;
            }
            if self
                .retry_at
                .get(&item.id)
                .is_some_and(|until| Instant::now() < *until)
            {
                failed = true;
                continue;
            }
            if item.can_pause
                && item
                    .raw
                    .TryPauseAsync()
                    .ok()
                    .and_then(|operation| finish(operation).ok())
                    == Some(true)
            {
                self.paused
                    .insert(item.id.clone(), (item.raw.clone(), Instant::now()));
            } else {
                failed = true;
                self.retry_at
                    .insert(item.id.clone(), Instant::now() + Duration::from_secs(2));
            }
        }
        if failed {
            format!("No se pudo pausar la música · {label}")
        } else if self.paused.is_empty() {
            format!("Prioridad de reproducción · {label}")
        } else {
            format!("Música en pausa · {label}")
        }
    }
}

fn resume_if_paused(session: &Session) {
    if session
        .GetPlaybackInfo()
        .and_then(|info| info.PlaybackStatus())
        .ok()
        == Some(Playback::Paused)
        && let Ok(action) = session.TryPlayAsync()
    {
        let _ = finish(action);
    }
}

impl Drop for Priority {
    fn drop(&mut self) {
        self.release();
    }
}

struct Input {
    config: Config,
    video: Vec<String>,
    music: Vec<String>,
    voice: Option<(String, Instant)>,
}

#[derive(Clone, Default)]
pub struct MediaStatus {
    pub duck: bool,
    pub label: String,
}

pub struct Service {
    input: Arc<Mutex<Input>>,
    output: Arc<Mutex<MediaStatus>>,
    stop: mpsc::Sender<()>,
    thread: Option<JoinHandle<()>>,
}

impl Service {
    pub fn start(config: &Config) -> Result<Self> {
        let input = Arc::new(Mutex::new(Input {
            config: config.clone(),
            video: patterns(&config.autopause_trigger),
            music: patterns(&config.autopause_music),
            voice: None,
        }));
        let output = Arc::new(Mutex::new(MediaStatus::default()));
        let (stop, receiver) = mpsc::channel();
        let thread_input = input.clone();
        let thread_output = output.clone();
        let thread = thread::Builder::new()
            .name("kaudio-media".into())
            .spawn(move || run(&thread_input, &thread_output, receiver))?;
        Ok(Self {
            input,
            output,
            stop,
            thread: Some(thread),
        })
    }

    pub fn configure(&self, config: &Config) {
        let mut input = self.input.lock().expect("ajustes multimedia");
        if input.config.autopause_trigger != config.autopause_trigger {
            input.video = patterns(&config.autopause_trigger);
        }
        if input.config.autopause_music != config.autopause_music {
            input.music = patterns(&config.autopause_music);
        }
        if input.config.autopause_voice_apps != config.autopause_voice_apps
            || input.config.autopause_voice_disabled != config.autopause_voice_disabled
        {
            input.voice = None;
        }
        input.config = config.clone();
    }

    pub fn request_stop(&self) {
        let _ = self.stop.send(());
    }

    pub fn is_finished(&self) -> bool {
        self.thread
            .as_ref()
            .is_none_or(|thread| thread.is_finished())
    }

    pub fn voice(&self, name: &str, time: Instant) {
        if let Ok(mut input) = self.input.try_lock() {
            if let Some((previous, last)) = &mut input.voice
                && previous == name
            {
                *last = time;
                return;
            }
            input.voice = Some((name.to_owned(), time));
        }
    }

    pub fn status(&self) -> MediaStatus {
        self.output.lock().expect("estado multimedia").clone()
    }
}

impl Drop for Service {
    fn drop(&mut self) {
        let _ = self.stop.send(());
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn run(input: &Mutex<Input>, output: &Mutex<MediaStatus>, stop: mpsc::Receiver<()>) {
    let runtime = Runtime::open().ok();
    let mut manager = None;
    let mut retry_after = Instant::now();
    let mut priority = Priority::default();
    loop {
        if manager.is_none() && Instant::now() >= retry_after && runtime.is_some() {
            manager = Manager::RequestAsync()
                .ok()
                .and_then(|operation| finish(operation).ok());
            retry_after = Instant::now() + Duration::from_secs(5);
        }
        let items = manager.as_ref().and_then(|manager| sessions(manager).ok());
        let input = {
            let input = input.lock().expect("ajustes multimedia");
            Input {
                config: input.config.clone(),
                video: input.video.clone(),
                music: input.music.clone(),
                voice: input.voice.clone(),
            }
        };
        let label = priority.update(
            &input,
            items.as_deref().unwrap_or_default(),
            items.is_some(),
        );
        if items.is_none() {
            manager = None;
        }
        *output.lock().expect("estado multimedia") = MediaStatus {
            duck: priority
                .response
                .is_some_and(|(_, response)| response == Response::Duck),
            label,
        };
        match stop.recv_timeout(Duration::from_millis(125)) {
            Ok(()) | Err(mpsc::RecvTimeoutError::Disconnected) => return,
            Err(mpsc::RecvTimeoutError::Timeout) => {}
        }
    }
}
