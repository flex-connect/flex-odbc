//! The curated public API facade for the setup DLL and external consumers.
//!
//! Only the items re-exported here are part of the stable crate surface; the
//! internal modules stay crate-private unless the `sdk-internals` feature is
//! enabled for the conformance harness, tools, and fuzz targets.

pub use crate::config::DriverConfig;
pub use crate::error::ConfigError;
#[cfg(windows)]
pub use crate::odbc::connect::{HostConnectionTester, HostEnumerator};
pub use crate::platform::{decode_ansi, encode_ansi, registry};
#[cfg(windows)]
pub use crate::setup_engine::dialog::Win32Dialog;
pub use crate::setup_engine::dsn;
pub use crate::setup_engine::engine::{
    Confirmation, DialogOutcome, EngineError, Mode, NameField, Outcome, PWD_KEY, RunOptions,
    ScriptedDialog, SetupConfirm, SetupDialog, SetupEngine,
};
pub use crate::setup_engine::registry::{ODBCINI_ROOT_ENV, OdbcIni, Scope};
