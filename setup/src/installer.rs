//! Installer error codes and the dynamically resolved `odbccp32.dll` calls.
//!
//! The setup DLL must not import `odbccp32` or `odbc32` at link time: it loads
//! the installer DLL on first use and caches the symbols. When the DLL or a
//! symbol is missing the installer is treated as unavailable, so the mode falls
//! back to `ODBC_BOTH_DSN` and posting an error performs no posts.
//!
//! `SQLPostInstallerError` returns a 16-bit `RETCODE` (`SQLSMALLINT`):
//! `SQL_SUCCESS` is exactly `0`, and `SQL_ERROR`/`SQL_INVALID_HANDLE` are
//! negative. A first post that returns a negative value is retried exactly once
//! with `ODBC_ERROR_GENERAL_ERR` and the same message; the retry result is not
//! inspected.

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
///
/// Posts `code` once. A negative `RETCODE` is retried exactly once with
/// `ODBC_ERROR_GENERAL_ERR` and the same message; `SQL_SUCCESS` (0) posts
/// nothing further.
pub fn post_installer_error(code: u32, message: &str) {
    platform::post_installer_error(code, message);
}

#[cfg(windows)]
mod platform {
    use std::ffi::CStr;
    use std::sync::OnceLock;

    use windows_sys::Win32::Foundation::HMODULE;
    use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};

    pub(super) type GetConfigMode = unsafe extern "system" fn(*mut u16) -> i32;
    /// `SQLPostInstallerError` returns a 16-bit `RETCODE` (`SQLSMALLINT`).
    pub(super) type PostInstallerError = unsafe extern "system" fn(u32, *const u8) -> i16;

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

    pub(super) fn get_config_mode() -> Option<u16> {
        config_mode_from(api().get_config_mode)
    }

    /// Runs the resolved getter. `None` means the installer is unavailable.
    pub(super) fn config_mode_from(getter: Option<GetConfigMode>) -> Option<u16> {
        let getter = getter?;
        let mut mode: u16 = 0;
        // SAFETY: `SQLGetConfigMode` writes one `UWORD` and returns a BOOL.
        let result = unsafe { getter(&mut mode) };
        (result != 0).then_some(mode)
    }

    pub(super) fn post_installer_error(code: u32, message: &str) {
        let mut text = flex_odbc::api::encode_ansi(message);
        text.push(0);
        let post = api().post_installer_error.map(|post| {
            move |code: u32, text: *const u8| {
                // SAFETY: the message is NUL-terminated ANSI text that outlives
                // the call; the installer copies it into its error queue.
                unsafe { post(code, text) }
            }
        });
        post_with(post, code, &text);
    }

    /// Posts `code` once and returns the number of calls made.
    ///
    /// `None` means the installer is unavailable: nothing is posted, which is
    /// distinct from a resolved symbol returning `SQL_SUCCESS` (0). A first post
    /// that returns a negative `RETCODE` is retried once with
    /// `ODBC_ERROR_GENERAL_ERR` and the same message bytes; the retry result is
    /// not inspected, so there are at most two calls.
    pub(super) fn post_with<F>(post: Option<F>, code: u32, text: &[u8]) -> u32
    where
        F: FnMut(u32, *const u8) -> i16,
    {
        let Some(mut post) = post else {
            return 0;
        };
        if post(code, text.as_ptr()) >= 0 {
            return 1;
        }
        // The documented codes 1 through 23 are accepted, but the invented
        // ODBC_ERROR_DRIVER_SPECIFIC (24) is not SDK-defined and the installer
        // queue holds only 8 records. A negative RETCODE means the code was
        // rejected; retry once with ODBC_ERROR_GENERAL_ERR so a diagnostic is
        // still retrievable when possible.
        post(super::ODBC_ERROR_GENERAL_ERR, text.as_ptr());
        2
    }
}

#[cfg(not(windows))]
mod platform {
    pub fn get_config_mode() -> Option<u16> {
        None
    }

    pub fn post_installer_error(_code: u32, _message: &str) {}
}

#[cfg(all(test, windows))]
mod tests {
    use std::ffi::CStr;

    use super::platform::{GetConfigMode, PostInstallerError, config_mode_from, post_with};
    use super::{ODBC_ERROR_DRIVER_SPECIFIC, ODBC_ERROR_GENERAL_ERR};

