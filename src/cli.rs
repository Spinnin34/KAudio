use std::{
    io::{self, IsTerminal, Write},
    path::PathBuf,
    process::Command,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

use anyhow::{Context, Result, bail, ensure};
use clap::{Args, Parser, Subcommand};

use crate::{
    audio::Audio,
    boost::Bridge,
    config::{Config, Files, Profiles, Response, split_names},
    dsp::{SILENCE_DB, db},
    engine::{Engine, Mode, Snapshot, observe},
    media,
    mix::{MixMode, Role},
    platform::{self, Apartment},
};

#[derive(Parser)]
#[command(version, about)]
struct Cli {
    #[arg(long, global = true)]
    config: Option<PathBuf>,
    #[arg(long, global = true)]
    profile: Option<String>,
    #[command(subcommand)]
    command: Action,
}

#[derive(Subcommand)]
enum Action {
    /// Muestra las aplicaciones de la salida de audio.
    List,
    /// Observa la señal sin modificar el audio.
    Monitor,
    /// Nivela el audio en la consola hasta pulsar Ctrl+C.
    Run(Box<RunOptions>),
    /// Enumera las sesiones multimedia registradas en Windows.
    Media,
    /// Enumera o prueba los dispositivos de amplificación WASAPI.
    Boost(BoostOptions),
    /// Abre KAudio.
    Gui {
        #[arg(long)]
        minimized: bool,
    },
    /// Lista, guarda, activa o elimina perfiles.
    Profiles {
        #[arg(long, conflicts_with_all = ["save", "delete"])]
        activate: Option<String>,
        #[arg(long, conflicts_with = "delete")]
        save: Option<String>,
        #[arg(long)]
        delete: Option<String>,
    },
    /// Configura el inicio con Windows.
    Startup {
        #[arg(long, conflicts_with = "disable")]
        enable: bool,
        #[arg(long)]
        disable: bool,
    },
    /// Muestra o escribe los ajustes en JSON.
    Config {
        #[arg(long)]
        init: bool,
        #[arg(long, requires = "init")]
        force: bool,
    },
}

#[derive(Args)]
struct RunOptions {
    #[arg(long)]
    dry_run: bool,
    /// Selecciona un modo de mezcla para esta ejecución.
    #[arg(long, value_enum)]
    mode: Option<MixMode>,
    /// Aplicaciones que deben sonar primero, separadas por comas.
    #[arg(long)]
    foreground: Option<String>,
    /// Aplicaciones de fondo, separadas por comas.
    #[arg(long)]
    background: Option<String>,
    #[arg(long, allow_negative_numbers = true)]
    target: Option<f32>,
    #[arg(long, allow_negative_numbers = true)]
    min_gain: Option<f32>,
    #[arg(long)]
    slew: Option<f32>,
    #[arg(long)]
    exclude: Option<String>,
    #[arg(long)]
    only: Option<String>,
    #[arg(long)]
    autopause: bool,
    #[arg(long, value_enum)]
    autopause_action: Option<Response>,
    #[arg(long)]
    trigger: Option<String>,
    #[arg(long)]
    music: Option<String>,
    #[arg(long)]
    voice: Option<String>,
    #[arg(long, value_enum)]
    voice_action: Option<Response>,
    #[arg(long)]
    boost: bool,
    #[command(flatten)]
    devices: DeviceOptions,
}

#[derive(Args)]
struct BoostOptions {
    #[arg(long)]
    open_mixer: bool,
    #[arg(long)]
    check: bool,
    #[arg(long, default_value_t = 1.0)]
    seconds: f32,
    #[command(flatten)]
    devices: DeviceOptions,
}

#[derive(Args)]
struct DeviceOptions {
    #[arg(long)]
    boost_source: Option<String>,
    #[arg(long)]
    boost_output: Option<String>,
    #[arg(long = "boost-output-2")]
    boost_output2: Option<String>,
    #[arg(long)]
    boost_gain: Option<f32>,
}

impl DeviceOptions {
    fn apply(self, config: &mut Config) {
        if let Some(value) = self.boost_source {
            config.boost_source_device = value;
        }
        if let Some(value) = self.boost_output {
            config.boost_output_device = value;
        }
        if let Some(value) = self.boost_output2 {
            config.boost_output_device2 = value;
        }
        if let Some(value) = self.boost_gain {
            config.boost_gain_db = value;
        }
    }
}

impl RunOptions {
    fn apply(self, config: &mut Config) {
        if let Some(mode) = self.mode {
            mode.apply(config);
        }
        for (value, role) in [
            (self.background, Role::Background),
            (self.foreground, Role::Foreground),
        ] {
            if let Some(value) = value {
                for name in split_names(&value) {
                    config.set_role(&name, role);
                }
            }
        }
        if let Some(value) = self.target {
            config.target_db = value;
        }
        if let Some(value) = self.min_gain {
            config.min_gain_db = value;
        }
        if let Some(value) = self.slew {
            config.slew_db_per_s = value;
        }
        if let Some(value) = self.exclude {
            config.exclude = split_names(&value);
        }
        if let Some(value) = self.only {
            config.include_only = split_names(&value);
        }
        if let Some(value) = self.autopause_action {
            config.autopause_action = value;
        }
        if let Some(value) = self.trigger {
            config.autopause_trigger = split_names(&value);
        }
        if let Some(value) = self.music {
            config.autopause_music = split_names(&value);
        }
        if let Some(value) = self.voice {
            config.autopause_voice_apps = split_names(&value);
            config.autopause_voice_disabled.clear();
        }
        if let Some(value) = self.voice_action {
            config.autopause_voice_action = value;
        }
        config.autopause_enabled |= self.autopause;
        config.boost_enabled |= self.boost;
        self.devices.apply(config);
    }
}

pub fn run() -> Result<()> {
    let args = Cli::parse();
    let files = Files::new(args.config.clone());
    match args.command {
        Action::Gui { minimized } => {
            let mut cmd = Command::new(platform::gui_executable()?);
            if minimized {
                cmd.arg("--minimized");
            }
            if let Some(path) = args.config {
                cmd.arg("--config").arg(path);
            }
            if let Some(name) = args.profile {
                cmd.arg("--profile").arg(name);
            }
            cmd.spawn().context("No se pudo abrir KAudio")?;
            return Ok(());
        }
        Action::Startup { enable, disable } => {
            if enable || disable {
                platform::set_startup(enable)?;
            }
            if let Some(command) = platform::startup()? {
                println!("{}", command.to_string_lossy());
                if platform::startup_stale(&command).unwrap_or(true) {
                    println!("Ruta desactualizada. Usa startup --enable para corregirla.");
                }
            } else {
                println!("Inicio con Windows desactivado.");
            }
            return Ok(());
        }
        Action::Media => {
            for (id, status) in media::list()? {
                println!("{status:<12} {id}");
            }
            return Ok(());
        }
        Action::Config { init: true, force } => {
            ensure!(
                !files.config.exists() || force,
                "{} ya existe. Usa --force para reemplazarlo.",
                files.config.display()
            );
            files.save_config(&Config::default())?;
            println!("{}", files.config.display());
            return Ok(());
        }
        _ => {}
    }
    let current = files.load_config()?;
    let (mut profiles, note) = files.load_profiles();
    if let Some(note) = note {
        eprintln!("{note}");
    }
    let mut config = match args.profile {
        Some(name) => profiles.get(&name)?.clone(),
        None => current.clone(),
    };
    match args.command {
        Action::List => print_snapshot(&observe(&config)?, false)?,
        Action::Monitor => {
            let mut monitor = config;
            monitor.keep_output_on_pause = false;
            continuous(monitor, Mode::Monitor, None)?;
        }
        Action::Run(options) => {
            let mode = if options.dry_run {
                Mode::Simulate
            } else {
                Mode::Active
            };
            options.apply(&mut config);
            config.validate()?;
            continuous(
                config,
                mode,
                (mode == Mode::Active).then(|| files.volumes()),
            )?;
        }
        Action::Boost(options) => boost(config, options)?,
        Action::Config { .. } => println!("{}", serde_json::to_string_pretty(&config)?),
        Action::Profiles {
            activate,
            save,
            delete,
        } => {
            if let Some(name) = activate {
                let _ = files.activate_profile(&current, &profiles, &name)?;
                files.forget_previous();
                println!("Perfil «{name}» activado.");
            } else if let Some(name) = save {
                let name = Profiles::valid_name(&name)?;
                profiles.entries.insert(name.to_owned(), config);
                files.save_profiles(&profiles)?;
                println!("Perfil «{name}» guardado.");
            } else if let Some(name) = delete {
                ensure!(profiles.remove(&name), "No existe el perfil «{name}».");
                files.save_profiles(&profiles)?;
                println!("Perfil «{name}» eliminado.");
            } else {
                for (name, saved) in &profiles.entries {
                    let mark = if saved.same_mix(&config) { '*' } else { ' ' };
                    println!("{mark} {name}");
                }
            }
        }
        _ => unreachable!("acciones de plataforma"),
    }
    Ok(())
}

fn stop_flag() -> Result<Arc<AtomicBool>> {
    let stopped = Arc::new(AtomicBool::new(false));
    let signal = stopped.clone();
    ctrlc::set_handler(move || signal.store(true, Ordering::Relaxed))?;
    Ok(stopped)
}

fn continuous(config: Config, mode: Mode, volumes: Option<PathBuf>) -> Result<()> {
    let _instance = if mode == Mode::Active {
        Some(platform::instance()?.context(
            "KAudio ya se está ejecutando. Cierra la instancia activa para iniciar otra.",
        )?)
    } else {
        None
    };
    let stopped = stop_flag()?;
    let engine = Engine::start(config, mode, true, volumes)?;
    let terminal = io::stdout().is_terminal();
    while !stopped.load(Ordering::Relaxed) {
        let snapshot = engine.snapshot();
        if !terminal || snapshot.revision != 0 {
            print_snapshot(&snapshot, terminal)?;
        }
        if snapshot.revision == 0
            && let Some(error) = snapshot.error
        {
            bail!("{error}");
        }
        thread::sleep(Duration::from_millis(if terminal { 200 } else { 1000 }));
    }
    drop(engine);
    Ok(())
}

fn print_snapshot(snapshot: &Snapshot, clear: bool) -> Result<()> {
    let mut stdout = io::stdout().lock();
    if clear {
        write!(stdout, "\x1b[2J\x1b[H")?;
    }
    if let Some(error) = &snapshot.error {
        writeln!(stdout, "{error}")?;
    }
    writeln!(stdout, "{}", snapshot.output)?;
    writeln!(
        stdout,
        "{:<28} {:>8} {:>8} {:>9}  ESTADO",
        "APLICACIÓN", "dBFS", "dB", "VOLUMEN"
    )?;
    for row in &snapshot.channels {
        let state = if row.muted {
            "silenciada"
        } else if row.peak_limited {
            "picos reducidos"
        } else if row.ducked {
            "atenuada"
        } else if row.crowded {
            "mezcla compartida"
        } else if !row.included {
            "excluida"
        } else if row.settling {
            "midiendo"
        } else {
            ""
        };
        let peak = if row.peak_db <= SILENCE_DB {
            "—".into()
        } else {
            format!("{:.1}", row.peak_db)
        };
        writeln!(
            stdout,
            "{:<28} {:>8} {:>8.1} {:>8.0}%  {state}",
            row.title,
            peak,
            row.gain_db,
            row.volume * 100.0
        )?;
    }
    if !snapshot.priority.is_empty() {
        writeln!(stdout, "{}", snapshot.priority)?;
    }
    if let Some(error) = &snapshot.boost.error {
        writeln!(stdout, "WASAPI · {error}")?;
    }
    if snapshot.boost.running {
        writeln!(
            stdout,
            "WASAPI · {:.1} dB · {} cuadros",
            db(snapshot.boost.gain),
            snapshot.boost.frames
        )?;
    }
    stdout.flush()?;
    Ok(())
}

fn boost(mut config: Config, options: BoostOptions) -> Result<()> {
    if options.open_mixer {
        platform::open_mixer()?;
    }
    if !options.check {
        let _apartment = Apartment::open()?;
        let audio = Audio::open()?;
        let default = audio
            .default_device()
            .and_then(|device| Audio::device_id(&device))
            .ok();
        for device in audio.list_devices()? {
            let mark = if default.as_ref() == Some(&device.id) {
                '*'
            } else {
                ' '
            };
            println!("{mark} {}\n  {}", device.name, device.id);
        }
        return Ok(());
    }
    let _instance = platform::instance()?
        .context("Cierra KAudio antes de probar el puente desde la consola.")?;
    ensure!(
        (0.1..=3600.0).contains(&options.seconds),
        "La duración debe estar entre 0.1 y 3600 segundos."
    );
    options.devices.apply(&mut config);
    config.boost_enabled = true;
    config.validate()?;
    let stopped = stop_flag()?;
    let bridge = Bridge::start(&config)?;
    let start = Instant::now();
    while start.elapsed().as_secs_f32() < options.seconds && !stopped.load(Ordering::Relaxed) {
        if let Some(error) = bridge.status().error {
            bail!("{error}");
        }
        thread::sleep(Duration::from_millis(50));
    }
    let status = bridge.status();
    drop(bridge);
    if let Some(error) = status.error {
        bail!("{error}");
    }
    ensure!(status.running, "El puente de audio no llegó a iniciarse.");
    println!(
        "{} cuadros · pico {:.1} dBFS · ganancia {:.1} dB",
        status.frames,
        db(status.peak_max),
        db(status.gain)
    );
    Ok(())
}
