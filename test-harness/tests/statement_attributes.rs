// Integration-test helpers run only under `cargo test`; clippy's test
// allowances do not cover helper functions outside `#[test]`, and the DLL
// calls are raw C ABI.
#![allow(clippy::undocumented_unsafe_blocks)]
#![allow(clippy::too_many_lines)]

//! SDK conformance: `SQLSetStmtAttr`/`SQLGetStmtAttr`.
//!
//! The host answers the attributes its own machinery needs locally (ADR 0012
//! decision 2) and forwards the rest to the sidecar (decision 3). The file pins
//! the host-owned defaults and behavior, the forwarded policy through the mock,
//! and the reference's error mapping: an unknown attribute is `HY092`, an
//! unimplemented behavior is `HYC00`, an illegal value is `HY024`, and a stale
//! or disconnected statement is `SQL_INVALID_HANDLE`.

use flex_odbc::odbc::convert::types::{SQL_C_BINARY, SQL_C_LONG, SQL_C_WCHAR};
use flex_odbc_test_harness::*;

/// The ODBC 2.x bookmark values the SDK constant set does not export.
const SQL_UB_FIXED: isize = 1;
const SQL_UB_VARIABLE: isize = 2;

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

fn set_connection_attribute(dbc: SQLHDBC, attribute: SQLINTEGER, value: isize) -> SQLRETURN {
    // SAFETY: the connection handle is live and integer attributes are passed
    // by value in ValuePtr.
    unsafe { SQLSetConnectAttr(dbc, attribute, value as SQLPOINTER, 0) }
}

