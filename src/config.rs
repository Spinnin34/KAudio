use crate::i18n::tr;
use std::{
    collections::BTreeMap,
    fs,
    io::{ErrorKind, Write},
    path::{Path, PathBuf},
};

use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};

use crate::mix::{MixMode, Role};

const TUNING_REVISION: u16 = 4;

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, Serialize, clap::ValueEnum)]
#[serde(rename_all = "lowercase")]
pub enum Response {
    Pause,
    Duck,
}

impl Response {
    pub fn label(self) -> &'static str {
        match self {
            Self::Pause => tr("Pausar música"),
            Self::Duck => tr("Bajar la música"),
        }
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(default)]
pub struct Config {
    #[serde(default)]
    #[doc(hidden)]
    pub tuning_revision: u16,
    #[serde(default)]
    pub mix_mode: MixMode,
    pub language: crate::i18n::Language,
    pub ui_scale: u16,
    pub animations: bool,
    pub priorities_enabled: bool,
    /// Los juegos detectados no ceden volumen salvo que se les asigne una prioridad.
    pub protect_games: bool,
    pub app_priorities: BTreeMap<String, Role>,
    /// Volumen máximo de Windows, en tanto por ciento, que puede alcanzar cada aplicación.
    pub app_caps: BTreeMap<String, u8>,
    pub priority_duck_db: f32,
    pub priority_gate_db: f32,
    pub priority_confirm_ms: f32,
    pub priority_hold_ms: f32,
    pub priority_release_ms: f32,
    pub dense_mix: bool,
    pub mix_headroom_db: f32,
    pub peak_guard: bool,
    pub peak_ceiling_db: f32,
    pub output_limit_percent: Option<u8>,
    pub sustained_detection: bool,
    pub target_db: f32,
    pub min_gain_db: f32,
    pub max_gain_db: f32,
    pub gate_db: f32,
    pub attack_ms: f32,
    pub release_ms: f32,
    pub settle_ms: f32,
    pub reset_after_silence_ms: f32,
    pub slew_db_per_s: f32,
    pub poll_interval_ms: f32,
    pub refresh_interval_ms: f32,
    pub exclude: Vec<String>,
    pub include_only: Vec<String>,
    pub restore_on_exit: bool,
    pub boost_enabled: bool,
    pub keep_output_on_pause: bool,
    pub output_preferences: BTreeMap<String, OutputPreference>,
    pub boost_source_device: String,
    pub boost_output_device: String,
    #[serde(default)]
    pub boost_output_device2: String,
    pub master_target_lufs: Option<f32>,
    pub boost_gain_db: f32,
    pub boost_ceiling_db: f32,
    pub boost_sample_rate: u32,
    pub boost_block_frames: u32,
    pub close_to_tray: bool,
    /// Empieza a nivelar al abrir la ventana, sin pulsar el encendido.
    pub level_on_open: bool,
    /// Atajos de teclado que funcionan con cualquier ventana delante.
    pub hotkeys: bool,
    pub autopause_enabled: bool,
    pub autopause_trigger: Vec<String>,
    pub autopause_music: Vec<String>,
    pub autopause_action: Response,
    pub autopause_duck_db: f32,
    pub autopause_trigger_min_s: f32,
    pub autopause_resume_delay_s: f32,
    pub autopause_voice_apps: Vec<String>,
    pub autopause_voice_disabled: Vec<String>,
    pub autopause_voice_action: Response,
    pub autopause_voice_gate_db: f32,
    pub autopause_voice_hold_s: f32,
}

fn names(values: &[&str]) -> Vec<String> {
    values.iter().map(|value| (*value).to_owned()).collect()
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct OutputPreference {
    target_lufs: Option<f32>,
    gain_db: f32,
    ceiling_db: f32,
    rate: u32,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            tuning_revision: TUNING_REVISION,
            mix_mode: MixMode::Balanced,
            language: Default::default(),
            ui_scale: 100,
            animations: true,
            priorities_enabled: true,
            protect_games: true,
            app_priorities: BTreeMap::new(),
            app_caps: BTreeMap::new(),
            priority_duck_db: -12.0,
            priority_gate_db: -52.0,
            priority_confirm_ms: 300.0,
            priority_hold_ms: 2200.0,
            priority_release_ms: 1800.0,
            dense_mix: true,
            mix_headroom_db: -9.0,
            peak_guard: true,
            peak_ceiling_db: -2.0,
            output_limit_percent: None,
            sustained_detection: true,
            target_db: -16.0,
            min_gain_db: -12.0,
            max_gain_db: 0.0,
            gate_db: -50.0,
            attack_ms: 3500.0,
            release_ms: 10_000.0,
            settle_ms: 1500.0,
            reset_after_silence_ms: 60_000.0,
            slew_db_per_s: 2.5,
            poll_interval_ms: 50.0,
            refresh_interval_ms: 5000.0,
            exclude: vec![],
            include_only: vec![],
            restore_on_exit: true,
            boost_enabled: false,
            keep_output_on_pause: false,
            output_preferences: BTreeMap::new(),
            boost_source_device: String::new(),
            boost_output_device: String::new(),
            boost_output_device2: String::new(),
            master_target_lufs: None,
            boost_gain_db: 0.0,
            boost_ceiling_db: -1.0,
            boost_sample_rate: 48000,
            boost_block_frames: 480,
            close_to_tray: true,
            level_on_open: false,
            hotkeys: false,
            autopause_enabled: false,
            autopause_trigger: names(&["chrome", "msedge", "firefox", "opera", "brave"]),
            autopause_music: names(&["spotify"]),
            autopause_action: Response::Pause,
            autopause_duck_db: -6.0,
            autopause_trigger_min_s: 0.65,
            autopause_resume_delay_s: 2.0,
            autopause_voice_apps: names(&["discord", "teams", "zoom"]),
            autopause_voice_disabled: vec![],
            autopause_voice_action: Response::Duck,
            autopause_voice_gate_db: -45.0,
            autopause_voice_hold_s: 1.5,
        }
    }
}

