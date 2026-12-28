use crate::*;
use flex_odbc::odbc::convert::types::CType;
use flex_odbc::platform::decode_ansi;

pub const SQL_NTS_LEN: SQLSMALLINT = -3;

/// Diagnostic identifier for the record count (`SQLGetDiagField`).
pub const SQL_DIAG_NUMBER: SQLSMALLINT = 2;

/// Diagnostic identifier for the cursor row count (`SQLGetDiagField`).
pub const SQL_DIAG_CURSOR_ROW_COUNT: SQLSMALLINT = -1249;

/// Diagnostic message buffer size. Matches the baseline capture tool so replay
/// observes the same truncation (`SQL_SUCCESS_WITH_INFO`) results.
pub(crate) const DIAG_MESSAGE_LENGTH: usize = 1024;
// -------------------------------------------------------------------------
// Library-level ODBC wrappers
// -------------------------------------------------------------------------

/// `SQLAllocHandle`.
pub fn alloc_handle(handle_type: SQLSMALLINT, input: SQLHANDLE) -> (SQLRETURN, SQLHANDLE) {
    let mut output: SQLHANDLE = std::ptr::null_mut();
    // SAFETY: the input handle is valid for the handle type and the output
    // pointer is valid.
    let return_code = unsafe { SQLAllocHandle(handle_type, input, &mut output) };
    (return_code, output)
}

pub fn alloc_env() -> SQLHENV {
    let (return_code, env) = alloc_handle(SQL_HANDLE_ENV, std::ptr::null_mut());
    assert_eq!(
        return_code, SQL_SUCCESS,
        "SQLAllocHandle(ENV) failed; is the sidecar built and configured?"
    );
    assert!(!env.is_null());
    env
}

pub fn alloc_connect(env: SQLHENV) -> SQLHDBC {
    let (return_code, dbc) = alloc_handle(SQL_HANDLE_DBC, env);
    assert_eq!(return_code, SQL_SUCCESS, "SQLAllocHandle(DBC) failed");
    assert!(!dbc.is_null());
    dbc
}

/// `SQLSetEnvAttr`.
pub fn set_env_attr(env: SQLHENV, attribute: SQLINTEGER, value: SQLLEN) -> SQLRETURN {
    // SAFETY: the handle is live and ValuePtr is the integer value itself.
    unsafe { SQLSetEnvAttr(env, attribute, value as SQLPOINTER, 0) }
}

/// `SQLSetConnectAttr` with the raw `ValuePtr` and `StringLength`.
pub fn set_connect_attr(
    dbc: SQLHDBC,
    attribute: SQLINTEGER,
    value: SQLPOINTER,
    string_length: SQLINTEGER,
) -> SQLRETURN {
    // SAFETY: the handle is live and ValuePtr is forwarded as captured; the
    // caller owns whatever it points at.
    unsafe { SQLSetConnectAttr(dbc, attribute, value, string_length) }
}

/// `SQLGetDiagField` for `SQL_DIAG_NUMBER`.
pub fn get_diag_field(handle_type: SQLSMALLINT, handle: SQLHANDLE) -> (SQLRETURN, i32) {
    let mut count: SQLINTEGER = 0;
    let mut length: SQLSMALLINT = 0;
    // SAFETY: the buffer is sized for a SQLINTEGER diagnostic field.
    let return_code = unsafe {
        SQLGetDiagField(
            handle_type,
            handle,
            0,
            SQL_DIAG_NUMBER,
            &mut count as *mut SQLINTEGER as SQLPOINTER,
            std::mem::size_of::<SQLINTEGER>() as SQLSMALLINT,
            &mut length,
        )
    };
    (return_code, count)
}

/// `SQLGetDiagField` for `SQL_DIAG_CURSOR_ROW_COUNT`.
pub fn get_diag_cursor_row_count(
    handle_type: SQLSMALLINT,
    handle: SQLHANDLE,
) -> (SQLRETURN, SQLLEN) {
    let mut count: SQLLEN = 0;
    let mut length: SQLSMALLINT = 0;
    // SAFETY: the buffer is sized for the SQLLEN diagnostic field.
    let return_code = unsafe {
        SQLGetDiagField(
            handle_type,
            handle,
            0,
            SQL_DIAG_CURSOR_ROW_COUNT,
            &mut count as *mut SQLLEN as SQLPOINTER,
            std::mem::size_of::<SQLLEN>() as SQLSMALLINT,
            &mut length,
        )
    };
    (return_code, count)
}

pub fn driver_connect(dbc: SQLHDBC, input: &mut [u8], out: &mut [u8]) -> (SQLRETURN, SQLSMALLINT) {
    let mut out_len: SQLSMALLINT = 0;
    // SAFETY: input is NUL-terminated and out is writable for its length.
    let return_code = unsafe {
        SQLDriverConnect(
            dbc,
            std::ptr::null_mut(),
            input.as_mut_ptr(),
            SQL_NTS_LEN,
            out.as_mut_ptr(),
            out.len() as SQLSMALLINT,
            &mut out_len,
            SQL_DRIVER_NOPROMPT,
        )
    };
    (return_code, out_len)
}

/// `SQLConnect`. `user` and `auth` are null when not supplied.
pub fn connect(
    dbc: SQLHDBC,
    server: &mut [u8],
    user: Option<&mut [u8]>,
    auth: Option<&mut [u8]>,
) -> SQLRETURN {
    let (user_ptr, user_len) = connect_argument(user);
    let (auth_ptr, auth_len) = connect_argument(auth);
    // SAFETY: the server buffer is NUL-terminated; user and auth are either
    // NUL-terminated or null with length zero.
    unsafe {
        SQLConnect(
            dbc,
            server.as_mut_ptr(),
            SQL_NTS_LEN,
            user_ptr,
            user_len,
            auth_ptr,
            auth_len,
        )
    }
}

pub(crate) fn connect_argument(value: Option<&mut [u8]>) -> (*mut SQLCHAR, SQLSMALLINT) {
    match value {
        Some(bytes) => (bytes.as_mut_ptr(), SQL_NTS_LEN),
        None => (std::ptr::null_mut(), 0),
    }
}

pub fn disconnect(dbc: SQLHDBC) -> SQLRETURN {
    // SAFETY: the handle is live.
    unsafe { SQLDisconnect(dbc) }
}

/// `SQLPrepare`. `text` is null when the caller supplies a null
/// `StatementText` pointer.
pub fn prepare(stmt: SQLHSTMT, text: Option<&mut [u8]>, length: SQLINTEGER) -> SQLRETURN {
    let pointer = text.map_or(std::ptr::null_mut(), |bytes| bytes.as_mut_ptr());
    // SAFETY: the statement handle is live and the text buffer (when present)
    // is readable for the supplied length or NUL-terminated.
    unsafe { SQLPrepare(stmt, pointer, length) }
}

/// `SQLExecDirect`. `text` is null when the caller supplies a null
/// `StatementText` pointer.
pub fn exec_direct(stmt: SQLHSTMT, text: Option<&mut [u8]>, length: SQLINTEGER) -> SQLRETURN {
    let pointer = text.map_or(std::ptr::null_mut(), |bytes| bytes.as_mut_ptr());
    // SAFETY: the statement handle is live and the text buffer (when present)
    // is readable for the supplied length or NUL-terminated.
    unsafe { SQLExecDirect(stmt, pointer, length) }
}

/// `SQLExecute`: execute the query stored by `SQLPrepare`.
pub fn execute(stmt: SQLHSTMT) -> SQLRETURN {
    // SAFETY: the statement handle is live.
    unsafe { SQLExecute(stmt) }
}

/// `SQLMoreResults`: advance to the next result set or row count of a batch.
pub fn more_results(stmt: SQLHSTMT) -> SQLRETURN {
    // SAFETY: the statement handle is live.
    unsafe { SQLMoreResults(stmt) }
}

/// `SQLParamData`: the return code and the `ValuePtrPtr` token.
pub fn param_data(stmt: SQLHSTMT) -> (SQLRETURN, usize) {
    let mut value: SQLPOINTER = std::ptr::null_mut();
    // SAFETY: the statement handle is live and the output cell is valid.
    let return_code = unsafe { SQLParamData(stmt, &mut value) };
    (return_code, value as usize)
}

/// `SQLPutData`. A null `data` passes a null `DataPtr` (for `SQL_NULL_DATA`).
pub fn put_data(stmt: SQLHSTMT, data: Option<&[u8]>, length: SQLLEN) -> SQLRETURN {
    let pointer = data.map_or(std::ptr::null_mut(), |data| data.as_ptr().cast_mut().cast());
    // SAFETY: the statement handle is live and the pointer is valid for the
    // length the caller chose.
    unsafe { SQLPutData(stmt, pointer, length) }
}

/// `SQLBindParameter`. A null `value` is a NULL or data-at-execution parameter
/// when the indicator says so; it is not an unbind.
#[allow(clippy::too_many_arguments)]
pub fn bind_parameter(
    stmt: SQLHSTMT,
    parameter_number: SQLUSMALLINT,
    input_output_type: SQLSMALLINT,
    value_type: SQLSMALLINT,
    parameter_type: SQLSMALLINT,
    column_size: SQLULEN,
    decimal_digits: SQLSMALLINT,
    value: *mut std::ffi::c_void,
    buffer_length: SQLLEN,
    indicator: *mut SQLLEN,
) -> SQLRETURN {
    // SAFETY: the statement handle is live; the caller keeps the value and
    // indicator buffers valid while the binding is in effect.
    unsafe {
        SQLBindParameter(
            stmt,
            parameter_number,
            input_output_type,
            value_type,
            parameter_type,
            column_size,
            decimal_digits,
            value,
            buffer_length,
            indicator,
        )
    }
}

