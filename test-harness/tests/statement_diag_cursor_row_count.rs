//! SDK conformance: `SQL_DIAG_CURSOR_ROW_COUNT` and its `SQLGetInfo`
//! availability bits (Phase 9, ADR 0010 section 8).
//!
//! The field is an SQLLEN header field. A static cursor reports the exact
//! snapshot count (clamped by `SQL_ATTR_MAX_ROWS`); a forward-only cursor, a
//! statement before execute, and a closed cursor report the driver-defined
//! `-1` (captured from SQLSRV32, which the reference leaves undefined). The
//! header field ignores `RecNumber` and `BufferLength`, a null integer pointer
//! is `SQL_ERROR`, and only a statement handle is accepted. The driver sets
//! `SQL_CA2_CRC_EXACT` in `SQL_STATIC_CURSOR_ATTRIBUTES2` when the sidecar
//! advertises a static cursor and keeps both CRC bits clear in the
//! forward-only mask.

#![allow(clippy::too_many_lines)]

use flex_odbc_test_harness::*;

const NTS: SQLINTEGER = SQL_NTS as SQLINTEGER;

/// Windows SDK `sqlext.h` value; the SDK constant lands with the
/// implementation, so the fixture pins the numeric value.
const DIAG_CURSOR_ROW_COUNT: SQLSMALLINT = -1249;
const CA2_CRC_EXACT: SQLUINTEGER = 0x0000_2000;
const CA2_CRC_APPROXIMATE: SQLUINTEGER = 0x0000_4000;

const STATIC_QUERY: &[u8] = b"select customer_id from customers order by customer_id\0";
/// `customers` has six rows in the mock fixture.
const STATIC_ROW_COUNT: SQLLEN = 6;
/// The captured driver-defined value when no exact count is available.
const UNKNOWN_ROW_COUNT: SQLLEN = -1;
const SENTINEL: SQLLEN = -424242;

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

fn set_attribute(stmt: SQLHSTMT, attribute: SQLINTEGER, value: isize) -> SQLRETURN {
    // SAFETY: the statement handle is live and integer attributes are passed by
    // value in ValuePtr.
    unsafe { SQLSetStmtAttr(stmt, attribute, value as SQLPOINTER, 0) }
}

fn exec_direct_query(stmt: SQLHSTMT, query: &[u8]) -> SQLRETURN {
    let mut text = query.to_vec();
    exec_direct(stmt, Some(text.as_mut_slice()), NTS)
}

fn info_u32(dbc: SQLHDBC, info_type: SQLUSMALLINT) -> (SQLRETURN, u32) {
    let (return_code, bytes, _) = get_info(dbc, info_type, 4, false);
    let value = bytes
        .get(..4)
        .map(|bytes| u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
        .unwrap_or(0);
    (return_code, value)
}

/// `SQLGetDiagField(SQL_DIAG_CURSOR_ROW_COUNT)`, with the value sentinel-filled
/// so a call that writes nothing is observable.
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
            DIAG_CURSOR_ROW_COUNT,
            std::ptr::addr_of_mut!(value).cast(),
            buffer_length,
            &mut length,
        )
    };
    (return_code, value)
}

/// The wide form; `BufferLength` is ignored for this integer field.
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
            DIAG_CURSOR_ROW_COUNT,
            std::ptr::addr_of_mut!(value).cast(),
            buffer_length,
            &mut length,
        )
    };
    (return_code, value)
}

fn free_all(env: SQLHENV, dbc: SQLHDBC, stmt: SQLHSTMT) {
    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free STMT");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}

fn config() -> SidecarConfig {
    SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )))
}

#[test]
fn static_cursor_reports_the_exact_row_count() {
    let _config = config();
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);

    let (stmt_return, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(stmt_return, SQL_SUCCESS);
    assert_eq!(
        set_attribute(stmt, SQL_ATTR_CURSOR_TYPE, SQL_CURSOR_STATIC),
        SQL_SUCCESS
    );
    assert_eq!(exec_direct_query(stmt, STATIC_QUERY), SQL_SUCCESS);
    assert_eq!(
        diag_row_count(SQL_HANDLE_STMT, stmt, 0, 0),
        (SQL_SUCCESS, STATIC_ROW_COUNT),
        "ANSI static cursor row count"
    );
    assert_eq!(
        diag_row_count_w(SQL_HANDLE_STMT, stmt, 0, 0),
        (SQL_SUCCESS, STATIC_ROW_COUNT),
        "wide static cursor row count"
    );

    // The cursor's effective count is clamped by SQL_ATTR_MAX_ROWS. One active
    // statement is the SQL_MAX_CONCURRENT_ACTIVITIES contract (ADR 0045 D17), so close
    // this cursor before re-executing on the same statement.
    expect_success(close_cursor(stmt), "close static cursor");
    assert_eq!(set_attribute(stmt, SQL_ATTR_MAX_ROWS, 3), SQL_SUCCESS);
    assert_eq!(exec_direct_query(stmt, STATIC_QUERY), SQL_SUCCESS);
    assert_eq!(
        diag_row_count(SQL_HANDLE_STMT, stmt, 0, 0),
        (SQL_SUCCESS, 3),
        "the row limit bounds the cursor's row count"
    );
    free_all(env, dbc, stmt);
}

