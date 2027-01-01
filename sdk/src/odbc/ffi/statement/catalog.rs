use flex_odbc_proto::GetTypeInfoRequest;

use crate::odbc::result_set::validate_static_page;

use super::*;

/// Return information about the SQL data types the driver supports.
///
/// Shared by `SQLGetTypeInfo` (ANSI) and `SQLGetTypeInfoW`: the two signatures
/// are identical because the only argument is `DataType`, so the width changes
/// nothing.
///
/// When the sidecar advertised `HelloResponse.supports_type_info`, the call is
/// sidecar-backed: the host forwards `data_type` unchanged in a
/// `get_type_info` request and installs the backend's catalog reply verbatim
/// (ADR 0026 decision 5). Otherwise it is host-local: the driver builds its basic-type
/// catalog result set and sends nothing to the sidecar. `SQL_ALL_TYPES`
/// returns every basic type, one of the supported type codes returns that
/// type's row, and a valid ODBC SQL type the driver does not support returns
/// the same 19 columns with no rows. Any other value is `SQL_ERROR`/`HY004`.
/// An open cursor is `SQL_ERROR`/`24000` before any state change, and a stale
/// handle or disconnected connection is `SQL_INVALID_HANDLE`. A successful
/// call replaces the statement's result and clears any prepared state, so a
/// following `SQLExecute` is `SQL_ERROR`/`HY010`. The catalog is read through
/// `SQLFetch`/`SQLGetData`/`SQLNumResultCols`/`SQLDescribeCol`/`SQLColAttribute`
/// like any other result set.
fn get_type_info(statement_handle: SQLHSTMT, data_type: SQLSMALLINT) -> SQLRETURN {
    let Ok(StmtCtx { stmt_id, stmt, dbc }) = StmtCtx::resolve_connected(statement_handle) else {
        return SQL_INVALID_HANDLE;
    };
    clear_statement_diags(&stmt);
    if let Some(return_code) = active_phase_gate(&stmt) {
        return return_code;
    }

    // The reference does not permit opening a catalog cursor over an open
    // one; the check comes before any state change.
    if stmt.ensure_no_open_cursor() != SQL_SUCCESS {
        return SQL_ERROR;
    }

    // The capability decides who produces the catalog. A missing environment
    // falls through to the host-local path, whose `resolve_env` reports it.
    if type_info_sidecar_backed(&dbc) {
        return get_type_info_sidecar(&stmt, &dbc, stmt_id, data_type);
    }

    // An invalid DataType leaves the statement unchanged; a valid one
    // replaces the query state below.
    let catalog = match type_info::get_type_info(data_type) {
        Ok(catalog) => catalog,
        Err(type_info::TypeInfoError::InvalidType(_)) => {
            stmt.diags().set(
                SqlState::InvalidSqlDataType,
                0,
                format!("Invalid SQL data type: {data_type}"),
            );
            return SQL_ERROR;
        }
    };

    // A catalog call replaces the prepared query and execution state. The
    // IRD is materialized from the catalog columns so the metadata
    // functions read them like any other result.
    stmt.begin_catalog_call();
    // The row count is fixed when the result is installed: an empty initial
    // page is a zero-row result set, and a non-empty one reports "not
    // available".
    let row_count = if catalog.is_empty() {
        0
    } else {
        handles::UNKNOWN_ROW_COUNT
    };
    let env = match resolve_env(&dbc) {
        Ok(env) => env,
        Err(return_code) => return return_code,
    };
    let cursor_type = if dbc.capabilities().supports_static_cursor
        && stmt.attributes().cursor_type() == CursorType::Static
    {
        CursorType::Static
    } else {
        CursorType::ForwardOnly
    };
    let columns: Vec<crate::odbc::domain::Column> = catalog.columns();
    match catalog.into_result_set(stmt.attributes().max_rows(), cursor_type) {
        Ok(mut result_set) => {
            // The catalog was built in the host; a static cursor serves it
            // from the buffered page and never requests a sidecar snapshot.
            result_set.host_local = true;
            result_set.bookmark_mode = stmt.attributes().bookmark_mode();
            // The catalog is built host-side with known nullability.
            let installed = stmt.ird().materialize(&columns).is_ok();
            debug_assert!(installed);
            stmt.attributes()
                .substitute_for_open_cursor_with_capability(
                    cursor_type == CursorType::Static && stmt.supports_set_pos(),
                );
            stmt.install_cursor(result_set);
            stmt.mark_executed(row_count);
            SQL_SUCCESS
        }
        Err(error) => {
            let finish = |result| finish_dbc(stmt.diags(), &env, &dbc, result);
            finish(Err(OdbcError::new(
                SqlState::GeneralError,
                0,
                format!("Malformed static cursor page: {}", error.message),
            )))
        }
    }
}

/// Whether the connection's environment advertised
/// `HelloResponse.supports_type_info` (ADR 0026 decision 6).
fn type_info_sidecar_backed(dbc: &handles::Connection) -> bool {
    dbc.capabilities().supports_type_info
}

/// Run the capability-gated sidecar-backed `SQLGetTypeInfo` path (ADR 0026
/// decision 5).
///
/// The backend owns `DataType` validity and the row set, so the host does not
/// clear local state before sending: a rejected reply (`success = false`,
/// including `HY004`) leaves the statement unchanged, matching the backend's
/// unchanged state. A malformed success reply, a cancellation (`HY008`), a
/// timeout, a transport failure, or an unexpected reply clears the statement's
/// local prepared/result state because the backend may have committed.
fn get_type_info_sidecar(
    stmt: &handles::Statement,
    dbc: &handles::Connection,
    stmt_id: handles::StmtId,
    data_type: SQLSMALLINT,
) -> SQLRETURN {
    let env = match resolve_env(dbc) {
        Ok(env) => env,
        Err(return_code) => return return_code,
    };
    let statement_id = WireStmtId::from(stmt_id).get();
    let data_type = i32::from(data_type);
    // The preparing state is set only for the duration of the sidecar
    // request; the reply handlers below install the catalog result.
    let mut preparing = stmt.deferred_preparing_guard();
    let reply = env.request_with_refresh_after_enqueue(
        dbc,
        |connection_id| {
            request::Body::GetTypeInfo(GetTypeInfoRequest {
                connection_id,
                statement_id,
                data_type,
                max_rows: stmt.page_rows(),
                max_bytes: HOST_PAGE_BYTES,
            })
        },
        stmt.attributes().query_timeout(),
        || preparing.activate(),
    );
    preparing.finish();
    match reply {
        Ok(response::Body::Operation(operation)) if operation_succeeded(&operation) => {
            install_type_info_reply(stmt, dbc, &env, operation)
        }
        Ok(response::Body::Operation(operation)) => {
            // A cancellation answered `HY008` may still commit in the backend,
            // so the local state is cleared like a lost reply.
            if operation.sql_state == "HY008" {
                stmt.begin_catalog_call();
            }
            handle_statement_operation(stmt, &operation)
        }
        Ok(_) => {
            stmt.begin_catalog_call();
            stmt.diags()
                .unexpected_reply(SqlState::GeneralError, "get_type_info");
            SQL_ERROR
        }
        Err(error) => {
            stmt.begin_catalog_call();
            finish_dbc(
                stmt.diags(),
                &env,
                dbc,
                Err(request_failure(
                    error,
                    SqlState::TimeoutExpired,
                    SqlState::CommunicationLinkFailure,
                    "",
                )),
            )
        }
    }
}

/// Install a successful sidecar-backed `get_type_info` reply.
///
/// The reply shape is validated before any local state changes: a missing
/// `Result`, an invalid column nullability/detail, or a malformed static-cursor
/// page is `SQL_ERROR`/`HY000` with the local state cleared. A valid reply
/// installs the backend's rows verbatim (no ODBC-version map) and returns the
/// reply's code, so `SUCCESS_WITH_INFO` keeps its warning diagnostic.
fn install_type_info_reply(
    stmt: &handles::Statement,
    dbc: &handles::Connection,
    env: &handles::Environment,
    operation: flex_odbc_proto::OperationResponse,
) -> SQLRETURN {
    let _ = env;
    let static_supported = dbc.capabilities().supports_static_cursor;
    let cursor_type = if static_supported && stmt.attributes().cursor_type() == CursorType::Static {
        CursorType::Static
    } else {
        CursorType::ForwardOnly
    };
    let Some(result) = operation.result.as_ref() else {
        return type_info_malformed(
            stmt,
            "The sidecar returned a successful response to get_type_info without a result"
                .to_owned(),
        );
    };
    let columns: Vec<crate::odbc::domain::Column> =
        result.columns.iter().cloned().map(Into::into).collect();
    if let Err(error) = stmt.ird().validate_columns(&columns) {
        return type_info_malformed(
            stmt,
            format!("Malformed catalog column metadata: {}", error.message()),
        );
    }
    if cursor_type == CursorType::Static {
        let empty = Page::default();
        let page = operation.page.as_ref().unwrap_or(&empty);
        if let Err(error) = validate_static_page(page, None) {
            return type_info_malformed(
                stmt,
                format!("Malformed static cursor page: {}", error.message),
            );
        }
    }
    // A SUCCESS_WITH_INFO reply installs its payload exactly like SUCCESS and
    // then returns the warning code with its diagnostic.
    let return_code = handle_operation(stmt.diags(), &operation);
    stmt.begin_catalog_call();
    let result = operation.result.unwrap_or_default();
    let page = operation.page.unwrap_or_default();
    let installed = stmt.install_type_info_result(result, page, static_supported);
    if installed != SQL_SUCCESS {
        return installed;
    }
    return_code
}

