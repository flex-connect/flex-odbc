//! SDK conformance: host-local `SQLSetStmtAttr`/`SQLGetStmtAttr`.
//!
//! These attributes send no sidecar frame. The file pins the default values,
//! the stored `SQL_ATTR_MAX_ROWS` behavior, the read-only live
//! `SQL_ATTR_ROW_NUMBER`, and the reference's error mapping: an unknown
//! attribute is `HY092`, an unimplemented behavior is `HYC00`, an illegal value
//! is `HY024`, and a stale or disconnected statement is `SQL_INVALID_HANDLE`.

use flex_odbc_test_harness::*;

fn set_attribute(stmt: SQLHSTMT, attribute: SQLINTEGER, value: isize) -> SQLRETURN {
    // SAFETY: the statement handle is live and integer attributes are passed by
    // value in ValuePtr.
    unsafe { SQLSetStmtAttr(stmt, attribute, value as SQLPOINTER, 0) }
}

fn get_ulen(stmt: SQLHSTMT, attribute: SQLINTEGER) -> (SQLRETURN, SQLULEN) {
    let mut value: SQLULEN = 0;
    let mut length: SQLINTEGER = 0;
    // SAFETY: the statement handle is live and the output buffer is a SQLULEN,
    // the documented width for the row-count attributes read here.
    let return_code = unsafe {
        SQLGetStmtAttr(
            stmt,
            attribute,
            std::ptr::addr_of_mut!(value).cast(),
            std::mem::size_of::<SQLULEN>() as SQLINTEGER,
            &mut length,
        )
    };
    (return_code, value)
}

fn get_uinteger(stmt: SQLHSTMT, attribute: SQLINTEGER) -> (SQLRETURN, SQLUINTEGER) {
    let mut value: SQLUINTEGER = 0;
    let mut length: SQLINTEGER = 0;
    // SAFETY: as above, with the SQLUINTEGER width the remaining attributes use.
    let return_code = unsafe {
        SQLGetStmtAttr(
            stmt,
            attribute,
            std::ptr::addr_of_mut!(value).cast(),
            std::mem::size_of::<SQLUINTEGER>() as SQLINTEGER,
            &mut length,
        )
    };
    (return_code, value)
}

fn get_pointer(stmt: SQLHSTMT, attribute: SQLINTEGER) -> (SQLRETURN, SQLPOINTER) {
    let mut value: SQLPOINTER = std::ptr::null_mut();
    let mut length: SQLINTEGER = 0;
    // SAFETY: the statement handle is live and the output buffer is a
    // SQLPOINTER, the documented width for the bind offset attribute.
    let return_code = unsafe {
        SQLGetStmtAttr(
            stmt,
            attribute,
            std::ptr::addr_of_mut!(value).cast(),
            std::mem::size_of::<SQLPOINTER>() as SQLINTEGER,
            &mut length,
        )
    };
    (return_code, value)
}

fn set_pointer(stmt: SQLHSTMT, attribute: SQLINTEGER, value: SQLPOINTER) -> SQLRETURN {
    // SAFETY: the statement handle is live and pointer attributes pass the
    // address by value in ValuePtr.
    unsafe { SQLSetStmtAttr(stmt, attribute, value, 0) }
}

