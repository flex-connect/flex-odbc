use crate::*;

/// How much of the mock's behavior a scenario can observe.
#[derive(Clone, Copy)]
pub struct Expectations {
    pub report: bool,
    pub pidfile: bool,
    /// Whether mock-shaped assertions (exact echo, report line, non-ASCII DSN,
    /// truncation, SQLDescribeParam shape, SQLConnect success) apply.
    pub mock: bool,
}

/// The configuration facts the shared lifecycle body may inspect.
///
/// The fixture supplies its own environment guard, so the lifecycle body is
/// transport-agnostic.
pub trait LifecycleConfig {
    /// The connection string the lifecycle body connects with.
    fn connection_string(&self) -> &str {
        DEFAULT_LIFECYCLE_CONNECTION_STRING
    }

    /// The spawned sidecar's pid. Called only when
    /// [`Expectations::pidfile`] is set.
    fn read_pid(&self) -> u32;

    /// The mock's report file. Called only when [`Expectations::report`] is
    /// set.
    fn reported(&self) -> String;
}

impl LifecycleConfig for SidecarConfig {
    fn connection_string(&self) -> &str {
        &self.connection_string
    }

    fn read_pid(&self) -> u32 {
        SidecarConfig::read_pid(self)
    }

    fn reported(&self) -> String {
        SidecarConfig::reported(self)
    }
}
///
/// Method names follow the ODBC entrypoint minus the `SQL` prefix. Helpers that
/// are not entrypoints are named for what they do.
pub trait DriverApi {
    /// `SQLAllocHandle` (ODBC 3.0).
    fn alloc_handle(&self, handle_type: SQLSMALLINT, input: SQLHANDLE) -> (SQLRETURN, SQLHANDLE);

    /// `SQLAllocEnv` (ODBC 2.0): `SQLAllocHandle(SQL_HANDLE_ENV)`.
    fn alloc_env(&self) -> (SQLRETURN, SQLHENV) {
        let (return_code, env) = self.alloc_handle(SQL_HANDLE_ENV, std::ptr::null_mut());
        (return_code, env)
    }

    /// `SQLAllocConnect` (ODBC 2.0): `SQLAllocHandle(SQL_HANDLE_DBC)`.
    fn alloc_connect(&self, env: SQLHENV) -> (SQLRETURN, SQLHDBC) {
        let (return_code, dbc) = self.alloc_handle(SQL_HANDLE_DBC, env);
        (return_code, dbc)
    }

    /// `SQLAllocStmt` (ODBC 2.0): `SQLAllocHandle(SQL_HANDLE_STMT)`.
    fn alloc_stmt(&self, dbc: SQLHDBC) -> (SQLRETURN, SQLHSTMT) {
        let (return_code, stmt) = self.alloc_handle(SQL_HANDLE_STMT, dbc);
        (return_code, stmt)
    }

    /// `SQLSetEnvAttr`.
    fn set_env_attr(&self, env: SQLHENV, attribute: SQLINTEGER, value: SQLLEN) -> SQLRETURN;

    /// `SQLSetConnectAttr`: `value` is the raw `ValuePtr`, forwarded as the
    /// pointer value itself (never dereferenced), and `string_length` is the
    /// application's `SQLINTEGER`.
    fn set_connect_attr(
        &self,
        dbc: SQLHDBC,
        attribute: SQLINTEGER,
        value: SQLPOINTER,
        string_length: SQLINTEGER,
    ) -> SQLRETURN;

    /// `SQLSetStmtAttr`: `value` is the raw `ValuePtr`, forwarded as the
    /// pointer value itself (never dereferenced), and `string_length` is the
    /// application's `SQLINTEGER`.
    fn set_stmt_attr(
        &self,
        stmt: SQLHSTMT,
        attribute: SQLINTEGER,
        value: SQLPOINTER,
        string_length: SQLINTEGER,
    ) -> SQLRETURN;

    /// `SQLDriverConnect`.
    fn driver_connect(
        &self,
        dbc: SQLHDBC,
        input: &mut [u8],
        out: &mut [u8],
    ) -> (SQLRETURN, SQLSMALLINT);

    /// `SQLConnect`. `user` and `auth` are null when not supplied.
    fn connect(
        &self,
        dbc: SQLHDBC,
        server: &mut [u8],
        user: Option<&mut [u8]>,
        auth: Option<&mut [u8]>,
    ) -> SQLRETURN;

