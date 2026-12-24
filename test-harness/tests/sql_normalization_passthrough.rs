// Integration-test helpers run only under `cargo test`; clippy's test
// allowances do not cover helper functions outside `#[test]`, and the DLL
// calls are raw C ABI.
#![allow(clippy::unwrap_used, clippy::undocumented_unsafe_blocks)]
#![allow(clippy::too_many_lines)]

//! SDK conformance: formerly rejected T-SQL passes through the host.
//!
//! Every SQL-bearing entrypoint forwards the application text per ADR 0017 §2;
//! only the §3 mappings rewrite it. There is no SQL Server capture here: the
//! spec in `docs/test-specs/phase-0/sql-normalization.md` and the golden
//! `passthrough` cases are the oracle.

use std::path::Path;

use flex_odbc::odbc::convert::types::{SQL_C_BINARY, SQL_C_CHAR, SQL_C_GUID};
use flex_odbc_test_harness::*;

const MOCK: &str = env!("CARGO_BIN_EXE_flex-odbc-mock-sidecar");
const NTS: SQLINTEGER = SQL_NTS as SQLINTEGER;

const BINARY_QUERY: &str = "select cast(0x0001ff as varbinary(3)) as bin_value";
const GUID_QUERY: &str =
    "select cast('6f9619ff-8b86-d011-b42d-00c04fc964ff' as uniqueidentifier) as guid_value";

fn config() -> SidecarConfig {
    SidecarConfig::new(Path::new(MOCK))
}

