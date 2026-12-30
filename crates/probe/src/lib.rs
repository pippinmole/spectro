//! The parts of `probe` that work without Windows, so they can be tested.

use std::{fs, io, path::PathBuf};

use gammatray_core::{
    Adjustment, BackendError, DisplayBackend, DisplayId, DisplayState, Gamma, NvidiaColor, Percent,
};
use serde::{Deserialize, Serialize};

pub const USAGE: &str = "\
Tests NVIDIA display settings on real hardware.

  probe list                    Displays connected to an NVIDIA card
  probe status                  Driver version, functions and saved values
  probe set <b> <c> <gamma>     Brightness and contrast 0-100, gamma 0.30-2.80
  probe vibrance <n>            Digital vibrance 0-100, where 50 is the default
  probe restore                 Put back everything probe has changed

`set` and `vibrance` save the original values first, then put them back after
15 seconds.
  --keep            Leave the change on. Undo it with `probe restore`
  --display <id>    Change this display from `probe list`, not the primary one";

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Command {
    Help,
    List,
    Status,
    Change { change: Change, display: Option<DisplayId>, keep: bool },
    Restore,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Change {
    Color { brightness: Percent, contrast: Percent, gamma: Gamma },
    Vibrance(Percent),
}

impl Change {
    fn to(self, state: &DisplayState) -> Result<DisplayState, Error> {
        let mut state = state.clone();
        match self {
            Self::Color { brightness, contrast, gamma } => {
                let sliders = Adjustment { brightness, contrast, gamma, ..Adjustment::DEFAULT };
                state.color = NvidiaColor::from(&sliders);
            }
            Self::Vibrance(position) => {
                state.vibrance = Some(state.vibrance.ok_or(Error::NoVibrance)?.at(position));
            }
        }
        Ok(state)
    }
}

pub fn parse(args: impl IntoIterator<Item = String>) -> Result<Command, String> {
    let mut words = Vec::new();
    let (mut keep, mut display) = (false, None);
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--keep" => keep = true,
            "--display" => {
                let id = args.next().ok_or("--display needs an ID from `probe list`")?;
                display = Some(id.parse().map_err(|_| format!("{id:?} is not a display ID"))?);
            }
            "--help" | "-h" => return Ok(Command::Help),
            option if option.starts_with("--") => return Err(format!("unknown option {option}")),
            _ => words.push(arg),
        }
    }
    let percent = |name: &str, text: &str| {
        let value = text.parse::<u8>().ok().and_then(|value| Percent::new(value).ok());
        value.ok_or_else(|| format!("{name} must be a whole number from 0 to 100, not {text}"))
    };
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    let change = match words[..] {
        ["set", brightness, contrast, gamma] => Change::Color {
            brightness: percent("brightness", brightness)?,
            contrast: percent("contrast", contrast)?,
            gamma: gamma
                .parse()
                .ok()
                .and_then(|value| Gamma::new(value).ok())
                .ok_or_else(|| format!("gamma must be from 0.30 to 2.80, not {gamma}"))?,
        },
        ["vibrance", position] => Change::Vibrance(percent("vibrance", position)?),
        _ if keep || display.is_some() => {
            return Err("--keep and --display only work with `set` and `vibrance`".into());
        }
        [] | ["help"] => return Ok(Command::Help),
        ["list"] => return Ok(Command::List),
        ["status"] => return Ok(Command::Status),
        ["restore"] => return Ok(Command::Restore),
        _ => return Err(format!("cannot understand {:?}", words.join(" "))),
    };
    Ok(Command::Change { change, display, keep })
}

#[derive(Debug)]
pub enum Error {
    Backend(BackendError),
    /// The saved originals could not be read or written.
    Saved {
        path: PathBuf,
        problem: String,
    },
    NoVibrance,
}

impl std::error::Error for Error {}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Backend(error) => error.fmt(f),
            Self::Saved { path, problem } => write!(f, "{}: {problem}", path.display()),
            Self::NoVibrance => f.write_str("this driver does not offer digital vibrance"),
        }
    }
}

