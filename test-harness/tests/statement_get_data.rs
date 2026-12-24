// Integration-test helpers run only under `cargo test`; clippy's test
// allowances do not cover helper functions outside `#[test]`, and the DLL
// calls are raw C ABI.
#![allow(clippy::expect_used, clippy::undocumented_unsafe_blocks)]
#![allow(clippy::too_many_lines)]

//! SDK conformance: host-only `SQLGetData` translation.
//!
//! Return codes and SQLSTATEs already captured by SQL Server (invalid column,
//! value before fetch, NULL cell, consumed column) replay through the golden
//! suite. This file keeps the host-defined output semantics the capture does
//! not match: indicator/text part reads, zero-length buffers, target-type and
//! length validation, the full C target-type matrix, and statement invalidation
//! after a disconnect.

use flex_odbc::odbc::convert::types::{
    SQL_C_BINARY, SQL_C_BIT, SQL_C_DEFAULT, SQL_C_DOUBLE, SQL_C_FLOAT, SQL_C_GUID,
    SQL_C_INTERVAL_YEAR, SQL_C_LONG, SQL_C_NUMERIC, SQL_C_SBIGINT, SQL_C_SHORT, SQL_C_SLONG,
    SQL_C_SSHORT, SQL_C_STINYINT, SQL_C_TINYINT, SQL_C_TYPE_DATE, SQL_C_TYPE_TIME,
    SQL_C_TYPE_TIMESTAMP, SQL_C_UBIGINT, SQL_C_ULONG, SQL_C_USHORT, SQL_C_UTINYINT, SQL_C_WCHAR,
};
use flex_odbc_test_harness::*;

const NTS: SQLINTEGER = SQL_NTS as SQLINTEGER;

/// The descriptor-driven pseudo C types (`sql.h`); the SDK does not export
/// them yet.
const SQL_ARD_TYPE: SQLSMALLINT = -99;
const SQL_APD_TYPE: SQLSMALLINT = -100;

const CUSTOMER_QUERY: &[u8] = b"select customer_id from customers order by customer_id\0";
const NAME_QUERY: &[u8] = b"select name from customers order by customer_id\0";
const DECIMAL_QUERY: &[u8] = b"select credit_limit from customers order by customer_id\0";
const RATING_QUERY: &[u8] = b"select rating from customers order by customer_id\0";
const ACTIVE_QUERY: &[u8] = b"select active from customers order by customer_id\0";
const COUNTRY_QUERY: &[u8] = b"select country from customers order by customer_id\0";
const NAME_COUNTRY_QUERY: &[u8] = b"select customer_id, name, country, created_at, credit_limit, \
     active, rating from customers order by customer_id\0";
const CREATED_AT_QUERY: &[u8] = b"select created_at from customers order by customer_id\0";
const NULL_QUERY: &[u8] = b"select cast(null as int) as nullable_value\0";
const NO_RESULT_QUERY: &[u8] =
    b"create table row_count_temp (id int not null, name varchar(20) null)\0";
const BINARY_QUERY: &[u8] = b"select cast(0x0001ff as varbinary(3)) as bin_value\0";
const GUID_QUERY: &[u8] =
    b"select cast('6f9619ff-8b86-d011-b42d-00c04fc964ff' as uniqueidentifier) as guid_value\0";
const NUM_TEXT_QUERY: &[u8] = b"select cast('1234.56' as varchar(20)) as num_text\0";
const BAD_NUM_TEXT_QUERY: &[u8] = b"select cast('12x' as varchar(20)) as num_text\0";
const DATE_TEXT_QUERY: &[u8] = b"select cast('2023-01-15' as varchar(20)) as date_text\0";
const TIME_TEXT_QUERY: &[u8] = b"select cast('10:30:00' as varchar(20)) as time_text\0";
const TS_TEXT_QUERY: &[u8] = b"select cast('2023-01-15 10:30:00' as varchar(30)) as ts_text\0";
const BAD_TS_TEXT_QUERY: &[u8] = b"select cast('2023-13-45' as varchar(20)) as bad_text\0";
const INTERVAL_QUERY: &[u8] = b"select 'INTERVAL ''63'' YEAR' as c1, 'INTERVAL ''11'' MONTH' as c2, 'INTERVAL ''63'' DAY' as c3, 'INTERVAL ''12'' HOUR' as c4, 'INTERVAL ''39'' MINUTE' as c5, 'INTERVAL ''59.163'' SECOND(3)' as c6, 'INTERVAL ''63-11'' YEAR TO MONTH' as c7, 'INTERVAL ''63 12'' DAY TO HOUR' as c8, 'INTERVAL ''63 12:39'' DAY TO MINUTE' as c9, 'INTERVAL ''63 12:39:59.163'' DAY TO SECOND(3)' as c10, 'INTERVAL ''12:39'' HOUR TO MINUTE' as c11, 'INTERVAL ''12:39:59.163'' HOUR TO SECOND(3)' as c12, 'INTERVAL ''39:59.163'' MINUTE TO SECOND(3)' as c13\0";
const INTERVAL_OVERFLOW_QUERY: &[u8] = b"select 'INTERVAL ''163'' YEAR' as iv_text\0";
const INTERVAL_INVALID_QUERY: &[u8] = b"select 'INTERVAL ''abc'' YEAR' as iv_text\0";
const INTERVAL_SQL_YEAR_QUERY: &[u8] = b"select 'INTERVAL ''123'' YEAR(3)' as iv_col\0";
const INTERVAL_SQL_SECOND_QUERY: &[u8] = b"select 'INTERVAL ''59.163'' SECOND(3)' as iv_sec\0";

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

fn execute(stmt: SQLHSTMT, query: &[u8]) {
    let mut text = query.to_vec();
    assert_eq!(
        exec_direct(stmt, Some(text.as_mut_slice()), NTS),
        SQL_SUCCESS
    );
}

fn positioned(stmt: SQLHSTMT, query: &[u8]) {
    execute(stmt, query);
    assert_eq!(fetch(stmt), SQL_SUCCESS);
}

fn utf16(text: &str) -> Vec<u8> {
    text.encode_utf16().flat_map(u16::to_le_bytes).collect()
}

fn hex(text: &str) -> Vec<u8> {
    (0..text.len())
        .step_by(2)
        .map(|index| u8::from_str_radix(&text[index..index + 2], 16).expect("hex byte"))
        .collect()
}

