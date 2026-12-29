// Integration-test helpers run only under `cargo test`; clippy's test
// allowances do not cover helper functions outside `#[test]`, and the DLL
// calls are raw C ABI.
#![allow(clippy::undocumented_unsafe_blocks)]
#![allow(clippy::too_many_lines)]

//! SDK conformance: `SQLSetConnectAttr`/`SQLGetConnectAttr`.
//!
//! The host keeps only the handle and state gates (the pending-result `24000`,
//! the post-connect `HY011`, the read-only `CONNECTION_DEAD`) and forwards
//! every other identifier to the sidecar (ADR 0012 decision 3). The file pins
//! the forwarded policy through the mock, the host-owned gates, the
//! pre-connect/post-disconnect behavior, and the reference's error mapping: an
//! unknown attribute is `HY092`, an unimplemented behavior is `HYC00`, an
//! illegal value is `HY024`, and a stale handle is `SQL_INVALID_HANDLE`.

use flex_odbc_test_harness::*;

fn set_attribute(dbc: SQLHDBC, attribute: SQLINTEGER, value: isize) -> SQLRETURN {
    // SAFETY: the connection handle is live and integer attributes are passed by
    // value in ValuePtr.
    unsafe { SQLSetConnectAttr(dbc, attribute, value as SQLPOINTER, 0) }
}

