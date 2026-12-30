//! How NVIDIA's Control Panel stores colour, and the curve it builds from it.
//!
//! The curve and the registry layout come from two GPL-3.0-or-later projects:
//! - nvBrightness, copyright (C) 2025 Pete Batard
//!   <https://github.com/pbatard/nvBrightness>
//! - NvidiaColorProfile, by Cristiaaaaan
//!   <https://github.com/Cristiaaaaan/NvidiaColorProfile>
//!
//! Unverified on real hardware until the tests in ROADMAP.md are done.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::{Adjustment, Percent};

pub const RAMP_SIZE: usize = 1024;

/// Output level from 0 to 1 for each input step, as red, green and blue.
pub type Ramp = [[f32; 3]; RAMP_SIZE];

/// One colour channel in the units NVIDIA stores, where 100 is neutral.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stored {
    pub brightness: u32,
    pub contrast: u32,
    pub gamma: u32,
}

impl From<&Adjustment> for Stored {
    fn from(adjustment: &Adjustment) -> Self {
        // Rounded, because NVIDIA stores whole numbers. The driver call uses the
        // same rounded values, so nothing shifts when it reapplies them.
        let slider = |p: Percent| (100.0 + (f64::from(p.get()) - 50.0) * 0.4).round() as u32;
        Self {
            brightness: slider(adjustment.brightness),
            contrast: slider(adjustment.contrast),
            gamma: adjustment.gamma.hundredths().into(),
        }
    }
}

impl Stored {
    /// Output level for an input level, both from 0 to 1.
    pub fn curve(&self, input: f64) -> f32 {
        let contrast = (f64::from(self.contrast) - 100.0) / 100.0;
        let brightness = (f64::from(self.brightness) - 100.0) / 100.0;
        let x = input - 0.5;
        let x = if contrast <= 0.0 { x * (1.0 + contrast) } else { x / (1.0 - contrast) };
        let x = (x + 0.5 + brightness).clamp(0.0, 1.0);
        x.powf(100.0 / f64::from(self.gamma)) as f32
    }
}

/// The values NVIDIA keeps in the registry for one display. A value it has
/// never written is `None`, so that restoring can remove it again.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct NvidiaColor {
    /// Brightness, contrast and gamma, each as red, green and blue.
    #[serde(with = "by_registry_name")]
    pub values: [Option<u32>; 9],
    /// `NvCplGammaSet`: asks the driver to reapply the values at startup.
    pub gamma_set: Option<u32>,
}

impl NvidiaColor {
    pub const GAMMA_SET: &str = "NvCplGammaSet";

    /// Registry name of `values[index]`.
    pub fn value_name(index: usize) -> String {
        (3_538_946 + index).to_string()
    }

    /// The ramp these values ask for. Missing or impossible values are neutral.
    pub fn ramp(&self) -> Box<Ramp> {
        let value = |index: usize, range: std::ops::RangeInclusive<u32>| {
            self.values[index].filter(|v| range.contains(v)).unwrap_or(100)
        };
        let channels: [Stored; 3] = std::array::from_fn(|channel| Stored {
            brightness: value(channel, 80..=120),
            contrast: value(3 + channel, 80..=120),
            gamma: value(6 + channel, 30..=280),
        });
        let mut ramp = Box::new([[0.0; 3]; RAMP_SIZE]);
        for (i, rgb) in ramp.iter_mut().enumerate() {
            *rgb = channels.map(|c| c.curve(i as f64 / (RAMP_SIZE - 1) as f64));
        }
        ramp
    }
}

impl From<&Adjustment> for NvidiaColor {
    fn from(adjustment: &Adjustment) -> Self {
        let Stored { brightness: b, contrast: c, gamma: g } = Stored::from(adjustment);
        Self { values: [b, b, b, c, c, c, g, g, g].map(Some), gamma_set: Some(1) }
    }
}

/// Registry key, under `HKEY_CURRENT_USER`, for the display with this GUID.
pub fn registry_device(guid: [u32; 4]) -> String {
    let device = guid[1] ^ 0xF000_0000;
    format!(r"Software\NVIDIA Corporation\Global\NVTweak\Devices\{device}-0\Color")
}

/// Digital vibrance as the driver reports it. The range belongs to the driver.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Vibrance {
    pub level: i32,
    pub min: i32,
    pub max: i32,
    pub default: i32,
}

impl Vibrance {
    /// The same range at a slider position: 0 is the driver's minimum, 50 its
    /// default and 100 its maximum.
    pub fn at(self, position: Percent) -> Self {
        let position = f64::from(position.get());
        let [min, max, default] = [self.min, self.max, self.default].map(f64::from);
        let level = if position <= 50.0 {
            min + (default - min) * position / 50.0
        } else {
            default + (max - default) * (position - 50.0) / 50.0
        };
        Self { level: level.round() as i32, ..self }
    }
}

mod by_registry_name {
    use super::*;
    use serde::{Deserializer, Serializer};

