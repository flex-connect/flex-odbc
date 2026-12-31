//! Statement entrypoints: execute, fetch, get-data, metadata, and close/free.

use flex_odbc_proto::{
    AttributeResponse, AttributeScope, BulkOperation, BulkRequest, BulkRow, BulkRowResult, Cell,
    DescribeParamRequest, ExecDirectRequest, ExecuteRequest, FreeCursorRequest, FreeStmtRequest,
    GetAttributeRequest, MoreResultsRequest, OperationStatus, Page, PrepareRequest, Row,
    SetAttributeRequest, SetPosOperation, SetPosRequest, SetPosValue, attribute_response, request,
    response, set_attribute_request,
};

use crate::odbc::attributes::{AttributeSet, AttributeValue, CursorCapabilities};
use crate::odbc::binding::{ColumnBinding, NUMERIC_SOURCE_PRECISION_DEFAULT, ParameterBinding};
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
    DescriptorFieldValue, DescriptorFieldValueKind, DescriptorKind, DescriptorSetError,
    ParameterMetadata, is_header_field, set_field_value_kind,
};
use crate::odbc::diag::{STRING_TRUNCATED_MESSAGE, Severity, SqlState};
use crate::odbc::error::{OdbcError, SqlOk};
use crate::odbc::handles::{self, WireStmtId};
use crate::odbc::parameters;
use crate::odbc::result_set::{
    self, BookmarkMode, BoundRow, BoundRowLayout, CursorType, FetchMode, ResultSet, RowOutcome,
    RowsetPosition,
};
use crate::odbc::*;
use crate::platform::encode_ansi;
use crate::sidecar::NotifyOutcome;
use prost::Message as _;
use std::sync::Arc;

use super::catalog::{
    Ansi, ColumnPrivilegesCall, ColumnsCall, ForeignKeysCall, OdbcText, PrimaryKeysCall,
    ProcedureColumnsCall, ProceduresCall, RawArgs, SpecialColumnsCall, StatisticsCall,
    TablePrivilegesCall, TablesCall, Wide, read_filters, run_catalog,
};
use super::common::{
    DbcCtx, DescCtx, ResolveFailure, StmtCtx, finish_dbc, guard_with_handle, handle_operation,
    map_reply, operation_status, operation_succeeded, request_attribute, request_failure,
    resolve_env, set_attribute_error, write_attribute_output,
};
use super::strings::{
    read_statement_bytes, read_statement_wide_units, read_string, read_wide_string,
    write_output_string, write_output_string_whole_chars, write_wide_output_string,
    write_wide_output_string_bytes_whole_units,
};
use crate::odbc::handles::TEARDOWN_TIMEOUT;

pub(crate) use crate::odbc::stmt::{
    active_phase_gate, clear_statement_diags, executing_gate, handle_statement_operation,
    map_catalog_page, need_data_gate, streamed_phase_gate,
};

/// Resolve a statement handle and run `body` with the resolved context.
fn with_stmt(handle: SQLHSTMT, body: impl FnOnce(StmtCtx) -> SQLRETURN) -> SQLRETURN {
    let result = (|| -> Result<SQLRETURN, ResolveFailure> {
        let cx = StmtCtx::resolve(handle)?;
        if !cx.dbc.is_connected() {
            return Err(ResolveFailure(SQL_INVALID_HANDLE));
        }
        Ok(body(cx))
    })();
    match result {
        Ok(code) => code,
        Err(ResolveFailure(code)) => code,
    }
}

/// Install a successful sidecar-backed catalog reply.
///
/// A successful reply without `Result` column metadata is malformed: it must
/// not open a zero-column cursor, so it posts `HY000` and returns `SQL_ERROR`.
/// A missing `Page` with a present `Result` is a valid empty first page.
pub(super) fn install_catalog_reply(
    stmt: &handles::Statement,
    env: &handles::Environment,
    operation: flex_odbc_proto::OperationResponse,
    request: &str,
) -> SQLRETURN {
    if operation.result.is_none() {
        stmt.diags().set(
            SqlState::GeneralError,
            0,
            format!("The sidecar returned a successful response to {request} without a result"),
        );
        return SQL_ERROR;
    }
    // A SUCCESS_WITH_INFO reply installs its payload exactly like SUCCESS and
    // then returns the warning code with its diagnostic.
    let return_code = handle_operation(stmt.diags(), &operation);
    let result = operation.result.unwrap_or_default();
    // A successful catalog reply always opens a cursor, even when the filtered
    // list is empty.
    let mut page = operation.page.unwrap_or_default();
    let column_names: Vec<&str> = result
        .columns
        .iter()
        .map(|column| column.name.as_str())
        .collect();
    map_catalog_page(env, &column_names, &mut page);
    let static_supported = stmt.connection().capabilities().supports_static_cursor;
    let installed = stmt.install_catalog_result(result, page, static_supported);
    if installed != SQL_SUCCESS {
        return installed;
    }
    return_code
}

/// Best-effort `free_stmt` notification for a statement that is being dropped.
///
/// The reply and any IPC error are ignored; the local handle free decides the
/// return code. The send runs under the fixed teardown deadline, not the DBC
/// connection timeout, because the reply is discarded. A failed send (directly
/// or from a failed deferred write) records the statement on the connection so
/// it is resent before the connection's next request.
pub(super) fn notify_free_stmt(stmt: &handles::Statement) {
    let connection = Arc::clone(stmt.connection());
    let env = connection.env();
    let statement_id = WireStmtId::from(stmt.handle()).get();
    let recorder_connection = Arc::clone(&connection);
    let outcome = env.notify_with_orphan(
        "free_stmt",
        &connection,
        |connection_id| {
            request::Body::FreeStmt(FreeStmtRequest {
                connection_id,
                statement_id,
            })
        },
        Some(TEARDOWN_TIMEOUT),
        Box::new(move |_frame, error| {
            if error.is_some() {
                recorder_connection.record_pending_statement_free(statement_id);
            }
        }),
    );
    if matches!(outcome, NotifyOutcome::Failed(_)) {
        connection.record_pending_statement_free(statement_id);
    }
    env.record_teardown_failure("free_stmt", &outcome);
}

/// Release the sidecar cursor state for a statement whose buffered cursor is
/// open, and clear the buffer once the release succeeds.
///
/// `SQLCloseCursor` and `SQLFreeStmt(SQL_CLOSE)` send `free_cursor` only when
/// they hold a cursor. A sidecar error reply keeps the buffered cursor open
/// (so a retry can release it) and is mapped through `OperationResponse`; a
/// transport failure is `08S01` with the sidecar shut down and a missed
/// deadline is `HYT00`. A fatal transport failure (one where the transport did
/// not apply the error's fate, so the session shuts down) drops and closes the
/// buffered cursor before returning the diagnostic; retryable failures
/// (`Timeout`, `Aborted`, `Cancelled`, `Server`, `OversizeRequest`,
/// `Reestablish`) keep the buffered cursor for a retry. No object lock is held
/// across the round trip.
fn release_cursor(
    stmt: &handles::Statement,
    dbc: &handles::Connection,
    env: &handles::Environment,
    statement_id: handles::StmtId,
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
            let return_code = handle_operation(stmt.diags(), &operation);
            if stmt.drop_cursor() {
                stmt.close_cursor();
            }
            return_code
        }
        Ok(response::Body::Operation(operation)) => handle_statement_operation(stmt, &operation),
        Ok(_) => {
            stmt.diags()
                .unexpected_reply(SqlState::GeneralError, "free_cursor");
            SQL_ERROR
        }
        Err(error) => {
            // A fatal transport failure shuts the session down, so a retry can
            // never release the cursor: drop the buffered page now. A retryable
            // failure keeps the buffered cursor so a retry can release it and
            // read the buffered rows.
            if !error.transport_applied_fate() && stmt.drop_cursor() {
                stmt.close_cursor();
            }
            finish_dbc(
                stmt.diags(),
                env,
                dbc,
                Err(request_failure(
                    error,
                    SqlState::TimeoutExpired,
                    SqlState::CommunicationLinkFailure,
                    "",
                )),
            )
        }
    }
}

/// Whether the statement's effective cursor type is static and the connected
/// sidecar advertised static-cursor support (ADR 0010 decision 3).
///
/// A sidecar that did not advertise support never receives `static_cursor =
/// true` or a position-addressed fetch.
fn static_cursor_requested(_env: &handles::Environment, stmt: &handles::Statement) -> bool {
    stmt.attributes().cursor_type() == CursorType::Static
        && stmt.connection().capabilities().supports_static_cursor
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
/// snapshotted for this cursor. A malformed static page, a column nullability
/// outside `SQL_NO_NULLS`/`SQL_NULLABLE`/`SQL_NULLABLE_UNKNOWN`, or a malformed
/// column detail value is `HY000`; in the latter two cases no result set or IRD
/// record is installed.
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
    let result_set = match ResultSet::from_page(result, page, row_limit, cursor_type) {
        Ok(result_set) => result_set,
        Err(error) => {
            stmt.diags().set(
                SqlState::GeneralError,
                0,
                format!("Malformed static cursor page: {}", error.message),
            );
            return SQL_ERROR;
        }
    };
    let columns: Vec<crate::odbc::domain::Column> = result_set.columns();
    if let Err(error) = stmt.ird().materialize(&columns) {
        stmt.diags().set(SqlState::GeneralError, 0, error.message());
        return SQL_ERROR;
    }
    stmt.attributes()
        .substitute_for_open_cursor_with_capability(
            cursor_type == CursorType::Static && stmt.supports_set_pos(),
        );
    let mut result_set = result_set;
    result_set.bookmark_mode = stmt.attributes().bookmark_mode();
    stmt.install_cursor(result_set);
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
                stmt.diags().set(
                    SqlState::GeneralError,
                    0,
                    format!("Malformed affected row count: {count}"),
                );
                None
            }
        },
    }
}

/// The diagnostic message for a parameter conversion warning, input or output.
fn conversion_warning_message(state: &str) -> &'static str {
    match state {
        "01004" => STRING_TRUNCATED_MESSAGE,
        _ => "Fractional truncation",
    }
}

/// Post a statement-local error through [`finish_dbc`] when the environment is live.
///
/// A missing environment is not this error; the original diagnostic is still
/// the one the application sees, matching the pre-refactor order.
fn finish_statement_error(
    stmt: &handles::Statement,
    dbc: &handles::Connection,
    error: OdbcError,
) -> SQLRETURN {
    finish_dbc(stmt.diags(), dbc.env(), dbc, Err(error))
}

/// Post the diagnostic a rejected descriptor write reports.
fn set_descriptor_set_error(diags: &crate::odbc::diag::DiagSink, error: DescriptorSetError) {
    diags.set(error.sql_state(), 0, error.message());
}

mod array;
mod attributes;
mod bulk;
mod catalog;
mod descriptor;
mod exec;
mod fetch;

pub use attributes::{
    SQLCloseCursor, SQLFreeStmt, SQLGetCursorName, SQLGetCursorNameW, SQLGetStmtAttr,
    SQLGetStmtAttrW, SQLSetCursorName, SQLSetCursorNameW, SQLSetStmtAttr, SQLSetStmtAttrW,
};
pub use bulk::SQLBulkOperations;
pub use catalog::{
    SQLColumnPrivileges, SQLColumnPrivilegesW, SQLColumns, SQLColumnsW, SQLForeignKeys,
    SQLForeignKeysW, SQLGetTypeInfo, SQLGetTypeInfoW, SQLPrimaryKeys, SQLPrimaryKeysW,
    SQLProcedureColumns, SQLProcedureColumnsW, SQLProcedures, SQLProceduresW, SQLSpecialColumns,
    SQLSpecialColumnsW, SQLStatistics, SQLStatisticsW, SQLTablePrivileges, SQLTablePrivilegesW,
    SQLTables, SQLTablesW,
};
pub use descriptor::{
    SQLCopyDesc, SQLGetDescField, SQLGetDescFieldW, SQLGetDescRec, SQLGetDescRecW, SQLSetDescField,
    SQLSetDescFieldW, SQLSetDescRec,
};
pub use exec::{
    SQLBindCol, SQLBindParameter, SQLDescribeParam, SQLExecDirect, SQLExecDirectW, SQLExecute,
    SQLMoreResults, SQLNumParams, SQLParamData, SQLPrepare, SQLPrepareW, SQLPutData,
};
pub use fetch::{
    SQLColAttribute, SQLColAttributeW, SQLDescribeCol, SQLDescribeColW, SQLExtendedFetch, SQLFetch,
    SQLFetchScroll, SQLGetData, SQLNumResultCols, SQLRowCount, SQLSetPos,
};

#[cfg(test)]
mod tests {
    use super::attributes::write_ansi_whole_chars;
    use super::exec::{
        exec_direct, invalid_statement_encoding, normalize_wide_statement, put_data_chunk,
    };
    use super::fetch::set_pos;
    use super::*;
    use crate::odbc::convert::types::{
        SQL_C_DATE, SQL_C_LONG, SQL_C_SHORT, SQL_C_SLONG, SQL_C_TIME, SQL_C_TIMESTAMP,
        SQL_C_TINYINT, SQL_CODE_DATE, SQL_CODE_TIME, SQL_CODE_TIMESTAMP, SQL_DATETIME, SQL_INTEGER,
        SQL_SMALLINT, SQL_TINYINT,
    };
    use crate::odbc::stmt::catalog_cell_integer;
    use flex_odbc_proto::value;

    use std::sync::Arc;

    use flex_odbc_proto::grpc::sidecar_server::Sidecar as SidecarService;
    use flex_odbc_proto::tonic::codegen::async_trait;
    use flex_odbc_proto::tonic::{Request as TonicRequest, Response as TonicResponse, Status};
    use flex_odbc_proto::{
        Column, ColumnDetail, HelloResponse, OperationResponse, Request, Response,
    };

    use crate::error::{IpcError, ProtocolError, ReestablishError};
    use crate::ipc::PROTOCOL_VERSION;
    use crate::ipc::grpc::test_support::{TestServer, WAIT};
    use crate::odbc::ffi::{SQLCancel, SQLFreeHandle, SQLGetDiagRec};
    use crate::sidecar::Sidecar;
    use crate::sidecar::SidecarConnector;
    use crate::sidecar::test_support::{FakeSidecarClient, FakeSidecarConnector};
    use crate::transport::GrpcClientPlan;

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
    fn cursor_name_w_lone_surrogate_is_22018() {
        let (env, dbc, stmt) = connected_statement();
        let mut name = [0xD800u16, b'a' as u16, 0];
        // SAFETY: the buffer is NUL-terminated and the statement token is live.
        let return_code = unsafe {
            SQLSetCursorNameW(handles::to_handle(stmt.get()), name.as_mut_ptr(), SQL_NTS)
        };
        assert_eq!(return_code, SQL_ERROR);
        assert_eq!(first_statement_sqlstate(stmt), "22018");
        free_connected_statement(env, dbc, stmt);
    }

    #[test]
    fn set_desc_fieldw_lone_surrogate_is_22018() {
        let (env, dbc, stmt) = connected_statement();
        let ipd =
            handles::to_handle(handles::get_stmt(stmt).expect("stmt").descriptor_handles()[3]);
        let mut name = [0xD800u16, b'a' as u16, 0];
        // SAFETY: the buffer is NUL-terminated and the descriptor token is live.
        let return_code = unsafe {
            SQLSetDescFieldW(
                ipd,
                1,
                SQL_DESC_NAME as SQLSMALLINT,
                name.as_mut_ptr().cast(),
                SQL_NTS as SQLINTEGER,
            )
        };
        assert_eq!(return_code, SQL_ERROR);
        assert_eq!(first_descriptor_sqlstate(ipd), "22018");
        free_connected_statement(env, dbc, stmt);
    }

