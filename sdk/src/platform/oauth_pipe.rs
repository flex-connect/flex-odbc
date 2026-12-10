//! The Windows named-pipe transport for the OAuth2 custom-scheme callback
//! (ADR 0009 decision 12).
//!
//! The host creates `\\.\pipe\<name>` as a single-instance, byte-mode,
//! overlapped server, verifies that the connecting client is the registered
//! helper image, reads one bounded newline-terminated message, replies, then
//! closes and deletes the pipe. [`forward`] is the client side: the staged
//! helper and the "stolen callback" test use it to write one message and wait
//! for the reply.

use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;

use windows_sys::Win32::Foundation::{
    CloseHandle, ERROR_IO_PENDING, ERROR_NO_DATA, ERROR_PIPE_CONNECTED, GENERIC_READ,
    GENERIC_WRITE, GetLastError, HANDLE, INVALID_HANDLE_VALUE, WAIT_OBJECT_0, WAIT_TIMEOUT,
};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, FILE_FLAG_OVERLAPPED, OPEN_EXISTING, PIPE_ACCESS_DUPLEX, ReadFile, WriteFile,
};
use windows_sys::Win32::System::IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED};
use windows_sys::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, GetNamedPipeClientProcessId,
    PIPE_READMODE_BYTE, PIPE_TYPE_BYTE, PIPE_WAIT,
};
use windows_sys::Win32::System::Threading::{
    CreateEventW, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
    ResetEvent, WaitForSingleObject,
};

use crate::odbc::auth::AuthError;

const SLICE_MS: u32 = 10;
const BUFFER_BYTES: u32 = 4096;
/// Largest callback message accepted.
const MAX_CALLBACK_BYTES: usize = 16 * 1024;

#[cfg(test)]
static ALLOW_UNVERIFIED_CLIENTS: AtomicBool = AtomicBool::new(false);

/// Test seam: accept a direct pipe client that is not the helper image. The
/// SDK-conformance tier drives the real helper binary and never enables this.
#[cfg(test)]
pub(crate) fn allow_unverified_clients(allow: bool) {
    ALLOW_UNVERIFIED_CLIENTS.store(allow, Ordering::SeqCst);
}

#[cfg(test)]
fn unverified_clients_allowed() -> bool {
    ALLOW_UNVERIFIED_CLIENTS.load(Ordering::SeqCst)
}

/// A created callback pipe and its serving thread.
///
/// The serving thread owns the pipe handle and its event: it closes both
/// exactly once when it exits, including on a panic. [`shutdown`] only signals
/// that thread and joins it, so it never touches a handle the worker closed.
///
/// [`shutdown`]: Server::shutdown
pub(crate) struct Server {
    stop: Arc<AtomicBool>,
    worker: Option<thread::JoinHandle<()>>,
    receiver: Receiver<Result<String, AuthError>>,
}

impl Server {
    /// Create the single-instance pipe and start its serving thread. A pipe
    /// that already exists (a concurrent connect on the same scheme) is
    /// `HY000`. `parse` validates the single accepted message and returns the
    /// value the caller waits for.
    pub(crate) fn create<F>(
        name: &str,
        expected_image: Option<&Path>,
        parse: F,
    ) -> Result<Self, AuthError>
    where
        F: Fn(&str) -> Result<String, AuthError> + Send + 'static,
    {
        let name = wide(name);
        // SAFETY: `name` is NUL-terminated; the security attributes are null,
        // which asks for the default DACL of the creating user.
        let handle = unsafe {
            CreateNamedPipeW(
                name.as_ptr(),
                PIPE_ACCESS_DUPLEX | FILE_FLAG_OVERLAPPED,
                PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT,
                1,
                BUFFER_BYTES,
                BUFFER_BYTES,
                0,
                std::ptr::null(),
            )
        };
        if handle == INVALID_HANDLE_VALUE {
            return Err(AuthError::protocol(format!(
                "the OAuth2 custom-scheme callback pipe could not be created: {}",
                std::io::Error::last_os_error()
            )));
        }

        // SAFETY: a manual-reset event with no name and default attributes.
        let event = unsafe { CreateEventW(std::ptr::null(), 1, 0, std::ptr::null()) };
        if event.is_null() {
            // SAFETY: the pipe handle was created above, no worker holds it,
            // and it is closed once here.
            unsafe { CloseHandle(handle) };
            return Err(AuthError::protocol(
                "the OAuth2 custom-scheme callback event could not be created",
            ));
        }

        let expected_image = expected_image.map(Path::to_path_buf);
        let stop = Arc::new(AtomicBool::new(false));
        let (sender, receiver) = mpsc::channel();
        let raw = handle as usize;
        let raw_event = event as usize;
        let worker = {
            let stop = Arc::clone(&stop);
            thread::Builder::new()
                .name("flex-odbc-oauth-scheme".to_owned())
                .spawn(move || serve(raw, raw_event, expected_image, stop, sender, parse))
                .map_err(|error| {
                    // SAFETY: the worker never ran, so neither handle is in
                    // use; both were created above and are closed once here.
                    unsafe {
                        CloseHandle(event);
                        CloseHandle(handle);
                    }
                    AuthError::protocol(format!(
                        "the OAuth2 custom-scheme callback worker could not start: {error}"
                    ))
                })?
        };
        Ok(Self {
            stop,
            worker: Some(worker),
            receiver,
        })
    }

