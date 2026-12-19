// Integration-test helpers run only under `cargo test`; clippy's test
// allowances do not cover helper functions outside `#[test]`, and the DLL
// calls are raw C ABI.
#![allow(clippy::undocumented_unsafe_blocks)]
#![allow(clippy::too_many_lines)]

//! SDK conformance: host-local `SQLColAttribute`.
//!
//! The captured `col_attribute_*` scenarios replay through the golden suite.
//! This file keeps the host-defined output contract the mock can exercise
//! directly: the numeric and character fields come from the IRD, `SQL_DESC_COUNT`
//! ignores `ColumnNumber`, a successful non-query reports 0 for the count and
//! `07005` for other fields, truncation reports `01004` with `"cus"` and the
//! reference's ANSI length 11, a null character buffer only reports the length,
//! bookmark/out-of-range columns are `07009`, an unknown field is `HY091`, a
//! negative buffer is `HY090` for a character field but ignored for a numeric
//! field, an unexecuted or closed statement is `HY010`, a stale or disconnected
//! statement is `SQL_INVALID_HANDLE`, and null output pointers are not
//! dereferenced (a null `StringLengthPtr` still lets the character text be
//! written).

use flex_odbc_test_harness::*;

const NTS: SQLINTEGER = SQL_NTS as SQLINTEGER;

const TWO_COLUMN_QUERY: &[u8] = b"select customer_id, name from customers order by customer_id\0";
const NON_QUERY: &[u8] = b"create table row_count_temp (id int not null, name varchar(20) null)\0";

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