    #[test]
    fn catalog_pages_map_datetime_codes_and_binary_precision() {
        let env_id = handles::alloc_env();
        let env = handles::get_env(env_id).expect("env");
        let columns = ["DATA_TYPE", "COLUMN_SIZE"];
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
        map_catalog_page(&env, &["COLUMN_SIZE"], &mut plain);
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
        let columns = ["DATA_TYPE", "COLUMN_SIZE"];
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

        let return_code = exec_direct(&connection, &statement, stmt, "select 1".to_owned());

        assert_eq!(return_code, SQL_ERROR);
        assert_eq!(statement.diags().records()[0].state_str(), "HYC00");
        // The gate precedes execution state, so no result was installed.
        assert!(!statement.has_open_cursor());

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
                detail: None,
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
            let (mut result, generation) = stmt.take_cursor();
            let result_set = result.as_mut().expect("result set");
            result_set.cursor.set_position(RowsetPosition::At(1));
            stmt.restore_cursor(result, generation);
        }
        let mut status = [SQL_ROW_SUCCESS; 1];
        handles::set_row_status_ptr(stmt.ird(), status.as_mut_ptr() as usize);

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

        // The time and timestamp types map DecimalDigits to the seconds
        // precision, including the ODBC 2.x aliases SQL_TIME/SQL_TIMESTAMP.
        for parameter_type in [SQL_TYPE_TIME, SQL_TYPE_TIMESTAMP, SQL_TIME, SQL_TIMESTAMP] {
            assert_eq!(
                bind_parameter(stmt, SQL_C_CHAR, parameter_type, 10, -1),
                SQL_ERROR,
                "ParameterType {parameter_type}"
            );
            assert_eq!(
                first_sql_state(stmt),
                "HY104",
                "ParameterType {parameter_type}"
            );
        }

        // SQL_DATE has no time-of-day precision and ignores DecimalDigits.
        assert_eq!(
            bind_parameter(stmt, SQL_C_CHAR, SQL_DATE, 10, -1),
            SQL_SUCCESS
        );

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

