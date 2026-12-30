//! The tray process. It owns the display, and never opens a GPUI window.

use std::{
    cell::RefCell,
    env,
    io::{self, BufReader},
    path::PathBuf,
    process::{Child, Command, ExitCode},
    rc::Rc,
    sync::{
        Arc, Mutex, PoisonError,
        mpsc::{self, Receiver, Sender},
    },
    thread,
    time::Duration,
};

use platform_win::{MenuRow, NvidiaBackend, Tray, TrayHandler, pipe};
use spectro_core::{
    Adjustment, Applied, BackendError, Choice, Config, Display, DisplayBackend, DisplayId,
    DisplayState, Engine, Recorded, ipc,
};

use crate::{
    fail,
    worker::{Event, Shown, Worker},
};

/// Windows gives a program about five seconds when signing out.
const RESTORE: Duration = Duration::from_secs(4);

/// The NVIDIA driver, looked for again on each use until it is found.
#[derive(Default)]
struct Card(RefCell<Option<NvidiaBackend>>);

impl Card {
    fn with<T>(
        &self,
        run: impl FnOnce(&mut NvidiaBackend) -> Result<T, BackendError>,
    ) -> Result<T, BackendError> {
        let mut card = self.0.borrow_mut();
        match &mut *card {
            Some(card) => run(card),
            none => run(none.insert(NvidiaBackend::new()?)),
        }
    }
}

impl DisplayBackend for Card {
    fn displays(&self) -> Result<Vec<Display>, BackendError> {
        self.with(|card| card.displays())
    }

    fn snapshot(&self, id: DisplayId) -> Result<DisplayState, BackendError> {
        self.with(|card| card.snapshot(id))
    }

    fn apply(&mut self, id: DisplayId, adjustment: &Adjustment) -> Result<Applied, BackendError> {
        self.with(|card| card.apply(id, adjustment))
    }

    fn restore(&mut self, id: DisplayId, state: &DisplayState) -> Result<(), BackendError> {
        self.with(|card| card.restore(id, state))
    }
}

/// Runs until Quit. Returns `None` at once if there already is a tray.
pub fn run(config_path: PathBuf, open_window: bool) -> Option<ExitCode> {
    let _claim = platform_win::claim_tray()?;
    Some(match start(config_path, open_window) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => fail(&error),
    })
}

fn start(config_path: PathBuf, open_window: bool) -> Result<(), String> {
    let config =
        Config::load(&config_path).map_err(|e| format!("{}: {e}", config_path.display()))?;
    let local = env::var_os("LOCALAPPDATA").ok_or("LOCALAPPDATA is not set.")?;
    let originals = PathBuf::from(local).join("spectro").join("originals.toml");
    let failed = |e: &dyn std::fmt::Display| format!("The tray could not start: {e}");
    let listener = pipe::Listener::new().map_err(|e| failed(&e))?;
    let tray = Tray::new().map_err(|e| failed(&e))?;
    let remote = tray.remote();

    let (events, inbox) = mpsc::channel();
    let shown = Arc::<Mutex<Shown>>::default();
    let (restored, done) = mpsc::channel::<()>();
    let to_menu = shown.clone();
    let worker = thread::spawn(move || {
        // Held until the end of the thread, also if it panics.
        let _restored = restored;
        let engine = Engine::new(Recorded::new(Card::default(), originals), config);
        Worker::new(engine, config_path).run(&inbox, |shown| {
            *to_menu.lock().unwrap_or_else(PoisonError::into_inner) = shown;
            remote.refresh();
        });
    });
    let to_worker = events.clone();
    thread::spawn(move || listen(listener, &to_worker));
    // However the worker ends, there is nothing left for the icon to do.
    let waiter = thread::spawn(move || {
        let crashed = worker.join().is_err();
        remote.quit();
        crashed
    });
    if open_window {
        open_settings();
    }
    tray.run(Rc::new(Handler { events, shown, done }));
    match waiter.join() {
        Ok(false) => Ok(()),
        _ => Err("Spectro stopped because of a bug. Your colours were put back.".into()),
    }
}

