//! NVAPI colour and vibrance, NVIDIA registry sync, focus events and autostart.
//! Windows only, so the crate is empty on other platforms.
#![cfg(windows)]

mod displays;
mod nvidia;

pub use nvidia::{NvidiaBackend, Report};
