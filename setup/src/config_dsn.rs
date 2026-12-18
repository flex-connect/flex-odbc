//! The `ConfigDSN` request path.
//!
//! The request is validated in a fixed order and the first failure wins. A
//! non-null `HWND` uses the generic dialog and the Win32 confirmer; a null
//! `HWND` keeps the headless behavior. Add and configure drive the shared setup
//! engine; remove deletes the DSN without loading a schema and asks the host
//! to confirm first.

use std::collections::BTreeMap;

use flex_odbc::config::DriverConfig;
use flex_odbc::error::ConfigError;
use flex_odbc::odbc::connect::{HostConnectionTester, HostEnumerator};
use flex_odbc::setup_engine::dsn;
use flex_odbc::setup_engine::engine::{
    Confirmation, EngineError, Mode, Outcome, PWD_KEY, RunOptions, SetupConfirm, SetupDialog,
    SetupEngine,
};
use flex_odbc::setup_engine::registry::OdbcIni;

use crate::attributes::{Attributes, DRIVER_KEY, DSN_KEY, SCOPE_KEY};
use crate::installer::{
    ODBC_ERROR_DRIVER_SPECIFIC, ODBC_ERROR_INVALID_DSN, ODBC_ERROR_INVALID_KEYWORD_VALUE,
    ODBC_ERROR_INVALID_NAME, ODBC_ERROR_INVALID_REQUEST_TYPE, ODBC_ERROR_REMOVE_DSN_FAILED,
    ODBC_ERROR_REQUEST_FAILED, ODBC_ERROR_USER_CANCELED, ODBC_ERROR_WRITING_SYSINFO_FAILED,
};
use crate::scope::{ConfigMode, resolve};

/// `ODBC_ADD_DSN` from `odbcinst.h`.
pub const ODBC_ADD_DSN: u16 = 1;
/// `ODBC_CONFIG_DSN` from `odbcinst.h`.
pub const ODBC_CONFIG_DSN: u16 = 2;
/// `ODBC_REMOVE_DSN` from `odbcinst.h`.
pub const ODBC_REMOVE_DSN: u16 = 3;

/// A `ConfigDSN` failure: the installer code and a human-readable message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigDsnError {
    code: u32,
    message: String,
}

impl ConfigDsnError {
    fn new(code: u32, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }

    pub(crate) fn installer_error(code: u32, message: impl Into<String>) -> Self {
        Self::new(code, message)
    }

    /// The `ODBC_ERROR_*` code posted to the installer error queue.
    pub fn installer_code(&self) -> u32 {
        self.code
    }

    /// A human-readable message; not contractual.
    pub fn message(&self) -> &str {
        &self.message
    }
}

/// Map the installer's `fRequest` value to the engine mode. Any other value,
/// including the installer's `*_SYS_DSN` values, is invalid.
pub fn request_mode(request: u16) -> Result<Mode, ConfigDsnError> {
    match request {
        ODBC_ADD_DSN => Ok(Mode::Add),
        ODBC_CONFIG_DSN => Ok(Mode::Configure),
        ODBC_REMOVE_DSN => Ok(Mode::Remove),
        other => Err(ConfigDsnError::new(
            ODBC_ERROR_INVALID_REQUEST_TYPE,
            format!("unsupported ConfigDSN request {other}"),
        )),
    }
}

/// The production request path. A null `hwnd` is the headless behavior; a
/// non-null `hwnd` uses [`Win32Dialog`] and [`Win32Confirm`].
pub fn config_dsn(
    hwnd: Option<isize>,
    request: u16,
    driver: Option<&str>,
    attributes: &Attributes,
) -> Result<(), ConfigDsnError> {
    match hwnd {
        Some(handle) => {
            let mut dialog = flex_odbc::setup_engine::dialog::Win32Dialog::new(
                handle,
                Box::new(HostConnectionTester::new()),
                Box::new(HostEnumerator::new()),
            );
            let mut confirm = crate::confirm::Win32Confirm::new(handle);
            config_dsn_with(
                hwnd,
                request,
                driver,
                attributes,
                Some(&mut dialog),
                Some(&mut confirm),
            )
        }
        None => config_dsn_with(hwnd, request, driver, attributes, None, None),
    }
}

