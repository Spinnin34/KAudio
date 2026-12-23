mod auto;
mod canvas;
mod hotkeys;
mod icons;
mod mixer;
pub mod preview;
mod settings;
mod style;
mod tray;
mod window;

use std::{
    collections::HashMap,
    path::PathBuf,
    sync::Arc,
    time::{Duration, Instant},
};

use anyhow::{Result, bail};
use egui::Context;

use crate::{
    config::{Config, Files, Profiles},
    engine::{Engine, Mode, Snapshot},
    platform,
};

const LOGO: &[u8] = include_bytes!("../../assets/kaudio-ui.png");
const WINDOW_TITLE: &str = "KAudio";
/// Cadencia con la que la ventana consulta el motor.
const VIEW_STEP: Duration = Duration::from_millis(80);

/// Nivel animado de una aplicación. Vive en la interfaz y no toca el motor.
#[derive(Clone, Copy, Default)]
struct Meter {
    level: f32,
    hold: f32,
    hold_at: f64,
    /// Velocidad con la que cae la marca del pico.
    fall: f32,
    /// Última vez que se oyó, en el reloj de la interfaz.
    heard: Option<f64>,
}

/// Entrada de una columna en la mesa.
#[derive(Clone, Copy)]
struct Entry {
    start: f64,
    place: usize,
    loud: bool,
}

/// Silencio que se tolera antes de dejar de mostrar una aplicación como activa.
const PAUSE: f64 = 1.5;
/// Silencio tras el que su columna se estrecha.
const REST: f64 = 12.0;

impl Meter {
    fn heard_within(&self, seconds: f64, time: f64) -> bool {
        self.heard.is_some_and(|at| time - at < seconds)
    }

    fn follow(&mut self, target: f32, time: f64, elapsed: f32) {
        let tau = if target > self.level { 0.07 } else { 0.22 };
        self.level += (target - self.level) * -(-elapsed / tau).exp_m1();
        if self.level < 0.002 && target == 0.0 {
            self.level = 0.0;
        }
        if self.level >= self.hold {
            self.hold = self.level;
            self.hold_at = time;
            self.fall = 0.0;
        } else if time - self.hold_at > 0.7 {
            // Se suelta despacio y acelera, como algo que cae.
            self.fall = (self.fall + elapsed * 0.9).min(0.7);
            self.hold = (self.hold - elapsed * self.fall).max(self.level);
        }
    }

    fn settled(&self, target: f32) -> bool {
        (self.level - target).abs() < 0.004 && self.hold - self.level < 0.004
    }
}

pub fn run(minimized: bool, path: Option<PathBuf>, profile: Option<String>) -> Result<()> {
    let Some(_instance) = platform::instance()? else {
        if platform::signal_open()? {
            return Ok(());
        }
        bail!(
            "Ya hay otra versión o la consola de KAudio en ejecución. Sal de esa instancia antes de abrir esta versión."
        );
    };
    let signal = platform::open_signal()?;
    let files = Files::new(path);
    let (config, repaired) = files.load_or_recover()?;
    let first_launch = !files.config.exists() && !minimized;
    let (profiles, notice) = files.load_profiles();
    let (mut config, profiles) = files.recover_previous(config, profiles)?;
    if let Some(name) = profile {
        let current = config;
        config = profiles.get(&name)?.clone();
        config.keep_app_settings(&current);
    }
    config.language.activate();
    let mode = if minimized || config.level_on_open {
        Mode::Active
    } else {
        Mode::Monitor
    };
    let engine = Engine::start(config.clone(), mode, !minimized, Some(files.volumes()))?;
    let startup = platform::startup().ok().flatten();
    let startup_stale = startup
        .as_ref()
        .is_some_and(|command| platform::startup_stale(command).unwrap_or(true));
    let mut app = App::new(files, config, profiles, engine, mode, !minimized);
    app.first_launch = first_launch;
    app.startup = startup.is_some();
    app.startup_stale = startup_stale;
    app.notice = repaired.or(notice);
    window::run(app, signal, minimized)
}

fn logo_rgba() -> Result<image::RgbaImage> {
    Ok(image::load_from_memory(LOGO)?.to_rgba8())
}

