//! Opt-in Driver Manager lifecycle run through `odbc32.dll`.
//!
//! This tier is not part of `scripts/test.ps1`; it needs a driver and DSN that
//! are registered with the Windows Driver Manager. The wrapper is shared with
//! the follow-up DM query and diagnostics tasks, which extend it with statement
//! entrypoints; only environment and connection lifecycle calls are resolved
//! here.

/// The result of a Driver Manager lifecycle run.
///
/// A skip is a successful exit: the host or the registration is unavailable,
/// not the driver.
#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    Pass,
    Skip(String),
    Failure,
}

impl Outcome {
    /// Whether the harness should exit 0 for this outcome.
    pub fn succeeded(&self) -> bool {
        !matches!(self, Self::Failure)
    }
}

/// Run the Driver Manager connect lifecycle against a registered DSN.
///
/// The run prints `PASS` per step, `SKIP` when the host or the registration is
/// unavailable, and `FAIL` with the first diagnostic record otherwise.
#[cfg(windows)]
pub use windows::{DiagnosticRecord, DriverManager, run_lifecycle};

/// Run the Driver Manager connect lifecycle against a registered DSN.
#[cfg(not(windows))]
pub fn run_lifecycle(_dsn: &str) -> Outcome {
    skip("the Driver Manager tier requires Windows".to_owned())
}

fn skip(reason: String) -> Outcome {
    println!("SKIP: {reason}");
    Outcome::Skip(reason)
}

#[cfg(windows)]
mod windows {
    use std::ffi::c_void;

    use flex_odbc::odbc::{
        SQL_ATTR_ODBC_VERSION, SQL_ERROR, SQL_HANDLE_DBC, SQL_HANDLE_ENV, SQL_NTS, SQL_NULL_HANDLE,
        SQL_OV_ODBC3, SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQLCHAR, SQLHANDLE, SQLINTEGER,
        SQLRETURN, SQLSMALLINT,
    };
    use flex_odbc::platform::decode_ansi;
    use libloading::Library;

    use super::{Outcome, skip};
    use crate::SAMPLE_DATA_ENV;

    type AllocHandleFn =
        unsafe extern "system" fn(SQLSMALLINT, SQLHANDLE, *mut SQLHANDLE) -> SQLRETURN;
    type SetEnvAttrFn =
        unsafe extern "system" fn(SQLHANDLE, SQLINTEGER, *mut c_void, SQLINTEGER) -> SQLRETURN;
    type ConnectWFn = unsafe extern "system" fn(
        SQLHANDLE,
        *mut u16,
        SQLSMALLINT,
        *mut u16,
        SQLSMALLINT,
        *mut u16,
        SQLSMALLINT,
    ) -> SQLRETURN;
    type DisconnectFn = unsafe extern "system" fn(SQLHANDLE) -> SQLRETURN;
    type FreeHandleFn = unsafe extern "system" fn(SQLSMALLINT, SQLHANDLE) -> SQLRETURN;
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

    /// Diagnostic message buffer size, matching the capture tool.
    const DIAG_MESSAGE_LENGTH: usize = 1024;

    /// One diagnostic record returned by `SQLGetDiagRec`.
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct DiagnosticRecord {
        pub sql_state: String,
        pub native_error: SQLINTEGER,
        pub message: String,
    }

    /// The Driver Manager entrypoints used by the lifecycle run.
    pub struct DriverManager {
        _library: Library,
        alloc_handle: AllocHandleFn,
        set_env_attr: SetEnvAttrFn,
        connect_w: ConnectWFn,
        disconnect: DisconnectFn,
        free_handle: FreeHandleFn,
        get_diag_rec: GetDiagRecFn,
    }

