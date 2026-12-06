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
use flex_odbc::setup::dsn;
use flex_odbc::setup::engine::{
    Confirmation, EngineError, Mode, Outcome, PWD_KEY, RunOptions, SetupConfirm, SetupDialog,
    SetupEngine,
};
use flex_odbc::setup::registry::OdbcIni;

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
            let mut dialog = flex_odbc::setup::dialog::Win32Dialog::new(handle);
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

    let Some(name) = attributes
        .get(DSN_KEY)
        .filter(|name| !name.chars().all(is_blank_char))
    else {
        return Err(ConfigDsnError::new(
            ODBC_ERROR_REQUEST_FAILED,
            "the DSN attribute is missing or blank",
        ));
    };

    if let Err(source) = dsn::validate_dsn_name(name) {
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
    match engine.run_with_confirm(&OdbcIni::from_env(), &options, dialog, confirm) {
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
