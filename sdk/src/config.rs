//! `driver.properties` discovery and parsing.
//!
//! The format is a small `key=value` subset: `#` comments, surrounding
//! whitespace trimmed, last duplicate wins. There are no escapes, `:`
//! separators, or continuations.
//!
//! Discovery order (first existing file wins):
//! 1. `FLEX_ODBC_CONFIG` (test/deployment override; when set, this exact file
//!    must exist and be readable)
//! 2. `<dll dir>\config\driver.properties`
//! 3. `<dll dir>\driver.properties`
//!
//! The process current directory is deliberately not searched: the DLL is
//! loaded into arbitrary host applications, and a document folder should never
//! be able to supply the driver's configuration.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::error::ConfigError;
use crate::platform;

pub const CONFIG_FILE: &str = "driver.properties";
pub const CONFIG_PATH_ENV: &str = "FLEX_ODBC_CONFIG";

/// Per-request deadline used when `ipc.timeout.ms` is not configured.
pub const DEFAULT_IPC_TIMEOUT_MS: u64 = 30_000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DriverConfig {
    /// Shell command that starts the sidecar.
    pub implementation_cmd: String,
    /// Wire protocol name; only `protobuf` is meaningful today.
    pub protocol_type: String,
    /// Transport; only `pipe` is implemented.
    pub ipc_mode: String,
    /// Per-request deadline in milliseconds; `0` disables it.
    pub ipc_timeout_ms: u64,
}

impl DriverConfig {
    /// The per-request deadline, or `None` when `ipc.timeout.ms=0`.
    pub fn ipc_timeout(&self) -> Option<Duration> {
        (self.ipc_timeout_ms != 0).then(|| Duration::from_millis(self.ipc_timeout_ms))
    }
}

#[derive(Debug, Clone)]
pub struct LoadedConfig {
    pub config: DriverConfig,
    /// Path the values came from; relative sidecar commands resolve against its
    /// directory first.
    pub path: PathBuf,
}

impl DriverConfig {
    pub fn load() -> Result<LoadedConfig, ConfigError> {
        let (path, text) = read_first_existing()?;
        let config = Self::parse(&text)?;
        Ok(LoadedConfig { config, path })
    }

    pub fn parse(text: &str) -> Result<Self, ConfigError> {
        // Tolerate a UTF-8 BOM from files saved by Windows editors.
        let text = text.strip_prefix('\u{feff}').unwrap_or(text);

        let mut properties: HashMap<String, String> = HashMap::new();
        for raw in text.lines() {
            let line = raw.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            properties.insert(key.trim().to_owned(), value.trim().to_owned());
        }

        let required = |key: &'static str| -> Result<String, ConfigError> {
            properties
                .get(key)
                .filter(|value| !value.is_empty())
                .cloned()
                .ok_or(ConfigError::MissingProperty(key))
        };

        let ipc_timeout_ms = match properties.get("ipc.timeout.ms") {
            None => DEFAULT_IPC_TIMEOUT_MS,
            Some(value) => value
                .parse::<u64>()
                .map_err(|_| ConfigError::InvalidIpcTimeout(value.clone()))?,
        };

        Ok(Self {
            implementation_cmd: required("implementation.cmd")?,
            protocol_type: required("protocol.type")?,
            ipc_mode: required("ipc.mode")?,
            ipc_timeout_ms,
        })
    }
}

/// Every location that will be checked, in order.
pub fn config_candidates() -> Vec<PathBuf> {
    let mut candidates = Vec::new();

    if let Some(path) = std::env::var_os(CONFIG_PATH_ENV).filter(|value| !value.is_empty()) {
        candidates.push(PathBuf::from(path));
    }

    if let Some(dir) = platform::current_module_dir() {
        candidates.push(dir.join("config").join(CONFIG_FILE));
        candidates.push(dir.join(CONFIG_FILE));
    }

    candidates
}

