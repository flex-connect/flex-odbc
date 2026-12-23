//! SDK conformance: host-defined `SQLGetInfo` values and buffer semantics.
//!
//! The captured `get_info_*` scenarios replay through the golden suite and
//! assert only the return code and SQLSTATE. This file pins the values and
//! pointer rules the SQL Server capture cannot portably assert, plus the
//! direct-FFI error paths the Driver Manager screens.

#![allow(clippy::too_many_lines)]

use flex_odbc_test_harness::*;
use flex_odbc_test_support::DriverConfigFixture;

/// The ODBC 3.5 InfoType ids the SDK does not export yet (Windows SDK
/// `sql.h` values).
const SQL_IDENTIFIER_CASE: SQLUSMALLINT = 28;
const SQL_MULT_RESULT_SETS: SQLUSMALLINT = 36;
const SQL_CORRELATION_NAME: SQLUSMALLINT = 74;
const SQL_QUOTED_IDENTIFIER_CASE: SQLUSMALLINT = 93;
const SQL_MAX_STATEMENT_LEN: SQLUSMALLINT = 105;
const SQL_SQL92_PREDICATES: SQLUSMALLINT = 160;
const SQL_AGGREGATE_FUNCTIONS: SQLUSMALLINT = 169;

/// `SQL_GD_BLOCK` from the Windows SDK `sql.h`; local until the SDK exports it.
const SQL_GD_BLOCK: SQLUINTEGER = 0x4;
/// `SQL_GD_OUTPUT_PARAMS` from the Windows SDK `sql.h`; local until the SDK
/// exports it. The host supports streamed output parameters.
const SQL_GD_OUTPUT_PARAMS: SQLUINTEGER = 0x10;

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

/// A SQL-92 Entry driver supports every listed aggregate option, so the
/// SQLUINTEGER bitmask is `SQL_AF_ALL` (0x7F = 127), not a subset.
#[test]
fn get_info_aggregate_functions_is_sql_af_all() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (code, bytes, length) = get_info(dbc, SQL_AGGREGATE_FUNCTIONS, 4, false);
    assert_eq!((code, length), (SQL_SUCCESS, 4));
    assert_eq!(
        u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]),
        127
    );
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}