#[test]
fn forward_only_cursor_has_no_exact_row_count() {
    let _config = config();
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (stmt_return, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(stmt_return, SQL_SUCCESS);
    assert_eq!(exec_direct_query(stmt, STATIC_QUERY), SQL_SUCCESS);
    assert_eq!(
        diag_row_count(SQL_HANDLE_STMT, stmt, 0, 0),
        (SQL_SUCCESS, UNKNOWN_ROW_COUNT),
        "forward-only ANSI row count is the driver-defined unknown value"
    );
    assert_eq!(
        diag_row_count_w(SQL_HANDLE_STMT, stmt, 0, 0),
        (SQL_SUCCESS, UNKNOWN_ROW_COUNT),
        "forward-only wide row count is the driver-defined unknown value"
    );
    free_all(env, dbc, stmt);
}

#[test]
fn row_count_before_execute_is_the_unknown_value() {
    let _config = config();
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (stmt_return, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(stmt_return, SQL_SUCCESS);
    // The reference defines the contents only after SQLExecute/SQLExecDirect;
    // the captured driver-defined value is -1 with SQL_SUCCESS.
    assert_eq!(
        diag_row_count(SQL_HANDLE_STMT, stmt, 0, 0),
        (SQL_SUCCESS, UNKNOWN_ROW_COUNT)
    );
    assert_eq!(
        diag_row_count_w(SQL_HANDLE_STMT, stmt, 0, 0),
        (SQL_SUCCESS, UNKNOWN_ROW_COUNT)
    );
    free_all(env, dbc, stmt);
}

#[test]
fn row_count_after_close_is_the_unknown_value() {
    let _config = config();
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (stmt_return, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(stmt_return, SQL_SUCCESS);
    assert_eq!(
        set_attribute(stmt, SQL_ATTR_CURSOR_TYPE, SQL_CURSOR_STATIC),
        SQL_SUCCESS
    );
    assert_eq!(exec_direct_query(stmt, STATIC_QUERY), SQL_SUCCESS);
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);
    assert_eq!(
        diag_row_count(SQL_HANDLE_STMT, stmt, 0, 0),
        (SQL_SUCCESS, UNKNOWN_ROW_COUNT),
        "a closed cursor has no row count"
    );
    assert_eq!(
        diag_row_count_w(SQL_HANDLE_STMT, stmt, 0, 0),
        (SQL_SUCCESS, UNKNOWN_ROW_COUNT)
    );
    free_all(env, dbc, stmt);
}

#[test]
fn non_statement_handle_is_sql_error() {
    let _config = config();
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (desc_return, desc) = alloc_handle(SQL_HANDLE_DESC, dbc);
    assert_eq!(desc_return, SQL_SUCCESS);

    for (handle_type, handle, label) in [
        (SQL_HANDLE_ENV, env as SQLHANDLE, "ENV"),
        (SQL_HANDLE_DBC, dbc as SQLHANDLE, "DBC"),
        (SQL_HANDLE_DESC, desc as SQLHANDLE, "DESC"),
    ] {
        assert_eq!(
            diag_row_count(handle_type, handle, 0, 0),
            (SQL_ERROR, SENTINEL),
            "{label} is not a statement handle"
        );
        assert_eq!(
            diag_row_count_w(handle_type, handle, 0, 0),
            (SQL_ERROR, SENTINEL),
            "{label} wide form is not a statement handle"
        );
    }
    expect_success(free_handle(SQL_HANDLE_DESC, desc), "free DESC");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}

#[test]
fn rec_number_and_buffer_length_are_ignored() {
    let _config = config();
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (stmt_return, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(stmt_return, SQL_SUCCESS);
    assert_eq!(
        set_attribute(stmt, SQL_ATTR_CURSOR_TYPE, SQL_CURSOR_STATIC),
        SQL_SUCCESS
    );
    assert_eq!(exec_direct_query(stmt, STATIC_QUERY), SQL_SUCCESS);

    // A header field ignores RecNumber for any value, including zero and
    // negative numbers that a record field rejects.
    for rec_number in [0, 1, -5, 99] {
        assert_eq!(
            diag_row_count(SQL_HANDLE_STMT, stmt, rec_number, 0),
            (SQL_SUCCESS, STATIC_ROW_COUNT),
            "RecNumber {rec_number} is ignored"
        );
    }
    // An integer field ignores BufferLength in both forms, including negative
    // and odd values.
    for buffer_length in [-1, 3, 8] {
        assert_eq!(
            diag_row_count(SQL_HANDLE_STMT, stmt, 0, buffer_length),
            (SQL_SUCCESS, STATIC_ROW_COUNT),
            "ANSI BufferLength {buffer_length} is ignored"
        );
        assert_eq!(
            diag_row_count_w(SQL_HANDLE_STMT, stmt, 0, buffer_length),
            (SQL_SUCCESS, STATIC_ROW_COUNT),
            "wide BufferLength {buffer_length} is ignored"
        );
    }
    free_all(env, dbc, stmt);
}

#[test]
fn null_integer_pointer_is_sql_error() {
    let _config = config();
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (stmt_return, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(stmt_return, SQL_SUCCESS);
    assert_eq!(
        set_attribute(stmt, SQL_ATTR_CURSOR_TYPE, SQL_CURSOR_STATIC),
        SQL_SUCCESS
    );
    assert_eq!(exec_direct_query(stmt, STATIC_QUERY), SQL_SUCCESS);

    let mut length: SQLSMALLINT = -7;
    // SAFETY: a null DiagInfoPtr is deliberately passed.
    let ansi = unsafe {
        SQLGetDiagField(
            SQL_HANDLE_STMT,
            stmt,
            0,
            DIAG_CURSOR_ROW_COUNT,
            std::ptr::null_mut(),
            0,
            &mut length,
        )
    };
    assert_eq!(ansi, SQL_ERROR, "ANSI null integer pointer");
    // SAFETY: as above.
    let wide = unsafe {
        SQLGetDiagFieldW(
            SQL_HANDLE_STMT,
            stmt,
            0,
            DIAG_CURSOR_ROW_COUNT,
            std::ptr::null_mut(),
            0,
            &mut length,
        )
    };
    assert_eq!(wide, SQL_ERROR, "wide null integer pointer");
    assert_eq!(length, -7, "a failed call writes no length");

    // The existing header fields keep the same null-pointer rule.
    let mut count: SQLINTEGER = -7;
    // SAFETY: a null DiagInfoPtr is deliberately passed for SQL_DIAG_NUMBER.
    let number = unsafe {
        SQLGetDiagField(
            SQL_HANDLE_STMT,
            stmt,
            0,
            SQL_DIAG_NUMBER,
            std::ptr::null_mut(),
            0,
            &mut length,
        )
    };
    assert_eq!(
        number, SQL_ERROR,
        "SQL_DIAG_NUMBER null pointer is unchanged"
    );
    assert_eq!(count, -7);
    count = 0;
    // SAFETY: the buffer is sized for SQLINTEGER.
    let number_ok = unsafe {
        SQLGetDiagField(
            SQL_HANDLE_STMT,
            stmt,
            0,
            SQL_DIAG_NUMBER,
            std::ptr::addr_of_mut!(count).cast(),
            0,
            &mut length,
        )
    };
    assert_eq!(number_ok, SQL_SUCCESS);
    free_all(env, dbc, stmt);
}

#[test]
fn info_crc_bits_follow_the_static_capability() {
    let config = config();
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);

    let (forward_return, forward) = info_u32(dbc, SQL_FORWARD_ONLY_CURSOR_ATTRIBUTES2);
    assert_eq!(forward_return, SQL_SUCCESS);
    assert_eq!(
        forward & (CA2_CRC_EXACT | CA2_CRC_APPROXIMATE),
        0,
        "forward-only advertises neither CRC bit: {forward:#x}"
    );

    let (static_return, static_attributes) = info_u32(dbc, SQL_STATIC_CURSOR_ATTRIBUTES2);
    assert_eq!(static_return, SQL_SUCCESS);
    assert_eq!(
        static_attributes & CA2_CRC_EXACT,
        CA2_CRC_EXACT,
        "a supported static cursor advertises an exact row count: {static_attributes:#x}"
    );
    assert_eq!(
        static_attributes & CA2_CRC_APPROXIMATE,
        0,
        "the static cursor advertises no approximate count: {static_attributes:#x}"
    );
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");

    // Without sidecar static-cursor support the static mask is zero, so both
    // CRC bits stay clear.
    config.set_mode("no-static-cursor");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    assert_eq!(
        info_u32(dbc, SQL_STATIC_CURSOR_ATTRIBUTES2),
        (SQL_SUCCESS, 0),
        "no static cursor capability means no CRC bits"
    );
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free no-static DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free no-static ENV");
    config.clear_mode();
}
