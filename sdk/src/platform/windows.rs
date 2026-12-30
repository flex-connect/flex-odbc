//! Windows platform implementations.

use std::path::{Path, PathBuf};

use crate::error::PlatformError;

/// Split a Windows command line using the same rules as the C runtime.
#[cfg(windows)]
pub(crate) fn split_command_line(raw: &str) -> Result<Vec<String>, PlatformError> {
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
/// The current OS thread id (`GetCurrentThreadId`).
///
/// Used by the driver-owned call trace log; the value is decimal and nonzero
/// on Windows.
#[cfg(windows)]
pub fn current_thread_id() -> u32 {
    // SAFETY: GetCurrentThreadId has no preconditions.
    unsafe { windows_sys::Win32::System::Threading::GetCurrentThreadId() }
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
/// A host site whose thread can outlive the DLL.
#[cfg(windows)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PinSite {
    Presenter = 1,
    Launcher = 2,
    Transport = 3,
    AsyncWorker = 4,
    Provider = 5,
}

/// The sites that have pinned this module, as a bit per [`PinSite`].
#[cfg(windows)]
static PINNED_SITES: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// Test-only fault injection: the site whose [`pin_module`] call fails, or 0.
#[cfg(all(windows, test))]
static PIN_FAILURE_SITE: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// Test-only count of [`Job::terminate`] calls.
#[cfg(all(windows, test))]
static JOB_TERMINATIONS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// Restores the test-only pin state when dropped.
#[cfg(all(windows, test))]
struct PinFailureGuard {
    previous_pinned: u32,
}

#[cfg(all(windows, test))]
impl Drop for PinFailureGuard {
    fn drop(&mut self) {
        use std::sync::atomic::Ordering;

        PIN_FAILURE_SITE.store(0, Ordering::Release);
        PINNED_SITES.store(self.previous_pinned, Ordering::Release);
    }
}

/// Test-only seam on the re-exported [`PinSite`]: make [`pin_module`] fail for
/// this site until the returned guard drops, and report the site unpinned for
/// that span.
#[cfg(all(windows, test))]
impl PinSite {
    pub(crate) fn force_failure_for_test(self) -> impl Drop {
        use std::sync::atomic::Ordering;

        let previous_pinned = PINNED_SITES.load(Ordering::Acquire);
        PINNED_SITES.store(previous_pinned & !(1u32 << self as u32), Ordering::Release);
        PIN_FAILURE_SITE.store(self as u32, Ordering::Release);
        PinFailureGuard { previous_pinned }
    }
}

/// Pin this module in the process before a site starts its first thread.
///
/// A thread that outlives `SQLFreeHandle` must keep the DLL's code mapped, so
/// every site that spawns one pins the module once before its first spawn.
/// `GetModuleHandleExW` with `FROM_ADDRESS | PIN` makes the loader keep the
/// module loaded for the process lifetime; a later call for the same site is a
/// no-op.
#[cfg(windows)]
pub(crate) fn pin_module(site: PinSite) -> Result<(), PlatformError> {
    use std::sync::atomic::Ordering;
    use windows_sys::Win32::System::LibraryLoader::{
        GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GET_MODULE_HANDLE_EX_FLAG_PIN, GetModuleHandleExW,
    };

    let bit = 1u32 << site as u32;
    if PINNED_SITES.load(Ordering::Acquire) & bit != 0 {
        return Ok(());
    }
    #[cfg(test)]
    if PIN_FAILURE_SITE.load(Ordering::Acquire) == site as u32 {
        return Err(PlatformError::ModulePin(
            "injected module pin failure".to_owned(),
        ));
    }
    let address = pin_module as *const () as *const u16;
    let mut handle = std::ptr::null_mut();
    // SAFETY: `address` lies inside this module's code, `handle` is a valid
    // out-parameter, and `PIN` keeps the module mapped for the process.
    let pinned = unsafe {
        GetModuleHandleExW(
            GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_PIN,
            address,
            &mut handle,
        )
    };
    if pinned == 0 {
        return Err(PlatformError::ModulePin(
            std::io::Error::last_os_error().to_string(),
        ));
    }
    PINNED_SITES.fetch_or(bit, Ordering::Release);
    Ok(())
}

/// The sites that have pinned this module, as a bit per [`PinSite`].
#[cfg(windows)]
#[cfg(test)]
pub(crate) fn pinned_sites() -> u32 {
    PINNED_SITES.load(std::sync::atomic::Ordering::Acquire)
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
/// Decode ANSI bytes strictly in the active code page.
///
/// Returns `None` when the bytes are not valid in the active code page. SQL
/// statement text uses this strict decode so an invalid byte sequence is
/// reported as `SQL_ERROR`/`22018` instead of being silently replaced.
#[cfg(windows)]
pub fn decode_ansi_strict(bytes: &[u8]) -> Option<String> {
    use windows_sys::Win32::Globalization::CP_ACP;

    decode_code_page_strict(CP_ACP, bytes)
}
/// The code-page-parameterized strict decode behind [`decode_ansi_strict`].
///
/// Parameterized so a test can exercise the `MB_ERR_INVALID_CHARS` error path
/// with a code page that has invalid bytes (CP1252 defines every byte).
#[cfg(windows)]
pub(crate) fn decode_code_page_strict(code_page: u32, bytes: &[u8]) -> Option<String> {
    use windows_sys::Win32::Globalization::{MB_ERR_INVALID_CHARS, MultiByteToWideChar};

    if bytes.is_empty() {
        return Some(String::new());
    }

    let length = i32::try_from(bytes.len()).ok()?;
    // SAFETY: `bytes` is readable for `length` bytes and the output pointer is
    // null with a zero-sized destination, which asks for the required length.
    let needed = unsafe {
        MultiByteToWideChar(
            code_page,
            MB_ERR_INVALID_CHARS,
            bytes.as_ptr(),
            length,
            std::ptr::null_mut(),
            0,
        )
    };
    if needed <= 0 {
        return None;
    }

    let mut wide = vec![0u16; needed as usize];
    // SAFETY: `wide` is writable for `wide.len()` UTF-16 units.
    let written = unsafe {
        MultiByteToWideChar(
            code_page,
            MB_ERR_INVALID_CHARS,
            bytes.as_ptr(),
            length,
            wide.as_mut_ptr(),
            wide.len() as i32,
        )
    };
    if written <= 0 {
        return None;
    }
    wide.truncate(written as usize);
    String::from_utf16(&wide).ok()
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

        #[cfg(test)]
        JOB_TERMINATIONS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        // SAFETY: `self.0` is the job handle created in `create`; a non-zero
        // exit code is required by the API.
        unsafe { TerminateJobObject(self.0 as HANDLE, 1) };
    }
}

/// Test-only observation of [`Job::terminate`] calls.
#[cfg(all(windows, test))]
impl Job {
    pub(crate) fn terminations_for_test() -> u32 {
        JOB_TERMINATIONS.load(std::sync::atomic::Ordering::Relaxed)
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
/// Stream the open file behind `handle` through SHA-256 and return the
/// 32-byte digest, seeking it back to the start first.
///
/// The handle is borrowed, not taken over: it stays open for the caller.
#[cfg(windows)]
pub(crate) fn handle_sha256(
    handle: windows_sys::Win32::Foundation::HANDLE,
) -> std::io::Result<[u8; 32]> {
    use sha2::{Digest, Sha256};
    use windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE;
    use windows_sys::Win32::Storage::FileSystem::{ReadFile, SetFilePointerEx};

    if handle.is_null() || handle == INVALID_HANDLE_VALUE {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "the handle is invalid",
        ));
    }
    // SAFETY: `handle` is live (checked above); FILE_BEGIN (0) with a zero
    // offset seeks to the start, and a null new-position pointer is allowed.
    if unsafe { SetFilePointerEx(handle, 0, std::ptr::null_mut(), 0) } == 0 {
        return Err(std::io::Error::last_os_error());
    }
    let mut hasher = Sha256::new();
    let mut buffer = [0_u8; 64 * 1024];
    loop {
        let mut read: u32 = 0;
        // SAFETY: `handle` is live, `buffer` is writable for its full length,
        // and a synchronous read takes a null OVERLAPPED pointer.
        let ok = unsafe {
            ReadFile(
                handle,
                buffer.as_mut_ptr(),
                buffer.len() as u32,
                &mut read,
                std::ptr::null_mut(),
            )
        };
        if ok == 0 {
            return Err(std::io::Error::last_os_error());
        }
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read as usize]);
    }
    let digest = hasher.finalize();
    let mut out = [0_u8; 32];
    out.copy_from_slice(&digest);
    Ok(out)
}

