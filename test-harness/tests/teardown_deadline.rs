//! SDK conformance: notification-only teardown takes a fixed host deadline
//! (architecture finding F1; ADR 0007 decisions 6-7, `docs/test-specs/phase-7/
//! teardown-deadline.md`).
//!
//! `SQLFreeStmt(SQL_DROP)` and `SQLFreeHandle(SQL_HANDLE_STMT)` send one
//! `free_stmt` frame; `SQLFreeHandle(SQL_HANDLE_DBC)` sends the `disconnect`
//! and `free_connect` frames from `release_connection`. Their replies are
//! discarded, so they run under a fixed 1 s host teardown deadline regardless
//! of `SQL_ATTR_CONNECTION_TIMEOUT` (including 0). `SQLDisconnect` is a user
//! operation: it keeps the DBC attribute, and 0 still means no deadline.
//!
//! A SQL Server capture cannot express a hung sidecar, so the cases live here
//! with the mock's `hang-<operation>` fault modes. The mock's bounded hold is
//! 2 s, so a call that completes under 1.5 s proves the fixed deadline fired.

use std::path::Path;
use std::time::{Duration, Instant};

use flex_odbc_test_harness::*;

/// Bound that separates the fixed 1 s teardown deadline from the mock's 2 s
/// bounded hold.
const UNDER_THE_FIXED_DEADLINE: Duration = Duration::from_millis(1500);

/// Bound for `SQLDisconnect`'s 1 s attribute deadline, with scheduling slack.
const UNDER_THE_ATTRIBUTE_DEADLINE: Duration = Duration::from_millis(1800);

fn mock() -> &'static Path {
    Path::new(env!("CARGO_BIN_EXE_flex-odbc-mock-sidecar"))
}

fn set_connect_attribute(dbc: SQLHDBC, attribute: SQLINTEGER, value: isize) -> SQLRETURN {
    // SAFETY: the connection handle is live and integer attributes pass the
    // value in ValuePtr.
    unsafe { SQLSetConnectAttr(dbc, attribute, value as SQLPOINTER, 0) }
}

fn get_uinteger(dbc: SQLHDBC, attribute: SQLINTEGER) -> (SQLRETURN, SQLUINTEGER) {
    let mut value: SQLUINTEGER = 0;
    let mut length: SQLINTEGER = 0;
    // SAFETY: the connection handle is live and the output buffer is a
    // SQLUINTEGER, the width these attributes use.
    let return_code = unsafe {
        SQLGetConnectAttr(
            dbc,
            attribute,
            std::ptr::addr_of_mut!(value).cast(),
            std::mem::size_of::<SQLUINTEGER>() as SQLINTEGER,
            &mut length,
        )
    };
    (return_code, value)
}

