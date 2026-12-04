//! Platform helpers.
//!
//! Windows specifics are isolated here so a Unix implementation can replace
//! them later without touching the ODBC layer.

use std::path::{Path, PathBuf};

use crate::error::PlatformError;

/// A parsed sidecar command: the program plus its arguments.
///
/// `implementation.cmd` is a full command line, so passing it straight to
/// `Command::new` would fail for anything with arguments or a quoted path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandSpec {
    pub program: PathBuf,
    pub args: Vec<String>,
}

impl CommandSpec {
    /// Parse `raw`, resolving a relative program against `base_dir` (the
    /// configuration file's directory) first and the current directory only as
    /// a last resort.
    pub fn parse(raw: &str, base_dir: Option<&Path>) -> Result<Self, PlatformError> {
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
        // CommandLineToArgvW reports one empty argument for a blank line.
        if program.trim().is_empty() {
            return Err(PlatformError::CommandLine(
                "the command line has no program".to_owned(),
            ));
        }

        let args = tokens;
        let program = resolve_program(&program, base_dir)?;
        Ok(Self { program, args })
    }
}

fn resolve_program(program: &str, base_dir: Option<&Path>) -> Result<PathBuf, PlatformError> {
    let candidate = Path::new(program);
    let mut tried = Vec::new();

    if candidate.is_absolute() {
        return if candidate.is_file() {
            Ok(candidate.to_path_buf())
        } else {
            tried.push(candidate.to_path_buf());
            Err(PlatformError::ProgramNotFound { tried })
        };
    }

    if let Some(base) = base_dir {
        let path = base.join(candidate);
        if path.is_file() {
            return Ok(path);
        }
        tried.push(path);
    }

    // The current directory is controlled by whatever host loaded the DLL
    // (often an untrusted document folder), so it is only a last resort.
    if let Ok(cwd) = std::env::current_dir() {
        let path = cwd.join(candidate);
        if path.is_file() {
            return Ok(path);
        }
        tried.push(path);
    }

    // A bare name such as "python" or "python.exe" is resolved by the OS
    // through PATH, so leave it untouched rather than looking for a file.
    let looks_like_path = program.contains(['\\', '/', ':']);
    if !looks_like_path {
        return Ok(PathBuf::from(program));
    }

    Err(PlatformError::ProgramNotFound { tried })
}

/// Split a Windows command line using the same rules as the C runtime.
#[cfg(windows)]
fn split_command_line(raw: &str) -> Result<Vec<String>, PlatformError> {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;

    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::UI::Shell::CommandLineToArgvW;

    let wide: Vec<u16> = OsStr::new(raw)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();

    let mut argc: i32 = 0;
    // SAFETY: `wide` is a valid NUL-terminated UTF-16 string.
    let argv = unsafe { CommandLineToArgvW(wide.as_ptr(), &mut argc) };
    if argv.is_null() {
        return Err(PlatformError::CommandLine(raw.to_owned()));
    }

    let mut tokens = Vec::with_capacity(argc.max(0) as usize);
    for index in 0..argc.max(0) as usize {
        // SAFETY: `argv` has `argc` valid entries.
        let ptr = unsafe { *argv.add(index) };
        if ptr.is_null() {
            continue;
        }
        let mut len = 0usize;
        // SAFETY: entries are NUL-terminated UTF-16 strings owned by argv.
        while unsafe { *ptr.add(len) } != 0 {
            len += 1;
        }
        // SAFETY: `len` is the length up to the NUL.
        let slice = unsafe { std::slice::from_raw_parts(ptr, len) };
        tokens.push(String::from_utf16_lossy(slice));
    }

    // SAFETY: `argv` came from CommandLineToArgvW and must be LocalFree'd once.
    unsafe {
        LocalFree(argv as *mut _);
    }

    Ok(tokens)
}

#[cfg(not(windows))]
fn split_command_line(raw: &str) -> Result<Vec<String>, PlatformError> {
    let tokens: Vec<String> = raw.split_whitespace().map(str::to_owned).collect();
    if tokens.is_empty() {
        return Err(PlatformError::CommandLine(raw.to_owned()));
    }
    Ok(tokens)
}