fn get_connection_uinteger(dbc: SQLHDBC, attribute: SQLINTEGER) -> (SQLRETURN, SQLUINTEGER) {
    let mut value: SQLUINTEGER = 0;
    let mut length: SQLINTEGER = 0;
    // SAFETY: the connection handle is live and the output buffer is a
    // SQLUINTEGER.
    let return_code = unsafe {
        SQLGetConnectAttr(
            dbc,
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

    // --- Defaults are reported ---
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
    assert_eq!(get_ulen(stmt, SQL_ATTR_USE_BOOKMARKS), (SQL_SUCCESS, 0));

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

    // --- SQL_ATTR_MAX_ROWS tracks the requested and effective limits ---
    assert_eq!(set_attribute(stmt, SQL_ATTR_MAX_ROWS, 3), SQL_SUCCESS);
    assert_eq!(get_ulen(stmt, SQL_ATTR_MAX_ROWS), (SQL_SUCCESS, 3));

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
    assert_eq!(fetch(stmt), SQL_SUCCESS);
    assert_eq!(fetch(stmt), SQL_SUCCESS);
    assert_eq!(fetch(stmt), SQL_NO_DATA);
    // The cursor ran past the end, so no row is positioned.
    assert_eq!(get_ulen(stmt, SQL_ATTR_ROW_NUMBER).0, SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "24000", "row number past the end");

    // The open cursor keeps the limit it was installed with: a set to 5 is a
    // substituted option and the get still reads back the effective 3.
    assert_eq!(
        set_attribute(stmt, SQL_ATTR_MAX_ROWS, 5),
        SQL_SUCCESS_WITH_INFO
    );
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "01S02", "open-cursor row limit");
    assert_eq!(get_ulen(stmt, SQL_ATTR_MAX_ROWS), (SQL_SUCCESS, 3));

    // The cursor-shaping attributes cannot change while the cursor is open.
    assert_eq!(
        set_attribute(stmt, SQL_ATTR_CURSOR_TYPE, SQL_CURSOR_STATIC),
        SQL_ERROR
    );
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "24000", "open cursor");

    // SQLCloseCursor restores the requested 5, and a re-execute installs and
    // reports it (five of the six customer rows).
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);
    assert_eq!(get_ulen(stmt, SQL_ATTR_MAX_ROWS), (SQL_SUCCESS, 5));
    assert_eq!(
        exec_direct(stmt, Some(text.as_mut_slice()), SQL_NTS.into()),
        SQL_SUCCESS
    );
    assert_eq!(get_ulen(stmt, SQL_ATTR_MAX_ROWS), (SQL_SUCCESS, 5));
    for row in 1..=5 {
        assert_eq!(fetch(stmt), SQL_SUCCESS, "capped fetch {row}");
    }
    assert_eq!(fetch(stmt), SQL_NO_DATA);

    // SQLFreeStmt(SQL_CLOSE) takes the same restore path.
    assert_eq!(
        set_attribute(stmt, SQL_ATTR_MAX_ROWS, 9),
        SQL_SUCCESS_WITH_INFO
    );
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "01S02", "open-cursor row limit");
    assert_eq!(get_ulen(stmt, SQL_ATTR_MAX_ROWS), (SQL_SUCCESS, 5));
    assert_eq!(free_stmt(stmt, SQL_CLOSE), SQL_SUCCESS);
    assert_eq!(get_ulen(stmt, SQL_ATTR_MAX_ROWS), (SQL_SUCCESS, 9));

    // --- a replacement execute reinstates the requested values ---
    // A second SQLExecDirect while the cursor is open replaces it as a cursor
    // close followed by a new open: the requested row limit is installed for
    // the new cursor instead of the closed cursor's effective limit, and a
    // positive keyset request re-applies its 0 substitute.
    assert_eq!(set_attribute(stmt, SQL_ATTR_MAX_ROWS, 3), SQL_SUCCESS);
    assert_eq!(
        exec_direct(stmt, Some(text.as_mut_slice()), SQL_NTS.into()),
        SQL_SUCCESS
    );
    assert_eq!(
        set_attribute(stmt, SQL_ATTR_MAX_ROWS, 5),
        SQL_SUCCESS_WITH_INFO
    );
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "01S02", "open-cursor row limit");
    assert_eq!(get_ulen(stmt, SQL_ATTR_MAX_ROWS), (SQL_SUCCESS, 3));
    assert_eq!(
        set_attribute(stmt, SQL_ATTR_KEYSET_SIZE, 7),
        SQL_SUCCESS_WITH_INFO
    );
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "01S02", "keyset substitution");
    assert_eq!(get_ulen(stmt, SQL_ATTR_KEYSET_SIZE), (SQL_SUCCESS, 0));
    assert_eq!(
        exec_direct(stmt, Some(text.as_mut_slice()), SQL_NTS.into()),
        SQL_SUCCESS
    );
    assert_eq!(get_ulen(stmt, SQL_ATTR_MAX_ROWS), (SQL_SUCCESS, 5));
    assert_eq!(get_ulen(stmt, SQL_ATTR_KEYSET_SIZE), (SQL_SUCCESS, 0));
    for row in 1..=5 {
        assert_eq!(fetch(stmt), SQL_SUCCESS, "replacement fetch {row}");
    }
    assert_eq!(fetch(stmt), SQL_NO_DATA);
    // Clear the keyset request and close the replacement cursor so the
    // keyset-size section below starts from its default state.
    assert_eq!(set_attribute(stmt, SQL_ATTR_KEYSET_SIZE, 0), SQL_SUCCESS);
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);
    assert_eq!(get_ulen(stmt, SQL_ATTR_KEYSET_SIZE), (SQL_SUCCESS, 0));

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
    assert_eq!(get_ulen(stmt, SQL_ATTR_MAX_ROWS), (SQL_SUCCESS, 1));
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);
    assert_eq!(get_ulen(stmt, SQL_ATTR_MAX_ROWS), (SQL_SUCCESS, 0));

    // --- SQL_ATTR_KEYSET_SIZE substitution and temporary restore ---
    assert_eq!(get_ulen(stmt, SQL_ATTR_KEYSET_SIZE), (SQL_SUCCESS, 0));
    assert_eq!(set_attribute(stmt, SQL_ATTR_KEYSET_SIZE, 0), SQL_SUCCESS);
    assert_eq!(get_ulen(stmt, SQL_ATTR_KEYSET_SIZE), (SQL_SUCCESS, 0));

    // A positive size is substituted with 0 and warns 01S02.
    assert_eq!(
        set_attribute(stmt, SQL_ATTR_KEYSET_SIZE, 5),
        SQL_SUCCESS_WITH_INFO
    );
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "01S02", "keyset substitution");
    assert_eq!(get_ulen(stmt, SQL_ATTR_KEYSET_SIZE), (SQL_SUCCESS, 0));

    // The substitute is in effect while the cursor is open.
    assert_eq!(
        exec_direct(stmt, Some(text.as_mut_slice()), SQL_NTS.into()),
        SQL_SUCCESS
    );
    assert_eq!(get_ulen(stmt, SQL_ATTR_KEYSET_SIZE), (SQL_SUCCESS, 0));
    // SQLCloseCursor restores the requested value.
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);
    assert_eq!(get_ulen(stmt, SQL_ATTR_KEYSET_SIZE), (SQL_SUCCESS, 5));

    // A re-execute re-applies the 0 substitute for its cursor.
    assert_eq!(
        exec_direct(stmt, Some(text.as_mut_slice()), SQL_NTS.into()),
        SQL_SUCCESS
    );
    assert_eq!(get_ulen(stmt, SQL_ATTR_KEYSET_SIZE), (SQL_SUCCESS, 0));

    // A negative value is HY024 and leaves the stored value unchanged.
    assert_eq!(set_attribute(stmt, SQL_ATTR_KEYSET_SIZE, -1), SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY024", "negative keyset size");
    assert_eq!(get_ulen(stmt, SQL_ATTR_KEYSET_SIZE), (SQL_SUCCESS, 0));

    // SQLFreeStmt(SQL_CLOSE) restores the request too.
    assert_eq!(free_stmt(stmt, SQL_CLOSE), SQL_SUCCESS);
    assert_eq!(get_ulen(stmt, SQL_ATTR_KEYSET_SIZE), (SQL_SUCCESS, 5));
    // Zero is applied and stored.
    assert_eq!(set_attribute(stmt, SQL_ATTR_KEYSET_SIZE, 0), SQL_SUCCESS);
    assert_eq!(get_ulen(stmt, SQL_ATTR_KEYSET_SIZE), (SQL_SUCCESS, 0));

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
    // Values in `1..=65535` are honored, not substituted.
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

    // --- SQL_ATTR_CONCURRENCY substitution and temporary restore ---
    // Every updatable concurrency is a temporary 01S02 substitute: it reads
    // back read-only until the cursor closes.
    let (concurrency_return, concurrency_stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(concurrency_return, SQL_SUCCESS);
    for requested in [SQL_CONCUR_VALUES, SQL_CONCUR_ROWVER, SQL_CONCUR_LOCK] {
        assert_eq!(
            set_attribute(concurrency_stmt, SQL_ATTR_CONCURRENCY, requested),
            SQL_SUCCESS_WITH_INFO
        );
        expect_sqlstate(
            SQL_HANDLE_STMT,
            concurrency_stmt,
            "01S02",
            "concurrency substitution",
        );
        assert_eq!(
            get_uinteger(concurrency_stmt, SQL_ATTR_CONCURRENCY),
            (SQL_SUCCESS, SQL_CONCUR_READ_ONLY as SQLUINTEGER)
        );
    }
    // Read-only is accepted with no diagnostic and reads back unchanged.
    assert_eq!(
        set_attribute(concurrency_stmt, SQL_ATTR_CONCURRENCY, SQL_CONCUR_READ_ONLY),
        SQL_SUCCESS
    );
    assert_eq!(
        get_diag_rec(SQL_HANDLE_STMT, concurrency_stmt, 1),
        (SQL_NO_DATA, None)
    );
    assert_eq!(
        get_uinteger(concurrency_stmt, SQL_ATTR_CONCURRENCY),
        (SQL_SUCCESS, SQL_CONCUR_READ_ONLY as SQLUINTEGER)
    );

    // SQLCloseCursor restores the requested value after the cursor closes.
    assert_eq!(
        set_attribute(concurrency_stmt, SQL_ATTR_CONCURRENCY, SQL_CONCUR_ROWVER),
        SQL_SUCCESS_WITH_INFO
    );
    let mut concurrency_text = b"select customer_id from customers order by customer_id\0".to_vec();
    assert_eq!(
        exec_direct(
            concurrency_stmt,
            Some(concurrency_text.as_mut_slice()),
            SQL_NTS.into(),
        ),
        SQL_SUCCESS
    );
    // The open cursor keeps the substitute and cannot be changed.
    assert_eq!(
        get_uinteger(concurrency_stmt, SQL_ATTR_CONCURRENCY),
        (SQL_SUCCESS, SQL_CONCUR_READ_ONLY as SQLUINTEGER)
    );
    assert_eq!(
        set_attribute(concurrency_stmt, SQL_ATTR_CONCURRENCY, SQL_CONCUR_READ_ONLY),
        SQL_ERROR
    );
    expect_sqlstate(SQL_HANDLE_STMT, concurrency_stmt, "24000", "open cursor");
    assert_eq!(close_cursor(concurrency_stmt), SQL_SUCCESS);
    assert_eq!(
        get_uinteger(concurrency_stmt, SQL_ATTR_CONCURRENCY),
        (SQL_SUCCESS, SQL_CONCUR_ROWVER as SQLUINTEGER)
    );
    // Opening the next cursor re-applies the substitute for its lifetime.
    assert_eq!(
        exec_direct(
            concurrency_stmt,
            Some(concurrency_text.as_mut_slice()),
            SQL_NTS.into(),
        ),
        SQL_SUCCESS
    );
    assert_eq!(
        get_uinteger(concurrency_stmt, SQL_ATTR_CONCURRENCY),
        (SQL_SUCCESS, SQL_CONCUR_READ_ONLY as SQLUINTEGER)
    );
    assert_eq!(close_cursor(concurrency_stmt), SQL_SUCCESS);
    assert_eq!(
        get_uinteger(concurrency_stmt, SQL_ATTR_CONCURRENCY),
        (SQL_SUCCESS, SQL_CONCUR_ROWVER as SQLUINTEGER)
    );

    // SQLFreeStmt(SQL_CLOSE) restores it too.
    assert_eq!(
        set_attribute(concurrency_stmt, SQL_ATTR_CONCURRENCY, SQL_CONCUR_LOCK),
        SQL_SUCCESS_WITH_INFO
    );
    expect_sqlstate(
        SQL_HANDLE_STMT,
        concurrency_stmt,
        "01S02",
        "concurrency substitution",
    );
    assert_eq!(
        exec_direct(
            concurrency_stmt,
            Some(concurrency_text.as_mut_slice()),
            SQL_NTS.into(),
        ),
        SQL_SUCCESS
    );
    assert_eq!(free_stmt(concurrency_stmt, SQL_CLOSE), SQL_SUCCESS);
    assert_eq!(
        get_uinteger(concurrency_stmt, SQL_ATTR_CONCURRENCY),
        (SQL_SUCCESS, SQL_CONCUR_LOCK as SQLUINTEGER)
    );
    assert_eq!(free_handle(SQL_HANDLE_STMT, concurrency_stmt), SQL_SUCCESS);

    // Bookmarks on is capability-gated by the host (ADR 0010 decision 12) and
    // round-trips once the sidecar advertises the capability.
    assert_eq!(
        set_attribute(stmt, SQL_ATTR_USE_BOOKMARKS, SQL_UB_ON),
        SQL_SUCCESS
    );
    assert_eq!(
        get_ulen(stmt, SQL_ATTR_USE_BOOKMARKS),
        (SQL_SUCCESS, SQL_UB_ON as SQLULEN)
    );

    assert_eq!(get_uinteger(stmt, SQL_ATTR_METADATA_ID), (SQL_SUCCESS, 0));
    assert_eq!(set_attribute(stmt, SQL_ATTR_METADATA_ID, 1), SQL_SUCCESS);
    assert_eq!(get_uinteger(stmt, SQL_ATTR_METADATA_ID), (SQL_SUCCESS, 1));
    assert_eq!(set_attribute(stmt, SQL_ATTR_METADATA_ID, 0), SQL_SUCCESS);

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
    assert_eq!(
        set_attribute(stmt, SQL_ATTR_CONCURRENCY, SQL_CONCUR_READ_ONLY),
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

/// The forwarded statement attributes are answered by the sidecar policy
/// (ADR 0012 decision 3).
#[test]
fn statement_attributes_forwarded() {
    let sidecar = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect_dbc(dbc);
    let stmt = new_statement(dbc);

    // NOSCAN round-trips through the sidecar.
    assert_eq!(
        set_attribute(stmt, SQL_ATTR_NOSCAN, SQL_NOSCAN_OFF),
        SQL_SUCCESS
    );
    assert_eq!(get_uinteger(stmt, SQL_ATTR_NOSCAN), (SQL_SUCCESS, 0));
    assert_eq!(
        set_attribute(stmt, SQL_ATTR_NOSCAN, SQL_NOSCAN_ON),
        SQL_SUCCESS
    );
    assert_eq!(get_uinteger(stmt, SQL_ATTR_NOSCAN), (SQL_SUCCESS, 1));

    // USE_BOOKMARKS is host-owned and capability-gated.
    assert_eq!(
        set_attribute(stmt, SQL_ATTR_USE_BOOKMARKS, SQL_UB_ON),
        SQL_SUCCESS
    );
    assert_eq!(get_ulen(stmt, SQL_ATTR_USE_BOOKMARKS), (SQL_SUCCESS, 1));
    assert_eq!(
        set_attribute(stmt, SQL_ATTR_USE_BOOKMARKS, SQL_UB_OFF),
        SQL_SUCCESS
    );
    assert_eq!(get_ulen(stmt, SQL_ATTR_USE_BOOKMARKS), (SQL_SUCCESS, 0));

    // ENABLE_AUTO_IPD stores 0 and rejects 1.
    assert_eq!(set_attribute(stmt, SQL_ATTR_ENABLE_AUTO_IPD, 1), SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HYC00", "automatic IPD on");
    assert_eq!(
        set_attribute(stmt, SQL_ATTR_ENABLE_AUTO_IPD, 0),
        SQL_SUCCESS
    );
    assert_eq!(
        get_uinteger(stmt, SQL_ATTR_ENABLE_AUTO_IPD),
        (SQL_SUCCESS, 0)
    );

    // METADATA_ID is a forwarded attribute: default 0, 0/1 round-trip,
    // HY024 on any other value without changing the stored value, and a
    // 4-byte (SQLUINTEGER) output at the statement scope.
    assert_eq!(get_uinteger(stmt, SQL_ATTR_METADATA_ID), (SQL_SUCCESS, 0));
    let set_before = report_count(&sidecar.reported(), "request set_attribute");
    let get_before = report_count(&sidecar.reported(), "request get_attribute");
    assert_eq!(set_attribute(stmt, SQL_ATTR_METADATA_ID, 1), SQL_SUCCESS);
    assert_eq!(
        report_count(&sidecar.reported(), "request set_attribute"),
        set_before + 1
    );
    assert_eq!(get_uinteger(stmt, SQL_ATTR_METADATA_ID), (SQL_SUCCESS, 1));
    assert_eq!(
        report_count(&sidecar.reported(), "request get_attribute"),
        get_before + 1
    );
    assert_eq!(set_attribute(stmt, SQL_ATTR_METADATA_ID, 0), SQL_SUCCESS);
    assert_eq!(get_uinteger(stmt, SQL_ATTR_METADATA_ID), (SQL_SUCCESS, 0));
    for invalid in [2, -1] {
        assert_eq!(
            set_attribute(stmt, SQL_ATTR_METADATA_ID, invalid),
            SQL_ERROR,
            "metadata id value {invalid}"
        );
        expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY024", "invalid metadata id value");
        assert_eq!(get_uinteger(stmt, SQL_ATTR_METADATA_ID), (SQL_SUCCESS, 0));
    }
    assert_eq!(set_attribute(stmt, SQL_ATTR_METADATA_ID, 1), SQL_SUCCESS);
    let mut width = [0xAAu8; 8];
    let mut width_length: SQLINTEGER = 0;
    // SAFETY: the statement handle is live and the buffer is 8 writable bytes;
    // METADATA_ID writes only the lower 4 bytes.
    let width_code = unsafe {
        SQLGetStmtAttr(
            stmt,
            SQL_ATTR_METADATA_ID,
            width.as_mut_ptr().cast(),
            width.len() as SQLINTEGER,
            &mut width_length,
        )
    };
    assert_eq!(width_code, SQL_SUCCESS);
    assert_eq!(
        u32::from_ne_bytes(width[..4].try_into().expect("four bytes")),
        1
    );
    assert_eq!(&width[4..], &[0xAA; 4]);

    // The unimplemented attribute rejects both set and get.
    let attribute = SQL_ATTR_SIMULATE_CURSOR;
    assert_eq!(
        set_attribute(stmt, attribute, 0),
        SQL_ERROR,
        "set {attribute}"
    );
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HYC00", "unsupported attribute");
    assert_eq!(
        get_uinteger(stmt, attribute).0,
        SQL_ERROR,
        "get {attribute}"
    );
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HYC00", "unsupported attribute get");

    // FETCH_BOOKMARK_PTR is host-owned (ADR 0010 decision 12): always
    // settable and read back as the raw pointer value.
    assert_eq!(
        set_attribute(stmt, SQL_ATTR_FETCH_BOOKMARK_PTR, 1234),
        SQL_SUCCESS
    );
    assert_eq!(
        get_ulen(stmt, SQL_ATTR_FETCH_BOOKMARK_PTR),
        (SQL_SUCCESS, 1234)
    );

    // The six parameter-array attributes are host-owned (ADR 0029 decision 1), and
    // `SQL_ATTR_ROW_OPERATION_PTR` is host-owned in the effective ARD header
    // `SQL_DESC_ARRAY_STATUS_PTR` (ADR 0040 decision 5): set/get round-trip including
    // null with no sidecar frame.
    assert_eq!(set_attribute(stmt, SQL_ATTR_PARAMSET_SIZE, 3), SQL_SUCCESS);
    assert_eq!(get_ulen(stmt, SQL_ATTR_PARAMSET_SIZE), (SQL_SUCCESS, 3));
    assert_eq!(
        set_attribute(stmt, SQL_ATTR_PARAM_BIND_TYPE, 16),
        SQL_SUCCESS
    );
    assert_eq!(get_ulen(stmt, SQL_ATTR_PARAM_BIND_TYPE), (SQL_SUCCESS, 16));
    for attribute in [
        SQL_ATTR_PARAM_BIND_OFFSET_PTR,
        SQL_ATTR_PARAM_OPERATION_PTR,
        SQL_ATTR_PARAM_STATUS_PTR,
        SQL_ATTR_PARAMS_PROCESSED_PTR,
        SQL_ATTR_ROW_OPERATION_PTR,
    ] {
        assert_eq!(
            set_pointer(stmt, attribute, 0x1234 as SQLPOINTER),
            SQL_SUCCESS,
            "set {attribute}"
        );
        assert_eq!(
            get_pointer(stmt, attribute),
            (SQL_SUCCESS, 0x1234 as SQLPOINTER),
            "get {attribute}"
        );
    }
    assert_eq!(
        set_pointer(stmt, SQL_ATTR_ROW_OPERATION_PTR, std::ptr::null_mut()),
        SQL_SUCCESS
    );
    assert_eq!(
        get_pointer(stmt, SQL_ATTR_ROW_OPERATION_PTR),
        (SQL_SUCCESS, std::ptr::null_mut())
    );
    // The ARD header SQL_DESC_ARRAY_STATUS_PTR shares the same store.
    let ard = descriptor_handle(stmt, SQL_ATTR_APP_ROW_DESC);
    assert_eq!(
        set_desc_pointer_value(
            ard,
            0,
            SQL_DESC_ARRAY_STATUS_PTR as SQLSMALLINT,
            0x2468 as SQLPOINTER
        ),
        SQL_SUCCESS
    );
    assert_eq!(
        get_pointer(stmt, SQL_ATTR_ROW_OPERATION_PTR),
        (SQL_SUCCESS, 0x2468 as SQLPOINTER)
    );
    assert_eq!(
        set_pointer(stmt, SQL_ATTR_ROW_OPERATION_PTR, 0x1357 as SQLPOINTER),
        SQL_SUCCESS
    );
    assert_eq!(
        get_desc_pointer_value(ard, 0, SQL_DESC_ARRAY_STATUS_PTR as SQLSMALLINT),
        (SQL_SUCCESS, 0x1357 as SQLPOINTER)
    );

    // An out-of-set value is HY024 on set.
    for (attribute, value) in [
        (SQL_ATTR_NOSCAN, 2),
        (SQL_ATTR_USE_BOOKMARKS, 99),
        (SQL_ATTR_ENABLE_AUTO_IPD, 2),
    ] {
        assert_eq!(
            set_attribute(stmt, attribute, value),
            SQL_ERROR,
            "{attribute}"
        );
        expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY024", "invalid discrete value");
    }

    // An unknown identifier is HY092 on both.
    assert_eq!(set_attribute(stmt, 9999, 0), SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY092", "unknown attribute");
    assert_eq!(get_uinteger(stmt, 9999).0, SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY092", "unknown attribute get");

    assert_eq!(free_handle(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
    assert_eq!(disconnect(dbc), SQL_SUCCESS);
    assert_eq!(free_handle(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
    assert_eq!(free_handle(SQL_HANDLE_ENV, env), SQL_SUCCESS);
}

/// `SQL_ATTR_MAX_LENGTH` is host-owned: round-trip width, the pre-conversion
/// source-byte cap on `SQLGetData`, continuations, target changes, rows, bind
/// targets, and the unaffected families.
#[test]
fn statement_attributes_max_length() {
    let sidecar = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect_dbc(dbc);
    let stmt = new_statement(dbc);

    // Default 0, any-value round-trip at SQLULEN width, connection scope HY092.
    assert_eq!(get_ulen(stmt, SQL_ATTR_MAX_LENGTH), (SQL_SUCCESS, 0));
    assert_eq!(
        set_attribute(stmt, SQL_ATTR_MAX_LENGTH, 5_000_000_000),
        SQL_SUCCESS
    );
    assert_eq!(
        get_ulen(stmt, SQL_ATTR_MAX_LENGTH),
        (SQL_SUCCESS, 5_000_000_000)
    );
    let mut width = [0xAAu8; 8];
    let mut width_length: SQLINTEGER = 0;
    // SAFETY: the statement handle is live and the buffer is 8 writable bytes.
    let width_code = unsafe {
        SQLGetStmtAttr(
            stmt,
            SQL_ATTR_MAX_LENGTH,
            width.as_mut_ptr().cast(),
            width.len() as SQLINTEGER,
            &mut width_length,
        )
    };
    assert_eq!(width_code, SQL_SUCCESS);
    assert_eq!(u64::from_ne_bytes(width), 5_000_000_000u64);
    assert_eq!(
        set_connection_attribute(dbc, SQL_ATTR_MAX_LENGTH, 3),
        SQL_ERROR
    );
    expect_sqlstate(SQL_HANDLE_DBC, dbc, "HY092", "max length connection set");
    assert_eq!(
        get_connection_uinteger(dbc, SQL_ATTR_MAX_LENGTH).0,
        SQL_ERROR
    );
    expect_sqlstate(SQL_HANDLE_DBC, dbc, "HY092", "max length connection get");

    let set_before = report_count(&sidecar.reported(), "request set_attribute");
    let get_before = report_count(&sidecar.reported(), "request get_attribute");
    assert_eq!(set_attribute(stmt, SQL_ATTR_MAX_LENGTH, 3), SQL_SUCCESS);
    assert_eq!(get_ulen(stmt, SQL_ATTR_MAX_LENGTH), (SQL_SUCCESS, 3));
    assert_eq!(
        report_count(&sidecar.reported(), "request set_attribute"),
        set_before
    );
    assert_eq!(
        report_count(&sidecar.reported(), "request get_attribute"),
        get_before
    );

    const NAME_QUERY: &[u8] = b"select name from customers order by customer_id\0";
    let exec_query = |stmt: SQLHSTMT, query: &[u8]| {
        let mut text = query.to_vec();
        assert_eq!(
            exec_direct(stmt, Some(text.as_mut_slice()), NTS),
            SQL_SUCCESS,
            "execute: {}",
            diagnostics(SQL_HANDLE_STMT, stmt)
        );
    };

    // A cursor-open set succeeds without a substitution; the value persists
    // across cursor close and SQL_UNBIND and applies to the next result.
    exec_query(stmt, NAME_QUERY);
    assert_eq!(fetch(stmt), SQL_SUCCESS);
    assert_eq!(
        set_attribute(stmt, SQL_ATTR_MAX_LENGTH, 3),
        SQL_SUCCESS,
        "a cursor-open set is not a substituted option"
    );
    assert_eq!(get_ulen(stmt, SQL_ATTR_MAX_LENGTH), (SQL_SUCCESS, 3));
    let (code, indicator, bytes) = get_data_bytes(stmt, 1, SQL_C_CHAR, 32);
    assert_eq!((code, indicator), (SQL_SUCCESS, 3));
    assert_eq!(&bytes[..4], b"Ali\0");
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);
    assert_eq!(free_stmt(stmt, SQL_UNBIND), SQL_SUCCESS);
    assert_eq!(get_ulen(stmt, SQL_ATTR_MAX_LENGTH), (SQL_SUCCESS, 3));

    // C_WCHAR target on a character source: truncation happens in source
    // UTF-8 bytes before conversion; the indicator is the attribute value.
    exec_query(stmt, NAME_QUERY);
    assert_eq!(fetch(stmt), SQL_SUCCESS);
    let (code, indicator, bytes) = get_data_bytes(stmt, 1, SQL_C_WCHAR, 32);
    assert_eq!((code, indicator), (SQL_SUCCESS, 3));
    let units: Vec<u16> = bytes[..6]
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| u16::from_le_bytes(*pair))
        .collect();
    assert_eq!(String::from_utf16_lossy(&units), "Ali");
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);

    // C_BINARY target on a character source gets the truncated source value's
    // canonical UTF-16LE image (the column is SQL_WVARCHAR).
    exec_query(stmt, NAME_QUERY);
    assert_eq!(fetch(stmt), SQL_SUCCESS);
    let (code, indicator, bytes) = get_data_bytes(stmt, 1, SQL_C_BINARY, 16);
    assert_eq!((code, indicator), (SQL_SUCCESS, 3));
    assert_eq!(&bytes[..6], &[b'A', 0, b'l', 0, b'i', 0]);
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);

    // Continuation uses the cached truncated value; a later attribute change
    // must not re-truncate it. The continuation indicator is the remaining length.
    exec_query(stmt, NAME_QUERY);
    assert_eq!(fetch(stmt), SQL_SUCCESS);
    let (code, indicator, bytes) = get_data_bytes(stmt, 1, SQL_C_CHAR, 2);
    assert_eq!((code, indicator), (SQL_SUCCESS_WITH_INFO, 3));
    assert_eq!(&bytes[..2], b"A\0");
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "01004", "partial max length");
    assert_eq!(set_attribute(stmt, SQL_ATTR_MAX_LENGTH, 1), SQL_SUCCESS);
    let (code, indicator, bytes) = get_data_bytes(stmt, 1, SQL_C_CHAR, 16);
    assert_eq!((code, indicator), (SQL_SUCCESS, 2));
    assert_eq!(&bytes[..3], b"li\0");
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);

    // A target change keeps the first call's cap and does not re-truncate with
    // the changed attribute.
    assert_eq!(set_attribute(stmt, SQL_ATTR_MAX_LENGTH, 3), SQL_SUCCESS);
    exec_query(stmt, NAME_QUERY);
    assert_eq!(fetch(stmt), SQL_SUCCESS);
    let (code, indicator, bytes) = get_data_bytes(stmt, 1, SQL_C_CHAR, 2);
    assert_eq!((code, indicator), (SQL_SUCCESS_WITH_INFO, 3));
    assert_eq!(&bytes[..2], b"A\0");
    expect_sqlstate(
        SQL_HANDLE_STMT,
        stmt,
        "01004",
        "partial before target change",
    );
    assert_eq!(set_attribute(stmt, SQL_ATTR_MAX_LENGTH, 1), SQL_SUCCESS);
    let (code, indicator, bytes) = get_data_bytes(stmt, 1, SQL_C_WCHAR, 32);
    assert_eq!((code, indicator), (SQL_SUCCESS, 3));
    let units: Vec<u16> = bytes[..6]
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| u16::from_le_bytes(*pair))
        .collect();
    assert_eq!(String::from_utf16_lossy(&units), "Ali");
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);

    // A new row resets the read and reads the current attribute; each row is
    // truncated independently.
    assert_eq!(set_attribute(stmt, SQL_ATTR_MAX_LENGTH, 2), SQL_SUCCESS);
    exec_query(stmt, NAME_QUERY);
    assert_eq!(fetch(stmt), SQL_SUCCESS);
    let (code, indicator, bytes) = get_data_bytes(stmt, 1, SQL_C_CHAR, 32);
    assert_eq!((code, indicator), (SQL_SUCCESS, 2));
    assert_eq!(&bytes[..3], b"Al\0");
    assert_eq!(set_attribute(stmt, SQL_ATTR_MAX_LENGTH, 3), SQL_SUCCESS);
    assert_eq!(fetch(stmt), SQL_SUCCESS);
    let (code, indicator, bytes) = get_data_bytes(stmt, 1, SQL_C_CHAR, 32);
    assert_eq!((code, indicator), (SQL_SUCCESS, 3));
    assert_eq!(&bytes[..4], b"Bob\0");
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);

    // Both a max-length cut and a too-small buffer warn 01004 with the
    // attribute indicator; no cut warns with the normal converted length.
    assert_eq!(set_attribute(stmt, SQL_ATTR_MAX_LENGTH, 3), SQL_SUCCESS);
    exec_query(stmt, NAME_QUERY);
    assert_eq!(fetch(stmt), SQL_SUCCESS);
    let (code, indicator, bytes) = get_data_bytes(stmt, 1, SQL_C_CHAR, 2);
    assert_eq!((code, indicator), (SQL_SUCCESS_WITH_INFO, 3));
    assert_eq!(&bytes[..2], b"A\0");
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "01004", "max cut and small buffer");
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);
    assert_eq!(set_attribute(stmt, SQL_ATTR_MAX_LENGTH, 5), SQL_SUCCESS);
    exec_query(stmt, NAME_QUERY);
    assert_eq!(fetch(stmt), SQL_SUCCESS);
    let (code, indicator, bytes) = get_data_bytes(stmt, 1, SQL_C_CHAR, 2);
    assert_eq!((code, indicator), (SQL_SUCCESS_WITH_INFO, 5));
    assert_eq!(&bytes[..2], b"A\0");
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "01004", "small buffer only");
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);

    // 0 is unlimited.
    assert_eq!(set_attribute(stmt, SQL_ATTR_MAX_LENGTH, 0), SQL_SUCCESS);
    exec_query(stmt, NAME_QUERY);
    assert_eq!(fetch(stmt), SQL_SUCCESS);
    let (code, indicator, bytes) = get_data_bytes(stmt, 1, SQL_C_CHAR, 32);
    assert_eq!((code, indicator), (SQL_SUCCESS, 5));
    assert_eq!(&bytes[..6], b"Alice\0");
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);

    // UTF-8 boundary: truncation keeps the longest valid prefix within N bytes.
    const EMOJI_QUERY: &str = "select 'ab😀cd' as pair_text";
    let wide: Vec<u16> = EMOJI_QUERY.encode_utf16().collect();
    assert_eq!(set_attribute(stmt, SQL_ATTR_MAX_LENGTH, 5), SQL_SUCCESS);
    assert_eq!(
        exec_direct_w(stmt, &wide, NTS),
        SQL_SUCCESS,
        "execute emoji query: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(fetch(stmt), SQL_SUCCESS);
    let (code, indicator, bytes) = get_data_bytes(stmt, 1, SQL_C_WCHAR, 32);
    assert_eq!((code, indicator), (SQL_SUCCESS, 5));
    let units: Vec<u16> = bytes[..4]
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| u16::from_le_bytes(*pair))
        .collect();
    assert_eq!(String::from_utf16_lossy(&units), "ab");
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);
    assert_eq!(set_attribute(stmt, SQL_ATTR_MAX_LENGTH, 6), SQL_SUCCESS);
    assert_eq!(exec_direct_w(stmt, &wide, NTS), SQL_SUCCESS);
    assert_eq!(fetch(stmt), SQL_SUCCESS);
    let (code, indicator, bytes) = get_data_bytes(stmt, 1, SQL_C_WCHAR, 32);
    assert_eq!((code, indicator), (SQL_SUCCESS, 6));
    let units: Vec<u16> = bytes[..8]
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| u16::from_le_bytes(*pair))
        .collect();
    assert_eq!(String::from_utf16_lossy(&units), "ab😀");
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);

    // Binary source: first N raw bytes; short source unaffected.
    const BINARY_QUERY: &[u8] = b"select cast(0x0001ff as varbinary(3)) as bin_value\0";
    assert_eq!(set_attribute(stmt, SQL_ATTR_MAX_LENGTH, 2), SQL_SUCCESS);
    exec_query(stmt, BINARY_QUERY);
    assert_eq!(fetch(stmt), SQL_SUCCESS);
    let (code, indicator, bytes) = get_data_bytes(stmt, 1, SQL_C_BINARY, 16);
    assert_eq!((code, indicator), (SQL_SUCCESS, 2));
    assert_eq!(&bytes[..2], &[0x00, 0x01]);
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);
    assert_eq!(set_attribute(stmt, SQL_ATTR_MAX_LENGTH, 5), SQL_SUCCESS);
    exec_query(stmt, BINARY_QUERY);
    assert_eq!(fetch(stmt), SQL_SUCCESS);
    let (code, indicator, bytes) = get_data_bytes(stmt, 1, SQL_C_BINARY, 16);
    assert_eq!((code, indicator), (SQL_SUCCESS, 3));
    assert_eq!(&bytes[..3], &[0x00, 0x01, 0xff]);
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);

    // Numeric and date sources are unaffected by a tiny cap.
    assert_eq!(set_attribute(stmt, SQL_ATTR_MAX_LENGTH, 2), SQL_SUCCESS);
    const DECIMAL_QUERY: &[u8] = b"select credit_limit from customers order by customer_id\0";
    exec_query(stmt, DECIMAL_QUERY);
    assert_eq!(fetch(stmt), SQL_SUCCESS);
    let (code, indicator, bytes) = get_data_bytes(stmt, 1, SQL_C_CHAR, 32);
    assert_eq!((code, indicator), (SQL_SUCCESS, 7));
    assert_eq!(&bytes[..7], b"5000.00");
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);
    const DATE_QUERY: &[u8] = b"select created_at from customers order by customer_id\0";
    exec_query(stmt, DATE_QUERY);
    assert_eq!(fetch(stmt), SQL_SUCCESS);
    let (code, indicator, bytes) = get_data_bytes(stmt, 1, SQL_C_CHAR, 64);
    assert_eq!(code, SQL_SUCCESS);
    assert!(indicator > 2, "the timestamp is not capped: {indicator}");
    assert!(bytes.starts_with(b"2023-01-15"), "{:?}", &bytes[..10]);
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);

    // SQLBindCol / SQLFetch applies the cap per row, indicator-only bindings
    // report the truncated length, a too-small bound buffer warns 01004, and a
    // fixed C target ignores BufferLength and the cap.
    assert_eq!(set_attribute(stmt, SQL_ATTR_MAX_LENGTH, 3), SQL_SUCCESS);
    let mut buffer = [0xAAu8; 16];
    let mut indicator: SQLLEN = 0;
    assert_eq!(
        unsafe {
            SQLBindCol(
                stmt,
                1,
                SQL_C_CHAR,
                buffer.as_mut_ptr().cast(),
                buffer.len() as SQLLEN,
                &mut indicator,
            )
        },
        SQL_SUCCESS
    );
    exec_query(stmt, NAME_QUERY);
    assert_eq!(fetch(stmt), SQL_SUCCESS);
    assert_eq!(indicator, 3);
    assert_eq!(&buffer[..4], b"Ali\0");
    assert_eq!(fetch(stmt), SQL_SUCCESS);
    assert_eq!(indicator, 3);
    assert_eq!(&buffer[..4], b"Bob\0");
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);

    let mut small = [0xAAu8; 2];
    let mut small_indicator: SQLLEN = 0;
    assert_eq!(set_attribute(stmt, SQL_ATTR_MAX_LENGTH, 4), SQL_SUCCESS);
    assert_eq!(
        unsafe {
            SQLBindCol(
                stmt,
                1,
                SQL_C_CHAR,
                small.as_mut_ptr().cast(),
                small.len() as SQLLEN,
                &mut small_indicator,
            )
        },
        SQL_SUCCESS
    );
    exec_query(stmt, NAME_QUERY);
    assert_eq!(fetch(stmt), SQL_SUCCESS_WITH_INFO);
    assert_eq!(small_indicator, 4);
    assert_eq!(&small, b"A\0");
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "01004", "bound small buffer");
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);

    let mut indicator_only: SQLLEN = 0;
    assert_eq!(set_attribute(stmt, SQL_ATTR_MAX_LENGTH, 3), SQL_SUCCESS);
    assert_eq!(
        unsafe {
            SQLBindCol(
                stmt,
                1,
                SQL_C_CHAR,
                std::ptr::null_mut(),
                16,
                &mut indicator_only,
            )
        },
        SQL_SUCCESS
    );
    exec_query(stmt, NAME_QUERY);
    assert_eq!(fetch(stmt), SQL_SUCCESS);
    assert_eq!(indicator_only, 3);
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);

    let mut fixed: i32 = 0;
    let mut fixed_indicator: SQLLEN = 0;
    assert_eq!(set_attribute(stmt, SQL_ATTR_MAX_LENGTH, 1), SQL_SUCCESS);
    const ID_QUERY: &[u8] = b"select customer_id from customers order by customer_id\0";
    assert_eq!(
        unsafe {
            SQLBindCol(
                stmt,
                1,
                SQL_C_LONG,
                std::ptr::addr_of_mut!(fixed).cast(),
                1,
                &mut fixed_indicator,
            )
        },
        SQL_SUCCESS
    );
    exec_query(stmt, ID_QUERY);
    assert_eq!(fetch(stmt), SQL_SUCCESS);
    assert_eq!(fixed, 1);
    assert_eq!(fixed_indicator, 4);
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);

    // SQLFetchScroll also truncates each row.
    assert_eq!(set_attribute(stmt, SQL_ATTR_MAX_LENGTH, 3), SQL_SUCCESS);
    let mut scroll = [0xAAu8; 16];
    let mut scroll_indicator: SQLLEN = 0;
    assert_eq!(
        unsafe {
            SQLBindCol(
                stmt,
                1,
                SQL_C_CHAR,
                scroll.as_mut_ptr().cast(),
                scroll.len() as SQLLEN,
                &mut scroll_indicator,
            )
        },
        SQL_SUCCESS
    );
    exec_query(stmt, NAME_QUERY);
    assert_eq!(fetch_scroll(stmt, SQL_FETCH_NEXT, 0), SQL_SUCCESS);
    assert_eq!(scroll_indicator, 3);
    assert_eq!(&scroll[..4], b"Ali\0");

    free_statement_connection(env, dbc, stmt);
}

