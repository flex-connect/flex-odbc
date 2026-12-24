//! SDK conformance: the `SQL_NEED_DATA` function-sequence gate.
//!
//! While a statement is in `SQL_NEED_DATA`, every entrypoint that would start a
//! new operation or change state is `SQL_ERROR`/`HY010`; the sequence functions
//! `SQLParamData`/`SQLPutData` remain the only calls allowed. The reference
//! digest is in `docs/test-specs/phase-10/call-lifetime.md`.

#![allow(clippy::too_many_lines)]

use flex_odbc_test_harness::*;

const NTS: SQLINTEGER = SQL_NTS as SQLINTEGER;
const SQL_C_CHAR: SQLSMALLINT = 1;
const SQL_C_LONG: SQLSMALLINT = 4;
const SQL_INTEGER: SQLSMALLINT = 4;
const NULLABLE: &[u8] = b"select cast(null as int) as nullable_value where 1 = ?\0";

fn statement() -> (SQLHANDLE, SQLHDBC, SQLHSTMT) {
    let env = alloc_env();
    let dbc = alloc_connect(env);
    let mut input = b"DSN=mock;\0".to_vec();
    let mut out = [0u8; 128];
    let (connected, _) = driver_connect(dbc, &mut input, &mut out);
    expect_success(connected, "connect");
    let (return_code, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    expect_success(return_code, "alloc STMT");
    (env, dbc, stmt)
}

fn expect_gate(stmt: SQLHSTMT, what: &str, return_code: SQLRETURN) {
    assert_eq!(
        return_code, SQL_ERROR,
        "{what} must fail while the statement is in SQL_NEED_DATA"
    );
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY010", what);
}

fn report_count(report: &str, line: &str) -> usize {
    report
        .lines()
        .filter(|candidate| *candidate == line)
        .count()
}

fn connect_dbc(dbc: SQLHDBC) {
    let mut input = b"DSN=mock;\0".to_vec();
    let mut out = [0u8; 128];
    let (connected, _) = driver_connect(dbc, &mut input, &mut out);
    expect_success(connected, "connect");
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

#[test]
fn need_data_blocks_the_statement_entrypoints_through_the_dll() {
    let sidecar = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let (env, dbc, stmt) = statement();

    let mut query = NULLABLE.to_vec();
    assert_eq!(
        prepare(stmt, Some(query.as_mut_slice()), NTS),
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
    assert_eq!(
        execute(stmt),
        SQL_NEED_DATA,
        "the data-at-execution execute enters SQL_NEED_DATA: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );

    // Every entrypoint that would start a new operation or change state is
    // gated. Parameter 2 keeps the data-at-execution binding intact.
    let mut second_indicator: SQLLEN = 0;
    let mut second_value: i32 = 1;
    // SAFETY: the buffers outlive the call.
    let bind_return = unsafe {
        SQLBindParameter(
            stmt,
            2,
            SQL_PARAM_INPUT,
            SQL_C_LONG,
            SQL_INTEGER,
            0,
            0,
            std::ptr::addr_of_mut!(second_value).cast(),
            std::mem::size_of::<i32>() as SQLLEN,
            std::ptr::addr_of_mut!(second_indicator),
        )
    };
    expect_gate(stmt, "SQLBindParameter", bind_return);

    // SAFETY: the handle and value are valid for the call.
    expect_gate(stmt, "SQLSetStmtAttr", unsafe {
        SQLSetStmtAttr(stmt, SQL_ATTR_QUERY_TIMEOUT, 0 as SQLPOINTER, 0)
    });

    let mut direct = b"select 1\0".to_vec();
    // SAFETY: the text buffer outlives the call.
    expect_gate(stmt, "SQLExecDirect", unsafe {
        SQLExecDirect(stmt, direct.as_mut_ptr(), NTS)
    });

    let mut prepare_text = b"select 2\0".to_vec();
    // SAFETY: the text buffer outlives the call.
    expect_gate(stmt, "SQLPrepare", unsafe {
        SQLPrepare(stmt, prepare_text.as_mut_ptr(), NTS)
    });

    expect_gate(stmt, "SQLExecute", execute(stmt));

    expect_gate(
        stmt,
        "SQLFetch",
        // SAFETY: the statement handle is live.
        unsafe { SQLFetch(stmt) },
    );

    let mut value: i32 = 0;
    let mut length: SQLLEN = 0;
    // SAFETY: the output buffers outlive the call.
    expect_gate(stmt, "SQLGetData", unsafe {
        SQLGetData(
            stmt,
            1,
            SQL_C_LONG,
            std::ptr::addr_of_mut!(value).cast(),
            std::mem::size_of::<i32>() as SQLLEN,
            std::ptr::addr_of_mut!(length),
        )
    });

    // SAFETY: the statement handle is live.
    expect_gate(stmt, "SQLCloseCursor", unsafe { SQLCloseCursor(stmt) });

    // Freeing the statement is gated too, and the handle stays valid.
    // SAFETY: the statement handle is live.
    assert_eq!(
        free_handle(SQL_HANDLE_STMT, stmt),
        SQL_ERROR,
        "SQLFreeHandle(STMT) is a sequence error in SQL_NEED_DATA"
    );
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY010", "SQLFreeHandle(STMT)");
    assert!(
        !diagnostics(SQL_HANDLE_STMT, stmt).is_empty(),
        "the gated free leaves the handle valid"
    );

    // The connection-level attribute setters are gated too: a statement on the
    // connection is in SQL_NEED_DATA, so both the ANSI and wide forms fail on
    // the DBC handle and send no request.
    let set_before = report_count(&sidecar.reported(), "request set_attribute");
    // SAFETY: the connection handle is live and integer attributes are passed
    // by value in ValuePtr.
    let ansi_return = unsafe {
        SQLSetConnectAttr(
            dbc,
            SQL_ATTR_ACCESS_MODE,
            SQL_MODE_READ_ONLY as SQLPOINTER,
            0,
        )
    };
    assert_eq!(
        ansi_return, SQL_ERROR,
        "SQLSetConnectAttr must fail while a statement is in SQL_NEED_DATA"
    );
    expect_sqlstate(SQL_HANDLE_DBC, dbc, "HY010", "SQLSetConnectAttr");
    // SAFETY: the connection handle is live and integer attributes are passed
    // by value in ValuePtr.
    let wide_return = unsafe {
        SQLSetConnectAttrW(
            dbc,
            SQL_ATTR_ACCESS_MODE,
            SQL_MODE_READ_ONLY as SQLPOINTER,
            0,
        )
    };
    assert_eq!(
        wide_return, SQL_ERROR,
        "SQLSetConnectAttrW must fail while a statement is in SQL_NEED_DATA"
    );
    expect_sqlstate(SQL_HANDLE_DBC, dbc, "HY010", "SQLSetConnectAttrW");
    assert_eq!(
        report_count(&sidecar.reported(), "request set_attribute"),
        set_before,
        "the gated connection-attribute sets send no request"
    );

    // The sequence still completes and the handles free.
    let (return_code, _token) = param_data(stmt);
    assert_eq!(return_code, SQL_NEED_DATA, "SQLParamData reports the token");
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

    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free STMT");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}

#[test]
fn set_env_attr_is_hy010_during_need_data_phase() {
    let sidecar = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let env = alloc_env();
    // Store ODBC 2 before connections so a rejected phase call can be checked
    // against an unchanged stored version.
    assert_eq!(
        set_env_attr(env, SQL_ATTR_ODBC_VERSION, SQL_OV_ODBC2 as SQLLEN),
        SQL_SUCCESS
    );
    let dbc = alloc_connect(env);
    connect_dbc(dbc);
    let (return_code, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    expect_success(return_code, "alloc STMT");
    let mut query = NULLABLE.to_vec();
    assert_eq!(
        prepare(stmt, Some(query.as_mut_slice()), NTS),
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
        SQL_SUCCESS
    );
    assert_eq!(
        execute(stmt),
        SQL_NEED_DATA,
        "execute: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );

    let before_report = sidecar.reported();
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
        expect_sqlstate(SQL_HANDLE_ENV, env, "HY010", "env set during need data");
    }
    assert_eq!(
        sidecar.reported(),
        before_report,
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

    // Finish the first sequence.
    let (return_code, _token) = param_data(stmt);
    assert_eq!(return_code, SQL_NEED_DATA);
    assert_eq!(put_data(stmt, Some(b"1"), 1), SQL_SUCCESS);
    let (return_code, _token) = param_data(stmt);
    assert_eq!(
        return_code,
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );

    // A second connection on the same environment triggers the gate too.
    let dbc2 = alloc_connect(env);
    connect_dbc(dbc2);
    let (return_code, stmt2) = alloc_handle(SQL_HANDLE_STMT, dbc2);
    expect_success(return_code, "alloc second STMT");
    let mut query2 = NULLABLE.to_vec();
    assert_eq!(
        prepare(stmt2, Some(query2.as_mut_slice()), NTS),
        SQL_SUCCESS
    );
    let mut indicator2: SQLLEN = SQL_DATA_AT_EXEC;
    assert_eq!(
        bind_parameter(
            stmt2,
            1,
            SQL_PARAM_INPUT,
            SQL_C_CHAR,
            SQL_INTEGER,
            0,
            0,
            std::ptr::null_mut(),
            0,
            &mut indicator2,
        ),
        SQL_SUCCESS
    );
    assert_eq!(execute(stmt2), SQL_NEED_DATA);
    let before_second = sidecar.reported();
    assert_eq!(
        set_env_attr(env, SQL_ATTR_OUTPUT_NTS, SQL_TRUE as SQLLEN),
        SQL_ERROR
    );
    expect_sqlstate(SQL_HANDLE_ENV, env, "HY010", "second connection need data");
    assert_eq!(sidecar.reported(), before_second);
    assert_eq!(
        get_env_attr_uinteger(env, SQL_ATTR_ODBC_VERSION),
        (SQL_SUCCESS, SQL_OV_ODBC2 as SQLUINTEGER)
    );
    let (return_code, _token) = param_data(stmt2);
    assert_eq!(return_code, SQL_NEED_DATA);
    assert_eq!(put_data(stmt2, Some(b"1"), 1), SQL_SUCCESS);
    let (return_code, _token) = param_data(stmt2);
    assert_eq!(return_code, SQL_SUCCESS);

    // After the phase ends, the existing behavior returns; the rejected phase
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

    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free STMT");
    expect_success(free_handle(SQL_HANDLE_STMT, stmt2), "free second STMT");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc2), "free second DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}
