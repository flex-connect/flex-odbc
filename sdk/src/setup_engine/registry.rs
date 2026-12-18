//! ODBC.INI registry persistence for setup.
//!
//! The layer mirrors `SQLWriteDSNToIni`/`SQLRemoveDSNFromIni`: a data source is
//! a section named after the DSN with a `Driver` value and its schema
//! properties, plus an entry in the `[ODBC Data Sources]` section. The
//! `Default` data source is the exception: its section is written but it is
//! not listed. User scope
//! lives in `HKCU\SOFTWARE\ODBC\ODBC.INI`, system scope in the `HKLM`
//! counterpart, both in the 64-bit registry view.
//!
//! Tests inject a root with [`ODBCINI_ROOT_ENV`], a registry path relative to
//! `HKCU`; both scopes are then mapped beneath it. The override exists so the
//! unit tests never touch, or need elevation for, a real data source.

use std::collections::BTreeMap;

use thiserror::Error;

use crate::platform::registry::{self, Root};
use crate::setup_engine::dsn::{self, ConnectionString, DsnError};

/// Test/deployment override: a registry path relative to `HKCU`.
pub const ODBCINI_ROOT_ENV: &str = "FLEX_ODBC_ODBCINI_ROOT";
/// The section listing data source names and driver descriptions.
pub const DATA_SOURCES: &str = "ODBC Data Sources";
/// The value naming a data source's driver.
pub const DRIVER_VALUE: &str = "Driver";

const PRODUCTION_PATH: &str = r"SOFTWARE\ODBC\ODBC.INI";

/// Which ODBC.INI a write targets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    User,
    System,
}

/// One data source section: its values in registry enumeration order.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DsnEntry {
    entries: Vec<(String, String)>,
}

impl DsnEntry {
    /// The value named `name`, compared case-insensitively.
    pub fn get(&self, name: &str) -> Option<&str> {
        self.entries
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }

    /// The section's `Driver` value.
    pub fn driver(&self) -> Option<&str> {
        self.get(DRIVER_VALUE)
    }

    /// Every value, in the order the section enumerates them.
    pub fn values(&self) -> impl Iterator<Item = (&str, &str)> {
        self.entries
            .iter()
            .map(|(name, value)| (name.as_str(), value.as_str()))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Location {
    root: Root,
    hive: &'static str,
    path: String,
}

impl Location {
    fn section(&self, name: &str) -> String {
        format!(r"{}\{}", self.path, name)
    }

    fn section_display(&self, name: &str) -> String {
        format!(r"{}\{}", self.hive, self.section(name))
    }
}

/// The user and system ODBC.INI locations.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OdbcIni {
    user: Location,
    system: Location,
}

impl OdbcIni {
    /// Resolve the two locations, honouring the injectable test root.
    pub fn from_env() -> Self {
        let root = std::env::var_os(ODBCINI_ROOT_ENV)
            .map(|value| value.to_string_lossy().trim_matches('\\').to_owned())
            .filter(|value| !value.is_empty());

        match root {
            Some(root) => Self {
                user: Location {
                    root: Root::CurrentUser,
                    hive: "HKCU",
                    path: format!(r"{root}\user"),
                },
                system: Location {
                    root: Root::CurrentUser,
                    hive: "HKCU",
                    path: format!(r"{root}\system"),
                },
            },
            None => Self {
                user: Location {
                    root: Root::CurrentUser,
                    hive: "HKCU",
                    path: PRODUCTION_PATH.to_owned(),
                },
                system: Location {
                    root: Root::LocalMachine,
                    hive: "HKLM",
                    path: PRODUCTION_PATH.to_owned(),
                },
            },
        }
    }

    fn location(&self, scope: Scope) -> &Location {
        match scope {
            Scope::User => &self.user,
            Scope::System => &self.system,
        }
    }

    /// The `[ODBC Data Sources]` map: data source name to driver description.
    /// A missing section is empty.
    pub fn data_sources(&self, scope: Scope) -> Result<BTreeMap<String, String>, RegistryError> {
        let location = self.location(scope);
        let path = location.section(DATA_SOURCES);
        let display = location.section_display(DATA_SOURCES);
        let Some(key) =
            registry::open(location.root, &path).map_err(|code| RegistryError::Open {
                key: display.clone(),
                code,
            })?
        else {
            return Ok(BTreeMap::new());
        };

        let names = registry::enum_value_names(&key).map_err(|code| RegistryError::Enum {
            key: display.clone(),
            code,
        })?;
        let mut sources = BTreeMap::new();
        for name in names {
            if let Some(value) = read_string(&key, &display, &name)? {
                sources.insert(name, value);
            }
        }
        Ok(sources)
    }

