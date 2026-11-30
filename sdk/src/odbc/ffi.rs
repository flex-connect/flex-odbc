//! The exported ODBC entrypoints.
//!
//! Every function is `extern "system"` (matching `SQL_API`) and wrapped in
//! [`guard`]: a panic must become `SQL_ERROR`, never unwind into the host
//! application (Excel, Access, Power BI, ...).
//!
//! # Safety
//!
//! These are C ABI entrypoints called by an ODBC Driver Manager. Each pointer
//! must be valid for the length supplied with it, output buffers must be
//! writable for the given size, and handles must have come from
//! `SQLAllocHandle`. Invalid handles are reported as `SQL_INVALID_HANDLE`;
//! invalid buffers are the caller's responsibility, as in any ODBC driver.

#![allow(clippy::missing_safety_doc)]

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::Ordering;

use flex_odbc_proto::{
    AllocConnectRequest, AllocEnvRequest, ConnectRequest, DisconnectRequest, FreeConnectRequest,
    FreeEnvRequest, HelloRequest, OperationResponse, SetEnvAttrRequest, request, response,
};

use crate::config::DriverConfig;
use crate::error::DriverError;
use crate::ipc::PROTOCOL_VERSION;
use crate::odbc::diag::{DiagSink, SQL_STATE_LEN};
use crate::odbc::handles::{self, Connection, HandleObject};
use crate::odbc::*;
use crate::platform::{CommandSpec, decode_ansi, encode_ansi};
use crate::sidecar::Sidecar;

/// Upper bound for any single string taken from the application.
const MAX_STRING_BYTES: usize = 1 << 20;

const SQL_DIAG_RETURNCODE: SQLSMALLINT = 1;
const SQL_DIAG_NUMBER: SQLSMALLINT = 2;
const SQL_DIAG_SQLSTATE: SQLSMALLINT = 4;
const SQL_DIAG_NATIVE: SQLSMALLINT = 5;
const SQL_DIAG_MESSAGE_TEXT: SQLSMALLINT = 6;

/// Panic firewall for the FFI boundary.
fn guard(body: impl FnOnce() -> SQLRETURN) -> SQLRETURN {
    match catch_unwind(AssertUnwindSafe(body)) {
        Ok(return_code) => return_code,
        Err(_) => SQL_ERROR,
    }
}

/// Panic firewall that also records a diagnostic on the handle the caller used.
///
/// Without this, a panic would return `SQL_ERROR` while a following
/// `SQLGetDiagRec` reported `SQL_NO_DATA`.
fn guard_with_handle(
    handle_type: SQLSMALLINT,
    handle: SQLHANDLE,
    body: impl FnOnce() -> SQLRETURN,
) -> SQLRETURN {
    match catch_unwind(AssertUnwindSafe(body)) {
        Ok(return_code) => return_code,
        Err(_) => {
            if let Some(id) = handles::from_handle(handle) {
                if let Some(object) = handles::get(id) {
                    let diags = match (handle_type, &object) {
                        (SQL_HANDLE_ENV, HandleObject::Env(env)) => Some(&env.diags),
                        (SQL_HANDLE_DBC, HandleObject::Dbc(dbc)) => Some(&dbc.diags),
                        (SQL_HANDLE_STMT, HandleObject::Stmt(stmt)) => Some(&stmt.diags),
                        _ => None,
                    };
                    if let Some(diags) = diags {
                        diags.set(
                            "HY000",
                            0,
                            "Internal error: a panic was caught at the ODBC boundary",
                        );
                    }
                }
            }
            SQL_ERROR
        }
    }
}

// -------------------------------------------------------------------------
// Handle lifecycle
// -------------------------------------------------------------------------

