use crate::i18n::tr;
use std::{collections::HashMap, sync::mpsc, thread};

use anyhow::{Result, ensure};
use egui::{self, Align, Context, Layout, Ui, vec2};

use crate::{
    audio::Audio,
    config::{Config, Profiles, Response, split_names},
    dsp::db,
    platform::{self, Apartment},
};

use super::{App, hotkeys::Shortcut, style::*};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    Levels,
    Boost,
    Protection,
    Priority,
    Voice,
    Profiles,
    Window,
}

impl Tab {
    fn all() -> [(Self, &'static str); 7] {
        [
            (Self::Levels, tr("Niveles")),
            (Self::Protection, tr("Escucha")),
            (Self::Boost, tr("Salida procesada")),
            (Self::Priority, tr("Prioridad")),
            (Self::Voice, tr("Voz")),
            (Self::Profiles, tr("Perfiles")),
            (Self::Window, tr("Ventana")),
        ]
    }
}

type Devices = Vec<(String, String)>;

pub struct Settings {
    draft: Config,
    tab: Tab,
    text: HashMap<&'static str, String>,
    voice_new: String,
    preview: Option<crate::preview::Preview>,
    devices: Devices,
    loading: Option<mpsc::Receiver<Result<Devices>>>,
    selected: Option<String>,
    error: Option<String>,
}

impl Settings {
    fn new(draft: Config, selected: Option<String>) -> Self {
        Self {
            draft,
            tab: Tab::Levels,
            text: HashMap::new(),
            voice_new: String::new(),
            preview: None,
            devices: vec![],
            loading: None,
            selected,
            error: None,
        }
    }

    pub(super) fn waiting_for_devices(&self) -> bool {
        self.loading.is_some() || self.preview.is_some()
    }

    fn load_devices(&mut self) {
        let (sender, receiver) = mpsc::channel();
        if let Err(error) = thread::Builder::new()
            .name("kaudio-devices".into())
            .spawn(move || {
                let result = (|| {
                    let _apartment = Apartment::open()?;
                    Ok(Audio::open()?
                        .list_devices()?
                        .into_iter()
                        .map(|device| (device.id, device.name))
                        .collect())
                })();
                let _ = sender.send(result);
            })
        {
            self.error = Some(error.to_string());
        } else {
            self.loading = Some(receiver);
        }
    }

    fn levels(&mut self, ui: &mut Ui) {
        let config = &mut self.draft;
        number(ui, tr("Nivel objetivo"), "dBFS", &mut config.target_db, 0.1);
        toggle(
            ui,
            &mut config.sustained_detection,
            tr("Detectar sonido sostenido"),
        )
        .on_hover_text(tr("Estima la continuidad de la señal además de sus picos."));
        number(
            ui,
            tr("Umbral de silencio"),
            "dBFS",
            &mut config.gate_db,
            0.1,
        );
        number(
            ui,
            tr("Límite de reducción"),
            "dB",
            &mut config.min_gain_db,
            0.1,
        );
        number(
            ui,
            tr("Corrección máxima"),
            "dB",
            &mut config.max_gain_db,
            0.1,
        );
        number(
            ui,
            tr("Velocidad de corrección"),
            "dB/s",
            &mut config.slew_db_per_s,
            0.1,
        );
        number(ui, tr("Ataque"), "ms", &mut config.attack_ms, 5.0);
        number(ui, tr("Relajación"), "ms", &mut config.release_ms, 5.0);
        number(ui, tr("Medición inicial"), "ms", &mut config.settle_ms, 5.0);
        number(
            ui,
            tr("Reiniciar medición tras silencio"),
            "ms",
            &mut config.reset_after_silence_ms,
            5.0,
        );
        number(
            ui,
            tr("Lectura de señal"),
            "ms",
            &mut config.poll_interval_ms,
            1.0,
        );
        number(
            ui,
            tr("Actualizar aplicaciones"),
            "ms",
            &mut config.refresh_interval_ms,
            5.0,
        );
        list(
            ui,
            tr("Solo estas aplicaciones"),
            &mut self.text,
            &mut config.include_only,
        );
        list(
            ui,
            tr("Excluir aplicaciones"),
            &mut self.text,
            &mut config.exclude,
        );
    }

