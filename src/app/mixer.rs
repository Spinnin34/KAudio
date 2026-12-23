use crate::i18n::tr;
use std::{
    borrow::Cow,
    time::{Duration, Instant},
};

use egui::{
    self, Align, Align2, Color32, Id, Layout, Rect, Sense, Stroke, StrokeKind, Ui, UiBuilder, pos2,
    vec2,
};

use crate::{
    dsp::SILENCE_DB,
    engine::{Channel, Mode},
    mix::{MixMode, Role},
    platform,
};

use super::{App, Entry, Meter, PAUSE, REST, settings::ProfileEdit, style::*};

const MARGIN: f32 = 28.0;
const SIDE: f32 = 316.0;
const GAP: f32 = 12.0;
/// Altura de la cabecera, con el botón de encendido.
const HEAD: f32 = 118.0;
/// Ancho de las columnas en silencio y mínimo de las que suenan.
const CLOSED: f32 = 76.0;
const OPEN: f32 = 104.0;

enum Edit {
    Managed(bool),
    Role(Option<Role>),
    Cap(Option<u8>),
    Volume(f32),
    Mute(bool),
    Solo(bool),
    Resume,
}

/// Atenuaciones del fondo que se eligen en la mezcla. El valor exacto está en Ajustes.
const DUCKS: [f32; 3] = [-8.0, -12.0, -18.0];
/// Tope inicial de una aplicación.
const FIRST_CAP: u8 = 50;

impl App {
    pub(super) fn render_rail(&mut self, root: &mut Ui) {
        egui::Panel::left("rail")
            .exact_size(88.0)
            .resizable(false)
            .show_separator_line(false)
            .frame(egui::Frame::new().fill(BG))
            .show_inside(root, |ui| {
                let area = ui.max_rect();
                // El logotipo comparte altura con el titular y los botones empiezan donde
                // las columnas.
                mark(ui.painter(), pos2(area.center().x, area.top() + 58.0), 40.0);
                let open = self.settings.is_some();
                let top = area.top() + HEAD + 4.0;
                let at = spring(ui.ctx(), Id::new("rail"), f32::from(u8::from(open)), 420.0);
                let cell = |index: f32| {
                    Rect::from_min_size(
                        pos2(area.center().x - 34.0, top + index * 74.0),
                        vec2(68.0, 66.0),
                    )
                };
                ui.painter().rect_filled(cell(at), 18.0, CARD);
                for (index, icon, text) in [
                    (0, Glyph::Mixer, tr("Mezcla")),
                    (1, Glyph::Settings, tr("Ajustes")),
                ] {
                    let current = open == (index == 1);
                    let rect = cell(index as f32);
                    let response = ui.interact(rect, ui.id().with(index), Sense::click());
                    response.widget_info(|| {
                        egui::WidgetInfo::selected(
                            egui::WidgetType::SelectableLabel,
                            true,
                            current,
                            text,
                        )
                    });
                    let hover = glide(ui, response.id.with("hover"), response.hovered(), 0.14);
                    let near = 1.0 - (at - index as f32).abs().min(1.0);
                    let lift = spring(
                        ui.ctx(),
                        response.id.with("lift"),
                        if response.hovered() { 2.0 } else { 0.0 },
                        500.0,
                    );
                    glyph(
                        ui.painter(),
                        pos2(rect.center().x, rect.top() + 25.0 - lift),
                        24.0,
                        icon,
                        mix(mix(DIM, TEXT, hover), RED, near),
                    );
                    ui.painter().text(
                        pos2(rect.center().x, rect.bottom() - 14.0),
                        Align2::CENTER_CENTER,
                        text,
                        strong(12.0),
                        mix(MUTED, TEXT, near.max(hover)),
                    );
                    outline(ui, &response, rect, 18.0);
                    if response
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .clicked()
                        && !current
                    {
                        if index == 1 {
                            self.open_settings();
                        } else {
                            self.settings = None;
                        }
                    }
                }
            });
    }

