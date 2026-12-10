//! Per-user registration of a private-use OAuth2 redirect scheme
//! (ADR 0009 decision 12).
//!
//! Setup writes `HKCU\Software\Classes\<scheme>` with the default
//! `URL:<scheme>`, `URL Protocol` = `""`, and the driver's helper command
//! under `shell\open\command`. It never writes `HKLM`/`HKCR`, never elevates,
//! and never overwrites another application's command. Connect reads the same
//! key to precheck the registration before launching the browser.
//!
//! Tests inject a root with [`SCHEME_ROOT_ENV`], a registry path relative to
//! `HKCU`; production uses `Software\Classes`.

use std::path::PathBuf;

use thiserror::Error;

use crate::platform::registry::{self, Root};

/// Test/deployment override: a registry path relative to `HKCU`.
pub const SCHEME_ROOT_ENV: &str = "FLEX_ODBC_SCHEME_ROOT";
/// The callback helper staged beside the driver DLL.
pub const HELPER_EXE: &str = "flex-odbc-oauth-callback.exe";

const PRODUCTION_ROOT: &str = r"Software\Classes";

/// A scheme registration failure.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum SchemeError {
    #[error("the driver directory is unavailable")]
    NoDriverDirectory,
    #[error("the scheme is not registered for the current user")]
    Missing,
    #[error("the scheme is registered to another application")]
    Foreign,
    #[error("the scheme registration could not be read")]
    Unreadable,
    #[error("the scheme registration could not be written (Windows error {0})")]
    Registry(u32),
    #[error("scheme registration is only available on Windows")]
    Unsupported,
}

/// A verified per-user scheme registration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SchemeRegistration {
    /// The normalized lowercase scheme.
    pub scheme: String,
    /// The expected helper command line.
    pub command: String,
}

/// The HKCU-relative scheme registration root.
pub fn scheme_root() -> String {
    std::env::var(SCHEME_ROOT_ENV)
        .ok()
        .map(|value| value.trim_matches('\\').to_owned())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| PRODUCTION_ROOT.to_owned())
}

/// The helper executable's directory: the driver DLL's directory.
pub fn helper_path() -> Option<PathBuf> {
    crate::platform::current_module_dir().map(|directory| directory.join(HELPER_EXE))
}

/// The command line setup writes and connect requires:
/// `"<driver dir>\flex-odbc-oauth-callback.exe" --scheme <scheme> "%1"`.
pub fn expected_command(scheme: &str) -> Result<String, SchemeError> {
    let scheme = scheme.to_ascii_lowercase();
    let helper = helper_path().ok_or(SchemeError::NoDriverDirectory)?;
    Ok(format!("\"{}\" --scheme {scheme} \"%1\"", helper.display()))
}

fn scheme_key(scheme: &str) -> String {
    format!(r"{}\{}", scheme_root(), scheme)
}

fn command_key(scheme: &str) -> String {
    format!(r"{}\shell\open\command", scheme_key(scheme))
}

#[cfg(windows)]
fn read_value(key: &registry::Key, name: &str) -> Result<Option<String>, SchemeError> {
    registry::read_string(key, name).map_err(|_| SchemeError::Unreadable)
}

