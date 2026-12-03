//! SDK conformance tests for handshake and mid-session transport failures.

use flex_odbc_test_harness::*;

#[test]
fn transport_failures() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));

    // --- Handshake failures: the environment cannot be allocated ------
    for mode in [
        "close",
        "garbage",
        "bad-version",
        "truncated-frame",
        "zero-length-frame",
        "oversized-frame",
        "wrong-request-id",
        "no-response-body",
        "alloc-env-fail",
    ] {
        config.set_mode(mode);
        let (return_code, env) = alloc_handle(SQL_HANDLE_ENV, std::ptr::null_mut());
        assert_eq!(
            return_code, SQL_ERROR,
            "mode {mode}: SQLAllocHandle(ENV) should fail"
        );
        assert!(env.is_null(), "mode {mode}: no handle should be returned");
        config.clear_mode();
    }

    // --- Mid-session transport failures -------------------------------
    config.set_mode("die-after-env");
    let env = alloc_env();
    let pid = config.read_pid();
    let (allocated, dbc) = alloc_handle(SQL_HANDLE_DBC, env);
    assert_eq!(
        allocated, SQL_ERROR,
        "alloc_connect should fail after the sidecar exits"
    );
    assert!(dbc.is_null());
    expect_sqlstate(
        SQL_HANDLE_ENV,
        env,
        "08001",
        "alloc_connect after sidecar exit",
    );
    expect_success(
        free_handle(SQL_HANDLE_ENV, env),
        "free env after transport failure",
    );
    assert!(process_exited(pid), "die-after-env sidecar did not exit");
    config.clear_mode();

    // A well-formed frame with undecodable bytes mid-session is a transport
    // failure; on the connect call it maps to 08001, as for any failed
    // connection attempt.
    config.set_mode("garbage-after-connect");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    let mut input = b"DSN=mock;\0".to_vec();
    let mut out = [0u8; 128];
    let (connected, _) = driver_connect(dbc, &mut input, &mut out);
    assert_eq!(
        connected, SQL_ERROR,
        "connect should fail on a malformed reply"
    );
    expect_sqlstate(
        SQL_HANDLE_DBC,
        dbc,
        "08001",
        "connect with a malformed reply",
    );
    expect_success(
        free_handle(SQL_HANDLE_DBC, dbc),
        "free dbc after malformed reply",
    );
    expect_success(
        free_handle(SQL_HANDLE_ENV, env),
        "free env after malformed reply",
    );
    config.clear_mode();

    config.set_mode("die-after-connect");
    let env = alloc_env();
    let pid = config.read_pid();
    let dbc = alloc_connect(env);
    let mut input = b"DSN=mock;\0".to_vec();
    let mut out = [0u8; 128];
    let (connected, _) = driver_connect(dbc, &mut input, &mut out);
    assert_eq!(connected, SQL_SUCCESS);
    assert_eq!(
        disconnect(dbc),
        SQL_ERROR,
        "disconnect should fail after the sidecar exits"
    );
    expect_sqlstate(
        SQL_HANDLE_DBC,
        dbc,
        "08001",
        "disconnect after sidecar exit",
    );
    expect_success(
        free_handle(SQL_HANDLE_DBC, dbc),
        "free dbc after transport failure",
    );
    expect_success(
        free_handle(SQL_HANDLE_ENV, env),
        "free env after transport failure",
    );
    assert!(
        process_exited(pid),
        "die-after-connect sidecar did not exit"
    );
    config.clear_mode();
}