#[test]
fn statement_col_attribute() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));

    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);

    let (stmt_return, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(stmt_return, SQL_SUCCESS);

    // A never-executed statement is a function-sequence error, including for
    // the SQL_DESC_COUNT header field.
    assert_eq!(
        col_attribute_numeric(stmt, 1, SQL_DESC_CONCISE_TYPE).0,
        SQL_ERROR
    );
    expect_sqlstate(
        SQL_HANDLE_STMT,
        stmt,
        "HY010",
        "col_attribute before execute",
    );
    assert_eq!(col_attribute_numeric(stmt, 1, SQL_DESC_COUNT).0, SQL_ERROR);
    expect_sqlstate(
        SQL_HANDLE_STMT,
        stmt,
        "HY010",
        "col_attribute count before execute",
    );

    execute(stmt, TWO_COLUMN_QUERY);

    // The numeric core of the INTEGER column.
    assert_eq!(
        col_attribute_numeric(stmt, 1, SQL_DESC_CONCISE_TYPE),
        (SQL_SUCCESS, 4)
    );
    assert_eq!(
        col_attribute_numeric(stmt, 1, SQL_DESC_TYPE),
        (SQL_SUCCESS, 4)
    );
    assert_eq!(
        col_attribute_numeric(stmt, 1, SQL_DESC_NULLABLE),
        (SQL_SUCCESS, 0)
    );
    assert_eq!(
        col_attribute_numeric(stmt, 1, SQL_DESC_PRECISION),
        (SQL_SUCCESS, 10)
    );
    assert_eq!(
        col_attribute_numeric(stmt, 1, SQL_COLUMN_PRECISION),
        (SQL_SUCCESS, 10)
    );
    assert_eq!(
        col_attribute_numeric(stmt, 1, SQL_DESC_SCALE),
        (SQL_SUCCESS, 0)
    );
    assert_eq!(
        col_attribute_numeric(stmt, 1, SQL_COLUMN_SCALE),
        (SQL_SUCCESS, 0)
    );
    assert_eq!(
        col_attribute_numeric(stmt, 1, SQL_DESC_LENGTH),
        (SQL_SUCCESS, 10)
    );
    assert_eq!(
        col_attribute_numeric(stmt, 1, SQL_COLUMN_LENGTH),
        (SQL_SUCCESS, 4)
    );
    assert_eq!(
        col_attribute_numeric(stmt, 1, SQL_DESC_OCTET_LENGTH),
        (SQL_SUCCESS, 4)
    );
    assert_eq!(
        col_attribute_numeric(stmt, 1, SQL_DESC_DISPLAY_SIZE),
        (SQL_SUCCESS, 11)
    );
    assert_eq!(
        col_attribute_numeric(stmt, 1, SQL_DESC_UNSIGNED),
        (SQL_SUCCESS, 0)
    );
    assert_eq!(
        col_attribute_numeric(stmt, 1, SQL_DESC_UPDATABLE),
        (SQL_SUCCESS, 2)
    );
    assert_eq!(
        col_attribute_numeric(stmt, 1, SQL_DESC_SEARCHABLE),
        (SQL_SUCCESS, 2)
    );
    assert_eq!(
        col_attribute_numeric(stmt, 1, SQL_DESC_NUM_PREC_RADIX),
        (SQL_SUCCESS, 10)
    );
    assert_eq!(
        col_attribute_numeric(stmt, 1, SQL_DESC_UNNAMED),
        (SQL_SUCCESS, 0)
    );

    // SQL_DESC_COUNT is the IRD record count; it ignores ColumnNumber.
    assert_eq!(
        col_attribute_numeric(stmt, 1, SQL_DESC_COUNT),
        (SQL_SUCCESS, 2)
    );
    assert_eq!(
        col_attribute_numeric(stmt, 99, SQL_DESC_COUNT),
        (SQL_SUCCESS, 2)
    );

    // The character column reports its wide metadata.
    assert_eq!(
        col_attribute_numeric(stmt, 2, SQL_DESC_CONCISE_TYPE),
        (SQL_SUCCESS, -9)
    );
    assert_eq!(
        col_attribute_numeric(stmt, 2, SQL_DESC_OCTET_LENGTH),
        (SQL_SUCCESS, 128)
    );

    // The character fields.
    let (return_code, text, length) = col_attribute_character(stmt, 1, SQL_DESC_NAME, 256, false);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(text.as_deref(), Some("customer_id"));
    assert_eq!(length, 11);
    let (return_code, text, length) = col_attribute_character(stmt, 1, SQL_DESC_LABEL, 256, false);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(text.as_deref(), Some("customer_id"));
    assert_eq!(length, 11);
    let (return_code, text, length) =
        col_attribute_character(stmt, 1, SQL_DESC_TYPE_NAME, 256, false);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(text.as_deref(), Some("int"));
    assert_eq!(length, 3);
    let (return_code, text, length) =
        col_attribute_character(stmt, 1, SQL_DESC_TABLE_NAME, 256, false);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(text.as_deref(), Some(""));
    assert_eq!(length, 0);
    let (return_code, text, length) =
        col_attribute_character(stmt, 2, SQL_DESC_LITERAL_PREFIX, 256, false);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(text.as_deref(), Some("N'"));
    assert_eq!(length, 2);

    // A four-byte buffer truncates to "cus" but reports the reference's ANSI
    // byte count (11), not the Driver Manager's wide count.
    let (return_code, text, length) = col_attribute_character(stmt, 1, SQL_DESC_NAME, 4, false);
    assert_eq!(return_code, SQL_SUCCESS_WITH_INFO);
    assert_eq!(text.as_deref(), Some("cus"));
    assert_eq!(length, 11);
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "01004", "col_attribute truncated");

    // A null character buffer writes no text but still reports the length.
    let (return_code, text, length) = col_attribute_character(stmt, 1, SQL_DESC_NAME, 256, true);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(text, None);
    assert_eq!(length, 11);

    // Column 0 (bookmarks off) and a column past the end are invalid indexes.
    assert_eq!(
        col_attribute_numeric(stmt, 0, SQL_DESC_CONCISE_TYPE).0,
        SQL_ERROR
    );
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "07009", "col_attribute column 0");
    assert_eq!(
        col_attribute_numeric(stmt, 3, SQL_DESC_CONCISE_TYPE).0,
        SQL_ERROR
    );
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "07009", "col_attribute out of range");

    // An unknown field identifier is HY091.
    assert_eq!(col_attribute_numeric(stmt, 1, 9999).0, SQL_ERROR);
    expect_sqlstate(
        SQL_HANDLE_STMT,
        stmt,
        "HY091",
        "col_attribute invalid field",
    );

    // A negative buffer length is rejected for the character output.
    let (return_code, _, _) = col_attribute_character(stmt, 1, SQL_DESC_NAME, -1, false);
    assert_eq!(return_code, SQL_ERROR);
    expect_sqlstate(
        SQL_HANDLE_STMT,
        stmt,
        "HY090",
        "col_attribute negative buffer",
    );

    // Numeric fields ignore the character arguments, so a negative buffer
    // length there succeeds and still writes the value.
    let mut value: SQLLEN = 0;
    // SAFETY: the statement is live and the numeric output pointer is valid.
    assert_eq!(
        unsafe {
            SQLColAttribute(
                stmt,
                1,
                SQL_DESC_CONCISE_TYPE,
                std::ptr::null_mut(),
                -1,
                std::ptr::null_mut(),
                &mut value,
            )
        },
        SQL_SUCCESS
    );
    assert_eq!(value, 4);

    // Null output pointers are not dereferenced. The reference leaves them
    // undefined; the host guards every one and still succeeds.
    // SAFETY: the statement is live and the driver must not write through the
    // null pointers.
    assert_eq!(
        unsafe {
            SQLColAttribute(
                stmt,
                1,
                SQL_DESC_NAME,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            )
        },
        SQL_SUCCESS
    );
    assert_eq!(
        unsafe {
            SQLColAttribute(
                stmt,
                1,
                SQL_DESC_CONCISE_TYPE,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            )
        },
        SQL_SUCCESS
    );

    // A real character buffer with a null StringLengthPtr still writes the
    // text and succeeds.
    let mut name = [0u8; 256];
    // SAFETY: the statement is live, the character buffer is writable for its
    // length, and the null StringLengthPtr is guarded.
    assert_eq!(
        unsafe {
            SQLColAttribute(
                stmt,
                1,
                SQL_DESC_NAME,
                name.as_mut_ptr().cast(),
                name.len() as SQLSMALLINT,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            )
        },
        SQL_SUCCESS
    );
    assert_eq!(&name[..12], b"customer_id\0");

    // A successful non-query: the count is 0 and succeeds; every other field
    // is 07005 before the column index is checked.
    execute(stmt, NON_QUERY);
    assert_eq!(
        col_attribute_numeric(stmt, 1, SQL_DESC_COUNT),
        (SQL_SUCCESS, 0)
    );
    assert_eq!(
        col_attribute_numeric(stmt, 1, SQL_DESC_CONCISE_TYPE).0,
        SQL_ERROR
    );
    expect_sqlstate(
        SQL_HANDLE_STMT,
        stmt,
        "07005",
        "col_attribute after non-query",
    );

    // SQLCloseCursor discards the result metadata.
    execute(stmt, TWO_COLUMN_QUERY);
    expect_success(close_cursor(stmt), "SQLCloseCursor");
    assert_eq!(
        col_attribute_numeric(stmt, 1, SQL_DESC_CONCISE_TYPE).0,
        SQL_ERROR
    );
    expect_sqlstate(
        SQL_HANDLE_STMT,
        stmt,
        "HY010",
        "col_attribute after close cursor",
    );

    // SQLFreeStmt(SQL_CLOSE) behaves like SQLCloseCursor for metadata.
    execute(stmt, TWO_COLUMN_QUERY);
    expect_success(free_stmt(stmt, SQL_CLOSE), "SQLFreeStmt(SQL_CLOSE)");
    assert_eq!(
        col_attribute_numeric(stmt, 1, SQL_DESC_CONCISE_TYPE).0,
        SQL_ERROR
    );
    expect_sqlstate(
        SQL_HANDLE_STMT,
        stmt,
        "HY010",
        "col_attribute after free_stmt close",
    );

    // A stale handle is invalid, as is a live statement after SQLDisconnect.
    let (stale_return, stale) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(stale_return, SQL_SUCCESS);
    expect_success(
        free_handle(SQL_HANDLE_STMT, stale),
        "free the stale statement",
    );
    assert_eq!(
        col_attribute_numeric(stale, 1, SQL_DESC_CONCISE_TYPE).0,
        SQL_INVALID_HANDLE
    );

    expect_success(disconnect(dbc), "SQLDisconnect");
    assert_eq!(
        col_attribute_numeric(stmt, 1, SQL_DESC_CONCISE_TYPE).0,
        SQL_INVALID_HANDLE
    );

    expect_success(
        free_handle(SQL_HANDLE_DBC, dbc),
        "free DBC after disconnect",
    );
    expect_success(
        free_handle(SQL_HANDLE_ENV, env),
        "free ENV after disconnect",
    );
}

