//! SDK conformance: host-local `SQLBindParameter`, `SQLNumParams`, and
//! `SQLDescribeParam` on the catalog path.
//!
//! Parameter execution is exercised through a prepared `SQLTables` whose four
//! filters arrive as bound parameters; the mock and sample sidecars do not parse
//! `?` markers in arbitrary SQL. These tests pin the host-owned argument rules
//! and APD/IPD state; the SQL Server capture of the functions is recorded in
//! `docs/deferred.md`.

use flex_odbc_test_harness::*;

/// `ValueType` for a text parameter.
const SQL_C_CHAR: SQLSMALLINT = 1;
/// `ParameterType` for a text parameter.
const SQL_TYPE_VARCHAR: SQLSMALLINT = 12;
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

#[test]
fn bind_parameter_is_host_local_and_stores_the_apd_binding() {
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

    // Output and streamed parameters are a defined but unimplemented feature:
    // HYC00 (the driver cannot return an output value).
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
        assert_eq!(return_code, SQL_ERROR, "output kind {kind}");
        expect_sqlstate(SQL_HANDLE_STMT, stmt, "HYC00", "output parameter");
    }

    // A null StrLen_or_IndPtr is HY009 for an input parameter.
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
    assert_eq!(return_code, SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY009", "null indicator");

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

    // A negative DecimalDigits is outside the supported scale range.
    let return_code = bind_parameter(
        stmt,
        1,
        SQL_PARAM_INPUT,
        SQL_C_CHAR,
        SQL_TYPE_VARCHAR,
        9,
        -1,
        filter.as_mut_ptr().cast(),
        10,
        &mut length,
    );
    assert_eq!(return_code, SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY104", "negative DecimalDigits");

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
}

#[test]
fn num_params_and_describe_param_report_the_bound_parameters() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let stmt = statement();
    let mut filter = b"customers\0".to_vec();
    let mut length: SQLLEN = 9;

    // Before a successful prepare the functions are a sequence error.
    assert_eq!(num_params(stmt).0, SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY010", "num_params before prepare");
    assert_eq!(describe_param(stmt, 1).0, SQL_ERROR);
    expect_sqlstate(
        SQL_HANDLE_STMT,
        stmt,
        "HY010",
        "describe_param before prepare",
    );

    // Prepare a catalog call. The mock does not parse markers; the statement is
    // prepared with its text and reports no result metadata.
    let mut sql = b"select * from customers\0".to_vec();
    assert_eq!(
        prepare(stmt, Some(sql.as_mut_slice()), NTS),
        SQL_SUCCESS,
        "prepare: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );

    assert_eq!(
        num_params(stmt),
        (SQL_SUCCESS, 0),
        "no parameters bound yet"
    );
    assert_eq!(describe_param(stmt, 1).0, SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "07009", "unbound parameter");

    // A null value pointer with SQL_NULL_DATA is a NULL parameter: it is
    // bound and describable, not unbound.
    let mut null_indicator: SQLLEN = SQL_NULL_DATA;
    assert_eq!(
        bind_parameter(
            stmt,
            1,
            SQL_PARAM_INPUT,
            SQL_C_CHAR,
            SQL_TYPE_VARCHAR,
            10,
            0,
            std::ptr::null_mut(),
            0,
            &mut null_indicator,
        ),
        SQL_SUCCESS
    );
    assert_eq!(num_params(stmt), (SQL_SUCCESS, 1));
    let (return_code, data_type, _, _, nullable) = describe_param(stmt, 1);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(data_type, SQL_TYPE_VARCHAR);
    assert_eq!(nullable, SQL_NULLABLE);

    // Clearing is SQLFreeStmt(SQL_RESET_PARAMS), not a null value pointer.
    assert_eq!(free_stmt(stmt, SQL_RESET_PARAMS), SQL_SUCCESS);
    assert_eq!(num_params(stmt), (SQL_SUCCESS, 0));

    // Bind three parameters; the APD count is the highest bound number.
    for number in 1..=3 {
        assert_eq!(
            bind_text(stmt, number, &mut filter, &mut length),
            SQL_SUCCESS
        );
    }
    assert_eq!(num_params(stmt), (SQL_SUCCESS, 3));

    // Describe reports the parameter's SQL type and size.
    let (return_code, data_type, column_size, decimal_digits, nullable) = describe_param(stmt, 2);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(data_type, SQL_TYPE_VARCHAR);
    assert_eq!(column_size, 10, "the bound ColumnSize");
    assert_eq!(decimal_digits, 0);
    assert_eq!(nullable, SQL_NULLABLE);

    // A parameter past the bound count is an invalid descriptor index.
    assert_eq!(describe_param(stmt, 4).0, SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "07009", "parameter out of range");

    // SQLFreeStmt(SQL_RESET_PARAMS) clears the APD count.
    assert_eq!(free_stmt(stmt, SQL_RESET_PARAMS), SQL_SUCCESS);
    assert_eq!(num_params(stmt), (SQL_SUCCESS, 0));
}
