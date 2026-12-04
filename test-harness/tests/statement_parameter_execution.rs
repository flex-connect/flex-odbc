//! SDK conformance: input parameters sent with `SQLExecDirect` / `SQLExecute`.
//!
//! The host reads the APD at execution, converts each C value to the binding's
//! SQL type, and sends `repeated Parameter` entries with the request (ADR 0004).
//! The mock substitutes each marker with the value's SQL literal, so these
//! tests observe the value end to end: a bound `3` filters the mock's
//! parameterized customer lookup to `Carol`.

use std::ffi::c_void;

use flex_odbc_test_harness::*;

const SQL_C_CHAR: SQLSMALLINT = 1;
const SQL_C_WCHAR: SQLSMALLINT = -8;
const SQL_C_DOUBLE: SQLSMALLINT = 8;
const SQL_TYPE_VARCHAR: SQLSMALLINT = 12;
const SQL_INTEGER: SQLSMALLINT = 4;
const NTS: SQLINTEGER = SQL_NTS as SQLINTEGER;

/// The mock's parameterized lookup shape.
const LOOKUP: &[u8] = b"select name from customers where customer_id = ?\0";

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

/// Allocate a statement on a connected connection.
fn statement() -> SQLHSTMT {
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (return_code, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(return_code, SQL_SUCCESS, "alloc statement");
    stmt
}

fn bind(
    stmt: SQLHSTMT,
    parameter_number: SQLUSMALLINT,
    value_type: SQLSMALLINT,
    parameter_type: SQLSMALLINT,
    value: *mut c_void,
    buffer_length: SQLLEN,
    indicator: &mut SQLLEN,
) -> SQLRETURN {
    bind_parameter(
        stmt,
        parameter_number,
        SQL_PARAM_INPUT,
        value_type,
        parameter_type,
        buffer_length.max(1) as SQLULEN,
        0,
        value,
        buffer_length,
        indicator,
    )
}

/// Fetch the single row and read its first column as text.
fn first_text(stmt: SQLHSTMT) -> String {
    assert_eq!(
        fetch(stmt),
        SQL_SUCCESS,
        "fetch: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    let (return_code, text, _) = get_data(stmt, 1, SQL_C_CHAR, 64);
    assert_eq!(
        return_code,
        SQL_SUCCESS,
        "get_data: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    text.expect("text data")
}

#[test]
fn exec_direct_sends_a_text_binding_converted_to_the_sql_type() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let stmt = statement();

    // SQL_C_CHAR "3" bound as SQL_INTEGER exercises the character-to-integer
    // conversion; the mock substitutes the converted literal into the query.
    let mut text = b"3\0".to_vec();
    let mut indicator: SQLLEN = 1;
    assert_eq!(
        bind(
            stmt,
            1,
            SQL_C_CHAR,
            SQL_INTEGER,
            text.as_mut_ptr().cast(),
            text.len() as SQLLEN,
            &mut indicator,
        ),
        SQL_SUCCESS
    );

    let mut query = LOOKUP.to_vec();
    assert_eq!(
        exec_direct(stmt, Some(query.as_mut_slice()), NTS),
        SQL_SUCCESS,
        "exec_direct: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(num_result_cols(stmt), (SQL_SUCCESS, 1));
    assert_eq!(first_text(stmt), "Carol");
}

#[test]
fn execute_sends_the_current_apd_snapshot_each_time() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let stmt = statement();

    let mut query = LOOKUP.to_vec();
    assert_eq!(
        prepare(stmt, Some(query.as_mut_slice()), NTS),
        SQL_SUCCESS,
        "prepare: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );

    let mut first = b"1\0".to_vec();
    let mut first_indicator: SQLLEN = 1;
    assert_eq!(
        bind(
            stmt,
            1,
            SQL_C_CHAR,
            SQL_INTEGER,
            first.as_mut_ptr().cast(),
            first.len() as SQLLEN,
            &mut first_indicator,
        ),
        SQL_SUCCESS
    );
    assert_eq!(
        execute(stmt),
        SQL_SUCCESS,
        "execute 1: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(first_text(stmt), "Alice");
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);

    // Rebinding between executes changes the value the next execute sends.
    let mut second = b"2\0".to_vec();
    let mut second_indicator: SQLLEN = 1;
    assert_eq!(
        bind(
            stmt,
            1,
            SQL_C_CHAR,
            SQL_INTEGER,
            second.as_mut_ptr().cast(),
            second.len() as SQLLEN,
            &mut second_indicator,
        ),
        SQL_SUCCESS
    );
    assert_eq!(
        execute(stmt),
        SQL_SUCCESS,
        "execute 2: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(first_text(stmt), "Bob");
}

#[test]
fn a_null_parameter_is_sent_as_a_null_cell() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let stmt = statement();

    let mut indicator: SQLLEN = SQL_NULL_DATA;
    assert_eq!(
        bind(
            stmt,
            1,
            SQL_C_CHAR,
            SQL_INTEGER,
            std::ptr::null_mut(),
            0,
            &mut indicator,
        ),
        SQL_SUCCESS
    );

    let mut query = LOOKUP.to_vec();
    assert_eq!(
        exec_direct(stmt, Some(query.as_mut_slice()), NTS),
        SQL_SUCCESS,
        "exec_direct: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    // `customer_id = NULL` matches no row: an empty first page.
    assert_eq!(num_result_cols(stmt), (SQL_SUCCESS, 1));
    assert_eq!(fetch(stmt), SQL_NO_DATA);
    assert_eq!(row_count(stmt), (SQL_SUCCESS, 0));
}

#[test]
fn execute_rejects_deferred_and_unconvertible_parameter_values() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let stmt = statement();

    let mut query = LOOKUP.to_vec();
    assert_eq!(
        prepare(stmt, Some(query.as_mut_slice()), NTS),
        SQL_SUCCESS,
        "prepare: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );

    // Data-at-execution is a valid bind but execution is deferred: the host
    // must fail before sending anything to the sidecar.
    let before = config.reported();
    let mut data_at_exec: SQLLEN = SQL_DATA_AT_EXEC;
    assert_eq!(
        bind(
            stmt,
            1,
            SQL_C_CHAR,
            SQL_INTEGER,
            std::ptr::null_mut(),
            0,
            &mut data_at_exec,
        ),
        SQL_SUCCESS
    );
    assert_eq!(execute(stmt), SQL_ERROR);
    expect_sqlstate(
        SQL_HANDLE_STMT,
        stmt,
        "HYC00",
        "data-at-execution parameter",
    );
    assert_eq!(
        config.reported(),
        before,
        "a deferred parameter must not reach the sidecar"
    );

    // An approximate value truncates fractional digits to an integer target.
    let mut double = 3.0f64;
    let mut double_indicator: SQLLEN = 0;
    assert_eq!(
        bind(
            stmt,
            1,
            SQL_C_DOUBLE,
            SQL_INTEGER,
            (&mut double as *mut f64).cast(),
            std::mem::size_of::<f64>() as SQLLEN,
            &mut double_indicator,
        ),
        SQL_SUCCESS
    );
    assert_eq!(
        execute(stmt),
        SQL_SUCCESS,
        "double to integer: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);

    // Text that is not a number is 22018; a number outside the integer range
    // loses whole digits and is 22001.
    let mut word = b"x\0".to_vec();
    let mut word_indicator: SQLLEN = 1;
    assert_eq!(
        bind(
            stmt,
            1,
            SQL_C_CHAR,
            SQL_INTEGER,
            word.as_mut_ptr().cast(),
            word.len() as SQLLEN,
            &mut word_indicator,
        ),
        SQL_SUCCESS
    );
    assert_eq!(execute(stmt), SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "22018", "invalid integer text");

    let mut huge = b"9999999999\0".to_vec();
    let mut huge_indicator: SQLLEN = 10;
    assert_eq!(
        bind(
            stmt,
            1,
            SQL_C_CHAR,
            SQL_INTEGER,
            huge.as_mut_ptr().cast(),
            huge.len() as SQLLEN,
            &mut huge_indicator,
        ),
        SQL_SUCCESS
    );
    assert_eq!(execute(stmt), SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "22001", "integer whole-digit loss");

    // A wide (SQL_C_WCHAR) binding follows the same path.
    let mut wide: Vec<u8> = "4".encode_utf16().flat_map(u16::to_le_bytes).collect();
    let mut wide_indicator: SQLLEN = 2;
    assert_eq!(
        bind(
            stmt,
            1,
            SQL_C_WCHAR,
            SQL_INTEGER,
            wide.as_mut_ptr().cast(),
            wide.len() as SQLLEN,
            &mut wide_indicator,
        ),
        SQL_SUCCESS
    );
    assert_eq!(
        execute(stmt),
        SQL_SUCCESS,
        "wide execute: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(first_text(stmt), "Dan");
}

#[test]
fn the_mock_rejects_a_marker_count_mismatch() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let stmt = statement();

    let mut one = b"1\0".to_vec();
    let mut indicator: SQLLEN = 1;
    assert_eq!(
        bind(
            stmt,
            1,
            SQL_C_CHAR,
            SQL_TYPE_VARCHAR,
            one.as_mut_ptr().cast(),
            one.len() as SQLLEN,
            &mut indicator,
        ),
        SQL_SUCCESS
    );

    let mut query = b"select * from customers where name = ? and id = ?\0".to_vec();
    assert_eq!(
        exec_direct(stmt, Some(query.as_mut_slice()), NTS),
        SQL_ERROR
    );
    expect_sqlstate(
        SQL_HANDLE_STMT,
        stmt,
        "07002",
        "one binding for two markers",
    );

    // Clearing the APD sends no parameters, which the two-marker query rejects
    // the same way.
    assert_eq!(free_stmt(stmt, SQL_RESET_PARAMS), SQL_SUCCESS);
    let mut query = b"select * from customers where name = ? and id = ?\0".to_vec();
    assert_eq!(
        exec_direct(stmt, Some(query.as_mut_slice()), NTS),
        SQL_ERROR
    );
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "07002", "reset parameters");
}
