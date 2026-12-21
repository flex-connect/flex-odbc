//! Non-Windows platform fallbacks.

use std::path::{Path, PathBuf};

use crate::error::PlatformError;

#[cfg(not(windows))]
pub(crate) fn split_command_line(raw: &str) -> Result<Vec<String>, PlatformError> {
    let tokens: Vec<String> = raw.split_whitespace().map(str::to_owned).collect();
    if tokens.is_empty() {
        return Err(PlatformError::CommandLine(raw.to_owned()));
    }
    Ok(tokens)
}
#[cfg(not(windows))]
pub fn current_module_dir() -> Option<PathBuf> {
    None
}
/// Non-Windows hosts report thread id `0` (the call trace is Windows-only).
#[cfg(not(windows))]
pub fn current_thread_id() -> u32 {
    0
}
#[cfg(not(windows))]
pub fn decode_ansi(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}
#[cfg(not(windows))]
pub fn decode_ansi_strict(bytes: &[u8]) -> Option<String> {
    std::str::from_utf8(bytes).ok().map(str::to_owned)
}
#[cfg(not(windows))]
pub fn encode_ansi(text: &str) -> Vec<u8> {
    text.as_bytes().to_vec()
}
#[cfg(not(windows))]
pub fn is_ansi_lead_byte(_byte: u8) -> bool {
    false
}
/// No job objects on Unix yet; the direct child is all there is (issue #4).
#[cfg(not(windows))]
pub struct Job;

#[cfg(not(windows))]
impl Job {
    pub fn create() -> Result<Self, PlatformError> {
        Ok(Self)
    }

    pub fn assign(&self, _child: &std::process::Child) -> Result<(), PlatformError> {
        Ok(())
    }

    pub fn terminate(&self) {}
}
/// Unix has no launch mode yet (issue #4).
#[cfg(not(windows))]
pub fn spawn_child(
    program: &Path,
    args: Option<&str>,
) -> Result<super::SpawnedChild, PlatformError> {
    let mut command = std::process::Command::new(program);
    if let Some(parent) = program.parent() {
        command.current_dir(parent);
    }
    command
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::inherit())
        .stderr(std::process::Stdio::piped());
    if let Some(args) = args.filter(|args| !args.is_empty()) {
        command.arg(args);
    }
    let mut child = command.spawn().map_err(|source| PlatformError::Spawn {
        program: program.display().to_string(),
        source,
    })?;
    let stdin = child.stdin.take().ok_or_else(|| PlatformError::Spawn {
        program: program.display().to_string(),
        source: std::io::Error::other("the child has no piped stdin"),
    })?;
    let stderr = child.stderr.take().ok_or_else(|| PlatformError::Spawn {
        program: program.display().to_string(),
        source: std::io::Error::other("the child has no piped stderr"),
    })?;
    Ok(super::SpawnedChild {
        child,
        stdin,
        stderr,
    })
}

/// Non-Windows hosts have no duplicated stderr handle; the mirror discards.
#[cfg(not(windows))]
pub fn host_stderr_mirror() -> Box<dyn std::io::Write + Send> {
    Box::new(DiscardingWriter)
}

#[cfg(not(windows))]
struct DiscardingWriter;

#[cfg(not(windows))]
impl std::io::Write for DiscardingWriter {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}
/// No process supervisor on Unix yet; see issue #4.
#[cfg(not(windows))]
pub fn keep_child_on_host_exit(_child: &std::process::Child) -> Result<(), PlatformError> {
    Ok(())
}
/// The host is Windows-only; other platforms have no browser launcher yet.
#[cfg(not(windows))]
pub fn open_browser(_url: &str) -> Result<(), PlatformError> {
    Err(PlatformError::OpenBrowser(
        "the system browser is only available on Windows".to_owned(),
    ))
}