#[unsafe(no_mangle)]
pub unsafe extern "system" fn SQLAllocHandle(
    handle_type: SQLSMALLINT,
    input_handle: SQLHANDLE,
    output_handle: *mut SQLHANDLE,
) -> SQLRETURN {
    // When allocation fails, the diagnostic belongs on the parent handle.
    let parent_type = match handle_type {
        SQL_HANDLE_DBC => SQL_HANDLE_ENV,
        SQL_HANDLE_STMT => SQL_HANDLE_DBC,
        _ => 0,
    };

    guard_with_handle(parent_type, input_handle, || {
        if output_handle.is_null() {
            return SQL_INVALID_HANDLE;
        }
        // SAFETY: checked non-null above.
        unsafe { *output_handle = SQL_NULL_HANDLE };

        match handle_type {
            SQL_HANDLE_ENV => {
                let env_id = handles::alloc_env();
                let Some(env) = handles::get_env(env_id) else {
                    return SQL_INVALID_HANDLE;
                };
                if let Err(error) = alloc_env(&env) {
                    // Environment allocation has no handle to carry a
                    // diagnostic, so the details go to stderr.
                    eprintln!("flex-odbc: SQLAllocHandle(ENV) failed: {error}");
                    let _ = handles::free(SQL_HANDLE_ENV, handles::to_handle(env_id));
                    return SQL_ERROR;
                }
                // SAFETY: checked non-null above.
                unsafe { *output_handle = handles::to_handle(env_id) };
                SQL_SUCCESS
            }
            SQL_HANDLE_DBC => {
                let Some(env_id) = handles::from_handle(input_handle) else {
                    return SQL_INVALID_HANDLE;
                };
                let Some(env) = handles::get_env(env_id) else {
                    return SQL_INVALID_HANDLE;
                };
                env.diags.clear();
                match env.request(request::Body::AllocConnect(AllocConnectRequest {})) {
                    Ok(response::Body::Operation(operation)) if operation.success => {
                        if operation.connection_id == 0 {
                            env.diags.set(
                                "08001",
                                0,
                                "The sidecar returned an invalid connection id (0)",
                            );
                            return SQL_ERROR;
                        }
                        match handles::alloc_dbc(env_id, operation.connection_id) {
                            Some(id) => {
                                // SAFETY: checked non-null above.
                                unsafe { *output_handle = handles::to_handle(id) };
                                SQL_SUCCESS
                            }
                            None => SQL_INVALID_HANDLE,
                        }
                    }
                    Ok(response::Body::Operation(operation)) => {
                        handle_operation(&env.diags, operation)
                    }
                    Ok(_) => {
                        env.diags.set(
                            "08001",
                            0,
                            "The sidecar returned an unexpected response to alloc_connect",
                        );
                        SQL_ERROR
                    }
                    Err(error) => {
                        env.diags
                            .set("08001", 0, format!("Sidecar communication failed: {error}"));
                        env.shutdown();
                        SQL_ERROR
                    }
                }
            }
            SQL_HANDLE_STMT => {
                let Some(dbc_id) = handles::from_handle(input_handle) else {
                    return SQL_INVALID_HANDLE;
                };
                match handles::alloc_stmt(dbc_id) {
                    Some(id) => {
                        // SAFETY: checked non-null above.
                        unsafe { *output_handle = handles::to_handle(id) };
                        SQL_SUCCESS
                    }
                    None => SQL_INVALID_HANDLE,
                }
            }
            _ => SQL_ERROR,
        }
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "system" fn SQLFreeHandle(
    handle_type: SQLSMALLINT,
    handle: SQLHANDLE,
) -> SQLRETURN {
    guard_with_handle(handle_type, handle, || {
        let Some(id) = handles::from_handle(handle) else {
            return SQL_INVALID_HANDLE;
        };

        match handle_type {
            SQL_HANDLE_DBC => {
                if let Some(dbc) = handles::get_dbc(id) {
                    match dbc.lifecycle.begin_close() {
                        Ok(()) => release_connection(&dbc),
                        Err(handles::CloseError::ChildrenAllocated) => {
                            dbc.diags.set(
                                "HY010",
                                0,
                                "Function sequence error: the connection still has allocated statements",
                            );
                            return SQL_ERROR;
                        }
                        Err(
                            handles::CloseError::AlreadyClosing
                            | handles::CloseError::AlreadyClosed,
                        ) => {
                            dbc.diags.set(
                                "HY010",
                                0,
                                "Function sequence error: the connection is being freed",
                            );
                            return SQL_ERROR;
                        }
                    }
                }
            }
            SQL_HANDLE_ENV => {
                if let Some(env) = handles::get_env(id) {
                    match env.lifecycle.begin_close() {
                        Ok(()) => {
                            // No connection can be allocated after this point,
                            // so the sidecar cannot be left behind a live
                            // environment handle.
                            let _ = env.request(request::Body::FreeEnv(FreeEnvRequest {}));
                            env.shutdown();
                        }
                        Err(handles::CloseError::ChildrenAllocated) => {
                            env.diags.set(
                                "HY010",
                                0,
                                "Function sequence error: the environment still has allocated connections",
                            );
                            return SQL_ERROR;
                        }
                        Err(
                            handles::CloseError::AlreadyClosing
                            | handles::CloseError::AlreadyClosed,
                        ) => {
                            env.diags.set(
                                "HY010",
                                0,
                                "Function sequence error: the environment is being freed",
                            );
                            return SQL_ERROR;
                        }
                    }
                }
            }
            _ => {}
        }

        handles::free(handle_type, handle)
    })
}

// -------------------------------------------------------------------------
// ODBC 2.x compatibility wrappers
// -------------------------------------------------------------------------

#[unsafe(no_mangle)]
pub unsafe extern "system" fn SQLAllocEnv(output_handle: *mut SQLHENV) -> SQLRETURN {
    guard(|| unsafe { SQLAllocHandle(SQL_HANDLE_ENV, SQL_NULL_HANDLE, output_handle) })
}

#[unsafe(no_mangle)]
pub unsafe extern "system" fn SQLFreeEnv(environment_handle: SQLHENV) -> SQLRETURN {
    guard(|| unsafe { SQLFreeHandle(SQL_HANDLE_ENV, environment_handle) })
}

#[unsafe(no_mangle)]
pub unsafe extern "system" fn SQLAllocConnect(
    environment_handle: SQLHENV,
    connection_handle: *mut SQLHDBC,
) -> SQLRETURN {
    guard(|| unsafe { SQLAllocHandle(SQL_HANDLE_DBC, environment_handle, connection_handle) })
}

#[unsafe(no_mangle)]
pub unsafe extern "system" fn SQLFreeConnect(connection_handle: SQLHDBC) -> SQLRETURN {
    guard(|| unsafe { SQLFreeHandle(SQL_HANDLE_DBC, connection_handle) })
}

/// Set an environment attribute.
///
/// Only `SQL_ATTR_ODBC_VERSION` is implemented; it must be set before any
/// connection handle is allocated under the environment. Both `SQL_OV_ODBC2`
/// and `SQL_OV_ODBC3` are accepted so the ODBC 2.x allocation wrappers remain
/// usable.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn SQLSetEnvAttr(
    environment_handle: SQLHENV,
    attribute: SQLINTEGER,
    value: SQLPOINTER,
    _string_length: SQLINTEGER,
) -> SQLRETURN {
    guard_with_handle(SQL_HANDLE_ENV, environment_handle, || {
        let Some(env_id) = handles::from_handle(environment_handle) else {
            return SQL_INVALID_HANDLE;
        };
        let Some(env) = handles::get_env(env_id) else {
            return SQL_INVALID_HANDLE;
        };
        env.diags.clear();

        match attribute {
            SQL_ATTR_ODBC_VERSION => {
                // For this attribute ValuePtr is the integer itself, not a
                // pointer to it.
                let version = value as isize as SQLINTEGER;
                if version != SQL_OV_ODBC2 && version != SQL_OV_ODBC3 {
                    env.diags.set(
                        "HY024",
                        0,
                        format!("Invalid value {version} for SQL_ATTR_ODBC_VERSION"),
                    );
                    return SQL_ERROR;
                }
                if !env.lifecycle.is_empty() {
                    env.diags.set(
                        "HY010",
                        0,
                        "Function sequence error: SQL_ATTR_ODBC_VERSION must be set before allocating connection handles",
                    );
                    return SQL_ERROR;
                }
                match env.request(request::Body::SetEnvAttr(SetEnvAttrRequest {
                    attribute,
                    value: i64::from(version),
                })) {
                    Ok(response::Body::Operation(operation)) if operation.success => {
                        *handles::lock(&env.odbc_version) = version;
                        SQL_SUCCESS
                    }
                    Ok(response::Body::Operation(operation)) => {
                        handle_operation(&env.diags, operation)
                    }
                    Ok(_) => {
                        env.diags.set(
                            "08001",
                            0,
                            "The sidecar returned an unexpected response to set_env_attr",
                        );
                        SQL_ERROR
                    }
                    Err(error) => {
                        env.diags
                            .set("08001", 0, format!("Sidecar communication failed: {error}"));
                        env.shutdown();
                        SQL_ERROR
                    }
                }
            }
            _ => {
                env.diags.set(
                    "HY092",
                    0,
                    format!("Unsupported environment attribute {attribute}"),
                );
                SQL_ERROR
            }
        }
    })
}

// -------------------------------------------------------------------------
// Connection management
// -------------------------------------------------------------------------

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
            match unsafe { read_string(ptr, length) } {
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

        connect(&dbc, &connection_string)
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
        let connection_string = match unsafe { read_string(in_connection_string, string_length_1) }
        {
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

        let return_code = connect(&dbc, &connection_string);
        if return_code != SQL_SUCCESS {
            return return_code;
        }

        // The sidecar does not return a normalised connection string, so echo the
        // request.
        // SAFETY: the caller owns the output buffer; null is tolerated.
        let write_return = unsafe {
            write_output_string(
                out_connection_string,
                string_length_2,
                &connection_string,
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
                SQL_SUCCESS
            }
            Ok(response::Body::Operation(operation)) => {
                // A sidecar reporting 08003 has no session for this connection;
                // keep the host state in sync so a later connect is not 08002.
                if operation.sql_state == "08003" {
                    dbc.connected.store(false, Ordering::Release);
                }
                handle_operation(&dbc.diags, operation)
            }
            Ok(_) => {
                dbc.diags.set(
                    "08001",
                    0,
                    "The sidecar returned an unexpected response to disconnect",
                );
                SQL_ERROR
            }
            Err(error) => {
                dbc.diags.set(
                    "08001",
                    0,
                    format!("Sidecar communication failed during disconnect: {error}"),
                );
                env.shutdown();
                dbc.connected.store(false, Ordering::Release);
                SQL_ERROR
            }
        }
    })
}

/// Spawn the sidecar for an environment and run the handshake and `alloc_env`.
fn alloc_env(env: &handles::Environment) -> Result<(), String> {
    let loaded = DriverConfig::load()
        .map_err(|error| format!("Unable to load the driver configuration: {error}"))?;

    if !loaded.config.ipc_mode.eq_ignore_ascii_case("pipe") {
        return Err(format!(
            "Unsupported ipc.mode '{}': only 'pipe' is implemented",
            loaded.config.ipc_mode
        ));
    }
    if !loaded.config.protocol_type.eq_ignore_ascii_case("protobuf") {
        return Err(format!(
            "Unsupported protocol.type '{}': only 'protobuf' is implemented",
            loaded.config.protocol_type
        ));
    }

    let spec = CommandSpec::parse(&loaded.config.implementation_cmd, loaded.path.parent())
        .map_err(|error| format!("Cannot launch the sidecar: {error}"))?;
    let mut sidecar =
        Sidecar::spawn(&spec).map_err(|error| format!("Cannot spawn the sidecar: {error}"))?;

    let hello = sidecar.request(
        0,
        request::Body::Hello(HelloRequest {
            min_version: PROTOCOL_VERSION,
            max_version: PROTOCOL_VERSION,
        }),
    );
    match hello {
        Ok(response::Body::Hello(hello)) if hello.version == PROTOCOL_VERSION => {}
        Ok(response::Body::Hello(hello)) => {
            sidecar.shutdown();
            return Err(format!(
                "sidecar selected unsupported protocol version {}",
                hello.version
            ));
        }
        Ok(_) => {
            sidecar.shutdown();
            return Err("sidecar returned an unexpected handshake response".to_owned());
        }
        Err(error) => {
            sidecar.shutdown();
            return Err(format!("sidecar handshake failed: {error}"));
        }
    }

    let opened = sidecar.request(1, request::Body::AllocEnv(AllocEnvRequest {}));
    match opened {
        Ok(response::Body::Operation(operation)) if operation.success => {}
        Ok(response::Body::Operation(operation)) => {
            sidecar.shutdown();
            return Err(if operation.error_message.is_empty() {
                "the sidecar rejected alloc_env".to_owned()
            } else {
                operation.error_message
            });
        }
        Ok(_) => {
            sidecar.shutdown();
            return Err("sidecar returned an unexpected alloc_env response".to_owned());
        }
        Err(error) => {
            sidecar.shutdown();
            return Err(format!("alloc_env failed: {error}"));
        }
    }

    *handles::lock(&env.sidecar) = Some(sidecar);
    env.set_next_request_id(2);
    Ok(())
}

/// Map a sidecar operation result onto an ODBC return code and diagnostics.
fn handle_operation(diags: &DiagSink, operation: OperationResponse) -> SQLRETURN {
    if operation.success {
        return SQL_SUCCESS;
    }
    let state = if operation.sql_state.is_empty() {
        "HY000"
    } else {
        operation.sql_state.as_str()
    };
    let message = if operation.error_message.is_empty() {
        "The sidecar rejected the operation"
    } else {
        operation.error_message.as_str()
    };
    diags.set(state, 0, message);
    SQL_ERROR
}

/// Open the data source on an allocated connection object.
fn connect(dbc: &Connection, connection_string: &str) -> SQLRETURN {
    if dbc.connected.load(Ordering::Acquire) {
        dbc.diags.set(
            "08002",
            0,
            "Connection name in use: the connection is already open",
        );
        return SQL_ERROR;
    }

    if connection_string.trim().is_empty() {
        dbc.diags.set("08001", 0, "The connection string is empty");
        return SQL_ERROR;
    }

    let Some(env) = handles::get_env(dbc.env) else {
        dbc.diags
            .set("08001", 0, "The environment is not available");
        return SQL_ERROR;
    };

    let request = request::Body::Connect(ConnectRequest {
        connection_id: dbc.connection_id,
        connection_string: connection_string.to_owned(),
    });
    match env.request(request) {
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
    }
}

/// Best-effort release of a connection object before the host forgets it.
fn release_connection(dbc: &Connection) {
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
// Diagnostics
// -------------------------------------------------------------------------

#[unsafe(no_mangle)]
pub unsafe extern "system" fn SQLGetDiagRec(
    handle_type: SQLSMALLINT,
    handle: SQLHANDLE,
    rec_number: SQLSMALLINT,
    sql_state: *mut SQLCHAR,
    native_error: *mut SQLINTEGER,
    message_text: *mut SQLCHAR,
    buffer_length: SQLSMALLINT,
    text_length: *mut SQLSMALLINT,
) -> SQLRETURN {
    guard_with_handle(handle_type, handle, || {
        let Some(return_code) = with_diags(handle_type, handle, |diags| {
            let records = diags.records();
            if rec_number < 1 {
                return SQL_ERROR;
            }
            let Some(record) = records.get((rec_number - 1) as usize) else {
                return SQL_NO_DATA;
            };

            if !sql_state.is_null() {
                // SAFETY: ODBC requires a 6-byte buffer here: five SQLSTATE
                // characters plus a NUL terminator.
                unsafe {
                    std::ptr::copy_nonoverlapping(
                        record.sql_state.as_ptr(),
                        sql_state,
                        SQL_STATE_LEN,
                    );
                    *sql_state.add(SQL_STATE_LEN) = 0;
                }
            }
            if !native_error.is_null() {
                // SAFETY: checked non-null above.
                unsafe { *native_error = record.native_error };
            }
            // SAFETY: the caller owns the message buffer.
            unsafe {
                let message = encode_ansi(&record.message);
                write_bytes(message_text, buffer_length, &message, text_length)
            }
        }) else {
            return SQL_INVALID_HANDLE;
        };
        return_code
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "system" fn SQLGetDiagField(
    handle_type: SQLSMALLINT,
    handle: SQLHANDLE,
    rec_number: SQLSMALLINT,
    diag_identifier: SQLSMALLINT,
    diag_info: SQLPOINTER,
    buffer_length: SQLSMALLINT,
    string_length: *mut SQLSMALLINT,
) -> SQLRETURN {
    guard_with_handle(handle_type, handle, || {
        let Some(return_code) = with_diags(handle_type, handle, |diags| {
            let records = diags.records();

            // SAFETY: `diag_info` is interpreted according to the requested
            // diagnostic field; the Driver Manager guarantees a matching type
            // and buffer size.
            unsafe {
                match diag_identifier {
                    SQL_DIAG_NUMBER => {
                        let Some(count) = diag_info.cast::<SQLINTEGER>().as_mut() else {
                            return SQL_ERROR;
                        };
                        *count = i32::try_from(records.len()).unwrap_or(i32::MAX);
                        SQL_SUCCESS
                    }
                    SQL_DIAG_RETURNCODE => {
                        let Some(return_code) = diag_info.cast::<SQLRETURN>().as_mut() else {
                            return SQL_ERROR;
                        };
                        *return_code = if records.is_empty() {
                            SQL_SUCCESS
                        } else {
                            SQL_ERROR
                        };
                        SQL_SUCCESS
                    }
                    _ => {
                        if rec_number < 1 {
                            return SQL_ERROR;
                        }
                        let Some(record) = records.get((rec_number - 1) as usize) else {
                            return SQL_NO_DATA;
                        };
                        match diag_identifier {
                            SQL_DIAG_SQLSTATE => {
                                if buffer_length < 0 {
                                    return SQL_ERROR;
                                }
                                if !string_length.is_null() {
                                    *string_length = SQL_STATE_LEN as SQLSMALLINT;
                                }
                                let capacity = buffer_length as usize;
                                if capacity == 0 {
                                    return SQL_SUCCESS;
                                }
                                if diag_info.is_null() {
                                    return SQL_ERROR;
                                }
                                // One byte is reserved for the NUL terminator.
                                let copied = SQL_STATE_LEN.min(capacity - 1);
                                if copied > 0 {
                                    std::ptr::copy_nonoverlapping(
                                        record.sql_state.as_ptr(),
                                        diag_info.cast::<SQLCHAR>(),
                                        copied,
                                    );
                                }
                                *diag_info.cast::<SQLCHAR>().add(copied) = 0;
                                if copied < SQL_STATE_LEN {
                                    SQL_SUCCESS_WITH_INFO
                                } else {
                                    SQL_SUCCESS
                                }
                            }
                            SQL_DIAG_NATIVE => {
                                let Some(native) = diag_info.cast::<SQLINTEGER>().as_mut() else {
                                    return SQL_ERROR;
                                };
                                *native = record.native_error;
                                SQL_SUCCESS
                            }
                            SQL_DIAG_MESSAGE_TEXT => {
                                let message = encode_ansi(&record.message);
                                write_bytes(
                                    diag_info.cast::<SQLCHAR>(),
                                    buffer_length,
                                    &message,
                                    string_length,
                                )
                            }
                            _ => SQL_ERROR,
                        }
                    }
                }
            }
        }) else {
            return SQL_INVALID_HANDLE;
        };
        return_code
    })
}

fn with_diags<T>(
    handle_type: SQLSMALLINT,
    handle: SQLHANDLE,
    use_sink: impl FnOnce(&DiagSink) -> T,
) -> Option<T> {
    let id = handles::from_handle(handle)?;
    let object: HandleObject = handles::get(id)?;
    match (handle_type, object) {
        (SQL_HANDLE_ENV, HandleObject::Env(env)) => Some(use_sink(&env.diags)),
        (SQL_HANDLE_DBC, HandleObject::Dbc(dbc)) => Some(use_sink(&dbc.diags)),
        (SQL_HANDLE_STMT, HandleObject::Stmt(stmt)) => Some(use_sink(&stmt.diags)),
        _ => None,
    }
}

// -------------------------------------------------------------------------
// String helpers
// -------------------------------------------------------------------------

/// Read a length/pointer pair from the application.
///
/// `SQL_NTS` (or any negative length) means the string is NUL-terminated; the
/// scan is bounded, unlike `CStr::from_ptr`. A null pointer is an empty string.
unsafe fn read_bytes(pointer: *const SQLCHAR, length: SQLSMALLINT) -> Result<Vec<u8>, DriverError> {
    if pointer.is_null() {
        return Ok(Vec::new());
    }

    if length < 0 {
        if length != SQL_NTS {
            return Err(DriverError::InvalidLength(i32::from(length)));
        }
        let mut len = 0usize;
        while len < MAX_STRING_BYTES {
            // SAFETY: the caller guarantees a readable NUL-terminated buffer.
            if unsafe { *pointer.add(len) } == 0 {
                // SAFETY: `len` bytes precede the NUL.
                return Ok(unsafe { std::slice::from_raw_parts(pointer, len) }.to_vec());
            }
            len += 1;
        }
        return Err(DriverError::StringTooLong);
    }

    let len = length as usize;
    if len > MAX_STRING_BYTES {
        return Err(DriverError::StringTooLong);
    }
    // SAFETY: the caller guarantees `length` readable bytes.
    Ok(unsafe { std::slice::from_raw_parts(pointer, len) }.to_vec())
}

unsafe fn read_string(pointer: *const SQLCHAR, length: SQLSMALLINT) -> Result<String, DriverError> {
    // SAFETY: forwarded from the caller.
    let bytes = unsafe { read_bytes(pointer, length)? };
    // ANSI entrypoints receive characters in the active code page, while the
    // sidecar protocol is UTF-8.
    Ok(decode_ansi(&bytes))
}

/// Quote a connection-string value when ODBC's grammar requires it.
fn quote_value(value: &str) -> String {
    let needs_braces = value.contains([';', '{', '}', '=']) || value.trim() != value;
    if !needs_braces {
        return value.to_owned();
    }
    format!("{{{}}}", value.replace('}', "}}"))
}

/// Copy a byte string into an ODBC output buffer, NUL-terminating it.
unsafe fn write_bytes(
    destination: *mut SQLCHAR,
    buffer_length: SQLSMALLINT,
    source: &[u8],
    length_pointer: *mut SQLSMALLINT,
) -> SQLRETURN {
    if buffer_length < 0 {
        return SQL_ERROR;
    }

    let full_length = source.len().min(SQLSMALLINT::MAX as usize) as SQLSMALLINT;
    if !length_pointer.is_null() {
        // SAFETY: checked non-null above.
        unsafe { *length_pointer = full_length };
    }

    if destination.is_null() || buffer_length == 0 {
        return SQL_SUCCESS;
    }

    let capacity = (buffer_length as usize).saturating_sub(1);
    let copied = source.len().min(capacity);
    // SAFETY: the caller guarantees `buffer_length` writable bytes.
    unsafe {
        std::ptr::copy_nonoverlapping(source.as_ptr(), destination, copied);
        *destination.add(copied) = 0;
    }

    if copied < source.len() {
        SQL_SUCCESS_WITH_INFO
    } else {
        SQL_SUCCESS
    }
}

unsafe fn write_output_string(
    destination: *mut SQLCHAR,
    buffer_length: SQLSMALLINT,
    source: &str,
    length_pointer: *mut SQLSMALLINT,
) -> SQLRETURN {
    let encoded = encode_ansi(source);
    // SAFETY: forwarded from the caller.
    unsafe { write_bytes(destination, buffer_length, &encoded, length_pointer) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nts_reads_up_to_the_nul() {
        let text = b"DSN=mock;UID=user\0";
        let value = unsafe { read_string(text.as_ptr(), SQL_NTS) }.expect("read");
        assert_eq!(value, "DSN=mock;UID=user");
    }

    #[test]
    fn explicit_length_is_honoured() {
        let text = b"abcdef\0";
        let value = unsafe { read_string(text.as_ptr(), 3) }.expect("read");
        assert_eq!(value, "abc");
    }

    #[test]
    fn null_pointer_is_an_empty_string() {
        let value = unsafe { read_string(std::ptr::null(), SQL_NTS) }.expect("read");
        assert!(value.is_empty());
    }

    #[test]
    fn negative_length_other_than_nts_is_rejected() {
        let text = b"abc\0";
        let result = unsafe { read_bytes(text.as_ptr(), -5) };
        assert!(matches!(result, Err(DriverError::InvalidLength(-5))));
    }

    #[test]
    fn output_buffer_is_truncated_with_info() {
        let mut buffer = [0xFFu8; 8];
        let mut length: SQLSMALLINT = 0;
        let return_code = unsafe {
            write_output_string(buffer.as_mut_ptr(), 8, "DSN=a;UID=u;PWD=p;", &mut length)
        };
        assert_eq!(return_code, SQL_SUCCESS_WITH_INFO);
        assert_eq!(length as usize, "DSN=a;UID=u;PWD=p;".len());
        assert_eq!(&buffer[..7], b"DSN=a;U");
        assert_eq!(buffer[7], 0);
    }

    #[test]
    fn output_buffer_reports_full_length() {
        let mut buffer = [0u8; 64];
        let mut length: SQLSMALLINT = 0;
        let return_code =
            unsafe { write_output_string(buffer.as_mut_ptr(), 64, "abc", &mut length) };
        assert_eq!(return_code, SQL_SUCCESS);
        assert_eq!(length, 3);
        assert_eq!(&buffer[..4], b"abc\0");
    }

    #[test]
    fn null_output_buffer_is_tolerated() {
        let mut length: SQLSMALLINT = 0;
        let return_code =
            unsafe { write_output_string(std::ptr::null_mut(), 0, "abc", &mut length) };
        assert_eq!(return_code, SQL_SUCCESS);
        assert_eq!(length, 3);
    }

    #[test]
    fn guard_converts_panics_to_sql_error() {
        assert_eq!(guard(|| panic!("boom")), SQL_ERROR);
        assert_eq!(guard(|| SQL_SUCCESS), SQL_SUCCESS);
    }

    #[test]
    fn panic_leaves_a_diagnostic_on_the_handle() {
        let env = handles::alloc_env();
        let handle = handles::to_handle(env);

        assert_eq!(
            guard_with_handle(SQL_HANDLE_ENV, handle, || panic!("boom")),
            SQL_ERROR
        );
        let records = handles::get_env(env).expect("env").diags.records();
        assert_eq!(records.len(), 1);
        assert_eq!(records[0].state_str(), "HY000");

        assert_eq!(handles::free(SQL_HANDLE_ENV, handle), SQL_SUCCESS);
    }

    #[test]
    fn connection_values_are_braced_when_needed() {
        assert_eq!(quote_value("plain"), "plain");
        assert_eq!(quote_value("a;b"), "{a;b}");
        assert_eq!(quote_value("a}b"), "{a}}b}");
        assert_eq!(quote_value(" padded "), "{ padded }");
    }

    #[test]
    fn set_env_attr_rejects_invalid_values_and_attributes() {
        let env = handles::alloc_env();
        let handle = handles::to_handle(env);
        let env_object = handles::get_env(env).expect("env");

        // SAFETY: freshly allocated handle and valid value pointer.
        unsafe {
            assert_eq!(
                SQLSetEnvAttr(handle, SQL_ATTR_ODBC_VERSION, 99isize as SQLPOINTER, 0),
                SQL_ERROR
            );
        }
        assert_eq!(env_object.diags.records()[0].state_str(), "HY024");

        // SAFETY: as above.
        unsafe {
            assert_eq!(
                SQLSetEnvAttr(handle, 12_345, std::ptr::null_mut(), 0),
                SQL_ERROR
            );
        }
        assert_eq!(env_object.diags.records()[0].state_str(), "HY092");

        assert_eq!(handles::free(SQL_HANDLE_ENV, handle), SQL_SUCCESS);
    }

    #[test]
    fn set_env_attr_after_connection_is_a_sequence_error() {
        let env = handles::alloc_env();
        let dbc = handles::alloc_dbc(env, 1).expect("dbc");

        // SAFETY: valid handles and value pointer.
        unsafe {
            assert_eq!(
                SQLSetEnvAttr(
                    handles::to_handle(env),
                    SQL_ATTR_ODBC_VERSION,
                    SQL_OV_ODBC3 as isize as SQLPOINTER,
                    0
                ),
                SQL_ERROR
            );
        }
        let env_object = handles::get_env(env).expect("env");
        assert_eq!(env_object.diags.records()[0].state_str(), "HY010");

        assert_eq!(
            handles::free(SQL_HANDLE_DBC, handles::to_handle(dbc)),
            SQL_SUCCESS
        );
        assert_eq!(
            handles::free(SQL_HANDLE_ENV, handles::to_handle(env)),
            SQL_SUCCESS
        );
    }

    #[test]
    fn diag_rec_rejects_record_zero() {
        let env = handles::alloc_env();
        // SAFETY: the handle is valid; null output pointers are allowed here
        // because the call fails before they are used.
        unsafe {
            assert_eq!(
                SQLGetDiagRec(
                    SQL_HANDLE_ENV,
                    handles::to_handle(env),
                    0,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    0,
                    std::ptr::null_mut(),
                ),
                SQL_ERROR
            );
        }
        assert_eq!(
            handles::free(SQL_HANDLE_ENV, handles::to_handle(env)),
            SQL_SUCCESS
        );
    }

    #[test]
    fn diag_field_reads_number_state_and_message() {
        let env = handles::alloc_env();
        let handle = handles::to_handle(env);
        let env_object = handles::get_env(env).expect("env");
        env_object.diags.set("28000", 7, "login failed");

        let mut number: SQLINTEGER = 0;
        // SAFETY: buffers are sized for each call and the handle is valid.
        unsafe {
            assert_eq!(
                SQLGetDiagField(
                    SQL_HANDLE_ENV,
                    handle,
                    0,
                    SQL_DIAG_NUMBER,
                    (&mut number as *mut SQLINTEGER).cast(),
                    0,
                    std::ptr::null_mut(),
                ),
                SQL_SUCCESS
            );
        }
        assert_eq!(number, 1);

        let mut state = [0xFFu8; 6];
        let mut length: SQLSMALLINT = 0;
        // SAFETY: as above.
        unsafe {
            assert_eq!(
                SQLGetDiagField(
                    SQL_HANDLE_ENV,
                    handle,
                    1,
                    SQL_DIAG_SQLSTATE,
                    state.as_mut_ptr().cast(),
                    state.len() as SQLSMALLINT,
                    &mut length,
                ),
                SQL_SUCCESS
            );
        }
        assert_eq!(&state[..5], b"28000");
        assert_eq!(state[5], 0);
        assert_eq!(length, 5);

        // Five bytes leave no room for the terminator, so the last SQLSTATE
        // character is truncated and the call reports it.
        let mut small = [0xFFu8; 5];
        let mut length: SQLSMALLINT = 0;
        // SAFETY: as above.
        unsafe {
            assert_eq!(
                SQLGetDiagField(
                    SQL_HANDLE_ENV,
                    handle,
                    1,
                    SQL_DIAG_SQLSTATE,
                    small.as_mut_ptr().cast(),
                    small.len() as SQLSMALLINT,
                    &mut length,
                ),
                SQL_SUCCESS_WITH_INFO
            );
        }
        assert_eq!(&small[..4], b"2800");
        assert_eq!(small[4], 0);
        assert_eq!(length, 5);

        // A negative buffer length is invalid.
        // SAFETY: as above.
        unsafe {
            assert_eq!(
                SQLGetDiagField(
                    SQL_HANDLE_ENV,
                    handle,
                    1,
                    SQL_DIAG_SQLSTATE,
                    state.as_mut_ptr().cast(),
                    -1,
                    &mut length,
                ),
                SQL_ERROR
            );
        }

        let mut message = [0u8; 8];
        let mut length: SQLSMALLINT = 0;
        // SAFETY: as above.
        unsafe {
            assert_eq!(
                SQLGetDiagField(
                    SQL_HANDLE_ENV,
                    handle,
                    1,
                    SQL_DIAG_MESSAGE_TEXT,
                    message.as_mut_ptr().cast(),
                    message.len() as SQLSMALLINT,
                    &mut length,
                ),
                SQL_SUCCESS_WITH_INFO
            );
        }
        assert_eq!(length, "login failed".len() as SQLSMALLINT);
        assert_eq!(&message[..7], b"login f");
        assert_eq!(message[7], 0);

        assert_eq!(handles::free(SQL_HANDLE_ENV, handle), SQL_SUCCESS);
    }

    #[test]
    fn negative_output_buffer_length_is_an_error() {
        let mut buffer = [0u8; 8];
        let mut length: SQLSMALLINT = 0;
        assert_eq!(
            unsafe { write_output_string(buffer.as_mut_ptr(), -1, "abc", &mut length) },
            SQL_ERROR
        );
    }
}
