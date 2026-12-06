//! Connection entrypoints and their shared helpers.

use std::sync::atomic::Ordering;

use flex_odbc_proto::{ConnectRequest, DisconnectRequest, FreeConnectRequest, request, response};

use crate::odbc::attributes::AttributeValue;
use crate::odbc::handles::{self, Connection};
use crate::odbc::info::{self, InfoError, InfoValue};
use crate::odbc::*;

use super::common::{
    guard, guard_with_handle, handle_operation, set_attribute_error, write_attribute_output,
};
use super::strings::{
    MAX_STRING_UNITS, quote_value, read_bytes, read_string, read_wide_string, write_output_string,
    write_wide_output_string, write_wide_output_string_bytes,
};

#[unsafe(no_mangle)]
pub unsafe extern "system" fn SQLConnect(
    connection_handle: SQLHDBC,
    server_name: *mut SQLCHAR,
    name_length_1: SQLSMALLINT,
    user_name: *mut SQLCHAR,
    name_length_2: SQLSMALLINT,
    authentication: *mut SQLCHAR,
    name_length_3: SQLSMALLINT,
) -> SQLRETURN {
    guard_with_handle(SQL_HANDLE_DBC, connection_handle, || {
        let Some(dbc_id) = handles::from_handle(connection_handle) else {
            return SQL_INVALID_HANDLE;
        };
        let Some(dbc) = handles::get_dbc(dbc_id) else {
            return SQL_INVALID_HANDLE;
        };
        dbc.diags.clear();

        let read = |ptr: *mut SQLCHAR, length: SQLSMALLINT, what: &str| -> Option<String> {
            // SAFETY: the caller guarantees the pointer/length pair is valid.
            match unsafe { read_string(ptr, i32::from(length)) } {
                Ok(value) => Some(value),
                Err(error) => {
                    dbc.diags.set(
                        "HY090",
                        0,
                        format!("Invalid {what} length or buffer: {error}"),
                    );
                    None
                }
            }
        };

        let Some(server) = read(server_name, name_length_1, "server name") else {
            return SQL_ERROR;
        };
        let Some(user) = read(user_name, name_length_2, "user name") else {
            return SQL_ERROR;
        };
        let Some(auth) = read(authentication, name_length_3, "authentication") else {
            return SQL_ERROR;
        };

        if server.trim().is_empty() {
            dbc.diags.set("IM002", 0, "The data source name is empty");
            return SQL_ERROR;
        }

        // SQLConnect has no output buffer; build the equivalent connection
        // string and use the same path as SQLDriverConnect.
        let mut connection_string = String::new();
        for (key, value) in [("DSN", server), ("UID", user), ("PWD", auth)] {
            if !value.is_empty() {
                connection_string.push_str(key);
                connection_string.push('=');
                connection_string.push_str(&quote_value(&value));
                connection_string.push(';');
            }
        }

        connect(&dbc, &connection_string).0
    })
}

