//! Driver configuration: discovery, the registry driver entry, and parsing.
//!
//! The property-file format is a small `key=value` subset: `#` comments,
//! surrounding whitespace trimmed, last duplicate wins. There are no escapes,
//! `:` separators, or continuations.
//!
//! Discovery order (highest precedence first):
//! 1. `FLEX_ODBC_CONFIG` (test/deployment override; when set, this exact file
//!    must exist and be readable)
//! 2. `HKLM\SOFTWARE\ODBC\ODBCINST.INI\Flex ODBC` (64-bit view), with the
//!    `SidecarCommand`, `ProtocolType`, and `IpcMode` values
//! 3. `<dll dir>\config\driver.properties`
//! 4. `<dll dir>\driver.properties`
//!
//! A present driver key that omits a value falls through to the property file
//! for that value. Only `HKLM` is read: `SidecarCommand` names an executable, so
//! a user-writable `HKCU` value would be an execution path.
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

/// Driver name registered by a setup DLL or installer. The registry driver
/// entry lives under `ODBCINST.INI\<DRIVER_NAME>`.
pub const DRIVER_NAME: &str = "Flex ODBC";

pub const REGISTRY_SIDECAR_COMMAND: &str = "SidecarCommand";
pub const REGISTRY_PROTOCOL_TYPE: &str = "ProtocolType";
pub const REGISTRY_IPC_MODE: &str = "IpcMode";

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
    /// Path relative sidecar commands resolve against first: the property file
    /// that was consulted, or the DLL directory when only the registry supplied
    /// values.
    pub path: PathBuf,
}

/// The `ODBCINST.INI` driver entry to read.
///
/// Production always passes `HKLM` and `SOFTWARE\ODBC\ODBCINST.INI\Flex ODBC`.
/// Tests inject `HKCU` and a throwaway key so they never touch machine state.
#[derive(Debug, Clone)]
struct RegistryLocation {
    #[cfg(windows)]
    root: windows_sys::Win32::System::Registry::HKEY,
    hive: &'static str,
    path: String,
}

impl RegistryLocation {
    fn production() -> Self {
        #[cfg(windows)]
        {
            use windows_sys::Win32::System::Registry::HKEY_LOCAL_MACHINE;
            Self {
                root: HKEY_LOCAL_MACHINE,
                hive: "HKLM",
                path: format!(r"SOFTWARE\ODBC\ODBCINST.INI\{DRIVER_NAME}"),
            }
        }
        #[cfg(not(windows))]
        {
            Self {
                hive: "HKLM",
                path: format!(r"SOFTWARE\ODBC\ODBCINST.INI\{DRIVER_NAME}"),
            }
        }
    }

    fn display(&self) -> String {
        format!(r"{}\{}", self.hive, self.path)
    }
}

/// Registry values read from the driver entry. Each is optional because a
/// partial key falls through to the property file.
#[derive(Debug, Default, Clone)]
struct RegistryValues {
    sidecar_command: Option<String>,
    protocol_type: Option<String>,
    ipc_mode: Option<String>,
}

impl RegistryValues {
    fn has_any_value(&self) -> bool {
        [&self.sidecar_command, &self.protocol_type, &self.ipc_mode]
            .into_iter()
            .any(|value| value.as_deref().is_some_and(|value| !value.is_empty()))
    }
}

impl DriverConfig {
    pub fn load() -> Result<LoadedConfig, ConfigError> {
        Self::load_with(&RegistryLocation::production(), &file_candidates())
    }

    fn load_with(
        registry: &RegistryLocation,
        candidates: &[PathBuf],
    ) -> Result<LoadedConfig, ConfigError> {
        // An explicitly selected configuration must be the one that is used: a
        // typo in FLEX_ODBC_CONFIG is an error, not a reason to load another
        // file, and it overrides the registry.
        if let Some(value) = std::env::var_os(CONFIG_PATH_ENV).filter(|value| !value.is_empty()) {
            let path = PathBuf::from(value);
            let text = read_text(&path)?;
            return Ok(LoadedConfig {
                config: Self::parse(&text)?,
                path,
            });
        }

        let registry_values = read_registry(registry)?;
        let file = read_first_existing(candidates)?;
        if !registry_values.has_any_value() && file.is_none() {
            return Err(ConfigError::NotFound {
                searched: candidates.to_vec(),
            });
        }

        let properties = file.as_ref().map(|(_, text)| parse_properties(text));
        let config = Self::resolve(&registry_values, properties.as_ref())?;
        let path = file
            .map(|(path, _)| path)
            .unwrap_or_else(default_config_path);
        Ok(LoadedConfig { config, path })
    }

