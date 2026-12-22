//! Opt-in Driver Manager run through `odbc32.dll`.
//!
//! This tier is not part of `scripts/test.ps1`; it needs a driver and DSN that
//! are registered with the Windows Driver Manager. The run drives the connect
//! lifecycle and then the query flow (execute, result metadata, binding,
//! fetch, `SQLGetData`, NULL, and truncation) through the Driver Manager.

/// The result of a Driver Manager run.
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

/// The configuration shape the DM observation fails the host on.
///
/// The shape selects the `FLEX_ODBC_ODBCINST_ROOT` scratch tree and therefore
/// the host state the observation classifies against.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfigFailureShape {
    /// The base has no `flex-odbc` driver subkey: the host state is `IM002`.
    Missing,
    /// The `flex-odbc` subkey exists but is unusable: the host state is `IM001`.
    Unusable,
}

impl ConfigFailureShape {
    /// Parse the `--dm-config-failure` value.
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "missing" => Some(Self::Missing),
            "unusable" => Some(Self::Unusable),
            _ => None,
        }
    }

    /// The shape name used in output and in the `--dm-config-failure` value.
    pub fn name(self) -> &'static str {
        match self {
            Self::Missing => "missing",
            Self::Unusable => "unusable",
        }
    }

    /// The host SQLSTATE this shape's configuration failure produces; the
    /// classification baseline, not a required DM record.
    pub fn expected_host_state(self) -> &'static str {
        match self {
            Self::Missing => "IM002",
            Self::Unusable => "IM001",
        }
    }
}

/// Run the Driver Manager connect lifecycle and query coverage.
///
/// The run prints `PASS` per step, `SKIP` when the host or the registration is
/// unavailable, and `FAIL` with the first diagnostic record otherwise.
#[cfg(windows)]
pub use config_failure::run_config_failure;
#[cfg(windows)]
pub use windows::{DiagnosticRecord, DriverManager, run, run_with_baselines};

#[cfg(windows)]
mod config_failure;
#[cfg(windows)]
mod diagnostics;
#[cfg(windows)]
mod query;
#[cfg(windows)]
mod wide_entrypoint;

/// Run the Driver Manager config-failure observation for one shape.
#[cfg(not(windows))]
pub fn run_config_failure(_shape: ConfigFailureShape, _dsn: &str) -> Outcome {
    skip("the Driver Manager tier requires Windows".to_owned())
}

/// Run the Driver Manager connect lifecycle and query coverage.
#[cfg(not(windows))]
pub fn run(dsn: &str) -> Outcome {
    run_with_baselines(dsn, &crate::BaselinePaths::resolve(None).query)
}

