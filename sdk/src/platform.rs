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
    /// Parse `raw`, resolving a relative program against the current directory
    /// first (the historical behaviour) and then `base_dir` (the sidecar's
    /// deployment location).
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

    if let Ok(cwd) = std::env::current_dir() {
        let path = cwd.join(candidate);
        if path.is_file() {
            return Ok(path);
        }
        tried.push(path);
    }

    if let Some(base) = base_dir {
        let path = base.join(candidate);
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
/// `GetModuleFileNameW(NULL, ...)` would return the *host executable*, which is
/// exactly the CWD-relative mistake this replaces. Instead we ask for the module
/// containing an address inside this crate.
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

#[cfg(test)]
mod tests {
    use super::*;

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
}
