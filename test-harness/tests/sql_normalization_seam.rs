// Integration-test helpers run only under `cargo test`; clippy's test
// allowances do not cover helper functions outside `#[test]`, and the DLL
// calls are raw C ABI.
#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::undocumented_unsafe_blocks
)]
#![allow(clippy::too_many_lines)]

//! SDK conformance: the ADR 0022 SQL normalization seam, the `SqlDialect` key,
//! and the dialect-neutral normalizer (ADR 0043).
//!
//! The default mock advertises no `supports_raw_sql` bit (field 17 absent), so
//! the host unescapes ODBC escapes. The `raw-sql` mock mode advertises the bit,
//! so the host forwards raw text while keeping the strict encoding validation.
//! A connection-string or DSN `SqlDialect` override is accepted; every value
//! selects the same dialect-neutral profile.

use std::collections::BTreeMap;
use std::path::Path;

use flex_odbc::setup_engine::registry::{OdbcIni, Scope};
use flex_odbc_test_harness::*;

const MOCK: &str = env!("CARGO_BIN_EXE_flex-odbc-mock-sidecar");
const NTS: SQLINTEGER = SQL_NTS as SQLINTEGER;

const BRACKET_QUERY: &str = "SELECT [col] FROM [t]";
const ESCAPE_QUERY: &str = "SELECT {fn UCASE(name)} FROM t";
const ESCAPE_NORMALIZED: &str = "SELECT UCASE(name) FROM t";

fn config() -> SidecarConfig {
    SidecarConfig::new(Path::new(MOCK))
}

fn connect_noprompt(dbc: SQLHDBC, text: &str) -> SQLRETURN {
    let mut input = text.as_bytes().to_vec();
    input.push(0);
    let mut out = [0u8; 512];
    let (return_code, _) = driver_connect(dbc, &mut input, &mut out);
    return_code
}

