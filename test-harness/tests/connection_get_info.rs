//! SDK conformance: host-defined `SQLGetInfo` values and buffer semantics.
//!
//! The captured `get_info_*` scenarios replay through the golden suite and
//! assert only the return code and SQLSTATE. This file pins the values and
//! pointer rules the SQL Server capture cannot portably assert, plus the
//! direct-FFI error paths the Driver Manager screens.

use flex_odbc_test_harness::*;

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

fn text_bytes(bytes: &[u8]) -> &[u8] {
    let length = bytes
        .iter()
        .position(|byte| *byte == 0)
        .unwrap_or(bytes.len());
    &bytes[..length]
}

#[test]
fn connection_get_info() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));

    // --- Host-owned and sidecar-forwarded values on an open connection ---
    let env = alloc_env();
    let dbc = alloc_connect(env);

    // Host-owned values are available on an allocated-but-unconnected DBC:
    // the Windows DM probes SQL_DRIVER_ODBC_VER before connect to classify
    // the driver as ODBC 3.x. Forwarded values still require a connection.
    for (info_type, expected_length) in [
        (SQL_DRIVER_NAME, 13),
        (SQL_DRIVER_VER, 10),
        (SQL_DRIVER_ODBC_VER, 5),
    ] {
        let (code, _, length) = get_info(dbc, info_type, 256, false);
        assert_eq!((code, length), (SQL_SUCCESS, expected_length));
    }

    // SQL_ODBC_VER is the sole value answerable without an open connection.
    // The host is a driver, not the Driver Manager, so it returns the
    // reference default for a defined but inapplicable other-character
    // InfoType: the empty string with no diagnostic.
    let (code, bytes, length) = get_info(dbc, SQL_ODBC_VER, 256, false);
    assert_eq!((code, length), (SQL_SUCCESS, 0));
    assert_eq!(text_bytes(&bytes), b"");
    assert_eq!(
        get_diag_field(SQL_HANDLE_DBC, dbc),
        (SQL_SUCCESS, 0),
        "SQL_ODBC_VER succeeds before connect without a diagnostic"
    );

    assert_eq!(get_info(dbc, SQL_DBMS_NAME, 256, false).0, SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_DBC, dbc, "08003", "get_info before connect");

    // Defaults and range errors are not host-owned, so they also require an
    // open connection (the DM's pre-connect probe only reaches the host-owned
    // values above).
    assert_eq!(get_info(dbc, SQL_ROW_UPDATES, 256, false).0, SQL_ERROR);
    expect_sqlstate(
        SQL_HANDLE_DBC,
        dbc,
        "08003",
        "get_info default before connect",
    );
    assert_eq!(get_info(dbc, 999, 256, false).0, SQL_ERROR);
    expect_sqlstate(
        SQL_HANDLE_DBC,
        dbc,
        "08003",
        "get_info reserved before connect",
    );

    connect(dbc);

    // SQL_DRIVER_NAME is the driver DLL name; StringLengthPtr excludes the
    // terminator.
    let (code, bytes, length) = get_info(dbc, SQL_DRIVER_NAME, 256, false);
    assert_eq!(code, SQL_SUCCESS);
    assert_eq!(length, 13);
    assert_eq!(text_bytes(&bytes), b"flex_odbc.dll");

    // SQL_DRIVER_VER is the crate version in ##.##.#### form.
    let (code, bytes, length) = get_info(dbc, SQL_DRIVER_VER, 256, false);
    assert_eq!((code, length), (SQL_SUCCESS, 10));
    assert_eq!(text_bytes(&bytes), b"00.01.0000");

    // SQL_DRIVER_ODBC_VER is the ODBC 3.5 conformance target.
    let (code, bytes, length) = get_info(dbc, SQL_DRIVER_ODBC_VER, 256, false);
    assert_eq!((code, length), (SQL_SUCCESS, 5));
    assert_eq!(text_bytes(&bytes), b"03.50");

    // SQL_GETDATA_EXTENSIONS is an SQLUINTEGER bitmask; BufferLength is
    // ignored and the reported length is the C width.
    let (code, bytes, length) = get_info(dbc, SQL_GETDATA_EXTENSIONS, 4, false);
    assert_eq!((code, length), (SQL_SUCCESS, 4));
    assert_eq!(
        u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]),
        SQL_GD_ANY_COLUMN | SQL_GD_ANY_ORDER
    );

    // SQL_MAX_CONCURRENT_ACTIVITIES and its alias SQL_ACTIVE_STATEMENTS share
    // InfoType 1 and are SQLUSMALLINT.
    for info_type in [SQL_MAX_CONCURRENT_ACTIVITIES, SQL_ACTIVE_STATEMENTS] {
        let (code, bytes, length) = get_info(dbc, info_type, 2, false);
        assert_eq!((code, length), (SQL_SUCCESS, 2));
        assert_eq!(u16::from_le_bytes([bytes[0], bytes[1]]), 1);
    }

    // A defined but inapplicable InfoType returns the reference default at
    // the C width it names: "N" for Y/N character, the empty string for other
    // character, and 0 at 2, 4, or 8 bytes for the numeric formats.
    let (code, bytes, length) = get_info(dbc, SQL_ROW_UPDATES, 256, false);
    assert_eq!((code, length), (SQL_SUCCESS, 1));
    assert_eq!(text_bytes(&bytes), b"N");

    let (code, bytes, length) = get_info(dbc, SQL_SEARCH_PATTERN_ESCAPE, 256, false);
    assert_eq!((code, length), (SQL_SUCCESS, 0));
    assert_eq!(text_bytes(&bytes), b"");

    let (code, bytes, length) = get_info(dbc, SQL_MAX_DRIVER_CONNECTIONS, 2, false);
    assert_eq!((code, length), (SQL_SUCCESS, 2));
    assert_eq!(u16::from_le_bytes([bytes[0], bytes[1]]), 0);

    let (code, bytes, length) = get_info(dbc, SQL_STRING_FUNCTIONS, 4, false);
    assert_eq!((code, length), (SQL_SUCCESS, 4));
    assert_eq!(
        u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]),
        0
    );

    // SQL_ASYNC_MODE is a plain SQLUINTEGER (not in the reference's fallback
    // table); the architect decision returns 0 at 4 bytes.
    let (code, bytes, length) = get_info(dbc, SQL_ASYNC_MODE, 4, false);
    assert_eq!((code, length), (SQL_SUCCESS, 4));
    assert_eq!(
        u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]),
        0
    );

    // SQL_DRIVER_HDBC is SQLULEN: 0 at 8 bytes on x64 (direct FFI; the DM
    // implements this type itself).
    let (code, bytes, length) = get_info(dbc, SQL_DRIVER_HDBC, 8, false);
    assert_eq!((code, length), (SQL_SUCCESS, 8));
    assert_eq!(
        usize::from_le_bytes([
            bytes[0], bytes[1], bytes[2], bytes[3], bytes[4], bytes[5], bytes[6], bytes[7],
        ]),
        0
    );

    // Numeric output ignores BufferLength, including a negative value.
    let (code, _, length) = get_info(dbc, SQL_DRIVER_HDBC, -1, false);
    assert_eq!((code, length), (SQL_SUCCESS, 8));

    // The wide form writes the SQLULEN default identically and ignores
    // BufferLength; only character output counts bytes.
    let mut size_value: SQLULEN = 1;
    let mut wide_length: SQLSMALLINT = 0;
    // SAFETY: the connection handle is live, the destination is an SQLULEN,
    // and the length pointer is valid.
    let code = unsafe {
        SQLGetInfoW(
            dbc,
            SQL_DRIVER_HDBC,
            (&mut size_value as *mut SQLULEN).cast(),
            3,
            &mut wide_length,
        )
    };
    assert_eq!((code, size_value, wide_length), (SQL_SUCCESS, 0, 8));

    // SQL_DBMS_NAME and SQL_DBMS_VER come from the sidecar.
    let (code, bytes, length) = get_info(dbc, SQL_DBMS_NAME, 256, false);
    assert_eq!((code, length), (SQL_SUCCESS, 20));
    assert_eq!(text_bytes(&bytes), b"Microsoft SQL Server");

    let (code, bytes, length) = get_info(dbc, SQL_DBMS_VER, 256, false);
    assert_eq!((code, length), (SQL_SUCCESS, 10));
    assert_eq!(text_bytes(&bytes), b"16.00.4245");

    // A too-small buffer keeps BufferLength - 1 bytes, terminates, reports the
    // untruncated ANSI length, and carries 01004.
    let (code, bytes, length) = get_info(dbc, SQL_DRIVER_NAME, 4, false);
    assert_eq!(code, SQL_SUCCESS_WITH_INFO);
    assert_eq!(length, 13);
    assert_eq!(&bytes[..4], b"fle\0");
    expect_sqlstate(SQL_HANDLE_DBC, dbc, "01004", "get_info truncation");

    // BufferLength 0 writes no text and is SQL_SUCCESS without a diagnostic.
    let (code, bytes, length) = get_info(dbc, SQL_DRIVER_NAME, 0, false);
    assert_eq!((code, length), (SQL_SUCCESS, 13));
    assert!(bytes.is_empty());
    assert_eq!(
        get_diag_field(SQL_HANDLE_DBC, dbc),
        (SQL_SUCCESS, 0),
        "a zero-length buffer is not truncation"
    );

    // A null InfoValuePtr writes no value but still reports the length.
    let (code, bytes, length) = get_info(dbc, SQL_DRIVER_NAME, 256, true);
    assert_eq!((code, length), (SQL_SUCCESS, 13));
    assert!(bytes.is_empty());

    // An ODBC-reserved value ODBC 3.5 does not define is HY096: 999 is in the
    // reserved low block and 10023 is a later ODBC version's type.
    for info_type in [999, 10023, 19999] {
        assert_eq!(get_info(dbc, info_type, 256, false).0, SQL_ERROR);
        expect_sqlstate(
            SQL_HANDLE_DBC,
            dbc,
            "HY096",
            "reserved, undefined info type",
        );
    }

    // A driver-specific value the driver does not support is HYC00.
    for info_type in [1000, 9999, 20000] {
        assert_eq!(get_info(dbc, info_type, 256, false).0, SQL_ERROR);
        expect_sqlstate(
            SQL_HANDLE_DBC,
            dbc,
            "HYC00",
            "unsupported driver-specific info type",
        );
    }

    // A negative buffer length is HY090 for character output with a real
    // value pointer.
    assert_eq!(get_info(dbc, SQL_DRIVER_NAME, -1, false).0, SQL_ERROR);
    expect_sqlstate(
        SQL_HANDLE_DBC,
        dbc,
        "HY090",
        "negative get_info buffer length",
    );

    // `BufferLength` is ignored for numeric output and for a null
    // `InfoValuePtr`, so a negative value is not an error on those paths.
    let (code, bytes, length) = get_info(dbc, SQL_MAX_CONCURRENT_ACTIVITIES, -1, false);
    assert_eq!((code, length), (SQL_SUCCESS, 2));
    assert_eq!(u16::from_le_bytes([bytes[0], bytes[1]]), 1);

    let (code, bytes, length) = get_info(dbc, SQL_DRIVER_NAME, -1, true);
    assert_eq!((code, length), (SQL_SUCCESS, 13));
    assert!(bytes.is_empty());

    assert_eq!(disconnect(dbc), SQL_SUCCESS);
    assert_eq!(get_info(dbc, SQL_DRIVER_NAME, 256, false).0, SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_DBC, dbc, "08003", "get_info after disconnect");

    // SQL_ODBC_VER stays answerable after a later disconnect with the same
    // empty-text default.
    let (code, bytes, length) = get_info(dbc, SQL_ODBC_VER, 256, false);
    assert_eq!((code, length), (SQL_SUCCESS, 0));
    assert_eq!(text_bytes(&bytes), b"");
    assert_eq!(
        get_diag_field(SQL_HANDLE_DBC, dbc),
        (SQL_SUCCESS, 0),
        "SQL_ODBC_VER succeeds after disconnect without a diagnostic"
    );

    // The other host-owned values and the forwarded values are 08003 after a
    // later disconnect.
    assert_eq!(get_info(dbc, SQL_DRIVER_ODBC_VER, 256, false).0, SQL_ERROR);
    expect_sqlstate(
        SQL_HANDLE_DBC,
        dbc,
        "08003",
        "SQL_DRIVER_ODBC_VER after disconnect",
    );
    assert_eq!(get_info(dbc, SQL_DBMS_NAME, 256, false).0, SQL_ERROR);
    expect_sqlstate(
        SQL_HANDLE_DBC,
        dbc,
        "08003",
        "get_info forwarded value after disconnect",
    );

    // Defaults are not host-owned, so they require a connection again after a
    // later disconnect.
    assert_eq!(get_info(dbc, SQL_ROW_UPDATES, 256, false).0, SQL_ERROR);
    expect_sqlstate(
        SQL_HANDLE_DBC,
        dbc,
        "08003",
        "get_info default after disconnect",
    );

    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free dbc");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free env");

    // A null connection handle is rejected without touching the buffer.
    assert_eq!(
        get_info(std::ptr::null_mut(), SQL_DRIVER_NAME, 256, false).0,
        SQL_INVALID_HANDLE
    );

    // --- A sidecar failure reply maps to its SQLSTATE ---
    config.set_mode("get-info-fail");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    assert_eq!(get_info(dbc, SQL_DBMS_NAME, 256, false).0, SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_DBC, dbc, "HY000", "get_info failure reply");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free dbc after failure");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free env after failure");
    config.clear_mode();

    // --- A success reply with no value is a malformed protocol reply ---
    config.set_mode("get-info-malformed");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    assert_eq!(get_info(dbc, SQL_DBMS_NAME, 256, false).0, SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_DBC, dbc, "HY000", "get_info malformed reply");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free dbc after malformed");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free env after malformed");
    config.clear_mode();

    // --- A transport failure is 08S01 and shuts the sidecar down ---
    config.set_mode("die-after-connect");
    let env = alloc_env();
    let pid = config.read_pid();
    let dbc = alloc_connect(env);
    connect(dbc);
    assert_eq!(get_info(dbc, SQL_DBMS_NAME, 256, false).0, SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_DBC, dbc, "08S01", "get_info transport failure");
    assert!(
        process_exited(pid),
        "a get_info transport failure must shut the sidecar down"
    );
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free dbc after transport");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free env after transport");
    config.clear_mode();
}
