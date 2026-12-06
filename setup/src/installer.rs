//! Installer error codes and the dynamically resolved `odbccp32.dll` calls.
//!
//! The setup DLL must not import `odbccp32` or `odbc32` at link time: it loads
//! the installer DLL on first use and caches the symbols. When the DLL or a
//! symbol is missing the installer is treated as unavailable, so the mode falls
//! back to `ODBC_BOTH_DSN` and posting an error is a no-op.

/// `ODBC_ERROR_GENERAL_ERR` from `odbcinst.h`; the posting fallback code.
pub const ODBC_ERROR_GENERAL_ERR: u32 = 1;
/// `ODBC_ERROR_INVALID_HWND` from `odbcinst.h`.
pub const ODBC_ERROR_INVALID_HWND: u32 = 3;
/// `ODBC_ERROR_INVALID_KEYWORD_VALUE` from `odbcinst.h`.
pub const ODBC_ERROR_INVALID_KEYWORD_VALUE: u32 = 8;
/// `ODBC_ERROR_INVALID_DSN` from `odbcinst.h`.
pub const ODBC_ERROR_INVALID_DSN: u32 = 9;
/// `ODBC_ERROR_INVALID_NAME` from `odbcinst.h`.
pub const ODBC_ERROR_INVALID_NAME: u32 = 7;
/// `ODBC_ERROR_INVALID_REQUEST_TYPE` from `odbcinst.h`.
pub const ODBC_ERROR_INVALID_REQUEST_TYPE: u32 = 5;
/// `ODBC_ERROR_REQUEST_FAILED` from `odbcinst.h`.
pub const ODBC_ERROR_REQUEST_FAILED: u32 = 11;
/// `ODBC_ERROR_USER_CANCELED` from `odbcinst.h`.
pub const ODBC_ERROR_USER_CANCELED: u32 = 16;
/// `ODBC_ERROR_WRITING_SYSINFO_FAILED` from `odbcinst.h`.
pub const ODBC_ERROR_WRITING_SYSINFO_FAILED: u32 = 19;
/// `ODBC_ERROR_REMOVE_DSN_FAILED` from `odbcinst.h`.
pub const ODBC_ERROR_REMOVE_DSN_FAILED: u32 = 20;
/// `ODBC_ERROR_MAX` (the header names it `ODBC_ERROR_NOTRANINFO`): the last
/// installer-defined code.
pub const ODBC_ERROR_MAX: u32 = 23;
/// The first code after the installer-defined range. The SDK header does not
/// define `ODBC_ERROR_DRIVER_SPECIFIC`; the ConfigDSN reference names it.
pub const ODBC_ERROR_DRIVER_SPECIFIC: u32 = ODBC_ERROR_MAX + 1;

/// `SQLGetConfigMode` through `odbccp32.dll`; `None` when unavailable.
pub fn get_config_mode() -> Option<u16> {
    platform::get_config_mode()
}

/// `SQLPostInstallerError`; a no-op when `odbccp32.dll` is unavailable.
pub fn post_installer_error(code: u32, message: &str) {
    platform::post_installer_error(code, message);
}

#[cfg(windows)]
mod platform {
    use std::ffi::CStr;
    use std::sync::OnceLock;

    use windows_sys::Win32::Foundation::HMODULE;
    use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};

    type GetConfigMode = unsafe extern "system" fn(*mut u16) -> i32;
    type PostInstallerError = unsafe extern "system" fn(u32, *const u8) -> i16;

    struct Api {
        get_config_mode: Option<GetConfigMode>,
        post_installer_error: Option<PostInstallerError>,
    }

    static API: OnceLock<Api> = OnceLock::new();

    fn api() -> &'static Api {
        API.get_or_init(load)
    }

    fn load() -> Api {
        let library: Vec<u16> = "odbccp32.dll\0".encode_utf16().collect();
        // SAFETY: `library` is a NUL-terminated UTF-16 file name. The module
        // handle is kept loaded for the life of the process.
        let module: HMODULE = unsafe { LoadLibraryW(library.as_ptr()) };
        if module.is_null() {
            return Api {
                get_config_mode: None,
                post_installer_error: None,
            };
        }

        Api {
            // SAFETY: the symbol names are static NUL-terminated strings and
            // the signatures match the ODBC installer ABI.
            get_config_mode: unsafe { symbol(module, c"SQLGetConfigMode") },
            // SAFETY: as above.
            post_installer_error: unsafe { symbol(module, c"SQLPostInstallerError") },
        }
    }

    unsafe fn symbol<T>(module: HMODULE, name: &CStr) -> Option<T> {
        // SAFETY: the module is loaded and the name is NUL-terminated.
        let address = unsafe { GetProcAddress(module, name.as_ptr() as *const u8) }?;
        // SAFETY: both are `extern "system"` function pointers; the caller
        // selects the signature for the named symbol.
        Some(unsafe { std::mem::transmute_copy::<_, T>(&address) })
    }

    pub fn get_config_mode() -> Option<u16> {
        let getter = api().get_config_mode?;
        let mut mode: u16 = 0;
        // SAFETY: `SQLGetConfigMode` writes one `UWORD` and returns a BOOL.
        let result = unsafe { getter(&mut mode) };
        (result != 0).then_some(mode)
    }

    pub fn post_installer_error(code: u32, message: &str) {
        let mut text = flex_odbc::platform::encode_ansi(message);
        text.push(0);
        let result = post_code(code, &text);
        if result < 0 {
            // The documented codes 1 through 23 are accepted, but the invented
            // ODBC_ERROR_DRIVER_SPECIFIC (24) is not SDK-defined and the
            // installer queue holds only 8 records. Retry with
            // ODBC_ERROR_GENERAL_ERR so a diagnostic is still retrievable when
            // possible.
            post_code(super::ODBC_ERROR_GENERAL_ERR, &text);
        }
    }

    fn post_code(code: u32, text: &[u8]) -> i16 {
        let Some(post) = api().post_installer_error else {
            return 0;
        };
        // SAFETY: the message is NUL-terminated ANSI text that outlives the
        // call; the installer copies it into its error queue.
        unsafe { post(code, text.as_ptr()) }
    }
}

#[cfg(not(windows))]
mod platform {
    pub fn get_config_mode() -> Option<u16> {
        None
    }

    pub fn post_installer_error(_code: u32, _message: &str) {}
}
