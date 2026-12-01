//! SDK conformance: the `SQLAllocHandle(SQL_HANDLE_STMT)` connected gate.

use flex_odbc_test_harness::*;

#[test]
fn statement_allocation_gate() {
    let _config = SidecarConfig::new(&mock_sidecar_path());

    let env = alloc_env();
    let dbc = alloc_connect(env);

    // A statement cannot be allocated on a connection that is not open.
    let (stmt_return, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(stmt_return, SQL_ERROR);
    assert!(stmt.is_null());
    expect_sqlstate(SQL_HANDLE_DBC, dbc, "08003", "alloc STMT before connect");

    // Once the connection is open, allocation succeeds.
    let mut input = b"DSN=mock;\0".to_vec();
    let mut out = [0u8; 128];
    let (connected, _) = driver_connect(dbc, &mut input, &mut out);
    assert_eq!(
        connected,
        SQL_SUCCESS,
        "connect: {}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    let (stmt_return, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(stmt_return, SQL_SUCCESS);
    assert!(!stmt.is_null());
    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free STMT");

    // A disconnected connection cannot allocate a statement.
    expect_success(disconnect(dbc), "SQLDisconnect");
    let (stmt_return, after_disconnect) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(stmt_return, SQL_ERROR);
    assert!(after_disconnect.is_null());
    expect_sqlstate(SQL_HANDLE_DBC, dbc, "08003", "alloc STMT after disconnect");

    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}
