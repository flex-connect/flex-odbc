//! Platform helpers.
//!
//! Windows specifics are isolated here so a Unix implementation can replace
//! them later without touching the ODBC layer.

use std::path::{Path, PathBuf};

use crate::error::PlatformError;

/// Blocking WinHTTP requests used by the OAuth2 HTTP client.
#[cfg(windows)]
pub(crate) mod winhttp;

/// Windows registry access used by configuration discovery.
///
/// All Win32 registry FFI lives here so `config.rs` stays discovery, precedence,
/// and parsing. Production uses `LocalMachine` for the driver key and
/// `CurrentUser`/`LocalMachine` for user/system ODBC.INI; tests inject
/// `CurrentUser` with a throwaway key.
#[cfg(windows)]
pub mod registry {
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
            .chunks_exact(2)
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
}

/// A parsed command line: the program plus its arguments.
///
/// A full command line, so passing it straight to `Command::new` would fail
/// for anything with arguments or a quoted path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandSpec {
    pub program: PathBuf,
    pub args: Vec<String>,
}

impl CommandSpec {
    /// Parse a command line whose program must be an absolute path.
    ///
    /// No shell, no `PATH` lookup, and no current-directory fallback.
    pub fn parse_absolute(raw: &str) -> Result<Self, PlatformError> {
        if raw.trim().is_empty() {
            return Err(PlatformError::CommandLine(
                "the command line is empty".to_owned(),
            ));
        }

        let mut tokens = split_command_line(raw)?;
        if tokens.is_empty() {
            return Err(PlatformError::CommandLine(
                "the command line is empty".to_owned(),
            ));
        }

        let program = tokens.remove(0);
        if program.trim().is_empty() {
            return Err(PlatformError::CommandLine(
                "the command line has no program".to_owned(),
            ));
        }

        let candidate = Path::new(&program);
        if !candidate.is_absolute() {
            return Err(PlatformError::ProgramNotAbsolute { program });
        }
        if !candidate.is_file() {
            return Err(PlatformError::ProgramNotFound {
                tried: vec![candidate.to_path_buf()],
            });
        }

        Ok(Self {
            program: candidate.to_path_buf(),
            args: tokens,
        })
    }
}

/// Split a Windows command line using the same rules as the C runtime.
#[cfg(windows)]
fn split_command_line(raw: &str) -> Result<Vec<String>, PlatformError> {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;

    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::UI::Shell::CommandLineToArgvW;

    let wide: Vec<u16> = OsStr::new(raw)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();

    let mut argc: i32 = 0;
    // SAFETY: `wide` is a valid NUL-terminated UTF-16 string.
    let argv = unsafe { CommandLineToArgvW(wide.as_ptr(), &mut argc) };
    if argv.is_null() {
        return Err(PlatformError::CommandLine(raw.to_owned()));
    }

    let mut tokens = Vec::with_capacity(argc.max(0) as usize);
    for index in 0..argc.max(0) as usize {
        // SAFETY: `argv` has `argc` valid entries.
        let ptr = unsafe { *argv.add(index) };
        if ptr.is_null() {
            continue;
        }
        let mut len = 0usize;
        // SAFETY: entries are NUL-terminated UTF-16 strings owned by argv.
        while unsafe { *ptr.add(len) } != 0 {
            len += 1;
        }
        // SAFETY: `len` is the length up to the NUL.
        let slice = unsafe { std::slice::from_raw_parts(ptr, len) };
        tokens.push(String::from_utf16_lossy(slice));
    }

    // SAFETY: `argv` came from CommandLineToArgvW and must be LocalFree'd once.
    unsafe {
        LocalFree(argv as *mut _);
    }

    Ok(tokens)
}

#[cfg(not(windows))]
fn split_command_line(raw: &str) -> Result<Vec<String>, PlatformError> {
    let tokens: Vec<String> = raw.split_whitespace().map(str::to_owned).collect();
    if tokens.is_empty() {
        return Err(PlatformError::CommandLine(raw.to_owned()));
    }
    Ok(tokens)
}

