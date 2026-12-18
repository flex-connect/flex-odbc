//! Sidecar operation-reply mapping to ODBC return codes and diagnostics.
//!
//! Written for the domain layer and reused by the FFI adapter through a
//! re-export, so reply mapping has one home and the domain does not depend on
//! the C-ABI modules.

use flex_odbc_proto::{OperationResponse, OperationStatus};

use crate::error::{IpcError, bound_diagnostic_message};
use crate::odbc::diag::{DiagRecord, DiagSink};
use crate::odbc::handles;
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

/// Map a failed request onto `SQL_ERROR` and its diagnostic.
///
/// A missed deadline is not a transport failure: it posts `timeout_state`
/// (`HYT00` for a query or login deadline, `HYT01` for a connection deadline).
/// A queued request a cancel tripped before its frame was written posts
/// `HY008`. A server-reported per-request failure posts `HY000`: the channel
/// is intact and the peer rejected this one request. Any other failure posts
/// `transport_state` (`08S01` after establishment, `08001` while establishing)
/// and shuts the sidecar down unless the transport already applied the error's
/// fate.
pub(in crate::odbc) fn handle_request_failure(
    diags: &DiagSink,
    env: &handles::Environment,
    error: &IpcError,
    timeout_state: &'static str,
    transport_state: &'static str,
    context: &str,
) -> SQLRETURN {
    let state = if matches!(error, IpcError::Timeout { .. }) {
        timeout_state
    } else if matches!(error, IpcError::Cancelled) {
        "HY008"
    } else if error.is_request_failure() {
        "HY000"
    } else {
        transport_state
    };
    // The formatted message includes the peer's error text; bound it before it
    // reaches the diagnostic sink so a hostile transport error cannot grow it.
    diags.set(
        state,
        0,
        bound_diagnostic_message(&format!("{context}: {error}")),
    );
    if !error.transport_applied_fate() {
        env.shutdown();
    }
    SQL_ERROR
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
    handle_operation_ref(diags, operation)
}

/// [`handle_operation`] for a caller that still holds the reply to install its
/// `Result`/`Page` from.
pub(in crate::odbc) fn handle_operation_ref(
    diags: &DiagSink,
    operation: &OperationResponse,
) -> SQLRETURN {
    match operation_status(operation) {
        OperationStatus::Success => SQL_SUCCESS,
        OperationStatus::SuccessWithInfo => {
            let state = if operation.sql_state.is_empty() {
                "01000"
            } else {
                operation.sql_state.as_str()
            };
            diags.push_reply(
                &operation.diagnostics,
                DiagRecord::new(state, 0, operation.error_message.clone()),
            );
            SQL_SUCCESS_WITH_INFO
        }
        OperationStatus::NoData => SQL_NO_DATA,
        OperationStatus::Error => operation_error(diags, operation),
        OperationStatus::Unspecified => {
            if operation.success {
                SQL_SUCCESS
            } else {
                operation_error(diags, operation)
            }
        }
    }
}

/// Post an error reply's diagnostic and return `SQL_ERROR`.
fn operation_error(diags: &DiagSink, operation: &OperationResponse) -> SQLRETURN {
    let state = if operation.sql_state.is_empty() {
        "HY000"
    } else {
        operation.sql_state.as_str()
    };
    let message = if operation.error_message.is_empty() {
        "The sidecar rejected the operation"
    } else {
        operation.error_message.as_str()
    };
    diags.set_reply(
        &operation.diagnostics,
        DiagRecord::new(state, 0, message),
        SQL_ERROR,
    );
    SQL_ERROR
}
