//! The benchmark's two transports: the linked SDK and a `libloading` export
//! table from a built DLL.
//!
//! Both expose the same ODBC call subset the workload drives, so the phases are
//! transport-agnostic.

use std::path::Path;

use flex_odbc::odbc::{
    SQLCHAR, SQLHANDLE, SQLHDBC, SQLHENV, SQLHSTMT, SQLINTEGER, SQLLEN, SQLPOINTER, SQLRETURN,
    SQLSMALLINT, SQLULEN, SQLUSMALLINT, SQLWCHAR,
};

/// The ODBC entrypoints the workload drives. The raw-pointer arguments mirror
/// the C ABI, so the implementations are safe wrappers that forward them.
#[allow(clippy::not_unsafe_ptr_arg_deref)]
pub trait Transport: Send + Sync {
    fn alloc_handle(
        &self,
        handle_type: SQLSMALLINT,
        input_handle: SQLHANDLE,
        output_handle: *mut SQLHANDLE,
    ) -> SQLRETURN;
    fn free_handle(&self, handle_type: SQLSMALLINT, handle: SQLHANDLE) -> SQLRETURN;
    fn set_env_attr(
        &self,
        env: SQLHENV,
        attribute: SQLINTEGER,
        value: SQLPOINTER,
        string_length: SQLINTEGER,
    ) -> SQLRETURN;
    fn driver_connect(
        &self,
        dbc: SQLHDBC,
        text: *mut SQLCHAR,
        length: SQLSMALLINT,
        completion: SQLUSMALLINT,
    ) -> SQLRETURN;
    fn disconnect(&self, dbc: SQLHDBC) -> SQLRETURN;
    fn prepare(&self, stmt: SQLHSTMT, text: *mut SQLCHAR, length: SQLINTEGER) -> SQLRETURN;
    fn execute(&self, stmt: SQLHSTMT) -> SQLRETURN;
    fn exec_direct(&self, stmt: SQLHSTMT, text: *mut SQLCHAR, length: SQLINTEGER) -> SQLRETURN;
    fn exec_direct_w(&self, stmt: SQLHSTMT, text: *mut SQLWCHAR, length: SQLINTEGER) -> SQLRETURN;
    fn fetch(&self, stmt: SQLHSTMT) -> SQLRETURN;
    fn fetch_scroll(
        &self,
        stmt: SQLHSTMT,
        fetch_orientation: SQLSMALLINT,
        fetch_offset: SQLLEN,
    ) -> SQLRETURN;
    fn set_stmt_attr(
        &self,
        stmt: SQLHSTMT,
        attribute: SQLINTEGER,
        value: SQLPOINTER,
        string_length: SQLINTEGER,
    ) -> SQLRETURN;
    #[allow(clippy::too_many_arguments)]
    fn bind_parameter(
        &self,
        stmt: SQLHSTMT,
        parameter_number: SQLUSMALLINT,
        input_output_type: SQLSMALLINT,
        value_type: SQLSMALLINT,
        parameter_type: SQLSMALLINT,
        column_size: SQLULEN,
        decimal_digits: SQLSMALLINT,
        parameter_value: SQLPOINTER,
        buffer_length: SQLLEN,
        indicator: *mut SQLLEN,
    ) -> SQLRETURN;
    fn get_data(
        &self,
        stmt: SQLHSTMT,
        column: SQLUSMALLINT,
        target_type: SQLSMALLINT,
        target: SQLPOINTER,
        buffer_length: SQLLEN,
        indicator: *mut SQLLEN,
    ) -> SQLRETURN;
    fn bind_col(
        &self,
        stmt: SQLHSTMT,
        column: SQLUSMALLINT,
        target_type: SQLSMALLINT,
        target: SQLPOINTER,
        buffer_length: SQLLEN,
        indicator: *mut SQLLEN,
    ) -> SQLRETURN;
    #[allow(clippy::too_many_arguments)]
    fn tables(
        &self,
        stmt: SQLHSTMT,
        catalog: *mut SQLCHAR,
        length1: SQLSMALLINT,
        schema: *mut SQLCHAR,
        length2: SQLSMALLINT,
        table: *mut SQLCHAR,
        length3: SQLSMALLINT,
        table_type: *mut SQLCHAR,
        length4: SQLSMALLINT,
    ) -> SQLRETURN;
    fn get_info(
        &self,
        dbc: SQLHDBC,
        info_type: SQLUSMALLINT,
        value: SQLPOINTER,
        buffer_length: SQLSMALLINT,
        string_length: *mut SQLSMALLINT,
    ) -> SQLRETURN;
    fn get_info_w(
        &self,
        dbc: SQLHDBC,
        info_type: SQLUSMALLINT,
        value: SQLPOINTER,
        buffer_length: SQLSMALLINT,
        string_length: *mut SQLSMALLINT,
    ) -> SQLRETURN;
    fn free_stmt(&self, stmt: SQLHSTMT, option: SQLUSMALLINT) -> SQLRETURN;
}

