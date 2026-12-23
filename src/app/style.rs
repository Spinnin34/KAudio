//! Paleta, tipografía y controles propios de KAudio.
use egui::{
    self, Color32, CornerRadius, FontFamily, FontId, Mesh, Pos2, Rect, Response, RichText, Sense,
    Shape, Stroke, StrokeKind, TextStyle, Ui, pos2, vec2,
};

pub const BG: Color32 = Color32::from_rgb(4, 4, 5);
pub const CARD: Color32 = Color32::from_rgb(17, 17, 19);
pub const RAISED: Color32 = Color32::from_rgb(32, 32, 35);
pub const BORDER: Color32 = Color32::from_rgb(44, 44, 48);
pub const RED: Color32 = Color32::from_rgb(255, 20, 51);
pub const HOT: Color32 = Color32::from_rgb(255, 92, 104);
pub const DEEP: Color32 = Color32::from_rgb(112, 0, 22);
pub const TEXT: Color32 = Color32::from_rgb(247, 247, 248);
pub const MUTED: Color32 = Color32::from_rgb(170, 170, 176);
pub const DIM: Color32 = Color32::from_rgb(126, 126, 133);
pub const AMBER: Color32 = Color32::from_rgb(255, 186, 73);

pub fn install(ctx: &egui::Context) {
    ctx.set_theme(egui::ThemePreference::Dark);
    let mut fonts = egui::FontDefinitions::default();
    let folder = std::path::PathBuf::from(
        std::env::var_os("WINDIR").unwrap_or_else(|| r"C:\Windows".into()),
    )
    .join("Fonts");
    let fallback = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    for (name, files, family) in [
        ("ui", ["segoeui.ttf", "arial.ttf"], FontFamily::Proportional),
        (
            "heading",
            ["bahnschrift.ttf", "seguisb.ttf"],
            FontFamily::Name("heading".into()),
        ),
        (
            "strong",
            ["seguisb.ttf", "arialbd.ttf"],
            FontFamily::Name("strong".into()),
        ),
        (
            "meter",
            ["bahnschrift.ttf", "consola.ttf"],
            FontFamily::Monospace,
        ),
    ] {
        let family = fonts
            .families
            .entry(family)
            .or_insert_with(|| fallback.clone());
        if let Some(bytes) = files
            .iter()
            .find_map(|file| std::fs::read(folder.join(file)).ok())
        {
            family.insert(0, name.to_owned());
            fonts.font_data.insert(
                name.to_owned(),
                std::sync::Arc::new(egui::FontData::from_owned(bytes).tweak(egui::FontTweak {
                    // Alinea las cifras de Bahnschrift y el texto de Segoe entre sí.
                    y_offset_factor: if matches!(name, "heading" | "meter") {
                        0.07
                    } else {
                        -0.04
                    },
                    ..Default::default()
                })),
            );
        }
    }
    ctx.set_fonts(fonts);
    let mut style = egui::Style {
        visuals: egui::Visuals::dark(),
        animation_time: 0.16,
        ..Default::default()
    };
    style
        .text_styles
        .insert(TextStyle::Body, FontId::proportional(14.0));
    style
        .text_styles
        .insert(TextStyle::Button, FontId::proportional(14.0));
    style.spacing.item_spacing = vec2(8.0, 8.0);
    style.spacing.button_padding = vec2(12.0, 6.0);
    style.spacing.interact_size.y = 32.0;
    style.spacing.menu_margin = egui::Margin::same(8);
    // La barra flota sobre el margen y solo aparece al acercarse.
    style.spacing.scroll = egui::style::ScrollStyle {
        bar_width: 6.0,
        floating_width: 3.0,
        foreground_color: false,
        floating_allocated_width: 0.0,
        dormant_background_opacity: 0.0,
        dormant_handle_opacity: 0.0,
        active_background_opacity: 0.0,
        interact_background_opacity: 0.0,
        ..egui::style::ScrollStyle::floating()
    };
    let visuals = &mut style.visuals;
    visuals.panel_fill = BG;
    visuals.window_fill = CARD;
    visuals.window_corner_radius = CornerRadius::same(14);
    visuals.menu_corner_radius = CornerRadius::same(10);
    visuals.extreme_bg_color = BG;
    visuals.faint_bg_color = CARD;
    visuals.window_stroke = Stroke::new(1.0_f32, BORDER);
    visuals.override_text_color = Some(TEXT);
    visuals.hyperlink_color = HOT;
    visuals.warn_fg_color = AMBER;
    visuals.selection.bg_fill = Color32::from_rgb(150, 8, 32);
    visuals.selection.stroke = Stroke::new(1.0_f32, TEXT);
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, BORDER);
    for (widget, fill, outline) in [
        (&mut visuals.widgets.inactive, RAISED, BORDER),
        (
            &mut visuals.widgets.hovered,
            Color32::from_rgb(46, 46, 50),
            BORDER,
        ),
        (&mut visuals.widgets.active, DEEP, RED),
        (&mut visuals.widgets.open, RAISED, BORDER),
    ] {
        widget.bg_fill = fill;
        widget.weak_bg_fill = fill;
        widget.bg_stroke = Stroke::new(1.0_f32, outline);
        widget.fg_stroke = Stroke::new(1.5_f32, TEXT);
        widget.corner_radius = CornerRadius::same(8);
        widget.expansion = 0.0;
    }
    ctx.set_global_style(style);
}

