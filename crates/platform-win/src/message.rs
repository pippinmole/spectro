//! Messages for a process with no console.

use windows::{
    Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK, MessageBoxW},
    core::{HSTRING, w},
};

/// Shows an error box and waits until it is closed.
pub fn show_error(text: &str) {
    let text = HSTRING::from(text);
    // SAFETY: both strings end in a nul and outlive the call, and a message box
    // needs no owner window.
    unsafe { MessageBoxW(None, &text, w!("Spectro"), MB_OK | MB_ICONERROR) };
}
