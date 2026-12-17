//! SDK conformance: the `SQL_NEED_DATA` function-sequence gate.
//!
//! While a statement is in `SQL_NEED_DATA`, every entrypoint that would start a
//! new operation or change state is `SQL_ERROR`/`HY010`; the sequence functions
//! `SQLParamData`/`SQLPutData` remain the only calls allowed. The reference
//! digest is in `docs/test-specs/phase-10/call-lifetime.md`.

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

#[test]
fn need_data_blocks_the_statement_entrypoints_through_the_dll() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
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
    expect_gate(
        stmt,
        "SQLSetStmtAttr",
        unsafe { SQLSetStmtAttr(stmt, SQL_ATTR_QUERY_TIMEOUT, 0 as SQLPOINTER, 0) },
    );

    let mut direct = b"select 1\0".to_vec();
    // SAFETY: the text buffer outlives the call.
    expect_gate(
        stmt,
        "SQLExecDirect",
        unsafe { SQLExecDirect(stmt, direct.as_mut_ptr(), NTS) },
    );

    let mut prepare_text = b"select 2\0".to_vec();
    // SAFETY: the text buffer outlives the call.
    expect_gate(
        stmt,
        "SQLPrepare",
        unsafe { SQLPrepare(stmt, prepare_text.as_mut_ptr(), NTS) },
    );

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
    expect_gate(
        stmt,
        "SQLGetData",
        unsafe {
            SQLGetData(
                stmt,
                1,
                SQL_C_LONG,
                std::ptr::addr_of_mut!(value).cast(),
                std::mem::size_of::<i32>() as SQLLEN,
                std::ptr::addr_of_mut!(length),
            )
        },
    );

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