const CREATED_AT_QUERY: &[u8] = b"select created_at from customers order by customer_id\0";

/// Under `SQL_OV_ODBC2` the concise datetime type is 11 for wire 93.
#[test]
fn col_attribute_under_odbc2_reports_datetime_codes() {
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

    execute(stmt, CREATED_AT_QUERY);
    let (return_code, value) = col_attribute_numeric(stmt, 1, SQL_DESC_CONCISE_TYPE);
    assert_eq!((return_code, value), (SQL_SUCCESS, 11));
    // The type name is the data-source name and does not change with the
    // application's ODBC version.
    let (return_code, name, length) =
        col_attribute_character(stmt, 1, SQL_DESC_TYPE_NAME, 64, false);
    assert_eq!(
        (return_code, name.as_deref(), length),
        (SQL_SUCCESS, Some("datetime"), 8)
    );

    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free STMT");
    expect_success(disconnect(dbc), "SQLDisconnect");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");

    // The default SQL_OV_ODBC3 environment reports the 3.x code unchanged.
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (allocated, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(allocated, SQL_SUCCESS);
    execute(stmt, CREATED_AT_QUERY);
    let (return_code, value) = col_attribute_numeric(stmt, 1, SQL_DESC_CONCISE_TYPE);
    assert_eq!((return_code, value), (SQL_SUCCESS, 93));

    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free STMT");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}