fn exact(names: &[String], name: &str) -> bool {
    names
        .iter()
        .any(|item| item.trim().eq_ignore_ascii_case(name))
}

pub fn patterns(names: &[String]) -> Vec<String> {
    names
        .iter()
        .filter_map(|name| {
            let lower = name.trim().to_lowercase();
            let pattern = lower.strip_suffix(".exe").unwrap_or(&lower);
            (!pattern.is_empty()).then(|| pattern.to_owned())
        })
        .collect()
}

pub fn matches(lowercase_name: &str, patterns: &[String]) -> bool {
    patterns
        .iter()
        .any(|pattern| lowercase_name.contains(pattern))
}

pub fn split_names(text: &str) -> Vec<String> {
    text.split([',', '\n'])
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
        .collect()
}

impl Config {
    pub fn role(&self, lowercase_name: &str) -> Role {
        if let Some(role) = self.app_priorities.get(lowercase_name) {
            return *role;
        }
        let process = lowercase_name
            .strip_suffix(".exe")
            .unwrap_or(lowercase_name);
        let calls = [
            "discord",
            "discordptb",
            "discordcanary",
            "teams",
            "ms-teams",
            "zoom",
            "webex",
            "skype",
        ];
        let players = [
            "spotify",
            "tidal",
            "itunes",
            "foobar2000",
            "musicbee",
            "applemusic",
        ];
        match self.mix_mode {
            MixMode::Calls | MixMode::Gaming if calls.contains(&process) => Role::Foreground,
            MixMode::Calls | MixMode::Gaming | MixMode::Cinema if players.contains(&process) => {
                Role::Background
            }
            _ => Role::Normal,
        }
    }

    pub fn has_manual_role(&self, lowercase_name: &str) -> bool {
        self.app_priorities.contains_key(lowercase_name)
    }

    pub fn set_role(&mut self, name: &str, role: Role) {
        self.app_priorities.insert(name.to_lowercase(), role);
    }

    /// Tope de una aplicación como volumen de Windows, de 0 a 1.
    pub fn cap(&self, lowercase_name: &str) -> Option<f32> {
        self.app_caps
            .get(lowercase_name)
            .map(|percent| f32::from(*percent) / 100.0)
    }

    pub fn set_cap(&mut self, name: &str, percent: Option<u8>) {
        let name = name.to_lowercase();
        match percent {
            Some(percent) => self.app_caps.insert(name, percent),
            None => self.app_caps.remove(&name),
        };
    }

    /// Conserva los ajustes de la ventana y del programa, que no dependen del perfil.
    pub fn keep_app_settings(&mut self, current: &Self) {
        self.language = current.language;
        self.ui_scale = current.ui_scale;
        self.animations = current.animations;
        self.close_to_tray = current.close_to_tray;
        self.level_on_open = current.level_on_open;
        self.hotkeys = current.hotkeys;
    }

    /// Coincide en todo lo que guarda un perfil.
    pub fn same_mix(&self, other: &Self) -> bool {
        let mut other = other.clone();
        other.keep_app_settings(self);
        *self == other
    }

    fn migrate(&mut self) {
        if self.tuning_revision == 0 {
            if self.mix_mode == MixMode::Priorities {
                self.dense_mix = false;
            }
            if [-20.0, -18.0, -14.0].contains(&self.autopause_duck_db) {
                self.autopause_duck_db = self.priority_duck_db.max(-8.0);
            }
            if self.autopause_trigger_min_s == 0.4 {
                self.autopause_trigger_min_s = 0.65;
            }
        }
        if self.tuning_revision < 3 {
            self.mix_mode.migrate_shipped_values(self);
        }
        if self.tuning_revision < TUNING_REVISION {
            self.mix_mode.migrate_shipped_duck(self);
            self.tuning_revision = TUNING_REVISION;
        }
    }