pub fn heading(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("heading".into()))
}

pub fn strong(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("strong".into()))
}

pub fn title(text: impl Into<String>, size: f32) -> RichText {
    RichText::new(text).font(heading(size)).color(TEXT)
}

pub fn label(text: impl Into<String>, size: f32) -> RichText {
    RichText::new(text).font(strong(size)).color(TEXT)
}

pub fn meta(text: impl Into<String>) -> RichText {
    RichText::new(text).size(13.0).color(MUTED)
}

pub fn mono(text: impl Into<String>, size: f32, color: Color32) -> RichText {
    RichText::new(text)
        .font(FontId::monospace(size))
        .color(color)
}

pub fn card() -> egui::Frame {
    egui::Frame::new()
        .fill(CARD)
        .corner_radius(14)
        .inner_margin(18)
}

pub fn button(text: &str) -> egui::Button<'_> {
    egui::Button::new(RichText::new(text).font(strong(14.0)).color(TEXT))
        .min_size(vec2(0.0, 36.0))
        .corner_radius(9)
}

pub fn primary(text: &str) -> egui::Button<'_> {
    // El texto casi negro sobre rojo vivo mantiene un contraste superior a 5:1.
    egui::Button::new(RichText::new(text).font(strong(14.0)).color(BG))
        .min_size(vec2(0.0, 38.0))
        .fill(RED)
        .stroke(Stroke::NONE)
        .corner_radius(9)
}

pub fn mix(a: Color32, b: Color32, amount: f32) -> Color32 {
    a.lerp_to_gamma(b, amount.clamp(0.0, 1.0))
}

pub fn ease(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(3)
}

/// Transición entre dos estados. `time` va en segundos.
pub fn glide(ui: &Ui, id: egui::Id, on: bool, time: f32) -> f32 {
    let time = if motion(ui.ctx()) { time } else { 0.0 };
    let t = ui.ctx().animate_bool_with_time(id, on, time);
    // Igual de suave al entrar que al salir.
    t * t * (3.0 - 2.0 * t)
}

/// Entrada de un contenido: vale 0 cuando cambia `key` y llega a 1 en `time` segundos.
/// La primera vez que se ve el contenido ya está en su sitio.
pub fn enter(ctx: &egui::Context, id: egui::Id, key: impl std::hash::Hash, time: f32) -> f32 {
    #[derive(Clone, Copy)]
    struct Entry {
        key: egui::Id,
        start: f64,
    }
    let now = ctx.input(|input| input.time);
    let key = egui::Id::new(key);
    let entry = match ctx.data(|data| data.get_temp::<Entry>(id)) {
        Some(entry) if entry.key == key => entry,
        previous => {
            let start = if previous.is_some() {
                now
            } else {
                f64::NEG_INFINITY
            };
            let entry = Entry { key, start };
            ctx.data_mut(|data| data.insert_temp(id, entry));
            entry
        }
    };
    since(ctx, entry.start, time)
}