/// Directory containing this shared library.
///
/// `GetModuleFileNameW(NULL, ...)` returns the *host executable*, not this
/// library, so ask for the module containing an address inside this crate.
#[cfg(windows)]
pub fn current_module_dir() -> Option<PathBuf> {
    use std::ffi::OsString;
    use std::os::windows::ffi::OsStringExt;

    use windows_sys::Win32::Foundation::HMODULE;
    use windows_sys::Win32::System::LibraryLoader::{
        GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
        GetModuleFileNameW, GetModuleHandleExW,
    };

    #[inline(never)]
    fn anchor() {}

    let mut module: HMODULE = std::ptr::null_mut();
    let flags =
        GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT;
    // SAFETY: `anchor` is a function inside this module; the handle is not
    // dereferenced.
    let ok = unsafe { GetModuleHandleExW(flags, anchor as *const () as *const u16, &mut module) };
    if ok == 0 {
        return None;
    }

    let mut buffer = vec![0u16; 260];
    loop {
        // SAFETY: `buffer` is writable for `buffer.len()` UTF-16 units.
        let written =
            unsafe { GetModuleFileNameW(module, buffer.as_mut_ptr(), buffer.len() as u32) };
        if written == 0 {
            return None;
        }
        if (written as usize) < buffer.len() {
            buffer.truncate(written as usize);
            let path = PathBuf::from(OsString::from_wide(&buffer));
            return path.parent().map(Path::to_path_buf);
        }
        if buffer.len() >= 32_768 {
            return None;
        }
        buffer.resize(buffer.len() * 2, 0);
    }
}

#[cfg(not(windows))]
pub fn current_module_dir() -> Option<PathBuf> {
    None
}

/// Decode a string supplied through an ANSI ODBC entrypoint.
///
/// The `SQL...` functions (as opposed to `SQL...W`) receive characters in the
/// current ANSI code page, while protobuf `string` fields are UTF-8. Converting
/// here is what keeps non-ASCII DSN/UID/PWD values intact.
#[cfg(windows)]
pub fn decode_ansi(bytes: &[u8]) -> String {
    use windows_sys::Win32::Globalization::{CP_ACP, MultiByteToWideChar};

    if bytes.is_empty() {
        return String::new();
    }

    let length = i32::try_from(bytes.len()).unwrap_or(i32::MAX);
    // SAFETY: `bytes` is readable for `length` bytes and the output pointer is
    // null with a zero-sized destination, which asks for the required length.
    let needed =
        unsafe { MultiByteToWideChar(CP_ACP, 0, bytes.as_ptr(), length, std::ptr::null_mut(), 0) };
    if needed <= 0 {
        return String::from_utf8_lossy(bytes).into_owned();
    }

    let mut wide = vec![0u16; needed as usize];
    // SAFETY: `wide` is writable for `wide.len()` UTF-16 units.
    let written = unsafe {
        MultiByteToWideChar(
            CP_ACP,
            0,
            bytes.as_ptr(),
            length,
            wide.as_mut_ptr(),
            wide.len() as i32,
        )
    };
    if written <= 0 {
        return String::from_utf8_lossy(bytes).into_owned();
    }
    wide.truncate(written as usize);
    String::from_utf16_lossy(&wide)
}

