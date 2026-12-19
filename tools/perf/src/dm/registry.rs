//! The Driver Manager machine-tag facts: the loaded `odbc32.dll` version and
//! whether the real ODBC keys resolve a DSN to an existing driver DLL.

/// Format a `VS_FIXEDFILEINFO` blob as `major.minor.build.revision`.
///
/// The blob carries `dwSignature` at offset 0, `dwFileVersionMS` at 8, and
/// `dwFileVersionLS` at 12, each little-endian. A short buffer or a wrong
/// signature yields `unknown`.
pub(crate) fn format_file_version(buffer: &[u8]) -> String {
    const SIGNATURE: u32 = 0xFEEF_04BD;
    const MIN_LENGTH: usize = 16;
    if buffer.len() < MIN_LENGTH {
        return "unknown".to_owned();
    }
    let signature = u32::from_le_bytes([buffer[0], buffer[1], buffer[2], buffer[3]]);
    if signature != SIGNATURE {
        return "unknown".to_owned();
    }
    let ms = u32::from_le_bytes([buffer[8], buffer[9], buffer[10], buffer[11]]);
    let ls = u32::from_le_bytes([buffer[12], buffer[13], buffer[14], buffer[15]]);
    format!("{}.{}.{}.{}", ms >> 16, ms & 0xffff, ls >> 16, ls & 0xffff)
}

/// The loaded `odbc32.dll` file version as `a.b.c.d`, or `unknown` when the
/// module, its file, or its fixed file info is unavailable.
#[cfg(windows)]
pub(crate) fn dm_version() -> String {
    use windows_sys::Win32::Storage::FileSystem::{
        GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW,
    };
    use windows_sys::Win32::System::LibraryLoader::{GetModuleFileNameW, GetModuleHandleW};

    let module_name: Vec<u16> = "odbc32.dll\0".encode_utf16().collect();
    // SAFETY: the module name is NUL-terminated UTF-16 and lives through the
    // call; a null return is checked.
    let module = unsafe { GetModuleHandleW(module_name.as_ptr()) };
    if module.is_null() {
        return "unknown".to_owned();
    }

    let mut path = vec![0u16; 32_768];
    // SAFETY: `path` is a writable buffer of `path.len()` UTF-16 units; the
    // returned count excludes the terminator we append below.
    let length = unsafe { GetModuleFileNameW(module, path.as_mut_ptr(), path.len() as u32) };
    if length == 0 || length as usize >= path.len() {
        return "unknown".to_owned();
    }
    path.truncate(length as usize);
    path.push(0);

    // SAFETY: the path is NUL-terminated and lives through the call.
    let size = unsafe { GetFileVersionInfoSizeW(path.as_ptr(), std::ptr::null_mut()) };
    if size == 0 {
        return "unknown".to_owned();
    }
    let mut data = vec![0u8; size as usize];
    // SAFETY: `data` is a writable buffer of `size` bytes, the length the API
    // reported for this file.
    if unsafe { GetFileVersionInfoW(path.as_ptr(), 0, size, data.as_mut_ptr().cast()) } == 0 {
        return "unknown".to_owned();
    }

    let root: Vec<u16> = "\\\0".encode_utf16().collect();
    let mut pointer: *mut core::ffi::c_void = std::ptr::null_mut();
    let mut value_length = 0u32;
    // SAFETY: the version blob and the root string live through the call; the
    // returned pointer addresses `value_length` bytes inside `data`.
    let found = unsafe {
        VerQueryValueW(
            data.as_ptr().cast(),
            root.as_ptr(),
            &mut pointer,
            &mut value_length,
        )
    };
    if found == 0 || pointer.is_null() || value_length < 16 {
        return "unknown".to_owned();
    }
    // SAFETY: `pointer` addresses `value_length` readable bytes inside `data`.
    let info = unsafe { std::slice::from_raw_parts(pointer.cast::<u8>(), value_length as usize) };
    format_file_version(info)
}

/// The loaded `odbc32.dll` file version, or `unknown` off Windows.
#[cfg(not(windows))]
pub(crate) fn dm_version() -> String {
    "unknown".to_owned()
}