    fn preview_controls(&mut self, ui: &mut Ui) {
        ui.add_space(4.0);
        ui.separator();
        ui.add_space(4.0);
        ui.label(title(tr("Prueba de voz y música"), 17.0));
        ui.label(meta(tr(
            "Escucha la misma frase con y sin prioridad de voz en la salida elegida.",
        )));
        ui.horizontal_wrapped(|ui| {
            for (balanced, label) in [
                (false, tr("Mezcla original")),
                (true, tr("Voz en primer plano")),
            ] {
                if ui.add(button(label)).clicked() {
                    self.preview = None;
                    match crate::preview::Preview::start(
                        self.draft.clone(),
                        balanced,
                        crate::i18n::english(),
                    ) {
                        Ok(preview) => self.preview = Some(preview),
                        Err(error) => self.error = Some(error.to_string()),
                    }
                }
            }
            if self.preview.is_some() && ui.add(button(tr("Detener prueba"))).clicked() {
                self.preview = None;
            }
        });
    }

    fn boost(&mut self, ui: &mut Ui, current: &crate::engine::Snapshot) {
        let config = &mut self.draft;
        toggle(
            ui,
            &mut config.boost_enabled,
            tr("Procesar la mezcla de esta salida"),
        );
        ui.label(meta(tr("Envía las apps a la salida de origen. KAudio captura su mezcla compartida y la reproduce en una o dos salidas físicas. La ganancia de 0 dB respeta el volumen original.")));
        ui.add_space(4.0);
        device(
            ui,
            tr("Origen"),
            &self.devices,
            &mut config.boost_source_device,
            tr("Elige un dispositivo"),
        );
        let mut chosen = config.boost_output_device.clone();
        device(
            ui,
            tr("Salida 1"),
            &self.devices,
            &mut chosen,
            tr("Salida predeterminada"),
        );
        if chosen != config.boost_output_device {
            config.select_output(chosen);
        }
        device(
            ui,
            tr("Salida 2 (opcional)"),
            &self.devices,
            &mut config.boost_output_device2,
            tr("Ninguna (usar una salida)"),
        );
        toggle(ui, &mut config.keep_output_on_pause, tr("Mantener la salida al pausar la nivelación"))
            .on_hover_text(tr("Conserva la ruta al dispositivo elegido y el limitador. Si se desconecta, KAudio esperará a que vuelva."));
        if config.boost_source_device.is_empty()
            && let Some((id, _)) = self
                .devices
                .iter()
                .find(|(_, name)| name.to_lowercase().contains("kaudio"))
            && ui.button(tr("Usar la salida virtual de KAudio")).clicked()
        {
            config.boost_source_device = id.clone();
            config.boost_enabled = true;
            config.keep_output_on_pause = true;
            config.master_target_lufs = Some(-23.0);
            config.boost_gain_db = 0.0;
        }
        let mut level = config.master_target_lufs.is_some();
        if toggle(ui, &mut level, tr("Reducir pasajes de sonoridad alta")).changed() {
            config.master_target_lufs = level.then_some(-23.0);
        }
        if let Some(target) = config.master_target_lufs.as_mut() {
            number(ui, tr("Sonoridad objetivo"), "LUFS", target, 0.5);
        }
        number(ui, tr("Ganancia"), "dB", &mut config.boost_gain_db, 0.1);
        number(
            ui,
            tr("Techo del limitador"),
            "dBTP",
            &mut config.boost_ceiling_db,
            0.1,
        );
        row(ui, tr("Frecuencia de muestreo"), |ui| {
            ui.add_sized(
                [110.0, 32.0],
                egui::DragValue::new(&mut config.boost_sample_rate)
                    .speed(100.0)
                    .suffix(" Hz"),
            );
        });
        row(ui, tr("Tamaño de bloque"), |ui| {
            ui.add_sized(
                [110.0, 32.0],
                egui::DragValue::new(&mut config.boost_block_frames)
                    .speed(5.0)
                    .suffix(tr(" cuadros")),
            );
        });
        ui.horizontal(|ui| {
            if ui.add(button(tr("Actualizar dispositivos"))).clicked() {
                self.load_devices();
            }
            if ui.add(button(tr("Abrir mezclador de Windows"))).clicked()
                && let Err(error) = platform::open_mixer()
            {
                self.error = Some(format!("{error:#}"));
            }
        });
        self.preview_controls(ui);
        if current.boost.running {
            ui.label(mono(
                crate::localized_format!(
                    "WASAPI   {:+.1} dB   ·   {:.1} dBFS   ·   {} cuadros",
                    "WASAPI   {:+.1} dB   ·   {:.1} dBFS   ·   {} frames",
                    db(current.boost.gain),
                    db(current.boost.peak),
                    current.boost.frames
                ),
                12.0,
                RED,
            ));
        }
    }

