//! Platform helpers.
//!
//! Windows specifics are isolated here so a Unix implementation can replace
//! them later without touching the ODBC layer.

use std::path::{Path, PathBuf};

use crate::error::PlatformError;

/// Blocking WinHTTP requests used by the OAuth2 HTTP client.
#[cfg(windows)]
pub(crate) mod winhttp;

/// The launch-path access-control check.
#[cfg(windows)]
pub(crate) mod security;

/// The protected OAuth2 token cache: a per-user DPAPI file store under
/// `%LOCALAPPDATA%\flex-odbc\oauth2-token-cache\` (ADR 0009 decision 6).
///
/// One file per partition key named `<lowercase hex of the 32-byte key>.bin`.
/// `CryptProtectData`/`CryptUnprotectData` use user scope, a fixed
/// non-empty application entropy blob for both phases, and
/// `CRYPTPROTECT_UI_FORBIDDEN`. Every failure is a miss or a no-op, never an
/// error or a panic: persistence must not fail a connect.
#[cfg(windows)]
pub(crate) mod token_store;

/// Windows registry access used by configuration discovery.
///
/// All Win32 registry FFI lives here so `config.rs` stays discovery, precedence,
/// and parsing. Production uses `LocalMachine` for the driver key and
/// `CurrentUser`/`LocalMachine` for user/system ODBC.INI; tests inject
/// `CurrentUser` with a throwaway key.
#[cfg(windows)]
pub mod registry;

#[cfg_attr(windows, path = "platform/windows.rs")]
#[cfg_attr(not(windows), path = "platform/fallback.rs")]
mod imp;

use imp::split_command_line;
pub use imp::{
    Job, current_module_dir, current_thread_id, decode_ansi, decode_ansi_strict, encode_ansi,
    host_stderr_mirror, is_ansi_lead_byte, keep_child_on_host_exit, open_browser, spawn_child,
};
#[cfg(windows)]
pub(crate) use imp::{PinSite, device_prompt, handle_sha256, pin_module};
#[cfg(all(windows, test))]
pub(crate) use imp::{decode_code_page_strict, pinned_sites};

/// A launched child with its stdin write end and its captured stderr read end.
///
/// Stdout stays inherited; the host writes the launch material to `stdin` and
/// drains `stderr` through the launch capture (ADR 0032 decision 1).
pub struct SpawnedChild {
    pub child: std::process::Child,
    pub stdin: std::process::ChildStdin,
    pub stderr: std::process::ChildStderr,
}

/// The exit status of a child that has already exited, without terminating it.
///
/// Returns `None` while the child is still running or when no status is
/// available. Capture it once when both the exited state and the exit code
/// come from one observation, so a child exiting between two probes never
/// loses its code.
pub fn child_exit_status(child: &mut std::process::Child) -> Option<std::process::ExitStatus> {
    match child.try_wait() {
        Ok(Some(status)) => Some(status),
        Ok(None) | Err(_) => None,
    }
}

/// The exit code of a child that has already exited, without terminating it.
///
/// Returns `None` while the child is still running or when no status is
/// available. On Windows an exception termination surfaces as a negative `i32`.
pub fn child_exit_code(child: &mut std::process::Child) -> Option<i32> {
    child_exit_status(child).and_then(|status| status.code())
}

/// A parsed command line: the program plus its arguments.
///
/// A full command line, so passing it straight to `Command::new` would fail
/// for anything with arguments or a quoted path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandSpec {
    pub program: PathBuf,
    pub args: Vec<String>,
}

impl CommandSpec {
    /// Parse a command line whose program must be an absolute path.
    ///
    /// No shell, no `PATH` lookup, and no current-directory fallback.
    pub fn parse_absolute(raw: &str) -> Result<Self, PlatformError> {
        if raw.trim().is_empty() {
            return Err(PlatformError::CommandLine(
                "the command line is empty".to_owned(),
            ));
        }

        let mut tokens = split_command_line(raw)?;
        if tokens.is_empty() {
            return Err(PlatformError::CommandLine(
                "the command line is empty".to_owned(),
            ));
        }

        let program = tokens.remove(0);
        if program.trim().is_empty() {
            return Err(PlatformError::CommandLine(
                "the command line has no program".to_owned(),
            ));
        }

        let candidate = Path::new(&program);
        if !candidate.is_absolute() {
            return Err(PlatformError::ProgramNotAbsolute { program });
        }
        if !candidate.is_file() {
            return Err(PlatformError::ProgramNotFound {
                tried: vec![candidate.to_path_buf()],
            });
        }

        Ok(Self {
            program: candidate.to_path_buf(),
            args: tokens,
        })
    }
}
/// Terminate and reap a launched child. Idempotent; every error is swallowed.
pub fn terminate_child(child: &mut std::process::Child) {
    drop(child.kill());
    drop(child.wait());
}

