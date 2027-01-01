// Integration-test helpers run only under `cargo test`; clippy's test
// allowances do not cover helper functions outside `#[test]`.
#![allow(clippy::unwrap_used)]
#![allow(clippy::too_many_lines)]

//! SDK conformance: column-wise `SQLBindCol`.
//!
//! The golden replay covers the captured outcomes; this file pins the host
//! behavior the capture does not: the exact bound-buffer contents and
//! indicators for each C target family, NULL and truncation handling, unbind
//! and rebind, binding lifetime across both close paths, the bind-time error
//! paths, and that `SQLGetData` still reads a cell for a bound column.

use std::ffi::c_void;

use flex_odbc::odbc::convert::types::{
    SQL_C_BINARY, SQL_C_BIT, SQL_C_CHAR, SQL_C_DEFAULT, SQL_C_DOUBLE, SQL_C_GUID,
    SQL_C_INTERVAL_YEAR, SQL_C_LONG, SQL_C_NUMERIC, SQL_C_SHORT, SQL_C_SLONG, SQL_C_TINYINT,
    SQL_C_TYPE_DATE, SQL_C_TYPE_TIME, SQL_C_TYPE_TIMESTAMP, SQL_C_WCHAR,
};
use flex_odbc_test_harness::*;

const NTS: SQLINTEGER = SQL_NTS as SQLINTEGER;

const CUSTOMER_QUERY: &[u8] = b"select customer_id from customers order by customer_id\0";
const NAME_QUERY: &[u8] = b"select name from customers order by customer_id\0";
const DECIMAL_QUERY: &[u8] = b"select credit_limit from customers order by customer_id\0";
const RATING_QUERY: &[u8] = b"select rating from customers order by customer_id\0";
const ACTIVE_QUERY: &[u8] = b"select active from customers order by customer_id\0";
const CREATED_AT_QUERY: &[u8] = b"select created_at from customers order by customer_id\0";
const TWO_COLUMN_QUERY: &[u8] = b"select customer_id, name from customers order by customer_id\0";
const NULL_QUERY: &[u8] = b"select cast(null as int) as nullable_value\0";
const BINARY_QUERY: &[u8] = b"select cast(0x0001ff as varbinary(3)) as bin_value\0";
const GUID_QUERY: &[u8] =
    b"select cast('6f9619ff-8b86-d011-b42d-00c04fc964ff' as uniqueidentifier) as guid_value\0";
const NUM_TEXT_QUERY: &[u8] = b"select cast('1234.56' as varchar(20)) as num_text\0";
const BAD_NUM_TEXT_QUERY: &[u8] = b"select cast('12x' as varchar(20)) as num_text\0";
const DATE_TEXT_QUERY: &[u8] = b"select cast('2023-01-15' as varchar(20)) as date_text\0";
const TIME_TEXT_QUERY: &[u8] = b"select cast('10:30:00' as varchar(20)) as time_text\0";
const BAD_TS_TEXT_QUERY: &[u8] = b"select cast('2023-13-45' as varchar(20)) as bad_text\0";
const INTERVAL_QUERY: &[u8] = b"select 'INTERVAL ''63'' YEAR' as c1, 'INTERVAL ''11'' MONTH' as c2, 'INTERVAL ''63'' DAY' as c3, 'INTERVAL ''12'' HOUR' as c4, 'INTERVAL ''39'' MINUTE' as c5, 'INTERVAL ''59.163'' SECOND(3)' as c6, 'INTERVAL ''63-11'' YEAR TO MONTH' as c7, 'INTERVAL ''63 12'' DAY TO HOUR' as c8, 'INTERVAL ''63 12:39'' DAY TO MINUTE' as c9, 'INTERVAL ''63 12:39:59.163'' DAY TO SECOND(3)' as c10, 'INTERVAL ''12:39'' HOUR TO MINUTE' as c11, 'INTERVAL ''12:39:59.163'' HOUR TO SECOND(3)' as c12, 'INTERVAL ''39:59.163'' MINUTE TO SECOND(3)' as c13\0";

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

/// Execute, discarding any cursor the statement already has.
fn reexecute(stmt: SQLHSTMT, query: &[u8]) {
    let _ = close_cursor(stmt);
    execute(stmt, query);
}

fn bind(
    stmt: SQLHSTMT,
    column: SQLUSMALLINT,
    target_type: SQLSMALLINT,
    target: *mut c_void,
    buffer_length: SQLLEN,
    indicator: *mut SQLLEN,
) -> SQLRETURN {
    // SAFETY: the caller keeps the target and indicator valid while the
    // binding is in effect and sizes them for the C target.
    unsafe { SQLBindCol(stmt, column, target_type, target, buffer_length, indicator) }
}

fn utf16(text: &str) -> Vec<u8> {
    text.encode_utf16().flat_map(u16::to_le_bytes).collect()
}

/// Decode a lowercase or uppercase hex string into bytes.
fn hex(text: &str) -> Vec<u8> {
    text.as_bytes()
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap())
        .collect()
}

/// `SQLGetDescField` for a pointer field, returning the raw pointer value.
fn desc_pointer(desc: SQLHDESC, rec: SQLSMALLINT, field: SQLSMALLINT) -> (SQLRETURN, SQLPOINTER) {
    let mut value: SQLPOINTER = std::ptr::null_mut();
    // SAFETY: the descriptor handle is live and the output buffer is valid for
    // a pointer.
    let return_code = unsafe {
        SQLGetDescField(
            desc,
            rec,
            field,
            (&mut value as *mut SQLPOINTER).cast(),
            0,
            std::ptr::null_mut(),
        )
    };
    (return_code, value)
}