    impl DriverManager {
        /// Load `odbc32.dll` and resolve the lifecycle entrypoints.
        pub fn load() -> Result<Self, String> {
            // SAFETY: loading the system Driver Manager is inherently unsafe;
            // the symbols are resolved with their ODBC signatures below.
            let library = unsafe { Library::new("odbc32.dll") }
                .map_err(|error| format!("could not load odbc32.dll: {error}"))?;

            let alloc_handle = symbol::<AllocHandleFn>(&library, b"SQLAllocHandle\0")?;
            let set_env_attr = symbol::<SetEnvAttrFn>(&library, b"SQLSetEnvAttr\0")?;
            let connect_w = symbol::<ConnectWFn>(&library, b"SQLConnectW\0")?;
            let disconnect = symbol::<DisconnectFn>(&library, b"SQLDisconnect\0")?;
            let free_handle = symbol::<FreeHandleFn>(&library, b"SQLFreeHandle\0")?;
            let get_diag_rec = symbol::<GetDiagRecFn>(&library, b"SQLGetDiagRec\0")?;

            Ok(Self {
                _library: library,
                alloc_handle,
                set_env_attr,
                connect_w,
                disconnect,
                free_handle,
                get_diag_rec,
            })
        }

        /// `SQLAllocHandle`, returning the return code and the output handle.
        pub fn alloc_handle(
            &self,
            handle_type: SQLSMALLINT,
            input: SQLHANDLE,
        ) -> (SQLRETURN, SQLHANDLE) {
            let mut output: SQLHANDLE = SQL_NULL_HANDLE;
            // SAFETY: `input` is null or a live parent handle for `handle_type`,
            // and `output` is writable.
            let return_code = unsafe { (self.alloc_handle)(handle_type, input, &mut output) };
            (return_code, output)
        }

        /// `SQLSetEnvAttr` with an integer attribute value.
        pub fn set_env_attr(
            &self,
            env: SQLHANDLE,
            attribute: SQLINTEGER,
            value: SQLINTEGER,
        ) -> SQLRETURN {
            // SAFETY: `env` is a live environment handle and integer attribute
            // values are passed as the pointer value itself, as ODBC specifies.
            unsafe { (self.set_env_attr)(env, attribute, value as *mut c_void, 0) }
        }

        /// `SQLConnectW` with only a data source name.
        pub fn connect_w(&self, dbc: SQLHANDLE, dsn: &str) -> SQLRETURN {
            let mut dsn = wide(dsn);
            // SAFETY: `dbc` is live, the DSN is NUL-terminated UTF-16, and the
            // user name and authentication arguments are null with zero lengths.
            unsafe {
                (self.connect_w)(
                    dbc,
                    dsn.as_mut_ptr(),
                    SQL_NTS,
                    std::ptr::null_mut(),
                    0,
                    std::ptr::null_mut(),
                    0,
                )
            }
        }

        /// `SQLDisconnect`.
        pub fn disconnect(&self, dbc: SQLHANDLE) -> SQLRETURN {
            // SAFETY: `dbc` is a live connection handle.
            unsafe { (self.disconnect)(dbc) }
        }

        /// `SQLFreeHandle`.
        pub fn free_handle(&self, handle_type: SQLSMALLINT, handle: SQLHANDLE) -> SQLRETURN {
            // SAFETY: `handle` is a live handle of `handle_type`.
            unsafe { (self.free_handle)(handle_type, handle) }
        }

        /// Every diagnostic record on a handle, in record order.
        pub fn diagnostics(
            &self,
            handle_type: SQLSMALLINT,
            handle: SQLHANDLE,
        ) -> Vec<DiagnosticRecord> {
            let mut records = Vec::new();
            if handle.is_null() {
                return records;
            }

            let mut number: SQLSMALLINT = 1;
            loop {
                let mut state = [0; 6];
                let mut native_error: SQLINTEGER = 0;
                let mut message = vec![0; DIAG_MESSAGE_LENGTH];
                let mut text_length: SQLSMALLINT = 0;
                // SAFETY: the handle is live, the buffers are writable for
                // their stated lengths, and `number` starts at 1.
                let return_code = unsafe {
                    (self.get_diag_rec)(
                        handle_type,
                        handle,
                        number,
                        state.as_mut_ptr(),
                        &mut native_error,
                        message.as_mut_ptr(),
                        message.len() as SQLSMALLINT,
                        &mut text_length,
                    )
                };
                if return_code != SQL_SUCCESS && return_code != SQL_SUCCESS_WITH_INFO {
                    break;
                }

                let length = usize::try_from(text_length).unwrap_or(0).min(message.len());
                let message = nul_terminated(&message[..length]);
                records.push(DiagnosticRecord {
                    sql_state: ascii(&state),
                    native_error,
                    message: decode_ansi(message),
                });
                number += 1;
            }
            records
        }
    }

