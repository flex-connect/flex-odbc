//! ABI: OAuth2 connect wiring through the real `flex_odbc.dll`.
//!
//! The ABI tier cannot install the SDK's scripted HTTP or browser seams, so
//! these cases use only explicit connection-string configuration. Build the
//! driver and the mock sidecar first (`scripts/test.ps1` does both). Override
//! the DLL location with `FLEX_ODBC_DLL`.

#![allow(non_snake_case)]

use std::ffi::c_void;
use std::path::{Path, PathBuf};

use flex_odbc_test_support::{DriverConfigFixture, EnvGuard};
use libloading::{Library, Symbol};

type SqlReturn = i16;
type SqlHandle = *mut c_void;

type AllocHandleFn = unsafe extern "system" fn(i16, SqlHandle, *mut SqlHandle) -> SqlReturn;
type FreeHandleFn = unsafe extern "system" fn(i16, SqlHandle) -> SqlReturn;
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
type ExecDirectFn = unsafe extern "system" fn(SqlHandle, *mut u8, i32) -> SqlReturn;

const SQL_SUCCESS: SqlReturn = 0;
const SQL_ERROR: SqlReturn = -1;
const SQL_HANDLE_ENV: i16 = 1;
const SQL_HANDLE_DBC: i16 = 2;
const SQL_HANDLE_STMT: i16 = 3;
const SQL_NTS: i16 = -3;
const SQL_DRIVER_NOPROMPT: u16 = 0;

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
fn with_mock(mode: &str, body: impl FnOnce(&Library)) {
    with_mock_env(mode, &[], body);
}

/// Run `body` with the mock sidecar configured with extra environment values.
fn with_mock_env(mode: &str, extra: &[(&'static str, &str)], body: impl FnOnce(&Library)) {
    let mock = mock_sidecar_path();
    assert!(
        mock.is_file(),
        "mock sidecar is not built at {}; run `cargo build -p flex-odbc-test-harness`",
        mock.display()
    );

    let _config = DriverConfigFixture::with_sidecar(mock.as_path());
    let env = EnvGuard::new();
    env.set("MOCK_SIDECAR_MODE", mode);
    for &(name, value) in extra {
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

fn diag_state(library: &Library, handle_type: i16, handle: SqlHandle) -> String {
    let get: Symbol<GetDiagRecFn> = unsafe { library.get(b"SQLGetDiagRec\0") }.expect("get diag");
    let mut state = [0u8; 6];
    let mut native: i32 = 0;
    // SAFETY: the buffers are sized and the handle is live.
    let return_code = unsafe {
        get(
            handle_type,
            handle,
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
fn oauth2_noprompt_without_a_token_reports_28000_via_diag_rec() {
    with_mock("auth-both", |library| {
        let handles = alloc_pair(library);
        // Both endpoints are explicit, so no discovery or network request is
        // attempted; NOPROMPT refuses the interactive authorization-code flow.
        let connection_string = "OAuth2ClientId=abi-noprompt;\
             OAuth2AuthorizationEndpoint=https://abi.invalid/authorize;\
             OAuth2TokenEndpoint=https://abi.invalid/token";
        assert_eq!(
            driver_connect(library, handles.dbc, connection_string),
            SQL_ERROR
        );
        assert_eq!(diag_state(library, SQL_HANDLE_DBC, handles.dbc), "28000");
        free_pair(library, &handles);
    });
}

#[test]
fn oauth2_discovery_network_failure_reports_08001_via_diag_rec() {
    with_mock("auth-both", |library| {
        let handles = alloc_pair(library);
        // No token endpoint, so discovery targets the unreachable issuer.
        let connection_string = "OAuth2Preset=oidc;\
             OAuth2Issuer=https://127.0.0.1:1;\
             OAuth2ClientId=abi-discovery;\
             OAuth2HttpTimeoutMs=500";
        assert_eq!(
            driver_connect(library, handles.dbc, connection_string),
            SQL_ERROR
        );
        assert_eq!(diag_state(library, SQL_HANDLE_DBC, handles.dbc), "08001");
        free_pair(library, &handles);
    });
}

#[test]
fn pre_acquired_access_token_connects_without_network() {
    with_mock("auth-both", |library| {
        let handles = alloc_pair(library);
        assert_eq!(
            driver_connect(
                library,
                handles.dbc,
                "OAuth2AccessToken=abi-pre-acquired-token"
            ),
            SQL_SUCCESS
        );
        free_pair(library, &handles);
    });
}

#[test]
fn oauth2_rejection_without_refresh_capability_is_28000_via_diag_rec() {
    let temp = tempfile::tempdir().expect("tempdir");
    let report = temp.path().join("report.txt");
    let report_text = report.display().to_string();
    with_mock_env(
        "auth-material-only",
        &[
            ("MOCK_SIDECAR_AUTH_LATE_REJECT_SQLSTATE", "28000"),
            ("MOCK_SIDECAR_REPORT", report_text.as_str()),
        ],
        |library| {
            let handles = alloc_pair(library);
            assert_eq!(
                driver_connect(library, handles.dbc, "OAuth2AccessToken=abi-refresh-gate"),
                SQL_SUCCESS
            );

            // SAFETY: the symbols have the ODBC ABI asserted above.
            let alloc: Symbol<AllocHandleFn> =
                unsafe { library.get(b"SQLAllocHandle\0") }.expect("alloc");
            let mut stmt: SqlHandle = std::ptr::null_mut();
            // SAFETY: the output pointer is writable and the connection is live.
            assert_eq!(
                unsafe { alloc(SQL_HANDLE_STMT, handles.dbc, &mut stmt) },
                SQL_SUCCESS
            );
            let exec: Symbol<ExecDirectFn> =
                unsafe { library.get(b"SQLExecDirect\0") }.expect("exec direct");
            let mut text = b"SELECT 1\0".to_vec();
            // SAFETY: the text is NUL-terminated and the statement is live.
            assert_eq!(
                unsafe { exec(stmt, text.as_mut_ptr(), SQL_NTS as i32) },
                SQL_ERROR
            );
            assert_eq!(
                diag_state(library, SQL_HANDLE_STMT, stmt),
                "28000",
                "the capability-gated rejection is surfaced unchanged"
            );

            let recorded = std::fs::read_to_string(&report).unwrap_or_default();
            assert!(
                !recorded.contains("request refresh_auth"),
                "a sidecar without the bit must never receive refresh_auth: {recorded}"
            );

            let free: Symbol<FreeHandleFn> =
                unsafe { library.get(b"SQLFreeHandle\0") }.expect("free");
            assert_eq!(unsafe { free(SQL_HANDLE_STMT, stmt) }, SQL_SUCCESS);
            free_pair(library, &handles);
        },
    );
}
