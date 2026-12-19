//! Windows registry access used by configuration discovery.

use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;

use windows_sys::Win32::Foundation::{
    ERROR_FILE_NOT_FOUND, ERROR_NO_MORE_ITEMS, ERROR_SUCCESS, WIN32_ERROR,
};
use windows_sys::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_WOW64_64KEY, KEY_WRITE,
    REG_EXPAND_SZ, REG_SZ, RegCloseKey, RegOpenKeyExW, RegQueryValueExW,
};

const READ_ACCESS: u32 = KEY_READ | KEY_WOW64_64KEY;

/// The hive a lookup runs against.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Root {
    LocalMachine,
    CurrentUser,
}

impl Root {
    fn handle(self) -> HKEY {
        match self {
            Root::LocalMachine => HKEY_LOCAL_MACHINE,
            Root::CurrentUser => HKEY_CURRENT_USER,
        }
    }
}

/// An open key handle, closed on drop.
pub struct Key(HKEY);

impl Drop for Key {
    fn drop(&mut self) {
        // SAFETY: `self.0` came from RegOpenKeyExW/RegCreateKeyExW and is
        // closed exactly once here.
        unsafe { RegCloseKey(self.0) };
    }
}

pub enum RegistryValueError {
    Read(WIN32_ERROR),
    Type(u32),
}