/// True when `dsn` resolves through the real ODBC keys to an existing driver
/// DLL. The DSN's `Driver` value may name a driver key whose `Driver` value is
/// a DLL, or an existing DLL path directly.
#[cfg(windows)]
pub(crate) fn driver_registered(dsn: &str) -> bool {
    use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};

    driver_registered_at(
        HKEY_CURRENT_USER,
        "SOFTWARE\\ODBC\\ODBC.INI",
        HKEY_LOCAL_MACHINE,
        "SOFTWARE\\ODBC\\ODBCINST.INI",
        dsn,
    )
}

/// A DSN never resolves off Windows.
#[cfg(not(windows))]
pub(crate) fn driver_registered(_dsn: &str) -> bool {
    false
}

#[cfg(windows)]
fn driver_registered_at(
    ini_hive: windows_sys::Win32::System::Registry::HKEY,
    ini_root: &str,
    installer_hive: windows_sys::Win32::System::Registry::HKEY,
    installer_root: &str,
    dsn: &str,
) -> bool {
    let Some(driver) = read_string(ini_hive, &join(ini_root, dsn), "Driver") else {
        return false;
    };
    if is_existing_dll(&driver) {
        return true;
    }
    read_string(installer_hive, &join(installer_root, &driver), "Driver")
        .is_some_and(|dll| is_existing_dll(&dll))
}

#[cfg(windows)]
fn join(root: &str, name: &str) -> String {
    format!("{root}\\{name}")
}

/// A registered driver value counts only when it is an existing `.dll` file.
#[cfg(windows)]
fn is_existing_dll(value: &str) -> bool {
    let path = std::path::Path::new(value);
    path.is_file()
        && path
            .extension()
            .is_some_and(|extension| extension.eq_ignore_ascii_case("dll"))
}

/// Read a `REG_SZ` value, returning `None` when the key or value is absent.
#[cfg(windows)]
fn read_string(
    hive: windows_sys::Win32::System::Registry::HKEY,
    subkey: &str,
    name: &str,
) -> Option<String> {
    use windows_sys::Win32::System::Registry::{RRF_RT_REG_SZ, RegGetValueW};

    let subkey = wide(subkey);
    let name = wide(name);

    let mut size = 0u32;
    // SAFETY: a null data buffer asks the API for the required byte length.
    let status = unsafe {
        RegGetValueW(
            hive,
            subkey.as_ptr(),
            name.as_ptr(),
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            &mut size,
        )
    };
    if status != 0 || size == 0 {
        return None;
    }

    let mut buffer = vec![0u16; size.div_ceil(2) as usize + 1];
    let mut size = (buffer.len() * 2) as u32;
    // SAFETY: `buffer` is writable for `size` bytes; `size` is reset to it.
    let status = unsafe {
        RegGetValueW(
            hive,
            subkey.as_ptr(),
            name.as_ptr(),
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            buffer.as_mut_ptr().cast(),
            &mut size,
        )
    };
    if status != 0 {
        return None;
    }
    let units = ((size as usize) / 2).min(buffer.len());
    let end = buffer[..units]
        .iter()
        .position(|unit| *unit == 0)
        .unwrap_or(units);
    Some(String::from_utf16_lossy(&buffer[..end]))
}