/// `SQLGetStmtAttr` with a `SQLHDESC` output buffer.
pub fn get_stmt_attr_handle(stmt: SQLHSTMT, attribute: SQLINTEGER) -> (SQLRETURN, SQLHDESC) {
    let mut handle: SQLHDESC = std::ptr::null_mut();
    // SAFETY: the statement handle is live and the output buffer is valid for
    // the SQLULEN width the descriptor attributes use.
    let return_code = unsafe {
        SQLGetStmtAttr(
            stmt,
            attribute,
            (&mut handle as *mut SQLHDESC).cast(),
            0,
            std::ptr::null_mut(),
        )
    };
    (return_code, handle)
}

/// `SQLSetStmtAttr` with a descriptor (or null) `ValuePtr`.
pub fn set_stmt_attr_handle(
    stmt: SQLHSTMT,
    attribute: SQLINTEGER,
    value: Option<SQLHDESC>,
) -> SQLRETURN {
    let pointer = value.map_or(std::ptr::null_mut(), |handle| handle.cast());
    // SAFETY: the statement handle is live and ValuePtr is a handle or null.
    unsafe { SQLSetStmtAttr(stmt, attribute, pointer, 0) }
}

/// The C width an integer descriptor field's documented type names.
fn descriptor_numeric_width(field: SQLUSMALLINT) -> usize {
    match field {
        SQL_DESC_ALLOC_TYPE
        | SQL_DESC_COUNT
        | SQL_DESC_CONCISE_TYPE
        | SQL_DESC_TYPE
        | SQL_DESC_PRECISION
        | SQL_DESC_SCALE
        | SQL_DESC_NULLABLE
        | SQL_DESC_UNSIGNED
        | SQL_DESC_SEARCHABLE
        | SQL_DESC_FIXED_PREC_SCALE
        | SQL_DESC_UNNAMED
        | SQL_DESC_PARAMETER_TYPE => std::mem::size_of::<SQLUSMALLINT>(),
        SQL_DESC_BIND_TYPE
        | SQL_DESC_AUTO_UNIQUE_VALUE
        | SQL_DESC_CASE_SENSITIVE
        | SQL_DESC_DATETIME_INTERVAL_PRECISION
        | SQL_DESC_DISPLAY_SIZE
        | SQL_DESC_NUM_PREC_RADIX
        | SQL_DESC_UPDATABLE => std::mem::size_of::<SQLUINTEGER>(),
        _ => std::mem::size_of::<SQLULEN>(),
    }
}

/// Interpret a zeroed pointer-sized buffer at a descriptor field's documented
/// width, sign-extending a narrower integer.
pub(crate) fn descriptor_numeric_value(
    field: SQLUSMALLINT,
    buffer: &[u8; std::mem::size_of::<SQLLEN>()],
) -> SQLLEN {
    match descriptor_numeric_width(field) {
        width if width == std::mem::size_of::<SQLUSMALLINT>() => {
            i16::from_ne_bytes([buffer[0], buffer[1]]) as SQLLEN
        }
        width if width == std::mem::size_of::<SQLUINTEGER>() => {
            i32::from_ne_bytes([buffer[0], buffer[1], buffer[2], buffer[3]]) as SQLLEN
        }
        _ => SQLLEN::from_ne_bytes(*buffer),
    }
}

/// `SQLGetDescField` for a numeric field, read at its documented width.
pub fn get_desc_field_numeric(
    desc: SQLHDESC,
    rec: SQLSMALLINT,
    field: SQLSMALLINT,
) -> (SQLRETURN, SQLLEN) {
    let mut buffer = [0u8; std::mem::size_of::<SQLLEN>()];
    // SAFETY: the descriptor handle is live and the output buffer is valid for
    // a pointer-sized integer.
    let return_code = unsafe {
        SQLGetDescField(
            desc,
            rec,
            field,
            buffer.as_mut_ptr().cast(),
            0,
            std::ptr::null_mut(),
        )
    };
    (
        return_code,
        descriptor_numeric_value(field as SQLUSMALLINT, &buffer),
    )
}

/// `SQLGetDescField` for a pointer field: whether the returned pointer is
/// non-null.
pub fn get_desc_field_pointer(
    desc: SQLHDESC,
    rec: SQLSMALLINT,
    field: SQLSMALLINT,
) -> (SQLRETURN, bool) {
    let mut value: SQLPOINTER = std::ptr::null_mut();
    // SAFETY: the descriptor handle is live and the output buffer is valid for
    // a pointer.
    let return_code = unsafe {
        SQLGetDescField(
            desc,
            rec,
            field,
            (&mut value as *mut SQLPOINTER).cast(),
            0,
            std::ptr::null_mut(),
        )
    };
    (return_code, !value.is_null())
}

/// `SQLGetDescField` for a character field: the decoded text and the
/// untruncated `StringLengthPtr`.
pub fn get_desc_field_character(
    desc: SQLHDESC,
    rec: SQLSMALLINT,
    field: SQLSMALLINT,
    buffer_length: SQLINTEGER,
) -> (SQLRETURN, Option<String>, SQLINTEGER) {
    let mut buffer = vec![0u8; usize::try_from(buffer_length).unwrap_or(0).max(1)];
    let mut length: SQLINTEGER = 0;
    // SAFETY: the descriptor handle is live and the buffer is writable for the
    // non-negative buffer length (a negative length writes nothing).
    let return_code = unsafe {
        SQLGetDescField(
            desc,
            rec,
            field,
            buffer.as_mut_ptr().cast(),
            buffer_length,
            &mut length,
        )
    };
    let text = if return_code == SQL_SUCCESS || return_code == SQL_SUCCESS_WITH_INFO {
        let end = buffer
            .iter()
            .position(|byte| *byte == 0)
            .unwrap_or(buffer.len());
        Some(decode_ansi(&buffer[..end]))
    } else {
        None
    };
    (return_code, text, length)
}

/// `SQLGetDescFieldW` for a numeric field, read at its documented width.
pub fn get_desc_field_numeric_w(
    desc: SQLHDESC,
    rec: SQLSMALLINT,
    field: SQLSMALLINT,
) -> (SQLRETURN, SQLLEN) {
    let mut buffer = [0u8; std::mem::size_of::<SQLLEN>()];
    // SAFETY: the descriptor handle is live and the output buffer is valid for
    // a pointer-sized integer.
    let return_code = unsafe {
        SQLGetDescFieldW(
            desc,
            rec,
            field,
            buffer.as_mut_ptr().cast(),
            0,
            std::ptr::null_mut(),
        )
    };
    (
        return_code,
        descriptor_numeric_value(field as SQLUSMALLINT, &buffer),
    )
}

/// `SQLGetDescFieldW` for a pointer field: whether the returned pointer is
/// non-null.
pub fn get_desc_field_pointer_w(
    desc: SQLHDESC,
    rec: SQLSMALLINT,
    field: SQLSMALLINT,
) -> (SQLRETURN, bool) {
    let mut value: SQLPOINTER = std::ptr::null_mut();
    // SAFETY: the descriptor handle is live and the output buffer is valid for
    // a pointer.
    let return_code = unsafe {
        SQLGetDescFieldW(
            desc,
            rec,
            field,
            (&mut value as *mut SQLPOINTER).cast(),
            0,
            std::ptr::null_mut(),
        )
    };
    (return_code, !value.is_null())
}

/// `SQLGetDescFieldW` for a character field: the decoded UTF-16LE text (`None`
/// for a null buffer) and the untruncated byte `StringLengthPtr`.
pub fn get_desc_field_character_w(
    desc: SQLHDESC,
    rec: SQLSMALLINT,
    field: SQLSMALLINT,
    buffer_length: SQLINTEGER,
    null_buffer: bool,
) -> (SQLRETURN, Option<String>, SQLINTEGER) {
    let units = usize::try_from(buffer_length).unwrap_or(0).div_ceil(2) + 1;
    let mut buffer = vec![0u16; units];
    let pointer = if null_buffer {
        std::ptr::null_mut()
    } else {
        buffer.as_mut_ptr().cast()
    };
    let mut length: SQLINTEGER = 0;
    // SAFETY: the descriptor handle is live and the buffer is writable for the
    // non-negative byte length (a negative length writes nothing).
    let return_code =
        unsafe { SQLGetDescFieldW(desc, rec, field, pointer, buffer_length, &mut length) };
    let text = if return_code == SQL_SUCCESS || return_code == SQL_SUCCESS_WITH_INFO {
        if null_buffer {
            None
        } else {
            let end = buffer
                .iter()
                .position(|unit| *unit == 0)
                .unwrap_or(buffer.len());
            Some(String::from_utf16_lossy(&buffer[..end]))
        }
    } else {
        None
    };
    (return_code, text, length)
}