/// Clear the statement's local state and post a malformed-reply `HY000`.
fn type_info_malformed(stmt: &handles::Statement, message: String) -> SQLRETURN {
    stmt.begin_catalog_call();
    stmt.diags().set(SqlState::GeneralError, 0, message);
    SQL_ERROR
}

/// Return information about the SQL data types the driver supports.
///
/// See [`get_type_info`] for the behavior.
#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn SQLGetTypeInfo(
    statement_handle: SQLHSTMT,
    data_type: SQLSMALLINT,
) -> SQLRETURN {
    crate::odbc::ffi::trace::traced_handle(
        "SQLGetTypeInfo",
        SQL_HANDLE_STMT,
        statement_handle,
        || {
            guard_with_handle(SQL_HANDLE_STMT, statement_handle, || {
                get_type_info(statement_handle, data_type)
            })
        },
        move || format!("data_type={data_type}"),
    )
}

/// Return information about the SQL data types the driver supports.
///
/// The wide form has the same `(SQLHSTMT, SQLSMALLINT)` signature as the ANSI
/// form: there is no `SQLWCHAR` argument, and it installs the identical
/// 19-column catalog. Unicode access to the text is a `SQL_C_WCHAR` target in
/// `SQLGetData`/`SQLBindCol`. See [`get_type_info`] for the behavior.
#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn SQLGetTypeInfoW(
    statement_handle: SQLHSTMT,
    data_type: SQLSMALLINT,
) -> SQLRETURN {
    crate::odbc::ffi::trace::traced_handle(
        "SQLGetTypeInfoW",
        SQL_HANDLE_STMT,
        statement_handle,
        || {
            guard_with_handle(SQL_HANDLE_STMT, statement_handle, || {
                get_type_info(statement_handle, data_type)
            })
        },
        move || format!("data_type={data_type}"),
    )
}

/// Return the tables in the data source that match the four catalog filters.
///
/// Shared by `SQLTables` (ANSI) and `SQLTablesW`: `wide` selects the
/// `SQLWCHAR`-unit reader, while the rest of the behavior is identical.
///
/// This is sidecar-backed: the host forwards the filters verbatim in a
/// `get_tables` request and installs the returned `Result`/first `Page` like a
/// query execution, so `SQLFetch`/`SQLGetData`/`SQLNumResultCols`/
/// `SQLDescribeCol`/`SQLColAttribute` read it as usual. A null filter pointer is
/// the unconstrained filter; a non-null filter carries its text (including a
/// zero-length string), and a negative length other than `SQL_NTS` is
/// `SQL_ERROR`/`HY090`. An open cursor is `SQL_ERROR`/`24000` before any state
/// change, and a successful call clears the statement's prepared state. A stale
/// handle or disconnected connection is `SQL_INVALID_HANDLE`; a sidecar
/// rejection is mapped from the operation reply; an unexpected response is
/// `HY000`; and a transport failure is `08S01` with the sidecar shut down.
///
/// # Safety
///
/// Each non-null filter pointer must be readable for its length (ANSI bytes or
/// wide units), or NUL-terminated when its length is `SQL_NTS`.
unsafe fn tables<E: OdbcText>(
    statement_handle: SQLHSTMT,
    filters: [(*const std::ffi::c_void, SQLSMALLINT); 4],
) -> SQLRETURN {
    with_stmt(statement_handle, |cx| {
        clear_statement_diags(&cx.stmt);
        if let Some(return_code) = active_phase_gate(&cx.stmt) {
            return return_code;
        }

        // The reference does not permit opening a catalog cursor over an open
        // one; the check comes before any state change.
        if cx.stmt.ensure_no_open_cursor() != SQL_SUCCESS {
            return SQL_ERROR;
        }

        let raw = RawArgs::new(&filters);
        // SAFETY: the caller guarantees each non-null buffer is readable for
        // its length, or NUL-terminated for SQL_NTS.
        let filters = match unsafe { read_filters::<TablesCall, E>(&raw) } {
            Ok(filters) => filters,
            Err(error) => return finish_statement_error(&cx.stmt, &cx.dbc, error),
        };
        run_catalog::<TablesCall>(cx, filters)
    })
}

/// Return the tables in the data source that match the four ANSI filters.
///
/// The four name pointers are `SQLCHAR *` and `NameLength1..4` count bytes in
/// the active code page. See [`tables`] for the shared behavior.
#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn SQLTables(
    statement_handle: SQLHSTMT,
    catalog_name: *mut SQLCHAR,
    name_length1: SQLSMALLINT,
    schema_name: *mut SQLCHAR,
    name_length2: SQLSMALLINT,
    table_name: *mut SQLCHAR,
    name_length3: SQLSMALLINT,
    table_type: *mut SQLCHAR,
    name_length4: SQLSMALLINT,
) -> SQLRETURN {
    crate::odbc::ffi::trace::traced_handle(
        "SQLTables",
        SQL_HANDLE_STMT,
        statement_handle,
        || {
            guard_with_handle(SQL_HANDLE_STMT, statement_handle, || {
                // SAFETY: forwarded from the caller.
                unsafe {
                    tables::<Ansi>(
                        statement_handle,
                        [
                            (catalog_name.cast(), name_length1),
                            (schema_name.cast(), name_length2),
                            (table_name.cast(), name_length3),
                            (table_type.cast(), name_length4),
                        ],
                    )
                }
            })
        },
        move || {
            crate::odbc::ffi::trace::catalog_filter_args(
                false,
                &[
                    ("catalog_name", catalog_name.cast(), name_length1),
                    ("schema_name", schema_name.cast(), name_length2),
                    ("table_name", table_name.cast(), name_length3),
                    ("table_type", table_type.cast(), name_length4),
                ],
            )
        },
    )
}

/// Return the tables in the data source that match the four wide filters.
///
/// The four name pointers are `SQLWCHAR *` (UTF-16LE) and `NameLength1..4`
/// count `SQLWCHAR` units, not bytes. See [`tables`] for the shared behavior.
#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn SQLTablesW(
    statement_handle: SQLHSTMT,
    catalog_name: *mut SQLWCHAR,
    name_length1: SQLSMALLINT,
    schema_name: *mut SQLWCHAR,
    name_length2: SQLSMALLINT,
    table_name: *mut SQLWCHAR,
    name_length3: SQLSMALLINT,
    table_type: *mut SQLWCHAR,
    name_length4: SQLSMALLINT,
) -> SQLRETURN {
    crate::odbc::ffi::trace::traced_handle(
        "SQLTablesW",
        SQL_HANDLE_STMT,
        statement_handle,
        || {
            guard_with_handle(SQL_HANDLE_STMT, statement_handle, || {
                // SAFETY: forwarded from the caller.
                unsafe {
                    tables::<Wide>(
                        statement_handle,
                        [
                            (catalog_name.cast(), name_length1),
                            (schema_name.cast(), name_length2),
                            (table_name.cast(), name_length3),
                            (table_type.cast(), name_length4),
                        ],
                    )
                }
            })
        },
        move || {
            crate::odbc::ffi::trace::catalog_filter_args(
                true,
                &[
                    ("catalog_name", catalog_name.cast(), name_length1),
                    ("schema_name", schema_name.cast(), name_length2),
                    ("table_name", table_name.cast(), name_length3),
                    ("table_type", table_type.cast(), name_length4),
                ],
            )
        },
    )
}

/// Return the columns in the data source that match the four catalog filters.
///
/// Shared by `SQLColumns` (ANSI) and `SQLColumnsW`: `wide` selects the
/// `SQLWCHAR`-unit reader, while the rest of the behavior is identical.
///
/// This is sidecar-backed: the host forwards the filters verbatim in a
/// `get_columns` request and installs the returned `Result`/first `Page` like a
/// query execution, so `SQLFetch`/`SQLGetData`/`SQLNumResultCols`/
/// `SQLDescribeCol`/`SQLColAttribute` read it as usual. A null filter pointer is
/// the unconstrained filter; a non-null filter carries its text (including a
/// zero-length string), and a negative length other than `SQL_NTS` is
/// `SQL_ERROR`/`HY090`. An open cursor is `SQL_ERROR`/`24000` before any state
/// change, and a successful call clears the statement's prepared state. A stale
/// handle or disconnected connection is `SQL_INVALID_HANDLE`; a sidecar
/// rejection is mapped from the operation reply; an unexpected response is
/// `HY000`; and a transport failure is `08S01` with the sidecar shut down.
///
/// # Safety
///
/// Each non-null filter pointer must be readable for its length (ANSI bytes or
/// wide units), or NUL-terminated when its length is `SQL_NTS`.
unsafe fn columns<E: OdbcText>(
    statement_handle: SQLHSTMT,
    filters: [(*const std::ffi::c_void, SQLSMALLINT); 4],
) -> SQLRETURN {
    with_stmt(statement_handle, |cx| {
        clear_statement_diags(&cx.stmt);
        if let Some(return_code) = active_phase_gate(&cx.stmt) {
            return return_code;
        }

        // The reference does not permit opening a catalog cursor over an open
        // one; the check comes before any state change.
        if cx.stmt.ensure_no_open_cursor() != SQL_SUCCESS {
            return SQL_ERROR;
        }

        let raw = RawArgs::new(&filters);
        // SAFETY: the caller guarantees each non-null buffer is readable for
        // its length, or NUL-terminated for SQL_NTS.
        let filters = match unsafe { read_filters::<ColumnsCall, E>(&raw) } {
            Ok(filters) => filters,
            Err(error) => return finish_statement_error(&cx.stmt, &cx.dbc, error),
        };
        run_catalog::<ColumnsCall>(cx, filters)
    })
}

