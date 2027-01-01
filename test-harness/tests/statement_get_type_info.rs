// Integration-test helpers run only under `cargo test`; clippy's test
// allowances do not cover helper functions outside `#[test]`.
#![allow(clippy::expect_used, clippy::panic)]
#![allow(clippy::too_many_lines)]
#![allow(clippy::undocumented_unsafe_blocks)]

//! SDK conformance: the `SQLGetTypeInfo` catalog, host-local fallback and
//! sidecar-backed (ADR 0026 decision 8).
//!
//! The captured `get_type_info_*` scenarios replay through the golden suite and
//! assert only the return code and SQLSTATE. This file pins the host-defined
//! surface the SQL Server capture cannot portably assert: the reference's 19
//! columns, the fallback table's eighteen rows and their attribute values, the
//! sidecar's version-family table and parity with `SQLColumns`, the
//! valid-but-unsupported empty result set, paging, static bookmarks, and the
//! direct-FFI state paths for both capability states.
//!
//! The fallback runs with `MOCK_SIDECAR_TYPE_INFO=0` and asks the sidecar for
//! nothing; the sidecar-backed tests use the mock's default advertisement.

use std::ffi::c_void;
use std::time::{Duration, Instant};

use flex_odbc_test_harness::*;

/// Two host pages (`PAGE_SIZE` is 500) plus one row, above the largest
/// expected result. A sidecar that returns `SQL_SUCCESS` forever instead of
/// `SQL_NO_DATA` fails the test instead of looping unbounded.
const MAX_FETCH_ROWS: usize = 2 * 500 + 1;

/// `SQL_INTERVAL_YEAR`, a valid ODBC 3.x type this driver does not support.
const SQL_INTERVAL_YEAR: SQLSMALLINT = 101;
/// The ODBC 2.x `SQL_INTERVAL_YEAR` alias (`um/sqlext.h` under
/// `ODBCVER < 0x0300`), valid because the driver accepts `SQL_OV_ODBC2`.
const SQL_INTERVAL_YEAR_2X: SQLSMALLINT = -80;
/// `SQL_FLOAT`, a valid type this driver does not list.
const SQL_FLOAT: SQLSMALLINT = 6;
/// `SQL_TINYINT`, another valid type this driver does not list.
const SQL_TINYINT: SQLSMALLINT = -6;
/// `SQL_GUID`, a valid ODBC 3.x type this driver does not list.
const SQL_GUID: SQLSMALLINT = 144;
/// `SQL_ALL_TYPES`.
const SQL_ALL_TYPES: SQLSMALLINT = 0;
/// `SQL_C_SLONG`, the 4-byte signed integer C target.
const SQL_C_SLONG: SQLSMALLINT = -16;
/// `SQL_INTEGER`, the 4-byte signed integer SQL type.
const SQL_INTEGER: SQLSMALLINT = 4;

/// The result columns in reference order.
const COLUMN_NAMES: [&str; 19] = [
    "TYPE_NAME",
    "DATA_TYPE",
    "COLUMN_SIZE",
    "LITERAL_PREFIX",
    "LITERAL_SUFFIX",
    "CREATE_PARAMS",
    "NULLABLE",
    "CASE_SENSITIVE",
    "SEARCHABLE",
    "UNSIGNED_ATTRIBUTE",
    "FIXED_PREC_SCALE",
    "AUTO_UNIQUE_VALUE",
    "LOCAL_TYPE_NAME",
    "MINIMUM_SCALE",
    "MAXIMUM_SCALE",
    "SQL_DATA_TYPE",
    "SQL_DATETIME_SUB",
    "NUM_PREC_RADIX",
    "INTERVAL_PRECISION",
];

/// The concise SQL type of each result column (`VARCHAR` 12, `SMALLINT` 5,
/// `INTEGER` 4).
const COLUMN_TYPES: [SQLSMALLINT; 19] =
    [12, 5, 4, 12, 12, 12, 5, 5, 5, 5, 5, 5, 12, 5, 5, 5, 5, 4, 5];

const COLUMN_SIZES: [SQLULEN; 19] = [
    128, 5, 10, 32, 32, 32, 5, 5, 5, 5, 5, 5, 128, 5, 5, 5, 5, 10, 5,
];

const COLUMN_NULLABLE: [SQLSMALLINT; 19] =
    [0, 0, 1, 1, 1, 1, 0, 0, 0, 1, 0, 1, 1, 1, 1, 0, 1, 1, 1];

