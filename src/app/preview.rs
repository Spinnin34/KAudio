//! Capturas de la interfaz sin abrir ventanas ni tocar el audio. Lo usa `examples/ui_preview`.
use std::{path::Path, sync::Arc};

use anyhow::Result;
use egui_software_backend::{BufferMutRef, ColorFieldOrder, EguiSoftwareRender};

use super::{App, style};
use crate::{
    config::{Config, Files, Profiles},
    engine::{Channel, Engine, Mode, Snapshot},
    mix::Role,
};

#[derive(Clone, Copy)]
pub enum Scene {
    Active,
    Paused,
    Empty,
    Settings(usize),
}

fn channel(title: &str, peak_db: f32, gain_db: f32) -> Channel {
    Channel {
        name: format!("{title}.exe").into(),
        title: title.into(),
        path: None,
        game: false,
        protected: false,
        manual: false,
        peak_db,
        gain_db,
        volume: 0.7 * crate::dsp::amp(gain_db),
        base: 0.7,
        capped: false,
        hushed: false,
        included: true,
        settling: false,
        ducked: false,
        focus_name: None,
        peak_limited: false,
        crowded: false,
        role: Role::Normal,
        muted: false,
        sessions: 1,
    }
}

fn snapshot(scene: Scene) -> Snapshot {
    let mut discord = channel("Discord", -21.0, 0.0);
    discord.role = Role::Foreground;
    let game = Channel {
        game: true,
        protected: true,
        ..channel("Zenless Zone Zero", -8.0, -1.8)
    };
    let spotify = Channel {
        ducked: true,
        focus_name: Some("Discord".into()),
        role: Role::Background,
        capped: true,
        base: 0.5,
        ..channel("Spotify", -13.0, -12.0)
    };
    let browser = Channel {
        manual: true,
        ..channel("Google Chrome", -30.0, 0.0)
    };
    let steam = Channel {
        included: false,
        ..channel("Steam", -120.0, 0.0)
    };
    let mut channels = vec![discord, browser, spotify, steam, game];
    channels.sort_by(|a, b| a.name.cmp(&b.name));
    if matches!(scene, Scene::Empty) {
        channels.clear();
    }
    Snapshot {
        output: "Auriculares (G435 Wireless Gaming Headset)".into(),
        output_count: 1,
        channels,
        revision: 1,
        ..Snapshot::default()
    }
}

/// Señal que sube y baja como la real. Steam empieza a sonar y Chrome se cierra a mitad.
fn living(still: &Snapshot, frame: u32) -> Snapshot {
    let mut next = still.clone();
    let time = frame as f32 / 30.0;
    for (index, row) in next.channels.iter_mut().enumerate() {
        if &*row.title == "Steam" && frame > 20 {
            row.included = true;
            row.peak_db = -18.0;
        }
        if row.peak_db > -60.0 {
            row.peak_db += 7.0 * (time * 9.0 + index as f32).sin() * (time * 3.7).cos();
        }
        if row.gain_db < 0.0 {
            row.gain_db = (row.gain_db + 4.0 * (time * 0.9).sin()).min(0.0);
        }
    }
    if (60..95).contains(&frame) {
        next.channels.retain(|row| &*row.title != "Google Chrome");
    }
    next
}

pub fn capture(path: &Path, scene: Scene, width: u32, height: u32) -> Result<()> {
    record(path, scene, width, height, &[], 45..46)
}

/// Arrastra el tope de una columna entre dos alturas y guarda el resultado.
pub fn drag(path: &Path, from: (f32, f32), to: (f32, f32)) -> Result<()> {
    let steps = [(30, from, true), (34, to, true), (38, to, false)];
    render(path, Scene::Active, 1180, 860, &[], &steps, 75..76)
}

/// Dibuja a 30 fotogramas por segundo, pulsa donde indica `clicks` (fotograma, x, y)
/// y guarda los fotogramas de `keep`. Con más de uno, cada archivo lleva su número.
pub fn record(
    path: &Path,
    scene: Scene,
    width: u32,
    height: u32,
    clicks: &[(u32, f32, f32)],
    keep: std::ops::Range<u32>,
) -> Result<()> {
    render(path, scene, width, height, clicks, &[], keep)
}

/// Fotograma, posición y si el botón queda pulsado.
type Step = (u32, (f32, f32), bool);