#[cfg(not(windows))]
pub fn decode_ansi(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// Encode a Rust string for an ANSI ODBC output buffer.
///
/// Characters that the active code page cannot represent become `?`, as ODBC
/// requires of a driver that cannot fail a diagnostic write.
#[cfg(windows)]
pub fn encode_ansi(text: &str) -> Vec<u8> {
    use windows_sys::Win32::Globalization::{CP_ACP, WideCharToMultiByte};

    let wide: Vec<u16> = text.encode_utf16().collect();
    if wide.is_empty() {
        return Vec::new();
    }

    let length = i32::try_from(wide.len()).unwrap_or(i32::MAX);
    // SAFETY: `wide` is readable for `length` units and the output pointer is
    // null with a zero-sized destination, which asks for the required length.
    let needed = unsafe {
        WideCharToMultiByte(
            CP_ACP,
            0,
            wide.as_ptr(),
            length,
            std::ptr::null_mut(),
            0,
            std::ptr::null(),
            std::ptr::null_mut(),
        )
    };
    if needed <= 0 {
        return text.as_bytes().to_vec();
    }

    let mut out = vec![0u8; needed as usize];
    // SAFETY: `out` is writable for `out.len()` bytes.
    let written = unsafe {
        WideCharToMultiByte(
            CP_ACP,
            0,
            wide.as_ptr(),
            length,
            out.as_mut_ptr(),
            out.len() as i32,
            std::ptr::null(),
            std::ptr::null_mut(),
        )
    };
    if written <= 0 {
        return text.as_bytes().to_vec();
    }
    out.truncate(written as usize);
    out
}

#[cfg(not(windows))]
pub fn encode_ansi(text: &str) -> Vec<u8> {
    text.as_bytes().to_vec()
}

/// Whether `byte` is a lead byte in the active ANSI code page.
///
/// A lead byte starts a two-byte character on a DBCS code page, so an ANSI
/// `SQL_C_CHAR` part-read boundary must not split it from its trail byte. On a
/// single-byte code page this is false for every byte.
#[cfg(windows)]
pub fn is_ansi_lead_byte(byte: u8) -> bool {
    use windows_sys::Win32::Globalization::{CP_ACP, IsDBCSLeadByteEx};

    // SAFETY: IsDBCSLeadByteEx has no preconditions; it only inspects its
    // arguments.
    unsafe { IsDBCSLeadByteEx(CP_ACP, byte) != 0 }
}

#[cfg(not(windows))]
pub fn is_ansi_lead_byte(_byte: u8) -> bool {
    false
}

/// A Job Object that kills every process in a setup provider tree.
///
/// The setup provider command may be a wrapper (`cmd /c ...`, a launcher) whose
/// grandchild is the real provider. Killing only the direct child would leave
/// the grandchild running, so `terminate` uses this job to reap the whole tree.
/// `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE` also kills the tree if the handle is
/// dropped without an explicit termination.
///
/// The handle is stored as a `usize` because `HANDLE` is a raw pointer and the
/// job must be movable.
#[cfg(windows)]
pub struct Job(usize);

#[cfg(windows)]
impl Job {
    /// Create an unnamed job that kills its members when the handle closes.
    pub fn create() -> Result<Self, PlatformError> {
        use windows_sys::Win32::Foundation::CloseHandle;
        use windows_sys::Win32::System::JobObjects::{
            CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
            JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
            SetInformationJobObject,
        };

        // SAFETY: both arguments may be null; the call creates an unnamed job
        // owned by this process.
        let job = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
        if job.is_null() {
            return Err(PlatformError::JobObject(format!(
                "CreateJobObjectW failed: {}",
                std::io::Error::last_os_error()
            )));
        }
        // SAFETY: a zeroed extended-limit structure is valid before the flag
        // and sizes are set.
        let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = unsafe { std::mem::zeroed() };
        info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        // SAFETY: `info` is a valid job-information structure for this class.
        let set = unsafe {
            SetInformationJobObject(
                job,
                JobObjectExtendedLimitInformation,
                std::ptr::addr_of!(info).cast(),
                std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            )
        };
        if set == 0 {
            let error = std::io::Error::last_os_error();
            // SAFETY: `job` was created above and is owned here.
            unsafe { CloseHandle(job) };
            return Err(PlatformError::JobObject(format!(
                "SetInformationJobObject failed: {error}"
            )));
        }
        Ok(Self(job as usize))
    }

    /// Put `child` and its future descendants in this job.
    pub fn assign(&self, child: &std::process::Child) -> Result<(), PlatformError> {
        use std::os::windows::io::AsRawHandle;

        use windows_sys::Win32::Foundation::HANDLE;
        use windows_sys::Win32::System::JobObjects::AssignProcessToJobObject;

        // SAFETY: `child` is a live child handle and `self.0` is the job handle
        // created in `create`.
        let assigned =
            unsafe { AssignProcessToJobObject(self.0 as HANDLE, child.as_raw_handle() as HANDLE) };
        if assigned == 0 {
            return Err(PlatformError::JobObject(
                std::io::Error::last_os_error().to_string(),
            ));
        }
        Ok(())
    }

    /// Kill every process in the job. Errors are swallowed: `terminate` is
    /// idempotent and must not fail a free.
    pub fn terminate(&self) {
        use windows_sys::Win32::Foundation::HANDLE;
        use windows_sys::Win32::System::JobObjects::TerminateJobObject;

        // SAFETY: `self.0` is the job handle created in `create`; a non-zero
        // exit code is required by the API.
        unsafe { TerminateJobObject(self.0 as HANDLE, 1) };
    }
}

#[cfg(windows)]
impl Drop for Job {
    fn drop(&mut self) {
        use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};

        // SAFETY: `self.0` came from CreateJobObjectW and is closed exactly
        // once here.
        unsafe { CloseHandle(self.0 as HANDLE) };
    }
}