#[test]
fn statement_bind_col() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));

    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);

    let (stmt_return, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(stmt_return, SQL_SUCCESS);

    let mut data = [0xAAu8; 64];
    let mut indicator: SQLLEN = 77;

    // --- Character and wide targets ---------------------------------------
    execute(stmt, NAME_QUERY);
    assert_eq!(
        bind(
            stmt,
            1,
            SQL_C_CHAR,
            data.as_mut_ptr().cast(),
            data.len() as SQLLEN,
            &mut indicator,
        ),
        SQL_SUCCESS
    );
    assert_eq!(fetch(stmt), SQL_SUCCESS);
    assert_eq!(indicator, 5);
    assert_eq!(&data[..6], b"Alice\0");

    // SQL_C_WCHAR indicators are UTF-16 bytes (10 for "Alice").
    reexecute(stmt, NAME_QUERY);
    data = [0xAAu8; 64];
    assert_eq!(
        bind(
            stmt,
            1,
            SQL_C_WCHAR,
            data.as_mut_ptr().cast(),
            data.len() as SQLLEN,
            &mut indicator,
        ),
        SQL_SUCCESS
    );
    assert_eq!(fetch(stmt), SQL_SUCCESS);
    assert_eq!(indicator, 10);
    assert_eq!(&data[..10], utf16("Alice").as_slice());
    assert_eq!(&data[10..12], [0, 0]);

    // --- Fixed targets ignore BufferLength --------------------------------
    for (query, target_type, buffer_length, expected) in [
        (CUSTOMER_QUERY, SQL_C_SLONG, 0, 1_i32.to_le_bytes().to_vec()),
        // The ODBC 2.x signed identifiers share the 3.x signed layouts and keep
        // their original value in the descriptor.
        (CUSTOMER_QUERY, SQL_C_LONG, 0, 1_i32.to_le_bytes().to_vec()),
        (CUSTOMER_QUERY, SQL_C_SHORT, 0, 1_i16.to_le_bytes().to_vec()),
        (CUSTOMER_QUERY, SQL_C_TINYINT, 0, vec![1u8]),
        (
            RATING_QUERY,
            SQL_C_DOUBLE,
            0,
            4.5_f64.to_le_bytes().to_vec(),
        ),
        (ACTIVE_QUERY, SQL_C_BIT, 0, vec![1u8]),
        (
            CREATED_AT_QUERY,
            SQL_C_TYPE_TIMESTAMP,
            0,
            vec![
                0xe7, 0x07, 0x01, 0x00, 0x0f, 0x00, 0x0a, 0x00, 0x1e, 0x00, 0, 0, 0, 0, 0, 0,
            ],
        ),
    ] {
        reexecute(stmt, query);
        data = [0xAAu8; 64];
        assert_eq!(
            bind(
                stmt,
                1,
                target_type,
                data.as_mut_ptr().cast(),
                buffer_length,
                &mut indicator,
            ),
            SQL_SUCCESS,
            "bind target {target_type}"
        );
        assert_eq!(fetch(stmt), SQL_SUCCESS, "fetch target {target_type}");
        assert_eq!(
            (indicator, &data[..expected.len()]),
            (expected.len() as SQLLEN, expected.as_slice()),
            "target {target_type}"
        );
    }

    // --- The remaining target families ------------------------------------
    // SQL_C_DEFAULT resolves from the column's concise SQL type; the numeric,
    // GUID, interval, binary, and character-parsed targets convert through the
    // same matrix as SQLGetData.
    for (query, target_type, buffer_length, expected) in [
        (
            CUSTOMER_QUERY,
            SQL_C_DEFAULT,
            64,
            1_i32.to_le_bytes().to_vec(),
        ),
        (DECIMAL_QUERY, SQL_C_DEFAULT, 64, b"5000.00".to_vec()),
        (
            DECIMAL_QUERY,
            SQL_C_NUMERIC,
            0,
            hex("26000188130000000000000000000000000000"),
        ),
        (
            GUID_QUERY,
            SQL_C_GUID,
            0,
            hex("ff19966f868b11d0b42d00c04fc964ff"),
        ),
        (
            GUID_QUERY,
            SQL_C_BINARY,
            16,
            hex("ff19966f868b11d0b42d00c04fc964ff"),
        ),
        (
            GUID_QUERY,
            SQL_C_DEFAULT,
            16,
            hex("ff19966f868b11d0b42d00c04fc964ff"),
        ),
        (BINARY_QUERY, SQL_C_BINARY, 16, hex("0001ff")),
        (BINARY_QUERY, SQL_C_CHAR, 64, b"0001FF".to_vec()),
        (
            GUID_QUERY,
            SQL_C_CHAR,
            64,
            b"6F9619FF-8B86-D011-B42D-00C04FC964FF".to_vec(),
        ),
        (
            INTERVAL_QUERY,
            SQL_C_INTERVAL_YEAR,
            0,
            hex("01000000000000003f00000000000000000000000000000000000000"),
        ),
        (
            NUM_TEXT_QUERY,
            SQL_C_DOUBLE,
            0,
            1234.56_f64.to_le_bytes().to_vec(),
        ),
        (DATE_TEXT_QUERY, SQL_C_TYPE_DATE, 0, hex("e70701000f00")),
        (TIME_TEXT_QUERY, SQL_C_TYPE_TIME, 0, hex("0a001e000000")),
    ] {
        reexecute(stmt, query);
        data = [0xAAu8; 64];
        indicator = 0;
        assert_eq!(
            bind(
                stmt,
                1,
                target_type,
                data.as_mut_ptr().cast(),
                buffer_length,
                &mut indicator,
            ),
            SQL_SUCCESS,
            "bind target {target_type}"
        );
        assert_eq!(fetch(stmt), SQL_SUCCESS, "fetch target {target_type}");
        assert_eq!(
            (indicator, &data[..expected.len()]),
            (expected.len() as SQLLEN, expected.as_slice()),
            "target {target_type}"
        );
    }

    // Character numeric text into an integer target warns 01S07.
    reexecute(stmt, NUM_TEXT_QUERY);
    data = [0xAAu8; 64];
    indicator = 0;
    assert_eq!(
        bind(
            stmt,
            1,
            SQL_C_SLONG,
            data.as_mut_ptr().cast(),
            0,
            &mut indicator,
        ),
        SQL_SUCCESS
    );
    assert_eq!(fetch(stmt), SQL_SUCCESS_WITH_INFO);
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "01S07", "bound text fraction");
    assert_eq!(
        (indicator, &data[..4]),
        (4, 1234_i32.to_le_bytes().as_slice())
    );

    // A bound SQL_C_BINARY buffer reports the full length and warns 01004 when
    // the buffer is too small.
    reexecute(stmt, BINARY_QUERY);
    let mut short = [0xAAu8; 2];
    indicator = 0;
    assert_eq!(
        bind(
            stmt,
            1,
            SQL_C_BINARY,
            short.as_mut_ptr().cast(),
            short.len() as SQLLEN,
            &mut indicator,
        ),
        SQL_SUCCESS
    );
    assert_eq!(fetch(stmt), SQL_SUCCESS_WITH_INFO);
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "01004", "bound binary truncation");
    assert_eq!((indicator, &short), (3, &[0x00, 0x01]));

    // Invalid character numeric and temporal text fails the bound fetch.
    reexecute(stmt, BAD_NUM_TEXT_QUERY);
    data = [0xAAu8; 64];
    assert_eq!(
        bind(
            stmt,
            1,
            SQL_C_SLONG,
            data.as_mut_ptr().cast(),
            0,
            &mut indicator,
        ),
        SQL_SUCCESS
    );
    assert_eq!(fetch(stmt), SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "22018", "bound invalid numeric");
    reexecute(stmt, BAD_TS_TEXT_QUERY);
    assert_eq!(
        bind(
            stmt,
            1,
            SQL_C_TYPE_DATE,
            data.as_mut_ptr().cast(),
            0,
            &mut indicator,
        ),
        SQL_SUCCESS
    );
    assert_eq!(fetch(stmt), SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "22007", "bound invalid temporal");

    // --- Two columns in one fetch -----------------------------------------
    reexecute(stmt, TWO_COLUMN_QUERY);
    let mut id_value = 0_i32;
    let mut id_indicator: SQLLEN = 0;
    let mut name = [0xAAu8; 64];
    let mut name_indicator: SQLLEN = 0;
    assert_eq!(
        bind(
            stmt,
            1,
            SQL_C_SLONG,
            (&mut id_value as *mut i32).cast(),
            0,
            &mut id_indicator,
        ),
        SQL_SUCCESS
    );
    assert_eq!(
        bind(
            stmt,
            2,
            SQL_C_CHAR,
            name.as_mut_ptr().cast(),
            name.len() as SQLLEN,
            &mut name_indicator,
        ),
        SQL_SUCCESS
    );
    assert_eq!(fetch(stmt), SQL_SUCCESS);
    assert_eq!((id_value, id_indicator), (1, 4));
    assert_eq!((name_indicator, &name[..6]), (5, &b"Alice\0"[..]));

    // Release the second column with a full unbind (null target and null
    // indicator) so later one-column results do not fail the fetch on a
    // binding past their column count.
    assert_eq!(
        bind(
            stmt,
            2,
            SQL_C_CHAR,
            std::ptr::null_mut(),
            name.len() as SQLLEN,
            std::ptr::null_mut(),
        ),
        SQL_SUCCESS
    );

    // --- NULL data ---------------------------------------------------------
    reexecute(stmt, NULL_QUERY);
    let mut null_data = [0xAAu8; 4];
    indicator = 0;
    assert_eq!(
        bind(
            stmt,
            1,
            SQL_C_SLONG,
            null_data.as_mut_ptr().cast(),
            0,
            &mut indicator,
        ),
        SQL_SUCCESS
    );
    assert_eq!(fetch(stmt), SQL_SUCCESS);
    assert_eq!(indicator, SQL_NULL_DATA);
    assert_eq!(
        &null_data, &[0xAA; 4],
        "NULL leaves the data buffer untouched"
    );

    // A null indicator pointer with NULL data fails the fetch with 22002.
    reexecute(stmt, NULL_QUERY);
    assert_eq!(
        bind(
            stmt,
            1,
            SQL_C_SLONG,
            null_data.as_mut_ptr().cast(),
            0,
            std::ptr::null_mut(),
        ),
        SQL_SUCCESS
    );
    assert_eq!(fetch(stmt), SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "22002", "NULL without indicator");

    // --- Truncation --------------------------------------------------------
    reexecute(stmt, NAME_QUERY);
    let mut short = [0xAAu8; 3];
    indicator = 0;
    assert_eq!(
        bind(
            stmt,
            1,
            SQL_C_CHAR,
            short.as_mut_ptr().cast(),
            short.len() as SQLLEN,
            &mut indicator,
        ),
        SQL_SUCCESS
    );
    assert_eq!(fetch(stmt), SQL_SUCCESS_WITH_INFO);
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "01004", "bound truncation");
    // The reference reports the converted length (5), not SQL Server's 8.
    assert_eq!(indicator, 5);
    assert_eq!(&short, b"Al\0");

    // --- Unbind, unbind again, and SQL_UNBIND ------------------------------
    reexecute(stmt, NAME_QUERY);
    data = [0xAAu8; 64];
    assert_eq!(
        bind(
            stmt,
            1,
            SQL_C_CHAR,
            data.as_mut_ptr().cast(),
            data.len() as SQLLEN,
            &mut indicator,
        ),
        SQL_SUCCESS
    );
    assert_eq!(fetch(stmt), SQL_SUCCESS);
    assert_eq!(indicator, 5);

    // A null target with a null indicator unbinds, and unbinding an unbound
    // column also succeeds.
    assert_eq!(
        bind(
            stmt,
            1,
            SQL_C_CHAR,
            std::ptr::null_mut(),
            data.len() as SQLLEN,
            std::ptr::null_mut(),
        ),
        SQL_SUCCESS
    );
    assert_eq!(
        bind(
            stmt,
            1,
            SQL_C_CHAR,
            std::ptr::null_mut(),
            data.len() as SQLLEN,
            std::ptr::null_mut(),
        ),
        SQL_SUCCESS
    );
    data = [0xAAu8; 64];
    indicator = 77;
    assert_eq!(fetch(stmt), SQL_SUCCESS);
    assert_eq!(indicator, 77);
    assert_eq!(data, [0xAAu8; 64]);

    // SQLFreeStmt(SQL_UNBIND) clears every binding.
    reexecute(stmt, NAME_QUERY);
    data = [0xAAu8; 64];
    assert_eq!(
        bind(
            stmt,
            1,
            SQL_C_CHAR,
            data.as_mut_ptr().cast(),
            data.len() as SQLLEN,
            &mut indicator,
        ),
        SQL_SUCCESS
    );
    assert_eq!(fetch(stmt), SQL_SUCCESS);
    assert_eq!(free_stmt(stmt, SQL_UNBIND), SQL_SUCCESS);
    data = [0xAAu8; 64];
    indicator = 77;
    assert_eq!(fetch(stmt), SQL_SUCCESS);
    assert_eq!(indicator, 77);
    assert_eq!(data, [0xAAu8; 64]);

    // --- Rebind ------------------------------------------------------------
    reexecute(stmt, NAME_QUERY);
    let mut first = [0u8; 64];
    let mut first_indicator: SQLLEN = 0;
    assert_eq!(
        bind(
            stmt,
            1,
            SQL_C_CHAR,
            first.as_mut_ptr().cast(),
            first.len() as SQLLEN,
            &mut first_indicator,
        ),
        SQL_SUCCESS
    );
    assert_eq!(fetch(stmt), SQL_SUCCESS);
    assert_eq!((first_indicator, &first[..6]), (5, &b"Alice\0"[..]));

    let mut second = [0u8; 64];
    let mut second_indicator: SQLLEN = 0;
    assert_eq!(
        bind(
            stmt,
            1,
            SQL_C_CHAR,
            second.as_mut_ptr().cast(),
            second.len() as SQLLEN,
            &mut second_indicator,
        ),
        SQL_SUCCESS
    );
    assert_eq!(fetch(stmt), SQL_SUCCESS);
    assert_eq!((second_indicator, &second[..4]), (3, &b"Bob\0"[..]));
    // The already-fetched row was not written to the new buffer; only the
    // next row was, which left the first buffer at "Alice".
    assert_eq!((first_indicator, &first[..6]), (5, &b"Alice\0"[..]));

    // --- Binding survives SQLCloseCursor and re-execute -------------------
    reexecute(stmt, NAME_QUERY);
    data = [0xAAu8; 64];
    assert_eq!(
        bind(
            stmt,
            1,
            SQL_C_CHAR,
            data.as_mut_ptr().cast(),
            data.len() as SQLLEN,
            &mut indicator,
        ),
        SQL_SUCCESS
    );
    assert_eq!(fetch(stmt), SQL_SUCCESS);
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);
    execute(stmt, NAME_QUERY);
    data = [0u8; 64];
    assert_eq!(fetch(stmt), SQL_SUCCESS);
    assert_eq!((indicator, &data[..6]), (5, &b"Alice\0"[..]));

    // --- Binding survives SQLFreeStmt(SQL_CLOSE) --------------------------
    assert_eq!(free_stmt(stmt, SQL_CLOSE), SQL_SUCCESS);
    execute(stmt, NAME_QUERY);
    data = [0u8; 64];
    assert_eq!(fetch(stmt), SQL_SUCCESS);
    assert_eq!((indicator, &data[..6]), (5, &b"Alice\0"[..]));

    // --- Bind-time errors --------------------------------------------------
    // Column 0 is the bookmark column (bookmarks are off).
    assert_eq!(
        bind(
            stmt,
            0,
            SQL_C_CHAR,
            data.as_mut_ptr().cast(),
            data.len() as SQLLEN,
            &mut indicator,
        ),
        SQL_ERROR
    );
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "07009", "bookmark column");

    // Column 2 of the one-column name query is past the result.
    assert_eq!(
        bind(
            stmt,
            2,
            SQL_C_CHAR,
            data.as_mut_ptr().cast(),
            data.len() as SQLLEN,
            &mut indicator,
        ),
        SQL_ERROR
    );
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "07009", "out of range");

    // Unknown C targets are HY003; every reference-defined target binds.
    reexecute(stmt, CUSTOMER_QUERY);
    assert_eq!(
        bind(
            stmt,
            1,
            9999,
            data.as_mut_ptr().cast(),
            data.len() as SQLLEN,
            &mut indicator,
        ),
        SQL_ERROR
    );
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY003", "unknown C target");
    for target_type in [
        SQL_C_DEFAULT,
        SQL_C_BINARY,
        SQL_C_NUMERIC,
        SQL_C_GUID,
        SQL_C_INTERVAL_YEAR,
    ] {
        assert_eq!(
            bind(
                stmt,
                1,
                target_type,
                data.as_mut_ptr().cast(),
                data.len() as SQLLEN,
                &mut indicator,
            ),
            SQL_SUCCESS,
            "target {target_type}"
        );
    }

    // A negative buffer length is a length error.
    assert_eq!(
        bind(
            stmt,
            1,
            SQL_C_CHAR,
            data.as_mut_ptr().cast(),
            -1,
            &mut indicator,
        ),
        SQL_ERROR
    );
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY090", "negative buffer");

    // --- SQLGetData still reads a bound column ----------------------------
    reexecute(stmt, CUSTOMER_QUERY);
    data = [0u8; 64];
    assert_eq!(
        bind(
            stmt,
            1,
            SQL_C_SLONG,
            data.as_mut_ptr().cast(),
            0,
            &mut indicator,
        ),
        SQL_SUCCESS
    );
    assert_eq!(fetch(stmt), SQL_SUCCESS);
    let (return_code, text, get_data_indicator) = get_data(stmt, 1, SQL_C_CHAR, 64);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(text.as_deref(), Some("1"));
    assert_eq!(get_data_indicator, Some(1));

    // --- Stale and disconnected handles ----------------------------------
    let (allocated, stale) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(allocated, SQL_SUCCESS);
    assert_eq!(free_handle(SQL_HANDLE_STMT, stale), SQL_SUCCESS);
    assert_eq!(
        bind(
            stale,
            1,
            SQL_C_CHAR,
            data.as_mut_ptr().cast(),
            data.len() as SQLLEN,
            &mut indicator,
        ),
        SQL_INVALID_HANDLE
    );

    // SQLDisconnect invalidates the connection's live statements (ADR 0045 D1).
    expect_success(disconnect(dbc), "SQLDisconnect");
    assert_eq!(
        bind(
            stmt,
            1,
            SQL_C_CHAR,
            data.as_mut_ptr().cast(),
            data.len() as SQLLEN,
            &mut indicator,
        ),
        SQL_INVALID_HANDLE
    );

    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}

