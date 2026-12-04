//! SDK conformance tests for the per-request IPC deadline (ADR 0002
//! decisions 2 and 3).
//!
//! A SQL Server capture cannot express a hung sidecar, so these scenarios live
//! here with the mock's `hang` and `slow` fault modes.

use std::path::Path;
use std::time::{Duration, Instant};

use flex_odbc_test_harness::*;

fn mock() -> &'static Path {
    Path::new(env!("CARGO_BIN_EXE_flex-odbc-mock-sidecar"))
}

#[test]
fn hung_sidecar_times_out_and_later_calls_fail_fast() {
    // Two sidecar round trips happen during allocation (hello and alloc_env),
    // so the deadline covers only the post-allocation request that hangs.
    let config = SidecarConfig::new_with_timeout(mock(), 400);
    config.set_mode("hang");

    let env = alloc_env();
    let pid = config.read_pid();

    // The mock served the handshake and alloc_env, then read this request and
    // never answered.
    let started = Instant::now();
    let (allocated, dbc) = alloc_handle(SQL_HANDLE_DBC, env);
    let elapsed = started.elapsed();
    assert_eq!(allocated, SQL_ERROR, "a hung request must fail");
    assert!(dbc.is_null(), "no handle can be returned after a timeout");
    assert!(
        elapsed < Duration::from_secs(10),
        "the deadline took {elapsed:?}, which is not bounded"
    );
    expect_sqlstate(
        SQL_HANDLE_ENV,
        env,
        "08001",
        "alloc_connect after the deadline",
    );
    let text = diagnostics(SQL_HANDLE_ENV, env);
    assert!(
        text.contains("did not respond within 400 ms"),
        "the diagnostic must name the deadline: {text}"
    );
    assert!(
        process_exited(pid),
        "the timed-out sidecar was not killed and reaped"
    );

    // The environment transport stays dead: a later call returns 08001 without
    // blocking for another deadline.
    let started = Instant::now();
    let (second, second_dbc) = alloc_handle(SQL_HANDLE_DBC, env);
    assert_eq!(second, SQL_ERROR, "a dead transport must fail at once");
    assert!(second_dbc.is_null());
    assert!(
        started.elapsed() < Duration::from_secs(2),
        "a call after the timeout blocked for {:?}",
        started.elapsed()
    );
    expect_sqlstate(
        SQL_HANDLE_ENV,
        env,
        "08001",
        "alloc_connect after the timeout",
    );

    // Freeing the environment must not wait on the dead child.
    let started = Instant::now();
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free env after timeout");
    assert!(
        started.elapsed() < Duration::from_secs(2),
        "freeing the environment blocked for {:?}",
        started.elapsed()
    );

    config.clear_mode();
}

#[test]
fn slow_reply_within_the_deadline_succeeds() {
    // The mock delays every reply by 100 ms; 2 s leaves ample headroom.
    let config = SidecarConfig::new_with_timeout(mock(), 2000);
    config.set_mode("slow");

    let env = alloc_env();
    let dbc = alloc_connect(env);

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