pub(crate) struct App {
    first_launch: bool,
    files: Files,
    config: Config,
    profiles: Profiles,
    engine: Engine,
    mode: Mode,
    tray: Option<tray::Tray>,
    visible: bool,
    startup: bool,
    startup_stale: bool,
    notice: Option<String>,
    next_pending_save: Option<Instant>,
    snapshot: Arc<Snapshot>,
    /// Aplicación abierta en el panel lateral.
    selected: Option<Arc<str>>,
    /// Momento y lugar en que se pulsó el encendido, para la onda que recorre la ventana.
    ripple: Option<(f64, egui::Pos2)>,
    entered: HashMap<Arc<str>, Entry>,
    /// Titular en pantalla y el que espera a mantenerse estable para sustituirlo.
    headline: String,
    next_headline: Option<(String, f64)>,
    /// Fase de las ondas. Se detiene con la ventana sin foco y sigue donde estaba.
    wave: f32,
    meters: HashMap<Arc<str>, Meter>,
    icons: icons::Icons,
    energy: f32,
    animate: bool,
    /// Volumen que se está moviendo, hasta que el motor confirma el cambio.
    fader: Option<(Arc<str>, f32, Instant)>,
    call_ducking: bool,
    settings: Option<settings::Settings>,
    profile_edit: Option<settings::ProfileEdit>,
    next_snapshot: Instant,
    auto: Option<auto::Auto>,
    next_auto: Instant,
    hotkeys: Option<hotkeys::Hotkeys>,
    /// Despierta la ventana desde otro hilo. Falta hasta que hay bucle de eventos.
    wake: Option<Arc<dyn Fn() + Send + Sync>>,
}

impl App {
    fn new(
        files: Files,
        config: Config,
        profiles: Profiles,
        engine: Engine,
        mode: Mode,
        visible: bool,
    ) -> Self {
        let icons = icons::Icons::new(files.icons());
        Self {
            first_launch: false,
            files,
            animate: config.animations && platform::animations(),
            config,
            profiles,
            engine,
            mode,
            tray: None,
            visible,
            startup: false,
            startup_stale: false,
            notice: None,
            next_pending_save: None,
            snapshot: Arc::new(Snapshot::default()),
            selected: None,
            ripple: None,
            entered: HashMap::new(),
            headline: String::new(),
            next_headline: None,
            wave: 0.0,
            meters: HashMap::new(),
            icons,
            energy: 0.0,
            fader: None,
            call_ducking: platform::call_ducking(),
            settings: None,
            profile_edit: None,
            next_snapshot: Instant::now(),
            auto: None,
            next_auto: Instant::now(),
            hotkeys: None,
            wake: None,
        }
    }

    /// Las animaciones continuas se detienen al perder el foco.
    fn moving(&self, ui: &egui::Ui) -> bool {
        self.animate && ui.input(|input| input.focused)
    }

    fn set_call_ducking(&mut self, enabled: bool) {
        match platform::set_call_ducking(enabled) {
            Ok(()) => self.call_ducking = platform::call_ducking(),
            Err(error) => self.notice = Some(format!("{error:#}")),
        }
    }

    fn mode(&mut self, mode: Mode) {
        self.mode = mode;
        self.engine.apply(&self.config, mode);
        self.refresh_tray();
    }

    fn refresh_tray(&mut self) {
        if let Some(tray) = &mut self.tray {
            let active = self
                .snapshot
                .channels
                .iter()
                .filter(|row| row.included)
                .count();
            tray.refresh(
                self.mode,
                self.config.autopause_enabled,
                self.startup,
                self.visible.then_some(active),
            );
        }
    }

    fn set_startup(&mut self, enabled: bool) {
        match platform::set_startup(enabled) {
            Ok(()) => {
                self.startup = enabled;
                self.startup_stale = false;
                self.refresh_tray();
            }
            Err(error) => self.notice = Some(format!("{error:#}")),
        }
    }

    fn commit(&mut self, mut config: Config) -> Result<()> {
        config.remember_output();
        self.files.save_config(&config)?;
        self.first_launch = false;
        self.animate = config.animations && platform::animations();
        if self.config.language != config.language {
            config.language.activate();
            if let Some(tray) = self.tray.as_mut() {
                tray.language();
            }
        }
        self.config = config;
        self.next_pending_save = None;
        self.engine.apply(&self.config, self.mode);
        self.refresh_tray();
        self.sync_hotkeys();
        Ok(())
    }

