#![allow(non_snake_case)]
// ABI test binaries are test-only; clippy's test allowances do not cover
// helper functions outside `#[test]`, and the DLL calls are raw C ABI.
#![allow(clippy::expect_used, clippy::panic, clippy::undocumented_unsafe_blocks)]
#![allow(clippy::too_many_lines)]

mod common;

use common::*;

/// A catalog call inherits the connection-level `SQL_TRUE`; a statement-level
/// override beats it in both directions and stays fixed when the connection
/// changes.
#[test]
fn metadata_id_scope_inherit_and_override_in_catalog() {
    let mock = mock_sidecar_path();
    assert!(
        mock.is_file(),
        "mock sidecar is not built at {}; run `cargo build -p flex-odbc-test-harness`",
        mock.display()
    );
    let _config = DriverConfigFixture::with_sidecar(mock.as_path());
    let library = library();

    // SAFETY: symbols resolved with the signatures the driver exports.
    let alloc: Symbol<'_, AllocHandleFn> =
        unsafe { library.get(b"SQLAllocHandle\0") }.expect("SQLAllocHandle");
    let free: Symbol<'_, FreeHandleFn> =
        unsafe { library.get(b"SQLFreeHandle\0") }.expect("SQLFreeHandle");
    let set_env_attr: Symbol<'_, SetEnvAttrFn> =
        unsafe { library.get(b"SQLSetEnvAttr\0") }.expect("SQLSetEnvAttr");
    let driver_connect: Symbol<'_, DriverConnectFn> =
        unsafe { library.get(b"SQLDriverConnect\0") }.expect("SQLDriverConnect");
    let disconnect: Symbol<'_, DisconnectFn> =
        unsafe { library.get(b"SQLDisconnect\0") }.expect("SQLDisconnect");
    let tables: Symbol<'_, TablesFn> = unsafe { library.get(b"SQLTables\0") }.expect("SQLTables");
    let fetch: Symbol<'_, FetchFn> = unsafe { library.get(b"SQLFetch\0") }.expect("SQLFetch");
    let get_data: Symbol<'_, GetDataFn> =
        unsafe { library.get(b"SQLGetData\0") }.expect("SQLGetData");
    let close_cursor: Symbol<'_, CloseCursorFn> =
        unsafe { library.get(b"SQLCloseCursor\0") }.expect("SQLCloseCursor");
    let set_stmt_attr: Symbol<'_, SetAttrFn> =
        unsafe { library.get(b"SQLSetStmtAttr\0") }.expect("SQLSetStmtAttr");
    let set_connect_attr: Symbol<'_, SetAttrFn> =
        unsafe { library.get(b"SQLSetConnectAttr\0") }.expect("SQLSetConnectAttr");

    let mut env: SqlHandle = std::ptr::null_mut();
    let mut dbc: SqlHandle = std::ptr::null_mut();
    let mut stmt: SqlHandle = std::ptr::null_mut();
    let mut second: SqlHandle = std::ptr::null_mut();

    // SAFETY: the driver owns whatever it allocates and we free it below.
    unsafe {
        assert_eq!(
            alloc(SQL_HANDLE_ENV, std::ptr::null_mut(), &mut env),
            SQL_SUCCESS
        );
        assert_eq!(
            set_env_attr(env, SQL_ATTR_ODBC_VERSION, 3usize as *mut c_void, 0),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_DBC, env, &mut dbc), SQL_SUCCESS);

        let mut input = b"DSN=mock;\0".to_vec();
        let mut output = [0u8; 128];
        let mut output_length: i16 = 0;
        assert_eq!(
            driver_connect(
                dbc,
                std::ptr::null_mut(),
                input.as_mut_ptr(),
                -3,
                output.as_mut_ptr(),
                output.len() as i16,
                &mut output_length,
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut stmt), SQL_SUCCESS);

        let read_row = |stmt: SqlHandle| -> [Option<String>; 5] {
            let mut row: [Option<String>; 5] = [None, None, None, None, None];
            for (index, column) in (1_u16..=5).enumerate() {
                let mut buffer = [0u8; 64];
                let mut indicator: isize = 0;
                // SAFETY: live statement and writable buffers.
                assert_eq!(
                    get_data(
                        stmt,
                        column,
                        SQL_C_CHAR,
                        buffer.as_mut_ptr() as *mut c_void,
                        buffer.len() as isize,
                        &mut indicator,
                    ),
                    SQL_SUCCESS
                );
                row[index] = if indicator == SQL_NULL_DATA {
                    None
                } else {
                    let length = usize::try_from(indicator).expect("text length");
                    Some(String::from_utf8(buffer[..length].to_vec()).expect("utf8"))
                };
            }
            row
        };

        let expected = |name: &str| {
            [
                Some("flex_odbc_test".to_owned()),
                Some("dbo".to_owned()),
                Some(name.to_owned()),
                Some("TABLE".to_owned()),
                None,
            ]
        };

        let rows = |stmt: SqlHandle, catalog: &[u8], schema: &[u8], table: &[u8]| {
            let mut catalog = catalog.to_vec();
            let mut schema = schema.to_vec();
            let mut table = table.to_vec();
            catalog.push(0);
            schema.push(0);
            table.push(0);
            assert_eq!(
                (tables)(
                    stmt,
                    catalog.as_mut_ptr(),
                    -3,
                    schema.as_mut_ptr(),
                    -3,
                    table.as_mut_ptr(),
                    -3,
                    std::ptr::null_mut(),
                    0,
                ),
                SQL_SUCCESS
            );
            let mut rows = Vec::new();
            loop {
                match fetch(stmt) {
                    SQL_SUCCESS => rows.push(read_row(stmt)),
                    SQL_NO_DATA => break,
                    other => panic!("SQLFetch returned {other}"),
                }
            }
            assert_eq!(close_cursor(stmt), SQL_SUCCESS);
            rows
        };

        // Inherit connection-level SQL_TRUE.
        assert_eq!(
            set_connect_attr(
                dbc,
                SQL_ATTR_METADATA_ID,
                SQL_METADATA_ID_ON as *mut c_void,
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(
            rows(stmt, b"FLEX_ODBC_TEST", b"DBO", b"CUSTOMERS"),
            [expected("customers")]
        );

        // Statement-level SQL_FALSE overrides it and keeps pattern matching.
        assert_eq!(
            set_stmt_attr(stmt, SQL_ATTR_METADATA_ID, std::ptr::null_mut(), 0),
            SQL_SUCCESS
        );
        assert_eq!(
            rows(stmt, b"flex_odbc_test", b"dbo", b"order_"),
            [expected("orders")]
        );

        // A later connection change does not change the overridden statement.
        assert_eq!(
            set_connect_attr(dbc, SQL_ATTR_METADATA_ID, std::ptr::null_mut(), 0),
            SQL_SUCCESS
        );
        assert_eq!(
            rows(stmt, b"flex_odbc_test", b"dbo", b"order_"),
            [expected("orders")]
        );

        // A statement-level SQL_TRUE overrides a SQL_FALSE connection.
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut second), SQL_SUCCESS);
        assert_eq!(
            set_stmt_attr(
                second,
                SQL_ATTR_METADATA_ID,
                SQL_METADATA_ID_ON as *mut c_void,
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(
            rows(second, b"FLEX_ODBC_TEST", b"DBO", b"CUSTOMERS"),
            [expected("customers")]
        );

        assert_eq!(free(SQL_HANDLE_STMT, second), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
        assert_eq!(disconnect(dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }
}

/// Representative wide form (`SQLPrimaryKeysW`) under `SQL_TRUE`: UTF-16LE
/// identifiers fold case-insensitively with trailing spaces, delimited values
/// are case-sensitive literals, `%` is literal, `NameLength3` counts
/// `SQLWCHAR` units, and a null identifier is `HY009`.
#[test]
fn wide_metadata_id_true_identifier_semantics() {
    let mock = mock_sidecar_path();
    assert!(
        mock.is_file(),
        "mock sidecar is not built at {}; run `cargo build -p flex-odbc-test-harness`",
        mock.display()
    );
    let _config = DriverConfigFixture::with_sidecar(mock.as_path());
    let library = library();

    // SAFETY: symbols resolved with the signatures the driver exports.
    let alloc: Symbol<'_, AllocHandleFn> =
        unsafe { library.get(b"SQLAllocHandle\0") }.expect("SQLAllocHandle");
    let free: Symbol<'_, FreeHandleFn> =
        unsafe { library.get(b"SQLFreeHandle\0") }.expect("SQLFreeHandle");
    let set_env_attr: Symbol<'_, SetEnvAttrFn> =
        unsafe { library.get(b"SQLSetEnvAttr\0") }.expect("SQLSetEnvAttr");
    let get_diag_rec: Symbol<'_, GetDiagRecFn> =
        unsafe { library.get(b"SQLGetDiagRec\0") }.expect("SQLGetDiagRec");
    let driver_connect: Symbol<'_, DriverConnectFn> =
        unsafe { library.get(b"SQLDriverConnect\0") }.expect("SQLDriverConnect");
    let disconnect: Symbol<'_, DisconnectFn> =
        unsafe { library.get(b"SQLDisconnect\0") }.expect("SQLDisconnect");
    let primary_keys_w: Symbol<'_, PrimaryKeysWFn> =
        unsafe { library.get(b"SQLPrimaryKeysW\0") }.expect("SQLPrimaryKeysW");
    let fetch: Symbol<'_, FetchFn> = unsafe { library.get(b"SQLFetch\0") }.expect("SQLFetch");
    let get_data: Symbol<'_, GetDataFn> =
        unsafe { library.get(b"SQLGetData\0") }.expect("SQLGetData");
    let close_cursor: Symbol<'_, CloseCursorFn> =
        unsafe { library.get(b"SQLCloseCursor\0") }.expect("SQLCloseCursor");
    let set_stmt_attr: Symbol<'_, SetAttrFn> =
        unsafe { library.get(b"SQLSetStmtAttr\0") }.expect("SQLSetStmtAttr");

    let mut env: SqlHandle = std::ptr::null_mut();
    let mut dbc: SqlHandle = std::ptr::null_mut();
    let mut stmt: SqlHandle = std::ptr::null_mut();

    // SAFETY: the driver owns whatever it allocates and we free it below.
    unsafe {
        assert_eq!(
            alloc(SQL_HANDLE_ENV, std::ptr::null_mut(), &mut env),
            SQL_SUCCESS
        );
        assert_eq!(
            set_env_attr(env, SQL_ATTR_ODBC_VERSION, 3usize as *mut c_void, 0),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_DBC, env, &mut dbc), SQL_SUCCESS);

        let mut input = b"DSN=mock;\0".to_vec();
        let mut output = [0u8; 128];
        let mut output_length: i16 = 0;
        assert_eq!(
            driver_connect(
                dbc,
                std::ptr::null_mut(),
                input.as_mut_ptr(),
                -3,
                output.as_mut_ptr(),
                output.len() as i16,
                &mut output_length,
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut stmt), SQL_SUCCESS);
        assert_eq!(
            set_stmt_attr(
                stmt,
                SQL_ATTR_METADATA_ID,
                SQL_METADATA_ID_ON as *mut c_void,
                0,
            ),
            SQL_SUCCESS
        );

        let read_text = |statement: SqlHandle, column: u16| -> String {
            let mut buffer = [0u8; 64];
            let mut indicator: isize = 0;
            // SAFETY: live statement and writable buffers.
            assert_eq!(
                get_data(
                    statement,
                    column,
                    SQL_C_CHAR,
                    buffer.as_mut_ptr() as *mut c_void,
                    buffer.len() as isize,
                    &mut indicator,
                ),
                SQL_SUCCESS
            );
            let length = usize::try_from(indicator).expect("text length");
            String::from_utf8(buffer[..length].to_vec()).expect("utf8")
        };

        let call =
            |catalog: Option<&str>, schema: Option<&str>, table: &str, length: i16| -> SqlReturn {
                let mut catalog = catalog.map(wide);
                let mut schema = schema.map(wide);
                let mut table = wide(table);
                let (catalog_ptr, catalog_len) = match catalog.as_mut() {
                    Some(buffer) => (buffer.as_mut_ptr(), -3_i16),
                    None => (std::ptr::null_mut(), 0_i16),
                };
                let (schema_ptr, schema_len) = match schema.as_mut() {
                    Some(buffer) => (buffer.as_mut_ptr(), -3_i16),
                    None => (std::ptr::null_mut(), 0_i16),
                };
                primary_keys_w(
                    stmt,
                    catalog_ptr,
                    catalog_len,
                    schema_ptr,
                    schema_len,
                    table.as_mut_ptr(),
                    length,
                )
            };

        // Folding, trailing spaces, and UTF-16LE input.
        assert_eq!(
            call(Some("FLEX_ODBC_TEST  "), Some("DBO  "), "CUSTOMERS  ", -3,),
            SQL_SUCCESS
        );
        assert_eq!(fetch(stmt), SQL_SUCCESS);
        assert_eq!(read_text(stmt, 3), "customers");
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // Delimited identifiers are case-sensitive literals.
        assert_eq!(
            call(
                Some("\"flex_odbc_test\""),
                Some("\"dbo\""),
                "\"customers\"",
                -3,
            ),
            SQL_SUCCESS
        );
        assert_eq!(fetch(stmt), SQL_SUCCESS);
        assert_eq!(read_text(stmt, 3), "customers");
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        assert_eq!(
            call(
                Some("\"FLEX_ODBC_TEST\""),
                Some("\"dbo\""),
                "\"customers\"",
                -3,
            ),
            SQL_SUCCESS
        );
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // `%` in TableName is literal, not a wildcard.
        assert_eq!(
            call(Some("flex_odbc_test"), Some("dbo"), "%", -3),
            SQL_SUCCESS
        );
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // NameLength3 counts SQLWCHAR units: 9 selects "CUSTOMERS".
        assert_eq!(
            call(Some("flex_odbc_test"), Some("dbo"), "CUSTOMERS", 9),
            SQL_SUCCESS
        );
        assert_eq!(fetch(stmt), SQL_SUCCESS);
        assert_eq!(read_text(stmt, 3), "customers");
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // Null CatalogName/SchemaName identifiers are HY009.
        assert_eq!(call(None, Some("dbo"), "customers", -3), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY009"
        );
        assert_eq!(
            call(Some("flex_odbc_test"), None, "customers", -3),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY009"
        );

        assert_eq!(free(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
        assert_eq!(disconnect(dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }
}
