//! The tray icon, its menu, and the Windows events the tray process needs.

use std::{cell::RefCell, rc::Rc};

use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM},
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            Shell::{
                NIF_ICON, NIF_MESSAGE, NIF_SHOWTIP, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY,
                NIM_SETVERSION, NIN_SELECT, NOTIFYICON_VERSION_4, NOTIFYICONDATAW,
                Shell_NotifyIconW,
            },
            WindowsAndMessaging::{
                AppendMenuW, CreateIcon, CreatePopupMenu, CreateWindowExW, DefWindowProcW,
                DestroyMenu, DispatchMessageW, GetCursorPos, GetMessageW, HICON, MF_CHECKED,
                MF_SEPARATOR, MF_STRING, MSG, PBT_APMRESUMEAUTOMATIC, PostMessageW,
                PostQuitMessage, RegisterClassW, RegisterWindowMessageW, SetForegroundWindow,
                TPM_NONOTIFY, TPM_RETURNCMD, TPM_RIGHTBUTTON, TrackPopupMenu, WINDOW_EX_STYLE,
                WM_APP, WM_CONTEXTMENU, WM_DISPLAYCHANGE, WM_ENDSESSION, WM_NULL,
                WM_POWERBROADCAST, WNDCLASSW, WS_OVERLAPPED,
            },
        },
    },
    core::{HSTRING, PCWSTR, w},
};

const ICON_EVENT: u32 = WM_APP + 1;
const REFRESH: u32 = WM_APP + 2;
const QUIT: u32 = WM_APP + 3;

pub enum MenuRow {
    Item { text: String, ticked: bool },
    Separator,
}

/// What the tray shows and does. Every call is on the thread that called [`run`].
pub trait TrayHandler {
    fn tooltip(&self) -> String;
    fn menu(&self) -> Vec<MenuRow>;
    /// A row of the menu last returned was clicked.
    fn chosen(&self, row: usize);
    /// The icon itself was clicked.
    fn opened(&self);
    /// Monitors changed or the PC woke up, so colours may have been reset.
    fn displays_changed(&self);
    /// Windows is signing out. It may end the process once this returns.
    fn session_ending(&self);
}

thread_local! {
    static HANDLER: RefCell<Option<Rc<dyn TrayHandler>>> = const { RefCell::new(None) };
    static ICON: RefCell<Option<Icon>> = const { RefCell::new(None) };
}

struct Icon {
    image: HICON,
    /// Sent when Explorer restarts, which loses every icon.
    taskbar_created: u32,
}

/// The hidden window behind the icon.
pub struct Tray(HWND);

/// Lets another thread reach the tray.
#[derive(Clone, Copy)]
pub struct TrayRemote(isize);

impl TrayRemote {
    /// Asks for the tooltip again.
    pub fn refresh(self) {
        self.post(REFRESH);
    }

    /// Makes [`Tray::run`] return.
    pub fn quit(self) {
        self.post(QUIT);
    }

    fn post(self, message: u32) {
        let window = HWND(self.0 as *mut _);
        // SAFETY: posting is allowed from any thread, and fails harmlessly if the
        // window has gone.
        let _ = unsafe { PostMessageW(Some(window), message, WPARAM(0), LPARAM(0)) };
    }
}

impl Tray {
    pub fn new() -> windows::core::Result<Self> {
        let class = w!("SpectroTray");
        // SAFETY: with no name, this returns the module of this exe.
        let module = unsafe { GetModuleHandleW(None) }?;
        let description = WNDCLASSW {
            lpfnWndProc: Some(on_message),
            hInstance: module.into(),
            lpszClassName: class,
            ..Default::default()
        };
        // SAFETY: the struct is live and `on_message` has the right signature. If
        // this fails, so does creating the window.
        unsafe { RegisterClassW(&description) };
        // An ordinary window that is never shown: Windows does not send display and
        // power events to message-only windows.
        // SAFETY: the class was registered above with the same module.
        let window = unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                class,
                w!("Spectro tray"),
                WS_OVERLAPPED,
                0,
                0,
                0,
                0,
                None,
                None,
                Some(module.into()),
                None,
            )
        }?;
        let mask = [0_u8; SIZE * SIZE / 8];
        let pixels = mark();
        // SAFETY: both buffers hold SIZE x SIZE pixels, at 1 and 32 bits each, and
        // Windows copies them.
        let image = unsafe {
            CreateIcon(None, SIZE as i32, SIZE as i32, 1, 32, mask.as_ptr(), pixels.as_ptr())
        }?;
        // SAFETY: the name is null-terminated.
        let taskbar_created = unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) };
        ICON.set(Some(Icon { image, taskbar_created }));
        Ok(Self(window))
    }

    pub fn remote(&self) -> TrayRemote {
        TrayRemote(self.0.0 as isize)
    }

    /// Shows the icon and handles events until [`TrayRemote::quit`].
    pub fn run(self, handler: Rc<dyn TrayHandler>) {
        HANDLER.set(Some(handler));
        add_icon(self.0);
        let mut message = MSG::default();
        // SAFETY: `message` is live, and this thread owns the window. The result is
        // 0 on quit and -1 on failure.
        while unsafe { GetMessageW(&mut message, None, 0, 0) }.0 > 0 {
            // SAFETY: `message` was filled in by `GetMessageW`.
            unsafe { DispatchMessageW(&message) };
        }
        // SAFETY: the struct is live and names the icon added above.
        let _ = unsafe { Shell_NotifyIconW(NIM_DELETE, &icon_data(self.0)) };
        HANDLER.set(None);
    }
}

