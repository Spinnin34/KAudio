//! Identidad de las aplicaciones que emiten audio: nombre legible, ruta e indicio de juego.
use std::{
    ffi::OsString,
    os::windows::ffi::OsStringExt,
    path::{Path, PathBuf},
    sync::Arc,
};

use windows::{
    Win32::System::{
        Diagnostics::ToolHelp::{
            CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
            TH32CS_SNAPPROCESS,
        },
        Threading::{
            OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
            QueryFullProcessImageNameW,
        },
    },
    core::PWSTR,
};

use crate::platform::Handle;

#[derive(Clone, Debug)]
pub struct App {
    pub exe: Arc<str>,
    pub lower: Arc<str>,
    pub title: Arc<str>,
    pub path: Option<Arc<Path>>,
    pub game: bool,
}

/// Carpetas de tiendas y lanzadores, en minúsculas y entre separadores.
const GAME_FOLDERS: [&str; 10] = [
    r"\steamapps\common\",
    r"\hoyoplay\games\",
    r"\epic games\",
    r"\riot games\",
    r"\xboxgames\",
    r"\gog galaxy\games\",
    r"\ubisoft game launcher\games\",
    r"\ea games\",
    r"\wuthering waves\",
    r"\battle.net\games\",
];

/// Ejecutables habituales cuando un sistema antitrampas oculta la ruta del proceso.
const GAME_NAMES: [&str; 12] = [
    "zenlesszonezero",
    "genshinimpact",
    "yuanshen",
    "starrail",
    "bh3",
    "client-win64-shipping",
    "valorant-win64-shipping",
    "league of legends",
    "cs2",
    "overwatch",
    "minecraft",
    "robloxplayerbeta",
];

const HELPERS: [&str; 9] = [
    "launcher",
    "browser",
    "webhelper",
    "crash",
    "updater",
    "steam",
    "helper",
    "setup",
    "wallpaper",
];

const TITLES: [(&str, &str); 14] = [
    ("chrome", "Google Chrome"),
    ("msedge", "Microsoft Edge"),
    ("firefox", "Firefox"),
    ("brave", "Brave"),
    ("opera", "Opera"),
    ("discord", "Discord"),
    ("spotify", "Spotify"),
    ("ms-teams", "Microsoft Teams"),
    ("vlc", "VLC"),
    ("steam", "Steam"),
    ("steamwebhelper", "Steam (web)"),
    ("genshinimpact", "Genshin Impact"),
    ("starrail", "Honkai: Star Rail"),
    ("zenlesszonezero", "Zenless Zone Zero"),
];

/// Ejecutable de la ventana que tiene el foco. `None` si es la de KAudio o no hay ninguna.
pub fn foreground() -> Option<Arc<str>> {
    use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(GetForegroundWindow(), Some(&mut pid)) };
    (pid != 0 && pid != std::process::id()).then(|| identify(pid, None).exe)
}

/// `session` es el identificador de la sesión de audio. Lleva la ruta del programa también
/// cuando un sistema antitrampas impide consultar el proceso.
pub fn identify(pid: u32, session: Option<&str>) -> App {
    let path = process_path(pid).or_else(|| session_path(session?, &drives()));
    let exe = path
        .as_deref()
        .and_then(Path::file_name)
        .map(|name| name.to_string_lossy().into_owned())
        // La lista de procesos no necesita abrir el proceso, así que funciona con antitrampas.
        .or_else(|| listed_name(pid))
        .unwrap_or_else(|| format!("PID {pid}"));
    let unity = path
        .as_deref()
        .and_then(Path::parent)
        .is_some_and(|folder| folder.join("UnityPlayer.dll").is_file());
    describe(exe, path, unity)
}