    /// `SQLDisconnect`.
    fn disconnect(&self, dbc: SQLHDBC) -> SQLRETURN;

    /// `SQLPrepare`. `text` is null when the caller supplies a null
    /// `StatementText` pointer.
    fn prepare(&self, stmt: SQLHSTMT, text: Option<&mut [u8]>, length: SQLINTEGER) -> SQLRETURN;

    /// `SQLDescribeParam`: the return code, data type, column size, decimal
    /// digits, and nullability. Outputs are zero when the call fails.
    #[allow(clippy::type_complexity)]
    fn describe_param(
        &self,
        stmt: SQLHSTMT,
        parameter_number: SQLUSMALLINT,
    ) -> (SQLRETURN, SQLSMALLINT, SQLULEN, SQLSMALLINT, SQLSMALLINT);

    /// `SQLNumParams`: the return code and the reported parameter count.
    fn num_params(&self, stmt: SQLHSTMT) -> (SQLRETURN, SQLSMALLINT);

    /// `SQLExecDirect`. `text` is null when the caller supplies a null
    /// `StatementText` pointer.
    fn exec_direct(&self, stmt: SQLHSTMT, text: Option<&mut [u8]>, length: SQLINTEGER)
    -> SQLRETURN;

    /// `SQLExecute`: execute the query stored by `SQLPrepare`.
    fn execute(&self, stmt: SQLHSTMT) -> SQLRETURN;

    /// `SQLMoreResults`: advance to the next result set or row count of a
    /// batch.
    fn more_results(&self, stmt: SQLHSTMT) -> SQLRETURN;

    /// `SQLParamData`: the return code and the `ValuePtrPtr` token (zero when
    /// the call does not report a data-at-execution parameter).
    fn param_data(&self, stmt: SQLHSTMT) -> (SQLRETURN, usize);

    /// `SQLPutData`: one chunk, or a null `DataPtr` for `SQL_NULL_DATA`.
    fn put_data(&self, stmt: SQLHSTMT, data: Option<&[u8]>, length: SQLLEN) -> SQLRETURN;

    /// `SQLFetch`.
    fn fetch(&self, stmt: SQLHSTMT) -> SQLRETURN;

    /// `SQLBindCol`. `target`/`indicator` false pass a null pointer (a null
    /// target unbinds). On success the harness retains the data and indicator
    /// buffers so [`Self::fetch_bound`] can report what the driver wrote.
    fn bind_col(
        &self,
        stmt: SQLHSTMT,
        column: SQLUSMALLINT,
        target_type: SQLSMALLINT,
        buffer_length: SQLLEN,
        target: bool,
        indicator: bool,
    ) -> SQLRETURN;

    /// `SQLFetch` followed by the bound buffers in column order. Buffers are
    /// reported only for `SQL_SUCCESS`/`SQL_SUCCESS_WITH_INFO`.
    fn fetch_bound(&self, stmt: SQLHSTMT) -> (SQLRETURN, Vec<BoundValue>);

    /// `SQLFetchScroll` followed by the bound buffer, the rows-fetched count,
    /// and the row status array. The outputs are `None`/empty when the
    /// application did not set the corresponding attribute. Buffers are
    /// reported only for `SQL_SUCCESS`/`SQL_SUCCESS_WITH_INFO`.
    fn fetch_scroll(
        &self,
        stmt: SQLHSTMT,
        fetch_orientation: SQLSMALLINT,
        fetch_offset: SQLLEN,
    ) -> (
        SQLRETURN,
        Vec<BoundValue>,
        Option<SQLULEN>,
        Vec<SQLUSMALLINT>,
    );

    /// `SQLExtendedFetch` followed by its own row-count and row-status buffers
    /// plus the statement-level rowset buffers, which the 2.x entrypoint does
    /// not write.
    fn extended_fetch(
        &self,
        stmt: SQLHSTMT,
        fetch_orientation: SQLUSMALLINT,
        fetch_offset: SQLLEN,
    ) -> ExtendedFetchOutcome;

    /// `SQLSetStmtAttr(SQL_ATTR_ROW_STATUS_PTR)` with a retained status array.
    fn set_stmt_attr_row_status_ptr(&self, stmt: SQLHSTMT) -> SQLRETURN;

