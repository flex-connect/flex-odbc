//! Diagnostic entrypoints.

use crate::odbc::diag::{DiagOrigin, DiagRecord, SQL_STATE_LEN};
use crate::odbc::handles::{self, HandleObject};
use crate::odbc::*;
use crate::platform::encode_ansi;

use super::common::{DbcCtx, DescCtx, EnvCtx, StmtCtx, guard_with_handle};
use super::strings::{
    write_bytes, write_output_string_whole_chars_short, write_wide_output_string,
    write_wide_output_string_bytes,
};

const MESSAGE_PREFIX: &str = "[Flex Connect][flex-odbc]";

const SQL_DIAG_RETURNCODE: SQLSMALLINT = 1;
const SQL_DIAG_NUMBER: SQLSMALLINT = 2;
const SQL_DIAG_ROW_COUNT: SQLSMALLINT = 3;
const SQL_DIAG_SQLSTATE: SQLSMALLINT = 4;
const SQL_DIAG_NATIVE: SQLSMALLINT = 5;
const SQL_DIAG_MESSAGE_TEXT: SQLSMALLINT = 6;
const SQL_DIAG_DYNAMIC_FUNCTION: SQLSMALLINT = 7;
const SQL_DIAG_CLASS_ORIGIN: SQLSMALLINT = 8;
const SQL_DIAG_SUBCLASS_ORIGIN: SQLSMALLINT = 9;
const SQL_DIAG_CONNECTION_NAME: SQLSMALLINT = 10;
const SQL_DIAG_SERVER_NAME: SQLSMALLINT = 11;
const SQL_DIAG_DYNAMIC_FUNCTION_CODE: SQLSMALLINT = 12;
const SQL_DIAG_COLUMN_NUMBER: SQLSMALLINT = -1247;
const SQL_DIAG_ROW_NUMBER: SQLSMALLINT = -1248;
const SQL_DIAG_CURSOR_ROW_COUNT: SQLSMALLINT = -1249;
const SQL_DIAG_UNKNOWN_STATEMENT: SQLINTEGER = 0;
const SQL_NO_ROW_NUMBER: SQLLEN = -1;
const SQL_NO_COLUMN_NUMBER: SQLINTEGER = -1;

/// The reference's explicit list of SQLSTATEs whose subclass origin is
/// `"ODBC 3.0"`; every other SQLSTATE is `"ISO 9075"`. `IM009` is not in the
/// list.
const ODBC_SUBCLASS_ORIGIN_STATES: [&str; 42] = [
    "01S00", "01S01", "01S02", "01S06", "01S07", "07S01", "08S01", "21S01", "21S02", "25S01",
    "25S02", "25S03", "42S01", "42S02", "42S11", "42S12", "42S21", "42S22", "HY095", "HY097",
    "HY098", "HY099", "HY100", "HY101", "HY105", "HY107", "HY109", "HY110", "HY111", "HYT00",
    "HYT01", "IM001", "IM002", "IM003", "IM004", "IM005", "IM006", "IM007", "IM008", "IM010",
    "IM011", "IM012",
];

/// The record's subclass origin, derived from its trimmed five-character
/// SQLSTATE with an exact, case-sensitive match against the reference list.
fn subclass_origin(record: &crate::odbc::diag::DiagRecord) -> &'static str {
    if ODBC_SUBCLASS_ORIGIN_STATES.contains(&record.state_str()) {
        "ODBC 3.0"
    } else {
        "ISO 9075"
    }
}

/// Whether `identifier` is one of the ODBC 3.5 diagnostic fields this host
/// recognizes. An identifier outside the set is `SQL_ERROR`.
fn is_defined_diag_identifier(identifier: SQLSMALLINT) -> bool {
    matches!(
        identifier,
        SQL_DIAG_RETURNCODE
            | SQL_DIAG_NUMBER
            | SQL_DIAG_ROW_COUNT
            | SQL_DIAG_SQLSTATE
            | SQL_DIAG_NATIVE
            | SQL_DIAG_MESSAGE_TEXT
            | SQL_DIAG_DYNAMIC_FUNCTION
            | SQL_DIAG_CLASS_ORIGIN
            | SQL_DIAG_SUBCLASS_ORIGIN
            | SQL_DIAG_CONNECTION_NAME
            | SQL_DIAG_SERVER_NAME
            | SQL_DIAG_DYNAMIC_FUNCTION_CODE
            | SQL_DIAG_COLUMN_NUMBER
            | SQL_DIAG_ROW_NUMBER
            | SQL_DIAG_CURSOR_ROW_COUNT
    )
}

/// The connection that owns `object`, when it has one. An environment handle
/// has no connection; a statement or descriptor inherits its connection.
fn owning_connection(object: &HandleObject) -> Option<std::sync::Arc<handles::Connection>> {
    match object {
        HandleObject::Env(_) => None,
        HandleObject::Dbc(dbc) => Some(std::sync::Arc::clone(dbc)),
        HandleObject::Stmt(stmt) => Some(std::sync::Arc::clone(stmt.connection())),
        HandleObject::Desc(desc) => match desc.parent() {
            handles::DescriptorParent::Connection(dbc) => Some(std::sync::Arc::clone(&dbc)),
            handles::DescriptorParent::Statement(stmt_id) => {
                match StmtCtx::resolve(handles::to_handle(stmt_id.get())) {
                    Ok(ctx) => Some(ctx.dbc),
                    Err(_) => None,
                }
            }
        },
    }
}

/// The connection name and server name a handle's diagnostic records relate
/// to. An environment handle has no connection; a statement or descriptor
/// inherits its connection's identity.
fn connection_identity(object: &HandleObject) -> (String, String) {
    match owning_connection(object) {
        Some(dbc) => (dbc.connection_name(), dbc.server_name()),
        None => (String::new(), String::new()),
    }
}

/// The diagnostic message text composed with its origin prefix at read time.
fn composed_message(object: &HandleObject, record: &DiagRecord) -> String {
    if record.origin == DiagOrigin::Sidecar
        && let Some(dbc) = owning_connection(object)
        && let Some(name) = dbc.cached_dbms_name()
        && !name.is_empty()
    {
        format!("{MESSAGE_PREFIX}[{name}]{}", record.message)
    } else {
        format!("{MESSAGE_PREFIX}{}", record.message)
    }
}

/// The document ODBC 3.0 names as the class origin when the sidecar does not
/// supply one (ADR 0035): `"ODBC 3.0"` only for class `IM` (the ODBC-specific
/// SQLSTATEs); every other class is `"ISO 9075"`, including class `HY` and the
/// `HYTxx` subclasses (ISO/IEC 9075-3 SQL/CLI subclause 5.3.7 defines class
/// `HY` as "CLI-specific condition") and the `01S`/`07S`/`08S`/`21S`/`25S`/`42S`
/// subclasses (their class portion is an Open Group/ISO class).
fn default_class_origin(sql_state: &str) -> &'static str {
    let bytes = sql_state.as_bytes();
    let class = &bytes[..2.min(bytes.len())];
    if class == b"IM" {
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
                        // SAFETY: checked non-null above; unaligned writes
                        // tolerate a buffer that is not naturally aligned.
                        unsafe { native_error.write_unaligned(record.native_error) };
                    }
                    let message = composed_message(object, &record);
                    // SAFETY: the caller owns the message buffer.
                    unsafe {
                        write_output_string_whole_chars_short(
                            message_text,
                            buffer_length,
                            &message,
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
                                sql_state.add(index).write_unaligned(SQLWCHAR::from(*byte));
                            }
                            sql_state.add(SQL_STATE_LEN).write_unaligned(0);
                        }
                    }
                    if !native_error.is_null() {
                        // SAFETY: checked non-null above; unaligned writes
                        // tolerate a buffer that is not naturally aligned.
                        unsafe { native_error.write_unaligned(record.native_error) };
                    }
                    let message = composed_message(object, &record);
                    // SAFETY: the caller owns the message buffer.
                    unsafe {
                        write_wide_output_string(message_text, buffer_length, &message, text_length)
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
                    get_diag_field(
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

/// Write a diagnostic integer field through an application pointer.
///
/// A null pointer is `SQL_ERROR`, matching the previous `.as_mut()` path.
unsafe fn write_diag_info<T: Copy>(diag_info: SQLPOINTER, value: T) -> SQLRETURN {
    if diag_info.is_null() {
        SQL_ERROR
    } else {
        // SAFETY: non-null; the Driver Manager supplies a buffer of `T`'s
        // size. Unaligned writes tolerate a buffer that is not naturally
        // aligned.
        unsafe {
            diag_info.cast::<T>().write_unaligned(value);
        }
        SQL_SUCCESS
    }
}

fn get_diag_field(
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
                write_diag_info(diag_info, i32::try_from(diags.len()).unwrap_or(i32::MAX))
            }
            SQL_DIAG_RETURNCODE => write_diag_info(diag_info, diags.last_return_code()),
            SQL_DIAG_CURSOR_ROW_COUNT => {
                let HandleObject::Stmt(stmt) = object else {
                    return SQL_ERROR;
                };
                write_diag_info(diag_info, stmt.cursor_row_count())
            }
            SQL_DIAG_ROW_COUNT => {
                let HandleObject::Stmt(stmt) = object else {
                    return SQL_ERROR;
                };
                if diag_info.is_null() {
                    return SQL_ERROR;
                }
                let Some(value) = stmt.diag_row_count() else {
                    return SQL_ERROR;
                };
                write_diag_info(diag_info, value)
            }
            SQL_DIAG_DYNAMIC_FUNCTION => {
                let HandleObject::Stmt(_) = object else {
                    return SQL_ERROR;
                };
                write_bytes(
                    diag_info.cast::<SQLCHAR>(),
                    buffer_length,
                    b"",
                    string_length,
                )
            }
            SQL_DIAG_DYNAMIC_FUNCTION_CODE => {
                let HandleObject::Stmt(_) = object else {
                    return SQL_ERROR;
                };
                write_diag_info(diag_info, SQL_DIAG_UNKNOWN_STATEMENT)
            }
            _ => {
                if !is_defined_diag_identifier(diag_identifier) {
                    return SQL_ERROR;
                }
                if rec_number < 1 {
                    return SQL_ERROR;
                }
                let Some(record) = diags.record((rec_number - 1) as usize) else {
                    return SQL_NO_DATA;
                };
                get_diag_field_record(
                    object,
                    &record,
                    diag_identifier,
                    diag_info,
                    buffer_length,
                    string_length,
                )
            }
        }
    }
}

