// Integration-test helpers run only under `cargo test`; clippy's test
// allowances do not cover helper functions outside `#[test]`, and the DLL
// calls are raw C ABI.
#![allow(clippy::undocumented_unsafe_blocks)]
#![allow(clippy::too_many_lines)]

//! SDK conformance: host-local `SQLGetEnvAttr` and `SQLSetEnvAttr`.
//!
//! The getter reads the environment's stored ODBC version and the fixed
//! `SQL_ATTR_OUTPUT_NTS` value; it sends no sidecar frame. The file pins the
//! defaults, the round trip, the null-output and integer-argument rules, and
//! the reference's error mapping: `SQL_ATTR_CP_MATCH` is `HYC00`, any other
//! attribute (including the ODBC 3.8 `SQL_ATTR_CONNECTION_POOLING`) is
//! `HY092`, and a null, stale, or wrong-type handle is `SQL_INVALID_HANDLE`.

use std::path::Path;

use flex_odbc_test_harness::*;
use flex_odbc_test_support::DriverConfigFixture;

const OUTPUT_NTS_TRUE: SQLUINTEGER = 1;

fn get_uinteger(
    env: SQLHENV,
    attribute: SQLINTEGER,
    buffer_length: SQLINTEGER,
    length: *mut SQLINTEGER,
) -> (SQLRETURN, SQLUINTEGER) {
    let mut value: SQLUINTEGER = 0xDEAD_BEEF;
    // SAFETY: the environment handle is live and the output buffer is a
    // SQLUINTEGER written at the documented 32-bit width.
    let return_code = unsafe {
        SQLGetEnvAttr(
            env,
            attribute,
            std::ptr::addr_of_mut!(value).cast(),
            buffer_length,
            length,
        )
    };
    (return_code, value)
}

fn get_version(env: SQLHENV) -> (SQLRETURN, SQLUINTEGER) {
    get_uinteger(
        env,
        SQL_ATTR_ODBC_VERSION,
        std::mem::size_of::<SQLUINTEGER>() as SQLINTEGER,
        std::ptr::null_mut(),
    )
}

