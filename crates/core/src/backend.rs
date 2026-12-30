//! What the app needs from a display driver.

use std::{borrow::Cow, fmt, str::FromStr};

use serde::{Deserialize, Serialize};

use crate::{Adjustment, NvidiaColor, Vibrance};

/// NVIDIA's ID for a connected display.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct DisplayId(pub u32);

impl fmt::Display for DisplayId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:#010x}", self.0)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("{0:?} is not a display; use \"primary\", \"all\" or an ID such as 0x80061082")]
pub struct BadDisplay(String);

impl FromStr for DisplayId {
    type Err = BadDisplay;

    fn from_str(text: &str) -> Result<Self, BadDisplay> {
        text.strip_prefix("0x")
            .and_then(|digits| u32::from_str_radix(digits, 16).ok())
            .map(Self)
            .ok_or_else(|| BadDisplay(text.into()))
    }
}

/// The displays a preset changes. Written as `"primary"`, `"all"` or an ID.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub enum DisplayTarget {
    #[default]
    Primary,
    All,
    One(DisplayId),
}

impl DisplayTarget {
    pub fn includes(self, display: &Display) -> bool {
        match self {
            Self::Primary => display.primary,
            Self::All => true,
            Self::One(id) => display.id == id,
        }
    }
}

impl TryFrom<String> for DisplayTarget {
    type Error = BadDisplay;

    fn try_from(text: String) -> Result<Self, BadDisplay> {
        match text.as_str() {
            "primary" => Ok(Self::Primary),
            "all" => Ok(Self::All),
            id => id.parse().map(Self::One),
        }
    }
}

impl From<DisplayTarget> for String {
    fn from(target: DisplayTarget) -> String {
        match target {
            DisplayTarget::Primary => "primary".into(),
            DisplayTarget::All => "all".into(),
            DisplayTarget::One(id) => id.to_string(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Display {
    pub id: DisplayId,
    pub name: String,
    pub primary: bool,
}

/// Everything needed to put a display back exactly as it was. The colour part
/// is what was last requested; the live curve cannot be read back.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DisplayState {
    pub color: NvidiaColor,
    /// `None` when the driver does not offer digital vibrance.
    pub vibrance: Option<Vibrance>,
}

impl DisplayState {
    /// The state that applying `adjustment` to this display leads to.
    pub fn adjusted(&self, adjustment: &Adjustment) -> Self {
        Self {
            color: NvidiaColor::from(adjustment),
            vibrance: self.vibrance.map(|range| range.at(adjustment.vibrance)),
        }
    }
}

/// The driver accepted the values. It is not proof of what is on screen.
#[derive(Clone, Debug, PartialEq, Eq)]
#[must_use]
pub struct Applied {
    /// Colour can work without vibrance, so its failure is reported separately.
    pub vibrance: Result<(), BackendError>,
}

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error, Serialize, Deserialize)]
pub enum BackendError {
    #[error("no NVIDIA driver found")]
    NoDriver,
    #[error("no display is connected to an NVIDIA card")]
    NoDisplay,
    #[error("display {0} is not connected to an NVIDIA card")]
    UnknownDisplay(DisplayId),
    #[error("{function} is missing from NVIDIA driver {driver}")]
    MissingFunction { function: Cow<'static, str>, driver: String },
    #[error("NVIDIA driver {driver} rejected {function}: {message}")]
    Rejected { function: Cow<'static, str>, message: String, driver: String },
    #[error("Windows could not {action} (error {code})")]
    Windows { action: Cow<'static, str>, code: u32 },
    /// Only the settings window sees this one.
    #[error("Spectro's tray app is not running")]
    NoTray,
}

pub trait DisplayBackend {
    /// Displays connected to an NVIDIA card. An empty list is `NoDisplay`.
    fn displays(&self) -> Result<Vec<Display>, BackendError>;
    fn snapshot(&self, id: DisplayId) -> Result<DisplayState, BackendError>;
    fn apply(&mut self, id: DisplayId, adjustment: &Adjustment) -> Result<Applied, BackendError>;
    /// Tries every part even if one fails, then returns the first error.
    fn restore(&mut self, id: DisplayId, state: &DisplayState) -> Result<(), BackendError>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display_targets_read_and_write_as_text() {
        let id = DisplayId(0x8006_1082);
        for (text, target) in [
            ("primary", DisplayTarget::Primary),
            ("all", DisplayTarget::All),
            ("0x80061082", DisplayTarget::One(id)),
        ] {
            assert_eq!(DisplayTarget::try_from(text.to_string()).unwrap(), target);
            assert_eq!(String::from(target), text);
        }
        for bad in ["", "second", "0x", "0x1ffffffff"] {
            assert!(DisplayTarget::try_from(bad.to_string()).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn a_target_includes_the_right_displays() {
        let display = |id, primary| Display { id: DisplayId(id), name: String::new(), primary };
        let (first, second) = (display(1, true), display(2, false));
        let hits = |t: DisplayTarget| (t.includes(&first), t.includes(&second));
        assert_eq!(hits(DisplayTarget::Primary), (true, false));
        assert_eq!(hits(DisplayTarget::All), (true, true));
        assert_eq!(hits(DisplayTarget::One(DisplayId(2))), (false, true));
    }
}
