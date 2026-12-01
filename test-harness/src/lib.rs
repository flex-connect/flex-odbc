//! Reusable conformance harness for flex-odbc sidecar implementations.
//!
//! The harness drives the SDK — either the linked library or a built
//! `flex_odbc.dll` — through the connection lifecycle against a sidecar command
//! line. It is usable as a library by the repository's tests and as the
//! `flex-odbc-test-harness` binary by anyone implementing a sidecar.
//!
//! Each test binary runs a single test, so the process-global environment
//! variables (`FLEX_ODBC_CONFIG`, `MOCK_SIDECAR_*`) cannot race with another
//! test in the same process.

// The wrappers take ODBC handles as raw pointers and assume the caller passes
// handles obtained from this harness; that contract is what keeps the test code
// free of `unsafe` noise.
#![allow(clippy::not_unsafe_ptr_arg_deref)]

use std::any::Any;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};

use libloading::Library;

pub mod functions;
pub mod queries;
pub mod replay;

pub use flex_odbc::odbc::ffi::*;
pub use flex_odbc::odbc::*;
use flex_odbc::platform::{decode_ansi, encode_ansi};

pub const SQL_NTS_LEN: SQLSMALLINT = -3;

/// Diagnostic identifier for the record count (`SQLGetDiagField`).
pub const SQL_DIAG_NUMBER: SQLSMALLINT = 2;

