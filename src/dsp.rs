use crate::config::Config;

pub const SILENCE_DB: f32 = -120.0;

pub fn db(amp: f32) -> f32 {
    20.0 * amp.max(1e-6).log10()
}

pub fn amp(db: f32) -> f32 {
    if db <= SILENCE_DB {
        0.0
    } else {
        10.0_f32.powf(db / 20.0)
    }
}

pub fn smooth(current: f32, target: f32, elapsed_ms: f32, tau_ms: f32) -> f32 {
    if (target - current).abs() < 0.04 || tau_ms <= 0.0 {
        return target;
    }
    current + (target - current) * -(-elapsed_ms / tau_ms).exp_m1()
}

/// Por debajo de este margen, un pasaje cuenta como calma y no cambia el nivel aprendido.
const QUIET_BELOW_DB: f32 = 12.0;
/// Una calma más larga deja de ser una pausa y pasa a ser el nuevo nivel del programa.
const QUIET_AFTER_MS: f32 = 12_000.0;
/// Cuánto más pesa un momento a su nivel normal que uno en calma. Así un pico suelto no
/// reinicia la espera y un programa que ha bajado de verdad acaba midiéndose de nuevo.
const QUIET_DECAY: f32 = 4.0;
/// Una diferencia mayor que esta se corrige al momento.
const DEADBAND_DB: f32 = 2.0;
/// Una diferencia menor solo se corrige si dura.
const SMALL_ERROR_DB: f32 = 0.8;
const SMALL_ERROR_MS: f32 = 6000.0;
/// Subir despacio evita que el volumen respire entre escenas.
const MAX_RISE_DB_PER_S: f32 = 1.0;

/// Aprende el nivel habitual de una aplicación y propone un ajuste estable.
///
/// No persigue golpes ni pausas: el volumen de Windows cambia después de que suene
/// un transitorio, así que reaccionar a cada uno solo bajaría el sonido siguiente.
#[derive(Debug)]
pub struct Leveler {
    level_db: f32,
    audible_ms: f32,
    silent_ms: f32,
    quiet_ms: f32,
    gain_db: f32,
    /// Tiempo que lleva la corrección algo lejos de su objetivo, siempre hacia el mismo lado.
    error_ms: f32,
    moving: bool,
}

impl Default for Leveler {
    fn default() -> Self {
        Self {
            level_db: SILENCE_DB,
            audible_ms: 0.0,
            silent_ms: 0.0,
            quiet_ms: 0.0,
            gain_db: 0.0,
            error_ms: 0.0,
            moving: false,
        }
    }
}

#[derive(Clone, Copy)]
pub struct Reading {
    pub gain_db: f32,
    pub settling: bool,
    pub level_db: f32,
}

impl Leveler {
    pub fn resume(&mut self, gain_db: f32) {
        self.gain_db = gain_db;
    }

    /// `floor_db` es la reducción máxima y `slew` la velocidad de bajada en dB/s.
    pub fn update(
        &mut self,
        config: &Config,
        input_db: f32,
        floor_db: f32,
        slew: f32,
        elapsed_ms: f32,
    ) -> Reading {
        if input_db < config.gate_db {
            // El silencio conserva la corrección. Así el siguiente sonido no entra
            // alto para bajar de golpe un segundo después.
            self.silent_ms += elapsed_ms;
            if self.silent_ms >= config.reset_after_silence_ms {
                self.audible_ms = 0.0;
            }
            return self.reading(config);
        }
        self.silent_ms = 0.0;
        if self.audible_ms == 0.0 {
            self.level_db = input_db;
            self.quiet_ms = 0.0;
        }
        self.audible_ms += elapsed_ms;
        let settling = self.audible_ms < config.settle_ms;
        let calm = input_db < self.level_db - QUIET_BELOW_DB;
        self.quiet_ms = if calm {
            (self.quiet_ms + elapsed_ms).min(QUIET_AFTER_MS + 1000.0)
        } else {
            (self.quiet_ms - elapsed_ms * QUIET_DECAY).max(0.0)
        };
        if !calm || self.quiet_ms > QUIET_AFTER_MS || settling {
            let tau = if input_db > self.level_db {
                config.attack_ms
            } else {
                config.release_ms
            };
            // La medición inicial converge antes para empezar con un nivel realista.
            let tau = tau.min(self.audible_ms.max(300.0));
            self.level_db = smooth(self.level_db, input_db, elapsed_ms, tau);
        }
        if !settling {
            let margin = if config.sustained_detection { 1.0 } else { 3.0 };
            let excess = (self.level_db - config.target_db - margin).max(0.0);
            let desired = (-0.7 * excess).clamp(floor_db.min(0.0), 0.0);
            let distance = desired - self.gain_db;
            // El signo guarda el lado: un error que va y viene no se acumula.
            self.error_ms = if distance.abs() <= SMALL_ERROR_DB {
                0.0
            } else if self.error_ms * distance < 0.0 {
                elapsed_ms.copysign(distance)
            } else {
                self.error_ms + elapsed_ms.copysign(distance)
            };
            if distance.abs() > DEADBAND_DB || self.error_ms.abs() >= SMALL_ERROR_MS {
                self.moving = true;
            }
            if self.moving {
                let step = elapsed_ms / 1000.0;
                self.gain_db += distance.clamp(-slew * step, slew.min(MAX_RISE_DB_PER_S) * step);
                self.moving = (desired - self.gain_db).abs() > 0.1;
                if !self.moving {
                    self.error_ms = 0.0;
                }
            }
        }
        self.reading(config)
    }

    fn reading(&self, config: &Config) -> Reading {
        Reading {
            gain_db: self.gain_db,
            settling: self.audible_ms > 0.0 && self.audible_ms < config.settle_ms,
            level_db: self.level_db,
        }
    }
}

