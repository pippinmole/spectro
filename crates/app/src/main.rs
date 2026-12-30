//! The `gammatray` binary: tray by default, settings window with `--settings`.
//!
//! The tray does not exist yet, so the window drives a mock display: it edits
//! the real config file but never changes the colours of the screen.

use std::{env, path::PathBuf, process::ExitCode};

use gammatray_core::Config;
use ui::{
    mock::{MockPlatform, MockTray},
    model::Model,
};

fn main() -> ExitCode {
    match env::args().nth(1).as_deref() {
        Some("--settings") => settings(),
        None => {
            println!("gammatray {}", env!("CARGO_PKG_VERSION"));
            println!("The tray is not built yet. Run with --settings to open the window.");
            ExitCode::SUCCESS
        }
        Some(other) => {
            eprintln!("Unknown option {other}. The only option is --settings.");
            ExitCode::FAILURE
        }
    }
}

fn settings() -> ExitCode {
    let Some(path) = config_path() else {
        eprintln!("Could not find a folder to keep the config in.");
        return ExitCode::FAILURE;
    };
    // A file that cannot be read is left alone, so nothing in it is lost.
    let config = match Config::load(&path) {
        Ok(config) => config,
        Err(error) => {
            eprintln!("{}: {error}", path.display());
            return ExitCode::FAILURE;
        }
    };
    println!("Mock display: your screen's colours will not change.");
    println!("Config: {}", path.display());
    let tray = Box::new(MockTray::new(config.clone()));
    let platform = Box::new(MockPlatform { apps: vec![], starts_with_windows: false });
    ui::run(Model::new(config, Some(path), tray, platform));
    ExitCode::SUCCESS
}

fn config_path() -> Option<PathBuf> {
    let folder = if cfg!(windows) {
        PathBuf::from(env::var_os("APPDATA")?)
    } else {
        env::home_dir()?.join("Library/Application Support")
    };
    Some(folder.join("gammatray").join("config.toml"))
}
