// Integration-test helpers run only under `cargo test`; clippy's test
// allowances do not cover helper functions outside `#[test]`, and the DLL
// calls are raw C ABI.
#![allow(clippy::undocumented_unsafe_blocks)]
#![allow(clippy::too_many_lines)]

//! SDK conformance: `SQLDriverConnect`/`SQLDriverConnectW` with a negative
//! `BufferLength`.
//!
//! A negative `BufferLength` (any negative value, including `SQL_NTS`) is
//! treated as no output buffer: no text is written, `StringLength2Ptr` is
//! still set, and the connection result is returned so the connection stays
//! open. The shared output helpers keep rejecting a negative length for their
//! other callers.

use flex_odbc_test_harness::*;

fn connect_ansi(
    dbc: SQLHDBC,
    input: &mut [u8],
    out: &mut [u8],
    buffer_length: SQLSMALLINT,
) -> (SQLRETURN, SQLSMALLINT) {
    let mut length: SQLSMALLINT = -1;
    // SAFETY: input is NUL-terminated and out is writable for its length.
    let return_code = unsafe {
        SQLDriverConnect(
            dbc,
            std::ptr::null_mut(),
            input.as_mut_ptr(),
            SQL_NTS_LEN,
            out.as_mut_ptr(),
            buffer_length,
            &mut length,
            SQL_DRIVER_NOPROMPT,
        )
    };
    (return_code, length)
}

fn connect_wide(
    dbc: SQLHDBC,
    input: &mut [SQLWCHAR],
    out: &mut [SQLWCHAR],
    buffer_length: SQLSMALLINT,
) -> (SQLRETURN, SQLSMALLINT) {
    let mut length: SQLSMALLINT = -1;
    // SAFETY: input is NUL-terminated and out is writable for its length.
    let return_code = unsafe {
        SQLDriverConnectW(
            dbc,
            std::ptr::null_mut(),
            input.as_mut_ptr(),
            SQL_NTS_LEN,
            out.as_mut_ptr(),
            buffer_length,
            &mut length,
            SQL_DRIVER_NOPROMPT,
        )
    };
    (return_code, length)
}

#[test]
fn driver_connect_negative_buffer_length_is_no_output_buffer() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));

    let env = alloc_env();
    assert_eq!(
        set_env_attr(env, SQL_ATTR_ODBC_VERSION, SQL_OV_ODBC3 as SQLLEN),
        SQL_SUCCESS
    );
    let dbc = alloc_connect(env);

    // ANSI: -1 and SQL_NTS (-3) both connect, write no text, report the full
    // byte length, and leave the connection open.
    for negative_length in [-1i16, SQL_NTS_LEN] {
        let mut input = b"DSN=mock;\0".to_vec();
        let mut out = [0xFFu8; 128];
        let (return_code, length) = connect_ansi(dbc, &mut input, &mut out, negative_length);
        assert_eq!(
            return_code,
            SQL_SUCCESS,
            "ANSI BufferLength {negative_length}: {}",
            diagnostics(SQL_HANDLE_DBC, dbc)
        );
        assert_eq!(length, 9);
        assert_eq!(out, [0xFFu8; 128]);
        assert_eq!(get_diag_rec(SQL_HANDLE_DBC, dbc, 1).0, SQL_NO_DATA);
        // The connection stays open: a second connect is 08002.
        let mut again = b"DSN=mock;\0".to_vec();
        let mut full = [0u8; 128];
        let full_length = full.len() as SQLSMALLINT;
        let (reconnect, _) = connect_ansi(dbc, &mut again, &mut full, full_length);
        assert_eq!(reconnect, SQL_ERROR);
        expect_sqlstate(
            SQL_HANDLE_DBC,
            dbc,
            "08002",
            "reconnect after negative BufferLength",
        );
        expect_success(disconnect(dbc), "SQLDisconnect");
    }

    // Wide: the same rule in SQLWCHAR units.
    for negative_length in [-1i16, SQL_NTS_LEN] {
        let mut input: Vec<SQLWCHAR> = "DSN=mock;".encode_utf16().chain(Some(0)).collect();
        let mut out = [0xFFFFu16; 128];
        let (return_code, length) = connect_wide(dbc, &mut input, &mut out, negative_length);
        assert_eq!(
            return_code,
            SQL_SUCCESS,
            "wide BufferLength {negative_length}: {}",
            diagnostics(SQL_HANDLE_DBC, dbc)
        );
        assert_eq!(length, 9);
        assert_eq!(out, [0xFFFFu16; 128]);
        assert_eq!(get_diag_rec(SQL_HANDLE_DBC, dbc, 1).0, SQL_NO_DATA);
        let mut again: Vec<SQLWCHAR> = "DSN=mock;".encode_utf16().chain(Some(0)).collect();
        let mut full = [0u16; 128];
        let full_length = full.len() as SQLSMALLINT;
        let (reconnect, _) = connect_wide(dbc, &mut again, &mut full, full_length);
        assert_eq!(reconnect, SQL_ERROR);
        expect_sqlstate(
            SQL_HANDLE_DBC,
            dbc,
            "08002",
            "wide reconnect after negative BufferLength",
        );
        expect_success(disconnect(dbc), "SQLDisconnect");
    }

    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}