impl From<BackendError> for Error {
    fn from(error: BackendError) -> Self {
        Self::Backend(error)
    }
}

#[derive(Default, Serialize, Deserialize)]
struct Saved {
    displays: Vec<SavedDisplay>,
}

#[derive(Serialize, Deserialize)]
struct SavedDisplay {
    id: u32,
    state: DisplayState,
}

/// Changes displays, keeping the originals in a file so that a later run can
/// restore them even if this one is killed.
pub struct Session<B> {
    backend: B,
    path: PathBuf,
}

impl<B: DisplayBackend> Session<B> {
    pub fn new(backend: B, path: PathBuf) -> Self {
        Self { backend, path }
    }

    pub fn backend(&self) -> &B {
        &self.backend
    }

    pub fn primary(&self) -> Result<DisplayId, Error> {
        let displays = self.backend.displays()?;
        let primary = displays.iter().find(|display| display.primary).or(displays.first());
        Ok(primary.ok_or(BackendError::NoDisplay)?.id)
    }

    /// Saves the original, unless an earlier change already did, then changes it.
    pub fn change(&mut self, id: DisplayId, change: Change) -> Result<(), Error> {
        let current = self.backend.snapshot(id)?;
        let wanted = change.to(&current)?;
        let mut saved = self.load()?;
        if !saved.displays.iter().any(|display| display.id == id.0) {
            saved.displays.push(SavedDisplay { id: id.0, state: current });
            let text = toml::to_string(&saved).map_err(|e| self.problem(e))?;
            let folder = self.path.parent().map_or(Ok(()), fs::create_dir_all);
            folder.and_then(|()| fs::write(&self.path, text)).map_err(|e| self.problem(e))?;
        }
        // `restore` writes exact values, so the part not being tested keeps its own.
        Ok(self.backend.restore(id, &wanted)?)
    }

    /// Puts every changed display back. The file is kept if any of them fails.
    pub fn restore(&mut self) -> Result<Vec<DisplayId>, Error> {
        let saved = self.load()?;
        if saved.displays.is_empty() {
            return Ok(Vec::new());
        }
        let mut result = Ok(());
        for display in &saved.displays {
            let restored = self.backend.restore(DisplayId(display.id), &display.state);
            result = result.and(restored);
        }
        result?;
        fs::remove_file(&self.path).map_err(|e| self.problem(e))?;
        Ok(saved.displays.iter().map(|display| DisplayId(display.id)).collect())
    }

