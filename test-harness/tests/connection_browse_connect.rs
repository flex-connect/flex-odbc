// Integration-test helpers run only under `cargo test`; clippy's test
// allowances do not cover helper functions outside `#[test]`, and the DLL
// calls are raw C ABI.
#![allow(clippy::expect_used, clippy::panic, clippy::undocumented_unsafe_blocks)]
#![allow(clippy::not_unsafe_ptr_arg_deref, clippy::too_many_lines)]

//! SDK conformance: `SQLBrowseConnect` / `SQLBrowseConnectW` against the mock
//! sidecar. One test per expectation in
//! `docs/test-specs/phase-6/sql-browse-connect.md`.

use std::collections::BTreeMap;
use std::path::Path;
use std::time::{Duration, Instant};

use flex_odbc::setup_engine::registry::{OdbcIni, Scope};
use flex_odbc_test_harness::*;
use flex_odbc_test_support::DriverConfigFixture;

const LEVEL_ONE: &str = "SERVER:Server={db1,db2};UID:User=?;PWD:Password=?";
const LEVEL_TWO: &str = "*DATABASE:Database={app,test}";
const COMPLETED: &str = "SERVER=db1;UID=alice;PWD=secret;DATABASE=app;";
const COMPLETED_NO_PWD: &str = "SERVER=db1;UID=alice;DATABASE=app;";

fn mock() -> &'static Path {
    Path::new(env!("CARGO_BIN_EXE_flex-odbc-mock-sidecar"))
}

fn fixture() -> SidecarConfig {
    SidecarConfig::new(mock())
}

fn report_count(sidecar: &SidecarConfig, line: &str) -> usize {
    sidecar
        .reported()
        .lines()
        .filter(|entry| *entry == line)
        .count()
}

fn request_count(sidecar: &SidecarConfig, name: &str) -> usize {
    report_count(sidecar, &format!("request {name}"))
}

fn browse_ansi_raw(
    dbc: SQLHDBC,
    input: *mut SQLCHAR,
    input_length: SQLSMALLINT,
    output: *mut SQLCHAR,
    buffer_length: SQLSMALLINT,
    output_length: *mut SQLSMALLINT,
) -> SQLRETURN {
    // SAFETY: the caller supplies valid pointers for the lengths passed.
    unsafe {
        SQLBrowseConnect(
            dbc,
            input,
            input_length,
            output,
            buffer_length,
            output_length,
        )
    }
}

fn browse_wide_raw(
    dbc: SQLHDBC,
    input: *mut SQLWCHAR,
    input_length: SQLSMALLINT,
    output: *mut SQLWCHAR,
    buffer_length: SQLSMALLINT,
    output_length: *mut SQLSMALLINT,
) -> SQLRETURN {
    // SAFETY: the caller supplies valid pointers for the lengths passed.
    unsafe {
        SQLBrowseConnectW(
            dbc,
            input,
            input_length,
            output,
            buffer_length,
            output_length,
        )
    }
}

fn browse_ansi_nts(dbc: SQLHDBC, input: &str, out: &mut [u8]) -> (SQLRETURN, SQLSMALLINT) {
    let mut text = input.as_bytes().to_vec();
    text.push(0);
    let mut length: SQLSMALLINT = -1;
    let return_code = browse_ansi_raw(
        dbc,
        text.as_mut_ptr(),
        SQL_NTS_LEN,
        out.as_mut_ptr(),
        out.len() as SQLSMALLINT,
        &mut length,
    );
    (return_code, length)
}

fn browse_wide_nts(dbc: SQLHDBC, input: &str, out: &mut [SQLWCHAR]) -> (SQLRETURN, SQLSMALLINT) {
    let mut text: Vec<SQLWCHAR> = input.encode_utf16().chain(Some(0)).collect();
    let mut length: SQLSMALLINT = -1;
    let return_code = browse_wide_raw(
        dbc,
        text.as_mut_ptr(),
        SQL_NTS_LEN,
        out.as_mut_ptr(),
        out.len() as SQLSMALLINT,
        &mut length,
    );
    (return_code, length)
}

fn assert_ansi_output(out: &[u8], expected: &str) {
    let bytes = expected.as_bytes();
    assert_eq!(&out[..bytes.len()], bytes);
    assert_eq!(out[bytes.len()], 0);
}

fn assert_wide_output(out: &[SQLWCHAR], expected: &str) {
    let units: Vec<SQLWCHAR> = expected.encode_utf16().collect();
    assert_eq!(&out[..units.len()], units.as_slice());
    assert_eq!(out[units.len()], 0);
}

fn wide_text(out: &[SQLWCHAR]) -> String {
    let end = out.iter().position(|unit| *unit == 0).unwrap_or(out.len());
    String::from_utf16_lossy(&out[..end])
}

