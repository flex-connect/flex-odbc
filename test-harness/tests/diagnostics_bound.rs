//! SDK conformance: an oversized sidecar diagnostic message is bounded.
//!
//! A hostile or buggy sidecar can return an unbounded `error_message`. The host
//! truncates it to 4 KiB on a character boundary, strips control characters
//! (except `\n`/`\t`), and keeps the SQLSTATE and the session unchanged. The
//! character-boundary and control-character rules are proven by `sdk/` unit
//! tests; this tier drives the oversized message through the wire.

#![allow(clippy::too_many_lines)]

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

    // Read the stored message with a buffer larger than the bound. The stored
    // message is bounded to 4 KiB and the read-time prefix adds 25 bytes, so
    // this returns SQL_SUCCESS and reports 4,121.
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
    let prefix = b"[Flex Connect][flex-odbc]";
    assert_eq!(
        code, SQL_SUCCESS,
        "the stored message plus the prefix fits the 4 KiB bound"
    );
    assert_eq!(
        length, 4121,
        "the message is truncated to 4 KiB plus prefix"
    );
    assert_eq!(&state[..5], b"HY000");
    assert_eq!(&message[..prefix.len()], prefix);
    assert!(message[prefix.len()..4121].iter().all(|byte| *byte == b'x'));
    assert_eq!(message[4121], 0);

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