#[test]
fn statement_get_data() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));

    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);

    let (stmt_return, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(stmt_return, SQL_SUCCESS);

    // No execution is HY010 (not captured: the capture's
    // `get_data_before_fetch` covers the executed-without-a-row state).
    assert_eq!(get_data(stmt, 1, SQL_C_CHAR, 64).0, SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY010", "get_data before execute");

    execute(stmt, CUSTOMER_QUERY);
    assert_eq!(fetch(stmt), SQL_SUCCESS);

    // An unknown C identifier is HY003. Every reference-defined target converts,
    // so the HYC00 path is reachable only through an unknown SQL_C_DEFAULT
    // column type.
    assert_eq!(get_data(stmt, 1, 9999, 64).0, SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY003", "unknown target");

    // A negative buffer length is a length error, not truncation.
    assert_eq!(get_data(stmt, 1, SQL_C_CHAR, -1).0, SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY090", "negative buffer length");

    // A fixed target always needs a non-null pointer, even with BufferLength
    // zero (the length is ignored).
    let mut indicator: SQLLEN = 0;
    // SAFETY: the statement is live; the target pointer is intentionally null
    // with a fixed target, which the driver rejects before writing.
    assert_eq!(
        unsafe {
            SQLGetData(
                stmt,
                1,
                SQL_C_SLONG,
                std::ptr::null_mut(),
                0,
                &mut indicator,
            )
        },
        SQL_ERROR
    );
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY009", "null fixed target");

    // A full read returns the value and its length. The consumed-column
    // `SQL_NO_DATA` case is covered by `get_data_no_data_after_read`.
    let (return_code, text, indicator) = get_data(stmt, 1, SQL_C_CHAR, 64);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(text.as_deref(), Some("1"));
    assert_eq!(indicator, Some(1));

    // Partial reads continue from the prior offset and report the remaining
    // ANSI length before each call's truncation.
    positioned(stmt, NAME_QUERY);
    let (return_code, text, indicator) = get_data(stmt, 1, SQL_C_CHAR, 3);
    assert_eq!(return_code, SQL_SUCCESS_WITH_INFO);
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "01004", "truncated read");
    assert_eq!(text.as_deref(), Some("Al"));
    assert_eq!(indicator, Some(5));
    let (return_code, text, indicator) = get_data(stmt, 1, SQL_C_CHAR, 64);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(text.as_deref(), Some("ice"));
    assert_eq!(indicator, Some(3));

    // A zero-length buffer is legal and truncates the whole value.
    positioned(stmt, NAME_QUERY);
    let (return_code, text, indicator) = get_data(stmt, 1, SQL_C_CHAR, 0);
    assert_eq!(return_code, SQL_SUCCESS_WITH_INFO);
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "01004", "zero-length buffer");
    assert_eq!(text.as_deref(), Some(""));
    assert_eq!(indicator, Some(5));

    // --- The C target matrix ------------------------------------------------

    // SQL_INTEGER -> every fixed family, with BufferLength ignored.
    positioned(stmt, CUSTOMER_QUERY);
    let (return_code, indicator, bytes) = get_data_bytes(stmt, 1, SQL_C_STINYINT, 0);
    assert_eq!((return_code, indicator), (SQL_SUCCESS, 1));
    assert_eq!(bytes, [1]);
    // The fixed target is consumed after one successful read.
    assert_eq!(get_data_bytes(stmt, 1, SQL_C_STINYINT, 0).0, SQL_NO_DATA);

    for (target, expected) in [
        (SQL_C_UTINYINT, vec![1u8]),
        // The ODBC 2.x signed identifiers share the 3.x signed layouts
        // (Appendix D footnote [j]).
        (SQL_C_TINYINT, vec![1u8]),
        (SQL_C_SSHORT, 1_i16.to_le_bytes().to_vec()),
        (SQL_C_SHORT, 1_i16.to_le_bytes().to_vec()),
        (SQL_C_USHORT, 1_u16.to_le_bytes().to_vec()),
        (SQL_C_SLONG, 1_i32.to_le_bytes().to_vec()),
        (SQL_C_LONG, 1_i32.to_le_bytes().to_vec()),
        (SQL_C_ULONG, 1_u32.to_le_bytes().to_vec()),
        (SQL_C_SBIGINT, 1_i64.to_le_bytes().to_vec()),
        (SQL_C_UBIGINT, 1_u64.to_le_bytes().to_vec()),
        (SQL_C_FLOAT, 1.0_f32.to_le_bytes().to_vec()),
        (SQL_C_DOUBLE, 1.0_f64.to_le_bytes().to_vec()),
        (SQL_C_BIT, vec![1u8]),
    ] {
        positioned(stmt, CUSTOMER_QUERY);
        let (return_code, indicator, bytes) = get_data_bytes(stmt, 1, target, 0);
        assert_eq!(return_code, SQL_SUCCESS, "target {target}");
        assert_eq!(indicator, expected.len() as SQLLEN, "target {target}");
        assert_eq!(bytes, expected, "target {target}");
    }

    // SQL_INTEGER -> WCHAR is UTF-16LE with a byte indicator.
    positioned(stmt, CUSTOMER_QUERY);
    let (return_code, indicator, bytes) = get_data_bytes(stmt, 1, SQL_C_WCHAR, 64);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(indicator, 2);
    assert_eq!(&bytes[..4], [b'1', 0, 0, 0]);

    // SQL_DECIMAL(10,2) 5000.00 -> exact decimal text, double, and integer.
    positioned(stmt, DECIMAL_QUERY);
    let (return_code, text, indicator) = get_data(stmt, 1, SQL_C_CHAR, 64);
    assert_eq!(
        (return_code, text.as_deref()),
        (SQL_SUCCESS, Some("5000.00"))
    );
    assert_eq!(indicator, Some(7));

    positioned(stmt, DECIMAL_QUERY);
    let (return_code, indicator, bytes) = get_data_bytes(stmt, 1, SQL_C_DOUBLE, 0);
    assert_eq!((return_code, indicator), (SQL_SUCCESS, 8));
    assert_eq!(bytes, 5000.0_f64.to_le_bytes());

    positioned(stmt, DECIMAL_QUERY);
    let (return_code, indicator, bytes) = get_data_bytes(stmt, 1, SQL_C_SLONG, 0);
    assert_eq!((return_code, indicator), (SQL_SUCCESS, 4));
    assert_eq!(bytes, 5000_i32.to_le_bytes());

    // SQL_FLOAT 4.5: a fractional integer target is 01S07, and a buffer too
    // small for the whole part is 22003.
    positioned(stmt, RATING_QUERY);
    let (return_code, text, indicator) = get_data(stmt, 1, SQL_C_CHAR, 64);
    assert_eq!((return_code, text.as_deref()), (SQL_SUCCESS, Some("4.5")));
    assert_eq!(indicator, Some(3));

    positioned(stmt, RATING_QUERY);
    let (return_code, indicator, bytes) = get_data_bytes(stmt, 1, SQL_C_SLONG, 0);
    assert_eq!(return_code, SQL_SUCCESS_WITH_INFO);
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "01S07", "fractional truncation");
    assert_eq!((indicator, bytes), (4, 4_i32.to_le_bytes().to_vec()));

    positioned(stmt, RATING_QUERY);
    let (return_code, _, _) = get_data(stmt, 1, SQL_C_CHAR, 1);
    assert_eq!(return_code, SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "22003", "whole part lost");

    // SQL_BIT -> bit, integer, and character.
    positioned(stmt, ACTIVE_QUERY);
    let (return_code, indicator, bytes) = get_data_bytes(stmt, 1, SQL_C_BIT, 0);
    assert_eq!((return_code, indicator, bytes), (SQL_SUCCESS, 1, vec![1]));
    positioned(stmt, ACTIVE_QUERY);
    let (return_code, indicator, bytes) = get_data_bytes(stmt, 1, SQL_C_SSHORT, 0);
    assert_eq!((return_code, indicator), (SQL_SUCCESS, 2));
    assert_eq!(bytes, 1_i16.to_le_bytes());
    positioned(stmt, ACTIVE_QUERY);
    let (return_code, text, indicator) = get_data(stmt, 1, SQL_C_CHAR, 2);
    assert_eq!((return_code, text.as_deref()), (SQL_SUCCESS, Some("1")));
    assert_eq!(indicator, Some(1));
    positioned(stmt, ACTIVE_QUERY);
    assert_eq!(get_data(stmt, 1, SQL_C_CHAR, 1).0, SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "22003", "bit needs a terminator");

    // SQL_VARCHAR -> SQL_C_WCHAR.
    positioned(stmt, COUNTRY_QUERY);
    let (return_code, indicator, bytes) = get_data_bytes(stmt, 1, SQL_C_WCHAR, 64);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(indicator, 4);
    assert_eq!(&bytes[..6], [b'U', 0, b'S', 0, 0, 0]);

    // SQL_WVARCHAR -> SQL_C_WCHAR part reads: 4 bytes holds "A" plus the
    // two-byte terminator, and the indicator is the remaining byte count.
    positioned(stmt, NAME_QUERY);
    let (return_code, indicator, bytes) = get_data_bytes(stmt, 1, SQL_C_WCHAR, 4);
    assert_eq!(return_code, SQL_SUCCESS_WITH_INFO);
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "01004", "wide truncation");
    assert_eq!(indicator, 10);
    assert_eq!(&bytes[..4], &[b'A', 0, 0, 0]);
    let (return_code, indicator, bytes) = get_data_bytes(stmt, 1, SQL_C_WCHAR, 64);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(indicator, 8);
    assert_eq!(&bytes[..8], utf16("lice").as_slice());
    assert_eq!(&bytes[8..10], [0, 0]);

    // SQL_TYPE_TIMESTAMP: canonical text, struct, date (01S07), and an
    // undefined numeric conversion (07006).
    positioned(stmt, CREATED_AT_QUERY);
    let (return_code, text, indicator) = get_data(stmt, 1, SQL_C_CHAR, 64);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(text.as_deref(), Some("2023-01-15 10:30:00.000"));
    assert_eq!(indicator, Some(23));

    positioned(stmt, CREATED_AT_QUERY);
    let (return_code, indicator, bytes) = get_data_bytes(stmt, 1, SQL_C_TYPE_TIMESTAMP, 0);
    assert_eq!((return_code, indicator), (SQL_SUCCESS, 16));
    assert_eq!(
        bytes,
        [
            0xe7, 0x07, 0x01, 0x00, 0x0f, 0x00, 0x0a, 0x00, 0x1e, 0x00, 0, 0, 0, 0, 0, 0
        ]
    );

    positioned(stmt, CREATED_AT_QUERY);
    let (return_code, indicator, bytes) = get_data_bytes(stmt, 1, SQL_C_TYPE_DATE, 0);
    assert_eq!(return_code, SQL_SUCCESS_WITH_INFO);
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "01S07", "date truncates time");
    assert_eq!(
        (indicator, bytes),
        (6, vec![0xe7, 0x07, 0x01, 0x00, 0x0f, 0x00])
    );

    positioned(stmt, CREATED_AT_QUERY);
    let (return_code, _, _) = get_data_bytes(stmt, 1, SQL_C_SLONG, 0);
    assert_eq!(return_code, SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "07006", "timestamp to integer");

    // SQL_C_DEFAULT resolves from the column's concise SQL type: INTEGER is
    // SLONG and DECIMAL is character text.
    positioned(stmt, CUSTOMER_QUERY);
    let (return_code, indicator, bytes) = get_data_bytes(stmt, 1, SQL_C_DEFAULT, 64);
    assert_eq!((return_code, indicator), (SQL_SUCCESS, 4));
    assert_eq!(&bytes[..4], 1_i32.to_le_bytes());
    positioned(stmt, DECIMAL_QUERY);
    let (return_code, text, indicator) = get_data(stmt, 1, SQL_C_DEFAULT, 64);
    assert_eq!(
        (return_code, text.as_deref()),
        (SQL_SUCCESS, Some("5000.00"))
    );
    assert_eq!(indicator, Some(7));

    // SQL_DECIMAL 5000.00 -> SQL_NUMERIC_STRUCT: default precision 38, scale 0,
    // sign 1, 16-byte little-endian magnitude 5000. The fractional part is
    // discarded with 01S07.
    positioned(stmt, DECIMAL_QUERY);
    let (return_code, indicator, bytes) = get_data_bytes(stmt, 1, SQL_C_NUMERIC, 0);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(indicator, 19);
    assert_eq!(bytes, hex("26000188130000000000000000000000000000"));

    // SQL_BINARY part reads: 2 of 3 bytes with the remaining length, then the
    // last byte. Character rendering is uppercase hexadecimal; a numeric
    // target is undefined (07006).
    positioned(stmt, BINARY_QUERY);
    let (return_code, indicator, bytes) = get_data_bytes(stmt, 1, SQL_C_BINARY, 2);
    assert_eq!(return_code, SQL_SUCCESS_WITH_INFO);
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "01004", "binary part read");
    assert_eq!((indicator, bytes), (3, vec![0x00, 0x01]));
    let (return_code, indicator, bytes) = get_data_bytes(stmt, 1, SQL_C_BINARY, 8);
    assert_eq!((return_code, indicator), (SQL_SUCCESS, 1));
    assert_eq!(&bytes[..1], [0xff]);
    positioned(stmt, BINARY_QUERY);
    let (return_code, text, indicator) = get_data(stmt, 1, SQL_C_CHAR, 64);
    assert_eq!(
        (return_code, text.as_deref()),
        (SQL_SUCCESS, Some("0001FF"))
    );
    assert_eq!(indicator, Some(6));
    positioned(stmt, BINARY_QUERY);
    assert_eq!(get_data_bytes(stmt, 1, SQL_C_SLONG, 0).0, SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "07006", "binary to integer");

    // SQL_GUID -> SQLGUID (the first 10 wire bytes reordered), SQL_C_BINARY,
    // character text, and the SQL_C_DEFAULT resolution.
    positioned(stmt, GUID_QUERY);
    let (return_code, indicator, bytes) = get_data_bytes(stmt, 1, SQL_C_GUID, 0);
    assert_eq!((return_code, indicator), (SQL_SUCCESS, 16));
    assert_eq!(bytes, hex("ff19966f868b11d0b42d00c04fc964ff"));
    positioned(stmt, GUID_QUERY);
    let (return_code, indicator, bytes) = get_data_bytes(stmt, 1, SQL_C_BINARY, 16);
    assert_eq!((return_code, indicator), (SQL_SUCCESS, 16));
    assert_eq!(bytes, hex("ff19966f868b11d0b42d00c04fc964ff"));
    positioned(stmt, GUID_QUERY);
    let (return_code, text, indicator) = get_data(stmt, 1, SQL_C_CHAR, 64);
    assert_eq!(
        (return_code, text.as_deref()),
        (SQL_SUCCESS, Some("6F9619FF-8B86-D011-B42D-00C04FC964FF"))
    );
    assert_eq!(indicator, Some(36));
    positioned(stmt, GUID_QUERY);
    let (return_code, indicator, bytes) = get_data_bytes(stmt, 1, SQL_C_DEFAULT, 16);
    assert_eq!((return_code, indicator), (SQL_SUCCESS, 16));
    assert_eq!(bytes, hex("ff19966f868b11d0b42d00c04fc964ff"));

    // Character numeric text parses into the typed targets.
    positioned(stmt, NUM_TEXT_QUERY);
    let (return_code, indicator, bytes) = get_data_bytes(stmt, 1, SQL_C_DOUBLE, 0);
    assert_eq!((return_code, indicator), (SQL_SUCCESS, 8));
    assert_eq!(bytes, 1234.56_f64.to_le_bytes());
    positioned(stmt, NUM_TEXT_QUERY);
    let (return_code, indicator, bytes) = get_data_bytes(stmt, 1, SQL_C_SLONG, 0);
    assert_eq!(return_code, SQL_SUCCESS_WITH_INFO);
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "01S07", "text fraction");
    assert_eq!((indicator, bytes), (4, 1234_i32.to_le_bytes().to_vec()));
    positioned(stmt, NUM_TEXT_QUERY);
    let (return_code, indicator, bytes) = get_data_bytes(stmt, 1, SQL_C_NUMERIC, 0);
    assert_eq!(return_code, SQL_SUCCESS_WITH_INFO);
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "01S07", "text numeric fraction");
    assert_eq!(indicator, 19);
    assert_eq!(bytes, hex("260001d2040000000000000000000000000000"));
    positioned(stmt, BAD_NUM_TEXT_QUERY);
    assert_eq!(get_data_bytes(stmt, 1, SQL_C_SLONG, 0).0, SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "22018", "invalid numeric text");

    // Character temporal text parses into the date/time/timestamp structs.
    positioned(stmt, DATE_TEXT_QUERY);
    let (return_code, indicator, bytes) = get_data_bytes(stmt, 1, SQL_C_TYPE_DATE, 0);
    assert_eq!((return_code, indicator), (SQL_SUCCESS, 6));
    assert_eq!(bytes, hex("e70701000f00"));
    positioned(stmt, TIME_TEXT_QUERY);
    let (return_code, indicator, bytes) = get_data_bytes(stmt, 1, SQL_C_TYPE_TIME, 0);
    assert_eq!((return_code, indicator), (SQL_SUCCESS, 6));
    assert_eq!(bytes, hex("0a001e000000"));
    positioned(stmt, TS_TEXT_QUERY);
    let (return_code, indicator, bytes) = get_data_bytes(stmt, 1, SQL_C_TYPE_TIMESTAMP, 0);
    assert_eq!((return_code, indicator), (SQL_SUCCESS, 16));
    assert_eq!(bytes, hex("e70701000f000a001e00000000000000"));
    positioned(stmt, BAD_TS_TEXT_QUERY);
    assert_eq!(get_data_bytes(stmt, 1, SQL_C_TYPE_DATE, 0).0, SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "22007", "invalid temporal text");

    // Interval text converts to SQL_INTERVAL_STRUCT; an implied leading
    // precision of 2 makes a three-digit literal invalid (22018).
    positioned(stmt, INTERVAL_QUERY);
    let (return_code, indicator, bytes) = get_data_bytes(stmt, 1, SQL_C_INTERVAL_YEAR, 0);
    assert_eq!(
        (return_code, indicator),
        (SQL_SUCCESS, 28),
        "{}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(
        bytes,
        hex("01000000000000003f00000000000000000000000000000000000000")
    );
    positioned(stmt, INTERVAL_OVERFLOW_QUERY);
    assert_eq!(get_data_bytes(stmt, 1, SQL_C_INTERVAL_YEAR, 0).0, SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "22018", "interval implied precision");
    positioned(stmt, INTERVAL_INVALID_QUERY);
    assert_eq!(get_data_bytes(stmt, 1, SQL_C_INTERVAL_YEAR, 0).0, SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "22018", "invalid interval text");

    // NULL: the indicator is SQL_NULL_DATA for fixed and character targets.
    // The first read consumes the column, so reading the same column and
    // target again is SQL_NO_DATA.
    positioned(stmt, NULL_QUERY);
    let (return_code, indicator, _) = get_data_bytes(stmt, 1, SQL_C_SLONG, 0);
    assert_eq!((return_code, indicator), (SQL_SUCCESS, SQL_NULL_DATA));
    let (return_code, _, _) = get_data_bytes(stmt, 1, SQL_C_SLONG, 0);
    assert_eq!(return_code, SQL_NO_DATA);
    positioned(stmt, NULL_QUERY);
    let (return_code, indicator, _) = get_data_bytes(stmt, 1, SQL_C_WCHAR, 64);
    assert_eq!((return_code, indicator), (SQL_SUCCESS, SQL_NULL_DATA));

    // A null target with a positive length is HY009.
    let mut indicator: SQLLEN = 0;
    // SAFETY: the statement is live; the target pointer is intentionally null
    // with a positive length, which the driver rejects before writing.
    assert_eq!(
        unsafe {
            SQLGetData(
                stmt,
                1,
                SQL_C_CHAR,
                std::ptr::null_mut(),
                64,
                &mut indicator,
            )
        },
        SQL_ERROR
    );
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY009", "null target with length");

    // Zero is a legal BufferLength only for a real buffer: a null character
    // target is HY009 at length 0 too.
    // SAFETY: the statement is live; the target pointer is intentionally null,
    // which the driver rejects before writing.
    assert_eq!(
        unsafe { SQLGetData(stmt, 1, SQL_C_CHAR, std::ptr::null_mut(), 0, &mut indicator,) },
        SQL_ERROR
    );
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY009", "null target at zero length");

    // A NULL cell with no indicator pointer is 22002, not
    // SQL_SUCCESS/SQL_NULL_DATA.
    positioned(stmt, NULL_QUERY);
    let mut target = [0u8; 64];
    // SAFETY: the statement is live, the target buffer is writable for 64
    // bytes, and the indicator is intentionally null.
    assert_eq!(
        unsafe {
            SQLGetData(
                stmt,
                1,
                SQL_C_CHAR,
                target.as_mut_ptr().cast(),
                64,
                std::ptr::null_mut(),
            )
        },
        SQL_ERROR
    );
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "22002", "null indicator");
    // The failed read did not consume the NULL cell.
    let (return_code, indicator, _) = get_data_bytes(stmt, 1, SQL_C_CHAR, 64);
    assert_eq!((return_code, indicator), (SQL_SUCCESS, SQL_NULL_DATA));

    // SQLDisconnect invalidates the live statement handle.
    expect_success(disconnect(dbc), "SQLDisconnect");
    assert_eq!(get_data(stmt, 1, SQL_C_CHAR, 64).0, SQL_INVALID_HANDLE);
    expect_success(
        free_handle(SQL_HANDLE_DBC, dbc),
        "free DBC after disconnect",
    );
    expect_success(
        free_handle(SQL_HANDLE_ENV, env),
        "free ENV after disconnect",
    );
}