fn connect_open(dbc: SQLHDBC) {
    let mut input = b"DSN=mock;\0".to_vec();
    let mut out = [0u8; 128];
    let (connected, _) = driver_connect(dbc, &mut input, &mut out);
    assert_eq!(
        connected,
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
}

fn allocate_stmt(dbc: SQLHDBC) -> SQLHSTMT {
    let (return_code, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(return_code, SQL_SUCCESS, "SQLAllocHandle(STMT)");
    stmt
}

/// `SQLFreeStmt(SQL_DROP)` sends a `free_stmt` notification and must return
/// under the fixed teardown deadline, even with `SQL_ATTR_CONNECTION_TIMEOUT`
/// at its default 0.
#[test]
fn free_stmt_drop_notification_is_bounded_by_the_fixed_teardown_deadline() {
    let config = SidecarConfig::new(mock());
    config.set_mode("hang-free-stmt");

    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect_open(dbc);
    assert_eq!(
        get_uinteger(dbc, SQL_ATTR_CONNECTION_TIMEOUT),
        (SQL_SUCCESS, 0),
        "the free cases must run with the default 0 connection timeout"
    );
    let stmt = allocate_stmt(dbc);

    let started = Instant::now();
    let return_code = free_stmt(stmt, SQL_DROP);
    let elapsed = started.elapsed();

    // Clean up before asserting so a failing bound cannot leak the mock.
    if return_code != SQL_SUCCESS {
        let _ = free_handle(SQL_HANDLE_STMT, stmt);
    }
    let dbc_freed = free_handle(SQL_HANDLE_DBC, dbc);
    let env_freed = free_handle(SQL_HANDLE_ENV, env);
    config.clear_mode();

    assert_eq!(return_code, SQL_SUCCESS, "SQLFreeStmt(SQL_DROP)");
    assert!(
        elapsed < UNDER_THE_FIXED_DEADLINE,
        "SQLFreeStmt(SQL_DROP) took {elapsed:?}; a hung free_stmt must be \
         bounded by the fixed 1 s teardown deadline, not the 2 s mock hold or \
         an unbounded SQL_ATTR_CONNECTION_TIMEOUT of 0"
    );
    expect_success(dbc_freed, "free dbc");
    expect_success(env_freed, "free env");
}

/// `SQLFreeHandle(SQL_HANDLE_STMT)` sends the same `free_stmt` notification and
/// is bounded by the same fixed teardown deadline.
#[test]
fn free_handle_stmt_notification_is_bounded_by_the_fixed_teardown_deadline() {
    let config = SidecarConfig::new(mock());
    config.set_mode("hang-free-stmt");

    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect_open(dbc);
    assert_eq!(
        get_uinteger(dbc, SQL_ATTR_CONNECTION_TIMEOUT),
        (SQL_SUCCESS, 0),
        "the free cases must run with the default 0 connection timeout"
    );
    let stmt = allocate_stmt(dbc);

    let started = Instant::now();
    let return_code = free_handle(SQL_HANDLE_STMT, stmt);
    let elapsed = started.elapsed();

    // Clean up before asserting so a failing bound cannot leak the mock.
    if return_code != SQL_SUCCESS {
        let _ = free_handle(SQL_HANDLE_STMT, stmt);
    }
    let dbc_freed = free_handle(SQL_HANDLE_DBC, dbc);
    let env_freed = free_handle(SQL_HANDLE_ENV, env);
    config.clear_mode();

    assert_eq!(return_code, SQL_SUCCESS, "SQLFreeHandle(STMT)");
    assert!(
        elapsed < UNDER_THE_FIXED_DEADLINE,
        "SQLFreeHandle(STMT) took {elapsed:?}; a hung free_stmt must be \
         bounded by the fixed 1 s teardown deadline, not the 2 s mock hold or \
         an unbounded SQL_ATTR_CONNECTION_TIMEOUT of 0"
    );
    expect_success(dbc_freed, "free dbc");
    expect_success(env_freed, "free env");
}

/// `SQLFreeHandle(SQL_HANDLE_DBC)` sends `disconnect` then `free_connect` and
/// discards both replies. A hung `free_connect` must not block on the default
/// 0 connection timeout.
#[test]
fn free_connect_notification_is_bounded_by_the_fixed_teardown_deadline() {
    let config = SidecarConfig::new(mock());
    config.set_mode("hang-free-connect");

    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect_open(dbc);
    assert_eq!(
        get_uinteger(dbc, SQL_ATTR_CONNECTION_TIMEOUT),
        (SQL_SUCCESS, 0),
        "the free cases must run with the default 0 connection timeout"
    );

    let started = Instant::now();
    let return_code = free_handle(SQL_HANDLE_DBC, dbc);
    let elapsed = started.elapsed();

    // Clean up before asserting so a failing bound cannot leak the mock.
    let env_freed = free_handle(SQL_HANDLE_ENV, env);
    config.clear_mode();

    assert_eq!(return_code, SQL_SUCCESS, "SQLFreeHandle(DBC)");
    assert!(
        elapsed < UNDER_THE_FIXED_DEADLINE,
        "SQLFreeHandle(DBC) took {elapsed:?}; a hung free_connect must be \
         bounded by the fixed 1 s teardown deadline, not the 2 s mock hold or \
         an unbounded SQL_ATTR_CONNECTION_TIMEOUT of 0"
    );
    expect_success(env_freed, "free env");
}

/// `SQLDisconnect` is a user operation: it keeps the DBC
/// `SQL_ATTR_CONNECTION_TIMEOUT`. With 1 s it reports the current
/// transport-failure diagnostic (`08S01`) under the attribute deadline; the
/// default is 0 (no deadline, which may block).
#[test]
fn disconnect_keeps_the_connection_timeout_attribute() {
    let config = SidecarConfig::new(mock());
    config.set_mode("hang-disconnect");

    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect_open(dbc);

    assert_eq!(
        get_uinteger(dbc, SQL_ATTR_CONNECTION_TIMEOUT),
        (SQL_SUCCESS, 0),
        "the default connection timeout is 0 (no deadline)"
    );
    assert_eq!(
        set_connect_attribute(dbc, SQL_ATTR_CONNECTION_TIMEOUT, 1),
        SQL_SUCCESS,
        "set SQL_ATTR_CONNECTION_TIMEOUT"
    );

    let started = Instant::now();
    let return_code = disconnect(dbc);
    let elapsed = started.elapsed();
    let (_, sql_state) = get_diag_rec(SQL_HANDLE_DBC, dbc, 1);

    // Clean up before asserting so a failing bound cannot leak the mock.
    let dbc_freed = free_handle(SQL_HANDLE_DBC, dbc);
    let env_freed = free_handle(SQL_HANDLE_ENV, env);
    config.clear_mode();

    assert_eq!(return_code, SQL_ERROR, "a hung SQLDisconnect must time out");
    assert!(
        elapsed < UNDER_THE_ATTRIBUTE_DEADLINE,
        "SQLDisconnect took {elapsed:?}; the 1 s SQL_ATTR_CONNECTION_TIMEOUT \
         deadline must fire before the mock's 2 s bounded hold"
    );
    // The reference lists HYT01 for this expiry; the host currently posts
    // 08S01. The deviation is documented by the architect and this fixture
    // pins today's diagnostic so a change is deliberate.
    assert_eq!(
        sql_state.as_deref(),
        Some("08S01"),
        "SQLDisconnect connection deadline"
    );
    expect_success(dbc_freed, "free dbc");
    expect_success(env_freed, "free env");
}
