// Integration-test helpers run only under `cargo test`; clippy's test
// allowances do not cover helper functions outside `#[test]`, and the DLL
// calls are raw C ABI.
#![allow(clippy::undocumented_unsafe_blocks)]
#![allow(clippy::too_many_lines)]

//! SDK conformance: host-local `SQLBindParameter`, `SQLNumParams`, and
//! `SQLDescribeParam`.
//!
//! These tests pin the host-owned argument rules and APD/IPD state. The
//! execution half — the APD snapshot, C-to-SQL conversion, and the wire
//! `Parameter` entries — is covered in `statement_parameter_execution.rs`.
//! The SQL Server capture of the functions is recorded in `docs/tracking/items/`.

use flex_odbc::odbc::convert::types::{
    SQL_C_SLONG, SQL_INTEGER, SQL_TIME, SQL_TIMESTAMP, SQL_TYPE_TIME, SQL_TYPE_TIMESTAMP,
};
use flex_odbc_test_harness::*;

/// `ValueType` for a text parameter.
const SQL_C_CHAR: SQLSMALLINT = 1;
/// `ParameterType` for a text parameter.
const SQL_TYPE_VARCHAR: SQLSMALLINT = 12;
/// `ParameterType` for an exact numeric parameter, whose `DecimalDigits` maps
/// to the IPD scale.
const SQL_TYPE_DECIMAL: SQLSMALLINT = 3;
const NTS: SQLINTEGER = SQL_NTS as SQLINTEGER;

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

/// Bind one text input parameter. `value` and `length` must outlive the call.
fn bind_text(
    stmt: SQLHSTMT,
    parameter_number: SQLUSMALLINT,
    value: &mut [u8],
    length: &mut SQLLEN,
) -> SQLRETURN {
    bind_parameter(
        stmt,
        parameter_number,
        SQL_PARAM_INPUT,
        SQL_C_CHAR,
        SQL_TYPE_VARCHAR,
        value.len() as SQLULEN,
        0,
        value.as_mut_ptr().cast(),
        value.len() as SQLLEN,
        length,
    )
}

/// How many `describe_param` frames the mock reported.
fn describe_param_request_count(config: &SidecarConfig) -> usize {
    config
        .reported()
        .lines()
        .filter(|line| *line == "request describe_param")
        .count()
}

/// Prepare a SQL text as a NUL-terminated buffer.
fn prepare_text(stmt: SQLHSTMT, sql: &str) {
    let mut text = sql.as_bytes().to_vec();
    text.push(0);
    assert_eq!(
        prepare(stmt, Some(text.as_mut_slice()), NTS),
        SQL_SUCCESS,
        "prepare `{sql}`: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
}

#[test]
fn bind_parameter_is_host_local_across_bind_rebind_and_null() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let stmt = statement();

    let mut filter = b"customers\0".to_vec();
    let mut length: SQLLEN = 9;
    let before = config.reported();
    assert_eq!(bind_text(stmt, 1, &mut filter, &mut length), SQL_SUCCESS);

    // Rebinding replaces the record.
    assert_eq!(bind_text(stmt, 1, &mut filter, &mut length), SQL_SUCCESS);
    // A null value pointer is a NULL parameter when the indicator is
    // SQL_NULL_DATA; it is not an unbind.
    let mut null_indicator: SQLLEN = SQL_NULL_DATA;
    let return_code = bind_parameter(
        stmt,
        1,
        SQL_PARAM_INPUT,
        SQL_C_CHAR,
        SQL_TYPE_VARCHAR,
        0,
        0,
        std::ptr::null_mut(),
        0,
        &mut null_indicator,
    );
    assert_eq!(return_code, SQL_SUCCESS);

    // Binding is host-local: no frame reaches the sidecar.
    assert_eq!(
        config.reported(),
        before,
        "SQLBindParameter must not send a sidecar frame"
    );
}