/// `SQLGetData` resolves the descriptor pseudo C types: `SQL_ARD_TYPE` reads the
/// column's ARD concise type, while `SQL_APD_TYPE` is parameter-only.
#[test]
fn statement_get_data_ard_type_and_apd_type() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));

    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (stmt_return, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(stmt_return, SQL_SUCCESS);

    // SQL_ARD_TYPE resolves the column's ARD concise type; the descriptor keeps
    // the application's original identifier (4) while the layout is SQL_C_SLONG.
    let (return_code, ard) = get_stmt_attr_handle(stmt, SQL_ATTR_APP_ROW_DESC);
    assert_eq!(return_code, SQL_SUCCESS, "read the implicit ARD");

    // The ARD concise-type setter accepts the ODBC 2.x identifiers and stores
    // the application's original value.
    for target_type in [SQL_C_LONG, SQL_C_SHORT, SQL_C_TINYINT] {
        assert_eq!(
            set_desc_field_numeric(
                ard,
                1,
                SQL_DESC_CONCISE_TYPE as SQLSMALLINT,
                target_type as SQLLEN,
                0,
            ),
            SQL_SUCCESS,
            "set concise type {target_type}"
        );
        let (return_code, value) =
            get_desc_field_numeric(ard, 1, SQL_DESC_CONCISE_TYPE as SQLSMALLINT);
        assert_eq!(
            (return_code, value),
            (SQL_SUCCESS, target_type as SQLLEN),
            "concise-type round-trip for {target_type}"
        );
    }
    assert_eq!(
        set_desc_field_numeric(
            ard,
            1,
            SQL_DESC_CONCISE_TYPE as SQLSMALLINT,
            SQL_C_LONG as SQLLEN,
            0,
        ),
        SQL_SUCCESS
    );
    positioned(stmt, CUSTOMER_QUERY);
    let (return_code, indicator, bytes) = get_data_bytes(stmt, 1, SQL_ARD_TYPE, 0);
    assert_eq!((return_code, indicator), (SQL_SUCCESS, 4));
    assert_eq!(bytes, 1_i32.to_le_bytes());

    // SQL_ARD_TYPE also resolves a character concise type: the integer cell is
    // converted to its text form and the indicator is the converted length.
    assert_eq!(
        set_desc_field_numeric(
            ard,
            1,
            SQL_DESC_CONCISE_TYPE as SQLSMALLINT,
            SQL_C_CHAR as SQLLEN,
            0,
        ),
        SQL_SUCCESS
    );
    positioned(stmt, CUSTOMER_QUERY);
    let (return_code, text, indicator) = get_data(stmt, 1, SQL_ARD_TYPE, 64);
    assert_eq!((return_code, indicator), (SQL_SUCCESS, Some(1)));
    assert_eq!(text.as_deref(), Some("1"));

    // SQL_ARD_TYPE with the default concise type (SQL_C_DEFAULT) is HY003.
    assert_eq!(
        set_desc_field_numeric(ard, 1, SQL_DESC_CONCISE_TYPE as SQLSMALLINT, 0, 0),
        SQL_SUCCESS
    );
    positioned(stmt, CUSTOMER_QUERY);
    assert_eq!(get_data(stmt, 1, SQL_ARD_TYPE, 64).0, SQL_ERROR);
    expect_sqlstate(
        SQL_HANDLE_STMT,
        stmt,
        "HY003",
        "ARD_TYPE with no concise type",
    );

    // SQL_APD_TYPE is defined for parameter data only.
    positioned(stmt, CUSTOMER_QUERY);
    assert_eq!(get_data(stmt, 1, SQL_APD_TYPE, 64).0, SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY003", "APD_TYPE on column data");

    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free STMT");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}

/// `SQL_C_DEFAULT` resolving to an interval C type reads the ARD interval
/// precision overrides, and record `SQL_DESC_DATETIME_INTERVAL_PRECISION` is a
/// 4-byte `SQLINTEGER` on both get and set.
#[test]
fn get_data_default_interval_uses_ard_precision() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));

    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (stmt_return, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(stmt_return, SQL_SUCCESS);
    let (return_code, ard) = get_stmt_attr_handle(stmt, SQL_ATTR_APP_ROW_DESC);
    assert_eq!(return_code, SQL_SUCCESS, "read the implicit ARD");

    // SQLINTEGER width: only the low 32 bits of ValuePtr are the value.
    assert_eq!(
        set_desc_field_numeric(
            ard,
            1,
            SQL_DESC_DATETIME_INTERVAL_PRECISION as SQLSMALLINT,
            0x1_0000_0001,
            0,
        ),
        SQL_SUCCESS
    );
    let (return_code, value) =
        get_desc_field_numeric(ard, 1, SQL_DESC_DATETIME_INTERVAL_PRECISION as SQLSMALLINT);
    assert_eq!((return_code, value), (SQL_SUCCESS, 1));

    positioned(stmt, INTERVAL_SQL_YEAR_QUERY);
    assert_eq!(get_data_bytes(stmt, 1, SQL_C_DEFAULT, 28).0, SQL_ERROR);
    expect_sqlstate(
        SQL_HANDLE_STMT,
        stmt,
        "22015",
        "ARD leading precision 1 overflows three digits",
    );

    assert_eq!(
        set_desc_field_numeric(
            ard,
            1,
            SQL_DESC_DATETIME_INTERVAL_PRECISION as SQLSMALLINT,
            3,
            0,
        ),
        SQL_SUCCESS
    );
    let (return_code, value) =
        get_desc_field_numeric(ard, 1, SQL_DESC_DATETIME_INTERVAL_PRECISION as SQLSMALLINT);
    assert_eq!((return_code, value), (SQL_SUCCESS, 3));

    positioned(stmt, INTERVAL_SQL_YEAR_QUERY);
    let (return_code, indicator, bytes) = get_data_bytes(stmt, 1, SQL_C_DEFAULT, 28);
    assert_eq!(
        (return_code, indicator),
        (SQL_SUCCESS, 28),
        "{}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(u32::from_le_bytes(bytes[8..12].try_into().unwrap()), 123);

    assert_eq!(
        set_desc_field_numeric(ard, 1, SQL_DESC_PRECISION as SQLSMALLINT, 2, 0),
        SQL_SUCCESS
    );
    positioned(stmt, INTERVAL_SQL_SECOND_QUERY);
    let (return_code, indicator, bytes) = get_data_bytes(stmt, 1, SQL_C_DEFAULT, 28);
    assert_eq!(
        return_code,
        SQL_SUCCESS_WITH_INFO,
        "{}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    expect_sqlstate(
        SQL_HANDLE_STMT,
        stmt,
        "01S07",
        "ARD seconds precision 2 truncates the fraction",
    );
    assert_eq!(indicator, 28);
    assert_eq!(
        u32::from_le_bytes(bytes[24..28].try_into().unwrap()),
        160_000_000
    );

    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free STMT");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}

/// Execute a query through the wide entrypoint so a non-BMP literal survives;
/// the ANSI `SQLGetData` read below still encodes the cell in the active code
/// page.
fn execute_wide(stmt: SQLHSTMT, query: &str) {
    let units: Vec<u16> = query.encode_utf16().collect();
    assert_eq!(exec_direct_w(stmt, &units, NTS), SQL_SUCCESS);
}

/// The encoded width of the character at `position`: two bytes for an active
/// code page lead byte, one otherwise.
fn character_width(encoded: &[u8], position: usize) -> usize {
    if flex_odbc::platform::is_ansi_lead_byte(encoded[position]) && position + 1 < encoded.len() {
        2
    } else {
        1
    }
}

/// The longest whole-character prefix from `offset` that fits in `capacity`
/// bytes.
fn expected_prefix(encoded: &[u8], offset: usize, capacity: usize) -> usize {
    let mut copied = 0;
    let mut position = offset;
    while position < encoded.len() {
        let width = character_width(encoded, position);
        if copied + width > capacity {
            break;
        }
        copied += width;
        position += width;
    }
    copied
}

#[test]
fn statement_get_data_ansi_part_boundaries() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));

    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (allocated, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(allocated, SQL_SUCCESS);

    // Derive the expected ANSI bytes from the active code page; the test does
    // not assume a DBCS machine and does not change the system code page.
    let encoded = flex_odbc::platform::encode_ansi("ab😀cd");
    let buffer_length: SQLLEN = 3;
    let capacity = buffer_length as usize - 1;

    execute_wide(stmt, "select 'ab😀cd' as pair_text");
    assert_eq!(fetch(stmt), SQL_SUCCESS);

    // Part-read with a 3-byte buffer until the value is complete: each call
    // copies the longest whole-character prefix that fits in two data bytes,
    // writes a NUL, reports the bytes remaining at the start of the call, and
    // warns 01004 until the final part.
    let mut offset = 0;
    let mut assembled = Vec::new();
    loop {
        let (return_code, indicator, bytes) = get_data_bytes(stmt, 1, SQL_C_CHAR, buffer_length);
        let remaining = encoded.len() - offset;
        assert_eq!(
            indicator, remaining as SQLLEN,
            "indicator at offset {offset}"
        );
        let expected = expected_prefix(&encoded, offset, capacity);
        assert!(expected > 0, "two data bytes always fit one character");
        assert_eq!(&bytes[..expected], &encoded[offset..offset + expected]);
        assert_eq!(bytes[expected], 0, "NUL terminator at offset {expected}");
        assembled.extend_from_slice(&bytes[..expected]);
        offset += expected;
        if offset == encoded.len() {
            assert_eq!(return_code, SQL_SUCCESS, "final part");
            break;
        }
        assert_eq!(return_code, SQL_SUCCESS_WITH_INFO);
        expect_sqlstate(SQL_HANDLE_STMT, stmt, "01004", "part read");
    }
    assert_eq!(assembled, encoded);

    // On a DBCS active code page, a two-byte character that does not fit in a
    // one-byte capacity is held: the call writes only the terminator, the
    // offset does not advance, and the next larger buffer copies it whole.
    if let Some(first_two_byte) =
        (0..encoded.len()).find(|&position| character_width(&encoded, position) == 2)
    {
        execute_wide(stmt, "select 'ab😀cd' as pair_text");
        assert_eq!(fetch(stmt), SQL_SUCCESS);

        let mut offset = 0;
        loop {
            let (return_code, indicator, bytes) = get_data_bytes(stmt, 1, SQL_C_CHAR, 2);
            let remaining = encoded.len() - offset;
            assert_eq!(indicator, remaining as SQLLEN);
            assert_eq!(return_code, SQL_SUCCESS_WITH_INFO);
            expect_sqlstate(SQL_HANDLE_STMT, stmt, "01004", "one data byte");
            if offset == first_two_byte {
                assert_eq!(bytes[0], 0, "zero data bytes plus the terminator");
                break;
            }
            assert_eq!(bytes[0], encoded[offset]);
            assert_eq!(bytes[1], 0);
            offset += 1;
        }

        // The next call resumes on the held character and copies it whole.
        let (return_code, indicator, bytes) = get_data_bytes(stmt, 1, SQL_C_CHAR, buffer_length);
        let expected = expected_prefix(&encoded, offset, capacity);
        assert!(expected >= 2, "the held two-byte character fits");
        assert_eq!(&bytes[..2], &encoded[offset..offset + 2]);
        assert_eq!(&bytes[..expected], &encoded[offset..offset + expected]);
        assert_eq!(indicator, (encoded.len() - offset) as SQLLEN);
        assert_eq!(
            return_code,
            if offset + expected == encoded.len() {
                SQL_SUCCESS
            } else {
                SQL_SUCCESS_WITH_INFO
            }
        );
    }

    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free statement");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free dbc");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free env");
}