    fn protection(&mut self, ui: &mut Ui) {
        let config = &mut self.draft;
        toggle(ui, &mut config.peak_guard, tr("Reducir picos detectados"));
        number(
            ui,
            tr("Techo digital por aplicación"),
            "dBFS",
            &mut config.peak_ceiling_db,
            0.1,
        );
        ui.separator();
        let mut capped = config.output_limit_percent.is_some();
        if toggle(ui, &mut capped, tr("Limitar salida de Windows")).changed() {
            config.output_limit_percent = capped.then_some(40);
            if capped && config.boost_enabled {
                config.boost_gain_db = 0.0;
            }
        }
        if let Some(percent) = config.output_limit_percent.as_mut() {
            row(ui, tr("Volumen máximo de Windows"), |ui| {
                ui.visuals_mut().selection.bg_fill = RED;
                ui.add(
                    egui::Slider::new(percent, 5..=100)
                        .suffix(" %")
                        .trailing_fill(true),
                );
            });
        }
        ui.label(meta(tr(
            "El límite solo baja el volumen. Al quitarlo se conserva el valor actual.",
        )));
        if config.boost_enabled && !config.boost_output_device2.trim().is_empty() {
            ui.label(meta(tr(
                "El límite se aplica a las dos salidas físicas configuradas.",
            )));
        }
        ui.label(meta(tr(
            "El nivel sonoro en el oído y la dosis de exposición requieren una salida calibrada.",
        )));
    }

    fn priority(&mut self, ui: &mut Ui) {
        let config = &mut self.draft;
        toggle(
            ui,
            &mut config.priorities_enabled,
            tr("Aplicar prioridades por aplicación"),
        );
        toggle(ui, &mut config.protect_games, tr("Proteger juegos")).on_hover_text(tr(
            "Los juegos en Auto no bajan por otras aplicaciones y conservan sus golpes y ambientes.",
        ));
        number(
            ui,
            tr("Atenuación máxima por prioridad"),
            "dB",
            &mut config.priority_duck_db,
            0.1,
        );
        number(
            ui,
            tr("Umbral para detectar actividad"),
            "dBFS",
            &mut config.priority_gate_db,
            0.1,
        );
        number(
            ui,
            tr("Confirmar la actividad tras"),
            "ms",
            &mut config.priority_confirm_ms,
            5.0,
        );
        number(
            ui,
            tr("Mantener la prioridad tras silencio"),
            "ms",
            &mut config.priority_hold_ms,
            5.0,
        );
        number(
            ui,
            tr("Tiempo de recuperación del fondo"),
            "ms",
            &mut config.priority_release_ms,
            5.0,
        );
        toggle(
            ui,
            &mut config.dense_mix,
            tr("Suavizar la mezcla con varias fuentes"),
        );
        if config.dense_mix {
            number(
                ui,
                tr("Margen de mezcla estimado"),
                "dBFS",
                &mut config.mix_headroom_db,
                0.1,
            );
        }
        ui.separator();
        toggle(
            ui,
            &mut config.autopause_enabled,
            tr("Automatizar vídeo y voz"),
        );
        list(
            ui,
            tr("Aplicaciones de vídeo"),
            &mut self.text,
            &mut config.autopause_trigger,
        );
        list(
            ui,
            tr("Aplicaciones de música"),
            &mut self.text,
            &mut config.autopause_music,
        );
        response(ui, tr("Al detectar vídeo"), &mut config.autopause_action);
        number(
            ui,
            tr("Atenuación de la música"),
            "dB",
            &mut config.autopause_duck_db,
            0.1,
        );
        number(
            ui,
            tr("Activar después de"),
            "s",
            &mut config.autopause_trigger_min_s,
            0.1,
        );
        number(
            ui,
            tr("Restaurar después de"),
            "s",
            &mut config.autopause_resume_delay_s,
            0.1,
        );
    }

