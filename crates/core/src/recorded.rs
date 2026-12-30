//! Keeps the original colours in a file, so that they can be put back even if
//! the app is killed.

use std::{cell::RefCell, collections::BTreeMap, fs, io, path::PathBuf};

use serde::{Deserialize, Serialize};

use crate::{Adjustment, Applied, BackendError, Display, DisplayBackend, DisplayId, DisplayState};

#[derive(Default, Serialize, Deserialize)]
struct File {
    displays: Vec<Entry>,
}

#[derive(Serialize, Deserialize)]
struct Entry {
    id: DisplayId,
    state: DisplayState,
}

/// Records each display's state when [`DisplayBackend::snapshot`] is called, and
/// forgets it once restored. Take a snapshot before the first change.
pub struct Recorded<B> {
    backend: B,
    path: PathBuf,
    originals: RefCell<BTreeMap<DisplayId, DisplayState>>,
}

impl<B: DisplayBackend> Recorded<B> {
    /// Puts back whatever an earlier run left changed. Displays that cannot be
    /// restored now stay in the file.
    pub fn new(backend: B, path: PathBuf) -> Self {
        let file: File = match fs::read_to_string(&path).map(|text| toml::from_str(&text)) {
            Ok(Ok(file)) => file,
            Ok(Err(_)) => {
                // Unreadable, so no use for restoring. Keep it for a bug report.
                let _ = fs::rename(&path, path.with_added_extension("bad"));
                File::default()
            }
            Err(_) => File::default(),
        };
        let originals: BTreeMap<_, _> =
            file.displays.into_iter().map(|entry| (entry.id, entry.state)).collect();
        let mut this = Self { backend, path, originals: RefCell::new(originals.clone()) };
        for (id, state) in &originals {
            let _ = this.restore(*id, state);
        }
        this
    }

    fn save(&self) -> Result<(), BackendError> {
        let originals = self.originals.borrow();
        let write = || {
            if originals.is_empty() {
                return match fs::remove_file(&self.path) {
                    Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
                    _ => Ok(()),
                };
            }
            let entry = |(id, state): (&_, &DisplayState)| Entry { id: *id, state: state.clone() };
            let file = File { displays: originals.iter().map(entry).collect() };
            let text = toml::to_string(&file).map_err(io::Error::other)?;
            if let Some(folder) = self.path.parent() {
                fs::create_dir_all(folder)?;
            }
            let temporary = self.path.with_added_extension("tmp");
            fs::write(&temporary, text)?;
            fs::rename(&temporary, &self.path)
        };
        write().map_err(|e| BackendError::Windows {
            action: "save the original colours".into(),
            code: e.raw_os_error().unwrap_or(0) as u32,
        })
    }
}

impl<B: DisplayBackend> DisplayBackend for Recorded<B> {
    fn displays(&self) -> Result<Vec<Display>, BackendError> {
        self.backend.displays()
    }

    /// Fails if the state cannot be recorded, so that nothing is changed.
    fn snapshot(&self, id: DisplayId) -> Result<DisplayState, BackendError> {
        if let Some(original) = self.originals.borrow().get(&id) {
            return Ok(original.clone());
        }
        let state = self.backend.snapshot(id)?;
        self.originals.borrow_mut().insert(id, state.clone());
        self.save().inspect_err(|_| {
            self.originals.borrow_mut().remove(&id);
        })?;
        Ok(state)
    }

    fn apply(&mut self, id: DisplayId, adjustment: &Adjustment) -> Result<Applied, BackendError> {
        self.backend.apply(id, adjustment)
    }

    fn restore(&mut self, id: DisplayId, state: &DisplayState) -> Result<(), BackendError> {
        self.backend.restore(id, state)?;
        self.originals.borrow_mut().remove(&id);
        // The colours are back. A stale file only repeats that at the next launch.
        let _ = self.save();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use super::*;
    use crate::{Choice, Config, Engine, MockBackend, Origin};

    const ID: DisplayId = MockBackend::PRIMARY;

    fn changed(path: &std::path::Path) -> (Engine<Recorded<MockBackend>>, DisplayState) {
        let mut engine =
            Engine::new(Recorded::new(MockBackend::new(), path.into()), Config::default());
        let before = engine.backend().backend.snapshot(ID).unwrap();
        engine.apply(Choice::Default, Origin::Window, Instant::now()).unwrap();
        assert_ne!(engine.backend().backend.snapshot(ID).unwrap(), before);
        (engine, before)
    }

    #[test]
    fn a_killed_run_is_undone_by_the_next() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("deep").join("originals.toml");
        let (mut engine, before) = changed(&path);
        assert!(path.exists());
        // The screen stays as the killed run left it.
        let screen = std::mem::take(&mut engine.backend().backend);
        let next = Recorded::new(screen, path.clone());
        assert_eq!(next.backend.snapshot(ID).unwrap(), before);
        assert!(!path.exists());
    }

    #[test]
    fn a_clean_restore_leaves_no_file() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("originals.toml");
        let (mut engine, before) = changed(&path);
        engine.restore().unwrap();
        assert_eq!(engine.backend().backend.snapshot(ID).unwrap(), before);
        assert!(!path.exists());
    }

    #[test]
    fn a_failed_restore_keeps_the_true_original() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("originals.toml");
        let (mut engine, before) = changed(&path);
        let mut screen = std::mem::take(&mut engine.backend().backend);
        screen.reject_changes(true);
        let next = Recorded::new(screen, path.clone());
        assert!(path.exists());
        assert_eq!(next.snapshot(ID).unwrap(), before);
    }

    #[test]
    fn nothing_changes_if_the_original_cannot_be_saved() {
        let folder = tempfile::tempdir().unwrap();
        let blocked = folder.path().join("file");
        fs::write(&blocked, "").unwrap();
        let backend = Recorded::new(MockBackend::new(), blocked.join("originals.toml"));
        let mut engine = Engine::new(backend, Config::default());
        let before = engine.backend().backend.snapshot(ID).unwrap();
        engine.apply(Choice::Default, Origin::Window, Instant::now()).unwrap();
        assert!(engine.status().problem.is_some());
        assert_eq!(engine.backend().backend.snapshot(ID).unwrap(), before);
    }
}
