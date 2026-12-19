//! Optional replay through the Windows ODBC Driver Manager (`odbc32.dll`).
//!
//! DM mode calls the captured wide entrypoints as-is. It is opt-in, is not part
//! of CI, and needs a separately registered driver/DSN. When the DSN or driver
//! is not registered the backend records a skip reason; the replay reports the
//! remaining steps PENDING and the CLI exits successfully with the reason.

use std::ffi::c_void;

use flex_odbc_test_harness::{
    SQLCHAR, SQLHANDLE, SQLINTEGER, SQLLEN, SQLRETURN, SQLSMALLINT, SQLUSMALLINT, SQLWCHAR,
};
use libloading::Library;

use crate::backend::{Backend, DiagnosticRecord, Handle, constants, success};

type AllocHandleFn = unsafe extern "system" fn(SQLSMALLINT, SQLHANDLE, *mut SQLHANDLE) -> SQLRETURN;
type FreeHandleFn = unsafe extern "system" fn(SQLSMALLINT, SQLHANDLE) -> SQLRETURN;
type SetEnvAttrFn =
    unsafe extern "system" fn(SQLHANDLE, SQLINTEGER, *mut c_void, SQLINTEGER) -> SQLRETURN;
type SetConnectAttrWFn =
    unsafe extern "system" fn(SQLHANDLE, SQLINTEGER, *mut c_void, SQLINTEGER) -> SQLRETURN;
type SetStmtAttrWFn =
    unsafe extern "system" fn(SQLHANDLE, SQLINTEGER, *mut c_void, SQLINTEGER) -> SQLRETURN;
type DriverConnectWFn = unsafe extern "system" fn(
    SQLHANDLE,
    *mut c_void,
    *mut SQLWCHAR,
    SQLSMALLINT,
    *mut SQLWCHAR,
    SQLSMALLINT,
    *mut SQLSMALLINT,
    SQLUSMALLINT,
) -> SQLRETURN;
type DisconnectFn = unsafe extern "system" fn(SQLHANDLE) -> SQLRETURN;
type ExecDirectWFn = unsafe extern "system" fn(SQLHANDLE, *mut SQLWCHAR, SQLINTEGER) -> SQLRETURN;
type NumResultColsFn = unsafe extern "system" fn(SQLHANDLE, *mut SQLSMALLINT) -> SQLRETURN;
type ColAttributeWFn = unsafe extern "system" fn(
    SQLHANDLE,
    SQLUSMALLINT,
    SQLUSMALLINT,
    *mut c_void,
    SQLSMALLINT,
    *mut SQLSMALLINT,
    *mut SQLLEN,
) -> SQLRETURN;
type GetFunctionsFn =
    unsafe extern "system" fn(SQLHANDLE, SQLUSMALLINT, *mut SQLUSMALLINT) -> SQLRETURN;
type FetchFn = unsafe extern "system" fn(SQLHANDLE) -> SQLRETURN;
type GetDataFn = unsafe extern "system" fn(
    SQLHANDLE,
    SQLUSMALLINT,
    SQLSMALLINT,
    *mut c_void,
    SQLLEN,
    *mut SQLLEN,
) -> SQLRETURN;
type MoreResultsFn = unsafe extern "system" fn(SQLHANDLE) -> SQLRETURN;
type GetInfoWFn = unsafe extern "system" fn(
    SQLHANDLE,
    SQLUSMALLINT,
    *mut c_void,
    SQLSMALLINT,
    *mut SQLSMALLINT,
) -> SQLRETURN;
type GetDiagRecFn = unsafe extern "system" fn(
    SQLSMALLINT,
    SQLHANDLE,
    SQLSMALLINT,
    *mut SQLCHAR,
    *mut SQLINTEGER,
    *mut SQLCHAR,
    SQLSMALLINT,
    *mut SQLSMALLINT,
) -> SQLRETURN;

const DIAG_MESSAGE_LENGTH: usize = 1024;

/// The DM entrypoints the capture uses. Catalog functions are not implemented
/// here; a fixture that calls them reports PENDING.
const DM_CALLS: &[&str] = &[
    "SQLAllocHandle",
    "SQLFreeHandle",
    "SQLSetEnvAttr",
    "SQLSetConnectAttrW",
    "SQLDriverConnectW",
    "SQLDisconnect",
    "SQLExecDirectW",
    "SQLNumResultCols",
    "SQLColAttributeW",
    "SQLGetFunctions",
    "SQLSetStmtAttrW",
    "SQLFetch",
    "SQLGetData",
    "SQLMoreResults",
    "SQLGetInfoW",
];

