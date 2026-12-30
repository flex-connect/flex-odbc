//! Dev-only forwarding proxy for the Windows ODBC Driver Manager.
//!
//! Loaded by odbc32.dll in place of the real driver (point a scratch DSN's
//! `Driver` registry value at this DLL). Forwards every exported call to the
//! target driver and appends one line per call to a log file:
//! `NAME args=[hex...] -> SQLRETURN`. Arguments are logged as raw values
//! only (pointers are not dereferenced), so connection strings and secrets
//! never reach the log.
//!
//! Environment variables:
//!   FLEX_ODBC_DM_PROXY_TARGET_DLL  real driver DLL (default: installed flex_odbc.dll)
//!   FLEX_ODBC_DM_PROXY_LOG         log file (default: %TEMP%\flex_odbc_dm_proxy.log)
//!   FLEX_ODBC_DM_PROXY_SHIM_DIAG_FIELDS=1  diagnostic experiment: answer
//!                       SQL_DIAG_SUBCLASS_ORIGIN with the class origin and
//!                       CONNECTION_NAME/SERVER_NAME with an empty string.
//!                       Off by default; the proxy is a pure forwarder.
#![allow(non_snake_case)]
// C ABI exports called by the Driver Manager; arguments mirror the ODBC
// signatures and are forwarded verbatim.
#![allow(clippy::missing_safety_doc)]
#![allow(clippy::upper_case_acronyms)]
use std::ffi::c_void;
use std::sync::OnceLock;

// ODBC C types, mirroring `sdk/src/odbc/mod.rs`.
type SQLCHAR = u8;
type SQLWCHAR = u16;
type SQLSMALLINT = i16;
type SQLUSMALLINT = u16;
type SQLINTEGER = i32;
type SQLLEN = isize;
type SQLULEN = usize;
type SQLRETURN = SQLSMALLINT;
type SQLHANDLE = *mut c_void;
type SQLHENV = SQLHANDLE;
type SQLHDBC = SQLHANDLE;
type SQLHSTMT = SQLHANDLE;
type SQLHDESC = SQLHANDLE;
type SQLHWND = *mut c_void;
type SQLPOINTER = *mut c_void;

const SQL_ERROR: SQLRETURN = -1;

/// Raw `usize` value for the hex log. Wide integers keep their 64-bit bits;
/// narrow integers keep the 32-bit widened value the Driver Manager passes on
/// Windows x64.
trait RawArg {
    fn raw_usize(self) -> usize;
}

impl RawArg for SQLSMALLINT {
    fn raw_usize(self) -> usize {
        self as i32 as u32 as usize
    }
}

impl RawArg for SQLUSMALLINT {
    fn raw_usize(self) -> usize {
        self as usize
    }
}

impl RawArg for SQLINTEGER {
    fn raw_usize(self) -> usize {
        self as u32 as usize
    }
}

impl RawArg for SQLLEN {
    fn raw_usize(self) -> usize {
        self as usize
    }
}

impl RawArg for SQLULEN {
    fn raw_usize(self) -> usize {
        self
    }
}

impl<T> RawArg for *mut T {
    fn raw_usize(self) -> usize {
        self as usize
    }
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn LoadLibraryW(name: *const u16) -> *mut c_void;
    fn GetProcAddress(module: *mut c_void, name: *const u8) -> *mut c_void;
}

const DEFAULT_DLL: &str = r"C:\Program Files\flex-odbc\flex_odbc.dll";

fn env_or(name: &str, default: &str) -> String {
    std::env::var(name)
        .ok()
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| default.to_owned())
}

fn target_dll() -> String {
    env_or("FLEX_ODBC_DM_PROXY_TARGET_DLL", DEFAULT_DLL)
}

fn log_path() -> String {
    let default = std::env::temp_dir().join("flex_odbc_dm_proxy.log");
    env_or("FLEX_ODBC_DM_PROXY_LOG", &default.to_string_lossy())
}

fn shim_diag_fields() -> bool {
    env_or("FLEX_ODBC_DM_PROXY_SHIM_DIAG_FIELDS", "") == "1"
}