fn wide(text: &str) -> Vec<u16> {
    OsStr::new(text)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

/// Open `path` under `root`. A missing key is `Ok(None)`; any other failure
/// is its Win32 error code.
pub fn open(root: Root, path: &str) -> Result<Option<Key>, WIN32_ERROR> {
    open_with_access(root, path, READ_ACCESS)
}

fn open_with_access(root: Root, path: &str, access: u32) -> Result<Option<Key>, WIN32_ERROR> {
    let path = wide(path);
    let mut key: HKEY = std::ptr::null_mut();
    // SAFETY: `path` is NUL-terminated and `key` is writable.
    let status = unsafe { RegOpenKeyExW(root.handle(), path.as_ptr(), 0, access, &mut key) };
    match status {
        ERROR_SUCCESS => Ok(Some(Key(key))),
        ERROR_FILE_NOT_FOUND => Ok(None),
        code => Err(code),
    }
}

/// Read a string value. A missing value is `Ok(None)`.
pub fn read_string(key: &Key, name: &str) -> Result<Option<String>, RegistryValueError> {
    let name = wide(name);
    let mut kind = 0u32;
    let mut size = 0u32;
    // SAFETY: a null data pointer with a zero size asks for the type and
    // required byte length.
    let status = unsafe {
        RegQueryValueExW(
            key.0,
            name.as_ptr(),
            std::ptr::null(),
            &mut kind,
            std::ptr::null_mut(),
            &mut size,
        )
    };
    match status {
        ERROR_FILE_NOT_FOUND => return Ok(None),
        ERROR_SUCCESS => {}
        code => return Err(RegistryValueError::Read(code)),
    }
    if kind != REG_SZ && kind != REG_EXPAND_SZ {
        return Err(RegistryValueError::Type(kind));
    }

    let mut bytes = vec![0u8; size as usize];
    // SAFETY: `bytes` is writable for `size` bytes.
    let status = unsafe {
        RegQueryValueExW(
            key.0,
            name.as_ptr(),
            std::ptr::null(),
            &mut kind,
            bytes.as_mut_ptr(),
            &mut size,
        )
    };
    if status != ERROR_SUCCESS {
        return Err(RegistryValueError::Read(status));
    }
    bytes.truncate(size as usize);

    let text = decode_utf16(&bytes);
    Ok(Some(if kind == REG_EXPAND_SZ {
        expand(&text)
    } else {
        text
    }))
}

fn decode_utf16(bytes: &[u8]) -> String {
    let units: Vec<u16> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
        .collect();
    let end = units
        .iter()
        .position(|&unit| unit == 0)
        .unwrap_or(units.len());
    String::from_utf16_lossy(&units[..end])
}

fn expand(text: &str) -> String {
    use windows_sys::Win32::System::Environment::ExpandEnvironmentStringsW;

    let source = wide(text);
    // SAFETY: `source` is NUL-terminated; a null destination with a zero
    // size asks for the required length.
    let needed = unsafe { ExpandEnvironmentStringsW(source.as_ptr(), std::ptr::null_mut(), 0) };
    if needed == 0 {
        return text.to_owned();
    }

    let mut buffer = vec![0u16; needed as usize];
    // SAFETY: `buffer` is writable for `buffer.len()` UTF-16 units.
    let written = unsafe {
        ExpandEnvironmentStringsW(source.as_ptr(), buffer.as_mut_ptr(), buffer.len() as u32)
    };
    if written == 0 || written as usize > buffer.len() {
        return text.to_owned();
    }
    buffer.truncate(written as usize - 1);
    String::from_utf16_lossy(&buffer)
}

/// Create `path` under `root`, making intermediates one component at a
/// time. The returned key is open for reading and writing.
pub fn create(root: Root, path: &str) -> Result<Key, WIN32_ERROR> {
    use windows_sys::Win32::System::Registry::{
        KEY_WRITE, REG_OPTION_NON_VOLATILE, RegCreateKeyExW,
    };

    let mut current = root.handle();
    let mut leaf = None;
    for component in path.split('\\').filter(|component| !component.is_empty()) {
        let component = wide(component);
        let mut key: HKEY = std::ptr::null_mut();
        let mut disposition = 0u32;
        // SAFETY: `component` is NUL-terminated, the optional class and
        // security pointers are null, and `key`/`disposition` are writable.
        let status = unsafe {
            RegCreateKeyExW(
                current,
                component.as_ptr(),
                0,
                std::ptr::null(),
                REG_OPTION_NON_VOLATILE,
                KEY_READ | KEY_WRITE | KEY_WOW64_64KEY,
                std::ptr::null(),
                &mut key,
                &mut disposition,
            )
        };
        if status != ERROR_SUCCESS {
            return Err(status);
        }
        // Dropping the previous handle is safe: `current` is updated to the
        // new key first.
        leaf = Some(Key(key));
        current = key;
    }
    leaf.ok_or(ERROR_FILE_NOT_FOUND)
}

/// Write a `REG_SZ` value.
pub fn write_string(key: &Key, name: &str, value: &str) -> Result<(), WIN32_ERROR> {
    use windows_sys::Win32::System::Registry::RegSetValueExW;

    let name = wide(name);
    let data: Vec<u16> = OsStr::new(value)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    // SAFETY: `name` is NUL-terminated and `data` is a UTF-16 buffer of the
    // reported byte length.
    let status = unsafe {
        RegSetValueExW(
            key.0,
            name.as_ptr(),
            0,
            REG_SZ,
            data.as_ptr().cast(),
            (data.len() * std::mem::size_of::<u16>()) as u32,
        )
    };
    if status == ERROR_SUCCESS {
        Ok(())
    } else {
        Err(status)
    }
}

/// Remove `path` and its contents. Deletion is idempotent: a key that is
/// already gone is success. `RegDeleteTreeW` may or may not remove an empty
/// leaf on a given Windows build, so the leaf is deleted explicitly after
/// the tree.
pub fn delete(root: Root, path: &str) -> Result<(), WIN32_ERROR> {
    use windows_sys::Win32::System::Registry::{RegDeleteKeyExW, RegDeleteTreeW};

    let root = root.handle();
    let path = wide(path);
    // SAFETY: `path` is NUL-terminated and `root` is a valid hive handle.
    let status = unsafe { RegDeleteTreeW(root, path.as_ptr()) };
    if status != ERROR_SUCCESS && status != ERROR_FILE_NOT_FOUND {
        return Err(status);
    }
    // SAFETY: as above; the leaf no longer has subkeys.
    let status = unsafe { RegDeleteKeyExW(root, path.as_ptr(), KEY_WOW64_64KEY, 0) };
    match status {
        ERROR_SUCCESS | ERROR_FILE_NOT_FOUND => Ok(()),
        code => Err(code),
    }
}

/// The names of `key`'s immediate subkeys.
pub fn enum_subkeys(key: &Key) -> Result<Vec<String>, WIN32_ERROR> {
    use windows_sys::Win32::System::Registry::RegEnumKeyExW;

    let mut names = Vec::new();
    let mut index = 0u32;
    loop {
        // A registry key name is at most 255 characters.
        let mut buffer = vec![0u16; 256];
        let mut length = buffer.len() as u32;
        // SAFETY: `buffer` is writable for `length` UTF-16 units; the
        // reserved, class, and last-write-time pointers are null.
        let status = unsafe {
            RegEnumKeyExW(
                key.0,
                index,
                buffer.as_mut_ptr(),
                &mut length,
                std::ptr::null(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            )
        };
        match status {
            ERROR_SUCCESS => {
                names.push(String::from_utf16_lossy(&buffer[..length as usize]));
                index += 1;
            }
            ERROR_NO_MORE_ITEMS => break,
            code => return Err(code),
        }
    }
    Ok(names)
}

/// The names of `key`'s values, in the registry's enumeration order.
///
/// The type is deliberately not filtered here: callers that need strings
/// read each value with [`read_string`], which reports a non-string type.
pub fn enum_value_names(key: &Key) -> Result<Vec<String>, WIN32_ERROR> {
    use windows_sys::Win32::System::Registry::RegEnumValueW;

    let mut names = Vec::new();
    let mut index = 0u32;
    loop {
        // A registry value name is at most 16383 characters.
        let mut buffer = vec![0u16; 16_384];
        let mut length = buffer.len() as u32;
        let mut kind = 0u32;
        // SAFETY: `buffer` is writable for `length` UTF-16 units; a null
        // data pointer with a null size asks only for the name and type.
        let status = unsafe {
            RegEnumValueW(
                key.0,
                index,
                buffer.as_mut_ptr(),
                &mut length,
                std::ptr::null(),
                &mut kind,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            )
        };
        match status {
            ERROR_SUCCESS => {
                names.push(String::from_utf16_lossy(&buffer[..length as usize]));
                index += 1;
            }
            ERROR_NO_MORE_ITEMS => break,
            code => return Err(code),
        }
    }
    Ok(names)
}

/// Delete one value from `path` under `root`. A missing key or value is
/// success.
pub fn delete_value(root: Root, path: &str, name: &str) -> Result<(), WIN32_ERROR> {
    use windows_sys::Win32::System::Registry::RegDeleteValueW;

    let Some(key) = open_with_access(root, path, READ_ACCESS | KEY_WRITE)? else {
        return Ok(());
    };
    let name = wide(name);
    // SAFETY: `name` is NUL-terminated and `key` came from
    // RegOpenKeyExW.
    let status = unsafe { RegDeleteValueW(key.0, name.as_ptr()) };
    match status {
        ERROR_SUCCESS | ERROR_FILE_NOT_FOUND => Ok(()),
        code => Err(code),
    }
}

/// Write a `REG_DWORD` value. Used by tests that need a non-string value.
#[cfg(test)]
pub fn write_u32(key: &Key, name: &str, value: u32) -> Result<(), WIN32_ERROR> {
    use windows_sys::Win32::System::Registry::{REG_DWORD, RegSetValueExW};

    let name = wide(name);
    let data = value.to_le_bytes();
    // SAFETY: `name` is NUL-terminated and `data` is a 4-byte buffer of the
    // reported length.
    let status = unsafe {
        RegSetValueExW(
            key.0,
            name.as_ptr(),
            0,
            REG_DWORD,
            data.as_ptr(),
            data.len() as u32,
        )
    };
    if status == ERROR_SUCCESS {
        Ok(())
    } else {
        Err(status)
    }
}