    /// Read one data source from `scope`. A missing section is `Ok(None)`.
    pub fn read_dsn_in(&self, scope: Scope, name: &str) -> Result<Option<DsnEntry>, RegistryError> {
        let location = self.location(scope);
        let path = location.section(name);
        let display = location.section_display(name);
        let Some(key) =
            registry::open(location.root, &path).map_err(|code| RegistryError::Open {
                key: display.clone(),
                code,
            })?
        else {
            return Ok(None);
        };

        let names = registry::enum_value_names(&key).map_err(|code| RegistryError::Enum {
            key: display.clone(),
            code,
        })?;
        let mut entry = DsnEntry::default();
        for value_name in names {
            if let Some(value) = read_string(&key, &display, &value_name)? {
                entry.entries.push((value_name, value));
            }
        }
        Ok(Some(entry))
    }

    /// Read a data source from the user scope, then the system scope. The two
    /// scopes are not merged.
    pub fn read_dsn(&self, name: &str) -> Result<Option<DsnEntry>, RegistryError> {
        if let Some(entry) = self.read_dsn_in(Scope::User, name)? {
            return Ok(Some(entry));
        }
        self.read_dsn_in(Scope::System, name)
    }

    /// Resolve the application's `DSN` keyword against ODBC.INI and return the
    /// canonical completed connection string.
    ///
    /// `None` means the input carries an explicit `DRIVER`, no usable `DSN`,
    /// names an unregistered data source, or the registry cannot be read; the
    /// caller forwards and echoes the input unchanged in every one of those
    /// cases. A blank `DSN` is treated as absent. Resolution reads only the
    /// parser and the registry: it never consults the setup schema.
    ///
    /// An explicit `DRIVER` suppresses the lookup entirely: the reference's
    /// Driver Guidelines say a driver that receives the `DRIVER` keyword cannot
    /// retrieve data-source information from the system information. Detection
    /// is presence-based and ASCII case-insensitive, so `DRIVER=` (blank) and
    /// either keyword order suppress. No ODBC.INI scope is read in that case.
    pub fn resolve(&self, input: &str) -> Option<String> {
        let explicit = ConnectionString::parse(input).ok()?;
        if explicit.get("DRIVER").is_some() {
            return None;
        }
        let name = explicit.dsn_name()?;
        if name.trim().is_empty() {
            return None;
        }
        let entry = self.read_dsn(name).ok()??;
        Some(dsn::complete_connection_string(&explicit, entry.values()))
    }

    /// Write `name` like `SQLWriteDSNToIni`: replace the whole section, set
    /// `Driver`, write `values`, and register the name in
    /// `[ODBC Data Sources]`. Other data sources are preserved.
    ///
    /// The `Default` data source (matched ASCII case-insensitively) is written
    /// as a section but is not listed in `[ODBC Data Sources]`: any stale
    /// listing is removed and the key is left absent when it does not exist.
    pub fn write_dsn(
        &self,
        scope: Scope,
        name: &str,
        driver: &str,
        values: &BTreeMap<String, String>,
    ) -> Result<(), RegistryError> {
        dsn::validate_dsn_name(name)?;
        if driver.trim().is_empty() {
            return Err(RegistryError::EmptyDriver);
        }

        let location = self.location(scope);
        let path = location.section(name);
        let display = location.section_display(name);

        // SQLWriteDSNToIni removes an existing entry before recreating it, so
        // stale values never survive a rewrite.
        registry::delete(location.root, &path).map_err(|code| RegistryError::DeleteKey {
            key: display.clone(),
            code,
        })?;
        let key = registry::create(location.root, &path).map_err(|code| RegistryError::Open {
            key: display.clone(),
            code,
        })?;

        registry::write_string(&key, DRIVER_VALUE, driver).map_err(|code| {
            RegistryError::Write {
                key: display.clone(),
                value: DRIVER_VALUE.to_owned(),
                code,
            }
        })?;
        for (value_name, value) in values {
            if value_name.is_empty() || value_name.eq_ignore_ascii_case(DRIVER_VALUE) {
                continue;
            }
            registry::write_string(&key, value_name, value).map_err(|code| {
                RegistryError::Write {
                    key: display.clone(),
                    value: value_name.clone(),
                    code,
                }
            })?;
        }

        let data_sources_path = location.section(DATA_SOURCES);
        let data_sources_display = location.section_display(DATA_SOURCES);
        if is_default_dsn(name) {
            // The Default data source is a specification subkey that is not
            // listed under `ODBC Data Sources`. Remove a stale listing, but do
            // not create the key when it is absent.
            registry::delete_value(location.root, &data_sources_path, name).map_err(|code| {
                RegistryError::DeleteValue {
                    key: data_sources_display,
                    value: name.to_owned(),
                    code,
                }
            })?;
        } else {
            let data_sources =
                registry::create(location.root, &data_sources_path).map_err(|code| {
                    RegistryError::Open {
                        key: data_sources_display.clone(),
                        code,
                    }
                })?;
            registry::write_string(&data_sources, name, driver).map_err(|code| {
                RegistryError::Write {
                    key: data_sources_display,
                    value: name.to_owned(),
                    code,
                }
            })?;
        }
        Ok(())
    }

