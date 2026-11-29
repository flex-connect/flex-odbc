//! `driver.properties` discovery and parsing.
//!
//! The format is the small subset the C++ reader supported: `key=value`, `#`
//! comments, surrounding whitespace trimmed, last duplicate wins. There are no
//! escapes, `:` separators, or continuations.
//!
//! Discovery order (first existing file wins):
//! 1. `FLEX_ODBC_CONFIG` (test/deployment override)
//! 2. `<dll dir>\config\driver.properties`
//! 3. `<dll dir>\driver.properties`
//! 4. `<cwd>\config\driver.properties`
//! 5. `<cwd>\driver.properties`

use std::collections::HashMap;
use std::path::PathBuf;

use crate::error::ConfigError;
use crate::platform;

pub const CONFIG_FILE: &str = "driver.properties";
pub const CONFIG_PATH_ENV: &str = "FLEX_ODBC_CONFIG";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DriverConfig {
    /// Shell command that starts the sidecar.
    pub implementation_cmd: String,
    /// Wire protocol name; only `protobuf` is meaningful today.
    pub protocol_type: String,
    /// Transport; only `pipe` is implemented.
    pub ipc_mode: String,
}

#[derive(Debug, Clone)]
pub struct LoadedConfig {
    pub config: DriverConfig,
    /// Path the values came from; relative sidecar commands resolve against its
    /// directory.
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

        Ok(Self {
            implementation_cmd: required("implementation.cmd")?,
            protocol_type: required("protocol.type")?,
            ipc_mode: required("ipc.mode")?,
        })
    }
}

/// Every location that will be checked, in order.
pub fn config_candidates() -> Vec<PathBuf> {
    let mut candidates = Vec::new();

    if let Some(path) = std::env::var_os(CONFIG_PATH_ENV) {
        candidates.push(PathBuf::from(path));
    }

    if let Some(dir) = platform::current_module_dir() {
        candidates.push(dir.join("config").join(CONFIG_FILE));
        candidates.push(dir.join(CONFIG_FILE));
    }

    if let Ok(cwd) = std::env::current_dir() {
        candidates.push(cwd.join("config").join(CONFIG_FILE));
        candidates.push(cwd.join(CONFIG_FILE));
    }

    candidates
}

fn read_first_existing() -> Result<(PathBuf, String), ConfigError> {
    let candidates = config_candidates();
    for path in &candidates {
        if path.is_file() {
            let text = std::fs::read_to_string(path).map_err(|source| ConfigError::Io {
                path: path.clone(),
                source,
            })?;
            return Ok((path.clone(), text));
        }
    }
    Err(ConfigError::NotFound {
        searched: candidates,
    })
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
    fn env_override_is_the_first_candidate() {
        // SAFETY: single-threaded test with a unique variable name.
        unsafe { std::env::set_var(CONFIG_PATH_ENV, r"C:\injected\driver.properties") };
        let candidates = config_candidates();
        assert_eq!(
            candidates.first().map(PathBuf::as_path),
            Some(std::path::Path::new(r"C:\injected\driver.properties"))
        );
        // SAFETY: as above.
        unsafe { std::env::remove_var(CONFIG_PATH_ENV) };
    }
}
