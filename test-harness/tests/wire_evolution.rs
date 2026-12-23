//! SDK conformance: byte-bounded pages, a non-fatal oversized reply, and
//! multi-record diagnostics.
//!
//! The mock can require the host's page bounds (`MOCK_SIDECAR_REQUIRE_MAX_BYTES`
//! and `MOCK_SIDECAR_REQUIRE_MAX_ROWS`), can answer one reply over the
//! 64 MiB transport bound (`MOCK_SIDECAR_OVERSIZE_REPLY`), and can attach
//! multi-record diagnostics to a warning or error reply
//! (`MOCK_SIDECAR_DIAGNOSTIC_MULTI`, `MOCK_SIDECAR_DIAGNOSTIC_ERROR_WITH_WARNING`).

#![allow(clippy::too_many_lines)]

use flex_odbc_test_harness::*;
use flex_odbc_test_support::EnvGuard;

const NTS: SQLINTEGER = SQL_NTS as SQLINTEGER;

const SQL_C_CHAR: SQLSMALLINT = 1;
const SQL_C_NUMERIC: SQLSMALLINT = 2;
const SQL_DECIMAL: SQLSMALLINT = 3;

const SQL_DIAG_RETURNCODE: SQLSMALLINT = 1;
const SQL_DIAG_NATIVE: SQLSMALLINT = 5;
const SQL_DIAG_CLASS_ORIGIN: SQLSMALLINT = 8;
const SQL_DIAG_COLUMN_NUMBER: SQLSMALLINT = -1247;
const SQL_DIAG_ROW_NUMBER: SQLSMALLINT = -1248;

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

fn execute(stmt: SQLHSTMT, query: &[u8]) -> SQLRETURN {
    let mut text = query.to_vec();
    exec_direct(stmt, Some(text.as_mut_slice()), NTS)
}

/// `SQLGetDiagField` for an integer field; `BufferLength` is ignored.
fn diag_integer<T>(stmt: SQLHSTMT, rec: SQLSMALLINT, identifier: SQLSMALLINT) -> (SQLRETURN, T)
where
    T: Default,
{
    let mut value = T::default();
    let mut length: SQLSMALLINT = 0;
    // SAFETY: the handle is live and the output cell matches the field's type.
    let return_code = unsafe {
        SQLGetDiagField(
            SQL_HANDLE_STMT,
            stmt,
            rec,
            identifier,
            (&mut value as *mut T).cast(),
            0,
            &mut length,
        )
    };
    (return_code, value)
}

/// `SQLGetDiagField` for the character `SQL_DIAG_CLASS_ORIGIN` field.
fn diag_class_origin(stmt: SQLHSTMT, rec: SQLSMALLINT) -> (SQLRETURN, String) {
    let mut buffer = [0u8; 32];
    let mut length: SQLSMALLINT = 0;
    // SAFETY: the buffer is sized for the field and the handle is live.
    let return_code = unsafe {
        SQLGetDiagField(
            SQL_HANDLE_STMT,
            stmt,
            rec,
            SQL_DIAG_CLASS_ORIGIN,
            buffer.as_mut_ptr().cast(),
            buffer.len() as SQLSMALLINT,
            &mut length,
        )
    };
    let text = String::from_utf8_lossy(&buffer[..length.max(0) as usize]).into_owned();
    (return_code, text)
}

fn diag_rec(stmt: SQLHSTMT, rec: SQLSMALLINT) -> (SQLRETURN, String, SQLINTEGER, String) {
    let mut state = [0u8; 6];
    let mut native: SQLINTEGER = 0;
    let mut message = [0u8; 256];
    let mut length: SQLSMALLINT = 0;
    // SAFETY: each buffer is sized for its output and the handle is live.
    let return_code = unsafe {
        SQLGetDiagRec(
            SQL_HANDLE_STMT,
            stmt,
            rec,
            state.as_mut_ptr(),
            &mut native,
            message.as_mut_ptr(),
            message.len() as SQLSMALLINT,
            &mut length,
        )
    };
    let state = String::from_utf8_lossy(&state[..5]).into_owned();
    let message = String::from_utf8_lossy(&message[..length.max(0) as usize]).into_owned();
    (return_code, state, native, message)
}

