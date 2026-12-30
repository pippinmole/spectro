//! A backend without hardware, for tests and for running the UI on a Mac.

use crate::{
    Adjustment, Applied, BackendError, Display, DisplayBackend, DisplayId, DisplayState,
    NvidiaColor, Vibrance,
};

pub struct MockBackend {
    displays: Vec<(Display, DisplayState)>,
    rejecting: bool,
    unplugged: bool,
}

impl MockBackend {
    pub const PRIMARY: DisplayId = DisplayId(0x8006_1082);
    pub const SECOND: DisplayId = DisplayId(0x8006_1086);

    /// Two displays that NVIDIA has never stored colours for.
    pub fn new() -> Self {
        let state = DisplayState {
            color: NvidiaColor::default(),
            vibrance: Some(Vibrance { level: 50, min: 0, max: 100, default: 50 }),
        };
        let display = |id, name: &str, primary| Display { id, name: name.into(), primary };
        Self {
            displays: vec![
                (display(Self::PRIMARY, "Monitor 1", true), state.clone()),
                (display(Self::SECOND, "Monitor 2", false), state),
            ],
            rejecting: false,
            unplugged: false,
        }
    }

    /// Makes the driver refuse every change until turned off again.
    pub fn reject_changes(&mut self, rejecting: bool) {
        self.rejecting = rejecting;
    }

    /// Acts as if there is no NVIDIA card until turned off again.
    pub fn unplug(&mut self, unplugged: bool) {
        self.unplugged = unplugged;
    }

    fn change(
        &mut self,
        id: DisplayId,
        change: impl FnOnce(&mut DisplayState),
    ) -> Result<(), BackendError> {
        if self.unplugged {
            return Err(BackendError::NoDriver);
        }
        if self.rejecting {
            return Err(BackendError::Rejected {
                function: "the change".into(),
                message: "rejected by the mock".into(),
                driver: "mock".into(),
            });
        }
        let (_, state) = self
            .displays
            .iter_mut()
            .find(|(display, _)| display.id == id)
            .ok_or(BackendError::UnknownDisplay(id))?;
        change(state);
        Ok(())
    }
}

impl Default for MockBackend {
    fn default() -> Self {
        Self::new()
    }
}

impl DisplayBackend for MockBackend {
    fn displays(&self) -> Result<Vec<Display>, BackendError> {
        if self.unplugged {
            return Err(BackendError::NoDriver);
        }
        Ok(self.displays.iter().map(|(display, _)| display.clone()).collect())
    }

    fn snapshot(&self, id: DisplayId) -> Result<DisplayState, BackendError> {
        self.displays
            .iter()
            .find(|(display, _)| display.id == id)
            .map(|(_, state)| state.clone())
            .ok_or(BackendError::UnknownDisplay(id))
    }

    fn apply(&mut self, id: DisplayId, adjustment: &Adjustment) -> Result<Applied, BackendError> {
        self.change(id, |state| *state = state.adjusted(adjustment))?;
        Ok(Applied { vibrance: Ok(()) })
    }

    fn restore(&mut self, id: DisplayId, state: &DisplayState) -> Result<(), BackendError> {
        self.change(id, |current| *current = state.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Percent;

    fn labs() -> Adjustment {
        Adjustment { vibrance: Percent::new(60).unwrap(), ..Adjustment::DEFAULT }
    }

    #[test]
    fn restoring_a_snapshot_undoes_a_change_exactly() {
        let mut backend = MockBackend::new();
        let before = backend.snapshot(MockBackend::PRIMARY).unwrap();
        assert!(backend.apply(MockBackend::PRIMARY, &labs()).unwrap().vibrance.is_ok());
        let changed = backend.snapshot(MockBackend::PRIMARY).unwrap();
        assert_eq!(changed.color, NvidiaColor::from(&labs()));
        assert_eq!(changed.vibrance.unwrap().level, 60);
        backend.restore(MockBackend::PRIMARY, &before).unwrap();
        assert_eq!(backend.snapshot(MockBackend::PRIMARY).unwrap(), before);
    }

    #[test]
    fn a_change_affects_only_its_display() {
        let mut backend = MockBackend::new();
        let before = backend.snapshot(MockBackend::SECOND).unwrap();
        let _ = backend.apply(MockBackend::PRIMARY, &labs()).unwrap();
        assert_eq!(backend.snapshot(MockBackend::SECOND).unwrap(), before);
    }

    #[test]
    fn a_rejected_change_leaves_the_display_alone() {
        let mut backend = MockBackend::new();
        let before = backend.snapshot(MockBackend::PRIMARY).unwrap();
        backend.reject_changes(true);
        let error = backend.apply(MockBackend::PRIMARY, &labs()).unwrap_err();
        assert!(matches!(error, BackendError::Rejected { .. }));
        assert_eq!(backend.snapshot(MockBackend::PRIMARY).unwrap(), before);
    }

    #[test]
    fn unknown_displays_are_errors() {
        let mut backend = MockBackend::new();
        let id = DisplayId(1);
        assert_eq!(backend.snapshot(id), Err(BackendError::UnknownDisplay(id)));
        assert_eq!(backend.apply(id, &labs()), Err(BackendError::UnknownDisplay(id)));
    }
}
