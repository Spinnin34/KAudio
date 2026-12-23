use crate::i18n::tr;
use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::{
    config::Config,
    dsp::{Leveler, SILENCE_DB, amp, db, smooth},
};

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    Background,
    #[default]
    Normal,
    Foreground,
}

impl Role {
    pub const ALL: [Self; 3] = [Self::Foreground, Self::Normal, Self::Background];

    pub fn label(self) -> &'static str {
        match self {
            Self::Foreground => tr("Primero"),
            Self::Normal => "Normal",
            Self::Background => tr("Fondo"),
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Self::Foreground => tr("Hace espacio para esta aplicación cuando se solapa con otras."),
            Self::Normal => tr("Cede algo de espacio a Primero y tiene paso sobre Fondo."),
            Self::Background => tr("Baja si compite con audio de mayor prioridad."),
        }
    }
}

#[derive(
    Clone, Copy, Debug, Default, Deserialize, Eq, Hash, PartialEq, Serialize, clap::ValueEnum,
)]
#[serde(rename_all = "snake_case")]
pub enum MixMode {
    #[default]
    Custom,
    Balanced,
    Calls,
    Gaming,
    Cinema,
    Gentle,
    Priorities,
    Shared,
}

struct Preset {
    target: f32,
    slew: f32,
    attack: f32,
    release: f32,
    min_gain: f32,
    duck: f32,
    confirm: f32,
    hold: f32,
    fade_out: f32,
    peak: f32,
    headroom: f32,
    output_limit: Option<u8>,
}

impl Default for Preset {
    fn default() -> Self {
        Self {
            target: -16.0,
            slew: 2.5,
            attack: 3500.0,
            release: 10_000.0,
            min_gain: -12.0,
            duck: -12.0,
            confirm: 300.0,
            hold: 2200.0,
            fade_out: 1800.0,
            peak: -2.0,
            headroom: -9.0,
            output_limit: None,
        }
    }
}

