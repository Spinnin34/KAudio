use std::{
    ffi::OsString,
    path::{Path, PathBuf},
};

use anyhow::{Context, Result, bail};
use windows::{
    Win32::{
        Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE},
        System::{
            Com::{COINIT_APARTMENTTHREADED, COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize},
            Threading::CreateMutexW,
        },
        UI::{
            Shell::ShellExecuteW,
            WindowsAndMessaging::{MB_ICONERROR, MB_OK, MessageBoxW, SW_SHOWNORMAL},
        },
    },
    core::{HSTRING, PCWSTR, w},
};
use winreg::{
    RegKey,
    enums::{HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_SET_VALUE},
};

pub struct Apartment;

impl Apartment {
    pub fn open() -> Result<Self> {
        // Each audio thread owns its COM interfaces and balances initialization on drop.
        unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).ok()? };
        Ok(Self)
    }

    pub fn open_shell() -> Result<Self> {
        unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()? };
        Ok(Self)
    }
}

impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe { CoUninitialize() };
    }
}

pub struct Handle(pub HANDLE);
impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

pub fn instance() -> Result<Option<Handle>> {
    let handle = Handle(unsafe { CreateMutexW(None, false, w!("Local\\KAudio.AudioControl.v1"))? });
    Ok((unsafe { GetLastError() } != ERROR_ALREADY_EXISTS).then_some(handle))
}

const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const RUN_NAME: &str = "KAudio";

pub fn gui_executable() -> Result<PathBuf> {
    let exe = std::env::current_exe()?;
    if exe
        .file_stem()
        .is_some_and(|name| name.eq_ignore_ascii_case("kaudio-gui"))
    {
        return Ok(exe);
    }
    let gui = exe.with_file_name("kaudio-gui.exe");
    gui.is_file()
        .then_some(gui)
        .context("No se encontró kaudio-gui.exe junto a kaudio.exe")
}

fn startup_command(exe: &Path) -> OsString {
    let mut command = OsString::from("\"");
    command.push(exe);
    command.push("\" --minimized");
    command
}

pub fn startup() -> Result<Option<OsString>> {
    let key = RegKey::predef(HKEY_CURRENT_USER).open_subkey_with_flags(RUN_KEY, KEY_QUERY_VALUE);
    match key.and_then(|key| key.get_value(RUN_NAME)) {
        Ok(command) => Ok(Some(command)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error).context("No se pudo leer el inicio con Windows"),
    }
}

pub fn startup_stale(command: &OsString) -> Result<bool> {
    Ok(*command != startup_command(&gui_executable()?))
}

pub fn set_startup(enabled: bool) -> Result<()> {
    let user = RegKey::predef(HKEY_CURRENT_USER);
    if enabled {
        let (key, _) = user.create_subkey_with_flags(RUN_KEY, KEY_SET_VALUE)?;
        key.set_value(RUN_NAME, &startup_command(&gui_executable()?))?;
    } else if startup()?.is_some() {
        user.open_subkey_with_flags(RUN_KEY, KEY_SET_VALUE)?
            .delete_value(RUN_NAME)?;
    }
    Ok(())
}

const COMMUNICATIONS_KEY: &str = r"Software\Microsoft\Multimedia\Audio";
const COMMUNICATIONS_NAME: &str = "UserDuckingPreference";

/// Windows baja las demás aplicaciones durante una llamada salvo que se le pida lo contrario.
pub fn call_ducking() -> bool {
    const DO_NOTHING: u32 = 3;
    RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey_with_flags(COMMUNICATIONS_KEY, KEY_QUERY_VALUE)
        .and_then(|key| key.get_value::<u32, _>(COMMUNICATIONS_NAME))
        .map_or(true, |value| value != DO_NOTHING)
}

pub fn set_call_ducking(enabled: bool) -> Result<()> {
    // 1 es el valor de Windows (−80 %) y 3 deja los demás sonidos como están.
    let (key, _) = RegKey::predef(HKEY_CURRENT_USER)
        .create_subkey_with_flags(COMMUNICATIONS_KEY, KEY_SET_VALUE)?;
    key.set_value(COMMUNICATIONS_NAME, &if enabled { 1_u32 } else { 3 })
        .context("No se pudo cambiar el ajuste de llamadas de Windows")
}

/// Respeta «Efectos de animación» de Windows.
pub fn animations() -> bool {
    use windows::Win32::UI::WindowsAndMessaging::{
        SPI_GETCLIENTAREAANIMATION, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW,
    };
    let mut enabled = windows::core::BOOL(1);
    let read = unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some((&raw mut enabled).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    read.is_err() || enabled.as_bool()
}

pub fn open_mixer() -> Result<()> {
    open_settings_uri(w!("ms-settings:apps-volume"))
}
pub fn open_sound() -> Result<()> {
    open_settings_uri(w!("ms-settings:sound"))
}
fn open_settings_uri(uri: PCWSTR) -> Result<()> {
    let result = unsafe {
        ShellExecuteW(
            None,
            w!("open"),
            uri,
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    };
    if result.0 as isize <= 32 {
        bail!("Windows no pudo abrir el mezclador de volumen.")
    }
    Ok(())
}

pub fn show_error(message: &str) {
    let message = HSTRING::from(message);
    unsafe {
        MessageBoxW(None, &message, w!("KAudio"), MB_OK | MB_ICONERROR);
    }
}
const OPEN_SIGNAL: PCWSTR = w!(r"Local\KAudio.ShowWindow.v4");

pub fn open_signal() -> Result<Handle> {
    use windows::Win32::System::Threading::CreateEventW;
    Ok(Handle(unsafe {
        CreateEventW(None, false, false, OPEN_SIGNAL)?
    }))
}

pub fn signal_open() -> Result<bool> {
    use windows::Win32::System::Threading::{EVENT_MODIFY_STATE, OpenEventW, SetEvent};
    let handle = match unsafe { OpenEventW(EVENT_MODIFY_STATE, false, OPEN_SIGNAL) } {
        Ok(handle) => Handle(handle),
        Err(error)
            if error.code() == windows::Win32::Foundation::ERROR_FILE_NOT_FOUND.to_hresult() =>
        {
            return Ok(false);
        }
        Err(error) => return Err(error.into()),
    };
    unsafe {
        SetEvent(handle.0)?;
    }
    use windows::Win32::UI::WindowsAndMessaging::FindWindowW;
    if let Ok(window) = unsafe { FindWindowW(PCWSTR::null(), w!("KAudio")) } {
        wake_window(window.0 as isize);
    }
    Ok(true)
}

pub fn take_open_signal(signal: &Handle) -> bool {
    use windows::Win32::{Foundation::WAIT_OBJECT_0, System::Threading::WaitForSingleObject};
    unsafe { WaitForSingleObject(signal.0, 0) == WAIT_OBJECT_0 }
}

pub fn wake_window(window: isize) {
    use windows::Win32::UI::WindowsAndMessaging::WM_PAINT;
    // Hidden windows do not get normal invalidation paints. Queue one for user actions.
    post_window_message(window, WM_PAINT);
}

fn post_window_message(window: isize, message: u32) {
    use windows::Win32::{
        Foundation::{HWND, LPARAM, WPARAM},
        UI::WindowsAndMessaging::PostMessageW,
    };
    let _ = unsafe { PostMessageW(Some(HWND(window as *mut _)), message, WPARAM(0), LPARAM(0)) };
}
