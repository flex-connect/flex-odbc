//! SDK conformance: host-local `SQLSetConnectAttr`/`SQLGetConnectAttr`.
//!
//! These attributes send no sidecar frame. The file pins the default values,
//! the record-and-read-back attributes (`SQL_ATTR_ACCESS_MODE`,
//! `SQL_ATTR_LOGIN_TIMEOUT`, `SQL_ATTR_PACKET_SIZE`, `SQL_ATTR_QUIET_MODE`,
//! `SQL_ATTR_CURRENT_CATALOG`), the read-only `SQL_ATTR_CONNECTION_DEAD`, and
//! the reference's error mapping: an unknown attribute is `HY092`, an
//! unimplemented behavior is `HYC00`, an illegal value is `HY024`, and a stale
//! handle is `SQL_INVALID_HANDLE`.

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

#[test]
fn connection_attributes() {
    let _config = SidecarConfig::new(std::path::Path::new(env!(
        "CARGO_BIN_EXE_flex-odbc-mock-sidecar"
    )));

    let env = alloc_env();
    let dbc = alloc_connect(env);

    // --- Host-local attributes work before the connection is opened ---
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
        SQL_ERROR
    );
    expect_sqlstate(SQL_HANDLE_DBC, dbc, "HYC00", "autocommit off");
    assert_eq!(
        set_attribute(dbc, SQL_ATTR_TXN_ISOLATION, SQL_TXN_SERIALIZABLE),
        SQL_ERROR
    );
    expect_sqlstate(SQL_HANDLE_DBC, dbc, "HYC00", "serializable isolation");
    assert_eq!(
        set_attribute(dbc, SQL_ATTR_ASYNC_ENABLE, SQL_ASYNC_ENABLE_ON),
        SQL_ERROR
    );
    expect_sqlstate(SQL_HANDLE_DBC, dbc, "HYC00", "asynchronous execution");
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

    // SQL_ATTR_METADATA_ID is a defined connection attribute without an
    // implementation.
    assert_eq!(set_attribute(dbc, SQL_ATTR_METADATA_ID, 1), SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_DBC, dbc, "HYC00", "metadata id");
    assert_eq!(get_uinteger(dbc, SQL_ATTR_METADATA_ID).0, SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_DBC, dbc, "HYC00", "metadata id on get");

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