/// `SQL_ATTR_ASYNC_ENABLE` is host-owned at statement and connection scope:
/// OFF/ON only, 4-byte output, effective inheritance and override, and no
/// sidecar frame.
#[test]
fn statement_attributes_async_enable() {
    let sidecar = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect_dbc(dbc);
    let stmt = new_statement(dbc);
    let other = new_statement(dbc);

    assert_eq!(
        get_uinteger(stmt, SQL_ATTR_ASYNC_ENABLE),
        (SQL_SUCCESS, SQL_ASYNC_ENABLE_OFF as SQLUINTEGER)
    );
    assert_eq!(
        get_connection_uinteger(dbc, SQL_ATTR_ASYNC_ENABLE),
        (SQL_SUCCESS, SQL_ASYNC_ENABLE_OFF as SQLUINTEGER)
    );
    let set_before = report_count(&sidecar.reported(), "request set_attribute");
    let get_before = report_count(&sidecar.reported(), "request get_attribute");

    // Statement override inherits from the connection and overrides both ways.
    assert_eq!(
        set_attribute(stmt, SQL_ATTR_ASYNC_ENABLE, SQL_ASYNC_ENABLE_ON),
        SQL_SUCCESS
    );
    assert_eq!(
        get_uinteger(stmt, SQL_ATTR_ASYNC_ENABLE),
        (SQL_SUCCESS, SQL_ASYNC_ENABLE_ON as SQLUINTEGER)
    );
    assert_eq!(
        get_uinteger(other, SQL_ATTR_ASYNC_ENABLE),
        (SQL_SUCCESS, SQL_ASYNC_ENABLE_OFF as SQLUINTEGER)
    );
    assert_eq!(
        set_connection_attribute(dbc, SQL_ATTR_ASYNC_ENABLE, SQL_ASYNC_ENABLE_ON),
        SQL_SUCCESS
    );
    assert_eq!(
        get_connection_uinteger(dbc, SQL_ATTR_ASYNC_ENABLE),
        (SQL_SUCCESS, SQL_ASYNC_ENABLE_ON as SQLUINTEGER)
    );
    assert_eq!(
        get_uinteger(other, SQL_ATTR_ASYNC_ENABLE),
        (SQL_SUCCESS, SQL_ASYNC_ENABLE_ON as SQLUINTEGER)
    );
    assert_eq!(
        set_attribute(stmt, SQL_ATTR_ASYNC_ENABLE, SQL_ASYNC_ENABLE_OFF),
        SQL_SUCCESS
    );
    assert_eq!(
        get_uinteger(stmt, SQL_ATTR_ASYNC_ENABLE),
        (SQL_SUCCESS, SQL_ASYNC_ENABLE_OFF as SQLUINTEGER)
    );
    assert_eq!(
        set_connection_attribute(dbc, SQL_ATTR_ASYNC_ENABLE, SQL_ASYNC_ENABLE_OFF),
        SQL_SUCCESS
    );
    assert_eq!(
        get_uinteger(other, SQL_ATTR_ASYNC_ENABLE),
        (SQL_SUCCESS, SQL_ASYNC_ENABLE_OFF as SQLUINTEGER)
    );

    // Invalid values are HY024 and leave the stored value unchanged.
    for invalid in [2, -1] {
        assert_eq!(
            set_attribute(stmt, SQL_ATTR_ASYNC_ENABLE, invalid),
            SQL_ERROR,
            "statement async enable {invalid}"
        );
        expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY024", "invalid statement async");
        assert_eq!(
            get_uinteger(stmt, SQL_ATTR_ASYNC_ENABLE),
            (SQL_SUCCESS, SQL_ASYNC_ENABLE_OFF as SQLUINTEGER)
        );
        assert_eq!(
            set_connection_attribute(dbc, SQL_ATTR_ASYNC_ENABLE, invalid),
            SQL_ERROR,
            "connection async enable {invalid}"
        );
        expect_sqlstate(SQL_HANDLE_DBC, dbc, "HY024", "invalid connection async");
        assert_eq!(
            get_connection_uinteger(dbc, SQL_ATTR_ASYNC_ENABLE),
            (SQL_SUCCESS, SQL_ASYNC_ENABLE_OFF as SQLUINTEGER)
        );
    }

    // 4-byte SQLUINTEGER output at both scopes: the upper sentinel survives.
    assert_eq!(
        set_attribute(stmt, SQL_ATTR_ASYNC_ENABLE, SQL_ASYNC_ENABLE_ON),
        SQL_SUCCESS
    );
    assert_eq!(
        set_connection_attribute(dbc, SQL_ATTR_ASYNC_ENABLE, SQL_ASYNC_ENABLE_ON),
        SQL_SUCCESS
    );
    let mut stmt_width = [0xAAu8; 8];
    let mut stmt_length: SQLINTEGER = 0;
    assert_eq!(
        unsafe {
            SQLGetStmtAttr(
                stmt,
                SQL_ATTR_ASYNC_ENABLE,
                stmt_width.as_mut_ptr().cast(),
                stmt_width.len() as SQLINTEGER,
                &mut stmt_length,
            )
        },
        SQL_SUCCESS
    );
    assert_eq!(
        u32::from_ne_bytes(stmt_width[..4].try_into().expect("four bytes")),
        SQL_ASYNC_ENABLE_ON as u32
    );
    assert_eq!(&stmt_width[4..], &[0xAA; 4]);
    let mut dbc_width = [0xAAu8; 8];
    let mut dbc_length: SQLINTEGER = 0;
    assert_eq!(
        unsafe {
            SQLGetConnectAttr(
                dbc,
                SQL_ATTR_ASYNC_ENABLE,
                dbc_width.as_mut_ptr().cast(),
                dbc_width.len() as SQLINTEGER,
                &mut dbc_length,
            )
        },
        SQL_SUCCESS
    );
    assert_eq!(
        u32::from_ne_bytes(dbc_width[..4].try_into().expect("four bytes")),
        SQL_ASYNC_ENABLE_ON as u32
    );
    assert_eq!(&dbc_width[4..], &[0xAA; 4]);

    assert_eq!(
        report_count(&sidecar.reported(), "request set_attribute"),
        set_before
    );
    assert_eq!(
        report_count(&sidecar.reported(), "request get_attribute"),
        get_before
    );

    // Connection storage works before connect and after disconnect.
    assert_eq!(free_handle(SQL_HANDLE_STMT, other), SQL_SUCCESS);
    assert_eq!(free_handle(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
    assert_eq!(disconnect(dbc), SQL_SUCCESS);
    assert_eq!(
        get_connection_uinteger(dbc, SQL_ATTR_ASYNC_ENABLE),
        (SQL_SUCCESS, SQL_ASYNC_ENABLE_ON as SQLUINTEGER)
    );
    assert_eq!(
        set_connection_attribute(dbc, SQL_ATTR_ASYNC_ENABLE, SQL_ASYNC_ENABLE_OFF),
        SQL_SUCCESS
    );
    assert_eq!(
        get_connection_uinteger(dbc, SQL_ATTR_ASYNC_ENABLE),
        (SQL_SUCCESS, SQL_ASYNC_ENABLE_OFF as SQLUINTEGER)
    );
    assert_eq!(free_handle(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
    assert_eq!(free_handle(SQL_HANDLE_ENV, env), SQL_SUCCESS);

    let env = alloc_env();
    let dbc = alloc_connect(env);
    assert_eq!(
        set_connection_attribute(dbc, SQL_ATTR_ASYNC_ENABLE, SQL_ASYNC_ENABLE_ON),
        SQL_SUCCESS
    );
    assert_eq!(
        get_connection_uinteger(dbc, SQL_ATTR_ASYNC_ENABLE),
        (SQL_SUCCESS, SQL_ASYNC_ENABLE_ON as SQLUINTEGER)
    );
    connect_dbc(dbc);
    assert_eq!(
        get_connection_uinteger(dbc, SQL_ATTR_ASYNC_ENABLE),
        (SQL_SUCCESS, SQL_ASYNC_ENABLE_ON as SQLUINTEGER)
    );
    let inherited = new_statement(dbc);
    assert_eq!(
        get_uinteger(inherited, SQL_ATTR_ASYNC_ENABLE),
        (SQL_SUCCESS, SQL_ASYNC_ENABLE_ON as SQLUINTEGER)
    );
    free_statement_connection(env, dbc, inherited);
}

/// `SQL_ATTR_METADATA_ID` statement/connection inheritance and override: a
/// statement with no override tracks the connection value; a statement-level
/// set overrides it in either direction even after the connection changes.
#[test]
fn statement_attributes_metadata_id_scope() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect_dbc(dbc);
    let first = new_statement(dbc);
    let second = new_statement(dbc);

    assert_eq!(get_uinteger(first, SQL_ATTR_METADATA_ID), (SQL_SUCCESS, 0));
    assert_eq!(get_uinteger(second, SQL_ATTR_METADATA_ID), (SQL_SUCCESS, 0));
    assert_eq!(
        get_connection_uinteger(dbc, SQL_ATTR_METADATA_ID),
        (SQL_SUCCESS, 0)
    );

    // Connection TRUE is inherited by statements with no override.
    assert_eq!(
        set_connection_attribute(dbc, SQL_ATTR_METADATA_ID, 1),
        SQL_SUCCESS
    );
    assert_eq!(
        get_connection_uinteger(dbc, SQL_ATTR_METADATA_ID),
        (SQL_SUCCESS, 1)
    );
    assert_eq!(get_uinteger(first, SQL_ATTR_METADATA_ID), (SQL_SUCCESS, 1));
    assert_eq!(get_uinteger(second, SQL_ATTR_METADATA_ID), (SQL_SUCCESS, 1));

    // Statement FALSE overrides connection TRUE and survives a connection
    // change to FALSE and back to TRUE.
    assert_eq!(set_attribute(first, SQL_ATTR_METADATA_ID, 0), SQL_SUCCESS);
    assert_eq!(get_uinteger(first, SQL_ATTR_METADATA_ID), (SQL_SUCCESS, 0));
    assert_eq!(
        set_connection_attribute(dbc, SQL_ATTR_METADATA_ID, 0),
        SQL_SUCCESS
    );
    assert_eq!(get_uinteger(first, SQL_ATTR_METADATA_ID), (SQL_SUCCESS, 0));
    assert_eq!(get_uinteger(second, SQL_ATTR_METADATA_ID), (SQL_SUCCESS, 0));
    assert_eq!(
        set_connection_attribute(dbc, SQL_ATTR_METADATA_ID, 1),
        SQL_SUCCESS
    );
    assert_eq!(get_uinteger(first, SQL_ATTR_METADATA_ID), (SQL_SUCCESS, 0));
    assert_eq!(get_uinteger(second, SQL_ATTR_METADATA_ID), (SQL_SUCCESS, 1));

    // Statement TRUE overrides connection FALSE and survives a connection
    // change.
    assert_eq!(
        set_connection_attribute(dbc, SQL_ATTR_METADATA_ID, 0),
        SQL_SUCCESS
    );
    assert_eq!(set_attribute(second, SQL_ATTR_METADATA_ID, 1), SQL_SUCCESS);
    assert_eq!(get_uinteger(second, SQL_ATTR_METADATA_ID), (SQL_SUCCESS, 1));
    assert_eq!(get_uinteger(first, SQL_ATTR_METADATA_ID), (SQL_SUCCESS, 0));
    assert_eq!(
        set_connection_attribute(dbc, SQL_ATTR_METADATA_ID, 1),
        SQL_SUCCESS
    );
    assert_eq!(
        set_connection_attribute(dbc, SQL_ATTR_METADATA_ID, 0),
        SQL_SUCCESS
    );
    assert_eq!(get_uinteger(second, SQL_ATTR_METADATA_ID), (SQL_SUCCESS, 1));

    assert_eq!(free_handle(SQL_HANDLE_STMT, first), SQL_SUCCESS);
    assert_eq!(free_handle(SQL_HANDLE_STMT, second), SQL_SUCCESS);
    assert_eq!(disconnect(dbc), SQL_SUCCESS);
    assert_eq!(free_handle(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
    assert_eq!(free_handle(SQL_HANDLE_ENV, env), SQL_SUCCESS);
}

/// `USE_BOOKMARKS`: the defined values round-trip through the host capability
/// gate (ADR 0010 decision 12), and an undefined value is `HY024`.
#[test]
fn stmt_attr_use_bookmarks_round_trips() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect_dbc(dbc);
    let stmt = new_statement(dbc);

    for (value, expected) in [
        (SQL_UB_ON, SQL_UB_ON),
        (SQL_UB_FIXED, SQL_UB_ON),
        (SQL_UB_VARIABLE, SQL_UB_VARIABLE),
    ] {
        assert_eq!(
            set_attribute(stmt, SQL_ATTR_USE_BOOKMARKS, value),
            SQL_SUCCESS,
            "bookmarks value {value}"
        );
        assert_eq!(
            get_ulen(stmt, SQL_ATTR_USE_BOOKMARKS),
            (SQL_SUCCESS, expected as SQLULEN),
            "bookmarks value {value} reads back"
        );
    }

    assert_eq!(
        set_attribute(stmt, SQL_ATTR_USE_BOOKMARKS, SQL_UB_OFF),
        SQL_SUCCESS
    );
    assert_eq!(get_ulen(stmt, SQL_ATTR_USE_BOOKMARKS), (SQL_SUCCESS, 0));

    assert_eq!(set_attribute(stmt, SQL_ATTR_USE_BOOKMARKS, 99), SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY024", "undefined bookmarks value");

    assert_eq!(free_handle(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
    assert_eq!(disconnect(dbc), SQL_SUCCESS);
    assert_eq!(free_handle(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
    assert_eq!(free_handle(SQL_HANDLE_ENV, env), SQL_SUCCESS);
}

/// Scenario 48: `SQL_ATTR_ROW_OPERATION_PTR` is host-owned in the effective
/// ARD header and works without any sidecar support (ADR 0040 decision 5).
#[test]
fn set_stmt_attr_row_operation_ptr_host_owned() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect_dbc(dbc);
    let stmt = new_statement(dbc);

    assert_eq!(
        set_pointer(stmt, SQL_ATTR_ROW_OPERATION_PTR, 0x1234 as SQLPOINTER),
        SQL_SUCCESS
    );
    assert_eq!(
        get_pointer(stmt, SQL_ATTR_ROW_OPERATION_PTR),
        (SQL_SUCCESS, 0x1234 as SQLPOINTER)
    );
    assert_eq!(
        set_pointer(stmt, SQL_ATTR_ROW_OPERATION_PTR, std::ptr::null_mut()),
        SQL_SUCCESS
    );
    assert_eq!(
        get_pointer(stmt, SQL_ATTR_ROW_OPERATION_PTR),
        (SQL_SUCCESS, std::ptr::null_mut())
    );

    // The ARD header SQL_DESC_ARRAY_STATUS_PTR shares the same store.
    let ard = descriptor_handle(stmt, SQL_ATTR_APP_ROW_DESC);
    assert_eq!(
        set_desc_pointer_value(
            ard,
            0,
            SQL_DESC_ARRAY_STATUS_PTR as SQLSMALLINT,
            0x2468 as SQLPOINTER
        ),
        SQL_SUCCESS
    );
    assert_eq!(
        get_pointer(stmt, SQL_ATTR_ROW_OPERATION_PTR),
        (SQL_SUCCESS, 0x2468 as SQLPOINTER)
    );
    assert_eq!(
        set_pointer(stmt, SQL_ATTR_ROW_OPERATION_PTR, 0x1357 as SQLPOINTER),
        SQL_SUCCESS
    );
    assert_eq!(
        get_desc_pointer_value(ard, 0, SQL_DESC_ARRAY_STATUS_PTR as SQLSMALLINT),
        (SQL_SUCCESS, 0x1357 as SQLPOINTER)
    );

    assert_eq!(free_handle(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
    assert_eq!(disconnect(dbc), SQL_SUCCESS);
    assert_eq!(free_handle(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
    assert_eq!(free_handle(SQL_HANDLE_ENV, env), SQL_SUCCESS);
}

fn report_count(report: &str, line: &str) -> usize {
    report
        .lines()
        .filter(|candidate| *candidate == line)
        .count()
}

/// A forwarded attribute reaches the sidecar; a host-owned attribute does not.
#[test]
fn statement_attributes_forwarded_are_reported() {
    let sidecar = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect_dbc(dbc);
    let stmt = new_statement(dbc);

    let set_before = report_count(&sidecar.reported(), "request set_attribute");
    let get_before = report_count(&sidecar.reported(), "request get_attribute");
    assert_eq!(
        set_attribute(stmt, SQL_ATTR_NOSCAN, SQL_NOSCAN_ON),
        SQL_SUCCESS
    );
    assert_eq!(
        report_count(&sidecar.reported(), "request set_attribute"),
        set_before + 1
    );
    assert_eq!(get_uinteger(stmt, SQL_ATTR_NOSCAN).0, SQL_SUCCESS);
    assert_eq!(
        report_count(&sidecar.reported(), "request get_attribute"),
        get_before + 1
    );

    // Host-owned attributes send no attribute frame.
    let set_before = report_count(&sidecar.reported(), "request set_attribute");
    let get_before = report_count(&sidecar.reported(), "request get_attribute");
    assert_eq!(set_attribute(stmt, SQL_ATTR_MAX_ROWS, 1), SQL_SUCCESS);
    assert_eq!(get_ulen(stmt, SQL_ATTR_MAX_ROWS), (SQL_SUCCESS, 1));
    assert_eq!(set_attribute(stmt, SQL_ATTR_QUERY_TIMEOUT, 5), SQL_SUCCESS);
    assert_eq!(get_ulen(stmt, SQL_ATTR_QUERY_TIMEOUT), (SQL_SUCCESS, 5));
    assert_eq!(get_ulen(stmt, SQL_ATTR_KEYSET_SIZE), (SQL_SUCCESS, 0));
    assert_eq!(
        set_attribute(stmt, SQL_ATTR_KEYSET_SIZE, 5),
        SQL_SUCCESS_WITH_INFO
    );
    assert_eq!(get_ulen(stmt, SQL_ATTR_KEYSET_SIZE), (SQL_SUCCESS, 0));
    assert_eq!(set_attribute(stmt, SQL_ATTR_MAX_LENGTH, 4), SQL_SUCCESS);
    assert_eq!(get_ulen(stmt, SQL_ATTR_MAX_LENGTH), (SQL_SUCCESS, 4));
    assert_eq!(
        set_attribute(stmt, SQL_ATTR_ASYNC_ENABLE, SQL_ASYNC_ENABLE_ON),
        SQL_SUCCESS
    );
    assert_eq!(
        get_uinteger(stmt, SQL_ATTR_ASYNC_ENABLE),
        (SQL_SUCCESS, SQL_ASYNC_ENABLE_ON as SQLUINTEGER)
    );
    assert_eq!(
        set_attribute(stmt, SQL_ATTR_ASYNC_ENABLE, SQL_ASYNC_ENABLE_OFF),
        SQL_SUCCESS
    );
    assert_eq!(
        report_count(&sidecar.reported(), "request set_attribute"),
        set_before
    );
    assert_eq!(
        report_count(&sidecar.reported(), "request get_attribute"),
        get_before
    );
    // SQL_ASYNC_MODE is host-local: no get_info frame.
    let get_info_before = report_count(&sidecar.reported(), "request get_info");
    let (info_code, info_buffer, _) = get_info(dbc, SQL_ASYNC_MODE, 4, false);
    assert_eq!(info_code, SQL_SUCCESS);
    assert_eq!(
        u32::from_ne_bytes(info_buffer[..4].try_into().expect("four bytes")),
        SQL_AM_STATEMENT
    );
    assert_eq!(
        report_count(&sidecar.reported(), "request get_info"),
        get_info_before
    );

    assert_eq!(free_handle(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
    assert_eq!(disconnect(dbc), SQL_SUCCESS);
    assert_eq!(free_handle(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
    assert_eq!(free_handle(SQL_HANDLE_ENV, env), SQL_SUCCESS);
}

/// A sidecar rejection of a host-legal forwarded value is mapped from the
/// reply, proving the host does not pre-check it (ADR 0012 decision 5).
#[test]
fn statement_attributes_sidecar_failure_is_mapped() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    config.set_mode("set-attribute-fail");
    config.set_env("MOCK_SIDECAR_SQLSTATE", "42000");
    config.set_env("MOCK_SIDECAR_MESSAGE", "mock attribute rejection");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect_dbc(dbc);
    let stmt = new_statement(dbc);
    assert_eq!(
        set_attribute(stmt, SQL_ATTR_NOSCAN, SQL_NOSCAN_OFF),
        SQL_ERROR
    );
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "42000", "set_attribute failure");
    assert!(
        diagnostics(SQL_HANDLE_STMT, stmt).contains("mock attribute rejection"),
        "the sidecar's message is reported"
    );
    assert_eq!(free_handle(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
    assert_eq!(disconnect(dbc), SQL_SUCCESS);
    assert_eq!(free_handle(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
    assert_eq!(free_handle(SQL_HANDLE_ENV, env), SQL_SUCCESS);

    config.set_mode("get-attribute-fail");
    config.set_env("MOCK_SIDECAR_SQLSTATE", "HY096");
    config.set_env("MOCK_SIDECAR_MESSAGE", "mock attribute get rejection");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect_dbc(dbc);
    let stmt = new_statement(dbc);
    assert_eq!(get_uinteger(stmt, SQL_ATTR_NOSCAN).0, SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY096", "get_attribute failure");
    assert!(
        diagnostics(SQL_HANDLE_STMT, stmt).contains("mock attribute get rejection"),
        "the sidecar's message is reported on get"
    );
    assert_eq!(free_handle(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
    assert_eq!(disconnect(dbc), SQL_SUCCESS);
    assert_eq!(free_handle(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
    assert_eq!(free_handle(SQL_HANDLE_ENV, env), SQL_SUCCESS);
}

/// A sidecar that dies during a forwarded attribute call is `08S01` and shuts
/// the sidecar down.
#[test]
fn statement_attributes_transport_failure() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    config.set_mode("die-after-connect");
    let env = alloc_env();
    let pid = config.read_pid();
    let dbc = alloc_connect(env);
    connect_dbc(dbc);
    let stmt = new_statement(dbc);
    assert_eq!(
        set_attribute(stmt, SQL_ATTR_NOSCAN, SQL_NOSCAN_OFF),
        SQL_ERROR
    );
    expect_sqlstate(
        SQL_HANDLE_STMT,
        stmt,
        "08S01",
        "attribute transport failure",
    );
    assert!(
        process_exited(pid),
        "an attribute transport failure must shut the sidecar down"
    );
    assert_eq!(free_handle(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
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
    let mut non_query =
        b"create table row_count_temp (id int not null, name varchar(20) null)\0".to_vec();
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

// -------------------------------------------------------------------------
// Explicit application-descriptor assignment
// -------------------------------------------------------------------------

const SQL_C_CHAR: SQLSMALLINT = 1;
const SQL_INTEGER: SQLSMALLINT = 4;
const NTS: SQLINTEGER = SQL_NTS as SQLINTEGER;

fn connect_dbc(dbc: SQLHDBC) {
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

fn new_statement(dbc: SQLHDBC) -> SQLHSTMT {
    let (return_code, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(return_code, SQL_SUCCESS, "alloc statement");
    stmt
}

fn new_descriptor(dbc: SQLHDBC) -> SQLHDESC {
    let (return_code, desc) = alloc_handle(SQL_HANDLE_DESC, dbc);
    assert_eq!(return_code, SQL_SUCCESS, "alloc descriptor");
    desc
}

fn descriptor_array_size(desc: SQLHDESC) -> SQLLEN {
    let (return_code, value) = get_desc_field_numeric(desc, 0, SQL_DESC_ARRAY_SIZE as SQLSMALLINT);
    assert_eq!(return_code, SQL_SUCCESS, "read SQL_DESC_ARRAY_SIZE");
    value
}

fn descriptor_count(desc: SQLHDESC) -> SQLLEN {
    let (return_code, value) = get_desc_field_numeric(desc, 0, SQL_DESC_COUNT as SQLSMALLINT);
    assert_eq!(return_code, SQL_SUCCESS, "read SQL_DESC_COUNT");
    value
}

fn descriptor_handle(stmt: SQLHSTMT, attribute: SQLINTEGER) -> SQLHDESC {
    let (return_code, handle) = get_stmt_attr_handle(stmt, attribute);
    assert_eq!(return_code, SQL_SUCCESS, "read attribute {attribute}");
    handle
}

/// `SQLGetDescField` for a pointer header field: the return code and the raw
/// pointer value.
fn get_desc_pointer_value(
    desc: SQLHDESC,
    rec: SQLSMALLINT,
    field: SQLSMALLINT,
) -> (SQLRETURN, SQLPOINTER) {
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

/// `SQLSetDescField` for a pointer header field.
fn set_desc_pointer_value(
    desc: SQLHDESC,
    rec: SQLSMALLINT,
    field: SQLSMALLINT,
    value: SQLPOINTER,
) -> SQLRETURN {
    // SAFETY: the descriptor handle is live and pointer fields take the address
    // by value in ValuePtr.
    unsafe { SQLSetDescField(desc, rec, field, value, 0) }
}

fn free_statement_connection(env: SQLHENV, dbc: SQLHDBC, stmt: SQLHSTMT) {
    assert_eq!(free_handle(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
    assert_eq!(disconnect(dbc), SQL_SUCCESS);
    assert_eq!(free_handle(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
    assert_eq!(free_handle(SQL_HANDLE_ENV, env), SQL_SUCCESS);
}

#[test]
fn explicit_application_descriptors_round_trip_and_revert() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect_dbc(dbc);
    let stmt = new_statement(dbc);
    let desc = new_descriptor(dbc);
    let implicit_ard = descriptor_handle(stmt, SQL_ATTR_APP_ROW_DESC);
    let implicit_apd = descriptor_handle(stmt, SQL_ATTR_APP_PARAM_DESC);

    assert_eq!(
        set_desc_field_numeric(desc, 0, SQL_DESC_ARRAY_SIZE as SQLSMALLINT, 4, 0),
        SQL_SUCCESS
    );

    // An explicit descriptor on the connection associates with both attributes
    // and is returned by SQLGetStmtAttr.
    assert_eq!(
        set_stmt_attr_handle(stmt, SQL_ATTR_APP_ROW_DESC, Some(desc)),
        SQL_SUCCESS
    );
    assert_eq!(descriptor_handle(stmt, SQL_ATTR_APP_ROW_DESC), desc);
    assert_eq!(descriptor_array_size(desc), 4);
    // The implicit ARD stays available and unchanged.
    assert_eq!(descriptor_array_size(implicit_ard), 1);

    assert_eq!(
        set_stmt_attr_handle(stmt, SQL_ATTR_APP_PARAM_DESC, Some(desc)),
        SQL_SUCCESS
    );
    assert_eq!(descriptor_handle(stmt, SQL_ATTR_APP_PARAM_DESC), desc);
    assert_eq!(descriptor_array_size(desc), 4);

    // SQL_NULL_DESC dissociates both and reverts to the implicit descriptors.
    assert_eq!(
        set_stmt_attr_handle(stmt, SQL_ATTR_APP_ROW_DESC, None),
        SQL_SUCCESS
    );
    assert_eq!(
        set_stmt_attr_handle(stmt, SQL_ATTR_APP_PARAM_DESC, None),
        SQL_SUCCESS
    );
    assert_eq!(descriptor_handle(stmt, SQL_ATTR_APP_ROW_DESC), implicit_ard);
    assert_eq!(
        descriptor_handle(stmt, SQL_ATTR_APP_PARAM_DESC),
        implicit_apd
    );
    assert_eq!(descriptor_array_size(implicit_ard), 1);
    assert_eq!(descriptor_array_size(implicit_apd), 1);

    // The statement's original implicit handle also reverts.
    assert_eq!(
        set_stmt_attr_handle(stmt, SQL_ATTR_APP_ROW_DESC, Some(desc)),
        SQL_SUCCESS
    );
    assert_eq!(
        set_stmt_attr_handle(stmt, SQL_ATTR_APP_ROW_DESC, Some(implicit_ard)),
        SQL_SUCCESS
    );
    assert_eq!(descriptor_handle(stmt, SQL_ATTR_APP_ROW_DESC), implicit_ard);

    assert_eq!(free_handle(SQL_HANDLE_DESC, desc), SQL_SUCCESS);
    free_statement_connection(env, dbc, stmt);
}

#[test]
fn explicit_application_descriptor_errors() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect_dbc(dbc);
    let stmt = new_statement(dbc);
    let implicit_ard = descriptor_handle(stmt, SQL_ATTR_APP_ROW_DESC);
    let implicit_apd = descriptor_handle(stmt, SQL_ATTR_APP_PARAM_DESC);

    // The statement's other implicit descriptor cannot be associated.
    assert_eq!(
        set_stmt_attr_handle(stmt, SQL_ATTR_APP_ROW_DESC, Some(implicit_apd)),
        SQL_ERROR
    );
    expect_sqlstate(
        SQL_HANDLE_STMT,
        stmt,
        "HY017",
        "the APD passed as SQL_ATTR_APP_ROW_DESC",
    );
    assert_eq!(
        set_stmt_attr_handle(stmt, SQL_ATTR_APP_PARAM_DESC, Some(implicit_ard)),
        SQL_ERROR
    );
    expect_sqlstate(
        SQL_HANDLE_STMT,
        stmt,
        "HY017",
        "the ARD passed as SQL_ATTR_APP_PARAM_DESC",
    );

    // The implementation descriptors are read-only.
    assert_eq!(
        set_stmt_attr_handle(stmt, SQL_ATTR_IMP_ROW_DESC, Some(implicit_ard)),
        SQL_ERROR
    );
    expect_sqlstate(
        SQL_HANDLE_STMT,
        stmt,
        "HY017",
        "setting SQL_ATTR_IMP_ROW_DESC",
    );
    assert_eq!(
        set_stmt_attr_handle(stmt, SQL_ATTR_IMP_PARAM_DESC, None),
        SQL_ERROR
    );
    expect_sqlstate(
        SQL_HANDLE_STMT,
        stmt,
        "HY017",
        "setting SQL_ATTR_IMP_PARAM_DESC",
    );

    // An explicit descriptor on another connection is HY024.
    let other_dbc = alloc_connect(env);
    connect_dbc(other_dbc);
    let other = new_descriptor(other_dbc);
    assert_eq!(
        set_stmt_attr_handle(stmt, SQL_ATTR_APP_ROW_DESC, Some(other)),
        SQL_ERROR
    );
    expect_sqlstate(
        SQL_HANDLE_STMT,
        stmt,
        "HY024",
        "a descriptor on another connection",
    );
    assert_eq!(
        set_stmt_attr_handle(stmt, SQL_ATTR_APP_PARAM_DESC, Some(other)),
        SQL_ERROR
    );
    expect_sqlstate(
        SQL_HANDLE_STMT,
        stmt,
        "HY024",
        "a descriptor on another connection (APD)",
    );

    // A failed set leaves the association unchanged.
    assert_eq!(descriptor_handle(stmt, SQL_ATTR_APP_ROW_DESC), implicit_ard);
    assert_eq!(
        descriptor_handle(stmt, SQL_ATTR_APP_PARAM_DESC),
        implicit_apd
    );

    assert_eq!(free_handle(SQL_HANDLE_DESC, other), SQL_SUCCESS);
    assert_eq!(free_handle(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
    assert_eq!(disconnect(other_dbc), SQL_SUCCESS);
    assert_eq!(free_handle(SQL_HANDLE_DBC, other_dbc), SQL_SUCCESS);
    assert_eq!(disconnect(dbc), SQL_SUCCESS);
    assert_eq!(free_handle(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
    assert_eq!(free_handle(SQL_HANDLE_ENV, env), SQL_SUCCESS);
}

#[test]
fn explicit_ard_routes_bindings_headers_and_fetch() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect_dbc(dbc);
    let stmt = new_statement(dbc);
    let desc = new_descriptor(dbc);
    let implicit_ard = descriptor_handle(stmt, SQL_ATTR_APP_ROW_DESC);
    assert_eq!(
        set_stmt_attr_handle(stmt, SQL_ATTR_APP_ROW_DESC, Some(desc)),
        SQL_SUCCESS
    );

    // The ARD header attributes follow the associated descriptor.
    assert_eq!(set_attribute(stmt, SQL_ATTR_ROW_BIND_TYPE, 16), SQL_SUCCESS);
    let (return_code, bind_type) =
        get_desc_field_numeric(desc, 0, SQL_DESC_BIND_TYPE as SQLSMALLINT);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(bind_type, 16);

    let mut offset: SQLLEN = 0;
    assert_eq!(
        set_pointer(
            stmt,
            SQL_ATTR_ROW_BIND_OFFSET_PTR,
            std::ptr::addr_of_mut!(offset).cast(),
        ),
        SQL_SUCCESS
    );
    let (return_code, stored_offset) = get_pointer(stmt, SQL_ATTR_ROW_BIND_OFFSET_PTR);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(
        stored_offset,
        std::ptr::addr_of_mut!(offset).cast::<std::ffi::c_void>()
    );

    assert_eq!(set_attribute(stmt, SQL_ATTR_ROW_ARRAY_SIZE, 4), SQL_SUCCESS);
    assert_eq!(get_ulen(stmt, SQL_ATTR_ROW_ARRAY_SIZE), (SQL_SUCCESS, 4));
    assert_eq!(descriptor_array_size(desc), 4);
    assert_eq!(descriptor_array_size(implicit_ard), 1);

    // SQLBindCol writes the associated ARD's record.
    let mut buffer = [0u8; 64];
    let mut indicator: SQLLEN = 0;
    // SAFETY: the statement is live and the target and indicator are writable.
    assert_eq!(
        unsafe {
            SQLBindCol(
                stmt,
                1,
                SQL_C_CHAR,
                buffer.as_mut_ptr().cast(),
                buffer.len() as SQLLEN,
                std::ptr::addr_of_mut!(indicator),
            )
        },
        SQL_SUCCESS
    );
    assert_eq!(descriptor_count(desc), 1);
    assert_eq!(descriptor_count(implicit_ard), 0);

    // SQLFetch writes the associated ARD's binding. The implicit ARD has no
    // binding, so a fetch through it would leave the buffer empty.
    let mut query = b"select customer_id, name from customers order by customer_id\0".to_vec();
    assert_eq!(
        exec_direct(stmt, Some(query.as_mut_slice()), NTS),
        SQL_SUCCESS,
        "exec_direct: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(
        fetch(stmt),
        SQL_SUCCESS,
        "fetch: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(&buffer[..2], b"1\0");

    // SQL_UNBIND clears the associated ARD.
    assert_eq!(free_stmt(stmt, SQL_UNBIND), SQL_SUCCESS);
    assert_eq!(descriptor_count(desc), 0);

    assert_eq!(free_handle(SQL_HANDLE_DESC, desc), SQL_SUCCESS);
    free_statement_connection(env, dbc, stmt);
}

#[test]
fn explicit_apd_routes_parameter_bindings_and_execute() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect_dbc(dbc);
    let stmt = new_statement(dbc);
    let desc = new_descriptor(dbc);
    let implicit_apd = descriptor_handle(stmt, SQL_ATTR_APP_PARAM_DESC);
    assert_eq!(
        set_stmt_attr_handle(stmt, SQL_ATTR_APP_PARAM_DESC, Some(desc)),
        SQL_SUCCESS
    );

    // SQLBindParameter writes the associated APD's record.
    let mut text = b"3\0".to_vec();
    let mut indicator: SQLLEN = 1;
    assert_eq!(
        bind_parameter(
            stmt,
            1,
            SQL_PARAM_INPUT,
            SQL_C_CHAR,
            SQL_INTEGER,
            3,
            0,
            text.as_mut_ptr().cast(),
            text.len() as SQLLEN,
            std::ptr::addr_of_mut!(indicator),
        ),
        SQL_SUCCESS
    );
    assert_eq!(descriptor_count(desc), 1);
    assert_eq!(descriptor_count(implicit_apd), 0);

    // SQLExecDirect snapshots the associated APD: the mock substitutes the
    // converted value, so the implicit APD's empty binding would fail.
    let mut query = b"select name from customers where customer_id = ?\0".to_vec();
    assert_eq!(
        exec_direct(stmt, Some(query.as_mut_slice()), NTS),
        SQL_SUCCESS,
        "exec_direct: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(fetch(stmt), SQL_SUCCESS);
    let (return_code, value, _) = get_data(stmt, 1, SQL_C_CHAR, 64);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(value.as_deref(), Some("Carol"));

    // SQL_RESET_PARAMS clears the associated APD.
    assert_eq!(free_stmt(stmt, SQL_RESET_PARAMS), SQL_SUCCESS);
    assert_eq!(descriptor_count(desc), 0);
    assert_eq!(descriptor_count(implicit_apd), 0);

    assert_eq!(free_handle(SQL_HANDLE_DESC, desc), SQL_SUCCESS);
    free_statement_connection(env, dbc, stmt);
}

#[test]
fn explicit_descriptor_is_visible_across_statements() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect_dbc(dbc);
    let first = new_statement(dbc);
    let second = new_statement(dbc);
    let desc = new_descriptor(dbc);
    let second_implicit = descriptor_handle(second, SQL_ATTR_APP_ROW_DESC);
    assert_eq!(
        set_stmt_attr_handle(first, SQL_ATTR_APP_ROW_DESC, Some(desc)),
        SQL_SUCCESS
    );
    assert_eq!(
        set_stmt_attr_handle(second, SQL_ATTR_APP_ROW_DESC, Some(desc)),
        SQL_SUCCESS
    );

    // A binding written through the first statement is visible on the shared
    // descriptor and therefore to the second statement.
    let mut buffer = [0u8; 64];
    let mut indicator: SQLLEN = 0;
    // SAFETY: the first statement is live and the target is writable.
    assert_eq!(
        unsafe {
            SQLBindCol(
                first,
                1,
                SQL_C_CHAR,
                buffer.as_mut_ptr().cast(),
                buffer.len() as SQLLEN,
                std::ptr::addr_of_mut!(indicator),
            )
        },
        SQL_SUCCESS
    );
    assert_eq!(descriptor_count(desc), 1);

    // A header attribute set through the second statement updates the shared
    // descriptor and reads back through the first.
    assert_eq!(
        set_attribute(second, SQL_ATTR_ROW_ARRAY_SIZE, 4),
        SQL_SUCCESS
    );
    assert_eq!(descriptor_array_size(desc), 4);
    assert_eq!(get_ulen(first, SQL_ATTR_ROW_ARRAY_SIZE), (SQL_SUCCESS, 4));

    // Dissociating the second statement leaves the first association intact.
    assert_eq!(
        set_stmt_attr_handle(second, SQL_ATTR_APP_ROW_DESC, None),
        SQL_SUCCESS
    );
    assert_eq!(
        descriptor_handle(second, SQL_ATTR_APP_ROW_DESC),
        second_implicit
    );
    assert_eq!(descriptor_array_size(second_implicit), 1);
    assert_eq!(descriptor_handle(first, SQL_ATTR_APP_ROW_DESC), desc);
    assert_eq!(descriptor_array_size(desc), 4);

    assert_eq!(free_handle(SQL_HANDLE_DESC, desc), SQL_SUCCESS);
    assert_eq!(free_handle(SQL_HANDLE_STMT, first), SQL_SUCCESS);
    free_statement_connection(env, dbc, second);
}

#[test]
fn freeing_an_explicit_descriptor_dissociates_every_statement() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect_dbc(dbc);
    let first = new_statement(dbc);
    let second = new_statement(dbc);
    let desc = new_descriptor(dbc);
    let first_ard = descriptor_handle(first, SQL_ATTR_APP_ROW_DESC);
    let first_apd = descriptor_handle(first, SQL_ATTR_APP_PARAM_DESC);
    let second_ard = descriptor_handle(second, SQL_ATTR_APP_ROW_DESC);
    let second_apd = descriptor_handle(second, SQL_ATTR_APP_PARAM_DESC);
    assert_eq!(
        set_desc_field_numeric(desc, 0, SQL_DESC_ARRAY_SIZE as SQLSMALLINT, 4, 0),
        SQL_SUCCESS
    );
    for stmt in [first, second] {
        assert_eq!(
            set_stmt_attr_handle(stmt, SQL_ATTR_APP_ROW_DESC, Some(desc)),
            SQL_SUCCESS
        );
        assert_eq!(
            set_stmt_attr_handle(stmt, SQL_ATTR_APP_PARAM_DESC, Some(desc)),
            SQL_SUCCESS
        );
    }

    // Freeing the associated descriptor reverts every statement to its
    // implicit ARD/APD before the token disappears.
    assert_eq!(free_handle(SQL_HANDLE_DESC, desc), SQL_SUCCESS);
    for (stmt, ard, apd) in [
        (first, first_ard, first_apd),
        (second, second_ard, second_apd),
    ] {
        assert_eq!(descriptor_handle(stmt, SQL_ATTR_APP_ROW_DESC), ard);
        assert_eq!(descriptor_handle(stmt, SQL_ATTR_APP_PARAM_DESC), apd);
        assert_eq!(descriptor_array_size(ard), 1);
        assert_eq!(descriptor_array_size(apd), 1);
    }

    assert_eq!(free_handle(SQL_HANDLE_STMT, first), SQL_SUCCESS);
    free_statement_connection(env, dbc, second);
}

/// `SQL_ATTR_RETRIEVE_DATA` accepts only `SQL_RD_ON`/`SQL_RD_OFF`; any other
/// value is `HY024` and leaves the attribute unchanged.
#[test]
fn retrieve_data_invalid_value() {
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

    assert_eq!(set_attribute(stmt, SQL_ATTR_RETRIEVE_DATA, 2), SQL_ERROR);
    expect_sqlstate(
        SQL_HANDLE_STMT,
        stmt,
        "HY024",
        "invalid RETRIEVE_DATA value",
    );
    assert_eq!(
        get_uinteger(stmt, SQL_ATTR_RETRIEVE_DATA),
        (SQL_SUCCESS, SQL_RD_ON as SQLUINTEGER)
    );

    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free STMT");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}

/// An effective APD `SQL_DESC_ARRAY_SIZE` above one is refused with `HYC00`
/// before any request when the sidecar withholds `supports_parameter_arrays`;
/// the host does not silently execute one row.
#[test]
fn apd_array_size_above_one_is_rejected_without_the_capability() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    config.set_env("MOCK_SIDECAR_WITHHOLD_PARAMETER_ARRAYS", "1");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect_dbc(dbc);
    let stmt = new_statement(dbc);
    let apd = new_descriptor(dbc);
    assert_eq!(
        set_stmt_attr_handle(stmt, SQL_ATTR_APP_PARAM_DESC, Some(apd)),
        SQL_SUCCESS
    );
    assert_eq!(
        set_desc_field_numeric(apd, 0, SQL_DESC_ARRAY_SIZE as SQLSMALLINT, 2, 0),
        SQL_SUCCESS
    );

    let mut value: i32 = 3;
    let mut indicator: SQLLEN = 4;
    assert_eq!(
        bind_parameter(
            stmt,
            1,
            SQL_PARAM_INPUT,
            SQL_C_LONG,
            SQL_INTEGER,
            10,
            0,
            (&mut value as *mut i32).cast(),
            4,
            std::ptr::addr_of_mut!(indicator),
        ),
        SQL_SUCCESS
    );

    // SQLExecDirect refuses before the round trip.
    let before = config.reported();
    let mut query = b"select name from customers where customer_id = ?\0".to_vec();
    assert_eq!(
        exec_direct(stmt, Some(query.as_mut_slice()), NTS),
        SQL_ERROR
    );
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HYC00", "APD array size above one");
    assert_eq!(config.reported(), before, "no request for the refused set");

    // SQLExecute on a prepared statement refuses the same way.
    assert_eq!(
        prepare(stmt, Some(query.as_mut_slice()), NTS),
        SQL_SUCCESS,
        "prepare: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    let before = config.reported();
    assert_eq!(execute(stmt), SQL_ERROR);
    expect_sqlstate(
        SQL_HANDLE_STMT,
        stmt,
        "HYC00",
        "APD array size above one on execute",
    );
    assert_eq!(config.reported(), before, "no request for the refused set");

    assert_eq!(free_handle(SQL_HANDLE_DESC, apd), SQL_SUCCESS);
    free_statement_connection(env, dbc, stmt);
}

/// With the capability advertised, a descriptor-set `SQL_DESC_ARRAY_SIZE`
/// above one with a bound parameter executes against the mock; the request
/// carries `values`.
#[test]
fn apd_array_size_above_one_executes_with_the_capability() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect_dbc(dbc);
    let stmt = new_statement(dbc);
    let apd = new_descriptor(dbc);
    assert_eq!(
        set_stmt_attr_handle(stmt, SQL_ATTR_APP_PARAM_DESC, Some(apd)),
        SQL_SUCCESS
    );
    assert_eq!(
        set_desc_field_numeric(apd, 0, SQL_DESC_ARRAY_SIZE as SQLSMALLINT, 2, 0),
        SQL_SUCCESS
    );

    let mut values: [i32; 2] = [1, 2];
    let mut indicators: [SQLLEN; 2] = [4, 4];
    assert_eq!(
        bind_parameter(
            stmt,
            1,
            SQL_PARAM_INPUT,
            SQL_C_LONG,
            SQL_INTEGER,
            10,
            0,
            values.as_mut_ptr().cast(),
            std::mem::size_of::<i32>() as SQLLEN,
            indicators.as_mut_ptr(),
        ),
        SQL_SUCCESS
    );

    let mut query = b"select name from customers where customer_id = ?\0".to_vec();
    assert_eq!(
        exec_direct(stmt, Some(query.as_mut_slice()), NTS),
        SQL_SUCCESS,
        "array execute: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert!(
        config
            .reported()
            .contains("parameter_array sets=2 value=0 values=1"),
        "the request carries values, not value: {}",
        config.reported()
    );
    assert_eq!(fetch(stmt), SQL_SUCCESS);
    let (return_code, text, _) = get_data(stmt, 1, SQL_C_CHAR, 64);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(text.as_deref(), Some("Alice"));

    assert_eq!(free_handle(SQL_HANDLE_DESC, apd), SQL_SUCCESS);
    free_statement_connection(env, dbc, stmt);
}

/// The six parameter-array attributes are host-owned APD/IPD header state:
/// they round-trip locally, validate their values, and write the documented
/// output widths.
#[test]
fn parameter_array_attributes_are_host_owned_and_round_trip() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect_dbc(dbc);
    let stmt = new_statement(dbc);

    // Defaults.
    assert_eq!(get_ulen(stmt, SQL_ATTR_PARAMSET_SIZE), (SQL_SUCCESS, 1));
    assert_eq!(get_ulen(stmt, SQL_ATTR_PARAM_BIND_TYPE), (SQL_SUCCESS, 0));
    for attribute in [
        SQL_ATTR_PARAM_BIND_OFFSET_PTR,
        SQL_ATTR_PARAM_OPERATION_PTR,
        SQL_ATTR_PARAM_STATUS_PTR,
        SQL_ATTR_PARAMS_PROCESSED_PTR,
    ] {
        assert_eq!(
            get_pointer(stmt, attribute),
            (SQL_SUCCESS, std::ptr::null_mut()),
            "default {attribute}"
        );
    }

    // The six ids set/get host-locally with no sidecar frame.
    let before = config.reported();
    assert_eq!(set_attribute(stmt, SQL_ATTR_PARAMSET_SIZE, 3), SQL_SUCCESS);
    assert_eq!(get_ulen(stmt, SQL_ATTR_PARAMSET_SIZE), (SQL_SUCCESS, 3));
    assert_eq!(
        set_attribute(stmt, SQL_ATTR_PARAM_BIND_TYPE, 32),
        SQL_SUCCESS
    );
    assert_eq!(get_ulen(stmt, SQL_ATTR_PARAM_BIND_TYPE), (SQL_SUCCESS, 32));
    for attribute in [
        SQL_ATTR_PARAM_BIND_OFFSET_PTR,
        SQL_ATTR_PARAM_OPERATION_PTR,
        SQL_ATTR_PARAM_STATUS_PTR,
        SQL_ATTR_PARAMS_PROCESSED_PTR,
    ] {
        assert_eq!(
            set_pointer(stmt, attribute, 0x2000 as SQLPOINTER),
            SQL_SUCCESS
        );
        assert_eq!(
            get_pointer(stmt, attribute),
            (SQL_SUCCESS, 0x2000 as SQLPOINTER)
        );
        assert_eq!(
            set_pointer(stmt, attribute, std::ptr::null_mut()),
            SQL_SUCCESS
        );
        assert_eq!(
            get_pointer(stmt, attribute),
            (SQL_SUCCESS, std::ptr::null_mut())
        );
    }
    assert_eq!(
        config.reported(),
        before,
        "no sidecar frame for the six ids"
    );

    // SQL_ATTR_PARAMSET_SIZE accepts 1..=65535 and rejects 0 and 65536 with
    // HY024, leaving the stored value unchanged.
    assert_eq!(set_attribute(stmt, SQL_ATTR_PARAMSET_SIZE, 1), SQL_SUCCESS);
    assert_eq!(get_ulen(stmt, SQL_ATTR_PARAMSET_SIZE), (SQL_SUCCESS, 1));
    assert_eq!(
        set_attribute(stmt, SQL_ATTR_PARAMSET_SIZE, 65535),
        SQL_SUCCESS
    );
    assert_eq!(get_ulen(stmt, SQL_ATTR_PARAMSET_SIZE), (SQL_SUCCESS, 65535));
    assert_eq!(set_attribute(stmt, SQL_ATTR_PARAMSET_SIZE, 3), SQL_SUCCESS);
    for invalid in [0, 65536] {
        assert_eq!(
            set_attribute(stmt, SQL_ATTR_PARAMSET_SIZE, invalid),
            SQL_ERROR
        );
        expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY024", "invalid paramset size");
        assert_eq!(get_ulen(stmt, SQL_ATTR_PARAMSET_SIZE), (SQL_SUCCESS, 3));
    }

    // SQL_ATTR_PARAM_BIND_TYPE accepts 0 and a non-negative row size, rejects
    // a negative value with HY024, leaving the stored value unchanged.
    assert_eq!(
        set_attribute(stmt, SQL_ATTR_PARAM_BIND_TYPE, 0),
        SQL_SUCCESS
    );
    assert_eq!(get_ulen(stmt, SQL_ATTR_PARAM_BIND_TYPE), (SQL_SUCCESS, 0));
    assert_eq!(
        set_attribute(stmt, SQL_ATTR_PARAM_BIND_TYPE, 64),
        SQL_SUCCESS
    );
    assert_eq!(get_ulen(stmt, SQL_ATTR_PARAM_BIND_TYPE), (SQL_SUCCESS, 64));
    assert_eq!(set_attribute(stmt, SQL_ATTR_PARAM_BIND_TYPE, -1), SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "HY024", "negative bind type");
    assert_eq!(get_ulen(stmt, SQL_ATTR_PARAM_BIND_TYPE), (SQL_SUCCESS, 64));

    // SQLGetStmtAttr writes the documented width (SQLULEN for the two integer
    // attributes, SQLPOINTER for the four pointer attributes) and a null output
    // pointer writes nothing and succeeds.
    for attribute in [
        SQL_ATTR_PARAMSET_SIZE,
        SQL_ATTR_PARAM_BIND_TYPE,
        SQL_ATTR_PARAM_BIND_OFFSET_PTR,
        SQL_ATTR_PARAM_OPERATION_PTR,
        SQL_ATTR_PARAM_STATUS_PTR,
        SQL_ATTR_PARAMS_PROCESSED_PTR,
    ] {
        let mut buffer = [0xAAu8; 16];
        let mut length: SQLINTEGER = 0;
        // SAFETY: the statement handle is live and the buffer is writable for
        // its length.
        let return_code = unsafe {
            SQLGetStmtAttr(
                stmt,
                attribute,
                buffer.as_mut_ptr().cast(),
                buffer.len() as SQLINTEGER,
                &mut length,
            )
        };
        assert_eq!(return_code, SQL_SUCCESS, "get {attribute}");
        assert!(
            buffer[8..].iter().all(|byte| *byte == 0xAA),
            "attribute {attribute} wrote past its 8-byte width"
        );
        // SAFETY: the statement handle is live; the null output pointer writes
        // nothing.
        assert_eq!(
            unsafe {
                SQLGetStmtAttr(
                    stmt,
                    attribute,
                    std::ptr::null_mut(),
                    0,
                    std::ptr::null_mut(),
                )
            },
            SQL_SUCCESS,
            "null output for {attribute}"
        );
    }

    free_statement_connection(env, dbc, stmt);
}

/// The descriptor-field behavior of the APD/IPD headers is unchanged, the
/// statement attribute and descriptor header share one store, and the
/// `rows_processed_width` tag distinguishes the IPD descriptor field
/// (`SQLUINTEGER`) from the statement attribute and IRD (`SQLULEN`).
#[test]
fn parameter_array_attributes_keep_descriptor_field_behavior() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect_dbc(dbc);
    let stmt = new_statement(dbc);
    let apd = descriptor_handle(stmt, SQL_ATTR_APP_PARAM_DESC);
    let ipd = descriptor_handle(stmt, SQL_ATTR_IMP_PARAM_DESC);
    let ird = descriptor_handle(stmt, SQL_ATTR_IMP_ROW_DESC);

    // SQL_DESC_ARRAY_SIZE on the IPD is HY091.
    assert_eq!(
        set_desc_field_numeric(ipd, 0, SQL_DESC_ARRAY_SIZE as SQLSMALLINT, 2, 0),
        SQL_ERROR
    );
    expect_sqlstate(SQL_HANDLE_DESC, ipd, "HY091", "IPD array size");

    // SQL_DESC_BIND_TYPE and SQL_DESC_BIND_OFFSET_PTR are application-descriptor
    // only: the IPD rejects them as unknown fields (HY091), and the read-only
    // IRD rejects every field except its two pointer headers (HY016).
    for (descriptor, expected) in [(ipd, "HY091"), (ird, "HY016")] {
        assert_eq!(
            set_desc_field_numeric(descriptor, 0, SQL_DESC_BIND_TYPE as SQLSMALLINT, 8, 0),
            SQL_ERROR
        );
        expect_sqlstate(
            SQL_HANDLE_DESC,
            descriptor,
            expected,
            "bind type on implementation descriptor",
        );
        assert_eq!(
            set_desc_field_pointer(
                descriptor,
                0,
                SQL_DESC_BIND_OFFSET_PTR as SQLSMALLINT,
                Some(0x1000 as SQLPOINTER),
            ),
            SQL_ERROR
        );
        expect_sqlstate(
            SQL_HANDLE_DESC,
            descriptor,
            expected,
            "bind offset on implementation descriptor",
        );
    }
    assert_eq!(
        set_desc_field_numeric(apd, 0, SQL_DESC_BIND_TYPE as SQLSMALLINT, 8, 0),
        SQL_SUCCESS
    );
    assert_eq!(
        set_desc_field_pointer(
            apd,
            0,
            SQL_DESC_BIND_OFFSET_PTR as SQLSMALLINT,
            Some(0x1000 as SQLPOINTER),
        ),
        SQL_SUCCESS
    );

    // SQL_DESC_ARRAY_SIZE allows 0 and caps at 65,535.
    assert_eq!(
        set_desc_field_numeric(apd, 0, SQL_DESC_ARRAY_SIZE as SQLSMALLINT, 0, 0),
        SQL_SUCCESS
    );
    assert_eq!(descriptor_array_size(apd), 0);
    assert_eq!(
        set_desc_field_numeric(apd, 0, SQL_DESC_ARRAY_SIZE as SQLSMALLINT, 65535, 0),
        SQL_SUCCESS
    );
    assert_eq!(descriptor_array_size(apd), 65535);
    assert_eq!(
        set_desc_field_numeric(apd, 0, SQL_DESC_ARRAY_SIZE as SQLSMALLINT, 65536, 0),
        SQL_ERROR
    );
    expect_sqlstate(SQL_HANDLE_DESC, apd, "HY092", "array size above cap");
    assert_eq!(descriptor_array_size(apd), 65535);

    // The statement attribute and descriptor header share the store.
    assert_eq!(set_attribute(stmt, SQL_ATTR_PARAMSET_SIZE, 4), SQL_SUCCESS);
    assert_eq!(descriptor_array_size(apd), 4);
    assert_eq!(
        set_desc_field_numeric(apd, 0, SQL_DESC_ARRAY_SIZE as SQLSMALLINT, 2, 0),
        SQL_SUCCESS
    );
    assert_eq!(get_ulen(stmt, SQL_ATTR_PARAMSET_SIZE), (SQL_SUCCESS, 2));
    assert_eq!(
        set_attribute(stmt, SQL_ATTR_PARAM_BIND_TYPE, 24),
        SQL_SUCCESS
    );
    assert_eq!(
        get_desc_field_numeric(apd, 0, SQL_DESC_BIND_TYPE as SQLSMALLINT),
        (SQL_SUCCESS, 24)
    );
    assert_eq!(
        set_desc_field_numeric(apd, 0, SQL_DESC_BIND_TYPE as SQLSMALLINT, 16, 0),
        SQL_SUCCESS
    );
    assert_eq!(get_ulen(stmt, SQL_ATTR_PARAM_BIND_TYPE), (SQL_SUCCESS, 16));
    assert_eq!(
        set_attribute(stmt, SQL_ATTR_PARAM_BIND_OFFSET_PTR, 0x2000),
        SQL_SUCCESS
    );
    assert_eq!(
        get_desc_pointer_value(apd, 0, SQL_DESC_BIND_OFFSET_PTR as SQLSMALLINT),
        (SQL_SUCCESS, 0x2000 as SQLPOINTER)
    );
    assert_eq!(
        set_attribute(stmt, SQL_ATTR_PARAM_OPERATION_PTR, 0x3000),
        SQL_SUCCESS
    );
    assert_eq!(
        get_desc_pointer_value(apd, 0, SQL_DESC_ARRAY_STATUS_PTR as SQLSMALLINT),
        (SQL_SUCCESS, 0x3000 as SQLPOINTER)
    );
    assert_eq!(
        set_attribute(stmt, SQL_ATTR_PARAM_STATUS_PTR, 0x4000),
        SQL_SUCCESS
    );
    assert_eq!(
        get_desc_pointer_value(ipd, 0, SQL_DESC_ARRAY_STATUS_PTR as SQLSMALLINT),
        (SQL_SUCCESS, 0x4000 as SQLPOINTER)
    );
    assert_eq!(
        set_attribute(stmt, SQL_ATTR_PARAMS_PROCESSED_PTR, 0x5000),
        SQL_SUCCESS
    );
    assert_eq!(
        get_desc_pointer_value(ipd, 0, SQL_DESC_ROWS_PROCESSED_PTR as SQLSMALLINT),
        (SQL_SUCCESS, 0x5000 as SQLPOINTER)
    );

    // Reset the pointer headers and bind type before executing.
    assert_eq!(
        set_attribute(stmt, SQL_ATTR_PARAM_BIND_TYPE, 0),
        SQL_SUCCESS
    );
    assert_eq!(
        set_attribute(stmt, SQL_ATTR_PARAM_BIND_OFFSET_PTR, 0),
        SQL_SUCCESS
    );
    assert_eq!(
        set_attribute(stmt, SQL_ATTR_PARAM_OPERATION_PTR, 0),
        SQL_SUCCESS
    );
    assert_eq!(
        set_attribute(stmt, SQL_ATTR_PARAM_STATUS_PTR, 0),
        SQL_SUCCESS
    );
    assert_eq!(
        set_attribute(stmt, SQL_ATTR_PARAMS_PROCESSED_PTR, 0),
        SQL_SUCCESS
    );

    let mut values: [i32; 2] = [1, 2];
    let mut indicators: [SQLLEN; 2] = [4, 4];
    assert_eq!(
        bind_parameter(
            stmt,
            1,
            SQL_PARAM_INPUT,
            SQL_C_LONG,
            SQL_INTEGER,
            10,
            0,
            values.as_mut_ptr().cast(),
            std::mem::size_of::<i32>() as SQLLEN,
            indicators.as_mut_ptr(),
        ),
        SQL_SUCCESS
    );
    assert_eq!(set_attribute(stmt, SQL_ATTR_PARAMSET_SIZE, 2), SQL_SUCCESS);
    let mut query = b"select name from customers where customer_id = ?\0".to_vec();

    // SQLUINTEGER width through the IPD descriptor field.
    let mut processed_u32: [u32; 2] = [u32::MAX, 0xDEAD_BEEF];
    assert_eq!(
        set_desc_field_pointer(
            ipd,
            0,
            SQL_DESC_ROWS_PROCESSED_PTR as SQLSMALLINT,
            Some(processed_u32.as_mut_ptr().cast()),
        ),
        SQL_SUCCESS
    );
    assert_eq!(
        exec_direct(stmt, Some(query.as_mut_slice()), NTS),
        SQL_SUCCESS,
        "array execute: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(processed_u32[0], 2, "SQLUINTEGER processed count");
    assert_eq!(processed_u32[1], 0xDEAD_BEEF, "no write past SQLUINTEGER");
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);

    // SQLULEN width through SQL_ATTR_PARAMS_PROCESSED_PTR.
    let mut processed_u64: u64 = u64::MAX;
    assert_eq!(
        set_attribute(
            stmt,
            SQL_ATTR_PARAMS_PROCESSED_PTR,
            std::ptr::addr_of_mut!(processed_u64) as isize,
        ),
        SQL_SUCCESS
    );
    assert_eq!(
        exec_direct(stmt, Some(query.as_mut_slice()), NTS),
        SQL_SUCCESS,
        "array execute: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(processed_u64, 2, "SQLULEN processed count");
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);

    // The IRD SQL_DESC_ROWS_PROCESSED_PTR stays SQLULEN *.
    let mut rows_fetched: u64 = u64::MAX;
    assert_eq!(
        set_desc_field_pointer(
            ird,
            0,
            SQL_DESC_ROWS_PROCESSED_PTR as SQLSMALLINT,
            Some(std::ptr::addr_of_mut!(rows_fetched).cast()),
        ),
        SQL_SUCCESS
    );
    assert_eq!(set_attribute(stmt, SQL_ATTR_PARAMSET_SIZE, 1), SQL_SUCCESS);
    assert_eq!(
        exec_direct(stmt, Some(query.as_mut_slice()), NTS),
        SQL_SUCCESS,
        "single-row execute: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(fetch(stmt), SQL_SUCCESS);
    assert_eq!(rows_fetched, 1, "SQLULEN rows-fetched count");
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);

    free_statement_connection(env, dbc, stmt);
}

/// `SQLSetStmtAttr(SQL_ATTR_PARAMSET_SIZE, 10)` with no bound parameter
/// succeeds host-side with no sidecar frame, and an execute with no bound
/// parameter succeeds.
#[test]
fn parameter_array_set_size_with_no_bound_parameter_succeeds_host_side() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect_dbc(dbc);
    let stmt = new_statement(dbc);

    let before = config.reported();
    assert_eq!(set_attribute(stmt, SQL_ATTR_PARAMSET_SIZE, 10), SQL_SUCCESS);
    assert_eq!(get_ulen(stmt, SQL_ATTR_PARAMSET_SIZE), (SQL_SUCCESS, 10));
    assert_eq!(config.reported(), before, "no sidecar frame for the set");

    let mut query = b"select name from customers order by customer_id\0".to_vec();
    assert_eq!(
        exec_direct(stmt, Some(query.as_mut_slice()), NTS),
        SQL_SUCCESS,
        "execute with no bound parameter: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert!(
        !config.reported().contains("parameter_array"),
        "no values sent: {}",
        config.reported()
    );
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);

    free_statement_connection(env, dbc, stmt);
}

/// `SQLSetStmtAttr(SQL_ATTR_PARAMSET_SIZE, 2)` requires the sidecar's
/// `supports_parameter_arrays` bit at set time; without it the set is `HYC00`
/// and leaves the stored value unchanged.
#[test]
fn parameter_array_set_size_requires_the_capability_at_set_time() {
    {
        let config = SidecarConfig::new(std::path::Path::new(env!(
            "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
        )));
        config.set_env("MOCK_SIDECAR_WITHHOLD_PARAMETER_ARRAYS", "1");
        let env = alloc_env();
        let dbc = alloc_connect(env);
        connect_dbc(dbc);
        let stmt = new_statement(dbc);

        let before = config.reported();
        assert_eq!(set_attribute(stmt, SQL_ATTR_PARAMSET_SIZE, 2), SQL_ERROR);
        expect_sqlstate(
            SQL_HANDLE_STMT,
            stmt,
            "HYC00",
            "paramset size without capability",
        );
        assert_eq!(get_ulen(stmt, SQL_ATTR_PARAMSET_SIZE), (SQL_SUCCESS, 1));
        assert_eq!(
            config.reported(),
            before,
            "no sidecar frame for the refused set"
        );
        assert_eq!(set_attribute(stmt, SQL_ATTR_PARAMSET_SIZE, 1), SQL_SUCCESS);
        assert_eq!(get_ulen(stmt, SQL_ATTR_PARAMSET_SIZE), (SQL_SUCCESS, 1));

        free_statement_connection(env, dbc, stmt);
    }

    // With the capability, value 2 succeeds.
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect_dbc(dbc);
    let stmt = new_statement(dbc);
    assert_eq!(set_attribute(stmt, SQL_ATTR_PARAMSET_SIZE, 2), SQL_SUCCESS);
    assert_eq!(get_ulen(stmt, SQL_ATTR_PARAMSET_SIZE), (SQL_SUCCESS, 2));
    free_statement_connection(env, dbc, stmt);
}

/// Set/get of the six parameter-array ids sends no `set_attribute` or
/// `get_attribute` frame.
#[test]
fn parameter_array_attributes_are_not_forwarded_to_the_sidecar() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect_dbc(dbc);
    let stmt = new_statement(dbc);

    let before = config.reported();
    assert_eq!(set_attribute(stmt, SQL_ATTR_PARAMSET_SIZE, 2), SQL_SUCCESS);
    assert_eq!(get_ulen(stmt, SQL_ATTR_PARAMSET_SIZE), (SQL_SUCCESS, 2));
    assert_eq!(
        set_attribute(stmt, SQL_ATTR_PARAM_BIND_TYPE, 8),
        SQL_SUCCESS
    );
    assert_eq!(get_ulen(stmt, SQL_ATTR_PARAM_BIND_TYPE), (SQL_SUCCESS, 8));
    for attribute in [
        SQL_ATTR_PARAM_BIND_OFFSET_PTR,
        SQL_ATTR_PARAM_OPERATION_PTR,
        SQL_ATTR_PARAM_STATUS_PTR,
        SQL_ATTR_PARAMS_PROCESSED_PTR,
    ] {
        assert_eq!(
            set_pointer(stmt, attribute, 0x1000 as SQLPOINTER),
            SQL_SUCCESS
        );
        assert_eq!(
            get_pointer(stmt, attribute),
            (SQL_SUCCESS, 0x1000 as SQLPOINTER)
        );
    }
    assert_eq!(config.reported(), before, "no attribute frame");

    free_statement_connection(env, dbc, stmt);
}

/// The reference says the parameter-set size is ignored when no parameter is
/// bound: an effective APD `SQL_DESC_ARRAY_SIZE` above one must not refuse an
/// execute that has no bound parameters.
#[test]
fn apd_array_size_is_ignored_with_no_bound_parameter() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect_dbc(dbc);
    let stmt = new_statement(dbc);
    let apd = new_descriptor(dbc);
    assert_eq!(
        set_stmt_attr_handle(stmt, SQL_ATTR_APP_PARAM_DESC, Some(apd)),
        SQL_SUCCESS
    );
    assert_eq!(
        set_desc_field_numeric(apd, 0, SQL_DESC_ARRAY_SIZE as SQLSMALLINT, 10, 0),
        SQL_SUCCESS
    );
    assert_eq!(descriptor_count(apd), 0, "no parameter is bound");

    // SQLExecDirect with no markers and no bindings succeeds.
    let mut query = b"select name from customers order by customer_id\0".to_vec();
    assert_eq!(
        exec_direct(stmt, Some(query.as_mut_slice()), NTS),
        SQL_SUCCESS,
        "exec_direct with an unused array size: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);

    // SQLPrepare/SQLExecute of a statement with no markers succeeds too.
    assert_eq!(
        prepare(stmt, Some(query.as_mut_slice()), NTS),
        SQL_SUCCESS,
        "prepare: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(
        execute(stmt),
        SQL_SUCCESS,
        "execute with an unused array size: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);

    assert_eq!(free_handle(SQL_HANDLE_DESC, apd), SQL_SUCCESS);
    free_statement_connection(env, dbc, stmt);
}
