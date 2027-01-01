// Integration-test helpers run only under `cargo test`; clippy's test
// allowances do not cover helper functions outside `#[test]`.
#![allow(clippy::expect_used)]
#![allow(clippy::too_many_lines)]

//! SDK conformance: input parameters sent with `SQLExecDirect` / `SQLExecute`.
//!
//! The host reads the APD at execution, converts each C value to the binding's
//! SQL type, and sends `repeated Parameter` entries with the request (ADR 0004 decision 3).
//! The mock substitutes each marker with the value's SQL literal, so these
//! tests observe the value end to end: a bound `3` filters the mock's
//! parameterized customer lookup to `Carol`.

use std::ffi::c_void;

use flex_odbc_test_harness::*;

const SQL_C_CHAR: SQLSMALLINT = 1;
const SQL_C_WCHAR: SQLSMALLINT = -8;
const SQL_C_DOUBLE: SQLSMALLINT = 8;
const SQL_C_SLONG: SQLSMALLINT = -16;
const SQL_C_NUMERIC: SQLSMALLINT = 2;
const SQL_C_DEFAULT: SQLSMALLINT = 99;
const SQL_C_BINARY: SQLSMALLINT = -2;
const SQL_C_GUID: SQLSMALLINT = -11;
const SQL_C_INTERVAL_YEAR: SQLSMALLINT = 101;
const SQL_VARBINARY: SQLSMALLINT = -3;
const SQL_C_TYPE_DATE: SQLSMALLINT = 91;
const SQL_C_TYPE_TIMESTAMP: SQLSMALLINT = 93;
const SQL_TYPE_VARCHAR: SQLSMALLINT = 12;
const SQL_TYPE_DATE: SQLSMALLINT = 91;
const SQL_TYPE_TIMESTAMP: SQLSMALLINT = 93;
const SQL_INTEGER: SQLSMALLINT = 4;
const NTS: SQLINTEGER = SQL_NTS as SQLINTEGER;

/// The mock's parameterized lookup shape.
const LOOKUP: &[u8] = b"select name from customers where customer_id = ?\0";

/// The modeled echo-procedure setup DDL.
const CREATE_ECHO_PROCEDURE: &[u8] = b"create procedure dbo.usp_parameter_echo @in int, @out int output as begin set nocount on; set @out = @in + 1; end\0";
const DROP_ECHO_PROCEDURE: &[u8] = b"drop procedure dbo.usp_parameter_echo\0";
const CALL_ECHO_PROCEDURE: &[u8] = b"{call usp_parameter_echo(?, ?)}\0";

/// The ODBC `DATE_STRUCT` layout (`um/sqltypes.h`): 6 bytes.
#[repr(C)]
#[derive(Clone, Copy)]
struct DateStruct {
    year: i16,
    month: u16,
    day: u16,
}

/// The ODBC `TIMESTAMP_STRUCT` layout (`um/sqltypes.h`): 16 bytes.
#[repr(C)]
#[derive(Clone, Copy)]
struct TimestampStruct {
    year: i16,
    month: u16,
    day: u16,
    hour: u16,
    minute: u16,
    second: u16,
    fraction: u32,
}

const _: () = {
    assert!(std::mem::size_of::<DateStruct>() == 6);
    assert!(std::mem::size_of::<TimestampStruct>() == 16);
};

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

/// `SQLParamData` with a caller-supplied `ValuePtrPtr`.
fn raw_param_data(stmt: SQLHSTMT, value: *mut SQLPOINTER) -> SQLRETURN {
    // SAFETY: the statement handle is live and the output cell is either null
    // (an intentional HY009) or writable.
    unsafe { SQLParamData(stmt, value) }
}

