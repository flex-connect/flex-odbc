//! Diagnostic entrypoints.

use crate::odbc::diag::SQL_STATE_LEN;
use crate::odbc::handles::{self, HandleObject};
use crate::odbc::*;
use crate::platform::encode_ansi;

use super::common::guard_with_handle;
use super::strings::{write_bytes, write_wide_output_string, write_wide_output_string_bytes};

const SQL_DIAG_RETURNCODE: SQLSMALLINT = 1;
const SQL_DIAG_NUMBER: SQLSMALLINT = 2;
const SQL_DIAG_ROW_COUNT: SQLSMALLINT = 3;
const SQL_DIAG_SQLSTATE: SQLSMALLINT = 4;
const SQL_DIAG_NATIVE: SQLSMALLINT = 5;
const SQL_DIAG_MESSAGE_TEXT: SQLSMALLINT = 6;
const SQL_DIAG_CLASS_ORIGIN: SQLSMALLINT = 8;
const SQL_DIAG_COLUMN_NUMBER: SQLSMALLINT = -1247;
const SQL_DIAG_ROW_NUMBER: SQLSMALLINT = -1248;
const SQL_DIAG_CURSOR_ROW_COUNT: SQLSMALLINT = -1249;
const SQL_NO_ROW_NUMBER: SQLLEN = -1;
const SQL_NO_COLUMN_NUMBER: SQLINTEGER = -1;

/// The document ODBC 3.0 names as the class origin when the sidecar does not
/// supply one: class `IM` is `ODBC 3.0` and every other class is `ISO 9075`,
/// including the `01S`/`07S`/`08S`/`21S`/`25S`/`42S` subclasses (their class
/// portion is an Open Group/ISO class). Class `HY` (which covers `HYTxx`) is
/// retained as `ODBC 3.0`; the reference is ambiguous there and the value is a
/// documented deviation.
fn default_class_origin(sql_state: &str) -> &'static str {
    let bytes = sql_state.as_bytes();
    let class = &bytes[..2.min(bytes.len())];
    if class == b"IM" || class == b"HY" {
        "ODBC 3.0"
    } else {
        "ISO 9075"
    }
}

/// The record's class origin, or the derived one when the sidecar left it
/// empty.
fn class_origin(record: &crate::odbc::diag::DiagRecord) -> &str {
    record
        .class_origin
        .as_deref()
        .unwrap_or_else(|| default_class_origin(record.state_str()))
}

