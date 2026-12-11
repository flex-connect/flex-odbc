//! Connection entrypoints and their shared helpers.

use std::sync::atomic::Ordering;

use flex_odbc_proto::{
    AllocConnectRequest, AttributeScope, ConnectRequest, DisconnectRequest, FreeConnectRequest,
    GetAttributeRequest, OAuth2Provider, SetAttributeRequest, attribute_response, request,
    response, set_attribute_request,
};

use crate::odbc::attributes::AttributeValue;
use crate::odbc::auth;
use crate::odbc::handles::{self, Connection};
use crate::odbc::info::{self, InfoError, InfoValue};
use crate::odbc::*;
use crate::setup_engine::dsn::ConnectionString;

use super::common::{
    guard, guard_with_handle, handle_attribute_reply, handle_operation, handle_operation_ref,
    handle_request_failure, operation_succeeded, request_attribute, write_attribute_output,
};
use super::env::TEARDOWN_TIMEOUT;
use super::strings::{
    MAX_STRING_UNITS, quote_value, read_bytes, read_string, read_wide_string, write_output_string,
    write_wide_output_string, write_wide_output_string_bytes,
};

#[cfg(windows)]
use std::collections::BTreeMap;

#[cfg(windows)]
use crate::config::{DriverConfig, select_driver_identifier};
#[cfg(windows)]
use crate::setup_engine::dialog::{ConnectionTester, TestOutcome, TestRequest, Win32Dialog};
#[cfg(windows)]
use crate::setup_engine::dsn;
#[cfg(windows)]
use crate::setup_engine::engine::{
    EngineError, Mode, Outcome, RunOptions, SetupEngine, install_scripted_dialog,
    take_scripted_dialog,
};
#[cfg(windows)]
use crate::setup_engine::registry::{OdbcIni, Scope};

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
        let Some(_window) = dbc.begin_connect() else {
            dbc.diags.clear();
            dbc.diags.set("HY010", 0, "Function sequence error");
            return SQL_ERROR;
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

        if report_config_failure(&dbc) {
            return SQL_ERROR;
        }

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

        connect(&dbc, &connection_string, false).0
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
        let Some(_window) = dbc.begin_connect() else {
            dbc.diags.clear();
            dbc.diags.set("HY010", 0, "Function sequence error");
            return SQL_ERROR;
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

        if report_config_failure(&dbc) {
            return SQL_ERROR;
        }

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

        connect(&dbc, &connection_string, false).0
    })
}

#[unsafe(no_mangle)]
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
    guard_with_handle(SQL_HANDLE_DBC, connection_handle, || {
        let Some(dbc_id) = handles::from_handle(connection_handle) else {
            return SQL_INVALID_HANDLE;
        };
        let Some(dbc) = handles::get_dbc(dbc_id) else {
            return SQL_INVALID_HANDLE;
        };
        let Some(_window) = dbc.begin_connect() else {
            dbc.diags.clear();
            dbc.diags.set("HY010", 0, "Function sequence error");
            return SQL_ERROR;
        };
        dbc.diags.clear();

        if !driver_completion_is_valid(driver_completion) {
            dbc.diags.set("HY110", 0, "Invalid driver completion value");
            return SQL_ERROR;
        }
        if driver_completion != SQL_DRIVER_NOPROMPT && window_handle.is_null() {
            dbc.diags.set(
                "IM008",
                0,
                "Dialog failed: a prompting mode requires a window handle",
            );
            return SQL_ERROR;
        }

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

        let plan = match plan_connect(&dbc, &connection_string, driver_completion, window_handle) {
            Ok(plan) => plan,
            Err(return_code) => return return_code,
        };
        let allow_interactive = crate::oauth::interactive::interactive_allowed(driver_completion);

        let (return_code, completed) = match plan {
            ConnectPlan::Cancel => return SQL_NO_DATA,
            ConnectPlan::Raw => connect(&dbc, &connection_string, allow_interactive),
            ConnectPlan::Completed(completed) => {
                let return_code = connect_forwarded(&dbc, &completed, allow_interactive);
                (return_code, Some(completed))
            }
        };
        // A warning connect still echoes the connection string; only a failure
        // skips the output buffer.
        if return_code != SQL_SUCCESS && return_code != SQL_SUCCESS_WITH_INFO {
            return return_code;
        }
        let echo = auth::echo_connection_string(completed.as_deref().unwrap_or(&connection_string));

        // SAFETY: the caller owns the output buffer; null is tolerated.
        let write_return = unsafe {
            write_output_string(
                out_connection_string,
                string_length_2,
                &echo,
                string_length_2_ptr,
            )
        };
        if write_return == SQL_SUCCESS_WITH_INFO {
            dbc.diags.push("01004", 0, "String data, right truncated");
            return SQL_SUCCESS_WITH_INFO;
        }
        if write_return == SQL_ERROR {
            return SQL_ERROR;
        }
        return_code
    })
}