fn describe(exe: String, path: Option<PathBuf>, unity: bool) -> App {
    let lower = exe.to_lowercase();
    let stem = lower.strip_suffix(".exe").unwrap_or(&lower);
    let game = is_game(stem, path.as_deref(), unity);
    let title = title(&exe, stem, path.as_deref(), game);
    App {
        lower: lower.as_str().into(),
        title: title.into(),
        path: path.map(Arc::from),
        game,
        exe: exe.into(),
    }
}

fn is_game(stem: &str, path: Option<&Path>, unity: bool) -> bool {
    if HELPERS.iter().any(|helper| stem.contains(helper)) {
        return false;
    }
    if unity
        || GAME_NAMES.contains(&stem)
        || stem.ends_with("-win64-shipping")
        || stem.ends_with("-wingdk-shipping")
    {
        return true;
    }
    path.is_some_and(|path| {
        let path = path.to_string_lossy().to_lowercase();
        GAME_FOLDERS.iter().any(|folder| path.contains(folder))
    })
}

fn title(exe: &str, stem: &str, path: Option<&Path>, game: bool) -> String {
    if let Some((_, title)) = TITLES.iter().find(|(name, _)| *name == stem) {
        return (*title).into();
    }
    // Unreal usa <Juego>\<Proyecto>\Binaries\Win64\<Proyecto>-Win64-Shipping.exe.
    if stem.contains("-shipping")
        && let Some(folder) = path
            .and_then(|path| path.ancestors().nth(4))
            .and_then(Path::file_name)
    {
        let folder = folder.to_string_lossy();
        return folder.strip_suffix(" Game").unwrap_or(&folder).to_owned();
    }
    if stem == "client-win64-shipping" {
        return "Wuthering Waves".into();
    }
    let name = if exe.len() > 4 && stem.len() < exe.len() {
        &exe[..exe.len() - 4]
    } else {
        exe
    };
    if game {
        return split_words(name);
    }
    let mut letters = name.chars();
    letters
        .next()
        .map(|first| first.to_uppercase().chain(letters).collect())
        .unwrap_or_default()
}

fn split_words(name: &str) -> String {
    let mut text = String::with_capacity(name.len() + 4);
    let mut previous = ' ';
    for letter in name.chars() {
        if letter.is_uppercase() && previous.is_lowercase() {
            text.push(' ');
        }
        text.push(if letter == '_' { ' ' } else { letter });
        previous = letter;
    }
    text
}

fn process_path(pid: u32) -> Option<PathBuf> {
    let process =
        Handle(unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()? });
    let mut buffer = vec![0_u16; 32768];
    let mut length = buffer.len() as u32;
    unsafe {
        QueryFullProcessImageNameW(
            process.0,
            PROCESS_NAME_WIN32,
            PWSTR(buffer.as_mut_ptr()),
            &mut length,
        )
        .ok()?;
    }
    Some(OsString::from_wide(&buffer[..length as usize]).into())
}

/// El identificador tiene la forma `{dispositivo}|\Device\HarddiskVolume3\…\app.exe%b{grupo}`.
fn session_path(id: &str, drives: &[(String, String)]) -> Option<PathBuf> {
    let (_, rest) = id.split_once('|')?;
    let (path, _) = rest.rsplit_once("%b")?;
    drives.iter().find_map(|(device, drive)| {
        let inside = path.strip_prefix(device.as_str())?;
        inside
            .starts_with('\\')
            .then(|| PathBuf::from(format!("{drive}{inside}")))
    })
}

/// Nombre interno de cada unidad, como `\Device\HarddiskVolume3`, y su letra.
fn drives() -> Vec<(String, String)> {
    use windows::{Win32::Storage::FileSystem::QueryDosDeviceW, core::HSTRING};
    ('A'..='Z')
        .filter_map(|letter| {
            let drive = format!("{letter}:");
            let mut buffer = [0_u16; 512];
            let length = unsafe { QueryDosDeviceW(&HSTRING::from(&drive), Some(&mut buffer)) };
            let end = buffer[..length as usize]
                .iter()
                .position(|unit| *unit == 0)?;
            (end > 0).then(|| (String::from_utf16_lossy(&buffer[..end]), drive))
        })
        .collect()
}