    fn voice(&mut self, ui: &mut Ui) {
        let config = &mut self.draft;
        response(
            ui,
            tr("Al detectar voz"),
            &mut config.autopause_voice_action,
        );
        number(
            ui,
            tr("Umbral de voz"),
            "dBFS",
            &mut config.autopause_voice_gate_db,
            0.1,
        );
        number(
            ui,
            tr("Mantener prioridad tras el silencio"),
            "s",
            &mut config.autopause_voice_hold_s,
            0.1,
        );
        ui.separator();
        ui.add_space(4.0);
        ui.label(title(tr("Aplicaciones de voz"), 17.0));
        ui.label(meta(tr(
            "KAudio detecta voz en las aplicaciones incluidas en la mezcla.",
        )));
        for name in config.autopause_voice_apps.clone() {
            let mut checked = config.voice_on(&name);
            ui.push_id(&name, |ui| {
                row(ui, &name, |ui| {
                    let removed = ui.small_button(tr("Quitar")).clicked();
                    // La etiqueta queda junto a su interruptor.
                    let switch = ui.allocate_ui(vec2(116.0, 36.0), |ui| {
                        toggle(ui, &mut checked, tr("Activada"))
                    });
                    if switch.inner.changed() {
                        config.set_voice(&name, checked);
                    }
                    if removed {
                        config
                            .autopause_voice_apps
                            .retain(|item| !item.eq_ignore_ascii_case(&name));
                        config.set_voice(&name, true);
                    }
                });
            });
        }
        ui.horizontal(|ui| {
            let response = ui.add(
                egui::TextEdit::singleline(&mut self.voice_new)
                    .margin(egui::Margin::symmetric(12, 8))
                    .hint_text(tr("Nombre del proceso"))
                    .desired_width(200.0),
            );
            if ui.add(button(tr("Añadir"))).clicked()
                || (response.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter)))
            {
                let name = self.voice_new.trim();
                if name.is_empty() || name.contains(',') {
                    self.error = Some(tr("Escribe el nombre de una aplicación de voz.").into());
                } else if config
                    .autopause_voice_apps
                    .iter()
                    .any(|item| item.eq_ignore_ascii_case(name))
                {
                    self.error = Some(tr("Esa aplicación ya está en la lista.").into());
                } else {
                    config.autopause_voice_apps.push(name.to_owned());
                    self.voice_new.clear();
                    self.error = None;
                }
            }
        });
    }
}

pub enum ProfileTask {
    Current,
    Update,
    Duplicate(String),
    Rename(String),
    Delete(String),
}

pub struct ProfileEdit {
    task: ProfileTask,
    name: String,
    error: Option<String>,
    request_focus: bool,
}

impl ProfileEdit {
    pub fn new() -> Self {
        Self::for_task(ProfileTask::Current, String::new())
    }

    fn for_task(task: ProfileTask, name: String) -> Self {
        Self {
            task,
            name,
            error: None,
            request_focus: true,
        }
    }
}

impl App {
    pub(super) fn output_settings(&mut self) {
        self.open_settings();
        if let Some(settings) = self.settings.as_mut() {
            settings.tab = Tab::Boost;
            settings.load_devices();
        }
    }

    /// Abre una pestaña por posición. Solo lo usan las capturas de la interfaz.
    pub(super) fn show_tab(&mut self, index: usize) {
        self.open_settings();
        if let Some(settings) = &mut self.settings {
            settings.tab = Tab::all()[index].0;
        }
    }

    pub(super) fn open_settings(&mut self) {
        if self.settings.is_none() {
            self.settings = Some(Settings::new(
                self.config.clone(),
                self.profiles.active.clone(),
            ));
        }
    }