    /// Registra o suelta los atajos según los ajustes.
    fn sync_hotkeys(&mut self) {
        if !self.config.hotkeys {
            self.hotkeys = None;
            return;
        }
        let Some(wake) = self.wake.clone().filter(|_| self.hotkeys.is_none()) else {
            return;
        };
        match hotkeys::Hotkeys::start(move || wake()) {
            Ok(hotkeys) => {
                if !hotkeys.taken.is_empty() {
                    let taken = hotkeys.taken.join(", ");
                    self.notice = Some(crate::localized_format!(
                        "Otra aplicación ya usa estos atajos: {taken}",
                        "Another app already uses these shortcuts: {taken}"
                    ));
                }
                self.hotkeys = Some(hotkeys);
            }
            Err(error) => self.notice = Some(format!("{error:#}")),
        }
    }

    fn use_shortcut(&mut self, shortcut: hotkeys::Shortcut) {
        use hotkeys::Shortcut;
        const VOLUME_STEP: f32 = 0.05;
        if shortcut == Shortcut::Balance {
            self.use_tray_action(tray::Action::Balance);
            return;
        }
        // Con KAudio delante, el atajo vale para la aplicación abierta en su panel.
        let Some(name) = crate::apps::foreground().or_else(|| self.selected.clone()) else {
            return;
        };
        self.fader = None;
        match shortcut {
            Shortcut::Mute => self.engine.toggle_mute(name),
            Shortcut::Solo => self.engine.toggle_solo(name),
            Shortcut::Louder => self.engine.nudge(name, VOLUME_STEP),
            Shortcut::Quieter => self.engine.nudge(name, -VOLUME_STEP),
            Shortcut::Balance => {}
        }
    }

    /// Carga un perfil elegido a mano. Manda sobre el que haya puesto una aplicación.
    fn activate_profile(&mut self, name: &str) -> Result<()> {
        self.switch_profile(name)?;
        if let Some(auto) = &mut self.auto {
            auto.previous = None;
        }
        self.files.forget_previous();
        Ok(())
    }

    fn switch_profile(&mut self, name: &str) -> Result<()> {
        let (config, profiles) = self
            .files
            .activate_profile(&self.config, &self.profiles, name)?;
        self.install(config, profiles);
        Ok(())
    }

    fn install(&mut self, config: Config, profiles: Profiles) {
        if self.config.language != config.language {
            config.language.activate();
            if let Some(tray) = self.tray.as_mut() {
                tray.language();
            }
        }
        self.config = config;
        self.profiles = profiles;
        self.next_pending_save = None;
        self.engine.apply(&self.config, self.mode);
        self.refresh_tray();
    }

    /// Al salir, los ajustes guardados vuelven a ser los de antes del perfil automático.
    fn close(&mut self) {
        self.flush_target();
        if let Some(previous) = self.auto.take().and_then(|auto| auto.previous) {
            // Si falla, el archivo pendiente se recupera en el siguiente arranque.
            let _ = self
                .files
                .restore_previous(&self.config, &self.profiles, previous);
        }
    }

    fn apply_profile(&mut self, name: &str) {
        match self.activate_profile(name) {
            Ok(()) => self.settings = None,
            Err(error) => self.notice = Some(format!("{error:#}")),
        }
    }

    fn save_profiles(&mut self, profiles: Profiles) -> Result<()> {
        self.files.save_profiles(&profiles)?;
        self.profiles = profiles;
        if let Some(tray) = &mut self.tray {
            tray.profiles(&self.profiles);
        }
        Ok(())
    }

    fn quick_change(&mut self, ctx: &Context, update: impl FnOnce(&mut Config)) {
        let mut next = self.config.clone();
        update(&mut next);
        if let Err(error) = self.commit(next) {
            self.notice = Some(format!("{error:#}"));
        }
        ctx.request_repaint();
    }

    fn flush_target(&mut self) {
        if self.next_pending_save.take().is_some()
            && let Err(error) = self.files.save_config(&self.config)
        {
            self.notice = Some(format!("{error:#}"));
        }
    }

