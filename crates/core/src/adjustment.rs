//! The four values a preset sets, in the units NVIDIA's own sliders use.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, thiserror::Error)]
#[error("{value} is not between {min} and {max}")]
pub struct OutOfRange {
    value: f64,
    min: f64,
    max: f64,
}

/// A slider position from 0 to 100.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "u8", into = "u8")]
pub struct Percent(u8);

impl Percent {
    pub fn new(value: u8) -> Result<Self, OutOfRange> {
        if value > 100 {
            return Err(OutOfRange { value: value.into(), min: 0.0, max: 100.0 });
        }
        Ok(Self(value))
    }

    pub fn get(self) -> u8 {
        self.0
    }
}

impl TryFrom<u8> for Percent {
    type Error = OutOfRange;

    fn try_from(value: u8) -> Result<Self, OutOfRange> {
        Self::new(value)
    }
}

impl From<Percent> for u8 {
    fn from(value: Percent) -> u8 {
        value.0
    }
}

/// Gamma from 0.30 to 2.80, held in hundredths so that values compare exactly.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "f64", into = "f64")]
pub struct Gamma(u16);

impl Gamma {
    pub fn new(value: f64) -> Result<Self, OutOfRange> {
        let (min, max) = (0.3, 2.8);
        if !(min..=max).contains(&value) {
            return Err(OutOfRange { value, min, max });
        }
        Ok(Self((value * 100.0).round() as u16))
    }

    pub fn get(self) -> f64 {
        f64::from(self.0) / 100.0
    }

    pub fn hundredths(self) -> u16 {
        self.0
    }
}

impl TryFrom<f64> for Gamma {
    type Error = OutOfRange;

    fn try_from(value: f64) -> Result<Self, OutOfRange> {
        Self::new(value)
    }
}

impl From<Gamma> for f64 {
    fn from(value: Gamma) -> f64 {
        value.get()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Adjustment {
    pub brightness: Percent,
    pub contrast: Percent,
    pub gamma: Gamma,
    pub vibrance: Percent,
}

impl Adjustment {
    /// NVIDIA's own defaults, and the values of the built-in Default preset.
    pub const DEFAULT: Self = Self {
        brightness: Percent(50),
        contrast: Percent(50),
        gamma: Gamma(100),
        vibrance: Percent(50),
    };
}

impl Default for Adjustment {
    fn default() -> Self {
        Self::DEFAULT
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percent_accepts_only_0_to_100() {
        assert_eq!(Percent::new(0).unwrap().get(), 0);
        assert_eq!(Percent::new(100).unwrap().get(), 100);
        assert!(Percent::new(101).is_err());
    }

    #[test]
    fn gamma_accepts_only_the_nvidia_range() {
        assert_eq!(Gamma::new(0.3).unwrap().hundredths(), 30);
        assert_eq!(Gamma::new(2.8).unwrap().hundredths(), 280);
        for bad in [0.29, 2.81, f64::NAN, f64::INFINITY] {
            assert!(Gamma::new(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn gamma_rounds_to_hundredths() {
        assert_eq!(Gamma::new(1.849_999_9).unwrap().get(), 1.85);
    }

    #[test]
    fn reading_a_file_rejects_values_out_of_range() {
        let read = |b: &str, g: &str| {
            toml::from_str::<Adjustment>(&format!(
                "brightness = {b}\ncontrast = 50\ngamma = {g}\nvibrance = 50"
            ))
        };
        assert!(read("55", "2.0").is_ok());
        assert!(read("55", "2").is_ok(), "a whole number is a valid gamma");
        assert!(read("101", "2.0").is_err());
        assert!(read("-1", "2.0").is_err());
        assert!(read("55", "3.0").is_err());
    }
}