/// Return the columns in the data source that match the four ANSI filters.
///
/// The four name pointers are `SQLCHAR *` and `NameLength1..4` count bytes in
/// the active code page. `CatalogName` is a literal value; the other three are
/// string search patterns. See [`columns`] for the shared behavior.
#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn SQLColumns(
    statement_handle: SQLHSTMT,
    catalog_name: *mut SQLCHAR,
    name_length1: SQLSMALLINT,
    schema_name: *mut SQLCHAR,
    name_length2: SQLSMALLINT,
    table_name: *mut SQLCHAR,
    name_length3: SQLSMALLINT,
    column_name: *mut SQLCHAR,
    name_length4: SQLSMALLINT,
) -> SQLRETURN {
    crate::odbc::ffi::trace::traced_handle(
        "SQLColumns",
        SQL_HANDLE_STMT,
        statement_handle,
        || {
            guard_with_handle(SQL_HANDLE_STMT, statement_handle, || {
                // SAFETY: forwarded from the caller.
                unsafe {
                    columns::<Ansi>(
                        statement_handle,
                        [
                            (catalog_name.cast(), name_length1),
                            (schema_name.cast(), name_length2),
                            (table_name.cast(), name_length3),
                            (column_name.cast(), name_length4),
                        ],
                    )
                }
            })
        },
        move || {
            crate::odbc::ffi::trace::catalog_filter_args(
                false,
                &[
                    ("catalog_name", catalog_name.cast(), name_length1),
                    ("schema_name", schema_name.cast(), name_length2),
                    ("table_name", table_name.cast(), name_length3),
                    ("column_name", column_name.cast(), name_length4),
                ],
            )
        },
    )
}

/// Return the columns in the data source that match the four wide filters.
///
/// The four name pointers are `SQLWCHAR *` (UTF-16LE) and `NameLength1..4`
/// count `SQLWCHAR` units, not bytes. `CatalogName` is a literal value; the
/// other three are string search patterns. See [`columns`] for the shared
/// behavior.
#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn SQLColumnsW(
    statement_handle: SQLHSTMT,
    catalog_name: *mut SQLWCHAR,
    name_length1: SQLSMALLINT,
    schema_name: *mut SQLWCHAR,
    name_length2: SQLSMALLINT,
    table_name: *mut SQLWCHAR,
    name_length3: SQLSMALLINT,
    column_name: *mut SQLWCHAR,
    name_length4: SQLSMALLINT,
) -> SQLRETURN {
    crate::odbc::ffi::trace::traced_handle(
        "SQLColumnsW",
        SQL_HANDLE_STMT,
        statement_handle,
        || {
            guard_with_handle(SQL_HANDLE_STMT, statement_handle, || {
                // SAFETY: forwarded from the caller.
                unsafe {
                    columns::<Wide>(
                        statement_handle,
                        [
                            (catalog_name.cast(), name_length1),
                            (schema_name.cast(), name_length2),
                            (table_name.cast(), name_length3),
                            (column_name.cast(), name_length4),
                        ],
                    )
                }
            })
        },
        move || {
            crate::odbc::ffi::trace::catalog_filter_args(
                true,
                &[
                    ("catalog_name", catalog_name.cast(), name_length1),
                    ("schema_name", schema_name.cast(), name_length2),
                    ("table_name", table_name.cast(), name_length3),
                    ("column_name", column_name.cast(), name_length4),
                ],
            )
        },
    )
}

/// Return the primary-key columns of one table.
///
/// Shared by `SQLPrimaryKeys` (ANSI) and `SQLPrimaryKeysW`: `wide` selects the
/// `SQLWCHAR`-unit reader, while the rest of the behavior is identical.
///
/// This is sidecar-backed: the host forwards the three filters verbatim in a
/// `get_primary_keys` request and installs the returned `Result`/first `Page`
/// like a query execution, so `SQLFetch`/`SQLGetData`/`SQLNumResultCols`/
/// `SQLDescribeCol`/`SQLColAttribute` read it as usual. `CatalogName` and
/// `SchemaName` are literal values whose null pointer is unconstrained;
/// `TableName` is required, so a null pointer is `SQL_ERROR`/`HY009`. A
/// non-null filter carries its text (including a zero-length string), and a
/// negative length other than `SQL_NTS` is `SQL_ERROR`/`HY090`. An open cursor
/// is `SQL_ERROR`/`24000` before any state change, and a successful call
/// clears the statement's prepared state. A stale handle or disconnected
/// connection is `SQL_INVALID_HANDLE`; a sidecar rejection is mapped from the
/// operation reply; an unexpected response is `HY000`; and a transport failure
/// is `08S01` with the sidecar shut down.
///
/// # Safety
///
/// Each non-null filter pointer must be readable for its length (ANSI bytes or
/// wide units), or NUL-terminated when its length is `SQL_NTS`.
unsafe fn primary_keys<E: OdbcText>(
    statement_handle: SQLHSTMT,
    filters: [(*const std::ffi::c_void, SQLSMALLINT); 3],
) -> SQLRETURN {
    with_stmt(statement_handle, |cx| {
        clear_statement_diags(&cx.stmt);
        if let Some(return_code) = active_phase_gate(&cx.stmt) {
            return return_code;
        }

        // The reference does not permit opening a catalog cursor over an open
        // one; the check comes before any state change.
        if cx.stmt.ensure_no_open_cursor() != SQL_SUCCESS {
            return SQL_ERROR;
        }

        let raw = RawArgs::new(&filters);
        // SAFETY: the caller guarantees each non-null buffer is readable for
        // its length, or NUL-terminated for SQL_NTS.
        let filters = match unsafe { read_filters::<PrimaryKeysCall, E>(&raw) } {
            Ok(filters) => filters,
            Err(error) => return finish_statement_error(&cx.stmt, &cx.dbc, error),
        };
        run_catalog::<PrimaryKeysCall>(cx, filters)
    })
}

/// Return the primary-key columns of one ANSI table.
///
/// The three name pointers are `SQLCHAR *` and `NameLength1..3` count bytes in
/// the active code page. All three are literal value arguments, not search
/// patterns; `TableName` is required. See [`primary_keys`] for the shared
/// behavior.
#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn SQLPrimaryKeys(
    statement_handle: SQLHSTMT,
    catalog_name: *mut SQLCHAR,
    name_length1: SQLSMALLINT,
    schema_name: *mut SQLCHAR,
    name_length2: SQLSMALLINT,
    table_name: *mut SQLCHAR,
    name_length3: SQLSMALLINT,
) -> SQLRETURN {
    crate::odbc::ffi::trace::traced_handle(
        "SQLPrimaryKeys",
        SQL_HANDLE_STMT,
        statement_handle,
        || {
            guard_with_handle(SQL_HANDLE_STMT, statement_handle, || {
                // SAFETY: forwarded from the caller.
                unsafe {
                    primary_keys::<Ansi>(
                        statement_handle,
                        [
                            (catalog_name.cast(), name_length1),
                            (schema_name.cast(), name_length2),
                            (table_name.cast(), name_length3),
                        ],
                    )
                }
            })
        },
        move || {
            crate::odbc::ffi::trace::catalog_filter_args(
                false,
                &[
                    ("catalog_name", catalog_name.cast(), name_length1),
                    ("schema_name", schema_name.cast(), name_length2),
                    ("table_name", table_name.cast(), name_length3),
                ],
            )
        },
    )
}

/// Return the primary-key columns of one wide table.
///
/// The three name pointers are `SQLWCHAR *` (UTF-16LE) and `NameLength1..3`
/// count `SQLWCHAR` units, not bytes. All three are literal value arguments,
/// not search patterns; `TableName` is required. See [`primary_keys`] for the
/// shared behavior.
#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn SQLPrimaryKeysW(
    statement_handle: SQLHSTMT,
    catalog_name: *mut SQLWCHAR,
    name_length1: SQLSMALLINT,
    schema_name: *mut SQLWCHAR,
    name_length2: SQLSMALLINT,
    table_name: *mut SQLWCHAR,
    name_length3: SQLSMALLINT,
) -> SQLRETURN {
    crate::odbc::ffi::trace::traced_handle(
        "SQLPrimaryKeysW",
        SQL_HANDLE_STMT,
        statement_handle,
        || {
            guard_with_handle(SQL_HANDLE_STMT, statement_handle, || {
                // SAFETY: forwarded from the caller.
                unsafe {
                    primary_keys::<Wide>(
                        statement_handle,
                        [
                            (catalog_name.cast(), name_length1),
                            (schema_name.cast(), name_length2),
                            (table_name.cast(), name_length3),
                        ],
                    )
                }
            })
        },
        move || {
            crate::odbc::ffi::trace::catalog_filter_args(
                true,
                &[
                    ("catalog_name", catalog_name.cast(), name_length1),
                    ("schema_name", schema_name.cast(), name_length2),
                    ("table_name", table_name.cast(), name_length3),
                ],
            )
        },
    )
}

