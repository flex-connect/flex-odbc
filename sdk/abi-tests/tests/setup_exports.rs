//! ABI tests for `flex_odbc_setup.dll`.
//!
//! The setup DLL is loaded as an external artifact, so the exports, their
//! signatures, and the installer error post are verified at the C ABI boundary.

// ABI test binaries are test-only; clippy's test allowances do not cover
// helper functions outside `#[test]`, and the DLL calls are raw C ABI.
#![allow(clippy::expect_used, clippy::panic, clippy::undocumented_unsafe_blocks)]
#![allow(clippy::too_many_lines)]

mod common;

use std::ffi::c_void;
use std::path::{Path, PathBuf};

use common::pe_export_names;
use libloading::{Library, Symbol};

use flex_odbc_setup::installer::{
    ODBC_ERROR_GENERAL_ERR, ODBC_ERROR_INVALID_DSN, ODBC_ERROR_INVALID_REQUEST_TYPE,
};

type ConfigDsn = unsafe extern "system" fn(*mut c_void, u16, *const u8, *const u8) -> i32;
type ConfigDsnW = unsafe extern "system" fn(*mut c_void, u16, *const u16, *const u16) -> i32;
type ConfigDriver = unsafe extern "system" fn(
    *mut c_void,
    u16,
    *const u8,
    *const u8,
    *mut u8,
    u16,
    *mut u16,
) -> i32;
type InstallerError = unsafe extern "system" fn(u16, *mut u32, *mut u8, i16, *mut i16) -> i16;

