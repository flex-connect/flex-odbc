//! Sidecar operation-reply mapping to ODBC return codes and diagnostics.
//!
//! Written for the domain layer and reused by the FFI adapter through a
//! re-export, so reply mapping has one home and the domain does not depend on
//! the C-ABI modules.

use std::borrow::Cow;

use flex_odbc_proto::{AttributeResponse, Diagnostic, OperationResponse, OperationStatus};

use crate::error::IpcError;
use crate::odbc::diag::{
    DiagRecord, DiagSink, SqlState, StateCode, sidecar_communication_message,
    unexpected_reply_message,
};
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
    let message = sidecar_communication_message(context, &error);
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
        records: None,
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

/// Map an `end_tran` reply onto an ODBC return code and diagnostics (ADR 0036 decision 4).
///
/// This is a dedicated mapping, not the shared [`map_reply`]: `SUCCESS` is
/// `SQL_SUCCESS`, `SUCCESS_WITH_INFO` is a warning (default `01000`), `ERROR`
/// or `success = false` is `SQL_ERROR` with the sidecar SQLSTATE (empty ->
/// `HY000`), and `NO_DATA` is an unexpected reply (`HY000`). An `UNSPECIFIED`
/// status falls back to `success`.
pub(in crate::odbc) fn map_end_tran_reply(
    diags: &DiagSink,
    operation: &OperationResponse,
) -> SQLRETURN {
    let status = operation_status(operation);
    if status == OperationStatus::NoData {
        diags.set(
            SqlState::GeneralError,
            0,
            unexpected_reply_message("an end_tran request"),
        );
        return SQL_ERROR;
    }
    if !operation.success || status == OperationStatus::Error {
        let state: StateCode = if operation.sql_state.is_empty() {
            SqlState::GeneralError.into()
        } else {
            operation.sql_state.as_str().into()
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
        return SQL_ERROR;
    }
    if status == OperationStatus::SuccessWithInfo {
        let state: StateCode = if operation.sql_state.is_empty() {
            SqlState::GeneralWarning.into()
        } else {
            operation.sql_state.as_str().into()
        };
        diags.set_reply(
            &operation.diagnostics,
            DiagRecord::new(state, 0, operation.error_message.as_str()),
            SQL_SUCCESS_WITH_INFO,
        );
        return SQL_SUCCESS_WITH_INFO;
    }
    diags.clear();
    SQL_SUCCESS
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

#[cfg(test)]
mod tests {
    use super::*;

    fn reply(status: OperationStatus, success: bool) -> OperationResponse {
        OperationResponse {
            success,
            status: status as i32,
            ..Default::default()
        }
    }

    fn state(diags: &DiagSink) -> String {
        diags
            .records()
            .first()
            .map(|record| record.state_str().to_owned())
            .unwrap_or_default()
    }

    #[test]
    fn end_tran_reply_success_clears_diagnostics() {
        let diags = DiagSink::new();
        diags.set(SqlState::GeneralError, 0, "stale");
        assert_eq!(
            map_end_tran_reply(&diags, &reply(OperationStatus::Success, true)),
            SQL_SUCCESS
        );
        assert!(diags.records().is_empty());
    }

    #[test]
    fn end_tran_reply_warning_defaults_to_01000_and_keeps_the_sidecar_state() {
        let diags = DiagSink::new();
        let mut warning = reply(OperationStatus::SuccessWithInfo, true);
        warning.error_message = "partial".to_owned();
        assert_eq!(map_end_tran_reply(&diags, &warning), SQL_SUCCESS_WITH_INFO);
        assert_eq!(state(&diags), "01000");
        assert_eq!(diags.records()[0].message, "partial");

        let mut explicit = reply(OperationStatus::SuccessWithInfo, true);
        explicit.sql_state = "01004".to_owned();
        assert_eq!(map_end_tran_reply(&diags, &explicit), SQL_SUCCESS_WITH_INFO);
        assert_eq!(state(&diags), "01004");
    }

    #[test]
    fn end_tran_reply_failure_defaults_to_hy000_and_passes_through_sidecar_states() {
        let diags = DiagSink::new();
        let empty = reply(OperationStatus::Error, false);
        assert_eq!(map_end_tran_reply(&diags, &empty), SQL_ERROR);
        assert_eq!(state(&diags), "HY000");
        assert_eq!(
            diags.records()[0].message,
            "The sidecar rejected the operation"
        );

        for sql_state in [
            "25S01", "25S02", "25S03", "40001", "40002", "HYC00", "HY008",
        ] {
            let mut failure = reply(OperationStatus::Error, false);
            failure.sql_state = sql_state.to_owned();
            failure.error_message = "sidecar message".to_owned();
            assert_eq!(map_end_tran_reply(&diags, &failure), SQL_ERROR);
            assert_eq!(state(&diags), sql_state);
            assert_eq!(diags.records()[0].message, "sidecar message");
        }
    }

    #[test]
    fn end_tran_reply_error_status_with_success_true_is_error() {
        let diags = DiagSink::new();
        let mut failure = reply(OperationStatus::Error, true);
        failure.sql_state = "40001".to_owned();
        assert_eq!(map_end_tran_reply(&diags, &failure), SQL_ERROR);
        assert_eq!(state(&diags), "40001");
    }

    #[test]
    fn end_tran_reply_success_status_with_success_false_is_error() {
        let diags = DiagSink::new();
        let mut failure = reply(OperationStatus::Success, false);
        failure.sql_state = "HYC00".to_owned();
        assert_eq!(map_end_tran_reply(&diags, &failure), SQL_ERROR);
        assert_eq!(state(&diags), "HYC00");
    }

    #[test]
    fn end_tran_reply_no_data_is_an_unexpected_reply() {
        let diags = DiagSink::new();
        assert_eq!(
            map_end_tran_reply(&diags, &reply(OperationStatus::NoData, true)),
            SQL_ERROR
        );
        assert_eq!(state(&diags), "HY000");
    }

    #[test]
    fn end_tran_reply_unspecified_falls_back_to_success() {
        let diags = DiagSink::new();
        assert_eq!(
            map_end_tran_reply(&diags, &reply(OperationStatus::Unspecified, true)),
            SQL_SUCCESS
        );
        assert_eq!(
            map_end_tran_reply(&diags, &reply(OperationStatus::Unspecified, false)),
            SQL_ERROR
        );
        assert_eq!(state(&diags), "HY000");
    }

    #[test]
    fn end_tran_reply_posts_the_diagnostics_list_in_order() {
        let diags = DiagSink::new();
        let mut failure = reply(OperationStatus::Error, false);
        failure.sql_state = "40001".to_owned();
        failure.diagnostics = vec![
            Diagnostic {
                sql_state: "40001".to_owned(),
                message: "first".to_owned(),
                ..Default::default()
            },
            Diagnostic {
                sql_state: "40002".to_owned(),
                message: "second".to_owned(),
                ..Default::default()
            },
        ];
        assert_eq!(map_end_tran_reply(&diags, &failure), SQL_ERROR);
        let records = diags.records();
        assert_eq!(records.len(), 2);
        assert_eq!(records[0].state_str(), "40001");
        assert_eq!(records[1].state_str(), "40002");
    }

    #[test]
    fn end_tran_request_failure_maps_timeout_cancel_server_and_transport() {
        let timeout = request_failure(
            IpcError::Timeout { deadline_ms: 1 },
            SqlState::ConnectionTimeoutExpired,
            SqlState::ConnectionFailureDuringTransaction,
            " during end_tran",
        );
        assert_eq!(timeout.state, SqlState::ConnectionTimeoutExpired);
        assert_eq!(timeout.fate, Fate::None);

        let cancelled = request_failure(
            IpcError::Cancelled,
            SqlState::ConnectionTimeoutExpired,
            SqlState::ConnectionFailureDuringTransaction,
            " during end_tran",
        );
        assert_eq!(cancelled.state, SqlState::OperationCanceled);
        assert_eq!(cancelled.fate, Fate::None);

        let server = request_failure(
            IpcError::Server {
                request_id: 1,
                code: "Internal".to_owned(),
                message: "rejected".to_owned(),
            },
            SqlState::ConnectionTimeoutExpired,
            SqlState::ConnectionFailureDuringTransaction,
            " during end_tran",
        );
        assert_eq!(server.state, SqlState::GeneralError);
        assert_eq!(server.fate, Fate::None);

        let transport = request_failure(
            IpcError::Closed,
            SqlState::ConnectionTimeoutExpired,
            SqlState::ConnectionFailureDuringTransaction,
            " during end_tran",
        );
        assert_eq!(
            transport.state,
            SqlState::ConnectionFailureDuringTransaction
        );
        assert_eq!(transport.fate, Fate::ShutdownTransport);
    }
}
