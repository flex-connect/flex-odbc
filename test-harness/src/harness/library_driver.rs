use crate::*;

/// Uses the linked SDK library.
#[derive(Default)]
pub struct LibraryDriver {
    bound: BoundBuffers,
    parameters: ParamBuffers,
    rowset: RowsetBuffers,
}

impl DriverApi for LibraryDriver {
    fn alloc_handle(&self, handle_type: SQLSMALLINT, input: SQLHANDLE) -> (SQLRETURN, SQLHANDLE) {
        alloc_handle(handle_type, input)
    }

    fn set_env_attr(&self, env: SQLHENV, attribute: SQLINTEGER, value: SQLLEN) -> SQLRETURN {
        set_env_attr(env, attribute, value)
    }

    fn set_connect_attr(
        &self,
        dbc: SQLHDBC,
        attribute: SQLINTEGER,
        value: SQLPOINTER,
        string_length: SQLINTEGER,
    ) -> SQLRETURN {
        set_connect_attr(dbc, attribute, value, string_length)
    }

    fn set_stmt_attr(
        &self,
        stmt: SQLHSTMT,
        attribute: SQLINTEGER,
        value: SQLPOINTER,
        string_length: SQLINTEGER,
    ) -> SQLRETURN {
        set_stmt_attr(stmt, attribute, value, string_length)
    }

    fn driver_connect(
        &self,
        dbc: SQLHDBC,
        input: &mut [u8],
        out: &mut [u8],
    ) -> (SQLRETURN, SQLSMALLINT) {
        driver_connect(dbc, input, out)
    }

    fn connect(
        &self,
        dbc: SQLHDBC,
        server: &mut [u8],
        user: Option<&mut [u8]>,
        auth: Option<&mut [u8]>,
    ) -> SQLRETURN {
        connect(dbc, server, user, auth)
    }

    fn disconnect(&self, dbc: SQLHDBC) -> SQLRETURN {
        disconnect(dbc)
    }

    fn prepare(&self, stmt: SQLHSTMT, text: Option<&mut [u8]>, length: SQLINTEGER) -> SQLRETURN {
        prepare(stmt, text, length)
    }

    fn describe_param(
        &self,
        stmt: SQLHSTMT,
        parameter_number: SQLUSMALLINT,
    ) -> (SQLRETURN, SQLSMALLINT, SQLULEN, SQLSMALLINT, SQLSMALLINT) {
        describe_param(stmt, parameter_number)
    }

    fn num_params(&self, stmt: SQLHSTMT) -> (SQLRETURN, SQLSMALLINT) {
        num_params(stmt)
    }

    fn exec_direct(
        &self,
        stmt: SQLHSTMT,
        text: Option<&mut [u8]>,
        length: SQLINTEGER,
    ) -> SQLRETURN {
        exec_direct(stmt, text, length)
    }

    fn execute(&self, stmt: SQLHSTMT) -> SQLRETURN {
        execute(stmt)
    }

    fn more_results(&self, stmt: SQLHSTMT) -> SQLRETURN {
        more_results(stmt)
    }

    fn param_data(&self, stmt: SQLHSTMT) -> (SQLRETURN, usize) {
        param_data(stmt)
    }

    fn put_data(&self, stmt: SQLHSTMT, data: Option<&[u8]>, length: SQLLEN) -> SQLRETURN {
        put_data(stmt, data, length)
    }

    fn fetch(&self, stmt: SQLHSTMT) -> SQLRETURN {
        fetch(stmt)
    }

    fn bind_col(
        &self,
        stmt: SQLHSTMT,
        column: SQLUSMALLINT,
        target_type: SQLSMALLINT,
        buffer_length: SQLLEN,
        target: bool,
        indicator: bool,
    ) -> SQLRETURN {
        // SAFETY: the statement is live and the buffers are owned by this
        // driver for as long as the binding exists.
        unsafe {
            bind_retained(
                &self.bound,
                |target_value, buffer_length, indicator_ptr| {
                    SQLBindCol(
                        stmt,
                        column,
                        target_type,
                        target_value,
                        buffer_length,
                        indicator_ptr,
                    )
                },
                stmt,
                column,
                target_type,
                buffer_length,
                target,
                indicator,
            )
        }
    }