/// Avance suavizado, de 0 a 1, de una animación que empezó en `start`.
pub fn since(ctx: &egui::Context, start: f64, time: f32) -> f32 {
    if !motion(ctx) {
        return 1.0;
    }
    let t = ((ctx.input(|input| input.time) - start) / f64::from(time)) as f32;
    if t < 1.0 {
        animating(ctx);
    }
    ease(t)
}

/// Dibuja `add` desplazado y translúcido mientras entra, sin mover la maquetación.
pub fn entering<R>(ui: &mut Ui, t: f32, from: egui::Vec2, add: impl FnOnce(&mut Ui) -> R) -> R {
    let opacity = ui.opacity();
    ui.multiply_opacity(t);
    let shift = egui::emath::TSTransform::from_translation(from * (1.0 - t));
    let result = ui.with_visual_transform(shift, add).inner;
    ui.set_opacity(opacity);
    result
}

/// Pide otro fotograma y avisa a la ventana de que hay una transición en marcha.
fn animating(ctx: &egui::Context) {
    let pass = ctx.cumulative_pass_nr();
    ctx.data_mut(|data| data.insert_temp(egui::Id::new("animating"), pass));
    ctx.request_repaint();
}

/// Indica si el último fotograma dejó alguna transición a medias.
pub fn in_transition(ctx: &egui::Context) -> bool {
    ctx.data(|data| data.get_temp::<u64>(egui::Id::new("animating")))
        .is_some_and(|pass| pass + 1 >= ctx.cumulative_pass_nr())
}

#[derive(Clone, Copy)]
struct Spring {
    at: f32,
    speed: f32,
    time: f64,
}

/// Muelle con amortiguamiento crítico: llega al destino sin pasarse ni rebotar. Conserva la
/// velocidad, así que un cambio a mitad de camino no produce un salto.
pub fn spring(ctx: &egui::Context, id: egui::Id, target: f32, stiffness: f32) -> f32 {
    let (now, elapsed, frame) =
        ctx.input(|input| (input.time, input.unstable_dt, input.predicted_dt));
    let mut state = ctx
        .data(|data| data.get_temp::<Spring>(id))
        .unwrap_or(Spring {
            at: target,
            speed: 0.0,
            time: now,
        });
    if !motion(ctx) {
        state.at = target;
        state.speed = 0.0;
    }
    if state.at != target || state.speed != 0.0 {
        // egui puede repetir el fotograma: el muelle solo avanza una vez. Al salir del reposo
        // el tiempo transcurrido incluye la espera, que no forma parte del movimiento.
        if state.time != now {
            let dt = if state.speed == 0.0 {
                elapsed.min(frame)
            } else {
                elapsed.min(0.06)
            };
            let omega = stiffness.sqrt();
            let offset = state.at - target;
            let push = state.speed + omega * offset;
            let decay = (-omega * dt).exp();
            state.at = target + (offset + push * dt) * decay;
            state.speed = (state.speed - omega * push * dt) * decay;
        }
        let near = 0.002 * target.abs().clamp(1.0, 50.0);
        if (target - state.at).abs() < near && state.speed.abs() < near * 10.0 {
            state.at = target;
            state.speed = 0.0;
        } else {
            animating(ctx);
        }
    }
    state.time = now;
    ctx.data_mut(|data| data.insert_temp(id, state));
    state.at
}

/// Coloca un muelle en su destino sin animarlo.
pub fn settle(ctx: &egui::Context, id: egui::Id) {
    ctx.data_mut(|data| data.remove::<Spring>(id));
}

pub fn set_motion(ctx: &egui::Context, on: bool) {
    ctx.data_mut(|data| data.insert_temp(egui::Id::new("motion"), on));
}

fn motion(ctx: &egui::Context) -> bool {
    ctx.data(|data| data.get_temp(egui::Id::new("motion")))
        .unwrap_or(true)
}

