//! Command-line tool to test the NVIDIA backend on real hardware.

use std::process::ExitCode;

fn main() -> ExitCode {
    let command = match probe::parse(std::env::args().skip(1)) {
        Ok(command) => command,
        Err(problem) => {
            eprintln!("{problem}\n\n{}", probe::USAGE);
            return ExitCode::from(2);
        }
    };
    if command == probe::Command::Help {
        println!("probe {}\n\n{}", env!("CARGO_PKG_VERSION"), probe::USAGE);
        return ExitCode::SUCCESS;
    }
    match run(command) {
        Ok(()) => ExitCode::SUCCESS,
        Err(problem) => {
            eprintln!("Failed: {problem}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(not(windows))]
fn run(_: probe::Command) -> Result<(), Box<dyn std::error::Error>> {
    Err("probe only works on Windows".into())
}

#[cfg(windows)]
fn run(command: probe::Command) -> Result<(), Box<dyn std::error::Error>> {
    use std::{path::PathBuf, thread, time::Duration};

    use gammatray_core::DisplayBackend;
    use probe::{Command, Session};

    let folder = std::env::var_os("LOCALAPPDATA").ok_or("LOCALAPPDATA is not set")?;
    let path = PathBuf::from(folder).join("gammatray").join("probe-saved.toml");
    let mut session = Session::new(platform_win::NvidiaBackend::new()?, path);

    match command {
        Command::Help => {}
        Command::List => {
            for display in session.backend().displays()? {
                let primary = if display.primary { "  (primary)" } else { "" };
                println!("{}  {}{primary}", display.id, display.name);
            }
        }
        Command::Status => {
            let report = session.backend().report();
            println!("Driver {}\n", report.driver);
            for (name, id, found) in report.functions {
                println!("{}  {id:#010x}  {name}", if found { "found  " } else { "MISSING" });
            }
            for display in session.backend().displays()? {
                println!("\n{}  {}", display.id, display.name);
                match session.backend().snapshot(display.id) {
                    Ok(state) => print_state(&state),
                    Err(error) => println!("  {error}"),
                }
            }
        }
        Command::Change { change, display, keep } => {
            let id = display.map_or_else(|| session.primary(), Ok)?;
            if let Err(error) = session.change(id, change) {
                // The driver can fail with part of the change already on screen.
                if matches!(error, probe::Error::Backend(_)) {
                    session.restore().map_err(|e| {
                        format!("{error}\nThe original values could not be put back either: {e}")
                    })?;
                }
                return Err(error.into());
            }
            println!("The driver accepted the change on {id}. Check the screen by eye.");
            if keep {
                println!("Run `probe restore` to undo it.");
                return Ok(());
            }
            println!("Undoing it in 15 seconds. If you stop probe first, run `probe restore`.");
            thread::sleep(Duration::from_secs(15));
            session.restore()?;
            println!("Restored.");
        }
        Command::Restore => match session.restore()?.as_slice() {
            [] => println!("Nothing to restore."),
            ids => ids.iter().for_each(|id| println!("Restored {id}.")),
        },
    }
    Ok(())
}

#[cfg(windows)]
fn print_state(state: &gammatray_core::DisplayState) {
    let show = |value: Option<u32>| value.map_or("not set".into(), |v| v.to_string());
    for (name, rgb) in ["Brightness", "Contrast", "Gamma"].iter().zip(state.color.values.chunks(3))
    {
        let rgb: Vec<String> = rgb.iter().map(|value| show(*value)).collect();
        println!("  {name:<14}{}", rgb.join(" / "));
    }
    println!("  {:<14}{}", "NvCplGammaSet", show(state.color.gamma_set));
    match state.vibrance {
        Some(v) => {
            println!(
                "  Vibrance      {} (from {} to {}, default {})",
                v.level, v.min, v.max, v.default
            )
        }
        None => println!("  Vibrance      not available"),
    }
}