/// A replay backend over `odbc32.dll`.
pub struct DmBackend {
    library: Library,
    dsn: String,
    skip_reason: Option<String>,
}

impl DmBackend {
    /// Load the Driver Manager. The DSN is expected to be registered already.
    pub fn new(dsn: &str) -> Result<Self, String> {
        // SAFETY: loading the system Driver Manager is inherently unsafe; the
        // symbols are resolved with the ODBC 3.5 signatures below.
        let library = unsafe { Library::new("odbc32.dll") }
            .map_err(|error| format!("could not load odbc32.dll: {error}"))?;
        Ok(Self {
            library,
            dsn: dsn.to_owned(),
            skip_reason: None,
        })
    }

    fn symbol<T: Copy>(&self, name: &[u8]) -> Option<T> {
        // SAFETY: the caller names an ODBC entrypoint with its correct
        // signature; the library lives for the backend's lifetime.
        unsafe { self.library.get::<T>(name).ok().map(|symbol| *symbol) }
    }
}

impl Backend for DmBackend {
    fn label(&self) -> &str {
        "dm"
    }

    fn supports(&mut self, call: &str) -> bool {
        DM_CALLS.contains(&call)
    }

    fn skip_reason(&self) -> Option<&str> {
        self.skip_reason.as_deref()
    }

    fn alloc_handle(&mut self, handle_type: i32, input: Handle) -> (SQLRETURN, Handle) {
        let Some(alloc) = self.symbol::<AllocHandleFn>(b"SQLAllocHandle\0") else {
            return (flex_odbc_test_harness::SQL_ERROR, std::ptr::null_mut());
        };
        let mut output: Handle = std::ptr::null_mut();
        // SAFETY: `input` is null or a live parent handle for this type, and
        // `output` is writable.
        let code = unsafe { alloc(handle_type as SQLSMALLINT, input, &mut output) };
        (code, output)
    }

    fn set_env_attr(&mut self, env: Handle, attribute: i32, value: i64) -> SQLRETURN {
        let Some(set) = self.symbol::<SetEnvAttrFn>(b"SQLSetEnvAttr\0") else {
            return flex_odbc_test_harness::SQL_ERROR;
        };
        // SAFETY: the environment handle is live; integer values are passed as
        // the pointer value itself, as ODBC specifies.
        unsafe { set(env, attribute, value as *mut c_void, 0) }
    }

    fn driver_connect(&mut self, dbc: Handle, _connection_string: &str) -> SQLRETURN {
        let Some(connect) = self.symbol::<DriverConnectWFn>(b"SQLDriverConnectW\0") else {
            return flex_odbc_test_harness::SQL_ERROR;
        };
        let mut input = wide(&format!("DSN={};", self.dsn));
        let mut output = vec![0u16; 1024];
        let mut output_length: SQLSMALLINT = 0;
        // SAFETY: the input is NUL-terminated UTF-16, the output buffer is
        // writable, and the length pointer is valid.
        let code = unsafe {
            connect(
                dbc,
                std::ptr::null_mut(),
                input.as_mut_ptr(),
                constants::SQL_NTS as SQLSMALLINT,
                output.as_mut_ptr(),
                output.len() as SQLSMALLINT,
                &mut output_length,
                constants::SQL_DRIVER_NOPROMPT,
            )
        };
        if code == flex_odbc_test_harness::SQL_ERROR
            && let Some(record) =
                self.diagnostic(flex_odbc_test_harness::SQL_HANDLE_DBC as i32, dbc)
            && matches!(
                record.sql_state.as_str(),
                "IM002" | "IM003" | "IM004" | "IM005"
            )
        {
            self.skip_reason = Some(format!(
                "DSN '{}' is not registered ({} {}); register the driver and DSN, or omit --dm",
                self.dsn, record.sql_state, record.message
            ));
        }
        code
    }

    fn exec_direct(&mut self, stmt: Handle, sql: &str) -> SQLRETURN {
        let Some(exec) = self.symbol::<ExecDirectWFn>(b"SQLExecDirectW\0") else {
            return flex_odbc_test_harness::SQL_ERROR;
        };
        let mut text = wide(sql);
        // SAFETY: the statement handle is live and the text is NUL-terminated.
        unsafe { exec(stmt, text.as_mut_ptr(), constants::SQL_NTS as SQLINTEGER) }
    }

    fn num_result_cols(&mut self, stmt: Handle) -> (SQLRETURN, i32) {
        let Some(num) = self.symbol::<NumResultColsFn>(b"SQLNumResultCols\0") else {
            return (flex_odbc_test_harness::SQL_ERROR, 0);
        };
        let mut count: SQLSMALLINT = 0;
        // SAFETY: the statement handle is live and the count pointer is valid.
        let code = unsafe { num(stmt, &mut count) };
        (code, i32::from(count))
    }