fn module() -> *mut c_void {
    static MODULE: OnceLock<usize> = OnceLock::new();
    *MODULE.get_or_init(|| {
        let wide: Vec<u16> = target_dll()
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        // SAFETY: `wide` is a live NUL-terminated UTF-16 buffer for the call.
        unsafe { LoadLibraryW(wide.as_ptr()) as usize }
    }) as *mut c_void
}

fn proc(name: &str) -> *mut c_void {
    let mut bytes: Vec<u8> = name.bytes().collect();
    bytes.push(0);
    // SAFETY: `module()` is the loaded target DLL handle (possibly null, which
    // the API reports as failure); `bytes` is a live NUL-terminated ASCII
    // export name for the call.
    unsafe { GetProcAddress(module(), bytes.as_ptr()) }
}

fn log_line(text: &str) {
    use std::io::Write;
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(log_path())
    {
        drop(writeln!(f, "{text}"));
    }
}

/// The real return is an SQLRETURN (16-bit); log only the signed 16-bit value.
fn ret16(r: isize) -> i16 {
    r as u16 as i16
}

type DiagFieldFn = unsafe extern "system" fn(
    SQLSMALLINT,
    SQLHANDLE,
    SQLSMALLINT,
    SQLSMALLINT,
    SQLPOINTER,
    SQLSMALLINT,
    *mut SQLSMALLINT,
) -> SQLRETURN;

/// Panic firewall for an ODBC export body: a panic becomes `SQL_ERROR`
/// instead of unwinding across `extern "system"`.
fn guard_export<F: FnOnce() -> SQLRETURN>(body: F) -> SQLRETURN {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(body)) {
        Ok(r) => r,
        Err(_) => SQL_ERROR,
    }
}

macro_rules! fwd {
    ($name:ident, $($arg:ident: $ty:ty),*) => {
        #[unsafe(no_mangle)]
        #[allow(clippy::too_many_arguments)]
        pub unsafe extern "system" fn $name($($arg: $ty),*) -> SQLRETURN {
            guard_export(|| {
                let args = [$($arg.raw_usize()),*];
                let p = proc(stringify!($name));
                let r = if p.is_null() {
                    log_line(&format!("{}: MISSING EXPORT", stringify!($name)));
                    SQL_ERROR
                } else {
                    let f: unsafe extern "system" fn($($ty),*) -> SQLRETURN =
                        // SAFETY: `p` is an export address obtained from the
                        // target DLL; the pointer type is this export's ODBC
                        // signature.
                        unsafe { std::mem::transmute(p) };
                    // SAFETY: the Driver Manager passed arguments matching this
                    // export's ODBC signature; they are forwarded verbatim.
                    unsafe { f($($arg),*) }
                };
                log_line(&format!(
                    "{} args={:x?} -> {}",
                    stringify!($name),
                    args,
                    ret16(r as isize)
                ));
                r
            })
        }
    };
}

unsafe fn synth_empty(ansi: bool, buf: usize, buflen: usize, lenptr: usize) -> SQLRETURN {
    let blen = (buflen & 0xFFFF) as i16;
    if blen < 0 {
        return SQL_ERROR;
    }
    if blen > 0 && buf != 0 {
        if ansi {
            // SAFETY: `buf` is the caller's ANSI output buffer with at least
            // one byte (`blen > 0`).
            unsafe {
                *(buf as *mut u8) = 0;
            }
        } else if blen >= 2 {
            // SAFETY: `buf` is the caller's wide output buffer with at least
            // two bytes (`blen >= 2`).
            unsafe {
                *(buf as *mut u16) = 0;
            }
        }
    }
    if lenptr != 0 {
        // SAFETY: `lenptr` is the caller's non-null SQLSMALLINT length pointer
        // as passed by the Driver Manager.
        unsafe {
            *(lenptr as *mut i16) = 0;
        }
    }
    0
}

