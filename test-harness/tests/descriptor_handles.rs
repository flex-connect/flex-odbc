//! SDK conformance: explicit `SQL_HANDLE_DESC` allocation and free.
//!
//! Descriptors are host-local ODBC state, so the captured alloc/free, `08003`
//! gate, `HY010` parent rule, and disconnect invalidation are asserted here and
//! the mock's report file proves no sidecar frame is sent.

#![allow(clippy::too_many_lines)]

use flex_odbc_test_harness::*;

#[test]
fn descriptor_handles_are_host_local_and_follow_the_captured_states() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));

    let env = alloc_env();
    let dbc = alloc_connect(env);

    // A connection that is allocated but not open cannot allocate a
    // descriptor; the diagnostic belongs on the DBC.
    let (return_code, desc) = alloc_handle(SQL_HANDLE_DESC, dbc);
    assert_eq!(return_code, SQL_ERROR, "alloc on an unconnected DBC");
    assert!(desc.is_null(), "a failed allocation leaves the output null");
    assert_eq!(
        get_diag_rec(SQL_HANDLE_DBC, dbc, 1).1.as_deref(),
        Some("08003")
    );

    let mut input = b"DSN=mock;\0".to_vec();
    let mut out = [0u8; 128];
    let (connected, _) = driver_connect(dbc, &mut input, &mut out);
    expect_success(connected, "connect");

    // No descriptor operation is reported to the sidecar; the report file must
    // not grow.
    let reported = config.reported();

    let (return_code, desc) = alloc_handle(SQL_HANDLE_DESC, dbc);
    expect_success(return_code, "alloc DESC on an open connection");
    assert!(!desc.is_null(), "a descriptor handle must not be null");

    // A live descriptor blocks freeing its connection.
    assert_eq!(free_handle(SQL_HANDLE_DBC, dbc), SQL_ERROR);
    assert_eq!(
        get_diag_rec(SQL_HANDLE_DBC, dbc, 1).1.as_deref(),
        Some("HY010")
    );

    // A descriptor handle type cannot name a connection handle.
    assert_eq!(free_handle(SQL_HANDLE_DESC, dbc), SQL_INVALID_HANDLE);

    expect_success(free_handle(SQL_HANDLE_DESC, desc), "free DESC");
    assert_eq!(
        free_handle(SQL_HANDLE_DESC, desc),
        SQL_INVALID_HANDLE,
        "a second free of a descriptor is invalid"
    );

    // SQLDisconnect drops descriptors; the stale token is invalid afterwards.
    let (return_code, desc) = alloc_handle(SQL_HANDLE_DESC, dbc);
    expect_success(return_code, "alloc DESC before disconnect");
    // Every descriptor operation so far is host-local.
    assert_eq!(
        config.reported(),
        reported,
        "descriptor operations are host-local and must send no sidecar frame"
    );
    let before_disconnect = config.reported();
    expect_success(disconnect(dbc), "disconnect");
    // Disconnect itself is the only sidecar frame (plus the mock's test-only
    // statement-count line); the descriptor operations around it are
    // host-local.
    assert_eq!(
        config.reported(),
        format!("{before_disconnect}request disconnect\nstatements 1 opened=0 open=0\n"),
        "SQLDisconnect must send exactly one frame"
    );
    let after_disconnect = config.reported();
    assert_eq!(
        free_handle(SQL_HANDLE_DESC, desc),
        SQL_INVALID_HANDLE,
        "disconnect drops the descriptor handle"
    );

    // Allocation after disconnect is 08003 on the still-allocated DBC.
    let (return_code, desc) = alloc_handle(SQL_HANDLE_DESC, dbc);
    assert_eq!(return_code, SQL_ERROR, "alloc on a disconnected DBC");
    assert!(desc.is_null());
    assert_eq!(
        get_diag_rec(SQL_HANDLE_DBC, dbc, 1).1.as_deref(),
        Some("08003")
    );

    assert_eq!(
        config.reported(),
        after_disconnect,
        "descriptor operations are host-local and must send no sidecar frame"
    );

    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}