/// `SQLGetDescRec`: the seven record fields. `None` suppresses an output.
#[allow(clippy::too_many_arguments)]
pub fn get_desc_rec(
    desc: SQLHDESC,
    rec: SQLSMALLINT,
    name: Option<&mut [u8]>,
    buffer_length: SQLSMALLINT,
    string_length: Option<&mut SQLSMALLINT>,
    type_: Option<&mut SQLSMALLINT>,
    sub_type: Option<&mut SQLSMALLINT>,
    length: Option<&mut SQLLEN>,
    precision: Option<&mut SQLSMALLINT>,
    scale: Option<&mut SQLSMALLINT>,
    nullable: Option<&mut SQLSMALLINT>,
) -> SQLRETURN {
    let name_pointer = name.map_or(std::ptr::null_mut::<SQLCHAR>(), |buffer| {
        buffer.as_mut_ptr().cast::<SQLCHAR>()
    });
    let string_length_pointer =
        string_length.map_or(std::ptr::null_mut(), |value| value as *mut SQLSMALLINT);
    let type_pointer = type_.map_or(std::ptr::null_mut(), |value| value as *mut SQLSMALLINT);
    let sub_type_pointer = sub_type.map_or(std::ptr::null_mut(), |value| value as *mut SQLSMALLINT);
    let length_pointer = length.map_or(std::ptr::null_mut(), |value| value as *mut SQLLEN);
    let precision_pointer =
        precision.map_or(std::ptr::null_mut(), |value| value as *mut SQLSMALLINT);
    let scale_pointer = scale.map_or(std::ptr::null_mut(), |value| value as *mut SQLSMALLINT);
    let nullable_pointer = nullable.map_or(std::ptr::null_mut(), |value| value as *mut SQLSMALLINT);
    // SAFETY: the descriptor handle is live and every output pointer is null or
    // writable for its documented width.
    unsafe {
        SQLGetDescRec(
            desc,
            rec,
            name_pointer,
            buffer_length,
            string_length_pointer,
            type_pointer,
            sub_type_pointer,
            length_pointer,
            precision_pointer,
            scale_pointer,
            nullable_pointer,
        )
    }
}

/// `SQLGetDescRecW`: the seven record fields, with a UTF-16LE name whose
/// `BufferLength`/`StringLengthPtr` count `SQLWCHAR` units. `None` suppresses an
/// output.
#[allow(clippy::too_many_arguments)]
pub fn get_desc_rec_w(
    desc: SQLHDESC,
    rec: SQLSMALLINT,
    name: Option<&mut [u16]>,
    buffer_length: SQLSMALLINT,
    string_length: Option<&mut SQLSMALLINT>,
    type_: Option<&mut SQLSMALLINT>,
    sub_type: Option<&mut SQLSMALLINT>,
    length: Option<&mut SQLLEN>,
    precision: Option<&mut SQLSMALLINT>,
    scale: Option<&mut SQLSMALLINT>,
    nullable: Option<&mut SQLSMALLINT>,
) -> SQLRETURN {
    let name_pointer = name.map_or(std::ptr::null_mut::<SQLWCHAR>(), |buffer| {
        buffer.as_mut_ptr()
    });
    let string_length_pointer =
        string_length.map_or(std::ptr::null_mut(), |value| value as *mut SQLSMALLINT);
    let type_pointer = type_.map_or(std::ptr::null_mut(), |value| value as *mut SQLSMALLINT);
    let sub_type_pointer = sub_type.map_or(std::ptr::null_mut(), |value| value as *mut SQLSMALLINT);
    let length_pointer = length.map_or(std::ptr::null_mut(), |value| value as *mut SQLLEN);
    let precision_pointer =
        precision.map_or(std::ptr::null_mut(), |value| value as *mut SQLSMALLINT);
    let scale_pointer = scale.map_or(std::ptr::null_mut(), |value| value as *mut SQLSMALLINT);
    let nullable_pointer = nullable.map_or(std::ptr::null_mut(), |value| value as *mut SQLSMALLINT);
    // SAFETY: the descriptor handle is live and every output pointer is null or
    // writable for its documented width.
    unsafe {
        SQLGetDescRecW(
            desc,
            rec,
            name_pointer,
            buffer_length,
            string_length_pointer,
            type_pointer,
            sub_type_pointer,
            length_pointer,
            precision_pointer,
            scale_pointer,
            nullable_pointer,
        )
    }
}

/// `SQLExecDirectW`: UTF-16LE text and a `SQLWCHAR`-unit length.
pub fn exec_direct_w(stmt: SQLHSTMT, text: &[u16], length: SQLINTEGER) -> SQLRETURN {
    let mut units: Vec<SQLWCHAR> = text.to_vec();
    if length == SQL_NTS_LEN as SQLINTEGER {
        units.push(0);
    }
    // SAFETY: the statement handle is live and the buffer is readable for the
    // supplied unit count or NUL-terminated.
    unsafe { SQLExecDirectW(stmt, units.as_mut_ptr(), length) }
}

/// `SQLSetDescField` for an integer field: the value travels in `ValuePtr`
/// itself and `buffer_length` is passed through.
pub fn set_desc_field_numeric(
    desc: SQLHDESC,
    rec: SQLSMALLINT,
    field: SQLSMALLINT,
    value: SQLLEN,
    buffer_length: SQLINTEGER,
) -> SQLRETURN {
    let pointer = value as usize as SQLPOINTER;
    // SAFETY: the descriptor handle is live and an integer field ignores the
    // pointer as an address.
    unsafe { SQLSetDescField(desc, rec, field, pointer, buffer_length) }
}

/// `SQLSetDescField` for a pointer field: `None` passes a null `ValuePtr`.
pub fn set_desc_field_pointer(
    desc: SQLHDESC,
    rec: SQLSMALLINT,
    field: SQLSMALLINT,
    value: Option<SQLPOINTER>,
) -> SQLRETURN {
    let pointer = value.unwrap_or(std::ptr::null_mut());
    // SAFETY: the descriptor handle is live and ValuePtr is an address.
    unsafe { SQLSetDescField(desc, rec, field, pointer, 0) }
}

/// `SQLSetDescField` for an ANSI character field. `text` includes its NUL
/// terminator; `buffer_length` is the recorded byte count.
pub fn set_desc_field_character(
    desc: SQLHDESC,
    rec: SQLSMALLINT,
    field: SQLSMALLINT,
    text: &[u8],
    buffer_length: SQLINTEGER,
) -> SQLRETURN {
    // SAFETY: the descriptor handle is live and `text` is readable for its
    // length (it includes the NUL terminator).
    unsafe { SQLSetDescField(desc, rec, field, text.as_ptr() as SQLPOINTER, buffer_length) }
}

/// `SQLSetDescRec`: write one descriptor record's fields; `None` passes a null
/// pointer for each of the three deferred pointer arguments.
#[allow(clippy::too_many_arguments)]
pub fn set_desc_rec(
    desc: SQLHDESC,
    rec: SQLSMALLINT,
    type_code: SQLSMALLINT,
    sub_type: SQLSMALLINT,
    length: SQLLEN,
    precision: SQLSMALLINT,
    scale: SQLSMALLINT,
    data_ptr: Option<SQLPOINTER>,
    string_length_ptr: Option<SQLPOINTER>,
    indicator_ptr: Option<SQLPOINTER>,
) -> SQLRETURN {
    let data = data_ptr.unwrap_or(std::ptr::null_mut());
    let string_length = string_length_ptr
        .unwrap_or(std::ptr::null_mut())
        .cast::<SQLLEN>();
    let indicator = indicator_ptr
        .unwrap_or(std::ptr::null_mut())
        .cast::<SQLLEN>();
    // SAFETY: the descriptor handle is live; the pointers are caller-owned
    // addresses that SQLSetDescRec stores without dereferencing.
    unsafe {
        SQLSetDescRec(
            desc,
            rec,
            type_code,
            sub_type,
            length,
            precision,
            scale,
            data,
            string_length,
            indicator,
        )
    }
}

/// `SQLCopyDesc`: copy every descriptor field from `source` to `target`
/// except `SQL_DESC_ALLOC_TYPE`.
pub fn copy_desc(source: SQLHDESC, target: SQLHDESC) -> SQLRETURN {
    // SAFETY: both descriptor handles are live.
    unsafe { SQLCopyDesc(source, target) }
}

/// `SQLSetDescFieldW` for an integer field: the value travels in `ValuePtr`
/// itself and `buffer_length` is passed through.
pub fn set_desc_field_numeric_w(
    desc: SQLHDESC,
    rec: SQLSMALLINT,
    field: SQLSMALLINT,
    value: SQLLEN,
    buffer_length: SQLINTEGER,
) -> SQLRETURN {
    let pointer = value as usize as SQLPOINTER;
    // SAFETY: the descriptor handle is live and an integer field ignores the
    // pointer as an address.
    unsafe { SQLSetDescFieldW(desc, rec, field, pointer, buffer_length) }
}

/// `SQLSetDescFieldW` for a pointer field: `None` passes a null `ValuePtr`.
pub fn set_desc_field_pointer_w(
    desc: SQLHDESC,
    rec: SQLSMALLINT,
    field: SQLSMALLINT,
    value: Option<SQLPOINTER>,
) -> SQLRETURN {
    let pointer = value.unwrap_or(std::ptr::null_mut());
    // SAFETY: the descriptor handle is live and ValuePtr is an address.
    unsafe { SQLSetDescFieldW(desc, rec, field, pointer, 0) }
}

/// `SQLSetDescFieldW` for a character field. `text` includes its NUL unit;
/// `buffer_length` is the recorded UTF-16LE byte count.
pub fn set_desc_field_character_w(
    desc: SQLHDESC,
    rec: SQLSMALLINT,
    field: SQLSMALLINT,
    text: &[u16],
    buffer_length: SQLINTEGER,
) -> SQLRETURN {
    // SAFETY: the descriptor handle is live and `text` is readable for its
    // unit length (it includes the NUL unit).
    unsafe { SQLSetDescFieldW(desc, rec, field, text.as_ptr() as SQLPOINTER, buffer_length) }
}