        for (value_type, parameter_type, column_size, expected_code, expected_octet_length) in [
            (SQL_C_DATE, SQL_TYPE_DATE, 10, SQL_CODE_DATE, 6),
            (SQL_C_TIME, SQL_TYPE_TIME, 8, SQL_CODE_TIME, 6),
            (
                SQL_C_TIMESTAMP,
                SQL_TYPE_TIMESTAMP,
                23,
                SQL_CODE_TIMESTAMP,
                16,
            ),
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

            let mut type_code: SQLUSMALLINT = SQLUSMALLINT::MAX;
            // SAFETY: SQL_DESC_TYPE writes one SQLUSMALLINT.
            let return_code = unsafe {
                SQLGetDescField(
                    apd,
                    1,
                    SQL_DESC_TYPE as SQLSMALLINT,
                    std::ptr::addr_of_mut!(type_code).cast(),
                    0,
                    std::ptr::null_mut(),
                )
            };
            assert_eq!(return_code, SQL_SUCCESS);
            assert_eq!(type_code, SQLUSMALLINT::try_from(SQL_DATETIME).unwrap());

            let mut datetime_interval_code: SQLUSMALLINT = SQLUSMALLINT::MAX;
            // SAFETY: SQL_DESC_DATETIME_INTERVAL_CODE writes one SQLUSMALLINT.
            let return_code = unsafe {
                SQLGetDescField(
                    apd,
                    1,
                    SQL_DESC_DATETIME_INTERVAL_CODE as SQLSMALLINT,
                    std::ptr::addr_of_mut!(datetime_interval_code).cast(),
                    0,
                    std::ptr::null_mut(),
                )
            };
            assert_eq!(return_code, SQL_SUCCESS);
            assert_eq!(
                datetime_interval_code,
                SQLUSMALLINT::try_from(expected_code).unwrap()
            );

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
        let column = crate::odbc::domain::Column {
            name: "unknown_nullability".to_owned(),
            type_code: 4,
            column_size: 10,
            decimal_digits: 0,
            nullable: false,
            nullability: Some(i32::from(SQL_NULLABLE_UNKNOWN)),
            detail: None,
        };
        assert!(
            statement
                .ird()
                .materialize(std::slice::from_ref(&column))
                .is_ok()
        );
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

    /// A typed pointer into `storage` at byte offset 1, so it is unaligned
    /// for any `T` with alignment greater than 1.
    fn unaligned_ptr<T: Copy>(storage: &mut [u8], init: T) -> *mut T {
        assert!(storage.len() >= std::mem::size_of::<T>() + 1);
        let ptr = storage.as_mut_ptr().wrapping_add(1).cast::<T>();
        unsafe { ptr.write_unaligned(init) };
        ptr
    }

    #[test]
    fn describe_col_col_attribute_and_row_count_tolerate_unaligned_outputs() {
        let (env, dbc, stmt) = connected_statement();
        let statement = handles::get_stmt(stmt).expect("stmt");
        let column = crate::odbc::domain::Column {
            name: "id".to_owned(),
            type_code: i32::from(SQL_INTEGER),
            column_size: 10,
            decimal_digits: 0,
            nullable: false,
            nullability: Some(0),
            detail: None,
        };
        statement
            .ird()
            .materialize(std::slice::from_ref(&column))
            .expect("materialize");
        statement.mark_executed(7);

        let mut name = [0u8; 16];
        let mut name_length_buf = [0u8; std::mem::size_of::<SQLSMALLINT>() + 1];
        let mut data_type_buf = [0u8; std::mem::size_of::<SQLSMALLINT>() + 1];
        let mut column_size_buf = [0u8; std::mem::size_of::<SQLULEN>() + 1];
        let mut decimal_buf = [0u8; std::mem::size_of::<SQLSMALLINT>() + 1];
        let mut nullable_buf = [0u8; std::mem::size_of::<SQLSMALLINT>() + 1];
        let name_length = unaligned_ptr::<SQLSMALLINT>(&mut name_length_buf, -1);
        let data_type = unaligned_ptr::<SQLSMALLINT>(&mut data_type_buf, -1);
        let column_size = unaligned_ptr::<SQLULEN>(&mut column_size_buf, 0);
        let decimal_digits = unaligned_ptr::<SQLSMALLINT>(&mut decimal_buf, -1);
        let nullable = unaligned_ptr::<SQLSMALLINT>(&mut nullable_buf, -1);
        // SAFETY: every output cell is a writable offset-1 buffer.
        let return_code = unsafe {
            SQLDescribeCol(
                handles::to_handle(stmt.get()),
                1,
                name.as_mut_ptr(),
                name.len() as SQLSMALLINT,
                name_length,
                data_type,
                column_size,
                decimal_digits,
                nullable,
            )
        };
        assert_eq!(return_code, SQL_SUCCESS);
        unsafe {
            assert_eq!(name_length.read_unaligned(), 2);
            assert_eq!(data_type.read_unaligned(), SQL_INTEGER);
            assert_eq!(column_size.read_unaligned(), 10);
            assert_eq!(decimal_digits.read_unaligned(), 0);
            assert_eq!(nullable.read_unaligned(), 0);
        }

        let mut attribute_buf = [0u8; std::mem::size_of::<SQLLEN>() + 1];
        let attribute = unaligned_ptr::<SQLLEN>(&mut attribute_buf, -1);
        // SAFETY: the numeric output is a writable offset-1 SQLLEN.
        let return_code = unsafe {
            SQLColAttribute(
                handles::to_handle(stmt.get()),
                1,
                SQL_DESC_NULLABLE,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                attribute,
            )
        };
        assert_eq!(return_code, SQL_SUCCESS);
        unsafe { assert_eq!(attribute.read_unaligned(), SQLLEN::from(0)) };

        let ird = handles::to_handle(statement.descriptor_handles()[2]);
        let mut type_buf = [0u8; std::mem::size_of::<SQLSMALLINT>() + 1];
        let mut length_buf = [0u8; std::mem::size_of::<SQLLEN>() + 1];
        let type_ptr = unaligned_ptr::<SQLSMALLINT>(&mut type_buf, -1);
        let length_ptr = unaligned_ptr::<SQLLEN>(&mut length_buf, -1);
        // SAFETY: SQLGetDescRec numeric outputs are writable offset-1 cells.
        let return_code = unsafe {
            SQLGetDescRec(
                ird,
                1,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                type_ptr,
                std::ptr::null_mut(),
                length_ptr,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            )
        };
        assert_eq!(return_code, SQL_SUCCESS);
        unsafe {
            assert_eq!(type_ptr.read_unaligned(), SQL_INTEGER);
            assert_eq!(length_ptr.read_unaligned(), 4);
        }

        let mut row_count_buf = [0u8; std::mem::size_of::<SQLLEN>() + 1];
        let row_count = unaligned_ptr::<SQLLEN>(&mut row_count_buf, -1);
        // SAFETY: RowCountPtr is a writable offset-1 SQLLEN.
        let return_code = unsafe { SQLRowCount(handles::to_handle(stmt.get()), row_count) };
        assert_eq!(return_code, SQL_SUCCESS);
        unsafe { assert_eq!(row_count.read_unaligned(), 7) };

        free_connected_statement(env, dbc, stmt);
    }

    #[test]
    fn param_data_writes_an_unaligned_value_token() {
        let (env, dbc, stmt) = connected_statement();
        let statement = handles::get_stmt(stmt).expect("stmt");
        let token = 0xABCD_usize;
        statement.begin_data_at_execution(handles::DataAtExecutionState::new(
            handles::DataAtExecutionTarget::Prepared,
            vec![(
                1,
                ParameterBinding {
                    value_type: SQL_C_SLONG,
                    parameter_type: SQL_INTEGER,
                    parameter_kind: 1,
                    value: token,
                    buffer_length: 0,
                    indicator: 1,
                    column_size: 0,
                    decimal_digits: 0,
                    source_precision: NUMERIC_SOURCE_PRECISION_DEFAULT,
                    source_scale: 0,
                },
            )],
            vec![1],
        ));

        let mut token_buf = [0u8; std::mem::size_of::<SQLPOINTER>() + 1];
        let value_ptr = unaligned_ptr::<SQLPOINTER>(&mut token_buf, std::ptr::null_mut());
        // SAFETY: the statement is live and `value_ptr` is a writable offset-1
        // SQLPOINTER cell.
        let return_code = unsafe { SQLParamData(handles::to_handle(stmt.get()), value_ptr) };
        assert_eq!(return_code, SQL_NEED_DATA);
        unsafe { assert_eq!(value_ptr.read_unaligned(), token as SQLPOINTER) };

        // The registry free does not gate SQL_NEED_DATA.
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
                detail: None,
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
        assert!(!statement.has_open_cursor(), "no result set");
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
                detail: None,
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

    /// `StmtCtx::resolve` takes the statement and its connection from one
    /// registry lookup: the returned connection is the statement's parent
    /// `Arc`, not a second lookup, and a DBC or freed statement token is
    /// rejected.
    #[test]
    fn stmt_ctx_resolves_statement_and_connection_in_one_lookup() {
        let (env, dbc, stmt) = connected_statement();

        let ctx = StmtCtx::resolve(handles::to_handle(stmt.get())).expect("ctx");
        assert_eq!(ctx.stmt_id, stmt);
        assert!(Arc::ptr_eq(
            &ctx.stmt,
            &handles::get_stmt(stmt).expect("stmt")
        ));
        assert!(Arc::ptr_eq(&ctx.dbc, &handles::get_dbc(dbc).expect("dbc")));
        assert!(Arc::ptr_eq(&ctx.dbc, ctx.stmt.connection()));

        assert_eq!(
            StmtCtx::resolve(handles::to_handle(dbc.get())).err(),
            Some(SQL_INVALID_HANDLE)
        );

        assert_eq!(
            handles::free(SQL_HANDLE_STMT, handles::to_handle(stmt.get())),
            SQL_SUCCESS
        );
        assert_eq!(
            StmtCtx::resolve(handles::to_handle(stmt.get())).err(),
            Some(SQL_INVALID_HANDLE)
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

    /// The per-fetch bound-column list is reused across fetches, including
    /// after a failed fetch restores it.
    #[test]
    fn a_bound_fetch_reuses_the_binding_buffer() {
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
                detail: None,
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
        let malformed = Row {
            bookmark: 0,
            cells: vec![Cell {
                null: false,
                value: None,
            }],
        };
        let page = Page {
            rows: vec![row(1), row(2), malformed, row(4)],
            has_more: false,
            ..Default::default()
        };
        assert_eq!(
            install_result(&statement, result, page, 0, CursorType::ForwardOnly),
            SQL_SUCCESS
        );

        let mut value: i32 = 0;
        let mut indicator: SQLLEN = 0;
        // SAFETY: the statement token is live and connected, and the bound
        // buffers outlive every fetch below.
        assert_eq!(
            unsafe {
                SQLBindCol(
                    handles::to_handle(stmt.get()),
                    1,
                    SQL_C_SLONG,
                    (&mut value as *mut i32).cast(),
                    std::mem::size_of::<i32>() as SQLLEN,
                    &mut indicator,
                )
            },
            SQL_SUCCESS
        );

        // SAFETY: the statement token is live and connected.
        assert_eq!(
            unsafe { SQLFetch(handles::to_handle(stmt.get())) },
            SQL_SUCCESS
        );
        let first = statement.fetch_bindings_snapshot();
        assert!(
            first.0 > 0,
            "the bound-column buffer is restored to the statement"
        );
        // SAFETY: as above.
        assert_eq!(
            unsafe { SQLFetch(handles::to_handle(stmt.get())) },
            SQL_SUCCESS
        );
        let second = statement.fetch_bindings_snapshot();
        assert_eq!(first.0, second.0, "the binding capacity is reused");
        assert_eq!(first.1, second.1, "the binding buffer is reused");

        // A malformed cell fails the fetch; the error path still restores the
        // buffer, so a later fetch reuses it.
        // SAFETY: as above.
        assert_eq!(
            unsafe { SQLFetch(handles::to_handle(stmt.get())) },
            SQL_ERROR
        );
        let failed = statement.fetch_bindings_snapshot();
        assert!(failed.0 > 0, "the bound-column buffer survives an error");
        assert_eq!(first.0, failed.0, "the binding capacity survives an error");
        assert_eq!(first.1, failed.1, "the binding buffer survives an error");

        // SAFETY: as above.
        assert_eq!(
            unsafe { SQLFetch(handles::to_handle(stmt.get())) },
            SQL_SUCCESS
        );
        let last = statement.fetch_bindings_snapshot();
        assert_eq!(
            first.0, last.0,
            "the binding capacity is reused after an error"
        );
        assert_eq!(
            first.1, last.1,
            "the binding buffer is reused after an error"
        );

        free_connected_statement(env, dbc, stmt);
    }

    /// A bound multi-row fetch must not allocate a `DiagSink` per row.
    #[test]
    fn a_bound_fetch_does_not_allocate_a_diag_sink_per_row() {
        use crate::odbc::convert::alloc_counter::count_allocations;

        let (env, dbc, stmt) = connected_statement();
        let statement = handles::get_stmt(stmt).expect("stmt");
        let result = || flex_odbc_proto::Result {
            columns: vec![fetch_test_column()],
        };

        let mut values = [0i32; 32];
        let mut indicators: [SQLLEN; 32] = [0; 32];
        // SAFETY: the statement token is live and connected; the bound arrays
        // outlive every fetch below and are sized for the rowset.
        assert_eq!(
            unsafe {
                SQLBindCol(
                    handles::to_handle(stmt.get()),
                    1,
                    SQL_C_SLONG,
                    values.as_mut_ptr().cast(),
                    std::mem::size_of::<i32>() as SQLLEN,
                    indicators.as_mut_ptr(),
                )
            },
            SQL_SUCCESS
        );
        // SAFETY: integer statement attributes are passed by value in ValuePtr.
        assert_eq!(
            unsafe {
                SQLSetStmtAttr(
                    handles::to_handle(stmt.get()),
                    SQL_ATTR_ROW_ARRAY_SIZE,
                    32 as SQLPOINTER,
                    0,
                )
            },
            SQL_SUCCESS
        );

        let set_retrieve_data = |value: isize| {
            // SAFETY: integer statement attributes are passed by value in
            // ValuePtr.
            assert_eq!(
                unsafe {
                    SQLSetStmtAttr(
                        handles::to_handle(stmt.get()),
                        SQL_ATTR_RETRIEVE_DATA,
                        value as SQLPOINTER,
                        0,
                    )
                },
                SQL_SUCCESS
            );
        };

        // Warm the per-fetch scratch and binding buffers so the counted
        // fetches measure per-row work only.
        for value in [SQL_RD_ON, SQL_RD_OFF] {
            set_retrieve_data(value);
            assert_eq!(
                install_result(
                    &statement,
                    result(),
                    fetch_test_page(1..=32, false),
                    0,
                    CursorType::ForwardOnly
                ),
                SQL_SUCCESS
            );
            // SAFETY: the statement token is live and connected.
            assert_eq!(
                unsafe { SQLFetch(handles::to_handle(stmt.get())) },
                SQL_SUCCESS
            );
        }

        // `SQL_RD_OFF` walks the same rows without calling `write_row`, so the
        // difference between the two counts is the per-row diagnostic work.
        let measure = |rowset: i64| -> (usize, usize) {
            set_retrieve_data(SQL_RD_ON);
            assert_eq!(
                install_result(
                    &statement,
                    result(),
                    fetch_test_page(1..=rowset, false),
                    0,
                    CursorType::ForwardOnly,
                ),
                SQL_SUCCESS
            );
            // SAFETY: the statement token is live and connected.
            let (return_code, retrieving) =
                count_allocations(|| unsafe { SQLFetch(handles::to_handle(stmt.get())) });
            assert_eq!(return_code, SQL_SUCCESS);

            set_retrieve_data(SQL_RD_OFF);
            assert_eq!(
                install_result(
                    &statement,
                    result(),
                    fetch_test_page(1..=rowset, false),
                    0,
                    CursorType::ForwardOnly,
                ),
                SQL_SUCCESS
            );
            // SAFETY: the statement token is live and connected.
            let (return_code, skipping) =
                count_allocations(|| unsafe { SQLFetch(handles::to_handle(stmt.get())) });
            assert_eq!(return_code, SQL_SUCCESS);
            (retrieving, skipping)
        };

        let (large_retrieving, large_skipping) = measure(32);
        assert_eq!(
            values,
            std::array::from_fn(|index| (index + 1) as i32),
            "the rowset's bound values are written"
        );
        assert!(indicators.iter().all(|&indicator| indicator == 4));
        let (small_retrieving, small_skipping) = measure(8);
        assert_eq!(
            values[..8],
            [1, 2, 3, 4, 5, 6, 7, 8],
            "the shorter rowset's bound values are written"
        );

        let large_diagnostic = large_retrieving.saturating_sub(large_skipping);
        let small_diagnostic = small_retrieving.saturating_sub(small_skipping);
        assert!(
            large_diagnostic <= 2,
            "a 32-row bound fetch spent {large_diagnostic} extra allocations on diagnostics \
             ({large_retrieving} with retrieval vs {large_skipping} without)"
        );
        assert!(
            large_diagnostic <= small_diagnostic + 1,
            "diagnostic allocations scale with the row count: {large_diagnostic} for 32 rows \
             vs {small_diagnostic} for 8"
        );

        free_connected_statement(env, dbc, stmt);
    }

    /// A sidecar that advertises a static cursor, bookmarks, `set_pos`, and
    /// bulk operations, and answers a bulk request with one successful row per
    /// sent row.
    struct BulkFetchStub;

    #[async_trait]
    impl SidecarService for BulkFetchStub {
        async fn call(
            &self,
            request: TonicRequest<Request>,
        ) -> Result<TonicResponse<Response>, Status> {
            let request = request.into_inner();
            let request_id = request.request_id;
            let body = match &request.body {
                Some(request::Body::Hello(_)) => response::Body::Hello(HelloResponse {
                    version: PROTOCOL_VERSION,
                    implementation: "bulk-allocation-test".to_owned(),
                    supports_static_cursor: true,
                    supports_bookmarks: true,
                    supports_set_pos: true,
                    supports_bulk_operations: true,
                    ..Default::default()
                }),
                Some(request::Body::AllocEnv(_)) => response::Body::Operation(OperationResponse {
                    success: true,
                    ..Default::default()
                }),
                Some(request::Body::Bulk(bulk)) => {
                    let bulk_rows = bulk
                        .rows
                        .iter()
                        .map(|row| BulkRowResult {
                            success: true,
                            row: Some(fetch_test_row(row.row_number as i64)),
                            ..Default::default()
                        })
                        .collect();
                    response::Body::Operation(OperationResponse {
                        success: true,
                        bulk_rows,
                        ..Default::default()
                    })
                }
                _ => response::Body::Operation(OperationResponse {
                    success: true,
                    ..Default::default()
                }),
            };
            Ok(TonicResponse::new(Response {
                protocol_version: PROTOCOL_VERSION,
                request_id,
                body: Some(body),
            }))
        }
    }

    /// A connected statement with a plaintext bulk-capable test sidecar.
    fn bulk_stub_environment() -> (handles::EnvId, handles::DbcId, handles::StmtId, TestServer) {
        let server = TestServer::start(BulkFetchStub);
        let sidecar =
            Arc::new(Sidecar::connect_grpc_plaintext(server.endpoint()).expect("sidecar"));
        let next_request_id = crate::sidecar::run_handshake(&*sidecar, 0, WAIT).expect("handshake");
        let env_id = handles::alloc_env();
        let env = handles::get_env(env_id).expect("environment");
        let plan = GrpcClientPlan {
            uri_host: "127.0.0.1".to_owned(),
            port: 1,
            server_name: "localhost".to_owned(),
            loopback: true,
            cert_pem: None,
            key_pem: None,
            token: None,
            token_property: None,
            idle_timeout: None,
            max_call: crate::config::DEFAULT_TRANSPORT_MAX_CALL,
            pin: None,
            launch: None,
        };
        env.install_sidecar(sidecar, plan, next_request_id);
        let dbc = handles::alloc_dbc(env_id, handles::WireConnId::new(1)).expect("dbc");
        handles::get_dbc(dbc).expect("dbc").mark_connected();
        let stmt = handles::alloc_stmt(dbc).expect("stmt");
        (env_id, dbc, stmt, server)
    }

    /// A multi-row bulk refresh must not allocate a `DiagSink` per row.
    #[test]
    fn a_bulk_refresh_does_not_allocate_a_diag_sink_per_row() {
        use crate::odbc::convert::alloc_counter::count_allocations;

        let (env, dbc, stmt, _server) = bulk_stub_environment();
        let statement = handles::get_stmt(stmt).expect("stmt");

        let mut values = [0i32; 32];
        let mut indicators: [SQLLEN; 32] = [0; 32];
        // SAFETY: the statement token is live and connected; the bound arrays
        // outlive every refresh below and are sized for the rowset.
        assert_eq!(
            unsafe {
                SQLBindCol(
                    handles::to_handle(stmt.get()),
                    1,
                    SQL_C_SLONG,
                    values.as_mut_ptr().cast(),
                    std::mem::size_of::<i32>() as SQLLEN,
                    indicators.as_mut_ptr(),
                )
            },
            SQL_SUCCESS
        );

        let set_retrieve_data = |value: isize| {
            // SAFETY: integer statement attributes are passed by value in
            // ValuePtr.
            assert_eq!(
                unsafe {
                    SQLSetStmtAttr(
                        handles::to_handle(stmt.get()),
                        SQL_ATTR_RETRIEVE_DATA,
                        value as SQLPOINTER,
                        0,
                    )
                },
                SQL_SUCCESS
            );
        };

        // Install a static page of `rowset` rows, position the first rowset
        // element, and run a multi-row `SQLSetPos(SQL_REFRESH)`.
        let refresh = |rowset: usize| -> (SQLRETURN, usize) {
            let result = flex_odbc_proto::Result {
                columns: vec![fetch_test_column()],
            };
            let page = Page {
                first_row: 1,
                row_count: rowset as u64,
                ..fetch_test_page(1..=rowset as i64, false)
            };
            assert_eq!(
                install_result(&statement, result, page, 0, CursorType::Static),
                SQL_SUCCESS
            );
            {
                let (mut cursor, generation) = statement.take_cursor();
                let result_set = cursor.as_mut().expect("result set");
                result_set.cursor.set_position(RowsetPosition::At(1));
                statement.restore_cursor(cursor, generation);
            }
            // SAFETY: integer statement attributes are passed by value in
            // ValuePtr.
            assert_eq!(
                unsafe {
                    SQLSetStmtAttr(
                        handles::to_handle(stmt.get()),
                        SQL_ATTR_ROW_ARRAY_SIZE,
                        rowset as SQLPOINTER,
                        0,
                    )
                },
                SQL_SUCCESS
            );
            // SAFETY: the statement token is live and connected.
            count_allocations(|| unsafe {
                SQLSetPos(
                    handles::to_handle(stmt.get()),
                    0,
                    SQL_REFRESH,
                    SQL_LOCK_NO_CHANGE,
                )
            })
        };

        // Warm the per-call buffers for both retrieval modes and both rowset
        // sizes before counting.
        for value in [SQL_RD_ON, SQL_RD_OFF] {
            set_retrieve_data(value);
            for rowset in [32, 8] {
                let (return_code, _) = refresh(rowset);
                assert_eq!(return_code, SQL_SUCCESS);
            }
        }

        // `SQL_RD_OFF` sends the same request and applies the same per-row
        // results, but `write_fetched_row` returns before writing the bound
        // row, so the difference is the per-row diagnostic work.
        let measure = |rowset: usize| -> (usize, usize) {
            set_retrieve_data(SQL_RD_ON);
            let (return_code, retrieving) = refresh(rowset);
            assert_eq!(return_code, SQL_SUCCESS);
            set_retrieve_data(SQL_RD_OFF);
            let (return_code, skipping) = refresh(rowset);
            assert_eq!(return_code, SQL_SUCCESS);
            (retrieving, skipping)
        };

        let (large_retrieving, large_skipping) = measure(32);
        assert_eq!(
            values,
            std::array::from_fn(|index| (index + 1) as i32),
            "the refreshed rowset's bound values are written"
        );
        let (small_retrieving, small_skipping) = measure(8);
        assert_eq!(
            values[..8],
            [1, 2, 3, 4, 5, 6, 7, 8],
            "the shorter refreshed rowset's bound values are written"
        );

        let large_diagnostic = large_retrieving.saturating_sub(large_skipping);
        let small_diagnostic = small_retrieving.saturating_sub(small_skipping);
        assert!(
            large_diagnostic <= 2,
            "a 32-row bulk refresh spent {large_diagnostic} extra allocations on diagnostics \
             ({large_retrieving} with retrieval vs {large_skipping} without)"
        );
        assert!(
            large_diagnostic <= small_diagnostic + 1,
            "bulk diagnostic allocations scale with the row count: {large_diagnostic} for 32 \
             rows vs {small_diagnostic} for 8"
        );

        free_connected_statement(env, dbc, stmt);
    }

    /// A multi-row fetch keeps each row's warning records in row order.
    #[test]
    fn a_multi_row_fetch_posts_row_warnings_in_order() {
        use crate::odbc::convert::types::SQL_C_CHAR;

        let (env, dbc, stmt) = connected_statement();
        let statement = handles::get_stmt(stmt).expect("stmt");

        // A four-byte character target truncates every five-character row, so
        // each row warns `01004` with its rowset element.
        let mut text = [0u8; 4 * 20];
        let mut indicators: [SQLLEN; 20] = [0; 20];
        // SAFETY: the bound arrays outlive the fetch and are sized for the
        // rowset.
        assert_eq!(
            unsafe {
                SQLBindCol(
                    handles::to_handle(stmt.get()),
                    1,
                    SQL_C_CHAR,
                    text.as_mut_ptr().cast(),
                    4,
                    indicators.as_mut_ptr(),
                )
            },
            SQL_SUCCESS
        );
        // SAFETY: integer statement attributes are passed by value in ValuePtr.
        assert_eq!(
            unsafe {
                SQLSetStmtAttr(
                    handles::to_handle(stmt.get()),
                    SQL_ATTR_ROW_ARRAY_SIZE,
                    20 as SQLPOINTER,
                    0,
                )
            },
            SQL_SUCCESS
        );
        let result = flex_odbc_proto::Result {
            columns: vec![Column {
                name: "name".to_owned(),
                type_code: 12,
                column_size: 10,
                decimal_digits: 0,
                nullable: true,
                nullability: None,
                detail: None,
            }],
        };
        let page = Page {
            rows: (1..=20)
                .map(|row| Row {
                    bookmark: 0,
                    cells: vec![Cell {
                        null: false,
                        value: Some(flex_odbc_proto::Value {
                            kind: Some(value::Kind::Text(format!("row{row:02}"))),
                        }),
                    }],
                })
                .collect(),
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
            SQL_SUCCESS_WITH_INFO
        );
        let summary: Vec<(String, i64)> = statement
            .diags()
            .records()
            .iter()
            .map(|record| (record.state_str().to_owned(), record.row_number))
            .collect();
        let expected: Vec<(String, i64)> = (1..=20).map(|row| ("01004".to_owned(), row)).collect();
        assert_eq!(summary, expected, "each row's warning keeps row order");

        free_connected_statement(env, dbc, stmt);
    }

    /// The fetch record cap bounds a large extended-fetch rowset while every
    /// row's conversion error and group order survive.
    #[test]
    fn an_extended_fetch_caps_row_diagnostic_records() {
        use crate::odbc::convert::types::SQL_C_TYPE_DATE;
        use crate::odbc::diag::MAX_FETCH_RECORDS;

        let (env, dbc, stmt) = connected_statement();
        let statement = handles::get_stmt(stmt).expect("stmt");
        let result = flex_odbc_proto::Result {
            columns: vec![fetch_test_column()],
        };

        // A date target fails every integer row; each failed row posts its
        // `07006` error, then the `01S01` group marker.
        let mut dates = [0u8; 600 * 6];
        let mut indicators: [SQLLEN; 600] = [0; 600];
        // SAFETY: the bound arrays outlive the fetch and are sized for the
        // rowset.
        assert_eq!(
            unsafe {
                SQLBindCol(
                    handles::to_handle(stmt.get()),
                    1,
                    SQL_C_TYPE_DATE,
                    dates.as_mut_ptr().cast(),
                    0,
                    indicators.as_mut_ptr(),
                )
            },
            SQL_SUCCESS
        );
        // SAFETY: integer statement attributes are passed by value in ValuePtr.
        assert_eq!(
            unsafe {
                SQLSetStmtAttr(
                    handles::to_handle(stmt.get()),
                    SQL_ATTR_ROW_ARRAY_SIZE,
                    600 as SQLPOINTER,
                    0,
                )
            },
            SQL_SUCCESS
        );
        assert_eq!(
            install_result(
                &statement,
                result,
                fetch_test_page(1..=600, false),
                0,
                CursorType::ForwardOnly,
            ),
            SQL_SUCCESS
        );
        // SAFETY: the statement token is live and connected; null output
        // pointers are allowed.
        assert_eq!(
            unsafe {
                SQLExtendedFetch(
                    handles::to_handle(stmt.get()),
                    SQL_FETCH_NEXT as SQLUSMALLINT,
                    0,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                )
            },
            SQL_SUCCESS_WITH_INFO
        );
        let records = statement.diags().records();
        assert_eq!(
            records.len(),
            MAX_FETCH_RECORDS,
            "the fetch record cap bounds the retained records"
        );
        assert!(
            records
                .windows(2)
                .all(|pair| pair[0].row_number <= pair[1].row_number),
            "the retained records stay ordered by row number"
        );
        assert!(
            records
                .iter()
                .all(|record| (1..=600).contains(&record.row_number)),
            "every retained record carries a rowset element"
        );
        assert_eq!(
            records
                .iter()
                .filter(|record| record.state_str() == "07006")
                .count(),
            600,
            "every row's conversion error is retained"
        );
        assert_eq!(
            records
                .iter()
                .filter(|record| record.state_str() == "01S01")
                .count(),
            MAX_FETCH_RECORDS - 600
        );

        free_connected_statement(env, dbc, stmt);
    }

    /// A failed fetch still records its family, so the other family is HY010
    /// until the cursor is closed.
    #[test]
    fn a_failed_fetch_still_sets_the_fetch_family() {
        let (env, dbc, stmt_id) = connected_statement();
        let statement = handles::get_stmt(stmt_id).expect("stmt");
        let result = || flex_odbc_proto::Result {
            columns: vec![Column {
                name: "id".to_owned(),
                type_code: 4,
                column_size: 10,
                decimal_digits: 0,
                nullable: true,
                nullability: None,
                detail: None,
            }],
        };
        let page = || Page {
            rows: vec![Row {
                bookmark: 0,
                cells: vec![Cell {
                    null: false,
                    value: Some(flex_odbc_proto::Value {
                        kind: Some(flex_odbc_proto::value::Kind::Integer(1)),
                    }),
                }],
            }],
            has_more: true,
            ..Default::default()
        };
        let extended_fetch = || unsafe {
            SQLExtendedFetch(
                handles::to_handle(stmt_id.get()),
                SQL_FETCH_NEXT as SQLUSMALLINT,
                0,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            )
        };

        // The first SQLFetch consumes the buffered row; the second asks for a
        // page and fails because the environment has no sidecar channel.
        assert_eq!(
            install_result(&statement, result(), page(), 0, CursorType::ForwardOnly),
            SQL_SUCCESS
        );
        // SAFETY: the statement token is live and connected.
        assert_eq!(
            unsafe { SQLFetch(handles::to_handle(stmt_id.get())) },
            SQL_SUCCESS
        );
        // SAFETY: as above.
        assert_eq!(
            unsafe { SQLFetch(handles::to_handle(stmt_id.get())) },
            SQL_ERROR
        );
        assert_eq!(first_sql_state(stmt_id), "08S01");

        // The failed SQLFetch still marked the standard family.
        assert_eq!(extended_fetch(), SQL_ERROR);
        assert_eq!(first_sql_state(stmt_id), "HY010");

        // Closing the cursor clears the family; a new cursor can use the
        // other family.
        statement.close_cursor();
        assert_eq!(
            install_result(&statement, result(), page(), 0, CursorType::ForwardOnly),
            SQL_SUCCESS
        );
        assert_eq!(extended_fetch(), SQL_SUCCESS);

        // The reverse direction: a failed SQLExtendedFetch marks the extended
        // family, so SQLFetch is HY010.
        statement.close_cursor();
        assert_eq!(
            install_result(&statement, result(), page(), 0, CursorType::ForwardOnly),
            SQL_SUCCESS
        );
        assert_eq!(extended_fetch(), SQL_SUCCESS);
        assert_eq!(extended_fetch(), SQL_ERROR);
        assert_eq!(first_sql_state(stmt_id), "08S01");
        // SAFETY: the statement token is live and connected.
        assert_eq!(
            unsafe { SQLFetch(handles::to_handle(stmt_id.get())) },
            SQL_ERROR
        );
        assert_eq!(first_sql_state(stmt_id), "HY010");

        // A first call that fails orientation validation still marks its
        // family: SQLExtendedFetch with a non-NEXT orientation on a
        // forward-only cursor is HY106, and SQLFetch is then HY010.
        statement.close_cursor();
        assert_eq!(
            install_result(&statement, result(), page(), 0, CursorType::ForwardOnly),
            SQL_SUCCESS
        );
        assert_eq!(
            unsafe {
                SQLExtendedFetch(
                    handles::to_handle(stmt_id.get()),
                    SQL_FETCH_PRIOR as SQLUSMALLINT,
                    0,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                )
            },
            SQL_ERROR
        );
        assert_eq!(first_sql_state(stmt_id), "HY106");
        // SAFETY: the statement token is live and connected.
        assert_eq!(
            unsafe { SQLFetch(handles::to_handle(stmt_id.get())) },
            SQL_ERROR
        );
        assert_eq!(first_sql_state(stmt_id), "HY010");

        // The reverse: SQLFetchScroll with an invalid orientation is HY106,
        // and SQLExtendedFetch is then HY010.
        statement.close_cursor();
        assert_eq!(
            install_result(&statement, result(), page(), 0, CursorType::ForwardOnly),
            SQL_SUCCESS
        );
        // SAFETY: the statement token is live and connected.
        assert_eq!(
            unsafe { SQLFetchScroll(handles::to_handle(stmt_id.get()), SQL_FETCH_PRIOR, 0,) },
            SQL_ERROR
        );
        assert_eq!(first_sql_state(stmt_id), "HY106");
        assert_eq!(extended_fetch(), SQL_ERROR);
        assert_eq!(first_sql_state(stmt_id), "HY010");

        free_connected_statement(env, dbc, stmt_id);
    }

    fn fetch_test_column() -> Column {
        Column {
            name: "id".to_owned(),
            type_code: 4,
            column_size: 10,
            decimal_digits: 0,
            nullable: true,
            nullability: None,
            detail: None,
        }
    }

    fn fetch_test_row(number: i64) -> Row {
        Row {
            bookmark: 0,
            cells: vec![Cell {
                null: false,
                value: Some(flex_odbc_proto::Value {
                    kind: Some(value::Kind::Integer(number)),
                }),
            }],
        }
    }

    fn fetch_test_page(numbers: impl IntoIterator<Item = i64>, has_more: bool) -> Page {
        Page {
            rows: numbers.into_iter().map(fetch_test_row).collect(),
            has_more,
            ..Default::default()
        }
    }

    fn bind_slong_column(
        stmt: handles::StmtId,
        value: &mut i32,
        indicator: &mut SQLLEN,
    ) -> SQLRETURN {
        // SAFETY: the bound buffers outlive the binding and match SQL_C_SLONG.
        unsafe {
            SQLBindCol(
                handles::to_handle(stmt.get()),
                1,
                SQL_C_SLONG,
                (value as *mut i32).cast(),
                std::mem::size_of::<i32>() as SQLLEN,
                indicator,
            )
        }
    }

    fn statement_row_number(stmt: handles::StmtId) -> (SQLRETURN, SQLULEN) {
        let mut number: SQLULEN = 0;
        // SAFETY: the statement token is live and the output buffer is
        // `SQLULEN`-sized.
        let return_code = unsafe {
            SQLGetStmtAttr(
                handles::to_handle(stmt.get()),
                SQL_ATTR_ROW_NUMBER,
                (&mut number as *mut SQLULEN).cast(),
                std::mem::size_of::<SQLULEN>() as SQLINTEGER,
                std::ptr::null_mut(),
            )
        };
        (return_code, number)
    }

    fn forward_pages_environment(
        continuation: fn() -> Page,
    ) -> (handles::EnvId, handles::DbcId, handles::StmtId, TestServer) {
        detail_environment(move |request| match &request.body {
            Some(request::Body::Fetch(_)) => OperationResponse {
                success: true,
                page: Some(continuation()),
                ..Default::default()
            },
            _ => OperationResponse {
                success: true,
                ..Default::default()
            },
        })
    }

    fn install_bound_forward_page(
        stmt: handles::StmtId,
        initial: Page,
        limit: usize,
        value: &mut i32,
        indicator: &mut SQLLEN,
    ) {
        let statement = handles::get_stmt(stmt).expect("stmt");
        assert_eq!(
            install_result(
                &statement,
                flex_odbc_proto::Result {
                    columns: vec![fetch_test_column()],
                },
                initial,
                limit,
                CursorType::ForwardOnly,
            ),
            SQL_SUCCESS
        );
        assert_eq!(bind_slong_column(stmt, value, indicator), SQL_SUCCESS);
    }

    fn forward_page_rows_and_get_data() {
        let (env, dbc, stmt, _server) =
            forward_pages_environment(|| fetch_test_page([2, 3], false));
        let mut value: i32 = 0;
        let mut indicator: SQLLEN = 0;
        install_bound_forward_page(
            stmt,
            fetch_test_page([1], true),
            0,
            &mut value,
            &mut indicator,
        );

        for (expected, row_number) in [(1, 1), (2, 2)] {
            value = 0;
            indicator = 0;
            // SAFETY: the statement token is live and the bound buffers outlive
            // the call.
            assert_eq!(
                unsafe { SQLFetch(handles::to_handle(stmt.get())) },
                SQL_SUCCESS,
                "fetch row {expected}"
            );
            assert_eq!((value, indicator), (expected, 4));
            assert_eq!(
                statement_row_number(stmt),
                (SQL_SUCCESS, row_number),
                "row number after row {expected}"
            );
            if expected == 2 {
                let mut text = [0u8; 32];
                let mut text_indicator: SQLLEN = -1;
                // SAFETY: the statement token is live and the text buffer has
                // 32 writable bytes.
                let get_data = unsafe {
                    SQLGetData(
                        handles::to_handle(stmt.get()),
                        1,
                        crate::odbc::convert::types::SQL_C_CHAR,
                        text.as_mut_ptr().cast(),
                        text.len() as SQLLEN,
                        &mut text_indicator,
                    )
                };
                assert_eq!(get_data, SQL_SUCCESS);
                assert_eq!(&text[..1], b"2");
                assert_eq!(text[1], 0);
                assert_eq!(text_indicator, 1);
            }
        }

        value = 0;
        indicator = 0;
        // SAFETY: as above.
        assert_eq!(
            unsafe { SQLFetch(handles::to_handle(stmt.get())) },
            SQL_SUCCESS
        );
        assert_eq!((value, indicator), (3, 4));
        assert_eq!(statement_row_number(stmt), (SQL_SUCCESS, 3));
        // SAFETY: as above.
        assert_eq!(
            unsafe { SQLFetch(handles::to_handle(stmt.get())) },
            SQL_NO_DATA
        );
        // SAFETY: as above.
        assert_eq!(
            unsafe { SQLFetch(handles::to_handle(stmt.get())) },
            SQL_NO_DATA
        );
        free_connected_statement(env, dbc, stmt);
    }

    fn forward_page_max_rows() {
        let (env, dbc, stmt, _server) =
            forward_pages_environment(|| fetch_test_page([2, 3, 4], true));
        // SAFETY: the statement token is live and integer attributes are passed
        // by value in ValuePtr.
        assert_eq!(
            unsafe {
                SQLSetStmtAttr(
                    handles::to_handle(stmt.get()),
                    SQL_ATTR_MAX_ROWS,
                    3 as SQLPOINTER,
                    0,
                )
            },
            SQL_SUCCESS
        );
        let statement = handles::get_stmt(stmt).expect("stmt");
        let limit = statement.attributes().max_rows();
        assert_eq!(limit, 3);
        let mut value: i32 = 0;
        let mut indicator: SQLLEN = 0;
        install_bound_forward_page(
            stmt,
            fetch_test_page([1], true),
            limit,
            &mut value,
            &mut indicator,
        );
        for (expected, row_number) in [(1, 1), (2, 2), (3, 3)] {
            value = 0;
            indicator = 0;
            // SAFETY: the statement token is live and the bound buffers outlive
            // the call.
            assert_eq!(
                unsafe { SQLFetch(handles::to_handle(stmt.get())) },
                SQL_SUCCESS,
                "fetch limit row {expected}"
            );
            assert_eq!((value, indicator), (expected, 4));
            assert_eq!(statement_row_number(stmt), (SQL_SUCCESS, row_number));
        }
        // SAFETY: as above.
        assert_eq!(
            unsafe { SQLFetch(handles::to_handle(stmt.get())) },
            SQL_NO_DATA
        );
        // SAFETY: as above.
        assert_eq!(
            unsafe { SQLFetch(handles::to_handle(stmt.get())) },
            SQL_NO_DATA
        );
        free_connected_statement(env, dbc, stmt);
    }

    /// The rows, row numbers, `SQLGetData`, `SQL_NO_DATA`, and
    /// `SQL_ATTR_MAX_ROWS` behavior stay unchanged across a forward-only page
    /// boundary while the consumed page rows are released before the request.
    #[test]
    fn forward_only_fetch_across_pages_preserves_rows_and_limit() {
        forward_page_rows_and_get_data();
        forward_page_max_rows();
    }

    /// A failed forward-only page request installs no page: the current row,
    /// row number, `has_more`, and retryability are kept.
    #[test]
    fn failed_forward_page_request_leaves_the_cursor_retryable() {
        let (env_id, sidecar, _server) = failing_fetch_environment();
        let dbc_id = handles::alloc_dbc(env_id, handles::WireConnId::new(1)).expect("dbc");
        handles::get_dbc(dbc_id).expect("dbc").mark_connected();
        let stmt_id = handles::alloc_stmt(dbc_id).expect("stmt");
        let statement = handles::get_stmt(stmt_id).expect("stmt");
        assert_eq!(
            install_result(
                &statement,
                flex_odbc_proto::Result {
                    columns: vec![fetch_test_column()],
                },
                fetch_test_page([1], true),
                0,
                CursorType::ForwardOnly,
            ),
            SQL_SUCCESS
        );

        // SAFETY: the statement token is live and connected.
        assert_eq!(
            unsafe { SQLFetch(handles::to_handle(stmt_id.get())) },
            SQL_SUCCESS
        );
        let cursor_state = || {
            let (cursor, generation) = statement.take_cursor();
            let state = {
                let result_set = cursor.as_ref().expect("result set");
                (
                    result_set.cursor.row_number(),
                    result_set.cursor.current_row().cloned(),
                    result_set
                        .cursor
                        .needs_page(CursorType::ForwardOnly, 0, 0, 1),
                    result_set.cursor.current_is_valid(),
                )
            };
            statement.restore_cursor(cursor, generation);
            state
        };
        let positioned = cursor_state();
        assert_eq!(positioned.0, 1);
        assert!(positioned.1.is_some());
        assert_eq!(positioned.2, Some(0), "has_more and not exhausted");
        assert!(positioned.3);

        // The next fetch requests a page and the transport fails.
        // SAFETY: the statement token is live and connected.
        assert_eq!(
            unsafe { SQLFetch(handles::to_handle(stmt_id.get())) },
            SQL_ERROR
        );
        assert_eq!(first_sql_state(stmt_id), "08S01");
        assert!(sidecar.session_is_dead());
        assert_eq!(cursor_state(), positioned);

        // A retry still attempts the page request and fails instead of
        // reporting SQL_NO_DATA.
        // SAFETY: as above.
        assert_eq!(
            unsafe { SQLFetch(handles::to_handle(stmt_id.get())) },
            SQL_ERROR
        );
        assert_eq!(first_sql_state(stmt_id), "08S01");
        assert_eq!(cursor_state(), positioned);
        free_connected_statement(env_id, dbc_id, stmt_id);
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

        let prepared = [crate::odbc::domain::Column {
            name: "prepared".to_owned(),
            ..Default::default()
        }];
        assert!(
            stmt.ird().materialize(&prepared).is_ok(),
            "prepare-time IRD"
        );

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
            !stmt.has_open_cursor(),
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
            let (mut guard, generation) = statement.take_cursor();
            let result_set = guard.as_mut().expect("result set");
            let _ = result_set.cursor.advance();
            statement.restore_cursor(guard, generation);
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
        let error = invalid_statement_encoding();
        assert_eq!(error.state, SqlState::InvalidCharacterValueForCast);

        let normalizer = crate::odbc::sql_normalize::Normalizer::for_dialect(
            crate::odbc::sql_normalize::SqlDialect::Tsql,
        );
        for mode in [
            crate::odbc::sql_normalize::Mode::Normalized,
            crate::odbc::sql_normalize::Mode::Raw,
        ] {
            let error =
                normalize_wide_statement(&normalizer, &[b'S' as u16, 0xD800], mode).unwrap_err();
            assert_eq!(error.state, SqlState::InvalidCharacterValueForCast);
        }
    }

    /// A sidecar whose operation replies come from a test closure.
    struct DetailStub {
        reply: Box<dyn Fn(&Request) -> OperationResponse + Send + Sync>,
    }

    #[async_trait]
    impl SidecarService for DetailStub {
        async fn call(
            &self,
            request: TonicRequest<Request>,
        ) -> Result<TonicResponse<Response>, Status> {
            let request = request.into_inner();
            let request_id = request.request_id;
            let body = match &request.body {
                Some(request::Body::Hello(_)) => response::Body::Hello(HelloResponse {
                    version: PROTOCOL_VERSION,
                    implementation: "detail-test".to_owned(),
                    ..Default::default()
                }),
                Some(request::Body::AllocEnv(_)) => response::Body::Operation(OperationResponse {
                    success: true,
                    ..Default::default()
                }),
                _ => response::Body::Operation((self.reply)(&request)),
            };
            Ok(TonicResponse::new(Response {
                protocol_version: PROTOCOL_VERSION,
                request_id,
                body: Some(body),
            }))
        }
    }

    /// A connected statement with a plaintext test sidecar installed.
    fn detail_environment(
        reply: impl Fn(&Request) -> OperationResponse + Send + Sync + 'static,
    ) -> (handles::EnvId, handles::DbcId, handles::StmtId, TestServer) {
        let server = TestServer::start(DetailStub {
            reply: Box::new(reply),
        });
        let sidecar =
            Arc::new(Sidecar::connect_grpc_plaintext(server.endpoint()).expect("sidecar"));
        let next_request_id = crate::sidecar::run_handshake(&*sidecar, 0, WAIT).expect("handshake");
        let env_id = handles::alloc_env();
        let env = handles::get_env(env_id).expect("environment");
        let plan = GrpcClientPlan {
            uri_host: "127.0.0.1".to_owned(),
            port: 1,
            server_name: "localhost".to_owned(),
            loopback: true,
            cert_pem: None,
            key_pem: None,
            token: None,
            token_property: None,
            idle_timeout: None,
            max_call: crate::config::DEFAULT_TRANSPORT_MAX_CALL,
            pin: None,
            launch: None,
        };
        env.install_sidecar(sidecar, plan, next_request_id);
        let dbc = handles::alloc_dbc(env_id, handles::WireConnId::new(1)).expect("dbc");
        handles::get_dbc(dbc).expect("dbc").mark_connected();
        let stmt = handles::alloc_stmt(dbc).expect("stmt");
        (env_id, dbc, stmt, server)
    }

    fn detail_column(detail: Option<ColumnDetail>) -> Column {
        Column {
            name: "c".to_owned(),
            type_code: i32::from(SQL_INTEGER),
            column_size: 10,
            decimal_digits: 0,
            nullable: false,
            nullability: None,
            detail,
        }
    }

    fn malformed_detail() -> ColumnDetail {
        ColumnDetail {
            updatable: Some(3),
            ..Default::default()
        }
    }

    fn operation_result(columns: Vec<Column>) -> OperationResponse {
        OperationResponse {
            success: true,
            result: Some(flex_odbc_proto::Result { columns }),
            page: Some(Page::default()),
            ..Default::default()
        }
    }

    fn prepare_text(stmt: handles::StmtId, sql: &str) -> SQLRETURN {
        let mut text = sql.as_bytes().to_vec();
        text.push(0);
        // SAFETY: the text is NUL-terminated and the statement token is live.
        unsafe {
            SQLPrepare(
                handles::to_handle(stmt.get()),
                text.as_mut_ptr(),
                SQL_NTS as SQLINTEGER,
            )
        }
    }

    fn exec_direct_text(stmt: handles::StmtId, sql: &str) -> SQLRETURN {
        let mut text = sql.as_bytes().to_vec();
        text.push(0);
        // SAFETY: the text is NUL-terminated and the statement token is live.
        unsafe {
            SQLExecDirect(
                handles::to_handle(stmt.get()),
                text.as_mut_ptr(),
                SQL_NTS as SQLINTEGER,
            )
        }
    }

    fn first_statement_sqlstate(stmt: handles::StmtId) -> String {
        let mut state = [0u8; 6];
        let mut native: SQLINTEGER = 0;
        let mut message = [0u8; 256];
        let mut message_length: SQLSMALLINT = 0;
        // SAFETY: every output buffer is live for its documented length.
        let return_code = unsafe {
            SQLGetDiagRec(
                SQL_HANDLE_STMT,
                handles::to_handle(stmt.get()),
                1,
                state.as_mut_ptr(),
                &mut native,
                message.as_mut_ptr(),
                message.len() as SQLSMALLINT,
                &mut message_length,
            )
        };
        assert_eq!(return_code, SQL_SUCCESS, "diagnostic record");
        String::from_utf8_lossy(&state[..5]).into_owned()
    }

    fn first_descriptor_sqlstate(ird: SQLHDESC) -> String {
        let mut state = [0u8; 6];
        let mut native: SQLINTEGER = 0;
        let mut message = [0u8; 256];
        let mut message_length: SQLSMALLINT = 0;
        // SAFETY: every output buffer is live for its documented length.
        let return_code = unsafe {
            SQLGetDiagRec(
                SQL_HANDLE_DESC,
                ird,
                1,
                state.as_mut_ptr(),
                &mut native,
                message.as_mut_ptr(),
                message.len() as SQLSMALLINT,
                &mut message_length,
            )
        };
        assert_eq!(return_code, SQL_SUCCESS, "descriptor diagnostic record");
        String::from_utf8_lossy(&state[..5]).into_owned()
    }

    fn assert_ird_gate_unprepared(stmt: handles::StmtId) {
        let statement = handles::get_stmt(stmt).expect("stmt");
        let ird = handles::to_handle(statement.descriptor_handles()[2]);
        let mut buffer = [0u8; 16];
        let mut length: SQLINTEGER = 0;
        // SAFETY: the descriptor is live and the output buffers are writable.
        let return_code = unsafe {
            SQLGetDescField(
                ird,
                1,
                SQL_DESC_TYPE_NAME as SQLSMALLINT,
                buffer.as_mut_ptr().cast(),
                buffer.len() as SQLINTEGER,
                &mut length,
            )
        };
        assert_eq!(return_code, SQL_NO_DATA);
        assert_eq!(first_statement_sqlstate(stmt), "HY007");

        let mut nullable: SQLSMALLINT = -1;
        // SAFETY: the descriptor is live and every output pointer is null
        // except `nullable`.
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
                &mut nullable,
            )
        };
        assert_eq!(return_code, SQL_NO_DATA);
        assert_eq!(first_descriptor_sqlstate(ird), "HY007");
    }

    fn num_result_cols(stmt: handles::StmtId) -> (SQLRETURN, SQLSMALLINT) {
        let mut count: SQLSMALLINT = -1;
        // SAFETY: the statement token is live and `count` is writable.
        let return_code = unsafe { SQLNumResultCols(handles::to_handle(stmt.get()), &mut count) };
        (return_code, count)
    }

    fn describe_col_outputs(
        stmt: handles::StmtId,
        column: SQLUSMALLINT,
    ) -> (
        SQLRETURN,
        Vec<u8>,
        SQLSMALLINT,
        SQLSMALLINT,
        SQLULEN,
        SQLSMALLINT,
        SQLSMALLINT,
    ) {
        let mut name = [0xAAu8; 64];
        let mut name_length: SQLSMALLINT = 0;
        let mut data_type: SQLSMALLINT = 0;
        let mut column_size: SQLULEN = 0;
        let mut decimal_digits: SQLSMALLINT = 0;
        let mut nullable: SQLSMALLINT = 0;
        // SAFETY: every output buffer is live for its documented width.
        let return_code = unsafe {
            SQLDescribeCol(
                handles::to_handle(stmt.get()),
                column,
                name.as_mut_ptr(),
                name.len() as SQLSMALLINT,
                &mut name_length,
                &mut data_type,
                &mut column_size,
                &mut decimal_digits,
                &mut nullable,
            )
        };
        (
            return_code,
            name.to_vec(),
            name_length,
            data_type,
            column_size,
            decimal_digits,
            nullable,
        )
    }

    #[allow(clippy::type_complexity)]
    fn get_desc_rec_outputs(
        ird: SQLHDESC,
        record: SQLSMALLINT,
    ) -> (
        SQLRETURN,
        Vec<u8>,
        SQLSMALLINT,
        SQLSMALLINT,
        SQLSMALLINT,
        SQLLEN,
        SQLSMALLINT,
        SQLSMALLINT,
        SQLSMALLINT,
    ) {
        let mut name = [0xAAu8; 64];
        let mut name_length: SQLSMALLINT = 0;
        let mut data_type: SQLSMALLINT = 0;
        let mut sub_type: SQLSMALLINT = 0;
        let mut length: SQLLEN = 0;
        let mut precision: SQLSMALLINT = 0;
        let mut scale: SQLSMALLINT = 0;
        let mut nullable: SQLSMALLINT = 0;
        // SAFETY: every output buffer is live for its documented width.
        let return_code = unsafe {
            SQLGetDescRec(
                ird,
                record,
                name.as_mut_ptr(),
                name.len() as SQLSMALLINT,
                &mut name_length,
                &mut data_type,
                &mut sub_type,
                &mut length,
                &mut precision,
                &mut scale,
                &mut nullable,
            )
        };
        (
            return_code,
            name.to_vec(),
            name_length,
            data_type,
            sub_type,
            length,
            precision,
            scale,
            nullable,
        )
    }

    fn col_attribute_numeric(
        stmt: handles::StmtId,
        column: SQLUSMALLINT,
        field: SQLUSMALLINT,
    ) -> (SQLRETURN, SQLLEN) {
        let mut value: SQLLEN = -1;
        // SAFETY: the statement token is live and `value` is writable; the
        // unused character arguments are null.
        let return_code = unsafe {
            SQLColAttribute(
                handles::to_handle(stmt.get()),
                column,
                field,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                &mut value,
            )
        };
        (return_code, value)
    }

    fn col_attribute_text(
        stmt: handles::StmtId,
        column: SQLUSMALLINT,
        field: SQLUSMALLINT,
        buffer_length: SQLSMALLINT,
    ) -> (SQLRETURN, Vec<u8>, SQLSMALLINT) {
        let mut buffer = vec![0xAAu8; buffer_length.max(0) as usize];
        let mut length: SQLSMALLINT = -1;
        // SAFETY: `buffer` is writable for `buffer_length` bytes and `length`
        // is writable; the unused numeric pointer is null.
        let return_code = unsafe {
            SQLColAttribute(
                handles::to_handle(stmt.get()),
                column,
                field,
                buffer.as_mut_ptr().cast(),
                buffer_length,
                &mut length,
                std::ptr::null_mut(),
            )
        };
        (return_code, buffer, length)
    }

    fn col_attribute_wide_bytes(
        stmt: handles::StmtId,
        column: SQLUSMALLINT,
        field: SQLUSMALLINT,
        buffer_length: SQLSMALLINT,
    ) -> (SQLRETURN, Vec<u8>, SQLSMALLINT) {
        let mut buffer = vec![0xAAu8; buffer_length.max(0) as usize];
        let mut length: SQLSMALLINT = -1;
        // SAFETY: `buffer` is writable for `buffer_length` bytes and `length`
        // is writable; the unused numeric pointer is null.
        let return_code = unsafe {
            SQLColAttributeW(
                handles::to_handle(stmt.get()),
                column,
                field,
                buffer.as_mut_ptr().cast(),
                buffer_length,
                &mut length,
                std::ptr::null_mut(),
            )
        };
        (return_code, buffer, length)
    }

    fn wide_units(text: &str) -> Vec<u16> {
        text.encode_utf16().collect()
    }

    #[test]
    fn malformed_detail_in_prepare_leaves_empty_ird_and_unprepared() {
        let (env, dbc, stmt, _server) =
            detail_environment(|_| operation_result(vec![detail_column(Some(malformed_detail()))]));
        assert_eq!(prepare_text(stmt, "SELECT 1"), SQL_ERROR);
        assert_eq!(first_statement_sqlstate(stmt), "HY000");
        let statement = handles::get_stmt(stmt).expect("stmt");
        assert!(!statement.is_prepared());
        assert_eq!(statement.ird().record_count(), 0);
        let (return_code, _) = num_result_cols(stmt);
        assert_eq!(return_code, SQL_ERROR);
        assert_eq!(first_statement_sqlstate(stmt), "HY010");
        let (return_code, ..) = describe_col_outputs(stmt, 1);
        assert_eq!(return_code, SQL_ERROR);
        assert_ird_gate_unprepared(stmt);
        free_connected_statement(env, dbc, stmt);
    }

    #[test]
    fn malformed_detail_in_exec_direct_leaves_no_ird() {
        let (env, dbc, stmt, _server) =
            detail_environment(|_| operation_result(vec![detail_column(Some(malformed_detail()))]));
        assert_eq!(exec_direct_text(stmt, "SELECT 1"), SQL_ERROR);
        assert_eq!(first_statement_sqlstate(stmt), "HY000");
        let statement = handles::get_stmt(stmt).expect("stmt");
        assert!(!statement.has_open_cursor());
        assert_eq!(statement.ird().record_count(), 0);
        let (return_code, _) = num_result_cols(stmt);
        assert_eq!(return_code, SQL_ERROR);
        assert_eq!(first_statement_sqlstate(stmt), "HY010");
        let (return_code, ..) = describe_col_outputs(stmt, 1);
        assert_eq!(return_code, SQL_ERROR);
        assert_ird_gate_unprepared(stmt);
        free_connected_statement(env, dbc, stmt);
    }

    #[test]
    fn malformed_detail_in_execute_keeps_the_prepared_ird() {
        let execute_calls = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let counter = Arc::clone(&execute_calls);
        let (env, dbc, stmt, _server) = detail_environment(move |request| match &request.body {
            Some(request::Body::Prepare(_)) => {
                operation_result(vec![detail_column(Some(ColumnDetail {
                    type_name: Some("prepared_type".to_owned()),
                    ..Default::default()
                }))])
            }
            Some(request::Body::Execute(_)) => {
                let call = counter.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                if call == 0 {
                    operation_result(vec![detail_column(Some(malformed_detail()))])
                } else {
                    operation_result(vec![detail_column(Some(ColumnDetail {
                        type_name: Some("executed_type".to_owned()),
                        ..Default::default()
                    }))])
                }
            }
            _ => OperationResponse {
                success: true,
                ..Default::default()
            },
        });
        assert_eq!(prepare_text(stmt, "SELECT 1"), SQL_SUCCESS);
        let (return_code, buffer, length) = col_attribute_text(stmt, 1, SQL_DESC_TYPE_NAME, 64);
        assert_eq!(return_code, SQL_SUCCESS);
        assert_eq!(&buffer[..length as usize], b"prepared_type");

        assert_eq!(
            unsafe { SQLExecute(handles::to_handle(stmt.get())) },
            SQL_ERROR
        );
        assert_eq!(first_statement_sqlstate(stmt), "HY000");
        let (return_code, buffer, length) = col_attribute_text(stmt, 1, SQL_DESC_TYPE_NAME, 64);
        assert_eq!(return_code, SQL_SUCCESS);
        assert_eq!(&buffer[..length as usize], b"prepared_type");
        let (return_code, count) = num_result_cols(stmt);
        assert_eq!(return_code, SQL_SUCCESS);
        assert_eq!(count, 1);

        assert_eq!(
            unsafe { SQLExecute(handles::to_handle(stmt.get())) },
            SQL_SUCCESS
        );
        let (return_code, buffer, length) = col_attribute_text(stmt, 1, SQL_DESC_TYPE_NAME, 64);
        assert_eq!(return_code, SQL_SUCCESS);
        assert_eq!(&buffer[..length as usize], b"executed_type");
        free_connected_statement(env, dbc, stmt);
    }

    #[test]
    fn malformed_detail_in_catalog_reply_leaves_an_empty_ird() {
        let (env, dbc, stmt, _server) =
            detail_environment(|_| operation_result(vec![detail_column(Some(malformed_detail()))]));
        // SAFETY: the statement token is live and every filter is null.
        let return_code = unsafe {
            SQLTables(
                handles::to_handle(stmt.get()),
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            )
        };
        assert_eq!(return_code, SQL_ERROR);
        assert_eq!(first_statement_sqlstate(stmt), "HY000");
        let statement = handles::get_stmt(stmt).expect("stmt");
        assert!(!statement.has_open_cursor());
        assert_eq!(statement.ird().record_count(), 0);
        let (return_code, _) = num_result_cols(stmt);
        assert_eq!(return_code, SQL_ERROR);
        assert_eq!(first_statement_sqlstate(stmt), "HY010");
        assert_ird_gate_unprepared(stmt);
        free_connected_statement(env, dbc, stmt);
    }

    #[test]
    fn malformed_detail_in_more_results_discards_the_current_result() {
        let (env, dbc, stmt, _server) = detail_environment(|request| match &request.body {
            Some(request::Body::ExecDirect(_)) => {
                operation_result(vec![detail_column(Some(ColumnDetail {
                    type_name: Some("first".to_owned()),
                    ..Default::default()
                }))])
            }
            Some(request::Body::MoreResults(_)) => {
                operation_result(vec![detail_column(Some(malformed_detail()))])
            }
            _ => OperationResponse {
                success: true,
                ..Default::default()
            },
        });
        assert_eq!(exec_direct_text(stmt, "SELECT 1"), SQL_SUCCESS);
        let (return_code, buffer, length) = col_attribute_text(stmt, 1, SQL_DESC_TYPE_NAME, 64);
        assert_eq!(return_code, SQL_SUCCESS);
        assert_eq!(&buffer[..length as usize], b"first");

        assert_eq!(
            unsafe { SQLMoreResults(handles::to_handle(stmt.get())) },
            SQL_ERROR
        );
        assert_eq!(first_statement_sqlstate(stmt), "HY000");
        let statement = handles::get_stmt(stmt).expect("stmt");
        assert!(statement.is_executed());
        assert!(!statement.has_open_cursor());
        assert_eq!(statement.ird().record_count(), 1);
        let (return_code, buffer, length) = col_attribute_text(stmt, 1, SQL_DESC_TYPE_NAME, 64);
        assert_eq!(return_code, SQL_SUCCESS);
        assert_eq!(&buffer[..length as usize], b"first");
        let ird = handles::to_handle(statement.descriptor_handles()[2]);
        let record = get_desc_rec_outputs(ird, 1);
        assert_eq!(record.0, SQL_SUCCESS);
        assert_eq!(&record.1[..record.2 as usize], b"c");
        assert_eq!(
            unsafe { SQLFetch(handles::to_handle(stmt.get())) },
            SQL_ERROR
        );
        assert_eq!(first_statement_sqlstate(stmt), "24000");
        free_connected_statement(env, dbc, stmt);
    }

    #[test]
    fn get_type_info_uses_the_detail_fallbacks() {
        let (env, dbc, stmt) = connected_statement();
        // SAFETY: the statement token is live; SQL_ALL_TYPES is host-local.
        let return_code = unsafe {
            SQLGetTypeInfo(
                handles::to_handle(stmt.get()),
                crate::odbc::type_info::SQL_ALL_TYPES,
            )
        };
        assert_eq!(return_code, SQL_SUCCESS);

        let (return_code, buffer, length) = col_attribute_text(stmt, 1, SQL_DESC_TYPE_NAME, 64);
        assert_eq!(return_code, SQL_SUCCESS);
        assert_eq!(&buffer[..length as usize], b"varchar");
        let (return_code, buffer, length) =
            col_attribute_text(stmt, 1, SQL_DESC_LOCAL_TYPE_NAME, 64);
        assert_eq!(return_code, SQL_SUCCESS);
        assert_eq!(&buffer[..length as usize], b"varchar");
        for field in [
            SQL_DESC_CATALOG_NAME,
            SQL_DESC_SCHEMA_NAME,
            SQL_DESC_TABLE_NAME,
            SQL_DESC_BASE_TABLE_NAME,
            SQL_DESC_BASE_COLUMN_NAME,
        ] {
            let (return_code, buffer, length) = col_attribute_text(stmt, 1, field, 64);
            assert_eq!(return_code, SQL_SUCCESS);
            assert_eq!(length, 0);
            assert_eq!(buffer[0], 0);
        }
        for (field, expected) in [
            (SQL_DESC_UPDATABLE, 2),
            (SQL_DESC_SEARCHABLE, 3),
            (SQL_DESC_CASE_SENSITIVE, 0),
            (SQL_DESC_AUTO_UNIQUE_VALUE, 0),
            (SQL_DESC_FIXED_PREC_SCALE, 0),
            (SQL_DESC_UNSIGNED, 1),
            (SQL_DESC_NUM_PREC_RADIX, 0),
        ] {
            let (return_code, value) = col_attribute_numeric(stmt, 1, field);
            assert_eq!(return_code, SQL_SUCCESS, "field {field}");
            assert_eq!(value, expected, "field {field}");
        }

        let (return_code, buffer, length) = col_attribute_text(stmt, 2, SQL_DESC_TYPE_NAME, 64);
        assert_eq!(return_code, SQL_SUCCESS);
        assert_eq!(&buffer[..length as usize], b"smallint");
        for (field, expected) in [
            (SQL_DESC_SEARCHABLE, 2),
            (SQL_DESC_UNSIGNED, 0),
            (SQL_DESC_NUM_PREC_RADIX, 10),
        ] {
            let (return_code, value) = col_attribute_numeric(stmt, 2, field);
            assert_eq!(return_code, SQL_SUCCESS, "field {field}");
            assert_eq!(value, expected, "field {field}");
        }
        free_connected_statement(env, dbc, stmt);
    }

    #[test]
    fn close_cursor_restores_prepared_detail_values() {
        let (env, dbc, stmt, _server) = detail_environment(|request| match &request.body {
            Some(request::Body::Prepare(_)) => {
                operation_result(vec![detail_column(Some(ColumnDetail {
                    type_name: Some("prepared_name".to_owned()),
                    ..Default::default()
                }))])
            }
            Some(request::Body::Execute(_)) => {
                operation_result(vec![detail_column(Some(ColumnDetail {
                    type_name: Some("executed_name".to_owned()),
                    ..Default::default()
                }))])
            }
            _ => OperationResponse {
                success: true,
                ..Default::default()
            },
        });
        assert_eq!(prepare_text(stmt, "SELECT 1"), SQL_SUCCESS);
        let (return_code, buffer, length) = col_attribute_text(stmt, 1, SQL_DESC_TYPE_NAME, 64);
        assert_eq!(return_code, SQL_SUCCESS);
        assert_eq!(&buffer[..length as usize], b"prepared_name");

        assert_eq!(
            unsafe { SQLExecute(handles::to_handle(stmt.get())) },
            SQL_SUCCESS
        );
        let (return_code, buffer, length) = col_attribute_text(stmt, 1, SQL_DESC_TYPE_NAME, 64);
        assert_eq!(return_code, SQL_SUCCESS);
        assert_eq!(&buffer[..length as usize], b"executed_name");

        assert_eq!(
            unsafe { SQLFreeStmt(handles::to_handle(stmt.get()), SQL_CLOSE) },
            SQL_SUCCESS
        );
        let statement = handles::get_stmt(stmt).expect("stmt");
        assert!(!statement.has_open_cursor());
        let (return_code, buffer, length) = col_attribute_text(stmt, 1, SQL_DESC_TYPE_NAME, 64);
        assert_eq!(return_code, SQL_SUCCESS);
        assert_eq!(&buffer[..length as usize], b"prepared_name");
        let (return_code, count) = num_result_cols(stmt);
        assert_eq!(return_code, SQL_SUCCESS);
        assert_eq!(count, 1);
        free_connected_statement(env, dbc, stmt);
    }

    #[test]
    fn describe_col_and_get_desc_rec_ignore_column_detail() {
        let (env, dbc, stmt) = connected_statement();
        let statement = handles::get_stmt(stmt).expect("stmt");
        let base = crate::odbc::domain::Column {
            name: "c".to_owned(),
            type_code: i32::from(SQL_INTEGER),
            column_size: 10,
            decimal_digits: 0,
            nullable: false,
            nullability: Some(0),
            detail: None,
        };
        let detailed = crate::odbc::domain::Column {
            detail: Some(crate::odbc::domain::ColumnDetail {
                type_name: Some("ignored_type".to_owned()),
                local_type_name: Some("ignored_local".to_owned()),
                base_catalog_name: Some("ignored_catalog".to_owned()),
                base_schema_name: Some("ignored_schema".to_owned()),
                base_table_name: Some("ignored_table".to_owned()),
                base_column_name: Some("ignored_column".to_owned()),
                updatable: Some(1),
                searchable: Some(1),
                case_sensitive: Some(true),
                auto_unique_value: Some(true),
                fixed_prec_scale: Some(true),
                unsigned: Some(true),
                num_prec_radix: Some(2),
            }),
            ..base.clone()
        };
        statement
            .ird()
            .materialize(&[base, detailed])
            .expect("materialize");
        statement.mark_executed(0);

        let plain = describe_col_outputs(stmt, 1);
        let described = describe_col_outputs(stmt, 2);
        assert_eq!(plain.0, SQL_SUCCESS);
        assert_eq!(plain, described);

        let ird = handles::to_handle(statement.descriptor_handles()[2]);
        let plain_record = get_desc_rec_outputs(ird, 1);
        let detailed_record = get_desc_rec_outputs(ird, 2);
        assert_eq!(plain_record.0, SQL_SUCCESS);
        assert_eq!(plain_record, detailed_record);
        free_connected_statement(env, dbc, stmt);
    }

    #[test]
    fn non_ascii_type_name_ansi_and_wide_use_their_code_pages() {
        let (env, dbc, stmt, _server) = detail_environment(|request| match &request.body {
            Some(request::Body::ExecDirect(_)) => {
                operation_result(vec![detail_column(Some(ColumnDetail {
                    type_name: Some("a😀b".to_owned()),
                    local_type_name: Some("l😀z".to_owned()),
                    ..Default::default()
                }))])
            }
            _ => OperationResponse {
                success: true,
                ..Default::default()
            },
        });
        assert_eq!(exec_direct_text(stmt, "SELECT 1"), SQL_SUCCESS);

        for (field, text) in [
            (SQL_DESC_TYPE_NAME, "a😀b"),
            (SQL_DESC_LOCAL_TYPE_NAME, "l😀z"),
        ] {
            let expected = crate::platform::encode_ansi(text);
            assert!(
                expected.contains(&b'?'),
                "the active code page must replace the unrepresentable character"
            );
            let (return_code, buffer, length) = col_attribute_text(stmt, 1, field, 64);
            assert_eq!(return_code, SQL_SUCCESS, "field {field}");
            assert_eq!(length as usize, expected.len(), "field {field}");
            assert_eq!(&buffer[..expected.len()], expected.as_slice());
            assert_eq!(buffer[expected.len()], 0);

            let units = wide_units(text);
            let (return_code, wide, wide_length) = col_attribute_wide_bytes(stmt, 1, field, 64);
            assert_eq!(return_code, SQL_SUCCESS, "field {field}");
            assert_eq!(wide_length, (units.len() * 2) as SQLSMALLINT);
            let wide_units: Vec<u16> = wide[..wide_length as usize]
                .as_chunks::<2>()
                .0
                .iter()
                .map(|pair| u16::from_le_bytes(*pair))
                .collect();
            assert_eq!(wide_units, units);
            assert_eq!(
                &wide[wide_length as usize..wide_length as usize + 2],
                &[0, 0]
            );
        }
        free_connected_statement(env, dbc, stmt);
    }

    #[test]
    fn wide_column_detail_truncation_is_pair_safe() {
        let (env, dbc, stmt, _server) = detail_environment(|request| match &request.body {
            Some(request::Body::ExecDirect(_)) => {
                operation_result(vec![detail_column(Some(ColumnDetail {
                    type_name: Some("a😀b".to_owned()),
                    ..Default::default()
                }))])
            }
            _ => OperationResponse {
                success: true,
                ..Default::default()
            },
        });
        assert_eq!(exec_direct_text(stmt, "SELECT 1"), SQL_SUCCESS);

        // Six bytes leave four bytes for text: "a" plus the high surrogate
        // would split the pair, so the writer backs off to "a" and the NUL.
        let (return_code, buffer, length) =
            col_attribute_wide_bytes(stmt, 1, SQL_DESC_TYPE_NAME, 6);
        assert_eq!(return_code, SQL_SUCCESS_WITH_INFO);
        assert_eq!(length, 8);
        assert_eq!(&buffer[..4], &[b'a', 0, 0, 0]);
        assert_eq!(first_statement_sqlstate(stmt), "01004");

        // An odd byte length is rejected before anything is written.
        let (return_code, buffer, _) = col_attribute_wide_bytes(stmt, 1, SQL_DESC_TYPE_NAME, 5);
        assert_eq!(return_code, SQL_ERROR);
        assert_eq!(first_statement_sqlstate(stmt), "HY090");
        assert!(buffer.iter().all(|byte| *byte == 0xAA));
        free_connected_statement(env, dbc, stmt);
    }

    /// A sidecar that answers the handshake and fails every `free_cursor` with
    /// a non-fatal server rejection or a fatal unavailable status.
    struct FailingFreeCursor {
        fatal: bool,
    }

    #[async_trait]
    impl SidecarService for FailingFreeCursor {
        async fn call(
            &self,
            request: TonicRequest<Request>,
        ) -> Result<TonicResponse<Response>, Status> {
            let request = request.into_inner();
            let request_id = request.request_id;
            let body = match request.body {
                Some(request::Body::Hello(_)) => response::Body::Hello(HelloResponse {
                    version: PROTOCOL_VERSION,
                    implementation: "release-test".to_owned(),
                    ..Default::default()
                }),
                Some(request::Body::AllocEnv(_)) => response::Body::Operation(OperationResponse {
                    success: true,
                    ..Default::default()
                }),
                Some(request::Body::FreeCursor(_)) => {
                    return Err(if self.fatal {
                        Status::unavailable("the sidecar is gone")
                    } else {
                        Status::failed_precondition("the cursor could not be released")
                    });
                }
                _ => response::Body::Operation(OperationResponse {
                    success: true,
                    ..Default::default()
                }),
            };
            Ok(TonicResponse::new(Response {
                protocol_version: PROTOCOL_VERSION,
                request_id,
                body: Some(body),
            }))
        }
    }

    /// A sidecar that answers the handshake and fails every `FetchRequest` with
    /// a fatal unavailable status.
    struct FailingFetch;

    #[async_trait]
    impl SidecarService for FailingFetch {
        async fn call(
            &self,
            request: TonicRequest<Request>,
        ) -> Result<TonicResponse<Response>, Status> {
            let request = request.into_inner();
            let request_id = request.request_id;
            let body = match &request.body {
                Some(request::Body::Hello(_)) => response::Body::Hello(HelloResponse {
                    version: PROTOCOL_VERSION,
                    implementation: "fetch-test".to_owned(),
                    ..Default::default()
                }),
                Some(request::Body::AllocEnv(_)) => response::Body::Operation(OperationResponse {
                    success: true,
                    ..Default::default()
                }),
                Some(request::Body::Fetch(_)) => {
                    return Err(Status::unavailable("the sidecar is gone"));
                }
                _ => response::Body::Operation(OperationResponse {
                    success: true,
                    ..Default::default()
                }),
            };
            Ok(TonicResponse::new(Response {
                protocol_version: PROTOCOL_VERSION,
                request_id,
                body: Some(body),
            }))
        }
    }

    /// An environment with a plaintext test sidecar that fails `FetchRequest`.
    fn failing_fetch_environment() -> (handles::EnvId, Arc<Sidecar>, TestServer) {
        let server = TestServer::start(FailingFetch);
        let sidecar =
            Arc::new(Sidecar::connect_grpc_plaintext(server.endpoint()).expect("sidecar"));
        let next_request_id = crate::sidecar::run_handshake(&*sidecar, 0, WAIT).expect("handshake");
        let env_id = handles::alloc_env();
        let env = handles::get_env(env_id).expect("environment");
        let plan = GrpcClientPlan {
            uri_host: "127.0.0.1".to_owned(),
            port: 1,
            server_name: "localhost".to_owned(),
            loopback: true,
            cert_pem: None,
            key_pem: None,
            token: None,
            token_property: None,
            idle_timeout: None,
            max_call: crate::config::DEFAULT_TRANSPORT_MAX_CALL,
            pin: None,
            launch: None,
        };
        env.install_sidecar(sidecar.clone(), plan, next_request_id);
        (env_id, sidecar, server)
    }

    /// An environment with a plaintext test sidecar installed, as in the
    /// connect tests' `Fixture::new`.
    fn sidecar_environment(fatal: bool) -> (handles::EnvId, Arc<Sidecar>, TestServer) {
        let server = TestServer::start(FailingFreeCursor { fatal });
        let sidecar =
            Arc::new(Sidecar::connect_grpc_plaintext(server.endpoint()).expect("sidecar"));
        let next_request_id = crate::sidecar::run_handshake(&*sidecar, 0, WAIT).expect("handshake");
        let env_id = handles::alloc_env();
        let env = handles::get_env(env_id).expect("environment");
        let plan = GrpcClientPlan {
            uri_host: "127.0.0.1".to_owned(),
            port: 1,
            server_name: "localhost".to_owned(),
            loopback: true,
            cert_pem: None,
            key_pem: None,
            token: None,
            token_property: None,
            idle_timeout: None,
            max_call: crate::config::DEFAULT_TRANSPORT_MAX_CALL,
            pin: None,
            launch: None,
        };
        env.install_sidecar(sidecar.clone(), plan, next_request_id);
        (env_id, sidecar, server)
    }

    /// A connected statement with one buffered row in an open cursor.
    fn statement_with_buffered_page(env_id: handles::EnvId) -> (handles::DbcId, handles::StmtId) {
        let dbc_id = handles::alloc_dbc(env_id, handles::WireConnId::new(1)).expect("dbc");
        handles::get_dbc(dbc_id).expect("dbc").mark_connected();
        let stmt_id = handles::alloc_stmt(dbc_id).expect("stmt");
        let stmt = handles::get_stmt(stmt_id).expect("stmt");
        let result = flex_odbc_proto::Result {
            columns: vec![Column {
                name: "id".to_owned(),
                type_code: 4,
                column_size: 10,
                decimal_digits: 0,
                nullable: true,
                nullability: None,
                detail: None,
            }],
        };
        let page = Page {
            rows: vec![Row {
                bookmark: 0,
                cells: vec![Cell {
                    null: false,
                    value: Some(flex_odbc_proto::Value {
                        kind: Some(flex_odbc_proto::value::Kind::Integer(1)),
                    }),
                }],
            }],
            has_more: false,
            ..Default::default()
        };
        assert_eq!(
            install_result(&stmt, result, page, 0, CursorType::ForwardOnly),
            SQL_SUCCESS
        );
        (dbc_id, stmt_id)
    }

    /// A non-fatal `free_cursor` failure keeps the buffered page and the
    /// session usable: the fatal/non-fatal predicate truth table, and the
    /// retained cursor for a non-fatal server rejection.
    #[test]
    fn a_release_failure_keeps_the_page_for_every_error_class() {
        // The predicate truth table: non-fatal classes keep the session usable.
        let non_fatal = [
            IpcError::Timeout { deadline_ms: 1 },
            IpcError::Aborted,
            IpcError::Cancelled,
            IpcError::Server {
                request_id: 1,
                code: "FailedPrecondition".to_owned(),
                message: "rejected".to_owned(),
            },
            IpcError::OversizeRequest {
                encoded_len: 1,
                limit: 0,
            },
            IpcError::Reestablish(ReestablishError::new("reopen failed")),
        ];
        for error in &non_fatal {
            assert!(error.transport_applied_fate(), "{error:?} is non-fatal");
        }
        let decode_error = <flex_odbc_proto::Response as prost::Message>::decode(&[0xff][..])
            .expect_err("invalid protobuf");
        let fatal = [
            IpcError::Closed,
            IpcError::Protocol(ProtocolError::new("bad frame")),
            IpcError::Unauthenticated,
            IpcError::Decode(decode_error),
        ];
        for error in &fatal {
            assert!(!error.transport_applied_fate(), "{error:?} is fatal");
        }

        // Non-fatal: a server rejection posts HY000, keeps the cursor and the
        // buffered row, and leaves the session usable.
        let (env_id, sidecar, _server) = sidecar_environment(false);
        let env = handles::get_env(env_id).expect("environment");
        let (dbc_id, stmt_id) = statement_with_buffered_page(env_id);
        let dbc = handles::get_dbc(dbc_id).expect("dbc");
        let stmt = handles::get_stmt(stmt_id).expect("stmt");

        assert_eq!(
            release_cursor(&stmt, &dbc, &env, stmt_id),
            SQL_ERROR,
            "a non-fatal free_cursor failure is SQL_ERROR"
        );
        assert_eq!(first_sql_state(stmt_id), "HY000");
        assert!(stmt.has_open_cursor(), "the buffered cursor is kept");
        assert!(!sidecar.session_is_dead(), "the session stays usable");
        // SAFETY: the statement token is live and connected.
        assert_eq!(
            unsafe { SQLFetch(handles::to_handle(stmt_id.get())) },
            SQL_SUCCESS,
            "the buffered row is still fetchable"
        );
        // A retry still attempts the release instead of reporting 24000.
        assert_eq!(release_cursor(&stmt, &dbc, &env, stmt_id), SQL_ERROR);
        assert_eq!(first_sql_state(stmt_id), "HY000");
        // The session is usable for another request.
        let follow_up = env
            .request_with_refresh(
                &dbc,
                |connection_id| {
                    request::Body::FreeStmt(FreeStmtRequest {
                        connection_id,
                        statement_id: WireStmtId::from(stmt_id).get(),
                    })
                },
                None,
            )
            .expect("the session stays usable");
        assert!(matches!(
            follow_up,
            response::Body::Operation(operation) if operation.success
        ));
        free_connected_statement(env_id, dbc_id, stmt_id);
    }

    /// A fatal `free_cursor` failure shuts the session down, so a retry can
    /// never release the cursor; the buffered cursor and its page are dropped
    /// instead of surviving until statement free.
    #[test]
    fn a_fatal_release_failure_drops_the_dead_cursor() {
        let (env_id, sidecar, _server) = sidecar_environment(true);
        let env = handles::get_env(env_id).expect("environment");
        let (dbc_id, stmt_id) = statement_with_buffered_page(env_id);
        let dbc = handles::get_dbc(dbc_id).expect("dbc");
        let stmt = handles::get_stmt(stmt_id).expect("stmt");

        assert_eq!(
            release_cursor(&stmt, &dbc, &env, stmt_id),
            SQL_ERROR,
            "a fatal free_cursor failure is SQL_ERROR"
        );
        assert_eq!(first_sql_state(stmt_id), "08S01");
        assert!(
            sidecar.session_is_dead(),
            "the fatal failure shuts the sidecar down"
        );
        assert!(
            !stmt.has_open_cursor(),
            "the dead cursor is dropped instead of waiting for statement free"
        );
        // SAFETY: the statement token is live and connected.
        assert_eq!(
            unsafe { SQLFetch(handles::to_handle(stmt_id.get())) },
            SQL_ERROR,
            "the buffered row is gone"
        );
        assert_eq!(first_sql_state(stmt_id), "HY010");
        // A retry through SQLCloseCursor sees no open cursor instead of sending
        // a release the dead session can never satisfy.
        // SAFETY: the statement token is live and connected.
        assert_eq!(
            unsafe { SQLCloseCursor(handles::to_handle(stmt_id.get())) },
            SQL_ERROR
        );
        assert_eq!(first_sql_state(stmt_id), "24000");
        free_connected_statement(env_id, dbc_id, stmt_id);
    }

    fn teardown_fake_plan() -> GrpcClientPlan {
        GrpcClientPlan {
            uri_host: "127.0.0.1".to_owned(),
            port: 443,
            server_name: "localhost".to_owned(),
            loopback: true,
            cert_pem: None,
            key_pem: None,
            token: None,
            token_property: None,
            idle_timeout: None,
            max_call: crate::config::DEFAULT_TRANSPORT_MAX_CALL,
            pin: None,
            launch: None,
        }
    }

    fn connected_fake_environment() -> (
        Arc<handles::Environment>,
        handles::EnvId,
        Arc<handles::Connection>,
        handles::DbcId,
        Arc<FakeSidecarClient>,
    ) {
        let client = Arc::new(FakeSidecarClient::new());
        client.push_reply(response::Body::Hello(HelloResponse {
            version: PROTOCOL_VERSION,
            ..Default::default()
        }));
        client.push_reply(response::Body::Operation(OperationResponse {
            success: true,
            ..Default::default()
        }));
        let connector: Arc<dyn SidecarConnector> =
            Arc::new(FakeSidecarConnector::new(client.clone()));
        let env_id = handles::alloc_env_with_connector(connector);
        let env = handles::env_object(env_id).expect("env");
        assert_eq!(
            env.establish_with_plan(teardown_fake_plan())
                .expect("establish"),
            handles::EnvReady::Connected
        );
        let dbc_id = handles::alloc_dbc(env_id, handles::WireConnId::new(1)).expect("dbc");
        let dbc = handles::get_dbc(dbc_id).expect("dbc");
        dbc.mark_connected();
        (env, env_id, dbc, dbc_id, client)
    }

    fn prepare_request(
        env: &handles::Environment,
        dbc: &handles::Connection,
        client: &FakeSidecarClient,
        statement_id: u64,
    ) {
        client.push_reply(response::Body::Operation(OperationResponse {
            success: true,
            ..Default::default()
        }));
        let reply = env.request_with_refresh(
            dbc,
            |connection_id| {
                request::Body::Prepare(PrepareRequest {
                    connection_id,
                    statement_id,
                    query: "select 1".to_owned(),
                })
            },
            None,
        );
        assert!(reply.is_ok(), "prepare request: {reply:?}");
    }

    fn request_frames(client: &FakeSidecarClient) -> Vec<&'static str> {
        client
            .requests()
            .into_iter()
            .map(|(_, body)| match body {
                request::Body::Hello(_) => "hello",
                request::Body::AllocEnv(_) => "alloc_env",
                request::Body::FreeStmt(_) => "free_stmt",
                request::Body::Prepare(_) => "prepare",
                _ => "other",
            })
            .collect()
    }

    fn free_stmt_requests(client: &FakeSidecarClient) -> Vec<(u64, u64)> {
        client
            .requests()
            .into_iter()
            .filter_map(|(_, body)| match body {
                request::Body::FreeStmt(free) => Some((free.connection_id, free.statement_id)),
                _ => None,
            })
            .collect()
    }

    fn free_test_handles(
        env_id: handles::EnvId,
        dbc_id: handles::DbcId,
        stmt_ids: &[handles::StmtId],
    ) {
        for stmt_id in stmt_ids {
            handles::free(SQL_HANDLE_STMT, handles::to_handle(stmt_id.get()));
        }
        handles::free(SQL_HANDLE_DBC, handles::to_handle(dbc_id.get()));
        handles::free(SQL_HANDLE_ENV, handles::to_handle(env_id.get()));
    }

    #[test]
    fn failed_free_stmt_send_is_recorded_and_resent_before_the_next_request() {
        let (env, env_id, dbc, dbc_id, client) = connected_fake_environment();
        let stmt_id = handles::alloc_stmt(dbc_id).expect("stmt");
        let stmt = handles::get_stmt(stmt_id).expect("stmt");
        let statement_id = WireStmtId::from(stmt.handle()).get();

        client.push_notify_outcome(NotifyOutcome::Failed(IpcError::Server {
            request_id: 0,
            code: "HY000".to_owned(),
            message: "free_stmt failed".to_owned(),
        }));
        client.push_notify_outcome(NotifyOutcome::Sent);

        notify_free_stmt(&stmt);

        assert_eq!(dbc.pending_statement_frees(), vec![statement_id]);
        assert!(
            env.diags()
                .records()
                .iter()
                .any(|record| record.state_str() == "08S01"),
            "a failed free_stmt posts 08S01 on the environment"
        );

        prepare_request(&env, &dbc, &client, statement_id);
        assert_eq!(
            request_frames(&client),
            vec!["hello", "alloc_env", "free_stmt", "free_stmt", "prepare"],
            "the resend precedes the request frame"
        );
        assert_eq!(
            free_stmt_requests(&client),
            vec![(1, statement_id), (1, statement_id)],
            "the resend reuses the connection and statement ids"
        );
        assert!(
            dbc.pending_statement_frees().is_empty(),
            "a successful resend clears the orphan"
        );

        prepare_request(&env, &dbc, &client, statement_id);
        assert_eq!(
            request_frames(&client),
            vec![
                "hello",
                "alloc_env",
                "free_stmt",
                "free_stmt",
                "prepare",
                "prepare"
            ],
            "a cleared orphan is not resent again"
        );
        free_test_handles(env_id, dbc_id, &[stmt_id]);
    }

    #[test]
    fn failed_free_stmt_resend_keeps_the_orphan_for_the_next_request() {
        let (env, env_id, dbc, dbc_id, client) = connected_fake_environment();
        let stmt_id = handles::alloc_stmt(dbc_id).expect("stmt");
        let stmt = handles::get_stmt(stmt_id).expect("stmt");
        let statement_id = WireStmtId::from(stmt.handle()).get();

        client.push_notify_outcome(NotifyOutcome::Failed(IpcError::Closed));
        client.push_notify_outcome(NotifyOutcome::Failed(IpcError::Closed));
        client.push_notify_outcome(NotifyOutcome::Sent);

        notify_free_stmt(&stmt);
        assert_eq!(dbc.pending_statement_frees(), vec![statement_id]);

        prepare_request(&env, &dbc, &client, statement_id);
        assert_eq!(
            request_frames(&client),
            vec!["hello", "alloc_env", "free_stmt", "free_stmt", "prepare"],
            "a failed resend keeps the orphan"
        );
        assert_eq!(dbc.pending_statement_frees(), vec![statement_id]);
        let records = env.diags().records();
        assert_eq!(
            records.len(),
            1,
            "the failed resend replaces the 08S01 record"
        );
        assert_eq!(
            records[0].state_str(),
            "08S01",
            "the failed resend posts 08S01"
        );
        assert!(
            records[0]
                .message
                .contains("free_stmt teardown notice failed"),
            "the diagnostic names the failed free_stmt notice"
        );

        prepare_request(&env, &dbc, &client, statement_id);
        assert_eq!(
            request_frames(&client),
            vec![
                "hello",
                "alloc_env",
                "free_stmt",
                "free_stmt",
                "prepare",
                "free_stmt",
                "prepare"
            ],
            "the following request retries the resend before its own frame"
        );
        assert!(dbc.pending_statement_frees().is_empty());

        prepare_request(&env, &dbc, &client, statement_id);
        assert_eq!(
            request_frames(&client),
            vec![
                "hello",
                "alloc_env",
                "free_stmt",
                "free_stmt",
                "prepare",
                "free_stmt",
                "prepare",
                "prepare"
            ],
            "a successful resend clears the orphan"
        );
        free_test_handles(env_id, dbc_id, &[stmt_id]);
    }

    #[test]
    fn failed_deferred_free_stmt_write_is_recorded_and_resent() {
        let (env, env_id, dbc, dbc_id, client) = connected_fake_environment();
        let stmt_id = handles::alloc_stmt(dbc_id).expect("stmt");
        let stmt = handles::get_stmt(stmt_id).expect("stmt");
        let statement_id = WireStmtId::from(stmt.handle()).get();

        client.push_notify_outcome(NotifyOutcome::Deferred);
        notify_free_stmt(&stmt);
        assert!(
            dbc.pending_statement_frees().is_empty(),
            "a deferred send records no orphan at call time"
        );
        assert!(
            env.diags()
                .records()
                .iter()
                .all(|record| record.state_str() != "08S01")
        );
        assert!(client.has_deferred_reporter());

        client.fire_deferred_reporter(&IpcError::Closed);
        assert_eq!(dbc.pending_statement_frees(), vec![statement_id]);
        assert!(
            env.diags()
                .records()
                .iter()
                .any(|record| record.state_str() == "08S01"),
            "the failed deferred write posts 08S01"
        );

        client.push_notify_outcome(NotifyOutcome::Sent);
        prepare_request(&env, &dbc, &client, statement_id);
        assert_eq!(
            request_frames(&client),
            vec!["hello", "alloc_env", "free_stmt", "free_stmt", "prepare"],
            "the deferred failure orphan is resent before the next request"
        );
        assert!(dbc.pending_statement_frees().is_empty());

        // A deferred write that does not report a failure records no orphan.
        let second_id = handles::alloc_stmt(dbc_id).expect("stmt");
        let second = handles::get_stmt(second_id).expect("stmt");
        let second_statement_id = WireStmtId::from(second.handle()).get();
        client.push_notify_outcome(NotifyOutcome::Deferred);
        notify_free_stmt(&second);
        assert!(dbc.pending_statement_frees().is_empty());
        assert!(client.has_deferred_reporter());
        prepare_request(&env, &dbc, &client, second_statement_id);
        assert_eq!(
            request_frames(&client),
            vec![
                "hello",
                "alloc_env",
                "free_stmt",
                "free_stmt",
                "prepare",
                "free_stmt",
                "prepare"
            ],
            "a deferred write that does not fail records no orphan"
        );
        assert!(dbc.pending_statement_frees().is_empty());
        free_test_handles(env_id, dbc_id, &[stmt_id, second_id]);
    }

    #[test]
    fn free_stmt_resend_also_drives_the_connection_request_path() {
        let (env, env_id, dbc, dbc_id, client) = connected_fake_environment();
        let stmt_id = handles::alloc_stmt(dbc_id).expect("stmt");
        let stmt = handles::get_stmt(stmt_id).expect("stmt");
        let statement_id = WireStmtId::from(stmt.handle()).get();

        client.push_notify_outcome(NotifyOutcome::Failed(IpcError::Closed));
        notify_free_stmt(&stmt);
        assert_eq!(dbc.pending_statement_frees(), vec![statement_id]);

        client.push_notify_outcome(NotifyOutcome::Sent);
        client.push_reply(response::Body::Operation(OperationResponse {
            success: true,
            ..Default::default()
        }));
        let reply = env.request_with_connection(
            &dbc,
            |connection_id| {
                request::Body::Prepare(PrepareRequest {
                    connection_id,
                    statement_id,
                    query: "select 1".to_owned(),
                })
            },
            None,
        );
        assert!(reply.is_ok());
        assert_eq!(
            request_frames(&client),
            vec!["hello", "alloc_env", "free_stmt", "free_stmt", "prepare"],
            "request_with_connection_then_on also flushes pending statement frees"
        );
        assert!(dbc.pending_statement_frees().is_empty());
        free_test_handles(env_id, dbc_id, &[stmt_id]);
    }

    #[test]
    fn an_open_cursor_stays_open_while_checked_out_during_a_fetch() {
        let (env, dbc, stmt, _server) = detail_environment(|request| match &request.body {
            Some(request::Body::Prepare(_)) | Some(request::Body::Execute(_)) => {
                operation_result(vec![detail_column(None)])
            }
            _ => OperationResponse {
                success: true,
                ..Default::default()
            },
        });
        assert_eq!(prepare_text(stmt, "SELECT 1"), SQL_SUCCESS);
        assert_eq!(
            unsafe { SQLExecute(handles::to_handle(stmt.get())) },
            SQL_SUCCESS
        );
        let statement = handles::get_stmt(stmt).expect("stmt");
        assert!(statement.has_open_cursor());

        // Simulate a fetch holding the cursor outside the statement.
        let (cursor, generation) = statement.take_cursor();
        assert!(cursor.is_some());
        assert!(statement.has_open_cursor());

        assert_eq!(prepare_text(stmt, "SELECT 2"), SQL_ERROR);
        assert_eq!(first_statement_sqlstate(stmt), "24000");
        assert_eq!(
            unsafe { SQLExecute(handles::to_handle(stmt.get())) },
            SQL_ERROR
        );
        assert_eq!(first_statement_sqlstate(stmt), "24000");

        let handle = handles::to_handle(stmt.get()) as usize;
        let cancel = std::thread::spawn(move || unsafe { SQLCancel(handle as SQLHSTMT) });
        assert_eq!(cancel.join().expect("cancel thread"), SQL_SUCCESS);
        assert!(statement.has_open_cursor());

        statement.restore_cursor(cursor, generation);
        assert!(statement.has_open_cursor());
        assert!(statement.cursor_summary().is_some());
        free_connected_statement(env, dbc, stmt);
    }

    #[test]
    fn an_executing_statement_gates_calls_but_allows_cancel() {
        let (env, dbc, stmt, _server) = detail_environment(|request| match &request.body {
            Some(request::Body::Prepare(_)) | Some(request::Body::Execute(_)) => {
                operation_result(vec![detail_column(None)])
            }
            _ => OperationResponse {
                success: true,
                ..Default::default()
            },
        });
        assert_eq!(prepare_text(stmt, "SELECT 1"), SQL_SUCCESS);
        assert_eq!(
            unsafe { SQLExecute(handles::to_handle(stmt.get())) },
            SQL_SUCCESS
        );
        let statement = handles::get_stmt(stmt).expect("stmt");
        assert!(statement.has_open_cursor());
        assert!(statement.begin_executing());
        // The cursor that was open before the execute stays open while the
        // request is in flight.
        assert!(statement.has_open_cursor());

        assert_eq!(prepare_text(stmt, "SELECT 2"), SQL_ERROR);
        assert_eq!(first_statement_sqlstate(stmt), "HY010");
        assert_eq!(
            unsafe { SQLExecute(handles::to_handle(stmt.get())) },
            SQL_ERROR
        );
        assert_eq!(first_statement_sqlstate(stmt), "HY010");
        assert_eq!(
            unsafe { SQLFetch(handles::to_handle(stmt.get())) },
            SQL_ERROR
        );
        assert_eq!(first_statement_sqlstate(stmt), "HY010");
        assert_eq!(
            unsafe { SQLCloseCursor(handles::to_handle(stmt.get())) },
            SQL_ERROR
        );
        assert_eq!(first_statement_sqlstate(stmt), "HY010");
        assert_eq!(
            unsafe { SQLFreeStmt(handles::to_handle(stmt.get()), SQL_CLOSE) },
            SQL_ERROR
        );
        assert_eq!(first_statement_sqlstate(stmt), "HY010");
        assert_eq!(
            unsafe { SQLMoreResults(handles::to_handle(stmt.get())) },
            SQL_ERROR
        );
        assert_eq!(first_statement_sqlstate(stmt), "HY010");
        let (row_number, _) = statement_row_number(stmt);
        assert_eq!(row_number, SQL_ERROR);
        assert_eq!(first_statement_sqlstate(stmt), "HY010");
        statement.diags().clear();
        assert_eq!(
            unsafe { SQLFreeHandle(SQL_HANDLE_STMT, handles::to_handle(stmt.get())) },
            SQL_ERROR
        );
        assert_eq!(first_statement_sqlstate(stmt), "HY010");
        assert!(handles::get_stmt(stmt).is_some());

        // Cancellation stays available while a query is executing.
        assert_eq!(
            unsafe { SQLCancel(handles::to_handle(stmt.get())) },
            SQL_SUCCESS
        );

        assert!(statement.finish_executing());
        assert!(statement.has_open_cursor());
        free_connected_statement(env, dbc, stmt);
    }

    #[test]
    fn a_preparing_statement_gates_calls_but_allows_cancel() {
        let (env, dbc, stmt, _server) = detail_environment(|request| match &request.body {
            Some(request::Body::Prepare(_)) | Some(request::Body::Execute(_)) => {
                operation_result(vec![detail_column(None)])
            }
            _ => OperationResponse {
                success: true,
                ..Default::default()
            },
        });
        assert_eq!(prepare_text(stmt, "SELECT 1"), SQL_SUCCESS);
        assert_eq!(
            unsafe { SQLExecute(handles::to_handle(stmt.get())) },
            SQL_SUCCESS
        );
        let statement = handles::get_stmt(stmt).expect("stmt");
        assert!(statement.has_open_cursor());
        assert!(statement.begin_preparing());
        // The executed cursor stays open while the prepare is in flight.
        assert!(statement.has_open_cursor());

        assert_eq!(prepare_text(stmt, "SELECT 2"), SQL_ERROR);
        assert_eq!(first_statement_sqlstate(stmt), "HY010");
        assert_eq!(
            unsafe { SQLExecute(handles::to_handle(stmt.get())) },
            SQL_ERROR
        );
        assert_eq!(first_statement_sqlstate(stmt), "HY010");
        assert_eq!(
            unsafe { SQLFetch(handles::to_handle(stmt.get())) },
            SQL_ERROR
        );
        assert_eq!(first_statement_sqlstate(stmt), "HY010");
        assert_eq!(
            unsafe { SQLCloseCursor(handles::to_handle(stmt.get())) },
            SQL_ERROR
        );
        assert_eq!(first_statement_sqlstate(stmt), "HY010");
        assert_eq!(
            unsafe { SQLFreeStmt(handles::to_handle(stmt.get()), SQL_CLOSE) },
            SQL_ERROR
        );
        assert_eq!(first_statement_sqlstate(stmt), "HY010");
        assert_eq!(
            unsafe { SQLMoreResults(handles::to_handle(stmt.get())) },
            SQL_ERROR
        );
        assert_eq!(first_statement_sqlstate(stmt), "HY010");
        let (row_number, _) = statement_row_number(stmt);
        assert_eq!(row_number, SQL_ERROR);
        assert_eq!(first_statement_sqlstate(stmt), "HY010");
        statement.diags().clear();
        assert_eq!(
            unsafe { SQLFreeHandle(SQL_HANDLE_STMT, handles::to_handle(stmt.get())) },
            SQL_ERROR
        );
        assert_eq!(first_statement_sqlstate(stmt), "HY010");
        assert!(handles::get_stmt(stmt).is_some());

        // Cancellation stays available while a prepare is in flight.
        assert_eq!(
            unsafe { SQLCancel(handles::to_handle(stmt.get())) },
            SQL_SUCCESS
        );

        assert!(statement.finish_preparing());
        assert!(statement.has_open_cursor());
        assert!(statement.cursor_summary().is_some());
        free_connected_statement(env, dbc, stmt);
    }

    #[test]
    fn close_cursor_of_a_checked_out_cursor_drops_it() {
        let (env, dbc, stmt, _server) = detail_environment(|request| match &request.body {
            Some(request::Body::Prepare(_)) | Some(request::Body::Execute(_)) => {
                operation_result(vec![detail_column(None)])
            }
            _ => OperationResponse {
                success: true,
                ..Default::default()
            },
        });
        assert_eq!(prepare_text(stmt, "SELECT 1"), SQL_SUCCESS);
        assert_eq!(
            unsafe { SQLExecute(handles::to_handle(stmt.get())) },
            SQL_SUCCESS
        );
        let statement = handles::get_stmt(stmt).expect("stmt");
        let (cursor, generation) = statement.take_cursor();
        assert!(cursor.is_some());
        assert!(statement.has_open_cursor());

        assert_eq!(
            unsafe { SQLCloseCursor(handles::to_handle(stmt.get())) },
            SQL_SUCCESS
        );
        assert!(!statement.has_open_cursor());
        // The generation moved, so restoring the checked-out cursor drops it.
        statement.restore_cursor(cursor, generation);
        assert!(!statement.has_open_cursor());
        assert!(statement.cursor_summary().is_none());
        free_connected_statement(env, dbc, stmt);
    }

    #[test]
    fn free_stmt_close_of_a_checked_out_cursor_drops_it() {
        let (env, dbc, stmt, _server) = detail_environment(|request| match &request.body {
            Some(request::Body::Prepare(_)) | Some(request::Body::Execute(_)) => {
                operation_result(vec![detail_column(None)])
            }
            _ => OperationResponse {
                success: true,
                ..Default::default()
            },
        });
        assert_eq!(prepare_text(stmt, "SELECT 1"), SQL_SUCCESS);
        assert_eq!(
            unsafe { SQLExecute(handles::to_handle(stmt.get())) },
            SQL_SUCCESS
        );
        let statement = handles::get_stmt(stmt).expect("stmt");
        let (cursor, generation) = statement.take_cursor();
        assert!(cursor.is_some());
        assert!(statement.has_open_cursor());

        assert_eq!(
            unsafe { SQLFreeStmt(handles::to_handle(stmt.get()), SQL_CLOSE) },
            SQL_SUCCESS
        );
        assert!(!statement.has_open_cursor());
        // The generation moved, so restoring the checked-out cursor drops it.
        statement.restore_cursor(cursor, generation);
        assert!(!statement.has_open_cursor());
        assert!(statement.cursor_summary().is_none());
        free_connected_statement(env, dbc, stmt);
    }
}