impl MixMode {
    pub const ALL: [Self; 8] = [
        Self::Balanced,
        Self::Shared,
        Self::Calls,
        Self::Gaming,
        Self::Cinema,
        Self::Gentle,
        Self::Priorities,
        Self::Custom,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Custom => tr("Personalizado"),
            Self::Balanced => tr("Equilibrado"),
            Self::Calls => tr("Conversaciones"),
            Self::Gaming => tr("Juego"),
            Self::Cinema => tr("Cine"),
            Self::Gentle => tr("Escucha suave"),
            Self::Priorities => tr("Solo prioridades"),
            Self::Shared => tr("Varias fuentes"),
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Self::Custom => tr("Usa los valores de tus ajustes."),
            Self::Balanced => tr("Corrige poco a poco los cambios que se mantienen."),
            Self::Calls => tr("Da más espacio a las llamadas y deja la música de fondo."),
            Self::Gaming => tr("Da prioridad al chat sin bajar de golpe el juego."),
            Self::Cinema => tr("Conserva los contrastes entre las escenas."),
            Self::Gentle => tr("Suaviza picos y limita al 35 % la salida principal de Windows."),
            Self::Priorities => tr("Cede espacio solo cuando dos prioridades compiten."),
            Self::Shared => tr("Deja espacio entre varias apps y conserva las fuentes suaves."),
        }
    }

    fn preset(self) -> Option<Preset> {
        Some(match self {
            Self::Custom => return None,
            Self::Balanced => Preset::default(),
            Self::Calls => Preset {
                target: -18.0,
                duck: -16.0,
                confirm: 240.0,
                hold: 2600.0,
                ..Preset::default()
            },
            Self::Gaming => Preset {
                target: -14.0,
                slew: 2.0,
                attack: 4500.0,
                release: 14_000.0,
                min_gain: -8.0,
                confirm: 240.0,
                hold: 2400.0,
                fade_out: 1500.0,
                peak: -1.0,
                headroom: -6.0,
                ..Preset::default()
            },
            Self::Cinema => Preset {
                target: -17.0,
                slew: 1.5,
                attack: 6000.0,
                release: 20_000.0,
                min_gain: -8.0,
                duck: -8.0,
                confirm: 380.0,
                fade_out: 2400.0,
                ..Preset::default()
            },
            Self::Gentle => Preset {
                target: -22.0,
                min_gain: -18.0,
                confirm: 360.0,
                peak: -8.0,
                headroom: -12.0,
                output_limit: Some(35),
                ..Preset::default()
            },
            Self::Priorities => Preset::default(),
            Self::Shared => Preset {
                target: -18.0,
                duck: -10.0,
                confirm: 360.0,
                headroom: -12.0,
                ..Preset::default()
            },
        })
    }

    pub fn apply(self, config: &mut Config) {
        config.mix_mode = self;
        let Some(preset) = self.preset() else { return };
        if self != Self::Priorities {
            config.target_db = preset.target;
        }
        config.gate_db = config.gate_db.min(config.target_db - 3.0);
        config.slew_db_per_s = preset.slew;
        config.attack_ms = preset.attack;
        config.release_ms = preset.release;
        config.min_gain_db = preset.min_gain.min(config.max_gain_db);
        config.priority_duck_db = preset.duck;
        config.priority_confirm_ms = preset.confirm;
        config.priority_hold_ms = preset.hold;
        config.priority_release_ms = preset.fade_out;
        config.peak_guard = true;
        config.peak_ceiling_db = preset.peak;
        config.mix_headroom_db = preset.headroom;
        config.dense_mix = self != Self::Priorities;
        config.output_limit_percent = preset.output_limit;
        if preset.output_limit.is_some() && config.boost_enabled {
            config.boost_gain_db = 0.0;
        }
        config.priorities_enabled = true;
    }

    /// La atenuación de fábrica anterior apenas se notaba. Un valor elegido a mano se conserva.
    pub fn migrate_shipped_duck(self, config: &mut Config) {
        let shipped = match self {
            Self::Calls => -9.0,
            Self::Cinema => -4.5,
            Self::Shared => -5.0,
            _ => -6.0,
        };
        if config.priority_duck_db == shipped {
            config.priority_duck_db = self.preset().unwrap_or_default().duck;
        }
    }

    /// Sustituye los valores de fábrica anteriores, que hacían oscilar el volumen.
    /// Lo que la persona haya cambiado a mano se conserva.
    pub fn migrate_shipped_values(self, config: &mut Config) {
        let preset = self.preset().unwrap_or_default();
        const DUCK: &[f32] = &[
            -17.0, -12.0, -11.0, -9.0, -8.0, -7.0, -6.0, -5.5, -5.0, -4.5,
        ];
        for (setting, shipped, new) in [
            (
                &mut config.attack_ms,
                &[
                    85.0, 95.0, 110.0, 150.0, 300.0, 320.0, 390.0, 400.0, 420.0, 620.0,
                ][..],
                preset.attack,
            ),
            (
                &mut config.release_ms,
                &[
                    1100.0, 1200.0, 1700.0, 1800.0, 1900.0, 2000.0, 2300.0, 2400.0, 2500.0, 2700.0,
                    3200.0, 3500.0,
                ],
                preset.release,
            ),
            (
                &mut config.slew_db_per_s,
                &[2.4, 3.0, 3.5, 4.0, 4.5, 6.0, 8.0, 9.0, 10.0],
                preset.slew,
            ),
            (
                &mut config.min_gain_db,
                &[-36.0, -30.0, -24.0, -10.0, -8.0, -7.0, -6.0],
                preset.min_gain,
            ),
            (&mut config.priority_duck_db, DUCK, preset.duck),
            (
                &mut config.priority_confirm_ms,
                &[140.0, 240.0, 280.0, 300.0, 360.0, 380.0],
                preset.confirm,
            ),
            (
                &mut config.priority_hold_ms,
                &[400.0, 550.0, 700.0, 720.0, 800.0, 900.0, 1050.0],
                preset.hold,
            ),
            (
                &mut config.priority_release_ms,
                &[950.0, 1200.0, 1500.0, 1750.0, 1800.0],
                preset.fade_out,
            ),
            (
                &mut config.peak_ceiling_db,
                &[-11.0, -7.0, -6.0, -5.0],
                preset.peak,
            ),
            (
                &mut config.mix_headroom_db,
                &[-15.0, -12.0],
                preset.headroom,
            ),
            (&mut config.reset_after_silence_ms, &[5000.0], 60_000.0),
            (&mut config.refresh_interval_ms, &[850.0, 1000.0], 5000.0),
        ] {
            if shipped.contains(setting) {
                *setting = new;
            }
        }
        config.min_gain_db = config.min_gain_db.min(config.max_gain_db);
        if self != Self::Custom && [-17.0, -18.0, -19.0, -23.0].contains(&config.target_db) {
            config.target_db = preset.target;
        }
    }
}

