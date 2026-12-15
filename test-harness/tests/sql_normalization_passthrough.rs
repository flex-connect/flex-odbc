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
        .chunks_exact(2)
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