/// Return the statistics and indexes of one table.
///
/// Shared by `SQLStatistics` (ANSI) and `SQLStatisticsW`: `wide` selects the
/// `SQLWCHAR`-unit reader, while the rest of the behavior is identical.
///
/// This is sidecar-backed: the host forwards the filters verbatim in a
/// `get_statistics` request and installs the returned `Result`/first `Page`
/// like a query execution, so `SQLFetch`/`SQLGetData`/`SQLNumResultCols`/
/// `SQLDescribeCol`/`SQLColAttribute` read it as usual. `CatalogName` and
/// `SchemaName` are literal values whose null pointer is unconstrained;
/// `TableName` is required, so a null pointer is `SQL_ERROR`/`HY009`. A
/// non-null filter carries its text (including a zero-length string), and a
/// negative length other than `SQL_NTS` is `SQL_ERROR`/`HY090`. An open cursor
/// is `SQL_ERROR`/`24000` before any state change, and a successful call
/// clears the statement's prepared state. A stale handle or disconnected
/// connection is `SQL_INVALID_HANDLE`; a sidecar rejection is mapped from the
/// operation reply; an unexpected response is `HY000`; and a transport failure
/// is `08S01` with the sidecar shut down.
///
/// # Safety
///
/// Each non-null filter pointer must be readable for its length (ANSI bytes or
/// wide units), or NUL-terminated when its length is `SQL_NTS`.
unsafe fn statistics<E: OdbcText>(
    statement_handle: SQLHSTMT,
    filters: [(*const std::ffi::c_void, SQLSMALLINT); 3],
    unique: SQLUSMALLINT,
    reserved: SQLUSMALLINT,
) -> SQLRETURN {
    with_stmt(statement_handle, |cx| {
        clear_statement_diags(&cx.stmt);
        if let Some(return_code) = active_phase_gate(&cx.stmt) {
            return return_code;
        }

        // The reference does not permit opening a catalog cursor over an open
        // one; the check comes before any state change.
        if cx.stmt.ensure_no_open_cursor() != SQL_SUCCESS {
            return SQL_ERROR;
        }

        let raw = RawArgs::new(&filters).with_statistics(unique, reserved);
        // SAFETY: the caller guarantees each non-null buffer is readable for
        // its length, or NUL-terminated for SQL_NTS.
        let filters = match unsafe { read_filters::<StatisticsCall, E>(&raw) } {
            Ok(filters) => filters,
            Err(error) => return finish_statement_error(&cx.stmt, &cx.dbc, error),
        };
        run_catalog::<StatisticsCall>(cx, filters)
    })
}

/// Return the statistics and indexes of one ANSI table.
///
/// The three name pointers are `SQLCHAR *` and `NameLength1..3` count bytes in
/// the active code page. All three are literal value arguments, not search
/// patterns; `TableName` is required. `Unique` is `SQL_INDEX_UNIQUE` or
/// `SQL_INDEX_ALL` and `Reserved` is `SQL_QUICK` or `SQL_ENSURE`. See
/// [`statistics`] for the shared behavior.
#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn SQLStatistics(
    statement_handle: SQLHSTMT,
    catalog_name: *mut SQLCHAR,
    name_length1: SQLSMALLINT,
    schema_name: *mut SQLCHAR,
    name_length2: SQLSMALLINT,
    table_name: *mut SQLCHAR,
    name_length3: SQLSMALLINT,
    unique: SQLUSMALLINT,
    reserved: SQLUSMALLINT,
) -> SQLRETURN {
    crate::odbc::ffi::trace::traced_handle(
        "SQLStatistics",
        SQL_HANDLE_STMT,
        statement_handle,
        || {
            guard_with_handle(SQL_HANDLE_STMT, statement_handle, || {
                // SAFETY: forwarded from the caller.
                unsafe {
                    statistics::<Ansi>(
                        statement_handle,
                        [
                            (catalog_name.cast(), name_length1),
                            (schema_name.cast(), name_length2),
                            (table_name.cast(), name_length3),
                        ],
                        unique,
                        reserved,
                    )
                }
            })
        },
        move || {
            format!(
                "{} unique={unique} reserved={reserved}",
                crate::odbc::ffi::trace::catalog_filter_args(
                    false,
                    &[
                        ("catalog_name", catalog_name.cast(), name_length1),
                        ("schema_name", schema_name.cast(), name_length2),
                        ("table_name", table_name.cast(), name_length3),
                    ],
                )
            )
        },
    )
}

/// Return the statistics and indexes of one wide table.
///
/// The three name pointers are `SQLWCHAR *` (UTF-16LE) and `NameLength1..3`
/// count `SQLWCHAR` units, not bytes. All three are literal value arguments,
/// not search patterns; `TableName` is required. `Unique` is
/// `SQL_INDEX_UNIQUE` or `SQL_INDEX_ALL` and `Reserved` is `SQL_QUICK` or
/// `SQL_ENSURE`. See [`statistics`] for the shared behavior.
#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn SQLStatisticsW(
    statement_handle: SQLHSTMT,
    catalog_name: *mut SQLWCHAR,
    name_length1: SQLSMALLINT,
    schema_name: *mut SQLWCHAR,
    name_length2: SQLSMALLINT,
    table_name: *mut SQLWCHAR,
    name_length3: SQLSMALLINT,
    unique: SQLUSMALLINT,
    reserved: SQLUSMALLINT,
) -> SQLRETURN {
    crate::odbc::ffi::trace::traced_handle(
        "SQLStatisticsW",
        SQL_HANDLE_STMT,
        statement_handle,
        || {
            guard_with_handle(SQL_HANDLE_STMT, statement_handle, || {
                // SAFETY: forwarded from the caller.
                unsafe {
                    statistics::<Wide>(
                        statement_handle,
                        [
                            (catalog_name.cast(), name_length1),
                            (schema_name.cast(), name_length2),
                            (table_name.cast(), name_length3),
                        ],
                        unique,
                        reserved,
                    )
                }
            })
        },
        move || {
            format!(
                "{} unique={unique} reserved={reserved}",
                crate::odbc::ffi::trace::catalog_filter_args(
                    true,
                    &[
                        ("catalog_name", catalog_name.cast(), name_length1),
                        ("schema_name", schema_name.cast(), name_length2),
                        ("table_name", table_name.cast(), name_length3),
                    ],
                )
            )
        },
    )
}

/// Return the special columns of one table.
///
/// Shared by `SQLSpecialColumns` (ANSI) and `SQLSpecialColumnsW`: `wide`
/// selects the `SQLWCHAR`-unit reader, while the rest of the behavior is
/// identical.
///
/// This is sidecar-backed: the host forwards `IdentifierType`, the three
/// literal name filters, `Scope`, and `Nullable` in a `get_special_columns`
/// request and installs the returned `Result`/first `Page` like a query
/// execution, so `SQLFetch`/`SQLGetData`/`SQLNumResultCols`/`SQLDescribeCol`/
/// `SQLColAttribute` read it as usual. `CatalogName` and `SchemaName` are
/// literal values whose null pointer is unconstrained; `TableName` is required,
/// so a null pointer is `SQL_ERROR`/`HY009`. A non-null filter carries its text
/// (including a zero-length string), and a negative length other than `SQL_NTS`
/// is `SQL_ERROR`/`HY090`. An open cursor is `SQL_ERROR`/`24000` before any
/// state change. `IdentifierType` must be `SQL_BEST_ROWID` or `SQL_ROWVER`;
/// any other value is `SQL_ERROR`/`HY097` before the request. `Scope` and
/// `Nullable` are forwarded verbatim. A successful call clears the statement's
/// prepared state. A stale handle or disconnected connection is
/// `SQL_INVALID_HANDLE`; a sidecar rejection is mapped from the operation
/// reply; an unexpected response is `HY000`; and a transport failure is
/// `08S01` with the sidecar shut down.
///
/// # Safety
///
/// Each non-null filter pointer must be readable for its length, or
/// NUL-terminated when its length is `SQL_NTS`.
unsafe fn special_columns<E: OdbcText>(
    statement_handle: SQLHSTMT,
    identifier_type: SQLSMALLINT,
    filters: [(*const std::ffi::c_void, SQLSMALLINT); 3],
    scope: SQLSMALLINT,
    nullable: SQLSMALLINT,
) -> SQLRETURN {
    with_stmt(statement_handle, |cx| {
        clear_statement_diags(&cx.stmt);
        if let Some(return_code) = active_phase_gate(&cx.stmt) {
            return return_code;
        }

        // The reference does not permit opening a catalog cursor over an open
        // one; the check comes before any state change.
        if cx.stmt.ensure_no_open_cursor() != SQL_SUCCESS {
            return SQL_ERROR;
        }

        let raw = RawArgs::new(&filters).with_special_columns(identifier_type, scope, nullable);
        // SAFETY: the caller guarantees each non-null buffer is readable for
        // its length, or NUL-terminated for SQL_NTS.
        let filters = match unsafe { read_filters::<SpecialColumnsCall, E>(&raw) } {
            Ok(filters) => filters,
            Err(error) => return finish_statement_error(&cx.stmt, &cx.dbc, error),
        };
        run_catalog::<SpecialColumnsCall>(cx, filters)
    })
}