/// The workspace `target` directory.
pub fn target_dir() -> PathBuf {
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    std::env::var_os("CARGO_TARGET_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| manifest.join("../target"))
}

/// Locate a built sidecar binary in `target/debug` or `target/release`.
pub fn sidecar_path(name: &str) -> PathBuf {
    let executable = format!("{name}{}", std::env::consts::EXE_SUFFIX);
    for profile in ["debug", "release"] {
        let candidate = target_dir().join(profile).join(&executable);
        if candidate.is_file() {
            return candidate;
        }
    }
    panic!(
        "{executable} was not built; build the sidecar package before running the conformance tests"
    );
}

pub fn mock_sidecar_path() -> PathBuf {
    sidecar_path("flex-odbc-mock-sidecar")
}

/// Environment variable holding newline-separated sidecar command lines.
pub const SIDECAR_COMMANDS_ENV: &str = "FLEX_ODBC_CONFORMANCE_SIDECARS";

/// Read the sidecar commands configured for this run.
pub fn configured_sidecar_commands() -> Vec<String> {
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

/// A temporary `driver.properties` plus the mock's report/pid files.
pub struct SidecarConfig {
    _temp: tempfile::TempDir,
    pub config: PathBuf,
    pub report: PathBuf,
    pub pidfile: PathBuf,
}

impl SidecarConfig {
    pub fn new(executable: &Path) -> Self {
        Self::from_command(&format!("\"{}\"", executable.display()))
    }

    /// Use a full command line as `implementation.cmd`.
    ///
    /// This allows sidecars that are launched through a runtime, such as
    /// `java -jar …` or `dotnet … CSharpSidecar.dll`.
    pub fn from_command(command: &str) -> Self {
        let temp = tempfile::tempdir().expect("tempdir");
        let config = temp.path().join("driver.properties");
        std::fs::write(
            &config,
            format!("implementation.cmd={command}\nprotocol.type=protobuf\nipc.mode=pipe\n"),
        )
        .expect("write driver.properties");

        let report = temp.path().join("report.txt");
        let pidfile = temp.path().join("pid.txt");

        // SAFETY: each harness run is sequential, and spawned sidecars inherit
        // these variables. The mock ignores the report/pid variables if it does
        // not write them.
        unsafe {
            std::env::set_var("FLEX_ODBC_CONFIG", &config);
            std::env::set_var("MOCK_SIDECAR_REPORT", &report);
            std::env::set_var("MOCK_SIDECAR_PIDFILE", &pidfile);
            std::env::remove_var("MOCK_SIDECAR_MODE");
            std::env::remove_var("MOCK_SIDECAR_SQLSTATE");
            std::env::remove_var("MOCK_SIDECAR_MESSAGE");
        }

        Self {
            _temp: temp,
            config,
            report,
            pidfile,
        }
    }

    pub fn set_mode(&self, mode: &str) {
        // SAFETY: as above.
        unsafe { std::env::set_var("MOCK_SIDECAR_MODE", mode) };
    }

    pub fn clear_mode(&self) {
        // SAFETY: as above.
        unsafe { std::env::remove_var("MOCK_SIDECAR_MODE") };
    }

    pub fn read_pid(&self) -> u32 {
        std::fs::read_to_string(&self.pidfile)
            .expect("sidecar pid file")
            .trim()
            .parse()
            .expect("pid")
    }

    pub fn reported(&self) -> String {
        std::fs::read_to_string(&self.report).unwrap_or_default()
    }
}

impl Drop for SidecarConfig {
    fn drop(&mut self) {
        // SAFETY: harness runs are sequential; clear process-global state so a
        // reused process does not point at a deleted tempdir.
        unsafe {
            std::env::remove_var("FLEX_ODBC_CONFIG");
            std::env::remove_var("MOCK_SIDECAR_REPORT");
            std::env::remove_var("MOCK_SIDECAR_PIDFILE");
            std::env::remove_var("MOCK_SIDECAR_MODE");
            std::env::remove_var("MOCK_SIDECAR_SQLSTATE");
            std::env::remove_var("MOCK_SIDECAR_MESSAGE");
        }
    }
}

/// How much of the mock's behavior a scenario can observe.
#[derive(Clone, Copy)]
pub struct Expectations {
    pub report: bool,
    pub pidfile: bool,
}

/// The ODBC entrypoints the harness needs, independent of how they are reached.
pub trait DriverApi {
    fn try_alloc_env(&self) -> (SQLRETURN, SQLHENV);
    fn set_env_attr(&self, env: SQLHENV) -> SQLRETURN;
    fn try_alloc_dbc(&self, env: SQLHENV) -> (SQLRETURN, SQLHDBC);
    /// Statement allocation on a connection handle.
    fn try_alloc_stmt(&self, dbc: SQLHDBC) -> (SQLRETURN, SQLHSTMT);
    /// `SQLSetEnvAttr` with an arbitrary attribute and value, for replaying
    /// captured attribute arguments.
    fn set_env_attr_raw(&self, env: SQLHENV, attribute: SQLINTEGER, value: SQLLEN) -> SQLRETURN;
    fn driver_connect(
        &self,
        dbc: SQLHDBC,
        input: &mut [u8],
        out: &mut [u8],
    ) -> (SQLRETURN, SQLSMALLINT);
    fn sql_connect(
        &self,
        dbc: SQLHDBC,
        server: &mut [u8],
        user: &mut [u8],
        auth: &mut [u8],
    ) -> SQLRETURN;
    fn sql_connect_empty_dsn(&self, dbc: SQLHDBC) -> SQLRETURN;
    fn disconnect(&self, dbc: SQLHDBC) -> SQLRETURN;
    fn free_handle(&self, handle_type: SQLSMALLINT, handle: SQLHANDLE) -> SQLRETURN;
    fn diagnostics(&self, handle_type: SQLSMALLINT, handle: SQLHANDLE) -> String;
    /// The SQLSTATE of diagnostic record `record` (1-based), without the
    /// message. Returns `None` when the record does not exist.
    fn diag_record_state(
        &self,
        handle_type: SQLSMALLINT,
        handle: SQLHANDLE,
        record: SQLSMALLINT,
    ) -> (SQLRETURN, Option<String>);
    /// The record-count diagnostic field (`SQL_DIAG_NUMBER`), for replaying
    /// captured `SQLGetDiagField` steps.
    fn diag_number(&self, handle_type: SQLSMALLINT, handle: SQLHANDLE) -> (SQLRETURN, i32);
    fn diag_record_return(
        &self,
        handle_type: SQLSMALLINT,
        handle: SQLHANDLE,
        record: SQLSMALLINT,
    ) -> SQLRETURN;
}

/// Uses the linked SDK library.
pub struct LibraryDriver;

impl DriverApi for LibraryDriver {
    fn try_alloc_env(&self) -> (SQLRETURN, SQLHENV) {
        try_alloc_env()
    }

    fn set_env_attr(&self, env: SQLHENV) -> SQLRETURN {
        set_env_attr(env)
    }

    fn try_alloc_dbc(&self, env: SQLHENV) -> (SQLRETURN, SQLHDBC) {
        try_alloc_dbc(env)
    }

    fn try_alloc_stmt(&self, dbc: SQLHDBC) -> (SQLRETURN, SQLHSTMT) {
        try_alloc_stmt(dbc)
    }

    fn set_env_attr_raw(&self, env: SQLHENV, attribute: SQLINTEGER, value: SQLLEN) -> SQLRETURN {
        set_env_attr_raw(env, attribute, value)
    }

    fn driver_connect(
        &self,
        dbc: SQLHDBC,
        input: &mut [u8],
        out: &mut [u8],
    ) -> (SQLRETURN, SQLSMALLINT) {
        driver_connect(dbc, input, out)
    }

    fn sql_connect(
        &self,
        dbc: SQLHDBC,
        server: &mut [u8],
        user: &mut [u8],
        auth: &mut [u8],
    ) -> SQLRETURN {
        sql_connect(dbc, server, user, auth)
    }

    fn sql_connect_empty_dsn(&self, dbc: SQLHDBC) -> SQLRETURN {
        sql_connect_empty_dsn(dbc)
    }

    fn disconnect(&self, dbc: SQLHDBC) -> SQLRETURN {
        disconnect(dbc)
    }

    fn free_handle(&self, handle_type: SQLSMALLINT, handle: SQLHANDLE) -> SQLRETURN {
        free_handle(handle_type, handle)
    }

    fn diagnostics(&self, handle_type: SQLSMALLINT, handle: SQLHANDLE) -> String {
        diagnostics(handle_type, handle)
    }

    fn diag_record_state(
        &self,
        handle_type: SQLSMALLINT,
        handle: SQLHANDLE,
        record: SQLSMALLINT,
    ) -> (SQLRETURN, Option<String>) {
        diag_record_state(handle_type, handle, record)
    }

    fn diag_number(&self, handle_type: SQLSMALLINT, handle: SQLHANDLE) -> (SQLRETURN, i32) {
        diag_number(handle_type, handle)
    }

    fn diag_record_return(
        &self,
        handle_type: SQLSMALLINT,
        handle: SQLHANDLE,
        record: SQLSMALLINT,
    ) -> SQLRETURN {
        diag_record_return(handle_type, handle, record)
    }
}

type AllocHandleFn = unsafe extern "system" fn(SQLSMALLINT, SQLHANDLE, *mut SQLHANDLE) -> SQLRETURN;
type FreeHandleFn = unsafe extern "system" fn(SQLSMALLINT, SQLHANDLE) -> SQLRETURN;
type SetEnvAttrFn =
    unsafe extern "system" fn(SQLHENV, SQLINTEGER, SQLPOINTER, SQLINTEGER) -> SQLRETURN;
type DriverConnectFn = unsafe extern "system" fn(
    SQLHDBC,
    SQLHWND,
    *mut SQLCHAR,
    SQLSMALLINT,
    *mut SQLCHAR,
    SQLSMALLINT,
    *mut SQLSMALLINT,
    SQLUSMALLINT,
) -> SQLRETURN;
type SqlConnectFn = unsafe extern "system" fn(
    SQLHDBC,
    *mut SQLCHAR,
    SQLSMALLINT,
    *mut SQLCHAR,
    SQLSMALLINT,
    *mut SQLCHAR,
    SQLSMALLINT,
) -> SQLRETURN;
type DisconnectFn = unsafe extern "system" fn(SQLHDBC) -> SQLRETURN;
type GetDiagFieldFn = unsafe extern "system" fn(
    SQLSMALLINT,
    SQLHANDLE,
    SQLSMALLINT,
    SQLSMALLINT,
    SQLPOINTER,
    SQLSMALLINT,
    *mut SQLSMALLINT,
) -> SQLRETURN;
type GetDiagRecFn = unsafe extern "system" fn(
    SQLSMALLINT,
    SQLHANDLE,
    SQLSMALLINT,
    *mut SQLCHAR,
    *mut SQLINTEGER,
    *mut SQLCHAR,
    SQLSMALLINT,
    *mut SQLSMALLINT,
) -> SQLRETURN;

/// Uses the built `flex_odbc.dll`, loaded at runtime.
pub struct DllDriver {
    _library: Library,
    alloc: AllocHandleFn,
    free: FreeHandleFn,
    set_env_attr: SetEnvAttrFn,
    driver_connect: DriverConnectFn,
    sql_connect: SqlConnectFn,
    disconnect: DisconnectFn,
    get_diag_rec: GetDiagRecFn,
    get_diag_field: GetDiagFieldFn,
}

impl DllDriver {
    pub fn load(path: &Path) -> Result<Self, String> {
        // SAFETY: loading the driver DLL is inherently unsafe; the symbols are
        // resolved with the signatures the driver exports.
        let library = unsafe { Library::new(path) }
            .map_err(|error| format!("could not load {}: {error}", path.display()))?;

        let alloc = *unsafe { library.get::<AllocHandleFn>(b"SQLAllocHandle\0") }
            .map_err(|error| format!("missing SQLAllocHandle: {error}"))?;
        let free = *unsafe { library.get::<FreeHandleFn>(b"SQLFreeHandle\0") }
            .map_err(|error| format!("missing SQLFreeHandle: {error}"))?;
        let set_env_attr = *unsafe { library.get::<SetEnvAttrFn>(b"SQLSetEnvAttr\0") }
            .map_err(|error| format!("missing SQLSetEnvAttr: {error}"))?;
        let driver_connect = *unsafe { library.get::<DriverConnectFn>(b"SQLDriverConnect\0") }
            .map_err(|error| format!("missing SQLDriverConnect: {error}"))?;
        let sql_connect = *unsafe { library.get::<SqlConnectFn>(b"SQLConnect\0") }
            .map_err(|error| format!("missing SQLConnect: {error}"))?;
        let disconnect = *unsafe { library.get::<DisconnectFn>(b"SQLDisconnect\0") }
            .map_err(|error| format!("missing SQLDisconnect: {error}"))?;
        let get_diag_rec = *unsafe { library.get::<GetDiagRecFn>(b"SQLGetDiagRec\0") }
            .map_err(|error| format!("missing SQLGetDiagRec: {error}"))?;
        let get_diag_field = *unsafe { library.get::<GetDiagFieldFn>(b"SQLGetDiagField\0") }
            .map_err(|error| format!("missing SQLGetDiagField: {error}"))?;

        Ok(Self {
            _library: library,
            alloc,
            free,
            set_env_attr,
            driver_connect,
            sql_connect,
            disconnect,
            get_diag_rec,
            get_diag_field,
        })
    }
}

impl DriverApi for DllDriver {
    fn try_alloc_env(&self) -> (SQLRETURN, SQLHENV) {
        let mut env: SQLHENV = std::ptr::null_mut();
        // SAFETY: the output pointer is valid; on failure the handle is null.
        let return_code = unsafe { (self.alloc)(SQL_HANDLE_ENV, std::ptr::null_mut(), &mut env) };
        (return_code, env)
    }

    fn set_env_attr(&self, env: SQLHENV) -> SQLRETURN {
        // SAFETY: the handle is live and ValuePtr is the integer value itself.
        unsafe {
            (self.set_env_attr)(
                env,
                SQL_ATTR_ODBC_VERSION,
                SQL_OV_ODBC3 as isize as SQLPOINTER,
                0,
            )
        }
    }

    fn try_alloc_dbc(&self, env: SQLHENV) -> (SQLRETURN, SQLHDBC) {
        let mut dbc: SQLHDBC = std::ptr::null_mut();
        // SAFETY: the environment handle is live and the output pointer is valid.
        let return_code = unsafe { (self.alloc)(SQL_HANDLE_DBC, env, &mut dbc) };
        (return_code, dbc)
    }

    fn try_alloc_stmt(&self, dbc: SQLHDBC) -> (SQLRETURN, SQLHSTMT) {
        let mut stmt: SQLHSTMT = std::ptr::null_mut();
        // SAFETY: the connection handle is live and the output pointer is valid.
        let return_code = unsafe { (self.alloc)(SQL_HANDLE_STMT, dbc, &mut stmt) };
        (return_code, stmt)
    }

    fn set_env_attr_raw(&self, env: SQLHENV, attribute: SQLINTEGER, value: SQLLEN) -> SQLRETURN {
        // SAFETY: the handle is live and ValuePtr is the integer value itself.
        unsafe { (self.set_env_attr)(env, attribute, value as SQLPOINTER, 0) }
    }

    fn driver_connect(
        &self,
        dbc: SQLHDBC,
        input: &mut [u8],
        out: &mut [u8],
    ) -> (SQLRETURN, SQLSMALLINT) {
        let mut out_len: SQLSMALLINT = 0;
        // SAFETY: input is NUL-terminated and out is writable for its length.
        let return_code = unsafe {
            (self.driver_connect)(
                dbc,
                std::ptr::null_mut(),
                input.as_mut_ptr(),
                SQL_NTS_LEN,
                out.as_mut_ptr(),
                out.len() as SQLSMALLINT,
                &mut out_len,
                SQL_DRIVER_NOPROMPT,
            )
        };
        (return_code, out_len)
    }

    fn sql_connect(
        &self,
        dbc: SQLHDBC,
        server: &mut [u8],
        user: &mut [u8],
        auth: &mut [u8],
    ) -> SQLRETURN {
        // SAFETY: all buffers are NUL-terminated.
        unsafe {
            (self.sql_connect)(
                dbc,
                server.as_mut_ptr(),
                SQL_NTS_LEN,
                user.as_mut_ptr(),
                SQL_NTS_LEN,
                auth.as_mut_ptr(),
                SQL_NTS_LEN,
            )
        }
    }

    fn sql_connect_empty_dsn(&self, dbc: SQLHDBC) -> SQLRETURN {
        let mut empty = b"\0".to_vec();
        // SAFETY: the DSN is NUL-terminated; null user/auth are tolerated.
        unsafe {
            (self.sql_connect)(
                dbc,
                empty.as_mut_ptr(),
                SQL_NTS_LEN,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            )
        }
    }

    fn disconnect(&self, dbc: SQLHDBC) -> SQLRETURN {
        // SAFETY: the handle is live.
        unsafe { (self.disconnect)(dbc) }
    }

    fn free_handle(&self, handle_type: SQLSMALLINT, handle: SQLHANDLE) -> SQLRETURN {
        // SAFETY: the handle is live.
        unsafe { (self.free)(handle_type, handle) }
    }

    fn diagnostics(&self, handle_type: SQLSMALLINT, handle: SQLHANDLE) -> String {
        let mut state = [0u8; 6];
        let mut native_error: SQLINTEGER = 0;
        let mut message = [0u8; 512];
        let mut length: SQLSMALLINT = 0;

        // SAFETY: buffers are sized for the call.
        let return_code = unsafe {
            (self.get_diag_rec)(
                handle_type,
                handle,
                1,
                state.as_mut_ptr(),
                &mut native_error,
                message.as_mut_ptr(),
                message.len() as SQLSMALLINT,
                &mut length,
            )
        };
        if return_code != SQL_SUCCESS && return_code != SQL_SUCCESS_WITH_INFO {
            return format!("no diagnostic record (SQLGetDiagRec returned {return_code})");
        }
        let length = usize::try_from(length).unwrap_or(0).min(message.len());
        format!(
            "{}: {}",
            String::from_utf8_lossy(&state[..5]),
            String::from_utf8_lossy(&message[..length])
        )
    }

    fn diag_record_state(
        &self,
        handle_type: SQLSMALLINT,
        handle: SQLHANDLE,
        record: SQLSMALLINT,
    ) -> (SQLRETURN, Option<String>) {
        let mut state = [0u8; 6];
        let mut native_error: SQLINTEGER = 0;
        let mut message = [0u8; 512];
        let mut length: SQLSMALLINT = 0;

        // SAFETY: buffers are sized for the call.
        let return_code = unsafe {
            (self.get_diag_rec)(
                handle_type,
                handle,
                record,
                state.as_mut_ptr(),
                &mut native_error,
                message.as_mut_ptr(),
                message.len() as SQLSMALLINT,
                &mut length,
            )
        };
        let sql_state = (return_code == SQL_SUCCESS || return_code == SQL_SUCCESS_WITH_INFO)
            .then(|| String::from_utf8_lossy(&state[..5]).into_owned());
        (return_code, sql_state)
    }

    fn diag_record_return(
        &self,
        handle_type: SQLSMALLINT,
        handle: SQLHANDLE,
        record: SQLSMALLINT,
    ) -> SQLRETURN {
        // SAFETY: null output buffers are allowed here because the call fails or
        // reports exhaustion before writing.
        unsafe {
            (self.get_diag_rec)(
                handle_type,
                handle,
                record,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
            )
        }
    }

    fn diag_number(&self, handle_type: SQLSMALLINT, handle: SQLHANDLE) -> (SQLRETURN, i32) {
        let mut count: SQLINTEGER = 0;
        let mut length: SQLSMALLINT = 0;
        // SAFETY: the buffer is sized for a SQLINTEGER diagnostic field.
        let return_code = unsafe {
            (self.get_diag_field)(
                handle_type,
                handle,
                0,
                SQL_DIAG_NUMBER,
                &mut count as *mut SQLINTEGER as SQLPOINTER,
                std::mem::size_of::<SQLINTEGER>() as SQLSMALLINT,
                &mut length,
            )
        };
        (return_code, count)
    }
}

/// Which SDK surface the harness drives.
#[derive(Clone, Debug)]
pub enum DriverMode {
    /// The linked SDK library (rlib).
    Library,
    /// A built driver DLL loaded at runtime.
    Dll(PathBuf),
}

impl DriverMode {
    /// The driver for this mode, shared by the CLI's lifecycle and replay runs.
    pub fn driver(&self) -> Result<Box<dyn DriverApi>, String> {
        match self {
            Self::Library => Ok(Box::new(LibraryDriver)),
            Self::Dll(path) => Ok(Box::new(DllDriver::load(path)?)),
        }
    }
}

/// Run the full lifecycle against each command and report per-sidecar results.
pub fn run_commands(mode: &DriverMode, commands: &[String]) -> Vec<(String, Result<(), String>)> {
    let driver = match mode.driver() {
        Ok(driver) => driver,
        Err(error) => {
            return commands
                .iter()
                .map(|command| (command.clone(), Err(error.clone())))
                .collect();
        }
    };

    commands
        .iter()
        .map(|command| {
            let outcome = catch_unwind(AssertUnwindSafe(|| {
                let config = SidecarConfig::from_command(command);
                run_ok_path(
                    driver.as_ref(),
                    &config,
                    Expectations {
                        report: false,
                        pidfile: false,
                    },
                );
            }));
            (
                command.clone(),
                outcome.map_err(|payload| panic_message(payload.as_ref())),
            )
        })
        .collect()
}

fn panic_message(payload: &(dyn Any + Send)) -> String {
    if let Some(message) = payload.downcast_ref::<&str>() {
        (*message).to_owned()
    } else if let Some(message) = payload.downcast_ref::<String>() {
        message.clone()
    } else {
        "unknown panic".to_owned()
    }
}

// -------------------------------------------------------------------------
// Library-level ODBC wrappers
// -------------------------------------------------------------------------

pub fn try_alloc_env() -> (SQLRETURN, SQLHENV) {
    let mut env: SQLHENV = std::ptr::null_mut();
    // SAFETY: the output pointer is valid; on failure the handle is null.
    let return_code = unsafe { SQLAllocHandle(SQL_HANDLE_ENV, std::ptr::null_mut(), &mut env) };
    (return_code, env)
}

pub fn alloc_env() -> SQLHENV {
    let (return_code, env) = try_alloc_env();
    assert_eq!(
        return_code, SQL_SUCCESS,
        "SQLAllocHandle(ENV) failed; is the sidecar built and configured?"
    );
    assert!(!env.is_null());
    env
}

pub fn try_alloc_dbc(env: SQLHENV) -> (SQLRETURN, SQLHDBC) {
    let mut dbc: SQLHDBC = std::ptr::null_mut();
    // SAFETY: the environment handle is live and the output pointer is valid.
    let return_code = unsafe { SQLAllocHandle(SQL_HANDLE_DBC, env, &mut dbc) };
    (return_code, dbc)
}

pub fn alloc_dbc(env: SQLHENV) -> SQLHDBC {
    let (return_code, dbc) = try_alloc_dbc(env);
    assert_eq!(return_code, SQL_SUCCESS, "SQLAllocHandle(DBC) failed");
    assert!(!dbc.is_null());
    dbc
}

pub fn set_env_attr(env: SQLHENV) -> SQLRETURN {
    // SAFETY: the handle is live and ValuePtr is the integer value itself.
    unsafe {
        SQLSetEnvAttr(
            env,
            SQL_ATTR_ODBC_VERSION,
            SQL_OV_ODBC3 as isize as SQLPOINTER,
            0,
        )
    }
}

/// `SQLSetEnvAttr` with an arbitrary attribute and value.
pub fn set_env_attr_raw(env: SQLHENV, attribute: SQLINTEGER, value: SQLLEN) -> SQLRETURN {
    // SAFETY: the handle is live and ValuePtr is the integer value itself.
    unsafe { SQLSetEnvAttr(env, attribute, value as SQLPOINTER, 0) }
}

/// Statement allocation on a connection handle.
pub fn try_alloc_stmt(dbc: SQLHDBC) -> (SQLRETURN, SQLHSTMT) {
    let mut stmt: SQLHSTMT = std::ptr::null_mut();
    // SAFETY: the connection handle is live and the output pointer is valid.
    let return_code = unsafe { SQLAllocHandle(SQL_HANDLE_STMT, dbc, &mut stmt) };
    (return_code, stmt)
}

/// The record-count diagnostic field.
pub fn diag_number(handle_type: SQLSMALLINT, handle: SQLHANDLE) -> (SQLRETURN, i32) {
    let mut count: SQLINTEGER = 0;
    let mut length: SQLSMALLINT = 0;
    // SAFETY: the buffer is sized for a SQLINTEGER diagnostic field.
    let return_code = unsafe {
        SQLGetDiagField(
            handle_type,
            handle,
            0,
            SQL_DIAG_NUMBER,
            &mut count as *mut SQLINTEGER as SQLPOINTER,
            std::mem::size_of::<SQLINTEGER>() as SQLSMALLINT,
            &mut length,
        )
    };
    (return_code, count)
}

pub fn driver_connect(dbc: SQLHDBC, input: &mut [u8], out: &mut [u8]) -> (SQLRETURN, SQLSMALLINT) {
    let mut out_len: SQLSMALLINT = 0;
    // SAFETY: input is NUL-terminated and out is writable for its length.
    let return_code = unsafe {
        SQLDriverConnect(
            dbc,
            std::ptr::null_mut(),
            input.as_mut_ptr(),
            SQL_NTS_LEN,
            out.as_mut_ptr(),
            out.len() as SQLSMALLINT,
            &mut out_len,
            SQL_DRIVER_NOPROMPT,
        )
    };
    (return_code, out_len)
}

pub fn sql_connect(dbc: SQLHDBC, server: &mut [u8], user: &mut [u8], auth: &mut [u8]) -> SQLRETURN {
    // SAFETY: all buffers are NUL-terminated.
    unsafe {
        SQLConnect(
            dbc,
            server.as_mut_ptr(),
            SQL_NTS_LEN,
            user.as_mut_ptr(),
            SQL_NTS_LEN,
            auth.as_mut_ptr(),
            SQL_NTS_LEN,
        )
    }
}

pub fn sql_connect_empty_dsn(dbc: SQLHDBC) -> SQLRETURN {
    let mut empty = b"\0".to_vec();
    // SAFETY: the DSN is NUL-terminated; null user/auth are tolerated.
    unsafe {
        SQLConnect(
            dbc,
            empty.as_mut_ptr(),
            SQL_NTS_LEN,
            std::ptr::null_mut(),
            0,
            std::ptr::null_mut(),
            0,
        )
    }
}

pub fn disconnect(dbc: SQLHDBC) -> SQLRETURN {
    // SAFETY: the handle is live.
    unsafe { SQLDisconnect(dbc) }
}

pub fn free_handle(handle_type: SQLSMALLINT, handle: SQLHANDLE) -> SQLRETURN {
    // SAFETY: the handle is live.
    unsafe { SQLFreeHandle(handle_type, handle) }
}

pub fn alloc_env_legacy() -> SQLHENV {
    let mut env: SQLHENV = std::ptr::null_mut();
    // SAFETY: the output pointer is valid.
    let return_code = unsafe { SQLAllocEnv(&mut env) };
    assert_eq!(return_code, SQL_SUCCESS, "SQLAllocEnv failed");
    env
}

pub fn alloc_connect_legacy(env: SQLHENV) -> SQLHDBC {
    let mut dbc: SQLHDBC = std::ptr::null_mut();
    // SAFETY: the environment handle is live and the output pointer is valid.
    let return_code = unsafe { SQLAllocConnect(env, &mut dbc) };
    assert_eq!(return_code, SQL_SUCCESS, "SQLAllocConnect failed");
    dbc
}

pub fn free_connect_legacy(dbc: SQLHDBC) -> SQLRETURN {
    // SAFETY: the handle is live.
    unsafe { SQLFreeConnect(dbc) }
}

pub fn free_env_legacy(env: SQLHENV) -> SQLRETURN {
    // SAFETY: the handle is live.
    unsafe { SQLFreeEnv(env) }
}

/// First diagnostic record as `SQLSTATE: message` (library-level).
pub fn diagnostics(handle_type: SQLSMALLINT, handle: SQLHANDLE) -> String {
    let mut state = [0u8; 6];
    let mut native_error: SQLINTEGER = 0;
    let mut message = [0u8; 512];
    let mut length: SQLSMALLINT = 0;

    // SAFETY: buffers are sized for the call.
    let return_code = unsafe {
        SQLGetDiagRec(
            handle_type,
            handle,
            1,
            state.as_mut_ptr(),
            &mut native_error,
            message.as_mut_ptr(),
            message.len() as SQLSMALLINT,
            &mut length,
        )
    };
    // SQL_SUCCESS_WITH_INFO still carries the record; only the message was
    // truncated to the buffer.
    if return_code != SQL_SUCCESS && return_code != SQL_SUCCESS_WITH_INFO {
        return format!("no diagnostic record (SQLGetDiagRec returned {return_code})");
    }
    format!(
        "{}: {}",
        String::from_utf8_lossy(&state[..5]),
        String::from_utf8_lossy(&message[..length as usize])
    )
}

/// The SQLSTATE of diagnostic record `record` (1-based), without the message
/// (library-level).
pub fn diag_record_state(
    handle_type: SQLSMALLINT,
    handle: SQLHANDLE,
    record: SQLSMALLINT,
) -> (SQLRETURN, Option<String>) {
    let mut state = [0u8; 6];
    let mut native_error: SQLINTEGER = 0;
    let mut message = [0u8; 512];
    let mut length: SQLSMALLINT = 0;

    // SAFETY: buffers are sized for the call.
    let return_code = unsafe {
        SQLGetDiagRec(
            handle_type,
            handle,
            record,
            state.as_mut_ptr(),
            &mut native_error,
            message.as_mut_ptr(),
            message.len() as SQLSMALLINT,
            &mut length,
        )
    };
    let sql_state = (return_code == SQL_SUCCESS || return_code == SQL_SUCCESS_WITH_INFO)
        .then(|| String::from_utf8_lossy(&state[..5]).into_owned());
    (return_code, sql_state)
}

/// Diagnostic record count/return code probe (library-level).
pub fn diag_record_return(
    handle_type: SQLSMALLINT,
    handle: SQLHANDLE,
    record: SQLSMALLINT,
) -> SQLRETURN {
    // SAFETY: null output buffers are allowed here because the call fails or
    // reports exhaustion before writing.
    unsafe {
        SQLGetDiagRec(
            handle_type,
            handle,
            record,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            0,
            std::ptr::null_mut(),
        )
    }
}

pub fn expect_success(return_code: SQLRETURN, what: &str) {
    assert!(
        return_code == SQL_SUCCESS || return_code == SQL_SUCCESS_WITH_INFO,
        "{what} returned {return_code} (expected success)"
    );
}

pub fn expect_sqlstate_with(
    driver: &dyn DriverApi,
    handle_type: SQLSMALLINT,
    handle: SQLHANDLE,
    expected: &str,
    what: &str,
) {
    let text = driver.diagnostics(handle_type, handle);
    assert!(
        text.starts_with(&format!("{expected}:")),
        "{what}: expected SQLSTATE {expected}, got {text}"
    );
}

pub fn expect_sqlstate(handle_type: SQLSMALLINT, handle: SQLHANDLE, expected: &str, what: &str) {
    expect_sqlstate_with(&LibraryDriver, handle_type, handle, expected, what);
}

#[cfg(windows)]
pub fn process_exited(pid: u32) -> bool {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{
        OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE, WaitForSingleObject,
    };

    const WAIT_OBJECT_0: u32 = 0;

    // SAFETY: the pid came from the sidecar's own pid file.
    let handle = unsafe {
        OpenProcess(
            PROCESS_SYNCHRONIZE | PROCESS_QUERY_LIMITED_INFORMATION,
            0,
            pid,
        )
    };
    if handle.is_null() {
        return true;
    }

    // SAFETY: `handle` is a valid process handle with SYNCHRONIZE access.
    let wait = unsafe { WaitForSingleObject(handle, 0) };
    // SAFETY: `handle` is valid and owned here.
    unsafe { CloseHandle(handle) };
    wait == WAIT_OBJECT_0
}

#[cfg(not(windows))]
pub fn process_exited(_pid: u32) -> bool {
    true
}

// -------------------------------------------------------------------------
// Shared lifecycle scenario
// -------------------------------------------------------------------------

/// Exercise the operations every sidecar must implement.
///
/// Allocates an environment (spawning the sidecar), sets the ODBC version,
/// allocates two connections that share the process, connects/disconnects, and
/// frees everything. Sidecar-specific expectations (report file, pid file) are
/// opt-in because the demo samples do not implement them.
pub fn run_ok_path(driver: &dyn DriverApi, config: &SidecarConfig, expectations: Expectations) {
    let (alloc_return, env) = driver.try_alloc_env();
    assert_eq!(
        alloc_return, SQL_SUCCESS,
        "SQLAllocHandle(ENV) failed; is the sidecar built and configured?"
    );
    let pid = if expectations.pidfile {
        Some(config.read_pid())
    } else {
        None
    };

    assert_eq!(
        driver.set_env_attr(env),
        SQL_SUCCESS,
        "SQLSetEnvAttr failed"
    );

    let (dbc1_return, dbc1) = driver.try_alloc_dbc(env);
    assert_eq!(dbc1_return, SQL_SUCCESS, "SQLAllocHandle(DBC 1) failed");
    let (dbc2_return, dbc2) = driver.try_alloc_dbc(env);
    assert_eq!(dbc2_return, SQL_SUCCESS, "SQLAllocHandle(DBC 2) failed");

    let connection_string = b"DSN=mock;UID=user;PWD=secret;\0";
    let expected = "DSN=mock;UID=user;PWD=secret;";
    let mut out = [0u8; 128];

    let mut input = connection_string.to_vec();
    let (first, length) = driver.driver_connect(dbc1, &mut input, &mut out);
    assert_eq!(
        first,
        SQL_SUCCESS,
        "SQLDriverConnect failed: {}",
        driver.diagnostics(SQL_HANDLE_DBC, dbc1)
    );
    assert_eq!(length as usize, expected.len());
    assert_eq!(&out[..expected.len()], expected.as_bytes());

    let mut input = connection_string.to_vec();
    let (second, _) = driver.driver_connect(dbc2, &mut input, &mut out);
    assert_eq!(
        second,
        SQL_SUCCESS,
        "second connection failed: {}",
        driver.diagnostics(SQL_HANDLE_DBC, dbc2)
    );

    if expectations.report {
        let reported = config.reported();
        assert!(
            reported.lines().filter(|line| *line == expected).count() >= 2,
            "the sidecar did not receive both connection strings: {reported:?}"
        );
    }

    if let Some(pid) = pid {
        // Allocating and connecting a second connection must not spawn another
        // sidecar; a new child would overwrite the pid file.
        assert_eq!(
            config.read_pid(),
            pid,
            "a second sidecar was spawned for the same environment"
        );
    }

    // Connecting an already-open connection is an error.
    let mut input = connection_string.to_vec();
    let (reconnect, _) = driver.driver_connect(dbc1, &mut input, &mut out);
    assert_eq!(reconnect, SQL_ERROR);
    expect_sqlstate_with(driver, SQL_HANDLE_DBC, dbc1, "08002", "reconnect");

    // An environment with live connections cannot be freed.
    assert_eq!(driver.free_handle(SQL_HANDLE_ENV, env), SQL_ERROR);
    expect_sqlstate_with(
        driver,
        SQL_HANDLE_ENV,
        env,
        "HY010",
        "free env with connections",
    );

    // Disconnecting leaves the sidecar process running.
    expect_success(driver.disconnect(dbc2), "SQLDisconnect");
    if let Some(pid) = pid {
        assert!(
            !process_exited(pid),
            "the sidecar exited on SQLDisconnect; it should live until SQLFreeEnv"
        );
    }
    assert_eq!(driver.disconnect(dbc2), SQL_ERROR);
    expect_sqlstate_with(driver, SQL_HANDLE_DBC, dbc2, "08003", "second disconnect");

    // A too-small output buffer reports truncation.
    let mut small = [0u8; 8];
    let mut input = connection_string.to_vec();
    let (truncated, small_len) = driver.driver_connect(dbc2, &mut input, &mut small);
    assert_eq!(truncated, SQL_SUCCESS_WITH_INFO);
    assert_eq!(small_len as usize, expected.len());
    assert_eq!(&small[..7], &expected.as_bytes()[..7]);
    assert_eq!(small[7], 0);
    expect_sqlstate_with(driver, SQL_HANDLE_DBC, dbc2, "01004", "truncated output");
    expect_success(driver.disconnect(dbc2), "SQLDisconnect after truncation");

    // Non-ASCII values survive the ANSI/UTF-8 boundary.
    let unicode = "DSN=café;";
    let unicode_bytes = encode_ansi(unicode);
    let expected_unicode = decode_ansi(&unicode_bytes);
    let mut unicode_input = unicode_bytes.clone();
    unicode_input.push(0);
    let mut unicode_out = [0u8; 128];
    let (unicode_return, unicode_len) =
        driver.driver_connect(dbc2, &mut unicode_input, &mut unicode_out);
    assert_eq!(
        unicode_return,
        SQL_SUCCESS,
        "non-ASCII connect failed: {}",
        driver.diagnostics(SQL_HANDLE_DBC, dbc2)
    );
    assert_eq!(unicode_len as usize, unicode_bytes.len());
    assert_eq!(&unicode_out[..unicode_len as usize], &unicode_bytes[..]);
    if expectations.report {
        let reported = config.reported();
        assert!(
            reported.lines().any(|line| line == expected_unicode),
            "the sidecar did not receive the UTF-8 connection string: expected {expected_unicode:?}, got {reported:?}"
        );
    }
    expect_success(driver.disconnect(dbc2), "SQLDisconnect after non-ASCII");

    // SQLConnect builds a connection string and opens through the same path.
    let mut server = b"mock\0".to_vec();
    let mut user = b"user\0".to_vec();
    let mut auth = b"secret\0".to_vec();
    expect_success(
        driver.sql_connect(dbc2, &mut server, &mut user, &mut auth),
        "SQLConnect",
    );
    expect_success(driver.disconnect(dbc2), "SQLDisconnect after SQLConnect");

    // Empty strings are rejected by the host before sending.
    let mut empty = b"\0".to_vec();
    let (empty_return, _) = driver.driver_connect(dbc2, &mut empty, &mut out);
    assert_eq!(empty_return, SQL_ERROR);
    expect_sqlstate_with(
        driver,
        SQL_HANDLE_DBC,
        dbc2,
        "08001",
        "empty connection string",
    );
    assert_eq!(driver.sql_connect_empty_dsn(dbc2), SQL_ERROR);
    expect_sqlstate_with(driver, SQL_HANDLE_DBC, dbc2, "IM002", "empty DSN");

    // Freeing the last connection and then the environment reaps the child.
    expect_success(
        driver.free_handle(SQL_HANDLE_DBC, dbc1),
        "SQLFreeHandle(DBC 1)",
    );
    expect_success(
        driver.free_handle(SQL_HANDLE_DBC, dbc2),
        "SQLFreeHandle(DBC 2)",
    );
    expect_success(
        driver.free_handle(SQL_HANDLE_ENV, env),
        "SQLFreeHandle(ENV)",
    );
    if let Some(pid) = pid {
        assert!(
            process_exited(pid),
            "sidecar process {pid} is still running after SQLFreeHandle(ENV)"
        );
    }
}