/// No job objects on Unix yet; the direct child is all there is (issue #4).
#[cfg(not(windows))]
pub struct Job;

#[cfg(not(windows))]
impl Job {
    pub fn create() -> Result<Self, PlatformError> {
        Ok(Self)
    }

    pub fn assign(&self, _child: &std::process::Child) -> Result<(), PlatformError> {
        Ok(())
    }

    pub fn terminate(&self) {}
}

/// Keep a spawned sidecar from outliving the host (ADR 0001 follow-up, #22).
///
/// Windows: assign the child to one process-wide Job Object created with
/// `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`. The job handle is held for the life of
/// the host, so when the host exits — normally or by crashing — Windows
/// terminates every process in the job. A failure is reported, not fatal: an
/// environment must still allocate if the host itself is already inside a job
/// that refuses nesting.
#[cfg(windows)]
pub fn keep_child_on_host_exit(child: &std::process::Child) -> Result<(), PlatformError> {
    use std::os::windows::io::AsRawHandle;
    use std::sync::OnceLock;

    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
        JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
        SetInformationJobObject,
    };

    // `HANDLE` is a raw pointer and is not `Sync`, so the job is stored as a
    // `usize`. The creation error is kept so a configure failure is not
    // misreported as a creation failure.
    static JOB: OnceLock<Result<usize, String>> = OnceLock::new();
    let job = match JOB.get_or_init(|| {
        // SAFETY: both arguments may be null; the call creates an unnamed job
        // owned by this process.
        let job = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
        if job.is_null() {
            return Err(format!(
                "CreateJobObjectW failed: {}",
                std::io::Error::last_os_error()
            ));
        }
        // SAFETY: a zeroed extended-limit structure is valid before the flag
        // and sizes are set.
        let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = unsafe { std::mem::zeroed() };
        info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        // SAFETY: `info` is a valid job-information structure for this class.
        let set = unsafe {
            SetInformationJobObject(
                job,
                JobObjectExtendedLimitInformation,
                std::ptr::addr_of!(info).cast(),
                std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            )
        };
        if set == 0 {
            let error = std::io::Error::last_os_error();
            // SAFETY: `job` was created above and is owned here.
            unsafe { CloseHandle(job) };
            return Err(format!("SetInformationJobObject failed: {error}"));
        }
        Ok(job as usize)
    }) {
        Ok(job) => *job,
        Err(message) => return Err(PlatformError::JobObject(message.clone())),
    };

    // SAFETY: `process` is the live child handle and `job` is the job created
    // above.
    let assigned =
        unsafe { AssignProcessToJobObject(job as HANDLE, child.as_raw_handle() as HANDLE) };
    if assigned == 0 {
        return Err(PlatformError::JobObject(
            std::io::Error::last_os_error().to_string(),
        ));
    }
    Ok(())
}