/// `SQL_MAX_STATEMENT_LEN` is one driver-wide character count: 33,521,664, the
/// statement-text cap in `SQLWCHAR` units, not the ANSI byte count.
#[test]
fn get_info_max_statement_len_is_driver_wide() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (code, bytes, length) = get_info(dbc, SQL_MAX_STATEMENT_LEN, 4, false);
    assert_eq!((code, length), (SQL_SUCCESS, 4));
    assert_eq!(
        u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]),
        33_521_664
    );
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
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

    // Host-owned capability values are available before the first connect.
    let (code, bytes, length) = get_info(dbc, SQL_STRING_FUNCTIONS, 4, false);
    assert_eq!((code, length), (SQL_SUCCESS, 4));
    assert_eq!(
        u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]),
        SQL_FN_STR_CONCAT
            | SQL_FN_STR_LENGTH
            | SQL_FN_STR_LCASE
            | SQL_FN_STR_SUBSTRING
            | SQL_FN_STR_UCASE
    );
    let (code, bytes, length) = get_info(dbc, SQL_CATALOG_TERM, 256, false);
    assert_eq!((code, length), (SQL_SUCCESS, 7));
    assert_eq!(text_bytes(&bytes), b"catalog");

    // SQL_ODBC_VER is the only value answerable both before the first connect
    // and after a later disconnect. The host is a driver, not the Driver
    // Manager, so it returns the reference default for a defined but
    // inapplicable other-character InfoType: the empty string with no
    // diagnostic. (The host-owned capability values are also answerable before
    // connect, but they are 08003 after a disconnect.)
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
    assert_eq!(text_bytes(&bytes), b"00.01.0001");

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
        SQL_GD_ANY_COLUMN | SQL_GD_ANY_ORDER | SQL_GD_BLOCK | SQL_GD_OUTPUT_PARAMS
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

    // The catalog escape character is a backslash, so `_` and `%` can be
    // matched literally in a search pattern.
    let (code, bytes, length) = get_info(dbc, SQL_SEARCH_PATTERN_ESCAPE, 256, false);
    assert_eq!((code, length), (SQL_SUCCESS, 1));
    assert_eq!(text_bytes(&bytes), b"\\");

    let (code, bytes, length) = get_info(dbc, SQL_MAX_DRIVER_CONNECTIONS, 2, false);
    assert_eq!((code, length), (SQL_SUCCESS, 2));
    assert_eq!(u16::from_le_bytes([bytes[0], bytes[1]]), 0);

    // The capability InfoTypes report the host-designed ANSI-sidecar defaults
    // instead of the reference's inapplicable default. SQLUSMALLINT rows read
    // 2 bytes and report 2.
    for (info_type, expected) in [
        (SQL_GROUP_BY, 3u16),
        (SQL_MAX_COLUMNS_IN_GROUP_BY, 64),
        (SQL_MAX_COLUMNS_IN_ORDER_BY, 64),
        (SQL_MAX_COLUMNS_IN_SELECT, 255),
        (SQL_MAX_IDENTIFIER_LEN, 128),
        (SQL_CATALOG_LOCATION, 1),
        (SQL_MAX_CATALOG_NAME_LEN, 128),
        (SQL_MAX_SCHEMA_NAME_LEN, 128),
        (SQL_MAX_TABLE_NAME_LEN, 128),
        (SQL_MAX_COLUMN_NAME_LEN, 128),
        // Valid enumerated values consistent with SQL_SC_SQL92_ENTRY.
        (SQL_IDENTIFIER_CASE, 4),
        (SQL_CORRELATION_NAME, 2),
        (SQL_QUOTED_IDENTIFIER_CASE, 3),
    ] {
        let (code, bytes, length) = get_info(dbc, info_type, 2, false);
        assert_eq!((code, length), (SQL_SUCCESS, 2));
        assert_eq!(u16::from_le_bytes([bytes[0], bytes[1]]), expected);
    }

    // SQLUINTEGER bitmask and plain rows read 4 bytes and report 4.
    for (info_type, expected) in [
        (SQL_OJ_CAPABILITIES, 63u32),
        (SQL_SQL92_RELATIONAL_JOIN_OPERATORS, 346),
        (SQL_SQL92_VALUE_EXPRESSIONS, 15),
        (SQL_CONVERT_FUNCTIONS, 2),
        (SQL_CONVERT_BIGINT, 14_709_759),
        (SQL_CONVERT_BINARY, 265_216),
        (SQL_CONVERT_BIT, 14_709_759),
        (SQL_CONVERT_CHAR, 14_939_135),
        (SQL_CONVERT_DATE, 14_844_673),
        (SQL_CONVERT_DECIMAL, 14_709_759),
        (SQL_CONVERT_DOUBLE, 14_709_759),
        (SQL_CONVERT_FLOAT, 14_709_759),
        (SQL_CONVERT_INTEGER, 14_709_759),
        (SQL_CONVERT_LONGVARCHAR, 14_939_135),
        (SQL_CONVERT_NUMERIC, 14_709_759),
        (SQL_CONVERT_REAL, 14_709_759),
        (SQL_CONVERT_SMALLINT, 14_709_759),
        (SQL_CONVERT_TIME, 14_877_441),
        (SQL_CONVERT_TIMESTAMP, 14_910_209),
        (SQL_CONVERT_TINYINT, 14_709_759),
        (SQL_CONVERT_VARBINARY, 265_216),
        (SQL_CONVERT_VARCHAR, 14_939_135),
        (SQL_CONVERT_LONGVARBINARY, 265_216),
        (SQL_CONVERT_WCHAR, 14_939_135),
        (SQL_CONVERT_INTERVAL_DAY_TIME, 1_048_576),
        (SQL_CONVERT_INTERVAL_YEAR_MONTH, 524_288),
        (SQL_CONVERT_WLONGVARCHAR, 14_939_135),
        (SQL_CONVERT_WVARCHAR, 14_939_135),
        (SQL_CONVERT_GUID, 31_458_049),
        (SQL_STRING_FUNCTIONS, 6_225),
        (SQL_NUMERIC_FUNCTIONS, 4_200_993),
        (SQL_TIMEDATE_FUNCTIONS, 1_998_116),
        (SQL_SYSTEM_FUNCTIONS, 4),
        (SQL_TIMEDATE_ADD_INTERVALS, 350),
        (SQL_TIMEDATE_DIFF_INTERVALS, 350),
        (SQL_SQL_CONFORMANCE, 1),
        (SQL_ODBC_INTERFACE_CONFORMANCE, 1),
        (SQL_CATALOG_USAGE, 5),
        (SQL_SCHEMA_USAGE, 5),
        // SQL-92 Entry capabilities and the driver-wide character cap.
        (SQL_AGGREGATE_FUNCTIONS, 127),
        (SQL_SQL92_PREDICATES, 16_135),
        (SQL_MAX_STATEMENT_LEN, 33_521_664),
    ] {
        let (code, bytes, length) = get_info(dbc, info_type, 4, false);
        assert_eq!((code, length), (SQL_SUCCESS, 4));
        assert_eq!(
            u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]),
            expected
        );
    }

    // Character rows use a 256-byte buffer and report the untruncated ANSI
    // byte count.
    for (info_type, expected) in [
        (SQL_COLUMN_ALIAS, &b"Y"[..]),
        (SQL_IDENTIFIER_QUOTE_CHAR, &b"\""[..]),
        (SQL_ORDER_BY_COLUMNS_IN_SELECT, &b"N"[..]),
        (SQL_MULT_RESULT_SETS, &b"Y"[..]),
        (SQL_CATALOG_NAME, &b"Y"[..]),
        (SQL_CATALOG_NAME_SEPARATOR, &b"."[..]),
        (SQL_CATALOG_TERM, &b"catalog"[..]),
        (SQL_SCHEMA_TERM, &b"schema"[..]),
        (SQL_TABLE_TERM, &b"table"[..]),
    ] {
        let (code, bytes, length) = get_info(dbc, info_type, 256, false);
        assert_eq!(code, SQL_SUCCESS);
        assert_eq!(length as usize, expected.len());
        assert_eq!(text_bytes(&bytes), expected);
    }

    // SQL_ASYNC_MODE is a host-local SQLUINTEGER: statement-level async is
    // supported (`SQL_AM_STATEMENT` = 2) at 4 bytes.
    let (code, bytes, length) = get_info(dbc, SQL_ASYNC_MODE, 4, false);
    assert_eq!((code, length), (SQL_SUCCESS, 4));
    assert_eq!(
        u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]),
        SQL_AM_STATEMENT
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

    // Capability values are host-owned as well, so they are 08003 after a
    // later disconnect.
    assert_eq!(get_info(dbc, SQL_STRING_FUNCTIONS, 4, false).0, SQL_ERROR);
    expect_sqlstate(
        SQL_HANDLE_DBC,
        dbc,
        "08003",
        "get_info capability value after disconnect",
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

fn mock_sidecar_path() -> &'static std::path::Path {
    std::path::Path::new(env!("CARGO_BIN_EXE_flex-odbc-mock-sidecar"))
}

