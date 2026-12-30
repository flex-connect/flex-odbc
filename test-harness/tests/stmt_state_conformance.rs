//! SDK conformance: statement state-machine divergences (Phase 11,
//! `11-stmt-state-conformance`).
//!
//! Host-only fixture: the ODBC reference decides behavior and SQLSTATEs; the
//! mock sidecar is the oracle only where the reference is silent or explicitly
//! driver-defined. The reference digest is in
//! `docs/test-specs/phase-11/stmt-state-conformance.md`.

// Integration-test helpers run only under `cargo test`; clippy's test
// allowances do not cover helper functions outside `#[test]`.
#![allow(clippy::panic)]
#![allow(clippy::too_many_lines)]
#![allow(clippy::undocumented_unsafe_blocks)]

use std::path::Path;

use flex_odbc::odbc::convert::types::{SQL_C_CHAR, SQL_C_SLONG};
use flex_odbc_test_harness::*;

const NTS: SQLINTEGER = SQL_NTS as SQLINTEGER;
const SQL_INTEGER: SQLSMALLINT = 4;
const SQL_ALL_TYPES: SQLSMALLINT = 0;
const SQL_DIAG_RETURNCODE: SQLSMALLINT = 1;
const SQL_DIAG_ROW_COUNT: SQLSMALLINT = 3;
const SQL_INDEX_ALL: SQLUSMALLINT = 1;
const SQL_QUICK: SQLUSMALLINT = 0;
const SQL_SCOPE_SESSION: SQLSMALLINT = 2;
const SENTINEL: SQLLEN = -424242;

const NULLABLE: &[u8] = b"select cast(null as int) as nullable_value where 1 = ?\0";
const SELECT: &[u8] = b"select customer_id from customers order by customer_id\0";
const CREDIT_LIMIT: &[u8] = b"select credit_limit from customers order by customer_id\0";
const NULL_QUERY: &[u8] =
    b"select cast(null as int) as nullable_value from customers order by customer_id\0";
const BATCH_QUERY: &[u8] = b"select customer_id from customers where customer_id <= 2 order by customer_id; select customer_id, name from customers where customer_id <= 2 order by customer_id\0";
const UPDATE_TWO: &[u8] = b"update customers set name = name where customer_id <= 2\0";

fn mock() -> &'static Path {
    Path::new(env!("CARGO_BIN_EXE_flex-odbc-mock-sidecar"))
}

