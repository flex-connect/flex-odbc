use super::*;
use crate::error::DriverError;
use crate::odbc::attributes;
use crate::odbc::handles;

/// Set the name of the cursor associated with the statement.
///
/// This is host-local: the name is stored on the statement and no request is
/// sent to the sidecar. The handle and connection are validated like
/// `SQLExecDirect`: a stale token or a disconnected connection is
/// `SQL_INVALID_HANDLE`, a null `CursorName` pointer is `SQL_ERROR`/`HY009`,
/// and a negative `NameLength` other than `SQL_NTS` is `SQL_ERROR`/`HY090`.
/// `SQL_NTS` reads to the NUL; a non-negative length selects that ANSI byte
/// prefix. The name content and state rules are
/// [`handles::Statement::set_cursor_name`]'s:
/// an executed or cursor-positioned statement is `24000`, an empty, reserved
/// (`SQLCUR`/`SQL_CUR`), or over-long name is `34000`, and a name already held
/// by another live statement on the connection is `3C000`. A successful rename
/// replaces the stored name; a failed call leaves it unchanged. The name
/// survives prepare, execute, and cursor close and is released when the
/// statement is freed.
#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn SQLSetCursorName(
    statement_handle: SQLHSTMT,
    cursor_name: *mut SQLCHAR,
    name_length: SQLSMALLINT,
) -> SQLRETURN {
    crate::odbc::ffi::trace::traced_handle(
        "SQLSetCursorName",
        SQL_HANDLE_STMT,
        statement_handle,
        || {
            guard_with_handle(SQL_HANDLE_STMT, statement_handle, || {
                let Ok(StmtCtx { stmt_id, stmt, dbc }) =
                    StmtCtx::resolve_connected(statement_handle)
                else {
                    return SQL_INVALID_HANDLE;
                };
                clear_statement_diags(&stmt);
                if let Some(return_code) = active_phase_gate(&stmt) {
                    return return_code;
                }

                if cursor_name.is_null() {
                    stmt.diags().set(
                        SqlState::InvalidUseOfNullPointer,
                        0,
                        "Invalid use of null pointer",
                    );
                    return SQL_ERROR;
                }

                if name_length < 0 && name_length != SQL_NTS {
                    stmt.diags().invalid_length();
                    return SQL_ERROR;
                }

                // SAFETY: the caller guarantees the buffer is readable for
                // `name_length` bytes, or NUL-terminated for SQL_NTS.
                let name = match unsafe { read_string(cursor_name, SQLINTEGER::from(name_length)) }
                {
                    Ok(name) => name,
                    Err(error) => {
                        stmt.diags().invalid_length_detail(error);
                        return SQL_ERROR;
                    }
                };
                crate::trace::note_text("cursor_name", &name);

                stmt.set_cursor_name(&dbc, stmt_id.get(), &name)
            })
        },
        move || {
            format!(
                "cursor_name={} name_length={name_length}",
                crate::odbc::ffi::trace::ansi_arg(
                    cursor_name,
                    SQLINTEGER::from(name_length),
                    "cursor_name"
                )
            )
        },
    )
}

/// Set the name of the cursor associated with the statement, wide form.
///
/// This is host-local like `SQLSetCursorName`; `CursorName` is UTF-16LE and
/// `NameLength` counts `SQLWCHAR` (16-bit) units. The handle and connection are
/// validated like `SQLSetCursorName`: a stale token or a disconnected
/// connection is `SQL_INVALID_HANDLE`, a null `CursorName` pointer is
/// `SQL_ERROR`/`HY009`, and a negative `NameLength` other than `SQL_NTS` is
/// `SQL_ERROR`/`HY090`. `SQL_NTS` reads to the NUL; a non-negative length
/// selects that unit prefix. The name content and state rules are
/// [`handles::Statement::set_cursor_name_wide`]'s: the 128-unit maximum counts
/// `SQLWCHAR` units, and the rest matches the ANSI form.
#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn SQLSetCursorNameW(
    statement_handle: SQLHSTMT,
    cursor_name: *mut SQLWCHAR,
    name_length: SQLSMALLINT,
) -> SQLRETURN {
    crate::odbc::ffi::trace::traced_handle(
        "SQLSetCursorNameW",
        SQL_HANDLE_STMT,
        statement_handle,
        || {
            guard_with_handle(SQL_HANDLE_STMT, statement_handle, || {
                let Ok(StmtCtx { stmt_id, stmt, dbc }) =
                    StmtCtx::resolve_connected(statement_handle)
                else {
                    return SQL_INVALID_HANDLE;
                };
                clear_statement_diags(&stmt);
                if let Some(return_code) = active_phase_gate(&stmt) {
                    return return_code;
                }

                if cursor_name.is_null() {
                    stmt.diags().set(
                        SqlState::InvalidUseOfNullPointer,
                        0,
                        "Invalid use of null pointer",
                    );
                    return SQL_ERROR;
                }

                if name_length < 0 && name_length != SQL_NTS {
                    stmt.diags().invalid_length();
                    return SQL_ERROR;
                }

                // SAFETY: the caller guarantees the buffer is readable for
                // `name_length` units, or NUL-terminated for SQL_NTS.
                let name =
                    match unsafe { read_wide_string(cursor_name, SQLINTEGER::from(name_length)) } {
                        Ok(name) => name,
                        Err(DriverError::InvalidUtf16) => {
                            stmt.diags().invalid_character_value();
                            return SQL_ERROR;
                        }
                        Err(error) => {
                            stmt.diags().invalid_length_detail(error);
                            return SQL_ERROR;
                        }
                    };
                crate::trace::note_text("cursor_name", &name);

                stmt.set_cursor_name_wide(&dbc, stmt_id.get(), &name)
            })
        },
        move || {
            format!(
                "cursor_name={} name_length={name_length}",
                crate::odbc::ffi::trace::wide_arg(
                    cursor_name,
                    SQLINTEGER::from(name_length),
                    "cursor_name"
                )
            )
        },
    )
}

