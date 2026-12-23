//! Atajos que funcionan con cualquier ventana delante, también con un juego.
use std::{
    sync::mpsc,
    thread::{self, JoinHandle},
};

use anyhow::{Context, Result};
use windows::Win32::{
    Foundation::{LPARAM, WPARAM},
    System::Threading::GetCurrentThreadId,
    UI::{
        Input::KeyboardAndMouse::{
            HOT_KEY_MODIFIERS, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, RegisterHotKey,
            UnregisterHotKey, VIRTUAL_KEY, VK_K, VK_M, VK_NEXT, VK_O, VK_PRIOR,
        },
        WindowsAndMessaging::{
            GetMessageW, MSG, PM_NOREMOVE, PeekMessageW, PostThreadMessageW, WM_HOTKEY, WM_QUIT,
        },
    },
};

use crate::i18n::tr;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shortcut {
    Balance,
    Mute,
    Solo,
    Louder,
    Quieter,
}

impl Shortcut {
    const ALL: [Self; 5] = [
        Self::Balance,
        Self::Mute,
        Self::Solo,
        Self::Louder,
        Self::Quieter,
    ];

    fn key(self) -> VIRTUAL_KEY {
        match self {
            Self::Balance => VK_K,
            Self::Mute => VK_M,
            Self::Solo => VK_O,
            Self::Louder => VK_PRIOR,
            Self::Quieter => VK_NEXT,
        }
    }

    fn modifiers(self) -> HOT_KEY_MODIFIERS {
        let keys = MOD_CONTROL | MOD_ALT | MOD_SHIFT;
        // Solo el volumen se repite al mantener la tecla.
        match self {
            Self::Louder | Self::Quieter => keys,
            _ => keys | MOD_NOREPEAT,
        }
    }

    fn keys(self) -> &'static str {
        match self {
            Self::Balance => tr("Ctrl + Alt + Mayús + K"),
            Self::Mute => tr("Ctrl + Alt + Mayús + M"),
            Self::Solo => tr("Ctrl + Alt + Mayús + O"),
            Self::Louder => tr("Ctrl + Alt + Mayús + Re Pág"),
            Self::Quieter => tr("Ctrl + Alt + Mayús + Av Pág"),
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Balance => tr("Iniciar o pausar la nivelación"),
            Self::Mute => tr("Silenciar la aplicación que tienes delante"),
            Self::Solo => tr("Oír solo la aplicación que tienes delante"),
            Self::Louder => tr("Subir su volumen"),
            Self::Quieter => tr("Bajar su volumen"),
        }
    }

    pub fn help() -> [(&'static str, &'static str); 5] {
        Self::ALL.map(|shortcut| (shortcut.label(), shortcut.keys()))
    }
}

/// Mantiene registrados los atajos. Al soltarlo quedan libres para otras aplicaciones.
pub struct Hotkeys {
    id: u32,
    thread: Option<JoinHandle<()>>,
    events: mpsc::Receiver<Shortcut>,
    /// Combinaciones que ya usa otra aplicación.
    pub taken: Vec<&'static str>,
}

impl Hotkeys {
    pub fn start(wake: impl Fn() + Send + 'static) -> Result<Self> {
        let (ready, registered) = mpsc::channel();
        let (send, events) = mpsc::channel();
        // Windows entrega los atajos en la cola del hilo que los registra.
        let thread = thread::Builder::new()
            .name("kaudio-hotkeys".into())
            .spawn(move || {
                let mut message = MSG::default();
                // La cola debe existir antes de que nadie pueda pedir la salida.
                let _ = unsafe { PeekMessageW(&mut message, None, 0, 0, PM_NOREMOVE) };
                let mut taken = vec![];
                for (index, shortcut) in Shortcut::ALL.into_iter().enumerate() {
                    if unsafe {
                        RegisterHotKey(
                            None,
                            index as i32,
                            shortcut.modifiers(),
                            u32::from(shortcut.key().0),
                        )
                    }
                    .is_err()
                    {
                        taken.push(shortcut.keys());
                    }
                }
                let _ = ready.send((unsafe { GetCurrentThreadId() }, taken));
                while unsafe { GetMessageW(&mut message, None, 0, 0) }.0 > 0 {
                    if message.message == WM_HOTKEY
                        && let Some(shortcut) = Shortcut::ALL.get(message.wParam.0)
                    {
                        let _ = send.send(*shortcut);
                        wake();
                    }
                }
                for index in 0..Shortcut::ALL.len() {
                    let _ = unsafe { UnregisterHotKey(None, index as i32) };
                }
            })?;
        let (id, taken) = registered
            .recv()
            .context("No se pudieron activar los atajos de teclado")?;
        Ok(Self {
            id,
            thread: Some(thread),
            events,
            taken,
        })
    }

    pub fn event(&self) -> Option<Shortcut> {
        self.events.try_recv().ok()
    }
}

impl Drop for Hotkeys {
    fn drop(&mut self) {
        let asked = unsafe { PostThreadMessageW(self.id, WM_QUIT, WPARAM(0), LPARAM(0)) };
        if asked.is_ok()
            && let Some(thread) = self.thread.take()
        {
            let _ = thread.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pressed_shortcut_arrives_and_the_thread_ends() {
        let (send, woken) = mpsc::channel();
        let hotkeys = Hotkeys::start(move || {
            let _ = send.send(());
        })
        .unwrap();
        unsafe { PostThreadMessageW(hotkeys.id, WM_HOTKEY, WPARAM(2), LPARAM(0)) }.unwrap();
        woken
            .recv_timeout(std::time::Duration::from_secs(5))
            .unwrap();
        assert_eq!(hotkeys.event(), Some(Shortcut::Solo));
        drop(hotkeys);
        assert!(woken.recv().is_err());
    }
}