#[allow(clippy::too_many_arguments)]
unsafe fn diag_field(
    name: &str,
    ansi: bool,
    handle_type: SQLSMALLINT,
    handle: SQLHANDLE,
    rec_number: SQLSMALLINT,
    diag_identifier: SQLSMALLINT,
    diag_info: SQLPOINTER,
    buffer_length: SQLSMALLINT,
    string_length: *mut SQLSMALLINT,
) -> SQLRETURN {
    let id = diag_identifier;
    if shim_diag_fields() && (id == 10 || id == 11) {
        // SAFETY: the pointers and lengths are the arguments the Driver
        // Manager passed to the ODBC export and are forwarded verbatim to
        // `synth_empty`, which checks them before writing.
        let r = unsafe {
            synth_empty(
                ansi,
                diag_info as usize,
                buffer_length as usize,
                string_length as usize,
            )
        };
        log_line(&format!(
            "{name} id={id} synth empty -> {}",
            ret16(r as isize)
        ));
        return r;
    }
    let (fid, tag): (SQLSMALLINT, &str) = if shim_diag_fields() && id == 9 {
        (8, " (synth subclass as class)")
    } else {
        (diag_identifier, "")
    };
    let args = [
        handle_type.raw_usize(),
        handle.raw_usize(),
        rec_number.raw_usize(),
        fid.raw_usize(),
        diag_info.raw_usize(),
        buffer_length.raw_usize(),
        string_length.raw_usize(),
    ];
    let p = proc(name);
    let r = if p.is_null() {
        log_line(&format!("{name}: MISSING EXPORT"));
        SQL_ERROR
    } else {
        let f: DiagFieldFn =
            // SAFETY: `p` is the SQLGetDiagField export address from the
            // target DLL; `fid` is the forwarded diagnostic identifier.
            unsafe { std::mem::transmute(p) };
        // SAFETY: the Driver Manager passed arguments matching the
        // SQLGetDiagField ODBC signature; they are forwarded verbatim.
        unsafe {
            f(
                handle_type,
                handle,
                rec_number,
                fid,
                diag_info,
                buffer_length,
                string_length,
            )
        }
    };
    log_line(&format!(
        "{name} args={:x?} -> {}{tag}",
        args,
        ret16(r as isize)
    ));
    r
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
    // SAFETY: the arguments are the Driver Manager's verbatim ODBC call
    // arguments, forwarded to `diag_field`.
    guard_export(|| unsafe {
        diag_field(
            "SQLGetDiagField",
            true,
            handle_type,
            handle,
            rec_number,
            diag_identifier,
            diag_info,
            buffer_length,
            string_length,
        )
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "system" fn SQLGetDiagFieldW(
    handle_type: SQLSMALLINT,
    handle: SQLHANDLE,
    rec_number: SQLSMALLINT,
    diag_identifier: SQLSMALLINT,
    diag_info: SQLPOINTER,
    buffer_length: SQLSMALLINT,
    string_length: *mut SQLSMALLINT,
) -> SQLRETURN {
    // SAFETY: the arguments are the Driver Manager's verbatim ODBC call
    // arguments, forwarded to `diag_field`.
    guard_export(|| unsafe {
        diag_field(
            "SQLGetDiagFieldW",
            false,
            handle_type,
            handle,
            rec_number,
            diag_identifier,
            diag_info,
            buffer_length,
            string_length,
        )
    })
}

fwd!(SQLAllocEnv, output_handle: *mut SQLHENV);
fwd!(
    SQLAllocConnect,
    environment_handle: SQLHENV,
    connection_handle: *mut SQLHDBC
);
fwd!(SQLFreeConnect, connection_handle: SQLHDBC);
fwd!(SQLFreeEnv, environment_handle: SQLHENV);
fwd!(
    SQLAllocStmt,
    connection_handle: SQLHDBC,
    statement_handle: *mut SQLHSTMT
);
fwd!(
    SQLAllocHandle,
    handle_type: SQLSMALLINT,
    input_handle: SQLHANDLE,
    output_handle: *mut SQLHANDLE
);
fwd!(
    SQLFreeHandle,
    handle_type: SQLSMALLINT,
    handle: SQLHANDLE
);
fwd!(
    SQLSetEnvAttr,
    environment_handle: SQLHENV,
    attribute: SQLINTEGER,
    value: SQLPOINTER,
    string_length: SQLINTEGER
);
fwd!(
    SQLGetEnvAttr,
    environment_handle: SQLHENV,
    attribute: SQLINTEGER,
    value_pointer: SQLPOINTER,
    buffer_length: SQLINTEGER,
    string_length_pointer: *mut SQLINTEGER
);
fwd!(
    SQLGetInfo,
    connection_handle: SQLHDBC,
    info_type: SQLUSMALLINT,
    info_value: SQLPOINTER,
    buffer_length: SQLSMALLINT,
    string_length: *mut SQLSMALLINT
);
fwd!(
    SQLGetInfoW,
    connection_handle: SQLHDBC,
    info_type: SQLUSMALLINT,
    info_value: SQLPOINTER,
    buffer_length: SQLSMALLINT,
    string_length: *mut SQLSMALLINT
);
fwd!(
    SQLGetFunctions,
    connection_handle: SQLHDBC,
    function_id: SQLUSMALLINT,
    supported_ptr: *mut SQLUSMALLINT
);
fwd!(SQLDisconnect, connection_handle: SQLHDBC);
fwd!(
    SQLSetConnectAttr,
    connection_handle: SQLHDBC,
    attribute: SQLINTEGER,
    value_pointer: SQLPOINTER,
    string_length: SQLINTEGER
);
fwd!(
    SQLSetConnectAttrW,
    connection_handle: SQLHDBC,
    attribute: SQLINTEGER,
    value_pointer: SQLPOINTER,
    string_length: SQLINTEGER
);
fwd!(
    SQLGetConnectAttr,
    connection_handle: SQLHDBC,
    attribute: SQLINTEGER,
    value_pointer: SQLPOINTER,
    buffer_length: SQLINTEGER,
    string_length_pointer: *mut SQLINTEGER
);
fwd!(
    SQLGetConnectAttrW,
    connection_handle: SQLHDBC,
    attribute: SQLINTEGER,
    value_pointer: SQLPOINTER,
    buffer_length: SQLINTEGER,
    string_length_pointer: *mut SQLINTEGER
);
fwd!(
    SQLSetConnectOption,
    connection_handle: SQLHDBC,
    option: SQLUSMALLINT,
    value: SQLULEN
);
fwd!(
    SQLSetConnectOptionW,
    connection_handle: SQLHDBC,
    option: SQLUSMALLINT,
    value: SQLULEN
);
fwd!(
    SQLGetConnectOption,
    connection_handle: SQLHDBC,
    option: SQLUSMALLINT,
    value: SQLPOINTER
);
fwd!(
    SQLGetConnectOptionW,
    connection_handle: SQLHDBC,
    option: SQLUSMALLINT,
    value: SQLPOINTER
);
fwd!(
    SQLDriverConnect,
    connection_handle: SQLHDBC,
    window_handle: SQLHWND,
    in_connection_string: *mut SQLCHAR,
    string_length_1: SQLSMALLINT,
    out_connection_string: *mut SQLCHAR,
    string_length_2: SQLSMALLINT,
    string_length_2_ptr: *mut SQLSMALLINT,
    driver_completion: SQLUSMALLINT
);
fwd!(
    SQLDriverConnectW,
    connection_handle: SQLHDBC,
    window_handle: SQLHWND,
    in_connection_string: *mut SQLWCHAR,
    string_length_1: SQLSMALLINT,
    out_connection_string: *mut SQLWCHAR,
    string_length_2: SQLSMALLINT,
    string_length_2_ptr: *mut SQLSMALLINT,
    driver_completion: SQLUSMALLINT
);
fwd!(
    SQLConnect,
    connection_handle: SQLHDBC,
    server_name: *mut SQLCHAR,
    name_length_1: SQLSMALLINT,
    user_name: *mut SQLCHAR,
    name_length_2: SQLSMALLINT,
    authentication: *mut SQLCHAR,
    name_length_3: SQLSMALLINT
);
fwd!(
    SQLConnectW,
    connection_handle: SQLHDBC,
    server_name: *mut SQLWCHAR,
    name_length_1: SQLSMALLINT,
    user_name: *mut SQLWCHAR,
    name_length_2: SQLSMALLINT,
    authentication: *mut SQLWCHAR,
    name_length_3: SQLSMALLINT
);
fwd!(
    SQLGetDiagRec,
    handle_type: SQLSMALLINT,
    handle: SQLHANDLE,
    rec_number: SQLSMALLINT,
    sql_state: *mut SQLCHAR,
    native_error: *mut SQLINTEGER,
    message_text: *mut SQLCHAR,
    buffer_length: SQLSMALLINT,
    text_length: *mut SQLSMALLINT
);
fwd!(
    SQLGetDiagRecW,
    handle_type: SQLSMALLINT,
    handle: SQLHANDLE,
    rec_number: SQLSMALLINT,
    sql_state: *mut SQLWCHAR,
    native_error: *mut SQLINTEGER,
    message_text: *mut SQLWCHAR,
    buffer_length: SQLSMALLINT,
    text_length: *mut SQLSMALLINT
);
fwd!(SQLFreeStmt, statement_handle: SQLHSTMT, option: SQLUSMALLINT);
fwd!(SQLCloseCursor, statement_handle: SQLHSTMT);
fwd!(SQLCancel, statement_handle: SQLHSTMT);
fwd!(
    SQLCancelHandle,
    handle_type: SQLSMALLINT,
    handle: SQLHANDLE
);
fwd!(SQLGetTypeInfo, statement_handle: SQLHSTMT, data_type: SQLSMALLINT);
fwd!(SQLGetTypeInfoW, statement_handle: SQLHSTMT, data_type: SQLSMALLINT);
fwd!(
    SQLNumResultCols,
    statement_handle: SQLHSTMT,
    column_count_ptr: *mut SQLSMALLINT
);
fwd!(SQLFetch, statement_handle: SQLHSTMT);
fwd!(
    SQLRowCount,
    statement_handle: SQLHSTMT,
    row_count_ptr: *mut SQLLEN
);
fwd!(
    SQLSetStmtAttr,
    statement_handle: SQLHSTMT,
    attribute: SQLINTEGER,
    value_pointer: SQLPOINTER,
    string_length: SQLINTEGER
);
fwd!(
    SQLSetStmtAttrW,
    statement_handle: SQLHSTMT,
    attribute: SQLINTEGER,
    value_pointer: SQLPOINTER,
    string_length: SQLINTEGER
);
fwd!(
    SQLGetStmtAttr,
    statement_handle: SQLHSTMT,
    attribute: SQLINTEGER,
    value_pointer: SQLPOINTER,
    buffer_length: SQLINTEGER,
    string_length_pointer: *mut SQLINTEGER
);
fwd!(
    SQLGetStmtAttrW,
    statement_handle: SQLHSTMT,
    attribute: SQLINTEGER,
    value_pointer: SQLPOINTER,
    buffer_length: SQLINTEGER,
    string_length_pointer: *mut SQLINTEGER
);
fwd!(
    SQLExecDirect,
    statement_handle: SQLHSTMT,
    statement_text: *mut SQLCHAR,
    text_length: SQLINTEGER
);
fwd!(
    SQLExecDirectW,
    statement_handle: SQLHSTMT,
    statement_text: *mut SQLWCHAR,
    text_length: SQLINTEGER
);
fwd!(
    SQLPrepare,
    statement_handle: SQLHSTMT,
    statement_text: *mut SQLCHAR,
    text_length: SQLINTEGER
);
fwd!(
    SQLPrepareW,
    statement_handle: SQLHSTMT,
    statement_text: *mut SQLWCHAR,
    text_length: SQLINTEGER
);
fwd!(
    SQLGetData,
    statement_handle: SQLHSTMT,
    column_number: SQLUSMALLINT,
    target_type: SQLSMALLINT,
    target_value: SQLPOINTER,
    buffer_length: SQLLEN,
    length_or_indicator: *mut SQLLEN
);
fwd!(
    SQLBindCol,
    statement_handle: SQLHSTMT,
    column_number: SQLUSMALLINT,
    target_type: SQLSMALLINT,
    target_value: SQLPOINTER,
    buffer_length: SQLLEN,
    length_or_indicator: *mut SQLLEN
);
fwd!(
    SQLBindParameter,
    statement_handle: SQLHSTMT,
    parameter_number: SQLUSMALLINT,
    input_output_type: SQLSMALLINT,
    value_type: SQLSMALLINT,
    parameter_type: SQLSMALLINT,
    column_size: SQLULEN,
    decimal_digits: SQLSMALLINT,
    parameter_value_ptr: SQLPOINTER,
    buffer_length: SQLLEN,
    str_len_or_ind_ptr: *mut SQLLEN
);
fwd!(
    SQLDescribeCol,
    statement_handle: SQLHSTMT,
    column_number: SQLUSMALLINT,
    column_name: *mut SQLCHAR,
    buffer_length: SQLSMALLINT,
    name_length_ptr: *mut SQLSMALLINT,
    data_type_ptr: *mut SQLSMALLINT,
    column_size_ptr: *mut SQLULEN,
    decimal_digits_ptr: *mut SQLSMALLINT,
    nullable_ptr: *mut SQLSMALLINT
);
fwd!(
    SQLDescribeColW,
    statement_handle: SQLHSTMT,
    column_number: SQLUSMALLINT,
    column_name: *mut SQLWCHAR,
    buffer_length: SQLSMALLINT,
    name_length_ptr: *mut SQLSMALLINT,
    data_type_ptr: *mut SQLSMALLINT,
    column_size_ptr: *mut SQLULEN,
    decimal_digits_ptr: *mut SQLSMALLINT,
    nullable_ptr: *mut SQLSMALLINT
);
fwd!(
    SQLColAttribute,
    statement_handle: SQLHSTMT,
    column_number: SQLUSMALLINT,
    field_identifier: SQLUSMALLINT,
    character_attribute: SQLPOINTER,
    buffer_length: SQLSMALLINT,
    string_length_ptr: *mut SQLSMALLINT,
    numeric_attribute_ptr: *mut SQLLEN
);
fwd!(
    SQLColAttributeW,
    statement_handle: SQLHSTMT,
    column_number: SQLUSMALLINT,
    field_identifier: SQLUSMALLINT,
    character_attribute: SQLPOINTER,
    buffer_length: SQLSMALLINT,
    string_length_ptr: *mut SQLSMALLINT,
    numeric_attribute_ptr: *mut SQLLEN
);
fwd!(
    SQLTablesW,
    statement_handle: SQLHSTMT,
    catalog_name: *mut SQLWCHAR,
    name_length1: SQLSMALLINT,
    schema_name: *mut SQLWCHAR,
    name_length2: SQLSMALLINT,
    table_name: *mut SQLWCHAR,
    name_length3: SQLSMALLINT,
    table_type: *mut SQLWCHAR,
    name_length4: SQLSMALLINT
);
fwd!(
    SQLColumnsW,
    statement_handle: SQLHSTMT,
    catalog_name: *mut SQLWCHAR,
    name_length1: SQLSMALLINT,
    schema_name: *mut SQLWCHAR,
    name_length2: SQLSMALLINT,
    table_name: *mut SQLWCHAR,
    name_length3: SQLSMALLINT,
    column_name: *mut SQLWCHAR,
    name_length4: SQLSMALLINT
);
fwd!(
    SQLGetDescFieldW,
    descriptor_handle: SQLHDESC,
    rec_number: SQLSMALLINT,
    field_identifier: SQLSMALLINT,
    value_pointer: SQLPOINTER,
    buffer_length: SQLINTEGER,
    string_length_pointer: *mut SQLINTEGER
);
fwd!(
    SQLSetDescFieldW,
    descriptor_handle: SQLHDESC,
    rec_number: SQLSMALLINT,
    field_identifier: SQLSMALLINT,
    value_pointer: SQLPOINTER,
    buffer_length: SQLINTEGER
);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guard_export_returns_sql_error_on_panic() {
        assert_eq!(guard_export(|| panic!("boom")), SQL_ERROR);
    }
}
