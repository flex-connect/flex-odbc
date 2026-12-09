//! SDK conformance tests for attribute-derived per-request deadlines (ADR 0002
//! decisions 2 and 3, ADR 0007 decisions 6-7).
//!
//! A SQL Server capture cannot express a hung sidecar, so these scenarios live
//! here with the mock's `hang`, `hang-<operation>`, and `slow` fault modes. A
//! deadline cancels the in-flight RPC and leaves the session usable.

use std::path::Path;
use std::time::{Duration, Instant};

use flex_odbc_test_harness::*;

fn mock() -> &'static Path {
    Path::new(env!("CARGO_BIN_EXE_flex-odbc-mock-sidecar"))
}

fn set_connect_attribute(dbc: SQLHDBC, attribute: SQLINTEGER, value: isize) -> SQLRETURN {
    // SAFETY: the connection handle is live and integer attributes pass the
    // value in ValuePtr.
    unsafe { SQLSetConnectAttr(dbc, attribute, value as SQLPOINTER, 0) }
}

fn set_stmt_attribute(stmt: SQLHSTMT, attribute: SQLINTEGER, value: isize) -> SQLRETURN {
    // SAFETY: the statement handle is live and integer attributes pass the
    // value in ValuePtr.
    unsafe { SQLSetStmtAttr(stmt, attribute, value as SQLPOINTER, 0) }
}

fn allocate_stmt(dbc: SQLHDBC) -> SQLHSTMT {
    let (return_code, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(return_code, SQL_SUCCESS, "SQLAllocHandle(STMT)");
    stmt
}

#[test]
fn slow_reply_within_the_deadline_succeeds() {
    // The mock delays every reply by 100 ms; a two-second login deadline leaves
    // ample headroom.
    let config = SidecarConfig::new(mock());
    config.set_mode("slow");

    let env = alloc_env();
    let dbc = alloc_connect(env);
    assert_eq!(
        set_connect_attribute(dbc, SQL_ATTR_LOGIN_TIMEOUT, 2),
        SQL_SUCCESS
    );

    let mut input = b"DSN=mock;\0".to_vec();
    let mut out = [0u8; 128];
    let (connected, _) = driver_connect(dbc, &mut input, &mut out);
    assert_eq!(
        connected, SQL_SUCCESS,
        "a slow but in-time reply must still succeed"
    );

    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free dbc");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free env");
    config.clear_mode();
}

/// A statement operation expires under `SQL_ATTR_QUERY_TIMEOUT` with `HYT00`
/// on the statement; the session stays usable.
#[test]
fn query_timeout_expiry_reports_hyt00_on_the_statement() {
    let config = SidecarConfig::new(mock());
    config.set_mode("hang-exec-direct");

    let env = alloc_env();
    let dbc = alloc_connect(env);
    let mut input = b"DSN=mock;\0".to_vec();
    let mut out = [0u8; 128];
    let (connected, _) = driver_connect(dbc, &mut input, &mut out);
    assert_eq!(
        connected,
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );

    let stmt = allocate_stmt(dbc);
    assert_eq!(
        set_stmt_attribute(stmt, SQL_ATTR_QUERY_TIMEOUT, 1),
        SQL_SUCCESS
    );

    let mut sql = b"select 1\0".to_vec();
    let started = Instant::now();
    let return_code = exec_direct(stmt, Some(sql.as_mut_slice()), SQL_NTS.into());
    assert_eq!(return_code, SQL_ERROR, "a hung exec_direct must time out");
    assert!(
        started.elapsed() < Duration::from_secs(10),
        "the query deadline took {:?}",
        started.elapsed()
    );
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HYT00", "exec_direct query deadline");

    config.clear_mode();
}

