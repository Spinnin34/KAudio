//! Iconos de las aplicaciones, leídos en segundo plano. Se conservan en memoria al ocultar la
//! ventana y en disco entre sesiones.
use std::{
    collections::HashMap,
    hash::{DefaultHasher, Hash, Hasher},
    io::Write,
    path::{Path, PathBuf},
    sync::{Arc, mpsc},
    thread,
    time::{Duration, Instant},
};

use crate::apps::{self, Icon};

type Answer = (Arc<str>, Option<Icon>);

/// Espera tras un fallo. Crece con cada intento para no insistir sin fin.
const RETRY: Duration = Duration::from_secs(5);
const LAST_RETRY: Duration = Duration::from_secs(300);

enum Slot {
    Loading {
        failures: u32,
    },
    Failed {
        failures: u32,
        at: Instant,
    },
    Ready {
        icon: Icon,
        texture: Option<egui::TextureHandle>,
    },
}

pub(super) struct Icons {
    slots: HashMap<Arc<str>, Slot>,
    folder: PathBuf,
    sender: mpsc::Sender<Answer>,
    answers: mpsc::Receiver<Answer>,
}

impl Icons {
    pub fn new(folder: PathBuf) -> Self {
        let (sender, answers) = mpsc::channel();
        Self {
            slots: HashMap::new(),
            folder,
            sender,
            answers,
        }
    }

    /// Suelta las texturas, que pertenecen a la ventana. Las imágenes se quedan.
    pub fn release(&mut self) {
        for slot in self.slots.values_mut() {
            if let Slot::Ready { texture, .. } = slot {
                *texture = None;
            }
        }
    }

    pub fn receive(&mut self) {
        while let Ok((name, icon)) = self.answers.try_recv() {
            let slot = match icon {
                Some(icon) => Slot::Ready {
                    icon,
                    texture: None,
                },
                None => {
                    let failures = match self.slots.get(&name) {
                        Some(Slot::Loading { failures }) => failures + 1,
                        _ => 1,
                    };
                    let wait = RETRY * 2_u32.saturating_pow(failures - 1).min(60);
                    Slot::Failed {
                        failures,
                        at: Instant::now() + wait.min(LAST_RETRY),
                    }
                }
            };
            self.slots.insert(name, slot);
        }
    }

    pub fn get(
        &mut self,
        ctx: &egui::Context,
        name: &Arc<str>,
        path: Option<&Arc<Path>>,
    ) -> Option<egui::TextureId> {
        let failures = match self.slots.get_mut(name) {
            Some(Slot::Ready { icon, texture }) => {
                let texture = texture.get_or_insert_with(|| {
                    ctx.load_texture(
                        name.to_string(),
                        egui::ColorImage::from_rgba_unmultiplied(icon.size, &icon.rgba),
                        egui::TextureOptions::LINEAR,
                    )
                });
                return Some(texture.id());
            }
            Some(Slot::Loading { .. }) => return None,
            Some(Slot::Failed { at, .. }) if Instant::now() < *at => return None,
            Some(Slot::Failed { failures, .. }) => *failures,
            None => 0,
        };
        // Sin ruta no se anota nada: puede llegar con la próxima sesión de la aplicación.
        let path = path?.clone();
        let (sender, ctx, answer) = (self.sender.clone(), ctx.clone(), name.clone());
        let file = cache_file(&self.folder, name, &path);
        let started = thread::Builder::new()
            .name("kaudio-icon".into())
            .spawn(move || {
                // El shell de Windows exige un apartamento de un solo hilo.
                let _apartment = crate::platform::Apartment::open_shell();
                let icon = cached(&file, &path, apps::icon);
                let _ = sender.send((answer, icon));
                ctx.request_repaint();
            });
        if started.is_ok() {
            self.slots.insert(name.clone(), Slot::Loading { failures });
        }
        None
    }
}