/// `SQLConnectW`: the wide form of `SQLConnect`.
///
/// The three string arguments arrive as UTF-16LE and their lengths are
/// `SQLWCHAR` (16-bit unit) counts. The entrypoint decodes them, builds the same
/// `DSN`/`UID`/`PWD` connection string as the ANSI form, and uses the shared
/// `connect` path. There are no output arguments.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn SQLConnectW(
    connection_handle: SQLHDBC,
    server_name: *mut SQLWCHAR,
    name_length_1: SQLSMALLINT,
    user_name: *mut SQLWCHAR,
    name_length_2: SQLSMALLINT,
    authentication: *mut SQLWCHAR,
    name_length_3: SQLSMALLINT,
) -> SQLRETURN {
    guard_with_handle(SQL_HANDLE_DBC, connection_handle, || {
        let Some(dbc_id) = handles::from_handle(connection_handle) else {
            return SQL_INVALID_HANDLE;
        };
        let Some(dbc) = handles::get_dbc(dbc_id) else {
            return SQL_INVALID_HANDLE;
        };
        dbc.diags.clear();

        let read = |ptr: *mut SQLWCHAR, length: SQLSMALLINT, what: &str| -> Option<String> {
            // SAFETY: the caller guarantees the pointer/length pair is valid.
            match unsafe { read_wide_string(ptr, i32::from(length)) } {
                Ok(value) => Some(value),
                Err(error) => {
                    dbc.diags.set(
                        "HY090",
                        0,
                        format!("Invalid {what} length or buffer: {error}"),
                    );
                    None
                }
            }
        };

        let Some(server) = read(server_name, name_length_1, "server name") else {
            return SQL_ERROR;
        };
        let Some(user) = read(user_name, name_length_2, "user name") else {
            return SQL_ERROR;
        };
        let Some(auth) = read(authentication, name_length_3, "authentication") else {
            return SQL_ERROR;
        };

        if server.trim().is_empty() {
            dbc.diags.set("IM002", 0, "The data source name is empty");
            return SQL_ERROR;
        }

        // SQLConnectW has no output buffer; build the equivalent connection
        // string and use the same path as SQLConnect.
        let mut connection_string = String::new();
        for (key, value) in [("DSN", server), ("UID", user), ("PWD", auth)] {
            if !value.is_empty() {
                connection_string.push_str(key);
                connection_string.push('=');
                connection_string.push_str(&quote_value(&value));
                connection_string.push(';');
            }
        }

        connect(&dbc, &connection_string).0
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "system" fn SQLDriverConnect(
    connection_handle: SQLHDBC,
    _window_handle: SQLHWND,
    in_connection_string: *mut SQLCHAR,
    string_length_1: SQLSMALLINT,
    out_connection_string: *mut SQLCHAR,
    string_length_2: SQLSMALLINT,
    string_length_2_ptr: *mut SQLSMALLINT,
    _driver_completion: SQLUSMALLINT,
) -> SQLRETURN {
    guard_with_handle(SQL_HANDLE_DBC, connection_handle, || {
        let Some(dbc_id) = handles::from_handle(connection_handle) else {
            return SQL_INVALID_HANDLE;
        };
        let Some(dbc) = handles::get_dbc(dbc_id) else {
            return SQL_INVALID_HANDLE;
        };
        dbc.diags.clear();

        // SAFETY: the caller guarantees the pointer/length pair is valid.
        let connection_string =
            match unsafe { read_string(in_connection_string, i32::from(string_length_1)) } {
                Ok(value) => value,
                Err(error) => {
                    dbc.diags.set(
                        "HY090",
                        0,
                        format!("Invalid connection string length or buffer: {error}"),
                    );
                    return SQL_ERROR;
                }
            };

        // A resolved DSN yields the completed string to echo; without one the
        // input is echoed unchanged.
        let (return_code, completed) = connect(&dbc, &connection_string);
        if return_code != SQL_SUCCESS {
            return return_code;
        }
        let echo = completed.as_deref().unwrap_or(&connection_string);

        // SAFETY: the caller owns the output buffer; null is tolerated.
        let write_return = unsafe {
            write_output_string(
                out_connection_string,
                string_length_2,
                echo,
                string_length_2_ptr,
            )
        };
        if write_return == SQL_SUCCESS_WITH_INFO {
            dbc.diags.push("01004", 0, "String data, right truncated");
        }
        write_return
    })
}

/// `SQLDriverConnectW`: the wide form of `SQLDriverConnect`.
///
/// The connection string arrives as UTF-16LE and is decoded to a Rust `String`
/// for the shared `connect` path; a resolved DSN completes it, and the echo is
/// re-encoded as UTF-16LE. Length arguments and `BufferLength` are `SQLWCHAR`
/// (16-bit unit) counts. The `WindowHandle` and `DriverCompletion` arguments are
/// ignored, as in the ANSI entrypoint.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn SQLDriverConnectW(
    connection_handle: SQLHDBC,
    _window_handle: SQLHWND,
    in_connection_string: *mut SQLWCHAR,
    string_length_1: SQLSMALLINT,
    out_connection_string: *mut SQLWCHAR,
    string_length_2: SQLSMALLINT,
    string_length_2_ptr: *mut SQLSMALLINT,
    _driver_completion: SQLUSMALLINT,
) -> SQLRETURN {
    guard_with_handle(SQL_HANDLE_DBC, connection_handle, || {
        let Some(dbc_id) = handles::from_handle(connection_handle) else {
            return SQL_INVALID_HANDLE;
        };
        let Some(dbc) = handles::get_dbc(dbc_id) else {
            return SQL_INVALID_HANDLE;
        };
        dbc.diags.clear();

        // SAFETY: the caller guarantees the pointer/length pair is valid.
        let connection_string =
            match unsafe { read_wide_string(in_connection_string, i32::from(string_length_1)) } {
                Ok(value) => value,
                Err(error) => {
                    dbc.diags.set(
                        "HY090",
                        0,
                        format!("Invalid connection string length or buffer: {error}"),
                    );
                    return SQL_ERROR;
                }
            };

        // A resolved DSN yields the completed string to echo; without one the
        // input is echoed unchanged.
        let (return_code, completed) = connect(&dbc, &connection_string);
        if return_code != SQL_SUCCESS {
            return return_code;
        }
        let echo = completed.as_deref().unwrap_or(&connection_string);

        // SAFETY: the caller owns the output buffer; null is tolerated.
        let write_return = unsafe {
            write_wide_output_string(
                out_connection_string,
                string_length_2,
                echo,
                string_length_2_ptr,
            )
        };
        if write_return == SQL_SUCCESS_WITH_INFO {
            dbc.diags.push("01004", 0, "String data, right truncated");
        }
        write_return
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "system" fn SQLGetInfo(
    connection_handle: SQLHDBC,
    info_type: SQLUSMALLINT,
    info_value: SQLPOINTER,
    buffer_length: SQLSMALLINT,
    string_length: *mut SQLSMALLINT,
) -> SQLRETURN {
    guard_with_handle(SQL_HANDLE_DBC, connection_handle, || {
        // SAFETY: the caller guarantees `info_value` is writable for
        // `buffer_length` bytes (or null) and `string_length` is a writable
        // SQLSMALLINT (or null).
        unsafe {
            get_info(
                connection_handle,
                info_type,
                info_value,
                buffer_length,
                string_length,
                false,
            )
        }
    })
}

/// `SQLGetInfoW`: the wide form of `SQLGetInfo`.
///
/// Character values are UTF-16LE, and `BufferLength` and `StringLengthPtr`
/// count **bytes** (unlike the `SQLWCHAR`-unit convention of most wide
/// entrypoints). A non-null `InfoValuePtr` on a character InfoType therefore
/// requires an even, non-negative `BufferLength`; a negative or odd value is
/// `SQL_ERROR`/`HY090` with nothing written. A null `InfoValuePtr` ignores
/// `BufferLength` and reports the untruncated byte count, mirroring ANSI.
/// Numeric InfoTypes keep the ANSI ABI: `InfoValuePtr` points at the C width,
/// `BufferLength` is ignored, and `StringLengthPtr` receives that width.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn SQLGetInfoW(
    connection_handle: SQLHDBC,
    info_type: SQLUSMALLINT,
    info_value: SQLPOINTER,
    buffer_length: SQLSMALLINT,
    string_length: *mut SQLSMALLINT,
) -> SQLRETURN {
    guard_with_handle(SQL_HANDLE_DBC, connection_handle, || {
        // SAFETY: the caller guarantees `info_value` is writable for
        // `buffer_length` bytes (or null) and `string_length` is a writable
        // SQLSMALLINT (or null).
        unsafe {
            get_info(
                connection_handle,
                info_type,
                info_value,
                buffer_length,
                string_length,
                true,
            )
        }
    })
}

/// Shared implementation of the ANSI and wide `SQLGetInfo` entrypoints.
///
/// Validates in the spec's order: the handle (`SQL_INVALID_HANDLE`), clears
/// diagnostics, requires an open connection (`08003`), resolves the value
/// (unsupported `HYC00`, sidecar failures as in ANSI), then writes the output.
/// For character output `BufferLength` applies only to a non-null
/// `InfoValuePtr`; the ANSI form rejects every negative length, while the wide
/// form writes UTF-16LE byte-counted and rejects a negative or odd length. A
/// null `InfoValuePtr` passes an effective length of 0 to the writer so an
/// ignored `BufferLength` is never rejected. Numeric output ignores
/// `BufferLength`. A `SQL_SUCCESS_WITH_INFO` output posts `01004`.
unsafe fn get_info(
    connection_handle: SQLHDBC,
    info_type: SQLUSMALLINT,
    info_value: SQLPOINTER,
    buffer_length: SQLSMALLINT,
    string_length: *mut SQLSMALLINT,
    wide: bool,
) -> SQLRETURN {
    let Some(dbc_id) = handles::from_handle(connection_handle) else {
        return SQL_INVALID_HANDLE;
    };
    let Some(dbc) = handles::get_dbc(dbc_id) else {
        return SQL_INVALID_HANDLE;
    };
    dbc.diags.clear();

    if !dbc.connected.load(Ordering::Acquire) {
        dbc.diags.set("08003", 0, "Connection not open");
        return SQL_ERROR;
    }

    match info::get_info(&dbc, info_type) {
        Ok(InfoValue::Text(text)) => {
            // `BufferLength` applies only to character output with a real
            // value pointer; the reference ignores it for numeric output and
            // for a null `InfoValuePtr`. The wide form additionally requires
            // an even byte length for its UTF-16LE buffer.
            if !info_value.is_null() && (buffer_length < 0 || (wide && buffer_length % 2 != 0)) {
                dbc.diags.set("HY090", 0, "Invalid string or buffer length");
                return SQL_ERROR;
            }
            let effective_length = if info_value.is_null() {
                0
            } else {
                buffer_length
            };
            // SAFETY: the caller guarantees `info_value` is writable for
            // `effective_length` bytes (or null) and `string_length` is a
            // writable SQLSMALLINT (or null).
            let return_code = unsafe {
                if wide {
                    write_wide_output_string_bytes(
                        info_value.cast::<SQLWCHAR>(),
                        effective_length,
                        &text,
                        string_length,
                    )
                } else {
                    write_output_string(
                        info_value.cast::<SQLCHAR>(),
                        effective_length,
                        &text,
                        string_length,
                    )
                }
            };
            if return_code == SQL_SUCCESS_WITH_INFO {
                dbc.diags.push("01004", 0, "String data, right truncated");
            }
            return_code
        }
        Ok(value) => {
            // SAFETY: numeric output ignores `BufferLength`; the caller
            // guarantees the C width the InfoType names is writable (or
            // `info_value` is null).
            unsafe { write_number(info_value, value, string_length) }
        }
        Err(InfoError::Unsupported) => {
            dbc.diags
                .set("HYC00", 0, "Optional feature not implemented");
            SQL_ERROR
        }
        Err(InfoError::NoEnvironment) => {
            dbc.diags
                .set("08001", 0, "The environment is not available");
            SQL_ERROR
        }
        Err(InfoError::Sidecar { state, message }) => {
            let state = if state.is_empty() { "HY000" } else { &state };
            let message = if message.is_empty() {
                "The sidecar rejected the information request"
            } else {
                &message
            };
            dbc.diags.set(state, 0, message);
            SQL_ERROR
        }
        Err(InfoError::Malformed) => {
            dbc.diags.set(
                "HY000",
                0,
                "The sidecar returned a malformed information response",
            );
            SQL_ERROR
        }
        Err(InfoError::Transport(error)) => {
            dbc.diags
                .set("08S01", 0, format!("Sidecar communication failed: {error}"));
            if let Some(env) = handles::get_env(dbc.env) {
                env.shutdown();
            }
            SQL_ERROR
        }
    }
}

/// Write a numeric information value and its C width.
///
/// # Safety
///
/// When `destination` is non-null it must be writable for the width the value
/// names; when `length_pointer` is non-null it must be a writable
/// `SQLSMALLINT`.
unsafe fn write_number(
    destination: SQLPOINTER,
    value: InfoValue,
    length_pointer: *mut SQLSMALLINT,
) -> SQLRETURN {
    let width = value.numeric_width().unwrap_or(0) as SQLSMALLINT;
    if !length_pointer.is_null() {
        // SAFETY: checked non-null; the caller guarantees a writable cell.
        unsafe { *length_pointer = width };
    }
    if !destination.is_null() {
        match value {
            InfoValue::SmallInt(value) => {
                // SAFETY: forwarded from the caller; unaligned writes tolerate
                // application buffers that are not naturally aligned.
                unsafe { destination.cast::<SQLUSMALLINT>().write_unaligned(value) };
            }
            InfoValue::Integer(value) => {
                // SAFETY: as above.
                unsafe { destination.cast::<SQLUINTEGER>().write_unaligned(value) };
            }
            InfoValue::Text(_) => {}
        }
    }
    SQL_SUCCESS
}

#[unsafe(no_mangle)]
pub unsafe extern "system" fn SQLGetFunctions(
    connection_handle: SQLHDBC,
    function_id: SQLUSMALLINT,
    supported_ptr: *mut SQLUSMALLINT,
) -> SQLRETURN {
    guard_with_handle(SQL_HANDLE_DBC, connection_handle, || {
        let Some(dbc_id) = handles::from_handle(connection_handle) else {
            return SQL_INVALID_HANDLE;
        };
        let Some(dbc) = handles::get_dbc(dbc_id) else {
            return SQL_INVALID_HANDLE;
        };
        dbc.diags.clear();

        // The reference reports a sequence error before the connection is
        // opened; the host enforces it for direct-FFI callers, which the
        // Driver Manager screens in the capture.
        if !dbc.connected.load(Ordering::Acquire) {
            dbc.diags.set("HY010", 0, "Function sequence error");
            return SQL_ERROR;
        }

        // A null output pointer is undefined by the reference; guard it and
        // write nothing, as the other output pointers are guarded.
        if supported_ptr.is_null() {
            return SQL_SUCCESS;
        }

        match function_id {
            SQL_API_ALL_FUNCTIONS => {
                for index in 0..SQL_API_ALL_FUNCTIONS_SIZE {
                    let value = functions::all_functions_entry(index as SQLUSMALLINT);
                    // SAFETY: the caller supplies a 100-element SQLUSMALLINT
                    // array for this selector; unaligned writes tolerate an
                    // application buffer that is not naturally aligned.
                    unsafe { supported_ptr.add(index).write_unaligned(value) };
                }
                SQL_SUCCESS
            }
            SQL_API_ODBC3_ALL_FUNCTIONS => {
                for word in 0..SQL_API_ODBC3_ALL_FUNCTIONS_SIZE {
                    let value = functions::odbc3_all_functions_word(word);
                    // SAFETY: the caller supplies a 250-word SQLUSMALLINT
                    // array for this selector; unaligned writes tolerate an
                    // application buffer that is not naturally aligned.
                    unsafe { supported_ptr.add(word).write_unaligned(value) };
                }
                SQL_SUCCESS
            }
            id if functions::is_defined(id) => {
                let value = functions::individual(id);
                // SAFETY: the caller supplies one writable SQLUSMALLINT for
                // an individual selector.
                unsafe { supported_ptr.write_unaligned(value) };
                SQL_SUCCESS
            }
            _ => {
                dbc.diags.set("HY095", 0, "Function type out of range");
                SQL_ERROR
            }
        }
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "system" fn SQLDisconnect(connection_handle: SQLHDBC) -> SQLRETURN {
    guard_with_handle(SQL_HANDLE_DBC, connection_handle, || {
        let Some(dbc_id) = handles::from_handle(connection_handle) else {
            return SQL_INVALID_HANDLE;
        };
        let Some(dbc) = handles::get_dbc(dbc_id) else {
            return SQL_INVALID_HANDLE;
        };
        dbc.diags.clear();

        if !dbc.connected.load(Ordering::Acquire) {
            dbc.diags.set("08003", 0, "Connection not open");
            return SQL_ERROR;
        }

        let Some(env) = handles::get_env(dbc.env) else {
            dbc.diags
                .set("08001", 0, "The environment is not available");
            return SQL_ERROR;
        };

        let request = request::Body::Disconnect(DisconnectRequest {
            connection_id: dbc.connection_id,
        });
        match env.request(request) {
            Ok(response::Body::Operation(operation)) if operation.success => {
                dbc.connected.store(false, Ordering::Release);
                handles::free_statements(dbc_id);
                handles::free_descriptors(dbc_id);
                SQL_SUCCESS
            }
            Ok(response::Body::Operation(operation)) => {
                // A sidecar reporting 08003 has no session for this connection;
                // keep the host state in sync so a later connect is not 08002.
                if operation.sql_state == "08003" {
                    dbc.connected.store(false, Ordering::Release);
                    handles::free_statements(dbc_id);
                    handles::free_descriptors(dbc_id);
                }
                handle_operation(&dbc.diags, operation)
            }
            Ok(_) => {
                dbc.diags.set(
                    "HY000",
                    0,
                    "The sidecar returned an unexpected response to disconnect",
                );
                SQL_ERROR
            }
            Err(error) => {
                dbc.diags.set(
                    "08S01",
                    0,
                    format!("Sidecar communication failed during disconnect: {error}"),
                );
                env.shutdown();
                dbc.connected.store(false, Ordering::Release);
                handles::free_statements(dbc_id);
                handles::free_descriptors(dbc_id);
                SQL_ERROR
            }
        }
    })
}

// -------------------------------------------------------------------------
// ODBC 2.x compatibility wrappers
// -------------------------------------------------------------------------

#[unsafe(no_mangle)]
pub unsafe extern "system" fn SQLAllocConnect(
    environment_handle: SQLHENV,
    connection_handle: *mut SQLHDBC,
) -> SQLRETURN {
    // SAFETY: the application guarantees a null or writable `connection_handle`
    // pointer, and the environment handle is only used as an opaque token.
    guard(|| unsafe {
        super::allocation::SQLAllocHandle(SQL_HANDLE_DBC, environment_handle, connection_handle)
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "system" fn SQLFreeConnect(connection_handle: SQLHDBC) -> SQLRETURN {
    // SAFETY: the handle is only used as an opaque token and never dereferenced.
    guard(|| unsafe { super::allocation::SQLFreeHandle(SQL_HANDLE_DBC, connection_handle) })
}

/// Resolve the application's `DSN` keyword against ODBC.INI.
///
/// Returns the canonical completed connection string when a data source
/// section resolves, or `None` when the input has no usable `DSN`, names an
/// unregistered data source, or the registry cannot be read. `None` means the
/// shared connect path forwards and echoes the input unchanged. Resolution is
/// the setup parser plus the registry only; it never reads the setup schema.
#[cfg(windows)]
fn resolved_connection_string(connection_string: &str) -> Option<String> {
    crate::setup::registry::OdbcIni::from_env().resolve(connection_string)
}

#[cfg(not(windows))]
fn resolved_connection_string(_connection_string: &str) -> Option<String> {
    None
}

/// Open the data source on an allocated connection object.
///
/// A resolvable `DSN` is merged with the application's keywords and the
/// completed string is forwarded; the second return value is that completed
/// string (`None` when the input was forwarded unchanged). A sidecar rejection
/// is mapped through the operation reply without re-resolving.
pub(super) fn connect(dbc: &Connection, connection_string: &str) -> (SQLRETURN, Option<String>) {
    if dbc.connected.load(Ordering::Acquire) {
        dbc.diags.set(
            "08002",
            0,
            "Connection name in use: the connection is already open",
        );
        return (SQL_ERROR, None);
    }

    if connection_string.trim().is_empty() {
        dbc.diags.set("08001", 0, "The connection string is empty");
        return (SQL_ERROR, None);
    }

    let Some(env) = handles::get_env(dbc.env) else {
        dbc.diags
            .set("08001", 0, "The environment is not available");
        return (SQL_ERROR, None);
    };

    let completed = resolved_connection_string(connection_string);
    let forwarded = completed.as_deref().unwrap_or(connection_string);
    let request = request::Body::Connect(ConnectRequest {
        connection_id: dbc.connection_id,
        connection_string: forwarded.to_owned(),
    });
    let return_code = match env.request(request) {
        Ok(response::Body::Operation(operation)) if operation.success => {
            dbc.connected.store(true, Ordering::Release);
            SQL_SUCCESS
        }
        Ok(response::Body::Operation(operation)) => handle_operation(&dbc.diags, operation),
        Ok(_) => {
            dbc.diags.set(
                "08001",
                0,
                "The sidecar returned an unexpected response to connect",
            );
            SQL_ERROR
        }
        Err(error) => {
            dbc.diags
                .set("08001", 0, format!("Sidecar communication failed: {error}"));
            env.shutdown();
            SQL_ERROR
        }
    };
    (return_code, completed)
}

/// Best-effort release of a connection object before the host forgets it.
pub(super) fn release_connection(dbc: &Connection) {
    let Some(env) = handles::get_env(dbc.env) else {
        return;
    };
    if dbc.connected.swap(false, Ordering::AcqRel) {
        let _ = env.request(request::Body::Disconnect(DisconnectRequest {
            connection_id: dbc.connection_id,
        }));
    }
    let _ = env.request(request::Body::FreeConnect(FreeConnectRequest {
        connection_id: dbc.connection_id,
    }));
}

// -------------------------------------------------------------------------
// Connection attributes
// -------------------------------------------------------------------------

/// Whether any live statement on the connection has an open cursor.
fn has_pending_result_set(dbc: &Connection) -> bool {
    let statements: Vec<usize> = handles::lock(&dbc.statements).iter().copied().collect();
    statements
        .into_iter()
        .any(|id| handles::get_stmt(id).is_some_and(|stmt| handles::lock(&stmt.result).is_some()))
}

/// `SQLSetConnectAttr`: record one host-local connection attribute.
///
/// These attributes are host-local, so a live connection handle accepts them
/// before or after `SQLConnect`; the reference's `08003` applies to attributes
/// whose behavior needs an open connection, and none of the recorded ones do.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn SQLSetConnectAttr(
    connection_handle: SQLHDBC,
    attribute: SQLINTEGER,
    value_pointer: SQLPOINTER,
    string_length: SQLINTEGER,
) -> SQLRETURN {
    guard_with_handle(SQL_HANDLE_DBC, connection_handle, || {
        // SAFETY: the caller guarantees the pointer/length pair is valid.
        unsafe {
            set_connect_attr(
                connection_handle,
                attribute,
                value_pointer,
                string_length,
                false,
            )
        }
    })
}

/// `SQLSetConnectAttrW`: the wide form of `SQLSetConnectAttr`.
///
/// Only `SQL_ATTR_CURRENT_CATALOG` is character-valued. Its `ValuePtr` is
/// UTF-16LE and, per the reference, `StringLength` counts **bytes**, so the
/// byte count is halved before decoding; `SQL_NTS` still scans to the NUL unit.
/// A null pointer is `HY009` and any other negative length is `HY090`. An odd
/// non-negative byte count cannot encode a whole unit and is also `HY090`: the
/// reference gives no even-length rule for this function, so that rejection is
/// a documented host gap, not a reference rule. The integer attributes keep
/// the ANSI behavior.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn SQLSetConnectAttrW(
    connection_handle: SQLHDBC,
    attribute: SQLINTEGER,
    value_pointer: SQLPOINTER,
    string_length: SQLINTEGER,
) -> SQLRETURN {
    guard_with_handle(SQL_HANDLE_DBC, connection_handle, || {
        // SAFETY: the caller guarantees the wide pointer/length pair is valid.
        unsafe {
            set_connect_attr(
                connection_handle,
                attribute,
                value_pointer,
                string_length,
                true,
            )
        }
    })
}

/// Shared body of `SQLSetConnectAttr` / `SQLSetConnectAttrW`.
///
/// # Safety
///
/// For `SQL_ATTR_CURRENT_CATALOG`, `value_pointer` must be null or point at
/// `string_length` readable units (wide) or bytes (ANSI), or at a
/// NUL-terminated string when the length is `SQL_NTS`.
unsafe fn set_connect_attr(
    connection_handle: SQLHDBC,
    attribute: SQLINTEGER,
    value_pointer: SQLPOINTER,
    string_length: SQLINTEGER,
    wide: bool,
) -> SQLRETURN {
    let Some(dbc_id) = handles::from_handle(connection_handle) else {
        return SQL_INVALID_HANDLE;
    };
    let Some(dbc) = handles::get_dbc(dbc_id) else {
        return SQL_INVALID_HANDLE;
    };
    dbc.diags.clear();

    // The reference forbids changing the catalog while a result set is
    // pending (`24000`), and packet size is a pre-connect attribute
    // (`HY011` once connected).
    if attribute == SQL_ATTR_CURRENT_CATALOG && has_pending_result_set(&dbc) {
        dbc.diags
            .set("24000", 0, "Invalid cursor state: a result set is pending");
        return SQL_ERROR;
    }
    if attribute == SQL_ATTR_PACKET_SIZE && dbc.connected.load(Ordering::Acquire) {
        dbc.diags.set(
            "HY011",
            0,
            "Attribute cannot be set now: the connection is open",
        );
        return SQL_ERROR;
    }

    let result = if attribute == SQL_ATTR_CURRENT_CATALOG {
        if value_pointer.is_null() {
            dbc.diags.set("HY009", 0, "Invalid use of null pointer");
            return SQL_ERROR;
        }
        let read = if wide {
            if string_length < 0 && string_length != SQL_NTS as SQLINTEGER {
                dbc.diags.set("HY090", 0, "Invalid string or buffer length");
                return SQL_ERROR;
            }
            if string_length >= 0 && string_length % 2 != 0 {
                // Reference gap: an odd byte count is not a whole UTF-16 unit.
                dbc.diags.set("HY090", 0, "Invalid string or buffer length");
                return SQL_ERROR;
            }
            let units = if string_length == SQL_NTS as SQLINTEGER {
                string_length
            } else {
                string_length / 2
            };
            // SAFETY: the caller guarantees the pointer/unit pair is valid.
            unsafe { read_wide_string(value_pointer.cast(), units) }
        } else {
            // SAFETY: the caller guarantees the pointer/length pair is valid.
            unsafe { read_string(value_pointer.cast(), string_length) }
        };
        match read {
            Ok(catalog) => dbc.attributes.set_catalog(catalog),
            Err(error) => {
                dbc.diags.set(
                    "HY090",
                    0,
                    format!("Invalid current catalog value: {error}"),
                );
                return SQL_ERROR;
            }
        }
    } else {
        dbc.attributes
            .set_integer(attribute, value_pointer as isize)
    };

    match result {
        Ok(()) => SQL_SUCCESS,
        Err(error) => set_attribute_error(&dbc.diags, error),
    }
}

/// `SQLGetConnectAttr`: read one host-local connection attribute.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn SQLGetConnectAttr(
    connection_handle: SQLHDBC,
    attribute: SQLINTEGER,
    value_pointer: SQLPOINTER,
    buffer_length: SQLINTEGER,
    string_length_pointer: *mut SQLINTEGER,
) -> SQLRETURN {
    guard_with_handle(SQL_HANDLE_DBC, connection_handle, || {
        // SAFETY: the caller guarantees the output buffers.
        unsafe {
            get_connect_attr(
                connection_handle,
                attribute,
                value_pointer,
                buffer_length,
                string_length_pointer,
                false,
            )
        }
    })
}

/// `SQLGetConnectAttrW`: the wide form of `SQLGetConnectAttr`.
///
/// Only `SQL_ATTR_CURRENT_CATALOG` is character-valued. Its output is UTF-16LE
/// and, per the reference, `BufferLength` and `StringLengthPtr` count
/// **bytes**. A non-negative, even `BufferLength` is required on that attribute;
/// a negative or odd value is `HY090` with nothing written. Truncation keeps
/// `BufferLength - 2` bytes of whole units, is pair-safe, and warns `01004`;
/// `StringLengthPtr` still receives the untruncated byte count. A null
/// `ValuePtr` writes no text but still sets `StringLengthPtr`. Integer
/// attributes ignore `BufferLength` and keep the ANSI widths.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn SQLGetConnectAttrW(
    connection_handle: SQLHDBC,
    attribute: SQLINTEGER,
    value_pointer: SQLPOINTER,
    buffer_length: SQLINTEGER,
    string_length_pointer: *mut SQLINTEGER,
) -> SQLRETURN {
    guard_with_handle(SQL_HANDLE_DBC, connection_handle, || {
        // SAFETY: the caller guarantees the output buffers.
        unsafe {
            get_connect_attr(
                connection_handle,
                attribute,
                value_pointer,
                buffer_length,
                string_length_pointer,
                true,
            )
        }
    })
}

/// Shared body of `SQLGetConnectAttr` / `SQLGetConnectAttrW`.
///
/// # Safety
///
/// `value_pointer` must be null or writable for the attribute's output width
/// (`buffer_length` bytes for a character attribute), and
/// `string_length_pointer` must be null or writable.
unsafe fn get_connect_attr(
    connection_handle: SQLHDBC,
    attribute: SQLINTEGER,
    value_pointer: SQLPOINTER,
    buffer_length: SQLINTEGER,
    string_length_pointer: *mut SQLINTEGER,
    wide: bool,
) -> SQLRETURN {
    let Some(dbc_id) = handles::from_handle(connection_handle) else {
        return SQL_INVALID_HANDLE;
    };
    let Some(dbc) = handles::get_dbc(dbc_id) else {
        return SQL_INVALID_HANDLE;
    };
    dbc.diags.clear();

    let value = if attribute == SQL_ATTR_CONNECTION_DEAD {
        AttributeValue::Integer(if dbc.connected.load(Ordering::Acquire) {
            SQL_CD_FALSE
        } else {
            SQL_CD_TRUE
        })
    } else if attribute == SQL_ATTR_CURRENT_CATALOG && dbc.attributes.catalog().is_none() {
        // The reference: an attribute with no default that was never set
        // returns SQL_NO_DATA.
        dbc.diags.record_return(SQL_NO_DATA);
        return SQL_NO_DATA;
    } else {
        match dbc.attributes.get(attribute) {
            Ok(value) => value,
            Err(error) => return set_attribute_error(&dbc.diags, error),
        }
    };
    // SAFETY: forwarded from the caller.
    unsafe {
        write_attribute_output(
            &dbc.diags,
            attribute,
            value,
            value_pointer,
            buffer_length,
            string_length_pointer,
            wide,
        )
    }
}

/// `SQLNativeSql`: return the input SQL text unchanged.
///
/// The host has no parser or dialect rewriter, and no sidecar
/// native-dialect contract, so the text is a host-local passthrough in ANSI
/// bytes (the active code page; no conversion). Validation order: the handle
/// (`SQL_INVALID_HANDLE`), the open connection (`08003`), then the arguments
/// (null input `HY009`, negative `TextLength1` other than `SQL_NTS` `HY090`,
/// negative `BufferLength` only when `OutStatementText` is non-null `HY090`).
///
/// `SQL_NTS` uses the NUL-terminated length and an explicit non-negative
/// `TextLength1` selects exactly that prefix. A null `OutStatementText` writes
/// no text and succeeds. Otherwise at most `BufferLength - 1` bytes plus a NUL
/// are copied; `TextLength2Ptr` always receives the untruncated byte length,
/// and a buffer too small for the text plus its terminator warns `01004`.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn SQLNativeSql(
    connection_handle: SQLHDBC,
    in_statement_text: *mut SQLCHAR,
    text_length_1: SQLINTEGER,
    out_statement_text: *mut SQLCHAR,
    buffer_length: SQLINTEGER,
    text_length_2: *mut SQLINTEGER,
) -> SQLRETURN {
    guard_with_handle(SQL_HANDLE_DBC, connection_handle, || {
        let Some(dbc_id) = handles::from_handle(connection_handle) else {
            return SQL_INVALID_HANDLE;
        };
        let Some(dbc) = handles::get_dbc(dbc_id) else {
            return SQL_INVALID_HANDLE;
        };
        dbc.diags.clear();

        if !dbc.connected.load(Ordering::Acquire) {
            dbc.diags.set("08003", 0, "Connection not open");
            return SQL_ERROR;
        }

        if in_statement_text.is_null() {
            dbc.diags.set("HY009", 0, "Invalid use of null pointer");
            return SQL_ERROR;
        }
        if text_length_1 < 0 && text_length_1 != SQL_NTS as SQLINTEGER {
            dbc.diags.set("HY090", 0, "Invalid string or buffer length");
            return SQL_ERROR;
        }
        if !out_statement_text.is_null() && buffer_length < 0 {
            dbc.diags.set("HY090", 0, "Invalid string or buffer length");
            return SQL_ERROR;
        }

        // SAFETY: the caller guarantees the input pointer/length pair is
        // readable.
        let text = match unsafe { read_bytes(in_statement_text, text_length_1) } {
            Ok(bytes) => bytes,
            Err(_) => {
                dbc.diags.set("HY090", 0, "Invalid string or buffer length");
                return SQL_ERROR;
            }
        };

        let full_length = text.len().min(SQLINTEGER::MAX as usize) as SQLINTEGER;
        if !text_length_2.is_null() {
            // SAFETY: the caller supplies a writable SQLINTEGER (or null).
            unsafe { text_length_2.write_unaligned(full_length) };
        }

        if out_statement_text.is_null() {
            return SQL_SUCCESS;
        }

        let capacity = (buffer_length as usize).saturating_sub(1);
        let copied = text.len().min(capacity);
        // SAFETY: the caller guarantees `BufferLength` writable bytes; the
        // copied prefix plus the terminator fit within that buffer.
        unsafe {
            if copied > 0 {
                std::ptr::copy_nonoverlapping(text.as_ptr(), out_statement_text, copied);
            }
            if buffer_length > 0 {
                out_statement_text.add(copied).write_unaligned(0);
            }
        }

        if full_length >= buffer_length {
            dbc.diags.set("01004", 0, "String data, right truncated");
            SQL_SUCCESS_WITH_INFO
        } else {
            SQL_SUCCESS
        }
    })
}

/// `SQLNativeSqlW`: return the input SQL text unchanged, counting `SQLWCHAR`
/// (16-bit) units.
///
/// Like the ANSI form, this is a host-local passthrough: the driver has no
/// parser or dialect rewriter and no sidecar native-dialect contract, so the
/// text is returned as supplied (no conversion). `TextLength1` and
/// `BufferLength` are unit counts; `TextLength2Ptr` is the untruncated unit
/// count. Validation order: the handle (`SQL_INVALID_HANDLE`), the open
/// connection (`08003`), then the arguments (null input `HY009`, negative
/// `TextLength1` other than `SQL_NTS` `HY090`, negative `BufferLength` only
/// when `OutStatementText` is non-null `HY090`).
///
/// `SQL_NTS` uses the NUL-terminated length and an explicit non-negative
/// `TextLength1` selects exactly that unit prefix. A null `OutStatementText`
/// writes no text and succeeds. Otherwise at most `BufferLength - 1` units plus
/// a NUL terminator are copied; the copy follows the captured unit boundary even
/// when it splits a surrogate pair. A buffer whose untruncated length is at
/// least `BufferLength` (including 0) warns `01004`.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn SQLNativeSqlW(
    connection_handle: SQLHDBC,
    in_statement_text: *mut SQLWCHAR,
    text_length_1: SQLINTEGER,
    out_statement_text: *mut SQLWCHAR,
    buffer_length: SQLINTEGER,
    text_length_2: *mut SQLINTEGER,
) -> SQLRETURN {
    guard_with_handle(SQL_HANDLE_DBC, connection_handle, || {
        let Some(dbc_id) = handles::from_handle(connection_handle) else {
            return SQL_INVALID_HANDLE;
        };
        let Some(dbc) = handles::get_dbc(dbc_id) else {
            return SQL_INVALID_HANDLE;
        };
        dbc.diags.clear();

        if !dbc.connected.load(Ordering::Acquire) {
            dbc.diags.set("08003", 0, "Connection not open");
            return SQL_ERROR;
        }

        if in_statement_text.is_null() {
            dbc.diags.set("HY009", 0, "Invalid use of null pointer");
            return SQL_ERROR;
        }
        if text_length_1 < 0 && text_length_1 != SQL_NTS as SQLINTEGER {
            dbc.diags.set("HY090", 0, "Invalid string or buffer length");
            return SQL_ERROR;
        }
        if !out_statement_text.is_null() && buffer_length < 0 {
            dbc.diags.set("HY090", 0, "Invalid string or buffer length");
            return SQL_ERROR;
        }

        // SAFETY: the caller guarantees the input pointer/length pair is
        // readable. The units are kept as supplied so a lone surrogate is
        // preserved, matching the captured unit-boundary behavior.
        let units = if text_length_1 == SQL_NTS as SQLINTEGER {
            let mut len = 0usize;
            loop {
                if len >= MAX_STRING_UNITS {
                    dbc.diags.set("HY090", 0, "Invalid string or buffer length");
                    return SQL_ERROR;
                }
                // SAFETY: the caller guarantees a readable NUL-terminated
                // buffer.
                if unsafe { *in_statement_text.add(len) } == 0 {
                    break;
                }
                len += 1;
            }
            // SAFETY: `len` units precede the NUL.
            unsafe { std::slice::from_raw_parts(in_statement_text, len).to_vec() }
        } else {
            let len = text_length_1 as usize;
            if len > MAX_STRING_UNITS {
                dbc.diags.set("HY090", 0, "Invalid string or buffer length");
                return SQL_ERROR;
            }
            // SAFETY: the caller guarantees `len` readable units.
            unsafe { std::slice::from_raw_parts(in_statement_text, len).to_vec() }
        };

        let full_length = units.len().min(SQLINTEGER::MAX as usize) as SQLINTEGER;
        if !text_length_2.is_null() {
            // SAFETY: the caller supplies a writable SQLINTEGER (or null).
            unsafe { text_length_2.write_unaligned(full_length) };
        }

        if out_statement_text.is_null() {
            return SQL_SUCCESS;
        }

        let capacity = (buffer_length as usize).saturating_sub(1);
        let copied = units.len().min(capacity);
        // SAFETY: the caller guarantees `BufferLength` writable units; the
        // copied prefix plus the terminator fit within that buffer.
        unsafe {
            if copied > 0 {
                std::ptr::copy_nonoverlapping(units.as_ptr(), out_statement_text, copied);
            }
            if buffer_length > 0 {
                out_statement_text.add(copied).write_unaligned(0);
            }
        }

        if full_length >= buffer_length {
            dbc.diags.set("01004", 0, "String data, right truncated");
            SQL_SUCCESS_WITH_INFO
        } else {
            SQL_SUCCESS
        }
    })
}