    pub fn parse(text: &str) -> Result<Self, ConfigError> {
        let properties = parse_properties(text);
        Self::resolve(&RegistryValues::default(), Some(&properties))
    }

    /// Merge the registry values over the property file. Registry values win
    /// per key; `ipc.timeout.ms` has no registry value and comes from the file.
    fn resolve(
        registry: &RegistryValues,
        properties: Option<&HashMap<String, String>>,
    ) -> Result<Self, ConfigError> {
        let file_value = |key: &str| {
            properties
                .and_then(|properties| properties.get(key))
                .map(String::as_str)
                .filter(|value| !value.is_empty())
        };
        fn registry_value(value: &Option<String>) -> Option<&str> {
            value.as_deref().filter(|value| !value.is_empty())
        }

        let required = |registry_value: Option<&str>, key: &'static str| {
            registry_value
                .or_else(|| file_value(key))
                .map(str::to_owned)
                .ok_or(ConfigError::MissingProperty(key))
        };

        let ipc_timeout_ms =
            match properties.and_then(|properties| properties.get("ipc.timeout.ms")) {
                None => DEFAULT_IPC_TIMEOUT_MS,
                Some(value) => value
                    .parse::<u64>()
                    .map_err(|_| ConfigError::InvalidIpcTimeout(value.to_owned()))?,
            };

        Ok(Self {
            implementation_cmd: required(
                registry_value(&registry.sidecar_command),
                "implementation.cmd",
            )?,
            protocol_type: required(registry_value(&registry.protocol_type), "protocol.type")?,
            ipc_mode: required(registry_value(&registry.ipc_mode), "ipc.mode")?,
            ipc_timeout_ms,
        })
    }
}

fn parse_properties(text: &str) -> HashMap<String, String> {
    // Tolerate a UTF-8 BOM from files saved by Windows editors.
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);

    let mut properties = HashMap::new();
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
    properties
}

/// Every location that will be checked, in order.
pub fn config_candidates() -> Vec<PathBuf> {
    let mut candidates = Vec::new();

    if let Some(path) = std::env::var_os(CONFIG_PATH_ENV).filter(|value| !value.is_empty()) {
        candidates.push(PathBuf::from(path));
    }

    candidates.extend(file_candidates());
    candidates
}

/// The property-file candidates used when `FLEX_ODBC_CONFIG` is unset.
fn file_candidates() -> Vec<PathBuf> {
    let mut candidates = Vec::new();
    if let Some(dir) = platform::current_module_dir() {
        candidates.push(dir.join("config").join(CONFIG_FILE));
        candidates.push(dir.join(CONFIG_FILE));
    }
    candidates
}

/// Base directory for a relative sidecar command when only the registry
/// supplies configuration.
fn default_config_path() -> PathBuf {
    platform::current_module_dir()
        .map(|dir| dir.join(CONFIG_FILE))
        .unwrap_or_default()
}

fn read_first_existing(candidates: &[PathBuf]) -> Result<Option<(PathBuf, String)>, ConfigError> {
    for path in candidates {
        if path.is_file() {
            return Ok(Some((path.clone(), read_text(path)?)));
        }
    }
    Ok(None)
}

