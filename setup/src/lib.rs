//! The flex-odbc setup DLL.
//!
//! `flex_odbc_setup.dll` exports only `ConfigDSN` and `ConfigDSNW`. The headless
//! setup path parses the installer's doubly-null-terminated attribute list,
//! resolves the ODBC.INI scope, and drives the shared setup engine. It never
//! opens a window and never spawns a sidecar.

// Unit tests call the exported ABI directly. Production code documents every
// unsafe block; test-only calls are short-lived and audited as test code.
#![cfg_attr(test, allow(clippy::undocumented_unsafe_blocks))]

pub mod attributes;
pub mod config_dsn;
pub mod confirm;
pub mod ffi;
pub mod installer;
pub mod scope;