/// Return the special columns of one ANSI table.
///
/// The three name pointers are `SQLCHAR *` and `NameLength1..3` count bytes in
/// the active code page. `IdentifierType` is `SQL_BEST_ROWID` or `SQL_ROWVER`,
/// and `Scope`/`Nullable` carry their reference values. All three names are
/// literal value arguments, not search patterns; `TableName` is required. See
/// [`special_columns`] for the shared behavior.
#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn SQLSpecialColumns(
    statement_handle: SQLHSTMT,
    identifier_type: SQLSMALLINT,
    catalog_name: *mut SQLCHAR,
    name_length1: SQLSMALLINT,
    schema_name: *mut SQLCHAR,
    name_length2: SQLSMALLINT,
    table_name: *mut SQLCHAR,
    name_length3: SQLSMALLINT,
    scope: SQLSMALLINT,
    nullable: SQLSMALLINT,
) -> SQLRETURN {
    crate::odbc::ffi::trace::traced_handle(
        "SQLSpecialColumns",
        SQL_HANDLE_STMT,
        statement_handle,
        || {
            guard_with_handle(SQL_HANDLE_STMT, statement_handle, || {
                // SAFETY: forwarded from the caller.
                unsafe {
                    special_columns::<Ansi>(
                        statement_handle,
                        identifier_type,
                        [
                            (catalog_name.cast(), name_length1),
                            (schema_name.cast(), name_length2),
                            (table_name.cast(), name_length3),
                        ],
                        scope,
                        nullable,
                    )
                }
            })
        },
        move || {
            format!(
                "identifier_type={identifier_type} {} scope={scope} nullable={nullable}",
                crate::odbc::ffi::trace::catalog_filter_args(
                    false,
                    &[
                        ("catalog_name", catalog_name.cast(), name_length1),
                        ("schema_name", schema_name.cast(), name_length2),
                        ("table_name", table_name.cast(), name_length3),
                    ],
                )
            )
        },
    )
}

/// Return the special columns of one wide table.
///
/// The three name pointers are `SQLWCHAR *` (UTF-16LE) and `NameLength1..3`
/// count `SQLWCHAR` units, not bytes. `IdentifierType` is `SQL_BEST_ROWID` or
/// `SQL_ROWVER`, and `Scope`/`Nullable` carry their reference values. All three
/// names are literal value arguments, not search patterns; `TableName` is
/// required. See [`special_columns`] for the shared behavior.
#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn SQLSpecialColumnsW(
    statement_handle: SQLHSTMT,
    identifier_type: SQLSMALLINT,
    catalog_name: *mut SQLWCHAR,
    name_length1: SQLSMALLINT,
    schema_name: *mut SQLWCHAR,
    name_length2: SQLSMALLINT,
    table_name: *mut SQLWCHAR,
    name_length3: SQLSMALLINT,
    scope: SQLSMALLINT,
    nullable: SQLSMALLINT,
) -> SQLRETURN {
    crate::odbc::ffi::trace::traced_handle(
        "SQLSpecialColumnsW",
        SQL_HANDLE_STMT,
        statement_handle,
        || {
            guard_with_handle(SQL_HANDLE_STMT, statement_handle, || {
                // SAFETY: forwarded from the caller.
                unsafe {
                    special_columns::<Wide>(
                        statement_handle,
                        identifier_type,
                        [
                            (catalog_name.cast(), name_length1),
                            (schema_name.cast(), name_length2),
                            (table_name.cast(), name_length3),
                        ],
                        scope,
                        nullable,
                    )
                }
            })
        },
        move || {
            format!(
                "identifier_type={identifier_type} {} scope={scope} nullable={nullable}",
                crate::odbc::ffi::trace::catalog_filter_args(
                    true,
                    &[
                        ("catalog_name", catalog_name.cast(), name_length1),
                        ("schema_name", schema_name.cast(), name_length2),
                        ("table_name", table_name.cast(), name_length3),
                    ],
                )
            )
        },
    )
}

/// Return the foreign keys that relate the primary-key and foreign-key tables.
///
/// Shared by `SQLForeignKeys` (ANSI) and `SQLForeignKeysW`: `wide` selects the
/// `SQLWCHAR`-unit reader, while the rest of the behavior is identical.
///
/// This is sidecar-backed: the host forwards the six filters verbatim in a
/// `get_foreign_keys` request and installs the returned `Result`/first `Page`
/// like a query execution, so `SQLFetch`/`SQLGetData`/`SQLNumResultCols`/
/// `SQLDescribeCol`/`SQLColAttribute` read it as usual. All six names are
/// literal value arguments. A null `PKTableName` or `FKTableName` selects a
/// mode, but both null is `SQL_ERROR`/`HY009`; each non-null filter carries its
/// text (including a zero-length string), and a negative length other than
/// `SQL_NTS` is `SQL_ERROR`/`HY090`. An open cursor is `SQL_ERROR`/`24000`
/// before any state change, and a successful call clears the statement's
/// prepared state. A stale handle or disconnected connection is
/// `SQL_INVALID_HANDLE`; a sidecar rejection is mapped from the operation
/// reply; an unexpected response is `HY000`; and a transport failure is
/// `08S01` with the sidecar shut down.
///
/// # Safety
///
/// Each non-null filter pointer must be readable for its length (ANSI bytes or
/// wide units), or NUL-terminated when its length is `SQL_NTS`.
unsafe fn foreign_keys<E: OdbcText>(
    statement_handle: SQLHSTMT,
    filters: [(*const std::ffi::c_void, SQLSMALLINT); 6],
) -> SQLRETURN {
    with_stmt(statement_handle, |cx| {
        clear_statement_diags(&cx.stmt);
        if let Some(return_code) = active_phase_gate(&cx.stmt) {
            return return_code;
        }

        // The reference does not permit opening a catalog cursor over an open
        // one; the check comes before any state change.
        if cx.stmt.ensure_no_open_cursor() != SQL_SUCCESS {
            return SQL_ERROR;
        }

        let raw = RawArgs::new(&filters);
        // SAFETY: the caller guarantees each non-null buffer is readable for
        // its length, or NUL-terminated for SQL_NTS.
        let filters = match unsafe { read_filters::<ForeignKeysCall, E>(&raw) } {
            Ok(filters) => filters,
            Err(error) => return finish_statement_error(&cx.stmt, &cx.dbc, error),
        };
        run_catalog::<ForeignKeysCall>(cx, filters)
    })
}

/// Return the foreign keys that relate the two ANSI tables.
///
/// The six name pointers are `SQLCHAR *` and `NameLength1..6` count bytes in
/// the active code page. All six are literal value arguments, not search
/// patterns; at least one table name is required. See [`foreign_keys`] for the
/// shared behavior.
#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn SQLForeignKeys(
    statement_handle: SQLHSTMT,
    pk_catalog_name: *mut SQLCHAR,
    name_length1: SQLSMALLINT,
    pk_schema_name: *mut SQLCHAR,
    name_length2: SQLSMALLINT,
    pk_table_name: *mut SQLCHAR,
    name_length3: SQLSMALLINT,
    fk_catalog_name: *mut SQLCHAR,
    name_length4: SQLSMALLINT,
    fk_schema_name: *mut SQLCHAR,
    name_length5: SQLSMALLINT,
    fk_table_name: *mut SQLCHAR,
    name_length6: SQLSMALLINT,
) -> SQLRETURN {
    crate::odbc::ffi::trace::traced_handle(
        "SQLForeignKeys",
        SQL_HANDLE_STMT,
        statement_handle,
        || {
            guard_with_handle(SQL_HANDLE_STMT, statement_handle, || {
                // SAFETY: forwarded from the caller.
                unsafe {
                    foreign_keys::<Ansi>(
                        statement_handle,
                        [
                            (pk_catalog_name.cast(), name_length1),
                            (pk_schema_name.cast(), name_length2),
                            (pk_table_name.cast(), name_length3),
                            (fk_catalog_name.cast(), name_length4),
                            (fk_schema_name.cast(), name_length5),
                            (fk_table_name.cast(), name_length6),
                        ],
                    )
                }
            })
        },
        move || {
            crate::odbc::ffi::trace::catalog_filter_args(
                false,
                &[
                    ("pk_catalog_name", pk_catalog_name.cast(), name_length1),
                    ("pk_schema_name", pk_schema_name.cast(), name_length2),
                    ("pk_table_name", pk_table_name.cast(), name_length3),
                    ("fk_catalog_name", fk_catalog_name.cast(), name_length4),
                    ("fk_schema_name", fk_schema_name.cast(), name_length5),
                    ("fk_table_name", fk_table_name.cast(), name_length6),
                ],
            )
        },
    )
}