struct Source {
    present: bool,
    role: Role,
    input_db: f32,
    planned_db: f32,
    reference_db: f32,
    evidence_ms: f32,
    remaining_ms: f32,
    active: bool,
}

impl Source {
    fn new(role: Role) -> Self {
        Self {
            present: false,
            role,
            input_db: SILENCE_DB,
            planned_db: SILENCE_DB,
            reference_db: SILENCE_DB,
            evidence_ms: 0.0,
            remaining_ms: 0.0,
            active: false,
        }
    }

    fn update(&mut self, elapsed: f32, config: &Config) {
        let threshold = config.priority_gate_db - if self.active { 3.0 } else { 0.0 };
        if self.input_db >= threshold {
            self.evidence_ms = (self.evidence_ms + elapsed).min(config.priority_confirm_ms);
            if self.evidence_ms >= config.priority_confirm_ms {
                self.active = true;
                self.remaining_ms = config.priority_hold_ms;
            }
            self.reference_db = if self.reference_db <= SILENCE_DB {
                self.planned_db
            } else {
                let tau = if self.planned_db > self.reference_db {
                    210.0
                } else {
                    850.0
                };
                smooth(self.reference_db, self.planned_db, elapsed, tau)
            };
        } else {
            self.evidence_ms = (self.evidence_ms - elapsed * 1.7).max(0.0);
            self.remaining_ms = (self.remaining_ms - elapsed).max(0.0);
            self.active &= self.remaining_ms > 0.0;
            if !self.active && self.evidence_ms == 0.0 {
                self.reference_db = SILENCE_DB;
            }
        }
    }
}

#[derive(Default)]
pub struct OutputMix {
    sources: HashMap<String, Source>,
    pub active_priority: Option<Role>,
    focus_name: Option<String>,
    focus_db: f32,
    competing_power: f32,
    strongest_db: f32,
    density_db: f32,
}

impl OutputMix {
    pub fn begin(&mut self) {
        for source in self.sources.values_mut() {
            source.present = false;
            source.input_db = SILENCE_DB;
            source.planned_db = SILENCE_DB;
        }
    }

    pub fn observe(&mut self, name: &str, role: Role, input_db: f32, planned_db: f32) {
        let source = match self.sources.get_mut(name) {
            Some(source) => source,
            None => self
                .sources
                .entry(name.to_owned())
                .or_insert_with(|| Source::new(role)),
        };
        source.present = true;
        source.role = role;
        source.input_db = source.input_db.max(input_db);
        source.planned_db = source.planned_db.max(planned_db);
    }