fn report_count(report: &str, line: &str) -> usize {
    report
        .lines()
        .filter(|candidate| *candidate == line)
        .count()
}

fn assert_u16_info(dbc: SQLHDBC, info_type: SQLUSMALLINT, expected: u16) {
    let (code, bytes, length) = get_info(dbc, info_type, 2, false);
    assert_eq!((code, length), (SQL_SUCCESS, 2));
    assert_eq!(u16::from_le_bytes([bytes[0], bytes[1]]), expected);
}

fn assert_u32_info(dbc: SQLHDBC, info_type: SQLUSMALLINT, expected: u32) {
    let (code, bytes, length) = get_info(dbc, info_type, 4, false);
    assert_eq!((code, length), (SQL_SUCCESS, 4));
    assert_eq!(
        u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]),
        expected
    );
}

fn assert_text_info(dbc: SQLHDBC, info_type: SQLUSMALLINT, expected: &[u8]) {
    let (code, bytes, length) = get_info(dbc, info_type, 256, false);
    assert_eq!(code, SQL_SUCCESS);
    assert_eq!(length as usize, expected.len());
    assert_eq!(text_bytes(&bytes), expected);
}

/// The default mock advertises the bit with an empty list, so the host
/// built-in defaults apply everywhere.
#[test]
fn get_info_hello_advertisement_defaults() {
    let _sidecar = SidecarConfig::new(mock_sidecar_path());
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);

    assert_u16_info(dbc, SQL_GROUP_BY, 3);
    assert_u16_info(dbc, SQL_MAX_TABLE_NAME_LEN, 128);
    assert_text_info(dbc, SQL_CATALOG_TERM, b"catalog");

    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}

