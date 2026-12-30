//! The one thread that changes the display. It has no window, so an open menu
//! or a stuck settings window cannot stop a preview from undoing itself.

use std::{
    path::PathBuf,
    sync::mpsc::{Receiver, RecvTimeoutError, Sender},
    time::{Duration, Instant},
};

use spectro_core::{
    Choice, DisplayBackend, Engine, Origin,
    ipc::{Report, Request},
};

/// Monitors take a moment to settle after a change, and send several events.
const SETTLE: Duration = Duration::from_secs(1);

pub enum Event {
    /// From a settings window, which waits for the answer.
    Request(Request, Sender<Report>),
    /// A settings window closed or crashed.
    WindowGone,
    /// From the tray menu.
    Pick(Choice),
    SetPaused(bool),
    DisplaysChanged,
    Quit,
}

/// What the tray icon and its menu show.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Shown {
    pub profiles: Vec<(Choice, String)>,
    pub on: Option<Choice>,
    pub paused: bool,
    pub rejected: bool,
}

/// Puts the display back when dropped, so also if this thread panics.
pub struct Worker<B: DisplayBackend> {
    engine: Engine<B>,
    config_path: PathBuf,
    recheck: Option<Instant>,
}

impl<B: DisplayBackend> Drop for Worker<B> {
    fn drop(&mut self) {
        if let Err(error) = self.engine.restore() {
            eprintln!("Could not put the display back: {error}");
        }
    }
}

impl<B: DisplayBackend> Worker<B> {
    pub fn new(engine: Engine<B>, config_path: PathBuf) -> Self {
        Self { engine, config_path, recheck: None }
    }

    /// Handles events until told to quit, or until nobody can send any more.
    pub fn run(mut self, events: &Receiver<Event>, mut show: impl FnMut(Shown)) {
        let mut last = None;
        loop {
            let now = Instant::now();
            if self.recheck.take_if(|due| *due <= now).is_some() {
                self.engine.recheck(now);
            }
            self.engine.tick(now);
            let shown = self.shown();
            if last.as_ref() != Some(&shown) {
                show(shown.clone());
                last = Some(shown);
            }
            let wake = [self.engine.switcher().next_wake(), self.recheck];
            let event = match wake.into_iter().flatten().min() {
                Some(due) => events.recv_timeout(due.saturating_duration_since(Instant::now())),
                None => events.recv().map_err(|_| RecvTimeoutError::Disconnected),
            };
            match event {
                Ok(Event::Quit) | Err(RecvTimeoutError::Disconnected) => return,
                Ok(event) => self.handle(event, Instant::now()),
                Err(RecvTimeoutError::Timeout) => {}
            }
        }
    }

    fn handle(&mut self, event: Event, now: Instant) {
        match event {
            Event::Request(request, answer) => {
                self.answer(request, now);
                self.engine.tick(now);
                // The window may have gone in the meantime.
                let _ = answer.send(Report::new(self.engine.status(), now));
            }
            Event::WindowGone => self.engine.switcher().cancel_preview(),
            // The menu may be older than the config, so the profile may have gone.
            Event::Pick(choice) => drop(self.engine.apply(choice, Origin::Tray, now)),
            Event::SetPaused(paused) => {
                self.engine.switcher().set_paused(paused, now);
                if let Err(error) = self.engine.switcher().config().save(&self.config_path) {
                    eprintln!("{error}");
                }
            }
            Event::DisplaysChanged => self.recheck = Some(now + SETTLE),
            Event::Quit => {}
        }
    }

    fn answer(&mut self, request: Request, now: Instant) {
        match request {
            Request::Status => {}
            // The window saves a profile before it offers to apply it.
            Request::Apply(choice) => drop(self.engine.apply(choice, Origin::Window, now)),
            Request::Preview { adjustment, displays } => {
                self.engine.switcher().preview(adjustment, displays, now);
            }
            Request::KeepPreview => self.engine.switcher().keep_preview(),
            Request::CancelPreview => self.engine.switcher().cancel_preview(),
            Request::Recheck => self.engine.recheck(now),
            Request::Reload(config) => self.engine.set_config(config, now),
        }
    }