/// Run the Driver Manager connect lifecycle and query coverage against the
/// query baselines at `query_baselines`.
#[cfg(not(windows))]
pub fn run_with_baselines(_dsn: &str, _query_baselines: &std::path::Path) -> Outcome {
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
        SQL_ATTR_ODBC_VERSION, SQL_DRIVER_NOPROMPT, SQL_DRIVER_ODBC_VER, SQL_ERROR, SQL_HANDLE_DBC,
        SQL_HANDLE_ENV, SQL_NTS, SQL_NULL_HANDLE, SQL_OV_ODBC3, SQL_SUCCESS, SQL_SUCCESS_WITH_INFO,
        SQLCHAR, SQLHANDLE, SQLHSTMT, SQLHWND, SQLINTEGER, SQLLEN, SQLPOINTER, SQLRETURN,
        SQLSMALLINT, SQLULEN, SQLUSMALLINT, SQLWCHAR,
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
    type DriverConnectWFn = unsafe extern "system" fn(
        SQLHANDLE,
        SQLHWND,
        *mut u16,
        SQLSMALLINT,
        *mut u16,
        SQLSMALLINT,
        *mut SQLSMALLINT,
        SQLUSMALLINT,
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
    type GetDiagRecWFn = unsafe extern "system" fn(
        SQLSMALLINT,
        SQLHANDLE,
        SQLSMALLINT,
        *mut SQLWCHAR,
        *mut SQLINTEGER,
        *mut SQLWCHAR,
        SQLSMALLINT,
        *mut SQLSMALLINT,
    ) -> SQLRETURN;
    type GetDiagFieldFn = unsafe extern "system" fn(
        SQLSMALLINT,
        SQLHANDLE,
        SQLSMALLINT,
        SQLSMALLINT,
        SQLPOINTER,
        SQLSMALLINT,
        *mut SQLSMALLINT,
    ) -> SQLRETURN;
    type ExecDirectFn = unsafe extern "system" fn(SQLHSTMT, *mut SQLCHAR, SQLINTEGER) -> SQLRETURN;
    type ExecDirectWFn =
        unsafe extern "system" fn(SQLHSTMT, *mut SQLWCHAR, SQLINTEGER) -> SQLRETURN;
    type NumResultColsFn = unsafe extern "system" fn(SQLHSTMT, *mut SQLSMALLINT) -> SQLRETURN;
    type DescribeColFn = unsafe extern "system" fn(
        SQLHSTMT,
        SQLUSMALLINT,
        *mut SQLCHAR,
        SQLSMALLINT,
        *mut SQLSMALLINT,
        *mut SQLSMALLINT,
        *mut SQLULEN,
        *mut SQLSMALLINT,
        *mut SQLSMALLINT,
    ) -> SQLRETURN;
    type DescribeColWFn = unsafe extern "system" fn(
        SQLHSTMT,
        SQLUSMALLINT,
        *mut SQLWCHAR,
        SQLSMALLINT,
        *mut SQLSMALLINT,
        *mut SQLSMALLINT,
        *mut SQLULEN,
        *mut SQLSMALLINT,
        *mut SQLSMALLINT,
    ) -> SQLRETURN;
    type ColAttributeFn = unsafe extern "system" fn(
        SQLHSTMT,
        SQLUSMALLINT,
        SQLUSMALLINT,
        SQLPOINTER,
        SQLSMALLINT,
        *mut SQLSMALLINT,
        *mut SQLLEN,
    ) -> SQLRETURN;
    type RowCountFn = unsafe extern "system" fn(SQLHSTMT, *mut SQLLEN) -> SQLRETURN;
    type BindColFn = unsafe extern "system" fn(
        SQLHSTMT,
        SQLUSMALLINT,
        SQLSMALLINT,
        SQLPOINTER,
        SQLLEN,
        *mut SQLLEN,
    ) -> SQLRETURN;
    type BindParameterFn = unsafe extern "system" fn(
        SQLHSTMT,
        SQLUSMALLINT,
        SQLSMALLINT,
        SQLSMALLINT,
        SQLSMALLINT,
        SQLULEN,
        SQLSMALLINT,
        SQLPOINTER,
        SQLLEN,
        *mut SQLLEN,
    ) -> SQLRETURN;
    type FetchFn = unsafe extern "system" fn(SQLHSTMT) -> SQLRETURN;
    type GetDataFn = unsafe extern "system" fn(
        SQLHSTMT,
        SQLUSMALLINT,
        SQLSMALLINT,
        SQLPOINTER,
        SQLLEN,
        *mut SQLLEN,
    ) -> SQLRETURN;
    type CloseCursorFn = unsafe extern "system" fn(SQLHSTMT) -> SQLRETURN;
    type GetInfoFn = unsafe extern "system" fn(
        SQLHANDLE,
        SQLUSMALLINT,
        SQLPOINTER,
        SQLSMALLINT,
        *mut SQLSMALLINT,
    ) -> SQLRETURN;

    /// Diagnostic message buffer size, matching the capture tool.
    const DIAG_MESSAGE_LENGTH: usize = 1024;

    /// `SQLGetDiagField`'s `SQL_DIAG_RETURNCODE` header identifier.
    const SQL_DIAG_RETURNCODE: SQLSMALLINT = 1;

    /// One diagnostic record returned by `SQLGetDiagRec`.
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct DiagnosticRecord {
        pub sql_state: String,
        pub native_error: SQLINTEGER,
        pub message: String,
    }

    /// One diagnostic record returned by `SQLGetDiagRecW`.
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct WideDiagnosticRecord {
        pub sql_state: String,
        pub native_error: SQLINTEGER,
        pub message: String,
        /// `TextLengthPtr`, in UTF-16 units.
        pub text_length: SQLSMALLINT,
    }

    /// The Driver Manager entrypoints used by the lifecycle and query runs.
    pub struct DriverManager {
        _library: Library,
        alloc_handle: AllocHandleFn,
        set_env_attr: SetEnvAttrFn,
        connect_w: ConnectWFn,
        driver_connect_w: DriverConnectWFn,
        disconnect: DisconnectFn,
        free_handle: FreeHandleFn,
        get_diag_rec: GetDiagRecFn,
        get_diag_rec_w: GetDiagRecWFn,
        get_diag_field: GetDiagFieldFn,
        get_diag_field_w: GetDiagFieldFn,
        exec_direct: ExecDirectFn,
        exec_direct_w: ExecDirectWFn,
        num_result_cols: NumResultColsFn,
        describe_col: DescribeColFn,
        describe_col_w: DescribeColWFn,
        col_attribute: ColAttributeFn,
        col_attribute_w: ColAttributeFn,
        row_count: RowCountFn,
        bind_col: BindColFn,
        bind_parameter: BindParameterFn,
        fetch: FetchFn,
        get_data: GetDataFn,
        close_cursor: CloseCursorFn,
        get_info: GetInfoFn,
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
            let driver_connect_w = symbol::<DriverConnectWFn>(&library, b"SQLDriverConnectW\0")?;
            let disconnect = symbol::<DisconnectFn>(&library, b"SQLDisconnect\0")?;
            let free_handle = symbol::<FreeHandleFn>(&library, b"SQLFreeHandle\0")?;
            let get_diag_rec = symbol::<GetDiagRecFn>(&library, b"SQLGetDiagRec\0")?;
            let get_diag_rec_w = symbol::<GetDiagRecWFn>(&library, b"SQLGetDiagRecW\0")?;
            let get_diag_field = symbol::<GetDiagFieldFn>(&library, b"SQLGetDiagField\0")?;
            let get_diag_field_w = symbol::<GetDiagFieldFn>(&library, b"SQLGetDiagFieldW\0")?;
            let exec_direct = symbol::<ExecDirectFn>(&library, b"SQLExecDirect\0")?;
            let exec_direct_w = symbol::<ExecDirectWFn>(&library, b"SQLExecDirectW\0")?;
            let num_result_cols = symbol::<NumResultColsFn>(&library, b"SQLNumResultCols\0")?;
            let describe_col = symbol::<DescribeColFn>(&library, b"SQLDescribeCol\0")?;
            let describe_col_w = symbol::<DescribeColWFn>(&library, b"SQLDescribeColW\0")?;
            let col_attribute = symbol::<ColAttributeFn>(&library, b"SQLColAttribute\0")?;
            let col_attribute_w = symbol::<ColAttributeFn>(&library, b"SQLColAttributeW\0")?;
            let row_count = symbol::<RowCountFn>(&library, b"SQLRowCount\0")?;
            let bind_col = symbol::<BindColFn>(&library, b"SQLBindCol\0")?;
            let bind_parameter = symbol::<BindParameterFn>(&library, b"SQLBindParameter\0")?;
            let fetch = symbol::<FetchFn>(&library, b"SQLFetch\0")?;
            let get_data = symbol::<GetDataFn>(&library, b"SQLGetData\0")?;
            let close_cursor = symbol::<CloseCursorFn>(&library, b"SQLCloseCursor\0")?;
            let get_info = symbol::<GetInfoFn>(&library, b"SQLGetInfo\0")?;

            Ok(Self {
                _library: library,
                alloc_handle,
                set_env_attr,
                connect_w,
                driver_connect_w,
                disconnect,
                free_handle,
                get_diag_rec,
                get_diag_rec_w,
                get_diag_field,
                get_diag_field_w,
                exec_direct,
                exec_direct_w,
                num_result_cols,
                describe_col,
                describe_col_w,
                col_attribute,
                col_attribute_w,
                row_count,
                bind_col,
                bind_parameter,
                fetch,
                get_data,
                close_cursor,
                get_info,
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

        /// `SQLDriverConnectW` with `DSN=<dsn>;` and `SQL_DRIVER_NOPROMPT`.
        pub fn driver_connect_w(&self, dbc: SQLHANDLE, dsn: &str) -> SQLRETURN {
            let mut input = wide(&format!("DSN={dsn};"));
            let mut output = vec![0u16; 1024];
            let mut output_length: SQLSMALLINT = 0;
            // SAFETY: `dbc` is live, the input is NUL-terminated UTF-16, the
            // output buffer is writable for its stated length in UTF-16 units,
            // and prompting is disabled.
            unsafe {
                (self.driver_connect_w)(
                    dbc,
                    std::ptr::null_mut(),
                    input.as_mut_ptr(),
                    SQL_NTS,
                    output.as_mut_ptr(),
                    1024,
                    &mut output_length,
                    SQL_DRIVER_NOPROMPT,
                )
            }
        }

        /// `SQLDriverConnectW` with `SQL_DRIVER_NOPROMPT` and explicit
        /// arguments.
        ///
        /// `input` is passed as a NUL-terminated UTF-16 string or a null
        /// pointer; `input_length` and `buffer_length` are passed through
        /// unchanged, so a negative length outside `SQL_NTS` reaches the
        /// driver. Returns the return code, the decoded output text (or `None`
        /// for a null output buffer) and `StringLength2Ptr`.
        pub fn driver_connect_w_units(
            &self,
            dbc: SQLHANDLE,
            input: Option<&str>,
            input_length: SQLSMALLINT,
            mut output_units: Option<&mut [u16]>,
            buffer_length: SQLSMALLINT,
        ) -> (SQLRETURN, Option<String>, SQLSMALLINT) {
            let mut input_buffer = input.map(wide);
            let input_pointer = match input_buffer.as_mut() {
                Some(buffer) => buffer.as_mut_ptr(),
                None => std::ptr::null_mut(),
            };
            let mut output_length: SQLSMALLINT = 0;
            let output_pointer = match output_units.as_deref_mut() {
                Some(buffer) => buffer.as_mut_ptr(),
                None => std::ptr::null_mut(),
            };
            // SAFETY: `dbc` is live; the input pointer is null or a
            // NUL-terminated UTF-16 buffer; the output pointer is null or
            // writable for `buffer_length` units when it is non-negative; and
            // prompting is disabled.
            let return_code = unsafe {
                (self.driver_connect_w)(
                    dbc,
                    std::ptr::null_mut(),
                    input_pointer,
                    input_length,
                    output_pointer,
                    buffer_length,
                    &mut output_length,
                    SQL_DRIVER_NOPROMPT,
                )
            };
            let text = match output_units {
                Some(buffer) if passed(return_code) => Some(wide_text(buffer)),
                _ => None,
            };
            (return_code, text, output_length)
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
                let (return_code, record, _) = self.get_diag_rec(
                    handle_type,
                    handle,
                    number,
                    DIAG_MESSAGE_LENGTH as SQLSMALLINT,
                );
                let Some(record) = record.filter(|_| passed(return_code)) else {
                    break;
                };
                records.push(record);
                number += 1;
            }
            records
        }

        /// `SQLGetDiagRec` for one record with an explicit message buffer
        /// length in ANSI bytes. Returns the return code, the record when the
        /// call passed, and `TextLengthPtr`.
        pub fn get_diag_rec(
            &self,
            handle_type: SQLSMALLINT,
            handle: SQLHANDLE,
            rec_number: SQLSMALLINT,
            message_length: SQLSMALLINT,
        ) -> (SQLRETURN, Option<DiagnosticRecord>, SQLSMALLINT) {
            let mut state = [0u8; 6];
            let mut native_error: SQLINTEGER = 0;
            let mut message = vec![0u8; usize::try_from(message_length).unwrap_or(0).max(1)];
            let mut text_length: SQLSMALLINT = 0;
            // SAFETY: the handle is live, the buffers are writable for their
            // stated lengths, and the message buffer is at least one byte.
            let return_code = unsafe {
                (self.get_diag_rec)(
                    handle_type,
                    handle,
                    rec_number,
                    state.as_mut_ptr(),
                    &mut native_error,
                    message.as_mut_ptr(),
                    message_length,
                    &mut text_length,
                )
            };
            let record = passed(return_code).then(|| DiagnosticRecord {
                sql_state: ascii(&state),
                native_error,
                message: decode_ansi(nul_terminated(&message)),
            });
            (return_code, record, text_length)
        }

        /// `SQLGetDiagRecW` for one record with an explicit message buffer
        /// length in `SQLWCHAR` units.
        pub fn get_diag_rec_w(
            &self,
            handle_type: SQLSMALLINT,
            handle: SQLHANDLE,
            rec_number: SQLSMALLINT,
            message_length: SQLSMALLINT,
        ) -> (SQLRETURN, Option<WideDiagnosticRecord>) {
            let mut state = [0u16; 6];
            let mut native_error: SQLINTEGER = 0;
            let mut message = vec![0u16; usize::try_from(message_length).unwrap_or(0).max(1)];
            let mut text_length: SQLSMALLINT = 0;
            // SAFETY: the handle is live, the buffers are writable for their
            // stated lengths in UTF-16 units, and the message buffer is at
            // least one unit.
            let return_code = unsafe {
                (self.get_diag_rec_w)(
                    handle_type,
                    handle,
                    rec_number,
                    state.as_mut_ptr(),
                    &mut native_error,
                    message.as_mut_ptr(),
                    message_length,
                    &mut text_length,
                )
            };
            let record = passed(return_code).then(|| WideDiagnosticRecord {
                sql_state: wide_text(&state),
                native_error,
                message: wide_text(&message),
                text_length,
            });
            (return_code, record)
        }

        /// `SQLGetDiagField` for an integer field (`SQL_DIAG_NUMBER` or
        /// `SQL_DIAG_NATIVE`); `BufferLength` is ignored for integer types.
        pub fn get_diag_field_count(
            &self,
            handle_type: SQLSMALLINT,
            handle: SQLHANDLE,
            rec_number: SQLSMALLINT,
            identifier: SQLSMALLINT,
        ) -> (SQLRETURN, SQLINTEGER) {
            let mut value: SQLINTEGER = 0;
            // SAFETY: the handle is live and the integer output cell is
            // writable; integer fields ignore `BufferLength`.
            let return_code = unsafe {
                (self.get_diag_field)(
                    handle_type,
                    handle,
                    rec_number,
                    identifier,
                    (&mut value as *mut SQLINTEGER).cast(),
                    0,
                    std::ptr::null_mut(),
                )
            };
            (return_code, value)
        }

        /// `SQLGetDiagFieldW` for an integer field; `BufferLength` is ignored
        /// for integer types.
        pub fn get_diag_field_count_w(
            &self,
            handle_type: SQLSMALLINT,
            handle: SQLHANDLE,
            rec_number: SQLSMALLINT,
            identifier: SQLSMALLINT,
        ) -> (SQLRETURN, SQLINTEGER) {
            let mut value: SQLINTEGER = 0;
            // SAFETY: the handle is live and the integer output cell is
            // writable; integer fields ignore `BufferLength`.
            let return_code = unsafe {
                (self.get_diag_field_w)(
                    handle_type,
                    handle,
                    rec_number,
                    identifier,
                    (&mut value as *mut SQLINTEGER).cast(),
                    0,
                    std::ptr::null_mut(),
                )
            };
            (return_code, value)
        }

        /// `SQLGetDiagField` for `SQL_DIAG_RETURNCODE`, which is a
        /// `SQLRETURN`.
        pub fn get_diag_field_return_code(
            &self,
            handle_type: SQLSMALLINT,
            handle: SQLHANDLE,
            rec_number: SQLSMALLINT,
        ) -> (SQLRETURN, SQLRETURN) {
            let mut value: SQLRETURN = 0;
            // SAFETY: the handle is live and the `SQLRETURN` output cell is
            // writable; `RecNumber` is ignored for this header field.
            let return_code = unsafe {
                (self.get_diag_field)(
                    handle_type,
                    handle,
                    rec_number,
                    SQL_DIAG_RETURNCODE,
                    (&mut value as *mut SQLRETURN).cast(),
                    0,
                    std::ptr::null_mut(),
                )
            };
            (return_code, value)
        }

        /// `SQLGetDiagField` for a character field, in ANSI bytes. A negative
        /// `buffer_length` is passed through so the call can reject it.
        pub fn get_diag_field_character(
            &self,
            handle_type: SQLSMALLINT,
            handle: SQLHANDLE,
            rec_number: SQLSMALLINT,
            identifier: SQLSMALLINT,
            buffer_length: SQLSMALLINT,
        ) -> (SQLRETURN, Vec<u8>, SQLSMALLINT) {
            let mut buffer = vec![0u8; usize::try_from(buffer_length).unwrap_or(0).max(1)];
            let mut length: SQLSMALLINT = 0;
            // SAFETY: the handle is live and the text buffer is writable for
            // at least one byte; `buffer_length` is the caller's stated length.
            let return_code = unsafe {
                (self.get_diag_field)(
                    handle_type,
                    handle,
                    rec_number,
                    identifier,
                    buffer.as_mut_ptr().cast(),
                    buffer_length,
                    &mut length,
                )
            };
            (return_code, buffer, length)
        }

        /// `SQLGetDiagFieldW` for a character field, with a byte
        /// `buffer_length`; the buffer is sized in UTF-16 units.
        pub fn get_diag_field_character_w(
            &self,
            handle_type: SQLSMALLINT,
            handle: SQLHANDLE,
            rec_number: SQLSMALLINT,
            identifier: SQLSMALLINT,
            buffer_length: SQLSMALLINT,
        ) -> (SQLRETURN, Vec<u16>, SQLSMALLINT) {
            let units = (usize::try_from(buffer_length).unwrap_or(0) / 2).max(1);
            let mut buffer = vec![0u16; units];
            let mut length: SQLSMALLINT = 0;
            // SAFETY: the handle is live and the text buffer is writable for
            // `units` UTF-16 units; `buffer_length` is the caller's stated
            // byte length.
            let return_code = unsafe {
                (self.get_diag_field_w)(
                    handle_type,
                    handle,
                    rec_number,
                    identifier,
                    buffer.as_mut_ptr().cast(),
                    buffer_length,
                    &mut length,
                )
            };
            (return_code, buffer, length)
        }

        /// `SQLExecDirect` with a NUL-terminated ANSI statement.
        pub fn exec_direct(&self, stmt: SQLHSTMT, text: &[u8]) -> SQLRETURN {
            let mut text = text.to_vec();
            text.push(0);
            // SAFETY: `stmt` is live and `text` is NUL-terminated.
            unsafe { (self.exec_direct)(stmt, text.as_mut_ptr(), SQL_NTS as SQLINTEGER) }
        }

        /// `SQLExecDirectW` with a NUL-terminated UTF-16 statement.
        pub fn exec_direct_w(&self, stmt: SQLHSTMT, text: &str) -> SQLRETURN {
            let mut text = wide(text);
            // SAFETY: `stmt` is live and `text` is NUL-terminated UTF-16.
            unsafe { (self.exec_direct_w)(stmt, text.as_mut_ptr(), SQL_NTS as SQLINTEGER) }
        }

        /// `SQLNumResultCols`, returning the return code and the column count.
        pub fn num_result_cols(&self, stmt: SQLHSTMT) -> (SQLRETURN, SQLSMALLINT) {
            let mut count: SQLSMALLINT = 0;
            // SAFETY: `stmt` is live and `count` is writable.
            let return_code = unsafe { (self.num_result_cols)(stmt, &mut count) };
            (return_code, count)
        }

        /// `SQLDescribeCol` for one 1-based column.
        pub fn describe_col(
            &self,
            stmt: SQLHSTMT,
            column: SQLUSMALLINT,
            buffer_length: SQLSMALLINT,
        ) -> DescribedColumn {
            let mut name = name_buffer(buffer_length);
            let mut name_length: SQLSMALLINT = 0;
            let mut data_type: SQLSMALLINT = 0;
            let mut column_size: SQLULEN = 0;
            let mut decimal_digits: SQLSMALLINT = 0;
            let mut nullable: SQLSMALLINT = 0;
            // SAFETY: `stmt` is live and every output buffer is writable for
            // its stated length.
            let return_code = unsafe {
                (self.describe_col)(
                    stmt,
                    column,
                    name.as_mut_ptr(),
                    buffer_length,
                    &mut name_length,
                    &mut data_type,
                    &mut column_size,
                    &mut decimal_digits,
                    &mut nullable,
                )
            };
            DescribedColumn {
                return_code,
                name: passed(return_code).then(|| decode_ansi(nul_terminated(&name))),
                name_length,
                data_type,
                column_size,
                decimal_digits,
                nullable,
            }
        }

        /// `SQLDescribeColW` for one 1-based column.
        pub fn describe_col_w(
            &self,
            stmt: SQLHSTMT,
            column: SQLUSMALLINT,
            buffer_length: SQLSMALLINT,
        ) -> DescribedColumn {
            let mut name = name_buffer_wide(buffer_length);
            let mut name_length: SQLSMALLINT = 0;
            let mut data_type: SQLSMALLINT = 0;
            let mut column_size: SQLULEN = 0;
            let mut decimal_digits: SQLSMALLINT = 0;
            let mut nullable: SQLSMALLINT = 0;
            // SAFETY: `stmt` is live and every output buffer is writable for
            // its stated length in UTF-16 units.
            let return_code = unsafe {
                (self.describe_col_w)(
                    stmt,
                    column,
                    name.as_mut_ptr(),
                    buffer_length,
                    &mut name_length,
                    &mut data_type,
                    &mut column_size,
                    &mut decimal_digits,
                    &mut nullable,
                )
            };
            DescribedColumn {
                return_code,
                name: passed(return_code).then(|| wide_text(&name)),
                name_length,
                data_type,
                column_size,
                decimal_digits,
                nullable,
            }
        }

        /// `SQLColAttribute` for a numeric field.
        pub fn col_attribute_numeric(
            &self,
            stmt: SQLHSTMT,
            column: SQLUSMALLINT,
            field: SQLUSMALLINT,
        ) -> (SQLRETURN, SQLLEN) {
            let mut value: SQLLEN = 0;
            // SAFETY: `stmt` is live and the numeric output cell is writable;
            // a numeric field ignores the character pointer, buffer length, and
            // string length, so those are null/zero.
            let return_code = unsafe {
                (self.col_attribute)(
                    stmt,
                    column,
                    field,
                    std::ptr::null_mut(),
                    0,
                    std::ptr::null_mut(),
                    &mut value,
                )
            };
            (return_code, value)
        }

        /// `SQLColAttributeW` for a numeric field, with a raw `BufferLength`.
        ///
        /// The character pointer and string length are null, and the numeric
        /// output cell is writable; `buffer_length` is passed through so a
        /// numeric field can prove it ignores the character arguments.
        pub fn col_attribute_numeric_w(
            &self,
            stmt: SQLHSTMT,
            column: SQLUSMALLINT,
            field: SQLUSMALLINT,
            buffer_length: SQLSMALLINT,
        ) -> (SQLRETURN, SQLLEN) {
            let mut value: SQLLEN = 0;
            // SAFETY: `stmt` is live and the numeric output cell is writable;
            // the character pointer and string length are null.
            let return_code = unsafe {
                (self.col_attribute_w)(
                    stmt,
                    column,
                    field,
                    std::ptr::null_mut(),
                    buffer_length,
                    std::ptr::null_mut(),
                    &mut value,
                )
            };
            (return_code, value)
        }

        /// `SQLColAttribute` for a character field, in ANSI bytes.
        pub fn col_attribute_character(
            &self,
            stmt: SQLHSTMT,
            column: SQLUSMALLINT,
            field: SQLUSMALLINT,
            buffer_length: SQLSMALLINT,
        ) -> (SQLRETURN, Option<String>, SQLSMALLINT) {
            let mut buffer = name_buffer(buffer_length);
            let mut length: SQLSMALLINT = 0;
            // SAFETY: `stmt` is live and the text output buffer is writable for
            // its stated byte length.
            let return_code = unsafe {
                (self.col_attribute)(
                    stmt,
                    column,
                    field,
                    buffer.as_mut_ptr().cast(),
                    buffer_length,
                    &mut length,
                    std::ptr::null_mut(),
                )
            };
            let text = passed(return_code).then(|| decode_ansi(nul_terminated(&buffer)));
            (return_code, text, length)
        }

        /// `SQLColAttributeW` for a character field, in UTF-16 bytes.
        pub fn col_attribute_character_w(
            &self,
            stmt: SQLHSTMT,
            column: SQLUSMALLINT,
            field: SQLUSMALLINT,
            buffer_length: SQLSMALLINT,
        ) -> (SQLRETURN, Option<String>, SQLSMALLINT) {
            let units = usize::try_from(buffer_length).unwrap_or(0).div_ceil(2);
            let mut buffer = name_buffer_wide(SQLSMALLINT::try_from(units).unwrap_or(0));
            let mut length: SQLSMALLINT = 0;
            // SAFETY: `stmt` is live and the text output buffer is writable for
            // its stated byte length.
            let return_code = unsafe {
                (self.col_attribute_w)(
                    stmt,
                    column,
                    field,
                    buffer.as_mut_ptr().cast(),
                    buffer_length,
                    &mut length,
                    std::ptr::null_mut(),
                )
            };
            let text = passed(return_code).then(|| wide_text(&buffer));
            (return_code, text, length)
        }

        /// `SQLColAttributeW` for a character field, writing into the caller's
        /// buffer.
        ///
        /// `buffer` is the caller's buffer and `buffer_length` the raw byte
        /// count passed to the entrypoint, so an error path can show that
        /// nothing was written. The caller sizes `buffer` as
        /// `ceil(buffer_length / 2)` units. Returns the return code and
        /// `StringLengthPtr` without decoding.
        pub fn col_attribute_character_w_into(
            &self,
            stmt: SQLHSTMT,
            column: SQLUSMALLINT,
            field: SQLUSMALLINT,
            buffer: &mut [u16],
            buffer_length: SQLSMALLINT,
        ) -> (SQLRETURN, SQLSMALLINT) {
            let mut length: SQLSMALLINT = 0;
            // SAFETY: `stmt` is live and `buffer` is writable for at least
            // `ceil(buffer_length / 2)` units.
            let return_code = unsafe {
                (self.col_attribute_w)(
                    stmt,
                    column,
                    field,
                    buffer.as_mut_ptr().cast(),
                    buffer_length,
                    &mut length,
                    std::ptr::null_mut(),
                )
            };
            (return_code, length)
        }

        /// `SQLRowCount`.
        pub fn row_count(&self, stmt: SQLHSTMT) -> (SQLRETURN, SQLLEN) {
            let mut count: SQLLEN = 0;
            // SAFETY: `stmt` is live and the output cell is writable.
            let return_code = unsafe { (self.row_count)(stmt, &mut count) };
            (return_code, count)
        }

        /// `SQLBindCol` with a writable data buffer and indicator.
        pub fn bind_col(
            &self,
            stmt: SQLHSTMT,
            column: SQLUSMALLINT,
            target_type: SQLSMALLINT,
            target: &mut [u8],
            buffer_length: SQLLEN,
            indicator: &mut SQLLEN,
        ) -> SQLRETURN {
            // SAFETY: `stmt` is live and the data/indicator buffers outlive the
            // binding because the caller keeps them in scope for the fetch.
            unsafe {
                (self.bind_col)(
                    stmt,
                    column,
                    target_type,
                    target.as_mut_ptr().cast(),
                    buffer_length,
                    indicator,
                )
            }
        }

        /// `SQLBindParameter` with a writable value buffer and indicator.
        ///
        /// The caller keeps `value` and `indicator` alive until `SQLExecDirect`
        /// returns; the Driver Manager keeps the pointers, not copies.
        #[allow(clippy::too_many_arguments)]
        pub fn bind_parameter(
            &self,
            stmt: SQLHSTMT,
            number: SQLUSMALLINT,
            input_output_type: SQLSMALLINT,
            value_type: SQLSMALLINT,
            parameter_type: SQLSMALLINT,
            column_size: SQLULEN,
            decimal_digits: SQLSMALLINT,
            value: &mut [u8],
            buffer_length: SQLLEN,
            indicator: &mut SQLLEN,
        ) -> SQLRETURN {
            // SAFETY: `stmt` is live and the value/indicator buffers outlive the
            // binding because the caller keeps them in scope for the execute.
            unsafe {
                (self.bind_parameter)(
                    stmt,
                    number,
                    input_output_type,
                    value_type,
                    parameter_type,
                    column_size,
                    decimal_digits,
                    value.as_mut_ptr().cast(),
                    buffer_length,
                    indicator,
                )
            }
        }

        /// `SQLFetch`.
        pub fn fetch(&self, stmt: SQLHSTMT) -> SQLRETURN {
            // SAFETY: `stmt` is live.
            unsafe { (self.fetch)(stmt) }
        }

        /// `SQLGetData` into a writable target buffer.
        pub fn get_data(
            &self,
            stmt: SQLHSTMT,
            column: SQLUSMALLINT,
            target_type: SQLSMALLINT,
            target: &mut [u8],
            indicator: &mut SQLLEN,
        ) -> SQLRETURN {
            // SAFETY: `stmt` is live and the target buffer is writable for its
            // whole length.
            unsafe {
                (self.get_data)(
                    stmt,
                    column,
                    target_type,
                    target.as_mut_ptr().cast(),
                    target.len() as SQLLEN,
                    indicator,
                )
            }
        }

        /// `SQLCloseCursor`.
        pub fn close_cursor(&self, stmt: SQLHSTMT) -> SQLRETURN {
            // SAFETY: `stmt` is live.
            unsafe { (self.close_cursor)(stmt) }
        }

        /// `SQLGetInfo` into a writable ANSI buffer.
        pub fn get_info(
            &self,
            dbc: SQLHANDLE,
            info_type: SQLUSMALLINT,
            buffer: &mut [u8],
            length: &mut SQLSMALLINT,
        ) -> SQLRETURN {
            let buffer_length = SQLSMALLINT::try_from(buffer.len()).unwrap_or(SQLSMALLINT::MAX);
            // SAFETY: `dbc` is live, `buffer` is writable for its whole length,
            // and `length` is writable.
            unsafe {
                (self.get_info)(
                    dbc,
                    info_type,
                    buffer.as_mut_ptr().cast(),
                    buffer_length,
                    length,
                )
            }
        }
    }

    /// The output of one `SQLDescribeCol` or `SQLDescribeColW` call.
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct DescribedColumn {
        pub return_code: SQLRETURN,
        pub name: Option<String>,
        pub name_length: SQLSMALLINT,
        pub data_type: SQLSMALLINT,
        pub column_size: SQLULEN,
        pub decimal_digits: SQLSMALLINT,
        pub nullable: SQLSMALLINT,
    }

    /// A writable ANSI name buffer of at least one byte.
    fn name_buffer(buffer_length: SQLSMALLINT) -> Vec<u8> {
        vec![0u8; usize::try_from(buffer_length).unwrap_or(0).max(1)]
    }

    /// A writable UTF-16 name buffer of at least one unit.
    fn name_buffer_wide(buffer_length: SQLSMALLINT) -> Vec<u16> {
        vec![0u16; usize::try_from(buffer_length).unwrap_or(0).max(1)]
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

    /// Run the environment -> connect -> query coverage -> disconnect -> free
    /// flow.
    ///
    /// `FLEX_ODBC_SAMPLE_DATA` is set to the harness data directory when it is
    /// unset, exactly as a sidecar spawn does. The driver reads its values from
    /// the registered `ODBCINST.INI` driver key.
    pub fn run(dsn: &str) -> Outcome {
        run_with_baselines(dsn, &crate::BaselinePaths::resolve(None).query)
    }

    /// Run the environment -> connect -> query coverage -> disconnect -> free
    /// flow with the query baselines loaded from `query_baselines`.
    pub fn run_with_baselines(dsn: &str, query_baselines: &std::path::Path) -> Outcome {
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

        let mut version = [0u8; 12];
        let mut version_length: SQLSMALLINT = 0;
        let return_code =
            manager.get_info(dbc, SQL_DRIVER_ODBC_VER, &mut version, &mut version_length);
        if !passed(return_code) {
            return report_failure(
                &manager,
                SQL_HANDLE_DBC,
                dbc,
                "SQLGetInfo(SQL_DRIVER_ODBC_VER)",
                return_code,
            );
        }
        let value = decode_ansi(nul_terminated(&version));
        if value != "03.50" {
            println!("FAIL  SQLGetInfo(SQL_DRIVER_ODBC_VER): expected 03.50, got {value:?}");
            return Outcome::Failure;
        }
        println!("PASS  SQLGetInfo(SQL_DRIVER_ODBC_VER) = {value}");

        let cases = match crate::query_baselines::load_query_cases(query_baselines) {
            Ok(cases) => cases,
            Err(error) => {
                println!("FAIL query baselines: {error}");
                return Outcome::Failure;
            }
        };
        if let Err(failure) = super::query::run_coverage(&manager, dbc, &cases) {
            println!("FAIL {}:\n    {}", failure.step, failure.detail);
            return Outcome::Failure;
        }

        if let Err(failure) = super::wide_entrypoint::run_coverage(&manager, env, dbc, dsn) {
            println!("FAIL {}:\n    {}", failure.step, failure.detail);
            return Outcome::Failure;
        }

        if let Err(failure) = super::diagnostics::run_diagnostics(&manager, dbc, &cases) {
            println!("FAIL {}: {}", failure.step, failure.detail);
            return Outcome::Failure;
        }

        if let Err(failure) = super::diagnostics::run_cleanup(&manager, dbc, env, &mut cleanup) {
            println!("FAIL {}: {}", failure.step, failure.detail);
            return Outcome::Failure;
        }

        let return_code = manager.disconnect(dbc);
        if !passed(return_code) {
            return report_failure(&manager, SQL_HANDLE_DBC, dbc, "SQLDisconnect", return_code);
        }
        cleanup.connected = false;
        println!("PASS  SQLDisconnect");

        if let Err(failure) = super::diagnostics::run_second_disconnect(&manager, dbc) {
            println!("FAIL {}: {}", failure.step, failure.detail);
            return Outcome::Failure;
        }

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
    pub(super) struct Cleanup<'a> {
        manager: &'a DriverManager,
        pub(super) env: SQLHANDLE,
        pub(super) dbc: SQLHANDLE,
        pub(super) connected: bool,
    }

    impl<'a> Cleanup<'a> {
        pub(super) fn new(manager: &'a DriverManager) -> Self {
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

    pub(super) fn passed(return_code: SQLRETURN) -> bool {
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
    pub(super) fn nul_terminated(bytes: &[u8]) -> &[u8] {
        &bytes[..bytes
            .iter()
            .position(|byte| *byte == 0)
            .unwrap_or(bytes.len())]
    }

    /// Slice up to the first NUL code unit.
    pub(super) fn nul_terminated_units(units: &[u16]) -> &[u16] {
        &units[..units
            .iter()
            .position(|unit| *unit == 0)
            .unwrap_or(units.len())]
    }

    /// Decode NUL-terminated UTF-16 text.
    fn wide_text(units: &[u16]) -> String {
        String::from_utf16_lossy(nul_terminated_units(units))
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