/// The eighteen basic-type rows in `DATA_TYPE` order, read as `SQL_C_CHAR`.
///
/// `None` is a NULL attribute (`Cell { null = true }`). Names are the ANSI /
/// ODBC spellings (no SQL Server `nvarchar` or `N'` literal prefix), and both
/// the ODBC 2.x datetime codes (9/10/11) and the 3.x codes (91/92/93) are
/// present regardless of the application's ODBC version.
#[rustfmt::skip]
const ROWS: [[Option<&str>; 19]; 18] = [
    // SQL_WVARCHAR (-9)
    [Some("wvarchar"), Some("-9"), Some("4000"), Some("'"), Some("'"), Some("length"), Some("1"), Some("0"), Some("3"), None, Some("0"), None, Some("wvarchar"), None, None, Some("-9"), None, None, None],
    // SQL_WCHAR (-8)
    [Some("wchar"), Some("-8"), Some("4000"), Some("'"), Some("'"), Some("length"), Some("1"), Some("0"), Some("3"), None, Some("0"), None, Some("wchar"), None, None, Some("-8"), None, None, None],
    // SQL_BIT (-7)
    [Some("bit"), Some("-7"), Some("1"), None, None, None, Some("1"), Some("0"), Some("2"), None, Some("0"), None, Some("bit"), Some("0"), Some("0"), Some("-7"), None, None, None],
    // SQL_BIGINT (-5)
    [Some("bigint"), Some("-5"), Some("19"), None, None, None, Some("1"), Some("0"), Some("2"), Some("0"), Some("0"), Some("0"), Some("bigint"), Some("0"), Some("0"), Some("-5"), None, Some("10"), None],
    // SQL_VARBINARY (-3)
    [Some("varbinary"), Some("-3"), Some("8000"), Some("X'"), Some("'"), Some("length"), Some("1"), Some("0"), Some("3"), None, Some("0"), None, Some("varbinary"), None, None, Some("-3"), None, None, None],
    // SQL_CHAR (1)
    [Some("char"), Some("1"), Some("8000"), Some("'"), Some("'"), Some("length"), Some("1"), Some("0"), Some("3"), None, Some("0"), None, Some("char"), None, None, Some("1"), None, None, None],
    // SQL_DECIMAL (3)
    [Some("decimal"), Some("3"), Some("38"), None, None, Some("precision,scale"), Some("1"), Some("0"), Some("2"), Some("0"), Some("0"), Some("0"), Some("decimal"), Some("0"), Some("38"), Some("3"), None, Some("10"), None],
    // SQL_INTEGER (4)
    [Some("integer"), Some("4"), Some("10"), None, None, None, Some("1"), Some("0"), Some("2"), Some("0"), Some("0"), Some("0"), Some("integer"), Some("0"), Some("0"), Some("4"), None, Some("10"), None],
    // SQL_SMALLINT (5)
    [Some("smallint"), Some("5"), Some("5"), None, None, None, Some("1"), Some("0"), Some("2"), Some("0"), Some("0"), Some("0"), Some("smallint"), Some("0"), Some("0"), Some("5"), None, Some("10"), None],
    // SQL_REAL (7)
    [Some("real"), Some("7"), Some("24"), None, None, None, Some("1"), Some("0"), Some("2"), None, Some("0"), None, Some("real"), None, None, Some("7"), None, Some("2"), None],
    // SQL_DOUBLE (8)
    [Some("double precision"), Some("8"), Some("53"), None, None, None, Some("1"), Some("0"), Some("2"), None, Some("0"), None, Some("double precision"), None, None, Some("8"), None, Some("2"), None],
    // SQL_DATE (9)
    [Some("date"), Some("9"), Some("10"), Some("'"), Some("'"), None, Some("1"), Some("0"), Some("3"), None, Some("0"), None, Some("date"), None, None, Some("9"), Some("1"), None, None],
    // SQL_TIME (10)
    [Some("time"), Some("10"), Some("8"), Some("'"), Some("'"), None, Some("1"), Some("0"), Some("3"), None, Some("0"), None, Some("time"), Some("0"), Some("3"), Some("9"), Some("2"), None, None],
    // SQL_TIMESTAMP (11)
    [Some("timestamp"), Some("11"), Some("23"), Some("'"), Some("'"), None, Some("1"), Some("0"), Some("3"), None, Some("0"), None, Some("timestamp"), Some("3"), Some("3"), Some("9"), Some("3"), None, None],
    // SQL_VARCHAR (12)
    [Some("varchar"), Some("12"), Some("8000"), Some("'"), Some("'"), Some("length"), Some("1"), Some("0"), Some("3"), None, Some("0"), None, Some("varchar"), None, None, Some("12"), None, None, None],
    // SQL_TYPE_DATE (91)
    [Some("date"), Some("91"), Some("10"), Some("'"), Some("'"), None, Some("1"), Some("0"), Some("3"), None, Some("0"), None, Some("date"), None, None, Some("9"), Some("1"), None, None],
    // SQL_TYPE_TIME (92)
    [Some("time"), Some("92"), Some("8"), Some("'"), Some("'"), None, Some("1"), Some("0"), Some("3"), None, Some("0"), None, Some("time"), Some("0"), Some("3"), Some("9"), Some("2"), None, None],
    // SQL_TYPE_TIMESTAMP (93)
    [Some("timestamp"), Some("93"), Some("23"), Some("'"), Some("'"), None, Some("1"), Some("0"), Some("3"), None, Some("0"), None, Some("timestamp"), Some("3"), Some("3"), Some("9"), Some("3"), None, None],
];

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

/// Read all 19 columns of the current catalog row as character data.
fn read_row(stmt: SQLHSTMT) -> Vec<Option<String>> {
    (1..=19)
        .map(|column| {
            let (return_code, text, indicator) = get_data(stmt, column, SQL_C_CHAR, 128);
            assert_eq!(return_code, SQL_SUCCESS, "column {column}");
            if indicator == Some(SQL_NULL_DATA) {
                assert_eq!(text, None, "column {column} is NULL");
                None
            } else {
                Some(text.unwrap_or_else(|| panic!("column {column} has text")))
            }
        })
        .collect()
}

/// Fetch every row of the current catalog result and read it.
fn read_rows(stmt: SQLHSTMT) -> Vec<Vec<Option<String>>> {
    let mut rows = Vec::new();
    loop {
        match fetch(stmt) {
            SQL_SUCCESS => {
                rows.push(read_row(stmt));
                assert!(
                    rows.len() <= MAX_FETCH_ROWS,
                    "SQLFetch returned more than {MAX_FETCH_ROWS} rows without SQL_NO_DATA"
                );
            }
            SQL_NO_DATA => break,
            other => panic!("SQLFetch returned {other}"),
        }
    }
    rows
}

fn expected_rows(indices: impl IntoIterator<Item = usize>) -> Vec<Vec<Option<String>>> {
    indices
        .into_iter()
        .map(|index| {
            ROWS[index]
                .iter()
                .map(|value| value.map(str::to_owned))
                .collect()
        })
        .collect()
}

fn assert_columns(stmt: SQLHSTMT) {
    let (return_code, count) = num_result_cols(stmt);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(count, 19);

    for (index, name) in COLUMN_NAMES.iter().enumerate() {
        let column = SQLUSMALLINT::try_from(index + 1).expect("column number");
        let (
            return_code,
            actual_name,
            name_length,
            data_type,
            column_size,
            decimal_digits,
            nullable,
        ) = describe_col(stmt, column, 128, false);
        assert_eq!(return_code, SQL_SUCCESS, "column {column}");
        assert_eq!(actual_name.as_deref(), Some(*name), "column {column} name");
        assert_eq!(
            name_length,
            SQLSMALLINT::try_from(name.len()).expect("name length"),
            "column {column}"
        );
        assert_eq!(data_type, COLUMN_TYPES[index], "column {column} type");
        assert_eq!(column_size, COLUMN_SIZES[index], "column {column} size");
        assert_eq!(decimal_digits, 0, "column {column} digits");
        assert_eq!(nullable, COLUMN_NULLABLE[index], "column {column} nullable");
    }
}

fn expect_state(stmt: SQLHSTMT, state: &str, what: &str) {
    expect_sqlstate(SQL_HANDLE_STMT, stmt, state, what);
}

