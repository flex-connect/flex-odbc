// Integration-test helpers run only under `cargo test`; clippy's test
// allowances do not cover helper functions outside `#[test]`.
#![allow(clippy::expect_used, clippy::panic)]
#![allow(clippy::too_many_lines)]

//! SDK conformance tests for attribute-derived per-request deadlines (ADR 0002
//! decisions 2 and 3, ADR 0007 decisions 6-7, ADR 0044 decision 1).
//!
//! A SQL Server capture cannot express a hung sidecar, so these scenarios live
//! here with the mock's `hang`, `hang-<operation>`, and `slow` fault modes. A
//! deadline cancels the in-flight RPC and leaves the session usable.

use std::path::{Path, PathBuf};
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

fn connect(dbc: SQLHDBC) {
    let mut input = b"DSN=mock;\0".to_vec();
    let mut out = [0u8; 128];
    let (connected, _) = driver_connect(dbc, &mut input, &mut out);
    assert_eq!(
        connected,
        SQL_SUCCESS,
        "connect: {}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
}

/// Poll the mock's report until `count` lines contain `needle`.
fn wait_for_report(config: &SidecarConfig, needle: &str, count: usize) {
    let deadline = Instant::now() + Duration::from_secs(60);
    while Instant::now() < deadline {
        let seen = config
            .reported()
            .lines()
            .filter(|line| line.contains(needle))
            .count();
        if seen >= count {
            return;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!("timed out waiting for {count} report lines containing {needle:?}");
}

/// The release file for the mock's `async-hold` modes, under the fixture's
/// temporary directory.
fn release_path(config: &SidecarConfig) -> PathBuf {
    let path = config.dir().join("async-release");
    config.set_env(
        "MOCK_SIDECAR_ASYNC_RELEASE",
        path.to_str().expect("UTF-8 temp release path"),
    );
    path
}

fn release(path: &Path) {
    std::fs::write(path, b"release").expect("write release marker");
}

fn report_count(config: &SidecarConfig, needle: &str) -> usize {
    config
        .reported()
        .lines()
        .filter(|line| line.contains(needle))
        .count()
}

/// Poll the statement's executing gate until the queued execute has entered
/// its call. `SQLGetStmtAttr` is `SQL_ERROR`/`HY010` while an execute is in
/// progress, including while it waits for the environment's data slot. The
/// executing state is set after the queued marker is registered, so observing
/// `HY010` means a cancel will trip the marker.
fn wait_for_executing(stmt: SQLHSTMT) {
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        let mut value: SQLULEN = 0;
        let mut length: SQLINTEGER = 0;
        // SAFETY: the statement handle is live and the output buffer is a
        // SQLULEN.
        let return_code = unsafe {
            SQLGetStmtAttr(
                stmt,
                SQL_ATTR_ROW_ARRAY_SIZE,
                std::ptr::addr_of_mut!(value).cast(),
                std::mem::size_of::<SQLULEN>() as SQLINTEGER,
                &mut length,
            )
        };
        if return_code == SQL_ERROR {
            let (_, state) = get_diag_rec(SQL_HANDLE_STMT, stmt, 1);
            if state.as_deref() == Some("HY010") {
                return;
            }
        }
        assert!(
            Instant::now() < deadline,
            "the queued exec_direct never started executing"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// Join a worker under a deadline, so a regression reports a failure instead
/// of wedging the test binary.
fn join_bounded<T>(handle: std::thread::JoinHandle<T>, what: &str) -> T {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !handle.is_finished() {
        assert!(
            Instant::now() < deadline,
            "{what} did not finish within 10 s"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
    handle.join().expect(what)
}

#[test]
fn slow_reply_within_the_deadline_succeeds() {
    // The mock delays every reply by 100 ms; a ten-second login deadline leaves
    // ample headroom.
    let config = SidecarConfig::new(mock());
    config.set_mode("slow");

    let env = alloc_env();
    let dbc = alloc_connect(env);
    assert_eq!(
        set_connect_attribute(dbc, SQL_ATTR_LOGIN_TIMEOUT, 10),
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

/// A catalog call expires under `SQL_ATTR_QUERY_TIMEOUT` with `HYT00` on the
/// statement. A connection timeout does not become its source.
#[test]
fn query_timeout_catalog_reports_hyt00_on_the_statement() {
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
        set_connect_attribute(dbc, SQL_ATTR_CONNECTION_TIMEOUT, 30),
        SQL_SUCCESS
    );
    let stmt = allocate_stmt(dbc);
    assert_eq!(
        set_stmt_attribute(stmt, SQL_ATTR_QUERY_TIMEOUT, 1),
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
        "the query deadline took {:?}",
        started.elapsed()
    );
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HYT00", "SQLTables query deadline");

    config.clear_mode();
}

/// `SQLDescribeParam` expires under the DBC `SQL_ATTR_CONNECTION_TIMEOUT` with
/// `HYT01` on the statement. The statement's query timeout does not become its
/// source.
#[test]
fn connection_timeout_describe_param_reports_hyt01_on_the_statement() {
    let config = SidecarConfig::new(mock());
    config.set_mode("hang-describe-param");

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
    let mut query = b"select cast(null as int) as nullable_value where 1 = ?\0".to_vec();
    assert_eq!(
        prepare(stmt, Some(query.as_mut_slice()), SQL_NTS.into()),
        SQL_SUCCESS,
        "prepare: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(
        set_stmt_attribute(stmt, SQL_ATTR_QUERY_TIMEOUT, 30),
        SQL_SUCCESS
    );

    let started = Instant::now();
    let (return_code, _, _, _, _) = describe_param(stmt, 1);
    assert_eq!(
        return_code, SQL_ERROR,
        "a hung SQLDescribeParam must time out"
    );
    assert!(
        started.elapsed() < Duration::from_secs(10),
        "the connection deadline took {:?}",
        started.elapsed()
    );
    expect_sqlstate(
        SQL_HANDLE_STMT,
        stmt,
        "HYT01",
        "SQLDescribeParam connection deadline",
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

/// A query queued behind another connection's long query consumes the
/// attribute from its own entry: it times out with `HYT00` and is never sent.
#[test]
fn a_query_queued_behind_a_long_query_times_out_with_hyt00() {
    let config = SidecarConfig::new(mock());
    config.set_mode("hang-exec-direct");

    let env = alloc_env();
    let first_dbc = alloc_connect(env);
    connect(first_dbc);
    let second_dbc = alloc_connect(env);
    connect(second_dbc);

    let first_stmt = allocate_stmt(first_dbc);
    assert_eq!(
        set_stmt_attribute(first_stmt, SQL_ATTR_QUERY_TIMEOUT, 0),
        SQL_SUCCESS
    );
    let second_stmt = allocate_stmt(second_dbc);
    assert_eq!(
        set_stmt_attribute(second_stmt, SQL_ATTR_QUERY_TIMEOUT, 1),
        SQL_SUCCESS
    );

    // The mock holds every exec_direct for two seconds, so the first request
    // keeps the environment's round-trip slot busy.
    let first_handle = first_stmt as usize;
    let first = std::thread::spawn(move || {
        let mut sql = b"select 1\0".to_vec();
        exec_direct(
            first_handle as SQLHSTMT,
            Some(sql.as_mut_slice()),
            SQL_NTS.into(),
        )
    });
    wait_for_report(&config, "request exec_direct", 1);

    let started = Instant::now();
    let mut sql = b"select 2\0".to_vec();
    let return_code = exec_direct(second_stmt, Some(sql.as_mut_slice()), SQL_NTS.into());
    let elapsed = started.elapsed();
    // Join before asserting so a red run leaves no FFI call in flight.
    let first_return = join_bounded(first, "the first exec_direct");

    assert_eq!(
        return_code, SQL_ERROR,
        "a queued query must expire the caller's deadline"
    );
    assert!(
        elapsed < Duration::from_secs(10),
        "the queued query waited {:?}; the deadline must cover the slot wait",
        elapsed
    );
    expect_sqlstate(
        SQL_HANDLE_STMT,
        second_stmt,
        "HYT00",
        "queued query deadline",
    );
    assert_eq!(
        first_return, SQL_SUCCESS,
        "the first query completes after the mock's hold"
    );
    assert_eq!(
        report_count(&config, "request exec_direct"),
        1,
        "the expired queued query must not be sent"
    );

    expect_success(
        free_handle(SQL_HANDLE_STMT, second_stmt),
        "free second stmt",
    );
    expect_success(free_handle(SQL_HANDLE_STMT, first_stmt), "free first stmt");
    expect_success(free_handle(SQL_HANDLE_DBC, second_dbc), "free second dbc");
    expect_success(free_handle(SQL_HANDLE_DBC, first_dbc), "free first dbc");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free env");
    config.clear_mode();
}

/// Freeing a statement is notification-only teardown: it must return promptly
/// while another connection's long query holds the round-trip slot.
#[test]
fn free_handle_stmt_returns_promptly_during_a_long_query() {
    // The release file keeps the long query in flight until the test releases
    // it, and it is written only after the free returns: a free that blocked
    // on the slot would wait for the mock's 10 s async-hold cap and fail the
    // 5 s bound below.
    let config = SidecarConfig::new(mock());
    config.set_mode("async-hold-exec-direct");
    let release_file = release_path(&config);

    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let stmt = allocate_stmt(dbc);
    let spare = allocate_stmt(dbc);

    let stmt_handle = stmt as usize;
    let worker = std::thread::spawn(move || {
        let mut sql = b"select 1\0".to_vec();
        exec_direct(
            stmt_handle as SQLHSTMT,
            Some(sql.as_mut_slice()),
            SQL_NTS.into(),
        )
    });
    wait_for_report(&config, "async-hold entered exec_direct", 1);

    let started = Instant::now();
    let return_code = free_handle(SQL_HANDLE_STMT, spare);
    let elapsed = started.elapsed();
    // Release and join before asserting so a red run leaves no FFI call in
    // flight.
    release(&release_file);
    let stmt_return = join_bounded(worker, "the long exec_direct");

    assert_eq!(return_code, SQL_SUCCESS, "freeing a statement succeeds");
    assert!(
        elapsed < Duration::from_secs(5),
        "SQLFreeHandle(STMT) waited {:?} behind the query",
        elapsed
    );
    assert_eq!(stmt_return, SQL_SUCCESS, "the long query completes");

    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free stmt");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free dbc");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free env");
    config.clear_mode();
}

/// The server keeps the data slot until the timed-out handler returns, so the
/// next request is rejected with `HY010` instead of queueing on the handler.
#[test]
fn a_second_request_gets_hy010_until_the_timed_out_handler_returns() {
    let config = SidecarConfig::new(mock());
    config.set_mode("hang-exec-direct");

    let env = alloc_env();
    let first_dbc = alloc_connect(env);
    connect(first_dbc);
    let second_dbc = alloc_connect(env);
    connect(second_dbc);

    let first_stmt = allocate_stmt(first_dbc);
    assert_eq!(
        set_stmt_attribute(first_stmt, SQL_ATTR_QUERY_TIMEOUT, 1),
        SQL_SUCCESS
    );
    let second_stmt = allocate_stmt(second_dbc);
    assert_eq!(
        set_stmt_attribute(second_stmt, SQL_ATTR_QUERY_TIMEOUT, 0),
        SQL_SUCCESS
    );

    let mut sql = b"select 1\0".to_vec();
    let started = Instant::now();
    let first_return = exec_direct(first_stmt, Some(sql.as_mut_slice()), SQL_NTS.into());
    assert_eq!(first_return, SQL_ERROR, "the first query times out");
    assert!(
        started.elapsed() < Duration::from_secs(10),
        "the first query took {:?}",
        started.elapsed()
    );
    expect_sqlstate(SQL_HANDLE_STMT, first_stmt, "HYT00", "first query deadline");

    // The mock's handler keeps running for two seconds after the host's one
    // second deadline. A second request must be rejected while it does.
    let second_handle = second_stmt as usize;
    let second = std::thread::spawn(move || {
        let started = Instant::now();
        let mut sql = b"select 2\0".to_vec();
        let return_code = exec_direct(
            second_handle as SQLHSTMT,
            Some(sql.as_mut_slice()),
            SQL_NTS.into(),
        );
        (return_code, started.elapsed())
    });
    let (second_return, second_elapsed) = join_bounded(second, "the second exec_direct");

    assert_eq!(
        second_return, SQL_ERROR,
        "a request sent while the abandoned handler still runs is rejected"
    );
    assert!(
        second_elapsed < Duration::from_secs(5),
        "the second request waited {:?}; the server must answer HY010 promptly",
        second_elapsed
    );
    expect_sqlstate(
        SQL_HANDLE_STMT,
        second_stmt,
        "HY010",
        "second request while busy",
    );

    expect_success(
        free_handle(SQL_HANDLE_STMT, second_stmt),
        "free second stmt",
    );
    expect_success(free_handle(SQL_HANDLE_STMT, first_stmt), "free first stmt");
    expect_success(free_handle(SQL_HANDLE_DBC, second_dbc), "free second dbc");
    expect_success(free_handle(SQL_HANDLE_DBC, first_dbc), "free first dbc");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free env");
    config.clear_mode();
}

/// A cancel reaches a statement queued for the round-trip slot: the queued
/// call returns `HY008` without ever writing its frame.
#[test]
fn cancel_reaches_a_queued_statement_without_sending_it() {
    let config = SidecarConfig::new(mock());
    // The release file keeps the first query in flight until the test cancels
    // the queued one, so the slot cannot free before the cancel arrives.
    config.set_mode("async-hold-exec-direct");
    let release_file = release_path(&config);

    let env = alloc_env();
    let first_dbc = alloc_connect(env);
    connect(first_dbc);
    let second_dbc = alloc_connect(env);
    connect(second_dbc);

    let first_stmt = allocate_stmt(first_dbc);
    let second_stmt = allocate_stmt(second_dbc);

    let first_handle = first_stmt as usize;
    let first = std::thread::spawn(move || {
        let mut sql = b"select 1\0".to_vec();
        exec_direct(
            first_handle as SQLHSTMT,
            Some(sql.as_mut_slice()),
            SQL_NTS.into(),
        )
    });
    wait_for_report(&config, "async-hold entered exec_direct", 1);

    // The second query has no deadline, so without the cancel it would run
    // after the first and succeed.
    let second_handle = second_stmt as usize;
    let second = std::thread::spawn(move || {
        let mut sql = b"select 2\0".to_vec();
        exec_direct(
            second_handle as SQLHSTMT,
            Some(sql.as_mut_slice()),
            SQL_NTS.into(),
        )
    });
    // Wait until the second call is executing; the executing state is set
    // after its queued marker is registered behind the first, so a cancel
    // will trip the marker. Then cancel it before releasing the slot.
    wait_for_executing(second_stmt);

    assert_eq!(
        cancel(second_stmt),
        SQL_SUCCESS,
        "cancelling a queued statement reports success"
    );
    release(&release_file);
    let second_return = join_bounded(second, "the queued exec_direct");
    assert_eq!(
        second_return, SQL_ERROR,
        "a cancelled queued call reports the cancel"
    );
    expect_sqlstate(SQL_HANDLE_STMT, second_stmt, "HY008", "queued cancel");

    let first_return = join_bounded(first, "the first exec_direct");
    assert_eq!(first_return, SQL_SUCCESS, "the first query completes");
    assert_eq!(
        report_count(&config, "request exec_direct"),
        1,
        "the cancelled queued call must not be sent"
    );

    expect_success(
        free_handle(SQL_HANDLE_STMT, second_stmt),
        "free second stmt",
    );
    expect_success(free_handle(SQL_HANDLE_STMT, first_stmt), "free first stmt");
    expect_success(free_handle(SQL_HANDLE_DBC, second_dbc), "free second dbc");
    expect_success(free_handle(SQL_HANDLE_DBC, first_dbc), "free first dbc");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free env");
    config.clear_mode();
}