    /// `SQLSetStmtAttr(SQL_ATTR_ROWS_FETCHED_PTR)` with a retained counter.
    fn set_stmt_attr_rows_fetched_ptr(&self, stmt: SQLHSTMT) -> SQLRETURN;

    /// `SQLSetStmtAttr(SQL_ATTR_ROW_BIND_OFFSET_PTR)` with a retained offset
    /// cell initialized to `offset`.
    fn set_stmt_attr_row_bind_offset_ptr(&self, stmt: SQLHSTMT, offset: isize) -> SQLRETURN;

    /// `SQLSetStmtAttr(SQL_ATTR_FETCH_BOOKMARK_PTR)` with a retained bookmark
    /// cell. A column source feeds back the driver-written bookmark; a value
    /// source stores an explicit bookmark. Both are driver-defined values.
    fn set_stmt_attr_fetch_bookmark_ptr(
        &self,
        stmt: SQLHSTMT,
        source: FetchBookmarkSource,
    ) -> SQLRETURN;

    /// `SQLBindParameter`. `value`/`indicator` false pass a null pointer. On
    /// success the harness retains the buffers so the APD pointer fields stay
    /// non-null while the binding is in effect.
    #[allow(clippy::too_many_arguments)]
    fn bind_parameter(
        &self,
        stmt: SQLHSTMT,
        parameter: SQLUSMALLINT,
        input_output_type: SQLSMALLINT,
        value_type: SQLSMALLINT,
        parameter_type: SQLSMALLINT,
        column_size: SQLULEN,
        decimal_digits: SQLSMALLINT,
        value: ParameterValuePointer,
        buffer_length: Option<SQLLEN>,
        indicator: Option<SQLLEN>,
    ) -> SQLRETURN;

    /// `SQLBindParameter` with a fixture's typed value: builds the C buffer from
    /// the value (active-code-page or UTF-16LE text plus a NUL), sets the
    /// indicator to the byte length without the terminator, and binds
    /// `binding.input_output_type`. On success the harness retains the buffers
    /// so the APD pointer fields stay non-null while the binding is in effect.
    fn bind_parameter_value(
        &self,
        stmt: SQLHSTMT,
        binding: &crate::parameter_baselines::ParameterBinding,
    ) -> SQLRETURN;

    /// The value buffer and indicator a bound input/output or output parameter
    /// holds after the last execute. `None` without a retained buffer.
    fn parameter_output(
        &self,
        stmt: SQLHSTMT,
        parameter: SQLUSMALLINT,
    ) -> Option<(Vec<u8>, SQLLEN)>;

    /// `SQLGetStmtAttr` with a `SQLHDESC` output buffer: the return code and the
    /// descriptor token (null on failure).
    fn get_stmt_attr_handle(&self, stmt: SQLHSTMT, attribute: SQLINTEGER) -> (SQLRETURN, SQLHDESC);

    /// `SQLSetStmtAttr` with a descriptor (or null) `ValuePtr`.
    fn set_stmt_attr_handle(
        &self,
        stmt: SQLHSTMT,
        attribute: SQLINTEGER,
        value: Option<SQLHDESC>,
    ) -> SQLRETURN;

    /// `SQLGetDescField` for a numeric field, read into a zeroed pointer-sized
    /// buffer so a narrower documented width still reads correctly.
    fn get_desc_field_numeric(
        &self,
        desc: SQLHDESC,
        rec: SQLSMALLINT,
        field: SQLSMALLINT,
    ) -> (SQLRETURN, SQLLEN);

    /// `SQLGetDescField` for a pointer field: whether the returned pointer is
    /// non-null.
    fn get_desc_field_pointer(
        &self,
        desc: SQLHDESC,
        rec: SQLSMALLINT,
        field: SQLSMALLINT,
    ) -> (SQLRETURN, bool);

    /// `SQLGetDescField` for a character field: the decoded ANSI text (`None`
    /// for a null buffer) and the untruncated `StringLengthPtr`.
    fn get_desc_field_character(
        &self,
        desc: SQLHDESC,
        rec: SQLSMALLINT,
        field: SQLSMALLINT,
        buffer_length: SQLINTEGER,
    ) -> (SQLRETURN, Option<String>, SQLINTEGER);

