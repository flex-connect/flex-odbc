// Integration-test helpers run only under `cargo test`; clippy's test
// allowances do not cover helper functions outside `#[test]`.
#![allow(clippy::expect_used, clippy::panic)]
#![allow(clippy::too_many_lines)]

//! SDK conformance: the host-local `SQLGetTypeInfo` catalog.
//!
//! The captured `get_type_info_*` scenarios replay through the golden suite and
//! assert only the return code and SQLSTATE. This file pins the host-defined
//! surface the SQL Server capture cannot portably assert: the reference's 19
//! columns, the seven basic-type rows and their attribute values, the
//! valid-but-unsupported empty result set, and the direct-FFI state paths.
//!
//! The call is host-local, but environment and connection setup still use the
//! mock sidecar; the catalog itself asks it for nothing.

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
/// `SQL_ALL_TYPES`.
const SQL_ALL_TYPES: SQLSMALLINT = 0;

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

/// The catalog is version-independent: an `SQL_OV_ODBC2` environment returns
/// the same eighteen rows, including both the 9/10/11 and 91/92/93 datetime
/// codes.
#[test]
fn get_type_info_is_version_independent() {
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
    assert_eq!(read_rows(stmt), expected_rows(0..18));

    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free STMT");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}

#[test]
fn statement_get_type_info() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));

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
    let mut text = b"select customer_id from customers order by customer_id\0".to_vec();
    assert_eq!(
        prepare(stmt, Some(&mut text), SQL_NTS_LEN as SQLINTEGER),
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
}