/// Spawn a sidecar process for host-launched mode (ADR 0021 decision 3,
/// ADR 0032 decision 1).
///
/// The executable is the program (quoted as the first command-line token by
/// the platform layer) and `args` is appended verbatim as one raw tail: no
/// shell, no environment expansion, and no split by the host. The child's
/// current directory is the executable's directory; stdout is inherited, and
/// stdin and stderr are pipes: the host writes the launch material to stdin
/// before closing it, and drains stderr through its capture so a chatty child
/// cannot block on a full pipe. The child is created with `CREATE_NO_WINDOW` so
/// a GUI host launching a console sidecar creates no console window.
#[cfg(windows)]
pub fn spawn_child(
    program: &Path,
    args: Option<&str>,
) -> Result<super::SpawnedChild, PlatformError> {
    use std::os::windows::process::CommandExt;

    /// `CREATE_NO_WINDOW`: the child runs without a console window.
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    let mut command = std::process::Command::new(program);
    if let Some(parent) = program.parent() {
        command.current_dir(parent);
    }
    command
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::inherit())
        .stderr(std::process::Stdio::piped());
    if let Some(args) = args.filter(|args| !args.is_empty()) {
        command.raw_arg(args);
    }
    let mut child = command.spawn().map_err(|source| PlatformError::Spawn {
        program: program.display().to_string(),
        source,
    })?;
    let stdin = child.stdin.take().ok_or_else(|| PlatformError::Spawn {
        program: program.display().to_string(),
        source: std::io::Error::other("the child has no piped stdin"),
    })?;
    let stderr = child.stderr.take().ok_or_else(|| PlatformError::Spawn {
        program: program.display().to_string(),
        source: std::io::Error::other("the child has no piped stderr"),
    })?;
    Ok(super::SpawnedChild {
        child,
        stdin,
        stderr,
    })
}