    pub fn manages(&self, name: &str) -> bool {
        !exact(&self.exclude, name)
            && (self.include_only.is_empty() || exact(&self.include_only, name))
    }

    pub fn voice_on(&self, name: &str) -> bool {
        !exact(&self.autopause_voice_disabled, name)
    }

    pub fn set_voice(&mut self, name: &str, enabled: bool) {
        self.autopause_voice_disabled
            .retain(|item| !item.trim().eq_ignore_ascii_case(name));
        if !enabled {
            self.autopause_voice_disabled.push(name.to_owned());
        }
    }

    pub fn set_managed(&mut self, name: &str, managed: bool) {
        self.exclude
            .retain(|item| !item.trim().eq_ignore_ascii_case(name));
        if managed && !self.include_only.is_empty() && !exact(&self.include_only, name) {
            self.include_only.push(name.to_owned());
        } else if !managed {
            self.exclude.push(name.to_owned());
        }
    }

    pub fn voice_patterns(&self) -> Vec<String> {
        patterns(
            &self
                .autopause_voice_apps
                .iter()
                .filter(|name| self.voice_on(name))
                .cloned()
                .collect::<Vec<_>>(),
        )
    }

    pub fn validate(&self) -> Result<()> {
        ensure!(
            (100..=200).contains(&self.ui_scale),
            "La escala de la interfaz debe estar entre 100 % y 200 %."
        );
        ensure!(
            self.output_limit_percent
                .is_none_or(|value| (5..=100).contains(&value)),
            "El límite de salida debe estar entre el 5 % y el 100 %."
        );
        ensure!(
            self.app_caps
                .values()
                .all(|value| (1..=100).contains(value)),
            "El tope de una aplicación debe estar entre el 1 % y el 100 %."
        );
        for (name, value, min, max) in [
            ("mix_headroom_db", self.mix_headroom_db, -36.0, 0.0),
            ("priority_duck_db", self.priority_duck_db, -36.0, 0.0),
            ("priority_gate_db", self.priority_gate_db, -100.0, -5.0),
            (
                "priority_confirm_ms",
                self.priority_confirm_ms,
                30.0,
                5000.0,
            ),
            ("priority_hold_ms", self.priority_hold_ms, 0.0, 10000.0),
            (
                "priority_release_ms",
                self.priority_release_ms,
                100.0,
                15000.0,
            ),
            ("peak_ceiling_db", self.peak_ceiling_db, -36.0, 0.0),
            ("target_db", self.target_db, -119.0, 0.0),
            ("gate_db", self.gate_db, -120.0, 0.0),
            ("min_gain_db", self.min_gain_db, -120.0, 0.0),
            ("max_gain_db", self.max_gain_db, -120.0, 60.0),
            ("slew_db_per_s", self.slew_db_per_s, 0.01, 120.0),
            ("attack_ms", self.attack_ms, 0.0, 120000.0),
            ("release_ms", self.release_ms, 0.0, 120000.0),
            ("settle_ms", self.settle_ms, 0.0, 120000.0),
            (
                "reset_after_silence_ms",
                self.reset_after_silence_ms,
                0.0,
                120000.0,
            ),
            ("poll_interval_ms", self.poll_interval_ms, 10.0, 5000.0),
            (
                "refresh_interval_ms",
                self.refresh_interval_ms,
                100.0,
                60000.0,
            ),
            ("autopause_duck_db", self.autopause_duck_db, -120.0, 0.0),
            (
                "autopause_trigger_min_s",
                self.autopause_trigger_min_s,
                0.0,
                60.0,
            ),
            (
                "autopause_resume_delay_s",
                self.autopause_resume_delay_s,
                0.0,
                300.0,
            ),
            (
                "autopause_voice_gate_db",
                self.autopause_voice_gate_db,
                -120.0,
                -0.01,
            ),
            (
                "autopause_voice_hold_s",
                self.autopause_voice_hold_s,
                0.0,
                60.0,
            ),
            ("boost_gain_db", self.boost_gain_db, 0.0, 60.0),
            ("boost_ceiling_db", self.boost_ceiling_db, -60.0, 0.0),
        ] {
            ensure!(
                (min..=max).contains(&value),
                "{name} debe estar entre {min} y {max}."
            );
        }
        ensure!(
            self.gate_db < self.target_db,
            "El umbral de silencio debe quedar por debajo del objetivo."
        );
        ensure!(
            self.min_gain_db <= self.max_gain_db,
            "La corrección mínima supera la máxima."
        );
        ensure!(
            (8000..=192000).contains(&self.boost_sample_rate),
            "La frecuencia de amplificación debe estar entre 8000 y 192000 Hz."
        );
        ensure!(
            (16..=16384).contains(&self.boost_block_frames),
            "El bloque de amplificación debe tener entre 16 y 16384 cuadros."
        );
        if self.boost_enabled {
            ensure!(
                self.output_limit_percent.is_none() || self.boost_gain_db <= 0.0,
                "Desactiva el límite de salida para usar la amplificación WASAPI."
            );
            ensure!(
                !self.boost_source_device.trim().is_empty(),
                "Selecciona una entrada para la amplificación."
            );
            ensure!(
                !self.keep_output_on_pause || !self.boost_output_device.trim().is_empty(),
                "Elige una salida física para mantener la ruta durante las pausas."
            );
            ensure!(
                self.boost_source_device != self.boost_output_device,
                "Selecciona dispositivos distintos para la entrada y la salida."
            );
            ensure!(
                self.boost_output_device2.trim().is_empty()
                    || self.boost_source_device != self.boost_output_device2,
                "El origen y la segunda salida deben ser dispositivos distintos."
            );
            ensure!(
                self.boost_output_device2.trim().is_empty()
                    || self.boost_output_device.trim().is_empty()
                    || self.boost_output_device != self.boost_output_device2,
                "Elige dos salidas diferentes."
            );
            ensure!(
                self.master_target_lufs
                    .is_none_or(|v| (-60.0..=-8.0).contains(&v)),
                "La sonoridad debe estar entre −60 y −8 LUFS."
            );
        }
        if self.autopause_enabled {
            ensure!(
                !patterns(&self.autopause_music).is_empty(),
                "Añade una aplicación de música para activar la prioridad."
            );
        }
        Ok(())
    }