fn listed_name(pid: u32) -> Option<String> {
    let snapshot = Handle(unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0).ok()? });
    let mut entry = PROCESSENTRY32W {
        dwSize: size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };
    let mut next = unsafe { Process32FirstW(snapshot.0, &mut entry) };
    while next.is_ok() {
        if entry.th32ProcessID == pid {
            let end = entry.szExeFile.iter().position(|unit| *unit == 0)?;
            return Some(String::from_utf16_lossy(&entry.szExeFile[..end]));
        }
        next = unsafe { Process32NextW(snapshot.0, &mut entry) };
    }
    None
}

pub struct Icon {
    pub size: [usize; 2],
    pub rgba: Vec<u8>,
}

/// Lee el icono del ejecutable. Puede tardar, así que se llama fuera del hilo de audio.
pub fn icon(path: &Path) -> Option<Icon> {
    use std::os::windows::ffi::OsStrExt;
    use windows::{
        Win32::{
            Storage::FileSystem::FILE_ATTRIBUTE_NORMAL,
            UI::{
                Shell::{SHFILEINFOW, SHGFI_ICON, SHGFI_LARGEICON, SHGetFileInfoW},
                WindowsAndMessaging::{DestroyIcon, GetIconInfo, ICONINFO},
            },
        },
        core::PCWSTR,
    };
    let wide: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    let mut file = SHFILEINFOW::default();
    let found = unsafe {
        SHGetFileInfoW(
            PCWSTR(wide.as_ptr()),
            FILE_ATTRIBUTE_NORMAL,
            Some(&mut file),
            size_of::<SHFILEINFOW>() as u32,
            SHGFI_ICON | SHGFI_LARGEICON,
        )
    };
    if found == 0 || file.hIcon.is_invalid() {
        return None;
    }
    let mut info = ICONINFO::default();
    let icon = unsafe { GetIconInfo(file.hIcon, &mut info) }
        .ok()
        .and_then(|()| read_bitmap(&info));
    unsafe {
        use windows::Win32::Graphics::Gdi::DeleteObject;
        let _ = DeleteObject(info.hbmColor.into());
        let _ = DeleteObject(info.hbmMask.into());
        let _ = DestroyIcon(file.hIcon);
    }
    icon
}

