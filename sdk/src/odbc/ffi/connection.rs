//! Connection entrypoints and their shared helpers.

use std::sync::Arc;

use flex_odbc_proto::{
    AttributeScope, DisconnectRequest, GetAttributeRequest, SetAttributeRequest,
    attribute_response, request, response, set_attribute_request,
};

use crate::error::{DriverError, IpcError};
use crate::odbc::attributes::{AttributeValue, AutocommitMirror};
use crate::odbc::connect::{
    BrowseConnectOutcome, DriverConnectOutcome, browse_connect, connect, driver_connect,
    record_connection_identity, report_config_failure_for_location, resolve_connection_location,
    terminate_browse_binding,
};
use crate::odbc::diag::{DiagRecord, SqlState};
use crate::odbc::error::SqlOk;
use crate::odbc::handles::{self, Connection, Environment, Session};
use crate::odbc::info::{self, InfoValue};
use crate::odbc::sql_normalize::Mode;
use crate::odbc::*;
use crate::platform::encode_ansi;
use crate::sidecar::NotifyOutcome;

use super::catalog::{Ansi, OdbcText, Wide};
use super::common::{
    DbcCtx, DescCtx, EnvCtx, ResolveFailure, StmtCtx, finish_connection_error, finish_dbc,
    guard_with_handle, guard_with_handle_allow_poisoned, map_reply, operation_succeeded,
    request_attribute, request_failure, write_attribute_output,
};
use super::strings::{
    quote_value, read_bytes, read_string, read_wide_string, read_wide_units, write_output_string,
    write_wide_output_string,
};

fn with_dbc(handle: SQLHDBC, body: impl FnOnce(DbcCtx) -> SQLRETURN) -> SQLRETURN {
    let result = (|| -> Result<SQLRETURN, ResolveFailure> {
        let cx = DbcCtx::resolve(handle)?;
        Ok(body(cx))
    })();
    match result {
        Ok(code) => code,
        Err(ResolveFailure(code)) => code,
    }
}

#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn SQLConnect(
    connection_handle: SQLHDBC,
    server_name: *mut SQLCHAR,
    name_length_1: SQLSMALLINT,
    user_name: *mut SQLCHAR,
    name_length_2: SQLSMALLINT,
    authentication: *mut SQLCHAR,
    name_length_3: SQLSMALLINT,
) -> SQLRETURN {
    super::trace::traced_handle(
        "SQLConnect",
        SQL_HANDLE_DBC,
        connection_handle,
        || {
            guard_with_handle(SQL_HANDLE_DBC, connection_handle, || {
                let Ok(DbcCtx { dbc, .. }) = DbcCtx::resolve(connection_handle) else {
                    return SQL_INVALID_HANDLE;
                };
                let Some(_window) = dbc.begin_connect() else {
                    dbc.diags().clear();
                    dbc.diags().set(
                        SqlState::FunctionSequenceError,
                        0,
                        "Function sequence error",
                    );
                    return SQL_ERROR;
                };
                dbc.diags().clear();
                if dbc.browse_active() {
                    dbc.diags().set(
                        SqlState::FunctionSequenceError,
                        0,
                        "Function sequence error: a browse sequence is active",
                    );
                    return SQL_ERROR;
                }

                let read = |ptr: *mut SQLCHAR, length: SQLSMALLINT, what: &str| -> Option<String> {
                    // SAFETY: the caller guarantees the pointer/length pair is valid.
                    match unsafe { read_string(ptr, i32::from(length)) } {
                        Ok(value) => Some(value),
                        Err(error) => {
                            dbc.diags().set(
                                SqlState::InvalidStringOrBufferLength,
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
                crate::trace::note_text("server_name", &server);
                dbc.set_connection_identity(
                    if server.is_empty() {
                        String::new()
                    } else {
                        server.clone()
                    },
                    String::new(),
                );
                let Some(user) = read(user_name, name_length_2, "user name") else {
                    return SQL_ERROR;
                };
                crate::trace::note_text("user_name", &user);
                let Some(auth) = read(authentication, name_length_3, "authentication") else {
                    return SQL_ERROR;
                };

                // SQLConnect has no output buffer; build the equivalent connection
                // string and use the same path as SQLDriverConnect.
                let mut connection_string = String::new();
                for (key, value) in [("DSN", server.clone()), ("UID", user), ("PWD", auth)] {
                    if !value.is_empty() {
                        connection_string.push_str(key);
                        connection_string.push('=');
                        connection_string.push_str(&quote_value(&value));
                        connection_string.push(';');
                    }
                }

                let location = resolve_connection_location(&connection_string);
                if report_config_failure_for_location(&dbc, &location) {
                    return SQL_ERROR;
                }

                if server.trim().is_empty() {
                    dbc.diags().set(
                        SqlState::DataSourceNameNotFound,
                        0,
                        "The data source name is empty",
                    );
                    return SQL_ERROR;
                }

                connect(&dbc, &connection_string, false).0
            })
        },
        move || {
            format!(
                "server_name={} user_name={} auth={}",
                super::trace::ansi_arg(server_name, i32::from(name_length_1), "server_name"),
                super::trace::ansi_arg(user_name, i32::from(name_length_2), "user_name"),
                super::trace::secret(authentication)
            )
        },
    )
}

/// `SQLConnectW`: the wide form of `SQLConnect`.
///
/// The three string arguments arrive as UTF-16LE and their lengths are
/// `SQLWCHAR` (16-bit unit) counts. The entrypoint decodes them, builds the same
/// `DSN`/`UID`/`PWD` connection string as the ANSI form, and uses the shared
/// `connect` path. There are no output arguments.
#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn SQLConnectW(
    connection_handle: SQLHDBC,
    server_name: *mut SQLWCHAR,
    name_length_1: SQLSMALLINT,
    user_name: *mut SQLWCHAR,
    name_length_2: SQLSMALLINT,
    authentication: *mut SQLWCHAR,
    name_length_3: SQLSMALLINT,
) -> SQLRETURN {
    super::trace::traced_handle(
        "SQLConnectW",
        SQL_HANDLE_DBC,
        connection_handle,
        || {
            guard_with_handle(SQL_HANDLE_DBC, connection_handle, || {
                let Ok(DbcCtx { dbc, .. }) = DbcCtx::resolve(connection_handle) else {
                    return SQL_INVALID_HANDLE;
                };
                let Some(_window) = dbc.begin_connect() else {
                    dbc.diags().clear();
                    dbc.diags().set(
                        SqlState::FunctionSequenceError,
                        0,
                        "Function sequence error",
                    );
                    return SQL_ERROR;
                };
                dbc.diags().clear();
                if dbc.browse_active() {
                    dbc.diags().set(
                        SqlState::FunctionSequenceError,
                        0,
                        "Function sequence error: a browse sequence is active",
                    );
                    return SQL_ERROR;
                }

                let read =
                    |ptr: *mut SQLWCHAR, length: SQLSMALLINT, what: &str| -> Option<String> {
                        // SAFETY: the caller guarantees the pointer/length pair is valid.
                        match unsafe { read_wide_string(ptr, i32::from(length)) } {
                            Ok(value) => Some(value),
                            Err(error) => {
                                match error {
                                    DriverError::InvalidUtf16 => {
                                        dbc.diags().invalid_character_value();
                                    }
                                    error => {
                                        dbc.diags().set(
                                            SqlState::InvalidStringOrBufferLength,
                                            0,
                                            format!("Invalid {what} length or buffer: {error}"),
                                        );
                                    }
                                }
                                None
                            }
                        }
                    };

                let Some(server) = read(server_name, name_length_1, "server name") else {
                    return SQL_ERROR;
                };
                crate::trace::note_text("server_name", &server);
                dbc.set_connection_identity(
                    if server.is_empty() {
                        String::new()
                    } else {
                        server.clone()
                    },
                    String::new(),
                );
                let Some(user) = read(user_name, name_length_2, "user name") else {
                    return SQL_ERROR;
                };
                crate::trace::note_text("user_name", &user);
                let Some(auth) = read(authentication, name_length_3, "authentication") else {
                    return SQL_ERROR;
                };

                // SQLConnectW has no output buffer; build the equivalent connection
                // string and use the same path as SQLConnect.
                let mut connection_string = String::new();
                for (key, value) in [("DSN", server.clone()), ("UID", user), ("PWD", auth)] {
                    if !value.is_empty() {
                        connection_string.push_str(key);
                        connection_string.push('=');
                        connection_string.push_str(&quote_value(&value));
                        connection_string.push(';');
                    }
                }

                let location = resolve_connection_location(&connection_string);
                if report_config_failure_for_location(&dbc, &location) {
                    return SQL_ERROR;
                }

                if server.trim().is_empty() {
                    dbc.diags().set(
                        SqlState::DataSourceNameNotFound,
                        0,
                        "The data source name is empty",
                    );
                    return SQL_ERROR;
                }

                connect(&dbc, &connection_string, false).0
            })
        },
        move || {
            format!(
                "server_name={} user_name={} auth={}",
                super::trace::wide_arg(server_name, i32::from(name_length_1), "server_name"),
                super::trace::wide_arg(user_name, i32::from(name_length_2), "user_name"),
                super::trace::secret(authentication)
            )
        },
    )
}

#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn SQLDriverConnect(
    connection_handle: SQLHDBC,
    window_handle: SQLHWND,
    in_connection_string: *mut SQLCHAR,
    string_length_1: SQLSMALLINT,
    out_connection_string: *mut SQLCHAR,
    string_length_2: SQLSMALLINT,
    string_length_2_ptr: *mut SQLSMALLINT,
    driver_completion: SQLUSMALLINT,
) -> SQLRETURN {
    super::trace::traced_handle(
        "SQLDriverConnect",
        SQL_HANDLE_DBC,
        connection_handle,
        || {
            guard_with_handle(SQL_HANDLE_DBC, connection_handle, || {
                let Ok(DbcCtx { dbc, .. }) = DbcCtx::resolve(connection_handle) else {
                    return SQL_INVALID_HANDLE;
                };
                let Some(_window) = dbc.begin_connect() else {
                    dbc.diags().clear();
                    dbc.diags().set(
                        SqlState::FunctionSequenceError,
                        0,
                        "Function sequence error",
                    );
                    return SQL_ERROR;
                };
                dbc.diags().clear();
                if dbc.browse_active() {
                    dbc.diags().set(
                        SqlState::FunctionSequenceError,
                        0,
                        "Function sequence error: a browse sequence is active",
                    );
                    return SQL_ERROR;
                }

                if !driver_completion_is_valid(driver_completion) {
                    dbc.diags().set(
                        SqlState::InvalidDriverCompletion,
                        0,
                        "Invalid driver completion value",
                    );
                    return SQL_ERROR;
                }
                if driver_completion != SQL_DRIVER_NOPROMPT && window_handle.is_null() {
                    dbc.diags().set(
                        SqlState::DialogFailed,
                        0,
                        "Dialog failed: a prompting mode requires a window handle",
                    );
                    return SQL_ERROR;
                }

                // SAFETY: the caller guarantees the pointer/length pair is valid.
                let connection_string = match unsafe {
                    read_string(in_connection_string, i32::from(string_length_1))
                } {
                    Ok(value) => value,
                    Err(error) => {
                        dbc.diags().set(
                            SqlState::InvalidStringOrBufferLength,
                            0,
                            format!("Invalid connection string length or buffer: {error}"),
                        );
                        return SQL_ERROR;
                    }
                };
                crate::trace::note_connection_string("in_connection_string", &connection_string);
                record_connection_identity(&dbc, &connection_string);

                let (return_code, echo) = match driver_connect(
                    &dbc,
                    &connection_string,
                    driver_completion,
                    window_handle,
                ) {
                    DriverConnectOutcome::Cancelled => return SQL_NO_DATA,
                    DriverConnectOutcome::Failed(error) => {
                        return finish_connection_error(&dbc, error);
                    }
                    DriverConnectOutcome::Connection {
                        return_code,
                        echo: None,
                    } => return return_code,
                    DriverConnectOutcome::Connection {
                        return_code,
                        echo: Some(echo),
                    } => (return_code, echo),
                };

                // A negative `BufferLength` (any negative value, not only `SQL_NTS`)
                // is treated as no output buffer: no text is written, `StringLength2Ptr`
                // is still set, and the connection result is returned. The shared
                // writer keeps rejecting a negative length for its other callers.
                let output_length = if string_length_2 < 0 {
                    0
                } else {
                    string_length_2
                };
                // SAFETY: the caller owns the output buffer; null is tolerated.
                let write_return = unsafe {
                    write_output_string(
                        out_connection_string,
                        output_length,
                        &echo,
                        string_length_2_ptr,
                    )
                };
                if write_return == SQL_SUCCESS_WITH_INFO {
                    dbc.diags().truncated();
                    return SQL_SUCCESS_WITH_INFO;
                }
                if write_return == SQL_ERROR {
                    return SQL_ERROR;
                }
                return_code
            })
        },
        move || {
            format!(
                "window_handle={} in_connection_string={} out_connection_string={} string_length_2_ptr={} driver_completion={driver_completion}",
                super::trace::pointer(window_handle),
                super::trace::ansi_arg(
                    in_connection_string,
                    i32::from(string_length_1),
                    "in_connection_string"
                ),
                super::trace::pointer(out_connection_string),
                super::trace::pointer(string_length_2_ptr)
            )
        },
    )
}

/// `SQLDriverConnectW`: the wide form of `SQLDriverConnect`.
///
/// The connection string arrives as UTF-16LE and is decoded to a Rust `String`
/// for the shared `connect` path; a resolved DSN or a completed prompt provides
/// the echo, re-encoded as UTF-16LE. Length arguments and `BufferLength` are
/// `SQLWCHAR` (16-bit unit) counts. The completion and window-handle rules are
/// identical to the ANSI entrypoint.
#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn SQLDriverConnectW(
    connection_handle: SQLHDBC,
    window_handle: SQLHWND,
    in_connection_string: *mut SQLWCHAR,
    string_length_1: SQLSMALLINT,
    out_connection_string: *mut SQLWCHAR,
    string_length_2: SQLSMALLINT,
    string_length_2_ptr: *mut SQLSMALLINT,
    driver_completion: SQLUSMALLINT,
) -> SQLRETURN {
    super::trace::traced_handle(
        "SQLDriverConnectW",
        SQL_HANDLE_DBC,
        connection_handle,
        || {
            guard_with_handle(SQL_HANDLE_DBC, connection_handle, || {
                let Ok(DbcCtx { dbc, .. }) = DbcCtx::resolve(connection_handle) else {
                    return SQL_INVALID_HANDLE;
                };
                let Some(_window) = dbc.begin_connect() else {
                    dbc.diags().clear();
                    dbc.diags().set(
                        SqlState::FunctionSequenceError,
                        0,
                        "Function sequence error",
                    );
                    return SQL_ERROR;
                };
                dbc.diags().clear();
                if dbc.browse_active() {
                    dbc.diags().set(
                        SqlState::FunctionSequenceError,
                        0,
                        "Function sequence error: a browse sequence is active",
                    );
                    return SQL_ERROR;
                }

                if !driver_completion_is_valid(driver_completion) {
                    dbc.diags().set(
                        SqlState::InvalidDriverCompletion,
                        0,
                        "Invalid driver completion value",
                    );
                    return SQL_ERROR;
                }
                if driver_completion != SQL_DRIVER_NOPROMPT && window_handle.is_null() {
                    dbc.diags().set(
                        SqlState::DialogFailed,
                        0,
                        "Dialog failed: a prompting mode requires a window handle",
                    );
                    return SQL_ERROR;
                }

                // SAFETY: the caller guarantees the pointer/length pair is valid.
                let connection_string = match unsafe {
                    read_wide_string(in_connection_string, i32::from(string_length_1))
                } {
                    Ok(value) => value,
                    Err(error) => {
                        match error {
                            DriverError::InvalidUtf16 => dbc.diags().invalid_character_value(),
                            error => {
                                dbc.diags().set(
                                    SqlState::InvalidStringOrBufferLength,
                                    0,
                                    format!("Invalid connection string length or buffer: {error}"),
                                );
                            }
                        }
                        return SQL_ERROR;
                    }
                };
                crate::trace::note_connection_string("in_connection_string", &connection_string);
                record_connection_identity(&dbc, &connection_string);

                let (return_code, echo) = match driver_connect(
                    &dbc,
                    &connection_string,
                    driver_completion,
                    window_handle,
                ) {
                    DriverConnectOutcome::Cancelled => return SQL_NO_DATA,
                    DriverConnectOutcome::Failed(error) => {
                        return finish_connection_error(&dbc, error);
                    }
                    DriverConnectOutcome::Connection {
                        return_code,
                        echo: None,
                    } => return return_code,
                    DriverConnectOutcome::Connection {
                        return_code,
                        echo: Some(echo),
                    } => (return_code, echo),
                };

                // A negative `BufferLength` (any negative value, not only `SQL_NTS`)
                // is treated as no output buffer: no text is written, `StringLength2Ptr`
                // is still set, and the connection result is returned. The shared
                // writer keeps rejecting a negative length for its other callers.
                let output_length = if string_length_2 < 0 {
                    0
                } else {
                    string_length_2
                };
                // SAFETY: the caller owns the output buffer; null is tolerated.
                let write_return = unsafe {
                    write_wide_output_string(
                        out_connection_string,
                        output_length,
                        &echo,
                        string_length_2_ptr,
                    )
                };
                if write_return == SQL_SUCCESS_WITH_INFO {
                    dbc.diags().truncated();
                    return SQL_SUCCESS_WITH_INFO;
                }
                if write_return == SQL_ERROR {
                    return SQL_ERROR;
                }
                return_code
            })
        },
        move || {
            format!(
                "window_handle={} in_connection_string={} out_connection_string={} string_length_2_ptr={} driver_completion={driver_completion}",
                super::trace::pointer(window_handle),
                super::trace::wide_arg(
                    in_connection_string,
                    i32::from(string_length_1),
                    "in_connection_string"
                ),
                super::trace::pointer(out_connection_string),
                super::trace::pointer(string_length_2_ptr)
            )
        },
    )
}

#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn SQLBrowseConnect(
    connection_handle: SQLHDBC,
    in_connection_string: *mut SQLCHAR,
    string_length_1: SQLSMALLINT,
    out_connection_string: *mut SQLCHAR,
    buffer_length: SQLSMALLINT,
    string_length_2_ptr: *mut SQLSMALLINT,
) -> SQLRETURN {
    super::trace::traced_handle(
        "SQLBrowseConnect",
        SQL_HANDLE_DBC,
        connection_handle,
        || {
            guard_with_handle(SQL_HANDLE_DBC, connection_handle, || {
                let Ok(DbcCtx { dbc, .. }) = DbcCtx::resolve(connection_handle) else {
                    return SQL_INVALID_HANDLE;
                };
                let Some(_window) = dbc.begin_connect() else {
                    dbc.diags().clear();
                    dbc.diags().set(
                        SqlState::FunctionSequenceError,
                        0,
                        "Function sequence error",
                    );
                    return SQL_ERROR;
                };
                dbc.diags().clear();
                if string_length_1 < 0 && string_length_1 != SQL_NTS {
                    dbc.diags().set(
                        SqlState::InvalidStringOrBufferLength,
                        0,
                        format!("Invalid connection string length {string_length_1}"),
                    );
                    return SQL_ERROR;
                }
                // SAFETY: the caller guarantees the pointer/length pair is valid.
                let connection_string = match unsafe {
                    read_string(in_connection_string, i32::from(string_length_1))
                } {
                    Ok(value) => value,
                    Err(error) => {
                        dbc.diags().set(
                            SqlState::InvalidStringOrBufferLength,
                            0,
                            format!("Invalid connection string length or buffer: {error}"),
                        );
                        return SQL_ERROR;
                    }
                };
                crate::trace::note_connection_string("in_connection_string", &connection_string);
                let first_call = !dbc.browse_active();
                if first_call {
                    record_connection_identity(&dbc, &connection_string);
                }
                let (output, return_code, need_data) =
                    match browse_connect(&dbc, &connection_string) {
                        BrowseConnectOutcome::Failed => return SQL_ERROR,
                        BrowseConnectOutcome::NeedData(output) => (output, SQL_NEED_DATA, true),
                        BrowseConnectOutcome::Complete {
                            output,
                            return_code,
                        } => (output, return_code, false),
                    };
                let output_length = if buffer_length < 0 { 0 } else { buffer_length };
                // SAFETY: the caller owns the output buffer; null is tolerated.
                let write_return = unsafe {
                    write_output_string(
                        out_connection_string,
                        output_length,
                        &output,
                        string_length_2_ptr,
                    )
                };
                if write_return == SQL_SUCCESS_WITH_INFO {
                    dbc.diags().truncated();
                    if need_data {
                        dbc.diags().record_return(SQL_NEED_DATA);
                        return SQL_NEED_DATA;
                    }
                    return SQL_SUCCESS_WITH_INFO;
                }
                if need_data {
                    dbc.diags().record_return(SQL_NEED_DATA);
                    return SQL_NEED_DATA;
                }
                return_code
            })
        },
        move || {
            format!(
                "in_connection_string={} out_connection_string={} string_length_2_ptr={}",
                super::trace::ansi_arg(
                    in_connection_string,
                    i32::from(string_length_1),
                    "in_connection_string"
                ),
                super::trace::pointer(out_connection_string),
                super::trace::pointer(string_length_2_ptr)
            )
        },
    )
}