/// Whether a launched child has exited, reaping it when it has.
pub fn child_exited(child: &mut std::process::Child) -> bool {
    child_exit_status(child).is_some()
}

/// Stream the file at `path` through SHA-256 and return the 32-byte digest.
///
/// On Windows the launch-path checks hash the held handle (`handle_sha256`)
/// instead of reopening the path (ADR 0042 decision 4); this helper remains
/// for non-Windows builds and tests.
#[cfg(any(not(windows), test))]
pub(crate) fn file_sha256(path: &Path) -> std::io::Result<[u8; 32]> {
    use sha2::{Digest, Sha256};
    use std::io::Read;

    let mut file = std::fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buffer = [0_u8; 64 * 1024];
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    let digest = hasher.finalize();
    let mut out = [0_u8; 32];
    out.copy_from_slice(&digest);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The environment variable naming the probe child's output file.
    #[cfg(windows)]
    const PROBE_ENV: &str = "FLEX_ODBC_SPAWN_CHILD_PROBE";

    /// An `#[ignore]` helper that runs as a launched child and records what the
    /// parent's spawn handed it: the current directory, its argument vector, and
    /// the identity of its three standard handles.
    #[cfg(windows)]
    #[test]
    #[ignore = "spawned as a probe child by the spawn_child tests"]
    fn spawn_child_probe() {
        use std::os::windows::io::AsRawHandle;

        let Some(path) = std::env::var_os(PROBE_ENV) else {
            return;
        };
        let mut output = String::new();
        if let Ok(cwd) = std::env::current_dir() {
            output.push_str(&format!("cwd={}\n", cwd.display()));
        }
        // Read the piped stdin to EOF so a spawn test can prove the host's
        // write end accepts a payload and closes.
        let mut stdin_bytes = Vec::new();
        drop(std::io::Read::read_to_end(
            &mut std::io::stdin(),
            &mut stdin_bytes,
        ));
        output.push_str(&format!("stdin_bytes={}\n", stdin_bytes.len()));
        output.push_str(&format!("console_window={}\n", console_window() as isize));
        for arg in std::env::args_os() {
            output.push_str(&format!("arg={}\n", arg.to_string_lossy()));
        }
        for (name, handle) in [
            ("stdin", std::io::stdin().as_raw_handle()),
            ("stdout", std::io::stdout().as_raw_handle()),
            ("stderr", std::io::stderr().as_raw_handle()),
        ] {
            output.push_str(&format!("{name}={}\n", handle as isize));
            output.push_str(&format!("{name}_type={}\n", file_type(handle)));
            output.push_str(&format!(
                "{name}_id={}\n",
                file_identity(handle).unwrap_or_else(|| "none".to_owned())
            ));
        }
        std::fs::write(path, output).expect("write the probe output");
    }

    /// A handle's file identity as `serial-high-low`, or `None` when the
    /// handle is not a disk file.
    ///
    /// `GetFileInformationByHandle` issues a volume query that blocks when the
    /// handle is a pipe whose peer never answers it (a test runner's inherited
    /// standard input, for example), so only a disk handle is queried: a
    /// non-disk handle has no file identity to report.
    #[cfg(windows)]
    fn file_identity(handle: std::os::windows::io::RawHandle) -> Option<String> {
        use windows_sys::Win32::Foundation::HANDLE;
        use windows_sys::Win32::Storage::FileSystem::{
            BY_HANDLE_FILE_INFORMATION, FILE_TYPE_DISK, GetFileInformationByHandle,
        };

        if file_type(handle) != FILE_TYPE_DISK {
            return None;
        }
        // SAFETY: a zeroed information structure is valid before the call.
        let mut info: BY_HANDLE_FILE_INFORMATION = unsafe { std::mem::zeroed() };
        // SAFETY: `handle` is live and `info` is writable.
        let ok = unsafe { GetFileInformationByHandle(handle as HANDLE, &mut info) };
        (ok != 0).then(|| {
            format!(
                "{}-{}-{}",
                info.dwVolumeSerialNumber, info.nFileIndexHigh, info.nFileIndexLow
            )
        })
    }

    #[cfg(windows)]
    fn file_type(handle: std::os::windows::io::RawHandle) -> u32 {
        use windows_sys::Win32::Foundation::HANDLE;
        use windows_sys::Win32::Storage::FileSystem::GetFileType;

        // SAFETY: `handle` is live; GetFileType only inspects it.
        unsafe { GetFileType(handle as HANDLE) }
    }

    /// The console window attached to this process, or null when it has none.
    #[cfg(windows)]
    fn console_window() -> *mut core::ffi::c_void {
        unsafe extern "system" {
            fn GetConsoleWindow() -> *mut core::ffi::c_void;
        }
        // SAFETY: GetConsoleWindow has no preconditions.
        unsafe { GetConsoleWindow() }
    }

    /// The recorded probe output.
    #[cfg(windows)]
    struct Probe {
        cwd: Option<PathBuf>,
        args: Vec<String>,
        values: Vec<(String, String)>,
    }

    #[cfg(windows)]
    impl Probe {
        fn value(&self, name: &str) -> Option<&str> {
            self.values
                .iter()
                .find_map(|(key, value)| (key == name).then_some(value.as_str()))
        }
    }

    #[cfg(windows)]
    fn read_probe(path: &Path) -> Probe {
        let text = std::fs::read_to_string(path).expect("the probe wrote its output");
        let mut probe = Probe {
            cwd: None,
            args: Vec::new(),
            values: Vec::new(),
        };
        for line in text.lines() {
            if let Some(value) = line.strip_prefix("cwd=") {
                probe.cwd = Some(PathBuf::from(value));
            } else if let Some(value) = line.strip_prefix("arg=") {
                probe.args.push(value.to_owned());
            } else if let Some((key, value)) = line.split_once('=') {
                probe.values.push((key.to_owned(), value.to_owned()));
            }
        }
        probe
    }

    /// Copy the test executable into `dir` and spawn it with `tail` appended
    /// verbatim. The caller owns the stdin write end and waits for the child.
    #[cfg(windows)]
    fn spawn_probe(dir: &Path, tail: &str) -> super::SpawnedChild {
        let program = dir.join("probe.exe");
        std::fs::copy(
            std::env::current_exe().expect("current executable"),
            &program,
        )
        .expect("copy the test executable");
        let output = dir.join("probe-output.txt");

        // SAFETY: the crate's tests run with `--test-threads=1`. The child
        // inherits a copy of the environment at creation, so the variable is
        // removed again immediately.
        unsafe { std::env::set_var(PROBE_ENV, &output) };
        let spawned = spawn_child(&program, Some(tail)).expect("spawn the probe");
        // SAFETY: as above.
        unsafe { std::env::remove_var(PROBE_ENV) };
        spawned
    }

    /// How long a probe child may run before the parent stops waiting for it.
    #[cfg(windows)]
    const PROBE_EXIT_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(10);

    /// Wait for `child` to exit, at most `timeout`, polling every 10 ms.
    ///
    /// A child that never exits returns `false` so the caller can kill it and
    /// fail the test that spawned it instead of hanging the whole suite.
    #[cfg(windows)]
    fn wait_for_exit(child: &mut std::process::Child, timeout: std::time::Duration) -> bool {
        let deadline = std::time::Instant::now() + timeout;
        loop {
            match child.try_wait() {
                Ok(Some(_)) => return true,
                Ok(None) => {}
                // A wait failure is reported by the caller's `wait`.
                Err(_) => return true,
            }
            if std::time::Instant::now() >= deadline {
                return false;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    }

    /// Run the probe and return what it recorded.
    #[cfg(windows)]
    fn run_probe(dir: &Path, tail: &str) -> Probe {
        let mut spawned = spawn_probe(dir, tail);
        // Closing the write end gives the probe EOF on its piped stdin.
        drop(spawned.stdin);
        wait_for_probe(&mut spawned.child);
        read_probe(&dir.join("probe-output.txt"))
    }

    /// Wait for a probe child under [`PROBE_EXIT_TIMEOUT`] and assert it
    /// exited successfully. A wedged child is killed and the failure names the
    /// test that spawned it.
    #[cfg(windows)]
    fn wait_for_probe(child: &mut std::process::Child) {
        if !wait_for_exit(child, PROBE_EXIT_TIMEOUT) {
            terminate_child(child);
            panic!("the spawn probe child did not exit within {PROBE_EXIT_TIMEOUT:?}");
        }
        let status = child.wait().expect("wait for the probe");
        assert!(status.success(), "the probe exited with {status:?}");
    }

    #[cfg(windows)]
    #[test]
    fn spawn_child_quotes_the_program_and_keeps_args_verbatim() {
        let temp = tempfile::tempdir().expect("tempdir");
        let dir = temp.path().join("sidecar dir with spaces");
        std::fs::create_dir_all(&dir).expect("create the spaced directory");

        let probe = run_probe(
            &dir,
            r#"--ignored --exact platform::tests::spawn_child_probe "a b" & x"#,
        );

        assert_eq!(
            probe.cwd.as_deref(),
            Some(dir.as_path()),
            "the child's current directory is the executable's directory"
        );
        let program = dir.join("probe.exe");
        assert_eq!(
            probe.args.first().map(Path::new),
            Some(program.as_path()),
            "the spaced executable path is one argument: {:?}",
            probe.args
        );
        assert_eq!(
            &probe.args[probe.args.len() - 3..],
            ["a b", "&", "x"],
            "the argument tail is verbatim and not split: {:?}",
            probe.args
        );
    }

    /// A pipe has no file identity, and querying one can block on the pipe's
    /// peer, so a non-disk handle must be reported as `none` without a query.
    #[cfg(windows)]
    #[test]
    fn a_pipe_handle_has_no_file_identity() {
        use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
        use windows_sys::Win32::Storage::FileSystem::FILE_TYPE_PIPE;
        use windows_sys::Win32::System::Pipes::CreatePipe;

        let mut read: HANDLE = std::ptr::null_mut();
        let mut write: HANDLE = std::ptr::null_mut();
        // SAFETY: both out-parameters are writable, and a null security
        // attributes pointer asks for the default inheritable anonymous pipe.
        let created = unsafe { CreatePipe(&mut read, &mut write, std::ptr::null(), 0) };
        assert!(created != 0, "create an anonymous pipe");

        assert_eq!(file_type(read), FILE_TYPE_PIPE);
        assert!(
            file_identity(read).is_none(),
            "a pipe handle must not be queried for a file identity"
        );

        // SAFETY: both handles came from CreatePipe and are closed once here.
        unsafe {
            CloseHandle(read);
            CloseHandle(write);
        }
    }

    /// The probe wait is bounded: a child that never exits is reported to the
    /// spawning test instead of blocking the suite.
    #[cfg(windows)]
    #[test]
    fn a_probe_child_that_never_exits_is_reported() {
        let mut child = std::process::Command::new("cmd")
            .args(["/c", "ping", "-n", "30", "127.0.0.1"])
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .expect("spawn a long-lived child");

        let started = std::time::Instant::now();
        let exited = wait_for_exit(&mut child, std::time::Duration::from_millis(200));
        let elapsed = started.elapsed();
        terminate_child(&mut child);

        assert!(!exited, "a live child is not reported as exited");
        assert!(
            elapsed < std::time::Duration::from_secs(5),
            "the bounded wait returned after {elapsed:?}"
        );
    }

    #[cfg(windows)]
    #[test]
    fn spawn_child_inherits_stdout_and_pipes_stdin_and_stderr() {
        use std::os::windows::io::AsRawHandle;

        const STD_INPUT: u32 = -10_i32 as u32;
        const STD_OUTPUT: u32 = -11_i32 as u32;
        const STD_ERROR: u32 = -12_i32 as u32;

        let temp = tempfile::tempdir().expect("tempdir");
        let dir = temp.path().join("sidecar dir with spaces");
        std::fs::create_dir_all(&dir).expect("create the spaced directory");

        // Use ordinary file handles as the process standard handles: unlike a
        // console handle, a file handle carries the inheritable flag, so
        // `Command` passes it through unchanged instead of duplicating it.
        let input_path = temp.path().join("stdin.txt");
        std::fs::write(&input_path, b"").expect("create the stdin file");
        let input = std::fs::File::open(&input_path).expect("open the stdin file");
        let output = std::fs::File::create(temp.path().join("stdout.txt")).expect("create stdout");
        let error = std::fs::File::create(temp.path().join("stderr.txt")).expect("create stderr");
        let handles = [
            input.as_raw_handle(),
            output.as_raw_handle(),
            error.as_raw_handle(),
        ];
        for handle in handles {
            assert!(make_inheritable(handle), "a file handle is inheritable");
        }

        let saved = [
            get_std_handle(STD_INPUT),
            get_std_handle(STD_OUTPUT),
            get_std_handle(STD_ERROR),
        ];
        set_std_handle(STD_INPUT, handles[0]);
        set_std_handle(STD_OUTPUT, handles[1]);
        set_std_handle(STD_ERROR, handles[2]);

        let mut spawned = spawn_probe(&dir, "--ignored --exact platform::tests::spawn_child_probe");
        drop(spawned.stdin);
        drop(spawned.stderr);

        set_std_handle(STD_INPUT, saved[0]);
        set_std_handle(STD_OUTPUT, saved[1]);
        set_std_handle(STD_ERROR, saved[2]);

        wait_for_probe(&mut spawned.child);
        let probe = read_probe(&dir.join("probe-output.txt"));
        let disk = windows_sys::Win32::Storage::FileSystem::FILE_TYPE_DISK.to_string();
        let pipe = windows_sys::Win32::Storage::FileSystem::FILE_TYPE_PIPE.to_string();

        // stdin is the host's pipe, not the inherited file: the launch material
        // is delivered through it.
        let recorded = probe.value("stdin").expect("the probe recorded stdin");
        assert_ne!(recorded, "0", "stdin must not be null");
        assert_eq!(
            probe.value("stdin_type"),
            Some(pipe.as_str()),
            "stdin must be the spawn's pipe, not the inherited file"
        );

        let recorded = probe.value("stdout").expect("the probe recorded stdout");
        assert_ne!(recorded, "0", "stdout must not be null");
        assert_eq!(
            probe.value("stdout_type"),
            Some(disk.as_str()),
            "stdout must be the inherited file, not a new pipe"
        );
        let identity = file_identity(handles[1]).expect("the parent handle is a file");
        assert_eq!(
            probe.value("stdout_id"),
            Some(identity.as_str()),
            "stdout must reference the parent's file"
        );

        // stderr is the capture pipe, not the inherited file: the host drains
        // it for diagnostics and mirrors it to the host's stderr handle.
        let recorded = probe.value("stderr").expect("the probe recorded stderr");
        assert_ne!(recorded, "0", "stderr must not be null");
        assert_eq!(
            probe.value("stderr_type"),
            Some(pipe.as_str()),
            "stderr must be the spawn's pipe, not the inherited file"
        );
        assert_eq!(
            probe.value("stderr_id"),
            Some("none"),
            "stderr must not reference the inherited file"
        );
    }

    /// A spawned console child has no console window, so a GUI host launching
    /// a console sidecar creates no console window.
    #[cfg(windows)]
    #[test]
    fn spawn_child_creates_no_console_window() {
        let temp = tempfile::tempdir().expect("tempdir");
        let dir = temp.path().join("sidecar dir with spaces");
        std::fs::create_dir_all(&dir).expect("create the spaced directory");

        let probe = run_probe(&dir, "--ignored --exact platform::tests::spawn_child_probe");

        assert_eq!(
            probe.value("console_window"),
            Some("0"),
            "the spawned child must have no console window"
        );
    }

    /// The stdin write end accepts the framed launch payload and, once closed,
    /// gives the child EOF.
    #[cfg(windows)]
    #[test]
    fn spawn_child_stdin_write_end_accepts_the_payload_and_closes() {
        use std::io::Write;

        let temp = tempfile::tempdir().expect("tempdir");
        let dir = temp.path().join("sidecar dir with spaces");
        std::fs::create_dir_all(&dir).expect("create the spaced directory");

        let mut spawned = spawn_probe(&dir, "--ignored --exact platform::tests::spawn_child_probe");
        let payload = vec![0x5A_u8; 4096];
        spawned
            .stdin
            .write_all(&payload)
            .expect("the write end accepts the payload");
        drop(spawned.stdin);

        wait_for_probe(&mut spawned.child);
        let probe = read_probe(&dir.join("probe-output.txt"));
        let expected = payload.len().to_string();
        assert_eq!(
            probe.value("stdin_bytes"),
            Some(expected.as_str()),
            "the child reads the whole payload before EOF"
        );
    }

    /// The host stderr mirror writes to the process's standard error handle
    /// through a duplicate of that handle, so it does not share Rust's stderr
    /// lock with the rest of the host.
    #[cfg(windows)]
    #[test]
    fn host_stderr_mirror_writes_to_the_host_stderr_handle() {
        use std::io::Write;
        use std::os::windows::io::AsRawHandle;

        const STD_ERROR: u32 = -12_i32 as u32;

        let temp = tempfile::tempdir().expect("tempdir");
        let error_path = temp.path().join("host-stderr.txt");
        let error = std::fs::File::create(&error_path).expect("create stderr file");
        let saved = get_std_handle(STD_ERROR);
        set_std_handle(STD_ERROR, error.as_raw_handle());

        let mut mirror = super::host_stderr_mirror();
        let written = mirror.write_all(b"mirrored stderr line\n");
        drop(mirror);
        set_std_handle(STD_ERROR, saved);

        written.expect("the mirror writes to the host stderr handle");
        assert_eq!(
            std::fs::read_to_string(&error_path).expect("read mirrored stderr"),
            "mirrored stderr line\n"
        );

        set_std_handle(STD_ERROR, std::ptr::null_mut());
        let mut discarding = super::host_stderr_mirror();
        let discarded = discarding.write_all(b"discarded stderr line\n");
        drop(discarding);
        set_std_handle(STD_ERROR, saved);
        discarded.expect("a null stderr handle discards writes without error");
    }

    /// Mark a standard handle inheritable so `Command` passes it through
    /// unchanged instead of duplicating it.
    #[cfg(windows)]
    fn make_inheritable(handle: std::os::windows::io::RawHandle) -> bool {
        use windows_sys::Win32::Foundation::{HANDLE, HANDLE_FLAG_INHERIT, SetHandleInformation};

        // SAFETY: `handle` is one of this process's live standard handles.
        unsafe {
            SetHandleInformation(handle as HANDLE, HANDLE_FLAG_INHERIT, HANDLE_FLAG_INHERIT) != 0
        }
    }

    #[cfg(windows)]
    fn get_std_handle(id: u32) -> std::os::windows::io::RawHandle {
        unsafe extern "system" {
            fn GetStdHandle(std_handle: u32) -> *mut core::ffi::c_void;
        }
        // SAFETY: GetStdHandle has no preconditions.
        unsafe { GetStdHandle(id) }
    }

    #[cfg(windows)]
    fn set_std_handle(id: u32, handle: std::os::windows::io::RawHandle) {
        unsafe extern "system" {
            fn SetStdHandle(std_handle: u32, handle: *mut core::ffi::c_void) -> i32;
        }
        // SAFETY: `handle` is a live handle for this process.
        unsafe {
            SetStdHandle(id, handle);
        }
    }

    #[cfg(windows)]
    #[test]
    fn terminate_child_kills_and_reaps() {
        let mut child = std::process::Command::new("cmd")
            .args(["/c", "ping", "-n", "30", "127.0.0.1"])
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .expect("spawn a long-lived child");

        terminate_child(&mut child);
        assert!(child_exited(&mut child), "the child is killed and reaped");
    }

    #[cfg(windows)]
    #[test]
    fn a_spawned_child_joins_the_host_job() {
        // A long-lived child so the assignment happens while it is alive.
        let mut child = std::process::Command::new("cmd")
            .args(["/c", "ping", "-n", "30", "127.0.0.1"])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .expect("spawn a long-lived child");
        let result = keep_child_on_host_exit(&child);
        drop(child.kill());
        drop(child.wait());
        result.expect("the child should join the host job");
    }

    #[test]
    fn splits_quoted_paths_and_arguments() {
        let tokens =
            split_command_line(r#""C:\Program Files\sidecar.exe" --verbose "a b""#).expect("split");
        assert_eq!(
            tokens,
            vec![
                r"C:\Program Files\sidecar.exe".to_owned(),
                "--verbose".to_owned(),
                "a b".to_owned()
            ]
        );
    }

    #[test]
    fn splits_a_bare_program() {
        assert_eq!(
            split_command_line("sidecar.exe").expect("split"),
            vec!["sidecar.exe"]
        );
    }

    #[test]
    fn parse_absolute_rejects_a_relative_or_bare_program() {
        for raw in [
            r"relative\provider.exe --flag",
            "provider.exe",
            "C:provider.exe",
            r"C:relative\provider.exe",
        ] {
            assert!(
                matches!(
                    CommandSpec::parse_absolute(raw),
                    Err(PlatformError::ProgramNotAbsolute { .. })
                ),
                "{raw}"
            );
        }
    }

    #[test]
    fn parse_absolute_accepts_an_existing_absolute_program() {
        let program = std::env::current_exe().expect("current executable path");
        let raw = format!("\"{}\" --flag value", program.display());
        let spec = CommandSpec::parse_absolute(&raw).expect("absolute spec");
        assert_eq!(spec.program, program);
        assert_eq!(spec.args, vec!["--flag".to_owned(), "value".to_owned()]);
    }

    #[test]
    fn ansi_round_trip_preserves_ascii() {
        let encoded = encode_ansi("DSN=mock;UID=user;");
        assert_eq!(decode_ansi(&encoded), "DSN=mock;UID=user;");
    }

    #[cfg(windows)]
    #[test]
    fn ansi_uses_the_active_code_page() {
        use windows_sys::Win32::Globalization::GetACP;

        // 0xE9 is `é` in Windows-1252, the code page used by the CI runner and
        // most en-US systems. Other code pages are not asserted here.
        // SAFETY: GetACP has no preconditions.
        if unsafe { GetACP() } != 1252 {
            return;
        }
        assert_eq!(decode_ansi(&[b'c', b'a', b'f', 0xE9]), "café");
        assert_eq!(encode_ansi("café"), vec![b'c', b'a', b'f', 0xE9]);
    }

    #[cfg(windows)]
    #[test]
    fn strict_decode_rejects_invalid_cp_acp() {
        use windows_sys::Win32::Globalization::{CP_UTF8, GetACP};

        // CP1252 defines every byte, so the error path is exercised through
        // the code-page-parameterized core with UTF-8 and an invalid byte.
        assert!(decode_code_page_strict(CP_UTF8, &[0xFF]).is_none());
        assert_eq!(
            decode_code_page_strict(CP_UTF8, "café".as_bytes()).as_deref(),
            Some("café")
        );

        // SAFETY: GetACP has no preconditions.
        if unsafe { GetACP() } == 1252 {
            assert_eq!(
                decode_ansi_strict(&[b'c', b'a', b'f', 0xE9]).as_deref(),
                Some("café")
            );
        }
    }

    #[cfg(windows)]
    #[test]
    fn current_thread_id_is_nonzero_on_windows_and_matches_get_current_thread_id() {
        use windows_sys::Win32::System::Threading::GetCurrentThreadId;

        // SAFETY: GetCurrentThreadId has no preconditions.
        let expected = unsafe { GetCurrentThreadId() };
        assert_ne!(expected, 0);
        assert_eq!(current_thread_id(), expected);
    }

    #[cfg(not(windows))]
    #[test]
    fn current_thread_id_is_nonzero_on_windows_and_matches_get_current_thread_id() {
        assert_eq!(current_thread_id(), 0);
    }

    #[test]
    fn current_thread_id_is_stable_within_a_thread_and_differs_across_threads() {
        let first = current_thread_id();
        let second = current_thread_id();
        assert_eq!(first, second);
        let other = std::thread::spawn(current_thread_id)
            .join()
            .expect("thread");
        #[cfg(windows)]
        assert_ne!(first, other);
        #[cfg(not(windows))]
        assert_eq!(other, 0);
    }

    #[cfg(windows)]
    #[test]
    fn dropping_a_presenter_calls_dismiss() {
        use std::sync::Arc;
        use std::sync::atomic::{AtomicBool, Ordering};

        let mut presenter = device_prompt::Presenter::new();
        let probe = Arc::new(AtomicBool::new(false));
        presenter.set_dismiss_probe(Arc::clone(&probe));
        drop(presenter);
        assert!(
            probe.load(Ordering::SeqCst),
            "Drop for Presenter must call dismiss so the prompt thread can exit"
        );
    }

    #[cfg(windows)]
    #[test]
    fn present_then_dismiss_joins_the_prompt_thread() {
        use std::time::{Duration, Instant};

        let presenter = device_prompt::Presenter::with_body_for_test(|release| {
            release
                .recv_timeout(Duration::from_secs(2))
                .expect("dismiss releases the prompt body");
        });
        presenter.present("text", "caption").expect("present");
        let start = Instant::now();
        presenter.dismiss();
        assert!(
            start.elapsed() < Duration::from_secs(1),
            "dismiss joins the prompt thread under one second"
        );
    }

    #[cfg(windows)]
    #[test]
    fn presenting_pins_the_module_before_the_thread_starts() {
        use std::time::Duration;

        let presenter = device_prompt::Presenter::with_body_for_test(|release| {
            release.recv_timeout(Duration::from_secs(2)).unwrap_or(());
        });
        presenter.present("text", "caption").expect("present");
        assert!(
            pinned_sites() & (1 << PinSite::Presenter as u32) != 0,
            "present pins this module before the first prompt thread starts"
        );
        presenter.dismiss();
    }

    #[test]
    fn file_sha256_matches_a_known_digest() {
        let temp = tempfile::tempdir().expect("tempdir");
        let path = temp.path().join("abc.bin");
        std::fs::write(&path, b"abc").expect("write");
        let digest = file_sha256(&path).expect("hash the file");
        let expected: [u8; 32] = [
            0xba, 0x78, 0x16, 0xbf, 0x8f, 0x01, 0xcf, 0xea, 0x41, 0x41, 0x40, 0xde, 0x5d, 0xae,
            0x22, 0x23, 0xb0, 0x03, 0x61, 0xa3, 0x96, 0x17, 0x7a, 0x9c, 0xb4, 0x10, 0xff, 0x61,
            0xf2, 0x00, 0x15, 0xad,
        ];
        assert_eq!(digest, expected);
    }

    #[test]
    fn file_sha256_streams_a_large_file() {
        use sha2::{Digest, Sha256};

        let temp = tempfile::tempdir().expect("tempdir");
        let path = temp.path().join("large.bin");
        let bytes: Vec<u8> = (0..200_000_u32).map(|index| (index % 251) as u8).collect();
        std::fs::write(&path, &bytes).expect("write");
        let digest = file_sha256(&path).expect("hash the file");
        let expected_digest = Sha256::digest(&bytes);
        let mut expected = [0_u8; 32];
        expected.copy_from_slice(&expected_digest);
        assert_eq!(digest, expected);
    }

    #[test]
    fn file_sha256_reports_a_missing_file() {
        let temp = tempfile::tempdir().expect("tempdir");
        let missing = temp.path().join("missing.bin");
        assert!(file_sha256(&missing).is_err());
    }

    #[cfg(windows)]
    #[test]
    fn handle_sha256_matches_file_sha256() {
        use std::os::windows::io::AsRawHandle;
        use windows_sys::Win32::Foundation::HANDLE;

        let temp = tempfile::tempdir().expect("tempdir");
        let path = temp.path().join("sidecar.exe");
        std::fs::write(&path, b"abc").expect("write");
        let expected = file_sha256(&path).expect("file_sha256");
        let file = std::fs::File::open(&path).expect("open");
        let handle = file.as_raw_handle() as HANDLE;
        assert_eq!(handle_sha256(handle).expect("hash the handle"), expected);
    }

    #[cfg(windows)]
    #[test]
    fn handle_sha256_seeks_the_handle_to_the_start() {
        use std::io::Read;
        use std::os::windows::io::AsRawHandle;
        use windows_sys::Win32::Foundation::HANDLE;

        let temp = tempfile::tempdir().expect("tempdir");
        let path = temp.path().join("sidecar.exe");
        std::fs::write(&path, b"abc").expect("write");
        let expected = file_sha256(&path).expect("file_sha256");
        let mut file = std::fs::File::open(&path).expect("open");
        let handle = file.as_raw_handle() as HANDLE;
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes)
            .expect("read the handle to EOF");
        assert_eq!(bytes, b"abc");
        assert_eq!(
            handle_sha256(handle).expect("hash the handle after reading it to EOF"),
            expected
        );
    }

    #[cfg(windows)]
    #[test]
    fn handle_sha256_reports_an_invalid_or_unreadable_handle() {
        use std::os::windows::io::AsRawHandle;
        use windows_sys::Win32::Foundation::{HANDLE, INVALID_HANDLE_VALUE};

        assert!(handle_sha256(std::ptr::null_mut()).is_err());
        assert!(handle_sha256(INVALID_HANDLE_VALUE).is_err());

        let temp = tempfile::tempdir().expect("tempdir");
        let path = temp.path().join("unreadable.bin");
        std::fs::write(&path, b"abc").expect("write");
        let write_only = std::fs::OpenOptions::new()
            .write(true)
            .open(&path)
            .expect("open write-only");
        assert!(
            handle_sha256(write_only.as_raw_handle() as HANDLE).is_err(),
            "a handle without read access cannot be hashed"
        );
    }
}