    fn col_attribute_numeric(&mut self, stmt: Handle, column: u16, field: u16) -> (SQLRETURN, i64) {
        let Some(attribute) = self.symbol::<ColAttributeWFn>(b"SQLColAttributeW\0") else {
            return (flex_odbc_test_harness::SQL_ERROR, 0);
        };
        let mut value: SQLLEN = 0;
        // SAFETY: the statement handle is live and the numeric output pointer
        // is valid; the character arguments are null.
        let code = unsafe {
            attribute(
                stmt,
                column,
                field,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                &mut value,
            )
        };
        (code, value as i64)
    }

    fn col_attribute_character(
        &mut self,
        stmt: Handle,
        column: u16,
        field: u16,
        buffer_length: i16,
    ) -> (SQLRETURN, Option<String>, i32) {
        let Some(attribute) = self.symbol::<ColAttributeWFn>(b"SQLColAttributeW\0") else {
            return (flex_odbc_test_harness::SQL_ERROR, None, 0);
        };
        let length = usize::try_from(buffer_length).unwrap_or(0);
        let mut buffer = vec![0u16; length];
        let mut string_length: SQLSMALLINT = 0;
        // SAFETY: the statement handle is live, the buffer is writable for
        // `buffer_length` SQLWCHAR units, and the length pointer is valid.
        let code = unsafe {
            attribute(
                stmt,
                column,
                field,
                buffer.as_mut_ptr().cast(),
                buffer_length,
                &mut string_length,
                std::ptr::null_mut(),
            )
        };
        let text = if success(code) {
            Some(decode_wide(&buffer))
        } else {
            None
        };
        (code, text, i32::from(string_length))
    }

    fn fetch(&mut self, stmt: Handle) -> SQLRETURN {
        let Some(fetch) = self.symbol::<FetchFn>(b"SQLFetch\0") else {
            return flex_odbc_test_harness::SQL_ERROR;
        };
        // SAFETY: the statement handle is live.
        unsafe { fetch(stmt) }
    }

    fn get_data_bytes(
        &mut self,
        stmt: Handle,
        column: u16,
        target_type: i16,
        buffer_length: i64,
    ) -> (SQLRETURN, i64, Vec<u8>) {
        let Some(get_data) = self.symbol::<GetDataFn>(b"SQLGetData\0") else {
            return (flex_odbc_test_harness::SQL_ERROR, 0, Vec::new());
        };
        let size = flex_odbc::odbc::convert::types::CType::try_from(target_type)
            .ok()
            .and_then(flex_odbc::odbc::convert::types::CType::size)
            .unwrap_or_else(|| usize::try_from(buffer_length).unwrap_or(0));
        let mut buffer = vec![0u8; size];
        let mut indicator: SQLLEN = 0;
        // SAFETY: the statement handle is live, the buffer is writable for the
        // C target's size, and the indicator pointer is valid.
        let code = unsafe {
            get_data(
                stmt,
                column,
                target_type,
                buffer.as_mut_ptr().cast(),
                buffer_length as SQLLEN,
                &mut indicator,
            )
        };
        (code, indicator as i64, buffer)
    }

    fn disconnect(&mut self, dbc: Handle) -> SQLRETURN {
        let Some(disconnect) = self.symbol::<DisconnectFn>(b"SQLDisconnect\0") else {
            return flex_odbc_test_harness::SQL_ERROR;
        };
        // SAFETY: the connection handle is live.
        unsafe { disconnect(dbc) }
    }

    fn free_handle(&mut self, handle_type: i32, handle: Handle) -> SQLRETURN {
        let Some(free) = self.symbol::<FreeHandleFn>(b"SQLFreeHandle\0") else {
            return flex_odbc_test_harness::SQL_ERROR;
        };
        // SAFETY: the handle is live for its type.
        unsafe { free(handle_type as SQLSMALLINT, handle) }
    }