/// Write (or confirm) the driver's per-user registration.
///
/// Idempotent. A key that already carries a different `URL:<scheme>` or a
/// different `shell\open\command` is another application's and is left
/// untouched.
#[cfg(windows)]
pub fn register(scheme: &str) -> Result<SchemeRegistration, SchemeError> {
    let scheme = scheme.to_ascii_lowercase();
    let command = expected_command(&scheme)?;
    let path = scheme_key(&scheme);
    let url = format!("URL:{scheme}");

    if let Some(key) = registry::open(Root::CurrentUser, &path).map_err(SchemeError::Registry)? {
        if let Some(existing) = read_value(&key, "")?
            && !existing.eq_ignore_ascii_case(&url)
        {
            return Err(SchemeError::Foreign);
        }
        if let Some(command_key) = registry::open(Root::CurrentUser, &command_key(&scheme))
            .map_err(SchemeError::Registry)?
            && let Some(existing) = read_value(&command_key, "")?
            && !existing.eq_ignore_ascii_case(&command)
        {
            return Err(SchemeError::Foreign);
        }
    }

    let key = registry::create(Root::CurrentUser, &path).map_err(SchemeError::Registry)?;
    registry::write_string(&key, "", &url).map_err(SchemeError::Registry)?;
    registry::write_string(&key, "URL Protocol", "").map_err(SchemeError::Registry)?;
    let key = registry::create(Root::CurrentUser, &command_key(&scheme))
        .map_err(SchemeError::Registry)?;
    registry::write_string(&key, "", &command).map_err(SchemeError::Registry)?;

    Ok(SchemeRegistration { scheme, command })
}

/// Remove the driver's per-user registration. Another application's command
/// is left in place and reported as not removed.
#[cfg(windows)]
pub fn remove(scheme: &str) -> Result<bool, SchemeError> {
    let scheme = scheme.to_ascii_lowercase();
    let command = expected_command(&scheme)?;
    let path = scheme_key(&scheme);
    let Some(_key) = registry::open(Root::CurrentUser, &path).map_err(SchemeError::Registry)?
    else {
        return Ok(false);
    };
    let Some(command_key) =
        registry::open(Root::CurrentUser, &command_key(&scheme)).map_err(SchemeError::Registry)?
    else {
        return Ok(false);
    };
    let Some(existing) = read_value(&command_key, "")? else {
        return Ok(false);
    };
    if !existing.eq_ignore_ascii_case(&command) {
        return Ok(false);
    }
    registry::delete(Root::CurrentUser, &path).map_err(SchemeError::Registry)?;
    Ok(true)
}

/// Verify that the current user's registration is the driver's own.
#[cfg(windows)]
pub fn check_registered(scheme: &str) -> Result<SchemeRegistration, SchemeError> {
    let scheme = scheme.to_ascii_lowercase();
    let command = expected_command(&scheme)?;
    let url = format!("URL:{scheme}");
    let path = scheme_key(&scheme);
    let Some(key) = registry::open(Root::CurrentUser, &path).map_err(SchemeError::Registry)? else {
        return Err(SchemeError::Missing);
    };
    match read_value(&key, "")? {
        Some(existing) if existing.eq_ignore_ascii_case(&url) => {}
        Some(_) => return Err(SchemeError::Foreign),
        None => return Err(SchemeError::Missing),
    }
    match read_value(&key, "URL Protocol")? {
        Some(protocol) if protocol.is_empty() => {}
        _ => return Err(SchemeError::Foreign),
    }
    let Some(command_key) =
        registry::open(Root::CurrentUser, &command_key(&scheme)).map_err(SchemeError::Registry)?
    else {
        return Err(SchemeError::Missing);
    };
    match read_value(&command_key, "")? {
        Some(existing) if existing.eq_ignore_ascii_case(&command) => {}
        Some(_) => return Err(SchemeError::Foreign),
        None => return Err(SchemeError::Missing),
    }
    Ok(SchemeRegistration { scheme, command })
}

#[cfg(not(windows))]
pub fn register(_scheme: &str) -> Result<SchemeRegistration, SchemeError> {
    Err(SchemeError::Unsupported)
}

#[cfg(not(windows))]
pub fn remove(_scheme: &str) -> Result<bool, SchemeError> {
    Err(SchemeError::Unsupported)
}

