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

use flex_odbc_proto::{
    DisconnectRequest, DisconnectResponse, DriverConnectRequest, DriverConnectResponse,
};

use crate::config::DriverConfig;
use crate::error::DriverError;
use crate::odbc::diag::{DiagSink, SQL_STATE_LEN};
use crate::odbc::handles::{self, Connection, HandleObject};
use crate::odbc::*;
use crate::platform::CommandSpec;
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

// -------------------------------------------------------------------------
// Handle lifecycle
// -------------------------------------------------------------------------

#[unsafe(no_mangle)]
pub unsafe extern "system" fn SQLAllocHandle(
    handle_type: SQLSMALLINT,
    input_handle: SQLHANDLE,
    output_handle: *mut SQLHANDLE,
) -> SQLRETURN {
    guard(|| {
        if output_handle.is_null() {
            return SQL_INVALID_HANDLE;
        }
        // SAFETY: checked non-null above.
        unsafe { *output_handle = SQL_NULL_HANDLE };

        match handle_type {
            SQL_HANDLE_ENV => {
                let id = handles::alloc_env();
                // SAFETY: checked non-null above.
                unsafe { *output_handle = handles::to_handle(id) };
                SQL_SUCCESS
            }
            SQL_HANDLE_DBC => {
                let Some(env_id) = handles::from_handle(input_handle) else {
                    return SQL_INVALID_HANDLE;
                };
                match handles::alloc_dbc(env_id) {
                    Some(id) => {
                        // SAFETY: checked non-null above.
                        unsafe { *output_handle = handles::to_handle(id) };
                        SQL_SUCCESS
                    }
                    None => SQL_INVALID_HANDLE,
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
    guard(|| handles::free(handle_type, handle))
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
    guard(|| {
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

        // SQLConnect has no output buffer; build the equivalent connection
        // string and use the same path as SQLDriverConnect.
        let mut connection_string = String::new();
        for (key, value) in [("DSN", server), ("UID", user), ("PWD", auth)] {
            if !value.is_empty() {
                connection_string.push_str(key);
                connection_string.push('=');
                connection_string.push_str(&value);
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
    guard(|| {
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

        // The sidecar does not currently return a normalised string, so echo the
        // request (the C++ behaviour).
        // SAFETY: the caller owns the output buffer; null is tolerated.
        unsafe {
            write_output_string(
                out_connection_string,
                string_length_2,
                &connection_string,
                string_length_2_ptr,
            )
        }
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "system" fn SQLDisconnect(connection_handle: SQLHDBC) -> SQLRETURN {
    guard(|| {
        let Some(dbc_id) = handles::from_handle(connection_handle) else {
            return SQL_INVALID_HANDLE;
        };
        let Some(dbc) = handles::get_dbc(dbc_id) else {
            return SQL_INVALID_HANDLE;
        };
        dbc.diags.clear();

        let mut slot = handles::lock(&dbc.sidecar);
        if let Some(sidecar) = slot.as_mut() {
            match sidecar.request::<_, DisconnectResponse>(&DisconnectRequest {}) {
                Ok(response) if !response.success => {
                    dbc.diags
                        .set("HY000", 0, "The sidecar reported a failed disconnect");
                }
                Ok(_) => {}
                Err(error) => {
                    dbc.diags.set(
                        "08001",
                        0,
                        format!("Sidecar communication failed during disconnect: {error}"),
                    );
                }
            }
            sidecar.shutdown();
        }
        *slot = None;

        SQL_SUCCESS
    })
}

/// Spawn the sidecar, hand it the connection string, and keep it on success.
fn connect(dbc: &Connection, connection_string: &str) -> SQLRETURN {
    let loaded = match DriverConfig::load() {
        Ok(loaded) => loaded,
        Err(error) => {
            dbc.diags.set(
                "IM002",
                0,
                format!("Unable to load the driver configuration: {error}"),
            );
            return SQL_ERROR;
        }
    };

    if loaded.config.ipc_mode != "pipe" {
        dbc.diags.set(
            "IM001",
            0,
            format!(
                "Unsupported ipc.mode '{}': only 'pipe' is implemented",
                loaded.config.ipc_mode
            ),
        );
        return SQL_ERROR;
    }

    let spec = match CommandSpec::parse(&loaded.config.implementation_cmd, loaded.path.parent()) {
        Ok(spec) => spec,
        Err(error) => {
            dbc.diags
                .set("08001", 0, format!("Cannot launch the sidecar: {error}"));
            return SQL_ERROR;
        }
    };

    let mut sidecar = match Sidecar::spawn(&spec) {
        Ok(sidecar) => sidecar,
        Err(error) => {
            dbc.diags
                .set("08001", 0, format!("Cannot spawn the sidecar: {error}"));
            return SQL_ERROR;
        }
    };

    let request = DriverConnectRequest {
        connection_string: connection_string.to_owned(),
    };
    let response: DriverConnectResponse = match sidecar.request(&request) {
        Ok(response) => response,
        Err(error) => {
            dbc.diags
                .set("08001", 0, format!("Sidecar communication failed: {error}"));
            sidecar.shutdown();
            return SQL_ERROR;
        }
    };

    if !response.success {
        let state = if response.sql_state.is_empty() {
            "HY000"
        } else {
            response.sql_state.as_str()
        };
        let message = if response.error_message.is_empty() {
            "The sidecar rejected the connection".to_owned()
        } else {
            response.error_message
        };
        dbc.diags.set(state, 0, message);
        sidecar.shutdown();
        return SQL_ERROR;
    }

    // Replacing the Option drops any previous sidecar, killing that child.
    *handles::lock(&dbc.sidecar) = Some(sidecar);
    SQL_SUCCESS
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
    guard(|| {
        let Some(return_code) = with_diags(handle_type, handle, |diags| {
            let records = diags.records();
            if rec_number < 1 {
                return SQL_NO_DATA;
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
                write_bytes(
                    message_text,
                    buffer_length,
                    record.message.as_bytes(),
                    text_length,
                )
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
    guard(|| {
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
                                if string_length.is_null() {
                                    return SQL_ERROR;
                                }
                                *string_length = SQL_STATE_LEN as SQLSMALLINT;
                                if diag_info.is_null()
                                    || buffer_length < SQL_STATE_LEN as SQLSMALLINT
                                {
                                    return SQL_ERROR;
                                }
                                std::ptr::copy_nonoverlapping(
                                    record.sql_state.as_ptr(),
                                    diag_info.cast::<SQLCHAR>(),
                                    SQL_STATE_LEN,
                                );
                                if buffer_length > SQL_STATE_LEN as SQLSMALLINT {
                                    *diag_info.cast::<SQLCHAR>().add(SQL_STATE_LEN) = 0;
                                }
                                SQL_SUCCESS
                            }
                            SQL_DIAG_NATIVE => {
                                let Some(native) = diag_info.cast::<SQLINTEGER>().as_mut() else {
                                    return SQL_ERROR;
                                };
                                *native = record.native_error;
                                SQL_SUCCESS
                            }
                            SQL_DIAG_MESSAGE_TEXT => write_bytes(
                                diag_info.cast::<SQLCHAR>(),
                                buffer_length,
                                record.message.as_bytes(),
                                string_length,
                            ),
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
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

/// Copy a byte string into an ODBC output buffer, NUL-terminating it.
unsafe fn write_bytes(
    destination: *mut SQLCHAR,
    buffer_length: SQLSMALLINT,
    source: &[u8],
    length_pointer: *mut SQLSMALLINT,
) -> SQLRETURN {
    let full_length = source.len().min(SQLSMALLINT::MAX as usize) as SQLSMALLINT;
    if !length_pointer.is_null() {
        // SAFETY: checked non-null above.
        unsafe { *length_pointer = full_length };
    }

    if destination.is_null() || buffer_length <= 0 {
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
    // SAFETY: forwarded from the caller.
    unsafe {
        write_bytes(
            destination,
            buffer_length,
            source.as_bytes(),
            length_pointer,
        )
    }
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
}