/// `SQLNumParams`: the return code and the reported parameter count.
pub fn num_params(stmt: SQLHSTMT) -> (SQLRETURN, SQLSMALLINT) {
    let mut count: SQLSMALLINT = 0;
    // SAFETY: the statement handle is live and the output pointer is valid.
    let return_code = unsafe { SQLNumParams(stmt, &mut count) };
    (return_code, count)
}

/// `SQLDescribeParam`: the return code, data type, column size, decimal digits,
/// and nullability. Outputs are zero when the call fails.
#[allow(clippy::type_complexity)]
pub fn describe_param(
    stmt: SQLHSTMT,
    parameter_number: SQLUSMALLINT,
) -> (SQLRETURN, SQLSMALLINT, SQLULEN, SQLSMALLINT, SQLSMALLINT) {
    let mut data_type: SQLSMALLINT = 0;
    let mut column_size: SQLULEN = 0;
    let mut decimal_digits: SQLSMALLINT = 0;
    let mut nullable: SQLSMALLINT = 0;
    // SAFETY: the statement handle is live and every output pointer is valid.
    let return_code = unsafe {
        SQLDescribeParam(
            stmt,
            parameter_number,
            &mut data_type,
            &mut column_size,
            &mut decimal_digits,
            &mut nullable,
        )
    };
    (
        return_code,
        data_type,
        column_size,
        decimal_digits,
        nullable,
    )
}

/// `SQLFetch`.
pub fn fetch(stmt: SQLHSTMT) -> SQLRETURN {
    // SAFETY: the statement handle is live.
    unsafe { SQLFetch(stmt) }
}

/// `SQLFetchScroll`.
pub fn fetch_scroll(
    stmt: SQLHSTMT,
    fetch_orientation: SQLSMALLINT,
    fetch_offset: SQLLEN,
) -> SQLRETURN {
    // SAFETY: the statement handle is live.
    unsafe { SQLFetchScroll(stmt, fetch_orientation, fetch_offset) }
}

/// `SQLExtendedFetch`.
pub fn extended_fetch(
    stmt: SQLHSTMT,
    fetch_orientation: SQLUSMALLINT,
    fetch_offset: SQLLEN,
) -> SQLRETURN {
    let mut row_count: SQLULEN = 0;
    let mut statuses = vec![0u16; current_rowset_size(stmt)];
    // SAFETY: the statement handle is live and both output buffers are sized
    // for the current rowset.
    unsafe {
        SQLExtendedFetch(
            stmt,
            fetch_orientation,
            fetch_offset,
            &mut row_count,
            statuses.as_mut_ptr(),
        )
    }
}

/// Run one `SQLExtendedFetch` and collect its outputs. The caller supplies the
/// rowset size read through its own driver, because a DLL-backed call cannot use
/// the linked library's registry.
pub(crate) fn extended_fetch_outcome(
    stmt: SQLHSTMT,
    rowset_size: usize,
    fetch_orientation: SQLUSMALLINT,
    fetch_offset: SQLLEN,
    call: impl FnOnce(SQLUSMALLINT, SQLLEN, *mut SQLULEN, *mut SQLUSMALLINT) -> SQLRETURN,
    bound: &BoundBuffers,
    rowset: &RowsetBuffers,
) -> ExtendedFetchOutcome {
    let mut row_count: SQLULEN = 0;
    let mut row_status = vec![0u16; rowset_size];
    let return_code = call(
        fetch_orientation,
        fetch_offset,
        &mut row_count,
        row_status.as_mut_ptr(),
    );
    let bindings = if success(return_code) {
        bound.snapshot(stmt)
    } else {
        Vec::new()
    };
    ExtendedFetchOutcome {
        return_code,
        bindings,
        row_count,
        row_status,
        stmt_rows_fetched: rowset.fetched(stmt),
        stmt_row_status: rowset.statuses(stmt, rowset_size),
    }
}

/// `SQLSetStmtAttr` with a pointer `ValuePtr`.
pub(crate) fn set_stmt_attr_pointer(
    stmt: SQLHSTMT,
    attribute: SQLINTEGER,
    pointer: SQLPOINTER,
) -> SQLRETURN {
    // SAFETY: the statement handle is live and `pointer` is a retained cell.
    unsafe { SQLSetStmtAttr(stmt, attribute, pointer, 0) }
}

/// `SQLSetStmtAttr` with the raw `ValuePtr` and `StringLength`.
pub fn set_stmt_attr(
    stmt: SQLHSTMT,
    attribute: SQLINTEGER,
    value: SQLPOINTER,
    string_length: SQLINTEGER,
) -> SQLRETURN {
    // SAFETY: the statement handle is live and ValuePtr is forwarded as
    // captured; the caller owns whatever it points at.
    unsafe { SQLSetStmtAttr(stmt, attribute, value, string_length) }
}

/// `SQLNumResultCols`: the return code and the reported column count.
pub fn num_result_cols(stmt: SQLHSTMT) -> (SQLRETURN, SQLSMALLINT) {
    let mut count: SQLSMALLINT = 0;
    // SAFETY: the statement handle is live and the output pointer is valid.
    let return_code = unsafe { SQLNumResultCols(stmt, &mut count) };
    (return_code, count)
}

/// `SQLNumResultCols` with a null `ColumnCountPtr`: the return code.
pub fn num_result_cols_null_output(stmt: SQLHSTMT) -> SQLRETURN {
    // SAFETY: the statement handle is live; the driver must not write through
    // the null output pointer.
    unsafe { SQLNumResultCols(stmt, std::ptr::null_mut()) }
}

/// `SQLDescribeCol`: the return code plus the name, untruncated name length,
/// concise type, column size, decimal digits, and nullability.
#[allow(clippy::type_complexity)]
pub fn describe_col(
    stmt: SQLHSTMT,
    column: SQLUSMALLINT,
    buffer_length: SQLSMALLINT,
    null_name: bool,
) -> (
    SQLRETURN,
    Option<String>,
    SQLSMALLINT,
    SQLSMALLINT,
    SQLULEN,
    SQLSMALLINT,
    SQLSMALLINT,
) {
    let length = usize::try_from(buffer_length).unwrap_or(0);
    let mut buffer = vec![0u8; length];
    let pointer = if null_name {
        std::ptr::null_mut()
    } else {
        buffer.as_mut_ptr().cast()
    };
    let mut name_length: SQLSMALLINT = 0;
    let mut data_type: SQLSMALLINT = 0;
    let mut column_size: SQLULEN = 0;
    let mut decimal_digits: SQLSMALLINT = 0;
    let mut nullable: SQLSMALLINT = 0;
    // SAFETY: the statement handle is live, the name buffer is writable for
    // `buffer_length` (or null when `null_name`), and the output pointers are
    // valid.
    let return_code = unsafe {
        SQLDescribeCol(
            stmt,
            column,
            pointer,
            buffer_length,
            &mut name_length,
            &mut data_type,
            &mut column_size,
            &mut decimal_digits,
            &mut nullable,
        )
    };
    let name = describe_col_name(return_code, null_name, &buffer);
    (
        return_code,
        name,
        name_length,
        data_type,
        column_size,
        decimal_digits,
        nullable,
    )
}

/// Decode a described column name from its ANSI buffer. A null name buffer
/// yields no name even though the length is still reported.
pub(crate) fn describe_col_name(
    return_code: SQLRETURN,
    null_name: bool,
    buffer: &[u8],
) -> Option<String> {
    if null_name || (return_code != SQL_SUCCESS && return_code != SQL_SUCCESS_WITH_INFO) {
        return None;
    }
    let length = buffer
        .iter()
        .position(|byte| *byte == 0)
        .unwrap_or(buffer.len());
    Some(decode_ansi(&buffer[..length]))
}

/// `SQLColAttribute` for a numeric field: the return code and the value.
pub fn col_attribute_numeric(
    stmt: SQLHSTMT,
    column: SQLUSMALLINT,
    field: SQLUSMALLINT,
) -> (SQLRETURN, SQLLEN) {
    let mut value: SQLLEN = 0;
    // SAFETY: the statement handle is live and the numeric output pointer is
    // valid; the character arguments are null and unused.
    let return_code = unsafe {
        SQLColAttribute(
            stmt,
            column,
            field,
            std::ptr::null_mut(),
            0,
            std::ptr::null_mut(),
            &mut value,
        )
    };
    (return_code, value)
}

/// `SQLColAttribute` for a character field: the return code, the text (`None`
/// for a null `CharacterAttributePtr`), and the untruncated length.
pub fn col_attribute_character(
    stmt: SQLHSTMT,
    column: SQLUSMALLINT,
    field: SQLUSMALLINT,
    buffer_length: SQLSMALLINT,
    null_buffer: bool,
) -> (SQLRETURN, Option<String>, SQLSMALLINT) {
    let length = usize::try_from(buffer_length).unwrap_or(0);
    let mut buffer = vec![0u8; length];
    let pointer = if null_buffer {
        std::ptr::null_mut()
    } else {
        buffer.as_mut_ptr().cast()
    };
    let mut string_length: SQLSMALLINT = 0;
    // SAFETY: the statement handle is live, the character buffer is writable
    // for `buffer_length` (or null), and the output pointers are valid.
    let return_code = unsafe {
        SQLColAttribute(
            stmt,
            column,
            field,
            pointer,
            buffer_length,
            &mut string_length,
            std::ptr::null_mut(),
        )
    };
    let text = attribute_text(return_code, null_buffer, &buffer);
    (return_code, text, string_length)
}