    pub fn remember_output(&mut self) {
        if !self.boost_output_device.is_empty() {
            self.output_preferences.insert(
                self.boost_output_device.clone(),
                OutputPreference {
                    target_lufs: self.master_target_lufs,
                    gain_db: self.boost_gain_db,
                    ceiling_db: self.boost_ceiling_db,
                    rate: self.boost_sample_rate,
                },
            );
        }
    }

    pub fn select_output(&mut self, id: String) {
        self.remember_output();
        self.boost_output_device = id;
        if let Some(profile) = self.output_preferences.get(&self.boost_output_device) {
            self.master_target_lufs = profile.target_lufs;
            self.boost_gain_db = profile.gain_db;
            self.boost_ceiling_db = profile.ceiling_db;
            self.boost_sample_rate = profile.rate;
        } else {
            self.boost_gain_db = 0.0;
        }
    }

    pub fn same_boost(&self, other: &Self) -> bool {
        self.boost_enabled == other.boost_enabled
            && self.boost_source_device == other.boost_source_device
            && self.boost_output_device == other.boost_output_device
            && self.boost_output_device2 == other.boost_output_device2
            && self.master_target_lufs == other.master_target_lufs
            && self.boost_gain_db == other.boost_gain_db
            && self.boost_ceiling_db == other.boost_ceiling_db
            && self.boost_sample_rate == other.boost_sample_rate
            && self.boost_block_frames == other.boost_block_frames
    }
}

/// Volúmenes originales de las aplicaciones que KAudio está ajustando.
///
/// Windows recuerda el último volumen de cada aplicación. Sin este registro, un cierre
/// inesperado o una sesión nueva del juego convertiría el volumen reducido en el original.
#[derive(Default)]
pub struct Ledger {
    path: Option<PathBuf>,
    entries: BTreeMap<String, f32>,
    /// Sesiones abiertas que usan cada entrada. Windows da el mismo identificador a varias
    /// sesiones de una aplicación, y la primera en terminar no puede borrar la de las demás.
    holders: BTreeMap<String, usize>,
    dirty: bool,
}

impl Ledger {
    pub fn open(path: Option<PathBuf>) -> Self {
        let mut entries: BTreeMap<String, f32> = path
            .as_ref()
            .and_then(|path| fs::read(path).ok())
            .and_then(|data| serde_json::from_slice(&data).ok())
            .unwrap_or_default();
        entries.retain(|_, volume| (0.0..=1.0).contains(volume));
        Self {
            path,
            entries,
            holders: BTreeMap::new(),
            dirty: false,
        }
    }

    pub fn original(&self, id: &str) -> Option<f32> {
        self.entries.get(id).copied()
    }

    /// Olvida una entrada que ya no corresponde a ninguna reducción.
    pub fn discard_unused(&mut self, id: &str) {
        if !self.holders.contains_key(id) {
            self.clear(id);
        }
    }

    /// Una sesión empieza a depender de la entrada.
    pub fn join(&mut self, id: &str) {
        *self.holders.entry(id.to_owned()).or_default() += 1;
    }