/// Resolve the setup DLL to test.
///
/// `FLEX_ODBC_SETUP_DLL` overrides everything. Otherwise both profiles are
/// searched and the most recently modified candidate wins, so a plain
/// `cargo build -p flex-odbc-setup` is tested instead of a stale release build.
/// Only the direct build artifacts are considered: `target/<profile>/build/`
/// outputs are excluded because feature unification in a dependency build can
/// enable `driver-exports` on the shared rlib and add driver exports to the
/// setup DLL. The chosen file is printed for visibility.
fn dll_path() -> PathBuf {
    if let Some(path) = std::env::var_os("FLEX_ODBC_SETUP_DLL") {
        return PathBuf::from(path);
    }

    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    let target_dir = std::env::var_os("CARGO_TARGET_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| manifest.join("../../target"));

    let mut candidates: Vec<PathBuf> = Vec::new();
    for profile in ["release", "debug"] {
        let candidate = target_dir.join(profile).join("flex_odbc_setup.dll");
        if candidate.is_file() {
            candidates.push(candidate);
        }
    }

    let chosen = candidates
        .into_iter()
        .filter_map(|path| {
            let modified = std::fs::metadata(&path).ok()?.modified().ok()?;
            Some((path, modified))
        })
        .max_by_key(|(_, modified)| *modified)
        .map(|(path, _)| path);

    match chosen {
        Some(path) => {
            eprintln!("setup abi tests: loading {}", path.display());
            path
        }
        None => panic!(
            "flex_odbc_setup.dll not found; run `cargo build -p flex-odbc-setup` or set FLEX_ODBC_SETUP_DLL"
        ),
    }
}

fn library() -> Library {
    let path = dll_path();
    // SAFETY: loading a DLL is inherently unsafe; the tests assert the expected
    // ABI below.
    unsafe { Library::new(&path) }
        .unwrap_or_else(|error| panic!("could not load {}: {error}", path.display()))
}

/// The most recently posted installer error.
///
/// `SQLInstallerError` records are append-only for the process and are not
/// cleared between calls, so record 1 can hold an earlier test's error. Reading
/// until `SQL_NO_DATA` and keeping the last record yields the diagnostic the
/// test just posted, independent of test order.
fn latest_installer_error(installer_error: &Symbol<'_, InstallerError>) -> (i16, u32, Vec<u8>) {
    let mut last = (100i16, 0u32, Vec::new());
    for record in 1..=64u16 {
        let mut code = 0u32;
        let mut message = [0u8; 256];
        let mut length: i16 = 0;
        // SAFETY: every output pointer is valid for the duration of the call.
        let result = unsafe {
            installer_error(
                record,
                &mut code,
                message.as_mut_ptr(),
                message.len() as i16,
                &mut length,
            )
        };
        if result != 0 {
            break;
        }
        let length = usize::try_from(length.max(0))
            .unwrap_or(0)
            .min(message.len());
        last = (result, code, message[..length].to_vec());
    }
    last
}

#[test]
fn loads_config_dsn_and_config_dsnw() {
    let library = library();

    // SAFETY: the symbol is only resolved; its asserted signature is not
    // called by this test.
    let _ansi: Symbol<'_, ConfigDsn> =
        unsafe { library.get(b"ConfigDSN\0") }.expect("ConfigDSN export");
    // SAFETY: as above.
    let _wide: Symbol<'_, ConfigDsnW> =
        unsafe { library.get(b"ConfigDSNW\0") }.expect("ConfigDSNW export");
}

#[test]
fn config_driver_is_not_exported() {
    let library = library();

    // SAFETY: the symbols are only resolved; the asserted `ConfigDriver`
    // signature is never called by this test.
    let ansi: Result<Symbol<'_, ConfigDriver>, _> = unsafe { library.get(b"ConfigDriver\0") };
    assert!(ansi.is_err(), "ConfigDriver must not be exported");
    // SAFETY: as above.
    let wide: Result<Symbol<'_, ConfigDriver>, _> = unsafe { library.get(b"ConfigDriverW\0") };
    assert!(wide.is_err(), "ConfigDriverW must not be exported");

    // SAFETY: the symbols are only resolved; the documented `ConfigDSN`
    // signatures are not called by this test.
    let _config_dsn: Symbol<'_, ConfigDsn> =
        unsafe { library.get(b"ConfigDSN\0") }.expect("ConfigDSN export");
    // SAFETY: as above.
    let _config_dsnw: Symbol<'_, ConfigDsnW> =
        unsafe { library.get(b"ConfigDSNW\0") }.expect("ConfigDSNW export");
}

#[test]
fn invalid_request_posts_an_installer_error() {
    let library = library();
    // SAFETY: the export has the documented `ConfigDSN` signature.
    let config_dsn: Symbol<'_, ConfigDsn> =
        unsafe { library.get(b"ConfigDSN\0") }.expect("ConfigDSN export");

    let driver = b"Sample Driver\0";
    let attributes = [0u8, 0u8];
    // SAFETY: both buffers are NUL-terminated, and a null `HWND` is the
    // documented headless call.
    let result = unsafe {
        config_dsn(
            std::ptr::null_mut(),
            99,
            driver.as_ptr(),
            attributes.as_ptr(),
        )
    };
    assert_eq!(result, 0);

    // SAFETY: loading the system installer DLL and resolving a documented
    // symbol.
    let installer = unsafe { Library::new("odbccp32.dll") }.expect("odbccp32.dll");
    // SAFETY: `SQLInstallerError` has the documented installer ABI.
    let installer_error: Symbol<'_, InstallerError> =
        unsafe { installer.get(b"SQLInstallerError\0") }.expect("SQLInstallerError");

    let (result, code, _) = latest_installer_error(&installer_error);
    assert_eq!(result, 0, "SQLInstallerError did not return SQL_SUCCESS");
    assert_eq!(code, ODBC_ERROR_INVALID_REQUEST_TYPE);
}

#[test]
fn high_code_falls_back_to_general() {
    let library = library();
    // SAFETY: the export has the documented `ConfigDSN` signature.
    let config_dsn: Symbol<'_, ConfigDsn> =
        unsafe { library.get(b"ConfigDSN\0") }.expect("ConfigDSN export");

    let driver = b"Sample Driver\0";
    let attributes = b"DSN=Sales;Prod\0\0";
    // SAFETY: both buffers are NUL-terminated, and a null `HWND` is the
    // documented headless call.
    let result = unsafe {
        config_dsn(
            std::ptr::null_mut(),
            1,
            driver.as_ptr(),
            attributes.as_ptr(),
        )
    };
    assert_eq!(result, 0);

    // SAFETY: loading the system installer DLL and resolving a documented
    // symbol.
    let installer = unsafe { Library::new("odbccp32.dll") }.expect("odbccp32.dll");
    // SAFETY: `SQLInstallerError` has the documented installer ABI.
    let installer_error: Symbol<'_, InstallerError> =
        unsafe { installer.get(b"SQLInstallerError\0") }.expect("SQLInstallerError");

    let (result, code, message) = latest_installer_error(&installer_error);
    assert_eq!(result, 0, "SQLInstallerError did not return SQL_SUCCESS");
    assert!(
        code == ODBC_ERROR_INVALID_DSN || code == ODBC_ERROR_GENERAL_ERR,
        "unexpected fallback code {code}"
    );
    assert!(!message.is_empty(), "the installer message is empty");
    assert_ne!(message[0], 0, "the installer message is empty");
}

#[test]
fn setup_dll_exports_exactly_config_dsn_and_config_dsnw() {
    let path = dll_path();
    let bytes = std::fs::read(&path)
        .unwrap_or_else(|error| panic!("could not read {}: {error}", path.display()));
    let mut names = pe_export_names(&bytes).unwrap_or_else(|error| {
        panic!(
            "could not parse the PE exports of {}: {error}",
            path.display()
        )
    });
    names.sort();
    assert_eq!(names, ["ConfigDSN", "ConfigDSNW"]);
    assert_eq!(names.len(), 2, "unexpected setup exports: {names:?}");
}
