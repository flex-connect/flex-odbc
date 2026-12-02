//! Direct replay: call flex-odbc's ANSI exports without the Driver Manager.
//!
//! The harness's `DriverApi` already wraps the linked rlib or a loaded
//! `flex_odbc.dll`, converts character buffers, and decodes diagnostics, so the
//! simulator reuses it instead of duplicating the FFI. Wide (`SQL...W`)
//! captured calls are normalized to the ANSI exports; the report notes the
//! thunk. Unsupported calls are classified PENDING before this backend sees
//! them.

use std::path::Path;

use flex_odbc_test_harness::{
    DriverApi, DriverMode, SQL_NTS_LEN, SQLINTEGER, SQLLEN, SQLRETURN, SQLSMALLINT,
};

use crate::backend::{Backend, DiagnosticRecord, Handle};

/// The ANSI entrypoints the driver exports today. Used to explain why a wide
/// call is pending: a missing ANSI export is a driver gap, while an existing
/// ANSI export with no wide form is the Phase 5 thunk gap.
pub const ANSI_EXPORTS: &[&str] = &[
    "SQLAllocHandle",
    "SQLFreeHandle",
    "SQLAllocEnv",
    "SQLFreeEnv",
    "SQLAllocConnect",
    "SQLFreeConnect",
    "SQLSetEnvAttr",
    "SQLConnect",
    "SQLDriverConnect",
    "SQLDisconnect",
    "SQLExecDirect",
    "SQLFreeStmt",
    "SQLCloseCursor",
    "SQLFetch",
    "SQLBindCol",
    "SQLGetData",
    "SQLNumResultCols",
    "SQLDescribeCol",
    "SQLColAttribute",
    "SQLRowCount",
    "SQLGetInfo",
    "SQLGetFunctions",
    "SQLGetDiagRec",
    "SQLGetDiagField",
];

/// The calls direct replay can execute: the captured name, including wide
/// forms that are normalized to ANSI.
const DISPATCH_CALLS: &[&str] = &[
    "SQLAllocHandle",
    "SQLFreeHandle",
    "SQLSetEnvAttr",
    "SQLDriverConnect",
    "SQLDriverConnectW",
    "SQLDisconnect",
    "SQLExecDirect",
    "SQLExecDirectW",
    "SQLNumResultCols",
    "SQLColAttribute",
    "SQLColAttributeW",
    "SQLFetch",
    "SQLGetData",
    "SQLGetInfo",
    "SQLGetInfoW",
    "SQLGetFunctions",
];

/// Whether direct replay implements a captured call. Wide calls count as
/// supported only when their ANSI export is implemented.
pub fn supports_call(call: &str) -> bool {
    DISPATCH_CALLS.contains(&call)
}

/// The ANSI entrypoint a wide call normalizes to.
pub fn ansi_name(call: &str) -> &str {
    call.strip_suffix('W').unwrap_or(call)
}

/// A direct backend over the linked library or a loaded DLL.
pub struct DirectBackend {
    api: Box<dyn DriverApi>,
    label: String,
}

impl DirectBackend {
    /// Use the linked `flex_odbc` rlib.
    pub fn library() -> Self {
        Self {
            api: Box::new(flex_odbc_test_harness::LibraryDriver::default()),
            label: "library".to_owned(),
        }
    }

    /// Load a built `flex_odbc.dll`.
    pub fn dll(path: &Path) -> Result<Self, String> {
        let driver = DriverMode::Dll(path.to_path_buf()).driver()?;
        Ok(Self {
            api: driver,
            label: format!("dll:{}", path.display()),
        })
    }
}

impl Backend for DirectBackend {
    fn label(&self) -> &str {
        &self.label
    }

    fn supports(&mut self, call: &str) -> bool {
        supports_call(call)
    }

    fn alloc_handle(&mut self, handle_type: i32, input: Handle) -> (SQLRETURN, Handle) {
        let (code, output) = self.api.alloc_handle(handle_type as SQLSMALLINT, input);
        (code, output)
    }

    fn set_env_attr(&mut self, env: Handle, attribute: i32, value: i64) -> SQLRETURN {
        self.api.set_env_attr(env, attribute, value as SQLLEN)
    }

    fn driver_connect(&mut self, dbc: Handle, connection_string: &str) -> SQLRETURN {
        let mut input = connection_string.as_bytes().to_vec();
        input.push(0);
        let mut output = vec![0u8; 1024];
        let (code, _) = self.api.driver_connect(dbc, &mut input, &mut output);
        code
    }

    fn exec_direct(&mut self, stmt: Handle, sql: &str) -> SQLRETURN {
        let mut text = sql.as_bytes().to_vec();
        text.push(0);
        self.api
            .exec_direct(stmt, Some(&mut text), SQL_NTS_LEN as SQLINTEGER)
    }

    fn num_result_cols(&mut self, stmt: Handle) -> (SQLRETURN, i32) {
        let (code, count) = self.api.num_result_cols(stmt);
        (code, i32::from(count))
    }

    fn col_attribute_numeric(&mut self, stmt: Handle, column: u16, field: u16) -> (SQLRETURN, i64) {
        let (code, value) = self.api.col_attribute_numeric(stmt, column, field);
        (code, value as i64)
    }

    fn col_attribute_character(
        &mut self,
        stmt: Handle,
        column: u16,
        field: u16,
        buffer_length: i16,
    ) -> (SQLRETURN, Option<String>, i32) {
        let (code, text, length) =
            self.api
                .col_attribute_character(stmt, column, field, buffer_length, false);
        (code, text, i32::from(length))
    }