/// Return the foreign keys that relate the two wide tables.
///
/// The six name pointers are `SQLWCHAR *` (UTF-16LE) and `NameLength1..6`
/// count `SQLWCHAR` units, not bytes. All six are literal value arguments, not
/// search patterns; at least one table name is required. See [`foreign_keys`]
/// for the shared behavior.
#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn SQLForeignKeysW(
    statement_handle: SQLHSTMT,
    pk_catalog_name: *mut SQLWCHAR,
    name_length1: SQLSMALLINT,
    pk_schema_name: *mut SQLWCHAR,
    name_length2: SQLSMALLINT,
    pk_table_name: *mut SQLWCHAR,
    name_length3: SQLSMALLINT,
    fk_catalog_name: *mut SQLWCHAR,
    name_length4: SQLSMALLINT,
    fk_schema_name: *mut SQLWCHAR,
    name_length5: SQLSMALLINT,
    fk_table_name: *mut SQLWCHAR,
    name_length6: SQLSMALLINT,
) -> SQLRETURN {
    crate::odbc::ffi::trace::traced_handle(
        "SQLForeignKeysW",
        SQL_HANDLE_STMT,
        statement_handle,
        || {
            guard_with_handle(SQL_HANDLE_STMT, statement_handle, || {
                // SAFETY: forwarded from the caller.
                unsafe {
                    foreign_keys::<Wide>(
                        statement_handle,
                        [
                            (pk_catalog_name.cast(), name_length1),
                            (pk_schema_name.cast(), name_length2),
                            (pk_table_name.cast(), name_length3),
                            (fk_catalog_name.cast(), name_length4),
                            (fk_schema_name.cast(), name_length5),
                            (fk_table_name.cast(), name_length6),
                        ],
                    )
                }
            })
        },
        move || {
            crate::odbc::ffi::trace::catalog_filter_args(
                true,
                &[
                    ("pk_catalog_name", pk_catalog_name.cast(), name_length1),
                    ("pk_schema_name", pk_schema_name.cast(), name_length2),
                    ("pk_table_name", pk_table_name.cast(), name_length3),
                    ("fk_catalog_name", fk_catalog_name.cast(), name_length4),
                    ("fk_schema_name", fk_schema_name.cast(), name_length5),
                    ("fk_table_name", fk_table_name.cast(), name_length6),
                ],
            )
        },
    )
}

/// Return the procedures that match the three catalog filters.
///
/// Shared by `SQLProcedures` (ANSI) and `SQLProceduresW`: `wide` selects the
/// `SQLWCHAR`-unit reader, while the rest of the behavior is identical.
///
/// This is sidecar-backed: the host forwards the filters verbatim in a
/// `get_procedures` request and installs the returned `Result`/first `Page`
/// like a query execution, so `SQLFetch`/`SQLGetData`/`SQLNumResultCols`/
/// `SQLDescribeCol`/`SQLColAttribute` read it as usual. `CatalogName` is a
/// literal value and `SchemaName`/`ProcName` are string search patterns, but
/// the host does not interpret any of them. A null filter pointer is
/// unconstrained; a non-null filter carries its text (including a zero-length
/// string), and a negative length other than `SQL_NTS` is `SQL_ERROR`/`HY090`.
/// An open cursor is `SQL_ERROR`/`24000` before any state change, and a
/// successful call clears the statement's prepared state. A stale handle or
/// disconnected connection is `SQL_INVALID_HANDLE`; a sidecar rejection is
/// mapped from the operation reply; an unexpected response is `HY000`; and a
/// transport failure is `08S01` with the sidecar shut down.
///
/// # Safety
///
/// Each non-null filter pointer must be readable for its length (ANSI bytes or
/// wide units), or NUL-terminated when its length is `SQL_NTS`.
unsafe fn procedures<E: OdbcText>(
    statement_handle: SQLHSTMT,
    filters: [(*const std::ffi::c_void, SQLSMALLINT); 3],
) -> SQLRETURN {
    with_stmt(statement_handle, |cx| {
        clear_statement_diags(&cx.stmt);
        if let Some(return_code) = active_phase_gate(&cx.stmt) {
            return return_code;
        }

        // The reference does not permit opening a catalog cursor over an open
        // one; the check comes before any state change.
        if cx.stmt.ensure_no_open_cursor() != SQL_SUCCESS {
            return SQL_ERROR;
        }

        let raw = RawArgs::new(&filters);
        // SAFETY: the caller guarantees each non-null buffer is readable for
        // its length, or NUL-terminated for SQL_NTS.
        let filters = match unsafe { read_filters::<ProceduresCall, E>(&raw) } {
            Ok(filters) => filters,
            Err(error) => return finish_statement_error(&cx.stmt, &cx.dbc, error),
        };
        run_catalog::<ProceduresCall>(cx, filters)
    })
}

/// Return the procedures that match the three ANSI catalog filters.
///
/// The three name pointers are `SQLCHAR *` and `NameLength1..3` count bytes in
/// the active code page. `CatalogName` is a literal value and
/// `SchemaName`/`ProcName` are string search patterns; a null pointer leaves
/// that dimension unconstrained. See [`procedures`] for the shared behavior.
#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn SQLProcedures(
    statement_handle: SQLHSTMT,
    catalog_name: *mut SQLCHAR,
    name_length1: SQLSMALLINT,
    schema_name: *mut SQLCHAR,
    name_length2: SQLSMALLINT,
    proc_name: *mut SQLCHAR,
    name_length3: SQLSMALLINT,
) -> SQLRETURN {
    crate::odbc::ffi::trace::traced_handle(
        "SQLProcedures",
        SQL_HANDLE_STMT,
        statement_handle,
        || {
            guard_with_handle(SQL_HANDLE_STMT, statement_handle, || {
                // SAFETY: forwarded from the caller.
                unsafe {
                    procedures::<Ansi>(
                        statement_handle,
                        [
                            (catalog_name.cast(), name_length1),
                            (schema_name.cast(), name_length2),
                            (proc_name.cast(), name_length3),
                        ],
                    )
                }
            })
        },
        move || {
            crate::odbc::ffi::trace::catalog_filter_args(
                false,
                &[
                    ("catalog_name", catalog_name.cast(), name_length1),
                    ("schema_name", schema_name.cast(), name_length2),
                    ("procedure_name", proc_name.cast(), name_length3),
                ],
            )
        },
    )
}

/// Return the procedures that match the three wide catalog filters.
///
/// The three name pointers are `SQLWCHAR *` (UTF-16LE) and `NameLength1..3`
/// count `SQLWCHAR` units, not bytes. `CatalogName` is a literal value and
/// `SchemaName`/`ProcName` are string search patterns; a null pointer leaves
/// that dimension unconstrained and its length is ignored. See [`procedures`]
/// for the shared behavior.
#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn SQLProceduresW(
    statement_handle: SQLHSTMT,
    catalog_name: *mut SQLWCHAR,
    name_length1: SQLSMALLINT,
    schema_name: *mut SQLWCHAR,
    name_length2: SQLSMALLINT,
    proc_name: *mut SQLWCHAR,
    name_length3: SQLSMALLINT,
) -> SQLRETURN {
    crate::odbc::ffi::trace::traced_handle(
        "SQLProceduresW",
        SQL_HANDLE_STMT,
        statement_handle,
        || {
            guard_with_handle(SQL_HANDLE_STMT, statement_handle, || {
                // SAFETY: forwarded from the caller.
                unsafe {
                    procedures::<Wide>(
                        statement_handle,
                        [
                            (catalog_name.cast(), name_length1),
                            (schema_name.cast(), name_length2),
                            (proc_name.cast(), name_length3),
                        ],
                    )
                }
            })
        },
        move || {
            crate::odbc::ffi::trace::catalog_filter_args(
                true,
                &[
                    ("catalog_name", catalog_name.cast(), name_length1),
                    ("schema_name", schema_name.cast(), name_length2),
                    ("procedure_name", proc_name.cast(), name_length3),
                ],
            )
        },
    )
}