    /// Remove a data source: its section and its `[ODBC Data Sources]` entry.
    /// Returns whether a section existed. Removing a missing data source is
    /// `Ok(false)` and leaves the other section alone.
    pub fn remove_dsn(&self, scope: Scope, name: &str) -> Result<bool, RegistryError> {
        dsn::validate_dsn_name(name)?;

        let location = self.location(scope);
        let path = location.section(name);
        let display = location.section_display(name);
        let existed = registry::open(location.root, &path)
            .map_err(|code| RegistryError::Open {
                key: display.clone(),
                code,
            })?
            .is_some();
        if !existed {
            return Ok(false);
        }

        let data_sources_path = location.section(DATA_SOURCES);
        let data_sources_display = location.section_display(DATA_SOURCES);
        registry::delete_value(location.root, &data_sources_path, name).map_err(|code| {
            RegistryError::DeleteValue {
                key: data_sources_display,
                value: name.to_owned(),
                code,
            }
        })?;
        registry::delete(location.root, &path)
            .map_err(|code| RegistryError::DeleteKey { key: display, code })?;
        Ok(true)
    }
}

/// Whether `name` is the reserved `Default` data source. Registry key and
/// value names are case-insensitive, so the match is ASCII case-insensitive.
fn is_default_dsn(name: &str) -> bool {
    name.eq_ignore_ascii_case("Default")
}

fn read_string(
    key: &registry::Key,
    display: &str,
    name: &str,
) -> Result<Option<String>, RegistryError> {
    registry::read_string(key, name).map_err(|error| match error {
        registry::RegistryValueError::Read(code) => RegistryError::Read {
            key: display.to_owned(),
            value: name.to_owned(),
            code,
        },
        registry::RegistryValueError::Type(kind) => RegistryError::Type {
            key: display.to_owned(),
            value: name.to_owned(),
            kind,
        },
    })
}

/// An ODBC.INI persistence failure. A missing key or value is never an error
/// where the operation is a read or an idempotent delete.
#[derive(Debug, Error)]
pub enum RegistryError {
    #[error("could not open registry key {key}: Windows error {code}")]
    Open { key: String, code: u32 },

    #[error("could not read registry value '{value}' from {key}: Windows error {code}")]
    Read {
        key: String,
        value: String,
        code: u32,
    },

    #[error("registry value '{value}' in {key} is not a string (type {kind})")]
    Type {
        key: String,
        value: String,
        kind: u32,
    },

    #[error("could not write registry value '{value}' in {key}: Windows error {code}")]
    Write {
        key: String,
        value: String,
        code: u32,
    },

    #[error("could not delete registry key {key}: Windows error {code}")]
    DeleteKey { key: String, code: u32 },

    #[error("could not delete registry value '{value}' from {key}: Windows error {code}")]
    DeleteValue {
        key: String,
        value: String,
        code: u32,
    },

    #[error("could not enumerate registry key {key}: Windows error {code}")]
    Enum { key: String, code: u32 },

