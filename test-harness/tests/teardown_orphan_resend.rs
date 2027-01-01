//! Red behavioral fixture for the MEM016-stmt-free-teardown-cursor-leak / MEM018-connection-release-leak teardown orphan-resend spec
//! (`docs/test-specs/phase-0/refactor-g3-3-teardown-orphan-resend.md`).
//!
//! MEM016-stmt-free-teardown-cursor-leak: a failed `free_stmt` notification from `SQLFreeHandle(STMT)` or
//! `SQLFreeStmt(SQL_DROP)` must be recorded on the connection and resent before
//! the connection's next request. MEM018-connection-release-leak: a failed `disconnect`/`free_connect`
//! notification from `Connection::release` must be recorded on the session and
//! resent before the next request on that session, in `disconnect` then
//! `free_connect` order for the same connection.
//!
//! The mock sidecar's report records one `request <name>` line per frame and a
//! `free_stmt <connection_id> <statement_id>` line per `free_stmt`, so the
//! fixture asserts the resend frame precedes the next request frame. The
//! fault modes are fixed for the sidecar process, so a resend in these tests
//! fails again; "a successful resend clears the orphan" is covered by the
//! coder's in-crate unit tests with the fake sidecar client.

#![allow(clippy::expect_used)]
#![allow(clippy::panic)]
#![allow(clippy::too_many_lines)]

use std::path::Path;

use flex_odbc_test_harness::*;

fn mock() -> &'static Path {
    Path::new(env!("CARGO_BIN_EXE_flex-odbc-mock-sidecar"))
}

fn connect_open(dbc: SQLHDBC) {
    let mut input = b"DSN=mock;\0".to_vec();
    let mut out = [0u8; 128];
    let (connected, _) = driver_connect(dbc, &mut input, &mut out);
    expect_success(connected, "connect");
}