/// Return the table privileges that match the three catalog filters.
///
/// Shared by `SQLTablePrivileges` (ANSI) and `SQLTablePrivilegesW`: `wide`
/// selects the `SQLWCHAR`-unit reader, while the rest of the behavior is
/// identical.
///
/// This is sidecar-backed: the host forwards the filters verbatim in a
/// `get_table_privileges` request and installs the returned `Result`/first
/// `Page` like a query execution, so `SQLFetch`/`SQLGetData`/
/// `SQLNumResultCols`/`SQLDescribeCol`/`SQLColAttribute` read it as usual.
/// `CatalogName` is a literal value and `SchemaName`/`TableName` are string
/// search patterns, but the host does not interpret any of them. A null filter
/// pointer is unconstrained; a non-null filter carries its text (including a
/// zero-length string), and a negative length other than `SQL_NTS` is
/// `SQL_ERROR`/`HY090`. `SQL_ATTR_METADATA_ID` is forwarded to the sidecar;
/// under its effective `SQL_TRUE` all three names are identifiers and a null
/// pointer is `SQL_ERROR`/`HY009` from the sidecar, while under `SQL_FALSE`
/// (the default) all three may be null and `HY009` does not apply.
/// An open cursor is `SQL_ERROR`/`24000` before any state change, and a
/// successful call clears the statement's prepared state. A stale handle or
/// disconnected connection is `SQL_INVALID_HANDLE`; a sidecar rejection is
/// mapped from the operation reply; an unexpected response is `HY000`; and a
/// transport failure is `08S01` with the sidecar shut down.
///
/// # Safety
///
/// Each non-null filter pointer must be readable for its length (ANSI bytes or
/// wide units), or NUL-terminated when its length is `SQL_NTS`.
unsafe fn table_privileges<E: OdbcText>(
    statement_handle: SQLHSTMT,
    filters: [(*const std::ffi::c_void, SQLSMALLINT); 3],
) -> SQLRETURN {
    with_stmt(statement_handle, |cx| {
        clear_statement_diags(&cx.stmt);
        if let Some(return_code) = active_phase_gate(&cx.stmt) {
            return return_code;
        }

        // The reference does not permit opening a catalog cursor over an open
        // one; the check comes before any state change.
        if cx.stmt.ensure_no_open_cursor() != SQL_SUCCESS {
            return SQL_ERROR;
        }

        let raw = RawArgs::new(&filters);
        // SAFETY: the caller guarantees each non-null buffer is readable for
        // its length, or NUL-terminated for SQL_NTS.
        let filters = match unsafe { read_filters::<TablePrivilegesCall, E>(&raw) } {
            Ok(filters) => filters,
            Err(error) => return finish_statement_error(&cx.stmt, &cx.dbc, error),
        };
        run_catalog::<TablePrivilegesCall>(cx, filters)
    })
}

/// Return the table privileges that match the three ANSI catalog filters.
///
/// The three name pointers are `SQLCHAR *` and `NameLength1..3` count bytes in
/// the active code page. `CatalogName` is a literal value and
/// `SchemaName`/`TableName` are string search patterns; a null pointer leaves
/// that dimension unconstrained. See [`table_privileges`] for the shared
/// behavior.
#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn SQLTablePrivileges(
    statement_handle: SQLHSTMT,
    catalog_name: *mut SQLCHAR,
    name_length1: SQLSMALLINT,
    schema_name: *mut SQLCHAR,
    name_length2: SQLSMALLINT,
    table_name: *mut SQLCHAR,
    name_length3: SQLSMALLINT,
) -> SQLRETURN {
    crate::odbc::ffi::trace::traced_handle(
        "SQLTablePrivileges",
        SQL_HANDLE_STMT,
        statement_handle,
        || {
            guard_with_handle(SQL_HANDLE_STMT, statement_handle, || {
                // SAFETY: forwarded from the caller.
                unsafe {
                    table_privileges::<Ansi>(
                        statement_handle,
                        [
                            (catalog_name.cast(), name_length1),
                            (schema_name.cast(), name_length2),
                            (table_name.cast(), name_length3),
                        ],
                    )
                }
            })
        },
        move || {
            crate::odbc::ffi::trace::catalog_filter_args(
                false,
                &[
                    ("catalog_name", catalog_name.cast(), name_length1),
                    ("schema_name", schema_name.cast(), name_length2),
                    ("table_name", table_name.cast(), name_length3),
                ],
            )
        },
    )
}

/// Return the table privileges that match the three wide catalog filters.
///
/// The three name pointers are `SQLWCHAR *` (UTF-16LE) and `NameLength1..3`
/// count `SQLWCHAR` units, not bytes. `CatalogName` is a literal value and
/// `SchemaName`/`TableName` are string search patterns; a null pointer leaves
/// that dimension unconstrained and its length is ignored. See
/// [`table_privileges`] for the shared behavior.
#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn SQLTablePrivilegesW(
    statement_handle: SQLHSTMT,
    catalog_name: *mut SQLWCHAR,
    name_length1: SQLSMALLINT,
    schema_name: *mut SQLWCHAR,
    name_length2: SQLSMALLINT,
    table_name: *mut SQLWCHAR,
    name_length3: SQLSMALLINT,
) -> SQLRETURN {
    crate::odbc::ffi::trace::traced_handle(
        "SQLTablePrivilegesW",
        SQL_HANDLE_STMT,
        statement_handle,
        || {
            guard_with_handle(SQL_HANDLE_STMT, statement_handle, || {
                // SAFETY: forwarded from the caller.
                unsafe {
                    table_privileges::<Wide>(
                        statement_handle,
                        [
                            (catalog_name.cast(), name_length1),
                            (schema_name.cast(), name_length2),
                            (table_name.cast(), name_length3),
                        ],
                    )
                }
            })
        },
        move || {
            crate::odbc::ffi::trace::catalog_filter_args(
                true,
                &[
                    ("catalog_name", catalog_name.cast(), name_length1),
                    ("schema_name", schema_name.cast(), name_length2),
                    ("table_name", table_name.cast(), name_length3),
                ],
            )
        },
    )
}

/// Return the column privileges that match the four catalog filters.
///
/// Shared by `SQLColumnPrivileges` (ANSI) and `SQLColumnPrivilegesW`: `wide`
/// selects the `SQLWCHAR`-unit reader, while the rest of the behavior is
/// identical.
///
/// This is sidecar-backed: the host forwards the filters verbatim in a
/// `get_column_privileges` request and installs the returned `Result`/first
/// `Page` like a query execution, so `SQLFetch`/`SQLGetData`/
/// `SQLNumResultCols`/`SQLDescribeCol`/`SQLColAttribute` read it as usual.
/// `CatalogName`, `SchemaName`, and `TableName` are literal value arguments and
/// `ColumnName` is a string search pattern, but the host does not interpret any
/// of them. `TableName` is required: a null pointer is `SQL_ERROR`/`HY009`. A
/// null catalog, schema, or column pointer is unconstrained; a non-null filter
/// carries its text (including a zero-length string), and a negative length
/// other than `SQL_NTS` is `SQL_ERROR`/`HY090`. `SQL_ATTR_METADATA_ID` is
/// forwarded to the sidecar; under its effective `SQL_TRUE` all four names are
/// identifiers and a null pointer is `SQL_ERROR`/`HY009` from the sidecar,
/// while `TableName` stays `HY009` in both modes. An open cursor is
/// `SQL_ERROR`/`24000` before any state change, and a successful call clears
/// the statement's prepared state. A stale handle or disconnected connection is
/// `SQL_INVALID_HANDLE`; a sidecar rejection is mapped from the operation
/// reply; an unexpected response is `HY000`; and a transport failure is `08S01`
/// with the sidecar shut down.
///
/// # Safety
///
/// Each non-null filter pointer must be readable for its length (ANSI bytes or
/// wide units), or NUL-terminated when its length is `SQL_NTS`.
unsafe fn column_privileges<E: OdbcText>(
    statement_handle: SQLHSTMT,
    filters: [(*const std::ffi::c_void, SQLSMALLINT); 4],
) -> SQLRETURN {
    with_stmt(statement_handle, |cx| {
        clear_statement_diags(&cx.stmt);
        if let Some(return_code) = active_phase_gate(&cx.stmt) {
            return return_code;
        }

        // The reference does not permit opening a catalog cursor over an open
        // one; the check comes before any state change.
        if cx.stmt.ensure_no_open_cursor() != SQL_SUCCESS {
            return SQL_ERROR;
        }

        let raw = RawArgs::new(&filters);
        // SAFETY: the caller guarantees each non-null buffer is readable for
        // its length, or NUL-terminated for SQL_NTS.
        let filters = match unsafe { read_filters::<ColumnPrivilegesCall, E>(&raw) } {
            Ok(filters) => filters,
            Err(error) => return finish_statement_error(&cx.stmt, &cx.dbc, error),
        };
        run_catalog::<ColumnPrivilegesCall>(cx, filters)
    })
}

/// Return the column privileges that match the four ANSI catalog filters.
///
/// The four name pointers are `SQLCHAR *` and `NameLength1..4` count bytes in
/// the active code page. `CatalogName`, `SchemaName`, and `TableName` are
/// literal value arguments and `TableName` is required; `ColumnName` is a
/// string search pattern. A null catalog, schema, or column pointer leaves that
/// dimension unconstrained. See [`column_privileges`] for the shared behavior.
#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn SQLColumnPrivileges(
    statement_handle: SQLHSTMT,
    catalog_name: *mut SQLCHAR,
    name_length1: SQLSMALLINT,
    schema_name: *mut SQLCHAR,
    name_length2: SQLSMALLINT,
    table_name: *mut SQLCHAR,
    name_length3: SQLSMALLINT,
    column_name: *mut SQLCHAR,
    name_length4: SQLSMALLINT,
) -> SQLRETURN {
    crate::odbc::ffi::trace::traced_handle(
        "SQLColumnPrivileges",
        SQL_HANDLE_STMT,
        statement_handle,
        || {
            guard_with_handle(SQL_HANDLE_STMT, statement_handle, || {
                // SAFETY: forwarded from the caller.
                unsafe {
                    column_privileges::<Ansi>(
                        statement_handle,
                        [
                            (catalog_name.cast(), name_length1),
                            (schema_name.cast(), name_length2),
                            (table_name.cast(), name_length3),
                            (column_name.cast(), name_length4),
                        ],
                    )
                }
            })
        },
        move || {
            crate::odbc::ffi::trace::catalog_filter_args(
                false,
                &[
                    ("catalog_name", catalog_name.cast(), name_length1),
                    ("schema_name", schema_name.cast(), name_length2),
                    ("table_name", table_name.cast(), name_length3),
                    ("column_name", column_name.cast(), name_length4),
                ],
            )
        },
    )
}