    /// `SQLGetDescFieldW` for a numeric field, read at its documented width.
    fn get_desc_field_numeric_w(
        &self,
        desc: SQLHDESC,
        rec: SQLSMALLINT,
        field: SQLSMALLINT,
    ) -> (SQLRETURN, SQLLEN);

    /// `SQLGetDescFieldW` for a pointer field: whether it is set.
    fn get_desc_field_pointer_w(
        &self,
        desc: SQLHDESC,
        rec: SQLSMALLINT,
        field: SQLSMALLINT,
    ) -> (SQLRETURN, bool);

    /// `SQLGetDescFieldW` for a character field: the decoded UTF-16LE text
    /// (`None` for a null buffer) and the untruncated byte `StringLengthPtr`.
    fn get_desc_field_character_w(
        &self,
        desc: SQLHDESC,
        rec: SQLSMALLINT,
        field: SQLSMALLINT,
        buffer_length: SQLINTEGER,
        null_buffer: bool,
    ) -> (SQLRETURN, Option<String>, SQLINTEGER);

    /// `SQLGetDescRec`: the seven record fields. `None` passes a null output
    /// pointer; the caller reads the values it supplied.
    #[allow(clippy::too_many_arguments)]
    fn get_desc_rec(
        &self,
        desc: SQLHDESC,
        rec: SQLSMALLINT,
        name: Option<&mut [u8]>,
        buffer_length: SQLSMALLINT,
        string_length: Option<&mut SQLSMALLINT>,
        type_: Option<&mut SQLSMALLINT>,
        sub_type: Option<&mut SQLSMALLINT>,
        length: Option<&mut SQLLEN>,
        precision: Option<&mut SQLSMALLINT>,
        scale: Option<&mut SQLSMALLINT>,
        nullable: Option<&mut SQLSMALLINT>,
    ) -> SQLRETURN;

    /// `SQLGetDescRecW`: the seven record fields with a UTF-16LE name whose
    /// `BufferLength`/`StringLengthPtr` count `SQLWCHAR` units. `None` passes a
    /// null output pointer; the caller reads the values it supplied.
    #[allow(clippy::too_many_arguments)]
    fn get_desc_rec_w(
        &self,
        desc: SQLHDESC,
        rec: SQLSMALLINT,
        name: Option<&mut [u16]>,
        buffer_length: SQLSMALLINT,
        string_length: Option<&mut SQLSMALLINT>,
        type_: Option<&mut SQLSMALLINT>,
        sub_type: Option<&mut SQLSMALLINT>,
        length: Option<&mut SQLLEN>,
        precision: Option<&mut SQLSMALLINT>,
        scale: Option<&mut SQLSMALLINT>,
        nullable: Option<&mut SQLSMALLINT>,
    ) -> SQLRETURN;
    fn exec_direct_w(&self, stmt: SQLHSTMT, text: &[u16], length: SQLINTEGER) -> SQLRETURN;

    /// `SQLSetDescField` for an integer field: `value` travels in `ValuePtr`
    /// itself and `buffer_length` is the recorded `BufferLength`.
    fn set_desc_field_numeric(
        &self,
        desc: SQLHDESC,
        rec: SQLSMALLINT,
        field: SQLSMALLINT,
        value: SQLLEN,
        buffer_length: SQLINTEGER,
    ) -> SQLRETURN;

    /// `SQLSetDescField` for a pointer field; `None` passes a null `ValuePtr`.
    fn set_desc_field_pointer(
        &self,
        desc: SQLHDESC,
        rec: SQLSMALLINT,
        field: SQLSMALLINT,
        value: Option<SQLPOINTER>,
    ) -> SQLRETURN;

    /// `SQLSetDescField` for an ANSI character field. `text` includes its NUL
    /// terminator; `buffer_length` is the recorded byte count.
    fn set_desc_field_character(
        &self,
        desc: SQLHDESC,
        rec: SQLSMALLINT,
        field: SQLSMALLINT,
        text: &[u8],
        buffer_length: SQLINTEGER,
    ) -> SQLRETURN;

    /// `SQLSetDescFieldW` for an integer field: `value` travels in `ValuePtr`
    /// itself and `buffer_length` is the recorded `BufferLength`.
    fn set_desc_field_numeric_w(
        &self,
        desc: SQLHDESC,
        rec: SQLSMALLINT,
        field: SQLSMALLINT,
        value: SQLLEN,
        buffer_length: SQLINTEGER,
    ) -> SQLRETURN;