#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn SQLBrowseConnectW(
    connection_handle: SQLHDBC,
    in_connection_string: *mut SQLWCHAR,
    string_length_1: SQLSMALLINT,
    out_connection_string: *mut SQLWCHAR,
    buffer_length: SQLSMALLINT,
    string_length_2_ptr: *mut SQLSMALLINT,
) -> SQLRETURN {
    super::trace::traced_handle(
        "SQLBrowseConnectW",
        SQL_HANDLE_DBC,
        connection_handle,
        || {
            guard_with_handle(SQL_HANDLE_DBC, connection_handle, || {
                let Ok(DbcCtx { dbc, .. }) = DbcCtx::resolve(connection_handle) else {
                    return SQL_INVALID_HANDLE;
                };
                let Some(_window) = dbc.begin_connect() else {
                    dbc.diags().clear();
                    dbc.diags().set(
                        SqlState::FunctionSequenceError,
                        0,
                        "Function sequence error",
                    );
                    return SQL_ERROR;
                };
                dbc.diags().clear();
                if string_length_1 < 0 && string_length_1 != SQL_NTS {
                    dbc.diags().set(
                        SqlState::InvalidStringOrBufferLength,
                        0,
                        format!("Invalid connection string length {string_length_1}"),
                    );
                    return SQL_ERROR;
                }
                // SAFETY: the caller guarantees the pointer/length pair is valid.
                let connection_string = match unsafe {
                    read_wide_string(in_connection_string, i32::from(string_length_1))
                } {
                    Ok(value) => value,
                    Err(error) => {
                        match error {
                            DriverError::InvalidUtf16 => dbc.diags().invalid_character_value(),
                            error => {
                                dbc.diags().set(
                                    SqlState::InvalidStringOrBufferLength,
                                    0,
                                    format!("Invalid connection string length or buffer: {error}"),
                                );
                            }
                        }
                        return SQL_ERROR;
                    }
                };
                crate::trace::note_connection_string("in_connection_string", &connection_string);
                if !dbc.browse_active() {
                    record_connection_identity(&dbc, &connection_string);
                }
                let (output, return_code, need_data) =
                    match browse_connect(&dbc, &connection_string) {
                        BrowseConnectOutcome::Failed => return SQL_ERROR,
                        BrowseConnectOutcome::NeedData(output) => (output, SQL_NEED_DATA, true),
                        BrowseConnectOutcome::Complete {
                            output,
                            return_code,
                        } => (output, return_code, false),
                    };
                let output_length = if buffer_length < 0 { 0 } else { buffer_length };
                // SAFETY: the caller owns the output buffer; null is tolerated.
                let write_return = unsafe {
                    write_wide_output_string(
                        out_connection_string,
                        output_length,
                        &output,
                        string_length_2_ptr,
                    )
                };
                if write_return == SQL_SUCCESS_WITH_INFO {
                    dbc.diags().truncated();
                    if need_data {
                        dbc.diags().record_return(SQL_NEED_DATA);
                        return SQL_NEED_DATA;
                    }
                    return SQL_SUCCESS_WITH_INFO;
                }
                if need_data {
                    dbc.diags().record_return(SQL_NEED_DATA);
                    return SQL_NEED_DATA;
                }
                return_code
            })
        },
        move || {
            format!(
                "in_connection_string={} out_connection_string={} string_length_2_ptr={}",
                super::trace::wide_arg(
                    in_connection_string,
                    i32::from(string_length_1),
                    "in_connection_string"
                ),
                super::trace::pointer(out_connection_string),
                super::trace::pointer(string_length_2_ptr)
            )
        },
    )
}

#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn SQLGetInfo(
    connection_handle: SQLHDBC,
    info_type: SQLUSMALLINT,
    info_value: SQLPOINTER,
    buffer_length: SQLSMALLINT,
    string_length: *mut SQLSMALLINT,
) -> SQLRETURN {
    super::trace::traced_handle(
        "SQLGetInfo",
        SQL_HANDLE_DBC,
        connection_handle,
        || {
            guard_with_handle(SQL_HANDLE_DBC, connection_handle, || {
                // SAFETY: the caller guarantees `info_value` is writable for
                // `buffer_length` bytes (or null) and `string_length` is a writable
                // SQLSMALLINT (or null).
                unsafe {
                    get_info::<Ansi>(
                        connection_handle,
                        info_type,
                        info_value,
                        buffer_length,
                        string_length,
                    )
                }
            })
        },
        move || {
            format!(
                "info_type={info_type} info_value={} buffer_length={buffer_length} string_length={}",
                super::trace::pointer(info_value),
                super::trace::pointer(string_length)
            )
        },
    )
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
#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn SQLGetInfoW(
    connection_handle: SQLHDBC,
    info_type: SQLUSMALLINT,
    info_value: SQLPOINTER,
    buffer_length: SQLSMALLINT,
    string_length: *mut SQLSMALLINT,
) -> SQLRETURN {
    super::trace::traced_handle(
        "SQLGetInfoW",
        SQL_HANDLE_DBC,
        connection_handle,
        || {
            guard_with_handle(SQL_HANDLE_DBC, connection_handle, || {
                // SAFETY: the caller guarantees `info_value` is writable for
                // `buffer_length` bytes (or null) and `string_length` is a writable
                // SQLSMALLINT (or null).
                unsafe {
                    get_info::<Wide>(
                        connection_handle,
                        info_type,
                        info_value,
                        buffer_length,
                        string_length,
                    )
                }
            })
        },
        move || {
            format!(
                "info_type={info_type} info_value={} buffer_length={buffer_length} string_length={}",
                super::trace::pointer(info_value),
                super::trace::pointer(string_length)
            )
        },
    )
}