    pub fn update(&mut self, elapsed: f32, config: &Config) {
        self.sources.retain(|_, source| source.present);
        self.active_priority = None;
        self.focus_db = SILENCE_DB;
        self.strongest_db = SILENCE_DB;
        self.competing_power = 0.0;
        let mut count = 0;
        let mut sum_power = 0.0;
        for source in self.sources.values_mut() {
            source.update(elapsed, config);
            if !source.active {
                continue;
            }
            if config.priorities_enabled && source.role > Role::Background {
                match self.active_priority {
                    Some(tier) if tier == source.role => {
                        self.focus_db = self.focus_db.max(source.reference_db);
                    }
                    Some(tier) if tier > source.role => {}
                    _ => {
                        self.active_priority = Some(source.role);
                        self.focus_db = source.reference_db;
                    }
                }
            }
            if source.reference_db >= -42.0 {
                let amplitude = amp(source.reference_db);
                sum_power += amplitude * amplitude;
                count += 1;
                self.strongest_db = self.strongest_db.max(source.reference_db);
            }
        }
        let focus = self
            .sources
            .iter()
            .filter(|(_, s)| s.active && Some(s.role) == self.active_priority)
            .max_by(|(a_name, a), (b_name, b)| {
                a.reference_db
                    .total_cmp(&b.reference_db)
                    .then_with(|| b_name.cmp(a_name))
            });
        match focus {
            Some((name, _)) if self.focus_name.as_ref() != Some(name) => {
                self.focus_name = Some(name.clone())
            }
            None => self.focus_name = None,
            _ => {}
        }
        for source in self
            .sources
            .values()
            .filter(|s| s.active && self.active_priority.is_some_and(|tier| s.role < tier))
        {
            self.competing_power += amp(source.reference_db).powi(2);
        }
        let target = if config.dense_mix && count >= 3 {
            (config.mix_headroom_db - db(sum_power.sqrt())).clamp(-3.0, 0.0)
        } else {
            0.0
        };
        let tau = if target < self.density_db {
            1500.0
        } else {
            4000.0
        };
        self.density_db = smooth(self.density_db, target, elapsed, tau);
    }

    pub fn focus_name(&self) -> Option<&str> {
        self.focus_name.as_deref()
    }

    pub fn empty(&self) -> bool {
        self.sources.is_empty()
    }

    pub fn adjustments(&self, name: &str, config: &Config) -> (f32, f32) {
        let Some(source) = self.sources.get(name).filter(|source| source.active) else {
            return (0.0, 0.0);
        };
        let duck = if self.active_priority.is_some_and(|tier| tier > source.role) {
            // Dos fuentes del mismo nivel se tapan: la que cede queda claramente por debajo.
            let distance = (-config.priority_duck_db).clamp(3.0, 18.0);
            let separation = if source.role == Role::Background {
                distance
            } else {
                distance * 0.7
            };
            // Comparable backgrounds mask speech together; protect quiet ambience.
            let relative = source.reference_db - self.focus_db;
            let contribution = ((relative + separation + 4.0) / 4.0).clamp(0.0, 1.0);
            let combined = db(self.competing_power.sqrt().max(1e-6));
            let masking = (combined - source.reference_db).clamp(0.0, 6.0) * contribution;
            let needed = self.focus_db - source.reference_db - separation - masking;
            needed.clamp(config.priority_duck_db, 0.0)
        } else {
            0.0
        };
        let density =
            if source.role != Role::Foreground && source.reference_db > self.strongest_db - 9.0 {
                self.density_db
            } else {
                0.0
            };
        (duck, density)
    }
}

/// Margen que el control de picos puede añadir a la nivelación.
const PEAK_ROOM_DB: f32 = 6.0;
/// En un juego los picos son golpes y explosiones: se tocan lo mínimo.
const GAME_PEAK_ROOM_DB: f32 = 2.0;
const GAME_FLOOR_DB: f32 = -8.0;
const GAME_SLEW_DB_PER_S: f32 = 1.5;

#[derive(Clone, Copy, Default)]
pub struct Gain {
    level_db: f32,
    crowd_db: f32,
    peak_db: f32,
    duck_db: f32,
    pub ducking: bool,
    pub crowded: bool,
    pub settling: bool,
}

impl Gain {
    /// Entre las correcciones de nivel manda la más fuerte. La prioridad se suma: se calcula
    /// sobre el nivel ya corregido y, si no, una aplicación nivelada no cedería nada.
    pub fn reduction_db(self) -> f32 {
        self.level_db.min(self.crowd_db).min(self.peak_db).min(0.0) + self.duck_db.min(0.0)
    }