/// The injectable seam used by conformance tests. `dialog`/`confirm` are used
/// exactly as supplied; [`config_dsn`] supplies the Win32 implementations.
pub fn config_dsn_with(
    hwnd: Option<isize>,
    request: u16,
    driver: Option<&str>,
    attributes: &Attributes,
    dialog: Option<&mut dyn SetupDialog>,
    mut confirm: Option<&mut dyn SetupConfirm>,
) -> Result<(), ConfigDsnError> {
    let mode = request_mode(request)?;

    // A supplied name that is present but blank-only is invalid in every mode
    // and with or without a window: a caller that sent `DSN=` meant to name a
    // source, and the dialog must not run. An absent name is different: only an
    // add with a window may omit it, because the generic dialog collects it and
    // the engine validates the final name after the dialog.
    let name = match attributes.get(DSN_KEY) {
        Some(name) if name.chars().all(is_blank_char) => {
            return Err(ConfigDsnError::new(
                ODBC_ERROR_INVALID_DSN,
                "the DSN attribute is present but blank",
            ));
        }
        Some(name) => name,
        None if mode == Mode::Add && hwnd.is_some() => "",
        None => {
            return Err(ConfigDsnError::new(
                ODBC_ERROR_REQUEST_FAILED,
                "the DSN attribute is missing or blank",
            ));
        }
    };

    if !name.is_empty()
        && let Err(source) = dsn::validate_dsn_name(name)
    {
        return Err(ConfigDsnError::new(
            ODBC_ERROR_INVALID_DSN,
            source.to_string(),
        ));
    }

    if attributes.contains(DRIVER_KEY) {
        return Err(ConfigDsnError::new(
            ODBC_ERROR_INVALID_KEYWORD_VALUE,
            "ConfigDSN does not accept the DRIVER keyword",
        ));
    }

    let scope = resolve(attributes, ConfigMode::current()).map_err(|error| {
        ConfigDsnError::new(ODBC_ERROR_INVALID_KEYWORD_VALUE, error.to_string())
    })?;

    let driver = driver.map(str::trim).filter(|driver| !driver.is_empty());
    let Some(driver) = driver else {
        return Err(ConfigDsnError::new(
            ODBC_ERROR_INVALID_NAME,
            "the driver is missing or blank",
        ));
    };

    if mode == Mode::Remove {
        let ini = OdbcIni::from_env();
        if hwnd.is_some()
            && let Some(confirmer) = confirm.as_deref_mut()
            && ini
                .read_dsn_in(scope, name)
                .map_err(|error| {
                    ConfigDsnError::new(ODBC_ERROR_REMOVE_DSN_FAILED, error.to_string())
                })?
                .is_some()
            && !confirmer.confirm(Confirmation::Remove, name)
        {
            return Err(ConfigDsnError::new(
                ODBC_ERROR_USER_CANCELED,
                "the remove request was canceled",
            ));
        }
        return ini
            .remove_dsn(scope, name)
            .map(|_| ())
            .map_err(|error| ConfigDsnError::new(ODBC_ERROR_REMOVE_DSN_FAILED, error.to_string()));
    }

    let loaded = DriverConfig::load_for_driver(Some(driver)).map_err(|error| match error {
        ConfigError::NotFound { .. } | ConfigError::RegistryOpen { .. } => {
            ConfigDsnError::new(ODBC_ERROR_INVALID_NAME, error.to_string())
        }
        other => ConfigDsnError::new(ODBC_ERROR_DRIVER_SPECIFIC, other.to_string()),
    })?;

    let engine = SetupEngine::from_config(driver, &loaded.config).map_err(|error| match error {
        EngineError::EmptyDriver => ConfigDsnError::new(ODBC_ERROR_INVALID_NAME, error.to_string()),
        other => ConfigDsnError::new(ODBC_ERROR_DRIVER_SPECIFIC, other.to_string()),
    })?;

    let declared_pwd = engine.schema().property(PWD_KEY).is_some();
    let mut explicit: BTreeMap<String, String> = BTreeMap::new();
    for (key, value) in attributes.iter() {
        if key.eq_ignore_ascii_case(DSN_KEY)
            || key.eq_ignore_ascii_case(SCOPE_KEY)
            || key.eq_ignore_ascii_case(DRIVER_KEY)
        {
            continue;
        }
        if key.eq_ignore_ascii_case(PWD_KEY) && !declared_pwd {
            continue;
        }
        if explicit
            .keys()
            .any(|existing| existing.eq_ignore_ascii_case(key))
        {
            continue;
        }
        explicit.insert(key.to_owned(), value.to_owned());
    }

    let mut options = RunOptions::new(mode, scope);
    options.dsn = Some(name.to_owned());
    options.explicit = explicit;
    options.hwnd = hwnd.map(|handle| handle.to_string());

    // The engine prefills only declared properties, so an undeclared explicit
    // key is rejected here; the provider sees only declared values.
    if let Some(key) = options
        .explicit
        .keys()
        .find(|key| engine.schema().property(key.as_str()).is_none())
    {
        return Err(ConfigDsnError::new(
            ODBC_ERROR_INVALID_KEYWORD_VALUE,
            format!("`{key}` is not a declared setup property"),
        ));
    }

    let confirm = if hwnd.is_some() { confirm } else { None };
    let mut enumerator = HostEnumerator::new();
    match engine.run_with_confirm(
        &OdbcIni::from_env(),
        &options,
        dialog,
        confirm,
        &mut enumerator,
    ) {
        Ok(Outcome::Saved { .. } | Outcome::Removed { .. }) => Ok(()),
        Ok(Outcome::Cancelled) => Err(ConfigDsnError::new(
            ODBC_ERROR_USER_CANCELED,
            "the setup request was canceled",
        )),
        Ok(Outcome::InvalidDsn { source, .. }) => Err(ConfigDsnError::new(
            ODBC_ERROR_INVALID_DSN,
            source.to_string(),
        )),
        Ok(Outcome::DsnNotFound { dsn }) => Err(ConfigDsnError::new(
            ODBC_ERROR_REQUEST_FAILED,
            format!("the DSN `{dsn}` does not exist"),
        )),
        Ok(Outcome::Invalid { problems }) => {
            let keys: Vec<&str> = problems
                .iter()
                .map(|problem| problem.key.as_str())
                .collect();
            Err(ConfigDsnError::new(
                ODBC_ERROR_INVALID_KEYWORD_VALUE,
                format!("invalid setup attributes: {}", keys.join(", ")),
            ))
        }
        Ok(Outcome::Connected { .. }) => Err(ConfigDsnError::new(
            ODBC_ERROR_REQUEST_FAILED,
            "ConfigDSN cannot complete a prompting request",
        )),
        Err(EngineError::Provider(_) | EngineError::ProviderInvalid { .. }) => Err(
            ConfigDsnError::new(ODBC_ERROR_DRIVER_SPECIFIC, "the setup provider failed"),
        ),
        Err(EngineError::Registry(error)) => Err(ConfigDsnError::new(
            ODBC_ERROR_WRITING_SYSINFO_FAILED,
            error.to_string(),
        )),
        Err(other) => Err(ConfigDsnError::new(
            ODBC_ERROR_DRIVER_SPECIFIC,
            other.to_string(),
        )),
    }
}

