//! Direct replay: call flex-odbc's ANSI exports without the Driver Manager.
//!
//! The harness's `DriverApi` already wraps the linked rlib or a loaded
//! `flex_odbc.dll`, converts character buffers, and decodes diagnostics, so the
//! simulator reuses it instead of duplicating the FFI. Wide (`SQL...W`)
//! captured calls are normalized to the ANSI exports; the report notes the
//! thunk. Unsupported calls are classified PENDING before this backend sees
//! them.

use std::path::Path;
use std::sync::LazyLock;

use flex_odbc_test_harness::parameter_baselines::ParameterBinding;
use flex_odbc_test_harness::{
    DriverApi, DriverMode, FilterArg, SQL_NTS_LEN, SQLINTEGER, SQLLEN, SQLPOINTER, SQLRETURN,
    SQLSMALLINT,
};

use crate::backend::{Backend, DiagnosticRecord, Handle};

/// The checked-in export surface shared with the ABI tests: one symbol per
/// line, with an optional `direct` token for calls direct replay dispatches.
const EXPORTED_SYMBOLS: &str = include_str!("../../../sdk/abi-tests/exported-symbols.txt");

struct Exports {
    /// Every symbol in the checked-in export list.
    all: Vec<&'static str>,
    /// The ANSI exports: every symbol that is not a `SQL...W` entrypoint.
    ansi: Vec<&'static str>,
    /// The calls direct replay dispatches, including wide forms normalized to
    /// their ANSI export.
    direct: Vec<&'static str>,
}

static EXPORTS: LazyLock<Exports> = LazyLock::new(parse_exports);

// The checked-in export list is a build-time fixture; a malformed line is a
// fixture defect, not a runtime condition.
#[allow(clippy::expect_used)]
fn parse_exports() -> Exports {
    let mut exports = Exports {
        all: Vec::new(),
        ansi: Vec::new(),
        direct: Vec::new(),
    };
    for line in EXPORTED_SYMBOLS.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut fields = line.split_whitespace();
        let symbol = fields.next().expect("an export line names a symbol");
        exports.all.push(symbol);
        if !symbol.ends_with('W') {
            exports.ansi.push(symbol);
        }
        if fields.next() == Some("direct") {
            exports.direct.push(symbol);
        }
    }
    exports
}

/// The ANSI entrypoints in the checked-in export list.
pub fn ansi_exports() -> &'static [&'static str] {
    &EXPORTS.ansi
}

/// Whether the checked-in export list contains `name`.
pub fn is_exported(name: &str) -> bool {
    EXPORTS.all.contains(&name)
}