fn focus_ring(ui: &Ui, response: &Response, rect: Rect, radius: f32) {
    if response.has_focus() {
        ui.painter().rect_stroke(
            rect.expand(3.0),
            radius + 3.0,
            Stroke::new(1.5_f32, TEXT),
            StrokeKind::Outside,
        );
    }
}

fn paint_switch(ui: &Ui, response: &Response, center: Pos2, on: bool) {
    let t = spring(ui.ctx(), response.id, f32::from(u8::from(on)), 700.0).clamp(0.0, 1.0);
    let hover = glide(ui, response.id.with("hover"), response.hovered(), 0.12);
    let track = Rect::from_center_size(center, vec2(40.0, 22.0));
    let painter = ui.painter();
    painter.rect(
        track,
        11.0,
        mix(RAISED, RED, t),
        Stroke::new(1.0_f32, mix(mix(BORDER, MUTED, hover), RED, t)),
        StrokeKind::Inside,
    );
    let x = egui::lerp(track.left() + 11.0..=track.right() - 11.0, t);
    // El botón se estira a mitad del recorrido.
    let stretch = (t * std::f32::consts::PI).sin() * 3.0;
    painter.rect_filled(
        Rect::from_center_size(pos2(x, center.y), vec2(15.0 + stretch * 2.0, 15.0)),
        8.0,
        mix(MUTED, TEXT, t.max(hover)),
    );
    focus_ring(ui, response, track, 11.0);
}