fn get_diag_field_record(
    object: &HandleObject,
    record: &DiagRecord,
    diag_identifier: SQLSMALLINT,
    diag_info: SQLPOINTER,
    buffer_length: SQLSMALLINT,
    string_length: *mut SQLSMALLINT,
) -> SQLRETURN {
    // SAFETY: `diag_info` is interpreted according to the requested
    // diagnostic field; the Driver Manager guarantees a matching type
    // and buffer size.
    unsafe {
        match diag_identifier {
            SQL_DIAG_SQLSTATE => {
                if buffer_length < 0 {
                    return SQL_ERROR;
                }
                if !string_length.is_null() {
                    string_length.write_unaligned(SQL_STATE_LEN as SQLSMALLINT);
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
            SQL_DIAG_NATIVE => write_diag_info(diag_info, record.native_error),
            SQL_DIAG_MESSAGE_TEXT => {
                let message = composed_message(object, record);
                write_output_string_whole_chars_short(
                    diag_info.cast::<SQLCHAR>(),
                    buffer_length,
                    &message,
                    string_length,
                )
            }
            SQL_DIAG_CLASS_ORIGIN => {
                let origin = encode_ansi(class_origin(record));
                write_bytes(
                    diag_info.cast::<SQLCHAR>(),
                    buffer_length,
                    &origin,
                    string_length,
                )
            }
            SQL_DIAG_SUBCLASS_ORIGIN => {
                let origin = encode_ansi(subclass_origin(record));
                write_bytes(
                    diag_info.cast::<SQLCHAR>(),
                    buffer_length,
                    &origin,
                    string_length,
                )
            }
            SQL_DIAG_CONNECTION_NAME => {
                let (name, _) = connection_identity(object);
                let name = encode_ansi(&name);
                write_bytes(
                    diag_info.cast::<SQLCHAR>(),
                    buffer_length,
                    &name,
                    string_length,
                )
            }
            SQL_DIAG_SERVER_NAME => {
                let (_, server_name) = connection_identity(object);
                let server_name = encode_ansi(&server_name);
                write_bytes(
                    diag_info.cast::<SQLCHAR>(),
                    buffer_length,
                    &server_name,
                    string_length,
                )
            }
            SQL_DIAG_ROW_NUMBER | SQL_DIAG_COLUMN_NUMBER => {
                get_diag_field_record_row_column(record, diag_identifier, diag_info)
            }
            _ => SQL_ERROR,
        }
    }
}

fn get_diag_field_record_row_column(
    record: &DiagRecord,
    diag_identifier: SQLSMALLINT,
    diag_info: SQLPOINTER,
) -> SQLRETURN {
    // SAFETY: `diag_info` is interpreted according to the requested
    // diagnostic field; the Driver Manager guarantees a matching type
    // and buffer size.
    unsafe {
        match diag_identifier {
            SQL_DIAG_ROW_NUMBER => write_diag_info(
                diag_info,
                if record.row_number == 0 {
                    SQL_NO_ROW_NUMBER
                } else {
                    SQLLEN::try_from(record.row_number).unwrap_or(SQL_NO_ROW_NUMBER)
                },
            ),
            SQL_DIAG_COLUMN_NUMBER => write_diag_info(
                diag_info,
                if record.column_number == 0 {
                    SQL_NO_COLUMN_NUMBER
                } else {
                    record.column_number
                },
            ),
            _ => SQL_ERROR,
        }
    }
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
                write_diag_info(diag_info, i32::try_from(diags.len()).unwrap_or(i32::MAX))
            }
            SQL_DIAG_RETURNCODE => write_diag_info(diag_info, diags.last_return_code()),
            SQL_DIAG_CURSOR_ROW_COUNT => {
                let HandleObject::Stmt(stmt) = object else {
                    return SQL_ERROR;
                };
                write_diag_info(diag_info, stmt.cursor_row_count())
            }
            SQL_DIAG_ROW_COUNT => {
                let HandleObject::Stmt(stmt) = object else {
                    return SQL_ERROR;
                };
                if diag_info.is_null() {
                    return SQL_ERROR;
                }
                let Some(value) = stmt.diag_row_count() else {
                    return SQL_ERROR;
                };
                write_diag_info(diag_info, value)
            }
            SQL_DIAG_DYNAMIC_FUNCTION => {
                let HandleObject::Stmt(_) = object else {
                    return SQL_ERROR;
                };
                write_wide_output_string_bytes(
                    diag_info.cast::<SQLWCHAR>(),
                    buffer_length,
                    "",
                    string_length,
                )
            }
            SQL_DIAG_DYNAMIC_FUNCTION_CODE => {
                let HandleObject::Stmt(_) = object else {
                    return SQL_ERROR;
                };
                write_diag_info(diag_info, SQL_DIAG_UNKNOWN_STATEMENT)
            }
            _ => {
                if !is_defined_diag_identifier(diag_identifier) {
                    return SQL_ERROR;
                }
                if rec_number < 1 {
                    return SQL_ERROR;
                }
                let Some(record) = diags.record((rec_number - 1) as usize) else {
                    return SQL_NO_DATA;
                };
                get_diag_field_w_record(
                    object,
                    &record,
                    diag_identifier,
                    diag_info,
                    buffer_length,
                    string_length,
                )
            }
        }
    }
}

fn get_diag_field_w_record(
    object: &HandleObject,
    record: &DiagRecord,
    diag_identifier: SQLSMALLINT,
    diag_info: SQLPOINTER,
    buffer_length: SQLSMALLINT,
    string_length: *mut SQLSMALLINT,
) -> SQLRETURN {
    // SAFETY: `diag_info` is interpreted according to the requested
    // diagnostic field; the Driver Manager guarantees a matching type
    // and buffer size.
    unsafe {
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
            SQL_DIAG_NATIVE => write_diag_info(diag_info, record.native_error),
            SQL_DIAG_MESSAGE_TEXT => {
                let message = composed_message(object, record);
                write_wide_output_string_bytes(
                    diag_info.cast::<SQLWCHAR>(),
                    buffer_length,
                    &message,
                    string_length,
                )
            }
            SQL_DIAG_CLASS_ORIGIN => write_wide_output_string_bytes(
                diag_info.cast::<SQLWCHAR>(),
                buffer_length,
                class_origin(record),
                string_length,
            ),
            SQL_DIAG_SUBCLASS_ORIGIN => write_wide_output_string_bytes(
                diag_info.cast::<SQLWCHAR>(),
                buffer_length,
                subclass_origin(record),
                string_length,
            ),
            SQL_DIAG_CONNECTION_NAME => {
                let (name, _) = connection_identity(object);
                write_wide_output_string_bytes(
                    diag_info.cast::<SQLWCHAR>(),
                    buffer_length,
                    &name,
                    string_length,
                )
            }
            SQL_DIAG_SERVER_NAME => {
                let (_, server_name) = connection_identity(object);
                write_wide_output_string_bytes(
                    diag_info.cast::<SQLWCHAR>(),
                    buffer_length,
                    &server_name,
                    string_length,
                )
            }
            SQL_DIAG_ROW_NUMBER => write_diag_info(
                diag_info,
                if record.row_number == 0 {
                    SQL_NO_ROW_NUMBER
                } else {
                    SQLLEN::try_from(record.row_number).unwrap_or(SQL_NO_ROW_NUMBER)
                },
            ),
            SQL_DIAG_COLUMN_NUMBER => write_diag_info(
                diag_info,
                if record.column_number == 0 {
                    SQL_NO_COLUMN_NUMBER
                } else {
                    record.column_number
                },
            ),
            _ => SQL_ERROR,
        }
    }
}

