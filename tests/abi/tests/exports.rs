//! Proves the real C ABI: loads `flex_odbc.dll` the way an ODBC Driver Manager
//! would and calls the exported symbols through their function pointers.
//!
//! Build the driver first: `cargo build -p flex-odbc` (or run
//! `scripts/test.ps1`). Override the location with `FLEX_ODBC_DLL`.

#![allow(non_snake_case)]

use std::ffi::c_void;
use std::path::{Path, PathBuf};

use libloading::{Library, Symbol};

type SqlReturn = i16;
type SqlHandle = *mut c_void;

type AllocHandleFn = unsafe extern "system" fn(i16, SqlHandle, *mut SqlHandle) -> SqlReturn;
type FreeHandleFn = unsafe extern "system" fn(i16, SqlHandle) -> SqlReturn;

const SQL_HANDLE_ENV: i16 = 1;
const SQL_HANDLE_DBC: i16 = 2;
const SQL_HANDLE_STMT: i16 = 3;
const SQL_SUCCESS: i16 = 0;
const SQL_ERROR: i16 = -1;
const SQL_INVALID_HANDLE: i16 = -2;

const EXPORTED: [&str; 11] = [
    "SQLAllocHandle",
    "SQLFreeHandle",
    "SQLAllocEnv",
    "SQLFreeEnv",
    "SQLAllocConnect",
    "SQLFreeConnect",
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

fn library() -> Library {
    let path = dll_path();
    // SAFETY: loading a DLL is inherently unsafe; the test asserts the expected
    // ABI below.
    unsafe { Library::new(&path) }
        .unwrap_or_else(|error| panic!("could not load {}: {error}", path.display()))
}

#[test]
fn exports_all_eleven_entrypoints() {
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
fn allocates_and_frees_handles_through_the_dll() {
    let library = library();

    // SAFETY: symbols resolved with the signatures the driver exports.
    let alloc: Symbol<'_, AllocHandleFn> =
        unsafe { library.get(b"SQLAllocHandle\0") }.expect("SQLAllocHandle");
    // SAFETY: as above.
    let free: Symbol<'_, FreeHandleFn> =
        unsafe { library.get(b"SQLFreeHandle\0") }.expect("SQLFreeHandle");

    let mut env: SqlHandle = std::ptr::null_mut();
    let mut dbc: SqlHandle = std::ptr::null_mut();
    let mut stmt: SqlHandle = std::ptr::null_mut();

    // SAFETY: the driver owns whatever it allocates and we free it below.
    unsafe {
        assert_eq!(
            alloc(SQL_HANDLE_ENV, std::ptr::null_mut(), &mut env),
            SQL_SUCCESS
        );
        assert_eq!(alloc(SQL_HANDLE_DBC, env, &mut dbc), SQL_SUCCESS);
        assert_eq!(alloc(SQL_HANDLE_STMT, dbc, &mut stmt), SQL_SUCCESS);

        assert!(!env.is_null() && !dbc.is_null() && !stmt.is_null());
        assert_ne!(env, dbc);

        // Wrong type is rejected rather than crashing.
        assert_eq!(free(SQL_HANDLE_ENV, stmt), SQL_INVALID_HANDLE);

        // Children must be freed before their parents.
        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_ERROR);
        assert_eq!(free(SQL_HANDLE_STMT, stmt), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_DBC, dbc), SQL_SUCCESS);
        assert_eq!(free(SQL_HANDLE_ENV, env), SQL_SUCCESS);
    }
}
