//! The ODBC error model at the FFI edge.
//!
//! Domain code returns a typed [`OdbcError`] or a [`SqlOk`] outcome; [`finish`]
//! is the single place that posts diagnostics, applies the error's [`Fate`],
//! and produces the `SQLRETURN` the C ABI returns.

use std::borrow::Cow;
use std::error::Error;

use crate::auth_error::AuthError;
use crate::odbc::SQLRETURN;
use crate::odbc::attribute_failure::AttributeError;
use crate::odbc::convert::ConvertError;
use crate::odbc::descriptor_error::DescriptorSetError;
use crate::odbc::diag::{DiagRecord, SqlState};

/// What the FFI edge must do to the transport after an error.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fate {
    /// The session stays usable.
    None,
    /// The transport is unusable and the environment must shut it down.
    ShutdownTransport,
}

/// How [`finish`] posts a sidecar reply's diagnostic records for an error.
#[derive(Debug)]
pub(crate) enum ErrorRecords {
    /// One record per reply diagnostic, severity derived from raw SQLSTATE.
    Reply(Vec<DiagRecord>),
    /// Records from a reply without diagnostics, posted at error severity.
    ErrorReply(Vec<DiagRecord>),
}

/// A typed ODBC failure: SQLSTATE, native error, message, source, and fate.
#[derive(Debug)]
pub struct OdbcError {
    pub state: SqlState,
    pub native: i32,
    pub message: Cow<'static, str>,
    pub source: Option<Box<dyn Error + Send + Sync>>,
    pub fate: Fate,
    pub(crate) records: Option<ErrorRecords>,
}

impl OdbcError {
    /// A failure that leaves the transport usable.
    pub fn new(state: SqlState, native: i32, message: impl Into<Cow<'static, str>>) -> Self {
        Self {
            state,
            native,
            message: message.into(),
            source: None,
            fate: Fate::None,
            records: None,
        }
    }

    /// Attach the exact sidecar reply records to post instead of one record.
    pub(crate) fn with_records(mut self, records: ErrorRecords) -> Self {
        self.records = Some(records);
        self
    }
}

impl From<ConvertError> for OdbcError {
    fn from(error: ConvertError) -> Self {
        Self::new(
            SqlState::from_code(error.sql_state).unwrap_or(SqlState::GeneralError),
            0,
            error.message,
        )
    }
}

impl From<AuthError> for OdbcError {
    fn from(error: AuthError) -> Self {
        Self::new(
            SqlState::from_code(error.sql_state).unwrap_or(SqlState::GeneralError),
            0,
            error.message,
        )
    }
}

impl From<AttributeError> for OdbcError {
    fn from(error: AttributeError) -> Self {
        Self::new(
            SqlState::from_code(error.sql_state()).unwrap_or(SqlState::GeneralError),
            0,
            error.message(),
        )
    }
}

impl From<DescriptorSetError> for OdbcError {
    fn from(error: DescriptorSetError) -> Self {
        Self::new(
            SqlState::from_code(error.sql_state()).unwrap_or(SqlState::GeneralError),
            0,
            error.message(),
        )
    }
}

/// A successful ODBC outcome that still needs a return code.
#[derive(Debug)]
pub enum SqlOk {
    /// `SQL_SUCCESS` with no diagnostic record.
    Success,
    /// `SQL_SUCCESS_WITH_INFO` with the given records.
    WithInfo(Vec<DiagRecord>),
    /// `SQL_NO_DATA` with no diagnostic record.
    NoData,
    /// `SQL_NEED_DATA` with no diagnostic record.
    NeedData,
    /// The domain already recorded the return code and any diagnostic records
    /// on the handle's sink; the FFI edge returns `code` unchanged.
    Recorded(SQLRETURN),
}