/// Copy a cursor name into an ANSI output buffer without splitting an encoded
/// character.
///
/// The copy keeps the longest prefix of whole characters whose encoding fits in
/// `buffer_length - 1` bytes, then writes a NUL terminator. It returns
/// `SQL_SUCCESS_WITH_INFO` when the full encoded name was not copied and
/// `SQL_SUCCESS` when it was.
///
/// # Safety
///
/// `destination` must be valid for `buffer_length` writable bytes. A null
/// output pointer is handled by the caller before this function is reached.
pub(super) unsafe fn write_ansi_whole_chars(
    destination: *mut SQLCHAR,
    buffer_length: SQLSMALLINT,
    name: &str,
) -> SQLRETURN {
    let capacity = (buffer_length as usize).saturating_sub(1);
    let mut prefix = String::new();
    let mut encoded_prefix = Vec::new();
    let mut fits = true;
    for character in name.chars() {
        let mut candidate = prefix.clone();
        candidate.push(character);
        let candidate_encoded = encode_ansi(&candidate);
        if candidate_encoded.len() > capacity {
            fits = false;
            break;
        }
        prefix = candidate;
        encoded_prefix = candidate_encoded;
    }

    if buffer_length > 0 {
        // SAFETY: the caller guarantees `buffer_length` writable bytes.
        unsafe {
            std::ptr::copy_nonoverlapping(
                encoded_prefix.as_ptr(),
                destination,
                encoded_prefix.len(),
            );
            *destination.add(encoded_prefix.len()) = 0;
        }
    }

    if fits {
        SQL_SUCCESS
    } else {
        SQL_SUCCESS_WITH_INFO
    }
}

/// Copy a cursor name into a wide output buffer, measured in `SQLWCHAR` units.
///
/// The copy keeps at most `buffer_length - 1` units, splitting a surrogate pair
/// that straddles that boundary, then writes a NUL terminator. It returns
/// `SQL_SUCCESS_WITH_INFO` whenever the full name was not copied (including a
/// zero or one-unit buffer) and `SQL_SUCCESS` when it was.
///
/// # Safety
///
/// `destination` must be valid for `buffer_length` writable units. A null
/// output pointer is handled by the caller before this function is reached.
unsafe fn write_wide_cursor_name(
    destination: *mut SQLWCHAR,
    buffer_length: SQLSMALLINT,
    name: &str,
) -> SQLRETURN {
    let encoded: Vec<SQLWCHAR> = name.encode_utf16().collect();
    let capacity = (buffer_length as usize).saturating_sub(1);
    let copied = encoded.len().min(capacity);

    if buffer_length > 0 {
        // SAFETY: the caller guarantees `buffer_length` writable units.
        unsafe {
            std::ptr::copy_nonoverlapping(encoded.as_ptr(), destination, copied);
            *destination.add(copied) = 0;
        }
    }

    if copied < encoded.len() {
        SQL_SUCCESS_WITH_INFO
    } else {
        SQL_SUCCESS
    }
}

/// Return the name of the cursor associated with the statement.
///
/// This is host-local: the name comes from the statement and no request is
/// sent to the sidecar. A stale token or a disconnected connection is
/// `SQL_INVALID_HANDLE`. `NameLengthPtr` receives the untruncated character
/// count. A negative `BufferLength` (including `SQL_NTS`) is `SQL_ERROR`/
/// `HY090`; a null `CursorName` writes no text and succeeds. The name is
/// truncated to the whole encoded characters that fit in `BufferLength - 1`
/// bytes plus a NUL whenever the full encoded name does not fit, which returns
/// `SQL_SUCCESS_WITH_INFO`/`01004`; an exact fit is `SQL_SUCCESS`. The stored
/// name survives prepare, execute, and cursor close; when the application never
/// called `SQLSetCursorName`, the statement's generated name (beginning
/// `SQL_CUR`) is reported.
#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn SQLGetCursorName(
    statement_handle: SQLHSTMT,
    cursor_name: *mut SQLCHAR,
    buffer_length: SQLSMALLINT,
    name_length: *mut SQLSMALLINT,
) -> SQLRETURN {
    crate::odbc::ffi::trace::traced_handle(
        "SQLGetCursorName",
        SQL_HANDLE_STMT,
        statement_handle,
        || {
            guard_with_handle(SQL_HANDLE_STMT, statement_handle, || {
                let Ok(StmtCtx { stmt, .. }) = StmtCtx::resolve_connected(statement_handle) else {
                    return SQL_INVALID_HANDLE;
                };
                clear_statement_diags(&stmt);
                if let Some(return_code) = active_phase_gate(&stmt) {
                    return return_code;
                }

                if buffer_length < 0 {
                    stmt.diags().invalid_length();
                    return SQL_ERROR;
                }

                let name = stmt.effective_cursor_name();
                // `NameLengthPtr` counts characters, excluding the terminator; the
                // ANSI buffer is encoded in the active code page.
                let full_length =
                    name.chars().count().min(SQLSMALLINT::MAX as usize) as SQLSMALLINT;
                if !name_length.is_null() {
                    // SAFETY: checked non-null above.
                    unsafe { *name_length = full_length };
                }

                if cursor_name.is_null() {
                    return SQL_SUCCESS;
                }

                // SAFETY: the caller guarantees `buffer_length` writable bytes and the
                // null pointer was handled above.
                let return_code =
                    unsafe { write_ansi_whole_chars(cursor_name, buffer_length, &name) };
                if return_code == SQL_SUCCESS_WITH_INFO {
                    stmt.diags().truncated_warning();
                }
                return_code
            })
        },
        move || {
            format!(
                "cursor_name={} buffer_length={buffer_length} name_length={}",
                crate::odbc::ffi::trace::pointer(cursor_name),
                crate::odbc::ffi::trace::pointer(name_length)
            )
        },
    )
}