fn is_blank_char(character: char) -> bool {
    matches!(character, ' ' | '\t')
}

#[cfg(test)]
mod tests {
    use std::ffi::OsString;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use flex_odbc::platform::registry as platform_registry;
    use flex_odbc::setup_engine::engine::{DialogOutcome, NameField, ScriptedDialog};
    use flex_odbc::setup_engine::registry::{ODBCINI_ROOT_ENV, Scope};
    use flex_odbc_test_support::DriverConfigFixture;

    use super::*;
    use crate::scope::CONFIG_MODE_ENV;

    const SCHEMA: &str = r#"{
  "version": 1,
  "groups": [{
    "name": "Connection",
    "properties": [
      {"key": "Server", "label": "Server", "type": "string", "required": true},
      {"key": "Port", "label": "Port", "type": "int", "default": 1433}
    ]
  }]
}"#;

    /// Sets an environment variable and restores the previous value on drop.
    struct EnvGuard {
        name: &'static str,
        previous: Option<OsString>,
    }

    impl EnvGuard {
        fn set(name: &'static str, value: &str) -> Self {
            let previous = std::env::var_os(name);
            // SAFETY: these tests run serially (`--test-threads=1`).
            unsafe { std::env::set_var(name, value) };
            Self { name, previous }
        }
    }

    impl Drop for EnvGuard {
        fn drop(&mut self) {
            // SAFETY: as above.
            unsafe {
                match self.previous.take() {
                    Some(value) => std::env::set_var(self.name, value),
                    None => std::env::remove_var(self.name),
                }
            }
        }
    }

    /// A unique `HKCU\SOFTWARE\FlexOdbcTests\configdsn-add-...` tree.
    struct TestRoot(String);

    impl TestRoot {
        fn new() -> Self {
            static NEXT: AtomicUsize = AtomicUsize::new(0);
            Self(format!(
                r"SOFTWARE\FlexOdbcTests\configdsn-add-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ))
        }
    }

    impl Drop for TestRoot {
        fn drop(&mut self) {
            platform_registry::delete(platform_registry::Root::CurrentUser, &self.0).unwrap_or(());
        }
    }

    struct Fixture {
        _root: TestRoot,
        _config: DriverConfigFixture,
        _mode: EnvGuard,
        _root_guard: EnvGuard,
        ini: OdbcIni,
    }

    fn fixture() -> Fixture {
        let config = DriverConfigFixture::new();
        config.set("ProtocolType", "protobuf");
        config.set("TransportEndpoint", "https://127.0.0.1:1");
        let token = config.dir().join("token.txt");
        std::fs::write(&token, "test-token").expect("write the token");
        config.set("TransportTokenFile", &token.display().to_string());
        let schema = config.dir().join("setup-schema.json");
        std::fs::write(&schema, SCHEMA).expect("write the setup schema");
        config.set("SetupSchema", &schema.display().to_string());

        let mode_guard = EnvGuard::set(CONFIG_MODE_ENV, "user");
        let root = TestRoot::new();
        let root_guard = EnvGuard::set(ODBCINI_ROOT_ENV, &root.0);
        let ini = OdbcIni::from_env();

        Fixture {
            _root: root,
            _config: config,
            _mode: mode_guard,
            _root_guard: root_guard,
            ini,
        }
    }

    fn attrs(pairs: &[(&str, &str)]) -> Attributes {
        let mut input = Vec::new();
        for (key, value) in pairs {
            input.extend_from_slice(key.as_bytes());
            input.push(b'=');
            input.extend_from_slice(value.as_bytes());
            input.push(0);
        }
        input.push(0);
        Attributes::parse_ansi(&input).expect("test attributes")
    }

    #[test]
    fn add_with_a_window_lets_the_dialog_collect_the_name() {
        let fixture = fixture();
        let attributes = attrs(&[("Server", "db")]);
        let mut dialog = ScriptedDialog::new([DialogOutcome::Submit {
            dsn: Some("Dialog Named DSN".to_owned()),
            values: BTreeMap::from([("Server".to_owned(), "db".to_owned())]),
        }]);

        config_dsn_with(
            Some(1234),
            ODBC_ADD_DSN,
            Some("flex-odbc"),
            &attributes,
            Some(&mut dialog),
            None,
        )
        .expect("add");

        assert_eq!(
            dialog.observed()[0].policy.name_field,
            NameField::Editable,
            "an add without a supplied name lets the dialog collect it"
        );

        let entry = fixture
            .ini
            .read_dsn_in(Scope::User, "Dialog Named DSN")
            .expect("read")
            .expect("present");
        assert_eq!(entry.get("Server"), Some("db"));
        assert_eq!(entry.get("Port"), Some("1433"));
    }

    #[test]
    fn add_with_a_window_keeps_a_supplied_name_read_only() {
        let fixture = fixture();
        let attributes = attrs(&[("DSN", "Supplied DSN"), ("Server", "db")]);
        let mut dialog = ScriptedDialog::new([DialogOutcome::Submit {
            dsn: Some("Other DSN".to_owned()),
            values: BTreeMap::from([("Server".to_owned(), "db".to_owned())]),
        }]);

        config_dsn_with(
            Some(1234),
            ODBC_ADD_DSN,
            Some("flex-odbc"),
            &attributes,
            Some(&mut dialog),
            None,
        )
        .expect("add");

        assert_eq!(
            dialog.observed()[0].policy.name_field,
            NameField::ReadOnly,
            "a supplied add name is displayed read-only"
        );

        let entry = fixture
            .ini
            .read_dsn_in(Scope::User, "Supplied DSN")
            .expect("read")
            .expect("present");
        assert_eq!(entry.get("Server"), Some("db"));
        assert!(
            fixture
                .ini
                .read_dsn_in(Scope::User, "Other DSN")
                .expect("read")
                .is_none(),
            "the submitted name is ignored when the request supplied one"
        );
    }

    #[test]
    fn headless_add_without_a_name_still_fails() {
        let fixture = fixture();
        let attributes = attrs(&[("Server", "db")]);

        let error = config_dsn_with(
            None,
            ODBC_ADD_DSN,
            Some("flex-odbc"),
            &attributes,
            None,
            None,
        )
        .unwrap_err();

        assert_eq!(error.installer_code(), ODBC_ERROR_REQUEST_FAILED);
        assert!(
            fixture
                .ini
                .data_sources(Scope::User)
                .expect("sources")
                .is_empty()
        );
    }

    #[test]
    fn supplied_blank_only_name_is_invalid_with_a_window() {
        let fixture = fixture();
        let mut dialog = ScriptedDialog::new([DialogOutcome::Submit {
            dsn: Some("Dialog Named DSN".to_owned()),
            values: BTreeMap::from([("Server".to_owned(), "db".to_owned())]),
        }]);

        for request in [ODBC_ADD_DSN, ODBC_CONFIG_DSN, ODBC_REMOVE_DSN] {
            for value in ["", "   ", " \t "] {
                let attributes = attrs(&[("DSN", value), ("Server", "db")]);
                let error = config_dsn_with(
                    Some(1234),
                    request,
                    Some("flex-odbc"),
                    &attributes,
                    Some(&mut dialog),
                    None,
                )
                .unwrap_err();
                assert_eq!(
                    error.installer_code(),
                    ODBC_ERROR_INVALID_DSN,
                    "request {request}, DSN {value:?}"
                );
            }
        }

        assert!(
            dialog.observed().is_empty(),
            "a present blank-only name is rejected before the dialog opens"
        );
        assert!(
            fixture
                .ini
                .data_sources(Scope::User)
                .expect("sources")
                .is_empty()
        );
    }

    #[test]
    fn supplied_blank_only_name_is_invalid_without_a_window() {
        let fixture = fixture();

        for request in [ODBC_ADD_DSN, ODBC_CONFIG_DSN, ODBC_REMOVE_DSN] {
            for value in ["", "   ", " \t "] {
                let attributes = attrs(&[("DSN", value), ("Server", "db")]);
                let error =
                    config_dsn_with(None, request, Some("flex-odbc"), &attributes, None, None)
                        .unwrap_err();
                assert_eq!(
                    error.installer_code(),
                    ODBC_ERROR_INVALID_DSN,
                    "request {request}, DSN {value:?}"
                );
            }
        }

        assert!(
            fixture
                .ini
                .data_sources(Scope::User)
                .expect("sources")
                .is_empty()
        );
    }
}