/// `SQLDriverConnectW`: the wide form of `SQLDriverConnect`.
///
/// The connection string arrives as UTF-16LE and is decoded to a Rust `String`
/// for the shared `connect` path; a resolved DSN or a completed prompt provides
/// the echo, re-encoded as UTF-16LE. Length arguments and `BufferLength` are
/// `SQLWCHAR` (16-bit unit) counts. The completion and window-handle rules are
/// identical to the ANSI entrypoint.
#[unsafe(no_mangle)]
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
    guard_with_handle(SQL_HANDLE_DBC, connection_handle, || {
        let Some(dbc_id) = handles::from_handle(connection_handle) else {
            return SQL_INVALID_HANDLE;
        };
        let Some(dbc) = handles::get_dbc(dbc_id) else {
            return SQL_INVALID_HANDLE;
        };
        let Some(_window) = dbc.begin_connect() else {
            dbc.diags.clear();
            dbc.diags.set("HY010", 0, "Function sequence error");
            return SQL_ERROR;
        };
        dbc.diags.clear();

        if !driver_completion_is_valid(driver_completion) {
            dbc.diags.set("HY110", 0, "Invalid driver completion value");
            return SQL_ERROR;
        }
        if driver_completion != SQL_DRIVER_NOPROMPT && window_handle.is_null() {
            dbc.diags.set(
                "IM008",
                0,
                "Dialog failed: a prompting mode requires a window handle",
            );
            return SQL_ERROR;
        }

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

        let plan = match plan_connect(&dbc, &connection_string, driver_completion, window_handle) {
            Ok(plan) => plan,
            Err(return_code) => return return_code,
        };
        let allow_interactive = crate::oauth::interactive::interactive_allowed(driver_completion);

        let (return_code, completed) = match plan {
            ConnectPlan::Cancel => return SQL_NO_DATA,
            ConnectPlan::Raw => connect(&dbc, &connection_string, allow_interactive),
            ConnectPlan::Completed(completed) => {
                let return_code = connect_forwarded(&dbc, &completed, allow_interactive);
                (return_code, Some(completed))
            }
        };
        // A warning connect still echoes the connection string; only a failure
        // skips the output buffer.
        if return_code != SQL_SUCCESS && return_code != SQL_SUCCESS_WITH_INFO {
            return return_code;
        }
        let echo = auth::echo_connection_string(completed.as_deref().unwrap_or(&connection_string));

        // SAFETY: the caller owns the output buffer; null is tolerated.
        let write_return = unsafe {
            write_wide_output_string(
                out_connection_string,
                string_length_2,
                &echo,
                string_length_2_ptr,
            )
        };
        if write_return == SQL_SUCCESS_WITH_INFO {
            dbc.diags.push("01004", 0, "String data, right truncated");
            return SQL_SUCCESS_WITH_INFO;
        }
        if write_return == SQL_ERROR {
            return SQL_ERROR;
        }
        return_code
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
/// diagnostics, requires an open connection (`08003`) for sidecar-forwarded
/// values (host-owned values are available on an allocated-but-unconnected DBC
/// for the Windows DM's pre-connect classification probe), resolves the value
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

    // Host-owned values are available on an allocated-but-unconnected DBC:
    // the Windows DM probes SQL_DRIVER_ODBC_VER before connect to classify the
    // driver as ODBC 3.x. After a successful connect and a later disconnect,
    // the reference's 08003 applies again.
    let host_owned = info::is_host_owned(info_type);
    let never_connected = !dbc.ever_connected.load(Ordering::Acquire);
    if !dbc.connected.load(Ordering::Acquire) && !(host_owned && never_connected) {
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
        Err(InfoError::Reserved) => {
            dbc.diags.set(
                "HY096",
                0,
                "Information type out of range for the supported ODBC version",
            );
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
            let state = if error.is_server_failure() {
                "HY000"
            } else if matches!(error, crate::error::IpcError::Timeout { .. }) {
                "HYT01"
            } else {
                "08S01"
            };
            dbc.diags
                .set(state, 0, format!("Sidecar communication failed: {error}"));
            if let Some(env) = handles::get_env(dbc.env)
                && !error.transport_applied_fate()
            {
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
            InfoValue::Size(value) => {
                // SAFETY: as above.
                unsafe { destination.cast::<SQLULEN>().write_unaligned(value) };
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

        match env.notify(
            &dbc,
            |connection_id| request::Body::Disconnect(DisconnectRequest { connection_id }),
            dbc.attributes.connection_timeout(),
        ) {
            Ok(response::Body::Operation(operation)) if operation_succeeded(&operation) => {
                if dbc.connected.swap(false, Ordering::AcqRel) {
                    env.connection_disconnected();
                }
                dbc.clear_refresh_context();
                handles::free_statements(dbc_id);
                handles::free_descriptors(dbc_id);
                handle_operation_ref(&dbc.diags, &operation)
            }
            Ok(response::Body::Operation(operation)) => {
                // A sidecar reporting 08003 has no session for this connection;
                // keep the host state in sync so a later connect is not 08002.
                if operation.sql_state == "08003" {
                    if dbc.connected.swap(false, Ordering::AcqRel) {
                        env.connection_disconnected();
                    }
                    dbc.clear_refresh_context();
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
                // A connection-timeout expiry posts the reference's `HYT01`
                // and leaves the connection active, so the host keeps the DBC
                // connected, the refresh context, and the statements and
                // descriptors for a later retry. The transport already applied
                // the timeout's fate.
                if matches!(error, crate::error::IpcError::Timeout { .. }) {
                    return handle_request_failure(
                        &dbc.diags,
                        &env,
                        &error,
                        "HYT01",
                        "08S01",
                        "Sidecar communication failed during disconnect",
                    );
                }
                dbc.diags.set(
                    if error.is_server_failure() {
                        "HY000"
                    } else {
                        "08S01"
                    },
                    0,
                    format!("Sidecar communication failed during disconnect: {error}"),
                );
                if !error.transport_applied_fate() {
                    env.shutdown();
                }
                if dbc.connected.swap(false, Ordering::AcqRel) {
                    env.connection_disconnected();
                }
                dbc.clear_refresh_context();
                handles::free_statements(dbc_id);
                handles::free_descriptors(dbc_id);
                SQL_ERROR
            }
        }
    })
}

/// Commit or roll back all active operations on a connection or environment.
///
/// The host is autocommit-only and keeps no transaction, so a valid call is a
/// host-local no-op. The validation order is pinned by the test spec: handle
/// resolution, `HandleType`, token kind, `CompletionType`, connection state.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn SQLEndTran(
    handle_type: SQLSMALLINT,
    handle: SQLHANDLE,
    completion_type: SQLSMALLINT,
) -> SQLRETURN {
    // SAFETY: the handle is an opaque registry token and is never
    // dereferenced; the completion type is a value.
    guard_with_handle(handle_type, handle, || {
        let Some(id) = handles::from_handle(handle) else {
            return SQL_INVALID_HANDLE;
        };
        let Some(object) = handles::get(id) else {
            return SQL_INVALID_HANDLE;
        };

        if handle_type != SQL_HANDLE_ENV && handle_type != SQL_HANDLE_DBC {
            object
                .diags()
                .set("HY092", 0, format!("Invalid handle type {handle_type}"));
            return SQL_ERROR;
        }

        match (handle_type, object) {
            (SQL_HANDLE_ENV, handles::HandleObject::Env(env)) => env.end_tran(completion_type),
            (SQL_HANDLE_DBC, handles::HandleObject::Dbc(dbc)) => dbc.end_tran(completion_type),
            _ => SQL_INVALID_HANDLE,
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
/// section resolves, or `None` when the input carries an explicit `DRIVER`, has
/// no usable `DSN`, names an unregistered data source, or the registry cannot
/// be read. `None` means the shared connect path forwards and echoes the input
/// unchanged. Resolution is the setup parser plus the registry only; it never
/// reads the setup schema.
#[cfg(windows)]
fn resolved_connection_string(connection_string: &str) -> Option<String> {
    crate::setup_engine::registry::OdbcIni::from_env().resolve(connection_string)
}

#[cfg(not(windows))]
fn resolved_connection_string(_connection_string: &str) -> Option<String> {
    None
}

/// Post the environment's stored configuration failure on `dbc`, returning
/// whether there was one. A config-failed environment never spawned a sidecar,
/// so this check precedes every request and DSN resolution.
fn report_config_failure(dbc: &Connection) -> bool {
    let Some(env) = handles::get_env(dbc.env) else {
        return false;
    };
    match env.config_failure() {
        Some(failure) => {
            dbc.diags.set(failure.sql_state, 0, failure.message);
            true
        }
        None => false,
    }
}

/// Open the data source on an allocated connection object.
///
/// A resolvable `DSN` is merged with the application's keywords and the
/// completed string is forwarded; the second return value is that completed
/// string (`None` when the input was forwarded unchanged). A sidecar rejection
/// is mapped through the operation reply without re-resolving.
pub(super) fn connect(
    dbc: &Connection,
    connection_string: &str,
    allow_interactive: bool,
) -> (SQLRETURN, Option<String>) {
    if let Some(return_code) = connect_precheck(dbc) {
        return (return_code, None);
    }

    if connection_string.trim().is_empty() {
        dbc.diags.set("08001", 0, "The connection string is empty");
        return (SQL_ERROR, None);
    }

    let completed = resolved_connection_string(connection_string);
    let forwarded = completed.as_deref().unwrap_or(connection_string);
    let return_code = connect_forwarded(dbc, forwarded, allow_interactive);
    (return_code, completed)
}

/// The checks that must precede a prompt or a forwarded request: a stored
/// configuration failure, an already-open connection, and a missing
/// environment.
fn connect_precheck(dbc: &Connection) -> Option<SQLRETURN> {
    if report_config_failure(dbc) {
        return Some(SQL_ERROR);
    }
    if dbc.connected.load(Ordering::Acquire) {
        dbc.diags.set(
            "08002",
            0,
            "Connection name in use: the connection is already open",
        );
        return Some(SQL_ERROR);
    }
    if handles::get_env(dbc.env).is_none() {
        dbc.diags
            .set("08001", 0, "The environment is not available");
        return Some(SQL_ERROR);
    }
    None
}

/// Send a `connect` request with the final connection string.
///
/// The credential family is inferred from the completed string. When the
/// sidecar advertises both auth bits the host runs the pre-connect
/// `auth_config` exchange first; `ConnectRequest.auth` is sent when the sidecar
/// advertises `supports_auth_material` (ADR 0009 decisions 3-4). An OAuth2
/// family acquires one access token, using `allow_interactive` as the
/// completion-mode consent policy (ADR 0009 decision 7).
fn connect_forwarded(dbc: &Connection, forwarded: &str, allow_interactive: bool) -> SQLRETURN {
    let Some(env) = handles::get_env(dbc.env) else {
        dbc.diags
            .set("08001", 0, "The environment is not available");
        return SQL_ERROR;
    };
    // An idle-closed channel is reopened before its capability bits are read
    // and before the connect frames are sent. A failed reopen is the
    // establish-time classification on this entrypoint.
    if let Err(error) = env.ensure_sidecar() {
        return handle_request_failure(
            &dbc.diags,
            &env,
            &error,
            "08001",
            "08001",
            "Sidecar communication failed",
        );
    }
    let capabilities = env.auth_capabilities();
    let login_deadline = dbc.attributes.login_timeout();
    dbc.clear_oauth2_cache_key();
    dbc.clear_refresh_context();
    // A DBC cancel signals this window; the host-side consent and token waits
    // observe it, and it is re-checked before every pre-connect frame
    // (ADR 0009 decision 11).
    let cancel = dbc.connect_cancel();

    // An unparseable connection string keeps the legacy path; it carries no
    // family the host can infer.
    let parsed = ConnectionString::parse(forwarded).ok();
    let inferred = match parsed.as_ref() {
        Some(connection_string) => match auth::infer_family(connection_string) {
            Ok(family) => family,
            Err(error) => {
                dbc.diags.set(error.sql_state, 0, error.message);
                return SQL_ERROR;
            }
        },
        None => auth::Family::Anonymous,
    };

    let mut selection = auth::Selection::Family(inferred);
    let mut provider: Option<OAuth2Provider> = None;
    if capabilities.sends_auth_config() {
        if cancel.is_cancelled() {
            dbc.diags.set("HY008", 0, "Operation canceled");
            return SQL_ERROR;
        }
        match env.request_with_connection(
            dbc,
            |connection_id| {
                request::Body::AuthConfig(auth::auth_config_request(connection_id, forwarded))
            },
            login_deadline,
        ) {
            Ok(response::Body::AuthConfig(reply)) => {
                if !reply.success {
                    let state = if reply.sql_state.is_empty() {
                        "HY000"
                    } else {
                        reply.sql_state.as_str()
                    };
                    let message = if reply.error_message.is_empty() {
                        "The sidecar rejected the auth configuration"
                    } else {
                        reply.error_message.as_str()
                    };
                    dbc.diags.set(state, 0, message);
                    return SQL_ERROR;
                }
                // An empty methods list means no auth configuration; the
                // sidecar's provider metadata is not consulted then.
                if !reply.methods.is_empty() {
                    provider = reply.oauth2.clone();
                }
                match auth::merge_selection(inferred, &reply) {
                    Ok(merged) => selection = merged,
                    Err(error) => {
                        dbc.diags.set(error.sql_state, 0, error.message);
                        return SQL_ERROR;
                    }
                }
            }
            Ok(response::Body::Operation(operation)) if operation.sql_state == "HY008" => {
                // A sidecar cancel can answer an in-flight auth_config with the
                // generic operation shape; the connect's own HY008 stands.
                let message = if operation.error_message.is_empty() {
                    "Operation canceled"
                } else {
                    operation.error_message.as_str()
                };
                dbc.diags.set("HY008", 0, message);
                return SQL_ERROR;
            }
            Ok(_) => {
                dbc.diags.set(
                    "HY000",
                    0,
                    "The sidecar returned an unexpected response to auth_config",
                );
                return SQL_ERROR;
            }
            Err(error) => {
                let transport_state = if error.is_auth_failure() {
                    "08S01"
                } else {
                    "08001"
                };
                return handle_request_failure(
                    &dbc.diags,
                    &env,
                    &error,
                    "HYT00",
                    transport_state,
                    "Sidecar communication failed during auth_config",
                );
            }
        }
    }

    let mut cache_key = None;
    let mut refresh_context = None;
    let auth = match selection {
        auth::Selection::Family(family) => {
            if !capabilities.sends_connect_auth() {
                if family.requires_auth_material() {
                    dbc.diags.set(
                        "IM001",
                        0,
                        format!(
                            "The sidecar does not support {} authentication",
                            family.name()
                        ),
                    );
                    return SQL_ERROR;
                }
                None
            } else if family == auth::Family::OAuth2 {
                let explicit = parsed.clone().unwrap_or_else(empty_connection_string);
                match auth::oauth2_material(
                    &explicit,
                    provider.as_ref(),
                    allow_interactive,
                    Some(cancel),
                ) {
                    Ok((material, key, context)) => {
                        cache_key = key;
                        refresh_context = Some(context);
                        Some(material)
                    }
                    Err(error) => {
                        dbc.diags.set(error.sql_state, 0, error.message);
                        return SQL_ERROR;
                    }
                }
            } else {
                match parsed.as_ref() {
                    Some(connection_string) => {
                        match auth::build_validated_material(family, connection_string) {
                            Ok(material) => Some(material),
                            Err(error) => {
                                dbc.diags.set(error.sql_state, 0, error.message);
                                return SQL_ERROR;
                            }
                        }
                    }
                    None => None,
                }
            }
        }
        auth::Selection::OAuth2Acquire(provider) => {
            if !capabilities.sends_connect_auth() {
                dbc.diags.set(
                    "IM001",
                    0,
                    "The sidecar does not support OAuth2 authentication",
                );
                return SQL_ERROR;
            }
            let explicit = parsed.clone().unwrap_or_else(empty_connection_string);
            match auth::oauth2_material(&explicit, Some(&provider), allow_interactive, Some(cancel))
            {
                Ok((material, key, context)) => {
                    cache_key = key;
                    refresh_context = Some(context);
                    Some(material)
                }
                Err(error) => {
                    dbc.diags.set(error.sql_state, 0, error.message);
                    return SQL_ERROR;
                }
            }
        }
    };

    // A cancel during the host-side consent or token wait abandons the connect
    // here: no `connect` request is sent (ADR 0009 decision 11).
    if cancel.is_cancelled() {
        dbc.diags.set("HY008", 0, "Operation canceled");
        return SQL_ERROR;
    }

    match env.request_with_connection_then(
        dbc,
        |connection_id| {
            request::Body::Connect(ConnectRequest {
                connection_id,
                connection_string: forwarded.to_owned(),
                auth,
            })
        },
        login_deadline,
        |reply| {
            // Record the connected state before the request slot is released,
            // so the idle thread cannot close the channel between a successful
            // connect and this transition.
            if let response::Body::Operation(operation) = reply
                && operation_succeeded(operation)
            {
                dbc.connected.store(true, Ordering::Release);
                env.connection_connected();
            }
        },
    ) {
        Ok(response::Body::Operation(operation)) if operation_succeeded(&operation) => {
            dbc.ever_connected.store(true, Ordering::Release);
            if let Some(key) = cache_key {
                dbc.remember_oauth2_cache_key(key);
            }
            if let Some(context) = refresh_context {
                dbc.remember_refresh_context(std::sync::Arc::new(context));
            }
            handle_operation_ref(&dbc.diags, &operation)
        }
        Ok(response::Body::Operation(operation)) => {
            // A token the sidecar rejected must not be served from the cache
            // to the next connect.
            if operation.sql_state == auth::STATE_AUTHORIZATION {
                if let Some(key) = cache_key {
                    crate::oauth::cache::TokenCache::global().evict(&key);
                }
            }
            handle_operation(&dbc.diags, operation)
        }
        Ok(_) => {
            dbc.diags.set(
                "08001",
                0,
                "The sidecar returned an unexpected response to connect",
            );
            SQL_ERROR
        }
        Err(error) => {
            let transport_state = if error.is_auth_failure() {
                "08S01"
            } else {
                "08001"
            };
            handle_request_failure(
                &dbc.diags,
                &env,
                &error,
                "HYT00",
                transport_state,
                "Sidecar communication failed",
            )
        }
    }
}

/// An empty connection string, used when the sidecar selects OAuth2 and the
/// application supplied no parseable family keys.
fn empty_connection_string() -> ConnectionString {
    ConnectionString::parse("").expect("the empty connection string is valid")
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

/// What the completion mode decided before the connection is opened.
enum ConnectPlan {
    /// Forward the application string and echo the phase-3a completion.
    Raw,
    /// Forward and echo this completed prompt string.
    Completed(String),
    /// The user cancelled a prompt.
    Cancel,
}

/// Resolve the completion mode against the setup schema.
///
/// `NOPROMPT` fails `08001` when a schema-required value is missing. `COMPLETE`
/// and `COMPLETE_REQUIRED` prompt only in that case; `PROMPT` always prompts.
/// A prompt is cancelled with `SQL_NO_DATA`. The engine is loaded lazily: a
/// mode that cannot need a prompt does not parse the schema.
#[cfg(windows)]
fn plan_connect(
    dbc: &Connection,
    input: &str,
    driver_completion: SQLUSMALLINT,
    window_handle: SQLHWND,
) -> Result<ConnectPlan, SQLRETURN> {
    if let Some(return_code) = connect_precheck(dbc) {
        return Err(return_code);
    }

    let prompting = driver_completion != SQL_DRIVER_NOPROMPT;
    let Ok(explicit) = ConnectionString::parse(input) else {
        if prompting {
            dbc.diags
                .set("08001", 0, "The connection string could not be parsed");
            return Err(SQL_ERROR);
        }
        return Ok(ConnectPlan::Raw);
    };

    let ini = OdbcIni::from_env();
    // An explicit `DRIVER` suppresses the DSN lookup (`OdbcIni::resolve` and
    // the reference's Driver Guidelines): the prompt must not read the DSN
    // entry, pass a DSN to the engine/provider, or use DSN values for prefill.
    // The identity below is then the explicit `DRIVER`, else `flex-odbc`.
    let dsn_name = if explicit.get("DRIVER").is_some() {
        None
    } else {
        explicit
            .dsn_name()
            .filter(|name| !name.trim().is_empty())
            .map(str::to_owned)
    };
    let stored = match dsn_name.as_deref() {
        Some(name) => match ini.read_dsn(name) {
            Ok(entry) => entry,
            Err(error) => {
                if prompting {
                    dbc.diags.set(
                        "08001",
                        0,
                        format!("Could not read the data source: {error}"),
                    );
                    return Err(SQL_ERROR);
                }
                None
            }
        },
        None => None,
    };

    let identity = select_driver_identifier(
        explicit.get("DRIVER"),
        stored.as_ref().and_then(|entry| entry.driver()),
    )
    .unwrap_or("flex-odbc");

    let Some(engine) = load_setup_engine(identity).ok() else {
        return if driver_completion == SQL_DRIVER_PROMPT {
            dbc.diags
                .set("IM008", 0, "Dialog failed: no setup schema is configured");
            Err(SQL_ERROR)
        } else {
            Ok(ConnectPlan::Raw)
        };
    };

    let stored_values: Vec<(String, String)> = stored
        .as_ref()
        .map(|entry| {
            entry
                .values()
                .map(|(key, value)| (key.to_owned(), value.to_owned()))
                .collect()
        })
        .unwrap_or_default();
    let registry_values: BTreeMap<String, String> = stored_values.iter().cloned().collect();
    let explicit_values: BTreeMap<String, String> = explicit
        .iter()
        .map(|(key, value)| (key.to_owned(), value.to_owned()))
        .collect();
    let prefilled = engine.prefill(Mode::ConnectPrompt, &registry_values, &explicit_values);
    let completed = engine.complete(&prefilled);

    let needs_prompt = match driver_completion {
        SQL_DRIVER_NOPROMPT => {
            if !completed.is_complete() {
                dbc.diags.set(
                    "08001",
                    0,
                    missing_required_message(&completed.missing_required),
                );
                return Err(SQL_ERROR);
            }
            false
        }
        SQL_DRIVER_COMPLETE | SQL_DRIVER_COMPLETE_REQUIRED => !completed.is_complete(),
        SQL_DRIVER_PROMPT => true,
        _ => unreachable!("the completion value was validated by the caller"),
    };
    if !needs_prompt {
        return Ok(ConnectPlan::Raw);
    }

    let required_only = driver_completion == SQL_DRIVER_COMPLETE_REQUIRED;
    let outcome = run_prompt(
        &engine,
        &ini,
        dsn_name.as_deref(),
        &explicit_values,
        window_handle,
        required_only,
    )
    .map_err(|error| {
        let (state, message) = prompt_error(&error);
        dbc.diags.set(state, 0, message);
        SQL_ERROR
    })?;

    match outcome {
        Outcome::Connected { values, .. } => {
            let prompted = ordered_values(&engine, &values);
            let completed_string = dsn::complete_prompted_connection_string(
                &explicit,
                stored_values
                    .iter()
                    .map(|(key, value)| (key.as_str(), value.as_str())),
                &prompted,
            );
            Ok(ConnectPlan::Completed(completed_string))
        }
        Outcome::Cancelled => Ok(ConnectPlan::Cancel),
        Outcome::Invalid { .. } | Outcome::InvalidDsn { .. } | Outcome::DsnNotFound { .. } => {
            dbc.diags
                .set("08001", 0, "The connection values are invalid");
            Err(SQL_ERROR)
        }
        Outcome::Saved { .. } | Outcome::Removed { .. } => {
            unreachable!("connect prompt never persists")
        }
    }
}

#[cfg(not(windows))]
fn plan_connect(
    _dbc: &Connection,
    _input: &str,
    _driver_completion: SQLUSMALLINT,
    _window_handle: SQLHWND,
) -> Result<ConnectPlan, SQLRETURN> {
    Ok(ConnectPlan::Raw)
}

/// Run the shared setup engine in `Mode::ConnectPrompt`.
///
/// A configured provider takes precedence inside the engine. Without one, the
/// installed scripted dialog (a test seam) or the built-in Win32 dialog
/// parented to `window_handle` runs.
#[cfg(windows)]
fn run_prompt(
    engine: &SetupEngine,
    ini: &OdbcIni,
    dsn: Option<&str>,
    explicit: &BTreeMap<String, String>,
    window_handle: SQLHWND,
    required_only: bool,
) -> Result<Outcome, EngineError> {
    let mut options = RunOptions::new(Mode::ConnectPrompt, Scope::User);
    options.dsn = dsn.map(str::to_owned);
    options.explicit = explicit.clone();
    options.hwnd = Some((window_handle as usize).to_string());
    options.required_only = required_only;

    if let Some(mut dialog) = take_scripted_dialog() {
        let outcome = engine.run(ini, &options, Some(&mut dialog));
        install_scripted_dialog(dialog);
        outcome
    } else {
        let mut dialog = Win32Dialog::new(window_handle as isize);
        engine.run(ini, &options, Some(&mut dialog))
    }
}

/// Load the setup engine for a driver identity, or `MissingSchema` when the
/// configuration cannot supply one.
#[cfg(windows)]
fn load_setup_engine(identity: &str) -> Result<SetupEngine, EngineError> {
    let loaded =
        DriverConfig::load_for_driver(Some(identity)).map_err(|_| EngineError::MissingSchema)?;
    SetupEngine::from_config(identity, &loaded.config)
}

/// Every declared value in schema document order.
#[cfg(windows)]
fn ordered_values(
    engine: &SetupEngine,
    values: &BTreeMap<String, String>,
) -> Vec<(String, String)> {
    engine
        .schema()
        .groups
        .iter()
        .flat_map(|group| &group.properties)
        .filter_map(|property| {
            values
                .get(&property.key)
                .map(|value| (property.key.clone(), value.clone()))
        })
        .collect()
}

/// Map an engine failure to its connect-prompt SQLSTATE.
#[cfg(windows)]
fn prompt_error(error: &EngineError) -> (&'static str, String) {
    match error {
        EngineError::Provider(_) => ("IM008", format!("Dialog failed: {error}")),
        EngineError::ProviderInvalid { .. } | EngineError::Registry(_) => {
            ("08001", format!("{error}"))
        }
        EngineError::MissingSchema
        | EngineError::SchemaNotAbsolute { .. }
        | EngineError::SchemaIo { .. }
        | EngineError::Schema(_)
        | EngineError::EmptyDriver => ("IM008", format!("Dialog failed: {error}")),
        EngineError::Scheme { .. } => ("IM001", format!("{error}")),
    }
}

/// The `08001` message naming the schema-required keys in document order.
fn missing_required_message(keys: &[String]) -> String {
    format!("Missing required connection values: {}", keys.join(", "))
}

/// Best-effort release of a connection object before the host forgets it.
///
/// A host-only connection (connection id 0, from a config-failed environment)
/// has no sidecar session, so nothing is sent. Both sends discard their
/// replies and run under the fixed teardown deadline, not the DBC connection
/// timeout.
pub(super) fn release_connection(dbc: &Connection) {
    if dbc.connection_id() == 0 {
        return;
    }
    let Some(env) = handles::get_env(dbc.env) else {
        return;
    };
    let teardown_deadline = Some(TEARDOWN_TIMEOUT);
    if dbc.connected.swap(false, Ordering::AcqRel) {
        env.connection_disconnected();
        let _ = env.notify(
            dbc,
            |connection_id| request::Body::Disconnect(DisconnectRequest { connection_id }),
            teardown_deadline,
        );
    }
    let _ = env.notify(
        dbc,
        |connection_id| request::Body::FreeConnect(FreeConnectRequest { connection_id }),
        teardown_deadline,
    );
}

// -------------------------------------------------------------------------
// Setup dialog Test
// -------------------------------------------------------------------------

/// The production [`ConnectionTester`]: one in-process environment ->
/// connect (`SQL_DRIVER_NOPROMPT`) -> free.
///
/// It uses the host's own allocation and connect helpers, imports no
/// `odbc32`, adds no export, and never invokes the setup provider. The DBC is
/// freed before the ENV on every path, including a discovery, spawn, or connect
/// failure, so the sidecar is always reaped.
#[cfg(windows)]
pub struct HostConnectionTester;

#[cfg(windows)]
impl HostConnectionTester {
    pub fn new() -> Self {
        Self
    }
}

#[cfg(windows)]
impl Default for HostConnectionTester {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(windows)]
impl ConnectionTester for HostConnectionTester {
    fn test(&mut self, request: &TestRequest) -> TestOutcome {
        let connection_string = test_connection_string(request);
        let env_id = handles::alloc_env();
        let Some(env) = handles::get_env(env_id) else {
            return test_failed(None, "could not allocate the test environment");
        };
        if let Err(error) = super::env::alloc_env(&env) {
            free_test_environment(env_id);
            return test_failed(None, error);
        }

        match allocate_test_connection(env_id, &env) {
            Ok(dbc_id) => {
                let outcome = connect_test_connection(dbc_id, &connection_string);
                free_test_connection(dbc_id, env_id);
                outcome
            }
            Err(outcome) => {
                free_test_environment(env_id);
                outcome
            }
        }
    }
}

/// Render the Test request as a connection string with the canonical quoting
/// rule; secrets are included because the test never persists the string.
#[cfg(windows)]
fn test_connection_string(request: &TestRequest) -> String {
    let mut connection_string = String::new();
    if !request.driver.is_empty() {
        connection_string.push_str("DRIVER=");
        connection_string.push_str(&quote_value(&request.driver));
        connection_string.push(';');
    }
    if let Some(dsn) = &request.dsn {
        connection_string.push_str("DSN=");
        connection_string.push_str(&quote_value(dsn));
        connection_string.push(';');
    }
    for (key, value) in &request.values {
        connection_string.push_str(key);
        connection_string.push('=');
        connection_string.push_str(&quote_value(value));
        connection_string.push(';');
    }
    connection_string
}

/// Allocate the test connection, mirroring `SQLAllocHandle(SQL_HANDLE_DBC)`.
///
/// A configuration-failed environment is host-only and allocates a DBC with a
/// zero connection id; the connect path reports the stored failure.
#[cfg(windows)]
fn allocate_test_connection(
    env_id: usize,
    env: &handles::Environment,
) -> Result<usize, TestOutcome> {
    let unavailable = || test_failed(None, "could not allocate the test connection");
    if env.config_failure().is_some() {
        return handles::alloc_dbc(env_id, 0).ok_or_else(unavailable);
    }
    match env.request(
        request::Body::AllocConnect(AllocConnectRequest {}),
        Some(super::env::env_handshake_deadline()),
    ) {
        Ok(response::Body::Operation(operation))
            if operation_succeeded(&operation) && operation.connection_id != 0 =>
        {
            handles::alloc_dbc(env_id, operation.connection_id).ok_or_else(unavailable)
        }
        Ok(response::Body::Operation(operation)) => {
            let sql_state = operation.sql_state.as_str();
            let sql_state = (!sql_state.is_empty()).then_some(sql_state);
            Err(test_failed(
                sql_state,
                if operation.error_message.is_empty() {
                    "the sidecar rejected alloc_connect".to_owned()
                } else {
                    operation.error_message
                },
            ))
        }
        Ok(_) => Err(test_failed(
            Some("08001"),
            "The sidecar returned an unexpected response to alloc_connect",
        )),
        Err(error) => {
            if !error.transport_applied_fate() {
                env.shutdown();
            }
            Err(test_failed(
                Some(if error.is_server_failure() {
                    "HY000"
                } else if error.is_auth_failure() {
                    "08S01"
                } else {
                    "08001"
                }),
                format!("Sidecar communication failed: {error}"),
            ))
        }
    }
}

#[cfg(windows)]
fn connect_test_connection(dbc_id: usize, connection_string: &str) -> TestOutcome {
    let Some(dbc) = handles::get_dbc(dbc_id) else {
        return test_failed(None, "the test connection handle is not available");
    };
    // Never prompt: the dialog already validated the current values, so a
    // NOPROMPT completion check distinguishes a schema failure from the live
    // connection result.
    let forwarded = match plan_connect(
        &dbc,
        connection_string,
        SQL_DRIVER_NOPROMPT,
        std::ptr::null_mut(),
    ) {
        Ok(ConnectPlan::Raw) => connection_string.to_owned(),
        Ok(ConnectPlan::Completed(completed)) => completed,
        Ok(ConnectPlan::Cancel) => {
            return test_failed(None, "the connection test was canceled");
        }
        Err(_) => return test_outcome_from_diagnostics(&dbc),
    };
    let (return_code, _) = connect(&dbc, &forwarded, false);
    if return_code == SQL_SUCCESS || return_code == SQL_SUCCESS_WITH_INFO {
        return TestOutcome::Success;
    }
    test_outcome_from_diagnostics(&dbc)
}

#[cfg(windows)]
fn test_outcome_from_diagnostics(dbc: &Connection) -> TestOutcome {
    match dbc.diags.records().into_iter().next() {
        Some(record) => TestOutcome::Failed {
            sql_state: Some(record.state_str().to_owned()),
            message: record.message,
        },
        None => test_failed(None, "the connection test failed"),
    }
}

/// Free the DBC (which releases its sidecar session) then the ENV, which
/// reaps the sidecar. The DBC must go first because a live child blocks the ENV
/// free.
#[cfg(windows)]
fn free_test_connection(dbc_id: usize, env_id: usize) {
    if let Some(dbc) = handles::get_dbc(dbc_id) {
        release_connection(&dbc);
    }
    let _ = handles::free(SQL_HANDLE_DBC, handles::to_handle(dbc_id));
    free_test_environment(env_id);
}

#[cfg(windows)]
fn free_test_environment(env_id: usize) {
    if let Some(env) = handles::get_env(env_id) {
        env.dissolve(super::env::env_handshake_deadline());
    }
    let _ = handles::free(SQL_HANDLE_ENV, handles::to_handle(env_id));
}

#[cfg(windows)]
fn test_failed(sql_state: Option<&str>, message: impl Into<String>) -> TestOutcome {
    TestOutcome::Failed {
        sql_state: sql_state.map(str::to_owned),
        message: message.into(),
    }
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

/// `SQLSetConnectAttr`: forward one connection attribute to the sidecar.
///
/// A live connection handle accepts the forwarded attributes before or after
/// `SQLConnect`; the reference's `08003` applies to attributes whose behavior
/// needs an open connection, and none of the recorded ones do.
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
/// The host keeps only the ABI gates its own machinery needs: the pending
/// result `24000` for the catalog, the post-connect `HY011` for the packet
/// size, and the read-only `HY092` for `SQL_ATTR_CONNECTION_DEAD`. Every other
/// identifier is forwarded to the sidecar by its raw value (ADR 0012 decision
/// 3); only the catalog's application pointer is read, and its value travels
/// as `text` or the `null` oneof.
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
    // (`HY011` once connected). Both run before the value check and send no
    // frame.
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
    // `SQL_ATTR_CONNECTION_DEAD` is read-only and answered by the host.
    if attribute == SQL_ATTR_CONNECTION_DEAD {
        dbc.diags.set(
            "HY092",
            0,
            "Invalid attribute/option identifier: the attribute is read-only",
        );
        return SQL_ERROR;
    }

    let value = if attribute == SQL_ATTR_CURRENT_CATALOG {
        if value_pointer.is_null() {
            set_attribute_request::Value::Null(true)
        } else {
            let read = if wide {
                if string_length < 0 && string_length != SQL_NTS as SQLINTEGER {
                    dbc.diags.set("HY090", 0, "Invalid string or buffer length");
                    return SQL_ERROR;
                }
                if string_length >= 0 && string_length % 2 != 0 {
                    // Reference gap: an odd byte count is not a whole UTF-16
                    // unit.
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
                Ok(text) => set_attribute_request::Value::Text(text),
                Err(error) => {
                    dbc.diags.set(
                        "HY090",
                        0,
                        format!("Invalid current catalog value: {error}"),
                    );
                    return SQL_ERROR;
                }
            }
        }
    } else {
        set_attribute_request::Value::Integer(value_pointer as usize as u64)
    };

    let Some(env) = handles::get_env(dbc.env) else {
        dbc.diags
            .set("08001", 0, "The environment is not available");
        return SQL_ERROR;
    };
    match request_attribute(
        &dbc.diags,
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
        dbc.attributes.connection_timeout(),
    ) {
        Ok(reply) => {
            let return_code = handle_attribute_reply(&dbc.diags, &reply);
            if matches!(return_code, SQL_SUCCESS | SQL_SUCCESS_WITH_INFO) {
                // Only a successful forwarded set changes the deadline mirror.
                dbc.attributes
                    .record_timeout(attribute, value_pointer as isize);
            }
            return_code
        }
        Err(code) => code,
    }
}

/// `SQLGetConnectAttr`: read one connection attribute from the sidecar.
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
    } else {
        let Some(env) = handles::get_env(dbc.env) else {
            dbc.diags
                .set("08001", 0, "The environment is not available");
            return SQL_ERROR;
        };
        let reply = match request_attribute(
            &dbc.diags,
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
            dbc.attributes.connection_timeout(),
        ) {
            Ok(reply) => reply,
            Err(code) => return code,
        };
        match handle_attribute_reply(&dbc.diags, &reply) {
            SQL_SUCCESS | SQL_SUCCESS_WITH_INFO => match reply.value {
                Some(attribute_response::Value::Integer(value)) => {
                    AttributeValue::Integer(value as isize)
                }
                Some(attribute_response::Value::Text(text)) => AttributeValue::Text(text),
                Some(attribute_response::Value::Null(_)) | None => {
                    dbc.diags
                        .set("HY000", 0, "The sidecar returned no attribute value");
                    return SQL_ERROR;
                }
            },
            SQL_NO_DATA => {
                dbc.diags.record_return(SQL_NO_DATA);
                return SQL_NO_DATA;
            }
            code => return code,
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
            dbc.diags
                .set_warning("01004", 0, "String data, right truncated");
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
            dbc.diags
                .set_warning("01004", 0, "String data, right truncated");
            SQL_SUCCESS_WITH_INFO
        } else {
            SQL_SUCCESS
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;
    use std::ffi::OsString;

    use crate::config::test_support::TestDriverKey;
    use crate::odbc::ffi::allocation::{SQLAllocHandle, SQLFreeHandle};
    use crate::odbc::ffi::diagnostics::SQLGetDiagRec;
    use crate::setup_engine::registry::{ODBCINI_ROOT_ENV, OdbcIni, Scope};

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
        handles::get_dbc(id).expect("dbc")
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
        let records = connection.diags.records();
        assert_eq!(records.len(), 1);
        assert_eq!(records[0].state_str(), "IM002");
        assert_eq!(records[0].native_error, 0);
        assert!(records[0].message.contains("flex-odbc"));
        assert!(!connection.connected.load(Ordering::Acquire));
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
        let records = connection.diags.records();
        assert_eq!(records[0].state_str(), "IM001");
        assert!(
            records[0].message.contains("transport.endpoint"),
            "{}",
            records[0].message
        );
        assert!(!connection.connected.load(Ordering::Acquire));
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
        assert_eq!(connection.diags.records()[0].state_str(), "IM002");
        assert!(!connection.connected.load(Ordering::Acquire));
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
        assert_eq!(connection.diags.records()[0].state_str(), "IM002");
        assert!(!connection.connected.load(Ordering::Acquire));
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
        assert_eq!(connection.diags.records()[0].state_str(), "IM001");
        assert!(!connection.connected.load(Ordering::Acquire));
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
        assert_eq!(dbc_object(dbc).diags.records()[0].state_str(), "IM001");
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
        assert_eq!(dbc_object(dbc).diags.records()[0].state_str(), "IM002");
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
        assert_eq!(dbc_object(dbc).diags.records()[0].state_str(), "HY090");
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
            let records = dbc_object(dbc).diags.records();
            assert_eq!(records.len(), 1);
            assert_eq!(records[0].state_str(), "IM002");
            assert!(records[0].message.contains("flex-odbc"));
        }
        assert!(!dbc_object(dbc).connected.load(Ordering::Acquire));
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
        assert_eq!(connection.diags.records()[0].state_str(), "IM002");
        assert!(!connection.connected.load(Ordering::Acquire));
        let env_object = handles::get_env(connection.env).expect("env");
        assert!(!env_object.has_sidecar());

        let _ =
            crate::platform::registry::delete(crate::platform::registry::Root::CurrentUser, &root);
        free_pair(env, dbc);
    }

    fn test_request(driver: &str, dsn: Option<&str>) -> TestRequest {
        let mut values = BTreeMap::new();
        values.insert("Server".to_owned(), "db".to_owned());
        TestRequest {
            mode: Mode::Add,
            driver: driver.to_owned(),
            dsn: dsn.map(str::to_owned),
            values,
            secret_keys: Vec::new(),
        }
    }

    #[test]
    fn test_connection_string_prepends_the_quoted_driver() {
        let text = test_connection_string(&test_request("flex odbc;test", Some("Sales")));
        assert_eq!(
            text, "DRIVER={flex odbc;test};DSN=Sales;Server=db;",
            "{text}"
        );
    }

    #[test]
    fn test_connection_string_carries_the_driver_for_an_unsaved_dsn() {
        let text = test_connection_string(&test_request("flex-odbc", None));
        assert_eq!(text, "DRIVER=flex-odbc;Server=db;", "{text}");
    }

    #[test]
    fn test_connection_string_omits_an_empty_driver() {
        let text = test_connection_string(&test_request("", None));
        assert_eq!(text, "Server=db;", "{text}");
    }
}