fn free_pair(env: SQLHENV, dbc: SQLHDBC) {
    assert_eq!(free_handle(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
    assert_eq!(free_handle(SQL_HANDLE_ENV, env), SQL_SUCCESS);
}

fn supports_raw_sql(env: SQLHENV) -> bool {
    let environment =
        flex_odbc::odbc::handles::get_env(flex_odbc::odbc::handles::EnvId::from(env as usize))
            .expect("environment");
    environment.capabilities().supports_raw_sql
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

fn ansi(text: &str) -> Vec<u8> {
    let mut bytes = text.as_bytes().to_vec();
    bytes.push(0);
    bytes
}

fn last_exec_direct_query(report: &str) -> Option<String> {
    let index = report.rfind("exec_direct ")?;
    let rest = &report[index + "exec_direct ".len()..];
    let query = rest.splitn(5, ' ').nth(4)?;
    Some(query.strip_suffix('\n').unwrap_or(query).to_owned())
}

fn last_prepare_query(report: &str) -> Option<String> {
    let index = report.rfind("prepare ")?;
    let rest = &report[index + "prepare ".len()..];
    let query = rest.splitn(3, ' ').nth(2)?;
    Some(query.strip_suffix('\n').unwrap_or(query).to_owned())
}

fn exec_ansi(stmt: SQLHSTMT, query: &str) {
    let mut text = ansi(query);
    assert_eq!(
        exec_direct(stmt, Some(text.as_mut_slice()), NTS),
        SQL_SUCCESS,
        "exec_direct({query:?}): {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
}

fn exec_wide(stmt: SQLHSTMT, query: &str) {
    let text = wide(query);
    assert_eq!(
        exec_direct_w(stmt, &text, NTS),
        SQL_SUCCESS,
        "exec_direct_w({query:?}): {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
}

fn prepare_ansi(stmt: SQLHSTMT, query: &str) {
    let mut text = ansi(query);
    assert_eq!(
        prepare(stmt, Some(text.as_mut_slice()), NTS),
        SQL_SUCCESS,
        "prepare({query:?}): {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
}

fn prepare_wide(stmt: SQLHSTMT, query: &str) {
    let mut text = wide(query);
    let length = text.len() as SQLINTEGER;
    // SAFETY: the statement handle is live and the units are readable for the
    // supplied unit count.
    assert_eq!(
        unsafe { SQLPrepareW(stmt, text.as_mut_ptr(), length) },
        SQL_SUCCESS,
        "prepare_w({query:?}): {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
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

/// Run `SQLNativeSql` over a NUL-terminated input and decode the output.
fn native_sql_ansi(
    dbc: SQLHDBC,
    query: &str,
    buffer_length: SQLINTEGER,
) -> (SQLRETURN, Option<String>, SQLINTEGER) {
    let mut text = ansi(query);
    native_sql(dbc, Some(text.as_mut_slice()), NTS, buffer_length, false)
}

#[test]
fn dual_path_normalized_default() {
    let sidecar = config();
    let env = alloc_env();
    let dbc = alloc_connect(env);
    assert_eq!(
        connect_noprompt(dbc, "DSN=mock;"),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    let (stmt_return, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(stmt_return, SQL_SUCCESS);

    exec_ansi(stmt, ESCAPE_QUERY);
    assert_eq!(
        last_exec_direct_query(&sidecar.reported()).as_deref(),
        Some(ESCAPE_NORMALIZED)
    );
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);

    exec_wide(stmt, ESCAPE_QUERY);
    assert_eq!(
        last_exec_direct_query(&sidecar.reported()).as_deref(),
        Some(ESCAPE_NORMALIZED)
    );
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);

    prepare_ansi(stmt, ESCAPE_QUERY);
    assert_eq!(
        last_prepare_query(&sidecar.reported()).as_deref(),
        Some(ESCAPE_NORMALIZED)
    );
    prepare_wide(stmt, ESCAPE_QUERY);
    assert_eq!(
        last_prepare_query(&sidecar.reported()).as_deref(),
        Some(ESCAPE_NORMALIZED)
    );

    let before = sidecar.reported();
    let (return_code, text, length) = native_sql_ansi(dbc, ESCAPE_QUERY, 64);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(text.as_deref(), Some(ESCAPE_NORMALIZED));
    assert_eq!(length, ESCAPE_NORMALIZED.len() as SQLINTEGER);
    let mut units = wide(ESCAPE_QUERY);
    let units_length = units.len() as SQLINTEGER;
    let (return_code, text, length) =
        native_sql_w(dbc, Some(units.as_mut_slice()), units_length, 64, false);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(text.as_deref(), Some(ESCAPE_NORMALIZED));
    assert_eq!(
        length,
        ESCAPE_NORMALIZED.encode_utf16().count() as SQLINTEGER
    );
    assert_eq!(sidecar.reported(), before, "SQLNativeSql sends nothing");

    assert_eq!(free_handle(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
    free_pair(env, dbc);
}

#[test]
fn dual_path_raw_opt_out() {
    let sidecar = config();
    sidecar.set_mode("raw-sql");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    assert_eq!(
        connect_noprompt(dbc, "DSN=mock;"),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    let (stmt_return, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(stmt_return, SQL_SUCCESS);

    exec_ansi(stmt, ESCAPE_QUERY);
    assert_eq!(
        last_exec_direct_query(&sidecar.reported()).as_deref(),
        Some(ESCAPE_QUERY)
    );
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);

    exec_wide(stmt, ESCAPE_QUERY);
    assert_eq!(
        last_exec_direct_query(&sidecar.reported()).as_deref(),
        Some(ESCAPE_QUERY)
    );
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);

    prepare_ansi(stmt, ESCAPE_QUERY);
    assert_eq!(
        last_prepare_query(&sidecar.reported()).as_deref(),
        Some(ESCAPE_QUERY)
    );
    prepare_wide(stmt, ESCAPE_QUERY);
    assert_eq!(
        last_prepare_query(&sidecar.reported()).as_deref(),
        Some(ESCAPE_QUERY)
    );

    // ODBC escapes are not rewritten in raw mode.
    for query in [
        "SELECT TOP 5 a FROM t",
        "select count_big(*) from t",
        "SELECT {fn CONVERT(c, SQL_INTEGER)} FROM t",
    ] {
        exec_ansi(stmt, query);
        assert_eq!(
            last_exec_direct_query(&sidecar.reported()).as_deref(),
            Some(query),
            "{query:?} must stay raw"
        );
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
    }

    let before = sidecar.reported();
    let (return_code, text, length) = native_sql_ansi(dbc, ESCAPE_QUERY, 64);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(text.as_deref(), Some(ESCAPE_QUERY));
    assert_eq!(length, ESCAPE_QUERY.len() as SQLINTEGER);
    let mut units = wide(ESCAPE_QUERY);
    let units_length = units.len() as SQLINTEGER;
    let (return_code, text, length) =
        native_sql_w(dbc, Some(units.as_mut_slice()), units_length, 64, false);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(text.as_deref(), Some(ESCAPE_QUERY));
    assert_eq!(length, ESCAPE_QUERY.encode_utf16().count() as SQLINTEGER);
    assert_eq!(sidecar.reported(), before, "SQLNativeSql sends nothing");

    assert_eq!(free_handle(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
    free_pair(env, dbc);
}

#[test]
fn handshake_negative_absent_selects_normalized() {
    let normalized = {
        let sidecar = config();
        let env = alloc_env();
        assert!(!supports_raw_sql(env), "default hello omits field 17");
        let dbc = alloc_connect(env);
        assert_eq!(connect_noprompt(dbc, "DSN=mock;"), SQL_SUCCESS);
        let (stmt_return, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
        assert_eq!(stmt_return, SQL_SUCCESS);
        exec_ansi(stmt, ESCAPE_QUERY);
        let query = last_exec_direct_query(&sidecar.reported());
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        assert_eq!(free_handle(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
        free_pair(env, dbc);
        query
    };
    let raw = {
        let sidecar = config();
        sidecar.set_mode("raw-sql");
        let env = alloc_env();
        assert!(supports_raw_sql(env), "raw-sql hello sets field 17");
        let dbc = alloc_connect(env);
        assert_eq!(connect_noprompt(dbc, "DSN=mock;"), SQL_SUCCESS);
        let (stmt_return, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
        assert_eq!(stmt_return, SQL_SUCCESS);
        exec_ansi(stmt, ESCAPE_QUERY);
        let query = last_exec_direct_query(&sidecar.reported());
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        assert_eq!(free_handle(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
        free_pair(env, dbc);
        query
    };
    assert_eq!(normalized.as_deref(), Some(ESCAPE_NORMALIZED));
    assert_eq!(raw.as_deref(), Some(ESCAPE_QUERY));
}

#[test]
fn raw_mode_still_validates_encoding() {
    let sidecar = config();
    sidecar.set_mode("raw-sql");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    assert_eq!(
        connect_noprompt(dbc, "DSN=mock;"),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    let (stmt_return, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(stmt_return, SQL_SUCCESS);
    let before = sidecar.reported();

    if let Some(invalid) = invalid_cp_acp_byte() {
        let mut bytes = b"SELECT ".to_vec();
        bytes.push(invalid);
        bytes.extend_from_slice(b" FROM t");
        let length = bytes.len() as SQLINTEGER;

        assert_eq!(
            exec_direct(stmt, Some(bytes.as_mut_slice()), length),
            SQL_ERROR,
            "raw SQLExecDirect invalid CP_ACP"
        );
        expect_sqlstate(SQL_HANDLE_STMT, stmt, "22018", "raw exec_direct");
        assert_eq!(
            prepare(stmt, Some(bytes.as_mut_slice()), length),
            SQL_ERROR,
            "raw SQLPrepare invalid CP_ACP"
        );
        expect_sqlstate(SQL_HANDLE_STMT, stmt, "22018", "raw prepare");
        let (return_code, text, reported) =
            native_sql(dbc, Some(bytes.as_mut_slice()), length, 64, false);
        assert_eq!(return_code, SQL_ERROR, "raw SQLNativeSql invalid CP_ACP");
        assert_eq!(text, None);
        assert_eq!(reported, 0);
        expect_sqlstate(SQL_HANDLE_DBC, dbc, "22018", "raw native_sql");
    }

    let mut surrogate = wide("SELECT ");
    surrogate.push(0xD800);
    surrogate.extend(wide(" FROM t"));
    let length = surrogate.len() as SQLINTEGER;
    assert_eq!(
        exec_direct_w(stmt, &surrogate, length),
        SQL_ERROR,
        "raw SQLExecDirectW lone surrogate"
    );
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "22018", "raw exec_direct_w");
    // SAFETY: the statement handle is live and the units are readable for the
    // supplied unit count.
    assert_eq!(
        unsafe { SQLPrepareW(stmt, surrogate.as_mut_ptr(), length) },
        SQL_ERROR,
        "raw SQLPrepareW lone surrogate"
    );
    expect_sqlstate(SQL_HANDLE_STMT, stmt, "22018", "raw prepare_w");

    // SQLNativeSqlW still preserves the lone surrogate in raw mode.
    let mut output = [0xAAAAu16; 64];
    let mut out_length: SQLINTEGER = 0;
    // SAFETY: the connection handle is live, the input is readable for its
    // unit count, the output buffer is writable for its length, and the length
    // pointer is valid.
    let return_code = unsafe {
        SQLNativeSqlW(
            dbc,
            surrogate.as_mut_ptr(),
            length,
            output.as_mut_ptr(),
            output.len() as SQLINTEGER,
            &mut out_length,
        )
    };
    assert_eq!(return_code, SQL_SUCCESS, "raw SQLNativeSqlW lone surrogate");
    assert_eq!(out_length, length);
    assert_eq!(&output[..surrogate.len()], surrogate.as_slice());

    assert_eq!(
        sidecar.reported(),
        before,
        "invalid encoding must send no request"
    );
    assert_eq!(free_handle(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
    free_pair(env, dbc);
}

#[test]
fn native_sql_both_modes() {
    fn run(raw: bool) -> (SQLRETURN, Option<String>, SQLINTEGER) {
        let sidecar = config();
        if raw {
            sidecar.set_mode("raw-sql");
        }
        let env = alloc_env();
        let dbc = alloc_connect(env);
        assert_eq!(connect_noprompt(dbc, "DSN=mock;"), SQL_SUCCESS);
        let before = sidecar.reported();
        let result = native_sql_ansi(dbc, ESCAPE_QUERY, 64);
        assert_eq!(sidecar.reported(), before, "SQLNativeSql sends nothing");
        free_pair(env, dbc);
        result
    }

    let (return_code, text, length) = run(false);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(text.as_deref(), Some(ESCAPE_NORMALIZED));
    assert_eq!(length, ESCAPE_NORMALIZED.len() as SQLINTEGER);

    let (return_code, text, length) = run(true);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(text.as_deref(), Some(ESCAPE_QUERY));
    assert_eq!(length, ESCAPE_QUERY.len() as SQLINTEGER);

    // Truncation, null output, TextLength2Ptr, SQL_NTS, and an explicit prefix
    // behave the same in both modes.
    for raw in [false, true] {
        let sidecar = config();
        if raw {
            sidecar.set_mode("raw-sql");
        }
        let expected = if raw { ESCAPE_QUERY } else { ESCAPE_NORMALIZED };
        let env = alloc_env();
        let dbc = alloc_connect(env);
        assert_eq!(connect_noprompt(dbc, "DSN=mock;"), SQL_SUCCESS);

        let (return_code, text, length) = native_sql_ansi(dbc, ESCAPE_QUERY, 10);
        assert_eq!(return_code, SQL_SUCCESS_WITH_INFO, "truncation raw={raw}");
        assert_eq!(
            text.as_deref(),
            Some(&expected[..9]),
            "truncation raw={raw}"
        );
        assert_eq!(length, expected.len() as SQLINTEGER, "truncation raw={raw}");

        let mut input = ansi(ESCAPE_QUERY);
        let (return_code, text, length) = native_sql(dbc, Some(input.as_mut_slice()), NTS, 0, true);
        assert_eq!(return_code, SQL_SUCCESS, "null output raw={raw}");
        assert_eq!(text, None);
        assert_eq!(length, expected.len() as SQLINTEGER);

        let mut prefix = ansi("SELECT {fn UCASE(name)} FROM t trailing");
        let prefix_length = ESCAPE_QUERY.len() as SQLINTEGER;
        let (return_code, text, length) =
            native_sql(dbc, Some(prefix.as_mut_slice()), prefix_length, 64, false);
        assert_eq!(return_code, SQL_SUCCESS, "explicit prefix raw={raw}");
        assert_eq!(text.as_deref(), Some(expected));
        assert_eq!(length, expected.len() as SQLINTEGER);

        let (return_code, text, length) =
            native_sql_ansi(dbc, ESCAPE_QUERY, expected.len() as SQLINTEGER + 1);
        assert_eq!(return_code, SQL_SUCCESS, "exact buffer raw={raw}");
        assert_eq!(text.as_deref(), Some(expected));
        assert_eq!(length, expected.len() as SQLINTEGER);

        free_pair(env, dbc);
    }
}

#[test]
fn native_sql_w_both_modes() {
    for raw in [false, true] {
        let sidecar = config();
        if raw {
            sidecar.set_mode("raw-sql");
        }
        let expected = if raw { ESCAPE_QUERY } else { ESCAPE_NORMALIZED };
        let expected_units = wide(expected);
        let env = alloc_env();
        let dbc = alloc_connect(env);
        assert_eq!(connect_noprompt(dbc, "DSN=mock;"), SQL_SUCCESS);
        let before = sidecar.reported();

        let mut units = wide(ESCAPE_QUERY);
        let units_length = units.len() as SQLINTEGER;
        let (return_code, text, length) =
            native_sql_w(dbc, Some(units.as_mut_slice()), units_length, 64, false);
        assert_eq!(return_code, SQL_SUCCESS, "raw={raw}");
        assert_eq!(text.as_deref(), Some(expected), "raw={raw}");
        assert_eq!(length, expected_units.len() as SQLINTEGER, "raw={raw}");

        // Truncation is unit-boundary with 01004 and the full unit length.
        let mut units = wide(ESCAPE_QUERY);
        let units_length = units.len() as SQLINTEGER;
        let (return_code, text, length) =
            native_sql_w(dbc, Some(units.as_mut_slice()), units_length, 10, false);
        assert_eq!(return_code, SQL_SUCCESS_WITH_INFO, "truncation raw={raw}");
        assert_eq!(text.as_deref(), Some(&expected[..9]), "raw={raw}");
        assert_eq!(
            length,
            expected_units.len() as SQLINTEGER,
            "truncation raw={raw}"
        );

        // A lone surrogate is preserved in both modes.
        let mut surrogate = wide("SELECT ");
        surrogate.push(0xD800);
        surrogate.extend(wide(" FROM t"));
        let surrogate_units = surrogate.clone();
        let mut output = [0xAAAAu16; 64];
        let mut out_length: SQLINTEGER = 0;
        // SAFETY: the connection handle is live, the input is readable for its
        // unit count, the output buffer is writable for its length, and the
        // length pointer is valid.
        let return_code = unsafe {
            SQLNativeSqlW(
                dbc,
                surrogate.as_mut_ptr(),
                surrogate.len() as SQLINTEGER,
                output.as_mut_ptr(),
                output.len() as SQLINTEGER,
                &mut out_length,
            )
        };
        assert_eq!(return_code, SQL_SUCCESS, "lone surrogate raw={raw}");
        assert_eq!(out_length, surrogate_units.len() as SQLINTEGER);
        assert_eq!(&output[..surrogate_units.len()], surrogate_units.as_slice());

        assert_eq!(sidecar.reported(), before, "SQLNativeSqlW sends nothing");
        free_pair(env, dbc);
    }
}

#[test]
fn sql_dialect_connection_override_postgres() {
    let sidecar = config();
    let env = alloc_env();
    let dbc = alloc_connect(env);
    assert_eq!(
        connect_noprompt(dbc, "DSN=mock;SqlDialect=postgres"),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    let (stmt_return, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(stmt_return, SQL_SUCCESS);

    exec_ansi(stmt, BRACKET_QUERY);
    assert_eq!(
        last_exec_direct_query(&sidecar.reported()).as_deref(),
        Some(BRACKET_QUERY)
    );
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);

    exec_ansi(stmt, ESCAPE_QUERY);
    assert_eq!(
        last_exec_direct_query(&sidecar.reported()).as_deref(),
        Some(ESCAPE_NORMALIZED)
    );
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);

    let before = sidecar.reported();
    let (return_code, text, _) = native_sql_ansi(dbc, BRACKET_QUERY, 64);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(text.as_deref(), Some(BRACKET_QUERY));
    let (return_code, text, _) = native_sql_ansi(dbc, ESCAPE_QUERY, 64);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(text.as_deref(), Some(ESCAPE_NORMALIZED));
    assert_eq!(sidecar.reported(), before);

    prepare_ansi(stmt, "select [?] from t");
    let (return_code, count) = num_params(stmt);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(count, 1);

    assert_eq!(free_handle(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
    free_pair(env, dbc);
}

#[test]
fn sql_dialect_connection_override_ansi() {
    let sidecar = config();
    let env = alloc_env();
    let dbc = alloc_connect(env);
    assert_eq!(
        connect_noprompt(dbc, "DSN=mock;SqlDialect=ansi"),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    let (stmt_return, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(stmt_return, SQL_SUCCESS);

    exec_ansi(stmt, BRACKET_QUERY);
    assert_eq!(
        last_exec_direct_query(&sidecar.reported()).as_deref(),
        Some(BRACKET_QUERY)
    );
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);

    exec_ansi(stmt, "SELECT {fn UCASE(x)} FROM t");
    assert_eq!(
        last_exec_direct_query(&sidecar.reported()).as_deref(),
        Some("SELECT UCASE(x) FROM t")
    );
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);

    let before = sidecar.reported();
    let (return_code, text, _) = native_sql_ansi(dbc, BRACKET_QUERY, 64);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(text.as_deref(), Some(BRACKET_QUERY));
    let (return_code, text, _) = native_sql_ansi(dbc, "SELECT {fn UCASE(x)} FROM t", 64);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(text.as_deref(), Some("SELECT UCASE(x) FROM t"));
    assert_eq!(sidecar.reported(), before);

    prepare_ansi(stmt, "select [?] from t");
    let (return_code, count) = num_params(stmt);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(count, 1);

    assert_eq!(free_handle(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
    free_pair(env, dbc);
}

#[test]
fn sql_dialect_connection_override_tsql() {
    let sidecar = config();
    let env = alloc_env();
    let dbc = alloc_connect(env);
    assert_eq!(
        connect_noprompt(dbc, "DSN=mock;SqlDialect=tsql"),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    let (stmt_return, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(stmt_return, SQL_SUCCESS);

    exec_ansi(stmt, BRACKET_QUERY);
    assert_eq!(
        last_exec_direct_query(&sidecar.reported()).as_deref(),
        Some(BRACKET_QUERY)
    );
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);

    exec_ansi(stmt, ESCAPE_QUERY);
    assert_eq!(
        last_exec_direct_query(&sidecar.reported()).as_deref(),
        Some(ESCAPE_NORMALIZED)
    );
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);

    prepare_ansi(stmt, "select [?] from t");
    let (return_code, count) = num_params(stmt);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(count, 1);

    assert_eq!(free_handle(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
    free_pair(env, dbc);
}

#[test]
fn sql_dialect_unknown_override_is_im001_no_request() {
    let sidecar = config();
    let env = alloc_env();
    let dbc = alloc_connect(env);
    assert_eq!(
        connect_noprompt(dbc, "DSN=mock;SqlDialect=oracle"),
        SQL_ERROR
    );
    expect_sqlstate(SQL_HANDLE_DBC, dbc, "IM001", "unknown SqlDialect");
    let report = sidecar.reported();
    assert!(
        !report.lines().any(|line| line == "request connect"),
        "no connect may be sent: {report}"
    );
    free_pair(env, dbc);
}

#[test]
fn sql_dialect_driver_key_validation() {
    // Unknown driver-key value: ENV alloc succeeds host-only, connect is IM001
    // with no request.
    {
        let sidecar = config();
        sidecar.set_driver_value("SqlDialect", "oracle");
        let env = alloc_env();
        let dbc = alloc_connect(env);
        assert_eq!(connect_noprompt(dbc, "DSN=mock;"), SQL_ERROR);
        expect_sqlstate(SQL_HANDLE_DBC, dbc, "IM001", "driver key oracle");
        let report = sidecar.reported();
        assert!(
            !report.lines().any(|line| line == "request connect"),
            "no connect may be sent: {report}"
        );
        free_pair(env, dbc);
    }

    // `postgres` driver key: accepted, and the dialect-neutral profile produces
    // the same output as the default key.
    {
        let sidecar = config();
        sidecar.set_driver_value("SqlDialect", "postgres");
        let env = alloc_env();
        let dbc = alloc_connect(env);
        assert_eq!(
            connect_noprompt(dbc, "DSN=mock;"),
            SQL_SUCCESS,
            "{}",
            diagnostics(SQL_HANDLE_DBC, dbc)
        );
        let (stmt_return, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
        assert_eq!(stmt_return, SQL_SUCCESS);
        exec_ansi(stmt, BRACKET_QUERY);
        assert_eq!(
            last_exec_direct_query(&sidecar.reported()).as_deref(),
            Some(BRACKET_QUERY)
        );
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        exec_ansi(stmt, ESCAPE_QUERY);
        assert_eq!(
            last_exec_direct_query(&sidecar.reported()).as_deref(),
            Some(ESCAPE_NORMALIZED)
        );
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        assert_eq!(free_handle(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
        free_pair(env, dbc);
    }

    // Absent driver key: the default profile produces the same output.
    {
        let sidecar = config();
        let env = alloc_env();
        let dbc = alloc_connect(env);
        assert_eq!(connect_noprompt(dbc, "DSN=mock;"), SQL_SUCCESS);
        let (stmt_return, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
        assert_eq!(stmt_return, SQL_SUCCESS);
        exec_ansi(stmt, ESCAPE_QUERY);
        assert_eq!(
            last_exec_direct_query(&sidecar.reported()).as_deref(),
            Some(ESCAPE_NORMALIZED)
        );
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        assert_eq!(free_handle(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
        free_pair(env, dbc);
    }
}

#[test]
fn sql_dialect_dsn_override() {
    let sidecar = config();
    let mut values = BTreeMap::new();
    values.insert("SqlDialect".to_owned(), "postgres".to_owned());
    OdbcIni::from_env()
        .write_dsn(Scope::User, "seam", "flex-odbc", &values)
        .expect("seed the seam DSN");

    let env = alloc_env();
    let dbc = alloc_connect(env);
    assert_eq!(
        connect_noprompt(dbc, "DSN=seam;"),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    let (stmt_return, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(stmt_return, SQL_SUCCESS);
    exec_ansi(stmt, ESCAPE_QUERY);
    assert_eq!(
        last_exec_direct_query(&sidecar.reported()).as_deref(),
        Some(ESCAPE_NORMALIZED),
        "the DSN postgres override is accepted"
    );
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);
    assert_eq!(free_handle(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);

    // An explicit SqlDialect overrides the DSN value.
    let dbc2 = alloc_connect(env);
    assert_eq!(
        connect_noprompt(dbc2, "DSN=seam;SqlDialect=tsql"),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc2)
    );
    let (stmt_return, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc2);
    assert_eq!(stmt_return, SQL_SUCCESS);
    exec_ansi(stmt, ESCAPE_QUERY);
    assert_eq!(
        last_exec_direct_query(&sidecar.reported()).as_deref(),
        Some(ESCAPE_NORMALIZED),
        "the explicit tsql override produces the same output"
    );
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);
    assert_eq!(free_handle(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
    assert_eq!(free_handle(SQL_HANDLE_DBC, dbc2), SQL_SUCCESS);

    free_pair(env, dbc);
}

#[test]
fn sql_num_params_matches_profile() {
    for dsn in ["DSN=mock;", "DSN=mock;SqlDialect=postgres"] {
        let _sidecar = config();
        let env = alloc_env();
        let dbc = alloc_connect(env);
        assert_eq!(connect_noprompt(dbc, dsn), SQL_SUCCESS, "{dsn}");
        let (stmt_return, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
        assert_eq!(stmt_return, SQL_SUCCESS);

        prepare_ansi(stmt, "select [?] from t");
        assert_eq!(num_params(stmt), (SQL_SUCCESS, 1), "{dsn}");
        prepare_ansi(stmt, "select ARRAY[?] from t");
        assert_eq!(num_params(stmt), (SQL_SUCCESS, 1), "{dsn}");
        for query in [
            "select '?'",
            "select \"?\"",
            "select 1 /* ? */",
            "-- ?\nselect 1",
        ] {
            prepare_ansi(stmt, query);
            assert_eq!(num_params(stmt), (SQL_SUCCESS, 0), "{dsn}: {query:?}");
        }
        assert_eq!(free_handle(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
        free_pair(env, dbc);
    }
}

#[test]
fn ansi_profile_exec_direct_prepare_wire_text() {
    let sidecar = config();
    let env = alloc_env();
    let dbc = alloc_connect(env);
    assert_eq!(
        connect_noprompt(dbc, "DSN=mock;SqlDialect=ansi"),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    let (stmt_return, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(stmt_return, SQL_SUCCESS);
    let cases = [
        (
            "SELECT {fn UCASE(name)} FROM t",
            "SELECT UCASE(name) FROM t",
        ),
        (
            "SELECT {d '2020-01-31'} FROM t",
            "SELECT DATE '2020-01-31' FROM t",
        ),
        ("SELECT [col] FROM [t]", "SELECT [col] FROM [t]"),
        ("SELECT TOP 5 a FROM t", "SELECT TOP 5 a FROM t"),
        ("SELECT COUNT_BIG(*) FROM t", "SELECT COUNT_BIG(*) FROM t"),
        // The old longvarchar_200kb capture's SQL Server spellings are not
        // ANSI; the dialect-neutral profile only unwraps the ODBC escape and
        // leaves the SQL Server types unchanged so the sidecar owns the
        // rejection (the portable longvarchar_20kb case uses a fixture table
        // instead).
        (
            "select cast({fn REPEAT(cast('a' as varchar(max)), 200000)} as text) as long_text",
            "select cast(REPEAT(cast('a' as varchar(max)), 200000) as text) as long_text",
        ),
    ];
    for (input, expected) in cases {
        exec_ansi(stmt, input);
        assert_eq!(
            last_exec_direct_query(&sidecar.reported()).as_deref(),
            Some(expected),
            "ansi exec {input:?}"
        );
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        exec_wide(stmt, input);
        assert_eq!(
            last_exec_direct_query(&sidecar.reported()).as_deref(),
            Some(expected),
            "wide exec {input:?}"
        );
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        prepare_ansi(stmt, input);
        assert_eq!(
            last_prepare_query(&sidecar.reported()).as_deref(),
            Some(expected),
            "ansi prepare {input:?}"
        );
        prepare_wide(stmt, input);
        assert_eq!(
            last_prepare_query(&sidecar.reported()).as_deref(),
            Some(expected),
            "wide prepare {input:?}"
        );
    }
    assert_eq!(free_handle(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
    free_pair(env, dbc);

    // Raw mode forwards the ANSI-profile input unchanged.
    let sidecar = config();
    sidecar.set_mode("raw-sql");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    assert_eq!(
        connect_noprompt(dbc, "DSN=mock;SqlDialect=ansi"),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    let (stmt_return, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(stmt_return, SQL_SUCCESS);
    for input in [
        "SELECT {fn UCASE(name)} FROM t",
        "SELECT {d '2020-01-31'} FROM t",
        "SELECT [col] FROM [t]",
        "SELECT TOP 5 a FROM t",
        "SELECT COUNT_BIG(*) FROM t",
        "select cast({fn REPEAT(cast('a' as varchar(max)), 200000)} as text) as long_text",
    ] {
        exec_ansi(stmt, input);
        assert_eq!(
            last_exec_direct_query(&sidecar.reported()).as_deref(),
            Some(input),
            "raw exec {input:?}"
        );
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        exec_wide(stmt, input);
        assert_eq!(
            last_exec_direct_query(&sidecar.reported()).as_deref(),
            Some(input),
            "raw wide exec {input:?}"
        );
        assert_eq!(close_cursor(stmt), SQL_SUCCESS);
        prepare_ansi(stmt, input);
        assert_eq!(
            last_prepare_query(&sidecar.reported()).as_deref(),
            Some(input),
            "raw prepare {input:?}"
        );
        prepare_wide(stmt, input);
        assert_eq!(
            last_prepare_query(&sidecar.reported()).as_deref(),
            Some(input),
            "raw wide prepare {input:?}"
        );
    }
    assert_eq!(free_handle(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
    free_pair(env, dbc);
}

#[test]
fn sql_native_sql_ansi_profile() {
    let sidecar = config();
    let env = alloc_env();
    let dbc = alloc_connect(env);
    assert_eq!(
        connect_noprompt(dbc, "DSN=mock;SqlDialect=ansi"),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    let before = sidecar.reported();
    let mapped = "SELECT UCASE(name) FROM t";
    let (return_code, text, length) = native_sql_ansi(dbc, "SELECT {fn UCASE(name)} FROM t", 64);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(text.as_deref(), Some(mapped));
    assert_eq!(length, mapped.len() as SQLINTEGER);
    for input in [
        "SELECT [col] FROM [t]",
        "SELECT TOP 5 a FROM t",
        "SELECT COUNT_BIG(*) FROM t",
    ] {
        let (return_code, text, _) = native_sql_ansi(dbc, input, 256);
        assert_eq!(return_code, SQL_SUCCESS, "{input:?}");
        assert_eq!(text.as_deref(), Some(input), "{input:?}");
    }
    let unwrapped = "select cast(REPEAT(cast('a' as varchar(max)), 200000) as text) as long_text";
    let (return_code, text, _) = native_sql_ansi(
        dbc,
        "select cast({fn REPEAT(cast('a' as varchar(max)), 200000)} as text) as long_text",
        256,
    );
    assert_eq!(return_code, SQL_SUCCESS, "REPEAT escape");
    assert_eq!(text.as_deref(), Some(unwrapped), "REPEAT escape");
    assert_eq!(sidecar.reported(), before, "SQLNativeSql sends nothing");

    let (return_code, text, length) = native_sql_ansi(dbc, "SELECT {fn UCASE(name)} FROM t", 10);
    assert_eq!(return_code, SQL_SUCCESS_WITH_INFO);
    assert_eq!(text.as_deref(), Some(&mapped[..9]));
    assert_eq!(length, mapped.len() as SQLINTEGER);
    expect_sqlstate(SQL_HANDLE_DBC, dbc, "01004", "ansi native_sql truncation");

    let mut input = ansi("SELECT {fn UCASE(name)} FROM t");
    let (return_code, text, length) = native_sql(dbc, Some(input.as_mut_slice()), NTS, 0, true);
    assert_eq!(return_code, SQL_SUCCESS, "null output");
    assert_eq!(text, None);
    assert_eq!(length, mapped.len() as SQLINTEGER);

    let (return_code, text, _) = native_sql(dbc, None, NTS, 64, false);
    assert_eq!(return_code, SQL_ERROR, "null input");
    assert_eq!(text, None);
    expect_sqlstate(SQL_HANDLE_DBC, dbc, "HY009", "ansi native_sql null input");

    if let Some(invalid) = invalid_cp_acp_byte() {
        let mut bytes = b"SELECT ".to_vec();
        bytes.push(invalid);
        bytes.extend_from_slice(b" FROM t");
        let length = bytes.len() as SQLINTEGER;
        let (return_code, text, reported) =
            native_sql(dbc, Some(bytes.as_mut_slice()), length, 64, false);
        assert_eq!(return_code, SQL_ERROR, "invalid CP_ACP");
        assert_eq!(text, None);
        assert_eq!(reported, 0);
        expect_sqlstate(
            SQL_HANDLE_DBC,
            dbc,
            "22018",
            "ansi native_sql invalid CP_ACP",
        );
    }
    free_pair(env, dbc);

    // Raw mode returns the input unchanged under the same ANSI profile.
    let sidecar = config();
    sidecar.set_mode("raw-sql");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    assert_eq!(
        connect_noprompt(dbc, "DSN=mock;SqlDialect=ansi"),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    let input = "SELECT {fn UCASE(name)} FROM t";
    let (return_code, text, length) = native_sql_ansi(dbc, input, 64);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(text.as_deref(), Some(input));
    assert_eq!(length, input.len() as SQLINTEGER);
    free_pair(env, dbc);
}

#[test]
fn sql_native_sql_w_ansi_profile() {
    let sidecar = config();
    let env = alloc_env();
    let dbc = alloc_connect(env);
    assert_eq!(
        connect_noprompt(dbc, "DSN=mock;SqlDialect=ansi"),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    let before = sidecar.reported();
    let input = "SELECT {fn UCASE(name)} FROM t";
    let mapped = "SELECT UCASE(name) FROM t";
    let mut units = wide(input);
    let length = units.len() as SQLINTEGER;
    let (return_code, text, reported) =
        native_sql_w(dbc, Some(units.as_mut_slice()), length, 64, false);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(text.as_deref(), Some(mapped));
    assert_eq!(reported, mapped.encode_utf16().count() as SQLINTEGER);

    let mut units = wide(input);
    let (return_code, text, reported) =
        native_sql_w(dbc, Some(units.as_mut_slice()), length, 10, false);
    assert_eq!(return_code, SQL_SUCCESS_WITH_INFO);
    assert_eq!(text.as_deref(), Some(&mapped[..9]));
    assert_eq!(reported, mapped.encode_utf16().count() as SQLINTEGER);
    expect_sqlstate(SQL_HANDLE_DBC, dbc, "01004", "ansi native_sql_w truncation");

    let mut input_units = wide("SELECT {fn UCASE(");
    input_units.push(0xD800);
    input_units.extend(wide("a)} FROM t"));
    let mut expected = wide("SELECT UCASE(");
    expected.push(0xD800);
    expected.extend(wide("a) FROM t"));
    let mut output = [0xAAAAu16; 64];
    let mut out_length: SQLINTEGER = 0;
    // SAFETY: the connection handle is live, the input is readable for its
    // unit count, the output buffer is writable for its length, and the length
    // pointer is valid.
    let return_code = unsafe {
        SQLNativeSqlW(
            dbc,
            input_units.as_mut_ptr(),
            input_units.len() as SQLINTEGER,
            output.as_mut_ptr(),
            output.len() as SQLINTEGER,
            &mut out_length,
        )
    };
    assert_eq!(return_code, SQL_SUCCESS, "lone surrogate");
    assert_eq!(out_length, expected.len() as SQLINTEGER);
    assert_eq!(&output[..expected.len()], expected.as_slice());
    assert_eq!(sidecar.reported(), before, "SQLNativeSqlW sends nothing");
    free_pair(env, dbc);
}

#[test]
fn sql_num_params_ansi_profile() {
    let _sidecar = config();
    let env = alloc_env();
    let dbc = alloc_connect(env);
    assert_eq!(
        connect_noprompt(dbc, "DSN=mock;SqlDialect=ansi"),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    let (stmt_return, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(stmt_return, SQL_SUCCESS);
    for (query, expected) in [
        ("select [?] from t", 1),
        ("select ARRAY[?] from t", 1),
        ("select [a]]?]", 1),
        ("select [abc ?", 1),
        ("select {fn UCASE(?)} from t", 1),
        ("select {fn CONVERT(?, SQL_INTEGER)} from t", 1),
        ("select {call myproc(?)}", 1),
        ("select {? = call myproc(?)}", 2),
        ("select '?'", 0),
        ("select \"?\"", 0),
        ("select 1 -- ?\n", 0),
        ("select 1 /* ? /* nested ? */ */", 0),
        ("select 'unterminated ?", 0),
    ] {
        prepare_ansi(stmt, query);
        assert_eq!(num_params(stmt), (SQL_SUCCESS, expected), "{query:?}");
    }
    assert_eq!(free_handle(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
    free_pair(env, dbc);
}

#[test]
fn ansi_profile_strict_decode_both_modes() {
    let Some(invalid) = invalid_cp_acp_byte() else {
        return;
    };
    for raw in [false, true] {
        let sidecar = config();
        if raw {
            sidecar.set_mode("raw-sql");
        }
        let env = alloc_env();
        let dbc = alloc_connect(env);
        assert_eq!(
            connect_noprompt(dbc, "DSN=mock;SqlDialect=ansi"),
            SQL_SUCCESS,
            "raw={raw}: {}",
            diagnostics(SQL_HANDLE_DBC, dbc)
        );
        let (stmt_return, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
        assert_eq!(stmt_return, SQL_SUCCESS);
        let mut bytes = b"SELECT ".to_vec();
        bytes.push(invalid);
        bytes.extend_from_slice(b" FROM t");
        let length = bytes.len() as SQLINTEGER;
        let before = sidecar.reported();

        assert_eq!(
            exec_direct(stmt, Some(bytes.as_mut_slice()), length),
            SQL_ERROR,
            "raw={raw} exec_direct invalid CP_ACP"
        );
        expect_sqlstate(SQL_HANDLE_STMT, stmt, "22018", "ansi exec_direct");
        assert_eq!(
            prepare(stmt, Some(bytes.as_mut_slice()), length),
            SQL_ERROR,
            "raw={raw} prepare invalid CP_ACP"
        );
        expect_sqlstate(SQL_HANDLE_STMT, stmt, "22018", "ansi prepare");
        let (return_code, text, reported) =
            native_sql(dbc, Some(bytes.as_mut_slice()), length, 64, false);
        assert_eq!(
            return_code, SQL_ERROR,
            "raw={raw} native_sql invalid CP_ACP"
        );
        assert_eq!(text, None);
        assert_eq!(reported, 0);
        expect_sqlstate(SQL_HANDLE_DBC, dbc, "22018", "ansi native_sql");
        assert_eq!(
            sidecar.reported(),
            before,
            "raw={raw}: invalid CP_ACP sends no request"
        );
        assert_eq!(free_handle(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
        free_pair(env, dbc);
    }
}

#[test]
fn sql_dialect_driver_key_ansi() {
    let sidecar = config();
    sidecar.set_driver_value("SqlDialect", "ansi");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    assert_eq!(
        connect_noprompt(dbc, "DSN=mock;"),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    let (stmt_return, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(stmt_return, SQL_SUCCESS);
    exec_ansi(stmt, "SELECT {fn UCASE(name)} FROM t");
    assert_eq!(
        last_exec_direct_query(&sidecar.reported()).as_deref(),
        Some("SELECT UCASE(name) FROM t")
    );
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);
    let (return_code, text, _) = native_sql_ansi(dbc, "SELECT {fn LCASE(name)} FROM t", 64);
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(text.as_deref(), Some("SELECT LCASE(name) FROM t"));
    assert_eq!(free_handle(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
    free_pair(env, dbc);
}

#[test]
fn sql_dialect_dsn_override_ansi() {
    let sidecar = config();
    let mut values = BTreeMap::new();
    values.insert("SqlDialect".to_owned(), "ansi".to_owned());
    OdbcIni::from_env()
        .write_dsn(Scope::User, "seam-ansi", "flex-odbc", &values)
        .expect("seed the ANSI DSN");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    assert_eq!(
        connect_noprompt(dbc, "DSN=seam-ansi;"),
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    let (stmt_return, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    assert_eq!(stmt_return, SQL_SUCCESS);
    exec_ansi(stmt, "SELECT {fn UCASE(name)} FROM t");
    assert_eq!(
        last_exec_direct_query(&sidecar.reported()).as_deref(),
        Some("SELECT UCASE(name) FROM t")
    );
    assert_eq!(close_cursor(stmt), SQL_SUCCESS);
    assert_eq!(free_handle(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
    free_pair(env, dbc);
}
