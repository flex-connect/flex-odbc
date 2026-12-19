//! Sidecar operation-reply mapping to ODBC return codes and diagnostics.
//!
//! Written for the domain layer and reused by the FFI adapter through a
//! re-export, so reply mapping has one home and the domain does not depend on
//! the C-ABI modules.

use std::borrow::Cow;

use flex_odbc_proto::{AttributeResponse, Diagnostic, OperationResponse, OperationStatus};

use crate::error::IpcError;
use crate::odbc::diag::{DiagRecord, DiagSink, SqlState, StateCode};
use crate::odbc::error::{Fate, OdbcError};
use crate::odbc::*;

/// The reply's explicit status, or `UNSPECIFIED` when a protocol-v1 sidecar
/// omitted it (or sent a value this host does not know).
pub(in crate::odbc) fn operation_status(operation: &OperationResponse) -> OperationStatus {
    OperationStatus::try_from(operation.status).unwrap_or(OperationStatus::Unspecified)
}

/// Whether the reply is a successful outcome whose payload the caller should
/// install. An `UNSPECIFIED` status falls back to `success`.
pub(in crate::odbc) fn operation_succeeded(operation: &OperationResponse) -> bool {
    match operation_status(operation) {
        OperationStatus::Success | OperationStatus::SuccessWithInfo => true,
        OperationStatus::NoData | OperationStatus::Error => false,
        OperationStatus::Unspecified => operation.success,
    }
}

/// Map a failed request onto a typed [`OdbcError`].
///
/// A missed deadline is not a transport failure: it posts `timeout_state`
/// (`HYT00` for a query or login deadline, `HYT01` for a connection deadline).
/// A queued request a cancel tripped before its frame was written posts
/// `HY008`. A server-reported per-request failure posts `HY000`: the channel
/// is intact and the peer rejected this one request. Any other failure posts
/// `transport_state` (`08S01` after establishment, `08001` while establishing)
/// and shuts the sidecar down unless the transport already applied the error's
/// fate.
pub(in crate::odbc) fn request_failure(
    error: IpcError,
    timeout_state: SqlState,
    transport_state: SqlState,
    context: &str,
) -> OdbcError {
    let state = if matches!(&error, IpcError::Timeout { .. }) {
        timeout_state
    } else if matches!(&error, IpcError::Cancelled) {
        SqlState::OperationCanceled
    } else if error.is_request_failure() {
        SqlState::GeneralError
    } else {
        transport_state
    };
    // The formatted message includes the peer's error text; the sink bounds it
    // before it reaches the diagnostic record so a hostile transport error
    // cannot grow it.
    let message = format!("Sidecar communication failed{context}: {error}");
    let fate = if error.transport_applied_fate() {
        Fate::None
    } else {
        Fate::ShutdownTransport
    };
    OdbcError {
        state,
        native: 0,
        message: Cow::Owned(message),
        source: Some(Box::new(error)),
        fate,
    }
}

/// The common shape of an operation or attribute reply for [`map_reply`].
pub(in crate::odbc) trait StatusReply {
    /// The default error message when the reply carries none.
    const REJECTED: &'static str;

    fn status(&self) -> OperationStatus;
    fn success(&self) -> bool;
    fn sql_state(&self) -> &str;
    fn message(&self) -> &str;
    fn diagnostics(&self) -> &[Diagnostic];
}

impl StatusReply for OperationResponse {
    const REJECTED: &'static str = "The sidecar rejected the operation";

    fn status(&self) -> OperationStatus {
        OperationStatus::try_from(self.status).unwrap_or(OperationStatus::Unspecified)
    }

    fn success(&self) -> bool {
        self.success
    }

    fn sql_state(&self) -> &str {
        self.sql_state.as_str()
    }

    fn message(&self) -> &str {
        self.error_message.as_str()
    }

    fn diagnostics(&self) -> &[Diagnostic] {
        &self.diagnostics
    }
}

impl StatusReply for AttributeResponse {
    const REJECTED: &'static str = "The sidecar rejected the attribute";

    fn status(&self) -> OperationStatus {
        OperationStatus::try_from(self.status).unwrap_or(OperationStatus::Unspecified)
    }

    fn success(&self) -> bool {
        self.success
    }

    fn sql_state(&self) -> &str {
        self.sql_state.as_str()
    }

    fn message(&self) -> &str {
        self.error_message.as_str()
    }

    fn diagnostics(&self) -> &[Diagnostic] {
        &self.diagnostics
    }
}

/// Map a sidecar operation result onto an ODBC return code and diagnostics.
///
/// `SUCCESS` posts no record, `SUCCESS_WITH_INFO` posts the reply's SQLSTATE
/// (default `01000`) and message, `NO_DATA` posts no record, and `ERROR` posts
/// its SQLSTATE (default `HY000`) and message. `UNSPECIFIED` keeps the
/// protocol-v1 behavior derived from `success`.
pub(in crate::odbc) fn handle_operation(
    diags: &DiagSink,
    operation: &OperationResponse,
) -> SQLRETURN {
    map_reply(diags, operation)
}

/// Map any reply implementing [`StatusReply`] onto an ODBC return code and
/// diagnostics.
pub(in crate::odbc) fn map_reply<R: StatusReply>(diags: &DiagSink, reply: &R) -> SQLRETURN {
    match reply.status() {
        OperationStatus::Success => SQL_SUCCESS,
        OperationStatus::SuccessWithInfo => {
            let state: StateCode = if reply.sql_state().is_empty() {
                SqlState::GeneralWarning.into()
            } else {
                reply.sql_state().into()
            };
            diags.push_reply(
                reply.diagnostics(),
                DiagRecord::new(state, 0, reply.message()),
            );
            SQL_SUCCESS_WITH_INFO
        }
        OperationStatus::NoData => SQL_NO_DATA,
        OperationStatus::Error => reply_error(diags, reply),
        OperationStatus::Unspecified => {
            if reply.success() {
                SQL_SUCCESS
            } else {
                reply_error(diags, reply)
            }
        }
    }
}

/// Post an error reply's diagnostic and return `SQL_ERROR`.
fn reply_error<R: StatusReply>(diags: &DiagSink, reply: &R) -> SQLRETURN {
    let state: StateCode = if reply.sql_state().is_empty() {
        SqlState::GeneralError.into()
    } else {
        reply.sql_state().into()
    };
    let message = if reply.message().is_empty() {
        R::REJECTED
    } else {
        reply.message()
    };
    diags.set_reply(
        reply.diagnostics(),
        DiagRecord::new(state, 0, message),
        SQL_ERROR,
    );
    SQL_ERROR
}
