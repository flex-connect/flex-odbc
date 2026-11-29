//! End-to-end connect/disconnect against a real sidecar process.
//!
//! Runs as a single test because `FLEX_ODBC_CONFIG` and the `MOCK_SIDECAR_*`
//! variables are process-global and are inherited by spawned sidecars.

#![allow(non_snake_case)]

use std::path::{Path, PathBuf};

use flex_odbc::odbc::ffi::*;
use flex_odbc::odbc::*;

const SQL_NTS_LEN: SQLSMALLINT = -3;

fn mock_sidecar_path() -> PathBuf {
    let name = format!("flex-odbc-mock-sidecar{}", std::env::consts::EXE_SUFFIX);

    let mut roots: Vec<PathBuf> = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        roots.extend(exe.ancestors().map(Path::to_path_buf));
    }
    if let Some(dir) = std::env::var_os("CARGO_TARGET_DIR") {
        roots.push(PathBuf::from(dir));
    }
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    roots.push(manifest.join("../target"));

    for root in &roots {
        // Direct hit: target/<profile>/flex-odbc-mock-sidecar.exe
        let candidate = root.join(&name);
        if candidate.is_file() {
            return candidate;
        }
    }

    manifest.join("../target/debug").join(name)
}

#[cfg(windows)]
fn process_exited(pid: u32) -> bool {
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
        // The process no longer exists.
        return true;
    }

    // SAFETY: `handle` is a valid process handle with SYNCHRONIZE access.
    let wait = unsafe { WaitForSingleObject(handle, 0) };
    // SAFETY: `handle` is valid and owned here.
    unsafe { CloseHandle(handle) };
    wait == WAIT_OBJECT_0
}

#[cfg(not(windows))]
fn process_exited(_pid: u32) -> bool {
    true
}

fn expect_success(return_code: SQLRETURN, what: &str) {
    assert!(
        return_code == SQL_SUCCESS || return_code == SQL_SUCCESS_WITH_INFO,
        "{what} returned {return_code} (expected success)"
    );
}

