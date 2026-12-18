//! The C ABI exports.
//!
//! Both entrypoints scan and decode the installer's pointers within a fixed
//! bound, run the headless request path, and return `TRUE` (1) or `FALSE` (0).
//! A failure posts exactly one installer error. A panic is caught and posted as
//! an `ODBC_ERROR_DRIVER_SPECIFIC` failure; it never unwinds into the installer.

use std::ffi::c_void;
use std::panic::{AssertUnwindSafe, catch_unwind};

use flex_odbc::platform::decode_ansi;

use crate::attributes::{Attributes, MAX_SETUP_STRING_BYTES};
use crate::config_dsn::{ConfigDsnError, config_dsn, request_mode};
use crate::installer::{
    ODBC_ERROR_DRIVER_SPECIFIC, ODBC_ERROR_INVALID_KEYWORD_VALUE, ODBC_ERROR_INVALID_NAME,
    post_installer_error,
};

const PANIC_MESSAGE: &str = "ConfigDSN panicked";

/// `ConfigDSN`: the ANSI setup entrypoint.
///
/// # Safety
///
/// `driver` is null or points to a NUL-terminated ANSI string; `attributes` is
/// null or points to a doubly-NUL-terminated ANSI list. Reads are bounded.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn ConfigDSN(
    hwnd_parent: *mut c_void,
    request: u16,
    driver: *const u8,
    attributes: *const u8,
) -> i32 {
    // SAFETY: the pointers are only read by the bounded scanners below, and
    // the caller guarantees their documented termination.
    let result = catch_unwind(AssertUnwindSafe(|| unsafe {
        run_ansi(hwnd_parent, request, driver, attributes)
    }));
    finish(result)
}

/// `ConfigDSNW`: the wide setup entrypoint.
///
/// # Safety
///
/// `driver` is null or points to a NUL-terminated UTF-16 string; `attributes`
/// is null or points to a doubly-NUL-terminated UTF-16 list. Reads are bounded.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn ConfigDSNW(
    hwnd_parent: *mut c_void,
    request: u16,
    driver: *const u16,
    attributes: *const u16,
) -> i32 {
    // SAFETY: the pointers are only read by the bounded scanners below, and
    // the caller guarantees their documented termination.
    let result = catch_unwind(AssertUnwindSafe(|| unsafe {
        run_wide(hwnd_parent, request, driver, attributes)
    }));
    finish(result)
}

fn finish(result: Result<Result<(), ConfigDsnError>, Box<dyn std::any::Any + Send>>) -> i32 {
    match result {
        Ok(Ok(())) => 1,
        Ok(Err(error)) => {
            post_installer_error(error.installer_code(), error.message());
            0
        }
        Err(_) => {
            post_installer_error(ODBC_ERROR_DRIVER_SPECIFIC, PANIC_MESSAGE);
            0
        }
    }
}

unsafe fn run_ansi(
    hwnd: *mut c_void,
    request: u16,
    driver: *const u8,
    attributes: *const u8,
) -> Result<(), ConfigDsnError> {
    // An unsupported request is rejected before any pointer is read, so a
    // malformed driver or attribute pointer cannot mask the request error.
    request_mode(request)?;
    let hwnd = (!hwnd.is_null()).then_some(hwnd as isize);

    if attributes.is_null() {
        return Err(invalid_attributes("the attribute list pointer is null"));
    }
    // SAFETY: `attributes` is non-null and the scanner stops at the terminated
    // list or the bound.
    let length = unsafe { ansi_list_length(attributes) }
        .ok_or_else(|| invalid_attributes("the attribute list is not doubly null-terminated"))?;
    // SAFETY: the scanner read `length` bytes from this pointer.
    let list = unsafe { std::slice::from_raw_parts(attributes, length) };
    let parsed =
        Attributes::parse_ansi(list).map_err(|error| invalid_attributes(error.to_string()))?;

    // SAFETY: `driver` is the installer's pointer, valid or null, as
    // documented on `ConfigDSN`.
    let driver = unsafe { decode_driver_ansi(driver) }?;
    config_dsn(hwnd, request, driver.as_deref(), &parsed)
}