/// Return the name of the cursor associated with the statement, wide form.
///
/// This is host-local like `SQLGetCursorName`; `CursorName` is UTF-16LE and
/// `BufferLength`/`NameLengthPtr` count `SQLWCHAR` (16-bit) units. A stale token
/// or a disconnected connection is `SQL_INVALID_HANDLE`. `NameLengthPtr`
/// receives the untruncated unit count. A negative `BufferLength` (including
/// `SQL_NTS`) is `SQL_ERROR`/`HY090`; a null `CursorName` writes no text and
/// succeeds. Truncation follows the captured unit-boundary rule: at most
/// `BufferLength - 1` units are copied (a surrogate pair straddling that
/// boundary is split) plus a NUL, and the call is
/// `SQL_SUCCESS_WITH_INFO`/`01004` whenever the full name does not fit,
/// including `BufferLength` 0 and 1. The stored name survives prepare, execute,
/// and cursor close; when the application never called `SQLSetCursorNameW`, the
/// statement's generated name (beginning `SQL_CUR`) is reported.
#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn SQLGetCursorNameW(
    statement_handle: SQLHSTMT,
    cursor_name: *mut SQLWCHAR,
    buffer_length: SQLSMALLINT,
    name_length: *mut SQLSMALLINT,
) -> SQLRETURN {
    crate::odbc::ffi::trace::traced_handle(
        "SQLGetCursorNameW",
        SQL_HANDLE_STMT,
        statement_handle,
        || {
            guard_with_handle(SQL_HANDLE_STMT, statement_handle, || {
                let Ok(StmtCtx { stmt, .. }) = StmtCtx::resolve_connected(statement_handle) else {
                    return SQL_INVALID_HANDLE;
                };
                clear_statement_diags(&stmt);
                if let Some(return_code) = active_phase_gate(&stmt) {
                    return return_code;
                }

                if buffer_length < 0 {
                    stmt.diags().invalid_length();
                    return SQL_ERROR;
                }

                let name = stmt.effective_cursor_name();
                // `NameLengthPtr` counts SQLWCHAR units, excluding the terminator.
                let full_length =
                    name.encode_utf16().count().min(SQLSMALLINT::MAX as usize) as SQLSMALLINT;
                if !name_length.is_null() {
                    // SAFETY: checked non-null above.
                    unsafe { *name_length = full_length };
                }

                if cursor_name.is_null() {
                    return SQL_SUCCESS;
                }

                // SAFETY: the caller guarantees `buffer_length` writable units and the
                // null pointer was handled above.
                let return_code =
                    unsafe { write_wide_cursor_name(cursor_name, buffer_length, &name) };
                if return_code == SQL_SUCCESS_WITH_INFO {
                    stmt.diags().truncated_warning();
                }
                return_code
            })
        },
        move || {
            format!(
                "cursor_name={} buffer_length={buffer_length} name_length={}",
                crate::odbc::ffi::trace::pointer(cursor_name),
                crate::odbc::ffi::trace::pointer(name_length)
            )
        },
    )
}

/// Close the cursor opened on the statement and discard pending results.
///
/// An open cursor sends `free_cursor` to the sidecar before the buffered
/// cursor is cleared; a failed release keeps it open. Closing when no cursor
/// is open stays host-local: `SQL_ERROR`/`24000` and no request. That
/// distinguishes it from `SQLFreeStmt(SQL_CLOSE)` (that option succeeds with
/// no cursor).
#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn SQLCloseCursor(statement_handle: SQLHSTMT) -> SQLRETURN {
    crate::odbc::ffi::trace::traced_handle(
        "SQLCloseCursor",
        SQL_HANDLE_STMT,
        statement_handle,
        || {
            guard_with_handle(SQL_HANDLE_STMT, statement_handle, || {
                let Ok(StmtCtx { stmt_id, stmt, dbc }) =
                    StmtCtx::resolve_connected(statement_handle)
                else {
                    return SQL_INVALID_HANDLE;
                };
                clear_statement_diags(&stmt);
                if let Some(return_code) = need_data_gate(&stmt) {
                    return return_code;
                }
                if let Some(return_code) = executing_gate(&stmt) {
                    return return_code;
                }

                if !stmt.has_open_cursor() {
                    // Closing during the streamed phase still discards the
                    // pending outputs even though there is no cursor to close.
                    if stmt.has_streamed_phase() || stmt.has_streamed_pending() {
                        stmt.discard_streamed();
                    }
                    stmt.diags().set(
                        SqlState::InvalidCursorState,
                        0,
                        "Invalid cursor state: the statement has no open cursor",
                    );
                    return SQL_ERROR;
                }
                // Closing the cursor returns the statement to its prepared state (with
                // the prepare-time IRD) or, for a direct execute, to idle.
                let return_code = release_cursor(&stmt, &dbc, dbc.env(), stmt_id);
                if return_code == SQL_SUCCESS || return_code == SQL_SUCCESS_WITH_INFO {
                    stmt.discard_streamed();
                }
                return_code
            })
        },
        String::new,
    )
}