#[test]
fn get_info_hello_advertisement_values_and_lifetime() {
    let sidecar = SidecarConfig::new(mock_sidecar_path());
    sidecar.set_env(
        "MOCK_SIDECAR_GET_INFO_VALUES",
        "SQL_GROUP_BY=1,SQL_CATALOG_TERM=db,SQL_COLUMN_ALIAS=N,SQL_MAX_TABLE_NAME_LEN=64",
    );

    let env = alloc_env();
    let dbc = alloc_connect(env);

    // Host-owned advertised values answer on an allocated-but-never-connected
    // DBC, like the host defaults and the override map.
    assert_u16_info(dbc, SQL_GROUP_BY, 1);
    assert_u16_info(dbc, SQL_MAX_TABLE_NAME_LEN, 64);
    assert_text_info(dbc, SQL_CATALOG_TERM, b"db");
    assert_text_info(dbc, SQL_COLUMN_ALIAS, b"N");

    connect(dbc);
    assert_u16_info(dbc, SQL_GROUP_BY, 1);
    assert_text_info(dbc, SQL_CATALOG_TERM, b"db");

    // SQLGetInfoW writes the same advertised text as UTF-16LE with byte
    // counts, and numeric output at the InfoType's ANSI width.
    let mut wide_text = [0u8; 32];
    let mut wide_length: SQLSMALLINT = -7;
    // SAFETY: the connection handle is live, the buffer is writable for 32
    // bytes, and the length pointer is valid.
    let code = unsafe {
        SQLGetInfoW(
            dbc,
            SQL_CATALOG_TERM,
            wide_text.as_mut_ptr().cast(),
            32,
            &mut wide_length,
        )
    };
    assert_eq!((code, wide_length), (SQL_SUCCESS, 4));
    assert_eq!(&wide_text[..6], &[b'd', 0, b'b', 0, 0, 0]);

    let mut wide_number = [0u8; 2];
    let mut wide_length: SQLSMALLINT = -7;
    // SAFETY: the connection handle is live, the destination is an
    // SQLUSMALLINT, and the length pointer is valid.
    let code = unsafe {
        SQLGetInfoW(
            dbc,
            SQL_GROUP_BY,
            wide_number.as_mut_ptr().cast(),
            2,
            &mut wide_length,
        )
    };
    assert_eq!((code, wide_length), (SQL_SUCCESS, 2));
    assert_eq!(u16::from_le_bytes(wide_number), 1);

    // The advertisement is environment configuration: it does not change the
    // connection rule, so a capability value is 08003 after disconnect.
    assert_eq!(disconnect(dbc), SQL_SUCCESS);
    assert_eq!(get_info(dbc, SQL_GROUP_BY, 2, false).0, SQL_ERROR);
    expect_sqlstate(
        SQL_HANDLE_DBC,
        dbc,
        "08003",
        "advertised value after disconnect",
    );

    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}

#[test]
fn get_info_override_beats_hello_advertisement() {
    let sidecar = SidecarConfig::new(mock_sidecar_path());
    sidecar.set_env(
        "MOCK_SIDECAR_GET_INFO_VALUES",
        "SQL_GROUP_BY=1,SQL_CATALOG_TERM=db",
    );
    sidecar.set_driver_value("SqlGetInfo.SQL_GROUP_BY", "2");

    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);

    // The ODBCINST override is highest; an id with no override still takes
    // the advertised value.
    assert_u16_info(dbc, SQL_GROUP_BY, 2);
    assert_text_info(dbc, SQL_CATALOG_TERM, b"db");

    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}

#[test]
fn get_info_withheld_advertisement_ignores_the_list_without_a_request() {
    let sidecar = SidecarConfig::new(mock_sidecar_path());
    sidecar.set_env("MOCK_SIDECAR_GET_INFO_VALUES", "SQL_GROUP_BY=1");
    sidecar.set_env("MOCK_SIDECAR_WITHHOLD_GET_INFO_VALUES", "1");

    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    assert_u16_info(dbc, SQL_GROUP_BY, 3);
    assert_text_info(dbc, SQL_CATALOG_TERM, b"catalog");

    assert_eq!(
        report_count(&sidecar.reported(), "request get_info"),
        0,
        "host-owned capability values never cross the wire"
    );

    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}

#[test]
fn get_info_malformed_hello_advertisement_entries_are_absent() {
    for case in [
        "non-advertisable",
        "wrong-variant",
        "out-of-width",
        "missing-value",
        "duplicate",
        "bad-yes-no",
        "long-text",
        "name-len-over-128",
        "txn-capable",
        "driver-name",
    ] {
        let sidecar = SidecarConfig::new(mock_sidecar_path());
        sidecar.set_env("MOCK_SIDECAR_GET_INFO_VALUES_MALFORMED", case);
        let env = alloc_env();
        let dbc = alloc_connect(env);
        connect(dbc);

        match case {
            "non-advertisable" => assert_u32_info(dbc, SQL_SQL_CONFORMANCE, 1),
            "wrong-variant" | "out-of-width" | "missing-value" | "duplicate" => {
                assert_u16_info(dbc, SQL_GROUP_BY, 3);
            }
            "bad-yes-no" => assert_text_info(dbc, SQL_COLUMN_ALIAS, b"Y"),
            "long-text" => assert_text_info(dbc, SQL_CATALOG_TERM, b"catalog"),
            "name-len-over-128" => assert_u16_info(dbc, SQL_MAX_TABLE_NAME_LEN, 128),
            "txn-capable" => assert_u16_info(dbc, 46, 0),
            "driver-name" => assert_text_info(dbc, SQL_DRIVER_NAME, b"flex_odbc.dll"),
            other => panic!("unexpected malformed case {other}"),
        }

        expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
        expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
    }
}

