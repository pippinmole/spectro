//! The `spectro` binary. The tray process owns the display, and the settings
//! window is the same exe run with `--settings`.
//!
//! On anything but Windows there is only the window, with a mock display.

// Without this, Windows opens a console beside the window. Debug builds keep it
// for their output.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(windows)]
mod client;
#[cfg(windows)]
mod tray;
#[cfg(any(windows, test))]
mod worker;

use std::{env, path::PathBuf, process::ExitCode};

use spectro_core::Config;
use ui::model::Model;

fn main() -> ExitCode {
    let option = env::args().nth(1);
    let Some(path) = config_path() else {
        return fail("Could not find a folder to keep the config in.");
    };
    match option.as_deref() {
        Some("--settings") => settings(path),
        #[cfg(windows)]
        Some("--tray") => tray::run(path, false).unwrap_or(ExitCode::SUCCESS),
        #[cfg(windows)]
        Some("--reset") => tray::reset(),
        #[cfg(windows)]
        None => tray::run(path.clone(), true).unwrap_or_else(|| {
            // Already in the tray, so opening it again asks for the window.
            if platform_win::show_settings() { ExitCode::SUCCESS } else { settings(path) }
        }),
        #[cfg(not(windows))]
        None => settings(path),
        Some(other) => fail(&format!(
            "Unknown option {other}. The options are --settings, --tray and --reset."
        )),
    }
}

/// Reports an error, in a box on Windows because release builds have no console.
fn fail(message: &str) -> ExitCode {
    eprintln!("{message}");
    #[cfg(windows)]
    platform_win::show_error(message);
    ExitCode::FAILURE
}

fn settings(path: PathBuf) -> ExitCode {
    // A file that cannot be read is left alone, so nothing in it is lost.
    let config = match Config::load(&path) {
        Ok(config) => config,
        Err(error) => return fail(&format!("{}: {error}", path.display())),
    };
    #[cfg(windows)]
    let (tray, platform) = (Box::new(client::Client::new()), Box::new(client::Windows));
    #[cfg(not(windows))]
    let (tray, platform) = {
        println!("Mock display: your screen's colours will not change.");
        let platform = ui::mock::MockPlatform { apps: vec![], starts_with_windows: false };
        (Box::new(ui::mock::MockTray::new(config.clone())), Box::new(platform))
    };
    ui::run(Model::new(config, Some(path), tray, platform));
    ExitCode::SUCCESS
}

fn config_path() -> Option<PathBuf> {
    let folder = if cfg!(windows) {
        PathBuf::from(env::var_os("APPDATA")?)
    } else {
        env::home_dir()?.join("Library/Application Support")
    };
    Some(folder.join("spectro").join("config.toml"))
}