    /// Una sesión desaparece sin recuperar su volumen: la entrada queda para la siguiente.
    pub fn leave(&mut self, id: &str) -> bool {
        let Some(count) = self.holders.get_mut(id) else {
            return true;
        };
        *count -= 1;
        if *count > 0 {
            return false;
        }
        self.holders.remove(id);
        true
    }

    /// Una sesión ha recuperado su volumen. La última en hacerlo borra la entrada.
    pub fn finish(&mut self, id: &str) {
        if self.leave(id) {
            self.clear(id);
        }
    }

    pub fn hold(&mut self, id: &str, volume: f32) {
        if self.entries.get(id) != Some(&volume) {
            self.entries.insert(id.to_owned(), volume);
            self.dirty = true;
        }
    }

    pub fn clear(&mut self, id: &str) {
        self.dirty |= self.entries.remove(id).is_some();
    }

    pub fn flush(&mut self) {
        if std::mem::take(&mut self.dirty)
            && let Some(path) = &self.path
        {
            // Sin este archivo KAudio sigue funcionando; solo pierde la recuperación.
            let _ = write_json(path, &self.entries);
        }
    }
}

pub struct Files {
    pub config: PathBuf,
    profiles: PathBuf,
    legacy: Option<PathBuf>,
}

impl Files {
    pub fn new(config: Option<PathBuf>) -> Self {
        if let Some(config) = config {
            let config = std::path::absolute(&config).unwrap_or(config);
            let profiles = config.with_file_name("profiles.json");
            return Self {
                config,
                profiles,
                legacy: None,
            };
        }
        let appdata = std::env::var_os("APPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|| ".".into());
        let project = appdata.join("KAudio");
        Self {
            config: project.join("config.json"),
            profiles: project.join("profiles.json"),
            legacy: Some(appdata.join("autolevel")),
        }
    }

    pub fn icons(&self) -> PathBuf {
        self.config.with_file_name("icons")
    }

    pub fn volumes(&self) -> PathBuf {
        self.config.with_file_name("volumes.json")
    }

    fn read_path(&self, path: &Path, legacy_name: &str) -> PathBuf {
        if !path.exists()
            && let Some(legacy) = &self.legacy
        {
            return legacy.join(legacy_name);
        }
        path.to_owned()
    }

    pub fn load_config(&self) -> Result<Config> {
        let path = self.read_path(&self.config, "config.json");
        let mut config: Config = match fs::read(&path) {
            Ok(data) => {
                serde_json::from_slice(&data).with_context(|| path.display().to_string())?
            }
            Err(error) if error.kind() == ErrorKind::NotFound => Config::default(),
            Err(error) => return Err(error).with_context(|| path.display().to_string()),
        };
        config.migrate();
        config.validate()?;
        Ok(config)
    }

    /// Con un archivo dañado arranca con los valores de fábrica y guarda aparte el original.
    pub fn load_or_recover(&self) -> Result<(Config, Option<String>)> {
        let error = match self.load_config() {
            Ok(config) => return Ok((config, None)),
            Err(error) => error,
        };
        let path = self.read_path(&self.config, "config.json");
        // Si ni siquiera se puede leer, no hay nada que reparar ni que sustituir.
        let data = fs::read(&path).map_err(|_| error)?;
        let time = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_millis();
        let backup = self
            .config
            .with_file_name(format!("config-backup-{time}.json"));
        fs::create_dir_all(backup.parent().context("Ruta de configuración inválida")?)?;
        fs::write(&backup, data).with_context(|| backup.display().to_string())?;
        let config = Config::default();
        self.save_config(&config)?;
        let backup = backup.display();
        let note = crate::localized_format!(
            "La configuración estaba dañada y se usan los valores de fábrica. Copia: {backup}",
            "The settings file was damaged, so defaults are in use. Copy: {backup}"
        );
        Ok((config, Some(note)))
    }

    pub fn load_profiles(&self) -> (Profiles, Option<String>) {
        let path = self.read_path(&self.profiles, "profiles.json");
        let raw: RawProfiles = match fs::read(&path) {
            Ok(data) => match serde_json::from_slice(&data) {
                Ok(raw) => raw,
                Err(error) => {
                    return (
                        Profiles::default(),
                        Some(format!(
                            "No se pudieron cargar los perfiles de {}. {error}",
                            path.display()
                        )),
                    );
                }
            },
            Err(error) if error.kind() == ErrorKind::NotFound => {
                return (Profiles::default(), None);
            }
            Err(error) => return (Profiles::default(), Some(error.to_string())),
        };
        let mut entries = BTreeMap::new();
        let mut skipped = Vec::new();
        for (name, entry) in raw.profiles {
            match serde_json::from_value::<Config>(entry) {
                Ok(mut config) => {
                    config.migrate();
                    if config.validate().is_ok() {
                        entries.insert(name, config);
                    } else {
                        skipped.push(name);
                    }
                }
                _ => skipped.push(name),
            }
        }
        let active = raw.active.filter(|name| entries.contains_key(name));
        let mut apps = raw.apps;
        apps.retain(|_, profile| entries.contains_key(profile));
        let note = (!skipped.is_empty())
            .then(|| format!("Perfiles con ajustes inválidos: {}", skipped.join(", ")));
        (
            Profiles {
                active,
                entries,
                apps,
            },
            note,
        )
    }

    pub fn export_diagnostics(
        &self,
        config: &Config,
        view: &crate::engine::Snapshot,
    ) -> Result<PathBuf> {
        let time = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_millis();
        let path = self
            .config
            .with_file_name(format!("KAudio-diagnostics-{time}.json"));
        let status = &view.boost;
        let data = serde_json::json!({
            "version": env!("CARGO_PKG_VERSION"), "unix_ms": time, "mode": config.mix_mode,
            "outputs": view.output_count, "applications": view.channels.len(),
            "session_audio_error": view.error.is_some(), "output_error": view.output_error.is_some(),
            "route_enabled": config.boost_enabled, "route_running": status.running,
            "route_error": status.error.is_some(), "rate_hz": status.rate, "frames": status.frames,
            "discontinuities": status.discontinuities, "ceiling_dbtp": config.boost_ceiling_db,
            "input_short_lufs": status.input.short_term, "output_short_lufs": status.output.short_term,
            "input_peak_dbtp": status.input.true_peak, "output_peak_dbtp": status.output.true_peak
        });
        write_json(&path, &data)?;
        Ok(path)
    }

    pub fn save_config(&self, config: &Config) -> Result<()> {
        config.validate()?;
        write_json(&self.config, config)
    }

    pub fn save_profiles(&self, profiles: &Profiles) -> Result<()> {
        write_json(&self.profiles, profiles)
    }

    pub fn activate_profile(
        &self,
        current: &Config,
        profiles: &Profiles,
        name: &str,
    ) -> Result<(Config, Profiles)> {
        let config = profiles.get(name)?.clone();
        self.replace(current, profiles, config, Some(name.to_owned()))
    }

    fn replace(
        &self,
        current: &Config,
        profiles: &Profiles,
        mut config: Config,
        active: Option<String>,
    ) -> Result<(Config, Profiles)> {
        config.keep_app_settings(current);
        let mut updated = profiles.clone();
        updated.active = active;
        self.save_config(&config)?;
        if let Err(error) = self.save_profiles(&updated) {
            self.save_config(current)
                .context("No se pudieron restaurar los ajustes anteriores")?;
            return Err(error);
        }
        Ok((config, updated))
    }

    fn previous(&self) -> PathBuf {
        self.config.with_file_name("before-auto-profile.json")
    }

    /// Anota los ajustes que sustituye un perfil automático, por si KAudio se cierra antes
    /// de devolverlos.
    pub fn save_previous(&self, previous: &Previous) -> Result<()> {
        write_json(&self.previous(), previous)
    }

    pub fn forget_previous(&self) {
        let _ = fs::remove_file(self.previous());
    }

    pub fn restore_previous(
        &self,
        current: &Config,
        profiles: &Profiles,
        previous: Previous,
    ) -> Result<(Config, Profiles)> {
        let active = previous
            .active
            .filter(|name| profiles.entries.contains_key(name));
        let restored = self.replace(current, profiles, previous.config, active)?;
        self.forget_previous();
        Ok(restored)
    }

    /// Devuelve los ajustes que quedaron pendientes en la sesión anterior.
    pub fn recover_previous(
        &self,
        current: Config,
        profiles: Profiles,
    ) -> Result<(Config, Profiles)> {
        let previous = fs::read(self.previous())
            .ok()
            .and_then(|data| serde_json::from_slice::<Previous>(&data).ok());
        match previous {
            Some(previous) => self.restore_previous(&current, &profiles, previous),
            None => Ok((current, profiles)),
        }
    }
}

/// Ajustes en uso antes de que una aplicación cargara su perfil.
#[derive(Clone, Deserialize, Serialize)]
pub struct Previous {
    pub config: Config,
    pub active: Option<String>,
}

fn write_json(path: &Path, data: &impl Serialize) -> Result<()> {
    let folder = path.parent().context("Ruta de configuración inválida")?;
    fs::create_dir_all(folder)?;
    let mut file = tempfile::NamedTempFile::new_in(folder)?;
    serde_json::to_writer_pretty(&mut file, data)?;
    file.write_all(b"\n")?;
    file.as_file().sync_all()?;
    file.persist(path)
        .with_context(|| path.display().to_string())?;
    Ok(())
}

#[derive(Deserialize)]
struct RawProfiles {
    active: Option<String>,
    #[serde(default)]
    profiles: BTreeMap<String, serde_json::Value>,
    #[serde(default)]
    apps: BTreeMap<String, String>,
}

#[derive(Clone, Serialize)]
pub struct Profiles {
    pub active: Option<String>,
    #[serde(rename = "profiles")]
    pub entries: BTreeMap<String, Config>,
    /// Perfil que se carga mientras cada aplicación tiene el audio abierto.
    #[serde(default)]
    pub apps: BTreeMap<String, String>,
}

impl Default for Profiles {
    fn default() -> Self {
        let mut gaming = Config::default();
        MixMode::Gaming.apply(&mut gaming);
        gaming.autopause_enabled = true;
        gaming.autopause_action = Response::Duck;
        gaming.autopause_voice_gate_db = -48.0;
        let mut chilling = Config::default();
        MixMode::Cinema.apply(&mut chilling);
        chilling.autopause_enabled = true;
        Self {
            active: None,
            entries: BTreeMap::from([("Gaming".into(), gaming), ("Chilling".into(), chilling)]),
            apps: BTreeMap::new(),
        }
    }
}

impl Profiles {
    pub fn get(&self, name: &str) -> Result<&Config> {
        self.entries
            .get(name)
            .with_context(|| format!("No existe el perfil «{name}»."))
    }