/// Shared implementation of the ANSI and wide `SQLGetInfo` entrypoints.
///
/// Validates in the spec's order: the handle (`SQL_INVALID_HANDLE`), clears
/// diagnostics, requires an open connection (`08003`) for sidecar-forwarded
/// values and defaults (host-owned values are available on an
/// allocated-but-unconnected DBC for the Windows DM's pre-connect
/// classification probe; `SQL_ODBC_VER` is additionally answerable after a
/// later disconnect because the reference exempts it from the open-connection
/// rule), resolves the value (unsupported `HYC00`, sidecar failures as in
/// ANSI), then writes the output.
/// For character output `BufferLength` applies only to a non-null
/// `InfoValuePtr`; the ANSI form rejects every negative length, while the wide
/// form writes UTF-16LE byte-counted and rejects a negative or odd length. A
/// null `InfoValuePtr` passes an effective length of 0 to the writer so an
/// ignored `BufferLength` is never rejected. Numeric output ignores
/// `BufferLength`. A `SQL_SUCCESS_WITH_INFO` output posts `01004`.
unsafe fn get_info<E: OdbcText>(
    connection_handle: SQLHDBC,
    info_type: SQLUSMALLINT,
    info_value: SQLPOINTER,
    buffer_length: SQLSMALLINT,
    string_length: *mut SQLSMALLINT,
) -> SQLRETURN {
    let Ok(DbcCtx { dbc, .. }) = DbcCtx::resolve(connection_handle) else {
        return SQL_INVALID_HANDLE;
    };
    dbc.diags().clear();

    // Host-owned values are available on an allocated-but-unconnected DBC:
    // the Windows DM probes SQL_DRIVER_ODBC_VER before connect to classify the
    // driver as ODBC 3.x. After a successful connect and a later disconnect,
    // the reference's 08003 applies again, except for SQL_ODBC_VER, which the
    // reference exempts from the open-connection rule in every state.
    let connected = dbc.is_connected();
    let host_owned = info::is_host_owned(info_type);
    let never_connected = !dbc.has_ever_connected();
    let available = connected || (host_owned && (never_connected || info_type == SQL_ODBC_VER));
    if !available {
        dbc.diags()
            .set(SqlState::ConnectionNotOpen, 0, "Connection not open");
        return SQL_ERROR;
    }
    if info::would_request(&dbc, info_type)
        && crate::odbc::async_exec::connection_has_async_in_flight(&dbc)
    {
        dbc.diags().set(
            SqlState::FunctionSequenceError,
            0,
            "Function sequence error: an asynchronous operation is in flight",
        );
        return SQL_ERROR;
    }

    match info::get_info(&dbc, info_type) {
        Ok(InfoValue::Text(text)) => {
            // `BufferLength` applies only to character output with a real
            // value pointer; the reference ignores it for numeric output and
            // for a null `InfoValuePtr`. The wide form additionally requires
            // an even byte length for its UTF-16LE buffer.
            let effective_length = if info_value.is_null() {
                0
            } else {
                buffer_length
            };
            // SAFETY: the caller guarantees `info_value` is writable for
            // `effective_length` bytes (or null) and `string_length` is a
            // writable SQLSMALLINT (or null).
            let return_code = unsafe {
                E::write(
                    info_value.cast::<E::Unit>(),
                    SQLINTEGER::from(effective_length),
                    &text,
                    string_length,
                )
            };
            if return_code == SQL_ERROR {
                dbc.diags().invalid_length();
                return SQL_ERROR;
            }
            if return_code == SQL_SUCCESS_WITH_INFO {
                dbc.diags().truncated();
            }
            return_code
        }
        Ok(value) => {
            // SAFETY: numeric output ignores `BufferLength`; the caller
            // guarantees the C width the InfoType names is writable (or
            // `info_value` is null).
            unsafe { write_number(info_value, &value, string_length) }
        }
        Err(error) => info::post_info_error(&dbc, error),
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
    value: &InfoValue,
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
                unsafe { destination.cast::<SQLUSMALLINT>().write_unaligned(*value) };
            }
            InfoValue::Integer(value) => {
                // SAFETY: as above.
                unsafe { destination.cast::<SQLUINTEGER>().write_unaligned(*value) };
            }
            InfoValue::Size(value) => {
                // SAFETY: as above.
                unsafe { destination.cast::<SQLULEN>().write_unaligned(*value) };
            }
            InfoValue::Text(_) => {}
        }
    }
    SQL_SUCCESS
}

#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn SQLGetFunctions(
    connection_handle: SQLHDBC,
    function_id: SQLUSMALLINT,
    supported_ptr: *mut SQLUSMALLINT,
) -> SQLRETURN {
    super::trace::traced_handle(
        "SQLGetFunctions",
        SQL_HANDLE_DBC,
        connection_handle,
        || {
            guard_with_handle(SQL_HANDLE_DBC, connection_handle, || {
                let Ok(DbcCtx { dbc, .. }) = DbcCtx::resolve(connection_handle) else {
                    return SQL_INVALID_HANDLE;
                };
                dbc.diags().clear();

                // The reference reports a sequence error before the connection is
                // opened; the host enforces it for direct-FFI callers, which the
                // Driver Manager screens in the capture.
                if !dbc.is_connected() {
                    dbc.diags().set(
                        SqlState::FunctionSequenceError,
                        0,
                        "Function sequence error",
                    );
                    return SQL_ERROR;
                }

                // A null output pointer is undefined by the reference; guard it and
                // write nothing, as the other output pointers are guarded.
                if supported_ptr.is_null() {
                    return SQL_SUCCESS;
                }

                // The sidecar's capability and `unimplemented_functions`
                // advertisements ride the handshake; a missing, host-only, or
                // idle-closed environment yields the default capabilities, which
                // withhold `supports_browse_connect` (so `SQLBrowseConnect` is
                // reported `SQL_FALSE`) and list nothing unimplemented.
                let capabilities = dbc.capabilities();

                match function_id {
                    SQL_API_ALL_FUNCTIONS => {
                        for index in 0..SQL_API_ALL_FUNCTIONS_SIZE {
                            let value = functions::all_functions_entry(
                                index as SQLUSMALLINT,
                                &capabilities,
                            );
                            // SAFETY: the caller supplies a 100-element SQLUSMALLINT
                            // array for this selector; unaligned writes tolerate an
                            // application buffer that is not naturally aligned.
                            unsafe { supported_ptr.add(index).write_unaligned(value) };
                        }
                        SQL_SUCCESS
                    }
                    SQL_API_ODBC3_ALL_FUNCTIONS => {
                        for word in 0..SQL_API_ODBC3_ALL_FUNCTIONS_SIZE {
                            let value = functions::odbc3_all_functions_word(word, &capabilities);
                            // SAFETY: the caller supplies a 250-word SQLUSMALLINT
                            // array for this selector; unaligned writes tolerate an
                            // application buffer that is not naturally aligned.
                            unsafe { supported_ptr.add(word).write_unaligned(value) };
                        }
                        SQL_SUCCESS
                    }
                    id if functions::is_defined(id) => {
                        let value = functions::individual(id, &capabilities);
                        // SAFETY: the caller supplies one writable SQLUSMALLINT for
                        // an individual selector.
                        unsafe { supported_ptr.write_unaligned(value) };
                        SQL_SUCCESS
                    }
                    _ => {
                        dbc.diags().set(
                            SqlState::FunctionTypeOutOfRange,
                            0,
                            "Function type out of range",
                        );
                        SQL_ERROR
                    }
                }
            })
        },
        move || {
            format!(
                "function_id={function_id} supported_ptr={}",
                super::trace::pointer(supported_ptr)
            )
        },
    )
}

/// The observing `SQLDisconnect` path for a connection in manual-commit mode
/// (ADR 0036): a successful `SQL_AUTOCOMMIT_OFF` means the sidecar is
/// transaction-capable, so send `disconnect` on the connection-scoped request
/// path and let an incomplete transaction's `25000` keep the connection open.
fn disconnect_observing(
    dbc: &Arc<Connection>,
    env: &Arc<Environment>,
    session: &Arc<Session>,
    teardown: impl Fn(),
) -> SQLRETURN {
    match env.request_with_connection(
        dbc,
        |connection_id| request::Body::Disconnect(DisconnectRequest { connection_id }),
        dbc.attributes().connection_timeout(),
    ) {
        Ok(response::Body::Operation(operation)) => {
            if operation_succeeded(&operation) {
                teardown();
                SQL_SUCCESS
            } else if !operation.success && operation.sql_state == "25000" {
                let message = if operation.error_message.is_empty() {
                    "Invalid transaction state: the transaction remains active"
                } else {
                    operation.error_message.as_str()
                };
                dbc.diags().set_reply(
                    &operation.diagnostics,
                    DiagRecord::new(SqlState::InvalidTransactionState, 0, message),
                    SQL_ERROR,
                );
                SQL_ERROR
            } else {
                teardown();
                dbc.diags().set_warning(
                    SqlState::DisconnectError,
                    0,
                    "An error occurred during the disconnect, but the disconnect succeeded",
                );
                SQL_SUCCESS_WITH_INFO
            }
        }
        Ok(_) => {
            teardown();
            dbc.diags().set_warning(
                SqlState::DisconnectError,
                0,
                "An error occurred during the disconnect, but the disconnect succeeded: unexpected reply",
            );
            SQL_SUCCESS_WITH_INFO
        }
        Err(error @ IpcError::Timeout { .. }) => finish_dbc(
            dbc.diags(),
            env,
            dbc,
            Err(request_failure(
                error,
                SqlState::ConnectionTimeoutExpired,
                SqlState::CommunicationLinkFailure,
                " during disconnect",
            )),
        ),
        Err(error) => {
            if !error.transport_applied_fate() {
                env.shutdown_on(session);
            }
            teardown();
            dbc.diags().set_warning(
                SqlState::DisconnectError,
                0,
                format!(
                    "An error occurred during the disconnect, but the disconnect succeeded: {error}"
                ),
            );
            SQL_SUCCESS_WITH_INFO
        }
    }
}

#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn SQLDisconnect(connection_handle: SQLHDBC) -> SQLRETURN {
    super::trace::traced_handle(
        "SQLDisconnect",
        SQL_HANDLE_DBC,
        connection_handle,
        || {
            guard_with_handle(SQL_HANDLE_DBC, connection_handle, || {
                with_dbc(connection_handle, |cx| {
                    let DbcCtx { dbc_id, dbc } = cx;
                    dbc.diags().clear();

                    if dbc.browse_active() {
                        terminate_browse_binding(&dbc);
                        return SQL_SUCCESS;
                    }

                    if !dbc.is_connected() {
                        dbc.diags()
                            .set(SqlState::ConnectionNotOpen, 0, "Connection not open");
                        return SQL_ERROR;
                    }

                    if has_pending_need_data(&dbc) {
                        dbc.diags().set(
                            SqlState::FunctionSequenceError,
                            0,
                            "Function sequence error: a statement is in SQL_NEED_DATA",
                        );
                        return SQL_ERROR;
                    }

                    let env = dbc.env().clone();

                    let session = env.session_for_dbc(&dbc);
                    // Tear the connection down locally; the sidecar notice is
                    // notification-only and never decides the host state.
                    let teardown = || {
                        if dbc.take_connected() {
                            env.connection_disconnected_on(&session);
                        }
                        dbc.clear_refresh_context();
                        dbc.clear_dbms_cache();
                        dbc.clear_pending_statement_frees();
                        dbc.attributes().reset_autocommit();
                        handles::free_statements(handles::DbcId::from(dbc_id));
                        handles::free_descriptors(handles::DbcId::from(dbc_id));
                    };

                    // A connection in manual-commit mode observes the reply so
                    // an incomplete transaction's `25000` keeps the connection
                    // open (ADR 0036). Only a transaction-capable sidecar
                    // accepts `SQL_AUTOCOMMIT_OFF`, so the mirror is enough.
                    let observing = dbc.attributes().autocommit() != AutocommitMirror::On;
                    if observing {
                        return disconnect_observing(&dbc, &env, &session, teardown);
                    }

                    match env.notify(
                        "disconnect",
                        &dbc,
                        |connection_id| {
                            request::Body::Disconnect(DisconnectRequest { connection_id })
                        },
                        dbc.attributes().connection_timeout(),
                    ) {
                        NotifyOutcome::Sent | NotifyOutcome::Deferred => {
                            teardown();
                            SQL_SUCCESS
                        }
                        NotifyOutcome::Failed(error @ IpcError::Timeout { .. }) => {
                            // The reference's HYT01 row: the connection is still active.
                            // Keep the DBC connected and its children for a retry.
                            finish_dbc(
                                dbc.diags(),
                                &env,
                                &dbc,
                                Err(request_failure(
                                    error,
                                    SqlState::ConnectionTimeoutExpired,
                                    SqlState::CommunicationLinkFailure,
                                    " during disconnect",
                                )),
                            )
                        }
                        NotifyOutcome::Failed(error) => {
                            // The reference's `01002` row: an error occurred during the
                            // disconnect, but the disconnect succeeded locally. The
                            // sidecar's own SQLSTATE is superseded by the warning.
                            if !error.transport_applied_fate() {
                                env.shutdown_on(&session);
                            }
                            teardown();
                            dbc.diags().set_warning(
                                SqlState::DisconnectError,
                                0,
                                format!("An error occurred during the disconnect, but the disconnect succeeded: {error}"),
                            );
                            SQL_SUCCESS_WITH_INFO
                        }
                    }
                })
            })
        },
        String::new,
    )
}

/// Commit or roll back all active operations on a connection or environment.
///
/// The host consults the sidecar's `SQL_TXN_CAPABLE` (ADR 0036): with
/// autocommit ON or `SQL_TC_NONE` the call is a host-local no-op; with manual
/// commit and a transaction-capable sidecar (1-4) the commit or rollback is
/// forwarded. The validation order is pinned by the test spec: handle
/// resolution, `HandleType`, token kind, `CompletionType`, connection state.
#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn SQLEndTran(
    handle_type: SQLSMALLINT,
    handle: SQLHANDLE,
    completion_type: SQLSMALLINT,
) -> SQLRETURN {
    super::trace::traced_handle(
        "SQLEndTran",
        handle_type,
        handle,
        // SAFETY: the handle is an opaque registry token and is never
        // dereferenced; the completion type is a value.
        || {
            guard_with_handle(handle_type, handle, || {
                let Some(id) = handles::from_handle(handle) else {
                    return SQL_INVALID_HANDLE;
                };
                if !handles::is_live(id) {
                    return SQL_INVALID_HANDLE;
                }

                match handle_type {
                    SQL_HANDLE_ENV => match EnvCtx::resolve(handle) {
                        Ok(cx) => cx.env.end_tran(completion_type),
                        Err(code) => code,
                    },
                    SQL_HANDLE_DBC => match DbcCtx::resolve(handle) {
                        Ok(cx) => cx.dbc.end_tran(completion_type),
                        Err(code) => code,
                    },
                    _ => {
                        let message = format!("Invalid handle type {handle_type}");
                        if let Ok(cx) = EnvCtx::resolve(handle) {
                            cx.env
                                .diags()
                                .set(SqlState::InvalidAttributeIdentifier, 0, message);
                            return SQL_ERROR;
                        }
                        if let Ok(cx) = DbcCtx::resolve(handle) {
                            cx.dbc
                                .diags()
                                .set(SqlState::InvalidAttributeIdentifier, 0, message);
                            return SQL_ERROR;
                        }
                        if let Ok(cx) = StmtCtx::resolve(handle) {
                            cx.stmt
                                .diags()
                                .set(SqlState::InvalidAttributeIdentifier, 0, message);
                            return SQL_ERROR;
                        }
                        if let Ok(cx) = DescCtx::resolve(handle) {
                            cx.desc
                                .diags()
                                .set(SqlState::InvalidAttributeIdentifier, 0, message);
                            return SQL_ERROR;
                        }
                        SQL_INVALID_HANDLE
                    }
                }
            })
        },
        move || format!("handle_type={handle_type} completion_type={completion_type}"),
    )
}