#[cfg(not(windows))]
pub fn check_registered(_scheme: &str) -> Result<SchemeRegistration, SchemeError> {
    Err(SchemeError::Unsupported)
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use crate::platform::registry;

    struct Root(String);

    impl Root {
        fn new(unique: &str) -> Self {
            let root = format!(
                r"Software\flex-odbc-tests\scheme-{}-{unique}",
                std::process::id()
            );
            // SAFETY: the crate's tests run with `--test-threads=1`.
            unsafe { std::env::set_var(SCHEME_ROOT_ENV, &root) };
            Self(root)
        }
    }

    impl Drop for Root {
        fn drop(&mut self) {
            let _ = registry::delete(registry::Root::CurrentUser, &self.0);
            // SAFETY: as in `Root::new`.
            unsafe { std::env::remove_var(SCHEME_ROOT_ENV) };
        }
    }

    fn read(scheme: &str, sub: &str, name: &str) -> Option<String> {
        let path = if sub.is_empty() {
            scheme_key(scheme)
        } else {
            format!(r"{}\{}", scheme_key(scheme), sub)
        };
        let key = registry::open(registry::Root::CurrentUser, &path).expect("open")?;
        registry::read_string(&key, name).ok().flatten()
    }

    #[test]
    fn scheme_registration_writes_the_per_user_url_protocol_key() {
        let _root = Root::new("write");
        let registration = register("myapp").expect("register");
        assert_eq!(registration.scheme, "myapp");
        assert_eq!(read("myapp", "", "").as_deref(), Some("URL:myapp"));
        assert_eq!(read("myapp", "", "URL Protocol").as_deref(), Some(""));
        assert_eq!(
            read("myapp", r"shell\open\command", "").as_deref(),
            Some(registration.command.as_str())
        );
        assert_eq!(registration.command, expected_command("myapp").unwrap());

        // The write is per-user only: the test root does not exist in HKLM.
        let machine =
            registry::open(registry::Root::LocalMachine, &scheme_key("myapp")).expect("open HKLM");
        assert!(machine.is_none(), "registration must not write HKLM");
    }

    #[test]
    fn scheme_registration_is_idempotent() {
        let _root = Root::new("idempotent");
        let first = register("myapp").expect("first");
        let second = register("myapp").expect("second");
        assert_eq!(first, second);
        assert_eq!(
            read("myapp", r"shell\open\command", "").as_deref(),
            Some(first.command.as_str())
        );
    }

    #[test]
    fn scheme_registration_does_not_overwrite_a_foreign_command() {
        let _root = Root::new("foreign");
        let path = scheme_key("myapp");
        let key = registry::create(registry::Root::CurrentUser, &path).expect("scheme key");
        registry::write_string(&key, "", "URL:myapp").expect("URL");
        registry::write_string(&key, "URL Protocol", "").expect("URL Protocol");
        let command_path = command_key("myapp");
        let command =
            registry::create(registry::Root::CurrentUser, &command_path).expect("command key");
        registry::write_string(&command, "", r#""C:\Other\other.exe" "%1""#)
            .expect("foreign command");

        assert_eq!(register("myapp"), Err(SchemeError::Foreign));
        assert_eq!(
            read("myapp", r"shell\open\command", "").as_deref(),
            Some(r#""C:\Other\other.exe" "%1""#)
        );
    }

    #[test]
    fn scheme_registration_removes_only_the_drivers_key() {
        let _root = Root::new("remove");
        register("myapp").expect("register");
        assert!(remove("myapp").expect("remove"));
        assert!(
            registry::open(registry::Root::CurrentUser, &scheme_key("myapp"))
                .expect("open")
                .is_none()
        );

        // A foreign command is left in place.
        let path = scheme_key("other");
        let key = registry::create(registry::Root::CurrentUser, &path).expect("scheme key");
        registry::write_string(&key, "", "URL:other").expect("URL");
        registry::write_string(&key, "URL Protocol", "").expect("URL Protocol");
        let command = registry::create(registry::Root::CurrentUser, &command_key("other"))
            .expect("command key");
        registry::write_string(&command, "", r#""C:\Other\other.exe" "%1""#)
            .expect("foreign command");
        assert!(!remove("other").expect("refuse a foreign key"));
        assert!(
            registry::open(registry::Root::CurrentUser, &path)
                .expect("open")
                .is_some()
        );
    }
}
