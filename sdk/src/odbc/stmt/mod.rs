//! Statement domain: phase gates, reply mapping, catalog page mapping, and
//! the fetch family moved out of the FFI statement modules (DP008-ffi-statement-domain-modules).

pub(crate) mod fetch;

use flex_odbc_proto::{Cell, Page, value};

use crate::odbc::convert::types::{SQL_DOUBLE, SQL_FLOAT, SQL_REAL};
use crate::odbc::diag::SqlState;
use crate::odbc::handles;
use crate::odbc::response::handle_operation;
use crate::odbc::{SQL_ERROR, SQLRETURN, SQLSMALLINT};

/// Map a statement operation reply onto ODBC state.
///
/// A `28000` reply means the data source rejected the connection's credential
/// after connect; evict the cached OAuth2 token so a new connect refreshes
/// (ADR 0009 decision 6).
pub(crate) fn handle_statement_operation(
    stmt: &handles::Statement,
    operation: &flex_odbc_proto::OperationResponse,
) -> SQLRETURN {
    if !operation.success && operation.sql_state == crate::odbc::auth::STATE_AUTHORIZATION {
        stmt.connection().evict_oauth2_token();
    }
    handle_operation(stmt.diags(), operation)
}

/// Map a sidecar catalog page to the application's ODBC version.
///
/// Catalog results carry `DATA_TYPE` and (for `SQLColumns`,
/// `SQLProcedureColumns`, and `SQLSpecialColumns`) `COLUMN_SIZE`. Under
/// `SQL_OV_ODBC2` the datetime `DATA_TYPE` reports the 2.x concise code
/// (9/10/11) and approximate-numeric `COLUMN_SIZE` is the binary precision
/// (`SQL_REAL` 24, `SQL_FLOAT`/`SQL_DOUBLE` 53). Under `SQL_OV_ODBC3` the
/// sidecar's `COLUMN_SIZE` passes through unchanged. `SQLGetTypeInfo` is
/// backend-owned (ADR 0026 decision 4): the sidecar publishes the effective ODBC version
/// family and the host does not remap its rows. A result without a `DATA_TYPE`
/// column is untouched.
pub(crate) fn map_catalog_page(env: &handles::Environment, columns: &[&str], page: &mut Page) {
    let Some(data_type_index) = columns.iter().position(|&name| name == "DATA_TYPE") else {
        return;
    };
    let odbc2 = env.is_odbc2();
    let column_size_index = columns.iter().position(|&name| name == "COLUMN_SIZE");
    for row in &mut page.rows {
        let Some(cell) = row.cells.get_mut(data_type_index) else {
            continue;
        };
        let Some(data_type) = catalog_cell_integer(cell) else {
            continue;
        };
        let Ok(data_type) = SQLSMALLINT::try_from(data_type) else {
            continue;
        };
        let mapped = env.sql_type_for_app(data_type);
        if mapped != data_type {
            set_catalog_cell_integer(cell, i64::from(mapped));
        }
        if let Some(index) = column_size_index.filter(|_| odbc2) {
            let binary_precision = match data_type {
                SQL_REAL => Some(24),
                SQL_FLOAT | SQL_DOUBLE => Some(53),
                _ => None,
            };
            if let (Some(size), Some(cell)) = (binary_precision, row.cells.get_mut(index)) {
                set_catalog_cell_integer(cell, size);
            }
        }
    }
}

/// The integer value of a catalog cell, or `None` for a null or non-integer
/// cell.
pub(crate) fn catalog_cell_integer(cell: &Cell) -> Option<i64> {
    match cell.value.as_ref()?.kind.as_ref()? {
        value::Kind::Integer(value) => Some(*value),
        _ => None,
    }
}

/// Replace a catalog cell's integer value, preserving its non-null shape.
fn set_catalog_cell_integer(cell: &mut Cell, integer: i64) {
    cell.null = false;
    cell.value = Some(flex_odbc_proto::Value {
        kind: Some(value::Kind::Integer(integer)),
    });
}

/// Clear the statement's diagnostic records and reset the
/// `SQL_DIAG_ROW_COUNT` header field. Every nondiagnostic statement call runs
/// this after the handle/connection gates.
pub(crate) fn clear_statement_diags(stmt: &handles::Statement) {
    stmt.diags().clear();
    stmt.reset_diag_row_count();
}

/// The `SQL_NEED_DATA` gate for an entrypoint that cannot run while a
/// data-at-execution sequence is open.
///
/// Returns `Some(SQL_ERROR)` and posts `HY010` when the statement is in
/// `SQL_NEED_DATA`, so the caller returns before any request or state change.
/// It runs after the handle and connection gates and the diagnostics clear.
pub(crate) fn need_data_gate(stmt: &handles::Statement) -> Option<SQLRETURN> {
    if stmt.has_data_at_execution() {
        stmt.diags().set(
            SqlState::FunctionSequenceError,
            0,
            "Function sequence error: the statement is in SQL_NEED_DATA",
        );
        Some(SQL_ERROR)
    } else {
        None
    }
}

/// The streamed-output phase gate for an entrypoint outside the ODBC 3.8
/// streamed-parameter whitelist.
pub(crate) fn streamed_phase_gate(stmt: &handles::Statement) -> Option<SQLRETURN> {
    if stmt.has_streamed_phase() {
        stmt.diags().set(
            SqlState::FunctionSequenceError,
            0,
            "Function sequence error: a streamed output parameter is available",
        );
        Some(SQL_ERROR)
    } else {
        None
    }
}

/// The gate for an entrypoint that cannot run while a query is executing or
/// a prepare is in flight. `SQLCancel`/`SQLCancelHandle` stay allowed.
pub(crate) fn executing_gate(stmt: &handles::Statement) -> Option<SQLRETURN> {
    if stmt.is_executing() || stmt.is_preparing() {
        stmt.diags().set(
            SqlState::FunctionSequenceError,
            0,
            "Function sequence error: an operation is in progress on the statement",
        );
        Some(SQL_ERROR)
    } else {
        None
    }
}

/// The combined data-at-execution, streamed-output, and in-flight gate for
/// entrypoints that cannot run in an active phase.
pub(crate) fn active_phase_gate(stmt: &handles::Statement) -> Option<SQLRETURN> {
    need_data_gate(stmt)
        .or_else(|| streamed_phase_gate(stmt))
        .or_else(|| executing_gate(stmt))
}