/// The SDK linked into the benchmark binary.
pub struct Linked;

#[allow(clippy::not_unsafe_ptr_arg_deref)]
impl Transport for Linked {
    fn alloc_handle(
        &self,
        handle_type: SQLSMALLINT,
        input_handle: SQLHANDLE,
        output_handle: *mut SQLHANDLE,
    ) -> SQLRETURN {
        // SAFETY: the caller passes a writable output handle; the SDK validates
        // the handle and length arguments.
        unsafe { flex_odbc::odbc::ffi::SQLAllocHandle(handle_type, input_handle, output_handle) }
    }

    fn free_handle(&self, handle_type: SQLSMALLINT, handle: SQLHANDLE) -> SQLRETURN {
        // SAFETY: the caller passes a handle it owns.
        unsafe { flex_odbc::odbc::ffi::SQLFreeHandle(handle_type, handle) }
    }

    fn set_env_attr(
        &self,
        env: SQLHENV,
        attribute: SQLINTEGER,
        value: SQLPOINTER,
        string_length: SQLINTEGER,
    ) -> SQLRETURN {
        // SAFETY: the caller passes a live environment handle and the value the
        // attribute names.
        unsafe { flex_odbc::odbc::ffi::SQLSetEnvAttr(env, attribute, value, string_length) }
    }

    fn driver_connect(
        &self,
        dbc: SQLHDBC,
        text: *mut SQLCHAR,
        length: SQLSMALLINT,
        completion: SQLUSMALLINT,
    ) -> SQLRETURN {
        // SAFETY: `text` is a readable NUL-terminated or length-delimited
        // buffer of `length`; the output buffer is null.
        unsafe {
            flex_odbc::odbc::ffi::SQLDriverConnect(
                dbc,
                std::ptr::null_mut(),
                text,
                length,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                completion,
            )
        }
    }

    fn disconnect(&self, dbc: SQLHDBC) -> SQLRETURN {
        // SAFETY: the caller passes a live connection handle.
        unsafe { flex_odbc::odbc::ffi::SQLDisconnect(dbc) }
    }

    fn prepare(&self, stmt: SQLHSTMT, text: *mut SQLCHAR, length: SQLINTEGER) -> SQLRETURN {
        // SAFETY: `text` is a readable buffer of `length` bytes.
        unsafe { flex_odbc::odbc::ffi::SQLPrepare(stmt, text, length) }
    }

    fn execute(&self, stmt: SQLHSTMT) -> SQLRETURN {
        // SAFETY: the caller passes a live, prepared statement handle.
        unsafe { flex_odbc::odbc::ffi::SQLExecute(stmt) }
    }

    fn exec_direct(&self, stmt: SQLHSTMT, text: *mut SQLCHAR, length: SQLINTEGER) -> SQLRETURN {
        // SAFETY: `text` is a readable buffer of `length` bytes.
        unsafe { flex_odbc::odbc::ffi::SQLExecDirect(stmt, text, length) }
    }

