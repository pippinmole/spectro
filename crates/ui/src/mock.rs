//! Stands in for the tray and Windows, so the window runs without either.

use std::{
    cell::{Cell, RefCell, RefMut},
    rc::Rc,
    time::{Duration, Instant},
};

use gammatray_core::{
    Adjustment, Choice, Config, DisplayTarget, Engine, MockBackend, Origin, Status,
};

use crate::model::{App, Platform, Tray};

/// A tray in the same process. Clones share it, so a test can keep one.
#[derive(Clone)]
pub struct MockTray {
    engine: Rc<RefCell<Engine<MockBackend>>>,
    skipped: Rc<Cell<Duration>>,
}

impl MockTray {
    pub fn new(config: Config) -> Self {
        let engine = Engine::new(MockBackend::new(), config);
        Self { engine: Rc::new(RefCell::new(engine)), skipped: Rc::default() }
    }

    pub fn engine(&self) -> RefMut<'_, Engine<MockBackend>> {
        self.engine.borrow_mut()
    }

    /// Moves this tray's clock forward.
    pub fn skip(&self, time: Duration) {
        self.skipped.set(self.skipped.get() + time);
    }

    pub fn now(&self) -> Instant {
        Instant::now() + self.skipped.get()
    }
}

impl Tray for MockTray {
    fn status(&mut self) -> Status {
        let now = self.now();
        self.engine().tick(now);
        self.engine().status()
    }

    fn apply(&mut self, choice: Choice) {
        let now = self.now();
        // The window only offers presets that exist.
        let _ = self.engine().apply(choice, Origin::Window, now);
    }

    fn preview(&mut self, adjustment: Adjustment, displays: DisplayTarget) {
        let now = self.now();
        self.engine().switcher().preview(adjustment, displays, now);
    }

    fn keep_preview(&mut self) {
        self.engine().switcher().keep_preview();
    }

    fn cancel_preview(&mut self) {
        self.engine().switcher().cancel_preview();
    }

    fn recheck(&mut self) {
        let now = self.now();
        self.engine().recheck(now);
    }

    fn reload(&mut self, config: &Config) {
        let now = self.now();
        self.engine().set_config(config.clone(), now);
    }

    fn preview_left(&self, status: &Status) -> Option<Duration> {
        Some(status.preview_ends?.saturating_duration_since(self.now()))
    }
}

/// A PC with a few apps running.
pub struct MockPlatform {
    pub apps: Vec<App>,
    pub starts_with_windows: bool,
}

impl Platform for MockPlatform {
    fn running_apps(&self) -> Vec<App> {
        self.apps.clone()
    }

    fn starts_with_windows(&self) -> bool {
        self.starts_with_windows
    }

    fn set_starts_with_windows(&mut self, on: bool) -> Result<(), String> {
        self.starts_with_windows = on;
        Ok(())
    }
}