/// Dos programas pueden llamarse igual, como los navegadores basados en Chromium.
fn cache_file(folder: &Path, name: &str, path: &Path) -> PathBuf {
    let mut hasher = DefaultHasher::new();
    path.hash(&mut hasher);
    folder.join(format!("{name}-{:016x}.png", hasher.finish()))
}

/// Usa la copia guardada salvo que el programa se haya actualizado después.
fn cached(file: &Path, path: &Path, extract: impl Fn(&Path) -> Option<Icon>) -> Option<Icon> {
    let changed = |path: &Path| path.metadata().and_then(|data| data.modified()).ok();
    let fresh = match (changed(file), changed(path)) {
        (Some(copy), Some(program)) => copy >= program,
        (copy, _) => copy.is_some(),
    };
    if fresh && let Some(icon) = read(file) {
        return Some(icon);
    }
    match extract(path) {
        Some(icon) => {
            // Sin copia en disco solo se pierde rapidez en el siguiente arranque.
            let _ = write(file, &icon);
            Some(icon)
        }
        None => read(file),
    }
}

fn read(file: &Path) -> Option<Icon> {
    let image = image::load_from_memory(&std::fs::read(file).ok()?)
        .ok()?
        .to_rgba8();
    let size = [image.width() as usize, image.height() as usize];
    (size[0] <= 256 && size[1] <= 256).then(|| Icon {
        size,
        rgba: image.into_raw(),
    })
}

fn write(file: &Path, icon: &Icon) -> anyhow::Result<()> {
    use anyhow::Context;
    let folder = file.parent().context("Carpeta de iconos inválida")?;
    std::fs::create_dir_all(folder)?;
    let mut data = std::io::Cursor::new(vec![]);
    image::write_buffer_with_format(
        &mut data,
        &icon.rgba,
        icon.size[0] as u32,
        icon.size[1] as u32,
        image::ColorType::Rgba8,
        image::ImageFormat::Png,
    )?;
    let mut copy = tempfile::NamedTempFile::new_in(folder)?;
    copy.write_all(data.get_ref())?;
    copy.persist(file)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Icon {
        Icon {
            size: [2, 1],
            rgba: vec![255, 0, 0, 255, 0, 0, 255, 128],
        }
    }

    #[test]
    fn a_saved_icon_survives_when_the_program_cannot_be_read() {
        let folder = tempfile::tempdir().unwrap();
        let program = folder.path().join("game.exe");
        std::fs::write(&program, "v1").unwrap();
        let file = cache_file(&folder.path().join("icons"), "game.exe", &program);
        assert!(cached(&file, &program, |_| None).is_none());
        assert!(cached(&file, &program, |_| Some(sample())).is_some());
        // Ya está en disco: no vuelve a leer el programa.
        let again = cached(&file, &program, |_| panic!("lectura repetida")).unwrap();
        assert_eq!((again.size, again.rgba), (sample().size, sample().rgba));
        // Tras una actualización lo intenta de nuevo y, si falla, sirve la copia.
        let later = std::time::SystemTime::now() + Duration::from_secs(60);
        std::fs::File::options()
            .write(true)
            .open(&program)
            .unwrap()
            .set_modified(later)
            .unwrap();
        assert!(cached(&file, &program, |_| None).is_some());
        std::fs::write(&file, "roto").unwrap();
        assert!(cached(&file, &program, |_| None).is_none());
    }

    #[test]
    fn a_failure_is_retried_and_images_outlive_the_window() {
        let folder = tempfile::tempdir().unwrap();
        let mut icons = Icons::new(folder.path().to_owned());
        let name: Arc<str> = "app.exe".into();
        let ctx = egui::Context::default();
        icons.sender.send((name.clone(), None)).unwrap();
        icons.receive();
        assert!(matches!(
            icons.slots[&name],
            Slot::Failed { failures: 1, at } if at > Instant::now()
        ));
        icons.sender.send((name.clone(), Some(sample()))).unwrap();
        icons.receive();
        assert!(icons.get(&ctx, &name, None).is_some());
        icons.release();
        assert!(icons.get(&ctx, &name, None).is_some());
    }
}