/// `SQLGetData` distinguishes a never-executed statement (HY010) from an
/// executed statement without a result set (24000), and a re-execute or a
/// cursor reset replaces the state.
#[test]
fn statement_get_data_cursor_state_without_a_result_set() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));

    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (allocated, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(allocated, SQL_SUCCESS);

    // Never executed.
    assert_eq!(get_data(stmt, 1, SQL_C_CHAR, 64).0, SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY010", "get_data before execute");

    // Prepared but not executed.
    let mut prepared = CUSTOMER_QUERY.to_vec();
    assert_eq!(
        prepare(stmt, Some(prepared.as_mut_slice()), NTS),
        SQL_SUCCESS
    );
    assert_eq!(get_data(stmt, 1, SQL_C_CHAR, 64).0, SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY010", "get_data after prepare");

    // A successful non-query leaves the statement executed with no result set.
    execute(stmt, NO_RESULT_QUERY);
    assert_eq!(get_data(stmt, 1, SQL_C_CHAR, 64).0, SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "24000", "get_data after non-query");

    // A later SELECT execute replaces the non-query state.
    execute(stmt, CUSTOMER_QUERY);
    assert_eq!(fetch(stmt), SQL_SUCCESS);
    let (return_code, text, indicator) = get_data(stmt, 1, SQL_C_CHAR, 64);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(text.as_deref(), Some("1"));
    assert_eq!(indicator, Some(1));

    // SQLFreeStmt(SQL_CLOSE) with no cursor open has no effect: the executed
    // non-query state survives, so the next read is still 24000.
    execute(stmt, NO_RESULT_QUERY);
    expect_success(free_stmt(stmt, SQL_CLOSE), "free_stmt SQL_CLOSE");
    assert_eq!(get_data(stmt, 1, SQL_C_CHAR, 64).0, SQL_ERROR);
    expect_sqlstate(
        SQL_HANDLE_STMT,
        stmt,
        "24000",
        "get_data after closing a non-query",
    );

    // SQLCloseCursor with no cursor open stays 24000, even after a non-query.
    execute(stmt, NO_RESULT_QUERY);
    assert_eq!(close_cursor(stmt), SQL_ERROR);
    expect_sqlstate(
        SQL_HANDLE_STMT,
        stmt,
        "24000",
        "close cursor on a non-query",
    );

    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free statement");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free dbc");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free env");
}

/// A continuation that changes `BufferLength` re-runs the whole-part
/// conversion check, so the encoded-value cache does not bypass `22003`.
#[test]
fn statement_get_data_continuation_revalidates_a_changed_buffer_length() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));

    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (allocated, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(allocated, SQL_SUCCESS);

    // A 6-byte buffer returns the whole part that fits ("5000.") and reports
    // the 7 bytes available at the start of the call.
    positioned(stmt, DECIMAL_QUERY);
    let (return_code, text, indicator) = get_data(stmt, 1, SQL_C_CHAR, 6);
    assert_eq!(return_code, SQL_SUCCESS_WITH_INFO);
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "01004", "decimal part read");
    assert_eq!(text.as_deref(), Some("5000."));
    assert_eq!(indicator, Some(7));

    // The next call changes BufferLength, so the conversion re-runs: a 4-byte
    // buffer cannot hold the four whole digits, and the cached bytes do not
    // suppress the whole-part check.
    let (return_code, _, _) = get_data(stmt, 1, SQL_C_CHAR, 4);
    assert_eq!(return_code, SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "22003", "shrinking buffer");

    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free statement");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free dbc");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free env");
}