    pub(super) fn render_settings(&mut self, root: &mut Ui) {
        let Some(mut settings) = self.settings.take() else {
            return;
        };
        if let Some(result) = settings
            .preview
            .as_mut()
            .and_then(crate::preview::Preview::finish)
        {
            settings.preview = None;
            if let Err(error) = result {
                settings.error = Some(error.to_string());
            }
        }
        if let Some(loading) = &settings.loading {
            match loading.try_recv() {
                Ok(Ok(devices)) => {
                    settings.devices = devices;
                    settings.loading = None;
                }
                Ok(Err(error)) => {
                    settings.error = Some(format!("{error:#}"));
                    settings.loading = None;
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    settings.loading = None;
                }
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }
        let mut action = None;
        egui::CentralPanel::default().frame(egui::Frame::new().fill(BG).inner_margin(
            egui::Margin { left: 12, right: 28, top: 26, bottom: 14 }
        )).show_inside(root, |ui| {
            let narrow = ui.available_width() < 700.0;
            let footer = 66.0;
            let height = (ui.available_height() - footer - if narrow { 96.0 } else { 0.0 }).max(80.0);
            let mut chosen = None;
            let mut left = ui.max_rect().left();
            let layout = if narrow { Layout::top_down(Align::Min) } else { Layout::left_to_right(Align::Min) };
            ui.allocate_ui_with_layout(vec2(ui.available_width(), ui.available_height() - footer), layout, |ui| {
                if narrow {
                    ui.horizontal_wrapped(|ui| chosen = tabs(ui, settings.tab, true));
                } else {
                    ui.allocate_ui_with_layout(vec2(196.0, height), Layout::top_down(Align::Min), |ui| {
                        chosen = tabs(ui, settings.tab, false);
                    });
                    ui.add_space(28.0);
                }
            ui.vertical(|ui| {
            left = ui.max_rect().left();
            let shown = enter(ui.ctx(), egui::Id::new("settings-section"), settings.tab as u8, 0.24);
            entering(ui, shown, vec2(0.0, 10.0), |ui| {
            if !narrow {
                let name = Tab::all().into_iter().find(|(tab, _)| *tab == settings.tab).map_or("", |(_, name)| name);
                ui.label(title(name, 27.0));
                ui.add_space(12.0);
            }
            ui.scope(|ui| {
                ui.set_width(ui.available_width().min(720.0));
                egui::ScrollArea::vertical().id_salt(("settings-scroll", settings.tab as u8))
                    .auto_shrink([false, false]).max_height((height - if narrow { 12.0 } else { 62.0 }).max(60.0)).show(ui, |ui| {
                        card().show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        match settings.tab {
                            Tab::Levels => settings.levels(ui),
                            Tab::Boost => settings.boost(ui, &self.snapshot),
                            Tab::Protection => {
                                settings.protection(ui);
                                ui.separator();
                                let mut lowered = self.call_ducking;
                                if toggle(ui, &mut lowered, tr("Windows baja los demás sonidos durante las llamadas"))
                                    .on_hover_text(tr("Es un ajuste de Windows y se aplica al momento."))
                                    .changed()
                                {
                                    self.set_call_ducking(lowered);
                                }
                            }
                            Tab::Priority => settings.priority(ui),
                            Tab::Voice => settings.voice(ui),
                            Tab::Profiles => self.profile_settings(ui, &mut settings),
                            Tab::Window => {
                                row(ui, "Idioma / Language", |ui| {
                                    let options = [
                                        (crate::i18n::Language::System, "Windows", String::new()),
                                        (crate::i18n::Language::Spanish, "Español", String::new()),
                                        (crate::i18n::Language::English, "English", String::new()),
                                    ];
                                    let width = ui.available_width().min(270.0);
                                    if let Some(value) = segments(ui, egui::Id::new("language"), settings.draft.language, &options, width, 36.0, RED) {
                                        settings.draft.language = value;
                                    }
                                });
                                row(ui, tr("Escala de interfaz"), |ui| {
                                    egui::ComboBox::from_id_salt("ui-scale")
                                        .selected_text(format!("{} %", settings.draft.ui_scale))
                                        .width(ui.available_width().min(125.0))
                                        .show_ui(ui, |ui| {
                                            for percent in [100, 125, 150, 175, 200] {
                                                ui.selectable_value(&mut settings.draft.ui_scale, percent, format!("{percent} %"));
                                            }
                                        })
                                        .response.on_hover_text(tr("Escala de interfaz"));
                                });
                                toggle(ui, &mut settings.draft.animations, tr("Animaciones"));
                                toggle(ui, &mut settings.draft.close_to_tray, tr("Mantener KAudio en la bandeja al cerrar la ventana"));
                                toggle(ui, &mut settings.draft.restore_on_exit, tr("Restaurar los volúmenes al detener KAudio"));
                                let mut startup = self.startup && !self.startup_stale;
                                if toggle(ui, &mut startup, tr("Iniciar con Windows y nivelar en segundo plano")).changed() {
                                    self.set_startup(startup);
                                }
                                toggle(ui, &mut settings.draft.level_on_open, tr("Empezar a nivelar al abrir KAudio"));
                                toggle(ui, &mut settings.draft.hotkeys, tr("Atajos de teclado globales"))
                                    .on_hover_text(tr("Funcionan con cualquier ventana delante, también con un juego."));
                                if settings.draft.hotkeys {
                                    for (action, keys) in Shortcut::help() {
                                        row(ui, action, |ui| {
                                            ui.label(meta(keys));
                                        });
                                    }
                                }
                                if self.startup_stale {
                                    ui.label(meta(tr("La ruta de inicio cambió. Marca la casilla para actualizarla.")).color(AMBER));
                                }
                                ui.add_space(12.0);
                                if ui.add(button(tr("Guardar diagnóstico local"))).clicked() {
                                    match self.files.export_diagnostics(&self.config, &self.snapshot) {
                                        Ok(path) => self.notice = Some(crate::localized_format!("Guardado en {}", "Saved to {}", path.display())),
                                        Err(error) => settings.error = Some(error.to_string()),
                                    }
                                }
                            }
                        }
                        });
                    });
            });
            });
            });
            });
            if let Some(tab) = chosen {
                settings.tab = tab;
                settings.error = None;
                if tab == Tab::Boost { settings.load_devices(); }
            }
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                // Los botones se alinean con la sección abierta.
                ui.add_space(left - ui.max_rect().left());
                if ui.add(primary(tr("Guardar ajustes"))).clicked() { action = Some(true); }
                if ui.add(button(tr("Cancelar")).min_size(vec2(0.0, 38.0))).clicked() { action = Some(false); }
                if ui.add(button(tr("Restablecer valores")).min_size(vec2(0.0, 38.0))).clicked() {
                    settings.draft = Config::default();
                    settings.text.clear();
                    settings.error = None;
                }
                if let Some(error) = &settings.error {
                    ui.add(egui::Label::new(meta(error).color(AMBER)).truncate()).on_hover_text(error);
                }
            });
        });

        match action {
            Some(false) => return,
            Some(true) => match self.commit(settings.draft.clone()) {
                Ok(()) => {
                    self.notice = None;
                    return;
                }
                Err(error) => settings.error = Some(format!("{error:#}")),
            },
            None => {}
        }
        self.settings = Some(settings);
    }

    fn profile_settings(&mut self, ui: &mut Ui, settings: &mut Settings) {
        ui.horizontal(|ui| {
            egui::ComboBox::from_id_salt("profile-settings")
                .width(220.0)
                .truncate()
                .selected_text(
                    settings
                        .selected
                        .as_deref()
                        .unwrap_or(tr("Selecciona un perfil")),
                )
                .show_ui(ui, |ui| {
                    for name in self.profiles.entries.keys() {
                        if ui
                            .selectable_label(settings.selected.as_ref() == Some(name), name)
                            .clicked()
                        {
                            settings.selected = Some(name.clone());
                        }
                    }
                });
            if ui.add(button(tr("Nuevo perfil"))).clicked() {
                self.profile_edit = Some(ProfileEdit::new());
            }
        });
        ui.label(meta(tr(
            "Cada perfil guarda los ajustes de la mezcla. Los de Ventana son comunes a todos.",
        )));
        ui.add_space(5.0);
        if let Some(name) = settings
            .selected
            .clone()
            .filter(|name| self.profiles.entries.contains_key(name))
        {
            ui.horizontal_wrapped(|ui| {
                if ui.add(button(tr("Cargar"))).clicked() {
                    match self.activate_profile(&name) {
                        Ok(()) => {
                            settings.draft = self.config.clone();
                            settings.text.clear();
                            settings.error = None;
                        }
                        Err(error) => settings.error = Some(format!("{error:#}")),
                    }
                }
                if ui.add(button(tr("Actualizar"))).clicked() {
                    self.profile_edit =
                        Some(ProfileEdit::for_task(ProfileTask::Update, name.clone()));
                }
                if ui.add(button(tr("Duplicar"))).clicked() {
                    self.profile_edit = Some(ProfileEdit::for_task(
                        ProfileTask::Duplicate(name.clone()),
                        String::new(),
                    ));
                }
                if ui.add(button(tr("Renombrar"))).clicked() {
                    self.profile_edit = Some(ProfileEdit::for_task(
                        ProfileTask::Rename(name.clone()),
                        name.clone(),
                    ));
                }
                if ui.add(button(tr("Eliminar"))).clicked() {
                    self.profile_edit = Some(ProfileEdit::for_task(
                        ProfileTask::Delete(name.clone()),
                        name.clone(),
                    ));
                }
            });
            self.profile_apps(ui, &name, settings);
        }
    }

    /// Aplicaciones que cargan este perfil mientras están abiertas.
    fn profile_apps(&mut self, ui: &mut Ui, profile: &str, settings: &mut Settings) {
        ui.separator();
        ui.add_space(4.0);
        ui.label(title(tr("Cargarlo con una aplicación"), 17.0));
        ui.label(meta(tr(
            "KAudio carga este perfil cuando la aplicación abre su audio. Al cerrarla vuelven los ajustes que tenías.",
        )));
        let mut apps = self.profiles.apps.clone();
        for (app, _) in self.profiles.apps.iter().filter(|(_, to)| *to == profile) {
            ui.push_id(app, |ui| {
                row(ui, &self.app_title(app), |ui| {
                    if ui.small_button(tr("Quitar")).clicked() {
                        apps.remove(app);
                    }
                });
            });
        }
        egui::ComboBox::from_id_salt("profile-apps")
            .width(220.0)
            .truncate()
            .selected_text(tr("Añadir aplicación"))
            .show_ui(ui, |ui| {
                let mut empty = true;
                for channel in &self.snapshot.channels {
                    let app = channel.name.to_lowercase();
                    if self.profiles.apps.get(&app).is_some_and(|to| to == profile) {
                        continue;
                    }
                    empty = false;
                    if ui.selectable_label(false, &*channel.title).clicked() {
                        apps.insert(app, profile.to_owned());
                    }
                }
                if empty {
                    ui.label(meta(tr("Abre una aplicación con sonido para añadirla.")));
                }
            });
        if apps != self.profiles.apps {
            let mut profiles = self.profiles.clone();
            profiles.apps = apps;
            if let Err(error) = self.save_profiles(profiles) {
                settings.error = Some(format!("{error:#}"));
            }
        }
    }

    pub(super) fn render_profile_edit(&mut self, ctx: &Context) {
        let Some(mut edit) = self.profile_edit.take() else {
            return;
        };
        let mut submit = false;
        let mut cancel = false;
        let (heading, label) = match &edit.task {
            ProfileTask::Current if self.profiles.entries.contains_key(edit.name.trim()) => {
                (tr("Guardar perfil"), tr("Reemplazar"))
            }
            ProfileTask::Current => (tr("Guardar perfil"), tr("Guardar")),
            ProfileTask::Update => (tr("Actualizar perfil"), tr("Actualizar")),
            ProfileTask::Duplicate(_) => (tr("Duplicar perfil"), tr("Duplicar")),
            ProfileTask::Rename(_) => (tr("Renombrar perfil"), tr("Renombrar")),
            ProfileTask::Delete(_) => (tr("Eliminar perfil"), tr("Eliminar")),
        };
        let modal = egui::Modal::new(egui::Id::new("edit-profile")).show(ctx, |ui| {
            ui.set_min_width(340.0);
            ui.label(title(heading, 23.0));
            if matches!(edit.task, ProfileTask::Delete(_) | ProfileTask::Update) {
                ui.label(meta(crate::localized_format!(
                    "Perfil «{}»",
                    "Profile “{}”",
                    edit.name
                )));
            } else {
                let response = ui.add(
                    egui::TextEdit::singleline(&mut edit.name)
                        .margin(egui::Margin::symmetric(12, 8))
                        .hint_text(tr("Nombre del perfil"))
                        .desired_width(320.0),
                );
                if std::mem::take(&mut edit.request_focus) {
                    response.request_focus();
                }
                submit =
                    response.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter));
            }
            if let Some(error) = &edit.error {
                ui.label(meta(error).color(AMBER));
            }
            ui.add_space(5.0);
            ui.horizontal(|ui| {
                submit |= ui.add(primary(label)).clicked();
                cancel = ui.add(button(tr("Cancelar"))).clicked();
            });
        });
        if submit {
            match self.edit_profile(&edit) {
                Ok(()) => return,
                Err(error) => edit.error = Some(format!("{error:#}")),
            }
        } else if cancel || modal.should_close() {
            return;
        }
        self.profile_edit = Some(edit);
    }

    fn edit_profile(&mut self, edit: &ProfileEdit) -> Result<()> {
        let name = Profiles::valid_name(&edit.name)?;
        let mut profiles = self.profiles.clone();
        let settings = self
            .settings
            .as_ref()
            .map_or(&self.config, |settings| &settings.draft);
        match &edit.task {
            ProfileTask::Current | ProfileTask::Update => {
                settings.validate()?;
                profiles.entries.insert(name.into(), settings.clone());
            }
            ProfileTask::Duplicate(source) => {
                ensure!(
                    !profiles.entries.contains_key(name),
                    tr("Ya existe un perfil con ese nombre.")
                );
                profiles
                    .entries
                    .insert(name.into(), profiles.get(source)?.clone());
            }
            ProfileTask::Rename(source) => {
                if name == source {
                    return Ok(());
                }
                ensure!(
                    !profiles.entries.contains_key(name),
                    tr("Ya existe un perfil con ese nombre.")
                );
                profiles.rename(source, name)?;
            }
            ProfileTask::Delete(source) => {
                profiles.remove(source);
            }
        }
        self.save_profiles(profiles)?;
        if let Some(settings) = &mut self.settings {
            settings.selected = self
                .profiles
                .entries
                .contains_key(name)
                .then(|| name.to_owned());
        }
        Ok(())
    }
}