/// Return the column privileges that match the four wide catalog filters.
///
/// The four name pointers are `SQLWCHAR *` (UTF-16LE) and `NameLength1..4`
/// count `SQLWCHAR` units, not bytes. `CatalogName`, `SchemaName`, and
/// `TableName` are literal value arguments and `TableName` is required;
/// `ColumnName` is a string search pattern. A null catalog, schema, or column
/// pointer leaves that dimension unconstrained and its length is ignored. See
/// [`column_privileges`] for the shared behavior.
#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn SQLColumnPrivilegesW(
    statement_handle: SQLHSTMT,
    catalog_name: *mut SQLWCHAR,
    name_length1: SQLSMALLINT,
    schema_name: *mut SQLWCHAR,
    name_length2: SQLSMALLINT,
    table_name: *mut SQLWCHAR,
    name_length3: SQLSMALLINT,
    column_name: *mut SQLWCHAR,
    name_length4: SQLSMALLINT,
) -> SQLRETURN {
    crate::odbc::ffi::trace::traced_handle(
        "SQLColumnPrivilegesW",
        SQL_HANDLE_STMT,
        statement_handle,
        || {
            guard_with_handle(SQL_HANDLE_STMT, statement_handle, || {
                // SAFETY: forwarded from the caller.
                unsafe {
                    column_privileges::<Wide>(
                        statement_handle,
                        [
                            (catalog_name.cast(), name_length1),
                            (schema_name.cast(), name_length2),
                            (table_name.cast(), name_length3),
                            (column_name.cast(), name_length4),
                        ],
                    )
                }
            })
        },
        move || {
            crate::odbc::ffi::trace::catalog_filter_args(
                true,
                &[
                    ("catalog_name", catalog_name.cast(), name_length1),
                    ("schema_name", schema_name.cast(), name_length2),
                    ("table_name", table_name.cast(), name_length3),
                    ("column_name", column_name.cast(), name_length4),
                ],
            )
        },
    )
}

/// Return the procedure columns that match the four catalog filters.
///
/// Shared by `SQLProcedureColumns` (ANSI) and `SQLProcedureColumnsW`: `wide`
/// selects the `SQLWCHAR`-unit reader, while the rest of the behavior is
/// identical.
///
/// This is sidecar-backed: the host forwards the filters verbatim in a
/// `get_procedure_columns` request and installs the returned `Result`/first
/// `Page` like a query execution, so `SQLFetch`/`SQLGetData`/`SQLNumResultCols`/
/// `SQLDescribeCol`/`SQLColAttribute` read it as usual. `CatalogName` is a
/// literal value and `SchemaName`/`ProcName`/`ColumnName` are string search
/// patterns, but the host does not interpret any of them. A null filter pointer
/// is unconstrained; a non-null filter carries its text (including a zero-length
/// string), and a negative length other than `SQL_NTS` is `SQL_ERROR`/`HY090`.
/// `SQL_ATTR_METADATA_ID` is forwarded to the sidecar; under its effective
/// `SQL_TRUE` all four names are identifiers and a null pointer is
/// `SQL_ERROR`/`HY009` from the sidecar, while under `SQL_FALSE` (the default)
/// all four names may be null and `HY009` does not apply. An open cursor is
/// `SQL_ERROR`/`24000` before any state change, and a successful call clears the
/// statement's prepared state. A stale handle or disconnected connection is
/// `SQL_INVALID_HANDLE`; a sidecar rejection is mapped from the operation reply;
/// an unexpected response is `HY000`; and a transport failure is `08S01` with
/// the sidecar shut down.
///
/// # Safety
///
/// Each non-null filter pointer must be readable for its length (ANSI bytes or
/// wide units), or NUL-terminated when its length is `SQL_NTS`.
unsafe fn procedure_columns<E: OdbcText>(
    statement_handle: SQLHSTMT,
    filters: [(*const std::ffi::c_void, SQLSMALLINT); 4],
) -> SQLRETURN {
    with_stmt(statement_handle, |cx| {
        clear_statement_diags(&cx.stmt);
        if let Some(return_code) = active_phase_gate(&cx.stmt) {
            return return_code;
        }

        // The reference does not permit opening a catalog cursor over an open
        // one; the check comes before any state change.
        if cx.stmt.ensure_no_open_cursor() != SQL_SUCCESS {
            return SQL_ERROR;
        }

        let raw = RawArgs::new(&filters);
        // SAFETY: the caller guarantees each non-null buffer is readable for
        // its length, or NUL-terminated for SQL_NTS.
        let filters = match unsafe { read_filters::<ProcedureColumnsCall, E>(&raw) } {
            Ok(filters) => filters,
            Err(error) => return finish_statement_error(&cx.stmt, &cx.dbc, error),
        };
        run_catalog::<ProcedureColumnsCall>(cx, filters)
    })
}

/// Return the procedure columns that match the four ANSI catalog filters.
///
/// The four name pointers are `SQLCHAR *` and `NameLength1..4` count bytes in
/// the active code page. `CatalogName` is a literal value and
/// `SchemaName`/`ProcName`/`ColumnName` are string search patterns; a null
/// pointer leaves that dimension unconstrained. See [`procedure_columns`] for
/// the shared behavior.
#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn SQLProcedureColumns(
    statement_handle: SQLHSTMT,
    catalog_name: *mut SQLCHAR,
    name_length1: SQLSMALLINT,
    schema_name: *mut SQLCHAR,
    name_length2: SQLSMALLINT,
    proc_name: *mut SQLCHAR,
    name_length3: SQLSMALLINT,
    column_name: *mut SQLCHAR,
    name_length4: SQLSMALLINT,
) -> SQLRETURN {
    crate::odbc::ffi::trace::traced_handle(
        "SQLProcedureColumns",
        SQL_HANDLE_STMT,
        statement_handle,
        || {
            guard_with_handle(SQL_HANDLE_STMT, statement_handle, || {
                // SAFETY: forwarded from the caller.
                unsafe {
                    procedure_columns::<Ansi>(
                        statement_handle,
                        [
                            (catalog_name.cast(), name_length1),
                            (schema_name.cast(), name_length2),
                            (proc_name.cast(), name_length3),
                            (column_name.cast(), name_length4),
                        ],
                    )
                }
            })
        },
        move || {
            crate::odbc::ffi::trace::catalog_filter_args(
                false,
                &[
                    ("catalog_name", catalog_name.cast(), name_length1),
                    ("schema_name", schema_name.cast(), name_length2),
                    ("procedure_name", proc_name.cast(), name_length3),
                    ("column_name", column_name.cast(), name_length4),
                ],
            )
        },
    )
}

/// Return the procedure columns that match the four wide catalog filters.
///
/// The four name pointers are `SQLWCHAR *` (UTF-16LE) and `NameLength1..4`
/// count `SQLWCHAR` units, not bytes. `CatalogName` is a literal value and
/// `SchemaName`/`ProcName`/`ColumnName` are string search patterns; a null
/// pointer leaves that dimension unconstrained and its length is ignored. See
/// [`procedure_columns`] for the shared behavior.
#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn SQLProcedureColumnsW(
    statement_handle: SQLHSTMT,
    catalog_name: *mut SQLWCHAR,
    name_length1: SQLSMALLINT,
    schema_name: *mut SQLWCHAR,
    name_length2: SQLSMALLINT,
    proc_name: *mut SQLWCHAR,
    name_length3: SQLSMALLINT,
    column_name: *mut SQLWCHAR,
    name_length4: SQLSMALLINT,
) -> SQLRETURN {
    crate::odbc::ffi::trace::traced_handle(
        "SQLProcedureColumnsW",
        SQL_HANDLE_STMT,
        statement_handle,
        || {
            guard_with_handle(SQL_HANDLE_STMT, statement_handle, || {
                // SAFETY: forwarded from the caller.
                unsafe {
                    procedure_columns::<Wide>(
                        statement_handle,
                        [
                            (catalog_name.cast(), name_length1),
                            (schema_name.cast(), name_length2),
                            (proc_name.cast(), name_length3),
                            (column_name.cast(), name_length4),
                        ],
                    )
                }
            })
        },
        move || {
            crate::odbc::ffi::trace::catalog_filter_args(
                true,
                &[
                    ("catalog_name", catalog_name.cast(), name_length1),
                    ("schema_name", schema_name.cast(), name_length2),
                    ("procedure_name", proc_name.cast(), name_length3),
                    ("column_name", column_name.cast(), name_length4),
                ],
            )
        },
    )
}