/// `SQLColAttributeW` for a character field: the return code, the decoded
/// UTF-16LE text (`None` for a null `CharacterAttributePtr`), and the
/// untruncated byte `StringLengthPtr`.
pub fn col_attribute_character_w(
    stmt: SQLHSTMT,
    column: SQLUSMALLINT,
    field: SQLUSMALLINT,
    buffer_length: SQLSMALLINT,
    null_buffer: bool,
) -> (SQLRETURN, Option<String>, SQLSMALLINT) {
    let units = usize::try_from(buffer_length)
        .unwrap_or(0)
        .div_ceil(2)
        .max(1);
    let mut buffer = vec![0u16; units];
    let pointer = if null_buffer {
        std::ptr::null_mut()
    } else {
        buffer.as_mut_ptr().cast()
    };
    let mut string_length: SQLSMALLINT = 0;
    // SAFETY: the statement handle is live, the character buffer is writable
    // for `buffer_length` bytes (or null), and the output pointers are valid.
    let return_code = unsafe {
        SQLColAttributeW(
            stmt,
            column,
            field,
            pointer,
            buffer_length,
            &mut string_length,
            std::ptr::null_mut(),
        )
    };
    let text = attribute_text_wide(return_code, null_buffer, &buffer);
    (return_code, text, string_length)
}

/// `SQLRowCount`: the return code and the cached row count.
pub fn row_count(stmt: SQLHSTMT) -> (SQLRETURN, SQLLEN) {
    let mut count: SQLLEN = 0;
    // SAFETY: the statement handle is live and the output pointer is valid.
    let return_code = unsafe { SQLRowCount(stmt, &mut count) };
    (return_code, count)
}

/// `SQLGetTypeInfo`: the catalog result set is read with the existing metadata
/// and fetch methods.
pub fn get_type_info(stmt: SQLHSTMT, data_type: SQLSMALLINT) -> SQLRETURN {
    // SAFETY: the statement handle is live.
    unsafe { SQLGetTypeInfo(stmt, data_type) }
}

/// `SQLTables`: the catalog result set is read with the existing metadata and
/// fetch methods. Each filter carries its null/NTS/explicit shape.
pub fn tables(
    stmt: SQLHSTMT,
    mut catalog: FilterArg,
    mut schema: FilterArg,
    mut table: FilterArg,
    mut table_type: FilterArg,
) -> SQLRETURN {
    let (catalog_ptr, catalog_len) = catalog.pointer_length();
    let (schema_ptr, schema_len) = schema.pointer_length();
    let (table_ptr, table_len) = table.pointer_length();
    let (table_type_ptr, table_type_len) = table_type.pointer_length();
    // SAFETY: the statement handle is live and each non-null filter buffer is
    // readable for its length (or NUL-terminated for SQL_NTS).
    unsafe {
        SQLTables(
            stmt,
            catalog_ptr,
            catalog_len,
            schema_ptr,
            schema_len,
            table_ptr,
            table_len,
            table_type_ptr,
            table_type_len,
        )
    }
}

/// `SQLColumns`: the catalog result set is read with the existing metadata and
/// fetch methods. Each filter carries its null/NTS/explicit shape.
pub fn columns(
    stmt: SQLHSTMT,
    mut catalog: FilterArg,
    mut schema: FilterArg,
    mut table: FilterArg,
    mut column: FilterArg,
) -> SQLRETURN {
    let (catalog_ptr, catalog_len) = catalog.pointer_length();
    let (schema_ptr, schema_len) = schema.pointer_length();
    let (table_ptr, table_len) = table.pointer_length();
    let (column_ptr, column_len) = column.pointer_length();
    // SAFETY: the statement handle is live and each non-null filter buffer is
    // readable for its length (or NUL-terminated for SQL_NTS).
    unsafe {
        SQLColumns(
            stmt,
            catalog_ptr,
            catalog_len,
            schema_ptr,
            schema_len,
            table_ptr,
            table_len,
            column_ptr,
            column_len,
        )
    }
}

/// `SQLPrimaryKeys`: the catalog result set is read with the existing metadata
/// and fetch methods. The catalog/schema filters carry their null/NTS/explicit
/// shape; the table filter is required.
pub fn primary_keys(
    stmt: SQLHSTMT,
    mut catalog: FilterArg,
    mut schema: FilterArg,
    mut table: FilterArg,
) -> SQLRETURN {
    let (catalog_ptr, catalog_len) = catalog.pointer_length();
    let (schema_ptr, schema_len) = schema.pointer_length();
    let (table_ptr, table_len) = table.pointer_length();
    // SAFETY: the statement handle is live and each non-null filter buffer is
    // readable for its length (or NUL-terminated for SQL_NTS).
    unsafe {
        SQLPrimaryKeys(
            stmt,
            catalog_ptr,
            catalog_len,
            schema_ptr,
            schema_len,
            table_ptr,
            table_len,
        )
    }
}

/// `SQLStatistics`: the catalog result set is read with the existing metadata
/// and fetch methods. The catalog/schema filters carry their null/NTS/explicit
/// shape; the table filter is required. `unique` and `reserved` are forwarded.
pub fn statistics(
    stmt: SQLHSTMT,
    mut catalog: FilterArg,
    mut schema: FilterArg,
    mut table: FilterArg,
    unique: SQLUSMALLINT,
    reserved: SQLUSMALLINT,
) -> SQLRETURN {
    let (catalog_ptr, catalog_len) = catalog.pointer_length();
    let (schema_ptr, schema_len) = schema.pointer_length();
    let (table_ptr, table_len) = table.pointer_length();
    // SAFETY: the statement handle is live and each non-null filter buffer is
    // readable for its length (or NUL-terminated for SQL_NTS).
    unsafe {
        SQLStatistics(
            stmt,
            catalog_ptr,
            catalog_len,
            schema_ptr,
            schema_len,
            table_ptr,
            table_len,
            unique,
            reserved,
        )
    }
}

/// `SQLSpecialColumns`: the catalog result set is read with the existing
/// metadata and fetch methods. The catalog/schema filters carry their
/// null/NTS/explicit shape; the table filter is required. `identifier_type`,
/// `scope`, and `nullable` are forwarded.
#[allow(clippy::too_many_arguments)]
pub fn special_columns(
    stmt: SQLHSTMT,
    identifier_type: SQLSMALLINT,
    mut catalog: FilterArg,
    mut schema: FilterArg,
    mut table: FilterArg,
    scope: SQLSMALLINT,
    nullable: SQLSMALLINT,
) -> SQLRETURN {
    let (catalog_ptr, catalog_len) = catalog.pointer_length();
    let (schema_ptr, schema_len) = schema.pointer_length();
    let (table_ptr, table_len) = table.pointer_length();
    // SAFETY: the statement handle is live and each non-null filter buffer is
    // readable for its length (or NUL-terminated for SQL_NTS).
    unsafe {
        SQLSpecialColumns(
            stmt,
            identifier_type,
            catalog_ptr,
            catalog_len,
            schema_ptr,
            schema_len,
            table_ptr,
            table_len,
            scope,
            nullable,
        )
    }
}

/// `SQLProcedures`: the catalog result set is read with the existing metadata
/// and fetch methods. All three filters carry their null/NTS/explicit shape;
/// the catalog is a literal value and the schema/procedure names are patterns
/// the backend interprets.
pub fn procedures(
    stmt: SQLHSTMT,
    mut catalog: FilterArg,
    mut schema: FilterArg,
    mut proc: FilterArg,
) -> SQLRETURN {
    let (catalog_ptr, catalog_len) = catalog.pointer_length();
    let (schema_ptr, schema_len) = schema.pointer_length();
    let (proc_ptr, proc_len) = proc.pointer_length();
    // SAFETY: the statement handle is live and each non-null filter buffer is
    // readable for its length (or NUL-terminated for SQL_NTS).
    unsafe {
        SQLProcedures(
            stmt,
            catalog_ptr,
            catalog_len,
            schema_ptr,
            schema_len,
            proc_ptr,
            proc_len,
        )
    }
}

/// `SQLProcedureColumns`: the catalog result set is read with the existing
/// metadata and fetch methods. All four filters carry their null/NTS/explicit
/// shape; the catalog is a literal value and the schema/procedure/column names
/// are patterns the backend interprets.
pub fn procedure_columns(
    stmt: SQLHSTMT,
    mut catalog: FilterArg,
    mut schema: FilterArg,
    mut proc: FilterArg,
    mut column: FilterArg,
) -> SQLRETURN {
    let (catalog_ptr, catalog_len) = catalog.pointer_length();
    let (schema_ptr, schema_len) = schema.pointer_length();
    let (proc_ptr, proc_len) = proc.pointer_length();
    let (column_ptr, column_len) = column.pointer_length();
    // SAFETY: the statement handle is live and each non-null filter buffer is
    // readable for its length (or NUL-terminated for SQL_NTS).
    unsafe {
        SQLProcedureColumns(
            stmt,
            catalog_ptr,
            catalog_len,
            schema_ptr,
            schema_len,
            proc_ptr,
            proc_len,
            column_ptr,
            column_len,
        )
    }
}

