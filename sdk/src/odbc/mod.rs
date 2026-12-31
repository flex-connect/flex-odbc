//! ODBC C types and constants, hand-rolled.
//!
//! `odbc-sys` is deliberately not used: it is built for applications that link
//! the Driver Manager and carries `odbc32` link metadata, while a driver DLL
//! must not import the Driver Manager. We only need a handful of aliases.

// The ODBC C type names are fixed by the ABI. When the module is not publicly
// reachable (the default build), Clippy no longer treats them as exported API
// and would suggest renaming them.
#![cfg_attr(not(feature = "sdk-internals"), allow(clippy::upper_case_acronyms))]

pub mod async_exec;
pub mod attribute_failure;
pub mod attributes;
pub mod auth;
pub mod binding;
pub mod connect;
pub mod convert;
pub mod cursor_mode;
pub mod descriptor;
pub mod descriptor_error;
pub mod diag;
pub mod domain;
pub mod entry_function;
pub mod enumerate;
pub mod error;
pub mod ffi;
pub mod functions;
pub mod handles;
pub mod info;
pub mod info_error;
pub mod parameters;
pub mod response;
pub mod result_set;
#[cfg(test)]
#[path = "tests/result_set_unaligned.rs"]
mod result_set_unaligned;
mod setup_glue;
pub mod sql_normalize;
pub mod sql_types;
pub mod statement_text;
mod stmt;
pub mod type_info;

pub use crate::odbc_types::*;
pub use functions::*;

/// C target type for character data (`SQLGetData`).
pub use convert::SQL_C_CHAR;
pub use convert::types::SQL_C_BINARY as SQL_C_VARBOOKMARK;
/// The fixed-length bookmark C target; the same value as `SQL_C_ULONG`.
pub use convert::types::SQL_C_ULONG as SQL_C_BOOKMARK;