#[test]
fn environment_attributes() {
    let _config = SidecarConfig::new(Path::new(env!("CARGO_BIN_EXE_flex-odbc-mock-sidecar")));

    let env = alloc_env();

    // --- A freshly allocated environment reports the ODBC 3 default ---
    assert_eq!(get_version(env), (SQL_SUCCESS, SQL_OV_ODBC3 as SQLUINTEGER));
    // --- SQL_ATTR_OUTPUT_NTS is the fixed SQL_TRUE ---
    assert_eq!(
        get_uinteger(
            env,
            SQL_ATTR_OUTPUT_NTS,
            std::mem::size_of::<SQLUINTEGER>() as SQLINTEGER,
            std::ptr::null_mut(),
        ),
        (SQL_SUCCESS, OUTPUT_NTS_TRUE)
    );

    // --- The version round-trips before any connection ---
    assert_eq!(
        set_env_attr(env, SQL_ATTR_ODBC_VERSION, SQL_OV_ODBC2 as SQLLEN),
        SQL_SUCCESS
    );
    assert_eq!(get_version(env), (SQL_SUCCESS, SQL_OV_ODBC2 as SQLUINTEGER));
    assert_eq!(
        set_env_attr(env, SQL_ATTR_ODBC_VERSION, SQL_OV_ODBC3 as SQLLEN),
        SQL_SUCCESS
    );
    assert_eq!(get_version(env), (SQL_SUCCESS, SQL_OV_ODBC3 as SQLUINTEGER));

    // --- BufferLength and StringLengthPtr are unused for an integer ---
    let mut length: SQLINTEGER = -777;
    assert_eq!(
        get_uinteger(env, SQL_ATTR_ODBC_VERSION, 1, &mut length),
        (SQL_SUCCESS, SQL_OV_ODBC3 as SQLUINTEGER)
    );
    assert_eq!(length, -777, "StringLengthPtr is unused");

    // --- A null ValuePtr is guarded and writes nothing ---
    // SAFETY: a null output pointer is the guarded case under test.
    unsafe {
        assert_eq!(
            SQLGetEnvAttr(
                env,
                SQL_ATTR_ODBC_VERSION,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
        assert_eq!(
            SQLGetEnvAttr(
                env,
                SQL_ATTR_OUTPUT_NTS,
                std::ptr::null_mut(),
                4,
                std::ptr::null_mut(),
            ),
            SQL_SUCCESS
        );
    }

    // --- A rejected set leaves the previous version in place ---
    assert_eq!(
        set_env_attr(env, SQL_ATTR_ODBC_VERSION, SQL_OV_ODBC2 as SQLLEN),
        SQL_SUCCESS
    );
    assert_eq!(set_env_attr(env, SQL_ATTR_ODBC_VERSION, 99), SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_ENV, env, "HY024", "invalid ODBC version");
    assert_eq!(get_version(env), (SQL_SUCCESS, SQL_OV_ODBC2 as SQLUINTEGER));

    // --- ODBC 3.8 is above the ODBC 3.5 conformance target: rejected and
    // never stored, so the getter keeps reporting the previous 2.x value ---
    assert_eq!(
        set_env_attr(env, SQL_ATTR_ODBC_VERSION, SQL_OV_ODBC3_80 as SQLLEN),
        SQL_ERROR
    );
    expect_sqlstate(
        SQL_HANDLE_ENV,
        env,
        "HY024",
        "SQL_OV_ODBC3_80 on an ODBC 3.5 driver",
    );
    assert_eq!(get_version(env), (SQL_SUCCESS, SQL_OV_ODBC2 as SQLUINTEGER));

    // --- A connection does not change the stored version ---
    let dbc = alloc_connect(env);
    assert_eq!(get_version(env), (SQL_SUCCESS, SQL_OV_ODBC2 as SQLUINTEGER));

    // --- Error mapping ---
    assert_eq!(
        get_uinteger(env, SQL_ATTR_CP_MATCH, 0, std::ptr::null_mut()).0,
        SQL_ERROR
    );
    expect_sqlstate(SQL_HANDLE_ENV, env, "HYC00", "CP match");
    // `SQL_ATTR_CONCURRENCY` is 7 in the statement namespace; the old
    // environment id 7 must be rejected now that OUTPUT_NTS is 10001.
    for attribute in [
        12_345,
        SQL_ATTR_ACCESS_MODE,
        SQL_ATTR_CONNECTION_POOLING,
        SQL_ATTR_CONCURRENCY,
    ] {
        assert_eq!(
            get_uinteger(env, attribute, 0, std::ptr::null_mut()).0,
            SQL_ERROR,
            "attribute {attribute}"
        );
        expect_sqlstate(
            SQL_HANDLE_ENV,
            env,
            "HY092",
            "unsupported environment attribute",
        );
    }

    // --- Invalid handles ---
    // SAFETY: the null handle is never dereferenced.
    assert_eq!(
        unsafe {
            SQLGetEnvAttr(
                std::ptr::null_mut(),
                SQL_ATTR_ODBC_VERSION,
                std::ptr::null_mut(),
                4,
                std::ptr::null_mut(),
            )
        },
        SQL_INVALID_HANDLE
    );
    // A DBC token is not an environment handle.
    assert_eq!(
        get_uinteger(dbc, SQL_ATTR_ODBC_VERSION, 4, std::ptr::null_mut()).0,
        SQL_INVALID_HANDLE
    );
    let stale = alloc_env();
    assert_eq!(free_handle(SQL_HANDLE_ENV, stale), SQL_SUCCESS);
    assert_eq!(
        get_uinteger(stale, SQL_ATTR_ODBC_VERSION, 4, std::ptr::null_mut()).0,
        SQL_INVALID_HANDLE
    );

    assert_eq!(free_handle(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
    assert_eq!(free_handle(SQL_HANDLE_ENV, env), SQL_SUCCESS);
}

#[test]
fn get_env_attr_host_only_environment() {
    let _config = DriverConfigFixture::empty();
    let env = alloc_env();

    // With no sidecar the getter still answers from host state.
    assert_eq!(get_version(env), (SQL_SUCCESS, SQL_OV_ODBC3 as SQLUINTEGER));
    assert_eq!(
        get_uinteger(env, SQL_ATTR_OUTPUT_NTS, 4, std::ptr::null_mut()),
        (SQL_SUCCESS, OUTPUT_NTS_TRUE)
    );

    // The host-only setter records the version locally, and the getter reads it.
    assert_eq!(
        set_env_attr(env, SQL_ATTR_ODBC_VERSION, SQL_OV_ODBC2 as SQLLEN),
        SQL_SUCCESS
    );
    assert_eq!(get_version(env), (SQL_SUCCESS, SQL_OV_ODBC2 as SQLUINTEGER));

    assert_eq!(free_handle(SQL_HANDLE_ENV, env), SQL_SUCCESS);
}

fn get_output_nts(env: SQLHENV) -> (SQLRETURN, SQLUINTEGER) {
    get_uinteger(env, SQL_ATTR_OUTPUT_NTS, 4, std::ptr::null_mut())
}

#[test]
fn set_env_attr_output_nts_true_is_success() {
    let _config = SidecarConfig::new(Path::new(env!("CARGO_BIN_EXE_flex-odbc-mock-sidecar")));
    let env = alloc_env();

    // SQL_TRUE is accepted and stores no state; the getter keeps its fixed 1.
    assert_eq!(
        set_env_attr(env, SQL_ATTR_OUTPUT_NTS, SQL_TRUE as SQLLEN),
        SQL_SUCCESS
    );
    assert_eq!(get_output_nts(env), (SQL_SUCCESS, OUTPUT_NTS_TRUE));

    // StringLength is ignored for an integer ValuePtr.
    // SAFETY: the handle is live and ValuePtr is the integer itself.
    assert_eq!(
        unsafe { SQLSetEnvAttr(env, SQL_ATTR_OUTPUT_NTS, SQL_TRUE as isize as SQLPOINTER, 4,) },
        SQL_SUCCESS
    );
    assert_eq!(get_output_nts(env), (SQL_SUCCESS, OUTPUT_NTS_TRUE));

    assert_eq!(free_handle(SQL_HANDLE_ENV, env), SQL_SUCCESS);
}

#[test]
fn set_env_attr_output_nts_false_is_hyc00() {
    let _config = SidecarConfig::new(Path::new(env!("CARGO_BIN_EXE_flex-odbc-mock-sidecar")));
    let env = alloc_env();

    assert_eq!(
        set_env_attr(env, SQL_ATTR_OUTPUT_NTS, SQL_FALSE as SQLLEN),
        SQL_ERROR
    );
    expect_sqlstate(SQL_HANDLE_ENV, env, "HYC00", "OUTPUT_NTS SQL_FALSE");
    assert_eq!(get_output_nts(env), (SQL_SUCCESS, OUTPUT_NTS_TRUE));

    // A null ValuePtr is the integer 0 (SQL_FALSE), not HY009.
    // SAFETY: a null ValuePtr is the guarded case under test.
    assert_eq!(
        unsafe { SQLSetEnvAttr(env, SQL_ATTR_OUTPUT_NTS, std::ptr::null_mut(), 0) },
        SQL_ERROR
    );
    expect_sqlstate(SQL_HANDLE_ENV, env, "HYC00", "OUTPUT_NTS null ValuePtr");

    assert_eq!(free_handle(SQL_HANDLE_ENV, env), SQL_SUCCESS);
}

#[test]
fn set_env_attr_output_nts_other_value_is_hy024() {
    let _config = SidecarConfig::new(Path::new(env!("CARGO_BIN_EXE_flex-odbc-mock-sidecar")));
    let env = alloc_env();

    for invalid in [2, -1] {
        assert_eq!(set_env_attr(env, SQL_ATTR_OUTPUT_NTS, invalid), SQL_ERROR);
        expect_sqlstate(
            SQL_HANDLE_ENV,
            env,
            "HY024",
            "OUTPUT_NTS integer other than TRUE/FALSE",
        );
    }

    // A pointer to an integer rather than the integer itself is HY024.
    let mut two: SQLINTEGER = 2;
    // SAFETY: the pointer is passed as the integer value; it is never
    // dereferenced by SQLSetEnvAttr.
    assert_eq!(
        unsafe {
            SQLSetEnvAttr(
                env,
                SQL_ATTR_OUTPUT_NTS,
                std::ptr::addr_of_mut!(two).cast(),
                0,
            )
        },
        SQL_ERROR
    );
    expect_sqlstate(SQL_HANDLE_ENV, env, "HY024", "OUTPUT_NTS pointer value");

    assert_eq!(get_output_nts(env), (SQL_SUCCESS, OUTPUT_NTS_TRUE));

    assert_eq!(free_handle(SQL_HANDLE_ENV, env), SQL_SUCCESS);
}

#[test]
fn set_env_attr_output_nts_after_connection_is_allowed() {
    let _config = SidecarConfig::new(Path::new(env!("CARGO_BIN_EXE_flex-odbc-mock-sidecar")));
    let env = alloc_env();
    let dbc = alloc_connect(env);

    // The OUTPUT_NTS set is not sequence-gated.
    assert_eq!(
        set_env_attr(env, SQL_ATTR_OUTPUT_NTS, SQL_TRUE as SQLLEN),
        SQL_SUCCESS
    );
    assert_eq!(get_output_nts(env), (SQL_SUCCESS, OUTPUT_NTS_TRUE));

    // The version set keeps its HY010-after-connection gate.
    assert_eq!(
        set_env_attr(env, SQL_ATTR_ODBC_VERSION, SQL_OV_ODBC3 as SQLLEN),
        SQL_ERROR
    );
    expect_sqlstate(
        SQL_HANDLE_ENV,
        env,
        "HY010",
        "ODBC version after a connection",
    );

    assert_eq!(free_handle(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
    assert_eq!(free_handle(SQL_HANDLE_ENV, env), SQL_SUCCESS);
}

#[test]
fn set_env_attr_output_nts_on_host_only_env_succeeds() {
    let _config = DriverConfigFixture::empty();
    let env = alloc_env();

    // No sidecar frame is needed, so the host-only environment accepts TRUE.
    assert_eq!(
        set_env_attr(env, SQL_ATTR_OUTPUT_NTS, SQL_TRUE as SQLLEN),
        SQL_SUCCESS
    );
    assert_eq!(get_output_nts(env), (SQL_SUCCESS, OUTPUT_NTS_TRUE));

    // FALSE remains HYC00 on the host-only path.
    assert_eq!(
        set_env_attr(env, SQL_ATTR_OUTPUT_NTS, SQL_FALSE as SQLLEN),
        SQL_ERROR
    );
    expect_sqlstate(SQL_HANDLE_ENV, env, "HYC00", "host-only OUTPUT_NTS FALSE");

    assert_eq!(free_handle(SQL_HANDLE_ENV, env), SQL_SUCCESS);
}

#[test]
fn set_env_attr_output_nts_invalid_handle() {
    // SAFETY: the null handle is never dereferenced.
    assert_eq!(
        unsafe {
            SQLSetEnvAttr(
                std::ptr::null_mut(),
                SQL_ATTR_OUTPUT_NTS,
                SQL_TRUE as isize as SQLPOINTER,
                0,
            )
        },
        SQL_INVALID_HANDLE
    );

    let _config = SidecarConfig::new(Path::new(env!("CARGO_BIN_EXE_flex-odbc-mock-sidecar")));
    let env = alloc_env();
    let dbc = alloc_connect(env);

    // A DBC token is not an environment handle.
    assert_eq!(
        unsafe { SQLSetEnvAttr(dbc, SQL_ATTR_OUTPUT_NTS, SQL_TRUE as isize as SQLPOINTER, 0,) },
        SQL_INVALID_HANDLE
    );

    let stale = alloc_env();
    assert_eq!(free_handle(SQL_HANDLE_ENV, stale), SQL_SUCCESS);
    assert_eq!(
        unsafe {
            SQLSetEnvAttr(
                stale,
                SQL_ATTR_OUTPUT_NTS,
                SQL_TRUE as isize as SQLPOINTER,
                0,
            )
        },
        SQL_INVALID_HANDLE
    );

    assert_eq!(free_handle(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
    assert_eq!(free_handle(SQL_HANDLE_ENV, env), SQL_SUCCESS);
}

#[test]
fn set_env_attr_cp_match_is_hyc00() {
    let _config = SidecarConfig::new(Path::new(env!("CARGO_BIN_EXE_flex-odbc-mock-sidecar")));
    let env = alloc_env();

    // SQL_ATTR_CP_MATCH is a valid ODBC 3.0 environment attribute the Driver
    // Manager implements; the driver reports the valid-but-unsupported state.
    for value in [
        SQL_CP_STRICT_MATCH as SQLLEN,
        SQL_CP_RELAXED_MATCH as SQLLEN,
    ] {
        assert_eq!(set_env_attr(env, SQL_ATTR_CP_MATCH, value), SQL_ERROR);
        expect_sqlstate(SQL_HANDLE_ENV, env, "HYC00", "CP match");
    }

    // The attribute id is matched before the value: a null ValuePtr is also
    // HYC00, not HY009.
    // SAFETY: a null ValuePtr is the guarded case under test.
    assert_eq!(
        unsafe { SQLSetEnvAttr(env, SQL_ATTR_CP_MATCH, std::ptr::null_mut(), 0) },
        SQL_ERROR
    );
    expect_sqlstate(SQL_HANDLE_ENV, env, "HYC00", "CP match null ValuePtr");

    // No state changes: the getter still reports the fixed OUTPUT_NTS and the
    // default version, and its own CP_MATCH get is HYC00 too.
    assert_eq!(get_output_nts(env), (SQL_SUCCESS, OUTPUT_NTS_TRUE));
    assert_eq!(get_version(env), (SQL_SUCCESS, SQL_OV_ODBC3 as SQLUINTEGER));
    assert_eq!(
        get_uinteger(env, SQL_ATTR_CP_MATCH, 0, std::ptr::null_mut()).0,
        SQL_ERROR
    );
    expect_sqlstate(SQL_HANDLE_ENV, env, "HYC00", "CP match getter");

    assert_eq!(free_handle(SQL_HANDLE_ENV, env), SQL_SUCCESS);
}

#[test]
fn set_env_attr_unknown_attribute_is_hy092() {
    let _config = SidecarConfig::new(Path::new(env!("CARGO_BIN_EXE_flex-odbc-mock-sidecar")));
    let env = alloc_env();

    for attribute in [12_345, SQL_ATTR_ACCESS_MODE, SQL_ATTR_CONNECTION_POOLING] {
        assert_eq!(
            set_env_attr(env, attribute, SQL_TRUE as SQLLEN),
            SQL_ERROR,
            "attribute {attribute}"
        );
        expect_sqlstate(
            SQL_HANDLE_ENV,
            env,
            "HY092",
            "unsupported environment attribute",
        );
    }

    assert_eq!(free_handle(SQL_HANDLE_ENV, env), SQL_SUCCESS);
}

const NULLABLE_QUERY: &[u8] = b"select cast(null as int) as nullable_value where 1 = ?\0";
const NTS: SQLINTEGER = SQL_NTS as SQLINTEGER;
const SQL_C_CHAR: SQLSMALLINT = 1;
const SQL_INTEGER: SQLSMALLINT = 4;

fn connect_dbc(dbc: SQLHDBC) {
    let mut input = b"DSN=mock;\0".to_vec();
    let mut out = [0u8; 128];
    let (connected, _) = driver_connect(dbc, &mut input, &mut out);
    expect_success(connected, "connect");
}

#[test]
fn set_env_attr_after_phase_restores_behavior() {
    let _config = SidecarConfig::new(Path::new(env!("CARGO_BIN_EXE_flex-odbc-mock-sidecar")));
    let env = alloc_env();
    assert_eq!(
        set_env_attr(env, SQL_ATTR_ODBC_VERSION, SQL_OV_ODBC2 as SQLLEN),
        SQL_SUCCESS
    );
    let dbc = alloc_connect(env);
    connect_dbc(dbc);
    let (return_code, stmt) = alloc_handle(SQL_HANDLE_STMT, dbc);
    expect_success(return_code, "alloc STMT");
    let mut query = NULLABLE_QUERY.to_vec();
    assert_eq!(
        prepare(stmt, Some(query.as_mut_slice()), NTS),
        SQL_SUCCESS,
        "prepare: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );
    let mut indicator: SQLLEN = SQL_DATA_AT_EXEC;
    assert_eq!(
        bind_parameter(
            stmt,
            1,
            SQL_PARAM_INPUT,
            SQL_C_CHAR,
            SQL_INTEGER,
            0,
            0,
            std::ptr::null_mut(),
            0,
            &mut indicator,
        ),
        SQL_SUCCESS
    );
    assert_eq!(
        execute(stmt),
        SQL_NEED_DATA,
        "execute: {}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );

    // During the phase every set is HY010 and stores no state.
    for (attribute, value) in [
        (SQL_ATTR_ODBC_VERSION, SQL_OV_ODBC3 as SQLLEN),
        (SQL_ATTR_OUTPUT_NTS, SQL_TRUE as SQLLEN),
        (SQL_ATTR_CP_MATCH, SQL_CP_STRICT_MATCH as SQLLEN),
        (12_345, SQL_TRUE as SQLLEN),
    ] {
        assert_eq!(
            set_env_attr(env, attribute, value),
            SQL_ERROR,
            "attribute {attribute}"
        );
        expect_sqlstate(SQL_HANDLE_ENV, env, "HY010", "phase gate");
    }
    assert_eq!(get_version(env), (SQL_SUCCESS, SQL_OV_ODBC2 as SQLUINTEGER));
    assert_eq!(get_output_nts(env), (SQL_SUCCESS, OUTPUT_NTS_TRUE));

    // Finish the sequence.
    let (return_code, _token) = param_data(stmt);
    assert_eq!(return_code, SQL_NEED_DATA);
    assert_eq!(put_data(stmt, Some(b"1"), 1), SQL_SUCCESS);
    let (return_code, _token) = param_data(stmt);
    assert_eq!(
        return_code,
        SQL_SUCCESS,
        "{}",
        diagnostics(SQL_HANDLE_STMT, stmt)
    );

    // The existing setter behavior returns.
    assert_eq!(
        set_env_attr(env, SQL_ATTR_OUTPUT_NTS, SQL_TRUE as SQLLEN),
        SQL_SUCCESS
    );
    assert_eq!(
        set_env_attr(env, SQL_ATTR_CP_MATCH, SQL_CP_STRICT_MATCH as SQLLEN),
        SQL_ERROR
    );
    expect_sqlstate(SQL_HANDLE_ENV, env, "HYC00", "cp match after phase");
    assert_eq!(set_env_attr(env, 12_345, SQL_TRUE as SQLLEN), SQL_ERROR);
    expect_sqlstate(
        SQL_HANDLE_ENV,
        env,
        "HY092",
        "unknown attribute after phase",
    );
    assert_eq!(
        set_env_attr(env, SQL_ATTR_ODBC_VERSION, SQL_OV_ODBC3 as SQLLEN),
        SQL_ERROR
    );
    expect_sqlstate(SQL_HANDLE_ENV, env, "HY010", "version after connection");
    assert_eq!(get_version(env), (SQL_SUCCESS, SQL_OV_ODBC2 as SQLUINTEGER));
    assert_eq!(get_output_nts(env), (SQL_SUCCESS, OUTPUT_NTS_TRUE));

    expect_success(free_handle(SQL_HANDLE_STMT, stmt), "free STMT");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc), "free DBC");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "free ENV");
}