/// A connect expires under `SQL_ATTR_LOGIN_TIMEOUT` with `HYT00` on the DBC.
#[test]
fn login_timeout_expiry_reports_hyt00_on_the_connection() {
    let config = SidecarConfig::new(mock());
    // `hang` serves the handshake, `alloc_env`, and `alloc_connect`, then
    // withholds `connect`.
    config.set_mode("hang");

    let env = alloc_env();
    let dbc = alloc_connect(env);
    assert_eq!(
        set_connect_attribute(dbc, SQL_ATTR_LOGIN_TIMEOUT, 1),
        SQL_SUCCESS
    );

    let mut input = b"DSN=mock;\0".to_vec();
    let mut out = [0u8; 128];
    let started = Instant::now();
    let (connected, _) = driver_connect(dbc, &mut input, &mut out);
    assert_eq!(connected, SQL_ERROR, "a hung connect must time out");
    assert!(
        started.elapsed() < Duration::from_secs(10),
        "the login deadline took {:?}",
        started.elapsed()
    );
    expect_sqlstate(
        SQL_HANDLE_DBC,
        dbc,
        "HYT00",
        "driver_connect login deadline",
    );

    config.clear_mode();
}

/// A catalog call expires under `SQL_ATTR_CONNECTION_TIMEOUT` with `HYT01` on
/// the statement. A query timeout does not become its source.
#[test]
fn connection_timeout_catalog_reports_hyt01_on_the_statement() {
    let config = SidecarConfig::new(mock());
    config.set_mode("hang-get-tables");

    let env = alloc_env();
    let dbc = alloc_connect(env);
    let mut input = b"DSN=mock;\0".to_vec();
    let mut out = [0u8; 128];
    let (connected, _) = driver_connect(dbc, &mut input, &mut out);
    assert_eq!(
        connected,
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );

    assert_eq!(
        set_connect_attribute(dbc, SQL_ATTR_CONNECTION_TIMEOUT, 1),
        SQL_SUCCESS
    );
    let stmt = allocate_stmt(dbc);
    assert_eq!(
        set_stmt_attribute(stmt, SQL_ATTR_QUERY_TIMEOUT, 30),
        SQL_SUCCESS
    );

    let started = Instant::now();
    let return_code = tables(
        stmt,
        FilterArg::null(),
        FilterArg::null(),
        FilterArg::null(),
        FilterArg::null(),
    );
    assert_eq!(return_code, SQL_ERROR, "a hung SQLTables must time out");
    assert!(
        started.elapsed() < Duration::from_secs(10),
        "the connection deadline took {:?}",
        started.elapsed()
    );
    expect_sqlstate(
        SQL_HANDLE_STMT,
        stmt,
        "HYT01",
        "SQLTables connection deadline",
    );

    config.clear_mode();
}

/// `SQLGetInfo` expires under `SQL_ATTR_CONNECTION_TIMEOUT` with `HYT01` on the
/// DBC.
#[test]
fn connection_timeout_info_reports_hyt01_on_the_connection() {
    let config = SidecarConfig::new(mock());
    config.set_mode("hang-get-info");

    let env = alloc_env();
    let dbc = alloc_connect(env);
    let mut input = b"DSN=mock;\0".to_vec();
    let mut out = [0u8; 128];
    let (connected, _) = driver_connect(dbc, &mut input, &mut out);
    assert_eq!(
        connected,
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );

    assert_eq!(
        set_connect_attribute(dbc, SQL_ATTR_CONNECTION_TIMEOUT, 1),
        SQL_SUCCESS
    );

    let started = Instant::now();
    let (return_code, _, _) = get_info(dbc, SQL_DBMS_NAME, 128, false);
    assert_eq!(return_code, SQL_ERROR, "a hung SQLGetInfo must time out");
    assert!(
        started.elapsed() < Duration::from_secs(10),
        "the connection deadline took {:?}",
        started.elapsed()
    );
    expect_sqlstate(
        SQL_HANDLE_DBC,
        dbc,
        "HYT01",
        "SQLGetInfo connection deadline",
    );

    config.clear_mode();
}