#[test]
fn statement_attributes() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));

    let env = alloc_env();
    let dbc = alloc_connect(env);
    let mut input = b"DSN=mock;\0".to_vec();
    let mut out = [0u8; 128];
    let (connected, _) = driver_connect(dbc, &mut input, &mut out);
    assert_eq!(
        connected,
        SQL_SUCCESS,
        "connect: {}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );

    let (stmt_return, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(stmt_return, SQL_SUCCESS);

    // --- Defaults are reported and no frame is sent ---
    assert_eq!(get_ulen(stmt, SQL_ATTR_MAX_ROWS), (SQL_SUCCESS, 0));
    assert_eq!(get_ulen(stmt, SQL_ATTR_ROW_ARRAY_SIZE), (SQL_SUCCESS, 1));
    // No cursor is open on a freshly allocated statement.
    assert_eq!(get_ulen(stmt, SQL_ATTR_ROW_NUMBER).0, SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "24000", "row number with no cursor");
    assert_eq!(
        get_uinteger(stmt, SQL_ATTR_NOSCAN),
        (SQL_SUCCESS, SQL_NOSCAN_OFF as SQLUINTEGER)
    );
    assert_eq!(
        get_uinteger(stmt, SQL_ATTR_RETRIEVE_DATA),
        (SQL_SUCCESS, SQL_RD_ON as SQLUINTEGER)
    );
    assert_eq!(
        get_uinteger(stmt, SQL_ATTR_CURSOR_TYPE),
        (SQL_SUCCESS, SQL_CURSOR_FORWARD_ONLY as SQLUINTEGER)
    );
    assert_eq!(
        get_uinteger(stmt, SQL_ATTR_CONCURRENCY),
        (SQL_SUCCESS, SQL_CONCUR_READ_ONLY as SQLUINTEGER)
    );
    assert_eq!(get_uinteger(stmt, SQL_ATTR_ROW_BIND_TYPE), (SQL_SUCCESS, 0));
    assert_eq!(
        get_pointer(stmt, SQL_ATTR_ROW_BIND_OFFSET_PTR),
        (SQL_SUCCESS, std::ptr::null_mut())
    );
    assert_eq!(get_uinteger(stmt, SQL_ATTR_USE_BOOKMARKS), (SQL_SUCCESS, 0));

    // A null output pointer is guarded and still succeeds.
    let mut length: SQLINTEGER = 0;
    // SAFETY: the statement handle is live; the null output pointer writes
    // nothing.
    assert_eq!(
        unsafe {
            SQLGetStmtAttr(
                stmt,
                SQL_ATTR_MAX_ROWS,
                std::ptr::null_mut(),
                0,
                &mut length,
            )
        },
        SQL_SUCCESS
    );

    // --- SQL_ATTR_MAX_ROWS limits the rows a result set returns ---
    assert_eq!(set_attribute(stmt, SQL_ATTR_MAX_ROWS, 1), SQL_SUCCESS);
    assert_eq!(get_ulen(stmt, SQL_ATTR_MAX_ROWS), (SQL_SUCCESS, 1));

    let mut text = b"select customer_id from customers order by customer_id\0".to_vec();
    assert_eq!(
        exec_direct(stmt, Some(text.as_mut_slice()), SQL_NTS.into()),
        SQL_SUCCESS
    );
    assert_eq!(fetch(stmt), SQL_SUCCESS);
    assert_eq!(
        get_ulen(stmt, SQL_ATTR_ROW_NUMBER),
        (SQL_SUCCESS, 1),
        "the first fetched row is row 1"
    );
    assert_eq!(fetch(stmt), SQL_NO_DATA);
    // The cursor ran past the end, so no row is positioned.
    assert_eq!(get_ulen(stmt, SQL_ATTR_ROW_NUMBER).0, SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "24000", "row number past the end");

    // The open cursor keeps the limit it was installed with: the new value
    // applies to later result sets, reported as a substituted option.
    assert_eq!(
        set_attribute(stmt, SQL_ATTR_MAX_ROWS, 5),
        SQL_SUCCESS_WITH_INFO
    );
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "01S02", "open-cursor row limit");
    assert_eq!(get_ulen(stmt, SQL_ATTR_MAX_ROWS), (SQL_SUCCESS, 5));

    // Zero restores the unlimited default: all six customer rows come back.
    assert_eq!(
        set_attribute(stmt, SQL_ATTR_MAX_ROWS, 0),
        SQL_SUCCESS_WITH_INFO
    );
    assert_eq!(
        exec_direct(stmt, Some(text.as_mut_slice()), SQL_NTS.into()),
        SQL_SUCCESS
    );
    for row in 1..=6 {
        assert_eq!(fetch(stmt), SQL_SUCCESS, "unlimited fetch {row}");
    }
    assert_eq!(fetch(stmt), SQL_NO_DATA);

    // The cursor-shaping attributes cannot change while the cursor is open.
    assert_eq!(
        set_attribute(stmt, SQL_ATTR_CURSOR_TYPE, SQL_CURSOR_STATIC),
        SQL_ERROR
    );
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "24000", "open cursor");

    assert_eq!(close_cursor(stmt), SQL_SUCCESS);

    // The same cap applies to a sidecar-backed catalog result.
    assert_eq!(set_attribute(stmt, SQL_ATTR_MAX_ROWS, 1), SQL_SUCCESS);
    assert_eq!(
        tables(
            stmt,
            FilterArg::null(),
            FilterArg::null(),
            FilterArg::null(),
            FilterArg::null(),
        ),
        SQL_SUCCESS
    );
    assert_eq!(fetch(stmt), SQL_SUCCESS);
    assert_eq!(fetch(stmt), SQL_NO_DATA);
    assert_eq!(
        set_attribute(stmt, SQL_ATTR_MAX_ROWS, 0),
        SQL_SUCCESS_WITH_INFO,
        "the catalog cursor is open"
    );
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);

    // --- Legal sets and read-backs ---
    assert_eq!(
        set_attribute(stmt, SQL_ATTR_NOSCAN, SQL_NOSCAN_ON),
        SQL_SUCCESS
    );
    assert_eq!(
        get_uinteger(stmt, SQL_ATTR_NOSCAN),
        (SQL_SUCCESS, SQL_NOSCAN_ON as SQLUINTEGER)
    );
    assert_eq!(
        set_attribute(stmt, SQL_ATTR_RETRIEVE_DATA, SQL_RD_OFF),
        SQL_SUCCESS
    );
    assert_eq!(
        get_uinteger(stmt, SQL_ATTR_RETRIEVE_DATA),
        (SQL_SUCCESS, SQL_RD_OFF as SQLUINTEGER)
    );
    assert_eq!(set_attribute(stmt, SQL_ATTR_QUERY_TIMEOUT, 0), SQL_SUCCESS);

    // --- Error mapping ---
    assert_eq!(set_attribute(stmt, 9999, 0), SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY092", "unknown attribute");
    assert_eq!(
        get_uinteger(stmt, 9999).0,
        SQL_ERROR,
        "an unknown attribute is an error on get too"
    );
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY092", "unknown attribute on get");

    assert_eq!(set_attribute(stmt, SQL_ATTR_MAX_ROWS, -1), SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY024", "negative MAX_ROWS");

    // --- Row-wise binding and the bind offset pointer ---
    // Both live in the ARD header, so a positive row size is stored, reads
    // back, and does not need an open cursor.
    assert_eq!(set_attribute(stmt, SQL_ATTR_ROW_BIND_TYPE, 8), SQL_SUCCESS);
    assert_eq!(get_uinteger(stmt, SQL_ATTR_ROW_BIND_TYPE), (SQL_SUCCESS, 8));
    assert_eq!(set_attribute(stmt, SQL_ATTR_ROW_BIND_TYPE, 0), SQL_SUCCESS);
    assert_eq!(get_uinteger(stmt, SQL_ATTR_ROW_BIND_TYPE), (SQL_SUCCESS, 0));

    let mut offset: SQLLEN = 0;
    let offset_pointer = std::ptr::addr_of_mut!(offset).cast::<std::ffi::c_void>();
    assert_eq!(
        set_pointer(stmt, SQL_ATTR_ROW_BIND_OFFSET_PTR, offset_pointer),
        SQL_SUCCESS
    );
    assert_eq!(
        get_pointer(stmt, SQL_ATTR_ROW_BIND_OFFSET_PTR),
        (SQL_SUCCESS, offset_pointer)
    );
    assert_eq!(
        set_pointer(stmt, SQL_ATTR_ROW_BIND_OFFSET_PTR, std::ptr::null_mut()),
        SQL_SUCCESS
    );
    assert_eq!(
        get_pointer(stmt, SQL_ATTR_ROW_BIND_OFFSET_PTR),
        (SQL_SUCCESS, std::ptr::null_mut())
    );

    // A negative row size is an illegal value and leaves the stored header.
    assert_eq!(set_attribute(stmt, SQL_ATTR_ROW_BIND_TYPE, 8), SQL_SUCCESS);
    assert_eq!(set_attribute(stmt, SQL_ATTR_ROW_BIND_TYPE, -1), SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY024", "negative row bind type");
    assert_eq!(get_uinteger(stmt, SQL_ATTR_ROW_BIND_TYPE), (SQL_SUCCESS, 8));

    assert_eq!(set_attribute(stmt, SQL_ATTR_ROW_ARRAY_SIZE, 0), SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY024", "zero row array size");
    // Every value at or above 1 is honored, not substituted.
    assert_eq!(set_attribute(stmt, SQL_ATTR_ROW_ARRAY_SIZE, 2), SQL_SUCCESS);
    assert_eq!(get_ulen(stmt, SQL_ATTR_ROW_ARRAY_SIZE), (SQL_SUCCESS, 2));
    assert_eq!(
        set_attribute(stmt, SQL_ATTR_ROW_ARRAY_SIZE, 1000),
        SQL_SUCCESS
    );
    assert_eq!(get_ulen(stmt, SQL_ATTR_ROW_ARRAY_SIZE), (SQL_SUCCESS, 1000));
    assert_eq!(set_attribute(stmt, SQL_ATTR_ROW_ARRAY_SIZE, -1), SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY024", "negative row array size");
    assert_eq!(get_ulen(stmt, SQL_ATTR_ROW_ARRAY_SIZE), (SQL_SUCCESS, 1000));

    // The row-status and rows-fetched pointers default to null, round-trip an
    // address, and clear.
    assert_eq!(
        get_pointer(stmt, SQL_ATTR_ROW_STATUS_PTR),
        (SQL_SUCCESS, std::ptr::null_mut())
    );
    assert_eq!(
        get_pointer(stmt, SQL_ATTR_ROWS_FETCHED_PTR),
        (SQL_SUCCESS, std::ptr::null_mut())
    );
    let mut status_cell = [0u16; 3];
    let status_pointer = status_cell.as_mut_ptr().cast::<std::ffi::c_void>();
    let mut fetched_cell: SQLULEN = 0;
    let fetched_pointer = std::ptr::addr_of_mut!(fetched_cell).cast::<std::ffi::c_void>();
    assert_eq!(
        set_pointer(stmt, SQL_ATTR_ROW_STATUS_PTR, status_pointer),
        SQL_SUCCESS
    );
    assert_eq!(
        get_pointer(stmt, SQL_ATTR_ROW_STATUS_PTR),
        (SQL_SUCCESS, status_pointer)
    );
    assert_eq!(
        set_pointer(stmt, SQL_ATTR_ROWS_FETCHED_PTR, fetched_pointer),
        SQL_SUCCESS
    );
    assert_eq!(
        get_pointer(stmt, SQL_ATTR_ROWS_FETCHED_PTR),
        (SQL_SUCCESS, fetched_pointer)
    );
    for attribute in [SQL_ATTR_ROW_STATUS_PTR, SQL_ATTR_ROWS_FETCHED_PTR] {
        assert_eq!(
            set_pointer(stmt, attribute, std::ptr::null_mut()),
            SQL_SUCCESS
        );
        assert_eq!(
            get_pointer(stmt, attribute),
            (SQL_SUCCESS, std::ptr::null_mut())
        );
    }

    // The mock advertises a static cursor, so the request is accepted and
    // reads back. A keyset-driven request is still substituted.
    assert_eq!(
        set_attribute(stmt, SQL_ATTR_CURSOR_TYPE, SQL_CURSOR_STATIC),
        SQL_SUCCESS
    );
    assert_eq!(
        get_uinteger(stmt, SQL_ATTR_CURSOR_TYPE),
        (SQL_SUCCESS, SQL_CURSOR_STATIC as SQLUINTEGER)
    );
    assert_eq!(
        set_attribute(stmt, SQL_ATTR_CURSOR_TYPE, SQL_CURSOR_KEYSET_DRIVEN),
        SQL_SUCCESS_WITH_INFO
    );
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "01S02", "keyset cursor");
    assert_eq!(
        get_uinteger(stmt, SQL_ATTR_CURSOR_TYPE),
        (SQL_SUCCESS, SQL_CURSOR_STATIC as SQLUINTEGER)
    );

    assert_eq!(
        set_attribute(stmt, SQL_ATTR_CONCURRENCY, SQL_CONCUR_LOCK),
        SQL_SUCCESS_WITH_INFO
    );
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "01S02", "updatable cursor");
    assert_eq!(
        get_uinteger(stmt, SQL_ATTR_CONCURRENCY),
        (SQL_SUCCESS, SQL_CONCUR_READ_ONLY as SQLUINTEGER)
    );

    assert_eq!(
        set_attribute(stmt, SQL_ATTR_USE_BOOKMARKS, SQL_UB_ON),
        SQL_ERROR
    );
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HYC00", "bookmarks");

    assert_eq!(set_attribute(stmt, SQL_ATTR_METADATA_ID, 1), SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HYC00", "metadata id");
    assert_eq!(
        get_uinteger(stmt, SQL_ATTR_METADATA_ID).0,
        SQL_ERROR,
        "SQL_ATTR_METADATA_ID is an error on get too"
    );
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HYC00", "metadata id on get");

    assert_eq!(set_attribute(stmt, SQL_ATTR_QUERY_TIMEOUT, 30), SQL_SUCCESS);
    assert_eq!(
        get_ulen(stmt, SQL_ATTR_QUERY_TIMEOUT),
        (SQL_SUCCESS, 30),
        "a positive query timeout is stored without substitution"
    );
    assert_eq!(set_attribute(stmt, SQL_ATTR_QUERY_TIMEOUT, -1), SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY024", "negative query timeout");
    assert_eq!(
        get_ulen(stmt, SQL_ATTR_QUERY_TIMEOUT),
        (SQL_SUCCESS, 30),
        "a rejected negative value leaves the stored value"
    );
    assert_eq!(set_attribute(stmt, SQL_ATTR_QUERY_TIMEOUT, 0), SQL_SUCCESS);

    assert_eq!(set_attribute(stmt, SQL_ATTR_ROW_NUMBER, 1), SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY092", "read-only row number");

    // A prepared statement rejects the cursor-shaping attributes with HY011.
    let mut query = b"select customer_id from customers order by customer_id\0".to_vec();
    assert_eq!(
        prepare(stmt, Some(query.as_mut_slice()), SQL_NTS.into()),
        SQL_SUCCESS
    );
    assert_eq!(
        set_attribute(stmt, SQL_ATTR_CURSOR_TYPE, SQL_CURSOR_STATIC),
        SQL_ERROR
    );
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY011", "prepared statement");

    // The bind attributes have no prepared or open-cursor gate; both take
    // effect on the next fetch.
    assert_eq!(set_attribute(stmt, SQL_ATTR_ROW_BIND_TYPE, 16), SQL_SUCCESS);
    assert_eq!(
        set_pointer(stmt, SQL_ATTR_ROW_BIND_OFFSET_PTR, offset_pointer),
        SQL_SUCCESS
    );
    // The rowset attributes likewise have no prepared or open-cursor gate.
    assert_eq!(set_attribute(stmt, SQL_ATTR_ROW_ARRAY_SIZE, 4), SQL_SUCCESS);
    assert_eq!(
        set_pointer(stmt, SQL_ATTR_ROW_STATUS_PTR, status_pointer),
        SQL_SUCCESS
    );
    assert_eq!(
        set_pointer(stmt, SQL_ATTR_ROWS_FETCHED_PTR, fetched_pointer),
        SQL_SUCCESS
    );
    assert_eq!(execute(stmt), SQL_SUCCESS);
    assert_eq!(fetch(stmt), SQL_SUCCESS);
    assert_eq!(set_attribute(stmt, SQL_ATTR_ROW_BIND_TYPE, 32), SQL_SUCCESS);
    assert_eq!(
        set_pointer(stmt, SQL_ATTR_ROW_BIND_OFFSET_PTR, std::ptr::null_mut()),
        SQL_SUCCESS
    );
    assert_eq!(set_attribute(stmt, SQL_ATTR_ROW_ARRAY_SIZE, 5), SQL_SUCCESS);
    assert_eq!(
        set_pointer(stmt, SQL_ATTR_ROW_STATUS_PTR, std::ptr::null_mut()),
        SQL_SUCCESS
    );
    assert_eq!(
        set_pointer(stmt, SQL_ATTR_ROWS_FETCHED_PTR, std::ptr::null_mut()),
        SQL_SUCCESS
    );

    // A null output pointer writes nothing and succeeds for both.
    let mut length: SQLINTEGER = 0;
    // SAFETY: the statement handle is live; a null output pointer writes
    // nothing.
    assert_eq!(
        unsafe {
            SQLGetStmtAttr(
                stmt,
                SQL_ATTR_ROW_BIND_TYPE,
                std::ptr::null_mut(),
                0,
                &mut length,
            )
        },
        SQL_SUCCESS
    );
    // SAFETY: as above, for the pointer attribute.
    assert_eq!(
        unsafe {
            SQLGetStmtAttr(
                stmt,
                SQL_ATTR_ROW_BIND_OFFSET_PTR,
                std::ptr::null_mut(),
                0,
                &mut length,
            )
        },
        SQL_SUCCESS
    );

    // --- Invalid handles ---
    // SAFETY: the null handle is not a token the registry knows.
    assert_eq!(
        unsafe { SQLSetStmtAttr(std::ptr::null_mut(), SQL_ATTR_MAX_ROWS, 1 as SQLPOINTER, 0) },
        SQL_INVALID_HANDLE
    );
    // SAFETY: the null handle is not a token the registry knows.
    assert_eq!(
        unsafe {
            SQLSetStmtAttr(
                std::ptr::null_mut(),
                SQL_ATTR_ROW_BIND_TYPE,
                8 as SQLPOINTER,
                0,
            )
        },
        SQL_INVALID_HANDLE
    );
    // SAFETY: as above, for the pointer attribute.
    assert_eq!(
        unsafe {
            SQLSetStmtAttr(
                std::ptr::null_mut(),
                SQL_ATTR_ROW_BIND_OFFSET_PTR,
                std::ptr::null_mut(),
                0,
            )
        },
        SQL_INVALID_HANDLE
    );
    // SAFETY: as above, for the get.
    assert_eq!(
        unsafe {
            SQLGetStmtAttr(
                std::ptr::null_mut(),
                SQL_ATTR_ROW_BIND_TYPE,
                std::ptr::null_mut(),
                0,
                &mut length,
            )
        },
        SQL_INVALID_HANDLE
    );
    // SAFETY: as above, for the get.
    assert_eq!(
        unsafe {
            SQLGetStmtAttr(
                std::ptr::null_mut(),
                SQL_ATTR_ROW_BIND_OFFSET_PTR,
                std::ptr::null_mut(),
                0,
                &mut length,
            )
        },
        SQL_INVALID_HANDLE
    );

    // A freed statement handle is invalid for both attributes.
    let (freed_return, freed) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(freed_return, SQL_SUCCESS);
    assert_eq!(free_handle(SQL_HANDLE_STMT, freed), SQL_SUCCESS);
    assert_eq!(
        set_attribute(freed, SQL_ATTR_ROW_BIND_TYPE, 8),
        SQL_INVALID_HANDLE
    );
    assert_eq!(
        set_pointer(freed, SQL_ATTR_ROW_BIND_OFFSET_PTR, std::ptr::null_mut()),
        SQL_INVALID_HANDLE
    );
    assert_eq!(
        get_uinteger(freed, SQL_ATTR_ROW_BIND_TYPE).0,
        SQL_INVALID_HANDLE
    );
    assert_eq!(
        get_pointer(freed, SQL_ATTR_ROW_BIND_OFFSET_PTR).0,
        SQL_INVALID_HANDLE
    );

    // A disconnected connection invalidates its live statement handles.
    assert_eq!(disconnect(dbc), SQL_SUCCESS);
    assert_eq!(
        set_attribute(stmt, SQL_ATTR_MAX_ROWS, 1),
        SQL_INVALID_HANDLE
    );
    assert_eq!(get_ulen(stmt, SQL_ATTR_MAX_ROWS).0, SQL_INVALID_HANDLE);
    assert_eq!(
        set_attribute(stmt, SQL_ATTR_ROW_BIND_TYPE, 8),
        SQL_INVALID_HANDLE
    );
    assert_eq!(
        set_pointer(stmt, SQL_ATTR_ROW_BIND_OFFSET_PTR, std::ptr::null_mut()),
        SQL_INVALID_HANDLE
    );
    assert_eq!(
        get_uinteger(stmt, SQL_ATTR_ROW_BIND_TYPE).0,
        SQL_INVALID_HANDLE
    );
    assert_eq!(
        get_pointer(stmt, SQL_ATTR_ROW_BIND_OFFSET_PTR).0,
        SQL_INVALID_HANDLE
    );

    assert_eq!(free_handle(SQL_HANDLE_STMT, stmt), SQL_INVALID_HANDLE);
    assert_eq!(free_handle(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
    assert_eq!(free_handle(SQL_HANDLE_ENV, env), SQL_SUCCESS);
}

/// `SQL_ATTR_ROW_NUMBER` reports the 1-based current row only while a row is
/// positioned. A statement with no open cursor, or a cursor before the first
/// row or past the end, is `SQL_ERROR`/`24000`.
#[test]
fn statement_row_number() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));

    let env = alloc_env();
    let dbc = alloc_connect(env);
    let mut input = b"DSN=mock;\0".to_vec();
    let mut out = [0u8; 128];
    let (connected, _) = driver_connect(dbc, &mut input, &mut out);
    assert_eq!(
        connected,
        SQL_SUCCESS,
        "connect: {}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );

    let (stmt_return, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(stmt_return, SQL_SUCCESS);

    let expect_no_row = |context: &str| {
        assert_eq!(
            get_ulen(stmt, SQL_ATTR_ROW_NUMBER).0,
            SQL_ERROR,
            "{context}"
        );
        expect_sqlstate(SQL_HANDLE_STMT, stmt, "24000", context);
    };

    // Never prepared: no cursor.
    expect_no_row("row number before any query");

    // Prepared only: SQLPrepare opens no cursor.
    let mut query = b"select customer_id from customers order by customer_id\0".to_vec();
    assert_eq!(
        prepare(stmt, Some(query.as_mut_slice()), SQL_NTS.into()),
        SQL_SUCCESS
    );
    expect_no_row("row number after prepare");

    // Executed but not fetched: the cursor is before the first row.
    assert_eq!(
        exec_direct(stmt, Some(query.as_mut_slice()), SQL_NTS.into()),
        SQL_SUCCESS
    );
    expect_no_row("row number before the first fetch");

    // A fetched row is positioned, and the number is 1-based.
    assert_eq!(fetch(stmt), SQL_SUCCESS);
    assert_eq!(get_ulen(stmt, SQL_ATTR_ROW_NUMBER), (SQL_SUCCESS, 1));
    assert_eq!(fetch(stmt), SQL_SUCCESS);
    assert_eq!(get_ulen(stmt, SQL_ATTR_ROW_NUMBER), (SQL_SUCCESS, 2));

    // Past the end: the cursor is beyond the result set.
    loop {
        match fetch(stmt) {
            SQL_SUCCESS => {}
            SQL_NO_DATA => break,
            other => panic!("fetch returned {other}"),
        }
    }
    expect_no_row("row number past the end");
    // A repeated fetch stays SQL_NO_DATA and the get stays 24000.
    assert_eq!(fetch(stmt), SQL_NO_DATA);
    expect_no_row("row number stays past the end");

    // SQLCloseCursor removes the cursor.
    assert_eq!(
        exec_direct(stmt, Some(query.as_mut_slice()), SQL_NTS.into()),
        SQL_SUCCESS
    );
    assert_eq!(fetch(stmt), SQL_SUCCESS);
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);
    expect_no_row("row number after SQLCloseCursor");

    // SQLFreeStmt(SQL_CLOSE) removes the cursor too.
    assert_eq!(
        exec_direct(stmt, Some(query.as_mut_slice()), SQL_NTS.into()),
        SQL_SUCCESS
    );
    assert_eq!(fetch(stmt), SQL_SUCCESS);
    assert_eq!(free_stmt(stmt, SQL_CLOSE), SQL_SUCCESS);
    expect_no_row("row number after SQLFreeStmt(SQL_CLOSE)");

    // A successful non-query installs no result set.
    let mut non_query = b"set nocount on\0".to_vec();
    assert_eq!(
        exec_direct(stmt, Some(non_query.as_mut_slice()), SQL_NTS.into()),
        SQL_SUCCESS
    );
    expect_no_row("row number after a non-query execute");

    // A block rowset reports its first row as the current row.
    let mut block_query = b"select customer_id from customers order by customer_id\0".to_vec();
    assert_eq!(
        exec_direct(stmt, Some(block_query.as_mut_slice()), SQL_NTS.into()),
        SQL_SUCCESS
    );
    // SAFETY: the statement is live and the array size is passed by value.
    assert_eq!(
        unsafe { SQLSetStmtAttr(stmt, SQL_ATTR_ROW_ARRAY_SIZE, 3usize as SQLPOINTER, 0) },
        SQL_SUCCESS
    );
    assert_eq!(fetch(stmt), SQL_SUCCESS);
    assert_eq!(get_ulen(stmt, SQL_ATTR_ROW_NUMBER), (SQL_SUCCESS, 1));
    assert_eq!(fetch(stmt), SQL_SUCCESS);
    assert_eq!(get_ulen(stmt, SQL_ATTR_ROW_NUMBER), (SQL_SUCCESS, 4));

    assert_eq!(free_handle(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
    assert_eq!(disconnect(dbc), SQL_SUCCESS);
    assert_eq!(free_handle(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
    assert_eq!(free_handle(SQL_HANDLE_ENV, env), SQL_SUCCESS);
}