fn tabs(ui: &mut Ui, current: Tab, narrow: bool) -> Option<Tab> {
    let mut chosen = None;
    ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
    // En columna, una sola pastilla viaja hasta la sección elegida.
    let mut pill = egui::Rect::NOTHING;
    if !narrow {
        let index = Tab::all()
            .iter()
            .position(|(tab, _)| *tab == current)
            .unwrap_or(0) as f32;
        let id = egui::Id::new("settings-pill");
        let at = spring(ui.ctx(), id, index, 420.0);
        let origin = ui.cursor().min;
        pill = egui::Rect::from_min_max(
            origin + vec2(0.0, at * 44.0),
            origin + vec2(ui.available_width(), at * 44.0 + 40.0),
        );
    }
    let mut texts = vec![];
    for (tab, text) in Tab::all() {
        let selected = tab == current;
        let galley = ui
            .painter()
            .layout_no_wrap(text.to_owned(), strong(14.5), TEXT);
        let width = if narrow {
            galley.size().x + 24.0
        } else {
            ui.available_width()
        };
        let (rect, response) = ui.allocate_exact_size(vec2(width, 40.0), egui::Sense::click());
        response.widget_info(|| {
            egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, true, selected, text)
        });
        let lit = if narrow {
            glide(ui, response.id, selected, 0.2)
        } else {
            0.0
        };
        let hover = glide(ui, response.id.with("hover"), response.hovered(), 0.12);
        let painter = ui.painter();
        if !selected {
            painter.rect_filled(rect, 20.0, CARD.gamma_multiply(hover));
        }
        if narrow {
            painter.rect_filled(rect, 20.0, RED.gamma_multiply(lit));
        }
        let text = (
            egui::pos2(
                rect.left() + if narrow { 12.0 } else { 16.0 },
                rect.center().y - galley.size().y / 2.0,
            ),
            galley,
        );
        under_pill(painter, &text, mix(mix(MUTED, TEXT, hover), BG, lit), pill);
        texts.push(text);
        if response.has_focus() {
            painter.rect_stroke(
                rect,
                20.0,
                egui::Stroke::new(1.5_f32, TEXT),
                egui::StrokeKind::Inside,
            );
        }
        if response
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .clicked()
            && !selected
        {
            chosen = Some(tab);
        }
    }
    if !narrow {
        pill_over(ui.painter(), pill, 20.0, RED, BG, &texts);
    }
    chosen
}