// -------------------------------------------------------------------------
// ODBC 2.x compatibility wrappers
// -------------------------------------------------------------------------

#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn SQLAllocConnect(
    environment_handle: SQLHENV,
    connection_handle: *mut SQLHDBC,
) -> SQLRETURN {
    super::trace::traced_handle(
        "SQLAllocConnect",
        SQL_HANDLE_ENV,
        environment_handle,
        // SAFETY: the application guarantees a null or writable
        // `connection_handle` pointer, and the environment handle is only used
        // as an opaque token.
        || {
            guard_with_handle(SQL_HANDLE_ENV, environment_handle, || unsafe {
                // SAFETY: the application guarantees a null or writable
                // `connection_handle` pointer, and the environment handle is
                // only used as an opaque token.
                super::allocation::alloc_handle_impl(
                    SQL_HANDLE_DBC,
                    environment_handle,
                    connection_handle,
                )
            })
        },
        move || {
            format!(
                "connection_handle={}",
                super::trace::pointer(connection_handle)
            )
        },
    )
}

#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn SQLFreeConnect(connection_handle: SQLHDBC) -> SQLRETURN {
    super::trace::traced_handle(
        "SQLFreeConnect",
        SQL_HANDLE_DBC,
        connection_handle,
        // SAFETY: the handle is only used as an opaque token and never
        // dereferenced.
        || {
            guard_with_handle_allow_poisoned(SQL_HANDLE_DBC, connection_handle, || {
                super::allocation::free_handle_impl(SQL_HANDLE_DBC, connection_handle)
            })
        },
        String::new,
    )
}

/// Whether a `DriverCompletion` value is one of the four ODBC 3.x values.
fn driver_completion_is_valid(driver_completion: SQLUSMALLINT) -> bool {
    matches!(
        driver_completion,
        SQL_DRIVER_NOPROMPT
            | SQL_DRIVER_COMPLETE
            | SQL_DRIVER_PROMPT
            | SQL_DRIVER_COMPLETE_REQUIRED
    )
}

// -------------------------------------------------------------------------
// Connection attributes
// -------------------------------------------------------------------------

/// Whether any live statement on the connection has an open cursor.
fn has_pending_result_set(dbc: &Connection) -> bool {
    let statements: Vec<std::sync::Weak<handles::Statement>> =
        handles::lock(dbc.statements()).values().cloned().collect();
    statements.into_iter().any(|weak| {
        weak.upgrade()
            .is_some_and(|stmt| handles::is_live(stmt.handle().get()) && stmt.has_open_cursor())
    })
}

/// Whether any live statement on the connection is in `SQL_NEED_DATA`.
fn has_pending_need_data(dbc: &Connection) -> bool {
    dbc.has_pending_need_data()
}

/// The connection-attribute sequence gate: a statement on the connection in
/// `SQL_NEED_DATA`, or with a streamed output parameter available, is `HY010`
/// before any request or state change.
fn connection_attr_phase_gate(dbc: &Connection) -> Option<SQLRETURN> {
    if has_pending_need_data(dbc) {
        dbc.diags().set(
            SqlState::FunctionSequenceError,
            0,
            "Function sequence error: a statement is in SQL_NEED_DATA",
        );
        return Some(SQL_ERROR);
    }
    if dbc.has_pending_streamed_phase() {
        dbc.diags().set(
            SqlState::FunctionSequenceError,
            0,
            "Function sequence error: a statement has a streamed output parameter available",
        );
        return Some(SQL_ERROR);
    }
    None
}

/// `SQLSetConnectAttr`: forward one connection attribute to the sidecar.
///
/// A live connection handle accepts the forwarded attributes before or after
/// `SQLConnect`; the reference's `08003` applies to attributes whose behavior
/// needs an open connection, and none of the recorded ones do.
#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn SQLSetConnectAttr(
    connection_handle: SQLHDBC,
    attribute: SQLINTEGER,
    value_pointer: SQLPOINTER,
    string_length: SQLINTEGER,
) -> SQLRETURN {
    super::trace::traced_handle(
        "SQLSetConnectAttr",
        SQL_HANDLE_DBC,
        connection_handle,
        || {
            guard_with_handle(SQL_HANDLE_DBC, connection_handle, || {
                // SAFETY: the caller guarantees the pointer/length pair is valid.
                unsafe {
                    set_connect_attr::<Ansi>(
                        connection_handle,
                        attribute,
                        value_pointer,
                        string_length,
                    )
                }
            })
        },
        move || super::trace::set_connect_attr_args(attribute, value_pointer, string_length, false),
    )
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
#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn SQLSetConnectAttrW(
    connection_handle: SQLHDBC,
    attribute: SQLINTEGER,
    value_pointer: SQLPOINTER,
    string_length: SQLINTEGER,
) -> SQLRETURN {
    super::trace::traced_handle(
        "SQLSetConnectAttrW",
        SQL_HANDLE_DBC,
        connection_handle,
        || {
            guard_with_handle(SQL_HANDLE_DBC, connection_handle, || {
                // SAFETY: the caller guarantees the wide pointer/length pair is valid.
                unsafe {
                    set_connect_attr::<Wide>(
                        connection_handle,
                        attribute,
                        value_pointer,
                        string_length,
                    )
                }
            })
        },
        move || super::trace::set_connect_attr_args(attribute, value_pointer, string_length, true),
    )
}

/// Whether the connection's effective session has a sidecar, so the
/// `SQL_TXN_CAPABLE` gate on `SQL_ATTR_AUTOCOMMIT` applies (ADR 0036). A
/// host-only environment has no session, so the existing no-transport mapping
/// applies.
fn has_sidecar_session(dbc: &Connection) -> bool {
    dbc.effective_session()
        .is_some_and(|session| session.has_sidecar())
}

/// Answer `SQL_ATTR_AUTOCOMMIT` locally under the sidecar's `SQL_TXN_CAPABLE`
/// gate (ADR 0036). Returns `Some(return_code)` when the call was answered
/// without a `set_attribute` frame, or `None` when the value must be forwarded
/// (a transaction-capable sidecar after connect).
fn gate_autocommit(dbc: &Connection, value: isize) -> Option<SQLRETURN> {
    if value != SQL_AUTOCOMMIT_ON && value != SQL_AUTOCOMMIT_OFF {
        dbc.diags().set(
            SqlState::InvalidAttributeValue,
            0,
            format!("Invalid attribute value: SQL_ATTR_AUTOCOMMIT does not accept {value}"),
        );
        return Some(SQL_ERROR);
    }
    if !dbc.is_connected() {
        // The value is replayed after a successful connect, once the sidecar's
        // `SQL_TXN_CAPABLE` decides whether manual commit exists.
        dbc.record_pre_connect_attribute(
            SQL_ATTR_AUTOCOMMIT,
            set_attribute_request::Value::Integer(value as u64),
        );
        return Some(SQL_SUCCESS);
    }
    match info::txn_capable_value(dbc) {
        Ok(SQL_TC_NONE) => {
            dbc.attributes().record_autocommit(SQL_AUTOCOMMIT_ON);
            if value == SQL_AUTOCOMMIT_OFF {
                dbc.diags().set_warning(
                    SqlState::OptionValueChanged,
                    0,
                    "Option value changed: the sidecar does not support transactions; autocommit remains ON",
                );
                return Some(SQL_SUCCESS_WITH_INFO);
            }
            Some(SQL_SUCCESS)
        }
        Ok(_) => None,
        Err(error) => Some(info::post_info_error(dbc, error)),
    }
}

/// Shared body of `SQLSetConnectAttr` / `SQLSetConnectAttrW`.
///
/// The host keeps only the ABI gates its own machinery needs: the need-data
/// `HY010` while a statement on the connection is in `SQL_NEED_DATA`, the
/// pending result `24000` for the catalog, the post-connect `HY011` for the
/// packet size, and the read-only `HY092` for `SQL_ATTR_CONNECTION_DEAD`. Every other
/// identifier is forwarded to the sidecar by its raw value (ADR 0012 decision
/// 3); only the catalog's application pointer is read, and its value travels
/// as `text` or the `null` oneof.
///
/// # Safety
///
/// For `SQL_ATTR_CURRENT_CATALOG`, `value_pointer` must be null or point at
/// `string_length` readable units (wide) or bytes (ANSI), or at a
/// NUL-terminated string when the length is `SQL_NTS`.
/// Answer the connection attributes the host owns without sending a request.
fn set_host_owned_connect_attr(
    dbc: &handles::Connection,
    attribute: SQLINTEGER,
    value_pointer: SQLPOINTER,
) -> Option<SQLRETURN> {
    match attribute {
        // `SQL_ATTR_ASYNC_ENABLE` is host-owned at connection scope: OFF/ON
        // only, no sidecar frame, valid before connect and after disconnect.
        SQL_ATTR_ASYNC_ENABLE => {
            let value = value_pointer as usize as isize;
            if value != SQL_ASYNC_ENABLE_OFF && value != SQL_ASYNC_ENABLE_ON {
                dbc.diags().set(
                    SqlState::InvalidAttributeValue,
                    0,
                    format!(
                        "Invalid attribute value: SQL_ATTR_ASYNC_ENABLE does not accept {value}"
                    ),
                );
                return Some(SQL_ERROR);
            }
            dbc.attributes().set_async_enable(value);
            Some(SQL_SUCCESS)
        }
        // `SQL_ATTR_MAX_LENGTH` is a statement attribute only; at connection
        // scope it is an unknown forwarded identifier.
        SQL_ATTR_MAX_LENGTH => {
            dbc.diags().set(
                SqlState::InvalidAttributeIdentifier,
                0,
                "Invalid attribute/option identifier: SQL_ATTR_MAX_LENGTH is a statement attribute",
            );
            Some(SQL_ERROR)
        }
        // `SQL_ATTR_CONNECTION_DEAD` is read-only and answered by the host.
        SQL_ATTR_CONNECTION_DEAD => {
            dbc.diags().set(
                SqlState::InvalidAttributeIdentifier,
                0,
                "Invalid attribute/option identifier: the attribute is read-only",
            );
            Some(SQL_ERROR)
        }
        _ => None,
    }
}

unsafe fn set_connect_attr<E: OdbcText>(
    connection_handle: SQLHDBC,
    attribute: SQLINTEGER,
    value_pointer: SQLPOINTER,
    string_length: SQLINTEGER,
) -> SQLRETURN {
    let Ok(DbcCtx { dbc, .. }) = DbcCtx::resolve(connection_handle) else {
        return SQL_INVALID_HANDLE;
    };
    dbc.diags().clear();

    // A statement on the connection in `SQL_NEED_DATA`, or with a streamed
    // output parameter available, gates every connection-attribute set
    // (`HY010`) before any request or state change.
    if let Some(return_code) = connection_attr_phase_gate(&dbc) {
        return return_code;
    }

    // The reference forbids changing the catalog while a result set is
    // pending (`24000`), and packet size is a pre-connect attribute
    // (`HY011` once connected). Both run before the value check and send no
    // frame.
    if attribute == SQL_ATTR_CURRENT_CATALOG && has_pending_result_set(&dbc) {
        dbc.diags().set(
            SqlState::InvalidCursorState,
            0,
            "Invalid cursor state: a result set is pending",
        );
        return SQL_ERROR;
    }
    if attribute == SQL_ATTR_PACKET_SIZE && dbc.is_connected() {
        dbc.diags().set(
            SqlState::AttributeCannotBeSetNow,
            0,
            "Attribute cannot be set now: the connection is open",
        );
        return SQL_ERROR;
    }
    if let Some(return_code) = set_host_owned_connect_attr(&dbc, attribute, value_pointer) {
        return return_code;
    }
    // `SQL_ATTR_AUTOCOMMIT` is gated by the sidecar's `SQL_TXN_CAPABLE`
    // (ADR 0036): a sidecar without transactions keeps autocommit ON with
    // `01S02` on an OFF request, while a transaction-capable sidecar receives
    // the raw value (or a recorded value replays after connect).
    if attribute == SQL_ATTR_AUTOCOMMIT
        && has_sidecar_session(&dbc)
        && let Some(return_code) = gate_autocommit(&dbc, value_pointer as usize as isize)
    {
        return return_code;
    }

    let value = if attribute == SQL_ATTR_CURRENT_CATALOG {
        if value_pointer.is_null() {
            set_attribute_request::Value::Null(true)
        } else {
            if E::WIDE {
                if string_length < 0 && string_length != SQL_NTS as SQLINTEGER {
                    dbc.diags().invalid_length();
                    return SQL_ERROR;
                }
                if string_length >= 0 && string_length % 2 != 0 {
                    // Reference gap: an odd byte count is not a whole UTF-16
                    // unit.
                    dbc.diags().invalid_length();
                    return SQL_ERROR;
                }
            }
            // SAFETY: the caller guarantees the pointer/length pair is valid.
            let read = unsafe { E::read_value(value_pointer, string_length) };
            match read {
                Ok(text) => {
                    crate::trace::note_text("value", &text);
                    set_attribute_request::Value::Text(text)
                }
                Err(error) => {
                    match error {
                        DriverError::InvalidUtf16 => dbc.diags().invalid_character_value(),
                        error => {
                            dbc.diags().set(
                                SqlState::InvalidStringOrBufferLength,
                                0,
                                format!("Invalid current catalog value: {error}"),
                            );
                        }
                    }
                    return SQL_ERROR;
                }
            }
        }
    } else {
        set_attribute_request::Value::Integer(value_pointer as usize as u64)
    };

    let env = dbc.env().clone();
    let recorded_value = value.clone();
    match request_attribute(
        &env,
        &dbc,
        |connection_id| {
            request::Body::SetAttribute(SetAttributeRequest {
                scope: AttributeScope::Connection as i32,
                connection_id,
                statement_id: 0,
                attribute,
                value: Some(value),
            })
        },
        dbc.attributes().connection_timeout(),
    ) {
        Ok(reply) => {
            let return_code = map_reply(dbc.diags(), &reply);
            if matches!(return_code, SQL_SUCCESS | SQL_SUCCESS_WITH_INFO) {
                // Only a successful forwarded set changes the deadline mirror
                // and the autocommit mirror.
                dbc.attributes()
                    .record_timeout(attribute, value_pointer as isize);
                if attribute == SQL_ATTR_AUTOCOMMIT {
                    dbc.attributes()
                        .record_autocommit(value_pointer as usize as isize);
                }
                if !dbc.is_connected() {
                    dbc.record_pre_connect_attribute(attribute, recorded_value);
                }
            }
            return_code
        }
        Err(error) => {
            if attribute == SQL_ATTR_AUTOCOMMIT {
                dbc.attributes().record_autocommit_unknown();
            }
            let finish = |result| finish_dbc(dbc.diags(), &env, &dbc, result);
            finish(Err(error))
        }
    }
}