/// `SQLTablePrivileges`: the catalog result set is read with the existing
/// metadata and fetch methods. All three filters carry their null/NTS/explicit
/// shape; the catalog is a literal value and the schema/table names are
/// patterns the backend interprets.
pub fn table_privileges(
    stmt: SQLHSTMT,
    mut catalog: FilterArg,
    mut schema: FilterArg,
    mut table: FilterArg,
) -> SQLRETURN {
    let (catalog_ptr, catalog_len) = catalog.pointer_length();
    let (schema_ptr, schema_len) = schema.pointer_length();
    let (table_ptr, table_len) = table.pointer_length();
    // SAFETY: the statement handle is live and each non-null filter buffer is
    // readable for its length (or NUL-terminated for SQL_NTS).
    unsafe {
        SQLTablePrivileges(
            stmt,
            catalog_ptr,
            catalog_len,
            schema_ptr,
            schema_len,
            table_ptr,
            table_len,
        )
    }
}

/// `SQLColumnPrivileges`: the catalog result set is read with the existing
/// metadata and fetch methods. All four filters carry their null/NTS/explicit
/// shape; the catalog, schema, and table names are literal values and the
/// column name is a pattern the backend interprets.
pub fn column_privileges(
    stmt: SQLHSTMT,
    mut catalog: FilterArg,
    mut schema: FilterArg,
    mut table: FilterArg,
    mut column: FilterArg,
) -> SQLRETURN {
    let (catalog_ptr, catalog_len) = catalog.pointer_length();
    let (schema_ptr, schema_len) = schema.pointer_length();
    let (table_ptr, table_len) = table.pointer_length();
    let (column_ptr, column_len) = column.pointer_length();
    // SAFETY: the statement handle is live and each non-null filter buffer
    // is readable for its length (or NUL-terminated for SQL_NTS).
    unsafe {
        SQLColumnPrivileges(
            stmt,
            catalog_ptr,
            catalog_len,
            schema_ptr,
            schema_len,
            table_ptr,
            table_len,
            column_ptr,
            column_len,
        )
    }
}

/// `SQLForeignKeys`: the catalog result set is read with the existing metadata
/// and fetch methods. All six filters carry their null/NTS/explicit shape.
#[allow(clippy::too_many_arguments)]
pub fn foreign_keys(
    stmt: SQLHSTMT,
    mut pk_catalog: FilterArg,
    mut pk_schema: FilterArg,
    mut pk_table: FilterArg,
    mut fk_catalog: FilterArg,
    mut fk_schema: FilterArg,
    mut fk_table: FilterArg,
) -> SQLRETURN {
    let (pk_catalog_ptr, pk_catalog_len) = pk_catalog.pointer_length();
    let (pk_schema_ptr, pk_schema_len) = pk_schema.pointer_length();
    let (pk_table_ptr, pk_table_len) = pk_table.pointer_length();
    let (fk_catalog_ptr, fk_catalog_len) = fk_catalog.pointer_length();
    let (fk_schema_ptr, fk_schema_len) = fk_schema.pointer_length();
    let (fk_table_ptr, fk_table_len) = fk_table.pointer_length();
    // SAFETY: the statement handle is live and each non-null filter buffer is
    // readable for its length (or NUL-terminated for SQL_NTS).
    unsafe {
        SQLForeignKeys(
            stmt,
            pk_catalog_ptr,
            pk_catalog_len,
            pk_schema_ptr,
            pk_schema_len,
            pk_table_ptr,
            pk_table_len,
            fk_catalog_ptr,
            fk_catalog_len,
            fk_schema_ptr,
            fk_schema_len,
            fk_table_ptr,
            fk_table_len,
        )
    }
}

/// The output buffer for a `SQLGetInfo` call: numeric InfoTypes use the C
/// width the type names, character InfoTypes use `BufferLength`, and a null
/// `InfoValuePtr` allocates nothing.
pub(crate) fn info_buffer(
    info_type: SQLUSMALLINT,
    buffer_length: SQLSMALLINT,
    null_value: bool,
) -> Vec<u8> {
    if null_value {
        return Vec::new();
    }
    let width = match info_type {
        SQL_MAX_CONCURRENT_ACTIVITIES | SQL_MAX_DRIVER_CONNECTIONS => {
            std::mem::size_of::<SQLUSMALLINT>()
        }
        SQL_GETDATA_EXTENSIONS | SQL_STRING_FUNCTIONS | SQL_ASYNC_MODE => {
            std::mem::size_of::<SQLUINTEGER>()
        }
        SQL_DRIVER_HDBC => std::mem::size_of::<SQLULEN>(),
        _ => usize::try_from(buffer_length).unwrap_or(0),
    };
    vec![0u8; width]
}

/// `SQLGetInfo`: the return code, the output bytes, and `StringLengthPtr`.
pub fn get_info(
    dbc: SQLHDBC,
    info_type: SQLUSMALLINT,
    buffer_length: SQLSMALLINT,
    null_value: bool,
) -> (SQLRETURN, Vec<u8>, SQLSMALLINT) {
    let mut buffer = info_buffer(info_type, buffer_length, null_value);
    let pointer = if null_value {
        std::ptr::null_mut()
    } else {
        buffer.as_mut_ptr().cast()
    };
    let mut length: SQLSMALLINT = 0;
    // SAFETY: the connection handle is live; the buffer is writable for the
    // InfoType's C width (or null) and the length pointer is valid.
    let return_code = unsafe { SQLGetInfo(dbc, info_type, pointer, buffer_length, &mut length) };
    (return_code, buffer, length)
}

/// The `SQLGetFunctions` output buffer size for a selector.
pub(crate) fn function_buffer(function_id: SQLUSMALLINT) -> Vec<SQLUSMALLINT> {
    let size = match function_id {
        SQL_API_ALL_FUNCTIONS => SQL_API_ALL_FUNCTIONS_SIZE,
        SQL_API_ODBC3_ALL_FUNCTIONS => SQL_API_ODBC3_ALL_FUNCTIONS_SIZE,
        _ => 1,
    };
    vec![0; size]
}

/// `SQLGetFunctions`: the return code and the raw output buffer.
pub fn get_functions(dbc: SQLHDBC, function_id: SQLUSMALLINT) -> (SQLRETURN, Vec<SQLUSMALLINT>) {
    let mut buffer = function_buffer(function_id);
    // SAFETY: the connection handle is live and the buffer is sized for the
    // selector's array (or one element for an individual id).
    let return_code = unsafe { SQLGetFunctions(dbc, function_id, buffer.as_mut_ptr()) };
    (return_code, buffer)
}

/// Decode a character attribute from its ANSI buffer. A null buffer or a
/// failed call yields no text.
pub(crate) fn attribute_text(
    return_code: SQLRETURN,
    null_buffer: bool,
    buffer: &[u8],
) -> Option<String> {
    if null_buffer || (return_code != SQL_SUCCESS && return_code != SQL_SUCCESS_WITH_INFO) {
        return None;
    }
    let length = buffer
        .iter()
        .position(|byte| *byte == 0)
        .unwrap_or(buffer.len());
    Some(decode_ansi(&buffer[..length]))
}

/// Decode a wide character attribute from its UTF-16LE buffer. A null buffer
/// or a failed call yields no text.
pub(crate) fn attribute_text_wide(
    return_code: SQLRETURN,
    null_buffer: bool,
    buffer: &[u16],
) -> Option<String> {
    if null_buffer || (return_code != SQL_SUCCESS && return_code != SQL_SUCCESS_WITH_INFO) {
        return None;
    }
    let length = buffer
        .iter()
        .position(|unit| *unit == 0)
        .unwrap_or(buffer.len());
    Some(String::from_utf16_lossy(&buffer[..length]))
}

/// `SQLGetData` for ANSI character data.
///
/// Allocates a `buffer_length` byte buffer (at least one byte, so the target
/// pointer stays non-null at length 0), calls the entrypoint, and returns the
/// decoded text and indicator. `SQL_NULL_DATA` yields `None` for the text.
pub fn get_data(
    stmt: SQLHSTMT,
    column: SQLUSMALLINT,
    target_type: SQLSMALLINT,
    buffer_length: SQLLEN,
) -> (SQLRETURN, Option<String>, Option<SQLLEN>) {
    let length = usize::try_from(buffer_length).unwrap_or(0);
    let mut buffer = vec![0u8; length.max(1)];
    let pointer = buffer.as_mut_ptr().cast();
    let mut indicator: SQLLEN = 0;
    // SAFETY: the statement handle is live, the target buffer is writable for
    // `buffer_length`, and the indicator pointer is valid.
    let return_code = unsafe {
        SQLGetData(
            stmt,
            column,
            target_type,
            pointer,
            buffer_length,
            &mut indicator,
        )
    };
    get_data_outcome(return_code, indicator, &buffer)
}

/// The buffer size for a C target: the C type's size for fixed targets, and
/// `buffer_length` bytes for character targets. At least one byte is allocated
/// so a zero-length character target still passes a non-null pointer. The
/// descriptor pseudo types resolve to a C type inside the driver, so they get
/// room for the largest fixed target.
pub(crate) fn target_buffer(target_type: SQLSMALLINT, buffer_length: SQLLEN) -> Vec<u8> {
    // SQL_ARD_TYPE (-99) and SQL_APD_TYPE (-100).
    if matches!(target_type, -99 | -100) {
        return vec![0u8; 64];
    }
    let size = CType::try_from(target_type)
        .ok()
        .and_then(CType::size)
        .unwrap_or_else(|| usize::try_from(buffer_length).unwrap_or(0));
    vec![0u8; size.max(1)]
}

