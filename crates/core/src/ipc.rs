//! What the settings window and the tray say to each other: one line of JSON
//! per request, answered by one line with the status.

use std::{
    io::{self, BufRead, Write},
    time::{Duration, Instant},
};

use serde::{Deserialize, Serialize, de::DeserializeOwned};

use crate::{
    Adjustment, BackendError, Choice, Config, Display, DisplayTarget, Problem, Reason, Status,
};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Request {
    Status,
    Apply(Choice),
    Preview { adjustment: Adjustment, displays: DisplayTarget },
    KeepPreview,
    CancelPreview,
    Recheck,
    Reload(Config),
}

/// A [`Status`] that can be sent. An `Instant` means nothing to another process.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Report {
    displays: Result<Vec<Display>, BackendError>,
    on: Option<(Choice, Reason)>,
    previewing: bool,
    preview_left: Option<Duration>,
    paused: bool,
    problem: Option<Problem>,
}

impl Report {
    pub fn new(status: Status, now: Instant) -> Self {
        Self {
            displays: status.displays,
            on: status.on,
            previewing: status.previewing,
            preview_left: status.preview_ends.map(|ends| ends.saturating_duration_since(now)),
            paused: status.paused,
            problem: status.problem,
        }
    }

    pub fn into_status(self, now: Instant) -> Status {
        Status {
            displays: self.displays,
            on: self.on,
            previewing: self.previewing,
            preview_ends: self.preview_left.map(|left| now + left),
            paused: self.paused,
            problem: self.problem,
        }
    }
}

pub fn send(to: &mut impl Write, message: &impl Serialize) -> io::Result<()> {
    let mut line = serde_json::to_vec(message)?;
    line.push(b'\n');
    to.write_all(&line)
}

/// The next message, or `None` once the other side has gone.
pub fn receive<T: DeserializeOwned>(from: &mut impl BufRead) -> io::Result<Option<T>> {
    let mut line = String::new();
    if from.read_line(&mut line)? == 0 {
        return Ok(None);
    }
    Ok(Some(serde_json::from_str(&line)?))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{DisplayId, Origin};

    fn round_trip<T: Serialize + DeserializeOwned>(message: &T) -> T {
        let mut pipe = Vec::new();
        send(&mut pipe, message).unwrap();
        assert_eq!(pipe.iter().filter(|byte| **byte == b'\n').count(), 1);
        receive(&mut pipe.as_slice()).unwrap().unwrap()
    }

    #[test]
    fn requests_survive_the_trip() {
        let config = Config::parse(
            "version = 1\n[[presets]]\nid = \"a\"\nname = \"Two\\nlines\"\nbrightness = 55\n\
             contrast = 70\ngamma = 2.05\nvibrance = 60\ndisplays = \"0x80061082\"",
        )
        .unwrap();
        for request in [
            Request::Status,
            Request::Apply(Choice::Preset("a".into())),
            Request::Preview { adjustment: Adjustment::DEFAULT, displays: DisplayTarget::All },
            Request::Reload(config),
        ] {
            assert_eq!(round_trip(&request), request);
        }
    }

    #[test]
    fn a_status_survives_the_trip() {
        let now = Instant::now();
        let error = BackendError::Rejected {
            function: "a call".into(),
            message: "no".into(),
            driver: "1.0".into(),
        };
        let status = Status {
            displays: Ok(vec![Display { id: DisplayId(7), name: "M".into(), primary: true }]),
            on: Some((Choice::Default, Reason::Manual(Origin::Tray))),
            previewing: true,
            preview_ends: Some(now + Duration::from_secs(9)),
            paused: true,
            problem: Some(Problem { choice: None, error, vibrance_only: false }),
        };
        let report = round_trip(&Report::new(status.clone(), now));
        assert_eq!(report.into_status(now), status);
    }

    #[test]
    fn the_end_of_the_pipe_is_not_an_error() {
        assert_eq!(receive::<Request>(&mut io::empty()).unwrap(), None);
        assert!(receive::<Request>(&mut "nonsense\n".as_bytes()).is_err());
    }
}