fn read_bitmap(info: &windows::Win32::UI::WindowsAndMessaging::ICONINFO) -> Option<Icon> {
    use windows::Win32::Graphics::Gdi::{
        BI_RGB, BITMAP, BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS, GetDC, GetDIBits, GetObjectW,
        ReleaseDC,
    };
    let mut bitmap = BITMAP::default();
    let read = unsafe {
        GetObjectW(
            info.hbmColor.into(),
            size_of::<BITMAP>() as i32,
            Some((&mut bitmap as *mut BITMAP).cast()),
        )
    };
    let (width, height) = (bitmap.bmWidth, bitmap.bmHeight);
    if read == 0 || !(1..=256).contains(&width) || !(1..=256).contains(&height) {
        return None;
    }
    let mut rgba = vec![0_u8; (width * height * 4) as usize];
    let mut header = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            biHeight: -height,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let lines = unsafe {
        let screen = GetDC(None);
        let lines = GetDIBits(
            screen,
            info.hbmColor,
            0,
            height as u32,
            Some(rgba.as_mut_ptr().cast()),
            &mut header,
            DIB_RGB_COLORS,
        );
        ReleaseDC(None, screen);
        lines
    };
    if lines == 0 {
        return None;
    }
    let (pixels, _) = rgba.as_chunks_mut::<4>();
    let opaque = pixels.iter().all(|pixel| pixel[3] == 0);
    for pixel in pixels {
        pixel.swap(0, 2);
        if opaque {
            pixel[3] = 255;
        }
    }
    Some(Icon {
        size: [width as usize, height as usize],
        rgba,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(path: &str) -> App {
        let path = PathBuf::from(path);
        let exe = path.file_name().unwrap().to_string_lossy().into_owned();
        describe(exe, Some(path), false)
    }

    #[test]
    fn recognizes_the_games_and_gives_them_a_readable_name() {
        for (path, title) in [
            (
                r"C:\Program Files\HoYoPlay\games\ZenlessZoneZero Game\ZenlessZoneZero.exe",
                "Zenless Zone Zero",
            ),
            (
                r"C:\Program Files (x86)\Steam\steamapps\common\Wuthering Waves\Client\Binaries\Win64\Client-Win64-Shipping.exe",
                "Wuthering Waves",
            ),
            (
                r"C:\Program Files\Wuthering Waves\Wuthering Waves Game\Client\Binaries\Win64\Client-Win64-Shipping.exe",
                "Wuthering Waves",
            ),
            (
                r"C:\Program Files\Epic Games\Fortnite\FortniteGame\Binaries\Win64\FortniteClient-Win64-Shipping.exe",
                "Fortnite",
            ),
        ] {
            let app = app(path);
            assert!(app.game, "{path}");
            assert_eq!(&*app.title, title);
        }
    }

    #[test]
    fn protected_games_are_recognized_without_their_path() {
        let wuwa = describe("Client-Win64-Shipping.exe".into(), None, false);
        assert!(wuwa.game);
        assert_eq!(&*wuwa.title, "Wuthering Waves");
        assert!(describe("ZenlessZoneZero.exe".into(), None, false).game);
    }

    #[test]
    fn launchers_browsers_and_players_are_not_games() {
        for path in [
            r"C:\Program Files (x86)\Steam\steam.exe",
            r"C:\Program Files\HoYoPlay\games\ZenlessZoneZero Game\ZenlessZoneZero_Data\Plugins\x86_64\ZFGameBrowser.exe",
            r"C:\Program Files\Google\Chrome\Application\chrome.exe",
            r"C:\Users\x\AppData\Roaming\Spotify\Spotify.exe",
            r"C:\Program Files (x86)\Epic Games\Launcher\Portal\EpicGamesLauncher.exe",
        ] {
            assert!(!app(path).game, "{path}");
        }
        assert_eq!(&*app(r"C:\x\chrome.exe").title, "Google Chrome");
    }

    #[test]
    fn a_protected_game_gives_its_path_through_the_audio_session() {
        let drives = [
            (r"\Device\HarddiskVolume3".to_owned(), "C:".to_owned()),
            (r"\Device\HarddiskVolume31".to_owned(), "D:".to_owned()),
        ];
        let path = |id| session_path(id, &drives);
        assert_eq!(
            path(r"{0.0.0}.{d8f3}|\Device\HarddiskVolume3\Juegos\Zen 100%b\Zen.exe%b{0000}"),
            Some(r"C:\Juegos\Zen 100%b\Zen.exe".into())
        );
        assert_eq!(
            path(r"{0.0.0}.{d8f3}|\Device\HarddiskVolume31\a.exe%b{0000}"),
            Some(r"D:\a.exe".into())
        );
        assert_eq!(path("{0.0.0}.{d8f3}|#%b{0000}"), None);
        assert_eq!(path(""), None);
        assert!(super::drives().iter().any(|(_, drive)| drive == "C:"));
    }

    #[test]
    fn reads_the_icon_of_a_windows_program() {
        let _apartment = crate::platform::Apartment::open_shell().unwrap();
        let path = PathBuf::from(std::env::var_os("WINDIR").unwrap()).join("explorer.exe");
        let icon = icon(&path).unwrap();
        assert_eq!(icon.rgba.len(), icon.size[0] * icon.size[1] * 4);
        assert!(
            icon.rgba
                .as_chunks::<4>()
                .0
                .iter()
                .any(|pixel| pixel[3] > 0)
        );
    }
}
