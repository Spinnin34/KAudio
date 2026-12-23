//! Prueba el motor contra sesiones reales de Windows en una salida elegida.
//! `cargo run --example live_check -- "Altavoces (Steam Streaming Speakers)"`
//! Emite un tono de −55 dBFS desde un proceso hijo, así que apenas se oye.
use std::{
    collections::HashMap,
    path::Path,
    process::{Child, Command},
    sync::Arc,
    time::{Duration, Instant},
};

use anyhow::{Context, Result, ensure};
use kaudio::{
    audio::{Audio, Outputs},
    config::{Config, Ledger},
    engine::{Engine, Mode, observe},
    platform::Apartment,
};
use windows::Win32::{
    Media::{Audio::*, Multimedia::WAVE_FORMAT_IEEE_FLOAT},
    System::Com::CLSCTX_ALL,
};

const NAME: &str = "live_check.exe";

fn main() -> Result<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args.first().is_some_and(|arg| arg == "--tone") {
        return tone(
            &args[1],
            args[2].parse()?,
            args.get(3).map(|v| v.parse()).transpose()?,
        );
    }
    let device = args.first().context("Indica el nombre de una salida")?;
    let volumes = std::env::temp_dir().join("kaudio-live-check.json");
    let _ = std::fs::remove_file(&volumes);
    let config = Config {
        include_only: vec![NAME.into()],
        priorities_enabled: false,
        dense_mix: false,
        peak_guard: false,
        target_db: -80.0,
        gate_db: -100.0,
        slew_db_per_s: 12.0,
        settle_ms: 400.0,
        restore_on_exit: false,
        ..Config::default()
    };

    let engine = Engine::start(config.clone(), Mode::Active, true, Some(volumes.clone()))?;
    std::thread::sleep(Duration::from_millis(1500));
    let started = Instant::now();
    let mut child = spawn(device, 30, None)?;
    let first = wait(&engine, 4.0, |row| row.1 > -60.0)?;
    println!(
        "Sesión nueva detectada en {} ms",
        started.elapsed().as_millis()
    );
    let reduced = wait(&engine, 6.0, |row| row.0 < 0.27)?;
    println!("Reducción aplicada: volumen {:.3}", reduced.0);
    ensure!(
        (first.1 - reduced.1).abs() < 1.5,
        "El medidor depende del volumen: {} y {}",
        first.1,
        reduced.1
    );
    // Sin restaurar equivale a un cierre inesperado del motor y del juego.
    drop(engine);
    child.kill()?;
    child.wait()?;
    ensure!(std::fs::read_to_string(&volumes)?.contains("1.0"));

    let mut child = spawn(device, 30, None)?;
    std::thread::sleep(Duration::from_millis(600));
    println!("Volumen que recuerda Windows: {:.3}", volume()?);
    let restore = Config {
        restore_on_exit: true,
        ..config.clone()
    };
    let engine = Engine::start(restore.clone(), Mode::Active, true, Some(volumes.clone()))?;
    let until = Instant::now() + Duration::from_secs(4);
    let mut lowest = 1.0_f32;
    while Instant::now() < until {
        if let Some(row) = row(&engine) {
            lowest = lowest.min(row.0);
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    println!("Mínimo tras reabrir: {lowest:.3} (sin acumular reducciones)");
    ensure!(lowest > 0.24, "La reducción se acumuló");
    drop(engine);
    let restored = volume()?;
    println!("Volumen al salir: {restored:.3}");
    ensure!((restored - 1.0).abs() < 0.001, "No se recuperó el original");
    child.kill()?;
    child.wait()?;

    let engine = Engine::start(restore, Mode::Active, true, Some(volumes.clone()))?;
    let mut child = spawn(device, 30, Some(0.6))?;
    // La aplicación pone su propio volumen, como hacen los reproductores en cada vídeo.
    wait(&engine, 6.0, |row| (row.0 - 0.6).abs() < 0.001)?;
    let leveled = wait(&engine, 4.0, |row| row.0 < 0.6 * 0.27)?.0;
    println!("La app se puso al 60 % y sigue nivelada: {leveled:.3}");
    ensure!(
        !engine.view().channels.iter().any(|row| row.manual),
        "Un cambio de la aplicación quitó la nivelación"
    );
    drop(engine);
    ensure!((volume()? - 0.6).abs() < 0.001, "No se restauró su volumen");
    child.kill()?;
    child.wait()?;
    controls(device, &config, &volumes)?;
    // Windows recuerda el último volumen: se deja al 100 %.
    let mut child = spawn(device, 1, Some(1.0))?;
    child.wait()?;
    let _ = std::fs::remove_file(&volumes);
    println!("CORRECTO");
    Ok(())
}

/// Volumen, tope y silencio de una aplicación. «Solo» se prueba únicamente sobre la sesión
/// del tono para no callar las aplicaciones de la persona.
fn controls(device: &str, config: &Config, volumes: &Path) -> Result<()> {
    let mut config = Config {
        target_db: -20.0,
        gate_db: -100.0,
        restore_on_exit: true,
        ..config.clone()
    };
    let near = |value: f32| move |row: (f32, f32)| (row.0 - value).abs() < 0.01;
    let name: Arc<str> = NAME.into();
    let engine = Engine::start(config.clone(), Mode::Active, true, Some(volumes.to_owned()))?;
    let mut child = spawn(device, 40, None)?;
    wait(&engine, 4.0, |row| row.1 > -60.0)?;
    engine.volume(name.clone(), 0.8);
    wait(&engine, 2.0, near(0.8))?;
    config.set_cap(NAME, Some(30));
    engine.apply(&config, Mode::Active);
    wait(&engine, 2.0, near(0.3))?;
    println!("Tope del 30 % aplicado sobre un volumen del 80 %");
    engine.apply(&config, Mode::Monitor);
    wait(&engine, 2.0, near(0.8))?;
    engine.apply(&config, Mode::Active);
    wait(&engine, 2.0, near(0.3))?;
    let manual = |engine: &Engine| {
        let view = engine.view();
        view.channels
            .iter()
            .any(|row| &*row.name == NAME && row.manual)
    };
    ensure!(manual(&engine), "Se olvidó el volumen manual al pausar");
    child.kill()?;
    child.wait()?;
    std::thread::sleep(Duration::from_millis(300));
    let mut child = spawn(device, 40, None)?;
    std::thread::sleep(Duration::from_millis(800));
    wait(&engine, 4.0, |row| row.1 > -60.0)?;
    ensure!(manual(&engine), "Se olvidó el volumen manual al reabrir");
    config.set_cap(NAME, None);
    engine.apply(&config, Mode::Active);
    wait(&engine, 2.0, near(0.8))?;
    println!("Sin tope vuelve al 80 % y sigue siendo manual tras pausar y reabrir");
    engine.mute(name.clone(), true);
    std::thread::sleep(Duration::from_millis(300));
    ensure!(muted()?, "No se silenció");
    engine.mute(name, false);
    std::thread::sleep(Duration::from_millis(300));
    ensure!(!muted()?, "No volvió el sonido");
    drop(engine);
    ensure!((volume()? - 0.8).abs() < 0.01, "No se restauró el volumen");

    // Un silencio de «solo» sin deshacer equivale a un cierre inesperado.
    let silenced = volumes.with_extension("muted.json");
    let path = silenced.clone();
    std::thread::spawn(move || -> Result<()> {
        let _apartment = Apartment::open()?;
        let mut sessions = HashMap::new();
        Audio::open()?.refresh(
            &mut Outputs::default(),
            &mut sessions,
            &mut Ledger::default(),
        )?;
        let mut ledger = Ledger::open(Some(path));
        for session in sessions.values_mut().filter(|session| session.is(NAME)) {
            session.hush(&mut ledger);
        }
        Ok(())
    })
    .join()
    .expect("silencio")?;
    ensure!(muted()?, "«Solo» no silenció la sesión");
    let engine = Engine::start(config, Mode::Monitor, true, Some(volumes.to_owned()))?;
    std::thread::sleep(Duration::from_millis(600));
    ensure!(!muted()?, "El silencio sobrevivió al cierre inesperado");
    println!("Silencio de «solo» recuperado tras un cierre inesperado");
    drop(engine);
    let _ = std::fs::remove_file(&silenced);
    child.kill()?;
    child.wait()?;
    Ok(())
}

fn muted() -> Result<bool> {
    std::thread::spawn(|| {
        observe(&Config::default())?
            .channels
            .iter()
            .find(|row| &*row.name == NAME)
            .map(|row| row.muted)
            .context("sin sesión")
    })
    .join()
    .expect("lectura")
}

fn spawn(device: &str, seconds: u32, volume: Option<f32>) -> Result<Child> {
    let mut command = Command::new(std::env::current_exe()?);
    command.args(["--tone", device, &seconds.to_string()]);
    if let Some(volume) = volume {
        command.arg(volume.to_string());
    }
    Ok(command.spawn()?)
}

fn row(engine: &Engine) -> Option<(f32, f32)> {
    engine
        .view()
        .channels
        .iter()
        .find(|row| &*row.name == NAME)
        .map(|row| (row.volume, row.peak_db))
}

fn volume() -> Result<f32> {
    std::thread::spawn(|| {
        observe(&Config::default())?
            .channels
            .iter()
            .find(|row| &*row.name == NAME)
            .map(|row| row.volume)
            .context("sin sesión")
    })
    .join()
    .expect("lectura")
}

fn wait(engine: &Engine, seconds: f32, ready: impl Fn((f32, f32)) -> bool) -> Result<(f32, f32)> {
    let until = Instant::now() + Duration::from_secs_f32(seconds);
    loop {
        if let Some(row) = row(engine).filter(|row| ready(*row)) {
            return Ok(row);
        }
        ensure!(
            Instant::now() < until,
            "Tiempo agotado. Última lectura {:?}. Error {:?}",
            row(engine),
            engine.view().error
        );
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn tone(device: &str, seconds: u32, volume: Option<f32>) -> Result<()> {
    let _apartment = Apartment::open()?;
    let audio = Audio::open()?;
    let device = Audio::choose(&audio.list_devices()?, device)?;
    let format = WAVEFORMATEX {
        wFormatTag: WAVE_FORMAT_IEEE_FLOAT as u16,
        nChannels: 2,
        nSamplesPerSec: 48000,
        nAvgBytesPerSec: 48000 * 8,
        nBlockAlign: 8,
        wBitsPerSample: 32,
        cbSize: 0,
    };
    unsafe {
        let client: IAudioClient = device.Activate(CLSCTX_ALL, None)?;
        client.Initialize(
            AUDCLNT_SHAREMODE_SHARED,
            AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY,
            2_000_000,
            0,
            &format,
            None,
        )?;
        let render: IAudioRenderClient = client.GetService()?;
        let slider: ISimpleAudioVolume = client.GetService()?;
        let size = client.GetBufferSize()?;
        client.Start()?;
        let start = Instant::now();
        let mut phase = 0_u32;
        let mut pending = volume;
        while start.elapsed() < Duration::from_secs(seconds.into()) {
            if start.elapsed() > Duration::from_millis(if seconds > 1 { 3000 } else { 0 })
                && let Some(volume) = pending.take()
            {
                slider.SetMasterVolume(volume, std::ptr::null())?;
            }
            let frames = size - client.GetCurrentPadding()?;
            if frames > 0 {
                let data = render.GetBuffer(frames)?;
                let samples =
                    std::slice::from_raw_parts_mut(data.cast::<f32>(), frames as usize * 2);
                for pair in samples.as_chunks_mut::<2>().0 {
                    let value = (phase as f32 * 0.0576).sin() * 0.00178;
                    phase = (phase + 1) % 48000;
                    *pair = [value; 2];
                }
                render.ReleaseBuffer(frames, 0)?;
            }
            std::thread::sleep(Duration::from_millis(30));
        }
    }
    Ok(())
}