fn render(
    path: &Path,
    scene: Scene,
    width: u32,
    height: u32,
    clicks: &[(u32, f32, f32)],
    steps: &[Step],
    keep: std::ops::Range<u32>,
) -> Result<()> {
    let numbered = keep.len() > 1;
    let mut config = Config {
        language: crate::i18n::Language::Spanish,
        ..Config::default()
    };
    config.set_role("Discord.exe", Role::Foreground);
    config.set_role("Spotify.exe", Role::Background);
    config.set_cap("Spotify.exe", Some(50));
    config.language.activate();
    let mode = if matches!(scene, Scene::Paused) {
        Mode::Monitor
    } else {
        Mode::Active
    };
    // El motor real queda en espera y oculto: no llega a escribir ningún volumen.
    let engine = Engine::start(config.clone(), Mode::Monitor, false, None)?;
    let files = Files::new(Some(
        std::env::temp_dir().join("kaudio-preview/config.json"),
    ));
    config.hotkeys = true;
    let mut profiles = Profiles {
        active: Some("Gaming".into()),
        ..Profiles::default()
    };
    let game = "zenless zone zero.exe";
    profiles.apps.insert(game.into(), "Gaming".into());
    let mut app = App::new(files, config, profiles, engine, mode, true);
    app.animate = true;
    app.snapshot = Arc::new(snapshot(scene));
    if let Scene::Settings(tab) = scene {
        app.show_tab(tab);
    }
    let still = app.snapshot.clone();
    let ctx = egui::Context::default();
    style::install(&ctx);
    let mut renderer = EguiSoftwareRender::new(ColorFieldOrder::Rgba);
    let (columns, rows) = (width as usize, height as usize);
    for frame in 0..keep.end {
        if numbered && frame % 3 == 0 {
            app.snapshot = Arc::new(living(&still, frame));
        }
        let mut events = vec![];
        for &(at, x, y) in clicks {
            let pos = egui::pos2(x, y);
            if frame == at {
                events.push(egui::Event::PointerMoved(pos));
            }
            if frame == at + 1 || frame == at + 2 {
                events.push(egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: frame == at + 1,
                    modifiers: egui::Modifiers::NONE,
                });
            }
        }
        for (index, &(at, (x, y), pressed)) in steps.iter().enumerate() {
            if frame != at {
                continue;
            }
            let pos = egui::pos2(x, y);
            events.push(egui::Event::PointerMoved(pos));
            if index == 0 || !pressed {
                events.push(egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                });
            }
        }
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(width as f32, height as f32),
            )),
            time: Some(f64::from(frame) / 30.0),
            focused: true,
            events,
            ..Default::default()
        };
        let output = ctx.run_ui(input, |ui| app.draw(ui));
        let geometry = ctx.tessellate(output.shapes, 1.0);
        renderer.render_to_canvas(columns, rows, &geometry, &output.textures_delta, 1.0);
        if !keep.contains(&frame) {
            continue;
        }
        let mut pixels: Vec<[u8; 4]> =
            vec![[style::BG.r(), style::BG.g(), style::BG.b(), 255]; columns * rows];
        renderer.blit_canvas_to_buffer(&mut BufferMutRef::new(&mut pixels, columns, rows));
        for pixel in &mut pixels {
            pixel[3] = 255;
        }
        let file = if numbered {
            path.join(format!("{frame:04}.png"))
        } else {
            path.to_owned()
        };
        image::save_buffer(
            file,
            bytemuck::cast_slice(&pixels),
            width,
            height,
            image::ColorType::Rgba8,
        )?;
    }
    Ok(())
}

/// Abre la ventana real con las sesiones reales en simulación: nunca escribe volúmenes.
/// Usa los ajustes de `kaudio-preview/config.json` en la carpeta temporal, si existen.
pub fn window(hidden: bool) -> Result<()> {
    let files = Files::new(Some(
        std::env::temp_dir().join("kaudio-preview/config.json"),
    ));
    let config = files.load_config()?;
    let (profiles, _) = files.load_profiles();
    let engine = Engine::start(config.clone(), Mode::Simulate, !hidden, None)?;
    let app = App::new(files, config, profiles, engine, Mode::Simulate, !hidden);
    super::window::run(app, crate::platform::open_signal()?, hidden)
}
