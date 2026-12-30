//! Preset model, config, ramp maths, switching state machine and the
//! `DisplayBackend` trait. Platform-independent.

mod adjustment;
mod backend;
mod config;
mod mock;
mod nvidia;
mod switcher;

pub use adjustment::{Adjustment, Gamma, OutOfRange, Percent};
pub use backend::{
    Applied, BackendError, Display, DisplayBackend, DisplayId, DisplayState, DisplayTarget,
};
pub use config::{Config, ConfigError, Game, Preset, Settings};
pub use mock::MockBackend;
pub use nvidia::{NvidiaColor, RAMP_SIZE, Ramp, Stored, Vibrance, registry_device};
pub use switcher::{Choice, Reason, Switcher, Target, UnknownPreset};