fn with_diags<T>(
    handle_type: SQLSMALLINT,
    handle: SQLHANDLE,
    use_object: impl FnOnce(&HandleObject) -> T,
) -> Option<T> {
    let object = match handle_type {
        SQL_HANDLE_ENV => HandleObject::Env(EnvCtx::resolve(handle).ok()?.env),
        SQL_HANDLE_DBC => HandleObject::Dbc(DbcCtx::resolve(handle).ok()?.dbc),
        SQL_HANDLE_STMT => HandleObject::Stmt(StmtCtx::resolve(handle).ok()?.stmt),
        SQL_HANDLE_DESC => HandleObject::Desc(DescCtx::resolve(handle).ok()?.desc),
        _ => return None,
    };
    Some(use_object(&object))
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
        assert_eq!(
            length,
            (MESSAGE_PREFIX.len() + "login failed".len()) as SQLSMALLINT
        );
        assert_eq!(&message[..7], b"[Flex C");
        assert_eq!(message[7], 0);

        assert_eq!(handles::free(SQL_HANDLE_ENV, handle), SQL_SUCCESS);
    }

    /// A typed pointer into `storage` at byte offset 1, so it is unaligned
    /// for any `T` with alignment greater than 1. Tests must not dereference
    /// it as `&T`; they write and read with `write_unaligned`/`read_unaligned`.
    fn unaligned_ptr<T: Copy>(storage: &mut [u8], init: T) -> *mut T {
        assert!(
            storage.len() >= std::mem::size_of::<T>() + 1,
            "storage must hold T plus a 1-byte offset"
        );
        let ptr = storage.as_mut_ptr().wrapping_add(1).cast::<T>();
        unsafe { ptr.write_unaligned(init) };
        ptr
    }

    #[test]
    fn diag_field_header_fields_tolerate_unaligned_app_pointers() {
        let env = handles::alloc_env();
        let handle = handles::to_handle(env.get());
        let env_object = handles::get_env(env).expect("env");
        env_object.diags().set("28000", 7, "login failed");

        let mut number_buf = [0u8; std::mem::size_of::<SQLINTEGER>() + 1];
        let number = unaligned_ptr::<SQLINTEGER>(&mut number_buf, -1);
        // SAFETY: `number` is a writable SQLINTEGER cell at byte offset 1.
        unsafe {
            assert_eq!(
                SQLGetDiagField(
                    SQL_HANDLE_ENV,
                    handle,
                    0,
                    SQL_DIAG_NUMBER,
                    number.cast(),
                    0,
                    std::ptr::null_mut(),
                ),
                SQL_SUCCESS
            );
            assert_eq!(number.read_unaligned(), 1);
        }

        let mut aligned_return: SQLRETURN = 0;
        let mut return_buf = [0u8; std::mem::size_of::<SQLRETURN>() + 1];
        let return_code = unaligned_ptr::<SQLRETURN>(&mut return_buf, 0);
        // SAFETY: as above for SQL_DIAG_RETURNCODE; the aligned cell is the
        // oracle for the unaligned write.
        unsafe {
            assert_eq!(
                SQLGetDiagField(
                    SQL_HANDLE_ENV,
                    handle,
                    0,
                    SQL_DIAG_RETURNCODE,
                    (&mut aligned_return as *mut SQLRETURN).cast(),
                    0,
                    std::ptr::null_mut(),
                ),
                SQL_SUCCESS
            );
            assert_eq!(
                SQLGetDiagField(
                    SQL_HANDLE_ENV,
                    handle,
                    0,
                    SQL_DIAG_RETURNCODE,
                    return_code.cast(),
                    0,
                    std::ptr::null_mut(),
                ),
                SQL_SUCCESS
            );
            assert_eq!(return_code.read_unaligned(), aligned_return);
        }

        let mut native_buf = [0u8; std::mem::size_of::<SQLINTEGER>() + 1];
        let native = unaligned_ptr::<SQLINTEGER>(&mut native_buf, -1);
        let mut length_buf = [0u8; std::mem::size_of::<SQLSMALLINT>() + 1];
        let length = unaligned_ptr::<SQLSMALLINT>(&mut length_buf, -1);
        let mut state = [0u8; 6];
        // SAFETY: `native` and `length` are writable at byte offset 1; `state`
        // is a 6-byte SQLSTATE buffer.
        unsafe {
            assert_eq!(
                SQLGetDiagField(
                    SQL_HANDLE_ENV,
                    handle,
                    1,
                    SQL_DIAG_NATIVE,
                    native.cast(),
                    0,
                    std::ptr::null_mut(),
                ),
                SQL_SUCCESS
            );
            assert_eq!(native.read_unaligned(), 7);
            assert_eq!(
                SQLGetDiagField(
                    SQL_HANDLE_ENV,
                    handle,
                    1,
                    SQL_DIAG_SQLSTATE,
                    state.as_mut_ptr().cast(),
                    state.len() as SQLSMALLINT,
                    length,
                ),
                SQL_SUCCESS
            );
            assert_eq!(length.read_unaligned(), SQL_STATE_LEN as SQLSMALLINT);
        }
        assert_eq!(&state[..5], b"28000");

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
        assert_eq!(length as usize, MESSAGE_PREFIX.len() + message.len());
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
        assert_eq!(text, format!("{MESSAGE_PREFIX}{message}"));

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
        // ADR 0035: class HY is an ISO/IEC 9075-3 (SQL/CLI) class, so its
        // class origin is ISO 9075, including the HYTxx subclasses.
        assert_eq!(default_class_origin("HY000"), "ISO 9075");
        assert_eq!(default_class_origin("HYT00"), "ISO 9075");
        assert_eq!(default_class_origin("HYT01"), "ISO 9075");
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

    /// A host-only DBC whose connect failed because its environment could not
    /// load the driver configuration, after recording the connect attempt's
    /// connection identity from `connection_string`.
    fn config_failed_dbc(connection_string: &str) -> (handles::EnvId, handles::DbcId) {
        use crate::odbc::connect;
        let env_id = handles::alloc_env();
        let env = handles::get_env(env_id).expect("env");
        env.record_config_failure(&crate::error::ConfigError::NotFound {
            key: r"HKLM\SOFTWARE\ODBC\ODBCINST.INI\flex-odbc".to_owned(),
        });
        let dbc_id = handles::alloc_dbc(env_id, handles::WireConnId::new(0)).expect("dbc");
        let dbc = handles::get_dbc(dbc_id).expect("dbc");
        let (return_code, _) = connect::connect(&dbc, connection_string, false);
        assert_eq!(return_code, SQL_ERROR);
        (env_id, dbc_id)
    }

    fn read_ansi(
        handle_type: SQLSMALLINT,
        handle: SQLHANDLE,
        rec_number: SQLSMALLINT,
        identifier: SQLSMALLINT,
    ) -> (SQLRETURN, String, SQLSMALLINT) {
        let mut buffer = [0xAAu8; 256];
        let mut length: SQLSMALLINT = -1;
        // SAFETY: the buffer is sized for the field and the handle is live.
        let rc = unsafe {
            SQLGetDiagField(
                handle_type,
                handle,
                rec_number,
                identifier,
                buffer.as_mut_ptr().cast(),
                buffer.len() as SQLSMALLINT,
                &mut length,
            )
        };
        let text = if rc == SQL_SUCCESS || rc == SQL_SUCCESS_WITH_INFO {
            String::from_utf8_lossy(&buffer[..length.max(0) as usize]).into_owned()
        } else {
            String::new()
        };
        (rc, text, length)
    }

    fn read_wide(
        handle_type: SQLSMALLINT,
        handle: SQLHANDLE,
        rec_number: SQLSMALLINT,
        identifier: SQLSMALLINT,
    ) -> (SQLRETURN, String, SQLSMALLINT) {
        let mut buffer = [0xAAAAu16; 256];
        let mut length: SQLSMALLINT = -1;
        // SAFETY: the buffer is sized for the field and the handle is live.
        let rc = unsafe {
            SQLGetDiagFieldW(
                handle_type,
                handle,
                rec_number,
                identifier,
                buffer.as_mut_ptr().cast(),
                (buffer.len() * 2) as SQLSMALLINT,
                &mut length,
            )
        };
        let text = if rc == SQL_SUCCESS || rc == SQL_SUCCESS_WITH_INFO {
            let units = (length.max(0) as usize) / 2;
            String::from_utf16_lossy(&buffer[..units])
        } else {
            String::new()
        };
        (rc, text, length)
    }

    fn read_int_ansi(
        handle_type: SQLSMALLINT,
        handle: SQLHANDLE,
        rec_number: SQLSMALLINT,
        identifier: SQLSMALLINT,
    ) -> (SQLRETURN, SQLINTEGER) {
        let mut value: SQLINTEGER = -12345;
        // SAFETY: the buffer is sized for the SQLINTEGER field.
        let rc = unsafe {
            SQLGetDiagField(
                handle_type,
                handle,
                rec_number,
                identifier,
                (&mut value as *mut SQLINTEGER).cast(),
                0,
                std::ptr::null_mut(),
            )
        };
        (rc, value)
    }

    fn read_len_ansi(
        handle_type: SQLSMALLINT,
        handle: SQLHANDLE,
        rec_number: SQLSMALLINT,
        identifier: SQLSMALLINT,
    ) -> (SQLRETURN, SQLLEN) {
        let mut value: SQLLEN = -12345;
        // SAFETY: the buffer is sized for the SQLLEN field.
        let rc = unsafe {
            SQLGetDiagField(
                handle_type,
                handle,
                rec_number,
                identifier,
                (&mut value as *mut SQLLEN).cast(),
                0,
                std::ptr::null_mut(),
            )
        };
        (rc, value)
    }

    fn read_int_wide(
        handle_type: SQLSMALLINT,
        handle: SQLHANDLE,
        rec_number: SQLSMALLINT,
        identifier: SQLSMALLINT,
    ) -> (SQLRETURN, SQLINTEGER) {
        let mut value: SQLINTEGER = -12345;
        // SAFETY: the buffer is sized for the SQLINTEGER field.
        let rc = unsafe {
            SQLGetDiagFieldW(
                handle_type,
                handle,
                rec_number,
                identifier,
                (&mut value as *mut SQLINTEGER).cast(),
                0,
                std::ptr::null_mut(),
            )
        };
        (rc, value)
    }

    fn wide_units(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn read_rec_ansi(
        handle_type: SQLSMALLINT,
        handle: SQLHANDLE,
        rec_number: SQLSMALLINT,
    ) -> (SQLRETURN, [u8; 6], SQLINTEGER, String, SQLSMALLINT) {
        let mut state = [0xFFu8; 6];
        let mut native: SQLINTEGER = -1;
        let mut message = [0xAAu8; 256];
        let mut length: SQLSMALLINT = -1;
        // SAFETY: each buffer is sized for the call and the handle is live.
        let rc = unsafe {
            SQLGetDiagRec(
                handle_type,
                handle,
                rec_number,
                state.as_mut_ptr(),
                &mut native,
                message.as_mut_ptr(),
                message.len() as SQLSMALLINT,
                &mut length,
            )
        };
        let text = if (rc == SQL_SUCCESS || rc == SQL_SUCCESS_WITH_INFO) && length >= 0 {
            String::from_utf8_lossy(&message[..length as usize]).into_owned()
        } else {
            String::new()
        };
        (rc, state, native, text, length)
    }

    fn read_rec_wide(
        handle_type: SQLSMALLINT,
        handle: SQLHANDLE,
        rec_number: SQLSMALLINT,
    ) -> (SQLRETURN, [u16; 6], SQLINTEGER, String, SQLSMALLINT) {
        let mut state = [0xFFFFu16; 6];
        let mut native: SQLINTEGER = -1;
        let mut message = [0xAAAAu16; 256];
        let mut length: SQLSMALLINT = -1;
        // SAFETY: each buffer is sized for the call and the handle is live.
        let rc = unsafe {
            SQLGetDiagRecW(
                handle_type,
                handle,
                rec_number,
                state.as_mut_ptr(),
                &mut native,
                message.as_mut_ptr(),
                message.len() as SQLSMALLINT,
                &mut length,
            )
        };
        let text = if (rc == SQL_SUCCESS || rc == SQL_SUCCESS_WITH_INFO) && length >= 0 {
            String::from_utf16_lossy(&message[..length as usize])
        } else {
            String::new()
        };
        (rc, state, native, text, length)
    }

    #[test]
    fn get_diag_rec_returns_all_five_state_bytes() {
        let env = handles::alloc_env();
        let env_handle = handles::to_handle(env.get());
        let env_object = handles::get_env(env).expect("env");
        let dbc = handles::alloc_dbc(env, handles::WireConnId::new(1)).expect("dbc");
        let dbc_handle = handles::to_handle(dbc.get());
        let dbc_object = handles::get_dbc(dbc).expect("dbc");

        dbc_object.diags().set("bad", 5, "oops");
        let expected = format!("{MESSAGE_PREFIX}oops (raw SQLSTATE: bad)");
        let (rc, state, native, text, length) = read_rec_ansi(SQL_HANDLE_DBC, dbc_handle, 1);
        assert_eq!(rc, SQL_SUCCESS);
        assert_eq!(state, *b"HY000\0");
        assert_eq!(native, 5);
        assert_eq!(text, expected);
        assert_eq!(length as usize, expected.len());

        let (rc, state, native, text, length) = read_rec_wide(SQL_HANDLE_DBC, dbc_handle, 1);
        assert_eq!(rc, SQL_SUCCESS);
        assert_eq!(
            state,
            [
                u16::from(b'H'),
                u16::from(b'Y'),
                u16::from(b'0'),
                u16::from(b'0'),
                u16::from(b'0'),
                0
            ]
        );
        assert_eq!(native, 5);
        assert_eq!(text, expected);
        assert_eq!(length as usize, expected.len());

        env_object.diags().set("01004", 9, "oops");
        let expected = format!("{MESSAGE_PREFIX}oops (raw SQLSTATE: 01004)");
        let (rc, state, native, text, _) = read_rec_ansi(SQL_HANDLE_ENV, env_handle, 1);
        assert_eq!(rc, SQL_SUCCESS);
        assert_eq!(state, *b"HY000\0");
        assert_eq!(native, 9);
        assert_eq!(text, expected);
        let (rc, state, native, text, _) = read_rec_wide(SQL_HANDLE_ENV, env_handle, 1);
        assert_eq!(rc, SQL_SUCCESS);
        assert_eq!(
            state[..5],
            [
                u16::from(b'H'),
                u16::from(b'Y'),
                u16::from(b'0'),
                u16::from(b'0'),
                u16::from(b'0')
            ]
        );
        assert_eq!(state[5], 0);
        assert_eq!(native, 9);
        assert_eq!(text, expected);

        assert_eq!(handles::free(SQL_HANDLE_DBC, dbc_handle), SQL_SUCCESS);
        assert_eq!(handles::free(SQL_HANDLE_ENV, env_handle), SQL_SUCCESS);
    }

    #[test]
    fn message_prefix_is_host_or_sidecar_with_cached_dbms_name() {
        let env = handles::alloc_env();
        let env_handle = handles::to_handle(env.get());
        let dbc = handles::alloc_dbc(env, handles::WireConnId::new(1)).expect("dbc");
        let dbc_handle = handles::to_handle(dbc.get());
        let dbc_object = handles::get_dbc(dbc).expect("dbc");

        dbc_object.diags().set("HY024", 0, "host message");
        let expected = format!("{MESSAGE_PREFIX}host message");
        assert_eq!(read_rec_ansi(SQL_HANDLE_DBC, dbc_handle, 1).3, expected);
        assert_eq!(read_rec_wide(SQL_HANDLE_DBC, dbc_handle, 1).3, expected);

        dbc_object.cache_dbms_name("MockDB");
        dbc_object.diags().set_reply(
            &[],
            DiagRecord::new("42S02", 0, "sidecar message"),
            SQL_ERROR,
        );
        let expected = format!("{MESSAGE_PREFIX}[MockDB]sidecar message");
        assert_eq!(read_rec_ansi(SQL_HANDLE_DBC, dbc_handle, 1).3, expected);
        assert_eq!(read_rec_wide(SQL_HANDLE_DBC, dbc_handle, 1).3, expected);

        dbc_object.cache_dbms_name("Mock [DB] 2");
        dbc_object.diags().set_reply(
            &[],
            DiagRecord::new("42S02", 0, "sidecar message"),
            SQL_ERROR,
        );
        let expected = format!("{MESSAGE_PREFIX}[Mock [DB] 2]sidecar message");
        assert_eq!(read_rec_ansi(SQL_HANDLE_DBC, dbc_handle, 1).3, expected);
        assert_eq!(read_rec_wide(SQL_HANDLE_DBC, dbc_handle, 1).3, expected);

        assert_eq!(handles::free(SQL_HANDLE_DBC, dbc_handle), SQL_SUCCESS);
        assert_eq!(handles::free(SQL_HANDLE_ENV, env_handle), SQL_SUCCESS);
    }

    #[test]
    fn message_prefix_falls_back_to_two_elements_without_dbms_name() {
        let env = handles::alloc_env();
        let env_handle = handles::to_handle(env.get());
        let env_object = handles::get_env(env).expect("env");
        let dbc = handles::alloc_dbc(env, handles::WireConnId::new(1)).expect("dbc");
        let dbc_handle = handles::to_handle(dbc.get());
        let dbc_object = handles::get_dbc(dbc).expect("dbc");
        let stmt = handles::alloc_stmt(dbc).expect("stmt");
        let stmt_handle = handles::to_handle(stmt.get());
        let stmt_object = handles::get_stmt(stmt).expect("stmt");
        let desc = handles::alloc_desc(dbc).expect("desc");
        let desc_handle = handles::to_handle(desc.get());
        let desc_object = handles::get_desc(desc).expect("desc");

        dbc_object
            .diags()
            .set_reply(&[], DiagRecord::new("42S02", 0, "missing"), SQL_ERROR);
        let expected = format!("{MESSAGE_PREFIX}missing");
        assert_eq!(read_rec_ansi(SQL_HANDLE_DBC, dbc_handle, 1).3, expected);

        dbc_object.cache_dbms_name("");
        dbc_object
            .diags()
            .set_reply(&[], DiagRecord::new("42S02", 0, "missing"), SQL_ERROR);
        assert_eq!(read_rec_ansi(SQL_HANDLE_DBC, dbc_handle, 1).3, expected);

        env_object
            .diags()
            .set_reply(&[], DiagRecord::new("HY000", 0, "env message"), SQL_ERROR);
        assert_eq!(
            read_rec_ansi(SQL_HANDLE_ENV, env_handle, 1).3,
            format!("{MESSAGE_PREFIX}env message")
        );

        dbc_object.cache_dbms_name("MockDB");
        stmt_object
            .diags()
            .set_reply(&[], DiagRecord::new("42S02", 0, "missing"), SQL_ERROR);
        let expected = format!("{MESSAGE_PREFIX}[MockDB]missing");
        assert_eq!(read_rec_ansi(SQL_HANDLE_STMT, stmt_handle, 1).3, expected);
        desc_object
            .diags()
            .set_reply(&[], DiagRecord::new("42S02", 0, "missing"), SQL_ERROR);
        assert_eq!(read_rec_ansi(SQL_HANDLE_DESC, desc_handle, 1).3, expected);

        assert_eq!(handles::free(SQL_HANDLE_DESC, desc_handle), SQL_SUCCESS);
        assert_eq!(handles::free(SQL_HANDLE_STMT, stmt_handle), SQL_SUCCESS);
        assert_eq!(handles::free(SQL_HANDLE_DBC, dbc_handle), SQL_SUCCESS);
        assert_eq!(handles::free(SQL_HANDLE_ENV, env_handle), SQL_SUCCESS);
    }

    #[test]
    fn message_prefix_uses_the_current_dbms_name_after_caching() {
        let env = handles::alloc_env();
        let env_handle = handles::to_handle(env.get());
        let dbc = handles::alloc_dbc(env, handles::WireConnId::new(1)).expect("dbc");
        let dbc_handle = handles::to_handle(dbc.get());
        let dbc_object = handles::get_dbc(dbc).expect("dbc");

        dbc_object
            .diags()
            .set_reply(&[], DiagRecord::new("42S02", 0, "missing"), SQL_ERROR);
        assert_eq!(
            read_rec_ansi(SQL_HANDLE_DBC, dbc_handle, 1).3,
            format!("{MESSAGE_PREFIX}missing")
        );
        dbc_object.cache_dbms_name("MockDB");
        assert_eq!(
            read_rec_ansi(SQL_HANDLE_DBC, dbc_handle, 1).3,
            format!("{MESSAGE_PREFIX}[MockDB]missing")
        );
        dbc_object.clear_dbms_cache();
        assert_eq!(
            read_rec_ansi(SQL_HANDLE_DBC, dbc_handle, 1).3,
            format!("{MESSAGE_PREFIX}missing")
        );

        assert_eq!(handles::free(SQL_HANDLE_DBC, dbc_handle), SQL_SUCCESS);
        assert_eq!(handles::free(SQL_HANDLE_ENV, env_handle), SQL_SUCCESS);
    }

    #[test]
    fn message_prefix_applies_to_get_diag_field_message_text() {
        let env = handles::alloc_env();
        let env_handle = handles::to_handle(env.get());
        let dbc = handles::alloc_dbc(env, handles::WireConnId::new(1)).expect("dbc");
        let dbc_handle = handles::to_handle(dbc.get());
        let dbc_object = handles::get_dbc(dbc).expect("dbc");
        let stmt = handles::alloc_stmt(dbc).expect("stmt");
        let stmt_handle = handles::to_handle(stmt.get());

        dbc_object.cache_dbms_name("MockDB");
        dbc_object
            .diags()
            .set_reply(&[], DiagRecord::new("42S02", 0, "missing"), SQL_ERROR);
        let expected = format!("{MESSAGE_PREFIX}[MockDB]missing");
        let (rc, text, length) = read_ansi(SQL_HANDLE_DBC, dbc_handle, 1, SQL_DIAG_MESSAGE_TEXT);
        assert_eq!(rc, SQL_SUCCESS);
        assert_eq!(text, expected);
        assert_eq!(length as usize, expected.len());
        let (rc, text, length) = read_wide(SQL_HANDLE_DBC, dbc_handle, 1, SQL_DIAG_MESSAGE_TEXT);
        assert_eq!(rc, SQL_SUCCESS);
        assert_eq!(text, expected);
        assert_eq!(length as usize, expected.len() * 2);

        for (identifier, expected) in [
            (SQL_DIAG_SQLSTATE, "42S02"),
            (SQL_DIAG_CLASS_ORIGIN, "ISO 9075"),
            (SQL_DIAG_SUBCLASS_ORIGIN, "ODBC 3.0"),
            (SQL_DIAG_CONNECTION_NAME, ""),
            (SQL_DIAG_SERVER_NAME, ""),
        ] {
            let (rc, text, _) = read_ansi(SQL_HANDLE_DBC, dbc_handle, 1, identifier);
            assert_eq!(rc, SQL_SUCCESS, "identifier {identifier}");
            assert_eq!(text, expected, "identifier {identifier}");
            let (rc, text, _) = read_wide(SQL_HANDLE_DBC, dbc_handle, 1, identifier);
            assert_eq!(rc, SQL_SUCCESS, "identifier {identifier}");
            assert_eq!(text, expected, "identifier {identifier}");
        }

        let (rc, text, length) =
            read_ansi(SQL_HANDLE_STMT, stmt_handle, 0, SQL_DIAG_DYNAMIC_FUNCTION);
        assert_eq!(rc, SQL_SUCCESS);
        assert_eq!(text, "");
        assert_eq!(length, 0);

        assert_eq!(handles::free(SQL_HANDLE_STMT, stmt_handle), SQL_SUCCESS);
        assert_eq!(handles::free(SQL_HANDLE_DBC, dbc_handle), SQL_SUCCESS);
        assert_eq!(handles::free(SQL_HANDLE_ENV, env_handle), SQL_SUCCESS);
    }

    #[test]
    fn subclass_origin_follows_the_reference_list() {
        const ODBC_CODES: [&str; 42] = [
            "01S00", "01S01", "01S02", "01S06", "01S07", "07S01", "08S01", "21S01", "21S02",
            "25S01", "25S02", "25S03", "42S01", "42S02", "42S11", "42S12", "42S21", "42S22",
            "HY095", "HY097", "HY098", "HY099", "HY100", "HY101", "HY105", "HY107", "HY109",
            "HY110", "HY111", "HYT00", "HYT01", "IM001", "IM002", "IM003", "IM004", "IM005",
            "IM006", "IM007", "IM008", "IM010", "IM011", "IM012",
        ];
        const ISO_CODES: [&str; 12] = [
            "IM009", "HY000", "HY092", "HY096", "HY104", "HY106", "HY108", "HYC00", "01004",
            "22003", "28000", "08003",
        ];

        let env = handles::alloc_env();
        let handle = handles::to_handle(env.get());
        let env_object = handles::get_env(env).expect("env");

        for code in ODBC_CODES {
            if code.starts_with("01") {
                env_object.diags().set_warning(code, 0, "message");
            } else {
                env_object.diags().set(code, 0, "message");
            }
            let (rc, text, length) = read_ansi(SQL_HANDLE_ENV, handle, 1, SQL_DIAG_SUBCLASS_ORIGIN);
            assert_eq!(rc, SQL_SUCCESS, "{code}");
            assert_eq!(text, "ODBC 3.0", "{code}");
            assert_eq!(length, 8, "{code}");
            let (rc, text, length) = read_wide(SQL_HANDLE_ENV, handle, 1, SQL_DIAG_SUBCLASS_ORIGIN);
            assert_eq!(rc, SQL_SUCCESS, "{code}");
            assert_eq!(text, "ODBC 3.0", "{code}");
            assert_eq!(length, 16, "{code}");
        }

        for code in ISO_CODES {
            if code.starts_with("01") {
                env_object.diags().set_warning(code, 0, "message");
            } else {
                env_object.diags().set(code, 0, "message");
            }
            let (rc, text, length) = read_ansi(SQL_HANDLE_ENV, handle, 1, SQL_DIAG_SUBCLASS_ORIGIN);
            assert_eq!(rc, SQL_SUCCESS, "{code}");
            assert_eq!(text, "ISO 9075", "{code}");
            assert_eq!(length, 8, "{code}");
            let (rc, text, length) = read_wide(SQL_HANDLE_ENV, handle, 1, SQL_DIAG_SUBCLASS_ORIGIN);
            assert_eq!(rc, SQL_SUCCESS, "{code}");
            assert_eq!(text, "ISO 9075", "{code}");
            assert_eq!(length, 16, "{code}");
        }

        // ADR 0035: class HY (including HYTxx) and every non-IM class derive
        // ISO 9075; IM001 stays ODBC 3.0.
        for code in ["HY000", "HYT00", "HYT01", "HY092", "42S02"] {
            env_object.diags().set(code, 0, "message");
            let (rc, text, _) = read_ansi(SQL_HANDLE_ENV, handle, 1, SQL_DIAG_CLASS_ORIGIN);
            assert_eq!(rc, SQL_SUCCESS, "{code}");
            assert_eq!(text, "ISO 9075", "{code}");
        }
        env_object.diags().set("IM001", 0, "message");
        let (rc, text, _) = read_ansi(SQL_HANDLE_ENV, handle, 1, SQL_DIAG_CLASS_ORIGIN);
        assert_eq!(rc, SQL_SUCCESS);
        assert_eq!(text, "ODBC 3.0");

        assert_eq!(handles::free(SQL_HANDLE_ENV, handle), SQL_SUCCESS);
    }

    #[test]
    fn diag_field_reads_connection_and_server_names() {
        use crate::odbc::info::{self, InfoValue};

        let (env_id, dbc_id) = config_failed_dbc("DSN=mock;Server=db.example;PWD=secret-sentinel");
        let dbc_handle = handles::to_handle(dbc_id.get());
        let dbc = handles::get_dbc(dbc_id).expect("dbc");

        let (rc, text, length) = read_ansi(SQL_HANDLE_DBC, dbc_handle, 1, SQL_DIAG_CONNECTION_NAME);
        assert_eq!(rc, SQL_SUCCESS);
        assert_eq!(text, "mock");
        assert_eq!(length, 4);
        let (rc, text, length) = read_wide(SQL_HANDLE_DBC, dbc_handle, 1, SQL_DIAG_CONNECTION_NAME);
        assert_eq!(rc, SQL_SUCCESS);
        assert_eq!(text, "mock");
        assert_eq!(length, 8);

        let (rc, text, length) = read_ansi(SQL_HANDLE_DBC, dbc_handle, 1, SQL_DIAG_SERVER_NAME);
        assert_eq!(rc, SQL_SUCCESS);
        assert_eq!(text, "db.example");
        assert_eq!(length, 10);
        let (rc, text, length) = read_wide(SQL_HANDLE_DBC, dbc_handle, 1, SQL_DIAG_SERVER_NAME);
        assert_eq!(rc, SQL_SUCCESS);
        assert_eq!(text, "db.example");
        assert_eq!(length, 20);

        let (rc, text, length) = read_ansi(SQL_HANDLE_DBC, dbc_handle, 1, SQL_DIAG_SUBCLASS_ORIGIN);
        assert_eq!(rc, SQL_SUCCESS);
        assert_eq!(text, "ODBC 3.0");
        assert_eq!(length, 8);

        // SQLGetInfo(SQL_DATA_SOURCE_NAME) agrees with SQL_DIAG_SERVER_NAME.
        match info::get_info(&dbc, 2) {
            Ok(InfoValue::Text(name)) => assert_eq!(name, "db.example"),
            Ok(_) => panic!("expected SQL_DATA_SOURCE_NAME text, got a different value"),
            Err(_) => panic!("expected SQL_DATA_SOURCE_NAME text, got an error"),
        }

        // A statement and an explicit descriptor inherit the connection's
        // name and server name.
        let stmt = handles::alloc_stmt(dbc_id).expect("stmt");
        let stmt_object = handles::get_stmt(stmt).expect("stmt");
        stmt_object.diags().set("IM002", 0, "message");
        let (rc, text, _) = read_ansi(
            SQL_HANDLE_STMT,
            handles::to_handle(stmt.get()),
            1,
            SQL_DIAG_CONNECTION_NAME,
        );
        assert_eq!(rc, SQL_SUCCESS);
        assert_eq!(text, "mock");
        let (rc, text, _) = read_ansi(
            SQL_HANDLE_STMT,
            handles::to_handle(stmt.get()),
            1,
            SQL_DIAG_SERVER_NAME,
        );
        assert_eq!(rc, SQL_SUCCESS);
        assert_eq!(text, "db.example");

        let desc = handles::alloc_desc(dbc_id).expect("desc");
        let desc_object = handles::get_desc(desc).expect("desc");
        desc_object.diags().set("IM002", 0, "message");
        let (rc, text, _) = read_ansi(
            SQL_HANDLE_DESC,
            handles::to_handle(desc.get()),
            1,
            SQL_DIAG_CONNECTION_NAME,
        );
        assert_eq!(rc, SQL_SUCCESS);
        assert_eq!(text, "mock");
        let (rc, text, _) = read_ansi(
            SQL_HANDLE_DESC,
            handles::to_handle(desc.get()),
            1,
            SQL_DIAG_SERVER_NAME,
        );
        assert_eq!(rc, SQL_SUCCESS);
        assert_eq!(text, "db.example");

        // A never-connected DBC has empty values.
        let fresh_dbc = handles::alloc_dbc(env_id, handles::WireConnId::new(0)).expect("dbc");
        let fresh_object = handles::get_dbc(fresh_dbc).expect("dbc");
        fresh_object.diags().set("08003", 0, "message");
        let fresh_handle = handles::to_handle(fresh_dbc.get());
        let (rc, text, length) =
            read_ansi(SQL_HANDLE_DBC, fresh_handle, 1, SQL_DIAG_CONNECTION_NAME);
        assert_eq!(rc, SQL_SUCCESS);
        assert_eq!(text, "");
        assert_eq!(length, 0);
        let (rc, text, length) = read_ansi(SQL_HANDLE_DBC, fresh_handle, 1, SQL_DIAG_SERVER_NAME);
        assert_eq!(rc, SQL_SUCCESS);
        assert_eq!(text, "");
        assert_eq!(length, 0);

        // An environment record has empty values.
        let env_object = handles::get_env(env_id).expect("env");
        env_object.diags().set("HY024", 0, "message");
        let env_handle = handles::to_handle(env_id.get());
        let (rc, text, length) = read_ansi(SQL_HANDLE_ENV, env_handle, 1, SQL_DIAG_CONNECTION_NAME);
        assert_eq!(rc, SQL_SUCCESS);
        assert_eq!(text, "");
        assert_eq!(length, 0);
        let (rc, text, length) = read_ansi(SQL_HANDLE_ENV, env_handle, 1, SQL_DIAG_SERVER_NAME);
        assert_eq!(rc, SQL_SUCCESS);
        assert_eq!(text, "");
        assert_eq!(length, 0);

        assert_eq!(
            handles::free(SQL_HANDLE_DESC, handles::to_handle(desc.get())),
            SQL_SUCCESS
        );
        assert_eq!(
            handles::free(SQL_HANDLE_STMT, handles::to_handle(stmt.get())),
            SQL_SUCCESS
        );
        assert_eq!(
            handles::free(SQL_HANDLE_DBC, handles::to_handle(fresh_dbc.get())),
            SQL_SUCCESS
        );
        assert_eq!(handles::free(SQL_HANDLE_DBC, dbc_handle), SQL_SUCCESS);
        assert_eq!(handles::free(SQL_HANDLE_ENV, env_handle), SQL_SUCCESS);
    }

    #[test]
    fn connection_name_redacts_secrets_and_malformed_strings() {
        use crate::odbc::ffi::connection::{SQLConnect, SQLConnectW};

        let (env_id, dbc_id) =
            config_failed_dbc("DRIVER={flex-odbc};Server=db.example;PWD=secret-sentinel");
        let dbc_handle = handles::to_handle(dbc_id.get());
        let (rc, text, _) = read_ansi(SQL_HANDLE_DBC, dbc_handle, 1, SQL_DIAG_CONNECTION_NAME);
        assert_eq!(rc, SQL_SUCCESS);
        assert_eq!(text, "DRIVER={flex-odbc};Server=db.example;PWD=***");
        assert!(!text.contains("secret-sentinel"), "{text}");
        assert_eq!(handles::free(SQL_HANDLE_DBC, dbc_handle), SQL_SUCCESS);
        assert_eq!(
            handles::free(SQL_HANDLE_ENV, handles::to_handle(env_id.get())),
            SQL_SUCCESS
        );

        let (env_id, dbc_id) = config_failed_dbc("DRIVER={unterminated");
        let dbc_handle = handles::to_handle(dbc_id.get());
        let (rc, text, _) = read_ansi(SQL_HANDLE_DBC, dbc_handle, 1, SQL_DIAG_CONNECTION_NAME);
        assert_eq!(rc, SQL_SUCCESS);
        assert_eq!(text, "<unparseable>");
        assert_eq!(handles::free(SQL_HANDLE_DBC, dbc_handle), SQL_SUCCESS);
        assert_eq!(
            handles::free(SQL_HANDLE_ENV, handles::to_handle(env_id.get())),
            SQL_SUCCESS
        );

        // A DSN name wins over the redacted string and never contains the
        // secret.
        let (env_id, dbc_id) = config_failed_dbc("DSN=mock;PWD=secret-sentinel");
        let dbc_handle = handles::to_handle(dbc_id.get());
        let (rc, text, _) = read_ansi(SQL_HANDLE_DBC, dbc_handle, 1, SQL_DIAG_CONNECTION_NAME);
        assert_eq!(rc, SQL_SUCCESS);
        assert_eq!(text, "mock");
        assert!(!text.contains("secret-sentinel"), "{text}");
        assert_eq!(handles::free(SQL_HANDLE_DBC, dbc_handle), SQL_SUCCESS);
        assert_eq!(
            handles::free(SQL_HANDLE_ENV, handles::to_handle(env_id.get())),
            SQL_SUCCESS
        );

        // SQLConnect records the server-name argument as the connection name
        // before the config-failure precheck.
        let env_id = handles::alloc_env();
        let env = handles::get_env(env_id).expect("env");
        env.record_config_failure(&crate::error::ConfigError::NotFound {
            key: r"HKLM\SOFTWARE\ODBC\ODBCINST.INI\flex-odbc".to_owned(),
        });
        let dbc_id = handles::alloc_dbc(env_id, handles::WireConnId::new(0)).expect("dbc");
        let dbc_handle = handles::to_handle(dbc_id.get());
        let mut server = b"mock\0".to_vec();
        let mut user = b"user\0".to_vec();
        let mut auth = b"secret-sentinel\0".to_vec();
        // SAFETY: the buffers are NUL-terminated and the handle is live.
        let rc = unsafe {
            SQLConnect(
                dbc_handle,
                server.as_mut_ptr(),
                SQL_NTS,
                user.as_mut_ptr(),
                SQL_NTS,
                auth.as_mut_ptr(),
                SQL_NTS,
            )
        };
        assert_eq!(rc, SQL_ERROR);
        let (rc, text, _) = read_ansi(SQL_HANDLE_DBC, dbc_handle, 1, SQL_DIAG_CONNECTION_NAME);
        assert_eq!(rc, SQL_SUCCESS);
        assert_eq!(text, "mock");
        assert!(!text.contains("secret-sentinel"), "{text}");

        // SQLConnectW records the same name from its wide argument.
        let mut server = wide_units("mock");
        let mut user = wide_units("user");
        let mut auth = wide_units("secret-sentinel");
        // SAFETY: the buffers are NUL-terminated and the handle is live.
        let rc = unsafe {
            SQLConnectW(
                dbc_handle,
                server.as_mut_ptr(),
                SQL_NTS,
                user.as_mut_ptr(),
                SQL_NTS,
                auth.as_mut_ptr(),
                SQL_NTS,
            )
        };
        assert_eq!(rc, SQL_ERROR);
        let (rc, text, _) = read_wide(SQL_HANDLE_DBC, dbc_handle, 1, SQL_DIAG_CONNECTION_NAME);
        assert_eq!(rc, SQL_SUCCESS);
        assert_eq!(text, "mock");
        assert!(!text.contains("secret-sentinel"), "{text}");

        assert_eq!(handles::free(SQL_HANDLE_DBC, dbc_handle), SQL_SUCCESS);
        assert_eq!(
            handles::free(SQL_HANDLE_ENV, handles::to_handle(env_id.get())),
            SQL_SUCCESS
        );
    }

    #[test]
    #[allow(clippy::too_many_lines)]
    fn dynamic_function_fields_are_statement_header_fields() {
        let env = handles::alloc_env();
        let dbc = handles::alloc_dbc(env, handles::WireConnId::new(1)).expect("dbc");
        let stmt = handles::alloc_stmt(dbc).expect("stmt");
        let desc = handles::alloc_desc(dbc).expect("desc");
        let stmt_handle = handles::to_handle(stmt.get());
        let stmt_object = handles::get_stmt(stmt).expect("stmt");
        stmt_object.diags().set("42S02", 0, "message");

        // The header fields ignore RecNumber and BufferLength; the string is
        // the Unknown empty string and the code is SQL_DIAG_UNKNOWN_STATEMENT.
        for rec_number in [0, 1, -5] {
            for buffer_length in [-1, 0, 8] {
                let mut buffer = [0xAAu8; 8];
                let mut length: SQLSMALLINT = -1;
                // SAFETY: the buffer is sized for the field and the handle is live.
                let rc = unsafe {
                    SQLGetDiagField(
                        SQL_HANDLE_STMT,
                        stmt_handle,
                        rec_number,
                        SQL_DIAG_DYNAMIC_FUNCTION,
                        buffer.as_mut_ptr().cast(),
                        buffer_length,
                        &mut length,
                    )
                };
                if buffer_length < 0 {
                    assert_eq!(rc, SQL_ERROR);
                    assert_eq!(buffer, [0xAAu8; 8]);
                    assert_eq!(length, -1);
                } else {
                    assert_eq!(rc, SQL_SUCCESS);
                    assert_eq!(length, 0);
                    if buffer_length == 0 {
                        assert_eq!(buffer, [0xAAu8; 8]);
                    } else {
                        assert_eq!(buffer[0], 0);
                    }
                }

                let (rc, value) = read_int_ansi(
                    SQL_HANDLE_STMT,
                    stmt_handle,
                    rec_number,
                    SQL_DIAG_DYNAMIC_FUNCTION_CODE,
                );
                assert_eq!(rc, SQL_SUCCESS);
                assert_eq!(value, SQL_DIAG_UNKNOWN_STATEMENT);
            }
        }

        // The wide form uses byte lengths: negative and odd are SQL_ERROR.
        for buffer_length in [-1, 7] {
            let mut buffer = [0xAAAAu16; 4];
            let mut length: SQLSMALLINT = -1;
            // SAFETY: the buffer is sized for the field and the handle is live.
            let rc = unsafe {
                SQLGetDiagFieldW(
                    SQL_HANDLE_STMT,
                    stmt_handle,
                    0,
                    SQL_DIAG_DYNAMIC_FUNCTION,
                    buffer.as_mut_ptr().cast(),
                    buffer_length,
                    &mut length,
                )
            };
            assert_eq!(rc, SQL_ERROR);
            assert_eq!(buffer, [0xAAAAu16; 4]);
            assert_eq!(length, -1);
        }
        let mut buffer = [0xAAAAu16; 4];
        let mut length: SQLSMALLINT = -1;
        // SAFETY: the buffer is sized for the field and the handle is live.
        let rc = unsafe {
            SQLGetDiagFieldW(
                SQL_HANDLE_STMT,
                stmt_handle,
                0,
                SQL_DIAG_DYNAMIC_FUNCTION,
                buffer.as_mut_ptr().cast(),
                8,
                &mut length,
            )
        };
        assert_eq!(rc, SQL_SUCCESS);
        assert_eq!(length, 0);
        assert_eq!(buffer[0], 0);
        let (rc, value) = read_int_wide(
            SQL_HANDLE_STMT,
            stmt_handle,
            0,
            SQL_DIAG_DYNAMIC_FUNCTION_CODE,
        );
        assert_eq!(rc, SQL_SUCCESS);
        assert_eq!(value, SQL_DIAG_UNKNOWN_STATEMENT);

        // A null character pointer succeeds with length 0; a null integer
        // pointer is SQL_ERROR.
        let mut length: SQLSMALLINT = -1;
        // SAFETY: a null pointer is deliberately passed.
        assert_eq!(
            unsafe {
                SQLGetDiagField(
                    SQL_HANDLE_STMT,
                    stmt_handle,
                    0,
                    SQL_DIAG_DYNAMIC_FUNCTION,
                    std::ptr::null_mut(),
                    8,
                    &mut length,
                )
            },
            SQL_SUCCESS
        );
        assert_eq!(length, 0);
        // SAFETY: a null pointer is deliberately passed.
        assert_eq!(
            unsafe {
                SQLGetDiagField(
                    SQL_HANDLE_STMT,
                    stmt_handle,
                    0,
                    SQL_DIAG_DYNAMIC_FUNCTION_CODE,
                    std::ptr::null_mut(),
                    0,
                    std::ptr::null_mut(),
                )
            },
            SQL_ERROR
        );
        // SAFETY: a null pointer is deliberately passed.
        assert_eq!(
            unsafe {
                SQLGetDiagFieldW(
                    SQL_HANDLE_STMT,
                    stmt_handle,
                    0,
                    SQL_DIAG_DYNAMIC_FUNCTION_CODE,
                    std::ptr::null_mut(),
                    0,
                    std::ptr::null_mut(),
                )
            },
            SQL_ERROR
        );

        // Non-statement handles are SQL_ERROR for both fields.
        let env_handle = handles::to_handle(env.get());
        let dbc_handle = handles::to_handle(dbc.get());
        let desc_handle = handles::to_handle(desc.get());
        for (handle_type, handle) in [
            (SQL_HANDLE_ENV, env_handle),
            (SQL_HANDLE_DBC, dbc_handle),
            (SQL_HANDLE_DESC, desc_handle),
        ] {
            let mut value: SQLINTEGER = -1;
            let mut text = [0xAAu8; 8];
            let mut length: SQLSMALLINT = -1;
            // SAFETY: the buffers are sized for the fields and the handles are live.
            unsafe {
                assert_eq!(
                    SQLGetDiagField(
                        handle_type,
                        handle,
                        0,
                        SQL_DIAG_DYNAMIC_FUNCTION,
                        text.as_mut_ptr().cast(),
                        text.len() as SQLSMALLINT,
                        &mut length,
                    ),
                    SQL_ERROR
                );
                assert_eq!(
                    SQLGetDiagField(
                        handle_type,
                        handle,
                        0,
                        SQL_DIAG_DYNAMIC_FUNCTION_CODE,
                        (&mut value as *mut SQLINTEGER).cast(),
                        0,
                        std::ptr::null_mut(),
                    ),
                    SQL_ERROR
                );
                assert_eq!(
                    SQLGetDiagFieldW(
                        handle_type,
                        handle,
                        0,
                        SQL_DIAG_DYNAMIC_FUNCTION,
                        text.as_mut_ptr().cast(),
                        text.len() as SQLSMALLINT,
                        &mut length,
                    ),
                    SQL_ERROR
                );
                assert_eq!(
                    SQLGetDiagFieldW(
                        handle_type,
                        handle,
                        0,
                        SQL_DIAG_DYNAMIC_FUNCTION_CODE,
                        (&mut value as *mut SQLINTEGER).cast(),
                        0,
                        std::ptr::null_mut(),
                    ),
                    SQL_ERROR
                );
            }
            assert_eq!(value, -1);
            assert_eq!(text, [0xAAu8; 8]);
            assert_eq!(length, -1);
        }

        assert_eq!(handles::free(SQL_HANDLE_DESC, desc_handle), SQL_SUCCESS);
        assert_eq!(handles::free(SQL_HANDLE_STMT, stmt_handle), SQL_SUCCESS);
        assert_eq!(handles::free(SQL_HANDLE_DBC, dbc_handle), SQL_SUCCESS);
        assert_eq!(handles::free(SQL_HANDLE_ENV, env_handle), SQL_SUCCESS);
    }

    #[test]
    #[allow(clippy::too_many_lines)]
    fn defined_diag_identifiers_succeed_and_invalid_ones_fail() {
        let env = handles::alloc_env();
        let env_handle = handles::to_handle(env.get());
        let env_object = handles::get_env(env).expect("env");
        env_object.diags().set("28000", 7, "login failed");

        // Header fields on the ENV handle.
        let mut return_code: SQLRETURN = 0;
        // SAFETY: the buffer is sized for the SQLRETURN field.
        assert_eq!(
            unsafe {
                SQLGetDiagField(
                    SQL_HANDLE_ENV,
                    env_handle,
                    0,
                    SQL_DIAG_RETURNCODE,
                    (&mut return_code as *mut SQLRETURN).cast(),
                    0,
                    std::ptr::null_mut(),
                )
            },
            SQL_SUCCESS
        );
        assert_eq!(return_code, SQL_ERROR);
        let (rc, number) = read_int_ansi(SQL_HANDLE_ENV, env_handle, 0, SQL_DIAG_NUMBER);
        assert_eq!(rc, SQL_SUCCESS);
        assert_eq!(number, 1);

        // Record fields on the ENV record.
        let (rc, text, _) = read_ansi(SQL_HANDLE_ENV, env_handle, 1, SQL_DIAG_SQLSTATE);
        assert_eq!(rc, SQL_SUCCESS);
        assert_eq!(text, "28000");
        let (rc, native) = read_int_ansi(SQL_HANDLE_ENV, env_handle, 1, SQL_DIAG_NATIVE);
        assert_eq!(rc, SQL_SUCCESS);
        assert_eq!(native, 7);
        let (rc, text, _) = read_ansi(SQL_HANDLE_ENV, env_handle, 1, SQL_DIAG_MESSAGE_TEXT);
        assert_eq!(rc, SQL_SUCCESS);
        assert_eq!(text, format!("{MESSAGE_PREFIX}login failed"));
        let (rc, text, _) = read_ansi(SQL_HANDLE_ENV, env_handle, 1, SQL_DIAG_CLASS_ORIGIN);
        assert_eq!(rc, SQL_SUCCESS);
        assert_eq!(text, "ISO 9075");
        let (rc, text, _) = read_ansi(SQL_HANDLE_ENV, env_handle, 1, SQL_DIAG_SUBCLASS_ORIGIN);
        assert_eq!(rc, SQL_SUCCESS);
        assert_eq!(text, "ISO 9075");
        let (rc, text, length) = read_ansi(SQL_HANDLE_ENV, env_handle, 1, SQL_DIAG_CONNECTION_NAME);
        assert_eq!(rc, SQL_SUCCESS);
        assert_eq!(text, "");
        assert_eq!(length, 0);
        let (rc, text, length) = read_ansi(SQL_HANDLE_ENV, env_handle, 1, SQL_DIAG_SERVER_NAME);
        assert_eq!(rc, SQL_SUCCESS);
        assert_eq!(text, "");
        assert_eq!(length, 0);
        let (rc, row) = read_len_ansi(SQL_HANDLE_ENV, env_handle, 1, SQL_DIAG_ROW_NUMBER);
        assert_eq!(rc, SQL_SUCCESS);
        assert_eq!(row, SQL_NO_ROW_NUMBER);
        let (rc, column) = read_int_ansi(SQL_HANDLE_ENV, env_handle, 1, SQL_DIAG_COLUMN_NUMBER);
        assert_eq!(rc, SQL_SUCCESS);
        assert_eq!(column, SQL_NO_COLUMN_NUMBER);

        // Statement-only header fields on the ENV handle are SQL_ERROR.
        let mut value: SQLLEN = -1;
        // SAFETY: the buffer is sized for the SQLLEN field.
        unsafe {
            assert_eq!(
                SQLGetDiagField(
                    SQL_HANDLE_ENV,
                    env_handle,
                    0,
                    SQL_DIAG_ROW_COUNT,
                    (&mut value as *mut SQLLEN).cast(),
                    0,
                    std::ptr::null_mut(),
                ),
                SQL_ERROR
            );
            assert_eq!(
                SQLGetDiagField(
                    SQL_HANDLE_ENV,
                    env_handle,
                    0,
                    SQL_DIAG_CURSOR_ROW_COUNT,
                    (&mut value as *mut SQLLEN).cast(),
                    0,
                    std::ptr::null_mut(),
                ),
                SQL_ERROR
            );
        }

        // A statement with no records: header fields succeed, record fields
        // are SQL_NO_DATA.
        let dbc = handles::alloc_dbc(env, handles::WireConnId::new(1)).expect("dbc");
        let stmt = handles::alloc_stmt(dbc).expect("stmt");
        let stmt_handle = handles::to_handle(stmt.get());
        let (rc, number) = read_int_ansi(SQL_HANDLE_STMT, stmt_handle, 0, SQL_DIAG_NUMBER);
        assert_eq!(rc, SQL_SUCCESS);
        assert_eq!(number, 0);
        let mut return_code: SQLRETURN = -1;
        // SAFETY: the buffer is sized for the SQLRETURN field.
        assert_eq!(
            unsafe {
                SQLGetDiagField(
                    SQL_HANDLE_STMT,
                    stmt_handle,
                    0,
                    SQL_DIAG_RETURNCODE,
                    (&mut return_code as *mut SQLRETURN).cast(),
                    0,
                    std::ptr::null_mut(),
                )
            },
            SQL_SUCCESS
        );
        assert_eq!(return_code, SQL_SUCCESS);
        let mut cursor_rows: SQLLEN = 0;
        // SAFETY: the buffer is sized for the SQLLEN field.
        assert_eq!(
            unsafe {
                SQLGetDiagField(
                    SQL_HANDLE_STMT,
                    stmt_handle,
                    0,
                    SQL_DIAG_CURSOR_ROW_COUNT,
                    (&mut cursor_rows as *mut SQLLEN).cast(),
                    0,
                    std::ptr::null_mut(),
                )
            },
            SQL_SUCCESS
        );
        assert_eq!(cursor_rows, -1);
        let (rc, text, length) =
            read_ansi(SQL_HANDLE_STMT, stmt_handle, 0, SQL_DIAG_DYNAMIC_FUNCTION);
        assert_eq!(rc, SQL_SUCCESS);
        assert_eq!(text, "");
        assert_eq!(length, 0);
        let (rc, code) = read_int_ansi(
            SQL_HANDLE_STMT,
            stmt_handle,
            0,
            SQL_DIAG_DYNAMIC_FUNCTION_CODE,
        );
        assert_eq!(rc, SQL_SUCCESS);
        assert_eq!(code, SQL_DIAG_UNKNOWN_STATEMENT);
        // ROW_COUNT in a non-executed state is SQL_ERROR (Appendix B).
        // SAFETY: the buffer is sized for the SQLLEN field.
        assert_eq!(
            unsafe {
                SQLGetDiagField(
                    SQL_HANDLE_STMT,
                    stmt_handle,
                    0,
                    SQL_DIAG_ROW_COUNT,
                    (&mut cursor_rows as *mut SQLLEN).cast(),
                    0,
                    std::ptr::null_mut(),
                )
            },
            SQL_ERROR
        );
        for identifier in [
            SQL_DIAG_SQLSTATE,
            SQL_DIAG_NATIVE,
            SQL_DIAG_MESSAGE_TEXT,
            SQL_DIAG_CLASS_ORIGIN,
            SQL_DIAG_SUBCLASS_ORIGIN,
            SQL_DIAG_CONNECTION_NAME,
            SQL_DIAG_SERVER_NAME,
            SQL_DIAG_COLUMN_NUMBER,
            SQL_DIAG_ROW_NUMBER,
        ] {
            let mut buffer = [0xAAu8; 32];
            let mut length: SQLSMALLINT = -1;
            // SAFETY: the buffer is sized for the field and the handle is live.
            let rc = unsafe {
                SQLGetDiagField(
                    SQL_HANDLE_STMT,
                    stmt_handle,
                    1,
                    identifier,
                    buffer.as_mut_ptr().cast(),
                    buffer.len() as SQLSMALLINT,
                    &mut length,
                )
            };
            assert_eq!(rc, SQL_NO_DATA, "identifier {identifier}");
            assert_eq!(buffer, [0xAAu8; 32], "identifier {identifier}");
            assert_eq!(length, -1, "identifier {identifier}");
        }

        // An invalid identifier is SQL_ERROR with nothing written and no
        // record added.
        let mut buffer = [0xAAu8; 32];
        let mut length: SQLSMALLINT = -1;
        // SAFETY: the buffer is sized and the handle is live.
        unsafe {
            assert_eq!(
                SQLGetDiagField(
                    SQL_HANDLE_ENV,
                    env_handle,
                    1,
                    9999,
                    buffer.as_mut_ptr().cast(),
                    buffer.len() as SQLSMALLINT,
                    &mut length,
                ),
                SQL_ERROR
            );
            assert_eq!(
                SQLGetDiagFieldW(
                    SQL_HANDLE_ENV,
                    env_handle,
                    1,
                    9999,
                    buffer.as_mut_ptr().cast(),
                    buffer.len() as SQLSMALLINT,
                    &mut length,
                ),
                SQL_ERROR
            );
            assert_eq!(
                SQLGetDiagField(
                    SQL_HANDLE_STMT,
                    stmt_handle,
                    0,
                    9999,
                    buffer.as_mut_ptr().cast(),
                    buffer.len() as SQLSMALLINT,
                    &mut length,
                ),
                SQL_ERROR
            );
        }
        assert_eq!(buffer, [0xAAu8; 32]);
        assert_eq!(length, -1);
        let (rc, number) = read_int_ansi(SQL_HANDLE_ENV, env_handle, 0, SQL_DIAG_NUMBER);
        assert_eq!(rc, SQL_SUCCESS);
        assert_eq!(number, 1);
        let (rc, number) = read_int_ansi(SQL_HANDLE_STMT, stmt_handle, 0, SQL_DIAG_NUMBER);
        assert_eq!(rc, SQL_SUCCESS);
        assert_eq!(number, 0);

        // Record fields with RecNumber below 1 are SQL_ERROR.
        for rec_number in [0, -1] {
            let mut buffer = [0xAAu8; 32];
            let mut length: SQLSMALLINT = -1;
            // SAFETY: the buffer is sized and the handle is live.
            let rc = unsafe {
                SQLGetDiagField(
                    SQL_HANDLE_ENV,
                    env_handle,
                    rec_number,
                    SQL_DIAG_SUBCLASS_ORIGIN,
                    buffer.as_mut_ptr().cast(),
                    buffer.len() as SQLSMALLINT,
                    &mut length,
                )
            };
            assert_eq!(rc, SQL_ERROR);
            assert_eq!(buffer, [0xAAu8; 32]);
            assert_eq!(length, -1);
        }

        assert_eq!(handles::free(SQL_HANDLE_STMT, stmt_handle), SQL_SUCCESS);
        assert_eq!(
            handles::free(SQL_HANDLE_DBC, handles::to_handle(dbc.get())),
            SQL_SUCCESS
        );
        assert_eq!(handles::free(SQL_HANDLE_ENV, env_handle), SQL_SUCCESS);
    }

    #[test]
    #[allow(clippy::too_many_lines)]
    fn new_string_fields_truncate_and_report_bytes() {
        let (env_id, dbc_id) = config_failed_dbc("DSN=mock;Server=db.example;");
        let dbc_handle = handles::to_handle(dbc_id.get());

        // ANSI "mock" with BufferLength 4 keeps "moc" + NUL and reports 4.
        let mut buffer = [0xAAu8; 4];
        let mut length: SQLSMALLINT = -1;
        // SAFETY: the buffer is sized for the call and the handle is live.
        let rc = unsafe {
            SQLGetDiagField(
                SQL_HANDLE_DBC,
                dbc_handle,
                1,
                SQL_DIAG_CONNECTION_NAME,
                buffer.as_mut_ptr().cast(),
                buffer.len() as SQLSMALLINT,
                &mut length,
            )
        };
        assert_eq!(rc, SQL_SUCCESS_WITH_INFO);
        assert_eq!(&buffer[..3], b"moc");
        assert_eq!(buffer[3], 0);
        assert_eq!(length, 4);

        // W "mock" with BufferLength 4 keeps "m" + NUL and reports 8 bytes.
        let mut buffer = [0xAAAAu16; 2];
        let mut length: SQLSMALLINT = -1;
        // SAFETY: the buffer is sized for the call and the handle is live.
        let rc = unsafe {
            SQLGetDiagFieldW(
                SQL_HANDLE_DBC,
                dbc_handle,
                1,
                SQL_DIAG_CONNECTION_NAME,
                buffer.as_mut_ptr().cast(),
                4,
                &mut length,
            )
        };
        assert_eq!(rc, SQL_SUCCESS_WITH_INFO);
        assert_eq!(buffer[0], u16::from(b'm'));
        assert_eq!(buffer[1], 0);
        assert_eq!(length, 8);

        // W "mock" with BufferLength 6 keeps "mo" + NUL and reports 8 bytes.
        let mut buffer = [0xAAAAu16; 3];
        let mut length: SQLSMALLINT = -1;
        // SAFETY: the buffer is sized for the call and the handle is live.
        let rc = unsafe {
            SQLGetDiagFieldW(
                SQL_HANDLE_DBC,
                dbc_handle,
                1,
                SQL_DIAG_CONNECTION_NAME,
                buffer.as_mut_ptr().cast(),
                6,
                &mut length,
            )
        };
        assert_eq!(rc, SQL_SUCCESS_WITH_INFO);
        assert_eq!(buffer[0], u16::from(b'm'));
        assert_eq!(buffer[1], u16::from(b'o'));
        assert_eq!(buffer[2], 0);
        assert_eq!(length, 8);

        // "ODBC 3.0" with ANSI 4 / W 4.
        let mut buffer = [0xAAu8; 4];
        let mut length: SQLSMALLINT = -1;
        // SAFETY: the buffer is sized for the call and the handle is live.
        let rc = unsafe {
            SQLGetDiagField(
                SQL_HANDLE_DBC,
                dbc_handle,
                1,
                SQL_DIAG_SUBCLASS_ORIGIN,
                buffer.as_mut_ptr().cast(),
                buffer.len() as SQLSMALLINT,
                &mut length,
            )
        };
        assert_eq!(rc, SQL_SUCCESS_WITH_INFO);
        assert_eq!(&buffer[..3], b"ODB");
        assert_eq!(buffer[3], 0);
        assert_eq!(length, 8);
        let mut buffer = [0xAAAAu16; 2];
        let mut length: SQLSMALLINT = -1;
        // SAFETY: the buffer is sized for the call and the handle is live.
        let rc = unsafe {
            SQLGetDiagFieldW(
                SQL_HANDLE_DBC,
                dbc_handle,
                1,
                SQL_DIAG_SUBCLASS_ORIGIN,
                buffer.as_mut_ptr().cast(),
                4,
                &mut length,
            )
        };
        assert_eq!(rc, SQL_SUCCESS_WITH_INFO);
        assert_eq!(buffer[0], u16::from(b'O'));
        assert_eq!(buffer[1], 0);
        assert_eq!(length, 16);

        // "db.example" with ANSI 6 / W 6.
        let mut buffer = [0xAAu8; 6];
        let mut length: SQLSMALLINT = -1;
        // SAFETY: the buffer is sized for the call and the handle is live.
        let rc = unsafe {
            SQLGetDiagField(
                SQL_HANDLE_DBC,
                dbc_handle,
                1,
                SQL_DIAG_SERVER_NAME,
                buffer.as_mut_ptr().cast(),
                buffer.len() as SQLSMALLINT,
                &mut length,
            )
        };
        assert_eq!(rc, SQL_SUCCESS_WITH_INFO);
        assert_eq!(&buffer[..5], b"db.ex");
        assert_eq!(buffer[5], 0);
        assert_eq!(length, 10);
        let mut buffer = [0xAAAAu16; 3];
        let mut length: SQLSMALLINT = -1;
        // SAFETY: the buffer is sized for the call and the handle is live.
        let rc = unsafe {
            SQLGetDiagFieldW(
                SQL_HANDLE_DBC,
                dbc_handle,
                1,
                SQL_DIAG_SERVER_NAME,
                buffer.as_mut_ptr().cast(),
                6,
                &mut length,
            )
        };
        assert_eq!(rc, SQL_SUCCESS_WITH_INFO);
        assert_eq!(buffer[0], u16::from(b'd'));
        assert_eq!(buffer[1], u16::from(b'b'));
        assert_eq!(buffer[2], 0);
        assert_eq!(length, 20);

        // No truncation record was posted.
        let (rc, number) = read_int_ansi(SQL_HANDLE_DBC, dbc_handle, 0, SQL_DIAG_NUMBER);
        assert_eq!(rc, SQL_SUCCESS);
        assert_eq!(number, 1);
        // SAFETY: a record past the end writes nothing.
        assert_eq!(
            unsafe {
                SQLGetDiagRec(
                    SQL_HANDLE_DBC,
                    dbc_handle,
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

        assert_eq!(handles::free(SQL_HANDLE_DBC, dbc_handle), SQL_SUCCESS);
        assert_eq!(
            handles::free(SQL_HANDLE_ENV, handles::to_handle(env_id.get())),
            SQL_SUCCESS
        );
    }

    #[test]
    fn new_string_fields_reject_negative_and_odd_lengths() {
        let (env_id, dbc_id) = config_failed_dbc("DSN=mock;Server=db.example;");
        let dbc_handle = handles::to_handle(dbc_id.get());

        for identifier in [
            SQL_DIAG_SUBCLASS_ORIGIN,
            SQL_DIAG_CONNECTION_NAME,
            SQL_DIAG_SERVER_NAME,
        ] {
            let mut buffer = [0xAAu8; 32];
            let mut length: SQLSMALLINT = -1;
            // SAFETY: the buffer is sized and the handle is live.
            let rc = unsafe {
                SQLGetDiagField(
                    SQL_HANDLE_DBC,
                    dbc_handle,
                    1,
                    identifier,
                    buffer.as_mut_ptr().cast(),
                    -1,
                    &mut length,
                )
            };
            assert_eq!(rc, SQL_ERROR, "identifier {identifier}");
            assert_eq!(buffer, [0xAAu8; 32], "identifier {identifier}");
            assert_eq!(length, -1, "identifier {identifier}");

            let mut buffer = [0xAAAAu16; 16];
            let mut length: SQLSMALLINT = -1;
            // SAFETY: the buffer is sized and the handle is live.
            let rc = unsafe {
                SQLGetDiagFieldW(
                    SQL_HANDLE_DBC,
                    dbc_handle,
                    1,
                    identifier,
                    buffer.as_mut_ptr().cast(),
                    -1,
                    &mut length,
                )
            };
            assert_eq!(rc, SQL_ERROR, "identifier {identifier}");
            assert_eq!(buffer, [0xAAAAu16; 16], "identifier {identifier}");
            assert_eq!(length, -1, "identifier {identifier}");

            let mut buffer = [0xAAAAu16; 16];
            let mut length: SQLSMALLINT = -1;
            // SAFETY: the buffer is sized and the handle is live.
            let rc = unsafe {
                SQLGetDiagFieldW(
                    SQL_HANDLE_DBC,
                    dbc_handle,
                    1,
                    identifier,
                    buffer.as_mut_ptr().cast(),
                    7,
                    &mut length,
                )
            };
            assert_eq!(rc, SQL_ERROR, "identifier {identifier}");
            assert_eq!(buffer, [0xAAAAu16; 16], "identifier {identifier}");
            assert_eq!(length, -1, "identifier {identifier}");
        }

        let (rc, number) = read_int_ansi(SQL_HANDLE_DBC, dbc_handle, 0, SQL_DIAG_NUMBER);
        assert_eq!(rc, SQL_SUCCESS);
        assert_eq!(number, 1);

        assert_eq!(handles::free(SQL_HANDLE_DBC, dbc_handle), SQL_SUCCESS);
        assert_eq!(
            handles::free(SQL_HANDLE_ENV, handles::to_handle(env_id.get())),
            SQL_SUCCESS
        );
    }

    #[test]
    fn new_string_fields_tolerate_null_and_zero_length() {
        let (env_id, dbc_id) = config_failed_dbc("DSN=mock;Server=db.example;");
        let dbc_handle = handles::to_handle(dbc_id.get());

        for (identifier, expected_bytes) in [
            (SQL_DIAG_SUBCLASS_ORIGIN, 8),
            (SQL_DIAG_CONNECTION_NAME, 4),
            (SQL_DIAG_SERVER_NAME, 10),
        ] {
            let mut length: SQLSMALLINT = -1;
            // SAFETY: a null pointer is deliberately passed.
            let rc = unsafe {
                SQLGetDiagField(
                    SQL_HANDLE_DBC,
                    dbc_handle,
                    1,
                    identifier,
                    std::ptr::null_mut(),
                    64,
                    &mut length,
                )
            };
            assert_eq!(rc, SQL_SUCCESS, "identifier {identifier}");
            assert_eq!(length, expected_bytes, "identifier {identifier}");

            let mut buffer = [0xAAu8; 32];
            let mut length: SQLSMALLINT = -1;
            // SAFETY: the buffer is sized and the handle is live.
            let rc = unsafe {
                SQLGetDiagField(
                    SQL_HANDLE_DBC,
                    dbc_handle,
                    1,
                    identifier,
                    buffer.as_mut_ptr().cast(),
                    0,
                    &mut length,
                )
            };
            assert_eq!(rc, SQL_SUCCESS, "identifier {identifier}");
            assert_eq!(buffer, [0xAAu8; 32], "identifier {identifier}");
            assert_eq!(length, expected_bytes, "identifier {identifier}");

            let mut length: SQLSMALLINT = -1;
            // SAFETY: a null pointer is deliberately passed.
            let rc = unsafe {
                SQLGetDiagFieldW(
                    SQL_HANDLE_DBC,
                    dbc_handle,
                    1,
                    identifier,
                    std::ptr::null_mut(),
                    64,
                    &mut length,
                )
            };
            assert_eq!(rc, SQL_SUCCESS, "identifier {identifier}");
            assert_eq!(length, expected_bytes * 2, "identifier {identifier}");

            let mut buffer = [0xAAAAu16; 16];
            let mut length: SQLSMALLINT = -1;
            // SAFETY: the buffer is sized and the handle is live.
            let rc = unsafe {
                SQLGetDiagFieldW(
                    SQL_HANDLE_DBC,
                    dbc_handle,
                    1,
                    identifier,
                    buffer.as_mut_ptr().cast(),
                    0,
                    &mut length,
                )
            };
            assert_eq!(rc, SQL_SUCCESS, "identifier {identifier}");
            assert_eq!(buffer, [0xAAAAu16; 16], "identifier {identifier}");
            assert_eq!(length, expected_bytes * 2, "identifier {identifier}");
        }

        assert_eq!(handles::free(SQL_HANDLE_DBC, dbc_handle), SQL_SUCCESS);
        assert_eq!(
            handles::free(SQL_HANDLE_ENV, handles::to_handle(env_id.get())),
            SQL_SUCCESS
        );
    }

    #[test]
    fn diag_field_new_string_fields_ansi_w_parity() {
        let (env_id, dbc_id) = config_failed_dbc("DSN=mock;Server=db.example;");
        let dbc_handle = handles::to_handle(dbc_id.get());

        for identifier in [
            SQL_DIAG_SUBCLASS_ORIGIN,
            SQL_DIAG_CONNECTION_NAME,
            SQL_DIAG_SERVER_NAME,
        ] {
            let (ansi_rc, ansi_text, ansi_length) =
                read_ansi(SQL_HANDLE_DBC, dbc_handle, 1, identifier);
            let (wide_rc, wide_text, wide_length) =
                read_wide(SQL_HANDLE_DBC, dbc_handle, 1, identifier);
            assert_eq!(ansi_rc, SQL_SUCCESS, "identifier {identifier}");
            assert_eq!(wide_rc, SQL_SUCCESS, "identifier {identifier}");
            assert_eq!(ansi_text, wide_text, "identifier {identifier}");
            assert_eq!(wide_length, ansi_length * 2, "identifier {identifier}");
        }

        assert_eq!(handles::free(SQL_HANDLE_DBC, dbc_handle), SQL_SUCCESS);
        assert_eq!(
            handles::free(SQL_HANDLE_ENV, handles::to_handle(env_id.get())),
            SQL_SUCCESS
        );
    }
}
