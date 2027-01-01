//! SDK conformance: notification-only teardown takes a fixed host deadline
//! (architecture finding ARC001; ADR 0007 decisions 6-7, ADR 0044 decision 1,
//! `docs/test-specs/phase-7/teardown-deadline.md`).
//!
//! `SQLFreeStmt(SQL_DROP)` and `SQLFreeHandle(SQL_HANDLE_STMT)` send one
//! `free_stmt` frame; `SQLFreeHandle(SQL_HANDLE_DBC)` sends the `disconnect`
//! and `free_connect` frames from `Connection::release`. Their replies are
//! discarded, so they run under a fixed 1 s host teardown deadline regardless
//! of `SQL_ATTR_CONNECTION_TIMEOUT` (including 0). `SQLDisconnect` is a user
//! operation: it keeps the DBC attribute, and 0 still means no deadline. Its
//! expiry posts the reference's `HYT01` and leaves the connection active.

#![allow(clippy::too_many_lines)]
//!
//! A SQL Server capture cannot express a hung sidecar, so the cases live here
//! with the mock's `hang-<operation>` fault modes. The fixed-deadline cases
//! assert the environment's `08S01` diagnostic from the timed-out teardown
//! notice; the `SQLDisconnect` case asserts its `HYT01` diagnostic. Both prove
//! the 1 s deadline fired without a tight elapsed bound.

use std::path::Path;
use std::time::{Duration, Instant};

use flex_odbc_test_harness::*;

/// Generous failure ceiling for the fixed 1 s teardown deadline: the `08S01`
/// environment diagnostic proves the deadline fired, so this only catches a
/// call that blocked for the mock's 2 s hold or much longer.
const UNDER_THE_FIXED_DEADLINE: Duration = Duration::from_secs(5);

/// Generous failure ceiling for `SQLDisconnect`'s 1 s attribute deadline: its
/// `HYT01` SQLSTATE proves the deadline fired.
const UNDER_THE_ATTRIBUTE_DEADLINE: Duration = Duration::from_secs(5);

fn mock() -> &'static Path {
    Path::new(env!("CARGO_BIN_EXE_flex-odbc-mock-sidecar"))
}

/// Wait for an exact mock report line.
fn wait_for_report(config: &SidecarConfig, line: &str) {
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        if config.reported().lines().any(|entry| entry == line) {
            return;
        }
        assert!(
            Instant::now() < deadline,
            "timed out waiting for report line {line:?}: {}",
            config.reported()
        );
        std::thread::sleep(Duration::from_millis(10));
    }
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
    let env_diag = get_diag_rec(SQL_HANDLE_ENV, env, 1);

    // Clean up before asserting so a failing bound cannot leak the mock.
    if return_code != SQL_SUCCESS {
        let _ = free_handle(SQL_HANDLE_STMT, stmt);
    }
    let dbc_freed = free_handle(SQL_HANDLE_DBC, dbc);
    let env_freed = free_handle(SQL_HANDLE_ENV, env);
    config.clear_mode();

    assert_eq!(return_code, SQL_SUCCESS, "SQLFreeStmt(SQL_DROP)");
    assert_eq!(
        (env_diag.0, env_diag.1.as_deref()),
        (SQL_SUCCESS, Some("08S01")),
        "the timed-out free_stmt notice records 08S01 on the environment"
    );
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
    let env_diag = get_diag_rec(SQL_HANDLE_ENV, env, 1);

    // Clean up before asserting so a failing bound cannot leak the mock.
    if return_code != SQL_SUCCESS {
        let _ = free_handle(SQL_HANDLE_STMT, stmt);
    }
    let dbc_freed = free_handle(SQL_HANDLE_DBC, dbc);
    let env_freed = free_handle(SQL_HANDLE_ENV, env);
    config.clear_mode();

    assert_eq!(return_code, SQL_SUCCESS, "SQLFreeHandle(STMT)");
    assert_eq!(
        (env_diag.0, env_diag.1.as_deref()),
        (SQL_SUCCESS, Some("08S01")),
        "the timed-out free_stmt notice records 08S01 on the environment"
    );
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
    let env_diag = get_diag_rec(SQL_HANDLE_ENV, env, 1);

    // Clean up before asserting so a failing bound cannot leak the mock.
    let env_freed = free_handle(SQL_HANDLE_ENV, env);
    config.clear_mode();

    assert_eq!(return_code, SQL_SUCCESS, "SQLFreeHandle(DBC)");
    assert_eq!(
        (env_diag.0, env_diag.1.as_deref()),
        (SQL_SUCCESS, Some("08S01")),
        "the timed-out free_connect notice records 08S01 on the environment"
    );
    assert!(
        elapsed < UNDER_THE_FIXED_DEADLINE,
        "SQLFreeHandle(DBC) took {elapsed:?}; a hung free_connect must be \
         bounded by the fixed 1 s teardown deadline, not the 2 s mock hold or \
         an unbounded SQL_ATTR_CONNECTION_TIMEOUT of 0"
    );
    expect_success(env_freed, "free env");
}