fn read_first_existing() -> Result<(PathBuf, String), ConfigError> {
    // An explicitly selected configuration must be the one that is used: a
    // typo in FLEX_ODBC_CONFIG is an error, not a reason to load another file.
    if let Some(value) = std::env::var_os(CONFIG_PATH_ENV).filter(|value| !value.is_empty()) {
        let path = PathBuf::from(value);
        let text = read_text(&path)?;
        return Ok((path, text));
    }

    let candidates = config_candidates();
    for path in &candidates {
        if path.is_file() {
            return Ok((path.clone(), read_text(path)?));
        }
    }
    Err(ConfigError::NotFound {
        searched: candidates,
    })
}

fn read_text(path: &Path) -> Result<String, ConfigError> {
    let bytes = std::fs::read(path).map_err(|source| ConfigError::Io {
        path: path.to_owned(),
        source,
    })?;
    Ok(decode_text(&bytes))
}

/// Decode `driver.properties` bytes.
///
/// Windows editors and PowerShell redirection produce UTF-16 files, and older
/// tools may write the legacy ANSI code page, so BOMs are honoured and anything
/// that is not valid UTF-8 is decoded with the active ANSI code page.
fn decode_text(bytes: &[u8]) -> String {
    if let Some(rest) = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
        return String::from_utf8_lossy(rest).into_owned();
    }
    if let Some(rest) = bytes.strip_prefix(&[0xFF, 0xFE]) {
        return decode_utf16(rest, u16::from_le_bytes);
    }
    if let Some(rest) = bytes.strip_prefix(&[0xFE, 0xFF]) {
        return decode_utf16(rest, u16::from_be_bytes);
    }
    match std::str::from_utf8(bytes) {
        Ok(text) => text.to_owned(),
        Err(_) => platform::decode_ansi(bytes),
    }
}

fn decode_utf16(bytes: &[u8], unit: fn([u8; 2]) -> u16) -> String {
    let units: Vec<u16> = bytes
        .chunks_exact(2)
        .map(|pair| unit([pair[0], pair[1]]))
        .collect();
    String::from_utf16_lossy(&units)
}

#[cfg(test)]
mod tests {
    use super::*;

    const VALID: &str = "implementation.cmd=./sidecar.exe\nprotocol.type=protobuf\nipc.mode=pipe\n";

    #[test]
    fn parses_the_minimal_format() {
        let config = DriverConfig::parse(VALID).expect("parse");
        assert_eq!(config.implementation_cmd, "./sidecar.exe");
        assert_eq!(config.protocol_type, "protobuf");
        assert_eq!(config.ipc_mode, "pipe");
        assert_eq!(config.ipc_timeout_ms, DEFAULT_IPC_TIMEOUT_MS);
        assert_eq!(
            config.ipc_timeout(),
            Some(Duration::from_millis(DEFAULT_IPC_TIMEOUT_MS))
        );
    }

    #[test]
    fn configured_timeout_is_used() {
        let text = format!("{VALID}ipc.timeout.ms=1500\n");
        let config = DriverConfig::parse(&text).expect("parse");
        assert_eq!(config.ipc_timeout_ms, 1500);
        assert_eq!(config.ipc_timeout(), Some(Duration::from_millis(1500)));
    }

    #[test]
    fn zero_timeout_disables_the_deadline() {
        let text = format!("{VALID}ipc.timeout.ms=0\n");
        let config = DriverConfig::parse(&text).expect("parse");
        assert_eq!(config.ipc_timeout_ms, 0);
        assert_eq!(config.ipc_timeout(), None);
    }

    #[test]
    fn negative_timeout_is_an_error() {
        let text = format!("{VALID}ipc.timeout.ms=-1\n");
        assert!(matches!(
            DriverConfig::parse(&text),
            Err(ConfigError::InvalidIpcTimeout(value)) if value == "-1"
        ));
    }

    #[test]
    fn non_numeric_timeout_is_an_error() {
        let text = format!("{VALID}ipc.timeout.ms=soon\n");
        assert!(matches!(
            DriverConfig::parse(&text),
            Err(ConfigError::InvalidIpcTimeout(value)) if value == "soon"
        ));
    }