    fn load(&self) -> Result<Saved, Error> {
        match fs::read_to_string(&self.path) {
            Ok(text) => toml::from_str(&text).map_err(|e| self.problem(e)),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Saved::default()),
            Err(e) => Err(self.problem(e)),
        }
    }

    fn problem(&self, problem: impl ToString) -> Error {
        Error::Saved { path: self.path.clone(), problem: problem.to_string() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gammatray_core::MockBackend;

    const PRIMARY: DisplayId = MockBackend::PRIMARY;
    const SECOND: DisplayId = MockBackend::SECOND;

    fn args(line: &str) -> Result<Command, String> {
        parse(line.split_whitespace().map(String::from))
    }

    fn labs() -> Change {
        Change::Color {
            brightness: Percent::new(55).unwrap(),
            contrast: Percent::new(70).unwrap(),
            gamma: Gamma::new(2.0).unwrap(),
        }
    }

    fn vibrance(position: u8) -> Change {
        Change::Vibrance(Percent::new(position).unwrap())
    }

    fn session(folder: &tempfile::TempDir) -> Session<MockBackend> {
        Session::new(MockBackend::new(), folder.path().join("gammatray").join("saved.toml"))
    }

    #[test]
    fn reads_every_command() {
        assert_eq!(args(""), Ok(Command::Help));
        assert_eq!(args("--help"), Ok(Command::Help));
        assert_eq!(args("list"), Ok(Command::List));
        assert_eq!(args("status"), Ok(Command::Status));
        assert_eq!(args("restore"), Ok(Command::Restore));
        let labs = Command::Change { change: labs(), display: None, keep: false };
        assert_eq!(args("set 55 70 2.0"), Ok(labs));
        let kept = Command::Change { change: vibrance(80), display: Some(SECOND), keep: true };
        assert_eq!(args("vibrance 80 --keep --display 0x80061086"), Ok(kept));
        assert_eq!(args("vibrance --display 0x80061086 --keep 80"), Ok(kept));
    }

    #[test]
    fn refuses_anything_it_does_not_understand() {
        for bad in [
            "sett",
            "set",
            "set 55 70",
            "set 55 70 2.0 1",
            "set 101 50 1",
            "set 50 50 0.1",
            "set a b c",
            "vibrance",
            "vibrance 101",
            "list --keep",
            "restore 5",
            "set 55 70 2.0 --kep",
            "set 55 70 2.0 --display",
            "vibrance 80 --display one",
        ] {
            assert!(args(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_colour_change_leaves_vibrance_alone() {
        let folder = tempfile::tempdir().unwrap();
        let mut session = session(&folder);
        session.change(PRIMARY, vibrance(80)).unwrap();
        session.change(PRIMARY, labs()).unwrap();
        let state = session.backend().snapshot(PRIMARY).unwrap();
        assert_eq!(state.vibrance.unwrap().level, 80);
        assert_eq!(state.color.values[8], Some(200));
    }

    #[test]
    fn restoring_after_several_changes_gives_the_first_original() {
        let folder = tempfile::tempdir().unwrap();
        let mut session = session(&folder);
        let first = session.backend().snapshot(PRIMARY).unwrap();
        let second = session.backend().snapshot(SECOND).unwrap();
        session.change(PRIMARY, labs()).unwrap();
        session.change(PRIMARY, vibrance(80)).unwrap();
        session.change(SECOND, labs()).unwrap();
        assert_eq!(session.restore().unwrap(), [PRIMARY, SECOND]);
        assert_eq!(session.backend().snapshot(PRIMARY).unwrap(), first);
        assert_eq!(session.backend().snapshot(SECOND).unwrap(), second);
        assert_eq!(session.restore().unwrap(), [], "nothing is left to restore");
    }

    #[test]
    fn a_later_run_can_restore() {
        let folder = tempfile::tempdir().unwrap();
        let mut first = session(&folder);
        // A display with values already stored, as if set in NVIDIA's own app.
        let _ = first.backend.apply(PRIMARY, &Adjustment::DEFAULT).unwrap();
        let original = first.backend().snapshot(PRIMARY).unwrap();
        first.change(PRIMARY, labs()).unwrap();
        let mut second = Session::new(first.backend, first.path);
        assert_eq!(second.restore().unwrap(), [PRIMARY]);
        assert_eq!(second.backend().snapshot(PRIMARY).unwrap(), original);
    }

    #[test]
    fn a_failed_restore_can_be_tried_again() {
        let folder = tempfile::tempdir().unwrap();
        let mut session = session(&folder);
        session.change(PRIMARY, labs()).unwrap();
        session.backend.reject_changes(true);
        assert!(session.restore().is_err());
        session.backend.reject_changes(false);
        assert_eq!(session.restore().unwrap(), [PRIMARY]);
    }

    #[test]
    fn nothing_changes_if_the_original_cannot_be_saved() {
        let folder = tempfile::tempdir().unwrap();
        let mut session = session(&folder);
        let before = session.backend().snapshot(PRIMARY).unwrap();
        fs::create_dir_all(&session.path).unwrap(); // a folder where the file belongs
        assert!(session.change(PRIMARY, labs()).is_err());
        assert_eq!(session.backend().snapshot(PRIMARY).unwrap(), before);
    }
}