    /// Resolve one ODBC entrypoint, naming it in the error when it is absent.
    fn symbol<T: Copy>(library: &Library, name: &[u8]) -> Result<T, String> {
        // SAFETY: the caller names an ODBC entrypoint with its correct
        // signature, and the library outlives the copied pointer.
        unsafe {
            library
                .get::<T>(name)
                .map(|symbol| *symbol)
                .map_err(|error| {
                    format!(
                        "could not load odbc32.dll: {} is missing ({error})",
                        String::from_utf8_lossy(&name[..name.len() - 1])
                    )
                })
        }
    }

    /// Run the environment -> connect -> disconnect -> free lifecycle.
    ///
    /// `FLEX_ODBC_SAMPLE_DATA` is set to the harness data directory when it is
    /// unset, exactly as a sidecar spawn does. `FLEX_ODBC_CONFIG` is never
    /// touched: an explicit value keeps precedence, and otherwise the driver
    /// discovers its properties beside the registered DLL.
    pub fn run_lifecycle(dsn: &str) -> Outcome {
        if std::env::var_os(SAMPLE_DATA_ENV).is_none() {
            // SAFETY: the harness run is sequential and the driver's sidecar
            // inherits this variable.
            unsafe {
                std::env::set_var(SAMPLE_DATA_ENV, crate::query_baselines::data_dir());
            }
        }

        let manager = match DriverManager::load() {
            Ok(manager) => manager,
            Err(error) => return skip(error),
        };

        let mut cleanup = Cleanup::new(&manager);

        let (return_code, env) = manager.alloc_handle(SQL_HANDLE_ENV, SQL_NULL_HANDLE);
        cleanup.env = env;
        if !passed(return_code) {
            return report_failure(
                &manager,
                SQL_HANDLE_ENV,
                env,
                "SQLAllocHandle(ENV)",
                return_code,
            );
        }
        println!("PASS  SQLAllocHandle(ENV)");

        let return_code = manager.set_env_attr(env, SQL_ATTR_ODBC_VERSION, SQL_OV_ODBC3);
        if !passed(return_code) {
            return report_failure(
                &manager,
                SQL_HANDLE_ENV,
                env,
                "SQLSetEnvAttr(SQL_ATTR_ODBC_VERSION, SQL_OV_ODBC3)",
                return_code,
            );
        }
        println!("PASS  SQLSetEnvAttr(SQL_ATTR_ODBC_VERSION, SQL_OV_ODBC3)");

        let (return_code, dbc) = manager.alloc_handle(SQL_HANDLE_DBC, env);
        cleanup.dbc = dbc;
        if !passed(return_code) {
            return report_failure(
                &manager,
                SQL_HANDLE_ENV,
                env,
                "SQLAllocHandle(DBC)",
                return_code,
            );
        }
        println!("PASS  SQLAllocHandle(DBC)");

        let return_code = manager.connect_w(dbc, dsn);
        if !passed(return_code) {
            let record = manager.diagnostics(SQL_HANDLE_DBC, dbc).into_iter().next();
            if let Some(record) = &record
                && provisioning_skip(return_code, Some(&record.sql_state))
            {
                return skip(format!(
                    "data source '{dsn}' is not registered ({} {}); run .\\scripts\\test-dm.ps1 -Provision",
                    record.sql_state, record.message
                ));
            }
            return report_record("SQLConnectW", record, return_code);
        }
        cleanup.connected = true;
        println!("PASS  SQLConnectW");

        let return_code = manager.disconnect(dbc);
        if !passed(return_code) {
            return report_failure(&manager, SQL_HANDLE_DBC, dbc, "SQLDisconnect", return_code);
        }
        cleanup.connected = false;
        println!("PASS  SQLDisconnect");

        let return_code = manager.free_handle(SQL_HANDLE_DBC, dbc);
        if !passed(return_code) {
            return report_failure(
                &manager,
                SQL_HANDLE_DBC,
                dbc,
                "SQLFreeHandle(DBC)",
                return_code,
            );
        }
        cleanup.dbc = SQL_NULL_HANDLE;
        println!("PASS  SQLFreeHandle(DBC)");

        let return_code = manager.free_handle(SQL_HANDLE_ENV, env);
        if !passed(return_code) {
            return report_failure(
                &manager,
                SQL_HANDLE_ENV,
                env,
                "SQLFreeHandle(ENV)",
                return_code,
            );
        }
        cleanup.env = SQL_NULL_HANDLE;
        println!("PASS  SQLFreeHandle(ENV)");

        Outcome::Pass
    }

