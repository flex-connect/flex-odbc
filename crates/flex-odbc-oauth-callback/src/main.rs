//! The custom-scheme OAuth2 callback helper (ADR 0009 decision 12).
//!
//! The setup UI registers this executable as the `shell\open\command` of a
//! private-use scheme. The browser runs it with `--scheme <scheme> "<uri>"`;
//! it forwards the URI over `\\.\pipe\flex-odbc-oauth-<id>` and exits.
//!
//! It keeps the URI in memory only: it never writes, logs, or prints it, and
//! produces no stdout or stderr. A missing pipe (the host already timed out or
//! another application owns the callback) is a silent exit.

#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(windows)]
fn main() {
    // A panic must not print to stderr either.
    std::panic::set_hook(Box::new(|_| {}));

    let args: Vec<String> = std::env::args().collect();
    let mut scheme = None;
    let mut uri = None;
    let mut index = 1;
    while index < args.len() {
        if args[index] == "--scheme" && index + 1 < args.len() {
            scheme = Some(args[index + 1].clone());
            index += 2;
        } else {
            if uri.is_none() {
                uri = Some(args[index].clone());
            }
            index += 1;
        }
    }

    if let (Some(scheme), Some(uri)) = (scheme, uri) {
        forward(&scheme, &uri);
    }
}

#[cfg(not(windows))]
fn main() {}

/// The deterministic pipe name for a normalized scheme. The host computes the
/// same digest.
#[cfg(windows)]
fn pipe_name(scheme: &str) -> String {
    use sha2::{Digest, Sha256};

    let digest = Sha256::digest(scheme.to_ascii_lowercase().as_bytes());
    let mut id = String::with_capacity(digest.len() * 2);
    for byte in digest {
        id.push_str(&format!("{byte:02x}"));
    }
    format!(r"\\.\pipe\flex-odbc-oauth-{id}")
}

#[cfg(windows)]
fn forward(scheme: &str, uri: &str) {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;

    use windows_sys::Win32::Foundation::{
        CloseHandle, GENERIC_READ, GENERIC_WRITE, INVALID_HANDLE_VALUE,
    };
    use windows_sys::Win32::Storage::FileSystem::{
        CreateFileW, OPEN_EXISTING, ReadFile, WriteFile,
    };

    let name: Vec<u16> = OsStr::new(&pipe_name(scheme))
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    // SAFETY: `name` is NUL-terminated; the security attributes and template
    // are null; the open is synchronous.
    let handle = unsafe {
        CreateFileW(
            name.as_ptr(),
            GENERIC_READ | GENERIC_WRITE,
            0,
            std::ptr::null(),
            OPEN_EXISTING,
            0,
            std::ptr::null_mut(),
        )
    };
    if handle == INVALID_HANDLE_VALUE {
        return;
    }

    let mut message = uri.as_bytes().to_vec();
    message.push(b'\n');
    let mut written = 0u32;
    // SAFETY: `message` is readable for its length; the handle is open for
    // writing and the write is synchronous.
    let written_ok = unsafe {
        WriteFile(
            handle,
            message.as_ptr(),
            message.len() as u32,
            &mut written,
            std::ptr::null_mut(),
        )
    };
    if written_ok != 0 {
        // Wait for the host's reply so the client stays connected through the
        // host's image check and bounded read.
        let mut reply = [0u8; 8];
        let mut read = 0u32;
        // SAFETY: `reply` is writable for its length; the handle is open.
        unsafe {
            ReadFile(
                handle,
                reply.as_mut_ptr(),
                reply.len() as u32,
                &mut read,
                std::ptr::null_mut(),
            )
        };
    }
    // SAFETY: the handle came from CreateFileW and is closed once.
    unsafe { CloseHandle(handle) };
}
