//! Proves the real C ABI: loads `flex_odbc.dll` the way an ODBC Driver Manager
//! would and calls the exported symbols through their function pointers.
//!
//! Build the driver and the mock sidecar first (`scripts/test.ps1` does both).
//! Override the DLL location with `FLEX_ODBC_DLL`.

#![allow(non_snake_case)]

use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use libloading::{Library, Symbol};

type SqlReturn = i16;
type SqlHandle = *mut c_void;

type AllocHandleFn = unsafe extern "system" fn(i16, SqlHandle, *mut SqlHandle) -> SqlReturn;
type FreeHandleFn = unsafe extern "system" fn(i16, SqlHandle) -> SqlReturn;
type SetEnvAttrFn = unsafe extern "system" fn(SqlHandle, i32, *mut c_void, i32) -> SqlReturn;
type DriverConnectFn = unsafe extern "system" fn(
    SqlHandle,
    *mut c_void,
    *mut u8,
    i16,
    *mut u8,
    i16,
    *mut i16,
    u16,
) -> SqlReturn;
type DisconnectFn = unsafe extern "system" fn(SqlHandle) -> SqlReturn;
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

const SQL_HANDLE_ENV: i16 = 1;
const SQL_HANDLE_DBC: i16 = 2;
const SQL_HANDLE_STMT: i16 = 3;
const SQL_ATTR_ODBC_VERSION: i32 = 200;
const SQL_NTS: i16 = -3;
const SQL_DRIVER_NOPROMPT: u16 = 0;
const SQL_SUCCESS: i16 = 0;
const SQL_ERROR: i16 = -1;
const SQL_INVALID_HANDLE: i16 = -2;

/// Environment variables are process-global; serialize the tests that set them.
static ENV_LOCK: Mutex<()> = Mutex::new(());

const SIDECAR_COMMANDS_ENV: &str = "FLEX_ODBC_CONFORMANCE_SIDECARS";

fn configured_sidecar_commands() -> Vec<String> {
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

const EXPORTED: [&str; 12] = [
    "SQLAllocHandle",
    "SQLFreeHandle",
    "SQLAllocEnv",
    "SQLFreeEnv",
    "SQLAllocConnect",
    "SQLFreeConnect",
    "SQLSetEnvAttr",
    "SQLConnect",
    "SQLDriverConnect",
    "SQLDisconnect",
    "SQLGetDiagRec",
    "SQLGetDiagField",
];

fn dll_path() -> PathBuf {
    if let Some(path) = std::env::var_os("FLEX_ODBC_DLL") {
        return PathBuf::from(path);
    }

    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    let target_dir = std::env::var_os("CARGO_TARGET_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| manifest.join("../../target"));

    for profile in ["release", "debug"] {
        let candidate = target_dir.join(profile).join("flex_odbc.dll");
        if candidate.is_file() {
            return candidate;
        }

        // Some toolchains place final artifacts in the build-script output dir.
        let build_dir = target_dir.join(profile).join("build").join("flex-odbc");
        if let Ok(entries) = std::fs::read_dir(&build_dir) {
            for entry in entries.flatten() {
                let candidate = entry.path().join("out").join("flex_odbc.dll");
                if candidate.is_file() {
                    return candidate;
                }
            }
        }
    }

    panic!("flex_odbc.dll not found; run `cargo build -p flex-odbc` or set FLEX_ODBC_DLL");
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

#[test]
fn exports_all_twelve_entrypoints() {
    let library = library();

    for name in EXPORTED {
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
fn allocates_sets_env_attr_and_frees_through_the_dll() {
    let _env_guard = ENV_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let mock = mock_sidecar_path();
    assert!(
        mock.is_file(),
        "mock sidecar is not built at {}; run `cargo build -p flex-odbc-mock-sidecar`",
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

    // SAFETY: the export-table test does not touch the environment, so this is
    // the only test in this binary that sets it.
    unsafe { std::env::set_var("FLEX_ODBC_CONFIG", &config) };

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
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut stmt), SQL_SUCCESS);

        assert!(!dbc.is_null() && !stmt.is_null());
        assert_ne!(env, dbc);

        // Wrong type is rejected rather than crashing.
        assert_eq!(free(SQL_HANDLE_ENV, stmt), SQL_INVALID_HANDLE);

        // Children must be freed before their parents.
        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_ERROR);
        assert_eq!(free(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }

    // SAFETY: cleanup matches the set above.
    unsafe { std::env::remove_var("FLEX_ODBC_CONFIG") };
}

#[test]
fn connects_through_the_dll_to_configured_sidecars() {
    let _env_guard = ENV_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let commands = configured_sidecar_commands();
    if commands.is_empty() {
        eprintln!("no external sidecars configured; set {SIDECAR_COMMANDS_ENV}");
        return;
    }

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

    for command in commands {
        let temp = tempfile::tempdir().expect("tempdir");
        let config = temp.path().join("driver.properties");
        std::fs::write(
            &config,
            format!("implementation.cmd={command}\nprotocol.type=protobuf\nipc.mode=pipe\n"),
        )
        .expect("write driver.properties");

        // SAFETY: serialized by ENV_LOCK; the sidecar inherits this value.
        unsafe { std::env::set_var("FLEX_ODBC_CONFIG", &config) };

        let mut env: SqlHandle = std::ptr::null_mut();
        let mut dbc: SqlHandle = std::ptr::null_mut();
        let mut input = b"DSN=mock;\0".to_vec();
        let mut out = [0u8; 256];
        let mut out_len: i16 = 0;

        // SAFETY: the driver owns what it allocates and we free it below.
        unsafe {
            assert_eq!(
                alloc(SQL_HANDLE_ENV, std::ptr::null_mut(), &mut env),
                SQL_SUCCESS,
                "environment allocation failed for: {command}"
            );
            assert_eq!(
                set_env_attr(env, SQL_ATTR_ODBC_VERSION, 3usize as *mut c_void, 0),
                SQL_SUCCESS,
                "SQLSetEnvAttr failed for: {command}"
            );
            assert_eq!(
                alloc(SQL_HANDLE_DBC, env, &mut dbc),
                SQL_SUCCESS,
                "connection allocation failed for: {command}"
            );
            assert_eq!(
                driver_connect(
                    dbc,
                    std::ptr::null_mut(),
                    input.as_mut_ptr(),
                    SQL_NTS,
                    out.as_mut_ptr(),
                    out.len() as i16,
                    &mut out_len,
                    SQL_DRIVER_NOPROMPT,
                ),
                SQL_SUCCESS,
                "SQLDriverConnect failed for: {command}"
            );
            assert_eq!(out_len, 9, "unexpected output length for: {command}");
            assert_eq!(
                disconnect(dbc),
                SQL_SUCCESS,
                "SQLDisconnect failed for: {command}"
            );
            assert_eq!(
                free(SQL_HANDLE_DBC, dbc),
                SQL_SUCCESS,
                "free DBC failed for: {command}"
            );
            assert_eq!(
                free(SQL_HANDLE_ENV, env),
                SQL_SUCCESS,
                "free ENV failed for: {command}"
            );
        }

        // SAFETY: as above.
        unsafe { std::env::remove_var("FLEX_ODBC_CONFIG") };
    }
}