    fn exec_direct_w(&self, stmt: SQLHSTMT, text: *mut SQLWCHAR, length: SQLINTEGER) -> SQLRETURN {
        // SAFETY: `text` is a readable buffer of `length` SQLWCHAR units.
        unsafe { flex_odbc::odbc::ffi::SQLExecDirectW(stmt, text, length) }
    }

    fn fetch(&self, stmt: SQLHSTMT) -> SQLRETURN {
        // SAFETY: the caller passes an executed statement handle.
        unsafe { flex_odbc::odbc::ffi::SQLFetch(stmt) }
    }

    fn fetch_scroll(
        &self,
        stmt: SQLHSTMT,
        fetch_orientation: SQLSMALLINT,
        fetch_offset: SQLLEN,
    ) -> SQLRETURN {
        // SAFETY: the caller passes an executed statement handle.
        unsafe { flex_odbc::odbc::ffi::SQLFetchScroll(stmt, fetch_orientation, fetch_offset) }
    }

    fn set_stmt_attr(
        &self,
        stmt: SQLHSTMT,
        attribute: SQLINTEGER,
        value: SQLPOINTER,
        string_length: SQLINTEGER,
    ) -> SQLRETURN {
        // SAFETY: the caller passes a live statement handle and the value the
        // attribute names.
        unsafe { flex_odbc::odbc::ffi::SQLSetStmtAttr(stmt, attribute, value, string_length) }
    }

    #[allow(clippy::too_many_arguments)]
    fn bind_parameter(
        &self,
        stmt: SQLHSTMT,
        parameter_number: SQLUSMALLINT,
        input_output_type: SQLSMALLINT,
        value_type: SQLSMALLINT,
        parameter_type: SQLSMALLINT,
        column_size: SQLULEN,
        decimal_digits: SQLSMALLINT,
        parameter_value: SQLPOINTER,
        buffer_length: SQLLEN,
        indicator: *mut SQLLEN,
    ) -> SQLRETURN {
        // SAFETY: the caller passes a live statement handle and the bound
        // parameter value and indicator buffers.
        unsafe {
            flex_odbc::odbc::ffi::SQLBindParameter(
                stmt,
                parameter_number,
                input_output_type,
                value_type,
                parameter_type,
                column_size,
                decimal_digits,
                parameter_value,
                buffer_length,
                indicator,
            )
        }
    }

    fn get_data(
        &self,
        stmt: SQLHSTMT,
        column: SQLUSMALLINT,
        target_type: SQLSMALLINT,
        target: SQLPOINTER,
        buffer_length: SQLLEN,
        indicator: *mut SQLLEN,
    ) -> SQLRETURN {
        // SAFETY: the caller passes a writable target and indicator buffer.
        unsafe {
            flex_odbc::odbc::ffi::SQLGetData(
                stmt,
                column,
                target_type,
                target,
                buffer_length,
                indicator,
            )
        }
    }

    fn bind_col(
        &self,
        stmt: SQLHSTMT,
        column: SQLUSMALLINT,
        target_type: SQLSMALLINT,
        target: SQLPOINTER,
        buffer_length: SQLLEN,
        indicator: *mut SQLLEN,
    ) -> SQLRETURN {
        // SAFETY: the caller passes buffers that outlive the statement.
        unsafe {
            flex_odbc::odbc::ffi::SQLBindCol(
                stmt,
                column,
                target_type,
                target,
                buffer_length,
                indicator,
            )
        }
    }

    fn tables(
        &self,
        stmt: SQLHSTMT,
        catalog: *mut SQLCHAR,
        length1: SQLSMALLINT,
        schema: *mut SQLCHAR,
        length2: SQLSMALLINT,
        table: *mut SQLCHAR,
        length3: SQLSMALLINT,
        table_type: *mut SQLCHAR,
        length4: SQLSMALLINT,
    ) -> SQLRETURN {
        // SAFETY: null filter pointers are the unconstrained filter; the SDK
        // ignores their lengths.
        unsafe {
            flex_odbc::odbc::ffi::SQLTables(
                stmt, catalog, length1, schema, length2, table, length3, table_type, length4,
            )
        }
    }