    /// `SQLSetDescFieldW` for a pointer field; `None` passes a null `ValuePtr`.
    fn set_desc_field_pointer_w(
        &self,
        desc: SQLHDESC,
        rec: SQLSMALLINT,
        field: SQLSMALLINT,
        value: Option<SQLPOINTER>,
    ) -> SQLRETURN;

    /// `SQLSetDescFieldW` for a character field. `text` includes its NUL unit;
    /// `buffer_length` is the recorded UTF-16LE byte count.
    fn set_desc_field_character_w(
        &self,
        desc: SQLHDESC,
        rec: SQLSMALLINT,
        field: SQLSMALLINT,
        text: &[u16],
        buffer_length: SQLINTEGER,
    ) -> SQLRETURN;

    /// `SQLSetDescRec`: write one descriptor record's fields. `None` passes a
    /// null pointer for each of the three deferred pointer arguments.
    #[allow(clippy::too_many_arguments)]
    fn set_desc_rec(
        &self,
        desc: SQLHDESC,
        rec: SQLSMALLINT,
        type_code: SQLSMALLINT,
        sub_type: SQLSMALLINT,
        length: SQLLEN,
        precision: SQLSMALLINT,
        scale: SQLSMALLINT,
        data_ptr: Option<SQLPOINTER>,
        string_length_ptr: Option<SQLPOINTER>,
        indicator_ptr: Option<SQLPOINTER>,
    ) -> SQLRETURN;

    /// `SQLCopyDesc`: copy every field from `source` to `target` except
    /// `SQL_DESC_ALLOC_TYPE`.
    fn copy_desc(&self, source: SQLHDESC, target: SQLHDESC) -> SQLRETURN;

    /// `SQLNumResultCols`: the return code and the reported column count.
    fn num_result_cols(&self, stmt: SQLHSTMT) -> (SQLRETURN, SQLSMALLINT);

    /// `SQLNumResultCols` with a null `ColumnCountPtr`: the return code.
    fn num_result_cols_null_output(&self, stmt: SQLHSTMT) -> SQLRETURN;

    /// `SQLDescribeCol`: the return code plus the name (`None` when the name
    /// buffer is null), untruncated name length, concise type, column size,
    /// decimal digits, and nullability.
    #[allow(clippy::type_complexity)]
    fn describe_col(
        &self,
        stmt: SQLHSTMT,
        column: SQLUSMALLINT,
        buffer_length: SQLSMALLINT,
        null_name: bool,
    ) -> (
        SQLRETURN,
        Option<String>,
        SQLSMALLINT,
        SQLSMALLINT,
        SQLULEN,
        SQLSMALLINT,
        SQLSMALLINT,
    );

    /// `SQLColAttribute` for a numeric field: the return code and the value.
    fn col_attribute_numeric(
        &self,
        stmt: SQLHSTMT,
        column: SQLUSMALLINT,
        field: SQLUSMALLINT,
    ) -> (SQLRETURN, SQLLEN);

    /// `SQLColAttribute` for a character field: the return code, the decoded
    /// text (`None` for a null `CharacterAttributePtr`), and the untruncated
    /// `StringLengthPtr`.
    fn col_attribute_character(
        &self,
        stmt: SQLHSTMT,
        column: SQLUSMALLINT,
        field: SQLUSMALLINT,
        buffer_length: SQLSMALLINT,
        null_buffer: bool,
    ) -> (SQLRETURN, Option<String>, SQLSMALLINT);

    /// `SQLColAttributeW` for a character field: the return code, the decoded
    /// UTF-16LE text (`None` for a null `CharacterAttributePtr`), and the
    /// untruncated byte `StringLengthPtr`.
    fn col_attribute_character_w(
        &self,
        stmt: SQLHSTMT,
        column: SQLUSMALLINT,
        field: SQLUSMALLINT,
        buffer_length: SQLSMALLINT,
        null_buffer: bool,
    ) -> (SQLRETURN, Option<String>, SQLSMALLINT);

    /// `SQLRowCount`: the return code and the cached row count.
    fn row_count(&self, stmt: SQLHSTMT) -> (SQLRETURN, SQLLEN);