/// Close the cursor, release bindings or parameters, or drop the statement
/// handle.
///
/// `SQL_CLOSE` with an open cursor sends `free_cursor` and clears the buffer
/// only after the sidecar releases it; with no cursor it succeeds with no
/// effect and sends nothing.
#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn SQLFreeStmt(
    statement_handle: SQLHSTMT,
    option: SQLUSMALLINT,
) -> SQLRETURN {
    crate::odbc::ffi::trace::traced_handle(
        "SQLFreeStmt",
        SQL_HANDLE_STMT,
        statement_handle,
        || {
            guard_with_handle(SQL_HANDLE_STMT, statement_handle, || {
                let Ok(StmtCtx { stmt_id, stmt, dbc }) =
                    StmtCtx::resolve_connected(statement_handle)
                else {
                    return SQL_INVALID_HANDLE;
                };
                clear_statement_diags(&stmt);
                if let Some(return_code) = need_data_gate(&stmt) {
                    return return_code;
                }
                if let Some(return_code) = executing_gate(&stmt) {
                    return return_code;
                }

                match option {
                    SQL_CLOSE => {
                        // Closing discards any pending streamed outputs without
                        // write-back, both with and without an open cursor.
                        stmt.discard_streamed();
                        // Closing an open cursor releases the sidecar cursor state and
                        // discards pending results; a later SQLFetch finds no open
                        // cursor (`HY010`). A prepared statement keeps its query and
                        // returns to the prepared IRD. With no cursor open the option
                        // has no effect and sends nothing.
                        if !stmt.has_open_cursor() {
                            return SQL_SUCCESS;
                        }
                        release_cursor(&stmt, &dbc, dbc.env(), stmt_id)
                    }
                    // Unbind the ordinary columns and reset SQL_DESC_COUNT to 0; the
                    // bookmark record and its binding are kept. With nothing bound this
                    // still succeeds.
                    SQL_UNBIND => {
                        stmt.effective_ard().clear_bindings();
                        SQL_SUCCESS
                    }
                    // Release every parameter binding; with nothing bound this still
                    // succeeds. `SQL_DESC_COUNT` of the APD returns to 0.
                    SQL_RESET_PARAMS => {
                        if let Some(return_code) = streamed_phase_gate(&stmt) {
                            return return_code;
                        }
                        stmt.effective_apd().clear_parameters();
                        stmt.ipd().clear_parameters();
                        SQL_SUCCESS
                    }
                    SQL_DROP => {
                        // Release the sidecar statement and invalidate the token.
                        notify_free_stmt(&stmt);
                        handles::free(SQL_HANDLE_STMT, statement_handle)
                    }
                    _ => {
                        stmt.diags().set(
                            SqlState::InvalidAttributeIdentifier,
                            0,
                            "Option type out of range",
                        );
                        SQL_ERROR
                    }
                }
            })
        },
        move || format!("option={option}"),
    )
}

// -------------------------------------------------------------------------
// Statement attributes
// -------------------------------------------------------------------------

/// `SQLSetStmtAttr`: record one host-local statement attribute.
#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn SQLSetStmtAttr(
    statement_handle: SQLHSTMT,
    attribute: SQLINTEGER,
    value_pointer: SQLPOINTER,
    _string_length: SQLINTEGER,
) -> SQLRETURN {
    crate::odbc::ffi::trace::traced_handle(
        "SQLSetStmtAttr",
        SQL_HANDLE_STMT,
        statement_handle,
        || {
            guard_with_handle(SQL_HANDLE_STMT, statement_handle, || {
                // SAFETY: the caller guarantees the handle and value pointer.
                unsafe { set_stmt_attr(statement_handle, attribute, value_pointer) }
            })
        },
        move || {
            crate::odbc::ffi::trace::set_stmt_attr_args(attribute, value_pointer, _string_length)
        },
    )
}

/// `SQLSetStmtAttrW`: the wide form of `SQLSetStmtAttr`.
///
/// Every statement attribute this host accepts is an integer or a pointer, so
/// the wide form is behaviorally identical to ANSI: `ValuePtr` is passed by
/// value and `StringLength` is ignored. There is no character path and
/// therefore no `HY009`/`HY090`/`01004` through an accepted attribute.
#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn SQLSetStmtAttrW(
    statement_handle: SQLHSTMT,
    attribute: SQLINTEGER,
    value_pointer: SQLPOINTER,
    _string_length: SQLINTEGER,
) -> SQLRETURN {
    crate::odbc::ffi::trace::traced_handle(
        "SQLSetStmtAttrW",
        SQL_HANDLE_STMT,
        statement_handle,
        || {
            guard_with_handle(SQL_HANDLE_STMT, statement_handle, || {
                // SAFETY: the caller guarantees the handle and value pointer.
                unsafe { set_stmt_attr(statement_handle, attribute, value_pointer) }
            })
        },
        move || {
            crate::odbc::ffi::trace::set_stmt_attr_args(attribute, value_pointer, _string_length)
        },
    )
}

/// Apply `SQLSetStmtAttr` to `SQL_ATTR_APP_ROW_DESC` or
/// `SQL_ATTR_APP_PARAM_DESC`.
///
/// `ValuePtr` is an `SQLHDESC`. `SQL_NULL_DESC` (the null handle) or the
/// statement's own implicit descriptor for that attribute reverts to the
/// implicit descriptor. Any other implicitly allocated descriptor is `HY017`,
/// and an explicitly allocated descriptor not on the statement's connection,
/// or one freed concurrently before the association, is `HY024`. An explicit
/// descriptor on the connection is associated with the statement and reported
/// by `SQLGetStmtAttr`.
fn set_app_descriptor(
    stmt: &handles::Statement,
    attribute: SQLINTEGER,
    value_pointer: SQLPOINTER,
) -> SQLRETURN {
    let Some(implicit) = stmt.implicit_descriptor_handle(attribute) else {
        return SQL_INVALID_HANDLE;
    };
    // SQL_NULL_DESC is the null handle: revert to the implicit descriptor.
    let Some(handle) = handles::from_handle(value_pointer as SQLHANDLE) else {
        stmt.clear_app_descriptor(attribute);
        return SQL_SUCCESS;
    };
    let Ok(DescCtx {
        desc: descriptor, ..
    }) = DescCtx::resolve(handle as SQLHANDLE)
    else {
        stmt.diags().set(
            SqlState::InvalidAttributeValue,
            0,
            "Invalid attribute value: ValuePtr is not a descriptor handle",
        );
        return SQL_ERROR;
    };
    if descriptor.kind().is_some() {
        // The statement's own implicit descriptor is the revert target; every
        // other implicitly allocated descriptor cannot be associated.
        if handle == implicit {
            stmt.clear_app_descriptor(attribute);
            return SQL_SUCCESS;
        }
        stmt.diags().set(
            SqlState::InvalidUseOfAutoAllocatedDesc,
            0,
            "Invalid use of an automatically allocated descriptor handle",
        );
        return SQL_ERROR;
    }
    if descriptor.parent().connection() != Some(stmt.connection().handle()) {
        stmt.diags().set(
            SqlState::InvalidAttributeValue,
            0,
            "Invalid attribute value: the descriptor is not on the statement's connection",
        );
        return SQL_ERROR;
    }
    apply_app_descriptor(stmt, attribute, handle, descriptor)
}