fn allocate_stmt(dbc: SQLHDBC) -> SQLHSTMT {
    let (allocated, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    expect_success(allocated, "SQLAllocHandle(STMT)");
    stmt
}

fn exec_select_one(stmt: SQLHSTMT) {
    let mut query = b"select 1\0".to_vec();
    let return_code = exec_direct(stmt, Some(query.as_mut_slice()), SQL_NTS.into());
    assert_eq!(
        return_code,
        SQL_SUCCESS,
        "select 1: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
}

fn report_lines(config: &SidecarConfig) -> Vec<String> {
    config.reported().lines().map(str::to_owned).collect()
}

/// Report line indices of `request <frame>`.
fn frame_indices(lines: &[String], frame: &str) -> Vec<usize> {
    let wanted = format!("request {frame}");
    lines
        .iter()
        .enumerate()
        .filter_map(|(index, line)| (line == &wanted).then_some(index))
        .collect()
}

/// Report lines of the per-statement `free_stmt <connection> <statement>` log.
fn free_stmt_lines(lines: &[String]) -> Vec<String> {
    lines
        .iter()
        .filter(|line| line.starts_with("free_stmt "))
        .cloned()
        .collect()
}

fn last_frame(lines: &[String], frame: &str) -> usize {
    *frame_indices(lines, frame)
        .last()
        .unwrap_or_else(|| panic!("no `request {frame}` frame in report: {lines:?}"))
}

fn finish(env: SQLHENV, dbc: SQLHDBC, stmt: SQLHSTMT) {
    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "cleanup free STMT");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "cleanup free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "cleanup free ENV");
}

/// MEM016-stmt-free-teardown-cursor-leak red: `SQLFreeHandle(STMT)` fails its `free_stmt` notification; the
/// connection records the statement id and resends the same frame before its
/// next request. The entrypoint still succeeds locally and posts `08S01` on
/// the environment.
#[test]
fn failed_free_stmt_is_resent_before_the_connections_next_request() {
    let config = SidecarConfig::new(mock());
    config.set_mode("free-stmt-fail");

    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect_open(dbc);
    let stmt = allocate_stmt(dbc);

    expect_success(
        free_handle(SQL_HANDLE_STMT, stmt),
        "free STMT ignores the failed notification",
    );
    assert_eq!(
        free_handle(SQL_HANDLE_STMT, stmt),
        SQL_INVALID_HANDLE,
        "the freed statement token is invalid"
    );
    expect_sqlstate(SQL_HANDLE_ENV, env, "08S01", "failed free_stmt");

    let before = report_lines(&config);
    let failed_frames = free_stmt_lines(&before);
    assert_eq!(
        failed_frames.len(),
        1,
        "the failed free_stmt frame must reach the sidecar once: {before:?}"
    );

    let next_stmt = allocate_stmt(dbc);
    exec_select_one(next_stmt);

    let after = report_lines(&config);
    let frames = free_stmt_lines(&after);
    assert!(
        frames.len() >= 2,
        "the failed free_stmt must be resent before the connection's next \
         request: {after:?}"
    );
    let resend_at = after
        .iter()
        .enumerate()
        .filter(|(_, line)| line.starts_with("free_stmt "))
        .map(|(index, _)| index)
        .nth(1)
        .expect("a resent free_stmt frame");
    let exec_at = last_frame(&after, "exec_direct");
    assert!(
        resend_at < exec_at,
        "the free_stmt resend must precede the next request frame: {after:?}"
    );
    assert_eq!(
        frames[0].as_str(),
        frames[1].as_str(),
        "the resend reuses the same connection and statement ids: {after:?}"
    );

    finish(env, dbc, next_stmt);
}

/// MEM016-stmt-free-teardown-cursor-leak red: when the resend also fails, the connection keeps the orphan for
/// the following request.
#[test]
fn failed_free_stmt_resend_is_retained_for_the_next_request() {
    let config = SidecarConfig::new(mock());
    config.set_mode("free-stmt-fail");

    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect_open(dbc);
    let stmt = allocate_stmt(dbc);
    expect_success(
        free_handle(SQL_HANDLE_STMT, stmt),
        "free STMT ignores the failed notification",
    );

    let next_stmt = allocate_stmt(dbc);
    exec_select_one(next_stmt);
    exec_select_one(next_stmt);

    let report = report_lines(&config);
    let exec_frames = frame_indices(&report, "exec_direct");
    assert!(
        exec_frames.len() >= 2,
        "two next requests must reach the sidecar: {report:?}"
    );
    let first_exec = exec_frames[0];
    let second_exec = exec_frames[1];
    assert!(
        report[first_exec + 1..second_exec]
            .iter()
            .any(|line| line.starts_with("free_stmt ")),
        "a failed free_stmt resend must be kept and retried before the \
         following request: {report:?}"
    );

    finish(env, dbc, next_stmt);
}

/// MEM016-stmt-free-teardown-cursor-leak red: `SQLFreeStmt(SQL_DROP)` takes the same `notify_free_stmt` path,
/// so its failed frame is also recorded and resent.
#[test]
fn failed_sql_free_stmt_drop_is_resent_before_the_connections_next_request() {
    let config = SidecarConfig::new(mock());
    config.set_mode("free-stmt-fail");

    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect_open(dbc);
    let stmt = allocate_stmt(dbc);

    expect_success(
        free_stmt(stmt, SQL_DROP),
        "SQLFreeStmt(SQL_DROP) ignores the failed notification",
    );
    assert_eq!(
        free_handle(SQL_HANDLE_STMT, stmt),
        SQL_INVALID_HANDLE,
        "the dropped statement token is invalid"
    );
    expect_sqlstate(SQL_HANDLE_ENV, env, "08S01", "failed SQL_DROP free_stmt");
    assert_eq!(
        free_stmt_lines(&report_lines(&config)).len(),
        1,
        "the failed SQL_DROP free_stmt frame must reach the sidecar once"
    );

    let next_stmt = allocate_stmt(dbc);
    exec_select_one(next_stmt);

    let after = report_lines(&config);
    let frames = free_stmt_lines(&after);
    assert!(
        frames.len() >= 2,
        "the failed SQL_DROP free_stmt must be resent before the connection's \
         next request: {after:?}"
    );
    let resend_at = after
        .iter()
        .enumerate()
        .filter(|(_, line)| line.starts_with("free_stmt "))
        .map(|(index, _)| index)
        .nth(1)
        .expect("a resent free_stmt frame");
    let exec_at = last_frame(&after, "exec_direct");
    assert!(
        resend_at < exec_at,
        "the SQL_DROP free_stmt resend must precede the next request frame: {after:?}"
    );
    assert_eq!(
        frames[0].as_str(),
        frames[1].as_str(),
        "the SQL_DROP resend reuses the same connection and statement ids: {after:?}"
    );

    finish(env, dbc, next_stmt);
}

/// MEM016-stmt-free-teardown-cursor-leak green guard: a successful `free_stmt` records no orphan and is not
/// resent before the next request.
#[test]
fn successful_free_stmt_is_not_resent() {
    let config = SidecarConfig::new(mock());

    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect_open(dbc);
    let stmt = allocate_stmt(dbc);

    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free STMT");

    let next_stmt = allocate_stmt(dbc);
    exec_select_one(next_stmt);

    let report = report_lines(&config);
    let frames = free_stmt_lines(&report);
    assert_eq!(
        frames.len(),
        1,
        "a successful free_stmt must not be resent: {report:?}"
    );
    let free_at = report
        .iter()
        .position(|line| line.starts_with("free_stmt "))
        .expect("the successful free_stmt frame");
    let exec_at = last_frame(&report, "exec_direct");
    assert!(
        free_at < exec_at,
        "the free_stmt frame belongs to the free call, not the next request: {report:?}"
    );

    finish(env, dbc, next_stmt);
}

/// MEM018-connection-release-leak red: `Connection::release` fails its `free_connect` notification; the
/// session records the connection id and resends the frame before another
/// connection's request on the same session. Local free still succeeds and
/// posts `08S01` on the environment.
#[test]
fn failed_free_connect_is_resent_before_the_next_request_on_the_session() {
    let config = SidecarConfig::new(mock());
    config.set_mode("free-connect-fail");

    let env = alloc_env();
    let first_dbc = alloc_connect(env);
    connect_open(first_dbc);
    let second_dbc = alloc_connect(env);
    connect_open(second_dbc);

    expect_success(
        free_handle(SQL_HANDLE_DBC, first_dbc),
        "free a connected DBC with a failed free_connect",
    );
    assert_eq!(
        free_handle(SQL_HANDLE_DBC, first_dbc),
        SQL_INVALID_HANDLE,
        "the freed DBC token is invalid"
    );
    expect_sqlstate(SQL_HANDLE_ENV, env, "08S01", "failed connection release");

    let before = report_lines(&config);
    assert_eq!(
        frame_indices(&before, "disconnect").len(),
        1,
        "the release sends one disconnect notice: {before:?}"
    );
    assert_eq!(
        frame_indices(&before, "free_connect").len(),
        1,
        "the release sends one free_connect notice: {before:?}"
    );

    let stmt = allocate_stmt(second_dbc);
    exec_select_one(stmt);

    let after = report_lines(&config);
    let free_connect_frames = frame_indices(&after, "free_connect");
    assert!(
        free_connect_frames.len() >= 2,
        "the failed free_connect must be resent before the next request on the \
         session: {after:?}"
    );
    let exec_at = last_frame(&after, "exec_direct");
    assert!(
        free_connect_frames[1] < exec_at,
        "the free_connect resend must precede the next request frame: {after:?}"
    );
    assert_eq!(
        frame_indices(&after, "disconnect").len(),
        1,
        "a successful disconnect must not be resent: {after:?}"
    );

    finish(env, second_dbc, stmt);
}

/// MEM018-connection-release-leak red: when the `free_connect` resend also fails, the session keeps the
/// orphan for the following request.
#[test]
fn failed_free_connect_resend_is_retained_for_the_next_request() {
    let config = SidecarConfig::new(mock());
    config.set_mode("free-connect-fail");

    let env = alloc_env();
    let first_dbc = alloc_connect(env);
    connect_open(first_dbc);
    let second_dbc = alloc_connect(env);
    connect_open(second_dbc);
    expect_success(
        free_handle(SQL_HANDLE_DBC, first_dbc),
        "free a connected DBC with a failed free_connect",
    );

    let stmt = allocate_stmt(second_dbc);
    exec_select_one(stmt);
    exec_select_one(stmt);

    let report = report_lines(&config);
    let exec_frames = frame_indices(&report, "exec_direct");
    assert!(
        exec_frames.len() >= 2,
        "two next requests must reach the sidecar: {report:?}"
    );
    let first_exec = exec_frames[0];
    let second_exec = exec_frames[1];
    assert!(
        report[first_exec + 1..second_exec]
            .iter()
            .any(|line| line == "request free_connect"),
        "a failed free_connect resend must be kept and retried before the \
         following request: {report:?}"
    );

    finish(env, second_dbc, stmt);
}

/// MEM018-connection-release-leak red: both teardown notices fail for one connection; the session keeps
/// both orphans and resends `disconnect` then `free_connect` before the next
/// request on the session.
#[test]
fn failed_disconnect_and_free_connect_are_resent_in_order() {
    let config = SidecarConfig::new(mock());
    config.set_mode("disconnect-and-free-connect-fail");

    let env = alloc_env();
    let first_dbc = alloc_connect(env);
    connect_open(first_dbc);
    let second_dbc = alloc_connect(env);
    connect_open(second_dbc);

    expect_success(
        free_handle(SQL_HANDLE_DBC, first_dbc),
        "free a connected DBC with both teardown notices failing",
    );
    assert_eq!(
        free_handle(SQL_HANDLE_DBC, first_dbc),
        SQL_INVALID_HANDLE,
        "the freed DBC token is invalid"
    );
    expect_sqlstate(SQL_HANDLE_ENV, env, "08S01", "failed connection release");

    let before = report_lines(&config);
    let initial_disconnect = frame_indices(&before, "disconnect");
    let initial_free_connect = frame_indices(&before, "free_connect");
    assert_eq!(initial_disconnect.len(), 1, "{before:?}");
    assert_eq!(initial_free_connect.len(), 1, "{before:?}");
    assert!(
        initial_disconnect[0] < initial_free_connect[0],
        "the release order is disconnect then free_connect: {before:?}"
    );

    let stmt = allocate_stmt(second_dbc);
    exec_select_one(stmt);

    let after = report_lines(&config);
    let disconnects = frame_indices(&after, "disconnect");
    let free_connects = frame_indices(&after, "free_connect");
    assert!(
        disconnects.len() >= 2 && free_connects.len() >= 2,
        "both failed teardown notices must be resent before the next request: {after:?}"
    );
    let exec_at = last_frame(&after, "exec_direct");
    let resend_disconnect = disconnects[1];
    let resend_free_connect = free_connects[1];
    assert!(
        resend_disconnect > initial_free_connect[0],
        "the resend pair follows the release's two frames: {after:?}"
    );
    assert!(
        resend_disconnect < resend_free_connect,
        "the resend order is disconnect then free_connect: {after:?}"
    );
    assert!(
        resend_free_connect < exec_at,
        "the resends must precede the next request frame: {after:?}"
    );

    finish(env, second_dbc, stmt);
}

/// MEM018-connection-release-leak green guard: a failed `disconnect` followed by a successful
/// `free_connect` leaves no orphan. The server connection is freed by
/// `free_connect`, so the next request on the session resends neither notice;
/// the initial failure still posts `08S01` and the local free still succeeds.
#[test]
fn failed_disconnect_followed_by_successful_free_connect_leaves_no_resend() {
    let config = SidecarConfig::new(mock());
    config.set_mode("disconnect-fail");

    let env = alloc_env();
    let first_dbc = alloc_connect(env);
    connect_open(first_dbc);
    let second_dbc = alloc_connect(env);
    connect_open(second_dbc);

    expect_success(
        free_handle(SQL_HANDLE_DBC, first_dbc),
        "free a connected DBC with a failed disconnect and a successful free_connect",
    );
    assert_eq!(
        free_handle(SQL_HANDLE_DBC, first_dbc),
        SQL_INVALID_HANDLE,
        "the freed DBC token is invalid"
    );
    expect_sqlstate(SQL_HANDLE_ENV, env, "08S01", "failed connection release");

    let stmt = allocate_stmt(second_dbc);
    exec_select_one(stmt);

    let report = report_lines(&config);
    assert_eq!(
        frame_indices(&report, "disconnect").len(),
        1,
        "a free_connect success clears the failed disconnect orphan: {report:?}"
    );
    assert_eq!(
        frame_indices(&report, "free_connect").len(),
        1,
        "a successful free_connect leaves no resend loop: {report:?}"
    );

    finish(env, second_dbc, stmt);
}

/// MEM018-connection-release-leak green guard: a successful release sends `disconnect` and
/// `free_connect` once and the next request on the session resends nothing.
#[test]
fn successful_connection_release_is_not_resent() {
    let config = SidecarConfig::new(mock());

    let env = alloc_env();
    let first_dbc = alloc_connect(env);
    connect_open(first_dbc);
    let second_dbc = alloc_connect(env);
    connect_open(second_dbc);

    expect_success(
        free_handle(SQL_HANDLE_DBC, first_dbc),
        "free a connected DBC",
    );

    let stmt = allocate_stmt(second_dbc);
    exec_select_one(stmt);

    let report = report_lines(&config);
    assert_eq!(
        frame_indices(&report, "disconnect").len(),
        1,
        "a successful release is not resent: {report:?}"
    );
    assert_eq!(
        frame_indices(&report, "free_connect").len(),
        1,
        "a successful release is not resent: {report:?}"
    );

    finish(env, second_dbc, stmt);
}