    /// `SQLGetTypeInfo`: the return code. The catalog result set is read with
    /// the existing metadata and fetch methods.
    fn get_type_info(&self, stmt: SQLHSTMT, data_type: SQLSMALLINT) -> SQLRETURN;

    /// `SQLTables`: the return code. Each filter carries its null/NTS/explicit
    /// shape, and the catalog result set is read with the existing metadata and
    /// fetch methods.
    fn tables(
        &self,
        stmt: SQLHSTMT,
        catalog: FilterArg,
        schema: FilterArg,
        table: FilterArg,
        table_type: FilterArg,
    ) -> SQLRETURN;

    /// `SQLColumns`: the return code. Each filter carries its null/NTS/explicit
    /// shape, and the catalog result set is read with the existing metadata and
    /// fetch methods.
    fn columns(
        &self,
        stmt: SQLHSTMT,
        catalog: FilterArg,
        schema: FilterArg,
        table: FilterArg,
        column: FilterArg,
    ) -> SQLRETURN;

    /// `SQLPrimaryKeys`: the return code. The catalog/schema filters carry
    /// their null/NTS/explicit shape (the null pointer is unconstrained) and
    /// the required table filter carries its text. The catalog result set is
    /// read with the existing metadata and fetch methods.
    fn primary_keys(
        &self,
        stmt: SQLHSTMT,
        catalog: FilterArg,
        schema: FilterArg,
        table: FilterArg,
    ) -> SQLRETURN;

    /// `SQLForeignKeys`: the return code. All six filters carry their
    /// null/NTS/explicit shape (a null table selects a mode, but both table
    /// names may not be null). The catalog result set is read with the existing
    /// metadata and fetch methods.
    #[allow(clippy::too_many_arguments)]
    fn foreign_keys(
        &self,
        stmt: SQLHSTMT,
        pk_catalog: FilterArg,
        pk_schema: FilterArg,
        pk_table: FilterArg,
        fk_catalog: FilterArg,
        fk_schema: FilterArg,
        fk_table: FilterArg,
    ) -> SQLRETURN;

    /// `SQLStatistics`: the return code. The catalog/schema filters carry
    /// their null/NTS/explicit shape (the null pointer is unconstrained) and
    /// the required table filter carries its text. `unique` and `reserved` are
    /// the `SQL_INDEX_*` and `SQL_QUICK`/`SQL_ENSURE` values. The catalog
    /// result set is read with the existing metadata and fetch methods.
    fn statistics(
        &self,
        stmt: SQLHSTMT,
        catalog: FilterArg,
        schema: FilterArg,
        table: FilterArg,
        unique: SQLUSMALLINT,
        reserved: SQLUSMALLINT,
    ) -> SQLRETURN;

    /// `SQLSpecialColumns`: the return code. The catalog/schema filters carry
    /// their null/NTS/explicit shape (the null pointer is unconstrained) and
    /// the required table filter carries its text. `identifier_type` is
    /// `SQL_BEST_ROWID`/`SQL_ROWVER`; `scope` and `nullable` are forwarded
    /// verbatim. The catalog result set is read with the existing metadata and
    /// fetch methods.
    #[allow(clippy::too_many_arguments)]
    fn special_columns(
        &self,
        stmt: SQLHSTMT,
        identifier_type: SQLSMALLINT,
        catalog: FilterArg,
        schema: FilterArg,
        table: FilterArg,
        scope: SQLSMALLINT,
        nullable: SQLSMALLINT,
    ) -> SQLRETURN;

    /// `SQLProcedures`: the return code. All three filters carry their
    /// null/NTS/explicit shape (the null pointer is unconstrained); the catalog
    /// is a literal value and the schema/procedure names are search patterns
    /// the backend interprets. The catalog result set is read with the existing
    /// metadata and fetch methods.
    fn procedures(
        &self,
        stmt: SQLHSTMT,
        catalog: FilterArg,
        schema: FilterArg,
        proc: FilterArg,
    ) -> SQLRETURN;

    /// `SQLProcedureColumns`: the return code. All four filters carry their
    /// null/NTS/explicit shape (the null pointer is unconstrained); the catalog
    /// is a literal value and the schema/procedure/column names are search
    /// patterns the backend interprets. The catalog result set is read with the
    /// existing metadata and fetch methods.
    fn procedure_columns(
        &self,
        stmt: SQLHSTMT,
        catalog: FilterArg,
        schema: FilterArg,
        proc: FilterArg,
        column: FilterArg,
    ) -> SQLRETURN;

