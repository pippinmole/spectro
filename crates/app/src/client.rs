//! The settings window's side of the pipe.

use std::{
    fs::File,
    io::{self, BufReader},
    thread,
    time::{Duration, Instant},
};

use platform_win::pipe;
use spectro_core::{
    Adjustment, BackendError, Choice, Config, DisplayTarget, Problem, Status,
    ipc::{self, Report, Request},
};
use ui::model::{App, Platform, Tray};

use crate::tray;

pub struct Client {
    pipe: Option<BufReader<File>>,
    last: Status,
}

impl Client {
    /// Connects to the tray, and starts it first if it is not running.
    pub fn new() -> Self {
        let last = Status {
            displays: Ok(vec![]),
            on: None,
            previewing: false,
            preview_ends: None,
            paused: false,
            problem: None,
        };
        let mut client = Self { pipe: None, last };
        client.connect();
        client
    }

    fn connect(&mut self) {
        self.pipe = pipe::connect().ok().map(BufReader::new);
        if self.pipe.is_some() || tray::start_self("--tray").is_err() {
            return;
        }
        let start = Instant::now();
        while self.pipe.is_none() && start.elapsed() < Duration::from_secs(5) {
            thread::sleep(Duration::from_millis(50));
            self.pipe = pipe::connect().ok().map(BufReader::new);
        }
    }

    fn ask(&mut self, request: &Request) {
        if self.pipe.is_none() {
            // It may have been started again. This fails at once if not.
            self.pipe = pipe::connect().ok().map(BufReader::new);
        }
        let answer = self.pipe.as_mut().and_then(|pipe| exchange(pipe, request).ok());
        if let Some(report) = answer {
            self.last = report.into_status(Instant::now());
            return;
        }
        self.pipe = None;
        // The tray puts the colours back when it goes. Its monitors still show.
        self.last.on = None;
        self.last.previewing = false;
        self.last.preview_ends = None;
        self.last.problem =
            Some(Problem { choice: None, error: BackendError::NoTray, vibrance_only: false });
    }
}

fn exchange(pipe: &mut BufReader<File>, request: &Request) -> io::Result<Report> {
    ipc::send(pipe.get_mut(), request)?;
    ipc::receive(pipe)?.ok_or_else(|| io::ErrorKind::UnexpectedEof.into())
}

impl Tray for Client {
    fn status(&mut self) -> Status {
        self.ask(&Request::Status);
        self.last.clone()
    }

    fn apply(&mut self, choice: Choice) {
        self.ask(&Request::Apply(choice));
    }

    fn preview(&mut self, adjustment: Adjustment, displays: DisplayTarget) {
        self.ask(&Request::Preview { adjustment, displays });
    }

    fn keep_preview(&mut self) {
        self.ask(&Request::KeepPreview);
    }

    fn cancel_preview(&mut self) {
        self.ask(&Request::CancelPreview);
    }

    fn recheck(&mut self) {
        if self.pipe.is_none() {
            self.connect();
        }
        self.ask(&Request::Recheck);
    }

    fn reload(&mut self, config: &Config) {
        self.ask(&Request::Reload(config.clone()));
    }

    fn preview_left(&self, status: &Status) -> Option<Duration> {
        Some(status.preview_ends?.saturating_duration_since(Instant::now()))
    }
}

/// What is not built yet says so, rather than pretending to work.
pub struct Windows;

impl Platform for Windows {
    fn running_apps(&self) -> Vec<App> {
        vec![]
    }

    fn starts_with_windows(&self) -> bool {
        false
    }

    fn set_starts_with_windows(&mut self, _: bool) -> Result<(), String> {
        Err("Starting with Windows is not built yet.".into())
    }
}