    fn fetch_bound(&self, stmt: SQLHSTMT) -> (SQLRETURN, Vec<BoundValue>) {
        fetch_bound_values(&self.bound, fetch(stmt), stmt)
    }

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
    ) {
        // Read the rowset size before the fetch: SQLGetStmtAttr clears the
        // statement's diagnostics, and a failing fetch's SQLSTATE must survive.
        let rowset_size = current_rowset_size(stmt);
        let return_code = fetch_scroll(stmt, fetch_orientation, fetch_offset);
        let bindings = if success(return_code) {
            self.bound.snapshot(stmt)
        } else {
            Vec::new()
        };
        (
            return_code,
            bindings,
            self.rowset.fetched(stmt),
            self.rowset.statuses(stmt, rowset_size),
        )
    }

    fn extended_fetch(
        &self,
        stmt: SQLHSTMT,
        fetch_orientation: SQLUSMALLINT,
        fetch_offset: SQLLEN,
    ) -> ExtendedFetchOutcome {
        // Read the rowset size before the fetch: SQLGetStmtAttr clears the
        // statement's diagnostics, and a failing fetch's SQLSTATE must survive.
        let rowset_size = current_rowset_size(stmt);
        extended_fetch_outcome(
            stmt,
            rowset_size,
            fetch_orientation,
            fetch_offset,
            |orientation, offset, row_count, row_status| {
                // SAFETY: the statement is live and both output buffers are
                // sized for the current rowset.
                unsafe { SQLExtendedFetch(stmt, orientation, offset, row_count, row_status) }
            },
            &self.bound,
            &self.rowset,
        )
    }

    fn set_stmt_attr_row_status_ptr(&self, stmt: SQLHSTMT) -> SQLRETURN {
        let pointer = self.rowset.set_row_status(stmt).cast();
        set_stmt_attr_pointer(stmt, SQL_ATTR_ROW_STATUS_PTR, pointer)
    }

    fn set_stmt_attr_rows_fetched_ptr(&self, stmt: SQLHSTMT) -> SQLRETURN {
        let pointer = self.rowset.set_rows_fetched(stmt).cast();
        set_stmt_attr_pointer(stmt, SQL_ATTR_ROWS_FETCHED_PTR, pointer)
    }

    fn set_stmt_attr_row_bind_offset_ptr(&self, stmt: SQLHSTMT, offset: isize) -> SQLRETURN {
        let pointer = self.bound.set_bind_offset(stmt, offset).cast();
        set_stmt_attr_pointer(stmt, SQL_ATTR_ROW_BIND_OFFSET_PTR, pointer)
    }

    fn set_stmt_attr_fetch_bookmark_ptr(
        &self,
        stmt: SQLHSTMT,
        source: FetchBookmarkSource,
    ) -> SQLRETURN {
        let pointer = self.bound.fetch_bookmark_pointer(stmt, source);
        set_stmt_attr_pointer(stmt, SQL_ATTR_FETCH_BOOKMARK_PTR, pointer)
    }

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
    ) -> SQLRETURN {
        // SAFETY: the statement is live and the buffers are owned by this
        // driver for as long as the binding exists.
        unsafe {
            bind_parameter_retained(
                &self.parameters,
                |data, length, indicator_ptr| {
                    bind_parameter(
                        stmt,
                        parameter,
                        input_output_type,
                        value_type,
                        parameter_type,
                        column_size,
                        decimal_digits,
                        data,
                        length,
                        indicator_ptr,
                    )
                },
                stmt,
                parameter,
                value_type,
                value,
                buffer_length,
                indicator,
            )
        }
    }

    fn bind_parameter_value(
        &self,
        stmt: SQLHSTMT,
        binding: &crate::parameter_baselines::ParameterBinding,
    ) -> SQLRETURN {
        let (data, indicator) =
            parameter_value_bytes(&binding.value, binding.value_type, binding.parameter_type);
        let parameter = binding.number;
        // SAFETY: the statement is live and the buffers are owned by this
        // driver for as long as the binding exists.
        unsafe {
            bind_parameter_value_retained(
                &self.parameters,
                |data, length, indicator_ptr| {
                    bind_parameter(
                        stmt,
                        parameter,
                        binding.input_output_type,
                        binding.value_type,
                        binding.parameter_type,
                        binding.column_size,
                        binding.decimal_digits,
                        data,
                        length,
                        indicator_ptr,
                    )
                },
                stmt,
                parameter,
                data,
                indicator,
            )
        }
    }

    fn parameter_output(
        &self,
        stmt: SQLHSTMT,
        parameter: SQLUSMALLINT,
    ) -> Option<(Vec<u8>, SQLLEN)> {
        self.parameters.read(stmt, parameter)
    }

    fn get_stmt_attr_handle(&self, stmt: SQLHSTMT, attribute: SQLINTEGER) -> (SQLRETURN, SQLHDESC) {
        get_stmt_attr_handle(stmt, attribute)
    }

    fn set_stmt_attr_handle(
        &self,
        stmt: SQLHSTMT,
        attribute: SQLINTEGER,
        value: Option<SQLHDESC>,
    ) -> SQLRETURN {
        set_stmt_attr_handle(stmt, attribute, value)
    }

    fn get_desc_field_numeric(
        &self,
        desc: SQLHDESC,
        rec: SQLSMALLINT,
        field: SQLSMALLINT,
    ) -> (SQLRETURN, SQLLEN) {
        get_desc_field_numeric(desc, rec, field)
    }

    fn get_desc_field_pointer(
        &self,
        desc: SQLHDESC,
        rec: SQLSMALLINT,
        field: SQLSMALLINT,
    ) -> (SQLRETURN, bool) {
        get_desc_field_pointer(desc, rec, field)
    }

    fn get_desc_field_character(
        &self,
        desc: SQLHDESC,
        rec: SQLSMALLINT,
        field: SQLSMALLINT,
        buffer_length: SQLINTEGER,
    ) -> (SQLRETURN, Option<String>, SQLINTEGER) {
        get_desc_field_character(desc, rec, field, buffer_length)
    }

    fn get_desc_field_numeric_w(
        &self,
        desc: SQLHDESC,
        rec: SQLSMALLINT,
        field: SQLSMALLINT,
    ) -> (SQLRETURN, SQLLEN) {
        get_desc_field_numeric_w(desc, rec, field)
    }

    fn get_desc_field_pointer_w(
        &self,
        desc: SQLHDESC,
        rec: SQLSMALLINT,
        field: SQLSMALLINT,
    ) -> (SQLRETURN, bool) {
        get_desc_field_pointer_w(desc, rec, field)
    }

    fn get_desc_field_character_w(
        &self,
        desc: SQLHDESC,
        rec: SQLSMALLINT,
        field: SQLSMALLINT,
        buffer_length: SQLINTEGER,
        null_buffer: bool,
    ) -> (SQLRETURN, Option<String>, SQLINTEGER) {
        get_desc_field_character_w(desc, rec, field, buffer_length, null_buffer)
    }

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
    ) -> SQLRETURN {
        get_desc_rec(
            desc,
            rec,
            name,
            buffer_length,
            string_length,
            type_,
            sub_type,
            length,
            precision,
            scale,
            nullable,
        )
    }

    fn exec_direct_w(&self, stmt: SQLHSTMT, text: &[u16], length: SQLINTEGER) -> SQLRETURN {
        exec_direct_w(stmt, text, length)
    }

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
    ) -> SQLRETURN {
        get_desc_rec_w(
            desc,
            rec,
            name,
            buffer_length,
            string_length,
            type_,
            sub_type,
            length,
            precision,
            scale,
            nullable,
        )
    }

    fn set_desc_field_numeric(
        &self,
        desc: SQLHDESC,
        rec: SQLSMALLINT,
        field: SQLSMALLINT,
        value: SQLLEN,
        buffer_length: SQLINTEGER,
    ) -> SQLRETURN {
        set_desc_field_numeric(desc, rec, field, value, buffer_length)
    }

    fn set_desc_field_pointer(
        &self,
        desc: SQLHDESC,
        rec: SQLSMALLINT,
        field: SQLSMALLINT,
        value: Option<SQLPOINTER>,
    ) -> SQLRETURN {
        set_desc_field_pointer(desc, rec, field, value)
    }

    fn set_desc_field_character(
        &self,
        desc: SQLHDESC,
        rec: SQLSMALLINT,
        field: SQLSMALLINT,
        text: &[u8],
        buffer_length: SQLINTEGER,
    ) -> SQLRETURN {
        set_desc_field_character(desc, rec, field, text, buffer_length)
    }

    fn set_desc_field_numeric_w(
        &self,
        desc: SQLHDESC,
        rec: SQLSMALLINT,
        field: SQLSMALLINT,
        value: SQLLEN,
        buffer_length: SQLINTEGER,
    ) -> SQLRETURN {
        set_desc_field_numeric_w(desc, rec, field, value, buffer_length)
    }

    fn set_desc_field_pointer_w(
        &self,
        desc: SQLHDESC,
        rec: SQLSMALLINT,
        field: SQLSMALLINT,
        value: Option<SQLPOINTER>,
    ) -> SQLRETURN {
        set_desc_field_pointer_w(desc, rec, field, value)
    }

    fn set_desc_field_character_w(
        &self,
        desc: SQLHDESC,
        rec: SQLSMALLINT,
        field: SQLSMALLINT,
        text: &[u16],
        buffer_length: SQLINTEGER,
    ) -> SQLRETURN {
        set_desc_field_character_w(desc, rec, field, text, buffer_length)
    }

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
    ) -> SQLRETURN {
        set_desc_rec(
            desc,
            rec,
            type_code,
            sub_type,
            length,
            precision,
            scale,
            data_ptr,
            string_length_ptr,
            indicator_ptr,
        )
    }

    fn copy_desc(&self, source: SQLHDESC, target: SQLHDESC) -> SQLRETURN {
        copy_desc(source, target)
    }

    fn num_result_cols(&self, stmt: SQLHSTMT) -> (SQLRETURN, SQLSMALLINT) {
        num_result_cols(stmt)
    }

    fn num_result_cols_null_output(&self, stmt: SQLHSTMT) -> SQLRETURN {
        num_result_cols_null_output(stmt)
    }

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
    ) {
        describe_col(stmt, column, buffer_length, null_name)
    }

    fn col_attribute_numeric(
        &self,
        stmt: SQLHSTMT,
        column: SQLUSMALLINT,
        field: SQLUSMALLINT,
    ) -> (SQLRETURN, SQLLEN) {
        col_attribute_numeric(stmt, column, field)
    }

    fn col_attribute_character(
        &self,
        stmt: SQLHSTMT,
        column: SQLUSMALLINT,
        field: SQLUSMALLINT,
        buffer_length: SQLSMALLINT,
        null_buffer: bool,
    ) -> (SQLRETURN, Option<String>, SQLSMALLINT) {
        col_attribute_character(stmt, column, field, buffer_length, null_buffer)
    }

    fn col_attribute_character_w(
        &self,
        stmt: SQLHSTMT,
        column: SQLUSMALLINT,
        field: SQLUSMALLINT,
        buffer_length: SQLSMALLINT,
        null_buffer: bool,
    ) -> (SQLRETURN, Option<String>, SQLSMALLINT) {
        col_attribute_character_w(stmt, column, field, buffer_length, null_buffer)
    }

    fn row_count(&self, stmt: SQLHSTMT) -> (SQLRETURN, SQLLEN) {
        row_count(stmt)
    }

    fn get_type_info(&self, stmt: SQLHSTMT, data_type: SQLSMALLINT) -> SQLRETURN {
        get_type_info(stmt, data_type)
    }

    fn tables(
        &self,
        stmt: SQLHSTMT,
        catalog: FilterArg,
        schema: FilterArg,
        table: FilterArg,
        table_type: FilterArg,
    ) -> SQLRETURN {
        tables(stmt, catalog, schema, table, table_type)
    }

    fn columns(
        &self,
        stmt: SQLHSTMT,
        catalog: FilterArg,
        schema: FilterArg,
        table: FilterArg,
        column: FilterArg,
    ) -> SQLRETURN {
        columns(stmt, catalog, schema, table, column)
    }

    fn primary_keys(
        &self,
        stmt: SQLHSTMT,
        catalog: FilterArg,
        schema: FilterArg,
        table: FilterArg,
    ) -> SQLRETURN {
        primary_keys(stmt, catalog, schema, table)
    }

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
    ) -> SQLRETURN {
        foreign_keys(
            stmt, pk_catalog, pk_schema, pk_table, fk_catalog, fk_schema, fk_table,
        )
    }

    fn statistics(
        &self,
        stmt: SQLHSTMT,
        catalog: FilterArg,
        schema: FilterArg,
        table: FilterArg,
        unique: SQLUSMALLINT,
        reserved: SQLUSMALLINT,
    ) -> SQLRETURN {
        statistics(stmt, catalog, schema, table, unique, reserved)
    }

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
    ) -> SQLRETURN {
        special_columns(
            stmt,
            identifier_type,
            catalog,
            schema,
            table,
            scope,
            nullable,
        )
    }

    fn procedures(
        &self,
        stmt: SQLHSTMT,
        catalog: FilterArg,
        schema: FilterArg,
        proc: FilterArg,
    ) -> SQLRETURN {
        procedures(stmt, catalog, schema, proc)
    }

    fn procedure_columns(
        &self,
        stmt: SQLHSTMT,
        catalog: FilterArg,
        schema: FilterArg,
        proc: FilterArg,
        column: FilterArg,
    ) -> SQLRETURN {
        procedure_columns(stmt, catalog, schema, proc, column)
    }

    fn table_privileges(
        &self,
        stmt: SQLHSTMT,
        catalog: FilterArg,
        schema: FilterArg,
        table: FilterArg,
    ) -> SQLRETURN {
        table_privileges(stmt, catalog, schema, table)
    }

    fn column_privileges(
        &self,
        stmt: SQLHSTMT,
        catalog: FilterArg,
        schema: FilterArg,
        table: FilterArg,
        column: FilterArg,
    ) -> SQLRETURN {
        column_privileges(stmt, catalog, schema, table, column)
    }

    fn get_info(
        &self,
        dbc: SQLHDBC,
        info_type: SQLUSMALLINT,
        buffer_length: SQLSMALLINT,
        null_value: bool,
    ) -> (SQLRETURN, Vec<u8>, SQLSMALLINT) {
        get_info(dbc, info_type, buffer_length, null_value)
    }

    fn get_functions(
        &self,
        dbc: SQLHDBC,
        function_id: SQLUSMALLINT,
    ) -> (SQLRETURN, Vec<SQLUSMALLINT>) {
        get_functions(dbc, function_id)
    }

    fn get_data(
        &self,
        stmt: SQLHSTMT,
        column: SQLUSMALLINT,
        target_type: SQLSMALLINT,
        buffer_length: SQLLEN,
    ) -> (SQLRETURN, Option<String>, Option<SQLLEN>) {
        get_data(stmt, column, target_type, buffer_length)
    }

    fn get_data_bytes(
        &self,
        stmt: SQLHSTMT,
        column: SQLUSMALLINT,
        target_type: SQLSMALLINT,
        buffer_length: SQLLEN,
        null_indicator: bool,
    ) -> (SQLRETURN, SQLLEN, Vec<u8>) {
        let mut buffer = target_buffer(target_type, buffer_length);
        let pointer = if buffer.is_empty() {
            std::ptr::null_mut()
        } else {
            buffer.as_mut_ptr().cast()
        };
        let mut indicator: SQLLEN = 0;
        let indicator_ptr: *mut SQLLEN = if null_indicator {
            std::ptr::null_mut()
        } else {
            &mut indicator
        };
        // SAFETY: the statement handle is live, the target buffer is writable
        // for the C target's size, and a non-null indicator pointer is valid.
        let return_code = unsafe {
            SQLGetData(
                stmt,
                column,
                target_type,
                pointer,
                buffer_length,
                indicator_ptr,
            )
        };
        (return_code, indicator, buffer)
    }

    fn free_stmt(&self, stmt: SQLHSTMT, option: SQLUSMALLINT) -> SQLRETURN {
        let return_code = free_stmt(stmt, option);
        if success(return_code) && (option == SQL_UNBIND || option == SQL_DROP) {
            self.bound.remove_statement(stmt);
            self.rowset.remove_statement(stmt);
        }
        return_code
    }

    fn close_cursor(&self, stmt: SQLHSTMT) -> SQLRETURN {
        close_cursor(stmt)
    }

    fn set_cursor_name(
        &self,
        stmt: SQLHSTMT,
        name: Option<&mut [u8]>,
        name_length: SQLSMALLINT,
    ) -> SQLRETURN {
        set_cursor_name(stmt, name, name_length)
    }

    fn set_cursor_name_w(
        &self,
        stmt: SQLHSTMT,
        name: Option<&mut [u16]>,
        name_length: SQLSMALLINT,
    ) -> SQLRETURN {
        set_cursor_name_w(stmt, name, name_length)
    }

    fn get_cursor_name(
        &self,
        stmt: SQLHSTMT,
        buffer_length: SQLSMALLINT,
        null_name: bool,
    ) -> (SQLRETURN, Option<String>, SQLSMALLINT) {
        get_cursor_name(stmt, buffer_length, null_name)
    }

    fn get_cursor_name_w(
        &self,
        stmt: SQLHSTMT,
        buffer_length: SQLSMALLINT,
        null_name: bool,
    ) -> (SQLRETURN, Option<String>, SQLSMALLINT) {
        get_cursor_name_w(stmt, buffer_length, null_name)
    }

    fn native_sql(
        &self,
        dbc: SQLHDBC,
        text: Option<&mut [u8]>,
        text_length: SQLINTEGER,
        buffer_length: SQLINTEGER,
        null_output: bool,
    ) -> (SQLRETURN, Option<String>, SQLINTEGER) {
        native_sql(dbc, text, text_length, buffer_length, null_output)
    }

    fn native_sql_w(
        &self,
        dbc: SQLHDBC,
        text: Option<&mut [u16]>,
        text_length: SQLINTEGER,
        buffer_length: SQLINTEGER,
        null_output: bool,
    ) -> (SQLRETURN, Option<String>, SQLINTEGER) {
        native_sql_w(dbc, text, text_length, buffer_length, null_output)
    }

    fn free_handle(&self, handle_type: SQLSMALLINT, handle: SQLHANDLE) -> SQLRETURN {
        let return_code = free_handle(handle_type, handle);
        if handle_type == SQL_HANDLE_STMT && success(return_code) {
            self.bound.remove_statement(handle);
            self.rowset.remove_statement(handle);
        }
        return_code
    }

    fn cancel_handle(&self, handle_type: SQLSMALLINT, handle: SQLHANDLE) -> SQLRETURN {
        cancel_handle(handle_type, handle)
    }

    fn cancel(&self, statement: SQLHANDLE) -> SQLRETURN {
        cancel(statement)
    }

    fn complete_async(
        &self,
        handle_type: SQLSMALLINT,
        handle: SQLHANDLE,
        async_ret_code: Option<&mut SQLRETURN>,
    ) -> SQLRETURN {
        complete_async(handle_type, handle, async_ret_code)
    }

    fn diagnostics(&self, handle_type: SQLSMALLINT, handle: SQLHANDLE) -> String {
        diagnostics(handle_type, handle)
    }

    fn get_diag_rec(
        &self,
        handle_type: SQLSMALLINT,
        handle: SQLHANDLE,
        record: SQLSMALLINT,
    ) -> (SQLRETURN, Option<String>) {
        get_diag_rec(handle_type, handle, record)
    }

    fn get_diag_field(&self, handle_type: SQLSMALLINT, handle: SQLHANDLE) -> (SQLRETURN, i32) {
        get_diag_field(handle_type, handle)
    }

    fn get_diag_cursor_row_count(
        &self,
        handle_type: SQLSMALLINT,
        handle: SQLHANDLE,
    ) -> (SQLRETURN, SQLLEN) {
        get_diag_cursor_row_count(handle_type, handle)
    }
}
