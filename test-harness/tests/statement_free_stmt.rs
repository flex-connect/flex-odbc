//! SDK conformance: `SQLFreeStmt(SQL_DROP)` releases the sidecar statement.
//!
//! The SQL Server capture cannot observe the sidecar notification because the
//! Driver Manager maps `SQL_DROP` to `SQLFreeHandle`; the captured scenario is
//! reference-only. The local behavior — the option succeeds and the handle is
//! unusable afterwards — is replayed nowhere, so it is asserted here through
//! the mock sidecar's report file, the same mechanism as `statement_free`.

#![allow(clippy::too_many_lines)]

use flex_odbc_test_harness::*;

#[test]
fn free_stmt_drop_notifies_the_sidecar_and_frees_the_handle() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));

    let env = alloc_env();
    let dbc = alloc_connect(env);
    let mut input = b"DSN=mock;\0".to_vec();
    let mut out = [0u8; 128];
    let (connected, _) = driver_connect(dbc, &mut input, &mut out);
    expect_success(connected, "connect");

    let (allocated, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    expect_success(allocated, "alloc STMT");
    assert!(
        !stmt.is_null(),
        "SQLAllocHandle(STMT) returned a null handle"
    );

    expect_success(free_stmt(stmt, SQL_DROP), "SQLFreeStmt(SQL_DROP)");

    let reported = config.reported();
    let line = reported
        .lines()
        .find(|line| line.starts_with("free_stmt "))
        .unwrap_or_else(|| {
            panic!("the sidecar did not receive a free_stmt notification: {reported:?}")
        });
    let mut fields = line.split_whitespace();
    assert_eq!(fields.next(), Some("free_stmt"));
    let connection_id: u64 = fields
        .next()
        .expect("connection id")
        .parse()
        .expect("numeric connection id");
    let statement_id: u64 = fields
        .next()
        .expect("statement id")
        .parse()
        .expect("numeric statement id");
    assert!(connection_id > 0, "connection id should be nonzero: {line}");
    assert!(statement_id > 0, "statement id should be nonzero: {line}");
    assert!(
        fields.next().is_none(),
        "unexpected trailing fields: {line}"
    );
    assert_eq!(
        reported
            .lines()
            .filter(|line| line.starts_with("free_stmt "))
            .count(),
        1,
        "SQL_DROP should notify the sidecar exactly once: {reported:?}"
    );

    // SQL_DROP invalidates the handle: later statement calls are invalid.
    assert_eq!(
        fetch(stmt),
        SQL_INVALID_HANDLE,
        "SQLFetch after SQL_DROP should be SQL_INVALID_HANDLE"
    );
    assert_eq!(
        free_handle(SQL_HANDLE_STMT, stmt),
        SQL_INVALID_HANDLE,
        "SQLFreeHandle after SQL_DROP should not free it a second time"
    );

    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}