/// Associate an explicit descriptor with one application descriptor
/// attribute, mapping a rejected association to `SQL_ERROR`/`HY024`.
fn apply_app_descriptor(
    stmt: &handles::Statement,
    attribute: SQLINTEGER,
    handle: usize,
    descriptor: std::sync::Arc<handles::Descriptor>,
) -> SQLRETURN {
    if !stmt.associate_app_descriptor(attribute, handles::DescId::from(handle), descriptor) {
        stmt.diags().set(
            SqlState::InvalidAttributeValue,
            0,
            "Invalid attribute value: the descriptor handle is no longer valid",
        );
        return SQL_ERROR;
    }
    SQL_SUCCESS
}

/// Send one forwarded statement attribute request under the statement's
/// `SQL_ATTR_QUERY_TIMEOUT` deadline and return the reply (ADR 0012 decision 6).
///
/// The body is built after the channel is acquired, from the connection's
/// current sidecar id.
///
/// No registry or object lock is held across the round trip; the caller owns
/// the statement, connection, and environment handles.
fn attribute_reply(
    stmt: &handles::Statement,
    dbc: &handles::Connection,
    env: &handles::Environment,
    build: impl FnOnce(u64) -> request::Body,
) -> Result<AttributeResponse, OdbcError> {
    request_attribute(env, dbc, build, stmt.attributes().query_timeout())
}

/// Forward a statement attribute set to the sidecar by its raw identifier and
/// value (ADR 0012 decision 3); the sidecar owns the policy.
fn forward_set_attribute(
    stmt: &handles::Statement,
    dbc: &handles::Connection,
    env: &handles::Environment,
    statement_id: WireStmtId,
    attribute: SQLINTEGER,
    value_pointer: SQLPOINTER,
) -> SQLRETURN {
    let reply = attribute_reply(stmt, dbc, env, |connection_id| {
        request::Body::SetAttribute(SetAttributeRequest {
            scope: AttributeScope::Statement as i32,
            connection_id,
            statement_id: statement_id.get(),
            attribute,
            value: Some(set_attribute_request::Value::Integer(
                value_pointer as usize as u64,
            )),
        })
    });
    match reply {
        Ok(reply) => map_reply(stmt.diags(), &reply),
        Err(error) => finish_dbc(stmt.diags(), env, dbc, Err(error)),
    }
}

/// Forward a statement attribute get and return the sidecar's reply.
fn forward_get_attribute(
    stmt: &handles::Statement,
    dbc: &handles::Connection,
    env: &handles::Environment,
    statement_id: WireStmtId,
    attribute: SQLINTEGER,
) -> Result<AttributeResponse, OdbcError> {
    attribute_reply(stmt, dbc, env, |connection_id| {
        request::Body::GetAttribute(GetAttributeRequest {
            scope: AttributeScope::Statement as i32,
            connection_id,
            statement_id: statement_id.get(),
            attribute,
        })
    })
}

/// The parameter-array attributes live in the APD/IPD headers (ADR 0029),
/// sharing the descriptor header store with `SQLSetDescField`. The set-time
/// capability gate on `SQL_ATTR_PARAMSET_SIZE` above one is the reference's
/// support probe. Returns `None` when the attribute is not one of the six.
fn set_param_array_attr(
    stmt: &handles::Statement,
    dbc: &handles::Connection,
    attribute: SQLINTEGER,
    value_pointer: SQLPOINTER,
) -> Option<SQLRETURN> {
    let apd = stmt.effective_apd();
    Some(match attribute {
        SQL_ATTR_PARAM_BIND_TYPE => {
            match handles::set_param_bind_type(&apd, value_pointer as isize) {
                Ok(_) => SQL_SUCCESS,
                Err(error) => set_attribute_error(stmt.diags(), &error),
            }
        }
        SQL_ATTR_PARAM_BIND_OFFSET_PTR => {
            handles::set_param_bind_offset_ptr(&apd, value_pointer as usize);
            SQL_SUCCESS
        }
        SQL_ATTR_PARAM_OPERATION_PTR => {
            handles::set_param_operation_ptr(&apd, value_pointer as usize);
            SQL_SUCCESS
        }
        SQL_ATTR_PARAM_STATUS_PTR => {
            handles::set_param_status_ptr(stmt.ipd(), value_pointer as usize);
            SQL_SUCCESS
        }
        SQL_ATTR_PARAMS_PROCESSED_PTR => {
            handles::set_param_processed_ptr(stmt.ipd(), value_pointer as usize);
            SQL_SUCCESS
        }
        SQL_ATTR_PARAMSET_SIZE => {
            let supported = dbc.capabilities().supports_parameter_arrays;
            match handles::set_param_set_size(&apd, value_pointer as isize, supported) {
                Ok(_) => SQL_SUCCESS,
                Err(error) => set_attribute_error(stmt.diags(), &error),
            }
        }
        _ => return None,
    })
}