/// A target-type change mid-part starts the read over for the new target.
#[test]
fn statement_get_data_target_type_change_restarts_a_part_read() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));

    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (allocated, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(allocated, SQL_SUCCESS);

    // Part of "Alice" as ANSI, reporting 5 bytes remaining.
    positioned(stmt, NAME_QUERY);
    let (return_code, text, indicator) = get_data(stmt, 1, SQL_C_CHAR, 3);
    assert_eq!(return_code, SQL_SUCCESS_WITH_INFO);
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "01004", "ANSI part read");
    assert_eq!(text.as_deref(), Some("Al"));
    assert_eq!(indicator, Some(5));

    // SQL_C_WCHAR is a different target type, so the read starts at offset 0
    // and reports the whole UTF-16LE value's byte length.
    let (return_code, indicator, bytes) = get_data_bytes(stmt, 1, SQL_C_WCHAR, 4);
    assert_eq!(return_code, SQL_SUCCESS_WITH_INFO);
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "01004", "wide part read");
    assert_eq!(indicator, 10);
    assert_eq!(&bytes[..4], [b'A', 0, 0, 0]);

    let (return_code, indicator, bytes) = get_data_bytes(stmt, 1, SQL_C_WCHAR, 64);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(indicator, 8);
    assert_eq!(&bytes[..8], utf16("lice").as_slice());
    assert_eq!(&bytes[8..10], [0, 0]);

    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free statement");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free dbc");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free env");
}

