//! NVAPI colour and vibrance, NVIDIA registry sync, the tray icon and the pipe
//! between the tray and the settings window.
//! Windows only, so the crate is empty on other platforms.
#![cfg(windows)]

mod displays;
mod instance;
mod message;
mod nvidia;
pub mod pipe;
mod tray;

pub use instance::{TrayClaim, claim_tray, show_settings};
pub use message::show_error;
pub use nvidia::{NvidiaBackend, Report};
pub use tray::{MenuRow, Tray, TrayHandler, TrayRemote};