    /// Best-effort teardown after a failure: disconnect when connected, then
    /// free the DBC and the ENV, ignoring return codes.
    struct Cleanup<'a> {
        manager: &'a DriverManager,
        env: SQLHANDLE,
        dbc: SQLHANDLE,
        connected: bool,
    }

    impl<'a> Cleanup<'a> {
        fn new(manager: &'a DriverManager) -> Self {
            Self {
                manager,
                env: SQL_NULL_HANDLE,
                dbc: SQL_NULL_HANDLE,
                connected: false,
            }
        }
    }

    impl Drop for Cleanup<'_> {
        fn drop(&mut self) {
            if self.connected && !self.dbc.is_null() {
                let _ = self.manager.disconnect(self.dbc);
            }
            if !self.dbc.is_null() {
                let _ = self.manager.free_handle(SQL_HANDLE_DBC, self.dbc);
            }
            if !self.env.is_null() {
                let _ = self.manager.free_handle(SQL_HANDLE_ENV, self.env);
            }
        }
    }

    /// Whether a Driver Manager failure means the environment is not
    /// provisioned: the data source or the driver it names is not registered.
    fn provisioning_skip(return_code: SQLRETURN, sql_state: Option<&str>) -> bool {
        return_code == SQL_ERROR && matches!(sql_state, Some("IM002" | "IM003"))
    }

    fn passed(return_code: SQLRETURN) -> bool {
        return_code == SQL_SUCCESS || return_code == SQL_SUCCESS_WITH_INFO
    }

    fn report_failure(
        manager: &DriverManager,
        handle_type: SQLSMALLINT,
        handle: SQLHANDLE,
        step: &str,
        return_code: SQLRETURN,
    ) -> Outcome {
        let record = manager.diagnostics(handle_type, handle).into_iter().next();
        report_record(step, record, return_code)
    }

    fn report_record(
        step: &str,
        record: Option<DiagnosticRecord>,
        return_code: SQLRETURN,
    ) -> Outcome {
        match record {
            Some(record) => println!("FAIL {step}: {} {}", record.sql_state, record.message),
            None => println!("FAIL {step}: no diagnostic (return code {return_code})"),
        }
        Outcome::Failure
    }

    /// UTF-16LE with a NUL terminator.
    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(std::iter::once(0)).collect()
    }

    /// Slice up to the first NUL byte.
    fn nul_terminated(bytes: &[u8]) -> &[u8] {
        &bytes[..bytes
            .iter()
            .position(|byte| *byte == 0)
            .unwrap_or(bytes.len())]
    }

    /// Decode a NUL-terminated SQLSTATE buffer.
    fn ascii(bytes: &[u8]) -> String {
        String::from_utf8_lossy(nul_terminated(bytes)).into_owned()
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn unregistered_data_source_and_driver_are_skips() {
            assert!(provisioning_skip(SQL_ERROR, Some("IM002")));
            assert!(provisioning_skip(SQL_ERROR, Some("IM003")));
        }

        #[test]
        fn driver_side_and_transport_errors_are_failures() {
            for state in ["IM004", "IM005", "IM006", "08001", "08S01", "HY000"] {
                assert!(
                    !provisioning_skip(SQL_ERROR, Some(state)),
                    "{state} must not be a skip"
                );
            }
            assert!(!provisioning_skip(SQL_ERROR, None));
        }

        #[test]
        fn a_successful_or_warning_return_is_never_a_skip() {
            assert!(!provisioning_skip(SQL_SUCCESS, Some("IM002")));
            assert!(!provisioning_skip(SQL_SUCCESS_WITH_INFO, Some("IM002")));
        }

        #[test]
        fn a_sqlstate_buffer_stops_at_the_first_nul() {
            assert_eq!(ascii(b"IM002\0"), "IM002");
            assert_eq!(ascii(b"IM002"), "IM002");
        }
    }
}