/// The ODBC 2.x signed C identifiers bind and keep their original value in the
/// ARD `SQL_DESC_CONCISE_TYPE` while the fetch uses the 3.x signed layout
/// (Appendix D footnote [j]).
#[test]
fn bind_col_odbc2_signed_targets_keep_their_descriptor_value() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));

    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (return_code, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(return_code, SQL_SUCCESS);

    let mut data = [0xAAu8; 64];
    let mut indicator: SQLLEN = 77;
    let (return_code, ard) = get_stmt_attr_handle(stmt, SQL_ATTR_APP_ROW_DESC);
    assert_eq!(return_code, SQL_SUCCESS, "read the implicit ARD");

    // Column 0 (the bookmark) accepts the ODBC 2.x identifier before the
    // bookmark-mode check, so with bookmarks off it is 07009, not HY003.
    reexecute(stmt, CUSTOMER_QUERY);
    assert_eq!(
        bind(
            stmt,
            0,
            SQL_C_LONG,
            data.as_mut_ptr().cast(),
            0,
            &mut indicator,
        ),
        SQL_ERROR,
        "bookmark column with an ODBC 2.x target"
    );
    expect_sqlstate(
        SQL_HANDLE_STMT,
        stmt,
        "07009",
        "bookmark column with an ODBC 2.x target",
    );

    for target_type in [SQL_C_LONG, SQL_C_SHORT, SQL_C_TINYINT] {
        reexecute(stmt, CUSTOMER_QUERY);
        assert_eq!(
            bind(
                stmt,
                1,
                target_type,
                data.as_mut_ptr().cast(),
                0,
                &mut indicator,
            ),
            SQL_SUCCESS,
            "bind target {target_type}"
        );
        let (return_code, value) =
            get_desc_field_numeric(ard, 1, SQL_DESC_CONCISE_TYPE as SQLSMALLINT);
        assert_eq!(
            (return_code, value),
            (SQL_SUCCESS, target_type as SQLLEN),
            "descriptor round-trip for {target_type}"
        );
    }

    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free STMT");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}

/// `SQLBindCol` writes the length to `SQL_DESC_OCTET_LENGTH_PTR` when that is a
/// separate buffer from the indicator: the indicator returns only
/// `SQL_NULL_DATA`, the octet-length cell returns every other value and is left
/// unmodified on NULL data.
#[test]
fn bind_col_separate_indicator_and_octet_length() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));

    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (return_code, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(return_code, SQL_SUCCESS);
    let (return_code, ard) = get_stmt_attr_handle(stmt, SQL_ATTR_APP_ROW_DESC);
    assert_eq!(return_code, SQL_SUCCESS, "read the implicit ARD");

    let mut data = [0xAAu8; 64];
    let mut indicator: SQLLEN = 77;
    let mut octet_length: SQLLEN = 77;
    reexecute(stmt, CUSTOMER_QUERY);
    assert_eq!(
        bind(
            stmt,
            1,
            SQL_C_SLONG,
            data.as_mut_ptr().cast(),
            0,
            &mut indicator,
        ),
        SQL_SUCCESS
    );
    assert_eq!(
        set_desc_field_pointer(
            ard,
            1,
            SQL_DESC_OCTET_LENGTH_PTR as SQLSMALLINT,
            Some((&mut octet_length as *mut SQLLEN).cast()),
        ),
        SQL_SUCCESS
    );
    assert_eq!(fetch(stmt), SQL_SUCCESS);
    assert_eq!(indicator, 0, "indicator for a successful fixed read");
    assert_eq!(octet_length, 4, "separate octet-length cell");

    let mut text_buffer = [0xAAu8; 64];
    let mut text_indicator: SQLLEN = 77;
    let mut text_octet_length: SQLLEN = 77;
    reexecute(stmt, NAME_QUERY);
    assert_eq!(
        bind(
            stmt,
            1,
            SQL_C_CHAR,
            text_buffer.as_mut_ptr().cast(),
            text_buffer.len() as SQLLEN,
            &mut text_indicator,
        ),
        SQL_SUCCESS
    );
    assert_eq!(
        set_desc_field_pointer(
            ard,
            1,
            SQL_DESC_OCTET_LENGTH_PTR as SQLSMALLINT,
            Some((&mut text_octet_length as *mut SQLLEN).cast()),
        ),
        SQL_SUCCESS
    );
    assert_eq!(fetch(stmt), SQL_SUCCESS);
    assert_eq!(&text_buffer[..6], b"Alice\0");
    assert_eq!(text_indicator, 0);
    assert_eq!(text_octet_length, 5);

    let mut null_indicator: SQLLEN = 77;
    let mut null_octet_length: SQLLEN = 77;
    reexecute(stmt, NULL_QUERY);
    assert_eq!(
        bind(
            stmt,
            1,
            SQL_C_SLONG,
            data.as_mut_ptr().cast(),
            0,
            &mut null_indicator,
        ),
        SQL_SUCCESS
    );
    assert_eq!(
        set_desc_field_pointer(
            ard,
            1,
            SQL_DESC_OCTET_LENGTH_PTR as SQLSMALLINT,
            Some((&mut null_octet_length as *mut SQLLEN).cast()),
        ),
        SQL_SUCCESS
    );
    assert_eq!(fetch(stmt), SQL_SUCCESS);
    assert_eq!(null_indicator, SQL_NULL_DATA);
    assert_eq!(
        null_octet_length, 77,
        "a NULL cell leaves the separate octet-length cell unmodified"
    );

    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free STMT");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}

/// An ARD record at or above 1 bound through `SQLSetDescRec` (not
/// `SQLBindCol`) is fetched.
#[test]
fn bind_col_fetches_an_ard_record_bound_through_set_desc_rec() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));

    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (return_code, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(return_code, SQL_SUCCESS);
    let (return_code, ard) = get_stmt_attr_handle(stmt, SQL_ATTR_APP_ROW_DESC);
    assert_eq!(return_code, SQL_SUCCESS, "read the implicit ARD");

    reexecute(stmt, TWO_COLUMN_QUERY);
    let mut first_buffer = [0u8; 4];
    let mut first_indicator: SQLLEN = 0;
    assert_eq!(
        bind(
            stmt,
            1,
            SQL_C_SLONG,
            first_buffer.as_mut_ptr().cast(),
            0,
            &mut first_indicator,
        ),
        SQL_SUCCESS
    );
    let mut descriptor_buffer = [0xAAu8; 64];
    let mut descriptor_indicator: SQLLEN = 77;
    assert_eq!(
        set_desc_field_numeric(ard, 0, SQL_DESC_COUNT as SQLSMALLINT, 2, 0),
        SQL_SUCCESS
    );
    assert_eq!(
        set_desc_rec(
            ard,
            2,
            SQL_C_CHAR,
            0,
            64,
            0,
            0,
            Some(descriptor_buffer.as_mut_ptr().cast()),
            None,
            Some((&mut descriptor_indicator as *mut SQLLEN).cast()),
        ),
        SQL_SUCCESS,
        "SQLSetDescRec on ARD record 2"
    );
    assert_eq!(fetch(stmt), SQL_SUCCESS);
    assert_eq!(first_buffer, 1_i32.to_le_bytes());
    assert_eq!(&descriptor_buffer[..6], b"Alice\0");
    assert_eq!(descriptor_indicator, 5);

    // Rewriting SQL_DESC_DATA_PTR on the complete record is honored: the write
    // is not accepted and ignored.
    let mut rewritten_buffer = [0xAAu8; 64];
    reexecute(stmt, TWO_COLUMN_QUERY);
    assert_eq!(
        set_desc_field_pointer(
            ard,
            2,
            SQL_DESC_DATA_PTR as SQLSMALLINT,
            Some(rewritten_buffer.as_mut_ptr().cast()),
        ),
        SQL_SUCCESS
    );
    assert_eq!(fetch(stmt), SQL_SUCCESS);
    assert_eq!(&rewritten_buffer[..6], b"Alice\0");

    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free STMT");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}

/// A null-target `SQLBindCol` releases a binding written through the descriptor
/// (`SQLSetDescRec`/`SQLSetDescField`): the next fetch must not write the
/// application's buffer or indicator.
#[test]
fn bind_col_unbind_releases_a_descriptor_record_binding() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));

    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (return_code, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(return_code, SQL_SUCCESS);
    let (return_code, ard) = get_stmt_attr_handle(stmt, SQL_ATTR_APP_ROW_DESC);
    assert_eq!(return_code, SQL_SUCCESS, "read the implicit ARD");

    reexecute(stmt, TWO_COLUMN_QUERY);
    let mut descriptor_buffer = [0xAAu8; 64];
    let mut descriptor_indicator: SQLLEN = 77;
    assert_eq!(
        set_desc_rec(
            ard,
            1,
            SQL_C_CHAR,
            0,
            64,
            0,
            0,
            Some(descriptor_buffer.as_mut_ptr().cast()),
            None,
            Some((&mut descriptor_indicator as *mut SQLLEN).cast()),
        ),
        SQL_SUCCESS,
        "SQLSetDescRec on ARD record 1"
    );
    // Bind a later column so record 1 is not the trailing record and the
    // unbind cannot simply trim it away.
    let mut second_buffer = [0u8; 64];
    let mut second_indicator: SQLLEN = 0;
    assert_eq!(
        bind(
            stmt,
            2,
            SQL_C_CHAR,
            second_buffer.as_mut_ptr().cast(),
            second_buffer.len() as SQLLEN,
            &mut second_indicator,
        ),
        SQL_SUCCESS
    );

    // A null target unbinds the descriptor-bound column.
    assert_eq!(
        bind(
            stmt,
            1,
            SQL_C_CHAR,
            std::ptr::null_mut(),
            64,
            std::ptr::null_mut(),
        ),
        SQL_SUCCESS
    );

    descriptor_buffer = [0xAAu8; 64];
    descriptor_indicator = 77;
    assert_eq!(fetch(stmt), SQL_SUCCESS);
    assert_eq!(&second_buffer[..6], b"Alice\0");
    assert_eq!(second_indicator, 5);
    assert_eq!(
        descriptor_buffer, [0xAAu8; 64],
        "the unbound column 1 buffer must not be written"
    );
    assert_eq!(
        descriptor_indicator, 77,
        "the unbound column 1 indicator must not be written"
    );
    assert_eq!(
        get_desc_field_pointer(ard, 1, SQL_DESC_DATA_PTR as SQLSMALLINT),
        (SQL_SUCCESS, false),
        "the descriptor binding is gone after the unbind"
    );

    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free STMT");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}

/// A later `SQLBindCol` on a descriptor-bound column replaces the record's
/// binding: the fetch uses the `SQLBindCol` C type and buffer, not the stale
/// descriptor override.
#[test]
fn bind_col_rebind_replaces_a_descriptor_record_binding() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));

    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (return_code, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(return_code, SQL_SUCCESS);
    let (return_code, ard) = get_stmt_attr_handle(stmt, SQL_ATTR_APP_ROW_DESC);
    assert_eq!(return_code, SQL_SUCCESS, "read the implicit ARD");

    reexecute(stmt, CUSTOMER_QUERY);
    let mut descriptor_buffer = [0xAAu8; 4];
    let mut descriptor_indicator: SQLLEN = 77;
    assert_eq!(
        set_desc_rec(
            ard,
            1,
            SQL_C_SLONG,
            0,
            4,
            0,
            0,
            Some(descriptor_buffer.as_mut_ptr().cast()),
            None,
            Some((&mut descriptor_indicator as *mut SQLLEN).cast()),
        ),
        SQL_SUCCESS,
        "SQLSetDescRec on ARD record 1"
    );

    // The later SQLBindCol wins: its C type (character) and buffer are used.
    let mut bound_buffer = [0xAAu8; 64];
    let mut bound_indicator: SQLLEN = 77;
    assert_eq!(
        bind(
            stmt,
            1,
            SQL_C_CHAR,
            bound_buffer.as_mut_ptr().cast(),
            bound_buffer.len() as SQLLEN,
            &mut bound_indicator,
        ),
        SQL_SUCCESS
    );
    assert_eq!(fetch(stmt), SQL_SUCCESS);
    assert_eq!(
        &bound_buffer[..2],
        b"1\0",
        "the fetch uses the SQLBindCol character buffer"
    );
    assert_eq!(bound_indicator, 1);
    assert_eq!(
        descriptor_buffer, [0xAAu8; 4],
        "the stale descriptor buffer must not be written"
    );

    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free STMT");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}

#[test]
fn bind_col_rejects_a_column_number_above_the_host_cap() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));

    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (return_code, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(return_code, SQL_SUCCESS);

    let mut data = [0xAAu8; 64];
    let mut indicator: SQLLEN = 77;

    // An in-range bind before an execute: the result-column check is deferred,
    // but the host cap is not.
    assert_eq!(
        bind(
            stmt,
            1,
            SQL_C_CHAR,
            data.as_mut_ptr().cast(),
            data.len() as SQLLEN,
            &mut indicator,
        ),
        SQL_SUCCESS
    );

    let (return_code, ard) = get_stmt_attr_handle(stmt, SQL_ATTR_APP_ROW_DESC);
    assert_eq!(return_code, SQL_SUCCESS, "read the implicit ARD");
    let descriptor_count = |desc: SQLHDESC| {
        let (return_code, value) = get_desc_field_numeric(desc, 0, SQL_DESC_COUNT as SQLSMALLINT);
        assert_eq!(return_code, SQL_SUCCESS, "read SQL_DESC_COUNT");
        value
    };
    assert_eq!(descriptor_count(ard), 1);

    let before = config.reported();
    for column in [(SQLSMALLINT::MAX as SQLUSMALLINT) + 1, SQLUSMALLINT::MAX] {
        assert_eq!(
            bind(
                stmt,
                column,
                SQL_C_CHAR,
                data.as_mut_ptr().cast(),
                data.len() as SQLLEN,
                &mut indicator,
            ),
            SQL_ERROR,
            "column {column}"
        );
        expect_sqlstate(
            SQL_HANDLE_STMT,
            stmt,
            "07009",
            "column number above the host cap",
        );
    }

    // An indicator-only bind (null target, non-null indicator) grows the record
    // and is subject to the cap just like a real bind.
    for column in [(SQLSMALLINT::MAX as SQLUSMALLINT) + 1, SQLUSMALLINT::MAX] {
        assert_eq!(
            bind(
                stmt,
                column,
                SQL_C_CHAR,
                std::ptr::null_mut(),
                data.len() as SQLLEN,
                &mut indicator,
            ),
            SQL_ERROR,
            "indicator-only column {column}"
        );
        expect_sqlstate(
            SQL_HANDLE_STMT,
            stmt,
            "07009",
            "indicator-only column number above the host cap",
        );
    }

    // A full unbind (null target and null indicator) is not a real bind: it is
    // unaffected by the cap at any column number and changes no record.
    assert_eq!(
        bind(
            stmt,
            SQLUSMALLINT::MAX,
            SQL_C_CHAR,
            std::ptr::null_mut(),
            data.len() as SQLLEN,
            std::ptr::null_mut(),
        ),
        SQL_SUCCESS,
        "a full unbind above the host cap still succeeds"
    );

    // Neither rejected bind grows the ARD or changes SQL_DESC_COUNT, and no
    // frame reaches the sidecar.
    assert_eq!(descriptor_count(ard), 1);
    assert_eq!(
        config.reported(),
        before,
        "SQLBindCol must not send a sidecar frame"
    );

    // The earlier binding is intact and still writes its buffer.
    execute(stmt, NAME_QUERY);
    assert_eq!(fetch(stmt), SQL_SUCCESS);
    assert_eq!(indicator, 5);
    assert_eq!(&data[..6], b"Alice\0");

    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free STMT");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}

/// An indicator-only binding (null `TargetValuePtr`, non-null
/// `StrLen_or_IndPtr`) writes the converted length or `SQL_NULL_DATA` to the
/// indicator and no data buffer.
#[test]
fn bind_col_indicator_only_fetch_writes_indicator_without_data() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (return_code, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(return_code, SQL_SUCCESS);

    let mut data = [0xAAu8; 64];
    let mut indicator: SQLLEN = 77;

    // Character target: the indicator receives the converted length and the
    // previously bound data buffer is not written.
    reexecute(stmt, NAME_QUERY);
    assert_eq!(
        bind(
            stmt,
            1,
            SQL_C_CHAR,
            data.as_mut_ptr().cast(),
            data.len() as SQLLEN,
            &mut indicator,
        ),
        SQL_SUCCESS
    );
    assert_eq!(fetch(stmt), SQL_SUCCESS);
    assert_eq!((indicator, &data[..6]), (5, &b"Alice\0"[..]));

    reexecute(stmt, NAME_QUERY);
    data = [0xAAu8; 64];
    indicator = 77;
    assert_eq!(
        bind(
            stmt,
            1,
            SQL_C_CHAR,
            std::ptr::null_mut(),
            data.len() as SQLLEN,
            &mut indicator,
        ),
        SQL_SUCCESS
    );
    assert_eq!(fetch(stmt), SQL_SUCCESS);
    assert_eq!(indicator, 5);
    assert_eq!(
        data, [0xAAu8; 64],
        "indicator-only leaves the old data buffer untouched"
    );

    // Fixed target: the indicator is the C type's size (4 for SQL_C_SLONG).
    reexecute(stmt, CUSTOMER_QUERY);
    data = [0xAAu8; 64];
    indicator = 77;
    assert_eq!(
        bind(
            stmt,
            1,
            SQL_C_SLONG,
            data.as_mut_ptr().cast(),
            0,
            &mut indicator,
        ),
        SQL_SUCCESS
    );
    assert_eq!(fetch(stmt), SQL_SUCCESS);
    assert_eq!((indicator, &data[..4]), (4, 1_i32.to_le_bytes().as_slice()));

    reexecute(stmt, CUSTOMER_QUERY);
    data = [0xAAu8; 64];
    indicator = 77;
    assert_eq!(
        bind(
            stmt,
            1,
            SQL_C_SLONG,
            std::ptr::null_mut(),
            0,
            &mut indicator,
        ),
        SQL_SUCCESS
    );
    assert_eq!(fetch(stmt), SQL_SUCCESS);
    assert_eq!(indicator, 4);
    assert_eq!(
        data, [0xAAu8; 64],
        "indicator-only leaves the old data buffer untouched"
    );

    // SQL_C_WCHAR indicator-only reports UTF-16 bytes (10 for "Alice").
    reexecute(stmt, NAME_QUERY);
    indicator = 77;
    assert_eq!(
        bind(
            stmt,
            1,
            SQL_C_WCHAR,
            std::ptr::null_mut(),
            64,
            &mut indicator,
        ),
        SQL_SUCCESS
    );
    assert_eq!(fetch(stmt), SQL_SUCCESS);
    assert_eq!(indicator, 10);

    // NULL data sets SQL_NULL_DATA.
    reexecute(stmt, NULL_QUERY);
    indicator = 77;
    assert_eq!(
        bind(
            stmt,
            1,
            SQL_C_SLONG,
            std::ptr::null_mut(),
            0,
            &mut indicator,
        ),
        SQL_SUCCESS
    );
    assert_eq!(fetch(stmt), SQL_SUCCESS);
    assert_eq!(indicator, SQL_NULL_DATA);

    // A too-small BufferLength still reports the full converted length and
    // returns SQL_SUCCESS: no data buffer is written, so nothing is truncated
    // and 01004 does not apply.
    reexecute(stmt, NAME_QUERY);
    indicator = 77;
    assert_eq!(
        bind(stmt, 1, SQL_C_CHAR, std::ptr::null_mut(), 3, &mut indicator,),
        SQL_SUCCESS
    );
    assert_eq!(fetch(stmt), SQL_SUCCESS);
    assert_eq!(indicator, 5);

    // Conversion still runs for an indicator-only binding: an invalid numeric
    // conversion fails the fetch.
    reexecute(stmt, BAD_NUM_TEXT_QUERY);
    indicator = 77;
    assert_eq!(
        bind(
            stmt,
            1,
            SQL_C_SLONG,
            std::ptr::null_mut(),
            0,
            &mut indicator,
        ),
        SQL_SUCCESS
    );
    assert_eq!(fetch(stmt), SQL_ERROR);
    expect_sqlstate(
        SQL_HANDLE_STMT,
        stmt,
        "22018",
        "indicator-only invalid numeric",
    );

    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free STMT");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}

/// Descriptor reads after an indicator-only bind and after a full unbind, and
/// `SQL_DESC_COUNT` growth and reset including indicator-only columns.
#[test]
fn bind_col_indicator_only_descriptor_and_unbind() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (return_code, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(return_code, SQL_SUCCESS);
    let (return_code, ard) = get_stmt_attr_handle(stmt, SQL_ATTR_APP_ROW_DESC);
    assert_eq!(return_code, SQL_SUCCESS, "read the implicit ARD");

    let descriptor_count = |desc: SQLHDESC| {
        let (return_code, value) = get_desc_field_numeric(desc, 0, SQL_DESC_COUNT as SQLSMALLINT);
        assert_eq!(return_code, SQL_SUCCESS, "read SQL_DESC_COUNT");
        value
    };

    reexecute(stmt, TWO_COLUMN_QUERY);
    let mut second_data = [0xAAu8; 64];
    let mut second_indicator: SQLLEN = 77;
    assert_eq!(
        bind(
            stmt,
            2,
            SQL_C_CHAR,
            second_data.as_mut_ptr().cast(),
            second_data.len() as SQLLEN,
            &mut second_indicator,
        ),
        SQL_SUCCESS
    );
    assert_eq!(descriptor_count(ard), 2);

    // An indicator-only bind below the count does not grow SQL_DESC_COUNT.
    let mut first_indicator: SQLLEN = 77;
    assert_eq!(
        bind(
            stmt,
            1,
            SQL_C_CHAR,
            std::ptr::null_mut(),
            64,
            &mut first_indicator,
        ),
        SQL_SUCCESS
    );
    assert_eq!(descriptor_count(ard), 2);

    // Descriptor reads after an indicator-only bind: DATA_PTR null,
    // INDICATOR_PTR and OCTET_LENGTH_PTR set to the indicator address, type
    // and octet length stored, count unchanged.
    assert_eq!(
        get_desc_field_pointer(ard, 1, SQL_DESC_DATA_PTR as SQLSMALLINT),
        (SQL_SUCCESS, false)
    );
    let indicator_address: SQLPOINTER = (&mut first_indicator as *mut SQLLEN).cast();
    assert_eq!(
        desc_pointer(ard, 1, SQL_DESC_INDICATOR_PTR as SQLSMALLINT),
        (SQL_SUCCESS, indicator_address)
    );
    assert_eq!(
        desc_pointer(ard, 1, SQL_DESC_OCTET_LENGTH_PTR as SQLSMALLINT),
        (SQL_SUCCESS, indicator_address)
    );
    assert_eq!(
        get_desc_field_numeric(ard, 1, SQL_DESC_CONCISE_TYPE as SQLSMALLINT),
        (SQL_SUCCESS, SQLLEN::from(SQL_C_CHAR))
    );
    assert_eq!(
        get_desc_field_numeric(ard, 1, SQL_DESC_OCTET_LENGTH as SQLSMALLINT),
        (SQL_SUCCESS, 64)
    );

    // The fetch writes the indicator-only column's indicator and the real
    // column's buffer.
    assert_eq!(fetch(stmt), SQL_SUCCESS);
    assert_eq!(first_indicator, 1, "customer_id as SQL_C_CHAR");
    assert_eq!((second_indicator, &second_data[..6]), (5, &b"Alice\0"[..]));

    // A full unbind (null target and null indicator) of the highest bound
    // column drops SQL_DESC_COUNT to the highest remaining bound column, which
    // is the indicator-only column 1.
    assert_eq!(
        bind(
            stmt,
            2,
            SQL_C_CHAR,
            std::ptr::null_mut(),
            64,
            std::ptr::null_mut(),
        ),
        SQL_SUCCESS
    );
    assert_eq!(descriptor_count(ard), 1);
    // Record 2 is now past SQL_DESC_COUNT, so SQLGetDescField returns
    // SQL_NO_DATA (reference: RecNumber greater than the current number of
    // descriptor records). The cleared-pointer read within the count is
    // covered by bind_col_unbind_releases_a_descriptor_record_binding.
    assert_eq!(
        get_desc_field_pointer(ard, 2, SQL_DESC_DATA_PTR as SQLSMALLINT),
        (SQL_NO_DATA, false)
    );
    assert_eq!(
        get_desc_field_pointer(ard, 2, SQL_DESC_INDICATOR_PTR as SQLSMALLINT),
        (SQL_NO_DATA, false)
    );
    assert_eq!(
        get_desc_field_pointer(ard, 2, SQL_DESC_OCTET_LENGTH_PTR as SQLSMALLINT),
        (SQL_NO_DATA, false)
    );

    // An indicator-only bind at a column above the count grows SQL_DESC_COUNT
    // to that column.
    let mut third_indicator: SQLLEN = 77;
    assert_eq!(
        bind(
            stmt,
            2,
            SQL_C_CHAR,
            std::ptr::null_mut(),
            64,
            &mut third_indicator,
        ),
        SQL_SUCCESS
    );
    assert_eq!(descriptor_count(ard), 2);

    // Full unbind of column 2 drops the count to the highest remaining bound
    // column (indicator-only column 1).
    assert_eq!(
        bind(
            stmt,
            2,
            SQL_C_CHAR,
            std::ptr::null_mut(),
            64,
            std::ptr::null_mut(),
        ),
        SQL_SUCCESS
    );
    assert_eq!(descriptor_count(ard), 1);

    // Full unbind of column 1 drops the count to 0; record 1 is now past
    // SQL_DESC_COUNT, so SQLGetDescField returns SQL_NO_DATA.
    assert_eq!(
        bind(
            stmt,
            1,
            SQL_C_CHAR,
            std::ptr::null_mut(),
            64,
            std::ptr::null_mut(),
        ),
        SQL_SUCCESS
    );
    assert_eq!(descriptor_count(ard), 0);
    assert_eq!(
        get_desc_field_pointer(ard, 1, SQL_DESC_DATA_PTR as SQLSMALLINT),
        (SQL_NO_DATA, false)
    );
    assert_eq!(
        get_desc_field_pointer(ard, 1, SQL_DESC_INDICATOR_PTR as SQLSMALLINT),
        (SQL_NO_DATA, false)
    );
    assert_eq!(
        get_desc_field_pointer(ard, 1, SQL_DESC_OCTET_LENGTH_PTR as SQLSMALLINT),
        (SQL_NO_DATA, false)
    );

    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free STMT");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}

/// Indicator-only bind validation, the full unbind, and `SQL_UNBIND` clearing
/// an indicator-only binding.
#[test]
fn bind_col_indicator_only_validation_and_unbind() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (return_code, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(return_code, SQL_SUCCESS);
    let (return_code, ard) = get_stmt_attr_handle(stmt, SQL_ATTR_APP_ROW_DESC);
    assert_eq!(return_code, SQL_SUCCESS, "read the implicit ARD");

    let mut indicator: SQLLEN = 77;

    reexecute(stmt, NAME_QUERY);

    // An indicator-only bind validates the column number, C type, and buffer
    // length like a real bind.
    assert_eq!(
        bind(
            stmt,
            2,
            SQL_C_CHAR,
            std::ptr::null_mut(),
            64,
            &mut indicator,
        ),
        SQL_ERROR
    );
    expect_sqlstate(
        SQL_HANDLE_STMT,
        stmt,
        "07009",
        "indicator-only out of range",
    );

    assert_eq!(
        bind(stmt, 1, 9999, std::ptr::null_mut(), 64, &mut indicator,),
        SQL_ERROR
    );
    expect_sqlstate(
        SQL_HANDLE_STMT,
        stmt,
        "HY003",
        "indicator-only unknown C target",
    );

    assert_eq!(
        bind(
            stmt,
            1,
            SQL_C_CHAR,
            std::ptr::null_mut(),
            -1,
            &mut indicator,
        ),
        SQL_ERROR
    );
    expect_sqlstate(
        SQL_HANDLE_STMT,
        stmt,
        "HY090",
        "indicator-only negative buffer",
    );

    // A valid indicator-only bind writes the indicator on fetch.
    assert_eq!(
        bind(
            stmt,
            1,
            SQL_C_CHAR,
            std::ptr::null_mut(),
            64,
            &mut indicator,
        ),
        SQL_SUCCESS
    );
    assert_eq!(fetch(stmt), SQL_SUCCESS);
    assert_eq!(indicator, 5);

    // A full unbind (null target and null indicator) clears the binding; the
    // next fetch writes nothing.
    assert_eq!(
        bind(
            stmt,
            1,
            SQL_C_CHAR,
            std::ptr::null_mut(),
            64,
            std::ptr::null_mut(),
        ),
        SQL_SUCCESS
    );
    indicator = 77;
    assert_eq!(fetch(stmt), SQL_SUCCESS);
    assert_eq!(indicator, 77, "a full unbind clears the indicator binding");

    // Unbinding an already-unbound column with both pointers null succeeds.
    assert_eq!(
        bind(
            stmt,
            1,
            SQL_C_CHAR,
            std::ptr::null_mut(),
            64,
            std::ptr::null_mut(),
        ),
        SQL_SUCCESS
    );

    // SQLFreeStmt(SQL_UNBIND) clears an indicator-only binding too.
    reexecute(stmt, NAME_QUERY);
    indicator = 77;
    assert_eq!(
        bind(
            stmt,
            1,
            SQL_C_CHAR,
            std::ptr::null_mut(),
            64,
            &mut indicator,
        ),
        SQL_SUCCESS
    );
    assert_eq!(fetch(stmt), SQL_SUCCESS);
    assert_eq!(indicator, 5);
    assert_eq!(free_stmt(stmt, SQL_UNBIND), SQL_SUCCESS);
    indicator = 77;
    assert_eq!(fetch(stmt), SQL_SUCCESS);
    assert_eq!(
        indicator, 77,
        "SQL_UNBIND clears the indicator-only binding"
    );
    assert_eq!(
        get_desc_field_numeric(ard, 0, SQL_DESC_COUNT as SQLSMALLINT),
        (SQL_SUCCESS, 0)
    );
    // SQL_UNBIND resets SQL_DESC_COUNT to 0, so record 1 is past the count and
    // SQLGetDescField returns SQL_NO_DATA.
    assert_eq!(
        get_desc_field_pointer(ard, 1, SQL_DESC_DATA_PTR as SQLSMALLINT),
        (SQL_NO_DATA, false)
    );
    assert_eq!(
        get_desc_field_pointer(ard, 1, SQL_DESC_INDICATOR_PTR as SQLSMALLINT),
        (SQL_NO_DATA, false)
    );
    assert_eq!(
        get_desc_field_pointer(ard, 1, SQL_DESC_OCTET_LENGTH_PTR as SQLSMALLINT),
        (SQL_NO_DATA, false)
    );

    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free STMT");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}