fn get_uinteger(dbc: SQLHDBC, attribute: SQLINTEGER) -> (SQLRETURN, SQLUINTEGER) {
    let mut value: SQLUINTEGER = 0;
    let mut length: SQLINTEGER = 0;
    // SAFETY: the connection handle is live and the output buffer is a
    // SQLUINTEGER, the width these attributes use.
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

fn get_text(dbc: SQLHDBC, attribute: SQLINTEGER, buffer: &mut [u8]) -> (SQLRETURN, SQLINTEGER) {
    let mut length: SQLINTEGER = 0;
    // SAFETY: the connection handle is live and the buffer is writable for
    // BufferLength bytes.
    let return_code = unsafe {
        SQLGetConnectAttr(
            dbc,
            attribute,
            buffer.as_mut_ptr().cast(),
            buffer.len() as SQLINTEGER,
            &mut length,
        )
    };
    (return_code, length)
}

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

fn report_count(report: &str, line: &str) -> usize {
    report
        .lines()
        .filter(|candidate| *candidate == line)
        .count()
}

fn end_tran(
    handle_type: SQLSMALLINT,
    handle: SQLHANDLE,
    completion_type: SQLSMALLINT,
) -> SQLRETURN {
    // SAFETY: the handle is live and the completion type is passed by value.
    unsafe { SQLEndTran(handle_type, handle, completion_type) }
}

#[test]
fn connection_attributes() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));

    let env = alloc_env();
    let dbc = alloc_connect(env);

    // --- Forwarded attributes work before the connection is opened ---
    assert_eq!(
        get_uinteger(dbc, SQL_ATTR_ACCESS_MODE),
        (SQL_SUCCESS, SQL_MODE_READ_WRITE as SQLUINTEGER)
    );
    assert_eq!(
        set_attribute(dbc, SQL_ATTR_ACCESS_MODE, SQL_MODE_READ_ONLY),
        SQL_SUCCESS
    );
    assert_eq!(
        get_uinteger(dbc, SQL_ATTR_ACCESS_MODE),
        (SQL_SUCCESS, SQL_MODE_READ_ONLY as SQLUINTEGER)
    );
    // SQL_ATTR_PACKET_SIZE is a pre-connect attribute; it is recorded here.
    assert_eq!(set_attribute(dbc, SQL_ATTR_PACKET_SIZE, 4096), SQL_SUCCESS);
    assert_eq!(get_uinteger(dbc, SQL_ATTR_PACKET_SIZE), (SQL_SUCCESS, 4096));

    let mut input = b"DSN=mock;\0".to_vec();
    let mut out = [0u8; 128];
    let (connected, _) = driver_connect(dbc, &mut input, &mut out);
    assert_eq!(
        connected,
        SQL_SUCCESS,
        "connect: {}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );

    // --- Defaults are reported ---
    assert_eq!(
        get_uinteger(dbc, SQL_ATTR_AUTOCOMMIT),
        (SQL_SUCCESS, SQL_AUTOCOMMIT_ON as SQLUINTEGER)
    );
    assert_eq!(get_uinteger(dbc, SQL_ATTR_LOGIN_TIMEOUT), (SQL_SUCCESS, 0));
    assert_eq!(get_uinteger(dbc, SQL_ATTR_PACKET_SIZE), (SQL_SUCCESS, 4096));
    assert_eq!(
        get_uinteger(dbc, SQL_ATTR_TXN_ISOLATION),
        (SQL_SUCCESS, SQL_TXN_READ_COMMITTED as SQLUINTEGER)
    );
    assert_eq!(
        get_uinteger(dbc, SQL_ATTR_ASYNC_ENABLE),
        (SQL_SUCCESS, SQL_ASYNC_ENABLE_OFF as SQLUINTEGER)
    );
    assert_eq!(
        get_uinteger(dbc, SQL_ATTR_DISCONNECT_BEHAVIOR),
        (SQL_SUCCESS, SQL_DRIVER_NOPROMPT as SQLUINTEGER)
    );
    assert_eq!(get_uinteger(dbc, SQL_ATTR_AUTO_IPD), (SQL_SUCCESS, 0));
    assert_eq!(get_uinteger(dbc, SQL_ATTR_METADATA_ID), (SQL_SUCCESS, 0));
    assert_eq!(
        get_uinteger(dbc, SQL_ATTR_CONNECTION_DEAD),
        (SQL_SUCCESS, SQL_CD_FALSE as SQLUINTEGER)
    );

    // --- Record-and-read-back attributes ---
    assert_eq!(set_attribute(dbc, SQL_ATTR_LOGIN_TIMEOUT, 30), SQL_SUCCESS);
    assert_eq!(get_uinteger(dbc, SQL_ATTR_LOGIN_TIMEOUT), (SQL_SUCCESS, 30));
    // Packet size cannot be set once the connection is open.
    assert_eq!(set_attribute(dbc, SQL_ATTR_PACKET_SIZE, 8192), SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_DBC, dbc, "HY011", "packet size after connect");
    assert_eq!(get_uinteger(dbc, SQL_ATTR_PACKET_SIZE), (SQL_SUCCESS, 4096));
    assert_eq!(set_attribute(dbc, SQL_ATTR_QUIET_MODE, 42), SQL_SUCCESS);
    let mut quiet: SQLPOINTER = std::ptr::null_mut();
    let mut length: SQLINTEGER = 0;
    // SAFETY: the connection handle is live and the buffer is a pointer-sized
    // window handle.
    assert_eq!(
        unsafe {
            SQLGetConnectAttr(
                dbc,
                SQL_ATTR_QUIET_MODE,
                std::ptr::addr_of_mut!(quiet).cast(),
                std::mem::size_of::<SQLPOINTER>() as SQLINTEGER,
                &mut length,
            )
        },
        SQL_SUCCESS
    );
    assert_eq!(quiet as isize, 42);

    // --- SQL_ATTR_CURRENT_CATALOG is a character attribute ---
    // It has no default: reading it before it is set is SQL_NO_DATA.
    let mut unset = [0xFFu8; 8];
    let (return_code, returned_length) = get_text(dbc, SQL_ATTR_CURRENT_CATALOG, &mut unset);
    assert_eq!(return_code, SQL_NO_DATA);
    assert_eq!(returned_length, 0);

    let mut catalog = b"sales\0".to_vec();
    // SAFETY: the connection handle is live and the text is NUL-terminated.
    assert_eq!(
        unsafe {
            SQLSetConnectAttr(
                dbc,
                SQL_ATTR_CURRENT_CATALOG,
                catalog.as_mut_ptr().cast(),
                SQL_NTS.into(),
            )
        },
        SQL_SUCCESS
    );
    let mut buffer = [0xFFu8; 8];
    let (return_code, returned_length) = get_text(dbc, SQL_ATTR_CURRENT_CATALOG, &mut buffer);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(returned_length, 5);
    assert_eq!(&buffer[..6], b"sales\0");

    // A buffer too small for "sales" plus its terminator reports truncation.
    let mut small = [0xFFu8; 4];
    let (return_code, returned_length) = get_text(dbc, SQL_ATTR_CURRENT_CATALOG, &mut small);
    assert_eq!(return_code, SQL_SUCCESS_WITH_INFO);
    assert_eq!(returned_length, 5);
    assert_eq!(&small[..3], b"sal");
    assert_eq!(small[3], 0);
    expect_sqlstate(SQL_HANDLE_DBC, dbc, "01004", "truncated catalog");

    // A null output pointer writes no text but still reports the length.
    let mut length: SQLINTEGER = 0;
    // SAFETY: the connection handle is live; the null output pointer writes
    // nothing.
    assert_eq!(
        unsafe {
            SQLGetConnectAttr(
                dbc,
                SQL_ATTR_CURRENT_CATALOG,
                std::ptr::null_mut(),
                0,
                &mut length,
            )
        },
        SQL_SUCCESS
    );
    assert_eq!(length, 5);

    // --- Error mapping ---
    assert_eq!(
        set_attribute(dbc, SQL_ATTR_AUTOCOMMIT, SQL_AUTOCOMMIT_OFF),
        SQL_SUCCESS_WITH_INFO
    );
    expect_sqlstate(SQL_HANDLE_DBC, dbc, "01S02", "autocommit off");
    assert_eq!(
        set_attribute(dbc, SQL_ATTR_TXN_ISOLATION, SQL_TXN_SERIALIZABLE),
        SQL_ERROR
    );
    expect_sqlstate(SQL_HANDLE_DBC, dbc, "HYC00", "serializable isolation");
    // SQL_ATTR_MAX_LENGTH is statement-scoped only: at connection scope it is
    // an invalid attribute identifier.
    assert_eq!(set_attribute(dbc, SQL_ATTR_MAX_LENGTH, 10), SQL_ERROR);
    expect_sqlstate(
        SQL_HANDLE_DBC,
        dbc,
        "HY092",
        "max length at connection scope",
    );
    assert_eq!(get_uinteger(dbc, SQL_ATTR_MAX_LENGTH).0, SQL_ERROR);
    expect_sqlstate(
        SQL_HANDLE_DBC,
        dbc,
        "HY092",
        "max length get at connection scope",
    );
    assert_eq!(set_attribute(dbc, 9999, 0), SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_DBC, dbc, "HY092", "unknown attribute");
    assert_eq!(get_uinteger(dbc, 9999).0, SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_DBC, dbc, "HY092", "unknown attribute on get");
    assert_eq!(set_attribute(dbc, SQL_ATTR_ACCESS_MODE, 99), SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_DBC, dbc, "HY024", "invalid access mode");

    // A negative BufferLength is HY090 for a character attribute.
    let mut too_short = [0u8; 8];
    let mut negative_length: SQLINTEGER = 0;
    // SAFETY: the connection handle is live and the buffer is writable.
    assert_eq!(
        unsafe {
            SQLGetConnectAttr(
                dbc,
                SQL_ATTR_CURRENT_CATALOG,
                too_short.as_mut_ptr().cast(),
                -1,
                &mut negative_length,
            )
        },
        SQL_ERROR
    );
    expect_sqlstate(SQL_HANDLE_DBC, dbc, "HY090", "negative buffer length");

    // A null current-catalog pointer is HY009.
    // SAFETY: the connection handle is live and the null pointer is the
    // application's null argument, which the host rejects.
    assert_eq!(
        unsafe {
            SQLSetConnectAttr(
                dbc,
                SQL_ATTR_CURRENT_CATALOG,
                std::ptr::null_mut(),
                SQL_NTS.into(),
            )
        },
        SQL_ERROR
    );
    expect_sqlstate(SQL_HANDLE_DBC, dbc, "HY009", "null catalog");

    // The catalog cannot change while a statement has a result set pending.
    let (stmt_return, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(stmt_return, SQL_SUCCESS);
    let mut query = b"select customer_id from customers\0".to_vec();
    assert_eq!(
        exec_direct(stmt, Some(query.as_mut_slice()), SQL_NTS.into()),
        SQL_SUCCESS
    );
    let mut other_catalog = b"other\0".to_vec();
    // SAFETY: the connection and statement handles are live and the text is
    // NUL-terminated.
    assert_eq!(
        unsafe {
            SQLSetConnectAttr(
                dbc,
                SQL_ATTR_CURRENT_CATALOG,
                other_catalog.as_mut_ptr().cast(),
                SQL_NTS.into(),
            )
        },
        SQL_ERROR
    );
    expect_sqlstate(SQL_HANDLE_DBC, dbc, "24000", "pending result set");
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);
    assert_eq!(free_handle(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);

    // --- Disconnect flips SQL_ATTR_CONNECTION_DEAD ---
    assert_eq!(disconnect(dbc), SQL_SUCCESS);
    assert_eq!(
        get_uinteger(dbc, SQL_ATTR_CONNECTION_DEAD),
        (SQL_SUCCESS, SQL_CD_TRUE as SQLUINTEGER)
    );

    // SAFETY: the null handle is not a token the registry knows.
    assert_eq!(
        unsafe {
            SQLSetConnectAttr(
                std::ptr::null_mut(),
                SQL_ATTR_ACCESS_MODE,
                SQL_MODE_READ_ONLY as SQLPOINTER,
                0,
            )
        },
        SQL_INVALID_HANDLE
    );

    assert_eq!(free_handle(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
    assert_eq!(free_handle(SQL_HANDLE_ENV, env), SQL_SUCCESS);
}

/// The forwarded connection attributes follow the sidecar policy (ADR 0012
/// decision 3) and each call reaches the sidecar.
#[test]
fn connection_attributes_forwarded_policy() {
    let sidecar = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect_dbc(dbc);

    // ACCESS_MODE defaults to READ_WRITE, stores READ_ONLY, and each call is
    // visible in the report.
    assert_eq!(
        get_uinteger(dbc, SQL_ATTR_ACCESS_MODE),
        (SQL_SUCCESS, SQL_MODE_READ_WRITE as SQLUINTEGER)
    );
    let set_before = report_count(&sidecar.reported(), "request set_attribute");
    let get_before = report_count(&sidecar.reported(), "request get_attribute");
    assert_eq!(
        set_attribute(dbc, SQL_ATTR_ACCESS_MODE, SQL_MODE_READ_ONLY),
        SQL_SUCCESS
    );
    assert_eq!(
        report_count(&sidecar.reported(), "request set_attribute"),
        set_before + 1
    );
    assert_eq!(
        get_uinteger(dbc, SQL_ATTR_ACCESS_MODE),
        (SQL_SUCCESS, SQL_MODE_READ_ONLY as SQLUINTEGER)
    );
    assert_eq!(
        report_count(&sidecar.reported(), "request get_attribute"),
        get_before + 1
    );
    assert_eq!(set_attribute(dbc, SQL_ATTR_ACCESS_MODE, 99), SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_DBC, dbc, "HY024", "invalid access mode");

    // The timeouts store and read back; a negative value leaves the prior
    // value in place.
    assert_eq!(set_attribute(dbc, SQL_ATTR_LOGIN_TIMEOUT, 30), SQL_SUCCESS);
    assert_eq!(get_uinteger(dbc, SQL_ATTR_LOGIN_TIMEOUT), (SQL_SUCCESS, 30));
    assert_eq!(
        set_attribute(dbc, SQL_ATTR_CONNECTION_TIMEOUT, 45),
        SQL_SUCCESS
    );
    assert_eq!(
        set_attribute(dbc, SQL_ATTR_CONNECTION_TIMEOUT, -1),
        SQL_ERROR
    );
    expect_sqlstate(SQL_HANDLE_DBC, dbc, "HY024", "negative connection timeout");
    assert_eq!(
        get_uinteger(dbc, SQL_ATTR_CONNECTION_TIMEOUT),
        (SQL_SUCCESS, 45)
    );

    // Under SQL_TC_NONE autocommit off warns 01S02 and stays ON; an invalid
    // value is HY024. Transaction isolation accepts only its supported value.
    assert_eq!(
        set_attribute(dbc, SQL_ATTR_AUTOCOMMIT, SQL_AUTOCOMMIT_OFF),
        SQL_SUCCESS_WITH_INFO
    );
    expect_sqlstate(SQL_HANDLE_DBC, dbc, "01S02", "autocommit off");
    assert_eq!(set_attribute(dbc, SQL_ATTR_AUTOCOMMIT, 99), SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_DBC, dbc, "HY024", "invalid autocommit");
    assert_eq!(
        get_uinteger(dbc, SQL_ATTR_AUTOCOMMIT),
        (SQL_SUCCESS, SQL_AUTOCOMMIT_ON as SQLUINTEGER)
    );
    for value in [
        SQL_TXN_READ_UNCOMMITTED,
        SQL_TXN_REPEATABLE_READ,
        SQL_TXN_SERIALIZABLE,
    ] {
        assert_eq!(
            set_attribute(dbc, SQL_ATTR_TXN_ISOLATION, value),
            SQL_ERROR,
            "isolation {value}"
        );
        expect_sqlstate(SQL_HANDLE_DBC, dbc, "HYC00", "unsupported isolation");
    }
    assert_eq!(set_attribute(dbc, SQL_ATTR_TXN_ISOLATION, 99), SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_DBC, dbc, "HY024", "invalid isolation");
    assert_eq!(
        get_uinteger(dbc, SQL_ATTR_TXN_ISOLATION),
        (SQL_SUCCESS, SQL_TXN_READ_COMMITTED as SQLUINTEGER)
    );

    // Async enable is host-owned: OFF/ON round-trip, any other value is HY024
    // and leaves the stored value unchanged; disconnect behavior accepts only
    // its default value.
    assert_eq!(
        set_attribute(dbc, SQL_ATTR_ASYNC_ENABLE, SQL_ASYNC_ENABLE_ON),
        SQL_SUCCESS
    );
    assert_eq!(
        get_uinteger(dbc, SQL_ATTR_ASYNC_ENABLE),
        (SQL_SUCCESS, SQL_ASYNC_ENABLE_ON as SQLUINTEGER)
    );
    assert_eq!(set_attribute(dbc, SQL_ATTR_ASYNC_ENABLE, 2), SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_DBC, dbc, "HY024", "invalid async enable");
    assert_eq!(
        get_uinteger(dbc, SQL_ATTR_ASYNC_ENABLE),
        (SQL_SUCCESS, SQL_ASYNC_ENABLE_ON as SQLUINTEGER)
    );
    assert_eq!(
        set_attribute(dbc, SQL_ATTR_ASYNC_ENABLE, SQL_ASYNC_ENABLE_OFF),
        SQL_SUCCESS
    );
    assert_eq!(
        get_uinteger(dbc, SQL_ATTR_ASYNC_ENABLE),
        (SQL_SUCCESS, SQL_ASYNC_ENABLE_OFF as SQLUINTEGER)
    );
    assert_eq!(
        set_attribute(
            dbc,
            SQL_ATTR_DISCONNECT_BEHAVIOR,
            SQL_DRIVER_PROMPT as isize
        ),
        SQL_ERROR
    );
    expect_sqlstate(SQL_HANDLE_DBC, dbc, "HYC00", "disconnect prompt");
    assert_eq!(
        set_attribute(dbc, SQL_ATTR_DISCONNECT_BEHAVIOR, 99),
        SQL_ERROR
    );
    expect_sqlstate(SQL_HANDLE_DBC, dbc, "HY024", "invalid disconnect behavior");
    assert_eq!(
        get_uinteger(dbc, SQL_ATTR_DISCONNECT_BEHAVIOR),
        (SQL_SUCCESS, SQL_DRIVER_NOPROMPT as SQLUINTEGER)
    );

    // AUTO_IPD is read-only and reports 0.
    assert_eq!(set_attribute(dbc, SQL_ATTR_AUTO_IPD, 0), SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_DBC, dbc, "HY092", "read-only auto IPD");
    assert_eq!(get_uinteger(dbc, SQL_ATTR_AUTO_IPD), (SQL_SUCCESS, 0));

    // METADATA_ID is a forwarded connection attribute: default 0, 1/0
    // round-trip through the sidecar, HY024 on any other value leaving the
    // stored value unchanged.
    assert_eq!(get_uinteger(dbc, SQL_ATTR_METADATA_ID), (SQL_SUCCESS, 0));
    let set_before = report_count(&sidecar.reported(), "request set_attribute");
    let get_before = report_count(&sidecar.reported(), "request get_attribute");
    assert_eq!(set_attribute(dbc, SQL_ATTR_METADATA_ID, 1), SQL_SUCCESS);
    assert_eq!(
        report_count(&sidecar.reported(), "request set_attribute"),
        set_before + 1
    );
    assert_eq!(get_uinteger(dbc, SQL_ATTR_METADATA_ID), (SQL_SUCCESS, 1));
    assert_eq!(
        report_count(&sidecar.reported(), "request get_attribute"),
        get_before + 1
    );
    for invalid in [2, -1] {
        assert_eq!(
            set_attribute(dbc, SQL_ATTR_METADATA_ID, invalid),
            SQL_ERROR,
            "metadata id value {invalid}"
        );
        expect_sqlstate(SQL_HANDLE_DBC, dbc, "HY024", "invalid metadata id value");
        assert_eq!(get_uinteger(dbc, SQL_ATTR_METADATA_ID), (SQL_SUCCESS, 1));
    }
    assert_eq!(set_attribute(dbc, SQL_ATTR_METADATA_ID, 0), SQL_SUCCESS);
    assert_eq!(get_uinteger(dbc, SQL_ATTR_METADATA_ID), (SQL_SUCCESS, 0));

    // The Driver Manager's attributes are HYC00 on set and get.
    for attribute in [
        SQL_ATTR_TRACE,
        SQL_ATTR_TRACEFILE,
        SQL_ATTR_TRANSLATE_LIB,
        SQL_ATTR_TRANSLATE_OPTION,
        SQL_ATTR_ODBC_CURSORS,
        SQL_ATTR_ENLIST_IN_DTC,
        SQL_ATTR_ENLIST_IN_XA,
    ] {
        assert_eq!(
            set_attribute(dbc, attribute, 0),
            SQL_ERROR,
            "set {attribute}"
        );
        expect_sqlstate(SQL_HANDLE_DBC, dbc, "HYC00", "managed attribute");
        assert_eq!(get_uinteger(dbc, attribute).0, SQL_ERROR, "get {attribute}");
        expect_sqlstate(SQL_HANDLE_DBC, dbc, "HYC00", "managed attribute get");
    }

    // An unknown identifier and a statement-only id at connection scope are
    // HY092 on set and get.
    for attribute in [9999, SQL_ATTR_QUERY_TIMEOUT] {
        assert_eq!(set_attribute(dbc, attribute, 0), SQL_ERROR);
        expect_sqlstate(SQL_HANDLE_DBC, dbc, "HY092", "unknown connection attribute");
        assert_eq!(get_uinteger(dbc, attribute).0, SQL_ERROR);
        expect_sqlstate(
            SQL_HANDLE_DBC,
            dbc,
            "HY092",
            "unknown connection attribute get",
        );
    }

    assert_eq!(disconnect(dbc), SQL_SUCCESS);
    assert_eq!(free_handle(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
    assert_eq!(free_handle(SQL_HANDLE_ENV, env), SQL_SUCCESS);
}

/// Forwarded values set before `SQLDriverConnect` survive `SQLDisconnect`, and
/// each connection has its own store.
#[test]
fn connection_attributes_before_connect_and_after_disconnect() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let env = alloc_env();
    let first = alloc_connect(env);
    let second = alloc_connect(env);

    assert_eq!(
        set_attribute(first, SQL_ATTR_ACCESS_MODE, SQL_MODE_READ_ONLY),
        SQL_SUCCESS
    );
    assert_eq!(
        get_uinteger(first, SQL_ATTR_ACCESS_MODE),
        (SQL_SUCCESS, SQL_MODE_READ_ONLY as SQLUINTEGER)
    );
    assert_eq!(get_uinteger(first, SQL_ATTR_METADATA_ID), (SQL_SUCCESS, 0));
    assert_eq!(set_attribute(first, SQL_ATTR_METADATA_ID, 1), SQL_SUCCESS);
    assert_eq!(get_uinteger(first, SQL_ATTR_METADATA_ID), (SQL_SUCCESS, 1));
    // The second, never-connected connection has an independent store.
    assert_eq!(
        get_uinteger(second, SQL_ATTR_ACCESS_MODE),
        (SQL_SUCCESS, SQL_MODE_READ_WRITE as SQLUINTEGER)
    );
    assert_eq!(get_uinteger(second, SQL_ATTR_METADATA_ID), (SQL_SUCCESS, 0));

    connect_dbc(first);
    assert_eq!(disconnect(first), SQL_SUCCESS);
    // The stored values persist across connect and disconnect.
    assert_eq!(
        get_uinteger(first, SQL_ATTR_ACCESS_MODE),
        (SQL_SUCCESS, SQL_MODE_READ_ONLY as SQLUINTEGER)
    );
    assert_eq!(get_uinteger(first, SQL_ATTR_METADATA_ID), (SQL_SUCCESS, 1));
    assert_eq!(
        get_uinteger(second, SQL_ATTR_ACCESS_MODE),
        (SQL_SUCCESS, SQL_MODE_READ_WRITE as SQLUINTEGER)
    );
    assert_eq!(get_uinteger(second, SQL_ATTR_METADATA_ID), (SQL_SUCCESS, 0));

    assert_eq!(free_handle(SQL_HANDLE_DBC, first), SQL_SUCCESS);
    assert_eq!(free_handle(SQL_HANDLE_DBC, second), SQL_SUCCESS);
    assert_eq!(free_handle(SQL_HANDLE_ENV, env), SQL_SUCCESS);
}

/// `SQL_ATTR_CONNECTION_DEAD` is answered by the host and sends no frame.
#[test]
fn connection_attributes_connection_dead_is_host_owned() {
    let sidecar = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let env = alloc_env();
    let dbc = alloc_connect(env);

    let set_before = report_count(&sidecar.reported(), "request set_attribute");
    let get_before = report_count(&sidecar.reported(), "request get_attribute");
    // An allocated-but-unconnected DBC reports dead.
    assert_eq!(
        get_uinteger(dbc, SQL_ATTR_CONNECTION_DEAD),
        (SQL_SUCCESS, SQL_CD_TRUE as SQLUINTEGER)
    );
    assert_eq!(set_attribute(dbc, SQL_ATTR_CONNECTION_DEAD, 0), SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_DBC, dbc, "HY092", "read-only connection dead");

    connect_dbc(dbc);
    assert_eq!(
        get_uinteger(dbc, SQL_ATTR_CONNECTION_DEAD),
        (SQL_SUCCESS, SQL_CD_FALSE as SQLUINTEGER)
    );
    assert_eq!(disconnect(dbc), SQL_SUCCESS);
    assert_eq!(
        get_uinteger(dbc, SQL_ATTR_CONNECTION_DEAD),
        (SQL_SUCCESS, SQL_CD_TRUE as SQLUINTEGER)
    );

    assert_eq!(
        report_count(&sidecar.reported(), "request set_attribute"),
        set_before,
        "the read-only set sends no frame"
    );
    assert_eq!(
        report_count(&sidecar.reported(), "request get_attribute"),
        get_before,
        "the host-owned get sends no frame"
    );

    assert_eq!(free_handle(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
    assert_eq!(free_handle(SQL_HANDLE_ENV, env), SQL_SUCCESS);
}

/// A sidecar rejection of a host-legal forwarded value is mapped from the
/// reply, proving the host does not pre-check it (ADR 0012 decision 5).
#[test]
fn connection_attributes_sidecar_failure_is_mapped() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    config.set_mode("set-attribute-fail");
    config.set_env("MOCK_SIDECAR_SQLSTATE", "42000");
    config.set_env(
        "MOCK_SIDECAR_MESSAGE",
        "mock connection attribute rejection",
    );
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect_dbc(dbc);
    assert_eq!(
        set_attribute(dbc, SQL_ATTR_ACCESS_MODE, SQL_MODE_READ_ONLY),
        SQL_ERROR
    );
    expect_sqlstate(SQL_HANDLE_DBC, dbc, "42000", "set_attribute failure");
    assert!(
        diagnostics(SQL_HANDLE_DBC, dbc).contains("mock connection attribute rejection"),
        "the sidecar's message is reported"
    );
    assert_eq!(disconnect(dbc), SQL_SUCCESS);
    assert_eq!(free_handle(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
    assert_eq!(free_handle(SQL_HANDLE_ENV, env), SQL_SUCCESS);

    config.set_mode("get-attribute-fail");
    config.set_env("MOCK_SIDECAR_SQLSTATE", "HY096");
    config.set_env(
        "MOCK_SIDECAR_MESSAGE",
        "mock connection attribute get rejection",
    );
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect_dbc(dbc);
    assert_eq!(get_uinteger(dbc, SQL_ATTR_ACCESS_MODE).0, SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_DBC, dbc, "HY096", "get_attribute failure");
    assert!(
        diagnostics(SQL_HANDLE_DBC, dbc).contains("mock connection attribute get rejection"),
        "the sidecar's message is reported on get"
    );
    assert_eq!(disconnect(dbc), SQL_SUCCESS);
    assert_eq!(free_handle(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
    assert_eq!(free_handle(SQL_HANDLE_ENV, env), SQL_SUCCESS);
}

/// A sidecar that dies during a forwarded connection attribute call is `08S01`
/// and shuts the sidecar down.
#[test]
fn connection_attributes_transport_failure() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    config.set_mode("die-after-connect");
    let env = alloc_env();
    let pid = config.read_pid();
    let dbc = alloc_connect(env);
    connect_dbc(dbc);
    assert_eq!(
        set_attribute(dbc, SQL_ATTR_ACCESS_MODE, SQL_MODE_READ_ONLY),
        SQL_ERROR
    );
    expect_sqlstate(SQL_HANDLE_DBC, dbc, "08S01", "attribute transport failure");
    assert!(
        process_exited(pid),
        "an attribute transport failure must shut the sidecar down"
    );
    assert_eq!(free_handle(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
    assert_eq!(free_handle(SQL_HANDLE_ENV, env), SQL_SUCCESS);
}

/// Null, wrong-type, and freed DBC handles are `SQL_INVALID_HANDLE` with no
/// diagnostic.
#[test]
fn connection_attributes_invalid_handles() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    let env = alloc_env();
    let dbc = alloc_connect(env);

    // SAFETY: the null handle is not a token the registry knows.
    assert_eq!(
        unsafe {
            SQLSetConnectAttr(
                std::ptr::null_mut(),
                SQL_ATTR_ACCESS_MODE,
                SQL_MODE_READ_ONLY as SQLPOINTER,
                0,
            )
        },
        SQL_INVALID_HANDLE
    );
    // SAFETY: the environment handle is a live token of the wrong type, which
    // is not in the connection registry.
    assert_eq!(
        unsafe {
            SQLSetConnectAttr(
                env,
                SQL_ATTR_ACCESS_MODE,
                SQL_MODE_READ_ONLY as SQLPOINTER,
                0,
            )
        },
        SQL_INVALID_HANDLE
    );
    let mut value: SQLUINTEGER = 0;
    let mut length: SQLINTEGER = 0;
    // SAFETY: the environment handle is a live token of the wrong type.
    assert_eq!(
        unsafe {
            SQLGetConnectAttr(
                env,
                SQL_ATTR_ACCESS_MODE,
                std::ptr::addr_of_mut!(value).cast(),
                std::mem::size_of::<SQLUINTEGER>() as SQLINTEGER,
                &mut length,
            )
        },
        SQL_INVALID_HANDLE
    );

    // A freed connection handle is invalid for both.
    assert_eq!(free_handle(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
    assert_eq!(
        set_attribute(dbc, SQL_ATTR_ACCESS_MODE, SQL_MODE_READ_ONLY),
        SQL_INVALID_HANDLE
    );
    assert_eq!(
        get_uinteger(dbc, SQL_ATTR_ACCESS_MODE).0,
        SQL_INVALID_HANDLE
    );

    assert_eq!(free_handle(SQL_HANDLE_ENV, env), SQL_SUCCESS);
}

/// Transaction mode (ADR 0036): the mock advertises `supports_transactions`,
/// accepts `SQL_AUTOCOMMIT_OFF`, opens a transaction on execute, and answers
/// `25000` on disconnect until `SQLEndTran` ends it.
#[test]
fn connection_attributes_transaction_mode() {
    let config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));
    config.set_env("MOCK_SIDECAR_TRANSACTIONS", "1");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect_dbc(dbc);

    // The transaction capability is advertised and SQL_TXN_CAPABLE reports DML.
    let (return_code, buffer, _) = get_info(
        dbc,
        SQL_TXN_CAPABLE,
        std::mem::size_of::<SQLUSMALLINT>() as SQLSMALLINT,
        false,
    );
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(
        SQLUSMALLINT::from_ne_bytes([buffer[0], buffer[1]]),
        SQL_TC_DML
    );

    // Autocommit defaults to ON and can be switched OFF in transaction mode.
    assert_eq!(
        get_uinteger(dbc, SQL_ATTR_AUTOCOMMIT),
        (SQL_SUCCESS, SQL_AUTOCOMMIT_ON as SQLUINTEGER)
    );
    assert_eq!(
        set_attribute(dbc, SQL_ATTR_AUTOCOMMIT, SQL_AUTOCOMMIT_OFF),
        SQL_SUCCESS
    );
    assert_eq!(
        get_uinteger(dbc, SQL_ATTR_AUTOCOMMIT),
        (SQL_SUCCESS, SQL_AUTOCOMMIT_OFF as SQLUINTEGER)
    );

    // READ_COMMITTED is accepted; the other defined levels are HYC00.
    assert_eq!(
        set_attribute(dbc, SQL_ATTR_TXN_ISOLATION, SQL_TXN_READ_COMMITTED),
        SQL_SUCCESS
    );
    assert_eq!(
        get_uinteger(dbc, SQL_ATTR_TXN_ISOLATION),
        (SQL_SUCCESS, SQL_TXN_READ_COMMITTED as SQLUINTEGER)
    );
    assert_eq!(
        set_attribute(dbc, SQL_ATTR_TXN_ISOLATION, SQL_TXN_SERIALIZABLE),
        SQL_ERROR
    );
    expect_sqlstate(SQL_HANDLE_DBC, dbc, "HYC00", "serializable isolation");

    // With no transaction open, SQLEndTran is a forwarded success.
    assert_eq!(end_tran(SQL_HANDLE_DBC, dbc, SQL_COMMIT), SQL_SUCCESS);

    // A successful execute in manual-commit mode opens a transaction.
    let (stmt_return, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(stmt_return, SQL_SUCCESS);
    let mut query = b"select customer_id from customers\0".to_vec();
    assert_eq!(
        exec_direct(stmt, Some(query.as_mut_slice()), SQL_NTS.into()),
        SQL_SUCCESS
    );
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);
    assert_eq!(free_handle(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);

    // Isolation cannot change while a transaction is open.
    assert_eq!(
        set_attribute(dbc, SQL_ATTR_TXN_ISOLATION, SQL_TXN_READ_COMMITTED),
        SQL_ERROR
    );
    expect_sqlstate(SQL_HANDLE_DBC, dbc, "HY011", "isolation in transaction");

    // Disconnect with an incomplete transaction is 25000 and keeps the
    // connection open.
    assert_eq!(disconnect(dbc), SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_DBC, dbc, "25000", "incomplete transaction");
    assert!(
        diagnostics(SQL_HANDLE_DBC, dbc).contains("An incomplete transaction is active"),
        "the sidecar's message is reported"
    );
    assert_eq!(
        get_uinteger(dbc, SQL_ATTR_CONNECTION_DEAD),
        (SQL_SUCCESS, SQL_CD_FALSE as SQLUINTEGER)
    );

    // Rollback ends the transaction; disconnect then succeeds.
    assert_eq!(end_tran(SQL_HANDLE_DBC, dbc, SQL_ROLLBACK), SQL_SUCCESS);
    assert_eq!(disconnect(dbc), SQL_SUCCESS);

    // Reconnect: the successful disconnect reset autocommit to ON.
    connect_dbc(dbc);
    assert_eq!(
        get_uinteger(dbc, SQL_ATTR_AUTOCOMMIT),
        (SQL_SUCCESS, SQL_AUTOCOMMIT_ON as SQLUINTEGER)
    );

    // Switching autocommit ON commits the open transaction.
    assert_eq!(
        set_attribute(dbc, SQL_ATTR_AUTOCOMMIT, SQL_AUTOCOMMIT_OFF),
        SQL_SUCCESS
    );
    let (stmt_return, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(stmt_return, SQL_SUCCESS);
    let mut query = b"select customer_id from customers\0".to_vec();
    assert_eq!(
        exec_direct(stmt, Some(query.as_mut_slice()), SQL_NTS.into()),
        SQL_SUCCESS
    );
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);
    assert_eq!(free_handle(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
    assert_eq!(
        set_attribute(dbc, SQL_ATTR_AUTOCOMMIT, SQL_AUTOCOMMIT_ON),
        SQL_SUCCESS
    );
    assert_eq!(
        get_uinteger(dbc, SQL_ATTR_AUTOCOMMIT),
        (SQL_SUCCESS, SQL_AUTOCOMMIT_ON as SQLUINTEGER)
    );
    assert_eq!(disconnect(dbc), SQL_SUCCESS);

    // A bad completion type is HY012; an ENV with no eligible connection is a
    // local success.
    assert_eq!(end_tran(SQL_HANDLE_DBC, dbc, 99), SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_DBC, dbc, "HY012", "bad completion type");
    assert_eq!(end_tran(SQL_HANDLE_ENV, env, SQL_COMMIT), SQL_SUCCESS);

    // ENV scope forwards to the connected manual-commit connection.
    connect_dbc(dbc);
    assert_eq!(
        set_attribute(dbc, SQL_ATTR_AUTOCOMMIT, SQL_AUTOCOMMIT_OFF),
        SQL_SUCCESS
    );
    let (stmt_return, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(stmt_return, SQL_SUCCESS);
    let mut query = b"select customer_id from customers\0".to_vec();
    assert_eq!(
        exec_direct(stmt, Some(query.as_mut_slice()), SQL_NTS.into()),
        SQL_SUCCESS
    );
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);
    assert_eq!(free_handle(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
    assert_eq!(end_tran(SQL_HANDLE_ENV, env, SQL_COMMIT), SQL_SUCCESS);
    assert_eq!(disconnect(dbc), SQL_SUCCESS);

    assert_eq!(free_handle(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
    assert_eq!(free_handle(SQL_HANDLE_ENV, env), SQL_SUCCESS);
}
