//! SDK conformance tests for attribute-derived per-request deadlines (ADR 0002
//! decisions 2 and 3, ADR 0007 decisions 6-7).
//!
//! A SQL Server capture cannot express a hung sidecar, so these scenarios live
//! here with the mock's `hang`, `hang-<operation>`, and `slow` fault modes.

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

/// A pipe expiry under `SQL_ATTR_LOGIN_TIMEOUT` returns `HYT00`, kills the
/// sidecar, and leaves the transport dead so later calls fail fast.
#[test]
fn hung_sidecar_times_out_and_later_calls_fail_fast() {
    let config = SidecarConfig::new(mock());
    if !config.uses_pipe() {
        // Pipe expiry kills and reaps the session and later calls fail fast;
        // gRPC expiry cancels the RPC and keeps the session.
        return;
    }
    config.set_mode("hang");

    let env = alloc_env();
    let pid = config.read_pid();
    let dbc = alloc_connect(env);
    assert_eq!(
        set_connect_attribute(dbc, SQL_ATTR_LOGIN_TIMEOUT, 1),
        SQL_SUCCESS
    );

    // The mock served the handshake, `alloc_env`, and `alloc_connect`, then
    // read the `connect` request and never answered it.
    let mut input = b"DSN=mock;\0".to_vec();
    let mut out = [0u8; 128];
    let started = Instant::now();
    let (connected, _) = driver_connect(dbc, &mut input, &mut out);
    let elapsed = started.elapsed();
    assert_eq!(connected, SQL_ERROR, "a hung request must fail");
    assert!(
        elapsed < Duration::from_secs(10),
        "the deadline took {elapsed:?}, which is not bounded"
    );
    expect_sqlstate(
        SQL_HANDLE_DBC,
        dbc,
        "HYT00",
        "connect after the login deadline",
    );
    let text = diagnostics(SQL_HANDLE_DBC, dbc);
    assert!(
        text.contains("did not respond within 1000 ms"),
        "the diagnostic must name the deadline: {text}"
    );
    assert!(
        process_exited(pid),
        "the timed-out sidecar was not killed and reaped"
    );

    // The environment transport stays dead: a later connect returns 08001
    // without blocking for another deadline.
    let started = Instant::now();
    let mut second_input = b"DSN=mock;\0".to_vec();
    let (second, _) = driver_connect(dbc, &mut second_input, &mut out);
    assert_eq!(second, SQL_ERROR, "a dead transport must fail at once");
    assert!(
        started.elapsed() < Duration::from_secs(2),
        "a call after the timeout blocked for {:?}",
        started.elapsed()
    );
    expect_sqlstate(SQL_HANDLE_DBC, dbc, "08001", "connect after the timeout");

    // Freeing the connection and then the environment must not wait on the
    // dead child.
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free dbc after timeout");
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

#[test]
fn blocked_frame_write_is_bounded_by_the_deadline() {
    // The mock serves through `alloc_connect`, then stops reading. A
    // connection string larger than any pipe buffer makes the frame write
    // itself block; the login deadline must still end the call (F1).
    let config = SidecarConfig::new(mock());
    if !config.uses_pipe() {
        // `stall-after-alloc-connect` is a pipe framing behavior, and gRPC
        // has no process to kill and reap.
        return;
    }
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
    assert_eq!(
        set_connect_attribute(dbc, SQL_ATTR_LOGIN_TIMEOUT, 1),
        SQL_SUCCESS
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
        .recv_timeout(Duration::from_secs(3))
        .expect("the blocked frame write must return within the deadline");
    helper.join().expect("the connect helper finishes");

    assert_eq!(connected, SQL_ERROR, "a blocked frame write must time out");
    assert!(
        elapsed < Duration::from_secs(3),
        "the blocked write took {elapsed:?}, past the deadline"
    );
    expect_sqlstate(
        SQL_HANDLE_DBC,
        dbc,
        "HYT00",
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

/// A statement operation expires under `SQL_ATTR_QUERY_TIMEOUT` with `HYT00`
/// on the statement; the pipe kills and reaps the mock.
#[test]
fn query_timeout_expiry_reports_hyt00_on_the_statement() {
    let config = SidecarConfig::new(mock());
    config.set_mode("hang-exec-direct");

    let env = alloc_env();
    let pid = config.read_pid();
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
    if config.uses_pipe() {
        assert!(process_exited(pid), "the timed-out sidecar was not reaped");
    }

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
    let pid = config.read_pid();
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
    if config.uses_pipe() {
        assert!(process_exited(pid), "the timed-out sidecar was not reaped");
    }

    config.clear_mode();
}

/// A catalog call expires under `SQL_ATTR_CONNECTION_TIMEOUT` with `HYT01` on
/// the statement. A query timeout does not become its source.
#[test]
fn connection_timeout_catalog_reports_hyt01_on_the_statement() {
    let config = SidecarConfig::new(mock());
    config.set_mode("hang-get-tables");

    let env = alloc_env();
    let pid = config.read_pid();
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
    if config.uses_pipe() {
        assert!(process_exited(pid), "the timed-out sidecar was not reaped");
    }

    config.clear_mode();
}

/// `SQLGetInfo` expires under `SQL_ATTR_CONNECTION_TIMEOUT` with `HYT01` on the
/// DBC.
#[test]
fn connection_timeout_info_reports_hyt01_on_the_connection() {
    let config = SidecarConfig::new(mock());
    config.set_mode("hang-get-info");

    let env = alloc_env();
    let pid = config.read_pid();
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
    if config.uses_pipe() {
        assert!(process_exited(pid), "the timed-out sidecar was not reaped");
    }

    config.clear_mode();
}

#[test]
fn freeing_the_environment_reaps_a_wrapper_tree() {
    // `cmd /c` spawns the mock as a grandchild that inherits stdout. Killing
    // only the wrapper leaves it holding the pipe and hangs the reader join;
    // the per-environment Job Object must reap the whole tree (F2).
    let command = format!("cmd /c \"{}\"", mock().display());
    let config = SidecarConfig::from_command(&command);
    if !config.uses_pipe() {
        // The per-environment Job Object and wrapper tree are pipe supervisor
        // behavior; gRPC has no local process supervisor.
        return;
    }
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
