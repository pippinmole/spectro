//! Finding the parts of Spectro that are already running.

use std::os::windows::io::{FromRawHandle as _, OwnedHandle};

use windows::{
    Win32::{
        Foundation::{ERROR_ALREADY_EXISTS, GetLastError},
        System::Threading::CreateMutexW,
        UI::WindowsAndMessaging::{
            FindWindowW, IsIconic, SW_RESTORE, SetForegroundWindow, ShowWindow,
        },
    },
    core::w,
};

/// Held by the tray for as long as it runs.
pub struct TrayClaim {
    _mutex: OwnedHandle,
}

/// Claims the right to be the tray, or returns `None` if there already is one.
pub fn claim_tray() -> Option<TrayClaim> {
    // SAFETY: the name is null-terminated, and default security is fine for a
    // mutex that only this user's session can see.
    let mutex = unsafe { CreateMutexW(None, false, w!(r"Local\spectro-tray")) }.ok()?;
    // SAFETY: reads a value of this thread, set by the call above.
    let taken = unsafe { GetLastError() } == ERROR_ALREADY_EXISTS;
    // SAFETY: the handle is new and valid, and nothing else owns it.
    let mutex = unsafe { OwnedHandle::from_raw_handle(mutex.0) };
    (!taken).then_some(TrayClaim { _mutex: mutex })
}

/// Brings an open settings window to the front. Returns whether there was one.
pub fn show_settings() -> bool {
    // GPUI's class name, so that a folder called Spectro is not taken for it.
    // SAFETY: both strings are null-terminated.
    let Ok(window) = (unsafe { FindWindowW(w!("Zed::Window"), w!("Spectro")) }) else {
        return false;
    };
    // SAFETY: these accept any window handle, even one that has since closed.
    unsafe {
        if IsIconic(window).as_bool() {
            let _ = ShowWindow(window, SW_RESTORE);
        }
        let _ = SetForegroundWindow(window);
    }
    true
}
