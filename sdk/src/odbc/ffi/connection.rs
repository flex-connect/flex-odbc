//! Connection entrypoints and their shared helpers.

use std::sync::atomic::Ordering;

use flex_odbc_proto::{ConnectRequest, DisconnectRequest, FreeConnectRequest, request, response};

use crate::odbc::handles::{self, Connection};
use crate::odbc::*;

use super::common::{guard, guard_with_handle, handle_operation};
use super::strings::{quote_value, read_string, write_output_string};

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

/// Open the data source on an allocated connection object.
pub(super) fn connect(dbc: &Connection, connection_string: &str) -> SQLRETURN {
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