/// A column change mid-part starts the read over from offset 0.
#[test]
fn statement_get_data_column_change_restarts_a_part_read() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));

    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (allocated, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(allocated, SQL_SUCCESS);

    positioned(stmt, NAME_COUNTRY_QUERY);

    // Read column 2 ("Alice") partially.
    let (return_code, text, indicator) = get_data(stmt, 2, SQL_C_CHAR, 3);
    assert_eq!(return_code, SQL_SUCCESS_WITH_INFO);
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "01004", "column 2 part read");
    assert_eq!(text.as_deref(), Some("Al"));
    assert_eq!(indicator, Some(5));

    // Read column 3 ("US") fully; a different column starts over.
    let (return_code, text, indicator) = get_data(stmt, 3, SQL_C_CHAR, 64);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(text.as_deref(), Some("US"));
    assert_eq!(indicator, Some(2));

    // Returning to column 2 restarts it from offset 0, not the earlier part.
    let (return_code, text, indicator) = get_data(stmt, 2, SQL_C_CHAR, 3);
    assert_eq!(return_code, SQL_SUCCESS_WITH_INFO);
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "01004", "column 2 restart");
    assert_eq!(text.as_deref(), Some("Al"));
    assert_eq!(indicator, Some(5));

    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free statement");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free dbc");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free env");
}