/// Whether direct replay implements a captured call. Wide calls count as
/// supported only when they are in the list marked `direct`.
pub fn supports_call(call: &str) -> bool {
    EXPORTS.direct.contains(&call)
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

    fn bind_parameter(&mut self, stmt: Handle, binding: &ParameterBinding) -> SQLRETURN {
        self.api.bind_parameter_value(stmt, binding)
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
                .get_data_bytes(stmt, column, target_type, buffer_length as SQLLEN, false);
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
        dbc: Handle,
        attribute: i32,
        value: i64,
        string_length: i32,
    ) -> SQLRETURN {
        self.api
            .set_connect_attr(dbc, attribute, value as usize as SQLPOINTER, string_length)
    }

    fn set_stmt_attr(
        &mut self,
        stmt: Handle,
        attribute: i32,
        value: i64,
        string_length: i32,
    ) -> SQLRETURN {
        self.api
            .set_stmt_attr(stmt, attribute, value as usize as SQLPOINTER, string_length)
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

    fn more_results(&mut self, stmt: Handle) -> SQLRETURN {
        self.api.more_results(stmt)
    }

    fn get_type_info(&mut self, stmt: Handle, data_type: i32) -> SQLRETURN {
        let Ok(data_type) = i16::try_from(data_type) else {
            return flex_odbc_test_harness::SQL_ERROR;
        };
        self.api.get_type_info(stmt, data_type)
    }

    fn tables(
        &mut self,
        stmt: Handle,
        catalog: FilterArg,
        schema: FilterArg,
        table: FilterArg,
        table_type: FilterArg,
    ) -> SQLRETURN {
        self.api.tables(stmt, catalog, schema, table, table_type)
    }

    fn columns(
        &mut self,
        stmt: Handle,
        catalog: FilterArg,
        schema: FilterArg,
        table: FilterArg,
        column: FilterArg,
    ) -> SQLRETURN {
        self.api.columns(stmt, catalog, schema, table, column)
    }

    fn primary_keys(
        &mut self,
        stmt: Handle,
        catalog: FilterArg,
        schema: FilterArg,
        table: FilterArg,
    ) -> SQLRETURN {
        self.api.primary_keys(stmt, catalog, schema, table)
    }

    #[allow(clippy::too_many_arguments)]
    fn foreign_keys(
        &mut self,
        stmt: Handle,
        pk_catalog: FilterArg,
        pk_schema: FilterArg,
        pk_table: FilterArg,
        fk_catalog: FilterArg,
        fk_schema: FilterArg,
        fk_table: FilterArg,
    ) -> SQLRETURN {
        self.api.foreign_keys(
            stmt, pk_catalog, pk_schema, pk_table, fk_catalog, fk_schema, fk_table,
        )
    }

    fn get_diag_rec(
        &mut self,
        handle_type: i32,
        handle: Handle,
        record: i32,
    ) -> (SQLRETURN, Option<String>) {
        let (Ok(handle_type), Ok(record)) = (i16::try_from(handle_type), i16::try_from(record))
        else {
            return (flex_odbc_test_harness::SQL_ERROR, None);
        };
        self.api.get_diag_rec(handle_type, handle, record)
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
    fn catalog_calls_are_dispatched() {
        for call in [
            "SQLTables",
            "SQLTablesW",
            "SQLColumns",
            "SQLColumnsW",
            "SQLPrimaryKeys",
            "SQLPrimaryKeysW",
            "SQLForeignKeys",
            "SQLForeignKeysW",
            "SQLGetTypeInfo",
            "SQLGetDiagRec",
            "SQLGetDiagRecW",
        ] {
            assert!(supports_call(call), "{call} should be dispatched");
        }
    }

    #[test]
    fn success_codes_are_equivalent() {
        assert!(crate::backend::success(0));
        assert!(crate::backend::success(1));
        assert!(!crate::backend::success(-1));
        assert!(!crate::backend::success(100));
    }

    #[test]
    fn export_list_has_the_documented_counts() {
        assert_eq!(EXPORTS.all.len(), 92);
        assert_eq!(ansi_exports().len(), 62);
        assert_eq!(EXPORTS.direct.len(), 33);
    }

    #[test]
    fn export_list_has_no_duplicates() {
        let unique: std::collections::HashSet<&str> = EXPORTS.all.iter().copied().collect();
        assert_eq!(unique.len(), EXPORTS.all.len());
    }

    #[test]
    fn ansi_exports_do_not_end_in_w() {
        assert!(ansi_exports().iter().all(|name| !name.ends_with('W')));
    }

    #[test]
    fn every_direct_call_is_exported() {
        for call in &EXPORTS.direct {
            assert!(is_exported(call), "{call} is dispatched but not exported");
        }
    }

    #[test]
    fn dispatched_wide_calls_have_an_exported_ansi_base() {
        for call in &EXPORTS.direct {
            if !call.ends_with('W') {
                continue;
            }
            let ansi = ansi_name(call);
            assert!(is_exported(ansi), "{call}: {ansi} is not exported");
            assert!(supports_call(ansi), "{call}: {ansi} is not dispatched");
        }
    }

    #[test]
    fn derived_lists_cover_the_landed_surface() {
        for call in ["SQLPrepare", "SQLExecute", "SQLCopyDesc", "SQLCancel"] {
            assert!(is_exported(call), "{call} is not exported");
            assert!(!supports_call(call), "{call} should not be dispatched");
        }
        for call in ["SQLTablesW", "SQLGetDiagRecW"] {
            assert!(is_exported(call), "{call} is not exported");
            assert!(supports_call(call), "{call} should be dispatched");
        }
        for call in ["SQLSetConnectAttrW", "SQLSetStmtAttrW"] {
            assert!(is_exported(call), "{call} is not exported");
            assert!(supports_call(call), "{call} should be dispatched");
        }
        for call in ["SQLBindParameter", "SQLMoreResults"] {
            assert!(is_exported(call), "{call} is not exported");
            assert!(supports_call(call), "{call} should be dispatched");
        }
    }
}
