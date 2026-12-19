//! Statement entrypoints: execute, fetch, get-data, metadata, and close/free.

use flex_odbc_proto::{
    AttributeResponse, AttributeScope, Cell, Column, DescribeParamRequest, ExecDirectRequest,
    ExecuteRequest, FetchRequest, FreeCursorRequest, FreeStmtRequest, GetAttributeRequest,
    MoreResultsRequest, OperationStatus, Page, PrepareRequest, Row, SetAttributeRequest,
    SetPosOperation, SetPosRequest, SetPosValue, attribute_response, request, response,
    set_attribute_request, value,
};

use crate::odbc::attributes::{self, AttributeSet, AttributeValue, CursorCapabilities};
use crate::odbc::convert::parameter;
use crate::odbc::convert::types::{
    CType, SQL_APD_TYPE, SQL_ARD_TYPE, SQL_BINARY, SQL_C_WCHAR, SQL_CHAR, SQL_DATE, SQL_DECIMAL,
    SQL_DOUBLE, SQL_FLOAT, SQL_INTERVAL_DAY, SQL_INTERVAL_DAY_TO_HOUR, SQL_INTERVAL_DAY_TO_MINUTE,
    SQL_INTERVAL_DAY_TO_SECOND, SQL_INTERVAL_HOUR, SQL_INTERVAL_HOUR_TO_MINUTE,
    SQL_INTERVAL_HOUR_TO_SECOND, SQL_INTERVAL_MINUTE, SQL_INTERVAL_MINUTE_TO_SECOND,
    SQL_INTERVAL_MONTH, SQL_INTERVAL_SECOND, SQL_INTERVAL_YEAR, SQL_INTERVAL_YEAR_TO_MONTH,
    SQL_LONGVARBINARY, SQL_LONGVARCHAR, SQL_NUMERIC, SQL_REAL, SQL_TIME, SQL_TIMESTAMP,
    SQL_TYPE_DATE, SQL_TYPE_TIME, SQL_TYPE_TIMESTAMP, SQL_VARBINARY, SQL_VARCHAR, SQL_WCHAR,
    SQL_WLONGVARCHAR, SQL_WVARCHAR, is_known_sql_type,
};
use crate::odbc::descriptor::{
    ColumnBinding, DescriptorFieldValue, DescriptorFieldValueKind, DescriptorKind,
    DescriptorSetError, NUMERIC_SOURCE_PRECISION_DEFAULT, ParameterBinding, ParameterMetadata,
    is_header_field, set_field_value_kind,
};
use crate::odbc::handles::{self, DescriptorParent, WireStmtId};
use crate::odbc::parameters;
use crate::odbc::result_set::{
    self, BookmarkMode, BoundRow, CursorStep, CursorType, FetchMode, FetchOrientation, ResultSet,
    RowOutcome, RowsetPosition, rowset_return_code,
};
use crate::odbc::sql_normalize::mappings;
use crate::odbc::*;
use crate::platform::encode_ansi;
use prost::Message as _;

use super::common::{
    guard_with_handle, handle_attribute_reply, handle_operation, handle_operation_ref,
    handle_request_failure, operation_status, operation_succeeded, request_attribute,
    set_attribute_error, write_attribute_output,
};
use super::strings::{
    read_bytes, read_string, read_wide_string, read_wide_units, write_desc_rec_name,
    write_desc_rec_name_wide, write_output_string, write_output_string_whole_chars,
    write_wide_output_string, write_wide_output_string_bytes,
    write_wide_output_string_bytes_whole_units,
};
use crate::odbc::handles::TEARDOWN_TIMEOUT;

/// Map a statement operation reply onto ODBC state.
///
/// A `28000` reply means the data source rejected the connection's credential
/// after connect; evict the cached OAuth2 token so a new connect refreshes
/// (ADR 0009 decision 6).
fn handle_statement_operation(
    stmt: &handles::Statement,
    operation: &flex_odbc_proto::OperationResponse,
) -> SQLRETURN {
    if !operation.success
        && operation.sql_state == crate::odbc::auth::STATE_AUTHORIZATION
        && let Some(connection) = handles::get_dbc(stmt.connection())
    {
        connection.evict_oauth2_token();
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
/// sidecar's `COLUMN_SIZE` passes through unchanged; `SQLGetTypeInfo` stays
/// version-independent and declares the binary form through `NUM_PREC_RADIX`
/// 2. A result without a `DATA_TYPE` column is untouched.
fn map_catalog_page(env: &handles::Environment, columns: &[Column], page: &mut Page) {
    let Some(data_type_index) = columns.iter().position(|column| column.name == "DATA_TYPE") else {
        return;
    };
    let odbc2 = env.is_odbc2();
    let column_size_index = columns
        .iter()
        .position(|column| column.name == "COLUMN_SIZE");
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
fn catalog_cell_integer(cell: &Cell) -> Option<i64> {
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

/// Install a successful sidecar-backed catalog reply.
///
/// A successful reply without `Result` column metadata is malformed: it must
/// not open a zero-column cursor, so it posts `HY000` and returns `SQL_ERROR`.
/// A missing `Page` with a present `Result` is a valid empty first page.
fn install_catalog_reply(
    stmt: &handles::Statement,
    env: &handles::Environment,
    operation: flex_odbc_proto::OperationResponse,
    request: &str,
) -> SQLRETURN {
    if operation.result.is_none() {
        stmt.diags().set(
            "HY000",
            0,
            format!("The sidecar returned a successful response to {request} without a result"),
        );
        return SQL_ERROR;
    }
    // A SUCCESS_WITH_INFO reply installs its payload exactly like SUCCESS and
    // then returns the warning code with its diagnostic.
    let return_code = handle_operation_ref(stmt.diags(), &operation);
    let result = operation.result.unwrap_or_default();
    // A successful catalog reply always opens a cursor, even when the filtered
    // list is empty.
    let mut page = operation.page.unwrap_or_default();
    map_catalog_page(env, &result.columns, &mut page);
    let installed =
        stmt.install_catalog_result(result, page, env.capabilities().supports_static_cursor);
    if installed != SQL_SUCCESS {
        return installed;
    }
    return_code
}

/// Best-effort `free_stmt` notification for a statement that is being dropped.
///
/// The reply and any IPC error are ignored; the local handle free decides the
/// return code. The send runs under the fixed teardown deadline, not the DBC
/// connection timeout, because the reply is discarded.
pub(super) fn notify_free_stmt(statement_id: usize) {
    let Some(stmt) = handles::get_stmt(handles::StmtId::from(statement_id)) else {
        return;
    };
    let Some(dbc) = handles::get_dbc(stmt.connection()) else {
        return;
    };
    let Some(env) = handles::get_env(dbc.env()) else {
        return;
    };
    let outcome = env.notify(
        &dbc,
        |connection_id| {
            request::Body::FreeStmt(FreeStmtRequest {
                connection_id,
                statement_id: WireStmtId::from(statement_id).get(),
            })
        },
        Some(TEARDOWN_TIMEOUT),
    );
    env.record_teardown_failure("free_stmt", &outcome);
}

/// Whether a failed `free_cursor` keeps the buffered result set for a retry.
///
/// The page is retained only when the transport already applied the error's
/// fate (`Timeout`, `Aborted`, `Server`, `Reestablish`). Every other failure is
/// fatal and drops the page, so a page of up to 64 MiB is not held until the
/// statement is freed, disconnected, or re-executed. `is_server_failure` is the
/// wrong predicate: it is also true for the retryable variants.
fn retains_result_after_release_failure(error: &crate::error::IpcError) -> bool {
    error.transport_applied_fate()
}

/// The `SQL_NEED_DATA` gate for an entrypoint that cannot run while a
/// data-at-execution sequence is open.
///
/// Returns `Some(SQL_ERROR)` and posts `HY010` when the statement is in
/// `SQL_NEED_DATA`, so the caller returns before any request or state change.
/// It runs after the handle and connection gates and the diagnostics clear.
fn need_data_gate(stmt: &handles::Statement) -> Option<SQLRETURN> {
    if stmt.has_data_at_execution() {
        stmt.diags().set(
            "HY010",
            0,
            "Function sequence error: the statement is in SQL_NEED_DATA",
        );
        Some(SQL_ERROR)
    } else {
        None
    }
}

/// Release the sidecar cursor state for a statement whose buffered cursor is
/// open, and clear the buffer once the release succeeds.
///
/// `SQLCloseCursor` and `SQLFreeStmt(SQL_CLOSE)` send `free_cursor` only when
/// they hold a cursor. A sidecar error reply keeps the buffered cursor open
/// (so a retry can release it) and is mapped through `OperationResponse`; a
/// transport failure is `08S01` with the sidecar shut down and a missed
/// deadline is `HYT00`. No object lock is held across the round trip.
fn release_cursor(
    stmt: &handles::Statement,
    dbc: &handles::Connection,
    env: &handles::Environment,
    statement_id: usize,
) -> SQLRETURN {
    let query_deadline = stmt.attributes().query_timeout();
    match env.request_with_refresh(
        dbc,
        |connection_id| {
            request::Body::FreeCursor(FreeCursorRequest {
                connection_id,
                statement_id: WireStmtId::from(statement_id).get(),
            })
        },
        query_deadline,
    ) {
        Ok(response::Body::Operation(operation)) if operation_succeeded(&operation) => {
            // A SUCCESS_WITH_INFO reply released the cursor and then reports
            // its warning, exactly like the execute paths.
            let return_code = handle_operation_ref(stmt.diags(), &operation);
            if stmt.lock_result().take().is_some() {
                stmt.close_cursor();
            }
            return_code
        }
        Ok(response::Body::Operation(operation)) => handle_statement_operation(stmt, &operation),
        Ok(_) => {
            stmt.diags().set(
                "HY000",
                0,
                "The sidecar returned an unexpected response to free_cursor",
            );
            SQL_ERROR
        }
        Err(error) => {
            // A fatal failure shuts the sidecar down, so the buffered page can
            // never be released; drop it instead of holding up to 64 MiB until
            // the statement is freed, disconnected, or re-executed.
            if !retains_result_after_release_failure(&error) {
                let _ = stmt.lock_result().take();
            }
            handle_request_failure(
                stmt.diags(),
                env,
                &error,
                "HYT00",
                "08S01",
                "Sidecar communication failed",
            )
        }
    }
}

/// Whether the statement's effective cursor type is static and the connected
/// sidecar advertised static-cursor support (ADR 0010 decision 3).
///
/// A sidecar that did not advertise support never receives `static_cursor =
/// true` or a position-addressed fetch.
fn static_cursor_requested(env: &handles::Environment, stmt: &handles::Statement) -> bool {
    stmt.attributes().cursor_type() == CursorType::Static
        && env.capabilities().supports_static_cursor
}

/// The encoded length of a page-carrying request with no parameters.
///
/// The parameter budget subtracts this skeleton so the query text and fixed
/// fields leave room inside the transport's message bound. `request_id` 0 is
/// the smallest possible envelope; the final encoded-length check before
/// enqueue is authoritative for the actual id.
fn parameter_reserve(body: request::Body) -> usize {
    let request = flex_odbc_proto::Request {
        protocol_version: crate::ipc::PROTOCOL_VERSION,
        request_id: 0,
        body: Some(body),
    };
    request.encoded_len()
}

/// Install the execute reply's result set, recording the cursor type that was
/// snapshotted for this cursor. A malformed static page or a column nullability
/// outside `SQL_NO_NULLS`/`SQL_NULLABLE`/`SQL_NULLABLE_UNKNOWN` is `HY000`; in
/// the latter case no result set or IRD record is installed.
fn install_result(
    stmt: &handles::Statement,
    result: flex_odbc_proto::Result,
    page: Page,
    row_limit: usize,
    cursor_type: CursorType,
) -> SQLRETURN {
    // Build the result set first: a malformed static page must install neither
    // a cursor nor IRD records, leaving the statement's prepare-time IRD in
    // place.
    let result_set = match ResultSet::with_cursor(result, page, row_limit, cursor_type) {
        Ok(result_set) => result_set,
        Err(error) => {
            stmt.diags().set(
                "HY000",
                0,
                format!("Malformed static cursor page: {}", error.message),
            );
            return SQL_ERROR;
        }
    };
    if !stmt.ird().materialize(&result_set.result.columns) {
        stmt.diags().set(
            "HY000",
            0,
            "The sidecar returned an invalid column nullability",
        );
        return SQL_ERROR;
    }
    stmt.attributes()
        .substitute_for_open_cursor_with_capability(
            cursor_type == CursorType::Static && stmt.supports_set_pos(),
        );
    let mut result_set = result_set;
    result_set.bookmark_mode = stmt.attributes().bookmark_mode();
    *stmt.lock_result() = Some(result_set);
    SQL_SUCCESS
}

/// Resolve the row count an execute reply caches. A searched-DML
/// `affected_rows` wins over the page-derived `fallback`; a searched DML whose
/// count the backend could not report (`affected_rows_unavailable`) caches
/// "not available"; a count that does not fit `SQLLEN` is a malformed reply
/// (`HY000`).
fn reply_row_count(
    stmt: &handles::Statement,
    operation: &flex_odbc_proto::OperationResponse,
    fallback: SQLLEN,
) -> Option<SQLLEN> {
    match operation.affected_rows {
        None if operation.affected_rows_unavailable == Some(true) => {
            Some(handles::UNKNOWN_ROW_COUNT)
        }
        None => Some(fallback),
        Some(count) => match SQLLEN::try_from(count) {
            Ok(count) => Some(count),
            Err(_) => {
                stmt.diags()
                    .set("HY000", 0, format!("Malformed affected row count: {count}"));
                None
            }
        },
    }
}

/// The diagnostic message for a parameter conversion warning, input or output.
fn conversion_warning_message(state: &str) -> &'static str {
    match state {
        "01004" => "String data, right truncated",
        _ => "Fractional truncation",
    }
}

/// Shared execution path behind `SQLExecDirect` and `SQLExecDirectW`.
///
/// The caller has already validated the handle, the connection state, the text
/// pointer, and the length, and decoded the text to `query`. This snapshots the
/// APD; when any binding is data-at-execution it validates the other bindings,
/// enters the `SQL_NEED_DATA` state without a request, and retains the text for
/// the final `SQLParamData`. Otherwise it materializes the parameters and runs
/// the direct execute.
fn exec_direct(
    dbc: &handles::Connection,
    stmt: &handles::Statement,
    statement_id: usize,
    query: String,
) -> SQLRETURN {
    let Some(env) = handles::get_env(dbc.env()) else {
        stmt.diags()
            .set("08001", 0, "The environment is not available");
        return SQL_ERROR;
    };

    // Snapshot the APD before resetting execution state: a conversion
    // failure is a validation failure and leaves the previous state alone.
    let apd = stmt.effective_apd();
    let bindings = apd.bound_parameters();
    // Multi-row parameter arrays are not implemented: a set size above one
    // would make the APD pointers arrays. Reject before any request or state
    // change. The reference ignores the parameter-set size when no parameter
    // is bound, so an unused APD array size keeps the single-row behavior; a
    // size of 0 or 1 does too.
    if apd.array_size() > 1 && !bindings.is_empty() {
        stmt.diags().set(
            "HYC00",
            0,
            "Optional feature not implemented: multi-row parameter arrays",
        );
        return SQL_ERROR;
    }
    let has_output = bindings
        .iter()
        .any(|(_, binding)| parameter::is_output_capable(binding));

    // SAFETY: SQLBindParameter requires the application buffers to remain
    // valid until the statement is executed.
    let data_at_execution = unsafe { parameter::data_at_execution_numbers(&bindings) };
    if !data_at_execution.is_empty() {
        // Validate every other binding now; the data-at-execution buffers are
        // not read until their SQLPutData chunks arrive.
        // SAFETY: forwarded from the caller; only non-assembled buffers are read.
        if let Err(error) = unsafe { parameter::validate_parameter_values(&bindings) } {
            stmt.diags().set(error.sql_state, 0, error.message);
            return SQL_ERROR;
        }
        // An output-capable binding needs a sidecar that returns output values;
        // reject before entering the need-data state.
        if has_output && !env.capabilities().supports_output_parameters {
            stmt.diags().set(
                "HYC00",
                0,
                "Optional feature not implemented: the sidecar does not support output parameters",
            );
            return SQL_ERROR;
        }
        stmt.begin_data_at_execution(handles::DataAtExecutionState::new(
            handles::DataAtExecutionTarget::Direct(query),
            bindings,
            data_at_execution,
        ));
        return SQL_NEED_DATA;
    }

    // Reserve the envelope and query text in the parameter budget so the
    // assembled request fits the transport's message bound.
    let reserve = parameter_reserve(request::Body::ExecDirect(ExecDirectRequest {
        connection_id: dbc.connection_id().get(),
        statement_id: WireStmtId::from(statement_id).get(),
        max_rows: stmt.page_rows(),
        max_bytes: HOST_PAGE_BYTES,
        query: query.clone(),
        parameters: Vec::new(),
        static_cursor: static_cursor_requested(&env, stmt),
        row_limit: stmt.attributes().max_rows() as u64,
    }));

    // SAFETY: SQLBindParameter requires the application buffers to remain
    // valid until the statement is executed.
    let values = match unsafe {
        parameter::parameter_values_with_capabilities(
            &bindings,
            env.capabilities().supports_wide_decimal,
            reserve,
        )
    } {
        Ok(values) => values,
        Err(error) => {
            stmt.diags().set(error.sql_state, 0, error.message);
            return SQL_ERROR;
        }
    };

    run_exec_direct(
        dbc,
        stmt,
        statement_id,
        query,
        &bindings,
        values.parameters,
        values.warning,
    )
}

/// Send an `exec_direct` request and install or map its reply.
fn run_exec_direct(
    dbc: &handles::Connection,
    stmt: &handles::Statement,
    statement_id: usize,
    query: String,
    bindings: &[(usize, ParameterBinding)],
    parameters: Vec<flex_odbc_proto::Parameter>,
    parameter_warning: Option<&'static str>,
) -> SQLRETURN {
    let Some(env) = handles::get_env(dbc.env()) else {
        stmt.diags()
            .set("08001", 0, "The environment is not available");
        return SQL_ERROR;
    };

    // An output-capable binding needs a sidecar that returns output values;
    // reject before any execute frame.
    let has_output = bindings
        .iter()
        .any(|(_, binding)| parameter::is_output_capable(binding));
    if has_output && !env.capabilities().supports_output_parameters {
        stmt.diags().set(
            "HYC00",
            0,
            "Optional feature not implemented: the sidecar does not support output parameters",
        );
        return SQL_ERROR;
    }

    // A new execution replaces the previous result and prepared state, and
    // replaces any open cursor as a close followed by a new open: the
    // requested attribute values are reinstated so the new cursor installs
    // from the application's request. A request failure leaves the statement
    // idle; a validation failure leaves the previous state unchanged.
    stmt.begin_exec_direct(env.capabilities().supports_static_cursor);

    let static_cursor = static_cursor_requested(&env, stmt);
    let row_limit = stmt.attributes().max_rows();
    // Retain the original text (before parameter substitution on the sidecar)
    // so `SQLDescribeParam` can parse its markers while the cursor is live.
    let direct_query = query.clone();
    let query_deadline = stmt.attributes().query_timeout();
    match env.request_with_refresh(
        dbc,
        |connection_id| {
            request::Body::ExecDirect(ExecDirectRequest {
                connection_id,
                statement_id: WireStmtId::from(statement_id).get(),
                // The host drives bulk reads with a bounded page size.
                max_rows: stmt.page_rows(),
                max_bytes: HOST_PAGE_BYTES,
                query,
                parameters,
                static_cursor,
                row_limit: row_limit as u64,
            })
        },
        query_deadline,
    ) {
        Ok(response::Body::Operation(operation)) if operation_succeeded(&operation) => {
            // A SUCCESS_WITH_INFO reply installs its payload exactly like
            // SUCCESS and then returns the warning code with its diagnostic.
            let return_code = handle_operation_ref(stmt.diags(), &operation);
            // The row count is fixed when the result is installed: a searched
            // DML reports its affected rows, an empty initial page is a
            // zero-row result set, and every other successful execute (a
            // non-empty result set or a non-query with no page) reports "not
            // available".
            let fallback = match operation.page.as_ref() {
                Some(page) if page.rows.is_empty() && !page.has_more => 0,
                _ => handles::UNKNOWN_ROW_COUNT,
            };
            let Some(row_count) = reply_row_count(stmt, &operation, fallback) else {
                return SQL_ERROR;
            };
            let result = operation.result.unwrap_or_default();
            match operation.page {
                Some(page) => {
                    // The IRD is the host's column-metadata source and is
                    // materialized from the result the sidecar returned.
                    let cursor_type = if static_cursor {
                        CursorType::Static
                    } else {
                        CursorType::ForwardOnly
                    };
                    let installed = install_result(stmt, result, page, row_limit, cursor_type);
                    if installed != SQL_SUCCESS {
                        return installed;
                    }
                }
                // A successful statement without a page has no result set.
                None => *stmt.lock_result() = None,
            }
            // The statement is now in the executed state even when it
            // produced no result set.
            stmt.mark_executed(row_count);
            stmt.mark_direct_executed(direct_query);
            // SAFETY: every binding in the snapshot was validated at bind
            // time; the C value and indicator pointers it stores remain the
            // caller's until the statement is freed or rebound, and the
            // FFI adapter holds the statement for this write.
            let output_warning = match unsafe {
                parameter::write_output_parameters(bindings, &operation.output_parameters)
            } {
                Ok(warning) => warning,
                Err(error) => {
                    stmt.diags().set(error.sql_state, 0, error.message);
                    return SQL_ERROR;
                }
            };
            if let Some(state) = output_warning {
                stmt.diags()
                    .push(state, 0, conversion_warning_message(state));
                return SQL_SUCCESS_WITH_INFO;
            }
            if let Some(state) = parameter_warning {
                stmt.diags()
                    .push(state, 0, conversion_warning_message(state));
                return SQL_SUCCESS_WITH_INFO;
            }
            return_code
        }
        Ok(response::Body::Operation(operation)) => {
            if operation_status(&operation) == OperationStatus::NoData {
                // SQL_NO_DATA posts no diagnostic. The execution state and
                // result/IRD were already reset before the request, so the
                // statement is executed with no result set; a searched DML
                // reports its affected rows (normally zero for the captured
                // no-row update and delete).
                let Some(row_count) = reply_row_count(stmt, &operation, 0) else {
                    return SQL_ERROR;
                };
                stmt.mark_executed(row_count);
                stmt.mark_direct_executed(direct_query);
                stmt.diags().record_return(SQL_NO_DATA);
                return SQL_NO_DATA;
            }
            handle_statement_operation(stmt, &operation)
        }
        Ok(_) => {
            stmt.diags().set(
                "HY000",
                0,
                "The sidecar returned an unexpected response to exec_direct",
            );
            SQL_ERROR
        }
        Err(error) => handle_request_failure(
            stmt.diags(),
            &env,
            &error,
            "HYT00",
            "08S01",
            "Sidecar communication failed",
        ),
    }
}

/// Post `SQL_ERROR`/`22018` for statement text that is not valid in the active
/// code page or contains a lone surrogate.
fn invalid_statement_encoding(diags: &crate::odbc::diag::DiagSink) -> SQLRETURN {
    diags.set("22018", 0, "Invalid character value for cast specification");
    SQL_ERROR
}

/// Normalize ANSI statement text, posting `22018` on invalid `CP_ACP` bytes.
fn normalize_ansi_statement(
    diags: &crate::odbc::diag::DiagSink,
    bytes: &[u8],
) -> Result<String, SQLRETURN> {
    mappings::normalize_ansi(bytes).ok_or_else(|| invalid_statement_encoding(diags))
}

/// Normalize wide statement units and convert to a `String`, posting `22018`
/// on a lone surrogate.
fn normalize_wide_statement(
    diags: &crate::odbc::diag::DiagSink,
    units: &[u16],
) -> Result<String, SQLRETURN> {
    let normalized = mappings::normalize_units(units);
    String::from_utf16(&normalized).map_err(|_| invalid_statement_encoding(diags))
}

#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn SQLExecDirect(
    statement_handle: SQLHSTMT,
    statement_text: *mut SQLCHAR,
    text_length: SQLINTEGER,
) -> SQLRETURN {
    guard_with_handle(SQL_HANDLE_STMT, statement_handle, || {
        let Some(stmt_id) = handles::from_handle(statement_handle) else {
            return SQL_INVALID_HANDLE;
        };
        let Some(stmt) = handles::get_stmt(handles::StmtId::from(stmt_id)) else {
            return SQL_INVALID_HANDLE;
        };
        let Some(dbc) = handles::get_dbc(stmt.connection()) else {
            return SQL_INVALID_HANDLE;
        };
        // A disconnected connection has no live statement handles; the same
        // condition SQLDisconnect leaves behind after invalidating them.
        if !dbc.is_connected() {
            return SQL_INVALID_HANDLE;
        }
        stmt.diags().clear();
        if let Some(return_code) = need_data_gate(&stmt) {
            return return_code;
        }

        if statement_text.is_null() {
            stmt.diags().set("HY009", 0, "Invalid use of null pointer");
            return SQL_ERROR;
        }

        if text_length <= 0 && text_length != SQL_NTS as SQLINTEGER {
            stmt.diags()
                .set("HY090", 0, "Invalid string or buffer length");
            return SQL_ERROR;
        }

        // SAFETY: the caller guarantees the buffer is readable for
        // `text_length` bytes, or NUL-terminated for SQL_NTS.
        let bytes = match unsafe { read_bytes(statement_text, text_length) } {
            Ok(bytes) => bytes,
            Err(error) => {
                stmt.diags().set(
                    "HY090",
                    0,
                    format!("Invalid string or buffer length: {error}"),
                );
                return SQL_ERROR;
            }
        };
        // Decode the validated CP_ACP bytes strictly and normalize once before
        // the wire (ADR 0017 §2, §7). Invalid input is `22018` with no request.
        let query = match normalize_ansi_statement(stmt.diags(), &bytes) {
            Ok(query) => query,
            Err(return_code) => return return_code,
        };

        exec_direct(&dbc, &stmt, stmt_id, query)
    })
}

/// `SQLExecDirectW`: the wide form of `SQLExecDirect`.
///
/// `StatementText` arrives as UTF-16LE and `TextLength` counts `SQLWCHAR`
/// (16-bit) units; the decoded `String` goes through the same validation and
/// prepare+execute path as the ANSI entrypoint. A null text pointer is
/// `HY009` before the length check, and a length that is zero or negative other
/// than `SQL_NTS` is `HY090`. There are no output arguments.
#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn SQLExecDirectW(
    statement_handle: SQLHSTMT,
    statement_text: *mut SQLWCHAR,
    text_length: SQLINTEGER,
) -> SQLRETURN {
    guard_with_handle(SQL_HANDLE_STMT, statement_handle, || {
        let Some(stmt_id) = handles::from_handle(statement_handle) else {
            return SQL_INVALID_HANDLE;
        };
        let Some(stmt) = handles::get_stmt(handles::StmtId::from(stmt_id)) else {
            return SQL_INVALID_HANDLE;
        };
        let Some(dbc) = handles::get_dbc(stmt.connection()) else {
            return SQL_INVALID_HANDLE;
        };
        // A disconnected connection has no live statement handles; the same
        // condition SQLDisconnect leaves behind after invalidating them.
        if !dbc.is_connected() {
            return SQL_INVALID_HANDLE;
        }
        stmt.diags().clear();
        if let Some(return_code) = need_data_gate(&stmt) {
            return return_code;
        }

        if statement_text.is_null() {
            stmt.diags().set("HY009", 0, "Invalid use of null pointer");
            return SQL_ERROR;
        }

        if text_length <= 0 && text_length != SQL_NTS as SQLINTEGER {
            stmt.diags()
                .set("HY090", 0, "Invalid string or buffer length");
            return SQL_ERROR;
        }

        // SAFETY: the caller guarantees the buffer is readable for
        // `text_length` units, or NUL-terminated for SQL_NTS.
        let units = match unsafe { read_wide_units(statement_text, text_length) } {
            Ok(units) => units,
            Err(error) => {
                stmt.diags().set(
                    "HY090",
                    0,
                    format!("Invalid string or buffer length: {error}"),
                );
                return SQL_ERROR;
            }
        };
        // Normalize the validated code units and convert strictly to UTF-8
        // (ADR 0017 §2, §7). A lone surrogate is `22018` with no request.
        let query = match normalize_wide_statement(stmt.diags(), &units) {
            Ok(query) => query,
            Err(return_code) => return return_code,
        };

        exec_direct(&dbc, &stmt, stmt_id, query)
    })
}

/// Shared prepare path behind `SQLPrepare` and `SQLPrepareW`.
///
/// The caller has already validated the handle, the connection state, the text
/// pointer, the length, and the open-cursor gate, and decoded the text to
/// `query`. This resolves the environment, resets the execution and prepared
/// state, sends the `prepare` request, and installs or maps the reply.
fn prepare(
    dbc: &handles::Connection,
    stmt: &handles::Statement,
    statement_id: usize,
    query: String,
) -> SQLRETURN {
    let Some(env) = handles::get_env(dbc.env()) else {
        stmt.diags()
            .set("08001", 0, "The environment is not available");
        return SQL_ERROR;
    };

    // A new prepare replaces the previous prepared query and any result
    // state. A request failure leaves the statement idle; a validation
    // failure leaves the previous state unchanged.
    stmt.reset_execution();
    stmt.clear_prepared();
    *stmt.lock_result() = None;
    stmt.ird().clear_records();

    let query_deadline = stmt.attributes().query_timeout();
    match env.request_with_refresh(
        dbc,
        |connection_id| {
            request::Body::Prepare(PrepareRequest {
                connection_id,
                statement_id: WireStmtId::from(statement_id).get(),
                query: query.clone(),
            })
        },
        query_deadline,
    ) {
        Ok(response::Body::Operation(operation)) if operation_succeeded(&operation) => {
            // A SUCCESS_WITH_INFO reply installs its payload exactly like
            // SUCCESS and then returns the warning code with its diagnostic.
            let return_code = handle_operation_ref(stmt.diags(), &operation);
            let result = operation.result.unwrap_or_default();
            // The IRD is the host's column-metadata source; a non-query or
            // an unknown statement returns no result and therefore no
            // columns. Server-side validation stays deferred to execute.
            // The columns are retained so a later cursor close restores
            // the prepared IRD. A malformed nullability installs nothing.
            if !stmt.ird().materialize(&result.columns) {
                stmt.diags().set(
                    "HY000",
                    0,
                    "The sidecar returned an invalid column nullability",
                );
                return SQL_ERROR;
            }
            stmt.mark_prepared(query, result.columns);
            return_code
        }
        Ok(response::Body::Operation(operation)) => handle_statement_operation(stmt, &operation),
        Ok(_) => {
            stmt.diags().set(
                "HY000",
                0,
                "The sidecar returned an unexpected response to prepare",
            );
            SQL_ERROR
        }
        Err(error) => handle_request_failure(
            stmt.diags(),
            &env,
            &error,
            "HYT00",
            "08S01",
            "Sidecar communication failed",
        ),
    }
}

/// Prepare a statement for later execution, installing the result metadata the
/// sidecar returns.
///
/// The handle and connection are validated like `SQLExecDirect`: a stale token
/// or a disconnected connection is `SQL_INVALID_HANDLE`, a null `StatementText`
/// is `SQL_ERROR`/`HY009`, and a `TextLength` that is zero or negative other
/// than `SQL_NTS` is `SQL_ERROR`/`HY090`. A positive explicit length selects
/// that prefix of the text. An open cursor on the statement is
/// `SQL_ERROR`/`24000` before any request: the application must close the
/// cursor before preparing again. Otherwise a successful prepare replaces the
/// prior query and execution state (but not the ARD bindings) with the query
/// and its IRD; it opens no cursor and caches no row count.
#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn SQLPrepare(
    statement_handle: SQLHSTMT,
    statement_text: *mut SQLCHAR,
    text_length: SQLINTEGER,
) -> SQLRETURN {
    guard_with_handle(SQL_HANDLE_STMT, statement_handle, || {
        let Some(stmt_id) = handles::from_handle(statement_handle) else {
            return SQL_INVALID_HANDLE;
        };
        let Some(stmt) = handles::get_stmt(handles::StmtId::from(stmt_id)) else {
            return SQL_INVALID_HANDLE;
        };
        let Some(dbc) = handles::get_dbc(stmt.connection()) else {
            return SQL_INVALID_HANDLE;
        };
        // A disconnected connection has no live statement handles; the same
        // condition SQLDisconnect leaves behind after invalidating them.
        if !dbc.is_connected() {
            return SQL_INVALID_HANDLE;
        }
        stmt.diags().clear();
        if let Some(return_code) = need_data_gate(&stmt) {
            return return_code;
        }

        if statement_text.is_null() {
            stmt.diags().set("HY009", 0, "Invalid use of null pointer");
            return SQL_ERROR;
        }

        if text_length <= 0 && text_length != SQL_NTS as SQLINTEGER {
            stmt.diags()
                .set("HY090", 0, "Invalid string or buffer length");
            return SQL_ERROR;
        }

        // SAFETY: the caller guarantees the buffer is readable for
        // `text_length` bytes, or NUL-terminated for SQL_NTS.
        let bytes = match unsafe { read_bytes(statement_text, text_length) } {
            Ok(bytes) => bytes,
            Err(error) => {
                stmt.diags().set(
                    "HY090",
                    0,
                    format!("Invalid string or buffer length: {error}"),
                );
                return SQL_ERROR;
            }
        };
        // The reference does not permit preparing over an open cursor, whether
        // it was fetched or not; close it first.
        if stmt.ensure_no_open_cursor() != SQL_SUCCESS {
            return SQL_ERROR;
        }

        // Decode the validated CP_ACP bytes strictly and normalize once before
        // the wire (ADR 0017 §2, §7). Invalid input is `22018` with no request.
        let query = match normalize_ansi_statement(stmt.diags(), &bytes) {
            Ok(query) => query,
            Err(return_code) => return return_code,
        };

        prepare(&dbc, &stmt, stmt_id, query)
    })
}

/// `SQLPrepareW`: the wide form of `SQLPrepare`.
///
/// `StatementText` arrives as UTF-16LE and `TextLength` counts `SQLWCHAR`
/// (16-bit) units; the decoded `String` goes through the same validation and
/// prepare path as the ANSI entrypoint. A null text pointer is `HY009` before
/// the length check, and a length that is zero or negative other than
/// `SQL_NTS` is `HY090`. An open cursor is `24000` before any request, and a
/// successful prepare installs the IRD without opening a cursor or caching a
/// row count. There are no output arguments.
#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn SQLPrepareW(
    statement_handle: SQLHSTMT,
    statement_text: *mut SQLWCHAR,
    text_length: SQLINTEGER,
) -> SQLRETURN {
    guard_with_handle(SQL_HANDLE_STMT, statement_handle, || {
        let Some(stmt_id) = handles::from_handle(statement_handle) else {
            return SQL_INVALID_HANDLE;
        };
        let Some(stmt) = handles::get_stmt(handles::StmtId::from(stmt_id)) else {
            return SQL_INVALID_HANDLE;
        };
        let Some(dbc) = handles::get_dbc(stmt.connection()) else {
            return SQL_INVALID_HANDLE;
        };
        // A disconnected connection has no live statement handles; the same
        // condition SQLDisconnect leaves behind after invalidating them.
        if !dbc.is_connected() {
            return SQL_INVALID_HANDLE;
        }
        stmt.diags().clear();
        if let Some(return_code) = need_data_gate(&stmt) {
            return return_code;
        }

        if statement_text.is_null() {
            stmt.diags().set("HY009", 0, "Invalid use of null pointer");
            return SQL_ERROR;
        }

        if text_length <= 0 && text_length != SQL_NTS as SQLINTEGER {
            stmt.diags()
                .set("HY090", 0, "Invalid string or buffer length");
            return SQL_ERROR;
        }

        // SAFETY: the caller guarantees the buffer is readable for
        // `text_length` units, or NUL-terminated for SQL_NTS.
        let units = match unsafe { read_wide_units(statement_text, text_length) } {
            Ok(units) => units,
            Err(error) => {
                stmt.diags().set(
                    "HY090",
                    0,
                    format!("Invalid string or buffer length: {error}"),
                );
                return SQL_ERROR;
            }
        };
        // The reference does not permit preparing over an open cursor, whether
        // it was fetched or not; close it first.
        if stmt.ensure_no_open_cursor() != SQL_SUCCESS {
            return SQL_ERROR;
        }

        // Normalize the validated code units and convert strictly to UTF-8
        // (ADR 0017 §2, §7). A lone surrogate is `22018` with no request.
        let query = match normalize_wide_statement(stmt.diags(), &units) {
            Ok(query) => query,
            Err(return_code) => return return_code,
        };

        prepare(&dbc, &stmt, stmt_id, query)
    })
}

/// Convert one sidecar parameter record into the descriptor's domain type.
///
/// Returns `None` when the record cannot be an ODBC parameter description: an
/// unknown SQL type, a negative or oversized decimal-digit count, an
/// unrepresentable column size, or a nullability outside `SQL_NO_NULLS`,
/// `SQL_NULLABLE`, and `SQL_NULLABLE_UNKNOWN`. Such a reply is malformed.
fn parameter_metadata(parameter: flex_odbc_proto::ParameterMetadata) -> Option<ParameterMetadata> {
    let data_type = SQLSMALLINT::try_from(parameter.data_type).ok()?;
    if !is_known_sql_type(data_type) {
        return None;
    }
    let column_size = SQLLEN::try_from(parameter.column_size).ok()?;
    let decimal_digits = SQLSMALLINT::try_from(parameter.decimal_digits).ok()?;
    if decimal_digits < 0 {
        return None;
    }
    let nullable = SQLSMALLINT::try_from(parameter.nullable).ok()?;
    if !matches!(nullable, SQL_NO_NULLS | SQL_NULLABLE | SQL_NULLABLE_UNKNOWN) {
        return None;
    }
    Some(ParameterMetadata {
        data_type,
        column_size,
        decimal_digits: SQLLEN::from(decimal_digits),
        nullable,
    })
}

/// Execute the statement prepared by `SQLPrepare`.
///
/// The handle and connection are validated like `SQLExecDirect`: a stale token
/// or a disconnected connection is `SQL_INVALID_HANDLE`. A statement that has
/// not been prepared (a `SQLExecDirect` handle or a failed prepare) is
/// `SQL_ERROR`/`HY010`, and an open cursor is `SQL_ERROR`/`24000`; both are
/// checked before any request so direct-FFI callers see the Driver Manager's
/// sequencing rules. The request re-runs the query the sidecar stored at
/// prepare; a successful reply installs the result and first page like
/// `SQLExecDirect` while keeping the prepared state, so the statement can be
/// executed again after its cursor is closed. The row count is fixed at
/// execute: `0` for an empty initial page and for a prepared non-query with no
/// page, and `-1` otherwise. A sidecar failure is mapped from the operation
/// reply, an unexpected response is `HY000`, and a transport failure is
/// `08S01` with the sidecar shut down.
#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn SQLExecute(statement_handle: SQLHSTMT) -> SQLRETURN {
    guard_with_handle(SQL_HANDLE_STMT, statement_handle, || {
        let Some(stmt_id) = handles::from_handle(statement_handle) else {
            return SQL_INVALID_HANDLE;
        };
        let Some(stmt) = handles::get_stmt(handles::StmtId::from(stmt_id)) else {
            return SQL_INVALID_HANDLE;
        };
        let Some(dbc) = handles::get_dbc(stmt.connection()) else {
            return SQL_INVALID_HANDLE;
        };
        // A disconnected connection has no live statement handles; the same
        // condition SQLDisconnect leaves behind after invalidating them.
        if !dbc.is_connected() {
            return SQL_INVALID_HANDLE;
        }
        stmt.diags().clear();
        if let Some(return_code) = need_data_gate(&stmt) {
            return return_code;
        }

        // The reference requires a successful prepare; the check comes before
        // the cursor check so a directly executed SELECT (which has an open
        // cursor but no prepared query) reports HY010, as captured.
        if !stmt.is_prepared() {
            stmt.diags().set(
                "HY010",
                0,
                "Function sequence error: the statement has not been prepared",
            );
            return SQL_ERROR;
        }

        // A SELECT's cursor must be closed before it is executed again; a
        // non-query opens no cursor, so a second execute is not this path.
        if stmt.ensure_no_open_cursor() != SQL_SUCCESS {
            return SQL_ERROR;
        }

        let Some(env) = handles::get_env(dbc.env()) else {
            stmt.diags()
                .set("08001", 0, "The environment is not available");
            return SQL_ERROR;
        };

        // Snapshot the APD before resetting execution state: a conversion
        // failure is a validation failure and leaves the previous state alone.
        let apd = stmt.effective_apd();
        let bindings = apd.bound_parameters();
        // Multi-row parameter arrays are not implemented: a set size above one
        // would make the APD pointers arrays. Reject before any request or
        // state change. The reference ignores the parameter-set size when no
        // parameter is bound, so an unused APD array size keeps the single-row
        // behavior; a size of 0 or 1 does too.
        if apd.array_size() > 1 && !bindings.is_empty() {
            stmt.diags().set(
                "HYC00",
                0,
                "Optional feature not implemented: multi-row parameter arrays",
            );
            return SQL_ERROR;
        }
        let has_output = bindings
            .iter()
            .any(|(_, binding)| parameter::is_output_capable(binding));
        // SAFETY: SQLBindParameter requires the application buffers to remain
        // valid until the statement is executed.
        let data_at_execution = unsafe { parameter::data_at_execution_numbers(&bindings) };
        if !data_at_execution.is_empty() {
            // Validate every other binding now; the data-at-execution buffers
            // are not read until their SQLPutData chunks arrive.
            // SAFETY: forwarded from the caller; only non-assembled buffers are
            // read.
            if let Err(error) = unsafe { parameter::validate_parameter_values(&bindings) } {
                stmt.diags().set(error.sql_state, 0, error.message);
                return SQL_ERROR;
            }
            // An output-capable binding needs a sidecar that returns output
            // values; reject before entering the need-data state.
            if has_output && !env.capabilities().supports_output_parameters {
                stmt.diags().set(
                    "HYC00",
                    0,
                    "Optional feature not implemented: the sidecar does not support output parameters",
                );
                return SQL_ERROR;
            }
            stmt.begin_data_at_execution(handles::DataAtExecutionState::new(
                handles::DataAtExecutionTarget::Prepared,
                bindings,
                data_at_execution,
            ));
            return SQL_NEED_DATA;
        }

        // The execute request carries no query text; reserve the envelope and
        // fixed fields in the parameter budget.
        let reserve = parameter_reserve(request::Body::Execute(ExecuteRequest {
            connection_id: dbc.connection_id().get(),
            statement_id: WireStmtId::from(stmt_id).get(),
            max_rows: stmt.page_rows(),
            max_bytes: HOST_PAGE_BYTES,
            parameters: Vec::new(),
            static_cursor: static_cursor_requested(&env, &stmt),
            row_limit: stmt.attributes().max_rows() as u64,
        }));

        // SAFETY: SQLBindParameter requires the application buffers to remain
        // valid until the statement is executed.
        let values = match unsafe {
            parameter::parameter_values_with_capabilities(
                &bindings,
                env.capabilities().supports_wide_decimal,
                reserve,
            )
        } {
            Ok(values) => values,
            Err(error) => {
                stmt.diags().set(error.sql_state, 0, error.message);
                return SQL_ERROR;
            }
        };

        run_execute(
            &dbc,
            &stmt,
            stmt_id,
            &bindings,
            values.parameters,
            values.warning,
        )
    })
}

/// Send an `execute` request and install or map its reply.
fn run_execute(
    dbc: &handles::Connection,
    stmt: &handles::Statement,
    statement_id: usize,
    bindings: &[(usize, ParameterBinding)],
    parameters: Vec<flex_odbc_proto::Parameter>,
    parameter_warning: Option<&'static str>,
) -> SQLRETURN {
    let Some(env) = handles::get_env(dbc.env()) else {
        stmt.diags()
            .set("08001", 0, "The environment is not available");
        return SQL_ERROR;
    };

    // An output-capable binding needs a sidecar that returns output values;
    // reject before any execute frame.
    let has_output = bindings
        .iter()
        .any(|(_, binding)| parameter::is_output_capable(binding));
    if has_output && !env.capabilities().supports_output_parameters {
        stmt.diags().set(
            "HYC00",
            0,
            "Optional feature not implemented: the sidecar does not support output parameters",
        );
        return SQL_ERROR;
    }

    // A new execution clears the previous execution state but keeps the
    // prepared query and its IRD, so the statement stays re-executable.
    stmt.reset_execution();
    *stmt.lock_result() = None;

    let static_cursor = static_cursor_requested(&env, stmt);
    let row_limit = stmt.attributes().max_rows();
    let query_deadline = stmt.attributes().query_timeout();
    match env.request_with_refresh(
        dbc,
        |connection_id| {
            request::Body::Execute(ExecuteRequest {
                connection_id,
                statement_id: WireStmtId::from(statement_id).get(),
                // The host drives bulk reads with a bounded page size.
                max_rows: stmt.page_rows(),
                max_bytes: HOST_PAGE_BYTES,
                parameters,
                static_cursor,
                row_limit: row_limit as u64,
            })
        },
        query_deadline,
    ) {
        Ok(response::Body::Operation(operation)) if operation_succeeded(&operation) => {
            // A SUCCESS_WITH_INFO reply installs the prepared result
            // exactly like SUCCESS and then returns the warning code.
            let return_code = handle_operation_ref(stmt.diags(), &operation);
            // The row count is fixed when the result is installed: a
            // searched DML reports its affected rows, an empty initial page
            // is a zero-row result set, a prepared non-query with no page
            // is 0 (the captured prepared path differs from SQLExecDirect's
            // -1), and every other successful execute reports "not
            // available".
            let fallback = match operation.page.as_ref() {
                Some(page) if page.rows.is_empty() && !page.has_more => 0,
                Some(_) => handles::UNKNOWN_ROW_COUNT,
                None => 0,
            };
            let Some(row_count) = reply_row_count(stmt, &operation, fallback) else {
                return SQL_ERROR;
            };
            let result = operation.result.unwrap_or_default();
            match operation.page {
                Some(page) => {
                    let cursor_type = if static_cursor {
                        CursorType::Static
                    } else {
                        CursorType::ForwardOnly
                    };
                    let installed = install_result(stmt, result, page, row_limit, cursor_type);
                    if installed != SQL_SUCCESS {
                        return installed;
                    }
                }
                // A successful statement without a page has no result set.
                None => *stmt.lock_result() = None,
            }
            // The prepared state is retained so the statement can be
            // executed again after its cursor is closed.
            stmt.mark_executed(row_count);
            // SAFETY: every binding in the snapshot was validated at
            // bind time; the C value and indicator pointers it stores
            // remain the caller's until the statement is freed or
            // rebound, and the FFI adapter holds the statement for this
            // write.
            let output_warning = match unsafe {
                parameter::write_output_parameters(bindings, &operation.output_parameters)
            } {
                Ok(warning) => warning,
                Err(error) => {
                    stmt.diags().set(error.sql_state, 0, error.message);
                    return SQL_ERROR;
                }
            };
            if let Some(state) = output_warning {
                stmt.diags()
                    .push(state, 0, conversion_warning_message(state));
                return SQL_SUCCESS_WITH_INFO;
            }
            if let Some(state) = parameter_warning {
                stmt.diags()
                    .push(state, 0, conversion_warning_message(state));
                return SQL_SUCCESS_WITH_INFO;
            }
            return_code
        }
        Ok(response::Body::Operation(operation))
            if operation_status(&operation) == OperationStatus::NoData =>
        {
            // SQL_NO_DATA posts no diagnostic. The prepared state is
            // retained; the statement is executed with no result set and a
            // searched DML's affected rows (or 0 when the reply has none).
            let Some(row_count) = reply_row_count(stmt, &operation, 0) else {
                return SQL_ERROR;
            };
            stmt.mark_executed(row_count);
            stmt.diags().record_return(SQL_NO_DATA);
            SQL_NO_DATA
        }
        Ok(response::Body::Operation(operation)) => handle_statement_operation(stmt, &operation),
        Ok(_) => {
            stmt.diags().set(
                "HY000",
                0,
                "The sidecar returned an unexpected response to execute",
            );
            SQL_ERROR
        }
        Err(error) => handle_request_failure(
            stmt.diags(),
            &env,
            &error,
            "HYT00",
            "08S01",
            "Sidecar communication failed",
        ),
    }
}

/// `SQLParamData`: report the next data-at-execution parameter's token, or run
/// the statement after the last value arrives.
///
/// The handle and connection are validated like the other statement calls. A
/// call with no active data-at-execution session is `SQL_ERROR`/`HY010`; a null
/// `ValuePtrPtr` while the session is active is `SQL_ERROR`/`HY009`. Each
/// `SQL_NEED_DATA` return writes the bound `ParameterValuePtr` token in
/// ascending parameter order. The call after the last value was supplied builds
/// the parameter snapshot from the assembled chunks and runs the direct or
/// prepared execution path, returning its code (`SQL_NO_DATA` for a zero-row
/// searched DML). The session is cleared whether that execution succeeds or
/// fails.
#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn SQLParamData(
    statement_handle: SQLHSTMT,
    value_ptr_ptr: *mut SQLPOINTER,
) -> SQLRETURN {
    guard_with_handle(SQL_HANDLE_STMT, statement_handle, || {
        let Some(stmt_id) = handles::from_handle(statement_handle) else {
            return SQL_INVALID_HANDLE;
        };
        let Some(stmt) = handles::get_stmt(handles::StmtId::from(stmt_id)) else {
            return SQL_INVALID_HANDLE;
        };
        let Some(dbc) = handles::get_dbc(stmt.connection()) else {
            return SQL_INVALID_HANDLE;
        };
        if !dbc.is_connected() {
            return SQL_INVALID_HANDLE;
        }
        stmt.diags().clear();

        // A null output pointer is an invalid argument while a value token
        // must be reported; outside the session the sequence error wins.
        if stmt.has_data_at_execution() && value_ptr_ptr.is_null() {
            stmt.diags().set(
                "HY009",
                0,
                "Invalid use of null pointer: ValuePtrPtr is null",
            );
            return SQL_ERROR;
        }

        let outcome = stmt.with_data_at_execution(|slot| {
            let state = slot.as_mut()?;
            match state.advance() {
                handles::ParamDataStep::NeedData(token) => Some(Ok(token)),
                // The final call owns the state: take it so the lock is
                // released before the execution path does any I/O.
                handles::ParamDataStep::Execute => slot.take().map(Err),
            }
        });

        match outcome {
            None => {
                stmt.diags()
                    .set("HY010", 0, "Function sequence error: no SQL_NEED_DATA");
                SQL_ERROR
            }
            Some(Ok(token)) => {
                // SAFETY: the output pointer was checked non-null above.
                unsafe { *value_ptr_ptr = token as SQLPOINTER };
                SQL_NEED_DATA
            }
            Some(Err(state)) => finish_data_at_execution(&dbc, &stmt, stmt_id, &state),
        }
    })
}

/// Assemble the data-at-execution values into the parameter snapshot and run
/// the statement the session retained.
fn finish_data_at_execution(
    dbc: &handles::Connection,
    stmt: &handles::Statement,
    statement_id: usize,
    state: &handles::DataAtExecutionState,
) -> SQLRETURN {
    let assembled = state.assembled_values();
    let env = handles::get_env(dbc.env());
    let wide_decimal = env
        .as_ref()
        .is_some_and(|env| env.capabilities().supports_wide_decimal);
    let static_cursor = env
        .as_ref()
        .is_some_and(|env| static_cursor_requested(env, stmt));
    let reserve = match &state.target {
        handles::DataAtExecutionTarget::Direct(query) => {
            parameter_reserve(request::Body::ExecDirect(ExecDirectRequest {
                connection_id: dbc.connection_id().get(),
                statement_id: WireStmtId::from(statement_id).get(),
                max_rows: stmt.page_rows(),
                max_bytes: HOST_PAGE_BYTES,
                query: query.clone(),
                parameters: Vec::new(),
                static_cursor,
                row_limit: stmt.attributes().max_rows() as u64,
            }))
        }
        handles::DataAtExecutionTarget::Prepared => {
            parameter_reserve(request::Body::Execute(ExecuteRequest {
                connection_id: dbc.connection_id().get(),
                statement_id: WireStmtId::from(statement_id).get(),
                max_rows: stmt.page_rows(),
                max_bytes: HOST_PAGE_BYTES,
                parameters: Vec::new(),
                static_cursor,
                row_limit: stmt.attributes().max_rows() as u64,
            }))
        }
    };
    // SAFETY: the state machine validated each chunk and the binding contract
    // keeps the remaining application buffers valid until execution completes.
    let values = match unsafe {
        parameter::parameter_values_with_data_at_execution(
            &state.bindings,
            Some(&assembled),
            wide_decimal,
            reserve,
        )
    } {
        Ok(values) => values,
        Err(error) => {
            stmt.diags().set(error.sql_state, 0, error.message);
            return SQL_ERROR;
        }
    };
    let bindings = &state.bindings;
    match &state.target {
        handles::DataAtExecutionTarget::Direct(query) => run_exec_direct(
            dbc,
            stmt,
            statement_id,
            query.clone(),
            bindings,
            values.parameters,
            values.warning,
        ),
        handles::DataAtExecutionTarget::Prepared => run_execute(
            dbc,
            stmt,
            statement_id,
            bindings,
            values.parameters,
            values.warning,
        ),
    }
}

/// The fewest wire bytes a chunk can produce. UTF-16LE C data shrinks to
/// UTF-8 (at most two raw bytes per wire byte); ANSI C data never shrinks
/// below its byte length; a fixed-width C value's encoded size is not
/// bounded by its raw size, so it contributes nothing to the conservative
/// total (the final encoded-length check still covers it).
fn wire_lower_bound(value_type: SQLSMALLINT, raw_len: usize) -> usize {
    match value_type {
        SQL_C_WCHAR => raw_len / 2,
        _ if CType::try_from(value_type).is_ok_and(CType::is_character) => raw_len,
        _ => 0,
    }
}

/// Read one `SQLPutData` chunk and append it to the current parameter.
///
/// A `SQL_NULL_DATA` chunk supplies a NULL value; a `SQL_DEFAULT_PARAM` chunk
/// is `07S01`; any other negative length except `SQL_NTS` is `HY090`; a null
/// `DataPtr` with a non-zero length is `HY009`. Data sent after a NULL chunk
/// (or a NULL chunk after data) is `HY020`. A second chunk is `HY019` unless
/// the binding sends character C data to a character or binary SQL target.
fn put_data_chunk(
    state: &mut handles::DataAtExecutionState,
    data_ptr: SQLPOINTER,
    length: SQLLEN,
) -> Result<(), crate::odbc::convert::ConvertError> {
    use crate::odbc::convert::ConvertError;

    let binding = state
        .current_binding()
        .ok_or_else(|| ConvertError::function_sequence("SQLPutData without a pending parameter"))?;

    if length == SQL_NULL_DATA {
        if state.is_supplied() {
            return Err(ConvertError::concatenate_null(
                "SQLPutData supplies NULL after a value chunk",
            ));
        }
        state.set_null();
        return Ok(());
    }
    if length == SQL_DEFAULT_PARAM {
        if state.is_supplied() {
            return Err(ConvertError::concatenate_null(
                "SQLPutData supplies a default after a value chunk",
            ));
        }
        return Err(ConvertError::invalid_default(
            "a default parameter has no procedure default value",
        ));
    }
    // The reference's HY009 conditions on a null `DataPtr` whatever the
    // length's sign: it applies whenever the length is not 0,
    // `SQL_DEFAULT_PARAM`, or `SQL_NULL_DATA` (the last two handled above).
    // The negative-length HY090 rule is stated only for a non-null pointer.
    if data_ptr.is_null() && length != 0 {
        return Err(ConvertError::null_pointer(
            "Invalid use of null pointer: DataPtr is null with a non-zero length",
        ));
    }
    if length < 0 && length != SQLLEN::from(SQL_NTS) {
        return Err(ConvertError::invalid_length(format!(
            "invalid SQLPutData length {length}"
        )));
    }
    if state.is_null() {
        return Err(ConvertError::concatenate_null(
            "SQLPutData sends data after a NULL chunk",
        ));
    }

    let character = CType::try_from(binding.value_type).is_ok_and(CType::is_character);
    let chunkable_target = parameter::is_character_sql_type(binding.parameter_type)
        || parameter::is_binary_sql_type(binding.parameter_type);
    // Only character C data to a character or binary target may be sent in
    // pieces; every other repeat is HY019.
    if state.is_supplied() && !(character && chunkable_target) {
        return Err(ConvertError::non_character_pieces(
            "SQLPutData was called more than once for a fixed-width value",
        ));
    }

    // SAFETY: the application guarantees DataPtr holds the length it supplied,
    // or a NUL-terminated buffer for SQL_NTS; a fixed C type reads its size.
    let bytes = unsafe {
        if data_ptr.is_null() {
            Vec::new()
        } else if character {
            let unit = if binding.value_type == SQL_C_WCHAR {
                2
            } else {
                1
            };
            if length == SQLLEN::from(SQL_NTS) {
                read_nul_terminated(data_ptr.cast::<u8>(), unit)?
            } else {
                read_chunk_exact(data_ptr.cast::<u8>(), length as usize)?
            }
        } else {
            let size = CType::try_from(binding.value_type)
                .ok()
                .and_then(CType::size)
                .ok_or_else(|| {
                    ConvertError::unsupported(format!(
                        "SQLPutData C type {} is not implemented",
                        binding.value_type
                    ))
                })?;
            read_chunk_exact(data_ptr.cast::<u8>(), size)?
        }
    };
    if state.chunks_len().saturating_add(bytes.len()) > parameter::MAX_PARAMETER_BYTES {
        return Err(ConvertError::invalid_length(
            "parameter text is longer than 1 MiB",
        ));
    }
    // The wire-size lower bounds held across all parameters are a conservative
    // bound on the encoded request, so rejecting here cannot refuse a request
    // the final build would accept.
    let wire = wire_lower_bound(binding.value_type, bytes.len());
    if state
        .assembled_wire_len()
        .saturating_add(state.chunks_wire_len())
        .saturating_add(wire)
        > crate::ipc::grpc::MAX_MESSAGE_SIZE
    {
        return Err(ConvertError::invalid_length(
            "the bound parameters exceed the 64 MiB request limit",
        ));
    }
    state.add_chunk_wire(wire);
    if bytes.is_empty() {
        state.mark_supplied();
    } else {
        state.append_chunk(&bytes);
    }
    Ok(())
}

/// Read an explicit chunk length, bounded by the parameter size limit.
///
/// # Safety
///
/// `pointer` must be readable for `length` bytes.
unsafe fn read_chunk_exact(
    pointer: *const u8,
    length: usize,
) -> Result<Vec<u8>, crate::odbc::convert::ConvertError> {
    if length > parameter::MAX_PARAMETER_BYTES {
        return Err(crate::odbc::convert::ConvertError::invalid_length(
            "parameter text is longer than 1 MiB",
        ));
    }
    // SAFETY: forwarded from the caller.
    Ok(unsafe { std::slice::from_raw_parts(pointer, length) }.to_vec())
}

/// Read a `SQL_NTS` chunk through its NUL terminator, in whole `unit`s.
///
/// # Safety
///
/// `pointer` must be a NUL-terminated buffer of `unit`-byte characters, no
/// longer than the parameter size limit.
unsafe fn read_nul_terminated(
    pointer: *const u8,
    unit: usize,
) -> Result<Vec<u8>, crate::odbc::convert::ConvertError> {
    let mut length = 0usize;
    while length < parameter::MAX_PARAMETER_BYTES {
        // SAFETY: a NUL-terminated buffer is readable through its terminator.
        let terminated = (0..unit).all(|offset| unsafe { *pointer.add(length + offset) } == 0);
        if terminated {
            // SAFETY: `length` readable bytes precede the terminator.
            return Ok(unsafe { std::slice::from_raw_parts(pointer, length) }.to_vec());
        }
        length += unit;
    }
    Err(crate::odbc::convert::ConvertError::invalid_length(
        "parameter text is longer than 1 MiB",
    ))
}

/// `SQLPutData`: supply one chunk for the current data-at-execution parameter.
///
/// The handle and connection are validated like the other statement calls. A
/// call with no active data-at-execution session, or before the parameter's
/// token was reported by `SQLParamData`, is `SQL_ERROR`/`HY010`. The chunk rules
/// are in [`put_data_chunk`]; an accepted chunk returns `SQL_SUCCESS`.
#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn SQLPutData(
    statement_handle: SQLHSTMT,
    data_ptr: SQLPOINTER,
    str_len_or_ind: SQLLEN,
) -> SQLRETURN {
    guard_with_handle(SQL_HANDLE_STMT, statement_handle, || {
        let Some(stmt_id) = handles::from_handle(statement_handle) else {
            return SQL_INVALID_HANDLE;
        };
        let Some(stmt) = handles::get_stmt(handles::StmtId::from(stmt_id)) else {
            return SQL_INVALID_HANDLE;
        };
        let Some(dbc) = handles::get_dbc(stmt.connection()) else {
            return SQL_INVALID_HANDLE;
        };
        if !dbc.is_connected() {
            return SQL_INVALID_HANDLE;
        }
        stmt.diags().clear();

        let outcome = stmt.with_data_at_execution(|slot| {
            let Some(state) = slot.as_mut() else {
                return Err(crate::odbc::convert::ConvertError::function_sequence(
                    "Function sequence error: no SQL_NEED_DATA",
                ));
            };
            if !state.is_reported() {
                return Err(crate::odbc::convert::ConvertError::function_sequence(
                    "Function sequence error: SQLParamData has not reported a parameter",
                ));
            }
            put_data_chunk(state, data_ptr, str_len_or_ind)
        });
        match outcome {
            Ok(()) => SQL_SUCCESS,
            Err(error) => {
                stmt.diags().set(error.sql_state, 0, error.message);
                SQL_ERROR
            }
        }
    })
}

/// Shared path behind `SQLMoreResults`: advance the statement to the sidecar's
/// next result set or row count.
///
/// The caller has validated the handle and the connection state and cleared the
/// diagnostics. A statement with no successful execute (never executed,
/// prepared but not executed, or whose cursor was closed) is host-local
/// `SQL_NO_DATA` with no request: the reference has no SQLSTATE for those
/// states and the capture is the oracle. Otherwise the request carries
/// `max_rows = page_rows()` and a `HOST_PAGE_BYTES` budget under the query
/// deadline. A result-set reply replaces
/// the current result and IRD exactly like an execute, discarding the previous
/// result and its read state; a row-count-only reply clears both and caches its
/// count; `NO_DATA` clears both and returns `SQL_NO_DATA`. A sidecar rejection
/// is mapped through the operation reply, an unexpected response is `HY000`,
/// and a transport failure is `08S01` with the sidecar shut down.
fn more_results(
    dbc: &handles::Connection,
    stmt: &handles::Statement,
    statement_id: usize,
) -> SQLRETURN {
    if !stmt.is_executed() {
        stmt.diags().record_return(SQL_NO_DATA);
        return SQL_NO_DATA;
    }
    let Some(env) = handles::get_env(dbc.env()) else {
        stmt.diags()
            .set("08001", 0, "The environment is not available");
        return SQL_ERROR;
    };

    let row_limit = stmt.attributes().max_rows();
    let query_deadline = stmt.attributes().query_timeout();
    match env.request_with_refresh(
        dbc,
        |connection_id| {
            request::Body::MoreResults(MoreResultsRequest {
                connection_id,
                statement_id: WireStmtId::from(statement_id).get(),
                max_rows: stmt.page_rows(),
                max_bytes: HOST_PAGE_BYTES,
            })
        },
        query_deadline,
    ) {
        Ok(response::Body::Operation(mut operation)) if operation_succeeded(&operation) => {
            // A SUCCESS_WITH_INFO reply installs its payload exactly like
            // SUCCESS and then returns the warning code with its diagnostic.
            let return_code = handle_operation_ref(stmt.diags(), &operation);
            // Advancing to another result discards the current one and its
            // fetch/get-data read state before the next one is installed.
            *stmt.lock_result() = None;
            if let Some(page) = operation.page.take() {
                // A result-set reply follows the execute row-count rule: an
                // empty initial page is a zero-row result set and a non-empty
                // page reports "not available".
                let fallback = if page.rows.is_empty() && !page.has_more {
                    0
                } else {
                    handles::UNKNOWN_ROW_COUNT
                };
                let Some(row_count) = reply_row_count(stmt, &operation, fallback) else {
                    return SQL_ERROR;
                };
                let result = operation.result.take().unwrap_or_default();
                // A batch result is served by the sidecar's forward-only
                // cursor; more_results carries no static snapshot position.
                let installed =
                    install_result(stmt, result, page, row_limit, CursorType::ForwardOnly);
                if installed != SQL_SUCCESS {
                    return installed;
                }
                stmt.mark_executed(row_count);
            } else if operation.affected_rows.is_some()
                || operation.affected_rows_unavailable == Some(true)
            {
                // A row-count-only result carries no result set or page. A
                // zero-row searched DML is still SQL_SUCCESS here; SQLRowCount
                // reports SQL_NO_DATA for it.
                stmt.ird().clear_records();
                let Some(row_count) = reply_row_count(stmt, &operation, 0) else {
                    return SQL_ERROR;
                };
                stmt.mark_more_results_count(row_count);
            } else {
                stmt.ird().clear_records();
                stmt.diags().set(
                    "HY000",
                    0,
                    "The sidecar returned an empty result to more_results",
                );
                return SQL_ERROR;
            }
            return_code
        }
        Ok(response::Body::Operation(operation))
            if operation_status(&operation) == OperationStatus::NoData =>
        {
            // The batch is exhausted. The statement stays in the executed
            // state; a repeated call asks again and stays SQL_NO_DATA.
            *stmt.lock_result() = None;
            stmt.ird().clear_records();
            stmt.diags().record_return(SQL_NO_DATA);
            SQL_NO_DATA
        }
        Ok(response::Body::Operation(operation)) => handle_statement_operation(stmt, &operation),
        Ok(_) => {
            stmt.diags().set(
                "HY000",
                0,
                "The sidecar returned an unexpected response to more_results",
            );
            SQL_ERROR
        }
        Err(error) => handle_request_failure(
            stmt.diags(),
            &env,
            &error,
            "HYT00",
            "08S01",
            "Sidecar communication failed",
        ),
    }
}

/// `SQLMoreResults`: advance to the next result set or row count of a batch.
#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn SQLMoreResults(statement_handle: SQLHSTMT) -> SQLRETURN {
    guard_with_handle(SQL_HANDLE_STMT, statement_handle, || {
        let Some(stmt_id) = handles::from_handle(statement_handle) else {
            return SQL_INVALID_HANDLE;
        };
        let Some(stmt) = handles::get_stmt(handles::StmtId::from(stmt_id)) else {
            return SQL_INVALID_HANDLE;
        };
        let Some(dbc) = handles::get_dbc(stmt.connection()) else {
            return SQL_INVALID_HANDLE;
        };
        // A disconnected connection has no live statement handles; the same
        // condition SQLDisconnect leaves behind after invalidating them.
        if !dbc.is_connected() {
            return SQL_INVALID_HANDLE;
        }
        stmt.diags().clear();
        more_results(&dbc, &stmt, stmt_id)
    })
}

/// Bind a parameter to an application data buffer.
///
/// This is host-local: the binding is APD state that a prepared execution reads
/// when it sends the parameter values, and no request is sent to the sidecar.
/// A null `ParameterValuePtr` binds a NULL or data-at-execution parameter when
/// the indicator says so; it does not unbind (`SQL_RESET_PARAMS` clears the
/// bindings). The reference's argument rules apply without a sidecar round
/// trip: `ParameterNumber` below 1 is `SQL_ERROR`/`07009`; an invalid
/// `InputOutputType` is `SQL_ERROR`/`HY105`; an unknown `ValueType` is
/// `SQL_ERROR`/`HY003` (the ODBC 2.x numeric identifiers 4, 5, and -6 are in
/// the parameter's known C set and bind like the 3.x signed types); an invalid
/// `ParameterType` is `SQL_ERROR`/`HY004`; a
/// null `StrLen_or_IndPtr` with a non-null value is accepted for input,
/// input/output, and output (the reference assumes a non-NULL input value;
/// character data is read NUL-terminated and a fixed C type at its C size);
/// a null value with an ordinary indicator is `SQL_ERROR`/`HY009`; a negative
/// `BufferLength` is `SQL_ERROR`/`HY090`. A
/// `ColumnSize` that does not fit the descriptor's `SQLLEN` is
/// `SQL_ERROR`/`HY104` only for a type the reference maps it to, and a
/// negative `DecimalDigits` is `SQL_ERROR`/`HY104` only for a type the
/// reference maps it to; both arguments are ignored for every other type.
/// `SQL_PARAM_INPUT_OUTPUT` validates like input; `SQL_PARAM_OUTPUT` validates
/// like input except that both `ParameterValuePtr` and `StrLen_or_IndPtr` may
/// be null (the value is discarded). A `ParameterNumber` above
/// `SQLSMALLINT::MAX` is `SQL_ERROR`/`07009` before any kind or type check, so
/// neither the APD nor the IPD record list grows. The streamed kinds are
/// `SQL_ERROR`/`HYC00`. The binding is stored on the APD; a failed bind leaves
/// the earlier binding unchanged.
#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "system" fn SQLBindParameter(
    statement_handle: SQLHSTMT,
    parameter_number: SQLUSMALLINT,
    input_output_type: SQLSMALLINT,
    value_type: SQLSMALLINT,
    parameter_type: SQLSMALLINT,
    column_size: SQLULEN,
    decimal_digits: SQLSMALLINT,
    parameter_value_ptr: SQLPOINTER,
    buffer_length: SQLLEN,
    str_len_or_ind_ptr: *mut SQLLEN,
) -> SQLRETURN {
    guard_with_handle(SQL_HANDLE_STMT, statement_handle, || {
        let Some(stmt_id) = handles::from_handle(statement_handle) else {
            return SQL_INVALID_HANDLE;
        };
        let Some(stmt) = handles::get_stmt(handles::StmtId::from(stmt_id)) else {
            return SQL_INVALID_HANDLE;
        };
        let Some(dbc) = handles::get_dbc(stmt.connection()) else {
            return SQL_INVALID_HANDLE;
        };
        // A disconnected connection has no live statement handles; the same
        // condition SQLDisconnect leaves behind after invalidating them.
        if !dbc.is_connected() {
            return SQL_INVALID_HANDLE;
        }
        stmt.diags().clear();
        if let Some(return_code) = need_data_gate(&stmt) {
            return return_code;
        }

        // Parameter numbers are 1-based; less than 1 is an invalid descriptor
        // index. The APD and IPD `SQL_DESC_COUNT` headers are a `SQLSMALLINT`,
        // so a number above `SQLSMALLINT::MAX` is an invalid descriptor index
        // too. The gate runs before the kind and type checks and before either
        // record list grows.
        if parameter_number < 1 || parameter_number > SQLSMALLINT::MAX as SQLUSMALLINT {
            stmt.diags().set("07009", 0, "Invalid descriptor index");
            return SQL_ERROR;
        }

        // Validate the kind first. Input, input/output, and output parameters
        // bind host-locally; the streamed kinds remain unimplemented, and any
        // other value is invalid. A null value buffer is then a NULL or
        // data-at-execution parameter, not an unbind.
        match input_output_type {
            SQL_PARAM_INPUT | SQL_PARAM_INPUT_OUTPUT | SQL_PARAM_OUTPUT => {}
            // The reference defines the streamed kinds; this driver does not
            // implement streaming, so they are unsupported rather than invalid.
            SQL_PARAM_INPUT_OUTPUT_STREAM | SQL_PARAM_OUTPUT_STREAM => {
                stmt.diags().set(
                    "HYC00",
                    0,
                    "Optional feature not implemented: streamed parameters",
                );
                return SQL_ERROR;
            }
            _ => {
                stmt.diags().set("HY105", 0, "Invalid parameter type");
                return SQL_ERROR;
            }
        }

        // `SQL_APD_TYPE` selects the C type recorded on the APD record rather
        // than the call's argument. An unset or zero concise type is HY003.
        let value_type = if value_type == SQL_APD_TYPE {
            let apd = stmt.effective_apd();
            let resolved = if usize::from(parameter_number) > apd.record_count() {
                None
            } else {
                apd.record(parameter_number).and_then(|record| {
                    record.descriptor_numeric(Some(DescriptorKind::Apd), SQL_DESC_CONCISE_TYPE)
                })
            };
            match resolved.and_then(|value| SQLSMALLINT::try_from(value).ok()) {
                Some(0) | None => {
                    stmt.diags().set(
                        "HY003",
                        0,
                        "Invalid application buffer type: the APD record has no concise type",
                    );
                    return SQL_ERROR;
                }
                Some(resolved) => resolved,
            }
        } else {
            value_type
        };

        if CType::try_from(value_type).is_err() {
            stmt.diags().set(
                "HY003",
                0,
                format!("Invalid application buffer type: C type {value_type}"),
            );
            return SQL_ERROR;
        }
        if !is_known_sql_type(parameter_type) {
            stmt.diags().set(
                "HY004",
                0,
                format!("Invalid SQL data type: SQL type {parameter_type}"),
            );
            return SQL_ERROR;
        }
        // A null StrLen_or_IndPtr with a non-null value is accepted for every
        // kind: the reference assumes the input value is non-NULL and that
        // character and binary data is NUL-terminated, and an output parameter
        // ignores the indicator at input. With a null value it is accepted only
        // for SQL_PARAM_OUTPUT, which discards the output value; the
        // reference's HY009 covers the both-null input and input/output forms.
        let discards_output = input_output_type == SQL_PARAM_OUTPUT
            && parameter_value_ptr.is_null()
            && str_len_or_ind_ptr.is_null();
        if str_len_or_ind_ptr.is_null() && parameter_value_ptr.is_null() && !discards_output {
            stmt.diags().set(
                "HY009",
                0,
                "Invalid argument value: ParameterValuePtr and StrLen_or_IndPtr are null",
            );
            return SQL_ERROR;
        }
        if buffer_length < 0 {
            stmt.diags()
                .set("HY090", 0, "Invalid string or buffer length");
            return SQL_ERROR;
        }

        // ColumnSize maps to SQL_DESC_LENGTH for the character, binary, and
        // concise datetime/interval types and to SQL_DESC_PRECISION for the
        // exact and approximate numeric types. Only a mapped type validates
        // it: this driver's descriptor stores it as `SQLLEN`, so a value that
        // does not fit is `HY104`. For every other type the argument is
        // ignored, so an unrepresentable value records a placeholder (0, which
        // the unused field never reads).
        let column_size = match SQLLEN::try_from(column_size) {
            Ok(value) => value,
            Err(_) if column_size_is_mapped(parameter_type) => {
                stmt.diags().set(
                    "HY104",
                    0,
                    "Invalid precision or scale value: ColumnSize is out of range",
                );
                return SQL_ERROR;
            }
            Err(_) => 0,
        };
        // DecimalDigits maps to the time/interval seconds precision or the
        // SQL_NUMERIC/SQL_DECIMAL scale; a negative value is `HY104` only for
        // those types and is ignored for every other type.
        if decimal_digits < 0 && decimal_digits_is_mapped(parameter_type) {
            stmt.diags().set(
                "HY104",
                0,
                "Invalid precision or scale value: DecimalDigits is negative",
            );
            return SQL_ERROR;
        }

        // The reference permits a null value pointer only when the indicator is
        // SQL_NULL_DATA (a NULL parameter) or a data-at-execution marker; the
        // value is not an unbind. Clearing every parameter is SQL_RESET_PARAMS.
        // An SQL_PARAM_OUTPUT binding whose indicator is also null discards its
        // value, so there is no indicator to read.
        if parameter_value_ptr.is_null() && !str_len_or_ind_ptr.is_null() {
            // SAFETY: the caller supplies a readable SQLLEN indicator; the
            // pointer was checked non-null above.
            let indicator = unsafe { *str_len_or_ind_ptr };
            if indicator != SQL_NULL_DATA
                && indicator != SQL_DATA_AT_EXEC
                && indicator != SQL_DEFAULT_PARAM
                && indicator > SQL_LEN_DATA_AT_EXEC_OFFSET
            {
                stmt.diags().set(
                    "HY009",
                    0,
                    "Invalid argument value: ParameterValuePtr is null but the indicator is not SQL_NULL_DATA, SQL_DEFAULT_PARAM, or a data-at-execution marker",
                );
                return SQL_ERROR;
            }
        }

        let binding = ParameterBinding {
            value_type,
            parameter_type,
            parameter_kind: input_output_type,
            value: parameter_value_ptr as usize,
            buffer_length,
            indicator: str_len_or_ind_ptr as usize,
            column_size,
            decimal_digits: SQLLEN::from(decimal_digits),
            source_precision: NUMERIC_SOURCE_PRECISION_DEFAULT,
            source_scale: 0,
        };
        let apd = stmt.effective_apd();
        if let Err(error) = apd.bind_parameter(parameter_number, binding) {
            set_descriptor_set_error(stmt.diags(), error);
            return SQL_ERROR;
        }
        // The IPD mirrors the parameter's SQL description. Its record carries
        // the parameter type and kind; the count follows the same number.
        if let Err(error) = stmt.ipd().bind_parameter(parameter_number, binding) {
            set_descriptor_set_error(stmt.diags(), error);
            return SQL_ERROR;
        }
        SQL_SUCCESS
    })
}

/// Whether `SQLBindParameter`'s `ColumnSize` maps to an IPD field for this SQL
/// type: `SQL_DESC_LENGTH` for the character, binary, and datetime/interval
/// families, and `SQL_DESC_PRECISION` for the exact and approximate numeric
/// types. Every other type ignores the argument.
fn column_size_is_mapped(parameter_type: SQLSMALLINT) -> bool {
    matches!(
        parameter_type,
        SQL_CHAR
            | SQL_VARCHAR
            | SQL_LONGVARCHAR
            | SQL_WCHAR
            | SQL_WVARCHAR
            | SQL_WLONGVARCHAR
            | SQL_BINARY
            | SQL_VARBINARY
            | SQL_LONGVARBINARY
            | SQL_NUMERIC
            | SQL_DECIMAL
            | SQL_FLOAT
            | SQL_REAL
            | SQL_DOUBLE
            | SQL_DATE
            | SQL_TIME
            | SQL_TIMESTAMP
            | SQL_TYPE_DATE
            | SQL_TYPE_TIME
            | SQL_TYPE_TIMESTAMP
            | SQL_INTERVAL_YEAR
            | SQL_INTERVAL_MONTH
            | SQL_INTERVAL_DAY
            | SQL_INTERVAL_HOUR
            | SQL_INTERVAL_MINUTE
            | SQL_INTERVAL_SECOND
            | SQL_INTERVAL_YEAR_TO_MONTH
            | SQL_INTERVAL_DAY_TO_HOUR
            | SQL_INTERVAL_DAY_TO_MINUTE
            | SQL_INTERVAL_DAY_TO_SECOND
            | SQL_INTERVAL_HOUR_TO_MINUTE
            | SQL_INTERVAL_HOUR_TO_SECOND
            | SQL_INTERVAL_MINUTE_TO_SECOND
    )
}

/// Whether `SQLBindParameter`'s `DecimalDigits` maps to an IPD field for this
/// SQL type: the seconds precision of the time and seconds-bearing interval
/// types, or the scale of `SQL_NUMERIC`/`SQL_DECIMAL`. Every other type ignores
/// the argument.
fn decimal_digits_is_mapped(parameter_type: SQLSMALLINT) -> bool {
    matches!(
        parameter_type,
        SQL_NUMERIC
            | SQL_DECIMAL
            | SQL_TYPE_TIME
            | SQL_TYPE_TIMESTAMP
            | SQL_INTERVAL_SECOND
            | SQL_INTERVAL_DAY_TO_SECOND
            | SQL_INTERVAL_HOUR_TO_SECOND
            | SQL_INTERVAL_MINUTE_TO_SECOND
    )
}

/// Report the number of parameter markers in the statement's prepared SQL.
///
/// The host counts the `?` markers in the text it prepared, skipping literals,
/// quoted and bracketed identifiers, and comments; bindings do not change the
/// count. A statement that has not completed a successful prepare is
/// `SQL_ERROR`/`HY010`. A stale handle or disconnected connection is
/// `SQL_INVALID_HANDLE`, and a null `ParameterCountPtr` is guarded.
#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn SQLNumParams(
    statement_handle: SQLHSTMT,
    parameter_count_ptr: *mut SQLSMALLINT,
) -> SQLRETURN {
    guard_with_handle(SQL_HANDLE_STMT, statement_handle, || {
        let Some(stmt_id) = handles::from_handle(statement_handle) else {
            return SQL_INVALID_HANDLE;
        };
        let Some(stmt) = handles::get_stmt(handles::StmtId::from(stmt_id)) else {
            return SQL_INVALID_HANDLE;
        };
        let Some(dbc) = handles::get_dbc(stmt.connection()) else {
            return SQL_INVALID_HANDLE;
        };
        if !dbc.is_connected() {
            return SQL_INVALID_HANDLE;
        }
        stmt.diags().clear();

        if !stmt.is_prepared() {
            stmt.diags().set(
                "HY010",
                0,
                "Function sequence error: the statement has not been prepared",
            );
            return SQL_ERROR;
        }

        if !parameter_count_ptr.is_null() {
            // SAFETY: the caller supplies a writable SQLSMALLINT output buffer.
            unsafe {
                *parameter_count_ptr =
                    parameters::prepared_parameter_count(stmt.prepared_query().as_deref());
            }
        }
        SQL_SUCCESS
    })
}

/// Report one parameter's SQL type, size, decimal digits, and nullability.
///
/// The values come from a `describe_param` request: the sidecar parses the
/// statement's parameter markers and answers with one parameter's metadata.
/// The mock sidecar implements that parsing; the samples answer `HYC00` until
/// they do. A statement that has neither completed a successful prepare nor
/// retained a successful direct execute (before any prepare/execute, after its
/// direct cursor is closed, or after a failed direct execute) is
/// `SQL_ERROR`/`HY010`; a parameter number below 1 is `07009` and a number the
/// sidecar does not report is mapped from its reply. A stale handle or
/// disconnected connection is `SQL_INVALID_HANDLE`, and null output pointers
/// are guarded.
#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn SQLDescribeParam(
    statement_handle: SQLHSTMT,
    parameter_number: SQLUSMALLINT,
    data_type_ptr: *mut SQLSMALLINT,
    parameter_size_ptr: *mut SQLULEN,
    decimal_digits_ptr: *mut SQLSMALLINT,
    nullable_ptr: *mut SQLSMALLINT,
) -> SQLRETURN {
    guard_with_handle(SQL_HANDLE_STMT, statement_handle, || {
        let Some(stmt_id) = handles::from_handle(statement_handle) else {
            return SQL_INVALID_HANDLE;
        };
        let Some(stmt) = handles::get_stmt(handles::StmtId::from(stmt_id)) else {
            return SQL_INVALID_HANDLE;
        };
        let Some(dbc) = handles::get_dbc(stmt.connection()) else {
            return SQL_INVALID_HANDLE;
        };
        if !dbc.is_connected() {
            return SQL_INVALID_HANDLE;
        }
        stmt.diags().clear();

        if !stmt.can_describe() {
            stmt.diags().set(
                "HY010",
                0,
                "Function sequence error: the statement has not been prepared or executed",
            );
            return SQL_ERROR;
        }

        if parameter_number < 1 {
            stmt.diags().set("07009", 0, "Invalid descriptor index");
            return SQL_ERROR;
        }

        let Some(env) = handles::get_env(dbc.env()) else {
            stmt.diags()
                .set("08001", 0, "The environment is not available");
            return SQL_ERROR;
        };

        let metadata = match env.request_with_connection(
            &dbc,
            |connection_id| {
                request::Body::DescribeParam(DescribeParamRequest {
                    connection_id,
                    statement_id: WireStmtId::from(stmt_id).get(),
                    parameter_number: u32::from(parameter_number),
                })
            },
            dbc.attributes().connection_timeout(),
        ) {
            Ok(response::Body::DescribeParam(reply)) if reply.success => match reply.parameter {
                Some(parameter) => match parameter_metadata(parameter) {
                    Some(metadata) => metadata,
                    None => {
                        stmt.diags().set(
                            "HY000",
                            0,
                            "The sidecar returned malformed parameter metadata",
                        );
                        return SQL_ERROR;
                    }
                },
                None => {
                    stmt.diags()
                        .set("HY000", 0, "The sidecar returned no parameter metadata");
                    return SQL_ERROR;
                }
            },
            Ok(response::Body::DescribeParam(reply)) => {
                let state = if reply.sql_state.is_empty() {
                    "HY000"
                } else {
                    reply.sql_state.as_str()
                };
                let message = if reply.error_message.is_empty() {
                    "The sidecar rejected SQLDescribeParam"
                } else {
                    reply.error_message.as_str()
                };
                stmt.diags().set_reply(
                    &reply.diagnostics,
                    crate::odbc::diag::DiagRecord::new(state, 0, message),
                    SQL_ERROR,
                );
                return SQL_ERROR;
            }
            Ok(_) => {
                stmt.diags().set(
                    "HY000",
                    0,
                    "The sidecar returned an unexpected response to describe_param",
                );
                return SQL_ERROR;
            }
            Err(error) => {
                return handle_request_failure(
                    stmt.diags(),
                    &env,
                    &error,
                    "HYT01",
                    "08S01",
                    "Sidecar communication failed",
                );
            }
        };

        if !data_type_ptr.is_null() {
            // The ODBC 2.x environment reports the 2.x datetime concise codes.
            // SAFETY: checked non-null above.
            unsafe { *data_type_ptr = env.sql_type_for_app(metadata.data_type) };
        }
        if !parameter_size_ptr.is_null() {
            // SAFETY: checked non-null above.
            unsafe {
                *parameter_size_ptr =
                    SQLULEN::try_from(metadata.column_size).unwrap_or(SQLULEN::MAX);
            }
        }
        if !decimal_digits_ptr.is_null() {
            // SAFETY: checked non-null above.
            unsafe {
                *decimal_digits_ptr =
                    SQLSMALLINT::try_from(metadata.decimal_digits).unwrap_or(SQLSMALLINT::MAX);
            }
        }
        if !nullable_ptr.is_null() {
            // SAFETY: checked non-null above.
            unsafe { *nullable_ptr = metadata.nullable };
        }
        SQL_SUCCESS
    })
}

/// Bind a result column to an application data buffer, or unbind it.
///
/// This is host-local: the binding is ARD state that `SQLFetch` applies to the
/// next row, and no request is sent to the sidecar. A null `TargetValuePtr`
/// unbinds the column (and succeeds even when it was not bound); otherwise
/// column 0 and a column past an executed result are `SQL_ERROR`/`07009`, an
/// unknown C target is `SQL_ERROR`/`HY003`, and a negative `BufferLength` is
/// `SQL_ERROR`/`HY090`. A real bind at a column above `SQLSMALLINT::MAX` is
/// also `SQL_ERROR`/`07009` before any record growth, even before an execute
/// when the result-column check cannot run; a null-target unbind at any column
/// number is unaffected and succeeds. Known-but-deferred C targets bind
/// successfully; their conversions remain deferred to the fetch. Before an
/// execute the column count is unknown, so the binding is stored and the
/// column check deferred.
#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn SQLBindCol(
    statement_handle: SQLHSTMT,
    column_number: SQLUSMALLINT,
    target_type: SQLSMALLINT,
    target_value: SQLPOINTER,
    buffer_length: SQLLEN,
    length_or_indicator: *mut SQLLEN,
) -> SQLRETURN {
    guard_with_handle(SQL_HANDLE_STMT, statement_handle, || {
        let Some(stmt_id) = handles::from_handle(statement_handle) else {
            return SQL_INVALID_HANDLE;
        };
        let Some(stmt) = handles::get_stmt(handles::StmtId::from(stmt_id)) else {
            return SQL_INVALID_HANDLE;
        };
        let Some(dbc) = handles::get_dbc(stmt.connection()) else {
            return SQL_INVALID_HANDLE;
        };
        // A disconnected connection has no live statement handles; the same
        // condition SQLDisconnect leaves behind after invalidating them.
        if !dbc.is_connected() {
            return SQL_INVALID_HANDLE;
        }
        stmt.diags().clear();

        // The reference ignores TargetType and BufferLength when the target
        // pointer is null: the call unbinds the column. Column 0 releases the
        // bookmark binding. An unbind grows no record, so the column-number
        // cap below does not apply to it.
        let ard = stmt.effective_ard();
        if target_value.is_null() {
            if column_number == 0 {
                ard.unbind_bookmark();
            } else {
                ard.unbind_column(column_number);
            }
            return SQL_SUCCESS;
        }

        // Column 0 is the bookmark. For a real bind, the ARD `SQL_DESC_COUNT`
        // header is a `SQLSMALLINT`, so a bindable column number above
        // `SQLSMALLINT::MAX` is an invalid descriptor index. The cap is
        // independent of the result set, so it applies before an execute, and
        // it runs before any record growth so one high bind cannot size the
        // list.
        if column_number > SQLSMALLINT::MAX as SQLUSMALLINT {
            stmt.diags().set("07009", 0, "Invalid descriptor index");
            return SQL_ERROR;
        }

        // Column 0 is the bookmark column. It is valid only with bookmarks
        // enabled and takes the C target its mode names (ADR 0010 decision 12).
        if column_number == 0 {
            if CType::try_from(target_type).is_err() {
                stmt.diags().set(
                    "HY003",
                    0,
                    format!("Invalid application buffer type: C type {target_type}"),
                );
                return SQL_ERROR;
            }
            if buffer_length < 0 {
                stmt.diags()
                    .set("HY090", 0, "Invalid string or buffer length");
                return SQL_ERROR;
            }
            match stmt.attributes().bookmark_mode() {
                result_set::BookmarkMode::Off => {
                    stmt.diags().set("07009", 0, "Invalid descriptor index");
                    return SQL_ERROR;
                }
                result_set::BookmarkMode::Variable => {
                    if target_type != SQL_C_VARBOOKMARK {
                        stmt.diags().set(
                            "07006",
                            0,
                            "Restricted data type attribute violation: a variable bookmark requires SQL_C_VARBOOKMARK",
                        );
                        return SQL_ERROR;
                    }
                    if buffer_length != 8 {
                        stmt.diags().set(
                            "HY090",
                            0,
                            "Invalid string or buffer length: a variable bookmark buffer must be 8 bytes",
                        );
                        return SQL_ERROR;
                    }
                }
                result_set::BookmarkMode::Fixed => {
                    if target_type != SQL_C_BOOKMARK {
                        stmt.diags().set(
                            "07006",
                            0,
                            "Restricted data type attribute violation: a fixed bookmark requires SQL_C_BOOKMARK",
                        );
                        return SQL_ERROR;
                    }
                }
            }
            ard.bind_bookmark(ColumnBinding {
                target_type,
                target_value: target_value as usize,
                buffer_length,
                indicator: length_or_indicator as usize,
                octet_length: 0,
            });
            return SQL_SUCCESS;
        }
        if let Some(count) = stmt.num_result_cols()
            && usize::from(column_number) > usize::try_from(count).unwrap_or(0)
        {
            stmt.diags().set("07009", 0, "Invalid descriptor index");
            return SQL_ERROR;
        }

        if CType::try_from(target_type).is_err() {
            stmt.diags().set(
                "HY003",
                0,
                format!("Invalid application buffer type: C type {target_type}"),
            );
            return SQL_ERROR;
        }
        if buffer_length < 0 {
            stmt.diags()
                .set("HY090", 0, "Invalid string or buffer length");
            return SQL_ERROR;
        }

        // A failed bind leaves the earlier binding and SQL_DESC_COUNT alone;
        // only a validated bind replaces the column's entry.
        if let Err(error) = ard.bind_column(
            column_number,
            ColumnBinding {
                target_type,
                target_value: target_value as usize,
                buffer_length,
                indicator: length_or_indicator as usize,
                octet_length: length_or_indicator as usize,
            },
        ) {
            set_descriptor_set_error(stmt.diags(), error);
            return SQL_ERROR;
        }
        SQL_SUCCESS
    })
}

/// The output destinations and 2.x quirks of one fetch call.
///
/// `SQLFetch` and `SQLFetchScroll` read their outputs from the statement's IRD
/// and honor the ARD bind offset; `SQLExtendedFetch` takes its own row-count
/// and row-status buffers and ignores the bind offset (ADR 0010 decision 7).
#[derive(Clone, Copy)]
enum FetchContract {
    /// `SQLFetch` or `SQLFetchScroll`.
    Standard,
    /// `SQLExtendedFetch` with the call's own output buffers.
    Extended { row_count: usize, row_status: usize },
}

impl FetchContract {
    fn is_extended(self) -> bool {
        matches!(self, FetchContract::Extended { .. })
    }

    fn row_count_pointer(self, stmt: &handles::Statement) -> usize {
        match self {
            FetchContract::Standard => stmt.ird().rows_processed_ptr(),
            FetchContract::Extended { row_count, .. } => row_count,
        }
    }

    fn row_status_pointer(self, stmt: &handles::Statement) -> usize {
        match self {
            FetchContract::Standard => stmt.ird().array_status_ptr(),
            FetchContract::Extended { row_status, .. } => row_status,
        }
    }
}

/// The row-wise placement applied to each bound column of one fetch.
#[derive(Clone, Copy)]
struct BindLayout {
    bind_type: SQLLEN,
    bind_offset: isize,
    /// The column-0 bookmark binding, when the application bound one.
    bookmark: Option<ColumnBinding>,
}

/// Write one row's bound columns and collect its diagnostics.
///
/// `SQLExtendedFetch` groups each row's warning or error records under a
/// leading `01S01` (Error in row); the 3.x entrypoints post the row's records
/// directly (ADR 0010 decision 7).
///
/// # Safety
///
/// Each binding's target buffer must be writable for the C type's size
/// (fixed targets) or `BufferLength` bytes (character targets), and a
/// non-zero indicator address must be writable for an `SQLLEN`.
unsafe fn write_row(
    stmt: &handles::Statement,
    result_set: &ResultSet,
    row: &Row,
    bindings: &[(usize, ColumnBinding)],
    layout: BindLayout,
    row_index: usize,
    extended: bool,
) -> BoundRow {
    if !extended {
        // SAFETY: forwarded from the caller.
        return unsafe {
            result_set.write_bound_row(
                stmt.diags(),
                row,
                bindings,
                layout.bookmark,
                layout.bind_type,
                layout.bind_offset,
                row_index,
            )
        };
    }
    let row_diags = crate::odbc::diag::DiagSink::new();
    // SAFETY: forwarded from the caller.
    let outcome = unsafe {
        result_set.write_bound_row(
            &row_diags,
            row,
            bindings,
            layout.bookmark,
            layout.bind_type,
            layout.bind_offset,
            row_index,
        )
    };
    let records = row_diags.records();
    // A whole-function error is not a row group; only a row whose conversion
    // warned or failed gets the leading `01S01`.
    if matches!(outcome, BoundRow::Row(_)) && !records.is_empty() {
        stmt.diags().push("01S01", 0, "Error in row");
    }
    for record in records {
        let sql_state = record.state_str().to_owned();
        stmt.diags()
            .push(&sql_state, record.native_error, record.message);
    }
    outcome
}

/// Read the `SQL_ATTR_ROW_STATUS_PTR` element for a 1-based rowset row.
///
/// A null status pointer is not an error and yields `None`.
///
/// # Safety
///
/// A non-zero status pointer must address a `SQLUSMALLINT` array with at least
/// `row_number` writable elements (the application's rowset contract).
unsafe fn read_row_status(stmt: &handles::Statement, row_number: usize) -> Option<SQLUSMALLINT> {
    let pointer = stmt.ird().array_status_ptr();
    if pointer == 0 || row_number == 0 {
        return None;
    }
    // SAFETY: forwarded from the caller.
    Some(unsafe { *(pointer as *const SQLUSMALLINT).add(row_number - 1) })
}

/// Write one `SQL_ATTR_ROW_STATUS_PTR` element for a 1-based rowset row.
///
/// # Safety
///
/// As [`read_row_status`], with a writable element.
unsafe fn write_row_status(stmt: &handles::Statement, row_number: usize, status: SQLUSMALLINT) {
    let pointer = stmt.ird().array_status_ptr();
    if pointer == 0 || row_number == 0 {
        return;
    }
    // SAFETY: forwarded from the caller.
    unsafe {
        (pointer as *mut SQLUSMALLINT)
            .add(row_number - 1)
            .write_unaligned(status);
    }
}

/// Build the `SQL_UPDATE` values from the row's bound ARD columns.
///
/// `SQL_COLUMN_IGNORE` omits a column, `SQL_NULL_DATA` sends a NULL cell, and a
/// non-negative length is converted through the parameter path. A
/// data-at-execution marker is `HYC00`; any other negative length is `HY090`.
/// No updatable column is `21S02`.
fn collect_update_values(stmt: &handles::Statement) -> Result<Vec<SetPosValue>, SQLRETURN> {
    let ard = stmt.effective_ard();
    let bindings = ard.bound_columns();
    let columns = match stmt.lock_result().as_ref() {
        Some(result_set) => result_set.result.columns.clone(),
        None => Vec::new(),
    };
    let mut values = Vec::new();
    for (number, binding) in bindings {
        if number == 0 || number > columns.len() {
            stmt.diags().set("07009", 0, "Invalid descriptor index");
            return Err(SQL_ERROR);
        }
        let indicator = if binding.indicator == 0 {
            None
        } else {
            // SAFETY: SQLBindCol validated a non-zero indicator as a writable
            // SQLLEN, and the application keeps it valid while the binding is
            // live.
            Some(unsafe { *(binding.indicator as *const SQLLEN) })
        };
        match indicator {
            Some(SQL_NULL_DATA) => {
                values.push(SetPosValue {
                    column: number as u32,
                    value: Some(Cell {
                        null: true,
                        value: None,
                    }),
                });
                continue;
            }
            Some(SQL_COLUMN_IGNORE) => continue,
            Some(length) if length == SQL_DATA_AT_EXEC || length <= SQL_LEN_DATA_AT_EXEC_OFFSET => {
                stmt.diags().set(
                    "HYC00",
                    0,
                    "Data-at-execution values are not supported by SQLSetPos",
                );
                return Err(SQL_ERROR);
            }
            Some(length) if length < 0 => {
                stmt.diags()
                    .set("HY090", 0, "Invalid string or buffer length");
                return Err(SQL_ERROR);
            }
            _ => {}
        }
        if binding.target_value == 0 {
            stmt.diags().set("HY009", 0, "Invalid use of null pointer");
            return Err(SQL_ERROR);
        }
        let column = &columns[number - 1];
        let column_size = SQLLEN::try_from(column.column_size).unwrap_or(SQLLEN::MAX);
        // SAFETY: the binding's target buffer and indicator are the
        // application's live SQLBindCol contract.
        match unsafe {
            parameter::bound_column_value(&binding, column.type_code as SQLSMALLINT, column_size)
        } {
            Ok(cell) => values.push(SetPosValue {
                column: number as u32,
                value: Some(cell),
            }),
            Err(error) => {
                stmt.diags().set(error.sql_state, 0, error.message);
                return Err(SQL_ERROR);
            }
        }
    }
    if values.is_empty() {
        stmt.diags().set(
            "21S02",
            0,
            "The number of columns does not match the number of updatable columns",
        );
        return Err(SQL_ERROR);
    }
    Ok(values)
}

/// Validate and run `SQLSetPos` (ADR 0010 decision 13).
///
/// Validation order: open cursor, operation, lock, positioned rowset, rowset
/// bounds, target-row status, concurrency, capability, and update values.
/// `SQL_POSITION` is host-local; the other operations send one `set_pos`
/// request. A row-level failure marks the target status `SQL_ROW_ERROR`.
///
/// # Safety
///
/// The handle is the caller's live statement token; the bound ARD buffers and
/// the row status array are the application's ODBC contract.
unsafe fn set_pos(
    statement_handle: SQLHSTMT,
    row_number: SQLSETPOSIROW,
    operation: SQLUSMALLINT,
    lock_type: SQLUSMALLINT,
) -> SQLRETURN {
    let Some(stmt_id) = handles::from_handle(statement_handle) else {
        return SQL_INVALID_HANDLE;
    };
    let Some(stmt) = handles::get_stmt(handles::StmtId::from(stmt_id)) else {
        return SQL_INVALID_HANDLE;
    };
    let Some(dbc) = handles::get_dbc(stmt.connection()) else {
        return SQL_INVALID_HANDLE;
    };
    if !dbc.is_connected() {
        return SQL_INVALID_HANDLE;
    }
    stmt.diags().clear();

    // 1. An open cursor at a positioned rowset.
    let cursor_shape = {
        let result = stmt.lock_result();
        result.as_ref().map(|result_set| {
            (
                result_set.cursor_type,
                result_set.cursor.position(),
                result_set.cursor.last_result_row,
            )
        })
    };
    let Some((cursor_type, position, last_result_row)) = cursor_shape else {
        if stmt.is_executed() {
            stmt.diags().set(
                "24000",
                0,
                "Invalid cursor state: the statement has no open cursor",
            );
        } else {
            stmt.diags().set(
                "HY010",
                0,
                "Function sequence error: the statement has no open cursor",
            );
        }
        return SQL_ERROR;
    };

    // 2. Operation and lock.
    let wire_operation = match operation {
        SQL_POSITION => None,
        SQL_REFRESH => Some(SetPosOperation::Refresh),
        SQL_UPDATE => Some(SetPosOperation::Update),
        SQL_DELETE => Some(SetPosOperation::Delete),
        SQL_ADD => {
            stmt.diags().set(
                "HYC00",
                0,
                "Optional feature not implemented: SQL_ADD is not supported",
            );
            return SQL_ERROR;
        }
        _ => {
            stmt.diags()
                .set("HY092", 0, "Invalid attribute or option identifier");
            return SQL_ERROR;
        }
    };
    match lock_type {
        SQL_LOCK_NO_CHANGE => {}
        SQL_LOCK_EXCLUSIVE | SQL_LOCK_UNLOCK => {
            stmt.diags().set(
                "HYC00",
                0,
                "Optional feature not implemented: row locks are not supported",
            );
            return SQL_ERROR;
        }
        _ => {
            stmt.diags()
                .set("HY092", 0, "Invalid attribute or option identifier");
            return SQL_ERROR;
        }
    }

    // 3./4. A forward-only cursor cannot be positioned; a static cursor that
    // has not positioned a rowset (or has run past its end) is 24000.
    match cursor_type {
        CursorType::ForwardOnly => {
            stmt.diags().set(
                "HY109",
                0,
                "Invalid cursor position: the cursor is not scrollable",
            );
            return SQL_ERROR;
        }
        CursorType::Static => {
            if matches!(
                position,
                RowsetPosition::BeforeStart | RowsetPosition::AfterEnd
            ) {
                stmt.diags()
                    .set("24000", 0, "Invalid cursor state: no rowset is positioned");
                return SQL_ERROR;
            }
        }
    }

    // 5. RowNumber 0 is the bulk form, which this slice defers.
    if row_number == 0 {
        if wire_operation.is_none() {
            stmt.diags().set(
                "HY109",
                0,
                "Invalid cursor position: SQL_POSITION requires RowNumber 1",
            );
        } else {
            stmt.diags().set(
                "HYC00",
                0,
                "Optional feature not implemented: multirow SQLSetPos is not supported",
            );
        }
        return SQL_ERROR;
    }

    // 6. RowNumber must name an element of the current rowset.
    let rowset_size = usize::try_from(stmt.effective_ard().array_size())
        .unwrap_or(1)
        .max(1);
    let index = row_number - 1;
    if index >= rowset_size {
        stmt.diags().set(
            "HY107",
            0,
            "Row value out of range: RowNumber is beyond the rowset",
        );
        return SQL_ERROR;
    }

    let start = match position {
        RowsetPosition::At(start) => start,
        // Both other positions were rejected above.
        RowsetPosition::BeforeStart | RowsetPosition::AfterEnd => 0,
    };
    let absolute = start.saturating_add(index);

    // 7. A target row that was not fetched, was deleted, or lies past the
    // snapshot cannot be positioned for a row operation.
    if wire_operation.is_some() {
        // SAFETY: the status array is the application's rowset contract.
        let status = unsafe { read_row_status(&stmt, row_number) };
        if status == Some(SQL_ROW_NOROW) || status == Some(SQL_ROW_DELETED) {
            // SAFETY: write the failing element within the same array.
            unsafe { write_row_status(&stmt, row_number, SQL_ROW_ERROR) };
            stmt.diags().set(
                "HY109",
                0,
                "Invalid cursor position: the target row is not positioned",
            );
            return SQL_ERROR;
        }
        if absolute > last_result_row {
            // SAFETY: write the failing element within the application's array.
            unsafe { write_row_status(&stmt, row_number, SQL_ROW_ERROR) };
            stmt.diags().set(
                "HY109",
                0,
                "Invalid cursor position: the target row is not positioned",
            );
            return SQL_ERROR;
        }
    }

    // 8. Update and delete require an updatable concurrency.
    if matches!(
        wire_operation,
        Some(SetPosOperation::Update | SetPosOperation::Delete)
    ) && stmt.attributes().concurrency() == SQL_CONCUR_READ_ONLY
    {
        stmt.diags().set(
            "HY092",
            0,
            "Invalid attribute or option identifier: the cursor is read-only",
        );
        return SQL_ERROR;
    }

    // 9. Refresh, update, and delete need the sidecar capability.
    if wire_operation.is_some() && !stmt.supports_set_pos() {
        stmt.diags().set(
            "HYC00",
            0,
            "Optional feature not implemented: the sidecar does not support SQLSetPos",
        );
        return SQL_ERROR;
    }

    if wire_operation.is_none() {
        // `SQL_POSITION` is host-local: make the row the cursor's current row.
        let mut result = stmt.lock_result();
        let Some(result_set) = result.as_mut() else {
            stmt.diags().set(
                "HY010",
                0,
                "Function sequence error: the statement has no open cursor",
            );
            return SQL_ERROR;
        };
        if result_set.cursor.take_positioned_row(absolute).is_none() {
            stmt.diags().set(
                "HY109",
                0,
                "Invalid cursor position: the target row is not buffered",
            );
            return SQL_ERROR;
        }
        return SQL_SUCCESS;
    }

    // 10. `SQL_UPDATE` sends the bound row values.
    let operation_code = wire_operation.unwrap_or(SetPosOperation::Position);
    let values = if operation_code == SetPosOperation::Update {
        match collect_update_values(&stmt) {
            Ok(values) => values,
            Err(return_code) => return return_code,
        }
    } else {
        Vec::new()
    };

    let Some(env) = handles::get_env(dbc.env()) else {
        stmt.diags()
            .set("08001", 0, "The environment is not available");
        return SQL_ERROR;
    };
    let query_deadline = stmt.attributes().query_timeout();
    let reply = env.request_with_refresh(
        &dbc,
        |connection_id| {
            request::Body::SetPos(SetPosRequest {
                connection_id,
                statement_id: WireStmtId::from(stmt_id).get(),
                row_number: absolute as u64,
                operation: operation_code as i32,
                lock_type: u32::from(lock_type),
                values,
            })
        },
        query_deadline,
    );

    match reply {
        Ok(response::Body::Operation(operation)) if operation_succeeded(&operation) => {
            let return_code = handle_operation_ref(stmt.diags(), &operation);
            let mut result_code = return_code;
            if operation_code == SetPosOperation::Refresh {
                let page = operation.page.unwrap_or_default();
                let Some(row) = page.rows.first().cloned() else {
                    // SAFETY: the status array is the application's contract.
                    unsafe { write_row_status(&stmt, row_number, SQL_ROW_ERROR) };
                    stmt.diags().set(
                        "HY000",
                        0,
                        "The sidecar returned no row for SQLSetPos refresh",
                    );
                    return SQL_ERROR;
                };
                let ard = stmt.effective_ard();
                let bindings = ard.bound_columns();
                // A record-0 pointer stored while bookmarks were off is not an
                // active fetch binding (ADR 0010 decision 14).
                let bookmark_binding = ard.bookmark_binding(stmt.attributes().bookmark_mode());
                let bind_type = ard.bind_type();
                let retrieve_data = stmt.attributes().retrieve_data();
                let bind_offset = if !retrieve_data || bindings.is_empty() {
                    0
                } else {
                    // SAFETY: in row-wise mode the application owns the offset
                    // cell and the reference makes the resulting addresses its
                    // responsibility.
                    unsafe { result_set::bind_offset(bind_type, ard.bind_offset_ptr()) }
                };
                if retrieve_data {
                    let result = stmt.lock_result();
                    let Some(result_set) = result.as_ref() else {
                        stmt.diags().set(
                            "HY010",
                            0,
                            "Function sequence error: the statement has no open cursor",
                        );
                        return SQL_ERROR;
                    };
                    // SAFETY: the bound ARD buffers are the application's
                    // SQLBindCol contract.
                    let outcome = unsafe {
                        write_row(
                            &stmt,
                            result_set,
                            &row,
                            &bindings,
                            BindLayout {
                                bind_type,
                                bind_offset,
                                bookmark: bookmark_binding,
                            },
                            index,
                            false,
                        )
                    };
                    match outcome {
                        BoundRow::FunctionError => {
                            // SAFETY: the status array is the application's.
                            unsafe { write_row_status(&stmt, row_number, SQL_ROW_ERROR) };
                            return SQL_ERROR;
                        }
                        BoundRow::Row(RowOutcome::Error) => {
                            // SAFETY: the status array is the application's.
                            unsafe { write_row_status(&stmt, row_number, SQL_ROW_ERROR) };
                            return SQL_ERROR;
                        }
                        BoundRow::Row(RowOutcome::SuccessWithInfo) => {
                            result_code = SQL_SUCCESS_WITH_INFO;
                        }
                        BoundRow::Row(RowOutcome::Success) => {}
                    }
                }
                // The refreshed row becomes the cursor's current row.
                let mut result = stmt.lock_result();
                if let Some(result_set) = result.as_mut() {
                    result_set.cursor.install_rowset_current(row, absolute);
                }
            }
            let status = match operation_code {
                SetPosOperation::Update => SQL_ROW_UPDATED,
                SetPosOperation::Delete => SQL_ROW_DELETED,
                _ => SQL_ROW_SUCCESS,
            };
            // SAFETY: the status array is the application's contract.
            unsafe { write_row_status(&stmt, row_number, status) };
            result_code
        }
        Ok(response::Body::Operation(operation)) => {
            // SAFETY: the status array is the application's contract.
            unsafe { write_row_status(&stmt, row_number, SQL_ROW_ERROR) };
            handle_statement_operation(&stmt, &operation)
        }
        Ok(_) => {
            // SAFETY: the status array is the application's contract.
            unsafe { write_row_status(&stmt, row_number, SQL_ROW_ERROR) };
            stmt.diags().set(
                "HY000",
                0,
                "The sidecar returned an unexpected response to SQLSetPos",
            );
            SQL_ERROR
        }
        Err(error) => {
            // SAFETY: the status array is the application's contract.
            unsafe { write_row_status(&stmt, row_number, SQL_ROW_ERROR) };
            handle_request_failure(
                stmt.diags(),
                &env,
                &error,
                "HYT00",
                "08S01",
                "Sidecar communication failed",
            )
        }
    }
}

#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
/// `SQLSetPos`: position, refresh, update, or delete one row of a static
/// snapshot cursor (ADR 0010 decision 13). ANSI only; it carries no text.
pub unsafe extern "system" fn SQLSetPos(
    statement_handle: SQLHSTMT,
    row_number: SQLSETPOSIROW,
    operation: SQLUSMALLINT,
    lock_type: SQLUSMALLINT,
) -> SQLRETURN {
    guard_with_handle(SQL_HANDLE_STMT, statement_handle, || {
        // SAFETY: forwarded from the caller; the call has no output buffers and
        // the bound ARD buffers are the application's ODBC contract.
        unsafe { set_pos(statement_handle, row_number, operation, lock_type) }
    })
}

/// Returns a statement's reusable per-fetch buffers when the fetch returns,
/// including on an early return, so a later fetch reuses the allocations.
struct FetchScratchGuard<'a> {
    statement: &'a handles::Statement,
    scratch: result_set::FetchScratch,
}

impl<'a> FetchScratchGuard<'a> {
    fn new(statement: &'a handles::Statement) -> Self {
        Self {
            statement,
            scratch: statement.take_fetch_scratch(),
        }
    }
}

impl std::ops::Deref for FetchScratchGuard<'_> {
    type Target = result_set::FetchScratch;

    fn deref(&self) -> &Self::Target {
        &self.scratch
    }
}

impl std::ops::DerefMut for FetchScratchGuard<'_> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.scratch
    }
}

impl Drop for FetchScratchGuard<'_> {
    fn drop(&mut self) {
        self.statement
            .restore_fetch_scratch(std::mem::take(&mut self.scratch));
    }
}

/// The forward-only positioning path: consume the next rowset from the
/// sequential page model. `SQLFetch` and `SQLFetchScroll(SQL_FETCH_NEXT)` share
/// this through [`fetch_rowset`].
unsafe fn fetch_forward_only(
    stmt: &handles::Statement,
    dbc: &handles::Connection,
    stmt_id: usize,
    contract: FetchContract,
) -> SQLRETURN {
    // A disconnected connection has no live statement handles; the same
    // condition SQLDisconnect leaves behind after invalidating them.
    if !dbc.is_connected() {
        return SQL_INVALID_HANDLE;
    }
    stmt.diags().clear();

    // The rowset attributes are read once and used for the whole call,
    // including rows that arrive from a later page. The ARD stores the
    // bindings and the header fields; the output pointers come from the IRD
    // for the 3.x entrypoints and from the call for `SQLExtendedFetch`.
    let ard = stmt.effective_ard();
    let header = ard.header_snapshot();
    let rowset_size = usize::try_from(header.array_size).unwrap_or(1).max(1);
    let status_pointer = contract.row_status_pointer(stmt);
    let rows_fetched_pointer = contract.row_count_pointer(stmt);
    let bindings = ard.bound_columns();
    // A record-0 pointer stored while bookmarks were off is not an active
    // fetch binding (ADR 0010 decision 14).
    let bookmark_binding = ard.bookmark_binding(stmt.attributes().bookmark_mode());
    let bind_type = header.bind_type;
    // `SQL_RD_OFF` positions without retrieving data, so no bound buffer
    // (and not even the bind-offset cell) is read or written.
    let retrieve_data = stmt.attributes().retrieve_data();
    // `SQLExtendedFetch` ignores the row-wise bind offset (ADR 0010
    // decision 7). Otherwise the offset is read once per fetch and never
    // held under a lock. A column-wise binding (0) or no binding at all
    // contributes no offset and does not dereference the pointer.
    let bind_offset = if !retrieve_data || contract.is_extended() || bindings.is_empty() {
        0
    } else {
        // SAFETY: in row-wise mode the application owns the offset cell and
        // the reference makes the resulting buffer addresses its
        // responsibility.
        unsafe { result_set::bind_offset(bind_type, header.bind_offset_ptr) }
    };

    // Consume up to `rowset_size` rows, writing each row into the
    // application's bound buffers as it is consumed. Only the rowset's
    // first row is retained for `SQLGetData`; the rowset itself is never
    // buffered as owned rows (ADR 0010 decision 9). A page is requested
    // only while the rowset still needs rows and the buffered page reports
    // more; the result lock is released before each sidecar round trip.
    let mut scratch = FetchScratchGuard::new(stmt);
    let mut first_row: Option<Row> = None;
    let mut first_number = 0usize;
    // A static cursor requests the page that starts at its next absolute
    // row; a forward-only cursor keeps the next-page request (`start_row`
    // 0). The value is read under the result lock and carried out of it.
    let mut next_start_row = 0u64;
    // A warning carried by a successful page reply is posted by
    // `handle_operation_ref`; it survives the row writes below and only
    // upgrades an otherwise successful rowset outcome.
    let mut fetch_return = SQL_SUCCESS;
    loop {
        let mut need_page = false;
        {
            let mut result_set = stmt.lock_result();
            let Some(result_set) = result_set.as_mut() else {
                stmt.diags().set(
                    "HY010",
                    0,
                    "Function sequence error: the statement has no open cursor",
                );
                return SQL_ERROR;
            };
            while scratch.outcomes.len() < rowset_size {
                match result_set.cursor.advance() {
                    CursorStep::Row => {
                        let row_index = scratch.outcomes.len();
                        if row_index == 0 {
                            first_number = result_set.cursor.row_number();
                        }
                        let Some(row) = result_set.cursor.current_row() else {
                            break;
                        };
                        // `SQL_RD_OFF` consumes the row without touching
                        // the bound buffers (or the bind-offset cell).
                        let outcome = if retrieve_data {
                            // SAFETY: the application guarantees every
                            // bound target is writable for the size its C
                            // type selects; SQLBindCol validated the binding.
                            unsafe {
                                write_row(
                                    stmt,
                                    result_set,
                                    row,
                                    &bindings,
                                    BindLayout {
                                        bind_type,
                                        bind_offset,
                                        bookmark: bookmark_binding,
                                    },
                                    row_index,
                                    contract.is_extended(),
                                )
                            }
                        } else {
                            BoundRow::Row(RowOutcome::Success)
                        };
                        match outcome {
                            BoundRow::Row(outcome) => {
                                if first_row.is_none() {
                                    first_row = Some(row.clone());
                                }
                                scratch.outcomes.push(outcome);
                            }
                            BoundRow::FunctionError => return SQL_ERROR,
                        }
                    }
                    // The buffered page is consumed; the rowset still needs
                    // rows, so ask the sidecar for the next page.
                    CursorStep::More => {
                        need_page = true;
                        next_start_row = if result_set.cursor_type == CursorType::Static {
                            result_set.cursor.next_start_row() as u64
                        } else {
                            0
                        };
                        break;
                    }
                    CursorStep::NoData => break,
                }
            }
        }

        if !need_page || scratch.outcomes.len() >= rowset_size {
            break;
        }

        let Some(env) = handles::get_env(dbc.env()) else {
            stmt.diags()
                .set("08001", 0, "The environment is not available");
            return SQL_ERROR;
        };

        let query_deadline = stmt.attributes().query_timeout();
        let (mut page, page_return) = match env.request_with_refresh(
            dbc,
            |connection_id| {
                request::Body::Fetch(FetchRequest {
                    connection_id,
                    statement_id: WireStmtId::from(stmt_id).get(),
                    // The host drives bulk reads with a bounded page size.
                    max_rows: stmt.page_rows(),
                    max_bytes: HOST_PAGE_BYTES,
                    start_row: next_start_row,
                    bookmark: 0,
                    bookmark_offset: 0,
                })
            },
            query_deadline,
        ) {
            Ok(response::Body::Operation(operation)) if operation_succeeded(&operation) => {
                let page_return = handle_operation_ref(stmt.diags(), &operation);
                match operation.page {
                    Some(page) => (page, page_return),
                    None => {
                        stmt.diags()
                            .set("HY000", 0, "The sidecar returned no page for fetch");
                        return SQL_ERROR;
                    }
                }
            }
            Ok(response::Body::Operation(operation)) => {
                return handle_statement_operation(stmt, &operation);
            }
            Ok(_) => {
                stmt.diags().set(
                    "HY000",
                    0,
                    "The sidecar returned an unexpected response to fetch",
                );
                return SQL_ERROR;
            }
            Err(error) => {
                return handle_request_failure(
                    stmt.diags(),
                    &env,
                    &error,
                    "HYT00",
                    "08S01",
                    "Sidecar communication failed",
                );
            }
        };
        if page_return == SQL_SUCCESS_WITH_INFO {
            fetch_return = SQL_SUCCESS_WITH_INFO;
        }

        let mut result_set = stmt.lock_result();
        let Some(result_set) = result_set.as_mut() else {
            stmt.diags().set(
                "HY010",
                0,
                "Function sequence error: the statement has no open cursor",
            );
            return SQL_ERROR;
        };
        // An empty page ends the rowset even if the sidecar claimed more:
        // otherwise the next advance would report `More` again and the
        // page loop would never terminate. The rows collected so far (or
        // none) are handled below.
        if result_set.catalog {
            map_catalog_page(&env, &result_set.result.columns, &mut page);
        }
        if result_set.cursor_type == CursorType::Static {
            match result_set
                .cursor
                .load_page_at(page, next_start_row as usize)
            {
                Ok(true) => {}
                Ok(false) => break,
                Err(error) => {
                    stmt.diags().set(
                        "HY000",
                        0,
                        format!("Malformed static cursor page: {}", error.message),
                    );
                    return SQL_ERROR;
                }
            }
        } else if !result_set.cursor.load_page(page) {
            break;
        }
    }

    // A fetch whose first row is past the end is SQL_NO_DATA; the status
    // array is left untouched and the rows-fetched buffer is set to 0.
    if scratch.outcomes.is_empty() {
        if rows_fetched_pointer != 0 {
            // SAFETY: the application supplied a writable SQLULEN.
            unsafe { *(rows_fetched_pointer as *mut SQLULEN) = 0 };
        }
        stmt.diags().record_return(SQL_NO_DATA);
        return SQL_NO_DATA;
    }

    // The current row becomes the first row of the new rowset, not the last
    // one written.
    if let Some(first) = first_row {
        let mut result_set = stmt.lock_result();
        let Some(result_set) = result_set.as_mut() else {
            stmt.diags().set(
                "HY010",
                0,
                "Function sequence error: the statement has no open cursor",
            );
            return SQL_ERROR;
        };
        result_set
            .cursor
            .install_rowset_current(first, first_number);
    }

    if status_pointer != 0 {
        let result_set::FetchScratch { outcomes, statuses } = &mut *scratch;
        result_set::fill_rowset_statuses(outcomes, rowset_size, contract.is_extended(), statuses);
        // SAFETY: the application supplied a SQLUSMALLINT array with at
        // least `rowset_size` elements.
        unsafe {
            std::ptr::copy_nonoverlapping(
                scratch.statuses.as_ptr(),
                status_pointer as *mut SQLUSMALLINT,
                scratch.statuses.len(),
            );
        }
    }
    if rows_fetched_pointer != 0 {
        // SAFETY: the application supplied a writable SQLULEN.
        unsafe { *(rows_fetched_pointer as *mut SQLULEN) = scratch.outcomes.len() as SQLULEN };
    }

    let mut return_code = rowset_return_code(&scratch.outcomes, contract.is_extended());
    // A sidecar warning on the page reply is not lost when every bound row
    // converted cleanly; an error or richer warning still wins.
    if return_code == SQL_SUCCESS {
        return_code = fetch_return;
    }
    stmt.diags().record_return(return_code);
    return_code
}

/// `SQLFetch`: `SQLFetchScroll(SQL_FETCH_NEXT)` for an open cursor.
#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn SQLFetch(statement_handle: SQLHSTMT) -> SQLRETURN {
    guard_with_handle(SQL_HANDLE_STMT, statement_handle, || {
        // SAFETY: forwarded from the caller.
        unsafe { fetch_rowset(statement_handle, SQL_FETCH_NEXT, 0, FetchContract::Standard) }
    })
}

/// `SQLFetchScroll`: position the cursor at a rowset selected by
/// `FetchOrientation`/`FetchOffset` and fetch it (ADR 0010 decision 6).
///
/// The host resolves the reference's orientation rules; the sidecar only slices
/// its static snapshot by absolute row. A non-NEXT orientation on a
/// forward-only or non-scrollable cursor, `SQL_FETCH_BOOKMARK` with bookmarks
/// off, `SQL_FETCH_RESUME`, and any undefined orientation are `HY106`.
#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn SQLFetchScroll(
    statement_handle: SQLHSTMT,
    fetch_orientation: SQLSMALLINT,
    fetch_offset: SQLLEN,
) -> SQLRETURN {
    guard_with_handle(SQL_HANDLE_STMT, statement_handle, || {
        // SAFETY: forwarded from the caller.
        unsafe {
            fetch_rowset(
                statement_handle,
                fetch_orientation,
                fetch_offset,
                FetchContract::Standard,
            )
        }
    })
}

/// `SQLExtendedFetch`: the ODBC 2.x rowset fetch (ADR 0010 decision 7).
///
/// It shares `SQLFetchScroll`'s positioning engine but returns the row count in
/// `RowCountPtr`, the row statuses in `RowStatusArray`, ignores
/// `SQL_ATTR_ROW_BIND_OFFSET_PTR`, and applies the 2.x error-handling rules. It
/// cannot be mixed with `SQLFetch`/`SQLFetchScroll` on the same cursor.
#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn SQLExtendedFetch(
    statement_handle: SQLHSTMT,
    fetch_orientation: SQLUSMALLINT,
    fetch_offset: SQLLEN,
    row_count: *mut SQLULEN,
    row_status_array: *mut SQLUSMALLINT,
) -> SQLRETURN {
    guard_with_handle(SQL_HANDLE_STMT, statement_handle, || {
        // SAFETY: forwarded from the caller.
        unsafe {
            fetch_rowset(
                statement_handle,
                fetch_orientation as SQLSMALLINT,
                fetch_offset,
                FetchContract::Extended {
                    row_count: row_count as usize,
                    row_status: row_status_array as usize,
                },
            )
        }
    })
}

/// Shared validation and dispatch for `SQLFetch`, `SQLFetchScroll`, and
/// `SQLExtendedFetch`.
unsafe fn fetch_rowset(
    statement_handle: SQLHSTMT,
    orientation_code: SQLSMALLINT,
    offset: SQLLEN,
    contract: FetchContract,
) -> SQLRETURN {
    let Some(stmt_id) = handles::from_handle(statement_handle) else {
        return SQL_INVALID_HANDLE;
    };
    let Some((stmt, dbc)) = handles::get_stmt_and_dbc(handles::StmtId::from(stmt_id)) else {
        return SQL_INVALID_HANDLE;
    };
    if !dbc.is_connected() {
        return SQL_INVALID_HANDLE;
    }
    stmt.diags().clear();
    if let Some(return_code) = need_data_gate(&stmt) {
        return return_code;
    }

    // A statement that has not executed is HY010. An executed statement
    // without a result set (a successful non-query) is 24000, per the
    // reference's invalid-cursor-state row.
    let (cursor_open, cursor_type, fetch_mode, bookmark_mode) = {
        let result_set = stmt.lock_result();
        match result_set.as_ref() {
            Some(result_set) => (
                true,
                result_set.cursor_type,
                result_set.fetch_mode,
                result_set.bookmark_mode,
            ),
            None => (
                false,
                CursorType::ForwardOnly,
                FetchMode::None,
                result_set::BookmarkMode::Off,
            ),
        }
    };
    if !cursor_open {
        if stmt.row_count().is_some() {
            stmt.diags().set(
                "24000",
                0,
                "Invalid cursor state: the statement has no result set",
            );
        } else {
            stmt.diags().set(
                "HY010",
                0,
                "Function sequence error: the statement has no open cursor",
            );
        }
        return SQL_ERROR;
    }

    // `SQLExtendedFetch` cannot be mixed with `SQLFetch`/`SQLFetchScroll` on
    // the same cursor until it is closed (ADR 0010 decision 7).
    let mixed = match fetch_mode {
        FetchMode::None => false,
        FetchMode::Extended => !contract.is_extended(),
        FetchMode::Standard => contract.is_extended(),
    };
    if mixed {
        stmt.diags().set(
            "HY010",
            0,
            "Function sequence error: the fetch entrypoints cannot be mixed",
        );
        return SQL_ERROR;
    }

    let orientation = match orientation_code {
        SQL_FETCH_NEXT => FetchOrientation::Next,
        SQL_FETCH_PRIOR => FetchOrientation::Prior,
        SQL_FETCH_FIRST => FetchOrientation::First,
        SQL_FETCH_LAST => FetchOrientation::Last,
        SQL_FETCH_ABSOLUTE => FetchOrientation::Absolute(offset),
        SQL_FETCH_RELATIVE => FetchOrientation::Relative(offset),
        SQL_FETCH_BOOKMARK => {
            // The orientation gate precedes the bookmark read: a forward-only
            // cursor or bookmarks off is HY106 whatever the pointer holds
            // (ADR 0010 decision 12).
            if cursor_type == CursorType::ForwardOnly
                || bookmark_mode == result_set::BookmarkMode::Off
            {
                stmt.diags().set(
                    "HY106",
                    0,
                    "Fetch type out of range: SQL_FETCH_BOOKMARK requires a static cursor with bookmarks",
                );
                return SQL_ERROR;
            }
            let bookmark = if contract.is_extended() {
                // `SQLExtendedFetch` takes the fixed bookmark by value in
                // FetchOffset; a non-positive value is invalid.
                match u64::try_from(offset) {
                    Ok(value) if value > 0 => value,
                    _ => {
                        stmt.diags().set("HY111", 0, "Invalid bookmark value");
                        return SQL_ERROR;
                    }
                }
            } else {
                let pointer = stmt.attributes().fetch_bookmark_ptr();
                if pointer == 0 {
                    stmt.diags().set(
                        "HY111",
                        0,
                        "Invalid bookmark value: the bookmark pointer is null",
                    );
                    return SQL_ERROR;
                }
                match bookmark_mode {
                    result_set::BookmarkMode::Variable => {
                        // SAFETY: `SQL_ATTR_FETCH_BOOKMARK_PTR` names an
                        // application-owned 8-byte bookmark cell.
                        unsafe { (pointer as *const u64).read_unaligned() }
                    }
                    result_set::BookmarkMode::Fixed => {
                        // SAFETY: a fixed bookmark is a 4-byte SQL_C_BOOKMARK
                        // cell owned by the application.
                        unsafe { u64::from((pointer as *const u32).read_unaligned()) }
                    }
                    result_set::BookmarkMode::Off => unreachable!(),
                }
            };
            let last_result_row = stmt
                .lock_result()
                .as_ref()
                .map_or(0, |result_set| result_set.cursor.last_result_row);
            if bookmark == 0 || bookmark > last_result_row as u64 {
                stmt.diags().set("HY111", 0, "Invalid bookmark value");
                return SQL_ERROR;
            }
            let bookmark_offset = if contract.is_extended() {
                0
            } else {
                offset as i64
            };
            FetchOrientation::Bookmark {
                bookmark,
                offset: bookmark_offset,
            }
        }
        _ => {
            stmt.diags().set(
                "HY106",
                0,
                "Fetch type out of range: the orientation is invalid",
            );
            return SQL_ERROR;
        }
    };
    if cursor_type == CursorType::ForwardOnly && orientation != FetchOrientation::Next {
        stmt.diags().set(
            "HY106",
            0,
            "Fetch type out of range: the cursor is not scrollable",
        );
        return SQL_ERROR;
    }

    // From here on the cursor is positioned by this entrypoint; a later fetch
    // through the other family is HY010 until the cursor closes.
    if let Some(result_set) = stmt.lock_result().as_mut() {
        result_set.fetch_mode = if contract.is_extended() {
            FetchMode::Extended
        } else {
            FetchMode::Standard
        };
    }

    if cursor_type == CursorType::Static {
        // SAFETY: the statement, connection, and environment are live.
        unsafe { fetch_static(&stmt, &dbc, stmt_id, orientation, contract) }
    } else {
        // SAFETY: the statement, connection, and environment are live.
        unsafe { fetch_forward_only(&stmt, &dbc, stmt_id, contract) }
    }
}

/// The scrollable (static snapshot) fetch path (ADR 0010 decisions 3-5).
unsafe fn fetch_static(
    stmt: &handles::Statement,
    dbc: &handles::Connection,
    stmt_id: usize,
    orientation: FetchOrientation,
    contract: FetchContract,
) -> SQLRETURN {
    let ard = stmt.effective_ard();
    let header = ard.header_snapshot();
    let rowset_size = usize::try_from(header.array_size).unwrap_or(1).max(1);
    let status_pointer = contract.row_status_pointer(stmt);
    let rows_fetched_pointer = contract.row_count_pointer(stmt);
    let bindings = ard.bound_columns();
    // A record-0 pointer stored while bookmarks were off is not an active
    // fetch binding (ADR 0010 decision 14).
    let bookmark_binding = ard.bookmark_binding(stmt.attributes().bookmark_mode());
    let bind_type = header.bind_type;
    // `SQL_RD_OFF` positions without retrieving data, so no bound buffer (and
    // not even the bind-offset cell) is read or written.
    let retrieve_data = stmt.attributes().retrieve_data();
    let bind_offset = if !retrieve_data || contract.is_extended() || bindings.is_empty() {
        0
    } else {
        // SAFETY: in row-wise mode the application owns the offset cell.
        unsafe { result_set::bind_offset(bind_type, header.bind_offset_ptr) }
    };

    // Resolve the new rowset start from the positioned state.
    let bookmark_request = match orientation {
        FetchOrientation::Bookmark { bookmark, offset } => Some((bookmark, offset)),
        _ => None,
    };
    let (outcome, last_result_row) = {
        let result_set = stmt.lock_result();
        let Some(result_set) = result_set.as_ref() else {
            stmt.diags().set(
                "HY010",
                0,
                "Function sequence error: the statement has no open cursor",
            );
            return SQL_ERROR;
        };
        (
            result_set::resolve_orientation(
                orientation,
                result_set.cursor.position(),
                result_set.cursor.previous_rowset_size(),
                rowset_size,
                result_set.cursor.last_result_row,
            ),
            result_set.cursor.last_result_row,
        )
    };

    let (start, overlap_start) = match outcome {
        result_set::OrientationOutcome::Start {
            start,
            overlap_start,
        } => (start, overlap_start),
        result_set::OrientationOutcome::BeforeStart => {
            let mut result_set = stmt.lock_result();
            if let Some(result_set) = result_set.as_mut() {
                result_set.cursor.set_position(RowsetPosition::BeforeStart);
                result_set.cursor.clear_current();
            }
            if rows_fetched_pointer != 0 {
                // SAFETY: the application supplied a writable SQLULEN.
                unsafe { *(rows_fetched_pointer as *mut SQLULEN) = 0 };
            }
            stmt.diags().record_return(SQL_NO_DATA);
            return SQL_NO_DATA;
        }
        result_set::OrientationOutcome::AfterEnd => {
            let mut result_set = stmt.lock_result();
            if let Some(result_set) = result_set.as_mut() {
                result_set.cursor.set_position(RowsetPosition::AfterEnd);
                result_set.cursor.clear_current();
            }
            if rows_fetched_pointer != 0 {
                // SAFETY: the application supplied a writable SQLULEN.
                unsafe { *(rows_fetched_pointer as *mut SQLULEN) = 0 };
            }
            stmt.diags().record_return(SQL_NO_DATA);
            return SQL_NO_DATA;
        }
    };

    // Serve one page at a time starting at the resolved row, writing each row
    // into the application's bound buffers as it arrives. A host-built catalog
    // is already entirely in the buffered page; a sidecar snapshot is requested
    // by absolute row. Only the rowset's first row is retained for `SQLGetData`
    // (ADR 0010 decision 9). The result lock is released before every request.
    //
    // A host-local result set never sent its rows to the sidecar, so it never
    // receives a `FetchRequest`; every orientation is served from the page.
    let host_local = stmt
        .lock_result()
        .as_ref()
        .is_some_and(|result_set| result_set.host_local);
    let mut scratch = FetchScratchGuard::new(stmt);
    let mut first_row: Option<Row> = None;
    let mut next = start;
    // A bookmark fetch names its bookmark on the first page request; later
    // pages of the rowset use the absolute start row.
    let mut first_request = true;
    if host_local {
        let mut result_set = stmt.lock_result();
        let Some(result_set) = result_set.as_mut() else {
            stmt.diags().set(
                "HY010",
                0,
                "Function sequence error: the statement has no open cursor",
            );
            return SQL_ERROR;
        };
        while scratch.outcomes.len() < rowset_size && next <= last_result_row {
            let Some(row) = result_set.cursor.take_positioned_row(next) else {
                break;
            };
            // `SQL_RD_OFF` consumes the row without touching the bound
            // buffers (or the bind-offset cell).
            let outcome = if retrieve_data {
                // SAFETY: the application guarantees every bound target is
                // writable for the size its C type selects.
                unsafe {
                    write_row(
                        stmt,
                        result_set,
                        &row,
                        &bindings,
                        BindLayout {
                            bind_type,
                            bind_offset,
                            bookmark: bookmark_binding,
                        },
                        scratch.outcomes.len(),
                        contract.is_extended(),
                    )
                }
            } else {
                BoundRow::Row(RowOutcome::Success)
            };
            match outcome {
                BoundRow::Row(outcome) => {
                    if first_row.is_none() {
                        first_row = Some(row);
                    }
                    scratch.outcomes.push(outcome);
                    next += 1;
                }
                BoundRow::FunctionError => return SQL_ERROR,
            }
        }
    } else {
        let Some(env) = handles::get_env(dbc.env()) else {
            stmt.diags()
                .set("08001", 0, "The environment is not available");
            return SQL_ERROR;
        };
        while scratch.outcomes.len() < rowset_size && next <= last_result_row {
            let query_deadline = stmt.attributes().query_timeout();
            let (bookmark, bookmark_offset) = match bookmark_request {
                Some((bookmark, offset)) if first_request => (bookmark, offset),
                _ => (0, 0),
            };
            let start_row = if bookmark != 0 { 0 } else { next as u64 };
            let mut page = match env.request_with_refresh(
                dbc,
                |connection_id| {
                    request::Body::Fetch(FetchRequest {
                        connection_id,
                        statement_id: WireStmtId::from(stmt_id).get(),
                        max_rows: stmt.page_rows(),
                        max_bytes: HOST_PAGE_BYTES,
                        start_row,
                        bookmark,
                        bookmark_offset,
                    })
                },
                query_deadline,
            ) {
                Ok(response::Body::Operation(operation)) if operation.success => {
                    match operation.page {
                        Some(page) => page,
                        None => {
                            stmt.diags()
                                .set("HY000", 0, "The sidecar returned no page for fetch");
                            return SQL_ERROR;
                        }
                    }
                }
                Ok(response::Body::Operation(operation)) => {
                    return handle_statement_operation(stmt, &operation);
                }
                Ok(_) => {
                    stmt.diags().set(
                        "HY000",
                        0,
                        "The sidecar returned an unexpected response to fetch",
                    );
                    return SQL_ERROR;
                }
                Err(error) => {
                    return handle_request_failure(
                        stmt.diags(),
                        &env,
                        &error,
                        "HYT00",
                        "08S01",
                        "Sidecar communication failed",
                    );
                }
            };
            first_request = false;

            let mut result_set = stmt.lock_result();
            let Some(result_set) = result_set.as_mut() else {
                stmt.diags().set(
                    "HY010",
                    0,
                    "Function sequence error: the statement has no open cursor",
                );
                return SQL_ERROR;
            };
            if result_set.catalog {
                map_catalog_page(&env, &result_set.result.columns, &mut page);
            }
            match result_set.cursor.load_page_at(page, next) {
                Ok(true) => {}
                Ok(false) => break,
                Err(error) => {
                    stmt.diags().set(
                        "HY000",
                        0,
                        format!("Malformed static cursor page: {}", error.message),
                    );
                    return SQL_ERROR;
                }
            }
            let mut consumed = 0usize;
            while scratch.outcomes.len() < rowset_size && next <= last_result_row {
                let Some(row) = result_set.cursor.take_positioned_row(next) else {
                    break;
                };
                // `SQL_RD_OFF` consumes the row without touching the bound
                // buffers (or the bind-offset cell).
                let outcome = if retrieve_data {
                    // SAFETY: the application guarantees every bound target is
                    // writable for the size its C type selects.
                    unsafe {
                        write_row(
                            stmt,
                            result_set,
                            &row,
                            &bindings,
                            BindLayout {
                                bind_type,
                                bind_offset,
                                bookmark: bookmark_binding,
                            },
                            scratch.outcomes.len(),
                            contract.is_extended(),
                        )
                    }
                } else {
                    BoundRow::Row(RowOutcome::Success)
                };
                match outcome {
                    BoundRow::Row(outcome) => {
                        if first_row.is_none() {
                            first_row = Some(row);
                        }
                        scratch.outcomes.push(outcome);
                        consumed += 1;
                        next += 1;
                    }
                    BoundRow::FunctionError => return SQL_ERROR,
                }
            }
            if consumed == 0 {
                break;
            }
        }
    }

    if scratch.outcomes.is_empty() {
        let mut result_set = stmt.lock_result();
        if let Some(result_set) = result_set.as_mut() {
            result_set.cursor.set_position(RowsetPosition::AfterEnd);
            result_set.cursor.clear_current();
        }
        if rows_fetched_pointer != 0 {
            // SAFETY: the application supplied a writable SQLULEN.
            unsafe { *(rows_fetched_pointer as *mut SQLULEN) = 0 };
        }
        stmt.diags().record_return(SQL_NO_DATA);
        return SQL_NO_DATA;
    }

    // The current row becomes the first row of the new rowset.
    if let Some(first) = first_row {
        let mut result_set = stmt.lock_result();
        let Some(result_set) = result_set.as_mut() else {
            stmt.diags().set(
                "HY010",
                0,
                "Function sequence error: the statement has no open cursor",
            );
            return SQL_ERROR;
        };
        result_set.cursor.set_position(RowsetPosition::At(start));
        result_set.cursor.set_previous_rowset_size(rowset_size);
        result_set.cursor.install_rowset_current(first, start);
    }

    if status_pointer != 0 {
        let result_set::FetchScratch { outcomes, statuses } = &mut *scratch;
        result_set::fill_rowset_statuses(outcomes, rowset_size, contract.is_extended(), statuses);
        // SAFETY: the application supplied a SQLUSMALLINT array with at least
        // `rowset_size` elements.
        unsafe {
            std::ptr::copy_nonoverlapping(
                scratch.statuses.as_ptr(),
                status_pointer as *mut SQLUSMALLINT,
                scratch.statuses.len(),
            );
        }
    }
    if rows_fetched_pointer != 0 {
        // SAFETY: the application supplied a writable SQLULEN.
        unsafe { *(rows_fetched_pointer as *mut SQLULEN) = scratch.outcomes.len() as SQLULEN };
    }

    let mut return_code = rowset_return_code(&scratch.outcomes, contract.is_extended());
    if overlap_start {
        stmt.diags().push(
            "01S06",
            0,
            "Attempt to fetch before the result set returned the first rowset",
        );
        if return_code == SQL_SUCCESS {
            return_code = SQL_SUCCESS_WITH_INFO;
        }
    }
    stmt.diags().record_return(return_code);
    return_code
}

/// Read one unbound column of the current row into the C target the
/// application requested. `SQLBindCol` and wide entrypoints are not
/// implemented; the ANSI entrypoint supports the character and fixed C
/// targets listed in `docs/test-specs/phase-2/sql-get-data-c-data-types.md`.
#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn SQLGetData(
    statement_handle: SQLHSTMT,
    column_number: SQLUSMALLINT,
    target_type: SQLSMALLINT,
    target_value: SQLPOINTER,
    buffer_length: SQLLEN,
    length_or_indicator: *mut SQLLEN,
) -> SQLRETURN {
    guard_with_handle(SQL_HANDLE_STMT, statement_handle, || {
        let Some(stmt_id) = handles::from_handle(statement_handle) else {
            return SQL_INVALID_HANDLE;
        };
        let Some((stmt, dbc)) = handles::get_stmt_and_dbc(handles::StmtId::from(stmt_id)) else {
            return SQL_INVALID_HANDLE;
        };
        // A disconnected connection has no live statement handles; the same
        // condition SQLDisconnect leaves behind after invalidating them.
        if !dbc.is_connected() {
            return SQL_INVALID_HANDLE;
        }
        stmt.diags().clear();
        if let Some(return_code) = need_data_gate(&stmt) {
            return return_code;
        }

        let mut result_set = stmt.lock_result();
        let Some(result_set) = result_set.as_mut() else {
            // A successful non-query execute leaves the statement in the
            // executed state without a result set: 24000. A never-executed or
            // prepared-not-executed statement is HY010.
            if stmt.row_count().is_some() {
                stmt.diags().set(
                    "24000",
                    0,
                    "Invalid cursor state: the statement has no result set",
                );
            } else {
                stmt.diags().set(
                    "HY010",
                    0,
                    "Function sequence error: the statement has no result set",
                );
            }
            return SQL_ERROR;
        };

        // The host does not advertise SQL_GD_BLOCK: a forward-only cursor with
        // a rowset larger than one cannot read a positioned row. The gate runs
        // after the executed-state checks but before the column and C-type
        // checks.
        let rowset_size =
            usize::try_from(stmt.effective_ard().header_snapshot().array_size).unwrap_or(1);
        if result_set.getdata_blocked(rowset_size) {
            // ADR 0010 decision 5: a forward-only block rowset is HY109 (the
            // reference's invalid cursor position); a scrollable block rowset
            // is HYC00 because SQL_GD_BLOCK stays unadvertised.
            if result_set.cursor_type == CursorType::Static {
                stmt.diags().set(
                    "HYC00",
                    0,
                    "Optional feature not implemented: SQLGetData is not valid for a scrollable block rowset",
                );
            } else {
                stmt.diags().set(
                    "HY109",
                    0,
                    "Invalid cursor position: SQLGetData is not valid for a block rowset",
                );
            }
            return SQL_ERROR;
        }

        // Resolve the descriptor-driven pseudo C targets. `SQL_ARD_TYPE` uses
        // the ARD record's concise type for column data; `SQL_APD_TYPE` selects
        // a parameter binding, so it is invalid here (HY003). An unset or
        // zero concise type is HY003; a column past the ARD count is 07009.
        let target_type = match target_type {
            SQL_APD_TYPE => {
                stmt.diags().set(
                    "HY003",
                    0,
                    "Invalid application buffer type: SQL_APD_TYPE is not a column target",
                );
                return SQL_ERROR;
            }
            SQL_ARD_TYPE => {
                let ard = stmt.effective_ard();
                let resolved = if column_number == 0 {
                    ard.bookmark_numeric(stmt.attributes().bookmark_mode(), SQL_DESC_CONCISE_TYPE)
                } else {
                    if usize::from(column_number) > ard.record_count() {
                        stmt.diags().set("07009", 0, "Invalid descriptor index");
                        return SQL_ERROR;
                    }
                    ard.record(column_number).and_then(|record| {
                        record.descriptor_numeric(Some(DescriptorKind::Ard), SQL_DESC_CONCISE_TYPE)
                    })
                };
                match resolved.and_then(|value| SQLSMALLINT::try_from(value).ok()) {
                    Some(0) | None => {
                        stmt.diags().set(
                            "HY003",
                            0,
                            "Invalid application buffer type: the ARD record has no concise type",
                        );
                        return SQL_ERROR;
                    }
                    Some(resolved) => resolved,
                }
            }
            other => other,
        };

        // SAFETY: the caller guarantees `target_value` is writable for the
        // target the driver selects and `length_or_indicator` is null or
        // writable, as documented on the export.
        unsafe {
            result_set.get_data(
                stmt.diags(),
                column_number,
                target_type,
                target_value,
                buffer_length,
                length_or_indicator,
            )
        }
    })
}

/// Report the number of columns in the statement's result set.
///
/// This is host-local: the count is the implementation row descriptor's record
/// count and no request is sent to the sidecar. A statement that has not
/// completed a successful execute, or whose cursor was closed, is
/// `SQL_ERROR`/`HY010`; a successful non-query execute reports 0.
#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn SQLNumResultCols(
    statement_handle: SQLHSTMT,
    column_count_ptr: *mut SQLSMALLINT,
) -> SQLRETURN {
    guard_with_handle(SQL_HANDLE_STMT, statement_handle, || {
        let Some(stmt_id) = handles::from_handle(statement_handle) else {
            return SQL_INVALID_HANDLE;
        };
        let Some(stmt) = handles::get_stmt(handles::StmtId::from(stmt_id)) else {
            return SQL_INVALID_HANDLE;
        };
        let Some(dbc) = handles::get_dbc(stmt.connection()) else {
            return SQL_INVALID_HANDLE;
        };
        // A disconnected connection has no live statement handles; the same
        // condition SQLDisconnect leaves behind after invalidating them.
        if !dbc.is_connected() {
            return SQL_INVALID_HANDLE;
        }
        stmt.diags().clear();

        let Some(count) = stmt.num_result_cols() else {
            stmt.diags().set(
                "HY010",
                0,
                "Function sequence error: the statement has not been executed",
            );
            return SQL_ERROR;
        };

        // The reference does not define a null ColumnCountPtr, and the Driver
        // Manager/SQL Server capture returns SQL_SUCCESS without writing, so a
        // null pointer is left untouched.
        if !column_count_ptr.is_null() {
            // SAFETY: the caller supplies a writable SQLSMALLINT output buffer.
            unsafe { *column_count_ptr = count };
        }
        SQL_SUCCESS
    })
}

/// Report one result column's name, concise type, size, decimal digits, and
/// nullability.
///
/// This is host-local: the values come from the statement's implementation row
/// descriptor and no request is sent to the sidecar. A statement that has not
/// completed a successful execute, or whose cursor was closed, is
/// `SQL_ERROR`/`HY010`; a successful non-query execute is `SQL_ERROR`/`07005`
/// (no result set); column 0 (bookmarks off) and numbers past the end are
/// `SQL_ERROR`/`07009`; a negative `BufferLength` is `SQL_ERROR`/`HY090`.
#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn SQLDescribeCol(
    statement_handle: SQLHSTMT,
    column_number: SQLUSMALLINT,
    column_name: *mut SQLCHAR,
    buffer_length: SQLSMALLINT,
    name_length_ptr: *mut SQLSMALLINT,
    data_type_ptr: *mut SQLSMALLINT,
    column_size_ptr: *mut SQLULEN,
    decimal_digits_ptr: *mut SQLSMALLINT,
    nullable_ptr: *mut SQLSMALLINT,
) -> SQLRETURN {
    guard_with_handle(SQL_HANDLE_STMT, statement_handle, || {
        // SAFETY: the caller guarantees `column_name` is writable for
        // `buffer_length` bytes and each non-null output pointer is writable.
        unsafe {
            describe_col(
                statement_handle,
                column_number,
                buffer_length,
                data_type_ptr,
                column_size_ptr,
                decimal_digits_ptr,
                nullable_ptr,
                // SAFETY: forwarded from the caller and checked above.
                |column| {
                    write_output_string(column_name, buffer_length, &column.name, name_length_ptr)
                },
            )
        }
    })
}

/// The wide form of [`SQLDescribeCol`]: `ColumnName` is UTF-16LE and
/// `BufferLength`/`NameLengthPtr` count `SQLWCHAR` units.
///
/// Every other argument and the validation order are the ANSI entrypoint's;
/// `ColumnSizePtr` remains a character count. Truncation is pair-safe and
/// returns `SQL_SUCCESS_WITH_INFO`/`01004`.
#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn SQLDescribeColW(
    statement_handle: SQLHSTMT,
    column_number: SQLUSMALLINT,
    column_name: *mut SQLWCHAR,
    buffer_length: SQLSMALLINT,
    name_length_ptr: *mut SQLSMALLINT,
    data_type_ptr: *mut SQLSMALLINT,
    column_size_ptr: *mut SQLULEN,
    decimal_digits_ptr: *mut SQLSMALLINT,
    nullable_ptr: *mut SQLSMALLINT,
) -> SQLRETURN {
    guard_with_handle(SQL_HANDLE_STMT, statement_handle, || {
        // SAFETY: the caller guarantees `column_name` is writable for
        // `buffer_length` units and each non-null output pointer is writable.
        unsafe {
            describe_col(
                statement_handle,
                column_number,
                buffer_length,
                data_type_ptr,
                column_size_ptr,
                decimal_digits_ptr,
                nullable_ptr,
                // SAFETY: forwarded from the caller and checked above.
                |column| {
                    write_wide_output_string(
                        column_name,
                        buffer_length,
                        &column.name,
                        name_length_ptr,
                    )
                },
            )
        }
    })
}

/// Shared implementation of the ANSI and wide `SQLDescribeCol` entrypoints.
///
/// Validates in the reference's order: handle and connection state
/// (`SQL_INVALID_HANDLE`), cleared diagnostics, prepared-or-executed state
/// (`HY010`), non-query (`07005`) before the column index, column 0 or past the
/// count (`07009`) before `BufferLength`, a negative `BufferLength` (`HY090`),
/// then the IRD record. `write_name` writes the name in the entrypoint's
/// encoding and units; a `SQL_SUCCESS_WITH_INFO` from it posts `01004`.
#[allow(clippy::too_many_arguments)]
unsafe fn describe_col(
    statement_handle: SQLHSTMT,
    column_number: SQLUSMALLINT,
    buffer_length: SQLSMALLINT,
    data_type_ptr: *mut SQLSMALLINT,
    column_size_ptr: *mut SQLULEN,
    decimal_digits_ptr: *mut SQLSMALLINT,
    nullable_ptr: *mut SQLSMALLINT,
    write_name: impl FnOnce(&Column) -> SQLRETURN,
) -> SQLRETURN {
    let Some(stmt_id) = handles::from_handle(statement_handle) else {
        return SQL_INVALID_HANDLE;
    };
    let Some(stmt) = handles::get_stmt(handles::StmtId::from(stmt_id)) else {
        return SQL_INVALID_HANDLE;
    };
    let Some(dbc) = handles::get_dbc(stmt.connection()) else {
        return SQL_INVALID_HANDLE;
    };
    // A disconnected connection has no live statement handles; the same
    // condition SQLDisconnect leaves behind after invalidating them.
    if !dbc.is_connected() {
        return SQL_INVALID_HANDLE;
    }
    stmt.diags().clear();

    let Some(count) = stmt.num_result_cols() else {
        stmt.diags().set(
            "HY010",
            0,
            "Function sequence error: the statement has not been executed",
        );
        return SQL_ERROR;
    };

    // A successful non-query execute has no result set; report that before the
    // descriptor-index check so a non-query is `07005`.
    if count == 0 {
        stmt.diags().set(
            "07005",
            0,
            "Prepared statement is not a cursor-specification",
        );
        return SQL_ERROR;
    }

    let count = SQLUSMALLINT::try_from(count).unwrap_or(SQLUSMALLINT::MAX);
    // Column 0 is the bookmark column (ADR 0010 decision 14). It is describeable
    // once the statement has a result set and is `07009` only while bookmarks
    // are off.
    let bookmark_mode = stmt.attributes().bookmark_mode();
    if column_number == 0 && bookmark_mode == BookmarkMode::Off {
        stmt.diags().set("07009", 0, "Invalid descriptor index");
        return SQL_ERROR;
    }
    if column_number > count {
        stmt.diags().set("07009", 0, "Invalid descriptor index");
        return SQL_ERROR;
    }

    if buffer_length < 0 {
        stmt.diags()
            .set("HY090", 0, "Invalid string or buffer length");
        return SQL_ERROR;
    }

    let record = if column_number == 0 {
        stmt.ird().bookmark_record(bookmark_mode)
    } else {
        let Some(record) = stmt.ird().record(column_number) else {
            stmt.diags().set("07009", 0, "Invalid descriptor index");
            return SQL_ERROR;
        };
        record
    };
    // The IRD's SQL_DESC_NULLABLE is the single source for the tri-state; the
    // readers do not derive it from the legacy bool.
    let nullability = record.nullability();
    let column = record.column;

    // The reference does not define null output pointers; guard each one so a
    // null is never dereferenced. A null `ColumnName` writes no name but still
    // receives the full `NameLengthPtr`.
    // SAFETY: the caller guarantees the name buffer is writable for
    // `buffer_length` units and each non-null output pointer is writable.
    let return_code = write_name(&column);

    if !data_type_ptr.is_null() {
        // The ODBC 2.x environment reports the 2.x datetime concise codes.
        let data_type = handles::get_env(dbc.env()).map_or_else(
            || narrow(column.type_code),
            |env| env.sql_type_for_app(narrow(column.type_code)),
        );
        // SAFETY: checked non-null above.
        unsafe { *data_type_ptr = data_type };
    }
    if !column_size_ptr.is_null() {
        // SAFETY: checked non-null above.
        unsafe {
            *column_size_ptr = SQLULEN::try_from(column.column_size).unwrap_or(SQLULEN::MAX);
        }
    }
    if !decimal_digits_ptr.is_null() {
        // SAFETY: checked non-null above.
        unsafe { *decimal_digits_ptr = narrow(column.decimal_digits) };
    }
    if !nullable_ptr.is_null() {
        // SAFETY: checked non-null above.
        unsafe { *nullable_ptr = nullability };
    }

    if return_code == SQL_SUCCESS_WITH_INFO {
        stmt.diags()
            .push("01004", 0, "String data, right truncated");
    }
    return_code
}

/// Narrow a wire `int32` metadata value to `SQLSMALLINT`, clamping rather than
/// wrapping values the descriptor can never hold.
fn narrow(value: i32) -> SQLSMALLINT {
    value.clamp(SQLSMALLINT::MIN as i32, SQLSMALLINT::MAX as i32) as SQLSMALLINT
}

/// Report one implementation-row-descriptor field, or the `SQL_DESC_COUNT`
/// header field.
///
/// This is host-local: the value comes from the statement's implementation row
/// descriptor and no request is sent to the sidecar. A statement that has not
/// completed a successful execute, or whose cursor was closed, is
/// `SQL_ERROR`/`HY010`. A successful non-query is `SQL_ERROR`/`07005` for every
/// field except `SQL_DESC_COUNT`, which reports 0 and succeeds. `SQL_DESC_COUNT`
/// ignores `ColumnNumber`; for other fields column 0 (bookmarks off) and numbers
/// past the result columns are `SQL_ERROR`/`07009`. An unknown field identifier
/// is `SQL_ERROR`/`HY091`, and a negative `BufferLength` on a character field
/// (including `SQL_NTS`, for which the reference defines no other outcome) is
/// `SQL_ERROR`/`HY090` (a numeric field ignores the character arguments). The
/// unused output pointer and length arguments are ignored.
#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn SQLColAttribute(
    statement_handle: SQLHSTMT,
    column_number: SQLUSMALLINT,
    field_identifier: SQLUSMALLINT,
    character_attribute: SQLPOINTER,
    buffer_length: SQLSMALLINT,
    string_length_ptr: *mut SQLSMALLINT,
    numeric_attribute_ptr: *mut SQLLEN,
) -> SQLRETURN {
    guard_with_handle(SQL_HANDLE_STMT, statement_handle, || {
        // SAFETY: the caller guarantees `character_attribute` is writable for
        // `buffer_length` bytes (or null) and each non-null output pointer is
        // writable.
        unsafe {
            col_attribute(
                statement_handle,
                column_number,
                field_identifier,
                character_attribute,
                buffer_length,
                string_length_ptr,
                numeric_attribute_ptr,
                false,
            )
        }
    })
}

/// The wide form of [`SQLColAttribute`]: `CharacterAttributePtr` is UTF-16LE
/// and `BufferLength`/`StringLengthPtr` count **bytes**, not `SQLWCHAR` units.
///
/// `BufferLength` is the byte size of the character buffer and must be even;
/// an odd or negative value on a character field is `SQL_ERROR`/`HY090`. A
/// numeric field (including `SQL_DESC_COUNT`) ignores the character arguments
/// entirely. The validation order and the remaining behavior are the ANSI
/// entrypoint's; truncation is pair-safe and returns
/// `SQL_SUCCESS_WITH_INFO`/`01004`. `"customer_id"` reports a 22-byte length.
#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn SQLColAttributeW(
    statement_handle: SQLHSTMT,
    column_number: SQLUSMALLINT,
    field_identifier: SQLUSMALLINT,
    character_attribute: SQLPOINTER,
    buffer_length: SQLSMALLINT,
    string_length_ptr: *mut SQLSMALLINT,
    numeric_attribute_ptr: *mut SQLLEN,
) -> SQLRETURN {
    guard_with_handle(SQL_HANDLE_STMT, statement_handle, || {
        // SAFETY: the caller guarantees `character_attribute` is writable for
        // `buffer_length` bytes (or null) and each non-null output pointer is
        // writable.
        unsafe {
            col_attribute(
                statement_handle,
                column_number,
                field_identifier,
                character_attribute,
                buffer_length,
                string_length_ptr,
                numeric_attribute_ptr,
                true,
            )
        }
    })
}

/// Shared implementation of the ANSI and wide `SQLColAttribute` entrypoints.
///
/// Validates in the reference's order: handle and connection state
/// (`SQL_INVALID_HANDLE`), cleared diagnostics, prepared-or-executed state
/// (`HY010`), the `SQL_DESC_COUNT` header field, non-query (`07005`) before the
/// column index, column 0 or past the count (`07009`), an unknown field
/// (`HY091`), then the buffer length (`HY090`) and the output. Both forms
/// ignore the character arguments for a numeric field. The ANSI form counts
/// character bytes and rejects a negative `BufferLength` only for a character
/// field; the wide form writes UTF-16LE, counts bytes, and also rejects an odd
/// `BufferLength` for a character field. A `SQL_SUCCESS_WITH_INFO` output posts
/// `01004`.
#[allow(clippy::too_many_arguments)]
unsafe fn col_attribute(
    statement_handle: SQLHSTMT,
    column_number: SQLUSMALLINT,
    field_identifier: SQLUSMALLINT,
    character_attribute: SQLPOINTER,
    buffer_length: SQLSMALLINT,
    string_length_ptr: *mut SQLSMALLINT,
    numeric_attribute_ptr: *mut SQLLEN,
    wide: bool,
) -> SQLRETURN {
    let Some(stmt_id) = handles::from_handle(statement_handle) else {
        return SQL_INVALID_HANDLE;
    };
    let Some(stmt) = handles::get_stmt(handles::StmtId::from(stmt_id)) else {
        return SQL_INVALID_HANDLE;
    };
    let Some(dbc) = handles::get_dbc(stmt.connection()) else {
        return SQL_INVALID_HANDLE;
    };
    // A disconnected connection has no live statement handles; the same
    // condition SQLDisconnect leaves behind after invalidating them.
    if !dbc.is_connected() {
        return SQL_INVALID_HANDLE;
    }
    stmt.diags().clear();

    let Some(count) = stmt.num_result_cols() else {
        stmt.diags().set(
            "HY010",
            0,
            "Function sequence error: the statement has not been executed",
        );
        return SQL_ERROR;
    };

    // SQL_DESC_COUNT is the IRD header field. It ignores ColumnNumber, and
    // a successful non-query reports 0 rather than `07005`.
    if field_identifier == SQL_DESC_COUNT {
        if !numeric_attribute_ptr.is_null() {
            // SAFETY: checked non-null above.
            unsafe { *numeric_attribute_ptr = SQLLEN::from(count) };
        }
        return SQL_SUCCESS;
    }

    // A successful non-query execute has no result set; report that before
    // the descriptor-index check so a non-query is `07005`.
    if count == 0 {
        stmt.diags().set(
            "07005",
            0,
            "Prepared statement is not a cursor-specification",
        );
        return SQL_ERROR;
    }

    let count = SQLUSMALLINT::try_from(count).unwrap_or(SQLUSMALLINT::MAX);
    // Column 0 is the bookmark column (ADR 0010 decision 14); it is `07009`
    // only while bookmarks are off.
    let bookmark_mode = stmt.attributes().bookmark_mode();
    if column_number == 0 && bookmark_mode == BookmarkMode::Off {
        stmt.diags().set("07009", 0, "Invalid descriptor index");
        return SQL_ERROR;
    }
    if column_number > count {
        stmt.diags().set("07009", 0, "Invalid descriptor index");
        return SQL_ERROR;
    }

    let record = if column_number == 0 {
        stmt.ird().bookmark_record(bookmark_mode)
    } else {
        let Some(record) = stmt.ird().record(column_number) else {
            stmt.diags().set("07009", 0, "Invalid descriptor index");
            return SQL_ERROR;
        };
        record
    };

    let numeric = record.numeric_attribute(field_identifier).map(|value| {
        // The ODBC 2.x environment reports the 2.x datetime concise code.
        if field_identifier == SQL_DESC_CONCISE_TYPE
            && let Ok(sql_type) = SQLSMALLINT::try_from(value)
        {
            let mapped =
                handles::get_env(dbc.env()).map_or(sql_type, |env| env.sql_type_for_app(sql_type));
            return SQLLEN::from(mapped);
        }
        value
    });
    let character = if numeric.is_none() {
        record.character_attribute(field_identifier)
    } else {
        None
    };
    if numeric.is_none() && character.is_none() {
        stmt.diags()
            .set("HY091", 0, "Invalid descriptor field identifier");
        return SQL_ERROR;
    }

    // A numeric field ignores the character arguments, including the
    // BufferLength. A character field's byte length must be non-negative and,
    // for the wide form, even.
    if numeric.is_none() && (buffer_length < 0 || (wide && buffer_length % 2 != 0)) {
        stmt.diags()
            .set("HY090", 0, "Invalid string or buffer length");
        return SQL_ERROR;
    }

    // Numeric fields use NumericAttributePtr and ignore the character
    // output; character fields use CharacterAttributePtr/BufferLength and
    // ignore the numeric output.
    if let Some(value) = numeric {
        if !numeric_attribute_ptr.is_null() {
            // SAFETY: checked non-null above.
            unsafe { *numeric_attribute_ptr = value };
        }
        return SQL_SUCCESS;
    }

    // SAFETY: the caller guarantees `character_attribute` is writable for
    // `buffer_length` bytes (or null) and `string_length_ptr` is null or
    // writable. A null `CharacterAttributePtr` writes no text but still
    // receives the full length.
    let return_code = unsafe {
        if wide {
            write_wide_output_string_bytes(
                character_attribute.cast::<SQLWCHAR>(),
                buffer_length,
                character.as_deref().unwrap_or_default(),
                string_length_ptr,
            )
        } else {
            write_output_string(
                character_attribute.cast::<SQLCHAR>(),
                buffer_length,
                character.as_deref().unwrap_or_default(),
                string_length_ptr,
            )
        }
    };
    if return_code == SQL_SUCCESS_WITH_INFO {
        stmt.diags()
            .push("01004", 0, "String data, right truncated");
    }
    return_code
}

/// Report the row count cached by the last execute.
///
/// This is host-local: the count is fixed when the result is installed and no
/// request is sent to the sidecar. The cached count is the reply's
/// `affected_rows` when present (an explicit `0` after `SQL_NO_DATA`); when the
/// reply instead marks the count unavailable (`affected_rows_unavailable`), it
/// is `-1`; otherwise it is `-1` for a non-empty result page or a direct
/// non-query, and `0` for an empty initial page or a prepared non-query. A
/// statement that has not completed a successful execute, or whose cursor was
/// closed, is `SQL_ERROR`/`HY010`.
#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn SQLRowCount(
    statement_handle: SQLHSTMT,
    row_count_ptr: *mut SQLLEN,
) -> SQLRETURN {
    guard_with_handle(SQL_HANDLE_STMT, statement_handle, || {
        let Some(stmt_id) = handles::from_handle(statement_handle) else {
            return SQL_INVALID_HANDLE;
        };
        let Some(stmt) = handles::get_stmt(handles::StmtId::from(stmt_id)) else {
            return SQL_INVALID_HANDLE;
        };
        let Some(dbc) = handles::get_dbc(stmt.connection()) else {
            return SQL_INVALID_HANDLE;
        };
        // A disconnected connection has no live statement handles; the same
        // condition SQLDisconnect leaves behind after invalidating them.
        if !dbc.is_connected() {
            return SQL_INVALID_HANDLE;
        }
        stmt.diags().clear();

        let Some(row_count) = stmt.row_count() else {
            stmt.diags().set(
                "HY010",
                0,
                "Function sequence error: the statement has not been executed",
            );
            return SQL_ERROR;
        };

        // The reference does not define a null RowCountPtr; guard it rather
        // than dereferencing it.
        if stmt.row_count_no_data() {
            // `SQLMoreResults` positioned on a zero-row searched DML: the
            // reference requires SQL_NO_DATA and posts no diagnostic.
            if !row_count_ptr.is_null() {
                // SAFETY: the caller supplies a writable SQLLEN output buffer.
                unsafe { *row_count_ptr = 0 };
            }
            stmt.diags().record_return(SQL_NO_DATA);
            return SQL_NO_DATA;
        }
        if !row_count_ptr.is_null() {
            // SAFETY: the caller supplies a writable SQLLEN output buffer.
            unsafe { *row_count_ptr = row_count };
        }
        SQL_SUCCESS
    })
}

/// Return information about the SQL data types the driver supports.
///
/// Shared by `SQLGetTypeInfo` (ANSI) and `SQLGetTypeInfoW`: the two signatures
/// are identical because the only argument is `DataType`, so the width changes
/// nothing. This is host-local: the driver builds its basic-type catalog
/// result set and sends nothing to the sidecar. `SQL_ALL_TYPES` returns every
/// basic type, one of the seven supported type codes returns that type's row,
/// and a valid ODBC SQL type the driver does not support returns the same 19
/// columns with no rows. Any other value is `SQL_ERROR`/`HY004`. An open
/// cursor is `SQL_ERROR`/`24000` before any state change, and a stale handle
/// or disconnected connection is `SQL_INVALID_HANDLE`. A successful call
/// replaces the statement's result and clears any prepared state, so a
/// following `SQLExecute` is `SQL_ERROR`/`HY010`. The catalog is read through
/// `SQLFetch`/`SQLGetData`/`SQLNumResultCols`/`SQLDescribeCol`/`SQLColAttribute`
/// like any other result set.
fn get_type_info(statement_handle: SQLHSTMT, data_type: SQLSMALLINT) -> SQLRETURN {
    let Some(stmt_id) = handles::from_handle(statement_handle) else {
        return SQL_INVALID_HANDLE;
    };
    let Some(stmt) = handles::get_stmt(handles::StmtId::from(stmt_id)) else {
        return SQL_INVALID_HANDLE;
    };
    let Some(dbc) = handles::get_dbc(stmt.connection()) else {
        return SQL_INVALID_HANDLE;
    };
    // A disconnected connection has no live statement handles; the same
    // condition SQLDisconnect leaves behind after invalidating them.
    if !dbc.is_connected() {
        return SQL_INVALID_HANDLE;
    }
    stmt.diags().clear();

    // The reference does not permit opening a catalog cursor over an open
    // one; the check comes before any state change.
    if stmt.ensure_no_open_cursor() != SQL_SUCCESS {
        return SQL_ERROR;
    }

    // An invalid DataType leaves the statement unchanged; a valid one
    // replaces the query state below.
    let catalog = match type_info::get_type_info(data_type) {
        Ok(catalog) => catalog,
        Err(type_info::TypeInfoError::InvalidType(_)) => {
            stmt.diags()
                .set("HY004", 0, format!("Invalid SQL data type: {data_type}"));
            return SQL_ERROR;
        }
    };

    // A catalog call replaces the prepared query and execution state. The
    // IRD is materialized from the catalog columns so the metadata
    // functions read them like any other result.
    stmt.reset_execution();
    stmt.clear_prepared();
    // The row count is fixed when the result is installed: an empty initial
    // page is a zero-row result set, and a non-empty one reports "not
    // available".
    let row_count = if catalog.page.rows.is_empty() && !catalog.page.has_more {
        0
    } else {
        handles::UNKNOWN_ROW_COUNT
    };
    let Some(env) = handles::get_env(dbc.env()) else {
        stmt.diags()
            .set("08001", 0, "The environment is not available");
        return SQL_ERROR;
    };
    let cursor_type = if env.capabilities().supports_static_cursor
        && stmt.attributes().cursor_type() == CursorType::Static
    {
        CursorType::Static
    } else {
        CursorType::ForwardOnly
    };
    let columns = catalog.result.columns.clone();
    match ResultSet::with_cursor(
        catalog.result,
        catalog.page,
        stmt.attributes().max_rows(),
        cursor_type,
    ) {
        Ok(mut result_set) => {
            // The catalog was built in the host; a static cursor serves it from
            // the buffered page and never requests a sidecar snapshot.
            result_set.host_local = true;
            result_set.bookmark_mode = stmt.attributes().bookmark_mode();
            // The catalog is built host-side with known nullability.
            let installed = stmt.ird().materialize(&columns);
            debug_assert!(installed);
            stmt.attributes()
                .substitute_for_open_cursor_with_capability(
                    cursor_type == CursorType::Static && stmt.supports_set_pos(),
                );
            *stmt.lock_result() = Some(result_set);
            stmt.mark_executed(row_count);
            SQL_SUCCESS
        }
        Err(error) => {
            stmt.diags().set(
                "HY000",
                0,
                format!("Malformed static cursor page: {}", error.message),
            );
            SQL_ERROR
        }
    }
}

/// Return information about the SQL data types the driver supports.
///
/// See [`get_type_info`] for the behavior.
#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn SQLGetTypeInfo(
    statement_handle: SQLHSTMT,
    data_type: SQLSMALLINT,
) -> SQLRETURN {
    guard_with_handle(SQL_HANDLE_STMT, statement_handle, || {
        get_type_info(statement_handle, data_type)
    })
}

/// Return information about the SQL data types the driver supports.
///
/// The wide form has the same `(SQLHSTMT, SQLSMALLINT)` signature as the ANSI
/// form: there is no `SQLWCHAR` argument, and it installs the identical
/// 19-column catalog. Unicode access to the text is a `SQL_C_WCHAR` target in
/// `SQLGetData`/`SQLBindCol`. See [`get_type_info`] for the behavior.
#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn SQLGetTypeInfoW(
    statement_handle: SQLHSTMT,
    data_type: SQLSMALLINT,
) -> SQLRETURN {
    guard_with_handle(SQL_HANDLE_STMT, statement_handle, || {
        get_type_info(statement_handle, data_type)
    })
}

/// Read one catalog filter argument.
///
/// A null pointer is the unconstrained (null) filter, distinct from a valid
/// zero-length filter. `SQL_NTS` and non-negative lengths are read in the
/// active code page; any other negative length is an invalid buffer length.
///
/// # Safety
///
/// The caller guarantees a non-null `pointer` is readable for `length` bytes,
/// or NUL-terminated when `length` is `SQL_NTS`.
unsafe fn read_filter(pointer: *const SQLCHAR, length: SQLSMALLINT) -> Result<Option<String>, ()> {
    if pointer.is_null() {
        return Ok(None);
    }
    // SAFETY: forwarded from the caller.
    unsafe { read_string(pointer, SQLINTEGER::from(length)) }
        .map(Some)
        .map_err(|_| ())
}

/// Read one wide catalog filter argument.
///
/// A null pointer is the unconstrained (null) filter and its length is
/// ignored, distinct from a valid zero-length filter. `SQL_NTS` and
/// non-negative lengths read that many `SQLWCHAR` units; any other negative
/// length is an invalid buffer length.
///
/// # Safety
///
/// The caller guarantees a non-null `pointer` is readable for `length` units,
/// or NUL-terminated when `length` is `SQL_NTS`.
unsafe fn read_wide_filter(
    pointer: *const SQLWCHAR,
    length: SQLSMALLINT,
) -> Result<Option<String>, ()> {
    if pointer.is_null() {
        return Ok(None);
    }
    // SAFETY: forwarded from the caller.
    unsafe { read_wide_string(pointer, SQLINTEGER::from(length)) }
        .map(Some)
        .map_err(|_| ())
}

/// Return the tables in the data source that match the four catalog filters.
///
/// Shared by `SQLTables` (ANSI) and `SQLTablesW`: `wide` selects the
/// `SQLWCHAR`-unit reader, while the rest of the behavior is identical.
///
/// This is sidecar-backed: the host forwards the filters verbatim in a
/// `get_tables` request and installs the returned `Result`/first `Page` like a
/// query execution, so `SQLFetch`/`SQLGetData`/`SQLNumResultCols`/
/// `SQLDescribeCol`/`SQLColAttribute` read it as usual. A null filter pointer is
/// the unconstrained filter; a non-null filter carries its text (including a
/// zero-length string), and a negative length other than `SQL_NTS` is
/// `SQL_ERROR`/`HY090`. An open cursor is `SQL_ERROR`/`24000` before any state
/// change, and a successful call clears the statement's prepared state. A stale
/// handle or disconnected connection is `SQL_INVALID_HANDLE`; a sidecar
/// rejection is mapped from the operation reply; an unexpected response is
/// `HY000`; and a transport failure is `08S01` with the sidecar shut down.
///
/// # Safety
///
/// Each non-null filter pointer must be readable for its length (ANSI bytes or
/// wide units), or NUL-terminated when its length is `SQL_NTS`.
unsafe fn tables(
    statement_handle: SQLHSTMT,
    filters: [(*const std::ffi::c_void, SQLSMALLINT); 4],
    wide: bool,
) -> SQLRETURN {
    let Some(stmt_id) = handles::from_handle(statement_handle) else {
        return SQL_INVALID_HANDLE;
    };
    let Some(stmt) = handles::get_stmt(handles::StmtId::from(stmt_id)) else {
        return SQL_INVALID_HANDLE;
    };
    let Some(dbc) = handles::get_dbc(stmt.connection()) else {
        return SQL_INVALID_HANDLE;
    };
    // A disconnected connection has no live statement handles; the same
    // condition SQLDisconnect leaves behind after invalidating them.
    if !dbc.is_connected() {
        return SQL_INVALID_HANDLE;
    }
    stmt.diags().clear();

    // The reference does not permit opening a catalog cursor over an open
    // one; the check comes before any state change.
    if stmt.ensure_no_open_cursor() != SQL_SUCCESS {
        return SQL_ERROR;
    }

    let [
        (catalog_name, name_length1),
        (schema_name, name_length2),
        (table_name, name_length3),
        (table_type, name_length4),
    ] = filters;

    // SAFETY: the caller guarantees each non-null buffer is readable for
    // its length, or NUL-terminated for SQL_NTS.
    let read = if wide {
        // SAFETY: each non-null buffer is readable for its length, or
        // NUL-terminated for SQL_NTS.
        unsafe {
            (
                read_wide_filter(catalog_name.cast::<SQLWCHAR>(), name_length1),
                read_wide_filter(schema_name.cast::<SQLWCHAR>(), name_length2),
                read_wide_filter(table_name.cast::<SQLWCHAR>(), name_length3),
                read_wide_filter(table_type.cast::<SQLWCHAR>(), name_length4),
            )
        }
    } else {
        // SAFETY: each non-null buffer is readable for its length, or
        // NUL-terminated for SQL_NTS.
        unsafe {
            (
                read_filter(catalog_name.cast::<SQLCHAR>(), name_length1),
                read_filter(schema_name.cast::<SQLCHAR>(), name_length2),
                read_filter(table_name.cast::<SQLCHAR>(), name_length3),
                read_filter(table_type.cast::<SQLCHAR>(), name_length4),
            )
        }
    };
    let filters = match read {
        (Ok(catalog), Ok(schema), Ok(table), Ok(table_type)) => handles::TableFilters {
            catalog,
            schema,
            table,
            table_type,
        },
        _ => {
            stmt.diags()
                .set("HY090", 0, "Invalid string or buffer length");
            return SQL_ERROR;
        }
    };

    let Some(env) = handles::get_env(dbc.env()) else {
        stmt.diags()
            .set("08001", 0, "The environment is not available");
        return SQL_ERROR;
    };

    // A catalog call replaces the statement's query and result state. A
    // request failure leaves the statement idle; a validation failure
    // leaves the previous state unchanged.
    stmt.begin_catalog_call();

    match env.request_with_refresh(
        &dbc,
        |connection_id| {
            request::Body::GetTables(filters.request(
                connection_id,
                WireStmtId::from(stmt_id).get(),
                stmt.page_rows(),
                HOST_PAGE_BYTES,
            ))
        },
        dbc.attributes().connection_timeout(),
    ) {
        Ok(response::Body::Operation(operation)) if operation_succeeded(&operation) => {
            install_catalog_reply(&stmt, &env, operation, "get_tables")
        }
        Ok(response::Body::Operation(operation)) => handle_statement_operation(&stmt, &operation),
        Ok(_) => {
            stmt.diags().set(
                "HY000",
                0,
                "The sidecar returned an unexpected response to get_tables",
            );
            SQL_ERROR
        }
        Err(error) => handle_request_failure(
            stmt.diags(),
            &env,
            &error,
            "HYT01",
            "08S01",
            "Sidecar communication failed",
        ),
    }
}

/// Return the tables in the data source that match the four ANSI filters.
///
/// The four name pointers are `SQLCHAR *` and `NameLength1..4` count bytes in
/// the active code page. See [`tables`] for the shared behavior.
#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn SQLTables(
    statement_handle: SQLHSTMT,
    catalog_name: *mut SQLCHAR,
    name_length1: SQLSMALLINT,
    schema_name: *mut SQLCHAR,
    name_length2: SQLSMALLINT,
    table_name: *mut SQLCHAR,
    name_length3: SQLSMALLINT,
    table_type: *mut SQLCHAR,
    name_length4: SQLSMALLINT,
) -> SQLRETURN {
    guard_with_handle(SQL_HANDLE_STMT, statement_handle, || {
        // SAFETY: forwarded from the caller.
        unsafe {
            tables(
                statement_handle,
                [
                    (catalog_name.cast(), name_length1),
                    (schema_name.cast(), name_length2),
                    (table_name.cast(), name_length3),
                    (table_type.cast(), name_length4),
                ],
                false,
            )
        }
    })
}

/// Return the tables in the data source that match the four wide filters.
///
/// The four name pointers are `SQLWCHAR *` (UTF-16LE) and `NameLength1..4`
/// count `SQLWCHAR` units, not bytes. See [`tables`] for the shared behavior.
#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn SQLTablesW(
    statement_handle: SQLHSTMT,
    catalog_name: *mut SQLWCHAR,
    name_length1: SQLSMALLINT,
    schema_name: *mut SQLWCHAR,
    name_length2: SQLSMALLINT,
    table_name: *mut SQLWCHAR,
    name_length3: SQLSMALLINT,
    table_type: *mut SQLWCHAR,
    name_length4: SQLSMALLINT,
) -> SQLRETURN {
    guard_with_handle(SQL_HANDLE_STMT, statement_handle, || {
        // SAFETY: forwarded from the caller.
        unsafe {
            tables(
                statement_handle,
                [
                    (catalog_name.cast(), name_length1),
                    (schema_name.cast(), name_length2),
                    (table_name.cast(), name_length3),
                    (table_type.cast(), name_length4),
                ],
                true,
            )
        }
    })
}

/// Return the columns in the data source that match the four catalog filters.
///
/// Shared by `SQLColumns` (ANSI) and `SQLColumnsW`: `wide` selects the
/// `SQLWCHAR`-unit reader, while the rest of the behavior is identical.
///
/// This is sidecar-backed: the host forwards the filters verbatim in a
/// `get_columns` request and installs the returned `Result`/first `Page` like a
/// query execution, so `SQLFetch`/`SQLGetData`/`SQLNumResultCols`/
/// `SQLDescribeCol`/`SQLColAttribute` read it as usual. A null filter pointer is
/// the unconstrained filter; a non-null filter carries its text (including a
/// zero-length string), and a negative length other than `SQL_NTS` is
/// `SQL_ERROR`/`HY090`. An open cursor is `SQL_ERROR`/`24000` before any state
/// change, and a successful call clears the statement's prepared state. A stale
/// handle or disconnected connection is `SQL_INVALID_HANDLE`; a sidecar
/// rejection is mapped from the operation reply; an unexpected response is
/// `HY000`; and a transport failure is `08S01` with the sidecar shut down.
///
/// # Safety
///
/// Each non-null filter pointer must be readable for its length (ANSI bytes or
/// wide units), or NUL-terminated when its length is `SQL_NTS`.
unsafe fn columns(
    statement_handle: SQLHSTMT,
    filters: [(*const std::ffi::c_void, SQLSMALLINT); 4],
    wide: bool,
) -> SQLRETURN {
    let Some(stmt_id) = handles::from_handle(statement_handle) else {
        return SQL_INVALID_HANDLE;
    };
    let Some(stmt) = handles::get_stmt(handles::StmtId::from(stmt_id)) else {
        return SQL_INVALID_HANDLE;
    };
    let Some(dbc) = handles::get_dbc(stmt.connection()) else {
        return SQL_INVALID_HANDLE;
    };
    // A disconnected connection has no live statement handles; the same
    // condition SQLDisconnect leaves behind after invalidating them.
    if !dbc.is_connected() {
        return SQL_INVALID_HANDLE;
    }
    stmt.diags().clear();

    // The reference does not permit opening a catalog cursor over an open
    // one; the check comes before any state change.
    if stmt.ensure_no_open_cursor() != SQL_SUCCESS {
        return SQL_ERROR;
    }

    let [
        (catalog_name, name_length1),
        (schema_name, name_length2),
        (table_name, name_length3),
        (column_name, name_length4),
    ] = filters;

    // SAFETY: the caller guarantees each non-null buffer is readable for
    // its length, or NUL-terminated for SQL_NTS.
    let read = if wide {
        // SAFETY: each non-null buffer is readable for its length, or
        // NUL-terminated for SQL_NTS.
        unsafe {
            (
                read_wide_filter(catalog_name.cast::<SQLWCHAR>(), name_length1),
                read_wide_filter(schema_name.cast::<SQLWCHAR>(), name_length2),
                read_wide_filter(table_name.cast::<SQLWCHAR>(), name_length3),
                read_wide_filter(column_name.cast::<SQLWCHAR>(), name_length4),
            )
        }
    } else {
        // SAFETY: each non-null buffer is readable for its length, or
        // NUL-terminated for SQL_NTS.
        unsafe {
            (
                read_filter(catalog_name.cast::<SQLCHAR>(), name_length1),
                read_filter(schema_name.cast::<SQLCHAR>(), name_length2),
                read_filter(table_name.cast::<SQLCHAR>(), name_length3),
                read_filter(column_name.cast::<SQLCHAR>(), name_length4),
            )
        }
    };
    let filters = match read {
        (Ok(catalog), Ok(schema), Ok(table), Ok(column)) => handles::ColumnFilters {
            catalog,
            schema,
            table,
            column,
        },
        _ => {
            stmt.diags()
                .set("HY090", 0, "Invalid string or buffer length");
            return SQL_ERROR;
        }
    };

    let Some(env) = handles::get_env(dbc.env()) else {
        stmt.diags()
            .set("08001", 0, "The environment is not available");
        return SQL_ERROR;
    };

    // A catalog call replaces the statement's query and result state. A
    // request failure leaves the statement idle; a validation failure
    // leaves the previous state unchanged.
    stmt.begin_catalog_call();

    match env.request_with_refresh(
        &dbc,
        |connection_id| {
            request::Body::GetColumns(filters.request(
                connection_id,
                WireStmtId::from(stmt_id).get(),
                stmt.page_rows(),
                HOST_PAGE_BYTES,
            ))
        },
        dbc.attributes().connection_timeout(),
    ) {
        Ok(response::Body::Operation(operation)) if operation_succeeded(&operation) => {
            install_catalog_reply(&stmt, &env, operation, "get_columns")
        }
        Ok(response::Body::Operation(operation)) => handle_statement_operation(&stmt, &operation),
        Ok(_) => {
            stmt.diags().set(
                "HY000",
                0,
                "The sidecar returned an unexpected response to get_columns",
            );
            SQL_ERROR
        }
        Err(error) => handle_request_failure(
            stmt.diags(),
            &env,
            &error,
            "HYT01",
            "08S01",
            "Sidecar communication failed",
        ),
    }
}

/// Return the columns in the data source that match the four ANSI filters.
///
/// The four name pointers are `SQLCHAR *` and `NameLength1..4` count bytes in
/// the active code page. `CatalogName` is a literal value; the other three are
/// string search patterns. See [`columns`] for the shared behavior.
#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn SQLColumns(
    statement_handle: SQLHSTMT,
    catalog_name: *mut SQLCHAR,
    name_length1: SQLSMALLINT,
    schema_name: *mut SQLCHAR,
    name_length2: SQLSMALLINT,
    table_name: *mut SQLCHAR,
    name_length3: SQLSMALLINT,
    column_name: *mut SQLCHAR,
    name_length4: SQLSMALLINT,
) -> SQLRETURN {
    guard_with_handle(SQL_HANDLE_STMT, statement_handle, || {
        // SAFETY: forwarded from the caller.
        unsafe {
            columns(
                statement_handle,
                [
                    (catalog_name.cast(), name_length1),
                    (schema_name.cast(), name_length2),
                    (table_name.cast(), name_length3),
                    (column_name.cast(), name_length4),
                ],
                false,
            )
        }
    })
}

/// Return the columns in the data source that match the four wide filters.
///
/// The four name pointers are `SQLWCHAR *` (UTF-16LE) and `NameLength1..4`
/// count `SQLWCHAR` units, not bytes. `CatalogName` is a literal value; the
/// other three are string search patterns. See [`columns`] for the shared
/// behavior.
#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn SQLColumnsW(
    statement_handle: SQLHSTMT,
    catalog_name: *mut SQLWCHAR,
    name_length1: SQLSMALLINT,
    schema_name: *mut SQLWCHAR,
    name_length2: SQLSMALLINT,
    table_name: *mut SQLWCHAR,
    name_length3: SQLSMALLINT,
    column_name: *mut SQLWCHAR,
    name_length4: SQLSMALLINT,
) -> SQLRETURN {
    guard_with_handle(SQL_HANDLE_STMT, statement_handle, || {
        // SAFETY: forwarded from the caller.
        unsafe {
            columns(
                statement_handle,
                [
                    (catalog_name.cast(), name_length1),
                    (schema_name.cast(), name_length2),
                    (table_name.cast(), name_length3),
                    (column_name.cast(), name_length4),
                ],
                true,
            )
        }
    })
}

/// Return the primary-key columns of one table.
///
/// Shared by `SQLPrimaryKeys` (ANSI) and `SQLPrimaryKeysW`: `wide` selects the
/// `SQLWCHAR`-unit reader, while the rest of the behavior is identical.
///
/// This is sidecar-backed: the host forwards the three filters verbatim in a
/// `get_primary_keys` request and installs the returned `Result`/first `Page`
/// like a query execution, so `SQLFetch`/`SQLGetData`/`SQLNumResultCols`/
/// `SQLDescribeCol`/`SQLColAttribute` read it as usual. `CatalogName` and
/// `SchemaName` are literal values whose null pointer is unconstrained;
/// `TableName` is required, so a null pointer is `SQL_ERROR`/`HY009`. A
/// non-null filter carries its text (including a zero-length string), and a
/// negative length other than `SQL_NTS` is `SQL_ERROR`/`HY090`. An open cursor
/// is `SQL_ERROR`/`24000` before any state change, and a successful call
/// clears the statement's prepared state. A stale handle or disconnected
/// connection is `SQL_INVALID_HANDLE`; a sidecar rejection is mapped from the
/// operation reply; an unexpected response is `HY000`; and a transport failure
/// is `08S01` with the sidecar shut down.
///
/// # Safety
///
/// Each non-null filter pointer must be readable for its length (ANSI bytes or
/// wide units), or NUL-terminated when its length is `SQL_NTS`.
unsafe fn primary_keys(
    statement_handle: SQLHSTMT,
    filters: [(*const std::ffi::c_void, SQLSMALLINT); 3],
    wide: bool,
) -> SQLRETURN {
    let Some(stmt_id) = handles::from_handle(statement_handle) else {
        return SQL_INVALID_HANDLE;
    };
    let Some(stmt) = handles::get_stmt(handles::StmtId::from(stmt_id)) else {
        return SQL_INVALID_HANDLE;
    };
    let Some(dbc) = handles::get_dbc(stmt.connection()) else {
        return SQL_INVALID_HANDLE;
    };
    // A disconnected connection has no live statement handles; the same
    // condition SQLDisconnect leaves behind after invalidating them.
    if !dbc.is_connected() {
        return SQL_INVALID_HANDLE;
    }
    stmt.diags().clear();

    // The reference does not permit opening a catalog cursor over an open
    // one; the check comes before any state change.
    if stmt.ensure_no_open_cursor() != SQL_SUCCESS {
        return SQL_ERROR;
    }

    let [
        (catalog_name, name_length1),
        (schema_name, name_length2),
        (table_name, name_length3),
    ] = filters;

    // Read the filters left to right. The catalog and schema null pointers
    // are unconstrained; a negative length other than SQL_NTS is invalid.
    // SAFETY: the caller guarantees each non-null buffer is readable for
    // its length, or NUL-terminated for SQL_NTS.
    let catalog = if wide {
        // SAFETY: a non-null buffer is readable for its length, or
        // NUL-terminated for SQL_NTS.
        unsafe { read_wide_filter(catalog_name.cast::<SQLWCHAR>(), name_length1) }
    } else {
        // SAFETY: a non-null buffer is readable for its length, or
        // NUL-terminated for SQL_NTS.
        unsafe { read_filter(catalog_name.cast::<SQLCHAR>(), name_length1) }
    };
    let catalog = match catalog {
        Ok(catalog) => catalog,
        Err(()) => {
            stmt.diags()
                .set("HY090", 0, "Invalid string or buffer length");
            return SQL_ERROR;
        }
    };
    let schema = if wide {
        // SAFETY: a non-null buffer is readable for its length, or
        // NUL-terminated for SQL_NTS.
        unsafe { read_wide_filter(schema_name.cast::<SQLWCHAR>(), name_length2) }
    } else {
        // SAFETY: a non-null buffer is readable for its length, or
        // NUL-terminated for SQL_NTS.
        unsafe { read_filter(schema_name.cast::<SQLCHAR>(), name_length2) }
    };
    let schema = match schema {
        Ok(schema) => schema,
        Err(()) => {
            stmt.diags()
                .set("HY090", 0, "Invalid string or buffer length");
            return SQL_ERROR;
        }
    };
    // The reference makes TableName a required argument: a null pointer is
    // HY009, distinct from a valid zero-length name. The check precedes
    // reading its length.
    if table_name.is_null() {
        stmt.diags().set(
            "HY009",
            0,
            "Invalid use of null pointer: TableName is required",
        );
        return SQL_ERROR;
    }
    let table = if wide {
        // SAFETY: the non-null buffer is readable for its length, or
        // NUL-terminated for SQL_NTS.
        unsafe { read_wide_filter(table_name.cast::<SQLWCHAR>(), name_length3) }
    } else {
        // SAFETY: the non-null buffer is readable for its length, or
        // NUL-terminated for SQL_NTS.
        unsafe { read_filter(table_name.cast::<SQLCHAR>(), name_length3) }
    };
    let table = match table {
        Ok(Some(table)) => table,
        // A non-null pointer only fails here on an invalid length.
        _ => {
            stmt.diags()
                .set("HY090", 0, "Invalid string or buffer length");
            return SQL_ERROR;
        }
    };
    let filters = handles::PrimaryKeyFilters {
        catalog,
        schema,
        table,
    };

    let Some(env) = handles::get_env(dbc.env()) else {
        stmt.diags()
            .set("08001", 0, "The environment is not available");
        return SQL_ERROR;
    };

    // A catalog call replaces the statement's query and result state. A
    // request failure leaves the statement idle; a validation failure
    // leaves the previous state unchanged.
    stmt.begin_catalog_call();

    match env.request_with_refresh(
        &dbc,
        |connection_id| {
            request::Body::GetPrimaryKeys(filters.request(
                connection_id,
                WireStmtId::from(stmt_id).get(),
                stmt.page_rows(),
                HOST_PAGE_BYTES,
            ))
        },
        dbc.attributes().connection_timeout(),
    ) {
        Ok(response::Body::Operation(operation)) if operation_succeeded(&operation) => {
            install_catalog_reply(&stmt, &env, operation, "get_primary_keys")
        }
        Ok(response::Body::Operation(operation)) => handle_statement_operation(&stmt, &operation),
        Ok(_) => {
            stmt.diags().set(
                "HY000",
                0,
                "The sidecar returned an unexpected response to get_primary_keys",
            );
            SQL_ERROR
        }
        Err(error) => handle_request_failure(
            stmt.diags(),
            &env,
            &error,
            "HYT01",
            "08S01",
            "Sidecar communication failed",
        ),
    }
}

/// Return the primary-key columns of one ANSI table.
///
/// The three name pointers are `SQLCHAR *` and `NameLength1..3` count bytes in
/// the active code page. All three are literal value arguments, not search
/// patterns; `TableName` is required. See [`primary_keys`] for the shared
/// behavior.
#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn SQLPrimaryKeys(
    statement_handle: SQLHSTMT,
    catalog_name: *mut SQLCHAR,
    name_length1: SQLSMALLINT,
    schema_name: *mut SQLCHAR,
    name_length2: SQLSMALLINT,
    table_name: *mut SQLCHAR,
    name_length3: SQLSMALLINT,
) -> SQLRETURN {
    guard_with_handle(SQL_HANDLE_STMT, statement_handle, || {
        // SAFETY: forwarded from the caller.
        unsafe {
            primary_keys(
                statement_handle,
                [
                    (catalog_name.cast(), name_length1),
                    (schema_name.cast(), name_length2),
                    (table_name.cast(), name_length3),
                ],
                false,
            )
        }
    })
}

/// Return the primary-key columns of one wide table.
///
/// The three name pointers are `SQLWCHAR *` (UTF-16LE) and `NameLength1..3`
/// count `SQLWCHAR` units, not bytes. All three are literal value arguments,
/// not search patterns; `TableName` is required. See [`primary_keys`] for the
/// shared behavior.
#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn SQLPrimaryKeysW(
    statement_handle: SQLHSTMT,
    catalog_name: *mut SQLWCHAR,
    name_length1: SQLSMALLINT,
    schema_name: *mut SQLWCHAR,
    name_length2: SQLSMALLINT,
    table_name: *mut SQLWCHAR,
    name_length3: SQLSMALLINT,
) -> SQLRETURN {
    guard_with_handle(SQL_HANDLE_STMT, statement_handle, || {
        // SAFETY: forwarded from the caller.
        unsafe {
            primary_keys(
                statement_handle,
                [
                    (catalog_name.cast(), name_length1),
                    (schema_name.cast(), name_length2),
                    (table_name.cast(), name_length3),
                ],
                true,
            )
        }
    })
}

/// Return the statistics and indexes of one table.
///
/// Shared by `SQLStatistics` (ANSI) and `SQLStatisticsW`: `wide` selects the
/// `SQLWCHAR`-unit reader, while the rest of the behavior is identical.
///
/// This is sidecar-backed: the host forwards the filters verbatim in a
/// `get_statistics` request and installs the returned `Result`/first `Page`
/// like a query execution, so `SQLFetch`/`SQLGetData`/`SQLNumResultCols`/
/// `SQLDescribeCol`/`SQLColAttribute` read it as usual. `CatalogName` and
/// `SchemaName` are literal values whose null pointer is unconstrained;
/// `TableName` is required, so a null pointer is `SQL_ERROR`/`HY009`. A
/// non-null filter carries its text (including a zero-length string), and a
/// negative length other than `SQL_NTS` is `SQL_ERROR`/`HY090`. An open cursor
/// is `SQL_ERROR`/`24000` before any state change, and a successful call
/// clears the statement's prepared state. A stale handle or disconnected
/// connection is `SQL_INVALID_HANDLE`; a sidecar rejection is mapped from the
/// operation reply; an unexpected response is `HY000`; and a transport failure
/// is `08S01` with the sidecar shut down.
///
/// # Safety
///
/// Each non-null filter pointer must be readable for its length (ANSI bytes or
/// wide units), or NUL-terminated when its length is `SQL_NTS`.
unsafe fn statistics(
    statement_handle: SQLHSTMT,
    filters: [(*const std::ffi::c_void, SQLSMALLINT); 3],
    unique: SQLUSMALLINT,
    reserved: SQLUSMALLINT,
    wide: bool,
) -> SQLRETURN {
    let Some(stmt_id) = handles::from_handle(statement_handle) else {
        return SQL_INVALID_HANDLE;
    };
    let Some(stmt) = handles::get_stmt(handles::StmtId::from(stmt_id)) else {
        return SQL_INVALID_HANDLE;
    };
    let Some(dbc) = handles::get_dbc(stmt.connection()) else {
        return SQL_INVALID_HANDLE;
    };
    // A disconnected connection has no live statement handles; the same
    // condition SQLDisconnect leaves behind after invalidating them.
    if !dbc.is_connected() {
        return SQL_INVALID_HANDLE;
    }
    stmt.diags().clear();

    // The reference does not permit opening a catalog cursor over an open
    // one; the check comes before any state change.
    if stmt.ensure_no_open_cursor() != SQL_SUCCESS {
        return SQL_ERROR;
    }

    let [
        (catalog_name, name_length1),
        (schema_name, name_length2),
        (table_name, name_length3),
    ] = filters;

    // Read the filters left to right. The catalog and schema null pointers
    // are unconstrained; a negative length other than SQL_NTS is invalid.
    // SAFETY: the caller guarantees each non-null buffer is readable for
    // its length, or NUL-terminated for SQL_NTS.
    let read = |pointer: *const std::ffi::c_void, length: SQLSMALLINT| unsafe {
        if wide {
            read_wide_filter(pointer.cast::<SQLWCHAR>(), length)
        } else {
            read_filter(pointer.cast::<SQLCHAR>(), length)
        }
    };
    let catalog = match read(catalog_name, name_length1) {
        Ok(catalog) => catalog,
        Err(()) => {
            stmt.diags()
                .set("HY090", 0, "Invalid string or buffer length");
            return SQL_ERROR;
        }
    };
    let schema = match read(schema_name, name_length2) {
        Ok(schema) => schema,
        Err(()) => {
            stmt.diags()
                .set("HY090", 0, "Invalid string or buffer length");
            return SQL_ERROR;
        }
    };
    // The reference makes TableName a required argument: a null pointer is
    // HY009, distinct from a valid zero-length name. The check precedes
    // reading its length.
    if table_name.is_null() {
        stmt.diags().set(
            "HY009",
            0,
            "Invalid use of null pointer: TableName is required",
        );
        return SQL_ERROR;
    }
    let table = match read(table_name, name_length3) {
        Ok(Some(table)) => table,
        // A non-null pointer only fails here on an invalid length.
        _ => {
            stmt.diags()
                .set("HY090", 0, "Invalid string or buffer length");
            return SQL_ERROR;
        }
    };
    let filters = handles::StatisticsFilters {
        catalog,
        schema,
        table,
        unique,
        reserved,
    };

    let Some(env) = handles::get_env(dbc.env()) else {
        stmt.diags()
            .set("08001", 0, "The environment is not available");
        return SQL_ERROR;
    };

    // A catalog call replaces the statement's query and result state. A
    // request failure leaves the statement idle; a validation failure
    // leaves the previous state unchanged.
    stmt.begin_catalog_call();

    match env.request_with_refresh(
        &dbc,
        |connection_id| {
            request::Body::GetStatistics(filters.request(
                connection_id,
                WireStmtId::from(stmt_id).get(),
                stmt.page_rows(),
                HOST_PAGE_BYTES,
            ))
        },
        dbc.attributes().connection_timeout(),
    ) {
        Ok(response::Body::Operation(operation)) if operation_succeeded(&operation) => {
            install_catalog_reply(&stmt, &env, operation, "get_statistics")
        }
        Ok(response::Body::Operation(operation)) => handle_statement_operation(&stmt, &operation),
        Ok(_) => {
            stmt.diags().set(
                "HY000",
                0,
                "The sidecar returned an unexpected response to get_statistics",
            );
            SQL_ERROR
        }
        Err(error) => handle_request_failure(
            stmt.diags(),
            &env,
            &error,
            "HYT01",
            "08S01",
            "Sidecar communication failed",
        ),
    }
}

/// Return the statistics and indexes of one ANSI table.
///
/// The three name pointers are `SQLCHAR *` and `NameLength1..3` count bytes in
/// the active code page. All three are literal value arguments, not search
/// patterns; `TableName` is required. `Unique` is `SQL_INDEX_UNIQUE` or
/// `SQL_INDEX_ALL` and `Reserved` is `SQL_QUICK` or `SQL_ENSURE`. See
/// [`statistics`] for the shared behavior.
#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn SQLStatistics(
    statement_handle: SQLHSTMT,
    catalog_name: *mut SQLCHAR,
    name_length1: SQLSMALLINT,
    schema_name: *mut SQLCHAR,
    name_length2: SQLSMALLINT,
    table_name: *mut SQLCHAR,
    name_length3: SQLSMALLINT,
    unique: SQLUSMALLINT,
    reserved: SQLUSMALLINT,
) -> SQLRETURN {
    guard_with_handle(SQL_HANDLE_STMT, statement_handle, || {
        // SAFETY: forwarded from the caller.
        unsafe {
            statistics(
                statement_handle,
                [
                    (catalog_name.cast(), name_length1),
                    (schema_name.cast(), name_length2),
                    (table_name.cast(), name_length3),
                ],
                unique,
                reserved,
                false,
            )
        }
    })
}

/// Return the statistics and indexes of one wide table.
///
/// The three name pointers are `SQLWCHAR *` (UTF-16LE) and `NameLength1..3`
/// count `SQLWCHAR` units, not bytes. All three are literal value arguments,
/// not search patterns; `TableName` is required. `Unique` is
/// `SQL_INDEX_UNIQUE` or `SQL_INDEX_ALL` and `Reserved` is `SQL_QUICK` or
/// `SQL_ENSURE`. See [`statistics`] for the shared behavior.
#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn SQLStatisticsW(
    statement_handle: SQLHSTMT,
    catalog_name: *mut SQLWCHAR,
    name_length1: SQLSMALLINT,
    schema_name: *mut SQLWCHAR,
    name_length2: SQLSMALLINT,
    table_name: *mut SQLWCHAR,
    name_length3: SQLSMALLINT,
    unique: SQLUSMALLINT,
    reserved: SQLUSMALLINT,
) -> SQLRETURN {
    guard_with_handle(SQL_HANDLE_STMT, statement_handle, || {
        // SAFETY: forwarded from the caller.
        unsafe {
            statistics(
                statement_handle,
                [
                    (catalog_name.cast(), name_length1),
                    (schema_name.cast(), name_length2),
                    (table_name.cast(), name_length3),
                ],
                unique,
                reserved,
                true,
            )
        }
    })
}

/// Return the special columns of one table.
///
/// Shared by `SQLSpecialColumns` (ANSI) and `SQLSpecialColumnsW`: `wide`
/// selects the `SQLWCHAR`-unit reader, while the rest of the behavior is
/// identical.
///
/// This is sidecar-backed: the host forwards `IdentifierType`, the three
/// literal name filters, `Scope`, and `Nullable` in a `get_special_columns`
/// request and installs the returned `Result`/first `Page` like a query
/// execution, so `SQLFetch`/`SQLGetData`/`SQLNumResultCols`/`SQLDescribeCol`/
/// `SQLColAttribute` read it as usual. `CatalogName` and `SchemaName` are
/// literal values whose null pointer is unconstrained; `TableName` is required,
/// so a null pointer is `SQL_ERROR`/`HY009`. A non-null filter carries its text
/// (including a zero-length string), and a negative length other than `SQL_NTS`
/// is `SQL_ERROR`/`HY090`. An open cursor is `SQL_ERROR`/`24000` before any
/// state change. `IdentifierType` must be `SQL_BEST_ROWID` or `SQL_ROWVER`;
/// any other value is `SQL_ERROR`/`HY097` before the request. `Scope` and
/// `Nullable` are forwarded verbatim. A successful call clears the statement's
/// prepared state. A stale handle or disconnected connection is
/// `SQL_INVALID_HANDLE`; a sidecar rejection is mapped from the operation
/// reply; an unexpected response is `HY000`; and a transport failure is
/// `08S01` with the sidecar shut down.
///
/// # Safety
///
/// Each non-null filter pointer must be readable for its length, or
/// NUL-terminated when its length is `SQL_NTS`.
unsafe fn special_columns(
    statement_handle: SQLHSTMT,
    identifier_type: SQLSMALLINT,
    filters: [(*const std::ffi::c_void, SQLSMALLINT); 3],
    scope: SQLSMALLINT,
    nullable: SQLSMALLINT,
    wide: bool,
) -> SQLRETURN {
    let Some(stmt_id) = handles::from_handle(statement_handle) else {
        return SQL_INVALID_HANDLE;
    };
    let Some(stmt) = handles::get_stmt(handles::StmtId::from(stmt_id)) else {
        return SQL_INVALID_HANDLE;
    };
    let Some(dbc) = handles::get_dbc(stmt.connection()) else {
        return SQL_INVALID_HANDLE;
    };
    // A disconnected connection has no live statement handles; the same
    // condition SQLDisconnect leaves behind after invalidating them.
    if !dbc.is_connected() {
        return SQL_INVALID_HANDLE;
    }
    stmt.diags().clear();

    // The reference does not permit opening a catalog cursor over an open
    // one; the check comes before any state change.
    if stmt.ensure_no_open_cursor() != SQL_SUCCESS {
        return SQL_ERROR;
    }

    // The reference makes IdentifierType one of two values; the Driver Manager
    // screens the rest with HY097, which a direct-FFI caller also sees here.
    if !matches!(identifier_type, SQL_BEST_ROWID | SQL_ROWVER) {
        stmt.diags().set(
            "HY097",
            0,
            "Column type out of range: IdentifierType must be SQL_BEST_ROWID or SQL_ROWVER",
        );
        return SQL_ERROR;
    }

    let [
        (catalog_name, name_length1),
        (schema_name, name_length2),
        (table_name, name_length3),
    ] = filters;

    // Read the filters left to right. The catalog and schema null pointers
    // are unconstrained; a negative length other than SQL_NTS is invalid.
    // SAFETY: the caller guarantees each non-null buffer is readable for
    // its length, or NUL-terminated for SQL_NTS.
    let read = |pointer: *const std::ffi::c_void, length: SQLSMALLINT| unsafe {
        if wide {
            read_wide_filter(pointer.cast::<SQLWCHAR>(), length)
        } else {
            read_filter(pointer.cast::<SQLCHAR>(), length)
        }
    };
    let catalog = match read(catalog_name, name_length1) {
        Ok(catalog) => catalog,
        Err(()) => {
            stmt.diags()
                .set("HY090", 0, "Invalid string or buffer length");
            return SQL_ERROR;
        }
    };
    let schema = match read(schema_name, name_length2) {
        Ok(schema) => schema,
        Err(()) => {
            stmt.diags()
                .set("HY090", 0, "Invalid string or buffer length");
            return SQL_ERROR;
        }
    };
    // The reference makes TableName a required argument: a null pointer is
    // HY009, distinct from a valid zero-length name. The check precedes
    // reading its length.
    if table_name.is_null() {
        stmt.diags().set(
            "HY009",
            0,
            "Invalid use of null pointer: TableName is required",
        );
        return SQL_ERROR;
    }
    let table = match read(table_name, name_length3) {
        Ok(Some(table)) => table,
        // A non-null pointer only fails here on an invalid length.
        _ => {
            stmt.diags()
                .set("HY090", 0, "Invalid string or buffer length");
            return SQL_ERROR;
        }
    };
    let filters = handles::SpecialColumnFilters {
        catalog,
        schema,
        table,
        identifier_type: identifier_type as u16,
        scope: scope as u16,
        nullable: nullable as u16,
    };

    let Some(env) = handles::get_env(dbc.env()) else {
        stmt.diags()
            .set("08001", 0, "The environment is not available");
        return SQL_ERROR;
    };

    // A catalog call replaces the statement's query and result state. A
    // request failure leaves the statement idle; a validation failure
    // leaves the previous state unchanged.
    stmt.begin_catalog_call();

    match env.request_with_refresh(
        &dbc,
        |connection_id| {
            request::Body::GetSpecialColumns(filters.request(
                connection_id,
                WireStmtId::from(stmt_id).get(),
                stmt.page_rows(),
                HOST_PAGE_BYTES,
            ))
        },
        dbc.attributes().connection_timeout(),
    ) {
        Ok(response::Body::Operation(operation)) if operation_succeeded(&operation) => {
            install_catalog_reply(&stmt, &env, operation, "get_special_columns")
        }
        Ok(response::Body::Operation(operation)) => handle_statement_operation(&stmt, &operation),
        Ok(_) => {
            stmt.diags().set(
                "HY000",
                0,
                "The sidecar returned an unexpected response to get_special_columns",
            );
            SQL_ERROR
        }
        Err(error) => handle_request_failure(
            stmt.diags(),
            &env,
            &error,
            "HYT01",
            "08S01",
            "Sidecar communication failed",
        ),
    }
}

/// Return the special columns of one ANSI table.
///
/// The three name pointers are `SQLCHAR *` and `NameLength1..3` count bytes in
/// the active code page. `IdentifierType` is `SQL_BEST_ROWID` or `SQL_ROWVER`,
/// and `Scope`/`Nullable` carry their reference values. All three names are
/// literal value arguments, not search patterns; `TableName` is required. See
/// [`special_columns`] for the shared behavior.
#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn SQLSpecialColumns(
    statement_handle: SQLHSTMT,
    identifier_type: SQLSMALLINT,
    catalog_name: *mut SQLCHAR,
    name_length1: SQLSMALLINT,
    schema_name: *mut SQLCHAR,
    name_length2: SQLSMALLINT,
    table_name: *mut SQLCHAR,
    name_length3: SQLSMALLINT,
    scope: SQLSMALLINT,
    nullable: SQLSMALLINT,
) -> SQLRETURN {
    guard_with_handle(SQL_HANDLE_STMT, statement_handle, || {
        // SAFETY: forwarded from the caller.
        unsafe {
            special_columns(
                statement_handle,
                identifier_type,
                [
                    (catalog_name.cast(), name_length1),
                    (schema_name.cast(), name_length2),
                    (table_name.cast(), name_length3),
                ],
                scope,
                nullable,
                false,
            )
        }
    })
}

/// Return the special columns of one wide table.
///
/// The three name pointers are `SQLWCHAR *` (UTF-16LE) and `NameLength1..3`
/// count `SQLWCHAR` units, not bytes. `IdentifierType` is `SQL_BEST_ROWID` or
/// `SQL_ROWVER`, and `Scope`/`Nullable` carry their reference values. All three
/// names are literal value arguments, not search patterns; `TableName` is
/// required. See [`special_columns`] for the shared behavior.
#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn SQLSpecialColumnsW(
    statement_handle: SQLHSTMT,
    identifier_type: SQLSMALLINT,
    catalog_name: *mut SQLWCHAR,
    name_length1: SQLSMALLINT,
    schema_name: *mut SQLWCHAR,
    name_length2: SQLSMALLINT,
    table_name: *mut SQLWCHAR,
    name_length3: SQLSMALLINT,
    scope: SQLSMALLINT,
    nullable: SQLSMALLINT,
) -> SQLRETURN {
    guard_with_handle(SQL_HANDLE_STMT, statement_handle, || {
        // SAFETY: forwarded from the caller.
        unsafe {
            special_columns(
                statement_handle,
                identifier_type,
                [
                    (catalog_name.cast(), name_length1),
                    (schema_name.cast(), name_length2),
                    (table_name.cast(), name_length3),
                ],
                scope,
                nullable,
                true,
            )
        }
    })
}

/// Return the foreign keys that relate the primary-key and foreign-key tables.
///
/// Shared by `SQLForeignKeys` (ANSI) and `SQLForeignKeysW`: `wide` selects the
/// `SQLWCHAR`-unit reader, while the rest of the behavior is identical.
///
/// This is sidecar-backed: the host forwards the six filters verbatim in a
/// `get_foreign_keys` request and installs the returned `Result`/first `Page`
/// like a query execution, so `SQLFetch`/`SQLGetData`/`SQLNumResultCols`/
/// `SQLDescribeCol`/`SQLColAttribute` read it as usual. All six names are
/// literal value arguments. A null `PKTableName` or `FKTableName` selects a
/// mode, but both null is `SQL_ERROR`/`HY009`; each non-null filter carries its
/// text (including a zero-length string), and a negative length other than
/// `SQL_NTS` is `SQL_ERROR`/`HY090`. An open cursor is `SQL_ERROR`/`24000`
/// before any state change, and a successful call clears the statement's
/// prepared state. A stale handle or disconnected connection is
/// `SQL_INVALID_HANDLE`; a sidecar rejection is mapped from the operation
/// reply; an unexpected response is `HY000`; and a transport failure is
/// `08S01` with the sidecar shut down.
///
/// # Safety
///
/// Each non-null filter pointer must be readable for its length (ANSI bytes or
/// wide units), or NUL-terminated when its length is `SQL_NTS`.
unsafe fn foreign_keys(
    statement_handle: SQLHSTMT,
    filters: [(*const std::ffi::c_void, SQLSMALLINT); 6],
    wide: bool,
) -> SQLRETURN {
    let Some(stmt_id) = handles::from_handle(statement_handle) else {
        return SQL_INVALID_HANDLE;
    };
    let Some(stmt) = handles::get_stmt(handles::StmtId::from(stmt_id)) else {
        return SQL_INVALID_HANDLE;
    };
    let Some(dbc) = handles::get_dbc(stmt.connection()) else {
        return SQL_INVALID_HANDLE;
    };
    // A disconnected connection has no live statement handles; the same
    // condition SQLDisconnect leaves behind after invalidating them.
    if !dbc.is_connected() {
        return SQL_INVALID_HANDLE;
    }
    stmt.diags().clear();

    // The reference does not permit opening a catalog cursor over an open
    // one; the check comes before any state change.
    if stmt.ensure_no_open_cursor() != SQL_SUCCESS {
        return SQL_ERROR;
    }

    let [
        (pk_catalog, name_length1),
        (pk_schema, name_length2),
        (pk_table, name_length3),
        (fk_catalog, name_length4),
        (fk_schema, name_length5),
        (fk_table, name_length6),
    ] = filters;

    // SAFETY: the caller guarantees each non-null buffer is readable for its
    // length, or NUL-terminated for SQL_NTS.
    let read = |pointer: *const std::ffi::c_void, length: SQLSMALLINT| unsafe {
        if wide {
            read_wide_filter(pointer.cast::<SQLWCHAR>(), length)
        } else {
            read_filter(pointer.cast::<SQLCHAR>(), length)
        }
    };
    let filters = match (
        read(pk_catalog, name_length1),
        read(pk_schema, name_length2),
        read(pk_table, name_length3),
        read(fk_catalog, name_length4),
        read(fk_schema, name_length5),
        read(fk_table, name_length6),
    ) {
        (
            Ok(pk_catalog),
            Ok(pk_schema),
            Ok(pk_table),
            Ok(fk_catalog),
            Ok(fk_schema),
            Ok(fk_table),
        ) => handles::ForeignKeyFilters {
            pk_catalog,
            pk_schema,
            pk_table,
            fk_catalog,
            fk_schema,
            fk_table,
        },
        _ => {
            stmt.diags()
                .set("HY090", 0, "Invalid string or buffer length");
            return SQL_ERROR;
        }
    };

    // The reference makes at least one table name required: two null pointers
    // are HY009, while a single null table selects a mode.
    if filters.pk_table.is_none() && filters.fk_table.is_none() {
        stmt.diags().set(
            "HY009",
            0,
            "Invalid use of null pointer: PKTableName and FKTableName cannot both be null",
        );
        return SQL_ERROR;
    }

    let Some(env) = handles::get_env(dbc.env()) else {
        stmt.diags()
            .set("08001", 0, "The environment is not available");
        return SQL_ERROR;
    };

    // A catalog call replaces the statement's query and result state. A
    // request failure leaves the statement idle; a validation failure
    // leaves the previous state unchanged.
    stmt.begin_catalog_call();

    match env.request_with_refresh(
        &dbc,
        |connection_id| {
            request::Body::GetForeignKeys(filters.request(
                connection_id,
                WireStmtId::from(stmt_id).get(),
                stmt.page_rows(),
                HOST_PAGE_BYTES,
            ))
        },
        dbc.attributes().connection_timeout(),
    ) {
        Ok(response::Body::Operation(operation)) if operation_succeeded(&operation) => {
            install_catalog_reply(&stmt, &env, operation, "get_foreign_keys")
        }
        Ok(response::Body::Operation(operation)) => handle_statement_operation(&stmt, &operation),
        Ok(_) => {
            stmt.diags().set(
                "HY000",
                0,
                "The sidecar returned an unexpected response to get_foreign_keys",
            );
            SQL_ERROR
        }
        Err(error) => handle_request_failure(
            stmt.diags(),
            &env,
            &error,
            "HYT01",
            "08S01",
            "Sidecar communication failed",
        ),
    }
}

/// Return the foreign keys that relate the two ANSI tables.
///
/// The six name pointers are `SQLCHAR *` and `NameLength1..6` count bytes in
/// the active code page. All six are literal value arguments, not search
/// patterns; at least one table name is required. See [`foreign_keys`] for the
/// shared behavior.
#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn SQLForeignKeys(
    statement_handle: SQLHSTMT,
    pk_catalog_name: *mut SQLCHAR,
    name_length1: SQLSMALLINT,
    pk_schema_name: *mut SQLCHAR,
    name_length2: SQLSMALLINT,
    pk_table_name: *mut SQLCHAR,
    name_length3: SQLSMALLINT,
    fk_catalog_name: *mut SQLCHAR,
    name_length4: SQLSMALLINT,
    fk_schema_name: *mut SQLCHAR,
    name_length5: SQLSMALLINT,
    fk_table_name: *mut SQLCHAR,
    name_length6: SQLSMALLINT,
) -> SQLRETURN {
    guard_with_handle(SQL_HANDLE_STMT, statement_handle, || {
        // SAFETY: forwarded from the caller.
        unsafe {
            foreign_keys(
                statement_handle,
                [
                    (pk_catalog_name.cast(), name_length1),
                    (pk_schema_name.cast(), name_length2),
                    (pk_table_name.cast(), name_length3),
                    (fk_catalog_name.cast(), name_length4),
                    (fk_schema_name.cast(), name_length5),
                    (fk_table_name.cast(), name_length6),
                ],
                false,
            )
        }
    })
}

/// Return the foreign keys that relate the two wide tables.
///
/// The six name pointers are `SQLWCHAR *` (UTF-16LE) and `NameLength1..6`
/// count `SQLWCHAR` units, not bytes. All six are literal value arguments, not
/// search patterns; at least one table name is required. See [`foreign_keys`]
/// for the shared behavior.
#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn SQLForeignKeysW(
    statement_handle: SQLHSTMT,
    pk_catalog_name: *mut SQLWCHAR,
    name_length1: SQLSMALLINT,
    pk_schema_name: *mut SQLWCHAR,
    name_length2: SQLSMALLINT,
    pk_table_name: *mut SQLWCHAR,
    name_length3: SQLSMALLINT,
    fk_catalog_name: *mut SQLWCHAR,
    name_length4: SQLSMALLINT,
    fk_schema_name: *mut SQLWCHAR,
    name_length5: SQLSMALLINT,
    fk_table_name: *mut SQLWCHAR,
    name_length6: SQLSMALLINT,
) -> SQLRETURN {
    guard_with_handle(SQL_HANDLE_STMT, statement_handle, || {
        // SAFETY: forwarded from the caller.
        unsafe {
            foreign_keys(
                statement_handle,
                [
                    (pk_catalog_name.cast(), name_length1),
                    (pk_schema_name.cast(), name_length2),
                    (pk_table_name.cast(), name_length3),
                    (fk_catalog_name.cast(), name_length4),
                    (fk_schema_name.cast(), name_length5),
                    (fk_table_name.cast(), name_length6),
                ],
                true,
            )
        }
    })
}

/// Return the procedures that match the three catalog filters.
///
/// Shared by `SQLProcedures` (ANSI) and `SQLProceduresW`: `wide` selects the
/// `SQLWCHAR`-unit reader, while the rest of the behavior is identical.
///
/// This is sidecar-backed: the host forwards the filters verbatim in a
/// `get_procedures` request and installs the returned `Result`/first `Page`
/// like a query execution, so `SQLFetch`/`SQLGetData`/`SQLNumResultCols`/
/// `SQLDescribeCol`/`SQLColAttribute` read it as usual. `CatalogName` is a
/// literal value and `SchemaName`/`ProcName` are string search patterns, but
/// the host does not interpret any of them. A null filter pointer is
/// unconstrained; a non-null filter carries its text (including a zero-length
/// string), and a negative length other than `SQL_NTS` is `SQL_ERROR`/`HY090`.
/// An open cursor is `SQL_ERROR`/`24000` before any state change, and a
/// successful call clears the statement's prepared state. A stale handle or
/// disconnected connection is `SQL_INVALID_HANDLE`; a sidecar rejection is
/// mapped from the operation reply; an unexpected response is `HY000`; and a
/// transport failure is `08S01` with the sidecar shut down.
///
/// # Safety
///
/// Each non-null filter pointer must be readable for its length (ANSI bytes or
/// wide units), or NUL-terminated when its length is `SQL_NTS`.
unsafe fn procedures(
    statement_handle: SQLHSTMT,
    filters: [(*const std::ffi::c_void, SQLSMALLINT); 3],
    wide: bool,
) -> SQLRETURN {
    let Some(stmt_id) = handles::from_handle(statement_handle) else {
        return SQL_INVALID_HANDLE;
    };
    let Some(stmt) = handles::get_stmt(handles::StmtId::from(stmt_id)) else {
        return SQL_INVALID_HANDLE;
    };
    let Some(dbc) = handles::get_dbc(stmt.connection()) else {
        return SQL_INVALID_HANDLE;
    };
    // A disconnected connection has no live statement handles; the same
    // condition SQLDisconnect leaves behind after invalidating them.
    if !dbc.is_connected() {
        return SQL_INVALID_HANDLE;
    }
    stmt.diags().clear();

    // The reference does not permit opening a catalog cursor over an open
    // one; the check comes before any state change.
    if stmt.ensure_no_open_cursor() != SQL_SUCCESS {
        return SQL_ERROR;
    }

    let [
        (catalog_name, name_length1),
        (schema_name, name_length2),
        (proc_name, name_length3),
    ] = filters;

    // Read the filters left to right. Each null pointer is unconstrained; a
    // non-null pointer carries its text, and a negative length other than
    // SQL_NTS is invalid.
    // SAFETY: the caller guarantees each non-null buffer is readable for its
    // length, or NUL-terminated for SQL_NTS.
    let read = if wide {
        // SAFETY: each non-null buffer is readable for its length, or
        // NUL-terminated for SQL_NTS.
        unsafe {
            (
                read_wide_filter(catalog_name.cast::<SQLWCHAR>(), name_length1),
                read_wide_filter(schema_name.cast::<SQLWCHAR>(), name_length2),
                read_wide_filter(proc_name.cast::<SQLWCHAR>(), name_length3),
            )
        }
    } else {
        // SAFETY: each non-null buffer is readable for its length, or
        // NUL-terminated for SQL_NTS.
        unsafe {
            (
                read_filter(catalog_name.cast::<SQLCHAR>(), name_length1),
                read_filter(schema_name.cast::<SQLCHAR>(), name_length2),
                read_filter(proc_name.cast::<SQLCHAR>(), name_length3),
            )
        }
    };
    let filters = match read {
        (Ok(catalog), Ok(schema), Ok(proc)) => handles::ProceduresFilters {
            catalog,
            schema,
            proc,
        },
        _ => {
            stmt.diags()
                .set("HY090", 0, "Invalid string or buffer length");
            return SQL_ERROR;
        }
    };

    let Some(env) = handles::get_env(dbc.env()) else {
        stmt.diags()
            .set("08001", 0, "The environment is not available");
        return SQL_ERROR;
    };

    // A catalog call replaces the statement's query and result state. A
    // request failure leaves the statement idle; a validation failure
    // leaves the previous state unchanged.
    stmt.begin_catalog_call();

    match env.request_with_refresh(
        &dbc,
        |connection_id| {
            request::Body::GetProcedures(filters.request(
                connection_id,
                WireStmtId::from(stmt_id).get(),
                stmt.page_rows(),
                HOST_PAGE_BYTES,
            ))
        },
        dbc.attributes().connection_timeout(),
    ) {
        Ok(response::Body::Operation(operation)) if operation_succeeded(&operation) => {
            install_catalog_reply(&stmt, &env, operation, "get_procedures")
        }
        Ok(response::Body::Operation(operation)) => handle_statement_operation(&stmt, &operation),
        Ok(_) => {
            stmt.diags().set(
                "HY000",
                0,
                "The sidecar returned an unexpected response to get_procedures",
            );
            SQL_ERROR
        }
        Err(error) => handle_request_failure(
            stmt.diags(),
            &env,
            &error,
            "HYT01",
            "08S01",
            "Sidecar communication failed",
        ),
    }
}

/// Return the procedures that match the three ANSI catalog filters.
///
/// The three name pointers are `SQLCHAR *` and `NameLength1..3` count bytes in
/// the active code page. `CatalogName` is a literal value and
/// `SchemaName`/`ProcName` are string search patterns; a null pointer leaves
/// that dimension unconstrained. See [`procedures`] for the shared behavior.
#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn SQLProcedures(
    statement_handle: SQLHSTMT,
    catalog_name: *mut SQLCHAR,
    name_length1: SQLSMALLINT,
    schema_name: *mut SQLCHAR,
    name_length2: SQLSMALLINT,
    proc_name: *mut SQLCHAR,
    name_length3: SQLSMALLINT,
) -> SQLRETURN {
    guard_with_handle(SQL_HANDLE_STMT, statement_handle, || {
        // SAFETY: forwarded from the caller.
        unsafe {
            procedures(
                statement_handle,
                [
                    (catalog_name.cast(), name_length1),
                    (schema_name.cast(), name_length2),
                    (proc_name.cast(), name_length3),
                ],
                false,
            )
        }
    })
}

/// Return the procedures that match the three wide catalog filters.
///
/// The three name pointers are `SQLWCHAR *` (UTF-16LE) and `NameLength1..3`
/// count `SQLWCHAR` units, not bytes. `CatalogName` is a literal value and
/// `SchemaName`/`ProcName` are string search patterns; a null pointer leaves
/// that dimension unconstrained and its length is ignored. See [`procedures`]
/// for the shared behavior.
#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn SQLProceduresW(
    statement_handle: SQLHSTMT,
    catalog_name: *mut SQLWCHAR,
    name_length1: SQLSMALLINT,
    schema_name: *mut SQLWCHAR,
    name_length2: SQLSMALLINT,
    proc_name: *mut SQLWCHAR,
    name_length3: SQLSMALLINT,
) -> SQLRETURN {
    guard_with_handle(SQL_HANDLE_STMT, statement_handle, || {
        // SAFETY: forwarded from the caller.
        unsafe {
            procedures(
                statement_handle,
                [
                    (catalog_name.cast(), name_length1),
                    (schema_name.cast(), name_length2),
                    (proc_name.cast(), name_length3),
                ],
                true,
            )
        }
    })
}

/// Return the table privileges that match the three catalog filters.
///
/// Shared by `SQLTablePrivileges` (ANSI) and `SQLTablePrivilegesW`: `wide`
/// selects the `SQLWCHAR`-unit reader, while the rest of the behavior is
/// identical.
///
/// This is sidecar-backed: the host forwards the filters verbatim in a
/// `get_table_privileges` request and installs the returned `Result`/first
/// `Page` like a query execution, so `SQLFetch`/`SQLGetData`/
/// `SQLNumResultCols`/`SQLDescribeCol`/`SQLColAttribute` read it as usual.
/// `CatalogName` is a literal value and `SchemaName`/`TableName` are string
/// search patterns, but the host does not interpret any of them. A null filter
/// pointer is unconstrained; a non-null filter carries its text (including a
/// zero-length string), and a negative length other than `SQL_NTS` is
/// `SQL_ERROR`/`HY090`. `SQL_ATTR_METADATA_ID` is not implemented and defaults
/// to `SQL_FALSE`, so all three names may be null and `HY009` does not apply.
/// An open cursor is `SQL_ERROR`/`24000` before any state change, and a
/// successful call clears the statement's prepared state. A stale handle or
/// disconnected connection is `SQL_INVALID_HANDLE`; a sidecar rejection is
/// mapped from the operation reply; an unexpected response is `HY000`; and a
/// transport failure is `08S01` with the sidecar shut down.
///
/// # Safety
///
/// Each non-null filter pointer must be readable for its length (ANSI bytes or
/// wide units), or NUL-terminated when its length is `SQL_NTS`.
unsafe fn table_privileges(
    statement_handle: SQLHSTMT,
    filters: [(*const std::ffi::c_void, SQLSMALLINT); 3],
    wide: bool,
) -> SQLRETURN {
    let Some(stmt_id) = handles::from_handle(statement_handle) else {
        return SQL_INVALID_HANDLE;
    };
    let Some(stmt) = handles::get_stmt(handles::StmtId::from(stmt_id)) else {
        return SQL_INVALID_HANDLE;
    };
    let Some(dbc) = handles::get_dbc(stmt.connection()) else {
        return SQL_INVALID_HANDLE;
    };
    // A disconnected connection has no live statement handles; the same
    // condition SQLDisconnect leaves behind after invalidating them.
    if !dbc.is_connected() {
        return SQL_INVALID_HANDLE;
    }
    stmt.diags().clear();

    // The reference does not permit opening a catalog cursor over an open
    // one; the check comes before any state change.
    if stmt.ensure_no_open_cursor() != SQL_SUCCESS {
        return SQL_ERROR;
    }

    let [
        (catalog_name, name_length1),
        (schema_name, name_length2),
        (table_name, name_length3),
    ] = filters;

    // Read the filters left to right. Each null pointer is unconstrained; a
    // non-null pointer carries its text, and a negative length other than
    // SQL_NTS is invalid.
    // SAFETY: the caller guarantees each non-null buffer is readable for its
    // length, or NUL-terminated for SQL_NTS.
    let read = if wide {
        // SAFETY: each non-null buffer is readable for its length, or
        // NUL-terminated for SQL_NTS.
        unsafe {
            (
                read_wide_filter(catalog_name.cast::<SQLWCHAR>(), name_length1),
                read_wide_filter(schema_name.cast::<SQLWCHAR>(), name_length2),
                read_wide_filter(table_name.cast::<SQLWCHAR>(), name_length3),
            )
        }
    } else {
        // SAFETY: each non-null buffer is readable for its length, or
        // NUL-terminated for SQL_NTS.
        unsafe {
            (
                read_filter(catalog_name.cast::<SQLCHAR>(), name_length1),
                read_filter(schema_name.cast::<SQLCHAR>(), name_length2),
                read_filter(table_name.cast::<SQLCHAR>(), name_length3),
            )
        }
    };
    let filters = match read {
        (Ok(catalog), Ok(schema), Ok(table)) => handles::TablePrivilegeFilters {
            catalog,
            schema,
            table,
        },
        _ => {
            stmt.diags()
                .set("HY090", 0, "Invalid string or buffer length");
            return SQL_ERROR;
        }
    };

    let Some(env) = handles::get_env(dbc.env()) else {
        stmt.diags()
            .set("08001", 0, "The environment is not available");
        return SQL_ERROR;
    };

    // A catalog call replaces the statement's query and result state. A
    // request failure leaves the statement idle; a validation failure
    // leaves the previous state unchanged.
    stmt.begin_catalog_call();

    match env.request_with_refresh(
        &dbc,
        |connection_id| {
            request::Body::GetTablePrivileges(filters.request(
                connection_id,
                WireStmtId::from(stmt_id).get(),
                stmt.page_rows(),
                HOST_PAGE_BYTES,
            ))
        },
        dbc.attributes().connection_timeout(),
    ) {
        Ok(response::Body::Operation(operation)) if operation_succeeded(&operation) => {
            install_catalog_reply(&stmt, &env, operation, "get_table_privileges")
        }
        Ok(response::Body::Operation(operation)) => handle_statement_operation(&stmt, &operation),
        Ok(_) => {
            stmt.diags().set(
                "HY000",
                0,
                "The sidecar returned an unexpected response to get_table_privileges",
            );
            SQL_ERROR
        }
        Err(error) => handle_request_failure(
            stmt.diags(),
            &env,
            &error,
            "HYT01",
            "08S01",
            "Sidecar communication failed",
        ),
    }
}

/// Return the table privileges that match the three ANSI catalog filters.
///
/// The three name pointers are `SQLCHAR *` and `NameLength1..3` count bytes in
/// the active code page. `CatalogName` is a literal value and
/// `SchemaName`/`TableName` are string search patterns; a null pointer leaves
/// that dimension unconstrained. See [`table_privileges`] for the shared
/// behavior.
#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn SQLTablePrivileges(
    statement_handle: SQLHSTMT,
    catalog_name: *mut SQLCHAR,
    name_length1: SQLSMALLINT,
    schema_name: *mut SQLCHAR,
    name_length2: SQLSMALLINT,
    table_name: *mut SQLCHAR,
    name_length3: SQLSMALLINT,
) -> SQLRETURN {
    guard_with_handle(SQL_HANDLE_STMT, statement_handle, || {
        // SAFETY: forwarded from the caller.
        unsafe {
            table_privileges(
                statement_handle,
                [
                    (catalog_name.cast(), name_length1),
                    (schema_name.cast(), name_length2),
                    (table_name.cast(), name_length3),
                ],
                false,
            )
        }
    })
}

/// Return the table privileges that match the three wide catalog filters.
///
/// The three name pointers are `SQLWCHAR *` (UTF-16LE) and `NameLength1..3`
/// count `SQLWCHAR` units, not bytes. `CatalogName` is a literal value and
/// `SchemaName`/`TableName` are string search patterns; a null pointer leaves
/// that dimension unconstrained and its length is ignored. See
/// [`table_privileges`] for the shared behavior.
#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn SQLTablePrivilegesW(
    statement_handle: SQLHSTMT,
    catalog_name: *mut SQLWCHAR,
    name_length1: SQLSMALLINT,
    schema_name: *mut SQLWCHAR,
    name_length2: SQLSMALLINT,
    table_name: *mut SQLWCHAR,
    name_length3: SQLSMALLINT,
) -> SQLRETURN {
    guard_with_handle(SQL_HANDLE_STMT, statement_handle, || {
        // SAFETY: forwarded from the caller.
        unsafe {
            table_privileges(
                statement_handle,
                [
                    (catalog_name.cast(), name_length1),
                    (schema_name.cast(), name_length2),
                    (table_name.cast(), name_length3),
                ],
                true,
            )
        }
    })
}

/// Return the column privileges that match the four catalog filters.
///
/// Shared by `SQLColumnPrivileges` (ANSI) and `SQLColumnPrivilegesW`: `wide`
/// selects the `SQLWCHAR`-unit reader, while the rest of the behavior is
/// identical.
///
/// This is sidecar-backed: the host forwards the filters verbatim in a
/// `get_column_privileges` request and installs the returned `Result`/first
/// `Page` like a query execution, so `SQLFetch`/`SQLGetData`/
/// `SQLNumResultCols`/`SQLDescribeCol`/`SQLColAttribute` read it as usual.
/// `CatalogName`, `SchemaName`, and `TableName` are literal value arguments and
/// `ColumnName` is a string search pattern, but the host does not interpret any
/// of them. `TableName` is required: a null pointer is `SQL_ERROR`/`HY009`. A
/// null catalog, schema, or column pointer is unconstrained; a non-null filter
/// carries its text (including a zero-length string), and a negative length
/// other than `SQL_NTS` is `SQL_ERROR`/`HY090`. `SQL_ATTR_METADATA_ID` is not
/// implemented and defaults to `SQL_FALSE`. An open cursor is
/// `SQL_ERROR`/`24000` before any state change, and a successful call clears
/// the statement's prepared state. A stale handle or disconnected connection is
/// `SQL_INVALID_HANDLE`; a sidecar rejection is mapped from the operation
/// reply; an unexpected response is `HY000`; and a transport failure is `08S01`
/// with the sidecar shut down.
///
/// # Safety
///
/// Each non-null filter pointer must be readable for its length (ANSI bytes or
/// wide units), or NUL-terminated when its length is `SQL_NTS`.
unsafe fn column_privileges(
    statement_handle: SQLHSTMT,
    filters: [(*const std::ffi::c_void, SQLSMALLINT); 4],
    wide: bool,
) -> SQLRETURN {
    let Some(stmt_id) = handles::from_handle(statement_handle) else {
        return SQL_INVALID_HANDLE;
    };
    let Some(stmt) = handles::get_stmt(handles::StmtId::from(stmt_id)) else {
        return SQL_INVALID_HANDLE;
    };
    let Some(dbc) = handles::get_dbc(stmt.connection()) else {
        return SQL_INVALID_HANDLE;
    };
    // A disconnected connection has no live statement handles; the same
    // condition SQLDisconnect leaves behind after invalidating them.
    if !dbc.is_connected() {
        return SQL_INVALID_HANDLE;
    }
    stmt.diags().clear();

    // The reference does not permit opening a catalog cursor over an open
    // one; the check comes before any state change.
    if stmt.ensure_no_open_cursor() != SQL_SUCCESS {
        return SQL_ERROR;
    }

    let [
        (catalog_name, name_length1),
        (schema_name, name_length2),
        (table_name, name_length3),
        (column_name, name_length4),
    ] = filters;

    // Read the filters left to right. The catalog and schema null pointers are
    // unconstrained; a negative length other than SQL_NTS is invalid.
    // SAFETY: the caller guarantees each non-null buffer is readable for its
    // length, or NUL-terminated for SQL_NTS.
    let read: fn(*const std::ffi::c_void, SQLSMALLINT) -> Result<Option<String>, ()> = if wide {
        // SAFETY: a non-null buffer is readable for its length, or
        // NUL-terminated for SQL_NTS.
        |pointer, length| unsafe { read_wide_filter(pointer.cast::<SQLWCHAR>(), length) }
    } else {
        // SAFETY: a non-null buffer is readable for its length, or
        // NUL-terminated for SQL_NTS.
        |pointer, length| unsafe { read_filter(pointer.cast::<SQLCHAR>(), length) }
    };
    let catalog = match read(catalog_name, name_length1) {
        Ok(catalog) => catalog,
        Err(()) => {
            stmt.diags()
                .set("HY090", 0, "Invalid string or buffer length");
            return SQL_ERROR;
        }
    };
    let schema = match read(schema_name, name_length2) {
        Ok(schema) => schema,
        Err(()) => {
            stmt.diags()
                .set("HY090", 0, "Invalid string or buffer length");
            return SQL_ERROR;
        }
    };
    // The reference makes TableName a required argument: a null pointer is
    // HY009, distinct from a valid zero-length name. The check precedes
    // reading its length.
    if table_name.is_null() {
        stmt.diags().set(
            "HY009",
            0,
            "Invalid use of null pointer: TableName is required",
        );
        return SQL_ERROR;
    }
    let table = match read(table_name, name_length3) {
        Ok(Some(table)) => table,
        // A non-null pointer only fails here on an invalid length.
        _ => {
            stmt.diags()
                .set("HY090", 0, "Invalid string or buffer length");
            return SQL_ERROR;
        }
    };
    let column = match read(column_name, name_length4) {
        Ok(column) => column,
        Err(()) => {
            stmt.diags()
                .set("HY090", 0, "Invalid string or buffer length");
            return SQL_ERROR;
        }
    };
    let filters = handles::ColumnPrivilegeFilters {
        catalog,
        schema,
        table,
        column,
    };

    let Some(env) = handles::get_env(dbc.env()) else {
        stmt.diags()
            .set("08001", 0, "The environment is not available");
        return SQL_ERROR;
    };

    // A catalog call replaces the statement's query and result state. A
    // request failure leaves the statement idle; a validation failure
    // leaves the previous state unchanged.
    stmt.begin_catalog_call();

    match env.request_with_refresh(
        &dbc,
        |connection_id| {
            request::Body::GetColumnPrivileges(filters.request(
                connection_id,
                WireStmtId::from(stmt_id).get(),
                stmt.page_rows(),
                HOST_PAGE_BYTES,
            ))
        },
        dbc.attributes().connection_timeout(),
    ) {
        Ok(response::Body::Operation(operation)) if operation_succeeded(&operation) => {
            install_catalog_reply(&stmt, &env, operation, "get_column_privileges")
        }
        Ok(response::Body::Operation(operation)) => handle_statement_operation(&stmt, &operation),
        Ok(_) => {
            stmt.diags().set(
                "HY000",
                0,
                "The sidecar returned an unexpected response to get_column_privileges",
            );
            SQL_ERROR
        }
        Err(error) => handle_request_failure(
            stmt.diags(),
            &env,
            &error,
            "HYT01",
            "08S01",
            "Sidecar communication failed",
        ),
    }
}

/// Return the column privileges that match the four ANSI catalog filters.
///
/// The four name pointers are `SQLCHAR *` and `NameLength1..4` count bytes in
/// the active code page. `CatalogName`, `SchemaName`, and `TableName` are
/// literal value arguments and `TableName` is required; `ColumnName` is a
/// string search pattern. A null catalog, schema, or column pointer leaves that
/// dimension unconstrained. See [`column_privileges`] for the shared behavior.
#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn SQLColumnPrivileges(
    statement_handle: SQLHSTMT,
    catalog_name: *mut SQLCHAR,
    name_length1: SQLSMALLINT,
    schema_name: *mut SQLCHAR,
    name_length2: SQLSMALLINT,
    table_name: *mut SQLCHAR,
    name_length3: SQLSMALLINT,
    column_name: *mut SQLCHAR,
    name_length4: SQLSMALLINT,
) -> SQLRETURN {
    guard_with_handle(SQL_HANDLE_STMT, statement_handle, || {
        // SAFETY: forwarded from the caller.
        unsafe {
            column_privileges(
                statement_handle,
                [
                    (catalog_name.cast(), name_length1),
                    (schema_name.cast(), name_length2),
                    (table_name.cast(), name_length3),
                    (column_name.cast(), name_length4),
                ],
                false,
            )
        }
    })
}

/// Return the column privileges that match the four wide catalog filters.
///
/// The four name pointers are `SQLWCHAR *` (UTF-16LE) and `NameLength1..4`
/// count `SQLWCHAR` units, not bytes. `CatalogName`, `SchemaName`, and
/// `TableName` are literal value arguments and `TableName` is required;
/// `ColumnName` is a string search pattern. A null catalog, schema, or column
/// pointer leaves that dimension unconstrained and its length is ignored. See
/// [`column_privileges`] for the shared behavior.
#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn SQLColumnPrivilegesW(
    statement_handle: SQLHSTMT,
    catalog_name: *mut SQLWCHAR,
    name_length1: SQLSMALLINT,
    schema_name: *mut SQLWCHAR,
    name_length2: SQLSMALLINT,
    table_name: *mut SQLWCHAR,
    name_length3: SQLSMALLINT,
    column_name: *mut SQLWCHAR,
    name_length4: SQLSMALLINT,
) -> SQLRETURN {
    guard_with_handle(SQL_HANDLE_STMT, statement_handle, || {
        // SAFETY: forwarded from the caller.
        unsafe {
            column_privileges(
                statement_handle,
                [
                    (catalog_name.cast(), name_length1),
                    (schema_name.cast(), name_length2),
                    (table_name.cast(), name_length3),
                    (column_name.cast(), name_length4),
                ],
                true,
            )
        }
    })
}

/// Return the procedure columns that match the four catalog filters.
///
/// Shared by `SQLProcedureColumns` (ANSI) and `SQLProcedureColumnsW`: `wide`
/// selects the `SQLWCHAR`-unit reader, while the rest of the behavior is
/// identical.
///
/// This is sidecar-backed: the host forwards the filters verbatim in a
/// `get_procedure_columns` request and installs the returned `Result`/first
/// `Page` like a query execution, so `SQLFetch`/`SQLGetData`/`SQLNumResultCols`/
/// `SQLDescribeCol`/`SQLColAttribute` read it as usual. `CatalogName` is a
/// literal value and `SchemaName`/`ProcName`/`ColumnName` are string search
/// patterns, but the host does not interpret any of them. A null filter pointer
/// is unconstrained; a non-null filter carries its text (including a zero-length
/// string), and a negative length other than `SQL_NTS` is `SQL_ERROR`/`HY090`.
/// `SQL_ATTR_METADATA_ID` is not implemented and defaults to `SQL_FALSE`, so all
/// four names may be null and `HY009` does not apply. An open cursor is
/// `SQL_ERROR`/`24000` before any state change, and a successful call clears the
/// statement's prepared state. A stale handle or disconnected connection is
/// `SQL_INVALID_HANDLE`; a sidecar rejection is mapped from the operation reply;
/// an unexpected response is `HY000`; and a transport failure is `08S01` with
/// the sidecar shut down.
///
/// # Safety
///
/// Each non-null filter pointer must be readable for its length (ANSI bytes or
/// wide units), or NUL-terminated when its length is `SQL_NTS`.
unsafe fn procedure_columns(
    statement_handle: SQLHSTMT,
    filters: [(*const std::ffi::c_void, SQLSMALLINT); 4],
    wide: bool,
) -> SQLRETURN {
    let Some(stmt_id) = handles::from_handle(statement_handle) else {
        return SQL_INVALID_HANDLE;
    };
    let Some(stmt) = handles::get_stmt(handles::StmtId::from(stmt_id)) else {
        return SQL_INVALID_HANDLE;
    };
    let Some(dbc) = handles::get_dbc(stmt.connection()) else {
        return SQL_INVALID_HANDLE;
    };
    // A disconnected connection has no live statement handles; the same
    // condition SQLDisconnect leaves behind after invalidating them.
    if !dbc.is_connected() {
        return SQL_INVALID_HANDLE;
    }
    stmt.diags().clear();

    // The reference does not permit opening a catalog cursor over an open
    // one; the check comes before any state change.
    if stmt.ensure_no_open_cursor() != SQL_SUCCESS {
        return SQL_ERROR;
    }

    let [
        (catalog_name, name_length1),
        (schema_name, name_length2),
        (proc_name, name_length3),
        (column_name, name_length4),
    ] = filters;

    // Read the filters left to right. Each null pointer is unconstrained; a
    // non-null pointer carries its text, and a negative length other than
    // SQL_NTS is invalid.
    // SAFETY: the caller guarantees each non-null buffer is readable for its
    // length, or NUL-terminated for SQL_NTS.
    let read = if wide {
        // SAFETY: each non-null buffer is readable for its length, or
        // NUL-terminated for SQL_NTS.
        unsafe {
            (
                read_wide_filter(catalog_name.cast::<SQLWCHAR>(), name_length1),
                read_wide_filter(schema_name.cast::<SQLWCHAR>(), name_length2),
                read_wide_filter(proc_name.cast::<SQLWCHAR>(), name_length3),
                read_wide_filter(column_name.cast::<SQLWCHAR>(), name_length4),
            )
        }
    } else {
        // SAFETY: each non-null buffer is readable for its length, or
        // NUL-terminated for SQL_NTS.
        unsafe {
            (
                read_filter(catalog_name.cast::<SQLCHAR>(), name_length1),
                read_filter(schema_name.cast::<SQLCHAR>(), name_length2),
                read_filter(proc_name.cast::<SQLCHAR>(), name_length3),
                read_filter(column_name.cast::<SQLCHAR>(), name_length4),
            )
        }
    };
    let filters = match read {
        (Ok(catalog), Ok(schema), Ok(proc), Ok(column)) => handles::ProcedureColumnFilters {
            catalog,
            schema,
            proc,
            column,
        },
        _ => {
            stmt.diags()
                .set("HY090", 0, "Invalid string or buffer length");
            return SQL_ERROR;
        }
    };

    let Some(env) = handles::get_env(dbc.env()) else {
        stmt.diags()
            .set("08001", 0, "The environment is not available");
        return SQL_ERROR;
    };

    // A catalog call replaces the statement's query and result state. A
    // request failure leaves the statement idle; a validation failure
    // leaves the previous state unchanged.
    stmt.begin_catalog_call();

    match env.request_with_refresh(
        &dbc,
        |connection_id| {
            request::Body::GetProcedureColumns(filters.request(
                connection_id,
                WireStmtId::from(stmt_id).get(),
                stmt.page_rows(),
                HOST_PAGE_BYTES,
            ))
        },
        dbc.attributes().connection_timeout(),
    ) {
        Ok(response::Body::Operation(operation)) if operation_succeeded(&operation) => {
            install_catalog_reply(&stmt, &env, operation, "get_procedure_columns")
        }
        Ok(response::Body::Operation(operation)) => handle_statement_operation(&stmt, &operation),
        Ok(_) => {
            stmt.diags().set(
                "HY000",
                0,
                "The sidecar returned an unexpected response to get_procedure_columns",
            );
            SQL_ERROR
        }
        Err(error) => handle_request_failure(
            stmt.diags(),
            &env,
            &error,
            "HYT01",
            "08S01",
            "Sidecar communication failed",
        ),
    }
}

/// Return the procedure columns that match the four ANSI catalog filters.
///
/// The four name pointers are `SQLCHAR *` and `NameLength1..4` count bytes in
/// the active code page. `CatalogName` is a literal value and
/// `SchemaName`/`ProcName`/`ColumnName` are string search patterns; a null
/// pointer leaves that dimension unconstrained. See [`procedure_columns`] for
/// the shared behavior.
#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn SQLProcedureColumns(
    statement_handle: SQLHSTMT,
    catalog_name: *mut SQLCHAR,
    name_length1: SQLSMALLINT,
    schema_name: *mut SQLCHAR,
    name_length2: SQLSMALLINT,
    proc_name: *mut SQLCHAR,
    name_length3: SQLSMALLINT,
    column_name: *mut SQLCHAR,
    name_length4: SQLSMALLINT,
) -> SQLRETURN {
    guard_with_handle(SQL_HANDLE_STMT, statement_handle, || {
        // SAFETY: forwarded from the caller.
        unsafe {
            procedure_columns(
                statement_handle,
                [
                    (catalog_name.cast(), name_length1),
                    (schema_name.cast(), name_length2),
                    (proc_name.cast(), name_length3),
                    (column_name.cast(), name_length4),
                ],
                false,
            )
        }
    })
}

/// Return the procedure columns that match the four wide catalog filters.
///
/// The four name pointers are `SQLWCHAR *` (UTF-16LE) and `NameLength1..4`
/// count `SQLWCHAR` units, not bytes. `CatalogName` is a literal value and
/// `SchemaName`/`ProcName`/`ColumnName` are string search patterns; a null
/// pointer leaves that dimension unconstrained and its length is ignored. See
/// [`procedure_columns`] for the shared behavior.
#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn SQLProcedureColumnsW(
    statement_handle: SQLHSTMT,
    catalog_name: *mut SQLWCHAR,
    name_length1: SQLSMALLINT,
    schema_name: *mut SQLWCHAR,
    name_length2: SQLSMALLINT,
    proc_name: *mut SQLWCHAR,
    name_length3: SQLSMALLINT,
    column_name: *mut SQLWCHAR,
    name_length4: SQLSMALLINT,
) -> SQLRETURN {
    guard_with_handle(SQL_HANDLE_STMT, statement_handle, || {
        // SAFETY: forwarded from the caller.
        unsafe {
            procedure_columns(
                statement_handle,
                [
                    (catalog_name.cast(), name_length1),
                    (schema_name.cast(), name_length2),
                    (proc_name.cast(), name_length3),
                    (column_name.cast(), name_length4),
                ],
                true,
            )
        }
    })
}

/// Set the name of the cursor associated with the statement.
///
/// This is host-local: the name is stored on the statement and no request is
/// sent to the sidecar. The handle and connection are validated like
/// `SQLExecDirect`: a stale token or a disconnected connection is
/// `SQL_INVALID_HANDLE`, a null `CursorName` pointer is `SQL_ERROR`/`HY009`,
/// and a negative `NameLength` other than `SQL_NTS` is `SQL_ERROR`/`HY090`.
/// `SQL_NTS` reads to the NUL; a non-negative length selects that ANSI byte
/// prefix. The name content and state rules are
/// [`handles::Statement::set_cursor_name`]'s:
/// an executed or cursor-positioned statement is `24000`, an empty, reserved
/// (`SQLCUR`/`SQL_CUR`), or over-long name is `34000`, and a name already held
/// by another live statement on the connection is `3C000`. A successful rename
/// replaces the stored name; a failed call leaves it unchanged. The name
/// survives prepare, execute, and cursor close and is released when the
/// statement is freed.
#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn SQLSetCursorName(
    statement_handle: SQLHSTMT,
    cursor_name: *mut SQLCHAR,
    name_length: SQLSMALLINT,
) -> SQLRETURN {
    guard_with_handle(SQL_HANDLE_STMT, statement_handle, || {
        let Some(stmt_id) = handles::from_handle(statement_handle) else {
            return SQL_INVALID_HANDLE;
        };
        let Some(stmt) = handles::get_stmt(handles::StmtId::from(stmt_id)) else {
            return SQL_INVALID_HANDLE;
        };
        let Some(dbc) = handles::get_dbc(stmt.connection()) else {
            return SQL_INVALID_HANDLE;
        };
        // A disconnected connection has no live statement handles; the same
        // condition SQLDisconnect leaves behind after invalidating them.
        if !dbc.is_connected() {
            return SQL_INVALID_HANDLE;
        }
        stmt.diags().clear();

        if cursor_name.is_null() {
            stmt.diags().set("HY009", 0, "Invalid use of null pointer");
            return SQL_ERROR;
        }

        if name_length < 0 && name_length != SQL_NTS {
            stmt.diags()
                .set("HY090", 0, "Invalid string or buffer length");
            return SQL_ERROR;
        }

        // SAFETY: the caller guarantees the buffer is readable for
        // `name_length` bytes, or NUL-terminated for SQL_NTS.
        let name = match unsafe { read_string(cursor_name, SQLINTEGER::from(name_length)) } {
            Ok(name) => name,
            Err(error) => {
                stmt.diags().set(
                    "HY090",
                    0,
                    format!("Invalid string or buffer length: {error}"),
                );
                return SQL_ERROR;
            }
        };

        stmt.set_cursor_name(&dbc, stmt_id, &name)
    })
}

/// Set the name of the cursor associated with the statement, wide form.
///
/// This is host-local like `SQLSetCursorName`; `CursorName` is UTF-16LE and
/// `NameLength` counts `SQLWCHAR` (16-bit) units. The handle and connection are
/// validated like `SQLSetCursorName`: a stale token or a disconnected
/// connection is `SQL_INVALID_HANDLE`, a null `CursorName` pointer is
/// `SQL_ERROR`/`HY009`, and a negative `NameLength` other than `SQL_NTS` is
/// `SQL_ERROR`/`HY090`. `SQL_NTS` reads to the NUL; a non-negative length
/// selects that unit prefix. The name content and state rules are
/// [`handles::Statement::set_cursor_name_wide`]'s: the 128-unit maximum counts
/// `SQLWCHAR` units, and the rest matches the ANSI form.
#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn SQLSetCursorNameW(
    statement_handle: SQLHSTMT,
    cursor_name: *mut SQLWCHAR,
    name_length: SQLSMALLINT,
) -> SQLRETURN {
    guard_with_handle(SQL_HANDLE_STMT, statement_handle, || {
        let Some(stmt_id) = handles::from_handle(statement_handle) else {
            return SQL_INVALID_HANDLE;
        };
        let Some(stmt) = handles::get_stmt(handles::StmtId::from(stmt_id)) else {
            return SQL_INVALID_HANDLE;
        };
        let Some(dbc) = handles::get_dbc(stmt.connection()) else {
            return SQL_INVALID_HANDLE;
        };
        // A disconnected connection has no live statement handles; the same
        // condition SQLDisconnect leaves behind after invalidating them.
        if !dbc.is_connected() {
            return SQL_INVALID_HANDLE;
        }
        stmt.diags().clear();

        if cursor_name.is_null() {
            stmt.diags().set("HY009", 0, "Invalid use of null pointer");
            return SQL_ERROR;
        }

        if name_length < 0 && name_length != SQL_NTS {
            stmt.diags()
                .set("HY090", 0, "Invalid string or buffer length");
            return SQL_ERROR;
        }

        // SAFETY: the caller guarantees the buffer is readable for
        // `name_length` units, or NUL-terminated for SQL_NTS.
        let name = match unsafe { read_wide_string(cursor_name, SQLINTEGER::from(name_length)) } {
            Ok(name) => name,
            Err(error) => {
                stmt.diags().set(
                    "HY090",
                    0,
                    format!("Invalid string or buffer length: {error}"),
                );
                return SQL_ERROR;
            }
        };

        stmt.set_cursor_name_wide(&dbc, stmt_id, &name)
    })
}

/// Copy a cursor name into an ANSI output buffer without splitting an encoded
/// character.
///
/// The copy keeps the longest prefix of whole characters whose encoding fits in
/// `buffer_length - 1` bytes, then writes a NUL terminator. It returns
/// `SQL_SUCCESS_WITH_INFO` when the full encoded name was not copied and
/// `SQL_SUCCESS` when it was.
///
/// # Safety
///
/// `destination` must be valid for `buffer_length` writable bytes. A null
/// output pointer is handled by the caller before this function is reached.
unsafe fn write_ansi_whole_chars(
    destination: *mut SQLCHAR,
    buffer_length: SQLSMALLINT,
    name: &str,
) -> SQLRETURN {
    let capacity = (buffer_length as usize).saturating_sub(1);
    let mut prefix = String::new();
    let mut encoded_prefix = Vec::new();
    let mut fits = true;
    for character in name.chars() {
        let mut candidate = prefix.clone();
        candidate.push(character);
        let candidate_encoded = encode_ansi(&candidate);
        if candidate_encoded.len() > capacity {
            fits = false;
            break;
        }
        prefix = candidate;
        encoded_prefix = candidate_encoded;
    }

    if buffer_length > 0 {
        // SAFETY: the caller guarantees `buffer_length` writable bytes.
        unsafe {
            std::ptr::copy_nonoverlapping(
                encoded_prefix.as_ptr(),
                destination,
                encoded_prefix.len(),
            );
            *destination.add(encoded_prefix.len()) = 0;
        }
    }

    if fits {
        SQL_SUCCESS
    } else {
        SQL_SUCCESS_WITH_INFO
    }
}

/// Copy a cursor name into a wide output buffer, measured in `SQLWCHAR` units.
///
/// The copy keeps at most `buffer_length - 1` units, splitting a surrogate pair
/// that straddles that boundary, then writes a NUL terminator. It returns
/// `SQL_SUCCESS_WITH_INFO` whenever the full name was not copied (including a
/// zero or one-unit buffer) and `SQL_SUCCESS` when it was.
///
/// # Safety
///
/// `destination` must be valid for `buffer_length` writable units. A null
/// output pointer is handled by the caller before this function is reached.
unsafe fn write_wide_cursor_name(
    destination: *mut SQLWCHAR,
    buffer_length: SQLSMALLINT,
    name: &str,
) -> SQLRETURN {
    let encoded: Vec<SQLWCHAR> = name.encode_utf16().collect();
    let capacity = (buffer_length as usize).saturating_sub(1);
    let copied = encoded.len().min(capacity);

    if buffer_length > 0 {
        // SAFETY: the caller guarantees `buffer_length` writable units.
        unsafe {
            std::ptr::copy_nonoverlapping(encoded.as_ptr(), destination, copied);
            *destination.add(copied) = 0;
        }
    }

    if copied < encoded.len() {
        SQL_SUCCESS_WITH_INFO
    } else {
        SQL_SUCCESS
    }
}

/// Return the name of the cursor associated with the statement.
///
/// This is host-local: the name comes from the statement and no request is
/// sent to the sidecar. A stale token or a disconnected connection is
/// `SQL_INVALID_HANDLE`. `NameLengthPtr` receives the untruncated character
/// count. A negative `BufferLength` (including `SQL_NTS`) is `SQL_ERROR`/
/// `HY090`; a null `CursorName` writes no text and succeeds. The name is
/// truncated to the whole encoded characters that fit in `BufferLength - 1`
/// bytes plus a NUL whenever the full encoded name does not fit, which returns
/// `SQL_SUCCESS_WITH_INFO`/`01004`; an exact fit is `SQL_SUCCESS`. The stored
/// name survives prepare, execute, and cursor close; when the application never
/// called `SQLSetCursorName`, the statement's generated name (beginning
/// `SQL_CUR`) is reported.
#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn SQLGetCursorName(
    statement_handle: SQLHSTMT,
    cursor_name: *mut SQLCHAR,
    buffer_length: SQLSMALLINT,
    name_length: *mut SQLSMALLINT,
) -> SQLRETURN {
    guard_with_handle(SQL_HANDLE_STMT, statement_handle, || {
        let Some(stmt_id) = handles::from_handle(statement_handle) else {
            return SQL_INVALID_HANDLE;
        };
        let Some(stmt) = handles::get_stmt(handles::StmtId::from(stmt_id)) else {
            return SQL_INVALID_HANDLE;
        };
        let Some(dbc) = handles::get_dbc(stmt.connection()) else {
            return SQL_INVALID_HANDLE;
        };
        // A disconnected connection has no live statement handles; the same
        // condition SQLDisconnect leaves behind after invalidating them.
        if !dbc.is_connected() {
            return SQL_INVALID_HANDLE;
        }
        stmt.diags().clear();

        if buffer_length < 0 {
            stmt.diags()
                .set("HY090", 0, "Invalid string or buffer length");
            return SQL_ERROR;
        }

        let name = stmt.effective_cursor_name();
        // `NameLengthPtr` counts characters, excluding the terminator; the
        // ANSI buffer is encoded in the active code page.
        let full_length = name.chars().count().min(SQLSMALLINT::MAX as usize) as SQLSMALLINT;
        if !name_length.is_null() {
            // SAFETY: checked non-null above.
            unsafe { *name_length = full_length };
        }

        if cursor_name.is_null() {
            return SQL_SUCCESS;
        }

        // SAFETY: the caller guarantees `buffer_length` writable bytes and the
        // null pointer was handled above.
        let return_code = unsafe { write_ansi_whole_chars(cursor_name, buffer_length, &name) };
        if return_code == SQL_SUCCESS_WITH_INFO {
            stmt.diags()
                .set_warning("01004", 0, "String data, right truncated");
        }
        return_code
    })
}

/// Return the name of the cursor associated with the statement, wide form.
///
/// This is host-local like `SQLGetCursorName`; `CursorName` is UTF-16LE and
/// `BufferLength`/`NameLengthPtr` count `SQLWCHAR` (16-bit) units. A stale token
/// or a disconnected connection is `SQL_INVALID_HANDLE`. `NameLengthPtr`
/// receives the untruncated unit count. A negative `BufferLength` (including
/// `SQL_NTS`) is `SQL_ERROR`/`HY090`; a null `CursorName` writes no text and
/// succeeds. Truncation follows the captured unit-boundary rule: at most
/// `BufferLength - 1` units are copied (a surrogate pair straddling that
/// boundary is split) plus a NUL, and the call is
/// `SQL_SUCCESS_WITH_INFO`/`01004` whenever the full name does not fit,
/// including `BufferLength` 0 and 1. The stored name survives prepare, execute,
/// and cursor close; when the application never called `SQLSetCursorNameW`, the
/// statement's generated name (beginning `SQL_CUR`) is reported.
#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn SQLGetCursorNameW(
    statement_handle: SQLHSTMT,
    cursor_name: *mut SQLWCHAR,
    buffer_length: SQLSMALLINT,
    name_length: *mut SQLSMALLINT,
) -> SQLRETURN {
    guard_with_handle(SQL_HANDLE_STMT, statement_handle, || {
        let Some(stmt_id) = handles::from_handle(statement_handle) else {
            return SQL_INVALID_HANDLE;
        };
        let Some(stmt) = handles::get_stmt(handles::StmtId::from(stmt_id)) else {
            return SQL_INVALID_HANDLE;
        };
        let Some(dbc) = handles::get_dbc(stmt.connection()) else {
            return SQL_INVALID_HANDLE;
        };
        // A disconnected connection has no live statement handles; the same
        // condition SQLDisconnect leaves behind after invalidating them.
        if !dbc.is_connected() {
            return SQL_INVALID_HANDLE;
        }
        stmt.diags().clear();

        if buffer_length < 0 {
            stmt.diags()
                .set("HY090", 0, "Invalid string or buffer length");
            return SQL_ERROR;
        }

        let name = stmt.effective_cursor_name();
        // `NameLengthPtr` counts SQLWCHAR units, excluding the terminator.
        let full_length = name.encode_utf16().count().min(SQLSMALLINT::MAX as usize) as SQLSMALLINT;
        if !name_length.is_null() {
            // SAFETY: checked non-null above.
            unsafe { *name_length = full_length };
        }

        if cursor_name.is_null() {
            return SQL_SUCCESS;
        }

        // SAFETY: the caller guarantees `buffer_length` writable units and the
        // null pointer was handled above.
        let return_code = unsafe { write_wide_cursor_name(cursor_name, buffer_length, &name) };
        if return_code == SQL_SUCCESS_WITH_INFO {
            stmt.diags()
                .set_warning("01004", 0, "String data, right truncated");
        }
        return_code
    })
}

/// Close the cursor opened on the statement and discard pending results.
///
/// An open cursor sends `free_cursor` to the sidecar before the buffered
/// cursor is cleared; a failed release keeps it open. Closing when no cursor
/// is open stays host-local: `SQL_ERROR`/`24000` and no request. That
/// distinguishes it from `SQLFreeStmt(SQL_CLOSE)` (that option succeeds with
/// no cursor).
#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn SQLCloseCursor(statement_handle: SQLHSTMT) -> SQLRETURN {
    guard_with_handle(SQL_HANDLE_STMT, statement_handle, || {
        let Some(stmt_id) = handles::from_handle(statement_handle) else {
            return SQL_INVALID_HANDLE;
        };
        let Some(stmt) = handles::get_stmt(handles::StmtId::from(stmt_id)) else {
            return SQL_INVALID_HANDLE;
        };
        let Some(dbc) = handles::get_dbc(stmt.connection()) else {
            return SQL_INVALID_HANDLE;
        };
        // A disconnected connection has no live statement handles; the same
        // condition SQLDisconnect leaves behind after invalidating them.
        if !dbc.is_connected() {
            return SQL_INVALID_HANDLE;
        }
        stmt.diags().clear();
        if let Some(return_code) = need_data_gate(&stmt) {
            return return_code;
        }

        if stmt.lock_result().is_none() {
            stmt.diags().set(
                "24000",
                0,
                "Invalid cursor state: the statement has no open cursor",
            );
            return SQL_ERROR;
        }
        let Some(env) = handles::get_env(dbc.env()) else {
            return SQL_INVALID_HANDLE;
        };
        // Closing the cursor returns the statement to its prepared state (with
        // the prepare-time IRD) or, for a direct execute, to idle.
        release_cursor(&stmt, &dbc, &env, stmt_id)
    })
}

/// Close the cursor, release bindings or parameters, or drop the statement
/// handle.
///
/// `SQL_CLOSE` with an open cursor sends `free_cursor` and clears the buffer
/// only after the sidecar releases it; with no cursor it succeeds with no
/// effect and sends nothing.
#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn SQLFreeStmt(
    statement_handle: SQLHSTMT,
    option: SQLUSMALLINT,
) -> SQLRETURN {
    guard_with_handle(SQL_HANDLE_STMT, statement_handle, || {
        let Some(stmt_id) = handles::from_handle(statement_handle) else {
            return SQL_INVALID_HANDLE;
        };
        let Some(stmt) = handles::get_stmt(handles::StmtId::from(stmt_id)) else {
            return SQL_INVALID_HANDLE;
        };
        let Some(dbc) = handles::get_dbc(stmt.connection()) else {
            return SQL_INVALID_HANDLE;
        };
        // A disconnected connection has no live statement handles; the same
        // condition SQLDisconnect leaves behind after invalidating them.
        if !dbc.is_connected() {
            return SQL_INVALID_HANDLE;
        }
        stmt.diags().clear();

        match option {
            SQL_CLOSE => {
                // Closing an open cursor releases the sidecar cursor state and
                // discards pending results; a later SQLFetch finds no open
                // cursor (`HY010`). A prepared statement keeps its query and
                // returns to the prepared IRD. With no cursor open the option
                // has no effect and sends nothing.
                if stmt.lock_result().is_none() {
                    return SQL_SUCCESS;
                }
                let Some(env) = handles::get_env(dbc.env()) else {
                    return SQL_INVALID_HANDLE;
                };
                release_cursor(&stmt, &dbc, &env, stmt_id)
            }
            // Unbind every column; with nothing bound this still succeeds.
            SQL_UNBIND => {
                stmt.effective_ard().clear_bindings();
                SQL_SUCCESS
            }
            // Release every parameter binding; with nothing bound this still
            // succeeds. `SQL_DESC_COUNT` of the APD returns to 0.
            SQL_RESET_PARAMS => {
                stmt.effective_apd().clear_parameters();
                stmt.ipd().clear_parameters();
                SQL_SUCCESS
            }
            SQL_DROP => {
                // Release the sidecar statement and invalidate the token.
                notify_free_stmt(stmt_id);
                handles::free(SQL_HANDLE_STMT, statement_handle)
            }
            _ => {
                stmt.diags().set("HY092", 0, "Option type out of range");
                SQL_ERROR
            }
        }
    })
}

// -------------------------------------------------------------------------
// Statement attributes
// -------------------------------------------------------------------------

/// `SQLSetStmtAttr`: record one host-local statement attribute.
#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn SQLSetStmtAttr(
    statement_handle: SQLHSTMT,
    attribute: SQLINTEGER,
    value_pointer: SQLPOINTER,
    _string_length: SQLINTEGER,
) -> SQLRETURN {
    guard_with_handle(SQL_HANDLE_STMT, statement_handle, || {
        // SAFETY: the caller guarantees the handle and value pointer.
        unsafe { set_stmt_attr(statement_handle, attribute, value_pointer) }
    })
}

/// `SQLSetStmtAttrW`: the wide form of `SQLSetStmtAttr`.
///
/// Every statement attribute this host accepts is an integer or a pointer, so
/// the wide form is behaviorally identical to ANSI: `ValuePtr` is passed by
/// value and `StringLength` is ignored. There is no character path and
/// therefore no `HY009`/`HY090`/`01004` through an accepted attribute.
#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn SQLSetStmtAttrW(
    statement_handle: SQLHSTMT,
    attribute: SQLINTEGER,
    value_pointer: SQLPOINTER,
    _string_length: SQLINTEGER,
) -> SQLRETURN {
    guard_with_handle(SQL_HANDLE_STMT, statement_handle, || {
        // SAFETY: the caller guarantees the handle and value pointer.
        unsafe { set_stmt_attr(statement_handle, attribute, value_pointer) }
    })
}

/// Apply `SQLSetStmtAttr` to `SQL_ATTR_APP_ROW_DESC` or
/// `SQL_ATTR_APP_PARAM_DESC`.
///
/// `ValuePtr` is an `SQLHDESC`. `SQL_NULL_DESC` (the null handle) or the
/// statement's own implicit descriptor for that attribute reverts to the
/// implicit descriptor. Any other implicitly allocated descriptor is `HY017`,
/// and an explicitly allocated descriptor not on the statement's connection is
/// `HY024`. An explicit descriptor on the connection is associated with the
/// statement and reported by `SQLGetStmtAttr`.
fn set_app_descriptor(
    stmt: &handles::Statement,
    attribute: SQLINTEGER,
    value_pointer: SQLPOINTER,
) -> SQLRETURN {
    let Some(implicit) = stmt.implicit_descriptor_handle(attribute) else {
        return SQL_INVALID_HANDLE;
    };
    // SQL_NULL_DESC is the null handle: revert to the implicit descriptor.
    let Some(handle) = handles::from_handle(value_pointer as SQLHANDLE) else {
        stmt.clear_app_descriptor(attribute);
        return SQL_SUCCESS;
    };
    let Some(descriptor) = handles::get_desc(handles::DescId::from(handle)) else {
        stmt.diags().set(
            "HY024",
            0,
            "Invalid attribute value: ValuePtr is not a descriptor handle",
        );
        return SQL_ERROR;
    };
    if descriptor.kind().is_some() {
        // The statement's own implicit descriptor is the revert target; every
        // other implicitly allocated descriptor cannot be associated.
        if handle == implicit {
            stmt.clear_app_descriptor(attribute);
            return SQL_SUCCESS;
        }
        stmt.diags().set(
            "HY017",
            0,
            "Invalid use of an automatically allocated descriptor handle",
        );
        return SQL_ERROR;
    }
    if descriptor.parent() != DescriptorParent::Connection(stmt.connection()) {
        stmt.diags().set(
            "HY024",
            0,
            "Invalid attribute value: the descriptor is not on the statement's connection",
        );
        return SQL_ERROR;
    }
    stmt.associate_app_descriptor(attribute, handles::DescId::from(handle), descriptor);
    SQL_SUCCESS
}

/// Send one forwarded statement attribute request under the statement's
/// `SQL_ATTR_QUERY_TIMEOUT` deadline and return the reply (ADR 0012 decision 6).
///
/// The body is built after the channel is acquired, from the connection's
/// current sidecar id.
///
/// No registry or object lock is held across the round trip; the caller owns
/// the statement, connection, and environment handles.
fn attribute_reply(
    stmt: &handles::Statement,
    dbc: &handles::Connection,
    env: &handles::Environment,
    build: impl FnOnce(u64) -> request::Body,
) -> Result<AttributeResponse, SQLRETURN> {
    request_attribute(
        stmt.diags(),
        env,
        dbc,
        build,
        stmt.attributes().query_timeout(),
    )
}

/// Forward a statement attribute set to the sidecar by its raw identifier and
/// value (ADR 0012 decision 3); the sidecar owns the policy.
fn forward_set_attribute(
    stmt: &handles::Statement,
    dbc: &handles::Connection,
    env: &handles::Environment,
    statement_id: WireStmtId,
    attribute: SQLINTEGER,
    value_pointer: SQLPOINTER,
) -> SQLRETURN {
    let reply = attribute_reply(stmt, dbc, env, |connection_id| {
        request::Body::SetAttribute(SetAttributeRequest {
            scope: AttributeScope::Statement as i32,
            connection_id,
            statement_id: statement_id.get(),
            attribute,
            value: Some(set_attribute_request::Value::Integer(
                value_pointer as usize as u64,
            )),
        })
    });
    match reply {
        Ok(reply) => handle_attribute_reply(stmt.diags(), &reply),
        Err(code) => code,
    }
}

/// Forward a statement attribute get and return the reply's value. A success
/// reply without a value is malformed and `HY000`.
fn forward_get_attribute(
    stmt: &handles::Statement,
    dbc: &handles::Connection,
    env: &handles::Environment,
    statement_id: WireStmtId,
    attribute: SQLINTEGER,
) -> Result<AttributeValue, SQLRETURN> {
    let reply = attribute_reply(stmt, dbc, env, |connection_id| {
        request::Body::GetAttribute(GetAttributeRequest {
            scope: AttributeScope::Statement as i32,
            connection_id,
            statement_id: statement_id.get(),
            attribute,
        })
    })?;
    match handle_attribute_reply(stmt.diags(), &reply) {
        SQL_SUCCESS | SQL_SUCCESS_WITH_INFO => match reply.value {
            Some(attribute_response::Value::Integer(value)) => {
                Ok(AttributeValue::Integer(value as isize))
            }
            Some(attribute_response::Value::Text(text)) => Ok(AttributeValue::Text(text)),
            Some(attribute_response::Value::Null(_)) | None => {
                stmt.diags()
                    .set("HY000", 0, "The sidecar returned no attribute value");
                Err(SQL_ERROR)
            }
        },
        code => Err(code),
    }
}

/// Shared body of `SQLSetStmtAttr` / `SQLSetStmtAttrW`.
unsafe fn set_stmt_attr(
    statement_handle: SQLHSTMT,
    attribute: SQLINTEGER,
    value_pointer: SQLPOINTER,
) -> SQLRETURN {
    let Some(stmt_id) = handles::from_handle(statement_handle) else {
        return SQL_INVALID_HANDLE;
    };
    let Some(stmt) = handles::get_stmt(handles::StmtId::from(stmt_id)) else {
        return SQL_INVALID_HANDLE;
    };
    let Some(dbc) = handles::get_dbc(stmt.connection()) else {
        return SQL_INVALID_HANDLE;
    };
    if !dbc.is_connected() {
        return SQL_INVALID_HANDLE;
    }
    stmt.diags().clear();
    if let Some(return_code) = need_data_gate(&stmt) {
        return return_code;
    }

    // The implementation descriptors are read-only: they are allocated and
    // owned by the statement, so binding one is invalid use of an
    // automatically allocated descriptor handle.
    if matches!(attribute, SQL_ATTR_IMP_ROW_DESC | SQL_ATTR_IMP_PARAM_DESC) {
        stmt.diags().set(
            "HY017",
            0,
            "Invalid use of an automatically allocated descriptor handle",
        );
        return SQL_ERROR;
    }

    // The application descriptors accept an explicitly allocated descriptor on
    // the statement's connection. A null handle or the statement's own implicit
    // handle reverts to the implicit descriptor; any other implicit descriptor
    // is HY017 and an explicit descriptor from another connection is HY024.
    if matches!(attribute, SQL_ATTR_APP_ROW_DESC | SQL_ATTR_APP_PARAM_DESC) {
        return set_app_descriptor(&stmt, attribute, value_pointer);
    }

    // The reference forbids changing these cursor-shaping attributes while
    // a cursor is open (`24000`) or a statement is prepared (`HY011`). The
    // host accepts only the values it supports (the defaults, plus static
    // when the sidecar advertises it), but the sequencing rule holds for a
    // set to the current value too.
    if matches!(
        attribute,
        SQL_ATTR_CONCURRENCY
            | SQL_ATTR_CURSOR_TYPE
            | SQL_ATTR_SIMULATE_CURSOR
            | SQL_ATTR_USE_BOOKMARKS
    ) {
        if stmt.lock_result().is_some() {
            stmt.diags().set(
                "24000",
                0,
                "Invalid cursor state: the attribute cannot be set while a cursor is open",
            );
            return SQL_ERROR;
        }
        if stmt.is_prepared() {
            stmt.diags().set(
                "HY011",
                0,
                "Attribute cannot be set now: the statement is prepared",
            );
            return SQL_ERROR;
        }
    }

    // The row binding orientation, its offset, the rowset size, and the two
    // rowset output pointers live in the statement's application descriptors,
    // so `SQLSetStmtAttr` and `SQLSetDescField` share one store. The ARD
    // attributes follow the currently associated ARD; the IRD output pointers
    // stay on the implicit IRD. All take effect on the next fetch and have no
    // cursor/prepared gate.
    let ard = stmt.effective_ard();
    match attribute {
        SQL_ATTR_ROW_BIND_TYPE => {
            return match attributes::set_row_bind_type(&ard, value_pointer as isize) {
                Ok(AttributeSet::Applied) => SQL_SUCCESS,
                Ok(AttributeSet::Substituted(message)) => {
                    stmt.diags().push("01S02", 0, message);
                    SQL_SUCCESS_WITH_INFO
                }
                Err(error) => set_attribute_error(stmt.diags(), &error),
            };
        }
        SQL_ATTR_ROW_BIND_OFFSET_PTR => {
            attributes::set_row_bind_offset_ptr(&ard, value_pointer as usize);
            return SQL_SUCCESS;
        }
        SQL_ATTR_ROW_ARRAY_SIZE | SQL_ROWSET_SIZE => {
            return match attributes::set_row_array_size(&ard, value_pointer as isize) {
                Ok(_) => SQL_SUCCESS,
                Err(error) => set_attribute_error(stmt.diags(), &error),
            };
        }
        SQL_ATTR_ROW_STATUS_PTR => {
            attributes::set_row_status_ptr(stmt.ird(), value_pointer as usize);
            return SQL_SUCCESS;
        }
        SQL_ATTR_ROWS_FETCHED_PTR => {
            attributes::set_rows_fetched_ptr(stmt.ird(), value_pointer as usize);
            return SQL_SUCCESS;
        }
        _ => {}
    }

    // Every remaining identifier is forwarded to the sidecar, which owns its
    // validation, storage, substitution, and readback (ADR 0012 decision 3).
    // The host never pre-checks a forwarded value; a rejection is mapped from
    // the reply.
    if !attributes::StatementAttributes::owns(attribute) {
        let Some(env) = handles::get_env(dbc.env()) else {
            stmt.diags()
                .set("08001", 0, "The environment is not available");
            return SQL_ERROR;
        };
        return forward_set_attribute(
            &stmt,
            &dbc,
            &env,
            WireStmtId::from(stmt_id),
            attribute,
            value_pointer,
        );
    }

    // Every statement attribute this host accepts is an integer (or a
    // pointer) passed by value in ValuePtr. A static cursor type is accepted
    // only when the connected sidecar advertised it (ADR 0010 decision 2).
    // `SQL_ATTR_MAX_ROWS` and `SQL_ATTR_KEYSET_SIZE` record the request but
    // keep the effective value the open cursor was installed with (ADR 0012
    // decision 2).
    let cursor_open = matches!(attribute, SQL_ATTR_MAX_ROWS | SQL_ATTR_KEYSET_SIZE)
        && stmt.lock_result().is_some();
    let static_supported =
        handles::get_env(dbc.env()).is_some_and(|env| env.capabilities().supports_static_cursor);
    let bookmarks_supported =
        handles::get_env(dbc.env()).is_some_and(|env| env.capabilities().bookmarks());
    let set_pos_supported = static_supported
        && handles::get_env(dbc.env()).is_some_and(|env| env.capabilities().supports_set_pos);
    match stmt.attributes().set(
        attribute,
        value_pointer as isize,
        CursorCapabilities {
            static_cursor: static_supported,
            bookmarks: bookmarks_supported,
            set_pos: set_pos_supported,
        },
        cursor_open,
    ) {
        Ok(AttributeSet::Applied) => SQL_SUCCESS,
        Ok(AttributeSet::Substituted(message)) => {
            stmt.diags().push("01S02", 0, message);
            SQL_SUCCESS_WITH_INFO
        }
        Err(error) => set_attribute_error(stmt.diags(), &error),
    }
}

/// `SQLGetStmtAttr`: read one host-local statement attribute.
#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn SQLGetStmtAttr(
    statement_handle: SQLHSTMT,
    attribute: SQLINTEGER,
    value_pointer: SQLPOINTER,
    buffer_length: SQLINTEGER,
    string_length_pointer: *mut SQLINTEGER,
) -> SQLRETURN {
    guard_with_handle(SQL_HANDLE_STMT, statement_handle, || {
        // SAFETY: the caller guarantees the output buffers.
        unsafe {
            get_stmt_attr(
                statement_handle,
                attribute,
                value_pointer,
                buffer_length,
                string_length_pointer,
            )
        }
    })
}

/// `SQLGetStmtAttrW`: the wide form of `SQLGetStmtAttr`.
///
/// Every accepted statement attribute is an integer, so the wide form is
/// behaviorally identical to ANSI: it writes the ANSI C width and ignores
/// `BufferLength` and `StringLengthPtr`. There is no character path and
/// therefore no `01004`.
#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn SQLGetStmtAttrW(
    statement_handle: SQLHSTMT,
    attribute: SQLINTEGER,
    value_pointer: SQLPOINTER,
    buffer_length: SQLINTEGER,
    string_length_pointer: *mut SQLINTEGER,
) -> SQLRETURN {
    guard_with_handle(SQL_HANDLE_STMT, statement_handle, || {
        // SAFETY: the caller guarantees the output buffers.
        unsafe {
            get_stmt_attr(
                statement_handle,
                attribute,
                value_pointer,
                buffer_length,
                string_length_pointer,
            )
        }
    })
}

/// Shared body of `SQLGetStmtAttr` / `SQLGetStmtAttrW`.
///
/// # Safety
///
/// `value_pointer` must be null or writable for the attribute's output width,
/// and `string_length_pointer` must be null or writable.
unsafe fn get_stmt_attr(
    statement_handle: SQLHSTMT,
    attribute: SQLINTEGER,
    value_pointer: SQLPOINTER,
    buffer_length: SQLINTEGER,
    string_length_pointer: *mut SQLINTEGER,
) -> SQLRETURN {
    let Some(stmt_id) = handles::from_handle(statement_handle) else {
        return SQL_INVALID_HANDLE;
    };
    let Some(stmt) = handles::get_stmt(handles::StmtId::from(stmt_id)) else {
        return SQL_INVALID_HANDLE;
    };
    let Some(dbc) = handles::get_dbc(stmt.connection()) else {
        return SQL_INVALID_HANDLE;
    };
    if !dbc.is_connected() {
        return SQL_INVALID_HANDLE;
    }
    stmt.diags().clear();

    let value = if attribute == SQL_ATTR_ROW_BIND_TYPE {
        // The statement getter writes SQLUINTEGER (4 bytes), so a stored value
        // above SQLUINTEGER::MAX reads back its low 32 bits.
        AttributeValue::Integer(stmt.effective_ard().bind_type())
    } else if attribute == SQL_ATTR_ROW_BIND_OFFSET_PTR {
        AttributeValue::Integer(stmt.effective_ard().bind_offset_ptr() as isize)
    } else if attribute == SQL_ATTR_ROW_ARRAY_SIZE || attribute == SQL_ROWSET_SIZE {
        AttributeValue::Integer(stmt.effective_ard().array_size())
    } else if attribute == SQL_ATTR_ROW_STATUS_PTR {
        AttributeValue::Integer(stmt.ird().array_status_ptr() as isize)
    } else if attribute == SQL_ATTR_ROWS_FETCHED_PTR {
        AttributeValue::Integer(stmt.ird().rows_processed_ptr() as isize)
    } else if let Some(handle) = stmt.descriptor_handle(attribute) {
        // The four implicit descriptors are reachable through a stable token,
        // written at SQLULEN width.
        AttributeValue::Integer(handle as isize)
    } else if attribute == SQL_ATTR_ROW_NUMBER {
        match stmt.row_number() {
            Some(row) => AttributeValue::Integer(row as isize),
            None => {
                stmt.diags()
                    .set("24000", 0, "Invalid cursor state: no row is positioned");
                return SQL_ERROR;
            }
        }
    } else if attributes::StatementAttributes::owns(attribute) {
        match stmt.attributes().get(attribute) {
            Ok(value) => value,
            Err(error) => return set_attribute_error(stmt.diags(), &error),
        }
    } else {
        let Some(env) = handles::get_env(dbc.env()) else {
            stmt.diags()
                .set("08001", 0, "The environment is not available");
            return SQL_ERROR;
        };
        match forward_get_attribute(&stmt, &dbc, &env, WireStmtId::from(stmt_id), attribute) {
            Ok(value) => value,
            Err(code) => return code,
        }
    };
    // SAFETY: forwarded from the caller.
    unsafe {
        write_attribute_output(
            stmt.diags(),
            attribute,
            value,
            value_pointer,
            buffer_length,
            string_length_pointer,
            false,
        )
    }
}

// -------------------------------------------------------------------------
// Descriptor field access
// -------------------------------------------------------------------------

/// `SQLGetDescField` (ANSI): read one header or record field of a descriptor.
///
/// Host-local: the descriptor is host state and no sidecar frame is sent. A
/// header field's `RecNumber` is ignored, so any non-negative value reads the
/// header value; a negative `RecNumber` is still `07009`. Record fields are
/// addressed by a 1-based `RecNumber`; record 0 is the bookmark record, which
/// an APD or IPD rejects, the IRD gates on `SQL_ATTR_USE_BOOKMARKS` and an open
/// cursor, and an ARD or explicit application descriptor stores (ADR 0010
/// decision 14). Diagnostics post on the parent statement handle for an
/// implicit descriptor and on the descriptor handle for a standalone explicit
/// descriptor.
#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn SQLGetDescField(
    descriptor_handle: SQLHDESC,
    rec_number: SQLSMALLINT,
    field_identifier: SQLSMALLINT,
    value_pointer: SQLPOINTER,
    buffer_length: SQLINTEGER,
    string_length_pointer: *mut SQLINTEGER,
) -> SQLRETURN {
    guard_with_handle(SQL_HANDLE_DESC, descriptor_handle, || {
        // SAFETY: the caller guarantees the output buffers.
        unsafe {
            get_desc_field(
                descriptor_handle,
                rec_number,
                field_identifier,
                value_pointer,
                buffer_length,
                string_length_pointer,
                DescriptorTextWidth::Ansi,
            )
        }
    })
}

/// `SQLGetDescFieldW`: the wide form of `SQLGetDescField`.
///
/// Shares the ANSI field model and error rules. A character field is written as
/// UTF-16LE: `BufferLength` and `StringLengthPtr` count bytes, truncation keeps
/// `floor((BufferLength - 2) / 2)` whole units (an odd length is treated as a
/// byte count and a trailing lone high surrogate is kept, per the capture), and
/// a null `ValuePtr` writes no text but still reports the untruncated byte
/// count. Numeric and pointer fields ignore `BufferLength`. Diagnostics post on
/// the parent statement handle for an implicit descriptor and on the descriptor
/// handle for a standalone explicit descriptor.
#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn SQLGetDescFieldW(
    descriptor_handle: SQLHDESC,
    rec_number: SQLSMALLINT,
    field_identifier: SQLSMALLINT,
    value_pointer: SQLPOINTER,
    buffer_length: SQLINTEGER,
    string_length_pointer: *mut SQLINTEGER,
) -> SQLRETURN {
    guard_with_handle(SQL_HANDLE_DESC, descriptor_handle, || {
        // SAFETY: the caller guarantees the output buffers.
        unsafe {
            get_desc_field(
                descriptor_handle,
                rec_number,
                field_identifier,
                value_pointer,
                buffer_length,
                string_length_pointer,
                DescriptorTextWidth::Wide,
            )
        }
    })
}

/// How a character descriptor field is encoded at the output boundary.
#[derive(Clone, Copy)]
enum DescriptorTextWidth {
    /// Active-code-page bytes, `BufferLength`-1 bytes plus a NUL.
    Ansi,
    /// UTF-16LE bytes, `BufferLength` counted in bytes.
    Wide,
}

/// Shared body of `SQLGetDescField` and `SQLGetDescFieldW`.
///
/// # Safety
///
/// `value_pointer` must be null or writable for the field's documented width
/// (or `buffer_length` bytes for a character field), and
/// `string_length_pointer` must be null or writable.
#[allow(clippy::too_many_arguments)]
unsafe fn get_desc_field(
    descriptor_handle: SQLHDESC,
    rec_number: SQLSMALLINT,
    field_identifier: SQLSMALLINT,
    value_pointer: SQLPOINTER,
    buffer_length: SQLINTEGER,
    string_length_pointer: *mut SQLINTEGER,
    text_width: DescriptorTextWidth,
) -> SQLRETURN {
    let Some(desc_id) = handles::from_handle(descriptor_handle) else {
        return SQL_INVALID_HANDLE;
    };
    let Some(desc) = handles::get_desc(handles::DescId::from(desc_id)) else {
        return SQL_INVALID_HANDLE;
    };
    // A descriptor associated with a statement (the four implicit descriptors)
    // posts its diagnostics on the parent statement, where the reference says
    // SQLGetDiagRec reads them. A standalone explicit descriptor has no
    // statement handle, so it keeps its own sink.
    let statement = desc
        .kind()
        .and_then(|_| desc.parent().statement().and_then(handles::get_stmt));
    let diags = match &statement {
        Some(stmt) => stmt.diags(),
        None => &desc.diags,
    };
    diags.clear();

    let field = field_identifier as SQLUSMALLINT;
    let record_number = i32::from(rec_number);

    if is_header_field(field) {
        if record_number < 0 {
            diags.set("07009", 0, "Invalid descriptor index");
            return SQL_ERROR;
        }
        // The reference says a header field ignores RecNumber, so a header
        // value reads back whatever the record number (the out-of-range
        // SQL_NO_DATA rule applies to record fields only).
        if let Some(value) = desc.header_numeric(field) {
            // SAFETY: forwarded from the caller.
            return unsafe { write_descriptor_integer(field, value, value_pointer) };
        }
        if let Some(pointer) = desc.header_pointer(field) {
            // SAFETY: forwarded from the caller.
            return unsafe { write_descriptor_pointer(value_pointer, pointer) };
        }
        diags.set("HY091", 0, "Invalid descriptor field identifier");
        return SQL_ERROR;
    }

    if record_number < 0 {
        diags.set("07009", 0, "Invalid descriptor index");
        return SQL_ERROR;
    }
    // Record 0 is the bookmark record. An APD or IPD rejects it; the IRD
    // shapes it by the effective USE_BOOKMARKS mode and answers SQL_NO_DATA
    // until its cursor is open; an ARD or explicit application descriptor
    // always exposes the stored record (ADR 0010 decision 14).
    let bookmark = record_number == 0;
    let mut bookmark_mode = BookmarkMode::Off;
    if bookmark {
        match desc.kind() {
            Some(DescriptorKind::Ird) => {
                let Some(stmt) = desc.parent().statement().and_then(handles::get_stmt) else {
                    diags.set("HY007", 0, "Associated statement is not prepared");
                    return SQL_NO_DATA;
                };
                bookmark_mode = stmt.attributes().bookmark_mode();
                if bookmark_mode == BookmarkMode::Off {
                    diags.set("07009", 0, "Invalid descriptor index");
                    return SQL_ERROR;
                }
                if !(stmt.is_prepared() || stmt.row_count().is_some()) {
                    diags.set("HY007", 0, "Associated statement is not prepared");
                    return SQL_NO_DATA;
                }
                // The metadata is known after prepare/execute, but the record
                // itself exists only while the cursor is open.
                if stmt.lock_result().is_none() {
                    return SQL_NO_DATA;
                }
            }
            Some(DescriptorKind::Apd) | Some(DescriptorKind::Ipd) => {
                diags.set("07009", 0, "Invalid descriptor index");
                return SQL_ERROR;
            }
            Some(DescriptorKind::Ard) | None => {}
        }
    }
    // An IRD read needs a prepared or executed statement. A directly executed
    // statement returns to idle on SQLCloseCursor, so it also reports HY007.
    // The state check precedes the record-count check: an empty IRD before
    // prepare reports HY007 rather than a bare SQL_NO_DATA.
    if !bookmark && desc.kind() == Some(DescriptorKind::Ird) {
        let prepared_or_executed = desc
            .parent()
            .statement()
            .and_then(handles::get_stmt)
            .is_some_and(|stmt| stmt.is_prepared() || stmt.row_count().is_some());
        if !prepared_or_executed {
            diags.set("HY007", 0, "Associated statement is not prepared");
            return SQL_NO_DATA;
        }
    }
    if !bookmark && record_number as usize > desc.record_count() {
        return SQL_NO_DATA;
    }

    let record = if bookmark {
        desc.bookmark_record(bookmark_mode)
    } else {
        let Some(record) = desc.record(record_number as SQLUSMALLINT) else {
            return SQL_NO_DATA;
        };
        record
    };
    let kind = desc.kind();
    if bookmark {
        if let Some(value) = desc.bookmark_numeric(bookmark_mode, field) {
            // SAFETY: forwarded from the caller.
            return unsafe { write_descriptor_integer(field, value, value_pointer) };
        }
        if let Some(pointer) = desc.bookmark_pointer(field) {
            // SAFETY: forwarded from the caller.
            return unsafe { write_descriptor_pointer(value_pointer, pointer) };
        }
    } else {
        if let Some(value) = record.descriptor_numeric(kind, field) {
            // SAFETY: forwarded from the caller.
            return unsafe { write_descriptor_integer(field, value, value_pointer) };
        }
        if let Some(pointer) = record.pointer_attribute(kind, field) {
            // SAFETY: forwarded from the caller.
            return unsafe { write_descriptor_pointer(value_pointer, pointer) };
        }
    }
    if let Some(text) = record.character_attribute(field) {
        if buffer_length < 0 {
            diags.set("HY090", 0, "Invalid string or buffer length");
            return SQL_ERROR;
        }
        let return_code = match text_width {
            DescriptorTextWidth::Ansi => {
                // SAFETY: forwarded from the caller.
                unsafe {
                    write_output_string_whole_chars(
                        value_pointer.cast::<SQLCHAR>(),
                        buffer_length,
                        &text,
                        string_length_pointer,
                    )
                }
            }
            DescriptorTextWidth::Wide => {
                // SAFETY: forwarded from the caller.
                unsafe {
                    write_wide_output_string_bytes_whole_units(
                        value_pointer.cast::<SQLWCHAR>(),
                        buffer_length,
                        &text,
                        string_length_pointer,
                    )
                }
            }
        };
        if return_code == SQL_SUCCESS_WITH_INFO {
            diags.set_warning("01004", 0, "String data, right truncated");
        }
        return return_code;
    }

    diags.set("HY091", 0, "Invalid descriptor field identifier");
    SQL_ERROR
}

/// `SQLGetDescRec` (ANSI): read the per-record fields of one descriptor record.
///
/// Host-local: the descriptor is host state and no sidecar frame is sent. It
/// reports `SQL_DESC_NAME`, `SQL_DESC_TYPE`, `SQL_DESC_DATETIME_INTERVAL_CODE`,
/// `SQL_DESC_OCTET_LENGTH`, `SQL_DESC_PRECISION`, `SQL_DESC_SCALE`, and
/// `SQL_DESC_NULLABLE`; each field is written only when its output pointer is
/// non-null. `LengthPtr` carries `SQL_DESC_OCTET_LENGTH` on every descriptor
/// type, matching `SQLGetDescField`.
///
/// Record 0 is the bookmark record: it is `07009` on the APD and IPD, gated by
/// the effective bookmark mode and an open cursor on the IRD, and readable on
/// the ARD and an explicit descriptor (ADR 0010 decision 14). A negative
/// record is `07009`; a record past `SQL_DESC_COUNT` is `SQL_NO_DATA`.
/// An IRD whose statement is neither prepared nor executed is
/// `SQL_NO_DATA`/`HY007`, matching `SQLGetDescField`. A negative character
/// `BufferLength` is `HY090`, and truncation of the name is
/// `SQL_SUCCESS_WITH_INFO`/`01004`. Diagnostics post on the descriptor handle.
///
/// # Safety
///
/// Each output pointer must be null or writable for its documented width, and
/// `Name` must be null or writable for `BufferLength` bytes.
#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "system" fn SQLGetDescRec(
    descriptor_handle: SQLHDESC,
    rec_number: SQLSMALLINT,
    name: *mut SQLCHAR,
    buffer_length: SQLSMALLINT,
    string_length_pointer: *mut SQLSMALLINT,
    type_pointer: *mut SQLSMALLINT,
    sub_type_pointer: *mut SQLSMALLINT,
    length_pointer: *mut SQLLEN,
    precision_pointer: *mut SQLSMALLINT,
    scale_pointer: *mut SQLSMALLINT,
    nullable_pointer: *mut SQLSMALLINT,
) -> SQLRETURN {
    guard_with_handle(SQL_HANDLE_DESC, descriptor_handle, || {
        // SAFETY: the caller guarantees the output buffers.
        unsafe {
            get_desc_rec(
                descriptor_handle,
                rec_number,
                name,
                buffer_length,
                string_length_pointer,
                type_pointer,
                sub_type_pointer,
                length_pointer,
                precision_pointer,
                scale_pointer,
                nullable_pointer,
                false,
            )
        }
    })
}

/// `SQLGetDescRecW`: the wide form of `SQLGetDescRec`.
///
/// Shares the ANSI record model and error rules. `Name` is UTF-16LE and
/// `BufferLength`/`StringLengthPtr` count `SQLWCHAR` (16-bit unit) counts, not
/// bytes; truncation keeps `BufferLength - 1` whole units (a straddling
/// surrogate pair keeps its lone high surrogate, per the capture) and warns
/// `01004`. A null `Name` writes no text but still reports the untruncated unit
/// count. Diagnostics post on the descriptor handle.
///
/// # Safety
///
/// Each output pointer must be null or writable for its documented width, and
/// `Name` must be null or writable for `BufferLength` units.
#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "system" fn SQLGetDescRecW(
    descriptor_handle: SQLHDESC,
    rec_number: SQLSMALLINT,
    name: *mut SQLWCHAR,
    buffer_length: SQLSMALLINT,
    string_length_pointer: *mut SQLSMALLINT,
    type_pointer: *mut SQLSMALLINT,
    sub_type_pointer: *mut SQLSMALLINT,
    length_pointer: *mut SQLLEN,
    precision_pointer: *mut SQLSMALLINT,
    scale_pointer: *mut SQLSMALLINT,
    nullable_pointer: *mut SQLSMALLINT,
) -> SQLRETURN {
    guard_with_handle(SQL_HANDLE_DESC, descriptor_handle, || {
        // SAFETY: the caller guarantees the output buffers.
        unsafe {
            get_desc_rec(
                descriptor_handle,
                rec_number,
                name.cast::<SQLCHAR>(),
                buffer_length,
                string_length_pointer,
                type_pointer,
                sub_type_pointer,
                length_pointer,
                precision_pointer,
                scale_pointer,
                nullable_pointer,
                true,
            )
        }
    })
}

/// Shared body of `SQLGetDescRec` and `SQLGetDescRecW`.
///
/// # Safety
///
/// Every output pointer must be null or writable for its documented width.
#[allow(clippy::too_many_arguments)]
unsafe fn get_desc_rec(
    descriptor_handle: SQLHDESC,
    rec_number: SQLSMALLINT,
    name: *mut SQLCHAR,
    buffer_length: SQLSMALLINT,
    string_length_pointer: *mut SQLSMALLINT,
    type_pointer: *mut SQLSMALLINT,
    sub_type_pointer: *mut SQLSMALLINT,
    length_pointer: *mut SQLLEN,
    precision_pointer: *mut SQLSMALLINT,
    scale_pointer: *mut SQLSMALLINT,
    nullable_pointer: *mut SQLSMALLINT,
    wide: bool,
) -> SQLRETURN {
    let Some(desc_id) = handles::from_handle(descriptor_handle) else {
        return SQL_INVALID_HANDLE;
    };
    let Some(desc) = handles::get_desc(handles::DescId::from(desc_id)) else {
        return SQL_INVALID_HANDLE;
    };
    desc.diags.clear();

    let record_number = i32::from(rec_number);
    if record_number < 0 {
        desc.diags.set("07009", 0, "Invalid descriptor index");
        return SQL_ERROR;
    }
    // Record 0 is the bookmark record (ADR 0010 decision 14). An APD or IPD
    // rejects it; the IRD shapes it by the effective USE_BOOKMARKS mode and
    // answers SQL_NO_DATA until its cursor is open; an ARD or explicit
    // application descriptor always exposes the stored record.
    let bookmark = record_number == 0;
    let mut bookmark_mode = BookmarkMode::Off;
    if bookmark {
        match desc.kind() {
            Some(DescriptorKind::Ird) => {
                let Some(stmt) = desc.parent().statement().and_then(handles::get_stmt) else {
                    desc.diags
                        .set("HY007", 0, "Associated statement is not prepared");
                    return SQL_NO_DATA;
                };
                bookmark_mode = stmt.attributes().bookmark_mode();
                if bookmark_mode == BookmarkMode::Off {
                    desc.diags.set("07009", 0, "Invalid descriptor index");
                    return SQL_ERROR;
                }
                if !(stmt.is_prepared() || stmt.row_count().is_some()) {
                    desc.diags
                        .set("HY007", 0, "Associated statement is not prepared");
                    return SQL_NO_DATA;
                }
                if stmt.lock_result().is_none() {
                    return SQL_NO_DATA;
                }
            }
            Some(DescriptorKind::Apd) | Some(DescriptorKind::Ipd) => {
                desc.diags.set("07009", 0, "Invalid descriptor index");
                return SQL_ERROR;
            }
            Some(DescriptorKind::Ard) | None => {}
        }
    }
    // An IRD read needs a prepared or executed statement. A directly executed
    // statement returns to idle on SQLCloseCursor, so it also reports HY007.
    // The state check precedes the record-count check.
    if !bookmark && desc.kind() == Some(DescriptorKind::Ird) {
        let prepared_or_executed = desc
            .parent()
            .statement()
            .and_then(handles::get_stmt)
            .is_some_and(|stmt| stmt.is_prepared() || stmt.row_count().is_some());
        if !prepared_or_executed {
            desc.diags
                .set("HY007", 0, "Associated statement is not prepared");
            return SQL_NO_DATA;
        }
    }
    if !bookmark && record_number as usize > desc.record_count() {
        return SQL_NO_DATA;
    }

    let record = if bookmark {
        desc.bookmark_record(bookmark_mode)
    } else {
        let Some(record) = desc.record(record_number as SQLUSMALLINT) else {
            return SQL_NO_DATA;
        };
        record
    };

    let mut return_code = SQL_SUCCESS;
    let name_text = record
        .character_attribute(SQL_DESC_NAME)
        .unwrap_or_default();
    let name_code = if wide {
        // SAFETY: forwarded from the caller.
        unsafe {
            write_desc_rec_name_wide(
                name.cast::<SQLWCHAR>(),
                buffer_length,
                &name_text,
                string_length_pointer,
            )
        }
    } else {
        // SAFETY: forwarded from the caller.
        unsafe { write_desc_rec_name(name, buffer_length, &name_text, string_length_pointer) }
    };
    if name_code == SQL_ERROR {
        desc.diags
            .set("HY090", 0, "Invalid string or buffer length");
        return SQL_ERROR;
    }
    if name_code == SQL_SUCCESS_WITH_INFO {
        desc.diags
            .set_warning("01004", 0, "String data, right truncated");
        return_code = SQL_SUCCESS_WITH_INFO;
    }

    let numeric = |field: SQLUSMALLINT| {
        desc.desc_rec_numeric(&record, field).unwrap_or_default() as SQLSMALLINT
    };
    if !type_pointer.is_null() {
        // SAFETY: checked non-null above; the output is a SQLSMALLINT.
        unsafe { *type_pointer = numeric(SQL_DESC_TYPE) };
    }
    if !sub_type_pointer.is_null() {
        // SAFETY: checked non-null above; the output is a SQLSMALLINT.
        unsafe { *sub_type_pointer = numeric(SQL_DESC_DATETIME_INTERVAL_CODE) };
    }
    if !length_pointer.is_null() {
        // SAFETY: checked non-null above; the output is a SQLLEN.
        unsafe {
            *length_pointer = desc
                .desc_rec_numeric(&record, SQL_DESC_OCTET_LENGTH)
                .unwrap_or_default();
        }
    }
    if !precision_pointer.is_null() {
        // SAFETY: checked non-null above; the output is a SQLSMALLINT.
        unsafe { *precision_pointer = numeric(SQL_DESC_PRECISION) };
    }
    if !scale_pointer.is_null() {
        // SAFETY: checked non-null above; the output is a SQLSMALLINT.
        unsafe { *scale_pointer = numeric(SQL_DESC_SCALE) };
    }
    if !nullable_pointer.is_null() {
        // SAFETY: checked non-null above; the output is a SQLSMALLINT.
        unsafe { *nullable_pointer = numeric(SQL_DESC_NULLABLE) };
    }
    return_code
}

/// `SQLSetDescRec` (ANSI): write one descriptor record's binding fields.
///
/// Host-local: the descriptor is host state and no sidecar frame is sent. It
/// sets `SQL_DESC_TYPE`/`SQL_DESC_CONCISE_TYPE`, `SQL_DESC_OCTET_LENGTH`,
/// `SQL_DESC_PRECISION`, `SQL_DESC_SCALE`, and the data, octet-length, and
/// indicator pointers; a record past `SQL_DESC_COUNT` grows the count to it.
/// A null `DataPtr` on an ARD or an explicitly allocated descriptor releases
/// a 1-based record, so the count shrinks; on record 0 (the bookmark record of
/// an application descriptor) it unbinds the bookmark without changing the
/// count (ADR 0010 decision 14). A negative record and APD/IPD record 0 are
/// `07009`; an IRD is `HY016`. Diagnostics post on the descriptor handle.
///
/// # Safety
///
/// The three pointer arguments are stored as addresses; the caller owns any
/// buffer they refer to.
#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "system" fn SQLSetDescRec(
    descriptor_handle: SQLHDESC,
    rec_number: SQLSMALLINT,
    type_code: SQLSMALLINT,
    sub_type: SQLSMALLINT,
    length: SQLLEN,
    precision: SQLSMALLINT,
    scale: SQLSMALLINT,
    data_pointer: SQLPOINTER,
    string_length_pointer: *mut SQLLEN,
    indicator_pointer: *mut SQLLEN,
) -> SQLRETURN {
    guard_with_handle(SQL_HANDLE_DESC, descriptor_handle, || {
        set_desc_rec(
            descriptor_handle,
            rec_number,
            type_code,
            sub_type,
            length,
            precision,
            scale,
            data_pointer,
            string_length_pointer,
            indicator_pointer,
        )
    })
}

/// Shared body of `SQLSetDescRec`.
#[allow(clippy::too_many_arguments)]
fn set_desc_rec(
    descriptor_handle: SQLHDESC,
    rec_number: SQLSMALLINT,
    type_code: SQLSMALLINT,
    sub_type: SQLSMALLINT,
    length: SQLLEN,
    precision: SQLSMALLINT,
    scale: SQLSMALLINT,
    data_pointer: SQLPOINTER,
    string_length_pointer: *mut SQLLEN,
    indicator_pointer: *mut SQLLEN,
) -> SQLRETURN {
    let Some(desc_id) = handles::from_handle(descriptor_handle) else {
        return SQL_INVALID_HANDLE;
    };
    let Some(desc) = handles::get_desc(handles::DescId::from(desc_id)) else {
        return SQL_INVALID_HANDLE;
    };
    desc.diags.clear();

    let data_ptr = (!data_pointer.is_null()).then_some(data_pointer as usize);
    let octet_length_ptr =
        (!string_length_pointer.is_null()).then_some(string_length_pointer as usize);
    let indicator_ptr = (!indicator_pointer.is_null()).then_some(indicator_pointer as usize);

    match desc.set_desc_rec(
        i32::from(rec_number),
        type_code,
        sub_type,
        length,
        precision,
        scale,
        data_ptr,
        octet_length_ptr,
        indicator_ptr,
    ) {
        Ok(()) => SQL_SUCCESS,
        Err(error) => {
            set_descriptor_set_error(&desc.diags, error);
            SQL_ERROR
        }
    }
}

/// `SQLSetDescField` (ANSI): write one header or record field of a descriptor.
///
/// Host-local: the descriptor is host state and no sidecar frame is sent. An
/// integer field's value travels in `ValuePtr` itself (not a pointer to it) and
/// `BufferLength` is ignored. A character field reads `BufferLength` ANSI bytes
/// from `ValuePtr`; a null `ValuePtr` is an empty string. Diagnostics are posted
/// on the descriptor handle.
#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn SQLSetDescField(
    descriptor_handle: SQLHDESC,
    rec_number: SQLSMALLINT,
    field_identifier: SQLSMALLINT,
    value_pointer: SQLPOINTER,
    buffer_length: SQLINTEGER,
) -> SQLRETURN {
    guard_with_handle(SQL_HANDLE_DESC, descriptor_handle, || {
        // SAFETY: the caller guarantees the input buffer.
        unsafe {
            set_desc_field(
                descriptor_handle,
                rec_number,
                field_identifier,
                value_pointer,
                buffer_length,
                DescriptorTextWidth::Ansi,
            )
        }
    })
}

/// `SQLSetDescFieldW`: the wide form of `SQLSetDescField`.
///
/// Shares the ANSI field model: an integer field's value travels in `ValuePtr`
/// itself, a pointer field's address is in `ValuePtr`, and `BufferLength` is
/// ignored for both. A character field is UTF-16LE and its `BufferLength` is a
/// byte count: an odd byte count floors to whole units, `SQL_NTS` scans to the
/// NUL unit, and any other negative length is `HY090`. Diagnostics post on the
/// descriptor handle.
#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn SQLSetDescFieldW(
    descriptor_handle: SQLHDESC,
    rec_number: SQLSMALLINT,
    field_identifier: SQLSMALLINT,
    value_pointer: SQLPOINTER,
    buffer_length: SQLINTEGER,
) -> SQLRETURN {
    guard_with_handle(SQL_HANDLE_DESC, descriptor_handle, || {
        // SAFETY: the caller guarantees the input buffer.
        unsafe {
            set_desc_field(
                descriptor_handle,
                rec_number,
                field_identifier,
                value_pointer,
                buffer_length,
                DescriptorTextWidth::Wide,
            )
        }
    })
}

/// `SQLCopyDesc` (ANSI): copy every descriptor field from the source to the
/// target except `SQL_DESC_ALLOC_TYPE`.
///
/// Host-local: descriptors are host state and no sidecar frame is sent. The
/// target can be an application descriptor or an IPD; an IRD target is
/// `SQL_ERROR`/`HY016`. A source IRD whose statement is neither prepared nor
/// executed is `SQL_ERROR`/`HY007`; an IPD source is valid regardless. A null,
/// unknown, stale, or wrong-type source or target handle is
/// `SQL_INVALID_HANDLE` with no diagnostic. Diagnostics post on the target
/// descriptor handle.
#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn SQLCopyDesc(
    source_desc_handle: SQLHDESC,
    target_desc_handle: SQLHDESC,
) -> SQLRETURN {
    guard_with_handle(SQL_HANDLE_DESC, target_desc_handle, || {
        copy_desc(source_desc_handle, target_desc_handle)
    })
}

/// Shared body of `SQLCopyDesc`.
///
/// Both handles resolve through the registry, so the four statement-owned
/// implicit descriptor tokens are accepted alongside explicit descriptors.
fn copy_desc(source_desc_handle: SQLHDESC, target_desc_handle: SQLHDESC) -> SQLRETURN {
    let Some(source_id) = handles::from_handle(source_desc_handle) else {
        return SQL_INVALID_HANDLE;
    };
    let Some(target_id) = handles::from_handle(target_desc_handle) else {
        return SQL_INVALID_HANDLE;
    };
    let Some(source) = handles::get_desc(handles::DescId::from(source_id)) else {
        return SQL_INVALID_HANDLE;
    };
    let Some(target) = handles::get_desc(handles::DescId::from(target_id)) else {
        return SQL_INVALID_HANDLE;
    };
    target.diags.clear();

    // An IRD cannot be a copy target; the reference spells this out as HY016.
    if target.kind() == Some(DescriptorKind::Ird) {
        target
            .diags
            .set("HY016", 0, "Cannot modify an implementation row descriptor");
        return SQL_ERROR;
    }
    // An IRD source needs a prepared or executed statement. An IPD source has
    // no such gate.
    if source.kind() == Some(DescriptorKind::Ird) {
        let prepared_or_executed = source
            .parent()
            .statement()
            .and_then(handles::get_stmt)
            .is_some_and(|stmt| stmt.is_prepared() || stmt.row_count().is_some());
        if !prepared_or_executed {
            target
                .diags
                .set("HY007", 0, "Associated statement is not prepared");
            return SQL_ERROR;
        }
    }
    if source_id != target_id {
        // Copying `SQL_DESC_DATA_PTR` runs the target descriptor's consistency
        // check; the first inconsistent record aborts the call.
        if let Err(error) = target.copy_from(&source) {
            target.diags.set(error.sql_state(), 0, error.message());
            return SQL_ERROR;
        }
    }
    SQL_SUCCESS
}

/// Shared body of `SQLSetDescField` and `SQLSetDescFieldW`.
///
/// # Safety
///
/// For a character field, `value_pointer` must be null or readable for
/// `buffer_length` bytes (ANSI) or UTF-16LE bytes (wide), or NUL-terminated
/// when `buffer_length` is `SQL_NTS`.
unsafe fn set_desc_field(
    descriptor_handle: SQLHDESC,
    rec_number: SQLSMALLINT,
    field_identifier: SQLSMALLINT,
    value_pointer: SQLPOINTER,
    buffer_length: SQLINTEGER,
    text_width: DescriptorTextWidth,
) -> SQLRETURN {
    let Some(desc_id) = handles::from_handle(descriptor_handle) else {
        return SQL_INVALID_HANDLE;
    };
    let Some(desc) = handles::get_desc(handles::DescId::from(desc_id)) else {
        return SQL_INVALID_HANDLE;
    };
    desc.diags.clear();

    let field = field_identifier as SQLUSMALLINT;
    let Some(value_kind) = set_field_value_kind(field) else {
        desc.diags
            .set("HY091", 0, "Invalid descriptor field identifier");
        return SQL_ERROR;
    };

    let value = match value_kind {
        // An integer field's value is the `ValuePtr` value itself.
        DescriptorFieldValueKind::Integer => DescriptorFieldValue::Integer(value_pointer as isize),
        DescriptorFieldValueKind::Pointer => DescriptorFieldValue::Pointer(value_pointer as usize),
        DescriptorFieldValueKind::Text => {
            if buffer_length < 0 && buffer_length != SQLINTEGER::from(SQL_NTS) {
                desc.diags
                    .set("HY090", 0, "Invalid string or buffer length");
                return SQL_ERROR;
            }
            // The ANSI identifier-length rule is checked before the text is
            // read, and field validity outranks it. `SQLSetDescFieldW` keeps
            // its own (wide) rules, so the gate is ANSI-only.
            if matches!(text_width, DescriptorTextWidth::Ansi)
                && let Err(error) = desc.check_name_field(i32::from(rec_number), buffer_length)
            {
                set_descriptor_set_error(&desc.diags, error);
                return SQL_ERROR;
            }
            let text = match text_width {
                // SAFETY: forwarded from the caller; `read_string` validates the
                // length and bounds a `SQL_NTS` scan.
                DescriptorTextWidth::Ansi => unsafe {
                    read_string(value_pointer.cast::<SQLCHAR>(), buffer_length)
                },
                // `BufferLength` is a UTF-16LE byte count: floor an odd count to
                // whole units and pass `SQL_NTS` through to the bounded scan.
                DescriptorTextWidth::Wide => {
                    let units = if buffer_length == SQLINTEGER::from(SQL_NTS) {
                        buffer_length
                    } else {
                        buffer_length / std::mem::size_of::<SQLWCHAR>() as SQLINTEGER
                    };
                    // SAFETY: forwarded from the caller; `read_wide_string`
                    // validates the unit count and bounds a `SQL_NTS` scan.
                    unsafe { read_wide_string(value_pointer.cast::<SQLWCHAR>(), units) }
                }
            };
            match text {
                Ok(text) => DescriptorFieldValue::Text(text),
                Err(_) => {
                    desc.diags
                        .set("HY090", 0, "Invalid string or buffer length");
                    return SQL_ERROR;
                }
            }
        }
    };

    match desc.set_field(i32::from(rec_number), field, value) {
        Ok(()) => SQL_SUCCESS,
        Err(error) => {
            set_descriptor_set_error(&desc.diags, error);
            SQL_ERROR
        }
    }
}

/// Post the diagnostic a rejected descriptor write reports.
fn set_descriptor_set_error(diags: &crate::odbc::diag::DiagSink, error: DescriptorSetError) {
    diags.set(error.sql_state(), 0, error.message());
}

/// The C width an integer descriptor field's documented type names.
fn descriptor_field_width(field: SQLUSMALLINT) -> usize {
    match field {
        SQL_DESC_ALLOC_TYPE
        | SQL_DESC_COUNT
        | SQL_DESC_CONCISE_TYPE
        | SQL_DESC_TYPE
        | SQL_DESC_PRECISION
        | SQL_DESC_SCALE
        | SQL_DESC_DATETIME_INTERVAL_CODE
        | SQL_DESC_NULLABLE
        | SQL_DESC_UNSIGNED
        | SQL_DESC_SEARCHABLE
        | SQL_DESC_FIXED_PREC_SCALE
        | SQL_DESC_UNNAMED
        | SQL_DESC_PARAMETER_TYPE => std::mem::size_of::<SQLUSMALLINT>(),
        SQL_DESC_BIND_TYPE
        | SQL_DESC_AUTO_UNIQUE_VALUE
        | SQL_DESC_CASE_SENSITIVE
        | SQL_DESC_DISPLAY_SIZE
        | SQL_DESC_NUM_PREC_RADIX
        | SQL_DESC_UPDATABLE => std::mem::size_of::<SQLUINTEGER>(),
        _ => std::mem::size_of::<SQLULEN>(),
    }
}

/// Write an integer descriptor field at the documented C width.
///
/// # Safety
///
/// `value_pointer` must be null or writable for the field's documented width.
unsafe fn write_descriptor_integer(
    field: SQLUSMALLINT,
    value: SQLLEN,
    value_pointer: SQLPOINTER,
) -> SQLRETURN {
    if !value_pointer.is_null() {
        // SAFETY: the caller supplies a buffer of the documented width;
        // unaligned writes tolerate buffers that are not naturally aligned.
        unsafe {
            match descriptor_field_width(field) {
                width if width == std::mem::size_of::<SQLUSMALLINT>() => {
                    value_pointer
                        .cast::<SQLUSMALLINT>()
                        .write_unaligned(value as SQLUSMALLINT);
                }
                width if width == std::mem::size_of::<SQLUINTEGER>() => {
                    value_pointer
                        .cast::<SQLUINTEGER>()
                        .write_unaligned(value as SQLUINTEGER);
                }
                _ => {
                    value_pointer
                        .cast::<SQLULEN>()
                        .write_unaligned(value as SQLULEN);
                }
            }
        }
    }
    SQL_SUCCESS
}

/// Write a pointer descriptor field.
///
/// # Safety
///
/// `value_pointer` must be null or writable for a `SQLPOINTER`.
unsafe fn write_descriptor_pointer(value_pointer: SQLPOINTER, value: usize) -> SQLRETURN {
    if !value_pointer.is_null() {
        // SAFETY: the caller supplies a writable pointer-sized buffer.
        unsafe {
            value_pointer
                .cast::<SQLPOINTER>()
                .write_unaligned(value as SQLPOINTER);
        }
    }
    SQL_SUCCESS
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::odbc::convert::types::{
        SQL_C_DATE, SQL_C_LONG, SQL_C_SHORT, SQL_C_SLONG, SQL_C_TIME, SQL_C_TIMESTAMP,
        SQL_C_TINYINT, SQL_INTEGER, SQL_SMALLINT, SQL_TINYINT,
    };

    #[test]
    fn header_field_ignores_rec_number_on_ard_and_explicit_descriptor() {
        let env = handles::alloc_env();
        let dbc = handles::alloc_dbc(env, handles::WireConnId::new(1)).expect("dbc");
        let stmt = handles::alloc_stmt(dbc).expect("stmt");
        let ard = handles::get_stmt(stmt).expect("stmt").descriptor_handles()[0];
        let explicit = handles::alloc_desc(dbc).expect("explicit descriptor");

        // A header field ignores RecNumber, so record 7 reads SQL_DESC_COUNT.
        for handle in [ard, explicit.get()] {
            let mut value: SQLUSMALLINT = 1;
            // SAFETY: `value` is a writable SQLUSMALLINT buffer for COUNT.
            let return_code = unsafe {
                SQLGetDescField(
                    handles::to_handle(handle),
                    7,
                    SQL_DESC_COUNT as SQLSMALLINT,
                    std::ptr::addr_of_mut!(value).cast(),
                    0,
                    std::ptr::null_mut(),
                )
            };
            assert_eq!(return_code, SQL_SUCCESS);
            assert_eq!(value, 0);
        }

        assert_eq!(
            handles::free(SQL_HANDLE_STMT, handles::to_handle(stmt.get())),
            SQL_SUCCESS
        );
        assert_eq!(
            handles::free(SQL_HANDLE_DESC, handles::to_handle(explicit.get())),
            SQL_SUCCESS
        );
        assert_eq!(
            handles::free(SQL_HANDLE_DBC, handles::to_handle(dbc.get())),
            SQL_SUCCESS
        );
        assert_eq!(
            handles::free(SQL_HANDLE_ENV, handles::to_handle(env.get())),
            SQL_SUCCESS
        );
    }

    #[test]
    fn cursor_name_copy_keeps_whole_encoded_characters() {
        // Four characters cannot fit in two bytes under any ANSI code page,
        // because every encoded character is at least one byte. The expected
        // prefix is computed with the same active-code-page encoder, so the
        // assertion holds under any `CP_ACP`.
        let name = "aébc";
        let buffer_length: SQLSMALLINT = 3;
        let capacity = (buffer_length as usize) - 1;

        let mut buffer = vec![0xAAu8; buffer_length as usize];
        // SAFETY: `buffer` has `buffer_length` writable bytes.
        let return_code =
            unsafe { write_ansi_whole_chars(buffer.as_mut_ptr(), buffer_length, name) };

        let mut expected = Vec::new();
        let mut prefix = String::new();
        for character in name.chars() {
            let mut candidate = prefix.clone();
            candidate.push(character);
            let encoded = crate::platform::encode_ansi(&candidate);
            if encoded.len() > capacity {
                break;
            }
            prefix = candidate;
            expected = encoded;
        }

        let full = crate::platform::encode_ansi(name);
        assert!(
            full.len() > capacity,
            "the scenario needs a name whose encoding exceeds the buffer"
        );
        assert_eq!(&buffer[..expected.len()], expected.as_slice());
        assert_eq!(buffer[expected.len()], 0);
        assert_eq!(return_code, SQL_SUCCESS_WITH_INFO);
    }

    /// A connected connection with one statement, so `SQLBindParameter` passes
    /// its connection gate.
    fn connected_statement() -> (handles::EnvId, handles::DbcId, handles::StmtId) {
        let env = handles::alloc_env();
        let dbc = handles::alloc_dbc(env, handles::WireConnId::new(1)).expect("dbc");
        handles::get_dbc(dbc).expect("dbc").mark_connected();
        let stmt = handles::alloc_stmt(dbc).expect("stmt");
        (env, dbc, stmt)
    }

    fn free_connected_statement(env: handles::EnvId, dbc: handles::DbcId, stmt: handles::StmtId) {
        assert_eq!(
            handles::free(SQL_HANDLE_STMT, handles::to_handle(stmt.get())),
            SQL_SUCCESS
        );
        assert_eq!(
            handles::free(SQL_HANDLE_DBC, handles::to_handle(dbc.get())),
            SQL_SUCCESS
        );
        assert_eq!(
            handles::free(SQL_HANDLE_ENV, handles::to_handle(env.get())),
            SQL_SUCCESS
        );
    }

    #[test]
    fn catalog_pages_map_datetime_codes_and_binary_precision() {
        let env_id = handles::alloc_env();
        let env = handles::get_env(env_id).expect("env");
        let columns = [
            Column {
                name: "DATA_TYPE".to_owned(),
                ..Default::default()
            },
            Column {
                name: "COLUMN_SIZE".to_owned(),
                ..Default::default()
            },
        ];
        let cell = |value: i64| Cell {
            null: false,
            value: Some(flex_odbc_proto::Value {
                kind: Some(value::Kind::Integer(value)),
            }),
        };
        let mut page = Page {
            rows: vec![
                Row {
                    bookmark: 0,
                    cells: vec![cell(93), cell(23)],
                },
                Row {
                    bookmark: 0,
                    cells: vec![cell(8), cell(15)],
                },
                Row {
                    bookmark: 0,
                    cells: vec![cell(7), cell(7)],
                },
            ],
            has_more: false,
            ..Default::default()
        };

        // ODBC 3.x keeps the 3.x datetime code and passes the sidecar's
        // approximate-numeric COLUMN_SIZE through unchanged.
        map_catalog_page(&env, &columns, &mut page);
        assert_eq!(catalog_cell_integer(&page.rows[0].cells[0]), Some(93));
        assert_eq!(catalog_cell_integer(&page.rows[0].cells[1]), Some(23));
        assert_eq!(catalog_cell_integer(&page.rows[1].cells[1]), Some(15));
        assert_eq!(catalog_cell_integer(&page.rows[2].cells[1]), Some(7));

        // ODBC 2.x maps the datetime DATA_TYPE to 11 and the approximate-numeric
        // COLUMN_SIZE to the binary precision (SQL_DOUBLE 53, SQL_REAL 24).
        env.set_odbc_version(crate::odbc::SQL_OV_ODBC2);
        map_catalog_page(&env, &columns, &mut page);
        assert_eq!(catalog_cell_integer(&page.rows[0].cells[0]), Some(11));
        assert_eq!(catalog_cell_integer(&page.rows[0].cells[1]), Some(23));
        assert_eq!(catalog_cell_integer(&page.rows[1].cells[1]), Some(53));
        assert_eq!(catalog_cell_integer(&page.rows[2].cells[1]), Some(24));

        // A result without DATA_TYPE is untouched.
        let mut plain = page.clone();
        map_catalog_page(
            &env,
            &[Column {
                name: "COLUMN_SIZE".to_owned(),
                ..Default::default()
            }],
            &mut plain,
        );
        assert_eq!(plain, page);
        drop(env);
        assert_eq!(
            handles::free(SQL_HANDLE_ENV, handles::to_handle(env_id.get())),
            SQL_SUCCESS
        );
    }

    /// Scenario 2.13: the approximate-numeric `COLUMN_SIZE` binary mapping is
    /// an ODBC 2.x catalog-install step only. An ODBC 3.x application receives
    /// the sidecar's value byte for byte, so a non-53 `SQL_DOUBLE` size stays.
    #[test]
    fn catalog_approximate_numeric_size_passes_through_under_odbc3() {
        let env_id = handles::alloc_env();
        let env = handles::get_env(env_id).expect("env");
        let columns = [
            Column {
                name: "DATA_TYPE".to_owned(),
                ..Default::default()
            },
            Column {
                name: "COLUMN_SIZE".to_owned(),
                ..Default::default()
            },
        ];
        let cell = |value: i64| Cell {
            null: false,
            value: Some(flex_odbc_proto::Value {
                kind: Some(value::Kind::Integer(value)),
            }),
        };
        let mut page = Page {
            rows: vec![Row {
                bookmark: 0,
                cells: vec![cell(i64::from(SQL_DOUBLE)), cell(99)],
            }],
            has_more: false,
            ..Default::default()
        };

        map_catalog_page(&env, &columns, &mut page);
        assert_eq!(
            catalog_cell_integer(&page.rows[0].cells[1]),
            Some(99),
            "ODBC 3.x passes the sidecar's COLUMN_SIZE through unchanged"
        );

        env.set_odbc_version(crate::odbc::SQL_OV_ODBC2);
        map_catalog_page(&env, &columns, &mut page);
        assert_eq!(
            catalog_cell_integer(&page.rows[0].cells[1]),
            Some(53),
            "ODBC 2.x maps SQL_DOUBLE to the binary precision"
        );

        drop(env);
        assert_eq!(
            handles::free(SQL_HANDLE_ENV, handles::to_handle(env_id.get())),
            SQL_SUCCESS
        );
    }

    #[test]
    fn a_multi_row_parameter_array_is_rejected_before_any_request() {
        let (env, dbc, stmt) = connected_statement();
        let statement = handles::get_stmt(stmt).expect("stmt");
        let connection = handles::get_dbc(dbc).expect("dbc");
        // The gate applies only to a bound parameter; the reference ignores
        // the parameter-set size when nothing is bound.
        assert_eq!(
            bind_parameter(stmt, SQL_C_SLONG, SQL_INTEGER, 10, 0),
            SQL_SUCCESS
        );
        statement.effective_apd().set_array_size(2);

        let return_code = exec_direct(&connection, &statement, stmt.get(), "select 1".to_owned());

        assert_eq!(return_code, SQL_ERROR);
        assert_eq!(statement.diags().records()[0].state_str(), "HYC00");
        // The gate precedes execution state, so no result was installed.
        assert!(statement.lock_result().is_none());

        // A size of 0 or 1 keeps the single-row path.
        statement.effective_apd().set_array_size(0);
        assert_eq!(statement.effective_apd().array_size(), 0);
        free_connected_statement(env, dbc, stmt);
    }

    /// Bind parameter 1 with a live value buffer and indicator.
    fn bind_parameter(
        stmt: handles::StmtId,
        value_type: SQLSMALLINT,
        parameter_type: SQLSMALLINT,
        column_size: SQLULEN,
        decimal_digits: SQLSMALLINT,
    ) -> SQLRETURN {
        let mut value: i32 = 7;
        let mut indicator: SQLLEN = 4;
        // SAFETY: both buffers outlive the call and the statement token is live.
        unsafe {
            SQLBindParameter(
                handles::to_handle(stmt.get()),
                1,
                SQL_PARAM_INPUT,
                value_type,
                parameter_type,
                column_size,
                decimal_digits,
                std::ptr::addr_of_mut!(value).cast(),
                std::mem::size_of::<i32>() as SQLLEN,
                std::ptr::addr_of_mut!(indicator),
            )
        }
    }

    fn first_sql_state(stmt: handles::StmtId) -> String {
        handles::get_stmt(stmt)
            .expect("stmt")
            .diags()
            .records()
            .first()
            .map(|record| record.state_str().to_owned())
            .unwrap_or_default()
    }

    #[test]
    fn sqlsetposirow_is_sqlulen_and_64_bit() {
        assert_eq!(
            std::mem::size_of::<SQLSETPOSIROW>(),
            std::mem::size_of::<SQLULEN>()
        );
        assert_eq!(std::mem::size_of::<SQLSETPOSIROW>(), 8);
    }

    #[test]
    fn set_pos_accepts_a_row_number_wider_than_16_bits() {
        let (env, dbc, stmt_id) = connected_statement();
        let stmt = handles::get_stmt(stmt_id).expect("stmt");
        stmt.effective_ard().set_array_size(1);
        let result = flex_odbc_proto::Result {
            columns: vec![Column {
                name: "c".to_owned(),
                type_code: 4,
                column_size: 10,
                decimal_digits: 0,
                nullable: true,
                nullability: None,
            }],
        };
        let page = Page {
            rows: vec![Row {
                bookmark: 0,
                cells: vec![Cell {
                    null: false,
                    value: Some(flex_odbc_proto::Value {
                        kind: Some(value::Kind::Integer(1)),
                    }),
                }],
            }],
            has_more: false,
            first_row: 1,
            row_count: 1,
        };
        assert_eq!(
            install_result(&stmt, result, page, 0, CursorType::Static),
            SQL_SUCCESS
        );
        {
            let mut result = stmt.lock_result();
            let result_set = result.as_mut().expect("result set");
            result_set.cursor.set_position(RowsetPosition::At(1));
        }
        let mut status = [SQL_ROW_SUCCESS; 1];
        attributes::set_row_status_ptr(stmt.ird(), status.as_mut_ptr() as usize);

        // 0x1_0001 would truncate to row 1 with a 16-bit parameter; the full
        // width reaches the rowset bounds check and is HY107.
        let return_code = unsafe {
            set_pos(
                handles::to_handle(stmt_id.get()),
                0x1_0001usize,
                SQL_DELETE,
                SQL_LOCK_NO_CHANGE,
            )
        };
        assert_eq!(return_code, SQL_ERROR);
        assert_eq!(first_sql_state(stmt_id), "HY107");
        assert_eq!(status, [SQL_ROW_SUCCESS]);

        free_connected_statement(env, dbc, stmt_id);
    }

    #[test]
    fn bind_parameter_validates_column_size_only_for_mapped_types() {
        let (env, dbc, stmt) = connected_statement();

        // A character type maps ColumnSize to SQL_DESC_LENGTH, so an
        // unrepresentable value is HY104.
        assert_eq!(
            bind_parameter(stmt, SQL_C_CHAR, SQL_VARCHAR, SQLULEN::MAX, 0),
            SQL_ERROR
        );
        assert_eq!(first_sql_state(stmt), "HY104");

        // SQL_INTEGER ignores ColumnSize: the bind succeeds and records the
        // unused field's placeholder.
        assert_eq!(
            bind_parameter(stmt, SQL_C_SLONG, SQL_INTEGER, SQLULEN::MAX, 0),
            SQL_SUCCESS
        );
        let apd = handles::get_stmt(stmt).expect("stmt").effective_apd();
        assert_eq!(apd.bound_parameters()[0].1.column_size, 0);

        free_connected_statement(env, dbc, stmt);
    }

    #[test]
    fn bind_parameter_validates_decimal_digits_only_for_mapped_types() {
        let (env, dbc, stmt) = connected_statement();

        // SQL_DECIMAL maps DecimalDigits to SQL_DESC_SCALE, so a negative
        // value is HY104.
        assert_eq!(
            bind_parameter(stmt, SQL_C_CHAR, SQL_DECIMAL, 10, -1),
            SQL_ERROR
        );
        assert_eq!(first_sql_state(stmt), "HY104");

        // SQL_INTEGER ignores DecimalDigits: the bind succeeds.
        assert_eq!(
            bind_parameter(stmt, SQL_C_SLONG, SQL_INTEGER, 10, -1),
            SQL_SUCCESS
        );

        free_connected_statement(env, dbc, stmt);
    }

    #[test]
    fn bind_parameter_accepts_odbc2_temporal_c_types() {
        let (env, dbc, stmt) = connected_statement();

        // The ODBC 2.x C identifiers 9/10/11 are inside the known C-type set
        // and bind like their 3.x counterparts.
        for (value_type, parameter_type, column_size) in [
            (SQL_C_DATE, SQL_TYPE_DATE, 10),
            (SQL_C_TIME, SQL_TYPE_TIME, 8),
            (SQL_C_TIMESTAMP, SQL_TYPE_TIMESTAMP, 23),
        ] {
            assert_eq!(
                bind_parameter(stmt, value_type, parameter_type, column_size, 0),
                SQL_SUCCESS,
                "C type {value_type}"
            );
            let apd = handles::get_stmt(stmt).expect("stmt").effective_apd();
            assert_eq!(apd.bound_parameters()[0].1.value_type, value_type);
        }

        // An identifier outside the known set still fails the ValueType gate.
        for unknown in [-80, 9999] {
            assert_eq!(
                bind_parameter(stmt, unknown, SQL_TYPE_DATE, 10, 0),
                SQL_ERROR,
                "C type {unknown}"
            );
            assert_eq!(first_sql_state(stmt), "HY003", "C type {unknown}");
        }

        free_connected_statement(env, dbc, stmt);
    }

    #[test]
    fn bind_parameter_accepts_odbc2_numeric_c_types() {
        let (env, dbc, stmt) = connected_statement();

        // The ODBC 2.x numeric identifiers 4/5/-6 are in the parameter's known
        // C set and bind like their 3.x signed counterparts.
        for (value_type, parameter_type) in [
            (SQL_C_LONG, SQL_INTEGER),
            (SQL_C_SHORT, SQL_SMALLINT),
            (SQL_C_TINYINT, SQL_TINYINT),
        ] {
            assert_eq!(
                bind_parameter(stmt, value_type, parameter_type, 0, 0),
                SQL_SUCCESS,
                "C type {value_type}"
            );
            let apd = handles::get_stmt(stmt).expect("stmt").effective_apd();
            assert_eq!(apd.bound_parameters()[0].1.value_type, value_type);
        }

        // 3 and 6 are outside the parameter's known C set: the ValueType gate
        // still answers HY003.
        for unknown in [3, 6] {
            assert_eq!(
                bind_parameter(stmt, unknown, SQL_INTEGER, 0, 0),
                SQL_ERROR,
                "C type {unknown}"
            );
            assert_eq!(first_sql_state(stmt), "HY003", "C type {unknown}");
        }

        free_connected_statement(env, dbc, stmt);
    }

    #[test]
    fn bind_parameter_apd_reports_odbc2_temporal_c_type_fields() {
        let (env, dbc, stmt) = connected_statement();
        // The implicit APD is the effective APD; its registry token is the
        // second implicit descriptor handle.
        let apd =
            handles::to_handle(handles::get_stmt(stmt).expect("stmt").descriptor_handles()[1]);

        for (value_type, parameter_type, column_size, expected_octet_length) in [
            (SQL_C_DATE, SQL_TYPE_DATE, 10, 6),
            (SQL_C_TIME, SQL_TYPE_TIME, 8, 6),
            (SQL_C_TIMESTAMP, SQL_TYPE_TIMESTAMP, 23, 16),
        ] {
            assert_eq!(
                bind_parameter(stmt, value_type, parameter_type, column_size, 0),
                SQL_SUCCESS,
                "bind C type {value_type}"
            );

            let mut concise_type: SQLUSMALLINT = SQLUSMALLINT::MAX;
            // SAFETY: SQL_DESC_CONCISE_TYPE writes one SQLUSMALLINT.
            let return_code = unsafe {
                SQLGetDescField(
                    apd,
                    1,
                    SQL_DESC_CONCISE_TYPE as SQLSMALLINT,
                    std::ptr::addr_of_mut!(concise_type).cast(),
                    0,
                    std::ptr::null_mut(),
                )
            };
            assert_eq!(return_code, SQL_SUCCESS);
            assert_eq!(concise_type, SQLUSMALLINT::try_from(value_type).unwrap());

            let mut octet_length: SQLULEN = 0;
            // SAFETY: SQL_DESC_OCTET_LENGTH writes one SQLULEN.
            let return_code = unsafe {
                SQLGetDescField(
                    apd,
                    1,
                    SQL_DESC_OCTET_LENGTH as SQLSMALLINT,
                    std::ptr::addr_of_mut!(octet_length).cast(),
                    0,
                    std::ptr::null_mut(),
                )
            };
            assert_eq!(return_code, SQL_SUCCESS);
            assert_eq!(octet_length, expected_octet_length);
        }

        free_connected_statement(env, dbc, stmt);
    }

    #[test]
    fn bind_parameter_accepts_a_null_indicator_with_a_non_null_value() {
        let (env, dbc, stmt) = connected_statement();
        let mut value = b"buffer\0".to_vec();

        for kind in [SQL_PARAM_INPUT, SQL_PARAM_INPUT_OUTPUT, SQL_PARAM_OUTPUT] {
            // SAFETY: the value buffer outlives the call and the indicator is
            // null, so neither argument is dereferenced beyond the value's
            // NUL terminator.
            let return_code = unsafe {
                SQLBindParameter(
                    handles::to_handle(stmt.get()),
                    1,
                    kind,
                    SQL_C_CHAR,
                    SQL_VARCHAR,
                    20,
                    0,
                    value.as_mut_ptr().cast(),
                    value.len() as SQLLEN,
                    std::ptr::null_mut(),
                )
            };
            assert_eq!(return_code, SQL_SUCCESS, "kind {kind}");
        }

        free_connected_statement(env, dbc, stmt);
    }

    #[test]
    fn bind_parameter_rejects_a_null_value_and_indicator_except_output() {
        let (env, dbc, stmt) = connected_statement();

        for kind in [SQL_PARAM_INPUT, SQL_PARAM_INPUT_OUTPUT] {
            // SAFETY: both pointers are null, so the call dereferences neither.
            let return_code = unsafe {
                SQLBindParameter(
                    handles::to_handle(stmt.get()),
                    1,
                    kind,
                    SQL_C_CHAR,
                    SQL_VARCHAR,
                    20,
                    0,
                    std::ptr::null_mut(),
                    0,
                    std::ptr::null_mut(),
                )
            };
            assert_eq!(return_code, SQL_ERROR, "kind {kind}");
            assert_eq!(first_sql_state(stmt), "HY009");
        }

        // SQL_PARAM_OUTPUT with both pointers null discards the output value.
        // SAFETY: both pointers are null, so the call dereferences neither.
        let return_code = unsafe {
            SQLBindParameter(
                handles::to_handle(stmt.get()),
                1,
                SQL_PARAM_OUTPUT,
                SQL_C_CHAR,
                SQL_VARCHAR,
                20,
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
            )
        };
        assert_eq!(return_code, SQL_SUCCESS);

        free_connected_statement(env, dbc, stmt);
    }

    #[test]
    fn ird_nullability_reports_the_wire_tri_state_through_every_reader() {
        let (env, dbc, stmt) = connected_statement();
        let statement = handles::get_stmt(stmt).expect("stmt");
        let column = Column {
            name: "unknown_nullability".to_owned(),
            type_code: 4,
            column_size: 10,
            decimal_digits: 0,
            nullable: false,
            nullability: Some(i32::from(SQL_NULLABLE_UNKNOWN)),
        };
        assert!(statement.ird().materialize(std::slice::from_ref(&column)));
        statement.mark_executed(0);

        let mut name = [0u8; 64];
        let mut name_length: SQLSMALLINT = 0;
        let mut data_type: SQLSMALLINT = 0;
        let mut column_size: SQLULEN = 0;
        let mut decimal_digits: SQLSMALLINT = 0;
        let mut nullable: SQLSMALLINT = -1;
        // SAFETY: every output buffer is live for its documented width.
        let return_code = unsafe {
            SQLDescribeCol(
                handles::to_handle(stmt.get()),
                1,
                name.as_mut_ptr().cast(),
                name.len() as SQLSMALLINT,
                &mut name_length,
                &mut data_type,
                &mut column_size,
                &mut decimal_digits,
                &mut nullable,
            )
        };
        assert_eq!(return_code, SQL_SUCCESS);
        assert_eq!(nullable, SQL_NULLABLE_UNKNOWN);

        let mut attribute: SQLLEN = -1;
        // SAFETY: the numeric output pointer is live and the unused character
        // arguments are null.
        let return_code = unsafe {
            SQLColAttribute(
                handles::to_handle(stmt.get()),
                1,
                SQL_DESC_NULLABLE,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                &mut attribute,
            )
        };
        assert_eq!(return_code, SQL_SUCCESS);
        assert_eq!(attribute, SQLLEN::from(SQL_NULLABLE_UNKNOWN));

        let ird = handles::to_handle(statement.descriptor_handles()[2]);
        let mut field: SQLUSMALLINT = SQLUSMALLINT::MAX;
        // SAFETY: SQL_DESC_NULLABLE is a SQLUSMALLINT field and `field` is live.
        let return_code = unsafe {
            SQLGetDescField(
                ird,
                1,
                SQL_DESC_NULLABLE as SQLSMALLINT,
                std::ptr::addr_of_mut!(field).cast(),
                0,
                std::ptr::null_mut(),
            )
        };
        assert_eq!(return_code, SQL_SUCCESS);
        assert_eq!(field, SQLUSMALLINT::try_from(SQL_NULLABLE_UNKNOWN).unwrap());

        let mut desc_nullable: SQLSMALLINT = -1;
        // SAFETY: every output pointer is null except the nullable one, which
        // is live.
        let return_code = unsafe {
            SQLGetDescRec(
                ird,
                1,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                &mut desc_nullable,
            )
        };
        assert_eq!(return_code, SQL_SUCCESS);
        assert_eq!(desc_nullable, SQL_NULLABLE_UNKNOWN);

        free_connected_statement(env, dbc, stmt);
    }

    #[test]
    fn invalid_column_nullability_is_a_malformed_reply() {
        let (env, dbc, stmt) = connected_statement();
        let statement = handles::get_stmt(stmt).expect("stmt");
        let result = flex_odbc_proto::Result {
            columns: vec![Column {
                name: "bad".to_owned(),
                type_code: 4,
                column_size: 10,
                decimal_digits: 0,
                nullable: true,
                nullability: Some(7),
            }],
        };

        let return_code = install_result(
            &statement,
            result,
            Page::default(),
            0,
            CursorType::ForwardOnly,
        );

        assert_eq!(return_code, SQL_ERROR);
        assert_eq!(first_sql_state(stmt), "HY000");
        assert!(statement.lock_result().is_none(), "no result set");
        assert_eq!(statement.ird().record_count(), 0, "no IRD record");

        free_connected_statement(env, dbc, stmt);
    }

    #[test]
    fn data_at_execution_chunks_stop_at_the_total_request_limit() {
        let binding = |value: usize| ParameterBinding {
            value_type: 1,
            parameter_type: 12,
            parameter_kind: 1,
            value,
            buffer_length: 0,
            indicator: 1,
            column_size: 0,
            decimal_digits: 0,
            source_precision: 38,
            source_scale: 0,
        };
        let parameters: Vec<usize> = (1..=65).collect();
        let bindings = parameters
            .iter()
            .copied()
            .map(|n| (n, binding(n)))
            .collect();
        let mut state = handles::DataAtExecutionState::new(
            handles::DataAtExecutionTarget::Prepared,
            bindings,
            parameters,
        );

        // Each of the first 64 parameters fills exactly the 1 MiB per-parameter
        // cap, so 64 MiB is assembled with nothing yet rejected.
        let buffer = vec![b'x'; 1 << 20];
        for _ in 0..64 {
            assert!(matches!(
                state.advance(),
                handles::ParamDataStep::NeedData(_)
            ));
            put_data_chunk(
                &mut state,
                buffer.as_ptr() as SQLPOINTER,
                (1 << 20) as SQLLEN,
            )
            .expect("a 1 MiB chunk is within the per-parameter cap");
        }

        // The 65th 1 MiB chunk would push the request past the 64 MiB total.
        assert!(matches!(
            state.advance(),
            handles::ParamDataStep::NeedData(_)
        ));
        let error = put_data_chunk(
            &mut state,
            buffer.as_ptr() as SQLPOINTER,
            (1 << 20) as SQLLEN,
        )
        .expect_err("the 65th MiB exceeds the 64 MiB request limit");
        assert_eq!(error.sql_state, "HY090");
        assert_eq!(
            error.message,
            "the bound parameters exceed the 64 MiB request limit"
        );
    }

    #[test]
    fn wide_data_at_execution_chunks_shrink_on_the_wire_and_are_not_rejected() {
        let binding = |value: usize| ParameterBinding {
            value_type: SQL_C_WCHAR,
            parameter_type: SQL_VARCHAR,
            parameter_kind: 1,
            value,
            buffer_length: 0,
            indicator: 1,
            column_size: 1 << 20,
            decimal_digits: 0,
            source_precision: 38,
            source_scale: 0,
        };
        let parameters: Vec<usize> = (1..=65).collect();
        let bindings = parameters
            .iter()
            .copied()
            .map(|n| (n, binding(n)))
            .collect();
        let mut state = handles::DataAtExecutionState::new(
            handles::DataAtExecutionTarget::Prepared,
            bindings,
            parameters,
        );

        // Each parameter fills the 1 MiB raw cap with ASCII UTF-16LE, which
        // encodes to 512 KiB on the wire, so 65 of them fit in 64 MiB encoded.
        let buffer: Vec<u8> = (0..(1 << 19)).flat_map(|_| [0x78u8, 0x00]).collect();
        for _ in 0..65 {
            assert!(matches!(
                state.advance(),
                handles::ParamDataStep::NeedData(_)
            ));
            put_data_chunk(
                &mut state,
                buffer.as_ptr() as SQLPOINTER,
                (1 << 20) as SQLLEN,
            )
            .expect("ASCII UTF-16LE shrinks on the wire and is within the total");
        }
        assert_eq!(state.advance(), handles::ParamDataStep::Execute);

        // The final encoded-length check accepts the same total.
        let assembled = state.assembled_values();
        let values = unsafe {
            parameter::parameter_values_with_data_at_execution(
                &state.bindings,
                Some(&assembled),
                false,
                0,
            )
        };
        assert!(
            values.is_ok(),
            "the encoded request is within 64 MiB: {:?}",
            values.err()
        );
    }

    #[test]
    fn a_one_row_fetch_reuses_the_scratch_buffers() {
        use flex_odbc_proto::Value;

        let (env, dbc, stmt) = connected_statement();
        let statement = handles::get_stmt(stmt).expect("stmt");
        let result = flex_odbc_proto::Result {
            columns: vec![Column {
                name: "id".to_owned(),
                type_code: 4,
                column_size: 10,
                decimal_digits: 0,
                nullable: true,
                nullability: None,
            }],
        };
        let row = |value| Row {
            bookmark: 0,
            cells: vec![Cell {
                null: false,
                value: Some(Value {
                    kind: Some(flex_odbc_proto::value::Kind::Integer(value)),
                }),
            }],
        };
        let page = Page {
            rows: vec![row(1), row(2)],
            has_more: false,
            ..Default::default()
        };
        assert_eq!(
            install_result(&statement, result, page, 0, CursorType::ForwardOnly),
            SQL_SUCCESS
        );

        // SAFETY: the statement token is live and connected.
        assert_eq!(
            unsafe { SQLFetch(handles::to_handle(stmt.get())) },
            SQL_SUCCESS
        );
        let (first_outcomes, first_statuses) = statement.fetch_scratch_snapshot();
        // SAFETY: as above.
        assert_eq!(
            unsafe { SQLFetch(handles::to_handle(stmt.get())) },
            SQL_SUCCESS
        );
        let (second_outcomes, second_statuses) = statement.fetch_scratch_snapshot();

        assert_eq!(
            first_outcomes.0, second_outcomes.0,
            "the outcome capacity is reused"
        );
        assert_eq!(
            first_outcomes.1, second_outcomes.1,
            "the outcome buffer is reused"
        );
        assert_eq!(
            first_statuses.0, second_statuses.0,
            "the row-status capacity is reused"
        );
        assert_eq!(
            first_statuses.1, second_statuses.1,
            "the row-status buffer is reused"
        );

        free_connected_statement(env, dbc, stmt);
    }

    #[test]
    fn a_release_failure_keeps_the_page_only_when_the_transport_applied_fate() {
        use crate::error::IpcError;

        for error in [
            IpcError::Timeout { deadline_ms: 1 },
            IpcError::Aborted,
            IpcError::Server {
                request_id: 1,
                code: "HY000".to_owned(),
                message: String::new(),
            },
            IpcError::Reestablish("retry".to_owned()),
        ] {
            assert!(
                retains_result_after_release_failure(&error),
                "{error} is retryable, so the page is kept for a retry"
            );
        }

        for error in [
            IpcError::Closed,
            IpcError::Protocol("bad reply".to_owned()),
            IpcError::Unauthenticated,
        ] {
            assert!(
                !retains_result_after_release_failure(&error),
                "{error} is fatal, so the page is dropped"
            );
        }
    }

    /// A rejected static page must not leave its columns in the IRD: the
    /// prepare-time metadata stays, so `SQLNumResultCols` reports the prepared
    /// count rather than the rejected result's.
    #[test]
    fn install_result_leaves_no_ird_records_for_a_rejected_static_page() {
        let env = handles::alloc_env();
        let dbc = handles::alloc_dbc(env, handles::WireConnId::new(1)).expect("dbc");
        let stmt_id = handles::alloc_stmt(dbc).expect("stmt");
        let stmt = handles::get_stmt(stmt_id).expect("stmt");

        let prepared = [Column {
            name: "prepared".to_owned(),
            ..Default::default()
        }];
        assert!(stmt.ird().materialize(&prepared), "prepare-time IRD");

        // A rejected static page whose reply names two columns. The host must
        // not install them: the execute failed, so the statement stays
        // prepared with its prepare-time metadata.
        let rejected = flex_odbc_proto::Result {
            columns: vec![
                Column {
                    name: "prepared".to_owned(),
                    ..Default::default()
                },
                Column {
                    name: "rejected".to_owned(),
                    ..Default::default()
                },
            ],
        };
        let malformed_page = Page {
            rows: vec![Row::default()],
            has_more: false,
            first_row: 0,
            row_count: 1,
        };
        let return_code = install_result(&stmt, rejected, malformed_page, 0, CursorType::Static);

        assert_eq!(return_code, SQL_ERROR, "the malformed page is rejected");
        assert_eq!(
            stmt.ird().records().len(),
            1,
            "the rejected result must not reach the IRD"
        );
        assert!(
            stmt.lock_result().is_none(),
            "a rejected page installs no cursor"
        );
        assert_eq!(
            stmt.diags()
                .records()
                .first()
                .map(|record| record.state_str()),
            Some("HY000")
        );

        assert_eq!(
            handles::free(SQL_HANDLE_STMT, handles::to_handle(stmt_id.get())),
            SQL_SUCCESS
        );
        assert_eq!(
            handles::free(SQL_HANDLE_DBC, handles::to_handle(dbc.get())),
            SQL_SUCCESS
        );
        assert_eq!(
            handles::free(SQL_HANDLE_ENV, handles::to_handle(env.get())),
            SQL_SUCCESS
        );
    }

    /// While a statement is in `SQL_NEED_DATA`, every entrypoint that would
    /// start a new operation or change state is `HY010`. The prepared query and
    /// installed result set make each call otherwise succeed, so the assertion
    /// pins the gate and not an incidental sequence error.
    #[test]
    fn need_data_blocks_the_statement_entrypoints() {
        let (env, dbc, stmt) = connected_statement();
        let statement = handles::get_stmt(stmt).expect("stmt");
        statement.mark_prepared(
            "insert into customers (customer_id) values (?)".to_owned(),
            Vec::new(),
        );
        let enter_need_data = || {
            statement.begin_data_at_execution(handles::DataAtExecutionState::new(
                handles::DataAtExecutionTarget::Prepared,
                Vec::new(),
                vec![1],
            ));
        };
        let assert_gate = |what: &str, return_code: SQLRETURN| {
            assert_eq!(return_code, SQL_ERROR, "{what} must fail in need-data");
            assert_eq!(
                first_sql_state(stmt),
                "HY010",
                "{what} must post HY010 in need-data"
            );
        };

        // SAFETY: the statement token is live and the text buffers outlive the
        // calls. Each call is gated before it reads the buffer.
        unsafe {
            enter_need_data();
            let mut direct = b"select 1\0".to_vec();
            assert_gate(
                "SQLExecDirect",
                SQLExecDirect(
                    handles::to_handle(stmt.get()),
                    direct.as_mut_ptr(),
                    SQL_NTS as SQLINTEGER,
                ),
            );

            enter_need_data();
            let mut prepare = b"select 2\0".to_vec();
            assert_gate(
                "SQLPrepare",
                SQLPrepare(
                    handles::to_handle(stmt.get()),
                    prepare.as_mut_ptr(),
                    SQL_NTS as SQLINTEGER,
                ),
            );

            enter_need_data();
            assert_gate("SQLExecute", SQLExecute(handles::to_handle(stmt.get())));

            enter_need_data();
            assert_gate(
                "SQLBindParameter",
                bind_parameter(stmt, SQL_C_LONG, SQL_INTEGER, 0, 0),
            );

            enter_need_data();
            assert_gate(
                "SQLSetStmtAttr",
                SQLSetStmtAttr(
                    handles::to_handle(stmt.get()),
                    SQL_ATTR_QUERY_TIMEOUT,
                    1 as SQLPOINTER,
                    0,
                ),
            );
        }

        // A result set makes the remaining calls succeed without the gate.
        let result = flex_odbc_proto::Result {
            columns: vec![Column {
                name: "value".to_owned(),
                ..Default::default()
            }],
        };
        let page = Page {
            rows: vec![Row::default()],
            has_more: false,
            first_row: 0,
            row_count: 1,
        };
        assert_eq!(
            install_result(&statement, result, page, 0, CursorType::ForwardOnly),
            SQL_SUCCESS
        );
        {
            let mut guard = statement.lock_result();
            let result_set = guard.as_mut().expect("result set");
            let _ = result_set.cursor.advance();
        }

        // SAFETY: the statement token is live; the output buffers are valid.
        unsafe {
            enter_need_data();
            assert_gate("SQLFetch", SQLFetch(handles::to_handle(stmt.get())));

            enter_need_data();
            let mut value: i32 = 0;
            let mut indicator: SQLLEN = 0;
            assert_gate(
                "SQLGetData",
                SQLGetData(
                    handles::to_handle(stmt.get()),
                    1,
                    SQL_C_LONG,
                    std::ptr::addr_of_mut!(value).cast(),
                    std::mem::size_of::<i32>() as SQLLEN,
                    std::ptr::addr_of_mut!(indicator),
                ),
            );

            enter_need_data();
            assert_gate(
                "SQLCloseCursor",
                SQLCloseCursor(handles::to_handle(stmt.get())),
            );
        }

        // The need-data state is still active; the registry free does not gate
        // it (the FFI `SQLFreeHandle` gate is tested in `allocation.rs`).
        free_connected_statement(env, dbc, stmt);
    }

    #[test]
    fn invalid_statement_encoding_posts_22018() {
        let diags = crate::odbc::diag::DiagSink::new();
        assert_eq!(invalid_statement_encoding(&diags), SQL_ERROR);
        assert_eq!(diags.records()[0].state_str(), "22018");

        let diags = crate::odbc::diag::DiagSink::new();
        assert_eq!(
            normalize_wide_statement(&diags, &[b'S' as u16, 0xD800]).unwrap_err(),
            SQL_ERROR
        );
        assert_eq!(diags.records()[0].state_str(), "22018");
    }
}
