//! Statement-text size caps shared by the statement-text readers and
//! `SQL_MAX_STATEMENT_LEN`.
//!
//! The caps live in the neutral [`crate::odbc_types`] module so the
//! information-type vocabulary does not depend on the ODBC module.

#[cfg(test)]
pub(crate) use crate::odbc_types::STATEMENT_HEADROOM;
pub(crate) use crate::odbc_types::{MAX_STATEMENT_BYTES, MAX_STATEMENT_UNITS};
