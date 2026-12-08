//! ABI: static data-source authentication through the real `flex_odbc.dll`.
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
type ConnectFn =
    unsafe extern "system" fn(SqlHandle, *mut u8, i16, *mut u8, i16, *mut u8, i16) -> SqlReturn;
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

const SQL_SUCCESS: SqlReturn = 0;
const SQL_ERROR: SqlReturn = -1;
const SQL_HANDLE_ENV: i16 = 1;
const SQL_HANDLE_DBC: i16 = 2;
const SQL_NTS: i16 = -3;
const SQL_DRIVER_NOPROMPT: u16 = 0;

static CONFIG_ENV_LOCK: Mutex<()> = Mutex::new(());

fn dll_path() -> PathBuf {
    if let Some(path) = std::env::var_os("FLEX_ODBC_DLL") {
        return PathBuf::from(path);
    }
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    let target_dir = std::env::var_os("CARGO_TARGET_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| manifest.join("../../target"));
    let mut candidates = Vec::new();
    for profile in ["release", "debug"] {
        let candidate = target_dir.join(profile).join("flex_odbc.dll");
        if candidate.is_file() {
            candidates.push(candidate);
        }
    }
    candidates
        .into_iter()
        .filter_map(|path| {
            let modified = std::fs::metadata(&path).ok()?.modified().ok()?;
            Some((path, modified))
        })
        .max_by_key(|(_, modified)| *modified)
        .map(|(path, _)| path)
        .unwrap_or_else(|| {
            panic!("flex_odbc.dll not found; run `cargo build -p flex-odbc` or set FLEX_ODBC_DLL")
        })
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
    // SAFETY: loading a DLL is inherently unsafe; the test asserts the ABI.
    unsafe { Library::new(&path) }
        .unwrap_or_else(|error| panic!("could not load {}: {error}", path.display()))
}

/// Run `body` with the mock sidecar as the configured implementation.
fn with_mock(
    mode: &str,
    extra: &[(&'static str, &str)],
    timeout_ms: Option<u64>,
    body: impl FnOnce(&Library),
) {
    let mock = mock_sidecar_path();
    assert!(
        mock.is_file(),
        "mock sidecar is not built at {}; run `cargo build -p flex-odbc-test-harness`",
        mock.display()
    );

    let temp = tempfile::tempdir().expect("tempdir");
    let config = temp.path().join("driver.properties");
    let timeout = timeout_ms
        .map(|value| format!("ipc.timeout.ms={value}\n"))
        .unwrap_or_default();
    std::fs::write(
        &config,
        format!(
            "implementation.cmd=\"{}\"\nprotocol.type=protobuf\nipc.mode=pipe\n{timeout}",
            mock.display()
        ),
    )
    .expect("write driver.properties");

    let _lock = CONFIG_ENV_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let env = EnvGuard::new();
    env.set("FLEX_ODBC_CONFIG", &config);
    env.set("MOCK_SIDECAR_MODE", mode);
    for (name, value) in extra {
        env.set(name, value);
    }

    let library = library();
    body(&library);
}

struct Handles {
    env: SqlHandle,
    dbc: SqlHandle,
}

fn alloc_pair(library: &Library) -> Handles {
    // SAFETY: the symbols have the ODBC ABI asserted above.
    let alloc: Symbol<AllocHandleFn> = unsafe { library.get(b"SQLAllocHandle\0") }.expect("alloc");
    let mut env: SqlHandle = std::ptr::null_mut();
    // SAFETY: the output pointer is writable and the input is null.
    assert_eq!(
        unsafe { alloc(SQL_HANDLE_ENV, std::ptr::null_mut(), &mut env) },
        SQL_SUCCESS
    );
    let mut dbc: SqlHandle = std::ptr::null_mut();
    // SAFETY: the output pointer is writable and the environment is live.
    assert_eq!(unsafe { alloc(SQL_HANDLE_DBC, env, &mut dbc) }, SQL_SUCCESS);
    Handles { env, dbc }
}

fn free_pair(library: &Library, handles: &Handles) {
    // SAFETY: both handles are live.
    let free: Symbol<FreeHandleFn> = unsafe { library.get(b"SQLFreeHandle\0") }.expect("free");
    assert_eq!(unsafe { free(SQL_HANDLE_DBC, handles.dbc) }, SQL_SUCCESS);
    assert_eq!(unsafe { free(SQL_HANDLE_ENV, handles.env) }, SQL_SUCCESS);
}

fn sql_connect(library: &Library, dbc: SqlHandle, user: &str, password: &str) -> SqlReturn {
    let connect: Symbol<ConnectFn> = unsafe { library.get(b"SQLConnect\0") }.expect("connect");
    let mut server = b"mock\0".to_vec();
    let mut user = user.as_bytes().to_vec();
    user.push(0);
    let mut password = password.as_bytes().to_vec();
    password.push(0);
    // SAFETY: the buffers are NUL-terminated and the handle is live.
    unsafe {
        connect(
            dbc,
            server.as_mut_ptr(),
            SQL_NTS,
            user.as_mut_ptr(),
            SQL_NTS,
            password.as_mut_ptr(),
            SQL_NTS,
        )
    }
}

fn driver_connect(library: &Library, dbc: SqlHandle, text: &str) -> SqlReturn {
    let connect: Symbol<DriverConnectFn> =
        unsafe { library.get(b"SQLDriverConnect\0") }.expect("driver connect");
    let mut input = text.as_bytes().to_vec();
    input.push(0);
    let mut output = [0u8; 256];
    // SAFETY: the input is NUL-terminated and the output is writable.
    unsafe {
        connect(
            dbc,
            std::ptr::null_mut(),
            input.as_mut_ptr(),
            SQL_NTS,
            output.as_mut_ptr(),
            output.len() as i16,
            std::ptr::null_mut(),
            SQL_DRIVER_NOPROMPT,
        )
    }
}

fn diag_state(library: &Library, dbc: SqlHandle) -> String {
    let get: Symbol<GetDiagRecFn> = unsafe { library.get(b"SQLGetDiagRec\0") }.expect("get diag");
    let mut state = [0u8; 6];
    let mut native: i32 = 0;
    // SAFETY: the buffers are sized and the handle is live.
    let return_code = unsafe {
        get(
            SQL_HANDLE_DBC,
            dbc,
            1,
            state.as_mut_ptr(),
            &mut native,
            std::ptr::null_mut(),
            0,
            std::ptr::null_mut(),
        )
    };
    assert_eq!(return_code, SQL_SUCCESS, "no diagnostic record");
    String::from_utf8_lossy(&state[..5]).into_owned()
}

#[test]
fn structured_basic_auth_connects_through_the_dll() {
    with_mock("auth-both", &[], None, |library| {
        let handles = alloc_pair(library);
        assert_eq!(
            sql_connect(library, handles.dbc, "user", "password"),
            SQL_SUCCESS
        );
        free_pair(library, &handles);
    });
}

#[test]
fn sidecar_without_material_bit_reports_im001_via_diag_rec() {
    with_mock("auth-none", &[], None, |library| {
        let handles = alloc_pair(library);
        assert_eq!(
            driver_connect(library, handles.dbc, "DSN=mock;BearerToken=secret"),
            SQL_ERROR
        );
        assert_eq!(diag_state(library, handles.dbc), "IM001");
        free_pair(library, &handles);
    });
}

#[test]
fn sidecar_rejection_reports_28000_via_diag_rec() {
    with_mock("auth-reject", &[], None, |library| {
        let handles = alloc_pair(library);
        assert_eq!(
            sql_connect(library, handles.dbc, "user", "password"),
            SQL_ERROR
        );
        assert_eq!(diag_state(library, handles.dbc), "28000");
        free_pair(library, &handles);
    });
}

#[test]
fn auth_config_success_false_reports_its_sqlstate_via_diag_rec() {
    with_mock(
        "auth-config-fail",
        &[
            ("MOCK_SIDECAR_SQLSTATE", "28000"),
            ("MOCK_SIDECAR_MESSAGE", "auth configuration rejected"),
        ],
        None,
        |library| {
            let handles = alloc_pair(library);
            assert_eq!(
                sql_connect(library, handles.dbc, "user", "password"),
                SQL_ERROR
            );
            assert_eq!(diag_state(library, handles.dbc), "28000");
            free_pair(library, &handles);
        },
    );
}

#[test]
fn auth_config_transport_failure_reports_08001_via_diag_rec() {
    with_mock("auth-config-hang", &[], Some(200), |library| {
        let started = std::time::Instant::now();
        let handles = alloc_pair(library);
        assert_eq!(
            sql_connect(library, handles.dbc, "user", "password"),
            SQL_ERROR
        );
        assert_eq!(diag_state(library, handles.dbc), "08001");
        assert!(started.elapsed() < std::time::Duration::from_secs(2));
        free_pair(library, &handles);
    });
}

#[test]
fn malformed_auth_config_reply_reports_hy000_via_diag_rec() {
    with_mock("auth-config-malformed", &[], None, |library| {
        let handles = alloc_pair(library);
        assert_eq!(
            sql_connect(library, handles.dbc, "user", "password"),
            SQL_ERROR
        );
        assert_eq!(diag_state(library, handles.dbc), "HY000");
        free_pair(library, &handles);
    });
}

#[test]
fn legacy_sidecar_still_connects_with_uid_pwd() {
    with_mock("auth-none", &[], None, |library| {
        let handles = alloc_pair(library);
        assert_eq!(
            sql_connect(library, handles.dbc, "user", "password"),
            SQL_SUCCESS
        );
        free_pair(library, &handles);
    });
}