    /// Avisos. Sin nada que contar no ocupa espacio.
    pub(super) fn render_footer(&mut self, root: &mut Ui) {
        let error = self
            .notice
            .as_deref()
            .or(self.snapshot.error.as_deref())
            .or(self.snapshot.output_error.as_deref())
            .or(self.snapshot.boost.error.as_deref())
            .map(str::to_owned);
        let text = match error.clone() {
            Some(text) => text,
            None if self.config.autopause_enabled && self.mode == Mode::Active => {
                self.snapshot.priority.clone()
            }
            None => String::new(),
        };
        if text.is_empty() {
            return;
        }
        egui::Panel::bottom("footer")
            .exact_size(44.0)
            .show_separator_line(false)
            .frame(
                egui::Frame::new()
                    .fill(CARD)
                    .inner_margin(egui::Margin::symmetric(MARGIN as i8, 6)),
            )
            .show_inside(root, |ui| {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if self.notice.is_some() && ui.button(tr("Cerrar aviso")).clicked() {
                        self.notice = None;
                    }
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                        let color = if error.is_some() { AMBER } else { MUTED };
                        ui.add(egui::Label::new(meta(&text).color(color)).truncate())
                            .on_hover_text(&text);
                    });
                });
            });
    }

    pub(super) fn render_mixer(&mut self, root: &mut Ui) {
        self.choose_selection();
        let wide = root.available_width() >= 880.0;
        if wide {
            egui::Panel::right("inspector")
                .exact_size(SIDE + MARGIN)
                .resizable(false)
                .show_separator_line(false)
                .frame(egui::Frame::new().fill(BG))
                .show_inside(root, |ui| {
                    egui::ScrollArea::vertical()
                        .id_salt("inspector")
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            ui.set_width(SIDE);
                            ui.spacing_mut().item_spacing.y = 0.0;
                            ui.add_space(24.0);
                            self.inspector(ui);
                            ui.add_space(24.0);
                        });
                });
        }
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(BG).inner_margin(egui::Margin {
                left: 12,
                right: if wide { 24 } else { MARGIN as i8 },
                top: 0,
                bottom: 0,
            }))
            .show_inside(root, |ui| {
                egui::ScrollArea::vertical()
                    .id_salt("mixer")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        // Las columnas ocupan lo que quede libre en la ventana.
                        let rest = HEAD + 18.0 + modes_height(ui.available_width()) + 24.0;
                        let height = (ui.available_height() - rest).clamp(280.0, 640.0);
                        self.heading(ui);
                        self.stage(ui, height);
                        ui.add_space(18.0);
                        self.modes(ui);
                        ui.add_space(24.0);
                        if !wide {
                            self.inspector(ui);
                            ui.add_space(24.0);
                        }
                    });
            });
    }

    /// Mantiene elegida una aplicación que exista: la de siempre o la que más suena.
    fn choose_selection(&mut self) {
        let channels = &self.snapshot.channels;
        if self
            .selected
            .as_ref()
            .is_some_and(|name| channels.iter().any(|row| row.name == *name))
        {
            return;
        }
        self.selected = channels
            .iter()
            .max_by(|a, b| a.peak_db.total_cmp(&b.peak_db))
            .map(|row| row.name.clone());
    }

    /// Al encender o pausar, una onda nace del botón y recorre toda la ventana.
    pub(super) fn flood(&mut self, ui: &Ui) {
        let Some((start, origin)) = self.ripple else {
            return;
        };
        let t = since(ui.ctx(), start, 0.7);
        if t >= 1.0 {
            self.ripple = None;
            return;
        }
        let color = if self.mode == Mode::Monitor {
            TEXT.gamma_multiply(0.4)
        } else {
            RED
        };
        ui.painter().circle_filled(
            origin,
            36.0 + t * ui.max_rect().size().length(),
            color.gamma_multiply(0.16 * (1.0 - t)),
        );
    }

    fn heading(&mut self, ui: &mut Ui) {
        let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), HEAD), Sense::hover());
        let center = pos2(area.right() - 48.0, area.top() + 60.0);
        self.power(ui, center);
        let rect = Rect::from_min_max(
            pos2(area.left(), area.top() + 28.0),
            pos2(center.x - 60.0, area.bottom()),
        );
        let mut ui = ui.new_child(
            UiBuilder::new()
                .max_rect(rect)
                .layout(Layout::top_down(Align::Min)),
        );
        ui.spacing_mut().item_spacing.y = 6.0;
        let (heading, detail) = self.summary(ui.input(|input| input.time));
        self.follow_headline(&ui, heading);
        // Cada frase nueva entra desde abajo.
        let shown = enter(ui.ctx(), Id::new("headline"), &self.headline, 0.28);
        entering(&mut ui, shown, vec2(0.0, 8.0), |ui| {
            ui.add(egui::Label::new(title(&self.headline, 30.0)).truncate());
        });
        ui.add(egui::Label::new(meta(detail).size(14.0)).truncate());
    }

    /// Cambia el titular cuando el nuevo se mantiene un momento. Así no parpadea entre canciones.
    fn follow_headline(&mut self, ui: &Ui, heading: String) {
        const STEADY: f64 = 0.5;
        let time = ui.input(|input| input.time);
        if heading == self.headline {
            self.next_headline = None;
            return;
        }
        let since = match &self.next_headline {
            Some((next, since)) if *next == heading => *since,
            _ => time,
        };
        let calm = self.snapshot.revision == 0 || self.mode == Mode::Monitor;
        if self.headline.is_empty() || calm || time - since >= STEADY {
            self.headline = heading;
            self.next_headline = None;
        } else {
            self.next_headline = Some((heading, since));
            ui.ctx()
                .request_repaint_after(Duration::from_secs_f64(since + STEADY - time + 0.01));
        }
    }

    /// Suena ahora o ha callado hace un instante.
    fn audible(&self, channel: &Channel, time: f64) -> bool {
        !channel.muted
            && (channel.peak_db > -60.0
                || self
                    .meters
                    .get(&channel.name)
                    .is_some_and(|meter| meter.heard_within(PAUSE, time)))
    }

    fn summary(&self, time: f64) -> (String, String) {
        let playing: Vec<_> = self
            .snapshot
            .channels
            .iter()
            .filter(|row| self.audible(row, time))
            .collect();
        let output = if self.snapshot.output.is_empty() {
            tr("Buscando dispositivos")
        } else {
            short_device(if self.snapshot.boost.running {
                &self.snapshot.boost.destination_name
            } else {
                &self.snapshot.output
            })
        };
        if self.mode == Mode::Monitor {
            let detail = if self.first_launch {
                tr("Pulsa el botón rojo y KAudio equilibrará tus aplicaciones.")
            } else {
                tr("Tus aplicaciones suenan con su volumen original.")
            };
            return (tr("En pausa").into(), detail.into());
        }
        if self.snapshot.revision == 0 {
            return (
                tr("Conectando").into(),
                tr("Conectando con el audio de Windows…").into(),
            );
        }
        let solo = self
            .snapshot
            .solo
            .as_ref()
            .and_then(|solo| self.snapshot.channels.iter().find(|row| row.name == *solo));
        let heading = if let Some(row) = solo {
            crate::localized_format!("Solo suena {}", "Only {} is playing", row.title)
        } else if let Some((row, focus)) = playing
            .iter()
            .find_map(|row| row.focus_name.as_ref().map(|focus| (&row.title, focus)))
        {
            crate::localized_format!("{row} cede a {focus}", "{row} yields to {focus}")
        } else if let Some(game) = playing.iter().find(|row| row.protected) {
            crate::localized_format!("{} suena completo", "{} at full sound", game.title)
        } else if playing.is_empty() {
            tr("Todo en silencio").into()
        } else if playing.len() == 1 {
            crate::localized_format!("Suena {}", "{} is playing", playing[0].title)
        } else {
            crate::localized_format!(
                "Suenan {} aplicaciones",
                "{} apps are playing",
                playing.len()
            )
        };
        let state = if self.mode == Mode::Simulate {
            tr("Simulando")
        } else {
            tr("Nivelando")
        };
        (
            heading,
            crate::localized_format!("{state} en {output}", "{state} on {output}"),
        )
    }

    fn power(&mut self, ui: &mut Ui, center: egui::Pos2) {
        let response = ui.interact(
            Rect::from_center_size(center, vec2(68.0, 68.0)),
            Id::new("power"),
            Sense::click(),
        );
        let action = match self.mode {
            Mode::Active => tr("Pausar nivelación"),
            Mode::Monitor => tr("Iniciar nivelación"),
            Mode::Simulate => tr("Detener simulación"),
        };
        response.widget_info(|| {
            egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), action)
        });
        let active = self.mode != Mode::Monitor;
        let on = spring(
            ui.ctx(),
            response.id.with("on"),
            f32::from(u8::from(active)),
            320.0,
        );
        let size = spring(
            ui.ctx(),
            response.id.with("size"),
            if response.is_pointer_button_down_on() {
                30.0
            } else if response.hovered() {
                34.5
            } else {
                33.0
            },
            700.0,
        );
        let painter = ui.painter();
        if on > 0.02 {
            // El anillo se abre con la señal.
            painter.circle_stroke(
                center,
                size + 5.0 + 7.0 * self.energy * on,
                Stroke::new(2.0_f32, RED.gamma_multiply(on * 0.75)),
            );
        }
        painter.circle_filled(center, size, mix(RAISED, RED, on));
        glyph(painter, center, 30.0, Glyph::Power, mix(RED, BG, on));
        if response.has_focus() {
            painter.circle_stroke(center, size + 4.0, Stroke::new(2.0_f32, TEXT));
        }
        if response
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(action)
            .clicked()
        {
            self.ripple = Some((ui.input(|input| input.time), center));
            if active {
                self.mode(Mode::Monitor);
            } else if self.first_launch {
                match self.commit(self.config.clone()) {
                    Ok(()) => self.mode(Mode::Active),
                    Err(error) => self.notice = Some(error.to_string()),
                }
            } else {
                self.mode(Mode::Active);
            }
        }
    }

    /// Mesa de mezclas: una columna por aplicación. Las que suenan se ensanchan y van primero.
    fn stage(&mut self, ui: &mut Ui, height: f32) {
        let snapshot = self.snapshot.clone();
        let width = ui.available_width();
        let time = ui.input(|input| input.time);
        // Una aplicación que se cierra y vuelve entra como nueva.
        self.entered
            .retain(|name, _| snapshot.channels.iter().any(|row| row.name == *name));
        if snapshot.channels.is_empty() {
            let (area, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
            self.silence(ui, area);
            return;
        }
        let mut rows: Vec<_> = snapshot
            .channels
            .iter()
            .map(|row| {
                let meter = self.meters.get(&row.name);
                (
                    row,
                    meter.is_some_and(|meter| meter.heard_within(REST, time)),
                )
            })
            .collect();
        rows.sort_by_key(|(_, loud)| !loud);
        let loud = rows.iter().filter(|(_, loud)| *loud).count();
        let quiet = rows.len() - loud;
        let gaps = (rows.len() - 1) as f32 * GAP;
        // Lo que sobra se reparte entre las que suenan.
        let (open, closed) = if loud == 0 {
            let each = ((width - gaps) / rows.len() as f32).clamp(CLOSED, 132.0);
            (each, each)
        } else {
            let left = width - gaps - quiet as f32 * CLOSED;
            ((left / loud as f32).floor().clamp(OPEN, 220.0), CLOSED)
        };
        let total = loud as f32 * open + quiet as f32 * closed + gaps;
        // Al cambiar el tamaño de la ventana las columnas la siguen sin retraso.
        let last = Id::new("stage-width");
        let resized = ui
            .ctx()
            .data_mut(|data| {
                let before = data.get_temp::<f32>(last);
                data.insert_temp(last, width);
                before
            })
            .is_some_and(|before| before != width);
        egui::ScrollArea::horizontal()
            .id_salt("stage")
            .auto_shrink([false, true])
            .show(ui, |ui| {
                let (area, _) =
                    ui.allocate_exact_size(vec2(total.max(width), height), Sense::hover());
                let mut x = 0.0;
                for (index, (row, loud)) in rows.into_iter().enumerate() {
                    let id = Id::new(("strip", &row.name));
                    let target = if loud { open } else { closed };
                    let before = self.entered.get(&row.name).copied();
                    // La que empieza a sonar o calla y cambia de puesto no cruza por encima
                    // de las demás: aparece en el nuevo cuando ya le han hecho sitio.
                    let start = match before {
                        None => time + index.min(6) as f64 * 0.045,
                        Some(old) if old.loud != loud && old.place != index => time + 0.14,
                        Some(old) => old.start,
                    };
                    let fresh = before.is_none_or(|old| old.start != start);
                    self.entered.insert(
                        row.name.clone(),
                        Entry {
                            start,
                            place: index,
                            loud,
                        },
                    );
                    if fresh || resized {
                        settle(ui.ctx(), id.with("x"));
                        settle(ui.ctx(), id.with("w"));
                    }
                    let left = spring(ui.ctx(), id.with("x"), x, 190.0);
                    let wide = spring(ui.ctx(), id.with("w"), target, 190.0);
                    let shown = since(ui.ctx(), start, 0.42);
                    x += target + GAP;
                    let rect = Rect::from_min_size(
                        pos2(area.left() + left, area.top() + (1.0 - shown) * 28.0),
                        vec2(wide, height),
                    );
                    self.strip(ui, id, rect, area, row, shown);
                }
            });
    }

    fn silence(&self, ui: &Ui, area: Rect) {
        // Columnas vacías que respiran a la espera de sonido.
        let time = self.wave;
        if self.moving(ui) {
            ui.ctx().request_repaint();
        }
        let count = 9;
        let step = (area.width().min(620.0)) / count as f32;
        let left = area.center().x - step * count as f32 / 2.0;
        for index in 0..count {
            let wave = 0.5 + 0.5 * (time * 1.3 + index as f32 * 0.7).sin();
            let tall = area.height() * (0.18 + 0.16 * wave);
            ui.painter().rect_filled(
                Rect::from_center_size(
                    pos2(left + (index as f32 + 0.5) * step, area.center().y - 36.0),
                    vec2(step * 0.42, tall),
                ),
                step * 0.21,
                mix(CARD, RAISED, wave),
            );
        }
        ui.painter().text(
            pos2(area.center().x, area.bottom() - 64.0),
            Align2::CENTER_CENTER,
            tr("Reproduce algo y aparecerá aquí"),
            heading(21.0),
            TEXT,
        );
        ui.painter().text(
            pos2(area.center().x, area.bottom() - 36.0),
            Align2::CENTER_CENTER,
            tr("Cada aplicación con sonido tiene su propia columna."),
            egui::FontId::proportional(14.0),
            MUTED,
        );
    }

    fn strip(
        &mut self,
        ui: &mut Ui,
        id: Id,
        rect: Rect,
        stage: Rect,
        channel: &Channel,
        shown: f32,
    ) {
        let response = ui.interact(rect, id, Sense::click_and_drag());
        let selected = self.selected.as_ref() == Some(&channel.name);
        response.widget_info(|| {
            egui::WidgetInfo::selected(
                egui::WidgetType::SelectableLabel,
                true,
                selected,
                crate::localized_format!(
                    "{}, {} y {}",
                    "{}, {} and {}",
                    channel.title,
                    db_display(channel.peak_db),
                    gain_display(channel.gain_db)
                ),
            )
        });
        let lift = spring(
            ui.ctx(),
            id.with("lift"),
            if response.is_pointer_button_down_on() {
                0.0
            } else if response.hovered() {
                -3.0
            } else {
                0.0
            },
            500.0,
        );
        let pick = glide(ui, id.with("pick"), selected, 0.18);
        let hover = glide(ui, id.with("hover"), response.hovered(), 0.14);
        let meter = self.meters.get(&channel.name).copied().unwrap_or_default();
        let mut ui = ui.new_child(UiBuilder::new().id_salt(id).max_rect(rect));
        ui.multiply_opacity(shown);
        // Al entrar suben desde el borde de la mesa sin pisar lo que hay debajo.
        ui.set_clip_rect(ui.clip_rect().intersect(stage.expand2(vec2(4.0, 6.0))));
        let painter = ui.painter().clone();

        let tube = Rect::from_min_max(
            pos2(rect.left().round(), rect.top() + 4.0 + lift),
            pos2(rect.right().round(), rect.bottom() - 50.0 + lift),
        );
        painter.rect_filled(
            tube,
            22.0,
            mix(CARD, RAISED, (hover * 0.45).max(pick * 0.6)),
        );
        let inner = tube.shrink(5.0);
        if response.dragged()
            && let Some(pointer) = response.interact_pointer_pos()
        {
            self.drag_cap(channel, (inner.bottom() - pointer.y) / inner.height());
        }
        let cap = self.config.cap(&channel.name.to_lowercase());
        let held = glide(&ui, id.with("held"), response.dragged(), 0.1);
        if let Some(cap) = cap {
            // Con poco sonido el líquido no llega al tope: al señalar la columna se
            // aclara la zona limitada para saber dónde está.
            let over = Rect::from_min_max(inner.min, pos2(inner.right(), cap_height(inner, cap)));
            painter.rect_filled(
                over,
                egui::CornerRadius {
                    nw: 17,
                    ne: 17,
                    sw: 0,
                    se: 0,
                },
                DIM.gamma_multiply(0.16 * hover.max(held)),
            );
        }
        self.column(&ui, id, inner, channel, meter, cap);
        if pick > 0.0 {
            painter.rect_stroke(
                tube,
                22.0,
                Stroke::new(2.0_f32, TEXT.gamma_multiply(pick)),
                StrokeKind::Inside,
            );
        }
        outline(&ui, &response, tube.expand(3.0), 25.0);

        let icon = Rect::from_center_size(
            pos2(tube.center().x, tube.bottom() - 40.0),
            vec2(46.0, 46.0),
        );
        self.app_icon(&ui, icon, channel);

        let ink = if channel.included { TEXT } else { DIM };
        let font = strong(13.5);
        // Los nombres no saltan con la columna.
        let y = rect.bottom() - 32.0;
        centered(
            &painter,
            pos2(rect.center().x, y),
            rect.width(),
            &channel.title,
            font,
            ink,
        );
        let (state, color) = self.channel_state(channel, ui.input(|input| input.time));
        centered(
            &painter,
            pos2(rect.center().x, y + 20.0),
            rect.width(),
            &state,
            egui::FontId::proportional(12.5),
            color,
        );
        let hint = tr("Arrastra arriba o abajo para poner un tope. Arriba del todo lo quita.");
        if response.clicked() || response.drag_started() {
            self.selected = Some(channel.name.clone());
        }
        response
            .on_hover_cursor(if held > 0.0 {
                egui::CursorIcon::ResizeVertical
            } else {
                egui::CursorIcon::PointingHand
            })
            .on_hover_text(hint);
    }

    /// Volumen elegido. Mientras se mueve manda la interfaz, que va por delante del motor.
    fn volume_of(&self, channel: &Channel) -> f32 {
        match &self.fader {
            Some((name, volume, at))
                if *name == channel.name && at.elapsed() < Duration::from_millis(500) =>
            {
                *volume
            }
            _ => channel.base,
        }
    }

    /// Lleva el tope a esa altura de la columna. Arriba del todo lo quita.
    fn drag_cap(&mut self, channel: &Channel, height: f32) {
        let percent = (height * 100.0).round().clamp(5.0, 100.0) as u8;
        self.change_cap(&channel.name, (percent < 98).then_some(percent));
    }

    fn change_cap(&mut self, name: &str, percent: Option<u8>) {
        if self.config.app_caps.get(&name.to_lowercase()).copied() == percent {
            return;
        }
        // Se guarda al soltar el control, no en cada paso.
        self.config.set_cap(name, percent);
        self.engine.apply(&self.config, self.mode);
        self.next_pending_save = Some(Instant::now() + Duration::from_millis(450));
    }

    fn move_volume(&mut self, channel: &Channel, volume: f32) {
        let limit = self
            .config
            .cap(&channel.name.to_lowercase())
            .filter(|_| self.mode != Mode::Monitor)
            .unwrap_or(1.0);
        let volume = volume.clamp(0.0, limit);
        self.engine.volume(channel.name.clone(), volume);
        self.fader = Some((channel.name.clone(), volume, Instant::now()));
    }

    fn column(
        &self,
        ui: &Ui,
        id: Id,
        tube: Rect,
        channel: &Channel,
        meter: Meter,
        cap: Option<f32>,
    ) {
        let painter = ui.painter();
        let quiet = !channel.included || channel.muted;
        let leveling = self.mode != Mode::Monitor && channel.included;
        let gain = if leveling {
            channel.gain_db.min(0.0)
        } else {
            0.0
        };
        let gain = spring(ui.ctx(), id.with("gain"), gain, 60.0);
        if meter.level > 0.004 {
            // Cada columna ondula con su propia fase.
            let time = self.wave + (id.value() % 700) as f32 / 100.0;
            // En pausa el líquido pierde el color.
            let on = glide(ui, Id::new("live"), self.mode != Mode::Monitor, 0.45);
            let on = if quiet { 0.0 } else { on };
            let colors = [mix(RAISED, DEEP, on), mix(DIM, RED, on)];
            let swell = 1.0 + 4.0 * meter.level;
            let limit = cap.unwrap_or(1.0);
            if meter.level > limit {
                // Lo que pasa del tope pierde el color. Las dos superficies ondulan a la vez,
                // así que el rojo nunca asoma por encima del gris.
                let mut over = painter.clip_rect();
                over.max.y = over.max.y.min(cap_height(tube, limit) + swell + 2.0);
                let above = painter.with_clip_rect(over);
                liquid(&above, tube, meter.level, swell, time, [RAISED, DIM]);
            }
            liquid(painter, tube, meter.level.min(limit), swell, time, colors);
            // La marca del último pico aparece al separarse del líquido y se funde al volver.
            let gap = tube.height() * (meter.hold - meter.level) - swell;
            let shown = (gap / 30.0).clamp(0.0, 1.0);
            let shown = shown * shown * (3.0 - 2.0 * shown);
            if shown > 0.0 {
                let y = tube.bottom() - tube.height() * meter.hold.min(1.0);
                painter.rect_filled(
                    Rect::from_center_size(
                        pos2(tube.center().x, y.max(tube.top() + 8.0)),
                        vec2((tube.width() - 36.0).min(44.0), 3.0),
                    ),
                    1.5,
                    if quiet { DIM } else { TEXT }.gamma_multiply(0.8 * shown),
                );
            }
        }
        // Etiqueta con lo que KAudio baja esta aplicación. Flota sobre el líquido sin taparlo.
        let open = ((-gain - 0.1) / 0.5).clamp(0.0, 1.0);
        if open <= 0.0 {
            return;
        }
        let galley = painter.layout_no_wrap(
            format!("{gain:.1} dB"),
            heading(13.5),
            TEXT.gamma_multiply(open),
        );
        // Ancho fijo para que no tiemble al cambiar las cifras.
        let size = vec2((tube.width() - 8.0).min(76.0), 28.0);
        let badge = Rect::from_center_size(
            pos2(tube.center().x, tube.top() + 24.0 - 6.0 * (1.0 - open)),
            size,
        );
        painter.rect_filled(badge, 14.0, BG.gamma_multiply(0.82 * open));
        painter.galley(
            badge.center() - galley.size() / 2.0,
            galley,
            TEXT.gamma_multiply(open),
        );
    }

    fn modes(&mut self, ui: &mut Ui) {
        let current = self.config.mix_mode;
        let width = ui.available_width();
        let columns = mode_columns(width);
        let rows = MixMode::ALL.len().div_ceil(columns);
        let (area, _) = ui.allocate_exact_size(
            vec2(width, rows as f32 * MODE_ROW + 2.0 * MODE_PAD),
            Sense::hover(),
        );
        ui.painter().rect_filled(area, 16.0, CARD);
        let inner = area.shrink(MODE_PAD);
        let size = vec2(inner.width() / columns as f32, MODE_ROW);
        let cell = |column: f32, row: f32| {
            Rect::from_min_size(inner.min + vec2(column * size.x, row * size.y), size)
        };
        let index = MixMode::ALL
            .iter()
            .position(|mode| *mode == current)
            .unwrap_or(0);
        let id = Id::new("mode-pill");
        let column = spring(ui.ctx(), id.with("x"), (index % columns) as f32, 420.0);
        let row = spring(ui.ctx(), id.with("y"), (index / columns) as f32, 420.0);
        let pill = cell(column, row);
        let mut texts = Vec::with_capacity(MixMode::ALL.len());
        let mut chosen = None;
        for (index, mode) in MixMode::ALL.into_iter().enumerate() {
            let rect = cell((index % columns) as f32, (index / columns) as f32);
            let selected = mode == current;
            let response = ui.interact(rect, id.with(mode), Sense::click());
            response.widget_info(|| {
                egui::WidgetInfo::selected(
                    egui::WidgetType::RadioButton,
                    true,
                    selected,
                    crate::localized_format!("Modo de mezcla · {}", "Mix mode · {}", mode.label()),
                )
            });
            let hover = glide(ui, response.id.with("hover"), response.hovered(), 0.12);
            if !selected {
                ui.painter()
                    .rect_filled(rect, 12.0, RAISED.gamma_multiply(hover));
            }
            let mut job = egui::text::LayoutJob::simple_singleline(
                mode.label().to_owned(),
                strong(13.5),
                TEXT,
            );
            job.wrap = egui::text::TextWrapping::truncate_at_width(rect.width() - 12.0);
            let galley = ui.painter().layout_job(job);
            let text = (rect.center() - galley.size() / 2.0, galley);
            under_pill(ui.painter(), &text, mix(MUTED, TEXT, hover), pill);
            texts.push(text);
            outline(ui, &response, rect, 12.0);
            if response.clicked() && !selected {
                chosen = Some(mode);
            }
            response
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_text(mode.description());
        }
        pill_over(ui.painter(), pill, 12.0, RED, BG, &texts);
        let description =
            if current == MixMode::Gentle && self.config.output_limit_percent != Some(35) {
                tr("Correcciones suaves y reducción de picos.")
            } else {
                current.description()
            };
        let shown = enter(ui.ctx(), id.with("description"), current, 0.24);
        let (line, _) = ui.allocate_exact_size(vec2(width, MODE_TEXT), Sense::hover());
        let mut ui = ui.new_child(
            UiBuilder::new()
                .max_rect(line)
                .layout(Layout::left_to_right(Align::Max)),
        );
        ui.multiply_opacity(shown);
        ui.add_space(MODE_PAD);
        ui.add(egui::Label::new(meta(description)).truncate());
        if let Some(mode) = chosen {
            let ctx = ui.ctx().clone();
            self.quick_change(&ctx, |config| mode.apply(config));
        }
    }

    fn inspector(&mut self, ui: &mut Ui) {
        let snapshot = self.snapshot.clone();
        if let Some(channel) = self
            .selected
            .clone()
            .and_then(|name| snapshot.channels.iter().find(|row| row.name == name))
        {
            self.app_panel(ui, channel);
            ui.add_space(GAP);
        }
        card().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 4.0;
            if self.config.mix_mode != MixMode::Priorities {
                self.target(ui);
                ui.add_space(8.0);
            }
            self.switches(ui);
            ui.add_space(12.0);
            self.profile_picker(ui);
        });
        if self.snapshot.boost.running {
            ui.add_space(GAP);
            self.route(ui);
        }
        ui.add_space(12.0);
        ui.horizontal_wrapped(|ui| {
            ui.add_space(18.0);
            ui.spacing_mut().item_spacing.x = 16.0;
            if ui.link(tr("Mezclador de Windows")).clicked()
                && let Err(error) = platform::open_mixer()
            {
                self.notice = Some(format!("{error:#}"));
            }
            if ui.link(tr("Cambiar salida")).clicked() {
                self.output_settings();
            }
        });
    }

    fn app_panel(&mut self, ui: &mut Ui, channel: &Channel) {
        let mut change = None;
        // El contenido entra de lado cada vez que se elige otra aplicación.
        let shown = enter(ui.ctx(), Id::new("panel"), &channel.name, 0.24);
        card().show(ui, |ui| {
            ui.set_width(ui.available_width());
            entering(ui, shown, vec2(10.0, 0.0), |ui| {
                ui.spacing_mut().item_spacing.y = 4.0;
                let (head, _) =
                    ui.allocate_exact_size(vec2(ui.available_width(), 48.0), Sense::hover());
                self.app_icon(ui, Rect::from_min_size(head.min, vec2(48.0, 48.0)), channel);
                let painter = ui.painter().with_clip_rect(Rect::from_min_max(
                    pos2(head.left() + 60.0, head.top() - 4.0),
                    pos2(ui.max_rect().right(), head.bottom() + 4.0),
                ));
                painter.text(
                    pos2(head.left() + 60.0, head.top() + 14.0),
                    Align2::LEFT_CENTER,
                    &channel.title,
                    heading(19.0),
                    TEXT,
                );
                let (state, color) = self.channel_state(channel, ui.input(|input| input.time));
                painter.text(
                    pos2(head.left() + 60.0, head.top() + 37.0),
                    Align2::LEFT_CENTER,
                    state,
                    egui::FontId::proportional(13.0),
                    color,
                );
                ui.add_space(10.0);
                for (name, value) in [
                    (tr("Señal"), db_display(channel.peak_db)),
                    (tr("Ajuste de KAudio"), gain_display(channel.gain_db)),
                    (
                        tr("Volumen en Windows"),
                        format!("{:.0} %", channel.volume * 100.0),
                    ),
                ] {
                    ui.horizontal(|ui| {
                        ui.label(meta(name));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.label(mono(value, 14.5, TEXT));
                        });
                    });
                }
                ui.add_space(6.0);
                self.volume_controls(ui, channel, &mut change);
                ui.add_space(8.0);
                if let Some(role) = self.roles(ui, channel) {
                    change = Some(Edit::Role(role));
                }
                ui.add_space(4.0);
                let mut included = channel.included;
                if toggle(ui, &mut included, tr("Nivelar esta aplicación")).changed() {
                    change = Some(Edit::Managed(included));
                }
                if channel.manual && self.mode == Mode::Active {
                    ui.label(meta(tr("Cambiaste su volumen a mano y KAudio lo respeta.")));
                    if ui.add(button(tr("Volver a nivelar"))).clicked() {
                        change = Some(Edit::Resume);
                    }
                }
            });
        });
        let Some(edit) = change else { return };
        let ctx = ui.ctx().clone();
        let name = channel.name.clone();
        match edit {
            Edit::Resume => self.engine.resume(name),
            Edit::Volume(volume) => self.move_volume(channel, volume),
            Edit::Mute(muted) => self.engine.mute(name, muted),
            Edit::Solo(on) => self.engine.solo(on.then_some(name)),
            Edit::Cap(percent) => self.change_cap(&name, percent),
            Edit::Managed(value) => {
                self.quick_change(&ctx, |config| config.set_managed(&name, value));
            }
            Edit::Role(Some(role)) => {
                self.quick_change(&ctx, |config| config.set_role(&name, role));
            }
            Edit::Role(None) => self.quick_change(&ctx, |config| {
                config.app_priorities.remove(&name.to_lowercase());
            }),
        }
    }

    fn volume_controls(&self, ui: &mut Ui, channel: &Channel, change: &mut Option<Edit>) {
        let value_row = |ui: &mut Ui, name: &str, percent: f32| {
            ui.horizontal(|ui| {
                ui.label(label(name, 14.0));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(mono(format!("{percent:.0} %"), 14.5, TEXT));
                });
            });
        };
        let mut percent = (self.volume_of(channel) * 100.0).round();
        value_row(ui, tr("Tu volumen"), percent);
        if ui
            .push_id("volume", |ui| {
                slider(ui, &mut percent, 0.0..=100.0, 1.0, tr("Tu volumen"))
            })
            .inner
            .changed()
        {
            *change = Some(Edit::Volume(percent / 100.0));
        }
        ui.horizontal(|ui| {
            let size = vec2((ui.available_width() - 8.0) / 2.0, 34.0);
            ui.spacing_mut().item_spacing.x = 8.0;
            let solo = self.snapshot.solo.as_ref() == Some(&channel.name);
            let shape =
                |on: bool, text| if on { primary(text) } else { button(text) }.min_size(size);
            let text = if channel.muted {
                tr("Activar sonido")
            } else {
                tr("Silenciar")
            };
            if ui.add(shape(channel.muted, text)).clicked() {
                *change = Some(Edit::Mute(!channel.muted));
            }
            let text = if solo {
                tr("Oír todas")
            } else {
                tr("Oír solo esta")
            };
            if ui
                .add(shape(solo, text))
                .on_hover_text(tr(
                    "Silencia las demás aplicaciones hasta que lo quites o salgas de KAudio.",
                ))
                .clicked()
            {
                *change = Some(Edit::Solo(!solo));
            }
        });
        ui.add_space(4.0);
        let cap = self
            .config
            .app_caps
            .get(&channel.name.to_lowercase())
            .copied();
        let mut capped = cap.is_some();
        if toggle(ui, &mut capped, tr("Poner un tope"))
            .on_hover_text(tr(
                "Con KAudio en marcha, esta aplicación nunca pasa de este volumen de Windows.",
            ))
            .changed()
        {
            *change = Some(Edit::Cap(capped.then_some(FIRST_CAP)));
        }
        if let Some(cap) = cap {
            let mut percent = f32::from(cap);
            value_row(ui, tr("Volumen máximo"), percent);
            if ui
                .push_id("cap", |ui| {
                    slider(ui, &mut percent, 5.0..=100.0, 1.0, tr("Volumen máximo"))
                })
                .inner
                .changed()
            {
                *change = Some(Edit::Cap(Some(percent as u8)));
            }
        }
    }

    fn roles(&self, ui: &mut Ui, channel: &Channel) -> Option<Option<Role>> {
        let assigned = self
            .config
            .app_priorities
            .get(&channel.name.to_lowercase())
            .copied();
        let automatic = if channel.protected {
            tr("Juego protegido: no baja por otras aplicaciones.").to_owned()
        } else {
            crate::localized_format!(
                "KAudio decide. Ahora: {}.",
                "KAudio decides. Currently: {}.",
                channel.role.label()
            )
        };
        let explanation = assigned.map_or(automatic.clone(), |role| role.description().to_owned());
        let mut options = vec![(None, "Auto", automatic)];
        options.extend(
            Role::ALL.map(|role| (Some(role), role.label(), role.description().to_owned())),
        );
        let width = ui.available_width();
        let chosen = ui
            .add_enabled_ui(channel.included && self.config.priorities_enabled, |ui| {
                segments(
                    ui,
                    Id::new(("roles", &channel.name)),
                    assigned,
                    &options,
                    width,
                    38.0,
                    RED,
                )
            })
            .inner;
        // Dos líneas reservadas para que el panel no salte al cambiar de prioridad.
        let (area, _) = ui.allocate_exact_size(vec2(width, 38.0), Sense::hover());
        let galley =
            ui.painter()
                .layout(explanation, egui::FontId::proportional(13.0), MUTED, width);
        ui.painter()
            .galley(area.min + vec2(0.0, 2.0), galley, MUTED);
        chosen
    }

    fn app_icon(&mut self, ui: &Ui, rect: Rect, channel: &Channel) {
        let texture = self
            .icons
            .get(ui.ctx(), &channel.name, channel.path.as_ref());
        let faded = if channel.included { 1.0 } else { 0.4 };
        let painter = ui.painter();
        painter.rect_filled(rect, rect.width() * 0.28, BG);
        if let Some(texture) = texture {
            painter.image(
                texture,
                rect.shrink(rect.width() * 0.16),
                Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                Color32::WHITE.gamma_multiply(faded),
            );
            return;
        }
        painter.text(
            rect.center(),
            Align2::CENTER_CENTER,
            channel.title.chars().next().unwrap_or('?').to_uppercase(),
            heading(rect.width() * 0.46),
            TEXT.gamma_multiply(faded),
        );
    }

    fn channel_state<'a>(&self, channel: &'a Channel, time: f64) -> (Cow<'a, str>, Color32) {
        if !channel.included {
            return (tr("Sin nivelar").into(), DIM);
        }
        if channel.hushed {
            return (tr("Callada por ahora").into(), DIM);
        }
        if channel.muted {
            return (tr("Silenciada").into(), DIM);
        }
        if self.mode == Mode::Monitor {
            let text = if self.audible(channel, time) {
                tr("Sonando")
            } else {
                tr("En silencio")
            };
            return (text.into(), MUTED);
        }
        if let Some(focus) = channel.focus_name.as_ref().filter(|_| channel.ducked) {
            return (
                crate::localized_format!("Cede a {focus}", "Yields to {focus}").into(),
                HOT,
            );
        }
        let text = if channel.manual {
            tr("Volumen manual")
        } else if channel.ducked {
            tr("Cede prioridad")
        } else if channel.capped {
            tr("En su tope")
        } else if channel.peak_limited {
            tr("Picos reducidos")
        } else if channel.crowded {
            tr("Mezcla compartida")
        } else if channel.settling {
            tr("Midiendo")
        } else if !self.audible(channel, time) {
            tr("En silencio")
        } else if channel.protected {
            tr("Juego protegido")
        } else {
            tr("Sonando")
        };
        let active = channel.ducked || channel.peak_limited || channel.crowded;
        (text.into(), if active { HOT } else { MUTED })
    }

    fn target(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.label(label(tr("Nivel objetivo"), 14.0));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(mono(format!("{:.1} dB", self.config.target_db), 16.0, TEXT));
            });
        });
        let min = (-42.0_f32)
            .min(self.config.target_db)
            .max(self.config.gate_db + 0.5);
        let max = (-4.0_f32).max(self.config.target_db);
        if slider(
            ui,
            &mut self.config.target_db,
            min..=max,
            0.5,
            tr("Nivel objetivo"),
        )
        .on_hover_text(tr(
            "Las aplicaciones más altas que este nivel bajan. Más a la derecha, menos corrección.",
        ))
        .changed()
        {
            self.engine.apply(&self.config, self.mode);
            self.next_pending_save = Some(Instant::now() + Duration::from_millis(450));
        }
    }

    fn switches(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        let before = self.config.clone();
        let mut next = before.clone();
        toggle(ui, &mut next.priorities_enabled, tr("Prioridades")).on_hover_text(tr(
            "Hace espacio a la prioridad más alta cuando varias aplicaciones coinciden en la misma salida.",
        ));
        if next.priorities_enabled {
            ui.label(meta(tr("Cuánto baja el fondo")));
            let current = DUCKS
                .into_iter()
                .min_by(|a, b| {
                    let far = |duck: &f32| (duck - next.priority_duck_db).abs();
                    far(a).total_cmp(&far(b))
                })
                .unwrap_or(DUCKS[1]);
            let options = [
                (
                    DUCKS[0],
                    tr("Poco"),
                    tr("Hasta 8 dB: el fondo sigue presente.").to_owned(),
                ),
                (
                    DUCKS[1],
                    tr("Bastante"),
                    tr("Hasta 12 dB: la primera se entiende con claridad.").to_owned(),
                ),
                (
                    DUCKS[2],
                    tr("Mucho"),
                    tr("Hasta 18 dB: el fondo casi desaparece.").to_owned(),
                ),
            ];
            let width = ui.available_width();
            if let Some(duck) = segments(ui, Id::new("duck"), current, &options, width, 34.0, RED) {
                next.priority_duck_db = duck;
            }
            ui.add_space(4.0);
        }
        toggle(ui, &mut next.protect_games, tr("Proteger juegos")).on_hover_text(tr(
            "Los juegos en Auto no bajan por otras aplicaciones y conservan sus golpes y ambientes.",
        ));
        toggle(ui, &mut next.peak_guard, tr("Reducir picos")).on_hover_text(tr(
            "Baja poco a poco las aplicaciones que saturan una y otra vez. Un golpe suelto no cambia nada.",
        ));
        toggle(
            ui,
            &mut next.autopause_enabled,
            tr("Automatizar vídeo y voz"),
        )
        .on_hover_text(tr(
            "Reduce o pausa la música cuando empieza un vídeo o detecta voz.",
        ));
        let mut capped = next.output_limit_percent.is_some();
        let cap = match next.output_limit_percent {
            Some(percent) => crate::localized_format!(
                "Limitar Windows al {percent} %",
                "Cap Windows volume at {percent}%"
            ),
            None => tr("Limitar volumen de Windows").to_owned(),
        };
        if toggle(ui, &mut capped, &cap)
            .on_hover_text(tr(
                "Limita la salida elegida. Al desactivar el límite conserva el volumen actual.",
            ))
            .changed()
        {
            next.output_limit_percent = capped.then_some(40);
            if capped && next.boost_enabled {
                next.boost_gain_db = 0.0;
            }
        }
        if next != before {
            self.quick_change(&ctx, |config| *config = next);
        }
        let mut dry_run = self.mode == Mode::Simulate;
        if toggle(ui, &mut dry_run, tr("Simular ajustes"))
            .on_hover_text(tr("Calcula el nivel y la corrección sin tocar el volumen."))
            .changed()
        {
            self.mode(if dry_run {
                Mode::Simulate
            } else {
                Mode::Monitor
            });
        }
        if self.call_ducking {
            ui.add_space(8.0);
            ui.label(
                meta(tr(
                    "Windows baja un 80 % los demás sonidos cuando empieza una llamada.",
                ))
                .color(AMBER),
            );
            ui.add_space(4.0);
            if ui.add(button(tr("Que no los baje"))).clicked() {
                self.set_call_ducking(false);
            }
        }
    }

    fn profile_picker(&mut self, ui: &mut Ui) {
        ui.label(label(tr("Perfil"), 14.0));
        let mut selected = None;
        ui.horizontal(|ui| {
            let width = (ui.available_width() - 42.0).max(85.0);
            egui::ComboBox::from_id_salt("profile-mixer")
                .width(width)
                .truncate()
                .selected_text(self.profiles.label(&self.config))
                .show_ui(ui, |ui| {
                    for name in self.profiles.entries.keys() {
                        if ui
                            .selectable_label(self.profiles.active.as_ref() == Some(name), name)
                            .clicked()
                        {
                            selected = Some(name.clone());
                        }
                    }
                });
            if ui
                .add(button("+").min_size(vec2(34.0, 32.0)))
                .on_hover_text(tr("Nuevo perfil"))
                .clicked()
            {
                self.profile_edit = Some(ProfileEdit::new());
            }
        });
        if let Some(auto) = self.auto.as_ref().filter(|auto| auto.previous.is_some()) {
            let app = self.app_title(&auto.app);
            ui.label(meta(crate::localized_format!(
                "Lo ha cargado {app}. Al cerrarla vuelven tus ajustes anteriores.",
                "Loaded by {app}. Your previous settings return when it closes."
            )));
        }
        if let Some(name) = selected {
            self.apply_profile(&name);
        }
    }

    /// Nombre visible de un ejecutable. Si no tiene audio abierto queda el del archivo.
    pub(super) fn app_title(&self, name: &str) -> String {
        self.snapshot
            .channels
            .iter()
            .find(|row| row.name.eq_ignore_ascii_case(name))
            .map_or_else(|| name.to_owned(), |row| row.title.to_string())
    }

    fn route(&mut self, ui: &mut Ui) {
        let status = self.snapshot.boost.clone();
        let value = |v: Option<f32>| v.map_or_else(|| "—".into(), |n| format!("{n:.1}"));
        card().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(label(tr("Salida procesada"), 15.0));
            egui::Grid::new("master-measurements")
                .num_columns(3)
                .show(ui, |ui| {
                    for text in [tr("Medición"), tr("Entrada"), tr("Salida")] {
                        ui.label(meta(text));
                    }
                    ui.end_row();
                    for (text, input, output) in [
                        (
                            "LUFS 0,4 s",
                            status.input.momentary,
                            status.output.momentary,
                        ),
                        (
                            "LUFS 3 s",
                            status.input.short_term,
                            status.output.short_term,
                        ),
                        ("Pico dBTP", status.input.true_peak, status.output.true_peak),
                    ] {
                        ui.label(meta(text));
                        ui.label(mono(value(input), 13.0, TEXT));
                        ui.label(mono(value(output), 13.0, TEXT));
                        ui.end_row();
                    }
                });
            let mut bypass = status.bypass;
            if toggle(ui, &mut bypass, tr("Comparar sin ajuste")).changed() {
                self.engine.compare(bypass);
            }
        });
    }
}