#[test]
fn get_info_unknown_malformed_hello_entry_keeps_the_reserved_range() {
    let sidecar = SidecarConfig::new(mock_sidecar_path());
    sidecar.set_env("MOCK_SIDECAR_GET_INFO_VALUES_MALFORMED", "unknown");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);

    assert_eq!(get_info(dbc, 180, 4, false).0, SQL_ERROR);
    expect_sqlstate(
        SQL_HANDLE_DBC,
        dbc,
        "HY096",
        "unknown advertised id stays in the reserved range",
    );

    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}

#[test]
fn get_info_host_only_environment_returns_the_defaults() {
    let _config = DriverConfigFixture::empty();
    let env = alloc_env();
    let dbc = alloc_connect(env);

    assert_u16_info(dbc, SQL_GROUP_BY, 3);
    assert_u16_info(dbc, SQL_MAX_TABLE_NAME_LEN, 128);
    assert_text_info(dbc, SQL_CATALOG_TERM, b"catalog");

    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}

#[test]
fn get_info_txn_capable_default_mock_answers_zero_and_caches() {
    let sidecar = SidecarConfig::new(mock_sidecar_path());
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);

    let before = report_count(&sidecar.reported(), "request get_info");
    assert_u16_info(dbc, SQL_TXN_CAPABLE, 0);
    assert_eq!(
        report_count(&sidecar.reported(), "request get_info"),
        before + 1,
        "the first SQL_TXN_CAPABLE read sends get_info"
    );

    // A second read reuses the cache and sends no request.
    assert_u16_info(dbc, SQL_TXN_CAPABLE, 0);
    assert_eq!(
        report_count(&sidecar.reported(), "request get_info"),
        before + 1,
        "the cached SQL_TXN_CAPABLE sends no request"
    );

    // SQLGetInfoW writes the same 2-byte numeric value.
    let mut wide_number = [0u8; 2];
    let mut wide_length: SQLSMALLINT = -7;
    // SAFETY: the connection handle is live, the destination is an
    // SQLUSMALLINT, and the length pointer is valid.
    let code = unsafe {
        SQLGetInfoW(
            dbc,
            SQL_TXN_CAPABLE,
            wide_number.as_mut_ptr().cast(),
            2,
            &mut wide_length,
        )
    };
    assert_eq!((code, wide_length), (SQL_SUCCESS, 2));
    assert_eq!(u16::from_le_bytes(wide_number), 0);
    assert_eq!(
        report_count(&sidecar.reported(), "request get_info"),
        before + 1,
        "the wide form reuses the cache"
    );

    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}

#[test]
fn get_info_txn_capable_withheld_bit_falls_back_without_a_request() {
    let sidecar = SidecarConfig::new(mock_sidecar_path());
    sidecar.set_env("MOCK_SIDECAR_WITHHOLD_TXN_CAPABLE", "1");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);

    let before = report_count(&sidecar.reported(), "request get_info");
    assert_u16_info(dbc, SQL_TXN_CAPABLE, 0);
    assert_eq!(
        report_count(&sidecar.reported(), "request get_info"),
        before,
        "the fallback sends no get_info request"
    );

    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}

#[test]
fn get_info_txn_capable_value_comes_from_the_sidecar() {
    let sidecar = SidecarConfig::new(mock_sidecar_path());
    sidecar.set_env("MOCK_SIDECAR_TXN_CAPABLE", "2");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);

    assert_u16_info(dbc, SQL_TXN_CAPABLE, 2);

    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}

