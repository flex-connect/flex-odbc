//! Shared harness for the host ↔ sidecar conformance tests.
//!
//! Each test binary runs a single test, so the process-global environment
//! variables (`FLEX_ODBC_CONFIG`, `MOCK_SIDECAR_*`) cannot race with another
//! test in the same process.

// The wrappers take ODBC handles as raw pointers and assume the caller passes
// handles obtained from this harness; that contract is what keeps the test code
// free of `unsafe` noise.
#![allow(clippy::not_unsafe_ptr_arg_deref)]

use std::path::{Path, PathBuf};

pub use flex_odbc::odbc::ffi::*;
pub use flex_odbc::odbc::*;
use flex_odbc::platform::{decode_ansi, encode_ansi};

pub const SQL_NTS_LEN: SQLSMALLINT = -3;

/// The workspace `target` directory.
pub fn target_dir() -> PathBuf {
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    std::env::var_os("CARGO_TARGET_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| manifest.join("../target"))
}

/// Locate a built sidecar binary in `target/debug` or `target/release`.
pub fn sidecar_path(name: &str) -> PathBuf {
    let executable = format!("{name}{}", std::env::consts::EXE_SUFFIX);
    for profile in ["debug", "release"] {
        let candidate = target_dir().join(profile).join(&executable);
        if candidate.is_file() {
            return candidate;
        }
    }
    panic!(
        "{executable} was not built; build the sidecar package before running the conformance tests"
    );
}

pub fn mock_sidecar_path() -> PathBuf {
    sidecar_path("flex-odbc-mock-sidecar")
}

/// Environment variable holding newline-separated sidecar command lines for
/// cross-implementation conformance tests.
pub const SIDECAR_COMMANDS_ENV: &str = "FLEX_ODBC_CONFORMANCE_SIDECARS";

/// Read the external sidecar commands configured for this test run.
pub fn configured_sidecar_commands() -> Vec<String> {
    std::env::var(SIDECAR_COMMANDS_ENV)
        .ok()
        .map(|value| {
            value
                .lines()
                .map(str::trim)
                .filter(|line| !line.is_empty())
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default()
}

/// A temporary `driver.properties` plus the mock's report/pid files.
pub struct SidecarConfig {
    _temp: tempfile::TempDir,
    pub config: PathBuf,
    pub report: PathBuf,
    pub pidfile: PathBuf,
}

impl SidecarConfig {
    pub fn new(executable: &Path) -> Self {
        Self::from_command(&format!("\"{}\"", executable.display()))
    }

    /// Use a full command line as `implementation.cmd`.
    ///
    /// This allows sidecars that are launched through a runtime, such as
    /// `java -jar …` or `dotnet … CSharpSidecar.dll`.
    pub fn from_command(command: &str) -> Self {
        let temp = tempfile::tempdir().expect("tempdir");
        let config = temp.path().join("driver.properties");
        std::fs::write(
            &config,
            format!("implementation.cmd={command}\nprotocol.type=protobuf\nipc.mode=pipe\n"),
        )
        .expect("write driver.properties");

        let report = temp.path().join("report.txt");
        let pidfile = temp.path().join("pid.txt");

        // SAFETY: each conformance test binary runs a single test, and spawned
        // sidecars inherit these variables. The mock ignores the report/pid
        // variables if it does not write them.
        unsafe {
            std::env::set_var("FLEX_ODBC_CONFIG", &config);
            std::env::set_var("MOCK_SIDECAR_REPORT", &report);
            std::env::set_var("MOCK_SIDECAR_PIDFILE", &pidfile);
            std::env::remove_var("MOCK_SIDECAR_MODE");
            std::env::remove_var("MOCK_SIDECAR_SQLSTATE");
            std::env::remove_var("MOCK_SIDECAR_MESSAGE");
        }

        Self {
            _temp: temp,
            config,
            report,
            pidfile,
        }
    }

    pub fn set_mode(&self, mode: &str) {
        // SAFETY: as above.
        unsafe { std::env::set_var("MOCK_SIDECAR_MODE", mode) };
    }

    pub fn clear_mode(&self) {
        // SAFETY: as above.
        unsafe { std::env::remove_var("MOCK_SIDECAR_MODE") };
    }

    pub fn read_pid(&self) -> u32 {
        std::fs::read_to_string(&self.pidfile)
            .expect("sidecar pid file")
            .trim()
            .parse()
            .expect("pid")
    }

    pub fn reported(&self) -> String {
        std::fs::read_to_string(&self.report).unwrap_or_default()
    }
}

/// How much of the mock's behavior a scenario can observe.
#[derive(Clone, Copy)]
pub struct Expectations {
    pub report: bool,
    pub pidfile: bool,
}

// -------------------------------------------------------------------------
// ODBC wrappers
// -------------------------------------------------------------------------

pub fn try_alloc_env() -> (SQLRETURN, SQLHENV) {
    let mut env: SQLHENV = std::ptr::null_mut();
    // SAFETY: the output pointer is valid; on failure the handle is null.
    let return_code = unsafe { SQLAllocHandle(SQL_HANDLE_ENV, std::ptr::null_mut(), &mut env) };
    (return_code, env)
}

pub fn alloc_env() -> SQLHENV {
    let (return_code, env) = try_alloc_env();
    assert_eq!(
        return_code, SQL_SUCCESS,
        "SQLAllocHandle(ENV) failed; is the sidecar built and configured?"
    );
    assert!(!env.is_null());
    env
}

pub fn try_alloc_dbc(env: SQLHENV) -> (SQLRETURN, SQLHDBC) {
    let mut dbc: SQLHDBC = std::ptr::null_mut();
    // SAFETY: the environment handle is live and the output pointer is valid.
    let return_code = unsafe { SQLAllocHandle(SQL_HANDLE_DBC, env, &mut dbc) };
    (return_code, dbc)
}

pub fn alloc_dbc(env: SQLHENV) -> SQLHDBC {
    let (return_code, dbc) = try_alloc_dbc(env);
    assert_eq!(return_code, SQL_SUCCESS, "SQLAllocHandle(DBC) failed");
    assert!(!dbc.is_null());
    dbc
}

pub fn set_env_attr(env: SQLHENV) -> SQLRETURN {
    // SAFETY: the handle is live and ValuePtr is the integer value itself.
    unsafe {
        SQLSetEnvAttr(
            env,
            SQL_ATTR_ODBC_VERSION,
            SQL_OV_ODBC3 as isize as SQLPOINTER,
            0,
        )
    }
}

pub fn driver_connect(dbc: SQLHDBC, input: &mut [u8], out: &mut [u8]) -> (SQLRETURN, SQLSMALLINT) {
    let mut out_len: SQLSMALLINT = 0;
    // SAFETY: input is NUL-terminated and out is writable for its length.
    let return_code = unsafe {
        SQLDriverConnect(
            dbc,
            std::ptr::null_mut(),
            input.as_mut_ptr(),
            SQL_NTS_LEN,
            out.as_mut_ptr(),
            out.len() as SQLSMALLINT,
            &mut out_len,
            SQL_DRIVER_NOPROMPT,
        )
    };
    (return_code, out_len)
}

pub fn sql_connect(dbc: SQLHDBC, server: &mut [u8], user: &mut [u8], auth: &mut [u8]) -> SQLRETURN {
    // SAFETY: all buffers are NUL-terminated.
    unsafe {
        SQLConnect(
            dbc,
            server.as_mut_ptr(),
            SQL_NTS_LEN,
            user.as_mut_ptr(),
            SQL_NTS_LEN,
            auth.as_mut_ptr(),
            SQL_NTS_LEN,
        )
    }
}

pub fn sql_connect_empty_dsn(dbc: SQLHDBC) -> SQLRETURN {
    let mut empty = b"\0".to_vec();
    // SAFETY: the DSN is NUL-terminated; null user/auth are tolerated.
    unsafe {
        SQLConnect(
            dbc,
            empty.as_mut_ptr(),
            SQL_NTS_LEN,
            std::ptr::null_mut(),
            0,
            std::ptr::null_mut(),
            0,
        )
    }
}

pub fn disconnect(dbc: SQLHDBC) -> SQLRETURN {
    // SAFETY: the handle is live.
    unsafe { SQLDisconnect(dbc) }
}

pub fn free_handle(handle_type: SQLSMALLINT, handle: SQLHANDLE) -> SQLRETURN {
    // SAFETY: the handle is live.
    unsafe { SQLFreeHandle(handle_type, handle) }
}

pub fn alloc_env_legacy() -> SQLHENV {
    let mut env: SQLHENV = std::ptr::null_mut();
    // SAFETY: the output pointer is valid.
    let return_code = unsafe { SQLAllocEnv(&mut env) };
    assert_eq!(return_code, SQL_SUCCESS, "SQLAllocEnv failed");
    env
}

pub fn alloc_connect_legacy(env: SQLHENV) -> SQLHDBC {
    let mut dbc: SQLHDBC = std::ptr::null_mut();
    // SAFETY: the environment handle is live and the output pointer is valid.
    let return_code = unsafe { SQLAllocConnect(env, &mut dbc) };
    assert_eq!(return_code, SQL_SUCCESS, "SQLAllocConnect failed");
    dbc
}

pub fn free_connect_legacy(dbc: SQLHDBC) -> SQLRETURN {
    // SAFETY: the handle is live.
    unsafe { SQLFreeConnect(dbc) }
}

pub fn free_env_legacy(env: SQLHENV) -> SQLRETURN {
    // SAFETY: the handle is live.
    unsafe { SQLFreeEnv(env) }
}

/// First diagnostic record as `SQLSTATE: message`.
pub fn diagnostics(handle_type: SQLSMALLINT, handle: SQLHANDLE) -> String {
    let mut state = [0u8; 6];
    let mut native_error: SQLINTEGER = 0;
    let mut message = [0u8; 512];
    let mut length: SQLSMALLINT = 0;

    // SAFETY: buffers are sized for the call.
    let return_code = unsafe {
        SQLGetDiagRec(
            handle_type,
            handle,
            1,
            state.as_mut_ptr(),
            &mut native_error,
            message.as_mut_ptr(),
            message.len() as SQLSMALLINT,
            &mut length,
        )
    };
    if return_code != SQL_SUCCESS {
        return format!("no diagnostic record (SQLGetDiagRec returned {return_code})");
    }
    format!(
        "{}: {}",
        String::from_utf8_lossy(&state[..5]),
        String::from_utf8_lossy(&message[..length as usize])
    )
}

pub fn diag_record_return(
    handle_type: SQLSMALLINT,
    handle: SQLHANDLE,
    record: SQLSMALLINT,
) -> SQLRETURN {
    // SAFETY: null output buffers are allowed here because the call fails or
    // reports exhaustion before writing.
    unsafe {
        SQLGetDiagRec(
            handle_type,
            handle,
            record,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            0,
            std::ptr::null_mut(),
        )
    }
}

pub fn expect_success(return_code: SQLRETURN, what: &str) {
    assert!(
        return_code == SQL_SUCCESS || return_code == SQL_SUCCESS_WITH_INFO,
        "{what} returned {return_code} (expected success)"
    );
}

pub fn expect_sqlstate(handle_type: SQLSMALLINT, handle: SQLHANDLE, expected: &str, what: &str) {
    let text = diagnostics(handle_type, handle);
    assert!(
        text.starts_with(&format!("{expected}:")),
        "{what}: expected SQLSTATE {expected}, got {text}"
    );
}

#[cfg(windows)]
pub fn process_exited(pid: u32) -> bool {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{
        OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE, WaitForSingleObject,
    };

    const WAIT_OBJECT_0: u32 = 0;

    // SAFETY: the pid came from the sidecar's own pid file.
    let handle = unsafe {
        OpenProcess(
            PROCESS_SYNCHRONIZE | PROCESS_QUERY_LIMITED_INFORMATION,
            0,
            pid,
        )
    };
    if handle.is_null() {
        return true;
    }

    // SAFETY: `handle` is a valid process handle with SYNCHRONIZE access.
    let wait = unsafe { WaitForSingleObject(handle, 0) };
    // SAFETY: `handle` is valid and owned here.
    unsafe { CloseHandle(handle) };
    wait == WAIT_OBJECT_0
}

#[cfg(not(windows))]
pub fn process_exited(_pid: u32) -> bool {
    true
}

// -------------------------------------------------------------------------
// Shared lifecycle scenario
// -------------------------------------------------------------------------

/// Exercise the operations every sidecar must implement.
///
/// Allocates an environment (spawning the sidecar), sets the ODBC version,
/// allocates two connections that share the process, connects/disconnects, and
/// frees everything. Sidecar-specific expectations (report file, pid file) are
/// opt-in because the demo sample implements neither.
pub fn run_ok_path(config: &SidecarConfig, expectations: Expectations) {
    let env = alloc_env();
    let pid = if expectations.pidfile {
        Some(config.read_pid())
    } else {
        None
    };

    assert_eq!(set_env_attr(env), SQL_SUCCESS, "SQLSetEnvAttr failed");

    let dbc1 = alloc_dbc(env);
    let dbc2 = alloc_dbc(env);

    let connection_string = b"DSN=mock;UID=user;PWD=secret;\0";
    let expected = "DSN=mock;UID=user;PWD=secret;";
    let mut out = [0u8; 128];

    let mut input = connection_string.to_vec();
    let (first, length) = driver_connect(dbc1, &mut input, &mut out);
    assert_eq!(
        first,
        SQL_SUCCESS,
        "SQLDriverConnect failed: {}",
        diagnostics(SQL_HANDLE_DBC, dbc1)
    );
    assert_eq!(length as usize, expected.len());
    assert_eq!(&out[..expected.len()], expected.as_bytes());

    let mut input = connection_string.to_vec();
    let (second, _) = driver_connect(dbc2, &mut input, &mut out);
    assert_eq!(
        second,
        SQL_SUCCESS,
        "second connection failed: {}",
        diagnostics(SQL_HANDLE_DBC, dbc2)
    );

    if expectations.report {
        let reported = config.reported();
        assert!(
            reported.lines().filter(|line| *line == expected).count() >= 2,
            "the sidecar did not receive both connection strings: {reported:?}"
        );
    }

    if let Some(pid) = pid {
        // Allocating and connecting a second connection must not spawn another
        // sidecar; a new child would overwrite the pid file.
        assert_eq!(
            config.read_pid(),
            pid,
            "a second sidecar was spawned for the same environment"
        );
    }

    // Connecting an already-open connection is an error.
    let mut input = connection_string.to_vec();
    let (reconnect, _) = driver_connect(dbc1, &mut input, &mut out);
    assert_eq!(reconnect, SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_DBC, dbc1, "08002", "reconnect");

    // An environment with live connections cannot be freed.
    assert_eq!(free_handle(SQL_HANDLE_ENV, env), SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_ENV, env, "HY010", "free env with connections");

    // Disconnecting leaves the sidecar process running.
    expect_success(disconnect(dbc2), "SQLDisconnect");
    if let Some(pid) = pid {
        assert!(
            !process_exited(pid),
            "the sidecar exited on SQLDisconnect; it should live until SQLFreeEnv"
        );
    }
    assert_eq!(disconnect(dbc2), SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_DBC, dbc2, "08003", "second disconnect");

    // A too-small output buffer reports truncation.
    let mut small = [0u8; 8];
    let mut input = connection_string.to_vec();
    let (truncated, small_len) = driver_connect(dbc2, &mut input, &mut small);
    assert_eq!(truncated, SQL_SUCCESS_WITH_INFO);
    assert_eq!(small_len as usize, expected.len());
    assert_eq!(&small[..7], &expected.as_bytes()[..7]);
    assert_eq!(small[7], 0);
    expect_sqlstate(SQL_HANDLE_DBC, dbc2, "01004", "truncated output");
    expect_success(disconnect(dbc2), "SQLDisconnect after truncation");

    // Non-ASCII values survive the ANSI/UTF-8 boundary.
    let unicode = "DSN=café;";
    let unicode_bytes = encode_ansi(unicode);
    let expected_unicode = decode_ansi(&unicode_bytes);
    let mut unicode_input = unicode_bytes.clone();
    unicode_input.push(0);
    let mut unicode_out = [0u8; 128];
    let (unicode_return, unicode_len) = driver_connect(dbc2, &mut unicode_input, &mut unicode_out);
    assert_eq!(
        unicode_return,
        SQL_SUCCESS,
        "non-ASCII connect failed: {}",
        diagnostics(SQL_HANDLE_DBC, dbc2)
    );
    assert_eq!(unicode_len as usize, unicode_bytes.len());
    assert_eq!(&unicode_out[..unicode_len as usize], &unicode_bytes[..]);
    if expectations.report {
        let reported = config.reported();
        assert!(
            reported.lines().any(|line| line == expected_unicode),
            "the sidecar did not receive the UTF-8 connection string: expected {expected_unicode:?}, got {reported:?}"
        );
    }
    expect_success(disconnect(dbc2), "SQLDisconnect after non-ASCII");

    // SQLConnect builds a connection string and opens through the same path.
    let mut server = b"mock\0".to_vec();
    let mut user = b"user\0".to_vec();
    let mut auth = b"secret\0".to_vec();
    expect_success(
        sql_connect(dbc2, &mut server, &mut user, &mut auth),
        "SQLConnect",
    );
    expect_success(disconnect(dbc2), "SQLDisconnect after SQLConnect");

    // Empty strings are rejected by the host before sending.
    let mut empty = b"\0".to_vec();
    let (empty_return, _) = driver_connect(dbc2, &mut empty, &mut out);
    assert_eq!(empty_return, SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_DBC, dbc2, "08001", "empty connection string");
    assert_eq!(sql_connect_empty_dsn(dbc2), SQL_ERROR);
    expect_sqlstate(SQL_HANDLE_DBC, dbc2, "IM002", "empty DSN");

    // Freeing the last connection and then the environment reaps the child.
    expect_success(free_handle(SQL_HANDLE_DBC, dbc1), "SQLFreeHandle(DBC 1)");
    expect_success(free_handle(SQL_HANDLE_DBC, dbc2), "SQLFreeHandle(DBC 2)");
    expect_success(free_handle(SQL_HANDLE_ENV, env), "SQLFreeHandle(ENV)");
    if let Some(pid) = pid {
        assert!(
            process_exited(pid),
            "sidecar process {pid} is still running after SQLFreeHandle(ENV)"
        );
    }
}