#[test]
fn page_carrying_requests_carry_the_host_page_bounds() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let required = EnvGuard::new();
    required.set("MOCK_SIDECAR_REQUIRE_MAX_BYTES", "1");
    required.set("MOCK_SIDECAR_REQUIRE_MAX_ROWS", "1000");

    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (allocated, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(allocated, SQL_SUCCESS);
    assert_eq!(
        set_attribute(stmt, SQL_ATTR_ROW_ARRAY_SIZE, 1000),
        SQL_SUCCESS
    );

    // A scan carries max_rows = max(ROW_ARRAY_SIZE, PAGE_SIZE) and 4 MiB.
    assert_eq!(
        execute(
            stmt,
            b"select customer_id from customers order by customer_id\0"
        ),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(fetch(stmt), SQL_SUCCESS);
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);

    // A catalog call carries the same bounds.
    assert_eq!(
        tables(
            stmt,
            FilterArg::null(),
            FilterArg::null(),
            FilterArg::null(),
            FilterArg::null(),
        ),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(fetch(stmt), SQL_SUCCESS);

    assert_eq!(free_handle(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
    assert_eq!(free_handle(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
    assert_eq!(free_handle(SQL_HANDLE_ENV, env), SQL_SUCCESS);
}

#[test]
fn an_oversized_reply_is_a_per_request_failure() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let oversize = EnvGuard::new();
    oversize.set("MOCK_SIDECAR_OVERSIZE_REPLY", "1");

    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (allocated, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(allocated, SQL_SUCCESS);
    assert_eq!(
        execute(
            stmt,
            b"select customer_id from customers order by customer_id\0"
        ),
        SQL_ERROR
    );
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY000", "oversized reply");

    // The session stays usable: a second connection under the same
    // environment executes a query.
    let second = alloc_connect(env);
    connect(second);
    let (allocated, second_stmt) = alloc_handle(SQL_HANDLE_STMT, second);
    assert_eq!(allocated, SQL_SUCCESS);
    assert_eq!(
        execute(second_stmt, b"select 1\0"),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_STMT, second_stmt)
    );

    assert_eq!(free_handle(SQL_HANDLE_STMT, second_stmt), SQL_SUCCESS);
    assert_eq!(free_handle(SQL_HANDLE_DBC, second), SQL_SUCCESS);
    assert_eq!(free_handle(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
    assert_eq!(free_handle(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
    assert_eq!(free_handle(SQL_HANDLE_ENV, env), SQL_SUCCESS);
}

#[test]
fn a_warning_reply_posts_its_diagnostics_in_order() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let multi = EnvGuard::new();
    multi.set("MOCK_SIDECAR_DIAGNOSTIC_MULTI", "1");

    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (allocated, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(allocated, SQL_SUCCESS);
    assert_eq!(
        execute(stmt, b"select 1\0"),
        SQL_SUCCESS_WITH_INFO,
        "{}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );

    let (return_code, count) = get_diag_field(SQL_HANDLE_STMT, stmt);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(count, 3);

    let expected = [
        (
            "01004",
            1,
            2,
            "ISO 9075",
            "[Flex Connect][flex-odbc]String data, right truncated",
        ),
        (
            "01S07",
            2,
            1,
            "ISO 9075",
            "[Flex Connect][flex-odbc]Fractional truncation",
        ),
        (
            "01S02",
            3,
            -1,
            "ISO 9075",
            "[Flex Connect][flex-odbc]Option value changed",
        ),
    ];
    for (index, (state, row, column, origin, message)) in expected.iter().enumerate() {
        let rec = index as SQLSMALLINT + 1;
        let (return_code, actual_state, native, actual_message) = diag_rec(stmt, rec);
        assert_eq!(return_code, SQL_SUCCESS);
        assert_eq!(&actual_state, state);
        assert_eq!(native, 0);
        assert_eq!(&actual_message, message);

        let (return_code, actual_row) = diag_integer::<SQLLEN>(stmt, rec, SQL_DIAG_ROW_NUMBER);
        assert_eq!(return_code, SQL_SUCCESS);
        assert_eq!(actual_row, *row);
        let (return_code, actual_column) =
            diag_integer::<SQLINTEGER>(stmt, rec, SQL_DIAG_COLUMN_NUMBER);
        assert_eq!(return_code, SQL_SUCCESS);
        assert_eq!(actual_column, *column);
        let (return_code, actual_origin) = diag_class_origin(stmt, rec);
        assert_eq!(return_code, SQL_SUCCESS);
        assert_eq!(&actual_origin, origin);
    }

    assert_eq!(free_handle(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
    assert_eq!(free_handle(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
    assert_eq!(free_handle(SQL_HANDLE_ENV, env), SQL_SUCCESS);
}

#[test]
fn an_error_reply_keeps_its_diagnostic_records() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let error_with_warning = EnvGuard::new();
    error_with_warning.set("MOCK_SIDECAR_DIAGNOSTIC_ERROR_WITH_WARNING", "1");

    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (allocated, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(allocated, SQL_SUCCESS);
    assert_eq!(execute(stmt, b"select 1\0"), SQL_ERROR);

    let (return_code, count) = get_diag_field(SQL_HANDLE_STMT, stmt);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(count, 1);
    let (return_code, state, native, message) = diag_rec(stmt, 1);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(state, "01004");
    assert_eq!(native, 42);
    assert_eq!(
        message,
        "[Flex Connect][flex-odbc]warning attached to the failure"
    );
    let (return_code, row) = diag_integer::<SQLLEN>(stmt, 1, SQL_DIAG_ROW_NUMBER);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(row, 4);
    let (return_code, column) = diag_integer::<SQLINTEGER>(stmt, 1, SQL_DIAG_COLUMN_NUMBER);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(column, 3);

    // The operation stays an error: a warning-level record does not downgrade
    // the header return code.
    let (return_code, code) = diag_integer::<SQLRETURN>(stmt, 0, SQL_DIAG_RETURNCODE);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(code, SQL_ERROR);

    // Record 0 and an unknown identifier are SQL_ERROR; past the end is
    // SQL_NO_DATA.
    let (return_code, _) = diag_integer::<SQLINTEGER>(stmt, 0, SQL_DIAG_NATIVE);
    assert_eq!(return_code, SQL_ERROR);
    let (return_code, _) = diag_integer::<SQLINTEGER>(stmt, 1, 9999);
    assert_eq!(return_code, SQL_ERROR);
    let (return_code, _, _, _) = diag_rec(stmt, 2);
    assert_eq!(return_code, SQL_NO_DATA);

    assert_eq!(free_handle(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
    assert_eq!(free_handle(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
    assert_eq!(free_handle(SQL_HANDLE_ENV, env), SQL_SUCCESS);
}

/// `10^38 - 1` (38 nines) as exact decimal text.
const WIDE_DECIMAL_TEXT: &str = "99999999999999999999999999999999999999";
const WIDE_DECIMAL_UNSCALED: i128 = 99_999_999_999_999_999_999_999_999_999_999_999_999;

/// The `SQL_NUMERIC_STRUCT` bytes for `10^38 - 1`: precision 38, scale 0, sign
/// 1, and the 16-byte little-endian magnitude.
fn wide_numeric_struct() -> Vec<u8> {
    let mut bytes = vec![38, 0, 1];
    bytes.extend_from_slice(&WIDE_DECIMAL_UNSCALED.to_le_bytes());
    bytes
}

fn wide_decimal_statement() -> (SQLHENV, SQLHDBC, SQLHSTMT) {
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (allocated, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(allocated, SQL_SUCCESS);
    (env, dbc, stmt)
}

fn free_wide_decimal_statement(env: SQLHENV, dbc: SQLHDBC, stmt: SQLHSTMT) {
    assert_eq!(free_handle(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
    assert_eq!(free_handle(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
    assert_eq!(free_handle(SQL_HANDLE_ENV, env), SQL_SUCCESS);
}

#[test]
fn a_38_digit_decimal_round_trips_as_character_and_numeric() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let (env, dbc, stmt) = wide_decimal_statement();
    let query = b"select wide_decimal from wide_decimals\0";

    // SQL_C_CHAR renders all 38 digits.
    assert_eq!(
        execute(stmt, query),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(fetch(stmt), SQL_SUCCESS);
    let (return_code, text, indicator) = get_data(stmt, 1, SQL_C_CHAR, 64);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(text.as_deref(), Some(WIDE_DECIMAL_TEXT));
    assert_eq!(indicator, Some(38));
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);

    // SQL_C_NUMERIC writes precision 38, scale 0, sign 1, and the exact
    // 16-byte little-endian magnitude.
    assert_eq!(
        execute(stmt, query),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(fetch(stmt), SQL_SUCCESS);
    let (return_code, indicator, bytes) = get_data_bytes(stmt, 1, SQL_C_NUMERIC, 0);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(indicator, 19);
    assert_eq!(bytes, wide_numeric_struct());
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);

    free_wide_decimal_statement(env, dbc, stmt);
}

#[test]
fn a_bound_38_digit_parameter_echoes_through_the_mock() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let query = b"select wide_decimal from wide_decimals where wide_decimal = ?\0";

    // SQL_C_CHAR bound as DECIMAL(38,0).
    let (env, dbc, stmt) = wide_decimal_statement();
    let mut text = WIDE_DECIMAL_TEXT.as_bytes().to_vec();
    let mut indicator: SQLLEN = 38;
    assert_eq!(
        bind_parameter(
            stmt,
            1,
            SQL_PARAM_INPUT,
            SQL_C_CHAR,
            SQL_DECIMAL,
            38,
            0,
            text.as_mut_ptr().cast(),
            38,
            &mut indicator,
        ),
        SQL_SUCCESS
    );
    assert_eq!(
        execute(stmt, query),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(fetch(stmt), SQL_SUCCESS);
    let (return_code, echoed, indicator) = get_data(stmt, 1, SQL_C_CHAR, 64);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(echoed.as_deref(), Some(WIDE_DECIMAL_TEXT));
    assert_eq!(indicator, Some(38));
    free_wide_decimal_statement(env, dbc, stmt);

    // SQL_C_NUMERIC bound as DECIMAL(38,0).
    let (env, dbc, stmt) = wide_decimal_statement();
    let mut numeric = wide_numeric_struct();
    let mut indicator: SQLLEN = 19;
    assert_eq!(
        bind_parameter(
            stmt,
            1,
            SQL_PARAM_INPUT,
            SQL_C_NUMERIC,
            SQL_DECIMAL,
            38,
            0,
            numeric.as_mut_ptr().cast(),
            19,
            &mut indicator,
        ),
        SQL_SUCCESS
    );
    assert_eq!(
        execute(stmt, query),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(fetch(stmt), SQL_SUCCESS);
    let (return_code, echoed, indicator) = get_data(stmt, 1, SQL_C_CHAR, 64);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(echoed.as_deref(), Some(WIDE_DECIMAL_TEXT));
    assert_eq!(indicator, Some(38));
    free_wide_decimal_statement(env, dbc, stmt);
}

#[test]
fn a_38_digit_parameter_without_the_capability_is_22003() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let no_wide = EnvGuard::new();
    no_wide.set("MOCK_SIDECAR_WIDE_DECIMAL", "0");
    let (env, dbc, stmt) = wide_decimal_statement();

    let mut numeric = wide_numeric_struct();
    let mut indicator: SQLLEN = 19;
    assert_eq!(
        bind_parameter(
            stmt,
            1,
            SQL_PARAM_INPUT,
            SQL_C_NUMERIC,
            SQL_DECIMAL,
            38,
            0,
            numeric.as_mut_ptr().cast(),
            19,
            &mut indicator,
        ),
        SQL_SUCCESS
    );
    // The value has no wire form without the capability; the host rejects it
    // instead of truncating to the i64 fallback.
    assert_eq!(
        execute(
            stmt,
            b"select wide_decimal from wide_decimals where wide_decimal = ?\0"
        ),
        SQL_ERROR
    );
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "22003", "no wide-decimal capability");

    free_wide_decimal_statement(env, dbc, stmt);
}

#[test]
fn a_finished_cursor_releases_its_page_and_can_be_reused() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (allocated, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(allocated, SQL_SUCCESS);

    let query = b"select customer_id from customers order by customer_id\0";
    assert_eq!(
        execute(stmt, query),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    let mut rows = 0;
    while fetch(stmt) == SQL_SUCCESS {
        rows += 1;
        assert!(rows <= 6, "the six-row result ends");
    }
    assert_eq!(rows, 6);
    // The finished cursor keeps answering SQL_NO_DATA without a request.
    assert_eq!(fetch(stmt), SQL_NO_DATA);
    assert_eq!(fetch(stmt), SQL_NO_DATA);

    // Closing the exhausted cursor succeeds, and the statement re-executes.
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);
    assert_eq!(
        execute(stmt, query),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(fetch(stmt), SQL_SUCCESS);

    assert_eq!(close_cursor(stmt), SQL_SUCCESS);
    assert_eq!(free_handle(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
    assert_eq!(free_handle(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
    assert_eq!(free_handle(SQL_HANDLE_ENV, env), SQL_SUCCESS);
}
