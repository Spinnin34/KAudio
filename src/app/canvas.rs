//! Lienzo de la ventana. Usa la GPU y recurre a la CPU si OpenGL no está disponible.
use std::{ffi::CString, num::NonZeroU32, rc::Rc, sync::Arc};

use anyhow::{Context, Result, anyhow};
use egui_glow::{Painter, glow};
use egui_software_backend::{BufferMutRef, ColorFieldOrder, EguiSoftwareRender};
use glutin::{
    config::ConfigTemplateBuilder,
    context::{ContextAttributesBuilder, PossiblyCurrentContext},
    display::{Display, DisplayApiPreference},
    prelude::*,
    surface::{Surface, SurfaceAttributesBuilder, SwapInterval, WindowSurface},
};
use raw_window_handle::{HasDisplayHandle, HasWindowHandle};
use winit::{event_loop::OwnedDisplayHandle, window::Window};

use super::style::BG;

pub(super) enum Canvas {
    Gpu(Box<Gpu>),
    Cpu(Box<Cpu>),
}

impl Canvas {
    pub fn new(window: &Rc<Window>, display: OwnedDisplayHandle) -> Result<Self> {
        Gpu::new(window)
            .map(|gpu| Self::Gpu(Box::new(gpu)))
            .or_else(|_| Cpu::new(window, display).map(|cpu| Self::Cpu(Box::new(cpu))))
    }

    /// La CPU dibuja menos fotogramas para no gastar de más.
    pub fn accelerated(&self) -> bool {
        matches!(self, Self::Gpu(_))
    }

    pub fn paint(
        &mut self,
        width: NonZeroU32,
        height: NonZeroU32,
        scale: f32,
        geometry: &[egui::ClippedPrimitive],
        textures: &egui::TexturesDelta,
    ) -> Result<()> {
        match self {
            Self::Gpu(gpu) => gpu.paint(width, height, scale, geometry, textures),
            Self::Cpu(cpu) => cpu.paint(width, height, scale, geometry, textures),
        }
    }
}

pub(super) struct Gpu {
    painter: Painter,
    surface: Surface<WindowSurface>,
    context: PossiblyCurrentContext,
    size: (NonZeroU32, NonZeroU32),
}

impl Gpu {
    fn new(window: &Window) -> Result<Self> {
        let raw_window = window.window_handle()?.as_raw();
        let raw_display = window.display_handle()?.as_raw();
        let display =
            unsafe { Display::new(raw_display, DisplayApiPreference::Wgl(Some(raw_window)))? };
        let template = ConfigTemplateBuilder::new()
            .with_depth_size(0)
            .with_stencil_size(0)
            .with_alpha_size(0)
            .compatible_with_native_window(raw_window)
            .build();
        let config = unsafe { display.find_configs(template)? }
            .min_by_key(|config| (config.num_samples(), config.depth_size()))
            .context("Sin configuración de OpenGL")?;
        let attributes = ContextAttributesBuilder::new().build(Some(raw_window));
        let context = unsafe { display.create_context(&config, &attributes)? };
        let size = window.inner_size();
        let size = (
            NonZeroU32::new(size.width.max(1)).expect("ancho"),
            NonZeroU32::new(size.height.max(1)).expect("alto"),
        );
        let surface = unsafe {
            display.create_window_surface(
                &config,
                &SurfaceAttributesBuilder::<WindowSurface>::new().build(raw_window, size.0, size.1),
            )?
        };
        let context = context.make_current(&surface)?;
        let _ = surface.set_swap_interval(&context, SwapInterval::Wait(NonZeroU32::MIN));
        let gl = unsafe {
            glow::Context::from_loader_function(|name| {
                CString::new(name).map_or(std::ptr::null(), |name| display.get_proc_address(&name))
            })
        };
        let painter = Painter::new(Arc::new(gl), "", None, true)
            .map_err(|error| anyhow!("OpenGL: {error}"))?;
        Ok(Self {
            painter,
            surface,
            context,
            size,
        })
    }

    fn paint(
        &mut self,
        width: NonZeroU32,
        height: NonZeroU32,
        scale: f32,
        geometry: &[egui::ClippedPrimitive],
        textures: &egui::TexturesDelta,
    ) -> Result<()> {
        if self.size != (width, height) {
            self.surface.resize(&self.context, width, height);
            self.size = (width, height);
        }
        let size = [width.get(), height.get()];
        self.painter.clear(size, BG.to_normalized_gamma_f32());
        self.painter
            .paint_and_update_textures(size, scale, geometry, textures);
        self.surface.swap_buffers(&self.context)?;
        Ok(())
    }
}

impl Drop for Gpu {
    fn drop(&mut self) {
        self.painter.destroy();
    }
}

pub(super) struct Cpu {
    surface: softbuffer::Surface<OwnedDisplayHandle, Rc<Window>>,
    renderer: EguiSoftwareRender,
}

impl Cpu {
    fn new(window: &Rc<Window>, display: OwnedDisplayHandle) -> Result<Self> {
        let context = softbuffer::Context::new(display)
            .map_err(|error| anyhow!("No se pudo preparar la ventana: {error}"))?;
        let surface = softbuffer::Surface::new(&context, window.clone())
            .map_err(|error| anyhow!("No se pudo preparar el lienzo: {error}"))?;
        Ok(Self {
            surface,
            renderer: EguiSoftwareRender::new(ColorFieldOrder::Bgra),
        })
    }

    fn paint(
        &mut self,
        width: NonZeroU32,
        height: NonZeroU32,
        scale: f32,
        geometry: &[egui::ClippedPrimitive],
        textures: &egui::TexturesDelta,
    ) -> Result<()> {
        self.surface
            .resize(width, height)
            .map_err(|error| anyhow!("{error}"))?;
        let (columns, rows) = (width.get() as usize, height.get() as usize);
        self.renderer
            .render_to_canvas(columns, rows, geometry, textures, scale);
        let mut buffer = self
            .surface
            .buffer_mut()
            .map_err(|error| anyhow!("{error}"))?;
        buffer.fill(u32::from_be_bytes([0, BG.r(), BG.g(), BG.b()]));
        let mut pixels = BufferMutRef::new(bytemuck::cast_slice_mut(&mut buffer), columns, rows);
        self.renderer.blit_canvas_to_buffer(&mut pixels);
        buffer.present().map_err(|error| anyhow!("{error}"))
    }
}