/// No process supervisor on Unix yet; see issue #4.
#[cfg(not(windows))]
pub fn keep_child_on_host_exit(_child: &std::process::Child) -> Result<(), PlatformError> {
    Ok(())
}

/// Open `url` in the user's default browser.
///
/// `ShellExecuteW` returns a value greater than 32 on success and an error
/// code at or below 32 on failure. The shell is never invoked through `cmd`.
#[cfg(windows)]
pub fn open_browser(url: &str) -> Result<(), PlatformError> {
    use std::os::windows::ffi::OsStrExt;

    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    let operation: Vec<u16> = std::ffi::OsStr::new("open")
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let target: Vec<u16> = std::ffi::OsStr::new(url)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();

    // SAFETY: both strings are NUL-terminated UTF-16 buffers that outlive the
    // call; the window handle, parameters, and directory are null, which
    // ShellExecuteW permits. The returned handle is only compared, never
    // dereferenced.
    let result = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            operation.as_ptr(),
            target.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        )
    };
    let code = result as isize;
    if code <= 32 {
        return Err(PlatformError::OpenBrowser(format!(
            "ShellExecuteW returned {code}"
        )));
    }
    Ok(())
}

/// The host is Windows-only; other platforms have no browser launcher yet.
#[cfg(not(windows))]
pub fn open_browser(_url: &str) -> Result<(), PlatformError> {
    Err(PlatformError::OpenBrowser(
        "the system browser is only available on Windows".to_owned(),
    ))
}

/// A Win32 message box shown on a dedicated thread, used for the device-code
/// prompt.
///
/// `present` returns once the thread has started; `dismiss` posts `WM_CLOSE`
/// so a completed flow closes the box. The text is copied into the thread, so
/// the caller may drop its buffers. This is the only OS-specific part of the
/// device-code presenter; `oauth/device.rs` keeps the flow and the prompt text.
#[cfg(windows)]
pub(crate) mod device_prompt {
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::sync::{Arc, Mutex};
    use std::thread;