/// `SQLGetData` returning the raw target bytes (library-level).
pub fn get_data_bytes(
    stmt: SQLHSTMT,
    column: SQLUSMALLINT,
    target_type: SQLSMALLINT,
    buffer_length: SQLLEN,
) -> (SQLRETURN, SQLLEN, Vec<u8>) {
    let mut buffer = target_buffer(target_type, buffer_length);
    let pointer = if buffer.is_empty() {
        std::ptr::null_mut()
    } else {
        buffer.as_mut_ptr().cast()
    };
    let mut indicator: SQLLEN = 0;
    // SAFETY: the statement handle is live, the target buffer is writable for
    // the C target's size, and the indicator pointer is valid.
    let return_code = unsafe {
        SQLGetData(
            stmt,
            column,
            target_type,
            pointer,
            buffer_length,
            &mut indicator,
        )
    };
    // The pseudo types resolve inside the driver, so trim the oversized buffer
    // to the fixed layout the driver reported writing.
    if matches!(target_type, -99 | -100) && indicator > 0 {
        let written = usize::try_from(indicator).unwrap_or(0).min(buffer.len());
        return (return_code, indicator, buffer[..written].to_vec());
    }
    (return_code, indicator, buffer)
}

pub(crate) fn get_data_outcome(
    return_code: SQLRETURN,
    indicator: SQLLEN,
    buffer: &[u8],
) -> (SQLRETURN, Option<String>, Option<SQLLEN>) {
    if return_code != SQL_SUCCESS && return_code != SQL_SUCCESS_WITH_INFO {
        return (return_code, None, Some(indicator));
    }
    if indicator == SQL_NULL_DATA {
        return (return_code, None, Some(indicator));
    }
    let length = buffer
        .iter()
        .position(|byte| *byte == 0)
        .unwrap_or(buffer.len());
    (
        return_code,
        Some(decode_ansi(&buffer[..length])),
        Some(indicator),
    )
}

/// `SQLFreeStmt`.
pub fn free_stmt(stmt: SQLHSTMT, option: SQLUSMALLINT) -> SQLRETURN {
    // SAFETY: the statement handle is live.
    unsafe { SQLFreeStmt(stmt, option) }
}

/// `SQLCloseCursor`.
pub fn close_cursor(stmt: SQLHSTMT) -> SQLRETURN {
    // SAFETY: the statement handle is live.
    unsafe { SQLCloseCursor(stmt) }
}

/// `SQLSetCursorName`.
pub fn set_cursor_name(
    stmt: SQLHSTMT,
    name: Option<&mut [u8]>,
    name_length: SQLSMALLINT,
) -> SQLRETURN {
    let pointer = name.map_or(std::ptr::null_mut(), |bytes| bytes.as_mut_ptr());
    // SAFETY: the statement handle is live and the name buffer (when present)
    // is readable for the supplied length or NUL-terminated.
    unsafe { SQLSetCursorName(stmt, pointer, name_length) }
}

/// `SQLSetCursorNameW`.
pub fn set_cursor_name_w(
    stmt: SQLHSTMT,
    name: Option<&mut [u16]>,
    name_length: SQLSMALLINT,
) -> SQLRETURN {
    let pointer = name.map_or(std::ptr::null_mut(), |units| units.as_mut_ptr());
    // SAFETY: the statement handle is live and the name buffer (when present)
    // is readable for the supplied unit count or NUL-terminated.
    unsafe { SQLSetCursorNameW(stmt, pointer, name_length) }
}

/// `SQLGetCursorName`: the return code, the decoded name (`None` for a null
/// `CursorName`), and the untruncated `NameLengthPtr` character count.
pub fn get_cursor_name(
    stmt: SQLHSTMT,
    buffer_length: SQLSMALLINT,
    null_name: bool,
) -> (SQLRETURN, Option<String>, SQLSMALLINT) {
    get_cursor_name_with(buffer_length, null_name, |pointer, length, name_length| {
        // SAFETY: the statement handle is live, the name buffer is writable for
        // `buffer_length` (or null when requested), and the output pointer is
        // valid.
        unsafe { SQLGetCursorName(stmt, pointer, length, name_length) }
    })
}

/// Run one `SQLGetCursorName` call, allocating `max(BufferLength, 1)` bytes so
/// a zero or negative length still has a pointer, and reading at most
/// `BufferLength - 1` bytes back, stopping at the NUL terminator.
pub(crate) fn get_cursor_name_with(
    buffer_length: SQLSMALLINT,
    null_name: bool,
    call: impl FnOnce(*mut SQLCHAR, SQLSMALLINT, *mut SQLSMALLINT) -> SQLRETURN,
) -> (SQLRETURN, Option<String>, SQLSMALLINT) {
    let allocation = usize::try_from(buffer_length).unwrap_or(0).max(1);
    let mut buffer = vec![0u8; allocation];
    let pointer = if null_name {
        std::ptr::null_mut()
    } else {
        buffer.as_mut_ptr().cast()
    };
    let mut name_length: SQLSMALLINT = 0;
    let return_code = call(pointer, buffer_length, &mut name_length);

    let name = if null_name || (return_code != SQL_SUCCESS && return_code != SQL_SUCCESS_WITH_INFO)
    {
        None
    } else {
        let capacity = usize::try_from(buffer_length)
            .unwrap_or(0)
            .saturating_sub(1);
        let read = capacity.min(buffer.len());
        let end = buffer[..read]
            .iter()
            .position(|byte| *byte == 0)
            .unwrap_or(read);
        Some(decode_ansi(&buffer[..end]))
    };
    (return_code, name, name_length)
}

/// `SQLGetCursorNameW`: the return code, the decoded name (`None` for a null
/// `CursorName`), and the untruncated `NameLengthPtr` in SQLWCHAR units.
pub fn get_cursor_name_w(
    stmt: SQLHSTMT,
    buffer_length: SQLSMALLINT,
    null_name: bool,
) -> (SQLRETURN, Option<String>, SQLSMALLINT) {
    get_cursor_name_w_with(buffer_length, null_name, |pointer, length, name_length| {
        // SAFETY: the statement handle is live, the name buffer is writable for
        // `buffer_length` units (or null when requested), and the output pointer
        // is valid.
        unsafe { SQLGetCursorNameW(stmt, pointer, length, name_length) }
    })
}

/// Run one `SQLGetCursorNameW` call, allocating `max(BufferLength, 1)`
/// `SQLWCHAR` units so a zero length still has a pointer, and reading at most
/// `min(NameLengthPtr, BufferLength - 1)` units back, stopping at the NUL unit.
pub(crate) fn get_cursor_name_w_with(
    buffer_length: SQLSMALLINT,
    null_name: bool,
    call: impl FnOnce(*mut SQLWCHAR, SQLSMALLINT, *mut SQLSMALLINT) -> SQLRETURN,
) -> (SQLRETURN, Option<String>, SQLSMALLINT) {
    let allocation = usize::try_from(buffer_length).unwrap_or(0).max(1);
    let mut buffer = vec![0u16; allocation];
    let pointer = if null_name {
        std::ptr::null_mut()
    } else {
        buffer.as_mut_ptr()
    };
    let mut name_length: SQLSMALLINT = 0;
    let return_code = call(pointer, buffer_length, &mut name_length);

    let name = if null_name || (return_code != SQL_SUCCESS && return_code != SQL_SUCCESS_WITH_INFO)
    {
        None
    } else {
        let reported = usize::try_from(name_length).unwrap_or(0);
        let capacity = usize::try_from(buffer_length)
            .unwrap_or(0)
            .saturating_sub(1);
        let read = reported.min(capacity).min(buffer.len());
        let units = &buffer[..read];
        let end = units.iter().position(|unit| *unit == 0).unwrap_or(read);
        Some(String::from_utf16_lossy(&units[..end]))
    };
    (return_code, name, name_length)
}

/// `SQLNativeSql`: the return code, the decoded text that fits in the output
/// buffer (`None` for a null `OutStatementText`), and the untruncated
/// `TextLength2Ptr`.
pub fn native_sql(
    dbc: SQLHDBC,
    text: Option<&mut [u8]>,
    text_length: SQLINTEGER,
    buffer_length: SQLINTEGER,
    null_output: bool,
) -> (SQLRETURN, Option<String>, SQLINTEGER) {
    native_sql_with(
        text,
        text_length,
        buffer_length,
        null_output,
        |input, in_length, output, out_length, text_length_2| {
            // SAFETY: the connection handle is live, the input buffer is
            // readable for `in_length` (or NUL-terminated), the output buffer
            // is writable for `out_length` when non-null, and the length
            // pointer is valid.
            unsafe { SQLNativeSql(dbc, input, in_length, output, out_length, text_length_2) }
        },
    )
}

/// Run one `SQLNativeSql` call, allocating `max(BufferLength, 1)` bytes so a
/// zero or negative length still has a pointer when the output is real, and
/// reading back at most `min(TextLength2Ptr, BufferLength - 1)` bytes.
pub(crate) fn native_sql_with(
    text: Option<&mut [u8]>,
    text_length: SQLINTEGER,
    buffer_length: SQLINTEGER,
    null_output: bool,
    call: impl FnOnce(*mut SQLCHAR, SQLINTEGER, *mut SQLCHAR, SQLINTEGER, *mut SQLINTEGER) -> SQLRETURN,
) -> (SQLRETURN, Option<String>, SQLINTEGER) {
    let input = text.map_or(std::ptr::null_mut(), |bytes| bytes.as_mut_ptr());
    let allocation = usize::try_from(buffer_length).unwrap_or(0).max(1);
    let mut buffer = vec![0u8; if null_output { 0 } else { allocation }];
    let output = if null_output {
        std::ptr::null_mut()
    } else {
        buffer.as_mut_ptr()
    };
    let mut reported: SQLINTEGER = 0;
    let return_code = call(input, text_length, output, buffer_length, &mut reported);

    let text =
        if null_output || (return_code != SQL_SUCCESS && return_code != SQL_SUCCESS_WITH_INFO) {
            None
        } else {
            let reported_len = usize::try_from(reported).unwrap_or(0);
            let capacity = usize::try_from(buffer_length)
                .unwrap_or(0)
                .saturating_sub(1);
            let read = reported_len.min(capacity).min(buffer.len());
            let end = buffer[..read]
                .iter()
                .position(|byte| *byte == 0)
                .unwrap_or(read);
            Some(decode_ansi(&buffer[..end]))
        };
    (return_code, text, reported)
}

