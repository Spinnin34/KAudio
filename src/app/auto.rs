//! Perfiles que se cargan mientras una aplicación tiene el audio abierto.
use std::time::{Duration, Instant};

use anyhow::Result;

use super::App;
use crate::config::{Previous, Profiles};

const STEP: Duration = Duration::from_secs(2);
/// Un juego puede cerrar su audio un momento al cambiar de dispositivo o de pantalla.
const GRACE: Duration = Duration::from_secs(12);

/// Perfil cargado por una aplicación.
pub(super) struct Auto {
    pub app: String,
    profile: String,
    /// Lo que había antes. Falta si después se eligió otro perfil a mano.
    pub previous: Option<Previous>,
    gone: Option<Instant>,
}

#[derive(Debug, PartialEq)]
enum Step {
    Keep,
    Enter(String, String),
    Leave,
}

fn next(
    auto: &mut Option<Auto>,
    profiles: &Profiles,
    running: impl Fn(&str) -> bool,
    now: Instant,
) -> Step {
    let Some(auto) = auto else {
        return profiles
            .apps
            .iter()
            .find(|(app, profile)| running(app) && profiles.entries.contains_key(*profile))
            .map_or(Step::Keep, |(app, profile)| {
                Step::Enter(app.clone(), profile.clone())
            });
    };
    if profiles.apps.get(&auto.app) != Some(&auto.profile) {
        return Step::Leave;
    }
    if running(&auto.app) {
        auto.gone = None;
        return Step::Keep;
    }
    let gone = *auto.gone.get_or_insert(now);
    if now.duration_since(gone) >= GRACE {
        Step::Leave
    } else {
        Step::Keep
    }
}

impl App {
    /// Próxima revisión, si hay algún perfil asociado a una aplicación.
    pub(super) fn auto_deadline(&self) -> Option<Instant> {
        (!self.profiles.apps.is_empty() || self.auto.is_some()).then_some(self.next_auto)
    }

    pub(super) fn follow_apps(&mut self, now: Instant) -> bool {
        if self.auto_deadline().is_none_or(|at| now < at) {
            return false;
        }
        self.next_auto = now + STEP;
        // Con los ajustes abiertos, cambiar de perfil dejaría el borrador desfasado.
        if self.settings.is_some() || self.profile_edit.is_some() {
            return false;
        }
        let view = self.engine.view();
        if view.revision == 0 || view.error.is_some() {
            return false;
        }
        let running = |app: &str| {
            view.channels
                .iter()
                .any(|channel| channel.name.to_lowercase() == app)
        };
        let result = match next(&mut self.auto, &self.profiles, running, now) {
            Step::Keep => return false,
            Step::Enter(app, profile) => self.enter_auto(app, profile),
            Step::Leave => self.leave_auto(),
        };
        if let Err(error) = result {
            self.notice = Some(format!("{error:#}"));
        }
        true
    }

    fn enter_auto(&mut self, app: String, profile: String) -> Result<()> {
        let previous = Previous {
            config: self.config.clone(),
            active: self.profiles.active.clone(),
        };
        // Si algo falla se anota igualmente, para no repetir el intento sin parar.
        self.auto = Some(Auto {
            app,
            profile: profile.clone(),
            previous: None,
            gone: None,
        });
        self.files.save_previous(&previous)?;
        if let Err(error) = self.switch_profile(&profile) {
            self.files.forget_previous();
            return Err(error);
        }
        if let Some(auto) = &mut self.auto {
            auto.previous = Some(previous);
        }
        Ok(())
    }

    fn leave_auto(&mut self) -> Result<()> {
        let Some(previous) = self.auto.take().and_then(|auto| auto.previous) else {
            return Ok(());
        };
        let (config, profiles) =
            self.files
                .restore_previous(&self.config, &self.profiles, previous)?;
        self.install(config, profiles);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_profile_lasts_while_its_app_is_open_and_survives_short_gaps() {
        let mut profiles = Profiles::default();
        profiles.apps.insert("game.exe".into(), "Gaming".into());
        let start = Instant::now();
        let mut auto = None;
        assert_eq!(next(&mut auto, &profiles, |_| false, start), Step::Keep);
        let entered = Step::Enter("game.exe".into(), "Gaming".into());
        assert_eq!(next(&mut auto, &profiles, |_| true, start), entered);
        auto = Some(Auto {
            app: "game.exe".into(),
            profile: "Gaming".into(),
            previous: None,
            gone: None,
        });
        let after = |seconds| start + Duration::from_secs(seconds);
        assert_eq!(next(&mut auto, &profiles, |_| false, after(1)), Step::Keep);
        assert_eq!(next(&mut auto, &profiles, |_| true, after(12)), Step::Keep);
        assert_eq!(next(&mut auto, &profiles, |_| false, after(14)), Step::Keep);
        assert_eq!(
            next(&mut auto, &profiles, |_| false, after(26)),
            Step::Leave
        );
        profiles.apps.clear();
        assert_eq!(next(&mut auto, &profiles, |_| true, after(27)), Step::Leave);
    }
}