    /// The one message the serving thread parsed, or the failure it reported.
    pub(crate) fn receiver(&self) -> &Receiver<Result<String, AuthError>> {
        &self.receiver
    }

    /// Signal the serving thread to stop and join it. Idempotent: a second
    /// call is a no-op. The worker closes the pipe and its event as it exits;
    /// it polls the stop flag at `SLICE_MS`, so the join returns promptly.
    pub(crate) fn shutdown(&mut self) {
        if self.worker.is_none() {
            return;
        }
        self.stop.store(true, Ordering::SeqCst);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.shutdown();
    }
}

/// Open the callback pipe and forward one newline-terminated message, waiting
/// for the host's reply. `false` when the pipe is missing or closed.
pub(crate) fn forward(name: &str, message: &str) -> bool {
    let name = wide(name);
    // SAFETY: `name` is NUL-terminated; the security attributes and template
    // are null; no overlapped I/O is used.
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
        return false;
    }
    let mut message = message.as_bytes().to_vec();
    message.push(b'\n');
    let mut written = 0u32;
    // SAFETY: `message` is readable for its length; the handle is open for
    // writing and the write is synchronous.
    let ok = unsafe {
        WriteFile(
            handle,
            message.as_ptr(),
            message.len() as u32,
            &mut written,
            std::ptr::null_mut(),
        )
    };
    if ok != 0 {
        // Stay connected through the host's image check and bounded read; the
        // reply ends the exchange.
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
            );
        }
    }
    // SAFETY: the handle came from CreateFileW and is closed once.
    unsafe { CloseHandle(handle) };
    ok != 0
}

