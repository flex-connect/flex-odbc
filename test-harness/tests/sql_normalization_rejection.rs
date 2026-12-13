//! SDK conformance: the host rejects recognized T-SQL before the wire.
//!
//! `SQLExecDirect`/`W`, `SQLPrepare`/`W`, and `SQLNativeSql`/`W` return
//! `SQL_ERROR`/`HYC00` with the exact construct and send no data request
//! (ADR 0017 §3). There is no SQL Server capture; the spec in
//! `docs/test-specs/phase-0/sql-normalization.md` is the oracle.

use std::path::Path;

use flex_odbc_test_harness::*;

const MOCK: &str = env!("CARGO_BIN_EXE_flex-odbc-mock-sidecar");
const NTS: SQLINTEGER = SQL_NTS as SQLINTEGER;
const CUSTOMER_QUERY: &[u8] = b"select customer_id from customers order by customer_id\0";
const REJECTION_PREFIX: &str = "T-SQL-only construct rejected by host SQL normalization: ";

fn config() -> SidecarConfig {
    SidecarConfig::new(Path::new(MOCK))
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

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

/// Assert the one diagnostic a rejection posts: exact SQLSTATE and message,
/// and no second record.
fn expect_rejection(handle_type: SQLSMALLINT, handle: SQLHANDLE, construct: &str, context: &str) {
    assert_eq!(
        diagnostics(handle_type, handle),
        format!("HYC00: {REJECTION_PREFIX}{construct}"),
        "{context}"
    );
    let (second, _) = get_diag_rec(handle_type, handle, 2);
    assert_eq!(
        second, SQL_NO_DATA,
        "{context}: a rejection posts exactly one diagnostic"
    );
}

#[test]
fn exec_direct_rejects_recognized_t_sql_before_the_wire() {
    let sidecar = config();
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (stmt_return, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(stmt_return, SQL_SUCCESS);

    // A successful request first proves the report capture is live.
    let mut prime = CUSTOMER_QUERY.to_vec();
    assert_eq!(
        exec_direct(stmt, Some(prime.as_mut_slice()), NTS),
        SQL_SUCCESS,
        "prime: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    let before = sidecar.reported();
    assert!(
        before.contains("exec_direct "),
        "the report capture is live: {before}"
    );

    let mut text = b"set nocount on\0".to_vec();
    assert_eq!(exec_direct(stmt, Some(text.as_mut_slice()), NTS), SQL_ERROR);
    expect_rejection(SQL_HANDLE_STMT, stmt, "SET NOCOUNT", "exec_direct");
    assert_eq!(
        sidecar.reported(),
        before,
        "a rejected exec_direct must not reach the mock"
    );
}

#[test]
fn exec_direct_w_rejects_recognized_t_sql_before_the_wire() {
    let sidecar = config();
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (stmt_return, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(stmt_return, SQL_SUCCESS);

    let mut prime = CUSTOMER_QUERY.to_vec();
    assert_eq!(
        exec_direct(stmt, Some(prime.as_mut_slice()), NTS),
        SQL_SUCCESS
    );
    let before = sidecar.reported();
    assert!(
        before.contains("exec_direct "),
        "the report capture is live: {before}"
    );

    let text = wide("select top (5) percent a from t");
    assert_eq!(exec_direct_w(stmt, &text, NTS), SQL_ERROR);
    expect_rejection(SQL_HANDLE_STMT, stmt, "TOP PERCENT", "exec_direct_w");
    assert_eq!(
        sidecar.reported(),
        before,
        "a rejected exec_direct_w must not reach the mock"
    );
}

#[test]
fn prepare_rejects_recognized_t_sql_before_the_wire() {
    let sidecar = config();
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (stmt_return, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(stmt_return, SQL_SUCCESS);

    let mut prime = CUSTOMER_QUERY.to_vec();
    assert_eq!(
        prepare(stmt, Some(prime.as_mut_slice()), NTS),
        SQL_SUCCESS,
        "prime: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    let before = sidecar.reported();
    assert!(
        before.contains("prepare "),
        "the report capture is live: {before}"
    );

    let mut text = b"select isnull(a, 0) from t\0".to_vec();
    assert_eq!(prepare(stmt, Some(text.as_mut_slice()), NTS), SQL_ERROR);
    expect_rejection(SQL_HANDLE_STMT, stmt, "ISNULL call", "prepare");
    assert_eq!(
        sidecar.reported(),
        before,
        "a rejected prepare must not reach the mock"
    );
}

#[test]
fn prepare_w_rejects_recognized_t_sql_before_the_wire() {
    let sidecar = config();
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (stmt_return, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(stmt_return, SQL_SUCCESS);

    let mut prime = CUSTOMER_QUERY.to_vec();
    assert_eq!(prepare(stmt, Some(prime.as_mut_slice()), NTS), SQL_SUCCESS);
    let before = sidecar.reported();
    assert!(
        before.contains("prepare "),
        "the report capture is live: {before}"
    );

    let mut text = wide("select getdate()");
    // SAFETY: the statement handle is live and the units are readable for the
    // supplied unit count.
    let return_code = unsafe { SQLPrepareW(stmt, text.as_mut_ptr(), text.len() as SQLINTEGER) };
    assert_eq!(return_code, SQL_ERROR);
    expect_rejection(SQL_HANDLE_STMT, stmt, "GETDATE call", "prepare_w");
    assert_eq!(
        sidecar.reported(),
        before,
        "a rejected prepare_w must not reach the mock"
    );
}

#[test]
fn native_sql_rejects_recognized_t_sql_host_locally() {
    let sidecar = config();
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let before = sidecar.reported();

    let mut text = b"select name from #temp\0".to_vec();
    let mut output = [0xAAu8; 64];
    let mut length: SQLINTEGER = 1234;
    // SAFETY: the connection handle is live, the input is NUL-terminated, the
    // output buffer is writable for its length, and the length pointer is
    // valid.
    let return_code = unsafe {
        SQLNativeSql(
            dbc,
            text.as_mut_ptr(),
            NTS,
            output.as_mut_ptr(),
            output.len() as SQLINTEGER,
            &mut length,
        )
    };
    assert_eq!(return_code, SQL_ERROR);
    expect_rejection(SQL_HANDLE_DBC, dbc, "temp table identifier", "native_sql");
    assert_eq!(output, [0xAAu8; 64], "a rejection writes no output");
    assert_eq!(length, 1234, "a rejection leaves TextLength2Ptr untouched");
    assert_eq!(
        sidecar.reported(),
        before,
        "SQLNativeSql is host-local and sends nothing"
    );
}

#[test]
fn native_sql_w_rejects_recognized_t_sql_host_locally() {
    let sidecar = config();
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let before = sidecar.reported();

    let mut text = wide("select 0x0001ff");
    let mut output = [0xAAAAu16; 64];
    let mut length: SQLINTEGER = 1234;
    // SAFETY: the connection handle is live, the input is readable for its
    // unit count, the output buffer is writable for its length, and the length
    // pointer is valid.
    let return_code = unsafe {
        SQLNativeSqlW(
            dbc,
            text.as_mut_ptr(),
            text.len() as SQLINTEGER,
            output.as_mut_ptr(),
            output.len() as SQLINTEGER,
            &mut length,
        )
    };
    assert_eq!(return_code, SQL_ERROR);
    expect_rejection(SQL_HANDLE_DBC, dbc, "binary literal", "native_sql_w");
    assert_eq!(output, [0xAAAAu16; 64], "a rejection writes no output");
    assert_eq!(length, 1234, "a rejection leaves TextLength2Ptr untouched");
    assert_eq!(
        sidecar.reported(),
        before,
        "SQLNativeSqlW is host-local and sends nothing"
    );
}
