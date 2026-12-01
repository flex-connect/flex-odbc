//! SDK conformance: `SQLGetData` through the mock sidecar.

use flex_odbc_test_harness::*;

const NTS: SQLINTEGER = SQL_NTS as SQLINTEGER;

const CUSTOMER_QUERY: &[u8] = b"select customer_id from customers order by customer_id\0";
const NAME_QUERY: &[u8] = b"select name from customers order by customer_id\0";
const NULL_QUERY: &[u8] = b"select cast(null as int) as nullable_value\0";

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

fn execute(stmt: SQLHSTMT, query: &[u8]) {
    let mut text = query.to_vec();
    assert_eq!(
        exec_direct(stmt, Some(text.as_mut_slice()), NTS),
        SQL_SUCCESS
    );
}

#[test]
fn statement_get_data() {
    let _config = SidecarConfig::new(&mock_sidecar_path());

    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);

    let (stmt_return, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(stmt_return, SQL_SUCCESS);

    // No execution is HY010; an executed statement without a fetched row is
    // the distinct invalid-cursor-state 24000.
    assert_eq!(get_data(stmt, 1, SQL_C_CHAR, 64).0, SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY010", "get_data before execute");

    execute(stmt, CUSTOMER_QUERY);
    assert_eq!(get_data(stmt, 1, SQL_C_CHAR, 64).0, SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "24000", "get_data before fetch");

    assert_eq!(fetch(stmt), SQL_SUCCESS);

    // Column numbers are 1-based and bounded by the result descriptor.
    assert_eq!(get_data(stmt, 0, SQL_C_CHAR, 64).0, SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "07009", "column zero");
    assert_eq!(get_data(stmt, 2, SQL_C_CHAR, 64).0, SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "07009", "column past the result");

    // Only SQL_C_CHAR is implemented.
    assert_eq!(get_data(stmt, 1, 4, 64).0, SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HYC00", "non-character target");

    // A negative buffer length is a length error, not truncation.
    assert_eq!(get_data(stmt, 1, SQL_C_CHAR, -1).0, SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY090", "negative buffer length");

    // A full read returns the value and its length; the next call is empty.
    let (return_code, text, indicator) = get_data(stmt, 1, SQL_C_CHAR, 64);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(text.as_deref(), Some("1"));
    assert_eq!(indicator, Some(1));
    assert_eq!(get_data(stmt, 1, SQL_C_CHAR, 64).0, SQL_NO_DATA);

    // Partial reads continue from the prior offset and report the remaining
    // ANSI length before each call's truncation.
    execute(stmt, NAME_QUERY);
    assert_eq!(fetch(stmt), SQL_SUCCESS);
    let (return_code, text, indicator) = get_data(stmt, 1, SQL_C_CHAR, 3);
    assert_eq!(return_code, SQL_SUCCESS_WITH_INFO);
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "01004", "truncated read");
    assert_eq!(text.as_deref(), Some("Al"));
    assert_eq!(indicator, Some(5));
    let (return_code, text, indicator) = get_data(stmt, 1, SQL_C_CHAR, 64);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(text.as_deref(), Some("ice"));
    assert_eq!(indicator, Some(3));

    // A zero-length buffer is legal and truncates the whole value.
    execute(stmt, NAME_QUERY);
    assert_eq!(fetch(stmt), SQL_SUCCESS);
    let (return_code, text, indicator) = get_data(stmt, 1, SQL_C_CHAR, 0);
    assert_eq!(return_code, SQL_SUCCESS_WITH_INFO);
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "01004", "zero-length buffer");
    assert_eq!(text.as_deref(), Some(""));
    assert_eq!(indicator, Some(5));

    // A NULL cell reports SQL_NULL_DATA and copies nothing.
    execute(stmt, NULL_QUERY);
    assert_eq!(fetch(stmt), SQL_SUCCESS);
    let (return_code, text, indicator) = get_data(stmt, 1, SQL_C_CHAR, 64);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(text, None);
    assert_eq!(indicator, Some(SQL_NULL_DATA));

    // A null target with a positive length is HY009.
    let mut indicator: SQLLEN = 0;
    // SAFETY: the statement is live; the target pointer is intentionally null
    // with a positive length, which the driver rejects before writing.
    assert_eq!(
        unsafe {
            SQLGetData(
                stmt,
                1,
                SQL_C_CHAR,
                std::ptr::null_mut(),
                64,
                &mut indicator,
            )
        },
        SQL_ERROR
    );
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY009", "null target with length");

    // SQLDisconnect invalidates the live statement handle.
    expect_success(disconnect(dbc), "SQLDisconnect");
    assert_eq!(get_data(stmt, 1, SQL_C_CHAR, 64).0, SQL_INVALID_HANDLE);
    expect_success(
        free_handle(SQL_HANDLE_DBC, dbc),
        "free DBC after disconnect",
    );
    expect_success(
        free_handle(SQL_HANDLE_ENV, env),
        "free ENV after disconnect",
    );
}