fn get_type_info_w(stmt: SQLHSTMT, data_type: SQLSMALLINT) -> SQLRETURN {
    // SAFETY: the statement handle is live and the signature is identical to
    // the ANSI entrypoint.
    unsafe { SQLGetTypeInfoW(stmt, data_type) }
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

fn prepare_query(stmt: SQLHSTMT, query: &[u8]) -> SQLRETURN {
    let mut text = query.to_vec();
    prepare(stmt, Some(text.as_mut_slice()), SQL_NTS_LEN as SQLINTEGER)
}

fn exec_query(stmt: SQLHSTMT, query: &[u8]) -> SQLRETURN {
    let mut text = query.to_vec();
    exec_direct(stmt, Some(text.as_mut_slice()), SQL_NTS_LEN as SQLINTEGER)
}

fn report_count(config: &SidecarConfig, needle: &str) -> usize {
    config
        .reported()
        .lines()
        .filter(|line| line.contains(needle))
        .count()
}

fn wait_for_report(config: &SidecarConfig, line: &str) {
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        if config.reported().lines().any(|entry| entry == line) {
            return;
        }
        assert!(
            Instant::now() < deadline,
            "timed out waiting for report line {line:?}: {}",
            config.reported()
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// The release file for the mock's `async-hold` modes, under the fixture's
/// temporary directory.
fn release_path(config: &SidecarConfig) -> std::path::PathBuf {
    let path = config.dir().join("async-release");
    config.set_env(
        "MOCK_SIDECAR_ASYNC_RELEASE",
        path.to_str().expect("UTF-8 temp release path"),
    );
    path
}

fn release(path: &std::path::Path) {
    std::fs::write(path, b"release").expect("write release marker");
}

/// Poll the statement's preparing gate until the queued `SQLGetTypeInfo` has
/// entered its call. `SQLGetStmtAttr` is `SQL_ERROR`/`HY010` while a prepare is
/// in progress, including while it waits for the environment's data slot. The
/// preparing state is set after the queued marker is registered, so observing
/// `HY010` means a cancel will trip the marker.
fn wait_for_catalog_call_start(stmt: SQLHSTMT) {
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        let mut value: SQLULEN = 0;
        let mut length: SQLINTEGER = 0;
        // SAFETY: the statement handle is live and the output buffer is a
        // SQLULEN.
        let return_code = unsafe {
            SQLGetStmtAttr(
                stmt,
                SQL_ATTR_ROW_ARRAY_SIZE,
                std::ptr::addr_of_mut!(value).cast(),
                std::mem::size_of::<SQLULEN>() as SQLINTEGER,
                &mut length,
            )
        };
        if return_code == SQL_ERROR {
            let (_, state) = get_diag_rec(SQL_HANDLE_STMT, stmt, 1);
            if state.as_deref() == Some("HY010") {
                return;
            }
        }
        assert!(
            Instant::now() < deadline,
            "the queued get_type_info never started"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn read_text_column(stmt: SQLHSTMT, column: SQLUSMALLINT) -> Option<String> {
    let (return_code, text, indicator) = get_data(stmt, column, SQL_C_CHAR, 128);
    assert_eq!(return_code, SQL_SUCCESS, "column {column}");
    if indicator == Some(SQL_NULL_DATA) {
        assert_eq!(text, None, "column {column} is NULL");
        None
    } else {
        Some(text.unwrap_or_else(|| panic!("column {column} has text")))
    }
}

fn read_data_type(stmt: SQLHSTMT) -> i32 {
    let (return_code, indicator, bytes) = get_data_bytes(stmt, 2, SQL_C_SLONG, 0);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(indicator, 4);
    i32::from_le_bytes(bytes[..4].try_into().expect("4-byte SLONG"))
}

fn read_data_types(stmt: SQLHSTMT) -> Vec<i32> {
    let mut types = Vec::new();
    loop {
        match fetch(stmt) {
            SQL_SUCCESS => {
                types.push(read_data_type(stmt));
                assert!(
                    types.len() <= MAX_FETCH_ROWS,
                    "SQLFetch returned more than {MAX_FETCH_ROWS} rows without SQL_NO_DATA"
                );
            }
            SQL_NO_DATA => break,
            other => panic!("SQLFetch returned {other}"),
        }
    }
    types
}

fn read_i32_column(stmt: SQLHSTMT, column: SQLUSMALLINT) -> i32 {
    let (return_code, indicator, bytes) = get_data_bytes(stmt, column, SQL_C_SLONG, 0);
    assert_eq!(return_code, SQL_SUCCESS, "column {column}");
    assert_eq!(indicator, 4, "column {column}");
    i32::from_le_bytes(bytes[..4].try_into().expect("4-byte SLONG"))
}

fn fixed_bookmark_cell(value: u32) -> Box<[u8; 4]> {
    Box::new(value.to_le_bytes())
}

fn enter_need_data(stmt: SQLHSTMT, indicator: &mut SQLLEN) {
    assert_eq!(
        prepare_query(stmt, b"select ?\0"),
        SQL_SUCCESS,
        "prepare: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    *indicator = SQL_DATA_AT_EXEC;
    assert_eq!(
        bind_parameter(
            stmt,
            1,
            SQL_PARAM_INPUT,
            SQL_C_CHAR,
            SQL_INTEGER,
            0,
            0,
            std::ptr::null_mut(),
            0,
            indicator,
        ),
        SQL_SUCCESS,
        "bind data-at-execution parameter: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(
        execute(stmt),
        SQL_NEED_DATA,
        "the data-at-execution execute enters SQL_NEED_DATA: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
}

/// The mock's ODBC 3.x table: the twelve non-datetime fallback rows plus the
/// 3.x datetime codes 91/92/93, in `DATA_TYPE` order.
fn mock_odbc3_indices() -> Vec<usize> {
    vec![0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 14, 15, 16, 17]
}

/// The mock's ODBC 2.x table: the twelve non-datetime fallback rows plus the
/// 2.x datetime codes 9/10/11, in `DATA_TYPE` order.
fn mock_odbc2_indices() -> Vec<usize> {
    (0..15).collect()
}

fn mock_odbc3_types() -> Vec<i32> {
    vec![-9, -8, -7, -5, -3, 1, 3, 4, 5, 7, 8, 12, 91, 92, 93]
}

fn mock_odbc2_types() -> Vec<i32> {
    vec![-9, -8, -7, -5, -3, 1, 3, 4, 5, 7, 8, 9, 10, 11, 12]
}

fn assert_mock_odbc3_rows(stmt: SQLHSTMT) {
    assert_eq!(read_rows(stmt), expected_rows(mock_odbc3_indices()));
}

fn assert_mock_odbc2_rows(stmt: SQLHSTMT) {
    assert_eq!(read_rows(stmt), expected_rows(mock_odbc2_indices()));
}

/// The fallback catalog is version-independent: an `SQL_OV_ODBC2` environment
/// returns the same eighteen rows, including both the 9/10/11 and 91/92/93
/// datetime codes.
#[test]
fn get_type_info_is_version_independent() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    config.set_env("MOCK_SIDECAR_TYPE_INFO", "0");

    let env = alloc_env();
    assert_eq!(
        set_env_attr(env, SQL_ATTR_ODBC_VERSION, SQL_OV_ODBC2 as SQLLEN),
        SQL_SUCCESS
    );
    let dbc = alloc_connect(env);
    connect(dbc);
    let (allocated, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(allocated, SQL_SUCCESS);

    assert_eq!(get_type_info(stmt, SQL_ALL_TYPES), SQL_SUCCESS);
    assert_eq!(read_rows(stmt), expected_rows(0..18));
    assert_eq!(report_count(&config, "request get_type_info"), 0);

    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free STMT");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}

/// The host-local fallback with the capability withheld: the 19 columns, the
/// eighteen-row dual-family table, filtering, the valid-unsupported empty
/// result, `HY004`, the open-cursor gate, cleared prepared state, invalid
/// handles, and no `get_type_info` request.
#[test]
fn get_type_info_fallback_table() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    config.set_env("MOCK_SIDECAR_TYPE_INFO", "0");

    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (allocated, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(allocated, SQL_SUCCESS);

    // --- SQL_ALL_TYPES: the full 19-column, eighteen-row catalog ---
    assert_eq!(get_type_info(stmt, SQL_ALL_TYPES), SQL_SUCCESS);
    assert_columns(stmt);

    // The metadata functions read the catalog IRD.
    let (return_code, count) = col_attribute_numeric(stmt, 2, SQL_DESC_COUNT);
    assert_eq!((return_code, count), (SQL_SUCCESS, 19));
    let (return_code, value) = col_attribute_numeric(stmt, 2, SQL_DESC_CONCISE_TYPE);
    assert_eq!((return_code, value), (SQL_SUCCESS, 5));
    let (return_code, text, length) = col_attribute_character(stmt, 1, SQL_DESC_NAME, 128, false);
    assert_eq!(
        (return_code, text.as_deref(), length),
        (SQL_SUCCESS, Some("TYPE_NAME"), 9)
    );

    // An individual basic type row read directly through the cursor.
    assert_eq!(read_rows(stmt), expected_rows(0..18));
    // The row count is fixed by the install rule: a non-empty page is -1.
    assert_eq!(row_count(stmt), (SQL_SUCCESS, -1));
    // The cursor is still open after the last fetch, so a new catalog call is
    // 24000 before any state change.
    assert_eq!(get_type_info(stmt, SQL_ALL_TYPES), SQL_ERROR);
    expect_state(stmt, "24000", "get_type_info over an open cursor");
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);
    // Closing the cursor returns the statement to idle.
    assert_eq!(row_count(stmt).0, SQL_ERROR);

    // --- Each basic type returns exactly its own row ---
    for (index, data_type) in [
        (-9_i16),
        -8,
        -7,
        -5,
        -3,
        1,
        3,
        4,
        5,
        7,
        8,
        9,
        10,
        11,
        12,
        91,
        92,
        93,
    ]
    .into_iter()
    .enumerate()
    {
        assert_eq!(
            get_type_info(stmt, data_type),
            SQL_SUCCESS,
            "type {data_type}"
        );
        assert_eq!(num_result_cols(stmt).1, 19);
        assert_eq!(read_rows(stmt), expected_rows([index]), "type {data_type}");
        assert_eq!(row_count(stmt), (SQL_SUCCESS, -1), "type {data_type}");
        assert_eq!(close_cursor(stmt), SQL_SUCCESS, "type {data_type}");
    }

    // --- A valid type the driver does not support is an empty result set ---
    for data_type in [
        SQL_INTERVAL_YEAR,
        SQL_INTERVAL_YEAR_2X,
        SQL_GUID,
        SQL_FLOAT,
        SQL_TINYINT,
    ] {
        assert_eq!(
            get_type_info(stmt, data_type),
            SQL_SUCCESS,
            "type {data_type}"
        );
        assert_eq!(num_result_cols(stmt).1, 19, "type {data_type}");
        assert_eq!(read_rows(stmt), Vec::<Vec<Option<String>>>::new());
        // The install rule reports 0 for an empty initial page.
        assert_eq!(row_count(stmt), (SQL_SUCCESS, 0), "type {data_type}");
        assert_eq!(close_cursor(stmt), SQL_SUCCESS, "type {data_type}");
    }

    // --- A value that is neither an ODBC type nor a driver type is HY004 ---
    assert_eq!(get_type_info(stmt, 9999), SQL_ERROR);
    expect_state(stmt, "HY004", "invalid data type");

    // --- A catalog call replaces the prepared query state ---
    assert_eq!(
        prepare_query(
            stmt,
            b"select customer_id from customers order by customer_id\0"
        ),
        SQL_SUCCESS
    );
    assert_eq!(get_type_info(stmt, SQL_ALL_TYPES), SQL_SUCCESS);
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);
    assert_eq!(execute(stmt), SQL_ERROR);
    expect_state(stmt, "HY010", "execute after a catalog call");

    // --- Null, stale, and disconnected handles are invalid ---
    assert_eq!(
        get_type_info(std::ptr::null_mut(), SQL_ALL_TYPES),
        SQL_INVALID_HANDLE
    );

    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free statement");
    assert_eq!(get_type_info(stmt, SQL_ALL_TYPES), SQL_INVALID_HANDLE);

    let (allocated, stale) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(allocated, SQL_SUCCESS);
    assert_eq!(disconnect(dbc), SQL_SUCCESS);
    assert_eq!(get_type_info(stale, SQL_ALL_TYPES), SQL_INVALID_HANDLE);

    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free dbc");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free env");

    assert_eq!(
        report_count(&config, "request get_type_info"),
        0,
        "the fallback must not ask the sidecar: {}",
        config.reported()
    );
}

/// Sidecar-backed ODBC 3.x: the mock's 15-row table (12 non-datetime rows plus
/// 91/92/93) is installed verbatim and the request reaches the sidecar.
#[test]
fn get_type_info_sidecar_odbc3() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (allocated, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(allocated, SQL_SUCCESS);

    assert_eq!(get_type_info(stmt, SQL_ALL_TYPES), SQL_SUCCESS);
    assert_columns(stmt);
    assert_mock_odbc3_rows(stmt);
    assert_eq!(row_count(stmt), (SQL_SUCCESS, -1));
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);

    assert!(
        config
            .reported()
            .lines()
            .any(|line| line == "request get_type_info"),
        "the sidecar catalog must be requested: {}",
        config.reported()
    );

    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free STMT");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}

/// Sidecar-backed ODBC 2.x: the backend owns the version family, so the rows
/// carry 9/10/11 and the approximate-numeric binary precision 24/53 with no
/// host remap.
#[test]
fn get_type_info_sidecar_odbc2() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let env = alloc_env();
    assert_eq!(
        set_env_attr(env, SQL_ATTR_ODBC_VERSION, SQL_OV_ODBC2 as SQLLEN),
        SQL_SUCCESS
    );
    let dbc = alloc_connect(env);
    connect(dbc);
    let (allocated, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(allocated, SQL_SUCCESS);

    assert_eq!(get_type_info(stmt, SQL_ALL_TYPES), SQL_SUCCESS);
    assert_columns(stmt);
    assert_mock_odbc2_rows(stmt);
    assert_eq!(row_count(stmt), (SQL_SUCCESS, -1));
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);

    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free STMT");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}

/// Under ODBC 2.x the sidecar-backed `SQLGetTypeInfo` `DATA_TYPE` values match
/// the `SQLColumns` `DATA_TYPE` values: both report the 2.x datetime codes.
#[test]
fn get_type_info_columns_data_type_parity_odbc2() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let env = alloc_env();
    assert_eq!(
        set_env_attr(env, SQL_ATTR_ODBC_VERSION, SQL_OV_ODBC2 as SQLLEN),
        SQL_SUCCESS
    );
    let dbc = alloc_connect(env);
    connect(dbc);
    let (allocated, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(allocated, SQL_SUCCESS);

    assert_eq!(
        columns(
            stmt,
            FilterArg::null(),
            FilterArg::null(),
            FilterArg::null(),
            FilterArg::null(),
        ),
        SQL_SUCCESS
    );
    let mut column_types = Vec::new();
    let mut created_at_type = None;
    loop {
        match fetch(stmt) {
            SQL_SUCCESS => {
                let name = read_text_column(stmt, 4);
                let data_type = read_i32_column(stmt, 5);
                if name.as_deref() == Some("created_at") {
                    created_at_type = Some(data_type);
                }
                column_types.push(data_type);
            }
            SQL_NO_DATA => break,
            other => panic!("SQLFetch returned {other}"),
        }
    }
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);
    assert!(!column_types.is_empty());
    assert_eq!(
        created_at_type,
        Some(11),
        "ODBC 2.x maps SQL_TYPE_TIMESTAMP to 11"
    );

    assert_eq!(get_type_info(stmt, SQL_ALL_TYPES), SQL_SUCCESS);
    let type_info_types = read_data_types(stmt);
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);
    assert_eq!(type_info_types, mock_odbc2_types());
    for data_type in &column_types {
        assert!(
            type_info_types.contains(data_type),
            "SQLColumns DATA_TYPE {data_type} must appear in SQLGetTypeInfo"
        );
    }
    assert!(
        !column_types.contains(&93),
        "ODBC 2.x SQLColumns must not report 93"
    );

    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free STMT");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}

/// Distinct-table mode: the driver-specific code and more than 500 rows are
/// installed, and the second page arrives through a real `FetchRequest`.
#[test]
fn get_type_info_distinct_table() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    config.set_mode("type-info-distinct");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (allocated, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(allocated, SQL_SUCCESS);

    assert_eq!(get_type_info(stmt, SQL_ALL_TYPES), SQL_SUCCESS);
    assert_eq!(num_result_cols(stmt).1, 19);
    let types = read_data_types(stmt);
    assert_eq!(types.len(), 15 + 520);
    assert_eq!(&types[..15], mock_odbc3_types().as_slice());
    assert!(types[15..].iter().all(|data_type| *data_type == 5000));
    assert_eq!(row_count(stmt), (SQL_SUCCESS, -1));
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);

    let reported = config.reported();
    assert!(
        reported.lines().any(|line| line == "request get_type_info"),
        "the sidecar catalog must be requested: {reported}"
    );
    assert!(
        reported.lines().any(|line| line == "request fetch"),
        "the second page must be fetched: {reported}"
    );

    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free STMT");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}

/// Valid ODBC types the backend does not publish return an empty 19-column
/// result set with row count 0.
#[test]
fn get_type_info_valid_unsupported_empty() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (allocated, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(allocated, SQL_SUCCESS);

    for data_type in [
        SQL_INTERVAL_YEAR,
        SQL_INTERVAL_YEAR_2X,
        SQL_GUID,
        SQL_FLOAT,
        SQL_TINYINT,
    ] {
        assert_eq!(
            get_type_info(stmt, data_type),
            SQL_SUCCESS,
            "type {data_type}"
        );
        assert_eq!(num_result_cols(stmt).1, 19, "type {data_type}");
        assert_eq!(read_rows(stmt), Vec::<Vec<Option<String>>>::new());
        assert_eq!(row_count(stmt), (SQL_SUCCESS, 0), "type {data_type}");
        assert_eq!(close_cursor(stmt), SQL_SUCCESS, "type {data_type}");
    }
    assert_eq!(report_count(&config, "request get_type_info"), 5);

    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free STMT");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}

/// An invalid type is rejected by the backend with `HY004`.
#[test]
fn get_type_info_invalid_type() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (allocated, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(allocated, SQL_SUCCESS);

    assert_eq!(get_type_info(stmt, 9999), SQL_ERROR);
    expect_state(stmt, "HY004", "invalid data type from the backend");
    assert_eq!(report_count(&config, "request get_type_info"), 1);

    // The rejected call leaves the statement usable.
    assert_eq!(get_type_info(stmt, SQL_ALL_TYPES), SQL_SUCCESS);
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);

    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free STMT");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}

/// A backend failure maps its SQLSTATE and preserves the prepared state.
#[test]
fn get_type_info_backend_failure() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    config.set_mode("type-info-fail");
    config.set_env("MOCK_SIDECAR_SQLSTATE", "42000");
    config.set_env("MOCK_SIDECAR_MESSAGE", "mock type info denied");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (allocated, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(allocated, SQL_SUCCESS);

    assert_eq!(
        prepare_query(
            stmt,
            b"select credit_limit from customers order by customer_id\0"
        ),
        SQL_SUCCESS
    );
    assert_eq!(num_result_cols(stmt), (SQL_SUCCESS, 1));

    assert_eq!(get_type_info(stmt, SQL_ALL_TYPES), SQL_ERROR);
    expect_state(stmt, "42000", "backend type-info failure");
    assert_eq!(
        num_result_cols(stmt),
        (SQL_SUCCESS, 1),
        "the prepared IRD is preserved"
    );
    assert_eq!(
        execute(stmt),
        SQL_SUCCESS,
        "the prepared query still executes: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);

    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free STMT");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}

/// A successful reply without `Result` is `HY000` and clears local state.
#[test]
fn get_type_info_missing_result() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    config.set_mode("type-info-no-result");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (allocated, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(allocated, SQL_SUCCESS);

    assert_eq!(
        prepare_query(
            stmt,
            b"select credit_limit from customers order by customer_id\0"
        ),
        SQL_SUCCESS
    );
    assert_eq!(get_type_info(stmt, SQL_ALL_TYPES), SQL_ERROR);
    expect_state(stmt, "HY000", "missing type-info result");
    assert_eq!(execute(stmt), SQL_ERROR);
    expect_state(stmt, "HY010", "execute after a missing-result reply");

    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free STMT");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}

/// A successful reply with `Result` and no `Page` installs an empty first page.
#[test]
fn get_type_info_missing_page() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    config.set_mode("type-info-no-page");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (allocated, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(allocated, SQL_SUCCESS);

    assert_eq!(get_type_info(stmt, SQL_ALL_TYPES), SQL_SUCCESS);
    assert_eq!(num_result_cols(stmt), (SQL_SUCCESS, 19));
    assert_eq!(read_rows(stmt), Vec::<Vec<Option<String>>>::new());
    assert_eq!(row_count(stmt), (SQL_SUCCESS, 0));
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);

    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free STMT");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}

/// A malformed success reply is `HY000` and clears local state.
#[test]
fn get_type_info_malformed_page() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    config.set_mode("type-info-malformed-page");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (allocated, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(allocated, SQL_SUCCESS);

    assert_eq!(
        prepare_query(
            stmt,
            b"select credit_limit from customers order by customer_id\0"
        ),
        SQL_SUCCESS
    );
    assert_eq!(get_type_info(stmt, SQL_ALL_TYPES), SQL_ERROR);
    expect_state(stmt, "HY000", "malformed type-info reply");
    assert_eq!(execute(stmt), SQL_ERROR);
    expect_state(stmt, "HY010", "execute after a malformed reply");

    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free STMT");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}

/// A malformed static-cursor page is `HY000` and clears local state.
#[test]
fn get_type_info_malformed_static_page() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    config.set_mode("type-info-malformed-static-page");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (allocated, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(allocated, SQL_SUCCESS);

    assert_eq!(
        set_attribute(stmt, SQL_ATTR_CURSOR_TYPE, SQL_CURSOR_STATIC),
        SQL_SUCCESS
    );
    assert_eq!(
        prepare_query(
            stmt,
            b"select credit_limit from customers order by customer_id\0"
        ),
        SQL_SUCCESS
    );
    assert_eq!(get_type_info(stmt, SQL_ALL_TYPES), SQL_ERROR);
    expect_state(stmt, "HY000", "malformed static type-info page");
    assert!(
        diagnostics(SQL_HANDLE_STMT, stmt).contains("Malformed static cursor page"),
        "the static-page guard must reject the reply: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(execute(stmt), SQL_ERROR);
    expect_state(stmt, "HY010", "execute after a malformed static page");

    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free STMT");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}

/// An unexpected response body is `HY000` and clears local state.
#[test]
fn get_type_info_wrong_body() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    config.set_mode("type-info-wrong-body");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (allocated, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(allocated, SQL_SUCCESS);

    assert_eq!(
        prepare_query(
            stmt,
            b"select credit_limit from customers order by customer_id\0"
        ),
        SQL_SUCCESS
    );
    assert_eq!(get_type_info(stmt, SQL_ALL_TYPES), SQL_ERROR);
    expect_state(stmt, "HY000", "unexpected type-info response body");
    assert!(
        diagnostics(SQL_HANDLE_STMT, stmt).contains("unexpected response to get_type_info"),
        "the unexpected-body diagnostic must name get_type_info: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(execute(stmt), SQL_ERROR);
    expect_state(stmt, "HY010", "execute after an unexpected response body");

    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free STMT");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}

/// A `has_more` page followed by `SQLFetch` sends `FetchRequest` and returns
/// the remaining rows.
#[test]
fn get_type_info_multi_page_fetch() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    config.set_mode("type-info-distinct");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (allocated, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(allocated, SQL_SUCCESS);

    assert_eq!(get_type_info(stmt, 5000), SQL_SUCCESS);
    assert_eq!(num_result_cols(stmt).1, 19);

    let mut count = 0;
    for _ in 0..500 {
        assert_eq!(fetch(stmt), SQL_SUCCESS);
        assert_eq!(read_data_type(stmt), 5000);
        count += 1;
    }
    assert_eq!(
        report_count(&config, "request fetch"),
        0,
        "the first page is buffered: {}",
        config.reported()
    );

    assert_eq!(fetch(stmt), SQL_SUCCESS);
    assert_eq!(read_data_type(stmt), 5000);
    count += 1;
    assert!(
        report_count(&config, "request fetch") >= 1,
        "the second page must be requested: {}",
        config.reported()
    );

    loop {
        match fetch(stmt) {
            SQL_SUCCESS => {
                assert_eq!(read_data_type(stmt), 5000);
                count += 1;
            }
            SQL_NO_DATA => break,
            other => panic!("SQLFetch returned {other}"),
        }
    }
    assert_eq!(count, 520);
    assert_eq!(row_count(stmt), (SQL_SUCCESS, -1));
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);

    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free STMT");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}

/// The sidecar-backed IRD carries the 19 reference columns and passes optional
/// columns beyond column 19 through verbatim.
#[test]
fn get_type_info_metadata_via_ird() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    config.set_mode("type-info-extra-column");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (allocated, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(allocated, SQL_SUCCESS);

    assert_eq!(get_type_info(stmt, SQL_ALL_TYPES), SQL_SUCCESS);
    assert_eq!(num_result_cols(stmt), (SQL_SUCCESS, 20));
    let (return_code, name, name_length, data_type, column_size, decimal_digits, nullable) =
        describe_col(stmt, 20, 128, false);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(name.as_deref(), Some("USERTYPE"));
    assert_eq!(name_length, 8);
    assert_eq!(
        (data_type, column_size, decimal_digits, nullable),
        (4, 10, 0, 1)
    );
    let (return_code, concise_type) = col_attribute_numeric(stmt, 20, SQL_DESC_CONCISE_TYPE);
    assert_eq!((return_code, concise_type), (SQL_SUCCESS, 4));

    assert_eq!(fetch(stmt), SQL_SUCCESS);
    assert_eq!(read_i32_column(stmt, 20), 7);
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);

    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free STMT");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}

/// Static/bookmark mode: `SQLFetchScroll` bookmark positioning and column 0
/// bookmarks read `Row.bookmark`.
#[test]
fn get_type_info_static_bookmarks() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    config.set_mode("type-info-static");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (allocated, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(allocated, SQL_SUCCESS);

    assert_eq!(
        set_attribute(stmt, SQL_ATTR_CURSOR_TYPE, SQL_CURSOR_STATIC),
        SQL_SUCCESS
    );
    assert_eq!(
        set_attribute(stmt, SQL_ATTR_USE_BOOKMARKS, SQL_UB_ON),
        SQL_SUCCESS
    );

    let mut bookmark = [0u8; 4];
    let mut indicator: SQLLEN = 0;
    // SAFETY: a fixed bookmark is a 4-byte SQL_C_BOOKMARK cell, and the caller
    // keeps both buffers alive while the binding is in effect.
    assert_eq!(
        unsafe {
            SQLBindCol(
                stmt,
                0,
                SQL_C_BOOKMARK,
                bookmark.as_mut_ptr().cast::<c_void>(),
                0,
                &mut indicator,
            )
        },
        SQL_SUCCESS
    );

    assert_eq!(get_type_info(stmt, SQL_ALL_TYPES), SQL_SUCCESS);
    assert_eq!(fetch(stmt), SQL_SUCCESS);
    assert_eq!(indicator, 4);
    assert_eq!(u32::from_le_bytes(bookmark), 1);
    let (return_code, text, _) = get_data(stmt, 1, SQL_C_CHAR, 32);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(text.as_deref(), Some("wvarchar"));

    // SQL_FETCH_BOOKMARK positions at row 3 from the buffered catalog page.
    let mut bookmark_cell = fixed_bookmark_cell(2);
    assert_eq!(
        set_pointer(
            stmt,
            SQL_ATTR_FETCH_BOOKMARK_PTR,
            bookmark_cell.as_mut_ptr().cast::<c_void>(),
        ),
        SQL_SUCCESS
    );
    assert_eq!(
        fetch_scroll(stmt, SQL_FETCH_BOOKMARK, 1),
        SQL_SUCCESS,
        "catalog bookmark fetch: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(u32::from_le_bytes(bookmark), 3);
    let (return_code, text, _) = get_data(stmt, 1, SQL_C_CHAR, 32);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(text.as_deref(), Some("bit"));

    let reported = config.reported();
    assert!(
        reported.lines().any(|line| line == "request get_type_info"),
        "the sidecar catalog must be requested: {reported}"
    );
    assert!(
        !reported.lines().any(|line| line.starts_with("fetch ")),
        "the bookmark fetch is served from the buffered catalog page: {reported}"
    );

    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free STMT");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}

fn open_cursor_gate(config: &SidecarConfig) {
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (allocated, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(allocated, SQL_SUCCESS);

    assert_eq!(
        exec_query(
            stmt,
            b"select customer_id, name from customers order by customer_id\0"
        ),
        SQL_SUCCESS
    );
    assert_eq!(get_type_info(stmt, SQL_ALL_TYPES), SQL_ERROR);
    expect_state(stmt, "24000", "get_type_info over an open cursor");
    assert_eq!(get_type_info(stmt, 9999), SQL_ERROR);
    expect_state(stmt, "24000", "open cursor precedes type validation");
    assert_eq!(num_result_cols(stmt), (SQL_SUCCESS, 2));
    assert_eq!(
        report_count(config, "request get_type_info"),
        0,
        "the open-cursor gate must precede any request: {}",
        config.reported()
    );
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);

    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free STMT");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}

/// An open cursor returns `SQL_ERROR`/`24000` before any request on both the
/// sidecar-backed and fallback paths.
#[test]
fn get_type_info_open_cursor_24000() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    open_cursor_gate(&config);
    config.set_env("MOCK_SIDECAR_TYPE_INFO", "0");
    open_cursor_gate(&config);
}

/// The state rules: success clears prepared state, a backend rejection
/// preserves it, and `SQL_NEED_DATA` is `HY010`.
#[test]
fn get_type_info_state_rules() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (allocated, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(allocated, SQL_SUCCESS);

    // A successful call clears the prepared query.
    assert_eq!(
        prepare_query(
            stmt,
            b"select credit_limit from customers order by customer_id\0"
        ),
        SQL_SUCCESS
    );
    assert_eq!(get_type_info(stmt, SQL_ALL_TYPES), SQL_SUCCESS);
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);
    assert_eq!(execute(stmt), SQL_ERROR);
    expect_state(stmt, "HY010", "execute after a successful catalog call");

    // A backend rejection preserves the prepared query.
    assert_eq!(
        prepare_query(
            stmt,
            b"select credit_limit from customers order by customer_id\0"
        ),
        SQL_SUCCESS
    );
    assert_eq!(get_type_info(stmt, 9999), SQL_ERROR);
    expect_state(stmt, "HY004", "backend rejection");
    assert_eq!(num_result_cols(stmt), (SQL_SUCCESS, 1));
    assert_eq!(
        execute(stmt),
        SQL_SUCCESS,
        "the prepared query still executes: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);

    // A statement in SQL_NEED_DATA is HY010.
    let mut indicator: SQLLEN = 0;
    enter_need_data(stmt, &mut indicator);
    assert_eq!(get_type_info(stmt, SQL_ALL_TYPES), SQL_ERROR);
    expect_state(stmt, "HY010", "get_type_info in SQL_NEED_DATA");
    assert_eq!(cancel(stmt), SQL_SUCCESS, "cancel ends the need-data state");

    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free STMT");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}

/// Null, stale, and disconnected handles are `SQL_INVALID_HANDLE`.
#[test]
fn get_type_info_handles() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (allocated, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(allocated, SQL_SUCCESS);

    assert_eq!(
        get_type_info(std::ptr::null_mut(), SQL_ALL_TYPES),
        SQL_INVALID_HANDLE
    );
    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free statement");
    assert_eq!(get_type_info(stmt, SQL_ALL_TYPES), SQL_INVALID_HANDLE);

    let (allocated, stale) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(allocated, SQL_SUCCESS);
    assert_eq!(disconnect(dbc), SQL_SUCCESS);
    assert_eq!(get_type_info(stale, SQL_ALL_TYPES), SQL_INVALID_HANDLE);

    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free dbc");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free env");
}

/// A `SUCCESS_WITH_INFO` reply installs the catalog and returns the warning
/// with its diagnostic.
#[test]
fn get_type_info_success_with_info() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    config.set_mode("type-info-warn");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (allocated, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(allocated, SQL_SUCCESS);

    assert_eq!(get_type_info(stmt, SQL_ALL_TYPES), SQL_SUCCESS_WITH_INFO);
    assert!(
        diagnostics(SQL_HANDLE_STMT, stmt).contains("01000"),
        "the warning diagnostic is retained: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(num_result_cols(stmt), (SQL_SUCCESS, 19));
    assert_mock_odbc3_rows(stmt);
    assert_eq!(row_count(stmt), (SQL_SUCCESS, -1));
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);

    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free STMT");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}

/// A missed query deadline is `HYT00` and clears local state.
#[test]
fn get_type_info_timeout() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    config.set_mode("hang-get-type-info");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (allocated, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(allocated, SQL_SUCCESS);

    assert_eq!(
        prepare_query(
            stmt,
            b"select credit_limit from customers order by customer_id\0"
        ),
        SQL_SUCCESS
    );
    assert_eq!(set_attribute(stmt, SQL_ATTR_QUERY_TIMEOUT, 1), SQL_SUCCESS);
    let started = Instant::now();
    assert_eq!(get_type_info(stmt, SQL_ALL_TYPES), SQL_ERROR);
    assert!(
        started.elapsed() < Duration::from_secs(10),
        "the query deadline took {:?}",
        started.elapsed()
    );
    expect_state(stmt, "HYT00", "get_type_info query deadline");
    assert_eq!(execute(stmt), SQL_ERROR);
    expect_state(stmt, "HY010", "execute after a timed-out catalog call");

    // Wait for the mock's bounded hold to release before teardown.
    wait_for_report(&config, "hold released get_type_info");
    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free STMT");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}

/// An in-flight cancel answered `HY008` clears local state.
#[test]
fn get_type_info_cancel() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    config.set_mode("cancel-get-type-info");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (allocated, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(allocated, SQL_SUCCESS);

    assert_eq!(
        prepare_query(
            stmt,
            b"select credit_limit from customers order by customer_id\0"
        ),
        SQL_SUCCESS
    );
    let stmt_token = stmt as usize;
    let thread = std::thread::spawn(move || get_type_info(stmt_token as SQLHSTMT, SQL_ALL_TYPES));
    wait_for_report(&config, "request get_type_info");
    assert_eq!(cancel(stmt), SQL_SUCCESS, "the cancel is acknowledged");
    assert_eq!(
        thread.join().expect("the get_type_info thread finishes"),
        SQL_ERROR,
        "the cancelled get_type_info fails"
    );
    expect_state(stmt, "HY008", "cancelled get_type_info");
    // Let the mock's cancel hold release before the follow-up execute.
    wait_for_report(&config, "hold released get_type_info");
    assert_eq!(execute(stmt), SQL_ERROR);
    expect_state(stmt, "HY010", "execute after a cancelled catalog call");

    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free STMT");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}

/// A cancel that trips a queued `get_type_info` returns `HY008` without
/// sending the frame and clears local state.
#[test]
fn get_type_info_locally_tripped_cancel() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    // The release file keeps the first catalog call in flight until the test
    // cancels the queued one, so the slot cannot free before the cancel.
    config.set_mode("async-hold-get-tables");
    let release_file = release_path(&config);
    let env = alloc_env();
    let first_dbc = alloc_connect(env);
    connect(first_dbc);
    let second_dbc = alloc_connect(env);
    connect(second_dbc);
    let (allocated, first_stmt) = alloc_handle(SQL_HANDLE_STMT, first_dbc);
    assert_eq!(allocated, SQL_SUCCESS);
    let (allocated, second_stmt) = alloc_handle(SQL_HANDLE_STMT, second_dbc);
    assert_eq!(allocated, SQL_SUCCESS);

    assert_eq!(
        prepare_query(
            second_stmt,
            b"select credit_limit from customers order by customer_id\0"
        ),
        SQL_SUCCESS
    );
    let first_token = first_stmt as usize;
    let first = std::thread::spawn(move || {
        tables(
            first_token as SQLHSTMT,
            FilterArg::null(),
            FilterArg::null(),
            FilterArg::null(),
            FilterArg::null(),
        )
    });
    wait_for_report(&config, "async-hold entered get_tables");

    let second_token = second_stmt as usize;
    let second = std::thread::spawn(move || get_type_info(second_token as SQLHSTMT, SQL_ALL_TYPES));
    wait_for_catalog_call_start(second_stmt);
    assert_eq!(
        cancel(second_stmt),
        SQL_SUCCESS,
        "cancelling a queued statement reports success"
    );
    release(&release_file);
    assert_eq!(
        second.join().expect("the queued get_type_info finishes"),
        SQL_ERROR,
        "the cancelled queued call fails"
    );
    expect_state(second_stmt, "HY008", "queued get_type_info cancel");
    assert_eq!(
        report_count(&config, "request get_type_info"),
        0,
        "the cancelled queued call must not be sent: {}",
        config.reported()
    );
    assert_eq!(execute(second_stmt), SQL_ERROR);
    expect_state(second_stmt, "HY010", "execute after a queued cancel");

    assert_eq!(
        first.join().expect("the hanging tables call finishes"),
        SQL_SUCCESS,
        "the first catalog call completes"
    );

    expect_success(
        free_handle(SQL_HANDLE_STMT, second_stmt),
        "free second STMT",
    );
    expect_success(free_handle(SQL_HANDLE_STMT, first_stmt), "free first STMT");
    expect_success(free_handle(SQL_HANDLE_DBC, second_dbc), "free second DBC");
    expect_success(free_handle(SQL_HANDLE_DBC, first_dbc), "free first DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}

fn collect_type_info_rows(
    stmt: SQLHSTMT,
    data_type: SQLSMALLINT,
) -> (SQLRETURN, Vec<Vec<Option<String>>>) {
    let return_code = get_type_info(stmt, data_type);
    if return_code != SQL_SUCCESS {
        return (return_code, Vec::new());
    }
    let rows = read_rows(stmt);
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);
    (return_code, rows)
}

fn collect_valid_codes(stmt: SQLHSTMT, codes: &[SQLSMALLINT]) -> Vec<(SQLSMALLINT, SQLRETURN)> {
    codes
        .iter()
        .map(|&code| {
            let return_code = get_type_info(stmt, code);
            if return_code == SQL_SUCCESS {
                assert_eq!(close_cursor(stmt), SQL_SUCCESS);
            }
            (code, return_code)
        })
        .collect()
}

/// The mock's default type-info table (per effective ODBC version) and
/// valid-type set match the host fallback table while the fallback exists.
#[test]
fn type_info_mock_host_table_parity() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let codes: [SQLSMALLINT; 25] = [
        101, -80, 144, 6, -6, 9999, 4, 91, 92, 93, 9, 10, 11, 12, -4, 145, 113, -92, -11, 13, 100,
        146, -93, -12, 5000,
    ];

    // Sidecar-backed ODBC 3.x.
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (allocated, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(allocated, SQL_SUCCESS);
    let (return_code, sidecar_odbc3) = collect_type_info_rows(stmt, SQL_ALL_TYPES);
    assert_eq!(return_code, SQL_SUCCESS);
    let sidecar_valid = collect_valid_codes(stmt, &codes);
    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free STMT");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");

    // Sidecar-backed ODBC 2.x.
    let env = alloc_env();
    assert_eq!(
        set_env_attr(env, SQL_ATTR_ODBC_VERSION, SQL_OV_ODBC2 as SQLLEN),
        SQL_SUCCESS
    );
    let dbc = alloc_connect(env);
    connect(dbc);
    let (allocated, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(allocated, SQL_SUCCESS);
    let (return_code, sidecar_odbc2) = collect_type_info_rows(stmt, SQL_ALL_TYPES);
    assert_eq!(return_code, SQL_SUCCESS);
    let sidecar_odbc2_valid = collect_valid_codes(stmt, &codes);
    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free STMT");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");

    // Host-local fallback.
    config.set_env("MOCK_SIDECAR_TYPE_INFO", "0");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (allocated, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(allocated, SQL_SUCCESS);
    let (return_code, fallback) = collect_type_info_rows(stmt, SQL_ALL_TYPES);
    assert_eq!(return_code, SQL_SUCCESS);
    let fallback_valid = collect_valid_codes(stmt, &codes);
    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free STMT");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");

    assert_eq!(sidecar_odbc3.len(), 15);
    assert_eq!(sidecar_odbc2.len(), 15);
    assert_eq!(fallback.len(), 18);

    let fallback_by_type: std::collections::HashMap<String, Vec<Option<String>>> = fallback
        .iter()
        .map(|row| (row[1].clone().expect("DATA_TYPE"), row.clone()))
        .collect();
    for row in sidecar_odbc3.iter().chain(sidecar_odbc2.iter()) {
        let data_type = row[1].clone().expect("DATA_TYPE");
        let expected = fallback_by_type
            .get(&data_type)
            .unwrap_or_else(|| panic!("fallback row for DATA_TYPE {data_type}"));
        assert_eq!(row, expected, "sidecar row for DATA_TYPE {data_type}");
    }

    assert_eq!(sidecar_valid, fallback_valid);
    assert_eq!(sidecar_odbc2_valid, fallback_valid);
}

/// The wide entrypoint shares the sidecar-backed path and installs the
/// identical 19-column result set.
#[test]
fn get_type_info_w_sidecar() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (allocated, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(allocated, SQL_SUCCESS);

    assert_eq!(get_type_info_w(stmt, SQL_ALL_TYPES), SQL_SUCCESS);
    assert_columns(stmt);
    assert_mock_odbc3_rows(stmt);
    assert_eq!(row_count(stmt), (SQL_SUCCESS, -1));
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);

    assert_eq!(get_type_info(stmt, SQL_ALL_TYPES), SQL_SUCCESS);
    assert_columns(stmt);
    assert_mock_odbc3_rows(stmt);
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);

    assert_eq!(report_count(&config, "request get_type_info"), 2);

    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free STMT");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}
