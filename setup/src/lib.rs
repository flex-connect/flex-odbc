//! The flex-odbc setup DLL.
//!
//! `flex_odbc_setup.dll` exports only `ConfigDSN` and `ConfigDSNW`. The headless
//! setup path parses the installer's doubly-null-terminated attribute list,
//! resolves the ODBC.INI scope, and drives the shared setup engine. It never
//! opens a window and never spawns a sidecar.

#![allow(clippy::too_many_lines)]

pub mod attributes;
pub mod config_dsn;
pub mod confirm;
pub mod ffi;
pub mod installer;
pub mod scope;