#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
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
    super::trace::traced_handle(
        "SQLGetDiagRec",
        handle_type,
        handle,
        || {
            guard_with_handle(handle_type, handle, || {
                let Some(return_code) = with_diags(handle_type, handle, |object| {
                    let diags = object.diags();
                    if rec_number < 1 {
                        return SQL_ERROR;
                    }
                    let Some(record) = diags.record((rec_number - 1) as usize) else {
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
        },
        move || {
            format!(
                "handle_type={handle_type} rec_number={rec_number} sql_state={} native_error={} message_text={} buffer_length={buffer_length} text_length={}",
                super::trace::pointer(sql_state),
                super::trace::pointer(native_error),
                super::trace::pointer(message_text),
                super::trace::pointer(text_length)
            )
        },
    )
}

#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn SQLGetDiagRecW(
    handle_type: SQLSMALLINT,
    handle: SQLHANDLE,
    rec_number: SQLSMALLINT,
    sql_state: *mut SQLWCHAR,
    native_error: *mut SQLINTEGER,
    message_text: *mut SQLWCHAR,
    buffer_length: SQLSMALLINT,
    text_length: *mut SQLSMALLINT,
) -> SQLRETURN {
    super::trace::traced_handle(
        "SQLGetDiagRecW",
        handle_type,
        handle,
        || {
            guard_with_handle(handle_type, handle, || {
                let Some(return_code) = with_diags(handle_type, handle, |object| {
                    let diags = object.diags();
                    if rec_number < 1 {
                        return SQL_ERROR;
                    }
                    let Some(record) = diags.record((rec_number - 1) as usize) else {
                        return SQL_NO_DATA;
                    };

                    if !sql_state.is_null() {
                        // SAFETY: ODBC requires a 6-unit buffer here: five SQLSTATE
                        // characters plus a NUL terminator.
                        unsafe {
                            for (index, byte) in record.sql_state.iter().enumerate() {
                                *sql_state.add(index) = SQLWCHAR::from(*byte);
                            }
                            *sql_state.add(SQL_STATE_LEN) = 0;
                        }
                    }
                    if !native_error.is_null() {
                        // SAFETY: checked non-null above.
                        unsafe { *native_error = record.native_error };
                    }
                    // SAFETY: the caller owns the message buffer.
                    unsafe {
                        write_wide_output_string(
                            message_text,
                            buffer_length,
                            &record.message,
                            text_length,
                        )
                    }
                }) else {
                    return SQL_INVALID_HANDLE;
                };
                return_code
            })
        },
        move || {
            format!(
                "handle_type={handle_type} rec_number={rec_number} sql_state={} native_error={} message_text={} buffer_length={buffer_length} text_length={}",
                super::trace::pointer(sql_state),
                super::trace::pointer(native_error),
                super::trace::pointer(message_text),
                super::trace::pointer(text_length)
            )
        },
    )
}

#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
#[allow(clippy::too_many_lines)]
pub unsafe extern "system" fn SQLGetDiagField(
    handle_type: SQLSMALLINT,
    handle: SQLHANDLE,
    rec_number: SQLSMALLINT,
    diag_identifier: SQLSMALLINT,
    diag_info: SQLPOINTER,
    buffer_length: SQLSMALLINT,
    string_length: *mut SQLSMALLINT,
) -> SQLRETURN {
    super::trace::traced_handle(
        "SQLGetDiagField",
        handle_type,
        handle,
        || {
            guard_with_handle(handle_type, handle, || {
                let Some(return_code) = with_diags(handle_type, handle, |object| {
                    let diags = object.diags();

                    // SAFETY: `diag_info` is interpreted according to the requested
                    // diagnostic field; the Driver Manager guarantees a matching type
                    // and buffer size.
                    unsafe {
                        match diag_identifier {
                            SQL_DIAG_NUMBER => {
                                let Some(count) = diag_info.cast::<SQLINTEGER>().as_mut() else {
                                    return SQL_ERROR;
                                };
                                *count = i32::try_from(diags.len()).unwrap_or(i32::MAX);
                                SQL_SUCCESS
                            }
                            SQL_DIAG_RETURNCODE => {
                                let Some(return_code) = diag_info.cast::<SQLRETURN>().as_mut()
                                else {
                                    return SQL_ERROR;
                                };
                                *return_code = diags.last_return_code();
                                SQL_SUCCESS
                            }
                            SQL_DIAG_CURSOR_ROW_COUNT => {
                                let HandleObject::Stmt(stmt) = object else {
                                    return SQL_ERROR;
                                };
                                let Some(count) = diag_info.cast::<SQLLEN>().as_mut() else {
                                    return SQL_ERROR;
                                };
                                *count = stmt.cursor_row_count();
                                SQL_SUCCESS
                            }
                            SQL_DIAG_ROW_COUNT => {
                                let HandleObject::Stmt(stmt) = object else {
                                    return SQL_ERROR;
                                };
                                let Some(count) = diag_info.cast::<SQLLEN>().as_mut() else {
                                    return SQL_ERROR;
                                };
                                let Some(value) = stmt.diag_row_count() else {
                                    return SQL_ERROR;
                                };
                                *count = value;
                                SQL_SUCCESS
                            }
                            _ => {
                                if rec_number < 1 {
                                    return SQL_ERROR;
                                }
                                let Some(record) = diags.record((rec_number - 1) as usize) else {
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
                                        let Some(native) = diag_info.cast::<SQLINTEGER>().as_mut()
                                        else {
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
                                    SQL_DIAG_CLASS_ORIGIN => {
                                        let origin = encode_ansi(class_origin(&record));
                                        write_bytes(
                                            diag_info.cast::<SQLCHAR>(),
                                            buffer_length,
                                            &origin,
                                            string_length,
                                        )
                                    }
                                    SQL_DIAG_ROW_NUMBER => {
                                        let Some(row) = diag_info.cast::<SQLLEN>().as_mut() else {
                                            return SQL_ERROR;
                                        };
                                        *row = if record.row_number == 0 {
                                            SQL_NO_ROW_NUMBER
                                        } else {
                                            SQLLEN::try_from(record.row_number)
                                                .unwrap_or(SQL_NO_ROW_NUMBER)
                                        };
                                        SQL_SUCCESS
                                    }
                                    SQL_DIAG_COLUMN_NUMBER => {
                                        let Some(column) = diag_info.cast::<SQLINTEGER>().as_mut()
                                        else {
                                            return SQL_ERROR;
                                        };
                                        *column = if record.column_number == 0 {
                                            SQL_NO_COLUMN_NUMBER
                                        } else {
                                            record.column_number
                                        };
                                        SQL_SUCCESS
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
        },
        move || {
            format!(
                "handle_type={handle_type} rec_number={rec_number} diag_identifier={diag_identifier} diag_info={} buffer_length={buffer_length} string_length={}",
                super::trace::pointer(diag_info),
                super::trace::pointer(string_length)
            )
        },
    )
}

#[cfg_attr(feature = "driver-exports", unsafe(no_mangle))]
pub unsafe extern "system" fn SQLGetDiagFieldW(
    handle_type: SQLSMALLINT,
    handle: SQLHANDLE,
    rec_number: SQLSMALLINT,
    diag_identifier: SQLSMALLINT,
    diag_info: SQLPOINTER,
    buffer_length: SQLSMALLINT,
    string_length: *mut SQLSMALLINT,
) -> SQLRETURN {
    super::trace::traced_handle(
        "SQLGetDiagFieldW",
        handle_type,
        handle,
        || {
            guard_with_handle(handle_type, handle, || {
                let Some(return_code) = with_diags(handle_type, handle, |object| {
                    get_diag_field_w(
                        object,
                        rec_number,
                        diag_identifier,
                        diag_info,
                        buffer_length,
                        string_length,
                    )
                }) else {
                    return SQL_INVALID_HANDLE;
                };
                return_code
            })
        },
        move || {
            format!(
                "handle_type={handle_type} rec_number={rec_number} diag_identifier={diag_identifier} diag_info={} buffer_length={buffer_length} string_length={}",
                super::trace::pointer(diag_info),
                super::trace::pointer(string_length)
            )
        },
    )
}

fn get_diag_field_w(
    object: &HandleObject,
    rec_number: SQLSMALLINT,
    diag_identifier: SQLSMALLINT,
    diag_info: SQLPOINTER,
    buffer_length: SQLSMALLINT,
    string_length: *mut SQLSMALLINT,
) -> SQLRETURN {
    let diags = object.diags();

    // SAFETY: `diag_info` is interpreted according to the requested
    // diagnostic field; the Driver Manager guarantees a matching type
    // and buffer size.
    unsafe {
        match diag_identifier {
            SQL_DIAG_NUMBER => {
                let Some(count) = diag_info.cast::<SQLINTEGER>().as_mut() else {
                    return SQL_ERROR;
                };
                *count = i32::try_from(diags.len()).unwrap_or(i32::MAX);
                SQL_SUCCESS
            }
            SQL_DIAG_RETURNCODE => {
                let Some(return_code) = diag_info.cast::<SQLRETURN>().as_mut() else {
                    return SQL_ERROR;
                };
                *return_code = diags.last_return_code();
                SQL_SUCCESS
            }
            SQL_DIAG_CURSOR_ROW_COUNT => {
                let HandleObject::Stmt(stmt) = object else {
                    return SQL_ERROR;
                };
                let Some(count) = diag_info.cast::<SQLLEN>().as_mut() else {
                    return SQL_ERROR;
                };
                *count = stmt.cursor_row_count();
                SQL_SUCCESS
            }
            SQL_DIAG_ROW_COUNT => {
                let HandleObject::Stmt(stmt) = object else {
                    return SQL_ERROR;
                };
                let Some(count) = diag_info.cast::<SQLLEN>().as_mut() else {
                    return SQL_ERROR;
                };
                let Some(value) = stmt.diag_row_count() else {
                    return SQL_ERROR;
                };
                *count = value;
                SQL_SUCCESS
            }
            _ => {
                if rec_number < 1 {
                    return SQL_ERROR;
                }
                let Some(record) = diags.record((rec_number - 1) as usize) else {
                    return SQL_NO_DATA;
                };
                match diag_identifier {
                    SQL_DIAG_SQLSTATE => {
                        // Widen the five stored bytes verbatim; a NUL
                        // pad byte becomes a NUL unit.
                        let state: String = record
                            .sql_state
                            .iter()
                            .map(|&byte| char::from(byte))
                            .collect();
                        write_wide_output_string_bytes(
                            diag_info.cast::<SQLWCHAR>(),
                            buffer_length,
                            &state,
                            string_length,
                        )
                    }
                    SQL_DIAG_NATIVE => {
                        let Some(native) = diag_info.cast::<SQLINTEGER>().as_mut() else {
                            return SQL_ERROR;
                        };
                        *native = record.native_error;
                        SQL_SUCCESS
                    }
                    SQL_DIAG_MESSAGE_TEXT => write_wide_output_string_bytes(
                        diag_info.cast::<SQLWCHAR>(),
                        buffer_length,
                        &record.message,
                        string_length,
                    ),
                    SQL_DIAG_CLASS_ORIGIN => write_wide_output_string_bytes(
                        diag_info.cast::<SQLWCHAR>(),
                        buffer_length,
                        class_origin(&record),
                        string_length,
                    ),
                    SQL_DIAG_ROW_NUMBER => {
                        let Some(row) = diag_info.cast::<SQLLEN>().as_mut() else {
                            return SQL_ERROR;
                        };
                        *row = if record.row_number == 0 {
                            SQL_NO_ROW_NUMBER
                        } else {
                            SQLLEN::try_from(record.row_number).unwrap_or(SQL_NO_ROW_NUMBER)
                        };
                        SQL_SUCCESS
                    }
                    SQL_DIAG_COLUMN_NUMBER => {
                        let Some(column) = diag_info.cast::<SQLINTEGER>().as_mut() else {
                            return SQL_ERROR;
                        };
                        *column = if record.column_number == 0 {
                            SQL_NO_COLUMN_NUMBER
                        } else {
                            record.column_number
                        };
                        SQL_SUCCESS
                    }
                    _ => SQL_ERROR,
                }
            }
        }
    }
}

fn with_diags<T>(
    handle_type: SQLSMALLINT,
    handle: SQLHANDLE,
    use_object: impl FnOnce(&HandleObject) -> T,
) -> Option<T> {
    let id = handles::from_handle(handle)?;
    let object: HandleObject = handles::get(id)?;
    match (handle_type, &object) {
        (SQL_HANDLE_ENV, HandleObject::Env(_))
        | (SQL_HANDLE_DBC, HandleObject::Dbc(_))
        | (SQL_HANDLE_STMT, HandleObject::Stmt(_))
        | (SQL_HANDLE_DESC, HandleObject::Desc(_)) => Some(use_object(&object)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diag_rec_rejects_record_zero() {
        let env = handles::alloc_env();
        // SAFETY: the handle is valid; null output pointers are allowed here
        // because the call fails before they are used.
        unsafe {
            assert_eq!(
                SQLGetDiagRec(
                    SQL_HANDLE_ENV,
                    handles::to_handle(env.get()),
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
            handles::free(SQL_HANDLE_ENV, handles::to_handle(env.get())),
            SQL_SUCCESS
        );
    }

    #[test]
    fn diag_field_reads_number_state_and_message() {
        let env = handles::alloc_env();
        let handle = handles::to_handle(env.get());
        let env_object = handles::get_env(env).expect("env");
        env_object.diags().set("28000", 7, "login failed");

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

    /// A host-only DBC whose connect failed because its environment could not
    /// load the driver configuration.
    fn dbc_with_config_failure() -> (handles::EnvId, handles::DbcId) {
        use crate::odbc::connect;
        let env_id = handles::alloc_env();
        let env = handles::get_env(env_id).expect("env");
        env.record_config_failure(&crate::error::ConfigError::NotFound {
            key: r"HKLM\SOFTWARE\ODBC\ODBCINST.INI\flex-odbc".to_owned(),
        });
        let dbc_id = handles::alloc_dbc(env_id, handles::WireConnId::new(0)).expect("dbc");
        let dbc = handles::get_dbc(dbc_id).expect("dbc");
        let (return_code, _) = connect::connect(&dbc, "DSN=missing", false);
        assert_eq!(return_code, SQL_ERROR);
        (env_id, dbc_id)
    }

    #[test]
    fn get_diag_rec_reads_config_failure() {
        let (env_id, dbc_id) = dbc_with_config_failure();
        let dbc = handles::get_dbc(dbc_id).expect("dbc");
        let message = dbc.diags().records()[0].message.clone();

        let mut state = [0u8; 6];
        let mut native: SQLINTEGER = -1;
        let mut text = [0u8; 128];
        let mut length: SQLSMALLINT = 0;
        // SAFETY: buffers are sized and the handle is live.
        assert_eq!(
            unsafe {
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
            },
            SQL_SUCCESS
        );
        assert_eq!(&state[..5], b"IM002");
        assert_eq!(native, 0);
        assert_eq!(length as usize, message.len());
        assert!(message.contains("flex-odbc"), "{message}");

        // SAFETY: a record past the end writes nothing.
        assert_eq!(
            unsafe {
                SQLGetDiagRec(
                    SQL_HANDLE_DBC,
                    handles::to_handle(dbc_id.get()),
                    2,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    0,
                    std::ptr::null_mut(),
                )
            },
            SQL_NO_DATA
        );

        assert_eq!(
            handles::free(SQL_HANDLE_DBC, handles::to_handle(dbc_id.get())),
            SQL_SUCCESS
        );
        assert_eq!(
            handles::free(SQL_HANDLE_ENV, handles::to_handle(env_id.get())),
            SQL_SUCCESS
        );
    }

    #[test]
    fn get_diag_recw_reads_config_failure() {
        let (env_id, dbc_id) = dbc_with_config_failure();
        let dbc = handles::get_dbc(dbc_id).expect("dbc");
        let message = dbc.diags().records()[0].message.clone();

        let mut state = [0u16; 6];
        let mut native: SQLINTEGER = -1;
        let mut text = [0u16; 128];
        let mut length: SQLSMALLINT = 0;
        // SAFETY: buffers are sized and the handle is live.
        assert_eq!(
            unsafe {
                SQLGetDiagRecW(
                    SQL_HANDLE_DBC,
                    handles::to_handle(dbc_id.get()),
                    1,
                    state.as_mut_ptr(),
                    &mut native,
                    text.as_mut_ptr(),
                    text.len() as SQLSMALLINT,
                    &mut length,
                )
            },
            SQL_SUCCESS
        );
        let state: String = state[..5]
            .iter()
            .map(|unit| char::from_u32(u32::from(*unit)).unwrap_or('\u{fffd}'))
            .collect();
        assert_eq!(state, "IM002");
        assert_eq!(native, 0);
        let text = String::from_utf16(&text[..length as usize]).expect("UTF-16");
        assert_eq!(text, message);

        assert_eq!(
            handles::free(SQL_HANDLE_DBC, handles::to_handle(dbc_id.get())),
            SQL_SUCCESS
        );
        assert_eq!(
            handles::free(SQL_HANDLE_ENV, handles::to_handle(env_id.get())),
            SQL_SUCCESS
        );
    }

    #[test]
    fn class_origin_defaults_follow_the_sqlstate_class() {
        assert_eq!(default_class_origin("IM001"), "ODBC 3.0");
        // Class HY, including the HYTxx subclasses, is retained as ODBC 3.0
        // (documented deviation).
        assert_eq!(default_class_origin("HY000"), "ODBC 3.0");
        assert_eq!(default_class_origin("HYT00"), "ODBC 3.0");
        // The ODBC subclasses belong to an ISO class, so the class origin is
        // ISO 9075.
        assert_eq!(default_class_origin("01S02"), "ISO 9075");
        assert_eq!(default_class_origin("42S02"), "ISO 9075");
        assert_eq!(default_class_origin("22003"), "ISO 9075");
        assert_eq!(default_class_origin("01004"), "ISO 9075");
    }

    #[test]
    fn class_origin_uses_an_explicit_record_value() {
        use crate::odbc::diag::DiagRecord;

        let mut explicit = DiagRecord::new("22003", 0, "explicit");
        explicit.class_origin = Some("custom".to_owned());
        assert_eq!(class_origin(&explicit), "custom");
        let derived = DiagRecord::new("22003", 0, "derived");
        assert_eq!(class_origin(&derived), "ISO 9075");
    }

    #[test]
    fn diag_field_reads_row_column_and_class_origin() {
        use crate::odbc::diag::DiagRecord;
        use flex_odbc_proto::Diagnostic;

        let env = handles::alloc_env();
        let handle = handles::to_handle(env.get());
        let env_object = handles::get_env(env).expect("env");
        env_object.diags().set_reply(
            &[Diagnostic {
                sql_state: "22003".to_owned(),
                native_error: 208,
                message: "numeric value out of range".to_owned(),
                row_number: 3,
                column_number: 2,
                class_origin: String::new(),
            }],
            DiagRecord::new("HY000", 0, "fallback"),
            SQL_SUCCESS_WITH_INFO,
        );

        let mut row: SQLLEN = 0;
        let mut column: SQLINTEGER = 0;
        let mut origin = [0u8; 16];
        let mut length: SQLSMALLINT = 0;
        // SAFETY: each buffer is sized for the field it receives and the
        // handle is live.
        unsafe {
            assert_eq!(
                SQLGetDiagField(
                    SQL_HANDLE_ENV,
                    handle,
                    1,
                    SQL_DIAG_ROW_NUMBER,
                    (&mut row as *mut SQLLEN).cast(),
                    0,
                    std::ptr::null_mut(),
                ),
                SQL_SUCCESS
            );
            assert_eq!(
                SQLGetDiagField(
                    SQL_HANDLE_ENV,
                    handle,
                    1,
                    SQL_DIAG_COLUMN_NUMBER,
                    (&mut column as *mut SQLINTEGER).cast(),
                    0,
                    std::ptr::null_mut(),
                ),
                SQL_SUCCESS
            );
            assert_eq!(
                SQLGetDiagField(
                    SQL_HANDLE_ENV,
                    handle,
                    1,
                    SQL_DIAG_CLASS_ORIGIN,
                    origin.as_mut_ptr().cast(),
                    origin.len() as SQLSMALLINT,
                    &mut length,
                ),
                SQL_SUCCESS
            );
        }
        assert_eq!(row, 3);
        assert_eq!(column, 2);
        assert_eq!(length as usize, "ISO 9075".len());
        assert_eq!(&origin[..length as usize], b"ISO 9075");

        // A record with no association reports the SQL_NO_* sentinels, and an
        // explicit class origin is passed through.
        env_object.diags().set_reply(
            &[Diagnostic {
                sql_state: "HY000".to_owned(),
                native_error: 0,
                message: "failure".to_owned(),
                row_number: 0,
                column_number: 0,
                class_origin: "ISO 9075".to_owned(),
            }],
            DiagRecord::new("HY000", 0, "fallback"),
            SQL_ERROR,
        );
        // SAFETY: as above.
        unsafe {
            assert_eq!(
                SQLGetDiagField(
                    SQL_HANDLE_ENV,
                    handle,
                    1,
                    SQL_DIAG_ROW_NUMBER,
                    (&mut row as *mut SQLLEN).cast(),
                    0,
                    std::ptr::null_mut(),
                ),
                SQL_SUCCESS
            );
            assert_eq!(
                SQLGetDiagField(
                    SQL_HANDLE_ENV,
                    handle,
                    1,
                    SQL_DIAG_COLUMN_NUMBER,
                    (&mut column as *mut SQLINTEGER).cast(),
                    0,
                    std::ptr::null_mut(),
                ),
                SQL_SUCCESS
            );
            assert_eq!(
                SQLGetDiagField(
                    SQL_HANDLE_ENV,
                    handle,
                    1,
                    SQL_DIAG_CLASS_ORIGIN,
                    origin.as_mut_ptr().cast(),
                    origin.len() as SQLSMALLINT,
                    &mut length,
                ),
                SQL_SUCCESS
            );
        }
        assert_eq!(row, SQL_NO_ROW_NUMBER);
        assert_eq!(column, SQL_NO_COLUMN_NUMBER);
        assert_eq!(&origin[..length as usize], b"ISO 9075");

        assert_eq!(handles::free(SQL_HANDLE_ENV, handle), SQL_SUCCESS);
    }

    #[test]
    fn cursor_row_count_is_a_statement_header_field() {
        let env = handles::alloc_env();
        let dbc = handles::alloc_dbc(env, handles::WireConnId::new(1)).expect("dbc");
        let stmt = handles::alloc_stmt(dbc).expect("stmt");

        // A statement before execute reports the driver-defined unknown value,
        // and the header field ignores RecNumber and BufferLength.
        for rec_number in [0, 1, -5] {
            for buffer_length in [-1, 0, 8] {
                let mut value: SQLLEN = 0;
                // SAFETY: the buffer is sized for the SQLLEN field.
                assert_eq!(
                    unsafe {
                        SQLGetDiagField(
                            SQL_HANDLE_STMT,
                            handles::to_handle(stmt.get()),
                            rec_number,
                            SQL_DIAG_CURSOR_ROW_COUNT,
                            (&mut value as *mut SQLLEN).cast(),
                            buffer_length,
                            std::ptr::null_mut(),
                        )
                    },
                    SQL_SUCCESS
                );
                assert_eq!(value, -1);
            }
        }
        let mut value: SQLLEN = 0;
        // SAFETY: the buffer is sized for the SQLLEN field.
        assert_eq!(
            unsafe {
                SQLGetDiagFieldW(
                    SQL_HANDLE_STMT,
                    handles::to_handle(stmt.get()),
                    0,
                    SQL_DIAG_CURSOR_ROW_COUNT,
                    (&mut value as *mut SQLLEN).cast(),
                    0,
                    std::ptr::null_mut(),
                )
            },
            SQL_SUCCESS
        );
        assert_eq!(value, -1);

        // A null integer pointer is an error, and a non-statement handle is
        // SQL_ERROR (the reference's verbatim condition).
        // SAFETY: a null pointer is deliberately passed.
        assert_eq!(
            unsafe {
                SQLGetDiagField(
                    SQL_HANDLE_STMT,
                    handles::to_handle(stmt.get()),
                    0,
                    SQL_DIAG_CURSOR_ROW_COUNT,
                    std::ptr::null_mut(),
                    0,
                    std::ptr::null_mut(),
                )
            },
            SQL_ERROR
        );
        // SAFETY: the buffer is sized for the SQLLEN field.
        assert_eq!(
            unsafe {
                SQLGetDiagField(
                    SQL_HANDLE_ENV,
                    handles::to_handle(env.get()),
                    0,
                    SQL_DIAG_CURSOR_ROW_COUNT,
                    (&mut value as *mut SQLLEN).cast(),
                    0,
                    std::ptr::null_mut(),
                )
            },
            SQL_ERROR
        );

        assert_eq!(
            handles::free(SQL_HANDLE_STMT, handles::to_handle(stmt.get())),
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
}
