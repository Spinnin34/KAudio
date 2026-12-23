use std::{num::NonZeroU32, rc::Rc, time::Instant};

use anyhow::{Context, Result};
use egui_winit::accesskit_winit;
use winit::{
    application::ApplicationHandler,
    dpi::LogicalSize,
    event::WindowEvent,
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy},
    window::{Icon, Theme, Window, WindowId},
};

use super::{App, WINDOW_TITLE, canvas::Canvas, style, tray};
use crate::platform;

pub(super) enum Event {
    Wake,
    Repaint(Instant, u64),
    Accessibility(accesskit_winit::Event),
}

impl From<accesskit_winit::Event> for Event {
    fn from(event: accesskit_winit::Event) -> Self {
        Self::Accessibility(event)
    }
}

struct View {
    ctx: egui::Context,
    input: egui_winit::State,
    canvas: Canvas,
    used_at: Instant,
    ui_scale: u16,
}

impl View {
    fn new(
        event_loop: &ActiveEventLoop,
        proxy: &EventLoopProxy<Event>,
        window: &Rc<Window>,
        ui_scale: u16,
    ) -> Result<Self> {
        let ctx = egui::Context::default();
        style::install(&ctx);
        ctx.set_zoom_factor(f32::from(ui_scale) / 100.0);
        let repaint = proxy.clone();
        ctx.set_request_repaint_callback(move |info| {
            if let Some(at) = Instant::now().checked_add(info.delay) {
                let _ = repaint.send_event(Event::Repaint(at, info.current_cumulative_pass_nr));
            }
        });
        let canvas = Canvas::new(window, event_loop.owned_display_handle())?;
        let mut input = egui_winit::State::new(
            ctx.clone(),
            egui::ViewportId::ROOT,
            window.as_ref(),
            Some(window.scale_factor() as f32),
            Some(Theme::Dark),
            Some(4096),
        );
        input.init_accesskit(event_loop, window, proxy.clone());
        Ok(Self {
            ctx,
            input,
            canvas,
            used_at: Instant::now(),
            ui_scale,
        })
    }

    fn render(&mut self, window: &Window, app: &mut App) -> Result<Option<Instant>> {
        let size = window.inner_size();
        let (Some(width), Some(height)) =
            (NonZeroU32::new(size.width), NonZeroU32::new(size.height))
        else {
            return Ok(None);
        };
        if app.config.ui_scale != self.ui_scale {
            self.ui_scale = app.config.ui_scale;
            self.ctx.set_zoom_factor(f32::from(self.ui_scale) / 100.0);
        }
        let input = self.input.take_egui_input(window);
        let output = self.ctx.run_ui(input, |ui| app.draw(ui));
        self.input
            .handle_platform_output(window, output.platform_output);
        // El audio y su medición no dependen de estos fotogramas. En segundo plano se
        // dibuja menos para dejar la GPU a lo que esté delante, como un juego.
        let busy = style::in_transition(&self.ctx) || self.used_at.elapsed().as_millis() < 700;
        let frame = match (self.canvas.accelerated(), window.has_focus()) {
            // Ambos plazos quedan por debajo de un refresco de 60 Hz para no perder uno de
            // cada dos. Mientras algo se mueve, las pantallas rápidas llegan a 120.
            (true, true) if busy => 8,
            (true, true) => 12,
            (false, true) => 33,
            (true, false) => 50,
            (false, false) => 160,
        };
        let next = output
            .viewport_output
            .get(&egui::ViewportId::ROOT)
            .and_then(|viewport| {
                Instant::now().checked_add(
                    viewport
                        .repaint_delay
                        .max(std::time::Duration::from_millis(frame)),
                )
            });
        let pixels_per_point = output.pixels_per_point;
        let geometry = self.ctx.tessellate(output.shapes, pixels_per_point);

        self.canvas.paint(
            width,
            height,
            pixels_per_point,
            &geometry,
            &output.textures_delta,
        )?;
        Ok(next)
    }
}

struct Runtime {
    app: App,
    signal: platform::Handle,
    proxy: EventLoopProxy<Event>,
    window: Option<Rc<Window>>,
    view: Option<View>,
    repaint_at: Option<Instant>,
    error: Option<anyhow::Error>,
    hidden: bool,
    minimized: bool,
    redraw_pending: bool,
}