#[cfg(windows)]
fn read_registry(location: &RegistryLocation) -> Result<RegistryValues, ConfigError> {
    use registry::RegistryValueError;

    let Some(key) = registry::open(location.root, &location.path).map_err(|code| {
        ConfigError::RegistryOpen {
            key: location.display(),
            code,
        }
    })?
    else {
        return Ok(RegistryValues::default());
    };

    let read = |name: &'static str| -> Result<Option<String>, ConfigError> {
        registry::read_string(key.handle(), name).map_err(|error| match error {
            RegistryValueError::Read(code) => ConfigError::RegistryRead {
                key: location.display(),
                value: name,
                code,
            },
            RegistryValueError::Type(kind) => ConfigError::RegistryType {
                key: location.display(),
                value: name,
                kind,
            },
        })
    };

    Ok(RegistryValues {
        sidecar_command: read(REGISTRY_SIDECAR_COMMAND)?,
        protocol_type: read(REGISTRY_PROTOCOL_TYPE)?,
        ipc_mode: read(REGISTRY_IPC_MODE)?,
    })
}

#[cfg(not(windows))]
fn read_registry(_location: &RegistryLocation) -> Result<RegistryValues, ConfigError> {
    Ok(RegistryValues::default())
}

/// The only code that touches the Windows registry. Values are read from the
/// 64-bit view; the production location is always `HKLM`.
#[cfg(windows)]
mod registry {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;

