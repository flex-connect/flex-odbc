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
    assert_eq!(get_info(dbc, SQL_DBMS_NAME, 256, false).0, SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_DBC, dbc, "08003", "get_info before connect");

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
    assert_eq!(text_bytes(&bytes), b"03.52");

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

    // An unimplemented InfoType is HYC00.
    assert_eq!(get_info(dbc, 9999, 256, false).0, SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_DBC, dbc, "HYC00", "unsupported info type");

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