    pub fn remove(&mut self, name: &str) -> bool {
        self.apps.retain(|_, profile| profile != name);
        if self.active.as_deref() == Some(name) {
            self.active = None;
        }
        self.entries.remove(name).is_some()
    }

    pub fn rename(&mut self, from: &str, to: &str) -> Result<()> {
        let entry = self.get(from)?.clone();
        self.entries.remove(from);
        self.entries.insert(to.to_owned(), entry);
        for profile in self.apps.values_mut().chain(self.active.as_mut()) {
            if profile == from {
                *profile = to.to_owned();
            }
        }
        Ok(())
    }

    pub fn valid_name(name: &str) -> Result<&str> {
        let name = name.trim();
        ensure!(
            !name.is_empty() && name.chars().count() <= 40 && !name.chars().any(char::is_control),
            "Escribe un nombre de perfil de 1 a 40 caracteres."
        );
        Ok(name)
    }

    pub fn label(&self, config: &Config) -> String {
        if let Some((name, _)) = self
            .entries
            .iter()
            .find(|(_, saved)| saved.same_mix(config))
        {
            return name.clone();
        }
        match &self.active {
            Some(name) => crate::localized_format!("{name} · modificado", "{name} · modified"),
            None => tr("Sin perfil").into(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_configs_keep_their_levels_and_can_exclude_voice_apps() {
        let old = r#"{"target_db":-23.0,"autopause_enabled":true,"exclude":["discord.exe"]}"#;
        let config: Config = serde_json::from_str(old).unwrap();
        assert_eq!(config.target_db, -23.0);
        assert_eq!(config.mix_mode, MixMode::Custom);
        assert!(config.validate().is_ok());
        assert!(!config.manages("Discord.exe"));
    }

    #[test]
    fn migration_softens_previous_defaults_without_replacing_manual_settings() {
        let old = r#"{"mix_mode":"calls","min_gain_db":-30.0,"priority_duck_db":-17.0,
            "priority_confirm_ms":140.0,"priority_release_ms":1400.0,"target_db":-25.0,
            "app_priorities":{"player.exe":"background"}}"#;
        let mut config: Config = serde_json::from_str(old).unwrap();
        config.migrate();
        assert_eq!(config.priority_duck_db, -16.0);
        assert_eq!(config.min_gain_db, -12.0);
        assert_eq!(config.priority_confirm_ms, 240.0);
        assert_eq!(config.priority_release_ms, 1400.0);
        assert_eq!(config.target_db, -25.0);
        assert_eq!(config.role("player.exe"), Role::Background);
        let mut again = config.clone();
        again.migrate();
        assert_eq!(again, config);
    }

    #[test]
    fn replaces_shipped_gentle_values_and_keeps_the_manual_target() {
        let old = r#"{"tuning_revision":1,"mix_mode":"gentle","target_db":-42,"min_gain_db":-10,"output_limit_percent":35}"#;
        let mut config: Config = serde_json::from_str(old).unwrap();
        config.migrate();
        assert_eq!(config.min_gain_db, -18.0);
        assert_eq!(config.target_db, -42.0);
        assert_eq!(config.output_limit_percent, Some(35));
        let mut custom: Config = serde_json::from_str(&old.replace("-10", "-15")).unwrap();
        custom.migrate();
        assert_eq!(custom.min_gain_db, -15.0);
    }

    #[test]
    fn the_stronger_duck_replaces_only_the_shipped_value() {
        let load = |duck: &str| {
            let mut config: Config = serde_json::from_str(&format!(
                r#"{{"tuning_revision":3,"mix_mode":"balanced","priority_duck_db":{duck},"min_gain_db":-8.0}}"#
            ))
            .unwrap();
            config.migrate();
            config
        };
        assert_eq!(load("-6.0").priority_duck_db, -12.0);
        assert_eq!(load("-7.5").priority_duck_db, -7.5);
        assert_eq!(load("-6.0").min_gain_db, -8.0);
    }

    #[test]
    fn a_shared_original_volume_survives_until_the_last_session_ends() {
        let mut ledger = Ledger::default();
        for _ in 0..2 {
            ledger.join("app");
            ledger.hold("app", 0.8);
        }
        ledger.finish("app");
        assert_eq!(ledger.original("app"), Some(0.8));
        ledger.finish("app");
        assert_eq!(ledger.original("app"), None);
        ledger.join("app");
        ledger.hold("app", 0.8);
        ledger.leave("app");
        assert_eq!(ledger.original("app"), Some(0.8));
    }

    #[test]
    fn a_damaged_config_is_kept_aside_and_replaced() {
        let folder = tempfile::tempdir().unwrap();
        let files = Files::new(Some(folder.path().join("config.json")));
        fs::write(&files.config, "{ roto").unwrap();
        let (config, note) = files.load_or_recover().unwrap();
        assert_eq!(config, Config::default());
        assert!(note.is_some());
        let copies: Vec<_> = fs::read_dir(folder.path())
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .filter(|path| path.to_string_lossy().contains("config-backup-"))
            .collect();
        assert_eq!(copies.len(), 1);
        assert_eq!(fs::read_to_string(&copies[0]).unwrap(), "{ roto");
        assert!(files.load_or_recover().unwrap().1.is_none());
    }

    #[test]
    fn an_automatic_profile_gives_back_the_previous_settings_after_a_crash() {
        let folder = tempfile::tempdir().unwrap();
        let files = Files::new(Some(folder.path().join("config.json")));
        let mut before = Config::default();
        before.set_cap("music.exe", Some(30));
        let mut profiles = Profiles::default();
        profiles.apps.insert("game.exe".into(), "Gaming".into());
        files
            .save_previous(&Previous {
                config: before.clone(),
                active: None,
            })
            .unwrap();
        let (mut gaming, _) = files
            .activate_profile(&before, &profiles, "Gaming")
            .unwrap();
        assert_eq!(gaming.mix_mode, MixMode::Gaming);
        // Los atajos se activan durante la partida y no dependen del perfil.
        gaming.hotkeys = true;
        files.save_config(&gaming).unwrap();

        let (loaded, _) = files.load_profiles();
        assert_eq!(loaded.active.as_deref(), Some("Gaming"));
        assert_eq!(loaded.apps, profiles.apps);
        let (config, loaded) = files
            .recover_previous(files.load_config().unwrap(), loaded)
            .unwrap();
        assert!(config.hotkeys && config.same_mix(&before));
        assert_eq!(loaded.active, None);
        assert_eq!(files.load_config().unwrap(), config);
        assert!(!files.previous().exists());
    }

    #[test]
    fn app_rules_follow_a_renamed_profile_and_go_with_a_deleted_one() {
        let mut profiles = Profiles {
            active: Some("Gaming".into()),
            ..Profiles::default()
        };
        profiles.apps.insert("game.exe".into(), "Gaming".into());
        profiles.rename("Gaming", "Juegos").unwrap();
        assert_eq!(profiles.apps["game.exe"], "Juegos");
        assert_eq!(profiles.active.as_deref(), Some("Juegos"));
        assert!(profiles.remove("Juegos"));
        assert!(profiles.apps.is_empty() && profiles.active.is_none());
    }

    #[test]
    fn caps_ignore_case_and_reject_silence() {
        let mut config = Config::default();
        config.set_cap("Spotify.EXE", Some(40));
        assert_eq!(config.cap("spotify.exe"), Some(0.4));
        assert!(config.validate().is_ok());
        config.set_cap("spotify.exe", Some(0));
        assert!(config.validate().is_err());
        config.set_cap("spotify.exe", None);
        assert_eq!(config.cap("spotify.exe"), None);
    }

    #[test]
    fn clearing_manual_assignment_returns_to_the_mode_default() {
        let mut config = Config::default();
        MixMode::Calls.apply(&mut config);
        assert_eq!(config.role("discord.exe"), Role::Foreground);
        config.set_role("Discord.EXE", Role::Normal);
        assert_eq!(config.role("discord.exe"), Role::Normal);
        config.app_priorities.remove("discord.exe");
        assert_eq!(config.role("discord.exe"), Role::Foreground);
    }
}