fn set_attribute(stmt: SQLHSTMT, attribute: SQLINTEGER, value: isize) -> SQLRETURN {
    // SAFETY: the statement handle is live and integer attributes are passed by
    // value in ValuePtr.
    unsafe { SQLSetStmtAttr(stmt, attribute, value as SQLPOINTER, 0) }
}

fn set_pointer(stmt: SQLHSTMT, attribute: SQLINTEGER, value: SQLPOINTER) -> SQLRETURN {
    // SAFETY: the statement handle is live and pointer attributes pass the
    // address by value in ValuePtr.
    unsafe { SQLSetStmtAttr(stmt, attribute, value, 0) }
}

fn set_pos(
    stmt: SQLHSTMT,
    row_number: SQLSETPOSIROW,
    operation: SQLUSMALLINT,
    lock_type: SQLUSMALLINT,
) -> SQLRETURN {
    // SAFETY: the statement handle is live; the call has no out pointers.
    unsafe { SQLSetPos(stmt, row_number, operation, lock_type) }
}

fn static_block_cursor(stmt: SQLHSTMT, rowset_size: usize) {
    assert_eq!(
        set_attribute(stmt, SQL_ATTR_CURSOR_TYPE, SQL_CURSOR_STATIC),
        SQL_SUCCESS
    );
    assert_eq!(
        set_attribute(stmt, SQL_ATTR_ROW_ARRAY_SIZE, rowset_size as isize),
        SQL_SUCCESS
    );
}

/// A scrollable block rowset reads the positioned row: the first row of the
/// rowset after a fetch, and the row named by `SQLSetPos(SQL_POSITION)`.
#[test]
fn get_data_block_rowset_reads_positioned_row() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (allocated, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(allocated, SQL_SUCCESS);

    static_block_cursor(stmt, 2);
    execute(stmt, CUSTOMER_QUERY);

    assert_eq!(fetch_scroll(stmt, SQL_FETCH_NEXT, 0), SQL_SUCCESS);
    let (return_code, text, indicator) = get_data(stmt, 1, SQL_C_CHAR, 32);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(text.as_deref(), Some("1"));
    assert_eq!(indicator, Some(1));

    // SQL_POSITION 2 positions on the second row of the current rowset.
    assert_eq!(
        set_pos(stmt, 2, SQL_POSITION, SQL_LOCK_NO_CHANGE),
        SQL_SUCCESS
    );
    let (return_code, text, indicator) = get_data(stmt, 1, SQL_C_CHAR, 32);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(text.as_deref(), Some("2"));
    assert_eq!(indicator, Some(1));

    // RELATIVE 2 moves the rowset start from row 1 to row 3.
    assert_eq!(fetch_scroll(stmt, SQL_FETCH_RELATIVE, 2), SQL_SUCCESS);
    let (return_code, text, indicator) = get_data(stmt, 1, SQL_C_CHAR, 32);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(text.as_deref(), Some("3"));
    assert_eq!(indicator, Some(1));

    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free statement");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free dbc");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free env");
}

/// A partial scrollable block rowset reads its first fetched row.
#[test]
fn get_data_block_rowset_partial_rowset_reads_first_row() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (allocated, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(allocated, SQL_SUCCESS);

    static_block_cursor(stmt, 4);
    let mut statuses = [0xFFFFu16; 4];
    let mut fetched: SQLULEN = 99;
    assert_eq!(
        set_pointer(stmt, SQL_ATTR_ROW_STATUS_PTR, statuses.as_mut_ptr().cast()),
        SQL_SUCCESS
    );
    assert_eq!(
        set_pointer(
            stmt,
            SQL_ATTR_ROWS_FETCHED_PTR,
            std::ptr::addr_of_mut!(fetched).cast(),
        ),
        SQL_SUCCESS
    );
    execute(stmt, CUSTOMER_QUERY);

    assert_eq!(fetch_scroll(stmt, SQL_FETCH_NEXT, 0), SQL_SUCCESS);
    assert_eq!((fetched, statuses), (4, [SQL_ROW_SUCCESS; 4]));
    let (return_code, text, indicator) = get_data(stmt, 1, SQL_C_CHAR, 32);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(text.as_deref(), Some("1"));
    assert_eq!(indicator, Some(1));

    // The second fetch is a partial rowset of rows 5-6.
    statuses = [0xFFFF; 4];
    fetched = 99;
    assert_eq!(fetch_scroll(stmt, SQL_FETCH_NEXT, 0), SQL_SUCCESS);
    assert_eq!(
        (fetched, statuses),
        (
            2,
            [
                SQL_ROW_SUCCESS,
                SQL_ROW_SUCCESS,
                SQL_ROW_NOROW,
                SQL_ROW_NOROW
            ]
        )
    );
    let (return_code, text, indicator) = get_data(stmt, 1, SQL_C_CHAR, 32);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(text.as_deref(), Some("5"));
    assert_eq!(indicator, Some(1));

    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free statement");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free dbc");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free env");
}

/// `SQL_RD_OFF` suppresses bound-column retrieval only; `SQLGetData` still
/// reads the positioned row of a scrollable block rowset.
#[test]
fn get_data_block_rowset_retrieve_data_off_reads_positioned_row() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (allocated, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(allocated, SQL_SUCCESS);

    static_block_cursor(stmt, 2);
    assert_eq!(
        set_attribute(stmt, SQL_ATTR_RETRIEVE_DATA, SQL_RD_OFF),
        SQL_SUCCESS
    );
    execute(stmt, CUSTOMER_QUERY);

    assert_eq!(fetch_scroll(stmt, SQL_FETCH_NEXT, 0), SQL_SUCCESS);
    let (return_code, text, indicator) = get_data(stmt, 1, SQL_C_CHAR, 32);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(text.as_deref(), Some("1"));
    assert_eq!(indicator, Some(1));

    assert_eq!(
        set_pos(stmt, 2, SQL_POSITION, SQL_LOCK_NO_CHANGE),
        SQL_SUCCESS
    );
    let (return_code, text, indicator) = get_data(stmt, 1, SQL_C_CHAR, 32);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(text.as_deref(), Some("2"));
    assert_eq!(indicator, Some(1));

    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free statement");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free dbc");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free env");
}