/// Shared body of `SQLSetStmtAttr` / `SQLSetStmtAttrW`.
unsafe fn set_stmt_attr(
    statement_handle: SQLHSTMT,
    attribute: SQLINTEGER,
    value_pointer: SQLPOINTER,
) -> SQLRETURN {
    let Ok(StmtCtx { stmt_id, stmt, dbc }) = StmtCtx::resolve_connected(statement_handle) else {
        return SQL_INVALID_HANDLE;
    };
    clear_statement_diags(&stmt);
    if let Some(return_code) = active_phase_gate(&stmt) {
        return return_code;
    }

    // The implementation descriptors are read-only: they are allocated and
    // owned by the statement, so binding one is invalid use of an
    // automatically allocated descriptor handle.
    if matches!(attribute, SQL_ATTR_IMP_ROW_DESC | SQL_ATTR_IMP_PARAM_DESC) {
        stmt.diags().set(
            SqlState::InvalidUseOfAutoAllocatedDesc,
            0,
            "Invalid use of an automatically allocated descriptor handle",
        );
        return SQL_ERROR;
    }

    // The application descriptors accept an explicitly allocated descriptor on
    // the statement's connection. A null handle or the statement's own implicit
    // handle reverts to the implicit descriptor; any other implicit descriptor
    // is HY017 and an explicit descriptor from another connection is HY024.
    if matches!(attribute, SQL_ATTR_APP_ROW_DESC | SQL_ATTR_APP_PARAM_DESC) {
        return set_app_descriptor(&stmt, attribute, value_pointer);
    }

    // The reference forbids changing these cursor-shaping attributes while
    // a cursor is open (`24000`) or a statement is prepared (`HY011`). The
    // host accepts only the values it supports (the defaults, plus static
    // when the sidecar advertises it), but the sequencing rule holds for a
    // set to the current value too.
    if matches!(
        attribute,
        SQL_ATTR_CONCURRENCY
            | SQL_ATTR_CURSOR_TYPE
            | SQL_ATTR_SIMULATE_CURSOR
            | SQL_ATTR_USE_BOOKMARKS
    ) {
        if stmt.has_open_cursor() {
            stmt.diags().set(
                SqlState::InvalidCursorState,
                0,
                "Invalid cursor state: the attribute cannot be set while a cursor is open",
            );
            return SQL_ERROR;
        }
        if stmt.is_prepared() {
            stmt.diags().set(
                SqlState::AttributeCannotBeSetNow,
                0,
                "Attribute cannot be set now: the statement is prepared",
            );
            return SQL_ERROR;
        }
    }

    // The row binding orientation, its offset, the rowset size, and the two
    // rowset output pointers live in the statement's application descriptors,
    // so `SQLSetStmtAttr` and `SQLSetDescField` share one store. The ARD
    // attributes follow the currently associated ARD; the IRD output pointers
    // stay on the implicit IRD. All take effect on the next fetch and have no
    // cursor/prepared gate.
    let ard = stmt.effective_ard();
    match attribute {
        SQL_ATTR_ROW_BIND_TYPE => {
            return match handles::set_row_bind_type(&ard, value_pointer as isize) {
                Ok(AttributeSet::Applied) => SQL_SUCCESS,
                Ok(AttributeSet::Substituted(message)) => {
                    stmt.diags()
                        .push(Severity::Warning, SqlState::OptionValueChanged, 0, message);
                    SQL_SUCCESS_WITH_INFO
                }
                Err(error) => set_attribute_error(stmt.diags(), &error),
            };
        }
        SQL_ATTR_ROW_BIND_OFFSET_PTR => {
            handles::set_row_bind_offset_ptr(&ard, value_pointer as usize);
            return SQL_SUCCESS;
        }
        SQL_ATTR_ROW_ARRAY_SIZE | SQL_ROWSET_SIZE => {
            return match handles::set_row_array_size(&ard, value_pointer as isize) {
                Ok(_) => SQL_SUCCESS,
                Err(error) => set_attribute_error(stmt.diags(), &error),
            };
        }
        SQL_ATTR_ROW_STATUS_PTR => {
            handles::set_row_status_ptr(stmt.ird(), value_pointer as usize);
            return SQL_SUCCESS;
        }
        SQL_ATTR_ROW_OPERATION_PTR => {
            handles::set_row_operation_ptr(&ard, value_pointer as usize);
            return SQL_SUCCESS;
        }
        SQL_ATTR_ROWS_FETCHED_PTR => {
            handles::set_rows_fetched_ptr(stmt.ird(), value_pointer as usize);
            return SQL_SUCCESS;
        }
        _ => {}
    }

    if let Some(return_code) = set_param_array_attr(&stmt, &dbc, attribute, value_pointer) {
        return return_code;
    }

    // Every remaining identifier is forwarded to the sidecar, which owns its
    // validation, storage, substitution, and readback (ADR 0012 decision 3).
    // The host never pre-checks a forwarded value; a rejection is mapped from
    // the reply.
    if !attributes::StatementAttributes::owns(attribute) {
        let env = dbc.env().clone();
        return forward_set_attribute(
            &stmt,
            &dbc,
            &env,
            WireStmtId::from(stmt_id),
            attribute,
            value_pointer,
        );
    }

    // Every statement attribute this host accepts is an integer (or a
    // pointer) passed by value in ValuePtr. A static cursor type is accepted
    // only when the connected sidecar advertised it (ADR 0010 decision 2).
    // `SQL_ATTR_MAX_ROWS` and `SQL_ATTR_KEYSET_SIZE` record the request but
    // keep the effective value the open cursor was installed with (ADR 0012
    // decision 2).
    let cursor_open =
        matches!(attribute, SQL_ATTR_MAX_ROWS | SQL_ATTR_KEYSET_SIZE) && stmt.has_open_cursor();
    let capabilities = dbc.capabilities();
    let static_supported = capabilities.supports_static_cursor;
    let bookmarks_supported = capabilities.bookmarks();
    let set_pos_supported = static_supported && capabilities.supports_set_pos;
    match stmt.attributes().set(
        attribute,
        value_pointer as isize,
        CursorCapabilities {
            static_cursor: static_supported,
            bookmarks: bookmarks_supported,
            set_pos: set_pos_supported,
        },
        cursor_open,
    ) {
        Ok(AttributeSet::Applied) => SQL_SUCCESS,
        Ok(AttributeSet::Substituted(message)) => {
            stmt.diags()
                .push(Severity::Warning, SqlState::OptionValueChanged, 0, message);
            SQL_SUCCESS_WITH_INFO
        }
        Err(error) => set_attribute_error(stmt.diags(), &error),
    }
}

/// `SQLGetStmtAttr`: read one host-local statement attribute.
#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn SQLGetStmtAttr(
    statement_handle: SQLHSTMT,
    attribute: SQLINTEGER,
    value_pointer: SQLPOINTER,
    buffer_length: SQLINTEGER,
    string_length_pointer: *mut SQLINTEGER,
) -> SQLRETURN {
    crate::odbc::ffi::trace::traced_handle(
        "SQLGetStmtAttr",
        SQL_HANDLE_STMT,
        statement_handle,
        || {
            guard_with_handle(SQL_HANDLE_STMT, statement_handle, || {
                // SAFETY: the caller guarantees the output buffers.
                unsafe {
                    get_stmt_attr(
                        statement_handle,
                        attribute,
                        value_pointer,
                        buffer_length,
                        string_length_pointer,
                    )
                }
            })
        },
        move || {
            format!(
                "attr={attribute} value={} length={buffer_length} string_length={}",
                crate::odbc::ffi::trace::pointer(value_pointer),
                crate::odbc::ffi::trace::pointer(string_length_pointer)
            )
        },
    )
}