/// `SQLGetConnectAttr`: read one connection attribute from the sidecar.
#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn SQLGetConnectAttr(
    connection_handle: SQLHDBC,
    attribute: SQLINTEGER,
    value_pointer: SQLPOINTER,
    buffer_length: SQLINTEGER,
    string_length_pointer: *mut SQLINTEGER,
) -> SQLRETURN {
    super::trace::traced_handle(
        "SQLGetConnectAttr",
        SQL_HANDLE_DBC,
        connection_handle,
        || {
            guard_with_handle(SQL_HANDLE_DBC, connection_handle, || {
                // SAFETY: the caller guarantees the output buffers.
                unsafe {
                    get_connect_attr::<Ansi>(
                        connection_handle,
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
                super::trace::pointer(value_pointer),
                super::trace::pointer(string_length_pointer)
            )
        },
    )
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
#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn SQLGetConnectAttrW(
    connection_handle: SQLHDBC,
    attribute: SQLINTEGER,
    value_pointer: SQLPOINTER,
    buffer_length: SQLINTEGER,
    string_length_pointer: *mut SQLINTEGER,
) -> SQLRETURN {
    super::trace::traced_handle(
        "SQLGetConnectAttrW",
        SQL_HANDLE_DBC,
        connection_handle,
        || {
            guard_with_handle(SQL_HANDLE_DBC, connection_handle, || {
                // SAFETY: the caller guarantees the output buffers.
                unsafe {
                    get_connect_attr::<Wide>(
                        connection_handle,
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
                super::trace::pointer(value_pointer),
                super::trace::pointer(string_length_pointer)
            )
        },
    )
}

/// Shared body of `SQLGetConnectAttr` / `SQLGetConnectAttrW`.
///
/// `SQL_ATTR_CONNECTION_DEAD` is answered by the host from the connection
/// state. Every other identifier is forwarded to the sidecar, which owns the
/// per-connection store and readback; `NO_DATA` (an unset catalog) is returned
/// before any buffer check. Integer output keeps [`value_width`]'s ANSI
/// widths, and the catalog uses the byte-counted wide output rule.
///
/// # Safety
///
/// `value_pointer` must be null or writable for the attribute's output width
/// (`buffer_length` bytes for a character attribute), and
/// `string_length_pointer` must be null or writable.
unsafe fn get_connect_attr<E: OdbcText>(
    connection_handle: SQLHDBC,
    attribute: SQLINTEGER,
    value_pointer: SQLPOINTER,
    buffer_length: SQLINTEGER,
    string_length_pointer: *mut SQLINTEGER,
) -> SQLRETURN {
    let Ok(DbcCtx { dbc, .. }) = DbcCtx::resolve(connection_handle) else {
        return SQL_INVALID_HANDLE;
    };
    dbc.diags().clear();

    let value = if attribute == SQL_ATTR_CONNECTION_DEAD {
        AttributeValue::Integer(if dbc.is_connected() {
            SQL_CD_FALSE
        } else {
            SQL_CD_TRUE
        })
    } else if attribute == SQL_ATTR_ASYNC_ENABLE {
        AttributeValue::Integer(dbc.attributes().async_enable())
    } else if attribute == SQL_ATTR_MAX_LENGTH {
        dbc.diags().set(
            SqlState::InvalidAttributeIdentifier,
            0,
            "Invalid attribute/option identifier: SQL_ATTR_MAX_LENGTH is a statement attribute",
        );
        return SQL_ERROR;
    } else {
        if crate::odbc::async_exec::connection_has_async_in_flight(&dbc) {
            dbc.diags().set(
                SqlState::FunctionSequenceError,
                0,
                "Function sequence error: an asynchronous operation is in flight",
            );
            return SQL_ERROR;
        }
        // `SQL_ATTR_AUTOCOMMIT` is answered from `SQL_TXN_CAPABLE` (ADR 0036):
        // autocommit is ON before connect and whenever the sidecar reports
        // `SQL_TC_NONE`; a transaction-capable sidecar is asked for the value.
        let autocommit = if attribute == SQL_ATTR_AUTOCOMMIT && has_sidecar_session(&dbc) {
            if !dbc.is_connected() {
                Some(SQL_AUTOCOMMIT_ON)
            } else {
                match info::txn_capable_value(&dbc) {
                    Ok(SQL_TC_NONE) => Some(SQL_AUTOCOMMIT_ON),
                    Ok(_) => None,
                    Err(error) => return info::post_info_error(&dbc, error),
                }
            }
        } else {
            None
        };
        if let Some(value) = autocommit {
            AttributeValue::Integer(value)
        } else {
            let env = dbc.env().clone();
            let reply = match request_attribute(
                &env,
                &dbc,
                |connection_id| {
                    request::Body::GetAttribute(GetAttributeRequest {
                        scope: AttributeScope::Connection as i32,
                        connection_id,
                        statement_id: 0,
                        attribute,
                    })
                },
                dbc.attributes().connection_timeout(),
            ) {
                Ok(reply) => reply,
                Err(error) => return finish_dbc(dbc.diags(), &env, &dbc, Err(error)),
            };
            match map_reply(dbc.diags(), &reply) {
                SQL_SUCCESS | SQL_SUCCESS_WITH_INFO => match reply.value {
                    Some(attribute_response::Value::Integer(value)) => {
                        AttributeValue::Integer(value as isize)
                    }
                    Some(attribute_response::Value::Text(text)) => AttributeValue::Text(text),
                    Some(attribute_response::Value::Null(_)) | None => {
                        dbc.diags().set(
                            SqlState::GeneralError,
                            0,
                            "The sidecar returned no attribute value",
                        );
                        return SQL_ERROR;
                    }
                },
                SQL_NO_DATA => return finish_dbc(dbc.diags(), &env, &dbc, Ok(SqlOk::NoData)),
                code => return code,
            }
        }
    };
    // SAFETY: forwarded from the caller.
    unsafe {
        write_attribute_output::<E>(
            dbc.diags(),
            attribute,
            value,
            value_pointer,
            buffer_length,
            string_length_pointer,
        )
    }
}

/// Whether `SQLNativeSql` returns raw text for this connection.
///
/// Read from the environment's current capability without reopening an
/// idle-closed channel: an idle-closed or host-only environment reports false
/// and returns normalized text.
fn native_sql_mode(dbc: &Connection) -> Mode {
    if dbc.supports_raw_sql() {
        Mode::Raw
    } else {
        Mode::Normalized
    }
}

/// `SQLNativeSql`: return the SQL text the host would put on the wire.
///
/// The validated `CP_ACP` bytes are decoded strictly, normalized, and
/// re-encoded to the active code page for the output buffer (ADR 0017 §7).
/// Invalid `CP_ACP` input is `SQL_ERROR`/`22018` and writes neither
/// `OutStatementText` nor `TextLength2Ptr`. Validation order: the handle
/// (`SQL_INVALID_HANDLE`), the open connection (`08003`), then the arguments
/// (null input `HY009`, negative `TextLength1` other than `SQL_NTS` `HY090`,
/// negative `BufferLength` only when `OutStatementText` is non-null `HY090`).
///
/// `SQL_NTS` uses the NUL-terminated length and an explicit non-negative
/// `TextLength1` selects exactly that prefix. A null `OutStatementText` writes
/// no text and succeeds. Otherwise at most `BufferLength - 1` bytes plus a NUL
/// are copied; `TextLength2Ptr` always receives the untruncated byte length of
/// the returned text, and a buffer too small for the text plus its terminator
/// warns `01004`.
#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn SQLNativeSql(
    connection_handle: SQLHDBC,
    in_statement_text: *mut SQLCHAR,
    text_length_1: SQLINTEGER,
    out_statement_text: *mut SQLCHAR,
    buffer_length: SQLINTEGER,
    text_length_2: *mut SQLINTEGER,
) -> SQLRETURN {
    super::trace::traced_handle(
        "SQLNativeSql",
        SQL_HANDLE_DBC,
        connection_handle,
        || {
            guard_with_handle(SQL_HANDLE_DBC, connection_handle, || {
                let Ok(DbcCtx { dbc, .. }) = DbcCtx::resolve(connection_handle) else {
                    return SQL_INVALID_HANDLE;
                };
                dbc.diags().clear();

                if !dbc.is_connected() {
                    dbc.diags()
                        .set(SqlState::ConnectionNotOpen, 0, "Connection not open");
                    return SQL_ERROR;
                }

                if in_statement_text.is_null() {
                    dbc.diags().set(
                        SqlState::InvalidUseOfNullPointer,
                        0,
                        "Invalid use of null pointer",
                    );
                    return SQL_ERROR;
                }
                if text_length_1 < 0 && text_length_1 != SQL_NTS as SQLINTEGER {
                    dbc.diags().invalid_length();
                    return SQL_ERROR;
                }
                if !out_statement_text.is_null() && buffer_length < 0 {
                    dbc.diags().invalid_length();
                    return SQL_ERROR;
                }

                // SAFETY: the caller guarantees the input pointer/length pair is
                // readable.
                let text = match unsafe { read_bytes(in_statement_text, text_length_1) } {
                    Ok(bytes) => bytes,
                    Err(_) => {
                        dbc.diags().invalid_length();
                        return SQL_ERROR;
                    }
                };
                crate::trace::note_text("in_statement_text", &crate::platform::decode_ansi(&text));
                // Return the text the host would put on the wire: the normalized ANSI
                // form of the application's CP_ACP bytes, or the raw text when the
                // sidecar opted out (ADR 0017 §2, §7, ADR 0022 §4). Invalid input is
                // `22018` in both modes and writes neither output nor length.
                let mode = native_sql_mode(&dbc);
                let text = match dbc.normalizer().normalize_ansi(&text, mode) {
                    Some(text) => text,
                    None => {
                        dbc.diags().set(
                            SqlState::InvalidCharacterValueForCast,
                            0,
                            "Invalid character value for cast specification",
                        );
                        return SQL_ERROR;
                    }
                };
                let text = encode_ansi(&text);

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
                    dbc.diags().truncated_warning();
                    SQL_SUCCESS_WITH_INFO
                } else {
                    SQL_SUCCESS
                }
            })
        },
        move || {
            format!(
                "in_statement_text={} out_statement_text={} buffer_length={buffer_length} text_length_2={}",
                super::trace::ansi_arg(in_statement_text, text_length_1, "in_statement_text"),
                super::trace::pointer(out_statement_text),
                super::trace::pointer(text_length_2)
            )
        },
    )
}

/// `SQLNativeSqlW`: return the SQL text the host would put on the wire,
/// counting `SQLWCHAR` (16-bit) units.
///
/// The validated units are normalized to ANSI (ADR 0017 §7) without
/// round-tripping through UTF-8, so a lone surrogate survives end to end.
/// `TextLength1` and `BufferLength` are unit counts; `TextLength2Ptr` is
/// the untruncated unit count of the returned text. Validation order: the
/// handle (a null, freed, or never-issued DBC token is `SQL_INVALID_HANDLE`
/// through the shared `DbcCtx::resolve` gate, matching the ANSI form; the
/// Windows Driver Manager crashes on the wide stale-handle path, a DM-owned
/// defect), the open connection (`08003`), then the
/// arguments (null input `HY009`, negative `TextLength1` other than `SQL_NTS`
/// `HY090`, negative `BufferLength` only when `OutStatementText` is non-null
/// `HY090`).
///
/// `SQL_NTS` uses the NUL-terminated length and an explicit non-negative
/// `TextLength1` selects exactly that unit prefix. A null `OutStatementText`
/// writes no text and succeeds. Otherwise at most `BufferLength - 1` units plus
/// a NUL terminator are copied; the copy follows the captured unit boundary even
/// when it splits a surrogate pair. A buffer whose untruncated length is at
/// least `BufferLength` (including 0) warns `01004`.
#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn SQLNativeSqlW(
    connection_handle: SQLHDBC,
    in_statement_text: *mut SQLWCHAR,
    text_length_1: SQLINTEGER,
    out_statement_text: *mut SQLWCHAR,
    buffer_length: SQLINTEGER,
    text_length_2: *mut SQLINTEGER,
) -> SQLRETURN {
    super::trace::traced_handle(
        "SQLNativeSqlW",
        SQL_HANDLE_DBC,
        connection_handle,
        || {
            guard_with_handle(SQL_HANDLE_DBC, connection_handle, || {
                let Ok(DbcCtx { dbc, .. }) = DbcCtx::resolve(connection_handle) else {
                    return SQL_INVALID_HANDLE;
                };
                dbc.diags().clear();

                if !dbc.is_connected() {
                    dbc.diags()
                        .set(SqlState::ConnectionNotOpen, 0, "Connection not open");
                    return SQL_ERROR;
                }

                if in_statement_text.is_null() {
                    dbc.diags().set(
                        SqlState::InvalidUseOfNullPointer,
                        0,
                        "Invalid use of null pointer",
                    );
                    return SQL_ERROR;
                }
                if text_length_1 < 0 && text_length_1 != SQL_NTS as SQLINTEGER {
                    dbc.diags().invalid_length();
                    return SQL_ERROR;
                }
                if !out_statement_text.is_null() && buffer_length < 0 {
                    dbc.diags().invalid_length();
                    return SQL_ERROR;
                }

                // SAFETY: the caller guarantees the input pointer/length pair is
                // readable. The units are kept as supplied so a lone surrogate is
                // preserved, matching the captured unit-boundary behavior.
                let units = match unsafe { read_wide_units(in_statement_text, text_length_1) } {
                    Ok(units) => units,
                    Err(_) => {
                        dbc.diags().invalid_length();
                        return SQL_ERROR;
                    }
                };
                crate::trace::note_text("in_statement_text", &String::from_utf16_lossy(&units));
                // Return the units the host would put on the wire: the normalized ANSI
                // form of the application's units, or the raw units when the sidecar
                // opted out (ADR 0017 §2, §7, ADR 0022 §4). Normalization preserves
                // lone surrogates in both modes.
                let mode = native_sql_mode(&dbc);
                let units = dbc.normalizer().normalize_units(&units, mode);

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
                    dbc.diags().truncated_warning();
                    SQL_SUCCESS_WITH_INFO
                } else {
                    SQL_SUCCESS
                }
            })
        },
        move || {
            format!(
                "in_statement_text={} out_statement_text={} buffer_length={buffer_length} text_length_2={}",
                super::trace::wide_arg(in_statement_text, text_length_1, "in_statement_text"),
                super::trace::pointer(out_statement_text),
                super::trace::pointer(text_length_2)
            )
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;
    use std::ffi::OsString;

    use crate::config::test_support::TestDriverKey;
    use crate::odbc::ffi::allocation::{SQLAllocHandle, SQLFreeHandle};
    use crate::odbc::ffi::diagnostics::SQLGetDiagRec;
    use crate::odbc::handles::EnvReady;
    use crate::odbc::handles::WireConnId;
    use crate::setup_engine::registry::{ODBCINI_ROOT_ENV, OdbcIni, Scope};
    use crate::sidecar::SidecarConnector;
    use crate::sidecar::test_support::{FakeSidecarClient, FakeSidecarConnector};
    use crate::transport::GrpcClientPlan;
    use flex_odbc_proto::{AttributeResponse, HelloResponse, OperationResponse, OperationStatus};

    #[test]
    fn sql_get_info_no_environment_reports_08s01() {
        let env = handles::alloc_env();
        let dbc_id = handles::alloc_dbc(env, WireConnId::new(0)).expect("dbc");
        let dbc = handles::get_dbc(dbc_id).expect("dbc");
        assert_eq!(
            info::post_info_error(&dbc, info::InfoError::NoEnvironment),
            SQL_ERROR
        );
        let record = dbc.diags().records()[0].clone();
        assert_eq!(record.state_str(), "08S01");
        assert_eq!(record.message, "The environment is not available");

        let mut state = [0u8; 6];
        let mut native: SQLINTEGER = -1;
        let mut text = [0u8; 128];
        let mut length: SQLSMALLINT = -1;
        // SAFETY: each buffer is sized for the call and the handle is live.
        let rc = unsafe {
            SQLGetDiagRec(
                SQL_HANDLE_DBC,
                handles::to_handle(dbc_id.get()),
                1,
                state.as_mut_ptr(),
                &mut native,
                text.as_mut_ptr(),
                text.len() as SQLSMALLINT,
                &mut length,
            )
        };
        assert_eq!(rc, SQL_SUCCESS);
        assert_eq!(&state, b"08S01\0");
        assert_eq!(
            &text[..length as usize],
            b"[Flex Connect][flex-odbc]The environment is not available"
        );

        assert_eq!(
            handles::free(SQL_HANDLE_DBC, handles::to_handle(dbc_id.get())),
            SQL_SUCCESS
        );
        assert_eq!(
            handles::free(SQL_HANDLE_ENV, handles::to_handle(env.get())),
            SQL_SUCCESS
        );
    }

    /// Sets, clears, or restores one process-global environment variable.
    struct EnvGuard {
        name: &'static str,
        previous: Option<OsString>,
    }

    impl EnvGuard {
        fn set(name: &'static str, value: impl AsRef<std::ffi::OsStr>) -> Self {
            let previous = std::env::var_os(name);
            // SAFETY: the SDK tests run with --test-threads=1.
            unsafe { std::env::set_var(name, value) };
            Self { name, previous }
        }
    }

    impl Drop for EnvGuard {
        fn drop(&mut self) {
            // SAFETY: as above.
            unsafe {
                match self.previous.take() {
                    Some(value) => std::env::set_var(self.name, value),
                    None => std::env::remove_var(self.name),
                }
            }
        }
    }

    fn ansi(text: &str) -> Vec<u8> {
        let mut bytes = text.as_bytes().to_vec();
        bytes.push(0);
        bytes
    }

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn wide_lone_surrogate() -> Vec<u16> {
        vec![0xD800, b'a' as u16, 0]
    }

    /// An environment whose configuration discovery failed, plus a host-only
    /// DBC. `unusable` chooses `IM001` (an unusable endpoint) over `IM002` (a
    /// missing driver key).
    fn config_failed_dbc(unusable: bool) -> (TestDriverKey, SQLHANDLE, SQLHANDLE) {
        let key = if unusable {
            TestDriverKey::unusable()
        } else {
            TestDriverKey::empty()
        };

        let mut env: SQLHANDLE = std::ptr::null_mut();
        // SAFETY: `env` is writable and the input handle is null.
        assert_eq!(
            unsafe { SQLAllocHandle(SQL_HANDLE_ENV, SQL_NULL_HANDLE, &mut env) },
            SQL_SUCCESS
        );
        let mut dbc: SQLHANDLE = std::ptr::null_mut();
        // SAFETY: `dbc` is writable and `env` is live.
        assert_eq!(
            unsafe { SQLAllocHandle(SQL_HANDLE_DBC, env, &mut dbc) },
            SQL_SUCCESS
        );
        (key, env, dbc)
    }

    fn dbc_object(handle: SQLHANDLE) -> std::sync::Arc<Connection> {
        let id = handles::from_handle(handle).expect("handle");
        handles::get_dbc(handles::DbcId::from(id)).expect("dbc")
    }

    fn free_pair(env: SQLHANDLE, dbc: SQLHANDLE) {
        // SAFETY: both handles are live.
        assert_eq!(unsafe { SQLFreeHandle(SQL_HANDLE_DBC, dbc) }, SQL_SUCCESS);
        assert_eq!(unsafe { SQLFreeHandle(SQL_HANDLE_ENV, env) }, SQL_SUCCESS);
    }

    #[test]
    fn connect_config_failed_dbc_returns_im002() {
        let (_temp, env, dbc) = config_failed_dbc(false);
        let mut server = ansi("mock");
        let mut user = ansi("user");
        let mut auth = ansi("secret");
        // SAFETY: the arguments are valid NUL-terminated buffers and the
        // handle is live.
        assert_eq!(
            unsafe {
                SQLConnect(
                    dbc,
                    server.as_mut_ptr(),
                    SQL_NTS,
                    user.as_mut_ptr(),
                    SQL_NTS,
                    auth.as_mut_ptr(),
                    SQL_NTS,
                )
            },
            SQL_ERROR
        );
        let connection = dbc_object(dbc);
        let records = connection.diags().records();
        assert_eq!(records.len(), 1);
        assert_eq!(records[0].state_str(), "IM002");
        assert_eq!(records[0].native_error, 0);
        assert!(records[0].message.contains("flex-odbc"));
        assert!(!connection.is_connected());
        free_pair(env, dbc);
    }

    #[test]
    fn connect_config_failed_dbc_returns_im001() {
        let (_temp, env, dbc) = config_failed_dbc(true);
        let mut server = ansi("mock");
        // SAFETY: valid NUL-terminated buffer and live handle.
        assert_eq!(
            unsafe {
                SQLConnect(
                    dbc,
                    server.as_mut_ptr(),
                    SQL_NTS,
                    std::ptr::null_mut(),
                    0,
                    std::ptr::null_mut(),
                    0,
                )
            },
            SQL_ERROR
        );
        let connection = dbc_object(dbc);
        let records = connection.diags().records();
        assert_eq!(records[0].state_str(), "IM001");
        assert!(
            records[0].message.contains("transport.endpoint"),
            "{}",
            records[0].message
        );
        assert!(!connection.is_connected());
        free_pair(env, dbc);
    }

    #[test]
    fn connectw_config_failed_dbc_returns_im002() {
        let (_temp, env, dbc) = config_failed_dbc(false);
        let mut server = wide("mock");
        // SAFETY: valid UTF-16 buffer and live handle.
        assert_eq!(
            unsafe {
                SQLConnectW(
                    dbc,
                    server.as_mut_ptr(),
                    SQL_NTS,
                    std::ptr::null_mut(),
                    0,
                    std::ptr::null_mut(),
                    0,
                )
            },
            SQL_ERROR
        );
        let connection = dbc_object(dbc);
        assert_eq!(connection.diags().records()[0].state_str(), "IM002");
        assert!(!connection.is_connected());
        free_pair(env, dbc);
    }

    #[test]
    fn connectw_lone_surrogate_is_22018() {
        let (_temp, env, dbc) = config_failed_dbc(false);
        let mut server = wide_lone_surrogate();
        // SAFETY: valid buffer and live handle.
        assert_eq!(
            unsafe {
                SQLConnectW(
                    dbc,
                    server.as_mut_ptr(),
                    SQL_NTS,
                    std::ptr::null_mut(),
                    0,
                    std::ptr::null_mut(),
                    0,
                )
            },
            SQL_ERROR
        );
        let connection = dbc_object(dbc);
        assert_eq!(connection.diags().records()[0].state_str(), "22018");
        assert!(!connection.is_connected());
        free_pair(env, dbc);
    }

    #[test]
    fn driver_connectw_lone_surrogate_is_22018() {
        let (_temp, env, dbc) = config_failed_dbc(false);
        let mut input = wide_lone_surrogate();
        // SAFETY: valid input buffer and live handle; output is null.
        assert_eq!(
            unsafe {
                SQLDriverConnectW(
                    dbc,
                    std::ptr::null_mut(),
                    input.as_mut_ptr(),
                    SQL_NTS,
                    std::ptr::null_mut(),
                    0,
                    std::ptr::null_mut(),
                    0,
                )
            },
            SQL_ERROR
        );
        let connection = dbc_object(dbc);
        assert_eq!(connection.diags().records()[0].state_str(), "22018");
        assert!(!connection.is_connected());
        free_pair(env, dbc);
    }

    #[test]
    fn browse_connectw_lone_surrogate_is_22018() {
        let (_temp, env, dbc) = config_failed_dbc(false);
        let mut input = wide_lone_surrogate();
        // SAFETY: valid input buffer and live handle; output is null.
        assert_eq!(
            unsafe {
                SQLBrowseConnectW(
                    dbc,
                    input.as_mut_ptr(),
                    SQL_NTS,
                    std::ptr::null_mut(),
                    0,
                    std::ptr::null_mut(),
                )
            },
            SQL_ERROR
        );
        let connection = dbc_object(dbc);
        assert_eq!(connection.diags().records()[0].state_str(), "22018");
        assert!(!connection.is_connected());
        free_pair(env, dbc);
    }

    #[test]
    fn set_connect_attrw_catalog_lone_surrogate_is_22018() {
        let (_temp, env, dbc) = config_failed_dbc(false);
        let mut value = wide_lone_surrogate();
        // SAFETY: the wide buffer is NUL-terminated; the handle is live.
        assert_eq!(
            unsafe {
                SQLSetConnectAttrW(
                    dbc,
                    SQL_ATTR_CURRENT_CATALOG,
                    value.as_mut_ptr().cast(),
                    SQL_NTS as SQLINTEGER,
                )
            },
            SQL_ERROR
        );
        let connection = dbc_object(dbc);
        assert_eq!(connection.diags().records()[0].state_str(), "22018");
        free_pair(env, dbc);
    }

    #[test]
    fn driver_connect_config_failed_dbc_returns_im002() {
        let (_temp, env, dbc) = config_failed_dbc(false);
        let mut input = ansi("DSN=mock;");
        // SAFETY: valid input buffer and live handle; output is null.
        assert_eq!(
            unsafe {
                SQLDriverConnect(
                    dbc,
                    std::ptr::null_mut(),
                    input.as_mut_ptr(),
                    SQL_NTS,
                    std::ptr::null_mut(),
                    0,
                    std::ptr::null_mut(),
                    0,
                )
            },
            SQL_ERROR
        );
        let connection = dbc_object(dbc);
        assert_eq!(connection.diags().records()[0].state_str(), "IM002");
        assert!(!connection.is_connected());
        free_pair(env, dbc);
    }

    #[test]
    fn driver_connectw_config_failed_dbc_returns_im001() {
        let (_temp, env, dbc) = config_failed_dbc(true);
        let mut input = wide("DSN=mock;");
        // SAFETY: valid input buffer and live handle; output is null.
        assert_eq!(
            unsafe {
                SQLDriverConnectW(
                    dbc,
                    std::ptr::null_mut(),
                    input.as_mut_ptr(),
                    SQL_NTS,
                    std::ptr::null_mut(),
                    0,
                    std::ptr::null_mut(),
                    0,
                )
            },
            SQL_ERROR
        );
        let connection = dbc_object(dbc);
        assert_eq!(connection.diags().records()[0].state_str(), "IM001");
        assert!(!connection.is_connected());
        free_pair(env, dbc);
    }

    #[test]
    fn connect_empty_server_on_config_failed_dbc_returns_stored_state() {
        let (_temp, env, dbc) = config_failed_dbc(true);
        // SAFETY: null arguments are empty strings and the handle is live.
        assert_eq!(
            unsafe {
                SQLConnect(
                    dbc,
                    std::ptr::null_mut(),
                    0,
                    std::ptr::null_mut(),
                    0,
                    std::ptr::null_mut(),
                    0,
                )
            },
            SQL_ERROR
        );
        assert_eq!(dbc_object(dbc).diags().records()[0].state_str(), "IM001");
        free_pair(env, dbc);
    }

    #[test]
    fn driver_connect_empty_string_on_config_failed_dbc_is_im002() {
        let (_temp, env, dbc) = config_failed_dbc(false);
        // SAFETY: the null input is an empty string and the handle is live.
        assert_eq!(
            unsafe {
                SQLDriverConnect(
                    dbc,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    0,
                    std::ptr::null_mut(),
                    0,
                    std::ptr::null_mut(),
                    0,
                )
            },
            SQL_ERROR
        );
        assert_eq!(dbc_object(dbc).diags().records()[0].state_str(), "IM002");
        free_pair(env, dbc);
    }

    #[test]
    fn driver_connect_argument_error_precedes_config_failure() {
        let (_temp, env, dbc) = config_failed_dbc(true);
        let mut input = ansi("DSN=mock;");
        // SAFETY: the buffer is readable; only the length is invalid.
        assert_eq!(
            unsafe {
                SQLDriverConnect(
                    dbc,
                    std::ptr::null_mut(),
                    input.as_mut_ptr(),
                    -2,
                    std::ptr::null_mut(),
                    0,
                    std::ptr::null_mut(),
                    0,
                )
            },
            SQL_ERROR
        );
        assert_eq!(dbc_object(dbc).diags().records()[0].state_str(), "HY090");
        free_pair(env, dbc);
    }

    #[test]
    fn config_failed_dbc_has_no_record_before_connect() {
        let (_temp, env, dbc) = config_failed_dbc(false);
        let mut state = [0u8; 6];
        // SAFETY: the buffers are sized and the handle is live.
        assert_eq!(
            unsafe {
                SQLGetDiagRec(
                    SQL_HANDLE_DBC,
                    dbc,
                    1,
                    state.as_mut_ptr(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    0,
                    std::ptr::null_mut(),
                )
            },
            SQL_NO_DATA
        );
        free_pair(env, dbc);
    }

    #[test]
    fn repeated_connect_on_config_failed_dbc_is_idempotent() {
        let (_temp, env, dbc) = config_failed_dbc(false);
        let mut input = ansi("DSN=mock;");
        for _ in 0..2 {
            // SAFETY: valid buffer and live handle; output is null.
            assert_eq!(
                unsafe {
                    SQLDriverConnect(
                        dbc,
                        std::ptr::null_mut(),
                        input.as_mut_ptr(),
                        SQL_NTS,
                        std::ptr::null_mut(),
                        0,
                        std::ptr::null_mut(),
                        0,
                    )
                },
                SQL_ERROR
            );
            let records = dbc_object(dbc).diags().records();
            assert_eq!(records.len(), 1);
            assert_eq!(records[0].state_str(), "IM002");
            assert!(records[0].message.contains("flex-odbc"));
        }
        assert!(!dbc_object(dbc).is_connected());
        free_pair(env, dbc);
    }

    #[test]
    fn config_failure_precedes_dsn_resolution() {
        let root = format!(
            r"SOFTWARE\FlexOdbcTests\connect-config-{}",
            std::process::id()
        );
        let _ini_guard = EnvGuard::set(ODBCINI_ROOT_ENV, &root);
        let ini = OdbcIni::from_env();
        ini.write_dsn(Scope::User, "seeded", "flex-odbc", &BTreeMap::new())
            .expect("write DSN");

        let (_temp, env, dbc) = config_failed_dbc(false);
        let mut input = ansi("DSN=seeded;");
        // SAFETY: valid buffer and live handle; output is null.
        assert_eq!(
            unsafe {
                SQLDriverConnect(
                    dbc,
                    std::ptr::null_mut(),
                    input.as_mut_ptr(),
                    SQL_NTS,
                    std::ptr::null_mut(),
                    0,
                    std::ptr::null_mut(),
                    0,
                )
            },
            SQL_ERROR
        );
        let connection = dbc_object(dbc);
        assert_eq!(connection.diags().records()[0].state_str(), "IM002");
        assert!(!connection.is_connected());
        let env_object = connection.env();
        assert!(!env_object.has_sidecar());

        crate::platform::registry::delete(crate::platform::registry::Root::CurrentUser, &root)
            .unwrap_or(());
        free_pair(env, dbc);
    }

    // --- SQLEndTran forwarding: autocommit gate, mirror, disconnect (ADR 0036) ---

    fn plan() -> GrpcClientPlan {
        GrpcClientPlan {
            uri_host: "127.0.0.1".to_owned(),
            port: 443,
            server_name: "localhost".to_owned(),
            loopback: true,
            cert_pem: None,
            key_pem: None,
            token: None,
            token_property: None,
            idle_timeout: None,
            pin: None,
            launch: None,
        }
    }

    fn fake_connected_dbc(
        txn_capable: SQLUSMALLINT,
    ) -> (
        std::sync::Arc<Connection>,
        std::sync::Arc<FakeSidecarClient>,
        handles::EnvId,
        handles::DbcId,
    ) {
        let client = std::sync::Arc::new(FakeSidecarClient::new());
        client.push_reply(response::Body::Hello(HelloResponse {
            version: crate::ipc::PROTOCOL_VERSION,
            supports_txn_capable: true,
            ..Default::default()
        }));
        client.push_reply(response::Body::Operation(OperationResponse {
            success: true,
            ..Default::default()
        }));
        let connector: std::sync::Arc<dyn SidecarConnector> =
            std::sync::Arc::new(FakeSidecarConnector::new(client.clone()));
        let env_id = handles::alloc_env_with_connector(connector);
        let env = handles::env_object(env_id).expect("env");
        assert_eq!(
            env.establish_with_plan(plan()).expect("establish"),
            EnvReady::Connected
        );
        let dbc_id = handles::alloc_dbc(env_id, WireConnId::new(1)).expect("dbc");
        let dbc = handles::get_dbc(dbc_id).expect("dbc");
        dbc.cache_txn_capable(txn_capable);
        dbc.mark_connected();
        (dbc, client, env_id, dbc_id)
    }

    fn set_attr(handle: SQLHANDLE, attribute: SQLINTEGER, value: usize) -> SQLRETURN {
        // SAFETY: integer attributes ignore the pointer's pointee; the handle is live.
        unsafe { SQLSetConnectAttr(handle, attribute, value as SQLPOINTER, 0) }
    }

    fn get_attr(handle: SQLHANDLE, attribute: SQLINTEGER) -> (SQLRETURN, SQLUINTEGER) {
        let mut value: SQLUINTEGER = 0;
        // SAFETY: `value` is a writable SQLUINTEGER and the handle is live.
        let rc = unsafe {
            SQLGetConnectAttr(
                handle,
                attribute,
                (&mut value as *mut SQLUINTEGER).cast::<std::ffi::c_void>(),
                0,
                std::ptr::null_mut(),
            )
        };
        (rc, value)
    }

    fn attribute_ok() -> response::Body {
        response::Body::Attribute(AttributeResponse {
            success: true,
            ..Default::default()
        })
    }

    fn attribute_rejected(sql_state: &str) -> response::Body {
        response::Body::Attribute(AttributeResponse {
            success: false,
            status: OperationStatus::Error as i32,
            sql_state: sql_state.to_owned(),
            error_message: "attribute rejected".to_owned(),
            ..Default::default()
        })
    }

    fn operation_reply(success: bool, sql_state: &str, message: &str) -> response::Body {
        response::Body::Operation(OperationResponse {
            success,
            status: if success {
                OperationStatus::Success as i32
            } else {
                OperationStatus::Error as i32
            },
            sql_state: sql_state.to_owned(),
            error_message: message.to_owned(),
            ..Default::default()
        })
    }

    #[test]
    fn autocommit_with_txn_capable_none_is_host_local_and_keeps_on() {
        let (dbc, client, env_id, dbc_id) = fake_connected_dbc(SQL_TC_NONE);
        let handle = handles::to_handle(dbc_id.get());
        assert_eq!(
            set_attr(handle, SQL_ATTR_AUTOCOMMIT, SQL_AUTOCOMMIT_OFF as usize),
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(dbc.diags().records()[0].state_str(), "01S02");
        assert_eq!(dbc.attributes().autocommit(), AutocommitMirror::On);
        assert_eq!(
            set_attr(handle, SQL_ATTR_AUTOCOMMIT, SQL_AUTOCOMMIT_ON as usize),
            SQL_SUCCESS
        );
        assert_eq!(dbc.attributes().autocommit(), AutocommitMirror::On);
        let (rc, value) = get_attr(handle, SQL_ATTR_AUTOCOMMIT);
        assert_eq!(rc, SQL_SUCCESS);
        assert_eq!(value, 1);
        assert!(
            client.requests().iter().all(|(_, body)| !matches!(
                body,
                request::Body::SetAttribute(_) | request::Body::GetAttribute(_)
            )),
            "the local gate sends no attribute request"
        );

        // An out-of-set value is HY024 host-local.
        assert_eq!(set_attr(handle, SQL_ATTR_AUTOCOMMIT, 2), SQL_ERROR);
        assert_eq!(dbc.diags().records()[0].state_str(), "HY024");

        // Pre-connect on the same session: recorded without a frame, getter ON.
        let pre_id = handles::alloc_dbc(env_id, WireConnId::new(2)).expect("dbc");
        let pre = handles::get_dbc(pre_id).expect("dbc");
        let pre_handle = handles::to_handle(pre_id.get());
        assert_eq!(
            set_attr(pre_handle, SQL_ATTR_AUTOCOMMIT, SQL_AUTOCOMMIT_OFF as usize),
            SQL_SUCCESS
        );
        assert_eq!(pre.attributes().autocommit(), AutocommitMirror::On);
        assert_eq!(
            pre.pre_connect_attributes(),
            vec![(
                SQL_ATTR_AUTOCOMMIT,
                flex_odbc_proto::set_attribute_request::Value::Integer(0)
            )]
        );
        let (rc, value) = get_attr(pre_handle, SQL_ATTR_AUTOCOMMIT);
        assert_eq!(rc, SQL_SUCCESS);
        assert_eq!(value, 1);
        assert!(client.requests().iter().all(|(_, body)| !matches!(
            body,
            request::Body::SetAttribute(_) | request::Body::GetAttribute(_)
        )));
    }

    #[test]
    fn autocommit_txn_capable_query_failure_is_mapped_without_attribute_frames() {
        let (dbc, client, _env_id, dbc_id) = fake_connected_dbc(SQL_TC_DML);
        let handle = handles::to_handle(dbc_id.get());
        dbc.clear_dbms_cache();
        client.push_reply(response::Body::GetInfo(flex_odbc_proto::GetInfoResponse {
            success: false,
            sql_state: "42000".to_owned(),
            error_message: "query refused".to_owned(),
            ..Default::default()
        }));
        assert_eq!(
            set_attr(handle, SQL_ATTR_AUTOCOMMIT, SQL_AUTOCOMMIT_OFF as usize),
            SQL_ERROR
        );
        assert_eq!(dbc.diags().records()[0].state_str(), "42000");
        assert_eq!(dbc.attributes().autocommit(), AutocommitMirror::On);

        client.push_failure(IpcError::Timeout { deadline_ms: 1 });
        let (rc, _value) = get_attr(handle, SQL_ATTR_AUTOCOMMIT);
        assert_eq!(rc, SQL_ERROR);
        assert_eq!(dbc.diags().records()[0].state_str(), "HYT01");
        assert!(
            client.requests().iter().all(|(_, body)| !matches!(
                body,
                request::Body::SetAttribute(_) | request::Body::GetAttribute(_)
            )),
            "a failed SQL_TXN_CAPABLE query forwards no attribute"
        );
    }

    #[test]
    fn autocommit_off_on_a_host_only_config_failed_dbc_keeps_08s01() {
        let (_temp, env, dbc) = config_failed_dbc(false);
        assert_eq!(
            set_attr(dbc, SQL_ATTR_AUTOCOMMIT, SQL_AUTOCOMMIT_OFF as usize),
            SQL_ERROR
        );
        let connection = dbc_object(dbc);
        assert_eq!(connection.diags().records()[0].state_str(), "08S01");
        // The no-transport failure is an outcome-unknown transport failure.
        assert_eq!(
            connection.attributes().autocommit(),
            AutocommitMirror::Unknown
        );
        free_pair(env, dbc);
    }

    #[test]
    fn autocommit_mirror_follows_successful_sets_and_ignores_rejections() {
        let (dbc, client, _env_id, dbc_id) = fake_connected_dbc(SQL_TC_DML);
        let handle = handles::to_handle(dbc_id.get());
        client.push_reply(attribute_ok());
        assert_eq!(
            set_attr(handle, SQL_ATTR_AUTOCOMMIT, SQL_AUTOCOMMIT_OFF as usize),
            SQL_SUCCESS
        );
        assert_eq!(dbc.attributes().autocommit(), AutocommitMirror::Off);

        client.push_reply(attribute_ok());
        assert_eq!(
            set_attr(handle, SQL_ATTR_AUTOCOMMIT, SQL_AUTOCOMMIT_ON as usize),
            SQL_SUCCESS
        );
        assert_eq!(dbc.attributes().autocommit(), AutocommitMirror::On);

        client.push_reply(attribute_ok());
        assert_eq!(
            set_attr(handle, SQL_ATTR_AUTOCOMMIT, SQL_AUTOCOMMIT_OFF as usize),
            SQL_SUCCESS
        );
        assert_eq!(dbc.attributes().autocommit(), AutocommitMirror::Off);

        // A non-success reply leaves the known state unchanged.
        client.push_reply(attribute_rejected("HY024"));
        assert_eq!(
            set_attr(handle, SQL_ATTR_AUTOCOMMIT, SQL_AUTOCOMMIT_ON as usize),
            SQL_ERROR
        );
        assert_eq!(dbc.diags().records()[0].state_str(), "HY024");
        assert_eq!(dbc.attributes().autocommit(), AutocommitMirror::Off);
    }

    #[test]
    fn autocommit_mirror_becomes_unknown_on_outcome_unknown_failures() {
        // Timeout.
        let (dbc, client, _env_id, dbc_id) = fake_connected_dbc(SQL_TC_DML);
        let handle = handles::to_handle(dbc_id.get());
        client.push_reply(attribute_ok());
        assert_eq!(
            set_attr(handle, SQL_ATTR_AUTOCOMMIT, SQL_AUTOCOMMIT_OFF as usize),
            SQL_SUCCESS
        );
        client.push_failure(IpcError::Timeout { deadline_ms: 1 });
        assert_eq!(
            set_attr(handle, SQL_ATTR_AUTOCOMMIT, SQL_AUTOCOMMIT_ON as usize),
            SQL_ERROR
        );
        assert_eq!(dbc.diags().records()[0].state_str(), "HYT01");
        assert_eq!(dbc.attributes().autocommit(), AutocommitMirror::Unknown);

        // Cancel.
        let (dbc, client, _env_id, dbc_id) = fake_connected_dbc(SQL_TC_DML);
        let handle = handles::to_handle(dbc_id.get());
        client.push_reply(attribute_ok());
        assert_eq!(
            set_attr(handle, SQL_ATTR_AUTOCOMMIT, SQL_AUTOCOMMIT_OFF as usize),
            SQL_SUCCESS
        );
        client.push_failure(IpcError::Cancelled);
        assert_eq!(
            set_attr(handle, SQL_ATTR_AUTOCOMMIT, SQL_AUTOCOMMIT_ON as usize),
            SQL_ERROR
        );
        assert_eq!(dbc.diags().records()[0].state_str(), "HY008");
        assert_eq!(dbc.attributes().autocommit(), AutocommitMirror::Unknown);

        // Transport failure.
        let (dbc, client, _env_id, dbc_id) = fake_connected_dbc(SQL_TC_DML);
        let handle = handles::to_handle(dbc_id.get());
        client.push_reply(attribute_ok());
        assert_eq!(
            set_attr(handle, SQL_ATTR_AUTOCOMMIT, SQL_AUTOCOMMIT_OFF as usize),
            SQL_SUCCESS
        );
        client.push_failure(IpcError::Closed);
        assert_eq!(
            set_attr(handle, SQL_ATTR_AUTOCOMMIT, SQL_AUTOCOMMIT_ON as usize),
            SQL_ERROR
        );
        assert_eq!(dbc.diags().records()[0].state_str(), "08S01");
        assert_eq!(dbc.attributes().autocommit(), AutocommitMirror::Unknown);
        assert_eq!(client.shutdown_count(), 1);

        // Malformed/unexpected reply.
        let (dbc, client, _env_id, dbc_id) = fake_connected_dbc(SQL_TC_DML);
        let handle = handles::to_handle(dbc_id.get());
        client.push_reply(attribute_ok());
        assert_eq!(
            set_attr(handle, SQL_ATTR_AUTOCOMMIT, SQL_AUTOCOMMIT_OFF as usize),
            SQL_SUCCESS
        );
        client.push_reply(response::Body::Hello(HelloResponse::default()));
        assert_eq!(
            set_attr(handle, SQL_ATTR_AUTOCOMMIT, SQL_AUTOCOMMIT_ON as usize),
            SQL_ERROR
        );
        assert_eq!(dbc.diags().records()[0].state_str(), "HY000");
        assert_eq!(dbc.attributes().autocommit(), AutocommitMirror::Unknown);
    }

    #[test]
    fn autocommit_get_never_reads_the_mirror() {
        let (dbc, client, _env_id, dbc_id) = fake_connected_dbc(SQL_TC_DML);
        let handle = handles::to_handle(dbc_id.get());
        client.push_reply(attribute_ok());
        assert_eq!(
            set_attr(handle, SQL_ATTR_AUTOCOMMIT, SQL_AUTOCOMMIT_OFF as usize),
            SQL_SUCCESS
        );
        assert_eq!(dbc.attributes().autocommit(), AutocommitMirror::Off);

        // The sidecar reports ON even though the mirror is Off: the getter
        // forwards and reports the sidecar's value.
        client.push_reply(response::Body::Attribute(AttributeResponse {
            success: true,
            value: Some(attribute_response::Value::Integer(1)),
            ..Default::default()
        }));
        let (rc, value) = get_attr(handle, SQL_ATTR_AUTOCOMMIT);
        assert_eq!(rc, SQL_SUCCESS);
        assert_eq!(value, 1);
        assert!(
            client
                .requests()
                .iter()
                .any(|(_, body)| matches!(body, request::Body::GetAttribute(_)))
        );

        // With the mirror Unknown the getter still forwards.
        client.push_failure(IpcError::Timeout { deadline_ms: 1 });
        assert_eq!(
            set_attr(handle, SQL_ATTR_AUTOCOMMIT, SQL_AUTOCOMMIT_ON as usize),
            SQL_ERROR
        );
        assert_eq!(dbc.attributes().autocommit(), AutocommitMirror::Unknown);
        client.push_reply(response::Body::Attribute(AttributeResponse {
            success: true,
            value: Some(attribute_response::Value::Integer(0)),
            ..Default::default()
        }));
        let (rc, value) = get_attr(handle, SQL_ATTR_AUTOCOMMIT);
        assert_eq!(rc, SQL_SUCCESS);
        assert_eq!(value, 0);
    }

    #[test]
    fn disconnect_observing_path_25000_keeps_connection_and_mirror() {
        let (dbc, client, _env_id, dbc_id) = fake_connected_dbc(SQL_TC_DML);
        let handle = handles::to_handle(dbc_id.get());
        client.push_reply(attribute_ok());
        assert_eq!(
            set_attr(handle, SQL_ATTR_AUTOCOMMIT, SQL_AUTOCOMMIT_OFF as usize),
            SQL_SUCCESS
        );
        let stmt_id = handles::alloc_stmt(dbc_id).expect("stmt");

        client.push_reply(operation_reply(
            false,
            "25000",
            "An incomplete transaction is active",
        ));
        // SAFETY: the handle is live.
        assert_eq!(unsafe { SQLDisconnect(handle) }, SQL_ERROR);
        let records = dbc.diags().records();
        assert_eq!(records[0].state_str(), "25000");
        assert_eq!(records[0].message, "An incomplete transaction is active");
        assert!(dbc.is_connected());
        assert_eq!(dbc.attributes().autocommit(), AutocommitMirror::Off);
        assert!(handles::is_live(stmt_id.get()), "the statement stays live");

        // A later successful disconnect tears down and resets the mirror.
        client.push_reply(operation_reply(true, "", ""));
        // SAFETY: the handle is live.
        assert_eq!(unsafe { SQLDisconnect(handle) }, SQL_SUCCESS);
        assert!(!dbc.is_connected());
        assert_eq!(dbc.attributes().autocommit(), AutocommitMirror::On);
        assert!(
            !handles::is_live(stmt_id.get()),
            "the statement is freed on teardown"
        );
    }

    #[test]
    fn disconnect_observing_path_other_failure_is_01002_and_tears_down() {
        let (dbc, client, _env_id, dbc_id) = fake_connected_dbc(SQL_TC_DML);
        let handle = handles::to_handle(dbc_id.get());
        client.push_reply(attribute_ok());
        assert_eq!(
            set_attr(handle, SQL_ATTR_AUTOCOMMIT, SQL_AUTOCOMMIT_OFF as usize),
            SQL_SUCCESS
        );
        client.push_reply(operation_reply(false, "28000", "auth expired"));
        // SAFETY: the handle is live.
        assert_eq!(unsafe { SQLDisconnect(handle) }, SQL_SUCCESS_WITH_INFO);
        assert_eq!(dbc.diags().records()[0].state_str(), "01002");
        assert!(!dbc.is_connected());
        assert_eq!(dbc.attributes().autocommit(), AutocommitMirror::On);
    }

    #[test]
    fn disconnect_observing_path_transport_failure_is_01002_and_shuts_down() {
        let (dbc, client, _env_id, dbc_id) = fake_connected_dbc(SQL_TC_DML);
        let handle = handles::to_handle(dbc_id.get());
        client.push_reply(attribute_ok());
        assert_eq!(
            set_attr(handle, SQL_ATTR_AUTOCOMMIT, SQL_AUTOCOMMIT_OFF as usize),
            SQL_SUCCESS
        );
        client.push_failure(IpcError::Closed);
        // SAFETY: the handle is live.
        assert_eq!(unsafe { SQLDisconnect(handle) }, SQL_SUCCESS_WITH_INFO);
        assert_eq!(dbc.diags().records()[0].state_str(), "01002");
        assert!(!dbc.is_connected());
        assert_eq!(dbc.attributes().autocommit(), AutocommitMirror::On);
        assert_eq!(client.shutdown_count(), 1);
    }

    #[test]
    fn disconnect_observing_path_timeout_is_hyt01_and_keeps_connection() {
        let (dbc, client, _env_id, dbc_id) = fake_connected_dbc(SQL_TC_DML);
        let handle = handles::to_handle(dbc_id.get());
        client.push_reply(attribute_ok());
        assert_eq!(
            set_attr(handle, SQL_ATTR_AUTOCOMMIT, SQL_AUTOCOMMIT_OFF as usize),
            SQL_SUCCESS
        );
        client.push_failure(IpcError::Timeout { deadline_ms: 1 });
        // SAFETY: the handle is live.
        assert_eq!(unsafe { SQLDisconnect(handle) }, SQL_ERROR);
        assert_eq!(dbc.diags().records()[0].state_str(), "HYT01");
        assert!(dbc.is_connected());
        assert_eq!(dbc.attributes().autocommit(), AutocommitMirror::Off);
    }

    #[test]
    fn disconnect_notification_path_25000_is_01002() {
        let (dbc, client, _env_id, dbc_id) = fake_connected_dbc(SQL_TC_DML);
        let handle = handles::to_handle(dbc_id.get());
        // Mirror On: the notification-only path is taken.
        client.set_notify_outcome(NotifyOutcome::Failed(IpcError::Server {
            request_id: 1,
            code: "25000".to_owned(),
            message: "An incomplete transaction is active".to_owned(),
        }));
        // SAFETY: the handle is live.
        assert_eq!(unsafe { SQLDisconnect(handle) }, SQL_SUCCESS_WITH_INFO);
        assert_eq!(dbc.diags().records()[0].state_str(), "01002");
        assert!(!dbc.is_connected());
        assert_eq!(dbc.attributes().autocommit(), AutocommitMirror::On);
    }

    #[test]
    fn disconnect_with_unknown_mirror_takes_the_observing_path() {
        let (dbc, client, _env_id, dbc_id) = fake_connected_dbc(SQL_TC_DML);
        let handle = handles::to_handle(dbc_id.get());
        client.push_reply(attribute_ok());
        assert_eq!(
            set_attr(handle, SQL_ATTR_AUTOCOMMIT, SQL_AUTOCOMMIT_OFF as usize),
            SQL_SUCCESS
        );
        client.push_failure(IpcError::Timeout { deadline_ms: 1 });
        assert_eq!(
            set_attr(handle, SQL_ATTR_AUTOCOMMIT, SQL_AUTOCOMMIT_ON as usize),
            SQL_ERROR
        );
        assert_eq!(dbc.attributes().autocommit(), AutocommitMirror::Unknown);
        client.push_reply(operation_reply(true, "", ""));
        // SAFETY: the handle is live.
        assert_eq!(unsafe { SQLDisconnect(handle) }, SQL_SUCCESS);
        assert!(!dbc.is_connected());
        assert_eq!(dbc.attributes().autocommit(), AutocommitMirror::On);
        assert!(
            client
                .requests()
                .iter()
                .any(|(_, body)| matches!(body, request::Body::Disconnect(_)))
        );
    }

    #[test]
    fn release_and_free_reset_the_autocommit_mirror() {
        let (dbc, client, _env_id, dbc_id) = fake_connected_dbc(SQL_TC_DML);
        let handle = handles::to_handle(dbc_id.get());
        client.push_reply(attribute_ok());
        assert_eq!(
            set_attr(handle, SQL_ATTR_AUTOCOMMIT, SQL_AUTOCOMMIT_OFF as usize),
            SQL_SUCCESS
        );
        assert_eq!(dbc.attributes().autocommit(), AutocommitMirror::Off);
        // SAFETY: the handle is live.
        assert_eq!(
            unsafe { SQLFreeHandle(SQL_HANDLE_DBC, handle) },
            SQL_SUCCESS
        );
        assert_eq!(dbc.attributes().autocommit(), AutocommitMirror::On);
    }

    #[test]
    fn free_handle_dbc_with_live_statement_is_hy010_and_sends_no_release() {
        let (dbc, client, _env_id, dbc_id) = fake_connected_dbc(SQL_TC_DML);
        let stmt_id = handles::alloc_stmt(dbc_id).expect("stmt");
        let handle = handles::to_handle(dbc_id.get());
        let before = client.requests().len();
        // SAFETY: the DBC handle is live.
        assert_eq!(unsafe { SQLFreeHandle(SQL_HANDLE_DBC, handle) }, SQL_ERROR);
        let records = dbc.diags().records();
        assert_eq!(records.last().expect("diagnostic").state_str(), "HY010");
        assert!(handles::get_dbc(dbc_id).is_some(), "the DBC stays live");
        assert!(dbc.is_connected(), "the connection stays established");
        let requests = client.requests();
        assert_eq!(requests.len(), before, "nothing sent on the failed free");
        assert!(
            !requests.iter().any(|(_, body)| matches!(
                body,
                request::Body::Disconnect(_) | request::Body::FreeConnect(_)
            )),
            "no disconnect or free_connect request"
        );

        // SAFETY: the statement handle is live.
        assert_eq!(
            unsafe { SQLFreeHandle(SQL_HANDLE_STMT, handles::to_handle(stmt_id.get())) },
            SQL_SUCCESS
        );
        // SAFETY: the DBC handle is still live.
        assert_eq!(
            unsafe { SQLFreeHandle(SQL_HANDLE_DBC, handle) },
            SQL_SUCCESS
        );
    }
}