    /// `SQLTablePrivileges`: the return code. All three filters carry their
    /// null/NTS/explicit shape (the null pointer is unconstrained); the catalog
    /// is a literal value and the schema/table names are search patterns the
    /// backend interprets. The catalog result set is read with the existing
    /// metadata and fetch methods.
    fn table_privileges(
        &self,
        stmt: SQLHSTMT,
        catalog: FilterArg,
        schema: FilterArg,
        table: FilterArg,
    ) -> SQLRETURN;

    /// `SQLColumnPrivileges`: the return code. All four filters carry their
    /// null/NTS/explicit shape (the null pointer is unconstrained for catalog,
    /// schema, and column; the required table carries its text). The catalog,
    /// schema, and table names are literal values and the column name is a
    /// search pattern the backend interprets. The catalog result set is read
    /// with the existing metadata and fetch methods.
    fn column_privileges(
        &self,
        stmt: SQLHSTMT,
        catalog: FilterArg,
        schema: FilterArg,
        table: FilterArg,
        column: FilterArg,
    ) -> SQLRETURN;

    /// `SQLGetInfo`: the return code, the output buffer (read as the
    /// InfoType's C width), and `StringLengthPtr`. `null_value` passes a null
    /// `InfoValuePtr`.
    fn get_info(
        &self,
        dbc: SQLHDBC,
        info_type: SQLUSMALLINT,
        buffer_length: SQLSMALLINT,
        null_value: bool,
    ) -> (SQLRETURN, Vec<u8>, SQLSMALLINT);

    /// `SQLGetFunctions`: the return code and the raw output buffer.
    ///
    /// The buffer is one element for an individual id,
    /// `SQL_API_ALL_FUNCTIONS_SIZE` for `SQL_API_ALL_FUNCTIONS`, and
    /// `SQL_API_ODBC3_ALL_FUNCTIONS_SIZE` for `SQL_API_ODBC3_ALL_FUNCTIONS`.
    fn get_functions(
        &self,
        dbc: SQLHDBC,
        function_id: SQLUSMALLINT,
    ) -> (SQLRETURN, Vec<SQLUSMALLINT>);

    /// `SQLGetData` for ANSI character data. Returns the return code, the
    /// decoded text (`None` for `SQL_NULL_DATA`), and the indicator.
    fn get_data(
        &self,
        stmt: SQLHSTMT,
        column: SQLUSMALLINT,
        target_type: SQLSMALLINT,
        buffer_length: SQLLEN,
    ) -> (SQLRETURN, Option<String>, Option<SQLLEN>);

    /// `SQLGetData` returning the raw target bytes.
    ///
    /// Character targets (`SQL_C_CHAR`/`SQL_C_WCHAR`) allocate at least
    /// `buffer_length` bytes (one byte when it is 0, so the target stays
    /// non-null); fixed targets allocate the C type's size and pass the
    /// recorded `buffer_length` through (the driver ignores it).
    /// `null_indicator` passes
    /// a null `StrLen_or_IndPtr`, matching a capture that records
    /// `nullIndicator: true`.
    fn get_data_bytes(
        &self,
        stmt: SQLHSTMT,
        column: SQLUSMALLINT,
        target_type: SQLSMALLINT,
        buffer_length: SQLLEN,
        null_indicator: bool,
    ) -> (SQLRETURN, SQLLEN, Vec<u8>);

    /// `SQLFreeStmt`.
    fn free_stmt(&self, stmt: SQLHSTMT, option: SQLUSMALLINT) -> SQLRETURN;

    /// `SQLCloseCursor`.
    fn close_cursor(&self, stmt: SQLHSTMT) -> SQLRETURN;

    /// `SQLSetCursorName`. `name` is the `CursorName` buffer (`None` for a
    /// null pointer) and `name_length` is the recorded `NameLength`
    /// (`SQL_NTS` when the capture used a NUL-terminated buffer).
    fn set_cursor_name(
        &self,
        stmt: SQLHSTMT,
        name: Option<&mut [u8]>,
        name_length: SQLSMALLINT,
    ) -> SQLRETURN;