    fn set_visible(&mut self, visible: bool) {
        self.visible = visible;
        self.engine.visible(visible);
        if visible {
            self.next_snapshot = Instant::now();
            self.call_ducking = platform::call_ducking();
        } else {
            self.icons.release();
            self.meters.clear();
            // La ventana reinicia su reloj al volver a abrirse.
            self.entered.clear();
            self.ripple = None;
            self.next_headline = None;
        }
        self.refresh_tray();
    }

    fn use_tray_action(&mut self, action: tray::Action) {
        match action {
            tray::Action::Balance => self.mode(if self.mode == Mode::Active {
                Mode::Monitor
            } else {
                Mode::Active
            }),
            tray::Action::Priority => {
                let mut config = self.config.clone();
                config.autopause_enabled = !config.autopause_enabled;
                if let Err(error) = self.commit(config) {
                    self.notice = Some(format!("{error:#}"));
                }
            }
            tray::Action::Sound => {
                if let Err(error) = platform::open_sound() {
                    self.notice = Some(error.to_string());
                }
            }
            tray::Action::Startup => self.set_startup(!self.startup || self.startup_stale),
            tray::Action::Profile(name) => self.apply_profile(&name),
            tray::Action::Open | tray::Action::Quit => {}
        }
    }

    fn tick_ui(&mut self, now: Instant) -> bool {
        let mut changed = false;
        if self.next_pending_save.is_some_and(|at| at <= now) {
            self.flush_target();
            changed = true;
        }
        if !self.visible || now < self.next_snapshot {
            return changed;
        }
        self.next_snapshot = now + VIEW_STEP;
        let snapshot = self.engine.view();
        if snapshot.revision != self.snapshot.revision || snapshot.error != self.snapshot.error {
            changed |= self
                .snapshot
                .view_changed(&snapshot, snapshot.boost.running || self.settings.is_some());
            self.snapshot = snapshot;
            self.refresh_tray();
        }
        changed || self.devices_loading()
    }

    fn devices_loading(&self) -> bool {
        self.settings
            .as_ref()
            .is_some_and(settings::Settings::waiting_for_devices)
    }

    fn draw(&mut self, root: &mut egui::Ui) {
        if root.input_mut(|input| input.consume_key(egui::Modifiers::CTRL, egui::Key::Comma)) {
            self.open_settings();
        }
        self.icons.receive();
        style::set_motion(root.ctx(), self.animate);
        self.animate_levels(root);
        self.render_rail(root);
        self.render_footer(root);
        // La página nueva entra con un desplazamiento corto.
        let settings = self.settings.is_some();
        let shown = style::enter(root.ctx(), egui::Id::new("page"), settings, 0.24);
        style::entering(root, shown, egui::vec2(0.0, 10.0), |root| {
            if settings {
                self.render_settings(root);
            } else {
                self.render_mixer(root);
            }
        });
        self.flood(root);
        if self.profile_edit.is_some() {
            self.render_profile_edit(root.ctx());
        }
    }

    fn animate_levels(&mut self, ui: &egui::Ui) {
        let (time, elapsed) = ui.input(|input| (input.time, input.unstable_dt.min(0.12)));
        if self.moving(ui) {
            self.wave += elapsed.min(0.05);
        }
        let mut settled = true;
        let mut wake = f64::INFINITY;
        let mut loudest = 0.0_f32;
        for row in &self.snapshot.channels {
            let target = if row.muted {
                0.0
            } else {
                mixer::meter_scale(row.peak_db)
            };
            let meter = self.meters.entry(row.name.clone()).or_default();
            if target > 0.0 {
                meter.heard = Some(time);
            }
            meter.follow(target, time, elapsed);
            settled &= meter.settled(target);
            // Al cumplirse cada plazo hay que redibujar aunque no llegue más sonido.
            if let Some(quiet) = meter.heard.map(|at| time - at) {
                for limit in [PAUSE, REST] {
                    if quiet < limit {
                        wake = wake.min(limit - quiet);
                    }
                }
            }
            if row.included {
                loudest = loudest.max(meter.level);
            }
        }
        self.energy += (loudest - self.energy) * -(-elapsed / 0.12).exp_m1();
        if !settled || self.energy > 0.01 && self.moving(ui) {
            ui.ctx().request_repaint();
        } else if wake.is_finite() {
            ui.ctx()
                .request_repaint_after(Duration::from_secs_f64(wake + 0.01));
        }
    }
}