pub struct PeakLimiter {
    desired: f32,
    ceiling: f32,
    applied: f32,
}

impl PeakLimiter {
    pub fn new(desired: f32, ceiling: f32) -> Self {
        Self {
            desired,
            ceiling,
            applied: desired,
        }
    }

    pub fn process(&mut self, samples: &mut [f32], seconds: f32) -> (f32, f32) {
        // Recovery with a 180 ms time constant avoids jumping to full gain after one block.
        let release = self.applied + (self.desired - self.applied) * -(-seconds / 0.18).exp_m1();
        let (peak, applied) = amplify(samples, release, self.ceiling);
        self.applied = applied;
        (peak, applied)
    }
}

pub fn amplify(samples: &mut [f32], desired: f32, ceiling: f32) -> (f32, f32) {
    let mut peak: f32 = 0.0;
    for sample in samples.iter_mut() {
        if !sample.is_finite() {
            *sample = 0.0;
        }
        peak = peak.max(sample.abs());
    }
    let gain = desired.min(ceiling / peak);
    for sample in samples {
        *sample = (*sample * gain).clamp(-ceiling, ceiling);
    }
    (peak * gain, gain)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(leveler: &mut Leveler, config: &Config, level: f32, seconds: f32) -> Reading {
        let mut last = None;
        for _ in 0..(seconds * 20.0) as usize {
            last = Some(leveler.update(
                config,
                level,
                config.min_gain_db,
                config.slew_db_per_s,
                50.0,
            ));
        }
        last.expect("lecturas")
    }

    #[test]
    fn waits_before_changing_volume_and_keeps_the_trim_through_silence() {
        let config = Config::default();
        let mut leveler = Leveler::default();
        assert_eq!(run(&mut leveler, &config, -4.0, 1.0).gain_db, 0.0);
        let learned = run(&mut leveler, &config, -4.0, 20.0).gain_db;
        assert!(learned < -5.0, "{learned}");
        for pause in [3.0, 30.0, 300.0] {
            assert_eq!(
                run(&mut leveler, &config, SILENCE_DB, pause).gain_db,
                learned
            );
            // Al volver, el nivel sigue siendo el mismo desde el primer instante.
            let back = run(&mut leveler, &config, -4.0, 5.0).gain_db;
            assert!((back - learned).abs() < 0.2, "{back} {learned}");
        }
    }

    #[test]
    fn isolated_hits_do_not_lower_a_quiet_app() {
        let config = Config::default();
        let mut leveler = Leveler::default();
        for step in 0..20 * 60 {
            let level = if step % 40 == 0 { -1.0 } else { -24.0 };
            leveler.update(&config, level, -30.0, 3.0, 50.0);
        }
        assert_eq!(leveler.gain_db, 0.0);
    }

    #[test]
    fn a_short_calm_does_not_raise_the_volume_but_a_long_one_does() {
        let config = Config::default();
        let mut leveler = Leveler::default();
        let loud = run(&mut leveler, &config, -3.0, 30.0).gain_db;
        let calm = run(&mut leveler, &config, -30.0, 5.0).gain_db;
        assert_eq!(loud, calm);
        assert!(run(&mut leveler, &config, -30.0, 60.0).gain_db > loud + 4.0);
    }

    #[test]
    fn stray_peaks_do_not_freeze_the_level_of_a_calmer_program() {
        let config = Config::default();
        let mut leveler = Leveler::default();
        let loud = run(&mut leveler, &config, -3.0, 30.0).gain_db;
        for step in 0..20 * 90 {
            // Un pico suelto cada 8 segundos sobre un programa mucho más bajo.
            let level = if step % 160 < 2 { -12.0 } else { -28.0 };
            leveler.update(&config, level, -12.0, 2.5, 50.0);
        }
        assert!(leveler.gain_db > loud + 4.0, "{loud} {}", leveler.gain_db);
    }

    #[test]
    fn a_small_lasting_error_is_corrected_too() {
        let config = Config::default();
        let mut leveler = Leveler::default();
        let before = run(&mut leveler, &config, -6.0, 40.0).gain_db;
        // Dos decibelios más piden una corrección menor que el margen de reposo.
        let after = run(&mut leveler, &config, -4.0, 40.0).gain_db;
        assert!(after < before - 1.0, "{before} {after}");
    }

    #[test]
    fn respects_the_reduction_limit_and_speed() {
        let config = Config {
            target_db: -42.0,
            ..Config::default()
        };
        let mut leveler = Leveler::default();
        let mut previous = 0.0;
        for _ in 0..20 * 60 {
            let gain = leveler.update(&config, -3.0, -8.0, 2.0, 50.0).gain_db;
            assert!(previous - gain <= 0.1001);
            previous = gain;
        }
        assert!((previous + 8.0).abs() < 0.2);
    }

    #[test]
    fn limiter_recovers_gradually_after_a_loud_block() {
        let mut limiter = PeakLimiter::new(4.0, 0.8);
        let (_, first) = limiter.process(&mut [1.0, 0.5], 0.01);
        let (_, next) = limiter.process(&mut [0.01, 0.02], 0.01);
        assert_eq!(first, 0.8);
        assert!(next > first && next < 1.1);
    }

    #[test]
    fn boost_respects_ceiling_and_preserves_channel_ratio() {
        let mut samples = [-0.7, 0.35, f32::NAN];
        let (peak, applied) = amplify(&mut samples, amp(6.0), amp(-1.0));
        assert!(applied > 1.0);
        assert!((peak - amp(-1.0)).abs() < 1e-6);
        assert!((samples[0] + 2.0 * samples[1]).abs() < 1e-6);
        assert_eq!(samples[2], 0.0);
    }
}