/// `SQLDisconnect` is a user operation: it keeps the DBC
/// `SQL_ATTR_CONNECTION_TIMEOUT`. With 1 s an expiry posts the reference's
/// `HYT01` under the attribute deadline and leaves the connection active: the
/// DBC reports `SQL_CD_FALSE`, a statement and an explicit descriptor allocated
/// before the call are still live handles, and a retried `SQLDisconnect`
/// succeeds. The default is 0 (no deadline, which may block).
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
    let stmt = allocate_stmt(dbc);
    let (desc_return_code, desc) = alloc_handle(SQL_HANDLE_DESC, dbc);
    assert_eq!(desc_return_code, SQL_SUCCESS, "SQLAllocHandle(DESC)");

    let started = Instant::now();
    let return_code = disconnect(dbc);
    let elapsed = started.elapsed();
    let (_, sql_state) = get_diag_rec(SQL_HANDLE_DBC, dbc, 1);

    // "the connection is still active": the host keeps the DBC connected and
    // does not free the statement or explicit descriptor allocated before the
    // timed-out call.
    let (dead_return, dead) = get_uinteger(dbc, SQL_ATTR_CONNECTION_DEAD);
    let (stmt_return, columns) = num_result_cols(stmt);
    let (_, stmt_state) = get_diag_rec(SQL_HANDLE_STMT, stmt, 1);
    let (desc_field_return, desc_count) =
        get_desc_field_numeric(desc, 0, SQL_DESC_COUNT as SQLSMALLINT);

    // The mock fixes its mode for the sidecar process and the forwarder spawns
    // one child per channel, so clearing the process variable cannot change the
    // live session. The retry instead uses a deadline above the mock's 2 s
    // bounded hold; its success proves the connection and session stayed
    // usable.
    config.clear_mode();
    // The mock is still completing the abandoned disconnect under its bounded
    // hold, and the forwarded set is a data request governed by the
    // still-current 1 s connection timeout. Wait out the hold so the set is not
    // queued behind it and expired by the old deadline before it can raise the
    // timeout for the retry.
    wait_for_report(&config, "hold released disconnect");
    assert_eq!(
        set_connect_attribute(dbc, SQL_ATTR_CONNECTION_TIMEOUT, 10),
        SQL_SUCCESS,
        "raise the deadline above the mock's bounded hold for the retry"
    );
    let retry_started = Instant::now();
    let retry_return = disconnect(dbc);
    let retry_elapsed = retry_started.elapsed();

    // Clean up before asserting so a failing bound cannot leak the mock. A
    // successful retry already freed the statement and descriptor on the host.
    let _ = free_handle(SQL_HANDLE_STMT, stmt);
    let _ = free_handle(SQL_HANDLE_DESC, desc);
    let dbc_freed = free_handle(SQL_HANDLE_DBC, dbc);
    let env_freed = free_handle(SQL_HANDLE_ENV, env);
    config.clear_mode();

    assert_eq!(return_code, SQL_ERROR, "a hung SQLDisconnect must time out");
    assert!(
        elapsed < UNDER_THE_ATTRIBUTE_DEADLINE,
        "SQLDisconnect took {elapsed:?}; the 1 s SQL_ATTR_CONNECTION_TIMEOUT \
         deadline must fire well before this ceiling"
    );
    assert_eq!(
        sql_state.as_deref(),
        Some("HYT01"),
        "SQLDisconnect connection deadline"
    );
    assert_eq!(
        (dead_return, dead),
        (SQL_SUCCESS, SQL_CD_FALSE as SQLUINTEGER),
        "the reference's HYT01 says the connection is still active"
    );
    assert_eq!(
        (stmt_return, columns, stmt_state.as_deref()),
        (SQL_ERROR, 0, Some("HY010")),
        "a statement allocated before the timed-out disconnect stays a valid \
         handle on the still-connected DBC"
    );
    assert_eq!(
        (desc_field_return, desc_count),
        (SQL_SUCCESS, 0),
        "an explicit descriptor allocated before the timed-out disconnect stays \
         a valid handle on the still-connected DBC"
    );
    assert_eq!(
        retry_return, SQL_SUCCESS,
        "a retried SQLDisconnect after the expiry succeeds"
    );
    assert!(
        retry_elapsed < Duration::from_secs(10),
        "the retried SQLDisconnect took {retry_elapsed:?}; it must complete \
         under its raised deadline"
    );
    expect_success(dbc_freed, "free dbc");
    expect_success(env_freed, "free env");
}