/// Fila completa con etiqueta e interruptor.
pub fn toggle(ui: &mut Ui, on: &mut bool, text: &str) -> Response {
    let width = ui.available_width();
    let galley = ui.painter().layout(
        text.to_owned(),
        FontId::proportional(14.0),
        TEXT,
        (width - 56.0).max(40.0),
    );
    let height = (galley.size().y + 12.0).max(36.0);
    let (area, mut response) = ui.allocate_exact_size(vec2(width, height), Sense::click());
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::WidgetType::Checkbox, ui.is_enabled(), *on, text)
    });
    ui.painter().galley(
        pos2(area.left(), area.center().y - galley.size().y / 2.0),
        galley,
        TEXT,
    );
    paint_switch(
        ui,
        &response,
        pos2(area.right() - 20.0, area.center().y),
        *on,
    );
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Selector segmentado: el fondo rojo se desliza hasta la opción elegida.
pub fn segments<T: PartialEq + Copy>(
    ui: &mut Ui,
    id: egui::Id,
    selected: T,
    options: &[(T, &str, String)],
    width: f32,
    height: f32,
    tint: Color32,
) -> Option<T> {
    let (area, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    let radius = height * 0.3;
    ui.painter().rect_filled(area, radius, RAISED);
    let step = width / options.len() as f32;
    let index = options
        .iter()
        .position(|(value, ..)| *value == selected)
        .unwrap_or(0);
    let at = spring(ui.ctx(), id.with("at"), index as f32, 520.0);
    let pill = Rect::from_min_size(
        pos2(area.left() + at * step, area.top()),
        vec2(step, height),
    )
    .shrink(3.0);
    let mut texts = Vec::with_capacity(options.len());
    let mut chosen = None;
    for (position, (value, text, help)) in options.iter().enumerate() {
        let cell = Rect::from_min_size(
            pos2(area.left() + position as f32 * step, area.top()),
            vec2(step, height),
        );
        let response = ui.interact(cell, id.with(position), Sense::click());
        response.widget_info(|| {
            egui::WidgetInfo::selected(
                egui::WidgetType::RadioButton,
                ui.is_enabled(),
                *value == selected,
                *text,
            )
        });
        let hover = glide(ui, response.id.with("hover"), response.hovered(), 0.12);
        let galley = ui
            .painter()
            .layout_no_wrap((*text).to_owned(), strong(12.5), TEXT);
        let text = (cell.center() - galley.size() / 2.0, galley);
        under_pill(ui.painter(), &text, mix(MUTED, TEXT, hover), pill);
        texts.push(text);
        focus_ring(ui, &response, cell.shrink(3.0), radius);
        if response.clicked() && *value != selected {
            chosen = Some(*value);
        }
        response
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(help);
    }
    let ink = if tint == RED { BG } else { TEXT };
    pill_over(ui.painter(), pill, radius - 2.0, tint, ink, &texts);
    chosen
}

/// Deslizador con pista luminosa. Admite ratón y flechas del teclado.
pub fn slider(
    ui: &mut Ui,
    value: &mut f32,
    range: std::ops::RangeInclusive<f32>,
    step: f32,
    name: &str,
) -> Response {
    let (area, mut response) =
        ui.allocate_exact_size(vec2(ui.available_width(), 32.0), Sense::click_and_drag());
    let track = Rect::from_center_size(area.center(), vec2(area.width(), 6.0));
    let travel = track.x_range();
    let (min, max) = (*range.start(), *range.end());
    let mut next = *value;
    // El marco de foco solo ayuda a quien usa el teclado.
    let by_mouse = response.id.with("by-mouse");
    if let Some(pointer) = response.interact_pointer_pos() {
        next = egui::remap_clamp(pointer.x, travel, range.clone());
        response.request_focus();
        ui.data_mut(|data| data.insert_temp(by_mouse, true));
    }
    if response.has_focus() {
        ui.memory_mut(|memory| {
            memory.set_focus_lock_filter(
                response.id,
                egui::EventFilter {
                    horizontal_arrows: true,
                    ..Default::default()
                },
            );
        });
        let presses = ui.input(|input| {
            input.num_presses(egui::Key::ArrowRight) as f32
                - input.num_presses(egui::Key::ArrowLeft) as f32
        });
        next += presses * step;
        if presses != 0.0 {
            ui.data_mut(|data| data.insert_temp(by_mouse, false));
        }
    } else {
        ui.data_mut(|data| data.remove::<bool>(by_mouse));
    }
    next = ((next / step).round() * step).clamp(min, max);
    if (next - *value).abs() > step * 0.5 {
        *value = next;
        response.mark_changed();
    }
    response.widget_info(|| {
        egui::WidgetInfo::slider(ui.is_enabled(), f64::from(*value), name.to_owned())
    });
    let shown = ui
        .ctx()
        .animate_value_with_time(response.id.with("at"), *value, 0.09);
    let t = ((shown - min) / (max - min)).clamp(0.0, 1.0);
    let hover = glide(
        ui,
        response.id.with("hover"),
        response.hovered() || response.dragged(),
        0.14,
    );
    // Barra fina que crece un poco al acercar el ratón.
    let bar = track.expand2(vec2(0.0, 2.0 * hover));
    let radius = bar.height() / 2.0;
    let painter = ui.painter();
    painter.rect_filled(bar, radius, RAISED);
    if t > 0.0 {
        // Nunca más corta que alta, para que conserve los extremos redondos.
        let width = (bar.width() * t).max(bar.height());
        painter.rect_filled(
            Rect::from_min_size(bar.min, vec2(width, bar.height())),
            radius,
            RED,
        );
    }
    if !ui.data(|data| data.get_temp(by_mouse).unwrap_or(false)) {
        focus_ring(ui, &response, bar, radius);
    }
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Trazo de extremos redondos en una sola pieza, sin costuras entre línea y círculos.
fn capsule(a: Pos2, b: Pos2, width: f32, color: Color32) -> Shape {
    const ARC: u32 = 12;
    let angle = (b - a).angle();
    let mut points = Vec::with_capacity(2 * ARC as usize + 2);
    for (end, from) in [
        (b, angle - std::f32::consts::FRAC_PI_2),
        (a, angle + std::f32::consts::FRAC_PI_2),
    ] {
        for step in 0..=ARC {
            let turn = from + std::f32::consts::PI * step as f32 / ARC as f32;
            points.push(end + width / 2.0 * vec2(turn.cos(), turn.sin()));
        }
    }
    Shape::convex_polygon(points, color, Stroke::NONE)
}

/// Texto con su posición, listo para dibujarse bajo o sobre una pastilla.
pub type Placed = (Pos2, std::sync::Arc<egui::Galley>);

/// Texto que queda debajo de la pastilla. Lo que ella tapa por completo no se dibuja.
pub fn under_pill(painter: &egui::Painter, (at, galley): &Placed, color: Color32, pill: Rect) {
    if !pill.contains_rect(Rect::from_min_size(*at, galley.size())) {
        painter.galley_with_override_text_color(*at, galley.clone(), color);
    }
}

/// Pastilla en movimiento: el texto cambia de color justo en el borde que lo cruza.
pub fn pill_over(
    painter: &egui::Painter,
    pill: Rect,
    radius: f32,
    fill: Color32,
    ink: Color32,
    texts: &[Placed],
) {
    painter.rect_filled(pill, radius, fill);
    let painter = painter.with_clip_rect(painter.clip_rect().intersect(pill));
    for (at, galley) in texts {
        if pill.intersects(Rect::from_min_size(*at, galley.size())) {
            painter.galley_with_override_text_color(*at, galley.clone(), ink);
        }
    }
}

/// Logotipo: una barra y un ángulo que forman la K, centrados en `center`.
pub fn mark(painter: &egui::Painter, center: Pos2, height: f32) {
    let width = height * 0.21;
    let half = (height - width) / 2.0;
    // Ancho total de la K, con los extremos redondeados incluidos.
    let side = height * 0.42 - width / 2.0;
    let line = |a: egui::Vec2, b: egui::Vec2| {
        painter.add(capsule(center + a, center + b, width, RED));
    };
    line(vec2(-side, -half), vec2(-side, half));
    let elbow = vec2(-side + width * 1.55, 0.0);
    line(vec2(side, -half), elbow);
    line(elbow, vec2(side, half));
}

#[derive(Clone, Copy, PartialEq)]
pub enum Glyph {
    Mixer,
    Settings,
    Power,
}

/// Iconos de línea dibujados a mano, con el mismo trazo redondeado que el logotipo.
pub fn glyph(painter: &egui::Painter, center: Pos2, size: f32, glyph: Glyph, color: Color32) {
    let stroke = Stroke::new(size * 0.115, color);
    let cap = stroke.width / 2.0;
    let line = |a: egui::Vec2, b: egui::Vec2| {
        painter.add(capsule(
            center + a * size,
            center + b * size,
            stroke.width,
            color,
        ));
    };
    match glyph {
        Glyph::Mixer => {
            for (x, tall) in [(-0.36, 0.2), (0.0, 0.44), (0.36, 0.3)] {
                line(vec2(x, -tall), vec2(x, tall));
            }
        }
        Glyph::Settings => {
            // Engranaje de ocho dientes con flancos suaves.
            let stroke = Stroke::new(size * 0.09, color);
            let points = (0..160)
                .map(|step| {
                    let angle = std::f32::consts::TAU * step as f32 / 160.0;
                    let tooth = ((angle * 8.0).cos() * 2.6).tanh();
                    center + size * (0.395 + 0.06 * tooth) * vec2(angle.cos(), angle.sin())
                })
                .collect();
            painter.add(Shape::closed_line(points, stroke));
            painter.circle_stroke(center, size * 0.15, stroke);
        }
        Glyph::Power => {
            let gap = 0.66;
            let points: Vec<_> = (0..=40)
                .map(|step| {
                    let angle = -std::f32::consts::FRAC_PI_2
                        + gap
                        + (std::f32::consts::TAU - 2.0 * gap) * step as f32 / 40.0;
                    center + size * 0.42 * vec2(angle.cos(), angle.sin())
                })
                .collect();
            painter.circle_filled(points[0], cap, color);
            painter.circle_filled(points[40], cap, color);
            painter.add(Shape::line(points, stroke));
            line(vec2(0.0, -0.48), vec2(0.0, -0.06));
        }
    }
}

/// Columna llena de líquido hasta `level`. La superficie ondula con `swell` en puntos.
pub fn liquid(
    painter: &egui::Painter,
    tube: Rect,
    level: f32,
    swell: f32,
    time: f32,
    colors: [Color32; 2],
) {
    const ARC: usize = 10;
    const MIDDLE: usize = 32;
    let radius = 17.0_f32.min(tube.width() / 2.0);
    let surface = (tube.bottom() - tube.height() * level.clamp(0.0, 1.0)).max(tube.top() + swell);
    let shade = |y: f32| {
        mix(
            colors[0],
            colors[1],
            (tube.bottom() - y) / tube.height().max(1.0),
        )
    };
    // Más puntos en las esquinas para que la curva no se vea poligonal.
    let arc = |step: usize| {
        let angle = std::f32::consts::FRAC_PI_2 * step as f32 / ARC as f32;
        (radius * (1.0 - angle.cos()), radius * (1.0 - angle.sin()))
    };
    let mut columns = Vec::with_capacity(2 * ARC + MIDDLE + 1);
    columns.extend((0..=ARC).map(|step| {
        let (x, inset) = arc(step);
        (tube.left() + x, inset)
    }));
    let inner = tube.width() - 2.0 * radius;
    columns.extend((1..MIDDLE).map(|step| {
        (
            tube.left() + radius + inner * step as f32 / MIDDLE as f32,
            0.0,
        )
    }));
    columns.extend((0..=ARC).rev().map(|step| {
        let (x, inset) = arc(step);
        (tube.right() - x, inset)
    }));
    let mut mesh = Mesh::default();
    let mut crest = Vec::with_capacity(columns.len());
    let mut base = Vec::with_capacity(columns.len());
    for (index, (x, inset)) in columns.into_iter().enumerate() {
        let t = (x - tube.left()) / tube.width();
        let wave = (t * 5.2 + time * 2.1).sin() * 0.62 + (t * 9.7 - time * 2.9).sin() * 0.38;
        let bottom = tube.bottom() - inset;
        let top = (surface + wave * swell).clamp(tube.top() + inset, bottom);
        mesh.colored_vertex(pos2(x, top), shade(top));
        mesh.colored_vertex(pos2(x, bottom), shade(bottom));
        if (tube.left() + 0.5..=tube.right() - 0.5).contains(&x) {
            crest.push(pos2(x, top));
            base.push(pos2(x, bottom - 0.5));
        }
        if index > 0 {
            let at = index as u32 * 2;
            mesh.add_triangle(at - 2, at - 1, at);
            mesh.add_triangle(at - 1, at + 1, at);
        }
    }
    painter.add(Shape::mesh(mesh));
    // Estas líneas suavizan los bordes, que la malla deja dentados.
    painter.add(Shape::line(base, Stroke::new(1.0_f32, colors[0])));
    painter.add(Shape::line(crest, Stroke::new(1.5_f32, shade(surface))));
}

pub fn caption(window: &impl raw_window_handle::HasWindowHandle) {
    use windows::Win32::Graphics::Dwm::{
        DWMWA_BORDER_COLOR, DWMWA_CAPTION_COLOR, DWMWA_TEXT_COLOR, DWMWA_USE_IMMERSIVE_DARK_MODE,
        DwmSetWindowAttribute,
    };
    let Some(hwnd) = hwnd(window) else { return };
    let rgb = |color: Color32| u32::from_le_bytes([color.r(), color.g(), color.b(), 0]);
    for (attribute, value) in [
        (DWMWA_USE_IMMERSIVE_DARK_MODE, 1_u32),
        (DWMWA_CAPTION_COLOR, rgb(BG)),
        (DWMWA_TEXT_COLOR, rgb(TEXT)),
        (DWMWA_BORDER_COLOR, rgb(BORDER)),
    ] {
        // Windows versions without caption color support keep their system caption.
        unsafe {
            let _ = DwmSetWindowAttribute(hwnd, attribute, (&value as *const u32).cast(), 4);
        }
    }
}

pub(super) fn hwnd(
    window: &impl raw_window_handle::HasWindowHandle,
) -> Option<windows::Win32::Foundation::HWND> {
    let raw_window_handle::RawWindowHandle::Win32(raw) = window.window_handle().ok()?.as_raw()
    else {
        return None;
    };
    Some(windows::Win32::Foundation::HWND(raw.hwnd.get() as *mut _))
}