    /// `SQLSetCursorNameW`. `name` is the UTF-16LE `CursorName` buffer (`None`
    /// for a null pointer) and `name_length` is the recorded `NameLength` in
    /// `SQLWCHAR` units (`SQL_NTS` when the capture used a NUL-terminated
    /// buffer).
    fn set_cursor_name_w(
        &self,
        stmt: SQLHSTMT,
        name: Option<&mut [u16]>,
        name_length: SQLSMALLINT,
    ) -> SQLRETURN;

    /// `SQLGetCursorName`: the return code, the decoded name (`None` for a null
    /// `CursorName`), and the untruncated `NameLengthPtr` character count.
    fn get_cursor_name(
        &self,
        stmt: SQLHSTMT,
        buffer_length: SQLSMALLINT,
        null_name: bool,
    ) -> (SQLRETURN, Option<String>, SQLSMALLINT);

    /// `SQLGetCursorNameW`: the return code, the decoded name (`None` for a
    /// null `CursorName`), and the untruncated `NameLengthPtr` in SQLWCHAR
    /// units.
    fn get_cursor_name_w(
        &self,
        stmt: SQLHSTMT,
        buffer_length: SQLSMALLINT,
        null_name: bool,
    ) -> (SQLRETURN, Option<String>, SQLSMALLINT);

    /// `SQLNativeSql`: the return code, the ANSI text that fits in the output
    /// buffer (`None` for a null `OutStatementText`), and the untruncated
    /// `TextLength2Ptr`. `text` is null when the caller supplies a null
    /// `InStatementText` pointer.
    fn native_sql(
        &self,
        dbc: SQLHDBC,
        text: Option<&mut [u8]>,
        text_length: SQLINTEGER,
        buffer_length: SQLINTEGER,
        null_output: bool,
    ) -> (SQLRETURN, Option<String>, SQLINTEGER);

    /// `SQLNativeSqlW`: the return code, the decoded text that fits in the
    /// output buffer (`None` for a null `OutStatementText`), and the
    /// untruncated `TextLength2Ptr` in SQLWCHAR units. `text` is a slice of
    /// UTF-16LE code units; `text_length` and `buffer_length` are unit counts
    /// passed unchanged.
    fn native_sql_w(
        &self,
        dbc: SQLHDBC,
        text: Option<&mut [u16]>,
        text_length: SQLINTEGER,
        buffer_length: SQLINTEGER,
        null_output: bool,
    ) -> (SQLRETURN, Option<String>, SQLINTEGER);

    /// `SQLFreeHandle`.
    fn free_handle(&self, handle_type: SQLSMALLINT, handle: SQLHANDLE) -> SQLRETURN;

    /// `SQLCancelHandle`.
    fn cancel_handle(&self, handle_type: SQLSMALLINT, handle: SQLHANDLE) -> SQLRETURN;

    /// `SQLCancel`: the statement form of `SQLCancelHandle`.
    fn cancel(&self, statement: SQLHANDLE) -> SQLRETURN;

    /// `SQLCompleteAsync`: poll an asynchronous operation. A null
    /// `async_ret_code` passes a null `AsyncRetCodePtr`.
    fn complete_async(
        &self,
        handle_type: SQLSMALLINT,
        handle: SQLHANDLE,
        async_ret_code: Option<&mut SQLRETURN>,
    ) -> SQLRETURN;

    /// The first diagnostic record as `SQLSTATE: message`.
    fn diagnostics(&self, handle_type: SQLSMALLINT, handle: SQLHANDLE) -> String;

    /// `SQLGetDiagRec`: the return code and, when the record exists, its
    /// SQLSTATE without the message.
    fn get_diag_rec(
        &self,
        handle_type: SQLSMALLINT,
        handle: SQLHANDLE,
        record: SQLSMALLINT,
    ) -> (SQLRETURN, Option<String>);

    /// `SQLGetDiagField` for `SQL_DIAG_NUMBER`.
    fn get_diag_field(&self, handle_type: SQLSMALLINT, handle: SQLHANDLE) -> (SQLRETURN, i32);

    /// `SQLGetDiagField` for `SQL_DIAG_CURSOR_ROW_COUNT`.
    fn get_diag_cursor_row_count(
        &self,
        handle_type: SQLSMALLINT,
        handle: SQLHANDLE,
    ) -> (SQLRETURN, SQLLEN);
}