    fn get_info(
        &self,
        dbc: SQLHDBC,
        info_type: SQLUSMALLINT,
        value: SQLPOINTER,
        buffer_length: SQLSMALLINT,
        string_length: *mut SQLSMALLINT,
    ) -> SQLRETURN {
        // SAFETY: `value` is writable for `buffer_length` bytes.
        unsafe {
            flex_odbc::odbc::ffi::SQLGetInfo(dbc, info_type, value, buffer_length, string_length)
        }
    }

    fn get_info_w(
        &self,
        dbc: SQLHDBC,
        info_type: SQLUSMALLINT,
        value: SQLPOINTER,
        buffer_length: SQLSMALLINT,
        string_length: *mut SQLSMALLINT,
    ) -> SQLRETURN {
        // SAFETY: `value` is writable for `buffer_length` bytes.
        unsafe {
            flex_odbc::odbc::ffi::SQLGetInfoW(dbc, info_type, value, buffer_length, string_length)
        }
    }

    fn free_stmt(&self, stmt: SQLHSTMT, option: SQLUSMALLINT) -> SQLRETURN {
        // SAFETY: the caller passes a live statement handle.
        unsafe { flex_odbc::odbc::ffi::SQLFreeStmt(stmt, option) }
    }
}

type AllocHandleFn = unsafe extern "system" fn(SQLSMALLINT, SQLHANDLE, *mut SQLHANDLE) -> SQLRETURN;
type FreeHandleFn = unsafe extern "system" fn(SQLSMALLINT, SQLHANDLE) -> SQLRETURN;
type SetEnvAttrFn =
    unsafe extern "system" fn(SQLHENV, SQLINTEGER, SQLPOINTER, SQLINTEGER) -> SQLRETURN;
type DriverConnectFn = unsafe extern "system" fn(
    SQLHDBC,
    SQLPOINTER,
    *mut SQLCHAR,
    SQLSMALLINT,
    *mut SQLCHAR,
    SQLSMALLINT,
    *mut SQLSMALLINT,
    SQLUSMALLINT,
) -> SQLRETURN;
type DisconnectFn = unsafe extern "system" fn(SQLHDBC) -> SQLRETURN;
type PrepareFn = unsafe extern "system" fn(SQLHSTMT, *mut SQLCHAR, SQLINTEGER) -> SQLRETURN;
type ExecuteFn = unsafe extern "system" fn(SQLHSTMT) -> SQLRETURN;
type ExecDirectFn = unsafe extern "system" fn(SQLHSTMT, *mut SQLCHAR, SQLINTEGER) -> SQLRETURN;
type ExecDirectWFn = unsafe extern "system" fn(SQLHSTMT, *mut SQLWCHAR, SQLINTEGER) -> SQLRETURN;
type FetchFn = unsafe extern "system" fn(SQLHSTMT) -> SQLRETURN;
type FetchScrollFn = unsafe extern "system" fn(SQLHSTMT, SQLSMALLINT, SQLLEN) -> SQLRETURN;
type SetStmtAttrFn =
    unsafe extern "system" fn(SQLHSTMT, SQLINTEGER, SQLPOINTER, SQLINTEGER) -> SQLRETURN;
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
type GetDataFn = unsafe extern "system" fn(
    SQLHSTMT,
    SQLUSMALLINT,
    SQLSMALLINT,
    SQLPOINTER,
    SQLLEN,
    *mut SQLLEN,
) -> SQLRETURN;
type BindColFn = unsafe extern "system" fn(
    SQLHSTMT,
    SQLUSMALLINT,
    SQLSMALLINT,
    SQLPOINTER,
    SQLLEN,
    *mut SQLLEN,
) -> SQLRETURN;
type TablesFn = unsafe extern "system" fn(
    SQLHSTMT,
    *mut SQLCHAR,
    SQLSMALLINT,
    *mut SQLCHAR,
    SQLSMALLINT,
    *mut SQLCHAR,
    SQLSMALLINT,
    *mut SQLCHAR,
    SQLSMALLINT,
) -> SQLRETURN;
type GetInfoFn = unsafe extern "system" fn(
    SQLHDBC,
    SQLUSMALLINT,
    SQLPOINTER,
    SQLSMALLINT,
    *mut SQLSMALLINT,
) -> SQLRETURN;
type FreeStmtFn = unsafe extern "system" fn(SQLHSTMT, SQLUSMALLINT) -> SQLRETURN;