#[test]
fn bind_parameter_argument_rules_match_the_reference() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let stmt = statement();
    let mut filter = b"customers\0".to_vec();
    let mut length: SQLLEN = 9;

    // The InputOutputType values are the Windows SDK's, not an internal
    // renumbering (`um/sqlext.h`).
    assert_eq!(
        (
            SQL_PARAM_INPUT,
            SQL_PARAM_INPUT_OUTPUT,
            SQL_PARAM_OUTPUT,
            SQL_PARAM_INPUT_OUTPUT_STREAM,
            SQL_PARAM_OUTPUT_STREAM,
        ),
        (1, 2, 4, 8, 16)
    );

    // ParameterNumber below 1 is an invalid descriptor index.
    let return_code = bind_parameter(
        stmt,
        0,
        SQL_PARAM_INPUT,
        SQL_C_CHAR,
        SQL_TYPE_VARCHAR,
        9,
        0,
        filter.as_mut_ptr().cast(),
        10,
        &mut length,
    );
    assert_eq!(return_code, SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "07009", "parameter number 0");

    // An unknown C target is HY003.
    let return_code = bind_parameter(
        stmt,
        1,
        SQL_PARAM_INPUT,
        9999,
        SQL_TYPE_VARCHAR,
        9,
        0,
        filter.as_mut_ptr().cast(),
        10,
        &mut length,
    );
    assert_eq!(return_code, SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY003", "unknown ValueType");

    // An unknown SQL type is HY004.
    let return_code = bind_parameter(
        stmt,
        1,
        SQL_PARAM_INPUT,
        SQL_C_CHAR,
        9999,
        9,
        0,
        filter.as_mut_ptr().cast(),
        10,
        &mut length,
    );
    assert_eq!(return_code, SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY004", "unknown ParameterType");

    // A negative BufferLength is HY090.
    let return_code = bind_parameter(
        stmt,
        1,
        SQL_PARAM_INPUT,
        SQL_C_CHAR,
        SQL_TYPE_VARCHAR,
        9,
        0,
        filter.as_mut_ptr().cast(),
        -1,
        &mut length,
    );
    assert_eq!(return_code, SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY090", "negative BufferLength");

    // An invalid InputOutputType is HY105.
    let return_code = bind_parameter(
        stmt,
        1,
        99,
        SQL_C_CHAR,
        SQL_TYPE_VARCHAR,
        9,
        0,
        filter.as_mut_ptr().cast(),
        10,
        &mut length,
    );
    assert_eq!(return_code, SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY105", "invalid InputOutputType");

    // Output, input/output, and the ODBC 3.8 streamed kinds bind successfully
    // (the output value is written back after execution). The streamed kinds
    // are accepted at bind; their execute-time rules (07007 for an input bound
    // buffer on kind 8, HYC00 for the unimplemented streaming slice) are pinned
    // by the streamed-kind tests below.
    for kind in [
        SQL_PARAM_OUTPUT,
        SQL_PARAM_INPUT_OUTPUT,
        SQL_PARAM_INPUT_OUTPUT_STREAM,
        SQL_PARAM_OUTPUT_STREAM,
    ] {
        let return_code = bind_parameter(
            stmt,
            1,
            kind,
            SQL_C_CHAR,
            SQL_TYPE_VARCHAR,
            9,
            0,
            filter.as_mut_ptr().cast(),
            10,
            &mut length,
        );
        assert_eq!(return_code, SQL_SUCCESS, "kind {kind}");
    }

    // A null StrLen_or_IndPtr with a non-null value is accepted for input: the
    // reference assumes a non-NULL value and NUL-terminated character data.
    let return_code = bind_parameter(
        stmt,
        1,
        SQL_PARAM_INPUT,
        SQL_C_CHAR,
        SQL_TYPE_VARCHAR,
        9,
        0,
        filter.as_mut_ptr().cast(),
        10,
        std::ptr::null_mut(),
    );
    assert_eq!(return_code, SQL_SUCCESS, "null indicator");

    // A null value pointer with a null indicator is the reference's HY009.
    let return_code = bind_parameter(
        stmt,
        1,
        SQL_PARAM_INPUT,
        SQL_C_CHAR,
        SQL_TYPE_VARCHAR,
        9,
        0,
        std::ptr::null_mut(),
        0,
        std::ptr::null_mut(),
    );
    assert_eq!(return_code, SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY009", "null value and indicator");

    // A null value pointer is only valid for a NULL (SQL_NULL_DATA) or
    // data-at-execution indicator; an ordinary length is also HY009.
    let mut ordinary_length: SQLLEN = 9;
    let return_code = bind_parameter(
        stmt,
        1,
        SQL_PARAM_INPUT,
        SQL_C_CHAR,
        SQL_TYPE_VARCHAR,
        9,
        0,
        std::ptr::null_mut(),
        0,
        &mut ordinary_length,
    );
    assert_eq!(return_code, SQL_ERROR);
    expect_sqlstate(
        SQL_HANDLE_STMT,
        stmt,
        "HY009",
        "null value with an ordinary indicator",
    );

    // A negative DecimalDigits is outside the supported scale range for
    // SQL_DECIMAL, whose scale it maps to.
    let return_code = bind_parameter(
        stmt,
        1,
        SQL_PARAM_INPUT,
        SQL_C_CHAR,
        SQL_TYPE_DECIMAL,
        9,
        -1,
        filter.as_mut_ptr().cast(),
        10,
        &mut length,
    );
    assert_eq!(return_code, SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY104", "negative DecimalDigits");

    // The time and timestamp types map DecimalDigits to the seconds precision,
    // including the ODBC 2.x aliases SQL_TIME/SQL_TIMESTAMP.
    for parameter_type in [SQL_TYPE_TIME, SQL_TYPE_TIMESTAMP, SQL_TIME, SQL_TIMESTAMP] {
        let return_code = bind_parameter(
            stmt,
            1,
            SQL_PARAM_INPUT,
            SQL_C_CHAR,
            parameter_type,
            9,
            -1,
            filter.as_mut_ptr().cast(),
            10,
            &mut length,
        );
        assert_eq!(
            return_code, SQL_ERROR,
            "ParameterType {parameter_type} negative DecimalDigits"
        );
        expect_sqlstate(
            SQL_HANDLE_STMT,
            stmt,
            "HY104",
            &format!("ParameterType {parameter_type} negative DecimalDigits"),
        );
    }

    // The kind is validated before the value pointer, so an invalid kind is
    // HY105 even with a null value pointer.
    let return_code = bind_parameter(
        stmt,
        1,
        99,
        SQL_C_CHAR,
        SQL_TYPE_VARCHAR,
        9,
        0,
        std::ptr::null_mut(),
        0,
        &mut length,
    );
    assert_eq!(return_code, SQL_ERROR);
    expect_sqlstate(
        SQL_HANDLE_STMT,
        stmt,
        "HY105",
        "invalid kind with null value",
    );

    // A null value pointer with a data-at-execution indicator binds a
    // data-at-execution parameter; execution is deferred, but the bind is valid.
    let mut data_at_exec: SQLLEN = SQL_DATA_AT_EXEC;
    let return_code = bind_parameter(
        stmt,
        1,
        SQL_PARAM_INPUT,
        SQL_C_CHAR,
        SQL_TYPE_VARCHAR,
        0,
        0,
        std::ptr::null_mut(),
        0,
        &mut data_at_exec,
    );
    assert_eq!(return_code, SQL_SUCCESS, "data-at-execution parameter");
}

#[test]
fn bind_parameter_accepts_output_and_input_output_kinds_host_locally() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let stmt = statement();
    let before = config.reported();
    let mut integer: i32 = 7;
    let mut indicator: SQLLEN = 4;

    // SQL_PARAM_INPUT_OUTPUT validates like SQL_PARAM_INPUT: the shared buffer
    // supplies the input and receives the output.
    assert_eq!(
        bind_parameter(
            stmt,
            1,
            SQL_PARAM_INPUT_OUTPUT,
            SQL_C_SLONG,
            SQL_INTEGER,
            10,
            0,
            (&mut integer as *mut i32).cast(),
            4,
            &mut indicator,
        ),
        SQL_SUCCESS,
        "input/output bind: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );

    // SQL_PARAM_OUTPUT with an output buffer binds.
    assert_eq!(
        bind_parameter(
            stmt,
            2,
            SQL_PARAM_OUTPUT,
            SQL_C_SLONG,
            SQL_INTEGER,
            10,
            0,
            (&mut integer as *mut i32).cast(),
            4,
            &mut indicator,
        ),
        SQL_SUCCESS,
        "output bind: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );

    // SQL_PARAM_OUTPUT additionally permits both pointers to be null: the
    // output value is discarded.
    assert_eq!(
        bind_parameter(
            stmt,
            3,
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
        "output bind with both pointers null: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );

    // A null value pointer with an ordinary indicator stays HY009. A null
    // indicator with a non-null value binds for output too: the output
    // parameter ignores the indicator at input.
    let mut ordinary: SQLLEN = 4;
    assert_eq!(
        bind_parameter(
            stmt,
            3,
            SQL_PARAM_OUTPUT,
            SQL_C_SLONG,
            SQL_INTEGER,
            10,
            0,
            std::ptr::null_mut(),
            0,
            &mut ordinary,
        ),
        SQL_ERROR
    );
    expect_sqlstate(
        SQL_HANDLE_STMT,
        stmt,
        "HY009",
        "output null value with an ordinary indicator",
    );
    assert_eq!(
        bind_parameter(
            stmt,
            3,
            SQL_PARAM_OUTPUT,
            SQL_C_SLONG,
            SQL_INTEGER,
            10,
            0,
            (&mut integer as *mut i32).cast(),
            4,
            std::ptr::null_mut(),
        ),
        SQL_SUCCESS,
        "output null indicator: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );

    // INPUT_OUTPUT is not SQL_PARAM_OUTPUT, so both null pointers stays HY009.
    assert_eq!(
        bind_parameter(
            stmt,
            1,
            SQL_PARAM_INPUT_OUTPUT,
            SQL_C_SLONG,
            SQL_INTEGER,
            10,
            0,
            std::ptr::null_mut(),
            0,
            std::ptr::null_mut(),
        ),
        SQL_ERROR
    );
    expect_sqlstate(
        SQL_HANDLE_STMT,
        stmt,
        "HY009",
        "input/output both null pointers",
    );

    // Binding is host-local: no frame reaches the sidecar.
    assert_eq!(
        config.reported(),
        before,
        "SQLBindParameter with an output kind must not send a sidecar frame"
    );
}

#[test]
fn num_params_reports_the_marker_count_after_prepare() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let stmt = statement();
    let mut filter = b"customers\0".to_vec();
    let mut length: SQLLEN = 9;

    // Before a successful prepare both functions are a sequence error.
    assert_eq!(num_params(stmt).0, SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY010", "num_params before prepare");
    assert_eq!(describe_param(stmt, 1).0, SQL_ERROR);
    expect_sqlstate(
        SQL_HANDLE_STMT,
        stmt,
        "HY010",
        "describe_param before prepare",
    );

    let mut sql = b"select * from customers where name = ? and id = ?\0".to_vec();
    assert_eq!(
        prepare(stmt, Some(sql.as_mut_slice()), NTS),
        SQL_SUCCESS,
        "prepare: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );

    // The count is the prepared text's marker count; bindings do not change it.
    assert_eq!(num_params(stmt), (SQL_SUCCESS, 2));
    for number in 1..=2 {
        assert_eq!(
            bind_text(stmt, number, &mut filter, &mut length),
            SQL_SUCCESS
        );
    }
    assert_eq!(
        num_params(stmt),
        (SQL_SUCCESS, 2),
        "bindings do not change the marker count"
    );

    // Clearing the bindings keeps the marker count.
    assert_eq!(free_stmt(stmt, SQL_RESET_PARAMS), SQL_SUCCESS);
    assert_eq!(num_params(stmt), (SQL_SUCCESS, 2));

    // A null output pointer is guarded.
    // SAFETY: the statement handle is live; the null output pointer is the case
    // under test, and it writes nothing.
    assert_eq!(
        unsafe { SQLNumParams(stmt, std::ptr::null_mut()) },
        SQL_SUCCESS
    );

    // A marker inside a string literal is not a parameter marker.
    let mut literal = b"select * from customers where name = '?'\0".to_vec();
    assert_eq!(
        prepare(stmt, Some(literal.as_mut_slice()), NTS),
        SQL_SUCCESS
    );
    assert_eq!(num_params(stmt), (SQL_SUCCESS, 0));
}

#[test]
fn describe_param_reports_the_sidecar_parameter_metadata() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let stmt = statement();
    let mut filter = b"customers\0".to_vec();
    let mut length: SQLLEN = 9;

    let mut sql = b"select * from customers where name = ? and id = ?\0".to_vec();
    assert_eq!(
        prepare(stmt, Some(sql.as_mut_slice()), NTS),
        SQL_SUCCESS,
        "prepare: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );

    // The mock parses the markers in the prepared text and answers with one
    // deterministic record per parameter: a VARCHAR whose ColumnSize is
    // 10 * ParameterNumber.
    let (return_code, data_type, column_size, decimal_digits, nullable) = describe_param(stmt, 1);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(data_type, SQL_TYPE_VARCHAR);
    assert_eq!(column_size, 10);
    assert_eq!(decimal_digits, 0);
    assert_eq!(nullable, SQL_NULLABLE);

    let (return_code, data_type, column_size, _, _) = describe_param(stmt, 2);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(data_type, SQL_TYPE_VARCHAR);
    assert_eq!(column_size, 20);

    // A parameter past the markers is the sidecar's invalid descriptor index.
    assert_eq!(describe_param(stmt, 3).0, SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "07009", "parameter out of range");

    // Parameter 0 is rejected by the host before any request.
    assert_eq!(describe_param(stmt, 0).0, SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "07009", "parameter number 0");

    // Bindings are host-local APD state and do not supply the metadata.
    assert_eq!(bind_text(stmt, 1, &mut filter, &mut length), SQL_SUCCESS);
    let (return_code, _, column_size, _, _) = describe_param(stmt, 1);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(column_size, 10, "the sidecar's record, not the binding");

    // A prepared statement with no markers reports no parameters.
    let mut plain = b"select * from customers\0".to_vec();
    assert_eq!(
        prepare(stmt, Some(plain.as_mut_slice()), NTS),
        SQL_SUCCESS,
        "prepare: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(describe_param(stmt, 1).0, SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "07009", "no parameter markers");
}

#[test]
fn describe_param_ignores_markers_inside_string_literals() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let stmt = statement();

    let mut sql = b"select '?' from customers where customer_id = ?\0".to_vec();
    assert_eq!(
        prepare(stmt, Some(sql.as_mut_slice()), NTS),
        SQL_SUCCESS,
        "prepare: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );

    // The quoted '?' is a string literal, not a parameter marker, so only the
    // trailing marker is a parameter.
    assert_eq!(describe_param(stmt, 1).0, SQL_SUCCESS);
    assert_eq!(describe_param(stmt, 2).0, SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "07009", "quoted marker is literal");
}

#[test]
fn describe_param_after_exec_direct_reports_the_sidecar_metadata() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let stmt = statement();

    let mut name = b"customers\0".to_vec();
    let mut name_length: SQLLEN = 9;
    let mut id = b"3\0".to_vec();
    let mut id_length: SQLLEN = 1;
    assert_eq!(bind_text(stmt, 1, &mut name, &mut name_length), SQL_SUCCESS);
    assert_eq!(bind_text(stmt, 2, &mut id, &mut id_length), SQL_SUCCESS);

    // The reference's HY010 covers only a call made before SQLPrepare or
    // SQLExecDirect, so a successful direct execute is describable while its
    // execution state is live.
    let mut sql = b"select * from customers where name = ? and id = ?\0".to_vec();
    assert_eq!(
        exec_direct(stmt, Some(sql.as_mut_slice()), NTS),
        SQL_SUCCESS,
        "exec_direct: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );

    // The mock parses the executed text's markers and answers one record per
    // parameter: a VARCHAR whose ColumnSize is 10 * ParameterNumber.
    for (number, expected_size) in [(1u16, 10usize), (2, 20)] {
        let (return_code, data_type, column_size, decimal_digits, nullable) =
            describe_param(stmt, number);
        assert_eq!(
            return_code,
            SQL_SUCCESS,
            "describe_param({number}): {}",
            diagnostics(SQL_HANDLE_STMT, stmt)
        );
        assert_eq!(data_type, SQL_TYPE_VARCHAR);
        assert_eq!(column_size, expected_size);
        assert_eq!(decimal_digits, 0);
        assert_eq!(nullable, SQL_NULLABLE);
    }

    // A parameter past the executed text's markers is the sidecar's invalid
    // descriptor index.
    assert_eq!(describe_param(stmt, 3).0, SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "07009", "past the executed markers");
}

#[test]
fn describe_param_after_a_closed_direct_execute_cursor_is_hy010() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let stmt = statement();

    let mut value = b"3\0".to_vec();
    let mut length: SQLLEN = 1;
    assert_eq!(bind_text(stmt, 1, &mut value, &mut length), SQL_SUCCESS);
    let lookup = b"select name from customers where customer_id = ?\0";

    // Describe succeeds while the direct execution state is live.
    let mut sql = lookup.to_vec();
    assert_eq!(
        exec_direct(stmt, Some(sql.as_mut_slice()), NTS),
        SQL_SUCCESS,
        "exec_direct: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(
        describe_param(stmt, 1).0,
        SQL_SUCCESS,
        "describe while the direct cursor is open: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );

    // Closing the cursor returns a directly executed statement to idle, so it
    // is no longer describable.
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);
    assert_eq!(describe_param(stmt, 1).0, SQL_ERROR);
    expect_sqlstate(
        SQL_HANDLE_STMT,
        stmt,
        "HY010",
        "describe after SQLCloseCursor",
    );

    // SQLFreeStmt(SQL_CLOSE) discards the same direct execution state.
    let mut sql = lookup.to_vec();
    assert_eq!(
        exec_direct(stmt, Some(sql.as_mut_slice()), NTS),
        SQL_SUCCESS,
        "exec_direct: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(
        describe_param(stmt, 1).0,
        SQL_SUCCESS,
        "describe before SQLFreeStmt(SQL_CLOSE): {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(free_stmt(stmt, SQL_CLOSE), SQL_SUCCESS);
    assert_eq!(describe_param(stmt, 1).0, SQL_ERROR);
    expect_sqlstate(
        SQL_HANDLE_STMT,
        stmt,
        "HY010",
        "describe after SQLFreeStmt(SQL_CLOSE)",
    );
}

#[test]
fn describe_param_after_a_failed_exec_direct_is_hy010() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let stmt = statement();

    let mut value = b"3\0".to_vec();
    let mut length: SQLLEN = 1;
    assert_eq!(bind_text(stmt, 1, &mut value, &mut length), SQL_SUCCESS);

    // A successful direct execute is describable first, so the failure below is
    // what removes the execution state.
    let mut sql = b"select name from customers where customer_id = ?\0".to_vec();
    assert_eq!(
        exec_direct(stmt, Some(sql.as_mut_slice()), NTS),
        SQL_SUCCESS,
        "exec_direct: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(
        describe_param(stmt, 1).0,
        SQL_SUCCESS,
        "describe after a successful direct execute: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );

    // The mock's FAIL marker rejects the statement; a failed direct execute
    // leaves no execution state to describe.
    let mut failing = b"select name from customers where customer_id = ? FAIL\0".to_vec();
    assert_eq!(
        exec_direct(stmt, Some(failing.as_mut_slice()), NTS),
        SQL_ERROR
    );
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY000", "exec_direct FAIL marker");

    assert_eq!(describe_param(stmt, 1).0, SQL_ERROR);
    expect_sqlstate(
        SQL_HANDLE_STMT,
        stmt,
        "HY010",
        "describe after a failed exec_direct",
    );
}

#[test]
fn describe_param_rejects_malformed_sidecar_metadata() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    // Set before the environment spawns its sidecar.
    config.set_mode("describe-param-malformed");
    let stmt = statement();

    let mut sql = b"select * from customers where name = ?\0".to_vec();
    assert_eq!(
        prepare(stmt, Some(sql.as_mut_slice()), NTS),
        SQL_SUCCESS,
        "prepare: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );

    // A successful reply whose SQL type is not a valid ODBC type is malformed.
    assert_eq!(describe_param(stmt, 1).0, SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY000", "malformed metadata");
}

#[test]
fn describe_param_reuses_cached_metadata_for_repeated_calls() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let stmt = statement();
    prepare_text(stmt, "select * from customers where name = ? and id = ?");

    for _ in 0..3 {
        let (return_code, data_type, column_size, decimal_digits, nullable) =
            describe_param(stmt, 1);
        assert_eq!(
            return_code,
            SQL_SUCCESS,
            "describe_param(1): {}",
            diagnostics(SQL_HANDLE_STMT, stmt)
        );
        assert_eq!(data_type, SQL_TYPE_VARCHAR);
        assert_eq!(column_size, 10);
        assert_eq!(decimal_digits, 0);
        assert_eq!(nullable, SQL_NULLABLE);
    }
    assert_eq!(
        describe_param_request_count(&config),
        1,
        "repeated describe_param(1) calls must reuse one cached record"
    );

    for _ in 0..2 {
        let (return_code, data_type, column_size, _, _) = describe_param(stmt, 2);
        assert_eq!(
            return_code,
            SQL_SUCCESS,
            "describe_param(2): {}",
            diagnostics(SQL_HANDLE_STMT, stmt)
        );
        assert_eq!(data_type, SQL_TYPE_VARCHAR);
        assert_eq!(column_size, 20);
    }
    assert_eq!(describe_param_request_count(&config), 2);

    // A cache hit with every output pointer null succeeds and writes nothing.
    // SAFETY: the statement is live and every null output pointer is guarded.
    assert_eq!(
        unsafe {
            SQLDescribeParam(
                stmt,
                1,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            )
        },
        SQL_SUCCESS,
        "describe_param(1) with null outputs: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(describe_param_request_count(&config), 2);
}

#[test]
fn describe_param_reasks_after_reprepare() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let stmt = statement();
    let two_markers = "select * from customers where name = ? and id = ?";
    let one_marker = "select * from customers where name = ?";

    prepare_text(stmt, two_markers);
    let (return_code, _, column_size, _, _) = describe_param(stmt, 2);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(column_size, 20);
    assert_eq!(describe_param_request_count(&config), 1);

    // A re-prepare to a shorter query clears the cached parameter 2.
    prepare_text(stmt, one_marker);
    assert_eq!(describe_param(stmt, 2).0, SQL_ERROR);
    expect_sqlstate(
        SQL_HANDLE_STMT,
        stmt,
        "07009",
        "parameter 2 after re-preparing one marker",
    );
    assert_eq!(describe_param_request_count(&config), 2);

    prepare_text(stmt, two_markers);
    let (return_code, _, column_size, _, _) = describe_param(stmt, 2);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(column_size, 20);
    assert_eq!(describe_param_request_count(&config), 3);

    // Re-preparing identical text still replaces the prepared query and
    // invalidates the cached record.
    prepare_text(stmt, two_markers);
    let (return_code, _, column_size, _, _) = describe_param(stmt, 2);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(column_size, 20);
    assert_eq!(describe_param_request_count(&config), 4);
}

#[test]
fn describe_param_reasks_after_exec_direct_and_cursor_close() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let stmt = statement();
    prepare_text(stmt, "select * from customers where name = ? and id = ?");
    for (number, expected_size) in [(1u16, 10usize), (2, 20)] {
        let (return_code, _, column_size, _, _) = describe_param(stmt, number);
        assert_eq!(return_code, SQL_SUCCESS);
        assert_eq!(column_size, expected_size);
    }
    assert_eq!(describe_param_request_count(&config), 2);

    // A direct execute replaces the prepared query and invalidates the cache.
    let mut value = b"3\0".to_vec();
    let mut length: SQLLEN = 1;
    assert_eq!(bind_text(stmt, 1, &mut value, &mut length), SQL_SUCCESS);
    let mut direct = b"select name from customers where customer_id = ?\0".to_vec();
    assert_eq!(
        exec_direct(stmt, Some(direct.as_mut_slice()), NTS),
        SQL_SUCCESS,
        "exec_direct: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(describe_param(stmt, 2).0, SQL_ERROR);
    expect_sqlstate(
        SQL_HANDLE_STMT,
        stmt,
        "07009",
        "parameter 2 after a one-marker direct execute",
    );
    assert_eq!(describe_param_request_count(&config), 3);

    let (return_code, _, column_size, _, _) = describe_param(stmt, 1);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(column_size, 10);
    assert_eq!(describe_param_request_count(&config), 4);

    // Closing the direct-execute cursor returns the statement to idle; the
    // host rejects the call before sending a request.
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);
    assert_eq!(describe_param(stmt, 1).0, SQL_ERROR);
    expect_sqlstate(
        SQL_HANDLE_STMT,
        stmt,
        "HY010",
        "describe after the direct cursor closes",
    );
    assert_eq!(describe_param_request_count(&config), 4);

    // On a prepared statement, execute keeps the query and the cache, while
    // cursor close invalidates it.
    prepare_text(stmt, "select name from customers where customer_id = ?");
    let (return_code, _, column_size, _, _) = describe_param(stmt, 1);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(column_size, 10);
    assert_eq!(describe_param_request_count(&config), 5);

    assert_eq!(
        execute(stmt),
        SQL_SUCCESS,
        "execute prepared: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    let (return_code, _, column_size, _, _) = describe_param(stmt, 1);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(column_size, 10);
    assert_eq!(
        describe_param_request_count(&config),
        5,
        "SQLExecute keeps the prepared query and its describe cache"
    );

    assert_eq!(close_cursor(stmt), SQL_SUCCESS);
    let (return_code, _, column_size, _, _) = describe_param(stmt, 1);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(column_size, 10);
    assert_eq!(
        describe_param_request_count(&config),
        6,
        "SQLCloseCursor invalidates the describe cache"
    );
}

#[test]
fn describe_param_does_not_cache_failure_replies() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let stmt = statement();
    prepare_text(stmt, "select * from customers where name = ?");

    // A sidecar failure reply is not cached.
    for _ in 0..2 {
        assert_eq!(describe_param(stmt, 2).0, SQL_ERROR);
        expect_sqlstate(SQL_HANDLE_STMT, stmt, "07009", "parameter past the markers");
    }
    assert_eq!(describe_param_request_count(&config), 2);

    // A malformed success reply is not cached either.
    config.set_mode("describe-param-malformed");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (return_code, malformed_stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(return_code, SQL_SUCCESS, "alloc malformed-mode statement");
    prepare_text(malformed_stmt, "select * from customers where name = ?");
    for _ in 0..2 {
        assert_eq!(describe_param(malformed_stmt, 1).0, SQL_ERROR);
        expect_sqlstate(SQL_HANDLE_STMT, malformed_stmt, "HY000", "malformed reply");
    }
    assert_eq!(describe_param_request_count(&config), 4);
}

#[test]
fn copy_desc_ard_to_apd_makes_the_copied_binding_executable() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (return_code, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(return_code, SQL_SUCCESS, "alloc statement");
    let (return_code, stmt2) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(return_code, SQL_SUCCESS, "alloc second statement");

    // stmt2 fetches customer ids into a bound buffer; the third fetch leaves
    // 3 there for the copied binding to execute.
    let mut fetch_sql = b"select customer_id from customers order by customer_id\0".to_vec();
    assert_eq!(
        exec_direct(stmt2, Some(fetch_sql.as_mut_slice()), NTS),
        SQL_SUCCESS,
        "exec_direct: {}",
        diagnostics(SQL_HANDLE_STMT, stmt2)
    );
    let mut customer_id: i32 = 0;
    let mut fetch_indicator: SQLLEN = 0;
    // SAFETY: the buffer is a live SQL_C_SLONG cell and the indicator is a live
    // SQLLEN; both outlive the binding.
    assert_eq!(
        unsafe {
            SQLBindCol(
                stmt2,
                1,
                SQL_C_SLONG,
                (&mut customer_id as *mut i32).cast(),
                4,
                &mut fetch_indicator,
            )
        },
        SQL_SUCCESS,
        "bind column: {}",
        diagnostics(SQL_HANDLE_STMT, stmt2)
    );
    for expected in [1i32, 2, 3] {
        assert_eq!(fetch(stmt2), SQL_SUCCESS, "fetch {expected}");
        assert_eq!(customer_id, expected);
        assert_eq!(fetch_indicator, 4);
    }

    // The reference's row-to-parameter use case: copy the fetched ARD binding
    // to a prepared statement's APD, then execute it.
    assert_eq!(close_cursor(stmt2), SQL_SUCCESS);
    let mut lookup = b"select name from customers where customer_id = ?\0".to_vec();
    assert_eq!(
        prepare(stmt, Some(lookup.as_mut_slice()), NTS),
        SQL_SUCCESS,
        "prepare: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );

    // Seed the APD with the pre-copy value 1; the copy retains this SQL side
    // but replaces the C-side buffer.
    let mut seed: i32 = 1;
    let mut seed_indicator: SQLLEN = 4;
    assert_eq!(
        bind_parameter(
            stmt,
            1,
            SQL_PARAM_INPUT,
            SQL_C_SLONG,
            SQL_INTEGER,
            10,
            0,
            (&mut seed as *mut i32).cast(),
            4,
            &mut seed_indicator,
        ),
        SQL_SUCCESS
    );

    let (return_code, ard2) = get_stmt_attr_handle(stmt2, SQL_ATTR_APP_ROW_DESC);
    assert_eq!(return_code, SQL_SUCCESS);
    assert!(!ard2.is_null());
    let (return_code, apd) = get_stmt_attr_handle(stmt, SQL_ATTR_APP_PARAM_DESC);
    assert_eq!(return_code, SQL_SUCCESS);
    assert!(!apd.is_null());

    assert_eq!(copy_desc(ard2, apd), SQL_SUCCESS);
    assert_eq!(
        execute(stmt),
        SQL_SUCCESS,
        "execute: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );

    // The copied buffer (3) drove the lookup, not the pre-copy binding (1).
    assert_eq!(fetch(stmt), SQL_SUCCESS);
    let (return_code, text, length) = get_data(stmt, 1, SQL_C_CHAR, 16);
    assert_eq!(
        return_code,
        SQL_SUCCESS,
        "get_data: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(text.as_deref(), Some("Carol"));
    assert_eq!(length, Some(5));

    expect_success(free_handle(SQL_HANDLE_STMT, stmt2), "free stmt2");
    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free stmt");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free dbc");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free env");
}

#[test]
fn describe_param_reports_a_transport_failure() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    // The mock exits after the prepare reply, so describe_param fails on the
    // pipe and the host shuts the environment down.
    config.set_mode("die-after-prepare");
    let env = alloc_env();
    let pid = config.read_pid();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (return_code, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(return_code, SQL_SUCCESS, "alloc statement");

    let mut sql = b"select * from customers where name = ?\0".to_vec();
    assert_eq!(
        prepare(stmt, Some(sql.as_mut_slice()), NTS),
        SQL_SUCCESS,
        "prepare: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(describe_param(stmt, 1).0, SQL_ERROR);
    expect_sqlstate(
        SQL_HANDLE_STMT,
        stmt,
        "08S01",
        "describe_param after sidecar exit",
    );
    assert!(
        process_exited(pid),
        "a transport failure during describe_param must leave the sidecar exited"
    );

    config.clear_mode();
    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free STMT after 08S01");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC after 08S01");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV after 08S01");
}

#[test]
fn bind_parameter_rejects_a_parameter_number_above_the_host_cap() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let stmt = statement();

    let mut value: i32 = 7;
    let mut indicator: SQLLEN = 4;
    // An in-range bind gives both the APD and the IPD a record.
    assert_eq!(
        bind_parameter(
            stmt,
            1,
            SQL_PARAM_INPUT,
            SQL_C_SLONG,
            SQL_INTEGER,
            10,
            0,
            (&mut value as *mut i32).cast(),
            4,
            &mut indicator,
        ),
        SQL_SUCCESS,
        "in-range bind: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );

    let (return_code, apd) = get_stmt_attr_handle(stmt, SQL_ATTR_APP_PARAM_DESC);
    assert_eq!(return_code, SQL_SUCCESS, "read the implicit APD");
    let (return_code, ipd) = get_stmt_attr_handle(stmt, SQL_ATTR_IMP_PARAM_DESC);
    assert_eq!(return_code, SQL_SUCCESS, "read the implicit IPD");
    let descriptor_count = |desc: SQLHDESC| {
        let (return_code, count) = get_desc_field_numeric(desc, 0, SQL_DESC_COUNT as SQLSMALLINT);
        assert_eq!(return_code, SQL_SUCCESS, "read SQL_DESC_COUNT");
        count
    };
    assert_eq!((descriptor_count(apd), descriptor_count(ipd)), (1, 1));

    let before = config.reported();
    for number in [(SQLSMALLINT::MAX as SQLUSMALLINT) + 1, SQLUSMALLINT::MAX] {
        assert_eq!(
            bind_parameter(
                stmt,
                number,
                SQL_PARAM_INPUT,
                SQL_C_SLONG,
                SQL_INTEGER,
                10,
                0,
                (&mut value as *mut i32).cast(),
                4,
                &mut indicator,
            ),
            SQL_ERROR,
            "parameter {number}"
        );
        expect_sqlstate(
            SQL_HANDLE_STMT,
            stmt,
            "07009",
            "parameter number above the host cap",
        );
    }

    // Neither list grows, the earlier binding is unchanged, and no frame
    // reaches the sidecar.
    assert_eq!((descriptor_count(apd), descriptor_count(ipd)), (1, 1));
    assert_eq!(
        config.reported(),
        before,
        "SQLBindParameter must not send a sidecar frame"
    );

    // The number gate runs before the kind check: an invalid kind at a number
    // above the cap is still 07009, not HY105.
    assert_eq!(
        bind_parameter(
            stmt,
            (SQLSMALLINT::MAX as SQLUSMALLINT) + 1,
            0,
            SQL_C_SLONG,
            SQL_INTEGER,
            10,
            0,
            (&mut value as *mut i32).cast(),
            4,
            &mut indicator,
        ),
        SQL_ERROR
    );
    expect_sqlstate(
        SQL_HANDLE_STMT,
        stmt,
        "07009",
        "the number gate precedes the kind check",
    );
    assert_eq!((descriptor_count(apd), descriptor_count(ipd)), (1, 1));

    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free STMT");
}

/// `ValueType` SQL_APD_TYPE resolves the C type from the APD record.
#[test]
fn bind_parameter_accepts_sql_apd_type() {
    /// The descriptor-driven parameter pseudo C type (`sql.h`).
    const SQL_APD_TYPE: SQLSMALLINT = -100;

    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let stmt = statement();
    let mut lookup = b"select name from customers where customer_id = ?\0".to_vec();
    assert_eq!(
        prepare(stmt, Some(lookup.as_mut_slice()), NTS),
        SQL_SUCCESS,
        "prepare: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );

    // With no APD concise type the pseudo-type is HY003.
    let mut unset_value: i32 = 3;
    let mut unset_indicator: SQLLEN = 4;
    assert_eq!(
        bind_parameter(
            stmt,
            1,
            SQL_PARAM_INPUT,
            SQL_APD_TYPE,
            SQL_INTEGER,
            10,
            0,
            (&mut unset_value as *mut i32).cast(),
            4,
            &mut unset_indicator,
        ),
        SQL_ERROR
    );
    expect_sqlstate(
        SQL_HANDLE_STMT,
        stmt,
        "HY003",
        "APD_TYPE with no APD concise type",
    );

    // Setting the APD concise type makes the same bind executable.
    let (return_code, apd) = get_stmt_attr_handle(stmt, SQL_ATTR_APP_PARAM_DESC);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(
        set_desc_field_numeric(
            apd,
            1,
            SQL_DESC_CONCISE_TYPE as SQLSMALLINT,
            SQL_C_SLONG as SQLLEN,
            0,
        ),
        SQL_SUCCESS
    );
    let mut value: i32 = 3;
    let mut indicator: SQLLEN = 4;
    assert_eq!(
        bind_parameter(
            stmt,
            1,
            SQL_PARAM_INPUT,
            SQL_APD_TYPE,
            SQL_INTEGER,
            10,
            0,
            (&mut value as *mut i32).cast(),
            4,
            &mut indicator,
        ),
        SQL_SUCCESS,
        "bind with APD_TYPE: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );

    assert_eq!(
        execute(stmt),
        SQL_SUCCESS,
        "execute: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(fetch(stmt), SQL_SUCCESS);
    let (return_code, text, _) = get_data(stmt, 1, SQL_C_CHAR, 64);
    assert_eq!((return_code, text.as_deref()), (SQL_SUCCESS, Some("Carol")));
}

#[test]
fn bind_parameter_accepts_streamed_kinds_and_reports_parameter_type() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let stmt = statement();
    let before = config.reported();
    let mut token: i32 = 1;
    let mut indicator: SQLLEN = SQL_DATA_AT_EXEC;

    // SQL_PARAM_INPUT_OUTPUT_STREAM (8) binds with a data-at-execution
    // indicator and an application token.
    assert_eq!(
        bind_parameter(
            stmt,
            1,
            SQL_PARAM_INPUT_OUTPUT_STREAM,
            SQL_C_CHAR,
            SQL_TYPE_VARCHAR,
            20,
            0,
            (&mut token as *mut i32).cast(),
            0,
            &mut indicator,
        ),
        SQL_SUCCESS,
        "input/output stream bind: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );

    // SQL_PARAM_OUTPUT_STREAM (16) binds with a data-at-execution indicator.
    assert_eq!(
        bind_parameter(
            stmt,
            2,
            SQL_PARAM_OUTPUT_STREAM,
            SQL_C_CHAR,
            SQL_TYPE_VARCHAR,
            20,
            0,
            (&mut token as *mut i32).cast(),
            0,
            &mut indicator,
        ),
        SQL_SUCCESS,
        "output stream bind: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );

    // SQL_DESC_PARAMETER_TYPE reports the bound kind on the IPD (the
    // reference's field) and the APD (the host mirrors the binding there).
    let (return_code, ipd) = get_stmt_attr_handle(stmt, SQL_ATTR_IMP_PARAM_DESC);
    assert_eq!(return_code, SQL_SUCCESS, "read the implicit IPD");
    let (return_code, apd) = get_stmt_attr_handle(stmt, SQL_ATTR_APP_PARAM_DESC);
    assert_eq!(return_code, SQL_SUCCESS, "read the implicit APD");
    for (desc, name) in [(ipd, "IPD"), (apd, "APD")] {
        for (record, expected) in [
            (1, SQL_PARAM_INPUT_OUTPUT_STREAM),
            (2, SQL_PARAM_OUTPUT_STREAM),
        ] {
            let (return_code, value) =
                get_desc_field_numeric(desc, record, SQL_DESC_PARAMETER_TYPE as SQLSMALLINT);
            assert_eq!(
                return_code, SQL_SUCCESS,
                "{name} record {record} parameter type"
            );
            assert_eq!(
                value,
                SQLLEN::from(expected),
                "{name} record {record} parameter type"
            );
        }
    }

    // SQL_PARAM_OUTPUT_STREAM ignores StrLen_or_IndPtr at input: an ordinary
    // length, a null indicator, and both pointers null all bind.
    let mut ordinary: SQLLEN = 9;
    assert_eq!(
        bind_parameter(
            stmt,
            3,
            SQL_PARAM_OUTPUT_STREAM,
            SQL_C_CHAR,
            SQL_TYPE_VARCHAR,
            20,
            0,
            (&mut token as *mut i32).cast(),
            0,
            &mut ordinary,
        ),
        SQL_SUCCESS,
        "output stream with an ordinary indicator: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(
        bind_parameter(
            stmt,
            3,
            SQL_PARAM_OUTPUT_STREAM,
            SQL_C_CHAR,
            SQL_TYPE_VARCHAR,
            20,
            0,
            (&mut token as *mut i32).cast(),
            0,
            std::ptr::null_mut(),
        ),
        SQL_SUCCESS,
        "output stream with a null indicator: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(
        bind_parameter(
            stmt,
            3,
            SQL_PARAM_OUTPUT_STREAM,
            SQL_C_CHAR,
            SQL_TYPE_VARCHAR,
            20,
            0,
            std::ptr::null_mut(),
            0,
            std::ptr::null_mut(),
        ),
        SQL_SUCCESS,
        "output stream with both pointers null: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );

    // SQL_PARAM_INPUT_OUTPUT_STREAM is not SQL_PARAM_OUTPUT, so both null
    // pointers stays HY009.
    assert_eq!(
        bind_parameter(
            stmt,
            4,
            SQL_PARAM_INPUT_OUTPUT_STREAM,
            SQL_C_CHAR,
            SQL_TYPE_VARCHAR,
            20,
            0,
            std::ptr::null_mut(),
            0,
            std::ptr::null_mut(),
        ),
        SQL_ERROR,
        "input/output stream with both pointers null"
    );
    expect_sqlstate(
        SQL_HANDLE_STMT,
        stmt,
        "HY009",
        "input/output stream both null pointers",
    );

    // Binding is host-local: no frame reaches the sidecar.
    assert_eq!(
        config.reported(),
        before,
        "SQLBindParameter with a streamed kind must not send a sidecar frame"
    );
}

#[test]
fn streamed_input_output_parameter_with_an_input_buffer_is_07007_at_execute() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let stmt = statement();
    let mut query = b"select name from customers where customer_id = ?\0".to_vec();
    assert_eq!(
        prepare(stmt, Some(query.as_mut_slice()), NTS),
        SQL_SUCCESS,
        "prepare: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );

    // SQL_PARAM_INPUT_OUTPUT_STREAM with an ordinary length indicator is an
    // input bound buffer, which the reference forbids for this kind: 07007 at
    // execute, before any frame.
    let mut token: i32 = 1;
    let mut ordinary: SQLLEN = 9;
    assert_eq!(
        bind_parameter(
            stmt,
            1,
            SQL_PARAM_INPUT_OUTPUT_STREAM,
            SQL_C_CHAR,
            SQL_TYPE_VARCHAR,
            20,
            0,
            (&mut token as *mut i32).cast(),
            0,
            &mut ordinary,
        ),
        SQL_SUCCESS,
        "bind streamed input/output: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    let before = config.reported();
    assert_eq!(execute(stmt), SQL_ERROR);
    expect_sqlstate(
        SQL_HANDLE_STMT,
        stmt,
        "07007",
        "streamed input/output with an input bound buffer",
    );
    assert_eq!(
        config.reported(),
        before,
        "the 07007 check must reject before any execute frame"
    );

    // SQL_NTS is not one of the four allowed indicators either.
    let mut nts: SQLLEN = SQLLEN::from(SQL_NTS);
    assert_eq!(
        bind_parameter(
            stmt,
            1,
            SQL_PARAM_INPUT_OUTPUT_STREAM,
            SQL_C_CHAR,
            SQL_TYPE_VARCHAR,
            20,
            0,
            (&mut token as *mut i32).cast(),
            0,
            &mut nts,
        ),
        SQL_SUCCESS,
        "rebind streamed input/output with SQL_NTS: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(execute(stmt), SQL_ERROR);
    expect_sqlstate(
        SQL_HANDLE_STMT,
        stmt,
        "07007",
        "streamed input/output with SQL_NTS",
    );
    assert_eq!(config.reported(), before, "no frame for SQL_NTS");

    // A null indicator pointer is not one of the four allowed indicators: the
    // driver assumes a non-NULL input value, so it is an input bound buffer.
    assert_eq!(
        bind_parameter(
            stmt,
            1,
            SQL_PARAM_INPUT_OUTPUT_STREAM,
            SQL_C_CHAR,
            SQL_TYPE_VARCHAR,
            20,
            0,
            (&mut token as *mut i32).cast(),
            0,
            std::ptr::null_mut(),
        ),
        SQL_SUCCESS,
        "rebind streamed input/output with a null indicator: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(execute(stmt), SQL_ERROR);
    expect_sqlstate(
        SQL_HANDLE_STMT,
        stmt,
        "07007",
        "streamed input/output with a null indicator",
    );
    assert_eq!(config.reported(), before, "no frame for a null indicator");

    // The prepared state survives the validation failure: rebinding as an
    // ordinary input parameter executes the prepared statement.
    let mut value: i32 = 3;
    let mut value_indicator: SQLLEN = 4;
    assert_eq!(
        bind_parameter(
            stmt,
            1,
            SQL_PARAM_INPUT,
            SQL_C_SLONG,
            SQL_INTEGER,
            10,
            0,
            (&mut value as *mut i32).cast(),
            4,
            &mut value_indicator,
        ),
        SQL_SUCCESS,
        "rebind as input: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(
        execute(stmt),
        SQL_SUCCESS,
        "execute after rebind: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(fetch(stmt), SQL_SUCCESS);
    let (return_code, text, length) = get_data(stmt, 1, SQL_C_CHAR, 16);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(text.as_deref(), Some("Carol"));
    assert_eq!(length, Some(5));

    // The 07007 check precedes the data-at-execution SQL_NEED_DATA path: a
    // disallowed kind-8 binding alongside a data-at-execution input binding
    // is 07007, not SQL_NEED_DATA.
    let stmt2 = statement();
    let mut two_markers =
        b"select name from customers where customer_id = ? and name = ?\0".to_vec();
    assert_eq!(
        prepare(stmt2, Some(two_markers.as_mut_slice()), NTS),
        SQL_SUCCESS,
        "prepare two markers: {}",
        diagnostics(SQL_HANDLE_STMT, stmt2)
    );
    let mut ordinary2: SQLLEN = 9;
    assert_eq!(
        bind_parameter(
            stmt2,
            1,
            SQL_PARAM_INPUT_OUTPUT_STREAM,
            SQL_C_CHAR,
            SQL_TYPE_VARCHAR,
            20,
            0,
            (&mut token as *mut i32).cast(),
            0,
            &mut ordinary2,
        ),
        SQL_SUCCESS,
        "bind streamed input/output: {}",
        diagnostics(SQL_HANDLE_STMT, stmt2)
    );
    let mut dae: SQLLEN = SQL_DATA_AT_EXEC;
    assert_eq!(
        bind_parameter(
            stmt2,
            2,
            SQL_PARAM_INPUT,
            SQL_C_CHAR,
            SQL_TYPE_VARCHAR,
            20,
            0,
            (&mut token as *mut i32).cast(),
            0,
            &mut dae,
        ),
        SQL_SUCCESS,
        "bind data-at-execution input: {}",
        diagnostics(SQL_HANDLE_STMT, stmt2)
    );
    let before2 = config.reported();
    assert_eq!(execute(stmt2), SQL_ERROR);
    expect_sqlstate(
        SQL_HANDLE_STMT,
        stmt2,
        "07007",
        "streamed input/output with an input bound buffer alongside data-at-execution",
    );
    assert_eq!(
        config.reported(),
        before2,
        "the 07007 check must precede the data-at-execution path"
    );
}

#[test]
fn streamed_input_output_parameter_with_an_input_buffer_is_07007_at_exec_direct() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let stmt = statement();
    let mut token: i32 = 1;
    let mut ordinary: SQLLEN = 9;
    assert_eq!(
        bind_parameter(
            stmt,
            1,
            SQL_PARAM_INPUT_OUTPUT_STREAM,
            SQL_C_CHAR,
            SQL_TYPE_VARCHAR,
            20,
            0,
            (&mut token as *mut i32).cast(),
            0,
            &mut ordinary,
        ),
        SQL_SUCCESS,
        "bind streamed input/output: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    let before = config.reported();
    let mut query = b"select name from customers where customer_id = ?\0".to_vec();
    assert_eq!(
        exec_direct(stmt, Some(query.as_mut_slice()), NTS),
        SQL_ERROR
    );
    expect_sqlstate(
        SQL_HANDLE_STMT,
        stmt,
        "07007",
        "streamed input/output with an input bound buffer at SQLExecDirect",
    );
    assert_eq!(
        config.reported(),
        before,
        "the 07007 check must reject before any exec_direct frame"
    );
}

#[test]
fn streamed_parameter_allowed_indicators_do_not_return_hyc00_at_execute() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let stmt = statement();
    let mut query = b"select name from customers where customer_id = ?\0".to_vec();
    assert_eq!(
        prepare(stmt, Some(query.as_mut_slice()), NTS),
        SQL_SUCCESS,
        "prepare: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    let mut token: i32 = 1;

    // Kind 8 with the four indicators the reference allows no longer hits a
    // HYC00 streaming boundary: NULL input executes, DEFAULT_PARAM stays
    // 07S01, and the two DAE markers enter SQL_NEED_DATA.
    for (name, indicator, expected) in [
        ("SQL_NULL_DATA", SQL_NULL_DATA, SQL_SUCCESS),
        ("SQL_DEFAULT_PARAM", SQL_DEFAULT_PARAM, SQL_ERROR),
        ("SQL_DATA_AT_EXEC", SQL_DATA_AT_EXEC, SQL_NEED_DATA),
        (
            "SQL_LEN_DATA_AT_EXEC(10)",
            SQL_LEN_DATA_AT_EXEC_OFFSET - 10,
            SQL_NEED_DATA,
        ),
    ] {
        let mut indicator = indicator;
        assert_eq!(
            bind_parameter(
                stmt,
                1,
                SQL_PARAM_INPUT_OUTPUT_STREAM,
                SQL_C_CHAR,
                SQL_TYPE_VARCHAR,
                20,
                0,
                (&mut token as *mut i32).cast(),
                0,
                &mut indicator,
            ),
            SQL_SUCCESS,
            "bind streamed input/output with {name}: {}",
            diagnostics(SQL_HANDLE_STMT, stmt)
        );
        let before = config.reported();
        assert_eq!(execute(stmt), expected, "execute with {name}");
        match name {
            "SQL_DEFAULT_PARAM" => {
                expect_sqlstate(
                    SQL_HANDLE_STMT,
                    stmt,
                    "07S01",
                    "streamed input/output with SQL_DEFAULT_PARAM",
                );
                assert_eq!(
                    config.reported(),
                    before,
                    "SQL_DEFAULT_PARAM is rejected before any execute frame"
                );
            }
            "SQL_NULL_DATA" => {
                assert_eq!(
                    free_stmt(stmt, SQL_CLOSE),
                    SQL_SUCCESS,
                    "close the result set after NULL input"
                );
            }
            _ => {
                assert_eq!(
                    config.reported(),
                    before,
                    "a DAE execute sends no frame before the data ({name})"
                );
                assert_eq!(cancel(stmt), SQL_SUCCESS, "cancel {name}");
                assert_eq!(
                    free_stmt(stmt, SQL_CLOSE),
                    SQL_SUCCESS,
                    "return to the prepared state after cancel ({name})"
                );
            }
        }
    }

    // Kind 16 ignores its indicator at input: SQL_DATA_AT_EXEC, an ordinary
    // length, and both pointers null all execute with SQL_SUCCESS and never
    // enter SQL_NEED_DATA or HYC00.
    let mut query2 = b"select name from customers order by customer_id\0".to_vec();
    assert_eq!(
        free_stmt(stmt, SQL_CLOSE),
        SQL_SUCCESS,
        "reset after kind-8 cases"
    );
    assert_eq!(
        prepare(stmt, Some(query2.as_mut_slice()), NTS),
        SQL_SUCCESS,
        "prepare kind-16 query: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    for (name, pointer_nulls) in [
        ("SQL_DATA_AT_EXEC", false),
        ("ordinary length", false),
        ("both pointers null", true),
    ] {
        let mut data_at_exec: SQLLEN = SQL_DATA_AT_EXEC;
        let mut ordinary: SQLLEN = 9;
        let indicator: *mut SQLLEN = match name {
            "SQL_DATA_AT_EXEC" => &mut data_at_exec,
            "ordinary length" => &mut ordinary,
            _ => std::ptr::null_mut(),
        };
        let value: *mut std::ffi::c_void = if pointer_nulls {
            std::ptr::null_mut()
        } else {
            (&mut token as *mut i32).cast()
        };
        assert_eq!(
            bind_parameter(
                stmt,
                1,
                SQL_PARAM_OUTPUT_STREAM,
                SQL_C_CHAR,
                SQL_TYPE_VARCHAR,
                20,
                0,
                value,
                0,
                indicator,
            ),
            SQL_SUCCESS,
            "bind streamed output with {name}: {}",
            diagnostics(SQL_HANDLE_STMT, stmt)
        );
        assert_eq!(
            execute(stmt),
            SQL_SUCCESS,
            "streamed output with {name} must execute, not enter SQL_NEED_DATA or HYC00: {}",
            diagnostics(SQL_HANDLE_STMT, stmt)
        );
        assert_eq!(
            free_stmt(stmt, SQL_CLOSE),
            SQL_SUCCESS,
            "close the result set after kind 16 ({name})"
        );
    }
}

#[test]
fn streamed_parameter_allowed_indicator_exec_direct_enters_need_data() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let stmt = statement();
    let mut token: i32 = 1;
    let mut data_at_exec: SQLLEN = SQL_DATA_AT_EXEC;
    assert_eq!(
        bind_parameter(
            stmt,
            1,
            SQL_PARAM_INPUT_OUTPUT_STREAM,
            SQL_C_CHAR,
            SQL_TYPE_VARCHAR,
            20,
            0,
            (&mut token as *mut i32).cast(),
            0,
            &mut data_at_exec,
        ),
        SQL_SUCCESS,
        "bind streamed input/output: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    let before = config.reported();
    let mut query = b"select name from customers where customer_id = ?\0".to_vec();
    assert_eq!(
        exec_direct(stmt, Some(query.as_mut_slice()), NTS),
        SQL_NEED_DATA,
        "kind-8 DAE at SQLExecDirect must enter SQL_NEED_DATA, not HYC00: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(
        config.reported(),
        before,
        "SQLExecDirect entering SQL_NEED_DATA sends no exec_direct frame"
    );
    assert_eq!(cancel(stmt), SQL_SUCCESS, "cancel the NEED_DATA sequence");
}
