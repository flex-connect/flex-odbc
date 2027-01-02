// Integration-test helpers run only under `cargo test`; clippy's test
// allowances do not cover helper functions outside `#[test]`, and the DLL
// calls are raw C ABI.
#![allow(clippy::expect_used)]
#![allow(clippy::panic)]
#![allow(clippy::too_many_lines)]
#![allow(clippy::undocumented_unsafe_blocks)]

//! SDK conformance: the ODBC 3.8 streamed output slice.
//!
//! The host accepts `SQL_PARAM_INPUT_OUTPUT_STREAM` (8) and
//! `SQL_PARAM_OUTPUT_STREAM` (16), maps them to the existing wire
//! `input_output_type` 2 and 4, and serves streamed outputs through
//! `SQL_PARAM_DATA_AVAILABLE` (101), the `SQLParamData` token, `SQLGetData` on
//! parameters, `SQLMoreResults`, deferred bound output write-back,
//! parameter-array per-set streams, and the active-phase statement gate. The
//! mock sidecar is the reply-shape oracle; the captured `SQL Server` scenario
//! stays in `PENDING_REPLAY` because the legacy Driver Manager rejects the
//! streamed kinds with HY105.

use flex_odbc::odbc::convert::types::{
    SQL_APD_TYPE, SQL_ARD_TYPE, SQL_C_BINARY, SQL_C_DEFAULT, SQL_C_DOUBLE, SQL_C_NUMERIC,
    SQL_C_SLONG, SQL_C_STINYINT, SQL_C_TYPE_DATE, SQL_C_TYPE_TIMESTAMP, SQL_C_WCHAR, SQL_DOUBLE,
    SQL_INTEGER, SQL_TYPE_DATE, SQL_TYPE_TIMESTAMP, SQL_VARBINARY,
};
use flex_odbc_test_harness::*;

/// `ValueType` for a text parameter (not re-exported from the type table).
const SQL_C_CHAR: SQLSMALLINT = 1;
/// `ParameterType` for a text parameter.
const SQL_TYPE_VARCHAR: SQLSMALLINT = 12;
/// `ParameterType` for an exact numeric parameter.
const SQL_TYPE_DECIMAL: SQLSMALLINT = 3;
const NTS: SQLINTEGER = SQL_NTS as SQLINTEGER;
/// The ODBC 3.8 streamed-output completion code.
const SQL_PARAM_DATA_AVAILABLE: SQLRETURN = 101;
/// A sentinel `ValuePtrPtr` value used to prove the final `SQLParamData` does
/// not write through the output pointer.
const SENTINEL_ADDRESS: usize = 0x1234_5678;

/// The mock's parameterized lookup shape.
const LOOKUP: &[u8] = b"select name from customers where customer_id = ?\0";
/// The mock's modeled result query with no markers.
const NAME_QUERY: &[u8] = b"select name from customers order by customer_id\0";
/// The same modeled query with the mock's NULL-output token.
const NAME_QUERY_NULL: &[u8] = b"select name from customers order by customer_id OUTPUT_NULL\0";
/// A two-result batch with no markers.
const BATCH_QUERY: &[u8] = b"select customer_id from customers where customer_id <= 2 order by customer_id; select customer_id, name from customers where customer_id <= 2 order by customer_id\0";
/// The modeled echo-procedure setup DDL.
const CREATE_ECHO_PROCEDURE: &[u8] = b"create procedure dbo.usp_parameter_echo @in int, @out int output as begin set nocount on; set @out = @in + 1; end\0";
const CALL_ECHO_PROCEDURE: &[u8] = b"{call usp_parameter_echo(?, ?)}\0";

fn new_config() -> SidecarConfig {
    SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )))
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