/// The built DLL's export table, resolved once and kept mapped for the run.
pub struct Dll {
    alloc_handle: AllocHandleFn,
    free_handle: FreeHandleFn,
    set_env_attr: SetEnvAttrFn,
    driver_connect: DriverConnectFn,
    disconnect: DisconnectFn,
    prepare: PrepareFn,
    execute: ExecuteFn,
    exec_direct: ExecDirectFn,
    exec_direct_w: ExecDirectWFn,
    fetch: FetchFn,
    fetch_scroll: FetchScrollFn,
    set_stmt_attr: SetStmtAttrFn,
    bind_parameter: BindParameterFn,
    get_data: GetDataFn,
    bind_col: BindColFn,
    tables: TablesFn,
    get_info: GetInfoFn,
    get_info_w: GetInfoFn,
    free_stmt: FreeStmtFn,
    _library: libloading::Library,
}

impl Dll {
    /// Load `path` and resolve every export the workload drives.
    pub fn load(path: &Path) -> Result<Self, String> {
        // SAFETY: loading the driver DLL is inherently unsafe; the signatures
        // below are the ODBC ABI the SDK exports.
        let library = unsafe { libloading::Library::new(path) }
            .map_err(|error| format!("could not load {}: {error}", path.display()))?;
        // SAFETY: each symbol is resolved with the ODBC ABI named by its alias;
        // the library stays mapped for the life of `self`.
        unsafe {
            let get = |name: &[u8]| -> Result<*const (), String> {
                library
                    .get::<*const ()>(name)
                    .map(|symbol| *symbol)
                    .map_err(|error| {
                        format!(
                            "could not resolve {}: {error}",
                            String::from_utf8_lossy(name).trim_end_matches('\0')
                        )
                    })
            };
            macro_rules! resolve {
                ($name:literal, $ty:ty) => {
                    std::mem::transmute::<*const (), $ty>(get($name)?)
                };
            }
            Ok(Self {
                alloc_handle: resolve!(b"SQLAllocHandle\0", AllocHandleFn),
                free_handle: resolve!(b"SQLFreeHandle\0", FreeHandleFn),
                set_env_attr: resolve!(b"SQLSetEnvAttr\0", SetEnvAttrFn),
                driver_connect: resolve!(b"SQLDriverConnect\0", DriverConnectFn),
                disconnect: resolve!(b"SQLDisconnect\0", DisconnectFn),
                prepare: resolve!(b"SQLPrepare\0", PrepareFn),
                execute: resolve!(b"SQLExecute\0", ExecuteFn),
                exec_direct: resolve!(b"SQLExecDirect\0", ExecDirectFn),
                exec_direct_w: resolve!(b"SQLExecDirectW\0", ExecDirectWFn),
                fetch: resolve!(b"SQLFetch\0", FetchFn),
                fetch_scroll: resolve!(b"SQLFetchScroll\0", FetchScrollFn),
                set_stmt_attr: resolve!(b"SQLSetStmtAttr\0", SetStmtAttrFn),
                bind_parameter: resolve!(b"SQLBindParameter\0", BindParameterFn),
                get_data: resolve!(b"SQLGetData\0", GetDataFn),
                bind_col: resolve!(b"SQLBindCol\0", BindColFn),
                tables: resolve!(b"SQLTables\0", TablesFn),
                get_info: resolve!(b"SQLGetInfo\0", GetInfoFn),
                get_info_w: resolve!(b"SQLGetInfoW\0", GetInfoFn),
                free_stmt: resolve!(b"SQLFreeStmt\0", FreeStmtFn),
                _library: library,
            })
        }
    }
}