    fn diagnostic(&mut self, handle_type: i32, handle: Handle) -> Option<DiagnosticRecord> {
        let get_diag = self.symbol::<GetDiagRecFn>(b"SQLGetDiagRec\0")?;
        let mut state = [0u8; 6];
        let mut native: SQLINTEGER = 0;
        let mut message = [0u8; DIAG_MESSAGE_LENGTH];
        let mut length: SQLSMALLINT = 0;
        // SAFETY: the handle is live for its type and every buffer is sized for
        // the call.
        let code = unsafe {
            get_diag(
                handle_type as SQLSMALLINT,
                handle,
                1,
                state.as_mut_ptr(),
                &mut native,
                message.as_mut_ptr(),
                message.len() as SQLSMALLINT,
                &mut length,
            )
        };
        if !success(code) {
            return None;
        }
        let length = usize::try_from(length).unwrap_or(0).min(message.len());
        Some(DiagnosticRecord {
            sql_state: String::from_utf8_lossy(&state[..5]).into_owned(),
            message: String::from_utf8_lossy(&message[..length]).into_owned(),
        })
    }

    fn set_connect_attr(
        &mut self,
        dbc: Handle,
        attribute: i32,
        value: i64,
        string_length: i32,
    ) -> SQLRETURN {
        let Some(set) = self.symbol::<SetConnectAttrWFn>(b"SQLSetConnectAttrW\0") else {
            return flex_odbc_test_harness::SQL_ERROR;
        };
        // SAFETY: the connection handle is live; integer values are passed as
        // the pointer value itself.
        unsafe { set(dbc, attribute, value as *mut c_void, string_length) }
    }

    fn set_stmt_attr(
        &mut self,
        stmt: Handle,
        attribute: i32,
        value: i64,
        string_length: i32,
    ) -> SQLRETURN {
        let Some(set) = self.symbol::<SetStmtAttrWFn>(b"SQLSetStmtAttrW\0") else {
            return flex_odbc_test_harness::SQL_ERROR;
        };
        // SAFETY: the statement handle is live; integer values are passed as
        // the pointer value itself.
        unsafe { set(stmt, attribute, value as *mut c_void, string_length) }
    }

    fn get_info(
        &mut self,
        dbc: Handle,
        info_type: i32,
        buffer_length: i16,
    ) -> (SQLRETURN, Option<String>, i64) {
        let Some(get_info) = self.symbol::<GetInfoWFn>(b"SQLGetInfoW\0") else {
            return (flex_odbc_test_harness::SQL_ERROR, None, 0);
        };
        let length = usize::try_from(buffer_length).unwrap_or(0).max(2);
        let mut buffer = vec![0u16; length];
        let mut output_length: SQLSMALLINT = 0;
        // SAFETY: the connection handle is live, the buffer is writable for
        // `buffer_length` SQLWCHAR units, and the length pointer is valid.
        let code = unsafe {
            get_info(
                dbc,
                info_type as SQLUSMALLINT,
                buffer.as_mut_ptr().cast(),
                buffer_length,
                &mut output_length,
            )
        };
        // SQL_GETDATA_EXTENSIONS (81) returns a SQLUINTEGER bitmask; decoding
        // it as text would be meaningless.
        if info_type == 81 && success(code) {
            // The DM writes a little-endian SQLUINTEGER into the buffer. The
            // allocation is at least two SQLWCHAR units, so both halves exist.
            let low = u32::from(buffer[0]) | (u32::from(buffer[1]) << 16);
            return (code, None, i64::from(low));
        }
        let text = success(code).then(|| decode_wide(&buffer));
        (code, text, 0)
    }

    fn get_functions(&mut self, dbc: Handle, function_id: i32) -> (SQLRETURN, i64) {
        let Some(get_functions) = self.symbol::<GetFunctionsFn>(b"SQLGetFunctions\0") else {
            return (flex_odbc_test_harness::SQL_ERROR, 0);
        };
        let mut supported: SQLUSMALLINT = 0;
        // SAFETY: the connection handle is live and the output pointer is
        // valid.
        let code = unsafe { get_functions(dbc, function_id as SQLUSMALLINT, &mut supported) };
        (code, i64::from(supported))
    }

    fn more_results(&mut self, stmt: Handle) -> SQLRETURN {
        let Some(more) = self.symbol::<MoreResultsFn>(b"SQLMoreResults\0") else {
            return flex_odbc_test_harness::SQL_ERROR;
        };
        // SAFETY: the statement handle is live.
        unsafe { more(stmt) }
    }
}

/// UTF-16LE with a NUL terminator.
fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Decode a NUL-terminated UTF-16 buffer.
fn decode_wide(buffer: &[u16]) -> String {
    let end = buffer
        .iter()
        .position(|unit| *unit == 0)
        .unwrap_or(buffer.len());
    String::from_utf16_lossy(&buffer[..end])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wide_round_trip() {
        let units = wide("DSN=café;");
        assert_eq!(*units.last().unwrap(), 0);
        assert_eq!(decode_wide(&units), "DSN=café;");
    }
}