fn connect(dbc: SQLHDBC) {
    let mut input = b"DSN=mock;\0".to_vec();
    let mut out = [0u8; 128];
    let (connected, _) = driver_connect(dbc, &mut input, &mut out);
    assert_eq!(
        connected,
        SQL_SUCCESS,
        "connect: {}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

fn execute(stmt: SQLHSTMT, query: &str) {
    let mut text = query.as_bytes().to_vec();
    text.push(0);
    assert_eq!(
        exec_direct(stmt, Some(text.as_mut_slice()), NTS),
        SQL_SUCCESS,
        "exec_direct({query:?}): {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
}

/// Decode a lowercase or uppercase hex string into bytes.
fn hex(text: &str) -> Vec<u8> {
    text.as_bytes()
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap())
        .collect()
}

/// The query field of the last `exec_direct` report entry. The mock writes the
/// query raw, so a multi-line input keeps its newlines.
fn last_exec_direct_query(report: &str) -> Option<String> {
    let index = report.rfind("exec_direct ")?;
    let rest = &report[index + "exec_direct ".len()..];
    let query = rest.splitn(5, ' ').nth(4)?;
    Some(query.strip_suffix('\n').unwrap_or(query).to_owned())
}

/// The query field of the last `prepare` report entry.
fn last_prepare_query(report: &str) -> Option<String> {
    let index = report.rfind("prepare ")?;
    let rest = &report[index + "prepare ".len()..];
    let query = rest.splitn(3, ' ').nth(2)?;
    Some(query.strip_suffix('\n').unwrap_or(query).to_owned())
}

#[test]
fn exec_direct_passes_every_class_through_to_the_mock() {
    let sidecar = config();
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (stmt_return, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(stmt_return, SQL_SUCCESS);

    // Each formerly rejected class reaches the mock as the exact input text.
    for query in [
        "set nocount on",
        "SELECT 1\nGO\nSELECT 2",
        "SELECT name FROM #temp",
        "SELECT 0x0001ff",
        "SELECT CAST('6f9619ff-8b86-d011-b42d-00c04fc964ff' AS uniqueidentifier)",
        "SELECT TOP (5) PERCENT a FROM t",
        "SELECT ISNULL(a, 0) FROM t",
        "SELECT GETDATE()",
    ] {
        execute(stmt, query);
        assert_eq!(
            last_exec_direct_query(&sidecar.reported()).as_deref(),
            Some(query),
            "the mock must receive the exact text for {query:?}"
        );
        assert_eq!(
            get_diag_rec(SQL_HANDLE_STMT, stmt, 1).0,
            SQL_NO_DATA,
            "no rejection diagnostic for {query:?}"
        );
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
    }
}

#[test]
fn exec_direct_w_passes_recognized_t_sql_through() {
    let sidecar = config();
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (stmt_return, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(stmt_return, SQL_SUCCESS);

    for query in [
        "set nocount on",
        "select name from #temp",
        "select 0x0001ff",
        "select top (5) percent a from t",
        "select isnull(a, 0) from t",
        "select getdate()",
    ] {
        let text = wide(query);
        assert_eq!(
            exec_direct_w(stmt, &text, NTS),
            SQL_SUCCESS,
            "exec_direct_w({query:?}): {}",
            diagnostics(SQL_HANDLE_STMT, stmt)
        );
        assert_eq!(
            last_exec_direct_query(&sidecar.reported()).as_deref(),
            Some(query),
            "the mock must receive the exact wide text for {query:?}"
        );
        assert_eq!(
            get_diag_rec(SQL_HANDLE_STMT, stmt, 1).0,
            SQL_NO_DATA,
            "no rejection diagnostic for {query:?}"
        );
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
    }
}

#[test]
fn prepare_passes_recognized_t_sql_through() {
    let sidecar = config();
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (stmt_return, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(stmt_return, SQL_SUCCESS);

    for query in [
        "select isnull(a, 0) from t",
        "select cast(0x0001ff as varbinary(3)) as bin_value",
    ] {
        let mut text = query.as_bytes().to_vec();
        text.push(0);
        assert_eq!(
            prepare(stmt, Some(text.as_mut_slice()), NTS),
            SQL_SUCCESS,
            "prepare({query:?}): {}",
            diagnostics(SQL_HANDLE_STMT, stmt)
        );
        assert_eq!(
            last_prepare_query(&sidecar.reported()).as_deref(),
            Some(query),
            "the mock must receive the exact text for {query:?}"
        );
        assert_eq!(
            get_diag_rec(SQL_HANDLE_STMT, stmt, 1).0,
            SQL_NO_DATA,
            "no rejection diagnostic for {query:?}"
        );
    }

    // The wide prepare forwards the same text as code units.
    let query = "select getdate()";
    let mut text = wide(query);
    // SAFETY: the statement handle is live and the units are readable for the
    // supplied unit count.
    assert_eq!(
        unsafe { SQLPrepareW(stmt, text.as_mut_ptr(), text.len() as SQLINTEGER) },
        SQL_SUCCESS,
        "prepare_w: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(
        last_prepare_query(&sidecar.reported()).as_deref(),
        Some(query)
    );
    assert_eq!(get_diag_rec(SQL_HANDLE_STMT, stmt, 1).0, SQL_NO_DATA);
}

#[test]
fn native_sql_passes_recognized_t_sql_through_host_locally() {
    let sidecar = config();
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let before = sidecar.reported();

    // SQLNativeSql is host-local: it writes the input unchanged (or the §3
    // mapping) and sends nothing to the mock.
    for (input, expected) in [
        ("select name from #temp", "select name from #temp"),
        ("select 0x0001ff", "select 0x0001ff"),
        ("select getdate()", "select getdate()"),
        ("select isnull(a, 0) from t", "select isnull(a, 0) from t"),
        (
            "SELECT TOP 5 a FROM t",
            "SELECT a FROM t FETCH FIRST 5 ROWS ONLY",
        ),
    ] {
        let mut text = input.as_bytes().to_vec();
        text.push(0);
        let mut output = [0xAAu8; 64];
        let mut length: SQLINTEGER = 1234;
        // SAFETY: the connection handle is live, the input is NUL-terminated,
        // the output buffer is writable for its length, and the length pointer
        // is valid.
        let return_code = unsafe {
            SQLNativeSql(
                dbc,
                text.as_mut_ptr(),
                NTS,
                output.as_mut_ptr(),
                output.len() as SQLINTEGER,
                &mut length,
            )
        };
        assert_eq!(return_code, SQL_SUCCESS, "SQLNativeSql({input:?})");
        assert_eq!(
            length,
            expected.len() as SQLINTEGER,
            "SQLNativeSql({input:?})"
        );
        assert_eq!(
            &output[..expected.len()],
            expected.as_bytes(),
            "SQLNativeSql({input:?})"
        );
        assert_eq!(output[expected.len()], 0);
    }

    // The wide form keeps the same text as code units, including an unwrapped
    // `{fn GETDATE()}` escape.
    for (input, expected) in [
        (
            "select top (5) percent a from t",
            "select top (5) percent a from t",
        ),
        ("SELECT {fn GETDATE()}", "SELECT GETDATE()"),
    ] {
        let expected_units = wide(expected);
        let mut text = wide(input);
        let mut output = [0xAAAAu16; 64];
        let mut length: SQLINTEGER = 1234;
        // SAFETY: the connection handle is live, the input is readable for its
        // unit count, the output buffer is writable for its length, and the
        // length pointer is valid.
        let return_code = unsafe {
            SQLNativeSqlW(
                dbc,
                text.as_mut_ptr(),
                text.len() as SQLINTEGER,
                output.as_mut_ptr(),
                output.len() as SQLINTEGER,
                &mut length,
            )
        };
        assert_eq!(return_code, SQL_SUCCESS, "SQLNativeSqlW({input:?})");
        assert_eq!(
            length,
            expected_units.len() as SQLINTEGER,
            "SQLNativeSqlW({input:?})"
        );
        assert_eq!(
            &output[..expected_units.len()],
            expected_units.as_slice(),
            "SQLNativeSqlW({input:?})"
        );
    }

    assert_eq!(
        sidecar.reported(),
        before,
        "SQLNativeSql and SQLNativeSqlW send nothing"
    );
}

#[test]
fn restored_catalog_queries_convert_through_get_data_and_bind_col() {
    let _sidecar = config();
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (stmt_return, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(stmt_return, SQL_SUCCESS);

    // The binary literal shape reads back through SQLGetData.
    execute(stmt, BINARY_QUERY);
    assert_eq!(fetch(stmt), SQL_SUCCESS);
    let (return_code, indicator, bytes) = get_data_bytes(stmt, 1, SQL_C_BINARY, 8);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(indicator, 3);
    assert_eq!(&bytes[..3], &[0x00, 0x01, 0xff]);

    // The `uniqueidentifier` shape converts to SQLGUID's canonical layout.
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);
    execute(stmt, GUID_QUERY);
    assert_eq!(fetch(stmt), SQL_SUCCESS);
    let (return_code, indicator, bytes) = get_data_bytes(stmt, 1, SQL_C_GUID, 0);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(indicator, 16);
    assert_eq!(bytes, hex("ff19966f868b11d0b42d00c04fc964ff"));

    // A bound character buffer sees the uppercase hexadecimal rendering.
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);
    let mut text = [0xAAu8; 64];
    let mut bound_indicator: SQLLEN = 0;
    // SAFETY: the statement is live and the buffer and indicator outlive the
    // binding and the fetch.
    let return_code = unsafe {
        SQLBindCol(
            stmt,
            1,
            SQL_C_CHAR,
            text.as_mut_ptr().cast(),
            text.len() as SQLLEN,
            &mut bound_indicator,
        )
    };
    assert_eq!(return_code, SQL_SUCCESS);
    execute(stmt, BINARY_QUERY);
    assert_eq!(fetch(stmt), SQL_SUCCESS);
    assert_eq!(bound_indicator, 6);
    assert_eq!(&text[..6], b"0001FF");
}

/// The `COUNT_BIG` mapping is driver-defined (ADR 0017 §3): the aggregate
/// rewrites to `CAST(COUNT(...) AS BIGINT)` before the wire, while the
/// analytic (windowed) form passes through byte for byte.
#[test]
fn exec_direct_rewrites_count_big_and_passes_the_window_form_through() {
    let sidecar = config();
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (stmt_return, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(stmt_return, SQL_SUCCESS);

    let input = "select count_big(*) from \"flex_odbc_test\".\"dbo\".\"orders\"";
    let expected = "select CAST(COUNT(*) AS BIGINT) from \"flex_odbc_test\".\"dbo\".\"orders\"";
    execute(stmt, input);
    assert_eq!(
        last_exec_direct_query(&sidecar.reported()).as_deref(),
        Some(expected),
        "COUNT_BIG must reach the mock as CAST(COUNT(...) AS BIGINT)"
    );
    assert_eq!(
        get_diag_rec(SQL_HANDLE_STMT, stmt, 1).0,
        SQL_NO_DATA,
        "no diagnostic for {input:?}"
    );
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);

    // The analytic form is not the aggregate rewrite: `OVER` keeps it as is.
    let window = "select count_big(*) over (partition by a) from t";
    execute(stmt, window);
    assert_eq!(
        last_exec_direct_query(&sidecar.reported()).as_deref(),
        Some(window),
        "the windowed COUNT_BIG must pass through byte for byte"
    );
    assert_eq!(
        get_diag_rec(SQL_HANDLE_STMT, stmt, 1).0,
        SQL_NO_DATA,
        "no diagnostic for {window:?}"
    );
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);
}

/// The first byte in `0x80..=0xFF` that the active ANSI code page rejects, or
/// `None` when the code page defines every byte.
#[cfg(windows)]
fn invalid_cp_acp_byte() -> Option<u8> {
    const CP_ACP: u32 = 0;
    const MB_ERR_INVALID_CHARS: u32 = 0x0000_0008;
    unsafe extern "system" {
        fn MultiByteToWideChar(
            code_page: u32,
            flags: u32,
            multi_byte_str: *const u8,
            cb_multi_byte: i32,
            wide_char_str: *mut u16,
            cch_wide_char: i32,
        ) -> i32;
    }
    for byte in 0x80u8..=0xFF {
        // SAFETY: `byte` is readable for one byte and the output pointer is
        // null with a zero-sized destination, which asks for the required
        // length.
        let needed = unsafe {
            MultiByteToWideChar(
                CP_ACP,
                MB_ERR_INVALID_CHARS,
                &byte,
                1,
                std::ptr::null_mut(),
                0,
            )
        };
        if needed == 0 {
            return Some(byte);
        }
    }
    None
}

#[cfg(not(windows))]
fn invalid_cp_acp_byte() -> Option<u8> {
    None
}

/// A subscript `[` is not a bracketed identifier: `ARRAY[1,2]`, `arr[1]`,
/// `m['k']`, and nested subscripts pass through unchanged, while a real
/// bracketed identifier still rewrites.
#[test]
fn exec_direct_passes_bracket_subscripts_through() {
    let sidecar = config();
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (stmt_return, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(stmt_return, SQL_SUCCESS);

    for (input, expected) in [
        ("SELECT ARRAY[1,2] FROM t", "SELECT ARRAY[1,2] FROM t"),
        ("SELECT arr[1] FROM t", "SELECT arr[1] FROM t"),
        ("SELECT m['k'] FROM t", "SELECT m['k'] FROM t"),
        ("SELECT ARRAY[arr[1]] FROM t", "SELECT ARRAY[arr[1]] FROM t"),
        (
            "SELECT [a], ARRAY[1,2] FROM [t]",
            "SELECT \"a\", ARRAY[1,2] FROM \"t\"",
        ),
    ] {
        execute(stmt, input);
        assert_eq!(
            last_exec_direct_query(&sidecar.reported()).as_deref(),
            Some(expected),
            "the mock must receive the expected text for {input:?}"
        );
        assert_eq!(
            get_diag_rec(SQL_HANDLE_STMT, stmt, 1).0,
            SQL_NO_DATA,
            "no diagnostic for {input:?}"
        );
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
    }
}

/// A top-level `OFFSET`, `FETCH`, `LIMIT`, or second `TOP` disqualifies the
/// `TOP` rewrite, so the statement reaches the mock unchanged.
#[test]
fn exec_direct_passes_top_disqualifiers_through() {
    let sidecar = config();
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (stmt_return, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(stmt_return, SQL_SUCCESS);

    for query in [
        "SELECT TOP 5 a FROM t ORDER BY a OFFSET 10 ROWS FETCH NEXT 5 ROWS ONLY",
        "SELECT TOP 5 a FROM t ORDER BY a OFFSET 10 ROWS",
        "SELECT TOP 5 a FROM t FETCH FIRST 5 ROWS ONLY",
        "SELECT TOP 5 a FROM t LIMIT 10",
        "SELECT TOP 5 a FROM t WHERE top = 1",
    ] {
        execute(stmt, query);
        assert_eq!(
            last_exec_direct_query(&sidecar.reported()).as_deref(),
            Some(query),
            "the mock must receive the unchanged text for {query:?}"
        );
        assert_eq!(
            get_diag_rec(SQL_HANDLE_STMT, stmt, 1).0,
            SQL_NO_DATA,
            "no diagnostic for {query:?}"
        );
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
    }
}

/// Invalid `CP_ACP` statement text is `SQL_ERROR`/`22018` with no request.
#[test]
fn exec_direct_rejects_invalid_cp_acp_with_22018() {
    let Some(invalid) = invalid_cp_acp_byte() else {
        return;
    };
    let sidecar = config();
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (stmt_return, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(stmt_return, SQL_SUCCESS);
    let before = sidecar.reported();

    let mut bytes = b"SELECT ".to_vec();
    bytes.push(invalid);
    bytes.extend_from_slice(b" FROM t");
    let length = bytes.len() as SQLINTEGER;
    assert_eq!(
        exec_direct(stmt, Some(bytes.as_mut_slice()), length),
        SQL_ERROR,
        "invalid CP_ACP must fail"
    );
    let (diag_return, state) = get_diag_rec(SQL_HANDLE_STMT, stmt, 1);
    assert_eq!(
        diag_return, SQL_SUCCESS,
        "diagnostic record for invalid CP_ACP"
    );
    assert_eq!(state.as_deref(), Some("22018"), "invalid CP_ACP SQLSTATE");
    assert_eq!(
        sidecar.reported(),
        before,
        "invalid CP_ACP must send no request"
    );
}

/// Invalid `CP_ACP` statement text is `SQL_ERROR`/`22018` with no request.
#[test]
fn prepare_rejects_invalid_cp_acp_with_22018() {
    let Some(invalid) = invalid_cp_acp_byte() else {
        return;
    };
    let sidecar = config();
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (stmt_return, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(stmt_return, SQL_SUCCESS);
    let before = sidecar.reported();

    let mut bytes = b"SELECT ".to_vec();
    bytes.push(invalid);
    bytes.extend_from_slice(b" FROM t");
    let length = bytes.len() as SQLINTEGER;
    assert_eq!(
        prepare(stmt, Some(bytes.as_mut_slice()), length),
        SQL_ERROR,
        "invalid CP_ACP must fail"
    );
    let (diag_return, state) = get_diag_rec(SQL_HANDLE_STMT, stmt, 1);
    assert_eq!(
        diag_return, SQL_SUCCESS,
        "diagnostic record for invalid CP_ACP"
    );
    assert_eq!(state.as_deref(), Some("22018"), "invalid CP_ACP SQLSTATE");
    assert_eq!(
        sidecar.reported(),
        before,
        "invalid CP_ACP must send no request"
    );
}

/// Invalid `CP_ACP` statement text is `SQL_ERROR`/`22018`; `SQLNativeSql`
/// writes neither output nor length and sends nothing.
#[test]
fn native_sql_rejects_invalid_cp_acp_with_22018() {
    let Some(invalid) = invalid_cp_acp_byte() else {
        return;
    };
    let sidecar = config();
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let before = sidecar.reported();

    let mut bytes = b"SELECT ".to_vec();
    bytes.push(invalid);
    bytes.extend_from_slice(b" FROM t");
    let length = bytes.len() as SQLINTEGER;
    let (return_code, text, reported) =
        native_sql(dbc, Some(bytes.as_mut_slice()), length, 64, false);
    assert_eq!(return_code, SQL_ERROR, "invalid CP_ACP must fail");
    assert_eq!(text, None, "no output on error");
    assert_eq!(reported, 0, "no length written on error");
    let (diag_return, state) = get_diag_rec(SQL_HANDLE_DBC, dbc, 1);
    assert_eq!(
        diag_return, SQL_SUCCESS,
        "diagnostic record for invalid CP_ACP"
    );
    assert_eq!(state.as_deref(), Some("22018"), "invalid CP_ACP SQLSTATE");
    assert_eq!(sidecar.reported(), before, "SQLNativeSql sends nothing");
}

/// A lone surrogate in wide statement text is `SQL_ERROR`/`22018` with no
/// request.
#[test]
fn exec_direct_w_rejects_lone_surrogate_with_22018() {
    let sidecar = config();
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (stmt_return, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(stmt_return, SQL_SUCCESS);
    let before = sidecar.reported();

    let mut units = wide("SELECT ");
    units.push(0xD800);
    units.extend(wide(" FROM t"));
    let length = units.len() as SQLINTEGER;
    assert_eq!(
        exec_direct_w(stmt, &units, length),
        SQL_ERROR,
        "a lone surrogate must fail"
    );
    let (diag_return, state) = get_diag_rec(SQL_HANDLE_STMT, stmt, 1);
    assert_eq!(
        diag_return, SQL_SUCCESS,
        "diagnostic record for lone surrogate"
    );
    assert_eq!(state.as_deref(), Some("22018"), "lone surrogate SQLSTATE");
    assert_eq!(
        sidecar.reported(),
        before,
        "a lone surrogate must send no request"
    );
}

/// A lone surrogate in wide statement text is `SQL_ERROR`/`22018` with no
/// request.
#[test]
fn prepare_w_rejects_lone_surrogate_with_22018() {
    let sidecar = config();
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (stmt_return, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(stmt_return, SQL_SUCCESS);
    let before = sidecar.reported();

    let mut units = wide("SELECT ");
    units.push(0xD800);
    units.extend(wide(" FROM t"));
    let length = units.len() as SQLINTEGER;
    // SAFETY: the statement handle is live and the units are readable for the
    // supplied unit count.
    assert_eq!(
        unsafe { SQLPrepareW(stmt, units.as_mut_ptr(), length) },
        SQL_ERROR,
        "a lone surrogate must fail"
    );
    let (diag_return, state) = get_diag_rec(SQL_HANDLE_STMT, stmt, 1);
    assert_eq!(
        diag_return, SQL_SUCCESS,
        "diagnostic record for lone surrogate"
    );
    assert_eq!(state.as_deref(), Some("22018"), "lone surrogate SQLSTATE");
    assert_eq!(
        sidecar.reported(),
        before,
        "a lone surrogate must send no request"
    );
}

/// `SQLNativeSqlW` stays host-local and preserves a lone surrogate.
#[test]
fn native_sql_w_preserves_lone_surrogate() {
    let sidecar = config();
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let before = sidecar.reported();

    let mut units = wide("SELECT ");
    units.push(0xD800);
    units.extend(wide(" FROM t"));
    let expected = units.clone();
    let mut output = [0xAAAAu16; 64];
    let mut length: SQLINTEGER = 0;
    // SAFETY: the connection handle is live, the input is readable for its
    // unit count, the output buffer is writable for its length, and the length
    // pointer is valid.
    let return_code = unsafe {
        SQLNativeSqlW(
            dbc,
            units.as_mut_ptr(),
            units.len() as SQLINTEGER,
            output.as_mut_ptr(),
            output.len() as SQLINTEGER,
            &mut length,
        )
    };
    assert_eq!(return_code, SQL_SUCCESS, "SQLNativeSqlW lone surrogate");
    assert_eq!(length, expected.len() as SQLINTEGER);
    assert_eq!(&output[..expected.len()], expected.as_slice());
    assert_eq!(sidecar.reported(), before, "SQLNativeSqlW sends nothing");
}

/// `SQLNativeSqlW` returns `SQL_INVALID_HANDLE` for a disconnected-then-freed
/// DBC and a never-issued token on the direct-FFI path, matching the ANSI form
/// and sending no sidecar request (the wide DM path crashes on these handles;
/// the crash is DM-owned).
#[test]
fn native_sql_w_invalid_handle_direct_ffi() {
    let sidecar = config();
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    assert_eq!(
        disconnect(dbc),
        SQL_SUCCESS,
        "disconnect: {}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    assert_eq!(free_handle(SQL_HANDLE_DBC, dbc), SQL_SUCCESS, "free DBC");
    let never_issued = 0xDEAD_BEEF_usize as SQLHDBC;
    let before = sidecar.reported();

    for handle in [dbc, never_issued] {
        let mut text = wide("SELECT 1");
        text.push(0);
        let mut output = [0xAAAAu16; 64];
        let mut length: SQLINTEGER = 1234;
        // SAFETY: the handle is either freed or never issued so the host
        // rejects it before touching the output; the input is valid and
        // NUL-terminated and the output buffer and length pointer are valid.
        let return_code = unsafe {
            SQLNativeSqlW(
                handle,
                text.as_mut_ptr(),
                NTS,
                output.as_mut_ptr(),
                output.len() as SQLINTEGER,
                &mut length,
            )
        };
        assert_eq!(
            return_code, SQL_INVALID_HANDLE,
            "SQLNativeSqlW on {handle:p}"
        );

        // The ANSI form shares the same handle gate and returns the same code.
        let mut input = b"SELECT 1\0".to_vec();
        let mut ansi_output = [0xAAu8; 64];
        let mut ansi_length: SQLINTEGER = 1234;
        // SAFETY: same as above; the host rejects the handle before any write.
        let ansi_code = unsafe {
            SQLNativeSql(
                handle,
                input.as_mut_ptr(),
                NTS,
                ansi_output.as_mut_ptr(),
                ansi_output.len() as SQLINTEGER,
                &mut ansi_length,
            )
        };
        assert_eq!(ansi_code, SQL_INVALID_HANDLE, "SQLNativeSql on {handle:p}");
    }

    assert_eq!(
        sidecar.reported(),
        before,
        "invalid handles must send no sidecar request"
    );
}

/// Valid non-ASCII `CP_ACP` text decodes once and reaches the mock as UTF-8.
#[test]
fn exec_direct_ansi_non_ascii_round_trips() {
    let sidecar = config();
    let env = alloc_env();
    let dbc = alloc_connect(env);
    connect(dbc);
    let (stmt_return, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(stmt_return, SQL_SUCCESS);

    let query = "SELECT café FROM t";
    let mut bytes = flex_odbc::platform::encode_ansi(query);
    let length = bytes.len() as SQLINTEGER;
    assert_eq!(
        exec_direct(stmt, Some(bytes.as_mut_slice()), length),
        SQL_SUCCESS,
        "exec_direct: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    assert_eq!(
        last_exec_direct_query(&sidecar.reported()).as_deref(),
        Some(query),
        "the mock must receive the decoded UTF-8 text"
    );
    assert_eq!(get_diag_rec(SQL_HANDLE_STMT, stmt, 1).0, SQL_NO_DATA);
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);
}