    fn shown(&mut self) -> Shown {
        let status = self.engine.status();
        let presets = &self.engine.switcher().config().presets;
        let mut profiles = vec![(Choice::Default, "Default".to_string())];
        profiles.extend(presets.iter().map(|p| (Choice::Preset(p.id.clone()), p.name.clone())));
        Shown {
            profiles,
            on: status.on.map(|(choice, _)| choice),
            paused: status.paused,
            rejected: status.problem.is_some(),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::{
        path::Path,
        sync::{Arc, Mutex, mpsc},
        thread::{self, JoinHandle},
    };

    use spectro_core::{
        Adjustment, Applied, BackendError, Config, Display, DisplayId, DisplayState, DisplayTarget,
        MockBackend,
    };

    use super::*;

    /// A screen the test can still see after the worker has gone.
    #[derive(Clone, Default)]
    struct Screen(Arc<Mutex<MockBackend>>);

    impl Screen {
        fn gamma(&self) -> Option<u32> {
            self.snapshot(MockBackend::PRIMARY).unwrap().color.values[6]
        }
    }

    impl DisplayBackend for Screen {
        fn displays(&self) -> Result<Vec<Display>, BackendError> {
            self.0.lock().unwrap().displays()
        }
        fn snapshot(&self, id: DisplayId) -> Result<DisplayState, BackendError> {
            self.0.lock().unwrap().snapshot(id)
        }
        fn apply(&mut self, id: DisplayId, to: &Adjustment) -> Result<Applied, BackendError> {
            self.0.lock().unwrap().apply(id, to)
        }
        fn restore(&mut self, id: DisplayId, to: &DisplayState) -> Result<(), BackendError> {
            self.0.lock().unwrap().restore(id, to)
        }
    }

    struct Test {
        screen: Screen,
        events: Sender<Event>,
        shown: Arc<Mutex<Shown>>,
        thread: JoinHandle<()>,
    }

    impl Test {
        fn new(path: &Path) -> Self {
            let config = Config::parse(
                "version = 1\n[[presets]]\nid = \"night\"\nname = \"Night\"\nbrightness = 55\n\
                 contrast = 70\ngamma = 2.0\nvibrance = 60",
            )
            .unwrap();
            let screen = Screen::default();
            let shown = Arc::<Mutex<Shown>>::default();
            let (events, inbox) = mpsc::channel();
            let worker = Worker::new(Engine::new(screen.clone(), config), path.into());
            let to = shown.clone();
            let thread =
                thread::spawn(move || worker.run(&inbox, |shown| *to.lock().unwrap() = shown));
            Self { screen, events, shown, thread }
        }

        fn ask(&self, request: Request) -> spectro_core::Status {
            let (answer, reply) = mpsc::channel();
            self.events.send(Event::Request(request, answer)).unwrap();
            reply.recv().unwrap().into_status(Instant::now())
        }

        fn quit(self) -> Screen {
            self.events.send(Event::Quit).unwrap();
            self.thread.join().unwrap();
            self.screen
        }
    }

    fn night() -> Choice {
        Choice::Preset("night".into())
    }

    #[test]
    fn a_profile_reaches_the_screen_and_quitting_undoes_it() {
        let test = Test::new(Path::new("unused"));
        assert_eq!(test.ask(Request::Status).on, None);
        assert_eq!(test.screen.gamma(), None, "nothing changes at launch");
        let status = test.ask(Request::Apply(night()));
        assert_eq!(status.on.map(|(choice, _)| choice), Some(night()));
        assert_eq!(test.screen.gamma(), Some(200));
        assert_eq!(test.quit().gamma(), None);
    }

    #[test]
    fn the_menu_follows_and_switches_profiles() {
        let test = Test::new(Path::new("unused"));
        test.events.send(Event::Pick(night())).unwrap();
        let status = test.ask(Request::Status);
        assert_eq!(status.on.unwrap().1, spectro_core::Reason::Manual(Origin::Tray));
        // Another round trip, so that the change has been shown.
        test.ask(Request::Status);
        let shown = test.shown.lock().unwrap().clone();
        assert_eq!(shown.on, Some(night()));
        assert_eq!(shown.profiles[0].1, "Default");
        assert_eq!(shown.profiles[1].1, "Night");
        test.quit();
    }

    #[test]
    fn a_preview_ends_when_its_window_goes() {
        let test = Test::new(Path::new("unused"));
        let adjustment =
            Adjustment { gamma: spectro_core::Gamma::new(2.5).unwrap(), ..Adjustment::DEFAULT };
        test.ask(Request::Preview { adjustment, displays: DisplayTarget::Primary });
        assert_eq!(test.screen.gamma(), Some(250));
        test.events.send(Event::WindowGone).unwrap();
        assert!(!test.ask(Request::Status).previewing);
        assert_eq!(test.screen.gamma(), None);
        test.quit();
    }

    #[test]
    fn pausing_from_the_tray_is_saved() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("config.toml");
        let test = Test::new(&path);
        test.events.send(Event::SetPaused(true)).unwrap();
        assert!(test.ask(Request::Status).paused);
        assert!(!Config::load(&path).unwrap().settings.automatic);
        test.quit();
    }

    #[test]
    fn losing_the_tray_puts_the_screen_back() {
        let test = Test::new(Path::new("unused"));
        test.ask(Request::Apply(night()));
        let Test { screen, events, thread, .. } = test;
        drop(events);
        thread.join().unwrap();
        assert_eq!(screen.gamma(), None);
    }
}