    pub fn serialize<S: Serializer>(values: &[Option<u32>; 9], to: S) -> Result<S::Ok, S::Error> {
        values
            .iter()
            .enumerate()
            .filter_map(|(i, value)| Some((NvidiaColor::value_name(i), (*value)?)))
            .collect::<BTreeMap<_, _>>()
            .serialize(to)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(from: D) -> Result<[Option<u32>; 9], D::Error> {
        let mut named = BTreeMap::<String, u32>::deserialize(from)?;
        Ok(std::array::from_fn(|i| named.remove(&NvidiaColor::value_name(i))))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Gamma;

    fn adjustment(brightness: u8, contrast: u8, gamma: f64) -> Adjustment {
        Adjustment {
            brightness: Percent::new(brightness).unwrap(),
            contrast: Percent::new(contrast).unwrap(),
            gamma: Gamma::new(gamma).unwrap(),
            ..Adjustment::DEFAULT
        }
    }

    #[test]
    fn sliders_convert_to_stored_values() {
        let stored = |b, c, g| {
            let s = Stored::from(&adjustment(b, c, g));
            (s.brightness, s.contrast, s.gamma)
        };
        assert_eq!(stored(50, 50, 1.0), (100, 100, 100));
        assert_eq!(stored(55, 70, 2.0), (102, 108, 200));
        assert_eq!(stored(0, 0, 0.3), (80, 80, 30));
        assert_eq!(stored(100, 100, 2.8), (120, 120, 280));
    }

    #[test]
    fn neutral_ramp_changes_nothing() {
        let ramp = NvidiaColor::from(&Adjustment::DEFAULT).ramp();
        for (i, rgb) in ramp.iter().enumerate() {
            for level in rgb {
                assert!((level - i as f32 / 1023.0).abs() < 1e-6, "step {i}");
            }
        }
    }

    #[test]
    fn labs_values_lift_dark_tones() {
        let level = Stored::from(&adjustment(55, 70, 2.0)).curve(0.1);
        assert!((level - 0.29).abs() < 0.005, "{level}");
    }

    #[test]
    fn every_slider_combination_rises_and_stays_in_range() {
        for brightness in (0..=100).step_by(5) {
            for contrast in (0..=100).step_by(5) {
                for gamma in [0.3, 0.5, 1.0, 1.6, 2.0, 2.8] {
                    let stored = Stored::from(&adjustment(brightness, contrast, gamma));
                    let mut last = 0.0;
                    for i in 0..RAMP_SIZE {
                        let level = stored.curve(i as f64 / 1023.0);
                        assert!(
                            level >= last && level <= 1.0,
                            "{brightness}/{contrast}/{gamma} step {i}: {level} after {last}"
                        );
                        last = level;
                    }
                }
            }
        }
    }

    #[test]
    fn ramp_keeps_channels_apart() {
        let mut color = NvidiaColor::from(&Adjustment::DEFAULT);
        color.values[7] = Some(200); // green gamma
        let middle = color.ramp()[512];
        assert_eq!(middle[0], middle[2]);
        assert!(middle[1] > middle[0] + 0.1);
    }

    #[test]
    fn missing_or_impossible_values_are_neutral() {
        let neutral = NvidiaColor::from(&Adjustment::DEFAULT).ramp();
        assert_eq!(NvidiaColor::default().ramp(), neutral);
        let mut broken = NvidiaColor::from(&Adjustment::DEFAULT);
        broken.values[0] = Some(79);
        broken.values[3] = Some(200); // would divide by zero
        broken.values[6] = Some(0); // would divide by zero
        assert_eq!(broken.ramp(), neutral);
    }

    #[test]
    fn a_preset_sets_all_channels_and_the_startup_flag() {
        let color = NvidiaColor::from(&adjustment(55, 70, 2.0));
        let expected = [102, 102, 102, 108, 108, 108, 200, 200, 200].map(Some);
        assert_eq!(color.values, expected);
        assert_eq!(color.gamma_set, Some(1));
    }

    #[test]
    fn registry_names_follow_nvidia() {
        assert_eq!(NvidiaColor::value_name(0), "3538946");
        assert_eq!(NvidiaColor::value_name(8), "3538954");
        assert_eq!(
            registry_device([1, 0xF000_002A, 3, 4]),
            r"Software\NVIDIA Corporation\Global\NVTweak\Devices\42-0\Color"
        );
    }

    #[test]
    fn vibrance_follows_the_drivers_range() {
        let range = Vibrance { level: 7, min: -10, max: 63, default: 0 };
        let at = |position| range.at(Percent::new(position).unwrap()).level;
        assert_eq!([at(0), at(25), at(50), at(100)], [-10, -5, 0, 63]);
        let nvidia = Vibrance { level: 50, min: 0, max: 100, default: 50 };
        for position in 0..=100 {
            assert_eq!(nvidia.at(Percent::new(position).unwrap()).level, i32::from(position));
        }
    }

    #[test]
    fn saved_colour_survives_a_file_with_missing_values() {
        let mut color = NvidiaColor::from(&adjustment(55, 70, 2.0));
        color.values[4] = None;
        color.gamma_set = None;
        let text = toml::to_string(&color).unwrap();
        assert_eq!(toml::from_str::<NvidiaColor>(&text).unwrap(), color);
    }
}