fn cap_height(tube: Rect, cap: f32) -> f32 {
    tube.bottom() - tube.height() * cap
}

const MODE_ROW: f32 = 40.0;
const MODE_PAD: f32 = 5.0;
const MODE_TEXT: f32 = 28.0;

/// Todas las filas tienen los mismos modos.
fn mode_columns(width: f32) -> usize {
    if width >= 1040.0 { 8 } else { 4 }
}

fn modes_height(width: f32) -> f32 {
    let rows = MixMode::ALL.len().div_ceil(mode_columns(width));
    rows as f32 * MODE_ROW + 2.0 * MODE_PAD + MODE_TEXT
}

fn outline(ui: &Ui, response: &egui::Response, rect: Rect, radius: f32) {
    if response.has_focus() {
        ui.painter()
            .rect_stroke(rect, radius, Stroke::new(2.0_f32, HOT), StrokeKind::Inside);
    }
}

/// Texto centrado que se recorta con puntos suspensivos si no cabe.
fn centered(
    painter: &egui::Painter,
    center: egui::Pos2,
    width: f32,
    text: &str,
    font: egui::FontId,
    color: Color32,
) {
    let mut job = egui::text::LayoutJob::simple_singleline(text.to_owned(), font, color);
    job.wrap = egui::text::TextWrapping::truncate_at_width(width);
    let galley = painter.layout_job(job);
    painter.galley(center - galley.size() / 2.0, galley, color);
}

/// Windows antepone el tipo de dispositivo; el modelo va entre paréntesis.
fn short_device(name: &str) -> &str {
    name.split_once('(')
        .map_or(name, |(_, model)| model.trim_end_matches(')'))
}

pub(super) fn meter_scale(db: f32) -> f32 {
    ((db + 60.0) / 60.0).clamp(0.0, 1.0)
}

fn db_display(db: f32) -> String {
    if db <= SILENCE_DB + 0.1 {
        tr("sin señal").into()
    } else {
        format!("{db:.0} dB")
    }
}

fn gain_display(gain: f32) -> String {
    if gain > -0.15 {
        tr("sin cambios").into()
    } else {
        format!("{gain:.1} dB")
    }
}