fn free_pair(env: SQLHENV, dbc: SQLHDBC) {
    assert_eq!(free_handle(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
    assert_eq!(free_handle(SQL_HANDLE_ENV, env), SQL_SUCCESS);
}

fn seed(ini: &OdbcIni, name: &str, pairs: &[(&str, &str)]) {
    let values: BTreeMap<String, String> = pairs
        .iter()
        .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
        .collect();
    ini.write_dsn(Scope::User, name, "flex-odbc", &values)
        .expect("seed the DSN");
}

fn advance_ansi_to_completion(dbc: SQLHDBC, final_out: &mut [u8]) -> (SQLRETURN, SQLSMALLINT) {
    let mut out = [0u8; 128];
    let (return_code, length) = browse_ansi_nts(dbc, "DSN=mock;", &mut out);
    assert_eq!(return_code, SQL_NEED_DATA);
    assert_ansi_output(&out, LEVEL_ONE);
    assert_eq!(length, LEVEL_ONE.len() as SQLSMALLINT);

    let (return_code, length) = browse_ansi_nts(dbc, "SERVER=db1;", &mut out);
    assert_eq!(return_code, SQL_NEED_DATA);
    assert_ansi_output(&out, LEVEL_TWO);
    assert_eq!(length, LEVEL_TWO.len() as SQLSMALLINT);

    browse_ansi_nts(
        dbc,
        "SERVER=db1;UID=alice;PWD=secret;DATABASE=app;",
        final_out,
    )
}

#[test]
fn browse_connect_completes_multi_level_sequence() {
    let sidecar = fixture();
    let env = alloc_env();
    let dbc = alloc_connect(env);
    let mut final_out = [0u8; 128];

    let (return_code, length) = advance_ansi_to_completion(dbc, &mut final_out);

    assert_eq!(
        return_code,
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    assert_ansi_output(&final_out, COMPLETED);
    assert_eq!(length, COMPLETED.len() as SQLSMALLINT);
    assert_eq!(get_diag_rec(SQL_HANDLE_DBC, dbc, 1).0, SQL_NO_DATA);
    assert_eq!(request_count(&sidecar, "alloc_connect"), 1);
    assert_eq!(request_count(&sidecar, "browse_connect"), 3);
    assert_eq!(disconnect(dbc), SQL_SUCCESS);
    free_pair(env, dbc);
}

#[test]
fn browse_connect_sequence_uses_same_connection_id() {
    let sidecar = fixture();
    let env = alloc_env();
    let dbc = alloc_connect(env);
    let mut final_out = [0u8; 128];

    let (return_code, _) = advance_ansi_to_completion(dbc, &mut final_out);

    // The mock keys its level state by connection id: reaching the completed
    // string proves every request reused the same binding.
    assert_eq!(return_code, SQL_SUCCESS);
    assert_ansi_output(&final_out, COMPLETED);
    assert_eq!(request_count(&sidecar, "alloc_connect"), 1);
    assert_eq!(request_count(&sidecar, "browse_connect"), 3);
    assert_eq!(disconnect(dbc), SQL_SUCCESS);
    free_pair(env, dbc);
}

#[test]
fn browse_connect_recoverable_attribute_error_returns_need_data() {
    let sidecar = fixture();
    let env = alloc_env();
    let dbc = alloc_connect(env);
    let mut out = [0u8; 128];

    let (return_code, length) = browse_ansi_nts(dbc, "DSN=mock;", &mut out);
    assert_eq!(return_code, SQL_NEED_DATA);
    assert_ansi_output(&out, LEVEL_ONE);
    assert_eq!(length, LEVEL_ONE.len() as SQLSMALLINT);

    // Step 1 without SERVER: unchanged level-1 result plus 01S00.
    let (return_code, length) = browse_ansi_nts(dbc, "UID=alice;", &mut out);
    assert_eq!(return_code, SQL_NEED_DATA);
    assert_ansi_output(&out, LEVEL_ONE);
    assert_eq!(length, LEVEL_ONE.len() as SQLSMALLINT);
    expect_sqlstate(
        SQL_HANDLE_DBC,
        dbc,
        "01S00",
        "recoverable browse attribute error",
    );

    // Resubmitting with SERVER continues.
    let (return_code, length) = browse_ansi_nts(dbc, "SERVER=db1;UID=alice;", &mut out);
    assert_eq!(return_code, SQL_NEED_DATA);
    assert_ansi_output(&out, LEVEL_TWO);
    assert_eq!(length, LEVEL_TWO.len() as SQLSMALLINT);

    let (return_code, length) =
        browse_ansi_nts(dbc, "SERVER=db1;UID=alice;DATABASE=app;", &mut out);
    assert_eq!(
        return_code,
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    assert_ansi_output(&out, COMPLETED_NO_PWD);
    assert_eq!(length, COMPLETED_NO_PWD.len() as SQLSMALLINT);
    assert_eq!(request_count(&sidecar, "alloc_connect"), 1);
    assert_eq!(request_count(&sidecar, "browse_connect"), 4);
    assert_eq!(disconnect(dbc), SQL_SUCCESS);
    free_pair(env, dbc);
}

#[test]
fn browse_connect_completion_warning_returns_success_with_info() {
    let sidecar = fixture();
    sidecar.set_env("MOCK_SIDECAR_BROWSE_WARN", "1");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    let mut final_out = [0u8; 128];

    let (return_code, length) = advance_ansi_to_completion(dbc, &mut final_out);

    assert_eq!(return_code, SQL_SUCCESS_WITH_INFO);
    assert_ansi_output(&final_out, COMPLETED);
    assert_eq!(length, COMPLETED.len() as SQLSMALLINT);
    expect_sqlstate(SQL_HANDLE_DBC, dbc, "01000", "browse completion warning");
    assert!(
        diagnostics(SQL_HANDLE_DBC, dbc).contains("mock browse warning"),
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    assert_eq!(disconnect(dbc), SQL_SUCCESS);
    free_pair(env, dbc);
}

#[test]
fn browse_connect_w_mirrors_ansi() {
    let _sidecar = fixture();
    let env = alloc_env();
    let dbc = alloc_connect(env);
    let mut out = [0u16; 128];

    let (return_code, length) = browse_wide_nts(dbc, "DSN=mock;", &mut out);
    assert_eq!(return_code, SQL_NEED_DATA);
    assert_wide_output(&out, LEVEL_ONE);
    assert_eq!(length, LEVEL_ONE.encode_utf16().count() as SQLSMALLINT);

    let (return_code, length) = browse_wide_nts(dbc, "SERVER=db1;", &mut out);
    assert_eq!(return_code, SQL_NEED_DATA);
    assert_wide_output(&out, LEVEL_TWO);
    assert_eq!(length, LEVEL_TWO.encode_utf16().count() as SQLSMALLINT);

    let (return_code, length) = browse_wide_nts(
        dbc,
        "SERVER=db1;UID=alice;PWD=secret;DATABASE=app;",
        &mut out,
    );
    assert_eq!(
        return_code,
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    assert_wide_output(&out, COMPLETED);
    assert_eq!(length, COMPLETED.encode_utf16().count() as SQLSMALLINT);
    assert_eq!(wide_text(&out), COMPLETED);
    assert_eq!(disconnect(dbc), SQL_SUCCESS);
    free_pair(env, dbc);
}

#[test]
fn browse_connect_w_pair_safe_truncation() {
    let sidecar = fixture();
    sidecar.set_env("MOCK_SIDECAR_BROWSE_SURROGATE", "1");
    let env = alloc_env();
    let dbc = alloc_connect(env);

    let level_one = "SERVER:Server={\u{1F600}db1,db2};UID:User=?;PWD:Password=?";
    let units: Vec<SQLWCHAR> = level_one.encode_utf16().collect();
    let high = units
        .iter()
        .position(|unit| (0xD800..=0xDBFF).contains(unit))
        .expect("the fixture result contains a high surrogate");
    let full_units = units.len() as SQLSMALLINT;

    // Capacity ends on the high surrogate: the writer drops it and copies the
    // prefix before the pair, leaving the trailing cell untouched.
    let mut out = vec![0xAAAAu16; high + 2];
    let (return_code, length) = browse_wide_nts(dbc, "DSN=mock;", &mut out);
    assert_eq!(return_code, SQL_NEED_DATA);
    assert_eq!(length, full_units);
    assert_eq!(&out[..high], &units[..high]);
    assert_eq!(out[high], 0);
    assert_eq!(out[high + 1], 0xAAAA);
    expect_sqlstate(SQL_HANDLE_DBC, dbc, "01004", "wide browse truncation");

    // The sequence remains active.
    let mut next = [0u16; 128];
    let (return_code, _) = browse_wide_nts(dbc, "SERVER=db1;", &mut next);
    assert_eq!(return_code, SQL_NEED_DATA);
    assert_wide_output(&next, LEVEL_TWO);
    assert_eq!(disconnect(dbc), SQL_SUCCESS);
    free_pair(env, dbc);
}

#[test]
fn browse_connect_unsupported_capability_returns_hyc00() {
    let sidecar = fixture();
    sidecar.set_env("MOCK_SIDECAR_BROWSE_CONNECT", "0");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    // SQLAllocHandle(DBC) has already bound its own sidecar connection; the
    // capability gate must not send another alloc_connect, browse_connect, or
    // connect.
    let alloc_before = request_count(&sidecar, "alloc_connect");
    let mut out = [0xAAu8; 64];
    let mut length: SQLSMALLINT = 12345;
    let mut input = b"DSN=mock;\0".to_vec();

    let return_code = browse_ansi_raw(
        dbc,
        input.as_mut_ptr(),
        SQL_NTS_LEN,
        out.as_mut_ptr(),
        out.len() as SQLSMALLINT,
        &mut length,
    );

    assert_eq!(return_code, SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_DBC, dbc, "HYC00", "browse unsupported");
    assert_eq!(length, 12345);
    assert!(out.iter().all(|byte| *byte == 0xAA));
    assert_eq!(request_count(&sidecar, "alloc_connect"), alloc_before);
    assert_eq!(request_count(&sidecar, "browse_connect"), 0);
    assert_eq!(request_count(&sidecar, "connect"), 0);
    free_pair(env, dbc);
}

#[test]
fn browse_connect_invalid_handle_returns_invalid_handle() {
    let _sidecar = fixture();
    let env = alloc_env();
    let dbc = alloc_connect(env);
    let mut input = b"DSN=mock;\0".to_vec();
    let mut out = [0u8; 64];
    let mut length: SQLSMALLINT = 0;

    assert_eq!(
        browse_ansi_raw(
            std::ptr::null_mut(),
            input.as_mut_ptr(),
            SQL_NTS_LEN,
            out.as_mut_ptr(),
            out.len() as SQLSMALLINT,
            &mut length,
        ),
        SQL_INVALID_HANDLE
    );
    // The environment handle is a live token of the wrong type.
    assert_eq!(
        browse_ansi_raw(
            env,
            input.as_mut_ptr(),
            SQL_NTS_LEN,
            out.as_mut_ptr(),
            out.len() as SQLSMALLINT,
            &mut length,
        ),
        SQL_INVALID_HANDLE
    );
    assert_eq!(free_handle(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
    assert_eq!(
        browse_ansi_raw(
            dbc,
            input.as_mut_ptr(),
            SQL_NTS_LEN,
            out.as_mut_ptr(),
            out.len() as SQLSMALLINT,
            &mut length,
        ),
        SQL_INVALID_HANDLE
    );
    assert_eq!(free_handle(SQL_HANDLE_ENV, env), SQL_SUCCESS);
}

#[test]
fn browse_connect_already_connected_returns_08002() {
    let sidecar = fixture();
    let env = alloc_env();
    let dbc = alloc_connect(env);
    let mut input = b"DSN=mock;\0".to_vec();
    let mut out = [0u8; 128];
    let (return_code, _) = driver_connect(dbc, &mut input, &mut out);
    assert_eq!(
        return_code,
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );

    let mut browse_out = [0xAAu8; 64];
    let mut length: SQLSMALLINT = 12345;
    let mut browse_input = b"DSN=mock;\0".to_vec();
    let return_code = browse_ansi_raw(
        dbc,
        browse_input.as_mut_ptr(),
        SQL_NTS_LEN,
        browse_out.as_mut_ptr(),
        browse_out.len() as SQLSMALLINT,
        &mut length,
    );

    assert_eq!(return_code, SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_DBC, dbc, "08002", "already connected");
    assert_eq!(length, 12345);
    assert!(browse_out.iter().all(|byte| *byte == 0xAA));
    assert_eq!(request_count(&sidecar, "browse_connect"), 0);
    assert_eq!(disconnect(dbc), SQL_SUCCESS);
    free_pair(env, dbc);
}

#[test]
fn browse_connect_first_call_null_input_returns_08001() {
    let sidecar = fixture();
    let env = alloc_env();
    let dbc = alloc_connect(env);
    let alloc_before = request_count(&sidecar, "alloc_connect");
    let mut out = [0xAAu8; 64];
    let mut length: SQLSMALLINT = 12345;

    let return_code = browse_ansi_raw(
        dbc,
        std::ptr::null_mut(),
        SQL_NTS_LEN,
        out.as_mut_ptr(),
        out.len() as SQLSMALLINT,
        &mut length,
    );

    assert_eq!(return_code, SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_DBC, dbc, "08001", "null first input");
    assert_eq!(length, 12345);
    assert!(out.iter().all(|byte| *byte == 0xAA));
    assert_eq!(request_count(&sidecar, "alloc_connect"), alloc_before);
    assert_eq!(request_count(&sidecar, "browse_connect"), 0);
    assert_eq!(request_count(&sidecar, "connect"), 0);
    free_pair(env, dbc);
}

#[test]
fn browse_connect_first_call_empty_input_returns_08001() {
    let sidecar = fixture();
    let env = alloc_env();
    let dbc = alloc_connect(env);
    let alloc_before = request_count(&sidecar, "alloc_connect");

    for input in ["", "SERVER=db;"] {
        let mut text = input.as_bytes().to_vec();
        text.push(0);
        let mut out = [0xAAu8; 64];
        let mut length: SQLSMALLINT = 12345;
        let return_code = browse_ansi_raw(
            dbc,
            text.as_mut_ptr(),
            SQL_NTS_LEN,
            out.as_mut_ptr(),
            out.len() as SQLSMALLINT,
            &mut length,
        );
        assert_eq!(return_code, SQL_ERROR, "input {input:?}");
        expect_sqlstate(SQL_HANDLE_DBC, dbc, "08001", "empty first input");
        assert_eq!(length, 12345);
        assert!(out.iter().all(|byte| *byte == 0xAA));
    }
    assert_eq!(request_count(&sidecar, "alloc_connect"), alloc_before);
    assert_eq!(request_count(&sidecar, "browse_connect"), 0);
    assert_eq!(request_count(&sidecar, "connect"), 0);
    free_pair(env, dbc);
}

#[test]
fn browse_connect_negative_string_length_returns_hy090() {
    let sidecar = fixture();
    let env = alloc_env();
    let dbc = alloc_connect(env);
    let alloc_before = request_count(&sidecar, "alloc_connect");
    let mut input = b"DSN=mock;\0".to_vec();
    let mut out = [0xAAu8; 64];
    let mut length: SQLSMALLINT = 12345;

    let return_code = browse_ansi_raw(
        dbc,
        input.as_mut_ptr(),
        -5,
        out.as_mut_ptr(),
        out.len() as SQLSMALLINT,
        &mut length,
    );

    assert_eq!(return_code, SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_DBC, dbc, "HY090", "negative input length");
    assert_eq!(length, 12345);
    assert!(out.iter().all(|byte| *byte == 0xAA));
    assert_eq!(request_count(&sidecar, "alloc_connect"), alloc_before);
    assert_eq!(request_count(&sidecar, "browse_connect"), 0);
    free_pair(env, dbc);
}

#[test]
fn browse_connect_w_negative_string_length_returns_hy090() {
    let sidecar = fixture();
    let env = alloc_env();
    let dbc = alloc_connect(env);
    let alloc_before = request_count(&sidecar, "alloc_connect");
    let mut input: Vec<SQLWCHAR> = "DSN=mock;".encode_utf16().chain(Some(0)).collect();
    let mut out = [0xAAAAu16; 64];
    let mut length: SQLSMALLINT = 12345;

    let return_code = browse_wide_raw(
        dbc,
        input.as_mut_ptr(),
        -5,
        out.as_mut_ptr(),
        out.len() as SQLSMALLINT,
        &mut length,
    );

    assert_eq!(return_code, SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_DBC, dbc, "HY090", "wide negative input length");
    assert_eq!(length, 12345);
    assert!(out.iter().all(|unit| *unit == 0xAAAA));
    assert_eq!(request_count(&sidecar, "alloc_connect"), alloc_before);
    assert_eq!(request_count(&sidecar, "browse_connect"), 0);
    free_pair(env, dbc);
}

fn assert_ansi_negative_buffer_completes(warn: bool) {
    let fixture = fixture();
    if warn {
        fixture.set_env("MOCK_SIDECAR_BROWSE_WARN", "1");
    }
    let env = alloc_env();
    let dbc = alloc_connect(env);
    let mut out = [0xAAu8; 64];
    let mut length: SQLSMALLINT;

    for (input, expected, negative_length) in [
        ("DSN=mock;", LEVEL_ONE.len() as SQLSMALLINT, SQL_NTS_LEN),
        ("SERVER=db1;", LEVEL_TWO.len() as SQLSMALLINT, -7),
    ] {
        let mut text = input.as_bytes().to_vec();
        text.push(0);
        out.fill(0xAA);
        length = 12345;
        let return_code = browse_ansi_raw(
            dbc,
            text.as_mut_ptr(),
            SQL_NTS_LEN,
            out.as_mut_ptr(),
            negative_length,
            &mut length,
        );
        assert_eq!(return_code, SQL_NEED_DATA, "input {input:?}");
        assert_eq!(length, expected);
        assert!(out.iter().all(|byte| *byte == 0xAA));
        assert_eq!(get_diag_rec(SQL_HANDLE_DBC, dbc, 1).0, SQL_NO_DATA);
    }

    let mut text = b"SERVER=db1;UID=alice;PWD=secret;DATABASE=app;\0".to_vec();
    out.fill(0xAA);
    length = 12345;
    let return_code = browse_ansi_raw(
        dbc,
        text.as_mut_ptr(),
        SQL_NTS_LEN,
        out.as_mut_ptr(),
        -1,
        &mut length,
    );
    let expected_code = if warn {
        SQL_SUCCESS_WITH_INFO
    } else {
        SQL_SUCCESS
    };
    assert_eq!(return_code, expected_code);
    assert_eq!(length, COMPLETED.len() as SQLSMALLINT);
    assert!(out.iter().all(|byte| *byte == 0xAA));
    if warn {
        expect_sqlstate(SQL_HANDLE_DBC, dbc, "01000", "negative buffer warning");
    } else {
        assert_eq!(get_diag_rec(SQL_HANDLE_DBC, dbc, 1).0, SQL_NO_DATA);
    }
    assert_eq!(disconnect(dbc), SQL_SUCCESS);
    assert_eq!(disconnect(dbc), SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_DBC, dbc, "08003", "disconnected");
    free_pair(env, dbc);
}

#[test]
fn browse_connect_negative_buffer_length_is_no_output_buffer() {
    assert_ansi_negative_buffer_completes(false);
    assert_ansi_negative_buffer_completes(true);
}

#[test]
fn browse_connect_w_negative_buffer_length_is_no_output_buffer() {
    let _fixture = fixture();
    let env = alloc_env();
    let dbc = alloc_connect(env);
    let mut out = [0xAAAAu16; 64];
    let mut length: SQLSMALLINT;

    for (input, expected, negative_length) in [
        (
            "DSN=mock;",
            LEVEL_ONE.encode_utf16().count() as SQLSMALLINT,
            SQL_NTS_LEN,
        ),
        (
            "SERVER=db1;",
            LEVEL_TWO.encode_utf16().count() as SQLSMALLINT,
            -7,
        ),
    ] {
        let mut text: Vec<SQLWCHAR> = input.encode_utf16().chain(Some(0)).collect();
        out.fill(0xAAAA);
        length = 12345;
        let return_code = browse_wide_raw(
            dbc,
            text.as_mut_ptr(),
            SQL_NTS_LEN,
            out.as_mut_ptr(),
            negative_length,
            &mut length,
        );
        assert_eq!(return_code, SQL_NEED_DATA, "input {input:?}");
        assert_eq!(length, expected);
        assert!(out.iter().all(|unit| *unit == 0xAAAA));
        assert_eq!(get_diag_rec(SQL_HANDLE_DBC, dbc, 1).0, SQL_NO_DATA);
    }

    let mut text: Vec<SQLWCHAR> = "SERVER=db1;UID=alice;PWD=secret;DATABASE=app;"
        .encode_utf16()
        .chain(Some(0))
        .collect();
    out.fill(0xAAAA);
    length = 12345;
    let return_code = browse_wide_raw(
        dbc,
        text.as_mut_ptr(),
        SQL_NTS_LEN,
        out.as_mut_ptr(),
        -1,
        &mut length,
    );
    assert_eq!(return_code, SQL_SUCCESS);
    assert_eq!(length, COMPLETED.encode_utf16().count() as SQLSMALLINT);
    assert!(out.iter().all(|unit| *unit == 0xAAAA));
    assert_eq!(get_diag_rec(SQL_HANDLE_DBC, dbc, 1).0, SQL_NO_DATA);
    assert_eq!(disconnect(dbc), SQL_SUCCESS);
    free_pair(env, dbc);
}

#[test]
fn browse_connect_browse_result_truncation_returns_need_data_01004() {
    let _sidecar = fixture();
    let env = alloc_env();
    let dbc = alloc_connect(env);
    let mut short = [0xAAu8; 8];
    let mut length: SQLSMALLINT = 12345;
    let mut input = b"DSN=mock;\0".to_vec();

    let return_code = browse_ansi_raw(
        dbc,
        input.as_mut_ptr(),
        SQL_NTS_LEN,
        short.as_mut_ptr(),
        short.len() as SQLSMALLINT,
        &mut length,
    );

    assert_eq!(return_code, SQL_NEED_DATA);
    assert_eq!(&short[..7], &LEVEL_ONE.as_bytes()[..7]);
    assert_eq!(short[7], 0);
    assert_eq!(length, LEVEL_ONE.len() as SQLSMALLINT);
    expect_sqlstate(SQL_HANDLE_DBC, dbc, "01004", "browse result truncation");

    let mut out = [0u8; 128];
    let (return_code, _) = browse_ansi_nts(dbc, "SERVER=db1;", &mut out);
    assert_eq!(return_code, SQL_NEED_DATA);
    assert_ansi_output(&out, LEVEL_TWO);
    let (return_code, _) = browse_ansi_nts(
        dbc,
        "SERVER=db1;UID=alice;PWD=secret;DATABASE=app;",
        &mut out,
    );
    assert_eq!(return_code, SQL_SUCCESS);
    assert_ansi_output(&out, COMPLETED);
    assert_eq!(disconnect(dbc), SQL_SUCCESS);
    free_pair(env, dbc);
}

#[test]
fn browse_connect_null_output_returns_length_only() {
    let _sidecar = fixture();
    let env = alloc_env();
    let dbc = alloc_connect(env);
    let mut input = b"DSN=mock;\0".to_vec();
    let mut length: SQLSMALLINT = 12345;

    let return_code = browse_ansi_raw(
        dbc,
        input.as_mut_ptr(),
        SQL_NTS_LEN,
        std::ptr::null_mut(),
        64,
        &mut length,
    );

    assert_eq!(return_code, SQL_NEED_DATA);
    assert_eq!(length, LEVEL_ONE.len() as SQLSMALLINT);
    assert_eq!(get_diag_rec(SQL_HANDLE_DBC, dbc, 1).0, SQL_NO_DATA);
    assert_eq!(disconnect(dbc), SQL_SUCCESS);
    free_pair(env, dbc);
}

#[test]
fn browse_connect_completed_truncation_returns_success_with_info_01004() {
    let _sidecar = fixture();
    let env = alloc_env();
    let dbc = alloc_connect(env);
    let mut out = [0u8; 128];
    let (return_code, _) = browse_ansi_nts(dbc, "DSN=mock;", &mut out);
    assert_eq!(return_code, SQL_NEED_DATA);
    let (return_code, _) = browse_ansi_nts(dbc, "SERVER=db1;", &mut out);
    assert_eq!(return_code, SQL_NEED_DATA);

    let mut short = [0xAAu8; 10];
    let mut length: SQLSMALLINT = 12345;
    let mut input = b"SERVER=db1;UID=alice;PWD=secret;DATABASE=app;\0".to_vec();
    let return_code = browse_ansi_raw(
        dbc,
        input.as_mut_ptr(),
        SQL_NTS_LEN,
        short.as_mut_ptr(),
        short.len() as SQLSMALLINT,
        &mut length,
    );

    assert_eq!(return_code, SQL_SUCCESS_WITH_INFO);
    assert_eq!(&short[..9], &COMPLETED.as_bytes()[..9]);
    assert_eq!(short[9], 0);
    assert_eq!(length, COMPLETED.len() as SQLSMALLINT);
    expect_sqlstate(SQL_HANDLE_DBC, dbc, "01004", "completed string truncation");
    assert_eq!(disconnect(dbc), SQL_SUCCESS);
    free_pair(env, dbc);
}

#[test]
fn browse_connect_failure_maps_sqlstate_and_diagnostic() {
    let sidecar = fixture();
    sidecar.set_mode("browse-fail");
    sidecar.set_env("MOCK_SIDECAR_SQLSTATE", "28000");
    sidecar.set_env("MOCK_SIDECAR_MESSAGE", "browse rejected");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    let mut out = [0xAAu8; 64];
    let mut length: SQLSMALLINT = 12345;
    let mut input = b"DSN=mock;\0".to_vec();

    let return_code = browse_ansi_raw(
        dbc,
        input.as_mut_ptr(),
        SQL_NTS_LEN,
        out.as_mut_ptr(),
        out.len() as SQLSMALLINT,
        &mut length,
    );

    assert_eq!(return_code, SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_DBC, dbc, "28000", "browse failure");
    assert!(
        diagnostics(SQL_HANDLE_DBC, dbc).contains("browse rejected"),
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    assert_eq!(length, 12345);
    assert!(out.iter().all(|byte| *byte == 0xAA));
    assert_eq!(disconnect(dbc), SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_DBC, dbc, "08003", "not open after failure");
    assert_eq!(request_count(&sidecar, "alloc_connect"), 1);
    assert_eq!(request_count(&sidecar, "browse_connect"), 1);
    assert_eq!(request_count(&sidecar, "free_connect"), 1);
    free_pair(env, dbc);
}

#[test]
fn browse_connect_other_connect_entrypoints_hy010_during_sequence() {
    let sidecar = fixture();
    let env = alloc_env();
    let dbc = alloc_connect(env);
    let mut out = [0u8; 128];
    let (return_code, _) = browse_ansi_nts(dbc, "DSN=mock;", &mut out);
    assert_eq!(return_code, SQL_NEED_DATA);

    // SQLConnect.
    let mut dsn = b"mock\0".to_vec();
    assert_eq!(connect(dbc, &mut dsn, None, None), SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_DBC, dbc, "HY010", "SQLConnect during browse");

    // SQLConnectW.
    let mut wide_dsn: Vec<SQLWCHAR> = "mock".encode_utf16().chain(Some(0)).collect();
    let return_code = unsafe {
        SQLConnectW(
            dbc,
            wide_dsn.as_mut_ptr(),
            SQL_NTS_LEN,
            std::ptr::null_mut(),
            0,
            std::ptr::null_mut(),
            0,
        )
    };
    assert_eq!(return_code, SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_DBC, dbc, "HY010", "SQLConnectW during browse");

    // SQLDriverConnect.
    let mut input = b"DSN=mock;\0".to_vec();
    let mut connect_out = [0u8; 64];
    let mut length: SQLSMALLINT = 0;
    let return_code = unsafe {
        SQLDriverConnect(
            dbc,
            1234usize as SQLHWND,
            input.as_mut_ptr(),
            SQL_NTS_LEN,
            connect_out.as_mut_ptr(),
            connect_out.len() as SQLSMALLINT,
            &mut length,
            SQL_DRIVER_PROMPT,
        )
    };
    assert_eq!(return_code, SQL_ERROR);
    expect_sqlstate(
        SQL_HANDLE_DBC,
        dbc,
        "HY010",
        "SQLDriverConnect during browse",
    );

    // SQLDriverConnectW.
    let mut wide_input: Vec<SQLWCHAR> = "DSN=mock;".encode_utf16().chain(Some(0)).collect();
    let mut wide_out = [0u16; 64];
    let return_code = unsafe {
        SQLDriverConnectW(
            dbc,
            1234usize as SQLHWND,
            wide_input.as_mut_ptr(),
            SQL_NTS_LEN,
            wide_out.as_mut_ptr(),
            wide_out.len() as SQLSMALLINT,
            &mut length,
            SQL_DRIVER_PROMPT,
        )
    };
    assert_eq!(return_code, SQL_ERROR);
    expect_sqlstate(
        SQL_HANDLE_DBC,
        dbc,
        "HY010",
        "SQLDriverConnectW during browse",
    );
    assert_eq!(request_count(&sidecar, "alloc_connect"), 1);
    assert_eq!(request_count(&sidecar, "browse_connect"), 1);
    assert_eq!(request_count(&sidecar, "connect"), 0);

    // The browse continuation still works.
    let (return_code, _) = browse_ansi_nts(dbc, "SERVER=db1;", &mut out);
    assert_eq!(return_code, SQL_NEED_DATA);
    assert_ansi_output(&out, LEVEL_TWO);
    let (return_code, _) = browse_ansi_nts(
        dbc,
        "SERVER=db1;UID=alice;PWD=secret;DATABASE=app;",
        &mut out,
    );
    assert_eq!(return_code, SQL_SUCCESS);
    assert_ansi_output(&out, COMPLETED);
    assert_eq!(disconnect(dbc), SQL_SUCCESS);
    free_pair(env, dbc);
}

#[test]
fn browse_connect_disconnect_terminates_sequence() {
    let sidecar = fixture();
    let env = alloc_env();
    let dbc = alloc_connect(env);
    let mut out = [0u8; 128];

    let (return_code, _) = browse_ansi_nts(dbc, "DSN=mock;", &mut out);
    assert_eq!(return_code, SQL_NEED_DATA);
    assert_eq!(request_count(&sidecar, "alloc_connect"), 1);
    assert_eq!(request_count(&sidecar, "browse_connect"), 1);

    assert_eq!(disconnect(dbc), SQL_SUCCESS);
    assert_eq!(get_diag_rec(SQL_HANDLE_DBC, dbc, 1).0, SQL_NO_DATA);
    assert_eq!(request_count(&sidecar, "browse_connect"), 1);
    assert_eq!(disconnect(dbc), SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_DBC, dbc, "08003", "disconnected after browse");

    // A later browse starts a new first call against a fresh binding.
    let mut fresh = [0u8; 128];
    let (return_code, length) = browse_ansi_nts(dbc, "DSN=mock;", &mut fresh);
    assert_eq!(return_code, SQL_NEED_DATA);
    assert_ansi_output(&fresh, LEVEL_ONE);
    assert_eq!(length, LEVEL_ONE.len() as SQLSMALLINT);
    assert_eq!(request_count(&sidecar, "alloc_connect"), 2);
    assert_eq!(request_count(&sidecar, "browse_connect"), 2);
    assert_eq!(disconnect(dbc), SQL_SUCCESS);
    free_pair(env, dbc);
}

#[test]
fn browse_connect_first_call_resolves_registered_dsn() {
    let fixture = fixture();
    seed(
        &OdbcIni::from_env(),
        "Sales",
        &[
            ("Server", "dsn-server"),
            ("Database", "dsn-db"),
            ("UID", "dsn-user"),
            ("PWD", "dsn-secret"),
        ],
    );
    let env = alloc_env();
    let dbc = alloc_connect(env);
    let mut out = [0u8; 128];

    let (return_code, length) = browse_ansi_nts(dbc, "DSN=Sales;Server=explicit;", &mut out);

    assert_eq!(
        return_code,
        SQL_NEED_DATA,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    assert_ansi_output(&out, LEVEL_ONE);
    assert_eq!(length, LEVEL_ONE.len() as SQLSMALLINT);
    let report = fixture.reported();
    let merged_lines: Vec<&str> = report
        .lines()
        .filter(|line| line.contains("DSN=Sales;"))
        .collect();
    assert_eq!(
        merged_lines.len(),
        1,
        "expected one merged request: {report}"
    );
    let merged = merged_lines[0];
    assert!(merged.contains("Server=explicit;"), "{merged}");
    assert!(merged.contains("Database=dsn-db;"), "{merged}");
    assert!(merged.contains("UID=dsn-user;"), "{merged}");
    assert!(merged.contains("PWD=***;"), "{merged}");
    assert!(merged.contains("DRIVER=flex-odbc;"), "{merged}");
    assert!(!merged.contains("dsn-server"), "{merged}");
    assert!(!merged.contains("dsn-secret"), "{merged}");
    assert_eq!(disconnect(dbc), SQL_SUCCESS);
    free_pair(env, dbc);
}

#[test]
fn browse_connect_redacts_secret_wire_keys() {
    let temp = tempfile::tempdir().expect("tempdir");
    let record = temp.path().join("connection-strings.txt");
    let sidecar = fixture();
    sidecar.set_env(
        "MOCK_SIDECAR_RECORD_CONNECTION_STRING",
        &record.display().to_string(),
    );
    let env = alloc_env();
    let dbc = alloc_connect(env);
    let mut out = [0u8; 128];
    let input = r"DSN=mock;UID=alice;PWD=secret;OAuth2ClientSecret=SENTINEL-client;OAuth2RefreshToken=SENTINEL-refresh;OAuth2AccessToken=SENTINEL-access;CertificatePassword=SENTINEL-cert;";

    let (return_code, _) = browse_ansi_nts(dbc, input, &mut out);

    assert_eq!(
        return_code,
        SQL_NEED_DATA,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    let recorded = std::fs::read_to_string(&record).expect("record file");
    let line = recorded
        .lines()
        .find(|line| line.starts_with("connection_string browse_connect "))
        .unwrap_or_else(|| panic!("no browse_connect line: {recorded}"));
    assert!(line.contains("DSN=mock;"), "{line}");
    assert!(line.contains("UID=alice;"), "{line}");
    assert!(line.contains("PWD=secret;"), "{line}");
    for key in [
        "OAuth2ClientSecret",
        "OAuth2RefreshToken",
        "OAuth2AccessToken",
        "CertificatePassword",
    ] {
        assert!(!line.contains(key), "{key} crossed the wire: {line}");
    }
    for secret in [
        "SENTINEL-client",
        "SENTINEL-refresh",
        "SENTINEL-access",
        "SENTINEL-cert",
    ] {
        assert!(!line.contains(secret), "{secret} crossed the wire: {line}");
    }
    assert_eq!(disconnect(dbc), SQL_SUCCESS);
    free_pair(env, dbc);
}

#[test]
fn browse_connect_unexpected_reply_returns_hy000() {
    let sidecar = fixture();
    sidecar.set_mode("browse-wrong-body");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    let mut out = [0xAAu8; 64];
    let mut length: SQLSMALLINT = 12345;
    let mut input = b"DSN=mock;\0".to_vec();

    let return_code = browse_ansi_raw(
        dbc,
        input.as_mut_ptr(),
        SQL_NTS_LEN,
        out.as_mut_ptr(),
        out.len() as SQLSMALLINT,
        &mut length,
    );

    assert_eq!(return_code, SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_DBC, dbc, "HY000", "browse unexpected reply");
    assert_eq!(length, 12345);
    assert!(out.iter().all(|byte| *byte == 0xAA));
    assert_eq!(request_count(&sidecar, "browse_connect"), 1);
    assert_eq!(disconnect(dbc), SQL_ERROR);
    expect_sqlstate(
        SQL_HANDLE_DBC,
        dbc,
        "08003",
        "not open after unexpected reply",
    );
    free_pair(env, dbc);
}

#[test]
fn browse_connect_transport_failure_returns_08001() {
    let sidecar = fixture();
    sidecar.set_mode("browse-die");
    let env = alloc_env();
    let pid = sidecar.read_pid();
    let dbc = alloc_connect(env);
    let mut out = [0xAAu8; 64];
    let mut length: SQLSMALLINT = 12345;
    let mut input = b"DSN=mock;\0".to_vec();

    let return_code = browse_ansi_raw(
        dbc,
        input.as_mut_ptr(),
        SQL_NTS_LEN,
        out.as_mut_ptr(),
        out.len() as SQLSMALLINT,
        &mut length,
    );

    assert_eq!(return_code, SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_DBC, dbc, "08001", "browse transport failure");
    assert!(process_exited(pid), "the dead sidecar must exit");
    assert_eq!(length, 12345);
    assert!(out.iter().all(|byte| *byte == 0xAA));
    free_pair(env, dbc);
}

#[test]
fn browse_connect_login_timeout_returns_hyt00() {
    let sidecar = fixture();
    sidecar.set_mode("hang-browse-connect");
    let env = alloc_env();
    let dbc = alloc_connect(env);
    let set_timeout =
        unsafe { SQLSetConnectAttr(dbc, SQL_ATTR_LOGIN_TIMEOUT, 1usize as SQLPOINTER, 0) };
    assert_eq!(set_timeout, SQL_SUCCESS);
    let mut out = [0xAAu8; 64];
    let mut length: SQLSMALLINT = 12345;
    let mut input = b"DSN=mock;\0".to_vec();

    let started = Instant::now();
    let return_code = browse_ansi_raw(
        dbc,
        input.as_mut_ptr(),
        SQL_NTS_LEN,
        out.as_mut_ptr(),
        out.len() as SQLSMALLINT,
        &mut length,
    );

    assert_eq!(return_code, SQL_ERROR);
    assert!(
        started.elapsed() < Duration::from_secs(10),
        "the login deadline took {:?}",
        started.elapsed()
    );
    expect_sqlstate(SQL_HANDLE_DBC, dbc, "HYT00", "browse login timeout");
    assert_eq!(length, 12345);
    assert!(out.iter().all(|byte| *byte == 0xAA));
    assert_eq!(disconnect(dbc), SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_DBC, dbc, "08003", "not open after timeout");
    free_pair(env, dbc);
}

#[test]
fn browse_connect_explicit_driver_suppresses_dsn_resolution() {
    let fixture = fixture();
    seed(
        &OdbcIni::from_env(),
        "Sales",
        &[("Server", "dsn-server"), ("Database", "dsn-db")],
    );
    let env = alloc_env();
    let dbc = alloc_connect(env);
    let raw = "DSN=Sales;DRIVER=App Driver;Server=explicit;";
    let mut out = [0u8; 128];

    let (return_code, length) = browse_ansi_nts(dbc, raw, &mut out);

    assert_eq!(
        return_code,
        SQL_NEED_DATA,
        "{}",
        diagnostics(SQL_HANDLE_DBC, dbc)
    );
    assert_ansi_output(&out, LEVEL_ONE);
    assert_eq!(length, LEVEL_ONE.len() as SQLSMALLINT);
    let report = fixture.reported();
    assert!(
        report.lines().any(|line| line == raw),
        "the raw input was not forwarded: {report}"
    );
    assert!(!report.contains("dsn-server"), "a DSN value was forwarded");
    assert!(!report.contains("dsn-db"), "a DSN value was forwarded");
    assert_eq!(disconnect(dbc), SQL_SUCCESS);
    free_pair(env, dbc);
}

#[test]
fn browse_connect_config_failed_dbc_reports_stored_error() {
    {
        let _config = DriverConfigFixture::empty();
        let env = alloc_env();
        let dbc = alloc_connect(env);
        let mut input = b"DSN=mock;\0".to_vec();
        let mut out = [0xAAu8; 64];
        let mut length: SQLSMALLINT = 12345;
        let return_code = browse_ansi_raw(
            dbc,
            input.as_mut_ptr(),
            SQL_NTS_LEN,
            out.as_mut_ptr(),
            out.len() as SQLSMALLINT,
            &mut length,
        );
        assert_eq!(return_code, SQL_ERROR);
        expect_sqlstate(SQL_HANDLE_DBC, dbc, "IM002", "configuration missing");
        assert_eq!(length, 12345);
        assert!(out.iter().all(|byte| *byte == 0xAA));
        free_pair(env, dbc);
    }
    {
        let _config = DriverConfigFixture::unusable();
        let env = alloc_env();
        let dbc = alloc_connect(env);
        let mut input = b"DSN=mock;\0".to_vec();
        let mut out = [0xAAu8; 64];
        let mut length: SQLSMALLINT = 12345;
        let return_code = browse_ansi_raw(
            dbc,
            input.as_mut_ptr(),
            SQL_NTS_LEN,
            out.as_mut_ptr(),
            out.len() as SQLSMALLINT,
            &mut length,
        );
        assert_eq!(return_code, SQL_ERROR);
        expect_sqlstate(SQL_HANDLE_DBC, dbc, "IM001", "configuration unusable");
        assert_eq!(length, 12345);
        assert!(out.iter().all(|byte| *byte == 0xAA));
        free_pair(env, dbc);
    }
}
