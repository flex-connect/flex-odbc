//! Scope selection for the headless setup path.
//!
//! The installer's configuration mode is read from `SQLGetConfigMode`, with a
//! `FLEX_ODBC_CONFIG_MODE` test seam ahead of it. A direct caller can also pass
//! `FlexOdbcScope=User|System`, which is honoured only for
//! `ODBC_BOTH_DSN`.

use flex_odbc::setup_engine::registry::Scope;
use thiserror::Error;

use crate::attributes::{Attributes, SCOPE_KEY};
use crate::installer;

/// The environment variable that scripts the configuration mode.
pub const CONFIG_MODE_ENV: &str = "FLEX_ODBC_CONFIG_MODE";

/// The ODBC configuration mode used to choose the ODBC.INI hive.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfigMode {
    Both,
    User,
    System,
}

impl ConfigMode {
    /// `user`/`system`/`both`, trimmed and ASCII case-insensitive.
    pub fn parse_env(value: &str) -> Option<Self> {
        let value = value.trim();
        if value.eq_ignore_ascii_case("user") {
            Some(Self::User)
        } else if value.eq_ignore_ascii_case("system") {
            Some(Self::System)
        } else if value.eq_ignore_ascii_case("both") {
            Some(Self::Both)
        } else {
            None
        }
    }

    /// ODBC_BOTH_DSN/ODBC_USER_DSN/ODBC_SYSTEM_DSN; unknown or `None` -> Both.
    pub fn from_installer(value: Option<u16>) -> Self {
        match value {
            Some(1) => Self::User,
            Some(2) => Self::System,
            _ => Self::Both,
        }
    }

    /// The scripted env value when recognized, else the installer value.
    pub fn current() -> Self {
        if let Ok(value) = std::env::var(CONFIG_MODE_ENV)
            && let Some(mode) = Self::parse_env(&value)
        {
            return mode;
        }
        Self::from_installer(installer::get_config_mode())
    }
}

/// A scope keyword failure.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ScopeError {
    #[error("FlexOdbcScope must be User or System, not `{value}`")]
    InvalidFlexOdbcScope { value: String },
}

/// Resolve the ODBC.INI scope from `FlexOdbcScope` and the configuration mode.
///
/// `FlexOdbcScope` is validated whenever present, but an explicit User/System
/// mode wins over a disagreeing keyword.
pub fn resolve(attributes: &Attributes, mode: ConfigMode) -> Result<Scope, ScopeError> {
    let keyword = match attributes.get(SCOPE_KEY) {
        Some(value) if value.eq_ignore_ascii_case("user") => Some(Scope::User),
        Some(value) if value.eq_ignore_ascii_case("system") => Some(Scope::System),
        Some(value) => {
            return Err(ScopeError::InvalidFlexOdbcScope {
                value: value.to_owned(),
            });
        }
        None => None,
    };

    Ok(match mode {
        ConfigMode::User => Scope::User,
        ConfigMode::System => Scope::System,
        ConfigMode::Both => keyword.unwrap_or(Scope::User),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn attributes(pairs: &[(&str, &str)]) -> Attributes {
        let mut input = Vec::new();
        for (key, value) in pairs {
            input.extend_from_slice(key.as_bytes());
            input.push(b'=');
            input.extend_from_slice(value.as_bytes());
            input.push(0);
        }
        if input.is_empty() {
            input.push(0);
        }
        input.push(0);
        Attributes::parse_ansi(&input).expect("test attributes")
    }

    #[test]
    fn parse_env_requires_a_known_trimmed_value() {
        for value in ["user", " USER ", "System", "BOTH"] {
            assert!(ConfigMode::parse_env(value).is_some(), "{value}");
        }
        assert_eq!(ConfigMode::parse_env(" user "), Some(ConfigMode::User));
        assert_eq!(ConfigMode::parse_env("SYSTEM"), Some(ConfigMode::System));
        assert_eq!(ConfigMode::parse_env("both"), Some(ConfigMode::Both));
        assert_eq!(ConfigMode::parse_env("machine"), None);
        assert_eq!(ConfigMode::parse_env(""), None);
        assert_eq!(ConfigMode::parse_env("  "), None);
    }

    #[test]
    fn from_installer_maps_the_three_modes_and_defaults_to_both() {
        assert_eq!(ConfigMode::from_installer(Some(0)), ConfigMode::Both);
        assert_eq!(ConfigMode::from_installer(Some(1)), ConfigMode::User);
        assert_eq!(ConfigMode::from_installer(Some(2)), ConfigMode::System);
        assert_eq!(ConfigMode::from_installer(Some(9)), ConfigMode::Both);
        assert_eq!(ConfigMode::from_installer(None), ConfigMode::Both);
    }

    #[test]
    fn resolve_defaults_both_to_user_and_honours_the_keyword() {
        assert_eq!(
            resolve(&attributes(&[]), ConfigMode::Both).unwrap(),
            Scope::User
        );
        assert_eq!(
            resolve(&attributes(&[(SCOPE_KEY, "User")]), ConfigMode::Both).unwrap(),
            Scope::User
        );
        assert_eq!(
            resolve(&attributes(&[(SCOPE_KEY, "system")]), ConfigMode::Both).unwrap(),
            Scope::System
        );
    }

    #[test]
    fn an_explicit_mode_wins_but_the_keyword_is_still_validated() {
        assert_eq!(
            resolve(&attributes(&[(SCOPE_KEY, "System")]), ConfigMode::User).unwrap(),
            Scope::User
        );
        assert_eq!(
            resolve(&attributes(&[(SCOPE_KEY, "User")]), ConfigMode::System).unwrap(),
            Scope::System
        );
        assert_eq!(
            resolve(&attributes(&[(SCOPE_KEY, "Machine")]), ConfigMode::User).unwrap_err(),
            ScopeError::InvalidFlexOdbcScope {
                value: "Machine".to_owned()
            }
        );
        assert_eq!(
            resolve(&attributes(&[(SCOPE_KEY, "")]), ConfigMode::Both).unwrap_err(),
            ScopeError::InvalidFlexOdbcScope {
                value: String::new()
            }
        );
    }
}