#[test]
fn get_info_txn_capable_override_beats_the_sidecar_value() {
    let sidecar = SidecarConfig::new(mock_sidecar_path());
    sidecar.set_env("MOCK_SIDECAR_TXN_CAPABLE", "2");
    sidecar.set_driver_value("SqlGetInfo.SQL_TXN_CAPABLE", "1");
    let env = alloc_env();
    let dbc = alloc_connect(env);

    // The override does not relax the connection rule.
    assert_eq!(get_info(dbc, SQL_TXN_CAPABLE, 2, false).0, SQL_ERROR);
    expect_sqlstate(
        SQL_HANDLE_DBC,
        dbc,
        "08003",
        "SQL_TXN_CAPABLE override before connect",
    );

    connect(dbc);
    let before = report_count(&sidecar.reported(), "request get_info");
    assert_u16_info(dbc, SQL_TXN_CAPABLE, 1);
    assert_eq!(
        report_count(&sidecar.reported(), "request get_info"),
        before,
        "the override beats the sidecar value without a request"
    );

    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}

#[test]
fn get_info_txn_capable_malformed_replies_are_hy000() {
    for case in ["text", "missing", "out-of-range"] {
        let sidecar = SidecarConfig::new(mock_sidecar_path());
        sidecar.set_env("MOCK_SIDECAR_TXN_CAPABLE_MALFORMED", case);
        let env = alloc_env();
        let dbc = alloc_connect(env);
        connect(dbc);

        assert_eq!(get_info(dbc, SQL_TXN_CAPABLE, 2, false).0, SQL_ERROR);
        expect_sqlstate(
            SQL_HANDLE_DBC,
            dbc,
            "HY000",
            "malformed SQL_TXN_CAPABLE reply",
        );

        expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
        expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
    }
}

#[test]
fn get_info_txn_capable_failure_switch_maps_its_sqlstate() {
    let sidecar = SidecarConfig::new(mock_sidecar_path());
    sidecar.set_env("MOCK_SIDECAR_TXN_CAPABLE_FAIL_SQLSTATE", "HYC00");
    sidecar.set_env(
        "MOCK_SIDECAR_TXN_CAPABLE_FAIL_MESSAGE",
        "txn capable unavailable",
    );
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);

    assert_eq!(get_info(dbc, SQL_TXN_CAPABLE, 2, false).0, SQL_ERROR);
    expect_sqlstate(
        SQL_HANDLE_DBC,
        dbc,
        "HYC00",
        "SQL_TXN_CAPABLE failure switch",
    );

    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}

#[test]
fn get_info_txn_capable_requires_an_open_connection() {
    let _sidecar = SidecarConfig::new(mock_sidecar_path());
    let env = alloc_env();
    let dbc = alloc_connect(env);

    assert_eq!(get_info(dbc, SQL_TXN_CAPABLE, 2, false).0, SQL_ERROR);
    expect_sqlstate(
        SQL_HANDLE_DBC,
        dbc,
        "08003",
        "SQL_TXN_CAPABLE before connect",
    );

    connect(dbc);
    assert_u16_info(dbc, SQL_TXN_CAPABLE, 0);
    assert_eq!(disconnect(dbc), SQL_SUCCESS);
    assert_eq!(get_info(dbc, SQL_TXN_CAPABLE, 2, false).0, SQL_ERROR);
    expect_sqlstate(
        SQL_HANDLE_DBC,
        dbc,
        "08003",
        "SQL_TXN_CAPABLE after disconnect",
    );

    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}

#[test]
fn get_info_txn_capable_host_only_environment_is_08003() {
    let _config = DriverConfigFixture::empty();
    let env = alloc_env();
    let dbc = alloc_connect(env);

    assert_eq!(get_info(dbc, SQL_TXN_CAPABLE, 2, false).0, SQL_ERROR);
    expect_sqlstate(
        SQL_HANDLE_DBC,
        dbc,
        "08003",
        "SQL_TXN_CAPABLE on a host-only environment",
    );

    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}

#[test]
fn get_info_txn_capable_switches_beat_the_global_get_info_modes() {
    let sidecar = SidecarConfig::new(mock_sidecar_path());
    sidecar.set_mode("get-info-fail");
    sidecar.set_env("MOCK_SIDECAR_TXN_CAPABLE", "2");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);

    assert_u16_info(dbc, SQL_TXN_CAPABLE, 2);
    // The global mode still applies to other InfoTypes.
    assert_eq!(get_info(dbc, SQL_DBMS_NAME, 256, false).0, SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_DBC, dbc, "HY000", "global get-info-fail");

    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}

#[test]
fn get_info_txn_capable_failure_switch_beats_global_malformed_mode() {
    let sidecar = SidecarConfig::new(mock_sidecar_path());
    sidecar.set_mode("get-info-malformed");
    sidecar.set_env("MOCK_SIDECAR_TXN_CAPABLE_FAIL_SQLSTATE", "HYC00");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);

    assert_eq!(get_info(dbc, SQL_TXN_CAPABLE, 2, false).0, SQL_ERROR);
    expect_sqlstate(
        SQL_HANDLE_DBC,
        dbc,
        "HYC00",
        "SQL_TXN_CAPABLE failure switch beats global malformed mode",
    );

    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}