    pub fn target(self, baseline: f32) -> f32 {
        baseline * amp(self.reduction_db())
    }

    pub fn limits_peak(self) -> bool {
        self.peak_db + 0.2 < self.level_db.min(self.crowd_db)
    }
}

pub struct ChannelMix {
    leveler: Leveler,
    /// Aplica límites prudentes para conservar la dinámica del juego.
    pub game: bool,
    /// La persona eligió su volumen en KAudio: se respeta su nivel.
    pub manual: bool,
    level_db: f32,
    duck_db: f32,
    duck_goal_db: f32,
    crowd_db: f32,
    peak_db: f32,
    over_db: f32,
    over_ms: f32,
    calm_ms: f32,
    settling: bool,
}

impl Default for ChannelMix {
    fn default() -> Self {
        Self {
            leveler: Leveler::default(),
            game: false,
            manual: false,
            level_db: 0.0,
            duck_db: 0.0,
            duck_goal_db: 0.0,
            crowd_db: 0.0,
            peak_db: 0.0,
            over_db: SILENCE_DB,
            over_ms: 0.0,
            calm_ms: 0.0,
            settling: false,
        }
    }
}

impl ChannelMix {
    /// Continúa desde la reducción que ya tenía la aplicación, sin dar un salto.
    pub fn resume(&mut self, reduction_db: f32) {
        self.level_db = reduction_db.min(0.0);
        self.leveler.resume(self.level_db);
    }

    pub fn prepare(&mut self, config: &Config, peak_db: f32, baseline: f32, elapsed: f32) -> f32 {
        let input_db = (db(baseline) + peak_db).max(SILENCE_DB);
        let (floor, slew) = if self.game {
            (
                config.min_gain_db.max(GAME_FLOOR_DB),
                config.slew_db_per_s.min(GAME_SLEW_DB_PER_S),
            )
        } else {
            (config.min_gain_db, config.slew_db_per_s)
        };
        let reading = self.leveler.update(config, input_db, floor, slew, elapsed);
        let leveling = config.mix_mode != MixMode::Priorities && !self.manual;
        let target = if leveling { reading.gain_db } else { 0.0 };
        let step = 6.0 * elapsed / 1000.0;
        self.level_db += (target - self.level_db).clamp(-step, step);
        self.settling = leveling && reading.settling;
        self.guard_peaks(config, input_db, elapsed);

        if input_db < config.gate_db {
            input_db
        } else {
            // El nivel aprendido describe mejor el programa que una lectura suelta.
            input_db.max(reading.level_db) + self.level_db.min(self.peak_db)
        }
    }

    /// Baja un programa cuyos picos superan el techo una y otra vez. Un golpe suelto
    /// ya ha sonado cuando se mide, así que no provoca ningún cambio.
    fn guard_peaks(&mut self, config: &Config, input_db: f32, elapsed: f32) {
        let room = if self.game {
            GAME_PEAK_ROOM_DB
        } else {
            PEAK_ROOM_DB
        };
        let floor = self.level_db - room;
        let over = config.peak_guard
            && !self.manual
            && input_db + self.level_db.min(self.peak_db) > config.peak_ceiling_db + 0.5;
        if over {
            self.over_ms = (self.over_ms + elapsed).min(600.0);
            self.over_db = if self.over_db <= SILENCE_DB {
                input_db
            } else {
                self.over_db + (input_db - self.over_db) * 0.25
            };
        } else {
            self.over_ms = (self.over_ms - elapsed * 0.08).max(0.0);
        }
        if over && self.over_ms >= 300.0 {
            self.calm_ms = 0.0;
            let wanted = (config.peak_ceiling_db - self.over_db).clamp(floor, 0.0);
            let step = 4.0 * elapsed / 1000.0;
            if wanted < self.peak_db {
                self.peak_db = (self.peak_db - step).max(wanted);
            }
        } else {
            self.calm_ms += elapsed;
            if self.calm_ms > 15_000.0 || !config.peak_guard || self.manual {
                self.peak_db = (self.peak_db + 0.5 * elapsed / 1000.0).min(0.0);
                if self.peak_db == 0.0 {
                    self.over_db = SILENCE_DB;
                }
            }
        }
        // Una nivelación menor también reduce lo que puede restar el control de picos.
        if self.peak_db < floor {
            self.peak_db = (self.peak_db + 2.0 * elapsed / 1000.0).min(floor);
        }
    }

