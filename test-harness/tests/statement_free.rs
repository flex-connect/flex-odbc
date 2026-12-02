//! SDK conformance: `SQLFreeHandle(SQL_HANDLE_STMT)` and its best-effort
//! `free_stmt` notification.
//!
//! The SQL Server capture sees only the local return code, so the notification
//! is asserted here through the mock sidecar's report file instead.

use flex_odbc_test_harness::*;

#[test]
fn statement_free_notifies_the_sidecar() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));

    // --- Successful free notifies the sidecar ----------------------------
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

    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free STMT");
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

    // A freed, double-freed, or null handle is invalid.
    assert_eq!(
        free_handle(SQL_HANDLE_STMT, stmt),
        SQL_INVALID_HANDLE,
        "double free should be SQL_INVALID_HANDLE"
    );
    assert_eq!(
        free_handle(SQL_HANDLE_STMT, std::ptr::null_mut()),
        SQL_INVALID_HANDLE,
        "a null statement handle should be SQL_INVALID_HANDLE"
    );

    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");

    // --- The notification is best effort: a sidecar failure is ignored ----
    // The mock reads its mode at startup, so set it before the new environment
    // spawns its own sidecar.
    config.set_mode("free-stmt-fail");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    let mut input = b"DSN=mock;\0".to_vec();
    let mut out = [0u8; 128];
    let (connected, _) = driver_connect(dbc, &mut input, &mut out);
    expect_success(connected, "connect with free-stmt-fail");

    let (allocated, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    expect_success(allocated, "alloc STMT with free-stmt-fail");
    expect_success(
        free_handle(SQL_HANDLE_STMT, stmt),
        "free STMT ignores the sidecar failure",
    );
    config.clear_mode();

    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}
