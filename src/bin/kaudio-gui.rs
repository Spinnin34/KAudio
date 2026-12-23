#![windows_subsystem = "windows"]

use clap::Parser;

#[derive(Parser)]
struct Args {
    #[arg(long)]
    minimized: bool,
    #[arg(long)]
    config: Option<std::path::PathBuf>,
    #[arg(long)]
    profile: Option<String>,
}

fn main() {
    let args = Args::parse();
    if let Err(error) = kaudio::app::run(args.minimized, args.config, args.profile) {
        kaudio::platform::show_error(&format!("{error:#}"));
    }
}