unsafe fn run_wide(
    hwnd: *mut c_void,
    request: u16,
    driver: *const u16,
    attributes: *const u16,
) -> Result<(), ConfigDsnError> {
    // An unsupported request is rejected before any pointer is read, so a
    // malformed driver or attribute pointer cannot mask the request error.
    request_mode(request)?;
    let hwnd = (!hwnd.is_null()).then_some(hwnd as isize);

    if attributes.is_null() {
        return Err(invalid_attributes("the attribute list pointer is null"));
    }
    // SAFETY: `attributes` is non-null and the scanner stops at the terminated
    // list or the bound.
    let length = unsafe { wide_list_length(attributes) }
        .ok_or_else(|| invalid_attributes("the attribute list is not doubly null-terminated"))?;
    // SAFETY: the scanner read `length` units from this pointer.
    let list = unsafe { std::slice::from_raw_parts(attributes, length) };
    let parsed =
        Attributes::parse_wide(list).map_err(|error| invalid_attributes(error.to_string()))?;

    // SAFETY: `driver` is the installer's pointer, valid or null, as
    // documented on `ConfigDSNW`.
    let driver = unsafe { decode_driver_wide(driver) }?;
    config_dsn(hwnd, request, driver.as_deref(), &parsed)
}

fn invalid_attributes(message: impl Into<String>) -> ConfigDsnError {
    ConfigDsnError::installer_error(ODBC_ERROR_INVALID_KEYWORD_VALUE, message)
}

fn invalid_driver(message: impl Into<String>) -> ConfigDsnError {
    ConfigDsnError::installer_error(ODBC_ERROR_INVALID_NAME, message)
}

unsafe fn ansi_list_length(pointer: *const u8) -> Option<usize> {
    let mut previous_nul = false;
    for index in 0..MAX_SETUP_STRING_BYTES {
        // SAFETY: the caller guarantees a terminated list; this stops at the
        // first double NUL and never reads past `MAX_SETUP_STRING_BYTES`.
        let byte = unsafe { pointer.add(index).read() };
        if byte == 0 {
            if previous_nul {
                return Some(index + 1);
            }
            previous_nul = true;
        } else {
            previous_nul = false;
        }
    }
    None
}

unsafe fn wide_list_length(pointer: *const u16) -> Option<usize> {
    let mut previous_nul = false;
    for index in 0..MAX_SETUP_STRING_BYTES / 2 {
        // SAFETY: the caller guarantees a terminated list; this stops at the
        // first double NUL and never reads past the bound.
        let unit = unsafe { pointer.add(index).read() };
        if unit == 0 {
            if previous_nul {
                return Some(index + 1);
            }
            previous_nul = true;
        } else {
            previous_nul = false;
        }
    }
    None
}

unsafe fn ansi_text_length(pointer: *const u8) -> Option<usize> {
    // SAFETY: the caller guarantees a NUL-terminated string; reading stops at
    // the first NUL or the bound.
    (0..MAX_SETUP_STRING_BYTES).find(|&index| unsafe { pointer.add(index).read() } == 0)
}

unsafe fn wide_text_length(pointer: *const u16) -> Option<usize> {
    // SAFETY: the caller guarantees a NUL-terminated string; reading stops at
    // the first NUL or the bound.
    (0..MAX_SETUP_STRING_BYTES / 2).find(|&index| unsafe { pointer.add(index).read() } == 0)
}

/// Decode the ANSI driver name pointer.
///
/// # Safety
///
/// `pointer` must be null or point to a NUL-terminated ANSI string readable up
/// to `MAX_SETUP_STRING_BYTES` bytes.
unsafe fn decode_driver_ansi(pointer: *const u8) -> Result<Option<String>, ConfigDsnError> {
    if pointer.is_null() {
        return Err(invalid_driver("the driver pointer is null"));
    }
    // SAFETY: `pointer` is non-null and the scanner stops at the terminator or
    // the bound.
    let length = unsafe { ansi_text_length(pointer) }
        .ok_or_else(|| invalid_driver("the driver is not null-terminated"))?;
    // SAFETY: the scanner read `length` bytes from this pointer.
    let bytes = unsafe { std::slice::from_raw_parts(pointer, length) };
    Ok(Some(decode_ansi(bytes)))
}

/// Decode the wide driver name pointer.
///
/// # Safety
///
/// `pointer` must be null or point to a NUL-terminated UTF-16 string readable up
/// to `MAX_SETUP_STRING_BYTES / 2` units.
unsafe fn decode_driver_wide(pointer: *const u16) -> Result<Option<String>, ConfigDsnError> {
    if pointer.is_null() {
        return Err(invalid_driver("the driver pointer is null"));
    }
    // SAFETY: `pointer` is non-null and the scanner stops at the terminator or
    // the bound.
    let length = unsafe { wide_text_length(pointer) }
        .ok_or_else(|| invalid_driver("the driver is not null-terminated"))?;
    // SAFETY: the scanner read `length` units from this pointer.
    let units = unsafe { std::slice::from_raw_parts(pointer, length) };
    String::from_utf16(units)
        .map(Some)
        .map_err(|_| invalid_driver("the driver is not valid UTF-16"))
}