fn row(ui: &mut Ui, label: &str, widget: impl FnOnce(&mut Ui)) {
    let label_width = (ui.available_width() * 0.52).min(360.0);
    ui.horizontal(|ui| {
        ui.set_min_height(38.0);
        ui.allocate_ui_with_layout(
            vec2(label_width, 30.0),
            Layout::left_to_right(Align::Center),
            |ui| {
                ui.set_min_width(label_width);
                ui.add(egui::Label::new(label).truncate())
                    .on_hover_text(label);
            },
        );
        ui.with_layout(Layout::right_to_left(Align::Center), widget);
    });
}

fn number(ui: &mut Ui, label: &str, unit: &str, value: &mut f32, speed: f64) {
    row(ui, label, |ui| {
        ui.add_sized(
            [110.0, 32.0],
            egui::DragValue::new(value)
                .speed(speed)
                .suffix(format!(" {unit}")),
        );
    });
}

fn list(
    ui: &mut Ui,
    label: &'static str,
    text: &mut HashMap<&'static str, String>,
    values: &mut Vec<String>,
) {
    row(ui, label, |ui| {
        let field = text.entry(label).or_insert_with(|| values.join(", "));
        if ui
            .add(
                egui::TextEdit::singleline(field)
                    .margin(egui::Margin::symmetric(12, 8))
                    .hint_text(tr("Separadas por comas"))
                    .desired_width(340.0),
            )
            .changed()
        {
            *values = split_names(field);
        }
    });
}