pub(super) fn run(app: App, signal: platform::Handle, minimized: bool) -> Result<()> {
    let event_loop = EventLoop::<Event>::with_user_event().build()?;
    let proxy = event_loop.create_proxy();
    let mut runtime = Runtime {
        app,
        signal,
        proxy,
        window: None,
        view: None,
        repaint_at: None,
        error: None,
        hidden: minimized,
        minimized: false,
        redraw_pending: false,
    };
    event_loop.run_app(&mut runtime)?;
    runtime.error.map_or(Ok(()), Err)
}

impl Runtime {
    fn fail(&mut self, event_loop: &ActiveEventLoop, error: anyhow::Error) {
        self.error = Some(error);
        event_loop.exit();
    }

    fn redraw(&mut self) {
        if !self.redraw_pending
            && !self.hidden
            && !self.minimized
            && self.view.is_some()
            && let Some(window) = &self.window
        {
            self.redraw_pending = true;
            window.request_redraw();
        }
    }

    fn free_view(&mut self) {
        self.app.flush_target();
        self.view = None;
        self.repaint_at = None;
        self.redraw_pending = false;
        self.app.set_visible(false);
    }

    fn open_view(&mut self, event_loop: &ActiveEventLoop) -> Result<()> {
        if self.view.is_none()
            && let Some(window) = &self.window
        {
            self.view = Some(View::new(
                event_loop,
                &self.proxy,
                window,
                self.app.config.ui_scale,
            )?);
            self.app.set_visible(true);
        }
        Ok(())
    }

    fn show(&mut self, event_loop: &ActiveEventLoop) {
        let Some(window) = self.window.clone() else {
            return;
        };
        self.hidden = false;
        self.minimized = false;
        // AccessKit must attach while the native window is still hidden.
        if let Err(error) = self.open_view(event_loop) {
            self.fail(event_loop, error);
            return;
        }
        self.app.set_visible(true);
        window.set_visible(true);
        window.set_minimized(false);
        window.focus_window();
        self.redraw();
    }

    fn start(&mut self, event_loop: &ActiveEventLoop) -> Result<()> {
        let logo = super::logo_rgba()?;
        let (width, height) = logo.dimensions();
        let window = event_loop.create_window(
            Window::default_attributes()
                .with_title(WINDOW_TITLE)
                .with_visible(false)
                .with_active(!self.hidden)
                .with_theme(Some(Theme::Dark))
                .with_inner_size(LogicalSize::new(1180.0, 860.0))
                .with_min_inner_size(LogicalSize::new(720.0, 540.0))
                .with_window_icon(Some(Icon::from_rgba(logo.into_raw(), width, height)?)),
        )?;
        let window = Rc::new(window);
        style::caption(window.as_ref());
        self.window = Some(window);
        let wake = self.proxy.clone();
        self.app.wake = Some(std::sync::Arc::new(move || {
            let _ = wake.send_event(Event::Wake);
        }));
        self.app.sync_hotkeys();
        let wake = self.proxy.clone();
        match tray::Tray::new(
            move || {
                let _ = wake.send_event(Event::Wake);
            },
            &self.app.profiles,
        ) {
            Ok(tray) => self.app.tray = Some(tray),
            Err(error) => {
                self.app.notice = Some(format!("La bandeja no está disponible. {error:#}"));
                self.hidden = false;
            }
        }
        if !self.hidden {
            self.show(event_loop);
        }
        self.app.refresh_tray();
        self.tray_events(event_loop);
        Ok(())
    }

    fn tray_events(&mut self, event_loop: &ActiveEventLoop) {
        if platform::take_open_signal(&self.signal) {
            self.show(event_loop);
        }
        while let Some(event) = self.app.tray.as_ref().and_then(tray::Tray::event) {
            match event {
                tray::Action::Open => self.show(event_loop),
                tray::Action::Quit => {
                    self.app.flush_target();
                    event_loop.exit();
                    return;
                }
                event => self.app.use_tray_action(event),
            }
            self.redraw();
        }
        while let Some(shortcut) = self
            .app
            .hotkeys
            .as_ref()
            .and_then(super::hotkeys::Hotkeys::event)
        {
            self.app.use_shortcut(shortcut);
            self.redraw();
        }
    }
}

