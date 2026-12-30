//! The ODBC error model at the FFI edge.
//!
//! Domain code returns a typed [`OdbcError`] or a [`SqlOk`] outcome; [`finish`]
//! is the single place that posts diagnostics, applies the error's [`Fate`],
//! and produces the `SQLRETURN` the C ABI returns.

use std::borrow::Cow;
use std::error::Error;

use crate::auth_error::AuthError;
use crate::odbc::attributes::AttributeError;
use crate::odbc::convert::ConvertError;
use crate::odbc::descriptor::DescriptorSetError;
use crate::odbc::diag::{DiagRecord, DiagSink, SqlState};
use crate::odbc::handles::Environment;
use crate::odbc::{
    SQL_ERROR, SQL_NEED_DATA, SQL_NO_DATA, SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQLRETURN,
};

/// What the FFI edge must do to the transport after an error.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fate {
    /// The session stays usable.
    None,
    /// The transport is unusable and the environment must shut it down.
    ShutdownTransport,
}

/// A typed ODBC failure: SQLSTATE, native error, message, source, and fate.
#[derive(Debug)]
pub struct OdbcError {
    pub state: SqlState,
    pub native: i32,
    pub message: Cow<'static, str>,
    pub source: Option<Box<dyn Error + Send + Sync>>,
    pub fate: Fate,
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
        }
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

/// Post the outcome's diagnostics, apply its fate, and return the SQL code.
pub fn finish(diags: &DiagSink, env: &Environment, result: Result<SqlOk, OdbcError>) -> SQLRETURN {
    finish_with_fate(diags, result, |error| {
        if matches!(error.fate, Fate::ShutdownTransport) {
            env.shutdown();
        }
    })
}

/// [`finish`] with the shutdown routed to one session's channel.
pub(crate) fn finish_session(
    diags: &DiagSink,
    session: &crate::odbc::handles::Session,
    result: Result<SqlOk, OdbcError>,
) -> SQLRETURN {
    finish_with_fate(diags, result, |error| {
        if matches!(error.fate, Fate::ShutdownTransport) {
            session.shutdown();
        }
    })
}

/// [`finish`] with the shutdown routed to the DBC's bound session.
pub fn finish_dbc(
    diags: &DiagSink,
    env: &Environment,
    dbc: &crate::odbc::handles::Connection,
    result: Result<SqlOk, OdbcError>,
) -> SQLRETURN {
    let session = env.session_for_dbc(dbc);
    finish_with_fate(diags, result, |error| {
        if matches!(error.fate, Fate::ShutdownTransport) {
            session.shutdown();
        }
    })
}

fn finish_with_fate(
    diags: &DiagSink,
    result: Result<SqlOk, OdbcError>,
    on_error: impl FnOnce(&OdbcError),
) -> SQLRETURN {
    match result {
        Ok(SqlOk::Success) => {
            diags.clear();
            diags.record_return(SQL_SUCCESS);
            SQL_SUCCESS
        }
        Ok(SqlOk::WithInfo(records)) => {
            diags.set_records(records, SQL_SUCCESS_WITH_INFO);
            SQL_SUCCESS_WITH_INFO
        }
        Ok(SqlOk::NoData) => {
            diags.clear();
            diags.record_return(SQL_NO_DATA);
            SQL_NO_DATA
        }
        Ok(SqlOk::NeedData) => {
            diags.clear();
            diags.record_return(SQL_NEED_DATA);
            SQL_NEED_DATA
        }
        Ok(SqlOk::Recorded(return_code)) => return_code,
        Err(error) => {
            diags.set(error.state, error.native, error.message.as_ref());
            on_error(&error);
            SQL_ERROR
        }
    }
}
