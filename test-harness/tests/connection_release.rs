//! SDK conformance: the notification-only release `SQLFreeHandle(SQL_HANDLE_DBC)`
//! performs through `Connection::release`.
//!
//! The release sends `disconnect` (when the DBC is still connected) and then
//! `free_connect`, both fire-and-forget under the fixed teardown deadline. A
//! failed send leaks the server connection, but the local free still succeeds
//! and leaves the environment usable for another connection.

use flex_odbc_test_harness::*;

fn connect(dbc: SQLHDBC) {
    let mut input = b"DSN=mock;\0".to_vec();
    let mut out = [0u8; 128];
    let (connected, _) = driver_connect(dbc, &mut input, &mut out);
    expect_success(connected, "connect");
}

#[test]
fn a_failed_connection_release_leaves_another_connection_usable() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    config.set_mode("free-connect-fail");

    let env = alloc_env();
    let first_dbc = alloc_connect(env);
    connect(first_dbc);
    let second_dbc = alloc_connect(env);
    connect(second_dbc);

    // A connected DBC is released without a prior SQLDisconnect: the release
    // sends disconnect then free_connect. The free_connect failure is ignored.
    expect_success(
        free_handle(SQL_HANDLE_DBC, first_dbc),
        "free a connected DBC with a failed free_connect",
    );
    assert_eq!(
        free_handle(SQL_HANDLE_DBC, first_dbc),
        SQL_INVALID_HANDLE,
        "the freed DBC token is invalid"
    );

    let reported = config.reported();
    let lines: Vec<&str> = reported.lines().collect();
    let disconnect_at = lines
        .iter()
        .position(|line| *line == "request disconnect")
        .unwrap_or_else(|| panic!("no disconnect notification: {reported:?}"));
    let free_connect_at = lines
        .iter()
        .position(|line| *line == "request free_connect")
        .unwrap_or_else(|| panic!("no free_connect notification: {reported:?}"));
    assert!(
        disconnect_at < free_connect_at,
        "the release order is disconnect then free_connect: {reported:?}"
    );
    // The failure is observable on the surviving environment handle.
    expect_sqlstate(
        SQL_HANDLE_ENV,
        env,
        "08S01",
        "failed connection release",
    );

    // The failure is per-connection: a second connection still executes.
    let (allocated, stmt) = alloc_handle(SQL_HANDLE_STMT, second_dbc);
    expect_success(allocated, "alloc second STMT");
    let mut query = b"select 1\0".to_vec();
    assert_eq!(
        exec_direct(stmt, Some(query.as_mut_slice()), SQL_NTS.into()),
        SQL_SUCCESS,
        "a second connection is unaffected by the failed release: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );

    config.clear_mode();
    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free second STMT");
    expect_success(free_handle(SQL_HANDLE_DBC, second_dbc), "free second DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}