fn wide(text: &str) -> Vec<u16> {
    OsStr::new(text)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

/// The serving thread's exclusive ownership of the callback pipe and its
/// event. Dropping it closes both exactly once, on the worker's only exit.
struct OwnedHandles {
    pipe: HANDLE,
    event: HANDLE,
}

impl Drop for OwnedHandles {
    fn drop(&mut self) {
        // SAFETY: both handles were created in `Server::create`, only this
        // guard uses them from here on, and this is their only close. Closing
        // the pipe also releases a client blocked in a read or write.
        unsafe {
            DisconnectNamedPipe(self.pipe);
            CloseHandle(self.event);
            CloseHandle(self.pipe);
        }
    }
}

fn serve<F>(
    raw: usize,
    raw_event: usize,
    expected_image: Option<PathBuf>,
    stop: Arc<AtomicBool>,
    sender: Sender<Result<String, AuthError>>,
    parse: F,
) where
    F: Fn(&str) -> Result<String, AuthError>,
{
    let handle = raw as HANDLE;
    let event = raw_event as HANDLE;
    let _handles = OwnedHandles {
        pipe: handle,
        event,
    };

    let outcome = loop {
        if stop.load(Ordering::SeqCst) {
            break None;
        }
        match connect(handle, event, &stop) {
            Wait::Done => {}
            Wait::Stopped => break None,
            Wait::Failed(code) => {
                break Some(Err(AuthError::protocol(format!(
                    "the OAuth2 custom-scheme callback pipe could not accept a client ({code})"
                ))));
            }
        }
        if !verify_client(handle, expected_image.as_deref()) {
            // Another application's process: refuse it and keep waiting for
            // the registered helper.
            // SAFETY: the handle is connected and owned by the worker's
            // `OwnedHandles` guard, which closes it on exit.
            unsafe { DisconnectNamedPipe(handle) };
            continue;
        }
        match read_message(handle, event, &stop) {
            Some(Ok(message)) => {
                let result = parse(&message);
                let success = result.is_ok();
                write_reply(handle, event, if success { b"OK\n" } else { b"ERR\n" });
                break Some(result);
            }
            Some(Err(error)) => break Some(Err(error)),
            None => break None,
        }
    };

    if let Some(outcome) = outcome {
        let _ = sender.send(outcome);
    }
}

enum Wait {
    Done,
    Stopped,
    Failed(u32),
}

fn connect(handle: HANDLE, event: HANDLE, stop: &AtomicBool) -> Wait {
    // SAFETY: a zeroed OVERLAPPED is valid; the event is a live manual-reset
    // event owned by the worker's `OwnedHandles` guard.
    let mut overlapped: OVERLAPPED = unsafe { std::mem::zeroed() };
    overlapped.hEvent = event;
    // SAFETY: the event is a live manual-reset event.
    unsafe { ResetEvent(event) };
    // SAFETY: the pipe handle is a live overlapped server instance and
    // `overlapped` is writable.
    let ok = unsafe { ConnectNamedPipe(handle, &mut overlapped) };
    if ok != 0 {
        return Wait::Done;
    }
    // SAFETY: GetLastError has no preconditions.
    match unsafe { GetLastError() } {
        ERROR_PIPE_CONNECTED => Wait::Done,
        ERROR_NO_DATA => Wait::Done,
        ERROR_IO_PENDING => wait_overlapped(handle, &overlapped, event, stop),
        code => Wait::Failed(code),
    }
}

fn wait_overlapped(
    handle: HANDLE,
    overlapped: &OVERLAPPED,
    event: HANDLE,
    stop: &AtomicBool,
) -> Wait {
    loop {
        if stop.load(Ordering::SeqCst) {
            // SAFETY: the overlapped operation belongs to this handle.
            unsafe { CancelIoEx(handle, overlapped) };
            return Wait::Stopped;
        }
        // SAFETY: `event` is a live event handle.
        match unsafe { WaitForSingleObject(event, SLICE_MS) } {
            WAIT_OBJECT_0 => {
                let mut transferred = 0u32;
                // SAFETY: the operation completed; `overlapped` is valid.
                let ok = unsafe { GetOverlappedResult(handle, overlapped, &mut transferred, 0) };
                // SAFETY: GetLastError has no preconditions.
                return if ok != 0 {
                    Wait::Done
                } else {
                    // SAFETY: GetLastError has no preconditions.
                    Wait::Failed(unsafe { GetLastError() })
                };
            }
            WAIT_TIMEOUT => continue,
            code => return Wait::Failed(code),
        }
    }
}

fn verify_client(handle: HANDLE, expected: Option<&Path>) -> bool {
    #[cfg(test)]
    {
        if unverified_clients_allowed() {
            return true;
        }
    }
    let Some(expected) = expected else {
        return false;
    };
    let mut pid = 0u32;
    // SAFETY: the handle is a connected server instance and `pid` is writable.
    if unsafe { GetNamedPipeClientProcessId(handle, &mut pid) } == 0 {
        return false;
    }
    // SAFETY: `pid` names a client of this pipe; the access mask only asks for
    // the image name.
    let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if process.is_null() {
        return false;
    }
    let mut buffer = vec![0u16; 1024];
    let mut size = buffer.len() as u32;
    // SAFETY: `buffer` is writable for `size` UTF-16 units.
    let ok = unsafe { QueryFullProcessImageNameW(process, 0, buffer.as_mut_ptr(), &mut size) };
    // SAFETY: the process handle came from OpenProcess and is closed once.
    unsafe { CloseHandle(process) };
    if ok == 0 {
        return false;
    }
    let image = String::from_utf16_lossy(&buffer[..size as usize]);
    image.eq_ignore_ascii_case(&expected.to_string_lossy())
}

fn read_message(
    handle: HANDLE,
    event: HANDLE,
    stop: &AtomicBool,
) -> Option<Result<String, AuthError>> {
    let mut message = Vec::new();
    let mut buffer = [0u8; 1024];
    loop {
        // SAFETY: a zeroed OVERLAPPED is valid.
        let mut overlapped: OVERLAPPED = unsafe { std::mem::zeroed() };
        overlapped.hEvent = event;
        // SAFETY: the event is live.
        unsafe { ResetEvent(event) };
        let mut read = 0u32;
        // SAFETY: `buffer` is writable for its length; the handle is a live
        // overlapped server instance.
        let ok = unsafe {
            ReadFile(
                handle,
                buffer.as_mut_ptr(),
                buffer.len() as u32,
                &mut read,
                &mut overlapped,
            )
        };
        let read = if ok != 0 {
            read
        } else {
            // SAFETY: GetLastError has no preconditions.
            match unsafe { GetLastError() } {
                ERROR_IO_PENDING => match wait_overlapped(handle, &overlapped, event, stop) {
                    Wait::Done => {
                        let mut transferred = 0u32;
                        // SAFETY: the operation completed.
                        unsafe { GetOverlappedResult(handle, &overlapped, &mut transferred, 0) };
                        transferred
                    }
                    Wait::Stopped => return None,
                    Wait::Failed(_) => {
                        return Some(Err(AuthError::protocol(
                            "the OAuth2 custom-scheme callback could not be read",
                        )));
                    }
                },
                _ => {
                    return Some(Err(AuthError::protocol(
                        "the OAuth2 custom-scheme callback could not be read",
                    )));
                }
            }
        };
        if read == 0 {
            return Some(Err(AuthError::protocol(
                "the OAuth2 custom-scheme callback message was empty",
            )));
        }
        message.extend_from_slice(&buffer[..read as usize]);
        if message.len() > MAX_CALLBACK_BYTES {
            return Some(Err(AuthError::protocol(
                "the OAuth2 custom-scheme callback message was too large",
            )));
        }
        if let Some(index) = message.iter().position(|byte| *byte == b'\n') {
            message.truncate(index);
            return Some(String::from_utf8(message).map_err(|_| {
                AuthError::protocol("the OAuth2 custom-scheme callback was not valid UTF-8")
            }));
        }
    }
}

fn write_reply(handle: HANDLE, event: HANDLE, bytes: &[u8]) {
    // SAFETY: a zeroed OVERLAPPED is valid.
    let mut overlapped: OVERLAPPED = unsafe { std::mem::zeroed() };
    overlapped.hEvent = event;
    // SAFETY: the event is live.
    unsafe { ResetEvent(event) };
    let mut written = 0u32;
    // SAFETY: `bytes` is readable for its length; the handle is a live
    // overlapped server instance.
    let ok = unsafe {
        WriteFile(
            handle,
            bytes.as_ptr(),
            bytes.len() as u32,
            &mut written,
            &mut overlapped,
        )
    };
    if ok == 0 {
        // SAFETY: GetLastError has no preconditions.
        if unsafe { GetLastError() } == ERROR_IO_PENDING {
            let mut transferred = 0u32;
            // SAFETY: the operation is pending on this handle; waiting for
            // completion is bounded by the client.
            unsafe { GetOverlappedResult(handle, &overlapped, &mut transferred, 1) };
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    /// Accept direct pipe clients for the duration of one test.
    struct Bypass;

    impl Bypass {
        fn new() -> Self {
            allow_unverified_clients(true);
            Self
        }
    }

    impl Drop for Bypass {
        fn drop(&mut self) {
            allow_unverified_clients(false);
        }
    }

    #[test]
    fn a_client_blocked_writing_an_oversized_message_is_released_on_worker_exit() {
        let _bypass = Bypass::new();
        let name = format!(r"\\.\pipe\flex-odbc-oauth-pipe-test-{}", std::process::id());
        let mut server = Server::create(&name, None, |_| Ok("unused".to_owned())).expect("server");

        let (sender, receiver) = mpsc::channel();
        let client_name = name.clone();
        let client = thread::spawn(move || {
            let message = "a".repeat(MAX_CALLBACK_BYTES * 4);
            let _ = sender.send(forward(&client_name, &message));
        });

        // The worker reports the oversized message and exits on its own; its
        // exit must close the pipe, which releases the client still blocked
        // in `WriteFile` above.
        let outcome = server
            .receiver()
            .recv_timeout(Duration::from_secs(10))
            .expect("the worker reports the oversized message");
        assert!(outcome.is_err(), "an oversized message is rejected");
        receiver
            .recv_timeout(Duration::from_secs(10))
            .expect("the worker's exit releases the blocked client");

        server.shutdown();
        let _ = client.join();
    }
}
