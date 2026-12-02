//! Panic firewalls and response handling shared by the entrypoints.

use std::panic::{AssertUnwindSafe, catch_unwind};

use flex_odbc_proto::OperationResponse;

use crate::odbc::diag::DiagSink;
use crate::odbc::handles::{self, HandleObject};
use crate::odbc::*;

/// Panic firewall for the FFI boundary.
pub(super) fn guard(body: impl FnOnce() -> SQLRETURN) -> SQLRETURN {
    match catch_unwind(AssertUnwindSafe(body)) {
        Ok(return_code) => return_code,
        Err(_) => SQL_ERROR,
    }
}

/// Panic firewall that also records a diagnostic on the handle the caller used.
///
/// Without this, a panic would return `SQL_ERROR` while a following
/// `SQLGetDiagRec` reported `SQL_NO_DATA`.
pub(super) fn guard_with_handle(
    handle_type: SQLSMALLINT,
    handle: SQLHANDLE,
    body: impl FnOnce() -> SQLRETURN,
) -> SQLRETURN {
    match catch_unwind(AssertUnwindSafe(body)) {
        Ok(return_code) => return_code,
        Err(_) => {
            if let Some(id) = handles::from_handle(handle) {
                if let Some(object) = handles::get(id) {
                    let diags = match (handle_type, &object) {
                        (SQL_HANDLE_ENV, HandleObject::Env(env)) => Some(&env.diags),
                        (SQL_HANDLE_DBC, HandleObject::Dbc(dbc)) => Some(&dbc.diags),
                        (SQL_HANDLE_STMT, HandleObject::Stmt(stmt)) => Some(&stmt.diags),
                        (SQL_HANDLE_DESC, HandleObject::Desc(desc)) => Some(&desc.diags),
                        _ => None,
                    };
                    if let Some(diags) = diags {
                        diags.set(
                            "HY000",
                            0,
                            "Internal error: a panic was caught at the ODBC boundary",
                        );
                    }
                }
            }
            SQL_ERROR
        }
    }
}

/// Map a sidecar operation result onto an ODBC return code and diagnostics.
pub(super) fn handle_operation(diags: &DiagSink, operation: OperationResponse) -> SQLRETURN {
    if operation.success {
        return SQL_SUCCESS;
    }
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
    diags.set(state, 0, message);
    SQL_ERROR
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guard_converts_panics_to_sql_error() {
        assert_eq!(guard(|| panic!("boom")), SQL_ERROR);
        assert_eq!(guard(|| SQL_SUCCESS), SQL_SUCCESS);
    }

    #[test]
    fn panic_leaves_a_diagnostic_on_the_handle() {
        let env = handles::alloc_env();
        let handle = handles::to_handle(env);

        assert_eq!(
            guard_with_handle(SQL_HANDLE_ENV, handle, || panic!("boom")),
            SQL_ERROR
        );
        let records = handles::get_env(env).expect("env").diags.records();
        assert_eq!(records.len(), 1);
        assert_eq!(records[0].state_str(), "HY000");

        assert_eq!(handles::free(SQL_HANDLE_ENV, handle), SQL_SUCCESS);
    }
}
