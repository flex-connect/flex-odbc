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

#[test]
fn blocked_frame_write_is_bounded_by_the_deadline() {
    // The mock serves through `alloc_connect`, then stops reading. A
    // connection string larger than any pipe buffer makes the frame write
    // itself block; the deadline must still end the call (F1).
    let config = SidecarConfig::new_with_timeout(mock(), 400);
    config.set_mode("stall-after-alloc-connect");

    let env = alloc_env();
    let pid = config.read_pid();
    let (allocated, dbc) = alloc_handle(SQL_HANDLE_DBC, env);
    assert_eq!(
        allocated, SQL_SUCCESS,
        "alloc_connect is served before the stall"
    );
    assert!(
        !dbc.is_null(),
        "a successful alloc_connect returns a handle"
    );

    // Just under the host's 1 MiB string cap, still far above any pipe buffer.
    let mut input = vec![b'A'; (1 << 20) - 1];
    input.push(0);
    // Run the blocked call on a helper thread so a writer-thread regression
    // fails a bounded assertion instead of hanging the test binary.
    let (done, result) = std::sync::mpsc::channel();
    let dbc_token = dbc as usize;
    let started = Instant::now();
    let helper = std::thread::spawn(move || {
        let mut out = [0u8; 128];
        let (connected, _) = driver_connect(dbc_token as SQLHANDLE, &mut input, &mut out);
        let _ = done.send((connected, started.elapsed()));
    });
    let (connected, elapsed) = result
        .recv_timeout(Duration::from_secs(2))
        .expect("the blocked frame write must return within the deadline");
    helper.join().expect("the connect helper finishes");

    assert_eq!(connected, SQL_ERROR, "a blocked frame write must time out");
    assert!(
        elapsed < Duration::from_secs(2),
        "the blocked write took {elapsed:?}, past the deadline"
    );
    expect_sqlstate(
        SQL_HANDLE_DBC,
        dbc,
        "08001",
        "driver_connect after the deadline",
    );
    assert!(
        process_exited(pid),
        "the timed-out sidecar was not killed and reaped"
    );

    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free dbc after timeout");

    // A following call fails fast instead of blocking on another deadline.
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
fn freeing_the_environment_reaps_a_wrapper_tree() {
    // `cmd /c` spawns the mock as a grandchild that inherits stdout. Killing
    // only the wrapper leaves it holding the pipe and hangs the reader join;
    // the per-environment Job Object must reap the whole tree (F2).
    let command = format!("cmd /c \"{}\"", mock().display());
    let config = SidecarConfig::from_command_with_timeout(&command, Some(500));
    config.set_mode("hang");

    let env = alloc_env();
    let pid = config.read_pid();

    // Free on a helper thread so a regression fails the assertion instead of
    // hanging the test binary. A handle is an opaque token; send it as a usize.
    let (done, result) = std::sync::mpsc::channel();
    let env_token = env as usize;
    let helper = std::thread::spawn(move || {
        let started = Instant::now();
        let return_code = free_handle(SQL_HANDLE_ENV, env_token as SQLHANDLE);
        let _ = done.send((return_code, started.elapsed()));
    });
    let (return_code, elapsed) = result
        .recv_timeout(Duration::from_secs(10))
        .expect("freeing the environment hung on the wrapper's grandchild");
    helper.join().expect("the free helper finishes");

    assert_eq!(return_code, SQL_SUCCESS, "freeing the environment succeeds");
    assert!(
        elapsed < Duration::from_secs(5),
        "freeing the environment took {elapsed:?}"
    );
    assert!(process_exited(pid), "the sidecar tree was not reaped");

    config.clear_mode();
}