fn handler() -> Option<Rc<dyn TrayHandler>> {
    // Cloned out, because a handler can cause another message.
    HANDLER.with_borrow(Clone::clone)
}

fn icon_data(window: HWND) -> NOTIFYICONDATAW {
    let mut data = NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: window,
        uID: 1,
        uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP | NIF_SHOWTIP,
        uCallbackMessage: ICON_EVENT,
        hIcon: ICON.with_borrow(|icon| icon.as_ref().map(|icon| icon.image)).unwrap_or_default(),
        ..Default::default()
    };
    let tooltip = handler().map(|handler| handler.tooltip()).unwrap_or_default();
    // The last element stays zero, to end the text.
    let room = data.szTip.len() - 1;
    for (to, from) in data.szTip[..room].iter_mut().zip(tooltip.encode_utf16()) {
        *to = from;
    }
    data
}

fn add_icon(window: HWND) {
    let mut data = icon_data(window);
    // SAFETY: the struct is live, with its size in `cbSize`.
    let _ = unsafe { Shell_NotifyIconW(NIM_ADD, &data) };
    data.Anonymous.uVersion = NOTIFYICON_VERSION_4;
    // SAFETY: as above.
    let _ = unsafe { Shell_NotifyIconW(NIM_SETVERSION, &data) };
}

fn show_menu(window: HWND, handler: &dyn TrayHandler) {
    let rows = handler.menu();
    // SAFETY: takes no arguments.
    let Ok(menu) = (unsafe { CreatePopupMenu() }) else { return };
    for (index, row) in rows.iter().enumerate() {
        // SAFETY: the menu is live, and Windows copies the null-terminated text.
        let _ = unsafe {
            match row {
                MenuRow::Separator => AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null()),
                MenuRow::Item { text, ticked } => {
                    let tick = if *ticked { MF_CHECKED } else { MF_STRING };
                    // A single `&` would underline the next letter instead.
                    let text = HSTRING::from(text.replace('&', "&&"));
                    AppendMenuW(menu, MF_STRING | tick, index + 1, &text)
                }
            }
        };
    }
    let mut at = POINT::default();
    // SAFETY: `at` is live, and the menu and window belong to this thread. The
    // window must be in front, or the menu does not close on a click elsewhere, and
    // the empty message makes that work a second time:
    // <https://learn.microsoft.com/windows/win32/api/winuser/nf-winuser-trackpopupmenu>
    let picked = unsafe {
        let _ = GetCursorPos(&mut at);
        let _ = SetForegroundWindow(window);
        let flags = TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON;
        let picked = TrackPopupMenu(menu, flags, at.x, at.y, None, window, None);
        let _ = PostMessageW(Some(window), WM_NULL, WPARAM(0), LPARAM(0));
        let _ = DestroyMenu(menu);
        picked.0
    };
    // 0 means that the menu was closed without a choice.
    if let Some(row) = usize::try_from(picked).ok().and_then(|id| id.checked_sub(1)) {
        handler.chosen(row);
    }
}

unsafe extern "system" fn on_message(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if let Some(handler) = handler() {
        match message {
            // In version 4, the low word of `lparam` is the event.
            ICON_EVENT => match lparam.0 as u32 & 0xFFFF {
                WM_CONTEXTMENU => show_menu(window, &*handler),
                NIN_SELECT => handler.opened(),
                _ => {}
            },
            REFRESH => {
                // SAFETY: the struct is live, with its size in `cbSize`.
                let _ = unsafe { Shell_NotifyIconW(NIM_MODIFY, &icon_data(window)) };
            }
            WM_DISPLAYCHANGE => handler.displays_changed(),
            WM_POWERBROADCAST if wparam.0 as u32 == PBT_APMRESUMEAUTOMATIC => {
                handler.displays_changed();
            }
            // `wparam` is zero if signing out was cancelled.
            WM_ENDSESSION if wparam.0 != 0 => handler.session_ending(),
            _ if ICON.with_borrow(|i| i.as_ref().is_some_and(|i| i.taskbar_created == message)) => {
                add_icon(window);
            }
            _ => {}
        }
    }
    if message == QUIT {
        // SAFETY: only ends this thread's message loop.
        unsafe { PostQuitMessage(0) };
        return LRESULT(0);
    }
    // SAFETY: these are the arguments Windows passed in.
    unsafe { DefWindowProcW(window, message, wparam, lparam) }
}

const SIZE: usize = 32;

/// The app mark, a circle with its right half filled, as blue, green, red, alpha.
fn mark() -> Vec<u8> {
    const COLOUR: [u8; 3] = [0xEF, 0xAE, 0x82];
    let centre = (SIZE as f32 - 1.0) / 2.0;
    let mut pixels = Vec::with_capacity(SIZE * SIZE * 4);
    for y in 0..SIZE {
        for x in 0..SIZE {
            let (dx, dy) = (x as f32 - centre, y as f32 - centre);
            let distance = dx.hypot(dy);
            let disc = (14.5 - distance).clamp(0.0, 1.0);
            let hole = (11.5 - distance).clamp(0.0, 1.0) * (0.5 - dx).clamp(0.0, 1.0);
            pixels.extend(COLOUR);
            pixels.push(((disc - hole).max(0.0) * 255.0) as u8);
        }
    }
    pixels
}