    pub fn finish(&mut self, config: &Config, duck: f32, density: f32, elapsed: f32) -> Gain {
        if duck < -0.3 {
            // Mientras dura la prioridad, el fondo se queda quieto en su nivel más bajo.
            self.duck_goal_db = duck.min(self.duck_goal_db + 0.3 * elapsed / 1000.0);
        } else {
            self.duck_goal_db = 0.0;
        }
        let fade_ms = if self.duck_goal_db < self.duck_db {
            560.0
        } else {
            config.priority_release_ms
        };
        self.duck_db = smooth(self.duck_db, self.duck_goal_db, elapsed, fade_ms / 3.0);
        self.crowd_db = smooth(self.crowd_db, density, elapsed, 1500.0);
        let other = self.level_db.min(self.peak_db);
        Gain {
            level_db: self.level_db,
            crowd_db: self.crowd_db,
            peak_db: self.peak_db,
            duck_db: self.duck_db,
            settling: self.settling,
            ducking: self.duck_db < -0.2,
            crowded: self.crowd_db < -0.2 && self.crowd_db < other,
        }
    }
}

pub fn relative_gain(before: f32, after: f32) -> f32 {
    if before <= 1e-6 {
        0.0
    } else {
        db(after / before).min(0.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pass(mix: &mut OutputMix, sources: &[(&str, Role, f32)], elapsed: f32, config: &Config) {
        mix.begin();
        for &(name, role, level) in sources {
            mix.observe(name, role, level, level);
        }
        mix.update(elapsed, config);
    }

    #[test]
    fn short_pings_do_not_confirm_even_when_they_alternate_across_apps() {
        let mut mix = OutputMix::default();
        let config = Config::default();
        for index in 0..20 {
            let a = if index % 2 == 0 { -8.0 } else { SILENCE_DB };
            let b = if index % 2 == 0 { SILENCE_DB } else { -8.0 };
            pass(
                &mut mix,
                &[("a", Role::Foreground, a), ("b", Role::Foreground, b)],
                70.0,
                &config,
            );
        }
        assert_eq!(mix.active_priority, None);
    }

    #[test]
    fn locks_focus_across_a_short_gap_and_leaves_quiet_sources_alone() {
        let mut mix = OutputMix::default();
        let config = Config::default();
        pass(
            &mut mix,
            &[
                ("voice", Role::Foreground, -15.0),
                ("music", Role::Background, -13.0),
                ("ambience", Role::Background, -35.0),
            ],
            400.0,
            &config,
        );
        assert_eq!(mix.active_priority, Some(Role::Foreground));
        assert_eq!(mix.adjustments("music", &config).0, config.priority_duck_db);
        assert_eq!(mix.adjustments("ambience", &config).0, 0.0);
        pass(
            &mut mix,
            &[
                ("voice", Role::Foreground, SILENCE_DB),
                ("music", Role::Background, -13.0),
            ],
            200.0,
            &config,
        );
        assert_eq!(mix.active_priority, Some(Role::Foreground));
        pass(
            &mut mix,
            &[("music", Role::Background, -13.0)],
            50.0,
            &config,
        );
        assert_eq!(mix.active_priority, None);
    }

    #[test]
    fn eight_overlapping_apps_keep_foreground_and_quiet_ambience_clear() {
        let config = Config::default();
        let mut mix = OutputMix::default();
        let mut sources = [
            ("call", Role::Foreground, -18.0),
            ("music", Role::Background, -21.0),
            ("game", Role::Normal, -20.0),
            ("radio", Role::Background, -22.0),
            ("browser", Role::Normal, -22.0),
            ("stream", Role::Background, -20.0),
            ("ambience", Role::Background, -47.0),
            ("alert", Role::Normal, -24.0),
        ];
        for _ in 0..40 {
            pass(&mut mix, &sources, 50.0, &config);
        }
        assert_eq!(mix.focus_name(), Some("call"));
        assert_eq!(mix.adjustments("call", &config), (0.0, 0.0));
        assert_eq!(mix.adjustments("ambience", &config), (0.0, 0.0));
        assert!(mix.adjustments("music", &config).0 < -3.0);
        sources[0].2 = SILENCE_DB;
        for _ in 0..5 {
            pass(&mut mix, &sources, 50.0, &config);
        }
        assert_eq!(mix.active_priority, Some(Role::Foreground));
        for _ in 0..40 {
            pass(&mut mix, &sources, 50.0, &config);
        }
        assert_eq!(mix.active_priority, Some(Role::Normal));
    }

    #[test]
    fn density_adjusts_only_comparable_sources_and_counts_apps_not_sessions() {
        let cfg = Config::default();
        let mut mix = OutputMix::default();
        pass(
            &mut mix,
            &[
                ("one", Role::Normal, -5.0),
                ("two", Role::Normal, -7.0),
                ("one", Role::Normal, -5.0),
                ("faint", Role::Normal, -36.0),
            ],
            500.0,
            &cfg,
        );
        assert_eq!(mix.adjustments("faint", &cfg).1, 0.0);
        let loud = mix.adjustments("one", &cfg).1;
        assert!((-3.0..=-0.4).contains(&loud));
        let mut twice = OutputMix::default();
        pass(
            &mut twice,
            &[
                ("one", Role::Normal, -5.0),
                ("one", Role::Normal, -6.0),
                ("two", Role::Normal, -5.0),
            ],
            500.0,
            &cfg,
        );
        assert_eq!(twice.adjustments("one", &cfg).1, 0.0);
    }

    #[test]
    fn only_priority_adds_to_leveling_and_it_starts_with_a_small_step() {
        let plan = Gain {
            level_db: -5.0,
            crowd_db: -3.0,
            peak_db: -4.0,
            duck_db: -6.0,
            ..Gain::default()
        };
        assert!((plan.target(0.7) - 0.7 * amp(-11.0)).abs() < 0.00001);
        let config = Config::default();
        let mut mix = ChannelMix::default();
        let first = mix.finish(&config, -6.0, -2.0, 50.0);
        assert!(relative_gain(1.0, first.target(1.0)) > -1.6);
        let next = mix.finish(&config, 0.0, 0.0, 50.0);
        assert!(relative_gain(1.0, next.target(1.0)) < -0.7);
    }

    fn play(mix: &mut ChannelMix, config: &Config, levels: &[f32]) -> Vec<f32> {
        levels
            .iter()
            .map(|level| {
                mix.prepare(config, *level, 1.0, 50.0);
                mix.finish(config, 0.0, 0.0, 50.0).reduction_db()
            })
            .collect()
    }

    fn combat(seconds: usize) -> Vec<f32> {
        (0..seconds * 20)
            .map(|step| match step % 400 {
                280.. => -30.0 + (step % 7) as f32,
                at if at % 12 < 2 => -2.0,
                _ => -20.0 + (step % 5) as f32,
            })
            .collect()
    }

    #[test]
    fn game_combat_keeps_a_steady_volume_in_every_mode() {
        for mode in MixMode::ALL {
            let mut config = Config::default();
            mode.apply(&mut config);
            let mut mix = ChannelMix {
                game: true,
                ..ChannelMix::default()
            };
            let gains = play(&mut mix, &config, &combat(180));
            let steady = &gains[gains.len() / 3..];
            let low = steady.iter().copied().fold(f32::MAX, f32::min);
            let high = steady.iter().copied().fold(f32::MIN, f32::max);
            assert!(high - low < 2.0, "{mode:?} oscila {} dB", high - low);
            assert!(
                low >= GAME_FLOOR_DB - GAME_PEAK_ROOM_DB - 0.01,
                "{mode:?} {low}"
            );
        }
    }

    #[test]
    fn one_loud_hit_never_moves_the_volume() {
        let mut config = Config::default();
        MixMode::Gentle.apply(&mut config);
        let mut mix = ChannelMix::default();
        let mut levels = vec![-28.0; 200];
        levels[100] = 0.0;
        levels[101] = -1.0;
        assert!(
            play(&mut mix, &config, &levels)
                .iter()
                .all(|gain| *gain == 0.0)
        );
    }

    #[test]
    fn repeated_peaks_are_reduced_slowly_and_stay_reduced() {
        let config = Config {
            mix_mode: MixMode::Balanced,
            target_db: -0.5,
            peak_ceiling_db: -6.0,
            ..Config::default()
        };
        let mut mix = ChannelMix::default();
        let gains = play(&mut mix, &config, &[-1.0; 200]);
        assert!(
            gains
                .windows(2)
                .all(|pair| (pair[1] - pair[0]).abs() < 0.21)
        );
        assert!((gains.last().unwrap() + 5.0).abs() < 0.6);
        let pause = play(&mut mix, &config, &[SILENCE_DB; 100]);
        assert_eq!(pause.first(), pause.last());
    }

    #[test]
    fn a_manual_volume_is_left_alone() {
        let config = Config::default();
        let mut mix = ChannelMix {
            manual: true,
            ..ChannelMix::default()
        };
        assert!(
            play(&mut mix, &config, &[-1.0; 600])
                .iter()
                .all(|gain| *gain == 0.0)
        );
    }

    #[test]
    fn background_drops_clearly_below_the_first_app_and_comes_back() {
        // Voz y música igual de altas: la música ya está nivelada cuando empieza la voz.
        let config = Config::default();
        let mut output = OutputMix::default();
        let mut music = ChannelMix::default();
        let mut run = |voice: f32, seconds: usize| {
            let mut gain = 0.0;
            for _ in 0..seconds * 20 {
                output.begin();
                let planned = music.prepare(&config, -6.0, 1.0, 50.0);
                output.observe("music", Role::Background, -6.0, planned);
                output.observe("voice", Role::Foreground, voice, voice);
                output.update(50.0, &config);
                let (duck, density) = output.adjustments("music", &config);
                gain = music.finish(&config, duck, density, 50.0).reduction_db();
            }
            gain
        };
        let alone = run(SILENCE_DB, 30);
        assert!(alone < -4.0, "{alone}");
        let under = run(-14.0, 2);
        assert!(under < alone - 9.0, "{alone} {under}");
        let back = run(SILENCE_DB, 8);
        assert!((back - alone).abs() < 1.0, "{alone} {back}");
    }

    #[test]
    fn a_ducked_app_stays_still_while_levels_fluctuate() {
        let config = Config::default();
        let mut mix = ChannelMix::default();
        let gains: Vec<_> = (0..400)
            .map(|step| {
                let duck = if step % 9 < 4 { -6.0 } else { -3.5 };
                mix.finish(&config, duck, 0.0, 50.0).reduction_db()
            })
            .collect();
        let settled = &gains[60..];
        let low = settled.iter().copied().fold(f32::MAX, f32::min);
        let high = settled.iter().copied().fold(f32::MIN, f32::max);
        assert!(high - low < 0.3, "{low} {high}");
    }

    #[test]
    fn presets_keep_priorities_and_gentle_keeps_the_output_cap() {
        let mut config = Config::default();
        config.set_role("PLAYER.exe", Role::Background);
        MixMode::Gentle.apply(&mut config);
        assert_eq!(config.role("player.exe"), Role::Background);
        assert_eq!(config.output_limit_percent, Some(35));
        assert!(config.validate().is_ok());
        MixMode::Shared.apply(&mut config);
        assert_eq!(config.output_limit_percent, None);
        assert!(config.dense_mix);
        assert_eq!(config.role("player.exe"), Role::Background);
    }
}