    /// A fake post that records every `(code, message)` and returns the
    /// scripted `RETCODE`s in order, defaulting to `SQL_SUCCESS` past the script.
    fn recorder<'a>(
        calls: &'a mut Vec<(u32, Vec<u8>)>,
        results: &'a [i16],
    ) -> impl FnMut(u32, *const u8) -> i16 + 'a {
        let mut next = 0;
        move |code, text| {
            // SAFETY: the tests pass NUL-terminated message bytes.
            let message = unsafe { CStr::from_ptr(text.cast()) }
                .to_bytes_with_nul()
                .to_vec();
            calls.push((code, message));
            let result = results.get(next).copied().unwrap_or(0);
            next += 1;
            result
        }
    }

    fn codes(calls: &[(u32, Vec<u8>)]) -> Vec<u32> {
        calls.iter().map(|(code, _)| *code).collect()
    }

    #[test]
    fn post_installer_error_retries_on_sql_error() {
        let mut calls = Vec::new();
        let post = recorder(&mut calls, &[-1, 0]);
        let count = post_with(Some(post), ODBC_ERROR_DRIVER_SPECIFIC, b"failure\0");

        assert_eq!(count, 2);
        assert_eq!(
            codes(&calls),
            [ODBC_ERROR_DRIVER_SPECIFIC, ODBC_ERROR_GENERAL_ERR]
        );
        assert_eq!(calls[0].1, calls[1].1);

        // `SQL_INVALID_HANDLE` (-2) takes the same failure branch.
        let mut calls = Vec::new();
        let post = recorder(&mut calls, &[-2, 0]);
        let count = post_with(Some(post), ODBC_ERROR_DRIVER_SPECIFIC, b"failure\0");
        assert_eq!(count, 2);
        assert_eq!(
            codes(&calls),
            [ODBC_ERROR_DRIVER_SPECIFIC, ODBC_ERROR_GENERAL_ERR]
        );
    }

    #[test]
    fn post_installer_error_does_not_retry_on_sql_success() {
        let mut calls = Vec::new();
        let post = recorder(&mut calls, &[0]);
        let count = post_with(Some(post), ODBC_ERROR_DRIVER_SPECIFIC, b"failure\0");

        assert_eq!(count, 1);
        assert_eq!(codes(&calls), [ODBC_ERROR_DRIVER_SPECIFIC]);
    }

    #[test]
    fn post_installer_error_retries_once_when_retry_also_fails() {
        let mut calls = Vec::new();
        let post = recorder(&mut calls, &[-1, -1]);
        let count = post_with(Some(post), ODBC_ERROR_DRIVER_SPECIFIC, b"failure\0");

        assert_eq!(count, 2);
        assert_eq!(calls.len(), 2);
        assert_eq!(
            codes(&calls),
            [ODBC_ERROR_DRIVER_SPECIFIC, ODBC_ERROR_GENERAL_ERR]
        );
    }

    #[test]
    fn post_installer_error_unavailable_posts_nothing() {
        let unavailable: Option<fn(u32, *const u8) -> i16> = None;
        assert_eq!(
            post_with(unavailable, ODBC_ERROR_DRIVER_SPECIFIC, b"failure\0"),
            0
        );

        // A resolved symbol that returns `SQL_SUCCESS` is not the unavailable
        // path: it posts once.
        let mut calls = Vec::new();
        let post = recorder(&mut calls, &[0]);
        assert_eq!(
            post_with(Some(post), ODBC_ERROR_DRIVER_SPECIFIC, b"failure\0"),
            1
        );
    }

    #[test]
    fn post_installer_error_posts_accepted_code_once() {
        let mut calls = Vec::new();
        let post = recorder(&mut calls, &[0]);
        let count = post_with(Some(post), 9, b"failure\0");

        assert_eq!(count, 1);
        assert_eq!(codes(&calls), [9]);
    }

    #[test]
    fn post_installer_error_signature_is_16_bit_retcode() {
        unsafe extern "system" fn fake(_code: u32, _text: *const u8) -> i16 {
            0
        }

        // Compile-time pin: the symbol is a 16-bit RETCODE under
        // `extern "system"`.
        let _pinned: PostInstallerError = fake;
    }

    #[test]
    fn post_installer_error_retry_preserves_message() {
        let mut calls = Vec::new();
        let post = recorder(&mut calls, &[-1, -1]);
        post_with(Some(post), ODBC_ERROR_DRIVER_SPECIFIC, b"same text\0");

        assert_eq!(calls.len(), 2);
        assert_eq!(calls[0].1, calls[1].1);
        assert_eq!(calls[0].1, b"same text\0");
        assert_eq!(calls[0].1.last(), Some(&0));
    }

    #[test]
    fn get_config_mode_still_reads_nonzero_as_success() {
        unsafe extern "system" fn mode_two(mode: *mut u16) -> i32 {
            // SAFETY: the caller passes a valid `UWORD` pointer.
            unsafe { *mode = 2 };
            1
        }
        unsafe extern "system" fn mode_failure(mode: *mut u16) -> i32 {
            // SAFETY: the caller passes a valid `UWORD` pointer.
            unsafe { *mode = 1 };
            0
        }

        let getter: Option<GetConfigMode> = Some(mode_two);
        assert_eq!(config_mode_from(getter), Some(2));
        let getter: Option<GetConfigMode> = Some(mode_failure);
        assert_eq!(config_mode_from(getter), None);
        assert_eq!(config_mode_from(None), None);
    }
}