    use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS, WIN32_ERROR};
    use windows_sys::Win32::System::Registry::{
        HKEY, KEY_READ, KEY_WOW64_64KEY, REG_EXPAND_SZ, REG_SZ, RegCloseKey, RegOpenKeyExW,
        RegQueryValueExW,
    };

    const READ_ACCESS: u32 = KEY_READ | KEY_WOW64_64KEY;

    fn wide(text: &str) -> Vec<u16> {
        OsStr::new(text)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect()
    }

    pub(super) struct Key(HKEY);

    impl Key {
        pub(super) fn handle(&self) -> HKEY {
            self.0
        }
    }

    impl Drop for Key {
        fn drop(&mut self) {
            // SAFETY: `self.0` came from RegOpenKeyExW/RegCreateKeyExW and is
            // closed exactly once here.
            unsafe { RegCloseKey(self.0) };
        }
    }

    pub(super) fn open(root: HKEY, path: &str) -> Result<Option<Key>, WIN32_ERROR> {
        let path = wide(path);
        let mut key: HKEY = std::ptr::null_mut();
        // SAFETY: `path` is NUL-terminated and `key` is writable.
        let status = unsafe { RegOpenKeyExW(root, path.as_ptr(), 0, READ_ACCESS, &mut key) };
        match status {
            ERROR_SUCCESS => Ok(Some(Key(key))),
            ERROR_FILE_NOT_FOUND => Ok(None),
            code => Err(code),
        }
    }

    pub(super) enum RegistryValueError {
        Read(WIN32_ERROR),
        Type(u32),
    }

    pub(super) fn read_string(key: HKEY, name: &str) -> Result<Option<String>, RegistryValueError> {
        let name = wide(name);
        let mut kind = 0u32;
        let mut size = 0u32;
        // SAFETY: a null data pointer with a zero size asks for the type and
        // required byte length.
        let status = unsafe {
            RegQueryValueExW(
                key,
                name.as_ptr(),
                std::ptr::null(),
                &mut kind,
                std::ptr::null_mut(),
                &mut size,
            )
        };
        match status {
            ERROR_FILE_NOT_FOUND => return Ok(None),
            ERROR_SUCCESS => {}
            code => return Err(RegistryValueError::Read(code)),
        }
        if kind != REG_SZ && kind != REG_EXPAND_SZ {
            return Err(RegistryValueError::Type(kind));
        }

        let mut bytes = vec![0u8; size as usize];
        // SAFETY: `bytes` is writable for `size` bytes.
        let status = unsafe {
            RegQueryValueExW(
                key,
                name.as_ptr(),
                std::ptr::null(),
                &mut kind,
                bytes.as_mut_ptr(),
                &mut size,
            )
        };
        if status != ERROR_SUCCESS {
            return Err(RegistryValueError::Read(status));
        }
        bytes.truncate(size as usize);

        let text = decode_utf16(&bytes);
        Ok(Some(if kind == REG_EXPAND_SZ {
            expand(&text)
        } else {
            text
        }))
    }

    fn decode_utf16(bytes: &[u8]) -> String {
        let units: Vec<u16> = bytes
            .chunks_exact(2)
            .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
            .collect();
        let end = units
            .iter()
            .position(|&unit| unit == 0)
            .unwrap_or(units.len());
        String::from_utf16_lossy(&units[..end])
    }

    fn expand(text: &str) -> String {
        use windows_sys::Win32::System::Environment::ExpandEnvironmentStringsW;

        let source = wide(text);
        // SAFETY: `source` is NUL-terminated; a null destination with a zero
        // size asks for the required length.
        let needed = unsafe { ExpandEnvironmentStringsW(source.as_ptr(), std::ptr::null_mut(), 0) };
        if needed == 0 {
            return text.to_owned();
        }

        let mut buffer = vec![0u16; needed as usize];
        // SAFETY: `buffer` is writable for `buffer.len()` UTF-16 units.
        let written = unsafe {
            ExpandEnvironmentStringsW(source.as_ptr(), buffer.as_mut_ptr(), buffer.len() as u32)
        };
        if written == 0 || written as usize > buffer.len() {
            return text.to_owned();
        }
        buffer.truncate(written as usize - 1);
        String::from_utf16_lossy(&buffer)
    }

    /// Create `path` under `root` for a test. Intermediates are created one
    /// component at a time so the helper does not rely on `RegCreateKeyExW`
    /// creating a missing parent.
    #[cfg(test)]
    pub(super) fn create(root: HKEY, path: &str) -> Result<Key, WIN32_ERROR> {
        use windows_sys::Win32::System::Registry::{
            KEY_WRITE, REG_OPTION_NON_VOLATILE, RegCreateKeyExW,
        };

        let mut current = root;
        let mut leaf = None;
        for component in path.split('\\').filter(|component| !component.is_empty()) {
            let component = wide(component);
            let mut key: HKEY = std::ptr::null_mut();
            let mut disposition = 0u32;
            // SAFETY: `component` is NUL-terminated, the optional class and
            // security pointers are null, and `key`/`disposition` are writable.
            let status = unsafe {
                RegCreateKeyExW(
                    current,
                    component.as_ptr(),
                    0,
                    std::ptr::null(),
                    REG_OPTION_NON_VOLATILE,
                    KEY_READ | KEY_WRITE | KEY_WOW64_64KEY,
                    std::ptr::null(),
                    &mut key,
                    &mut disposition,
                )
            };
            if status != ERROR_SUCCESS {
                return Err(status);
            }
            // Dropping the previous handle is safe: `current` is updated to the
            // new key first.
            leaf = Some(Key(key));
            current = key;
        }
        leaf.ok_or(ERROR_FILE_NOT_FOUND)
    }

    #[cfg(test)]
    pub(super) fn write_string(key: HKEY, name: &str, value: &str) -> Result<(), WIN32_ERROR> {
        use windows_sys::Win32::System::Registry::RegSetValueExW;

        let name = wide(name);
        let data: Vec<u16> = OsStr::new(value)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        // SAFETY: `name` is NUL-terminated and `data` is a UTF-16 buffer of the
        // reported byte length.
        let status = unsafe {
            RegSetValueExW(
                key,
                name.as_ptr(),
                0,
                REG_SZ,
                data.as_ptr().cast(),
                (data.len() * std::mem::size_of::<u16>()) as u32,
            )
        };
        if status == ERROR_SUCCESS {
            Ok(())
        } else {
            Err(status)
        }
    }

    #[cfg(test)]
    pub(super) fn delete_tree(root: HKEY, path: &str) -> Result<(), WIN32_ERROR> {
        use windows_sys::Win32::System::Registry::RegDeleteTreeW;

        let path = wide(path);
        // SAFETY: `path` is NUL-terminated and `root` is a valid hive handle.
        let status = unsafe { RegDeleteTreeW(root, path.as_ptr()) };
        match status {
            ERROR_SUCCESS | ERROR_FILE_NOT_FOUND => Ok(()),
            code => Err(code),
        }
    }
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

    /// Clears `FLEX_ODBC_CONFIG`, which is process-global. Tests run with
    /// `--test-threads=1`, and the guard stops a failing test from leaking the
    /// variable into the next one.
    struct EnvGuard;

    impl EnvGuard {
        fn clear() -> Self {
            // SAFETY: configuration tests are serialized by --test-threads=1.
            unsafe { std::env::remove_var(CONFIG_PATH_ENV) };
            Self
        }
    }

    impl Drop for EnvGuard {
        fn drop(&mut self) {
            // SAFETY: as above.
            unsafe { std::env::remove_var(CONFIG_PATH_ENV) };
        }
    }

    /// A throwaway `HKCU\SOFTWARE\FlexOdbcTests\...` key. It is removed on
    /// drop, so a failed assertion still cleans up.
    #[cfg(windows)]
    struct TestKey {
        location: RegistryLocation,
        path: String,
        key: registry::Key,
    }

    #[cfg(windows)]
    impl TestKey {
        fn create() -> Self {
            use std::sync::atomic::{AtomicUsize, Ordering};
            use windows_sys::Win32::System::Registry::HKEY_CURRENT_USER;

            static NEXT: AtomicUsize = AtomicUsize::new(0);
            let path = format!(
                r"SOFTWARE\FlexOdbcTests\test-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            );
            let key = registry::create(HKEY_CURRENT_USER, &path).expect(
                "create the HKCU test key; the test needs permission to create keys under \
                 HKCU\\SOFTWARE\\FlexOdbcTests",
            );
            Self {
                location: RegistryLocation {
                    root: HKEY_CURRENT_USER,
                    hive: "HKCU",
                    path: path.clone(),
                },
                path,
                key,
            }
        }

        fn set(&self, name: &str, value: &str) {
            registry::write_string(self.key.handle(), name, value)
                .unwrap_or_else(|code| panic!("write registry value {name}: Windows error {code}"));
        }

        fn location(&self) -> &RegistryLocation {
            &self.location
        }
    }

    #[cfg(windows)]
    impl Drop for TestKey {
        fn drop(&mut self) {
            let _ = registry::delete_tree(self.location.root, &self.path);
        }
    }

    #[cfg(windows)]
    fn write_properties(dir: &Path, text: &str) -> PathBuf {
        let path = dir.join(CONFIG_FILE);
        std::fs::write(&path, text).expect("write driver.properties");
        path
    }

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

    #[cfg(windows)]
    #[test]
    fn registry_only_resolution_uses_no_property_file() {
        let _env = EnvGuard::clear();
        let key = TestKey::create();
        key.set(REGISTRY_SIDECAR_COMMAND, r"C:\sidecars\mock.exe");
        key.set(REGISTRY_PROTOCOL_TYPE, "protobuf");
        key.set(REGISTRY_IPC_MODE, "pipe");

        let loaded = DriverConfig::load_with(key.location(), &[]).expect("load");
        assert_eq!(loaded.config.implementation_cmd, r"C:\sidecars\mock.exe");
        assert_eq!(loaded.config.protocol_type, "protobuf");
        assert_eq!(loaded.config.ipc_mode, "pipe");
        assert_eq!(loaded.config.ipc_timeout_ms, DEFAULT_IPC_TIMEOUT_MS);
    }

    #[cfg(windows)]
    #[test]
    fn registry_values_take_precedence_over_driver_properties() {
        let _env = EnvGuard::clear();
        let key = TestKey::create();
        key.set(REGISTRY_SIDECAR_COMMAND, "registry-sidecar.exe");
        key.set(REGISTRY_PROTOCOL_TYPE, "protobuf");
        key.set(REGISTRY_IPC_MODE, "pipe");

        let dir = tempfile::tempdir().expect("tempdir");
        let file = write_properties(
            dir.path(),
            "implementation.cmd=file-sidecar.exe\nprotocol.type=file-protocol\n\
             ipc.mode=file-ipc\nipc.timeout.ms=1234\n",
        );

        let loaded = DriverConfig::load_with(key.location(), &[file]).expect("load");
        assert_eq!(loaded.config.implementation_cmd, "registry-sidecar.exe");
        assert_eq!(loaded.config.protocol_type, "protobuf");
        assert_eq!(loaded.config.ipc_mode, "pipe");
        // `ipc.timeout.ms` stays file-only even when the registry wins the rest.
        assert_eq!(loaded.config.ipc_timeout_ms, 1234);
    }

    #[cfg(windows)]
    #[test]
    fn flex_odbc_config_still_wins_and_is_strict() {
        let _env = EnvGuard::clear();
        let key = TestKey::create();
        key.set(REGISTRY_SIDECAR_COMMAND, "registry-sidecar.exe");
        key.set(REGISTRY_PROTOCOL_TYPE, "protobuf");
        key.set(REGISTRY_IPC_MODE, "pipe");

        let dir = tempfile::tempdir().expect("tempdir");
        let file = write_properties(
            dir.path(),
            "implementation.cmd=env-sidecar.exe\nprotocol.type=protobuf\nipc.mode=pipe\n",
        );
        // SAFETY: configuration tests are serialized by --test-threads=1.
        unsafe { std::env::set_var(CONFIG_PATH_ENV, &file) };

        let loaded = DriverConfig::load_with(key.location(), &[]).expect("load");
        assert_eq!(loaded.config.implementation_cmd, "env-sidecar.exe");
        assert_eq!(loaded.path, file);

        // A configured-but-missing file is an error even with a complete
        // registry entry: the registry is not a fallback for a typo.
        let missing = dir.path().join("missing.properties");
        // SAFETY: as above.
        unsafe { std::env::set_var(CONFIG_PATH_ENV, &missing) };
        assert!(matches!(
            DriverConfig::load_with(key.location(), &[]),
            Err(ConfigError::Io { .. })
        ));
    }

    #[cfg(windows)]
    #[test]
    fn partial_registry_falls_through_to_driver_properties() {
        let _env = EnvGuard::clear();
        let key = TestKey::create();
        key.set(REGISTRY_SIDECAR_COMMAND, "registry-sidecar.exe");

        let dir = tempfile::tempdir().expect("tempdir");
        let file = write_properties(
            dir.path(),
            "implementation.cmd=file-sidecar.exe\nprotocol.type=protobuf\nipc.mode=pipe\n",
        );

        let loaded = DriverConfig::load_with(key.location(), &[file]).expect("load");
        assert_eq!(loaded.config.implementation_cmd, "registry-sidecar.exe");
        assert_eq!(loaded.config.protocol_type, "protobuf");
        assert_eq!(loaded.config.ipc_mode, "pipe");
    }

    #[cfg(windows)]
    #[test]
    fn partial_registry_without_a_file_reports_the_missing_property() {
        let _env = EnvGuard::clear();
        let key = TestKey::create();
        key.set(REGISTRY_SIDECAR_COMMAND, "registry-sidecar.exe");

        assert!(matches!(
            DriverConfig::load_with(key.location(), &[]),
            Err(ConfigError::MissingProperty("protocol.type"))
        ));
    }

    #[cfg(windows)]
    #[test]
    fn invalid_transport_values_are_carried_through_unchanged() {
        // `alloc_env` rejects these after the load, exactly as it does for
        // values from driver.properties; the resolver must not normalize or
        // drop them.
        let _env = EnvGuard::clear();
        let key = TestKey::create();
        key.set(REGISTRY_SIDECAR_COMMAND, "sidecar.exe");
        key.set(REGISTRY_PROTOCOL_TYPE, "carrier-pigeon");
        key.set(REGISTRY_IPC_MODE, "socket");

        let loaded = DriverConfig::load_with(key.location(), &[]).expect("load");
        assert_eq!(loaded.config.protocol_type, "carrier-pigeon");
        assert_eq!(loaded.config.ipc_mode, "socket");
    }

    #[cfg(windows)]
    #[test]
    fn test_key_is_removed_when_dropped() {
        use windows_sys::Win32::System::Registry::HKEY_CURRENT_USER;

        let path = {
            let key = TestKey::create();
            key.set(REGISTRY_SIDECAR_COMMAND, "sidecar.exe");
            key.path.clone()
        };

        assert!(matches!(registry::open(HKEY_CURRENT_USER, &path), Ok(None)));
    }
}