#[cfg(windows)]
fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dm_version_parser() {
        let mut buffer = vec![0u8; 16];
        buffer[0..4].copy_from_slice(&0xFEEF_04BDu32.to_le_bytes());
        buffer[8..12].copy_from_slice(&0x0001_0002u32.to_le_bytes());
        buffer[12..16].copy_from_slice(&0x0003_0004u32.to_le_bytes());
        assert_eq!(format_file_version(&buffer), "1.2.3.4");

        assert_eq!(format_file_version(&[]), "unknown");
        assert_eq!(format_file_version(&buffer[..8]), "unknown");
        let mut wrong = buffer.clone();
        wrong[0] ^= 0xff;
        assert_eq!(format_file_version(&wrong), "unknown");

        let version = dm_version();
        assert!(!version.is_empty());
        assert!(
            version == "unknown" || version.split('.').count() == 4,
            "unexpected dm_version {version:?}"
        );
    }

    #[cfg(windows)]
    #[test]
    fn driver_registered_lookup() {
        use windows_sys::Win32::System::Registry::HKEY_CURRENT_USER;

        let base = format!(
            "SOFTWARE\\FlexOdbcPerfTests\\{}-{}",
            std::process::id(),
            unique_suffix()
        );
        let ini = format!("{base}\\ODBC.INI");
        let installer = format!("{base}\\ODBCINST.INI");

        let directory = tempfile::tempdir().expect("a temporary directory");
        let driver_dll = directory.path().join("perf_driver.dll");
        let direct_dll = directory.path().join("perf_direct.dll");
        std::fs::write(&driver_dll, b"dll").expect("a temporary driver file");
        std::fs::write(&direct_dll, b"dll").expect("a temporary driver file");
        let missing = directory.path().join("missing.dll");

        let driver_dll = driver_dll.display().to_string();
        let direct_dll = direct_dll.display().to_string();
        let missing = missing.display().to_string();

        set_value(
            HKEY_CURRENT_USER,
            &format!("{ini}\\named-driver"),
            "Driver",
            "Perf Driver",
        );
        set_value(
            HKEY_CURRENT_USER,
            &format!("{installer}\\Perf Driver"),
            "Driver",
            &driver_dll,
        );
        assert!(driver_registered_at(
            HKEY_CURRENT_USER,
            &ini,
            HKEY_CURRENT_USER,
            &installer,
            "named-driver"
        ));

        set_value(
            HKEY_CURRENT_USER,
            &format!("{ini}\\direct-dll"),
            "Driver",
            &direct_dll,
        );
        assert!(driver_registered_at(
            HKEY_CURRENT_USER,
            &ini,
            HKEY_CURRENT_USER,
            &installer,
            "direct-dll"
        ));

        assert!(!driver_registered_at(
            HKEY_CURRENT_USER,
            &ini,
            HKEY_CURRENT_USER,
            &installer,
            "absent-dsn"
        ));

        set_value(
            HKEY_CURRENT_USER,
            &format!("{ini}\\unregistered"),
            "Driver",
            "No Such Driver",
        );
        assert!(!driver_registered_at(
            HKEY_CURRENT_USER,
            &ini,
            HKEY_CURRENT_USER,
            &installer,
            "unregistered"
        ));

        set_value(
            HKEY_CURRENT_USER,
            &format!("{ini}\\missing-file"),
            "Driver",
            &missing,
        );
        assert!(!driver_registered_at(
            HKEY_CURRENT_USER,
            &ini,
            HKEY_CURRENT_USER,
            &installer,
            "missing-file"
        ));

        delete_tree(HKEY_CURRENT_USER, &base);
    }

    #[cfg(windows)]
    fn set_value(
        hive: windows_sys::Win32::System::Registry::HKEY,
        subkey: &str,
        name: &str,
        value: &str,
    ) {
        use windows_sys::Win32::System::Registry::{
            KEY_WRITE, REG_SZ, RegCloseKey, RegCreateKeyExW, RegSetValueExW,
        };

        let subkey = wide(subkey);
        let name = wide(name);
        let data = wide(value);
        let mut key = std::ptr::null_mut();
        // SAFETY: the subkey and name are NUL-terminated and live through the
        // call; `key` is a writable output handle.
        let status = unsafe {
            RegCreateKeyExW(
                hive,
                subkey.as_ptr(),
                0,
                std::ptr::null(),
                0,
                KEY_WRITE,
                std::ptr::null(),
                &mut key,
                std::ptr::null_mut(),
            )
        };
        assert_eq!(status, 0, "the test key is created");
        // SAFETY: `key` is an open key and the value data is a NUL-terminated
        // UTF-16 string of `data.len()` units.
        let status = unsafe {
            RegSetValueExW(
                key,
                name.as_ptr(),
                0,
                REG_SZ,
                data.as_ptr().cast(),
                (data.len() * 2) as u32,
            )
        };
        // SAFETY: `key` is an open key owned by this test.
        unsafe { RegCloseKey(key) };
        assert_eq!(status, 0, "the test value is written");
    }

    #[cfg(windows)]
    fn delete_tree(hive: windows_sys::Win32::System::Registry::HKEY, subkey: &str) {
        use windows_sys::Win32::System::Registry::RegDeleteTreeW;

        let subkey = wide(subkey);
        // SAFETY: the subkey is NUL-terminated and lives through the call.
        unsafe { RegDeleteTreeW(hive, subkey.as_ptr()) };
    }

    #[cfg(windows)]
    fn unique_suffix() -> u128 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|elapsed| elapsed.as_nanos())
            .unwrap_or(0)
    }
}
