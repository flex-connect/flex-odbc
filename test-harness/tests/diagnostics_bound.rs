//! SDK conformance: an oversized sidecar diagnostic message is bounded.
//!
//! A hostile or buggy sidecar can return an unbounded `error_message`. The host
//! truncates it to 4 KiB on a character boundary, strips control characters
//! (except `\n`/`\t`), and keeps the SQLSTATE and the session unchanged. The
//! character-boundary and control-character rules are proven by `sdk/` unit
//! tests; this tier drives the oversized message through the wire.

use std::path::Path;

use flex_odbc_test_harness::*;

const NTS: SQLINTEGER = SQL_NTS as SQLINTEGER;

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

#[test]
fn diagnostics_bound() {
    let sidecar = SidecarConfig::new(Path::new(env!("CARGO_BIN_EXE_flex-odbc-mock-sidecar")));
    let oversized = "x".repeat(10_000);
    sidecar.set_env("MOCK_SIDECAR_MESSAGE", &oversized);

    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (code, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(code, SQL_SUCCESS);

    // A query containing FAIL is rejected with MOCK_SIDECAR_MESSAGE.
    let mut fail = b"select 1 as FAIL\0".to_vec();
    assert_eq!(exec_direct(stmt, Some(fail.as_mut_slice()), NTS), SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY000", "the oversized message");

    // Read the stored message with a buffer larger than the bound. Today the
    // message is 10,000 bytes, so this truncates with 01004 and reports 10,000;
    // after the bound it fits, returns SQL_SUCCESS, and reports 4,096.
    let mut state = [0u8; 6];
    let mut native_error: SQLINTEGER = 0;
    let mut message = vec![0u8; 8192];
    let mut length: SQLSMALLINT = 0;
    // SAFETY: the buffers are writable and sized for the call.
    let code = unsafe {
        SQLGetDiagRec(
            SQL_HANDLE_STMT,
            stmt,
            1,
            state.as_mut_ptr(),
            &mut native_error,
            message.as_mut_ptr(),
            message.len() as SQLSMALLINT,
            &mut length,
        )
    };
    assert_eq!(code, SQL_SUCCESS, "the stored message fits the 4 KiB bound");
    assert_eq!(length, 4096, "the message is truncated to 4 KiB");
    assert_eq!(&state[..5], b"HY000");
    assert!(message[..4096].iter().all(|byte| *byte == b'x'));
    assert_eq!(message[4096], 0);

    // The failed call is per-request; the statement and session stay usable.
    let mut ok = b"select customer_id from customers order by customer_id\0".to_vec();
    assert_eq!(
        exec_direct(stmt, Some(ok.as_mut_slice()), NTS),
        SQL_SUCCESS,
        "the session survives the oversized message"
    );
    assert_eq!(fetch(stmt), SQL_SUCCESS);

    assert_eq!(free_handle(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
    assert_eq!(disconnect(dbc), SQL_SUCCESS);
    assert_eq!(free_handle(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
    assert_eq!(free_handle(SQL_HANDLE_ENV, env), SQL_SUCCESS);
}