/// `SQLGetStmtAttrW`: the wide form of `SQLGetStmtAttr`.
///
/// Every accepted statement attribute is an integer, so the wide form is
/// behaviorally identical to ANSI: it writes the ANSI C width and ignores
/// `BufferLength` and `StringLengthPtr`. There is no character path and
/// therefore no `01004`.
#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn SQLGetStmtAttrW(
    statement_handle: SQLHSTMT,
    attribute: SQLINTEGER,
    value_pointer: SQLPOINTER,
    buffer_length: SQLINTEGER,
    string_length_pointer: *mut SQLINTEGER,
) -> SQLRETURN {
    crate::odbc::ffi::trace::traced_handle(
        "SQLGetStmtAttrW",
        SQL_HANDLE_STMT,
        statement_handle,
        || {
            guard_with_handle(SQL_HANDLE_STMT, statement_handle, || {
                // SAFETY: the caller guarantees the output buffers.
                unsafe {
                    get_stmt_attr(
                        statement_handle,
                        attribute,
                        value_pointer,
                        buffer_length,
                        string_length_pointer,
                    )
                }
            })
        },
        move || {
            format!(
                "attr={attribute} value={} length={buffer_length} string_length={}",
                crate::odbc::ffi::trace::pointer(value_pointer),
                crate::odbc::ffi::trace::pointer(string_length_pointer)
            )
        },
    )
}