    #[error(transparent)]
    InvalidName(#[from] DsnError),

    #[error("the driver description is empty")]
    EmptyDriver,
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;

    /// Clears or sets [`ODBCINI_ROOT_ENV`] and restores the previous value.
    struct EnvGuard {
        previous: Option<std::ffi::OsString>,
    }

    impl EnvGuard {
        fn set(value: &str) -> Self {
            let previous = std::env::var_os(ODBCINI_ROOT_ENV);
            // SAFETY: registry tests run serially (--test-threads=1).
            unsafe { std::env::set_var(ODBCINI_ROOT_ENV, value) };
            Self { previous }
        }

        fn clear() -> Self {
            let previous = std::env::var_os(ODBCINI_ROOT_ENV);
            // SAFETY: as above.
            unsafe { std::env::remove_var(ODBCINI_ROOT_ENV) };
            Self { previous }
        }
    }

    impl Drop for EnvGuard {
        fn drop(&mut self) {
            // SAFETY: as above.
            unsafe {
                match self.previous.take() {
                    Some(value) => std::env::set_var(ODBCINI_ROOT_ENV, value),
                    None => std::env::remove_var(ODBCINI_ROOT_ENV),
                }
            }
        }
    }

    /// A unique `HKCU\SOFTWARE\FlexOdbcTests\setup-...` tree, removed on drop.
    struct TestRoot(String);

    impl TestRoot {
        fn new() -> Self {
            static NEXT: AtomicUsize = AtomicUsize::new(0);
            Self(format!(
                r"SOFTWARE\FlexOdbcTests\setup-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ))
        }
    }

    impl Drop for TestRoot {
        fn drop(&mut self) {
            registry::delete(Root::CurrentUser, &self.0).unwrap_or(());
        }
    }

    fn fixture() -> (OdbcIni, TestRoot, EnvGuard) {
        let root = TestRoot::new();
        let env = EnvGuard::set(&root.0);
        let ini = OdbcIni::from_env();
        (ini, root, env)
    }

    fn values(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
        pairs
            .iter()
            .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
            .collect()
    }

    #[test]
    fn default_roots_are_the_production_locations() {
        let _env = EnvGuard::clear();
        let ini = OdbcIni::from_env();
        assert_eq!(
            ini.user,
            Location {
                root: Root::CurrentUser,
                hive: "HKCU",
                path: PRODUCTION_PATH.to_owned(),
            }
        );
        assert_eq!(
            ini.system,
            Location {
                root: Root::LocalMachine,
                hive: "HKLM",
                path: PRODUCTION_PATH.to_owned(),
            }
        );
    }

    #[test]
    fn override_maps_both_scopes_beneath_the_hkcu_root() {
        let root = TestRoot::new();
        let _env = EnvGuard::set(&format!(r"\{}\", root.0));
        let _root = root;
        let ini = OdbcIni::from_env();
        assert_eq!(ini.user.root, Root::CurrentUser);
        assert_eq!(ini.system.root, Root::CurrentUser);
        assert_eq!(ini.user.path, format!(r"{}\user", _root.0));
        assert_eq!(ini.system.path, format!(r"{}\system", _root.0));
        assert_eq!(ini.user.hive, "HKCU");
        assert_eq!(ini.system.hive, "HKCU");
    }

    #[test]
    fn write_dsn_creates_the_section_driver_and_values() {
        let (ini, _root, _env) = fixture();
        ini.write_dsn(
            Scope::User,
            "Sales",
            "Sample Driver",
            &values(&[("Database", "sales-db"), ("Server", "localhost")]),
        )
        .expect("write");

        let entry = ini
            .read_dsn_in(Scope::User, "Sales")
            .expect("read")
            .expect("present");
        assert_eq!(entry.driver(), Some("Sample Driver"));
        assert_eq!(entry.get("Database"), Some("sales-db"));
        assert_eq!(entry.get("Server"), Some("localhost"));
    }

    #[test]
    fn write_dsn_registers_the_data_source_description() {
        let (ini, _root, _env) = fixture();
        ini.write_dsn(Scope::User, "Sales", "Sample Driver", &BTreeMap::new())
            .expect("write");

        let sources = ini.data_sources(Scope::User).expect("sources");
        assert_eq!(
            sources.get("Sales").map(String::as_str),
            Some("Sample Driver")
        );
    }

    #[test]
    fn write_dsn_replaces_an_existing_section() {
        let (ini, _root, _env) = fixture();
        ini.write_dsn(
            Scope::User,
            "Sales",
            "Sample Driver",
            &values(&[("Stale", "old"), ("Database", "old-db")]),
        )
        .expect("first write");
        ini.write_dsn(
            Scope::User,
            "Sales",
            "Sample Driver",
            &values(&[("Database", "new-db")]),
        )
        .expect("second write");

        let entry = ini
            .read_dsn_in(Scope::User, "Sales")
            .expect("read")
            .expect("present");
        assert_eq!(entry.get("Database"), Some("new-db"));
        assert_eq!(entry.get("Stale"), None);
    }

    #[test]
    fn write_dsn_updates_the_description_and_preserves_other_sources() {
        let (ini, _root, _env) = fixture();
        ini.write_dsn(Scope::User, "First", "Driver A", &BTreeMap::new())
            .expect("first");
        ini.write_dsn(Scope::User, "Second", "Driver B", &BTreeMap::new())
            .expect("second");
        ini.write_dsn(Scope::User, "First", "Driver A2", &BTreeMap::new())
            .expect("rewrite");

        let sources = ini.data_sources(Scope::User).expect("sources");
        assert_eq!(sources.get("First").map(String::as_str), Some("Driver A2"));
        assert_eq!(sources.get("Second").map(String::as_str), Some("Driver B"));
    }

    #[test]
    fn write_default_dsn_creates_the_section_and_driver() {
        let (ini, _root, _env) = fixture();
        ini.write_dsn(
            Scope::User,
            "Default",
            "Sample Driver",
            &values(&[("Server", "localhost")]),
        )
        .expect("write");

        let entry = ini
            .read_dsn_in(Scope::User, "Default")
            .expect("read")
            .expect("present");
        assert_eq!(entry.driver(), Some("Sample Driver"));
        assert_eq!(entry.get("Server"), Some("localhost"));
    }

    #[test]
    fn write_default_dsn_is_not_listed_in_data_sources() {
        let (ini, _root, _env) = fixture();
        ini.write_dsn(Scope::User, "Default", "Sample Driver", &BTreeMap::new())
            .expect("write");

        assert!(ini.data_sources(Scope::User).expect("sources").is_empty());
        let path = format!(r"{}\{}", ini.user.path, DATA_SOURCES);
        assert!(
            registry::open(Root::CurrentUser, &path)
                .expect("open")
                .is_none()
        );
    }

    #[test]
    fn write_default_dsn_matches_case_insensitively() {
        let (ini, _root, _env) = fixture();
        for name in ["Default", "DEFAULT", "default"] {
            ini.write_dsn(Scope::User, name, "Sample Driver", &BTreeMap::new())
                .expect("write");
            assert!(ini.data_sources(Scope::User).expect("sources").is_empty());
            for read in ["Default", "DEFAULT", "default"] {
                assert_eq!(
                    ini.read_dsn_in(Scope::User, read)
                        .expect("read")
                        .expect("present")
                        .driver(),
                    Some("Sample Driver")
                );
            }
        }
    }

    #[test]
    fn write_default_dsn_removes_a_stale_data_sources_entry() {
        let (ini, _root, _env) = fixture();
        let path = format!(r"{}\{}", ini.user.path, DATA_SOURCES);
        let key = registry::create(Root::CurrentUser, &path).expect("seed key");
        registry::write_string(&key, "Default", "Stale Driver").expect("seed value");

        ini.write_dsn(Scope::User, "Default", "Sample Driver", &BTreeMap::new())
            .expect("write");

        assert!(ini.data_sources(Scope::User).expect("sources").is_empty());
    }

    #[test]
    fn write_default_dsn_preserves_other_data_sources() {
        let (ini, _root, _env) = fixture();
        ini.write_dsn(Scope::User, "Sales", "Sales Driver", &BTreeMap::new())
            .expect("sales");
        ini.write_dsn(Scope::User, "Default", "Sample Driver", &BTreeMap::new())
            .expect("default");

        let sources = ini.data_sources(Scope::User).expect("sources");
        assert_eq!(
            sources.get("Sales").map(String::as_str),
            Some("Sales Driver")
        );
        assert!(!sources.contains_key("Default"));
    }

    #[test]
    fn write_default_dsn_replaces_stale_values() {
        let (ini, _root, _env) = fixture();
        ini.write_dsn(
            Scope::User,
            "Default",
            "Sample Driver",
            &values(&[("Stale", "old"), ("Server", "first")]),
        )
        .expect("first write");
        ini.write_dsn(
            Scope::User,
            "Default",
            "Sample Driver",
            &values(&[("Server", "second")]),
        )
        .expect("second write");

        let entry = ini
            .read_dsn_in(Scope::User, "Default")
            .expect("read")
            .expect("present");
        assert_eq!(entry.get("Server"), Some("second"));
        assert_eq!(entry.get("Stale"), None);
    }

    #[test]
    fn write_non_default_dsn_still_registers_in_data_sources() {
        let (ini, _root, _env) = fixture();
        ini.write_dsn(Scope::User, "Sales", "Sample Driver", &BTreeMap::new())
            .expect("write");

        let sources = ini.data_sources(Scope::User).expect("sources");
        assert_eq!(
            sources.get("Sales").map(String::as_str),
            Some("Sample Driver")
        );
    }

    #[test]
    fn resolve_reads_the_default_dsn_section() {
        let (ini, _root, _env) = fixture();
        ini.write_dsn(
            Scope::User,
            "Default",
            "Sample Driver",
            &values(&[("Server", "localhost")]),
        )
        .expect("write");

        for (input, name) in [("DSN=Default;", "Default"), ("DSN=DEFAULT;", "DEFAULT")] {
            let completed = ini
                .resolve(input)
                .unwrap_or_else(|| panic!("'{input}' should resolve"));
            assert!(
                completed.starts_with(&format!("DSN={name};DRIVER=Sample Driver;")),
                "{completed}"
            );
            let parsed = ConnectionString::parse(&completed).expect("parse");
            assert_eq!(parsed.get("Server"), Some("localhost"));
        }
    }

    #[test]
    fn remove_default_dsn_deletes_the_section() {
        let (ini, _root, _env) = fixture();
        ini.write_dsn(Scope::User, "Default", "Sample Driver", &BTreeMap::new())
            .expect("write");

        assert!(ini.remove_dsn(Scope::User, "Default").expect("remove"));
        assert!(
            ini.read_dsn_in(Scope::User, "Default")
                .expect("read")
                .is_none()
        );
        assert!(!ini.remove_dsn(Scope::User, "Default").expect("second"));
    }

    #[test]
    fn read_dsn_returns_values_case_insensitively() {
        let (ini, _root, _env) = fixture();
        ini.write_dsn(
            Scope::User,
            "Sales",
            "Driver",
            &values(&[("Database", "db")]),
        )
        .expect("write");

        let entry = ini.read_dsn("Sales").expect("read").expect("present");
        assert_eq!(entry.get("DATABASE"), Some("db"));
        assert_eq!(entry.get("database"), Some("db"));
        assert_eq!(entry.driver(), Some("Driver"));
    }

    #[test]
    fn read_dsn_prefers_the_user_scope() {
        let (ini, _root, _env) = fixture();
        ini.write_dsn(Scope::User, "Sales", "User Driver", &BTreeMap::new())
            .expect("user");
        ini.write_dsn(Scope::System, "Sales", "System Driver", &BTreeMap::new())
            .expect("system");

        assert_eq!(
            ini.read_dsn("Sales").expect("read").unwrap().driver(),
            Some("User Driver")
        );
        assert_eq!(
            ini.read_dsn_in(Scope::System, "Sales")
                .expect("read")
                .unwrap()
                .driver(),
            Some("System Driver")
        );
    }

    #[test]
    fn missing_dsn_is_none() {
        let (ini, _root, _env) = fixture();
        assert!(
            ini.read_dsn_in(Scope::User, "Missing")
                .expect("read")
                .is_none()
        );
        assert!(ini.read_dsn("Missing").expect("read").is_none());
    }

    #[test]
    fn remove_dsn_deletes_the_section_and_data_sources_entry() {
        let (ini, _root, _env) = fixture();
        ini.write_dsn(Scope::User, "Sales", "Driver", &BTreeMap::new())
            .expect("sales");
        ini.write_dsn(Scope::User, "Other", "Driver", &BTreeMap::new())
            .expect("other");

        assert!(ini.remove_dsn(Scope::User, "Sales").expect("remove"));
        assert!(
            ini.read_dsn_in(Scope::User, "Sales")
                .expect("read")
                .is_none()
        );
        let sources = ini.data_sources(Scope::User).expect("sources");
        assert!(!sources.contains_key("Sales"));
        assert!(sources.contains_key("Other"));
    }

    #[test]
    fn remove_missing_dsn_is_false_and_idempotent() {
        let (ini, _root, _env) = fixture();
        assert!(!ini.remove_dsn(Scope::User, "Missing").expect("first"));
        assert!(!ini.remove_dsn(Scope::User, "Missing").expect("second"));
    }

    #[test]
    fn write_dsn_rejects_invalid_names_without_writing() {
        let (ini, _root, _env) = fixture();
        let too_long = "a".repeat(dsn::MAX_DSN_LENGTH + 1);
        for name in ["", "   ", " Leading", r"Back\slash", too_long.as_str()] {
            let error = ini
                .write_dsn(Scope::User, name, "Driver", &BTreeMap::new())
                .expect_err("invalid name");
            assert!(
                matches!(error, RegistryError::InvalidName(_)),
                "{name:?}: {error}"
            );
        }
        assert!(ini.data_sources(Scope::User).expect("sources").is_empty());
    }

    #[test]
    fn write_dsn_rejects_an_empty_driver_without_writing() {
        let (ini, _root, _env) = fixture();
        let error = ini
            .write_dsn(Scope::User, "Sales", "   ", &BTreeMap::new())
            .expect_err("empty driver");
        assert!(matches!(error, RegistryError::EmptyDriver));
        assert!(
            ini.read_dsn_in(Scope::User, "Sales")
                .expect("read")
                .is_none()
        );
        assert!(ini.data_sources(Scope::User).expect("sources").is_empty());
    }

    #[test]
    fn data_sources_is_empty_when_missing_and_lists_written_dsns() {
        let (ini, _root, _env) = fixture();
        assert!(ini.data_sources(Scope::User).expect("empty").is_empty());
        ini.write_dsn(Scope::User, "Sales", "Driver", &BTreeMap::new())
            .expect("write");
        ini.write_dsn(Scope::User, "Inventory", "Driver", &BTreeMap::new())
            .expect("write");

        let sources = ini.data_sources(Scope::User).expect("sources");
        assert_eq!(sources.len(), 2);
        assert!(sources.contains_key("Sales"));
        assert!(sources.contains_key("Inventory"));
    }

    fn resolved(ini: &OdbcIni, input: &str) -> ConnectionString {
        ConnectionString::parse(
            &ini.resolve(input)
                .unwrap_or_else(|| panic!("'{input}' should resolve")),
        )
        .expect("the completed string parses")
    }

    #[test]
    fn resolve_merges_the_registry_entry_and_completes_the_string() {
        let (ini, _root, _env) = fixture();
        ini.write_dsn(
            Scope::User,
            "Sales",
            "Sample Driver",
            &values(&[("Server", "stored"), ("Database", "db")]),
        )
        .expect("write");

        let completed = ini.resolve("DSN=Sales;UID=u").expect("resolved");
        assert!(completed.starts_with("DSN=Sales;DRIVER=Sample Driver;UID=u;"));
        let parsed = ConnectionString::parse(&completed).expect("parse");
        assert_eq!(parsed.get("Server"), Some("stored"));
        assert_eq!(parsed.get("Database"), Some("db"));
        assert_eq!(parsed.get("UID"), Some("u"));
    }

    #[test]
    fn resolve_prefers_explicit_values_and_the_first_occurrence() {
        let (ini, _root, _env) = fixture();
        ini.write_dsn(
            Scope::User,
            "Sales",
            "Stored Driver",
            &values(&[("Server", "stored"), ("UID", "stored"), ("PWD", "stored")]),
        )
        .expect("write");

        let parsed = resolved(
            &ini,
            "DSN=Sales;Server=explicit;server=ignored;UID=argument",
        );
        assert_eq!(parsed.get("Server"), Some("explicit"));
        assert_eq!(parsed.get("UID"), Some("argument"));
        assert_eq!(parsed.get("PWD"), Some("stored"));
        assert_eq!(parsed.get("DRIVER"), Some("Stored Driver"));
    }

    #[test]
    fn resolve_prefers_the_user_scope() {
        let (ini, _root, _env) = fixture();
        ini.write_dsn(Scope::User, "Sales", "User Driver", &BTreeMap::new())
            .expect("user");
        ini.write_dsn(Scope::System, "Sales", "System Driver", &BTreeMap::new())
            .expect("system");

        assert_eq!(
            resolved(&ini, "DSN=Sales;").get("DRIVER"),
            Some("User Driver")
        );
    }

    #[test]
    fn resolve_returns_none_for_absent_blank_or_unregistered_dsns() {
        let (ini, _root, _env) = fixture();
        assert_eq!(ini.resolve("Server=stored;"), None);
        assert_eq!(ini.resolve("DSN=;Server=stored;"), None);
        assert_eq!(ini.resolve("DSN={   };Server=stored;"), None);
        assert_eq!(ini.resolve("DSN=Missing;Server=stored;"), None);
    }

    #[test]
    fn resolve_treats_a_registry_read_error_as_absent() {
        let (ini, root, _env) = fixture();
        let path = format!(r"{}\user\Sales", root.0);
        let key = registry::create(Root::CurrentUser, &path).expect("create");
        registry::write_u32(&key, "Driver", 7).expect("write non-string");

        assert_eq!(ini.resolve("DSN=Sales;Server=stored;"), None);
    }

    #[test]
    fn resolve_without_a_driver_still_uses_the_other_values() {
        let (ini, root, _env) = fixture();
        let path = format!(r"{}\user\Sales", root.0);
        let key = registry::create(Root::CurrentUser, &path).expect("create");
        registry::write_string(&key, "Server", "stored").expect("write Server");

        assert_eq!(
            ini.resolve("DSN=Sales;"),
            Some("DSN=Sales;Server=stored;".to_owned())
        );
    }

    #[test]
    fn resolve_uses_sqlconnect_arguments_as_explicit_uid_and_pwd() {
        let (ini, _root, _env) = fixture();
        ini.write_dsn(
            Scope::User,
            "Sales",
            "Driver",
            &values(&[("UID", "stored"), ("PWD", "stored")]),
        )
        .expect("write");

        let parsed = resolved(&ini, "DSN=Sales;UID=argument;PWD={arg;pw};");
        assert_eq!(parsed.get("UID"), Some("argument"));
        assert_eq!(parsed.get("PWD"), Some("arg;pw"));
    }

    #[test]
    fn resolve_does_not_require_a_setup_schema() {
        let (ini, _root, _env) = fixture();
        ini.write_dsn(
            Scope::User,
            "Sales",
            "Driver",
            &values(&[("Server", "stored")]),
        )
        .expect("write");

        assert_eq!(
            ini.resolve("DSN=Sales;"),
            Some("DSN=Sales;DRIVER=Driver;Server=stored;".to_owned())
        );
    }

    #[test]
    fn resolve_skips_registry_when_driver_is_explicit() {
        let (ini, _root, _env) = fixture();
        ini.write_dsn(
            Scope::User,
            "Sales",
            "Stored Driver",
            &values(&[("Server", "stored")]),
        )
        .expect("write");

        // The registered DSN would resolve to a merged string; `None` proves
        // the lookup was skipped and the caller forwards the raw input.
        let raw = "DSN=Sales;DRIVER=App Driver;Server=explicit;";
        assert_eq!(ini.resolve(raw), None);
        assert!(raw.contains("DSN=Sales;"), "the raw input keeps its DSN");
    }

    #[test]
    fn resolve_detects_driver_case_insensitively() {
        let (ini, _root, _env) = fixture();
        ini.write_dsn(Scope::User, "Sales", "Stored Driver", &BTreeMap::new())
            .expect("write");

        for key in ["DRIVER", "Driver", "driver"] {
            let raw = format!("DSN=Sales;{key}=App Driver;");
            assert_eq!(ini.resolve(&raw), None, "{key}");
            assert!(raw.contains(key), "the raw spelling is preserved");
        }
    }

    #[test]
    fn resolve_blank_driver_still_suppresses_lookup() {
        let (ini, _root, _env) = fixture();
        ini.write_dsn(Scope::User, "Sales", "Stored Driver", &BTreeMap::new())
            .expect("write");

        assert_eq!(ini.resolve("DSN=Sales;DRIVER=;"), None);
        assert_eq!(ini.resolve("DSN=Sales;DRIVER={};"), None);
        assert_eq!(ini.resolve("DSN=Sales;DRIVER=   ;"), None);
    }

    #[test]
    fn resolve_driver_position_does_not_matter() {
        let (ini, _root, _env) = fixture();
        ini.write_dsn(Scope::User, "Sales", "Stored Driver", &BTreeMap::new())
            .expect("write");

        assert_eq!(ini.resolve("DSN=Sales;DRIVER=App Driver;"), None);
        assert_eq!(ini.resolve("DRIVER=App Driver;DSN=Sales;"), None);
    }
}