/// `SQLGetData(0)` on a scrollable block rowset reads the positioned row's
/// bookmark.
#[test]
fn get_data_block_rowset_bookmark_reads_positioned_row() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (allocated, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(allocated, SQL_SUCCESS);

    static_block_cursor(stmt, 2);
    assert_eq!(
        set_attribute(stmt, SQL_ATTR_USE_BOOKMARKS, SQL_UB_VARIABLE),
        SQL_SUCCESS
    );
    execute(stmt, CUSTOMER_QUERY);

    assert_eq!(fetch_scroll(stmt, SQL_FETCH_NEXT, 0), SQL_SUCCESS);
    let (return_code, indicator, bytes) = get_data_bytes(stmt, 0, SQL_C_VARBOOKMARK, 8);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(indicator, 8);
    assert_eq!(bytes, 1u64.to_le_bytes().to_vec());

    assert_eq!(
        set_pos(stmt, 2, SQL_POSITION, SQL_LOCK_NO_CHANGE),
        SQL_SUCCESS
    );
    let (return_code, indicator, bytes) = get_data_bytes(stmt, 0, SQL_C_VARBOOKMARK, 8);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(indicator, 8);
    assert_eq!(bytes, 2u64.to_le_bytes().to_vec());

    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free statement");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free dbc");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free env");
}

/// A consumed column on a scrollable block rowset answers `SQL_NO_DATA`.
#[test]
fn get_data_block_rowset_consumed_column_is_no_data() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (allocated, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(allocated, SQL_SUCCESS);

    static_block_cursor(stmt, 2);
    execute(stmt, CUSTOMER_QUERY);
    assert_eq!(fetch_scroll(stmt, SQL_FETCH_NEXT, 0), SQL_SUCCESS);

    let (return_code, text, indicator) = get_data(stmt, 1, SQL_C_CHAR, 32);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(text.as_deref(), Some("1"));
    assert_eq!(indicator, Some(1));

    let (return_code, _, _) = get_data(stmt, 1, SQL_C_CHAR, 32);
    assert_eq!(return_code, SQL_NO_DATA);

    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free statement");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free dbc");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free env");
}

/// A forward-only block rowset keeps `HY109` even with `SQL_GD_BLOCK`
/// advertised.
#[test]
fn get_data_block_rowset_forward_only_is_hy109() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (allocated, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(allocated, SQL_SUCCESS);

    assert_eq!(set_attribute(stmt, SQL_ATTR_ROW_ARRAY_SIZE, 2), SQL_SUCCESS);
    execute(stmt, CUSTOMER_QUERY);
    assert_eq!(fetch(stmt), SQL_SUCCESS);

    let (return_code, _, _) = get_data_bytes(stmt, 1, SQL_C_SLONG, 0);
    assert_eq!(return_code, SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY109", "forward-only block rowset");

    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free statement");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free dbc");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free env");
}

/// A scrollable block rowset before the first fetch and past the end is
/// `24000`.
#[test]
fn get_data_block_rowset_before_fetch_and_past_end_is_24000() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (allocated, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(allocated, SQL_SUCCESS);

    static_block_cursor(stmt, 2);
    execute(stmt, CUSTOMER_QUERY);

    let (return_code, _, _) = get_data(stmt, 1, SQL_C_CHAR, 32);
    assert_eq!(return_code, SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "24000", "before the first fetch");

    assert_eq!(fetch_scroll(stmt, SQL_FETCH_NEXT, 0), SQL_SUCCESS);
    assert_eq!(fetch_scroll(stmt, SQL_FETCH_NEXT, 0), SQL_SUCCESS);
    assert_eq!(fetch_scroll(stmt, SQL_FETCH_NEXT, 0), SQL_SUCCESS);
    assert_eq!(fetch_scroll(stmt, SQL_FETCH_NEXT, 0), SQL_NO_DATA);

    let (return_code, _, _) = get_data(stmt, 1, SQL_C_CHAR, 32);
    assert_eq!(return_code, SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "24000", "past the end");

    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free statement");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free dbc");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free env");
}

/// A positioned row deleted through `SQLSetPos` is `HY109` for `SQLGetData`.
#[test]
fn get_data_block_rowset_deleted_row_is_hy109() {
    let sidecar = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    sidecar.set_mode("set-pos");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (allocated, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(allocated, SQL_SUCCESS);

    static_block_cursor(stmt, 2);
    assert_eq!(
        set_attribute(stmt, SQL_ATTR_CONCURRENCY, SQL_CONCUR_LOCK),
        SQL_SUCCESS
    );
    execute(stmt, CUSTOMER_QUERY);
    assert_eq!(fetch_scroll(stmt, SQL_FETCH_NEXT, 0), SQL_SUCCESS);

    assert_eq!(
        set_pos(stmt, 1, SQL_DELETE, SQL_LOCK_NO_CHANGE),
        SQL_SUCCESS,
        "delete: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );

    let (return_code, _, _) = get_data(stmt, 1, SQL_C_CHAR, 32);
    assert_eq!(return_code, SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY109", "deleted positioned row");

    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free statement");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free dbc");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free env");
}

/// Deleting another row of the rowset positions the cursor on that deleted
/// row, so `SQLGetData` is `HY109` (every `SQLSetPos` operation positions the
/// cursor on `RowNumber`; ADR 0010 decisions 13 and 15).
#[test]
fn get_data_block_rowset_deleted_other_row_is_hy109() {
    let sidecar = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    sidecar.set_mode("set-pos");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (allocated, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(allocated, SQL_SUCCESS);

    static_block_cursor(stmt, 2);
    assert_eq!(
        set_attribute(stmt, SQL_ATTR_CONCURRENCY, SQL_CONCUR_LOCK),
        SQL_SUCCESS
    );
    execute(stmt, CUSTOMER_QUERY);
    assert_eq!(fetch_scroll(stmt, SQL_FETCH_NEXT, 0), SQL_SUCCESS);

    assert_eq!(
        set_pos(stmt, 2, SQL_DELETE, SQL_LOCK_NO_CHANGE),
        SQL_SUCCESS,
        "delete: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );

    let (return_code, _, _) = get_data(stmt, 1, SQL_C_CHAR, 32);
    assert_eq!(return_code, SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY109", "deleted positioned row");

    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free statement");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free dbc");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free env");
}

#[test]
fn statement_get_data_rejects_a_mismatched_cell() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    // Set before the environment spawns its sidecar.
    config.set_mode("exec-malformed-cell");

    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (allocated, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(allocated, SQL_SUCCESS);

    // The row with the type-mismatched value still fetches; reading the cell
    // is the protocol error.
    positioned(stmt, CUSTOMER_QUERY);
    let (return_code, _, _) = get_data_bytes(stmt, 1, SQL_C_SLONG, 0);
    assert_eq!(return_code, SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY000", "mismatched typed cell");

    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free statement");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free dbc");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free env");
}