    #[test]
    fn empty_timeout_is_an_error() {
        let text = format!("{VALID}ipc.timeout.ms=\n");
        assert!(matches!(
            DriverConfig::parse(&text),
            Err(ConfigError::InvalidIpcTimeout(value)) if value.is_empty()
        ));
    }

    #[test]
    fn trims_and_skips_comments_and_blank_lines() {
        let text = "\u{feff}# comment\r\n\r\n  implementation.cmd  =  C:\\a b\\sidecar.exe  \r\n\
                    protocol.type=protobuf\r\n   # another\r\nipc.mode=pipe\r\n";
        let config = DriverConfig::parse(text).expect("parse");
        assert_eq!(config.implementation_cmd, r"C:\a b\sidecar.exe");
        assert_eq!(config.ipc_mode, "pipe");
    }

    #[test]
    fn splits_on_the_first_equals_only() {
        let text = "implementation.cmd=a=b\nprotocol.type=protobuf\nipc.mode=pipe\n";
        let config = DriverConfig::parse(text).expect("parse");
        assert_eq!(config.implementation_cmd, "a=b");
    }

    #[test]
    fn last_duplicate_wins() {
        let text = "implementation.cmd=first\nimplementation.cmd=second\n\
                    protocol.type=protobuf\nipc.mode=pipe\n";
        assert_eq!(
            DriverConfig::parse(text).expect("parse").implementation_cmd,
            "second"
        );
    }

    #[test]
    fn missing_required_key_is_an_error() {
        let text = "implementation.cmd=./sidecar.exe\nipc.mode=pipe\n";
        assert!(matches!(
            DriverConfig::parse(text),
            Err(ConfigError::MissingProperty("protocol.type"))
        ));
    }

    #[test]
    fn empty_value_counts_as_missing() {
        let text = "implementation.cmd=\nprotocol.type=protobuf\nipc.mode=pipe\n";
        assert!(matches!(
            DriverConfig::parse(text),
            Err(ConfigError::MissingProperty("implementation.cmd"))
        ));
    }

    #[test]
    fn env_override_is_the_first_candidate_and_required() {
        // SAFETY: single-threaded test with a unique variable name.
        unsafe { std::env::set_var(CONFIG_PATH_ENV, r"C:\injected\driver.properties") };
        let candidates = config_candidates();
        assert_eq!(
            candidates.first().map(PathBuf::as_path),
            Some(std::path::Path::new(r"C:\injected\driver.properties"))
        );

        // A configured-but-missing file must not fall through to another
        // candidate.
        let temp = tempfile::tempdir().expect("tempdir");
        let missing = temp.path().join("missing.properties");
        // SAFETY: as above.
        unsafe { std::env::set_var(CONFIG_PATH_ENV, &missing) };
        assert!(matches!(DriverConfig::load(), Err(ConfigError::Io { .. })));

        // SAFETY: as above.
        unsafe { std::env::remove_var(CONFIG_PATH_ENV) };
    }

    #[test]
    fn decodes_utf16_and_utf8_bom_text() {
        let text = "implementation.cmd=./sidecar.exe\nprotocol.type=protobuf\nipc.mode=pipe\n";

        let mut utf8 = vec![0xEF, 0xBB, 0xBF];
        utf8.extend_from_slice(text.as_bytes());
        assert_eq!(decode_text(&utf8), text);

        let mut utf16_le = vec![0xFF, 0xFE];
        utf16_le.extend(text.encode_utf16().flat_map(u16::to_le_bytes));
        assert_eq!(decode_text(&utf16_le), text);

        let mut utf16_be = vec![0xFE, 0xFF];
        utf16_be.extend(text.encode_utf16().flat_map(u16::to_be_bytes));
        assert_eq!(decode_text(&utf16_be), text);

        assert_eq!(decode_text(text.as_bytes()), text);
    }
}