/// Shared body of `SQLGetStmtAttr` / `SQLGetStmtAttrW`.
///
/// # Safety
///
/// `value_pointer` must be null or writable for the attribute's output width,
/// and `string_length_pointer` must be null or writable.
unsafe fn get_stmt_attr(
    statement_handle: SQLHSTMT,
    attribute: SQLINTEGER,
    value_pointer: SQLPOINTER,
    buffer_length: SQLINTEGER,
    string_length_pointer: *mut SQLINTEGER,
) -> SQLRETURN {
    let Ok(StmtCtx { stmt_id, stmt, dbc }) = StmtCtx::resolve_connected(statement_handle) else {
        return SQL_INVALID_HANDLE;
    };
    clear_statement_diags(&stmt);
    if let Some(return_code) = need_data_gate(&stmt) {
        return return_code;
    }
    if let Some(return_code) = executing_gate(&stmt) {
        return return_code;
    }

    let value = if attribute == SQL_ATTR_ROW_BIND_TYPE {
        // The statement getter writes SQLUINTEGER (4 bytes), so a stored value
        // above SQLUINTEGER::MAX reads back its low 32 bits.
        AttributeValue::Integer(stmt.effective_ard().bind_type())
    } else if attribute == SQL_ATTR_ROW_BIND_OFFSET_PTR {
        AttributeValue::Integer(stmt.effective_ard().bind_offset_ptr() as isize)
    } else if attribute == SQL_ATTR_ROW_ARRAY_SIZE || attribute == SQL_ROWSET_SIZE {
        AttributeValue::Integer(stmt.effective_ard().array_size())
    } else if attribute == SQL_ATTR_ROW_STATUS_PTR {
        AttributeValue::Integer(stmt.ird().array_status_ptr() as isize)
    } else if attribute == SQL_ATTR_ROW_OPERATION_PTR {
        AttributeValue::Integer(stmt.effective_ard().array_status_ptr() as isize)
    } else if attribute == SQL_ATTR_ROWS_FETCHED_PTR {
        AttributeValue::Integer(stmt.ird().rows_processed_ptr() as isize)
    } else if attribute == SQL_ATTR_PARAM_BIND_TYPE {
        AttributeValue::Integer(stmt.effective_apd().bind_type())
    } else if attribute == SQL_ATTR_PARAM_BIND_OFFSET_PTR {
        AttributeValue::Integer(stmt.effective_apd().bind_offset_ptr() as isize)
    } else if attribute == SQL_ATTR_PARAM_OPERATION_PTR {
        AttributeValue::Integer(stmt.effective_apd().array_status_ptr() as isize)
    } else if attribute == SQL_ATTR_PARAM_STATUS_PTR {
        AttributeValue::Integer(stmt.ipd().array_status_ptr() as isize)
    } else if attribute == SQL_ATTR_PARAMS_PROCESSED_PTR {
        AttributeValue::Integer(stmt.ipd().rows_processed_ptr() as isize)
    } else if attribute == SQL_ATTR_PARAMSET_SIZE {
        AttributeValue::Integer(stmt.effective_apd().array_size())
    } else if let Some(handle) = stmt.descriptor_handle(attribute) {
        // The four implicit descriptors are reachable through a stable token,
        // written at SQLULEN width.
        AttributeValue::Integer(handle as isize)
    } else if attribute == SQL_ATTR_ROW_NUMBER {
        match stmt.row_number_state() {
            handles::RowNumberState::Positioned(row) => AttributeValue::Integer(row as isize),
            handles::RowNumberState::Invalid => {
                stmt.diags().set(
                    SqlState::InvalidCursorPosition,
                    0,
                    "Invalid cursor position: the row was deleted or could not be fetched",
                );
                return SQL_ERROR;
            }
            handles::RowNumberState::NotPositioned => {
                stmt.diags().set(
                    SqlState::InvalidCursorState,
                    0,
                    "Invalid cursor state: no row is positioned",
                );
                return SQL_ERROR;
            }
        }
    } else if attribute == SQL_ATTR_ASYNC_ENABLE {
        AttributeValue::Integer(
            stmt.attributes()
                .effective_async_enable(dbc.attributes().async_enable()),
        )
    } else if attributes::StatementAttributes::owns(attribute) {
        match stmt.attributes().get(attribute) {
            Ok(value) => value,
            Err(error) => return set_attribute_error(stmt.diags(), &error),
        }
    } else {
        let env = dbc.env().clone();
        let reply =
            match forward_get_attribute(&stmt, &dbc, &env, WireStmtId::from(stmt_id), attribute) {
                Ok(reply) => reply,
                Err(error) => return finish_dbc(stmt.diags(), &env, &dbc, Err(error)),
            };
        match map_reply(stmt.diags(), &reply) {
            SQL_SUCCESS | SQL_SUCCESS_WITH_INFO => match reply.value {
                Some(attribute_response::Value::Integer(value)) => {
                    AttributeValue::Integer(value as isize)
                }
                Some(attribute_response::Value::Text(text)) => AttributeValue::Text(text),
                Some(attribute_response::Value::Null(_)) | None => {
                    stmt.diags().set(
                        SqlState::GeneralError,
                        0,
                        "The sidecar returned no attribute value",
                    );
                    return SQL_ERROR;
                }
            },
            SQL_NO_DATA => return finish_dbc(stmt.diags(), &env, &dbc, Ok(SqlOk::NoData)),
            code => return code,
        }
    };
    // SAFETY: forwarded from the caller.
    unsafe {
        write_attribute_output::<Ansi>(
            stmt.diags(),
            attribute,
            value,
            value_pointer,
            buffer_length,
            string_length_pointer,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{apply_app_descriptor, set_app_descriptor};
    use crate::odbc::handles;
    use crate::odbc::{
        SQL_ATTR_APP_ROW_DESC, SQL_ERROR, SQL_HANDLE_DBC, SQL_HANDLE_DESC, SQL_HANDLE_ENV,
        SQL_HANDLE_STMT, SQL_SUCCESS, SQLPOINTER,
    };

    #[test]
    fn set_app_descriptor_with_a_freed_handle_is_hy024_and_keeps_the_implicit_descriptor() {
        let env = handles::alloc_env();
        let dbc = handles::alloc_dbc(env, handles::WireConnId::new(1)).expect("dbc");
        handles::get_dbc(dbc).expect("dbc").mark_connected();
        let stmt_id = handles::alloc_stmt(dbc).expect("stmt");
        let statement = handles::get_stmt(stmt_id).expect("statement");
        let desc_id = handles::alloc_desc(dbc).expect("desc");
        let desc_handle = handles::to_handle(desc_id.get());

        // A live descriptor associates and reports its token.
        assert_eq!(
            set_app_descriptor(&statement, SQL_ATTR_APP_ROW_DESC, desc_handle as SQLPOINTER),
            SQL_SUCCESS
        );
        assert_eq!(
            statement.descriptor_handle(SQL_ATTR_APP_ROW_DESC),
            Some(desc_id.get())
        );

        // Freeing the descriptor reverts the statement to the implicit ARD.
        assert_eq!(handles::free(SQL_HANDLE_DESC, desc_handle), SQL_SUCCESS);
        let implicit = statement.implicit_descriptor_handle(SQL_ATTR_APP_ROW_DESC);
        assert_eq!(statement.descriptor_handle(SQL_ATTR_APP_ROW_DESC), implicit);

        // A freed (unresolvable) descriptor handle is HY024 and leaves the
        // implicit descriptor associated.
        assert_eq!(
            set_app_descriptor(&statement, SQL_ATTR_APP_ROW_DESC, desc_handle as SQLPOINTER),
            SQL_ERROR
        );
        let records = statement.diags().records();
        assert!(
            records.iter().any(|record| record.state_str() == "HY024"),
            "expected HY024, got {records:?}"
        );
        assert_eq!(statement.descriptor_handle(SQL_ATTR_APP_ROW_DESC), implicit);

        assert_eq!(
            handles::free(SQL_HANDLE_STMT, handles::to_handle(stmt_id.get())),
            SQL_SUCCESS
        );
        assert_eq!(
            handles::free(SQL_HANDLE_DBC, handles::to_handle(dbc.get())),
            SQL_SUCCESS
        );
        assert_eq!(
            handles::free(SQL_HANDLE_ENV, handles::to_handle(env.get())),
            SQL_SUCCESS
        );
    }

    #[test]
    fn apply_app_descriptor_rejects_a_freed_descriptor_arc() {
        let env = handles::alloc_env();
        let dbc = handles::alloc_dbc(env, handles::WireConnId::new(1)).expect("dbc");
        handles::get_dbc(dbc).expect("dbc").mark_connected();
        let stmt_id = handles::alloc_stmt(dbc).expect("stmt");
        let statement = handles::get_stmt(stmt_id).expect("statement");
        let desc_id = handles::alloc_desc(dbc).expect("desc");
        let desc_handle = handles::to_handle(desc_id.get());

        // Resolve the descriptor Arc before the free, as `set_app_descriptor`
        // does. The free leaves the token non-live, so the association step
        // itself rejects it even though the Arc is still held.
        let descriptor = handles::get_desc(desc_id).expect("descriptor");
        assert_eq!(handles::free(SQL_HANDLE_DESC, desc_handle), SQL_SUCCESS);

        let result =
            apply_app_descriptor(&statement, SQL_ATTR_APP_ROW_DESC, desc_id.get(), descriptor);
        let records = statement.diags().records();
        let has_hy024 = records.iter().any(|record| record.state_str() == "HY024");
        let implicit = statement.implicit_descriptor_handle(SQL_ATTR_APP_ROW_DESC);
        let associated = statement.descriptor_handle(SQL_ATTR_APP_ROW_DESC);

        assert_eq!(
            handles::free(SQL_HANDLE_STMT, handles::to_handle(stmt_id.get())),
            SQL_SUCCESS
        );
        assert_eq!(
            handles::free(SQL_HANDLE_DBC, handles::to_handle(dbc.get())),
            SQL_SUCCESS
        );
        assert_eq!(
            handles::free(SQL_HANDLE_ENV, handles::to_handle(env.get())),
            SQL_SUCCESS
        );

        assert_eq!(result, SQL_ERROR);
        assert!(has_hy024, "expected HY024, got {records:?}");
        assert_eq!(associated, implicit);
    }
}
