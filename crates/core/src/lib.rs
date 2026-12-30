//! Preset model, config, ramp maths, switching state machine and the
//! `DisplayBackend` trait. Platform-independent.

mod adjustment;
mod backend;
mod config;
mod engine;
pub mod ipc;
mod mock;
mod nvidia;
mod recorded;
mod switcher;

pub use adjustment::{Adjustment, Gamma, OutOfRange, Percent};
pub use backend::{
    Applied, BackendError, Display, DisplayBackend, DisplayId, DisplayState, DisplayTarget,
};
pub use config::{Config, ConfigError, Game, Preset, Settings, Theme};
pub use engine::{Engine, Problem, Status};
pub use mock::MockBackend;
pub use nvidia::{NvidiaColor, RAMP_SIZE, Ramp, Stored, Vibrance, registry_device};
pub use recorded::Recorded;
pub use switcher::{Choice, Origin, Reason, Switcher, Target, UnknownPreset};