#[allow(clippy::not_unsafe_ptr_arg_deref)]
impl Transport for Dll {
    fn alloc_handle(
        &self,
        handle_type: SQLSMALLINT,
        input_handle: SQLHANDLE,
        output_handle: *mut SQLHANDLE,
    ) -> SQLRETURN {
        // SAFETY: the function pointer came from the loaded DLL and the caller
        // passes a writable output handle.
        unsafe { (self.alloc_handle)(handle_type, input_handle, output_handle) }
    }

    fn free_handle(&self, handle_type: SQLSMALLINT, handle: SQLHANDLE) -> SQLRETURN {
        // SAFETY: as in `alloc_handle`; the caller owns the handle.
        unsafe { (self.free_handle)(handle_type, handle) }
    }

    fn set_env_attr(
        &self,
        env: SQLHENV,
        attribute: SQLINTEGER,
        value: SQLPOINTER,
        string_length: SQLINTEGER,
    ) -> SQLRETURN {
        // SAFETY: the function pointer came from the loaded DLL.
        unsafe { (self.set_env_attr)(env, attribute, value, string_length) }
    }

    fn driver_connect(
        &self,
        dbc: SQLHDBC,
        text: *mut SQLCHAR,
        length: SQLSMALLINT,
        completion: SQLUSMALLINT,
    ) -> SQLRETURN {
        // SAFETY: `text` is a readable buffer of `length`; the output is null.
        unsafe {
            (self.driver_connect)(
                dbc,
                std::ptr::null_mut(),
                text,
                length,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                completion,
            )
        }
    }

    fn disconnect(&self, dbc: SQLHDBC) -> SQLRETURN {
        // SAFETY: the caller passes a live connection handle.
        unsafe { (self.disconnect)(dbc) }
    }

    fn prepare(&self, stmt: SQLHSTMT, text: *mut SQLCHAR, length: SQLINTEGER) -> SQLRETURN {
        // SAFETY: `text` is a readable buffer of `length` bytes.
        unsafe { (self.prepare)(stmt, text, length) }
    }

    fn execute(&self, stmt: SQLHSTMT) -> SQLRETURN {
        // SAFETY: the caller passes a live, prepared statement handle.
        unsafe { (self.execute)(stmt) }
    }

    fn exec_direct(&self, stmt: SQLHSTMT, text: *mut SQLCHAR, length: SQLINTEGER) -> SQLRETURN {
        // SAFETY: `text` is a readable buffer of `length` bytes.
        unsafe { (self.exec_direct)(stmt, text, length) }
    }

    fn exec_direct_w(&self, stmt: SQLHSTMT, text: *mut SQLWCHAR, length: SQLINTEGER) -> SQLRETURN {
        // SAFETY: `text` is a readable buffer of `length` SQLWCHAR units.
        unsafe { (self.exec_direct_w)(stmt, text, length) }
    }

    fn fetch(&self, stmt: SQLHSTMT) -> SQLRETURN {
        // SAFETY: the caller passes an executed statement handle.
        unsafe { (self.fetch)(stmt) }
    }

    fn fetch_scroll(
        &self,
        stmt: SQLHSTMT,
        fetch_orientation: SQLSMALLINT,
        fetch_offset: SQLLEN,
    ) -> SQLRETURN {
        // SAFETY: the function pointer came from the loaded DLL.
        unsafe { (self.fetch_scroll)(stmt, fetch_orientation, fetch_offset) }
    }

