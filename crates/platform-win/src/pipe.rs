//! The named pipe between the settings window and the tray. Only the current
//! user, on this PC, can open it.

use std::{
    ffi::c_void,
    fs::{File, OpenOptions},
    io,
    os::windows::{fs::OpenOptionsExt as _, io::FromRawHandle as _},
};

use windows::{
    Win32::{
        Foundation::{CloseHandle, ERROR_PIPE_CONNECTED, HANDLE, HLOCAL, LocalFree},
        Security::{
            Authorization::{
                ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW,
                SDDL_REVISION_1,
            },
            GetTokenInformation, PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES, TOKEN_QUERY,
            TOKEN_USER, TokenUser,
        },
        Storage::FileSystem::{
            FILE_FLAG_FIRST_PIPE_INSTANCE, FILE_FLAGS_AND_ATTRIBUTES, PIPE_ACCESS_DUPLEX,
            SECURITY_IDENTIFICATION,
        },
        System::{
            Pipes::{
                ConnectNamedPipe, CreateNamedPipeW, PIPE_READMODE_BYTE, PIPE_REJECT_REMOTE_CLIENTS,
                PIPE_TYPE_BYTE, PIPE_UNLIMITED_INSTANCES, PIPE_WAIT,
            },
            Threading::{GetCurrentProcess, OpenProcessToken},
        },
    },
    core::{HSTRING, PWSTR},
};

const BUFFER: u32 = 64 * 1024;

pub struct Listener {
    user: String,
    /// Created ahead, so that there is always a pipe for the next window to open.
    next: Option<File>,
}

impl Listener {
    pub fn new() -> io::Result<Self> {
        let user = user()?;
        // Fails if anyone else already has a pipe with this name.
        let next = Some(create(&user, FILE_FLAG_FIRST_PIPE_INSTANCE)?);
        Ok(Self { user, next })
    }

    /// Waits for a settings window.
    pub fn accept(&mut self) -> io::Result<File> {
        let pipe = match self.next.take() {
            Some(pipe) => pipe,
            None => create(&self.user, FILE_FLAGS_AND_ATTRIBUTES(0))?,
        };
        // SAFETY: the handle is a live pipe that `pipe` owns, opened without
        // overlapped I/O, so no structure is needed.
        match unsafe { ConnectNamedPipe(raw(&pipe), None) } {
            // It connected between the pipe being created and this call.
            Err(e) if e.code() != ERROR_PIPE_CONNECTED.to_hresult() => return Err(e.into()),
            _ => {}
        }
        self.next = create(&self.user, FILE_FLAGS_AND_ATTRIBUTES(0)).ok();
        Ok(pipe)
    }
}

/// Connects to the tray. Fails at once if it is not running.
pub fn connect() -> io::Result<File> {
    OpenOptions::new()
        .read(true)
        .write(true)
        // Whoever is at the other end may see who we are, but not act as us.
        .security_qos_flags(SECURITY_IDENTIFICATION.0)
        .open(name(&user()?))
}

fn raw(file: &File) -> HANDLE {
    use std::os::windows::io::AsRawHandle as _;
    HANDLE(file.as_raw_handle())
}

fn name(user: &str) -> String {
    // Tests must not meet a Spectro that is running.
    let test = if cfg!(test) { "test-" } else { "" };
    format!(r"\\.\pipe\spectro-{test}{user}")
}

fn create(user: &str, first: FILE_FLAGS_AND_ATTRIBUTES) -> io::Result<File> {
    // Full access for this user, and nobody else.
    let rules = HSTRING::from(format!("D:P(A;;GA;;;{user})"));
    let mut descriptor = PSECURITY_DESCRIPTOR::default();
    // SAFETY: the text is null-terminated and `descriptor` is a live pointer that
    // Windows fills in. It is freed below.
    unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            &rules,
            SDDL_REVISION_1,
            &mut descriptor,
            None,
        )
    }?;
    let security = SECURITY_ATTRIBUTES {
        nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: descriptor.0,
        bInheritHandle: false.into(),
    };
    // SAFETY: the name is null-terminated, and `security` and the descriptor it
    // points to live until after the call.
    let handle = unsafe {
        CreateNamedPipeW(
            &HSTRING::from(name(user)),
            PIPE_ACCESS_DUPLEX | first,
            PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
            PIPE_UNLIMITED_INSTANCES,
            BUFFER,
            BUFFER,
            0,
            Some(&security),
        )
    };
    let error = io::Error::last_os_error();
    // SAFETY: Windows allocated the descriptor with `LocalAlloc`, and nothing
    // uses it any more.
    unsafe { LocalFree(Some(HLOCAL(descriptor.0))) };
    if handle.is_invalid() {
        return Err(error);
    }
    // SAFETY: the handle is new and valid, and nothing else owns it.
    Ok(unsafe { File::from_raw_handle(handle.0) })
}

/// The current user's security ID as text, such as `S-1-5-21-…`.
fn user() -> io::Result<String> {
    let mut token = HANDLE::default();
    // SAFETY: the process handle is always valid, and `token` is live.
    unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) }?;
    // A user and the longest ID need 84 bytes. `u64` aligns the struct.
    let mut buffer = [0_u64; 32];
    let mut length = 0;
    // SAFETY: the pointer and size describe `buffer`, which is live.
    let read = unsafe {
        GetTokenInformation(
            token,
            TokenUser,
            Some(buffer.as_mut_ptr().cast::<c_void>()),
            size_of_val(&buffer) as u32,
            &mut length,
        )
    };
    // SAFETY: the token was opened above and is not used again.
    let _ = unsafe { CloseHandle(token) };
    read?;
    // SAFETY: Windows wrote a `TOKEN_USER` at the start of the aligned buffer.
    let sid = unsafe { (*buffer.as_ptr().cast::<TOKEN_USER>()).User.Sid };
    let mut text = PWSTR::null();
    // SAFETY: `sid` points into `buffer`, which is live, and `text` is filled in.
    unsafe { ConvertSidToStringSidW(sid, &mut text) }?;
    // SAFETY: the call above returned a null-terminated string.
    let user = unsafe { text.to_string() };
    // SAFETY: Windows allocated the string with `LocalAlloc`, and it was copied.
    unsafe { LocalFree(Some(HLOCAL(text.0.cast()))) };
    user.map_err(io::Error::other)
}

#[cfg(test)]
mod tests {
    use std::{
        io::{BufRead as _, BufReader, Write as _},
        thread,
    };

    use super::*;

    #[test]
    fn two_windows_can_talk_to_the_tray() {
        let mut listener = Listener::new().unwrap();
        assert!(Listener::new().is_err(), "only one tray may listen");
        let server = thread::spawn(move || {
            let mut open = Vec::new();
            for _ in 0..2 {
                let mut pipe = BufReader::new(listener.accept().unwrap());
                let mut line = String::new();
                pipe.read_line(&mut line).unwrap();
                pipe.get_mut().write_all(line.to_uppercase().as_bytes()).unwrap();
                open.push(pipe);
            }
            // The windows hang up first, which reads as the end of the file.
            open.iter_mut().map(|pipe| pipe.read_line(&mut String::new()).unwrap()).sum::<usize>()
        });
        let mut windows = Vec::new();
        for text in ["one\n", "two\n"] {
            let mut pipe = BufReader::new(connect().unwrap());
            pipe.get_mut().write_all(text.as_bytes()).unwrap();
            let mut line = String::new();
            pipe.read_line(&mut line).unwrap();
            assert_eq!(line, text.to_uppercase());
            windows.push(pipe);
        }
        drop(windows);
        assert_eq!(server.join().unwrap(), 0);
    }
}