fn connect(dbc: SQLHDBC) {
    let mut input = b"DSN=mock;\0".to_vec();
    let mut out = [0u8; 128];
    let (connected, _) = driver_connect(dbc, &mut input, &mut out);
    assert_eq!(
        connected,
        SQL_SUCCESS,
        "connect: {}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
}

fn statement(dbc: SQLHDBC) -> SQLHSTMT {
    let (return_code, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(return_code, SQL_SUCCESS, "alloc STMT");
    stmt
}

/// Wait for a mock sidecar that exits on `free_env` to be reaped, so the next
/// environment spawns a fresh process with the current mode.
fn wait_for_exit(pid: u32) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while std::time::Instant::now() < deadline {
        if process_exited(pid) {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    panic!("the mock sidecar {pid} did not exit after free_env");
}

fn set_attribute(stmt: SQLHSTMT, attribute: SQLINTEGER, value: isize) -> SQLRETURN {
    // SAFETY: the statement handle is live and integer attributes are passed by
    // value in ValuePtr.
    unsafe { SQLSetStmtAttr(stmt, attribute, value as SQLPOINTER, 0) }
}

fn get_ulen(stmt: SQLHSTMT, attribute: SQLINTEGER) -> (SQLRETURN, SQLULEN) {
    let mut value: SQLULEN = 0;
    let mut length: SQLINTEGER = 0;
    // SAFETY: the statement handle is live and the output buffer is a SQLULEN.
    let return_code = unsafe {
        SQLGetStmtAttr(
            stmt,
            attribute,
            std::ptr::addr_of_mut!(value).cast(),
            std::mem::size_of::<SQLULEN>() as SQLINTEGER,
            &mut length,
        )
    };
    (return_code, value)
}

fn set_pos(
    stmt: SQLHSTMT,
    row_number: SQLSETPOSIROW,
    operation: SQLUSMALLINT,
    lock_type: SQLUSMALLINT,
) -> SQLRETURN {
    // SAFETY: the statement handle is live; the call has no out pointers.
    unsafe { SQLSetPos(stmt, row_number, operation, lock_type) }
}

fn bind_slong(stmt: SQLHSTMT, target: *mut i32, indicator: *mut SQLLEN) -> SQLRETURN {
    // SAFETY: the caller keeps the target and indicator valid while the binding
    // is in effect; a fixed C target ignores BufferLength.
    unsafe { SQLBindCol(stmt, 1, SQL_C_SLONG, target.cast(), 0, indicator) }
}

fn exec_query(stmt: SQLHSTMT, query: &[u8]) -> SQLRETURN {
    let mut text = query.to_vec();
    exec_direct(stmt, Some(text.as_mut_slice()), NTS)
}

fn expect_gate(stmt: SQLHSTMT, what: &str, return_code: SQLRETURN) {
    assert_eq!(
        return_code, SQL_ERROR,
        "{what} must fail while the statement is in SQL_NEED_DATA"
    );
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY010", what);
}

fn report_count(config: &SidecarConfig, needle: &str) -> usize {
    config
        .reported()
        .lines()
        .filter(|line| line.contains(needle))
        .count()
}

/// Wait until the mock has reported `line` exactly `count` times.
fn wait_for_report_count(config: &SidecarConfig, line: &str, count: usize) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    loop {
        let seen = config
            .reported()
            .lines()
            .filter(|entry| *entry == line)
            .count();
        if seen >= count {
            return;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "timed out waiting for {count} report lines {line:?}: {}",
            config.reported()
        );
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}

fn enter_need_data(stmt: SQLHSTMT, indicator: &mut SQLLEN) {
    let mut query = NULLABLE.to_vec();
    assert_eq!(
        prepare(stmt, Some(query.as_mut_slice()), NTS),
        SQL_SUCCESS,
        "prepare: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    *indicator = SQL_DATA_AT_EXEC;
    assert_eq!(
        bind_parameter(
            stmt,
            1,
            SQL_PARAM_INPUT,
            SQL_C_CHAR,
            SQL_INTEGER,
            0,
            0,
            std::ptr::null_mut(),
            0,
            indicator,
        ),
        SQL_SUCCESS,
        "bind data-at-execution parameter: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(
        execute(stmt),
        SQL_NEED_DATA,
        "the data-at-execution execute enters SQL_NEED_DATA: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
}

fn complete_need_data(stmt: SQLHSTMT) {
    let (return_code, _token) = param_data(stmt);
    assert_eq!(
        return_code,
        SQL_NEED_DATA,
        "SQLParamData reports the token: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(
        put_data(stmt, Some(b"1"), 1),
        SQL_SUCCESS,
        "SQLPutData: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    let (return_code, _token) = param_data(stmt);
    assert_eq!(
        return_code,
        SQL_SUCCESS,
        "the final SQLParamData executes: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
}

fn with_need_data(dbc: SQLHDBC, body: impl FnOnce(SQLHSTMT)) {
    let stmt = statement(dbc);
    let mut indicator: SQLLEN = SQL_DATA_AT_EXEC;
    enter_need_data(stmt, &mut indicator);
    body(stmt);
    let _ = cancel(stmt);
    let _ = free_handle(SQL_HANDLE_STMT, stmt);
}

fn describe_col_w(stmt: SQLHSTMT) -> SQLRETURN {
    let mut name = [0u16; 128];
    let mut name_length: SQLSMALLINT = 0;
    let mut data_type: SQLSMALLINT = 0;
    let mut column_size: SQLULEN = 0;
    let mut decimal_digits: SQLSMALLINT = 0;
    let mut nullable: SQLSMALLINT = 0;
    // SAFETY: the statement handle is live and every output buffer is valid.
    unsafe {
        SQLDescribeColW(
            stmt,
            1,
            name.as_mut_ptr(),
            128,
            &mut name_length,
            &mut data_type,
            &mut column_size,
            &mut decimal_digits,
            &mut nullable,
        )
    }
}

fn col_attribute_w(stmt: SQLHSTMT) -> SQLRETURN {
    let mut value: SQLLEN = 0;
    // SAFETY: the statement handle is live and the numeric output is valid.
    unsafe {
        SQLColAttributeW(
            stmt,
            1,
            SQL_DESC_COUNT,
            std::ptr::null_mut(),
            0,
            std::ptr::null_mut(),
            &mut value,
        )
    }
}

fn get_stmt_attr_w(stmt: SQLHSTMT) -> SQLRETURN {
    let mut value: SQLULEN = 0;
    let mut length: SQLINTEGER = 0;
    // SAFETY: the statement handle is live and the output buffer is a SQLULEN.
    unsafe {
        SQLGetStmtAttrW(
            stmt,
            SQL_ATTR_ROW_ARRAY_SIZE,
            std::ptr::addr_of_mut!(value).cast(),
            std::mem::size_of::<SQLULEN>() as SQLINTEGER,
            &mut length,
        )
    }
}

fn diag_row_count(
    handle_type: SQLSMALLINT,
    handle: SQLHANDLE,
    rec_number: SQLSMALLINT,
    buffer_length: SQLSMALLINT,
) -> (SQLRETURN, SQLLEN) {
    let mut value: SQLLEN = SENTINEL;
    let mut length: SQLSMALLINT = -7;
    // SAFETY: the buffer is sized for the SQLLEN field and the length pointer
    // is valid.
    let return_code = unsafe {
        SQLGetDiagField(
            handle_type,
            handle,
            rec_number,
            SQL_DIAG_ROW_COUNT,
            std::ptr::addr_of_mut!(value).cast(),
            buffer_length,
            &mut length,
        )
    };
    (return_code, value)
}

fn diag_row_count_w(
    handle_type: SQLSMALLINT,
    handle: SQLHANDLE,
    rec_number: SQLSMALLINT,
    buffer_length: SQLSMALLINT,
) -> (SQLRETURN, SQLLEN) {
    let mut value: SQLLEN = SENTINEL;
    let mut length: SQLSMALLINT = -7;
    // SAFETY: the buffer is sized for the SQLLEN field and the length pointer
    // is valid.
    let return_code = unsafe {
        SQLGetDiagFieldW(
            handle_type,
            handle,
            rec_number,
            SQL_DIAG_ROW_COUNT,
            std::ptr::addr_of_mut!(value).cast(),
            buffer_length,
            &mut length,
        )
    };
    (return_code, value)
}

fn diag_number(
    handle_type: SQLSMALLINT,
    handle: SQLHANDLE,
    rec_number: SQLSMALLINT,
) -> (SQLRETURN, SQLINTEGER) {
    let mut value: SQLINTEGER = -7;
    let mut length: SQLSMALLINT = -7;
    // SAFETY: the buffer is sized for SQLINTEGER and the length pointer is
    // valid.
    let return_code = unsafe {
        SQLGetDiagField(
            handle_type,
            handle,
            rec_number,
            SQL_DIAG_NUMBER,
            std::ptr::addr_of_mut!(value).cast(),
            std::mem::size_of::<SQLINTEGER>() as SQLSMALLINT,
            &mut length,
        )
    };
    (return_code, value)
}

fn diag_returncode(
    handle_type: SQLSMALLINT,
    handle: SQLHANDLE,
    rec_number: SQLSMALLINT,
) -> (SQLRETURN, SQLRETURN) {
    let mut value: SQLRETURN = -7;
    let mut length: SQLSMALLINT = -7;
    // SAFETY: the buffer is sized for SQLRETURN and the length pointer is
    // valid.
    let return_code = unsafe {
        SQLGetDiagField(
            handle_type,
            handle,
            rec_number,
            SQL_DIAG_RETURNCODE,
            std::ptr::addr_of_mut!(value).cast(),
            std::mem::size_of::<SQLRETURN>() as SQLSMALLINT,
            &mut length,
        )
    };
    (return_code, value)
}

fn diag_cursor_row_count(
    handle_type: SQLSMALLINT,
    handle: SQLHANDLE,
    rec_number: SQLSMALLINT,
) -> (SQLRETURN, SQLLEN) {
    let mut value: SQLLEN = SENTINEL;
    let mut length: SQLSMALLINT = -7;
    // SAFETY: the buffer is sized for SQLLEN and the length pointer is valid.
    let return_code = unsafe {
        SQLGetDiagField(
            handle_type,
            handle,
            rec_number,
            SQL_DIAG_CURSOR_ROW_COUNT,
            std::ptr::addr_of_mut!(value).cast(),
            std::mem::size_of::<SQLLEN>() as SQLSMALLINT,
            &mut length,
        )
    };
    (return_code, value)
}

// -------------------------------------------------------------------------
// 1. Need-data gate coverage
// -------------------------------------------------------------------------

#[test]
fn need_data_gates_every_statement_entrypoint() {
    let config = SidecarConfig::new(mock());
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let stmt = statement(dbc);

    // Bind column 1 so the ARD has a record for the descriptor calls, and
    // capture the implicit descriptor handles before the statement enters
    // need-data (SQLGetStmtAttr is itself gated there).
    let mut bound_data: i32 = 0;
    let mut bound_indicator: SQLLEN = 0;
    assert_eq!(
        bind_slong(stmt, &mut bound_data, &mut bound_indicator),
        SQL_SUCCESS
    );
    let (ard_return, ard) = get_stmt_attr_handle(stmt, SQL_ATTR_APP_ROW_DESC);
    assert_eq!(ard_return, SQL_SUCCESS, "ARD handle");
    let (apd_return, apd) = get_stmt_attr_handle(stmt, SQL_ATTR_APP_PARAM_DESC);
    assert_eq!(apd_return, SQL_SUCCESS, "APD handle");
    let (ird_return, ird) = get_stmt_attr_handle(stmt, SQL_ATTR_IMP_ROW_DESC);
    assert_eq!(ird_return, SQL_SUCCESS, "IRD handle");
    let (ipd_return, ipd) = get_stmt_attr_handle(stmt, SQL_ATTR_IMP_PARAM_DESC);
    assert_eq!(ipd_return, SQL_SUCCESS, "IPD handle");
    let (desc_return, explicit_desc) = alloc_handle(SQL_HANDLE_DESC, dbc);
    assert_eq!(desc_return, SQL_SUCCESS, "explicit descriptor");
    // Associate the explicit descriptor as the statement's ARD so the
    // need-data gate reaches its explicit-descriptor branch; SQLCopyDesc from
    // the implicit ARD would otherwise return on the implicit source gate.
    assert_eq!(
        set_stmt_attr_handle(stmt, SQL_ATTR_APP_ROW_DESC, Some(explicit_desc)),
        SQL_SUCCESS,
        "associate the explicit descriptor as the ARD: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );

    let mut indicator: SQLLEN = SQL_DATA_AT_EXEC;
    enter_need_data(stmt, &mut indicator);

    let requests_before = report_count(&config, "request ");

    // Non-destructive entrypoints on the one need-data statement.
    expect_gate(
        stmt,
        "SQLSetPos",
        set_pos(stmt, 1, SQL_POSITION, SQL_LOCK_NO_CHANGE),
    );
    expect_gate(stmt, "SQLMoreResults", more_results(stmt));
    expect_gate(stmt, "SQLNumResultCols", num_result_cols(stmt).0);
    expect_gate(stmt, "SQLDescribeCol", describe_col(stmt, 1, 128, false).0);
    expect_gate(stmt, "SQLDescribeColW", describe_col_w(stmt));
    expect_gate(
        stmt,
        "SQLColAttribute",
        col_attribute_numeric(stmt, 1, SQL_DESC_COUNT).0,
    );
    expect_gate(stmt, "SQLColAttributeW", col_attribute_w(stmt));
    expect_gate(stmt, "SQLRowCount", row_count(stmt).0);
    expect_gate(stmt, "SQLNumParams", num_params(stmt).0);
    expect_gate(stmt, "SQLDescribeParam", describe_param(stmt, 1).0);

    let mut bind_data: i32 = 0;
    let mut bind_indicator: SQLLEN = 0;
    expect_gate(
        stmt,
        "SQLBindCol",
        bind_slong(stmt, &mut bind_data, &mut bind_indicator),
    );

    expect_gate(
        stmt,
        "SQLGetCursorName",
        get_cursor_name(stmt, 128, false).0,
    );
    expect_gate(
        stmt,
        "SQLGetCursorNameW",
        get_cursor_name_w(stmt, 128, false).0,
    );
    let mut cursor_name = *b"cursor_name\0";
    expect_gate(
        stmt,
        "SQLSetCursorName",
        set_cursor_name(stmt, Some(&mut cursor_name), NTS as SQLSMALLINT),
    );
    let mut cursor_name_w: Vec<u16> = "cursor_name\0".encode_utf16().collect();
    expect_gate(
        stmt,
        "SQLSetCursorNameW",
        set_cursor_name_w(stmt, Some(&mut cursor_name_w), NTS as SQLSMALLINT),
    );

    expect_gate(
        stmt,
        "SQLGetStmtAttr",
        get_ulen(stmt, SQL_ATTR_ROW_ARRAY_SIZE).0,
    );
    expect_gate(stmt, "SQLGetStmtAttrW", get_stmt_attr_w(stmt));

    expect_gate(
        stmt,
        "SQLGetDescField",
        get_desc_field_numeric(ard, 1, SQL_DESC_TYPE as SQLSMALLINT).0,
    );
    expect_gate(
        stmt,
        "SQLGetDescFieldW",
        get_desc_field_numeric_w(ard, 1, SQL_DESC_TYPE as SQLSMALLINT).0,
    );
    expect_gate(
        stmt,
        "SQLGetDescRec",
        get_desc_rec(ard, 1, None, 0, None, None, None, None, None, None, None),
    );
    expect_gate(
        stmt,
        "SQLGetDescRecW",
        get_desc_rec_w(ard, 1, None, 0, None, None, None, None, None, None, None),
    );
    expect_gate(
        stmt,
        "SQLSetDescField",
        set_desc_field_numeric(
            ard,
            1,
            SQL_DESC_TYPE as SQLSMALLINT,
            SQL_INTEGER as SQLLEN,
            0,
        ),
    );
    expect_gate(
        stmt,
        "SQLSetDescFieldW",
        set_desc_field_numeric_w(
            ard,
            1,
            SQL_DESC_TYPE as SQLSMALLINT,
            SQL_INTEGER as SQLLEN,
            0,
        ),
    );
    expect_gate(
        stmt,
        "SQLSetDescRec",
        set_desc_rec(ard, 1, SQL_INTEGER, 0, 4, 0, 0, None, None, None),
    );
    expect_gate(stmt, "SQLCopyDesc", copy_desc(ard, explicit_desc));

    // The explicit descriptor is associated with the need-data statement, so
    // its own gate posts HY010 on the descriptor handle.
    let explicit_gate = get_desc_field_numeric(explicit_desc, 1, SQL_DESC_TYPE as SQLSMALLINT).0;
    assert_eq!(
        explicit_gate, SQL_ERROR,
        "SQLGetDescField on the associated explicit descriptor must fail in need-data"
    );
    expect_sqlstate(
        SQL_HANDLE_DESC,
        explicit_desc,
        "HY010",
        "SQLGetDescField on the associated explicit descriptor",
    );

    // The implicit descriptors are all live; the APD/IPD/IRD are not used by
    // the calls above but are pinned as valid handles.
    assert!(!apd.is_null() && !ird.is_null() && !ipd.is_null());

    assert_eq!(
        report_count(&config, "request "),
        requests_before,
        "a gated call must not send a request: {}",
        config.reported()
    );

    // The sequence still completes after the gated calls.
    complete_need_data(stmt);
    expect_success(free_handle(SQL_HANDLE_DESC, explicit_desc), "free DESC");
    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free STMT");

    // Destructive entrypoints: each gets a fresh need-data statement.
    with_need_data(dbc, |stmt| {
        expect_gate(stmt, "SQLFreeStmt(SQL_CLOSE)", free_stmt(stmt, SQL_CLOSE));
    });
    with_need_data(dbc, |stmt| {
        expect_gate(stmt, "SQLFreeStmt(SQL_UNBIND)", free_stmt(stmt, SQL_UNBIND));
    });
    with_need_data(dbc, |stmt| {
        expect_gate(
            stmt,
            "SQLFreeStmt(SQL_RESET_PARAMS)",
            free_stmt(stmt, SQL_RESET_PARAMS),
        );
    });
    with_need_data(dbc, |stmt| {
        expect_gate(stmt, "SQLGetTypeInfo", get_type_info(stmt, SQL_ALL_TYPES));
    });
    with_need_data(dbc, |stmt| {
        expect_gate(
            stmt,
            "SQLGetTypeInfoW",
            // SAFETY: the statement handle is live.
            unsafe { SQLGetTypeInfoW(stmt, SQL_ALL_TYPES) },
        );
    });
    with_need_data(dbc, |stmt| {
        expect_gate(
            stmt,
            "SQLTables",
            tables(
                stmt,
                FilterArg::null(),
                FilterArg::null(),
                FilterArg::null(),
                FilterArg::null(),
            ),
        );
    });
    with_need_data(dbc, |stmt| {
        expect_gate(
            stmt,
            "SQLTablesW",
            // SAFETY: all four filters are null.
            unsafe {
                SQLTablesW(
                    stmt,
                    std::ptr::null_mut(),
                    0,
                    std::ptr::null_mut(),
                    0,
                    std::ptr::null_mut(),
                    0,
                    std::ptr::null_mut(),
                    0,
                )
            },
        );
    });
    with_need_data(dbc, |stmt| {
        expect_gate(
            stmt,
            "SQLColumns",
            columns(
                stmt,
                FilterArg::null(),
                FilterArg::null(),
                FilterArg::null(),
                FilterArg::null(),
            ),
        );
    });
    with_need_data(dbc, |stmt| {
        expect_gate(
            stmt,
            "SQLColumnsW",
            // SAFETY: all four filters are null.
            unsafe {
                SQLColumnsW(
                    stmt,
                    std::ptr::null_mut(),
                    0,
                    std::ptr::null_mut(),
                    0,
                    std::ptr::null_mut(),
                    0,
                    std::ptr::null_mut(),
                    0,
                )
            },
        );
    });
    with_need_data(dbc, |stmt| {
        expect_gate(
            stmt,
            "SQLPrimaryKeys",
            primary_keys(
                stmt,
                FilterArg::null(),
                FilterArg::null(),
                FilterArg::nts(b"customers"),
            ),
        );
    });
    with_need_data(dbc, |stmt| {
        expect_gate(
            stmt,
            "SQLStatistics",
            statistics(
                stmt,
                FilterArg::null(),
                FilterArg::null(),
                FilterArg::nts(b"customers"),
                SQL_INDEX_ALL,
                SQL_QUICK,
            ),
        );
    });
    with_need_data(dbc, |stmt| {
        expect_gate(
            stmt,
            "SQLSpecialColumns",
            special_columns(
                stmt,
                SQL_BEST_ROWID,
                FilterArg::null(),
                FilterArg::null(),
                FilterArg::nts(b"customers"),
                SQL_SCOPE_SESSION,
                SQL_NULLABLE,
            ),
        );
    });
    with_need_data(dbc, |stmt| {
        expect_gate(
            stmt,
            "SQLProcedures",
            procedures(
                stmt,
                FilterArg::null(),
                FilterArg::null(),
                FilterArg::null(),
            ),
        );
    });
    with_need_data(dbc, |stmt| {
        expect_gate(
            stmt,
            "SQLProcedureColumns",
            procedure_columns(
                stmt,
                FilterArg::null(),
                FilterArg::null(),
                FilterArg::null(),
                FilterArg::null(),
            ),
        );
    });
    with_need_data(dbc, |stmt| {
        expect_gate(
            stmt,
            "SQLTablePrivileges",
            table_privileges(
                stmt,
                FilterArg::null(),
                FilterArg::null(),
                FilterArg::null(),
            ),
        );
    });
    with_need_data(dbc, |stmt| {
        expect_gate(
            stmt,
            "SQLColumnPrivileges",
            column_privileges(
                stmt,
                FilterArg::null(),
                FilterArg::null(),
                FilterArg::null(),
                FilterArg::null(),
            ),
        );
    });
    with_need_data(dbc, |stmt| {
        expect_gate(
            stmt,
            "SQLForeignKeys",
            foreign_keys(
                stmt,
                FilterArg::null(),
                FilterArg::null(),
                FilterArg::null(),
                FilterArg::null(),
                FilterArg::null(),
                FilterArg::null(),
            ),
        );
    });

    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}

// -------------------------------------------------------------------------
// 2. SQLFreeStmt(SQL_DROP) and SQLDisconnect in need-data
// -------------------------------------------------------------------------

#[test]
fn free_stmt_drop_and_disconnect_are_gated_in_need_data() {
    let config = SidecarConfig::new(mock());
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);

    // SQLFreeStmt(SQL_DROP) is HY010 and the handle stays valid.
    let stmt = statement(dbc);
    let mut indicator: SQLLEN = SQL_DATA_AT_EXEC;
    enter_need_data(stmt, &mut indicator);
    let free_stmt_before = report_count(&config, "free_stmt ");
    expect_gate(stmt, "SQLFreeStmt(SQL_DROP)", free_stmt(stmt, SQL_DROP));
    assert_eq!(
        report_count(&config, "free_stmt "),
        free_stmt_before,
        "a gated SQL_DROP must not notify the sidecar"
    );
    complete_need_data(stmt);
    expect_success(
        free_handle(SQL_HANDLE_STMT, stmt),
        "free STMT after gated SQL_DROP",
    );

    // SQLDisconnect is HY010 and the connection stays usable.
    let stmt = statement(dbc);
    let mut indicator: SQLLEN = SQL_DATA_AT_EXEC;
    enter_need_data(stmt, &mut indicator);
    let disconnect_before = report_count(&config, "request disconnect");
    assert_eq!(
        disconnect(dbc),
        SQL_ERROR,
        "SQLDisconnect must fail while a statement is in SQL_NEED_DATA"
    );
    expect_sqlstate(SQL_HANDLE_DBC, dbc, "HY010", "SQLDisconnect");
    assert_eq!(
        report_count(&config, "request disconnect"),
        disconnect_before,
        "a gated SQLDisconnect must not send a disconnect request"
    );
    complete_need_data(stmt);
    expect_success(
        free_handle(SQL_HANDLE_STMT, stmt),
        "free STMT after gated disconnect",
    );
    expect_success(
        disconnect(dbc),
        "SQLDisconnect after the sequence completes",
    );
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}

// -------------------------------------------------------------------------
// 3. SQLParamData twice in a row (S9)
// -------------------------------------------------------------------------

#[test]
fn param_data_twice_in_a_row_is_hy010() {
    let _config = SidecarConfig::new(mock());
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let stmt = statement(dbc);
    let mut indicator: SQLLEN = SQL_DATA_AT_EXEC;
    enter_need_data(stmt, &mut indicator);

    let (return_code, _token) = param_data(stmt);
    assert_eq!(
        return_code,
        SQL_NEED_DATA,
        "the first SQLParamData reports the token: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    let (return_code, _token) = param_data(stmt);
    assert_eq!(
        return_code, SQL_ERROR,
        "a second SQLParamData in S9 must fail"
    );
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY010", "SQLParamData twice");

    // The sequence is still waiting for the value and completes normally.
    assert_eq!(
        put_data(stmt, Some(b"1"), 1),
        SQL_SUCCESS,
        "SQLPutData after the rejected call: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    let (return_code, _token) = param_data(stmt);
    assert_eq!(
        return_code,
        SQL_SUCCESS,
        "the final SQLParamData executes: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );

    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free STMT");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}

// -------------------------------------------------------------------------
// 4. SQLCancel in need-data after SQLExecDirect restores S1
// -------------------------------------------------------------------------

#[test]
fn cancel_in_need_data_after_exec_direct_restores_allocated() {
    let _config = SidecarConfig::new(mock());
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let stmt = statement(dbc);

    // Prepare first so a prior prepared state exists; SQLExecDirect with a
    // data-at-execution parameter must still cancel back to S1 (Allocated).
    let mut prepared = SELECT.to_vec();
    assert_eq!(
        prepare(stmt, Some(prepared.as_mut_slice()), NTS),
        SQL_SUCCESS,
        "prepare: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    let mut indicator: SQLLEN = SQL_DATA_AT_EXEC;
    assert_eq!(
        bind_parameter(
            stmt,
            1,
            SQL_PARAM_INPUT,
            SQL_C_CHAR,
            SQL_INTEGER,
            0,
            0,
            std::ptr::null_mut(),
            0,
            &mut indicator,
        ),
        SQL_SUCCESS,
        "bind data-at-execution parameter: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    let mut direct = NULLABLE.to_vec();
    assert_eq!(
        exec_direct(stmt, Some(direct.as_mut_slice()), NTS),
        SQL_NEED_DATA,
        "SQLExecDirect enters need-data: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(cancel(stmt), SQL_SUCCESS, "SQLCancel in need-data");

    // S1: the prepared query is gone.
    assert_eq!(
        execute(stmt),
        SQL_ERROR,
        "SQLExecute after cancelling SQLExecDirect need-data must be HY010"
    );
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY010", "SQLExecute after cancel");
    assert_eq!(
        num_params(stmt).0,
        SQL_ERROR,
        "SQLNumParams after cancelling SQLExecDirect need-data must be HY010"
    );
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY010", "SQLNumParams after cancel");
    assert_eq!(
        num_result_cols(stmt).0,
        SQL_ERROR,
        "SQLNumResultCols after cancelling SQLExecDirect need-data must be HY010"
    );
    expect_sqlstate(
        SQL_HANDLE_STMT,
        stmt,
        "HY010",
        "SQLNumResultCols after cancel",
    );
    assert_eq!(
        describe_col(stmt, 1, 128, false).0,
        SQL_ERROR,
        "SQLDescribeCol after cancelling SQLExecDirect need-data must be HY010"
    );
    expect_sqlstate(
        SQL_HANDLE_STMT,
        stmt,
        "HY010",
        "SQLDescribeCol after cancel",
    );

    // Cancel after SQLExecute need-data restores S2/S3 (Prepared).
    let mut prepared = SELECT.to_vec();
    assert_eq!(
        prepare(stmt, Some(prepared.as_mut_slice()), NTS),
        SQL_SUCCESS,
        "prepare again: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    let mut indicator: SQLLEN = SQL_DATA_AT_EXEC;
    assert_eq!(
        bind_parameter(
            stmt,
            1,
            SQL_PARAM_INPUT,
            SQL_C_CHAR,
            SQL_INTEGER,
            0,
            0,
            std::ptr::null_mut(),
            0,
            &mut indicator,
        ),
        SQL_SUCCESS,
        "bind data-at-execution parameter again: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(
        execute(stmt),
        SQL_NEED_DATA,
        "SQLExecute enters need-data: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(
        cancel(stmt),
        SQL_SUCCESS,
        "SQLCancel after SQLExecute need-data"
    );
    assert_eq!(
        execute(stmt),
        SQL_NEED_DATA,
        "the prepared statement is re-executable after cancel: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(cancel(stmt), SQL_SUCCESS, "cancel the second need-data");

    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free STMT");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}

// -------------------------------------------------------------------------
// 5. SQLMoreResults NO_DATA leaves S1/S2
// -------------------------------------------------------------------------

#[test]
fn more_results_no_data_leaves_allocated_or_prepared() {
    let _config = SidecarConfig::new(mock());
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);

    // Direct batch: NO_DATA returns the statement to S1 (Allocated).
    let stmt = statement(dbc);
    assert_eq!(
        exec_query(stmt, BATCH_QUERY),
        SQL_SUCCESS,
        "exec_direct batch: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(
        more_results(stmt),
        SQL_SUCCESS,
        "second result: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(more_results(stmt), SQL_NO_DATA, "batch exhausted");
    assert_eq!(
        row_count(stmt).0,
        SQL_ERROR,
        "SQLRowCount after NO_DATA must be HY010"
    );
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY010", "SQLRowCount after NO_DATA");
    assert_eq!(
        num_result_cols(stmt).0,
        SQL_ERROR,
        "SQLNumResultCols after NO_DATA must be HY010"
    );
    expect_sqlstate(
        SQL_HANDLE_STMT,
        stmt,
        "HY010",
        "SQLNumResultCols after NO_DATA",
    );
    assert_eq!(
        fetch(stmt),
        SQL_ERROR,
        "SQLFetch after NO_DATA must be HY010"
    );
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY010", "SQLFetch after NO_DATA");
    assert_eq!(
        more_results(stmt),
        SQL_NO_DATA,
        "a repeated SQLMoreResults stays SQL_NO_DATA"
    );
    assert_eq!(
        execute(stmt),
        SQL_ERROR,
        "a directly executed batch is not prepared after NO_DATA"
    );
    expect_sqlstate(
        SQL_HANDLE_STMT,
        stmt,
        "HY010",
        "SQLExecute after direct NO_DATA",
    );
    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free direct STMT");

    // Prepared batch: NO_DATA returns the statement to S2/S3 (Prepared).
    let stmt = statement(dbc);
    let mut batch = BATCH_QUERY.to_vec();
    assert_eq!(
        prepare(stmt, Some(batch.as_mut_slice()), NTS),
        SQL_SUCCESS,
        "prepare batch: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(
        execute(stmt),
        SQL_SUCCESS,
        "execute batch: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(
        more_results(stmt),
        SQL_SUCCESS,
        "second prepared result: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(more_results(stmt), SQL_NO_DATA, "prepared batch exhausted");
    assert_eq!(
        row_count(stmt).0,
        SQL_ERROR,
        "SQLRowCount after prepared NO_DATA must be HY010"
    );
    expect_sqlstate(
        SQL_HANDLE_STMT,
        stmt,
        "HY010",
        "SQLRowCount after prepared NO_DATA",
    );
    assert_eq!(
        more_results(stmt),
        SQL_NO_DATA,
        "a repeated SQLMoreResults stays SQL_NO_DATA"
    );
    assert_eq!(
        execute(stmt),
        SQL_SUCCESS,
        "the prepared batch is re-executable after NO_DATA: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );

    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free prepared STMT");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}

// -------------------------------------------------------------------------
// 6. SQL_DIAG_ROW_COUNT
// -------------------------------------------------------------------------

#[test]
fn diag_row_count_is_a_statement_header_field() {
    let _config = SidecarConfig::new(mock());
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let stmt = statement(dbc);
    // Capture the implicit ARD handle before the row-count checks: SQLGetStmtAttr
    // is itself a nondiagnostic call that resets SQL_DIAG_ROW_COUNT.
    let (ard_return, ard) = get_stmt_attr_handle(stmt, SQL_ATTR_APP_ROW_DESC);
    assert_eq!(ard_return, SQL_SUCCESS, "ARD handle");

    // S1 (Allocated): Appendix B says SQL_DIAG_ROW_COUNT is an error.
    assert_eq!(
        diag_row_count(SQL_HANDLE_STMT, stmt, 0, 0),
        (SQL_ERROR, SENTINEL),
        "S1 rec 0"
    );
    assert_eq!(
        diag_row_count(SQL_HANDLE_STMT, stmt, 1, 0),
        (SQL_ERROR, SENTINEL),
        "S1 rec 1"
    );

    // S2/S3 (Prepared): still an error.
    let mut prepared = SELECT.to_vec();
    assert_eq!(
        prepare(stmt, Some(prepared.as_mut_slice()), NTS),
        SQL_SUCCESS,
        "prepare: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(
        diag_row_count(SQL_HANDLE_STMT, stmt, 0, 0),
        (SQL_ERROR, SENTINEL),
        "S2 rec 0"
    );
    assert_eq!(
        diag_row_count(SQL_HANDLE_STMT, stmt, 1, 0),
        (SQL_ERROR, SENTINEL),
        "S2 rec 1"
    );

    // S4/S5 (Executed): the field reports the SQLRowCount value.
    assert_eq!(
        exec_query(stmt, UPDATE_TWO),
        SQL_SUCCESS,
        "update: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(
        diag_row_count(SQL_HANDLE_STMT, stmt, 0, 0),
        (SQL_SUCCESS, 2),
        "S4 rec 0"
    );
    assert_eq!(
        diag_row_count_w(SQL_HANDLE_STMT, stmt, 0, 0),
        (SQL_SUCCESS, 2),
        "S4 wide rec 0"
    );
    // A header field ignores RecNumber and BufferLength.
    for rec_number in [0, 1, -5, 99] {
        assert_eq!(
            diag_row_count(SQL_HANDLE_STMT, stmt, rec_number, 0),
            (SQL_SUCCESS, 2),
            "RecNumber {rec_number} is ignored"
        );
    }
    for buffer_length in [-1, 3, 8] {
        assert_eq!(
            diag_row_count(SQL_HANDLE_STMT, stmt, 0, buffer_length),
            (SQL_SUCCESS, 2),
            "ANSI BufferLength {buffer_length} is ignored"
        );
        assert_eq!(
            diag_row_count_w(SQL_HANDLE_STMT, stmt, 0, buffer_length),
            (SQL_SUCCESS, 2),
            "wide BufferLength {buffer_length} is ignored"
        );
    }
    // A null integer pointer is SQL_ERROR.
    let mut length: SQLSMALLINT = -7;
    // SAFETY: a null DiagInfoPtr is deliberately passed.
    let null_pointer = unsafe {
        SQLGetDiagField(
            SQL_HANDLE_STMT,
            stmt,
            0,
            SQL_DIAG_ROW_COUNT,
            std::ptr::null_mut(),
            0,
            &mut length,
        )
    };
    assert_eq!(null_pointer, SQL_ERROR, "null integer pointer");

    // SQLRowCount returns the same value and resets SQL_DIAG_ROW_COUNT to 0.
    assert_eq!(row_count(stmt), (SQL_SUCCESS, 2), "SQLRowCount");
    assert_eq!(
        diag_row_count(SQL_HANDLE_STMT, stmt, 0, 0),
        (SQL_SUCCESS, 0),
        "SQL_DIAG_ROW_COUNT resets after a nondiagnostic call"
    );
    assert_eq!(
        row_count(stmt),
        (SQL_SUCCESS, 2),
        "SQLRowCount keeps the value until the statement is reset"
    );

    // A descriptor call on an implicit descriptor is a nondiagnostic call on
    // the statement, so it resets SQL_DIAG_ROW_COUNT too.
    assert_eq!(
        exec_query(stmt, UPDATE_TWO),
        SQL_SUCCESS,
        "re-execute update: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(
        diag_row_count(SQL_HANDLE_STMT, stmt, 0, 0),
        (SQL_SUCCESS, 2),
        "SQL_DIAG_ROW_COUNT is non-zero before the descriptor call"
    );
    assert_eq!(
        get_desc_field_numeric(ard, 0, SQL_DESC_COUNT as SQLSMALLINT),
        (SQL_SUCCESS, 0),
        "SQLGetDescField on the implicit ARD"
    );
    assert_eq!(
        diag_row_count(SQL_HANDLE_STMT, stmt, 0, 0),
        (SQL_SUCCESS, 0),
        "SQL_DIAG_ROW_COUNT resets after a descriptor call on an implicit descriptor"
    );
    assert_eq!(
        row_count(stmt),
        (SQL_SUCCESS, 2),
        "SQLRowCount keeps the value after a descriptor call"
    );

    // Non-statement handles are SQL_ERROR for any RecNumber.
    let (desc_return, desc) = alloc_handle(SQL_HANDLE_DESC, dbc);
    assert_eq!(desc_return, SQL_SUCCESS);
    for (handle_type, handle, label) in [
        (SQL_HANDLE_ENV, env as SQLHANDLE, "ENV"),
        (SQL_HANDLE_DBC, dbc as SQLHANDLE, "DBC"),
        (SQL_HANDLE_DESC, desc as SQLHANDLE, "DESC"),
    ] {
        for rec_number in [0, 1] {
            assert_eq!(
                diag_row_count(handle_type, handle, rec_number, 0),
                (SQL_ERROR, SENTINEL),
                "{label} rec {rec_number} is not a statement handle"
            );
        }
    }
    expect_success(free_handle(SQL_HANDLE_DESC, desc), "free DESC");

    // S8-S10 (NeedData): Appendix B says SQL_DIAG_ROW_COUNT is an error.
    let mut indicator: SQLLEN = SQL_DATA_AT_EXEC;
    enter_need_data(stmt, &mut indicator);
    assert_eq!(
        diag_row_count(SQL_HANDLE_STMT, stmt, 0, 0),
        (SQL_ERROR, SENTINEL),
        "S8 rec 0"
    );
    assert_eq!(
        diag_row_count(SQL_HANDLE_STMT, stmt, 1, 0),
        (SQL_ERROR, SENTINEL),
        "S8 rec 1"
    );
    let _ = cancel(stmt);

    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free STMT");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}

// -------------------------------------------------------------------------
// 7. release_cursor on a fatal transport failure
// -------------------------------------------------------------------------

#[test]
fn fatal_release_failure_drops_the_buffered_cursor() {
    let config = SidecarConfig::new(mock());
    config.set_mode("die-after-execute");
    let env = alloc_env();
    let pid = config.read_pid();
    let dbc = alloc_connect(env);
    connect(dbc);
    let stmt = statement(dbc);

    let mut query = SELECT.to_vec();
    assert_eq!(
        prepare(stmt, Some(query.as_mut_slice()), NTS),
        SQL_SUCCESS,
        "prepare: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(
        execute(stmt),
        SQL_SUCCESS,
        "execute: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );

    // The sidecar exits after the execute reply, so free_cursor fails fatally.
    assert_eq!(
        close_cursor(stmt),
        SQL_ERROR,
        "a fatal free_cursor failure is SQL_ERROR"
    );
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "08S01", "fatal free_cursor failure");
    assert!(
        process_exited(pid),
        "the fatal transport failure leaves the sidecar exited"
    );

    // The dead channel can never release the cursor, so the buffered cursor
    // and its page are dropped instead of surviving until statement free.
    assert_eq!(
        fetch(stmt),
        SQL_ERROR,
        "the buffered row is gone after the fatal release failure: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY010", "fetch after fatal release");
    assert_eq!(
        close_cursor(stmt),
        SQL_ERROR,
        "a retry close reports no open cursor instead of sending a release"
    );
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "24000", "close after fatal release");

    config.clear_mode();
    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free STMT");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}

// -------------------------------------------------------------------------
// 8. A failed fetch still sets the fetch family
// -------------------------------------------------------------------------

#[test]
fn failed_fetch_still_sets_the_fetch_family() {
    let config = SidecarConfig::new(mock());
    config.set_mode("fetch-wrong-body");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);

    // A failed SQLFetch still marks the cursor as the standard family, so
    // SQLExtendedFetch is HY010 until SQLFreeStmt(SQL_CLOSE).
    let stmt = statement(dbc);
    assert_eq!(
        exec_query(stmt, SELECT),
        SQL_SUCCESS,
        "exec_direct: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(
        fetch(stmt),
        SQL_SUCCESS,
        "the buffered row: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(
        fetch(stmt),
        SQL_ERROR,
        "the second fetch asks for a page and fails"
    );
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY000", "failed SQLFetch");
    assert_eq!(
        extended_fetch(stmt, SQL_FETCH_NEXT as SQLUSMALLINT, 0),
        SQL_ERROR,
        "SQLExtendedFetch after a failed SQLFetch must be HY010"
    );
    expect_sqlstate(
        SQL_HANDLE_STMT,
        stmt,
        "HY010",
        "SQLExtendedFetch after failed SQLFetch",
    );

    // SQLFreeStmt(SQL_CLOSE) clears the family; a re-executed cursor can use
    // the other family.
    expect_success(free_stmt(stmt, SQL_CLOSE), "SQLFreeStmt(SQL_CLOSE)");
    assert_eq!(
        exec_query(stmt, SELECT),
        SQL_SUCCESS,
        "re-execute after SQL_CLOSE: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(
        extended_fetch(stmt, SQL_FETCH_NEXT as SQLUSMALLINT, 0),
        SQL_SUCCESS,
        "SQLExtendedFetch after SQL_CLOSE: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    expect_success(
        free_handle(SQL_HANDLE_STMT, stmt),
        "free STMT after SQLFetch",
    );

    // A failed SQLExtendedFetch still marks the cursor as the extended family,
    // so SQLFetch is HY010 until SQLFreeStmt(SQL_CLOSE).
    let stmt = statement(dbc);
    assert_eq!(
        exec_query(stmt, SELECT),
        SQL_SUCCESS,
        "exec_direct: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(
        extended_fetch(stmt, SQL_FETCH_NEXT as SQLUSMALLINT, 0),
        SQL_SUCCESS,
        "the buffered row through SQLExtendedFetch: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(
        extended_fetch(stmt, SQL_FETCH_NEXT as SQLUSMALLINT, 0),
        SQL_ERROR,
        "the second SQLExtendedFetch asks for a page and fails"
    );
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY000", "failed SQLExtendedFetch");
    assert_eq!(
        fetch(stmt),
        SQL_ERROR,
        "SQLFetch after a failed SQLExtendedFetch must be HY010"
    );
    expect_sqlstate(
        SQL_HANDLE_STMT,
        stmt,
        "HY010",
        "SQLFetch after failed SQLExtendedFetch",
    );

    // SQLFreeStmt(SQL_CLOSE) clears the family; a re-executed cursor can use
    // SQLFetch.
    expect_success(free_stmt(stmt, SQL_CLOSE), "SQLFreeStmt(SQL_CLOSE)");
    assert_eq!(
        exec_query(stmt, SELECT),
        SQL_SUCCESS,
        "re-execute after SQL_CLOSE: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(
        fetch(stmt),
        SQL_SUCCESS,
        "SQLFetch after SQL_CLOSE: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );

    config.clear_mode();
    expect_success(
        free_handle(SQL_HANDLE_STMT, stmt),
        "free STMT after extended",
    );
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}

// -------------------------------------------------------------------------
// 9. SQLParamData validates before taking the state out
// -------------------------------------------------------------------------

#[test]
fn param_data_validation_does_not_mutate_need_data() {
    let config = SidecarConfig::new(mock());
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let stmt = statement(dbc);
    let mut indicator: SQLLEN = SQL_DATA_AT_EXEC;
    enter_need_data(stmt, &mut indicator);

    let (return_code, _token) = param_data(stmt);
    assert_eq!(
        return_code,
        SQL_NEED_DATA,
        "the first SQLParamData reports the token: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(
        put_data(stmt, Some(b"not-a-number"), 12),
        SQL_SUCCESS,
        "SQLPutData accumulates the text: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    let execute_before = report_count(&config, "request execute");
    let (return_code, _token) = param_data(stmt);
    assert_eq!(
        return_code, SQL_ERROR,
        "the conversion failure rejects the final SQLParamData"
    );
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "22018", "SQLParamData conversion");
    assert_eq!(
        report_count(&config, "request execute"),
        execute_before,
        "the conversion failure sends no execute request"
    );

    // The rejected call must not have taken the need-data state out: a repeat
    // reports the same conversion error, not HY010.
    let (return_code, _token) = param_data(stmt);
    assert_eq!(
        return_code, SQL_ERROR,
        "a repeated SQLParamData still reports the conversion failure"
    );
    expect_sqlstate(
        SQL_HANDLE_STMT,
        stmt,
        "22018",
        "repeated SQLParamData conversion",
    );

    let _ = cancel(stmt);
    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free STMT");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}

// -------------------------------------------------------------------------
// 10. SQLGetStmtAttr(ROW_NUMBER) in S7 with an invalid row
// -------------------------------------------------------------------------

#[test]
fn row_number_in_s7_invalid_row_is_hy109() {
    let config = SidecarConfig::new(mock());
    config.set_mode("set-pos");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);

    // A deleted row in S7 is HY109.
    let stmt = statement(dbc);
    assert_eq!(
        set_attribute(stmt, SQL_ATTR_CURSOR_TYPE, SQL_CURSOR_STATIC),
        SQL_SUCCESS
    );
    assert_eq!(
        set_attribute(stmt, SQL_ATTR_CONCURRENCY, SQL_CONCUR_LOCK),
        SQL_SUCCESS
    );
    let mut data: i32 = 0;
    let mut indicator: SQLLEN = 0;
    assert_eq!(bind_slong(stmt, &mut data, &mut indicator), SQL_SUCCESS);
    let mut status = [SQL_ROW_NOROW; 1];
    assert_eq!(
        set_attribute(stmt, SQL_ATTR_ROW_STATUS_PTR, status.as_mut_ptr() as isize,),
        SQL_SUCCESS
    );
    assert_eq!(
        exec_query(stmt, SELECT),
        SQL_SUCCESS,
        "exec_direct: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(
        fetch(stmt),
        SQL_SUCCESS,
        "fetch: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(status, [SQL_ROW_SUCCESS]);
    assert_eq!(
        set_pos(stmt, 1, SQL_DELETE, SQL_LOCK_NO_CHANGE),
        SQL_SUCCESS,
        "delete: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(status, [SQL_ROW_DELETED]);
    assert_eq!(
        get_ulen(stmt, SQL_ATTR_ROW_NUMBER).0,
        SQL_ERROR,
        "ROW_NUMBER on a deleted row must fail"
    );
    expect_sqlstate(
        SQL_HANDLE_STMT,
        stmt,
        "HY109",
        "ROW_NUMBER on a deleted row",
    );
    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free deleted STMT");

    // An unfetchable row in S7 is HY109.
    let stmt = statement(dbc);
    assert_eq!(set_attribute(stmt, SQL_ATTR_ROW_ARRAY_SIZE, 1), SQL_SUCCESS);
    let mut null_data: i32 = 0;
    assert_eq!(
        bind_slong(stmt, &mut null_data, std::ptr::null_mut()),
        SQL_SUCCESS
    );
    assert_eq!(
        exec_query(stmt, NULL_QUERY),
        SQL_SUCCESS,
        "exec_direct null query: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(
        extended_fetch(stmt, SQL_FETCH_NEXT as SQLUSMALLINT, 0),
        SQL_SUCCESS_WITH_INFO,
        "the NULL row fails to fetch: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(
        get_ulen(stmt, SQL_ATTR_ROW_NUMBER).0,
        SQL_ERROR,
        "ROW_NUMBER on an unfetchable row must fail"
    );
    expect_sqlstate(
        SQL_HANDLE_STMT,
        stmt,
        "HY109",
        "ROW_NUMBER on an unfetchable row",
    );
    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free unfetchable STMT");

    // No cursor, before start, and after end stay 24000.
    let stmt = statement(dbc);
    assert_eq!(get_ulen(stmt, SQL_ATTR_ROW_NUMBER).0, SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "24000", "ROW_NUMBER with no cursor");
    assert_eq!(
        exec_query(stmt, SELECT),
        SQL_SUCCESS,
        "exec_direct: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(get_ulen(stmt, SQL_ATTR_ROW_NUMBER).0, SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "24000", "ROW_NUMBER before start");
    loop {
        match fetch(stmt) {
            SQL_SUCCESS => {}
            SQL_NO_DATA => break,
            other => panic!("fetch returned {other}"),
        }
    }
    assert_eq!(get_ulen(stmt, SQL_ATTR_ROW_NUMBER).0, SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "24000", "ROW_NUMBER after end");

    config.clear_mode();
    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free STMT");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}

// -------------------------------------------------------------------------
// 11. Catalog uses SQL_ATTR_QUERY_TIMEOUT; SQLDescribeParam uses
//     SQL_ATTR_CONNECTION_TIMEOUT
// -------------------------------------------------------------------------

#[test]
fn catalog_uses_query_timeout_and_describe_param_uses_connection_timeout() {
    let config = SidecarConfig::new(mock());
    config.set_mode("hang-get-tables");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);

    // A short connection timeout does not govern a catalog call: the query
    // timeout is 30 s and the mock releases after 2 s.
    assert_eq!(
        set_connect_attr(dbc, SQL_ATTR_CONNECTION_TIMEOUT, 1 as SQLPOINTER, 0),
        SQL_SUCCESS
    );
    let stmt = statement(dbc);
    assert_eq!(set_attribute(stmt, SQL_ATTR_QUERY_TIMEOUT, 30), SQL_SUCCESS);
    let started = std::time::Instant::now();
    let return_code = tables(
        stmt,
        FilterArg::null(),
        FilterArg::null(),
        FilterArg::null(),
        FilterArg::null(),
    );
    assert_eq!(
        return_code,
        SQL_SUCCESS,
        "a catalog call is not bounded by SQL_ATTR_CONNECTION_TIMEOUT: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert!(
        started.elapsed() < std::time::Duration::from_secs(10),
        "the catalog call took {:?}",
        started.elapsed()
    );
    expect_success(close_cursor(stmt), "close catalog cursor");

    // A query timeout expires a catalog call with HYT00.
    assert_eq!(
        set_connect_attr(dbc, SQL_ATTR_CONNECTION_TIMEOUT, 30 as SQLPOINTER, 0),
        SQL_SUCCESS
    );
    assert_eq!(set_attribute(stmt, SQL_ATTR_QUERY_TIMEOUT, 1), SQL_SUCCESS);
    let started = std::time::Instant::now();
    let return_code = tables(
        stmt,
        FilterArg::null(),
        FilterArg::null(),
        FilterArg::null(),
        FilterArg::null(),
    );
    assert_eq!(return_code, SQL_ERROR, "a hung SQLTables must time out");
    assert!(
        started.elapsed() < std::time::Duration::from_secs(10),
        "the query deadline took {:?}",
        started.elapsed()
    );
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HYT00", "SQLTables query deadline");

    // The mock's handler keeps the data slot for its 2 s bounded hold after
    // the 1 s deadline; wait for the hold to release so teardown is not queued
    // behind it. The earlier in-time catalog call already logged one release.
    wait_for_report_count(&config, "hold released get_tables", 2);
    let pid = config.read_pid();
    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free STMT");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
    // The mock exits on free_env; wait for it so the next environment spawns
    // a fresh process with the new mode.
    wait_for_exit(pid);

    // SQLDescribeParam uses the DBC connection timeout, not the query timeout.
    // The mock fixes its mode per process, so this phase needs a fresh
    // environment.
    config.set_mode("hang-describe-param");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let stmt = statement(dbc);
    let mut query = NULLABLE.to_vec();
    assert_eq!(
        prepare(stmt, Some(query.as_mut_slice()), NTS),
        SQL_SUCCESS,
        "prepare: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );

    // A short query timeout does not govern SQLDescribeParam: the connection
    // timeout is 30 s and the mock releases after its 2 s hold.
    assert_eq!(
        set_connect_attr(dbc, SQL_ATTR_CONNECTION_TIMEOUT, 30 as SQLPOINTER, 0),
        SQL_SUCCESS
    );
    assert_eq!(set_attribute(stmt, SQL_ATTR_QUERY_TIMEOUT, 1), SQL_SUCCESS);
    let started = std::time::Instant::now();
    let (return_code, _, _, _, _) = describe_param(stmt, 1);
    assert_eq!(
        return_code,
        SQL_SUCCESS,
        "SQLDescribeParam is not bounded by SQL_ATTR_QUERY_TIMEOUT: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert!(
        started.elapsed() < std::time::Duration::from_secs(10),
        "the describe-param call took {:?}",
        started.elapsed()
    );

    // A connection timeout expires SQLDescribeParam with HYT01.
    assert_eq!(
        set_connect_attr(dbc, SQL_ATTR_CONNECTION_TIMEOUT, 1 as SQLPOINTER, 0),
        SQL_SUCCESS
    );
    assert_eq!(set_attribute(stmt, SQL_ATTR_QUERY_TIMEOUT, 30), SQL_SUCCESS);
    // The first call cached parameter 1's metadata; re-prepare invalidates the
    // cache so the next call sends a fresh request under the 1 s connection
    // deadline (re-prepare is bounded by the query timeout, still 30 s).
    assert_eq!(
        prepare(stmt, Some(query.as_mut_slice()), NTS),
        SQL_SUCCESS,
        "re-prepare to invalidate the describe cache: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    let started = std::time::Instant::now();
    let (return_code, _, _, _, _) = describe_param(stmt, 1);
    assert_eq!(
        return_code, SQL_ERROR,
        "a hung SQLDescribeParam must time out"
    );
    assert!(
        started.elapsed() < std::time::Duration::from_secs(10),
        "the connection deadline took {:?}",
        started.elapsed()
    );
    expect_sqlstate(
        SQL_HANDLE_STMT,
        stmt,
        "HYT01",
        "SQLDescribeParam connection deadline",
    );

    // Wait out the mock's bounded hold before teardown. The earlier in-time
    // describe-param call already logged one release.
    wait_for_report_count(&config, "hold released describe_param", 2);
    config.clear_mode();

    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free STMT");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}

// -------------------------------------------------------------------------
// 12. SQLGetTypeInfo catalog-call state reset
// -------------------------------------------------------------------------

#[test]
fn get_type_info_resets_the_catalog_state() {
    let _config = SidecarConfig::new(mock());
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let stmt = statement(dbc);

    // Prepare a one-column query, then replace it with the catalog.
    let mut query = CREDIT_LIMIT.to_vec();
    assert_eq!(
        prepare(stmt, Some(query.as_mut_slice()), NTS),
        SQL_SUCCESS,
        "prepare: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(num_result_cols(stmt), (SQL_SUCCESS, 1));
    assert_eq!(
        get_type_info(stmt, SQL_ALL_TYPES),
        SQL_SUCCESS,
        "SQLGetTypeInfo: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(
        num_result_cols(stmt),
        (SQL_SUCCESS, 19),
        "the catalog IRD replaces the prepared IRD"
    );
    let (return_code, name, _, _, _, _, _) = describe_col(stmt, 1, 128, false);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(name.as_deref(), Some("TYPE_NAME"));
    assert_eq!(row_count(stmt), (SQL_SUCCESS, -1));

    // Closing the catalog cursor returns the statement to idle: the prepared
    // query is gone.
    expect_success(close_cursor(stmt), "close catalog cursor");
    assert_eq!(
        execute(stmt),
        SQL_ERROR,
        "SQLExecute after a catalog call must be HY010"
    );
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY010", "SQLExecute after catalog");
    assert_eq!(
        num_params(stmt).0,
        SQL_ERROR,
        "SQLNumParams after a catalog call must be HY010"
    );
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY010", "SQLNumParams after catalog");
    assert_eq!(
        num_result_cols(stmt).0,
        SQL_ERROR,
        "SQLNumResultCols after closing the catalog cursor must be HY010"
    );
    expect_sqlstate(
        SQL_HANDLE_STMT,
        stmt,
        "HY010",
        "SQLNumResultCols after catalog close",
    );

    // SQLGetTypeInfo is gated in need-data.
    let mut indicator: SQLLEN = SQL_DATA_AT_EXEC;
    enter_need_data(stmt, &mut indicator);
    expect_gate(stmt, "SQLGetTypeInfo", get_type_info(stmt, SQL_ALL_TYPES));
    let _ = cancel(stmt);

    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free STMT");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}

// -------------------------------------------------------------------------
// 13. SQLGetDiagField header fields ignore RecNumber
// -------------------------------------------------------------------------

#[test]
fn diag_header_fields_ignore_rec_number() {
    let _config = SidecarConfig::new(mock());
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let stmt = statement(dbc);

    assert_eq!(
        set_attribute(stmt, SQL_ATTR_CURSOR_TYPE, SQL_CURSOR_STATIC),
        SQL_SUCCESS
    );
    assert_eq!(
        exec_query(stmt, SELECT),
        SQL_SUCCESS,
        "exec_direct: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );

    for rec_number in [0, 1, -5, 99] {
        assert_eq!(
            diag_number(SQL_HANDLE_STMT, stmt, rec_number).0,
            SQL_SUCCESS,
            "SQL_DIAG_NUMBER rec {rec_number}"
        );
        assert_eq!(
            diag_returncode(SQL_HANDLE_STMT, stmt, rec_number).0,
            SQL_SUCCESS,
            "SQL_DIAG_RETURNCODE rec {rec_number}"
        );
        assert_eq!(
            diag_cursor_row_count(SQL_HANDLE_STMT, stmt, rec_number),
            (SQL_SUCCESS, 6),
            "SQL_DIAG_CURSOR_ROW_COUNT rec {rec_number}"
        );
        assert_eq!(
            diag_row_count(SQL_HANDLE_STMT, stmt, rec_number, 0),
            (SQL_SUCCESS, -1),
            "SQL_DIAG_ROW_COUNT rec {rec_number}"
        );
    }

    // The wide form ignores RecNumber too.
    let mut wide_value: SQLLEN = SENTINEL;
    let mut wide_length: SQLSMALLINT = -7;
    // SAFETY: the buffer is sized for SQLLEN and the length pointer is valid.
    let wide = unsafe {
        SQLGetDiagFieldW(
            SQL_HANDLE_STMT,
            stmt,
            1,
            SQL_DIAG_ROW_COUNT,
            std::ptr::addr_of_mut!(wide_value).cast(),
            std::mem::size_of::<SQLLEN>() as SQLSMALLINT,
            &mut wide_length,
        )
    };
    assert_eq!(wide, SQL_SUCCESS, "wide SQL_DIAG_ROW_COUNT rec 1");
    assert_eq!(wide_value, -1);

    // SQL_DIAG_CURSOR_ROW_COUNT and SQL_DIAG_ROW_COUNT reject non-statement
    // handles.
    let (desc_return, desc) = alloc_handle(SQL_HANDLE_DESC, dbc);
    assert_eq!(desc_return, SQL_SUCCESS);
    for (handle_type, handle, label) in [
        (SQL_HANDLE_ENV, env as SQLHANDLE, "ENV"),
        (SQL_HANDLE_DBC, dbc as SQLHANDLE, "DBC"),
        (SQL_HANDLE_DESC, desc as SQLHANDLE, "DESC"),
    ] {
        assert_eq!(
            diag_cursor_row_count(handle_type, handle, 1),
            (SQL_ERROR, SENTINEL),
            "{label} SQL_DIAG_CURSOR_ROW_COUNT"
        );
        assert_eq!(
            diag_row_count(handle_type, handle, 1, 0),
            (SQL_ERROR, SENTINEL),
            "{label} SQL_DIAG_ROW_COUNT"
        );
    }
    expect_success(free_handle(SQL_HANDLE_DESC, desc), "free DESC");

    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free STMT");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}

// -------------------------------------------------------------------------
// 14. SQLSetPos SQL_POSITION keeps the rowset start
// -------------------------------------------------------------------------

#[test]
fn set_pos_position_keeps_the_rowset_start() {
    let config = SidecarConfig::new(mock());
    config.set_mode("set-pos");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let stmt = statement(dbc);

    assert_eq!(
        set_attribute(stmt, SQL_ATTR_CURSOR_TYPE, SQL_CURSOR_STATIC),
        SQL_SUCCESS
    );
    assert_eq!(
        set_attribute(stmt, SQL_ATTR_CONCURRENCY, SQL_CONCUR_LOCK),
        SQL_SUCCESS
    );
    assert_eq!(set_attribute(stmt, SQL_ATTR_ROW_ARRAY_SIZE, 3), SQL_SUCCESS);
    // Column-wise binding with a 3-row rowset: the buffer holds one element per
    // rowset row, and RowNumber n maps to array index n - 1.
    let mut data = [0i32; 3];
    let mut indicators: [SQLLEN; 3] = [0; 3];
    assert_eq!(
        bind_slong(stmt, data.as_mut_ptr(), indicators.as_mut_ptr()),
        SQL_SUCCESS
    );
    let mut status = [SQL_ROW_NOROW; 3];
    assert_eq!(
        set_attribute(stmt, SQL_ATTR_ROW_STATUS_PTR, status.as_mut_ptr() as isize,),
        SQL_SUCCESS
    );
    assert_eq!(
        exec_query(stmt, SELECT),
        SQL_SUCCESS,
        "exec_direct: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(
        fetch(stmt),
        SQL_SUCCESS,
        "fetch rows 1-3: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(data, [1, 2, 3]);
    assert_eq!(status, [SQL_ROW_SUCCESS; 3]);

    // Position on row 2 of the rowset.
    assert_eq!(
        set_pos(stmt, 2, SQL_POSITION, SQL_LOCK_NO_CHANGE),
        SQL_SUCCESS,
        "SQL_POSITION: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(
        get_ulen(stmt, SQL_ATTR_ROW_NUMBER),
        (SQL_SUCCESS, 2),
        "SQL_POSITION positions the cursor on row 2"
    );

    // RowNumber is the row in the current rowset, so SQL_REFRESH with
    // RowNumber 1 targets the rowset's first row (absolute row 1), not the
    // positioned row 2.
    assert_eq!(
        set_pos(stmt, 1, SQL_REFRESH, SQL_LOCK_NO_CHANGE),
        SQL_SUCCESS,
        "SQL_REFRESH row 1: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(
        data[0], 1,
        "SQL_REFRESH with RowNumber 1 refreshes absolute row 1"
    );
    assert_eq!(
        get_ulen(stmt, SQL_ATTR_ROW_NUMBER),
        (SQL_SUCCESS, 1),
        "the refreshed row is absolute row 1"
    );

    // SQL_REFRESH with RowNumber 2 targets absolute row 2.
    assert_eq!(
        set_pos(stmt, 2, SQL_REFRESH, SQL_LOCK_NO_CHANGE),
        SQL_SUCCESS,
        "SQL_REFRESH row 2: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(
        data[1], 2,
        "SQL_REFRESH with RowNumber 2 refreshes absolute row 2"
    );
    assert_eq!(
        get_ulen(stmt, SQL_ATTR_ROW_NUMBER),
        (SQL_SUCCESS, 2),
        "the refreshed row is absolute row 2"
    );

    config.clear_mode();
    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free STMT");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}
