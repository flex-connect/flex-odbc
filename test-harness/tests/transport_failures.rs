//! SDK conformance tests for handshake and mid-session transport failures.

use flex_odbc_test_harness::*;

const NTS: SQLINTEGER = SQL_NTS as SQLINTEGER;

#[test]
fn transport_failures() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));

    // --- Handshake failures: the environment cannot be allocated ------
    for mode in [
        "close",
        "bad-version",
        "wrong-request-id",
        "no-response-body",
        "alloc-env-fail",
    ] {
        config.set_mode(mode);
        let (return_code, env) = alloc_handle(SQL_HANDLE_ENV, std::ptr::null_mut());
        // ADR 0008 section 5: a gRPC establish failure after the channel
        // connects leaves a host-only environment with `08001` stored. Only a
        // rejected `alloc_env` fails the allocation, as the pipe does.
        let host_only = !config.uses_pipe() && mode != "alloc-env-fail";
        if host_only {
            assert_eq!(
                return_code, SQL_SUCCESS,
                "mode {mode}: a gRPC establish failure keeps a host-only environment"
            );
            assert!(!env.is_null());
            let (connected, dbc) = alloc_handle(SQL_HANDLE_DBC, env);
            assert_eq!(connected, SQL_SUCCESS, "mode {mode}: host-only DBC");
            let mut input = b"DSN=mock;\0".to_vec();
            let mut out = [0u8; 128];
            let (connect_return, _) = driver_connect(dbc, &mut input, &mut out);
            assert_eq!(
                connect_return, SQL_ERROR,
                "mode {mode}: connect should fail on the host-only environment"
            );
            expect_sqlstate(SQL_HANDLE_DBC, dbc, "08001", "host-only connect");
            expect_success(free_handle(SQL_HANDLE_DBC, dbc), "host-only dbc");
            expect_success(free_handle(SQL_HANDLE_ENV, env), "host-only env");
            config.clear_mode();
            continue;
        }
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

    // A well-formed envelope carrying a body the request cannot expect is a
    // protocol error, `HY000`, on the data path. It must not be mistaken for a
    // transport failure (`08S01`) or for an establishing error (`08001`).
    config.set_mode("exec-direct-wrong-body");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    let mut input = b"DSN=mock;\0".to_vec();
    let mut out = [0u8; 128];
    let (connected, _) = driver_connect(dbc, &mut input, &mut out);
    assert_eq!(connected, SQL_SUCCESS);
    let (stmt_return, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(stmt_return, SQL_SUCCESS);
    let mut query = b"select customer_id from customers order by customer_id\0".to_vec();
    assert_eq!(
        exec_direct(stmt, Some(query.as_mut_slice()), NTS),
        SQL_ERROR,
        "exec_direct should fail on a wrong-body reply"
    );
    expect_sqlstate(
        SQL_HANDLE_STMT,
        stmt,
        "HY000",
        "exec_direct with a wrong-body reply",
    );
    config.clear_mode();
    expect_success(
        free_handle(SQL_HANDLE_STMT, stmt),
        "free stmt after wrong-body exec_direct",
    );
    expect_success(
        free_handle(SQL_HANDLE_DBC, dbc),
        "free dbc after wrong-body exec_direct",
    );
    expect_success(
        free_handle(SQL_HANDLE_ENV, env),
        "free env after wrong-body exec_direct",
    );

    // The first fetch positions on the buffered row; the second asks the
    // sidecar for another page and receives a wrong-body reply, `HY000`.
    config.set_mode("fetch-wrong-body");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    let mut input = b"DSN=mock;\0".to_vec();
    let mut out = [0u8; 128];
    let (connected, _) = driver_connect(dbc, &mut input, &mut out);
    assert_eq!(connected, SQL_SUCCESS);
    let (stmt_return, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(stmt_return, SQL_SUCCESS);
    let mut query = b"select customer_id from customers order by customer_id\0".to_vec();
    assert_eq!(
        exec_direct(stmt, Some(query.as_mut_slice()), NTS),
        SQL_SUCCESS
    );
    assert_eq!(fetch(stmt), SQL_SUCCESS);
    assert_eq!(
        fetch(stmt),
        SQL_ERROR,
        "fetch should fail on a wrong-body reply"
    );
    expect_sqlstate(
        SQL_HANDLE_STMT,
        stmt,
        "HY000",
        "fetch with a wrong-body reply",
    );
    config.clear_mode();
    expect_success(
        free_handle(SQL_HANDLE_STMT, stmt),
        "free stmt after wrong-body fetch",
    );
    expect_success(
        free_handle(SQL_HANDLE_DBC, dbc),
        "free dbc after wrong-body fetch",
    );
    expect_success(
        free_handle(SQL_HANDLE_ENV, env),
        "free env after wrong-body fetch",
    );

    // A successful fetch reply that carries no page is a malformed success,
    // also `HY000` (not a transport failure).
    config.set_mode("fetch-success-no-page");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    let mut input = b"DSN=mock;\0".to_vec();
    let mut out = [0u8; 128];
    let (connected, _) = driver_connect(dbc, &mut input, &mut out);
    assert_eq!(connected, SQL_SUCCESS);
    let (stmt_return, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(stmt_return, SQL_SUCCESS);
    let mut query = b"select customer_id from customers order by customer_id\0".to_vec();
    assert_eq!(
        exec_direct(stmt, Some(query.as_mut_slice()), NTS),
        SQL_SUCCESS
    );
    assert_eq!(fetch(stmt), SQL_SUCCESS);
    assert_eq!(
        fetch(stmt),
        SQL_ERROR,
        "fetch should fail on a success reply with no page"
    );
    expect_sqlstate(
        SQL_HANDLE_STMT,
        stmt,
        "HY000",
        "fetch with a success reply and no page",
    );
    config.clear_mode();
    expect_success(
        free_handle(SQL_HANDLE_STMT, stmt),
        "free stmt after success-with-no-page fetch",
    );
    expect_success(
        free_handle(SQL_HANDLE_DBC, dbc),
        "free dbc after success-with-no-page fetch",
    );
    expect_success(
        free_handle(SQL_HANDLE_ENV, env),
        "free env after success-with-no-page fetch",
    );

    // A transport failure on a data call stays mid-operation `08S01`.
    config.set_mode("die-after-connect");
    let env = alloc_env();
    let pid = config.read_pid();
    let dbc = alloc_connect(env);
    let mut input = b"DSN=mock;\0".to_vec();
    let mut out = [0u8; 128];
    let (connected, _) = driver_connect(dbc, &mut input, &mut out);
    assert_eq!(connected, SQL_SUCCESS);
    let (stmt_return, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(stmt_return, SQL_SUCCESS);
    let mut query = b"select 1\0".to_vec();
    assert_eq!(
        exec_direct(stmt, Some(query.as_mut_slice()), NTS),
        SQL_ERROR,
        "exec_direct should fail after the sidecar exits"
    );
    expect_sqlstate(
        SQL_HANDLE_STMT,
        stmt,
        "08S01",
        "exec_direct after sidecar exit",
    );
    expect_success(
        free_handle(SQL_HANDLE_STMT, stmt),
        "free stmt after transport failure",
    );
    assert_eq!(
        disconnect(dbc),
        SQL_ERROR,
        "disconnect should fail after the sidecar exits"
    );
    expect_sqlstate(
        SQL_HANDLE_DBC,
        dbc,
        "08S01",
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

    // An unexpected well-formed reply to disconnect is a protocol error,
    // `HY000`, not an establishing failure.
    config.set_mode("disconnect-wrong-body");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    let mut input = b"DSN=mock;\0".to_vec();
    let mut out = [0u8; 128];
    let (connected, _) = driver_connect(dbc, &mut input, &mut out);
    assert_eq!(connected, SQL_SUCCESS);
    assert_eq!(
        disconnect(dbc),
        SQL_ERROR,
        "disconnect should fail on a wrong-body reply"
    );
    expect_sqlstate(
        SQL_HANDLE_DBC,
        dbc,
        "HY000",
        "disconnect with a wrong-body reply",
    );
    config.clear_mode();
    expect_success(
        free_handle(SQL_HANDLE_DBC, dbc),
        "free dbc after wrong-body disconnect",
    );
    expect_success(
        free_handle(SQL_HANDLE_ENV, env),
        "free env after wrong-body disconnect",
    );
}

/// Pipe framing modes. The gRPC server SDK serializes a `Response` and gRPC
/// has its own framing, so the mock cannot emit invalid protobuf over gRPC.
#[test]
fn pipe_framing_failures() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    if !config.uses_pipe() {
        return;
    }

    // --- Handshake failures: the environment cannot be allocated ------
    for mode in [
        "garbage",
        "truncated-frame",
        "zero-length-frame",
        "oversized-frame",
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
}
