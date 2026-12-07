//! Proves the real C ABI: loads `flex_odbc.dll` the way an ODBC Driver Manager
//! would and calls the exported symbols through their function pointers.
//!
//! Build the driver and the mock sidecar first (`scripts/test.ps1` does both).
//! Override the DLL location with `FLEX_ODBC_DLL`.

#![allow(non_snake_case)]

use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use flex_odbc_test_support::EnvGuard;
use libloading::{Library, Symbol};

type SqlReturn = i16;
type SqlHandle = *mut c_void;

type AllocHandleFn = unsafe extern "system" fn(i16, SqlHandle, *mut SqlHandle) -> SqlReturn;
type FreeHandleFn = unsafe extern "system" fn(i16, SqlHandle) -> SqlReturn;
type SetEnvAttrFn = unsafe extern "system" fn(SqlHandle, i32, *mut c_void, i32) -> SqlReturn;
type GetDiagRecFn = unsafe extern "system" fn(
    i16,
    SqlHandle,
    i16,
    *mut u8,
    *mut i32,
    *mut u8,
    i16,
    *mut i16,
) -> SqlReturn;
type GetDiagRecWFn = unsafe extern "system" fn(
    i16,
    SqlHandle,
    i16,
    *mut u16,
    *mut i32,
    *mut u16,
    i16,
    *mut i16,
) -> SqlReturn;
type GetDiagFieldFn =
    unsafe extern "system" fn(i16, SqlHandle, i16, i16, *mut c_void, i16, *mut i16) -> SqlReturn;
type DriverConnectFn = unsafe extern "system" fn(
    SqlHandle,
    SqlHandle,
    *mut u8,
    i16,
    *mut u8,
    i16,
    *mut i16,
    u16,
) -> SqlReturn;
type DriverConnectWFn = unsafe extern "system" fn(
    SqlHandle,
    SqlHandle,
    *mut u16,
    i16,
    *mut u16,
    i16,
    *mut i16,
    u16,
) -> SqlReturn;
type ConnectFn =
    unsafe extern "system" fn(SqlHandle, *mut u8, i16, *mut u8, i16, *mut u8, i16) -> SqlReturn;
type ConnectWFn =
    unsafe extern "system" fn(SqlHandle, *mut u16, i16, *mut u16, i16, *mut u16, i16) -> SqlReturn;
type DisconnectFn = unsafe extern "system" fn(SqlHandle) -> SqlReturn;
type PrepareFn = unsafe extern "system" fn(SqlHandle, *mut u8, i32) -> SqlReturn;
type PrepareWFn = unsafe extern "system" fn(SqlHandle, *mut u16, i32) -> SqlReturn;
type ExecDirectFn = unsafe extern "system" fn(SqlHandle, *mut u8, i32) -> SqlReturn;
type ExecDirectWFn = unsafe extern "system" fn(SqlHandle, *mut u16, i32) -> SqlReturn;
type ExecuteFn = unsafe extern "system" fn(SqlHandle) -> SqlReturn;
type FetchFn = unsafe extern "system" fn(SqlHandle) -> SqlReturn;
type NumResultColsFn = unsafe extern "system" fn(SqlHandle, *mut i16) -> SqlReturn;
type DescribeColFn = unsafe extern "system" fn(
    SqlHandle,
    u16,
    *mut u8,
    i16,
    *mut i16,
    *mut i16,
    *mut usize,
    *mut i16,
    *mut i16,
) -> SqlReturn;
type DescribeColWFn = unsafe extern "system" fn(
    SqlHandle,
    u16,
    *mut u16,
    i16,
    *mut i16,
    *mut i16,
    *mut usize,
    *mut i16,
    *mut i16,
) -> SqlReturn;
type ColAttributeFn = unsafe extern "system" fn(
    SqlHandle,
    u16,
    u16,
    *mut c_void,
    i16,
    *mut i16,
    *mut isize,
) -> SqlReturn;
type GetDataFn =
    unsafe extern "system" fn(SqlHandle, u16, i16, *mut c_void, isize, *mut isize) -> SqlReturn;
type GetDescFieldFn =
    unsafe extern "system" fn(SqlHandle, i16, u16, *mut c_void, i32, *mut i32) -> SqlReturn;
type GetDescFieldWFn =
    unsafe extern "system" fn(SqlHandle, i16, u16, *mut c_void, i32, *mut i32) -> SqlReturn;
type GetDescRecFn = unsafe extern "system" fn(
    SqlHandle,
    i16,
    *mut u8,
    i16,
    *mut i16,
    *mut i16,
    *mut i16,
    *mut isize,
    *mut i16,
    *mut i16,
    *mut i16,
) -> SqlReturn;
type GetDescRecWFn = unsafe extern "system" fn(
    SqlHandle,
    i16,
    *mut u16,
    i16,
    *mut i16,
    *mut i16,
    *mut i16,
    *mut isize,
    *mut i16,
    *mut i16,
    *mut i16,
) -> SqlReturn;
type SetDescFieldFn = unsafe extern "system" fn(SqlHandle, i16, u16, *mut c_void, i32) -> SqlReturn;
type SetDescRecFn = unsafe extern "system" fn(
    SqlHandle,
    i16,
    i16,
    i16,
    isize,
    i16,
    i16,
    *mut c_void,
    *mut isize,
    *mut isize,
) -> SqlReturn;
type SetDescFieldWFn =
    unsafe extern "system" fn(SqlHandle, i16, u16, *mut c_void, i32) -> SqlReturn;
type CopyDescFn = unsafe extern "system" fn(SqlHandle, SqlHandle) -> SqlReturn;
type BindColFn =
    unsafe extern "system" fn(SqlHandle, u16, i16, *mut c_void, isize, *mut isize) -> SqlReturn;
type BindParameterFn = unsafe extern "system" fn(
    SqlHandle,
    u16,
    i16,
    i16,
    i16,
    usize,
    i16,
    *mut c_void,
    isize,
    *mut isize,
) -> SqlReturn;
type NumParamsFn = unsafe extern "system" fn(SqlHandle, *mut i16) -> SqlReturn;
type DescribeParamFn = unsafe extern "system" fn(
    SqlHandle,
    u16,
    *mut i16,
    *mut usize,
    *mut i16,
    *mut i16,
) -> SqlReturn;
type FreeStmtFn = unsafe extern "system" fn(SqlHandle, u16) -> SqlReturn;
type CloseCursorFn = unsafe extern "system" fn(SqlHandle) -> SqlReturn;
type SetCursorNameFn = unsafe extern "system" fn(SqlHandle, *mut u8, i16) -> SqlReturn;
type SetCursorNameWFn = unsafe extern "system" fn(SqlHandle, *mut u16, i16) -> SqlReturn;
type GetCursorNameFn = unsafe extern "system" fn(SqlHandle, *mut u8, i16, *mut i16) -> SqlReturn;
type GetCursorNameWFn = unsafe extern "system" fn(SqlHandle, *mut u16, i16, *mut i16) -> SqlReturn;
type NativeSqlFn =
    unsafe extern "system" fn(SqlHandle, *mut u8, i32, *mut u8, i32, *mut i32) -> SqlReturn;
type NativeSqlWFn =
    unsafe extern "system" fn(SqlHandle, *mut u16, i32, *mut u16, i32, *mut i32) -> SqlReturn;
type CancelFn = unsafe extern "system" fn(SqlHandle) -> SqlReturn;
type CancelHandleFn = unsafe extern "system" fn(i16, SqlHandle) -> SqlReturn;
type SetAttrFn = unsafe extern "system" fn(SqlHandle, i32, *mut c_void, i32) -> SqlReturn;
type GetAttrFn = unsafe extern "system" fn(SqlHandle, i32, *mut c_void, i32, *mut i32) -> SqlReturn;
type RowCountFn = unsafe extern "system" fn(SqlHandle, *mut isize) -> SqlReturn;
type GetInfoFn = unsafe extern "system" fn(SqlHandle, u16, *mut c_void, i16, *mut i16) -> SqlReturn;
type GetFunctionsFn = unsafe extern "system" fn(SqlHandle, u16, *mut u16) -> SqlReturn;
type EndTranFn = unsafe extern "system" fn(i16, SqlHandle, i16) -> SqlReturn;
type GetTypeInfoFn = unsafe extern "system" fn(SqlHandle, i16) -> SqlReturn;
type GetTypeInfoWFn = unsafe extern "system" fn(SqlHandle, i16) -> SqlReturn;
type TablesFn = unsafe extern "system" fn(
    SqlHandle,
    *mut u8,
    i16,
    *mut u8,
    i16,
    *mut u8,
    i16,
    *mut u8,
    i16,
) -> SqlReturn;
type TablesWFn = unsafe extern "system" fn(
    SqlHandle,
    *mut u16,
    i16,
    *mut u16,
    i16,
    *mut u16,
    i16,
    *mut u16,
    i16,
) -> SqlReturn;
type ColumnsFn = unsafe extern "system" fn(
    SqlHandle,
    *mut u8,
    i16,
    *mut u8,
    i16,
    *mut u8,
    i16,
    *mut u8,
    i16,
) -> SqlReturn;
type ColumnsWFn = unsafe extern "system" fn(
    SqlHandle,
    *mut u16,
    i16,
    *mut u16,
    i16,
    *mut u16,
    i16,
    *mut u16,
    i16,
) -> SqlReturn;
type PrimaryKeysFn =
    unsafe extern "system" fn(SqlHandle, *mut u8, i16, *mut u8, i16, *mut u8, i16) -> SqlReturn;
type PrimaryKeysWFn =
    unsafe extern "system" fn(SqlHandle, *mut u16, i16, *mut u16, i16, *mut u16, i16) -> SqlReturn;
type StatisticsFn = unsafe extern "system" fn(
    SqlHandle,
    *mut u8,
    i16,
    *mut u8,
    i16,
    *mut u8,
    i16,
    u16,
    u16,
) -> SqlReturn;
type ProceduresFn =
    unsafe extern "system" fn(SqlHandle, *mut u8, i16, *mut u8, i16, *mut u8, i16) -> SqlReturn;
type TablePrivilegesFn =
    unsafe extern "system" fn(SqlHandle, *mut u8, i16, *mut u8, i16, *mut u8, i16) -> SqlReturn;
type ColumnPrivilegesFn = unsafe extern "system" fn(
    SqlHandle,
    *mut u8,
    i16,
    *mut u8,
    i16,
    *mut u8,
    i16,
    *mut u8,
    i16,
) -> SqlReturn;
type ColumnPrivilegesWFn = unsafe extern "system" fn(
    SqlHandle,
    *mut u16,
    i16,
    *mut u16,
    i16,
    *mut u16,
    i16,
    *mut u16,
    i16,
) -> SqlReturn;
type TablePrivilegesWFn =
    unsafe extern "system" fn(SqlHandle, *mut u16, i16, *mut u16, i16, *mut u16, i16) -> SqlReturn;
type ProceduresWFn =
    unsafe extern "system" fn(SqlHandle, *mut u16, i16, *mut u16, i16, *mut u16, i16) -> SqlReturn;
type ProcedureColumnsFn = unsafe extern "system" fn(
    SqlHandle,
    *mut u8,
    i16,
    *mut u8,
    i16,
    *mut u8,
    i16,
    *mut u8,
    i16,
) -> SqlReturn;
type ProcedureColumnsWFn = unsafe extern "system" fn(
    SqlHandle,
    *mut u16,
    i16,
    *mut u16,
    i16,
    *mut u16,
    i16,
    *mut u16,
    i16,
) -> SqlReturn;
type StatisticsWFn = unsafe extern "system" fn(
    SqlHandle,
    *mut u16,
    i16,
    *mut u16,
    i16,
    *mut u16,
    i16,
    u16,
    u16,
) -> SqlReturn;
type ForeignKeysFn = unsafe extern "system" fn(
    SqlHandle,
    *mut u8,
    i16,
    *mut u8,
    i16,
    *mut u8,
    i16,
    *mut u8,
    i16,
    *mut u8,
    i16,
    *mut u8,
    i16,
) -> SqlReturn;
type ForeignKeysWFn = unsafe extern "system" fn(
    SqlHandle,
    *mut u16,
    i16,
    *mut u16,
    i16,
    *mut u16,
    i16,
    *mut u16,
    i16,
    *mut u16,
    i16,
    *mut u16,
    i16,
) -> SqlReturn;

const SQL_HANDLE_ENV: i16 = 1;
const SQL_HANDLE_DBC: i16 = 2;
const SQL_HANDLE_STMT: i16 = 3;
const SQL_HANDLE_DESC: i16 = 4;
const SQL_ATTR_ODBC_VERSION: i32 = 200;
const SQL_ATTR_MAX_ROWS: i32 = 1;
const SQL_ATTR_ROW_NUMBER: i32 = 14;
const SQL_ATTR_ACCESS_MODE: i32 = 101;
const SQL_ATTR_AUTOCOMMIT: i32 = 102;
const SQL_ATTR_LOGIN_TIMEOUT: i32 = 103;
const SQL_ATTR_CURRENT_CATALOG: i32 = 109;
const SQL_ATTR_QUIET_MODE: i32 = 111;
const SQL_ATTR_PACKET_SIZE: i32 = 112;
const SQL_ATTR_CONNECTION_TIMEOUT: i32 = 113;
const SQL_ATTR_CONNECTION_DEAD: i32 = 1209;
const SQL_ATTR_AUTO_IPD: i32 = 10001;
const SQL_ATTR_METADATA_ID: i32 = 10014;
const SQL_ATTR_QUERY_TIMEOUT: i32 = 0;
const SQL_ATTR_CURSOR_TYPE: i32 = 6;
const SQL_ATTR_CONCURRENCY: i32 = 7;
const SQL_ATTR_ROW_BIND_TYPE: i32 = 5;
const SQL_ATTR_ROW_BIND_OFFSET_PTR: i32 = 23;
const SQL_ATTR_ROW_ARRAY_SIZE: i32 = 27;
const SQL_ATTR_APP_ROW_DESC: i32 = 10010;
const SQL_ATTR_APP_PARAM_DESC: i32 = 10011;
const SQL_ATTR_IMP_ROW_DESC: i32 = 10012;
const SQL_ATTR_IMP_PARAM_DESC: i32 = 10013;
const SQL_DIAG_RETURNCODE: i16 = 1;
const SQL_DIAG_NUMBER: i16 = 2;
const SQL_DIAG_SQLSTATE: i16 = 4;
const SQL_DIAG_NATIVE: i16 = 5;
const SQL_DIAG_MESSAGE_TEXT: i16 = 6;
const SQL_MODE_READ_ONLY: usize = 1;
const SQL_METADATA_ID_ON: usize = 1;
const SQL_C_CHAR: i16 = 1;
const SQL_C_NUMERIC: i16 = 2;
const SQL_C_WCHAR: i16 = -8;
const SQL_C_BIT: i16 = -7;
const SQL_C_SLONG: i16 = -16;
const SQL_C_DOUBLE: i16 = 8;
const SQL_C_TYPE_DATE: i16 = 91;
const SQL_C_TYPE_TIMESTAMP: i16 = 93;
const SQL_C_DEFAULT: i16 = 99;
const SQL_NULL_DATA: isize = -1;
const SQL_SUCCESS_WITH_INFO: i16 = 1;
const SQL_CLOSE: u16 = 0;
const SQL_DROP: u16 = 1;
const SQL_UNBIND: u16 = 2;
const SQL_RESET_PARAMS: u16 = 3;
const SQL_SUCCESS: i16 = 0;
const SQL_NO_DATA: i16 = 100;
const SQL_ERROR: i16 = -1;
const SQL_INVALID_HANDLE: i16 = -2;
const SQL_COMMIT: i16 = 0;
const SQL_ROLLBACK: i16 = 1;
const SQL_INDEX_UNIQUE: u16 = 0;
const SQL_INDEX_ALL: u16 = 1;
const SQL_QUICK: u16 = 0;
const SQL_ENSURE: u16 = 1;

const SQL_DESC_CONCISE_TYPE: u16 = 2;
const SQL_DESC_COUNT: u16 = 1001;
const SQL_DESC_NAME: u16 = 1011;
const SQL_DESC_TYPE: u16 = 1002;
const SQL_DESC_TABLE_NAME: u16 = 15;
const SQL_DESC_SCHEMA_NAME: u16 = 16;
const SQL_DESC_CATALOG_NAME: u16 = 17;
const SQL_DESC_LABEL: u16 = 18;
const SQL_DESC_TYPE_NAME: u16 = 14;
const SQL_DESC_BASE_COLUMN_NAME: u16 = 22;
const SQL_DESC_BASE_TABLE_NAME: u16 = 23;
const SQL_DESC_LITERAL_PREFIX: u16 = 27;
const SQL_DESC_LITERAL_SUFFIX: u16 = 28;
const SQL_DESC_PRECISION: u16 = 1005;
const SQL_COLUMN_PRECISION: u16 = 4;
const SQL_DESC_SCALE: u16 = 1006;
const SQL_COLUMN_SCALE: u16 = 5;
const SQL_DESC_LENGTH: u16 = 1003;
const SQL_COLUMN_LENGTH: u16 = 3;
const SQL_DESC_OCTET_LENGTH: u16 = 1013;
const SQL_DESC_DISPLAY_SIZE: u16 = 6;
const SQL_DESC_UNSIGNED: u16 = 8;
const SQL_DESC_UPDATABLE: u16 = 10;
const SQL_DESC_SEARCHABLE: u16 = 13;
const SQL_DESC_CASE_SENSITIVE: u16 = 12;
const SQL_DESC_AUTO_UNIQUE_VALUE: u16 = 11;
const SQL_DESC_NUM_PREC_RADIX: u16 = 32;
const SQL_DESC_FIXED_PREC_SCALE: u16 = 9;
const SQL_DESC_UNNAMED: u16 = 1012;
const SQL_DESC_NULLABLE: u16 = 1008;
const SQL_DESC_ALLOC_TYPE: u16 = 1099;
const SQL_DESC_ALLOC_AUTO: isize = 1;
const SQL_DESC_ALLOC_USER: isize = 2;
const SQL_DESC_ARRAY_SIZE: u16 = 20;
const SQL_DESC_ARRAY_STATUS_PTR: u16 = 21;
const SQL_DESC_BIND_OFFSET_PTR: u16 = 24;
const SQL_DESC_BIND_TYPE: u16 = 25;
const SQL_DESC_ROWS_PROCESSED_PTR: u16 = 26;
const SQL_DESC_DATA_PTR: u16 = 1010;
const SQL_DESC_INDICATOR_PTR: u16 = 1009;
const SQL_DESC_OCTET_LENGTH_PTR: u16 = 1014;
const SQL_DESC_PARAMETER_TYPE: u16 = 33;

// SQLGetFunctions selectors and answers (`um/sql.h`, `um/sqlext.h`).
const SQL_API_ALL_FUNCTIONS: u16 = 0;
const SQL_API_ODBC3_ALL_FUNCTIONS: u16 = 999;
const SQL_API_ODBC3_ALL_FUNCTIONS_SIZE: usize = 250;
const SQL_API_ALL_FUNCTIONS_SIZE: usize = 100;
const SQL_API_SQLFETCH: u16 = 13;
const SQL_API_SQLCANCEL: u16 = 5;
const SQL_API_SQLCANCELHANDLE: u16 = 1550;
const SQL_API_SQLSETCURSORNAME: u16 = 21;
const SQL_API_SQLGETCURSORNAME: u16 = 17;
const SQL_API_SQLGETFUNCTIONS: u16 = 44;
const SQL_API_SQLENDTRAN: u16 = 1005;
const SQL_API_SQLPROCEDURECOLUMNS: u16 = 66;
const SQL_API_SQLCOLUMNPRIVILEGES: u16 = 56;
const SQL_API_SQLTABLEPRIVILEGES: u16 = 70;
const SQL_API_SQLDRIVERS: u16 = 71;
const SQL_TRUE: u16 = 1;
const SQL_FALSE: u16 = 0;

/// The checked-in driver export surface, shared with client-simulator and
/// `scripts/test.ps1`: one symbol per line, with an optional `direct` token.
const EXPORTED_SYMBOLS: &str = include_str!("../exported-symbols.txt");

/// Parse the shared export list: the first whitespace-delimited token is the
/// symbol, blank and `#` lines are skipped, and the only allowed second token is
/// exactly `direct`.
fn parse_export_list(text: &str) -> Vec<&str> {
    let mut symbols = Vec::new();
    for (index, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut fields = line.split_whitespace();
        let symbol = fields.next().expect("an export line names a symbol");
        if let Some(token) = fields.next() {
            assert!(
                token == "direct" && fields.next().is_none(),
                "exported-symbols.txt line {} has an invalid token: {line}",
                index + 1
            );
        }
        symbols.push(symbol);
    }
    symbols
}

/// The names in `expected` that `actual` lacks, and the names in `actual` that
/// `expected` lacks. Comparison is set-based and names are unique.
fn compare_exports(expected: &[&str], actual: &[&str]) -> (Vec<String>, Vec<String>) {
    let missing = expected
        .iter()
        .filter(|name| !actual.contains(name))
        .map(|name| (*name).to_string())
        .collect();
    let unexpected = actual
        .iter()
        .filter(|name| !expected.contains(name))
        .map(|name| (*name).to_string())
        .collect();
    (missing, unexpected)
}

fn read_u16(bytes: &[u8], offset: usize) -> Result<u16, String> {
    let slice = bytes
        .get(offset..offset + 2)
        .ok_or_else(|| format!("PE file is truncated at offset {offset}"))?;
    Ok(u16::from_le_bytes([slice[0], slice[1]]))
}

fn read_u32(bytes: &[u8], offset: usize) -> Result<u32, String> {
    let slice = bytes
        .get(offset..offset + 4)
        .ok_or_else(|| format!("PE file is truncated at offset {offset}"))?;
    Ok(u32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

/// Enumerate the names in a PE image's export directory by reading the file
/// bytes. Handles both PE32 and PE32+; libloading alone cannot report extras.
fn pe_export_names(bytes: &[u8]) -> Result<Vec<String>, String> {
    if bytes.get(0..2) != Some(b"MZ") {
        return Err("missing MZ signature".to_string());
    }
    let pe_offset = read_u32(bytes, 0x3C)? as usize;
    if bytes.get(pe_offset..pe_offset + 4) != Some(b"PE\0\0") {
        return Err("missing PE signature".to_string());
    }

    let coff = pe_offset + 4;
    let number_of_sections = read_u16(bytes, coff + 2)? as usize;
    let optional_size = read_u16(bytes, coff + 16)? as usize;
    let optional = coff + 20;

    // The data directories sit after different-sized fixed optional headers in
    // PE32 and PE32+.
    let (directories, number_of_directories) = match read_u16(bytes, optional)? {
        0x10B => (96, 92),
        0x20B => (112, 108),
        magic => return Err(format!("unknown PE optional header magic 0x{magic:04X}")),
    };
    if read_u32(bytes, optional + number_of_directories)? == 0 {
        return Ok(Vec::new());
    }
    let export_rva = read_u32(bytes, optional + directories)? as usize;
    let export_size = read_u32(bytes, optional + directories + 4)? as usize;
    if export_rva == 0 || export_size == 0 {
        return Ok(Vec::new());
    }

    let sections = optional + optional_size;
    let mut section_ranges = Vec::with_capacity(number_of_sections);
    for index in 0..number_of_sections {
        let header = sections + index * 40;
        let virtual_address = read_u32(bytes, header + 12)? as usize;
        let raw_size = read_u32(bytes, header + 16)? as usize;
        let raw_pointer = read_u32(bytes, header + 20)? as usize;
        section_ranges.push((virtual_address, raw_size, raw_pointer));
    }
    let rva_to_offset = |rva: usize| -> Result<usize, String> {
        for &(virtual_address, raw_size, raw_pointer) in &section_ranges {
            if rva >= virtual_address && rva < virtual_address + raw_size {
                return Ok(raw_pointer + (rva - virtual_address));
            }
        }
        Err(format!("RVA 0x{rva:X} is not in any section"))
    };

    let export = rva_to_offset(export_rva)?;
    let number_of_names = read_u32(bytes, export + 24)? as usize;
    let address_of_names = rva_to_offset(read_u32(bytes, export + 32)? as usize)?;

    let mut names = Vec::with_capacity(number_of_names);
    for index in 0..number_of_names {
        let name_rva = read_u32(bytes, address_of_names + index * 4)? as usize;
        let name_offset = rva_to_offset(name_rva)?;
        let rest = bytes
            .get(name_offset..)
            .ok_or_else(|| format!("export name at offset {name_offset} is out of bounds"))?;
        let length = rest
            .iter()
            .position(|&byte| byte == 0)
            .ok_or_else(|| format!("export name at offset {name_offset} is unterminated"))?;
        let name = std::str::from_utf8(&rest[..length])
            .map_err(|error| format!("export name is not UTF-8: {error}"))?;
        names.push(name.to_string());
    }
    Ok(names)
}

/// Tests that set the process-global `FLEX_ODBC_CONFIG` take this lock so a
/// parallel run of this binary cannot point the driver at another test's
/// temporary configuration.
static CONFIG_ENV_LOCK: Mutex<()> = Mutex::new(());

/// The built `flex_odbc.dll` to load.
///
/// `FLEX_ODBC_DLL` overrides everything. Otherwise both profiles are searched
/// and the **most recently modified** candidate wins, so a plain
/// `cargo build -p flex-odbc` is tested instead of a stale `--release` build.
/// Loading the older of two existing DLLs silently tests the wrong binary; if
/// that is what the search settles on, it prints which file won so the cause is
/// visible rather than a confusing missing export.
fn dll_path() -> PathBuf {
    if let Some(path) = std::env::var_os("FLEX_ODBC_DLL") {
        return PathBuf::from(path);
    }

    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    let target_dir = std::env::var_os("CARGO_TARGET_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| manifest.join("../../target"));

    let mut candidates: Vec<PathBuf> = Vec::new();
    for profile in ["release", "debug"] {
        let candidate = target_dir.join(profile).join("flex_odbc.dll");
        if candidate.is_file() {
            candidates.push(candidate);
            continue;
        }

        // Some toolchains place final artifacts in the build-script output dir.
        let build_dir = target_dir.join(profile).join("build").join("flex-odbc");
        if let Ok(entries) = std::fs::read_dir(&build_dir) {
            for entry in entries.flatten() {
                let candidate = entry.path().join("out").join("flex_odbc.dll");
                if candidate.is_file() {
                    candidates.push(candidate);
                }
            }
        }
    }

    // Most recently written wins, so the tested binary matches the latest
    // build. `max_by_key` returns the last maximum on ties, and candidates are
    // pushed release-then-debug, so an exact tie selects the debug DLL; the
    // result is deterministic either way.
    let chosen = candidates
        .into_iter()
        .filter_map(|path| {
            let modified = std::fs::metadata(&path).ok()?.modified().ok()?;
            Some((path, modified))
        })
        .max_by_key(|(_, modified)| *modified)
        .map(|(path, _)| path);

    match chosen {
        Some(path) => {
            eprintln!("abi tests: loading {}", path.display());
            path
        }
        None => {
            panic!("flex_odbc.dll not found; run `cargo build -p flex-odbc` or set FLEX_ODBC_DLL")
        }
    }
}

fn mock_sidecar_path() -> PathBuf {
    let name = format!("flex-odbc-mock-sidecar{}", std::env::consts::EXE_SUFFIX);
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    let target_dir = std::env::var_os("CARGO_TARGET_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| manifest.join("../../target"));

    for profile in ["debug", "release"] {
        let candidate = target_dir.join(profile).join(&name);
        if candidate.is_file() {
            return candidate;
        }
    }

    target_dir.join("debug").join(name)
}

fn library() -> Library {
    let path = dll_path();
    // SAFETY: loading a DLL is inherently unsafe; the test asserts the expected
    // ABI below.
    unsafe { Library::new(&path) }
        .unwrap_or_else(|error| panic!("could not load {}: {error}", path.display()))
}

/// Read a `SQLUINTEGER`-width statement attribute through the real DLL.
fn get_stmt_uinteger(get: GetAttrFn, stmt: SqlHandle, attribute: i32) -> (SqlReturn, u32) {
    let mut value: u32 = 0;
    let mut length: i32 = 0;
    // SAFETY: the caller passes a live statement handle and the output buffer
    // is a SQLUINTEGER.
    let return_code = unsafe {
        get(
            stmt,
            attribute,
            std::ptr::addr_of_mut!(value).cast(),
            4,
            &mut length,
        )
    };
    (return_code, value)
}

/// Read a `SQLPOINTER`-width statement attribute through the real DLL.
fn get_stmt_pointer(get: GetAttrFn, stmt: SqlHandle, attribute: i32) -> (SqlReturn, SqlHandle) {
    let mut value: SqlHandle = std::ptr::null_mut();
    let mut length: i32 = 0;
    // SAFETY: the caller passes a live statement handle and the output buffer
    // is a SQLPOINTER.
    let return_code = unsafe {
        get(
            stmt,
            attribute,
            std::ptr::addr_of_mut!(value).cast(),
            std::mem::size_of::<SqlHandle>() as i32,
            &mut length,
        )
    };
    (return_code, value)
}

#[test]
fn exports_all_entrypoints() {
    let library = library();

    for name in parse_export_list(EXPORTED_SYMBOLS) {
        let mut terminated = name.as_bytes().to_vec();
        terminated.push(0);
        // SAFETY: the placeholder signature is never called; we only verify the
        // symbol exists in the export table.
        let symbol: Result<Symbol<'_, unsafe extern "system" fn()>, _> =
            unsafe { library.get(&terminated) };
        assert!(symbol.is_ok(), "missing export: {name}");
    }
}

#[test]
fn exports_match_the_checked_in_list() {
    let expected = parse_export_list(EXPORTED_SYMBOLS);
    let path = dll_path();
    let bytes = std::fs::read(&path)
        .unwrap_or_else(|error| panic!("could not read {}: {error}", path.display()));
    let actual: Vec<String> = pe_export_names(&bytes)
        .unwrap_or_else(|error| {
            panic!(
                "could not parse the PE exports of {}: {error}",
                path.display()
            )
        })
        .into_iter()
        .filter(|name| name.starts_with("SQL"))
        .collect();
    let actual: Vec<&str> = actual.iter().map(String::as_str).collect();

    let (missing, unexpected) = compare_exports(&expected, &actual);
    assert!(
        missing.is_empty(),
        "missing exports: {}",
        missing.join(", ")
    );
    assert!(
        unexpected.is_empty(),
        "unexpected exports: {}",
        unexpected.join(", ")
    );
    eprintln!("abi tests: {} driver exports match", expected.len());
}

#[test]
fn compare_exports_reports_both_directions() {
    let expected = ["SQLAllocHandle", "SQLFreeHandle"];

    let actual = ["SQLAllocHandle", "SQLFreeHandle", "SQLAccidental"];
    let (missing, unexpected) = compare_exports(&expected, &actual);
    assert!(missing.is_empty(), "unexpected missing: {missing:?}");
    assert_eq!(unexpected, ["SQLAccidental"]);

    let actual = ["SQLAllocHandle"];
    let (missing, unexpected) = compare_exports(&expected, &actual);
    assert_eq!(missing, ["SQLFreeHandle"]);
    assert!(unexpected.is_empty(), "unexpected extras: {unexpected:?}");
}

#[test]
fn export_list_is_well_formed() {
    let symbols = parse_export_list(EXPORTED_SYMBOLS);
    assert!(!symbols.is_empty(), "the export list is empty");
    let mut seen = std::collections::HashSet::new();
    for symbol in &symbols {
        assert!(
            symbol.starts_with("SQL"),
            "{symbol} is not a SQL-prefixed export"
        );
        assert!(seen.insert(*symbol), "{symbol} is listed more than once");
    }
}

#[test]
#[should_panic(expected = "invalid token")]
fn export_list_rejects_an_unknown_token() {
    let _ = parse_export_list("SQLFoo bogus\n");
}

#[test]
fn allocates_sets_env_attr_and_frees_through_the_dll() {
    let mock = mock_sidecar_path();
    assert!(
        mock.is_file(),
        "mock sidecar is not built at {}; run `cargo build -p flex-odbc-test-harness`",
        mock.display()
    );

    let temp = tempfile::tempdir().expect("tempdir");
    let config = temp.path().join("driver.properties");
    std::fs::write(
        &config,
        format!(
            "implementation.cmd=\"{}\"\nprotocol.type=protobuf\nipc.mode=pipe\n",
            mock.display()
        ),
    )
    .expect("write driver.properties");

    // SAFETY: the config-using tests are serialized by CONFIG_ENV_LOCK.
    let _env_lock = CONFIG_ENV_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let env_guard = EnvGuard::new();
    env_guard.set("FLEX_ODBC_CONFIG", &config);

    let library = library();

    // SAFETY: symbols resolved with the signatures the driver exports.
    let alloc: Symbol<'_, AllocHandleFn> =
        unsafe { library.get(b"SQLAllocHandle\0") }.expect("SQLAllocHandle");
    let free: Symbol<'_, FreeHandleFn> =
        unsafe { library.get(b"SQLFreeHandle\0") }.expect("SQLFreeHandle");
    let set_env_attr: Symbol<'_, SetEnvAttrFn> =
        unsafe { library.get(b"SQLSetEnvAttr\0") }.expect("SQLSetEnvAttr");
    let get_diag_rec: Symbol<'_, GetDiagRecFn> =
        unsafe { library.get(b"SQLGetDiagRec\0") }.expect("SQLGetDiagRec");
    let driver_connect: Symbol<'_, DriverConnectFn> =
        unsafe { library.get(b"SQLDriverConnect\0") }.expect("SQLDriverConnect");
    let exec_direct: Symbol<'_, ExecDirectFn> =
        unsafe { library.get(b"SQLExecDirect\0") }.expect("SQLExecDirect");
    let fetch: Symbol<'_, FetchFn> = unsafe { library.get(b"SQLFetch\0") }.expect("SQLFetch");
    let get_data: Symbol<'_, GetDataFn> =
        unsafe { library.get(b"SQLGetData\0") }.expect("SQLGetData");
    let free_stmt: Symbol<'_, FreeStmtFn> =
        unsafe { library.get(b"SQLFreeStmt\0") }.expect("SQLFreeStmt");
    let cancel: Symbol<'_, CancelFn> = unsafe { library.get(b"SQLCancel\0") }.expect("SQLCancel");
    let cancel_handle: Symbol<'_, CancelHandleFn> =
        unsafe { library.get(b"SQLCancelHandle\0") }.expect("SQLCancelHandle");

    let mut env: SqlHandle = std::ptr::null_mut();
    let mut dbc: SqlHandle = std::ptr::null_mut();
    let mut stmt: SqlHandle = std::ptr::null_mut();

    // SAFETY: the driver owns whatever it allocates and we free it below.
    unsafe {
        // Environment allocation spawns the sidecar and runs the handshake.
        assert_eq!(
            alloc(SQL_HANDLE_ENV, std::ptr::null_mut(), &mut env),
            SQL_SUCCESS
        );
        assert!(!env.is_null());

        // ValuePtr is the integer itself for SQL_ATTR_ODBC_VERSION.
        assert_eq!(
            set_env_attr(env, SQL_ATTR_ODBC_VERSION, 3usize as *mut c_void, 0),
            SQL_SUCCESS
        );
        assert_eq!(
            set_env_attr(env, SQL_ATTR_ODBC_VERSION, 99usize as *mut c_void, 0),
            SQL_ERROR
        );

        let mut state = [0u8; 6];
        let mut native_error: i32 = 0;
        let mut message = [0u8; 64];
        let mut length: i16 = 0;
        assert_eq!(
            get_diag_rec(
                SQL_HANDLE_ENV,
                env,
                1,
                state.as_mut_ptr(),
                &mut native_error,
                message.as_mut_ptr(),
                message.len() as i16,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(&state[..5], b"HY024");

        // Connection allocation goes through the sidecar.
        assert_eq!(alloc(SQL_HANDLE_DBC, env, &mut dbc), SQL_SUCCESS);
        assert!(!dbc.is_null());
        assert_ne!(env, dbc);

        // A statement cannot be allocated on a connection that is not open.
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut stmt), SQL_ERROR);
        assert!(stmt.is_null());
        assert_eq!(
            get_diag_rec(
                SQL_HANDLE_DBC,
                dbc,
                1,
                state.as_mut_ptr(),
                &mut native_error,
                message.as_mut_ptr(),
                message.len() as i16,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(&state[..5], b"08003");

        // Once the connection is open, statement allocation succeeds.
        let mut input = b"DSN=mock;\0".to_vec();
        let mut output = [0u8; 128];
        let mut output_length: i16 = 0;
        assert_eq!(
            driver_connect(
                dbc,
                std::ptr::null_mut(),
                input.as_mut_ptr(),
                -3,
                output.as_mut_ptr(),
                output.len() as i16,
                &mut output_length,
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut stmt), SQL_SUCCESS);
        assert!(!stmt.is_null());

        // Cancellation with nothing in flight succeeds without a frame. A
        // valid ENV handle is HY092; a null, bogus, or wrong-type handle is
        // invalid.
        assert_eq!(cancel(stmt), SQL_SUCCESS);
        assert_eq!(cancel_handle(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(cancel(std::ptr::null_mut()), SQL_INVALID_HANDLE);
        assert_eq!(cancel_handle(SQL_HANDLE_ENV, env), SQL_ERROR);
        assert_eq!(
            get_diag_rec(
                SQL_HANDLE_ENV,
                env,
                1,
                state.as_mut_ptr(),
                &mut native_error,
                message.as_mut_ptr(),
                message.len() as i16,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(&state[..5], b"HY092");
        assert_eq!(
            cancel_handle(SQL_HANDLE_ENV, std::ptr::null_mut()),
            SQL_INVALID_HANDLE
        );
        assert_eq!(
            cancel_handle(SQL_HANDLE_ENV, 0xDEAD_BEEF_usize as SqlHandle),
            SQL_INVALID_HANDLE
        );
        assert_eq!(cancel_handle(SQL_HANDLE_STMT, dbc), SQL_INVALID_HANDLE);
        assert_eq!(cancel_handle(SQL_HANDLE_DBC, stmt), SQL_INVALID_HANDLE);
        assert_eq!(cancel_handle(SQL_HANDLE_DESC, stmt), SQL_INVALID_HANDLE);

        // SQLFetch before any execution is a function-sequence error.
        assert_eq!(fetch(stmt), SQL_ERROR);
        assert_eq!(
            get_diag_rec(
                SQL_HANDLE_STMT,
                stmt,
                1,
                state.as_mut_ptr(),
                &mut native_error,
                message.as_mut_ptr(),
                message.len() as i16,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(&state[..5], b"HY010");

        // SQLExecDirect succeeds for a live statement, and a null handle is
        // rejected without touching the text buffer.
        let mut statement_text =
            b"select customer_id from customers order by customer_id\0".to_vec();
        assert_eq!(
            exec_direct(stmt, statement_text.as_mut_ptr(), -3),
            SQL_SUCCESS
        );

        // The mock returns six rows; fetch positions the cursor and SQLGetData
        // reads the first value.
        assert_eq!(fetch(stmt), SQL_SUCCESS);
        let mut value = [0u8; 64];
        let mut indicator: isize = 0;
        assert_eq!(
            get_data(
                stmt,
                1,
                SQL_C_CHAR,
                value.as_mut_ptr() as *mut c_void,
                value.len() as isize,
                &mut indicator,
            ),
            SQL_SUCCESS
        );
        assert_eq!(indicator, 1);
        assert_eq!(&value[..2], b"1\0");

        // Five more rows, then the seventh fetch reports the end.
        for _ in 0..5 {
            assert_eq!(fetch(stmt), SQL_SUCCESS);
        }
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(fetch(stmt), SQL_NO_DATA);

        assert_eq!(
            exec_direct(std::ptr::null_mut(), statement_text.as_mut_ptr(), -3),
            SQL_INVALID_HANDLE
        );

        // SQLFreeStmt accepts UNBIND and RESET_PARAMS (nothing is bound yet)
        // and rejects an unknown option with HY092.
        assert_eq!(free_stmt(stmt, 99), SQL_ERROR);
        assert_eq!(
            get_diag_rec(
                SQL_HANDLE_STMT,
                stmt,
                1,
                state.as_mut_ptr(),
                &mut native_error,
                message.as_mut_ptr(),
                message.len() as i16,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(&state[..5], b"HY092");
        assert_eq!(free_stmt(stmt, SQL_UNBIND), SQL_SUCCESS);
        assert_eq!(free_stmt(stmt, SQL_RESET_PARAMS), SQL_SUCCESS);

        // SQL_CLOSE discards the cursor; the next fetch is a sequence error.
        assert_eq!(free_stmt(stmt, SQL_CLOSE), SQL_SUCCESS);
        assert_eq!(fetch(stmt), SQL_ERROR);
        assert_eq!(
            get_diag_rec(
                SQL_HANDLE_STMT,
                stmt,
                1,
                state.as_mut_ptr(),
                &mut native_error,
                message.as_mut_ptr(),
                message.len() as i16,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(&state[..5], b"HY010");

        // Wrong type is rejected rather than crashing.
        assert_eq!(free(SQL_HANDLE_ENV, stmt), SQL_INVALID_HANDLE);

        // Children must be freed before their parents.
        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_ERROR);

        // SQL_DROP frees the handle; a second free is invalid.
        assert_eq!(free_stmt(stmt, SQL_DROP), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_STMT, stmt), SQL_INVALID_HANDLE);
        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }

    env_guard.remove("FLEX_ODBC_CONFIG");
}

/// `SQLCancelHandle(SQL_HANDLE_DBC)` during a hung connect.
///
/// The mock's `cancel-hang` mode advertises `supports_cancel`, holds the
/// connect frame without replying, and answers a matching cancel with
/// `success` before failing the held connect with `HY008`. An idle cancel is
/// `SQL_SUCCESS` and writes no frame.
#[test]
fn cancel_handle_interrupts_a_hung_connect_through_the_dll() {
    let mock = mock_sidecar_path();
    assert!(
        mock.is_file(),
        "mock sidecar is not built at {}; run `cargo build -p flex-odbc-test-harness`",
        mock.display()
    );

    let temp = tempfile::tempdir().expect("tempdir");
    let config = temp.path().join("driver.properties");
    std::fs::write(
        &config,
        format!(
            "implementation.cmd=\"{}\"\nprotocol.type=protobuf\nipc.mode=pipe\nipc.timeout.ms=5000\n",
            mock.display()
        ),
    )
    .expect("write driver.properties");
    let report = temp.path().join("report.log");

    // SAFETY: the config-using tests are serialized by CONFIG_ENV_LOCK.
    let _env_lock = CONFIG_ENV_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let env_guard = EnvGuard::new();
    env_guard.set("FLEX_ODBC_CONFIG", &config);
    env_guard.set("MOCK_SIDECAR_MODE", "cancel-hang");
    env_guard.set("MOCK_SIDECAR_REPORT", &report);

    let library = library();

    // SAFETY: symbols resolved with the signatures the driver exports.
    let alloc: Symbol<'_, AllocHandleFn> =
        unsafe { library.get(b"SQLAllocHandle\0") }.expect("SQLAllocHandle");
    let free: Symbol<'_, FreeHandleFn> =
        unsafe { library.get(b"SQLFreeHandle\0") }.expect("SQLFreeHandle");
    let set_env_attr: Symbol<'_, SetEnvAttrFn> =
        unsafe { library.get(b"SQLSetEnvAttr\0") }.expect("SQLSetEnvAttr");
    let get_diag_rec: Symbol<'_, GetDiagRecFn> =
        unsafe { library.get(b"SQLGetDiagRec\0") }.expect("SQLGetDiagRec");
    let driver_connect: Symbol<'_, DriverConnectFn> =
        unsafe { library.get(b"SQLDriverConnect\0") }.expect("SQLDriverConnect");
    let cancel_handle: Symbol<'_, CancelHandleFn> =
        unsafe { library.get(b"SQLCancelHandle\0") }.expect("SQLCancelHandle");

    // Count the cancel frames that reached the mock. `request_name` logs
    // `request cancel`, so a host that writes no frame leaves the count alone.
    let cancel_frames = || -> usize {
        std::fs::read_to_string(&report)
            .unwrap_or_default()
            .lines()
            .filter(|line| *line == "request cancel")
            .count()
    };
    let connect_seen = || -> bool {
        std::fs::read_to_string(&report)
            .unwrap_or_default()
            .lines()
            .any(|line| line == "request connect")
    };

    let mut env: SqlHandle = std::ptr::null_mut();
    let mut dbc: SqlHandle = std::ptr::null_mut();

    // SAFETY: the driver owns whatever it allocates and we free it below.
    unsafe {
        assert_eq!(
            alloc(SQL_HANDLE_ENV, std::ptr::null_mut(), &mut env),
            SQL_SUCCESS
        );
        assert_eq!(
            set_env_attr(env, SQL_ATTR_ODBC_VERSION, 3usize as *mut c_void, 0),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_DBC, env, &mut dbc), SQL_SUCCESS);

        // Before any connect starts, cancellation has nothing to target: it
        // succeeds and writes no frame.
        assert_eq!(cancel_handle(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(
            cancel_frames(),
            0,
            "an idle cancel must not write a CancelRequest"
        );

        let connect_fn: DriverConnectFn = *driver_connect;
        let dbc_value = dbc as usize;
        let connect_thread = std::thread::spawn(move || {
            let dbc = dbc_value as SqlHandle;
            let mut input = b"DSN=mock;\0".to_vec();
            let mut output = [0u8; 128];
            let mut output_length: i16 = 0;
            // SAFETY: the handle lives until this thread joins, and the outer
            // unsafe block covers the FFI call.
            connect_fn(
                dbc,
                std::ptr::null_mut(),
                input.as_mut_ptr(),
                -3,
                output.as_mut_ptr(),
                output.len() as i16,
                &mut output_length,
                0,
            )
        });

        // The host publishes its in-flight record before the frame reaches the
        // mock, so seeing `request connect` in the report proves the cancel
        // below targets a live request rather than racing the connect. Record
        // the observation instead of asserting here: the connect thread must be
        // joined before any panic can unwind past this point.
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        let mut saw_connect = false;
        while std::time::Instant::now() < deadline {
            if connect_seen() {
                saw_connect = true;
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }

        let cancel_code = cancel_handle(SQL_HANDLE_DBC, dbc);
        // Join unconditionally: a panic before this would leave the thread in
        // DLL code while `library` unloads.
        let connected = connect_thread.join().expect("connect thread");
        let state = diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc);
        let frames_after_cancel = cancel_frames();

        // After completion the connection is idle again: success, no frame.
        let idle_code = cancel_handle(SQL_HANDLE_DBC, dbc);
        let frames_after_idle = cancel_frames();

        // Free the handles before the assertions so a failure cannot leak them.
        let free_dbc = free(SQL_HANDLE_DBC, dbc);
        let free_env = free(SQL_HANDLE_ENV, env);

        assert!(
            saw_connect,
            "the sidecar never received the connect request"
        );
        assert_eq!(
            cancel_code, SQL_SUCCESS,
            "an acknowledged cancel must succeed"
        );
        assert_eq!(connected, SQL_ERROR, "a cancelled connect must fail");
        assert_eq!(&state, b"HY008", "the cancelled connect must report HY008");
        assert_eq!(
            frames_after_cancel, 1,
            "the cancel must write exactly one CancelRequest frame"
        );
        assert_eq!(
            idle_code, SQL_SUCCESS,
            "an idle cancel after completion must succeed"
        );
        assert_eq!(
            frames_after_idle, 1,
            "an idle cancel after completion must write no frame"
        );
        assert_eq!(free_dbc, SQL_SUCCESS);
        assert_eq!(free_env, SQL_SUCCESS);
    }
}

/// `SQLExecDirectW` through the real DLL: UTF-16 text, `SQLWCHAR`-counted
/// lengths, the shared validation order, the sidecar round trip, and statement
/// reuse.
#[test]
fn exec_direct_w_through_the_dll() {
    let mock = mock_sidecar_path();
    assert!(
        mock.is_file(),
        "mock sidecar is not built at {}; run `cargo build -p flex-odbc-test-harness`",
        mock.display()
    );

    let temp = tempfile::tempdir().expect("tempdir");
    let config = temp.path().join("driver.properties");
    std::fs::write(
        &config,
        format!(
            "implementation.cmd=\"{}\"\nprotocol.type=protobuf\nipc.mode=pipe\n",
            mock.display()
        ),
    )
    .expect("write driver.properties");
    let report = temp.path().join("report.log");

    // SAFETY: the config-using tests are serialized by CONFIG_ENV_LOCK.
    let _env_lock = CONFIG_ENV_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let env_guard = EnvGuard::new();
    env_guard.set("FLEX_ODBC_CONFIG", &config);
    env_guard.set("MOCK_SIDECAR_REPORT", &report);
    env_guard.set("MOCK_SIDECAR_SQLSTATE", "42S02");

    let library = library();

    // SAFETY: symbols resolved with the signatures the driver exports.
    let alloc: Symbol<'_, AllocHandleFn> =
        unsafe { library.get(b"SQLAllocHandle\0") }.expect("SQLAllocHandle");
    let free: Symbol<'_, FreeHandleFn> =
        unsafe { library.get(b"SQLFreeHandle\0") }.expect("SQLFreeHandle");
    let set_env_attr: Symbol<'_, SetEnvAttrFn> =
        unsafe { library.get(b"SQLSetEnvAttr\0") }.expect("SQLSetEnvAttr");
    let get_diag_rec: Symbol<'_, GetDiagRecFn> =
        unsafe { library.get(b"SQLGetDiagRec\0") }.expect("SQLGetDiagRec");
    let driver_connect: Symbol<'_, DriverConnectFn> =
        unsafe { library.get(b"SQLDriverConnect\0") }.expect("SQLDriverConnect");
    let disconnect: Symbol<'_, DisconnectFn> =
        unsafe { library.get(b"SQLDisconnect\0") }.expect("SQLDisconnect");
    let exec_direct_w: Symbol<'_, ExecDirectWFn> =
        unsafe { library.get(b"SQLExecDirectW\0") }.expect("SQLExecDirectW");
    let num_result_cols: Symbol<'_, NumResultColsFn> =
        unsafe { library.get(b"SQLNumResultCols\0") }.expect("SQLNumResultCols");
    let describe_col: Symbol<'_, DescribeColFn> =
        unsafe { library.get(b"SQLDescribeCol\0") }.expect("SQLDescribeCol");
    let fetch: Symbol<'_, FetchFn> = unsafe { library.get(b"SQLFetch\0") }.expect("SQLFetch");
    let get_data: Symbol<'_, GetDataFn> =
        unsafe { library.get(b"SQLGetData\0") }.expect("SQLGetData");

    // The mock logs one `request exec_direct` line per frame. The text is not
    // echoed, so the row effect is the behavioral oracle.
    let exec_direct_frames = || -> usize {
        std::fs::read_to_string(&report)
            .unwrap_or_default()
            .lines()
            .filter(|line| *line == "request exec_direct")
            .count()
    };

    let mut env: SqlHandle = std::ptr::null_mut();
    let mut dbc: SqlHandle = std::ptr::null_mut();
    let mut stmt: SqlHandle = std::ptr::null_mut();

    // SAFETY: the driver owns whatever it allocates and we free it below.
    unsafe {
        assert_eq!(
            alloc(SQL_HANDLE_ENV, std::ptr::null_mut(), &mut env),
            SQL_SUCCESS
        );
        assert_eq!(
            set_env_attr(env, SQL_ATTR_ODBC_VERSION, 3usize as *mut c_void, 0),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_DBC, env, &mut dbc), SQL_SUCCESS);

        let mut connect_text = b"DSN=mock;\0".to_vec();
        let mut connect_output = [0u8; 128];
        let mut connect_output_length: i16 = 0;
        assert_eq!(
            driver_connect(
                dbc,
                std::ptr::null_mut(),
                connect_text.as_mut_ptr(),
                -3,
                connect_output.as_mut_ptr(),
                connect_output.len() as i16,
                &mut connect_output_length,
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut stmt), SQL_SUCCESS);

        let mut count: i16 = -1;
        let mut value = [0u8; 64];
        let mut indicator: isize = 0;

        // 1. A UTF-16 modeled query with SQL_NTS executes, and the mock's
        // column metadata and six rows come back.
        let mut select = wide("select name from customers order by customer_id");
        let mut frames = exec_direct_frames();
        assert_eq!(exec_direct_w(stmt, select.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(exec_direct_frames(), frames + 1);
        assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 1);

        let mut name = [0u8; 32];
        let mut name_length: i16 = -1;
        let mut data_type: i16 = 0;
        let mut column_size: usize = 0;
        let mut decimal_digits: i16 = 0;
        let mut nullable: i16 = 0;
        assert_eq!(
            describe_col(
                stmt,
                1,
                name.as_mut_ptr(),
                name.len() as i16,
                &mut name_length,
                &mut data_type,
                &mut column_size,
                &mut decimal_digits,
                &mut nullable,
            ),
            SQL_SUCCESS
        );
        assert_eq!(name_length, 4);
        assert_eq!(&name[..4], b"name");

        assert_eq!(fetch(stmt), SQL_SUCCESS);
        assert_eq!(
            get_data(
                stmt,
                1,
                SQL_C_CHAR,
                value.as_mut_ptr() as *mut c_void,
                value.len() as isize,
                &mut indicator,
            ),
            SQL_SUCCESS
        );
        assert_eq!(indicator, 5);
        assert_eq!(&value[..6], b"Alice\0");
        for _ in 0..5 {
            assert_eq!(fetch(stmt), SQL_SUCCESS);
        }
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(fetch(stmt), SQL_NO_DATA);

        // 2. An explicit SQLWCHAR length selects the prefix and excludes the
        // trailing ` where 1 = 0` that would empty the result.
        let prefix = "select name from customers order by customer_id";
        let mut prefix_buffer = wide("select name from customers order by customer_id where 1 = 0");
        frames = exec_direct_frames();
        assert_eq!(
            exec_direct_w(
                stmt,
                prefix_buffer.as_mut_ptr(),
                prefix.encode_utf16().count() as i32,
            ),
            SQL_SUCCESS
        );
        assert_eq!(exec_direct_frames(), frames + 1);
        assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 1);
        assert_eq!(fetch(stmt), SQL_SUCCESS);
        assert_eq!(
            get_data(
                stmt,
                1,
                SQL_C_CHAR,
                value.as_mut_ptr() as *mut c_void,
                value.len() as isize,
                &mut indicator,
            ),
            SQL_SUCCESS
        );
        assert_eq!(&value[..6], b"Alice\0");

        // 3. SQL_NTS stops at the first NUL unit; the trailing units never
        // reach the sidecar.
        let mut nul_stop: Vec<u16> = "select name from customers order by customer_id"
            .encode_utf16()
            .collect();
        nul_stop.push(0);
        nul_stop.extend(" where 1 = 0".encode_utf16());
        assert_eq!(exec_direct_w(stmt, nul_stop.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 1);
        assert_eq!(fetch(stmt), SQL_SUCCESS);
        assert_eq!(
            get_data(
                stmt,
                1,
                SQL_C_CHAR,
                value.as_mut_ptr() as *mut c_void,
                value.len() as isize,
                &mut indicator,
            ),
            SQL_SUCCESS
        );
        assert_eq!(&value[..6], b"Alice\0");

        // 4. A trailing non-ASCII comment decodes without corrupting the query.
        let mut commented = wide("select name from customers order by customer_id -- café");
        assert_eq!(exec_direct_w(stmt, commented.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 1);
        assert_eq!(fetch(stmt), SQL_SUCCESS);
        assert_eq!(
            get_data(
                stmt,
                1,
                SQL_C_CHAR,
                value.as_mut_ptr() as *mut c_void,
                value.len() as isize,
                &mut indicator,
            ),
            SQL_SUCCESS
        );
        assert_eq!(&value[..6], b"Alice\0");

        // 5. An empty UTF-16 string with SQL_NTS is forwarded, not rejected.
        let mut empty = wide("");
        frames = exec_direct_frames();
        assert_eq!(exec_direct_w(stmt, empty.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(exec_direct_frames(), frames + 1);

        // 6. A null pointer is HY009 before the length check; -5 is not HY090.
        frames = exec_direct_frames();
        assert_eq!(exec_direct_w(stmt, std::ptr::null_mut(), -5), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY009"
        );
        assert_eq!(exec_direct_frames(), frames);

        // 7. A non-null text with TextLength 0 is HY090; no frame is sent.
        let mut one = wide("select 1");
        frames = exec_direct_frames();
        assert_eq!(exec_direct_w(stmt, one.as_mut_ptr(), 0), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY090"
        );
        assert_eq!(exec_direct_frames(), frames);

        // 8. A negative TextLength other than SQL_NTS is HY090.
        frames = exec_direct_frames();
        assert_eq!(exec_direct_w(stmt, one.as_mut_ptr(), -5), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY090"
        );
        assert_eq!(exec_direct_frames(), frames);

        // 9. A length above the host bound is HY090 without reading the buffer.
        let mut tiny = [b'a' as u16; 8];
        frames = exec_direct_frames();
        assert_eq!(exec_direct_w(stmt, tiny.as_mut_ptr(), 1_000_000), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY090"
        );
        assert_eq!(exec_direct_frames(), frames);

        // 10. A second execute replaces the open cursor (no 24000); a
        // non-query then reports 0 columns.
        assert_eq!(exec_direct_w(stmt, select.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(fetch(stmt), SQL_SUCCESS);
        assert_eq!(exec_direct_w(stmt, select.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(fetch(stmt), SQL_SUCCESS);
        assert_eq!(
            get_data(
                stmt,
                1,
                SQL_C_CHAR,
                value.as_mut_ptr() as *mut c_void,
                value.len() as isize,
                &mut indicator,
            ),
            SQL_SUCCESS
        );
        assert_eq!(&value[..6], b"Alice\0");

        let mut nocount = wide("set nocount on");
        assert_eq!(exec_direct_w(stmt, nocount.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 0);

        // 11. FAIL reaches the sidecar and its 42S02 maps through
        // handle_operation.
        let mut failing = wide("select 1 FAIL");
        frames = exec_direct_frames();
        assert_eq!(exec_direct_w(stmt, failing.as_mut_ptr(), -3), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"42S02"
        );
        assert_eq!(exec_direct_frames(), frames + 1);

        // 12. A null STMT, a freed STMT, and a statement after SQLDisconnect are
        // invalid handles with no diagnostic.
        assert_eq!(
            exec_direct_w(std::ptr::null_mut(), select.as_mut_ptr(), -3),
            SQL_INVALID_HANDLE
        );
        let mut freed_stmt: SqlHandle = std::ptr::null_mut();
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut freed_stmt), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_STMT, freed_stmt), SQL_SUCCESS);
        assert_eq!(
            exec_direct_w(freed_stmt, select.as_mut_ptr(), -3),
            SQL_INVALID_HANDLE
        );
        let mut disconnected_stmt: SqlHandle = std::ptr::null_mut();
        assert_eq!(
            alloc(SQL_HANDLE_STMT, dbc, &mut disconnected_stmt),
            SQL_SUCCESS
        );
        assert_eq!(disconnect(dbc), SQL_SUCCESS);
        assert_eq!(
            exec_direct_w(disconnected_stmt, select.as_mut_ptr(), -3),
            SQL_INVALID_HANDLE
        );

        // SQLDisconnect invalidated the live statement handles, so only the
        // connection and environment remain to free.
        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }

    env_guard.remove("MOCK_SIDECAR_SQLSTATE");
    env_guard.remove("MOCK_SIDECAR_REPORT");
    env_guard.remove("FLEX_ODBC_CONFIG");
}

/// `SQLDriverConnectW` through the real DLL: UTF-16 input and echo, WCHAR-counted
/// lengths, truncation, and the shared connect validation.
#[test]
fn driver_connect_w_through_the_dll() {
    let mock = mock_sidecar_path();
    assert!(
        mock.is_file(),
        "mock sidecar is not built at {}; run `cargo build -p flex-odbc-test-harness`",
        mock.display()
    );

    let temp = tempfile::tempdir().expect("tempdir");
    let config = temp.path().join("driver.properties");
    std::fs::write(
        &config,
        format!(
            "implementation.cmd=\"{}\"\nprotocol.type=protobuf\nipc.mode=pipe\n",
            mock.display()
        ),
    )
    .expect("write driver.properties");

    // SAFETY: the config-using tests are serialized by CONFIG_ENV_LOCK.
    let _env_lock = CONFIG_ENV_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let env_guard = EnvGuard::new();
    env_guard.set("FLEX_ODBC_CONFIG", &config);

    let library = library();

    // SAFETY: symbols resolved with the signatures the driver exports.
    let alloc: Symbol<'_, AllocHandleFn> =
        unsafe { library.get(b"SQLAllocHandle\0") }.expect("SQLAllocHandle");
    let free: Symbol<'_, FreeHandleFn> =
        unsafe { library.get(b"SQLFreeHandle\0") }.expect("SQLFreeHandle");
    let set_env_attr: Symbol<'_, SetEnvAttrFn> =
        unsafe { library.get(b"SQLSetEnvAttr\0") }.expect("SQLSetEnvAttr");
    let get_diag_rec: Symbol<'_, GetDiagRecFn> =
        unsafe { library.get(b"SQLGetDiagRec\0") }.expect("SQLGetDiagRec");
    let driver_connect_w: Symbol<'_, DriverConnectWFn> =
        unsafe { library.get(b"SQLDriverConnectW\0") }.expect("SQLDriverConnectW");
    let disconnect: Symbol<'_, DisconnectFn> =
        unsafe { library.get(b"SQLDisconnect\0") }.expect("SQLDisconnect");

    let mut env: SqlHandle = std::ptr::null_mut();
    let mut dbc: SqlHandle = std::ptr::null_mut();
    let mut freed_dbc: SqlHandle = std::ptr::null_mut();

    // SAFETY: the driver owns whatever it allocates and we free it below.
    unsafe {
        assert_eq!(
            alloc(SQL_HANDLE_ENV, std::ptr::null_mut(), &mut env),
            SQL_SUCCESS
        );
        assert_eq!(
            set_env_attr(env, SQL_ATTR_ODBC_VERSION, 3usize as *mut c_void, 0),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_DBC, env, &mut dbc), SQL_SUCCESS);

        // 1. UTF-16 DSN with SQL_NTS connects and echoes the request.
        let mut input = wide("DSN=mock;");
        let mut output = [0u16; 128];
        let mut output_length: i16 = -1;
        assert_eq!(
            driver_connect_w(
                dbc,
                std::ptr::null_mut(),
                input.as_mut_ptr(),
                -3,
                output.as_mut_ptr(),
                output.len() as i16,
                &mut output_length,
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(output_length, 9);
        assert_eq!(&output[..9], &input[..9]);
        assert_eq!(output[9], 0);
        assert_eq!(disconnect(dbc), SQL_SUCCESS);

        // 2. A non-ASCII value survives the UTF-16 -> UTF-8 -> UTF-16 boundary.
        let mut non_ascii = wide("DSN=café;");
        assert_eq!(
            driver_connect_w(
                dbc,
                std::ptr::null_mut(),
                non_ascii.as_mut_ptr(),
                -3,
                output.as_mut_ptr(),
                output.len() as i16,
                &mut output_length,
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(output_length, 9);
        assert_eq!(&output[..9], &non_ascii[..9]);
        assert_eq!(disconnect(dbc), SQL_SUCCESS);

        // 3. An explicit length of 9 selects a prefix and ignores trailing junk.
        let mut with_junk = wide("DSN=mock;JUNK");
        assert_eq!(
            driver_connect_w(
                dbc,
                std::ptr::null_mut(),
                with_junk.as_mut_ptr(),
                9,
                output.as_mut_ptr(),
                output.len() as i16,
                &mut output_length,
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(output_length, 9);
        assert_eq!(&output[..9], &with_junk[..9]);
        assert_eq!(disconnect(dbc), SQL_SUCCESS);

        // 4. A 5-unit buffer copies 4 units + NUL and posts 01004.
        let mut small = [0xFFFFu16; 5];
        assert_eq!(
            driver_connect_w(
                dbc,
                std::ptr::null_mut(),
                input.as_mut_ptr(),
                -3,
                small.as_mut_ptr(),
                small.len() as i16,
                &mut output_length,
                0,
            ),
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(output_length, 9);
        assert_eq!(
            small,
            [b'D' as u16, b'S' as u16, b'N' as u16, b'=' as u16, 0]
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            *b"01004"
        );
        assert_eq!(disconnect(dbc), SQL_SUCCESS);

        // 5. A null output pointer still reports the full unit count.
        assert_eq!(
            driver_connect_w(
                dbc,
                std::ptr::null_mut(),
                input.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                output.len() as i16,
                &mut output_length,
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(output_length, 9);
        assert_eq!(disconnect(dbc), SQL_SUCCESS);

        // 6. A negative input length other than SQL_NTS is HY090.
        assert_eq!(
            driver_connect_w(
                dbc,
                std::ptr::null_mut(),
                input.as_mut_ptr(),
                -5,
                output.as_mut_ptr(),
                output.len() as i16,
                &mut output_length,
                0,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            *b"HY090"
        );

        // 7. A negative output length is SQL_ERROR with no diagnostic. The
        // connection still opens, so the next call is 08002.
        let mut state = [0u8; 6];
        let mut native_error: i32 = 0;
        let mut message = [0u8; 64];
        let mut length: i16 = 0;
        assert_eq!(
            driver_connect_w(
                dbc,
                std::ptr::null_mut(),
                input.as_mut_ptr(),
                -3,
                output.as_mut_ptr(),
                -1,
                &mut output_length,
                0,
            ),
            SQL_ERROR
        );
        assert_eq!(
            get_diag_rec(
                SQL_HANDLE_DBC,
                dbc,
                1,
                state.as_mut_ptr(),
                &mut native_error,
                message.as_mut_ptr(),
                message.len() as i16,
                &mut length,
            ),
            SQL_NO_DATA
        );

        // 8. Reconnecting the open DBC is 08002.
        assert_eq!(
            driver_connect_w(
                dbc,
                std::ptr::null_mut(),
                input.as_mut_ptr(),
                -3,
                output.as_mut_ptr(),
                output.len() as i16,
                &mut output_length,
                0,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            *b"08002"
        );
        assert_eq!(disconnect(dbc), SQL_SUCCESS);

        // 9. An empty UTF-16 string is 08001.
        let mut empty = wide("");
        assert_eq!(
            driver_connect_w(
                dbc,
                std::ptr::null_mut(),
                empty.as_mut_ptr(),
                -3,
                output.as_mut_ptr(),
                output.len() as i16,
                &mut output_length,
                0,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            *b"08001"
        );

        // 10. A null DBC and a stale/freed DBC are invalid handles.
        assert_eq!(
            driver_connect_w(
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                input.as_mut_ptr(),
                -3,
                output.as_mut_ptr(),
                output.len() as i16,
                &mut output_length,
                0,
            ),
            SQL_INVALID_HANDLE
        );
        assert_eq!(alloc(SQL_HANDLE_DBC, env, &mut freed_dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_DBC, freed_dbc), SQL_SUCCESS);
        assert_eq!(
            driver_connect_w(
                freed_dbc,
                std::ptr::null_mut(),
                input.as_mut_ptr(),
                -3,
                output.as_mut_ptr(),
                output.len() as i16,
                &mut output_length,
                0,
            ),
            SQL_INVALID_HANDLE
        );

        // 11. BufferLength 0 writes no text and still reports the length.
        let mut untouched = [0xFFFFu16; 8];
        assert_eq!(
            driver_connect_w(
                dbc,
                std::ptr::null_mut(),
                input.as_mut_ptr(),
                -3,
                untouched.as_mut_ptr(),
                0,
                &mut output_length,
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(output_length, 9);
        assert_eq!(untouched, [0xFFFFu16; 8]);

        assert_eq!(disconnect(dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }

    env_guard.remove("FLEX_ODBC_CONFIG");
}

/// `SQLConnectW` through the real DLL: UTF-16 `ServerName`/`UserName`/
/// `Authentication`, `SQLWCHAR`-counted lengths, connection-string quoting, and
/// the shared connect validation. The built request string is asserted through
/// the mock's report file.
#[test]
fn connect_w_through_the_dll() {
    let mock = mock_sidecar_path();
    assert!(
        mock.is_file(),
        "mock sidecar is not built at {}; run `cargo build -p flex-odbc-test-harness`",
        mock.display()
    );

    let temp = tempfile::tempdir().expect("tempdir");
    let config = temp.path().join("driver.properties");
    std::fs::write(
        &config,
        format!(
            "implementation.cmd=\"{}\"\nprotocol.type=protobuf\nipc.mode=pipe\n",
            mock.display()
        ),
    )
    .expect("write driver.properties");
    let report = temp.path().join("report.log");

    // SAFETY: the config-using tests are serialized by CONFIG_ENV_LOCK.
    let _env_lock = CONFIG_ENV_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let env_guard = EnvGuard::new();
    env_guard.set("FLEX_ODBC_CONFIG", &config);
    env_guard.set("MOCK_SIDECAR_REPORT", &report);

    let library = library();

    // SAFETY: symbols resolved with the signatures the driver exports.
    let alloc: Symbol<'_, AllocHandleFn> =
        unsafe { library.get(b"SQLAllocHandle\0") }.expect("SQLAllocHandle");
    let free: Symbol<'_, FreeHandleFn> =
        unsafe { library.get(b"SQLFreeHandle\0") }.expect("SQLFreeHandle");
    let set_env_attr: Symbol<'_, SetEnvAttrFn> =
        unsafe { library.get(b"SQLSetEnvAttr\0") }.expect("SQLSetEnvAttr");
    let get_diag_rec: Symbol<'_, GetDiagRecFn> =
        unsafe { library.get(b"SQLGetDiagRec\0") }.expect("SQLGetDiagRec");
    let connect_w: Symbol<'_, ConnectWFn> =
        unsafe { library.get(b"SQLConnectW\0") }.expect("SQLConnectW");
    let disconnect: Symbol<'_, DisconnectFn> =
        unsafe { library.get(b"SQLDisconnect\0") }.expect("SQLDisconnect");

    // The mock appends one line per `connect`; the last line is the request
    // string it received.
    let last_report_line = || -> String {
        std::fs::read_to_string(&report)
            .expect("read mock report")
            .lines()
            .last()
            .unwrap_or_default()
            .to_owned()
    };

    let mut env: SqlHandle = std::ptr::null_mut();
    let mut dbc: SqlHandle = std::ptr::null_mut();
    let mut freed_dbc: SqlHandle = std::ptr::null_mut();

    // SAFETY: the driver owns whatever it allocates and we free it below.
    unsafe {
        assert_eq!(
            alloc(SQL_HANDLE_ENV, std::ptr::null_mut(), &mut env),
            SQL_SUCCESS
        );
        assert_eq!(
            set_env_attr(env, SQL_ATTR_ODBC_VERSION, 3usize as *mut c_void, 0),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_DBC, env, &mut dbc), SQL_SUCCESS);

        // 1. UTF-16 DSN with SQL_NTS and null credentials.
        let mut server = wide("mock");
        assert_eq!(
            connect_w(
                dbc,
                server.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(last_report_line(), "DSN=mock;");
        assert_eq!(disconnect(dbc), SQL_SUCCESS);

        // 2. An explicit length counts SQLWCHAR units, not bytes.
        assert_eq!(
            connect_w(
                dbc,
                server.as_mut_ptr(),
                4,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0
            ),
            SQL_SUCCESS
        );
        assert_eq!(last_report_line(), "DSN=mock;");
        assert_eq!(disconnect(dbc), SQL_SUCCESS);

        // 3. Credentials become UID=/PWD=.
        let mut user = wide("user");
        let mut auth = wide("secret");
        assert_eq!(
            connect_w(
                dbc,
                server.as_mut_ptr(),
                -3,
                user.as_mut_ptr(),
                -3,
                auth.as_mut_ptr(),
                -3,
            ),
            SQL_SUCCESS
        );
        assert_eq!(last_report_line(), "DSN=mock;UID=user;PWD=secret;");
        assert_eq!(disconnect(dbc), SQL_SUCCESS);

        // 4. A non-ASCII value survives UTF-16 -> UTF-8.
        let mut non_ascii = wide("café");
        assert_eq!(
            connect_w(
                dbc,
                non_ascii.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(last_report_line(), "DSN=café;");
        assert_eq!(disconnect(dbc), SQL_SUCCESS);

        // 5. A surrogate pair is two units; explicit length 2 keeps it intact.
        let mut emoji = wide("😀");
        assert_eq!(
            connect_w(
                dbc,
                emoji.as_mut_ptr(),
                2,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0
            ),
            SQL_SUCCESS
        );
        assert_eq!(last_report_line(), "DSN=😀;");
        assert_eq!(disconnect(dbc), SQL_SUCCESS);

        // 6. Special characters are braced and `}` is doubled.
        let mut special = wide("a;b}");
        assert_eq!(
            connect_w(
                dbc,
                special.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(last_report_line(), "DSN={a;b}}};");
        assert_eq!(disconnect(dbc), SQL_SUCCESS);

        // 7. A null ServerName reads as empty; the null check precedes the
        // length check, so -5 is IM002 rather than HY090.
        assert_eq!(
            connect_w(
                dbc,
                std::ptr::null_mut(),
                -5,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            *b"IM002"
        );

        // 8. An empty ServerName is IM002.
        let mut empty = wide("");
        assert_eq!(
            connect_w(
                dbc,
                empty.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            *b"IM002"
        );

        // 9. A whitespace-only ServerName trims to empty and is IM002.
        let mut whitespace = wide("  ");
        assert_eq!(
            connect_w(
                dbc,
                whitespace.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            *b"IM002"
        );

        // 10. A negative NameLength1 other than SQL_NTS is HY090.
        assert_eq!(
            connect_w(
                dbc,
                server.as_mut_ptr(),
                -5,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            *b"HY090"
        );

        // 11. The ordered reads report a bad user length even with a valid
        // server.
        assert_eq!(
            connect_w(
                dbc,
                server.as_mut_ptr(),
                -3,
                user.as_mut_ptr(),
                -5,
                std::ptr::null_mut(),
                0
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            *b"HY090"
        );

        // 12. A second connect on the open DBC is 08002; an empty ServerName
        // while it is still open is IM002, checked before connect.
        assert_eq!(
            connect_w(
                dbc,
                server.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0
            ),
            SQL_SUCCESS
        );
        assert_eq!(last_report_line(), "DSN=mock;");
        assert_eq!(
            connect_w(
                dbc,
                server.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            *b"08002"
        );
        assert_eq!(
            connect_w(
                dbc,
                empty.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            *b"IM002"
        );
        assert_eq!(disconnect(dbc), SQL_SUCCESS);

        // 13. A null DBC and a stale/freed DBC are invalid handles.
        assert_eq!(
            connect_w(
                std::ptr::null_mut(),
                server.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_INVALID_HANDLE
        );
        assert_eq!(alloc(SQL_HANDLE_DBC, env, &mut freed_dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_DBC, freed_dbc), SQL_SUCCESS);
        assert_eq!(
            connect_w(
                freed_dbc,
                server.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_INVALID_HANDLE
        );

        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }

    env_guard.remove("MOCK_SIDECAR_REPORT");
    env_guard.remove("FLEX_ODBC_CONFIG");
}

#[test]
fn num_result_cols_through_the_dll() {
    let mock = mock_sidecar_path();
    assert!(
        mock.is_file(),
        "mock sidecar is not built at {}; run `cargo build -p flex-odbc-test-harness`",
        mock.display()
    );

    let temp = tempfile::tempdir().expect("tempdir");
    let config = temp.path().join("driver.properties");
    std::fs::write(
        &config,
        format!(
            "implementation.cmd=\"{}\"\nprotocol.type=protobuf\nipc.mode=pipe\n",
            mock.display()
        ),
    )
    .expect("write driver.properties");

    // SAFETY: the config-using tests are serialized by CONFIG_ENV_LOCK.
    let _env_lock = CONFIG_ENV_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let env_guard = EnvGuard::new();
    env_guard.set("FLEX_ODBC_CONFIG", &config);

    let library = library();

    // SAFETY: symbols resolved with the signatures the driver exports.
    let alloc: Symbol<'_, AllocHandleFn> =
        unsafe { library.get(b"SQLAllocHandle\0") }.expect("SQLAllocHandle");
    let free: Symbol<'_, FreeHandleFn> =
        unsafe { library.get(b"SQLFreeHandle\0") }.expect("SQLFreeHandle");
    let set_env_attr: Symbol<'_, SetEnvAttrFn> =
        unsafe { library.get(b"SQLSetEnvAttr\0") }.expect("SQLSetEnvAttr");
    let get_diag_rec: Symbol<'_, GetDiagRecFn> =
        unsafe { library.get(b"SQLGetDiagRec\0") }.expect("SQLGetDiagRec");
    let driver_connect: Symbol<'_, DriverConnectFn> =
        unsafe { library.get(b"SQLDriverConnect\0") }.expect("SQLDriverConnect");
    let exec_direct: Symbol<'_, ExecDirectFn> =
        unsafe { library.get(b"SQLExecDirect\0") }.expect("SQLExecDirect");
    let num_result_cols: Symbol<'_, NumResultColsFn> =
        unsafe { library.get(b"SQLNumResultCols\0") }.expect("SQLNumResultCols");

    let mut env: SqlHandle = std::ptr::null_mut();
    let mut dbc: SqlHandle = std::ptr::null_mut();
    let mut stmt: SqlHandle = std::ptr::null_mut();
    let mut count: i16 = -1;

    // SAFETY: the driver owns whatever it allocates and we free it below.
    unsafe {
        assert_eq!(
            alloc(SQL_HANDLE_ENV, std::ptr::null_mut(), &mut env),
            SQL_SUCCESS
        );
        assert_eq!(
            set_env_attr(env, SQL_ATTR_ODBC_VERSION, 3usize as *mut c_void, 0),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_DBC, env, &mut dbc), SQL_SUCCESS);

        let mut input = b"DSN=mock;\0".to_vec();
        let mut output = [0u8; 128];
        let mut output_length: i16 = 0;
        assert_eq!(
            driver_connect(
                dbc,
                std::ptr::null_mut(),
                input.as_mut_ptr(),
                -3,
                output.as_mut_ptr(),
                output.len() as i16,
                &mut output_length,
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut stmt), SQL_SUCCESS);

        // Before any execution the call is a function-sequence error.
        assert_eq!(num_result_cols(stmt, &mut count), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY010"
        );

        // The two-column select reports 2 through the DLL.
        let mut text = b"select customer_id, name from customers order by customer_id\0".to_vec();
        assert_eq!(exec_direct(stmt, text.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 2);

        // A successful non-query reports 0.
        let mut non_query = b"set nocount on\0".to_vec();
        assert_eq!(exec_direct(stmt, non_query.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 0);

        assert_eq!(free(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }

    env_guard.remove("FLEX_ODBC_CONFIG");
}

#[test]
fn row_count_through_the_dll() {
    let mock = mock_sidecar_path();
    assert!(
        mock.is_file(),
        "mock sidecar is not built at {}; run `cargo build -p flex-odbc-test-harness`",
        mock.display()
    );

    let temp = tempfile::tempdir().expect("tempdir");
    let config = temp.path().join("driver.properties");
    std::fs::write(
        &config,
        format!(
            "implementation.cmd=\"{}\"\nprotocol.type=protobuf\nipc.mode=pipe\n",
            mock.display()
        ),
    )
    .expect("write driver.properties");

    // SAFETY: the config-using tests are serialized by CONFIG_ENV_LOCK.
    let _env_lock = CONFIG_ENV_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let env_guard = EnvGuard::new();
    env_guard.set("FLEX_ODBC_CONFIG", &config);

    let library = library();

    // SAFETY: symbols resolved with the signatures the driver exports.
    let alloc: Symbol<'_, AllocHandleFn> =
        unsafe { library.get(b"SQLAllocHandle\0") }.expect("SQLAllocHandle");
    let free: Symbol<'_, FreeHandleFn> =
        unsafe { library.get(b"SQLFreeHandle\0") }.expect("SQLFreeHandle");
    let set_env_attr: Symbol<'_, SetEnvAttrFn> =
        unsafe { library.get(b"SQLSetEnvAttr\0") }.expect("SQLSetEnvAttr");
    let get_diag_rec: Symbol<'_, GetDiagRecFn> =
        unsafe { library.get(b"SQLGetDiagRec\0") }.expect("SQLGetDiagRec");
    let driver_connect: Symbol<'_, DriverConnectFn> =
        unsafe { library.get(b"SQLDriverConnect\0") }.expect("SQLDriverConnect");
    let disconnect: Symbol<'_, DisconnectFn> =
        unsafe { library.get(b"SQLDisconnect\0") }.expect("SQLDisconnect");
    let exec_direct: Symbol<'_, ExecDirectFn> =
        unsafe { library.get(b"SQLExecDirect\0") }.expect("SQLExecDirect");
    let fetch: Symbol<'_, FetchFn> = unsafe { library.get(b"SQLFetch\0") }.expect("SQLFetch");
    let close_cursor: Symbol<'_, CloseCursorFn> =
        unsafe { library.get(b"SQLCloseCursor\0") }.expect("SQLCloseCursor");
    let row_count: Symbol<'_, RowCountFn> =
        unsafe { library.get(b"SQLRowCount\0") }.expect("SQLRowCount");

    let mut env: SqlHandle = std::ptr::null_mut();
    let mut dbc: SqlHandle = std::ptr::null_mut();
    let mut stmt: SqlHandle = std::ptr::null_mut();
    let mut count: isize = 0;

    // SAFETY: the driver owns whatever it allocates and we free it below.
    unsafe {
        assert_eq!(
            alloc(SQL_HANDLE_ENV, std::ptr::null_mut(), &mut env),
            SQL_SUCCESS
        );
        assert_eq!(
            set_env_attr(env, SQL_ATTR_ODBC_VERSION, 3usize as *mut c_void, 0),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_DBC, env, &mut dbc), SQL_SUCCESS);

        let mut input = b"DSN=mock;\0".to_vec();
        let mut output = [0u8; 128];
        let mut output_length: i16 = 0;
        assert_eq!(
            driver_connect(
                dbc,
                std::ptr::null_mut(),
                input.as_mut_ptr(),
                -3,
                output.as_mut_ptr(),
                output.len() as i16,
                &mut output_length,
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut stmt), SQL_SUCCESS);

        // Before any execution the call is a function-sequence error.
        assert_eq!(row_count(stmt, &mut count), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY010"
        );

        // A non-empty SELECT reports -1; fetching to the end does not change
        // the count cached at execute time.
        let mut text = b"select customer_id from customers order by customer_id\0".to_vec();
        assert_eq!(exec_direct(stmt, text.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(row_count(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, -1);
        loop {
            match fetch(stmt) {
                SQL_SUCCESS => {}
                SQL_NO_DATA => break,
                other => panic!("SQLFetch returned {other}"),
            }
        }
        assert_eq!(row_count(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, -1);

        // A zero-row SELECT reports 0; a successful non-query reports -1.
        let mut empty = b"select customer_id from customers where 1 = 0\0".to_vec();
        assert_eq!(exec_direct(stmt, empty.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(row_count(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 0);

        let mut non_query = b"set nocount on\0".to_vec();
        assert_eq!(exec_direct(stmt, non_query.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(row_count(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, -1);

        // A null output pointer is not dereferenced.
        let mut text = b"select customer_id from customers order by customer_id\0".to_vec();
        assert_eq!(exec_direct(stmt, text.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(row_count(stmt, std::ptr::null_mut()), SQL_SUCCESS);

        // Closing the cursor resets the statement to unexecuted.
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        assert_eq!(row_count(stmt, &mut count), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY010"
        );

        // SQLDisconnect invalidates live statement handles.
        assert_eq!(disconnect(dbc), SQL_SUCCESS);
        assert_eq!(row_count(stmt, &mut count), SQL_INVALID_HANDLE);

        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }

    env_guard.remove("FLEX_ODBC_CONFIG");
}

#[test]
fn end_tran_through_the_dll() {
    let _env_lock = CONFIG_ENV_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let env_guard = EnvGuard::new();

    let library = library();

    // SAFETY: symbols resolved with the signatures the driver exports.
    let alloc: Symbol<'_, AllocHandleFn> =
        unsafe { library.get(b"SQLAllocHandle\0") }.expect("SQLAllocHandle");
    let free: Symbol<'_, FreeHandleFn> =
        unsafe { library.get(b"SQLFreeHandle\0") }.expect("SQLFreeHandle");
    let set_env_attr: Symbol<'_, SetEnvAttrFn> =
        unsafe { library.get(b"SQLSetEnvAttr\0") }.expect("SQLSetEnvAttr");
    let get_diag_rec: Symbol<'_, GetDiagRecFn> =
        unsafe { library.get(b"SQLGetDiagRec\0") }.expect("SQLGetDiagRec");
    let driver_connect: Symbol<'_, DriverConnectFn> =
        unsafe { library.get(b"SQLDriverConnect\0") }.expect("SQLDriverConnect");
    let disconnect: Symbol<'_, DisconnectFn> =
        unsafe { library.get(b"SQLDisconnect\0") }.expect("SQLDisconnect");
    let prepare: Symbol<'_, PrepareFn> =
        unsafe { library.get(b"SQLPrepare\0") }.expect("SQLPrepare");
    let exec_direct: Symbol<'_, ExecDirectFn> =
        unsafe { library.get(b"SQLExecDirect\0") }.expect("SQLExecDirect");
    let execute: Symbol<'_, ExecuteFn> =
        unsafe { library.get(b"SQLExecute\0") }.expect("SQLExecute");
    let fetch: Symbol<'_, FetchFn> = unsafe { library.get(b"SQLFetch\0") }.expect("SQLFetch");
    let get_data: Symbol<'_, GetDataFn> =
        unsafe { library.get(b"SQLGetData\0") }.expect("SQLGetData");
    let num_result_cols: Symbol<'_, NumResultColsFn> =
        unsafe { library.get(b"SQLNumResultCols\0") }.expect("SQLNumResultCols");
    let row_count: Symbol<'_, RowCountFn> =
        unsafe { library.get(b"SQLRowCount\0") }.expect("SQLRowCount");
    let close_cursor: Symbol<'_, CloseCursorFn> =
        unsafe { library.get(b"SQLCloseCursor\0") }.expect("SQLCloseCursor");
    let set_connect_attr: Symbol<'_, SetAttrFn> =
        unsafe { library.get(b"SQLSetConnectAttr\0") }.expect("SQLSetConnectAttr");
    let get_functions: Symbol<'_, GetFunctionsFn> =
        unsafe { library.get(b"SQLGetFunctions\0") }.expect("SQLGetFunctions");
    let end_tran: Symbol<'_, EndTranFn> =
        unsafe { library.get(b"SQLEndTran\0") }.expect("SQLEndTran");

    // --- 1. Export surface: no SQLTransact, only SQLEndTran ---
    let transact: Result<Symbol<'_, unsafe extern "system" fn()>, _> =
        unsafe { library.get(b"SQLTransact\0") };
    assert!(transact.is_err(), "SQLTransact must not be exported");

    // --- 2. A config-failed environment is host-local and succeeds ---
    let failed_temp = tempfile::tempdir().expect("tempdir");
    let failed_config = unusable_config(failed_temp.path());
    env_guard.set("FLEX_ODBC_CONFIG", &failed_config);
    // SAFETY: live handles from the driver; the config-failed environment has
    // no sidecar.
    unsafe {
        let (env, dbc) = config_failed_handles(*alloc, *set_env_attr);
        assert_eq!(end_tran(SQL_HANDLE_ENV, env, SQL_COMMIT), SQL_SUCCESS);
        assert_eq!(end_tran(SQL_HANDLE_DBC, dbc, SQL_COMMIT), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            *b"08003"
        );
        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }

    // The remaining steps use the mock sidecar.
    let mock = mock_sidecar_path();
    assert!(
        mock.is_file(),
        "mock sidecar is not built at {}; run `cargo build -p flex-odbc-test-harness`",
        mock.display()
    );
    let temp = tempfile::tempdir().expect("tempdir");
    let config = temp.path().join("driver.properties");
    std::fs::write(
        &config,
        format!(
            "implementation.cmd=\"{}\"\nprotocol.type=protobuf\nipc.mode=pipe\n",
            mock.display()
        ),
    )
    .expect("write driver.properties");
    env_guard.set("FLEX_ODBC_CONFIG", &config);

    let mut env: SqlHandle = std::ptr::null_mut();
    let mut env_empty: SqlHandle = std::ptr::null_mut();
    let mut dbc_a: SqlHandle = std::ptr::null_mut();
    let mut dbc_b: SqlHandle = std::ptr::null_mut();
    let mut stmt: SqlHandle = std::ptr::null_mut();

    // SAFETY: the driver owns whatever it allocates and we free it below.
    unsafe {
        assert_eq!(
            alloc(SQL_HANDLE_ENV, std::ptr::null_mut(), &mut env),
            SQL_SUCCESS
        );
        assert_eq!(
            set_env_attr(env, SQL_ATTR_ODBC_VERSION, 3usize as *mut c_void, 0),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_DBC, env, &mut dbc_a), SQL_SUCCESS);
        assert_eq!(alloc(SQL_HANDLE_DBC, env, &mut dbc_b), SQL_SUCCESS);

        // --- 3. Unconnected DBC, then connected commit/rollback no-ops ---
        assert_eq!(end_tran(SQL_HANDLE_DBC, dbc_a, SQL_COMMIT), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc_a),
            *b"08003"
        );
        assert_eq!(end_tran(SQL_HANDLE_DBC, dbc_a, SQL_ROLLBACK), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc_a),
            *b"08003"
        );

        let mut input = b"DSN=mock;\0".to_vec();
        let mut output = [0u8; 128];
        let mut output_length: i16 = 0;
        assert_eq!(
            driver_connect(
                dbc_b,
                std::ptr::null_mut(),
                input.as_mut_ptr(),
                -3,
                output.as_mut_ptr(),
                output.len() as i16,
                &mut output_length,
                0,
            ),
            SQL_SUCCESS
        );
        for _ in 0..2 {
            assert_eq!(end_tran(SQL_HANDLE_DBC, dbc_b, SQL_COMMIT), SQL_SUCCESS);
            assert_eq!(end_tran(SQL_HANDLE_DBC, dbc_b, SQL_ROLLBACK), SQL_SUCCESS);
        }

        // --- 5. ENV scope over one connected and one unconnected DBC ---
        assert_eq!(end_tran(SQL_HANDLE_ENV, env, SQL_COMMIT), SQL_SUCCESS);
        assert_eq!(end_tran(SQL_HANDLE_ENV, env, SQL_ROLLBACK), SQL_SUCCESS);

        // Two connected DBCs.
        assert_eq!(
            driver_connect(
                dbc_a,
                std::ptr::null_mut(),
                input.as_mut_ptr(),
                -3,
                output.as_mut_ptr(),
                output.len() as i16,
                &mut output_length,
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(end_tran(SQL_HANDLE_ENV, env, SQL_COMMIT), SQL_SUCCESS);

        // --- 4. A disconnected DBC is 08003; ENV scope still succeeds ---
        assert_eq!(disconnect(dbc_a), SQL_SUCCESS);
        assert_eq!(end_tran(SQL_HANDLE_DBC, dbc_a, SQL_ROLLBACK), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc_a),
            *b"08003"
        );
        assert_eq!(end_tran(SQL_HANDLE_ENV, env, SQL_COMMIT), SQL_SUCCESS);

        // --- 7. Commit and rollback preserve an open cursor ---
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc_b, &mut stmt), SQL_SUCCESS);
        let mut text = b"select customer_id, name from customers order by customer_id\0".to_vec();
        assert_eq!(exec_direct(stmt, text.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(fetch(stmt), SQL_SUCCESS);
        assert_eq!(end_tran(SQL_HANDLE_DBC, dbc_b, SQL_COMMIT), SQL_SUCCESS);
        assert_eq!(end_tran(SQL_HANDLE_DBC, dbc_b, SQL_ROLLBACK), SQL_SUCCESS);

        let mut columns: i16 = 0;
        assert_eq!(num_result_cols(stmt, &mut columns), SQL_SUCCESS);
        assert_eq!(columns, 2);
        assert_eq!(fetch(stmt), SQL_SUCCESS);
        let mut value = [0u8; 64];
        let mut indicator: isize = 0;
        assert_eq!(
            get_data(
                stmt,
                1,
                SQL_C_CHAR,
                value.as_mut_ptr().cast(),
                value.len() as isize,
                &mut indicator,
            ),
            SQL_SUCCESS
        );
        // The commit and rollback left the cursor on the second row rather
        // than rewinding it or invalidating it.
        assert_eq!(&value[..2], b"2\0");
        assert_eq!(indicator, 1);
        let mut name = [0u8; 64];
        let mut name_indicator: isize = 0;
        assert_eq!(
            get_data(
                stmt,
                2,
                SQL_C_CHAR,
                name.as_mut_ptr().cast(),
                name.len() as isize,
                &mut name_indicator,
            ),
            SQL_SUCCESS
        );
        assert_eq!(&name[..4], b"Bob\0");
        assert_eq!(name_indicator, 3);
        let mut row_count_value: isize = 0;
        assert_eq!(row_count(stmt, &mut row_count_value), SQL_SUCCESS);
        assert_eq!(row_count_value, -1);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // --- 8. A prepared statement survives a rollback ---
        let mut prepared =
            b"select customer_id, name from customers order by customer_id\0".to_vec();
        assert_eq!(prepare(stmt, prepared.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(end_tran(SQL_HANDLE_DBC, dbc_b, SQL_ROLLBACK), SQL_SUCCESS);
        assert_eq!(execute(stmt), SQL_SUCCESS);
        assert_eq!(num_result_cols(stmt, &mut columns), SQL_SUCCESS);
        assert_eq!(columns, 2);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // --- 9. Invalid CompletionType is HY012 on the resolved handle ---
        assert_eq!(end_tran(SQL_HANDLE_DBC, dbc_b, 2), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc_b),
            *b"HY012"
        );
        assert_eq!(end_tran(SQL_HANDLE_DBC, dbc_b, -1), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc_b),
            *b"HY012"
        );
        assert_eq!(end_tran(SQL_HANDLE_ENV, env, 2), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_ENV, env),
            *b"HY012"
        );

        // --- 10. Invalid HandleType is HY092 on the resolved handle ---
        for handle_type in [0i16, SQL_HANDLE_STMT, 99] {
            assert_eq!(
                end_tran(handle_type, dbc_b, SQL_COMMIT),
                SQL_ERROR,
                "HandleType {handle_type}"
            );
            assert_eq!(
                diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc_b),
                *b"HY092"
            );
        }
        assert_eq!(end_tran(SQL_HANDLE_STMT, stmt, SQL_COMMIT), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY092"
        );

        // --- 11. Invalid handles post no diagnostic ---
        assert_eq!(end_tran(SQL_HANDLE_DBC, dbc_b, SQL_COMMIT), SQL_SUCCESS);
        assert_eq!(
            diagnostic_return(*get_diag_rec, SQL_HANDLE_DBC, dbc_b),
            SQL_NO_DATA
        );

        assert_eq!(
            end_tran(SQL_HANDLE_DBC, std::ptr::null_mut(), SQL_COMMIT),
            SQL_INVALID_HANDLE
        );
        assert_eq!(
            diagnostic_return(*get_diag_rec, SQL_HANDLE_DBC, dbc_b),
            SQL_NO_DATA
        );

        let mut freed_dbc: SqlHandle = std::ptr::null_mut();
        assert_eq!(alloc(SQL_HANDLE_DBC, env, &mut freed_dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_DBC, freed_dbc), SQL_SUCCESS);
        assert_eq!(
            end_tran(SQL_HANDLE_DBC, freed_dbc, SQL_COMMIT),
            SQL_INVALID_HANDLE
        );
        assert_eq!(
            diagnostic_return(*get_diag_rec, SQL_HANDLE_DBC, dbc_b),
            SQL_NO_DATA
        );

        let mut freed_env: SqlHandle = std::ptr::null_mut();
        assert_eq!(
            alloc(SQL_HANDLE_ENV, std::ptr::null_mut(), &mut freed_env),
            SQL_SUCCESS
        );
        assert_eq!(free(SQL_HANDLE_ENV, freed_env), SQL_SUCCESS);
        assert_eq!(
            end_tran(SQL_HANDLE_ENV, freed_env, SQL_COMMIT),
            SQL_INVALID_HANDLE
        );

        assert_eq!(end_tran(SQL_HANDLE_ENV, env, SQL_COMMIT), SQL_SUCCESS);
        assert_eq!(
            diagnostic_return(*get_diag_rec, SQL_HANDLE_ENV, env),
            SQL_NO_DATA
        );
        assert_eq!(
            end_tran(SQL_HANDLE_DBC, env, SQL_COMMIT),
            SQL_INVALID_HANDLE,
            "an ENV token with HandleType DBC"
        );
        assert_eq!(
            end_tran(SQL_HANDLE_ENV, dbc_b, SQL_COMMIT),
            SQL_INVALID_HANDLE,
            "a DBC token with HandleType ENV"
        );
        assert_eq!(
            diagnostic_return(*get_diag_rec, SQL_HANDLE_ENV, env),
            SQL_NO_DATA
        );

        // --- 12. Precedence ---
        assert_eq!(
            end_tran(99, std::ptr::null_mut(), 99),
            SQL_INVALID_HANDLE,
            "token resolution precedes HandleType and CompletionType"
        );
        assert_eq!(
            end_tran(99, freed_dbc, 99),
            SQL_INVALID_HANDLE,
            "a freed token precedes HandleType"
        );
        assert_eq!(
            end_tran(99, dbc_b, 99),
            SQL_ERROR,
            "HandleType precedes CompletionType"
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc_b),
            *b"HY092"
        );
        assert_eq!(
            end_tran(SQL_HANDLE_DBC, dbc_a, 99),
            SQL_ERROR,
            "CompletionType precedes the connection check"
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc_a),
            *b"HY012"
        );

        // --- 13. Success clears the resolved handle's diagnostics ---
        assert_eq!(
            set_connect_attr(dbc_b, SQL_ATTR_ACCESS_MODE, 99usize as *mut c_void, 0),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc_b),
            *b"HY024"
        );
        assert_eq!(end_tran(SQL_HANDLE_DBC, dbc_b, SQL_COMMIT), SQL_SUCCESS);
        assert_eq!(
            diagnostic_return(*get_diag_rec, SQL_HANDLE_DBC, dbc_b),
            SQL_NO_DATA
        );

        assert_eq!(
            set_env_attr(env, 12_345, std::ptr::null_mut(), 0),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_ENV, env),
            *b"HY092"
        );
        assert_eq!(end_tran(SQL_HANDLE_ENV, env, SQL_COMMIT), SQL_SUCCESS);
        assert_eq!(
            diagnostic_return(*get_diag_rec, SQL_HANDLE_ENV, env),
            SQL_NO_DATA
        );

        // --- 14. SQLGetFunctions reports id 1005 as supported ---
        let mut supported: u16 = 0;
        assert_eq!(
            get_functions(dbc_b, SQL_API_SQLENDTRAN, &mut supported),
            SQL_SUCCESS
        );
        assert_eq!(supported, SQL_TRUE);

        let mut bitmap = vec![0u16; SQL_API_ODBC3_ALL_FUNCTIONS_SIZE];
        assert_eq!(
            get_functions(dbc_b, SQL_API_ODBC3_ALL_FUNCTIONS, bitmap.as_mut_ptr()),
            SQL_SUCCESS
        );
        assert!(sql_func_exists(&bitmap, SQL_API_SQLENDTRAN));
        let set_bits: usize = bitmap.iter().map(|word| word.count_ones() as usize).sum();
        assert_eq!(set_bits, 56, "the supported-function surface drifted");

        let mut array = vec![0u16; SQL_API_ALL_FUNCTIONS_SIZE];
        assert_eq!(
            get_functions(dbc_b, SQL_API_ALL_FUNCTIONS, array.as_mut_ptr()),
            SQL_SUCCESS
        );
        assert_eq!(array[23], SQL_FALSE, "SQL_API_SQLTRANSACT (23)");
        let represented = array.iter().filter(|value| **value == SQL_TRUE).count();
        assert_eq!(represented, 39, "the ODBC2 array surface drifted");

        // --- 6. An environment with no connections succeeds ---
        assert_eq!(
            alloc(SQL_HANDLE_ENV, std::ptr::null_mut(), &mut env_empty),
            SQL_SUCCESS
        );
        assert_eq!(
            set_env_attr(env_empty, SQL_ATTR_ODBC_VERSION, 3usize as *mut c_void, 0),
            SQL_SUCCESS
        );
        assert_eq!(end_tran(SQL_HANDLE_ENV, env_empty, SQL_COMMIT), SQL_SUCCESS);
        assert_eq!(
            end_tran(SQL_HANDLE_ENV, env_empty, SQL_ROLLBACK),
            SQL_SUCCESS
        );

        // --- 15. Teardown ---
        assert_eq!(free(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_DBC, dbc_a), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_DBC, dbc_b), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env_empty), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }

    env_guard.remove("FLEX_ODBC_CONFIG");
}

#[test]
fn get_functions_through_the_dll() {
    let mock = mock_sidecar_path();
    assert!(
        mock.is_file(),
        "mock sidecar is not built at {}; run `cargo build -p flex-odbc-test-harness`",
        mock.display()
    );

    let temp = tempfile::tempdir().expect("tempdir");
    let config = temp.path().join("driver.properties");
    std::fs::write(
        &config,
        format!(
            "implementation.cmd=\"{}\"\nprotocol.type=protobuf\nipc.mode=pipe\n",
            mock.display()
        ),
    )
    .expect("write driver.properties");

    // SAFETY: the config-using tests are serialized by CONFIG_ENV_LOCK.
    let _env_lock = CONFIG_ENV_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let env_guard = EnvGuard::new();
    env_guard.set("FLEX_ODBC_CONFIG", &config);

    let library = library();

    // SAFETY: symbols resolved with the signatures the driver exports.
    let alloc: Symbol<'_, AllocHandleFn> =
        unsafe { library.get(b"SQLAllocHandle\0") }.expect("SQLAllocHandle");
    let free: Symbol<'_, FreeHandleFn> =
        unsafe { library.get(b"SQLFreeHandle\0") }.expect("SQLFreeHandle");
    let set_env_attr: Symbol<'_, SetEnvAttrFn> =
        unsafe { library.get(b"SQLSetEnvAttr\0") }.expect("SQLSetEnvAttr");
    let get_diag_rec: Symbol<'_, GetDiagRecFn> =
        unsafe { library.get(b"SQLGetDiagRec\0") }.expect("SQLGetDiagRec");
    let driver_connect: Symbol<'_, DriverConnectFn> =
        unsafe { library.get(b"SQLDriverConnect\0") }.expect("SQLDriverConnect");
    let get_functions: Symbol<'_, GetFunctionsFn> =
        unsafe { library.get(b"SQLGetFunctions\0") }.expect("SQLGetFunctions");

    let mut env: SqlHandle = std::ptr::null_mut();
    let mut dbc: SqlHandle = std::ptr::null_mut();
    let mut supported: u16 = 0;

    // SAFETY: the driver owns whatever it allocates and we free it below.
    unsafe {
        assert_eq!(
            alloc(SQL_HANDLE_ENV, std::ptr::null_mut(), &mut env),
            SQL_SUCCESS
        );
        assert_eq!(
            set_env_attr(env, SQL_ATTR_ODBC_VERSION, 3usize as *mut c_void, 0),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_DBC, env, &mut dbc), SQL_SUCCESS);

        let mut input = b"DSN=mock;\0".to_vec();
        let mut output = [0u8; 128];
        let mut output_length: i16 = 0;
        assert_eq!(
            driver_connect(
                dbc,
                std::ptr::null_mut(),
                input.as_mut_ptr(),
                -3,
                output.as_mut_ptr(),
                output.len() as i16,
                &mut output_length,
                0,
            ),
            SQL_SUCCESS
        );

        // Individual selector: SQLFetch, SQLCancel, and SQLCancelHandle are
        // exported; SQLBulkOperations is not.
        assert_eq!(
            get_functions(dbc, SQL_API_SQLFETCH, &mut supported),
            SQL_SUCCESS
        );
        assert_eq!(supported, SQL_TRUE);
        assert_eq!(
            get_functions(dbc, SQL_API_SQLCANCEL, &mut supported),
            SQL_SUCCESS
        );
        assert_eq!(supported, SQL_TRUE);
        assert_eq!(
            get_functions(dbc, SQL_API_SQLCANCELHANDLE, &mut supported),
            SQL_SUCCESS
        );
        assert_eq!(supported, SQL_TRUE);
        assert_eq!(
            get_functions(dbc, SQL_API_SQLSETCURSORNAME, &mut supported),
            SQL_SUCCESS
        );
        assert_eq!(supported, SQL_TRUE);
        assert_eq!(
            get_functions(dbc, SQL_API_SQLGETCURSORNAME, &mut supported),
            SQL_SUCCESS
        );
        assert_eq!(supported, SQL_TRUE);
        assert_eq!(get_functions(dbc, 24, &mut supported), SQL_SUCCESS);
        assert_eq!(supported, SQL_FALSE);

        // An undefined id is HY095.
        assert_eq!(get_functions(dbc, 9999, &mut supported), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            *b"HY095"
        );

        // The ODBC3 bitmap reports the exported and DM-implemented functions.
        let mut bitmap = vec![0u16; SQL_API_ODBC3_ALL_FUNCTIONS_SIZE];
        assert_eq!(
            get_functions(dbc, SQL_API_ODBC3_ALL_FUNCTIONS, bitmap.as_mut_ptr()),
            SQL_SUCCESS
        );
        assert!(sql_func_exists(&bitmap, SQL_API_SQLFETCH));
        assert!(sql_func_exists(&bitmap, SQL_API_SQLGETFUNCTIONS));
        assert!(sql_func_exists(&bitmap, SQL_API_SQLDRIVERS));
        assert!(sql_func_exists(&bitmap, SQL_API_SQLCANCEL));
        assert!(sql_func_exists(&bitmap, SQL_API_SQLCANCELHANDLE));

        // The ODBC2 array is indexed directly by the function id.
        let mut array = vec![0u16; SQL_API_ALL_FUNCTIONS_SIZE];
        assert_eq!(
            get_functions(dbc, SQL_API_ALL_FUNCTIONS, array.as_mut_ptr()),
            SQL_SUCCESS
        );
        assert_eq!(array[usize::from(SQL_API_SQLFETCH)], SQL_TRUE);
        assert_eq!(array[usize::from(SQL_API_SQLGETFUNCTIONS)], SQL_TRUE);
        assert_eq!(array[usize::from(SQL_API_SQLDRIVERS)], SQL_TRUE);
        assert_eq!(array[24], SQL_FALSE); // SQL_API_SQLBULKOPERATIONS

        // A null handle is invalid; a null output pointer is guarded.
        assert_eq!(
            get_functions(std::ptr::null_mut(), SQL_API_SQLFETCH, &mut supported),
            SQL_INVALID_HANDLE
        );
        assert_eq!(
            get_functions(dbc, SQL_API_SQLFETCH, std::ptr::null_mut()),
            SQL_SUCCESS
        );

        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }

    env_guard.remove("FLEX_ODBC_CONFIG");
}

#[test]
fn describe_col_through_the_dll() {
    let mock = mock_sidecar_path();
    assert!(
        mock.is_file(),
        "mock sidecar is not built at {}; run `cargo build -p flex-odbc-test-harness`",
        mock.display()
    );

    let temp = tempfile::tempdir().expect("tempdir");
    let config = temp.path().join("driver.properties");
    std::fs::write(
        &config,
        format!(
            "implementation.cmd=\"{}\"\nprotocol.type=protobuf\nipc.mode=pipe\n",
            mock.display()
        ),
    )
    .expect("write driver.properties");

    // SAFETY: the config-using tests are serialized by CONFIG_ENV_LOCK.
    let _env_lock = CONFIG_ENV_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let env_guard = EnvGuard::new();
    env_guard.set("FLEX_ODBC_CONFIG", &config);

    let library = library();

    // SAFETY: symbols resolved with the signatures the driver exports.
    let alloc: Symbol<'_, AllocHandleFn> =
        unsafe { library.get(b"SQLAllocHandle\0") }.expect("SQLAllocHandle");
    let free: Symbol<'_, FreeHandleFn> =
        unsafe { library.get(b"SQLFreeHandle\0") }.expect("SQLFreeHandle");
    let set_env_attr: Symbol<'_, SetEnvAttrFn> =
        unsafe { library.get(b"SQLSetEnvAttr\0") }.expect("SQLSetEnvAttr");
    let get_diag_rec: Symbol<'_, GetDiagRecFn> =
        unsafe { library.get(b"SQLGetDiagRec\0") }.expect("SQLGetDiagRec");
    let get_diag_field: Symbol<'_, GetDiagFieldFn> =
        unsafe { library.get(b"SQLGetDiagField\0") }.expect("SQLGetDiagField");
    let driver_connect: Symbol<'_, DriverConnectFn> =
        unsafe { library.get(b"SQLDriverConnect\0") }.expect("SQLDriverConnect");
    let exec_direct: Symbol<'_, ExecDirectFn> =
        unsafe { library.get(b"SQLExecDirect\0") }.expect("SQLExecDirect");
    let describe_col: Symbol<'_, DescribeColFn> =
        unsafe { library.get(b"SQLDescribeCol\0") }.expect("SQLDescribeCol");

    let mut env: SqlHandle = std::ptr::null_mut();
    let mut dbc: SqlHandle = std::ptr::null_mut();
    let mut stmt: SqlHandle = std::ptr::null_mut();
    let mut name = [0u8; 64];
    let mut name_length: i16 = 0;
    let mut data_type: i16 = 0;
    let mut column_size: usize = 0;
    let mut decimal_digits: i16 = 0;
    let mut nullable: i16 = -1;

    // SAFETY: the driver owns whatever it allocates and we free it below.
    unsafe {
        assert_eq!(
            alloc(SQL_HANDLE_ENV, std::ptr::null_mut(), &mut env),
            SQL_SUCCESS
        );
        assert_eq!(
            set_env_attr(env, SQL_ATTR_ODBC_VERSION, 3usize as *mut c_void, 0),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_DBC, env, &mut dbc), SQL_SUCCESS);

        let mut input = b"DSN=mock;\0".to_vec();
        let mut output = [0u8; 128];
        let mut output_length: i16 = 0;
        assert_eq!(
            driver_connect(
                dbc,
                std::ptr::null_mut(),
                input.as_mut_ptr(),
                -3,
                output.as_mut_ptr(),
                output.len() as i16,
                &mut output_length,
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut stmt), SQL_SUCCESS);

        // Before any execution the call is a function-sequence error.
        assert_eq!(
            describe_col(
                stmt,
                1,
                name.as_mut_ptr(),
                name.len() as i16,
                &mut name_length,
                &mut data_type,
                &mut column_size,
                &mut decimal_digits,
                &mut nullable,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY010"
        );

        // The second column of the two-column select describes its metadata.
        let mut text = b"select customer_id, name from customers order by customer_id\0".to_vec();
        assert_eq!(exec_direct(stmt, text.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(
            describe_col(
                stmt,
                2,
                name.as_mut_ptr(),
                name.len() as i16,
                &mut name_length,
                &mut data_type,
                &mut column_size,
                &mut decimal_digits,
                &mut nullable,
            ),
            SQL_SUCCESS
        );
        assert_eq!(name_length, 4);
        assert_eq!(&name[..5], b"name\0");
        assert_eq!(data_type, -9);
        assert_eq!(column_size, 64);
        assert_eq!(decimal_digits, 0);
        assert_eq!(nullable, 0);

        // A three-byte buffer truncates to "na" with 01004 and the full length.
        let mut small = [0u8; 3];
        assert_eq!(
            describe_col(
                stmt,
                2,
                small.as_mut_ptr(),
                small.len() as i16,
                &mut name_length,
                &mut data_type,
                &mut column_size,
                &mut decimal_digits,
                &mut nullable,
            ),
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(name_length, 4);
        assert_eq!(&small[..], b"na\0");
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"01004"
        );
        let mut return_code: i16 = -1;
        assert_eq!(
            get_diag_field(
                SQL_HANDLE_STMT,
                stmt,
                0,
                SQL_DIAG_RETURNCODE,
                (&mut return_code as *mut i16).cast(),
                -1,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(return_code, SQL_SUCCESS_WITH_INFO);

        // Bookmark 0 and a column past the end are invalid descriptor indexes.
        assert_eq!(
            describe_col(
                stmt,
                0,
                name.as_mut_ptr(),
                name.len() as i16,
                &mut name_length,
                &mut data_type,
                &mut column_size,
                &mut decimal_digits,
                &mut nullable,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"07009"
        );
        assert_eq!(
            describe_col(
                stmt,
                3,
                name.as_mut_ptr(),
                name.len() as i16,
                &mut name_length,
                &mut data_type,
                &mut column_size,
                &mut decimal_digits,
                &mut nullable,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"07009"
        );

        assert_eq!(free(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }

    env_guard.remove("FLEX_ODBC_CONFIG");
}

#[test]
fn describe_col_w_through_the_dll() {
    let mock = mock_sidecar_path();
    assert!(
        mock.is_file(),
        "mock sidecar is not built at {}; run `cargo build -p flex-odbc-test-harness`",
        mock.display()
    );

    let temp = tempfile::tempdir().expect("tempdir");
    let config = temp.path().join("driver.properties");
    std::fs::write(
        &config,
        format!(
            "implementation.cmd=\"{}\"\nprotocol.type=protobuf\nipc.mode=pipe\n",
            mock.display()
        ),
    )
    .expect("write driver.properties");

    // SAFETY: the config-using tests are serialized by CONFIG_ENV_LOCK.
    let _env_lock = CONFIG_ENV_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let env_guard = EnvGuard::new();
    env_guard.set("FLEX_ODBC_CONFIG", &config);

    let library = library();

    // SAFETY: symbols resolved with the signatures the driver exports.
    let alloc: Symbol<'_, AllocHandleFn> =
        unsafe { library.get(b"SQLAllocHandle\0") }.expect("SQLAllocHandle");
    let free: Symbol<'_, FreeHandleFn> =
        unsafe { library.get(b"SQLFreeHandle\0") }.expect("SQLFreeHandle");
    let set_env_attr: Symbol<'_, SetEnvAttrFn> =
        unsafe { library.get(b"SQLSetEnvAttr\0") }.expect("SQLSetEnvAttr");
    let get_diag_rec: Symbol<'_, GetDiagRecFn> =
        unsafe { library.get(b"SQLGetDiagRec\0") }.expect("SQLGetDiagRec");
    let driver_connect: Symbol<'_, DriverConnectFn> =
        unsafe { library.get(b"SQLDriverConnect\0") }.expect("SQLDriverConnect");
    let disconnect: Symbol<'_, DisconnectFn> =
        unsafe { library.get(b"SQLDisconnect\0") }.expect("SQLDisconnect");
    let exec_direct: Symbol<'_, ExecDirectFn> =
        unsafe { library.get(b"SQLExecDirect\0") }.expect("SQLExecDirect");
    let prepare: Symbol<'_, PrepareFn> =
        unsafe { library.get(b"SQLPrepare\0") }.expect("SQLPrepare");
    let close_cursor: Symbol<'_, CloseCursorFn> =
        unsafe { library.get(b"SQLCloseCursor\0") }.expect("SQLCloseCursor");
    let free_stmt: Symbol<'_, FreeStmtFn> =
        unsafe { library.get(b"SQLFreeStmt\0") }.expect("SQLFreeStmt");
    let describe_col_w: Symbol<'_, DescribeColWFn> =
        unsafe { library.get(b"SQLDescribeColW\0") }.expect("SQLDescribeColW");

    let mut env: SqlHandle = std::ptr::null_mut();
    let mut dbc: SqlHandle = std::ptr::null_mut();
    let mut stmt: SqlHandle = std::ptr::null_mut();
    let sentinel: i16 = -12345;
    let mut name = [0xABCDu16; 64];
    let mut name_length: i16 = sentinel;
    let mut data_type: i16 = sentinel;
    let mut column_size: usize = usize::MAX;
    let mut decimal_digits: i16 = sentinel;
    let mut nullable: i16 = sentinel;

    // SAFETY: the caller supplies the writable output pointers for each call.
    let describe = |statement: SqlHandle,
                    column_number: u16,
                    column_name: *mut u16,
                    buffer_length: i16,
                    name_length: *mut i16,
                    data_type: *mut i16,
                    column_size: *mut usize,
                    decimal_digits: *mut i16,
                    nullable: *mut i16| {
        // SAFETY: forwarded from the caller; the driver guards a null name and
        // each null output pointer.
        unsafe {
            describe_col_w(
                statement,
                column_number,
                column_name,
                buffer_length,
                name_length,
                data_type,
                column_size,
                decimal_digits,
                nullable,
            )
        }
    };

    // SAFETY: the driver owns whatever it allocates and we free it below.
    unsafe {
        assert_eq!(
            alloc(SQL_HANDLE_ENV, std::ptr::null_mut(), &mut env),
            SQL_SUCCESS
        );
        assert_eq!(
            set_env_attr(env, SQL_ATTR_ODBC_VERSION, 3usize as *mut c_void, 0),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_DBC, env, &mut dbc), SQL_SUCCESS);

        let mut input = b"DSN=mock;\0".to_vec();
        let mut output = [0u8; 128];
        let mut output_length: i16 = 0;
        assert_eq!(
            driver_connect(
                dbc,
                std::ptr::null_mut(),
                input.as_mut_ptr(),
                -3,
                output.as_mut_ptr(),
                output.len() as i16,
                &mut output_length,
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut stmt), SQL_SUCCESS);

        // 1. Before any execution the call is a function-sequence error.
        assert_eq!(
            describe(
                stmt,
                1,
                name.as_mut_ptr(),
                name.len() as i16,
                &mut name_length,
                &mut data_type,
                &mut column_size,
                &mut decimal_digits,
                &mut nullable,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY010"
        );

        // 2. Column 1 of the two-column select: the length is 11 WCHAR units,
        // not 22 bytes.
        let mut select = b"select customer_id, name from customers order by customer_id\0".to_vec();
        assert_eq!(exec_direct(stmt, select.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(
            describe(
                stmt,
                1,
                name.as_mut_ptr(),
                name.len() as i16,
                &mut name_length,
                &mut data_type,
                &mut column_size,
                &mut decimal_digits,
                &mut nullable,
            ),
            SQL_SUCCESS
        );
        assert_eq!(name_length, 11);
        assert_eq!(&name[..12], wide("customer_id").as_slice());
        assert_eq!(data_type, 4);
        assert_eq!(column_size, 10);
        assert_eq!(decimal_digits, 0);
        assert_eq!(nullable, 0);

        // 3. Column 2 is `SQL_WVARCHAR`; `ColumnSizePtr` stays a character
        // count.
        assert_eq!(
            describe(
                stmt,
                2,
                name.as_mut_ptr(),
                name.len() as i16,
                &mut name_length,
                &mut data_type,
                &mut column_size,
                &mut decimal_digits,
                &mut nullable,
            ),
            SQL_SUCCESS
        );
        assert_eq!(name_length, 4);
        assert_eq!(&name[..5], wide("name").as_slice());
        assert_eq!(data_type, -9);
        assert_eq!(column_size, 64);
        assert_eq!(decimal_digits, 0);
        assert_eq!(nullable, 0);

        // 4. A prepared credit-limit select describes from the prepared IRD.
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        let mut prepared = b"select credit_limit from customers order by customer_id\0".to_vec();
        assert_eq!(prepare(stmt, prepared.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(
            describe(
                stmt,
                1,
                name.as_mut_ptr(),
                name.len() as i16,
                &mut name_length,
                &mut data_type,
                &mut column_size,
                &mut decimal_digits,
                &mut nullable,
            ),
            SQL_SUCCESS
        );
        assert_eq!(name_length, 12);
        assert_eq!(&name[..13], wide("credit_limit").as_slice());
        assert_eq!(data_type, 3);
        assert_eq!(column_size, 10);
        assert_eq!(decimal_digits, 2);
        assert_eq!(nullable, 0);

        // 5. A three-unit buffer copies "na" + NUL and reports the full count.
        assert_eq!(exec_direct(stmt, select.as_mut_ptr(), -3), SQL_SUCCESS);
        name.fill(0xABCD);
        assert_eq!(
            describe(
                stmt,
                2,
                name.as_mut_ptr(),
                3,
                &mut name_length,
                &mut data_type,
                &mut column_size,
                &mut decimal_digits,
                &mut nullable,
            ),
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(name_length, 4);
        assert_eq!(&name[..3], wide("na").as_slice());
        assert_eq!(name[3], 0xABCD);
        assert_eq!(data_type, -9);
        assert_eq!(column_size, 64);
        assert_eq!(decimal_digits, 0);
        assert_eq!(nullable, 0);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"01004"
        );

        // 6. An eight-unit buffer copies seven WCHARs, so the copy is counted in
        // units, not bytes.
        assert_eq!(
            describe(
                stmt,
                1,
                name.as_mut_ptr(),
                8,
                &mut name_length,
                &mut data_type,
                &mut column_size,
                &mut decimal_digits,
                &mut nullable,
            ),
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(name_length, 11);
        assert_eq!(&name[..8], wide("custome").as_slice());
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"01004"
        );

        // 7. A one-unit buffer writes only the NUL and still warns.
        assert_eq!(
            describe(
                stmt,
                2,
                name.as_mut_ptr(),
                1,
                &mut name_length,
                &mut data_type,
                &mut column_size,
                &mut decimal_digits,
                &mut nullable,
            ),
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(name_length, 4);
        assert_eq!(name[0], 0);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"01004"
        );

        // 8. A zero length leaves the buffer untouched and succeeds.
        name.fill(0xABCD);
        data_type = sentinel;
        column_size = usize::MAX;
        decimal_digits = sentinel;
        nullable = sentinel;
        assert_eq!(
            describe(
                stmt,
                2,
                name.as_mut_ptr(),
                0,
                &mut name_length,
                &mut data_type,
                &mut column_size,
                &mut decimal_digits,
                &mut nullable,
            ),
            SQL_SUCCESS
        );
        assert_eq!(name_length, 4);
        assert!(name.iter().all(|&unit| unit == 0xABCD));
        assert_eq!(data_type, -9);
        assert_eq!(column_size, 64);
        assert_eq!(decimal_digits, 0);
        assert_eq!(nullable, 0);

        // 9. The successful call cleared the prior truncation diagnostic.
        let mut state = [0u8; 6];
        let mut native_error: i32 = 0;
        let mut message = [0u8; 64];
        let mut message_length: i16 = 0;
        assert_eq!(
            get_diag_rec(
                SQL_HANDLE_STMT,
                stmt,
                1,
                state.as_mut_ptr(),
                &mut native_error,
                message.as_mut_ptr(),
                message.len() as i16,
                &mut message_length,
            ),
            SQL_NO_DATA
        );

        // 10. A negative length is HY090 before any output is written.
        name.fill(0xABCD);
        name_length = sentinel;
        data_type = sentinel;
        column_size = usize::MAX;
        decimal_digits = sentinel;
        nullable = sentinel;
        assert_eq!(
            describe(
                stmt,
                2,
                name.as_mut_ptr(),
                -1,
                &mut name_length,
                &mut data_type,
                &mut column_size,
                &mut decimal_digits,
                &mut nullable,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY090"
        );
        assert!(name.iter().all(|&unit| unit == 0xABCD));
        assert_eq!(name_length, sentinel);
        assert_eq!(data_type, sentinel);
        assert_eq!(column_size, usize::MAX);
        assert_eq!(decimal_digits, sentinel);
        assert_eq!(nullable, sentinel);

        // 11. The column index is checked before the buffer length.
        assert_eq!(
            describe(
                stmt,
                3,
                name.as_mut_ptr(),
                -1,
                &mut name_length,
                &mut data_type,
                &mut column_size,
                &mut decimal_digits,
                &mut nullable,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"07009"
        );

        // 12. Bookmark 0 and a column past the end are invalid descriptor
        // indexes.
        assert_eq!(
            describe(
                stmt,
                0,
                name.as_mut_ptr(),
                name.len() as i16,
                &mut name_length,
                &mut data_type,
                &mut column_size,
                &mut decimal_digits,
                &mut nullable,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"07009"
        );
        assert_eq!(
            describe(
                stmt,
                3,
                name.as_mut_ptr(),
                name.len() as i16,
                &mut name_length,
                &mut data_type,
                &mut column_size,
                &mut decimal_digits,
                &mut nullable,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"07009"
        );

        // 13. A null name buffer writes no name but still reports the length.
        assert_eq!(
            describe(
                stmt,
                2,
                std::ptr::null_mut(),
                name.len() as i16,
                &mut name_length,
                &mut data_type,
                &mut column_size,
                &mut decimal_digits,
                &mut nullable,
            ),
            SQL_SUCCESS
        );
        assert_eq!(name_length, 4);
        assert_eq!(data_type, -9);
        assert_eq!(column_size, 64);
        assert_eq!(decimal_digits, 0);
        assert_eq!(nullable, 0);

        // 14. A null name-length pointer and null metadata pointers are
        // independently tolerated.
        assert_eq!(
            describe(
                stmt,
                2,
                name.as_mut_ptr(),
                name.len() as i16,
                std::ptr::null_mut(),
                &mut data_type,
                &mut column_size,
                &mut decimal_digits,
                &mut nullable,
            ),
            SQL_SUCCESS
        );
        assert_eq!(&name[..5], wide("name").as_slice());
        assert_eq!(data_type, -9);
        assert_eq!(
            describe(
                stmt,
                2,
                name.as_mut_ptr(),
                name.len() as i16,
                &mut name_length,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(name_length, 4);
        assert_eq!(&name[..5], wide("name").as_slice());

        // 15. Closing the directly executed cursor discards the IRD.
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        assert_eq!(
            describe(
                stmt,
                1,
                name.as_mut_ptr(),
                name.len() as i16,
                &mut name_length,
                &mut data_type,
                &mut column_size,
                &mut decimal_digits,
                &mut nullable,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY010"
        );
        assert_eq!(exec_direct(stmt, select.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(free_stmt(stmt, SQL_CLOSE), SQL_SUCCESS);
        assert_eq!(
            describe(
                stmt,
                1,
                name.as_mut_ptr(),
                name.len() as i16,
                &mut name_length,
                &mut data_type,
                &mut column_size,
                &mut decimal_digits,
                &mut nullable,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY010"
        );

        // 16. A successful non-query reports 07005 before the index check.
        let mut non_query = b"set nocount on\0".to_vec();
        assert_eq!(exec_direct(stmt, non_query.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(
            describe(
                stmt,
                1,
                name.as_mut_ptr(),
                name.len() as i16,
                &mut name_length,
                &mut data_type,
                &mut column_size,
                &mut decimal_digits,
                &mut nullable,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"07005"
        );
        assert_eq!(
            describe(
                stmt,
                3,
                name.as_mut_ptr(),
                name.len() as i16,
                &mut name_length,
                &mut data_type,
                &mut column_size,
                &mut decimal_digits,
                &mut nullable,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"07005"
        );

        // 17. Null, wrong-type, freed, and post-disconnect handles are invalid.
        assert_eq!(
            describe(
                std::ptr::null_mut(),
                1,
                name.as_mut_ptr(),
                name.len() as i16,
                &mut name_length,
                &mut data_type,
                &mut column_size,
                &mut decimal_digits,
                &mut nullable,
            ),
            SQL_INVALID_HANDLE
        );
        assert_eq!(
            describe(
                dbc,
                1,
                name.as_mut_ptr(),
                name.len() as i16,
                &mut name_length,
                &mut data_type,
                &mut column_size,
                &mut decimal_digits,
                &mut nullable,
            ),
            SQL_INVALID_HANDLE
        );
        let mut freed_stmt: SqlHandle = std::ptr::null_mut();
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut freed_stmt), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_STMT, freed_stmt), SQL_SUCCESS);
        assert_eq!(
            describe(
                freed_stmt,
                1,
                name.as_mut_ptr(),
                name.len() as i16,
                &mut name_length,
                &mut data_type,
                &mut column_size,
                &mut decimal_digits,
                &mut nullable,
            ),
            SQL_INVALID_HANDLE
        );
        assert_eq!(disconnect(dbc), SQL_SUCCESS);
        assert_eq!(
            describe(
                stmt,
                1,
                name.as_mut_ptr(),
                name.len() as i16,
                &mut name_length,
                &mut data_type,
                &mut column_size,
                &mut decimal_digits,
                &mut nullable,
            ),
            SQL_INVALID_HANDLE
        );

        // SQLDisconnect invalidated the live statement handles, so only the
        // connection and environment remain to free.
        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }

    env_guard.remove("FLEX_ODBC_CONFIG");
}

#[test]
fn bind_parameter_through_the_dll() {
    let mock = mock_sidecar_path();
    assert!(
        mock.is_file(),
        "mock sidecar is not built at {}; run `cargo build -p flex-odbc-test-harness`",
        mock.display()
    );

    let temp = tempfile::tempdir().expect("tempdir");
    let config = temp.path().join("driver.properties");
    std::fs::write(
        &config,
        format!(
            "implementation.cmd=\"{}\"\nprotocol.type=protobuf\nipc.mode=pipe\n",
            mock.display()
        ),
    )
    .expect("write driver.properties");

    // SAFETY: the config-using tests are serialized by CONFIG_ENV_LOCK.
    let _env_lock = CONFIG_ENV_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let env_guard = EnvGuard::new();
    env_guard.set("FLEX_ODBC_CONFIG", &config);

    let library = library();

    // SAFETY: symbols resolved with the signatures the driver exports.
    let alloc: Symbol<'_, AllocHandleFn> =
        unsafe { library.get(b"SQLAllocHandle\0") }.expect("SQLAllocHandle");
    let free: Symbol<'_, FreeHandleFn> =
        unsafe { library.get(b"SQLFreeHandle\0") }.expect("SQLFreeHandle");
    let set_env_attr: Symbol<'_, SetEnvAttrFn> =
        unsafe { library.get(b"SQLSetEnvAttr\0") }.expect("SQLSetEnvAttr");
    let get_diag_rec: Symbol<'_, GetDiagRecFn> =
        unsafe { library.get(b"SQLGetDiagRec\0") }.expect("SQLGetDiagRec");
    let driver_connect: Symbol<'_, DriverConnectFn> =
        unsafe { library.get(b"SQLDriverConnect\0") }.expect("SQLDriverConnect");
    let prepare: Symbol<'_, PrepareFn> =
        unsafe { library.get(b"SQLPrepare\0") }.expect("SQLPrepare");
    let bind_parameter: Symbol<'_, BindParameterFn> =
        unsafe { library.get(b"SQLBindParameter\0") }.expect("SQLBindParameter");
    let num_params: Symbol<'_, NumParamsFn> =
        unsafe { library.get(b"SQLNumParams\0") }.expect("SQLNumParams");
    let describe_param: Symbol<'_, DescribeParamFn> =
        unsafe { library.get(b"SQLDescribeParam\0") }.expect("SQLDescribeParam");

    let mut env: SqlHandle = std::ptr::null_mut();
    let mut dbc: SqlHandle = std::ptr::null_mut();
    let mut stmt: SqlHandle = std::ptr::null_mut();

    // SAFETY: the driver owns whatever it allocates and we free it below.
    unsafe {
        assert_eq!(
            alloc(SQL_HANDLE_ENV, std::ptr::null_mut(), &mut env),
            SQL_SUCCESS
        );
        assert_eq!(
            set_env_attr(env, SQL_ATTR_ODBC_VERSION, 3usize as *mut c_void, 0),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_DBC, env, &mut dbc), SQL_SUCCESS);

        let mut input = b"DSN=mock;\0".to_vec();
        let mut output = [0u8; 128];
        let mut output_length: i16 = 0;
        assert_eq!(
            driver_connect(
                dbc,
                std::ptr::null_mut(),
                input.as_mut_ptr(),
                -3,
                output.as_mut_ptr(),
                output.len() as i16,
                &mut output_length,
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut stmt), SQL_SUCCESS);

        // Before a successful prepare both parameter functions are HY010.
        let mut count: i16 = -1;
        assert_eq!(num_params(stmt, &mut count), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY010"
        );

        let mut text = b"select * from customers where name = ? and id = ?\0".to_vec();
        assert_eq!(prepare(stmt, text.as_mut_ptr(), -3), SQL_SUCCESS);

        // SQLNumParams counts the `?` markers in the prepared text; bindings do
        // not change the count.
        assert_eq!(num_params(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 2);

        // A text input parameter binds.
        let mut value = b"customers\0".to_vec();
        let mut indicator: isize = 9;
        assert_eq!(
            bind_parameter(
                stmt,
                1,
                1,
                1,
                12,
                value.len(),
                0,
                value.as_mut_ptr().cast(),
                value.len() as isize,
                &mut indicator,
            ),
            SQL_SUCCESS
        );
        assert_eq!(num_params(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 2);

        // SQLDescribeParam forwards the question to the mock sidecar, which
        // reports a VARCHAR whose ColumnSize is 10 * ParameterNumber.
        let mut data_type: i16 = 0;
        let mut parameter_size: usize = 0;
        let mut decimal_digits: i16 = 0;
        let mut nullable: i16 = -1;
        assert_eq!(
            describe_param(
                stmt,
                1,
                &mut data_type,
                &mut parameter_size,
                &mut decimal_digits,
                &mut nullable,
            ),
            SQL_SUCCESS
        );
        assert_eq!(data_type, 12);
        assert_eq!(parameter_size, 10);
        assert_eq!(decimal_digits, 0);
        assert_eq!(nullable, 1);

        assert_eq!(
            describe_param(
                stmt,
                2,
                &mut data_type,
                &mut parameter_size,
                &mut decimal_digits,
                &mut nullable,
            ),
            SQL_SUCCESS
        );
        assert_eq!(parameter_size, 20);

        // A parameter past the markers is the sidecar's 07009.
        assert_eq!(
            describe_param(
                stmt,
                3,
                &mut data_type,
                &mut parameter_size,
                &mut decimal_digits,
                &mut nullable,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"07009"
        );

        // Parameter 0 is an invalid descriptor index.
        assert_eq!(
            describe_param(
                stmt,
                0,
                &mut data_type,
                &mut parameter_size,
                &mut decimal_digits,
                &mut nullable,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"07009"
        );

        assert_eq!(free(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }

    env_guard.remove("FLEX_ODBC_CONFIG");
}

#[test]
fn col_attribute_through_the_dll() {
    let mock = mock_sidecar_path();
    assert!(
        mock.is_file(),
        "mock sidecar is not built at {}; run `cargo build -p flex-odbc-test-harness`",
        mock.display()
    );

    let temp = tempfile::tempdir().expect("tempdir");
    let config = temp.path().join("driver.properties");
    std::fs::write(
        &config,
        format!(
            "implementation.cmd=\"{}\"\nprotocol.type=protobuf\nipc.mode=pipe\n",
            mock.display()
        ),
    )
    .expect("write driver.properties");

    // SAFETY: the config-using tests are serialized by CONFIG_ENV_LOCK.
    let _env_lock = CONFIG_ENV_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let env_guard = EnvGuard::new();
    env_guard.set("FLEX_ODBC_CONFIG", &config);

    let library = library();

    // SAFETY: symbols resolved with the signatures the driver exports.
    let alloc: Symbol<'_, AllocHandleFn> =
        unsafe { library.get(b"SQLAllocHandle\0") }.expect("SQLAllocHandle");
    let free: Symbol<'_, FreeHandleFn> =
        unsafe { library.get(b"SQLFreeHandle\0") }.expect("SQLFreeHandle");
    let set_env_attr: Symbol<'_, SetEnvAttrFn> =
        unsafe { library.get(b"SQLSetEnvAttr\0") }.expect("SQLSetEnvAttr");
    let get_diag_rec: Symbol<'_, GetDiagRecFn> =
        unsafe { library.get(b"SQLGetDiagRec\0") }.expect("SQLGetDiagRec");
    let get_diag_field: Symbol<'_, GetDiagFieldFn> =
        unsafe { library.get(b"SQLGetDiagField\0") }.expect("SQLGetDiagField");
    let driver_connect: Symbol<'_, DriverConnectFn> =
        unsafe { library.get(b"SQLDriverConnect\0") }.expect("SQLDriverConnect");
    let exec_direct: Symbol<'_, ExecDirectFn> =
        unsafe { library.get(b"SQLExecDirect\0") }.expect("SQLExecDirect");
    let col_attribute: Symbol<'_, ColAttributeFn> =
        unsafe { library.get(b"SQLColAttribute\0") }.expect("SQLColAttribute");

    let mut env: SqlHandle = std::ptr::null_mut();
    let mut dbc: SqlHandle = std::ptr::null_mut();
    let mut stmt: SqlHandle = std::ptr::null_mut();
    let mut value: isize = 0;
    let mut name = [0u8; 64];
    let mut string_length: i16 = 0;

    // SAFETY: the driver owns whatever it allocates and we free it below.
    unsafe {
        assert_eq!(
            alloc(SQL_HANDLE_ENV, std::ptr::null_mut(), &mut env),
            SQL_SUCCESS
        );
        assert_eq!(
            set_env_attr(env, SQL_ATTR_ODBC_VERSION, 3usize as *mut c_void, 0),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_DBC, env, &mut dbc), SQL_SUCCESS);

        let mut input = b"DSN=mock;\0".to_vec();
        let mut output = [0u8; 128];
        let mut output_length: i16 = 0;
        assert_eq!(
            driver_connect(
                dbc,
                std::ptr::null_mut(),
                input.as_mut_ptr(),
                -3,
                output.as_mut_ptr(),
                output.len() as i16,
                &mut output_length,
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut stmt), SQL_SUCCESS);

        // Before any execution the call is a function-sequence error.
        assert_eq!(
            col_attribute(
                stmt,
                1,
                SQL_DESC_CONCISE_TYPE,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                &mut value,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY010"
        );

        let mut text = b"select customer_id, name from customers order by customer_id\0".to_vec();
        assert_eq!(exec_direct(stmt, text.as_mut_ptr(), -3), SQL_SUCCESS);

        // The numeric core of the INTEGER column and the count.
        assert_eq!(
            col_attribute(
                stmt,
                1,
                SQL_DESC_CONCISE_TYPE,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                &mut value,
            ),
            SQL_SUCCESS
        );
        assert_eq!(value, 4);
        assert_eq!(
            col_attribute(
                stmt,
                99,
                SQL_DESC_COUNT,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                &mut value,
            ),
            SQL_SUCCESS
        );
        assert_eq!(value, 2);

        // The character name and its untruncated ANSI length.
        assert_eq!(
            col_attribute(
                stmt,
                1,
                SQL_DESC_NAME,
                name.as_mut_ptr().cast(),
                name.len() as i16,
                &mut string_length,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(string_length, 11);
        assert_eq!(&name[..12], b"customer_id\0");

        // A four-byte buffer truncates to "cus" and reports 01004.
        let mut small = [0u8; 4];
        assert_eq!(
            col_attribute(
                stmt,
                1,
                SQL_DESC_NAME,
                small.as_mut_ptr().cast(),
                small.len() as i16,
                &mut string_length,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(string_length, 11);
        assert_eq!(&small, b"cus\0");
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"01004"
        );
        let mut return_code: i16 = -1;
        assert_eq!(
            get_diag_field(
                SQL_HANDLE_STMT,
                stmt,
                0,
                SQL_DIAG_RETURNCODE,
                (&mut return_code as *mut i16).cast(),
                -1,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(return_code, SQL_SUCCESS_WITH_INFO);

        // A null character buffer writes no text but still reports the length.
        assert_eq!(
            col_attribute(
                stmt,
                1,
                SQL_DESC_NAME,
                std::ptr::null_mut(),
                name.len() as i16,
                &mut string_length,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(string_length, 11);

        assert_eq!(free(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }

    env_guard.remove("FLEX_ODBC_CONFIG");
}

#[test]
fn col_attribute_w_through_the_dll() {
    let mock = mock_sidecar_path();
    assert!(
        mock.is_file(),
        "mock sidecar is not built at {}; run `cargo build -p flex-odbc-test-harness`",
        mock.display()
    );

    let temp = tempfile::tempdir().expect("tempdir");
    let config = temp.path().join("driver.properties");
    std::fs::write(
        &config,
        format!(
            "implementation.cmd=\"{}\"\nprotocol.type=protobuf\nipc.mode=pipe\n",
            mock.display()
        ),
    )
    .expect("write driver.properties");

    // SAFETY: the config-using tests are serialized by CONFIG_ENV_LOCK.
    let _env_lock = CONFIG_ENV_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let env_guard = EnvGuard::new();
    env_guard.set("FLEX_ODBC_CONFIG", &config);

    let library = library();

    // SAFETY: symbols resolved with the signatures the driver exports.
    let alloc: Symbol<'_, AllocHandleFn> =
        unsafe { library.get(b"SQLAllocHandle\0") }.expect("SQLAllocHandle");
    let free: Symbol<'_, FreeHandleFn> =
        unsafe { library.get(b"SQLFreeHandle\0") }.expect("SQLFreeHandle");
    let set_env_attr: Symbol<'_, SetEnvAttrFn> =
        unsafe { library.get(b"SQLSetEnvAttr\0") }.expect("SQLSetEnvAttr");
    let get_diag_rec: Symbol<'_, GetDiagRecFn> =
        unsafe { library.get(b"SQLGetDiagRec\0") }.expect("SQLGetDiagRec");
    let driver_connect: Symbol<'_, DriverConnectFn> =
        unsafe { library.get(b"SQLDriverConnect\0") }.expect("SQLDriverConnect");
    let disconnect: Symbol<'_, DisconnectFn> =
        unsafe { library.get(b"SQLDisconnect\0") }.expect("SQLDisconnect");
    let exec_direct: Symbol<'_, ExecDirectFn> =
        unsafe { library.get(b"SQLExecDirect\0") }.expect("SQLExecDirect");
    let prepare: Symbol<'_, PrepareFn> =
        unsafe { library.get(b"SQLPrepare\0") }.expect("SQLPrepare");
    let close_cursor: Symbol<'_, CloseCursorFn> =
        unsafe { library.get(b"SQLCloseCursor\0") }.expect("SQLCloseCursor");
    let free_stmt: Symbol<'_, FreeStmtFn> =
        unsafe { library.get(b"SQLFreeStmt\0") }.expect("SQLFreeStmt");
    let col_attribute: Symbol<'_, ColAttributeFn> =
        unsafe { library.get(b"SQLColAttribute\0") }.expect("SQLColAttribute");
    let col_attribute_w: Symbol<'_, ColAttributeFn> =
        unsafe { library.get(b"SQLColAttributeW\0") }.expect("SQLColAttributeW");

    let mut env: SqlHandle = std::ptr::null_mut();
    let mut dbc: SqlHandle = std::ptr::null_mut();
    let mut stmt: SqlHandle = std::ptr::null_mut();
    let sentinel: i16 = -12345;

    // Width-agnostic convenience wrappers around the wide entrypoint.
    let attribute = |statement: SqlHandle,
                     column: u16,
                     field: u16,
                     character: *mut u16,
                     buffer_length: i16,
                     string_length: *mut i16,
                     numeric: *mut isize| {
        // SAFETY: forwarded from the caller; the driver guards null pointers.
        unsafe {
            col_attribute_w(
                statement,
                column,
                field,
                character.cast(),
                buffer_length,
                string_length,
                numeric,
            )
        }
    };
    let numeric = |statement: SqlHandle, column: u16, field: u16| -> isize {
        let mut value: isize = isize::MIN;
        assert_eq!(
            attribute(
                statement,
                column,
                field,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                &mut value,
            ),
            SQL_SUCCESS
        );
        value
    };
    let character = |statement: SqlHandle,
                     column: u16,
                     field: u16,
                     buffer_length: i16|
     -> (i16, [u16; 64], i16) {
        let mut buffer = [0xABCDu16; 64];
        let mut length: i16 = sentinel;
        let return_code = attribute(
            statement,
            column,
            field,
            buffer.as_mut_ptr(),
            buffer_length,
            &mut length,
            std::ptr::null_mut(),
        );
        (return_code, buffer, length)
    };
    let no_diagnostic = |statement: SqlHandle| {
        let mut state = [0u8; 6];
        let mut native_error: i32 = 0;
        let mut message = [0u8; 64];
        let mut message_length: i16 = 0;
        // SAFETY: buffers are sized for the call.
        assert_eq!(
            unsafe {
                get_diag_rec(
                    SQL_HANDLE_STMT,
                    statement,
                    1,
                    state.as_mut_ptr(),
                    &mut native_error,
                    message.as_mut_ptr(),
                    message.len() as i16,
                    &mut message_length,
                )
            },
            SQL_NO_DATA
        );
    };

    // SAFETY: the driver owns whatever it allocates and we free it below.
    unsafe {
        assert_eq!(
            alloc(SQL_HANDLE_ENV, std::ptr::null_mut(), &mut env),
            SQL_SUCCESS
        );
        assert_eq!(
            set_env_attr(env, SQL_ATTR_ODBC_VERSION, 3usize as *mut c_void, 0),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_DBC, env, &mut dbc), SQL_SUCCESS);

        let mut input = b"DSN=mock;\0".to_vec();
        let mut output = [0u8; 128];
        let mut output_length: i16 = 0;
        assert_eq!(
            driver_connect(
                dbc,
                std::ptr::null_mut(),
                input.as_mut_ptr(),
                -3,
                output.as_mut_ptr(),
                output.len() as i16,
                &mut output_length,
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut stmt), SQL_SUCCESS);

        // 1. Before any execution the call is a function-sequence error, even
        // for the count.
        assert_eq!(
            attribute(
                stmt,
                1,
                SQL_DESC_CONCISE_TYPE,
                std::ptr::null_mut(),
                64,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY010"
        );
        assert_eq!(
            attribute(
                stmt,
                99,
                SQL_DESC_COUNT,
                std::ptr::null_mut(),
                -1,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY010"
        );

        // 2. The INTEGER and WVARCHAR columns expose the captured numeric core
        // and informational fields.
        let mut select = b"select customer_id, name from customers order by customer_id\0".to_vec();
        assert_eq!(exec_direct(stmt, select.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(numeric(stmt, 1, SQL_DESC_CONCISE_TYPE), 4);
        assert_eq!(numeric(stmt, 1, SQL_DESC_TYPE), 4);
        assert_eq!(numeric(stmt, 1, SQL_DESC_NULLABLE), 0);
        assert_eq!(numeric(stmt, 1, SQL_DESC_PRECISION), 10);
        assert_eq!(numeric(stmt, 1, SQL_COLUMN_PRECISION), 10);
        assert_eq!(numeric(stmt, 1, SQL_DESC_SCALE), 0);
        assert_eq!(numeric(stmt, 1, SQL_COLUMN_SCALE), 0);
        assert_eq!(numeric(stmt, 1, SQL_DESC_LENGTH), 10);
        assert_eq!(numeric(stmt, 1, SQL_COLUMN_LENGTH), 4);
        assert_eq!(numeric(stmt, 1, SQL_DESC_OCTET_LENGTH), 4);
        assert_eq!(numeric(stmt, 1, SQL_DESC_DISPLAY_SIZE), 11);
        assert_eq!(numeric(stmt, 1, SQL_DESC_UNSIGNED), 0);
        assert_eq!(numeric(stmt, 1, SQL_DESC_UPDATABLE), 2);
        assert_eq!(numeric(stmt, 1, SQL_DESC_SEARCHABLE), 2);
        assert_eq!(numeric(stmt, 1, SQL_DESC_CASE_SENSITIVE), 0);
        assert_eq!(numeric(stmt, 1, SQL_DESC_AUTO_UNIQUE_VALUE), 0);
        assert_eq!(numeric(stmt, 1, SQL_DESC_NUM_PREC_RADIX), 10);
        assert_eq!(numeric(stmt, 1, SQL_DESC_FIXED_PREC_SCALE), 0);
        assert_eq!(numeric(stmt, 1, SQL_DESC_UNNAMED), 0);
        assert_eq!(numeric(stmt, 2, SQL_DESC_CONCISE_TYPE), -9);
        assert_eq!(numeric(stmt, 2, SQL_DESC_PRECISION), 64);
        assert_eq!(numeric(stmt, 2, SQL_DESC_LENGTH), 64);
        assert_eq!(numeric(stmt, 2, SQL_COLUMN_LENGTH), 128);
        assert_eq!(numeric(stmt, 2, SQL_DESC_OCTET_LENGTH), 128);
        assert_eq!(numeric(stmt, 2, SQL_DESC_DISPLAY_SIZE), 64);
        assert_eq!(numeric(stmt, 2, SQL_DESC_UNSIGNED), 1);
        assert_eq!(numeric(stmt, 2, SQL_DESC_SEARCHABLE), 3);
        assert_eq!(numeric(stmt, 2, SQL_DESC_NUM_PREC_RADIX), 0);

        // 3. COUNT ignores the column, the buffer length, and the character
        // pointer; a null numeric output is tolerated.
        let mut count: isize = 0;
        assert_eq!(
            attribute(
                stmt,
                99,
                SQL_DESC_COUNT,
                std::ptr::null_mut(),
                -1,
                std::ptr::null_mut(),
                &mut count,
            ),
            SQL_SUCCESS
        );
        assert_eq!(count, 2);
        assert_eq!(
            attribute(
                stmt,
                99,
                SQL_DESC_COUNT,
                std::ptr::null_mut(),
                -1,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );

        // 4. NAME reports bytes in the wide form and bytes in the ANSI form.
        let (code, buffer, length) = character(stmt, 1, SQL_DESC_NAME, 64);
        assert_eq!(code, SQL_SUCCESS);
        assert_eq!(length, 22);
        assert_eq!(&buffer[..12], wide("customer_id").as_slice());
        let mut ansi_name = [0u8; 64];
        let mut ansi_length: i16 = sentinel;
        assert_eq!(
            col_attribute(
                stmt,
                1,
                SQL_DESC_NAME,
                ansi_name.as_mut_ptr().cast(),
                ansi_name.len() as i16,
                &mut ansi_length,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(ansi_length, 11);
        assert_eq!(&ansi_name[..12], b"customer_id\0");

        // 5. Character fields report byte lengths; the source names are empty.
        let (code, buffer, length) = character(stmt, 1, SQL_DESC_TYPE_NAME, 64);
        assert_eq!(code, SQL_SUCCESS);
        assert_eq!(length, 6);
        assert_eq!(&buffer[..4], wide("int").as_slice());
        let (code, buffer, length) = character(stmt, 2, SQL_DESC_TYPE_NAME, 64);
        assert_eq!(code, SQL_SUCCESS);
        assert_eq!(length, 16);
        assert_eq!(&buffer[..9], wide("nvarchar").as_slice());
        let (code, buffer, length) = character(stmt, 2, SQL_DESC_LITERAL_PREFIX, 64);
        assert_eq!(code, SQL_SUCCESS);
        assert_eq!(length, 4);
        assert_eq!(&buffer[..3], wide("N'").as_slice());
        let (code, buffer, length) = character(stmt, 2, SQL_DESC_LITERAL_SUFFIX, 64);
        assert_eq!(code, SQL_SUCCESS);
        assert_eq!(length, 2);
        assert_eq!(&buffer[..2], wide("'").as_slice());
        let (code, buffer, length) = character(stmt, 1, SQL_DESC_LABEL, 64);
        assert_eq!(code, SQL_SUCCESS);
        assert_eq!(length, 22);
        assert_eq!(&buffer[..12], wide("customer_id").as_slice());
        for field in [
            SQL_DESC_TABLE_NAME,
            SQL_DESC_BASE_COLUMN_NAME,
            SQL_DESC_BASE_TABLE_NAME,
            SQL_DESC_SCHEMA_NAME,
            SQL_DESC_CATALOG_NAME,
        ] {
            let (code, buffer, length) = character(stmt, 1, field, 64);
            assert_eq!(code, SQL_SUCCESS, "field {field}");
            assert_eq!(length, 0, "field {field}");
            assert_eq!(buffer[0], 0, "field {field}");
        }

        // 6. A prepared DECIMAL IRD reports its numeric fields and count 1.
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        let mut prepared = b"select credit_limit from customers order by customer_id\0".to_vec();
        assert_eq!(prepare(stmt, prepared.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(numeric(stmt, 1, SQL_DESC_CONCISE_TYPE), 3);
        assert_eq!(numeric(stmt, 1, SQL_DESC_TYPE), 3);
        assert_eq!(numeric(stmt, 1, SQL_DESC_PRECISION), 10);
        assert_eq!(numeric(stmt, 1, SQL_DESC_SCALE), 2);
        assert_eq!(numeric(stmt, 1, SQL_DESC_LENGTH), 10);
        assert_eq!(numeric(stmt, 1, SQL_DESC_OCTET_LENGTH), 12);
        assert_eq!(
            attribute(
                stmt,
                99,
                SQL_DESC_COUNT,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                &mut count,
            ),
            SQL_SUCCESS
        );
        assert_eq!(count, 1);
        let (code, buffer, length) = character(stmt, 1, SQL_DESC_NAME, 64);
        assert_eq!(code, SQL_SUCCESS);
        assert_eq!(length, 24);
        assert_eq!(&buffer[..13], wide("credit_limit").as_slice());

        // 7. Six bytes keeps `cu` + NUL and warns with the full byte count.
        assert_eq!(exec_direct(stmt, select.as_mut_ptr(), -3), SQL_SUCCESS);
        let (code, buffer, length) = character(stmt, 1, SQL_DESC_NAME, 6);
        assert_eq!(code, SQL_SUCCESS_WITH_INFO);
        assert_eq!(length, 22);
        assert_eq!(&buffer[..3], &[b'c' as u16, b'u' as u16, 0]);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"01004"
        );

        // 8. Twenty-two bytes truncates to ten units; 24 fits and clears the
        // prior warning.
        let (code, buffer, length) = character(stmt, 1, SQL_DESC_NAME, 22);
        assert_eq!(code, SQL_SUCCESS_WITH_INFO);
        assert_eq!(length, 22);
        assert_eq!(&buffer[..11], wide("customer_i").as_slice());
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"01004"
        );
        let (code, buffer, length) = character(stmt, 1, SQL_DESC_NAME, 24);
        assert_eq!(code, SQL_SUCCESS);
        assert_eq!(length, 22);
        assert_eq!(&buffer[..12], wide("customer_id").as_slice());
        no_diagnostic(stmt);

        // 9. A zero length leaves the buffer untouched and succeeds.
        let (code, buffer, length) = character(stmt, 1, SQL_DESC_NAME, 0);
        assert_eq!(code, SQL_SUCCESS);
        assert_eq!(length, 22);
        assert!(buffer.iter().all(|&unit| unit == 0xABCD));
        no_diagnostic(stmt);

        // 10. A negative character buffer length is HY090 with nothing written.
        let (code, buffer, length) = character(stmt, 1, SQL_DESC_NAME, -2);
        assert_eq!(code, SQL_ERROR);
        assert_eq!(length, sentinel);
        assert!(buffer.iter().all(|&unit| unit == 0xABCD));
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY090"
        );

        // 11. An odd byte length is HY090 with nothing written.
        let (code, buffer, length) = character(stmt, 1, SQL_DESC_NAME, 7);
        assert_eq!(code, SQL_ERROR);
        assert_eq!(length, sentinel);
        assert!(buffer.iter().all(|&unit| unit == 0xABCD));
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY090"
        );

        // 12. A numeric field ignores the character arguments entirely.
        let mut value: isize = 0;
        assert_eq!(
            attribute(
                stmt,
                1,
                SQL_DESC_CONCISE_TYPE,
                std::ptr::null_mut(),
                -2,
                std::ptr::null_mut(),
                &mut value,
            ),
            SQL_SUCCESS
        );
        assert_eq!(value, 4);

        // 13. The field check precedes the buffer length.
        assert_eq!(
            attribute(
                stmt,
                1,
                9999,
                std::ptr::null_mut(),
                -2,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY091"
        );

        // 14. The column index precedes both the field and the buffer length.
        assert_eq!(
            attribute(
                stmt,
                3,
                9999,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"07009"
        );
        assert_eq!(
            attribute(
                stmt,
                3,
                SQL_DESC_NAME,
                std::ptr::null_mut(),
                -2,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"07009"
        );
        assert_eq!(
            attribute(
                stmt,
                0,
                SQL_DESC_NAME,
                std::ptr::null_mut(),
                64,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"07009"
        );

        // 15. A non-query reports count 0 and 07005 before the index check.
        let mut non_query = b"set nocount on\0".to_vec();
        assert_eq!(exec_direct(stmt, non_query.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(
            attribute(
                stmt,
                99,
                SQL_DESC_COUNT,
                std::ptr::null_mut(),
                -1,
                std::ptr::null_mut(),
                &mut count,
            ),
            SQL_SUCCESS
        );
        assert_eq!(count, 0);
        for column in [1, 3] {
            assert_eq!(
                attribute(
                    stmt,
                    column,
                    SQL_DESC_CONCISE_TYPE,
                    std::ptr::null_mut(),
                    0,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                ),
                SQL_ERROR
            );
            assert_eq!(
                diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
                *b"07005"
            );
        }

        // 16. Null output pointers are independently tolerated.
        assert_eq!(exec_direct(stmt, select.as_mut_ptr(), -3), SQL_SUCCESS);
        let mut text = [0xABCDu16; 64];
        assert_eq!(
            attribute(
                stmt,
                1,
                SQL_DESC_NAME,
                text.as_mut_ptr(),
                64,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(&text[..12], wide("customer_id").as_slice());
        let mut length: i16 = sentinel;
        assert_eq!(
            attribute(
                stmt,
                1,
                SQL_DESC_NAME,
                std::ptr::null_mut(),
                64,
                &mut length,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(length, 22);
        assert_eq!(
            attribute(
                stmt,
                1,
                SQL_DESC_CONCISE_TYPE,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );

        // 17. A closed cursor discards the IRD for both close paths.
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        assert_eq!(
            attribute(
                stmt,
                1,
                SQL_DESC_CONCISE_TYPE,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY010"
        );
        assert_eq!(exec_direct(stmt, select.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(free_stmt(stmt, SQL_CLOSE), SQL_SUCCESS);
        assert_eq!(
            attribute(
                stmt,
                1,
                SQL_DESC_CONCISE_TYPE,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY010"
        );

        // 18. Null, wrong-type, freed, and post-disconnect handles are invalid.
        assert_eq!(
            attribute(
                std::ptr::null_mut(),
                1,
                SQL_DESC_CONCISE_TYPE,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            ),
            SQL_INVALID_HANDLE
        );
        assert_eq!(
            attribute(
                dbc,
                1,
                SQL_DESC_CONCISE_TYPE,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            ),
            SQL_INVALID_HANDLE
        );
        let mut freed_stmt: SqlHandle = std::ptr::null_mut();
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut freed_stmt), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_STMT, freed_stmt), SQL_SUCCESS);
        assert_eq!(
            attribute(
                freed_stmt,
                1,
                SQL_DESC_CONCISE_TYPE,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            ),
            SQL_INVALID_HANDLE
        );
        assert_eq!(disconnect(dbc), SQL_SUCCESS);
        assert_eq!(
            attribute(
                stmt,
                1,
                SQL_DESC_CONCISE_TYPE,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            ),
            SQL_INVALID_HANDLE
        );

        // SQLDisconnect invalidated the live statement handles, so only the
        // connection and environment remain to free.
        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }

    env_guard.remove("FLEX_ODBC_CONFIG");
}

#[test]
fn close_cursor_follows_the_captured_states() {
    let mock = mock_sidecar_path();
    assert!(
        mock.is_file(),
        "mock sidecar is not built at {}; run `cargo build -p flex-odbc-test-harness`",
        mock.display()
    );

    let temp = tempfile::tempdir().expect("tempdir");
    let config = temp.path().join("driver.properties");
    std::fs::write(
        &config,
        format!(
            "implementation.cmd=\"{}\"\nprotocol.type=protobuf\nipc.mode=pipe\n",
            mock.display()
        ),
    )
    .expect("write driver.properties");

    // SAFETY: the config-using tests are serialized by CONFIG_ENV_LOCK.
    let _env_lock = CONFIG_ENV_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let env_guard = EnvGuard::new();
    env_guard.set("FLEX_ODBC_CONFIG", &config);

    let library = library();

    // SAFETY: symbols resolved with the signatures the driver exports.
    let alloc: Symbol<'_, AllocHandleFn> =
        unsafe { library.get(b"SQLAllocHandle\0") }.expect("SQLAllocHandle");
    let free: Symbol<'_, FreeHandleFn> =
        unsafe { library.get(b"SQLFreeHandle\0") }.expect("SQLFreeHandle");
    let set_env_attr: Symbol<'_, SetEnvAttrFn> =
        unsafe { library.get(b"SQLSetEnvAttr\0") }.expect("SQLSetEnvAttr");
    let get_diag_rec: Symbol<'_, GetDiagRecFn> =
        unsafe { library.get(b"SQLGetDiagRec\0") }.expect("SQLGetDiagRec");
    let driver_connect: Symbol<'_, DriverConnectFn> =
        unsafe { library.get(b"SQLDriverConnect\0") }.expect("SQLDriverConnect");
    let disconnect: Symbol<'_, DisconnectFn> =
        unsafe { library.get(b"SQLDisconnect\0") }.expect("SQLDisconnect");
    let exec_direct: Symbol<'_, ExecDirectFn> =
        unsafe { library.get(b"SQLExecDirect\0") }.expect("SQLExecDirect");
    let close_cursor: Symbol<'_, CloseCursorFn> =
        unsafe { library.get(b"SQLCloseCursor\0") }.expect("SQLCloseCursor");

    let mut env: SqlHandle = std::ptr::null_mut();
    let mut dbc: SqlHandle = std::ptr::null_mut();
    let mut stmt: SqlHandle = std::ptr::null_mut();

    // SAFETY: the driver owns whatever it allocates and we free it below.
    unsafe {
        assert_eq!(
            alloc(SQL_HANDLE_ENV, std::ptr::null_mut(), &mut env),
            SQL_SUCCESS
        );
        assert_eq!(
            set_env_attr(env, SQL_ATTR_ODBC_VERSION, 3usize as *mut c_void, 0),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_DBC, env, &mut dbc), SQL_SUCCESS);

        let mut input = b"DSN=mock;\0".to_vec();
        let mut output = [0u8; 128];
        let mut output_length: i16 = 0;
        assert_eq!(
            driver_connect(
                dbc,
                std::ptr::null_mut(),
                input.as_mut_ptr(),
                -3,
                output.as_mut_ptr(),
                output.len() as i16,
                &mut output_length,
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut stmt), SQL_SUCCESS);

        // No cursor has been opened: SQLCloseCursor is 24000, unlike
        // SQLFreeStmt(SQL_CLOSE), which succeeds with no cursor.
        assert_eq!(close_cursor(stmt), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"24000"
        );

        // Executing opens the cursor; close succeeds and discards it, so a
        // second close is an invalid cursor state.
        let mut text = b"select customer_id from customers order by customer_id\0".to_vec();
        assert_eq!(exec_direct(stmt, text.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        assert_eq!(close_cursor(stmt), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"24000"
        );

        // A closed statement is still executable and opens a new cursor.
        assert_eq!(exec_direct(stmt, text.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // SQLDisconnect invalidates the connection's live statements (D1).
        assert_eq!(disconnect(dbc), SQL_SUCCESS);
        assert_eq!(close_cursor(stmt), SQL_INVALID_HANDLE);

        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }

    env_guard.remove("FLEX_ODBC_CONFIG");
}

#[test]
fn descriptor_handles_follow_the_captured_states() {
    let mock = mock_sidecar_path();
    assert!(
        mock.is_file(),
        "mock sidecar is not built at {}; run `cargo build -p flex-odbc-test-harness`",
        mock.display()
    );

    let temp = tempfile::tempdir().expect("tempdir");
    let config = temp.path().join("driver.properties");
    std::fs::write(
        &config,
        format!(
            "implementation.cmd=\"{}\"\nprotocol.type=protobuf\nipc.mode=pipe\n",
            mock.display()
        ),
    )
    .expect("write driver.properties");

    // SAFETY: the config-using tests are serialized by CONFIG_ENV_LOCK.
    let _env_lock = CONFIG_ENV_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let env_guard = EnvGuard::new();
    env_guard.set("FLEX_ODBC_CONFIG", &config);

    let library = library();

    // SAFETY: symbols resolved with the signatures the driver exports.
    let alloc: Symbol<'_, AllocHandleFn> =
        unsafe { library.get(b"SQLAllocHandle\0") }.expect("SQLAllocHandle");
    let free: Symbol<'_, FreeHandleFn> =
        unsafe { library.get(b"SQLFreeHandle\0") }.expect("SQLFreeHandle");
    let set_env_attr: Symbol<'_, SetEnvAttrFn> =
        unsafe { library.get(b"SQLSetEnvAttr\0") }.expect("SQLSetEnvAttr");
    let get_diag_rec: Symbol<'_, GetDiagRecFn> =
        unsafe { library.get(b"SQLGetDiagRec\0") }.expect("SQLGetDiagRec");
    let driver_connect: Symbol<'_, DriverConnectFn> =
        unsafe { library.get(b"SQLDriverConnect\0") }.expect("SQLDriverConnect");
    let disconnect: Symbol<'_, DisconnectFn> =
        unsafe { library.get(b"SQLDisconnect\0") }.expect("SQLDisconnect");

    let mut env: SqlHandle = std::ptr::null_mut();
    let mut dbc: SqlHandle = std::ptr::null_mut();
    let mut desc: SqlHandle = std::ptr::null_mut();

    // SAFETY: the driver owns whatever it allocates and we free it below.
    unsafe {
        assert_eq!(
            alloc(SQL_HANDLE_ENV, std::ptr::null_mut(), &mut env),
            SQL_SUCCESS
        );
        assert_eq!(
            set_env_attr(env, SQL_ATTR_ODBC_VERSION, 3usize as *mut c_void, 0),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_DBC, env, &mut dbc), SQL_SUCCESS);

        // A connection that is allocated but not open cannot allocate a
        // descriptor; the diagnostic belongs on the DBC.
        assert_eq!(alloc(SQL_HANDLE_DESC, dbc, &mut desc), SQL_ERROR);
        assert!(desc.is_null());
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            *b"08003"
        );

        let mut input = b"DSN=mock;\0".to_vec();
        let mut output = [0u8; 128];
        let mut output_length: i16 = 0;
        assert_eq!(
            driver_connect(
                dbc,
                std::ptr::null_mut(),
                input.as_mut_ptr(),
                -3,
                output.as_mut_ptr(),
                output.len() as i16,
                &mut output_length,
                0,
            ),
            SQL_SUCCESS
        );

        assert_eq!(alloc(SQL_HANDLE_DESC, dbc, &mut desc), SQL_SUCCESS);
        assert!(!desc.is_null());

        // A live descriptor is a subsidiary handle: the connection cannot be
        // freed until it is released.
        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            *b"HY010"
        );

        // A descriptor handle type cannot name a connection handle.
        assert_eq!(free(SQL_HANDLE_DESC, dbc), SQL_INVALID_HANDLE);

        assert_eq!(free(SQL_HANDLE_DESC, desc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_DESC, desc), SQL_INVALID_HANDLE);

        // SQLDisconnect drops descriptors with statements; the stale token is
        // invalid afterwards.
        assert_eq!(alloc(SQL_HANDLE_DESC, dbc, &mut desc), SQL_SUCCESS);
        assert_eq!(disconnect(dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_DESC, desc), SQL_INVALID_HANDLE);

        // Allocation after disconnect is 08003, on the still-allocated DBC.
        assert_eq!(alloc(SQL_HANDLE_DESC, dbc, &mut desc), SQL_ERROR);
        assert!(desc.is_null());
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            *b"08003"
        );

        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }

    env_guard.remove("FLEX_ODBC_CONFIG");
}

/// Column binding through the real DLL: a bound fetch writes the application
/// buffer and indicator, and bind failures leave the earlier binding alone.
#[test]
fn bind_col_through_the_dll() {
    let mock = mock_sidecar_path();
    assert!(
        mock.is_file(),
        "mock sidecar is not built at {}; run `cargo build -p flex-odbc-test-harness`",
        mock.display()
    );

    let temp = tempfile::tempdir().expect("tempdir");
    let config = temp.path().join("driver.properties");
    std::fs::write(
        &config,
        format!(
            "implementation.cmd=\"{}\"\nprotocol.type=protobuf\nipc.mode=pipe\n",
            mock.display()
        ),
    )
    .expect("write driver.properties");

    // SAFETY: the config-using tests are serialized by CONFIG_ENV_LOCK.
    let _env_lock = CONFIG_ENV_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let env_guard = EnvGuard::new();
    env_guard.set("FLEX_ODBC_CONFIG", &config);

    let library = library();

    // SAFETY: symbols resolved with the signatures the driver exports.
    let alloc: Symbol<'_, AllocHandleFn> =
        unsafe { library.get(b"SQLAllocHandle\0") }.expect("SQLAllocHandle");
    let free: Symbol<'_, FreeHandleFn> =
        unsafe { library.get(b"SQLFreeHandle\0") }.expect("SQLFreeHandle");
    let set_env_attr: Symbol<'_, SetEnvAttrFn> =
        unsafe { library.get(b"SQLSetEnvAttr\0") }.expect("SQLSetEnvAttr");
    let get_diag_rec: Symbol<'_, GetDiagRecFn> =
        unsafe { library.get(b"SQLGetDiagRec\0") }.expect("SQLGetDiagRec");
    let driver_connect: Symbol<'_, DriverConnectFn> =
        unsafe { library.get(b"SQLDriverConnect\0") }.expect("SQLDriverConnect");
    let exec_direct: Symbol<'_, ExecDirectFn> =
        unsafe { library.get(b"SQLExecDirect\0") }.expect("SQLExecDirect");
    let fetch: Symbol<'_, FetchFn> = unsafe { library.get(b"SQLFetch\0") }.expect("SQLFetch");
    let bind_col: Symbol<'_, BindColFn> =
        unsafe { library.get(b"SQLBindCol\0") }.expect("SQLBindCol");
    let free_stmt: Symbol<'_, FreeStmtFn> =
        unsafe { library.get(b"SQLFreeStmt\0") }.expect("SQLFreeStmt");

    let mut env: SqlHandle = std::ptr::null_mut();
    let mut dbc: SqlHandle = std::ptr::null_mut();
    let mut stmt: SqlHandle = std::ptr::null_mut();
    let mut data = [0xAAu8; 64];
    let mut indicator: isize = 77;

    // SAFETY: the driver owns whatever it allocates and we free it below.
    unsafe {
        assert_eq!(
            alloc(SQL_HANDLE_ENV, std::ptr::null_mut(), &mut env),
            SQL_SUCCESS
        );
        assert_eq!(
            set_env_attr(env, SQL_ATTR_ODBC_VERSION, 3usize as *mut c_void, 0),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_DBC, env, &mut dbc), SQL_SUCCESS);

        let mut input = b"DSN=mock;\0".to_vec();
        let mut output = [0u8; 128];
        let mut output_length: i16 = 0;
        assert_eq!(
            driver_connect(
                dbc,
                std::ptr::null_mut(),
                input.as_mut_ptr(),
                -3,
                output.as_mut_ptr(),
                output.len() as i16,
                &mut output_length,
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut stmt), SQL_SUCCESS);

        let mut text = b"select name from customers order by customer_id\0".to_vec();
        assert_eq!(exec_direct(stmt, text.as_mut_ptr(), -3), SQL_SUCCESS);

        // Bind column 1 as ANSI text; the fetch writes "Alice" and its byte
        // length.
        assert_eq!(
            bind_col(
                stmt,
                1,
                SQL_C_CHAR,
                data.as_mut_ptr().cast(),
                data.len() as isize,
                &mut indicator,
            ),
            SQL_SUCCESS
        );
        assert_eq!(fetch(stmt), SQL_SUCCESS);
        assert_eq!(indicator, 5);
        assert_eq!(&data[..6], b"Alice\0");

        // A bind past the one-column result is 07009 and leaves the binding
        // alone; an unknown C target is HY003.
        assert_eq!(
            bind_col(
                stmt,
                2,
                SQL_C_CHAR,
                data.as_mut_ptr().cast(),
                data.len() as isize,
                &mut indicator,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"07009"
        );
        assert_eq!(
            bind_col(
                stmt,
                1,
                9999,
                data.as_mut_ptr().cast(),
                data.len() as isize,
                &mut indicator,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY003"
        );

        // A null target unbinds; the next fetch succeeds without writing.
        assert_eq!(
            bind_col(
                stmt,
                1,
                SQL_C_CHAR,
                std::ptr::null_mut(),
                data.len() as isize,
                &mut indicator,
            ),
            SQL_SUCCESS
        );
        data = [0xAAu8; 64];
        indicator = 77;
        assert_eq!(fetch(stmt), SQL_SUCCESS);
        assert_eq!(indicator, 77);
        assert_eq!(data, [0xAAu8; 64]);

        // SQLFreeStmt(SQL_UNBIND) succeeds with nothing bound.
        assert_eq!(free_stmt(stmt, SQL_UNBIND), SQL_SUCCESS);

        assert_eq!(free(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }

    env_guard.remove("FLEX_ODBC_CONFIG");
}

#[test]
fn get_info_through_the_dll() {
    let mock = mock_sidecar_path();
    assert!(
        mock.is_file(),
        "mock sidecar is not built at {}; run `cargo build -p flex-odbc-test-harness`",
        mock.display()
    );

    let temp = tempfile::tempdir().expect("tempdir");
    let config = temp.path().join("driver.properties");
    std::fs::write(
        &config,
        format!(
            "implementation.cmd=\"{}\"\nprotocol.type=protobuf\nipc.mode=pipe\n",
            mock.display()
        ),
    )
    .expect("write driver.properties");

    // SAFETY: the config-using tests are serialized by CONFIG_ENV_LOCK.
    let _env_lock = CONFIG_ENV_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let env_guard = EnvGuard::new();
    env_guard.set("FLEX_ODBC_CONFIG", &config);

    let library = library();

    // SAFETY: symbols resolved with the signatures the driver exports.
    let alloc: Symbol<'_, AllocHandleFn> =
        unsafe { library.get(b"SQLAllocHandle\0") }.expect("SQLAllocHandle");
    let free: Symbol<'_, FreeHandleFn> =
        unsafe { library.get(b"SQLFreeHandle\0") }.expect("SQLFreeHandle");
    let set_env_attr: Symbol<'_, SetEnvAttrFn> =
        unsafe { library.get(b"SQLSetEnvAttr\0") }.expect("SQLSetEnvAttr");
    let get_diag_rec: Symbol<'_, GetDiagRecFn> =
        unsafe { library.get(b"SQLGetDiagRec\0") }.expect("SQLGetDiagRec");
    let driver_connect: Symbol<'_, DriverConnectFn> =
        unsafe { library.get(b"SQLDriverConnect\0") }.expect("SQLDriverConnect");
    let get_info: Symbol<'_, GetInfoFn> =
        unsafe { library.get(b"SQLGetInfo\0") }.expect("SQLGetInfo");

    let mut env: SqlHandle = std::ptr::null_mut();
    let mut dbc: SqlHandle = std::ptr::null_mut();
    let mut name = [0u8; 64];
    let mut numeric = [0u8; 8];
    let mut length: i16 = -1;

    // SAFETY: the driver owns whatever it allocates and we free it below.
    unsafe {
        assert_eq!(
            alloc(SQL_HANDLE_ENV, std::ptr::null_mut(), &mut env),
            SQL_SUCCESS
        );
        assert_eq!(
            set_env_attr(env, SQL_ATTR_ODBC_VERSION, 3usize as *mut c_void, 0),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_DBC, env, &mut dbc), SQL_SUCCESS);

        // Host-owned values are available on an allocated-but-unconnected DBC
        // (the DM classification probe); forwarded values still require a
        // connection.
        assert_eq!(
            get_info(
                dbc,
                6,
                name.as_mut_ptr().cast(),
                name.len() as i16,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(length, 13);
        assert_eq!(&name[..13], b"flex_odbc.dll");
        assert_eq!(
            get_info(
                dbc,
                17,
                name.as_mut_ptr().cast(),
                name.len() as i16,
                &mut length,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            *b"08003"
        );

        let mut input = b"DSN=mock;\0".to_vec();
        let mut output = [0u8; 128];
        let mut output_length: i16 = 0;
        assert_eq!(
            driver_connect(
                dbc,
                std::ptr::null_mut(),
                input.as_mut_ptr(),
                -3,
                output.as_mut_ptr(),
                output.len() as i16,
                &mut output_length,
                0,
            ),
            SQL_SUCCESS
        );

        // SQL_DRIVER_NAME is the DLL name with an ANSI byte length.
        assert_eq!(
            get_info(
                dbc,
                6,
                name.as_mut_ptr().cast(),
                name.len() as i16,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(length, 13);
        assert_eq!(&name[..13], b"flex_odbc.dll");
        assert_eq!(name[13], 0);

        // SQL_MAX_CONCURRENT_ACTIVITIES (InfoType 1) is a SQLUSMALLINT;
        // BufferLength is ignored.
        assert_eq!(
            get_info(dbc, 1, numeric.as_mut_ptr().cast(), 0, &mut length),
            SQL_SUCCESS
        );
        assert_eq!(length, 2);
        assert_eq!(&numeric[..2], &1u16.to_le_bytes());

        // SQL_GETDATA_EXTENSIONS (InfoType 81) is an SQLUINTEGER bitmask.
        assert_eq!(
            get_info(dbc, 81, numeric.as_mut_ptr().cast(), 0, &mut length),
            SQL_SUCCESS
        );
        assert_eq!(length, 4);
        assert_eq!(&numeric[..4], &3u32.to_le_bytes());

        // SQL_DBMS_NAME is forwarded to the sidecar.
        assert_eq!(
            get_info(
                dbc,
                17,
                name.as_mut_ptr().cast(),
                name.len() as i16,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(length, 20);
        assert_eq!(&name[..20], b"Microsoft SQL Server");

        // Truncation keeps BufferLength - 1 bytes, terminates, and reports
        // 01004 with the untruncated length.
        let mut small = [0u8; 4];
        assert_eq!(
            get_info(
                dbc,
                6,
                small.as_mut_ptr().cast(),
                small.len() as i16,
                &mut length,
            ),
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(length, 13);
        assert_eq!(&small, b"fle\0");
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            *b"01004"
        );

        // A null InfoValuePtr and a zero-length buffer both report the length
        // without writing text.
        assert_eq!(
            get_info(dbc, 6, std::ptr::null_mut(), name.len() as i16, &mut length),
            SQL_SUCCESS
        );
        assert_eq!(length, 13);
        assert_eq!(
            get_info(dbc, 6, name.as_mut_ptr().cast(), 0, &mut length,),
            SQL_SUCCESS
        );
        assert_eq!(length, 13);

        // Unimplemented information types are HYC00; a negative buffer length
        // is HY090.
        assert_eq!(
            get_info(
                dbc,
                9999,
                name.as_mut_ptr().cast(),
                name.len() as i16,
                &mut length,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            *b"HYC00"
        );
        assert_eq!(
            get_info(dbc, 6, name.as_mut_ptr().cast(), -1, &mut length),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            *b"HY090"
        );

        // Disconnecting makes the call 08003.
        assert_eq!(
            {
                let disconnect: Symbol<'_, DisconnectFn> =
                    library.get(b"SQLDisconnect\0").expect("SQLDisconnect");
                disconnect(dbc)
            },
            SQL_SUCCESS
        );
        assert_eq!(
            get_info(
                dbc,
                6,
                name.as_mut_ptr().cast(),
                name.len() as i16,
                &mut length,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            *b"08003"
        );

        // A null connection handle is invalid.
        assert_eq!(
            get_info(
                std::ptr::null_mut(),
                6,
                name.as_mut_ptr().cast(),
                name.len() as i16,
                &mut length,
            ),
            SQL_INVALID_HANDLE
        );

        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }

    env_guard.remove("FLEX_ODBC_CONFIG");
}

/// `SQLGetInfoW` through the real DLL: UTF-16LE character values with a
/// byte-counted, even `BufferLength`, ANSI-ABI numeric values, truncation with
/// a posted `01004`, and the wide-only `HY090` even rule.
#[test]
fn get_info_w_through_the_dll() {
    let mock = mock_sidecar_path();
    assert!(
        mock.is_file(),
        "mock sidecar is not built at {}; run `cargo build -p flex-odbc-test-harness`",
        mock.display()
    );

    let temp = tempfile::tempdir().expect("tempdir");
    let config = temp.path().join("driver.properties");
    std::fs::write(
        &config,
        format!(
            "implementation.cmd=\"{}\"\nprotocol.type=protobuf\nipc.mode=pipe\n",
            mock.display()
        ),
    )
    .expect("write driver.properties");

    // SAFETY: the config-using tests are serialized by CONFIG_ENV_LOCK.
    let _env_lock = CONFIG_ENV_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let env_guard = EnvGuard::new();
    env_guard.set("FLEX_ODBC_CONFIG", &config);

    let library = library();

    // SAFETY: symbols resolved with the signatures the driver exports.
    let alloc: Symbol<'_, AllocHandleFn> =
        unsafe { library.get(b"SQLAllocHandle\0") }.expect("SQLAllocHandle");
    let free: Symbol<'_, FreeHandleFn> =
        unsafe { library.get(b"SQLFreeHandle\0") }.expect("SQLFreeHandle");
    let set_env_attr: Symbol<'_, SetEnvAttrFn> =
        unsafe { library.get(b"SQLSetEnvAttr\0") }.expect("SQLSetEnvAttr");
    let get_diag_rec: Symbol<'_, GetDiagRecFn> =
        unsafe { library.get(b"SQLGetDiagRec\0") }.expect("SQLGetDiagRec");
    let driver_connect: Symbol<'_, DriverConnectFn> =
        unsafe { library.get(b"SQLDriverConnect\0") }.expect("SQLDriverConnect");
    let disconnect: Symbol<'_, DisconnectFn> =
        unsafe { library.get(b"SQLDisconnect\0") }.expect("SQLDisconnect");
    let get_info_w: Symbol<'_, GetInfoFn> =
        unsafe { library.get(b"SQLGetInfoW\0") }.expect("SQLGetInfoW");
    let get_info: Symbol<'_, GetInfoFn> =
        unsafe { library.get(b"SQLGetInfo\0") }.expect("SQLGetInfo");

    // The first diagnostic record's SQLSTATE, or the raw return code when
    // there is no record (`SQL_NO_DATA`).
    let diag_return = |handle: SqlHandle| -> SqlReturn {
        let mut state = [0u8; 6];
        let mut native_error = 0i32;
        let mut message = [0u8; 64];
        let mut diag_length: i16 = 0;
        // SAFETY: buffers are sized for the call.
        unsafe {
            get_diag_rec(
                SQL_HANDLE_DBC,
                handle,
                1,
                state.as_mut_ptr(),
                &mut native_error,
                message.as_mut_ptr(),
                message.len() as i16,
                &mut diag_length,
            )
        }
    };

    let mut env: SqlHandle = std::ptr::null_mut();
    let mut dbc: SqlHandle = std::ptr::null_mut();
    let mut buf = [0xABCDu16; 32];
    let mut length: i16 = -7;

    // SAFETY: the driver owns whatever it allocates and we free it below.
    unsafe {
        assert_eq!(
            alloc(SQL_HANDLE_ENV, std::ptr::null_mut(), &mut env),
            SQL_SUCCESS
        );
        assert_eq!(
            set_env_attr(env, SQL_ATTR_ODBC_VERSION, 3usize as *mut c_void, 0),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_DBC, env, &mut dbc), SQL_SUCCESS);

        // 1. Host-owned values are available on an allocated-but-unconnected
        // DBC (the DM classification probe); forwarded values still require a
        // connection.
        assert_eq!(
            get_info_w(
                dbc,
                6,
                buf.as_mut_ptr().cast(),
                (buf.len() * 2) as i16,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(length, 26);
        assert_eq!(&buf[..14], wide("flex_odbc.dll").as_slice());
        assert_eq!(buf[14], 0xABCD);

        buf = [0xABCDu16; 32];
        length = -7;
        assert_eq!(
            get_info_w(
                dbc,
                17,
                buf.as_mut_ptr().cast(),
                (buf.len() * 2) as i16,
                &mut length,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            *b"08003"
        );
        assert!(buf.iter().all(|&unit| unit == 0xABCD));
        assert_eq!(length, -7);

        let mut input = b"DSN=mock;\0".to_vec();
        let mut output = [0u8; 128];
        let mut output_length: i16 = 0;
        assert_eq!(
            driver_connect(
                dbc,
                std::ptr::null_mut(),
                input.as_mut_ptr(),
                -3,
                output.as_mut_ptr(),
                output.len() as i16,
                &mut output_length,
                0,
            ),
            SQL_SUCCESS
        );

        // 2. SQL_DRIVER_NAME is UTF-16LE and reports a 26-byte length.
        buf = [0xABCDu16; 32];
        assert_eq!(
            get_info_w(
                dbc,
                6,
                buf.as_mut_ptr().cast(),
                (buf.len() * 2) as i16,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(length, 26);
        assert_eq!(&buf[..14], wide("flex_odbc.dll").as_slice());
        assert_eq!(buf[14], 0xABCD);

        // 3. The other host strings widen one byte per unit.
        assert_eq!(
            get_info_w(
                dbc,
                7,
                buf.as_mut_ptr().cast(),
                (buf.len() * 2) as i16,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(length, 20);
        assert_eq!(&buf[..11], wide("00.01.0000").as_slice());

        assert_eq!(
            get_info_w(
                dbc,
                77,
                buf.as_mut_ptr().cast(),
                (buf.len() * 2) as i16,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(length, 10);
        assert_eq!(&buf[..6], wide("03.52").as_slice());

        // 4. SQL_DBMS_NAME/VER are forwarded to the sidecar.
        assert_eq!(
            get_info_w(
                dbc,
                17,
                buf.as_mut_ptr().cast(),
                (buf.len() * 2) as i16,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(length, 40);
        assert_eq!(&buf[..21], wide("Microsoft SQL Server").as_slice());

        assert_eq!(
            get_info_w(
                dbc,
                18,
                buf.as_mut_ptr().cast(),
                (buf.len() * 2) as i16,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(length, 20);
        assert_eq!(&buf[..11], wide("16.00.4245").as_slice());

        // 5. SQLUSMALLINT, and its ODBC 2.0 alias (the same ABI value), keep
        // the ANSI width and ignore BufferLength.
        let mut small_value: u16 = 0;
        let small_ptr = (&mut small_value as *mut u16).cast::<c_void>();
        assert_eq!(get_info_w(dbc, 1, small_ptr, 0, &mut length), SQL_SUCCESS);
        assert_eq!(small_value, 1);
        assert_eq!(length, 2);
        small_value = 0;
        assert_eq!(get_info_w(dbc, 1, small_ptr, 0, &mut length), SQL_SUCCESS);
        assert_eq!(small_value, 1);
        assert_eq!(length, 2);

        // 6. SQLUINTEGER bitmask.
        let mut uint_value: u32 = 0;
        let uint_ptr = (&mut uint_value as *mut u32).cast::<c_void>();
        assert_eq!(get_info_w(dbc, 81, uint_ptr, 0, &mut length), SQL_SUCCESS);
        assert_eq!(uint_value, 3);
        assert_eq!(length, 4);

        // 7. Numeric output ignores a negative, odd, or null destination.
        small_value = 0;
        assert_eq!(get_info_w(dbc, 1, small_ptr, -1, &mut length), SQL_SUCCESS);
        assert_eq!(small_value, 1);
        uint_value = 0;
        assert_eq!(get_info_w(dbc, 81, uint_ptr, 3, &mut length), SQL_SUCCESS);
        assert_eq!(uint_value, 3);
        assert_eq!(
            get_info_w(dbc, 81, std::ptr::null_mut(), 0, &mut length),
            SQL_SUCCESS
        );
        assert_eq!(length, 4);
        assert_eq!(diag_return(dbc), SQL_NO_DATA);

        // 8. A 4-byte buffer keeps one unit plus the NUL and posts 01004.
        let mut small = [0xABCDu16; 4];
        assert_eq!(
            get_info_w(dbc, 6, small.as_mut_ptr().cast(), 4, &mut length),
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(length, 26);
        assert_eq!(&small[..2], &[b'f' as u16, 0]);
        assert_eq!(small[2], 0xABCD);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            *b"01004"
        );

        // 9. 26 bytes truncates to 12 units + NUL; 28 bytes fits and clears
        // the prior record.
        let mut boundary = [0xABCDu16; 14];
        assert_eq!(
            get_info_w(dbc, 6, boundary.as_mut_ptr().cast(), 26, &mut length),
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(length, 26);
        assert_eq!(&boundary[..13], wide("flex_odbc.dl").as_slice());
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            *b"01004"
        );
        boundary = [0xABCDu16; 14];
        assert_eq!(
            get_info_w(dbc, 6, boundary.as_mut_ptr().cast(), 28, &mut length),
            SQL_SUCCESS
        );
        assert_eq!(length, 26);
        assert_eq!(&boundary[..14], wide("flex_odbc.dll").as_slice());
        assert_eq!(diag_return(dbc), SQL_NO_DATA);

        // 10. A 2-byte buffer writes only the NUL unit and warns.
        let mut narrow = [0xABCDu16; 4];
        assert_eq!(
            get_info_w(dbc, 6, narrow.as_mut_ptr().cast(), 2, &mut length),
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(narrow[0], 0);
        assert_eq!(narrow[1], 0xABCD);
        assert_eq!(length, 26);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            *b"01004"
        );

        // 11. A zero buffer length leaves the buffer untouched and succeeds
        // with no record.
        buf = [0xABCDu16; 32];
        assert_eq!(
            get_info_w(dbc, 6, buf.as_mut_ptr().cast(), 0, &mut length),
            SQL_SUCCESS
        );
        assert_eq!(length, 26);
        assert!(buf.iter().all(|&unit| unit == 0xABCD));
        assert_eq!(diag_return(dbc), SQL_NO_DATA);

        // 12. A negative BufferLength on character output is HY090.
        buf = [0xABCDu16; 32];
        length = -7;
        assert_eq!(
            get_info_w(dbc, 6, buf.as_mut_ptr().cast(), -2, &mut length),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            *b"HY090"
        );
        assert!(buf.iter().all(|&unit| unit == 0xABCD));
        assert_eq!(length, -7);

        // 13. The wide-only even rule: an odd byte length is HY090.
        buf = [0xABCDu16; 32];
        length = -7;
        assert_eq!(
            get_info_w(dbc, 6, buf.as_mut_ptr().cast(), 7, &mut length),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            *b"HY090"
        );
        assert!(buf.iter().all(|&unit| unit == 0xABCD));
        assert_eq!(length, -7);

        // 14. A null InfoValuePtr ignores BufferLength and reports the bytes.
        for buffer_length in [26i16, -1, 7] {
            length = -7;
            assert_eq!(
                get_info_w(dbc, 6, std::ptr::null_mut(), buffer_length, &mut length),
                SQL_SUCCESS
            );
            assert_eq!(length, 26);
        }

        // 15. A null StringLengthPtr is tolerated; the text is still written.
        buf = [0xABCDu16; 32];
        assert_eq!(
            get_info_w(
                dbc,
                6,
                buf.as_mut_ptr().cast(),
                (buf.len() * 2) as i16,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(&buf[..14], wide("flex_odbc.dll").as_slice());

        // 16. An unsupported InfoType is HYC00, and type resolution precedes
        // the buffer-length check.
        buf = [0xABCDu16; 32];
        length = -7;
        assert_eq!(
            get_info_w(
                dbc,
                9999,
                buf.as_mut_ptr().cast(),
                (buf.len() * 2) as i16,
                &mut length,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            *b"HYC00"
        );
        assert!(buf.iter().all(|&unit| unit == 0xABCD));
        assert_eq!(length, -7);
        assert_eq!(
            get_info_w(dbc, 9999, buf.as_mut_ptr().cast(), -1, &mut length),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            *b"HYC00"
        );
        assert!(buf.iter().all(|&unit| unit == 0xABCD));
        assert_eq!(length, -7);

        // The ANSI form still reports the byte count, 13, for the same value.
        let mut ansi_name = [0u8; 64];
        let mut ansi_length: i16 = -1;
        assert_eq!(
            get_info(
                dbc,
                6,
                ansi_name.as_mut_ptr().cast(),
                ansi_name.len() as i16,
                &mut ansi_length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(ansi_length, 13);
        assert_eq!(&ansi_name[..13], b"flex_odbc.dll");

        // 17. After SQLDisconnect the DBC is still valid and the call is 08003.
        assert_eq!(disconnect(dbc), SQL_SUCCESS);
        buf = [0xABCDu16; 32];
        length = -7;
        assert_eq!(
            get_info_w(
                dbc,
                6,
                buf.as_mut_ptr().cast(),
                (buf.len() * 2) as i16,
                &mut length,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            *b"08003"
        );
        assert!(buf.iter().all(|&unit| unit == 0xABCD));
        assert_eq!(length, -7);

        // 18. Invalid handles: null, the ENV token, and a freed DBC.
        let mut handle_buf = [0xABCDu16; 32];
        let mut handle_length: i16 = -7;
        assert_eq!(
            get_info_w(
                std::ptr::null_mut(),
                6,
                handle_buf.as_mut_ptr().cast(),
                (handle_buf.len() * 2) as i16,
                &mut handle_length,
            ),
            SQL_INVALID_HANDLE
        );
        assert_eq!(
            get_info_w(
                env,
                6,
                handle_buf.as_mut_ptr().cast(),
                (handle_buf.len() * 2) as i16,
                &mut handle_length,
            ),
            SQL_INVALID_HANDLE
        );
        let mut freed: SqlHandle = std::ptr::null_mut();
        assert_eq!(alloc(SQL_HANDLE_DBC, env, &mut freed), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_DBC, freed), SQL_SUCCESS);
        assert_eq!(
            get_info_w(
                freed,
                6,
                handle_buf.as_mut_ptr().cast(),
                (handle_buf.len() * 2) as i16,
                &mut handle_length,
            ),
            SQL_INVALID_HANDLE
        );
        assert!(handle_buf.iter().all(|&unit| unit == 0xABCD));
        assert_eq!(handle_length, -7);

        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }

    env_guard.remove("FLEX_ODBC_CONFIG");
}

/// `SQLPrepare` through the real DLL: input validation, the prepared-state
/// metadata, and the open-cursor gate.
#[test]
fn prepare_through_the_dll() {
    let mock = mock_sidecar_path();
    assert!(
        mock.is_file(),
        "mock sidecar is not built at {}; run `cargo build -p flex-odbc-test-harness`",
        mock.display()
    );

    let temp = tempfile::tempdir().expect("tempdir");
    let config = temp.path().join("driver.properties");
    std::fs::write(
        &config,
        format!(
            "implementation.cmd=\"{}\"\nprotocol.type=protobuf\nipc.mode=pipe\n",
            mock.display()
        ),
    )
    .expect("write driver.properties");

    // SAFETY: the config-using tests are serialized by CONFIG_ENV_LOCK.
    let _env_lock = CONFIG_ENV_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let env_guard = EnvGuard::new();
    env_guard.set("FLEX_ODBC_CONFIG", &config);

    let library = library();

    // SAFETY: symbols resolved with the signatures the driver exports.
    let alloc: Symbol<'_, AllocHandleFn> =
        unsafe { library.get(b"SQLAllocHandle\0") }.expect("SQLAllocHandle");
    let free: Symbol<'_, FreeHandleFn> =
        unsafe { library.get(b"SQLFreeHandle\0") }.expect("SQLFreeHandle");
    let set_env_attr: Symbol<'_, SetEnvAttrFn> =
        unsafe { library.get(b"SQLSetEnvAttr\0") }.expect("SQLSetEnvAttr");
    let get_diag_rec: Symbol<'_, GetDiagRecFn> =
        unsafe { library.get(b"SQLGetDiagRec\0") }.expect("SQLGetDiagRec");
    let driver_connect: Symbol<'_, DriverConnectFn> =
        unsafe { library.get(b"SQLDriverConnect\0") }.expect("SQLDriverConnect");
    let disconnect: Symbol<'_, DisconnectFn> =
        unsafe { library.get(b"SQLDisconnect\0") }.expect("SQLDisconnect");
    let prepare: Symbol<'_, PrepareFn> =
        unsafe { library.get(b"SQLPrepare\0") }.expect("SQLPrepare");
    let exec_direct: Symbol<'_, ExecDirectFn> =
        unsafe { library.get(b"SQLExecDirect\0") }.expect("SQLExecDirect");
    let num_result_cols: Symbol<'_, NumResultColsFn> =
        unsafe { library.get(b"SQLNumResultCols\0") }.expect("SQLNumResultCols");
    let close_cursor: Symbol<'_, CloseCursorFn> =
        unsafe { library.get(b"SQLCloseCursor\0") }.expect("SQLCloseCursor");

    let mut env: SqlHandle = std::ptr::null_mut();
    let mut dbc: SqlHandle = std::ptr::null_mut();
    let mut stmt: SqlHandle = std::ptr::null_mut();
    let mut count: i16 = -1;

    // SAFETY: the driver owns whatever it allocates and we free it below.
    unsafe {
        assert_eq!(
            alloc(SQL_HANDLE_ENV, std::ptr::null_mut(), &mut env),
            SQL_SUCCESS
        );
        assert_eq!(
            set_env_attr(env, SQL_ATTR_ODBC_VERSION, 3usize as *mut c_void, 0),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_DBC, env, &mut dbc), SQL_SUCCESS);

        let mut input = b"DSN=mock;\0".to_vec();
        let mut output = [0u8; 128];
        let mut output_length: i16 = 0;
        assert_eq!(
            driver_connect(
                dbc,
                std::ptr::null_mut(),
                input.as_mut_ptr(),
                -3,
                output.as_mut_ptr(),
                output.len() as i16,
                &mut output_length,
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut stmt), SQL_SUCCESS);

        // A null pointer is HY009 and a negative length is HY090.
        assert_eq!(prepare(stmt, std::ptr::null_mut(), -3), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY009"
        );
        let mut text = b"select 1\0".to_vec();
        assert_eq!(prepare(stmt, text.as_mut_ptr(), -5), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY090"
        );

        // A prepared SELECT installs its IRD without executing.
        let mut select = b"select customer_id, name from customers order by customer_id\0".to_vec();
        assert_eq!(prepare(stmt, select.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 2);

        // A prepared non-query reports 0 columns.
        let mut non_query = b"set nocount on\0".to_vec();
        assert_eq!(prepare(stmt, non_query.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 0);

        // SQLExecDirect opens a cursor; prepare over it is 24000. Closing the
        // cursor makes the statement preparable again.
        assert_eq!(exec_direct(stmt, select.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(prepare(stmt, non_query.as_mut_ptr(), -3), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"24000"
        );
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        assert_eq!(prepare(stmt, non_query.as_mut_ptr(), -3), SQL_SUCCESS);

        // A null handle is invalid, and disconnect invalidates the statement.
        assert_eq!(
            prepare(std::ptr::null_mut(), non_query.as_mut_ptr(), -3),
            SQL_INVALID_HANDLE
        );
        assert_eq!(disconnect(dbc), SQL_SUCCESS);
        assert_eq!(
            prepare(stmt, non_query.as_mut_ptr(), -3),
            SQL_INVALID_HANDLE
        );

        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }

    env_guard.remove("FLEX_ODBC_CONFIG");
}

/// `SQLPrepareW` through the real DLL: UTF-16 text, `SQLWCHAR`-counted
/// lengths, the shared validation order, the prepared-state metadata, and the
/// sidecar round trip (whose `prepare` report echoes the decoded query).
#[test]
fn prepare_w_through_the_dll() {
    let mock = mock_sidecar_path();
    assert!(
        mock.is_file(),
        "mock sidecar is not built at {}; run `cargo build -p flex-odbc-test-harness`",
        mock.display()
    );

    let temp = tempfile::tempdir().expect("tempdir");
    let config = temp.path().join("driver.properties");
    std::fs::write(
        &config,
        format!(
            "implementation.cmd=\"{}\"\nprotocol.type=protobuf\nipc.mode=pipe\n",
            mock.display()
        ),
    )
    .expect("write driver.properties");
    let report = temp.path().join("report.log");

    // SAFETY: the config-using tests are serialized by CONFIG_ENV_LOCK.
    let _env_lock = CONFIG_ENV_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let env_guard = EnvGuard::new();
    env_guard.set("FLEX_ODBC_CONFIG", &config);
    env_guard.set("MOCK_SIDECAR_REPORT", &report);
    env_guard.set("MOCK_SIDECAR_SQLSTATE", "42S02");

    let library = library();

    // SAFETY: symbols resolved with the signatures the driver exports.
    let alloc: Symbol<'_, AllocHandleFn> =
        unsafe { library.get(b"SQLAllocHandle\0") }.expect("SQLAllocHandle");
    let free: Symbol<'_, FreeHandleFn> =
        unsafe { library.get(b"SQLFreeHandle\0") }.expect("SQLFreeHandle");
    let set_env_attr: Symbol<'_, SetEnvAttrFn> =
        unsafe { library.get(b"SQLSetEnvAttr\0") }.expect("SQLSetEnvAttr");
    let get_diag_rec: Symbol<'_, GetDiagRecFn> =
        unsafe { library.get(b"SQLGetDiagRec\0") }.expect("SQLGetDiagRec");
    let driver_connect: Symbol<'_, DriverConnectFn> =
        unsafe { library.get(b"SQLDriverConnect\0") }.expect("SQLDriverConnect");
    let disconnect: Symbol<'_, DisconnectFn> =
        unsafe { library.get(b"SQLDisconnect\0") }.expect("SQLDisconnect");
    let prepare_w: Symbol<'_, PrepareWFn> =
        unsafe { library.get(b"SQLPrepareW\0") }.expect("SQLPrepareW");
    let exec_direct: Symbol<'_, ExecDirectFn> =
        unsafe { library.get(b"SQLExecDirect\0") }.expect("SQLExecDirect");
    let execute: Symbol<'_, ExecuteFn> =
        unsafe { library.get(b"SQLExecute\0") }.expect("SQLExecute");
    let fetch: Symbol<'_, FetchFn> = unsafe { library.get(b"SQLFetch\0") }.expect("SQLFetch");
    let num_result_cols: Symbol<'_, NumResultColsFn> =
        unsafe { library.get(b"SQLNumResultCols\0") }.expect("SQLNumResultCols");
    let describe_col: Symbol<'_, DescribeColFn> =
        unsafe { library.get(b"SQLDescribeCol\0") }.expect("SQLDescribeCol");
    let row_count: Symbol<'_, RowCountFn> =
        unsafe { library.get(b"SQLRowCount\0") }.expect("SQLRowCount");
    let close_cursor: Symbol<'_, CloseCursorFn> =
        unsafe { library.get(b"SQLCloseCursor\0") }.expect("SQLCloseCursor");
    let bind_col: Symbol<'_, BindColFn> =
        unsafe { library.get(b"SQLBindCol\0") }.expect("SQLBindCol");

    const TWO_COLUMNS: &str = "select customer_id, name from customers order by customer_id";

    // The mock writes a generic `request prepare` line for every prepare frame
    // and, only on success, `prepare <connection_id> <statement_id> <query>`.
    let prepare_frames = || -> usize {
        std::fs::read_to_string(&report)
            .unwrap_or_default()
            .lines()
            .filter(|line| *line == "request prepare")
            .count()
    };
    let last_prepare_text = || -> String {
        std::fs::read_to_string(&report)
            .unwrap_or_default()
            .lines()
            .rfind(|line| line.starts_with("prepare "))
            .and_then(|line| line.splitn(4, ' ').nth(3))
            .unwrap_or_default()
            .to_owned()
    };

    let mut env: SqlHandle = std::ptr::null_mut();
    let mut dbc: SqlHandle = std::ptr::null_mut();
    let mut stmt: SqlHandle = std::ptr::null_mut();
    let mut count: i16 = -1;

    // SAFETY: the driver owns whatever it allocates and we free it below.
    unsafe {
        assert_eq!(
            alloc(SQL_HANDLE_ENV, std::ptr::null_mut(), &mut env),
            SQL_SUCCESS
        );
        assert_eq!(
            set_env_attr(env, SQL_ATTR_ODBC_VERSION, 3usize as *mut c_void, 0),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_DBC, env, &mut dbc), SQL_SUCCESS);

        let mut connect_text = b"DSN=mock;\0".to_vec();
        let mut connect_output = [0u8; 128];
        let mut connect_output_length: i16 = 0;
        assert_eq!(
            driver_connect(
                dbc,
                std::ptr::null_mut(),
                connect_text.as_mut_ptr(),
                -3,
                connect_output.as_mut_ptr(),
                connect_output.len() as i16,
                &mut connect_output_length,
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut stmt), SQL_SUCCESS);

        // 1. A UTF-16 golden SELECT with SQL_NTS prepares; the report echoes
        // the exact text; the IRD has two columns and no cursor or row count.
        let mut two = wide(TWO_COLUMNS);
        let mut frames = prepare_frames();
        assert_eq!(prepare_w(stmt, two.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(prepare_frames(), frames + 1);
        assert_eq!(last_prepare_text(), TWO_COLUMNS);
        assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 2);

        let mut name = [0u8; 32];
        let mut name_length: i16 = -1;
        let mut data_type: i16 = 0;
        let mut column_size: usize = 0;
        let mut decimal_digits: i16 = -1;
        let mut nullable: i16 = -1;
        assert_eq!(
            describe_col(
                stmt,
                2,
                name.as_mut_ptr(),
                name.len() as i16,
                &mut name_length,
                &mut data_type,
                &mut column_size,
                &mut decimal_digits,
                &mut nullable,
            ),
            SQL_SUCCESS
        );
        assert_eq!(name_length, 4);
        assert_eq!(&name[..4], b"name");
        assert_eq!(data_type, -9);
        assert_eq!(column_size, 64);
        assert_eq!(decimal_digits, 0);
        assert_eq!(nullable, 0);

        let mut row_count_value: isize = 0;
        assert_eq!(row_count(stmt, &mut row_count_value), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY010"
        );
        assert_eq!(fetch(stmt), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY010"
        );

        // 2. A prepared non-query reports zero columns and echoes exactly.
        let mut non_query = wide("set nocount on");
        assert_eq!(prepare_w(stmt, non_query.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 0);
        assert_eq!(last_prepare_text(), "set nocount on");

        // 3. TextLength counts SQLWCHAR units: an explicit 8 selects
        // `SELECT 1` and excludes the ignored tail.
        let mut prefixed = wide("SELECT 1 -- ignored");
        assert_eq!(prepare_w(stmt, prefixed.as_mut_ptr(), 8), SQL_SUCCESS);
        assert_eq!(last_prepare_text(), "SELECT 1");

        // 4. SQL_NTS stops at the first NUL unit; trailing units never reach
        // the sidecar.
        let mut nul_stop: Vec<u16> = "select customer_id, name from customers order by customer_id"
            .encode_utf16()
            .collect();
        nul_stop.push(0);
        nul_stop.extend(" where 1 = 0".encode_utf16());
        assert_eq!(prepare_w(stmt, nul_stop.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(last_prepare_text(), TWO_COLUMNS);

        // 5. A non-ASCII query is echoed exactly, proving the decode is
        // lossless.
        let commented = "select customer_id, name from customers order by customer_id -- café";
        let mut commented_wide = wide(commented);
        assert_eq!(
            prepare_w(stmt, commented_wide.as_mut_ptr(), -3),
            SQL_SUCCESS
        );
        assert_eq!(last_prepare_text(), commented);

        // 6. An empty string with SQL_NTS is forwarded, not rejected.
        let mut empty = wide("");
        assert_eq!(prepare_w(stmt, empty.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(last_prepare_text(), "");
        assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 0);

        // 7. A null pointer is HY009 before the length check; -5 is not HY090.
        frames = prepare_frames();
        assert_eq!(prepare_w(stmt, std::ptr::null_mut(), -5), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY009"
        );
        assert_eq!(prepare_frames(), frames);

        // 8. A non-null text with TextLength 0 is HY090; no frame is sent.
        let mut one = wide("select 1");
        frames = prepare_frames();
        assert_eq!(prepare_w(stmt, one.as_mut_ptr(), 0), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY090"
        );
        assert_eq!(prepare_frames(), frames);

        // 9. A negative TextLength other than SQL_NTS is HY090.
        frames = prepare_frames();
        assert_eq!(prepare_w(stmt, one.as_mut_ptr(), -5), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY090"
        );
        assert_eq!(prepare_frames(), frames);

        // 10. A length above the host bound is HY090 without reading the buffer.
        let mut tiny = [b'a' as u16; 8];
        frames = prepare_frames();
        assert_eq!(prepare_w(stmt, tiny.as_mut_ptr(), 1_000_000), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY090"
        );
        assert_eq!(prepare_frames(), frames);

        // 11. A second prepare replaces the first query and IRD (2 -> 1).
        assert_eq!(prepare_w(stmt, two.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 2);
        let mut credit_limit = wide("select credit_limit from customers order by customer_id");
        assert_eq!(prepare_w(stmt, credit_limit.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 1);

        // 12. A column bound before prepare is still written by execute+fetch;
        // the ARD survives.
        let mut bound_stmt: SqlHandle = std::ptr::null_mut();
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut bound_stmt), SQL_SUCCESS);
        let mut bound_value: i32 = 0;
        let mut bound_indicator: isize = 0;
        assert_eq!(
            bind_col(
                bound_stmt,
                1,
                SQL_C_SLONG,
                &mut bound_value as *mut i32 as *mut c_void,
                0,
                &mut bound_indicator,
            ),
            SQL_SUCCESS
        );
        let mut bound_two = wide(TWO_COLUMNS);
        assert_eq!(
            prepare_w(bound_stmt, bound_two.as_mut_ptr(), -3),
            SQL_SUCCESS
        );
        assert_eq!(execute(bound_stmt), SQL_SUCCESS);
        assert_eq!(fetch(bound_stmt), SQL_SUCCESS);
        assert_eq!(bound_value, 1);
        assert_eq!(bound_indicator, 4);
        assert_eq!(free(SQL_HANDLE_STMT, bound_stmt), SQL_SUCCESS);

        // 13. An executed, unfetched or fetched cursor is 24000 before any
        // request; closing the cursor makes the statement preparable.
        let mut two_ansi =
            b"select customer_id, name from customers order by customer_id\0".to_vec();
        assert_eq!(exec_direct(stmt, two_ansi.as_mut_ptr(), -3), SQL_SUCCESS);
        frames = prepare_frames();
        assert_eq!(prepare_w(stmt, two.as_mut_ptr(), -3), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"24000"
        );
        assert_eq!(prepare_frames(), frames);
        assert_eq!(fetch(stmt), SQL_SUCCESS);
        assert_eq!(prepare_w(stmt, two.as_mut_ptr(), -3), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"24000"
        );
        assert_eq!(prepare_frames(), frames);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        assert_eq!(prepare_w(stmt, two.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(prepare_frames(), frames + 1);

        // 14. A null STMT, a freed STMT, and a statement after SQLDisconnect
        // are invalid handles with no diagnostic.
        assert_eq!(
            prepare_w(std::ptr::null_mut(), two.as_mut_ptr(), -3),
            SQL_INVALID_HANDLE
        );
        let mut freed_stmt: SqlHandle = std::ptr::null_mut();
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut freed_stmt), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_STMT, freed_stmt), SQL_SUCCESS);
        assert_eq!(
            prepare_w(freed_stmt, two.as_mut_ptr(), -3),
            SQL_INVALID_HANDLE
        );
        let mut disconnected_stmt: SqlHandle = std::ptr::null_mut();
        assert_eq!(
            alloc(SQL_HANDLE_STMT, dbc, &mut disconnected_stmt),
            SQL_SUCCESS
        );
        assert_eq!(disconnect(dbc), SQL_SUCCESS);
        assert_eq!(
            prepare_w(disconnected_stmt, two.as_mut_ptr(), -3),
            SQL_INVALID_HANDLE
        );

        // SQLDisconnect invalidated the live statement handles, so only the
        // connection and environment remain to free.
        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);

        // 15. A `prepare-fail` sidecar state maps through handle_operation; the
        // statement is reset to idle before the request. The mock reads the
        // mode at startup, so this needs a second environment.
        env_guard.set("MOCK_SIDECAR_MODE", "prepare-fail");
        let mut fail_env: SqlHandle = std::ptr::null_mut();
        let mut fail_dbc: SqlHandle = std::ptr::null_mut();
        let mut fail_stmt: SqlHandle = std::ptr::null_mut();
        assert_eq!(
            alloc(SQL_HANDLE_ENV, std::ptr::null_mut(), &mut fail_env),
            SQL_SUCCESS
        );
        assert_eq!(
            set_env_attr(fail_env, SQL_ATTR_ODBC_VERSION, 3usize as *mut c_void, 0,),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_DBC, fail_env, &mut fail_dbc), SQL_SUCCESS);
        let mut fail_connect = b"DSN=mock;\0".to_vec();
        assert_eq!(
            driver_connect(
                fail_dbc,
                std::ptr::null_mut(),
                fail_connect.as_mut_ptr(),
                -3,
                connect_output.as_mut_ptr(),
                connect_output.len() as i16,
                &mut connect_output_length,
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(
            alloc(SQL_HANDLE_STMT, fail_dbc, &mut fail_stmt),
            SQL_SUCCESS
        );
        let mut fail_two = wide(TWO_COLUMNS);
        frames = prepare_frames();
        assert_eq!(prepare_w(fail_stmt, fail_two.as_mut_ptr(), -3), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, fail_stmt),
            *b"42S02"
        );
        assert_eq!(prepare_frames(), frames + 1);
        assert_eq!(num_result_cols(fail_stmt, &mut count), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, fail_stmt),
            *b"HY010"
        );
        assert_eq!(free(SQL_HANDLE_STMT, fail_stmt), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_DBC, fail_dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, fail_env), SQL_SUCCESS);
    }

    env_guard.remove("MOCK_SIDECAR_MODE");
    env_guard.remove("MOCK_SIDECAR_SQLSTATE");
    env_guard.remove("MOCK_SIDECAR_REPORT");
    env_guard.remove("FLEX_ODBC_CONFIG");
}

/// `SQLExecute` through the real DLL: the prepared gate, the open-cursor gate,
/// and re-execution after `SQLCloseCursor`.
#[test]
fn execute_through_the_dll() {
    let mock = mock_sidecar_path();
    assert!(
        mock.is_file(),
        "mock sidecar is not built at {}; run `cargo build -p flex-odbc-test-harness`",
        mock.display()
    );

    let temp = tempfile::tempdir().expect("tempdir");
    let config = temp.path().join("driver.properties");
    std::fs::write(
        &config,
        format!(
            "implementation.cmd=\"{}\"\nprotocol.type=protobuf\nipc.mode=pipe\n",
            mock.display()
        ),
    )
    .expect("write driver.properties");

    // SAFETY: the config-using tests are serialized by CONFIG_ENV_LOCK.
    let _env_lock = CONFIG_ENV_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let env_guard = EnvGuard::new();
    env_guard.set("FLEX_ODBC_CONFIG", &config);

    let library = library();

    // SAFETY: symbols resolved with the signatures the driver exports.
    let alloc: Symbol<'_, AllocHandleFn> =
        unsafe { library.get(b"SQLAllocHandle\0") }.expect("SQLAllocHandle");
    let free: Symbol<'_, FreeHandleFn> =
        unsafe { library.get(b"SQLFreeHandle\0") }.expect("SQLFreeHandle");
    let set_env_attr: Symbol<'_, SetEnvAttrFn> =
        unsafe { library.get(b"SQLSetEnvAttr\0") }.expect("SQLSetEnvAttr");
    let get_diag_rec: Symbol<'_, GetDiagRecFn> =
        unsafe { library.get(b"SQLGetDiagRec\0") }.expect("SQLGetDiagRec");
    let driver_connect: Symbol<'_, DriverConnectFn> =
        unsafe { library.get(b"SQLDriverConnect\0") }.expect("SQLDriverConnect");
    let prepare: Symbol<'_, PrepareFn> =
        unsafe { library.get(b"SQLPrepare\0") }.expect("SQLPrepare");
    let execute: Symbol<'_, ExecuteFn> =
        unsafe { library.get(b"SQLExecute\0") }.expect("SQLExecute");
    let num_result_cols: Symbol<'_, NumResultColsFn> =
        unsafe { library.get(b"SQLNumResultCols\0") }.expect("SQLNumResultCols");
    let close_cursor: Symbol<'_, CloseCursorFn> =
        unsafe { library.get(b"SQLCloseCursor\0") }.expect("SQLCloseCursor");

    let mut env: SqlHandle = std::ptr::null_mut();
    let mut dbc: SqlHandle = std::ptr::null_mut();
    let mut stmt: SqlHandle = std::ptr::null_mut();
    let mut count: i16 = -1;

    // SAFETY: the driver owns whatever it allocates and we free it below.
    unsafe {
        assert_eq!(
            alloc(SQL_HANDLE_ENV, std::ptr::null_mut(), &mut env),
            SQL_SUCCESS
        );
        assert_eq!(
            set_env_attr(env, SQL_ATTR_ODBC_VERSION, 3usize as *mut c_void, 0),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_DBC, env, &mut dbc), SQL_SUCCESS);

        let mut input = b"DSN=mock;\0".to_vec();
        let mut output = [0u8; 128];
        let mut output_length: i16 = 0;
        assert_eq!(
            driver_connect(
                dbc,
                std::ptr::null_mut(),
                input.as_mut_ptr(),
                -3,
                output.as_mut_ptr(),
                output.len() as i16,
                &mut output_length,
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut stmt), SQL_SUCCESS);

        // Executing before a prepare is a function-sequence error.
        assert_eq!(execute(stmt), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY010"
        );

        // A prepared SELECT executes and reports its prepared columns.
        let mut select = b"select customer_id, name from customers order by customer_id\0".to_vec();
        assert_eq!(prepare(stmt, select.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(execute(stmt), SQL_SUCCESS);
        assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 2);

        // A second execute without closing the cursor is 24000; closing it
        // returns the statement to the prepared state.
        assert_eq!(execute(stmt), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"24000"
        );
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        assert_eq!(execute(stmt), SQL_SUCCESS);

        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }

    env_guard.remove("FLEX_ODBC_CONFIG");
}

/// `SQLGetTypeInfo` through the real DLL: the host-local catalog, the open
/// cursor gate, the valid-but-unsupported empty result, and the invalid type.
#[test]
fn get_type_info_through_the_dll() {
    let mock = mock_sidecar_path();
    assert!(
        mock.is_file(),
        "mock sidecar is not built at {}; run `cargo build -p flex-odbc-test-harness`",
        mock.display()
    );

    let temp = tempfile::tempdir().expect("tempdir");
    let config = temp.path().join("driver.properties");
    std::fs::write(
        &config,
        format!(
            "implementation.cmd=\"{}\"\nprotocol.type=protobuf\nipc.mode=pipe\n",
            mock.display()
        ),
    )
    .expect("write driver.properties");

    // SAFETY: the config-using tests are serialized by CONFIG_ENV_LOCK.
    let _env_lock = CONFIG_ENV_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let env_guard = EnvGuard::new();
    env_guard.set("FLEX_ODBC_CONFIG", &config);

    let library = library();

    // SAFETY: symbols resolved with the signatures the driver exports.
    let alloc: Symbol<'_, AllocHandleFn> =
        unsafe { library.get(b"SQLAllocHandle\0") }.expect("SQLAllocHandle");
    let free: Symbol<'_, FreeHandleFn> =
        unsafe { library.get(b"SQLFreeHandle\0") }.expect("SQLFreeHandle");
    let set_env_attr: Symbol<'_, SetEnvAttrFn> =
        unsafe { library.get(b"SQLSetEnvAttr\0") }.expect("SQLSetEnvAttr");
    let get_diag_rec: Symbol<'_, GetDiagRecFn> =
        unsafe { library.get(b"SQLGetDiagRec\0") }.expect("SQLGetDiagRec");
    let get_diag_field: Symbol<'_, GetDiagFieldFn> =
        unsafe { library.get(b"SQLGetDiagField\0") }.expect("SQLGetDiagField");
    let driver_connect: Symbol<'_, DriverConnectFn> =
        unsafe { library.get(b"SQLDriverConnect\0") }.expect("SQLDriverConnect");
    let disconnect: Symbol<'_, DisconnectFn> =
        unsafe { library.get(b"SQLDisconnect\0") }.expect("SQLDisconnect");
    let get_type_info: Symbol<'_, GetTypeInfoFn> =
        unsafe { library.get(b"SQLGetTypeInfo\0") }.expect("SQLGetTypeInfo");
    let num_result_cols: Symbol<'_, NumResultColsFn> =
        unsafe { library.get(b"SQLNumResultCols\0") }.expect("SQLNumResultCols");
    let fetch: Symbol<'_, FetchFn> = unsafe { library.get(b"SQLFetch\0") }.expect("SQLFetch");
    let get_data: Symbol<'_, GetDataFn> =
        unsafe { library.get(b"SQLGetData\0") }.expect("SQLGetData");
    let close_cursor: Symbol<'_, CloseCursorFn> =
        unsafe { library.get(b"SQLCloseCursor\0") }.expect("SQLCloseCursor");

    let mut env: SqlHandle = std::ptr::null_mut();
    let mut dbc: SqlHandle = std::ptr::null_mut();
    let mut stmt: SqlHandle = std::ptr::null_mut();
    let mut count: i16 = -1;
    let mut value = [0u8; 32];
    let mut indicator: isize = 0;

    // SAFETY: the driver owns whatever it allocates and we free it below.
    unsafe {
        assert_eq!(
            alloc(SQL_HANDLE_ENV, std::ptr::null_mut(), &mut env),
            SQL_SUCCESS
        );
        assert_eq!(
            set_env_attr(env, SQL_ATTR_ODBC_VERSION, 3usize as *mut c_void, 0),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_DBC, env, &mut dbc), SQL_SUCCESS);

        let mut input = b"DSN=mock;\0".to_vec();
        let mut output = [0u8; 128];
        let mut output_length: i16 = 0;
        assert_eq!(
            driver_connect(
                dbc,
                std::ptr::null_mut(),
                input.as_mut_ptr(),
                -3,
                output.as_mut_ptr(),
                output.len() as i16,
                &mut output_length,
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut stmt), SQL_SUCCESS);

        // SQL_ALL_TYPES opens a 19-column catalog with the seven basic rows;
        // a second call over the open cursor is 24000.
        assert_eq!((get_type_info)(stmt, 0), SQL_SUCCESS);
        assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 19);
        assert_eq!((get_type_info)(stmt, 0), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"24000"
        );

        // The first row is SQL_WVARCHAR (-9) and its name is "nvarchar".
        assert_eq!(fetch(stmt), SQL_SUCCESS);
        assert_eq!(
            get_data(
                stmt,
                1,
                SQL_C_CHAR,
                value.as_mut_ptr() as *mut c_void,
                value.len() as isize,
                &mut indicator,
            ),
            SQL_SUCCESS
        );
        assert_eq!((indicator, &value[..9]), (8, &b"nvarchar\0"[..]));
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // An individual basic type returns only its own row.
        assert_eq!((get_type_info)(stmt, 4), SQL_SUCCESS);
        assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 19);
        assert_eq!(fetch(stmt), SQL_SUCCESS);
        assert_eq!(
            get_data(
                stmt,
                1,
                SQL_C_CHAR,
                value.as_mut_ptr() as *mut c_void,
                value.len() as isize,
                &mut indicator,
            ),
            SQL_SUCCESS
        );
        assert_eq!((indicator, &value[..8]), (7, &b"integer\0"[..]));
        assert_eq!(
            get_data(
                stmt,
                2,
                SQL_C_SLONG,
                value.as_mut_ptr() as *mut c_void,
                0,
                &mut indicator,
            ),
            SQL_SUCCESS
        );
        assert_eq!((indicator, &value[..4]), (4, &4_i32.to_le_bytes()[..]));
        // A consumed fixed column answers SQL_NO_DATA and records it.
        assert_eq!(
            get_data(
                stmt,
                2,
                SQL_C_SLONG,
                value.as_mut_ptr() as *mut c_void,
                0,
                &mut indicator,
            ),
            SQL_NO_DATA
        );
        let mut return_code: i16 = -1;
        assert_eq!(
            get_diag_field(
                SQL_HANDLE_STMT,
                stmt,
                0,
                SQL_DIAG_RETURNCODE,
                (&mut return_code as *mut i16).cast(),
                -1,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(return_code, SQL_NO_DATA);
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        // A fetch past the end records SQL_NO_DATA as the last return code.
        let mut return_code: i16 = -1;
        assert_eq!(
            get_diag_field(
                SQL_HANDLE_STMT,
                stmt,
                0,
                SQL_DIAG_RETURNCODE,
                (&mut return_code as *mut i16).cast(),
                -1,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(return_code, SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // A valid but unsupported type is an empty 19-column result set.
        assert_eq!((get_type_info)(stmt, 101), SQL_SUCCESS);
        assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 19);
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // A value that is neither an ODBC type nor a driver type is HY004.
        assert_eq!((get_type_info)(stmt, 9999), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY004"
        );

        // A stale handle is invalid; a null handle before any state is invalid.
        assert_eq!((get_type_info)(std::ptr::null_mut(), 0), SQL_INVALID_HANDLE);
        assert_eq!(free(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
        assert_eq!((get_type_info)(stmt, 0), SQL_INVALID_HANDLE);

        // SQLDisconnect invalidates a live statement's token.
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut stmt), SQL_SUCCESS);
        assert_eq!(disconnect(dbc), SQL_SUCCESS);
        assert_eq!((get_type_info)(stmt, 0), SQL_INVALID_HANDLE);

        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }

    env_guard.remove("FLEX_ODBC_CONFIG");
}

/// `SQLGetTypeInfoW` through the real DLL: the identical 19-column catalog,
/// the seven rows, the basic/unsupported/invalid `DataType` rules, the
/// open-cursor gate, cleared prepared state, ANSI parity, IRD metadata with a
/// `SQL_C_WCHAR` target, the shared function id, and invalid handles.
#[test]
fn get_type_info_w_through_the_dll() {
    let mock = mock_sidecar_path();
    assert!(
        mock.is_file(),
        "mock sidecar is not built at {}; run `cargo build -p flex-odbc-test-harness`",
        mock.display()
    );

    let temp = tempfile::tempdir().expect("tempdir");
    let config = temp.path().join("driver.properties");
    std::fs::write(
        &config,
        format!(
            "implementation.cmd=\"{}\"\nprotocol.type=protobuf\nipc.mode=pipe\n",
            mock.display()
        ),
    )
    .expect("write driver.properties");

    // SAFETY: the config-using tests are serialized by CONFIG_ENV_LOCK.
    let _env_lock = CONFIG_ENV_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let env_guard = EnvGuard::new();
    env_guard.set("FLEX_ODBC_CONFIG", &config);

    let library = library();

    // SAFETY: symbols resolved with the signatures the driver exports.
    let alloc: Symbol<'_, AllocHandleFn> =
        unsafe { library.get(b"SQLAllocHandle\0") }.expect("SQLAllocHandle");
    let free: Symbol<'_, FreeHandleFn> =
        unsafe { library.get(b"SQLFreeHandle\0") }.expect("SQLFreeHandle");
    let set_env_attr: Symbol<'_, SetEnvAttrFn> =
        unsafe { library.get(b"SQLSetEnvAttr\0") }.expect("SQLSetEnvAttr");
    let get_diag_rec: Symbol<'_, GetDiagRecFn> =
        unsafe { library.get(b"SQLGetDiagRec\0") }.expect("SQLGetDiagRec");
    let driver_connect: Symbol<'_, DriverConnectFn> =
        unsafe { library.get(b"SQLDriverConnect\0") }.expect("SQLDriverConnect");
    let disconnect: Symbol<'_, DisconnectFn> =
        unsafe { library.get(b"SQLDisconnect\0") }.expect("SQLDisconnect");
    let get_type_info: Symbol<'_, GetTypeInfoFn> =
        unsafe { library.get(b"SQLGetTypeInfo\0") }.expect("SQLGetTypeInfo");
    let get_type_info_w: Symbol<'_, GetTypeInfoWFn> =
        unsafe { library.get(b"SQLGetTypeInfoW\0") }.expect("SQLGetTypeInfoW");
    let num_result_cols: Symbol<'_, NumResultColsFn> =
        unsafe { library.get(b"SQLNumResultCols\0") }.expect("SQLNumResultCols");
    let describe_col: Symbol<'_, DescribeColFn> =
        unsafe { library.get(b"SQLDescribeCol\0") }.expect("SQLDescribeCol");
    let col_attribute: Symbol<'_, ColAttributeFn> =
        unsafe { library.get(b"SQLColAttribute\0") }.expect("SQLColAttribute");
    let fetch: Symbol<'_, FetchFn> = unsafe { library.get(b"SQLFetch\0") }.expect("SQLFetch");
    let get_data: Symbol<'_, GetDataFn> =
        unsafe { library.get(b"SQLGetData\0") }.expect("SQLGetData");
    let close_cursor: Symbol<'_, CloseCursorFn> =
        unsafe { library.get(b"SQLCloseCursor\0") }.expect("SQLCloseCursor");
    let row_count: Symbol<'_, RowCountFn> =
        unsafe { library.get(b"SQLRowCount\0") }.expect("SQLRowCount");
    let exec_direct: Symbol<'_, ExecDirectFn> =
        unsafe { library.get(b"SQLExecDirect\0") }.expect("SQLExecDirect");
    let prepare: Symbol<'_, PrepareFn> =
        unsafe { library.get(b"SQLPrepare\0") }.expect("SQLPrepare");
    let execute: Symbol<'_, ExecuteFn> =
        unsafe { library.get(b"SQLExecute\0") }.expect("SQLExecute");
    let get_functions: Symbol<'_, GetFunctionsFn> =
        unsafe { library.get(b"SQLGetFunctions\0") }.expect("SQLGetFunctions");

    let mut env: SqlHandle = std::ptr::null_mut();
    let mut dbc: SqlHandle = std::ptr::null_mut();
    let mut stmt: SqlHandle = std::ptr::null_mut();
    let mut count: i16 = -1;
    let mut rows: isize = 0;
    let mut value = [0u8; 64];
    let mut indicator: isize = 0;

    // SAFETY: the driver owns whatever it allocates and we free it below.
    unsafe {
        assert_eq!(
            alloc(SQL_HANDLE_ENV, std::ptr::null_mut(), &mut env),
            SQL_SUCCESS
        );
        assert_eq!(
            set_env_attr(env, SQL_ATTR_ODBC_VERSION, 3usize as *mut c_void, 0),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_DBC, env, &mut dbc), SQL_SUCCESS);

        let mut input = b"DSN=mock;\0".to_vec();
        let mut output = [0u8; 128];
        let mut output_length: i16 = 0;
        assert_eq!(
            driver_connect(
                dbc,
                std::ptr::null_mut(),
                input.as_mut_ptr(),
                -3,
                output.as_mut_ptr(),
                output.len() as i16,
                &mut output_length,
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut stmt), SQL_SUCCESS);

        // Reads the DATA_TYPE column of the current cursor, consuming it.
        let read_data_types = |statement: SqlHandle| -> Vec<i32> {
            let mut types = Vec::new();
            loop {
                let return_code = fetch(statement);
                if return_code == SQL_NO_DATA {
                    break;
                }
                assert_eq!(return_code, SQL_SUCCESS);
                let mut cell = [0u8; 4];
                let mut length: isize = 0;
                assert_eq!(
                    get_data(
                        statement,
                        2,
                        SQL_C_SLONG,
                        cell.as_mut_ptr().cast(),
                        0,
                        &mut length,
                    ),
                    SQL_SUCCESS
                );
                types.push(i32::from_le_bytes(cell));
            }
            types
        };

        // 1. `SQL_ALL_TYPES` installs the 19 columns and the seven rows in
        // DATA_TYPE order; the first TYPE_NAME is `nvarchar`.
        assert_eq!((get_type_info_w)(stmt, 0), SQL_SUCCESS);
        assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 19);
        assert_eq!(fetch(stmt), SQL_SUCCESS);
        assert_eq!(
            get_data(
                stmt,
                1,
                SQL_C_CHAR,
                value.as_mut_ptr() as *mut c_void,
                value.len() as isize,
                &mut indicator,
            ),
            SQL_SUCCESS
        );
        assert_eq!((indicator, &value[..9]), (8, &b"nvarchar\0"[..]));
        let mut all_types = vec![-9];
        all_types.extend(read_data_types(stmt));
        assert_eq!(all_types, vec![-9, -7, 3, 4, 8, 12, 93]);
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(row_count(stmt, &mut rows), SQL_SUCCESS);
        assert_eq!(rows, -1);
        let mut state = [0u8; 6];
        let mut native_error: i32 = 0;
        let mut message = [0u8; 64];
        let mut message_length: i16 = 0;
        assert_eq!(
            get_diag_rec(
                SQL_HANDLE_STMT,
                stmt,
                1,
                state.as_mut_ptr(),
                &mut native_error,
                message.as_mut_ptr(),
                message.len() as i16,
                &mut message_length,
            ),
            SQL_NO_DATA
        );
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 2. An individual basic type returns only its own row.
        assert_eq!((get_type_info_w)(stmt, 4), SQL_SUCCESS);
        assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 19);
        assert_eq!(fetch(stmt), SQL_SUCCESS);
        let mut type_name = [0u8; 32];
        let mut type_name_length: isize = 0;
        assert_eq!(
            get_data(
                stmt,
                1,
                SQL_C_CHAR,
                type_name.as_mut_ptr() as *mut c_void,
                type_name.len() as isize,
                &mut type_name_length,
            ),
            SQL_SUCCESS
        );
        assert_eq!((type_name_length, &type_name[..8]), (7, &b"integer\0"[..]));
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(row_count(stmt, &mut rows), SQL_SUCCESS);
        assert_eq!(rows, -1);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 3. A valid but unsupported type is an empty 19-column result set
        // with row count 0.
        assert_eq!((get_type_info_w)(stmt, 101), SQL_SUCCESS);
        assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 19);
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(row_count(stmt, &mut rows), SQL_SUCCESS);
        assert_eq!(rows, 0);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 4. An invalid type is HY004 and leaves the statement usable.
        assert_eq!((get_type_info_w)(stmt, 9999), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY004"
        );
        assert_eq!(num_result_cols(stmt, &mut count), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY010"
        );
        assert_eq!((get_type_info_w)(stmt, 0), SQL_SUCCESS);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 5. An open cursor is 24000 before DataType validation.
        let mut two_columns =
            b"select customer_id, name from customers order by customer_id\0".to_vec();
        assert_eq!(exec_direct(stmt, two_columns.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!((get_type_info_w)(stmt, 9999), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"24000"
        );
        assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 2);
        assert_eq!((get_type_info_w)(stmt, 0), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"24000"
        );
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 6. A successful call clears the prepared state, so SQLExecute is
        // HY010.
        let mut prepared = b"select credit_limit from customers order by customer_id\0".to_vec();
        assert_eq!(prepare(stmt, prepared.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!((get_type_info_w)(stmt, 0), SQL_SUCCESS);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        assert_eq!(execute(stmt), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY010"
        );

        // 7. ANSI parity: identical columns, DATA_TYPE sequence, and
        // TYPE_NAME.
        assert_eq!((get_type_info)(stmt, 0), SQL_SUCCESS);
        assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 19);
        assert_eq!(fetch(stmt), SQL_SUCCESS);
        assert_eq!(
            get_data(
                stmt,
                1,
                SQL_C_CHAR,
                value.as_mut_ptr() as *mut c_void,
                value.len() as isize,
                &mut indicator,
            ),
            SQL_SUCCESS
        );
        assert_eq!((indicator, &value[..9]), (8, &b"nvarchar\0"[..]));
        let mut ansi_types = vec![-9];
        ansi_types.extend(read_data_types(stmt));
        assert_eq!(ansi_types, all_types);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 8. IRD metadata and wide access via SQL_C_WCHAR, proving the wide
        // form is a C target, not a wider result set.
        assert_eq!((get_type_info_w)(stmt, 0), SQL_SUCCESS);
        assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 19);
        let mut name = [0u8; 32];
        let mut name_length: i16 = -1;
        let mut data_type: i16 = 0;
        let mut column_size: usize = 0;
        let mut decimal_digits: i16 = -1;
        let mut nullable: i16 = -1;
        assert_eq!(
            describe_col(
                stmt,
                1,
                name.as_mut_ptr(),
                name.len() as i16,
                &mut name_length,
                &mut data_type,
                &mut column_size,
                &mut decimal_digits,
                &mut nullable,
            ),
            SQL_SUCCESS
        );
        assert_eq!(name_length, 9);
        assert_eq!(&name[..10], b"TYPE_NAME\0");
        assert_eq!((data_type, column_size, nullable), (12, 128, 0));
        assert_eq!(
            describe_col(
                stmt,
                2,
                name.as_mut_ptr(),
                name.len() as i16,
                &mut name_length,
                &mut data_type,
                &mut column_size,
                &mut decimal_digits,
                &mut nullable,
            ),
            SQL_SUCCESS
        );
        assert_eq!(&name[..10], b"DATA_TYPE\0");
        assert_eq!((data_type, nullable), (5, 0));
        assert_eq!(
            describe_col(
                stmt,
                3,
                name.as_mut_ptr(),
                name.len() as i16,
                &mut name_length,
                &mut data_type,
                &mut column_size,
                &mut decimal_digits,
                &mut nullable,
            ),
            SQL_SUCCESS
        );
        assert_eq!(&name[..12], b"COLUMN_SIZE\0");
        assert_eq!((data_type, nullable), (4, 1));
        let mut attribute: isize = 0;
        assert_eq!(
            col_attribute(
                stmt,
                2,
                SQL_DESC_CONCISE_TYPE,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                &mut attribute,
            ),
            SQL_SUCCESS
        );
        assert_eq!(attribute, 5);
        assert_eq!(
            col_attribute(
                stmt,
                1,
                SQL_DESC_COUNT,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                &mut attribute,
            ),
            SQL_SUCCESS
        );
        assert_eq!(attribute, 19);
        assert_eq!(fetch(stmt), SQL_SUCCESS);
        assert_eq!(
            get_data(
                stmt,
                1,
                SQL_C_WCHAR,
                value.as_mut_ptr().cast(),
                value.len() as isize,
                &mut indicator,
            ),
            SQL_SUCCESS
        );
        // 16 bytes of UTF-16LE ("nvarchar", no terminator) and the terminator
        // pair follows.
        let expected_wide: Vec<u8> = "nvarchar"
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect();
        assert_eq!(indicator, 16);
        assert_eq!(&value[..expected_wide.len()], &expected_wide[..]);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 9. SQL_API_SQLGETTYPEINFO (47) is shared by the ANSI and wide
        // symbols.
        let mut supported: u16 = 0;
        assert_eq!(get_functions(dbc, 47, &mut supported), SQL_SUCCESS);
        assert_eq!(supported, SQL_TRUE);

        // 10. Invalid handles are SQL_INVALID_HANDLE with no diagnostic.
        assert_eq!(
            (get_type_info_w)(std::ptr::null_mut(), 0),
            SQL_INVALID_HANDLE
        );
        assert_eq!((get_type_info_w)(dbc, 0), SQL_INVALID_HANDLE);
        let mut dropped: SqlHandle = std::ptr::null_mut();
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut dropped), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_STMT, dropped), SQL_SUCCESS);
        assert_eq!((get_type_info_w)(dropped, 0), SQL_INVALID_HANDLE);
        assert_eq!(disconnect(dbc), SQL_SUCCESS);
        assert_eq!((get_type_info_w)(stmt, 0), SQL_INVALID_HANDLE);

        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }

    env_guard.remove("FLEX_ODBC_CONFIG");
}

/// `SQLTables` through the real DLL: the sidecar-backed five-column catalog,
/// the wildcard filter, the open-cursor gate, and the empty result set.
#[test]
fn tables_through_the_dll() {
    let mock = mock_sidecar_path();
    assert!(
        mock.is_file(),
        "mock sidecar is not built at {}; run `cargo build -p flex-odbc-test-harness`",
        mock.display()
    );

    let temp = tempfile::tempdir().expect("tempdir");
    let config = temp.path().join("driver.properties");
    std::fs::write(
        &config,
        format!(
            "implementation.cmd=\"{}\"\nprotocol.type=protobuf\nipc.mode=pipe\n",
            mock.display()
        ),
    )
    .expect("write driver.properties");

    // SAFETY: the config-using tests are serialized by CONFIG_ENV_LOCK.
    let _env_lock = CONFIG_ENV_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let env_guard = EnvGuard::new();
    env_guard.set("FLEX_ODBC_CONFIG", &config);

    let library = library();

    // SAFETY: symbols resolved with the signatures the driver exports.
    let alloc: Symbol<'_, AllocHandleFn> =
        unsafe { library.get(b"SQLAllocHandle\0") }.expect("SQLAllocHandle");
    let free: Symbol<'_, FreeHandleFn> =
        unsafe { library.get(b"SQLFreeHandle\0") }.expect("SQLFreeHandle");
    let set_env_attr: Symbol<'_, SetEnvAttrFn> =
        unsafe { library.get(b"SQLSetEnvAttr\0") }.expect("SQLSetEnvAttr");
    let get_diag_rec: Symbol<'_, GetDiagRecFn> =
        unsafe { library.get(b"SQLGetDiagRec\0") }.expect("SQLGetDiagRec");
    let driver_connect: Symbol<'_, DriverConnectFn> =
        unsafe { library.get(b"SQLDriverConnect\0") }.expect("SQLDriverConnect");
    let disconnect: Symbol<'_, DisconnectFn> =
        unsafe { library.get(b"SQLDisconnect\0") }.expect("SQLDisconnect");
    let tables: Symbol<'_, TablesFn> = unsafe { library.get(b"SQLTables\0") }.expect("SQLTables");
    let num_result_cols: Symbol<'_, NumResultColsFn> =
        unsafe { library.get(b"SQLNumResultCols\0") }.expect("SQLNumResultCols");
    let fetch: Symbol<'_, FetchFn> = unsafe { library.get(b"SQLFetch\0") }.expect("SQLFetch");
    let get_data: Symbol<'_, GetDataFn> =
        unsafe { library.get(b"SQLGetData\0") }.expect("SQLGetData");
    let close_cursor: Symbol<'_, CloseCursorFn> =
        unsafe { library.get(b"SQLCloseCursor\0") }.expect("SQLCloseCursor");

    let mut env: SqlHandle = std::ptr::null_mut();
    let mut dbc: SqlHandle = std::ptr::null_mut();
    let mut stmt: SqlHandle = std::ptr::null_mut();
    let mut count: i16 = -1;
    let mut value = [0u8; 32];
    let mut indicator: isize = 0;

    // SAFETY: the driver owns whatever it allocates and we free it below.
    unsafe {
        assert_eq!(
            alloc(SQL_HANDLE_ENV, std::ptr::null_mut(), &mut env),
            SQL_SUCCESS
        );
        assert_eq!(
            set_env_attr(env, SQL_ATTR_ODBC_VERSION, 3usize as *mut c_void, 0),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_DBC, env, &mut dbc), SQL_SUCCESS);

        let mut input = b"DSN=mock;\0".to_vec();
        let mut output = [0u8; 128];
        let mut output_length: i16 = 0;
        assert_eq!(
            driver_connect(
                dbc,
                std::ptr::null_mut(),
                input.as_mut_ptr(),
                -3,
                output.as_mut_ptr(),
                output.len() as i16,
                &mut output_length,
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut stmt), SQL_SUCCESS);

        // All filters null: the five-column sample catalog.
        assert_eq!(
            (tables)(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 5);
        assert_eq!(fetch(stmt), SQL_SUCCESS);
        // TABLE_NAME is column 3.
        assert_eq!(
            get_data(
                stmt,
                3,
                SQL_C_CHAR,
                value.as_mut_ptr() as *mut c_void,
                value.len() as isize,
                &mut indicator,
            ),
            SQL_SUCCESS
        );
        assert_eq!((indicator, &value[..10]), (9, &b"customers\0"[..]));
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // A wildcard table filter selects one row; the open cursor blocks a
        // second call with 24000.
        let mut pattern = b"c%\0".to_vec();
        assert_eq!(
            (tables)(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                pattern.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(
            (tables)(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                pattern.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"24000"
        );
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // No match is a successful, empty result set.
        let mut missing = b"no_such_table_xyz\0".to_vec();
        assert_eq!(
            (tables)(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                missing.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 5);
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // A null handle is invalid; disconnect invalidates a live statement.
        assert_eq!(
            (tables)(
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_INVALID_HANDLE
        );
        assert_eq!(free(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut stmt), SQL_SUCCESS);
        assert_eq!(disconnect(dbc), SQL_SUCCESS);
        assert_eq!(
            (tables)(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_INVALID_HANDLE
        );

        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }

    env_guard.remove("FLEX_ODBC_CONFIG");
}

/// `SQLTablesW` through the real DLL: UTF-16LE filters, `SQLWCHAR`-counted
/// name lengths, ANSI parity, the five-column catalog result, the open-cursor
/// gate, and the inherited sidecar mappings.
#[test]
fn tables_w_through_the_dll() {
    let mock = mock_sidecar_path();
    assert!(
        mock.is_file(),
        "mock sidecar is not built at {}; run `cargo build -p flex-odbc-test-harness`",
        mock.display()
    );

    let temp = tempfile::tempdir().expect("tempdir");
    let config = temp.path().join("driver.properties");
    std::fs::write(
        &config,
        format!(
            "implementation.cmd=\"{}\"\nprotocol.type=protobuf\nipc.mode=pipe\n",
            mock.display()
        ),
    )
    .expect("write driver.properties");
    let report = temp.path().join("report.log");

    // SAFETY: the config-using tests are serialized by CONFIG_ENV_LOCK.
    let _env_lock = CONFIG_ENV_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let env_guard = EnvGuard::new();
    env_guard.set("FLEX_ODBC_CONFIG", &config);
    env_guard.set("MOCK_SIDECAR_REPORT", &report);

    let library = library();

    // SAFETY: symbols resolved with the signatures the driver exports.
    let alloc: Symbol<'_, AllocHandleFn> =
        unsafe { library.get(b"SQLAllocHandle\0") }.expect("SQLAllocHandle");
    let free: Symbol<'_, FreeHandleFn> =
        unsafe { library.get(b"SQLFreeHandle\0") }.expect("SQLFreeHandle");
    let set_env_attr: Symbol<'_, SetEnvAttrFn> =
        unsafe { library.get(b"SQLSetEnvAttr\0") }.expect("SQLSetEnvAttr");
    let get_diag_rec: Symbol<'_, GetDiagRecFn> =
        unsafe { library.get(b"SQLGetDiagRec\0") }.expect("SQLGetDiagRec");
    let driver_connect: Symbol<'_, DriverConnectFn> =
        unsafe { library.get(b"SQLDriverConnect\0") }.expect("SQLDriverConnect");
    let disconnect: Symbol<'_, DisconnectFn> =
        unsafe { library.get(b"SQLDisconnect\0") }.expect("SQLDisconnect");
    let tables: Symbol<'_, TablesFn> = unsafe { library.get(b"SQLTables\0") }.expect("SQLTables");
    let tables_w: Symbol<'_, TablesWFn> =
        unsafe { library.get(b"SQLTablesW\0") }.expect("SQLTablesW");
    let num_result_cols: Symbol<'_, NumResultColsFn> =
        unsafe { library.get(b"SQLNumResultCols\0") }.expect("SQLNumResultCols");
    let fetch: Symbol<'_, FetchFn> = unsafe { library.get(b"SQLFetch\0") }.expect("SQLFetch");
    let get_data: Symbol<'_, GetDataFn> =
        unsafe { library.get(b"SQLGetData\0") }.expect("SQLGetData");
    let close_cursor: Symbol<'_, CloseCursorFn> =
        unsafe { library.get(b"SQLCloseCursor\0") }.expect("SQLCloseCursor");
    let row_count: Symbol<'_, RowCountFn> =
        unsafe { library.get(b"SQLRowCount\0") }.expect("SQLRowCount");
    let exec_direct: Symbol<'_, ExecDirectFn> =
        unsafe { library.get(b"SQLExecDirect\0") }.expect("SQLExecDirect");
    let prepare: Symbol<'_, PrepareFn> =
        unsafe { library.get(b"SQLPrepare\0") }.expect("SQLPrepare");
    let execute: Symbol<'_, ExecuteFn> =
        unsafe { library.get(b"SQLExecute\0") }.expect("SQLExecute");
    let get_functions: Symbol<'_, GetFunctionsFn> =
        unsafe { library.get(b"SQLGetFunctions\0") }.expect("SQLGetFunctions");

    // The mock reports one generic line per `get_tables` frame.
    let get_tables_frames = || -> usize {
        std::fs::read_to_string(&report)
            .unwrap_or_default()
            .lines()
            .filter(|line| *line == "request get_tables")
            .count()
    };

    let mut env: SqlHandle = std::ptr::null_mut();
    let mut dbc: SqlHandle = std::ptr::null_mut();
    let mut stmt: SqlHandle = std::ptr::null_mut();
    let mut count: i16 = -1;
    let mut rows: isize = 0;
    let mut value = [0u8; 32];
    let mut indicator: isize = 0;

    // SAFETY: the driver owns whatever it allocates and we free it below.
    unsafe {
        assert_eq!(
            alloc(SQL_HANDLE_ENV, std::ptr::null_mut(), &mut env),
            SQL_SUCCESS
        );
        assert_eq!(
            set_env_attr(env, SQL_ATTR_ODBC_VERSION, 3usize as *mut c_void, 0),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_DBC, env, &mut dbc), SQL_SUCCESS);

        let mut input = b"DSN=mock;\0".to_vec();
        let mut output = [0u8; 128];
        let mut output_length: i16 = 0;
        assert_eq!(
            driver_connect(
                dbc,
                std::ptr::null_mut(),
                input.as_mut_ptr(),
                -3,
                output.as_mut_ptr(),
                output.len() as i16,
                &mut output_length,
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut stmt), SQL_SUCCESS);

        // Reads the current cursor's TABLE_NAME values, consuming the cursor.
        let read_row_names = |statement: SqlHandle| -> Vec<String> {
            let mut names = Vec::new();
            loop {
                let return_code = fetch(statement);
                if return_code == SQL_NO_DATA {
                    break;
                }
                assert_eq!(return_code, SQL_SUCCESS);
                let mut name = [0u8; 32];
                let mut name_length: isize = 0;
                assert_eq!(
                    get_data(
                        statement,
                        3,
                        SQL_C_CHAR,
                        name.as_mut_ptr() as *mut c_void,
                        name.len() as isize,
                        &mut name_length,
                    ),
                    SQL_SUCCESS
                );
                let text_length = usize::try_from(name_length).expect("text length");
                names.push(String::from_utf8(name[..text_length].to_vec()).expect("utf8"));
            }
            names
        };

        // 1. All filters null: the five-column sample catalog.
        assert_eq!(
            tables_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 5);
        assert_eq!(fetch(stmt), SQL_SUCCESS);
        assert_eq!(
            get_data(
                stmt,
                3,
                SQL_C_CHAR,
                value.as_mut_ptr() as *mut c_void,
                value.len() as isize,
                &mut indicator,
            ),
            SQL_SUCCESS
        );
        assert_eq!((indicator, &value[..10]), (9, &b"customers\0"[..]));
        assert_eq!(fetch(stmt), SQL_SUCCESS);
        assert_eq!(
            get_data(
                stmt,
                3,
                SQL_C_CHAR,
                value.as_mut_ptr() as *mut c_void,
                value.len() as isize,
                &mut indicator,
            ),
            SQL_SUCCESS
        );
        assert_eq!((indicator, &value[..7]), (6, &b"orders\0"[..]));
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(row_count(stmt, &mut rows), SQL_SUCCESS);
        assert_eq!(rows, -1);
        let mut state = [0u8; 6];
        let mut native_error: i32 = 0;
        let mut message = [0u8; 64];
        let mut message_length: i16 = 0;
        assert_eq!(
            get_diag_rec(
                SQL_HANDLE_STMT,
                stmt,
                1,
                state.as_mut_ptr(),
                &mut native_error,
                message.as_mut_ptr(),
                message.len() as i16,
                &mut message_length,
            ),
            SQL_NO_DATA
        );
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 2. ANSI parity: the same five columns and TABLE_NAME values.
        let all_names = vec!["customers".to_owned(), "orders".to_owned()];
        assert_eq!(
            (tables)(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 5);
        assert_eq!(read_row_names(stmt), all_names);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 3. Wildcard with `SQL_NTS`.
        let mut pattern = wide("c%");
        assert_eq!(
            tables_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                pattern.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(read_row_names(stmt), vec!["customers".to_owned()]);
        assert_eq!(row_count(stmt, &mut rows), SQL_SUCCESS);
        assert_eq!(rows, -1);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 4. `NameLength3` counts `SQLWCHAR` units: 2 selects `c%`.
        assert_eq!(
            tables_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                pattern.as_mut_ptr(),
                2,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(read_row_names(stmt), vec!["customers".to_owned()]);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 5. Exact table name.
        let mut exact = wide("customers");
        assert_eq!(
            tables_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                exact.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(read_row_names(stmt), vec!["customers".to_owned()]);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 6. No match: a successful, empty result set with row count 0.
        let mut missing = wide("no_such_table_xyz");
        assert_eq!(
            tables_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                missing.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 5);
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(row_count(stmt, &mut rows), SQL_SUCCESS);
        assert_eq!(rows, 0);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 7. An empty string matches only the empty name; null is
        // unconstrained.
        let mut empty = wide("");
        assert_eq!(
            tables_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                empty.as_mut_ptr(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 5);
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        assert_eq!(
            tables_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                empty.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        assert_eq!(
            tables_w(
                stmt,
                empty.as_mut_ptr(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        assert_eq!(
            tables_w(
                stmt,
                std::ptr::null_mut(),
                0,
                empty.as_mut_ptr(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        assert_eq!(
            tables_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(read_row_names(stmt), all_names);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 8. `TableType` is a value list; an empty list applies no
        // restriction.
        let mut table_type = wide("TABLE");
        assert_eq!(
            tables_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                table_type.as_mut_ptr(),
                -3,
            ),
            SQL_SUCCESS
        );
        assert_eq!(read_row_names(stmt), all_names);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        let mut view = wide("'VIEW'");
        assert_eq!(
            tables_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                view.as_mut_ptr(),
                -3,
            ),
            SQL_SUCCESS
        );
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        assert_eq!(
            tables_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                empty.as_mut_ptr(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(read_row_names(stmt), all_names);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 9. A negative length other than SQL_NTS on a non-null pointer is
        // HY090, installs nothing, and sends no request.
        let frames_before_negative = get_tables_frames();
        let mut bad = wide("x");
        assert_eq!(
            tables_w(
                stmt,
                bad.as_mut_ptr(),
                -5,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY090"
        );
        assert_eq!(num_result_cols(stmt, &mut count), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY010"
        );

        assert_eq!(
            tables_w(
                stmt,
                std::ptr::null_mut(),
                0,
                bad.as_mut_ptr(),
                -5,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY090"
        );
        assert_eq!(num_result_cols(stmt, &mut count), SQL_ERROR);

        assert_eq!(
            tables_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                bad.as_mut_ptr(),
                -5,
                std::ptr::null_mut(),
                0,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY090"
        );
        assert_eq!(num_result_cols(stmt, &mut count), SQL_ERROR);

        assert_eq!(
            tables_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                bad.as_mut_ptr(),
                -5,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY090"
        );
        assert_eq!(num_result_cols(stmt, &mut count), SQL_ERROR);
        assert_eq!(get_tables_frames(), frames_before_negative);

        // 10. A null pointer ignores its length; only a non-null pointer's
        // length is checked.
        assert_eq!(
            tables_w(
                stmt,
                std::ptr::null_mut(),
                -5,
                std::ptr::null_mut(),
                -5,
                std::ptr::null_mut(),
                -5,
                std::ptr::null_mut(),
                -5,
            ),
            SQL_SUCCESS
        );
        assert_eq!(read_row_names(stmt), all_names);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        assert_eq!(
            tables_w(
                stmt,
                std::ptr::null_mut(),
                -5,
                std::ptr::null_mut(),
                -5,
                bad.as_mut_ptr(),
                -5,
                std::ptr::null_mut(),
                -5,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY090"
        );

        // 11. An open cursor is 24000 before the length checks.
        let mut two_columns =
            b"select customer_id, name from customers order by customer_id\0".to_vec();
        assert_eq!(exec_direct(stmt, two_columns.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(
            tables_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                bad.as_mut_ptr(),
                -5,
                std::ptr::null_mut(),
                0,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"24000"
        );
        assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 2);
        assert_eq!(
            tables_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"24000"
        );
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 12. A successful catalog call clears the prepared state.
        let mut prepared = b"select credit_limit from customers order by customer_id\0".to_vec();
        assert_eq!(prepare(stmt, prepared.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(
            tables_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        assert_eq!(execute(stmt), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY010"
        );

        // 13. One `get_tables` frame for a successful call, none for HY090.
        let frames_before = get_tables_frames();
        assert_eq!(
            tables_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        let frames_after = get_tables_frames();
        assert_eq!(frames_after, frames_before + 1);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        assert_eq!(
            tables_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                bad.as_mut_ptr(),
                -5,
                std::ptr::null_mut(),
                0,
            ),
            SQL_ERROR
        );
        assert_eq!(get_tables_frames(), frames_after);

        // 14. A `tables-fail` rejection keeps the sidecar's SQLSTATE. The
        // mock reads its mode at spawn, so this needs a fresh environment.
        env_guard.set("MOCK_SIDECAR_MODE", "tables-fail");
        env_guard.set("MOCK_SIDECAR_SQLSTATE", "HYT00");
        let mut env2: SqlHandle = std::ptr::null_mut();
        let mut dbc2: SqlHandle = std::ptr::null_mut();
        let mut stmt2: SqlHandle = std::ptr::null_mut();
        assert_eq!(
            alloc(SQL_HANDLE_ENV, std::ptr::null_mut(), &mut env2),
            SQL_SUCCESS
        );
        assert_eq!(
            set_env_attr(env2, SQL_ATTR_ODBC_VERSION, 3usize as *mut c_void, 0),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_DBC, env2, &mut dbc2), SQL_SUCCESS);
        let mut input2 = b"DSN=mock;\0".to_vec();
        let mut output2 = [0u8; 128];
        let mut output_length2: i16 = 0;
        assert_eq!(
            driver_connect(
                dbc2,
                std::ptr::null_mut(),
                input2.as_mut_ptr(),
                -3,
                output2.as_mut_ptr(),
                output2.len() as i16,
                &mut output_length2,
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc2, &mut stmt2), SQL_SUCCESS);
        assert_eq!(
            tables_w(
                stmt2,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt2),
            *b"HYT00"
        );
        assert_eq!(free(SQL_HANDLE_STMT, stmt2), SQL_SUCCESS);
        assert_eq!(disconnect(dbc2), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_DBC, dbc2), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env2), SQL_SUCCESS);
        env_guard.remove("MOCK_SIDECAR_MODE");
        env_guard.remove("MOCK_SIDECAR_SQLSTATE");

        // 15. A dead sidecar is 08S01 and is shut down.
        env_guard.set("MOCK_SIDECAR_MODE", "die-after-connect");
        let mut env3: SqlHandle = std::ptr::null_mut();
        let mut dbc3: SqlHandle = std::ptr::null_mut();
        let mut stmt3: SqlHandle = std::ptr::null_mut();
        assert_eq!(
            alloc(SQL_HANDLE_ENV, std::ptr::null_mut(), &mut env3),
            SQL_SUCCESS
        );
        assert_eq!(
            set_env_attr(env3, SQL_ATTR_ODBC_VERSION, 3usize as *mut c_void, 0),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_DBC, env3, &mut dbc3), SQL_SUCCESS);
        let mut input3 = b"DSN=mock;\0".to_vec();
        let mut output3 = [0u8; 128];
        let mut output_length3: i16 = 0;
        assert_eq!(
            driver_connect(
                dbc3,
                std::ptr::null_mut(),
                input3.as_mut_ptr(),
                -3,
                output3.as_mut_ptr(),
                output3.len() as i16,
                &mut output_length3,
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc3, &mut stmt3), SQL_SUCCESS);
        assert_eq!(
            tables_w(
                stmt3,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt3),
            *b"08S01"
        );
        assert_eq!(free(SQL_HANDLE_STMT, stmt3), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_DBC, dbc3), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env3), SQL_SUCCESS);
        env_guard.remove("MOCK_SIDECAR_MODE");

        // 16. `SQL_API_SQLTABLES` (54) is shared by the ANSI and wide
        // symbols.
        let mut supported: u16 = 0;
        assert_eq!(get_functions(dbc, 54, &mut supported), SQL_SUCCESS);
        assert_eq!(supported, SQL_TRUE);

        // 17. Invalid handles are SQL_INVALID_HANDLE with no diagnostic.
        assert_eq!(
            tables_w(
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_INVALID_HANDLE
        );
        assert_eq!(
            tables_w(
                dbc,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_INVALID_HANDLE
        );
        let mut dropped: SqlHandle = std::ptr::null_mut();
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut dropped), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_STMT, dropped), SQL_SUCCESS);
        assert_eq!(
            tables_w(
                dropped,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_INVALID_HANDLE
        );
        assert_eq!(disconnect(dbc), SQL_SUCCESS);
        assert_eq!(
            tables_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_INVALID_HANDLE
        );

        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }

    env_guard.remove("MOCK_SIDECAR_REPORT");
    env_guard.remove("MOCK_SIDECAR_MODE");
    env_guard.remove("MOCK_SIDECAR_SQLSTATE");
    env_guard.remove("FLEX_ODBC_CONFIG");
}

/// `SQLColumns` through the real DLL: the sidecar-backed 18-column catalog,
/// the table/column filters, the open-cursor gate, and the empty result set.
#[test]
fn columns_through_the_dll() {
    let mock = mock_sidecar_path();
    assert!(
        mock.is_file(),
        "mock sidecar is not built at {}; run `cargo build -p flex-odbc-test-harness`",
        mock.display()
    );

    let temp = tempfile::tempdir().expect("tempdir");
    let config = temp.path().join("driver.properties");
    std::fs::write(
        &config,
        format!(
            "implementation.cmd=\"{}\"\nprotocol.type=protobuf\nipc.mode=pipe\n",
            mock.display()
        ),
    )
    .expect("write driver.properties");

    // SAFETY: the config-using tests are serialized by CONFIG_ENV_LOCK.
    let _env_lock = CONFIG_ENV_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let env_guard = EnvGuard::new();
    env_guard.set("FLEX_ODBC_CONFIG", &config);

    let library = library();

    // SAFETY: symbols resolved with the signatures the driver exports.
    let alloc: Symbol<'_, AllocHandleFn> =
        unsafe { library.get(b"SQLAllocHandle\0") }.expect("SQLAllocHandle");
    let free: Symbol<'_, FreeHandleFn> =
        unsafe { library.get(b"SQLFreeHandle\0") }.expect("SQLFreeHandle");
    let set_env_attr: Symbol<'_, SetEnvAttrFn> =
        unsafe { library.get(b"SQLSetEnvAttr\0") }.expect("SQLSetEnvAttr");
    let get_diag_rec: Symbol<'_, GetDiagRecFn> =
        unsafe { library.get(b"SQLGetDiagRec\0") }.expect("SQLGetDiagRec");
    let driver_connect: Symbol<'_, DriverConnectFn> =
        unsafe { library.get(b"SQLDriverConnect\0") }.expect("SQLDriverConnect");
    let disconnect: Symbol<'_, DisconnectFn> =
        unsafe { library.get(b"SQLDisconnect\0") }.expect("SQLDisconnect");
    let columns: Symbol<'_, ColumnsFn> =
        unsafe { library.get(b"SQLColumns\0") }.expect("SQLColumns");
    let num_result_cols: Symbol<'_, NumResultColsFn> =
        unsafe { library.get(b"SQLNumResultCols\0") }.expect("SQLNumResultCols");
    let fetch: Symbol<'_, FetchFn> = unsafe { library.get(b"SQLFetch\0") }.expect("SQLFetch");
    let get_data: Symbol<'_, GetDataFn> =
        unsafe { library.get(b"SQLGetData\0") }.expect("SQLGetData");
    let close_cursor: Symbol<'_, CloseCursorFn> =
        unsafe { library.get(b"SQLCloseCursor\0") }.expect("SQLCloseCursor");

    let mut env: SqlHandle = std::ptr::null_mut();
    let mut dbc: SqlHandle = std::ptr::null_mut();
    let mut stmt: SqlHandle = std::ptr::null_mut();
    let mut count: i16 = -1;
    let mut value = [0u8; 32];
    let mut indicator: isize = 0;

    // SAFETY: the driver owns whatever it allocates and we free it below.
    unsafe {
        assert_eq!(
            alloc(SQL_HANDLE_ENV, std::ptr::null_mut(), &mut env),
            SQL_SUCCESS
        );
        assert_eq!(
            set_env_attr(env, SQL_ATTR_ODBC_VERSION, 3usize as *mut c_void, 0),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_DBC, env, &mut dbc), SQL_SUCCESS);

        let mut input = b"DSN=mock;\0".to_vec();
        let mut output = [0u8; 128];
        let mut output_length: i16 = 0;
        assert_eq!(
            driver_connect(
                dbc,
                std::ptr::null_mut(),
                input.as_mut_ptr(),
                -3,
                output.as_mut_ptr(),
                output.len() as i16,
                &mut output_length,
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut stmt), SQL_SUCCESS);

        // All filters null: the sample catalog's 18-column result set.
        assert_eq!(
            (columns)(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 18);
        assert_eq!(fetch(stmt), SQL_SUCCESS);
        // COLUMN_NAME is column 4 and DATA_TYPE is column 5.
        assert_eq!(
            get_data(
                stmt,
                4,
                SQL_C_CHAR,
                value.as_mut_ptr() as *mut c_void,
                value.len() as isize,
                &mut indicator,
            ),
            SQL_SUCCESS
        );
        assert_eq!((indicator, &value[..12]), (11, &b"customer_id\0"[..]));
        assert_eq!(
            get_data(
                stmt,
                5,
                SQL_C_SLONG,
                value.as_mut_ptr() as *mut c_void,
                0,
                &mut indicator,
            ),
            SQL_SUCCESS
        );
        assert_eq!((indicator, &value[..4]), (4, &4_i32.to_le_bytes()[..]));
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // A table filter selects that table's columns; a table + column filter
        // selects one row. The open cursor blocks a second call with 24000.
        let mut customers = b"customers\0".to_vec();
        assert_eq!(
            (columns)(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        let mut rows = 0;
        while fetch(stmt) == SQL_SUCCESS {
            rows += 1;
        }
        assert_eq!(rows, 7, "customers has seven columns");
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        let mut name = b"name\0".to_vec();
        assert_eq!(
            (columns)(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
                name.as_mut_ptr(),
                -3,
            ),
            SQL_SUCCESS
        );
        assert_eq!(fetch(stmt), SQL_SUCCESS);
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(
            (columns)(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
                name.as_mut_ptr(),
                -3,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"24000"
        );
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // No match is a successful, empty result set.
        let mut missing = b"no_such_table_xyz\0".to_vec();
        assert_eq!(
            (columns)(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                missing.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 18);
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // A null handle is invalid; disconnect invalidates a live statement.
        assert_eq!(
            (columns)(
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_INVALID_HANDLE
        );
        assert_eq!(free(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut stmt), SQL_SUCCESS);
        assert_eq!(disconnect(dbc), SQL_SUCCESS);
        assert_eq!(
            (columns)(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_INVALID_HANDLE
        );

        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }

    env_guard.remove("FLEX_ODBC_CONFIG");
}

/// `SQLPrimaryKeys` through the real DLL: the six-column catalog, the
/// `customers`/`orders` keys, literal (non-pattern) matching, the required
/// `TableName` and length gates, the open-cursor and prepared-state rules, and
/// the sidecar rejection/transport mappings.
#[test]
fn primary_keys_through_the_dll() {
    let mock = mock_sidecar_path();
    assert!(
        mock.is_file(),
        "mock sidecar is not built at {}; run `cargo build -p flex-odbc-test-harness`",
        mock.display()
    );

    let temp = tempfile::tempdir().expect("tempdir");
    let config = temp.path().join("driver.properties");
    std::fs::write(
        &config,
        format!(
            "implementation.cmd=\"{}\"\nprotocol.type=protobuf\nipc.mode=pipe\n",
            mock.display()
        ),
    )
    .expect("write driver.properties");

    // SAFETY: the config-using tests are serialized by CONFIG_ENV_LOCK.
    let _env_lock = CONFIG_ENV_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let env_guard = EnvGuard::new();
    env_guard.set("FLEX_ODBC_CONFIG", &config);

    let library = library();

    // SAFETY: symbols resolved with the signatures the driver exports.
    let alloc: Symbol<'_, AllocHandleFn> =
        unsafe { library.get(b"SQLAllocHandle\0") }.expect("SQLAllocHandle");
    let free: Symbol<'_, FreeHandleFn> =
        unsafe { library.get(b"SQLFreeHandle\0") }.expect("SQLFreeHandle");
    let set_env_attr: Symbol<'_, SetEnvAttrFn> =
        unsafe { library.get(b"SQLSetEnvAttr\0") }.expect("SQLSetEnvAttr");
    let get_diag_rec: Symbol<'_, GetDiagRecFn> =
        unsafe { library.get(b"SQLGetDiagRec\0") }.expect("SQLGetDiagRec");
    let driver_connect: Symbol<'_, DriverConnectFn> =
        unsafe { library.get(b"SQLDriverConnect\0") }.expect("SQLDriverConnect");
    let disconnect: Symbol<'_, DisconnectFn> =
        unsafe { library.get(b"SQLDisconnect\0") }.expect("SQLDisconnect");
    let prepare: Symbol<'_, PrepareFn> =
        unsafe { library.get(b"SQLPrepare\0") }.expect("SQLPrepare");
    let exec_direct: Symbol<'_, ExecDirectFn> =
        unsafe { library.get(b"SQLExecDirect\0") }.expect("SQLExecDirect");
    let execute: Symbol<'_, ExecuteFn> =
        unsafe { library.get(b"SQLExecute\0") }.expect("SQLExecute");
    let primary_keys: Symbol<'_, PrimaryKeysFn> =
        unsafe { library.get(b"SQLPrimaryKeys\0") }.expect("SQLPrimaryKeys");
    let num_result_cols: Symbol<'_, NumResultColsFn> =
        unsafe { library.get(b"SQLNumResultCols\0") }.expect("SQLNumResultCols");
    let describe_col: Symbol<'_, DescribeColFn> =
        unsafe { library.get(b"SQLDescribeCol\0") }.expect("SQLDescribeCol");
    let fetch: Symbol<'_, FetchFn> = unsafe { library.get(b"SQLFetch\0") }.expect("SQLFetch");
    let get_data: Symbol<'_, GetDataFn> =
        unsafe { library.get(b"SQLGetData\0") }.expect("SQLGetData");
    let close_cursor: Symbol<'_, CloseCursorFn> =
        unsafe { library.get(b"SQLCloseCursor\0") }.expect("SQLCloseCursor");

    let mut env: SqlHandle = std::ptr::null_mut();
    let mut dbc: SqlHandle = std::ptr::null_mut();
    let mut stmt: SqlHandle = std::ptr::null_mut();
    let mut count: i16 = -1;
    let mut value = [0u8; 64];
    let mut indicator: isize = 0;
    let mut name = [0u8; 64];
    let mut name_length: i16 = 0;
    let mut data_type: i16 = 0;
    let mut column_size: usize = 0;
    let mut decimal_digits: i16 = 0;
    let mut nullable: i16 = 0;

    // SAFETY: the driver owns whatever it allocates and we free it below.
    unsafe {
        assert_eq!(
            alloc(SQL_HANDLE_ENV, std::ptr::null_mut(), &mut env),
            SQL_SUCCESS
        );
        assert_eq!(
            set_env_attr(env, SQL_ATTR_ODBC_VERSION, 3usize as *mut c_void, 0),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_DBC, env, &mut dbc), SQL_SUCCESS);

        let mut input = b"DSN=mock;\0".to_vec();
        let mut output = [0u8; 128];
        let mut output_length: i16 = 0;
        assert_eq!(
            driver_connect(
                dbc,
                std::ptr::null_mut(),
                input.as_mut_ptr(),
                -3,
                output.as_mut_ptr(),
                output.len() as i16,
                &mut output_length,
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut stmt), SQL_SUCCESS);

        // 1. `customers`: the six reference columns and one key row.
        let mut customers = b"customers\0".to_vec();
        assert_eq!(
            (primary_keys)(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
            ),
            SQL_SUCCESS
        );
        assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 6);
        let expected_names = [
            "TABLE_CAT",
            "TABLE_SCHEM",
            "TABLE_NAME",
            "COLUMN_NAME",
            "KEY_SEQ",
            "PK_NAME",
        ];
        for (index, expected) in expected_names.iter().enumerate() {
            let column = (index + 1) as u16;
            assert_eq!(
                describe_col(
                    stmt,
                    column,
                    name.as_mut_ptr(),
                    name.len() as i16,
                    &mut name_length,
                    &mut data_type,
                    &mut column_size,
                    &mut decimal_digits,
                    &mut nullable,
                ),
                SQL_SUCCESS
            );
            assert_eq!(&name[..expected.len()], expected.as_bytes());
        }
        assert_eq!(fetch(stmt), SQL_SUCCESS);
        assert_eq!(
            get_data(
                stmt,
                3,
                SQL_C_CHAR,
                value.as_mut_ptr() as *mut c_void,
                value.len() as isize,
                &mut indicator,
            ),
            SQL_SUCCESS
        );
        assert_eq!((indicator, &value[..9]), (9, &b"customers"[..]));
        assert_eq!(
            get_data(
                stmt,
                4,
                SQL_C_CHAR,
                value.as_mut_ptr() as *mut c_void,
                value.len() as isize,
                &mut indicator,
            ),
            SQL_SUCCESS
        );
        assert_eq!((indicator, &value[..11]), (11, &b"customer_id"[..]));
        assert_eq!(
            get_data(
                stmt,
                5,
                SQL_C_SLONG,
                value.as_mut_ptr() as *mut c_void,
                0,
                &mut indicator,
            ),
            SQL_SUCCESS
        );
        assert_eq!((indicator, &value[..4]), (4, &1_i32.to_le_bytes()[..]));
        assert_eq!(
            get_data(
                stmt,
                6,
                SQL_C_CHAR,
                value.as_mut_ptr() as *mut c_void,
                value.len() as isize,
                &mut indicator,
            ),
            SQL_SUCCESS
        );
        assert_eq!((indicator, &value[..12]), (12, &b"PK_customers"[..]));
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 2. `orders` returns the second table's key.
        let mut orders = b"orders\0".to_vec();
        assert_eq!(
            (primary_keys)(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                orders.as_mut_ptr(),
                -3,
            ),
            SQL_SUCCESS
        );
        assert_eq!(fetch(stmt), SQL_SUCCESS);
        assert_eq!(
            get_data(
                stmt,
                4,
                SQL_C_CHAR,
                value.as_mut_ptr() as *mut c_void,
                value.len() as isize,
                &mut indicator,
            ),
            SQL_SUCCESS
        );
        assert_eq!((indicator, &value[..8]), (8, &b"order_id"[..]));
        assert_eq!(
            get_data(
                stmt,
                6,
                SQL_C_CHAR,
                value.as_mut_ptr() as *mut c_void,
                value.len() as isize,
                &mut indicator,
            ),
            SQL_SUCCESS
        );
        assert_eq!((indicator, &value[..9]), (9, &b"PK_orders"[..]));
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 3. `c%` is literal, not a search pattern: successful empty result.
        let mut wildcard = b"c%\0".to_vec();
        assert_eq!(
            (primary_keys)(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                wildcard.as_mut_ptr(),
                -3,
            ),
            SQL_SUCCESS
        );
        assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 6);
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 4. No match is a successful, empty result set.
        let mut missing = b"no_such_table_xyz\0".to_vec();
        assert_eq!(
            (primary_keys)(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                missing.as_mut_ptr(),
                -3,
            ),
            SQL_SUCCESS
        );
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 5. A null TableName is the reference's required-argument HY009.
        assert_eq!(
            (primary_keys)(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY009"
        );

        // 6. A negative length other than SQL_NTS is HY090.
        assert_eq!(
            (primary_keys)(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -5,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY090"
        );

        // 7. An open cursor is 24000 and the open cursor is not replaced.
        let mut select = b"select customer_id from customers\0".to_vec();
        assert_eq!((exec_direct)(stmt, select.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(
            (primary_keys)(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"24000"
        );
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 8. A successful call clears prepared state: SQLExecute is HY010.
        assert_eq!((prepare)(stmt, select.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(
            (primary_keys)(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
            ),
            SQL_SUCCESS
        );
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        assert_eq!((execute)(stmt), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY010"
        );

        // 9. Invalid handles: null, a DBC, a freed token, and a disconnected
        // connection.
        assert_eq!(
            (primary_keys)(
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
            ),
            SQL_INVALID_HANDLE
        );
        assert_eq!(
            (primary_keys)(
                dbc,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
            ),
            SQL_INVALID_HANDLE
        );
        let mut dropped: SqlHandle = std::ptr::null_mut();
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut dropped), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_STMT, dropped), SQL_SUCCESS);
        assert_eq!(
            (primary_keys)(
                dropped,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
            ),
            SQL_INVALID_HANDLE
        );
        assert_eq!(disconnect(dbc), SQL_SUCCESS);
        assert_eq!(
            (primary_keys)(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
            ),
            SQL_INVALID_HANDLE
        );

        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);

        // 10. A `primary-keys-fail` rejection keeps the sidecar's SQLSTATE.
        env_guard.set("MOCK_SIDECAR_MODE", "primary-keys-fail");
        env_guard.set("MOCK_SIDECAR_SQLSTATE", "HYT00");
        let mut env2: SqlHandle = std::ptr::null_mut();
        let mut dbc2: SqlHandle = std::ptr::null_mut();
        let mut stmt2: SqlHandle = std::ptr::null_mut();
        assert_eq!(
            alloc(SQL_HANDLE_ENV, std::ptr::null_mut(), &mut env2),
            SQL_SUCCESS
        );
        assert_eq!(
            set_env_attr(env2, SQL_ATTR_ODBC_VERSION, 3usize as *mut c_void, 0),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_DBC, env2, &mut dbc2), SQL_SUCCESS);
        let mut input2 = b"DSN=mock;\0".to_vec();
        let mut output2 = [0u8; 128];
        let mut output_length2: i16 = 0;
        assert_eq!(
            driver_connect(
                dbc2,
                std::ptr::null_mut(),
                input2.as_mut_ptr(),
                -3,
                output2.as_mut_ptr(),
                output2.len() as i16,
                &mut output_length2,
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc2, &mut stmt2), SQL_SUCCESS);
        assert_eq!(
            (primary_keys)(
                stmt2,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt2),
            *b"HYT00"
        );
        assert_eq!(free(SQL_HANDLE_STMT, stmt2), SQL_SUCCESS);
        assert_eq!(disconnect(dbc2), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_DBC, dbc2), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env2), SQL_SUCCESS);
        env_guard.remove("MOCK_SIDECAR_MODE");
        env_guard.remove("MOCK_SIDECAR_SQLSTATE");

        // 11. A dead sidecar is 08S01 and is shut down.
        env_guard.set("MOCK_SIDECAR_MODE", "die-after-connect");
        let mut env3: SqlHandle = std::ptr::null_mut();
        let mut dbc3: SqlHandle = std::ptr::null_mut();
        let mut stmt3: SqlHandle = std::ptr::null_mut();
        assert_eq!(
            alloc(SQL_HANDLE_ENV, std::ptr::null_mut(), &mut env3),
            SQL_SUCCESS
        );
        assert_eq!(
            set_env_attr(env3, SQL_ATTR_ODBC_VERSION, 3usize as *mut c_void, 0),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_DBC, env3, &mut dbc3), SQL_SUCCESS);
        let mut input3 = b"DSN=mock;\0".to_vec();
        let mut output3 = [0u8; 128];
        let mut output_length3: i16 = 0;
        assert_eq!(
            driver_connect(
                dbc3,
                std::ptr::null_mut(),
                input3.as_mut_ptr(),
                -3,
                output3.as_mut_ptr(),
                output3.len() as i16,
                &mut output_length3,
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc3, &mut stmt3), SQL_SUCCESS);
        assert_eq!(
            (primary_keys)(
                stmt3,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt3),
            *b"08S01"
        );
        assert_eq!(free(SQL_HANDLE_STMT, stmt3), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_DBC, dbc3), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env3), SQL_SUCCESS);
        env_guard.remove("MOCK_SIDECAR_MODE");
    }

    env_guard.remove("MOCK_SIDECAR_SQLSTATE");
    env_guard.remove("FLEX_ODBC_CONFIG");
}

/// `SQLColumnsW` through the real DLL: UTF-16LE filters, `SQLWCHAR`-counted
/// name lengths, ANSI parity, the eighteen-column catalog, the open-cursor
/// gate, and the inherited sidecar mappings.
#[test]
fn columns_w_through_the_dll() {
    let mock = mock_sidecar_path();
    assert!(
        mock.is_file(),
        "mock sidecar is not built at {}; run `cargo build -p flex-odbc-test-harness`",
        mock.display()
    );

    let temp = tempfile::tempdir().expect("tempdir");
    let config = temp.path().join("driver.properties");
    std::fs::write(
        &config,
        format!(
            "implementation.cmd=\"{}\"\nprotocol.type=protobuf\nipc.mode=pipe\n",
            mock.display()
        ),
    )
    .expect("write driver.properties");
    let report = temp.path().join("report.log");

    // SAFETY: the config-using tests are serialized by CONFIG_ENV_LOCK.
    let _env_lock = CONFIG_ENV_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let env_guard = EnvGuard::new();
    env_guard.set("FLEX_ODBC_CONFIG", &config);
    env_guard.set("MOCK_SIDECAR_REPORT", &report);

    let library = library();

    // SAFETY: symbols resolved with the signatures the driver exports.
    let alloc: Symbol<'_, AllocHandleFn> =
        unsafe { library.get(b"SQLAllocHandle\0") }.expect("SQLAllocHandle");
    let free: Symbol<'_, FreeHandleFn> =
        unsafe { library.get(b"SQLFreeHandle\0") }.expect("SQLFreeHandle");
    let set_env_attr: Symbol<'_, SetEnvAttrFn> =
        unsafe { library.get(b"SQLSetEnvAttr\0") }.expect("SQLSetEnvAttr");
    let get_diag_rec: Symbol<'_, GetDiagRecFn> =
        unsafe { library.get(b"SQLGetDiagRec\0") }.expect("SQLGetDiagRec");
    let driver_connect: Symbol<'_, DriverConnectFn> =
        unsafe { library.get(b"SQLDriverConnect\0") }.expect("SQLDriverConnect");
    let disconnect: Symbol<'_, DisconnectFn> =
        unsafe { library.get(b"SQLDisconnect\0") }.expect("SQLDisconnect");
    let columns: Symbol<'_, ColumnsFn> =
        unsafe { library.get(b"SQLColumns\0") }.expect("SQLColumns");
    let columns_w: Symbol<'_, ColumnsWFn> =
        unsafe { library.get(b"SQLColumnsW\0") }.expect("SQLColumnsW");
    let num_result_cols: Symbol<'_, NumResultColsFn> =
        unsafe { library.get(b"SQLNumResultCols\0") }.expect("SQLNumResultCols");
    let fetch: Symbol<'_, FetchFn> = unsafe { library.get(b"SQLFetch\0") }.expect("SQLFetch");
    let get_data: Symbol<'_, GetDataFn> =
        unsafe { library.get(b"SQLGetData\0") }.expect("SQLGetData");
    let close_cursor: Symbol<'_, CloseCursorFn> =
        unsafe { library.get(b"SQLCloseCursor\0") }.expect("SQLCloseCursor");
    let row_count: Symbol<'_, RowCountFn> =
        unsafe { library.get(b"SQLRowCount\0") }.expect("SQLRowCount");
    let exec_direct: Symbol<'_, ExecDirectFn> =
        unsafe { library.get(b"SQLExecDirect\0") }.expect("SQLExecDirect");
    let prepare: Symbol<'_, PrepareFn> =
        unsafe { library.get(b"SQLPrepare\0") }.expect("SQLPrepare");
    let execute: Symbol<'_, ExecuteFn> =
        unsafe { library.get(b"SQLExecute\0") }.expect("SQLExecute");
    let get_functions: Symbol<'_, GetFunctionsFn> =
        unsafe { library.get(b"SQLGetFunctions\0") }.expect("SQLGetFunctions");

    // The mock reports one generic line per `get_columns` frame.
    let get_columns_frames = || -> usize {
        std::fs::read_to_string(&report)
            .unwrap_or_default()
            .lines()
            .filter(|line| *line == "request get_columns")
            .count()
    };

    let mut env: SqlHandle = std::ptr::null_mut();
    let mut dbc: SqlHandle = std::ptr::null_mut();
    let mut stmt: SqlHandle = std::ptr::null_mut();
    let mut count: i16 = -1;
    let mut rows: isize = 0;

    // SAFETY: the driver owns whatever it allocates and we free it below.
    unsafe {
        assert_eq!(
            alloc(SQL_HANDLE_ENV, std::ptr::null_mut(), &mut env),
            SQL_SUCCESS
        );
        assert_eq!(
            set_env_attr(env, SQL_ATTR_ODBC_VERSION, 3usize as *mut c_void, 0),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_DBC, env, &mut dbc), SQL_SUCCESS);

        let mut input = b"DSN=mock;\0".to_vec();
        let mut output = [0u8; 128];
        let mut output_length: i16 = 0;
        assert_eq!(
            driver_connect(
                dbc,
                std::ptr::null_mut(),
                input.as_mut_ptr(),
                -3,
                output.as_mut_ptr(),
                output.len() as i16,
                &mut output_length,
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut stmt), SQL_SUCCESS);

        // Reads each row's (TABLE_NAME, COLUMN_NAME), consuming the cursor.
        let read_pairs = |statement: SqlHandle| -> Vec<(String, String)> {
            let mut pairs = Vec::new();
            loop {
                let return_code = fetch(statement);
                if return_code == SQL_NO_DATA {
                    break;
                }
                assert_eq!(return_code, SQL_SUCCESS);
                let mut pair = Vec::new();
                for column in [3_u16, 4_u16] {
                    let mut name = [0u8; 32];
                    let mut name_length: isize = 0;
                    assert_eq!(
                        get_data(
                            statement,
                            column,
                            SQL_C_CHAR,
                            name.as_mut_ptr() as *mut c_void,
                            name.len() as isize,
                            &mut name_length,
                        ),
                        SQL_SUCCESS
                    );
                    let text_length = usize::try_from(name_length).expect("text length");
                    pair.push(String::from_utf8(name[..text_length].to_vec()).expect("utf8"));
                }
                pairs.push((pair[0].clone(), pair[1].clone()));
            }
            pairs
        };

        // Reads each row's COLUMN_NAME, consuming the cursor.
        let read_columns = |statement: SqlHandle| -> Vec<String> {
            let mut names = Vec::new();
            loop {
                let return_code = fetch(statement);
                if return_code == SQL_NO_DATA {
                    break;
                }
                assert_eq!(return_code, SQL_SUCCESS);
                let mut name = [0u8; 32];
                let mut name_length: isize = 0;
                assert_eq!(
                    get_data(
                        statement,
                        4,
                        SQL_C_CHAR,
                        name.as_mut_ptr() as *mut c_void,
                        name.len() as isize,
                        &mut name_length,
                    ),
                    SQL_SUCCESS
                );
                let text_length = usize::try_from(name_length).expect("text length");
                names.push(String::from_utf8(name[..text_length].to_vec()).expect("utf8"));
            }
            names
        };

        // 1. All filters null: the sample catalog's eighteen columns.
        assert_eq!(
            columns_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 18);
        assert_eq!(fetch(stmt), SQL_SUCCESS);
        let mut value = [0u8; 32];
        let mut indicator: isize = 0;
        // COLUMN_NAME is column 4 and DATA_TYPE is column 5.
        assert_eq!(
            get_data(
                stmt,
                4,
                SQL_C_CHAR,
                value.as_mut_ptr() as *mut c_void,
                value.len() as isize,
                &mut indicator,
            ),
            SQL_SUCCESS
        );
        assert_eq!((indicator, &value[..12]), (11, &b"customer_id\0"[..]));
        assert_eq!(
            get_data(
                stmt,
                5,
                SQL_C_SLONG,
                value.as_mut_ptr() as *mut c_void,
                0,
                &mut indicator,
            ),
            SQL_SUCCESS
        );
        assert_eq!((indicator, &value[..4]), (4, &4_i32.to_le_bytes()[..]));
        // Finish the first row, then read the remaining pairs.
        let mut first_row = Vec::new();
        {
            let mut name = [0u8; 32];
            let mut name_length: isize = 0;
            assert_eq!(
                get_data(
                    stmt,
                    3,
                    SQL_C_CHAR,
                    name.as_mut_ptr() as *mut c_void,
                    name.len() as isize,
                    &mut name_length,
                ),
                SQL_SUCCESS
            );
            let text_length = usize::try_from(name_length).expect("text length");
            first_row.push(String::from_utf8(name[..text_length].to_vec()).expect("utf8"));
        }
        let mut all_pairs = vec![(first_row.remove(0), "customer_id".to_owned())];
        all_pairs.extend(read_pairs(stmt));
        assert_eq!(all_pairs.len(), 14);
        assert_eq!(row_count(stmt, &mut rows), SQL_SUCCESS);
        assert_eq!(rows, -1);
        let mut state = [0u8; 6];
        let mut native_error: i32 = 0;
        let mut message = [0u8; 64];
        let mut message_length: i16 = 0;
        assert_eq!(
            get_diag_rec(
                SQL_HANDLE_STMT,
                stmt,
                1,
                state.as_mut_ptr(),
                &mut native_error,
                message.as_mut_ptr(),
                message.len() as i16,
                &mut message_length,
            ),
            SQL_NO_DATA
        );
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 2. ANSI parity: the same eighteen columns and fourteen pairs.
        assert_eq!(
            (columns)(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 18);
        assert_eq!(read_pairs(stmt), all_pairs);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 3. Table filter selects that table's seven columns.
        let mut customers = wide("customers");
        assert_eq!(
            columns_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 18);
        let customer_pairs = read_pairs(stmt);
        assert_eq!(customer_pairs.len(), 7);
        assert!(customer_pairs.iter().all(|(table, _)| table == "customers"));
        assert_eq!(customer_pairs[0].1, "customer_id");
        assert_eq!(row_count(stmt, &mut rows), SQL_SUCCESS);
        assert_eq!(rows, -1);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 4. Table + column filter selects one row.
        let mut name = wide("name");
        assert_eq!(
            columns_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
                name.as_mut_ptr(),
                -3,
            ),
            SQL_SUCCESS
        );
        assert_eq!(
            read_pairs(stmt),
            vec![("customers".to_owned(), "name".to_owned())]
        );
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 5. `NameLength4` counts `SQLWCHAR` units: 2 selects `c%`.
        let mut c_pattern = wide("c%");
        assert_eq!(
            columns_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
                c_pattern.as_mut_ptr(),
                2,
            ),
            SQL_SUCCESS
        );
        assert_eq!(
            read_columns(stmt),
            vec![
                "customer_id".to_owned(),
                "country".to_owned(),
                "created_at".to_owned(),
                "credit_limit".to_owned(),
            ]
        );
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 6. Column wildcard `%e%` selects the five columns containing `e`.
        let mut e_pattern = wide("%e%");
        assert_eq!(
            columns_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
                e_pattern.as_mut_ptr(),
                -3,
            ),
            SQL_SUCCESS
        );
        assert_eq!(
            read_columns(stmt),
            vec![
                "customer_id".to_owned(),
                "name".to_owned(),
                "created_at".to_owned(),
                "credit_limit".to_owned(),
                "active".to_owned(),
            ]
        );
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 7. No match: a successful, empty eighteen-column result set.
        let mut missing = wide("no_such_table_xyz");
        assert_eq!(
            columns_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                missing.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 18);
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(row_count(stmt, &mut rows), SQL_SUCCESS);
        assert_eq!(rows, 0);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 8. An empty string matches only the empty name; null is
        // unconstrained.
        let mut empty = wide("");
        assert_eq!(
            columns_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                empty.as_mut_ptr(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        assert_eq!(
            columns_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                empty.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        assert_eq!(
            columns_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
                empty.as_mut_ptr(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        assert_eq!(
            columns_w(
                stmt,
                empty.as_mut_ptr(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        assert_eq!(
            columns_w(
                stmt,
                std::ptr::null_mut(),
                0,
                empty.as_mut_ptr(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        assert_eq!(
            columns_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(read_pairs(stmt), all_pairs);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 9. A negative length other than SQL_NTS on a non-null pointer is
        // HY090, installs nothing, and sends no request.
        let frames_before_negative = get_columns_frames();
        let mut bad = wide("x");
        assert_eq!(
            columns_w(
                stmt,
                bad.as_mut_ptr(),
                -5,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY090"
        );
        assert_eq!(num_result_cols(stmt, &mut count), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY010"
        );

        assert_eq!(
            columns_w(
                stmt,
                std::ptr::null_mut(),
                0,
                bad.as_mut_ptr(),
                -5,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY090"
        );
        assert_eq!(num_result_cols(stmt, &mut count), SQL_ERROR);

        assert_eq!(
            columns_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                bad.as_mut_ptr(),
                -5,
                std::ptr::null_mut(),
                0,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY090"
        );
        assert_eq!(num_result_cols(stmt, &mut count), SQL_ERROR);

        assert_eq!(
            columns_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                bad.as_mut_ptr(),
                -5,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY090"
        );
        assert_eq!(num_result_cols(stmt, &mut count), SQL_ERROR);
        assert_eq!(get_columns_frames(), frames_before_negative);

        // 10. A null pointer ignores its length; only a non-null pointer's
        // length is checked.
        assert_eq!(
            columns_w(
                stmt,
                std::ptr::null_mut(),
                -5,
                std::ptr::null_mut(),
                -5,
                std::ptr::null_mut(),
                -5,
                std::ptr::null_mut(),
                -5,
            ),
            SQL_SUCCESS
        );
        assert_eq!(read_pairs(stmt), all_pairs);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        assert_eq!(
            columns_w(
                stmt,
                std::ptr::null_mut(),
                -5,
                std::ptr::null_mut(),
                -5,
                bad.as_mut_ptr(),
                -5,
                std::ptr::null_mut(),
                -5,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY090"
        );

        // 11. An open cursor is 24000 before the length checks.
        let mut two_columns =
            b"select customer_id, name from customers order by customer_id\0".to_vec();
        assert_eq!(exec_direct(stmt, two_columns.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(
            columns_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                bad.as_mut_ptr(),
                -5,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"24000"
        );
        assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 2);
        assert_eq!(
            columns_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"24000"
        );
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 12. A successful catalog call clears the prepared state.
        let mut prepared = b"select credit_limit from customers order by customer_id\0".to_vec();
        assert_eq!(prepare(stmt, prepared.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(
            columns_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        assert_eq!(execute(stmt), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY010"
        );

        // 13. One `get_columns` frame for a successful call, none for HY090.
        let frames_before = get_columns_frames();
        assert_eq!(
            columns_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        let frames_after = get_columns_frames();
        assert_eq!(frames_after, frames_before + 1);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        assert_eq!(
            columns_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                bad.as_mut_ptr(),
                -5,
            ),
            SQL_ERROR
        );
        assert_eq!(get_columns_frames(), frames_after);

        // 14. A `columns-fail` rejection keeps the sidecar's SQLSTATE. The
        // mock reads its mode at spawn, so this needs a fresh environment.
        env_guard.set("MOCK_SIDECAR_MODE", "columns-fail");
        env_guard.set("MOCK_SIDECAR_SQLSTATE", "HYT00");
        let mut env2: SqlHandle = std::ptr::null_mut();
        let mut dbc2: SqlHandle = std::ptr::null_mut();
        let mut stmt2: SqlHandle = std::ptr::null_mut();
        assert_eq!(
            alloc(SQL_HANDLE_ENV, std::ptr::null_mut(), &mut env2),
            SQL_SUCCESS
        );
        assert_eq!(
            set_env_attr(env2, SQL_ATTR_ODBC_VERSION, 3usize as *mut c_void, 0),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_DBC, env2, &mut dbc2), SQL_SUCCESS);
        let mut input2 = b"DSN=mock;\0".to_vec();
        let mut output2 = [0u8; 128];
        let mut output_length2: i16 = 0;
        assert_eq!(
            driver_connect(
                dbc2,
                std::ptr::null_mut(),
                input2.as_mut_ptr(),
                -3,
                output2.as_mut_ptr(),
                output2.len() as i16,
                &mut output_length2,
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc2, &mut stmt2), SQL_SUCCESS);
        assert_eq!(
            columns_w(
                stmt2,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt2),
            *b"HYT00"
        );
        assert_eq!(free(SQL_HANDLE_STMT, stmt2), SQL_SUCCESS);
        assert_eq!(disconnect(dbc2), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_DBC, dbc2), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env2), SQL_SUCCESS);
        env_guard.remove("MOCK_SIDECAR_MODE");
        env_guard.remove("MOCK_SIDECAR_SQLSTATE");

        // 15. A dead sidecar is 08S01 and is shut down.
        env_guard.set("MOCK_SIDECAR_MODE", "die-after-connect");
        let mut env3: SqlHandle = std::ptr::null_mut();
        let mut dbc3: SqlHandle = std::ptr::null_mut();
        let mut stmt3: SqlHandle = std::ptr::null_mut();
        assert_eq!(
            alloc(SQL_HANDLE_ENV, std::ptr::null_mut(), &mut env3),
            SQL_SUCCESS
        );
        assert_eq!(
            set_env_attr(env3, SQL_ATTR_ODBC_VERSION, 3usize as *mut c_void, 0),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_DBC, env3, &mut dbc3), SQL_SUCCESS);
        let mut input3 = b"DSN=mock;\0".to_vec();
        let mut output3 = [0u8; 128];
        let mut output_length3: i16 = 0;
        assert_eq!(
            driver_connect(
                dbc3,
                std::ptr::null_mut(),
                input3.as_mut_ptr(),
                -3,
                output3.as_mut_ptr(),
                output3.len() as i16,
                &mut output_length3,
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc3, &mut stmt3), SQL_SUCCESS);
        assert_eq!(
            columns_w(
                stmt3,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt3),
            *b"08S01"
        );
        assert_eq!(free(SQL_HANDLE_STMT, stmt3), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_DBC, dbc3), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env3), SQL_SUCCESS);
        env_guard.remove("MOCK_SIDECAR_MODE");

        // 16. `SQL_API_SQLCOLUMNS` (40) is shared by the ANSI and wide
        // symbols.
        let mut supported: u16 = 0;
        assert_eq!(get_functions(dbc, 40, &mut supported), SQL_SUCCESS);
        assert_eq!(supported, SQL_TRUE);

        // 17. Invalid handles are SQL_INVALID_HANDLE with no diagnostic.
        assert_eq!(
            columns_w(
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_INVALID_HANDLE
        );
        assert_eq!(
            columns_w(
                dbc,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_INVALID_HANDLE
        );
        let mut dropped: SqlHandle = std::ptr::null_mut();
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut dropped), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_STMT, dropped), SQL_SUCCESS);
        assert_eq!(
            columns_w(
                dropped,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_INVALID_HANDLE
        );
        assert_eq!(disconnect(dbc), SQL_SUCCESS);
        assert_eq!(
            columns_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_INVALID_HANDLE
        );

        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }

    env_guard.remove("MOCK_SIDECAR_REPORT");
    env_guard.remove("MOCK_SIDECAR_MODE");
    env_guard.remove("MOCK_SIDECAR_SQLSTATE");
    env_guard.remove("FLEX_ODBC_CONFIG");
}

/// `SQLStatistics` through the real DLL: the thirteen-column catalog, the
/// table statistic and its primary-key index, literal (non-pattern) table
/// matching, the required `TableName` and length gates, the open-cursor and
/// prepared-state rules, and the invalid-handle mappings.
#[test]
fn statistics_through_the_dll() {
    let mock = mock_sidecar_path();
    assert!(
        mock.is_file(),
        "mock sidecar is not built at {}; run `cargo build -p flex-odbc-test-harness`",
        mock.display()
    );

    let temp = tempfile::tempdir().expect("tempdir");
    let config = temp.path().join("driver.properties");
    std::fs::write(
        &config,
        format!(
            "implementation.cmd=\"{}\"\nprotocol.type=protobuf\nipc.mode=pipe\n",
            mock.display()
        ),
    )
    .expect("write driver.properties");

    // SAFETY: the config-using tests are serialized by CONFIG_ENV_LOCK.
    let _env_lock = CONFIG_ENV_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let env_guard = EnvGuard::new();
    env_guard.set("FLEX_ODBC_CONFIG", &config);

    let library = library();

    // SAFETY: symbols resolved with the signatures the driver exports.
    let alloc: Symbol<'_, AllocHandleFn> =
        unsafe { library.get(b"SQLAllocHandle\0") }.expect("SQLAllocHandle");
    let free: Symbol<'_, FreeHandleFn> =
        unsafe { library.get(b"SQLFreeHandle\0") }.expect("SQLFreeHandle");
    let set_env_attr: Symbol<'_, SetEnvAttrFn> =
        unsafe { library.get(b"SQLSetEnvAttr\0") }.expect("SQLSetEnvAttr");
    let get_diag_rec: Symbol<'_, GetDiagRecFn> =
        unsafe { library.get(b"SQLGetDiagRec\0") }.expect("SQLGetDiagRec");
    let driver_connect: Symbol<'_, DriverConnectFn> =
        unsafe { library.get(b"SQLDriverConnect\0") }.expect("SQLDriverConnect");
    let disconnect: Symbol<'_, DisconnectFn> =
        unsafe { library.get(b"SQLDisconnect\0") }.expect("SQLDisconnect");
    let prepare: Symbol<'_, PrepareFn> =
        unsafe { library.get(b"SQLPrepare\0") }.expect("SQLPrepare");
    let exec_direct: Symbol<'_, ExecDirectFn> =
        unsafe { library.get(b"SQLExecDirect\0") }.expect("SQLExecDirect");
    let execute: Symbol<'_, ExecuteFn> =
        unsafe { library.get(b"SQLExecute\0") }.expect("SQLExecute");
    let statistics: Symbol<'_, StatisticsFn> =
        unsafe { library.get(b"SQLStatistics\0") }.expect("SQLStatistics");
    let num_result_cols: Symbol<'_, NumResultColsFn> =
        unsafe { library.get(b"SQLNumResultCols\0") }.expect("SQLNumResultCols");
    let describe_col: Symbol<'_, DescribeColFn> =
        unsafe { library.get(b"SQLDescribeCol\0") }.expect("SQLDescribeCol");
    let row_count: Symbol<'_, RowCountFn> =
        unsafe { library.get(b"SQLRowCount\0") }.expect("SQLRowCount");
    let fetch: Symbol<'_, FetchFn> = unsafe { library.get(b"SQLFetch\0") }.expect("SQLFetch");
    let get_data: Symbol<'_, GetDataFn> =
        unsafe { library.get(b"SQLGetData\0") }.expect("SQLGetData");
    let close_cursor: Symbol<'_, CloseCursorFn> =
        unsafe { library.get(b"SQLCloseCursor\0") }.expect("SQLCloseCursor");

    let mut env: SqlHandle = std::ptr::null_mut();
    let mut dbc: SqlHandle = std::ptr::null_mut();
    let mut stmt: SqlHandle = std::ptr::null_mut();
    let mut count: i16 = -1;
    let mut value = [0u8; 64];
    let mut indicator: isize = 0;
    let mut name = [0u8; 64];
    let mut name_length: i16 = 0;
    let mut data_type: i16 = 0;
    let mut column_size: usize = 0;
    let mut decimal_digits: i16 = 0;
    let mut nullable: i16 = 0;
    let mut rows: isize = 0;

    // SAFETY: the driver owns whatever it allocates and we free it below.
    unsafe {
        assert_eq!(
            alloc(SQL_HANDLE_ENV, std::ptr::null_mut(), &mut env),
            SQL_SUCCESS
        );
        assert_eq!(
            set_env_attr(env, SQL_ATTR_ODBC_VERSION, 3usize as *mut c_void, 0),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_DBC, env, &mut dbc), SQL_SUCCESS);

        let mut input = b"DSN=mock;\0".to_vec();
        let mut output = [0u8; 128];
        let mut output_length: i16 = 0;
        assert_eq!(
            driver_connect(
                dbc,
                std::ptr::null_mut(),
                input.as_mut_ptr(),
                -3,
                output.as_mut_ptr(),
                output.len() as i16,
                &mut output_length,
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut stmt), SQL_SUCCESS);

        // 1. `customers`: the thirteen columns, the table statistic, and the
        // index row.
        let mut customers = b"customers\0".to_vec();
        assert_eq!(
            (statistics)(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
                SQL_INDEX_ALL,
                SQL_QUICK,
            ),
            SQL_SUCCESS
        );
        assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 13);
        assert_eq!(row_count(stmt, &mut rows), SQL_SUCCESS);
        assert_eq!(rows, -1);
        assert_eq!(
            describe_col(
                stmt,
                1,
                name.as_mut_ptr(),
                name.len() as i16,
                &mut name_length,
                &mut data_type,
                &mut column_size,
                &mut decimal_digits,
                &mut nullable,
            ),
            SQL_SUCCESS
        );
        assert_eq!(&name[..9], b"TABLE_CAT");
        assert_eq!(fetch(stmt), SQL_SUCCESS);
        // The table statistic's catalog is NULL and its TYPE is 0.
        assert_eq!(
            get_data(
                stmt,
                1,
                SQL_C_CHAR,
                value.as_mut_ptr() as *mut c_void,
                value.len() as isize,
                &mut indicator,
            ),
            SQL_SUCCESS
        );
        assert_eq!(indicator, SQL_NULL_DATA);
        assert_eq!(
            get_data(
                stmt,
                3,
                SQL_C_CHAR,
                value.as_mut_ptr() as *mut c_void,
                value.len() as isize,
                &mut indicator,
            ),
            SQL_SUCCESS
        );
        assert_eq!((indicator, &value[..9]), (9, &b"customers"[..]));
        assert_eq!(
            get_data(
                stmt,
                7,
                SQL_C_SLONG,
                value.as_mut_ptr() as *mut c_void,
                0,
                &mut indicator,
            ),
            SQL_SUCCESS
        );
        let type_code = i32::from_ne_bytes(value[..4].try_into().expect("i32 bytes"));
        assert_eq!(type_code, 0);
        assert_eq!(fetch(stmt), SQL_SUCCESS);
        assert_eq!(
            get_data(
                stmt,
                6,
                SQL_C_CHAR,
                value.as_mut_ptr() as *mut c_void,
                value.len() as isize,
                &mut indicator,
            ),
            SQL_SUCCESS
        );
        assert_eq!((indicator, &value[..12]), (12, &b"PK_customers"[..]));
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(row_count(stmt, &mut rows), SQL_SUCCESS);
        assert_eq!(rows, -1);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 1b. `SQL_INDEX_UNIQUE` keeps the table statistic and the unique
        // index.
        assert_eq!(
            (statistics)(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
                SQL_INDEX_UNIQUE,
                SQL_QUICK,
            ),
            SQL_SUCCESS
        );
        assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 13);
        assert_eq!(fetch(stmt), SQL_SUCCESS);
        assert_eq!(fetch(stmt), SQL_SUCCESS);
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 2. The table name is literal and not a search pattern.
        let mut percent = b"c%\0".to_vec();
        assert_eq!(
            (statistics)(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                percent.as_mut_ptr(),
                -3,
                SQL_INDEX_ALL,
                SQL_QUICK,
            ),
            SQL_SUCCESS
        );
        assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 13);
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(row_count(stmt, &mut rows), SQL_SUCCESS);
        assert_eq!(rows, 0);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 3. A null TableName is HY009.
        assert_eq!(
            (statistics)(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                SQL_INDEX_ALL,
                SQL_QUICK,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY009"
        );

        // 4. A negative length other than SQL_NTS is HY090.
        assert_eq!(
            (statistics)(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -5,
                SQL_INDEX_ALL,
                SQL_QUICK,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY090"
        );

        // 5. An open cursor is 24000 before any state change.
        let mut select = b"select customer_id, name from customers order by customer_id\0".to_vec();
        assert_eq!(exec_direct(stmt, select.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(
            (statistics)(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
                SQL_INDEX_ALL,
                SQL_QUICK,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"24000"
        );
        // The open cursor is untouched.
        assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 2);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 6. A successful call clears prepared state: SQLExecute is HY010.
        let mut prepared = b"select customer_id from customers order by customer_id\0".to_vec();
        assert_eq!((prepare)(stmt, prepared.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(
            (statistics)(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
                SQL_INDEX_ALL,
                SQL_QUICK,
            ),
            SQL_SUCCESS
        );
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        assert_eq!((execute)(stmt), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY010"
        );

        // 7. Invalid handles: null, a DBC, a freed token, and a disconnected
        // connection.
        assert_eq!(
            (statistics)(
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
                SQL_INDEX_ALL,
                SQL_QUICK,
            ),
            SQL_INVALID_HANDLE
        );
        assert_eq!(
            (statistics)(
                dbc,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
                SQL_INDEX_ALL,
                SQL_QUICK,
            ),
            SQL_INVALID_HANDLE
        );
        let mut dropped: SqlHandle = std::ptr::null_mut();
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut dropped), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_STMT, dropped), SQL_SUCCESS);
        assert_eq!(
            (statistics)(
                dropped,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
                SQL_INDEX_ALL,
                SQL_QUICK,
            ),
            SQL_INVALID_HANDLE
        );
        assert_eq!(disconnect(dbc), SQL_SUCCESS);
        assert_eq!(
            (statistics)(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
                SQL_INDEX_ALL,
                SQL_QUICK,
            ),
            SQL_INVALID_HANDLE
        );

        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }

    env_guard.remove("FLEX_ODBC_CONFIG");
}

/// `SQLProcedures` through the real DLL: the eight-column catalog, the sample
/// procedures, the literal catalog versus the schema/procedure patterns, the
/// negative-length gate, the open-cursor and prepared-state rules, and the
/// invalid-handle mappings.
#[test]
fn procedures_through_the_dll() {
    let mock = mock_sidecar_path();
    assert!(
        mock.is_file(),
        "mock sidecar is not built at {}; run `cargo build -p flex-odbc-test-harness`",
        mock.display()
    );

    let temp = tempfile::tempdir().expect("tempdir");
    let config = temp.path().join("driver.properties");
    std::fs::write(
        &config,
        format!(
            "implementation.cmd=\"{}\"\nprotocol.type=protobuf\nipc.mode=pipe\n",
            mock.display()
        ),
    )
    .expect("write driver.properties");

    // SAFETY: the config-using tests are serialized by CONFIG_ENV_LOCK.
    let _env_lock = CONFIG_ENV_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let env_guard = EnvGuard::new();
    env_guard.set("FLEX_ODBC_CONFIG", &config);

    let library = library();

    // SAFETY: symbols resolved with the signatures the driver exports.
    let alloc: Symbol<'_, AllocHandleFn> =
        unsafe { library.get(b"SQLAllocHandle\0") }.expect("SQLAllocHandle");
    let free: Symbol<'_, FreeHandleFn> =
        unsafe { library.get(b"SQLFreeHandle\0") }.expect("SQLFreeHandle");
    let set_env_attr: Symbol<'_, SetEnvAttrFn> =
        unsafe { library.get(b"SQLSetEnvAttr\0") }.expect("SQLSetEnvAttr");
    let get_diag_rec: Symbol<'_, GetDiagRecFn> =
        unsafe { library.get(b"SQLGetDiagRec\0") }.expect("SQLGetDiagRec");
    let driver_connect: Symbol<'_, DriverConnectFn> =
        unsafe { library.get(b"SQLDriverConnect\0") }.expect("SQLDriverConnect");
    let disconnect: Symbol<'_, DisconnectFn> =
        unsafe { library.get(b"SQLDisconnect\0") }.expect("SQLDisconnect");
    let prepare: Symbol<'_, PrepareFn> =
        unsafe { library.get(b"SQLPrepare\0") }.expect("SQLPrepare");
    let exec_direct: Symbol<'_, ExecDirectFn> =
        unsafe { library.get(b"SQLExecDirect\0") }.expect("SQLExecDirect");
    let execute: Symbol<'_, ExecuteFn> =
        unsafe { library.get(b"SQLExecute\0") }.expect("SQLExecute");
    let procedures: Symbol<'_, ProceduresFn> =
        unsafe { library.get(b"SQLProcedures\0") }.expect("SQLProcedures");
    let num_result_cols: Symbol<'_, NumResultColsFn> =
        unsafe { library.get(b"SQLNumResultCols\0") }.expect("SQLNumResultCols");
    let describe_col: Symbol<'_, DescribeColFn> =
        unsafe { library.get(b"SQLDescribeCol\0") }.expect("SQLDescribeCol");
    let row_count: Symbol<'_, RowCountFn> =
        unsafe { library.get(b"SQLRowCount\0") }.expect("SQLRowCount");
    let fetch: Symbol<'_, FetchFn> = unsafe { library.get(b"SQLFetch\0") }.expect("SQLFetch");
    let get_data: Symbol<'_, GetDataFn> =
        unsafe { library.get(b"SQLGetData\0") }.expect("SQLGetData");
    let close_cursor: Symbol<'_, CloseCursorFn> =
        unsafe { library.get(b"SQLCloseCursor\0") }.expect("SQLCloseCursor");

    let mut env: SqlHandle = std::ptr::null_mut();
    let mut dbc: SqlHandle = std::ptr::null_mut();
    let mut stmt: SqlHandle = std::ptr::null_mut();
    let mut count: i16 = -1;
    let mut value = [0u8; 64];
    let mut indicator: isize = 0;
    let mut name = [0u8; 64];
    let mut name_length: i16 = 0;
    let mut data_type: i16 = 0;
    let mut column_size: usize = 0;
    let mut decimal_digits: i16 = 0;
    let mut nullable: i16 = 0;
    let mut rows: isize = 0;

    // SAFETY: the driver owns whatever it allocates and we free it below.
    unsafe {
        assert_eq!(
            alloc(SQL_HANDLE_ENV, std::ptr::null_mut(), &mut env),
            SQL_SUCCESS
        );
        assert_eq!(
            set_env_attr(env, SQL_ATTR_ODBC_VERSION, 3usize as *mut c_void, 0),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_DBC, env, &mut dbc), SQL_SUCCESS);

        let mut input = b"DSN=mock;\0".to_vec();
        let mut output = [0u8; 128];
        let mut output_length: i16 = 0;
        assert_eq!(
            driver_connect(
                dbc,
                std::ptr::null_mut(),
                input.as_mut_ptr(),
                -3,
                output.as_mut_ptr(),
                output.len() as i16,
                &mut output_length,
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut stmt), SQL_SUCCESS);

        // 1. Unfiltered: the eight-column catalog and both sample procedures.
        assert_eq!(
            (procedures)(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 8);
        assert_eq!(row_count(stmt, &mut rows), SQL_SUCCESS);
        assert_eq!(rows, -1);
        assert_eq!(
            describe_col(
                stmt,
                1,
                name.as_mut_ptr(),
                name.len() as i16,
                &mut name_length,
                &mut data_type,
                &mut column_size,
                &mut decimal_digits,
                &mut nullable,
            ),
            SQL_SUCCESS
        );
        assert_eq!(&name[..13], b"PROCEDURE_CAT");
        assert_eq!(fetch(stmt), SQL_SUCCESS);
        assert_eq!(
            get_data(
                stmt,
                1,
                SQL_C_CHAR,
                value.as_mut_ptr() as *mut c_void,
                value.len() as isize,
                &mut indicator,
            ),
            SQL_SUCCESS
        );
        assert_eq!(indicator, SQL_NULL_DATA);
        assert_eq!(
            get_data(
                stmt,
                2,
                SQL_C_CHAR,
                value.as_mut_ptr() as *mut c_void,
                value.len() as isize,
                &mut indicator,
            ),
            SQL_SUCCESS
        );
        assert_eq!((indicator, &value[..3]), (3, &b"dbo"[..]));
        assert_eq!(
            get_data(
                stmt,
                3,
                SQL_C_CHAR,
                value.as_mut_ptr() as *mut c_void,
                value.len() as isize,
                &mut indicator,
            ),
            SQL_SUCCESS
        );
        assert_eq!((indicator, &value[..13]), (13, &b"usp_customers"[..]));
        assert_eq!(
            get_data(
                stmt,
                8,
                SQL_C_SLONG,
                value.as_mut_ptr() as *mut c_void,
                0,
                &mut indicator,
            ),
            SQL_SUCCESS
        );
        let type_code = i32::from_ne_bytes(value[..4].try_into().expect("i32 bytes"));
        assert_eq!(type_code, 2);
        assert_eq!(fetch(stmt), SQL_SUCCESS);
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 2. The catalog is literal, not a search pattern.
        let mut percent = b"fl%\0".to_vec();
        assert_eq!(
            (procedures)(
                stmt,
                percent.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 8);
        assert_eq!(row_count(stmt, &mut rows), SQL_SUCCESS);
        assert_eq!(rows, 0);
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 3. The schema is a search pattern.
        let mut schema = b"d%\0".to_vec();
        assert_eq!(
            (procedures)(
                stmt,
                std::ptr::null_mut(),
                0,
                schema.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(fetch(stmt), SQL_SUCCESS);
        assert_eq!(fetch(stmt), SQL_SUCCESS);
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 4. The procedure name is a search pattern and `_` is one character.
        let mut proc_pattern = b"usp_customer_\0".to_vec();
        assert_eq!(
            (procedures)(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                proc_pattern.as_mut_ptr(),
                -3,
            ),
            SQL_SUCCESS
        );
        assert_eq!(fetch(stmt), SQL_SUCCESS);
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 5. A negative length other than SQL_NTS is HY090.
        let mut negative = b"usp_customers\0".to_vec();
        assert_eq!(
            (procedures)(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                negative.as_mut_ptr(),
                -5,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY090"
        );

        // 6. An open cursor is 24000 before any state change.
        let mut select = b"select customer_id, name from customers order by customer_id\0".to_vec();
        assert_eq!((exec_direct)(stmt, select.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(
            (procedures)(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"24000"
        );
        // The open cursor is untouched.
        assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 2);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 7. A successful call clears prepared state: SQLExecute is HY010.
        let mut prepared = b"select customer_id from customers order by customer_id\0".to_vec();
        assert_eq!((prepare)(stmt, prepared.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(
            (procedures)(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        assert_eq!((execute)(stmt), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY010"
        );

        // 8. Invalid handles: null, a DBC, a freed token, and a disconnected
        // connection.
        assert_eq!(
            (procedures)(
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_INVALID_HANDLE
        );
        assert_eq!(
            (procedures)(
                dbc,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_INVALID_HANDLE
        );
        let mut dropped: SqlHandle = std::ptr::null_mut();
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut dropped), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_STMT, dropped), SQL_SUCCESS);
        assert_eq!(
            (procedures)(
                dropped,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_INVALID_HANDLE
        );
        assert_eq!(disconnect(dbc), SQL_SUCCESS);
        assert_eq!(
            (procedures)(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_INVALID_HANDLE
        );

        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }

    env_guard.remove("FLEX_ODBC_CONFIG");
}

/// `SQLTablePrivileges` through the real DLL: the seven-column catalog, the
/// sample privileges, the literal catalog versus the schema/table patterns,
/// the negative-length gate, the open-cursor and prepared-state rules, and the
/// invalid-handle mappings.
#[test]
fn table_privileges_through_the_dll() {
    let mock = mock_sidecar_path();
    assert!(
        mock.is_file(),
        "mock sidecar is not built at {}; run `cargo build -p flex-odbc-test-harness`",
        mock.display()
    );

    let temp = tempfile::tempdir().expect("tempdir");
    let config = temp.path().join("driver.properties");
    std::fs::write(
        &config,
        format!(
            "implementation.cmd=\"{}\"\nprotocol.type=protobuf\nipc.mode=pipe\n",
            mock.display()
        ),
    )
    .expect("write driver.properties");

    // SAFETY: the config-using tests are serialized by CONFIG_ENV_LOCK.
    let _env_lock = CONFIG_ENV_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let env_guard = EnvGuard::new();
    env_guard.set("FLEX_ODBC_CONFIG", &config);

    let library = library();

    // SAFETY: symbols resolved with the signatures the driver exports.
    let alloc: Symbol<'_, AllocHandleFn> =
        unsafe { library.get(b"SQLAllocHandle\0") }.expect("SQLAllocHandle");
    let free: Symbol<'_, FreeHandleFn> =
        unsafe { library.get(b"SQLFreeHandle\0") }.expect("SQLFreeHandle");
    let set_env_attr: Symbol<'_, SetEnvAttrFn> =
        unsafe { library.get(b"SQLSetEnvAttr\0") }.expect("SQLSetEnvAttr");
    let get_diag_rec: Symbol<'_, GetDiagRecFn> =
        unsafe { library.get(b"SQLGetDiagRec\0") }.expect("SQLGetDiagRec");
    let driver_connect: Symbol<'_, DriverConnectFn> =
        unsafe { library.get(b"SQLDriverConnect\0") }.expect("SQLDriverConnect");
    let disconnect: Symbol<'_, DisconnectFn> =
        unsafe { library.get(b"SQLDisconnect\0") }.expect("SQLDisconnect");
    let prepare: Symbol<'_, PrepareFn> =
        unsafe { library.get(b"SQLPrepare\0") }.expect("SQLPrepare");
    let exec_direct: Symbol<'_, ExecDirectFn> =
        unsafe { library.get(b"SQLExecDirect\0") }.expect("SQLExecDirect");
    let execute: Symbol<'_, ExecuteFn> =
        unsafe { library.get(b"SQLExecute\0") }.expect("SQLExecute");
    let table_privileges: Symbol<'_, TablePrivilegesFn> =
        unsafe { library.get(b"SQLTablePrivileges\0") }.expect("SQLTablePrivileges");
    let num_result_cols: Symbol<'_, NumResultColsFn> =
        unsafe { library.get(b"SQLNumResultCols\0") }.expect("SQLNumResultCols");
    let describe_col: Symbol<'_, DescribeColFn> =
        unsafe { library.get(b"SQLDescribeCol\0") }.expect("SQLDescribeCol");
    let row_count: Symbol<'_, RowCountFn> =
        unsafe { library.get(b"SQLRowCount\0") }.expect("SQLRowCount");
    let fetch: Symbol<'_, FetchFn> = unsafe { library.get(b"SQLFetch\0") }.expect("SQLFetch");
    let get_data: Symbol<'_, GetDataFn> =
        unsafe { library.get(b"SQLGetData\0") }.expect("SQLGetData");
    let close_cursor: Symbol<'_, CloseCursorFn> =
        unsafe { library.get(b"SQLCloseCursor\0") }.expect("SQLCloseCursor");

    let mut env: SqlHandle = std::ptr::null_mut();
    let mut dbc: SqlHandle = std::ptr::null_mut();
    let mut stmt: SqlHandle = std::ptr::null_mut();
    let mut count: i16 = -1;
    let mut value = [0u8; 64];
    let mut indicator: isize = 0;
    let mut name = [0u8; 64];
    let mut name_length: i16 = 0;
    let mut data_type: i16 = 0;
    let mut column_size: usize = 0;
    let mut decimal_digits: i16 = 0;
    let mut nullable: i16 = 0;
    let mut rows: isize = 0;

    // SAFETY: the driver owns whatever it allocates and we free it below.
    unsafe {
        assert_eq!(
            alloc(SQL_HANDLE_ENV, std::ptr::null_mut(), &mut env),
            SQL_SUCCESS
        );
        assert_eq!(
            set_env_attr(env, SQL_ATTR_ODBC_VERSION, 3usize as *mut c_void, 0),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_DBC, env, &mut dbc), SQL_SUCCESS);

        let mut input = b"DSN=mock;\0".to_vec();
        let mut output = [0u8; 128];
        let mut output_length: i16 = 0;
        assert_eq!(
            driver_connect(
                dbc,
                std::ptr::null_mut(),
                input.as_mut_ptr(),
                -3,
                output.as_mut_ptr(),
                output.len() as i16,
                &mut output_length,
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut stmt), SQL_SUCCESS);

        // 1. Unfiltered: the seven-column catalog and the sample privileges.
        assert_eq!(
            (table_privileges)(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 7);
        assert_eq!(row_count(stmt, &mut rows), SQL_SUCCESS);
        assert_eq!(rows, -1);
        assert_eq!(
            describe_col(
                stmt,
                1,
                name.as_mut_ptr(),
                name.len() as i16,
                &mut name_length,
                &mut data_type,
                &mut column_size,
                &mut decimal_digits,
                &mut nullable,
            ),
            SQL_SUCCESS
        );
        assert_eq!(&name[..9], b"TABLE_CAT");
        assert_eq!(fetch(stmt), SQL_SUCCESS);
        // The sample catalog has no catalog, so TABLE_CAT is NULL.
        assert_eq!(
            get_data(
                stmt,
                1,
                SQL_C_CHAR,
                value.as_mut_ptr() as *mut c_void,
                value.len() as isize,
                &mut indicator,
            ),
            SQL_SUCCESS
        );
        assert_eq!(indicator, SQL_NULL_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 2. The catalog is literal, not a search pattern.
        let mut catalog = b"fl%\0".to_vec();
        assert_eq!(
            (table_privileges)(
                stmt,
                catalog.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(row_count(stmt, &mut rows), SQL_SUCCESS);
        assert_eq!(rows, 0);
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 3. The schema and table names are search patterns; `_` is one
        // character.
        let mut schema = b"d%\0".to_vec();
        let mut table = b"customer_\0".to_vec();
        assert_eq!(
            (table_privileges)(
                stmt,
                std::ptr::null_mut(),
                0,
                schema.as_mut_ptr(),
                -3,
                table.as_mut_ptr(),
                -3,
            ),
            SQL_SUCCESS
        );
        assert_eq!(fetch(stmt), SQL_SUCCESS);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 4. A negative length other than SQL_NTS is HY090.
        let mut negative = b"customers\0".to_vec();
        assert_eq!(
            (table_privileges)(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                negative.as_mut_ptr(),
                -5,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY090"
        );

        // 5. An open cursor is 24000 before any state change.
        let mut select = b"select customer_id, name from customers order by customer_id\0".to_vec();
        assert_eq!((exec_direct)(stmt, select.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(
            (table_privileges)(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"24000"
        );
        // The open cursor is untouched.
        assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 2);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 6. A successful call clears prepared state: SQLExecute is HY010.
        let mut prepared = b"select customer_id from customers order by customer_id\0".to_vec();
        assert_eq!((prepare)(stmt, prepared.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(
            (table_privileges)(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        assert_eq!((execute)(stmt), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY010"
        );

        // 7. Invalid handles: null, a DBC, a freed token, and a disconnected
        // connection.
        assert_eq!(
            (table_privileges)(
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_INVALID_HANDLE
        );
        assert_eq!(
            (table_privileges)(
                dbc,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_INVALID_HANDLE
        );
        let mut dropped: SqlHandle = std::ptr::null_mut();
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut dropped), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_STMT, dropped), SQL_SUCCESS);
        assert_eq!(
            (table_privileges)(
                dropped,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_INVALID_HANDLE
        );
        assert_eq!(disconnect(dbc), SQL_SUCCESS);
        assert_eq!(
            (table_privileges)(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_INVALID_HANDLE
        );

        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }

    env_guard.remove("FLEX_ODBC_CONFIG");
}

/// `SQLColumnPrivileges` through the real DLL: the eight-column catalog, the
/// required table name, the literal catalog/schema/table names versus the
/// column pattern, the negative-length gate, the open-cursor and
/// prepared-state rules, and the invalid-handle mappings.
#[test]
fn column_privileges_through_the_dll() {
    let mock = mock_sidecar_path();
    assert!(
        mock.is_file(),
        "mock sidecar is not built at {}; run `cargo build -p flex-odbc-test-harness`",
        mock.display()
    );

    let temp = tempfile::tempdir().expect("tempdir");
    let config = temp.path().join("driver.properties");
    std::fs::write(
        &config,
        format!(
            "implementation.cmd=\"{}\"\nprotocol.type=protobuf\nipc.mode=pipe\n",
            mock.display()
        ),
    )
    .expect("write driver.properties");

    // SAFETY: the config-using tests are serialized by CONFIG_ENV_LOCK.
    let _env_lock = CONFIG_ENV_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let env_guard = EnvGuard::new();
    env_guard.set("FLEX_ODBC_CONFIG", &config);

    let library = library();

    // SAFETY: symbols resolved with the signatures the driver exports.
    let alloc: Symbol<'_, AllocHandleFn> =
        unsafe { library.get(b"SQLAllocHandle\0") }.expect("SQLAllocHandle");
    let free: Symbol<'_, FreeHandleFn> =
        unsafe { library.get(b"SQLFreeHandle\0") }.expect("SQLFreeHandle");
    let set_env_attr: Symbol<'_, SetEnvAttrFn> =
        unsafe { library.get(b"SQLSetEnvAttr\0") }.expect("SQLSetEnvAttr");
    let get_diag_rec: Symbol<'_, GetDiagRecFn> =
        unsafe { library.get(b"SQLGetDiagRec\0") }.expect("SQLGetDiagRec");
    let driver_connect: Symbol<'_, DriverConnectFn> =
        unsafe { library.get(b"SQLDriverConnect\0") }.expect("SQLDriverConnect");
    let disconnect: Symbol<'_, DisconnectFn> =
        unsafe { library.get(b"SQLDisconnect\0") }.expect("SQLDisconnect");
    let prepare: Symbol<'_, PrepareFn> =
        unsafe { library.get(b"SQLPrepare\0") }.expect("SQLPrepare");
    let exec_direct: Symbol<'_, ExecDirectFn> =
        unsafe { library.get(b"SQLExecDirect\0") }.expect("SQLExecDirect");
    let execute: Symbol<'_, ExecuteFn> =
        unsafe { library.get(b"SQLExecute\0") }.expect("SQLExecute");
    let column_privileges: Symbol<'_, ColumnPrivilegesFn> =
        unsafe { library.get(b"SQLColumnPrivileges\0") }.expect("SQLColumnPrivileges");
    let num_result_cols: Symbol<'_, NumResultColsFn> =
        unsafe { library.get(b"SQLNumResultCols\0") }.expect("SQLNumResultCols");
    let describe_col: Symbol<'_, DescribeColFn> =
        unsafe { library.get(b"SQLDescribeCol\0") }.expect("SQLDescribeCol");
    let row_count: Symbol<'_, RowCountFn> =
        unsafe { library.get(b"SQLRowCount\0") }.expect("SQLRowCount");
    let fetch: Symbol<'_, FetchFn> = unsafe { library.get(b"SQLFetch\0") }.expect("SQLFetch");
    let get_data: Symbol<'_, GetDataFn> =
        unsafe { library.get(b"SQLGetData\0") }.expect("SQLGetData");
    let close_cursor: Symbol<'_, CloseCursorFn> =
        unsafe { library.get(b"SQLCloseCursor\0") }.expect("SQLCloseCursor");

    let mut env: SqlHandle = std::ptr::null_mut();
    let mut dbc: SqlHandle = std::ptr::null_mut();
    let mut stmt: SqlHandle = std::ptr::null_mut();
    let mut count: i16 = -1;
    let mut value = [0u8; 64];
    let mut indicator: isize = 0;
    let mut name = [0u8; 64];
    let mut name_length: i16 = 0;
    let mut data_type: i16 = 0;
    let mut column_size: usize = 0;
    let mut decimal_digits: i16 = 0;
    let mut nullable: i16 = 0;
    let mut rows: isize = 0;

    // SAFETY: the driver owns whatever it allocates and we free it below.
    unsafe {
        assert_eq!(
            alloc(SQL_HANDLE_ENV, std::ptr::null_mut(), &mut env),
            SQL_SUCCESS
        );
        assert_eq!(
            set_env_attr(env, SQL_ATTR_ODBC_VERSION, 3usize as *mut c_void, 0),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_DBC, env, &mut dbc), SQL_SUCCESS);

        let mut input = b"DSN=mock;\0".to_vec();
        let mut output = [0u8; 128];
        let mut output_length: i16 = 0;
        assert_eq!(
            driver_connect(
                dbc,
                std::ptr::null_mut(),
                input.as_mut_ptr(),
                -3,
                output.as_mut_ptr(),
                output.len() as i16,
                &mut output_length,
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut stmt), SQL_SUCCESS);

        // 1. The required table: the eight-column catalog and its rows.
        let mut table = b"customers\0".to_vec();
        assert_eq!(
            (column_privileges)(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                table.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 8);
        assert_eq!(row_count(stmt, &mut rows), SQL_SUCCESS);
        assert_eq!(rows, -1);
        assert_eq!(
            describe_col(
                stmt,
                4,
                name.as_mut_ptr(),
                name.len() as i16,
                &mut name_length,
                &mut data_type,
                &mut column_size,
                &mut decimal_digits,
                &mut nullable,
            ),
            SQL_SUCCESS
        );
        assert_eq!(&name[..11], b"COLUMN_NAME");
        assert_eq!(fetch(stmt), SQL_SUCCESS);
        // The sample catalog has no catalog, so TABLE_CAT is NULL.
        assert_eq!(
            get_data(
                stmt,
                1,
                SQL_C_CHAR,
                value.as_mut_ptr() as *mut c_void,
                value.len() as isize,
                &mut indicator,
            ),
            SQL_SUCCESS
        );
        assert_eq!(indicator, SQL_NULL_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 2. The catalog, schema, and table names are literal values.
        let mut catalog = b"fl%\0".to_vec();
        assert_eq!(
            (column_privileges)(
                stmt,
                catalog.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
                table.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(row_count(stmt, &mut rows), SQL_SUCCESS);
        assert_eq!(rows, 0);
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        let mut schema = b"d%\0".to_vec();
        assert_eq!(
            (column_privileges)(
                stmt,
                std::ptr::null_mut(),
                0,
                schema.as_mut_ptr(),
                -3,
                table.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        let mut literal_table = b"custom%\0".to_vec();
        assert_eq!(
            (column_privileges)(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                literal_table.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 3. The column name is a search pattern.
        let mut column = b"name\0".to_vec();
        assert_eq!(
            (column_privileges)(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                table.as_mut_ptr(),
                -3,
                column.as_mut_ptr(),
                -3,
            ),
            SQL_SUCCESS
        );
        assert_eq!(fetch(stmt), SQL_SUCCESS);
        assert_eq!(fetch(stmt), SQL_SUCCESS);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 4. A null TableName is HY009.
        assert_eq!(
            (column_privileges)(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY009"
        );

        // 5. A negative length other than SQL_NTS is HY090.
        assert_eq!(
            (column_privileges)(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                table.as_mut_ptr(),
                -3,
                column.as_mut_ptr(),
                -5,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY090"
        );

        // 6. An open cursor is 24000 before any state change.
        let mut select = b"select customer_id, name from customers order by customer_id\0".to_vec();
        assert_eq!((exec_direct)(stmt, select.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(
            (column_privileges)(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                table.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"24000"
        );
        // The open cursor is untouched.
        assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 2);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 7. A successful call clears prepared state: SQLExecute is HY010.
        let mut prepared = b"select customer_id from customers order by customer_id\0".to_vec();
        assert_eq!((prepare)(stmt, prepared.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(
            (column_privileges)(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                table.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        assert_eq!((execute)(stmt), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY010"
        );

        // 8. Invalid handles: null, a DBC, a freed token, and a disconnected
        // connection.
        assert_eq!(
            (column_privileges)(
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                table.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
            ),
            SQL_INVALID_HANDLE
        );
        assert_eq!(
            (column_privileges)(
                dbc,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                table.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
            ),
            SQL_INVALID_HANDLE
        );
        let mut dropped: SqlHandle = std::ptr::null_mut();
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut dropped), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_STMT, dropped), SQL_SUCCESS);
        assert_eq!(
            (column_privileges)(
                dropped,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                table.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
            ),
            SQL_INVALID_HANDLE
        );
        assert_eq!(disconnect(dbc), SQL_SUCCESS);
        assert_eq!(
            (column_privileges)(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                table.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
            ),
            SQL_INVALID_HANDLE
        );

        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }

    env_guard.remove("FLEX_ODBC_CONFIG");
}

/// `SQLColumnPrivilegesW` through the real DLL: UTF-16LE filters,
/// `SQLWCHAR`-counted name lengths, ANSI parity, the eight-column catalog, the
/// required table name, the literal catalog/schema/table names versus the
/// column pattern, the nullable optional filters, the open-cursor gate,
/// prepared-state clearing, and the inherited sidecar mappings.
#[test]
fn column_privileges_w_through_the_dll() {
    let mock = mock_sidecar_path();
    assert!(
        mock.is_file(),
        "mock sidecar is not built at {}; run `cargo build -p flex-odbc-test-harness`",
        mock.display()
    );

    let temp = tempfile::tempdir().expect("tempdir");
    let config = temp.path().join("driver.properties");
    std::fs::write(
        &config,
        format!(
            "implementation.cmd=\"{}\"\nprotocol.type=protobuf\nipc.mode=pipe\n",
            mock.display()
        ),
    )
    .expect("write driver.properties");
    let report = temp.path().join("report.log");

    // SAFETY: the config-using tests are serialized by CONFIG_ENV_LOCK.
    let _env_lock = CONFIG_ENV_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let env_guard = EnvGuard::new();
    env_guard.set("FLEX_ODBC_CONFIG", &config);
    env_guard.set("MOCK_SIDECAR_REPORT", &report);

    let library = library();

    // SAFETY: symbols resolved with the signatures the driver exports.
    let alloc: Symbol<'_, AllocHandleFn> =
        unsafe { library.get(b"SQLAllocHandle\0") }.expect("SQLAllocHandle");
    let free: Symbol<'_, FreeHandleFn> =
        unsafe { library.get(b"SQLFreeHandle\0") }.expect("SQLFreeHandle");
    let set_env_attr: Symbol<'_, SetEnvAttrFn> =
        unsafe { library.get(b"SQLSetEnvAttr\0") }.expect("SQLSetEnvAttr");
    let get_diag_rec: Symbol<'_, GetDiagRecFn> =
        unsafe { library.get(b"SQLGetDiagRec\0") }.expect("SQLGetDiagRec");
    let driver_connect: Symbol<'_, DriverConnectFn> =
        unsafe { library.get(b"SQLDriverConnect\0") }.expect("SQLDriverConnect");
    let disconnect: Symbol<'_, DisconnectFn> =
        unsafe { library.get(b"SQLDisconnect\0") }.expect("SQLDisconnect");
    let prepare: Symbol<'_, PrepareFn> =
        unsafe { library.get(b"SQLPrepare\0") }.expect("SQLPrepare");
    let exec_direct: Symbol<'_, ExecDirectFn> =
        unsafe { library.get(b"SQLExecDirect\0") }.expect("SQLExecDirect");
    let execute: Symbol<'_, ExecuteFn> =
        unsafe { library.get(b"SQLExecute\0") }.expect("SQLExecute");
    let column_privileges: Symbol<'_, ColumnPrivilegesFn> =
        unsafe { library.get(b"SQLColumnPrivileges\0") }.expect("SQLColumnPrivileges");
    let column_privileges_w: Symbol<'_, ColumnPrivilegesWFn> =
        unsafe { library.get(b"SQLColumnPrivilegesW\0") }.expect("SQLColumnPrivilegesW");
    let num_result_cols: Symbol<'_, NumResultColsFn> =
        unsafe { library.get(b"SQLNumResultCols\0") }.expect("SQLNumResultCols");
    let describe_col: Symbol<'_, DescribeColFn> =
        unsafe { library.get(b"SQLDescribeCol\0") }.expect("SQLDescribeCol");
    let row_count: Symbol<'_, RowCountFn> =
        unsafe { library.get(b"SQLRowCount\0") }.expect("SQLRowCount");
    let fetch: Symbol<'_, FetchFn> = unsafe { library.get(b"SQLFetch\0") }.expect("SQLFetch");
    let get_data: Symbol<'_, GetDataFn> =
        unsafe { library.get(b"SQLGetData\0") }.expect("SQLGetData");
    let close_cursor: Symbol<'_, CloseCursorFn> =
        unsafe { library.get(b"SQLCloseCursor\0") }.expect("SQLCloseCursor");
    let get_functions: Symbol<'_, GetFunctionsFn> =
        unsafe { library.get(b"SQLGetFunctions\0") }.expect("SQLGetFunctions");

    // The mock reports one generic line per `get_column_privileges` frame.
    let get_column_privileges_frames = || -> usize {
        std::fs::read_to_string(&report)
            .unwrap_or_default()
            .lines()
            .filter(|line| *line == "request get_column_privileges")
            .count()
    };

    fn expected_row(column: &str, privilege: &str) -> [Option<String>; 8] {
        [
            None,
            Some("dbo".to_owned()),
            Some("customers".to_owned()),
            Some(column.to_owned()),
            Some("dbo".to_owned()),
            Some("dbo".to_owned()),
            Some(privilege.to_owned()),
            Some("YES".to_owned()),
        ]
    }
    fn expected_customers() -> Vec<[Option<String>; 8]> {
        let mut rows = Vec::new();
        for column in [
            "active",
            "country",
            "created_at",
            "credit_limit",
            "customer_id",
            "name",
            "rating",
        ] {
            for privilege in ["INSERT", "REFERENCES", "SELECT", "UPDATE"] {
                rows.push(expected_row(column, privilege));
            }
        }
        rows
    }
    fn expected_column(column: &str) -> Vec<[Option<String>; 8]> {
        ["INSERT", "REFERENCES", "SELECT", "UPDATE"]
            .iter()
            .map(|privilege| expected_row(column, privilege))
            .collect()
    }

    let mut env: SqlHandle = std::ptr::null_mut();
    let mut dbc: SqlHandle = std::ptr::null_mut();
    let mut stmt: SqlHandle = std::ptr::null_mut();
    let mut count: i16 = -1;
    let mut rows: isize = 0;
    let mut name = [0u8; 64];
    let mut name_length: i16 = 0;
    let mut data_type: i16 = 0;
    let mut column_size: usize = 0;
    let mut decimal_digits: i16 = 0;
    let mut nullable: i16 = 0;

    // SAFETY: the driver owns whatever it allocates and we free it below.
    unsafe {
        assert_eq!(
            alloc(SQL_HANDLE_ENV, std::ptr::null_mut(), &mut env),
            SQL_SUCCESS
        );
        assert_eq!(
            set_env_attr(env, SQL_ATTR_ODBC_VERSION, 3usize as *mut c_void, 0),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_DBC, env, &mut dbc), SQL_SUCCESS);

        let mut input = b"DSN=mock;\0".to_vec();
        let mut output = [0u8; 128];
        let mut output_length: i16 = 0;
        assert_eq!(
            driver_connect(
                dbc,
                std::ptr::null_mut(),
                input.as_mut_ptr(),
                -3,
                output.as_mut_ptr(),
                output.len() as i16,
                &mut output_length,
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut stmt), SQL_SUCCESS);

        // Reads one text column with ANSI SQLGetData; a NULL cell is `None`.
        let read_text = |statement: SqlHandle, column: u16| -> Option<String> {
            let mut buffer = [0u8; 64];
            let mut indicator: isize = 0;
            assert_eq!(
                get_data(
                    statement,
                    column,
                    SQL_C_CHAR,
                    buffer.as_mut_ptr() as *mut c_void,
                    buffer.len() as isize,
                    &mut indicator,
                ),
                SQL_SUCCESS
            );
            if indicator == SQL_NULL_DATA {
                return None;
            }
            let length = usize::try_from(indicator).expect("text length");
            Some(String::from_utf8(buffer[..length].to_vec()).expect("utf8"))
        };
        // Rolls the cursor to the end and collects the eight-column rows.
        let read_all = |statement: SqlHandle| -> Vec<[Option<String>; 8]> {
            let mut result = Vec::new();
            loop {
                let code = fetch(statement);
                if code == SQL_NO_DATA {
                    break;
                }
                assert_eq!(code, SQL_SUCCESS);
                result.push([
                    read_text(statement, 1),
                    read_text(statement, 2),
                    read_text(statement, 3),
                    read_text(statement, 4),
                    read_text(statement, 5),
                    read_text(statement, 6),
                    read_text(statement, 7),
                    read_text(statement, 8),
                ]);
            }
            result
        };

        let mut customers = wide("customers");

        // 1. The eight-column catalog, its metadata, and cleared diagnostics.
        assert_eq!(
            column_privileges_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 8);
        let expected_names = [
            "TABLE_CAT",
            "TABLE_SCHEM",
            "TABLE_NAME",
            "COLUMN_NAME",
            "GRANTOR",
            "GRANTEE",
            "PRIVILEGE",
            "IS_GRANTABLE",
        ];
        let expected_types = [-9_i16, -9, -9, -9, -9, -9, 12, 12];
        let expected_nullable = [1_i16, 1, 0, 0, 1, 0, 0, 1];
        for (index, ((expected_name, expected_type), expected_null)) in expected_names
            .iter()
            .zip(expected_types)
            .zip(expected_nullable)
            .enumerate()
        {
            let column = (index + 1) as u16;
            assert_eq!(
                describe_col(
                    stmt,
                    column,
                    name.as_mut_ptr(),
                    name.len() as i16,
                    &mut name_length,
                    &mut data_type,
                    &mut column_size,
                    &mut decimal_digits,
                    &mut nullable,
                ),
                SQL_SUCCESS
            );
            assert_eq!(&name[..expected_name.len()], expected_name.as_bytes());
            assert_eq!(name_length as usize, expected_name.len());
            assert_eq!(data_type, expected_type);
            assert_eq!(nullable, expected_null);
        }
        assert_eq!(row_count(stmt, &mut rows), SQL_SUCCESS);
        assert_eq!(rows, -1);
        let mut state = [0u8; 6];
        let mut native_error: i32 = 0;
        let mut message = [0u8; 64];
        let mut message_length: i16 = 0;
        assert_eq!(
            get_diag_rec(
                SQL_HANDLE_STMT,
                stmt,
                1,
                state.as_mut_ptr(),
                &mut native_error,
                message.as_mut_ptr(),
                message.len() as i16,
                &mut message_length,
            ),
            SQL_NO_DATA
        );

        // 2. The 28 `customers` rows, ordered by column then privilege.
        assert_eq!(read_all(stmt), expected_customers());
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 3. ANSI parity: the same eight columns and 28 rows.
        let mut ansi_customers = b"customers\0".to_vec();
        assert_eq!(
            (column_privileges)(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                ansi_customers.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 8);
        assert_eq!(read_all(stmt), expected_customers());
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 4. Non-null catalog filters are forwarded; the sample catalog is
        // NULL, so they match nothing. A null catalog is unconstrained.
        for text in ["flex_odbc_test", "fl%"] {
            let mut catalog = wide(text);
            assert_eq!(
                column_privileges_w(
                    stmt,
                    catalog.as_mut_ptr(),
                    -3,
                    std::ptr::null_mut(),
                    0,
                    customers.as_mut_ptr(),
                    -3,
                    std::ptr::null_mut(),
                    0,
                ),
                SQL_SUCCESS
            );
            assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
            assert_eq!(count, 8);
            assert_eq!(row_count(stmt, &mut rows), SQL_SUCCESS);
            assert_eq!(rows, 0);
            assert_eq!(fetch(stmt), SQL_NO_DATA);
            assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        }
        let mut empty = wide("");
        assert_eq!(
            column_privileges_w(
                stmt,
                empty.as_mut_ptr(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(row_count(stmt, &mut rows), SQL_SUCCESS);
        assert_eq!(rows, 0);
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        assert_eq!(
            column_privileges_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(read_all(stmt), expected_customers());
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 5. The schema is a literal value.
        let mut schema = wide("dbo");
        assert_eq!(
            column_privileges_w(
                stmt,
                std::ptr::null_mut(),
                0,
                schema.as_mut_ptr(),
                -3,
                customers.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(read_all(stmt), expected_customers());
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        for text in ["d%", "no_such_schema_xyz"] {
            let mut schema = wide(text);
            assert_eq!(
                column_privileges_w(
                    stmt,
                    std::ptr::null_mut(),
                    0,
                    schema.as_mut_ptr(),
                    -3,
                    customers.as_mut_ptr(),
                    -3,
                    std::ptr::null_mut(),
                    0,
                ),
                SQL_SUCCESS
            );
            assert_eq!(row_count(stmt, &mut rows), SQL_SUCCESS);
            assert_eq!(rows, 0);
            assert_eq!(fetch(stmt), SQL_NO_DATA);
            assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        }
        let mut empty_schema = wide("");
        assert_eq!(
            column_privileges_w(
                stmt,
                std::ptr::null_mut(),
                0,
                empty_schema.as_mut_ptr(),
                0,
                customers.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(row_count(stmt, &mut rows), SQL_SUCCESS);
        assert_eq!(rows, 0);
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 6. The table is a literal value; `""` matches only the empty name.
        assert_eq!(
            column_privileges_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(read_all(stmt), expected_customers());
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        for text in ["custom%", "no_such_table_xyz"] {
            let mut table = wide(text);
            assert_eq!(
                column_privileges_w(
                    stmt,
                    std::ptr::null_mut(),
                    0,
                    std::ptr::null_mut(),
                    0,
                    table.as_mut_ptr(),
                    -3,
                    std::ptr::null_mut(),
                    0,
                ),
                SQL_SUCCESS
            );
            assert_eq!(row_count(stmt, &mut rows), SQL_SUCCESS);
            assert_eq!(rows, 0);
            assert_eq!(fetch(stmt), SQL_NO_DATA);
            assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        }
        let mut empty_table = wide("");
        for length in [0, -3] {
            assert_eq!(
                column_privileges_w(
                    stmt,
                    std::ptr::null_mut(),
                    0,
                    std::ptr::null_mut(),
                    0,
                    empty_table.as_mut_ptr(),
                    length,
                    std::ptr::null_mut(),
                    0,
                ),
                SQL_SUCCESS
            );
            assert_eq!(row_count(stmt, &mut rows), SQL_SUCCESS);
            assert_eq!(rows, 0);
            assert_eq!(fetch(stmt), SQL_NO_DATA);
            assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        }

        // 7. The column name is a search pattern; `_` matches one character.
        for (text, column_name) in [
            ("name", "name"),
            ("cust%", "customer_id"),
            ("ratin_", "rating"),
        ] {
            let mut column = wide(text);
            assert_eq!(
                column_privileges_w(
                    stmt,
                    std::ptr::null_mut(),
                    0,
                    std::ptr::null_mut(),
                    0,
                    customers.as_mut_ptr(),
                    -3,
                    column.as_mut_ptr(),
                    -3,
                ),
                SQL_SUCCESS
            );
            assert_eq!(read_all(stmt), expected_column(column_name));
            assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        }
        let mut no_column = wide("no_such_column_xyz");
        assert_eq!(
            column_privileges_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
                no_column.as_mut_ptr(),
                -3,
            ),
            SQL_SUCCESS
        );
        assert_eq!(row_count(stmt, &mut rows), SQL_SUCCESS);
        assert_eq!(rows, 0);
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        assert_eq!(
            column_privileges_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
                empty.as_mut_ptr(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(row_count(stmt, &mut rows), SQL_SUCCESS);
        assert_eq!(rows, 0);
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 8. `NameLength3` counts SQLWCHAR units, not bytes.
        assert_eq!(
            column_privileges_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                9,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(read_all(stmt), expected_customers());
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 9. The required table name and the argument order.
        assert_eq!(
            column_privileges_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY009"
        );
        assert_eq!(num_result_cols(stmt, &mut count), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY010"
        );
        let mut x = wide("x");
        assert_eq!(
            column_privileges_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                x.as_mut_ptr(),
                -5,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY009"
        );
        assert_eq!(num_result_cols(stmt, &mut count), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY010"
        );
        assert_eq!(
            column_privileges_w(
                stmt,
                x.as_mut_ptr(),
                -5,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY090"
        );
        assert_eq!(num_result_cols(stmt, &mut count), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY010"
        );

        // 10. An empty string matches only the empty name; null is
        // unconstrained.
        assert_eq!(
            column_privileges_w(
                stmt,
                empty.as_mut_ptr(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(row_count(stmt, &mut rows), SQL_SUCCESS);
        assert_eq!(rows, 0);
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        assert_eq!(
            column_privileges_w(
                stmt,
                std::ptr::null_mut(),
                0,
                empty.as_mut_ptr(),
                0,
                customers.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(row_count(stmt, &mut rows), SQL_SUCCESS);
        assert_eq!(rows, 0);
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        assert_eq!(
            column_privileges_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
                empty.as_mut_ptr(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(row_count(stmt, &mut rows), SQL_SUCCESS);
        assert_eq!(rows, 0);
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        assert_eq!(
            column_privileges_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(read_all(stmt), expected_customers());
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 11. A negative length other than SQL_NTS on a non-null pointer is
        // HY090, installs nothing, and sends no request.
        let frames_before_negative = get_column_privileges_frames();
        assert_eq!(
            column_privileges_w(
                stmt,
                x.as_mut_ptr(),
                -5,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY090"
        );
        assert_eq!(num_result_cols(stmt, &mut count), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY010"
        );
        assert_eq!(
            column_privileges_w(
                stmt,
                std::ptr::null_mut(),
                0,
                x.as_mut_ptr(),
                -5,
                customers.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY090"
        );
        assert_eq!(
            column_privileges_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -5,
                std::ptr::null_mut(),
                0,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY090"
        );
        assert_eq!(
            column_privileges_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
                x.as_mut_ptr(),
                -5,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY090"
        );
        assert_eq!(get_column_privileges_frames(), frames_before_negative);

        // 12. A null optional pointer ignores its length; a null TableName is
        // still the required-name HY009.
        assert_eq!(
            column_privileges_w(
                stmt,
                std::ptr::null_mut(),
                -5,
                std::ptr::null_mut(),
                -5,
                customers.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                -5,
            ),
            SQL_SUCCESS
        );
        assert_eq!(read_all(stmt), expected_customers());
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        let frames_before_null_table = get_column_privileges_frames();
        assert_eq!(
            column_privileges_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                -5,
                std::ptr::null_mut(),
                0,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY009"
        );
        assert_eq!(get_column_privileges_frames(), frames_before_null_table);

        // 13. The open-cursor gate precedes the filter reads; the cursor is
        // untouched.
        let mut two_columns =
            b"select customer_id, name from customers order by customer_id\0".to_vec();
        assert_eq!(exec_direct(stmt, two_columns.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(
            column_privileges_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"24000"
        );
        assert_eq!(
            column_privileges_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"24000"
        );
        assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 2);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 14. A successful wide call clears the prepared state.
        assert_eq!(prepare(stmt, two_columns.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(
            column_privileges_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        assert_eq!(execute(stmt), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY010"
        );

        // 15. One `get_column_privileges` frame per successful call, none for a
        // bad length or a null table name.
        let frames_before = get_column_privileges_frames();
        assert_eq!(
            column_privileges_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(get_column_privileges_frames(), frames_before + 1);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        assert_eq!(
            column_privileges_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -5,
                std::ptr::null_mut(),
                0,
            ),
            SQL_ERROR
        );
        assert_eq!(get_column_privileges_frames(), frames_before + 1);
        assert_eq!(
            column_privileges_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_ERROR
        );
        assert_eq!(get_column_privileges_frames(), frames_before + 1);

        // 16. A `column-privileges-fail` rejection keeps the sidecar's
        // SQLSTATE. The mock reads its mode at spawn, so this needs a fresh
        // environment.
        env_guard.set("MOCK_SIDECAR_MODE", "column-privileges-fail");
        env_guard.set("MOCK_SIDECAR_SQLSTATE", "HYT00");
        let mut env2: SqlHandle = std::ptr::null_mut();
        let mut dbc2: SqlHandle = std::ptr::null_mut();
        let mut stmt2: SqlHandle = std::ptr::null_mut();
        assert_eq!(
            alloc(SQL_HANDLE_ENV, std::ptr::null_mut(), &mut env2),
            SQL_SUCCESS
        );
        assert_eq!(
            set_env_attr(env2, SQL_ATTR_ODBC_VERSION, 3usize as *mut c_void, 0),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_DBC, env2, &mut dbc2), SQL_SUCCESS);
        let mut input2 = b"DSN=mock;\0".to_vec();
        let mut output2 = [0u8; 128];
        let mut output_length2: i16 = 0;
        assert_eq!(
            driver_connect(
                dbc2,
                std::ptr::null_mut(),
                input2.as_mut_ptr(),
                -3,
                output2.as_mut_ptr(),
                output2.len() as i16,
                &mut output_length2,
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc2, &mut stmt2), SQL_SUCCESS);
        assert_eq!(
            column_privileges_w(
                stmt2,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt2),
            *b"HYT00"
        );
        assert_eq!(free(SQL_HANDLE_STMT, stmt2), SQL_SUCCESS);
        assert_eq!(disconnect(dbc2), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_DBC, dbc2), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env2), SQL_SUCCESS);
        env_guard.remove("MOCK_SIDECAR_MODE");
        env_guard.remove("MOCK_SIDECAR_SQLSTATE");

        // 17. A dead sidecar is 08S01 and is shut down.
        env_guard.set("MOCK_SIDECAR_MODE", "die-after-connect");
        let mut env3: SqlHandle = std::ptr::null_mut();
        let mut dbc3: SqlHandle = std::ptr::null_mut();
        let mut stmt3: SqlHandle = std::ptr::null_mut();
        assert_eq!(
            alloc(SQL_HANDLE_ENV, std::ptr::null_mut(), &mut env3),
            SQL_SUCCESS
        );
        assert_eq!(
            set_env_attr(env3, SQL_ATTR_ODBC_VERSION, 3usize as *mut c_void, 0),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_DBC, env3, &mut dbc3), SQL_SUCCESS);
        let mut input3 = b"DSN=mock;\0".to_vec();
        let mut output3 = [0u8; 128];
        let mut output_length3: i16 = 0;
        assert_eq!(
            driver_connect(
                dbc3,
                std::ptr::null_mut(),
                input3.as_mut_ptr(),
                -3,
                output3.as_mut_ptr(),
                output3.len() as i16,
                &mut output_length3,
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc3, &mut stmt3), SQL_SUCCESS);
        assert_eq!(
            column_privileges_w(
                stmt3,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt3),
            *b"08S01"
        );
        assert_eq!(free(SQL_HANDLE_STMT, stmt3), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_DBC, dbc3), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env3), SQL_SUCCESS);
        env_guard.remove("MOCK_SIDECAR_MODE");

        // 18. `SQL_API_SQLCOLUMNPRIVILEGES` (56) is shared by the ANSI and wide
        // symbols.
        let mut supported: u16 = 0;
        assert_eq!(
            get_functions(dbc, SQL_API_SQLCOLUMNPRIVILEGES, &mut supported),
            SQL_SUCCESS
        );
        assert_eq!(supported, SQL_TRUE);

        // 19. Invalid handles are SQL_INVALID_HANDLE with no diagnostic.
        assert_eq!(
            column_privileges_w(
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
            ),
            SQL_INVALID_HANDLE
        );
        assert_eq!(
            column_privileges_w(
                dbc,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
            ),
            SQL_INVALID_HANDLE
        );
        let mut dropped: SqlHandle = std::ptr::null_mut();
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut dropped), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_STMT, dropped), SQL_SUCCESS);
        assert_eq!(
            column_privileges_w(
                dropped,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
            ),
            SQL_INVALID_HANDLE
        );
        assert_eq!(disconnect(dbc), SQL_SUCCESS);
        assert_eq!(
            column_privileges_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
            ),
            SQL_INVALID_HANDLE
        );

        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }

    env_guard.remove("MOCK_SIDECAR_REPORT");
    env_guard.remove("MOCK_SIDECAR_MODE");
    env_guard.remove("MOCK_SIDECAR_SQLSTATE");
    env_guard.remove("FLEX_ODBC_CONFIG");
}

/// `SQLTablePrivilegesW` through the real DLL: UTF-16LE filters,
/// `SQLWCHAR`-counted name lengths, ANSI parity, the seven-column catalog, the
/// nullable filters, the open-cursor gate, prepared-state clearing, and the
/// inherited sidecar mappings.
#[test]
fn table_privileges_w_through_the_dll() {
    let mock = mock_sidecar_path();
    assert!(
        mock.is_file(),
        "mock sidecar is not built at {}; run `cargo build -p flex-odbc-test-harness`",
        mock.display()
    );

    let temp = tempfile::tempdir().expect("tempdir");
    let config = temp.path().join("driver.properties");
    std::fs::write(
        &config,
        format!(
            "implementation.cmd=\"{}\"\nprotocol.type=protobuf\nipc.mode=pipe\n",
            mock.display()
        ),
    )
    .expect("write driver.properties");
    let report = temp.path().join("report.log");

    // SAFETY: the config-using tests are serialized by CONFIG_ENV_LOCK.
    let _env_lock = CONFIG_ENV_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let env_guard = EnvGuard::new();
    env_guard.set("FLEX_ODBC_CONFIG", &config);
    env_guard.set("MOCK_SIDECAR_REPORT", &report);

    let library = library();

    // SAFETY: symbols resolved with the signatures the driver exports.
    let alloc: Symbol<'_, AllocHandleFn> =
        unsafe { library.get(b"SQLAllocHandle\0") }.expect("SQLAllocHandle");
    let free: Symbol<'_, FreeHandleFn> =
        unsafe { library.get(b"SQLFreeHandle\0") }.expect("SQLFreeHandle");
    let set_env_attr: Symbol<'_, SetEnvAttrFn> =
        unsafe { library.get(b"SQLSetEnvAttr\0") }.expect("SQLSetEnvAttr");
    let get_diag_rec: Symbol<'_, GetDiagRecFn> =
        unsafe { library.get(b"SQLGetDiagRec\0") }.expect("SQLGetDiagRec");
    let driver_connect: Symbol<'_, DriverConnectFn> =
        unsafe { library.get(b"SQLDriverConnect\0") }.expect("SQLDriverConnect");
    let disconnect: Symbol<'_, DisconnectFn> =
        unsafe { library.get(b"SQLDisconnect\0") }.expect("SQLDisconnect");
    let prepare: Symbol<'_, PrepareFn> =
        unsafe { library.get(b"SQLPrepare\0") }.expect("SQLPrepare");
    let exec_direct: Symbol<'_, ExecDirectFn> =
        unsafe { library.get(b"SQLExecDirect\0") }.expect("SQLExecDirect");
    let execute: Symbol<'_, ExecuteFn> =
        unsafe { library.get(b"SQLExecute\0") }.expect("SQLExecute");
    let table_privileges: Symbol<'_, TablePrivilegesFn> =
        unsafe { library.get(b"SQLTablePrivileges\0") }.expect("SQLTablePrivileges");
    let table_privileges_w: Symbol<'_, TablePrivilegesWFn> =
        unsafe { library.get(b"SQLTablePrivilegesW\0") }.expect("SQLTablePrivilegesW");
    let num_result_cols: Symbol<'_, NumResultColsFn> =
        unsafe { library.get(b"SQLNumResultCols\0") }.expect("SQLNumResultCols");
    let describe_col: Symbol<'_, DescribeColFn> =
        unsafe { library.get(b"SQLDescribeCol\0") }.expect("SQLDescribeCol");
    let row_count: Symbol<'_, RowCountFn> =
        unsafe { library.get(b"SQLRowCount\0") }.expect("SQLRowCount");
    let fetch: Symbol<'_, FetchFn> = unsafe { library.get(b"SQLFetch\0") }.expect("SQLFetch");
    let get_data: Symbol<'_, GetDataFn> =
        unsafe { library.get(b"SQLGetData\0") }.expect("SQLGetData");
    let close_cursor: Symbol<'_, CloseCursorFn> =
        unsafe { library.get(b"SQLCloseCursor\0") }.expect("SQLCloseCursor");
    let get_functions: Symbol<'_, GetFunctionsFn> =
        unsafe { library.get(b"SQLGetFunctions\0") }.expect("SQLGetFunctions");

    // The mock reports one generic line per `get_table_privileges` frame.
    let get_table_privileges_frames = || -> usize {
        std::fs::read_to_string(&report)
            .unwrap_or_default()
            .lines()
            .filter(|line| *line == "request get_table_privileges")
            .count()
    };

    let mut env: SqlHandle = std::ptr::null_mut();
    let mut dbc: SqlHandle = std::ptr::null_mut();
    let mut stmt: SqlHandle = std::ptr::null_mut();
    let mut count: i16 = -1;
    let mut rows: isize = 0;
    let mut name = [0u8; 64];
    let mut name_length: i16 = 0;
    let mut data_type: i16 = 0;
    let mut column_size: usize = 0;
    let mut decimal_digits: i16 = 0;
    let mut nullable: i16 = 0;

    // SAFETY: the driver owns whatever it allocates and we free it below.
    unsafe {
        assert_eq!(
            alloc(SQL_HANDLE_ENV, std::ptr::null_mut(), &mut env),
            SQL_SUCCESS
        );
        assert_eq!(
            set_env_attr(env, SQL_ATTR_ODBC_VERSION, 3usize as *mut c_void, 0),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_DBC, env, &mut dbc), SQL_SUCCESS);

        let mut input = b"DSN=mock;\0".to_vec();
        let mut output = [0u8; 128];
        let mut output_length: i16 = 0;
        assert_eq!(
            driver_connect(
                dbc,
                std::ptr::null_mut(),
                input.as_mut_ptr(),
                -3,
                output.as_mut_ptr(),
                output.len() as i16,
                &mut output_length,
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut stmt), SQL_SUCCESS);

        // Reads one text column with ANSI SQLGetData; a NULL cell is `None`.
        let read_text = |statement: SqlHandle, column: u16| -> Option<String> {
            let mut buffer = [0u8; 64];
            let mut indicator: isize = 0;
            assert_eq!(
                get_data(
                    statement,
                    column,
                    SQL_C_CHAR,
                    buffer.as_mut_ptr() as *mut c_void,
                    buffer.len() as isize,
                    &mut indicator,
                ),
                SQL_SUCCESS
            );
            if indicator == SQL_NULL_DATA {
                return None;
            }
            let length = usize::try_from(indicator).expect("text length");
            Some(String::from_utf8(buffer[..length].to_vec()).expect("utf8"))
        };
        // Rolls the cursor to the end and collects the seven-column rows.
        let read_all = |statement: SqlHandle| -> Vec<[Option<String>; 7]> {
            let mut result = Vec::new();
            loop {
                let code = fetch(statement);
                if code == SQL_NO_DATA {
                    break;
                }
                assert_eq!(code, SQL_SUCCESS);
                result.push([
                    read_text(statement, 1),
                    read_text(statement, 2),
                    read_text(statement, 3),
                    read_text(statement, 4),
                    read_text(statement, 5),
                    read_text(statement, 6),
                    read_text(statement, 7),
                ]);
            }
            result
        };
        let expected_row = |table: &str, privilege: &str| -> [Option<String>; 7] {
            [
                None,
                Some("dbo".to_owned()),
                Some(table.to_owned()),
                Some("dbo".to_owned()),
                Some("dbo".to_owned()),
                Some(privilege.to_owned()),
                Some("YES".to_owned()),
            ]
        };
        let expected_table = |table: &str| -> Vec<[Option<String>; 7]> {
            ["DELETE", "INSERT", "REFERENCES", "SELECT", "UPDATE"]
                .iter()
                .map(|privilege| expected_row(table, privilege))
                .collect()
        };
        let mut all_rows = expected_table("customers");
        all_rows.extend(expected_table("orders"));

        // 1. All filters null: the seven-column catalog and the row count.
        assert_eq!(
            table_privileges_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 7);
        let expected_names = [
            "TABLE_CAT",
            "TABLE_SCHEM",
            "TABLE_NAME",
            "GRANTOR",
            "GRANTEE",
            "PRIVILEGE",
            "IS_GRANTABLE",
        ];
        let expected_types = [-9_i16, -9, -9, -9, -9, 12, 12];
        let expected_nullable = [1_i16, 1, 0, 1, 0, 0, 1];
        for (index, ((expected_name, expected_type), expected_null)) in expected_names
            .iter()
            .zip(expected_types)
            .zip(expected_nullable)
            .enumerate()
        {
            let column = (index + 1) as u16;
            assert_eq!(
                describe_col(
                    stmt,
                    column,
                    name.as_mut_ptr(),
                    name.len() as i16,
                    &mut name_length,
                    &mut data_type,
                    &mut column_size,
                    &mut decimal_digits,
                    &mut nullable,
                ),
                SQL_SUCCESS
            );
            assert_eq!(&name[..expected_name.len()], expected_name.as_bytes());
            assert_eq!(name_length as usize, expected_name.len());
            assert_eq!(data_type, expected_type);
            assert_eq!(nullable, expected_null);
        }
        assert_eq!(row_count(stmt, &mut rows), SQL_SUCCESS);
        assert_eq!(rows, -1);
        let mut state = [0u8; 6];
        let mut native_error: i32 = 0;
        let mut message = [0u8; 64];
        let mut message_length: i16 = 0;
        assert_eq!(
            get_diag_rec(
                SQL_HANDLE_STMT,
                stmt,
                1,
                state.as_mut_ptr(),
                &mut native_error,
                message.as_mut_ptr(),
                message.len() as i16,
                &mut message_length,
            ),
            SQL_NO_DATA
        );

        // 2. The ten sample rows, ordered by table then privilege.
        assert_eq!(read_all(stmt), all_rows);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 3. ANSI parity: the same seven columns and ten rows.
        assert_eq!(
            (table_privileges)(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 7);
        assert_eq!(read_all(stmt), all_rows);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 4. Non-null catalog filters are forwarded; the sample catalog is
        // NULL, so they match nothing. A null catalog is unconstrained.
        for text in ["flex_odbc_test", "fl%"] {
            let mut catalog = wide(text);
            assert_eq!(
                table_privileges_w(
                    stmt,
                    catalog.as_mut_ptr(),
                    -3,
                    std::ptr::null_mut(),
                    0,
                    std::ptr::null_mut(),
                    0,
                ),
                SQL_SUCCESS
            );
            assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
            assert_eq!(count, 7);
            assert_eq!(row_count(stmt, &mut rows), SQL_SUCCESS);
            assert_eq!(rows, 0);
            assert_eq!(fetch(stmt), SQL_NO_DATA);
            assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        }
        let mut empty_catalog = wide("");
        assert_eq!(
            table_privileges_w(
                stmt,
                empty_catalog.as_mut_ptr(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(row_count(stmt, &mut rows), SQL_SUCCESS);
        assert_eq!(rows, 0);
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        assert_eq!(
            table_privileges_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(read_all(stmt), all_rows);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 5. The schema is a search pattern.
        let mut schema = wide("d%");
        assert_eq!(
            table_privileges_w(
                stmt,
                std::ptr::null_mut(),
                0,
                schema.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(read_all(stmt), all_rows);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        let mut no_schema = wide("no_such_schema_xyz");
        assert_eq!(
            table_privileges_w(
                stmt,
                std::ptr::null_mut(),
                0,
                no_schema.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(row_count(stmt, &mut rows), SQL_SUCCESS);
        assert_eq!(rows, 0);
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 6. The table is a search pattern; `_` matches one character.
        for text in ["custom%", "customer_"] {
            let mut table = wide(text);
            assert_eq!(
                table_privileges_w(
                    stmt,
                    std::ptr::null_mut(),
                    0,
                    std::ptr::null_mut(),
                    0,
                    table.as_mut_ptr(),
                    -3,
                ),
                SQL_SUCCESS
            );
            assert_eq!(read_all(stmt), expected_table("customers"));
            assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        }
        let mut no_table = wide("no_such_table_xyz");
        assert_eq!(
            table_privileges_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                no_table.as_mut_ptr(),
                -3,
            ),
            SQL_SUCCESS
        );
        assert_eq!(row_count(stmt, &mut rows), SQL_SUCCESS);
        assert_eq!(rows, 0);
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        let mut empty_table = wide("");
        assert_eq!(
            table_privileges_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                empty_table.as_mut_ptr(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(row_count(stmt, &mut rows), SQL_SUCCESS);
        assert_eq!(rows, 0);
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 7. `NameLength3` counts SQLWCHAR units, not bytes.
        let mut customers = wide("customers");
        assert_eq!(
            table_privileges_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                9,
            ),
            SQL_SUCCESS
        );
        assert_eq!(read_all(stmt), expected_table("customers"));
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 8. An empty string matches only the empty name; null is
        // unconstrained.
        let mut empty = wide("");
        for call in 0..4 {
            let code = match call {
                0 => table_privileges_w(
                    stmt,
                    std::ptr::null_mut(),
                    0,
                    std::ptr::null_mut(),
                    0,
                    empty.as_mut_ptr(),
                    0,
                ),
                1 => table_privileges_w(
                    stmt,
                    std::ptr::null_mut(),
                    0,
                    std::ptr::null_mut(),
                    0,
                    empty.as_mut_ptr(),
                    -3,
                ),
                2 => table_privileges_w(
                    stmt,
                    std::ptr::null_mut(),
                    0,
                    empty.as_mut_ptr(),
                    0,
                    std::ptr::null_mut(),
                    0,
                ),
                _ => table_privileges_w(
                    stmt,
                    empty.as_mut_ptr(),
                    0,
                    std::ptr::null_mut(),
                    0,
                    std::ptr::null_mut(),
                    0,
                ),
            };
            assert_eq!(code, SQL_SUCCESS);
            assert_eq!(row_count(stmt, &mut rows), SQL_SUCCESS);
            assert_eq!(rows, 0);
            assert_eq!(fetch(stmt), SQL_NO_DATA);
            assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        }
        assert_eq!(
            table_privileges_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(read_all(stmt), all_rows);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 9. A negative length other than SQL_NTS on a non-null filter is
        // HY090, installs nothing, and sends no request.
        let frames_before_negative = get_table_privileges_frames();
        let mut catalog_value = wide("flex_odbc_test");
        assert_eq!(
            table_privileges_w(
                stmt,
                catalog_value.as_mut_ptr(),
                -5,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY090"
        );
        assert_eq!(num_result_cols(stmt, &mut count), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY010"
        );
        let mut schema_value = wide("dbo");
        assert_eq!(
            table_privileges_w(
                stmt,
                std::ptr::null_mut(),
                0,
                schema_value.as_mut_ptr(),
                -5,
                std::ptr::null_mut(),
                0,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY090"
        );
        assert_eq!(
            table_privileges_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -5,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY090"
        );
        assert_eq!(get_table_privileges_frames(), frames_before_negative);

        // 10. A null pointer ignores its length.
        assert_eq!(
            table_privileges_w(
                stmt,
                std::ptr::null_mut(),
                -5,
                std::ptr::null_mut(),
                -5,
                std::ptr::null_mut(),
                -5,
            ),
            SQL_SUCCESS
        );
        assert_eq!(read_all(stmt), all_rows);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 11. The open-cursor gate precedes the filter reads; the cursor is
        // untouched.
        let mut two_columns =
            b"select customer_id, name from customers order by customer_id\0".to_vec();
        assert_eq!(exec_direct(stmt, two_columns.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(
            table_privileges_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"24000"
        );
        assert_eq!(
            table_privileges_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -5,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"24000"
        );
        assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 2);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 12. A successful wide call clears the prepared state.
        assert_eq!(prepare(stmt, two_columns.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(
            table_privileges_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        assert_eq!(execute(stmt), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY010"
        );

        // 13. One `get_table_privileges` frame per successful call, none for a
        // bad length.
        let frames_before = get_table_privileges_frames();
        assert_eq!(
            table_privileges_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        let frames_after = get_table_privileges_frames();
        assert_eq!(frames_after, frames_before + 1);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        assert_eq!(
            table_privileges_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -5,
            ),
            SQL_ERROR
        );
        assert_eq!(get_table_privileges_frames(), frames_after);

        // 14. A `table-privileges-fail` rejection keeps the sidecar's
        // SQLSTATE. The mock reads its mode at spawn, so this needs a fresh
        // environment.
        env_guard.set("MOCK_SIDECAR_MODE", "table-privileges-fail");
        env_guard.set("MOCK_SIDECAR_SQLSTATE", "HYT00");
        let mut env2: SqlHandle = std::ptr::null_mut();
        let mut dbc2: SqlHandle = std::ptr::null_mut();
        let mut stmt2: SqlHandle = std::ptr::null_mut();
        assert_eq!(
            alloc(SQL_HANDLE_ENV, std::ptr::null_mut(), &mut env2),
            SQL_SUCCESS
        );
        assert_eq!(
            set_env_attr(env2, SQL_ATTR_ODBC_VERSION, 3usize as *mut c_void, 0),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_DBC, env2, &mut dbc2), SQL_SUCCESS);
        let mut input2 = b"DSN=mock;\0".to_vec();
        let mut output2 = [0u8; 128];
        let mut output_length2: i16 = 0;
        assert_eq!(
            driver_connect(
                dbc2,
                std::ptr::null_mut(),
                input2.as_mut_ptr(),
                -3,
                output2.as_mut_ptr(),
                output2.len() as i16,
                &mut output_length2,
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc2, &mut stmt2), SQL_SUCCESS);
        assert_eq!(
            table_privileges_w(
                stmt2,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt2),
            *b"HYT00"
        );
        assert_eq!(free(SQL_HANDLE_STMT, stmt2), SQL_SUCCESS);
        assert_eq!(disconnect(dbc2), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_DBC, dbc2), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env2), SQL_SUCCESS);
        env_guard.remove("MOCK_SIDECAR_MODE");
        env_guard.remove("MOCK_SIDECAR_SQLSTATE");

        // 15. A dead sidecar is 08S01 and is shut down.
        env_guard.set("MOCK_SIDECAR_MODE", "die-after-connect");
        let mut env3: SqlHandle = std::ptr::null_mut();
        let mut dbc3: SqlHandle = std::ptr::null_mut();
        let mut stmt3: SqlHandle = std::ptr::null_mut();
        assert_eq!(
            alloc(SQL_HANDLE_ENV, std::ptr::null_mut(), &mut env3),
            SQL_SUCCESS
        );
        assert_eq!(
            set_env_attr(env3, SQL_ATTR_ODBC_VERSION, 3usize as *mut c_void, 0),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_DBC, env3, &mut dbc3), SQL_SUCCESS);
        let mut input3 = b"DSN=mock;\0".to_vec();
        let mut output3 = [0u8; 128];
        let mut output_length3: i16 = 0;
        assert_eq!(
            driver_connect(
                dbc3,
                std::ptr::null_mut(),
                input3.as_mut_ptr(),
                -3,
                output3.as_mut_ptr(),
                output3.len() as i16,
                &mut output_length3,
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc3, &mut stmt3), SQL_SUCCESS);
        assert_eq!(
            table_privileges_w(
                stmt3,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt3),
            *b"08S01"
        );
        assert_eq!(free(SQL_HANDLE_STMT, stmt3), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_DBC, dbc3), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env3), SQL_SUCCESS);
        env_guard.remove("MOCK_SIDECAR_MODE");

        // 16. `SQL_API_SQLTABLEPRIVILEGES` (70) is shared by the ANSI and wide
        // symbols.
        let mut supported: u16 = 0;
        assert_eq!(
            get_functions(dbc, SQL_API_SQLTABLEPRIVILEGES, &mut supported),
            SQL_SUCCESS
        );
        assert_eq!(supported, SQL_TRUE);

        // 17. Invalid handles are SQL_INVALID_HANDLE with no diagnostic.
        assert_eq!(
            table_privileges_w(
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_INVALID_HANDLE
        );
        assert_eq!(
            table_privileges_w(
                dbc,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_INVALID_HANDLE
        );
        let mut dropped: SqlHandle = std::ptr::null_mut();
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut dropped), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_STMT, dropped), SQL_SUCCESS);
        assert_eq!(
            table_privileges_w(
                dropped,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_INVALID_HANDLE
        );
        assert_eq!(disconnect(dbc), SQL_SUCCESS);
        assert_eq!(
            table_privileges_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_INVALID_HANDLE
        );

        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }

    env_guard.remove("MOCK_SIDECAR_REPORT");
    env_guard.remove("MOCK_SIDECAR_MODE");
    env_guard.remove("MOCK_SIDECAR_SQLSTATE");
    env_guard.remove("FLEX_ODBC_CONFIG");
}

/// `SQLProcedureColumns` through the real DLL: the nineteen-column catalog,
/// the sample `@RETURN_VALUE` rows, the literal catalog versus the
/// schema/procedure/column patterns, the negative-length gate, the open-cursor
/// and prepared-state rules, the supported-function id, and the invalid-handle
/// mappings.
#[test]
fn procedure_columns_through_the_dll() {
    let mock = mock_sidecar_path();
    assert!(
        mock.is_file(),
        "mock sidecar is not built at {}; run `cargo build -p flex-odbc-test-harness`",
        mock.display()
    );

    let temp = tempfile::tempdir().expect("tempdir");
    let config = temp.path().join("driver.properties");
    std::fs::write(
        &config,
        format!(
            "implementation.cmd=\"{}\"\nprotocol.type=protobuf\nipc.mode=pipe\n",
            mock.display()
        ),
    )
    .expect("write driver.properties");

    // SAFETY: the config-using tests are serialized by CONFIG_ENV_LOCK.
    let _env_lock = CONFIG_ENV_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let env_guard = EnvGuard::new();
    env_guard.set("FLEX_ODBC_CONFIG", &config);

    let library = library();

    // SAFETY: symbols resolved with the signatures the driver exports.
    let alloc: Symbol<'_, AllocHandleFn> =
        unsafe { library.get(b"SQLAllocHandle\0") }.expect("SQLAllocHandle");
    let free: Symbol<'_, FreeHandleFn> =
        unsafe { library.get(b"SQLFreeHandle\0") }.expect("SQLFreeHandle");
    let set_env_attr: Symbol<'_, SetEnvAttrFn> =
        unsafe { library.get(b"SQLSetEnvAttr\0") }.expect("SQLSetEnvAttr");
    let get_diag_rec: Symbol<'_, GetDiagRecFn> =
        unsafe { library.get(b"SQLGetDiagRec\0") }.expect("SQLGetDiagRec");
    let driver_connect: Symbol<'_, DriverConnectFn> =
        unsafe { library.get(b"SQLDriverConnect\0") }.expect("SQLDriverConnect");
    let disconnect: Symbol<'_, DisconnectFn> =
        unsafe { library.get(b"SQLDisconnect\0") }.expect("SQLDisconnect");
    let prepare: Symbol<'_, PrepareFn> =
        unsafe { library.get(b"SQLPrepare\0") }.expect("SQLPrepare");
    let exec_direct: Symbol<'_, ExecDirectFn> =
        unsafe { library.get(b"SQLExecDirect\0") }.expect("SQLExecDirect");
    let execute: Symbol<'_, ExecuteFn> =
        unsafe { library.get(b"SQLExecute\0") }.expect("SQLExecute");
    let procedure_columns: Symbol<'_, ProcedureColumnsFn> =
        unsafe { library.get(b"SQLProcedureColumns\0") }.expect("SQLProcedureColumns");
    let get_functions: Symbol<'_, GetFunctionsFn> =
        unsafe { library.get(b"SQLGetFunctions\0") }.expect("SQLGetFunctions");
    let num_result_cols: Symbol<'_, NumResultColsFn> =
        unsafe { library.get(b"SQLNumResultCols\0") }.expect("SQLNumResultCols");
    let describe_col: Symbol<'_, DescribeColFn> =
        unsafe { library.get(b"SQLDescribeCol\0") }.expect("SQLDescribeCol");
    let row_count: Symbol<'_, RowCountFn> =
        unsafe { library.get(b"SQLRowCount\0") }.expect("SQLRowCount");
    let fetch: Symbol<'_, FetchFn> = unsafe { library.get(b"SQLFetch\0") }.expect("SQLFetch");
    let get_data: Symbol<'_, GetDataFn> =
        unsafe { library.get(b"SQLGetData\0") }.expect("SQLGetData");
    let close_cursor: Symbol<'_, CloseCursorFn> =
        unsafe { library.get(b"SQLCloseCursor\0") }.expect("SQLCloseCursor");

    let mut env: SqlHandle = std::ptr::null_mut();
    let mut dbc: SqlHandle = std::ptr::null_mut();
    let mut stmt: SqlHandle = std::ptr::null_mut();
    let mut count: i16 = -1;
    let mut value = [0u8; 64];
    let mut indicator: isize = 0;
    let mut name = [0u8; 64];
    let mut name_length: i16 = 0;
    let mut data_type: i16 = 0;
    let mut column_size: usize = 0;
    let mut decimal_digits: i16 = 0;
    let mut nullable: i16 = 0;
    let mut rows: isize = 0;

    // SAFETY: the driver owns whatever it allocates and we free it below.
    unsafe {
        assert_eq!(
            alloc(SQL_HANDLE_ENV, std::ptr::null_mut(), &mut env),
            SQL_SUCCESS
        );
        assert_eq!(
            set_env_attr(env, SQL_ATTR_ODBC_VERSION, 3usize as *mut c_void, 0),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_DBC, env, &mut dbc), SQL_SUCCESS);

        let mut input = b"DSN=mock;\0".to_vec();
        let mut output = [0u8; 128];
        let mut output_length: i16 = 0;
        assert_eq!(
            driver_connect(
                dbc,
                std::ptr::null_mut(),
                input.as_mut_ptr(),
                -3,
                output.as_mut_ptr(),
                output.len() as i16,
                &mut output_length,
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut stmt), SQL_SUCCESS);

        // 0. SQL_API_SQLPROCEDURECOLUMNS (66) is supported.
        let mut supported: u16 = 0;
        assert_eq!(
            get_functions(dbc, SQL_API_SQLPROCEDURECOLUMNS, &mut supported),
            SQL_SUCCESS
        );
        assert_eq!(supported, SQL_TRUE);

        // 1. Unfiltered: the nineteen-column catalog and both sample rows.
        assert_eq!(
            (procedure_columns)(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 19);
        assert_eq!(row_count(stmt, &mut rows), SQL_SUCCESS);
        assert_eq!(rows, -1);
        assert_eq!(
            describe_col(
                stmt,
                1,
                name.as_mut_ptr(),
                name.len() as i16,
                &mut name_length,
                &mut data_type,
                &mut column_size,
                &mut decimal_digits,
                &mut nullable,
            ),
            SQL_SUCCESS
        );
        assert_eq!(&name[..13], b"PROCEDURE_CAT");
        assert_eq!(fetch(stmt), SQL_SUCCESS);
        assert_eq!(
            get_data(
                stmt,
                1,
                SQL_C_CHAR,
                value.as_mut_ptr() as *mut c_void,
                value.len() as isize,
                &mut indicator,
            ),
            SQL_SUCCESS
        );
        assert_eq!(indicator, SQL_NULL_DATA);
        for (column, expected) in [
            (2, &b"dbo"[..]),
            (3, &b"usp_customers"[..]),
            (4, &b"@RETURN_VALUE"[..]),
        ] {
            assert_eq!(
                get_data(
                    stmt,
                    column,
                    SQL_C_CHAR,
                    value.as_mut_ptr() as *mut c_void,
                    value.len() as isize,
                    &mut indicator,
                ),
                SQL_SUCCESS
            );
            assert_eq!(&value[..expected.len()], expected, "column {column}");
            assert_eq!(indicator, expected.len() as isize, "column {column}");
        }
        assert_eq!(
            get_data(
                stmt,
                5,
                SQL_C_SLONG,
                value.as_mut_ptr() as *mut c_void,
                0,
                &mut indicator,
            ),
            SQL_SUCCESS
        );
        let column_type = i32::from_ne_bytes(value[..4].try_into().expect("i32 bytes"));
        assert_eq!(column_type, 5);
        assert_eq!(fetch(stmt), SQL_SUCCESS);
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 2. The catalog is literal, not a search pattern.
        let mut percent = b"fl%\0".to_vec();
        assert_eq!(
            (procedure_columns)(
                stmt,
                percent.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 19);
        assert_eq!(row_count(stmt, &mut rows), SQL_SUCCESS);
        assert_eq!(rows, 0);
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 3. The schema, procedure, and column names are search patterns.
        let mut schema = b"d%\0".to_vec();
        assert_eq!(
            (procedure_columns)(
                stmt,
                std::ptr::null_mut(),
                0,
                schema.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(fetch(stmt), SQL_SUCCESS);
        assert_eq!(fetch(stmt), SQL_SUCCESS);
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        let mut proc_pattern = b"usp_customer_\0".to_vec();
        assert_eq!(
            (procedure_columns)(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                proc_pattern.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(fetch(stmt), SQL_SUCCESS);
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        let mut column_pattern = b"@RETURN%\0".to_vec();
        assert_eq!(
            (procedure_columns)(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                column_pattern.as_mut_ptr(),
                -3,
            ),
            SQL_SUCCESS
        );
        assert_eq!(fetch(stmt), SQL_SUCCESS);
        assert_eq!(fetch(stmt), SQL_SUCCESS);
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 4. A negative length other than SQL_NTS is HY090.
        let mut negative = b"usp_customers\0".to_vec();
        assert_eq!(
            (procedure_columns)(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                negative.as_mut_ptr(),
                -5,
                std::ptr::null_mut(),
                0,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY090"
        );

        // 5. An open cursor is 24000 before any state change.
        let mut select = b"select customer_id, name from customers order by customer_id\0".to_vec();
        assert_eq!((exec_direct)(stmt, select.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(
            (procedure_columns)(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"24000"
        );
        // The open cursor is untouched.
        assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 2);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 6. A successful call clears prepared state: SQLExecute is HY010.
        let mut prepared = b"select customer_id from customers order by customer_id\0".to_vec();
        assert_eq!((prepare)(stmt, prepared.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(
            (procedure_columns)(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        assert_eq!((execute)(stmt), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY010"
        );

        // 7. Invalid handles: null, a DBC, a freed token, and a disconnected
        // connection.
        assert_eq!(
            (procedure_columns)(
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_INVALID_HANDLE
        );
        assert_eq!(
            (procedure_columns)(
                dbc,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_INVALID_HANDLE
        );
        let mut dropped: SqlHandle = std::ptr::null_mut();
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut dropped), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_STMT, dropped), SQL_SUCCESS);
        assert_eq!(
            (procedure_columns)(
                dropped,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_INVALID_HANDLE
        );
        assert_eq!(disconnect(dbc), SQL_SUCCESS);
        assert_eq!(
            (procedure_columns)(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_INVALID_HANDLE
        );

        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }

    env_guard.remove("FLEX_ODBC_CONFIG");
}

/// `SQLProcedureColumnsW` through the real DLL: UTF-16LE filters,
/// `SQLWCHAR`-counted name lengths, ANSI parity, the nineteen-column catalog,
/// the nullable filters, the open-cursor gate, prepared-state clearing, and the
/// inherited sidecar mappings.
#[test]
fn procedure_columns_w_through_the_dll() {
    let mock = mock_sidecar_path();
    assert!(
        mock.is_file(),
        "mock sidecar is not built at {}; run `cargo build -p flex-odbc-test-harness`",
        mock.display()
    );

    let temp = tempfile::tempdir().expect("tempdir");
    let config = temp.path().join("driver.properties");
    std::fs::write(
        &config,
        format!(
            "implementation.cmd=\"{}\"\nprotocol.type=protobuf\nipc.mode=pipe\n",
            mock.display()
        ),
    )
    .expect("write driver.properties");
    let report = temp.path().join("report.log");

    // SAFETY: the config-using tests are serialized by CONFIG_ENV_LOCK.
    let _env_lock = CONFIG_ENV_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let env_guard = EnvGuard::new();
    env_guard.set("FLEX_ODBC_CONFIG", &config);
    env_guard.set("MOCK_SIDECAR_REPORT", &report);

    let library = library();

    // SAFETY: symbols resolved with the signatures the driver exports.
    let alloc: Symbol<'_, AllocHandleFn> =
        unsafe { library.get(b"SQLAllocHandle\0") }.expect("SQLAllocHandle");
    let free: Symbol<'_, FreeHandleFn> =
        unsafe { library.get(b"SQLFreeHandle\0") }.expect("SQLFreeHandle");
    let set_env_attr: Symbol<'_, SetEnvAttrFn> =
        unsafe { library.get(b"SQLSetEnvAttr\0") }.expect("SQLSetEnvAttr");
    let get_diag_rec: Symbol<'_, GetDiagRecFn> =
        unsafe { library.get(b"SQLGetDiagRec\0") }.expect("SQLGetDiagRec");
    let driver_connect: Symbol<'_, DriverConnectFn> =
        unsafe { library.get(b"SQLDriverConnect\0") }.expect("SQLDriverConnect");
    let disconnect: Symbol<'_, DisconnectFn> =
        unsafe { library.get(b"SQLDisconnect\0") }.expect("SQLDisconnect");
    let prepare: Symbol<'_, PrepareFn> =
        unsafe { library.get(b"SQLPrepare\0") }.expect("SQLPrepare");
    let exec_direct: Symbol<'_, ExecDirectFn> =
        unsafe { library.get(b"SQLExecDirect\0") }.expect("SQLExecDirect");
    let execute: Symbol<'_, ExecuteFn> =
        unsafe { library.get(b"SQLExecute\0") }.expect("SQLExecute");
    let procedure_columns: Symbol<'_, ProcedureColumnsFn> =
        unsafe { library.get(b"SQLProcedureColumns\0") }.expect("SQLProcedureColumns");
    let procedure_columns_w: Symbol<'_, ProcedureColumnsWFn> =
        unsafe { library.get(b"SQLProcedureColumnsW\0") }.expect("SQLProcedureColumnsW");
    let num_result_cols: Symbol<'_, NumResultColsFn> =
        unsafe { library.get(b"SQLNumResultCols\0") }.expect("SQLNumResultCols");
    let describe_col: Symbol<'_, DescribeColFn> =
        unsafe { library.get(b"SQLDescribeCol\0") }.expect("SQLDescribeCol");
    let row_count: Symbol<'_, RowCountFn> =
        unsafe { library.get(b"SQLRowCount\0") }.expect("SQLRowCount");
    let fetch: Symbol<'_, FetchFn> = unsafe { library.get(b"SQLFetch\0") }.expect("SQLFetch");
    let get_data: Symbol<'_, GetDataFn> =
        unsafe { library.get(b"SQLGetData\0") }.expect("SQLGetData");
    let close_cursor: Symbol<'_, CloseCursorFn> =
        unsafe { library.get(b"SQLCloseCursor\0") }.expect("SQLCloseCursor");
    let get_functions: Symbol<'_, GetFunctionsFn> =
        unsafe { library.get(b"SQLGetFunctions\0") }.expect("SQLGetFunctions");

    // The mock reports one generic line per `get_procedure_columns` frame.
    let get_procedure_columns_frames = || -> usize {
        std::fs::read_to_string(&report)
            .unwrap_or_default()
            .lines()
            .filter(|line| *line == "request get_procedure_columns")
            .count()
    };

    let mut env: SqlHandle = std::ptr::null_mut();
    let mut dbc: SqlHandle = std::ptr::null_mut();
    let mut stmt: SqlHandle = std::ptr::null_mut();
    let mut count: i16 = -1;
    let mut rows: isize = 0;
    let mut name = [0u8; 64];
    let mut name_length: i16 = 0;
    let mut data_type: i16 = 0;
    let mut column_size: usize = 0;
    let mut decimal_digits: i16 = 0;
    let mut nullable: i16 = 0;

    // SAFETY: the driver owns whatever it allocates and we free it below.
    unsafe {
        assert_eq!(
            alloc(SQL_HANDLE_ENV, std::ptr::null_mut(), &mut env),
            SQL_SUCCESS
        );
        assert_eq!(
            set_env_attr(env, SQL_ATTR_ODBC_VERSION, 3usize as *mut c_void, 0),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_DBC, env, &mut dbc), SQL_SUCCESS);

        let mut input = b"DSN=mock;\0".to_vec();
        let mut output = [0u8; 128];
        let mut output_length: i16 = 0;
        assert_eq!(
            driver_connect(
                dbc,
                std::ptr::null_mut(),
                input.as_mut_ptr(),
                -3,
                output.as_mut_ptr(),
                output.len() as i16,
                &mut output_length,
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut stmt), SQL_SUCCESS);

        // Reads one text column with ANSI SQLGetData; a NULL cell is `None`.
        let read_text = |statement: SqlHandle, column: u16| -> Option<String> {
            let mut buffer = [0u8; 64];
            let mut indicator: isize = 0;
            assert_eq!(
                get_data(
                    statement,
                    column,
                    SQL_C_CHAR,
                    buffer.as_mut_ptr() as *mut c_void,
                    buffer.len() as isize,
                    &mut indicator,
                ),
                SQL_SUCCESS
            );
            if indicator == SQL_NULL_DATA {
                return None;
            }
            let length = usize::try_from(indicator).expect("text length");
            Some(String::from_utf8(buffer[..length].to_vec()).expect("utf8"))
        };
        // Reads one numeric column as `SQL_C_SLONG`; a NULL cell is `None`.
        let read_number = |statement: SqlHandle, column: u16| -> Option<String> {
            let mut buffer = [0u8; 4];
            let mut indicator: isize = 0;
            assert_eq!(
                get_data(
                    statement,
                    column,
                    SQL_C_SLONG,
                    buffer.as_mut_ptr() as *mut c_void,
                    0,
                    &mut indicator,
                ),
                SQL_SUCCESS
            );
            if indicator == SQL_NULL_DATA {
                return None;
            }
            assert_eq!(indicator, 4);
            Some(i32::from_ne_bytes(buffer).to_string())
        };
        // Fetches one row as the nineteen reference columns.
        let read_row = |statement: SqlHandle| -> [Option<String>; 19] {
            assert_eq!(fetch(statement), SQL_SUCCESS);
            [
                read_text(statement, 1),
                read_text(statement, 2),
                read_text(statement, 3),
                read_text(statement, 4),
                read_number(statement, 5),
                read_number(statement, 6),
                read_text(statement, 7),
                read_number(statement, 8),
                read_number(statement, 9),
                read_number(statement, 10),
                read_number(statement, 11),
                read_number(statement, 12),
                read_text(statement, 13),
                read_text(statement, 14),
                read_number(statement, 15),
                read_number(statement, 16),
                read_number(statement, 17),
                read_number(statement, 18),
                read_text(statement, 19),
            ]
        };
        let expected = |values: [Option<&str>; 19]| -> [Option<String>; 19] {
            values.map(|value| value.map(|text| text.to_owned()))
        };

        let customers_row = expected([
            None,
            Some("dbo"),
            Some("usp_customers"),
            Some("@RETURN_VALUE"),
            Some("5"),
            Some("4"),
            Some("int"),
            Some("10"),
            Some("4"),
            Some("0"),
            Some("10"),
            Some("0"),
            None,
            None,
            Some("4"),
            None,
            None,
            Some("0"),
            Some("NO"),
        ]);
        let orders_row = expected([
            None,
            Some("dbo"),
            Some("usp_orders"),
            Some("@RETURN_VALUE"),
            Some("5"),
            Some("4"),
            Some("int"),
            Some("10"),
            Some("4"),
            Some("0"),
            Some("10"),
            Some("0"),
            None,
            None,
            Some("4"),
            None,
            None,
            Some("0"),
            Some("NO"),
        ]);

        // 1. All filters null: the nineteen-column catalog and both rows.
        assert_eq!(
            procedure_columns_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 19);
        let expected_names = [
            "PROCEDURE_CAT",
            "PROCEDURE_SCHEM",
            "PROCEDURE_NAME",
            "COLUMN_NAME",
            "COLUMN_TYPE",
            "DATA_TYPE",
            "TYPE_NAME",
            "COLUMN_SIZE",
            "BUFFER_LENGTH",
            "DECIMAL_DIGITS",
            "NUM_PREC_RADIX",
            "NULLABLE",
            "REMARKS",
            "COLUMN_DEF",
            "SQL_DATA_TYPE",
            "SQL_DATETIME_SUB",
            "CHAR_OCTET_LENGTH",
            "ORDINAL_POSITION",
            "IS_NULLABLE",
        ];
        let expected_types = [
            -9_i16, -9, -9, -9, 5, 5, -9, 4, 4, 5, 5, 5, 12, -9, 5, 5, 4, 4, 12,
        ];
        for (index, (expected_name, expected_type)) in
            expected_names.iter().zip(expected_types).enumerate()
        {
            let column = (index + 1) as u16;
            assert_eq!(
                describe_col(
                    stmt,
                    column,
                    name.as_mut_ptr(),
                    name.len() as i16,
                    &mut name_length,
                    &mut data_type,
                    &mut column_size,
                    &mut decimal_digits,
                    &mut nullable,
                ),
                SQL_SUCCESS
            );
            assert_eq!(&name[..expected_name.len()], expected_name.as_bytes());
            assert_eq!(data_type, expected_type);
        }
        assert_eq!(row_count(stmt, &mut rows), SQL_SUCCESS);
        assert_eq!(rows, -1);
        assert_eq!(read_row(stmt), customers_row);
        assert_eq!(read_row(stmt), orders_row);
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        let mut state = [0u8; 6];
        let mut native_error: i32 = 0;
        let mut message = [0u8; 64];
        let mut message_length: i16 = 0;
        assert_eq!(
            get_diag_rec(
                SQL_HANDLE_STMT,
                stmt,
                1,
                state.as_mut_ptr(),
                &mut native_error,
                message.as_mut_ptr(),
                message.len() as i16,
                &mut message_length,
            ),
            SQL_NO_DATA
        );
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 2. ANSI parity: the same nineteen columns and the same two rows.
        assert_eq!(
            procedure_columns(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 19);
        assert_eq!(read_row(stmt), customers_row);
        assert_eq!(read_row(stmt), orders_row);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 3. Catalog filters are forwarded and match nothing in the
        // NULL-catalog sample; null is unconstrained.
        let mut empty = wide("");
        let mut catalog_name = wide("flex_odbc_test");
        let mut catalog_percent = wide("fl%");
        for (pointer, length) in [
            (catalog_name.as_mut_ptr(), -3),
            (catalog_percent.as_mut_ptr(), -3),
            (empty.as_mut_ptr(), 0),
        ] {
            assert_eq!(
                procedure_columns_w(
                    stmt,
                    pointer,
                    length,
                    std::ptr::null_mut(),
                    0,
                    std::ptr::null_mut(),
                    0,
                    std::ptr::null_mut(),
                    0,
                ),
                SQL_SUCCESS
            );
            assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
            assert_eq!(count, 19);
            assert_eq!(fetch(stmt), SQL_NO_DATA);
            assert_eq!(row_count(stmt, &mut rows), SQL_SUCCESS);
            assert_eq!(rows, 0);
            assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        }
        assert_eq!(
            procedure_columns_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(read_row(stmt), customers_row);
        assert_eq!(read_row(stmt), orders_row);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 4. Schema is a search pattern.
        let mut schema_pattern = wide("d%");
        assert_eq!(
            procedure_columns_w(
                stmt,
                std::ptr::null_mut(),
                0,
                schema_pattern.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(fetch(stmt), SQL_SUCCESS);
        assert_eq!(fetch(stmt), SQL_SUCCESS);
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        let mut missing_schema = wide("no_such_schema_xyz");
        assert_eq!(
            procedure_columns_w(
                stmt,
                std::ptr::null_mut(),
                0,
                missing_schema.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 5. Procedure name is a search pattern; `_` is one character.
        let mut proc = wide("usp_customers");
        assert_eq!(
            procedure_columns_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                proc.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(read_row(stmt)[2].as_deref(), Some("usp_customers"));
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        let mut proc_percent = wide("usp_%");
        assert_eq!(
            procedure_columns_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                proc_percent.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(fetch(stmt), SQL_SUCCESS);
        assert_eq!(fetch(stmt), SQL_SUCCESS);
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        let mut proc_underscore = wide("usp_customer_");
        assert_eq!(
            procedure_columns_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                proc_underscore.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(read_row(stmt)[2].as_deref(), Some("usp_customers"));
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        let mut missing_proc = wide("no_such_proc_xyz");
        for (pointer, length) in [(missing_proc.as_mut_ptr(), -3), (empty.as_mut_ptr(), 0)] {
            assert_eq!(
                procedure_columns_w(
                    stmt,
                    std::ptr::null_mut(),
                    0,
                    std::ptr::null_mut(),
                    0,
                    pointer,
                    length,
                    std::ptr::null_mut(),
                    0,
                ),
                SQL_SUCCESS
            );
            assert_eq!(fetch(stmt), SQL_NO_DATA);
            assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        }

        // 6. Column name is a search pattern.
        let mut column_percent = wide("@RETURN%");
        let mut column_underscore = wide("@RETURN_VALU_");
        for pointer in [column_percent.as_mut_ptr(), column_underscore.as_mut_ptr()] {
            assert_eq!(
                procedure_columns_w(
                    stmt,
                    std::ptr::null_mut(),
                    0,
                    std::ptr::null_mut(),
                    0,
                    std::ptr::null_mut(),
                    0,
                    pointer,
                    -3,
                ),
                SQL_SUCCESS
            );
            assert_eq!(fetch(stmt), SQL_SUCCESS);
            assert_eq!(fetch(stmt), SQL_SUCCESS);
            assert_eq!(fetch(stmt), SQL_NO_DATA);
            assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        }
        let mut missing_column = wide("no_such_column_xyz");
        assert_eq!(
            procedure_columns_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                missing_column.as_mut_ptr(),
                -3,
            ),
            SQL_SUCCESS
        );
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 7. `NameLength3` counts `SQLWCHAR` units: 13 selects
        // `usp_customers`. A byte reading would consume six or seven units
        // (`usp_cu...`) and return no rows.
        assert_eq!(
            procedure_columns_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                proc.as_mut_ptr(),
                13,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(read_row(stmt), customers_row);
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 8. A null pointer is unconstrained; an empty string matches only the
        // empty name.
        assert_eq!(
            procedure_columns_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                empty.as_mut_ptr(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        assert_eq!(
            procedure_columns_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                empty.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        assert_eq!(
            procedure_columns_w(
                stmt,
                std::ptr::null_mut(),
                0,
                empty.as_mut_ptr(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        assert_eq!(
            procedure_columns_w(
                stmt,
                empty.as_mut_ptr(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        assert_eq!(
            procedure_columns_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(read_row(stmt), customers_row);
        assert_eq!(read_row(stmt), orders_row);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 9. A negative length other than SQL_NTS on each non-null pointer is
        // HY090, installs nothing, and sends no request.
        let frames_before_negative = get_procedure_columns_frames();
        let mut bad = wide("x");
        let mut good_column = wide("@RETURN_VALUE");
        assert_eq!(
            procedure_columns_w(
                stmt,
                bad.as_mut_ptr(),
                -5,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY090"
        );
        assert_eq!(num_result_cols(stmt, &mut count), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY010"
        );
        assert_eq!(
            procedure_columns_w(
                stmt,
                std::ptr::null_mut(),
                0,
                bad.as_mut_ptr(),
                -5,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY090"
        );
        assert_eq!(
            procedure_columns_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                proc.as_mut_ptr(),
                -5,
                std::ptr::null_mut(),
                0,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY090"
        );
        assert_eq!(
            procedure_columns_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                good_column.as_mut_ptr(),
                -5,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY090"
        );
        assert_eq!(get_procedure_columns_frames(), frames_before_negative);

        // 10. A null pointer ignores its length.
        assert_eq!(
            procedure_columns_w(
                stmt,
                std::ptr::null_mut(),
                -5,
                std::ptr::null_mut(),
                -5,
                std::ptr::null_mut(),
                -5,
                std::ptr::null_mut(),
                -5,
            ),
            SQL_SUCCESS
        );
        assert_eq!(read_row(stmt), customers_row);
        assert_eq!(read_row(stmt), orders_row);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 11. An open cursor is 24000 before the filter reads; the cursor is
        // untouched.
        let mut two_columns =
            b"select customer_id, name from customers order by customer_id\0".to_vec();
        assert_eq!(exec_direct(stmt, two_columns.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(
            procedure_columns_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"24000"
        );
        assert_eq!(
            procedure_columns_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                proc.as_mut_ptr(),
                -5,
                std::ptr::null_mut(),
                0,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"24000"
        );
        assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 2);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 12. A successful wide catalog call clears the prepared state.
        assert_eq!(prepare(stmt, two_columns.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(
            procedure_columns_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        assert_eq!(execute(stmt), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY010"
        );

        // 13. One `get_procedure_columns` frame for a successful call, none for
        // a bad length.
        let frames_before = get_procedure_columns_frames();
        assert_eq!(
            procedure_columns_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        let frames_after = get_procedure_columns_frames();
        assert_eq!(frames_after, frames_before + 1);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        assert_eq!(
            procedure_columns_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                proc.as_mut_ptr(),
                -5,
                std::ptr::null_mut(),
                0,
            ),
            SQL_ERROR
        );
        assert_eq!(get_procedure_columns_frames(), frames_after);

        // 14. A `procedure-columns-fail` rejection keeps the sidecar's
        // SQLSTATE. The mock reads its mode at spawn, so this needs a fresh
        // environment.
        env_guard.set("MOCK_SIDECAR_MODE", "procedure-columns-fail");
        env_guard.set("MOCK_SIDECAR_SQLSTATE", "HYT00");
        let mut env2: SqlHandle = std::ptr::null_mut();
        let mut dbc2: SqlHandle = std::ptr::null_mut();
        let mut stmt2: SqlHandle = std::ptr::null_mut();
        assert_eq!(
            alloc(SQL_HANDLE_ENV, std::ptr::null_mut(), &mut env2),
            SQL_SUCCESS
        );
        assert_eq!(
            set_env_attr(env2, SQL_ATTR_ODBC_VERSION, 3usize as *mut c_void, 0),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_DBC, env2, &mut dbc2), SQL_SUCCESS);
        let mut input2 = b"DSN=mock;\0".to_vec();
        let mut output2 = [0u8; 128];
        let mut output_length2: i16 = 0;
        assert_eq!(
            driver_connect(
                dbc2,
                std::ptr::null_mut(),
                input2.as_mut_ptr(),
                -3,
                output2.as_mut_ptr(),
                output2.len() as i16,
                &mut output_length2,
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc2, &mut stmt2), SQL_SUCCESS);
        assert_eq!(
            procedure_columns_w(
                stmt2,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt2),
            *b"HYT00"
        );
        assert_eq!(free(SQL_HANDLE_STMT, stmt2), SQL_SUCCESS);
        assert_eq!(disconnect(dbc2), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_DBC, dbc2), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env2), SQL_SUCCESS);
        env_guard.remove("MOCK_SIDECAR_MODE");
        env_guard.remove("MOCK_SIDECAR_SQLSTATE");

        // 15. A dead sidecar is 08S01 and is shut down.
        env_guard.set("MOCK_SIDECAR_MODE", "die-after-connect");
        let mut env3: SqlHandle = std::ptr::null_mut();
        let mut dbc3: SqlHandle = std::ptr::null_mut();
        let mut stmt3: SqlHandle = std::ptr::null_mut();
        assert_eq!(
            alloc(SQL_HANDLE_ENV, std::ptr::null_mut(), &mut env3),
            SQL_SUCCESS
        );
        assert_eq!(
            set_env_attr(env3, SQL_ATTR_ODBC_VERSION, 3usize as *mut c_void, 0),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_DBC, env3, &mut dbc3), SQL_SUCCESS);
        let mut input3 = b"DSN=mock;\0".to_vec();
        let mut output3 = [0u8; 128];
        let mut output_length3: i16 = 0;
        assert_eq!(
            driver_connect(
                dbc3,
                std::ptr::null_mut(),
                input3.as_mut_ptr(),
                -3,
                output3.as_mut_ptr(),
                output3.len() as i16,
                &mut output_length3,
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc3, &mut stmt3), SQL_SUCCESS);
        assert_eq!(
            procedure_columns_w(
                stmt3,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt3),
            *b"08S01"
        );
        assert_eq!(free(SQL_HANDLE_STMT, stmt3), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_DBC, dbc3), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env3), SQL_SUCCESS);
        env_guard.remove("MOCK_SIDECAR_MODE");

        // 16. `SQL_API_SQLPROCEDURECOLUMNS` (66) is shared by the ANSI and wide
        // symbols.
        let mut supported: u16 = 0;
        assert_eq!(
            get_functions(dbc, SQL_API_SQLPROCEDURECOLUMNS, &mut supported),
            SQL_SUCCESS
        );
        assert_eq!(supported, SQL_TRUE);

        // 17. Invalid handles are SQL_INVALID_HANDLE with no diagnostic.
        assert_eq!(
            procedure_columns_w(
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_INVALID_HANDLE
        );
        assert_eq!(
            procedure_columns_w(
                dbc,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_INVALID_HANDLE
        );
        let mut dropped: SqlHandle = std::ptr::null_mut();
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut dropped), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_STMT, dropped), SQL_SUCCESS);
        assert_eq!(
            procedure_columns_w(
                dropped,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_INVALID_HANDLE
        );
        assert_eq!(disconnect(dbc), SQL_SUCCESS);
        assert_eq!(
            procedure_columns_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_INVALID_HANDLE
        );

        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }

    env_guard.remove("MOCK_SIDECAR_REPORT");
    env_guard.remove("MOCK_SIDECAR_MODE");
    env_guard.remove("MOCK_SIDECAR_SQLSTATE");
    env_guard.remove("FLEX_ODBC_CONFIG");
}

/// `SQLProceduresW` through the real DLL: UTF-16LE filters,
/// `SQLWCHAR`-counted name lengths, ANSI parity, the eight-column catalog, the
/// nullable filters, the open-cursor gate, prepared-state clearing, and the
/// inherited sidecar mappings.
#[test]
fn procedures_w_through_the_dll() {
    let mock = mock_sidecar_path();
    assert!(
        mock.is_file(),
        "mock sidecar is not built at {}; run `cargo build -p flex-odbc-test-harness`",
        mock.display()
    );

    let temp = tempfile::tempdir().expect("tempdir");
    let config = temp.path().join("driver.properties");
    std::fs::write(
        &config,
        format!(
            "implementation.cmd=\"{}\"\nprotocol.type=protobuf\nipc.mode=pipe\n",
            mock.display()
        ),
    )
    .expect("write driver.properties");
    let report = temp.path().join("report.log");

    // SAFETY: the config-using tests are serialized by CONFIG_ENV_LOCK.
    let _env_lock = CONFIG_ENV_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let env_guard = EnvGuard::new();
    env_guard.set("FLEX_ODBC_CONFIG", &config);
    env_guard.set("MOCK_SIDECAR_REPORT", &report);

    let library = library();

    // SAFETY: symbols resolved with the signatures the driver exports.
    let alloc: Symbol<'_, AllocHandleFn> =
        unsafe { library.get(b"SQLAllocHandle\0") }.expect("SQLAllocHandle");
    let free: Symbol<'_, FreeHandleFn> =
        unsafe { library.get(b"SQLFreeHandle\0") }.expect("SQLFreeHandle");
    let set_env_attr: Symbol<'_, SetEnvAttrFn> =
        unsafe { library.get(b"SQLSetEnvAttr\0") }.expect("SQLSetEnvAttr");
    let get_diag_rec: Symbol<'_, GetDiagRecFn> =
        unsafe { library.get(b"SQLGetDiagRec\0") }.expect("SQLGetDiagRec");
    let driver_connect: Symbol<'_, DriverConnectFn> =
        unsafe { library.get(b"SQLDriverConnect\0") }.expect("SQLDriverConnect");
    let disconnect: Symbol<'_, DisconnectFn> =
        unsafe { library.get(b"SQLDisconnect\0") }.expect("SQLDisconnect");
    let prepare: Symbol<'_, PrepareFn> =
        unsafe { library.get(b"SQLPrepare\0") }.expect("SQLPrepare");
    let exec_direct: Symbol<'_, ExecDirectFn> =
        unsafe { library.get(b"SQLExecDirect\0") }.expect("SQLExecDirect");
    let execute: Symbol<'_, ExecuteFn> =
        unsafe { library.get(b"SQLExecute\0") }.expect("SQLExecute");
    let procedures: Symbol<'_, ProceduresFn> =
        unsafe { library.get(b"SQLProcedures\0") }.expect("SQLProcedures");
    let procedures_w: Symbol<'_, ProceduresWFn> =
        unsafe { library.get(b"SQLProceduresW\0") }.expect("SQLProceduresW");
    let num_result_cols: Symbol<'_, NumResultColsFn> =
        unsafe { library.get(b"SQLNumResultCols\0") }.expect("SQLNumResultCols");
    let describe_col: Symbol<'_, DescribeColFn> =
        unsafe { library.get(b"SQLDescribeCol\0") }.expect("SQLDescribeCol");
    let row_count: Symbol<'_, RowCountFn> =
        unsafe { library.get(b"SQLRowCount\0") }.expect("SQLRowCount");
    let fetch: Symbol<'_, FetchFn> = unsafe { library.get(b"SQLFetch\0") }.expect("SQLFetch");
    let get_data: Symbol<'_, GetDataFn> =
        unsafe { library.get(b"SQLGetData\0") }.expect("SQLGetData");
    let close_cursor: Symbol<'_, CloseCursorFn> =
        unsafe { library.get(b"SQLCloseCursor\0") }.expect("SQLCloseCursor");
    let get_functions: Symbol<'_, GetFunctionsFn> =
        unsafe { library.get(b"SQLGetFunctions\0") }.expect("SQLGetFunctions");

    // The mock reports one generic line per `get_procedures` frame.
    let get_procedures_frames = || -> usize {
        std::fs::read_to_string(&report)
            .unwrap_or_default()
            .lines()
            .filter(|line| *line == "request get_procedures")
            .count()
    };

    let mut env: SqlHandle = std::ptr::null_mut();
    let mut dbc: SqlHandle = std::ptr::null_mut();
    let mut stmt: SqlHandle = std::ptr::null_mut();
    let mut count: i16 = -1;
    let mut rows: isize = 0;
    let mut name = [0u8; 64];
    let mut name_length: i16 = 0;
    let mut data_type: i16 = 0;
    let mut column_size: usize = 0;
    let mut decimal_digits: i16 = 0;
    let mut nullable: i16 = 0;

    // SAFETY: the driver owns whatever it allocates and we free it below.
    unsafe {
        assert_eq!(
            alloc(SQL_HANDLE_ENV, std::ptr::null_mut(), &mut env),
            SQL_SUCCESS
        );
        assert_eq!(
            set_env_attr(env, SQL_ATTR_ODBC_VERSION, 3usize as *mut c_void, 0),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_DBC, env, &mut dbc), SQL_SUCCESS);

        let mut input = b"DSN=mock;\0".to_vec();
        let mut output = [0u8; 128];
        let mut output_length: i16 = 0;
        assert_eq!(
            driver_connect(
                dbc,
                std::ptr::null_mut(),
                input.as_mut_ptr(),
                -3,
                output.as_mut_ptr(),
                output.len() as i16,
                &mut output_length,
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut stmt), SQL_SUCCESS);

        // Reads one text column with ANSI SQLGetData; a NULL cell is `None`.
        let read_text = |statement: SqlHandle, column: u16| -> Option<String> {
            let mut buffer = [0u8; 64];
            let mut indicator: isize = 0;
            assert_eq!(
                get_data(
                    statement,
                    column,
                    SQL_C_CHAR,
                    buffer.as_mut_ptr() as *mut c_void,
                    buffer.len() as isize,
                    &mut indicator,
                ),
                SQL_SUCCESS
            );
            if indicator == SQL_NULL_DATA {
                return None;
            }
            let length = usize::try_from(indicator).expect("text length");
            Some(String::from_utf8(buffer[..length].to_vec()).expect("utf8"))
        };
        // Reads one numeric column as `SQL_C_SLONG`; a NULL cell is `None`.
        let read_number = |statement: SqlHandle, column: u16| -> Option<String> {
            let mut buffer = [0u8; 4];
            let mut indicator: isize = 0;
            assert_eq!(
                get_data(
                    statement,
                    column,
                    SQL_C_SLONG,
                    buffer.as_mut_ptr() as *mut c_void,
                    0,
                    &mut indicator,
                ),
                SQL_SUCCESS
            );
            if indicator == SQL_NULL_DATA {
                return None;
            }
            assert_eq!(indicator, 4);
            Some(i32::from_ne_bytes(buffer).to_string())
        };
        // Fetches one row as the eight reference columns.
        let read_row = |statement: SqlHandle| -> [Option<String>; 8] {
            assert_eq!(fetch(statement), SQL_SUCCESS);
            [
                read_text(statement, 1),
                read_text(statement, 2),
                read_text(statement, 3),
                read_number(statement, 4),
                read_number(statement, 5),
                read_number(statement, 6),
                read_text(statement, 7),
                read_number(statement, 8),
            ]
        };
        let expected = |values: [Option<&str>; 8]| -> [Option<String>; 8] {
            values.map(|value| value.map(|text| text.to_owned()))
        };

        let customers_row = expected([
            None,
            Some("dbo"),
            Some("usp_customers"),
            Some("-1"),
            Some("-1"),
            Some("-1"),
            None,
            Some("2"),
        ]);
        let orders_row = expected([
            None,
            Some("dbo"),
            Some("usp_orders"),
            Some("-1"),
            Some("-1"),
            Some("-1"),
            None,
            Some("2"),
        ]);

        // 1. All filters null: the eight-column catalog and both procedures.
        assert_eq!(
            procedures_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 8);
        let expected_names = [
            "PROCEDURE_CAT",
            "PROCEDURE_SCHEM",
            "PROCEDURE_NAME",
            "NUM_INPUT_PARAMS",
            "NUM_OUTPUT_PARAMS",
            "NUM_RESULT_SETS",
            "REMARKS",
            "PROCEDURE_TYPE",
        ];
        let expected_types = [-9_i16, -9, -9, 4, 4, 4, 12, 5];
        for (index, (expected_name, expected_type)) in
            expected_names.iter().zip(expected_types).enumerate()
        {
            let column = (index + 1) as u16;
            assert_eq!(
                describe_col(
                    stmt,
                    column,
                    name.as_mut_ptr(),
                    name.len() as i16,
                    &mut name_length,
                    &mut data_type,
                    &mut column_size,
                    &mut decimal_digits,
                    &mut nullable,
                ),
                SQL_SUCCESS
            );
            assert_eq!(&name[..expected_name.len()], expected_name.as_bytes());
            assert_eq!(data_type, expected_type);
        }
        assert_eq!(row_count(stmt, &mut rows), SQL_SUCCESS);
        assert_eq!(rows, -1);
        assert_eq!(read_row(stmt), customers_row);
        assert_eq!(read_row(stmt), orders_row);
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        let mut state = [0u8; 6];
        let mut native_error: i32 = 0;
        let mut message = [0u8; 64];
        let mut message_length: i16 = 0;
        assert_eq!(
            get_diag_rec(
                SQL_HANDLE_STMT,
                stmt,
                1,
                state.as_mut_ptr(),
                &mut native_error,
                message.as_mut_ptr(),
                message.len() as i16,
                &mut message_length,
            ),
            SQL_NO_DATA
        );
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 2. ANSI parity: the same eight columns and the same two rows.
        assert_eq!(
            procedures(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 8);
        assert_eq!(read_row(stmt), customers_row);
        assert_eq!(read_row(stmt), orders_row);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 3. Catalog filters are forwarded and match nothing in the
        // NULL-catalog sample; null is unconstrained.
        let mut catalog_name = wide("flex_odbc_test");
        let mut catalog_percent = wide("fl%");
        let mut empty_catalog = wide("");
        for (pointer, length) in [
            (catalog_name.as_mut_ptr(), -3),
            (catalog_percent.as_mut_ptr(), -3),
            (empty_catalog.as_mut_ptr(), 0),
        ] {
            assert_eq!(
                procedures_w(
                    stmt,
                    pointer,
                    length,
                    std::ptr::null_mut(),
                    0,
                    std::ptr::null_mut(),
                    0,
                ),
                SQL_SUCCESS
            );
            assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
            assert_eq!(count, 8);
            assert_eq!(fetch(stmt), SQL_NO_DATA);
            assert_eq!(row_count(stmt, &mut rows), SQL_SUCCESS);
            assert_eq!(rows, 0);
            assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        }
        assert_eq!(
            procedures_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(read_row(stmt), customers_row);
        assert_eq!(read_row(stmt), orders_row);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 4. Schema is a search pattern.
        let mut schema = wide("dbo");
        let mut schema_pattern = wide("d%");
        for pointer in [schema.as_mut_ptr(), schema_pattern.as_mut_ptr()] {
            assert_eq!(
                procedures_w(
                    stmt,
                    std::ptr::null_mut(),
                    0,
                    pointer,
                    -3,
                    std::ptr::null_mut(),
                    0,
                ),
                SQL_SUCCESS
            );
            assert_eq!(fetch(stmt), SQL_SUCCESS);
            assert_eq!(fetch(stmt), SQL_SUCCESS);
            assert_eq!(fetch(stmt), SQL_NO_DATA);
            assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        }
        let mut missing_schema = wide("no_such_schema_xyz");
        let mut empty = wide("");
        for (pointer, length) in [(missing_schema.as_mut_ptr(), -3), (empty.as_mut_ptr(), 0)] {
            assert_eq!(
                procedures_w(
                    stmt,
                    std::ptr::null_mut(),
                    0,
                    pointer,
                    length,
                    std::ptr::null_mut(),
                    0,
                ),
                SQL_SUCCESS
            );
            assert_eq!(fetch(stmt), SQL_NO_DATA);
            assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        }

        // 5. Procedure name is a search pattern; `_` is one character.
        let mut proc = wide("usp_customers");
        assert_eq!(
            procedures_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                proc.as_mut_ptr(),
                -3,
            ),
            SQL_SUCCESS
        );
        assert_eq!(read_row(stmt)[2].as_deref(), Some("usp_customers"));
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        let mut proc_percent = wide("usp_%");
        assert_eq!(
            procedures_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                proc_percent.as_mut_ptr(),
                -3,
            ),
            SQL_SUCCESS
        );
        assert_eq!(fetch(stmt), SQL_SUCCESS);
        assert_eq!(fetch(stmt), SQL_SUCCESS);
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        let mut proc_underscore = wide("usp_customer_");
        assert_eq!(
            procedures_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                proc_underscore.as_mut_ptr(),
                -3,
            ),
            SQL_SUCCESS
        );
        assert_eq!(read_row(stmt)[2].as_deref(), Some("usp_customers"));
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        let mut missing_proc = wide("no_such_proc_xyz");
        for (pointer, length) in [(missing_proc.as_mut_ptr(), -3), (empty.as_mut_ptr(), 0)] {
            assert_eq!(
                procedures_w(
                    stmt,
                    std::ptr::null_mut(),
                    0,
                    std::ptr::null_mut(),
                    0,
                    pointer,
                    length,
                ),
                SQL_SUCCESS
            );
            assert_eq!(fetch(stmt), SQL_NO_DATA);
            assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        }

        // 6. `NameLength3` counts `SQLWCHAR` units: 13 selects
        // `usp_customers`. A byte reading would consume six or seven units
        // (`usp_cu...`) and return no rows.
        assert_eq!(
            procedures_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                proc.as_mut_ptr(),
                13,
            ),
            SQL_SUCCESS
        );
        assert_eq!(read_row(stmt), customers_row);
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 7. A null pointer is unconstrained; an empty string matches only the
        // empty name.
        let mut empty_proc = wide("");
        assert_eq!(
            procedures_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                empty_proc.as_mut_ptr(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        assert_eq!(
            procedures_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                empty_proc.as_mut_ptr(),
                -3,
            ),
            SQL_SUCCESS
        );
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        assert_eq!(
            procedures_w(
                stmt,
                std::ptr::null_mut(),
                0,
                empty_proc.as_mut_ptr(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        assert_eq!(
            procedures_w(
                stmt,
                empty_proc.as_mut_ptr(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        assert_eq!(
            procedures_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(read_row(stmt), customers_row);
        assert_eq!(read_row(stmt), orders_row);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 8. A negative length other than SQL_NTS on each non-null pointer is
        // HY090, installs nothing, and sends no request.
        let frames_before_negative = get_procedures_frames();
        let mut bad = wide("x");
        assert_eq!(
            procedures_w(
                stmt,
                bad.as_mut_ptr(),
                -5,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY090"
        );
        assert_eq!(num_result_cols(stmt, &mut count), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY010"
        );
        assert_eq!(
            procedures_w(
                stmt,
                std::ptr::null_mut(),
                0,
                bad.as_mut_ptr(),
                -5,
                std::ptr::null_mut(),
                0,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY090"
        );
        assert_eq!(
            procedures_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                proc.as_mut_ptr(),
                -5,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY090"
        );
        assert_eq!(get_procedures_frames(), frames_before_negative);

        // 9. A null pointer ignores its length.
        assert_eq!(
            procedures_w(
                stmt,
                std::ptr::null_mut(),
                -5,
                std::ptr::null_mut(),
                -5,
                std::ptr::null_mut(),
                -5,
            ),
            SQL_SUCCESS
        );
        assert_eq!(read_row(stmt), customers_row);
        assert_eq!(read_row(stmt), orders_row);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 10. An open cursor is 24000 before the filter reads; the cursor is
        // untouched.
        let mut two_columns =
            b"select customer_id, name from customers order by customer_id\0".to_vec();
        assert_eq!(exec_direct(stmt, two_columns.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(
            procedures_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"24000"
        );
        assert_eq!(
            procedures_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                proc.as_mut_ptr(),
                -5,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"24000"
        );
        assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 2);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 11. A successful wide catalog call clears the prepared state.
        assert_eq!(prepare(stmt, two_columns.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(
            procedures_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        assert_eq!(execute(stmt), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY010"
        );

        // 12. One `get_procedures` frame for a successful call, none for a bad
        // length.
        let frames_before = get_procedures_frames();
        assert_eq!(
            procedures_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        let frames_after = get_procedures_frames();
        assert_eq!(frames_after, frames_before + 1);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        assert_eq!(
            procedures_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                proc.as_mut_ptr(),
                -5,
            ),
            SQL_ERROR
        );
        assert_eq!(get_procedures_frames(), frames_after);

        // 13. A `procedures-fail` rejection keeps the sidecar's SQLSTATE. The
        // mock reads its mode at spawn, so this needs a fresh environment.
        env_guard.set("MOCK_SIDECAR_MODE", "procedures-fail");
        env_guard.set("MOCK_SIDECAR_SQLSTATE", "HYT00");
        let mut env2: SqlHandle = std::ptr::null_mut();
        let mut dbc2: SqlHandle = std::ptr::null_mut();
        let mut stmt2: SqlHandle = std::ptr::null_mut();
        assert_eq!(
            alloc(SQL_HANDLE_ENV, std::ptr::null_mut(), &mut env2),
            SQL_SUCCESS
        );
        assert_eq!(
            set_env_attr(env2, SQL_ATTR_ODBC_VERSION, 3usize as *mut c_void, 0),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_DBC, env2, &mut dbc2), SQL_SUCCESS);
        let mut input2 = b"DSN=mock;\0".to_vec();
        let mut output2 = [0u8; 128];
        let mut output_length2: i16 = 0;
        assert_eq!(
            driver_connect(
                dbc2,
                std::ptr::null_mut(),
                input2.as_mut_ptr(),
                -3,
                output2.as_mut_ptr(),
                output2.len() as i16,
                &mut output_length2,
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc2, &mut stmt2), SQL_SUCCESS);
        assert_eq!(
            procedures_w(
                stmt2,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt2),
            *b"HYT00"
        );
        assert_eq!(free(SQL_HANDLE_STMT, stmt2), SQL_SUCCESS);
        assert_eq!(disconnect(dbc2), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_DBC, dbc2), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env2), SQL_SUCCESS);
        env_guard.remove("MOCK_SIDECAR_MODE");
        env_guard.remove("MOCK_SIDECAR_SQLSTATE");

        // 14. A dead sidecar is 08S01 and is shut down.
        env_guard.set("MOCK_SIDECAR_MODE", "die-after-connect");
        let mut env3: SqlHandle = std::ptr::null_mut();
        let mut dbc3: SqlHandle = std::ptr::null_mut();
        let mut stmt3: SqlHandle = std::ptr::null_mut();
        assert_eq!(
            alloc(SQL_HANDLE_ENV, std::ptr::null_mut(), &mut env3),
            SQL_SUCCESS
        );
        assert_eq!(
            set_env_attr(env3, SQL_ATTR_ODBC_VERSION, 3usize as *mut c_void, 0),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_DBC, env3, &mut dbc3), SQL_SUCCESS);
        let mut input3 = b"DSN=mock;\0".to_vec();
        let mut output3 = [0u8; 128];
        let mut output_length3: i16 = 0;
        assert_eq!(
            driver_connect(
                dbc3,
                std::ptr::null_mut(),
                input3.as_mut_ptr(),
                -3,
                output3.as_mut_ptr(),
                output3.len() as i16,
                &mut output_length3,
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc3, &mut stmt3), SQL_SUCCESS);
        assert_eq!(
            procedures_w(
                stmt3,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt3),
            *b"08S01"
        );
        assert_eq!(free(SQL_HANDLE_STMT, stmt3), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_DBC, dbc3), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env3), SQL_SUCCESS);
        env_guard.remove("MOCK_SIDECAR_MODE");

        // 15. `SQL_API_SQLPROCEDURES` (67) is shared by the ANSI and wide
        // symbols.
        let mut supported: u16 = 0;
        assert_eq!(get_functions(dbc, 67, &mut supported), SQL_SUCCESS);
        assert_eq!(supported, SQL_TRUE);

        // 16. Invalid handles are SQL_INVALID_HANDLE with no diagnostic.
        assert_eq!(
            procedures_w(
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_INVALID_HANDLE
        );
        assert_eq!(
            procedures_w(
                dbc,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_INVALID_HANDLE
        );
        let mut dropped: SqlHandle = std::ptr::null_mut();
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut dropped), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_STMT, dropped), SQL_SUCCESS);
        assert_eq!(
            procedures_w(
                dropped,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_INVALID_HANDLE
        );
        assert_eq!(disconnect(dbc), SQL_SUCCESS);
        assert_eq!(
            procedures_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_INVALID_HANDLE
        );

        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }

    env_guard.remove("MOCK_SIDECAR_REPORT");
    env_guard.remove("MOCK_SIDECAR_MODE");
    env_guard.remove("MOCK_SIDECAR_SQLSTATE");
    env_guard.remove("FLEX_ODBC_CONFIG");
}

/// `SQLStatisticsW` through the real DLL: UTF-16LE literal filters,
/// `SQLWCHAR`-counted name lengths, ANSI parity, the thirteen-column catalog,
/// the required `TableName`, the open-cursor gate, prepared-state clearing, and
/// the inherited sidecar mappings.
#[test]
fn statistics_w_through_the_dll() {
    let mock = mock_sidecar_path();
    assert!(
        mock.is_file(),
        "mock sidecar is not built at {}; run `cargo build -p flex-odbc-test-harness`",
        mock.display()
    );

    let temp = tempfile::tempdir().expect("tempdir");
    let config = temp.path().join("driver.properties");
    std::fs::write(
        &config,
        format!(
            "implementation.cmd=\"{}\"\nprotocol.type=protobuf\nipc.mode=pipe\n",
            mock.display()
        ),
    )
    .expect("write driver.properties");
    let report = temp.path().join("report.log");

    // SAFETY: the config-using tests are serialized by CONFIG_ENV_LOCK.
    let _env_lock = CONFIG_ENV_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let env_guard = EnvGuard::new();
    env_guard.set("FLEX_ODBC_CONFIG", &config);
    env_guard.set("MOCK_SIDECAR_REPORT", &report);

    let library = library();

    // SAFETY: symbols resolved with the signatures the driver exports.
    let alloc: Symbol<'_, AllocHandleFn> =
        unsafe { library.get(b"SQLAllocHandle\0") }.expect("SQLAllocHandle");
    let free: Symbol<'_, FreeHandleFn> =
        unsafe { library.get(b"SQLFreeHandle\0") }.expect("SQLFreeHandle");
    let set_env_attr: Symbol<'_, SetEnvAttrFn> =
        unsafe { library.get(b"SQLSetEnvAttr\0") }.expect("SQLSetEnvAttr");
    let get_diag_rec: Symbol<'_, GetDiagRecFn> =
        unsafe { library.get(b"SQLGetDiagRec\0") }.expect("SQLGetDiagRec");
    let driver_connect: Symbol<'_, DriverConnectFn> =
        unsafe { library.get(b"SQLDriverConnect\0") }.expect("SQLDriverConnect");
    let disconnect: Symbol<'_, DisconnectFn> =
        unsafe { library.get(b"SQLDisconnect\0") }.expect("SQLDisconnect");
    let statistics: Symbol<'_, StatisticsFn> =
        unsafe { library.get(b"SQLStatistics\0") }.expect("SQLStatistics");
    let statistics_w: Symbol<'_, StatisticsWFn> =
        unsafe { library.get(b"SQLStatisticsW\0") }.expect("SQLStatisticsW");
    let num_result_cols: Symbol<'_, NumResultColsFn> =
        unsafe { library.get(b"SQLNumResultCols\0") }.expect("SQLNumResultCols");
    let describe_col: Symbol<'_, DescribeColFn> =
        unsafe { library.get(b"SQLDescribeCol\0") }.expect("SQLDescribeCol");
    let fetch: Symbol<'_, FetchFn> = unsafe { library.get(b"SQLFetch\0") }.expect("SQLFetch");
    let get_data: Symbol<'_, GetDataFn> =
        unsafe { library.get(b"SQLGetData\0") }.expect("SQLGetData");
    let close_cursor: Symbol<'_, CloseCursorFn> =
        unsafe { library.get(b"SQLCloseCursor\0") }.expect("SQLCloseCursor");
    let row_count: Symbol<'_, RowCountFn> =
        unsafe { library.get(b"SQLRowCount\0") }.expect("SQLRowCount");
    let exec_direct: Symbol<'_, ExecDirectFn> =
        unsafe { library.get(b"SQLExecDirect\0") }.expect("SQLExecDirect");
    let prepare: Symbol<'_, PrepareFn> =
        unsafe { library.get(b"SQLPrepare\0") }.expect("SQLPrepare");
    let execute: Symbol<'_, ExecuteFn> =
        unsafe { library.get(b"SQLExecute\0") }.expect("SQLExecute");
    let get_functions: Symbol<'_, GetFunctionsFn> =
        unsafe { library.get(b"SQLGetFunctions\0") }.expect("SQLGetFunctions");

    // The mock reports one generic line per `get_statistics` frame.
    let get_statistics_frames = || -> usize {
        std::fs::read_to_string(&report)
            .unwrap_or_default()
            .lines()
            .filter(|line| *line == "request get_statistics")
            .count()
    };

    let mut env: SqlHandle = std::ptr::null_mut();
    let mut dbc: SqlHandle = std::ptr::null_mut();
    let mut stmt: SqlHandle = std::ptr::null_mut();
    let mut count: i16 = -1;
    let mut rows: isize = 0;
    let mut name = [0u8; 64];
    let mut name_length: i16 = 0;
    let mut data_type: i16 = 0;
    let mut column_size: usize = 0;
    let mut decimal_digits: i16 = 0;
    let mut nullable: i16 = 0;

    // SAFETY: the driver owns whatever it allocates and we free it below.
    unsafe {
        assert_eq!(
            alloc(SQL_HANDLE_ENV, std::ptr::null_mut(), &mut env),
            SQL_SUCCESS
        );
        assert_eq!(
            set_env_attr(env, SQL_ATTR_ODBC_VERSION, 3usize as *mut c_void, 0),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_DBC, env, &mut dbc), SQL_SUCCESS);

        let mut input = b"DSN=mock;\0".to_vec();
        let mut output = [0u8; 128];
        let mut output_length: i16 = 0;
        assert_eq!(
            driver_connect(
                dbc,
                std::ptr::null_mut(),
                input.as_mut_ptr(),
                -3,
                output.as_mut_ptr(),
                output.len() as i16,
                &mut output_length,
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut stmt), SQL_SUCCESS);

        // Reads one text column with ANSI SQLGetData; a NULL cell is `None`.
        let read_text = |statement: SqlHandle, column: u16| -> Option<String> {
            let mut buffer = [0u8; 64];
            let mut indicator: isize = 0;
            assert_eq!(
                get_data(
                    statement,
                    column,
                    SQL_C_CHAR,
                    buffer.as_mut_ptr() as *mut c_void,
                    buffer.len() as isize,
                    &mut indicator,
                ),
                SQL_SUCCESS
            );
            if indicator == SQL_NULL_DATA {
                return None;
            }
            let length = usize::try_from(indicator).expect("text length");
            Some(String::from_utf8(buffer[..length].to_vec()).expect("utf8"))
        };
        // Reads one numeric column as `SQL_C_SLONG`; a NULL cell is `None`.
        let read_number = |statement: SqlHandle, column: u16| -> Option<String> {
            let mut buffer = [0u8; 4];
            let mut indicator: isize = 0;
            assert_eq!(
                get_data(
                    statement,
                    column,
                    SQL_C_SLONG,
                    buffer.as_mut_ptr() as *mut c_void,
                    0,
                    &mut indicator,
                ),
                SQL_SUCCESS
            );
            if indicator == SQL_NULL_DATA {
                return None;
            }
            assert_eq!(indicator, 4);
            Some(i32::from_ne_bytes(buffer).to_string())
        };
        // Fetches one row as the thirteen reference columns.
        let read_row = |statement: SqlHandle| -> [Option<String>; 13] {
            assert_eq!(fetch(statement), SQL_SUCCESS);
            [
                read_text(statement, 1),
                read_text(statement, 2),
                read_text(statement, 3),
                read_number(statement, 4),
                read_text(statement, 5),
                read_text(statement, 6),
                read_number(statement, 7),
                read_number(statement, 8),
                read_text(statement, 9),
                read_text(statement, 10),
                read_number(statement, 11),
                read_number(statement, 12),
                read_text(statement, 13),
            ]
        };
        let expected = |values: [Option<&str>; 13]| -> [Option<String>; 13] {
            values.map(|value| value.map(|text| text.to_owned()))
        };

        let customers_table_stat = expected([
            None,
            None,
            Some("customers"),
            None,
            None,
            None,
            Some("0"),
            None,
            None,
            None,
            Some("6"),
            Some("1"),
            None,
        ]);
        let customers_index = expected([
            None,
            None,
            Some("customers"),
            Some("0"),
            None,
            Some("PK_customers"),
            Some("1"),
            Some("1"),
            Some("customer_id"),
            Some("A"),
            Some("6"),
            Some("1"),
            None,
        ]);

        // 1. `customers`: the thirteen reference columns and the two rows.
        let mut customers = wide("customers");
        assert_eq!(
            statistics_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
                SQL_INDEX_ALL,
                SQL_QUICK,
            ),
            SQL_SUCCESS
        );
        assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 13);
        let expected_names = [
            "TABLE_CAT",
            "TABLE_SCHEM",
            "TABLE_NAME",
            "NON_UNIQUE",
            "INDEX_QUALIFIER",
            "INDEX_NAME",
            "TYPE",
            "ORDINAL_POSITION",
            "COLUMN_NAME",
            "ASC_OR_DESC",
            "CARDINALITY",
            "PAGES",
            "FILTER_CONDITION",
        ];
        for (index, expected_name) in expected_names.iter().enumerate() {
            let column = (index + 1) as u16;
            assert_eq!(
                describe_col(
                    stmt,
                    column,
                    name.as_mut_ptr(),
                    name.len() as i16,
                    &mut name_length,
                    &mut data_type,
                    &mut column_size,
                    &mut decimal_digits,
                    &mut nullable,
                ),
                SQL_SUCCESS
            );
            assert_eq!(&name[..expected_name.len()], expected_name.as_bytes());
        }
        assert_eq!(row_count(stmt, &mut rows), SQL_SUCCESS);
        assert_eq!(rows, -1);
        assert_eq!(read_row(stmt), customers_table_stat);
        assert_eq!(read_row(stmt), customers_index);
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(row_count(stmt, &mut rows), SQL_SUCCESS);
        assert_eq!(rows, -1);
        let mut state = [0u8; 6];
        let mut native_error: i32 = 0;
        let mut message = [0u8; 64];
        let mut message_length: i16 = 0;
        assert_eq!(
            get_diag_rec(
                SQL_HANDLE_STMT,
                stmt,
                1,
                state.as_mut_ptr(),
                &mut native_error,
                message.as_mut_ptr(),
                message.len() as i16,
                &mut message_length,
            ),
            SQL_NO_DATA
        );
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 2. ANSI parity: the same thirteen columns and the same two rows.
        let mut customers_ansi = b"customers\0".to_vec();
        assert_eq!(
            statistics(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers_ansi.as_mut_ptr(),
                -3,
                SQL_INDEX_ALL,
                SQL_QUICK,
            ),
            SQL_SUCCESS
        );
        assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 13);
        assert_eq!(read_row(stmt), customers_table_stat);
        assert_eq!(read_row(stmt), customers_index);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 3. `orders` returns its table statistic and index.
        let mut orders = wide("orders");
        assert_eq!(
            statistics_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                orders.as_mut_ptr(),
                -3,
                SQL_INDEX_ALL,
                SQL_QUICK,
            ),
            SQL_SUCCESS
        );
        let orders_table_stat = read_row(stmt);
        assert_eq!(orders_table_stat[10].as_deref(), Some("7"));
        assert_eq!(orders_table_stat[11].as_deref(), Some("1"));
        let orders_index = read_row(stmt);
        assert_eq!(orders_index[5].as_deref(), Some("PK_orders"));
        assert_eq!(orders_index[8].as_deref(), Some("order_id"));
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(row_count(stmt, &mut rows), SQL_SUCCESS);
        assert_eq!(rows, -1);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 4. `SQL_INDEX_UNIQUE` keeps the table statistic and the unique index.
        assert_eq!(
            statistics_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
                SQL_INDEX_UNIQUE,
                SQL_QUICK,
            ),
            SQL_SUCCESS
        );
        assert_eq!(read_row(stmt), customers_table_stat);
        assert_eq!(read_row(stmt)[3].as_deref(), Some("0"));
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 5. `SQL_ENSURE` returns the same two rows with CARDINALITY and PAGES.
        assert_eq!(
            statistics_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
                SQL_INDEX_ALL,
                SQL_ENSURE,
            ),
            SQL_SUCCESS
        );
        let ensured = read_row(stmt);
        assert_eq!(ensured[10].as_deref(), Some("6"));
        assert_eq!(ensured[11].as_deref(), Some("1"));
        assert_eq!(read_row(stmt), customers_index);
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 6. `NameLength3` counts `SQLWCHAR` units: 9 selects `customers`. A
        // byte reading would consume four units (`cust`) and return no rows.
        assert_eq!(
            statistics_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                9,
                SQL_INDEX_ALL,
                SQL_QUICK,
            ),
            SQL_SUCCESS
        );
        assert_eq!(read_row(stmt), customers_table_stat);
        assert_eq!(read_row(stmt), customers_index);
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 7. All three names are literals, not search patterns.
        let mut percent = wide("c%");
        assert_eq!(
            statistics_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                percent.as_mut_ptr(),
                -3,
                SQL_INDEX_ALL,
                SQL_QUICK,
            ),
            SQL_SUCCESS
        );
        assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 13);
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(row_count(stmt, &mut rows), SQL_SUCCESS);
        assert_eq!(rows, 0);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        let mut underscore = wide("order_");
        assert_eq!(
            statistics_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                underscore.as_mut_ptr(),
                -3,
                SQL_INDEX_ALL,
                SQL_QUICK,
            ),
            SQL_SUCCESS
        );
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 8. No match is a successful, empty thirteen-column result set.
        let mut missing = wide("no_such_table_xyz");
        assert_eq!(
            statistics_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                missing.as_mut_ptr(),
                -3,
                SQL_INDEX_ALL,
                SQL_QUICK,
            ),
            SQL_SUCCESS
        );
        assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 13);
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(row_count(stmt, &mut rows), SQL_SUCCESS);
        assert_eq!(rows, 0);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 9. An empty string is a literal empty name; null TableName is HY009;
        // a null catalog/schema is unconstrained.
        let mut empty = wide("");
        assert_eq!(
            statistics_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                empty.as_mut_ptr(),
                0,
                SQL_INDEX_ALL,
                SQL_QUICK,
            ),
            SQL_SUCCESS
        );
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        assert_eq!(
            statistics_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                empty.as_mut_ptr(),
                -3,
                SQL_INDEX_ALL,
                SQL_QUICK,
            ),
            SQL_SUCCESS
        );
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        assert_eq!(
            statistics_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                SQL_INDEX_ALL,
                SQL_QUICK,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY009"
        );

        assert_eq!(
            statistics_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
                SQL_INDEX_ALL,
                SQL_QUICK,
            ),
            SQL_SUCCESS
        );
        assert_eq!(read_row(stmt), customers_table_stat);
        assert_eq!(read_row(stmt), customers_index);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 10. Catalog/schema filters are forwarded and match nothing in the
        // sample; null is unconstrained.
        let mut catalog_filter = wide("flex_odbc_test");
        assert_eq!(
            statistics_w(
                stmt,
                catalog_filter.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
                SQL_INDEX_ALL,
                SQL_QUICK,
            ),
            SQL_SUCCESS
        );
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        let mut schema_filter = wide("dbo");
        assert_eq!(
            statistics_w(
                stmt,
                std::ptr::null_mut(),
                0,
                schema_filter.as_mut_ptr(),
                -3,
                customers.as_mut_ptr(),
                -3,
                SQL_INDEX_ALL,
                SQL_QUICK,
            ),
            SQL_SUCCESS
        );
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        assert_eq!(
            statistics_w(
                stmt,
                empty.as_mut_ptr(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
                SQL_INDEX_ALL,
                SQL_QUICK,
            ),
            SQL_SUCCESS
        );
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        assert_eq!(
            statistics_w(
                stmt,
                std::ptr::null_mut(),
                0,
                empty.as_mut_ptr(),
                0,
                customers.as_mut_ptr(),
                -3,
                SQL_INDEX_ALL,
                SQL_QUICK,
            ),
            SQL_SUCCESS
        );
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 11. Required `TableName`: the null check precedes its length read but
        // follows the catalog read; no request is sent.
        let frames_before_required = get_statistics_frames();
        assert_eq!(
            statistics_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                SQL_INDEX_ALL,
                SQL_QUICK,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY009"
        );
        assert_eq!(
            statistics_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                -5,
                SQL_INDEX_ALL,
                SQL_QUICK,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY009"
        );

        let mut bad = wide("x");
        assert_eq!(
            statistics_w(
                stmt,
                bad.as_mut_ptr(),
                -5,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                SQL_INDEX_ALL,
                SQL_QUICK,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY090"
        );
        assert_eq!(num_result_cols(stmt, &mut count), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY010"
        );
        assert_eq!(get_statistics_frames(), frames_before_required);

        // 12. A negative length other than SQL_NTS on a non-null pointer is
        // HY090, installs nothing, and sends no request.
        let frames_before_negative = get_statistics_frames();
        assert_eq!(
            statistics_w(
                stmt,
                bad.as_mut_ptr(),
                -5,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
                SQL_INDEX_ALL,
                SQL_QUICK,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY090"
        );
        assert_eq!(num_result_cols(stmt, &mut count), SQL_ERROR);

        assert_eq!(
            statistics_w(
                stmt,
                std::ptr::null_mut(),
                0,
                bad.as_mut_ptr(),
                -5,
                customers.as_mut_ptr(),
                -3,
                SQL_INDEX_ALL,
                SQL_QUICK,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY090"
        );
        assert_eq!(num_result_cols(stmt, &mut count), SQL_ERROR);

        assert_eq!(
            statistics_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -5,
                SQL_INDEX_ALL,
                SQL_QUICK,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY090"
        );
        assert_eq!(num_result_cols(stmt, &mut count), SQL_ERROR);
        assert_eq!(get_statistics_frames(), frames_before_negative);

        // 13. A null catalog/schema pointer ignores its length.
        assert_eq!(
            statistics_w(
                stmt,
                std::ptr::null_mut(),
                -5,
                std::ptr::null_mut(),
                -5,
                customers.as_mut_ptr(),
                -3,
                SQL_INDEX_ALL,
                SQL_QUICK,
            ),
            SQL_SUCCESS
        );
        assert_eq!(read_row(stmt), customers_table_stat);
        assert_eq!(read_row(stmt), customers_index);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 14. An open cursor is 24000 before the filter reads and the
        // required-table check; the cursor is untouched.
        let mut two_columns =
            b"select customer_id, name from customers order by customer_id\0".to_vec();
        assert_eq!(exec_direct(stmt, two_columns.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(
            statistics_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                SQL_INDEX_ALL,
                SQL_QUICK,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"24000"
        );
        assert_eq!(
            statistics_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -5,
                SQL_INDEX_ALL,
                SQL_QUICK,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"24000"
        );
        assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 2);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 15. A successful wide catalog call clears the prepared state.
        assert_eq!(prepare(stmt, two_columns.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(
            statistics_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
                SQL_INDEX_ALL,
                SQL_QUICK,
            ),
            SQL_SUCCESS
        );
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        assert_eq!(execute(stmt), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY010"
        );

        // 16. One `get_statistics` frame for a successful call, none for a bad
        // length or a null table.
        let frames_before = get_statistics_frames();
        assert_eq!(
            statistics_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
                SQL_INDEX_ALL,
                SQL_QUICK,
            ),
            SQL_SUCCESS
        );
        let frames_after = get_statistics_frames();
        assert_eq!(frames_after, frames_before + 1);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        assert_eq!(
            statistics_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -5,
                SQL_INDEX_ALL,
                SQL_QUICK,
            ),
            SQL_ERROR
        );
        assert_eq!(get_statistics_frames(), frames_after);

        assert_eq!(
            statistics_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                SQL_INDEX_ALL,
                SQL_QUICK,
            ),
            SQL_ERROR
        );
        assert_eq!(get_statistics_frames(), frames_after);

        // 17. A `statistics-fail` rejection keeps the sidecar's SQLSTATE. The
        // mock reads its mode at spawn, so this needs a fresh environment.
        env_guard.set("MOCK_SIDECAR_MODE", "statistics-fail");
        env_guard.set("MOCK_SIDECAR_SQLSTATE", "HYT00");
        let mut env2: SqlHandle = std::ptr::null_mut();
        let mut dbc2: SqlHandle = std::ptr::null_mut();
        let mut stmt2: SqlHandle = std::ptr::null_mut();
        assert_eq!(
            alloc(SQL_HANDLE_ENV, std::ptr::null_mut(), &mut env2),
            SQL_SUCCESS
        );
        assert_eq!(
            set_env_attr(env2, SQL_ATTR_ODBC_VERSION, 3usize as *mut c_void, 0),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_DBC, env2, &mut dbc2), SQL_SUCCESS);
        let mut input2 = b"DSN=mock;\0".to_vec();
        let mut output2 = [0u8; 128];
        let mut output_length2: i16 = 0;
        assert_eq!(
            driver_connect(
                dbc2,
                std::ptr::null_mut(),
                input2.as_mut_ptr(),
                -3,
                output2.as_mut_ptr(),
                output2.len() as i16,
                &mut output_length2,
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc2, &mut stmt2), SQL_SUCCESS);
        assert_eq!(
            statistics_w(
                stmt2,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
                SQL_INDEX_ALL,
                SQL_QUICK,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt2),
            *b"HYT00"
        );
        assert_eq!(free(SQL_HANDLE_STMT, stmt2), SQL_SUCCESS);
        assert_eq!(disconnect(dbc2), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_DBC, dbc2), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env2), SQL_SUCCESS);
        env_guard.remove("MOCK_SIDECAR_MODE");
        env_guard.remove("MOCK_SIDECAR_SQLSTATE");

        // 18. A dead sidecar is 08S01 and is shut down.
        env_guard.set("MOCK_SIDECAR_MODE", "die-after-connect");
        let mut env3: SqlHandle = std::ptr::null_mut();
        let mut dbc3: SqlHandle = std::ptr::null_mut();
        let mut stmt3: SqlHandle = std::ptr::null_mut();
        assert_eq!(
            alloc(SQL_HANDLE_ENV, std::ptr::null_mut(), &mut env3),
            SQL_SUCCESS
        );
        assert_eq!(
            set_env_attr(env3, SQL_ATTR_ODBC_VERSION, 3usize as *mut c_void, 0),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_DBC, env3, &mut dbc3), SQL_SUCCESS);
        let mut input3 = b"DSN=mock;\0".to_vec();
        let mut output3 = [0u8; 128];
        let mut output_length3: i16 = 0;
        assert_eq!(
            driver_connect(
                dbc3,
                std::ptr::null_mut(),
                input3.as_mut_ptr(),
                -3,
                output3.as_mut_ptr(),
                output3.len() as i16,
                &mut output_length3,
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc3, &mut stmt3), SQL_SUCCESS);
        assert_eq!(
            statistics_w(
                stmt3,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
                SQL_INDEX_ALL,
                SQL_QUICK,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt3),
            *b"08S01"
        );
        assert_eq!(free(SQL_HANDLE_STMT, stmt3), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_DBC, dbc3), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env3), SQL_SUCCESS);
        env_guard.remove("MOCK_SIDECAR_MODE");

        // 19. `SQL_API_SQLSTATISTICS` (53) is shared by the ANSI and wide
        // symbols.
        let mut supported: u16 = 0;
        assert_eq!(get_functions(dbc, 53, &mut supported), SQL_SUCCESS);
        assert_eq!(supported, SQL_TRUE);

        // 20. Invalid handles are SQL_INVALID_HANDLE with no diagnostic.
        assert_eq!(
            statistics_w(
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
                SQL_INDEX_ALL,
                SQL_QUICK,
            ),
            SQL_INVALID_HANDLE
        );
        assert_eq!(
            statistics_w(
                dbc,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
                SQL_INDEX_ALL,
                SQL_QUICK,
            ),
            SQL_INVALID_HANDLE
        );
        let mut dropped: SqlHandle = std::ptr::null_mut();
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut dropped), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_STMT, dropped), SQL_SUCCESS);
        assert_eq!(
            statistics_w(
                dropped,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
                SQL_INDEX_ALL,
                SQL_QUICK,
            ),
            SQL_INVALID_HANDLE
        );
        assert_eq!(disconnect(dbc), SQL_SUCCESS);
        assert_eq!(
            statistics_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
                SQL_INDEX_ALL,
                SQL_QUICK,
            ),
            SQL_INVALID_HANDLE
        );

        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }

    env_guard.remove("MOCK_SIDECAR_REPORT");
    env_guard.remove("MOCK_SIDECAR_MODE");
    env_guard.remove("MOCK_SIDECAR_SQLSTATE");
    env_guard.remove("FLEX_ODBC_CONFIG");
}

/// `SQLPrimaryKeysW` through the real DLL: UTF-16LE literal filters,
/// `SQLWCHAR`-counted name lengths, ANSI parity, the six-column catalog, the
/// required `TableName`, the open-cursor gate, prepared-state clearing, and
/// the inherited sidecar mappings.
#[test]
fn primary_keys_w_through_the_dll() {
    let mock = mock_sidecar_path();
    assert!(
        mock.is_file(),
        "mock sidecar is not built at {}; run `cargo build -p flex-odbc-test-harness`",
        mock.display()
    );

    let temp = tempfile::tempdir().expect("tempdir");
    let config = temp.path().join("driver.properties");
    std::fs::write(
        &config,
        format!(
            "implementation.cmd=\"{}\"\nprotocol.type=protobuf\nipc.mode=pipe\n",
            mock.display()
        ),
    )
    .expect("write driver.properties");
    let report = temp.path().join("report.log");

    // SAFETY: the config-using tests are serialized by CONFIG_ENV_LOCK.
    let _env_lock = CONFIG_ENV_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let env_guard = EnvGuard::new();
    env_guard.set("FLEX_ODBC_CONFIG", &config);
    env_guard.set("MOCK_SIDECAR_REPORT", &report);

    let library = library();

    // SAFETY: symbols resolved with the signatures the driver exports.
    let alloc: Symbol<'_, AllocHandleFn> =
        unsafe { library.get(b"SQLAllocHandle\0") }.expect("SQLAllocHandle");
    let free: Symbol<'_, FreeHandleFn> =
        unsafe { library.get(b"SQLFreeHandle\0") }.expect("SQLFreeHandle");
    let set_env_attr: Symbol<'_, SetEnvAttrFn> =
        unsafe { library.get(b"SQLSetEnvAttr\0") }.expect("SQLSetEnvAttr");
    let get_diag_rec: Symbol<'_, GetDiagRecFn> =
        unsafe { library.get(b"SQLGetDiagRec\0") }.expect("SQLGetDiagRec");
    let driver_connect: Symbol<'_, DriverConnectFn> =
        unsafe { library.get(b"SQLDriverConnect\0") }.expect("SQLDriverConnect");
    let disconnect: Symbol<'_, DisconnectFn> =
        unsafe { library.get(b"SQLDisconnect\0") }.expect("SQLDisconnect");
    let primary_keys: Symbol<'_, PrimaryKeysFn> =
        unsafe { library.get(b"SQLPrimaryKeys\0") }.expect("SQLPrimaryKeys");
    let primary_keys_w: Symbol<'_, PrimaryKeysWFn> =
        unsafe { library.get(b"SQLPrimaryKeysW\0") }.expect("SQLPrimaryKeysW");
    let num_result_cols: Symbol<'_, NumResultColsFn> =
        unsafe { library.get(b"SQLNumResultCols\0") }.expect("SQLNumResultCols");
    let describe_col: Symbol<'_, DescribeColFn> =
        unsafe { library.get(b"SQLDescribeCol\0") }.expect("SQLDescribeCol");
    let fetch: Symbol<'_, FetchFn> = unsafe { library.get(b"SQLFetch\0") }.expect("SQLFetch");
    let get_data: Symbol<'_, GetDataFn> =
        unsafe { library.get(b"SQLGetData\0") }.expect("SQLGetData");
    let close_cursor: Symbol<'_, CloseCursorFn> =
        unsafe { library.get(b"SQLCloseCursor\0") }.expect("SQLCloseCursor");
    let row_count: Symbol<'_, RowCountFn> =
        unsafe { library.get(b"SQLRowCount\0") }.expect("SQLRowCount");
    let exec_direct: Symbol<'_, ExecDirectFn> =
        unsafe { library.get(b"SQLExecDirect\0") }.expect("SQLExecDirect");
    let prepare: Symbol<'_, PrepareFn> =
        unsafe { library.get(b"SQLPrepare\0") }.expect("SQLPrepare");
    let execute: Symbol<'_, ExecuteFn> =
        unsafe { library.get(b"SQLExecute\0") }.expect("SQLExecute");
    let get_functions: Symbol<'_, GetFunctionsFn> =
        unsafe { library.get(b"SQLGetFunctions\0") }.expect("SQLGetFunctions");

    // The mock reports one generic line per `get_primary_keys` frame.
    let get_primary_keys_frames = || -> usize {
        std::fs::read_to_string(&report)
            .unwrap_or_default()
            .lines()
            .filter(|line| *line == "request get_primary_keys")
            .count()
    };

    let mut env: SqlHandle = std::ptr::null_mut();
    let mut dbc: SqlHandle = std::ptr::null_mut();
    let mut stmt: SqlHandle = std::ptr::null_mut();
    let mut count: i16 = -1;
    let mut rows: isize = 0;
    let mut name = [0u8; 64];
    let mut name_length: i16 = 0;
    let mut data_type: i16 = 0;
    let mut column_size: usize = 0;
    let mut decimal_digits: i16 = 0;
    let mut nullable: i16 = 0;

    // SAFETY: the driver owns whatever it allocates and we free it below.
    unsafe {
        assert_eq!(
            alloc(SQL_HANDLE_ENV, std::ptr::null_mut(), &mut env),
            SQL_SUCCESS
        );
        assert_eq!(
            set_env_attr(env, SQL_ATTR_ODBC_VERSION, 3usize as *mut c_void, 0),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_DBC, env, &mut dbc), SQL_SUCCESS);

        let mut input = b"DSN=mock;\0".to_vec();
        let mut output = [0u8; 128];
        let mut output_length: i16 = 0;
        assert_eq!(
            driver_connect(
                dbc,
                std::ptr::null_mut(),
                input.as_mut_ptr(),
                -3,
                output.as_mut_ptr(),
                output.len() as i16,
                &mut output_length,
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut stmt), SQL_SUCCESS);

        // Reads one text column with ANSI SQLGetData.
        let read_text = |statement: SqlHandle, column: u16| -> String {
            let mut buffer = [0u8; 64];
            let mut indicator: isize = 0;
            assert_eq!(
                get_data(
                    statement,
                    column,
                    SQL_C_CHAR,
                    buffer.as_mut_ptr() as *mut c_void,
                    buffer.len() as isize,
                    &mut indicator,
                ),
                SQL_SUCCESS
            );
            let length = usize::try_from(indicator).expect("text length");
            String::from_utf8(buffer[..length].to_vec()).expect("utf8")
        };

        // Fetches one row and returns `(TABLE_NAME, COLUMN_NAME, KEY_SEQ,
        // PK_NAME)`, asserting the NULL catalog/schema sample columns.
        let read_key_row = |statement: SqlHandle| -> (String, String, i32, String) {
            assert_eq!(fetch(statement), SQL_SUCCESS);
            let mut indicator: isize = 0;
            let mut scratch = [0u8; 4];
            for column in [1_u16, 2_u16] {
                assert_eq!(
                    get_data(
                        statement,
                        column,
                        SQL_C_CHAR,
                        scratch.as_mut_ptr() as *mut c_void,
                        scratch.len() as isize,
                        &mut indicator,
                    ),
                    SQL_SUCCESS
                );
                assert_eq!(indicator, SQL_NULL_DATA);
            }
            let table = read_text(statement, 3);
            let column = read_text(statement, 4);
            assert_eq!(
                get_data(
                    statement,
                    5,
                    SQL_C_SLONG,
                    scratch.as_mut_ptr() as *mut c_void,
                    0,
                    &mut indicator,
                ),
                SQL_SUCCESS
            );
            assert_eq!(indicator, 4);
            let key_seq = i32::from_le_bytes(scratch);
            let pk_name = read_text(statement, 6);
            (table, column, key_seq, pk_name)
        };

        // 1. `customers`: the six reference columns and one key row.
        let mut customers = wide("customers");
        assert_eq!(
            primary_keys_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
            ),
            SQL_SUCCESS
        );
        assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 6);
        let expected_names = [
            "TABLE_CAT",
            "TABLE_SCHEM",
            "TABLE_NAME",
            "COLUMN_NAME",
            "KEY_SEQ",
            "PK_NAME",
        ];
        for (index, expected) in expected_names.iter().enumerate() {
            let column = (index + 1) as u16;
            assert_eq!(
                describe_col(
                    stmt,
                    column,
                    name.as_mut_ptr(),
                    name.len() as i16,
                    &mut name_length,
                    &mut data_type,
                    &mut column_size,
                    &mut decimal_digits,
                    &mut nullable,
                ),
                SQL_SUCCESS
            );
            assert_eq!(&name[..expected.len()], expected.as_bytes());
        }
        let customer_row = read_key_row(stmt);
        assert_eq!(
            customer_row,
            (
                "customers".to_owned(),
                "customer_id".to_owned(),
                1,
                "PK_customers".to_owned()
            )
        );
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(row_count(stmt, &mut rows), SQL_SUCCESS);
        assert_eq!(rows, -1);
        let mut state = [0u8; 6];
        let mut native_error: i32 = 0;
        let mut message = [0u8; 64];
        let mut message_length: i16 = 0;
        assert_eq!(
            get_diag_rec(
                SQL_HANDLE_STMT,
                stmt,
                1,
                state.as_mut_ptr(),
                &mut native_error,
                message.as_mut_ptr(),
                message.len() as i16,
                &mut message_length,
            ),
            SQL_NO_DATA
        );
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 2. ANSI parity: the same six columns and the same key row.
        let mut customers_ansi = b"customers\0".to_vec();
        assert_eq!(
            (primary_keys)(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers_ansi.as_mut_ptr(),
                -3,
            ),
            SQL_SUCCESS
        );
        assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 6);
        assert_eq!(read_key_row(stmt), customer_row);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 3. `orders` returns the second table's key.
        let mut orders = wide("orders");
        assert_eq!(
            primary_keys_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                orders.as_mut_ptr(),
                -3,
            ),
            SQL_SUCCESS
        );
        assert_eq!(
            read_key_row(stmt),
            (
                "orders".to_owned(),
                "order_id".to_owned(),
                1,
                "PK_orders".to_owned()
            )
        );
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(row_count(stmt, &mut rows), SQL_SUCCESS);
        assert_eq!(rows, -1);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 4. `NameLength3` counts `SQLWCHAR` units: 9 selects `customers`.
        assert_eq!(
            primary_keys_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                9,
            ),
            SQL_SUCCESS
        );
        assert_eq!(read_key_row(stmt).0, "customers");
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 5. `c%` and `customer_` are literal, not search patterns: successful
        // empty results.
        let mut wildcard = wide("c%");
        assert_eq!(
            primary_keys_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                wildcard.as_mut_ptr(),
                -3,
            ),
            SQL_SUCCESS
        );
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(row_count(stmt, &mut rows), SQL_SUCCESS);
        assert_eq!(rows, 0);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        let mut underscore = wide("customer_");
        assert_eq!(
            primary_keys_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                underscore.as_mut_ptr(),
                -3,
            ),
            SQL_SUCCESS
        );
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 6. No match is a successful, empty six-column result set.
        let mut missing = wide("no_such_table_xyz");
        assert_eq!(
            primary_keys_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                missing.as_mut_ptr(),
                -3,
            ),
            SQL_SUCCESS
        );
        assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 6);
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(row_count(stmt, &mut rows), SQL_SUCCESS);
        assert_eq!(rows, 0);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 7. An empty string is a literal empty name; null TableName is
        // HY009; a null catalog/schema is unconstrained.
        let mut empty = wide("");
        assert_eq!(
            primary_keys_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                empty.as_mut_ptr(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        assert_eq!(
            primary_keys_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                empty.as_mut_ptr(),
                -3,
            ),
            SQL_SUCCESS
        );
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        assert_eq!(
            primary_keys_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY009"
        );

        assert_eq!(
            primary_keys_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
            ),
            SQL_SUCCESS
        );
        assert_eq!(read_key_row(stmt), customer_row);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 8. Catalog/schema filters are forwarded and match nothing in the
        // sample; null is unconstrained.
        let mut catalog_filter = wide("flex_odbc_test");
        assert_eq!(
            primary_keys_w(
                stmt,
                catalog_filter.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
            ),
            SQL_SUCCESS
        );
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        let mut schema_filter = wide("dbo");
        assert_eq!(
            primary_keys_w(
                stmt,
                std::ptr::null_mut(),
                0,
                schema_filter.as_mut_ptr(),
                -3,
                customers.as_mut_ptr(),
                -3,
            ),
            SQL_SUCCESS
        );
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        assert_eq!(
            primary_keys_w(
                stmt,
                empty.as_mut_ptr(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
            ),
            SQL_SUCCESS
        );
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        assert_eq!(
            primary_keys_w(
                stmt,
                std::ptr::null_mut(),
                0,
                empty.as_mut_ptr(),
                0,
                customers.as_mut_ptr(),
                -3,
            ),
            SQL_SUCCESS
        );
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 9. Required `TableName`: the null check precedes its length read but
        // follows the catalog read; no request is sent.
        let frames_before_required = get_primary_keys_frames();
        assert_eq!(
            primary_keys_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY009"
        );
        assert_eq!(
            primary_keys_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                -5,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY009"
        );

        let mut bad = wide("x");
        assert_eq!(
            primary_keys_w(
                stmt,
                bad.as_mut_ptr(),
                -5,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY090"
        );
        assert_eq!(num_result_cols(stmt, &mut count), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY010"
        );
        assert_eq!(get_primary_keys_frames(), frames_before_required);

        // 10. A negative length other than SQL_NTS on a non-null pointer is
        // HY090, installs nothing, and sends no request.
        let frames_before_negative = get_primary_keys_frames();
        assert_eq!(
            primary_keys_w(
                stmt,
                bad.as_mut_ptr(),
                -5,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY090"
        );
        assert_eq!(num_result_cols(stmt, &mut count), SQL_ERROR);

        assert_eq!(
            primary_keys_w(
                stmt,
                std::ptr::null_mut(),
                0,
                bad.as_mut_ptr(),
                -5,
                customers.as_mut_ptr(),
                -3,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY090"
        );
        assert_eq!(num_result_cols(stmt, &mut count), SQL_ERROR);

        assert_eq!(
            primary_keys_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -5,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY090"
        );
        assert_eq!(num_result_cols(stmt, &mut count), SQL_ERROR);
        assert_eq!(get_primary_keys_frames(), frames_before_negative);

        // 11. A null catalog/schema pointer ignores its length.
        assert_eq!(
            primary_keys_w(
                stmt,
                std::ptr::null_mut(),
                -5,
                std::ptr::null_mut(),
                -5,
                customers.as_mut_ptr(),
                -3,
            ),
            SQL_SUCCESS
        );
        assert_eq!(read_key_row(stmt), customer_row);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 12. An open cursor is 24000 before the filter reads and the
        // required-table check; the cursor is untouched.
        let mut two_columns =
            b"select customer_id, name from customers order by customer_id\0".to_vec();
        assert_eq!(exec_direct(stmt, two_columns.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(
            primary_keys_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"24000"
        );
        assert_eq!(
            primary_keys_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -5,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"24000"
        );
        assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 2);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 13. A successful wide catalog call clears the prepared state.
        assert_eq!(prepare(stmt, two_columns.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(
            primary_keys_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
            ),
            SQL_SUCCESS
        );
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        assert_eq!(execute(stmt), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY010"
        );

        // 14. One `get_primary_keys` frame for a successful call, none for a
        // bad length or a null table.
        let frames_before = get_primary_keys_frames();
        assert_eq!(
            primary_keys_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
            ),
            SQL_SUCCESS
        );
        let frames_after = get_primary_keys_frames();
        assert_eq!(frames_after, frames_before + 1);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        assert_eq!(
            primary_keys_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -5,
            ),
            SQL_ERROR
        );
        assert_eq!(get_primary_keys_frames(), frames_after);

        assert_eq!(
            primary_keys_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_ERROR
        );
        assert_eq!(get_primary_keys_frames(), frames_after);

        // 15. A `primary-keys-fail` rejection keeps the sidecar's SQLSTATE.
        // The mock reads its mode at spawn, so this needs a fresh environment.
        env_guard.set("MOCK_SIDECAR_MODE", "primary-keys-fail");
        env_guard.set("MOCK_SIDECAR_SQLSTATE", "HYT00");
        let mut env2: SqlHandle = std::ptr::null_mut();
        let mut dbc2: SqlHandle = std::ptr::null_mut();
        let mut stmt2: SqlHandle = std::ptr::null_mut();
        assert_eq!(
            alloc(SQL_HANDLE_ENV, std::ptr::null_mut(), &mut env2),
            SQL_SUCCESS
        );
        assert_eq!(
            set_env_attr(env2, SQL_ATTR_ODBC_VERSION, 3usize as *mut c_void, 0),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_DBC, env2, &mut dbc2), SQL_SUCCESS);
        let mut input2 = b"DSN=mock;\0".to_vec();
        let mut output2 = [0u8; 128];
        let mut output_length2: i16 = 0;
        assert_eq!(
            driver_connect(
                dbc2,
                std::ptr::null_mut(),
                input2.as_mut_ptr(),
                -3,
                output2.as_mut_ptr(),
                output2.len() as i16,
                &mut output_length2,
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc2, &mut stmt2), SQL_SUCCESS);
        assert_eq!(
            primary_keys_w(
                stmt2,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt2),
            *b"HYT00"
        );
        assert_eq!(free(SQL_HANDLE_STMT, stmt2), SQL_SUCCESS);
        assert_eq!(disconnect(dbc2), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_DBC, dbc2), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env2), SQL_SUCCESS);
        env_guard.remove("MOCK_SIDECAR_MODE");
        env_guard.remove("MOCK_SIDECAR_SQLSTATE");

        // 16. A dead sidecar is 08S01 and is shut down.
        env_guard.set("MOCK_SIDECAR_MODE", "die-after-connect");
        let mut env3: SqlHandle = std::ptr::null_mut();
        let mut dbc3: SqlHandle = std::ptr::null_mut();
        let mut stmt3: SqlHandle = std::ptr::null_mut();
        assert_eq!(
            alloc(SQL_HANDLE_ENV, std::ptr::null_mut(), &mut env3),
            SQL_SUCCESS
        );
        assert_eq!(
            set_env_attr(env3, SQL_ATTR_ODBC_VERSION, 3usize as *mut c_void, 0),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_DBC, env3, &mut dbc3), SQL_SUCCESS);
        let mut input3 = b"DSN=mock;\0".to_vec();
        let mut output3 = [0u8; 128];
        let mut output_length3: i16 = 0;
        assert_eq!(
            driver_connect(
                dbc3,
                std::ptr::null_mut(),
                input3.as_mut_ptr(),
                -3,
                output3.as_mut_ptr(),
                output3.len() as i16,
                &mut output_length3,
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc3, &mut stmt3), SQL_SUCCESS);
        assert_eq!(
            primary_keys_w(
                stmt3,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt3),
            *b"08S01"
        );
        assert_eq!(free(SQL_HANDLE_STMT, stmt3), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_DBC, dbc3), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env3), SQL_SUCCESS);
        env_guard.remove("MOCK_SIDECAR_MODE");

        // 17. `SQL_API_SQLPRIMARYKEYS` (65) is shared by the ANSI and wide
        // symbols.
        let mut supported: u16 = 0;
        assert_eq!(get_functions(dbc, 65, &mut supported), SQL_SUCCESS);
        assert_eq!(supported, SQL_TRUE);

        // 18. Invalid handles are SQL_INVALID_HANDLE with no diagnostic.
        assert_eq!(
            primary_keys_w(
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
            ),
            SQL_INVALID_HANDLE
        );
        assert_eq!(
            primary_keys_w(
                dbc,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
            ),
            SQL_INVALID_HANDLE
        );
        let mut dropped: SqlHandle = std::ptr::null_mut();
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut dropped), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_STMT, dropped), SQL_SUCCESS);
        assert_eq!(
            primary_keys_w(
                dropped,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
            ),
            SQL_INVALID_HANDLE
        );
        assert_eq!(disconnect(dbc), SQL_SUCCESS);
        assert_eq!(
            primary_keys_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
            ),
            SQL_INVALID_HANDLE
        );

        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }

    env_guard.remove("MOCK_SIDECAR_REPORT");
    env_guard.remove("MOCK_SIDECAR_MODE");
    env_guard.remove("MOCK_SIDECAR_SQLSTATE");
    env_guard.remove("FLEX_ODBC_CONFIG");
}

/// `SQLForeignKeysW` mirrors the ANSI catalog function at the boundary: the six
/// name pointers are UTF-16LE and `NameLength1..6` count `SQLWCHAR` units.
#[test]
fn foreign_keys_w_through_the_dll() {
    let mock = mock_sidecar_path();
    assert!(
        mock.is_file(),
        "mock sidecar is not built at {}; run `cargo build -p flex-odbc-test-harness`",
        mock.display()
    );

    let temp = tempfile::tempdir().expect("tempdir");
    let config = temp.path().join("driver.properties");
    std::fs::write(
        &config,
        format!(
            "implementation.cmd=\"{}\"\nprotocol.type=protobuf\nipc.mode=pipe\n",
            mock.display()
        ),
    )
    .expect("write driver.properties");
    let report = temp.path().join("report.log");

    // SAFETY: the config-using tests are serialized by CONFIG_ENV_LOCK.
    let _env_lock = CONFIG_ENV_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let env_guard = EnvGuard::new();
    env_guard.set("FLEX_ODBC_CONFIG", &config);
    env_guard.set("MOCK_SIDECAR_REPORT", &report);

    let library = library();

    // SAFETY: symbols resolved with the signatures the driver exports.
    let alloc: Symbol<'_, AllocHandleFn> =
        unsafe { library.get(b"SQLAllocHandle\0") }.expect("SQLAllocHandle");
    let free: Symbol<'_, FreeHandleFn> =
        unsafe { library.get(b"SQLFreeHandle\0") }.expect("SQLFreeHandle");
    let set_env_attr: Symbol<'_, SetEnvAttrFn> =
        unsafe { library.get(b"SQLSetEnvAttr\0") }.expect("SQLSetEnvAttr");
    let get_diag_rec: Symbol<'_, GetDiagRecFn> =
        unsafe { library.get(b"SQLGetDiagRec\0") }.expect("SQLGetDiagRec");
    let driver_connect: Symbol<'_, DriverConnectFn> =
        unsafe { library.get(b"SQLDriverConnect\0") }.expect("SQLDriverConnect");
    let disconnect: Symbol<'_, DisconnectFn> =
        unsafe { library.get(b"SQLDisconnect\0") }.expect("SQLDisconnect");
    let foreign_keys: Symbol<'_, ForeignKeysFn> =
        unsafe { library.get(b"SQLForeignKeys\0") }.expect("SQLForeignKeys");
    let foreign_keys_w: Symbol<'_, ForeignKeysWFn> =
        unsafe { library.get(b"SQLForeignKeysW\0") }.expect("SQLForeignKeysW");
    let num_result_cols: Symbol<'_, NumResultColsFn> =
        unsafe { library.get(b"SQLNumResultCols\0") }.expect("SQLNumResultCols");
    let describe_col: Symbol<'_, DescribeColFn> =
        unsafe { library.get(b"SQLDescribeCol\0") }.expect("SQLDescribeCol");
    let fetch: Symbol<'_, FetchFn> = unsafe { library.get(b"SQLFetch\0") }.expect("SQLFetch");
    let get_data: Symbol<'_, GetDataFn> =
        unsafe { library.get(b"SQLGetData\0") }.expect("SQLGetData");
    let close_cursor: Symbol<'_, CloseCursorFn> =
        unsafe { library.get(b"SQLCloseCursor\0") }.expect("SQLCloseCursor");
    let row_count: Symbol<'_, RowCountFn> =
        unsafe { library.get(b"SQLRowCount\0") }.expect("SQLRowCount");
    let exec_direct: Symbol<'_, ExecDirectFn> =
        unsafe { library.get(b"SQLExecDirect\0") }.expect("SQLExecDirect");
    let prepare: Symbol<'_, PrepareFn> =
        unsafe { library.get(b"SQLPrepare\0") }.expect("SQLPrepare");
    let execute: Symbol<'_, ExecuteFn> =
        unsafe { library.get(b"SQLExecute\0") }.expect("SQLExecute");
    let get_functions: Symbol<'_, GetFunctionsFn> =
        unsafe { library.get(b"SQLGetFunctions\0") }.expect("SQLGetFunctions");

    // The mock reports one generic line per `get_foreign_keys` frame; it never
    // echoes the filter values.
    let get_foreign_keys_frames = || -> usize {
        std::fs::read_to_string(&report)
            .unwrap_or_default()
            .lines()
            .filter(|line| *line == "request get_foreign_keys")
            .count()
    };

    let mut env: SqlHandle = std::ptr::null_mut();
    let mut dbc: SqlHandle = std::ptr::null_mut();
    let mut stmt: SqlHandle = std::ptr::null_mut();
    let mut count: i16 = -1;
    let mut rows: isize = 0;
    let mut name = [0u8; 64];
    let mut name_length: i16 = 0;
    let mut data_type: i16 = 0;
    let mut column_size: usize = 0;
    let mut decimal_digits: i16 = 0;
    let mut nullable: i16 = 0;

    // SAFETY: the driver owns whatever it allocates and we free it below.
    unsafe {
        assert_eq!(
            alloc(SQL_HANDLE_ENV, std::ptr::null_mut(), &mut env),
            SQL_SUCCESS
        );
        assert_eq!(
            set_env_attr(env, SQL_ATTR_ODBC_VERSION, 3usize as *mut c_void, 0),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_DBC, env, &mut dbc), SQL_SUCCESS);

        let mut input = b"DSN=mock;\0".to_vec();
        let mut output = [0u8; 128];
        let mut output_length: i16 = 0;
        assert_eq!(
            driver_connect(
                dbc,
                std::ptr::null_mut(),
                input.as_mut_ptr(),
                -3,
                output.as_mut_ptr(),
                output.len() as i16,
                &mut output_length,
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut stmt), SQL_SUCCESS);

        // Fetches one row and reads the fourteen reference columns. Text
        // columns are ANSI `SQL_C_CHAR`, the four numeric columns are
        // `SQL_C_SLONG`, and the NULL catalog/schema cells must be NULL.
        let read_row = |statement: SqlHandle| -> [Option<String>; 14] {
            assert_eq!(fetch(statement), SQL_SUCCESS);
            let mut row: [Option<String>; 14] = std::array::from_fn(|_| None);
            let mut indicator: isize = 0;
            for column in 1..=14u16 {
                if [1u16, 2, 5, 6].contains(&column) {
                    let mut scratch = [0u8; 4];
                    assert_eq!(
                        get_data(
                            statement,
                            column,
                            SQL_C_CHAR,
                            scratch.as_mut_ptr() as *mut c_void,
                            scratch.len() as isize,
                            &mut indicator,
                        ),
                        SQL_SUCCESS
                    );
                    assert_eq!(indicator, SQL_NULL_DATA);
                } else if [9u16, 10, 11, 14].contains(&column) {
                    let mut scratch = [0u8; 4];
                    assert_eq!(
                        get_data(
                            statement,
                            column,
                            SQL_C_SLONG,
                            scratch.as_mut_ptr() as *mut c_void,
                            0,
                            &mut indicator,
                        ),
                        SQL_SUCCESS
                    );
                    assert_eq!(indicator, 4);
                    row[usize::from(column - 1)] = Some(i32::from_le_bytes(scratch).to_string());
                } else {
                    let mut buffer = [0u8; 64];
                    assert_eq!(
                        get_data(
                            statement,
                            column,
                            SQL_C_CHAR,
                            buffer.as_mut_ptr() as *mut c_void,
                            buffer.len() as isize,
                            &mut indicator,
                        ),
                        SQL_SUCCESS
                    );
                    let length = usize::try_from(indicator).expect("text length");
                    row[usize::from(column - 1)] =
                        Some(String::from_utf8(buffer[..length].to_vec()).expect("utf8"));
                }
            }
            row
        };

        let expected_row: [Option<String>; 14] = std::array::from_fn(|index| match index {
            0 | 1 | 4 | 5 => None,
            2 => Some("customers".to_owned()),
            3 => Some("customer_id".to_owned()),
            6 => Some("orders".to_owned()),
            7 => Some("customer_id".to_owned()),
            8..=10 => Some("1".to_owned()),
            11 => Some("FK_orders_customers".to_owned()),
            12 => Some("PK_customers".to_owned()),
            13 => Some("7".to_owned()),
            _ => unreachable!(),
        });

        let mut customers = wide("customers");
        let mut orders = wide("orders");

        // 1. Both tables: the fourteen reference columns and the sample pair.
        assert_eq!(
            foreign_keys_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                orders.as_mut_ptr(),
                -3,
            ),
            SQL_SUCCESS
        );
        assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 14);
        let expected_names = [
            "PKTABLE_CAT",
            "PKTABLE_SCHEM",
            "PKTABLE_NAME",
            "PKCOLUMN_NAME",
            "FKTABLE_CAT",
            "FKTABLE_SCHEM",
            "FKTABLE_NAME",
            "FKCOLUMN_NAME",
            "KEY_SEQ",
            "UPDATE_RULE",
            "DELETE_RULE",
            "FK_NAME",
            "PK_NAME",
            "DEFERRABILITY",
        ];
        for (index, expected) in expected_names.iter().enumerate() {
            let column = (index + 1) as u16;
            assert_eq!(
                describe_col(
                    stmt,
                    column,
                    name.as_mut_ptr(),
                    name.len() as i16,
                    &mut name_length,
                    &mut data_type,
                    &mut column_size,
                    &mut decimal_digits,
                    &mut nullable,
                ),
                SQL_SUCCESS
            );
            assert_eq!(&name[..expected.len()], expected.as_bytes());
        }
        assert_eq!(read_row(stmt), expected_row);
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(row_count(stmt, &mut rows), SQL_SUCCESS);
        assert_eq!(rows, -1);

        // Diagnostics were cleared by the successful call.
        let mut state = [0u8; 6];
        let mut native_error: i32 = 0;
        let mut message = [0u8; 64];
        let mut message_length: i16 = 0;
        assert_eq!(
            get_diag_rec(
                SQL_HANDLE_STMT,
                stmt,
                1,
                state.as_mut_ptr(),
                &mut native_error,
                message.as_mut_ptr(),
                message.len() as i16,
                &mut message_length,
            ),
            SQL_NO_DATA
        );
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 2. ANSI parity: the same fourteen columns and the same row.
        let mut customers_ansi = b"customers\0".to_vec();
        let mut orders_ansi = b"orders\0".to_vec();
        assert_eq!(
            (foreign_keys)(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers_ansi.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                orders_ansi.as_mut_ptr(),
                -3,
            ),
            SQL_SUCCESS
        );
        assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 14);
        assert_eq!(read_row(stmt), expected_row);
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 3. PK mode: a null FK table selects the referring foreign keys.
        assert_eq!(
            foreign_keys_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(read_row(stmt), expected_row);
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(row_count(stmt, &mut rows), SQL_SUCCESS);
        assert_eq!(rows, -1);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 4. FK mode: a null PK table selects the referenced primary keys.
        assert_eq!(
            foreign_keys_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                orders.as_mut_ptr(),
                -3,
            ),
            SQL_SUCCESS
        );
        assert_eq!(read_row(stmt), expected_row);
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 5. `NameLength3`/`NameLength6` count SQLWCHAR units: 9 selects
        // `customers`, 6 selects `orders`. A byte reading would truncate.
        assert_eq!(
            foreign_keys_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                9,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(read_row(stmt)[2], Some("customers".to_owned()));
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        assert_eq!(
            foreign_keys_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                orders.as_mut_ptr(),
                6,
            ),
            SQL_SUCCESS
        );
        assert_eq!(read_row(stmt)[6], Some("orders".to_owned()));
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 6. All six names are literal, not search patterns.
        let mut wildcard = wide("c%");
        assert_eq!(
            foreign_keys_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                wildcard.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(row_count(stmt, &mut rows), SQL_SUCCESS);
        assert_eq!(rows, 0);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        let mut orders_pct = wide("orders%");
        assert_eq!(
            foreign_keys_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                orders_pct.as_mut_ptr(),
                -3,
            ),
            SQL_SUCCESS
        );
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 7. No match is a successful, empty fourteen-column result.
        let mut missing = wide("no_such_table_xyz");
        assert_eq!(
            foreign_keys_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                missing.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 14);
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(row_count(stmt, &mut rows), SQL_SUCCESS);
        assert_eq!(rows, 0);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 8. Catalog/schema filters are forwarded; a non-null filter misses
        // the sample's NULL catalog/schema, while null is unconstrained.
        let mut catalog_filter = wide("flex_odbc_test");
        assert_eq!(
            foreign_keys_w(
                stmt,
                catalog_filter.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        let mut schema_filter = wide("dbo");
        assert_eq!(
            foreign_keys_w(
                stmt,
                std::ptr::null_mut(),
                0,
                schema_filter.as_mut_ptr(),
                -3,
                customers.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        let mut empty = wide("");
        assert_eq!(
            foreign_keys_w(
                stmt,
                empty.as_mut_ptr(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        assert_eq!(
            foreign_keys_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                empty.as_mut_ptr(),
                0,
                std::ptr::null_mut(),
                0,
                orders.as_mut_ptr(),
                -3,
            ),
            SQL_SUCCESS
        );
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        assert_eq!(
            foreign_keys_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                empty.as_mut_ptr(),
                0,
                orders.as_mut_ptr(),
                -3,
            ),
            SQL_SUCCESS
        );
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 9. `""` is a literal empty name; both null tables are HY009; a null
        // catalog/schema is unconstrained.
        assert_eq!(
            foreign_keys_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                empty.as_mut_ptr(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        assert_eq!(
            foreign_keys_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                empty.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        assert_eq!(
            foreign_keys_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY009"
        );

        assert_eq!(
            foreign_keys_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                orders.as_mut_ptr(),
                -3,
            ),
            SQL_SUCCESS
        );
        assert_eq!(read_row(stmt), expected_row);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 10. Two null tables are HY009 even with a bad length on the table
        // itself, but a bad length on a non-null name is HY090: the six reads
        // precede the both-null check. Nothing is installed and no request is
        // sent.
        let frames_before_validation = get_foreign_keys_frames();
        assert_eq!(
            foreign_keys_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                -5,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                -5,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY009"
        );

        let mut bad = wide("x");
        assert_eq!(
            foreign_keys_w(
                stmt,
                bad.as_mut_ptr(),
                -5,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY090"
        );
        assert_eq!(num_result_cols(stmt, &mut count), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY010"
        );
        assert_eq!(get_foreign_keys_frames(), frames_before_validation);

        // 11. Each non-null name with a negative length is HY090, installs
        // nothing, and sends no request.
        let frames_before_negative = get_foreign_keys_frames();
        assert_eq!(
            foreign_keys_w(
                stmt,
                bad.as_mut_ptr(),
                -5,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                orders.as_mut_ptr(),
                -3,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY090"
        );
        assert_eq!(
            foreign_keys_w(
                stmt,
                std::ptr::null_mut(),
                0,
                bad.as_mut_ptr(),
                -5,
                customers.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                orders.as_mut_ptr(),
                -3,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY090"
        );
        assert_eq!(
            foreign_keys_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                bad.as_mut_ptr(),
                -5,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                orders.as_mut_ptr(),
                -3,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY090"
        );
        assert_eq!(
            foreign_keys_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
                bad.as_mut_ptr(),
                -5,
                std::ptr::null_mut(),
                0,
                orders.as_mut_ptr(),
                -3,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY090"
        );
        assert_eq!(
            foreign_keys_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
                bad.as_mut_ptr(),
                -5,
                orders.as_mut_ptr(),
                -3,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY090"
        );
        assert_eq!(
            foreign_keys_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                bad.as_mut_ptr(),
                -5,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY090"
        );
        assert_eq!(num_result_cols(stmt, &mut count), SQL_ERROR);
        assert_eq!(get_foreign_keys_frames(), frames_before_negative);

        // 12. A null catalog/schema pointer ignores its length.
        assert_eq!(
            foreign_keys_w(
                stmt,
                std::ptr::null_mut(),
                -5,
                std::ptr::null_mut(),
                -5,
                customers.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                -5,
                std::ptr::null_mut(),
                -5,
                std::ptr::null_mut(),
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(read_row(stmt), expected_row);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 13. An open cursor is 24000 before the filter reads and the
        // both-null check; the cursor is untouched.
        let mut two_columns =
            b"select customer_id, name from customers order by customer_id\0".to_vec();
        assert_eq!(exec_direct(stmt, two_columns.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(
            foreign_keys_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"24000"
        );
        assert_eq!(
            foreign_keys_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                orders.as_mut_ptr(),
                -5,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"24000"
        );
        assert_eq!(num_result_cols(stmt, &mut count), SQL_SUCCESS);
        assert_eq!(count, 2);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // 14. A successful wide catalog call clears the prepared state.
        assert_eq!(prepare(stmt, two_columns.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(
            foreign_keys_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                orders.as_mut_ptr(),
                -3,
            ),
            SQL_SUCCESS
        );
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        assert_eq!(execute(stmt), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY010"
        );

        // 15. One `get_foreign_keys` frame for a successful call, none for a
        // bad length or two null tables.
        let frames_before = get_foreign_keys_frames();
        assert_eq!(
            foreign_keys_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                orders.as_mut_ptr(),
                -3,
            ),
            SQL_SUCCESS
        );
        let frames_after = get_foreign_keys_frames();
        assert_eq!(frames_after, frames_before + 1);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        assert_eq!(
            foreign_keys_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -5,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_ERROR
        );
        assert_eq!(get_foreign_keys_frames(), frames_after);

        assert_eq!(
            foreign_keys_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_ERROR
        );
        assert_eq!(get_foreign_keys_frames(), frames_after);

        // 16. A `foreign-keys-fail` rejection keeps the sidecar's SQLSTATE.
        // The mock reads its mode at spawn, so this needs a fresh environment.
        env_guard.set("MOCK_SIDECAR_MODE", "foreign-keys-fail");
        env_guard.set("MOCK_SIDECAR_SQLSTATE", "HYT00");
        let mut env2: SqlHandle = std::ptr::null_mut();
        let mut dbc2: SqlHandle = std::ptr::null_mut();
        let mut stmt2: SqlHandle = std::ptr::null_mut();
        assert_eq!(
            alloc(SQL_HANDLE_ENV, std::ptr::null_mut(), &mut env2),
            SQL_SUCCESS
        );
        assert_eq!(
            set_env_attr(env2, SQL_ATTR_ODBC_VERSION, 3usize as *mut c_void, 0),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_DBC, env2, &mut dbc2), SQL_SUCCESS);
        let mut input2 = b"DSN=mock;\0".to_vec();
        let mut output2 = [0u8; 128];
        let mut output_length2: i16 = 0;
        assert_eq!(
            driver_connect(
                dbc2,
                std::ptr::null_mut(),
                input2.as_mut_ptr(),
                -3,
                output2.as_mut_ptr(),
                output2.len() as i16,
                &mut output_length2,
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc2, &mut stmt2), SQL_SUCCESS);
        assert_eq!(
            foreign_keys_w(
                stmt2,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                orders.as_mut_ptr(),
                -3,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt2),
            *b"HYT00"
        );
        assert_eq!(free(SQL_HANDLE_STMT, stmt2), SQL_SUCCESS);
        assert_eq!(disconnect(dbc2), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_DBC, dbc2), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env2), SQL_SUCCESS);
        env_guard.remove("MOCK_SIDECAR_MODE");
        env_guard.remove("MOCK_SIDECAR_SQLSTATE");

        // 17. A dead sidecar is 08S01 and is shut down.
        env_guard.set("MOCK_SIDECAR_MODE", "die-after-connect");
        let mut env3: SqlHandle = std::ptr::null_mut();
        let mut dbc3: SqlHandle = std::ptr::null_mut();
        let mut stmt3: SqlHandle = std::ptr::null_mut();
        assert_eq!(
            alloc(SQL_HANDLE_ENV, std::ptr::null_mut(), &mut env3),
            SQL_SUCCESS
        );
        assert_eq!(
            set_env_attr(env3, SQL_ATTR_ODBC_VERSION, 3usize as *mut c_void, 0),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_DBC, env3, &mut dbc3), SQL_SUCCESS);
        let mut input3 = b"DSN=mock;\0".to_vec();
        let mut output3 = [0u8; 128];
        let mut output_length3: i16 = 0;
        assert_eq!(
            driver_connect(
                dbc3,
                std::ptr::null_mut(),
                input3.as_mut_ptr(),
                -3,
                output3.as_mut_ptr(),
                output3.len() as i16,
                &mut output_length3,
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc3, &mut stmt3), SQL_SUCCESS);
        assert_eq!(
            foreign_keys_w(
                stmt3,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                orders.as_mut_ptr(),
                -3,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt3),
            *b"08S01"
        );
        assert_eq!(free(SQL_HANDLE_STMT, stmt3), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_DBC, dbc3), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env3), SQL_SUCCESS);
        env_guard.remove("MOCK_SIDECAR_MODE");

        // 18. `SQL_API_SQLFOREIGNKEYS` (60) is shared by the ANSI and wide
        // symbols.
        let mut supported: u16 = 0;
        assert_eq!(get_functions(dbc, 60, &mut supported), SQL_SUCCESS);
        assert_eq!(supported, SQL_TRUE);

        // 19. Invalid handles are SQL_INVALID_HANDLE with no diagnostic.
        assert_eq!(
            foreign_keys_w(
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                orders.as_mut_ptr(),
                -3,
            ),
            SQL_INVALID_HANDLE
        );
        assert_eq!(
            foreign_keys_w(
                dbc,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                orders.as_mut_ptr(),
                -3,
            ),
            SQL_INVALID_HANDLE
        );
        let mut dropped: SqlHandle = std::ptr::null_mut();
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut dropped), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_STMT, dropped), SQL_SUCCESS);
        assert_eq!(
            foreign_keys_w(
                dropped,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                orders.as_mut_ptr(),
                -3,
            ),
            SQL_INVALID_HANDLE
        );
        assert_eq!(disconnect(dbc), SQL_SUCCESS);
        assert_eq!(
            foreign_keys_w(
                stmt,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                customers.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                orders.as_mut_ptr(),
                -3,
            ),
            SQL_INVALID_HANDLE
        );

        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }

    env_guard.remove("MOCK_SIDECAR_REPORT");
    env_guard.remove("MOCK_SIDECAR_MODE");
    env_guard.remove("MOCK_SIDECAR_SQLSTATE");
    env_guard.remove("FLEX_ODBC_CONFIG");
}

/// The `SQL_FUNC_EXISTS` macro over a 250-word ODBC3 bitmap.
#[test]
fn attributes_through_the_dll() {
    let mock = mock_sidecar_path();
    assert!(
        mock.is_file(),
        "mock sidecar is not built at {}; run `cargo build -p flex-odbc-test-harness`",
        mock.display()
    );

    let temp = tempfile::tempdir().expect("tempdir");
    let config = temp.path().join("driver.properties");
    std::fs::write(
        &config,
        format!(
            "implementation.cmd=\"{}\"\nprotocol.type=protobuf\nipc.mode=pipe\n",
            mock.display()
        ),
    )
    .expect("write driver.properties");

    // SAFETY: the config-using tests are serialized by CONFIG_ENV_LOCK.
    let _env_lock = CONFIG_ENV_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let env_guard = EnvGuard::new();
    env_guard.set("FLEX_ODBC_CONFIG", &config);

    let library = library();

    // SAFETY: symbols resolved with the signatures the driver exports.
    let alloc: Symbol<'_, AllocHandleFn> =
        unsafe { library.get(b"SQLAllocHandle\0") }.expect("SQLAllocHandle");
    let free: Symbol<'_, FreeHandleFn> =
        unsafe { library.get(b"SQLFreeHandle\0") }.expect("SQLFreeHandle");
    let set_env_attr: Symbol<'_, SetEnvAttrFn> =
        unsafe { library.get(b"SQLSetEnvAttr\0") }.expect("SQLSetEnvAttr");
    let get_diag_rec: Symbol<'_, GetDiagRecFn> =
        unsafe { library.get(b"SQLGetDiagRec\0") }.expect("SQLGetDiagRec");
    let driver_connect: Symbol<'_, DriverConnectFn> =
        unsafe { library.get(b"SQLDriverConnect\0") }.expect("SQLDriverConnect");
    let disconnect: Symbol<'_, DisconnectFn> =
        unsafe { library.get(b"SQLDisconnect\0") }.expect("SQLDisconnect");
    let exec_direct: Symbol<'_, ExecDirectFn> =
        unsafe { library.get(b"SQLExecDirect\0") }.expect("SQLExecDirect");
    let prepare: Symbol<'_, PrepareFn> =
        unsafe { library.get(b"SQLPrepare\0") }.expect("SQLPrepare");
    let close_cursor: Symbol<'_, CloseCursorFn> =
        unsafe { library.get(b"SQLCloseCursor\0") }.expect("SQLCloseCursor");
    let free_stmt: Symbol<'_, FreeStmtFn> =
        unsafe { library.get(b"SQLFreeStmt\0") }.expect("SQLFreeStmt");
    let fetch: Symbol<'_, FetchFn> = unsafe { library.get(b"SQLFetch\0") }.expect("SQLFetch");
    let set_stmt_attr: Symbol<'_, SetAttrFn> =
        unsafe { library.get(b"SQLSetStmtAttr\0") }.expect("SQLSetStmtAttr");
    let get_stmt_attr: Symbol<'_, GetAttrFn> =
        unsafe { library.get(b"SQLGetStmtAttr\0") }.expect("SQLGetStmtAttr");
    let set_connect_attr: Symbol<'_, SetAttrFn> =
        unsafe { library.get(b"SQLSetConnectAttr\0") }.expect("SQLSetConnectAttr");
    let get_connect_attr: Symbol<'_, GetAttrFn> =
        unsafe { library.get(b"SQLGetConnectAttr\0") }.expect("SQLGetConnectAttr");

    let mut env: SqlHandle = std::ptr::null_mut();
    let mut dbc: SqlHandle = std::ptr::null_mut();
    let mut stmt: SqlHandle = std::ptr::null_mut();
    let mut length: i32 = 0;

    // SAFETY: the driver owns whatever it allocates and we free it below.
    unsafe {
        assert_eq!(
            alloc(SQL_HANDLE_ENV, std::ptr::null_mut(), &mut env),
            SQL_SUCCESS
        );
        assert_eq!(
            set_env_attr(env, SQL_ATTR_ODBC_VERSION, 3usize as *mut c_void, 0),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_DBC, env, &mut dbc), SQL_SUCCESS);

        // Host-local attributes are readable before the connection is opened.
        let mut access_mode: u32 = 0;
        assert_eq!(
            get_connect_attr(
                dbc,
                SQL_ATTR_ACCESS_MODE,
                std::ptr::addr_of_mut!(access_mode).cast(),
                4,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(access_mode, 0);
        assert_eq!(
            set_connect_attr(
                dbc,
                SQL_ATTR_ACCESS_MODE,
                SQL_MODE_READ_ONLY as *mut c_void,
                0,
            ),
            SQL_SUCCESS
        );
        access_mode = 0;
        assert_eq!(
            get_connect_attr(
                dbc,
                SQL_ATTR_ACCESS_MODE,
                std::ptr::addr_of_mut!(access_mode).cast(),
                4,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(access_mode, SQL_MODE_READ_ONLY as u32);

        // Autocommit off is recognized but unimplemented.
        assert_eq!(
            set_connect_attr(dbc, SQL_ATTR_AUTOCOMMIT, std::ptr::null_mut(), 0),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            *b"HYC00"
        );
        // SQL_ATTR_METADATA_ID is a defined attribute the driver does not
        // implement, so it is HYC00 rather than an unknown identifier.
        assert_eq!(
            set_connect_attr(
                dbc,
                SQL_ATTR_METADATA_ID,
                SQL_METADATA_ID_ON as *mut c_void,
                0,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            *b"HYC00"
        );
        // An undefined attribute is HY092.
        assert_eq!(
            get_connect_attr(
                dbc,
                9999,
                std::ptr::addr_of_mut!(access_mode).cast(),
                4,
                &mut length,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            *b"HY092"
        );

        let mut input = b"DSN=mock;\0".to_vec();
        let mut output = [0u8; 128];
        let mut output_length: i16 = 0;
        assert_eq!(
            driver_connect(
                dbc,
                std::ptr::null_mut(),
                input.as_mut_ptr(),
                -3,
                output.as_mut_ptr(),
                output.len() as i16,
                &mut output_length,
                0,
            ),
            SQL_SUCCESS
        );

        // The current catalog round-trips through the ANSI text path, and a
        // catalog that was never set reports SQL_NO_DATA.
        let mut unset = [0u8; 8];
        assert_eq!(
            get_connect_attr(
                dbc,
                SQL_ATTR_CURRENT_CATALOG,
                unset.as_mut_ptr().cast(),
                8,
                &mut length,
            ),
            SQL_NO_DATA
        );
        let mut catalog = b"sales\0".to_vec();
        assert_eq!(
            set_connect_attr(
                dbc,
                SQL_ATTR_CURRENT_CATALOG,
                catalog.as_mut_ptr().cast(),
                -3,
            ),
            SQL_SUCCESS
        );
        let mut buffer = [0u8; 8];
        assert_eq!(
            get_connect_attr(
                dbc,
                SQL_ATTR_CURRENT_CATALOG,
                buffer.as_mut_ptr().cast(),
                8,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(length, 5);
        assert_eq!(&buffer[..6], b"sales\0");

        // SQL_ATTR_CONNECTION_DEAD reports the live connection state.
        let mut dead: u32 = 1;
        assert_eq!(
            get_connect_attr(
                dbc,
                SQL_ATTR_CONNECTION_DEAD,
                std::ptr::addr_of_mut!(dead).cast(),
                4,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(dead, 0);

        macro_rules! expect_row_number_24000 {
            ($context:expr) => {{
                let mut row_number: usize = 0;
                assert_eq!(
                    get_stmt_attr(
                        stmt,
                        SQL_ATTR_ROW_NUMBER,
                        std::ptr::addr_of_mut!(row_number).cast(),
                        std::mem::size_of::<usize>() as i32,
                        &mut length,
                    ),
                    SQL_ERROR,
                    $context
                );
                assert_eq!(
                    diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
                    *b"24000",
                    $context
                );
            }};
        }
        macro_rules! assert_row_number {
            ($expected:expr, $context:expr) => {{
                let mut row_number: usize = 0;
                assert_eq!(
                    get_stmt_attr(
                        stmt,
                        SQL_ATTR_ROW_NUMBER,
                        std::ptr::addr_of_mut!(row_number).cast(),
                        std::mem::size_of::<usize>() as i32,
                        &mut length,
                    ),
                    SQL_SUCCESS,
                    $context
                );
                assert_eq!(row_number, $expected, $context);
            }};
        }

        // SQL_ATTR_MAX_ROWS limits how many rows the cursor returns.
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut stmt), SQL_SUCCESS);
        // A statement with no cursor: SQL_ATTR_ROW_NUMBER is 24000.
        expect_row_number_24000!("row number before any query");
        let mut max_rows: usize = 99;
        assert_eq!(
            get_stmt_attr(
                stmt,
                SQL_ATTR_MAX_ROWS,
                std::ptr::addr_of_mut!(max_rows).cast(),
                std::mem::size_of::<usize>() as i32,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(max_rows, 0);
        // ValuePtr carries the integer by value for an integer attribute.
        assert_eq!(
            set_stmt_attr(stmt, SQL_ATTR_MAX_ROWS, 2usize as *mut c_void, 0),
            SQL_SUCCESS
        );

        // A prepared statement opens no cursor.
        let mut prepared_text =
            b"select customer_id from customers order by customer_id\0".to_vec();
        assert_eq!(prepare(stmt, prepared_text.as_mut_ptr(), -3), SQL_SUCCESS);
        expect_row_number_24000!("row number after prepare");

        let mut text = b"select customer_id from customers order by customer_id\0".to_vec();
        assert_eq!(exec_direct(stmt, text.as_mut_ptr(), -3), SQL_SUCCESS);
        // The cursor is before the first row until SQLFetch returns one.
        expect_row_number_24000!("row number before the first fetch");
        assert_eq!(fetch(stmt), SQL_SUCCESS);
        assert_row_number!(1, "row number on the first row");
        assert_eq!(fetch(stmt), SQL_SUCCESS);
        assert_row_number!(2, "row number on the second row");
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        expect_row_number_24000!("row number past the end");
        // A repeated fetch stays SQL_NO_DATA and the get stays 24000.
        assert_eq!(fetch(stmt), SQL_NO_DATA);
        expect_row_number_24000!("row number stays past the end");

        // SQLCloseCursor and SQLFreeStmt(SQL_CLOSE) both remove the cursor.
        assert_eq!(exec_direct(stmt, text.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(fetch(stmt), SQL_SUCCESS);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        expect_row_number_24000!("row number after SQLCloseCursor");
        assert_eq!(exec_direct(stmt, text.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(fetch(stmt), SQL_SUCCESS);
        assert_eq!(free_stmt(stmt, SQL_CLOSE), SQL_SUCCESS);
        expect_row_number_24000!("row number after SQLFreeStmt(SQL_CLOSE)");

        // A non-query execute installs no result set.
        let mut non_query = b"set nocount on\0".to_vec();
        assert_eq!(exec_direct(stmt, non_query.as_mut_ptr(), -3), SQL_SUCCESS);
        expect_row_number_24000!("row number after a non-query execute");

        // The row number is read-only.
        assert_eq!(
            set_stmt_attr(stmt, SQL_ATTR_ROW_NUMBER, 2usize as *mut c_void, 0),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY092"
        );
        // A negative MAX_ROWS is an illegal value, not an unimplemented one.
        assert_eq!(
            set_stmt_attr(stmt, SQL_ATTR_MAX_ROWS, (-1isize) as *mut c_void, 0),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY024"
        );

        assert_eq!(free(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
        assert_eq!(disconnect(dbc), SQL_SUCCESS);
        let mut dead: u32 = 0;
        assert_eq!(
            get_connect_attr(
                dbc,
                SQL_ATTR_CONNECTION_DEAD,
                std::ptr::addr_of_mut!(dead).cast(),
                4,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(dead, 1);
        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }
}

/// `SQL_ATTR_ROW_BIND_TYPE` is stored in the ARD header and read back at
/// `SQLUINTEGER` width. A positive row size selects row-wise binding; negative
/// is `HY024`; a stored value above `SQLUINTEGER::MAX` reads back its low 32
/// bits. There is no prepared or open-cursor gate.
#[test]
fn set_stmt_attr_row_bind_type_through_the_dll() {
    let mock = mock_sidecar_path();
    assert!(
        mock.is_file(),
        "mock sidecar is not built at {}; run `cargo build -p flex-odbc-test-harness`",
        mock.display()
    );

    let temp = tempfile::tempdir().expect("tempdir");
    let config = temp.path().join("driver.properties");
    std::fs::write(
        &config,
        format!(
            "implementation.cmd=\"{}\"\nprotocol.type=protobuf\nipc.mode=pipe\n",
            mock.display()
        ),
    )
    .expect("write driver.properties");

    // SAFETY: the config-using tests are serialized by CONFIG_ENV_LOCK.
    let _env_lock = CONFIG_ENV_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let env_guard = EnvGuard::new();
    env_guard.set("FLEX_ODBC_CONFIG", &config);

    let library = library();

    // SAFETY: symbols resolved with the signatures the driver exports.
    let alloc: Symbol<'_, AllocHandleFn> =
        unsafe { library.get(b"SQLAllocHandle\0") }.expect("SQLAllocHandle");
    let free: Symbol<'_, FreeHandleFn> =
        unsafe { library.get(b"SQLFreeHandle\0") }.expect("SQLFreeHandle");
    let set_env_attr: Symbol<'_, SetEnvAttrFn> =
        unsafe { library.get(b"SQLSetEnvAttr\0") }.expect("SQLSetEnvAttr");
    let get_diag_rec: Symbol<'_, GetDiagRecFn> =
        unsafe { library.get(b"SQLGetDiagRec\0") }.expect("SQLGetDiagRec");
    let driver_connect: Symbol<'_, DriverConnectFn> =
        unsafe { library.get(b"SQLDriverConnect\0") }.expect("SQLDriverConnect");
    let disconnect: Symbol<'_, DisconnectFn> =
        unsafe { library.get(b"SQLDisconnect\0") }.expect("SQLDisconnect");
    let prepare: Symbol<'_, PrepareFn> =
        unsafe { library.get(b"SQLPrepare\0") }.expect("SQLPrepare");
    let exec_direct: Symbol<'_, ExecDirectFn> =
        unsafe { library.get(b"SQLExecDirect\0") }.expect("SQLExecDirect");
    let fetch: Symbol<'_, FetchFn> = unsafe { library.get(b"SQLFetch\0") }.expect("SQLFetch");
    let set_stmt_attr: Symbol<'_, SetAttrFn> =
        unsafe { library.get(b"SQLSetStmtAttr\0") }.expect("SQLSetStmtAttr");
    let get_stmt_attr: Symbol<'_, GetAttrFn> =
        unsafe { library.get(b"SQLGetStmtAttr\0") }.expect("SQLGetStmtAttr");

    let mut env: SqlHandle = std::ptr::null_mut();
    let mut dbc: SqlHandle = std::ptr::null_mut();
    let mut stmt: SqlHandle = std::ptr::null_mut();
    let mut length: i32 = 0;

    // SAFETY: the driver owns whatever it allocates and we free it below.
    unsafe {
        assert_eq!(
            alloc(SQL_HANDLE_ENV, std::ptr::null_mut(), &mut env),
            SQL_SUCCESS
        );
        assert_eq!(
            set_env_attr(env, SQL_ATTR_ODBC_VERSION, 3usize as *mut c_void, 0),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_DBC, env, &mut dbc), SQL_SUCCESS);
        let mut input = b"DSN=mock;\0".to_vec();
        let mut output = [0u8; 128];
        let mut output_length: i16 = 0;
        assert_eq!(
            driver_connect(
                dbc,
                std::ptr::null_mut(),
                input.as_mut_ptr(),
                -3,
                output.as_mut_ptr(),
                output.len() as i16,
                &mut output_length,
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut stmt), SQL_SUCCESS);

        // A fresh statement reads the column-wise default.
        assert_eq!(
            get_stmt_uinteger(*get_stmt_attr, stmt, SQL_ATTR_ROW_BIND_TYPE),
            (SQL_SUCCESS, 0)
        );

        assert_eq!(
            set_stmt_attr(stmt, SQL_ATTR_ROW_BIND_TYPE, 8usize as *mut c_void, 0),
            SQL_SUCCESS
        );
        assert_eq!(
            get_stmt_uinteger(*get_stmt_attr, stmt, SQL_ATTR_ROW_BIND_TYPE),
            (SQL_SUCCESS, 8)
        );

        assert_eq!(
            set_stmt_attr(stmt, SQL_ATTR_ROW_BIND_TYPE, std::ptr::null_mut(), 0),
            SQL_SUCCESS
        );
        assert_eq!(
            get_stmt_uinteger(*get_stmt_attr, stmt, SQL_ATTR_ROW_BIND_TYPE),
            (SQL_SUCCESS, 0)
        );

        // SQLUINTEGER::MAX round-trips unchanged.
        assert_eq!(
            set_stmt_attr(
                stmt,
                SQL_ATTR_ROW_BIND_TYPE,
                u32::MAX as usize as *mut c_void,
                0
            ),
            SQL_SUCCESS
        );
        assert_eq!(
            get_stmt_uinteger(*get_stmt_attr, stmt, SQL_ATTR_ROW_BIND_TYPE),
            (SQL_SUCCESS, u32::MAX)
        );

        // One above SQLUINTEGER::MAX is stored, and the get writes only the low
        // 32 bits.
        assert_eq!(
            set_stmt_attr(
                stmt,
                SQL_ATTR_ROW_BIND_TYPE,
                (u32::MAX as usize + 1) as *mut c_void,
                0
            ),
            SQL_SUCCESS
        );
        assert_eq!(
            get_stmt_uinteger(*get_stmt_attr, stmt, SQL_ATTR_ROW_BIND_TYPE),
            (SQL_SUCCESS, 0)
        );

        // A negative value is HY024 and leaves the stored header unchanged.
        assert_eq!(
            set_stmt_attr(stmt, SQL_ATTR_ROW_BIND_TYPE, (-1isize) as *mut c_void, 0),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY024"
        );
        assert_eq!(
            get_stmt_uinteger(*get_stmt_attr, stmt, SQL_ATTR_ROW_BIND_TYPE),
            (SQL_SUCCESS, 0)
        );

        // Prepared and open-cursor sets both succeed.
        let mut query = b"select customer_id from customers order by customer_id\0".to_vec();
        assert_eq!(prepare(stmt, query.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(
            set_stmt_attr(stmt, SQL_ATTR_ROW_BIND_TYPE, 16usize as *mut c_void, 0),
            SQL_SUCCESS
        );
        assert_eq!(exec_direct(stmt, query.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(fetch(stmt), SQL_SUCCESS);
        assert_eq!(
            set_stmt_attr(stmt, SQL_ATTR_ROW_BIND_TYPE, 32usize as *mut c_void, 0),
            SQL_SUCCESS
        );

        // A null output pointer writes nothing and succeeds.
        assert_eq!(
            get_stmt_attr(
                stmt,
                SQL_ATTR_ROW_BIND_TYPE,
                std::ptr::null_mut(),
                0,
                &mut length,
            ),
            SQL_SUCCESS
        );

        // Null, freed, and disconnected handles are SQL_INVALID_HANDLE.
        assert_eq!(
            set_stmt_attr(
                std::ptr::null_mut(),
                SQL_ATTR_ROW_BIND_TYPE,
                8usize as *mut c_void,
                0
            ),
            SQL_INVALID_HANDLE
        );
        assert_eq!(
            get_stmt_uinteger(*get_stmt_attr, std::ptr::null_mut(), SQL_ATTR_ROW_BIND_TYPE).0,
            SQL_INVALID_HANDLE
        );

        let mut freed: SqlHandle = std::ptr::null_mut();
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut freed), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_STMT, freed), SQL_SUCCESS);
        assert_eq!(
            set_stmt_attr(freed, SQL_ATTR_ROW_BIND_TYPE, 8usize as *mut c_void, 0),
            SQL_INVALID_HANDLE
        );
        assert_eq!(
            get_stmt_uinteger(*get_stmt_attr, freed, SQL_ATTR_ROW_BIND_TYPE).0,
            SQL_INVALID_HANDLE
        );

        assert_eq!(disconnect(dbc), SQL_SUCCESS);
        assert_eq!(
            set_stmt_attr(stmt, SQL_ATTR_ROW_BIND_TYPE, 8usize as *mut c_void, 0),
            SQL_INVALID_HANDLE
        );
        assert_eq!(
            get_stmt_uinteger(*get_stmt_attr, stmt, SQL_ATTR_ROW_BIND_TYPE).0,
            SQL_INVALID_HANDLE
        );

        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }

    env_guard.remove("FLEX_ODBC_CONFIG");
}

/// `SQL_ATTR_ROW_BIND_OFFSET_PTR` is stored in the ARD header as a pointer,
/// clears on a null set, and reads back at `SQLPOINTER` width. There is no
/// prepared or open-cursor gate.
#[test]
fn set_stmt_attr_row_bind_offset_ptr_through_the_dll() {
    let mock = mock_sidecar_path();
    assert!(
        mock.is_file(),
        "mock sidecar is not built at {}; run `cargo build -p flex-odbc-test-harness`",
        mock.display()
    );

    let temp = tempfile::tempdir().expect("tempdir");
    let config = temp.path().join("driver.properties");
    std::fs::write(
        &config,
        format!(
            "implementation.cmd=\"{}\"\nprotocol.type=protobuf\nipc.mode=pipe\n",
            mock.display()
        ),
    )
    .expect("write driver.properties");

    // SAFETY: the config-using tests are serialized by CONFIG_ENV_LOCK.
    let _env_lock = CONFIG_ENV_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let env_guard = EnvGuard::new();
    env_guard.set("FLEX_ODBC_CONFIG", &config);

    let library = library();

    // SAFETY: symbols resolved with the signatures the driver exports.
    let alloc: Symbol<'_, AllocHandleFn> =
        unsafe { library.get(b"SQLAllocHandle\0") }.expect("SQLAllocHandle");
    let free: Symbol<'_, FreeHandleFn> =
        unsafe { library.get(b"SQLFreeHandle\0") }.expect("SQLFreeHandle");
    let set_env_attr: Symbol<'_, SetEnvAttrFn> =
        unsafe { library.get(b"SQLSetEnvAttr\0") }.expect("SQLSetEnvAttr");
    let driver_connect: Symbol<'_, DriverConnectFn> =
        unsafe { library.get(b"SQLDriverConnect\0") }.expect("SQLDriverConnect");
    let disconnect: Symbol<'_, DisconnectFn> =
        unsafe { library.get(b"SQLDisconnect\0") }.expect("SQLDisconnect");
    let prepare: Symbol<'_, PrepareFn> =
        unsafe { library.get(b"SQLPrepare\0") }.expect("SQLPrepare");
    let exec_direct: Symbol<'_, ExecDirectFn> =
        unsafe { library.get(b"SQLExecDirect\0") }.expect("SQLExecDirect");
    let fetch: Symbol<'_, FetchFn> = unsafe { library.get(b"SQLFetch\0") }.expect("SQLFetch");
    let set_stmt_attr: Symbol<'_, SetAttrFn> =
        unsafe { library.get(b"SQLSetStmtAttr\0") }.expect("SQLSetStmtAttr");
    let get_stmt_attr: Symbol<'_, GetAttrFn> =
        unsafe { library.get(b"SQLGetStmtAttr\0") }.expect("SQLGetStmtAttr");

    let mut env: SqlHandle = std::ptr::null_mut();
    let mut dbc: SqlHandle = std::ptr::null_mut();
    let mut stmt: SqlHandle = std::ptr::null_mut();
    let mut length: i32 = 0;
    let mut offset: isize = 8;
    let offset_pointer = std::ptr::addr_of_mut!(offset).cast::<c_void>();

    // SAFETY: the driver owns whatever it allocates and we free it below.
    unsafe {
        assert_eq!(
            alloc(SQL_HANDLE_ENV, std::ptr::null_mut(), &mut env),
            SQL_SUCCESS
        );
        assert_eq!(
            set_env_attr(env, SQL_ATTR_ODBC_VERSION, 3usize as *mut c_void, 0),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_DBC, env, &mut dbc), SQL_SUCCESS);
        let mut input = b"DSN=mock;\0".to_vec();
        let mut output = [0u8; 128];
        let mut output_length: i16 = 0;
        assert_eq!(
            driver_connect(
                dbc,
                std::ptr::null_mut(),
                input.as_mut_ptr(),
                -3,
                output.as_mut_ptr(),
                output.len() as i16,
                &mut output_length,
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut stmt), SQL_SUCCESS);

        // The default is the null pointer.
        assert_eq!(
            get_stmt_pointer(*get_stmt_attr, stmt, SQL_ATTR_ROW_BIND_OFFSET_PTR),
            (SQL_SUCCESS, std::ptr::null_mut())
        );

        // The address round-trips, and a null set clears it.
        assert_eq!(
            set_stmt_attr(stmt, SQL_ATTR_ROW_BIND_OFFSET_PTR, offset_pointer, 0),
            SQL_SUCCESS
        );
        assert_eq!(
            get_stmt_pointer(*get_stmt_attr, stmt, SQL_ATTR_ROW_BIND_OFFSET_PTR),
            (SQL_SUCCESS, offset_pointer)
        );
        assert_eq!(
            set_stmt_attr(stmt, SQL_ATTR_ROW_BIND_OFFSET_PTR, std::ptr::null_mut(), 0),
            SQL_SUCCESS
        );
        assert_eq!(
            get_stmt_pointer(*get_stmt_attr, stmt, SQL_ATTR_ROW_BIND_OFFSET_PTR),
            (SQL_SUCCESS, std::ptr::null_mut())
        );

        // Prepared and open-cursor sets succeed.
        let mut query = b"select customer_id from customers order by customer_id\0".to_vec();
        assert_eq!(prepare(stmt, query.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(
            set_stmt_attr(stmt, SQL_ATTR_ROW_BIND_OFFSET_PTR, offset_pointer, 0),
            SQL_SUCCESS
        );
        assert_eq!(exec_direct(stmt, query.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(fetch(stmt), SQL_SUCCESS);
        assert_eq!(
            set_stmt_attr(stmt, SQL_ATTR_ROW_BIND_OFFSET_PTR, std::ptr::null_mut(), 0),
            SQL_SUCCESS
        );

        // A null output pointer writes nothing and succeeds.
        assert_eq!(
            get_stmt_attr(
                stmt,
                SQL_ATTR_ROW_BIND_OFFSET_PTR,
                std::ptr::null_mut(),
                0,
                &mut length,
            ),
            SQL_SUCCESS
        );

        // Null, freed, and disconnected handles are SQL_INVALID_HANDLE.
        assert_eq!(
            set_stmt_attr(
                std::ptr::null_mut(),
                SQL_ATTR_ROW_BIND_OFFSET_PTR,
                offset_pointer,
                0
            ),
            SQL_INVALID_HANDLE
        );
        assert_eq!(
            get_stmt_pointer(
                *get_stmt_attr,
                std::ptr::null_mut(),
                SQL_ATTR_ROW_BIND_OFFSET_PTR
            )
            .0,
            SQL_INVALID_HANDLE
        );

        let mut freed: SqlHandle = std::ptr::null_mut();
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut freed), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_STMT, freed), SQL_SUCCESS);
        assert_eq!(
            set_stmt_attr(freed, SQL_ATTR_ROW_BIND_OFFSET_PTR, offset_pointer, 0),
            SQL_INVALID_HANDLE
        );
        assert_eq!(
            get_stmt_pointer(*get_stmt_attr, freed, SQL_ATTR_ROW_BIND_OFFSET_PTR).0,
            SQL_INVALID_HANDLE
        );

        assert_eq!(disconnect(dbc), SQL_SUCCESS);
        assert_eq!(
            set_stmt_attr(stmt, SQL_ATTR_ROW_BIND_OFFSET_PTR, offset_pointer, 0),
            SQL_INVALID_HANDLE
        );
        assert_eq!(
            get_stmt_pointer(*get_stmt_attr, stmt, SQL_ATTR_ROW_BIND_OFFSET_PTR).0,
            SQL_INVALID_HANDLE
        );

        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }

    env_guard.remove("FLEX_ODBC_CONFIG");
}

/// `SQLFetch` applies the row-wise bind offset to every bound data and
/// indicator address, reads the offset fresh on each call, and ignores it for
/// column-wise binding or when nothing is bound.
#[test]
fn fetch_applies_bind_offset_through_the_dll() {
    let mock = mock_sidecar_path();
    assert!(
        mock.is_file(),
        "mock sidecar is not built at {}; run `cargo build -p flex-odbc-test-harness`",
        mock.display()
    );

    let temp = tempfile::tempdir().expect("tempdir");
    let config = temp.path().join("driver.properties");
    std::fs::write(
        &config,
        format!(
            "implementation.cmd=\"{}\"\nprotocol.type=protobuf\nipc.mode=pipe\n",
            mock.display()
        ),
    )
    .expect("write driver.properties");

    // SAFETY: the config-using tests are serialized by CONFIG_ENV_LOCK.
    let _env_lock = CONFIG_ENV_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let env_guard = EnvGuard::new();
    env_guard.set("FLEX_ODBC_CONFIG", &config);

    let library = library();

    // SAFETY: symbols resolved with the signatures the driver exports.
    let alloc: Symbol<'_, AllocHandleFn> =
        unsafe { library.get(b"SQLAllocHandle\0") }.expect("SQLAllocHandle");
    let free: Symbol<'_, FreeHandleFn> =
        unsafe { library.get(b"SQLFreeHandle\0") }.expect("SQLFreeHandle");
    let set_env_attr: Symbol<'_, SetEnvAttrFn> =
        unsafe { library.get(b"SQLSetEnvAttr\0") }.expect("SQLSetEnvAttr");
    let get_diag_rec: Symbol<'_, GetDiagRecFn> =
        unsafe { library.get(b"SQLGetDiagRec\0") }.expect("SQLGetDiagRec");
    let driver_connect: Symbol<'_, DriverConnectFn> =
        unsafe { library.get(b"SQLDriverConnect\0") }.expect("SQLDriverConnect");
    let disconnect: Symbol<'_, DisconnectFn> =
        unsafe { library.get(b"SQLDisconnect\0") }.expect("SQLDisconnect");
    let exec_direct: Symbol<'_, ExecDirectFn> =
        unsafe { library.get(b"SQLExecDirect\0") }.expect("SQLExecDirect");
    let fetch: Symbol<'_, FetchFn> = unsafe { library.get(b"SQLFetch\0") }.expect("SQLFetch");
    let bind_col: Symbol<'_, BindColFn> =
        unsafe { library.get(b"SQLBindCol\0") }.expect("SQLBindCol");
    let close_cursor: Symbol<'_, CloseCursorFn> =
        unsafe { library.get(b"SQLCloseCursor\0") }.expect("SQLCloseCursor");
    let set_stmt_attr: Symbol<'_, SetAttrFn> =
        unsafe { library.get(b"SQLSetStmtAttr\0") }.expect("SQLSetStmtAttr");

    let mut env: SqlHandle = std::ptr::null_mut();
    let mut dbc: SqlHandle = std::ptr::null_mut();
    let mut stmt: SqlHandle = std::ptr::null_mut();

    // SAFETY: the driver owns whatever it allocates and we free it below.
    unsafe {
        assert_eq!(
            alloc(SQL_HANDLE_ENV, std::ptr::null_mut(), &mut env),
            SQL_SUCCESS
        );
        assert_eq!(
            set_env_attr(env, SQL_ATTR_ODBC_VERSION, 3usize as *mut c_void, 0),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_DBC, env, &mut dbc), SQL_SUCCESS);
        let mut input = b"DSN=mock;\0".to_vec();
        let mut output = [0u8; 128];
        let mut output_length: i16 = 0;
        assert_eq!(
            driver_connect(
                dbc,
                std::ptr::null_mut(),
                input.as_mut_ptr(),
                -3,
                output.as_mut_ptr(),
                output.len() as i16,
                &mut output_length,
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut stmt), SQL_SUCCESS);

        let mut text = b"select name from customers order by customer_id\0".to_vec();
        let mut offset: isize = 8;
        let offset_pointer = std::ptr::addr_of_mut!(offset).cast::<c_void>();

        // Column-wise: the offset pointer is stored but neither applied nor
        // dereferenced.
        assert_eq!(exec_direct(stmt, text.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(
            set_stmt_attr(stmt, SQL_ATTR_ROW_BIND_OFFSET_PTR, offset_pointer, 0),
            SQL_SUCCESS
        );
        assert_eq!(
            set_stmt_attr(stmt, SQL_ATTR_ROW_BIND_TYPE, std::ptr::null_mut(), 0),
            SQL_SUCCESS
        );
        let mut buf = [0xAAu8; 128];
        let mut ind = [7isize; 3];
        assert_eq!(
            bind_col(
                stmt,
                1,
                SQL_C_CHAR,
                buf.as_mut_ptr().add(8).cast(),
                48,
                ind.as_mut_ptr().add(1),
            ),
            SQL_SUCCESS
        );
        assert_eq!(fetch(stmt), SQL_SUCCESS);
        assert_eq!(&buf[8..14], b"Alice\0");
        assert_eq!(ind[1], 5);
        assert_eq!(&buf[..8], &[0xAA; 8]);
        assert_eq!(ind[0], 7);

        // Row-wise: row 1 has no element-size term, so only the offset shifts
        // the data and indicator addresses.
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        assert_eq!(exec_direct(stmt, text.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(
            set_stmt_attr(stmt, SQL_ATTR_ROW_BIND_TYPE, 32usize as *mut c_void, 0),
            SQL_SUCCESS
        );
        buf = [0xAAu8; 128];
        ind = [7isize; 3];
        assert_eq!(
            bind_col(
                stmt,
                1,
                SQL_C_CHAR,
                buf.as_mut_ptr().add(8).cast(),
                48,
                ind.as_mut_ptr().add(1),
            ),
            SQL_SUCCESS
        );
        assert_eq!(fetch(stmt), SQL_SUCCESS);
        assert_eq!(&buf[16..22], b"Alice\0");
        assert_eq!(ind[2], 5);
        assert_eq!(&buf[8..16], &[0xAA; 8]);
        assert_eq!(ind[1], 7);

        // The offset cell is read fresh: zero before the next fetch uses the
        // bound addresses (Bob).
        offset = 0;
        assert_eq!(offset, 0);
        buf = [0xAAu8; 128];
        ind = [7isize; 3];
        assert_eq!(fetch(stmt), SQL_SUCCESS);
        assert_eq!(&buf[8..12], b"Bob\0");
        assert_eq!(ind[1], 3);

        // A new offset cell is dereferenced on the next fetch (Carol).
        let mut second: isize = 8;
        let second_pointer = std::ptr::addr_of_mut!(second).cast::<c_void>();
        assert_eq!(
            set_stmt_attr(stmt, SQL_ATTR_ROW_BIND_OFFSET_PTR, second_pointer, 0),
            SQL_SUCCESS
        );
        buf = [0xAAu8; 128];
        ind = [7isize; 3];
        assert_eq!(fetch(stmt), SQL_SUCCESS);
        assert_eq!(&buf[16..22], b"Carol\0");
        assert_eq!(ind[2], 5);

        // Clearing the pointer restores the bound addresses (Dan).
        assert_eq!(
            set_stmt_attr(stmt, SQL_ATTR_ROW_BIND_OFFSET_PTR, std::ptr::null_mut(), 0),
            SQL_SUCCESS
        );
        buf = [0xAAu8; 128];
        ind = [7isize; 3];
        assert_eq!(fetch(stmt), SQL_SUCCESS);
        assert_eq!(&buf[8..12], b"Dan\0");
        assert_eq!(ind[1], 3);

        // A NULL cell with offset 8 writes SQL_NULL_DATA at indicator + 8 and
        // leaves the data buffer untouched.
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        let mut null_query = b"select cast(null as int) as nullable_value\0".to_vec();
        assert_eq!(exec_direct(stmt, null_query.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(
            bind_col(
                stmt,
                1,
                SQL_C_SLONG,
                buf.as_mut_ptr().add(8).cast(),
                0,
                ind.as_mut_ptr().add(1),
            ),
            SQL_SUCCESS
        );
        let mut null_offset: isize = 8;
        assert_eq!(
            set_stmt_attr(
                stmt,
                SQL_ATTR_ROW_BIND_OFFSET_PTR,
                std::ptr::addr_of_mut!(null_offset).cast(),
                0
            ),
            SQL_SUCCESS
        );
        buf = [0xAAu8; 128];
        ind = [7isize; 3];
        assert_eq!(fetch(stmt), SQL_SUCCESS);
        assert_eq!(ind[2], SQL_NULL_DATA);
        assert_eq!(buf, [0xAAu8; 128]);

        // A truncated character value with offset 8 writes at data + 8 and
        // still returns 01004.
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        assert_eq!(exec_direct(stmt, text.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(
            bind_col(
                stmt,
                1,
                SQL_C_CHAR,
                buf.as_mut_ptr().add(8).cast(),
                3,
                ind.as_mut_ptr().add(1),
            ),
            SQL_SUCCESS
        );
        let mut truncation_offset: isize = 8;
        assert_eq!(
            set_stmt_attr(
                stmt,
                SQL_ATTR_ROW_BIND_OFFSET_PTR,
                std::ptr::addr_of_mut!(truncation_offset).cast(),
                0
            ),
            SQL_SUCCESS
        );
        buf = [0xAAu8; 128];
        ind = [7isize; 3];
        assert_eq!(fetch(stmt), SQL_SUCCESS_WITH_INFO);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"01004"
        );
        assert_eq!(&buf[16..19], b"Al\0");
        assert_eq!(ind[2], 5);

        // A non-null offset with nothing bound is not dereferenced: the pointer
        // is deliberately invalid.
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        assert_eq!(exec_direct(stmt, text.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(
            bind_col(
                stmt,
                1,
                SQL_C_CHAR,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(
            set_stmt_attr(
                stmt,
                SQL_ATTR_ROW_BIND_OFFSET_PTR,
                std::ptr::dangling_mut::<c_void>(),
                0
            ),
            SQL_SUCCESS
        );
        assert_eq!(fetch(stmt), SQL_SUCCESS);

        assert_eq!(free(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
        assert_eq!(disconnect(dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }

    env_guard.remove("FLEX_ODBC_CONFIG");
}

/// The wide statement-attribute forms store the same row bind type and bind
/// offset pointer as ANSI, including the `HY024` negative case.
#[test]
fn wide_stmt_attr_bind_attributes_through_the_dll() {
    let mock = mock_sidecar_path();
    assert!(
        mock.is_file(),
        "mock sidecar is not built at {}; run `cargo build -p flex-odbc-test-harness`",
        mock.display()
    );

    let temp = tempfile::tempdir().expect("tempdir");
    let config = temp.path().join("driver.properties");
    std::fs::write(
        &config,
        format!(
            "implementation.cmd=\"{}\"\nprotocol.type=protobuf\nipc.mode=pipe\n",
            mock.display()
        ),
    )
    .expect("write driver.properties");

    // SAFETY: the config-using tests are serialized by CONFIG_ENV_LOCK.
    let _env_lock = CONFIG_ENV_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let env_guard = EnvGuard::new();
    env_guard.set("FLEX_ODBC_CONFIG", &config);

    let library = library();

    // SAFETY: symbols resolved with the signatures the driver exports.
    let alloc: Symbol<'_, AllocHandleFn> =
        unsafe { library.get(b"SQLAllocHandle\0") }.expect("SQLAllocHandle");
    let free: Symbol<'_, FreeHandleFn> =
        unsafe { library.get(b"SQLFreeHandle\0") }.expect("SQLFreeHandle");
    let set_env_attr: Symbol<'_, SetEnvAttrFn> =
        unsafe { library.get(b"SQLSetEnvAttr\0") }.expect("SQLSetEnvAttr");
    let get_diag_rec: Symbol<'_, GetDiagRecFn> =
        unsafe { library.get(b"SQLGetDiagRec\0") }.expect("SQLGetDiagRec");
    let driver_connect: Symbol<'_, DriverConnectFn> =
        unsafe { library.get(b"SQLDriverConnect\0") }.expect("SQLDriverConnect");
    let set_stmt_attr_w: Symbol<'_, SetAttrFn> =
        unsafe { library.get(b"SQLSetStmtAttrW\0") }.expect("SQLSetStmtAttrW");
    let get_stmt_attr_w: Symbol<'_, GetAttrFn> =
        unsafe { library.get(b"SQLGetStmtAttrW\0") }.expect("SQLGetStmtAttrW");

    let mut env: SqlHandle = std::ptr::null_mut();
    let mut dbc: SqlHandle = std::ptr::null_mut();
    let mut stmt: SqlHandle = std::ptr::null_mut();
    let mut offset: isize = 8;
    let offset_pointer = std::ptr::addr_of_mut!(offset).cast::<c_void>();

    // SAFETY: the driver owns whatever it allocates and we free it below.
    unsafe {
        assert_eq!(
            alloc(SQL_HANDLE_ENV, std::ptr::null_mut(), &mut env),
            SQL_SUCCESS
        );
        assert_eq!(
            set_env_attr(env, SQL_ATTR_ODBC_VERSION, 3usize as *mut c_void, 0),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_DBC, env, &mut dbc), SQL_SUCCESS);
        let mut input = b"DSN=mock;\0".to_vec();
        let mut output = [0u8; 128];
        let mut output_length: i16 = 0;
        assert_eq!(
            driver_connect(
                dbc,
                std::ptr::null_mut(),
                input.as_mut_ptr(),
                -3,
                output.as_mut_ptr(),
                output.len() as i16,
                &mut output_length,
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut stmt), SQL_SUCCESS);

        assert_eq!(
            get_stmt_uinteger(*get_stmt_attr_w, stmt, SQL_ATTR_ROW_BIND_TYPE),
            (SQL_SUCCESS, 0)
        );
        assert_eq!(
            set_stmt_attr_w(stmt, SQL_ATTR_ROW_BIND_TYPE, 8usize as *mut c_void, 0),
            SQL_SUCCESS
        );
        assert_eq!(
            get_stmt_uinteger(*get_stmt_attr_w, stmt, SQL_ATTR_ROW_BIND_TYPE),
            (SQL_SUCCESS, 8)
        );

        assert_eq!(
            set_stmt_attr_w(stmt, SQL_ATTR_ROW_BIND_TYPE, (-1isize) as *mut c_void, 0),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY024"
        );
        assert_eq!(
            get_stmt_uinteger(*get_stmt_attr_w, stmt, SQL_ATTR_ROW_BIND_TYPE),
            (SQL_SUCCESS, 8)
        );

        assert_eq!(
            get_stmt_pointer(*get_stmt_attr_w, stmt, SQL_ATTR_ROW_BIND_OFFSET_PTR),
            (SQL_SUCCESS, std::ptr::null_mut())
        );
        assert_eq!(
            set_stmt_attr_w(stmt, SQL_ATTR_ROW_BIND_OFFSET_PTR, offset_pointer, 0),
            SQL_SUCCESS
        );
        assert_eq!(
            get_stmt_pointer(*get_stmt_attr_w, stmt, SQL_ATTR_ROW_BIND_OFFSET_PTR),
            (SQL_SUCCESS, offset_pointer)
        );
        assert_eq!(
            set_stmt_attr_w(stmt, SQL_ATTR_ROW_BIND_OFFSET_PTR, std::ptr::null_mut(), 0),
            SQL_SUCCESS
        );
        assert_eq!(
            get_stmt_pointer(*get_stmt_attr_w, stmt, SQL_ATTR_ROW_BIND_OFFSET_PTR),
            (SQL_SUCCESS, std::ptr::null_mut())
        );

        assert_eq!(free(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }

    env_guard.remove("FLEX_ODBC_CONFIG");
}

/// The four wide attribute forms through the real DLL.
///
/// Only `SQL_ATTR_CURRENT_CATALOG` is character-valued. Its Set `StringLength`
/// and Get `BufferLength`/`StringLengthPtr` count **bytes** (reference rule),
/// so the ASCII case passing 14 bytes for `"catalog"` proves the unit. The
/// statement forms are behaviorally ANSI, and integer attributes ignore
/// `BufferLength`.
#[test]
fn wide_attributes_through_the_dll() {
    let mock = mock_sidecar_path();
    assert!(
        mock.is_file(),
        "mock sidecar is not built at {}; run `cargo build -p flex-odbc-test-harness`",
        mock.display()
    );

    let temp = tempfile::tempdir().expect("tempdir");
    let config = temp.path().join("driver.properties");
    std::fs::write(
        &config,
        format!(
            "implementation.cmd=\"{}\"\nprotocol.type=protobuf\nipc.mode=pipe\n",
            mock.display()
        ),
    )
    .expect("write driver.properties");

    // SAFETY: the config-using tests are serialized by CONFIG_ENV_LOCK.
    let _env_lock = CONFIG_ENV_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let env_guard = EnvGuard::new();
    env_guard.set("FLEX_ODBC_CONFIG", &config);

    let library = library();

    // SAFETY: symbols resolved with the signatures the driver exports.
    let alloc: Symbol<'_, AllocHandleFn> =
        unsafe { library.get(b"SQLAllocHandle\0") }.expect("SQLAllocHandle");
    let free: Symbol<'_, FreeHandleFn> =
        unsafe { library.get(b"SQLFreeHandle\0") }.expect("SQLFreeHandle");
    let set_env_attr: Symbol<'_, SetEnvAttrFn> =
        unsafe { library.get(b"SQLSetEnvAttr\0") }.expect("SQLSetEnvAttr");
    let get_diag_rec: Symbol<'_, GetDiagRecFn> =
        unsafe { library.get(b"SQLGetDiagRec\0") }.expect("SQLGetDiagRec");
    let driver_connect: Symbol<'_, DriverConnectFn> =
        unsafe { library.get(b"SQLDriverConnect\0") }.expect("SQLDriverConnect");
    let disconnect: Symbol<'_, DisconnectFn> =
        unsafe { library.get(b"SQLDisconnect\0") }.expect("SQLDisconnect");
    let exec_direct: Symbol<'_, ExecDirectFn> =
        unsafe { library.get(b"SQLExecDirect\0") }.expect("SQLExecDirect");
    let prepare: Symbol<'_, PrepareFn> =
        unsafe { library.get(b"SQLPrepare\0") }.expect("SQLPrepare");
    let num_result_cols: Symbol<'_, NumResultColsFn> =
        unsafe { library.get(b"SQLNumResultCols\0") }.expect("SQLNumResultCols");
    let close_cursor: Symbol<'_, CloseCursorFn> =
        unsafe { library.get(b"SQLCloseCursor\0") }.expect("SQLCloseCursor");
    let get_functions: Symbol<'_, GetFunctionsFn> =
        unsafe { library.get(b"SQLGetFunctions\0") }.expect("SQLGetFunctions");
    let set_connect_attr: Symbol<'_, SetAttrFn> =
        unsafe { library.get(b"SQLSetConnectAttr\0") }.expect("SQLSetConnectAttr");
    let get_connect_attr: Symbol<'_, GetAttrFn> =
        unsafe { library.get(b"SQLGetConnectAttr\0") }.expect("SQLGetConnectAttr");
    let set_connect_attr_w: Symbol<'_, SetAttrFn> =
        unsafe { library.get(b"SQLSetConnectAttrW\0") }.expect("SQLSetConnectAttrW");
    let get_connect_attr_w: Symbol<'_, GetAttrFn> =
        unsafe { library.get(b"SQLGetConnectAttrW\0") }.expect("SQLGetConnectAttrW");
    let set_stmt_attr_w: Symbol<'_, SetAttrFn> =
        unsafe { library.get(b"SQLSetStmtAttrW\0") }.expect("SQLSetStmtAttrW");
    let get_stmt_attr_w: Symbol<'_, GetAttrFn> =
        unsafe { library.get(b"SQLGetStmtAttrW\0") }.expect("SQLGetStmtAttrW");

    let mut env: SqlHandle = std::ptr::null_mut();
    let mut dbc: SqlHandle = std::ptr::null_mut();
    let mut stmt: SqlHandle = std::ptr::null_mut();
    let mut length: i32 = 0;

    // SAFETY: the driver owns whatever it allocates and we free it below.
    unsafe {
        assert_eq!(
            alloc(SQL_HANDLE_ENV, std::ptr::null_mut(), &mut env),
            SQL_SUCCESS
        );
        assert_eq!(
            set_env_attr(env, SQL_ATTR_ODBC_VERSION, 3usize as *mut c_void, 0),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_DBC, env, &mut dbc), SQL_SUCCESS);

        // Step 1: integer attributes round-trip through the wide forms with
        // the ANSI widths. These are host-local, so they work pre-connect.
        assert_eq!(
            set_connect_attr_w(
                dbc,
                SQL_ATTR_ACCESS_MODE,
                SQL_MODE_READ_ONLY as *mut c_void,
                0,
            ),
            SQL_SUCCESS
        );
        let mut access_mode: u32 = 0;
        assert_eq!(
            get_connect_attr_w(
                dbc,
                SQL_ATTR_ACCESS_MODE,
                std::ptr::addr_of_mut!(access_mode).cast(),
                4,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(access_mode, SQL_MODE_READ_ONLY as u32);
        assert_eq!(
            set_connect_attr_w(dbc, SQL_ATTR_LOGIN_TIMEOUT, 30usize as *mut c_void, 0),
            SQL_SUCCESS
        );
        let mut login_timeout: u32 = 0;
        assert_eq!(
            get_connect_attr_w(
                dbc,
                SQL_ATTR_LOGIN_TIMEOUT,
                std::ptr::addr_of_mut!(login_timeout).cast(),
                4,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(login_timeout, 30);
        assert_eq!(
            set_connect_attr_w(dbc, SQL_ATTR_CONNECTION_TIMEOUT, 15usize as *mut c_void, 0,),
            SQL_SUCCESS
        );
        let mut connection_timeout: u32 = 0;
        assert_eq!(
            get_connect_attr_w(
                dbc,
                SQL_ATTR_CONNECTION_TIMEOUT,
                std::ptr::addr_of_mut!(connection_timeout).cast(),
                4,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(connection_timeout, 15);
        // Quiet mode is a pointer-width attribute.
        assert_eq!(
            set_connect_attr_w(dbc, SQL_ATTR_QUIET_MODE, 0x1234usize as *mut c_void, 0),
            SQL_SUCCESS
        );
        let mut quiet_mode: usize = 0;
        assert_eq!(
            get_connect_attr_w(
                dbc,
                SQL_ATTR_QUIET_MODE,
                std::ptr::addr_of_mut!(quiet_mode).cast(),
                std::mem::size_of::<usize>() as i32,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(quiet_mode, 0x1234);

        // Connect, then allocate a statement for the later sections.
        let mut input = b"DSN=mock;\0".to_vec();
        let mut output = [0u8; 128];
        let mut output_length: i16 = 0;
        assert_eq!(
            driver_connect(
                dbc,
                std::ptr::null_mut(),
                input.as_mut_ptr(),
                -3,
                output.as_mut_ptr(),
                output.len() as i16,
                &mut output_length,
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut stmt), SQL_SUCCESS);

        // Step 2: the catalog length is bytes. `"catalog"` is seven ASCII
        // units, i.e. 14 bytes; a unit reading would consume 14 units.
        let mut ascii_catalog = wide("catalog");
        assert_eq!(
            set_connect_attr_w(
                dbc,
                SQL_ATTR_CURRENT_CATALOG,
                ascii_catalog.as_mut_ptr().cast(),
                14,
            ),
            SQL_SUCCESS
        );
        let mut catalog_output = [0xFFFFu16; 16];
        let mut catalog_length: i32 = -1;
        assert_eq!(
            get_connect_attr_w(
                dbc,
                SQL_ATTR_CURRENT_CATALOG,
                catalog_output.as_mut_ptr().cast(),
                32,
                &mut catalog_length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(catalog_length, 14);
        assert_eq!(&catalog_output[..8], wide("catalog").as_slice());

        // Step 3: non-ASCII round-trips byte-for-byte. `"数据库"` is three
        // units (six bytes); `"a😀b"` is four units (eight bytes).
        let mut cjk_catalog = wide("数据库");
        assert_eq!(
            set_connect_attr_w(
                dbc,
                SQL_ATTR_CURRENT_CATALOG,
                cjk_catalog.as_mut_ptr().cast(),
                6,
            ),
            SQL_SUCCESS
        );
        catalog_output = [0xFFFFu16; 16];
        assert_eq!(
            get_connect_attr_w(
                dbc,
                SQL_ATTR_CURRENT_CATALOG,
                catalog_output.as_mut_ptr().cast(),
                16,
                &mut catalog_length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(catalog_length, 6);
        assert_eq!(&catalog_output[..4], wide("数据库").as_slice());

        let mut emoji_catalog = wide("a😀b");
        assert_eq!(
            set_connect_attr_w(
                dbc,
                SQL_ATTR_CURRENT_CATALOG,
                emoji_catalog.as_mut_ptr().cast(),
                8,
            ),
            SQL_SUCCESS
        );
        catalog_output = [0xFFFFu16; 16];
        assert_eq!(
            get_connect_attr_w(
                dbc,
                SQL_ATTR_CURRENT_CATALOG,
                catalog_output.as_mut_ptr().cast(),
                16,
                &mut catalog_length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(catalog_length, 8);
        assert_eq!(&catalog_output[..5], wide("a😀b").as_slice());

        // Step 4: an attribute never set returns SQL_NO_DATA and writes
        // nothing. A second, fresh DBC has no recorded catalog.
        let mut fresh_dbc: SqlHandle = std::ptr::null_mut();
        assert_eq!(alloc(SQL_HANDLE_DBC, env, &mut fresh_dbc), SQL_SUCCESS);
        let mut untouched = [0xABCDu16; 8];
        let mut untouched_length: i32 = -1;
        assert_eq!(
            get_connect_attr_w(
                fresh_dbc,
                SQL_ATTR_CURRENT_CATALOG,
                untouched.as_mut_ptr().cast(),
                16,
                &mut untouched_length,
            ),
            SQL_NO_DATA
        );
        assert!(untouched.iter().all(|&unit| unit == 0xABCD));
        assert_eq!(untouched_length, -1);
        assert_eq!(free(SQL_HANDLE_DBC, fresh_dbc), SQL_SUCCESS);

        // Step 5: a null catalog pointer is HY009; any other negative byte
        // length is HY090. The recorded catalog is unchanged.
        assert_eq!(
            set_connect_attr_w(dbc, SQL_ATTR_CURRENT_CATALOG, std::ptr::null_mut(), 0),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            *b"HY009"
        );
        let mut short_catalog = wide("x");
        assert_eq!(
            set_connect_attr_w(
                dbc,
                SQL_ATTR_CURRENT_CATALOG,
                short_catalog.as_mut_ptr().cast(),
                -5,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            *b"HY090"
        );
        catalog_output = [0xFFFFu16; 16];
        assert_eq!(
            get_connect_attr_w(
                dbc,
                SQL_ATTR_CURRENT_CATALOG,
                catalog_output.as_mut_ptr().cast(),
                16,
                &mut catalog_length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(catalog_length, 8);
        assert_eq!(&catalog_output[..5], wide("a😀b").as_slice());

        // Step 6: an odd byte count is HY090 (documented reference gap).
        assert_eq!(
            set_connect_attr_w(
                dbc,
                SQL_ATTR_CURRENT_CATALOG,
                ascii_catalog.as_mut_ptr().cast(),
                3,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            *b"HY090"
        );

        // Step 7: an even truncation keeps `BufferLength - 2` bytes of whole
        // units and reports the untruncated byte count with 01004.
        let mut abcdef = wide("abcdef");
        assert_eq!(
            set_connect_attr_w(
                dbc,
                SQL_ATTR_CURRENT_CATALOG,
                abcdef.as_mut_ptr().cast(),
                12,
            ),
            SQL_SUCCESS
        );
        let mut truncation = [0xFFFFu16; 8];
        assert_eq!(
            get_connect_attr_w(
                dbc,
                SQL_ATTR_CURRENT_CATALOG,
                truncation.as_mut_ptr().cast(),
                6,
                &mut catalog_length,
            ),
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            *b"01004"
        );
        assert_eq!(catalog_length, 12);
        assert_eq!(&truncation[..3], &[b'a' as u16, b'b' as u16, 0]);

        // Step 8: pair-safe truncation drops the split high surrogate.
        assert_eq!(
            set_connect_attr_w(
                dbc,
                SQL_ATTR_CURRENT_CATALOG,
                emoji_catalog.as_mut_ptr().cast(),
                8,
            ),
            SQL_SUCCESS
        );
        truncation = [0xFFFFu16; 8];
        assert_eq!(
            get_connect_attr_w(
                dbc,
                SQL_ATTR_CURRENT_CATALOG,
                truncation.as_mut_ptr().cast(),
                6,
                &mut catalog_length,
            ),
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            *b"01004"
        );
        assert_eq!(catalog_length, 8);
        assert_eq!(&truncation[..3], &[b'a' as u16, 0, 0xFFFF]);

        // Step 9: an exact fit copies every unit and succeeds.
        let mut abc = wide("abc");
        assert_eq!(
            set_connect_attr_w(dbc, SQL_ATTR_CURRENT_CATALOG, abc.as_mut_ptr().cast(), 6,),
            SQL_SUCCESS
        );
        let mut exact = [0xFFFFu16; 8];
        assert_eq!(
            get_connect_attr_w(
                dbc,
                SQL_ATTR_CURRENT_CATALOG,
                exact.as_mut_ptr().cast(),
                8,
                &mut catalog_length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(catalog_length, 6);
        assert_eq!(&exact[..4], wide("abc").as_slice());

        // Step 10: an odd buffer is HY090 with nothing written; a zero buffer
        // writes no text but still reports the length.
        let mut odd_buffer = [0xABCDu16; 8];
        catalog_length = -7;
        assert_eq!(
            get_connect_attr_w(
                dbc,
                SQL_ATTR_CURRENT_CATALOG,
                odd_buffer.as_mut_ptr().cast(),
                5,
                &mut catalog_length,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            *b"HY090"
        );
        assert!(odd_buffer.iter().all(|&unit| unit == 0xABCD));
        assert_eq!(catalog_length, -7);
        let mut zero_buffer = [0xABCDu16; 4];
        catalog_length = -7;
        assert_eq!(
            get_connect_attr_w(
                dbc,
                SQL_ATTR_CURRENT_CATALOG,
                zero_buffer.as_mut_ptr().cast(),
                0,
                &mut catalog_length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(catalog_length, 6);
        assert!(zero_buffer.iter().all(|&unit| unit == 0xABCD));

        // Step 11: a null output pointer writes no text but reports the
        // length after the buffer-length check.
        catalog_length = -7;
        assert_eq!(
            get_connect_attr_w(
                dbc,
                SQL_ATTR_CURRENT_CATALOG,
                std::ptr::null_mut(),
                0,
                &mut catalog_length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(catalog_length, 6);

        // Step 12: integer attributes ignore BufferLength, including -7.
        let mut wide_access_mode: u32 = 0;
        assert_eq!(
            get_connect_attr_w(
                dbc,
                SQL_ATTR_ACCESS_MODE,
                std::ptr::addr_of_mut!(wide_access_mode).cast(),
                -7,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(wide_access_mode, SQL_MODE_READ_ONLY as u32);
        assert_eq!(
            set_stmt_attr_w(stmt, SQL_ATTR_MAX_ROWS, 3usize as *mut c_void, 0),
            SQL_SUCCESS
        );
        let mut max_rows: usize = 0;
        assert_eq!(
            get_stmt_attr_w(
                stmt,
                SQL_ATTR_MAX_ROWS,
                std::ptr::addr_of_mut!(max_rows).cast(),
                -7,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(max_rows, 3);

        // Step 13: the connection error map is shared with ANSI.
        assert_eq!(
            set_connect_attr_w(dbc, SQL_ATTR_ACCESS_MODE, 99usize as *mut c_void, 0,),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            *b"HY024"
        );
        assert_eq!(
            set_connect_attr_w(
                dbc,
                SQL_ATTR_METADATA_ID,
                SQL_METADATA_ID_ON as *mut c_void,
                0,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            *b"HYC00"
        );
        assert_eq!(
            set_connect_attr_w(dbc, 0x7FFF, std::ptr::null_mut(), 0),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            *b"HY092"
        );
        assert_eq!(
            set_connect_attr_w(dbc, SQL_ATTR_AUTO_IPD, std::ptr::null_mut(), 0),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            *b"HY092"
        );

        // Step 14: statement set/get and the error map.
        assert_eq!(
            set_stmt_attr_w(stmt, SQL_ATTR_MAX_ROWS, 3usize as *mut c_void, 0),
            SQL_SUCCESS
        );
        max_rows = 0;
        assert_eq!(
            get_stmt_attr_w(
                stmt,
                SQL_ATTR_MAX_ROWS,
                std::ptr::addr_of_mut!(max_rows).cast(),
                std::mem::size_of::<usize>() as i32,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(max_rows, 3);
        assert_eq!(
            set_stmt_attr_w(stmt, SQL_ATTR_ROW_ARRAY_SIZE, std::ptr::null_mut(), 0),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY024"
        );
        assert_eq!(
            set_stmt_attr_w(stmt, SQL_ATTR_ROW_ARRAY_SIZE, 2usize as *mut c_void, 0),
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"01S02"
        );
        let mut row_array_size: usize = 0;
        assert_eq!(
            get_stmt_attr_w(
                stmt,
                SQL_ATTR_ROW_ARRAY_SIZE,
                std::ptr::addr_of_mut!(row_array_size).cast(),
                std::mem::size_of::<usize>() as i32,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(row_array_size, 1);
        assert_eq!(
            set_stmt_attr_w(stmt, SQL_ATTR_QUERY_TIMEOUT, 5usize as *mut c_void, 0),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HYC00"
        );
        assert_eq!(
            set_stmt_attr_w(stmt, 0x7FFF, std::ptr::null_mut(), 0),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY092"
        );
        assert_eq!(
            set_stmt_attr_w(stmt, SQL_ATTR_ROW_NUMBER, 2usize as *mut c_void, 0),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY092"
        );

        // Step 15: an open cursor makes the four cursor-shaping sets and a
        // catalog set 24000, and the cursor is untouched.
        let mut query = b"select customer_id, name from customers order by customer_id\0".to_vec();
        assert_eq!(exec_direct(stmt, query.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(
            set_stmt_attr_w(stmt, SQL_ATTR_CURSOR_TYPE, std::ptr::null_mut(), 0),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"24000"
        );
        assert_eq!(
            set_connect_attr_w(
                dbc,
                SQL_ATTR_CURRENT_CATALOG,
                ascii_catalog.as_mut_ptr().cast(),
                14,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            *b"24000"
        );
        let mut column_count: i16 = -1;
        assert_eq!(num_result_cols(stmt, &mut column_count), SQL_SUCCESS);
        assert_eq!(column_count, 2);
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);

        // Step 16: a prepared statement makes the cursor-shaping sets HY011,
        // and packet size is HY011 after the connection opens.
        let mut prepare_text = b"select customer_id from customers order by customer_id\0".to_vec();
        assert_eq!(prepare(stmt, prepare_text.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(
            set_stmt_attr_w(stmt, SQL_ATTR_CONCURRENCY, std::ptr::null_mut(), 0),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY011"
        );
        assert_eq!(
            set_connect_attr_w(dbc, SQL_ATTR_PACKET_SIZE, std::ptr::null_mut(), 0),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            *b"HY011"
        );

        // Step 17: the ANSI forms produce the same ASCII catalog and integer
        // results.
        let mut parity_catalog = b"parity\0".to_vec();
        assert_eq!(
            set_connect_attr(
                dbc,
                SQL_ATTR_CURRENT_CATALOG,
                parity_catalog.as_mut_ptr().cast(),
                -3,
            ),
            SQL_SUCCESS
        );
        let mut ansi_buffer = [0u8; 16];
        let mut ansi_length: i32 = 0;
        assert_eq!(
            get_connect_attr(
                dbc,
                SQL_ATTR_CURRENT_CATALOG,
                ansi_buffer.as_mut_ptr().cast(),
                16,
                &mut ansi_length,
            ),
            SQL_SUCCESS
        );
        let mut wide_buffer = [0xFFFFu16; 16];
        let mut wide_length: i32 = 0;
        assert_eq!(
            get_connect_attr_w(
                dbc,
                SQL_ATTR_CURRENT_CATALOG,
                wide_buffer.as_mut_ptr().cast(),
                32,
                &mut wide_length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(ansi_length, 6);
        // UTF-16LE: six units, twelve bytes.
        assert_eq!(wide_length, 12);
        assert_eq!(&ansi_buffer[..7], b"parity\0");
        assert_eq!(&wide_buffer[..7], wide("parity").as_slice());
        let mut ansi_access: u32 = 0;
        assert_eq!(
            get_connect_attr(
                dbc,
                SQL_ATTR_ACCESS_MODE,
                std::ptr::addr_of_mut!(ansi_access).cast(),
                4,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(ansi_access, wide_access_mode);

        // Step 18: the wide symbols share their ANSI function ids.
        for function_id in [1007u16, 1014, 1016, 1020] {
            let mut supported: u16 = 0;
            assert_eq!(get_functions(dbc, function_id, &mut supported), SQL_SUCCESS);
            assert_eq!(supported, SQL_TRUE);
        }

        // Step 19: invalid handles. Null and a DBC token used as a statement
        // handle are SQL_INVALID_HANDLE.
        assert_eq!(
            set_connect_attr_w(
                std::ptr::null_mut(),
                SQL_ATTR_ACCESS_MODE,
                SQL_MODE_READ_ONLY as *mut c_void,
                0,
            ),
            SQL_INVALID_HANDLE
        );
        assert_eq!(
            get_connect_attr_w(
                std::ptr::null_mut(),
                SQL_ATTR_ACCESS_MODE,
                std::ptr::null_mut(),
                4,
                std::ptr::null_mut(),
            ),
            SQL_INVALID_HANDLE
        );
        assert_eq!(
            set_stmt_attr_w(
                std::ptr::null_mut(),
                SQL_ATTR_MAX_ROWS,
                std::ptr::null_mut(),
                0,
            ),
            SQL_INVALID_HANDLE
        );
        assert_eq!(
            get_stmt_attr_w(
                std::ptr::null_mut(),
                SQL_ATTR_MAX_ROWS,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
            ),
            SQL_INVALID_HANDLE
        );
        assert_eq!(
            set_stmt_attr_w(dbc, SQL_ATTR_MAX_ROWS, std::ptr::null_mut(), 0),
            SQL_INVALID_HANDLE
        );
        assert_eq!(
            get_stmt_attr_w(
                dbc,
                SQL_ATTR_MAX_ROWS,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
            ),
            SQL_INVALID_HANDLE
        );

        // A freed statement and a statement behind a disconnected connection
        // are both invalid; the connection forms still work after disconnect.
        let mut second_stmt: SqlHandle = std::ptr::null_mut();
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut second_stmt), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
        assert_eq!(
            set_stmt_attr_w(stmt, SQL_ATTR_MAX_ROWS, std::ptr::null_mut(), 0),
            SQL_INVALID_HANDLE
        );
        assert_eq!(
            get_stmt_attr_w(
                stmt,
                SQL_ATTR_MAX_ROWS,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
            ),
            SQL_INVALID_HANDLE
        );
        assert_eq!(disconnect(dbc), SQL_SUCCESS);
        assert_eq!(
            set_stmt_attr_w(second_stmt, SQL_ATTR_MAX_ROWS, std::ptr::null_mut(), 0),
            SQL_INVALID_HANDLE
        );
        assert_eq!(
            get_stmt_attr_w(
                second_stmt,
                SQL_ATTR_MAX_ROWS,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
            ),
            SQL_INVALID_HANDLE
        );
        let mut disconnected_access: u32 = 0;
        assert_eq!(
            get_connect_attr_w(
                dbc,
                SQL_ATTR_ACCESS_MODE,
                std::ptr::addr_of_mut!(disconnected_access).cast(),
                4,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(disconnected_access, SQL_MODE_READ_ONLY as u32);
        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(
            set_connect_attr_w(dbc, SQL_ATTR_ACCESS_MODE, std::ptr::null_mut(), 0),
            SQL_INVALID_HANDLE
        );
        assert_eq!(
            get_connect_attr_w(
                dbc,
                SQL_ATTR_ACCESS_MODE,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
            ),
            SQL_INVALID_HANDLE
        );
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }

    env_guard.remove("FLEX_ODBC_CONFIG");
}

/// `SQLGetDiagRecW` through the real DLL: UTF-16LE state and message, `SQLWCHAR`
/// unit counts, pair-safe truncation, and ANSI parity. No record is posted by
/// the wide read itself.
#[test]
fn get_diag_rec_w_through_the_dll() {
    let mock = mock_sidecar_path();
    assert!(
        mock.is_file(),
        "mock sidecar is not built at {}; run `cargo build -p flex-odbc-test-harness`",
        mock.display()
    );

    let temp = tempfile::tempdir().expect("tempdir");
    let config = temp.path().join("driver.properties");
    std::fs::write(
        &config,
        format!(
            "implementation.cmd=\"{}\"\nprotocol.type=protobuf\nipc.mode=pipe\n",
            mock.display()
        ),
    )
    .expect("write driver.properties");

    // SAFETY: the config-using tests are serialized by CONFIG_ENV_LOCK.
    let _env_lock = CONFIG_ENV_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let env_guard = EnvGuard::new();
    env_guard.set("FLEX_ODBC_CONFIG", &config);
    // The sidecar reads these at spawn, before SQLAllocHandle(ENV).
    env_guard.set("MOCK_SIDECAR_SQLSTATE", "42S02");
    env_guard.set("MOCK_SIDECAR_MESSAGE", "ab😀cd");

    let library = library();

    // SAFETY: symbols resolved with the signatures the driver exports.
    let alloc: Symbol<'_, AllocHandleFn> =
        unsafe { library.get(b"SQLAllocHandle\0") }.expect("SQLAllocHandle");
    let free: Symbol<'_, FreeHandleFn> =
        unsafe { library.get(b"SQLFreeHandle\0") }.expect("SQLFreeHandle");
    let set_env_attr: Symbol<'_, SetEnvAttrFn> =
        unsafe { library.get(b"SQLSetEnvAttr\0") }.expect("SQLSetEnvAttr");
    let set_stmt_attr: Symbol<'_, SetAttrFn> =
        unsafe { library.get(b"SQLSetStmtAttr\0") }.expect("SQLSetStmtAttr");
    let get_diag_rec: Symbol<'_, GetDiagRecFn> =
        unsafe { library.get(b"SQLGetDiagRec\0") }.expect("SQLGetDiagRec");
    let get_diag_rec_w: Symbol<'_, GetDiagRecWFn> =
        unsafe { library.get(b"SQLGetDiagRecW\0") }.expect("SQLGetDiagRecW");
    let driver_connect: Symbol<'_, DriverConnectFn> =
        unsafe { library.get(b"SQLDriverConnect\0") }.expect("SQLDriverConnect");
    let exec_direct: Symbol<'_, ExecDirectFn> =
        unsafe { library.get(b"SQLExecDirect\0") }.expect("SQLExecDirect");
    let exec_direct_w: Symbol<'_, ExecDirectWFn> =
        unsafe { library.get(b"SQLExecDirectW\0") }.expect("SQLExecDirectW");

    let mut env: SqlHandle = std::ptr::null_mut();
    let mut dbc: SqlHandle = std::ptr::null_mut();
    let mut stmt: SqlHandle = std::ptr::null_mut();

    // SAFETY: the driver owns whatever it allocates and we free it below.
    unsafe {
        // Setup: the ENV becomes usable, then a bad ODBC version records HY024
        // before any DBC exists, so the set-too-late HY010 rule cannot interfere.
        assert_eq!(
            alloc(SQL_HANDLE_ENV, std::ptr::null_mut(), &mut env),
            SQL_SUCCESS
        );
        assert_eq!(
            set_env_attr(env, SQL_ATTR_ODBC_VERSION, 3usize as *mut c_void, 0),
            SQL_SUCCESS
        );
        assert_eq!(
            set_env_attr(env, SQL_ATTR_ODBC_VERSION, 99usize as *mut c_void, 0),
            SQL_ERROR
        );

        // Step 12a: the ENV HY024 record is readable through the wide form.
        let mut state = [0xFFFFu16; 6];
        let mut native_error: i32 = -1;
        let mut message = [0u16; 64];
        let mut length: i16 = -1;
        assert_eq!(
            get_diag_rec_w(
                SQL_HANDLE_ENV,
                env,
                1,
                state.as_mut_ptr(),
                &mut native_error,
                message.as_mut_ptr(),
                message.len() as i16,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(
            state,
            [
                b'H' as u16,
                b'Y' as u16,
                b'0' as u16,
                b'2' as u16,
                b'4' as u16,
                0
            ]
        );

        // Setup: failure to allocate a STMT before connect records 08003 on the
        // DBC, read through the wide form (step 12b).
        assert_eq!(alloc(SQL_HANDLE_DBC, env, &mut dbc), SQL_SUCCESS);
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut stmt), SQL_ERROR);
        assert!(stmt.is_null());
        let mut dbc_state = [0xFFFFu16; 6];
        assert_eq!(
            get_diag_rec_w(
                SQL_HANDLE_DBC,
                dbc,
                1,
                dbc_state.as_mut_ptr(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(
            dbc_state,
            [
                b'0' as u16,
                b'8' as u16,
                b'0' as u16,
                b'0' as u16,
                b'3' as u16,
                0
            ]
        );

        // Connect and allocate the statement for the remaining assertions.
        let mut connect_text = b"DSN=mock;\0".to_vec();
        let mut connect_output = [0u8; 128];
        let mut connect_output_length: i16 = 0;
        assert_eq!(
            driver_connect(
                dbc,
                std::ptr::null_mut(),
                connect_text.as_mut_ptr(),
                -3,
                connect_output.as_mut_ptr(),
                connect_output.len() as i16,
                &mut connect_output_length,
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut stmt), SQL_SUCCESS);

        // Step 1: an unknown statement attribute records HY092; the wide read
        // returns five units plus NUL, the UTF-16 host message, native 0, and
        // the full unit count.
        assert_eq!(
            set_stmt_attr(stmt, 1234, std::ptr::null_mut(), 0),
            SQL_ERROR
        );
        let hy092 = "Invalid attribute/option identifier: 1234";
        let hy092_units: Vec<u16> = hy092.encode_utf16().collect();
        let mut state = [0xFFFFu16; 6];
        let mut native_error: i32 = -1;
        let mut message = [0u16; 64];
        let mut length: i16 = -1;
        assert_eq!(
            get_diag_rec_w(
                SQL_HANDLE_STMT,
                stmt,
                1,
                state.as_mut_ptr(),
                &mut native_error,
                message.as_mut_ptr(),
                message.len() as i16,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(
            state,
            [
                b'H' as u16,
                b'Y' as u16,
                b'0' as u16,
                b'9' as u16,
                b'2' as u16,
                0
            ]
        );
        assert_eq!(native_error, 0);
        assert_eq!(&message[..hy092_units.len()], hy092_units.as_slice());
        assert_eq!(message[hy092_units.len()], 0);
        assert_eq!(length, hy092_units.len() as i16);

        // Step 2: BufferLength 8 keeps 7 units plus NUL and warns with the full
        // count. The truncation adds no record: RecNumber 2 is SQL_NO_DATA, and
        // record 1 is still readable.
        let mut truncated = [0xFFFFu16; 8];
        let mut length: i16 = -1;
        assert_eq!(
            get_diag_rec_w(
                SQL_HANDLE_STMT,
                stmt,
                1,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                truncated.as_mut_ptr(),
                truncated.len() as i16,
                &mut length,
            ),
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(&truncated[..7], &hy092_units[..7]);
        assert_eq!(truncated[7], 0);
        assert_eq!(length, hy092_units.len() as i16);

        let mut missing_state = [0xFFFFu16; 6];
        let mut missing_native: i32 = -1;
        let mut missing_message = [0xFFFFu16; 8];
        let mut missing_length: i16 = -7;
        assert_eq!(
            get_diag_rec_w(
                SQL_HANDLE_STMT,
                stmt,
                2,
                missing_state.as_mut_ptr(),
                &mut missing_native,
                missing_message.as_mut_ptr(),
                missing_message.len() as i16,
                &mut missing_length,
            ),
            SQL_NO_DATA
        );
        assert_eq!(missing_state, [0xFFFFu16; 6]);
        assert_eq!(missing_native, -1);
        assert_eq!(missing_message, [0xFFFFu16; 8]);
        assert_eq!(missing_length, -7);
        assert_eq!(
            get_diag_rec_w(
                SQL_HANDLE_STMT,
                stmt,
                1,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                message.as_mut_ptr(),
                message.len() as i16,
                &mut length,
            ),
            SQL_SUCCESS
        );

        // Step 6: a negative BufferLength is SQL_ERROR after the state and
        // native error are written; TextLengthPtr keeps its sentinel.
        let mut state = [0xFFFFu16; 6];
        let mut native_error: i32 = -1;
        let mut untouched = [0xFFFFu16; 8];
        let mut sentinel_length: i16 = -7;
        assert_eq!(
            get_diag_rec_w(
                SQL_HANDLE_STMT,
                stmt,
                1,
                state.as_mut_ptr(),
                &mut native_error,
                untouched.as_mut_ptr(),
                -1,
                &mut sentinel_length,
            ),
            SQL_ERROR
        );
        assert_eq!(
            state,
            [
                b'H' as u16,
                b'Y' as u16,
                b'0' as u16,
                b'9' as u16,
                b'2' as u16,
                0
            ]
        );
        assert_eq!(native_error, 0);
        assert_eq!(untouched, [0xFFFFu16; 8]);
        assert_eq!(sentinel_length, -7);

        // Step 13: the HY092 record read through ANSI and wide has the same
        // state and (ASCII) message text.
        let mut ansi_state = [0u8; 6];
        let mut ansi_native: i32 = -1;
        let mut ansi_message = [0u8; 64];
        let mut ansi_length: i16 = -1;
        assert_eq!(
            get_diag_rec(
                SQL_HANDLE_STMT,
                stmt,
                1,
                ansi_state.as_mut_ptr(),
                &mut ansi_native,
                ansi_message.as_mut_ptr(),
                ansi_message.len() as i16,
                &mut ansi_length,
            ),
            SQL_SUCCESS
        );
        let mut wide_state = [0xFFFFu16; 6];
        let mut wide_native: i32 = -1;
        let mut wide_message = [0u16; 64];
        let mut wide_length: i16 = -1;
        assert_eq!(
            get_diag_rec_w(
                SQL_HANDLE_STMT,
                stmt,
                1,
                wide_state.as_mut_ptr(),
                &mut wide_native,
                wide_message.as_mut_ptr(),
                wide_message.len() as i16,
                &mut wide_length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(wide_native, ansi_native);
        assert_eq!(wide_length, ansi_length);
        for index in 0..6 {
            assert_eq!(wide_state[index], u16::from(ansi_state[index]));
        }
        let ansi_units: Vec<u16> = ansi_message[..ansi_length as usize]
            .iter()
            .map(|byte| u16::from(*byte))
            .collect();
        assert_eq!(&wide_message[..wide_length as usize], ansi_units.as_slice());

        // Step 7: a null SQLExecDirect text records HY009.
        assert_eq!(exec_direct(stmt, std::ptr::null_mut(), -5), SQL_ERROR);
        let hy009 = "Invalid use of null pointer";
        let hy009_units: Vec<u16> = hy009.encode_utf16().collect();
        let mut state = [0xFFFFu16; 6];
        let mut native_error: i32 = -1;
        let mut message = [0u16; 64];
        let mut length: i16 = -1;
        assert_eq!(
            get_diag_rec_w(
                SQL_HANDLE_STMT,
                stmt,
                1,
                state.as_mut_ptr(),
                &mut native_error,
                message.as_mut_ptr(),
                message.len() as i16,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(
            state,
            [
                b'H' as u16,
                b'Y' as u16,
                b'0' as u16,
                b'0' as u16,
                b'9' as u16,
                0
            ]
        );
        assert_eq!(native_error, 0);
        assert_eq!(&message[..hy009_units.len()], hy009_units.as_slice());
        assert_eq!(message[hy009_units.len()], 0);
        assert_eq!(length, hy009_units.len() as i16);

        // Step 8: a FAIL query records 42S02 with the exact UTF-16 sidecar
        // message (`ab😀cd` is six units).
        let mut fail = wide("select 1 FAIL");
        assert_eq!(exec_direct_w(stmt, fail.as_mut_ptr(), -3), SQL_ERROR);
        let emoji_units: Vec<u16> = "ab😀cd".encode_utf16().collect();
        assert_eq!(emoji_units.len(), 6);
        let mut state = [0xFFFFu16; 6];
        let mut native_error: i32 = -1;
        let mut message = [0u16; 64];
        let mut length: i16 = -1;
        assert_eq!(
            get_diag_rec_w(
                SQL_HANDLE_STMT,
                stmt,
                1,
                state.as_mut_ptr(),
                &mut native_error,
                message.as_mut_ptr(),
                message.len() as i16,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(
            state,
            [
                b'4' as u16,
                b'2' as u16,
                b'S' as u16,
                b'0' as u16,
                b'2' as u16,
                0
            ]
        );
        assert_eq!(native_error, 0);
        assert_eq!(&message[..6], emoji_units.as_slice());
        assert_eq!(message[6], 0);
        assert_eq!(length, 6);

        // Step 3: BufferLength 4 would split the surrogate pair after `ab`; the
        // helper backs off to two units plus NUL and reports the full count.
        let mut pair = [0xFFFFu16; 4];
        let mut length: i16 = -1;
        assert_eq!(
            get_diag_rec_w(
                SQL_HANDLE_STMT,
                stmt,
                1,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                pair.as_mut_ptr(),
                pair.len() as i16,
                &mut length,
            ),
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(&pair[..3], &[b'a' as u16, b'b' as u16, 0]);
        assert_eq!(pair[3], 0xFFFF);
        assert_eq!(length, 6);

        // Step 4: BufferLength 1 writes only the NUL and warns.
        let mut tiny = [0xFFFFu16; 1];
        let mut length: i16 = -1;
        assert_eq!(
            get_diag_rec_w(
                SQL_HANDLE_STMT,
                stmt,
                1,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                tiny.as_mut_ptr(),
                1,
                &mut length,
            ),
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(tiny, [0]);
        assert_eq!(length, 6);

        // Step 5: BufferLength 0 leaves the buffer untouched, reports the full
        // count, and succeeds.
        let mut untouched = [0xFFFFu16; 4];
        let mut length: i16 = -1;
        assert_eq!(
            get_diag_rec_w(
                SQL_HANDLE_STMT,
                stmt,
                1,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                untouched.as_mut_ptr(),
                0,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(untouched, [0xFFFFu16; 4]);
        assert_eq!(length, 6);

        // Step 9: each null output is independently tolerated.
        let mut message = [0u16; 64];
        let mut length: i16 = -1;
        assert_eq!(
            get_diag_rec_w(
                SQL_HANDLE_STMT,
                stmt,
                1,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                message.as_mut_ptr(),
                message.len() as i16,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(&message[..6], emoji_units.as_slice());
        assert_eq!(length, 6);

        let mut length: i16 = -1;
        assert_eq!(
            get_diag_rec_w(
                SQL_HANDLE_STMT,
                stmt,
                1,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                64,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(length, 6);

        let mut message = [0u16; 64];
        assert_eq!(
            get_diag_rec_w(
                SQL_HANDLE_STMT,
                stmt,
                1,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                message.as_mut_ptr(),
                message.len() as i16,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(&message[..6], emoji_units.as_slice());
        assert_eq!(message[6], 0);

        let mut state = [0xFFFFu16; 6];
        assert_eq!(
            get_diag_rec_w(
                SQL_HANDLE_STMT,
                stmt,
                1,
                state.as_mut_ptr(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(
            state,
            [
                b'4' as u16,
                b'2' as u16,
                b'S' as u16,
                b'0' as u16,
                b'2' as u16,
                0
            ]
        );

        // Step 10: RecNumber 0 and -1 are SQL_ERROR with nothing written.
        for rec_number in [0i16, -1i16] {
            let mut state = [0xFFFFu16; 6];
            let mut native_error: i32 = -1;
            let mut message = [0xFFFFu16; 4];
            let mut length: i16 = -7;
            assert_eq!(
                get_diag_rec_w(
                    SQL_HANDLE_STMT,
                    stmt,
                    rec_number,
                    state.as_mut_ptr(),
                    &mut native_error,
                    message.as_mut_ptr(),
                    message.len() as i16,
                    &mut length,
                ),
                SQL_ERROR
            );
            assert_eq!(state, [0xFFFFu16; 6]);
            assert_eq!(native_error, -1);
            assert_eq!(message, [0xFFFFu16; 4]);
            assert_eq!(length, -7);
        }

        // Step 11: RecNumber 2 is SQL_NO_DATA with nothing written; record 1 is
        // still readable.
        let mut state = [0xFFFFu16; 6];
        let mut native_error: i32 = -1;
        let mut message = [0xFFFFu16; 4];
        let mut length: i16 = -7;
        assert_eq!(
            get_diag_rec_w(
                SQL_HANDLE_STMT,
                stmt,
                2,
                state.as_mut_ptr(),
                &mut native_error,
                message.as_mut_ptr(),
                message.len() as i16,
                &mut length,
            ),
            SQL_NO_DATA
        );
        assert_eq!(state, [0xFFFFu16; 6]);
        assert_eq!(native_error, -1);
        assert_eq!(message, [0xFFFFu16; 4]);
        assert_eq!(length, -7);
        let mut readable = [0xFFFFu16; 64];
        assert_eq!(
            get_diag_rec_w(
                SQL_HANDLE_STMT,
                stmt,
                1,
                state.as_mut_ptr(),
                &mut native_error,
                readable.as_mut_ptr(),
                readable.len() as i16,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(
            state,
            [
                b'4' as u16,
                b'2' as u16,
                b'S' as u16,
                b'0' as u16,
                b'2' as u16,
                0
            ]
        );
        assert_eq!(length, 6);

        // Step 14: the handle check precedes RecNumber; freed and mismatched
        // handles are SQL_INVALID_HANDLE with nothing written.
        let mut state = [0xFFFFu16; 6];
        assert_eq!(
            get_diag_rec_w(
                SQL_HANDLE_STMT,
                std::ptr::null_mut(),
                0,
                state.as_mut_ptr(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
            ),
            SQL_INVALID_HANDLE
        );
        assert_eq!(state, [0xFFFFu16; 6]);

        let mut freed_stmt: SqlHandle = std::ptr::null_mut();
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut freed_stmt), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_STMT, freed_stmt), SQL_SUCCESS);
        let mut state = [0xFFFFu16; 6];
        assert_eq!(
            get_diag_rec_w(
                SQL_HANDLE_STMT,
                freed_stmt,
                1,
                state.as_mut_ptr(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
            ),
            SQL_INVALID_HANDLE
        );
        assert_eq!(state, [0xFFFFu16; 6]);

        // An ENV token with the DBC handle type is a type mismatch.
        let mut state = [0xFFFFu16; 6];
        assert_eq!(
            get_diag_rec_w(
                SQL_HANDLE_DBC,
                env,
                1,
                state.as_mut_ptr(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
            ),
            SQL_INVALID_HANDLE
        );
        assert_eq!(state, [0xFFFFu16; 6]);

        assert_eq!(free(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }

    env_guard.remove("MOCK_SIDECAR_SQLSTATE");
    env_guard.remove("MOCK_SIDECAR_MESSAGE");
    env_guard.remove("FLEX_ODBC_CONFIG");
}

/// `SQLGetDiagFieldW` through the real DLL: UTF-16LE character fields whose
/// `BufferLength` and `StringLengthPtr` count **bytes**, header fields that
/// ignore `RecNumber`, pair-safe truncation, and no self-posted record.
#[test]
fn get_diag_field_w_through_the_dll() {
    let mock = mock_sidecar_path();
    assert!(
        mock.is_file(),
        "mock sidecar is not built at {}; run `cargo build -p flex-odbc-test-harness`",
        mock.display()
    );

    let temp = tempfile::tempdir().expect("tempdir");
    let config = temp.path().join("driver.properties");
    std::fs::write(
        &config,
        format!(
            "implementation.cmd=\"{}\"\nprotocol.type=protobuf\nipc.mode=pipe\n",
            mock.display()
        ),
    )
    .expect("write driver.properties");

    // SAFETY: the config-using tests are serialized by CONFIG_ENV_LOCK.
    let _env_lock = CONFIG_ENV_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let env_guard = EnvGuard::new();
    env_guard.set("FLEX_ODBC_CONFIG", &config);
    // The sidecar reads these at spawn, before SQLAllocHandle(ENV).
    env_guard.set("MOCK_SIDECAR_SQLSTATE", "42S02");
    env_guard.set("MOCK_SIDECAR_MESSAGE", "ab😀cd");

    let library = library();

    // SAFETY: symbols resolved with the signatures the driver exports.
    let alloc: Symbol<'_, AllocHandleFn> =
        unsafe { library.get(b"SQLAllocHandle\0") }.expect("SQLAllocHandle");
    let free: Symbol<'_, FreeHandleFn> =
        unsafe { library.get(b"SQLFreeHandle\0") }.expect("SQLFreeHandle");
    let set_env_attr: Symbol<'_, SetEnvAttrFn> =
        unsafe { library.get(b"SQLSetEnvAttr\0") }.expect("SQLSetEnvAttr");
    let set_stmt_attr: Symbol<'_, SetAttrFn> =
        unsafe { library.get(b"SQLSetStmtAttr\0") }.expect("SQLSetStmtAttr");
    let get_diag_rec: Symbol<'_, GetDiagRecFn> =
        unsafe { library.get(b"SQLGetDiagRec\0") }.expect("SQLGetDiagRec");
    let get_diag_field: Symbol<'_, GetDiagFieldFn> =
        unsafe { library.get(b"SQLGetDiagField\0") }.expect("SQLGetDiagField");
    let get_diag_field_w: Symbol<'_, GetDiagFieldFn> =
        unsafe { library.get(b"SQLGetDiagFieldW\0") }.expect("SQLGetDiagFieldW");
    let driver_connect: Symbol<'_, DriverConnectFn> =
        unsafe { library.get(b"SQLDriverConnect\0") }.expect("SQLDriverConnect");
    let exec_direct_w: Symbol<'_, ExecDirectWFn> =
        unsafe { library.get(b"SQLExecDirectW\0") }.expect("SQLExecDirectW");
    let disconnect: Symbol<'_, DisconnectFn> =
        unsafe { library.get(b"SQLDisconnect\0") }.expect("SQLDisconnect");

    let mut env: SqlHandle = std::ptr::null_mut();
    let mut dbc: SqlHandle = std::ptr::null_mut();
    let mut stmt: SqlHandle = std::ptr::null_mut();
    let mut desc: SqlHandle = std::ptr::null_mut();

    // SAFETY: the driver owns whatever it allocates and we free it below.
    unsafe {
        // Setup: the ENV becomes usable, then a bad ODBC version records HY024
        // before any DBC exists, so the set-too-late HY010 rule cannot interfere.
        assert_eq!(
            alloc(SQL_HANDLE_ENV, std::ptr::null_mut(), &mut env),
            SQL_SUCCESS
        );
        assert_eq!(
            set_env_attr(env, SQL_ATTR_ODBC_VERSION, 3usize as *mut c_void, 0),
            SQL_SUCCESS
        );
        assert_eq!(
            set_env_attr(env, SQL_ATTR_ODBC_VERSION, 99usize as *mut c_void, 0),
            SQL_ERROR
        );

        // Step 1: the ENV HY024 record through every implemented field.
        let mut number: i32 = -1;
        assert_eq!(
            get_diag_field_w(
                SQL_HANDLE_ENV,
                env,
                0,
                SQL_DIAG_NUMBER,
                (&mut number as *mut i32).cast(),
                -1,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(number, 1);

        let mut return_code: i16 = -1;
        assert_eq!(
            get_diag_field_w(
                SQL_HANDLE_ENV,
                env,
                0,
                SQL_DIAG_RETURNCODE,
                (&mut return_code as *mut i16).cast(),
                7,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(return_code, SQL_ERROR);

        let mut state = [0xFFFFu16; 6];
        let mut length: i16 = -7;
        assert_eq!(
            get_diag_field_w(
                SQL_HANDLE_ENV,
                env,
                1,
                SQL_DIAG_SQLSTATE,
                state.as_mut_ptr().cast(),
                12,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(
            state,
            [
                b'H' as u16,
                b'Y' as u16,
                b'0' as u16,
                b'2' as u16,
                b'4' as u16,
                0
            ]
        );
        assert_eq!(length, 10);

        let env_message = wide("Invalid value 99 for SQL_ATTR_ODBC_VERSION");
        assert_eq!(env_message.len(), 43);
        let mut message = [0xFFFFu16; 64];
        let mut length: i16 = -7;
        assert_eq!(
            get_diag_field_w(
                SQL_HANDLE_ENV,
                env,
                1,
                SQL_DIAG_MESSAGE_TEXT,
                message.as_mut_ptr().cast(),
                128,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(&message[..env_message.len()], env_message.as_slice());
        assert_eq!(length, 84);

        let mut native_error: i32 = -1;
        assert_eq!(
            get_diag_field_w(
                SQL_HANDLE_ENV,
                env,
                1,
                SQL_DIAG_NATIVE,
                (&mut native_error as *mut i32).cast(),
                -1,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(native_error, 0);

        // Allocating the DBC clears the ENV records.
        assert_eq!(alloc(SQL_HANDLE_DBC, env, &mut dbc), SQL_SUCCESS);
        let mut number: i32 = -1;
        assert_eq!(
            get_diag_field_w(
                SQL_HANDLE_ENV,
                env,
                0,
                SQL_DIAG_NUMBER,
                (&mut number as *mut i32).cast(),
                -1,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(number, 0);
        let mut return_code: i16 = -1;
        assert_eq!(
            get_diag_field_w(
                SQL_HANDLE_ENV,
                env,
                0,
                SQL_DIAG_RETURNCODE,
                (&mut return_code as *mut i16).cast(),
                -1,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(return_code, SQL_SUCCESS);

        // Step 2: failure to allocate a STMT before connect records 08003 on
        // the DBC.
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut stmt), SQL_ERROR);
        assert!(stmt.is_null());

        let mut number: i32 = -1;
        assert_eq!(
            get_diag_field_w(
                SQL_HANDLE_DBC,
                dbc,
                0,
                SQL_DIAG_NUMBER,
                (&mut number as *mut i32).cast(),
                -1,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(number, 1);
        let mut return_code: i16 = -1;
        assert_eq!(
            get_diag_field_w(
                SQL_HANDLE_DBC,
                dbc,
                0,
                SQL_DIAG_RETURNCODE,
                (&mut return_code as *mut i16).cast(),
                -1,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(return_code, SQL_ERROR);

        let mut state = [0xFFFFu16; 6];
        let mut length: i16 = -7;
        assert_eq!(
            get_diag_field_w(
                SQL_HANDLE_DBC,
                dbc,
                1,
                SQL_DIAG_SQLSTATE,
                state.as_mut_ptr().cast(),
                12,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(
            state,
            [
                b'0' as u16,
                b'8' as u16,
                b'0' as u16,
                b'0' as u16,
                b'3' as u16,
                0
            ]
        );
        assert_eq!(length, 10);

        let dbc_message = wide("Connection not open");
        let mut message = [0xFFFFu16; 64];
        let mut length: i16 = -7;
        assert_eq!(
            get_diag_field_w(
                SQL_HANDLE_DBC,
                dbc,
                1,
                SQL_DIAG_MESSAGE_TEXT,
                message.as_mut_ptr().cast(),
                128,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(&message[..dbc_message.len()], dbc_message.as_slice());
        assert_eq!(length, 38);

        let mut native_error: i32 = -1;
        assert_eq!(
            get_diag_field_w(
                SQL_HANDLE_DBC,
                dbc,
                1,
                SQL_DIAG_NATIVE,
                (&mut native_error as *mut i32).cast(),
                -1,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(native_error, 0);

        // Connect and allocate the live statement and descriptor.
        let mut connect_text = b"DSN=mock;\0".to_vec();
        let mut connect_output = [0u8; 128];
        let mut connect_output_length: i16 = 0;
        assert_eq!(
            driver_connect(
                dbc,
                std::ptr::null_mut(),
                connect_text.as_mut_ptr(),
                -3,
                connect_output.as_mut_ptr(),
                connect_output.len() as i16,
                &mut connect_output_length,
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut stmt), SQL_SUCCESS);
        assert_eq!(alloc(SQL_HANDLE_DESC, dbc, &mut desc), SQL_SUCCESS);

        // Step 3: the fresh STMT and DESC report no records.
        for handle_type in [SQL_HANDLE_STMT, SQL_HANDLE_DESC] {
            let handle = if handle_type == SQL_HANDLE_STMT {
                stmt
            } else {
                desc
            };
            let mut number: i32 = -1;
            assert_eq!(
                get_diag_field_w(
                    handle_type,
                    handle,
                    0,
                    SQL_DIAG_NUMBER,
                    (&mut number as *mut i32).cast(),
                    -1,
                    std::ptr::null_mut(),
                ),
                SQL_SUCCESS
            );
            assert_eq!(number, 0);
            let mut return_code: i16 = -1;
            assert_eq!(
                get_diag_field_w(
                    handle_type,
                    handle,
                    0,
                    SQL_DIAG_RETURNCODE,
                    (&mut return_code as *mut i16).cast(),
                    -1,
                    std::ptr::null_mut(),
                ),
                SQL_SUCCESS
            );
            assert_eq!(return_code, SQL_SUCCESS);
        }

        // A record field on a handle with no records is SQL_NO_DATA.
        let mut state = [0xFFFFu16; 6];
        let mut length: i16 = -7;
        assert_eq!(
            get_diag_field_w(
                SQL_HANDLE_STMT,
                stmt,
                1,
                SQL_DIAG_SQLSTATE,
                state.as_mut_ptr().cast(),
                12,
                &mut length,
            ),
            SQL_NO_DATA
        );
        assert_eq!(state, [0xFFFFu16; 6]);
        assert_eq!(length, -7);

        // Step 3b: a warning-only success records SQL_SUCCESS_WITH_INFO, not
        // SQL_ERROR. A substituted row-array size warns 01S02.
        assert_eq!(
            set_stmt_attr(stmt, SQL_ATTR_ROW_ARRAY_SIZE, 2usize as *mut c_void, 0),
            SQL_SUCCESS_WITH_INFO
        );
        let mut return_code: i16 = -1;
        assert_eq!(
            get_diag_field(
                SQL_HANDLE_STMT,
                stmt,
                0,
                SQL_DIAG_RETURNCODE,
                (&mut return_code as *mut i16).cast(),
                -1,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(return_code, SQL_SUCCESS_WITH_INFO);
        let mut return_code: i16 = -1;
        assert_eq!(
            get_diag_field_w(
                SQL_HANDLE_STMT,
                stmt,
                0,
                SQL_DIAG_RETURNCODE,
                (&mut return_code as *mut i16).cast(),
                -1,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(return_code, SQL_SUCCESS_WITH_INFO);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"01S02"
        );

        // Step 4: an unknown statement attribute records HY092.
        assert_eq!(
            set_stmt_attr(stmt, 1234, std::ptr::null_mut(), 0),
            SQL_ERROR
        );

        // Step 4: the state is five units plus NUL and reports ten bytes, not
        // five units.
        for buffer_length in [12i16, 20] {
            let mut state = [0xFFFFu16; 6];
            let mut length: i16 = -7;
            assert_eq!(
                get_diag_field_w(
                    SQL_HANDLE_STMT,
                    stmt,
                    1,
                    SQL_DIAG_SQLSTATE,
                    state.as_mut_ptr().cast(),
                    buffer_length,
                    &mut length,
                ),
                SQL_SUCCESS
            );
            assert_eq!(
                state,
                [
                    b'H' as u16,
                    b'Y' as u16,
                    b'0' as u16,
                    b'9' as u16,
                    b'2' as u16,
                    0
                ]
            );
            assert_eq!(length, 10);
        }

        // Step 3: header fields ignore RecNumber and BufferLength.
        for rec_number in [0i16, 99, -5] {
            let mut number: i32 = -1;
            let mut length: i16 = -7;
            assert_eq!(
                get_diag_field_w(
                    SQL_HANDLE_STMT,
                    stmt,
                    rec_number,
                    SQL_DIAG_NUMBER,
                    (&mut number as *mut i32).cast(),
                    -1,
                    &mut length,
                ),
                SQL_SUCCESS
            );
            assert_eq!(number, 1);
            assert_eq!(length, -7);
        }
        let mut return_code: i16 = -1;
        assert_eq!(
            get_diag_field_w(
                SQL_HANDLE_STMT,
                stmt,
                0,
                SQL_DIAG_RETURNCODE,
                (&mut return_code as *mut i16).cast(),
                7,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(return_code, SQL_ERROR);

        // Step 5: the message reports 82 bytes for 41 units.
        let hy092 = wide("Invalid attribute/option identifier: 1234");
        assert_eq!(hy092.len(), 42);
        let mut message = [0xFFFFu16; 64];
        let mut length: i16 = -7;
        assert_eq!(
            get_diag_field_w(
                SQL_HANDLE_STMT,
                stmt,
                1,
                SQL_DIAG_MESSAGE_TEXT,
                message.as_mut_ptr().cast(),
                128,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(&message[..hy092.len()], hy092.as_slice());
        assert_eq!(length, 82);

        // Step 6: NATIVE writes the stored integer and ignores BufferLength.
        let mut native_error: i32 = -1;
        let mut length: i16 = -7;
        assert_eq!(
            get_diag_field_w(
                SQL_HANDLE_STMT,
                stmt,
                1,
                SQL_DIAG_NATIVE,
                (&mut native_error as *mut i32).cast(),
                -1,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(native_error, 0);
        assert_eq!(length, -7);

        // Step 7: state truncation warns, keeps the full byte count, and posts
        // no record.
        let mut state = [0xFFFFu16; 6];
        let mut length: i16 = -7;
        assert_eq!(
            get_diag_field_w(
                SQL_HANDLE_STMT,
                stmt,
                1,
                SQL_DIAG_SQLSTATE,
                state.as_mut_ptr().cast(),
                10,
                &mut length,
            ),
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(
            &state[..5],
            &[b'H' as u16, b'Y' as u16, b'0' as u16, b'9' as u16, 0]
        );
        assert_eq!(state[5], 0xFFFF);
        assert_eq!(length, 10);
        let mut state = [0xFFFFu16; 6];
        let mut length: i16 = -7;
        assert_eq!(
            get_diag_field_w(
                SQL_HANDLE_STMT,
                stmt,
                1,
                SQL_DIAG_SQLSTATE,
                state.as_mut_ptr().cast(),
                6,
                &mut length,
            ),
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(&state[..3], &[b'H' as u16, b'Y' as u16, 0]);
        assert_eq!(state[3], 0xFFFF);
        assert_eq!(length, 10);
        let mut state = [0xFFFFu16; 6];
        let mut length: i16 = -7;
        assert_eq!(
            get_diag_field_w(
                SQL_HANDLE_STMT,
                stmt,
                1,
                SQL_DIAG_SQLSTATE,
                state.as_mut_ptr().cast(),
                12,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(
            state,
            [
                b'H' as u16,
                b'Y' as u16,
                b'0' as u16,
                b'9' as u16,
                b'2' as u16,
                0
            ]
        );
        assert_eq!(length, 10);
        let mut number: i32 = -1;
        assert_eq!(
            get_diag_field_w(
                SQL_HANDLE_STMT,
                stmt,
                0,
                SQL_DIAG_NUMBER,
                (&mut number as *mut i32).cast(),
                -1,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(number, 1);
        assert_eq!(
            get_diag_rec(
                SQL_HANDLE_STMT,
                stmt,
                2,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
            ),
            SQL_NO_DATA
        );

        // Step 8: the failing query records 42S02 with the exact UTF-16 sidecar
        // message; an eight-byte buffer backs off the split surrogate pair.
        let mut fail = wide("select 1 FAIL");
        assert_eq!(exec_direct_w(stmt, fail.as_mut_ptr(), -3), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"42S02"
        );

        let mut message = [0xFFFFu16; 8];
        let mut length: i16 = -7;
        assert_eq!(
            get_diag_field_w(
                SQL_HANDLE_STMT,
                stmt,
                1,
                SQL_DIAG_MESSAGE_TEXT,
                message.as_mut_ptr().cast(),
                8,
                &mut length,
            ),
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(&message[..3], &[b'a' as u16, b'b' as u16, 0]);
        assert_eq!(message[3], 0xFFFF);
        assert_eq!(length, 12);
        let mut number: i32 = -1;
        assert_eq!(
            get_diag_field_w(
                SQL_HANDLE_STMT,
                stmt,
                0,
                SQL_DIAG_NUMBER,
                (&mut number as *mut i32).cast(),
                -1,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(number, 1);
        assert_eq!(
            get_diag_rec(
                SQL_HANDLE_STMT,
                stmt,
                2,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
            ),
            SQL_NO_DATA
        );
        let emoji = wide("ab😀cd");
        assert_eq!(emoji.len(), 7);
        let mut message = [0xFFFFu16; 64];
        let mut length: i16 = -7;
        assert_eq!(
            get_diag_field_w(
                SQL_HANDLE_STMT,
                stmt,
                1,
                SQL_DIAG_MESSAGE_TEXT,
                message.as_mut_ptr().cast(),
                128,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(&message[..emoji.len()], emoji.as_slice());
        assert_eq!(message[emoji.len()], 0xFFFF);
        assert_eq!(length, 12);

        // Step 9: a zero BufferLength leaves the buffer untouched and reports
        // the full byte count.
        let mut untouched = [0xABCDu16; 8];
        let mut length: i16 = -7;
        assert_eq!(
            get_diag_field_w(
                SQL_HANDLE_STMT,
                stmt,
                1,
                SQL_DIAG_SQLSTATE,
                untouched.as_mut_ptr().cast(),
                0,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(untouched, [0xABCDu16; 8]);
        assert_eq!(length, 10);
        let mut untouched = [0xABCDu16; 8];
        let mut length: i16 = -7;
        assert_eq!(
            get_diag_field_w(
                SQL_HANDLE_STMT,
                stmt,
                1,
                SQL_DIAG_MESSAGE_TEXT,
                untouched.as_mut_ptr().cast(),
                0,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(untouched, [0xABCDu16; 8]);
        assert_eq!(length, 12);

        // Step 10: negative and odd character buffer lengths are SQL_ERROR
        // with nothing written and no record posted.
        let mut untouched = [0xFFFFu16; 8];
        let mut length: i16 = -7;
        assert_eq!(
            get_diag_field_w(
                SQL_HANDLE_STMT,
                stmt,
                1,
                SQL_DIAG_SQLSTATE,
                untouched.as_mut_ptr().cast(),
                -1,
                &mut length,
            ),
            SQL_ERROR
        );
        assert_eq!(untouched, [0xFFFFu16; 8]);
        assert_eq!(length, -7);
        let mut length: i16 = -7;
        assert_eq!(
            get_diag_field_w(
                SQL_HANDLE_STMT,
                stmt,
                1,
                SQL_DIAG_MESSAGE_TEXT,
                untouched.as_mut_ptr().cast(),
                7,
                &mut length,
            ),
            SQL_ERROR
        );
        assert_eq!(untouched, [0xFFFFu16; 8]);
        assert_eq!(length, -7);
        let mut number: i32 = -1;
        assert_eq!(
            get_diag_field_w(
                SQL_HANDLE_STMT,
                stmt,
                0,
                SQL_DIAG_NUMBER,
                (&mut number as *mut i32).cast(),
                -1,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(number, 1);

        // Step 11: a null character pointer is tolerated and still reports the
        // byte count.
        let mut length: i16 = -7;
        assert_eq!(
            get_diag_field_w(
                SQL_HANDLE_STMT,
                stmt,
                1,
                SQL_DIAG_SQLSTATE,
                std::ptr::null_mut(),
                12,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(length, 10);
        let mut length: i16 = -7;
        assert_eq!(
            get_diag_field_w(
                SQL_HANDLE_STMT,
                stmt,
                1,
                SQL_DIAG_MESSAGE_TEXT,
                std::ptr::null_mut(),
                128,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(length, 12);

        // Step 12: a null integer pointer is SQL_ERROR with nothing written.
        for identifier in [SQL_DIAG_NUMBER, SQL_DIAG_RETURNCODE, SQL_DIAG_NATIVE] {
            let mut length: i16 = -7;
            assert_eq!(
                get_diag_field_w(
                    SQL_HANDLE_STMT,
                    stmt,
                    1,
                    identifier,
                    std::ptr::null_mut(),
                    -1,
                    &mut length,
                ),
                SQL_ERROR
            );
            assert_eq!(length, -7);
        }
        let mut number: i32 = -1;
        assert_eq!(
            get_diag_field_w(
                SQL_HANDLE_STMT,
                stmt,
                0,
                SQL_DIAG_NUMBER,
                (&mut number as *mut i32).cast(),
                -1,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(number, 1);

        // Step 13: record fields below 1 are SQL_ERROR; past the end is
        // SQL_NO_DATA; record 1 stays readable.
        for identifier in [SQL_DIAG_SQLSTATE, SQL_DIAG_MESSAGE_TEXT] {
            for rec_number in [0i16, -1] {
                let mut untouched = [0xFFFFu16; 8];
                let mut length: i16 = -7;
                assert_eq!(
                    get_diag_field_w(
                        SQL_HANDLE_STMT,
                        stmt,
                        rec_number,
                        identifier,
                        untouched.as_mut_ptr().cast(),
                        16,
                        &mut length,
                    ),
                    SQL_ERROR
                );
                assert_eq!(untouched, [0xFFFFu16; 8]);
                assert_eq!(length, -7);
            }
            let mut untouched = [0xFFFFu16; 8];
            let mut length: i16 = -7;
            assert_eq!(
                get_diag_field_w(
                    SQL_HANDLE_STMT,
                    stmt,
                    2,
                    identifier,
                    untouched.as_mut_ptr().cast(),
                    16,
                    &mut length,
                ),
                SQL_NO_DATA
            );
            assert_eq!(untouched, [0xFFFFu16; 8]);
            assert_eq!(length, -7);
        }
        let mut state = [0xFFFFu16; 6];
        assert_eq!(
            get_diag_field_w(
                SQL_HANDLE_STMT,
                stmt,
                1,
                SQL_DIAG_SQLSTATE,
                state.as_mut_ptr().cast(),
                12,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(
            state,
            [
                b'4' as u16,
                b'2' as u16,
                b'S' as u16,
                b'0' as u16,
                b'2' as u16,
                0
            ]
        );

        // Step 14: an unsupported identifier is SQL_ERROR and posts no
        // HYC00/HY091 record.
        let mut untouched = [0xFFFFu16; 8];
        let mut length: i16 = -7;
        assert_eq!(
            get_diag_field_w(
                SQL_HANDLE_STMT,
                stmt,
                1,
                9999,
                untouched.as_mut_ptr().cast(),
                16,
                &mut length,
            ),
            SQL_ERROR
        );
        assert_eq!(untouched, [0xFFFFu16; 8]);
        assert_eq!(length, -7);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"42S02"
        );
        let mut number: i32 = -1;
        assert_eq!(
            get_diag_field_w(
                SQL_HANDLE_STMT,
                stmt,
                0,
                SQL_DIAG_NUMBER,
                (&mut number as *mut i32).cast(),
                -1,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(number, 1);
        assert_eq!(
            get_diag_field_w(
                SQL_HANDLE_STMT,
                stmt,
                0,
                9999,
                untouched.as_mut_ptr().cast(),
                16,
                &mut length,
            ),
            SQL_ERROR
        );
        assert_eq!(untouched, [0xFFFFu16; 8]);
        assert_eq!(length, -7);

        // Step 15: ANSI and wide reads of the same HY092 record agree on the
        // text; the ANSI form reports 5/41 bytes, the wide form 10/82.
        assert_eq!(
            set_stmt_attr(stmt, 1234, std::ptr::null_mut(), 0),
            SQL_ERROR
        );
        let mut ansi_state = [0u8; 6];
        let mut ansi_length: i16 = -1;
        assert_eq!(
            get_diag_field(
                SQL_HANDLE_STMT,
                stmt,
                1,
                SQL_DIAG_SQLSTATE,
                ansi_state.as_mut_ptr().cast(),
                6,
                &mut ansi_length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(&ansi_state[..5], b"HY092");
        assert_eq!(ansi_state[5], 0);
        assert_eq!(ansi_length, 5);
        let mut ansi_message = [0u8; 64];
        let mut ansi_message_length: i16 = -1;
        assert_eq!(
            get_diag_field(
                SQL_HANDLE_STMT,
                stmt,
                1,
                SQL_DIAG_MESSAGE_TEXT,
                ansi_message.as_mut_ptr().cast(),
                64,
                &mut ansi_message_length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(ansi_message_length, 41);
        assert_eq!(
            &ansi_message[..ansi_message_length as usize],
            b"Invalid attribute/option identifier: 1234"
        );

        let mut wide_state = [0xFFFFu16; 6];
        let mut wide_length: i16 = -1;
        assert_eq!(
            get_diag_field_w(
                SQL_HANDLE_STMT,
                stmt,
                1,
                SQL_DIAG_SQLSTATE,
                wide_state.as_mut_ptr().cast(),
                12,
                &mut wide_length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(wide_length, 10);
        for (index, byte) in ansi_state[..5].iter().enumerate() {
            assert_eq!(wide_state[index], u16::from(*byte));
        }
        assert_eq!(wide_state[5], 0);

        let mut wide_message = [0xFFFFu16; 64];
        let mut wide_length: i16 = -1;
        assert_eq!(
            get_diag_field_w(
                SQL_HANDLE_STMT,
                stmt,
                1,
                SQL_DIAG_MESSAGE_TEXT,
                wide_message.as_mut_ptr().cast(),
                128,
                &mut wide_length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(wide_length, 82);
        let ansi_units: Vec<u16> = ansi_message[..ansi_message_length as usize]
            .iter()
            .map(|byte| u16::from(*byte))
            .collect();
        assert_eq!(&wide_message[..ansi_units.len()], ansi_units.as_slice());
        assert_eq!(wide_message[ansi_units.len()], 0);

        // Step 16: the handle check precedes RecNumber; freed, mismatched, and
        // post-disconnect handles are SQL_INVALID_HANDLE with nothing written.
        let mut number: i32 = -1;
        assert_eq!(
            get_diag_field_w(
                SQL_HANDLE_STMT,
                std::ptr::null_mut(),
                0,
                SQL_DIAG_NUMBER,
                (&mut number as *mut i32).cast(),
                -1,
                std::ptr::null_mut(),
            ),
            SQL_INVALID_HANDLE
        );
        assert_eq!(number, -1);

        let mut freed_stmt: SqlHandle = std::ptr::null_mut();
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut freed_stmt), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_STMT, freed_stmt), SQL_SUCCESS);
        let mut number: i32 = -1;
        assert_eq!(
            get_diag_field_w(
                SQL_HANDLE_STMT,
                freed_stmt,
                1,
                SQL_DIAG_NUMBER,
                (&mut number as *mut i32).cast(),
                -1,
                std::ptr::null_mut(),
            ),
            SQL_INVALID_HANDLE
        );
        assert_eq!(number, -1);

        // An ENV token with the DBC handle type is a type mismatch.
        let mut number: i32 = -1;
        assert_eq!(
            get_diag_field_w(
                SQL_HANDLE_DBC,
                env,
                0,
                SQL_DIAG_NUMBER,
                (&mut number as *mut i32).cast(),
                -1,
                std::ptr::null_mut(),
            ),
            SQL_INVALID_HANDLE
        );
        assert_eq!(number, -1);

        assert_eq!(free(SQL_HANDLE_DESC, desc), SQL_SUCCESS);
        assert_eq!(disconnect(dbc), SQL_SUCCESS);
        let mut number: i32 = -1;
        assert_eq!(
            get_diag_field_w(
                SQL_HANDLE_STMT,
                stmt,
                0,
                SQL_DIAG_NUMBER,
                (&mut number as *mut i32).cast(),
                -1,
                std::ptr::null_mut(),
            ),
            SQL_INVALID_HANDLE
        );
        assert_eq!(number, -1);

        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }

    env_guard.remove("MOCK_SIDECAR_SQLSTATE");
    env_guard.remove("MOCK_SIDECAR_MESSAGE");
    env_guard.remove("FLEX_ODBC_CONFIG");
}

/// Call `SQLSetCursorName` with a NUL-terminated (or explicitly sized) buffer.
fn set_name(set: SetCursorNameFn, stmt: SqlHandle, name: &mut [u8], length: i16) -> SqlReturn {
    // SAFETY: the statement handle is live and the buffer is readable for
    // `length` bytes, or NUL-terminated for SQL_NTS (-3).
    unsafe { set(stmt, name.as_mut_ptr(), length) }
}

/// `SQLSetCursorName` through the real DLL: the host-local name/state rules
/// the Driver Manager screens in the capture. A name is stored and renamed; an
/// executed statement is `24000`; an empty, reserved-prefix, or over-long name
/// is `34000`; a duplicate across statements (bare, case-insensitive) is
/// `3C000`; an explicit `NameLength` selects that prefix; a null pointer is
/// `HY009` and a negative non-`SQL_NTS` length is `HY090`; the name survives
/// cursor close and is released when the statement is freed; a null or stale
/// handle is `SQL_INVALID_HANDLE`.
#[test]
fn set_cursor_name_through_the_dll() {
    let mock = mock_sidecar_path();
    assert!(
        mock.is_file(),
        "mock sidecar is not built at {}; run `cargo build -p flex-odbc-test-harness`",
        mock.display()
    );

    let temp = tempfile::tempdir().expect("tempdir");
    let config = temp.path().join("driver.properties");
    std::fs::write(
        &config,
        format!(
            "implementation.cmd=\"{}\"\nprotocol.type=protobuf\nipc.mode=pipe\n",
            mock.display()
        ),
    )
    .expect("write driver.properties");

    // SAFETY: the config-using tests are serialized by CONFIG_ENV_LOCK.
    let _env_lock = CONFIG_ENV_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let env_guard = EnvGuard::new();
    env_guard.set("FLEX_ODBC_CONFIG", &config);

    let library = library();

    // SAFETY: symbols resolved with the signatures the driver exports.
    let alloc: Symbol<'_, AllocHandleFn> =
        unsafe { library.get(b"SQLAllocHandle\0") }.expect("SQLAllocHandle");
    let free: Symbol<'_, FreeHandleFn> =
        unsafe { library.get(b"SQLFreeHandle\0") }.expect("SQLFreeHandle");
    let set_env_attr: Symbol<'_, SetEnvAttrFn> =
        unsafe { library.get(b"SQLSetEnvAttr\0") }.expect("SQLSetEnvAttr");
    let get_diag_rec: Symbol<'_, GetDiagRecFn> =
        unsafe { library.get(b"SQLGetDiagRec\0") }.expect("SQLGetDiagRec");
    let driver_connect: Symbol<'_, DriverConnectFn> =
        unsafe { library.get(b"SQLDriverConnect\0") }.expect("SQLDriverConnect");
    let exec_direct: Symbol<'_, ExecDirectFn> =
        unsafe { library.get(b"SQLExecDirect\0") }.expect("SQLExecDirect");
    let fetch: Symbol<'_, FetchFn> = unsafe { library.get(b"SQLFetch\0") }.expect("SQLFetch");
    let close_cursor: Symbol<'_, CloseCursorFn> =
        unsafe { library.get(b"SQLCloseCursor\0") }.expect("SQLCloseCursor");
    let set_cursor_name: Symbol<'_, SetCursorNameFn> =
        unsafe { library.get(b"SQLSetCursorName\0") }.expect("SQLSetCursorName");

    let mut env: SqlHandle = std::ptr::null_mut();
    let mut dbc: SqlHandle = std::ptr::null_mut();
    let mut stmt: SqlHandle = std::ptr::null_mut();
    let mut stmt2: SqlHandle = std::ptr::null_mut();

    // SAFETY: the driver owns whatever it allocates and we free it below.
    unsafe {
        assert_eq!(
            alloc(SQL_HANDLE_ENV, std::ptr::null_mut(), &mut env),
            SQL_SUCCESS
        );
        assert_eq!(
            set_env_attr(env, SQL_ATTR_ODBC_VERSION, 3usize as *mut c_void, 0),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_DBC, env, &mut dbc), SQL_SUCCESS);

        let mut input = b"DSN=mock;\0".to_vec();
        let mut output = [0u8; 128];
        let mut output_length: i16 = 0;
        assert_eq!(
            driver_connect(
                dbc,
                std::ptr::null_mut(),
                input.as_mut_ptr(),
                -3,
                output.as_mut_ptr(),
                output.len() as i16,
                &mut output_length,
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut stmt), SQL_SUCCESS);
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut stmt2), SQL_SUCCESS);

        // An allocated statement accepts a name, and a rename replaces it.
        assert_eq!(
            set_name(*set_cursor_name, stmt, &mut b"first_name\0".to_vec(), -3),
            SQL_SUCCESS
        );
        assert_eq!(
            set_name(*set_cursor_name, stmt, &mut b"second_name\0".to_vec(), -3),
            SQL_SUCCESS
        );

        // A duplicate on another statement is 3C000, bare names compare
        // ASCII case-insensitively, and a distinct name succeeds.
        assert_eq!(
            set_name(*set_cursor_name, stmt2, &mut b"second_name\0".to_vec(), -3),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt2),
            *b"3C000"
        );
        assert_eq!(
            set_name(*set_cursor_name, stmt2, &mut b"SECOND_NAME\0".to_vec(), -3),
            SQL_ERROR
        );
        assert_eq!(
            set_name(*set_cursor_name, stmt2, &mut b"other_name\0".to_vec(), -3),
            SQL_SUCCESS
        );

        // Reserved prefixes are 34000 and leave the previous name in place:
        // stmt still owns "second_name", so stmt2 cannot take it.
        for invalid in [b"SQLCURprobe\0".as_slice(), b"sql_curprobe\0".as_slice()] {
            let mut buffer = invalid.to_vec();
            assert_eq!(set_name(*set_cursor_name, stmt, &mut buffer, -3), SQL_ERROR);
            assert_eq!(
                diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
                *b"34000"
            );
        }
        assert_eq!(
            set_name(*set_cursor_name, stmt2, &mut b"second_name\0".to_vec(), -3),
            SQL_ERROR
        );

        // An empty name is 34000; a null pointer is HY009; a negative length
        // other than SQL_NTS is HY090.
        assert_eq!(
            set_name(*set_cursor_name, stmt, &mut b"\0".to_vec(), 0),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"34000"
        );
        assert_eq!(set_cursor_name(stmt, std::ptr::null_mut(), -3), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY009"
        );
        assert_eq!(
            set_name(
                *set_cursor_name,
                stmt,
                &mut b"negative_length\0".to_vec(),
                -4
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY090"
        );

        // 128 characters succeed; 129 are 34000 (never truncation).
        let maximum = format!("{}\0", "c".repeat(128));
        assert_eq!(
            set_name(*set_cursor_name, stmt, &mut maximum.into_bytes(), -3),
            SQL_SUCCESS
        );
        let over_long = format!("{}\0", "c".repeat(129));
        assert_eq!(
            set_name(*set_cursor_name, stmt, &mut over_long.into_bytes(), -3),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"34000"
        );

        // An explicit NameLength selects that prefix: "prefix" is stored, so
        // stmt2's "prefix" is a duplicate even though stmt2 holds "other_name".
        assert_eq!(
            set_name(*set_cursor_name, stmt, &mut b"prefix_length\0".to_vec(), 6),
            SQL_SUCCESS
        );
        assert_eq!(
            set_name(*set_cursor_name, stmt2, &mut b"prefix\0".to_vec(), -3),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt2),
            *b"3C000"
        );

        // An executed statement is 24000; closing the cursor makes it settable
        // again, and the name survives the close.
        let mut query = b"select customer_id from customers order by customer_id\0".to_vec();
        assert_eq!(exec_direct(stmt2, query.as_mut_ptr(), -3), SQL_SUCCESS);
        // A fetched row (a positioned cursor) is also 24000.
        assert_eq!(fetch(stmt2), SQL_SUCCESS);
        assert_eq!(
            set_name(
                *set_cursor_name,
                stmt2,
                &mut b"after_execute\0".to_vec(),
                -3
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt2),
            *b"24000"
        );
        assert_eq!(close_cursor(stmt2), SQL_SUCCESS);
        assert_eq!(
            set_name(*set_cursor_name, stmt2, &mut b"after_close\0".to_vec(), -3),
            SQL_SUCCESS
        );

        // Freeing the statement releases its name for another statement.
        assert_eq!(
            set_name(*set_cursor_name, stmt, &mut b"released_name\0".to_vec(), -3),
            SQL_SUCCESS
        );
        assert_eq!(free(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
        assert_eq!(
            set_name(
                *set_cursor_name,
                stmt2,
                &mut b"released_name\0".to_vec(),
                -3
            ),
            SQL_SUCCESS
        );

        // A stale handle and a null handle are SQL_INVALID_HANDLE.
        assert_eq!(
            set_name(*set_cursor_name, stmt, &mut b"stale\0".to_vec(), -3),
            SQL_INVALID_HANDLE
        );
        assert_eq!(
            set_name(
                *set_cursor_name,
                std::ptr::null_mut(),
                &mut b"null\0".to_vec(),
                -3
            ),
            SQL_INVALID_HANDLE
        );

        assert_eq!(free(SQL_HANDLE_STMT, stmt2), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }

    env_guard.remove("FLEX_ODBC_CONFIG");
}

/// Call `SQLSetCursorNameW` with a NUL-terminated (or explicitly sized) UTF-16
/// buffer.
fn set_name_w(set: SetCursorNameWFn, stmt: SqlHandle, name: &mut [u16], length: i16) -> SqlReturn {
    // SAFETY: the statement handle is live and the buffer is readable for
    // `length` units, or NUL-terminated for SQL_NTS (-3).
    unsafe { set(stmt, name.as_mut_ptr(), length) }
}

/// `SQLSetCursorNameW` through the real DLL: the wide boundary over the same
/// host-local name/state rules. The 128-unit maximum counts `SQLWCHAR` units
/// (not bytes or code points), an explicit `NameLength` selects a unit prefix,
/// duplicate comparison matches the UTF-16 sequence (bare names ASCII
/// case-insensitive), and the empty/state/null/length/handle rules mirror the
/// ANSI form.
#[test]
fn set_cursor_name_w_through_the_dll() {
    let mock = mock_sidecar_path();
    assert!(
        mock.is_file(),
        "mock sidecar is not built at {}; run `cargo build -p flex-odbc-test-harness`",
        mock.display()
    );

    let temp = tempfile::tempdir().expect("tempdir");
    let config = temp.path().join("driver.properties");
    std::fs::write(
        &config,
        format!(
            "implementation.cmd=\"{}\"\nprotocol.type=protobuf\nipc.mode=pipe\n",
            mock.display()
        ),
    )
    .expect("write driver.properties");

    // SAFETY: the config-using tests are serialized by CONFIG_ENV_LOCK.
    let _env_lock = CONFIG_ENV_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let env_guard = EnvGuard::new();
    env_guard.set("FLEX_ODBC_CONFIG", &config);

    let library = library();

    // SAFETY: symbols resolved with the signatures the driver exports.
    let alloc: Symbol<'_, AllocHandleFn> =
        unsafe { library.get(b"SQLAllocHandle\0") }.expect("SQLAllocHandle");
    let free: Symbol<'_, FreeHandleFn> =
        unsafe { library.get(b"SQLFreeHandle\0") }.expect("SQLFreeHandle");
    let set_env_attr: Symbol<'_, SetEnvAttrFn> =
        unsafe { library.get(b"SQLSetEnvAttr\0") }.expect("SQLSetEnvAttr");
    let get_diag_rec: Symbol<'_, GetDiagRecFn> =
        unsafe { library.get(b"SQLGetDiagRec\0") }.expect("SQLGetDiagRec");
    let driver_connect: Symbol<'_, DriverConnectFn> =
        unsafe { library.get(b"SQLDriverConnect\0") }.expect("SQLDriverConnect");
    let exec_direct: Symbol<'_, ExecDirectFn> =
        unsafe { library.get(b"SQLExecDirect\0") }.expect("SQLExecDirect");
    let fetch: Symbol<'_, FetchFn> = unsafe { library.get(b"SQLFetch\0") }.expect("SQLFetch");
    let close_cursor: Symbol<'_, CloseCursorFn> =
        unsafe { library.get(b"SQLCloseCursor\0") }.expect("SQLCloseCursor");
    let set_cursor_name: Symbol<'_, SetCursorNameWFn> =
        unsafe { library.get(b"SQLSetCursorNameW\0") }.expect("SQLSetCursorNameW");

    let mut env: SqlHandle = std::ptr::null_mut();
    let mut dbc: SqlHandle = std::ptr::null_mut();
    let mut stmt: SqlHandle = std::ptr::null_mut();
    let mut stmt2: SqlHandle = std::ptr::null_mut();

    // SAFETY: the driver owns whatever it allocates and we free it below.
    unsafe {
        assert_eq!(
            alloc(SQL_HANDLE_ENV, std::ptr::null_mut(), &mut env),
            SQL_SUCCESS
        );
        assert_eq!(
            set_env_attr(env, SQL_ATTR_ODBC_VERSION, 3usize as *mut c_void, 0),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_DBC, env, &mut dbc), SQL_SUCCESS);

        let mut input = b"DSN=mock;\0".to_vec();
        let mut output = [0u8; 128];
        let mut output_length: i16 = 0;
        assert_eq!(
            driver_connect(
                dbc,
                std::ptr::null_mut(),
                input.as_mut_ptr(),
                -3,
                output.as_mut_ptr(),
                output.len() as i16,
                &mut output_length,
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut stmt), SQL_SUCCESS);
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut stmt2), SQL_SUCCESS);

        // An allocated statement accepts a wide name, and a rename replaces it.
        assert_eq!(
            set_name_w(*set_cursor_name, stmt, &mut wide("w_first"), -3),
            SQL_SUCCESS
        );
        assert_eq!(
            set_name_w(*set_cursor_name, stmt, &mut wide("w_second"), -3),
            SQL_SUCCESS
        );

        // A duplicate on another statement is 3C000, bare names compare ASCII
        // case-insensitively over the wide sequence, and a distinct name
        // succeeds.
        assert_eq!(
            set_name_w(*set_cursor_name, stmt2, &mut wide("w_second"), -3),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt2),
            *b"3C000"
        );
        assert_eq!(
            set_name_w(*set_cursor_name, stmt2, &mut wide("W_SECOND"), -3),
            SQL_ERROR
        );
        assert_eq!(
            set_name_w(*set_cursor_name, stmt2, &mut wide("w_other"), -3),
            SQL_SUCCESS
        );

        // Reserved prefixes are 34000 and leave the previous name in place.
        for invalid in ["SQLCURwprobe", "sql_curwprobe"] {
            assert_eq!(
                set_name_w(*set_cursor_name, stmt, &mut wide(invalid), -3),
                SQL_ERROR
            );
            assert_eq!(
                diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
                *b"34000"
            );
        }
        assert_eq!(
            set_name_w(*set_cursor_name, stmt2, &mut wide("w_second"), -3),
            SQL_ERROR
        );

        // An explicit NameLength counts SQLWCHAR units: 1 over "é_prefix"
        // stores "é", so stmt2's "é" is a duplicate.
        assert_eq!(
            set_name_w(*set_cursor_name, stmt, &mut wide("é_prefix"), 1),
            SQL_SUCCESS
        );
        assert_eq!(
            set_name_w(*set_cursor_name, stmt2, &mut wide("é"), -3),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt2),
            *b"3C000"
        );

        // An empty name is 34000; a null pointer is HY009; a negative length
        // other than SQL_NTS is HY090.
        assert_eq!(
            set_name_w(*set_cursor_name, stmt, &mut wide(""), 0),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"34000"
        );
        assert_eq!(set_cursor_name(stmt, std::ptr::null_mut(), -3), SQL_ERROR);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY009"
        );
        assert_eq!(
            set_name_w(*set_cursor_name, stmt, &mut wide("w_negative_length"), -4),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY090"
        );

        // 128 SQLWCHAR units succeed; 129 are 34000 (never truncation).
        assert_eq!(
            set_name_w(*set_cursor_name, stmt, &mut wide(&"c".repeat(128)), -3),
            SQL_SUCCESS
        );
        assert_eq!(
            set_name_w(*set_cursor_name, stmt, &mut wide(&"c".repeat(129)), -3),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"34000"
        );

        // The maximum counts units, not bytes: 128 non-ASCII units succeed.
        assert_eq!(
            set_name_w(*set_cursor_name, stmt, &mut wide(&"é".repeat(128)), -3),
            SQL_SUCCESS
        );
        assert_eq!(
            set_name_w(*set_cursor_name, stmt, &mut wide(&"é".repeat(129)), -3),
            SQL_ERROR
        );

        // The maximum counts units, not code points: 126 ASCII units plus a
        // surrogate pair is 128 units (127 code points) and succeeds, while 127
        // ASCII units plus the pair is 129 units and is 34000.
        let pair_maximum = format!("{}😀", "x".repeat(126));
        assert_eq!(
            set_name_w(*set_cursor_name, stmt, &mut wide(&pair_maximum), -3),
            SQL_SUCCESS
        );
        let pair_too_long = format!("{}😀", "x".repeat(127));
        assert_eq!(
            set_name_w(*set_cursor_name, stmt, &mut wide(&pair_too_long), -3),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"34000"
        );

        // A surrogate-pair name matches itself across statements.
        assert_eq!(
            set_name_w(*set_cursor_name, stmt, &mut wide("dup😀name"), -3),
            SQL_SUCCESS
        );
        assert_eq!(
            set_name_w(*set_cursor_name, stmt2, &mut wide("dup😀name"), -3),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt2),
            *b"3C000"
        );

        // An executed statement is 24000, including after a fetch positions a
        // row; closing the cursor makes it settable again.
        let mut query = b"select customer_id from customers order by customer_id\0".to_vec();
        assert_eq!(exec_direct(stmt2, query.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(
            set_name_w(*set_cursor_name, stmt2, &mut wide("after_execute"), -3),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt2),
            *b"24000"
        );
        assert_eq!(fetch(stmt2), SQL_SUCCESS);
        assert_eq!(
            set_name_w(*set_cursor_name, stmt2, &mut wide("after_fetch"), -3),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt2),
            *b"24000"
        );
        assert_eq!(close_cursor(stmt2), SQL_SUCCESS);
        assert_eq!(
            set_name_w(*set_cursor_name, stmt2, &mut wide("after_close"), -3),
            SQL_SUCCESS
        );

        // Freeing the statement releases its name for another statement.
        assert_eq!(
            set_name_w(*set_cursor_name, stmt, &mut wide("released_name"), -3),
            SQL_SUCCESS
        );
        assert_eq!(free(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
        assert_eq!(
            set_name_w(*set_cursor_name, stmt2, &mut wide("released_name"), -3),
            SQL_SUCCESS
        );

        // A stale handle and a null handle are SQL_INVALID_HANDLE.
        assert_eq!(
            set_name_w(*set_cursor_name, stmt, &mut wide("stale"), -3),
            SQL_INVALID_HANDLE
        );
        assert_eq!(
            set_name_w(
                *set_cursor_name,
                std::ptr::null_mut(),
                &mut wide("null"),
                -3
            ),
            SQL_INVALID_HANDLE
        );

        assert_eq!(free(SQL_HANDLE_STMT, stmt2), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }

    env_guard.remove("FLEX_ODBC_CONFIG");
}

/// Call `SQLGetCursorName` with a sized output buffer.
fn get_name(
    get: GetCursorNameFn,
    stmt: SqlHandle,
    name: &mut [u8],
    buffer_length: i16,
    length: &mut i16,
) -> SqlReturn {
    // SAFETY: the statement handle is live and the buffer is writable for
    // `buffer_length` bytes when it is non-negative.
    unsafe { get(stmt, name.as_mut_ptr(), buffer_length, length) }
}

/// `SQLGetCursorName` through the real DLL: a stored name is read back and a
/// rename replaces it; a truncating `BufferLength` (including 0 and 1) copies
/// the prefix and warns `01004`, while an exact fit succeeds; a null
/// `CursorName` writes no text but still reports the length; a fresh statement
/// reports its generated `SQL_CUR` name, stable across calls; a negative
/// `BufferLength` is `HY090`; a null or stale handle is `SQL_INVALID_HANDLE`.
#[test]
fn get_cursor_name_through_the_dll() {
    let mock = mock_sidecar_path();
    assert!(
        mock.is_file(),
        "mock sidecar is not built at {}; run `cargo build -p flex-odbc-test-harness`",
        mock.display()
    );

    let temp = tempfile::tempdir().expect("tempdir");
    let config = temp.path().join("driver.properties");
    std::fs::write(
        &config,
        format!(
            "implementation.cmd=\"{}\"\nprotocol.type=protobuf\nipc.mode=pipe\n",
            mock.display()
        ),
    )
    .expect("write driver.properties");

    // SAFETY: the config-using tests are serialized by CONFIG_ENV_LOCK.
    let _env_lock = CONFIG_ENV_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let env_guard = EnvGuard::new();
    env_guard.set("FLEX_ODBC_CONFIG", &config);

    let library = library();

    // SAFETY: symbols resolved with the signatures the driver exports.
    let alloc: Symbol<'_, AllocHandleFn> =
        unsafe { library.get(b"SQLAllocHandle\0") }.expect("SQLAllocHandle");
    let free: Symbol<'_, FreeHandleFn> =
        unsafe { library.get(b"SQLFreeHandle\0") }.expect("SQLFreeHandle");
    let set_env_attr: Symbol<'_, SetEnvAttrFn> =
        unsafe { library.get(b"SQLSetEnvAttr\0") }.expect("SQLSetEnvAttr");
    let get_diag_rec: Symbol<'_, GetDiagRecFn> =
        unsafe { library.get(b"SQLGetDiagRec\0") }.expect("SQLGetDiagRec");
    let driver_connect: Symbol<'_, DriverConnectFn> =
        unsafe { library.get(b"SQLDriverConnect\0") }.expect("SQLDriverConnect");
    let set_cursor_name: Symbol<'_, SetCursorNameFn> =
        unsafe { library.get(b"SQLSetCursorName\0") }.expect("SQLSetCursorName");
    let get_cursor_name: Symbol<'_, GetCursorNameFn> =
        unsafe { library.get(b"SQLGetCursorName\0") }.expect("SQLGetCursorName");

    let mut env: SqlHandle = std::ptr::null_mut();
    let mut dbc: SqlHandle = std::ptr::null_mut();
    let mut stmt: SqlHandle = std::ptr::null_mut();
    let mut stmt2: SqlHandle = std::ptr::null_mut();

    // SAFETY: the driver owns whatever it allocates and we free it below.
    unsafe {
        assert_eq!(
            alloc(SQL_HANDLE_ENV, std::ptr::null_mut(), &mut env),
            SQL_SUCCESS
        );
        assert_eq!(
            set_env_attr(env, SQL_ATTR_ODBC_VERSION, 3usize as *mut c_void, 0),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_DBC, env, &mut dbc), SQL_SUCCESS);

        let mut input = b"DSN=mock;\0".to_vec();
        let mut output = [0u8; 128];
        let mut output_length: i16 = 0;
        assert_eq!(
            driver_connect(
                dbc,
                std::ptr::null_mut(),
                input.as_mut_ptr(),
                -3,
                output.as_mut_ptr(),
                output.len() as i16,
                &mut output_length,
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut stmt), SQL_SUCCESS);
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut stmt2), SQL_SUCCESS);

        // A stored name is read back with its untruncated character count.
        assert_eq!(
            set_name(
                *set_cursor_name,
                stmt,
                &mut b"read_back_name\0".to_vec(),
                -3
            ),
            SQL_SUCCESS
        );
        let mut buffer = [0u8; 64];
        let mut length: i16 = -1;
        assert_eq!(
            get_name(*get_cursor_name, stmt, &mut buffer, 64, &mut length),
            SQL_SUCCESS
        );
        assert_eq!(&buffer[..14], b"read_back_name");
        assert_eq!(buffer[14], 0);
        assert_eq!(length, 14);

        // BufferLength 4 keeps three characters plus the NUL and warns 01004.
        let mut small = [0xFFu8; 8];
        let mut length: i16 = -1;
        assert_eq!(
            get_name(*get_cursor_name, stmt, &mut small, 4, &mut length),
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(&small[..3], b"rea");
        assert_eq!(small[3], 0);
        assert_eq!(length, 14);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"01004"
        );

        // BufferLength 1 writes only the NUL; 0 writes nothing; both warn.
        let mut one = [0xFFu8; 8];
        let mut length: i16 = -1;
        assert_eq!(
            get_name(*get_cursor_name, stmt, &mut one, 1, &mut length),
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(one[0], 0);
        assert_eq!(length, 14);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"01004"
        );

        let mut zero = [0u8; 8];
        let mut length: i16 = -1;
        assert_eq!(
            get_name(*get_cursor_name, stmt, &mut zero, 0, &mut length),
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(zero[..], [0u8; 8]);
        assert_eq!(length, 14);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"01004"
        );

        // BufferLength 15 is the exact fit: the full name plus the NUL.
        let mut exact = [0xFFu8; 16];
        let mut length: i16 = -1;
        assert_eq!(
            get_name(*get_cursor_name, stmt, &mut exact, 15, &mut length),
            SQL_SUCCESS
        );
        assert_eq!(&exact[..14], b"read_back_name");
        assert_eq!(exact[14], 0);
        assert_eq!(length, 14);

        // A null CursorName succeeds, writes no text, and reports the length.
        let mut length: i16 = -1;
        assert_eq!(
            get_cursor_name(stmt, std::ptr::null_mut(), 15, &mut length),
            SQL_SUCCESS
        );
        assert_eq!(length, 14);

        // A rename replaces the stored name.
        assert_eq!(
            set_name(*set_cursor_name, stmt, &mut b"renamed_name\0".to_vec(), -3),
            SQL_SUCCESS
        );
        let mut buffer = [0u8; 64];
        let mut length: i16 = -1;
        assert_eq!(
            get_name(*get_cursor_name, stmt, &mut buffer, 64, &mut length),
            SQL_SUCCESS
        );
        assert_eq!(&buffer[..12], b"renamed_name");
        assert_eq!(buffer[12], 0);
        assert_eq!(length, 12);

        // A fresh statement reports its generated SQL_CUR name, stable across
        // calls and at most 18 characters.
        let mut generated = [0u8; 64];
        let mut generated_length: i16 = -1;
        assert_eq!(
            get_name(
                *get_cursor_name,
                stmt2,
                &mut generated,
                64,
                &mut generated_length
            ),
            SQL_SUCCESS
        );
        assert_eq!(&generated[..7], b"SQL_CUR");
        assert!(generated_length > 0 && generated_length <= 18);
        let mut second = [0u8; 64];
        let mut second_length: i16 = -1;
        assert_eq!(
            get_name(*get_cursor_name, stmt2, &mut second, 64, &mut second_length),
            SQL_SUCCESS
        );
        assert_eq!(second_length, generated_length);
        assert_eq!(
            &second[..generated_length as usize],
            &generated[..generated_length as usize]
        );

        // A negative BufferLength, including SQL_NTS (-3), is HY090.
        let mut negative = [0xFFu8; 8];
        let mut length: i16 = -1;
        assert_eq!(
            get_name(*get_cursor_name, stmt, &mut negative, -1, &mut length),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY090"
        );
        let mut length: i16 = -1;
        assert_eq!(
            get_name(*get_cursor_name, stmt, &mut negative, -3, &mut length),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY090"
        );

        // A null handle and a freed statement handle are SQL_INVALID_HANDLE.
        let mut length: i16 = -1;
        assert_eq!(
            get_cursor_name(std::ptr::null_mut(), buffer.as_mut_ptr(), 64, &mut length),
            SQL_INVALID_HANDLE
        );
        assert_eq!(free(SQL_HANDLE_STMT, stmt2), SQL_SUCCESS);
        let mut length: i16 = -1;
        assert_eq!(
            get_name(*get_cursor_name, stmt2, &mut buffer, 64, &mut length),
            SQL_INVALID_HANDLE
        );

        assert_eq!(free(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }

    env_guard.remove("FLEX_ODBC_CONFIG");
}

/// Call `SQLGetCursorNameW` with a sized unit buffer.
fn get_name_w(
    get: GetCursorNameWFn,
    stmt: SqlHandle,
    name: &mut [u16],
    buffer_length: i16,
    length: &mut i16,
) -> SqlReturn {
    // SAFETY: the statement handle is live and the buffer is writable for
    // `buffer_length` units when it is non-negative.
    unsafe { get(stmt, name.as_mut_ptr(), buffer_length, length) }
}

/// `SQLGetCursorNameW` through the real DLL: the wide boundary over the same
/// stored name. `BufferLength` and `NameLengthPtr` count `SQLWCHAR` units; a
/// non-ASCII BMP name round-trips and truncates on a unit boundary; a surrogate
/// pair that straddles the boundary is split; `BufferLength` 0 and 1 warn
/// `01004` with the untruncated count; an exact fit succeeds; a null
/// `CursorName` writes no text but still reports the length; a negative
/// `BufferLength` is `HY090`; a null or stale handle is `SQL_INVALID_HANDLE`.
#[test]
fn get_cursor_name_w_through_the_dll() {
    let mock = mock_sidecar_path();
    assert!(
        mock.is_file(),
        "mock sidecar is not built at {}; run `cargo build -p flex-odbc-test-harness`",
        mock.display()
    );

    let temp = tempfile::tempdir().expect("tempdir");
    let config = temp.path().join("driver.properties");
    std::fs::write(
        &config,
        format!(
            "implementation.cmd=\"{}\"\nprotocol.type=protobuf\nipc.mode=pipe\n",
            mock.display()
        ),
    )
    .expect("write driver.properties");

    // SAFETY: the config-using tests are serialized by CONFIG_ENV_LOCK.
    let _env_lock = CONFIG_ENV_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let env_guard = EnvGuard::new();
    env_guard.set("FLEX_ODBC_CONFIG", &config);

    let library = library();

    // SAFETY: symbols resolved with the signatures the driver exports.
    let alloc: Symbol<'_, AllocHandleFn> =
        unsafe { library.get(b"SQLAllocHandle\0") }.expect("SQLAllocHandle");
    let free: Symbol<'_, FreeHandleFn> =
        unsafe { library.get(b"SQLFreeHandle\0") }.expect("SQLFreeHandle");
    let set_env_attr: Symbol<'_, SetEnvAttrFn> =
        unsafe { library.get(b"SQLSetEnvAttr\0") }.expect("SQLSetEnvAttr");
    let get_diag_rec: Symbol<'_, GetDiagRecFn> =
        unsafe { library.get(b"SQLGetDiagRec\0") }.expect("SQLGetDiagRec");
    let driver_connect: Symbol<'_, DriverConnectFn> =
        unsafe { library.get(b"SQLDriverConnect\0") }.expect("SQLDriverConnect");
    let set_cursor_name_w: Symbol<'_, SetCursorNameWFn> =
        unsafe { library.get(b"SQLSetCursorNameW\0") }.expect("SQLSetCursorNameW");
    let get_cursor_name_w: Symbol<'_, GetCursorNameWFn> =
        unsafe { library.get(b"SQLGetCursorNameW\0") }.expect("SQLGetCursorNameW");

    let mut env: SqlHandle = std::ptr::null_mut();
    let mut dbc: SqlHandle = std::ptr::null_mut();
    let mut stmt: SqlHandle = std::ptr::null_mut();
    let mut stmt2: SqlHandle = std::ptr::null_mut();

    // SAFETY: the driver owns whatever it allocates and we free it below.
    unsafe {
        assert_eq!(
            alloc(SQL_HANDLE_ENV, std::ptr::null_mut(), &mut env),
            SQL_SUCCESS
        );
        assert_eq!(
            set_env_attr(env, SQL_ATTR_ODBC_VERSION, 3usize as *mut c_void, 0),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_DBC, env, &mut dbc), SQL_SUCCESS);

        let mut input = b"DSN=mock;\0".to_vec();
        let mut output = [0u8; 128];
        let mut output_length: i16 = 0;
        assert_eq!(
            driver_connect(
                dbc,
                std::ptr::null_mut(),
                input.as_mut_ptr(),
                -3,
                output.as_mut_ptr(),
                output.len() as i16,
                &mut output_length,
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut stmt), SQL_SUCCESS);
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut stmt2), SQL_SUCCESS);

        // A stored name is read back with its untruncated unit count.
        assert_eq!(
            set_name_w(*set_cursor_name_w, stmt, &mut wide("read_back_name"), -3),
            SQL_SUCCESS
        );
        let mut buffer = [0u16; 64];
        let mut length: i16 = -1;
        assert_eq!(
            get_name_w(*get_cursor_name_w, stmt, &mut buffer, 64, &mut length),
            SQL_SUCCESS
        );
        assert_eq!(String::from_utf16_lossy(&buffer[..14]), "read_back_name");
        assert_eq!(buffer[14], 0);
        assert_eq!(length, 14);

        // BufferLength 4 keeps three units plus the NUL and warns 01004.
        let mut small = [0xFFFFu16; 8];
        let mut length: i16 = -1;
        assert_eq!(
            get_name_w(*get_cursor_name_w, stmt, &mut small, 4, &mut length),
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(&small[..3], &[b'r' as u16, b'e' as u16, b'a' as u16]);
        assert_eq!(small[3], 0);
        assert_eq!(length, 14);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"01004"
        );

        // BufferLength 1 writes only the NUL; 0 writes nothing; both warn.
        let mut one = [0xFFFFu16; 8];
        let mut length: i16 = -1;
        assert_eq!(
            get_name_w(*get_cursor_name_w, stmt, &mut one, 1, &mut length),
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(one[0], 0);
        assert_eq!(length, 14);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"01004"
        );

        let mut zero = [0u16; 8];
        let mut length: i16 = -1;
        assert_eq!(
            get_name_w(*get_cursor_name_w, stmt, &mut zero, 0, &mut length),
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(zero, [0u16; 8]);
        assert_eq!(length, 14);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"01004"
        );

        // BufferLength 15 is the exact fit: the full name plus the NUL.
        let mut exact = [0xFFFFu16; 16];
        let mut length: i16 = -1;
        assert_eq!(
            get_name_w(*get_cursor_name_w, stmt, &mut exact, 15, &mut length),
            SQL_SUCCESS
        );
        assert_eq!(String::from_utf16_lossy(&exact[..14]), "read_back_name");
        assert_eq!(exact[14], 0);
        assert_eq!(length, 14);

        // A null CursorName succeeds, writes no text, and reports the length.
        let mut length: i16 = -1;
        assert_eq!(
            get_cursor_name_w(stmt, std::ptr::null_mut(), 15, &mut length),
            SQL_SUCCESS
        );
        assert_eq!(length, 14);

        // A 6-unit BMP non-ASCII name round-trips; BufferLength 3 keeps two
        // units plus the NUL, proving the buffer is counted in units.
        assert_eq!(
            set_name_w(*set_cursor_name_w, stmt, &mut wide("é_wïde"), -3),
            SQL_SUCCESS
        );
        let mut non_ascii = [0u16; 8];
        let mut length: i16 = -1;
        assert_eq!(
            get_name_w(*get_cursor_name_w, stmt, &mut non_ascii, 7, &mut length),
            SQL_SUCCESS
        );
        assert_eq!(String::from_utf16_lossy(&non_ascii[..6]), "é_wïde");
        assert_eq!(length, 6);

        let mut short = [0xFFFFu16; 8];
        let mut length: i16 = -1;
        assert_eq!(
            get_name_w(*get_cursor_name_w, stmt, &mut short, 3, &mut length),
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(&short[..2], &wide("é_")[..2]);
        assert_eq!(short[2], 0);
        assert_eq!(length, 6);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"01004"
        );

        // A surrogate pair survives an exact-fit read but is split when it
        // straddles the unit boundary: BufferLength 4 keeps "ab" plus the lone
        // high surrogate and warns 01004.
        assert_eq!(
            set_name_w(*set_cursor_name_w, stmt, &mut wide("ab😀cd"), -3),
            SQL_SUCCESS
        );
        let mut pair = [0u16; 8];
        let mut length: i16 = -1;
        assert_eq!(
            get_name_w(*get_cursor_name_w, stmt, &mut pair, 7, &mut length),
            SQL_SUCCESS
        );
        assert_eq!(String::from_utf16_lossy(&pair[..6]), "ab😀cd");
        assert_eq!(length, 6);

        let mut split = [0xFFFFu16; 8];
        let mut length: i16 = -1;
        assert_eq!(
            get_name_w(*get_cursor_name_w, stmt, &mut split, 4, &mut length),
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(&split[..3], &[b'a' as u16, b'b' as u16, 0xD83D]);
        assert_eq!(split[3], 0);
        assert_eq!(length, 6);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"01004"
        );

        // A negative BufferLength, including SQL_NTS (-3), is HY090.
        let mut negative = [0xFFFFu16; 8];
        let mut length: i16 = -1;
        assert_eq!(
            get_name_w(*get_cursor_name_w, stmt, &mut negative, -1, &mut length),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY090"
        );
        let mut length: i16 = -1;
        assert_eq!(
            get_name_w(*get_cursor_name_w, stmt, &mut negative, -3, &mut length),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            *b"HY090"
        );

        // A fresh statement reports its generated SQL_CUR name in units.
        let mut generated = [0u16; 64];
        let mut generated_length: i16 = -1;
        assert_eq!(
            get_name_w(
                *get_cursor_name_w,
                stmt2,
                &mut generated,
                64,
                &mut generated_length
            ),
            SQL_SUCCESS
        );
        let generated = String::from_utf16_lossy(&generated[..generated_length as usize]);
        assert!(generated.starts_with("SQL_CUR"));
        assert!(generated_length > 0 && generated_length <= 18);

        // A null handle and a freed statement handle are SQL_INVALID_HANDLE.
        let mut length: i16 = -1;
        assert_eq!(
            get_cursor_name_w(std::ptr::null_mut(), buffer.as_mut_ptr(), 64, &mut length),
            SQL_INVALID_HANDLE
        );
        assert_eq!(free(SQL_HANDLE_STMT, stmt2), SQL_SUCCESS);
        let mut length: i16 = -1;
        assert_eq!(
            get_name_w(*get_cursor_name_w, stmt2, &mut buffer, 64, &mut length),
            SQL_INVALID_HANDLE
        );

        assert_eq!(free(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }

    env_guard.remove("FLEX_ODBC_CONFIG");
}

/// Encode a `&str` as UTF-16LE and append the terminating NUL unit.
fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

fn sql_func_exists(bitmap: &[u16], function_id: u16) -> bool {
    let word = usize::from(function_id >> 4);
    bitmap
        .get(word)
        .is_some_and(|value| value & (1 << (function_id & 0x000F)) != 0)
}

/// `SQLNativeSql` through the real DLL: the host-local passthrough returns the
/// input text unchanged (ANSI `SQL_NTS` or an explicit prefix), an exact fit
/// succeeds, a shorter buffer copies `BufferLength - 1` bytes plus NUL and
/// warns `01004` with the untruncated length (including `BufferLength` 0), a
/// null `OutStatementText` reports the length and succeeds even with a negative
/// `BufferLength`, and the host owns `08003`, `HY009`, `HY090`, and
/// `SQL_INVALID_HANDLE` for an unconnected/disconnected/freed DBC.
#[test]
fn native_sql_through_the_dll() {
    let mock = mock_sidecar_path();
    assert!(
        mock.is_file(),
        "mock sidecar is not built at {}; run `cargo build -p flex-odbc-test-harness`",
        mock.display()
    );

    let temp = tempfile::tempdir().expect("tempdir");
    let config = temp.path().join("driver.properties");
    std::fs::write(
        &config,
        format!(
            "implementation.cmd=\"{}\"\nprotocol.type=protobuf\nipc.mode=pipe\n",
            mock.display()
        ),
    )
    .expect("write driver.properties");

    // SAFETY: the config-using tests are serialized by CONFIG_ENV_LOCK.
    let _env_lock = CONFIG_ENV_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let env_guard = EnvGuard::new();
    env_guard.set("FLEX_ODBC_CONFIG", &config);

    let library = library();

    // SAFETY: symbols resolved with the signatures the driver exports.
    let alloc: Symbol<'_, AllocHandleFn> =
        unsafe { library.get(b"SQLAllocHandle\0") }.expect("SQLAllocHandle");
    let free: Symbol<'_, FreeHandleFn> =
        unsafe { library.get(b"SQLFreeHandle\0") }.expect("SQLFreeHandle");
    let set_env_attr: Symbol<'_, SetEnvAttrFn> =
        unsafe { library.get(b"SQLSetEnvAttr\0") }.expect("SQLSetEnvAttr");
    let get_diag_rec: Symbol<'_, GetDiagRecFn> =
        unsafe { library.get(b"SQLGetDiagRec\0") }.expect("SQLGetDiagRec");
    let driver_connect: Symbol<'_, DriverConnectFn> =
        unsafe { library.get(b"SQLDriverConnect\0") }.expect("SQLDriverConnect");
    let disconnect: Symbol<'_, DisconnectFn> =
        unsafe { library.get(b"SQLDisconnect\0") }.expect("SQLDisconnect");
    let native_sql: Symbol<'_, NativeSqlFn> =
        unsafe { library.get(b"SQLNativeSql\0") }.expect("SQLNativeSql");

    let mut env: SqlHandle = std::ptr::null_mut();
    let mut dbc: SqlHandle = std::ptr::null_mut();

    // SAFETY: the driver owns whatever it allocates and we free it below.
    unsafe {
        assert_eq!(
            alloc(SQL_HANDLE_ENV, std::ptr::null_mut(), &mut env),
            SQL_SUCCESS
        );
        assert_eq!(
            set_env_attr(env, SQL_ATTR_ODBC_VERSION, 3usize as *mut c_void, 0),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_DBC, env, &mut dbc), SQL_SUCCESS);

        let mut text = b"SELECT 1\0".to_vec();
        let mut out = [0xAAu8; 64];
        let mut length: i32 = -1;

        // An allocated but unconnected connection is 08003.
        assert_eq!(
            native_sql(
                dbc,
                text.as_mut_ptr(),
                -3,
                out.as_mut_ptr(),
                out.len() as i32,
                &mut length,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            *b"08003"
        );

        let mut input = b"DSN=mock;\0".to_vec();
        let mut output = [0u8; 128];
        let mut output_length: i16 = 0;
        assert_eq!(
            driver_connect(
                dbc,
                std::ptr::null_mut(),
                input.as_mut_ptr(),
                -3,
                output.as_mut_ptr(),
                output.len() as i16,
                &mut output_length,
                0,
            ),
            SQL_SUCCESS
        );

        // SQL_NTS returns the NUL-terminated text unchanged.
        let mut passthrough = b"select customer_id from customers\0".to_vec();
        assert_eq!(
            native_sql(
                dbc,
                passthrough.as_mut_ptr(),
                -3,
                out.as_mut_ptr(),
                out.len() as i32,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(&out[..33], b"select customer_id from customers");
        assert_eq!(out[33], 0);
        assert_eq!(length, 33);

        // An explicit TextLength selects exactly that prefix.
        let mut prefixed = b"SELECT 1 -- ignored\0".to_vec();
        assert_eq!(
            native_sql(
                dbc,
                prefixed.as_mut_ptr(),
                8,
                out.as_mut_ptr(),
                out.len() as i32,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(&out[..8], b"SELECT 1");
        assert_eq!(out[8], 0);
        assert_eq!(length, 8);

        // An exact fit (length + 1) succeeds.
        let mut exact = [0xAAu8; 9];
        assert_eq!(
            native_sql(
                dbc,
                text.as_mut_ptr(),
                -3,
                exact.as_mut_ptr(),
                9,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(&exact, b"SELECT 1\0");
        assert_eq!(length, 8);

        // BufferLength 4 keeps three bytes plus NUL, warns 01004, and reports
        // the untruncated length.
        let mut small = [0xAAu8; 8];
        assert_eq!(
            native_sql(
                dbc,
                text.as_mut_ptr(),
                -3,
                small.as_mut_ptr(),
                4,
                &mut length,
            ),
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(&small[..3], b"SEL");
        assert_eq!(small[3], 0);
        assert_eq!(length, 8);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            *b"01004"
        );

        // BufferLength 0 writes no bytes and still warns 01004.
        let mut zero = [0xAAu8; 4];
        assert_eq!(
            native_sql(
                dbc,
                text.as_mut_ptr(),
                -3,
                zero.as_mut_ptr(),
                0,
                &mut length,
            ),
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(zero, [0xAAu8; 4]);
        assert_eq!(length, 8);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            *b"01004"
        );

        // A null output reports the length and writes no text.
        assert_eq!(
            native_sql(
                dbc,
                text.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                256,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(length, 8);

        // A negative BufferLength with a null output still succeeds.
        assert_eq!(
            native_sql(
                dbc,
                text.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                -1,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(length, 8);

        // A null input is HY009.
        assert_eq!(
            native_sql(
                dbc,
                std::ptr::null_mut(),
                -3,
                out.as_mut_ptr(),
                out.len() as i32,
                &mut length,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            *b"HY009"
        );

        // A negative TextLength other than SQL_NTS is HY090.
        assert_eq!(
            native_sql(
                dbc,
                text.as_mut_ptr(),
                -1,
                out.as_mut_ptr(),
                out.len() as i32,
                &mut length,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            *b"HY090"
        );

        // A negative BufferLength with a non-null output is HY090.
        assert_eq!(
            native_sql(
                dbc,
                text.as_mut_ptr(),
                -3,
                out.as_mut_ptr(),
                -1,
                &mut length,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            *b"HY090"
        );

        // A null DBC is SQL_INVALID_HANDLE.
        assert_eq!(
            native_sql(
                std::ptr::null_mut(),
                text.as_mut_ptr(),
                -3,
                out.as_mut_ptr(),
                out.len() as i32,
                &mut length,
            ),
            SQL_INVALID_HANDLE
        );

        // After SQLDisconnect the DBC is still valid and the call is 08003.
        assert_eq!(disconnect(dbc), SQL_SUCCESS);
        assert_eq!(
            native_sql(
                dbc,
                text.as_mut_ptr(),
                -3,
                out.as_mut_ptr(),
                out.len() as i32,
                &mut length,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            *b"08003"
        );

        // A freed DBC is SQL_INVALID_HANDLE.
        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(
            native_sql(
                dbc,
                text.as_mut_ptr(),
                -3,
                out.as_mut_ptr(),
                out.len() as i32,
                &mut length,
            ),
            SQL_INVALID_HANDLE
        );
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }

    env_guard.remove("FLEX_ODBC_CONFIG");
}

/// `SQLNativeSqlW` through the real DLL: the host-local passthrough counts
/// `SQLWCHAR` units, returns the input text unchanged (`SQL_NTS` or an explicit
/// unit prefix), succeeds on an exact fit, copies `BufferLength - 1` units plus
/// NUL and warns `01004` with the untruncated unit count when the text does not
/// fit (including `BufferLength` 0 and a split surrogate pair), reports the
/// length for a null output even with a negative `BufferLength`, and owns
/// `08003`, `HY009`, `HY090`, and `SQL_INVALID_HANDLE`.
#[test]
fn native_sql_w_through_the_dll() {
    let mock = mock_sidecar_path();
    assert!(
        mock.is_file(),
        "mock sidecar is not built at {}; run `cargo build -p flex-odbc-test-harness`",
        mock.display()
    );

    let temp = tempfile::tempdir().expect("tempdir");
    let config = temp.path().join("driver.properties");
    std::fs::write(
        &config,
        format!(
            "implementation.cmd=\"{}\"\nprotocol.type=protobuf\nipc.mode=pipe\n",
            mock.display()
        ),
    )
    .expect("write driver.properties");

    // SAFETY: the config-using tests are serialized by CONFIG_ENV_LOCK.
    let _env_lock = CONFIG_ENV_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let env_guard = EnvGuard::new();
    env_guard.set("FLEX_ODBC_CONFIG", &config);

    let library = library();

    // SAFETY: symbols resolved with the signatures the driver exports.
    let alloc: Symbol<'_, AllocHandleFn> =
        unsafe { library.get(b"SQLAllocHandle\0") }.expect("SQLAllocHandle");
    let free: Symbol<'_, FreeHandleFn> =
        unsafe { library.get(b"SQLFreeHandle\0") }.expect("SQLFreeHandle");
    let set_env_attr: Symbol<'_, SetEnvAttrFn> =
        unsafe { library.get(b"SQLSetEnvAttr\0") }.expect("SQLSetEnvAttr");
    let get_diag_rec: Symbol<'_, GetDiagRecFn> =
        unsafe { library.get(b"SQLGetDiagRec\0") }.expect("SQLGetDiagRec");
    let driver_connect: Symbol<'_, DriverConnectFn> =
        unsafe { library.get(b"SQLDriverConnect\0") }.expect("SQLDriverConnect");
    let disconnect: Symbol<'_, DisconnectFn> =
        unsafe { library.get(b"SQLDisconnect\0") }.expect("SQLDisconnect");
    let native_sql_w: Symbol<'_, NativeSqlWFn> =
        unsafe { library.get(b"SQLNativeSqlW\0") }.expect("SQLNativeSqlW");

    let mut env: SqlHandle = std::ptr::null_mut();
    let mut dbc: SqlHandle = std::ptr::null_mut();

    // SAFETY: the driver owns whatever it allocates and we free it below.
    unsafe {
        assert_eq!(
            alloc(SQL_HANDLE_ENV, std::ptr::null_mut(), &mut env),
            SQL_SUCCESS
        );
        assert_eq!(
            set_env_attr(env, SQL_ATTR_ODBC_VERSION, 3usize as *mut c_void, 0),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_DBC, env, &mut dbc), SQL_SUCCESS);

        let mut text = wide("SELECT 1");
        let mut out = [0xAAAAu16; 64];
        let mut length: i32 = -1;
        let select_one: Vec<u16> = "SELECT 1".encode_utf16().collect();

        // An allocated but unconnected connection is 08003.
        assert_eq!(
            native_sql_w(
                dbc,
                text.as_mut_ptr(),
                -3,
                out.as_mut_ptr(),
                out.len() as i32,
                &mut length,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            *b"08003"
        );

        let mut input = b"DSN=mock;\0".to_vec();
        let mut output = [0u8; 128];
        let mut output_length: i16 = 0;
        assert_eq!(
            driver_connect(
                dbc,
                std::ptr::null_mut(),
                input.as_mut_ptr(),
                -3,
                output.as_mut_ptr(),
                output.len() as i16,
                &mut output_length,
                0,
            ),
            SQL_SUCCESS
        );

        // SQL_NTS returns the NUL-terminated text unchanged, in units.
        assert_eq!(
            native_sql_w(
                dbc,
                text.as_mut_ptr(),
                -3,
                out.as_mut_ptr(),
                out.len() as i32,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(&out[..8], select_one.as_slice());
        assert_eq!(out[8], 0);
        assert_eq!(length, 8);

        // An explicit TextLength selects exactly that unit prefix.
        let mut prefixed = wide("SELECT 1 -- ignored");
        assert_eq!(
            native_sql_w(
                dbc,
                prefixed.as_mut_ptr(),
                8,
                out.as_mut_ptr(),
                out.len() as i32,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(&out[..8], select_one.as_slice());
        assert_eq!(out[8], 0);
        assert_eq!(length, 8);

        // TextLength 10 selects ten units, including a whole surrogate pair.
        let mut non_bmp = wide("SELECT '😀'");
        let non_bmp_units: Vec<u16> = "SELECT '😀'".encode_utf16().collect();
        assert_eq!(
            native_sql_w(
                dbc,
                non_bmp.as_mut_ptr(),
                10,
                out.as_mut_ptr(),
                out.len() as i32,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(&out[..10], &non_bmp_units[..10]);
        assert_eq!(out[10], 0);
        assert_eq!(length, 10);

        // An exact fit (units + 1) succeeds.
        let mut exact = [0xAAAAu16; 9];
        assert_eq!(
            native_sql_w(
                dbc,
                text.as_mut_ptr(),
                -3,
                exact.as_mut_ptr(),
                9,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(&exact[..8], select_one.as_slice());
        assert_eq!(exact[8], 0);
        assert_eq!(length, 8);

        // BufferLength 4 keeps three units plus NUL, warns 01004, and reports
        // the untruncated unit count.
        let mut small = [0xAAAAu16; 8];
        assert_eq!(
            native_sql_w(
                dbc,
                text.as_mut_ptr(),
                -3,
                small.as_mut_ptr(),
                4,
                &mut length,
            ),
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(&small[..3], &select_one[..3]);
        assert_eq!(small[3], 0);
        assert_eq!(length, 8);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            *b"01004"
        );

        // BufferLength 0 writes no units and still warns 01004.
        let mut zero = [0xAAAAu16; 4];
        assert_eq!(
            native_sql_w(
                dbc,
                text.as_mut_ptr(),
                -3,
                zero.as_mut_ptr(),
                0,
                &mut length,
            ),
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(zero, [0xAAAAu16; 4]);
        assert_eq!(length, 8);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            *b"01004"
        );

        // A null output reports the length and writes no text.
        assert_eq!(
            native_sql_w(
                dbc,
                text.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                256,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(length, 8);

        // A negative BufferLength with a null output still succeeds.
        assert_eq!(
            native_sql_w(
                dbc,
                text.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                -1,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(length, 8);

        // The non-BMP round trip reports 11 units, not 22 bytes.
        let mut wide_out = [0xAAAAu16; 12];
        assert_eq!(
            native_sql_w(
                dbc,
                non_bmp.as_mut_ptr(),
                -3,
                wide_out.as_mut_ptr(),
                12,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(&wide_out[..11], non_bmp_units.as_slice());
        assert_eq!(wide_out[11], 0);
        assert_eq!(length, 11);

        // BufferLength 10 splits the pair: nine units end in the lone high
        // surrogate, and the untruncated unit count is 11.
        let mut split = [0xAAAAu16; 12];
        assert_eq!(
            native_sql_w(
                dbc,
                non_bmp.as_mut_ptr(),
                -3,
                split.as_mut_ptr(),
                10,
                &mut length,
            ),
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(&split[..8], &non_bmp_units[..8]);
        assert_eq!(split[8], 0xD83D);
        assert_eq!(split[9], 0);
        assert_eq!(length, 11);
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            *b"01004"
        );

        // A null input is HY009.
        assert_eq!(
            native_sql_w(
                dbc,
                std::ptr::null_mut(),
                -3,
                out.as_mut_ptr(),
                out.len() as i32,
                &mut length,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            *b"HY009"
        );

        // A negative TextLength other than SQL_NTS is HY090.
        assert_eq!(
            native_sql_w(
                dbc,
                text.as_mut_ptr(),
                -1,
                out.as_mut_ptr(),
                out.len() as i32,
                &mut length,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            *b"HY090"
        );

        // A negative BufferLength with a non-null output is HY090.
        assert_eq!(
            native_sql_w(
                dbc,
                text.as_mut_ptr(),
                -3,
                out.as_mut_ptr(),
                -1,
                &mut length,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            *b"HY090"
        );

        // A null DBC is SQL_INVALID_HANDLE.
        assert_eq!(
            native_sql_w(
                std::ptr::null_mut(),
                text.as_mut_ptr(),
                -3,
                out.as_mut_ptr(),
                out.len() as i32,
                &mut length,
            ),
            SQL_INVALID_HANDLE
        );

        // After SQLDisconnect the DBC is still valid and the call is 08003.
        assert_eq!(disconnect(dbc), SQL_SUCCESS);
        assert_eq!(
            native_sql_w(
                dbc,
                text.as_mut_ptr(),
                -3,
                out.as_mut_ptr(),
                out.len() as i32,
                &mut length,
            ),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            *b"08003"
        );

        // A freed DBC is SQL_INVALID_HANDLE.
        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(
            native_sql_w(
                dbc,
                text.as_mut_ptr(),
                -3,
                out.as_mut_ptr(),
                out.len() as i32,
                &mut length,
            ),
            SQL_INVALID_HANDLE
        );
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }

    env_guard.remove("FLEX_ODBC_CONFIG");
}

/// The SQLSTATE of the first diagnostic record.
fn diagnostic_state(get_diag_rec: GetDiagRecFn, handle_type: i16, handle: SqlHandle) -> [u8; 5] {
    let mut state = [0u8; 6];
    let mut native_error: i32 = 0;
    let mut message = [0u8; 64];
    let mut length: i16 = 0;
    // SAFETY: buffers are sized for the call.
    let return_code = unsafe {
        get_diag_rec(
            handle_type,
            handle,
            1,
            state.as_mut_ptr(),
            &mut native_error,
            message.as_mut_ptr(),
            message.len() as i16,
            &mut length,
        )
    };
    // A long message is truncated to this buffer, which still returns the
    // record with SQL_SUCCESS_WITH_INFO.
    assert!(
        return_code == SQL_SUCCESS || return_code == SQL_SUCCESS_WITH_INFO,
        "missing diagnostic record (SQLGetDiagRec returned {return_code})"
    );
    let mut sql_state = [0u8; 5];
    sql_state.copy_from_slice(&state[..5]);
    sql_state
}

/// The return code of `SQLGetDiagRec` for record 1, used to assert an empty
/// diagnostic sink.
fn diagnostic_return(get_diag_rec: GetDiagRecFn, handle_type: i16, handle: SqlHandle) -> SqlReturn {
    let mut state = [0u8; 6];
    let mut native_error: i32 = 0;
    let mut message = [0u8; 64];
    let mut length: i16 = 0;
    // SAFETY: buffers are sized for the call.
    unsafe {
        get_diag_rec(
            handle_type,
            handle,
            1,
            state.as_mut_ptr(),
            &mut native_error,
            message.as_mut_ptr(),
            message.len() as i16,
            &mut length,
        )
    }
}

/// An integer descriptor field's value travels in `ValuePtr` itself, not in
/// the memory it points at.
fn descriptor_integer(value: isize) -> *mut c_void {
    value as usize as *mut c_void
}

/// Execute a query and fetch its first row through the DLL.
///
/// # Safety
///
/// The statement handle is live and the SQL text is NUL-terminated.
unsafe fn positioned(exec_direct: ExecDirectFn, fetch: FetchFn, stmt: SqlHandle, sql: &[u8]) {
    let mut text = sql.to_vec();
    assert_eq!(
        unsafe { exec_direct(stmt, text.as_mut_ptr(), -3) },
        SQL_SUCCESS
    );
    assert_eq!(unsafe { fetch(stmt) }, SQL_SUCCESS);
}

/// Descriptor field access through the real DLL: the implicit descriptor
/// handles, header and record reads, the read-only rule, and the error paths.
#[test]
fn get_desc_field_through_the_dll() {
    let mock = mock_sidecar_path();
    assert!(
        mock.is_file(),
        "mock sidecar is not built at {}; run `cargo build -p flex-odbc-test-harness`",
        mock.display()
    );

    let temp = tempfile::tempdir().expect("tempdir");
    let config = temp.path().join("driver.properties");
    std::fs::write(
        &config,
        format!(
            "implementation.cmd=\"{}\"\nprotocol.type=protobuf\nipc.mode=pipe\n",
            mock.display()
        ),
    )
    .expect("write driver.properties");

    // SAFETY: the config-using tests are serialized by CONFIG_ENV_LOCK.
    let _env_lock = CONFIG_ENV_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let env_guard = EnvGuard::new();
    env_guard.set("FLEX_ODBC_CONFIG", &config);

    let library = library();

    // SAFETY: symbols resolved with the signatures the driver exports.
    let alloc: Symbol<'_, AllocHandleFn> =
        unsafe { library.get(b"SQLAllocHandle\0") }.expect("SQLAllocHandle");
    let free: Symbol<'_, FreeHandleFn> =
        unsafe { library.get(b"SQLFreeHandle\0") }.expect("SQLFreeHandle");
    let set_env_attr: Symbol<'_, SetEnvAttrFn> =
        unsafe { library.get(b"SQLSetEnvAttr\0") }.expect("SQLSetEnvAttr");
    let get_diag_rec: Symbol<'_, GetDiagRecFn> =
        unsafe { library.get(b"SQLGetDiagRec\0") }.expect("SQLGetDiagRec");
    let driver_connect: Symbol<'_, DriverConnectFn> =
        unsafe { library.get(b"SQLDriverConnect\0") }.expect("SQLDriverConnect");
    let exec_direct: Symbol<'_, ExecDirectFn> =
        unsafe { library.get(b"SQLExecDirect\0") }.expect("SQLExecDirect");
    let bind_col: Symbol<'_, BindColFn> =
        unsafe { library.get(b"SQLBindCol\0") }.expect("SQLBindCol");
    let bind_parameter: Symbol<'_, BindParameterFn> =
        unsafe { library.get(b"SQLBindParameter\0") }.expect("SQLBindParameter");
    let get_stmt_attr: Symbol<'_, GetAttrFn> =
        unsafe { library.get(b"SQLGetStmtAttr\0") }.expect("SQLGetStmtAttr");
    let set_stmt_attr: Symbol<'_, SetAttrFn> =
        unsafe { library.get(b"SQLSetStmtAttr\0") }.expect("SQLSetStmtAttr");
    let get_desc_field: Symbol<'_, GetDescFieldFn> =
        unsafe { library.get(b"SQLGetDescField\0") }.expect("SQLGetDescField");
    let set_desc_field: Symbol<'_, SetDescFieldFn> =
        unsafe { library.get(b"SQLSetDescField\0") }.expect("SQLSetDescField");

    let mut env: SqlHandle = std::ptr::null_mut();
    let mut dbc: SqlHandle = std::ptr::null_mut();
    let mut stmt: SqlHandle = std::ptr::null_mut();

    // SAFETY: the driver owns whatever it allocates; every handle is freed
    // below (the statement before the connection).
    unsafe {
        assert_eq!(
            alloc(SQL_HANDLE_ENV, std::ptr::null_mut(), &mut env),
            SQL_SUCCESS
        );
        assert_eq!(
            set_env_attr(env, SQL_ATTR_ODBC_VERSION, 3usize as *mut c_void, 0),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_DBC, env, &mut dbc), SQL_SUCCESS);
        let mut input = b"DSN=mock;\0".to_vec();
        let mut output = [0u8; 128];
        let mut output_length: i16 = 0;
        assert_eq!(
            driver_connect(
                dbc,
                std::ptr::null_mut(),
                input.as_mut_ptr(),
                -3,
                output.as_mut_ptr(),
                output.len() as i16,
                &mut output_length,
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut stmt), SQL_SUCCESS);

        // The four implicit descriptor attributes return stable non-null
        // tokens at SQLULEN width.
        let mut ard: SqlHandle = std::ptr::null_mut();
        let mut apd: SqlHandle = std::ptr::null_mut();
        let mut ird: SqlHandle = std::ptr::null_mut();
        let mut ipd: SqlHandle = std::ptr::null_mut();
        for (attribute, slot) in [
            (SQL_ATTR_APP_ROW_DESC, &mut ard as *mut SqlHandle),
            (SQL_ATTR_APP_PARAM_DESC, &mut apd as *mut SqlHandle),
            (SQL_ATTR_IMP_ROW_DESC, &mut ird as *mut SqlHandle),
            (SQL_ATTR_IMP_PARAM_DESC, &mut ipd as *mut SqlHandle),
        ] {
            assert_eq!(
                get_stmt_attr(stmt, attribute, slot.cast(), 0, std::ptr::null_mut()),
                SQL_SUCCESS
            );
            assert!(!(*slot).is_null(), "attribute {attribute} handle");
        }

        let mut small: i16 = -1;
        assert_eq!(
            get_desc_field(
                ard,
                0,
                SQL_DESC_ALLOC_TYPE,
                (&mut small as *mut i16).cast(),
                0,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(small, SQL_DESC_ALLOC_AUTO as i16);

        // ARD header defaults.
        let mut count: i16 = -1;
        assert_eq!(
            get_desc_field(
                ard,
                0,
                SQL_DESC_COUNT,
                (&mut count as *mut i16).cast(),
                0,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(count, 0);
        let mut array_size: usize = 0;
        assert_eq!(
            get_desc_field(
                ard,
                0,
                SQL_DESC_ARRAY_SIZE,
                (&mut array_size as *mut usize).cast(),
                0,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(array_size, 1);
        let mut bind_type: i32 = -1;
        assert_eq!(
            get_desc_field(
                ard,
                0,
                SQL_DESC_BIND_TYPE,
                (&mut bind_type as *mut i32).cast(),
                0,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(bind_type, 0);
        let mut pointer: *mut c_void = std::ptr::null_mut();
        for (field, slot) in [
            (SQL_DESC_ARRAY_STATUS_PTR, &mut pointer as *mut *mut c_void),
            (SQL_DESC_BIND_OFFSET_PTR, &mut pointer as *mut *mut c_void),
        ] {
            assert_eq!(
                get_desc_field(ard, 0, field, slot.cast(), 0, std::ptr::null_mut()),
                SQL_SUCCESS
            );
            assert!((*slot).is_null(), "header pointer {field}");
        }

        // An explicit descriptor reports the user allocation type.
        let mut explicit: SqlHandle = std::ptr::null_mut();
        assert_eq!(alloc(SQL_HANDLE_DESC, dbc, &mut explicit), SQL_SUCCESS);
        assert_eq!(
            get_desc_field(
                explicit,
                0,
                SQL_DESC_ALLOC_TYPE,
                (&mut small as *mut i16).cast(),
                0,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(small, SQL_DESC_ALLOC_USER as i16);
        // A header field ignores RecNumber: record 7 still reads the header.
        let mut explicit_count: i16 = -1;
        assert_eq!(
            get_desc_field(
                explicit,
                7,
                SQL_DESC_COUNT,
                (&mut explicit_count as *mut i16).cast(),
                0,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(explicit_count, 0);
        // A standalone explicit descriptor keeps its diagnostics on the
        // descriptor handle: grow it to one record, then read an unknown
        // record field.
        assert_eq!(
            set_desc_field(explicit, 0, SQL_DESC_COUNT, descriptor_integer(1), 0),
            SQL_SUCCESS
        );
        assert_eq!(
            get_desc_field(
                explicit,
                1,
                9999,
                (&mut small as *mut i16).cast(),
                0,
                std::ptr::null_mut(),
            ),
            SQL_ERROR
        );
        assert_eq!(
            &diagnostic_state(*get_diag_rec, SQL_HANDLE_DESC, explicit),
            b"HY091"
        );
        assert_eq!(free(SQL_HANDLE_DESC, explicit), SQL_SUCCESS);

        // An unset IPD or IRD rows-processed header is SQL_SUCCESS with the
        // null pointer. The reference types it SQLULEN * with an IRD/IPD null
        // default; the capture's HY091 is a documented deviation.
        for descriptor in [ipd, ird] {
            let mut rows_processed: *mut c_void = std::ptr::dangling_mut::<c_void>();
            assert_eq!(
                get_desc_field(
                    descriptor,
                    0,
                    SQL_DESC_ROWS_PROCESSED_PTR,
                    (&mut rows_processed as *mut *mut c_void).cast(),
                    0,
                    std::ptr::null_mut(),
                ),
                SQL_SUCCESS
            );
            assert!(rows_processed.is_null(), "rows processed default");
        }

        // The implicit descriptors cannot be freed directly.
        assert_eq!(free(SQL_HANDLE_DESC, ard), SQL_ERROR);
        assert_eq!(
            &diagnostic_state(*get_diag_rec, SQL_HANDLE_DESC, ard),
            b"HY017"
        );
        // ...and stay live.
        assert_eq!(
            get_desc_field(
                ard,
                0,
                SQL_DESC_COUNT,
                (&mut count as *mut i16).cast(),
                0,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );

        // An empty record list answers SQL_NO_DATA; a header read ignores the
        // record number, and a negative record number follows the captured
        // rules.
        assert_eq!(
            get_desc_field(
                ard,
                1,
                SQL_DESC_CONCISE_TYPE,
                (&mut small as *mut i16).cast(),
                0,
                std::ptr::null_mut(),
            ),
            SQL_NO_DATA
        );
        let mut header_count: i16 = -1;
        assert_eq!(
            get_desc_field(
                ard,
                7,
                SQL_DESC_COUNT,
                (&mut header_count as *mut i16).cast(),
                0,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(header_count, 0);
        assert_eq!(
            get_desc_field(
                ard,
                -1,
                SQL_DESC_CONCISE_TYPE,
                (&mut small as *mut i16).cast(),
                0,
                std::ptr::null_mut(),
            ),
            SQL_ERROR
        );
        assert_eq!(
            &diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            b"07009"
        );

        // The IRD rejects bookmark record 0 and reports HY007 before prepare.
        assert_eq!(
            get_desc_field(
                ird,
                0,
                SQL_DESC_CONCISE_TYPE,
                (&mut small as *mut i16).cast(),
                0,
                std::ptr::null_mut(),
            ),
            SQL_ERROR
        );
        assert_eq!(
            &diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            b"07009"
        );
        assert_eq!(
            get_desc_field(
                ird,
                1,
                SQL_DESC_CONCISE_TYPE,
                (&mut small as *mut i16).cast(),
                0,
                std::ptr::null_mut(),
            ),
            SQL_NO_DATA
        );
        assert_eq!(
            &diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            b"HY007"
        );
        // The implicit descriptor's own sink no longer holds the diagnostic.
        assert_eq!(
            diagnostic_return(*get_diag_rec, SQL_HANDLE_DESC, ird),
            SQL_NO_DATA
        );

        // Bind channel 1 before executing, then read the ARD binding fields.
        let mut target = [0u8; 32];
        let mut indicator: isize = 0;
        assert_eq!(
            bind_col(
                stmt,
                1,
                SQL_C_CHAR,
                target.as_mut_ptr().cast(),
                target.len() as isize,
                &mut indicator,
            ),
            SQL_SUCCESS
        );
        let mut octet: isize = -1;
        assert_eq!(
            get_desc_field(
                ard,
                1,
                SQL_DESC_OCTET_LENGTH,
                (&mut octet as *mut isize).cast(),
                0,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(octet, 32);
        assert_eq!(
            get_desc_field(
                ard,
                1,
                SQL_DESC_DATA_PTR,
                (&mut pointer as *mut *mut c_void).cast(),
                0,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert!(!pointer.is_null());
        assert_eq!(
            get_desc_field(
                ard,
                1,
                SQL_DESC_INDICATOR_PTR,
                (&mut pointer as *mut *mut c_void).cast(),
                0,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert!(!pointer.is_null());
        // An unknown field on a populated record is HY091.
        assert_eq!(
            get_desc_field(
                ard,
                1,
                9999,
                (&mut small as *mut i16).cast(),
                0,
                std::ptr::null_mut(),
            ),
            SQL_ERROR
        );
        assert_eq!(
            &diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            b"HY091"
        );

        // Execute a modeled query and read IRD record 1.
        let mut sql = b"select customer_id, name, country, created_at, credit_limit, active, \
                        rating from customers order by customer_id\0"
            .to_vec();
        assert_eq!(exec_direct(stmt, sql.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(
            get_desc_field(
                ird,
                1,
                SQL_DESC_CONCISE_TYPE,
                (&mut small as *mut i16).cast(),
                0,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(small, 4);
        let mut name = [0u8; 256];
        let mut name_length: i32 = 0;
        assert_eq!(
            get_desc_field(
                ird,
                1,
                SQL_DESC_NAME,
                name.as_mut_ptr().cast(),
                name.len() as i32,
                &mut name_length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(&name[..name_length as usize], b"customer_id");
        assert_eq!(name_length, 11);
        // A negative character buffer length is HY090.
        assert_eq!(
            get_desc_field(
                ird,
                1,
                SQL_DESC_NAME,
                name.as_mut_ptr().cast(),
                -1,
                &mut name_length,
            ),
            SQL_ERROR
        );
        assert_eq!(
            &diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            b"HY090"
        );

        // A parameter populates the APD and the IPD.
        let mut value: i32 = 0;
        let mut parameter_indicator: isize = 0;
        assert_eq!(
            bind_parameter(
                stmt,
                1,
                1,
                SQL_C_SLONG,
                4,
                10usize,
                0,
                (&mut value as *mut i32).cast(),
                4,
                &mut parameter_indicator,
            ),
            SQL_SUCCESS
        );
        assert_eq!(
            get_desc_field(
                apd,
                1,
                SQL_DESC_CONCISE_TYPE,
                (&mut small as *mut i16).cast(),
                0,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(small, SQL_C_SLONG);
        assert_eq!(
            get_desc_field(
                apd,
                1,
                SQL_DESC_OCTET_LENGTH,
                (&mut octet as *mut isize).cast(),
                0,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(octet, 4);
        pointer = std::ptr::null_mut();
        assert_eq!(
            get_desc_field(
                apd,
                1,
                SQL_DESC_OCTET_LENGTH_PTR,
                (&mut pointer as *mut *mut c_void).cast(),
                0,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert!(!pointer.is_null());
        assert_eq!(
            get_desc_field(
                ipd,
                1,
                SQL_DESC_PARAMETER_TYPE,
                (&mut small as *mut i16).cast(),
                0,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(small, 1);

        // The implementation descriptors are read-only.
        assert_eq!(
            set_stmt_attr(stmt, SQL_ATTR_IMP_ROW_DESC, std::ptr::null_mut(), 0),
            SQL_ERROR
        );
        assert_eq!(
            &diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            b"HY017"
        );

        // Freeing the statement invalidates its implicit tokens.
        assert_eq!(free(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
        assert_eq!(
            get_desc_field(
                ird,
                1,
                SQL_DESC_CONCISE_TYPE,
                (&mut small as *mut i16).cast(),
                0,
                std::ptr::null_mut(),
            ),
            SQL_INVALID_HANDLE
        );

        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }

    env_guard.remove("FLEX_ODBC_CONFIG");
}

/// `SQLGetDescRec` through the real DLL: the seven record fields, the
/// `SQL_DESC_OCTET_LENGTH` length rule, the IRD prepared-state gate, name
/// truncation, the bookmark/index rules, and the explicit-descriptor defaults.
#[test]
fn get_desc_rec_through_the_dll() {
    let mock = mock_sidecar_path();
    assert!(
        mock.is_file(),
        "mock sidecar is not built at {}; run `cargo build -p flex-odbc-test-harness`",
        mock.display()
    );

    let temp = tempfile::tempdir().expect("tempdir");
    let config = temp.path().join("driver.properties");
    std::fs::write(
        &config,
        format!(
            "implementation.cmd=\"{}\"\nprotocol.type=protobuf\nipc.mode=pipe\n",
            mock.display()
        ),
    )
    .expect("write driver.properties");

    // SAFETY: the config-using tests are serialized by CONFIG_ENV_LOCK.
    let _env_lock = CONFIG_ENV_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let env_guard = EnvGuard::new();
    env_guard.set("FLEX_ODBC_CONFIG", &config);

    let library = library();

    // SAFETY: symbols resolved with the signatures the driver exports.
    let alloc: Symbol<'_, AllocHandleFn> =
        unsafe { library.get(b"SQLAllocHandle\0") }.expect("SQLAllocHandle");
    let free: Symbol<'_, FreeHandleFn> =
        unsafe { library.get(b"SQLFreeHandle\0") }.expect("SQLFreeHandle");
    let set_env_attr: Symbol<'_, SetEnvAttrFn> =
        unsafe { library.get(b"SQLSetEnvAttr\0") }.expect("SQLSetEnvAttr");
    let get_diag_rec: Symbol<'_, GetDiagRecFn> =
        unsafe { library.get(b"SQLGetDiagRec\0") }.expect("SQLGetDiagRec");
    let driver_connect: Symbol<'_, DriverConnectFn> =
        unsafe { library.get(b"SQLDriverConnect\0") }.expect("SQLDriverConnect");
    let prepare: Symbol<'_, PrepareFn> =
        unsafe { library.get(b"SQLPrepare\0") }.expect("SQLPrepare");
    let get_stmt_attr: Symbol<'_, GetAttrFn> =
        unsafe { library.get(b"SQLGetStmtAttr\0") }.expect("SQLGetStmtAttr");
    let set_desc_field: Symbol<'_, SetDescFieldFn> =
        unsafe { library.get(b"SQLSetDescField\0") }.expect("SQLSetDescField");
    let get_desc_rec: Symbol<'_, GetDescRecFn> =
        unsafe { library.get(b"SQLGetDescRec\0") }.expect("SQLGetDescRec");

    let mut env: SqlHandle = std::ptr::null_mut();
    let mut dbc: SqlHandle = std::ptr::null_mut();
    let mut stmt: SqlHandle = std::ptr::null_mut();
    let mut desc: SqlHandle = std::ptr::null_mut();

    // SAFETY: the driver owns whatever it allocates; every handle is freed
    // below (the descriptor and statement before the connection).
    unsafe {
        assert_eq!(
            alloc(SQL_HANDLE_ENV, std::ptr::null_mut(), &mut env),
            SQL_SUCCESS
        );
        assert_eq!(
            set_env_attr(env, SQL_ATTR_ODBC_VERSION, 3usize as *mut c_void, 0),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_DBC, env, &mut dbc), SQL_SUCCESS);
        let mut input = b"DSN=mock;\0".to_vec();
        let mut output = [0u8; 128];
        let mut output_length: i16 = 0;
        assert_eq!(
            driver_connect(
                dbc,
                std::ptr::null_mut(),
                input.as_mut_ptr(),
                -3,
                output.as_mut_ptr(),
                output.len() as i16,
                &mut output_length,
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut stmt), SQL_SUCCESS);
        assert_eq!(alloc(SQL_HANDLE_DESC, dbc, &mut desc), SQL_SUCCESS);

        let mut ird: SqlHandle = std::ptr::null_mut();
        assert_eq!(
            get_stmt_attr(
                stmt,
                SQL_ATTR_IMP_ROW_DESC,
                (&mut ird as *mut SqlHandle).cast(),
                0,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );

        let mut text: i16 = 0;
        let mut typ: i16 = 0;
        let mut sub: i16 = 0;
        let mut length: isize = 0;
        let mut precision: i16 = 0;
        let mut scale: i16 = 0;
        let mut nullable: i16 = 0;
        let mut name = [0u8; 64];

        // An IRD record before prepare is SQL_NO_DATA with HY007.
        assert_eq!(
            get_desc_rec(
                ird,
                1,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                &mut typ,
                &mut sub,
                &mut length,
                &mut precision,
                &mut scale,
                &mut nullable,
            ),
            SQL_NO_DATA
        );
        assert_eq!(
            &diagnostic_state(*get_diag_rec, SQL_HANDLE_DESC, ird),
            b"HY007"
        );

        let mut query = b"select customer_id, name from customers order by customer_id\0".to_vec();
        assert_eq!(prepare(stmt, query.as_mut_ptr(), -3), SQL_SUCCESS);

        // The prepared IRD's integer record: TypePtr 4, SubTypePtr 0,
        // LengthPtr 4 (SQL_DESC_OCTET_LENGTH), Precision 10, Nullable 0.
        assert_eq!(
            get_desc_rec(
                ird,
                1,
                name.as_mut_ptr(),
                name.len() as i16,
                &mut text,
                &mut typ,
                &mut sub,
                &mut length,
                &mut precision,
                &mut scale,
                &mut nullable,
            ),
            SQL_SUCCESS
        );
        assert_eq!(&name[..11], b"customer_id");
        assert_eq!(text, 11);
        assert_eq!(typ, 4);
        assert_eq!(sub, 0);
        assert_eq!(length, 4);
        assert_eq!(precision, 10);
        assert_eq!(scale, 0);
        assert_eq!(nullable, 0);

        // A short buffer truncates and warns 01004.
        name.fill(0);
        assert_eq!(
            get_desc_rec(
                ird,
                1,
                name.as_mut_ptr(),
                4,
                &mut text,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(&name[..4], b"cus\0");
        assert_eq!(text, 11);
        assert_eq!(
            &diagnostic_state(*get_diag_rec, SQL_HANDLE_DESC, ird),
            b"01004"
        );

        // BufferLength 0 writes no text but still reports truncation.
        name.fill(0xAA);
        assert_eq!(
            get_desc_rec(
                ird,
                1,
                name.as_mut_ptr(),
                0,
                &mut text,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(text, 11);
        assert!(name.iter().all(|&byte| byte == 0xAA));

        // A negative character BufferLength is HY090.
        assert_eq!(
            get_desc_rec(
                ird,
                1,
                name.as_mut_ptr(),
                -1,
                &mut text,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            ),
            SQL_ERROR
        );
        assert_eq!(
            &diagnostic_state(*get_diag_rec, SQL_HANDLE_DESC, ird),
            b"HY090"
        );

        // Record 0 is the bookmark: rejected on the IRD, accepted on an
        // explicit descriptor; a negative record and a record past the count
        // are errors / SQL_NO_DATA.
        assert_eq!(
            get_desc_rec(
                ird,
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            ),
            SQL_ERROR
        );
        assert_eq!(
            get_desc_rec(
                desc,
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(
            get_desc_rec(
                desc,
                -1,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            ),
            SQL_ERROR
        );
        assert_eq!(
            get_desc_rec(
                desc,
                5,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            ),
            SQL_NO_DATA
        );

        // An unwritten explicit record reports SQL_C_DEFAULT (99); a written
        // one reads back its type and octet length.
        assert_eq!(
            set_desc_field(desc, 0, SQL_DESC_COUNT, descriptor_integer(2), 0,),
            SQL_SUCCESS
        );
        assert_eq!(
            get_desc_rec(
                desc,
                2,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                &mut typ,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(typ, 99);

        assert_eq!(
            set_desc_field(desc, 1, SQL_DESC_CONCISE_TYPE, descriptor_integer(4), 0,),
            SQL_SUCCESS
        );
        assert_eq!(
            set_desc_field(desc, 1, SQL_DESC_OCTET_LENGTH, descriptor_integer(4), 0,),
            SQL_SUCCESS
        );
        assert_eq!(
            get_desc_rec(
                desc,
                1,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                &mut typ,
                &mut sub,
                &mut length,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(typ, 4);
        assert_eq!(sub, 0);
        assert_eq!(length, 4);

        // A null descriptor handle and a statement handle are invalid.
        assert_eq!(
            get_desc_rec(
                std::ptr::null_mut(),
                1,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            ),
            SQL_INVALID_HANDLE
        );
        assert_eq!(
            get_desc_rec(
                stmt,
                1,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            ),
            SQL_INVALID_HANDLE
        );

        assert_eq!(free(SQL_HANDLE_DESC, desc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }

    env_guard.remove("FLEX_ODBC_CONFIG");
}

/// `SQLGetDescRecW` through the real DLL: a UTF-16LE name counted in
/// `SQLWCHAR` units, unit-boundary truncation (zero and odd lengths), the
/// bookmark/record guards, explicit-descriptor round trip, and handle errors.
#[test]
fn get_desc_rec_w_through_the_dll() {
    let mock = mock_sidecar_path();
    assert!(
        mock.is_file(),
        "mock sidecar is not built at {}; run `cargo build -p flex-odbc-test-harness`",
        mock.display()
    );

    let temp = tempfile::tempdir().expect("tempdir");
    let config = temp.path().join("driver.properties");
    std::fs::write(
        &config,
        format!(
            "implementation.cmd=\"{}\"\nprotocol.type=protobuf\nipc.mode=pipe\n",
            mock.display()
        ),
    )
    .expect("write driver.properties");

    // SAFETY: the config-using tests are serialized by CONFIG_ENV_LOCK.
    let _env_lock = CONFIG_ENV_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let env_guard = EnvGuard::new();
    env_guard.set("FLEX_ODBC_CONFIG", &config);

    let library = library();

    // SAFETY: symbols resolved with the signatures the driver exports.
    let alloc: Symbol<'_, AllocHandleFn> =
        unsafe { library.get(b"SQLAllocHandle\0") }.expect("SQLAllocHandle");
    let free: Symbol<'_, FreeHandleFn> =
        unsafe { library.get(b"SQLFreeHandle\0") }.expect("SQLFreeHandle");
    let set_env_attr: Symbol<'_, SetEnvAttrFn> =
        unsafe { library.get(b"SQLSetEnvAttr\0") }.expect("SQLSetEnvAttr");
    let get_diag_rec: Symbol<'_, GetDiagRecFn> =
        unsafe { library.get(b"SQLGetDiagRec\0") }.expect("SQLGetDiagRec");
    let driver_connect: Symbol<'_, DriverConnectFn> =
        unsafe { library.get(b"SQLDriverConnect\0") }.expect("SQLDriverConnect");
    let prepare: Symbol<'_, PrepareFn> =
        unsafe { library.get(b"SQLPrepare\0") }.expect("SQLPrepare");
    let get_stmt_attr: Symbol<'_, GetAttrFn> =
        unsafe { library.get(b"SQLGetStmtAttr\0") }.expect("SQLGetStmtAttr");
    let set_desc_field: Symbol<'_, SetDescFieldFn> =
        unsafe { library.get(b"SQLSetDescField\0") }.expect("SQLSetDescField");
    let get_desc_rec_w: Symbol<'_, GetDescRecWFn> =
        unsafe { library.get(b"SQLGetDescRecW\0") }.expect("SQLGetDescRecW");

    let mut env: SqlHandle = std::ptr::null_mut();
    let mut dbc: SqlHandle = std::ptr::null_mut();
    let mut stmt: SqlHandle = std::ptr::null_mut();
    let mut desc: SqlHandle = std::ptr::null_mut();

    // SAFETY: the driver owns whatever it allocates; every handle is freed
    // below (the descriptor and statement before the connection).
    unsafe {
        assert_eq!(
            alloc(SQL_HANDLE_ENV, std::ptr::null_mut(), &mut env),
            SQL_SUCCESS
        );
        assert_eq!(
            set_env_attr(env, SQL_ATTR_ODBC_VERSION, 3usize as *mut c_void, 0),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_DBC, env, &mut dbc), SQL_SUCCESS);
        let mut input = b"DSN=mock;\0".to_vec();
        let mut output = [0u8; 128];
        let mut output_length: i16 = 0;
        assert_eq!(
            driver_connect(
                dbc,
                std::ptr::null_mut(),
                input.as_mut_ptr(),
                -3,
                output.as_mut_ptr(),
                output.len() as i16,
                &mut output_length,
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut stmt), SQL_SUCCESS);
        assert_eq!(alloc(SQL_HANDLE_DESC, dbc, &mut desc), SQL_SUCCESS);

        let mut ird: SqlHandle = std::ptr::null_mut();
        assert_eq!(
            get_stmt_attr(
                stmt,
                SQL_ATTR_IMP_ROW_DESC,
                (&mut ird as *mut SqlHandle).cast(),
                0,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );

        let mut text: i16 = 0;
        let mut typ: i16 = 0;
        let mut sub: i16 = 0;
        let mut length: isize = 0;
        let mut precision: i16 = 0;
        let mut scale: i16 = 0;
        let mut nullable: i16 = 0;
        let mut name = [0u16; 64];

        // An IRD record before prepare is SQL_NO_DATA with HY007.
        assert_eq!(
            get_desc_rec_w(
                ird,
                1,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                &mut typ,
                &mut sub,
                &mut length,
                &mut precision,
                &mut scale,
                &mut nullable,
            ),
            SQL_NO_DATA
        );
        assert_eq!(
            &diagnostic_state(*get_diag_rec, SQL_HANDLE_DESC, ird),
            b"HY007"
        );

        let mut query = b"select customer_id, name from customers order by customer_id\0".to_vec();
        assert_eq!(prepare(stmt, query.as_mut_ptr(), -3), SQL_SUCCESS);

        // The prepared IRD's integer record: the name is counted in units.
        assert_eq!(
            get_desc_rec_w(
                ird,
                1,
                name.as_mut_ptr(),
                name.len() as i16,
                &mut text,
                &mut typ,
                &mut sub,
                &mut length,
                &mut precision,
                &mut scale,
                &mut nullable,
            ),
            SQL_SUCCESS
        );
        assert_eq!(
            &name[..11],
            "customer_id".encode_utf16().collect::<Vec<_>>().as_slice()
        );
        assert_eq!(name[11], 0);
        assert_eq!(text, 11);
        assert_eq!(typ, 4);
        assert_eq!(sub, 0);
        assert_eq!(length, 4);
        assert_eq!(precision, 10);
        assert_eq!(scale, 0);
        assert_eq!(nullable, 0);

        // Four units hold three and warn 01004; the untruncated count is 11.
        name.fill(0);
        assert_eq!(
            get_desc_rec_w(
                ird,
                1,
                name.as_mut_ptr(),
                4,
                &mut text,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(&name[..4], &[b'c' as u16, b'u' as u16, b's' as u16, 0]);
        assert_eq!(text, 11);
        assert_eq!(
            &diagnostic_state(*get_diag_rec, SQL_HANDLE_DESC, ird),
            b"01004"
        );

        // Zero length writes no text but warns; an odd seven-unit buffer keeps
        // six whole units ("custom").
        name.fill(0xAAAA);
        assert_eq!(
            get_desc_rec_w(
                ird,
                1,
                name.as_mut_ptr(),
                0,
                &mut text,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(text, 11);
        assert!(name.iter().all(|&unit| unit == 0xAAAA));

        assert_eq!(
            get_desc_rec_w(
                ird,
                1,
                name.as_mut_ptr(),
                7,
                &mut text,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(
            &name[..7],
            &"custom".encode_utf16().chain([0]).collect::<Vec<_>>()[..]
        );
        assert_eq!(text, 11);

        // A null Name writes no text but still reports the unit count.
        name.fill(0);
        assert_eq!(
            get_desc_rec_w(
                ird,
                1,
                std::ptr::null_mut(),
                64,
                &mut text,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(text, 11);

        // A negative unit count is HY090.
        assert_eq!(
            get_desc_rec_w(
                ird,
                1,
                name.as_mut_ptr(),
                -1,
                &mut text,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            ),
            SQL_ERROR
        );
        assert_eq!(
            &diagnostic_state(*get_diag_rec, SQL_HANDLE_DESC, ird),
            b"HY090"
        );

        // Record 0 is the bookmark: rejected on the IRD, accepted on an
        // explicit descriptor; a negative record and a record past the count
        // are errors / SQL_NO_DATA.
        assert_eq!(
            get_desc_rec_w(
                ird,
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            ),
            SQL_ERROR
        );
        assert_eq!(
            get_desc_rec_w(
                desc,
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(
            get_desc_rec_w(
                desc,
                -1,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            ),
            SQL_ERROR
        );
        assert_eq!(
            get_desc_rec_w(
                desc,
                5,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            ),
            SQL_NO_DATA
        );

        // An unwritten explicit record reports SQL_C_DEFAULT (99); a written
        // one reads back its type and octet length.
        assert_eq!(
            set_desc_field(desc, 0, SQL_DESC_COUNT, descriptor_integer(2), 0,),
            SQL_SUCCESS
        );
        assert_eq!(
            get_desc_rec_w(
                desc,
                2,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                &mut typ,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(typ, 99);

        assert_eq!(
            set_desc_field(desc, 1, SQL_DESC_CONCISE_TYPE, descriptor_integer(4), 0,),
            SQL_SUCCESS
        );
        assert_eq!(
            set_desc_field(desc, 1, SQL_DESC_OCTET_LENGTH, descriptor_integer(4), 0,),
            SQL_SUCCESS
        );
        assert_eq!(
            get_desc_rec_w(
                desc,
                1,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                &mut typ,
                &mut sub,
                &mut length,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(typ, 4);
        assert_eq!(sub, 0);
        assert_eq!(length, 4);

        // A null descriptor handle and a statement handle are invalid.
        assert_eq!(
            get_desc_rec_w(
                std::ptr::null_mut(),
                1,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            ),
            SQL_INVALID_HANDLE
        );
        assert_eq!(
            get_desc_rec_w(
                stmt,
                1,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            ),
            SQL_INVALID_HANDLE
        );

        assert_eq!(free(SQL_HANDLE_DESC, desc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }

    env_guard.remove("FLEX_ODBC_CONFIG");
}

/// `SQLSetDescRec` through the real DLL: the fields it writes in one call,
/// `SQL_DESC_COUNT` growth, a null `DataPtr` unbind, and the `07009`/`HY016`
/// rejects.
#[test]
fn set_desc_rec_through_the_dll() {
    let mock = mock_sidecar_path();
    assert!(
        mock.is_file(),
        "mock sidecar is not built at {}; run `cargo build -p flex-odbc-test-harness`",
        mock.display()
    );

    let temp = tempfile::tempdir().expect("tempdir");
    let config = temp.path().join("driver.properties");
    std::fs::write(
        &config,
        format!(
            "implementation.cmd=\"{}\"\nprotocol.type=protobuf\nipc.mode=pipe\n",
            mock.display()
        ),
    )
    .expect("write driver.properties");

    // SAFETY: the config-using tests are serialized by CONFIG_ENV_LOCK.
    let _env_lock = CONFIG_ENV_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let env_guard = EnvGuard::new();
    env_guard.set("FLEX_ODBC_CONFIG", &config);

    let library = library();

    // SAFETY: symbols resolved with the signatures the driver exports.
    let alloc: Symbol<'_, AllocHandleFn> =
        unsafe { library.get(b"SQLAllocHandle\0") }.expect("SQLAllocHandle");
    let free: Symbol<'_, FreeHandleFn> =
        unsafe { library.get(b"SQLFreeHandle\0") }.expect("SQLFreeHandle");
    let set_env_attr: Symbol<'_, SetEnvAttrFn> =
        unsafe { library.get(b"SQLSetEnvAttr\0") }.expect("SQLSetEnvAttr");
    let get_diag_rec: Symbol<'_, GetDiagRecFn> =
        unsafe { library.get(b"SQLGetDiagRec\0") }.expect("SQLGetDiagRec");
    let driver_connect: Symbol<'_, DriverConnectFn> =
        unsafe { library.get(b"SQLDriverConnect\0") }.expect("SQLDriverConnect");
    let get_stmt_attr: Symbol<'_, GetAttrFn> =
        unsafe { library.get(b"SQLGetStmtAttr\0") }.expect("SQLGetStmtAttr");
    let set_desc_rec: Symbol<'_, SetDescRecFn> =
        unsafe { library.get(b"SQLSetDescRec\0") }.expect("SQLSetDescRec");
    let get_desc_field: Symbol<'_, GetDescFieldFn> =
        unsafe { library.get(b"SQLGetDescField\0") }.expect("SQLGetDescField");

    let mut env: SqlHandle = std::ptr::null_mut();
    let mut dbc: SqlHandle = std::ptr::null_mut();
    let mut stmt: SqlHandle = std::ptr::null_mut();
    let mut desc: SqlHandle = std::ptr::null_mut();

    // SAFETY: the driver owns whatever it allocates; every handle is freed
    // below (the statement and descriptor before the connection).
    unsafe {
        assert_eq!(
            alloc(SQL_HANDLE_ENV, std::ptr::null_mut(), &mut env),
            SQL_SUCCESS
        );
        assert_eq!(
            set_env_attr(env, SQL_ATTR_ODBC_VERSION, 3usize as *mut c_void, 0),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_DBC, env, &mut dbc), SQL_SUCCESS);
        let mut input = b"DSN=mock;\0".to_vec();
        let mut output = [0u8; 128];
        let mut output_length: i16 = 0;
        assert_eq!(
            driver_connect(
                dbc,
                std::ptr::null_mut(),
                input.as_mut_ptr(),
                -3,
                output.as_mut_ptr(),
                output.len() as i16,
                &mut output_length,
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut stmt), SQL_SUCCESS);
        assert_eq!(alloc(SQL_HANDLE_DESC, dbc, &mut desc), SQL_SUCCESS);

        let numeric = |desc: SqlHandle, rec: i16, field: u16| -> (SqlReturn, isize) {
            let mut value: isize = 0;
            let code = get_desc_field(
                desc,
                rec,
                field,
                (&mut value as *mut isize).cast(),
                0,
                std::ptr::null_mut(),
            );
            (code, value)
        };
        let pointer = |desc: SqlHandle, rec: i16, field: u16| -> (SqlReturn, bool) {
            let mut value: *mut c_void = std::ptr::null_mut();
            let code = get_desc_field(
                desc,
                rec,
                field,
                (&mut value as *mut *mut c_void).cast(),
                0,
                std::ptr::null_mut(),
            );
            (code, !value.is_null())
        };

        let mut data = [0u8; 8];
        let mut indicator: isize = 0;
        let mut octet_length: isize = 0;
        let data_ptr = data.as_mut_ptr().cast::<c_void>();
        let indicator_ptr = &mut indicator as *mut isize;
        let octet_length_ptr = &mut octet_length as *mut isize;

        // One call writes the type, byte length, and three pointers.
        assert_eq!(
            set_desc_rec(
                desc,
                1,
                SQL_C_CHAR,
                0,
                32,
                0,
                0,
                data_ptr,
                octet_length_ptr,
                indicator_ptr,
            ),
            SQL_SUCCESS
        );
        assert_eq!(numeric(desc, 0, SQL_DESC_COUNT), (SQL_SUCCESS, 1));
        assert_eq!(numeric(desc, 1, SQL_DESC_TYPE), (SQL_SUCCESS, 1));
        assert_eq!(numeric(desc, 1, SQL_DESC_CONCISE_TYPE), (SQL_SUCCESS, 1));
        assert_eq!(numeric(desc, 1, SQL_DESC_OCTET_LENGTH), (SQL_SUCCESS, 32));
        assert_eq!(pointer(desc, 1, SQL_DESC_DATA_PTR), (SQL_SUCCESS, true));
        assert_eq!(
            pointer(desc, 1, SQL_DESC_INDICATOR_PTR),
            (SQL_SUCCESS, true)
        );
        assert_eq!(
            pointer(desc, 1, SQL_DESC_OCTET_LENGTH_PTR),
            (SQL_SUCCESS, true)
        );

        // Precision and scale are stored for a numeric type.
        assert_eq!(
            set_desc_rec(
                desc,
                1,
                SQL_C_NUMERIC,
                0,
                16,
                10,
                2,
                data_ptr,
                octet_length_ptr,
                indicator_ptr,
            ),
            SQL_SUCCESS
        );
        assert_eq!(numeric(desc, 1, SQL_DESC_TYPE), (SQL_SUCCESS, 2));
        assert_eq!(numeric(desc, 1, SQL_DESC_OCTET_LENGTH), (SQL_SUCCESS, 16));
        assert_eq!(numeric(desc, 1, SQL_DESC_PRECISION), (SQL_SUCCESS, 10));
        assert_eq!(numeric(desc, 1, SQL_DESC_SCALE), (SQL_SUCCESS, 2));

        // A null DataPtr releases the record and shrinks the count.
        assert_eq!(
            set_desc_rec(
                desc,
                1,
                SQL_C_CHAR,
                0,
                32,
                0,
                0,
                std::ptr::null_mut(),
                octet_length_ptr,
                indicator_ptr,
            ),
            SQL_SUCCESS
        );
        assert_eq!(numeric(desc, 0, SQL_DESC_COUNT), (SQL_SUCCESS, 0));
        assert_eq!(numeric(desc, 1, SQL_DESC_TYPE).0, SQL_NO_DATA);

        // A record past the count grows SQL_DESC_COUNT to it.
        assert_eq!(
            set_desc_rec(
                desc,
                3,
                SQL_C_CHAR,
                0,
                8,
                0,
                0,
                data_ptr,
                octet_length_ptr,
                indicator_ptr,
            ),
            SQL_SUCCESS
        );
        assert_eq!(numeric(desc, 0, SQL_DESC_COUNT), (SQL_SUCCESS, 3));
        assert_eq!(numeric(desc, 3, SQL_DESC_TYPE), (SQL_SUCCESS, 1));

        // A negative record is 07009.
        assert_eq!(
            set_desc_rec(
                desc,
                -1,
                SQL_C_CHAR,
                0,
                32,
                0,
                0,
                data_ptr,
                octet_length_ptr,
                indicator_ptr,
            ),
            SQL_ERROR
        );
        assert_eq!(
            &diagnostic_state(*get_diag_rec, SQL_HANDLE_DESC, desc),
            b"07009"
        );

        // An IRD is HY016.
        let mut ird: SqlHandle = std::ptr::null_mut();
        assert_eq!(
            get_stmt_attr(
                stmt,
                SQL_ATTR_IMP_ROW_DESC,
                (&mut ird as *mut SqlHandle).cast(),
                0,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(
            set_desc_rec(
                ird,
                1,
                SQL_C_CHAR,
                0,
                32,
                0,
                0,
                data_ptr,
                octet_length_ptr,
                indicator_ptr,
            ),
            SQL_ERROR
        );
        assert_eq!(
            &diagnostic_state(*get_diag_rec, SQL_HANDLE_DESC, ird),
            b"HY016"
        );

        // A null descriptor and a statement handle are invalid.
        assert_eq!(
            set_desc_rec(
                std::ptr::null_mut(),
                1,
                SQL_C_CHAR,
                0,
                32,
                0,
                0,
                data_ptr,
                octet_length_ptr,
                indicator_ptr,
            ),
            SQL_INVALID_HANDLE
        );
        assert_eq!(
            set_desc_rec(
                stmt,
                1,
                SQL_C_CHAR,
                0,
                32,
                0,
                0,
                data_ptr,
                octet_length_ptr,
                indicator_ptr,
            ),
            SQL_INVALID_HANDLE
        );

        assert_eq!(free(SQL_HANDLE_DESC, desc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }

    env_guard.remove("FLEX_ODBC_CONFIG");
}

/// `SQLCopyDesc` through the real DLL: header and record fields replace the
/// target's, `SQL_DESC_ALLOC_TYPE` stays the target's, an IRD target is
/// `HY016`, an unprepared IRD source is `HY007` on the target, and a null
/// source is `SQL_INVALID_HANDLE` with no diagnostic.
#[test]
fn copy_desc_through_the_dll() {
    let mock = mock_sidecar_path();
    assert!(
        mock.is_file(),
        "mock sidecar is not built at {}; run `cargo build -p flex-odbc-test-harness`",
        mock.display()
    );

    let temp = tempfile::tempdir().expect("tempdir");
    let config = temp.path().join("driver.properties");
    std::fs::write(
        &config,
        format!(
            "implementation.cmd=\"{}\"\nprotocol.type=protobuf\nipc.mode=pipe\n",
            mock.display()
        ),
    )
    .expect("write driver.properties");

    // SAFETY: the config-using tests are serialized by CONFIG_ENV_LOCK.
    let _env_lock = CONFIG_ENV_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let env_guard = EnvGuard::new();
    env_guard.set("FLEX_ODBC_CONFIG", &config);

    let library = library();

    // SAFETY: symbols resolved with the signatures the driver exports.
    let alloc: Symbol<'_, AllocHandleFn> =
        unsafe { library.get(b"SQLAllocHandle\0") }.expect("SQLAllocHandle");
    let free: Symbol<'_, FreeHandleFn> =
        unsafe { library.get(b"SQLFreeHandle\0") }.expect("SQLFreeHandle");
    let set_env_attr: Symbol<'_, SetEnvAttrFn> =
        unsafe { library.get(b"SQLSetEnvAttr\0") }.expect("SQLSetEnvAttr");
    let get_diag_rec: Symbol<'_, GetDiagRecFn> =
        unsafe { library.get(b"SQLGetDiagRec\0") }.expect("SQLGetDiagRec");
    let driver_connect: Symbol<'_, DriverConnectFn> =
        unsafe { library.get(b"SQLDriverConnect\0") }.expect("SQLDriverConnect");
    let get_stmt_attr: Symbol<'_, GetAttrFn> =
        unsafe { library.get(b"SQLGetStmtAttr\0") }.expect("SQLGetStmtAttr");
    let get_desc_field: Symbol<'_, GetDescFieldFn> =
        unsafe { library.get(b"SQLGetDescField\0") }.expect("SQLGetDescField");
    let set_desc_field: Symbol<'_, SetDescFieldFn> =
        unsafe { library.get(b"SQLSetDescField\0") }.expect("SQLSetDescField");
    let copy_desc: Symbol<'_, CopyDescFn> =
        unsafe { library.get(b"SQLCopyDesc\0") }.expect("SQLCopyDesc");

    let mut env: SqlHandle = std::ptr::null_mut();
    let mut dbc: SqlHandle = std::ptr::null_mut();
    let mut stmt: SqlHandle = std::ptr::null_mut();
    let mut source: SqlHandle = std::ptr::null_mut();
    let mut target: SqlHandle = std::ptr::null_mut();

    // SAFETY: the driver owns whatever it allocates; every handle is freed
    // below (children before parents).
    unsafe {
        assert_eq!(
            alloc(SQL_HANDLE_ENV, std::ptr::null_mut(), &mut env),
            SQL_SUCCESS
        );
        assert_eq!(
            set_env_attr(env, SQL_ATTR_ODBC_VERSION, 3usize as *mut c_void, 0),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_DBC, env, &mut dbc), SQL_SUCCESS);
        let mut input = b"DSN=mock;\0".to_vec();
        let mut output = [0u8; 128];
        let mut output_length: i16 = 0;
        assert_eq!(
            driver_connect(
                dbc,
                std::ptr::null_mut(),
                input.as_mut_ptr(),
                -3,
                output.as_mut_ptr(),
                output.len() as i16,
                &mut output_length,
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut stmt), SQL_SUCCESS);
        assert_eq!(alloc(SQL_HANDLE_DESC, dbc, &mut source), SQL_SUCCESS);
        assert_eq!(alloc(SQL_HANDLE_DESC, dbc, &mut target), SQL_SUCCESS);

        // Seed the source's header and record 1, and pre-set the target so the
        // copy has something to overwrite.
        assert_eq!(
            set_desc_field(source, 0, SQL_DESC_COUNT, descriptor_integer(1), 0),
            SQL_SUCCESS
        );
        assert_eq!(
            set_desc_field(source, 0, SQL_DESC_ARRAY_SIZE, descriptor_integer(4), 0),
            SQL_SUCCESS
        );
        assert_eq!(
            set_desc_field(source, 1, SQL_DESC_CONCISE_TYPE, descriptor_integer(1), 0),
            SQL_SUCCESS
        );
        assert_eq!(
            set_desc_field(source, 1, SQL_DESC_OCTET_LENGTH, descriptor_integer(32), 0),
            SQL_SUCCESS
        );
        assert_eq!(
            set_desc_field(target, 0, SQL_DESC_ARRAY_SIZE, descriptor_integer(7), 0),
            SQL_SUCCESS
        );
        assert_eq!(
            set_desc_field(target, 1, SQL_DESC_CONCISE_TYPE, descriptor_integer(-16), 0),
            SQL_SUCCESS
        );

        assert_eq!(copy_desc(source, target), SQL_SUCCESS);

        let mut alloc_type: isize = 0;
        assert_eq!(
            get_desc_field(
                target,
                0,
                SQL_DESC_ALLOC_TYPE,
                (&mut alloc_type as *mut isize).cast(),
                0,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(alloc_type, SQL_DESC_ALLOC_USER);

        let mut count: isize = 0;
        assert_eq!(
            get_desc_field(
                target,
                0,
                SQL_DESC_COUNT,
                (&mut count as *mut isize).cast(),
                0,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(count, 1);
        let mut array_size: usize = 0;
        assert_eq!(
            get_desc_field(
                target,
                0,
                SQL_DESC_ARRAY_SIZE,
                (&mut array_size as *mut usize).cast(),
                0,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(array_size, 4);
        let mut concise_type: isize = 0;
        assert_eq!(
            get_desc_field(
                target,
                1,
                SQL_DESC_CONCISE_TYPE,
                (&mut concise_type as *mut isize).cast(),
                0,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(concise_type, 1);
        let mut octet_length: isize = 0;
        assert_eq!(
            get_desc_field(
                target,
                1,
                SQL_DESC_OCTET_LENGTH,
                (&mut octet_length as *mut isize).cast(),
                0,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(octet_length, 32);

        // A null source is an invalid handle and posts no SQLSTATE.
        assert_eq!(copy_desc(std::ptr::null_mut(), target), SQL_INVALID_HANDLE);
        let mut state = [0u8; 5];
        let mut native_error: i32 = 0;
        let mut message = [0u8; 64];
        let mut message_length: i16 = 0;
        assert_eq!(
            (*get_diag_rec)(
                SQL_HANDLE_DESC,
                target,
                1,
                state.as_mut_ptr(),
                &mut native_error,
                message.as_mut_ptr(),
                message.len() as i16,
                &mut message_length,
            ),
            SQL_NO_DATA
        );

        // An IRD cannot be a target; an unprepared IRD cannot be a source.
        let mut ird: SqlHandle = std::ptr::null_mut();
        assert_eq!(
            get_stmt_attr(
                stmt,
                SQL_ATTR_IMP_ROW_DESC,
                (&mut ird as *mut SqlHandle).cast(),
                0,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(copy_desc(source, ird), SQL_ERROR);
        assert_eq!(
            &diagnostic_state(*get_diag_rec, SQL_HANDLE_DESC, ird),
            b"HY016"
        );
        assert_eq!(copy_desc(ird, target), SQL_ERROR);
        assert_eq!(
            &diagnostic_state(*get_diag_rec, SQL_HANDLE_DESC, target),
            b"HY007"
        );

        assert_eq!(free(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_DESC, target), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_DESC, source), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }

    env_guard.remove("FLEX_ODBC_CONFIG");
}

/// `SQLGetDescFieldW` through the real DLL: UTF-16LE output, byte-counted
/// `BufferLength`/`StringLengthPtr`, whole-unit truncation (odd lengths
/// tolerated), a null `ValuePtr`, and numeric parity.
#[test]
fn get_desc_field_w_through_the_dll() {
    let mock = mock_sidecar_path();
    assert!(
        mock.is_file(),
        "mock sidecar is not built at {}; run `cargo build -p flex-odbc-test-harness`",
        mock.display()
    );

    let temp = tempfile::tempdir().expect("tempdir");
    let config = temp.path().join("driver.properties");
    std::fs::write(
        &config,
        format!(
            "implementation.cmd=\"{}\"\nprotocol.type=protobuf\nipc.mode=pipe\n",
            mock.display()
        ),
    )
    .expect("write driver.properties");

    // SAFETY: the config-using tests are serialized by CONFIG_ENV_LOCK.
    let _env_lock = CONFIG_ENV_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let env_guard = EnvGuard::new();
    env_guard.set("FLEX_ODBC_CONFIG", &config);

    let library = library();

    // SAFETY: symbols resolved with the signatures the driver exports.
    let alloc: Symbol<'_, AllocHandleFn> =
        unsafe { library.get(b"SQLAllocHandle\0") }.expect("SQLAllocHandle");
    let free: Symbol<'_, FreeHandleFn> =
        unsafe { library.get(b"SQLFreeHandle\0") }.expect("SQLFreeHandle");
    let set_env_attr: Symbol<'_, SetEnvAttrFn> =
        unsafe { library.get(b"SQLSetEnvAttr\0") }.expect("SQLSetEnvAttr");
    let get_diag_rec: Symbol<'_, GetDiagRecFn> =
        unsafe { library.get(b"SQLGetDiagRec\0") }.expect("SQLGetDiagRec");
    let driver_connect: Symbol<'_, DriverConnectFn> =
        unsafe { library.get(b"SQLDriverConnect\0") }.expect("SQLDriverConnect");
    let exec_direct: Symbol<'_, ExecDirectFn> =
        unsafe { library.get(b"SQLExecDirect\0") }.expect("SQLExecDirect");
    let get_stmt_attr: Symbol<'_, GetAttrFn> =
        unsafe { library.get(b"SQLGetStmtAttr\0") }.expect("SQLGetStmtAttr");
    let get_desc_field_w: Symbol<'_, GetDescFieldWFn> =
        unsafe { library.get(b"SQLGetDescFieldW\0") }.expect("SQLGetDescFieldW");

    let mut env: SqlHandle = std::ptr::null_mut();
    let mut dbc: SqlHandle = std::ptr::null_mut();
    let mut stmt: SqlHandle = std::ptr::null_mut();

    // SAFETY: the driver owns whatever it allocates; every handle is freed
    // below (the statement before the connection).
    unsafe {
        assert_eq!(
            alloc(SQL_HANDLE_ENV, std::ptr::null_mut(), &mut env),
            SQL_SUCCESS
        );
        assert_eq!(
            set_env_attr(env, SQL_ATTR_ODBC_VERSION, 3usize as *mut c_void, 0),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_DBC, env, &mut dbc), SQL_SUCCESS);
        let mut input = b"DSN=mock;\0".to_vec();
        let mut output = [0u8; 128];
        let mut output_length: i16 = 0;
        assert_eq!(
            driver_connect(
                dbc,
                std::ptr::null_mut(),
                input.as_mut_ptr(),
                -3,
                output.as_mut_ptr(),
                output.len() as i16,
                &mut output_length,
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut stmt), SQL_SUCCESS);

        let mut ird: SqlHandle = std::ptr::null_mut();
        assert_eq!(
            get_stmt_attr(
                stmt,
                SQL_ATTR_IMP_ROW_DESC,
                (&mut ird as *mut SqlHandle).cast(),
                0,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert!(!ird.is_null());

        let mut sql = b"select customer_id, name, country, created_at, credit_limit, active, \
                        rating from customers order by customer_id\0"
            .to_vec();
        assert_eq!(exec_direct(stmt, sql.as_mut_ptr(), -3), SQL_SUCCESS);

        // The NAME field is UTF-16LE and reports bytes: "customer_id" is 11
        // units, so 22 bytes.
        let mut name = [0u16; 128];
        let mut name_length: i32 = 0;
        assert_eq!(
            get_desc_field_w(
                ird,
                1,
                SQL_DESC_NAME,
                name.as_mut_ptr().cast(),
                (name.len() * 2) as i32,
                &mut name_length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(name_length, 22);
        let expected: Vec<u16> = "customer_id".encode_utf16().collect();
        assert_eq!(&name[..expected.len()], expected.as_slice());
        assert_eq!(name[expected.len()], 0);

        // Eight bytes hold three whole units plus the NUL; seven (odd) bytes
        // hold two, and both report the untruncated byte count.
        let mut short = [0u16; 8];
        let mut short_length: i32 = 0;
        assert_eq!(
            get_desc_field_w(
                ird,
                1,
                SQL_DESC_NAME,
                short.as_mut_ptr().cast(),
                8,
                &mut short_length,
            ),
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(short_length, 22);
        assert_eq!(&short[..4], &[b'c' as u16, b'u' as u16, b's' as u16, 0]);
        assert_eq!(
            get_desc_field_w(
                ird,
                1,
                SQL_DESC_NAME,
                short.as_mut_ptr().cast(),
                7,
                &mut short_length,
            ),
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(short_length, 22);
        assert_eq!(&short[..3], &[b'c' as u16, b'u' as u16, 0]);

        // A null ValuePtr writes no text but reports the byte length.
        assert_eq!(
            get_desc_field_w(
                ird,
                1,
                SQL_DESC_NAME,
                std::ptr::null_mut(),
                256,
                &mut name_length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(name_length, 22);

        // Numeric fields ignore BufferLength. The reference asks the caller to
        // zero the buffer because the field writes only its documented width.
        let mut concise: i32 = 0;
        assert_eq!(
            get_desc_field_w(
                ird,
                1,
                SQL_DESC_CONCISE_TYPE,
                (&mut concise as *mut i32).cast(),
                -1,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(concise, 4);

        // A negative character buffer length is HY090.
        assert_eq!(
            get_desc_field_w(
                ird,
                1,
                SQL_DESC_NAME,
                name.as_mut_ptr().cast(),
                -1,
                &mut name_length,
            ),
            SQL_ERROR
        );
        assert_eq!(
            &diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            b"HY090"
        );

        assert_eq!(free(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }

    env_guard.remove("FLEX_ODBC_CONFIG");
}

/// `SQLSetDescFieldW` through the real DLL: integer fields keep the value in
/// `ValuePtr` and ignore `BufferLength`, pointer fields keep the address, and a
/// UTF-16LE character field counts `BufferLength` in bytes (a terminator inside
/// the count is trimmed and an odd count floors to whole units). Also covers the
/// `HY090` and invalid-handle errors.
#[test]
fn set_desc_field_w_through_the_dll() {
    let mock = mock_sidecar_path();
    assert!(
        mock.is_file(),
        "mock sidecar is not built at {}; run `cargo build -p flex-odbc-test-harness`",
        mock.display()
    );

    let temp = tempfile::tempdir().expect("tempdir");
    let config = temp.path().join("driver.properties");
    std::fs::write(
        &config,
        format!(
            "implementation.cmd=\"{}\"\nprotocol.type=protobuf\nipc.mode=pipe\n",
            mock.display()
        ),
    )
    .expect("write driver.properties");

    // SAFETY: the config-using tests are serialized by CONFIG_ENV_LOCK.
    let _env_lock = CONFIG_ENV_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let env_guard = EnvGuard::new();
    env_guard.set("FLEX_ODBC_CONFIG", &config);

    let library = library();

    // SAFETY: symbols resolved with the signatures the driver exports.
    let alloc: Symbol<'_, AllocHandleFn> =
        unsafe { library.get(b"SQLAllocHandle\0") }.expect("SQLAllocHandle");
    let free: Symbol<'_, FreeHandleFn> =
        unsafe { library.get(b"SQLFreeHandle\0") }.expect("SQLFreeHandle");
    let set_env_attr: Symbol<'_, SetEnvAttrFn> =
        unsafe { library.get(b"SQLSetEnvAttr\0") }.expect("SQLSetEnvAttr");
    let get_diag_rec: Symbol<'_, GetDiagRecFn> =
        unsafe { library.get(b"SQLGetDiagRec\0") }.expect("SQLGetDiagRec");
    let driver_connect: Symbol<'_, DriverConnectFn> =
        unsafe { library.get(b"SQLDriverConnect\0") }.expect("SQLDriverConnect");
    let get_stmt_attr: Symbol<'_, GetAttrFn> =
        unsafe { library.get(b"SQLGetStmtAttr\0") }.expect("SQLGetStmtAttr");
    let get_desc_field_w: Symbol<'_, GetDescFieldWFn> =
        unsafe { library.get(b"SQLGetDescFieldW\0") }.expect("SQLGetDescFieldW");
    let set_desc_field_w: Symbol<'_, SetDescFieldWFn> =
        unsafe { library.get(b"SQLSetDescFieldW\0") }.expect("SQLSetDescFieldW");

    let mut env: SqlHandle = std::ptr::null_mut();
    let mut dbc: SqlHandle = std::ptr::null_mut();
    let mut stmt: SqlHandle = std::ptr::null_mut();
    let mut desc: SqlHandle = std::ptr::null_mut();

    // SAFETY: the driver owns whatever it allocates; every handle is freed
    // below (the statement and descriptor before the connection).
    unsafe {
        assert_eq!(
            alloc(SQL_HANDLE_ENV, std::ptr::null_mut(), &mut env),
            SQL_SUCCESS
        );
        assert_eq!(
            set_env_attr(env, SQL_ATTR_ODBC_VERSION, 3usize as *mut c_void, 0),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_DBC, env, &mut dbc), SQL_SUCCESS);
        let mut input = b"DSN=mock;\0".to_vec();
        let mut output = [0u8; 128];
        let mut output_length: i16 = 0;
        assert_eq!(
            driver_connect(
                dbc,
                std::ptr::null_mut(),
                input.as_mut_ptr(),
                -3,
                output.as_mut_ptr(),
                output.len() as i16,
                &mut output_length,
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut stmt), SQL_SUCCESS);
        assert_eq!(alloc(SQL_HANDLE_DESC, dbc, &mut desc), SQL_SUCCESS);

        // Header numeric fields: the value is the ValuePtr itself and a
        // negative BufferLength is ignored.
        assert_eq!(
            set_desc_field_w(desc, 0, SQL_DESC_COUNT, 3isize as usize as *mut c_void, -1),
            SQL_SUCCESS
        );
        assert_eq!(
            set_desc_field_w(
                desc,
                0,
                SQL_DESC_ARRAY_SIZE,
                4isize as usize as *mut c_void,
                -1
            ),
            SQL_SUCCESS
        );
        assert_eq!(
            set_desc_field_w(desc, 0, SQL_DESC_BIND_TYPE, std::ptr::null_mut(), 0),
            SQL_SUCCESS
        );

        // Header pointer fields store the address; a null ValuePtr clears it.
        let mut anchor = [0u8; std::mem::size_of::<usize>()];
        assert_eq!(
            set_desc_field_w(
                desc,
                0,
                SQL_DESC_ARRAY_STATUS_PTR,
                anchor.as_mut_ptr().cast(),
                0
            ),
            SQL_SUCCESS
        );
        assert_eq!(
            set_desc_field_w(
                desc,
                0,
                SQL_DESC_BIND_OFFSET_PTR,
                anchor.as_mut_ptr().cast(),
                0
            ),
            SQL_SUCCESS
        );

        let mut count: i16 = 0;
        let mut array_size: usize = 0;
        let mut bind_type: i32 = 0;
        let mut pointer: *mut c_void;
        assert_eq!(
            get_desc_field_w(
                desc,
                0,
                SQL_DESC_COUNT,
                (&mut count as *mut i16).cast(),
                0,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(count, 3);
        assert_eq!(
            get_desc_field_w(
                desc,
                0,
                SQL_DESC_ARRAY_SIZE,
                (&mut array_size as *mut usize).cast(),
                0,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(array_size, 4);
        assert_eq!(
            get_desc_field_w(
                desc,
                0,
                SQL_DESC_BIND_TYPE,
                (&mut bind_type as *mut i32).cast(),
                0,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(bind_type, 0);
        for field in [SQL_DESC_ARRAY_STATUS_PTR, SQL_DESC_BIND_OFFSET_PTR] {
            pointer = std::ptr::null_mut();
            assert_eq!(
                get_desc_field_w(
                    desc,
                    0,
                    field,
                    (&mut pointer as *mut *mut c_void).cast(),
                    0,
                    std::ptr::null_mut(),
                ),
                SQL_SUCCESS
            );
            assert!(!pointer.is_null(), "field {field} should be set");
        }

        assert_eq!(
            set_desc_field_w(desc, 0, SQL_DESC_ARRAY_STATUS_PTR, std::ptr::null_mut(), 0),
            SQL_SUCCESS
        );
        pointer = anchor.as_mut_ptr().cast();
        assert_eq!(
            get_desc_field_w(
                desc,
                0,
                SQL_DESC_ARRAY_STATUS_PTR,
                (&mut pointer as *mut *mut c_void).cast(),
                0,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert!(pointer.is_null());

        // Record fields: CONCISE_TYPE also sets TYPE, OCTET_LENGTH is a
        // SQLULEN, and the data/indicator/octet-length pointers are stored.
        assert_eq!(
            set_desc_field_w(
                desc,
                1,
                SQL_DESC_CONCISE_TYPE,
                1isize as usize as *mut c_void,
                0
            ),
            SQL_SUCCESS
        );
        assert_eq!(
            set_desc_field_w(
                desc,
                1,
                SQL_DESC_OCTET_LENGTH,
                32isize as usize as *mut c_void,
                0
            ),
            SQL_SUCCESS
        );
        for field in [
            SQL_DESC_DATA_PTR,
            SQL_DESC_INDICATOR_PTR,
            SQL_DESC_OCTET_LENGTH_PTR,
        ] {
            assert_eq!(
                set_desc_field_w(desc, 1, field, anchor.as_mut_ptr().cast(), 0),
                SQL_SUCCESS
            );
        }
        let mut concise: i16 = 0;
        let mut type_code: i16 = 0;
        let mut octet_length: usize = 0;
        assert_eq!(
            get_desc_field_w(
                desc,
                1,
                SQL_DESC_CONCISE_TYPE,
                (&mut concise as *mut i16).cast(),
                0,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(concise, 1);
        assert_eq!(
            get_desc_field_w(
                desc,
                1,
                SQL_DESC_TYPE,
                (&mut type_code as *mut i16).cast(),
                0,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(type_code, 1);
        assert_eq!(
            get_desc_field_w(
                desc,
                1,
                SQL_DESC_OCTET_LENGTH,
                (&mut octet_length as *mut usize).cast(),
                0,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(octet_length, 32);
        for field in [
            SQL_DESC_DATA_PTR,
            SQL_DESC_INDICATOR_PTR,
            SQL_DESC_OCTET_LENGTH_PTR,
        ] {
            pointer = std::ptr::null_mut();
            assert_eq!(
                get_desc_field_w(
                    desc,
                    1,
                    field,
                    (&mut pointer as *mut *mut c_void).cast(),
                    0,
                    std::ptr::null_mut(),
                ),
                SQL_SUCCESS
            );
            assert!(!pointer.is_null(), "field {field} should be set");
        }

        // The IPD NAME is the writable character field. `BufferLength` counts
        // UTF-16LE bytes; a terminator inside the count is trimmed and an odd
        // count floors to whole units.
        let mut ipd: SqlHandle = std::ptr::null_mut();
        assert_eq!(
            get_stmt_attr(
                stmt,
                SQL_ATTR_IMP_PARAM_DESC,
                (&mut ipd as *mut SqlHandle).cast(),
                0,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert!(!ipd.is_null());
        let mut name = [0u16; 32];
        let read_name = |ipd: SqlHandle, buffer: &mut [u16]| {
            let mut length: i32 = 0;
            // SAFETY: the descriptor handle is live and the buffer is writable
            // for the byte count.
            let return_code = get_desc_field_w(
                ipd,
                1,
                SQL_DESC_NAME,
                buffer.as_mut_ptr().cast(),
                (buffer.len() * 2) as i32,
                &mut length,
            );
            (return_code, length)
        };

        let mut cafe: Vec<u16> = "café".encode_utf16().collect();
        cafe.push(0);
        assert_eq!(
            set_desc_field_w(ipd, 1, SQL_DESC_NAME, cafe.as_mut_ptr().cast(), 8),
            SQL_SUCCESS
        );
        assert_eq!(read_name(ipd, &mut name), (SQL_SUCCESS, 8));
        let expected: Vec<u16> = "café".encode_utf16().collect();
        assert_eq!(&name[..expected.len()], expected.as_slice());

        let mut ab: Vec<u16> = "ab".encode_utf16().collect();
        ab.push(0);
        assert_eq!(
            set_desc_field_w(ipd, 1, SQL_DESC_NAME, ab.as_mut_ptr().cast(), 6),
            SQL_SUCCESS
        );
        assert_eq!(read_name(ipd, &mut name), (SQL_SUCCESS, 4));
        assert_eq!(&name[..2], &[b'a' as u16, b'b' as u16]);

        let mut param: Vec<u16> = "param".encode_utf16().collect();
        param.push(0);
        assert_eq!(
            set_desc_field_w(ipd, 1, SQL_DESC_NAME, param.as_mut_ptr().cast(), 7),
            SQL_SUCCESS
        );
        assert_eq!(read_name(ipd, &mut name), (SQL_SUCCESS, 6));
        assert_eq!(&name[..3], &[b'p' as u16, b'a' as u16, b'r' as u16]);

        // A negative character length other than SQL_NTS is HY090.
        assert_eq!(
            set_desc_field_w(ipd, 1, SQL_DESC_NAME, param.as_mut_ptr().cast(), -1),
            SQL_ERROR
        );
        assert_eq!(
            &diagnostic_state(*get_diag_rec, SQL_HANDLE_DESC, ipd),
            b"HY090"
        );

        // A null descriptor token is SQL_INVALID_HANDLE.
        assert_eq!(
            set_desc_field_w(
                std::ptr::null_mut(),
                0,
                SQL_DESC_COUNT,
                1isize as usize as *mut c_void,
                0
            ),
            SQL_INVALID_HANDLE
        );
        let mut name_length: i32 = 0;
        assert_eq!(
            get_desc_field_w(
                ipd,
                1,
                SQL_DESC_NAME,
                name.as_mut_ptr().cast(),
                64,
                &mut name_length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(name_length, 6);

        assert_eq!(free(SQL_HANDLE_DESC, desc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }

    env_guard.remove("FLEX_ODBC_CONFIG");
}

/// The ANSI IPD `SQL_DESC_NAME` identifier-length rule through the real DLL:
/// the declared `SQL_MAX_IDENTIFIER_LEN` is 128 bytes, an explicit
/// `BufferLength` above it is `22001` before the text is read, `SQL_NTS` is
/// exempt, and field validity (`HY091`, `HY016`, `07009`) outranks the rule.
#[test]
fn set_desc_field_identifier_length_through_the_dll() {
    let mock = mock_sidecar_path();
    assert!(
        mock.is_file(),
        "mock sidecar is not built at {}; run `cargo build -p flex-odbc-test-harness`",
        mock.display()
    );

    let temp = tempfile::tempdir().expect("tempdir");
    let config = temp.path().join("driver.properties");
    std::fs::write(
        &config,
        format!(
            "implementation.cmd=\"{}\"\nprotocol.type=protobuf\nipc.mode=pipe\n",
            mock.display()
        ),
    )
    .expect("write driver.properties");

    // SAFETY: the config-using tests are serialized by CONFIG_ENV_LOCK.
    let _env_lock = CONFIG_ENV_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let env_guard = EnvGuard::new();
    env_guard.set("FLEX_ODBC_CONFIG", &config);

    let library = library();

    // SAFETY: symbols resolved with the signatures the driver exports.
    let alloc: Symbol<'_, AllocHandleFn> =
        unsafe { library.get(b"SQLAllocHandle\0") }.expect("SQLAllocHandle");
    let free: Symbol<'_, FreeHandleFn> =
        unsafe { library.get(b"SQLFreeHandle\0") }.expect("SQLFreeHandle");
    let set_env_attr: Symbol<'_, SetEnvAttrFn> =
        unsafe { library.get(b"SQLSetEnvAttr\0") }.expect("SQLSetEnvAttr");
    let get_diag_rec: Symbol<'_, GetDiagRecFn> =
        unsafe { library.get(b"SQLGetDiagRec\0") }.expect("SQLGetDiagRec");
    let driver_connect: Symbol<'_, DriverConnectFn> =
        unsafe { library.get(b"SQLDriverConnect\0") }.expect("SQLDriverConnect");
    let get_stmt_attr: Symbol<'_, GetAttrFn> =
        unsafe { library.get(b"SQLGetStmtAttr\0") }.expect("SQLGetStmtAttr");
    let get_desc_field: Symbol<'_, GetDescFieldFn> =
        unsafe { library.get(b"SQLGetDescField\0") }.expect("SQLGetDescField");
    let set_desc_field: Symbol<'_, SetDescFieldFn> =
        unsafe { library.get(b"SQLSetDescField\0") }.expect("SQLSetDescField");

    let mut env: SqlHandle = std::ptr::null_mut();
    let mut dbc: SqlHandle = std::ptr::null_mut();
    let mut stmt: SqlHandle = std::ptr::null_mut();

    // SAFETY: the driver owns whatever it allocates; every handle is freed
    // below (the statement before the connection).
    unsafe {
        assert_eq!(
            alloc(SQL_HANDLE_ENV, std::ptr::null_mut(), &mut env),
            SQL_SUCCESS
        );
        assert_eq!(
            set_env_attr(env, SQL_ATTR_ODBC_VERSION, 3usize as *mut c_void, 0),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_DBC, env, &mut dbc), SQL_SUCCESS);
        let mut input = b"DSN=mock;\0".to_vec();
        let mut output = [0u8; 128];
        let mut output_length: i16 = 0;
        assert_eq!(
            driver_connect(
                dbc,
                std::ptr::null_mut(),
                input.as_mut_ptr(),
                -3,
                output.as_mut_ptr(),
                output.len() as i16,
                &mut output_length,
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut stmt), SQL_SUCCESS);

        let mut ard: SqlHandle = std::ptr::null_mut();
        let mut apd: SqlHandle = std::ptr::null_mut();
        let mut ird: SqlHandle = std::ptr::null_mut();
        let mut ipd: SqlHandle = std::ptr::null_mut();
        for (attribute, slot) in [
            (SQL_ATTR_APP_ROW_DESC, &mut ard as *mut SqlHandle),
            (SQL_ATTR_APP_PARAM_DESC, &mut apd as *mut SqlHandle),
            (SQL_ATTR_IMP_ROW_DESC, &mut ird as *mut SqlHandle),
            (SQL_ATTR_IMP_PARAM_DESC, &mut ipd as *mut SqlHandle),
        ] {
            assert_eq!(
                get_stmt_attr(stmt, attribute, slot.cast(), 0, std::ptr::null_mut()),
                SQL_SUCCESS
            );
            assert!(!(*slot).is_null(), "attribute {attribute} handle");
        }

        let read_name = |handle: SqlHandle, buffer: &mut [u8]| {
            let mut length: i32 = 0;
            // SAFETY: the descriptor handle is live and the buffer is writable
            // for its byte length.
            let return_code = get_desc_field(
                handle,
                1,
                SQL_DESC_NAME,
                buffer.as_mut_ptr().cast(),
                buffer.len() as i32,
                &mut length,
            );
            (return_code, length)
        };

        // 127 characters plus the terminator is `BufferLength` 128: accepted,
        // and the terminator is not stored.
        let mut name = vec![b'a'; 127];
        name.push(0);
        assert_eq!(
            set_desc_field(ipd, 1, SQL_DESC_NAME, name.as_mut_ptr().cast(), 128),
            SQL_SUCCESS
        );
        let mut name_out = [0u8; 256];
        assert_eq!(read_name(ipd, &mut name_out), (SQL_SUCCESS, 127));
        assert_eq!(&name_out[..127], vec![b'a'; 127].as_slice());

        // 128 characters plus the terminator is `BufferLength` 129: over the
        // declared limit, `22001` before the text is read.
        let mut over = vec![b'b'; 128];
        over.push(0);
        assert_eq!(
            set_desc_field(ipd, 1, SQL_DESC_NAME, over.as_mut_ptr().cast(), 129),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DESC, ipd),
            *b"22001"
        );

        // `SQL_NTS` is exempt: a 200-byte name NUL-terminates and is accepted.
        let mut long = vec![b'c'; 200];
        long.push(0);
        assert_eq!(
            set_desc_field(
                ipd,
                1,
                SQL_DESC_NAME,
                long.as_mut_ptr().cast(),
                -3 // SQL_NTS
            ),
            SQL_SUCCESS
        );
        assert_eq!(read_name(ipd, &mut name_out), (SQL_SUCCESS, 200));

        // A negative explicit length other than SQL_NTS is HY090.
        assert_eq!(
            set_desc_field(ipd, 1, SQL_DESC_NAME, name.as_mut_ptr().cast(), -1),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DESC, ipd),
            *b"HY090"
        );

        // Field validity outranks the length rule.
        for handle in [ard, apd] {
            assert_eq!(
                set_desc_field(handle, 1, SQL_DESC_NAME, over.as_mut_ptr().cast(), 129),
                SQL_ERROR
            );
            assert_eq!(
                diagnostic_state(*get_diag_rec, SQL_HANDLE_DESC, handle),
                *b"HY091"
            );
        }
        assert_eq!(
            set_desc_field(ird, 1, SQL_DESC_NAME, over.as_mut_ptr().cast(), 129),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DESC, ird),
            *b"HY016"
        );
        assert_eq!(
            set_desc_field(ipd, 0, SQL_DESC_NAME, over.as_mut_ptr().cast(), 129),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DESC, ipd),
            *b"07009"
        );
        assert_eq!(
            set_desc_field(ipd, -1, SQL_DESC_NAME, name.as_mut_ptr().cast(), 128),
            SQL_ERROR
        );
        assert_eq!(
            diagnostic_state(*get_diag_rec, SQL_HANDLE_DESC, ipd),
            *b"07009"
        );

        assert_eq!(free(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }

    env_guard.remove("FLEX_ODBC_CONFIG");
}

/// C target types through the real DLL: the conversion matrix, fixed
/// `BufferLength` being ignored, NULL, truncation, range errors, and invalid
/// targets.
#[test]
fn get_data_c_targets_through_the_dll() {
    let mock = mock_sidecar_path();
    assert!(
        mock.is_file(),
        "mock sidecar is not built at {}; run `cargo build -p flex-odbc-test-harness`",
        mock.display()
    );

    let temp = tempfile::tempdir().expect("tempdir");
    let config = temp.path().join("driver.properties");
    std::fs::write(
        &config,
        format!(
            "implementation.cmd=\"{}\"\nprotocol.type=protobuf\nipc.mode=pipe\n",
            mock.display()
        ),
    )
    .expect("write driver.properties");

    // SAFETY: the config-using tests are serialized by CONFIG_ENV_LOCK.
    let _env_lock = CONFIG_ENV_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let env_guard = EnvGuard::new();
    env_guard.set("FLEX_ODBC_CONFIG", &config);

    let library = library();

    // SAFETY: symbols resolved with the signatures the driver exports.
    let alloc: Symbol<'_, AllocHandleFn> =
        unsafe { library.get(b"SQLAllocHandle\0") }.expect("SQLAllocHandle");
    let free: Symbol<'_, FreeHandleFn> =
        unsafe { library.get(b"SQLFreeHandle\0") }.expect("SQLFreeHandle");
    let set_env_attr: Symbol<'_, SetEnvAttrFn> =
        unsafe { library.get(b"SQLSetEnvAttr\0") }.expect("SQLSetEnvAttr");
    let get_diag_rec: Symbol<'_, GetDiagRecFn> =
        unsafe { library.get(b"SQLGetDiagRec\0") }.expect("SQLGetDiagRec");
    let driver_connect: Symbol<'_, DriverConnectFn> =
        unsafe { library.get(b"SQLDriverConnect\0") }.expect("SQLDriverConnect");
    let disconnect: Symbol<'_, DisconnectFn> =
        unsafe { library.get(b"SQLDisconnect\0") }.expect("SQLDisconnect");
    let exec_direct: Symbol<'_, ExecDirectFn> =
        unsafe { library.get(b"SQLExecDirect\0") }.expect("SQLExecDirect");
    let fetch: Symbol<'_, FetchFn> = unsafe { library.get(b"SQLFetch\0") }.expect("SQLFetch");
    let get_data: Symbol<'_, GetDataFn> =
        unsafe { library.get(b"SQLGetData\0") }.expect("SQLGetData");

    let customer = b"select customer_id from customers order by customer_id\0";
    let decimal = b"select credit_limit from customers order by customer_id\0";
    let rating = b"select rating from customers order by customer_id\0";
    let active = b"select active from customers order by customer_id\0";
    let country = b"select country from customers order by customer_id\0";
    let created_at = b"select created_at from customers order by customer_id\0";
    let nullable = b"select cast(null as int) as nullable_value\0";

    let mut env: SqlHandle = std::ptr::null_mut();
    let mut dbc: SqlHandle = std::ptr::null_mut();
    let mut stmt: SqlHandle = std::ptr::null_mut();
    let mut value = [0u8; 16];
    let mut indicator: isize = 0;

    // SAFETY: the driver owns whatever it allocates and we free it below.
    unsafe {
        assert_eq!(
            alloc(SQL_HANDLE_ENV, std::ptr::null_mut(), &mut env),
            SQL_SUCCESS
        );
        assert_eq!(
            set_env_attr(env, SQL_ATTR_ODBC_VERSION, 3usize as *mut c_void, 0),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_DBC, env, &mut dbc), SQL_SUCCESS);

        let mut input = b"DSN=mock;\0".to_vec();
        let mut output = [0u8; 128];
        let mut output_length: i16 = 0;
        assert_eq!(
            driver_connect(
                dbc,
                std::ptr::null_mut(),
                input.as_mut_ptr(),
                -3,
                output.as_mut_ptr(),
                output.len() as i16,
                &mut output_length,
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut stmt), SQL_SUCCESS);

        // SQL_INTEGER -> fixed targets ignore BufferLength and report the C
        // type size. The column is then consumed.
        positioned(*exec_direct, *fetch, stmt, customer);
        assert_eq!(
            get_data(
                stmt,
                1,
                SQL_C_SLONG,
                value.as_mut_ptr().cast(),
                0,
                &mut indicator,
            ),
            SQL_SUCCESS
        );
        assert_eq!(indicator, 4);
        assert_eq!(&value[..4], &1_i32.to_le_bytes());
        assert_eq!(
            get_data(
                stmt,
                1,
                SQL_C_SLONG,
                value.as_mut_ptr().cast(),
                0,
                &mut indicator,
            ),
            SQL_NO_DATA
        );

        // SQL_INTEGER -> SQL_C_WCHAR is UTF-16LE with a byte indicator.
        positioned(*exec_direct, *fetch, stmt, customer);
        assert_eq!(
            get_data(
                stmt,
                1,
                SQL_C_WCHAR,
                value.as_mut_ptr().cast(),
                64,
                &mut indicator,
            ),
            SQL_SUCCESS
        );
        assert_eq!((indicator, &value[..4]), (2, &[b'1', 0, 0, 0][..]));

        // SQL_DECIMAL -> double.
        positioned(*exec_direct, *fetch, stmt, decimal);
        assert_eq!(
            get_data(
                stmt,
                1,
                SQL_C_DOUBLE,
                value.as_mut_ptr().cast(),
                0,
                &mut indicator,
            ),
            SQL_SUCCESS
        );
        assert_eq!((indicator, &value[..8]), (8, &5000.0_f64.to_le_bytes()[..]));

        // SQL_FLOAT -> integer truncates the fraction with 01S07.
        positioned(*exec_direct, *fetch, stmt, rating);
        assert_eq!(
            get_data(
                stmt,
                1,
                SQL_C_SLONG,
                value.as_mut_ptr().cast(),
                0,
                &mut indicator,
            ),
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(
            &diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            b"01S07"
        );
        assert_eq!((indicator, &value[..4]), (4, &4_i32.to_le_bytes()[..]));

        // SQL_FLOAT -> character with no room for the whole part is 22003.
        positioned(*exec_direct, *fetch, stmt, rating);
        assert_eq!(
            get_data(
                stmt,
                1,
                SQL_C_CHAR,
                value.as_mut_ptr().cast(),
                1,
                &mut indicator,
            ),
            SQL_ERROR
        );
        assert_eq!(
            &diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            b"22003"
        );

        // SQL_BIT -> SQL_C_BIT.
        positioned(*exec_direct, *fetch, stmt, active);
        assert_eq!(
            get_data(
                stmt,
                1,
                SQL_C_BIT,
                value.as_mut_ptr().cast(),
                0,
                &mut indicator,
            ),
            SQL_SUCCESS
        );
        assert_eq!((indicator, value[0]), (1, 1));

        // SQL_VARCHAR -> SQL_C_WCHAR.
        positioned(*exec_direct, *fetch, stmt, country);
        assert_eq!(
            get_data(
                stmt,
                1,
                SQL_C_WCHAR,
                value.as_mut_ptr().cast(),
                64,
                &mut indicator,
            ),
            SQL_SUCCESS
        );
        assert_eq!((indicator, &value[..6]), (4, &[b'U', 0, b'S', 0, 0, 0][..]));

        // SQL_TYPE_TIMESTAMP -> struct, date (01S07), and an undefined numeric
        // conversion (07006).
        positioned(*exec_direct, *fetch, stmt, created_at);
        assert_eq!(
            get_data(
                stmt,
                1,
                SQL_C_TYPE_TIMESTAMP,
                value.as_mut_ptr().cast(),
                0,
                &mut indicator,
            ),
            SQL_SUCCESS
        );
        assert_eq!(indicator, 16);
        assert_eq!(
            &value[..16],
            &[
                0xe7, 0x07, 0x01, 0x00, 0x0f, 0x00, 0x0a, 0x00, 0x1e, 0x00, 0, 0, 0, 0, 0, 0
            ]
        );

        positioned(*exec_direct, *fetch, stmt, created_at);
        assert_eq!(
            get_data(
                stmt,
                1,
                SQL_C_TYPE_DATE,
                value.as_mut_ptr().cast(),
                0,
                &mut indicator,
            ),
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(
            &diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            b"01S07"
        );
        assert_eq!(
            (indicator, &value[..6]),
            (6, &[0xe7, 0x07, 0x01, 0x00, 0x0f, 0x00][..])
        );

        positioned(*exec_direct, *fetch, stmt, created_at);
        assert_eq!(
            get_data(
                stmt,
                1,
                SQL_C_SLONG,
                value.as_mut_ptr().cast(),
                0,
                &mut indicator,
            ),
            SQL_ERROR
        );
        assert_eq!(
            &diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            b"07006"
        );

        // NULL integer cells set SQL_NULL_DATA for fixed and character targets.
        positioned(*exec_direct, *fetch, stmt, nullable);
        assert_eq!(
            get_data(
                stmt,
                1,
                SQL_C_SLONG,
                value.as_mut_ptr().cast(),
                0,
                &mut indicator,
            ),
            SQL_SUCCESS
        );
        assert_eq!(indicator, SQL_NULL_DATA);
        positioned(*exec_direct, *fetch, stmt, nullable);
        assert_eq!(
            get_data(
                stmt,
                1,
                SQL_C_WCHAR,
                value.as_mut_ptr().cast(),
                64,
                &mut indicator,
            ),
            SQL_SUCCESS
        );
        assert_eq!(indicator, SQL_NULL_DATA);

        // An unknown C identifier is HY003 and a deferred one is HYC00.
        positioned(*exec_direct, *fetch, stmt, customer);
        assert_eq!(
            get_data(stmt, 1, 4, value.as_mut_ptr().cast(), 64, &mut indicator,),
            SQL_ERROR
        );
        assert_eq!(
            &diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            b"HY003"
        );
        positioned(*exec_direct, *fetch, stmt, customer);
        assert_eq!(
            get_data(
                stmt,
                1,
                SQL_C_DEFAULT,
                value.as_mut_ptr().cast(),
                64,
                &mut indicator,
            ),
            SQL_ERROR
        );
        assert_eq!(
            &diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            b"HYC00"
        );

        // SQLDisconnect invalidates live statement handles, so free the
        // statement first.
        assert_eq!(free(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
        assert_eq!(disconnect(dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }

    env_guard.remove("FLEX_ODBC_CONFIG");
}

/// `SQL_C_WCHAR` part reads hold a split surrogate pair for the next call:
/// `"ab😀cd"` in an 8-byte buffer copies `ab` first, then `😀c`, then `d`.
#[test]
fn get_data_wchar_pair_part_read() {
    let mock = mock_sidecar_path();
    assert!(
        mock.is_file(),
        "mock sidecar is not built at {}; run `cargo build -p flex-odbc-test-harness`",
        mock.display()
    );

    let temp = tempfile::tempdir().expect("tempdir");
    let config = temp.path().join("driver.properties");
    std::fs::write(
        &config,
        format!(
            "implementation.cmd=\"{}\"\nprotocol.type=protobuf\nipc.mode=pipe\n",
            mock.display()
        ),
    )
    .expect("write driver.properties");

    // SAFETY: the config-using tests are serialized by CONFIG_ENV_LOCK.
    let _env_lock = CONFIG_ENV_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let env_guard = EnvGuard::new();
    env_guard.set("FLEX_ODBC_CONFIG", &config);

    let library = library();
    // SAFETY: symbols resolved with the signatures the driver exports.
    let alloc: Symbol<'_, AllocHandleFn> =
        unsafe { library.get(b"SQLAllocHandle\0") }.expect("SQLAllocHandle");
    let free: Symbol<'_, FreeHandleFn> =
        unsafe { library.get(b"SQLFreeHandle\0") }.expect("SQLFreeHandle");
    let set_env_attr: Symbol<'_, SetEnvAttrFn> =
        unsafe { library.get(b"SQLSetEnvAttr\0") }.expect("SQLSetEnvAttr");
    let get_diag_rec: Symbol<'_, GetDiagRecFn> =
        unsafe { library.get(b"SQLGetDiagRec\0") }.expect("SQLGetDiagRec");
    let driver_connect: Symbol<'_, DriverConnectFn> =
        unsafe { library.get(b"SQLDriverConnect\0") }.expect("SQLDriverConnect");
    let disconnect: Symbol<'_, DisconnectFn> =
        unsafe { library.get(b"SQLDisconnect\0") }.expect("SQLDisconnect");
    let exec_direct_w: Symbol<'_, ExecDirectWFn> =
        unsafe { library.get(b"SQLExecDirectW\0") }.expect("SQLExecDirectW");
    let fetch: Symbol<'_, FetchFn> = unsafe { library.get(b"SQLFetch\0") }.expect("SQLFetch");
    let get_data: Symbol<'_, GetDataFn> =
        unsafe { library.get(b"SQLGetData\0") }.expect("SQLGetData");

    let mut env: SqlHandle = std::ptr::null_mut();
    let mut dbc: SqlHandle = std::ptr::null_mut();
    let mut stmt: SqlHandle = std::ptr::null_mut();
    let mut indicator: isize = 0;

    // SAFETY: the driver owns whatever it allocates and we free it below.
    unsafe {
        assert_eq!(
            alloc(SQL_HANDLE_ENV, std::ptr::null_mut(), &mut env),
            SQL_SUCCESS
        );
        assert_eq!(
            set_env_attr(env, SQL_ATTR_ODBC_VERSION, 3usize as *mut c_void, 0),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_DBC, env, &mut dbc), SQL_SUCCESS);

        let mut input = b"DSN=mock;\0".to_vec();
        let mut output = [0u8; 128];
        let mut output_length: i16 = 0;
        assert_eq!(
            driver_connect(
                dbc,
                std::ptr::null_mut(),
                input.as_mut_ptr(),
                -3,
                output.as_mut_ptr(),
                output.len() as i16,
                &mut output_length,
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut stmt), SQL_SUCCESS);
        // The wide entrypoint carries the non-BMP literal without CP_ACP loss.
        let mut wide: Vec<u16> = "select 'ab😀cd' as pair_text".encode_utf16().collect();
        wide.push(0);
        assert_eq!(exec_direct_w(stmt, wide.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(fetch(stmt), SQL_SUCCESS);

        // Call 1: three units fit, but the third is the high surrogate.
        let mut data = [0xFFu8; 8];
        assert_eq!(
            get_data(
                stmt,
                1,
                SQL_C_WCHAR,
                data.as_mut_ptr().cast(),
                8,
                &mut indicator,
            ),
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(
            &diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            b"01004"
        );
        assert_eq!(indicator, 12);
        assert_eq!(&data, &[0x61, 0x00, 0x62, 0x00, 0x00, 0x00, 0xFF, 0xFF]);

        // Call 2: the held pair plus the next unit fill the buffer.
        let mut data = [0xFFu8; 8];
        assert_eq!(
            get_data(
                stmt,
                1,
                SQL_C_WCHAR,
                data.as_mut_ptr().cast(),
                8,
                &mut indicator,
            ),
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(
            &diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            b"01004"
        );
        assert_eq!(indicator, 8);
        assert_eq!(&data, &[0x3D, 0xD8, 0x00, 0xDE, 0x63, 0x00, 0x00, 0x00]);

        // Call 3: only the final unit remains.
        let mut data = [0xFFu8; 8];
        assert_eq!(
            get_data(
                stmt,
                1,
                SQL_C_WCHAR,
                data.as_mut_ptr().cast(),
                8,
                &mut indicator,
            ),
            SQL_SUCCESS
        );
        assert_eq!(
            diagnostic_return(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            SQL_NO_DATA
        );
        assert_eq!(indicator, 2);
        assert_eq!(&data[..4], &[0x64, 0x00, 0x00, 0x00]);
        assert_eq!(&data[4..], &[0xFF, 0xFF, 0xFF, 0xFF]);

        assert_eq!(free(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
        assert_eq!(disconnect(dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }

    env_guard.remove("FLEX_ODBC_CONFIG");
}

/// A whole surrogate pair that exactly fits the `SQL_C_WCHAR` capacity succeeds
/// without a truncation warning.
#[test]
fn get_data_wchar_pair_exact_fit() {
    let mock = mock_sidecar_path();
    assert!(
        mock.is_file(),
        "mock sidecar is not built at {}; run `cargo build -p flex-odbc-test-harness`",
        mock.display()
    );

    let temp = tempfile::tempdir().expect("tempdir");
    let config = temp.path().join("driver.properties");
    std::fs::write(
        &config,
        format!(
            "implementation.cmd=\"{}\"\nprotocol.type=protobuf\nipc.mode=pipe\n",
            mock.display()
        ),
    )
    .expect("write driver.properties");

    // SAFETY: the config-using tests are serialized by CONFIG_ENV_LOCK.
    let _env_lock = CONFIG_ENV_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let env_guard = EnvGuard::new();
    env_guard.set("FLEX_ODBC_CONFIG", &config);

    let library = library();
    // SAFETY: symbols resolved with the signatures the driver exports.
    let alloc: Symbol<'_, AllocHandleFn> =
        unsafe { library.get(b"SQLAllocHandle\0") }.expect("SQLAllocHandle");
    let free: Symbol<'_, FreeHandleFn> =
        unsafe { library.get(b"SQLFreeHandle\0") }.expect("SQLFreeHandle");
    let set_env_attr: Symbol<'_, SetEnvAttrFn> =
        unsafe { library.get(b"SQLSetEnvAttr\0") }.expect("SQLSetEnvAttr");
    let get_diag_rec: Symbol<'_, GetDiagRecFn> =
        unsafe { library.get(b"SQLGetDiagRec\0") }.expect("SQLGetDiagRec");
    let driver_connect: Symbol<'_, DriverConnectFn> =
        unsafe { library.get(b"SQLDriverConnect\0") }.expect("SQLDriverConnect");
    let disconnect: Symbol<'_, DisconnectFn> =
        unsafe { library.get(b"SQLDisconnect\0") }.expect("SQLDisconnect");
    let exec_direct_w: Symbol<'_, ExecDirectWFn> =
        unsafe { library.get(b"SQLExecDirectW\0") }.expect("SQLExecDirectW");
    let fetch: Symbol<'_, FetchFn> = unsafe { library.get(b"SQLFetch\0") }.expect("SQLFetch");
    let get_data: Symbol<'_, GetDataFn> =
        unsafe { library.get(b"SQLGetData\0") }.expect("SQLGetData");

    let mut env: SqlHandle = std::ptr::null_mut();
    let mut dbc: SqlHandle = std::ptr::null_mut();
    let mut stmt: SqlHandle = std::ptr::null_mut();
    let mut indicator: isize = 0;

    // SAFETY: the driver owns whatever it allocates and we free it below.
    unsafe {
        assert_eq!(
            alloc(SQL_HANDLE_ENV, std::ptr::null_mut(), &mut env),
            SQL_SUCCESS
        );
        assert_eq!(
            set_env_attr(env, SQL_ATTR_ODBC_VERSION, 3usize as *mut c_void, 0),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_DBC, env, &mut dbc), SQL_SUCCESS);

        let mut input = b"DSN=mock;\0".to_vec();
        let mut output = [0u8; 128];
        let mut output_length: i16 = 0;
        assert_eq!(
            driver_connect(
                dbc,
                std::ptr::null_mut(),
                input.as_mut_ptr(),
                -3,
                output.as_mut_ptr(),
                output.len() as i16,
                &mut output_length,
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut stmt), SQL_SUCCESS);
        let mut wide: Vec<u16> = "select '😀' as pair_text".encode_utf16().collect();
        wide.push(0);
        assert_eq!(exec_direct_w(stmt, wide.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(fetch(stmt), SQL_SUCCESS);

        let mut data = [0xFFu8; 6];
        assert_eq!(
            get_data(
                stmt,
                1,
                SQL_C_WCHAR,
                data.as_mut_ptr().cast(),
                6,
                &mut indicator,
            ),
            SQL_SUCCESS
        );
        assert_eq!(
            diagnostic_return(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            SQL_NO_DATA
        );
        assert_eq!(indicator, 4);
        assert_eq!(&data, &[0x3D, 0xD8, 0x00, 0xDE, 0x00, 0x00]);

        assert_eq!(free(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
        assert_eq!(disconnect(dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }

    env_guard.remove("FLEX_ODBC_CONFIG");
}

/// A `SQL_C_WCHAR` buffer with room for only one unit copies no data, writes
/// just the terminator, reports the remaining length, and a later larger buffer
/// completes the pair.
#[test]
fn get_data_wchar_pair_insufficient_buffer() {
    let mock = mock_sidecar_path();
    assert!(
        mock.is_file(),
        "mock sidecar is not built at {}; run `cargo build -p flex-odbc-test-harness`",
        mock.display()
    );

    let temp = tempfile::tempdir().expect("tempdir");
    let config = temp.path().join("driver.properties");
    std::fs::write(
        &config,
        format!(
            "implementation.cmd=\"{}\"\nprotocol.type=protobuf\nipc.mode=pipe\n",
            mock.display()
        ),
    )
    .expect("write driver.properties");

    // SAFETY: the config-using tests are serialized by CONFIG_ENV_LOCK.
    let _env_lock = CONFIG_ENV_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let env_guard = EnvGuard::new();
    env_guard.set("FLEX_ODBC_CONFIG", &config);

    let library = library();
    // SAFETY: symbols resolved with the signatures the driver exports.
    let alloc: Symbol<'_, AllocHandleFn> =
        unsafe { library.get(b"SQLAllocHandle\0") }.expect("SQLAllocHandle");
    let free: Symbol<'_, FreeHandleFn> =
        unsafe { library.get(b"SQLFreeHandle\0") }.expect("SQLFreeHandle");
    let set_env_attr: Symbol<'_, SetEnvAttrFn> =
        unsafe { library.get(b"SQLSetEnvAttr\0") }.expect("SQLSetEnvAttr");
    let get_diag_rec: Symbol<'_, GetDiagRecFn> =
        unsafe { library.get(b"SQLGetDiagRec\0") }.expect("SQLGetDiagRec");
    let driver_connect: Symbol<'_, DriverConnectFn> =
        unsafe { library.get(b"SQLDriverConnect\0") }.expect("SQLDriverConnect");
    let disconnect: Symbol<'_, DisconnectFn> =
        unsafe { library.get(b"SQLDisconnect\0") }.expect("SQLDisconnect");
    let exec_direct_w: Symbol<'_, ExecDirectWFn> =
        unsafe { library.get(b"SQLExecDirectW\0") }.expect("SQLExecDirectW");
    let fetch: Symbol<'_, FetchFn> = unsafe { library.get(b"SQLFetch\0") }.expect("SQLFetch");
    let get_data: Symbol<'_, GetDataFn> =
        unsafe { library.get(b"SQLGetData\0") }.expect("SQLGetData");

    let mut env: SqlHandle = std::ptr::null_mut();
    let mut dbc: SqlHandle = std::ptr::null_mut();
    let mut stmt: SqlHandle = std::ptr::null_mut();
    let mut indicator: isize = 0;

    // SAFETY: the driver owns whatever it allocates and we free it below.
    unsafe {
        assert_eq!(
            alloc(SQL_HANDLE_ENV, std::ptr::null_mut(), &mut env),
            SQL_SUCCESS
        );
        assert_eq!(
            set_env_attr(env, SQL_ATTR_ODBC_VERSION, 3usize as *mut c_void, 0),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_DBC, env, &mut dbc), SQL_SUCCESS);

        let mut input = b"DSN=mock;\0".to_vec();
        let mut output = [0u8; 128];
        let mut output_length: i16 = 0;
        assert_eq!(
            driver_connect(
                dbc,
                std::ptr::null_mut(),
                input.as_mut_ptr(),
                -3,
                output.as_mut_ptr(),
                output.len() as i16,
                &mut output_length,
                0,
            ),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut stmt), SQL_SUCCESS);
        let mut wide: Vec<u16> = "select '😀' as pair_text".encode_utf16().collect();
        wide.push(0);
        assert_eq!(exec_direct_w(stmt, wide.as_mut_ptr(), -3), SQL_SUCCESS);
        assert_eq!(fetch(stmt), SQL_SUCCESS);

        // Call 1: one unit of capacity cannot hold the pair.
        let mut data = [0xFFu8; 4];
        assert_eq!(
            get_data(
                stmt,
                1,
                SQL_C_WCHAR,
                data.as_mut_ptr().cast(),
                4,
                &mut indicator,
            ),
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(
            &diagnostic_state(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            b"01004"
        );
        assert_eq!(indicator, 4);
        assert_eq!(&data, &[0x00, 0x00, 0xFF, 0xFF]);

        // Call 2: a larger buffer completes the pair.
        let mut data = [0xFFu8; 6];
        assert_eq!(
            get_data(
                stmt,
                1,
                SQL_C_WCHAR,
                data.as_mut_ptr().cast(),
                6,
                &mut indicator,
            ),
            SQL_SUCCESS
        );
        assert_eq!(
            diagnostic_return(*get_diag_rec, SQL_HANDLE_STMT, stmt),
            SQL_NO_DATA
        );
        assert_eq!(indicator, 4);
        assert_eq!(&data, &[0x3D, 0xD8, 0x00, 0xDE, 0x00, 0x00]);

        assert_eq!(free(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
        assert_eq!(disconnect(dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }

    env_guard.remove("FLEX_ODBC_CONFIG");
}

/// Sets `FLEX_ODBC_CONFIG` under `CONFIG_ENV_LOCK` for the lifetime of the
/// guard and restores the previous value on drop, so a panic cannot leak the
/// process-global variable.
struct ConfigOverride {
    // Declared before `_lock` so the environment is restored while the lock is
    // still held.
    _env: EnvGuard,
    _lock: std::sync::MutexGuard<'static, ()>,
}

impl ConfigOverride {
    fn set(path: &Path) -> Self {
        let lock = CONFIG_ENV_LOCK
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let env = EnvGuard::new();
        env.set("FLEX_ODBC_CONFIG", path);
        Self {
            _env: env,
            _lock: lock,
        }
    }
}

/// A config that loads but is unusable (missing `protocol.type`).
fn unusable_config(dir: &Path) -> PathBuf {
    let path = dir.join("driver.properties");
    std::fs::write(&path, "implementation.cmd=sidecar.exe\nipc.mode=pipe\n")
        .expect("write driver.properties");
    path
}

/// Allocate a config-failed ENV and a host-only DBC through the DLL.
///
/// # Safety
///
/// The entrypoints must be resolved from a loaded driver.
unsafe fn config_failed_handles(
    alloc: AllocHandleFn,
    set_env_attr: SetEnvAttrFn,
) -> (SqlHandle, SqlHandle) {
    let mut env: SqlHandle = std::ptr::null_mut();
    assert_eq!(
        unsafe { alloc(SQL_HANDLE_ENV, std::ptr::null_mut(), &mut env) },
        SQL_SUCCESS
    );
    assert!(!env.is_null());
    assert_eq!(
        unsafe { set_env_attr(env, SQL_ATTR_ODBC_VERSION, 3usize as *mut c_void, 0) },
        SQL_SUCCESS
    );
    let mut dbc: SqlHandle = std::ptr::null_mut();
    assert_eq!(unsafe { alloc(SQL_HANDLE_DBC, env, &mut dbc) }, SQL_SUCCESS);
    assert!(!dbc.is_null());
    (env, dbc)
}

/// The message text of the first diagnostic record.
fn diagnostic_message(get_diag_rec: GetDiagRecFn, handle_type: i16, handle: SqlHandle) -> Vec<u8> {
    let mut state = [0u8; 6];
    let mut native_error: i32 = 0;
    let mut message = [0u8; 256];
    let mut length: i16 = 0;
    // SAFETY: buffers are sized for the call.
    let return_code = unsafe {
        get_diag_rec(
            handle_type,
            handle,
            1,
            state.as_mut_ptr(),
            &mut native_error,
            message.as_mut_ptr(),
            message.len() as i16,
            &mut length,
        )
    };
    assert!(
        return_code == SQL_SUCCESS || return_code == SQL_SUCCESS_WITH_INFO,
        "missing diagnostic record (SQLGetDiagRec returned {return_code})"
    );
    message[..length as usize].to_vec()
}

#[test]
fn config_missing_file_surfaces_im002_on_connect() {
    let temp = tempfile::tempdir().expect("tempdir");
    let missing = temp.path().join("missing.properties");
    let _config = ConfigOverride::set(&missing);
    let library = library();

    // SAFETY: symbols resolved with the signatures the driver exports.
    let alloc: Symbol<'_, AllocHandleFn> =
        unsafe { library.get(b"SQLAllocHandle\0") }.expect("SQLAllocHandle");
    let free: Symbol<'_, FreeHandleFn> =
        unsafe { library.get(b"SQLFreeHandle\0") }.expect("SQLFreeHandle");
    let set_env_attr: Symbol<'_, SetEnvAttrFn> =
        unsafe { library.get(b"SQLSetEnvAttr\0") }.expect("SQLSetEnvAttr");
    let get_diag_rec: Symbol<'_, GetDiagRecFn> =
        unsafe { library.get(b"SQLGetDiagRec\0") }.expect("SQLGetDiagRec");
    let driver_connect: Symbol<'_, DriverConnectFn> =
        unsafe { library.get(b"SQLDriverConnect\0") }.expect("SQLDriverConnect");
    let connect: Symbol<'_, ConnectFn> =
        unsafe { library.get(b"SQLConnect\0") }.expect("SQLConnect");

    // SAFETY: live handles from the driver; buffers are valid.
    unsafe {
        let (env, dbc) = config_failed_handles(*alloc, *set_env_attr);
        let mut driver_input = b"DSN=mock;\0".to_vec();
        assert_eq!(
            driver_connect(
                dbc,
                std::ptr::null_mut(),
                driver_input.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_ERROR
        );
        let mut server = b"mock\0".to_vec();
        assert_eq!(
            connect(
                dbc,
                server.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_ERROR
        );
        assert_eq!(
            &diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            b"IM002"
        );
        assert!(!diagnostic_message(*get_diag_rec, SQL_HANDLE_DBC, dbc).is_empty());
        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }
}

#[test]
fn config_invalid_property_surfaces_im001_on_connect() {
    let temp = tempfile::tempdir().expect("tempdir");
    let config = unusable_config(temp.path());
    let _config = ConfigOverride::set(&config);
    let library = library();

    // SAFETY: symbols resolved with the signatures the driver exports.
    let alloc: Symbol<'_, AllocHandleFn> =
        unsafe { library.get(b"SQLAllocHandle\0") }.expect("SQLAllocHandle");
    let free: Symbol<'_, FreeHandleFn> =
        unsafe { library.get(b"SQLFreeHandle\0") }.expect("SQLFreeHandle");
    let set_env_attr: Symbol<'_, SetEnvAttrFn> =
        unsafe { library.get(b"SQLSetEnvAttr\0") }.expect("SQLSetEnvAttr");
    let get_diag_rec: Symbol<'_, GetDiagRecFn> =
        unsafe { library.get(b"SQLGetDiagRec\0") }.expect("SQLGetDiagRec");
    let driver_connect: Symbol<'_, DriverConnectFn> =
        unsafe { library.get(b"SQLDriverConnect\0") }.expect("SQLDriverConnect");
    let connect: Symbol<'_, ConnectFn> =
        unsafe { library.get(b"SQLConnect\0") }.expect("SQLConnect");

    // SAFETY: live handles from the driver; buffers are valid.
    unsafe {
        let (env, dbc) = config_failed_handles(*alloc, *set_env_attr);
        let mut driver_input = b"DSN=mock;\0".to_vec();
        assert_eq!(
            driver_connect(
                dbc,
                std::ptr::null_mut(),
                driver_input.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_ERROR
        );
        let mut server = b"mock\0".to_vec();
        assert_eq!(
            connect(
                dbc,
                server.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_ERROR
        );
        assert_eq!(
            &diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            b"IM001"
        );
        let message = diagnostic_message(*get_diag_rec, SQL_HANDLE_DBC, dbc);
        assert!(
            String::from_utf8_lossy(&message).contains("protocol.type"),
            "{}",
            String::from_utf8_lossy(&message)
        );
        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }
}

#[test]
fn config_unsupported_transport_surfaces_im001_on_connect() {
    let temp = tempfile::tempdir().expect("tempdir");
    let config = temp.path().join("driver.properties");
    std::fs::write(
        &config,
        "implementation.cmd=sidecar.exe\nprotocol.type=protobuf\nipc.mode=socket\n",
    )
    .expect("write driver.properties");
    let _config = ConfigOverride::set(&config);
    let library = library();

    // SAFETY: symbols resolved with the signatures the driver exports.
    let alloc: Symbol<'_, AllocHandleFn> =
        unsafe { library.get(b"SQLAllocHandle\0") }.expect("SQLAllocHandle");
    let free: Symbol<'_, FreeHandleFn> =
        unsafe { library.get(b"SQLFreeHandle\0") }.expect("SQLFreeHandle");
    let set_env_attr: Symbol<'_, SetEnvAttrFn> =
        unsafe { library.get(b"SQLSetEnvAttr\0") }.expect("SQLSetEnvAttr");
    let get_diag_rec: Symbol<'_, GetDiagRecFn> =
        unsafe { library.get(b"SQLGetDiagRec\0") }.expect("SQLGetDiagRec");
    let driver_connect: Symbol<'_, DriverConnectFn> =
        unsafe { library.get(b"SQLDriverConnect\0") }.expect("SQLDriverConnect");
    let connect: Symbol<'_, ConnectFn> =
        unsafe { library.get(b"SQLConnect\0") }.expect("SQLConnect");

    // SAFETY: live handles from the driver; buffers are valid.
    unsafe {
        let (env, dbc) = config_failed_handles(*alloc, *set_env_attr);
        let mut driver_input = b"DSN=mock;\0".to_vec();
        assert_eq!(
            driver_connect(
                dbc,
                std::ptr::null_mut(),
                driver_input.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_ERROR
        );
        let mut server = b"mock\0".to_vec();
        assert_eq!(
            connect(
                dbc,
                server.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_ERROR
        );
        assert_eq!(
            &diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            b"IM001"
        );
        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }
}

#[test]
fn config_missing_file_surfaces_im002_through_wide_diag() {
    let temp = tempfile::tempdir().expect("tempdir");
    let missing = temp.path().join("missing.properties");
    let _config = ConfigOverride::set(&missing);
    let library = library();

    // SAFETY: symbols resolved with the signatures the driver exports.
    let alloc: Symbol<'_, AllocHandleFn> =
        unsafe { library.get(b"SQLAllocHandle\0") }.expect("SQLAllocHandle");
    let free: Symbol<'_, FreeHandleFn> =
        unsafe { library.get(b"SQLFreeHandle\0") }.expect("SQLFreeHandle");
    let set_env_attr: Symbol<'_, SetEnvAttrFn> =
        unsafe { library.get(b"SQLSetEnvAttr\0") }.expect("SQLSetEnvAttr");
    let get_diag_rec_w: Symbol<'_, GetDiagRecWFn> =
        unsafe { library.get(b"SQLGetDiagRecW\0") }.expect("SQLGetDiagRecW");
    let driver_connect: Symbol<'_, DriverConnectFn> =
        unsafe { library.get(b"SQLDriverConnect\0") }.expect("SQLDriverConnect");

    // SAFETY: live handles from the driver; buffers are valid UTF-16.
    unsafe {
        let (env, dbc) = config_failed_handles(*alloc, *set_env_attr);
        let mut driver_input = b"DSN=mock;\0".to_vec();
        assert_eq!(
            driver_connect(
                dbc,
                std::ptr::null_mut(),
                driver_input.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_ERROR
        );
        let mut state = [0u16; 6];
        let mut native_error: i32 = 0;
        let mut message = [0u16; 256];
        let mut length: i16 = 0;
        assert_eq!(
            get_diag_rec_w(
                SQL_HANDLE_DBC,
                dbc,
                1,
                state.as_mut_ptr(),
                &mut native_error,
                message.as_mut_ptr(),
                message.len() as i16,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(&state[..5], &[73u16, 77, 48, 48, 50][..]);
        assert!(length > 0);
        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }
}

#[test]
fn config_invalid_property_surfaces_im001_through_wide_diag() {
    let temp = tempfile::tempdir().expect("tempdir");
    let config = unusable_config(temp.path());
    let _config = ConfigOverride::set(&config);
    let library = library();

    // SAFETY: symbols resolved with the signatures the driver exports.
    let alloc: Symbol<'_, AllocHandleFn> =
        unsafe { library.get(b"SQLAllocHandle\0") }.expect("SQLAllocHandle");
    let free: Symbol<'_, FreeHandleFn> =
        unsafe { library.get(b"SQLFreeHandle\0") }.expect("SQLFreeHandle");
    let set_env_attr: Symbol<'_, SetEnvAttrFn> =
        unsafe { library.get(b"SQLSetEnvAttr\0") }.expect("SQLSetEnvAttr");
    let get_diag_rec_w: Symbol<'_, GetDiagRecWFn> =
        unsafe { library.get(b"SQLGetDiagRecW\0") }.expect("SQLGetDiagRecW");
    let driver_connect: Symbol<'_, DriverConnectFn> =
        unsafe { library.get(b"SQLDriverConnect\0") }.expect("SQLDriverConnect");

    // SAFETY: live handles from the driver; buffers are valid UTF-16.
    unsafe {
        let (env, dbc) = config_failed_handles(*alloc, *set_env_attr);
        let mut driver_input = b"DSN=mock;\0".to_vec();
        assert_eq!(
            driver_connect(
                dbc,
                std::ptr::null_mut(),
                driver_input.as_mut_ptr(),
                -3,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_ERROR
        );
        let mut state = [0u16; 6];
        let mut native_error: i32 = 0;
        let mut message = [0u16; 256];
        let mut length: i16 = 0;
        assert_eq!(
            get_diag_rec_w(
                SQL_HANDLE_DBC,
                dbc,
                1,
                state.as_mut_ptr(),
                &mut native_error,
                message.as_mut_ptr(),
                message.len() as i16,
                &mut length,
            ),
            SQL_SUCCESS
        );
        assert_eq!(&state[..5], &[73u16, 77, 48, 48, 49][..]);
        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }
}

#[test]
fn config_failure_precedes_empty_connection_string() {
    // Missing configuration: an empty input is IM002, not 08001.
    let temp = tempfile::tempdir().expect("tempdir");
    let missing = temp.path().join("missing.properties");
    {
        let _config = ConfigOverride::set(&missing);
        let library = library();
        // SAFETY: symbols resolved with the signatures the driver exports.
        let alloc: Symbol<'_, AllocHandleFn> =
            unsafe { library.get(b"SQLAllocHandle\0") }.expect("SQLAllocHandle");
        let free: Symbol<'_, FreeHandleFn> =
            unsafe { library.get(b"SQLFreeHandle\0") }.expect("SQLFreeHandle");
        let set_env_attr: Symbol<'_, SetEnvAttrFn> =
            unsafe { library.get(b"SQLSetEnvAttr\0") }.expect("SQLSetEnvAttr");
        let get_diag_rec: Symbol<'_, GetDiagRecFn> =
            unsafe { library.get(b"SQLGetDiagRec\0") }.expect("SQLGetDiagRec");
        let driver_connect: Symbol<'_, DriverConnectFn> =
            unsafe { library.get(b"SQLDriverConnect\0") }.expect("SQLDriverConnect");

        // SAFETY: live handles from the driver; the input is empty.
        unsafe {
            let (env, dbc) = config_failed_handles(*alloc, *set_env_attr);
            assert_eq!(
                driver_connect(
                    dbc,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    0,
                    std::ptr::null_mut(),
                    0,
                    std::ptr::null_mut(),
                    0,
                ),
                SQL_ERROR
            );
            assert_eq!(
                &diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
                b"IM002"
            );
            assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
            assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
        }
    }

    // Unusable configuration: an empty input is IM001, not 08001.
    let temp = tempfile::tempdir().expect("tempdir");
    let config = unusable_config(temp.path());
    let _config = ConfigOverride::set(&config);
    let library = library();
    // SAFETY: symbols resolved with the signatures the driver exports.
    let alloc: Symbol<'_, AllocHandleFn> =
        unsafe { library.get(b"SQLAllocHandle\0") }.expect("SQLAllocHandle");
    let free: Symbol<'_, FreeHandleFn> =
        unsafe { library.get(b"SQLFreeHandle\0") }.expect("SQLFreeHandle");
    let set_env_attr: Symbol<'_, SetEnvAttrFn> =
        unsafe { library.get(b"SQLSetEnvAttr\0") }.expect("SQLSetEnvAttr");
    let get_diag_rec: Symbol<'_, GetDiagRecFn> =
        unsafe { library.get(b"SQLGetDiagRec\0") }.expect("SQLGetDiagRec");
    let driver_connect: Symbol<'_, DriverConnectFn> =
        unsafe { library.get(b"SQLDriverConnect\0") }.expect("SQLDriverConnect");

    // SAFETY: live handles from the driver; the input is empty.
    unsafe {
        let (env, dbc) = config_failed_handles(*alloc, *set_env_attr);
        assert_eq!(
            driver_connect(
                dbc,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            ),
            SQL_ERROR
        );
        assert_eq!(
            &diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc),
            b"IM001"
        );
        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }
}

#[test]
fn config_failed_handles_free_without_a_sidecar() {
    let temp = tempfile::tempdir().expect("tempdir");
    let missing = temp.path().join("missing.properties");
    let _config = ConfigOverride::set(&missing);
    let library = library();

    // SAFETY: symbols resolved with the signatures the driver exports.
    let alloc: Symbol<'_, AllocHandleFn> =
        unsafe { library.get(b"SQLAllocHandle\0") }.expect("SQLAllocHandle");
    let free: Symbol<'_, FreeHandleFn> =
        unsafe { library.get(b"SQLFreeHandle\0") }.expect("SQLFreeHandle");
    let set_env_attr: Symbol<'_, SetEnvAttrFn> =
        unsafe { library.get(b"SQLSetEnvAttr\0") }.expect("SQLSetEnvAttr");

    // SAFETY: live handles from the driver. No sidecar exists, so the frees
    // complete without any request.
    unsafe {
        let (env, dbc) = config_failed_handles(*alloc, *set_env_attr);
        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }
}
