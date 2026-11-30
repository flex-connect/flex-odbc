//! SDK conformance tests against the mock sidecar.

use flex_odbc_test_harness::*;

#[test]
fn conformance_mock_sidecar() {
    let config = SidecarConfig::new(&mock_sidecar_path());

    // The full lifecycle, including the mock's report and pid files.
    run_ok_path(
        &LibraryDriver,
        &config,
        Expectations {
            report: true,
            pidfile: true,
        },
    );

    // --- Sidecar-reported connection failure --------------------------
    config.set_mode("fail");
    let env = alloc_env();
    let pid = config.read_pid();
    let dbc = alloc_dbc(env);

    let mut input = b"DSN=mock;\0".to_vec();
    let mut out = [0u8; 128];
    let (return_code, _) = driver_connect(dbc, &mut input, &mut out);
    assert_eq!(
        return_code, SQL_ERROR,
        "expected the mock failure to surface"
    );

    let text = diagnostics(SQL_HANDLE_DBC, dbc);
    assert!(text.starts_with("HY000:"), "unexpected diagnostics: {text}");
    assert!(text.contains("mock"), "unexpected message: {text}");
    assert_eq!(diag_record_return(SQL_HANDLE_DBC, dbc, 2), SQL_NO_DATA);
    assert_eq!(diag_record_return(SQL_HANDLE_DBC, dbc, 0), SQL_ERROR);

    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC after failure");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV after failure");
    assert!(process_exited(pid), "the failed sidecar did not exit");
    config.clear_mode();

    // --- Handshake failures: the environment cannot be allocated ------
    for mode in ["close", "garbage", "bad-version"] {
        config.set_mode(mode);
        let (return_code, env) = try_alloc_env();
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
    let (allocated, dbc) = try_alloc_dbc(env);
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

    config.set_mode("die-after-connect");
    let env = alloc_env();
    let pid = config.read_pid();
    let dbc = alloc_dbc(env);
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

    // --- ODBC 2.x compatibility wrappers ------------------------------
    let env = alloc_env_legacy();
    let dbc = alloc_connect_legacy(env);
    expect_success(free_connect_legacy(dbc), "SQLFreeConnect");
    expect_success(free_env_legacy(env), "SQLFreeEnv");
}