fn response(ui: &mut Ui, label: &str, value: &mut Response) {
    row(ui, label, |ui| {
        egui::ComboBox::from_id_salt(label)
            .selected_text(value.label())
            .show_ui(ui, |ui| {
                for option in [Response::Duck, Response::Pause] {
                    ui.selectable_value(value, option, option.label());
                }
            });
    });
}

fn device(ui: &mut Ui, label: &str, devices: &Devices, value: &mut String, empty: &str) {
    row(ui, label, |ui| {
        let name = devices
            .iter()
            .find(|(id, _)| id == value)
            .map(|(_, name)| name.as_str())
            .unwrap_or_else(|| {
                if value.is_empty() {
                    empty
                } else {
                    value.as_str()
                }
            })
            .to_owned();
        egui::ComboBox::from_id_salt(label)
            .width(ui.available_width().min(360.0))
            .truncate()
            .selected_text(name)
            .show_ui(ui, |ui| {
                if ui.selectable_label(value.is_empty(), empty).clicked() {
                    value.clear();
                }
                for (id, name) in devices {
                    if ui
                        .selectable_label(value == id || value.eq_ignore_ascii_case(name), name)
                        .on_hover_text(id)
                        .clicked()
                    {
                        *value = id.clone();
                    }
                }
            });
    });
}