/// Directory containing this shared library.
///
/// `GetModuleFileNameW(NULL, ...)` returns the *host executable*, not this
/// library, so ask for the module containing an address inside this crate.
#[cfg(windows)]
pub fn current_module_dir() -> Option<PathBuf> {
    use std::ffi::OsString;
    use std::os::windows::ffi::OsStringExt;

    use windows_sys::Win32::Foundation::HMODULE;
    use windows_sys::Win32::System::LibraryLoader::{
        GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
        GetModuleFileNameW, GetModuleHandleExW,
    };

    #[inline(never)]
    fn anchor() {}

    let mut module: HMODULE = std::ptr::null_mut();
    let flags =
        GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT;
    // SAFETY: `anchor` is a function inside this module; the handle is not
    // dereferenced.
    let ok = unsafe { GetModuleHandleExW(flags, anchor as *const () as *const u16, &mut module) };
    if ok == 0 {
        return None;
    }

    let mut buffer = vec![0u16; 260];
    loop {
        // SAFETY: `buffer` is writable for `buffer.len()` UTF-16 units.
        let written =
            unsafe { GetModuleFileNameW(module, buffer.as_mut_ptr(), buffer.len() as u32) };
        if written == 0 {
            return None;
        }
        if (written as usize) < buffer.len() {
            buffer.truncate(written as usize);
            let path = PathBuf::from(OsString::from_wide(&buffer));
            return path.parent().map(Path::to_path_buf);
        }
        if buffer.len() >= 32_768 {
            return None;
        }
        buffer.resize(buffer.len() * 2, 0);
    }
}

#[cfg(not(windows))]
pub fn current_module_dir() -> Option<PathBuf> {
    None
}

/// Decode a string supplied through an ANSI ODBC entrypoint.
///
/// The `SQL...` functions (as opposed to `SQL...W`) receive characters in the
/// current ANSI code page, while protobuf `string` fields are UTF-8. Converting
/// here is what keeps non-ASCII DSN/UID/PWD values intact.
#[cfg(windows)]
pub fn decode_ansi(bytes: &[u8]) -> String {
    use windows_sys::Win32::Globalization::{CP_ACP, MultiByteToWideChar};

    if bytes.is_empty() {
        return String::new();
    }

    let length = i32::try_from(bytes.len()).unwrap_or(i32::MAX);
    // SAFETY: `bytes` is readable for `length` bytes and the output pointer is
    // null with a zero-sized destination, which asks for the required length.
    let needed =
        unsafe { MultiByteToWideChar(CP_ACP, 0, bytes.as_ptr(), length, std::ptr::null_mut(), 0) };
    if needed <= 0 {
        return String::from_utf8_lossy(bytes).into_owned();
    }

    let mut wide = vec![0u16; needed as usize];
    // SAFETY: `wide` is writable for `wide.len()` UTF-16 units.
    let written = unsafe {
        MultiByteToWideChar(
            CP_ACP,
            0,
            bytes.as_ptr(),
            length,
            wide.as_mut_ptr(),
            wide.len() as i32,
        )
    };
    if written <= 0 {
        return String::from_utf8_lossy(bytes).into_owned();
    }
    wide.truncate(written as usize);
    String::from_utf16_lossy(&wide)
}