/// First diagnostic record as `SQLSTATE: message`, for assertion messages.
unsafe fn diagnostics(handle_type: SQLSMALLINT, handle: SQLHANDLE) -> String {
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

#[test]
fn connect_disconnect_round_trip() {
    let mock = mock_sidecar_path();
    assert!(
        mock.is_file(),
        "mock sidecar is not built at {}; run `cargo build -p flex-odbc-mock-sidecar`",
        mock.display()
    );

    let temp = tempfile::tempdir().expect("tempdir");
    let report = temp.path().join("report.txt");
    let pidfile = temp.path().join("pid.txt");
    let config = temp.path().join("driver.properties");
    std::fs::write(
        &config,
        format!(
            "implementation.cmd=\"{}\"\nprotocol.type=protobuf\nipc.mode=pipe\n",
            mock.display()
        ),
    )
    .expect("write driver.properties");

    // SAFETY: this is the only test in this binary that touches the environment.
    unsafe {
        std::env::set_var("FLEX_ODBC_CONFIG", &config);
        std::env::set_var("MOCK_SIDECAR_REPORT", &report);
        std::env::set_var("MOCK_SIDECAR_PIDFILE", &pidfile);
        std::env::remove_var("MOCK_SIDECAR_MODE");
    }

    let mut env: SQLHENV = std::ptr::null_mut();
    let mut dbc: SQLHDBC = std::ptr::null_mut();

    // SAFETY: every pointer passed to the driver is valid for the call; handles
    // are freed before the test returns.
    unsafe {
        expect_success(
            SQLAllocHandle(SQL_HANDLE_ENV, std::ptr::null_mut(), &mut env),
            "SQLAllocHandle(ENV)",
        );
        expect_success(
            SQLAllocHandle(SQL_HANDLE_DBC, env, &mut dbc),
            "SQLAllocHandle(DBC)",
        );

        // --- Success path, with SQL_NTS --------------------------------
        let connection_string = b"DSN=mock;UID=user;PWD=secret;\0";
        let expected = "DSN=mock;UID=user;PWD=secret;";
        let mut out = [0u8; 128];
        let mut out_len: SQLSMALLINT = 0;

        let connect_return = SQLDriverConnect(
            dbc,
            std::ptr::null_mut(),
            connection_string.as_ptr() as *mut SQLCHAR,
            SQL_NTS_LEN,
            out.as_mut_ptr(),
            out.len() as SQLSMALLINT,
            &mut out_len,
            SQL_DRIVER_COMPLETE,
        );
        assert_eq!(
            connect_return,
            SQL_SUCCESS,
            "SQLDriverConnect(SQL_NTS) failed: {}",
            diagnostics(SQL_HANDLE_DBC, dbc)
        );

        assert_eq!(out_len as usize, expected.len(), "output length");
        assert_eq!(&out[..expected.len()], expected.as_bytes(), "output string");

        // The mock writes every connection string it receives, which proves the
        // SQL_NTS string was decoded rather than truncated to -3 bytes.
        let reported = std::fs::read_to_string(&report).expect("sidecar report");
        assert!(
            reported.lines().any(|line| line == expected),
            "sidecar did not receive the full connection string: {reported:?}"
        );

        // --- Failure path and diagnostics ------------------------------
        // SAFETY: single-threaded test; the value is inherited by the next spawn.
        std::env::set_var("MOCK_SIDECAR_MODE", "fail");

        let failure = SQLDriverConnect(
            dbc,
            std::ptr::null_mut(),
            connection_string.as_ptr() as *mut SQLCHAR,
            SQL_NTS_LEN,
            out.as_mut_ptr(),
            out.len() as SQLSMALLINT,
            &mut out_len,
            SQL_DRIVER_COMPLETE,
        );
        assert_eq!(failure, SQL_ERROR, "expected the mock failure to surface");

        let mut state = [0u8; 6];
        let mut native_error: SQLINTEGER = 0;
        let mut message = [0u8; 256];
        let mut message_len: SQLSMALLINT = 0;
        expect_success(
            SQLGetDiagRec(
                SQL_HANDLE_DBC,
                dbc,
                1,
                state.as_mut_ptr(),
                &mut native_error,
                message.as_mut_ptr(),
                message.len() as SQLSMALLINT,
                &mut message_len,
            ),
            "SQLGetDiagRec",
        );
        assert_eq!(&state[..5], b"HY000", "SQLSTATE");
        let message_text = std::str::from_utf8(&message[..message_len as usize]).expect("utf-8");
        assert!(
            message_text.contains("mock"),
            "unexpected message: {message_text}"
        );

        // A second record is out of range.
        assert_eq!(
            SQLGetDiagRec(
                SQL_HANDLE_DBC,
                dbc,
                2,
                state.as_mut_ptr(),
                &mut native_error,
                message.as_mut_ptr(),
                message.len() as SQLSMALLINT,
                &mut message_len,
            ),
            SQL_NO_DATA,
            "expected SQL_NO_DATA for an absent diagnostic record"
        );

        // --- SQLConnect builds a DSN and uses the same path --------------
        // SAFETY: single-threaded test.
        std::env::remove_var("MOCK_SIDECAR_MODE");

        let mut server = b"mock\0".to_vec();
        let mut user = b"user\0".to_vec();
        let mut auth = b"secret\0".to_vec();
        expect_success(
            SQLConnect(
                dbc,
                server.as_mut_ptr(),
                SQL_NTS_LEN,
                user.as_mut_ptr(),
                SQL_NTS_LEN,
                auth.as_mut_ptr(),
                SQL_NTS_LEN,
            ),
            "SQLConnect",
        );

        // --- Disconnect and clean kill ----------------------------------
        expect_success(SQLDisconnect(dbc), "SQLDisconnect");

        let pid: u32 = std::fs::read_to_string(&pidfile)
            .expect("sidecar pid file")
            .trim()
            .parse()
            .expect("pid");
        assert!(
            process_exited(pid),
            "sidecar process {pid} is still running after SQLDisconnect"
        );

        // Disconnecting twice is harmless.
        expect_success(SQLDisconnect(dbc), "SQLDisconnect (second)");

        expect_success(SQLFreeHandle(SQL_HANDLE_DBC, dbc), "SQLFreeHandle(DBC)");
        expect_success(SQLFreeHandle(SQL_HANDLE_ENV, env), "SQLFreeHandle(ENV)");

        // --- ODBC 2.x wrappers ------------------------------------------
        let mut legacy_env: SQLHENV = std::ptr::null_mut();
        let mut legacy_dbc: SQLHDBC = std::ptr::null_mut();
        expect_success(SQLAllocEnv(&mut legacy_env), "SQLAllocEnv");
        expect_success(
            SQLAllocConnect(legacy_env, &mut legacy_dbc),
            "SQLAllocConnect",
        );
        expect_success(SQLFreeConnect(legacy_dbc), "SQLFreeConnect");
        expect_success(SQLFreeEnv(legacy_env), "SQLFreeEnv");
    }
}