#[test]
fn get_info_user_name_default_mock_answers_mock_user_and_caches() {
    let sidecar = SidecarConfig::new(mock_sidecar_path());
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);

    let before = report_count(&sidecar.reported(), "request get_info");
    assert_text_info(dbc, SQL_USER_NAME, b"mock_user");
    assert_eq!(
        report_count(&sidecar.reported(), "request get_info"),
        before + 1,
        "the first SQL_USER_NAME read sends get_info"
    );

    // A second read reuses the cache and sends no request.
    assert_text_info(dbc, SQL_USER_NAME, b"mock_user");
    assert_eq!(
        report_count(&sidecar.reported(), "request get_info"),
        before + 1,
        "the cached SQL_USER_NAME sends no request"
    );

    // SQLGetInfoW writes the same text as UTF-16LE with byte counts.
    let mut wide_text = [0u8; 64];
    let mut wide_length: SQLSMALLINT = -7;
    // SAFETY: the connection handle is live, the buffer is writable for 64
    // bytes, and the length pointer is valid.
    let code = unsafe {
        SQLGetInfoW(
            dbc,
            SQL_USER_NAME,
            wide_text.as_mut_ptr().cast(),
            64,
            &mut wide_length,
        )
    };
    assert_eq!((code, wide_length), (SQL_SUCCESS, 18));
    let expected: Vec<u8> = "mock_user"
        .encode_utf16()
        .flat_map(u16::to_le_bytes)
        .collect();
    assert_eq!(&wide_text[..expected.len()], expected.as_slice());
    assert_eq!(&wide_text[expected.len()..expected.len() + 2], &[0, 0]);
    assert_eq!(
        report_count(&sidecar.reported(), "request get_info"),
        before + 1,
        "the wide form reuses the cache"
    );

    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}

#[test]
fn get_info_user_name_withheld_bit_falls_back_without_a_request() {
    let sidecar = SidecarConfig::new(mock_sidecar_path());
    sidecar.set_env("MOCK_SIDECAR_WITHHOLD_USER_NAME", "1");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);

    let before = report_count(&sidecar.reported(), "request get_info");
    assert_text_info(dbc, SQL_USER_NAME, b"");
    assert_eq!(
        report_count(&sidecar.reported(), "request get_info"),
        before,
        "the fallback sends no get_info request"
    );

    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}

#[test]
fn get_info_user_name_value_comes_from_the_sidecar() {
    let sidecar = SidecarConfig::new(mock_sidecar_path());
    sidecar.set_env("MOCK_SIDECAR_USER_NAME", "alice");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);

    assert_text_info(dbc, SQL_USER_NAME, b"alice");

    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}

#[test]
fn get_info_user_name_empty_reply_is_cached() {
    let sidecar = SidecarConfig::new(mock_sidecar_path());
    sidecar.set_env("MOCK_SIDECAR_USER_NAME", "");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);

    let before = report_count(&sidecar.reported(), "request get_info");
    assert_text_info(dbc, SQL_USER_NAME, b"");
    assert_eq!(
        report_count(&sidecar.reported(), "request get_info"),
        before + 1,
        "an advertised empty reply is a successful reply"
    );
    assert_text_info(dbc, SQL_USER_NAME, b"");
    assert_eq!(
        report_count(&sidecar.reported(), "request get_info"),
        before + 1,
        "the cached empty reply sends no request"
    );

    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}

#[test]
fn get_info_user_name_override_beats_the_sidecar_value() {
    let sidecar = SidecarConfig::new(mock_sidecar_path());
    sidecar.set_env("MOCK_SIDECAR_USER_NAME", "alice");
    sidecar.set_driver_value("SqlGetInfo.SQL_USER_NAME", "bob");
    let env = alloc_env();
    let dbc = alloc_connect(env);

    // The override does not relax the connection rule.
    assert_eq!(get_info(dbc, SQL_USER_NAME, 256, false).0, SQL_ERROR);
    expect_sqlstate(
        SQL_HANDLE_DBC,
        dbc,
        "08003",
        "SQL_USER_NAME override before connect",
    );

    connect(dbc);
    let before = report_count(&sidecar.reported(), "request get_info");
    assert_text_info(dbc, SQL_USER_NAME, b"bob");
    assert_eq!(
        report_count(&sidecar.reported(), "request get_info"),
        before,
        "the override beats the sidecar value without a request"
    );

    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}

