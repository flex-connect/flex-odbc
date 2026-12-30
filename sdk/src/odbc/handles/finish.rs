//! Post an FFI outcome on a handle and apply its transport fate.

use crate::odbc::diag::DiagSink;
use crate::odbc::error::{ErrorRecords, Fate, OdbcError, SqlOk};
use crate::odbc::handles::{Connection, Environment, Session};
use crate::odbc::{
    SQL_ERROR, SQL_NEED_DATA, SQL_NO_DATA, SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQLRETURN,
};

/// Post the outcome's diagnostics, apply its fate, and return the SQL code.
pub(crate) fn finish(
    diags: &DiagSink,
    env: &Environment,
    result: Result<SqlOk, OdbcError>,
) -> SQLRETURN {
    finish_with_fate(diags, result, |error| {
        if matches!(error.fate, Fate::ShutdownTransport) {
            env.shutdown();
        }
    })
}

/// [`finish`] with the shutdown routed to one session's channel.
pub(crate) fn finish_session(
    diags: &DiagSink,
    session: &Session,
    result: Result<SqlOk, OdbcError>,
) -> SQLRETURN {
    finish_with_fate(diags, result, |error| {
        if matches!(error.fate, Fate::ShutdownTransport) {
            session.shutdown();
        }
    })
}

/// [`finish`] with the shutdown routed to the DBC's bound session.
pub(crate) fn finish_dbc(
    diags: &DiagSink,
    env: &Environment,
    dbc: &Connection,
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
            match &error.records {
                Some(ErrorRecords::Reply(records)) => {
                    diags.set_records(records.clone(), SQL_ERROR);
                }
                Some(ErrorRecords::ErrorReply(records)) => {
                    diags.set_error_records(records.clone(), SQL_ERROR);
                }
                None => diags.set(error.state, error.native, error.message.as_ref()),
            }
            on_error(&error);
            SQL_ERROR
        }
    }
}
