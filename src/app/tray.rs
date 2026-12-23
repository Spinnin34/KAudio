use crate::i18n::tr;
use std::{collections::HashMap, sync::mpsc};

use anyhow::Result;
use image::{RgbaImage, imageops::FilterType};
use tray_icon::{
    Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent,
    menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu},
};

use crate::{config::Profiles, engine::Mode};

enum Event {
    Menu(String),
    Click,
}

pub enum Action {
    Open,
    Balance,
    Priority,
    Startup,
    Sound,
    Profile(String),
    Quit,
}

pub struct Tray {
    icon: TrayIcon,
    logo: RgbaImage,
    open: MenuItem,
    balance: MenuItem,
    priority: CheckMenuItem,
    startup: CheckMenuItem,
    sound: MenuItem,
    quit: MenuItem,
    profile_menu: Submenu,
    profile_items: HashMap<String, String>,
    events: mpsc::Receiver<Event>,
    rendered: Option<(Mode, bool, bool, Option<usize>)>,
}

impl Tray {
    pub fn new(
        wake: impl Fn() + Clone + Send + Sync + 'static,
        profiles: &Profiles,
    ) -> Result<Self> {
        let menu = Menu::new();
        let open = MenuItem::new(tr("Abrir KAudio"), true, None);
        let balance = MenuItem::new(tr("Iniciar nivelación"), true, None);
        let priority = CheckMenuItem::new(tr("Prioridad de audio"), true, false, None);
        let startup = CheckMenuItem::new(tr("Iniciar con Windows"), true, false, None);
        let profile_menu = Submenu::new(tr("Perfiles"), true);
        let sound = MenuItem::new(tr("Seleccionar salida en Windows"), true, None);
        let quit = MenuItem::new(tr("Salir de KAudio"), true, None);
        menu.append_items(&[
            &open,
            &PredefinedMenuItem::separator(),
            &balance,
            &priority,
            &profile_menu,
            &startup,
            &sound,
            &PredefinedMenuItem::separator(),
            &quit,
        ])?;
        let logo = image::load_from_memory(super::LOGO)?
            .resize(32, 32, FilterType::Lanczos3)
            .to_rgba8();
        let icon = TrayIconBuilder::new()
            .with_tooltip("KAudio")
            .with_icon(icon(&logo, false)?)
            .with_menu(Box::new(menu))
            .with_menu_on_left_click(false)
            .build()?;
        let (send, events) = mpsc::channel();
        let wake_click = wake.clone();
        let click_send = send.clone();
        TrayIconEvent::set_event_handler(Some(move |event| {
            if matches!(
                event,
                TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                }
            ) {
                let _ = click_send.send(Event::Click);
                wake_click();
            }
        }));
        MenuEvent::set_event_handler(Some(move |event: MenuEvent| {
            let _ = send.send(Event::Menu(event.id.0));
            wake();
        }));
        let mut tray = Self {
            icon,
            logo,
            open,
            balance,
            priority,
            startup,
            sound,
            quit,
            profile_menu,
            profile_items: HashMap::new(),
            events,
            rendered: None,
        };
        tray.profiles(profiles);
        Ok(tray)
    }

    pub fn language(&mut self) {
        self.open.set_text(tr("Abrir KAudio"));
        self.sound.set_text(tr("Seleccionar salida en Windows"));
        self.quit.set_text(tr("Salir de KAudio"));
        self.profile_menu.set_text(tr("Perfiles"));
        self.priority.set_text(tr("Prioridad de audio"));
        self.startup.set_text(tr("Iniciar con Windows"));
        self.rendered = None;
    }

    pub fn profiles(&mut self, profiles: &Profiles) {
        while !self.profile_menu.items().is_empty() {
            if self.profile_menu.remove_at(0).is_none() {
                break;
            }
        }
        self.profile_items.clear();
        for name in profiles.entries.keys() {
            let item = MenuItem::new(name, true, None);
            if self.profile_menu.append(&item).is_ok() {
                self.profile_items.insert(item.id().0.clone(), name.clone());
            }
        }
    }

    pub fn event(&self) -> Option<Action> {
        while let Ok(event) = self.events.try_recv() {
            let id = match event {
                Event::Click => return Some(Action::Open),
                Event::Menu(id) => id,
            };
            if id == self.open.id().0 {
                return Some(Action::Open);
            }
            if id == self.balance.id().0 {
                return Some(Action::Balance);
            }
            if id == self.priority.id().0 {
                return Some(Action::Priority);
            }
            if id == self.startup.id().0 {
                return Some(Action::Startup);
            }
            if id == self.sound.id().0 {
                return Some(Action::Sound);
            }
            if id == self.quit.id().0 {
                return Some(Action::Quit);
            }
            if let Some(name) = self.profile_items.get(&id) {
                return Some(Action::Profile(name.clone()));
            }
        }
        None
    }

    pub fn refresh(&mut self, mode: Mode, priority: bool, startup: bool, count: Option<usize>) {
        if self.rendered == Some((mode, priority, startup, count)) {
            return;
        }
        let active = mode == Mode::Active;
        if self
            .rendered
            .is_none_or(|(previous, _, _, _)| previous != mode)
        {
            self.balance.set_text(if active {
                tr("Detener nivelación")
            } else {
                tr("Iniciar nivelación")
            });
            if let Ok(next) = icon(&self.logo, active) {
                let _ = self.icon.set_icon(Some(next));
            }
        }
        let tooltip = match mode {
            Mode::Active => count.map_or_else(
                || tr("KAudio · Nivelación activa").into(),
                |count| {
                    crate::localized_format!(
                        "KAudio · Nivelando {count} aplicaciones",
                        "KAudio · Leveling {count} apps"
                    )
                },
            ),
            Mode::Simulate => tr("KAudio · Simulación").into(),
            Mode::Monitor => tr("KAudio · En espera").into(),
        };
        let _ = self.icon.set_tooltip(Some(&tooltip));
        self.priority.set_checked(priority);
        self.startup.set_checked(startup);
        self.rendered = Some((mode, priority, startup, count));
    }
}

fn icon(logo: &RgbaImage, active: bool) -> Result<Icon> {
    let mut pixels = logo.clone();
    if !active {
        for pixel in pixels.pixels_mut() {
            // En pausa las barras rojas se ven grises.
            let [r, g, b, _] = pixel.0;
            if r > b.saturating_add(15) {
                let gray = ((u16::from(r) * 2 + u16::from(g) + u16::from(b)) / 4) as u8;
                pixel.0[..3].fill(gray);
            }
        }
    }
    Ok(Icon::from_rgba(
        pixels.into_raw(),
        logo.width(),
        logo.height(),
    )?)
}