    use windows_sys::Win32::Foundation::{BOOL, HWND, LPARAM};
    use windows_sys::Win32::System::Threading::GetCurrentThreadId;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        EnumThreadWindows, MB_ICONINFORMATION, MB_OK, MB_SETFOREGROUND, MessageBoxW, PostMessageW,
        WM_CLOSE,
    };

    use crate::error::PlatformError;

    /// A message box that stays open until it is dismissed or the user closes
    /// it.
    #[derive(Default)]
    pub(crate) struct Presenter {
        thread: Mutex<Option<(Arc<AtomicU32>, thread::JoinHandle<()>)>>,
    }

    impl Presenter {
        pub(crate) fn new() -> Self {
            Self::default()
        }

        /// Show `text` with `caption` and return once the thread has started.
        pub(crate) fn present(&self, text: &str, caption: &str) -> Result<(), PlatformError> {
            let message: Vec<u16> = text.encode_utf16().chain(Some(0)).collect();
            let caption: Vec<u16> = caption.encode_utf16().chain(Some(0)).collect();
            let thread_id = Arc::new(AtomicU32::new(0));
            let published = Arc::clone(&thread_id);
            // SAFETY: `GetCurrentThreadId` has no preconditions, and
            // `MessageBoxW` receives NUL-terminated UTF-16 buffers owned by the
            // thread for the duration of the call.
            let handle = thread::Builder::new()
                .name("flex-odbc-device-code".to_owned())
                .spawn(move || unsafe {
                    published.store(GetCurrentThreadId(), Ordering::SeqCst);
                    MessageBoxW(
                        std::ptr::null_mut(),
                        message.as_ptr(),
                        caption.as_ptr(),
                        MB_OK | MB_ICONINFORMATION | MB_SETFOREGROUND,
                    );
                })
                .map_err(|error| PlatformError::DevicePrompt(error.to_string()))?;
            *self
                .thread
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some((thread_id, handle));
            Ok(())
        }

        /// Post `WM_CLOSE` to the box, if one is open.
        pub(crate) fn dismiss(&self) {
            let taken = self
                .thread
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .take();
            let Some((thread_id, _handle)) = taken else {
                return;
            };
            let id = thread_id.load(Ordering::SeqCst);
            if id != 0 {
                // SAFETY: `EnumThreadWindows` enumerates the live top-level
                // windows of `id`; the callback only posts a close message.
                unsafe {
                    EnumThreadWindows(id, Some(post_close), 0);
                }
            }
        }
    }

    /// Post `WM_CLOSE` to one enumerated window.
    unsafe extern "system" fn post_close(hwnd: HWND, _lparam: LPARAM) -> BOOL {
        // SAFETY: `hwnd` is supplied by `EnumThreadWindows` and is a live
        // top-level window.
        unsafe {
            PostMessageW(hwnd, WM_CLOSE, 0, 0);
        }
        1
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(windows)]
    #[test]
    fn a_spawned_child_joins_the_host_job() {
        // A long-lived child so the assignment happens while it is alive.
        let mut child = std::process::Command::new("cmd")
            .args(["/c", "ping", "-n", "30", "127.0.0.1"])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .expect("spawn a long-lived child");
        let result = keep_child_on_host_exit(&child);
        let _ = child.kill();
        let _ = child.wait();
        result.expect("the child should join the host job");
    }

    #[test]
    fn splits_quoted_paths_and_arguments() {
        let tokens =
            split_command_line(r#""C:\Program Files\sidecar.exe" --verbose "a b""#).expect("split");
        assert_eq!(
            tokens,
            vec![
                r"C:\Program Files\sidecar.exe".to_owned(),
                "--verbose".to_owned(),
                "a b".to_owned()
            ]
        );
    }

    #[test]
    fn splits_a_bare_program() {
        assert_eq!(
            split_command_line("sidecar.exe").expect("split"),
            vec!["sidecar.exe"]
        );
    }

    #[test]
    fn parse_absolute_rejects_a_relative_or_bare_program() {
        for raw in [
            r"relative\provider.exe --flag",
            "provider.exe",
            "C:provider.exe",
            r"C:relative\provider.exe",
        ] {
            assert!(
                matches!(
                    CommandSpec::parse_absolute(raw),
                    Err(PlatformError::ProgramNotAbsolute { .. })
                ),
                "{raw}"
            );
        }
    }

    #[test]
    fn parse_absolute_accepts_an_existing_absolute_program() {
        let program = std::env::current_exe().expect("current executable path");
        let raw = format!("\"{}\" --flag value", program.display());
        let spec = CommandSpec::parse_absolute(&raw).expect("absolute spec");
        assert_eq!(spec.program, program);
        assert_eq!(spec.args, vec!["--flag".to_owned(), "value".to_owned()]);
    }

    #[test]
    fn ansi_round_trip_preserves_ascii() {
        let encoded = encode_ansi("DSN=mock;UID=user;");
        assert_eq!(decode_ansi(&encoded), "DSN=mock;UID=user;");
    }

    #[cfg(windows)]
    #[test]
    fn ansi_uses_the_active_code_page() {
        use windows_sys::Win32::Globalization::GetACP;

        // 0xE9 is `é` in Windows-1252, the code page used by the CI runner and
        // most en-US systems. Other code pages are not asserted here.
        // SAFETY: GetACP has no preconditions.
        if unsafe { GetACP() } != 1252 {
            return;
        }
        assert_eq!(decode_ansi(&[b'c', b'a', b'f', 0xE9]), "café");
        assert_eq!(encode_ansi("café"), vec![b'c', b'a', b'f', 0xE9]);
    }
}