    fn set_stmt_attr(
        &self,
        stmt: SQLHSTMT,
        attribute: SQLINTEGER,
        value: SQLPOINTER,
        string_length: SQLINTEGER,
    ) -> SQLRETURN {
        // SAFETY: the function pointer came from the loaded DLL.
        unsafe { (self.set_stmt_attr)(stmt, attribute, value, string_length) }
    }

    #[allow(clippy::too_many_arguments)]
    fn bind_parameter(
        &self,
        stmt: SQLHSTMT,
        parameter_number: SQLUSMALLINT,
        input_output_type: SQLSMALLINT,
        value_type: SQLSMALLINT,
        parameter_type: SQLSMALLINT,
        column_size: SQLULEN,
        decimal_digits: SQLSMALLINT,
        parameter_value: SQLPOINTER,
        buffer_length: SQLLEN,
        indicator: *mut SQLLEN,
    ) -> SQLRETURN {
        // SAFETY: the function pointer came from the loaded DLL.
        unsafe {
            (self.bind_parameter)(
                stmt,
                parameter_number,
                input_output_type,
                value_type,
                parameter_type,
                column_size,
                decimal_digits,
                parameter_value,
                buffer_length,
                indicator,
            )
        }
    }

    fn get_data(
        &self,
        stmt: SQLHSTMT,
        column: SQLUSMALLINT,
        target_type: SQLSMALLINT,
        target: SQLPOINTER,
        buffer_length: SQLLEN,
        indicator: *mut SQLLEN,
    ) -> SQLRETURN {
        // SAFETY: the caller passes writable target and indicator buffers.
        unsafe { (self.get_data)(stmt, column, target_type, target, buffer_length, indicator) }
    }

    fn bind_col(
        &self,
        stmt: SQLHSTMT,
        column: SQLUSMALLINT,
        target_type: SQLSMALLINT,
        target: SQLPOINTER,
        buffer_length: SQLLEN,
        indicator: *mut SQLLEN,
    ) -> SQLRETURN {
        // SAFETY: the caller passes buffers that outlive the statement.
        unsafe { (self.bind_col)(stmt, column, target_type, target, buffer_length, indicator) }
    }

    fn tables(
        &self,
        stmt: SQLHSTMT,
        catalog: *mut SQLCHAR,
        length1: SQLSMALLINT,
        schema: *mut SQLCHAR,
        length2: SQLSMALLINT,
        table: *mut SQLCHAR,
        length3: SQLSMALLINT,
        table_type: *mut SQLCHAR,
        length4: SQLSMALLINT,
    ) -> SQLRETURN {
        // SAFETY: null filter pointers are the unconstrained filter.
        unsafe {
            (self.tables)(
                stmt, catalog, length1, schema, length2, table, length3, table_type, length4,
            )
        }
    }

    fn get_info(
        &self,
        dbc: SQLHDBC,
        info_type: SQLUSMALLINT,
        value: SQLPOINTER,
        buffer_length: SQLSMALLINT,
        string_length: *mut SQLSMALLINT,
    ) -> SQLRETURN {
        // SAFETY: `value` is writable for `buffer_length` bytes.
        unsafe { (self.get_info)(dbc, info_type, value, buffer_length, string_length) }
    }

    fn get_info_w(
        &self,
        dbc: SQLHDBC,
        info_type: SQLUSMALLINT,
        value: SQLPOINTER,
        buffer_length: SQLSMALLINT,
        string_length: *mut SQLSMALLINT,
    ) -> SQLRETURN {
        // SAFETY: `value` is writable for `buffer_length` bytes.
        unsafe { (self.get_info_w)(dbc, info_type, value, buffer_length, string_length) }
    }

    fn free_stmt(&self, stmt: SQLHSTMT, option: SQLUSMALLINT) -> SQLRETURN {
        // SAFETY: the caller passes a live statement handle.
        unsafe { (self.free_stmt)(stmt, option) }
    }
}