/// Bind one output-capable parameter (`SQL_PARAM_INPUT_OUTPUT` or
/// `SQL_PARAM_OUTPUT`) with a raw value buffer and indicator.
#[allow(clippy::too_many_arguments)]
fn bind_output(
    stmt: SQLHSTMT,
    parameter_number: SQLUSMALLINT,
    kind: SQLSMALLINT,
    value_type: SQLSMALLINT,
    parameter_type: SQLSMALLINT,
    column_size: SQLULEN,
    value: *mut c_void,
    buffer_length: SQLLEN,
    indicator: *mut SQLLEN,
) -> SQLRETURN {
    bind_parameter(
        stmt,
        parameter_number,
        kind,
        value_type,
        parameter_type,
        column_size,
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

    // Data-at-execution is a valid bind: execution enters SQL_NEED_DATA
    // without sending a request, and the assembled value executes on the
    // final SQLParamData.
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
    assert_eq!(execute(stmt), SQL_NEED_DATA);
    assert_eq!(
        config.reported(),
        before,
        "a data-at-execution parameter must not reach the sidecar before its value"
    );
    let (return_code, _token) = param_data(stmt);
    assert_eq!(return_code, SQL_NEED_DATA);
    let chunk = b"3".to_vec();
    assert_eq!(put_data(stmt, Some(&chunk), 1), SQL_SUCCESS);
    let (return_code, _token) = param_data(stmt);
    assert_eq!(
        return_code,
        SQL_SUCCESS,
        "assembled data-at-execution value: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);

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
fn param_data_null_value_ptr_is_hy009_during_data_at_execution() {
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
    let before = config.reported();
    assert_eq!(execute(stmt), SQL_NEED_DATA);
    assert_eq!(
        config.reported(),
        before,
        "a data-at-execution parameter must not reach the sidecar before its value"
    );

    // A null ValuePtrPtr during the parameter data-at-execution phase is HY009,
    // sends no request, and leaves the phase active.
    assert_eq!(raw_param_data(stmt, std::ptr::null_mut()), SQL_ERROR);
    expect_sqlstate(
        SQL_HANDLE_STMT,
        stmt,
        "HY009",
        "SQLParamData with a null ValuePtrPtr during parameter DAE",
    );
    assert_eq!(
        config.reported(),
        before,
        "a rejected SQLParamData must not reach the sidecar"
    );

    // The phase recovers: the token (the bound null ParameterValuePtr) is
    // reported, a chunk completes the value, and the final call executes.
    let (return_code, token) = param_data(stmt);
    assert_eq!(return_code, SQL_NEED_DATA);
    assert_eq!(token, 0, "the bound ParameterValuePtr is the null token");
    let chunk = b"3".to_vec();
    assert_eq!(put_data(stmt, Some(&chunk), 1), SQL_SUCCESS);
    let (return_code, _token) = param_data(stmt);
    assert_eq!(
        return_code,
        SQL_SUCCESS,
        "assembled data-at-execution value: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);
}

#[test]
fn the_mock_rejects_a_marker_count_mismatch() {
    // Fewer bound parameters than markers is now host-local `07002` before any
    // round trip; the mock's own `07002` remains reachable for the ordering and
    // greater-than cases and the array per-parameter-number mismatch.
    let config = SidecarConfig::new(std::path::Path::new(env!(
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

    let before = config.reported();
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
    assert_eq!(
        config.reported(),
        before,
        "the host-local 07002 check must send no request"
    );

    // Clearing the APD sends no parameters, which the two-marker query rejects
    // the same way.
    assert_eq!(free_stmt(stmt, SQL_RESET_PARAMS), SQL_SUCCESS);
    let before = config.reported();
    let mut query = b"select * from customers where name = ? and id = ?\0".to_vec();
    assert_eq!(
        exec_direct(stmt, Some(query.as_mut_slice()), NTS),
        SQL_ERROR
    );
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "07002", "reset parameters");
    assert_eq!(
        config.reported(),
        before,
        "the host-local 07002 check must send no request after reset"
    );
}

#[test]
fn host_local_07002_rejects_fewer_bindings_on_exec_direct_without_a_request() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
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
            SQL_INTEGER,
            one.as_mut_ptr().cast(),
            one.len() as SQLLEN,
            &mut indicator,
        ),
        SQL_SUCCESS
    );

    // ANSI SQLExecDirect: two markers, one binding.
    let before = config.reported();
    let mut query = b"select * from customers where name = ? and id = ?\0".to_vec();
    assert_eq!(
        exec_direct(stmt, Some(query.as_mut_slice()), NTS),
        SQL_ERROR
    );
    expect_sqlstate(
        SQL_HANDLE_STMT,
        stmt,
        "07002",
        "fewer bindings than markers",
    );
    assert_eq!(
        config.reported(),
        before,
        "the host-local 07002 check must send no exec_direct request"
    );
    // The failed call installs no executed state.
    assert_eq!(num_result_cols(stmt).0, SQL_ERROR);
    expect_sqlstate(
        SQL_HANDLE_STMT,
        stmt,
        "HY010",
        "no executed state after 07002",
    );
    assert_eq!(row_count(stmt).0, SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY010", "no row count after 07002");

    // SQLExecDirectW follows the same host-local path.
    let wide: Vec<u16> = "select * from customers where name = ? and id = ?"
        .encode_utf16()
        .collect();
    let before = config.reported();
    assert_eq!(exec_direct_w(stmt, &wide, NTS), SQL_ERROR);
    expect_sqlstate(
        SQL_HANDLE_STMT,
        stmt,
        "07002",
        "wide fewer bindings than markers",
    );
    assert_eq!(
        config.reported(),
        before,
        "the host-local 07002 check must send no wide exec_direct request"
    );
}

#[test]
fn host_local_07002_rejects_fewer_bindings_on_execute_without_a_request() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let stmt = statement();

    let mut query = b"select name from customers where customer_id = ? and name = ?\0".to_vec();
    assert_eq!(
        prepare(stmt, Some(query.as_mut_slice()), NTS),
        SQL_SUCCESS,
        "prepare: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );

    let mut one = b"1\0".to_vec();
    let mut indicator: SQLLEN = 1;
    assert_eq!(
        bind(
            stmt,
            1,
            SQL_C_CHAR,
            SQL_INTEGER,
            one.as_mut_ptr().cast(),
            one.len() as SQLLEN,
            &mut indicator,
        ),
        SQL_SUCCESS
    );

    let before = config.reported();
    assert_eq!(execute(stmt), SQL_ERROR);
    expect_sqlstate(
        SQL_HANDLE_STMT,
        stmt,
        "07002",
        "prepared fewer bindings than markers",
    );
    assert_eq!(
        config.reported(),
        before,
        "the host-local 07002 check must send no execute request"
    );
    // The prepared state is unchanged: the marker count and prepared IRD are
    // still available, and no executed state was installed.
    assert_eq!(num_params(stmt), (SQL_SUCCESS, 2));
    assert_eq!(
        num_result_cols(stmt).0,
        SQL_SUCCESS,
        "the prepared state is retained after 07002"
    );
    assert_eq!(row_count(stmt).0, SQL_ERROR);
    expect_sqlstate(
        SQL_HANDLE_STMT,
        stmt,
        "HY010",
        "no executed state after 07002",
    );

    // Binding the second parameter lets the execute proceed.
    let mut two = b"Carol\0".to_vec();
    let mut two_indicator: SQLLEN = 5;
    assert_eq!(
        bind(
            stmt,
            2,
            SQL_C_CHAR,
            SQL_TYPE_VARCHAR,
            two.as_mut_ptr().cast(),
            two.len() as SQLLEN,
            &mut two_indicator,
        ),
        SQL_SUCCESS
    );
    assert_eq!(
        execute(stmt),
        SQL_SUCCESS,
        "execute after binding: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
}

#[test]
fn a_data_at_execution_binding_counts_as_bound_for_07002() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));

    // One marker and one data-at-execution binding: SQL_NEED_DATA.
    let stmt = statement();
    let mut query = LOOKUP.to_vec();
    assert_eq!(
        prepare(stmt, Some(query.as_mut_slice()), NTS),
        SQL_SUCCESS,
        "prepare: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    let mut dae: SQLLEN = SQL_DATA_AT_EXEC;
    assert_eq!(
        bind_parameter(
            stmt,
            1,
            SQL_PARAM_INPUT,
            SQL_C_CHAR,
            SQL_INTEGER,
            10,
            0,
            std::ptr::null_mut(),
            0,
            &mut dae,
        ),
        SQL_SUCCESS,
        "bind data-at-execution: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    let before = config.reported();
    assert_eq!(execute(stmt), SQL_NEED_DATA);
    assert_eq!(
        config.reported(),
        before,
        "a data-at-execution binding must not send a request before its value"
    );
    let (return_code, _token) = param_data(stmt);
    assert_eq!(return_code, SQL_NEED_DATA);
    let chunk = b"3".to_vec();
    assert_eq!(put_data(stmt, Some(&chunk), 1), SQL_SUCCESS);
    let (return_code, _token) = param_data(stmt);
    assert_eq!(
        return_code,
        SQL_SUCCESS,
        "assembled data-at-execution execute: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );

    // Two markers and one data-at-execution binding: 07002 before the DAE
    // sequence starts.
    let stmt2 = statement();
    let mut query = b"select name from customers where customer_id = ? and name = ?\0".to_vec();
    assert_eq!(
        prepare(stmt2, Some(query.as_mut_slice()), NTS),
        SQL_SUCCESS,
        "prepare two markers: {}",
        diagnostics(SQL_HANDLE_STMT, stmt2)
    );
    let mut dae2: SQLLEN = SQL_DATA_AT_EXEC;
    assert_eq!(
        bind_parameter(
            stmt2,
            1,
            SQL_PARAM_INPUT,
            SQL_C_CHAR,
            SQL_TYPE_VARCHAR,
            20,
            0,
            std::ptr::null_mut(),
            0,
            &mut dae2,
        ),
        SQL_SUCCESS,
        "bind data-at-execution: {}",
        diagnostics(SQL_HANDLE_STMT, stmt2)
    );
    let before = config.reported();
    assert_eq!(execute(stmt2), SQL_ERROR);
    expect_sqlstate(
        SQL_HANDLE_STMT,
        stmt2,
        "07002",
        "two markers with one data-at-execution binding",
    );
    assert_eq!(
        config.reported(),
        before,
        "the host-local 07002 check must send no execute request"
    );
    let (return_code, _token) = param_data(stmt2);
    assert_eq!(return_code, SQL_ERROR);
    expect_sqlstate(
        SQL_HANDLE_STMT,
        stmt2,
        "HY010",
        "no data-at-execution sequence was started",
    );
}

#[test]
fn a_question_mark_in_a_literal_or_comment_is_not_a_marker_for_07002() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let stmt = statement();

    for (label, query) in [
        (
            "string literal",
            b"select '?' as literal_marker\0".as_slice(),
        ),
        ("block comment", b"select 1 /* ? */\0".as_slice()),
        ("line comment", b"select 1 -- ?\n\0".as_slice()),
        ("quoted identifier", b"select 1 as \"?\"\0".as_slice()),
    ] {
        let mut text = query.to_vec();
        let before = config.reported();
        assert_eq!(
            exec_direct(stmt, Some(text.as_mut_slice()), NTS),
            SQL_SUCCESS,
            "{label}: {}",
            diagnostics(SQL_HANDLE_STMT, stmt)
        );
        assert_ne!(
            config.reported(),
            before,
            "{label}: the execute must reach the sidecar"
        );
        assert_eq!(
            close_cursor(stmt),
            SQL_SUCCESS,
            "{label}: close cursor after execute"
        );
    }

    // Brackets are ordinary text under the dialect-neutral profile, so `[?]`
    // contains one marker and no bindings is 07002 before any request.
    let before = config.reported();
    let mut bracketed = b"select 1 as [?]\0".to_vec();
    assert_eq!(
        exec_direct(stmt, Some(bracketed.as_mut_slice()), NTS),
        SQL_ERROR,
        "bracketed marker: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    expect_sqlstate(
        SQL_HANDLE_STMT,
        stmt,
        "07002",
        "bracketed marker is an unbound parameter",
    );
    assert_eq!(
        config.reported(),
        before,
        "the 07002 bracket check must send no request"
    );

    // A prepared statement follows the same scan on SQLExecute.
    let stmt2 = statement();
    let mut query = b"select name from customers where name = '?' -- ?\n\0".to_vec();
    assert_eq!(
        prepare(stmt2, Some(query.as_mut_slice()), NTS),
        SQL_SUCCESS,
        "prepare literal and comment markers: {}",
        diagnostics(SQL_HANDLE_STMT, stmt2)
    );
    assert_eq!(
        execute(stmt2),
        SQL_SUCCESS,
        "prepared literal and comment markers: {}",
        diagnostics(SQL_HANDLE_STMT, stmt2)
    );
}

#[test]
fn output_only_bindings_still_succeed_under_the_host_local_07002_rule() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let stmt = statement();

    // A marker-free query with an output-only binding still succeeds: the
    // reference's `07002` greater-than clause excludes `SQL_PARAM_OUTPUT`.
    let mut query = b"select name from customers order by customer_id\0".to_vec();
    assert_eq!(
        prepare(stmt, Some(query.as_mut_slice()), NTS),
        SQL_SUCCESS,
        "prepare marker-free query: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    let mut output = [0u8; 32];
    let mut indicator: SQLLEN = -1;
    assert_eq!(
        bind_output(
            stmt,
            1,
            SQL_PARAM_OUTPUT,
            SQL_C_CHAR,
            SQL_TYPE_VARCHAR,
            20,
            output.as_mut_ptr().cast(),
            output.len() as SQLLEN,
            &mut indicator,
        ),
        SQL_SUCCESS,
        "bind output: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(
        execute(stmt),
        SQL_SUCCESS,
        "marker-free output execute: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(&output[..8], b"output-1");
    assert_eq!(indicator, 8);
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);

    // An output-only binding occupies a marker position in the echo procedure.
    let mut create = CREATE_ECHO_PROCEDURE.to_vec();
    assert_eq!(
        exec_direct(stmt, Some(create.as_mut_slice()), NTS),
        SQL_SUCCESS,
        "create procedure: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    let mut input: i32 = 3;
    let mut input_indicator: SQLLEN = 4;
    assert_eq!(
        bind(
            stmt,
            1,
            SQL_C_SLONG,
            SQL_INTEGER,
            (&mut input as *mut i32).cast(),
            4,
            &mut input_indicator,
        ),
        SQL_SUCCESS,
        "bind input: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    let mut out_value: i32 = 0;
    let mut out_indicator: SQLLEN = 4;
    assert_eq!(
        bind_output(
            stmt,
            2,
            SQL_PARAM_OUTPUT,
            SQL_C_SLONG,
            SQL_INTEGER,
            10,
            (&mut out_value as *mut i32).cast(),
            4,
            &mut out_indicator,
        ),
        SQL_SUCCESS,
        "bind output: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    let mut call = CALL_ECHO_PROCEDURE.to_vec();
    assert_eq!(
        exec_direct(stmt, Some(call.as_mut_slice()), NTS),
        SQL_SUCCESS,
        "echo procedure execute: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(out_value, 4, "output parameter 2 is input 3 + 1");
    assert_eq!(out_indicator, 4);
}

// The output write-back half. The mock and the samples return one
// `OutputParameter` per output-capable binding after a successful reply; the
// deterministic values are: a character SQL type -> `output-<n>`, an exact
// integer SQL type -> `40 + n`, and, when the statement text contains the
// `OUTPUT_NULL` token, a NULL cell for every output-capable parameter. An
// output-only (`SQL_PARAM_OUTPUT`) binding supplies no input value and is
// excluded from marker substitution and the marker-count check.

#[test]
fn exec_direct_writes_back_a_character_output_parameter() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let stmt = statement();

    let mut output = [0u8; 32];
    let mut indicator: SQLLEN = -1;
    assert_eq!(
        bind_output(
            stmt,
            1,
            SQL_PARAM_OUTPUT,
            SQL_C_CHAR,
            SQL_TYPE_VARCHAR,
            20,
            output.as_mut_ptr().cast(),
            output.len() as SQLLEN,
            &mut indicator,
        ),
        SQL_SUCCESS,
        "bind output: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );

    let mut query = b"select name from customers order by customer_id\0".to_vec();
    assert_eq!(
        exec_direct(stmt, Some(query.as_mut_slice()), NTS),
        SQL_SUCCESS,
        "exec_direct: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );

    // Parameter 1's character output is `output-1`; the indicator is the
    // converted byte length without the terminator.
    assert_eq!(&output[..8], b"output-1");
    assert_eq!(output[8], 0);
    assert_eq!(indicator, 8);
}

#[test]
fn output_parameter_null_writes_sql_null_data_and_leaves_the_buffer_untouched() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let stmt = statement();

    let mut output = [0xAAu8; 16];
    let mut indicator: SQLLEN = 0;
    assert_eq!(
        bind_output(
            stmt,
            1,
            SQL_PARAM_OUTPUT,
            SQL_C_CHAR,
            SQL_TYPE_VARCHAR,
            20,
            output.as_mut_ptr().cast(),
            output.len() as SQLLEN,
            &mut indicator,
        ),
        SQL_SUCCESS,
        "bind output: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );

    // The `OUTPUT_NULL` token makes the sidecar return a NULL cell.
    let mut query = b"select name from customers order by customer_id OUTPUT_NULL\0".to_vec();
    assert_eq!(
        exec_direct(stmt, Some(query.as_mut_slice()), NTS),
        SQL_SUCCESS,
        "exec_direct: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );

    assert_eq!(indicator, SQL_NULL_DATA);
    assert_eq!(
        output, [0xAAu8; 16],
        "a NULL output leaves the buffer untouched"
    );
}

#[test]
fn output_parameter_null_with_a_null_indicator_is_22002() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let stmt = statement();

    // A non-null value with a null indicator binds; a NULL returned cell then
    // has no indicator buffer to receive SQL_NULL_DATA.
    let mut output = [0xAAu8; 16];
    assert_eq!(
        bind_output(
            stmt,
            1,
            SQL_PARAM_OUTPUT,
            SQL_C_CHAR,
            SQL_TYPE_VARCHAR,
            20,
            output.as_mut_ptr().cast(),
            output.len() as SQLLEN,
            std::ptr::null_mut(),
        ),
        SQL_SUCCESS,
        "bind output with a null indicator: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );

    let mut query = b"select name from customers order by customer_id OUTPUT_NULL\0".to_vec();
    assert_eq!(
        exec_direct(stmt, Some(query.as_mut_slice()), NTS),
        SQL_ERROR
    );
    expect_sqlstate(
        SQL_HANDLE_STMT,
        stmt,
        "22002",
        "NULL output with a null indicator",
    );
    assert_eq!(
        output, [0xAAu8; 16],
        "22002 writes nothing to the output buffer"
    );
}

#[test]
fn input_output_parameter_null_with_a_null_indicator_is_22002() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let stmt = statement();

    // The input value 3 is read to its NUL terminator; the null indicator then
    // has nowhere to receive the NULL output.
    let mut output = [0u8; 16];
    output[0] = b'3';
    let expected = output;
    assert_eq!(
        bind_output(
            stmt,
            1,
            SQL_PARAM_INPUT_OUTPUT,
            SQL_C_CHAR,
            SQL_TYPE_VARCHAR,
            20,
            output.as_mut_ptr().cast(),
            output.len() as SQLLEN,
            std::ptr::null_mut(),
        ),
        SQL_SUCCESS,
        "bind input/output with a null indicator: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );

    let mut query = b"select name from customers where customer_id = ? OUTPUT_NULL\0".to_vec();
    assert_eq!(
        exec_direct(stmt, Some(query.as_mut_slice()), NTS),
        SQL_ERROR
    );
    expect_sqlstate(
        SQL_HANDLE_STMT,
        stmt,
        "22002",
        "NULL input/output with a null indicator",
    );
    assert_eq!(
        output, expected,
        "22002 writes nothing to the input/output buffer"
    );
}

#[test]
fn output_parameter_value_with_a_null_indicator_writes_the_value() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let stmt = statement();

    // A non-NULL returned value still writes the data buffer and succeeds when
    // the indicator is null: 22002 is only for NULL data.
    let mut output = [0u8; 16];
    assert_eq!(
        bind_output(
            stmt,
            1,
            SQL_PARAM_OUTPUT,
            SQL_C_CHAR,
            SQL_TYPE_VARCHAR,
            20,
            output.as_mut_ptr().cast(),
            output.len() as SQLLEN,
            std::ptr::null_mut(),
        ),
        SQL_SUCCESS,
        "bind output with a null indicator: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );

    let mut query = b"select name from customers order by customer_id\0".to_vec();
    assert_eq!(
        exec_direct(stmt, Some(query.as_mut_slice()), NTS),
        SQL_SUCCESS,
        "exec_direct: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(&output[..8], b"output-1");
    assert_eq!(output[8], 0);
}

#[test]
fn output_parameter_absent_record_with_a_null_indicator_is_22002() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let stmt = statement();

    // SQL_TYPE_DATE is a valid output SQL type the mock does not model, so it
    // omits the record; the binding has no indicator to report the NULL.
    let mut output = [0xAAu8; 16];
    assert_eq!(
        bind_output(
            stmt,
            1,
            SQL_PARAM_OUTPUT,
            SQL_C_CHAR,
            SQL_TYPE_DATE,
            20,
            output.as_mut_ptr().cast(),
            output.len() as SQLLEN,
            std::ptr::null_mut(),
        ),
        SQL_SUCCESS,
        "bind output with a null indicator: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );

    let mut query = b"select name from customers order by customer_id\0".to_vec();
    assert_eq!(
        exec_direct(stmt, Some(query.as_mut_slice()), NTS),
        SQL_ERROR
    );
    expect_sqlstate(
        SQL_HANDLE_STMT,
        stmt,
        "22002",
        "absent output record with a null indicator",
    );
    assert_eq!(
        output, [0xAAu8; 16],
        "22002 writes nothing to the output buffer"
    );
}

#[test]
fn output_character_truncation_is_01004_with_the_untruncated_indicator() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let stmt = statement();

    // A four-byte buffer keeps three characters plus the terminator; the
    // indicator still reports the untruncated converted length (8).
    let mut output = [0u8; 4];
    let mut indicator: SQLLEN = -1;
    assert_eq!(
        bind_output(
            stmt,
            1,
            SQL_PARAM_OUTPUT,
            SQL_C_CHAR,
            SQL_TYPE_VARCHAR,
            20,
            output.as_mut_ptr().cast(),
            output.len() as SQLLEN,
            &mut indicator,
        ),
        SQL_SUCCESS,
        "bind output: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );

    let mut query = b"select name from customers order by customer_id\0".to_vec();
    assert_eq!(
        exec_direct(stmt, Some(query.as_mut_slice()), NTS),
        SQL_SUCCESS_WITH_INFO,
        "exec_direct: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "01004", "output truncation");

    assert_eq!(&output[..3], b"out");
    assert_eq!(output[3], 0);
    assert_eq!(indicator, 8);
}

#[test]
fn output_binary_truncation_is_01004_with_the_untruncated_indicator() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let stmt = statement();

    // The mock returns binary 0x0102 for SQL_VARBINARY. A one-byte buffer
    // copies 0x01, leaves the rest untouched, warns 01004, and reports the
    // untruncated length (2) in the indicator.
    let mut output = [0xAAu8; 2];
    let mut indicator: SQLLEN = -1;
    assert_eq!(
        bind_output(
            stmt,
            1,
            SQL_PARAM_OUTPUT,
            SQL_C_BINARY,
            SQL_VARBINARY,
            16,
            output.as_mut_ptr().cast(),
            1,
            &mut indicator,
        ),
        SQL_SUCCESS,
        "bind output: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );

    let mut query = b"select name from customers order by customer_id\0".to_vec();
    assert_eq!(
        exec_direct(stmt, Some(query.as_mut_slice()), NTS),
        SQL_SUCCESS_WITH_INFO,
        "exec_direct: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "01004", "binary output truncation");
    assert_eq!(output, [0x01, 0xAA]);
    assert_eq!(indicator, 2);
}

#[test]
fn output_parameter_conversion_failure_reports_the_conversion_sqlstate() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let stmt = statement();

    // The write-back gate defers to `to_c::convert`: SQL_C_GUID on a
    // non-GUID SQL type is undefined (07006) and writes nothing.
    let mut output = [0xAAu8; 16];
    let mut indicator: SQLLEN = 0;
    assert_eq!(
        bind_output(
            stmt,
            1,
            SQL_PARAM_OUTPUT,
            SQL_C_GUID,
            SQL_INTEGER,
            10,
            output.as_mut_ptr().cast(),
            16,
            &mut indicator,
        ),
        SQL_SUCCESS,
        "bind output: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    let mut query = b"select name from customers order by customer_id\0".to_vec();
    assert_eq!(
        exec_direct(stmt, Some(query.as_mut_slice()), NTS),
        SQL_ERROR
    );
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "07006", "undefined output C target");
    assert_eq!(output, [0xAAu8; 16], "07006 writes nothing");

    // Exact numeric to a single-field interval C target is defined but
    // deferred (D3): HYC00 and nothing written.
    let mut interval = [0xBBu8; 28];
    let mut indicator: SQLLEN = 0;
    assert_eq!(
        bind_output(
            stmt,
            1,
            SQL_PARAM_OUTPUT,
            SQL_C_INTERVAL_YEAR,
            SQL_INTEGER,
            10,
            interval.as_mut_ptr().cast(),
            28,
            &mut indicator,
        ),
        SQL_SUCCESS,
        "bind interval output: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(
        exec_direct(stmt, Some(query.as_mut_slice()), NTS),
        SQL_ERROR
    );
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HYC00", "deferred output C target");
    assert_eq!(interval, [0xBBu8; 28], "HYC00 writes nothing");
}

#[test]
fn output_parameter_write_back_converts_binary_numeric_and_default() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let stmt = statement();
    let mut query = b"select name from customers order by customer_id\0".to_vec();

    // SQL_C_BINARY target: the mock returns binary 0x0102 for SQL_VARBINARY.
    let mut binary = [0u8; 16];
    let mut indicator: SQLLEN = 0;
    assert_eq!(
        bind_output(
            stmt,
            1,
            SQL_PARAM_OUTPUT,
            SQL_C_BINARY,
            SQL_VARBINARY,
            16,
            binary.as_mut_ptr().cast(),
            16,
            &mut indicator,
        ),
        SQL_SUCCESS,
        "bind binary output: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(
        exec_direct(stmt, Some(query.as_mut_slice()), NTS),
        SQL_SUCCESS,
        "binary output: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(&binary[..2], &[0x01, 0x02]);
    assert_eq!(indicator, 2);

    // SQL_C_NUMERIC target: the mock returns integer 41, written as a
    // 19-byte SQL_NUMERIC_STRUCT (default precision 38, scale 0, positive,
    // magnitude 41).
    let mut numeric = [0u8; 19];
    let mut indicator: SQLLEN = 0;
    assert_eq!(
        bind_output(
            stmt,
            1,
            SQL_PARAM_OUTPUT,
            SQL_C_NUMERIC,
            SQL_INTEGER,
            10,
            numeric.as_mut_ptr().cast(),
            19,
            &mut indicator,
        ),
        SQL_SUCCESS,
        "bind numeric output: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(
        exec_direct(stmt, Some(query.as_mut_slice()), NTS),
        SQL_SUCCESS,
        "numeric output: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(&numeric[..4], &[38, 0, 1, 41]);
    assert_eq!(indicator, 19);

    // SQL_C_DEFAULT resolves to the bound SQL type's default C type:
    // SQL_C_SLONG for SQL_INTEGER and SQL_C_CHAR for SQL_VARCHAR.
    let mut integer: i32 = 0;
    let mut indicator: SQLLEN = 0;
    assert_eq!(
        bind_output(
            stmt,
            1,
            SQL_PARAM_OUTPUT,
            SQL_C_DEFAULT,
            SQL_INTEGER,
            10,
            std::ptr::addr_of_mut!(integer).cast(),
            4,
            &mut indicator,
        ),
        SQL_SUCCESS,
        "bind default integer output: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(
        exec_direct(stmt, Some(query.as_mut_slice()), NTS),
        SQL_SUCCESS,
        "default integer output: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(integer, 41);
    assert_eq!(indicator, 4);

    let mut text = [0u8; 16];
    let mut indicator: SQLLEN = 0;
    assert_eq!(
        bind_output(
            stmt,
            1,
            SQL_PARAM_OUTPUT,
            SQL_C_DEFAULT,
            SQL_TYPE_VARCHAR,
            20,
            text.as_mut_ptr().cast(),
            16,
            &mut indicator,
        ),
        SQL_SUCCESS,
        "bind default char output: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(
        exec_direct(stmt, Some(query.as_mut_slice()), NTS),
        SQL_SUCCESS,
        "default char output: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(&text[..9], b"output-1\0");
    assert_eq!(indicator, 8);

    // SQL_C_GUID on SQL_GUID and interval C targets are covered host-locally
    // in `sdk/src/odbc/convert/parameter/mod.rs`; the mock has no GUID or
    // interval output record.
}

#[test]
fn input_output_parameter_writes_back_after_input_substitution() {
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

    // The input value 3 selects Carol; the shared buffer then receives the
    // integer output 40 + 1 = 41.
    let mut value: i32 = 3;
    let mut indicator: SQLLEN = 4;
    assert_eq!(
        bind_output(
            stmt,
            1,
            SQL_PARAM_INPUT_OUTPUT,
            SQL_C_SLONG,
            SQL_INTEGER,
            10,
            (&mut value as *mut i32).cast(),
            4,
            &mut indicator,
        ),
        SQL_SUCCESS,
        "bind input/output: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );

    assert_eq!(
        execute(stmt),
        SQL_SUCCESS,
        "execute: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(value, 41, "the output overwrites the input buffer");
    assert_eq!(indicator, 4);
    assert_eq!(first_text(stmt), "Carol");
}

#[test]
fn repeated_execute_rewrites_the_output_parameter() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let stmt = statement();

    let mut query = b"select name from customers order by customer_id\0".to_vec();
    assert_eq!(
        prepare(stmt, Some(query.as_mut_slice()), NTS),
        SQL_SUCCESS,
        "prepare: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );

    let mut output = [0u8; 32];
    let mut indicator: SQLLEN = -1;
    assert_eq!(
        bind_output(
            stmt,
            1,
            SQL_PARAM_OUTPUT,
            SQL_C_CHAR,
            SQL_TYPE_VARCHAR,
            20,
            output.as_mut_ptr().cast(),
            output.len() as SQLLEN,
            &mut indicator,
        ),
        SQL_SUCCESS,
        "bind output: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );

    assert_eq!(
        execute(stmt),
        SQL_SUCCESS,
        "first execute: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(&output[..8], b"output-1");

    // Clear the buffer; the next execute must rewrite the same output.
    output.fill(b'?');
    indicator = 0;
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);
    assert_eq!(
        execute(stmt),
        SQL_SUCCESS,
        "second execute: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(&output[..8], b"output-1");
    assert_eq!(output[8], 0);
    assert_eq!(indicator, 8);
}

#[test]
fn a_failed_reply_writes_no_output_parameter() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    // Set before the environment spawns its sidecar.
    config.set_mode("execute-fail");
    let stmt = statement();

    let mut query = b"select name from customers order by customer_id\0".to_vec();
    assert_eq!(
        prepare(stmt, Some(query.as_mut_slice()), NTS),
        SQL_SUCCESS,
        "prepare: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );

    let mut output = [0xAAu8; 16];
    let mut indicator: SQLLEN = 0;
    assert_eq!(
        bind_output(
            stmt,
            1,
            SQL_PARAM_OUTPUT,
            SQL_C_CHAR,
            SQL_TYPE_VARCHAR,
            20,
            output.as_mut_ptr().cast(),
            output.len() as SQLLEN,
            &mut indicator,
        ),
        SQL_SUCCESS,
        "bind output: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );

    assert_eq!(execute(stmt), SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY000", "execute-fail");
    assert_eq!(
        output, [0xAAu8; 16],
        "a failed reply must not write the output buffer"
    );
    assert_eq!(indicator, 0, "a failed reply must not write the indicator");

    config.clear_mode();
}

#[test]
fn an_output_parameter_with_both_pointers_null_discards_the_value() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let stmt = statement();

    // Both pointers null is the reference's discard form for SQL_PARAM_OUTPUT.
    assert_eq!(
        bind_parameter(
            stmt,
            1,
            SQL_PARAM_OUTPUT,
            SQL_C_SLONG,
            SQL_INTEGER,
            10,
            0,
            std::ptr::null_mut(),
            0,
            std::ptr::null_mut(),
        ),
        SQL_SUCCESS,
        "bind output with both pointers null: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );

    let mut query = b"select name from customers order by customer_id\0".to_vec();
    assert_eq!(
        exec_direct(stmt, Some(query.as_mut_slice()), NTS),
        SQL_SUCCESS,
        "exec_direct: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );

    // The discarded output does not disturb the result.
    assert_eq!(num_result_cols(stmt), (SQL_SUCCESS, 1));
    assert_eq!(fetch(stmt), SQL_SUCCESS);
}

#[test]
fn a_sidecar_without_output_parameter_support_is_hyc00_at_execute() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    // `no-output-parameters` omits HelloResponse.supports_output_parameters.
    config.set_mode("no-output-parameters");
    let stmt = statement();

    let mut query = b"select name from customers order by customer_id\0".to_vec();
    assert_eq!(
        prepare(stmt, Some(query.as_mut_slice()), NTS),
        SQL_SUCCESS,
        "prepare: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );

    let mut output = [0u8; 16];
    let mut indicator: SQLLEN = 0;
    assert_eq!(
        bind_output(
            stmt,
            1,
            SQL_PARAM_OUTPUT,
            SQL_C_CHAR,
            SQL_TYPE_VARCHAR,
            20,
            output.as_mut_ptr().cast(),
            output.len() as SQLLEN,
            &mut indicator,
        ),
        SQL_SUCCESS,
        "bind output: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );

    let before = config.reported();
    assert_eq!(execute(stmt), SQL_ERROR);
    expect_sqlstate(
        SQL_HANDLE_STMT,
        stmt,
        "HYC00",
        "sidecar without output-parameter support",
    );
    assert_eq!(
        config.reported(),
        before,
        "the capability check must reject before any execute frame"
    );

    config.clear_mode();
}

// The bound-value execute statement modeling: the mock substitutes each marker
// and matches the literal against the `customers` fixture (`name = ?`,
// `created_at = ?`, `cast(created_at as date) = ?`) and the modeled
// `{call usp_parameter_echo(?, ?)}` procedure.

#[test]
fn bind_parameter_execute_character_varchar_predicate() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let stmt = statement();

    let mut query = b"select name from customers where name = ?\0".to_vec();
    assert_eq!(
        prepare(stmt, Some(query.as_mut_slice()), NTS),
        SQL_SUCCESS,
        "prepare: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );

    let mut name = b"Alice\0".to_vec();
    let mut indicator: SQLLEN = 5;
    assert_eq!(
        bind_parameter(
            stmt,
            1,
            SQL_PARAM_INPUT,
            SQL_C_CHAR,
            SQL_TYPE_VARCHAR,
            5,
            0,
            name.as_mut_ptr().cast(),
            name.len() as SQLLEN,
            &mut indicator,
        ),
        SQL_SUCCESS,
        "bind: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );

    assert_eq!(
        execute(stmt),
        SQL_SUCCESS,
        "execute: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(num_result_cols(stmt), (SQL_SUCCESS, 1));
    assert_eq!(
        fetch(stmt),
        SQL_SUCCESS,
        "fetch: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    let (return_code, text, indicator) = get_data(stmt, 1, SQL_C_CHAR, 64);
    assert_eq!(
        return_code,
        SQL_SUCCESS,
        "get_data: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(text.as_deref(), Some("Alice"));
    assert_eq!(indicator, Some(5));

    // A name that is not in the fixture matches no row.
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);
    let mut other = b"Nobody\0".to_vec();
    let mut other_indicator: SQLLEN = 6;
    assert_eq!(
        bind_parameter(
            stmt,
            1,
            SQL_PARAM_INPUT,
            SQL_C_CHAR,
            SQL_TYPE_VARCHAR,
            6,
            0,
            other.as_mut_ptr().cast(),
            other.len() as SQLLEN,
            &mut other_indicator,
        ),
        SQL_SUCCESS,
        "rebind: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(
        execute(stmt),
        SQL_SUCCESS,
        "execute: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(fetch(stmt), SQL_NO_DATA);
}

#[test]
fn bind_parameter_execute_timestamp_predicate() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let stmt = statement();

    let mut query = b"select name from customers where created_at = ?\0".to_vec();
    assert_eq!(
        prepare(stmt, Some(query.as_mut_slice()), NTS),
        SQL_SUCCESS,
        "prepare: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );

    let mut timestamp = TimestampStruct {
        year: 2023,
        month: 1,
        day: 15,
        hour: 10,
        minute: 30,
        second: 0,
        fraction: 0,
    };
    let mut indicator: SQLLEN = 16;
    assert_eq!(
        bind_parameter(
            stmt,
            1,
            SQL_PARAM_INPUT,
            SQL_C_TYPE_TIMESTAMP,
            SQL_TYPE_TIMESTAMP,
            23,
            0,
            (&mut timestamp as *mut TimestampStruct).cast(),
            std::mem::size_of::<TimestampStruct>() as SQLLEN,
            &mut indicator,
        ),
        SQL_SUCCESS,
        "bind: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );

    assert_eq!(
        execute(stmt),
        SQL_SUCCESS,
        "execute: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(
        fetch(stmt),
        SQL_SUCCESS,
        "fetch: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    let (return_code, text, indicator) = get_data(stmt, 1, SQL_C_CHAR, 64);
    assert_eq!(
        return_code,
        SQL_SUCCESS,
        "get_data: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(text.as_deref(), Some("Alice"));
    assert_eq!(indicator, Some(5));
}

#[test]
fn bind_parameter_execute_date_to_timestamp_predicate() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let stmt = statement();

    let mut query = b"select name from customers where cast(created_at as date) = ?\0".to_vec();
    assert_eq!(
        prepare(stmt, Some(query.as_mut_slice()), NTS),
        SQL_SUCCESS,
        "prepare: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );

    let mut date = DateStruct {
        year: 2023,
        month: 1,
        day: 15,
    };
    let mut indicator: SQLLEN = 6;
    assert_eq!(
        bind_parameter(
            stmt,
            1,
            SQL_PARAM_INPUT,
            SQL_C_TYPE_DATE,
            SQL_TYPE_TIMESTAMP,
            19,
            0,
            (&mut date as *mut DateStruct).cast(),
            std::mem::size_of::<DateStruct>() as SQLLEN,
            &mut indicator,
        ),
        SQL_SUCCESS,
        "bind: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );

    assert_eq!(
        execute(stmt),
        SQL_SUCCESS,
        "execute: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(
        fetch(stmt),
        SQL_SUCCESS,
        "fetch: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    let (return_code, text, indicator) = get_data(stmt, 1, SQL_C_CHAR, 64);
    assert_eq!(
        return_code,
        SQL_SUCCESS,
        "get_data: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(text.as_deref(), Some("Alice"));
    assert_eq!(indicator, Some(5));
}

#[test]
fn bind_parameter_execute_echo_procedure_input_output() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let stmt = statement();

    let mut create = CREATE_ECHO_PROCEDURE.to_vec();
    assert_eq!(
        exec_direct(stmt, Some(create.as_mut_slice()), NTS),
        SQL_SUCCESS,
        "create procedure: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );

    let mut call = CALL_ECHO_PROCEDURE.to_vec();
    assert_eq!(
        prepare(stmt, Some(call.as_mut_slice()), NTS),
        SQL_SUCCESS,
        "prepare: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );

    let mut input: i32 = 3;
    let mut input_indicator: SQLLEN = 4;
    assert_eq!(
        bind(
            stmt,
            1,
            SQL_C_SLONG,
            SQL_INTEGER,
            (&mut input as *mut i32).cast(),
            4,
            &mut input_indicator,
        ),
        SQL_SUCCESS,
        "bind input: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );

    let mut output: i32 = 0;
    let mut output_indicator: SQLLEN = 4;
    assert_eq!(
        bind_output(
            stmt,
            2,
            SQL_PARAM_INPUT_OUTPUT,
            SQL_C_SLONG,
            SQL_INTEGER,
            10,
            (&mut output as *mut i32).cast(),
            4,
            &mut output_indicator,
        ),
        SQL_SUCCESS,
        "bind input/output: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );

    assert_eq!(
        execute(stmt),
        SQL_SUCCESS,
        "execute: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(output, 4, "output parameter 2 is input 3 + 1");
    assert_eq!(output_indicator, 4);
    assert_eq!(num_result_cols(stmt), (SQL_SUCCESS, 0));

    let mut drop = DROP_ECHO_PROCEDURE.to_vec();
    assert_eq!(
        exec_direct(stmt, Some(drop.as_mut_slice()), NTS),
        SQL_SUCCESS,
        "drop procedure: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
}

#[test]
fn bind_parameter_execute_echo_procedure_output_only() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let stmt = statement();

    let mut create = CREATE_ECHO_PROCEDURE.to_vec();
    assert_eq!(
        exec_direct(stmt, Some(create.as_mut_slice()), NTS),
        SQL_SUCCESS,
        "create procedure: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );

    let mut call = CALL_ECHO_PROCEDURE.to_vec();
    assert_eq!(
        prepare(stmt, Some(call.as_mut_slice()), NTS),
        SQL_SUCCESS,
        "prepare: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );

    let mut input: i32 = 3;
    let mut input_indicator: SQLLEN = 4;
    assert_eq!(
        bind(
            stmt,
            1,
            SQL_C_SLONG,
            SQL_INTEGER,
            (&mut input as *mut i32).cast(),
            4,
            &mut input_indicator,
        ),
        SQL_SUCCESS,
        "bind input: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );

    let mut output: i32 = 0;
    let mut output_indicator: SQLLEN = 4;
    assert_eq!(
        bind_output(
            stmt,
            2,
            SQL_PARAM_OUTPUT,
            SQL_C_SLONG,
            SQL_INTEGER,
            10,
            (&mut output as *mut i32).cast(),
            4,
            &mut output_indicator,
        ),
        SQL_SUCCESS,
        "bind output: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );

    assert_eq!(
        execute(stmt),
        SQL_SUCCESS,
        "execute: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(output, 4, "output parameter 2 is input 3 + 1");
    assert_eq!(output_indicator, 4);
    assert_eq!(num_result_cols(stmt), (SQL_SUCCESS, 0));

    let mut drop = DROP_ECHO_PROCEDURE.to_vec();
    assert_eq!(
        exec_direct(stmt, Some(drop.as_mut_slice()), NTS),
        SQL_SUCCESS,
        "drop procedure: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
}

#[test]
fn create_and_drop_procedure_setup_ddl_succeed() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let stmt = statement();

    let mut create = CREATE_ECHO_PROCEDURE.to_vec();
    assert_eq!(
        exec_direct(stmt, Some(create.as_mut_slice()), NTS),
        SQL_SUCCESS,
        "create procedure: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(num_result_cols(stmt), (SQL_SUCCESS, 0));

    let mut drop = DROP_ECHO_PROCEDURE.to_vec();
    assert_eq!(
        exec_direct(stmt, Some(drop.as_mut_slice()), NTS),
        SQL_SUCCESS,
        "drop procedure: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(num_result_cols(stmt), (SQL_SUCCESS, 0));
}