/// `SQLNativeSqlW`: the return code, the decoded text that fits in the output
/// buffer (`None` for a null `OutStatementText`), and the untruncated
/// `TextLength2Ptr` in SQLWCHAR units.
pub fn native_sql_w(
    dbc: SQLHDBC,
    text: Option<&mut [u16]>,
    text_length: SQLINTEGER,
    buffer_length: SQLINTEGER,
    null_output: bool,
) -> (SQLRETURN, Option<String>, SQLINTEGER) {
    native_sql_w_with(
        text,
        text_length,
        buffer_length,
        null_output,
        |input, in_length, output, out_length, text_length_2| {
            // SAFETY: the connection handle is live, the input buffer is
            // readable for `in_length` (or NUL-terminated), the output buffer
            // is writable for `out_length` when non-null, and the length
            // pointer is valid.
            unsafe { SQLNativeSqlW(dbc, input, in_length, output, out_length, text_length_2) }
        },
    )
}

/// Run one `SQLNativeSqlW` call, allocating `max(BufferLength, 1)` SQLWCHAR
/// units so a zero or negative length still has a pointer when the output is
/// real, and reading back at most `min(TextLength2Ptr, BufferLength - 1)` units
/// with lossy UTF-16, stopping at the NUL unit.
pub(crate) fn native_sql_w_with(
    text: Option<&mut [u16]>,
    text_length: SQLINTEGER,
    buffer_length: SQLINTEGER,
    null_output: bool,
    call: impl FnOnce(
        *mut SQLWCHAR,
        SQLINTEGER,
        *mut SQLWCHAR,
        SQLINTEGER,
        *mut SQLINTEGER,
    ) -> SQLRETURN,
) -> (SQLRETURN, Option<String>, SQLINTEGER) {
    let input = text.map_or(std::ptr::null_mut(), |units| units.as_mut_ptr());
    let allocation = usize::try_from(buffer_length).unwrap_or(0).max(1);
    let mut buffer = vec![0u16; if null_output { 0 } else { allocation }];
    let output = if null_output {
        std::ptr::null_mut()
    } else {
        buffer.as_mut_ptr()
    };
    let mut reported: SQLINTEGER = 0;
    let return_code = call(input, text_length, output, buffer_length, &mut reported);

    let text =
        if null_output || (return_code != SQL_SUCCESS && return_code != SQL_SUCCESS_WITH_INFO) {
            None
        } else {
            let reported_len = usize::try_from(reported).unwrap_or(0);
            let capacity = usize::try_from(buffer_length)
                .unwrap_or(0)
                .saturating_sub(1);
            let read = reported_len.min(capacity).min(buffer.len());
            let units = &buffer[..read];
            let end = units.iter().position(|unit| *unit == 0).unwrap_or(read);
            Some(String::from_utf16_lossy(&units[..end]))
        };
    (return_code, text, reported)
}

pub fn free_handle(handle_type: SQLSMALLINT, handle: SQLHANDLE) -> SQLRETURN {
    // SAFETY: the handle is live.
    unsafe { SQLFreeHandle(handle_type, handle) }
}

pub fn cancel_handle(handle_type: SQLSMALLINT, handle: SQLHANDLE) -> SQLRETURN {
    // SAFETY: the handle is live.
    unsafe { SQLCancelHandle(handle_type, handle) }
}

pub fn cancel(statement: SQLHANDLE) -> SQLRETURN {
    // SAFETY: the handle is live.
    unsafe { SQLCancel(statement) }
}

pub fn complete_async(
    handle_type: SQLSMALLINT,
    handle: SQLHANDLE,
    async_ret_code: Option<&mut SQLRETURN>,
) -> SQLRETURN {
    let pointer = async_ret_code.map_or(std::ptr::null_mut(), |code| code as *mut SQLRETURN);
    // SAFETY: the handle is live and the optional output cell is writable.
    unsafe { SQLCompleteAsync(handle_type, handle, pointer) }
}

/// ODBC 2.x entrypoints the driver retains for back-compat. The Driver Manager
/// maps most 2.x calls to the 3.x entrypoints; these wrappers exercise the
/// exports themselves.
pub mod back_compat {
    use super::{
        SQL_SUCCESS, SQLAllocConnect, SQLAllocEnv, SQLFreeConnect, SQLFreeEnv, SQLHDBC, SQLHENV,
        SQLRETURN,
    };

    pub fn alloc_env() -> SQLHENV {
        let mut env: SQLHENV = std::ptr::null_mut();
        // SAFETY: the output pointer is valid.
        let return_code = unsafe { SQLAllocEnv(&mut env) };
        assert_eq!(return_code, SQL_SUCCESS, "SQLAllocEnv failed");
        env
    }

    pub fn alloc_connect(env: SQLHENV) -> SQLHDBC {
        let mut dbc: SQLHDBC = std::ptr::null_mut();
        // SAFETY: the environment handle is live and the output pointer is valid.
        let return_code = unsafe { SQLAllocConnect(env, &mut dbc) };
        assert_eq!(return_code, SQL_SUCCESS, "SQLAllocConnect failed");
        dbc
    }

    pub fn free_connect(dbc: SQLHDBC) -> SQLRETURN {
        // SAFETY: the handle is live.
        unsafe { SQLFreeConnect(dbc) }
    }

    pub fn free_env(env: SQLHENV) -> SQLRETURN {
        // SAFETY: the handle is live.
        unsafe { SQLFreeEnv(env) }
    }
}

/// First diagnostic record as `SQLSTATE: message` (library-level).
pub fn diagnostics(handle_type: SQLSMALLINT, handle: SQLHANDLE) -> String {
    let mut state = [0u8; 6];
    let mut native_error: SQLINTEGER = 0;
    let mut message = [0u8; DIAG_MESSAGE_LENGTH];
    let mut length: SQLSMALLINT = 0;

    // SAFETY: buffers are sized for the call.
    let return_code = unsafe {
        SQLGetDiagRec(
            handle_type,
            handle,
            1,
            state.as_mut_ptr(),
            &mut native_error,
            message.as_mut_ptr(),
            message.len() as SQLSMALLINT,
            &mut length,
        )
    };
    // SQL_SUCCESS_WITH_INFO still carries the record; only the message was
    // truncated to the buffer.
    if return_code != SQL_SUCCESS && return_code != SQL_SUCCESS_WITH_INFO {
        return format!("no diagnostic record (SQLGetDiagRec returned {return_code})");
    }
    // `StringLengthPtr` is the untruncated message length, which can exceed the
    // buffer; only the bytes actually written are decoded.
    let available = (length as usize).min(message.len());
    format!(
        "{}: {}",
        String::from_utf8_lossy(&state[..5]),
        String::from_utf8_lossy(&message[..available])
    )
}

/// `SQLGetDiagRec`: the return code and, when the record exists, its SQLSTATE
/// without the message (library-level).
pub fn get_diag_rec(
    handle_type: SQLSMALLINT,
    handle: SQLHANDLE,
    record: SQLSMALLINT,
) -> (SQLRETURN, Option<String>) {
    let mut state = [0u8; 6];
    let mut native_error: SQLINTEGER = 0;
    let mut message = [0u8; DIAG_MESSAGE_LENGTH];
    let mut length: SQLSMALLINT = 0;

    // SAFETY: buffers are sized for the call.
    let return_code = unsafe {
        SQLGetDiagRec(
            handle_type,
            handle,
            record,
            state.as_mut_ptr(),
            &mut native_error,
            message.as_mut_ptr(),
            message.len() as SQLSMALLINT,
            &mut length,
        )
    };
    let sql_state = (return_code == SQL_SUCCESS || return_code == SQL_SUCCESS_WITH_INFO)
        .then(|| String::from_utf8_lossy(&state[..5]).into_owned());
    (return_code, sql_state)
}

pub fn expect_success(return_code: SQLRETURN, what: &str) {
    assert!(
        return_code == SQL_SUCCESS || return_code == SQL_SUCCESS_WITH_INFO,
        "{what} returned {return_code} (expected success)"
    );
}

pub fn expect_sqlstate_with(
    driver: &dyn DriverApi,
    handle_type: SQLSMALLINT,
    handle: SQLHANDLE,
    expected: &str,
    what: &str,
) {
    let text = driver.diagnostics(handle_type, handle);
    assert!(
        text.starts_with(&format!("{expected}:")),
        "{what}: expected SQLSTATE {expected}, got {text}"
    );
}

pub fn expect_sqlstate(handle_type: SQLSMALLINT, handle: SQLHANDLE, expected: &str, what: &str) {
    expect_sqlstate_with(
        &LibraryDriver::default(),
        handle_type,
        handle,
        expected,
        what,
    );
}