/// Answers settings windows, each on its own thread.
fn listen(mut listener: pipe::Listener, events: &Sender<Event>) {
    loop {
        match listener.accept() {
            Ok(pipe) => {
                let events = events.clone();
                thread::spawn(move || {
                    // The window reconnects if the pipe fails.
                    let _ = serve(pipe, &events);
                    let _ = events.send(Event::WindowGone);
                });
            }
            Err(error) => {
                eprintln!("The settings window could not connect: {error}");
                thread::sleep(Duration::from_secs(1));
            }
        }
    }
}

fn serve(pipe: std::fs::File, events: &Sender<Event>) -> io::Result<()> {
    let mut pipe = BufReader::new(pipe);
    while let Some(request) = ipc::receive(&mut pipe)? {
        let (answer, reply) = mpsc::channel();
        events.send(Event::Request(request, answer)).map_err(io::Error::other)?;
        ipc::send(pipe.get_mut(), &reply.recv().map_err(io::Error::other)?)?;
    }
    Ok(())
}

/// Starts this exe again, as the settings window or the tray.
pub fn start_self(option: &str) -> io::Result<Child> {
    Command::new(env::current_exe()?).arg(option).spawn()
}

fn open_settings() {
    if !platform_win::show_settings()
        && let Err(error) = start_self("--settings")
    {
        platform_win::show_error(&format!("The settings window could not open: {error}"));
    }
}

struct Handler {
    events: Sender<Event>,
    shown: Arc<Mutex<Shown>>,
    /// Disconnects once the display has been put back.
    done: Receiver<()>,
}

impl Handler {
    fn shown(&self) -> Shown {
        self.shown.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    fn send(&self, event: Event) {
        // If the worker has gone, the icon is about to go too.
        let _ = self.events.send(event);
    }
}

impl TrayHandler for Handler {
    fn tooltip(&self) -> String {
        let shown = self.shown();
        if shown.rejected {
            return "Spectro: NVIDIA rejected the last change".into();
        }
        let on = shown.profiles.iter().find(|(choice, _)| Some(choice) == shown.on.as_ref());
        on.map_or("Spectro".into(), |(_, name)| format!("Spectro: {name} is on"))
    }

    fn menu(&self) -> Vec<MenuRow> {
        let shown = self.shown();
        let item = |text: &str, ticked| MenuRow::Item { text: text.into(), ticked };
        let mut rows: Vec<MenuRow> = shown
            .profiles
            .iter()
            .map(|(choice, name)| item(name, shown.on.as_ref() == Some(choice)))
            .collect();
        rows.extend([
            MenuRow::Separator,
            item("Pause automatic switching", shown.paused),
            MenuRow::Separator,
            item("Settings", false),
            item("Quit", false),
        ]);
        rows
    }

    fn chosen(&self, row: usize) {
        let shown = self.shown();
        if let Some((choice, _)) = shown.profiles.get(row) {
            return self.send(Event::Pick(choice.clone()));
        }
        // Counted as in `menu`, after the profiles.
        match row - shown.profiles.len() {
            1 => self.send(Event::SetPaused(!shown.paused)),
            3 => open_settings(),
            4 => self.send(Event::Quit),
            _ => {}
        }
    }

    fn opened(&self) {
        open_settings();
    }

    fn displays_changed(&self) {
        self.send(Event::DisplaysChanged);
    }

    fn session_ending(&self) {
        self.send(Event::Quit);
        let _ = self.done.recv_timeout(RESTORE);
    }
}

/// Puts every display on NVIDIA's defaults, for when the screen is unreadable.
pub fn reset() -> ExitCode {
    if let Ok(pipe) = pipe::connect() {
        let mut pipe = BufReader::new(pipe);
        let sent = ipc::send(pipe.get_mut(), &ipc::Request::Apply(Choice::Default));
        if sent.is_ok() && matches!(ipc::receive::<ipc::Report>(&mut pipe), Ok(Some(_))) {
            return ExitCode::SUCCESS;
        }
    }
    let mut card = Card::default();
    let result = card.displays().and_then(|displays| {
        displays.iter().try_for_each(|d| card.apply(d.id, &Adjustment::DEFAULT)?.vibrance)
    });
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => fail(&format!("The colours could not be reset: {error}")),
    }
}