    fn fetch(&mut self, stmt: Handle) -> SQLRETURN {
        self.api.fetch(stmt)
    }

    fn get_data_bytes(
        &mut self,
        stmt: Handle,
        column: u16,
        target_type: i16,
        buffer_length: i64,
    ) -> (SQLRETURN, i64, Vec<u8>) {
        let (code, indicator, bytes) =
            self.api
                .get_data_bytes(stmt, column, target_type, buffer_length as SQLLEN);
        (code, indicator as i64, bytes)
    }

    fn disconnect(&mut self, dbc: Handle) -> SQLRETURN {
        self.api.disconnect(dbc)
    }

    fn free_handle(&mut self, handle_type: i32, handle: Handle) -> SQLRETURN {
        self.api.free_handle(handle_type as SQLSMALLINT, handle)
    }

    fn diagnostic(&mut self, handle_type: i32, handle: Handle) -> Option<DiagnosticRecord> {
        let (_, sql_state) = self.api.get_diag_rec(handle_type as SQLSMALLINT, handle, 1);
        let sql_state = sql_state?;
        let text = self.api.diagnostics(handle_type as SQLSMALLINT, handle);
        let message = text
            .split_once(": ")
            .map(|(_, message)| message.to_owned())
            .unwrap_or(text);
        Some(DiagnosticRecord { sql_state, message })
    }

    fn set_connect_attr(
        &mut self,
        _dbc: Handle,
        _attribute: i32,
        _value: i64,
        _string_length: i32,
    ) -> SQLRETURN {
        unreachable!("direct replay dispatches SQLSetConnectAttr only when supported")
    }

    fn set_stmt_attr(
        &mut self,
        _stmt: Handle,
        _attribute: i32,
        _value: i64,
        _string_length: i32,
    ) -> SQLRETURN {
        unreachable!("direct replay dispatches SQLSetStmtAttr only when supported")
    }

    fn get_info(
        &mut self,
        dbc: Handle,
        info_type: i32,
        buffer_length: i16,
    ) -> (SQLRETURN, Option<String>, i64) {
        let Ok(info_type) = u16::try_from(info_type) else {
            return (flex_odbc_test_harness::SQL_ERROR, None, 0);
        };
        let (code, bytes, _length) = self.api.get_info(dbc, info_type, buffer_length, false);
        if !crate::backend::success(code) {
            return (code, None, 0);
        }
        // SQL_GETDATA_EXTENSIONS (81) is an SQLUINTEGER; SQLUSMALLINT
        // InfoTypes report a 16-bit value. Every other implemented type is a
        // character string.
        match info_type {
            81 => {
                let value = bytes
                    .get(..4)
                    .map(|bytes| u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
                    .unwrap_or(0);
                (code, None, i64::from(value))
            }
            1 => {
                let value = bytes
                    .get(..2)
                    .map(|bytes| u16::from_le_bytes([bytes[0], bytes[1]]))
                    .unwrap_or(0);
                (code, None, i64::from(value))
            }
            _ => {
                let end = bytes
                    .iter()
                    .position(|byte| *byte == 0)
                    .unwrap_or(bytes.len());
                (
                    code,
                    Some(flex_odbc::platform::decode_ansi(&bytes[..end])),
                    0,
                )
            }
        }
    }

    fn get_functions(&mut self, dbc: Handle, function_id: i32) -> (SQLRETURN, i64) {
        let Ok(function_id) = u16::try_from(function_id) else {
            return (flex_odbc_test_harness::SQL_ERROR, 0);
        };
        // The fixture asks for individual ids. The array selectors (0 and 999)
        // are not modeled here; fail rather than report a bitmap word as a
        // scalar answer.
        if function_id == 0 || function_id == 999 {
            return (flex_odbc_test_harness::SQL_ERROR, 0);
        }
        let (code, words) = self.api.get_functions(dbc, function_id);
        // An individual id's one-word answer is its support value.
        let value = words.first().copied().unwrap_or(0);
        (code, i64::from(value))
    }

    fn more_results(&mut self, _stmt: Handle) -> SQLRETURN {
        unreachable!("direct replay dispatches SQLMoreResults only when supported")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wide_calls_are_normalized_when_the_ansi_export_exists() {
        assert!(supports_call("SQLDriverConnectW"));
        assert!(supports_call("SQLExecDirectW"));
        assert!(supports_call("SQLColAttributeW"));
        assert!(supports_call("SQLGetInfoW"));
        assert_eq!(ansi_name("SQLDriverConnectW"), "SQLDriverConnect");
        assert_eq!(ansi_name("SQLGetInfoW"), "SQLGetInfo");
        assert!(supports_call("SQLExecDirectW"));
        assert!(!supports_call("SQLExecDirectX"));
    }

    #[test]
    fn sql_get_functions_is_now_dispatched() {
        assert!(supports_call("SQLGetFunctions"));
    }

    #[test]
    fn missing_functions_are_not_supported() {
        for call in [
            "SQLSetConnectAttrW",
            "SQLSetStmtAttrW",
            "SQLMoreResults",
            "SQLTablesW",
            "SQLColumnsW",
            "SQLPrimaryKeysW",
            "SQLForeignKeysW",
            "SQLGetTypeInfo",
            "SQLGetDiagRecW",
        ] {
            assert!(!supports_call(call), "{call} should be pending");
        }
    }

    #[test]
    fn success_codes_are_equivalent() {
        assert!(crate::backend::success(0));
        assert!(crate::backend::success(1));
        assert!(!crate::backend::success(-1));
        assert!(!crate::backend::success(100));
    }
}