#[test]
fn get_info_user_name_malformed_replies_are_hy000() {
    for case in ["number", "missing"] {
        let sidecar = SidecarConfig::new(mock_sidecar_path());
        sidecar.set_env("MOCK_SIDECAR_USER_NAME_MALFORMED", case);
        let env = alloc_env();
        let dbc = alloc_connect(env);
        connect(dbc);

        assert_eq!(get_info(dbc, SQL_USER_NAME, 256, false).0, SQL_ERROR);
        expect_sqlstate(
            SQL_HANDLE_DBC,
            dbc,
            "HY000",
            "malformed SQL_USER_NAME reply",
        );

        expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
        expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
    }
}

#[test]
fn get_info_user_name_failure_switch_maps_its_sqlstate() {
    let sidecar = SidecarConfig::new(mock_sidecar_path());
    sidecar.set_env("MOCK_SIDECAR_USER_NAME_FAIL_SQLSTATE", "HYC00");
    sidecar.set_env(
        "MOCK_SIDECAR_USER_NAME_FAIL_MESSAGE",
        "user name unavailable",
    );
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);

    assert_eq!(get_info(dbc, SQL_USER_NAME, 256, false).0, SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_DBC, dbc, "HYC00", "SQL_USER_NAME failure switch");

    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}

#[test]
fn get_info_user_name_requires_an_open_connection() {
    let _sidecar = SidecarConfig::new(mock_sidecar_path());
    let env = alloc_env();
    let dbc = alloc_connect(env);

    assert_eq!(get_info(dbc, SQL_USER_NAME, 256, false).0, SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_DBC, dbc, "08003", "SQL_USER_NAME before connect");

    connect(dbc);
    assert_text_info(dbc, SQL_USER_NAME, b"mock_user");
    assert_eq!(disconnect(dbc), SQL_SUCCESS);
    assert_eq!(get_info(dbc, SQL_USER_NAME, 256, false).0, SQL_ERROR);
    expect_sqlstate(
        SQL_HANDLE_DBC,
        dbc,
        "08003",
        "SQL_USER_NAME after disconnect",
    );

    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}

#[test]
fn get_info_user_name_host_only_environment_is_08003() {
    let _config = DriverConfigFixture::empty();
    let env = alloc_env();
    let dbc = alloc_connect(env);

    assert_eq!(get_info(dbc, SQL_USER_NAME, 256, false).0, SQL_ERROR);
    expect_sqlstate(
        SQL_HANDLE_DBC,
        dbc,
        "08003",
        "SQL_USER_NAME on a host-only environment",
    );

    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}

#[test]
fn get_info_user_name_disconnect_reconnect_clears_the_cache() {
    let sidecar = SidecarConfig::new(mock_sidecar_path());
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);

    let before = report_count(&sidecar.reported(), "request get_info");
    assert_text_info(dbc, SQL_USER_NAME, b"mock_user");
    assert_eq!(
        report_count(&sidecar.reported(), "request get_info"),
        before + 1
    );

    assert_eq!(disconnect(dbc), SQL_SUCCESS);
    connect(dbc);
    assert_text_info(dbc, SQL_USER_NAME, b"mock_user");
    assert_eq!(
        report_count(&sidecar.reported(), "request get_info"),
        before + 2,
        "reconnect clears the cache and sends a new request"
    );

    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}

#[test]
fn get_info_user_name_switches_beat_the_global_get_info_modes() {
    let sidecar = SidecarConfig::new(mock_sidecar_path());
    sidecar.set_mode("get-info-fail");
    sidecar.set_env("MOCK_SIDECAR_USER_NAME", "alice");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);

    assert_text_info(dbc, SQL_USER_NAME, b"alice");
    // The global mode still applies to other InfoTypes.
    assert_eq!(get_info(dbc, SQL_DBMS_NAME, 256, false).0, SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_DBC, dbc, "HY000", "global get-info-fail");

    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}

#[test]
fn get_info_user_name_failure_switch_beats_global_malformed_mode() {
    let sidecar = SidecarConfig::new(mock_sidecar_path());
    sidecar.set_mode("get-info-malformed");
    sidecar.set_env("MOCK_SIDECAR_USER_NAME_FAIL_SQLSTATE", "HYC00");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);

    assert_eq!(get_info(dbc, SQL_USER_NAME, 256, false).0, SQL_ERROR);
    expect_sqlstate(
        SQL_HANDLE_DBC,
        dbc,
        "HYC00",
        "SQL_USER_NAME failure switch beats global malformed mode",
    );

    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}