fn statement_with_env() -> (SQLHENV, SQLHDBC, SQLHSTMT) {
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (return_code, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(return_code, SQL_SUCCESS, "alloc statement");
    (env, dbc, stmt)
}

fn free_statement(env: SQLHENV, dbc: SQLHDBC, stmt: SQLHSTMT) {
    assert_eq!(free_handle(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
    assert_eq!(disconnect(dbc), SQL_SUCCESS);
    assert_eq!(free_handle(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
    assert_eq!(free_handle(SQL_HANDLE_ENV, env), SQL_SUCCESS);
}

fn set_attribute(stmt: SQLHSTMT, attribute: SQLINTEGER, value: isize) -> SQLRETURN {
    // SAFETY: the statement handle is live and integer attributes are passed by
    // value in ValuePtr.
    unsafe { SQLSetStmtAttr(stmt, attribute, value as SQLPOINTER, 0) }
}

fn exec_query(stmt: SQLHSTMT, query: &[u8]) -> SQLRETURN {
    let mut text = query.to_vec();
    exec_direct(stmt, Some(text.as_mut_slice()), NTS)
}

fn create_echo_procedure(stmt: SQLHSTMT) {
    assert_eq!(
        exec_query(stmt, CREATE_ECHO_PROCEDURE),
        SQL_SUCCESS,
        "create procedure: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
}

fn raw_get_data(
    stmt: SQLHSTMT,
    parameter: SQLUSMALLINT,
    target_type: SQLSMALLINT,
    target: SQLPOINTER,
    buffer_length: SQLLEN,
    indicator: *mut SQLLEN,
) -> SQLRETURN {
    // SAFETY: the statement handle is live and the caller owns the target and
    // indicator buffers.
    unsafe {
        SQLGetData(
            stmt,
            parameter,
            target_type,
            target,
            buffer_length,
            indicator,
        )
    }
}

fn raw_param_data(stmt: SQLHSTMT, value: *mut SQLPOINTER) -> SQLRETURN {
    // SAFETY: the statement handle is live and the output cell is either null
    // (an intentional HY009) or writable.
    unsafe { SQLParamData(stmt, value) }
}

fn assert_hy010_stmt(stmt: SQLHSTMT, what: &str, return_code: SQLRETURN) {
    assert_eq!(return_code, SQL_ERROR, "{what}: expected SQL_ERROR");
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY010", what);
}

fn expect_token(stmt: SQLHSTMT, expected: usize) {
    let (return_code, token) = param_data(stmt);
    assert_eq!(
        return_code,
        SQL_PARAM_DATA_AVAILABLE,
        "SQLParamData: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(token, expected, "SQLParamData token");
}

fn final_param_data(stmt: SQLHSTMT) {
    let mut sentinel = SENTINEL_ADDRESS as SQLPOINTER;
    let return_code = raw_param_data(stmt, &mut sentinel);
    assert_eq!(
        return_code,
        SQL_SUCCESS,
        "final SQLParamData: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(
        sentinel as usize, SENTINEL_ADDRESS,
        "final SQLParamData must not write ValuePtrPtr"
    );
}

fn slong(stmt: SQLHSTMT, parameter: SQLUSMALLINT) -> i32 {
    let (return_code, indicator, bytes) = get_data_bytes(stmt, parameter, SQL_C_SLONG, 0);
    assert_eq!(
        return_code,
        SQL_SUCCESS,
        "SQLGetData({parameter}): {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(indicator, 4, "SQLGetData({parameter}) indicator");
    assert!(bytes.len() >= 4, "SQLGetData({parameter}) bytes");
    i32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])
}

fn bind_streamed_integer(stmt: SQLHSTMT, number: SQLUSMALLINT, token: &mut i32) -> usize {
    let token_address = std::ptr::from_mut(token) as usize;
    assert_eq!(
        bind_parameter(
            stmt,
            number,
            SQL_PARAM_OUTPUT_STREAM,
            SQL_C_SLONG,
            SQL_INTEGER,
            10,
            0,
            std::ptr::from_mut(token).cast(),
            4,
            std::ptr::null_mut(),
        ),
        SQL_SUCCESS,
        "bind streamed output {number}: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    token_address
}

fn bind_integer_input(
    stmt: SQLHSTMT,
    number: SQLUSMALLINT,
    value: &mut i32,
    indicator: &mut SQLLEN,
) {
    // The indicator buffer must outlive the binding, so the caller owns it.
    *indicator = 4;
    assert_eq!(
        bind_parameter(
            stmt,
            number,
            SQL_PARAM_INPUT,
            SQL_C_SLONG,
            SQL_INTEGER,
            10,
            0,
            std::ptr::from_mut(value).cast(),
            4,
            std::ptr::from_mut(indicator),
        ),
        SQL_SUCCESS,
        "bind input {number}: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
}

fn bind_bound_output_integer(
    stmt: SQLHSTMT,
    number: SQLUSMALLINT,
    value: &mut i32,
    indicator: &mut SQLLEN,
) {
    assert_eq!(
        bind_parameter(
            stmt,
            number,
            SQL_PARAM_OUTPUT,
            SQL_C_SLONG,
            SQL_INTEGER,
            10,
            0,
            std::ptr::from_mut(value).cast(),
            4,
            std::ptr::from_mut(indicator),
        ),
        SQL_SUCCESS,
        "bind output {number}: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
}

/// Bind one streamed output of `parameter_type`, run `NAME_QUERY` through
/// `SQLExecDirect`, fetch the result, advance with `SQLMoreResults` to the
/// streamed output, and verify the token before handing `stmt` to `check`.
/// After `check`, the final `SQLParamData` must succeed and leave `ValuePtrPtr`
/// untouched.
#[allow(clippy::too_many_arguments)]
fn with_streamed_result<F>(
    dbc: SQLHDBC,
    query: &[u8],
    parameter: SQLUSMALLINT,
    value_type: SQLSMALLINT,
    parameter_type: SQLSMALLINT,
    column_size: SQLULEN,
    binding_buffer_length: SQLLEN,
    check: F,
) where
    F: FnOnce(SQLHSTMT),
{
    let (return_code, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(return_code, SQL_SUCCESS, "alloc statement");
    let mut token: i32 = 0;
    let token_address = std::ptr::from_mut(&mut token) as usize;
    assert_eq!(
        bind_parameter(
            stmt,
            parameter,
            SQL_PARAM_OUTPUT_STREAM,
            value_type,
            parameter_type,
            column_size,
            0,
            std::ptr::from_mut(&mut token).cast(),
            binding_buffer_length,
            std::ptr::null_mut(),
        ),
        SQL_SUCCESS,
        "bind streamed output {parameter}: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    let mut text = query.to_vec();
    assert_eq!(
        exec_direct(stmt, Some(text.as_mut_slice()), NTS),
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
    assert_eq!(
        more_results(stmt),
        SQL_PARAM_DATA_AVAILABLE,
        "SQLMoreResults: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    expect_token(stmt, token_address);
    check(stmt);
    final_param_data(stmt);
    assert_eq!(free_handle(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
}

#[test]
fn streamed_kinds_require_the_output_parameter_capability() {
    let config = new_config();
    config.set_mode("no-output-parameters");
    let (env, dbc, prepared) = statement_with_env();

    let mut lookup = LOOKUP.to_vec();
    assert_eq!(
        prepare(prepared, Some(lookup.as_mut_slice()), NTS),
        SQL_SUCCESS,
        "prepare: {}",
        diagnostics(SQL_HANDLE_STMT, prepared)
    );

    // Kind 8 DAE through SQLExecute: HYC00 before the data-at-execution path.
    let mut token: i32 = 0;
    let mut dae: SQLLEN = SQL_DATA_AT_EXEC;
    assert_eq!(
        bind_parameter(
            prepared,
            1,
            SQL_PARAM_INPUT_OUTPUT_STREAM,
            SQL_C_CHAR,
            SQL_INTEGER,
            10,
            0,
            std::ptr::from_mut(&mut token).cast(),
            0,
            &mut dae,
        ),
        SQL_SUCCESS,
        "bind kind 8: {}",
        diagnostics(SQL_HANDLE_STMT, prepared)
    );
    let before = config.reported();
    assert_eq!(execute(prepared), SQL_ERROR);
    expect_sqlstate(
        SQL_HANDLE_STMT,
        prepared,
        "HYC00",
        "kind 8 execute without capability",
    );
    assert_eq!(
        config.reported(),
        before,
        "a capability rejection must send no frame"
    );

    // Kind 16 through SQLExecute.
    let mut streamed: i32 = 0;
    assert_eq!(
        bind_parameter(
            prepared,
            1,
            SQL_PARAM_OUTPUT_STREAM,
            SQL_C_SLONG,
            SQL_INTEGER,
            10,
            0,
            std::ptr::from_mut(&mut streamed).cast(),
            4,
            std::ptr::null_mut(),
        ),
        SQL_SUCCESS,
        "bind kind 16: {}",
        diagnostics(SQL_HANDLE_STMT, prepared)
    );
    let before = config.reported();
    assert_eq!(execute(prepared), SQL_ERROR);
    expect_sqlstate(
        SQL_HANDLE_STMT,
        prepared,
        "HYC00",
        "kind 16 execute without capability",
    );
    assert_eq!(config.reported(), before);

    // SQLExecDirect paths as well.
    let (return_code, direct) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(return_code, SQL_SUCCESS, "alloc direct statement");
    let mut dae_direct: SQLLEN = SQL_DATA_AT_EXEC;
    assert_eq!(
        bind_parameter(
            direct,
            1,
            SQL_PARAM_INPUT_OUTPUT_STREAM,
            SQL_C_CHAR,
            SQL_INTEGER,
            10,
            0,
            std::ptr::from_mut(&mut token).cast(),
            0,
            &mut dae_direct,
        ),
        SQL_SUCCESS,
        "bind direct kind 8: {}",
        diagnostics(SQL_HANDLE_STMT, direct)
    );
    let before = config.reported();
    let mut lookup_direct = LOOKUP.to_vec();
    assert_eq!(
        exec_direct(direct, Some(lookup_direct.as_mut_slice()), NTS),
        SQL_ERROR
    );
    expect_sqlstate(
        SQL_HANDLE_STMT,
        direct,
        "HYC00",
        "kind 8 SQLExecDirect without capability",
    );
    assert_eq!(config.reported(), before);

    let mut streamed_direct: i32 = 0;
    assert_eq!(
        bind_parameter(
            direct,
            1,
            SQL_PARAM_OUTPUT_STREAM,
            SQL_C_SLONG,
            SQL_INTEGER,
            10,
            0,
            std::ptr::from_mut(&mut streamed_direct).cast(),
            4,
            std::ptr::null_mut(),
        ),
        SQL_SUCCESS,
        "bind direct kind 16: {}",
        diagnostics(SQL_HANDLE_STMT, direct)
    );
    let before = config.reported();
    let mut name_direct = NAME_QUERY.to_vec();
    assert_eq!(
        exec_direct(direct, Some(name_direct.as_mut_slice()), NTS),
        SQL_ERROR
    );
    expect_sqlstate(
        SQL_HANDLE_STMT,
        direct,
        "HYC00",
        "kind 16 SQLExecDirect without capability",
    );
    assert_eq!(config.reported(), before);

    assert_eq!(free_handle(SQL_HANDLE_STMT, direct), SQL_SUCCESS);
    free_statement(env, dbc, prepared);
}

#[test]
fn streamed_output_executes_and_returns_sql_param_data_available() {
    let _config = new_config();
    let (env, dbc, setup) = statement_with_env();
    create_echo_procedure(setup);
    assert_eq!(free_handle(SQL_HANDLE_STMT, setup), SQL_SUCCESS);

    let (return_code, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(return_code, SQL_SUCCESS);
    let mut call = CALL_ECHO_PROCEDURE.to_vec();
    assert_eq!(
        prepare(stmt, Some(call.as_mut_slice()), NTS),
        SQL_SUCCESS,
        "prepare: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );

    let mut input: i32 = 3;
    let mut input_indicator: SQLLEN = 4;
    bind_integer_input(stmt, 1, &mut input, &mut input_indicator);
    let mut token: i32 = 0;
    let token_address = bind_streamed_integer(stmt, 2, &mut token);

    assert_eq!(
        execute(stmt),
        SQL_PARAM_DATA_AVAILABLE,
        "execute: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    expect_token(stmt, token_address);
    assert_eq!(slong(stmt, 2), 4);
    final_param_data(stmt);
    assert_eq!(more_results(stmt), SQL_NO_DATA);

    free_statement(env, dbc, stmt);
}

#[test]
fn streamed_input_output_dae_parameter_inputs_then_streams_output() {
    let _config = new_config();
    let (env, dbc, setup) = statement_with_env();
    create_echo_procedure(setup);
    assert_eq!(free_handle(SQL_HANDLE_STMT, setup), SQL_SUCCESS);

    let cases: [(&str, &[u8], SQLLEN, i32); 2] = [
        ("SQL_DATA_AT_EXEC", b"3", SQL_DATA_AT_EXEC, 4),
        (
            "SQL_LEN_DATA_AT_EXEC(10)",
            b"5",
            SQL_LEN_DATA_AT_EXEC_OFFSET - 10,
            6,
        ),
    ];
    for (label, input, marker, expected_output_2) in cases {
        let (return_code, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
        assert_eq!(return_code, SQL_SUCCESS, "{label}: alloc statement");
        let mut call = CALL_ECHO_PROCEDURE.to_vec();
        assert_eq!(
            prepare(stmt, Some(call.as_mut_slice()), NTS),
            SQL_SUCCESS,
            "{label}: prepare: {}",
            diagnostics(SQL_HANDLE_STMT, stmt)
        );

        let mut token1: i32 = 0;
        let token1_address = std::ptr::from_mut(&mut token1) as usize;
        let mut indicator: SQLLEN = marker;
        assert_eq!(
            bind_parameter(
                stmt,
                1,
                SQL_PARAM_INPUT_OUTPUT_STREAM,
                SQL_C_CHAR,
                SQL_INTEGER,
                10,
                0,
                std::ptr::from_mut(&mut token1).cast(),
                0,
                &mut indicator,
            ),
            SQL_SUCCESS,
            "{label}: bind kind 8 DAE: {}",
            diagnostics(SQL_HANDLE_STMT, stmt)
        );
        let mut token2: i32 = 0;
        let token2_address = bind_streamed_integer(stmt, 2, &mut token2);

        assert_eq!(
            execute(stmt),
            SQL_NEED_DATA,
            "{label}: execute: {}",
            diagnostics(SQL_HANDLE_STMT, stmt)
        );
        let (return_code, token) = param_data(stmt);
        assert_eq!(return_code, SQL_NEED_DATA, "{label}: DAE token");
        assert_eq!(token, token1_address, "{label}: DAE token pointer");
        assert_eq!(
            put_data(stmt, Some(input), input.len() as SQLLEN),
            SQL_SUCCESS,
            "{label}: SQLPutData"
        );
        // The final data-at-execution SQLParamData returns the execute code:
        // SQL_PARAM_DATA_AVAILABLE because the reply carries streamed outputs.
        let (return_code, _) = param_data(stmt);
        assert_eq!(
            return_code,
            SQL_PARAM_DATA_AVAILABLE,
            "{label}: final DAE SQLParamData: {}",
            diagnostics(SQL_HANDLE_STMT, stmt)
        );
        // The application must call SQLParamData again for the first token.
        expect_token(stmt, token1_address);
        assert_eq!(slong(stmt, 1), 41, "{label}: streamed parameter 1");
        expect_token(stmt, token2_address);
        assert_eq!(
            slong(stmt, 2),
            expected_output_2,
            "{label}: streamed parameter 2"
        );
        final_param_data(stmt);
        assert_eq!(free_handle(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
    }

    assert_eq!(disconnect(dbc), SQL_SUCCESS);
    assert_eq!(free_handle(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
    assert_eq!(free_handle(SQL_HANDLE_ENV, env), SQL_SUCCESS);
}

#[test]
fn streamed_input_output_null_input_executes_and_streams_output() {
    let _config = new_config();
    let (env, dbc, setup) = statement_with_env();
    create_echo_procedure(setup);
    assert_eq!(free_handle(SQL_HANDLE_STMT, setup), SQL_SUCCESS);

    let (return_code, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(return_code, SQL_SUCCESS);
    let mut call = CALL_ECHO_PROCEDURE.to_vec();
    assert_eq!(
        prepare(stmt, Some(call.as_mut_slice()), NTS),
        SQL_SUCCESS,
        "prepare: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );

    let mut token: i32 = 0;
    let token_address = std::ptr::from_mut(&mut token) as usize;
    let mut null_indicator: SQLLEN = SQL_NULL_DATA;
    assert_eq!(
        bind_parameter(
            stmt,
            1,
            SQL_PARAM_INPUT_OUTPUT_STREAM,
            SQL_C_SLONG,
            SQL_INTEGER,
            10,
            0,
            std::ptr::from_mut(&mut token).cast(),
            4,
            &mut null_indicator,
        ),
        SQL_SUCCESS,
        "bind kind 8 null: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    let mut input_2: i32 = 0;
    let mut input_indicator: SQLLEN = 4;
    bind_integer_input(stmt, 2, &mut input_2, &mut input_indicator);

    assert_eq!(
        execute(stmt),
        SQL_PARAM_DATA_AVAILABLE,
        "execute: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    expect_token(stmt, token_address);
    assert_eq!(slong(stmt, 1), 41);
    final_param_data(stmt);

    free_statement(env, dbc, stmt);
}

#[test]
fn streamed_input_output_default_parameter_is_07s01() {
    let config = new_config();
    let (env, dbc, stmt) = statement_with_env();

    let mut call = CALL_ECHO_PROCEDURE.to_vec();
    assert_eq!(
        prepare(stmt, Some(call.as_mut_slice()), NTS),
        SQL_SUCCESS,
        "prepare: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    let mut token: i32 = 0;
    let mut indicator: SQLLEN = SQL_DEFAULT_PARAM;
    assert_eq!(
        bind_parameter(
            stmt,
            1,
            SQL_PARAM_INPUT_OUTPUT_STREAM,
            SQL_C_SLONG,
            SQL_INTEGER,
            10,
            0,
            std::ptr::from_mut(&mut token).cast(),
            4,
            &mut indicator,
        ),
        SQL_SUCCESS,
        "bind kind 8 default: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    // The echo call has two markers; bind the second input so the host-local
    // fewer-bindings `07002` check does not preempt the default-parameter rule.
    let mut input_2: i32 = 0;
    let mut input_indicator: SQLLEN = 4;
    bind_integer_input(stmt, 2, &mut input_2, &mut input_indicator);
    let before = config.reported();
    assert_eq!(execute(stmt), SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "07S01", "kind 8 SQL_DEFAULT_PARAM");
    assert_eq!(
        config.reported(),
        before,
        "a default parameter rejection must send no frame"
    );

    free_statement(env, dbc, stmt);
}

#[test]
fn streamed_output_ignores_its_indicator_and_sends_no_input() {
    let _config = new_config();
    let (env, dbc, setup) = statement_with_env();
    create_echo_procedure(setup);
    assert_eq!(free_handle(SQL_HANDLE_STMT, setup), SQL_SUCCESS);

    let variants: [(&str, Option<SQLLEN>); 3] = [
        ("SQL_DATA_AT_EXEC", Some(SQL_DATA_AT_EXEC)),
        ("ordinary length 4", Some(4)),
        ("null indicator", None),
    ];
    for (label, indicator_value) in variants {
        let (return_code, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
        assert_eq!(return_code, SQL_SUCCESS, "{label}: alloc statement");
        let mut call = CALL_ECHO_PROCEDURE.to_vec();
        assert_eq!(
            prepare(stmt, Some(call.as_mut_slice()), NTS),
            SQL_SUCCESS,
            "{label}: prepare: {}",
            diagnostics(SQL_HANDLE_STMT, stmt)
        );
        let mut input: i32 = 3;
        let mut input_indicator: SQLLEN = 4;
        bind_integer_input(stmt, 1, &mut input, &mut input_indicator);
        let mut token: i32 = 0;
        let token_address = std::ptr::from_mut(&mut token) as usize;
        let mut indicator_storage: SQLLEN = indicator_value.unwrap_or(0);
        let indicator_pointer = if indicator_value.is_some() {
            std::ptr::from_mut(&mut indicator_storage)
        } else {
            std::ptr::null_mut()
        };
        assert_eq!(
            bind_parameter(
                stmt,
                2,
                SQL_PARAM_OUTPUT_STREAM,
                SQL_C_SLONG,
                SQL_INTEGER,
                10,
                0,
                std::ptr::from_mut(&mut token).cast(),
                4,
                indicator_pointer,
            ),
            SQL_SUCCESS,
            "{label}: bind kind 16: {}",
            diagnostics(SQL_HANDLE_STMT, stmt)
        );
        assert_eq!(
            execute(stmt),
            SQL_PARAM_DATA_AVAILABLE,
            "{label}: execute: {}",
            diagnostics(SQL_HANDLE_STMT, stmt)
        );
        expect_token(stmt, token_address);
        assert_eq!(slong(stmt, 2), 4, "{label}: output value");
        final_param_data(stmt);
        assert_eq!(free_handle(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
    }

    // Both pointers null on a modeled query: the output is discarded and no
    // streamed output becomes available.
    let (return_code, both_null) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(
        bind_parameter(
            both_null,
            1,
            SQL_PARAM_OUTPUT_STREAM,
            SQL_C_SLONG,
            SQL_INTEGER,
            10,
            0,
            std::ptr::null_mut(),
            0,
            std::ptr::null_mut(),
        ),
        SQL_SUCCESS,
        "bind kind 16 both null: {}",
        diagnostics(SQL_HANDLE_STMT, both_null)
    );
    let mut name_query = NAME_QUERY.to_vec();
    assert_eq!(
        exec_direct(both_null, Some(name_query.as_mut_slice()), NTS),
        SQL_SUCCESS,
        "both-null exec_direct: {}",
        diagnostics(SQL_HANDLE_STMT, both_null)
    );
    assert_eq!(fetch(both_null), SQL_SUCCESS);
    assert_eq!(more_results(both_null), SQL_NO_DATA);
    assert_hy010_stmt(
        both_null,
        "SQLParamData after discarded both-null output",
        param_data(both_null).0,
    );
    assert_eq!(free_handle(SQL_HANDLE_STMT, both_null), SQL_SUCCESS);

    assert_eq!(disconnect(dbc), SQL_SUCCESS);
    assert_eq!(free_handle(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
    assert_eq!(free_handle(SQL_HANDLE_ENV, env), SQL_SUCCESS);
}

#[test]
fn exec_direct_returns_the_streamed_execute_code() {
    let _config = new_config();
    let (env, dbc, setup) = statement_with_env();
    create_echo_procedure(setup);
    assert_eq!(free_handle(SQL_HANDLE_STMT, setup), SQL_SUCCESS);

    let (return_code, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(return_code, SQL_SUCCESS);
    let mut input: i32 = 3;
    let mut input_indicator: SQLLEN = 4;
    bind_integer_input(stmt, 1, &mut input, &mut input_indicator);
    let mut token: i32 = 0;
    let token_address = bind_streamed_integer(stmt, 2, &mut token);

    let mut call = CALL_ECHO_PROCEDURE.to_vec();
    assert_eq!(
        exec_direct(stmt, Some(call.as_mut_slice()), NTS),
        SQL_PARAM_DATA_AVAILABLE,
        "SQLExecDirect: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    expect_token(stmt, token_address);
    assert_eq!(slong(stmt, 2), 4);
    final_param_data(stmt);

    free_statement(env, dbc, stmt);
}

#[test]
fn execute_return_code_follows_result_set_and_warning() {
    let config = new_config();

    // Result set: SQL_SUCCESS, fetch, then SQLMoreResults -> streamed.
    {
        let (env, dbc, stmt) = statement_with_env();
        let mut token: i32 = 0;
        let token_address = bind_streamed_integer(stmt, 1, &mut token);
        let mut name_query = NAME_QUERY.to_vec();
        assert_eq!(
            exec_direct(stmt, Some(name_query.as_mut_slice()), NTS),
            SQL_SUCCESS,
            "result set exec_direct: {}",
            diagnostics(SQL_HANDLE_STMT, stmt)
        );
        assert_eq!(
            fetch(stmt),
            SQL_SUCCESS,
            "fetch: {}",
            diagnostics(SQL_HANDLE_STMT, stmt)
        );
        assert_eq!(more_results(stmt), SQL_PARAM_DATA_AVAILABLE);
        expect_token(stmt, token_address);
        assert_eq!(slong(stmt, 1), 41);
        final_param_data(stmt);
        free_statement(env, dbc, stmt);
    }

    // Warning without a result set: SQL_SUCCESS_WITH_INFO, then streamed.
    config.set_mode("exec-success-with-info-affected");
    {
        let (env, dbc, stmt) = statement_with_env();
        let mut token: i32 = 0;
        let token_address = bind_streamed_integer(stmt, 1, &mut token);
        let mut name_query = NAME_QUERY.to_vec();
        assert_eq!(
            exec_direct(stmt, Some(name_query.as_mut_slice()), NTS),
            SQL_SUCCESS_WITH_INFO,
            "warning-affected exec_direct: {}",
            diagnostics(SQL_HANDLE_STMT, stmt)
        );
        expect_sqlstate(SQL_HANDLE_STMT, stmt, "01S02", "warning-affected SQLSTATE");
        assert_eq!(more_results(stmt), SQL_PARAM_DATA_AVAILABLE);
        expect_token(stmt, token_address);
        assert_eq!(slong(stmt, 1), 41);
        final_param_data(stmt);
        free_statement(env, dbc, stmt);
    }

    // Warning with a result set: SQL_SUCCESS_WITH_INFO, fetch, then streamed.
    config.set_mode("exec-success-with-info");
    {
        let (env, dbc, stmt) = statement_with_env();
        let mut token: i32 = 0;
        let token_address = bind_streamed_integer(stmt, 1, &mut token);
        let mut name_query = NAME_QUERY.to_vec();
        assert_eq!(
            exec_direct(stmt, Some(name_query.as_mut_slice()), NTS),
            SQL_SUCCESS_WITH_INFO,
            "warning-result exec_direct: {}",
            diagnostics(SQL_HANDLE_STMT, stmt)
        );
        expect_sqlstate(SQL_HANDLE_STMT, stmt, "01S02", "warning-result SQLSTATE");
        assert_eq!(
            fetch(stmt),
            SQL_SUCCESS,
            "fetch: {}",
            diagnostics(SQL_HANDLE_STMT, stmt)
        );
        assert_eq!(more_results(stmt), SQL_PARAM_DATA_AVAILABLE);
        expect_token(stmt, token_address);
        assert_eq!(slong(stmt, 1), 41);
        final_param_data(stmt);
        free_statement(env, dbc, stmt);
    }
    config.clear_mode();
}

#[test]
fn streamed_outputs_are_reported_in_ascending_parameter_order() {
    let _config = new_config();
    let (env, dbc, stmt) = statement_with_env();
    let mut token1: i32 = 0;
    let token1_address = bind_streamed_integer(stmt, 1, &mut token1);
    let mut token2: i32 = 0;
    let token2_address = bind_streamed_integer(stmt, 2, &mut token2);

    let mut name_query = NAME_QUERY.to_vec();
    assert_eq!(
        exec_direct(stmt, Some(name_query.as_mut_slice()), NTS),
        SQL_SUCCESS,
        "exec_direct: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(fetch(stmt), SQL_SUCCESS);
    assert_eq!(more_results(stmt), SQL_PARAM_DATA_AVAILABLE);

    // SQLGetData before any token is HY010.
    let (return_code, _, _) = get_data_bytes(stmt, 1, SQL_C_SLONG, 0);
    assert_hy010_stmt(stmt, "SQLGetData before a token", return_code);

    expect_token(stmt, token1_address);
    // Wrong ordinal while parameter 1 is current.
    let (return_code, _, _) = get_data_bytes(stmt, 2, SQL_C_SLONG, 0);
    assert_eq!(return_code, SQL_ERROR);
    expect_sqlstate(
        SQL_HANDLE_STMT,
        stmt,
        "07009",
        "SQLGetData on a non-current parameter",
    );
    assert_eq!(slong(stmt, 1), 41);
    let (return_code, _, _) = get_data_bytes(stmt, 1, SQL_C_SLONG, 0);
    assert_eq!(return_code, SQL_NO_DATA, "consumed parameter");

    expect_token(stmt, token2_address);
    let (return_code, _, _) = get_data_bytes(stmt, 1, SQL_C_SLONG, 0);
    assert_eq!(return_code, SQL_NO_DATA, "consumed parameter 1");
    assert_eq!(slong(stmt, 2), 42);
    final_param_data(stmt);

    let (return_code, _) = param_data(stmt);
    assert_hy010_stmt(
        stmt,
        "SQLParamData after the streamed phase completed",
        return_code,
    );
    assert_eq!(more_results(stmt), SQL_NO_DATA);

    free_statement(env, dbc, stmt);
}

#[test]
fn streamed_parameter_discards_unread_remainder_on_next_param_data() {
    let _config = new_config();
    let (env, dbc, stmt) = statement_with_env();
    let mut token1: i32 = 0;
    let token1_address = std::ptr::from_mut(&mut token1) as usize;
    assert_eq!(
        bind_parameter(
            stmt,
            1,
            SQL_PARAM_OUTPUT_STREAM,
            SQL_C_CHAR,
            SQL_TYPE_VARCHAR,
            64,
            0,
            std::ptr::from_mut(&mut token1).cast(),
            64,
            std::ptr::null_mut(),
        ),
        SQL_SUCCESS,
        "bind text stream 1: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    let mut token2: i32 = 0;
    let token2_address = std::ptr::from_mut(&mut token2) as usize;
    assert_eq!(
        bind_parameter(
            stmt,
            2,
            SQL_PARAM_OUTPUT_STREAM,
            SQL_C_CHAR,
            SQL_TYPE_VARCHAR,
            64,
            0,
            std::ptr::from_mut(&mut token2).cast(),
            64,
            std::ptr::null_mut(),
        ),
        SQL_SUCCESS,
        "bind text stream 2: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );

    let mut name_query = NAME_QUERY.to_vec();
    assert_eq!(
        exec_direct(stmt, Some(name_query.as_mut_slice()), NTS),
        SQL_SUCCESS,
        "exec_direct: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(fetch(stmt), SQL_SUCCESS);
    assert_eq!(more_results(stmt), SQL_PARAM_DATA_AVAILABLE);

    expect_token(stmt, token1_address);
    let (return_code, text, indicator) = get_data(stmt, 1, SQL_C_CHAR, 4);
    assert_eq!(
        (return_code, text.as_deref(), indicator),
        (SQL_SUCCESS_WITH_INFO, Some("out"), Some(8))
    );
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "01004", "partial text read");

    expect_token(stmt, token2_address);
    let (return_code, _, _) = get_data(stmt, 1, SQL_C_CHAR, 64);
    assert_eq!(return_code, SQL_NO_DATA, "discarded parameter 1");
    let (return_code, text, indicator) = get_data(stmt, 2, SQL_C_CHAR, 64);
    assert_eq!(
        (return_code, text.as_deref(), indicator),
        (SQL_SUCCESS, Some("output-2"), Some(8))
    );
    final_param_data(stmt);

    free_statement(env, dbc, stmt);
}

#[test]
fn streamed_output_absent_record_is_skipped() {
    let _config = new_config();
    let (env, dbc, stmt) = statement_with_env();
    let mut token1: i32 = 0;
    assert_eq!(
        bind_parameter(
            stmt,
            1,
            SQL_PARAM_OUTPUT_STREAM,
            SQL_C_TYPE_DATE,
            SQL_TYPE_DATE,
            10,
            0,
            std::ptr::from_mut(&mut token1).cast(),
            6,
            std::ptr::null_mut(),
        ),
        SQL_SUCCESS,
        "bind omitted date stream: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    let mut token2: i32 = 0;
    let token2_address = bind_streamed_integer(stmt, 2, &mut token2);

    let mut name_query = NAME_QUERY.to_vec();
    assert_eq!(
        exec_direct(stmt, Some(name_query.as_mut_slice()), NTS),
        SQL_SUCCESS,
        "exec_direct: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(fetch(stmt), SQL_SUCCESS);
    assert_eq!(more_results(stmt), SQL_PARAM_DATA_AVAILABLE);

    // The absent date record is skipped: only parameter 2 is reported.
    expect_token(stmt, token2_address);
    let (return_code, _, _) = get_data_bytes(stmt, 1, SQL_C_SLONG, 0);
    assert_eq!(return_code, SQL_ERROR);
    expect_sqlstate(
        SQL_HANDLE_STMT,
        stmt,
        "07009",
        "SQLGetData on an absent streamed parameter",
    );
    assert_eq!(slong(stmt, 2), 42);
    final_param_data(stmt);
    assert_eq!(more_results(stmt), SQL_NO_DATA);

    free_statement(env, dbc, stmt);
}

#[test]
fn streamed_null_output_is_available_and_returns_sql_null_data() {
    let _config = new_config();
    let (env, dbc, stmt) = statement_with_env();
    let mut token: i32 = 0;
    let token_address = bind_streamed_integer(stmt, 1, &mut token);

    let mut query = NAME_QUERY_NULL.to_vec();
    assert_eq!(
        exec_direct(stmt, Some(query.as_mut_slice()), NTS),
        SQL_SUCCESS,
        "exec_direct: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(fetch(stmt), SQL_SUCCESS);
    assert_eq!(more_results(stmt), SQL_PARAM_DATA_AVAILABLE);
    expect_token(stmt, token_address);

    // A null output with a null indicator is 22002 and leaves the cell
    // unconsumed.
    let mut buffer = [0xAAu8; 4];
    let return_code = raw_get_data(
        stmt,
        1,
        SQL_C_SLONG,
        buffer.as_mut_ptr().cast(),
        4,
        std::ptr::null_mut(),
    );
    assert_eq!(return_code, SQL_ERROR);
    expect_sqlstate(
        SQL_HANDLE_STMT,
        stmt,
        "22002",
        "NULL streamed output without an indicator",
    );
    assert_eq!(buffer, [0xAAu8; 4]);

    // With an indicator the same parameter returns SQL_NULL_DATA and leaves
    // the data buffer untouched.
    let mut indicator: SQLLEN = 0;
    let return_code = raw_get_data(
        stmt,
        1,
        SQL_C_SLONG,
        buffer.as_mut_ptr().cast(),
        4,
        &mut indicator,
    );
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(indicator, SQL_NULL_DATA);
    assert_eq!(buffer, [0xAAu8; 4]);

    let (return_code, _, _) = get_data_bytes(stmt, 1, SQL_C_SLONG, 0);
    assert_eq!(return_code, SQL_NO_DATA, "NULL parameter consumed");
    final_param_data(stmt);
    assert_eq!(more_results(stmt), SQL_NO_DATA);

    free_statement(env, dbc, stmt);
}

#[test]
fn sql_param_data_token_pointer_and_phase_errors() {
    let _config = new_config();
    let (env, dbc, stmt) = statement_with_env();
    let mut token: i32 = 0;
    let token_address = bind_streamed_integer(stmt, 1, &mut token);

    let mut name_query = NAME_QUERY.to_vec();
    assert_eq!(
        exec_direct(stmt, Some(name_query.as_mut_slice()), NTS),
        SQL_SUCCESS,
        "exec_direct: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(fetch(stmt), SQL_SUCCESS);
    assert_eq!(more_results(stmt), SQL_PARAM_DATA_AVAILABLE);

    // SQLGetData before a token.
    let (return_code, _, _) = get_data_bytes(stmt, 1, SQL_C_SLONG, 0);
    assert_hy010_stmt(stmt, "SQLGetData before a token", return_code);

    // A null ValuePtrPtr during the streamed phase is HY009 and does not end
    // the phase.
    let return_code = raw_param_data(stmt, std::ptr::null_mut());
    assert_eq!(return_code, SQL_ERROR);
    expect_sqlstate(
        SQL_HANDLE_STMT,
        stmt,
        "HY009",
        "SQLParamData with a null ValuePtrPtr",
    );
    expect_token(stmt, token_address);

    // Ordinal 0 and an ordinal that is not current are 07009.
    let (return_code, _, _) = get_data_bytes(stmt, 0, SQL_C_SLONG, 0);
    assert_eq!(return_code, SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "07009", "SQLGetData ordinal 0");
    let (return_code, _, _) = get_data_bytes(stmt, 2, SQL_C_SLONG, 0);
    assert_eq!(return_code, SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "07009", "SQLGetData wrong ordinal");

    assert_eq!(slong(stmt, 1), 41);
    final_param_data(stmt);

    // Outside the data-at-execution and streamed phases SQLParamData is HY010,
    // even with a null ValuePtrPtr.
    let return_code = raw_param_data(stmt, std::ptr::null_mut());
    assert_hy010_stmt(stmt, "SQLParamData outside the phase (null)", return_code);
    let (return_code, _) = param_data(stmt);
    assert_hy010_stmt(stmt, "SQLParamData outside the phase", return_code);

    free_statement(env, dbc, stmt);
}

#[test]
fn streamed_parameter_sql_get_data_conversion_matrix() {
    let _config = new_config();
    let (env, dbc, stmt) = statement_with_env();
    assert_eq!(free_handle(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);

    // Text part read, continuation, and wide UTF-16LE.
    with_streamed_result(
        dbc,
        NAME_QUERY,
        1,
        SQL_C_CHAR,
        SQL_TYPE_VARCHAR,
        64,
        1,
        |stmt| {
            let (return_code, text, indicator) = get_data(stmt, 1, SQL_C_CHAR, 4);
            assert_eq!(
                (return_code, text.as_deref(), indicator),
                (SQL_SUCCESS_WITH_INFO, Some("out"), Some(8))
            );
            expect_sqlstate(SQL_HANDLE_STMT, stmt, "01004", "text part read");
            let (return_code, text, indicator) = get_data(stmt, 1, SQL_C_CHAR, 8);
            assert_eq!(
                (return_code, text.as_deref(), indicator),
                (SQL_SUCCESS, Some("put-1"), Some(5))
            );
        },
    );
    with_streamed_result(
        dbc,
        NAME_QUERY,
        1,
        SQL_C_CHAR,
        SQL_TYPE_VARCHAR,
        64,
        64,
        |stmt| {
            let (return_code, indicator, bytes) = get_data_bytes(stmt, 1, SQL_C_WCHAR, 64);
            assert_eq!((return_code, indicator), (SQL_SUCCESS, 16));
            let expected = [
                b'o', 0, b'u', 0, b't', 0, b'p', 0, b'u', 0, b't', 0, b'-', 0, b'1', 0, 0, 0,
            ];
            assert_eq!(&bytes[..expected.len()], &expected);
        },
    );

    // Binary part read and continuation.
    with_streamed_result(
        dbc,
        NAME_QUERY,
        1,
        SQL_C_BINARY,
        SQL_VARBINARY,
        8,
        8,
        |stmt| {
            let (return_code, indicator, bytes) = get_data_bytes(stmt, 1, SQL_C_BINARY, 1);
            assert_eq!(
                (return_code, indicator, bytes[0]),
                (SQL_SUCCESS_WITH_INFO, 2, 0x01)
            );
            expect_sqlstate(SQL_HANDLE_STMT, stmt, "01004", "binary part read");
            let (return_code, indicator, bytes) = get_data_bytes(stmt, 1, SQL_C_BINARY, 8);
            assert_eq!((return_code, indicator, bytes[0]), (SQL_SUCCESS, 1, 0x02));
        },
    );

    // Integer with SQL_C_DEFAULT resolves to SQL_C_SLONG.
    with_streamed_result(
        dbc,
        NAME_QUERY,
        1,
        SQL_C_SLONG,
        SQL_INTEGER,
        10,
        4,
        |stmt| {
            let (return_code, indicator, bytes) = get_data_bytes(stmt, 1, SQL_C_DEFAULT, 64);
            assert_eq!((return_code, indicator), (SQL_SUCCESS, 4));
            assert_eq!(&bytes[..4], 41i32.to_le_bytes().as_slice());
        },
    );

    // Decimal 12.5: SQL_C_DEFAULT is character text; SQL_C_NUMERIC discards
    // the fraction with 01S07.
    with_streamed_result(
        dbc,
        NAME_QUERY,
        1,
        SQL_C_CHAR,
        SQL_TYPE_DECIMAL,
        10,
        64,
        |stmt| {
            let (return_code, text, indicator) = get_data(stmt, 1, SQL_C_DEFAULT, 64);
            assert_eq!(
                (return_code, text.as_deref(), indicator),
                (SQL_SUCCESS, Some("12.5"), Some(4))
            );
        },
    );
    with_streamed_result(
        dbc,
        NAME_QUERY,
        1,
        SQL_C_CHAR,
        SQL_TYPE_DECIMAL,
        10,
        64,
        |stmt| {
            let (return_code, indicator, bytes) = get_data_bytes(stmt, 1, SQL_C_NUMERIC, 0);
            assert_eq!(return_code, SQL_SUCCESS_WITH_INFO);
            expect_sqlstate(SQL_HANDLE_STMT, stmt, "01S07", "decimal numeric fraction");
            assert_eq!(indicator, 19);
            assert_eq!(
                bytes.as_slice(),
                &[38, 0, 1, 12, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]
            );
        },
    );

    // Double 2.5 to SQL_C_SLONG truncates the fraction with 01S07.
    with_streamed_result(
        dbc,
        NAME_QUERY,
        1,
        SQL_C_DOUBLE,
        SQL_DOUBLE,
        15,
        8,
        |stmt| {
            let (return_code, indicator, bytes) = get_data_bytes(stmt, 1, SQL_C_SLONG, 0);
            assert_eq!(return_code, SQL_SUCCESS_WITH_INFO);
            expect_sqlstate(SQL_HANDLE_STMT, stmt, "01S07", "double fraction");
            assert_eq!(indicator, 4);
            assert_eq!(&bytes[..4], 2i32.to_le_bytes().as_slice());
        },
    );

    // Timestamp 2024-01-02 03:04:05 to SQL_C_TYPE_DATE truncates the time with
    // 01S07.
    with_streamed_result(
        dbc,
        NAME_QUERY,
        1,
        SQL_C_TYPE_TIMESTAMP,
        SQL_TYPE_TIMESTAMP,
        23,
        16,
        |stmt| {
            let (return_code, indicator, bytes) = get_data_bytes(stmt, 1, SQL_C_TYPE_DATE, 0);
            assert_eq!(return_code, SQL_SUCCESS_WITH_INFO);
            expect_sqlstate(SQL_HANDLE_STMT, stmt, "01S07", "timestamp date truncation");
            assert_eq!(indicator, 6);
            assert_eq!(&bytes[..6], &[0xe8, 0x07, 0x01, 0x00, 0x02, 0x00]);
        },
    );

    // An undefined source/target pair is 07006.
    with_streamed_result(
        dbc,
        NAME_QUERY,
        1,
        SQL_C_SLONG,
        SQL_INTEGER,
        10,
        4,
        |stmt| {
            let (return_code, _, _) = get_data_bytes(stmt, 1, SQL_C_TYPE_DATE, 0);
            assert_eq!(return_code, SQL_ERROR);
            expect_sqlstate(SQL_HANDLE_STMT, stmt, "07006", "integer to date");
        },
    );

    // Integer 240 (40 + parameter 200) to SQL_C_STINYINT loses whole digits.
    with_streamed_result(
        dbc,
        NAME_QUERY,
        200,
        SQL_C_SLONG,
        SQL_INTEGER,
        10,
        4,
        |stmt| {
            let (return_code, _, _) = get_data_bytes(stmt, 200, SQL_C_STINYINT, 0);
            assert_eq!(return_code, SQL_ERROR);
            expect_sqlstate(SQL_HANDLE_STMT, stmt, "22003", "integer 240 to STINYINT");
        },
    );

    assert_eq!(disconnect(dbc), SQL_SUCCESS);
    assert_eq!(free_handle(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
    assert_eq!(free_handle(SQL_HANDLE_ENV, env), SQL_SUCCESS);
}

#[test]
fn streamed_parameter_sql_get_data_target_rules() {
    let _config = new_config();
    let (env, dbc, stmt) = statement_with_env();
    assert_eq!(free_handle(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);

    // SQL_APD_TYPE on an integer binding resolves to SQL_C_SLONG; the failing
    // target rules do not consume the parameter.
    with_streamed_result(
        dbc,
        NAME_QUERY,
        1,
        SQL_C_SLONG,
        SQL_INTEGER,
        10,
        4,
        |stmt| {
            let (return_code, _, _) = get_data_bytes(stmt, 1, SQL_ARD_TYPE, 0);
            assert_eq!(return_code, SQL_ERROR);
            expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY003", "SQL_ARD_TYPE");
            let (return_code, _, _) = get_data_bytes(stmt, 1, 9999, 0);
            assert_eq!(return_code, SQL_ERROR);
            expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY003", "unknown target type");
            let (return_code, _, _) = get_data_bytes(stmt, 1, SQL_C_CHAR, -1);
            assert_eq!(return_code, SQL_ERROR);
            expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY090", "negative buffer length");
            let mut indicator: SQLLEN = 0;
            let return_code = raw_get_data(
                stmt,
                1,
                SQL_C_SLONG,
                std::ptr::null_mut(),
                4,
                &mut indicator,
            );
            assert_eq!(return_code, SQL_ERROR);
            expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY009", "null target pointer");
            let (return_code, indicator, bytes) = get_data_bytes(stmt, 1, SQL_APD_TYPE, 0);
            assert_eq!((return_code, indicator), (SQL_SUCCESS, 4));
            assert_eq!(&bytes[..4], 41i32.to_le_bytes().as_slice());
            let (return_code, _, _) = get_data_bytes(stmt, 1, SQL_C_SLONG, 0);
            assert_eq!(return_code, SQL_NO_DATA);
        },
    );

    // A character binding with SQL_APD_TYPE uses the SQLGetData buffer length
    // (4) rather than the binding buffer length (1).
    with_streamed_result(
        dbc,
        NAME_QUERY,
        1,
        SQL_C_CHAR,
        SQL_TYPE_VARCHAR,
        64,
        1,
        |stmt| {
            let (return_code, text, indicator) = get_data(stmt, 1, SQL_APD_TYPE, 4);
            assert_eq!(
                (return_code, text.as_deref(), indicator),
                (SQL_SUCCESS_WITH_INFO, Some("out"), Some(8))
            );
            expect_sqlstate(
                SQL_HANDLE_STMT,
                stmt,
                "01004",
                "SQL_APD_TYPE character part read",
            );
            let (return_code, text, indicator) = get_data(stmt, 1, SQL_APD_TYPE, 64);
            assert_eq!(
                (return_code, text.as_deref(), indicator),
                (SQL_SUCCESS, Some("put-1"), Some(5))
            );
        },
    );

    assert_eq!(disconnect(dbc), SQL_SUCCESS);
    assert_eq!(free_handle(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
    assert_eq!(free_handle(SQL_HANDLE_ENV, env), SQL_SUCCESS);
}

#[test]
fn sql_more_results_drains_batch_before_streamed_output() {
    let _config = new_config();
    let (env, dbc, stmt) = statement_with_env();
    let mut token: i32 = 0;
    let token_address = bind_streamed_integer(stmt, 1, &mut token);

    let mut batch = BATCH_QUERY.to_vec();
    assert_eq!(
        exec_direct(stmt, Some(batch.as_mut_slice()), NTS),
        SQL_SUCCESS,
        "exec_direct: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(fetch(stmt), SQL_SUCCESS);
    assert_eq!(
        more_results(stmt),
        SQL_SUCCESS,
        "second batch result: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(fetch(stmt), SQL_SUCCESS);
    assert_eq!(more_results(stmt), SQL_PARAM_DATA_AVAILABLE);
    expect_token(stmt, token_address);
    assert_eq!(slong(stmt, 1), 41);
    final_param_data(stmt);
    assert_eq!(more_results(stmt), SQL_NO_DATA);

    free_statement(env, dbc, stmt);
}

#[test]
fn sql_more_results_during_streamed_phase_discards_outputs() {
    let _config = new_config();
    let (env, dbc, stmt) = statement_with_env();
    let mut token1: i32 = 0;
    let token1_address = bind_streamed_integer(stmt, 1, &mut token1);
    let mut token2: i32 = 0;
    let _ = bind_streamed_integer(stmt, 2, &mut token2);
    let mut bound_output: i32 = 0;
    let mut bound_indicator: SQLLEN = 0;
    bind_bound_output_integer(stmt, 3, &mut bound_output, &mut bound_indicator);

    let mut name_query = NAME_QUERY.to_vec();
    assert_eq!(
        exec_direct(stmt, Some(name_query.as_mut_slice()), NTS),
        SQL_SUCCESS,
        "exec_direct: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(fetch(stmt), SQL_SUCCESS);
    assert_eq!(more_results(stmt), SQL_PARAM_DATA_AVAILABLE);
    expect_token(stmt, token1_address);
    assert_eq!(bound_output, 0, "deferred bound output is untouched");
    assert_eq!(bound_indicator, 0);

    assert_eq!(more_results(stmt), SQL_NO_DATA);
    assert_eq!(bound_output, 0, "discarded outputs do not write back");
    assert_eq!(bound_indicator, 0);
    assert_hy010_stmt(
        stmt,
        "SQLParamData after SQLMoreResults discarded the streamed phase",
        param_data(stmt).0,
    );

    free_statement(env, dbc, stmt);
}

#[test]
fn deferred_bound_output_write_back_at_final_sql_param_data() {
    let _config = new_config();
    let (env, dbc, setup) = statement_with_env();
    create_echo_procedure(setup);
    assert_eq!(free_handle(SQL_HANDLE_STMT, setup), SQL_SUCCESS);

    // Echo: kind-8 DAE input parameter 1 + bound kind-4 output parameter 2.
    {
        let (return_code, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
        assert_eq!(return_code, SQL_SUCCESS);
        let mut call = CALL_ECHO_PROCEDURE.to_vec();
        assert_eq!(
            prepare(stmt, Some(call.as_mut_slice()), NTS),
            SQL_SUCCESS,
            "prepare: {}",
            diagnostics(SQL_HANDLE_STMT, stmt)
        );
        let mut token1: i32 = 0;
        let token1_address = std::ptr::from_mut(&mut token1) as usize;
        let mut dae: SQLLEN = SQL_DATA_AT_EXEC;
        assert_eq!(
            bind_parameter(
                stmt,
                1,
                SQL_PARAM_INPUT_OUTPUT_STREAM,
                SQL_C_CHAR,
                SQL_INTEGER,
                10,
                0,
                std::ptr::from_mut(&mut token1).cast(),
                0,
                &mut dae,
            ),
            SQL_SUCCESS,
            "bind kind 8 DAE: {}",
            diagnostics(SQL_HANDLE_STMT, stmt)
        );
        let mut output: i32 = 0;
        let mut output_indicator: SQLLEN = 0;
        bind_bound_output_integer(stmt, 2, &mut output, &mut output_indicator);

        assert_eq!(
            execute(stmt),
            SQL_NEED_DATA,
            "execute: {}",
            diagnostics(SQL_HANDLE_STMT, stmt)
        );
        assert_eq!(output, 0, "bound output untouched at execute");
        assert_eq!(output_indicator, 0);
        let (return_code, token) = param_data(stmt);
        assert_eq!(return_code, SQL_NEED_DATA);
        assert_eq!(token, token1_address);
        assert_eq!(put_data(stmt, Some(b"3"), 1), SQL_SUCCESS);
        let (return_code, _) = param_data(stmt);
        assert_eq!(
            return_code,
            SQL_PARAM_DATA_AVAILABLE,
            "final DAE SQLParamData: {}",
            diagnostics(SQL_HANDLE_STMT, stmt)
        );
        assert_eq!(output, 0, "bound output untouched at final DAE");
        assert_eq!(output_indicator, 0);
        expect_token(stmt, token1_address);
        assert_eq!(slong(stmt, 1), 41);
        final_param_data(stmt);
        assert_eq!(output, 4, "echo bound output");
        assert_eq!(output_indicator, 4);
        assert_eq!(free_handle(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
    }

    // Modeled query: kind-16 streamed parameter 1 + bound kind-4 parameter 2.
    {
        let (return_code, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
        assert_eq!(return_code, SQL_SUCCESS);
        let mut token: i32 = 0;
        let token_address = bind_streamed_integer(stmt, 1, &mut token);
        let mut output: i32 = 0;
        let mut output_indicator: SQLLEN = 0;
        bind_bound_output_integer(stmt, 2, &mut output, &mut output_indicator);

        let mut name_query = NAME_QUERY.to_vec();
        assert_eq!(
            exec_direct(stmt, Some(name_query.as_mut_slice()), NTS),
            SQL_SUCCESS,
            "exec_direct: {}",
            diagnostics(SQL_HANDLE_STMT, stmt)
        );
        assert_eq!(output, 0, "bound output untouched at execute");
        assert_eq!(output_indicator, 0);
        assert_eq!(fetch(stmt), SQL_SUCCESS);
        assert_eq!(more_results(stmt), SQL_PARAM_DATA_AVAILABLE);
        assert_eq!(output, 0, "bound output untouched in streamed phase");
        assert_eq!(output_indicator, 0);
        expect_token(stmt, token_address);
        assert_eq!(slong(stmt, 1), 41);
        final_param_data(stmt);
        assert_eq!(output, 42, "modeled bound output");
        assert_eq!(output_indicator, 4);
        assert_eq!(free_handle(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
    }

    assert_eq!(disconnect(dbc), SQL_SUCCESS);
    assert_eq!(free_handle(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
    assert_eq!(free_handle(SQL_HANDLE_ENV, env), SQL_SUCCESS);
}

#[test]
fn deferred_bound_output_warning_and_error_at_final_sql_param_data() {
    let _config = new_config();
    let (env, dbc, stmt) = statement_with_env();
    free_statement(env, dbc, stmt);

    // Warning: a 4-byte character buffer truncates "output-2" with 01004.
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (return_code, warning_stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(return_code, SQL_SUCCESS);
    // Bind parameter 2 as a 4-byte character output.
    let mut token: i32 = 0;
    let token_address = bind_streamed_integer(warning_stmt, 1, &mut token);
    let mut buffer = [0xAAu8; 4];
    let mut indicator: SQLLEN = 0;
    assert_eq!(
        bind_parameter(
            warning_stmt,
            2,
            SQL_PARAM_OUTPUT,
            SQL_C_CHAR,
            SQL_TYPE_VARCHAR,
            64,
            0,
            buffer.as_mut_ptr().cast(),
            4,
            &mut indicator,
        ),
        SQL_SUCCESS,
        "bind truncated char output: {}",
        diagnostics(SQL_HANDLE_STMT, warning_stmt)
    );
    let mut name_query = NAME_QUERY.to_vec();
    assert_eq!(
        exec_direct(warning_stmt, Some(name_query.as_mut_slice()), NTS),
        SQL_SUCCESS
    );
    assert_eq!(fetch(warning_stmt), SQL_SUCCESS);
    assert_eq!(more_results(warning_stmt), SQL_PARAM_DATA_AVAILABLE);
    expect_token(warning_stmt, token_address);
    assert_eq!(slong(warning_stmt, 1), 41);
    assert_eq!(buffer, [0xAAu8; 4], "buffer untouched before write-back");
    let mut sentinel = SENTINEL_ADDRESS as SQLPOINTER;
    let return_code = raw_param_data(warning_stmt, &mut sentinel);
    assert_eq!(
        return_code,
        SQL_SUCCESS_WITH_INFO,
        "truncating final SQLParamData: {}",
        diagnostics(SQL_HANDLE_STMT, warning_stmt)
    );
    expect_sqlstate(
        SQL_HANDLE_STMT,
        warning_stmt,
        "01004",
        "deferred bound output truncation",
    );
    assert_eq!(sentinel as usize, SENTINEL_ADDRESS);
    assert_eq!(&buffer[..4], b"out\0");
    assert_eq!(indicator, 8, "truncated converted length");
    assert_eq!(free_handle(SQL_HANDLE_STMT, warning_stmt), SQL_SUCCESS);
    assert_eq!(disconnect(dbc), SQL_SUCCESS);
    assert_eq!(free_handle(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
    assert_eq!(free_handle(SQL_HANDLE_ENV, env), SQL_SUCCESS);

    // Error: text "output-2" to SQL_C_SLONG/SQL_VARCHAR is 22018 at final
    // SQLParamData, and the output buffer stays untouched.
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (return_code, error_stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(return_code, SQL_SUCCESS);
    let mut token: i32 = 0;
    let token_address = bind_streamed_integer(error_stmt, 1, &mut token);
    let mut output: i32 = 0;
    let mut output_indicator: SQLLEN = 0;
    assert_eq!(
        bind_parameter(
            error_stmt,
            2,
            SQL_PARAM_OUTPUT,
            SQL_C_SLONG,
            SQL_TYPE_VARCHAR,
            64,
            0,
            std::ptr::from_mut(&mut output).cast(),
            4,
            std::ptr::from_mut(&mut output_indicator),
        ),
        SQL_SUCCESS,
        "bind conversion-error output: {}",
        diagnostics(SQL_HANDLE_STMT, error_stmt)
    );
    let mut name_query = NAME_QUERY.to_vec();
    assert_eq!(
        exec_direct(error_stmt, Some(name_query.as_mut_slice()), NTS),
        SQL_SUCCESS
    );
    assert_eq!(fetch(error_stmt), SQL_SUCCESS);
    assert_eq!(more_results(error_stmt), SQL_PARAM_DATA_AVAILABLE);
    expect_token(error_stmt, token_address);
    assert_eq!(slong(error_stmt, 1), 41);
    let mut sentinel = SENTINEL_ADDRESS as SQLPOINTER;
    let return_code = raw_param_data(error_stmt, &mut sentinel);
    assert_eq!(return_code, SQL_ERROR);
    expect_sqlstate(
        SQL_HANDLE_STMT,
        error_stmt,
        "22018",
        "deferred bound output conversion error",
    );
    assert_eq!(sentinel as usize, SENTINEL_ADDRESS);
    assert_eq!(output, 0, "failed write-back must not modify the buffer");
    assert_eq!(output_indicator, 0);

    free_statement(env, dbc, error_stmt);
}

#[test]
fn deferred_bound_output_absent_and_null_at_final_sql_param_data() {
    let _config = new_config();

    // Absent record for parameter 2: SQL_NULL_DATA and untouched buffer.
    let env_absent = alloc_env();
    let dbc_absent = alloc_connect(env_absent);
    connect(dbc_absent);
    let (return_code, absent_stmt) = alloc_handle(SQL_HANDLE_STMT, dbc_absent);
    assert_eq!(return_code, SQL_SUCCESS);
    let mut token: i32 = 0;
    let token_address = bind_streamed_integer(absent_stmt, 1, &mut token);
    let mut date_buffer = [0xAAu8; 6];
    let mut indicator: SQLLEN = 0;
    assert_eq!(
        bind_parameter(
            absent_stmt,
            2,
            SQL_PARAM_OUTPUT,
            SQL_C_TYPE_DATE,
            SQL_TYPE_DATE,
            10,
            0,
            date_buffer.as_mut_ptr().cast(),
            6,
            &mut indicator,
        ),
        SQL_SUCCESS,
        "bind absent date output: {}",
        diagnostics(SQL_HANDLE_STMT, absent_stmt)
    );
    let mut name_query = NAME_QUERY.to_vec();
    assert_eq!(
        exec_direct(absent_stmt, Some(name_query.as_mut_slice()), NTS),
        SQL_SUCCESS
    );
    assert_eq!(fetch(absent_stmt), SQL_SUCCESS);
    assert_eq!(more_results(absent_stmt), SQL_PARAM_DATA_AVAILABLE);
    expect_token(absent_stmt, token_address);
    assert_eq!(slong(absent_stmt, 1), 41);
    final_param_data(absent_stmt);
    assert_eq!(indicator, SQL_NULL_DATA);
    assert_eq!(date_buffer, [0xAAu8; 6]);
    free_statement(env_absent, dbc_absent, absent_stmt);

    // Explicit NULL record for parameter 2: SQL_NULL_DATA and untouched buffer.
    let env_null = alloc_env();
    let dbc_null = alloc_connect(env_null);
    connect(dbc_null);
    let (return_code, null_stmt) = alloc_handle(SQL_HANDLE_STMT, dbc_null);
    assert_eq!(return_code, SQL_SUCCESS);
    let mut token: i32 = 0;
    let token_address = bind_streamed_integer(null_stmt, 1, &mut token);
    let mut output: i32 = 0x1234_5678;
    let mut output_indicator: SQLLEN = 0;
    bind_bound_output_integer(null_stmt, 2, &mut output, &mut output_indicator);
    let mut null_query = NAME_QUERY_NULL.to_vec();
    assert_eq!(
        exec_direct(null_stmt, Some(null_query.as_mut_slice()), NTS),
        SQL_SUCCESS
    );
    assert_eq!(fetch(null_stmt), SQL_SUCCESS);
    assert_eq!(more_results(null_stmt), SQL_PARAM_DATA_AVAILABLE);
    expect_token(null_stmt, token_address);
    let (return_code, null_indicator, _) = get_data_bytes(null_stmt, 1, SQL_C_SLONG, 0);
    assert_eq!((return_code, null_indicator), (SQL_SUCCESS, SQL_NULL_DATA));
    final_param_data(null_stmt);
    assert_eq!(output_indicator, SQL_NULL_DATA);
    assert_eq!(
        output, 0x1234_5678,
        "NULL output leaves the buffer untouched"
    );
    free_statement(env_null, dbc_null, null_stmt);
}

#[test]
fn bound_output_write_back_is_immediate_without_streamed_kinds() {
    let _config = new_config();
    let (env, dbc, stmt) = statement_with_env();
    let mut output: i32 = 0;
    let mut output_indicator: SQLLEN = 0;
    bind_bound_output_integer(stmt, 1, &mut output, &mut output_indicator);

    let mut name_query = NAME_QUERY.to_vec();
    assert_eq!(
        exec_direct(stmt, Some(name_query.as_mut_slice()), NTS),
        SQL_SUCCESS,
        "exec_direct: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(output, 41, "output written at execute");
    assert_eq!(output_indicator, 4);
    assert_eq!(fetch(stmt), SQL_SUCCESS);
    assert_eq!(more_results(stmt), SQL_NO_DATA);
    assert_hy010_stmt(
        stmt,
        "SQLParamData with no streamed phase",
        param_data(stmt).0,
    );

    free_statement(env, dbc, stmt);
}

#[test]
fn streamed_output_cancel_ends_the_phase_without_write_back() {
    let config = new_config();
    let (env, dbc, stmt) = statement_with_env();
    free_statement(env, dbc, stmt);

    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);

    // SQLCancel while SQL_PARAM_DATA_AVAILABLE is outstanding.
    let (return_code, first) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(return_code, SQL_SUCCESS);
    let mut token: i32 = 0;
    let _ = bind_streamed_integer(first, 1, &mut token);
    let mut output: i32 = 0;
    let mut output_indicator: SQLLEN = 0;
    bind_bound_output_integer(first, 2, &mut output, &mut output_indicator);
    let mut name_query = NAME_QUERY.to_vec();
    assert_eq!(
        exec_direct(first, Some(name_query.as_mut_slice()), NTS),
        SQL_SUCCESS
    );
    assert_eq!(fetch(first), SQL_SUCCESS);
    assert_eq!(more_results(first), SQL_PARAM_DATA_AVAILABLE);
    let before = config.reported();
    assert_eq!(cancel(first), SQL_SUCCESS);
    assert_eq!(config.reported(), before, "SQLCancel sends no request");
    assert_eq!(output, 0, "cancelled phase writes no bound output");
    assert_eq!(output_indicator, 0);
    assert_hy010_stmt(first, "SQLParamData after SQLCancel", param_data(first).0);
    assert_eq!(free_handle(SQL_HANDLE_STMT, first), SQL_SUCCESS);

    // SQLCancelHandle after a token was reported but before completion.
    let (return_code, second) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(return_code, SQL_SUCCESS);
    let mut token: i32 = 0;
    let token_address = bind_streamed_integer(second, 1, &mut token);
    let mut output: i32 = 0;
    let mut output_indicator: SQLLEN = 0;
    bind_bound_output_integer(second, 2, &mut output, &mut output_indicator);
    let mut name_query = NAME_QUERY.to_vec();
    assert_eq!(
        exec_direct(second, Some(name_query.as_mut_slice()), NTS),
        SQL_SUCCESS
    );
    assert_eq!(fetch(second), SQL_SUCCESS);
    assert_eq!(more_results(second), SQL_PARAM_DATA_AVAILABLE);
    expect_token(second, token_address);
    let before = config.reported();
    assert_eq!(cancel_handle(SQL_HANDLE_STMT, second), SQL_SUCCESS);
    assert_eq!(
        config.reported(),
        before,
        "SQLCancelHandle sends no request"
    );
    assert_eq!(output, 0, "cancelled phase writes no bound output");
    assert_eq!(output_indicator, 0);
    assert_hy010_stmt(
        second,
        "SQLParamData after SQLCancelHandle",
        param_data(second).0,
    );
    assert_eq!(free_handle(SQL_HANDLE_STMT, second), SQL_SUCCESS);

    assert_eq!(disconnect(dbc), SQL_SUCCESS);
    assert_eq!(free_handle(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
    assert_eq!(free_handle(SQL_HANDLE_ENV, env), SQL_SUCCESS);
}

#[test]
fn streamed_output_close_drop_and_free_discard_without_write_back() {
    let _config = new_config();
    let (env, dbc, stmt) = statement_with_env();
    free_statement(env, dbc, stmt);

    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);

    // SQLCloseCursor with an open cursor (execute returned a result set and
    // the streamed outputs are pending): the normal close succeeds and
    // discards them.
    {
        let (return_code, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
        assert_eq!(return_code, SQL_SUCCESS);
        let mut token: i32 = 0;
        let _ = bind_streamed_integer(stmt, 1, &mut token);
        let mut output: i32 = 0;
        let mut output_indicator: SQLLEN = 0;
        bind_bound_output_integer(stmt, 2, &mut output, &mut output_indicator);
        let mut name_query = NAME_QUERY.to_vec();
        assert_eq!(
            exec_direct(stmt, Some(name_query.as_mut_slice()), NTS),
            SQL_SUCCESS
        );
        assert_eq!(fetch(stmt), SQL_SUCCESS);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        assert_eq!(output, 0, "SQLCloseCursor discards without write-back");
        assert_eq!(output_indicator, 0);
        assert_eq!(more_results(stmt), SQL_NO_DATA);
        assert_eq!(output, 0);
        assert_hy010_stmt(
            stmt,
            "SQLParamData after SQLCloseCursor",
            param_data(stmt).0,
        );
        assert_eq!(free_handle(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
    }

    // SQLFreeStmt(SQL_CLOSE) during the streamed phase discards.
    {
        let (return_code, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
        assert_eq!(return_code, SQL_SUCCESS);
        let mut token: i32 = 0;
        let _ = bind_streamed_integer(stmt, 1, &mut token);
        let mut output: i32 = 0;
        let mut output_indicator: SQLLEN = 0;
        bind_bound_output_integer(stmt, 2, &mut output, &mut output_indicator);
        let mut name_query = NAME_QUERY.to_vec();
        assert_eq!(
            exec_direct(stmt, Some(name_query.as_mut_slice()), NTS),
            SQL_SUCCESS
        );
        assert_eq!(fetch(stmt), SQL_SUCCESS);
        assert_eq!(more_results(stmt), SQL_PARAM_DATA_AVAILABLE);
        assert_eq!(free_stmt(stmt, SQL_CLOSE), SQL_SUCCESS);
        assert_eq!(output, 0, "SQLFreeStmt(SQL_CLOSE) writes no bound output");
        assert_eq!(output_indicator, 0);
        assert_hy010_stmt(stmt, "SQLParamData after SQL_CLOSE", param_data(stmt).0);
        assert_eq!(free_handle(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
    }

    // SQLCloseCursor during the streamed phase is allowed and returns its
    // normal no-cursor code (24000); the pending outputs are discarded.
    {
        let (return_code, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
        assert_eq!(return_code, SQL_SUCCESS);
        let mut token: i32 = 0;
        let _ = bind_streamed_integer(stmt, 1, &mut token);
        let mut output: i32 = 0;
        let mut output_indicator: SQLLEN = 0;
        bind_bound_output_integer(stmt, 2, &mut output, &mut output_indicator);
        let mut name_query = NAME_QUERY.to_vec();
        assert_eq!(
            exec_direct(stmt, Some(name_query.as_mut_slice()), NTS),
            SQL_SUCCESS
        );
        assert_eq!(fetch(stmt), SQL_SUCCESS);
        assert_eq!(more_results(stmt), SQL_PARAM_DATA_AVAILABLE);
        assert_eq!(close_cursor(stmt), SQL_ERROR);
        expect_sqlstate(
            SQL_HANDLE_STMT,
            stmt,
            "24000",
            "SQLCloseCursor during the streamed phase",
        );
        assert_eq!(output, 0, "SQLCloseCursor discards without write-back");
        assert_eq!(output_indicator, 0);
        assert_hy010_stmt(
            stmt,
            "SQLParamData after phase SQLCloseCursor",
            param_data(stmt).0,
        );
        assert_eq!(free_handle(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
    }

    // SQLFreeStmt(SQL_DROP) succeeds and invalidates the handle.
    {
        let (return_code, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
        assert_eq!(return_code, SQL_SUCCESS);
        let mut token: i32 = 0;
        let _ = bind_streamed_integer(stmt, 1, &mut token);
        let mut output: i32 = 0;
        let mut output_indicator: SQLLEN = 0;
        bind_bound_output_integer(stmt, 2, &mut output, &mut output_indicator);
        let mut name_query = NAME_QUERY.to_vec();
        assert_eq!(
            exec_direct(stmt, Some(name_query.as_mut_slice()), NTS),
            SQL_SUCCESS
        );
        assert_eq!(fetch(stmt), SQL_SUCCESS);
        assert_eq!(more_results(stmt), SQL_PARAM_DATA_AVAILABLE);
        assert_eq!(free_stmt(stmt, SQL_DROP), SQL_SUCCESS);
        assert_eq!(output, 0, "SQL_DROP writes no bound output");
        assert_eq!(output_indicator, 0);
        assert_eq!(param_data(stmt).0, SQL_INVALID_HANDLE);
    }

    // SQLFreeHandle(SQL_HANDLE_STMT) succeeds and invalidates the handle.
    {
        let (return_code, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
        assert_eq!(return_code, SQL_SUCCESS);
        let mut token: i32 = 0;
        let _ = bind_streamed_integer(stmt, 1, &mut token);
        let mut output: i32 = 0;
        let mut output_indicator: SQLLEN = 0;
        bind_bound_output_integer(stmt, 2, &mut output, &mut output_indicator);
        let mut name_query = NAME_QUERY.to_vec();
        assert_eq!(
            exec_direct(stmt, Some(name_query.as_mut_slice()), NTS),
            SQL_SUCCESS
        );
        assert_eq!(fetch(stmt), SQL_SUCCESS);
        assert_eq!(more_results(stmt), SQL_PARAM_DATA_AVAILABLE);
        assert_eq!(free_handle(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
        assert_eq!(output, 0, "SQLFreeHandle writes no bound output");
        assert_eq!(output_indicator, 0);
        assert_eq!(param_data(stmt).0, SQL_INVALID_HANDLE);
    }

    // SQLDisconnect succeeds and invalidates the statement handle.
    let (return_code, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(return_code, SQL_SUCCESS);
    let mut token: i32 = 0;
    let _ = bind_streamed_integer(stmt, 1, &mut token);
    let mut output: i32 = 0;
    let mut output_indicator: SQLLEN = 0;
    bind_bound_output_integer(stmt, 2, &mut output, &mut output_indicator);
    let mut name_query = NAME_QUERY.to_vec();
    assert_eq!(
        exec_direct(stmt, Some(name_query.as_mut_slice()), NTS),
        SQL_SUCCESS
    );
    assert_eq!(fetch(stmt), SQL_SUCCESS);
    assert_eq!(more_results(stmt), SQL_PARAM_DATA_AVAILABLE);
    assert_eq!(disconnect(dbc), SQL_SUCCESS);
    assert_eq!(output, 0, "SQLDisconnect writes no bound output");
    assert_eq!(output_indicator, 0);
    assert_eq!(param_data(stmt).0, SQL_INVALID_HANDLE);
    assert_eq!(free_handle(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
    assert_eq!(free_handle(SQL_HANDLE_ENV, env), SQL_SUCCESS);
}

#[test]
fn streamed_phase_gate_matrix() {
    let config = new_config();
    let (env, dbc, setup) = statement_with_env();
    create_echo_procedure(setup);
    assert_eq!(free_handle(SQL_HANDLE_STMT, setup), SQL_SUCCESS);

    let (return_code, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(return_code, SQL_SUCCESS);
    let mut call = CALL_ECHO_PROCEDURE.to_vec();
    assert_eq!(
        prepare(stmt, Some(call.as_mut_slice()), NTS),
        SQL_SUCCESS,
        "prepare: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    let mut input: i32 = 3;
    let mut input_indicator: SQLLEN = 4;
    bind_integer_input(stmt, 1, &mut input, &mut input_indicator);
    let mut token: i32 = 0;
    let token_address = bind_streamed_integer(stmt, 2, &mut token);
    assert_eq!(
        execute(stmt),
        SQL_PARAM_DATA_AVAILABLE,
        "execute: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );

    // Allowed host-local calls.
    let (return_code, _count) = get_diag_field(SQL_HANDLE_STMT, stmt);
    assert_eq!(return_code, SQL_SUCCESS, "SQLGetDiagField");
    let (return_code, _) = get_diag_rec(SQL_HANDLE_STMT, stmt, 1);
    assert_eq!(return_code, SQL_NO_DATA, "SQLGetDiagRec");
    let (return_code, apd) = get_stmt_attr_handle(stmt, SQL_ATTR_APP_PARAM_DESC);
    assert_eq!(return_code, SQL_SUCCESS, "SQLGetStmtAttr(APD)");
    assert!(!apd.is_null());
    let (return_code, desc_count) = get_desc_field_numeric(apd, 0, SQL_DESC_COUNT as SQLSMALLINT);
    assert_eq!(return_code, SQL_SUCCESS, "SQLGetDescField(APD count)");
    assert_eq!(desc_count, 2);
    let return_code = get_desc_rec(apd, 2, None, 0, None, None, None, None, None, None, None);
    assert_eq!(
        return_code,
        SQL_SUCCESS,
        "SQLGetDescRec: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );

    let (return_code, ard) = get_stmt_attr_handle(stmt, SQL_ATTR_APP_ROW_DESC);
    assert_eq!(return_code, SQL_SUCCESS, "SQLGetStmtAttr(ARD)");
    assert!(!ard.is_null());
    assert_eq!(
        set_desc_field_numeric(ard, 0, SQL_DESC_ARRAY_SIZE as SQLSMALLINT, 1, 0),
        SQL_SUCCESS,
        "SQLSetDescField(ARD array size)"
    );
    let mut descriptor_buffer = [0u8; 64];
    let mut descriptor_indicator: SQLLEN = 0;
    assert_eq!(
        set_desc_rec(
            ard,
            1,
            SQL_C_CHAR,
            0,
            64,
            0,
            0,
            Some(descriptor_buffer.as_mut_ptr().cast()),
            None,
            Some((&mut descriptor_indicator as *mut SQLLEN).cast()),
        ),
        SQL_SUCCESS,
        "SQLSetDescRec: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );

    let (return_code, explicit_desc) = alloc_handle(SQL_HANDLE_DESC, dbc);
    assert_eq!(return_code, SQL_SUCCESS, "SQLAllocHandle(DESC)");
    assert!(!explicit_desc.is_null());
    let (return_code, param_count) = num_params(stmt);
    assert_eq!((return_code, param_count), (SQL_SUCCESS, 2), "SQLNumParams");
    let (return_code, _data_type, _column_size, _digits, _nullable) = describe_param(stmt, 2);
    assert_eq!(
        return_code,
        SQL_SUCCESS,
        "SQLDescribeParam: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    let (return_code, _info, _length) = get_info(dbc, SQL_DRIVER_NAME, 64, false);
    assert_eq!(return_code, SQL_SUCCESS, "SQLGetInfo");
    let (return_code, _bitmap) = get_functions(dbc, SQL_API_ODBC3_ALL_FUNCTIONS);
    assert_eq!(return_code, SQL_SUCCESS, "SQLGetFunctions");
    let mut dead: SQLUINTEGER = 99;
    let return_code = unsafe {
        SQLGetConnectAttr(
            dbc,
            SQL_ATTR_CONNECTION_DEAD,
            (&mut dead as *mut SQLUINTEGER).cast(),
            4,
            std::ptr::null_mut(),
        )
    };
    assert_eq!(return_code, SQL_SUCCESS, "SQLGetConnectAttr");
    assert_eq!(dead, SQL_CD_FALSE as SQLUINTEGER);
    let mut env_version: SQLUINTEGER = 0;
    let return_code = unsafe {
        SQLGetEnvAttr(
            env,
            SQL_ATTR_ODBC_VERSION,
            (&mut env_version as *mut SQLUINTEGER).cast(),
            4,
            std::ptr::null_mut(),
        )
    };
    assert_eq!(return_code, SQL_SUCCESS, "SQLGetEnvAttr");
    assert_eq!(env_version, SQL_OV_ODBC3 as SQLUINTEGER);
    let mut native_text = b"select 1\0".to_vec();
    let (return_code, _native, _native_length) =
        native_sql(dbc, Some(native_text.as_mut_slice()), NTS, 64, false);
    assert_eq!(return_code, SQL_SUCCESS, "SQLNativeSql");
    assert_eq!(
        free_stmt(stmt, SQL_UNBIND),
        SQL_SUCCESS,
        "SQLFreeStmt(SQL_UNBIND)"
    );

    // Disallowed entrypoints: each is HY010 and sends no frame.
    let before = config.reported();
    let mut q = b"select 2\0".to_vec();
    assert_hy010_stmt(
        stmt,
        "SQLExecDirect during streamed phase",
        exec_direct(stmt, Some(q.as_mut_slice()), NTS),
    );
    assert_hy010_stmt(stmt, "SQLExecute during streamed phase", execute(stmt));
    let mut q = b"select 3\0".to_vec();
    assert_hy010_stmt(
        stmt,
        "SQLPrepare during streamed phase",
        prepare(stmt, Some(q.as_mut_slice()), NTS),
    );
    let mut value: i32 = 1;
    let mut value_indicator: SQLLEN = 4;
    assert_hy010_stmt(
        stmt,
        "SQLBindParameter during streamed phase",
        bind_parameter(
            stmt,
            3,
            SQL_PARAM_INPUT,
            SQL_C_SLONG,
            SQL_INTEGER,
            10,
            0,
            std::ptr::from_mut(&mut value).cast(),
            4,
            &mut value_indicator,
        ),
    );
    let mut bound_value: i32 = 0;
    let mut bound_indicator: SQLLEN = 0;
    let return_code = unsafe {
        SQLBindCol(
            stmt,
            1,
            SQL_C_SLONG,
            std::ptr::from_mut(&mut bound_value).cast(),
            4,
            &mut bound_indicator,
        )
    };
    assert_hy010_stmt(stmt, "SQLBindCol during streamed phase", return_code);
    assert_hy010_stmt(stmt, "SQLFetch during streamed phase", fetch(stmt));
    assert_hy010_stmt(
        stmt,
        "SQLFetchScroll during streamed phase",
        fetch_scroll(stmt, SQL_FETCH_NEXT, 0),
    );
    let return_code = unsafe { SQLSetPos(stmt, 1, SQL_POSITION, SQL_LOCK_NO_CHANGE) };
    assert_hy010_stmt(stmt, "SQLSetPos during streamed phase", return_code);
    let return_code = unsafe { SQLBulkOperations(stmt, SQL_ADD) };
    assert_hy010_stmt(stmt, "SQLBulkOperations during streamed phase", return_code);
    assert_hy010_stmt(
        stmt,
        "SQLPutData during streamed phase",
        put_data(stmt, Some(b"x"), 1),
    );
    assert_hy010_stmt(
        stmt,
        "SQLSetStmtAttr during streamed phase",
        set_stmt_attr(stmt, SQL_ATTR_QUERY_TIMEOUT, std::ptr::null_mut(), 0),
    );
    let (return_code, _) = row_count(stmt);
    assert_hy010_stmt(stmt, "SQLRowCount during streamed phase", return_code);
    let (return_code, _) = num_result_cols(stmt);
    assert_hy010_stmt(stmt, "SQLNumResultCols during streamed phase", return_code);
    let (return_code, _, _, _, _, _, _) = describe_col(stmt, 1, 64, false);
    assert_hy010_stmt(stmt, "SQLDescribeCol during streamed phase", return_code);
    let (return_code, _) = col_attribute_numeric(stmt, 1, SQL_DESC_TYPE);
    assert_hy010_stmt(stmt, "SQLColAttribute during streamed phase", return_code);
    assert_hy010_stmt(
        stmt,
        "SQLTables during streamed phase",
        tables(
            stmt,
            FilterArg::null(),
            FilterArg::null(),
            FilterArg::null(),
            FilterArg::null(),
        ),
    );
    assert_hy010_stmt(
        stmt,
        "SQLColumns during streamed phase",
        columns(
            stmt,
            FilterArg::null(),
            FilterArg::null(),
            FilterArg::null(),
            FilterArg::null(),
        ),
    );
    assert_hy010_stmt(
        stmt,
        "SQLGetTypeInfo during streamed phase",
        get_type_info(stmt, 0),
    );
    assert_hy010_stmt(
        stmt,
        "SQLFreeStmt(SQL_RESET_PARAMS) during streamed phase",
        free_stmt(stmt, SQL_RESET_PARAMS),
    );
    let return_code = set_connect_attr(
        dbc,
        SQL_ATTR_ACCESS_MODE,
        SQL_MODE_READ_ONLY as SQLPOINTER,
        0,
    );
    assert_eq!(
        return_code, SQL_ERROR,
        "SQLSetConnectAttr during streamed phase"
    );
    expect_sqlstate(
        SQL_HANDLE_DBC,
        dbc,
        "HY010",
        "SQLSetConnectAttr during streamed phase",
    );
    let return_code = copy_desc(apd, explicit_desc);
    assert_hy010_stmt(stmt, "SQLCopyDesc during streamed phase", return_code);
    // SAFETY: the connection handle is live and the completion type is passed
    // by value.
    let return_code = unsafe { SQLEndTran(SQL_HANDLE_DBC, dbc, SQL_COMMIT) };
    assert_eq!(return_code, SQL_ERROR, "SQLEndTran during streamed phase");
    expect_sqlstate(
        SQL_HANDLE_DBC,
        dbc,
        "HY010",
        "SQLEndTran during streamed phase",
    );
    assert_eq!(
        config.reported(),
        before,
        "disallowed entrypoints must send no sidecar frame"
    );

    // The statement is still in the streamed phase and completes normally.
    expect_token(stmt, token_address);
    assert_eq!(slong(stmt, 2), 4);
    final_param_data(stmt);

    assert_eq!(free_handle(SQL_HANDLE_DESC, explicit_desc), SQL_SUCCESS);
    free_statement(env, dbc, stmt);
}

#[test]
fn parameter_array_streamed_output_advances_per_set() {
    let _config = new_config();
    let (env, dbc, setup) = statement_with_env();
    create_echo_procedure(setup);
    assert_eq!(free_handle(SQL_HANDLE_STMT, setup), SQL_SUCCESS);

    let (return_code, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(return_code, SQL_SUCCESS);
    let mut inputs: [i32; 2] = [3, 5];
    let mut input_indicators: [SQLLEN; 2] = [4, 4];
    assert_eq!(
        bind_parameter(
            stmt,
            1,
            SQL_PARAM_INPUT,
            SQL_C_SLONG,
            SQL_INTEGER,
            10,
            0,
            inputs.as_mut_ptr().cast(),
            4,
            input_indicators.as_mut_ptr(),
        ),
        SQL_SUCCESS,
        "bind input array: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    let mut token: i32 = 0;
    let token_address = bind_streamed_integer(stmt, 2, &mut token);
    assert_eq!(set_attribute(stmt, SQL_ATTR_PARAMSET_SIZE, 2), SQL_SUCCESS);

    let mut call = CALL_ECHO_PROCEDURE.to_vec();
    assert_eq!(
        exec_direct(stmt, Some(call.as_mut_slice()), NTS),
        SQL_PARAM_DATA_AVAILABLE,
        "exec_direct: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    expect_token(stmt, token_address);
    assert_eq!(slong(stmt, 2), 4, "set 1 output");
    final_param_data(stmt);

    assert_eq!(
        more_results(stmt),
        SQL_PARAM_DATA_AVAILABLE,
        "set 2 streamed output: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    expect_token(stmt, token_address);
    assert_eq!(slong(stmt, 2), 6, "set 2 output");
    final_param_data(stmt);
    assert_eq!(more_results(stmt), SQL_NO_DATA);

    free_statement(env, dbc, stmt);
}

#[test]
fn parameter_array_streamed_output_discard_advances_to_next_set() {
    let _config = new_config();
    let (env, dbc, setup) = statement_with_env();
    create_echo_procedure(setup);
    assert_eq!(free_handle(SQL_HANDLE_STMT, setup), SQL_SUCCESS);

    let (return_code, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(return_code, SQL_SUCCESS);
    let mut inputs: [i32; 2] = [3, 5];
    let mut input_indicators: [SQLLEN; 2] = [4, 4];
    assert_eq!(
        bind_parameter(
            stmt,
            1,
            SQL_PARAM_INPUT,
            SQL_C_SLONG,
            SQL_INTEGER,
            10,
            0,
            inputs.as_mut_ptr().cast(),
            4,
            input_indicators.as_mut_ptr(),
        ),
        SQL_SUCCESS,
        "bind input array: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    let mut token: i32 = 0;
    let token_address = bind_streamed_integer(stmt, 2, &mut token);
    assert_eq!(set_attribute(stmt, SQL_ATTR_PARAMSET_SIZE, 2), SQL_SUCCESS);

    let mut call = CALL_ECHO_PROCEDURE.to_vec();
    assert_eq!(
        exec_direct(stmt, Some(call.as_mut_slice()), NTS),
        SQL_PARAM_DATA_AVAILABLE,
        "exec_direct: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    // Discard set 1 without reading it.
    assert_eq!(
        more_results(stmt),
        SQL_PARAM_DATA_AVAILABLE,
        "set 2 after discarding set 1: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    expect_token(stmt, token_address);
    assert_eq!(slong(stmt, 2), 6, "set 2 output");
    final_param_data(stmt);
    assert_eq!(more_results(stmt), SQL_NO_DATA);

    free_statement(env, dbc, stmt);
}

#[test]
fn parameter_array_deferred_bound_output_write_back_per_set() {
    let _config = new_config();
    let (env, dbc, setup) = statement_with_env();
    create_echo_procedure(setup);
    assert_eq!(free_handle(SQL_HANDLE_STMT, setup), SQL_SUCCESS);

    let (return_code, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(return_code, SQL_SUCCESS);
    let mut tokens: [i32; 2] = [0, 0];
    let token_address = tokens.as_mut_ptr() as usize;
    let mut input_indicators: [SQLLEN; 2] = [SQL_NULL_DATA, SQL_NULL_DATA];
    assert_eq!(
        bind_parameter(
            stmt,
            1,
            SQL_PARAM_INPUT_OUTPUT_STREAM,
            SQL_C_SLONG,
            SQL_INTEGER,
            10,
            0,
            tokens.as_mut_ptr().cast(),
            4,
            input_indicators.as_mut_ptr(),
        ),
        SQL_SUCCESS,
        "bind kind 8 null array: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    let mut outputs: [i32; 2] = [0, 0];
    let mut output_indicators: [SQLLEN; 2] = [0, 0];
    assert_eq!(
        bind_parameter(
            stmt,
            2,
            SQL_PARAM_OUTPUT,
            SQL_C_SLONG,
            SQL_INTEGER,
            10,
            0,
            outputs.as_mut_ptr().cast(),
            4,
            output_indicators.as_mut_ptr(),
        ),
        SQL_SUCCESS,
        "bind output array: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(set_attribute(stmt, SQL_ATTR_PARAMSET_SIZE, 2), SQL_SUCCESS);

    let mut call = CALL_ECHO_PROCEDURE.to_vec();
    assert_eq!(
        exec_direct(stmt, Some(call.as_mut_slice()), NTS),
        SQL_PARAM_DATA_AVAILABLE,
        "exec_direct: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(outputs, [0, 0], "bound outputs untouched at execute");
    assert_eq!(output_indicators, [0, 0]);

    expect_token(stmt, token_address);
    assert_eq!(slong(stmt, 1), 41, "set 1 streamed output");
    assert_eq!(
        outputs,
        [0, 0],
        "set 1 write-back waits for final SQLParamData"
    );
    final_param_data(stmt);
    assert_eq!(outputs, [42, 0], "set 1 bound output");
    assert_eq!(output_indicators, [4, 0]);

    assert_eq!(more_results(stmt), SQL_PARAM_DATA_AVAILABLE);
    expect_token(stmt, token_address);
    assert_eq!(slong(stmt, 1), 41, "set 2 streamed output");
    assert_eq!(
        outputs,
        [42, 0],
        "set 2 write-back waits for final SQLParamData"
    );
    final_param_data(stmt);
    assert_eq!(outputs, [42, 42], "set 2 bound output");
    assert_eq!(output_indicators, [4, 4]);
    assert_eq!(more_results(stmt), SQL_NO_DATA);

    free_statement(env, dbc, stmt);
}

fn get_env_attr_uinteger(env: SQLHENV, attribute: SQLINTEGER) -> (SQLRETURN, SQLUINTEGER) {
    let mut value: SQLUINTEGER = 0;
    // SAFETY: the environment handle is live and the buffer is SQLUINTEGER
    // wide.
    let return_code = unsafe {
        SQLGetEnvAttr(
            env,
            attribute,
            std::ptr::addr_of_mut!(value).cast(),
            std::mem::size_of::<SQLUINTEGER>() as SQLINTEGER,
            std::ptr::null_mut(),
        )
    };
    (return_code, value)
}

fn begin_streamed_output(dbc: SQLHDBC, token: &mut i32) -> SQLHSTMT {
    let (return_code, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(return_code, SQL_SUCCESS, "alloc statement");
    let token_address = bind_streamed_integer(stmt, 1, token);
    assert_eq!(
        exec_query(stmt, NAME_QUERY),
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
    assert_eq!(
        more_results(stmt),
        SQL_PARAM_DATA_AVAILABLE,
        "SQLMoreResults: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    expect_token(stmt, token_address);
    stmt
}

#[test]
fn set_env_attr_is_hy010_during_streamed_output_phase() {
    let sidecar = new_config();
    let env = alloc_env();
    // Store ODBC 2 before connections so a rejected phase call can be checked
    // against an unchanged stored version.
    assert_eq!(
        set_env_attr(env, SQL_ATTR_ODBC_VERSION, SQL_OV_ODBC2 as SQLLEN),
        SQL_SUCCESS
    );
    let dbc1 = alloc_connect(env);
    connect(dbc1);
    let dbc2 = alloc_connect(env);
    connect(dbc2);

    let mut token1: i32 = 0;
    let stmt1 = begin_streamed_output(dbc1, &mut token1);
    let before = sidecar.reported();
    for (attribute, value) in [
        (SQL_ATTR_ODBC_VERSION, SQL_OV_ODBC3 as SQLLEN),
        (SQL_ATTR_OUTPUT_NTS, SQL_TRUE as SQLLEN),
        (SQL_ATTR_CP_MATCH, SQL_CP_STRICT_MATCH as SQLLEN),
        (12_345, SQL_TRUE as SQLLEN),
    ] {
        assert_eq!(
            set_env_attr(env, attribute, value),
            SQL_ERROR,
            "attribute {attribute}"
        );
        expect_sqlstate(
            SQL_HANDLE_ENV,
            env,
            "HY010",
            "env set during streamed output",
        );
    }
    assert_eq!(
        sidecar.reported(),
        before,
        "phase gate sends no sidecar request"
    );
    // The getter stays allowed and the stored state is unchanged.
    assert_eq!(
        get_env_attr_uinteger(env, SQL_ATTR_ODBC_VERSION),
        (SQL_SUCCESS, SQL_OV_ODBC2 as SQLUINTEGER)
    );
    assert_eq!(
        get_env_attr_uinteger(env, SQL_ATTR_OUTPUT_NTS),
        (SQL_SUCCESS, SQL_TRUE as SQLUINTEGER)
    );
    final_param_data(stmt1);
    assert_eq!(free_handle(SQL_HANDLE_STMT, stmt1), SQL_SUCCESS);

    // A streamed-output statement on another connection of the same
    // environment triggers the gate too.
    let mut token2: i32 = 0;
    let stmt2 = begin_streamed_output(dbc2, &mut token2);
    let before_second = sidecar.reported();
    assert_eq!(
        set_env_attr(env, SQL_ATTR_OUTPUT_NTS, SQL_TRUE as SQLLEN),
        SQL_ERROR
    );
    expect_sqlstate(
        SQL_HANDLE_ENV,
        env,
        "HY010",
        "other connection streamed output",
    );
    assert_eq!(sidecar.reported(), before_second);
    assert_eq!(
        get_env_attr_uinteger(env, SQL_ATTR_ODBC_VERSION),
        (SQL_SUCCESS, SQL_OV_ODBC2 as SQLUINTEGER)
    );
    final_param_data(stmt2);
    assert_eq!(free_handle(SQL_HANDLE_STMT, stmt2), SQL_SUCCESS);

    // After the phase ends the existing behavior returns; the rejected phase
    // calls left the stored state unchanged.
    assert_eq!(
        set_env_attr(env, SQL_ATTR_OUTPUT_NTS, SQL_TRUE as SQLLEN),
        SQL_SUCCESS
    );
    assert_eq!(
        set_env_attr(env, SQL_ATTR_CP_MATCH, SQL_CP_STRICT_MATCH as SQLLEN),
        SQL_ERROR
    );
    expect_sqlstate(SQL_HANDLE_ENV, env, "HYC00", "cp match after phase");
    assert_eq!(set_env_attr(env, 12_345, SQL_TRUE as SQLLEN), SQL_ERROR);
    expect_sqlstate(
        SQL_HANDLE_ENV,
        env,
        "HY092",
        "unknown attribute after phase",
    );
    assert_eq!(
        set_env_attr(env, SQL_ATTR_ODBC_VERSION, SQL_OV_ODBC3 as SQLLEN),
        SQL_ERROR
    );
    expect_sqlstate(SQL_HANDLE_ENV, env, "HY010", "version after connection");
    assert_eq!(
        get_env_attr_uinteger(env, SQL_ATTR_ODBC_VERSION),
        (SQL_SUCCESS, SQL_OV_ODBC2 as SQLUINTEGER)
    );

    assert_eq!(disconnect(dbc1), SQL_SUCCESS);
    assert_eq!(disconnect(dbc2), SQL_SUCCESS);
    assert_eq!(free_handle(SQL_HANDLE_DBC, dbc1), SQL_SUCCESS);
    assert_eq!(free_handle(SQL_HANDLE_DBC, dbc2), SQL_SUCCESS);
    assert_eq!(free_handle(SQL_HANDLE_ENV, env), SQL_SUCCESS);
}