#[cfg(not(windows))]
pub fn decode_ansi(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// Encode a Rust string for an ANSI ODBC output buffer.
///
/// Characters that the active code page cannot represent become `?`, as ODBC
/// requires of a driver that cannot fail a diagnostic write.
#[cfg(windows)]
pub fn encode_ansi(text: &str) -> Vec<u8> {
    use windows_sys::Win32::Globalization::{CP_ACP, WideCharToMultiByte};

    let wide: Vec<u16> = text.encode_utf16().collect();
    if wide.is_empty() {
        return Vec::new();
    }

    let length = i32::try_from(wide.len()).unwrap_or(i32::MAX);
    // SAFETY: `wide` is readable for `length` units and the output pointer is
    // null with a zero-sized destination, which asks for the required length.
    let needed = unsafe {
        WideCharToMultiByte(
            CP_ACP,
            0,
            wide.as_ptr(),
            length,
            std::ptr::null_mut(),
            0,
            std::ptr::null(),
            std::ptr::null_mut(),
        )
    };
    if needed <= 0 {
        return text.as_bytes().to_vec();
    }

    let mut out = vec![0u8; needed as usize];
    // SAFETY: `out` is writable for `out.len()` bytes.
    let written = unsafe {
        WideCharToMultiByte(
            CP_ACP,
            0,
            wide.as_ptr(),
            length,
            out.as_mut_ptr(),
            out.len() as i32,
            std::ptr::null(),
            std::ptr::null_mut(),
        )
    };
    if written <= 0 {
        return text.as_bytes().to_vec();
    }
    out.truncate(written as usize);
    out
}

#[cfg(not(windows))]
pub fn encode_ansi(text: &str) -> Vec<u8> {
    text.as_bytes().to_vec()
}

/// Keep a spawned sidecar from outliving the host (ADR 0001 follow-up, #22).
///
/// Windows: assign the child to one process-wide Job Object created with
/// `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`. The job handle is held for the life of
/// the host, so when the host exits — normally or by crashing — Windows
/// terminates every process in the job. A failure is reported, not fatal: an
/// environment must still allocate if the host itself is already inside a job
/// that refuses nesting.
#[cfg(windows)]
pub fn keep_child_on_host_exit(child: &std::process::Child) -> Result<(), PlatformError> {
    use std::os::windows::io::AsRawHandle;
    use std::sync::OnceLock;

    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
        JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
        SetInformationJobObject,
    };

    // `HANDLE` is a raw pointer and is not `Sync`, so the job is stored as a
    // `usize`. The creation error is kept so a configure failure is not
    // misreported as a creation failure.
    static JOB: OnceLock<Result<usize, String>> = OnceLock::new();
    let job = match JOB.get_or_init(|| {
        // SAFETY: both arguments may be null; the call creates an unnamed job
        // owned by this process.
        let job = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
        if job.is_null() {
            return Err(format!(
                "CreateJobObjectW failed: {}",
                std::io::Error::last_os_error()
            ));
        }
        // SAFETY: a zeroed extended-limit structure is valid before the flag
        // and sizes are set.
        let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = unsafe { std::mem::zeroed() };
        info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        // SAFETY: `info` is a valid job-information structure for this class.
        let set = unsafe {
            SetInformationJobObject(
                job,
                JobObjectExtendedLimitInformation,
                std::ptr::addr_of!(info).cast(),
                std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            )
        };
        if set == 0 {
            let error = std::io::Error::last_os_error();
            // SAFETY: `job` was created above and is owned here.
            unsafe { CloseHandle(job) };
            return Err(format!("SetInformationJobObject failed: {error}"));
        }
        Ok(job as usize)
    }) {
        Ok(job) => *job,
        Err(message) => return Err(PlatformError::JobObject(message.clone())),
    };

    // SAFETY: `process` is the live child handle and `job` is the job created
    // above.
    let assigned =
        unsafe { AssignProcessToJobObject(job as HANDLE, child.as_raw_handle() as HANDLE) };
    if assigned == 0 {
        return Err(PlatformError::JobObject(
            std::io::Error::last_os_error().to_string(),
        ));
    }
    Ok(())
}

/// No process supervisor on Unix yet; see issue #4.
#[cfg(not(windows))]
pub fn keep_child_on_host_exit(_child: &std::process::Child) -> Result<(), PlatformError> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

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
        let _ = child.kill();
        let _ = child.wait();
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
    fn rejects_an_empty_command_line() {
        assert!(matches!(
            CommandSpec::parse("   ", None),
            Err(PlatformError::CommandLine(_))
        ));
    }

    #[test]
    fn missing_absolute_program_is_an_error() {
        let result = CommandSpec::parse(r"C:\definitely\not\here\sidecar.exe", None);
        assert!(matches!(result, Err(PlatformError::ProgramNotFound { .. })));
    }

    #[test]
    fn bare_program_is_left_for_path_resolution() {
        let spec = CommandSpec::parse("definitely-not-installed-xyz --flag", None).expect("spec");
        assert_eq!(spec.program, PathBuf::from("definitely-not-installed-xyz"));
        assert_eq!(spec.args, vec!["--flag".to_owned()]);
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
}