impl ApplicationHandler<Event> for Runtime {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_none()
            && let Err(error) = self.start(event_loop)
        {
            self.fail(event_loop, error);
        }
    }

    fn user_event(&mut self, event_loop: &ActiveEventLoop, event: Event) {
        match event {
            Event::Wake => self.tray_events(event_loop),
            Event::Repaint(at, pass)
                if self
                    .view
                    .as_ref()
                    .is_some_and(|view| view.ctx.cumulative_pass_nr() == pass) =>
            {
                self.repaint_at = Some(self.repaint_at.map_or(at, |old| old.min(at)));
            }
            Event::Accessibility(event)
                if self
                    .window
                    .as_ref()
                    .is_some_and(|window| window.id() == event.window_id) =>
            {
                if let Some(view) = &mut self.view {
                    match event.window_event {
                        accesskit_winit::WindowEvent::InitialTreeRequested => {
                            view.ctx.enable_accesskit()
                        }
                        accesskit_winit::WindowEvent::AccessibilityDeactivated => {
                            view.ctx.disable_accesskit()
                        }
                        accesskit_winit::WindowEvent::ActionRequested(action) => {
                            view.input.on_accesskit_action_request(action)
                        }
                    }
                    self.redraw();
                }
            }
            _ => {}
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        let Some(window) = self.window.clone().filter(|window| window.id() == id) else {
            return;
        };
        let mut redraw = false;
        if let Some(view) = &mut self.view {
            redraw = view.input.on_window_event(&window, &event).repaint;
            if matches!(
                event,
                WindowEvent::CursorMoved { .. }
                    | WindowEvent::MouseInput { .. }
                    | WindowEvent::MouseWheel { .. }
                    | WindowEvent::KeyboardInput { .. }
            ) {
                view.used_at = Instant::now();
            }
        }
        match event {
            WindowEvent::CloseRequested => {
                self.app.flush_target();
                if self.app.config.close_to_tray && self.app.tray.is_some() {
                    self.hidden = true;
                    window.set_visible(false);
                    self.free_view();
                } else {
                    event_loop.exit();
                }
            }
            WindowEvent::Destroyed => event_loop.exit(),
            WindowEvent::RedrawRequested => {
                self.redraw_pending = false;
                self.tray_events(event_loop);
                if !self.hidden && window.is_minimized().unwrap_or(false) {
                    self.minimized = true;
                    self.app.set_visible(false);
                } else if !self.hidden {
                    if self.minimized {
                        self.minimized = false;
                        self.app.set_visible(true);
                    }
                    if let Some(view) = &mut self.view {
                        match view
                            .render(&window, &mut self.app)
                            .context("No se pudo dibujar KAudio")
                        {
                            Ok(next) => self.repaint_at = next,
                            Err(error) => self.fail(event_loop, error),
                        }
                    }
                }
            }
            WindowEvent::Resized(_) if !self.hidden => {
                let minimized = window.is_minimized().unwrap_or(false);
                if minimized != self.minimized {
                    self.minimized = minimized;
                    self.app.set_visible(!minimized);
                }
                self.redraw();
            }
            _ if redraw => self.redraw(),
            _ => {}
        }
    }

    fn exiting(&mut self, _: &ActiveEventLoop) {
        self.app.close();
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        self.tray_events(event_loop);
        let now = Instant::now();
        let switched = self.app.follow_apps(now);
        let changed = self.app.tick_ui(now) | switched;
        if self.view.is_none() || self.hidden || self.minimized {
            event_loop.set_control_flow(
                self.app
                    .auto_deadline()
                    .map_or(ControlFlow::Wait, ControlFlow::WaitUntil),
            );
            return;
        }
        let scheduled = self.repaint_at.is_some_and(|at| now >= at);
        if scheduled {
            self.repaint_at = None;
        }
        if changed || scheduled {
            self.redraw();
        }
        let mut deadline = self.app.next_snapshot;
        for next in [
            self.repaint_at,
            self.app.next_pending_save,
            self.app.auto_deadline(),
        ]
        .into_iter()
        .flatten()
        {
            deadline = deadline.min(next);
        }
        event_loop.set_control_flow(ControlFlow::WaitUntil(deadline));
    }
}