/// A writer over a duplicated copy of this process's stderr handle (ADR 0032
/// decision 1).
///
/// The mirror takes its own `DuplicateHandle` copy of `STD_ERROR_HANDLE` at
/// capture start, so it never takes the process-wide Rust `stderr()` lock that
/// `crate::trace::warn` holds across a write. A host with no valid stderr
/// handle, or whose duplication fails, gets a writer that discards its bytes.
#[cfg(windows)]
pub fn host_stderr_mirror() -> Box<dyn std::io::Write + Send> {
    use windows_sys::Win32::Foundation::{DuplicateHandle, HANDLE, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Threading::GetCurrentProcess;

    /// `STD_ERROR_HANDLE`: the process standard-error handle id.
    const STD_ERROR_HANDLE: u32 = -12_i32 as u32;
    /// `DUPLICATE_SAME_ACCESS`: duplicate with the source handle's access.
    const DUPLICATE_SAME_ACCESS: u32 = 0x0000_0002;

    unsafe extern "system" {
        fn GetStdHandle(std_handle: u32) -> *mut core::ffi::c_void;
    }
    // SAFETY: GetStdHandle has no preconditions.
    let source = unsafe { GetStdHandle(STD_ERROR_HANDLE) };
    if source.is_null() || source == INVALID_HANDLE_VALUE {
        return Box::new(DiscardingWriter);
    }
    let mut duplicated: HANDLE = std::ptr::null_mut();
    // SAFETY: both process pseudo-handles come from GetCurrentProcess and the
    // source handle is the process stderr handle; `duplicated` is writable.
    let ok = unsafe {
        DuplicateHandle(
            GetCurrentProcess(),
            source,
            GetCurrentProcess(),
            &mut duplicated,
            0,
            0,
            DUPLICATE_SAME_ACCESS,
        )
    };
    if ok == 0 || duplicated.is_null() {
        return Box::new(DiscardingWriter);
    }
    // `duplicated` is closed when the writer drops.
    Box::new(MirrorWriter(duplicated as usize))
}

/// A stderr writer over a duplicated `STD_ERROR_HANDLE` copy.
#[cfg(windows)]
struct MirrorWriter(usize);

#[cfg(windows)]
impl std::io::Write for MirrorWriter {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        use windows_sys::Win32::Foundation::HANDLE;
        use windows_sys::Win32::Storage::FileSystem::WriteFile;

        if buf.is_empty() {
            return Ok(0);
        }
        let length = u32::try_from(buf.len()).map_err(|_| {
            std::io::Error::new(std::io::ErrorKind::InvalidInput, "chunk too large")
        })?;
        let mut written: u32 = 0;
        // SAFETY: `self.0` is the duplicated stderr handle, `buf` is readable
        // for `length` bytes, and `written` is writable.
        let ok = unsafe {
            WriteFile(
                self.0 as HANDLE,
                buf.as_ptr(),
                length,
                &mut written,
                std::ptr::null_mut(),
            )
        };
        if ok == 0 {
            return Err(std::io::Error::last_os_error());
        }
        Ok(written as usize)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[cfg(windows)]
impl Drop for MirrorWriter {
    fn drop(&mut self) {
        use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};

        // SAFETY: `self.0` came from DuplicateHandle and is closed once here.
        unsafe { CloseHandle(self.0 as HANDLE) };
    }
}

/// The sink used when there is no usable host stderr handle.
#[cfg(windows)]
struct DiscardingWriter;

#[cfg(windows)]
impl std::io::Write for DiscardingWriter {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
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
/// A Win32 message box shown on a dedicated thread, used for the device-code
/// prompt.
///
/// `present` returns once the thread has started; `dismiss` posts `WM_CLOSE`
/// so a completed flow closes the box. The text is copied into the thread, so
/// the caller may drop its buffers. This is the only OS-specific part of the
/// device-code presenter; `oauth/device.rs` keeps the flow and the prompt text.
#[cfg(windows)]
pub(crate) mod device_prompt {
    #[cfg(test)]
    use std::sync::atomic::AtomicBool;
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::sync::{Arc, Mutex};
    use std::thread;

    use windows_sys::Win32::Foundation::{HWND, LPARAM};
    use windows_sys::Win32::System::Threading::GetCurrentThreadId;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        EnumThreadWindows, MB_ICONINFORMATION, MB_OK, MB_SETFOREGROUND, MessageBoxW, PostMessageW,
        WM_CLOSE,
    };
    use windows_sys::core::BOOL;

    use crate::error::PlatformError;
    use crate::sync::MutexExt;

    /// One prompt thread and the handle `dismiss` uses to end it.
    struct Prompt {
        /// The thread id once the real message box has started; `None` for a
        /// test body.
        thread_id: Option<Arc<AtomicU32>>,
        /// Releases a test body; `None` for a real message box.
        release: Option<std::sync::mpsc::Sender<()>>,
        handle: thread::JoinHandle<()>,
    }

    /// A test prompt body, released by `dismiss`.
    #[cfg(test)]
    type PromptBody = Box<dyn FnOnce(std::sync::mpsc::Receiver<()>) + Send>;

    /// A message box that stays open until it is dismissed or the user closes
    /// it.
    #[derive(Default)]
    pub(crate) struct Presenter {
        thread: Mutex<Option<Prompt>>,
        #[cfg(test)]
        body: Mutex<Option<PromptBody>>,
        #[cfg(test)]
        dismiss_probe: Option<Arc<AtomicBool>>,
    }

    impl Presenter {
        pub(crate) fn new() -> Self {
            Self::default()
        }

        /// A presenter whose prompt thread runs `body` instead of a message
        /// box, so tests can drive present/dismiss without a visible window.
        #[cfg(test)]
        pub(crate) fn with_body_for_test(
            body: impl FnOnce(std::sync::mpsc::Receiver<()>) + Send + 'static,
        ) -> Self {
            let presenter = Self::default();
            *presenter.body.lock_recover() = Some(Box::new(body));
            presenter
        }

        #[cfg(test)]
        pub(crate) fn set_dismiss_probe(&mut self, probe: Arc<AtomicBool>) {
            self.dismiss_probe = Some(probe);
        }

        /// Show `text` with `caption` and return once the thread has started.
        pub(crate) fn present(&self, text: &str, caption: &str) -> Result<(), PlatformError> {
            crate::platform::pin_module(crate::platform::PinSite::Presenter)?;
            #[cfg(test)]
            if let Some(body) = self.body.lock_recover().take() {
                let (release, released) = std::sync::mpsc::channel();
                let handle = thread::Builder::new()
                    .name("flex-odbc-device-code".to_owned())
                    .spawn(move || body(released))
                    .map_err(|error| PlatformError::DevicePrompt(error.to_string()))?;
                *self.thread.lock_recover() = Some(Prompt {
                    thread_id: None,
                    release: Some(release),
                    handle,
                });
                return Ok(());
            }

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
            *self.thread.lock_recover() = Some(Prompt {
                thread_id: Some(thread_id),
                release: None,
                handle,
            });
            Ok(())
        }

        /// End the prompt thread: post `WM_CLOSE` to a message box or release
        /// a test body, then join it under one second.
        ///
        /// A box the user is still looking at must not block
        /// `SQLFreeHandle`, so a thread that does not finish in time is
        /// detached; the module pin keeps its code mapped.
        pub(crate) fn dismiss(&self) {
            #[cfg(test)]
            if let Some(probe) = self.dismiss_probe.as_ref() {
                probe.store(true, Ordering::SeqCst);
            }
            let taken = self.thread.lock_recover().take();
            let Some(prompt) = taken else {
                return;
            };
            if let Some(release) = prompt.release {
                release.send(()).unwrap_or(());
            }
            if let Some(thread_id) = prompt.thread_id {
                let id = thread_id.load(Ordering::SeqCst);
                if id != 0 {
                    // SAFETY: `EnumThreadWindows` enumerates the live
                    // top-level windows of `id`; the callback only posts a
                    // close message.
                    unsafe {
                        EnumThreadWindows(id, Some(post_close), 0);
                    }
                }
            }
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(1);
            while !prompt.handle.is_finished() && std::time::Instant::now() < deadline {
                thread::sleep(std::time::Duration::from_millis(5));
            }
            if prompt.handle.is_finished() {
                drop(prompt.handle.join());
            }
        }
    }

    impl Drop for Presenter {
        fn drop(&mut self) {
            self.dismiss();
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
