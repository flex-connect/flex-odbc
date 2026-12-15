namespace SqlServerBaseline;

internal static partial class Scenarios
{
    // The numeric core attributes captured for every column family. The
    // SQL_COLUMN_* members are the ODBC 2.x aliases an ODBC 3.x driver must
    // still accept; for LENGTH/PRECISION/SCALE they carry different meanings
    // than the SQL_DESC_* fields.
    private static readonly ushort[] CoreAttributeFields =
    [
        Odbc.SQL_DESC_CONCISE_TYPE,
        Odbc.SQL_DESC_TYPE,
        Odbc.SQL_DESC_NULLABLE,
        Odbc.SQL_DESC_PRECISION,
        Odbc.SQL_COLUMN_PRECISION,
        Odbc.SQL_DESC_SCALE,
        Odbc.SQL_COLUMN_SCALE,
        Odbc.SQL_DESC_LENGTH,
        Odbc.SQL_COLUMN_LENGTH,
        Odbc.SQL_DESC_OCTET_LENGTH,
        Odbc.SQL_DESC_DISPLAY_SIZE,
    ];

    // The informational numeric attributes (SQL_DESC_COUNT ignores the
    // column number; it is captured here for the executed result).
    private static readonly ushort[] InformationAttributeFields =
    [
        Odbc.SQL_DESC_UNSIGNED,
        Odbc.SQL_DESC_UPDATABLE,
        Odbc.SQL_DESC_SEARCHABLE,
        Odbc.SQL_DESC_CASE_SENSITIVE,
        Odbc.SQL_DESC_AUTO_UNIQUE_VALUE,
        Odbc.SQL_DESC_NUM_PREC_RADIX,
        Odbc.SQL_DESC_FIXED_PREC_SCALE,
        Odbc.SQL_DESC_UNNAMED,
        Odbc.SQL_DESC_COUNT,
    ];

    // The type name and literal delimiters per column family. They are derived
    // from the SQL type, so each family pins its own rule.
    private static readonly ushort[] TypeNameAttributeFields =
    [
        Odbc.SQL_DESC_TYPE_NAME,
        Odbc.SQL_DESC_LITERAL_PREFIX,
        Odbc.SQL_DESC_LITERAL_SUFFIX,
    ];

    // The character attributes captured for the INTEGER column. NAME/LABEL
    // and TYPE_NAME/literal/local-name are derivable from the wire record;
    // SQL Server returns empty strings for table/schema/catalog and the base
    // names, matching the reference's "cannot be determined" fallback.
    private static readonly ushort[] CharacterAttributeFields =
    [
        Odbc.SQL_DESC_NAME,
        Odbc.SQL_DESC_LABEL,
        Odbc.SQL_DESC_TYPE_NAME,
        Odbc.SQL_DESC_TABLE_NAME,
        Odbc.SQL_DESC_BASE_COLUMN_NAME,
        Odbc.SQL_DESC_BASE_TABLE_NAME,
        Odbc.SQL_DESC_SCHEMA_NAME,
        Odbc.SQL_DESC_CATALOG_NAME,
        Odbc.SQL_DESC_LITERAL_PREFIX,
        Odbc.SQL_DESC_LITERAL_SUFFIX,
        Odbc.SQL_DESC_LOCAL_TYPE_NAME,
    ];

    internal static IReadOnlyList<ScenarioDefinition> Metadata { get; } =
    [
        new("num_result_cols_after_execute", 1, "flex", "portable", context =>
        {
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectCustomers);
            context.NumResultCols(stmt, out _, ["return", "result"]);
        }),
        new("num_result_cols_country_revenue", 1, "flex", "portable", context =>
        {
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectCountryRevenue);
            context.NumResultCols(stmt, out _, ["return", "result"]);
        }),
        new("describe_col_identity", 1, "flex", "portable", context =>
        {
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectCustomers);
            context.DescribeCol(stmt, 1, out _);
        }),
        new("describe_col_name", 1, "flex", "portable", context =>
        {
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectCustomers);
            context.DescribeCol(stmt, 2, out _);
        }),
        new("describe_col_type", 1, "flex", "portable", context =>
        {
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectOrderRevenue);
            context.DescribeCol(stmt, 1, out _);
        }),
        new("describe_col_size", 1, "flex", "portable", context =>
        {
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectCountry);
            context.DescribeCol(stmt, 1, out _);
        }),
        new("describe_col_nullable", 1, "flex", "portable", context =>
        {
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectNullableValue);
            context.DescribeCol(stmt, 1, out _);
        }),
        new("row_count_for_select", 1, "flex", "portable", context =>
        {
            // The SELECT path has no affected-row count: the reference leaves
            // the value driver-defined, and SQL Server returns -1.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectCustomers);
            context.RowCount(stmt, out _, ["return", "result"]);
        }),
        new("describe_col_timestamp", 1, "flex", "portable", context =>
        {
            // created_at TIMESTAMP: the source of the timestamp conversions.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectCustomerTypes);
            context.DescribeCol(stmt, 1, out _);
        }),
        new("describe_col_bit", 1, "flex", "portable", context =>
        {
            // active BIT: the source of the bit conversions.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectCustomerTypes);
            context.DescribeCol(stmt, 2, out _);
        }),
        new("describe_col_double", 1, "flex", "portable", context =>
        {
            // rating FLOAT/DOUBLE: the source of the double conversions.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectCustomerTypes);
            context.DescribeCol(stmt, 3, out _);
        }),
        new("num_result_cols_before_execute", 1, "flex", "portable", context =>
        {
            // The reference permits SQLNumResultCols only in the prepared,
            // executed, or positioned state; an unprepared, unexecuted
            // statement is a function-sequence error.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.NumResultCols(stmt, out _, ["return", "sql_state"]);
        }),
        new("num_result_cols_after_non_query", 1, "flex", "portable", context =>
        {
            // A statement that returns no columns reports a count of 0.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, NonQuerySql);
            context.NumResultCols(stmt, out _, ["return", "result"]);
        }),
        new("num_result_cols_after_failed_execute", 1, "flex", "portable", context =>
        {
            // A failed execute leaves the statement unprepared/unexecuted, so
            // metadata is a function-sequence error. The SQL carries the mock
            // sidecar's FAIL marker so replay reproduces the failed execute;
            // only the portable return is asserted, not the server's 42S02.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, InvalidSqlWithReplayMarker, match: ["return"]);
            context.NumResultCols(stmt, out _, ["return", "sql_state"]);
        }),
        new("num_result_cols_after_close_cursor", 1, "flex", "portable", context =>
        {
            // Closing the cursor discards the result metadata with it: the
            // follow-up call is a function-sequence error.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectCustomerIds);
            context.NumResultCols(stmt, out _, ["return", "result"]);
            context.CloseCursor(stmt, ["return"]);
            context.NumResultCols(stmt, out _, ["return", "sql_state"]);
        }),
        new("num_result_cols_after_free_stmt_close", 1, "flex", "portable", context =>
        {
            // SQLFreeStmt(SQL_CLOSE) discards the cursor like SQLCloseCursor.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectCustomerIds);
            context.NumResultCols(stmt, out _, ["return", "result"]);
            context.FreeStmt(stmt, Odbc.SQL_CLOSE);
            context.NumResultCols(stmt, out _, ["return", "sql_state"]);
        }),
        new("num_result_cols_after_disconnect", 1, "flex", "portable", context =>
        {
            // D1: SQLDisconnect invalidates the connection's live statements.
            (_, IntPtr dbc, IntPtr stmt) = SetupWithStatement(context);
            context.Disconnect(dbc);
            context.NumResultCols(stmt, out _, ["return", "sql_state"]);
        }),
        new("num_result_cols_null_output", 1, "flex", "dm", context =>
        {
            // Execute first so the Driver Manager reaches the output-pointer
            // validation instead of its earlier sequence check.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectCustomerIds);
            context.NumResultColsNullOutput(stmt);
        }),
        new("num_result_cols_invalid_handle", 1, "flex", "dm", context =>
        {
            // The Driver Manager screens a null statement handle.
            context.NumResultCols(IntPtr.Zero, out _, ["return"]);
        }),
        new("describe_col_bookmark_zero", 1, "flex", "portable", context =>
        {
            // ColumnNumber 0 is the bookmark column; SQL_ATTR_USE_BOOKMARKS is
            // SQL_UB_OFF by default, so the reference's 07009 applies.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectCustomers);
            context.DescribeCol(stmt, 0, out _, match: ["return", "sql_state"]);
        }),
        new("describe_col_column_out_of_range", 1, "flex", "portable", context =>
        {
            // ColumnNumber greater than the result column count is an invalid
            // descriptor index (the reference's 07009).
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectCustomers);
            context.DescribeCol(stmt, 3, out _, match: ["return", "sql_state"]);
        }),
        new("describe_col_before_execute", 1, "flex", "portable", context =>
        {
            // The reference permits SQLDescribeCol only after prepare/execute
            // or a catalog function; an unexecuted statement is a sequence
            // error.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.DescribeCol(stmt, 1, out _, match: ["return", "sql_state"]);
        }),
        new("describe_col_after_close_cursor", 1, "flex", "portable", context =>
        {
            // Closing the cursor discards the result metadata; describing a
            // column afterwards is a sequence error.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectCustomerIds);
            context.CloseCursor(stmt, ["return"]);
            context.DescribeCol(stmt, 1, out _, match: ["return", "sql_state"]);
        }),
        new("describe_col_after_free_stmt_close", 1, "flex", "portable", context =>
        {
            // SQLFreeStmt(SQL_CLOSE) discards the cursor like SQLCloseCursor.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectCustomerIds);
            context.FreeStmt(stmt, Odbc.SQL_CLOSE);
            context.DescribeCol(stmt, 1, out _, match: ["return", "sql_state"]);
        }),
        new("describe_col_after_non_query", 1, "flex", "portable", context =>
        {
            // A statement that returned no result set has no columns to
            // describe.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, NonQuerySql);
            context.DescribeCol(stmt, 1, out _, match: ["return", "sql_state"]);
        }),
        new("describe_col_after_disconnect", 1, "flex", "portable", context =>
        {
            // D1: SQLDisconnect invalidates the connection's live statements.
            (_, IntPtr dbc, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectCustomerIds);
            context.Disconnect(dbc);
            context.DescribeCol(stmt, 1, out _, match: ["return", "sql_state"]);
        }),
        new("describe_col_name_truncated", 1, "flex", "portable", context =>
        {
            // "name" is four characters; a three-character buffer keeps two
            // plus the terminator, reports four as the untruncated length, and
            // returns SQL_SUCCESS_WITH_INFO/01004. Match the SQLSTATE too so
            // replay verifies the truncation warning and not just the values.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectCustomers);
            context.DescribeCol(
                stmt,
                2,
                out _,
                nameBufferLength: 3,
                match: ["return", "result", "sql_state"]);
        }),
        new("describe_col_null_name_buffer", 1, "flex", "portable", context =>
        {
            // The reference defines a null ColumnName: the name is not
            // returned, but NameLengthPtr still receives its length.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectCustomers);
            context.DescribeCol(stmt, 2, out _, nullNameBuffer: true);
        }),
        new("describe_col_null_handle", 1, "flex", "dm", context =>
        {
            // The Driver Manager screens a null statement handle.
            context.DescribeCol(IntPtr.Zero, 1, out _, match: ["return"]);
        }),
        new("describe_col_after_free_stmt_drop", 1, "flex", "dm", context =>
        {
            // SQL_DROP frees the statement; a describe on the stale handle is
            // screened by the Driver Manager (use after free).
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectCustomerIds);
            context.FreeStmt(stmt, Odbc.SQL_DROP);
            context.DescribeCol(stmt, 1, out _, match: ["return"]);
        }),
        new("col_attribute_core_integer", 1, "flex", "portable", context =>
        {
            // INTEGER (customer_id): the numeric core attributes. The
            // SQL_COLUMN_* aliases are the ODBC 2.x values an ODBC 3.x driver
            // must still accept; they do not share the SQL_DESC_* values for
            // length/precision/scale.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectCustomers);
            NumericAttributes(context, stmt, 1, CoreAttributeFields);
        }),
        new("col_attribute_info_integer", 1, "flex", "portable", context =>
        {
            // INTEGER: the informational attributes plus SQL_DESC_COUNT. The
            // result has two columns, so COUNT ignores ColumnNumber 1 and
            // reports 2.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectCustomers);
            NumericAttributes(context, stmt, 1, InformationAttributeFields);
        }),
        new("col_attribute_character_integer", 1, "flex", "portable", context =>
        {
            // INTEGER: every character attribute. SQL Server returns an empty
            // string for the table/schema/catalog and base names of a simple
            // column select, so those match the reference's empty fallback.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectCustomers);
            CharacterAttributes(context, stmt, 1, CharacterAttributeFields);
        }),
        new("col_attribute_core_varchar", 1, "flex", "portable", context =>
        {
            // VARCHAR(2) (country): single-byte character size/octet rules.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectCountry);
            NumericAttributes(context, stmt, 1, CoreAttributeFields);
            // The character-side values for the information fields that differ
            // from noncharacter columns: unsigned, searchable, case-sensitive,
            // and radix.
            context.ColAttributeNumeric(stmt, 1, Odbc.SQL_DESC_UNSIGNED);
            context.ColAttributeNumeric(stmt, 1, Odbc.SQL_DESC_SEARCHABLE);
            context.ColAttributeNumeric(stmt, 1, Odbc.SQL_DESC_CASE_SENSITIVE);
            context.ColAttributeNumeric(stmt, 1, Odbc.SQL_DESC_NUM_PREC_RADIX);
            CharacterAttributes(context, stmt, 1, TypeNameAttributeFields);
        }),
        new("col_attribute_core_wvarchar", 1, "flex", "portable", context =>
        {
            // WVARCHAR(64) (name): the octet length is twice the character
            // size; TYPE_NAME is the wide type name.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectCustomers);
            NumericAttributes(context, stmt, 2, CoreAttributeFields);
            CharacterAttributes(context, stmt, 2, TypeNameAttributeFields);
        }),
        new("col_attribute_core_decimal", 1, "flex", "portable", context =>
        {
            // DECIMAL(10,2) (credit_limit): precision/scale/length/octet are
            // the numeric rules, not the character-size rules.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectCreditLimits);
            NumericAttributes(context, stmt, 1, CoreAttributeFields);
            // DECIMAL is the family where fixed precision/scale could apply.
            context.ColAttributeNumeric(stmt, 1, Odbc.SQL_DESC_FIXED_PREC_SCALE);
            context.ColAttributeNumeric(stmt, 1, Odbc.SQL_DESC_NUM_PREC_RADIX);
            context.ColAttributeNumeric(stmt, 1, Odbc.SQL_DESC_UNSIGNED);
            CharacterAttributes(context, stmt, 1, TypeNameAttributeFields);
        }),
        new("col_attribute_core_timestamp", 1, "flex", "portable", context =>
        {
            // TIMESTAMP (created_at): SQL_DESC_TYPE is the verbose datetime
            // type while SQL_DESC_CONCISE_TYPE is SQL_TYPE_TIMESTAMP, and the
            // fractional-seconds precision comes from SQL_DESC_PRECISION.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectCreatedAt);
            NumericAttributes(context, stmt, 1, CoreAttributeFields);
            CharacterAttributes(context, stmt, 1, TypeNameAttributeFields);
        }),
        new("col_attribute_core_bit", 1, "flex", "portable", context =>
        {
            // BIT (active): the core attributes plus the information fields
            // that distinguish non-numeric types (radix 0, unsigned true).
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectActive);
            NumericAttributes(context, stmt, 1, CoreAttributeFields);
            context.ColAttributeNumeric(stmt, 1, Odbc.SQL_DESC_NUM_PREC_RADIX);
            context.ColAttributeNumeric(stmt, 1, Odbc.SQL_DESC_UNSIGNED);
            CharacterAttributes(context, stmt, 1, TypeNameAttributeFields);
        }),
        new("col_attribute_core_double", 1, "flex", "portable", context =>
        {
            // FLOAT (rating): approximate-numeric precision is in bits and
            // the radix is 2, unlike exact numerics.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectRatings);
            NumericAttributes(context, stmt, 1, CoreAttributeFields);
            context.ColAttributeNumeric(stmt, 1, Odbc.SQL_DESC_NUM_PREC_RADIX);
            context.ColAttributeNumeric(stmt, 1, Odbc.SQL_DESC_UNSIGNED);
            CharacterAttributes(context, stmt, 1, TypeNameAttributeFields);
        }),
        new("col_attribute_nullable", 1, "flex", "portable", context =>
        {
            // cast(null as int) as nullable_value: nullability, the alias
            // reported by NAME/LABEL, and UNNAMED for an aliased expression.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectNullableValue);
            context.ColAttributeNumeric(stmt, 1, Odbc.SQL_DESC_NULLABLE);
            context.ColAttributeNumeric(stmt, 1, Odbc.SQL_DESC_CONCISE_TYPE);
            context.ColAttributeNumeric(stmt, 1, Odbc.SQL_DESC_UNNAMED);
            context.ColAttributeCharacter(stmt, 1, Odbc.SQL_DESC_NAME);
            context.ColAttributeCharacter(stmt, 1, Odbc.SQL_DESC_LABEL);
            context.ColAttributeCharacter(stmt, 1, Odbc.SQL_DESC_TYPE_NAME);
        }),
        new("col_attribute_count_after_non_query", 1, "flex", "portable", context =>
        {
            // SQL_DESC_COUNT is the exception to the no-columns rule: a
            // successful non-query reports 0 rather than 07005.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, NonQuerySql);
            context.ColAttributeNumeric(stmt, 1, Odbc.SQL_DESC_COUNT);
        }),
        new("col_attribute_after_non_query", 1, "flex", "portable", context =>
        {
            // Any other field on a statement that returned no result set is
            // the reference's 07005.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, NonQuerySql);
            context.ColAttributeNumeric(
                stmt,
                1,
                Odbc.SQL_DESC_CONCISE_TYPE,
                ["return", "sql_state"]);
        }),
        new("col_attribute_before_execute", 1, "flex", "portable", context =>
        {
            // The reference permits SQLColAttribute only after prepare,
            // execute, or a catalog function; an unexecuted statement is a
            // function-sequence error.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ColAttributeNumeric(
                stmt,
                1,
                Odbc.SQL_DESC_CONCISE_TYPE,
                ["return", "sql_state"]);
        }),
        new("col_attribute_after_close_cursor", 1, "flex", "portable", context =>
        {
            // Closing the cursor returns the statement to its initial state;
            // the follow-up call is a function-sequence error.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectCustomerIds);
            context.CloseCursor(stmt, ["return"]);
            context.ColAttributeNumeric(
                stmt,
                1,
                Odbc.SQL_DESC_CONCISE_TYPE,
                ["return", "sql_state"]);
        }),
        new("col_attribute_after_free_stmt_close", 1, "flex", "portable", context =>
        {
            // SQLFreeStmt(SQL_CLOSE) discards the cursor like SQLCloseCursor.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectCustomerIds);
            context.FreeStmt(stmt, Odbc.SQL_CLOSE);
            context.ColAttributeNumeric(
                stmt,
                1,
                Odbc.SQL_DESC_CONCISE_TYPE,
                ["return", "sql_state"]);
        }),
        new("col_attribute_column_zero", 1, "flex", "portable", context =>
        {
            // ColumnNumber 0 is the bookmark column; SQL_ATTR_USE_BOOKMARKS is
            // SQL_UB_OFF by default, so the reference's 07009 applies.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectCustomers);
            context.ColAttributeNumeric(
                stmt,
                0,
                Odbc.SQL_DESC_CONCISE_TYPE,
                ["return", "sql_state"]);
        }),
        new("col_attribute_column_out_of_range", 1, "flex", "portable", context =>
        {
            // ColumnNumber greater than the result column count is an invalid
            // descriptor index (the reference's 07009).
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectCustomers);
            context.ColAttributeNumeric(
                stmt,
                3,
                Odbc.SQL_DESC_CONCISE_TYPE,
                ["return", "sql_state"]);
        }),
        new("col_attribute_invalid_field", 1, "flex", "portable", context =>
        {
            // 9999 is not a defined or implementation-defined field
            // identifier: the reference's HY091.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectCustomers);
            context.ColAttributeNumeric(stmt, 1, 9999, ["return", "sql_state"]);
        }),
        new("col_attribute_after_disconnect", 1, "flex", "portable", context =>
        {
            // D1: SQLDisconnect invalidates the connection's live statements.
            (_, IntPtr dbc, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectCustomerIds);
            context.Disconnect(dbc);
            context.ColAttributeNumeric(
                stmt,
                1,
                Odbc.SQL_DESC_CONCISE_TYPE,
                ["return", "sql_state"]);
        }),
        new("col_attribute_null_handle", 1, "flex", "dm", context =>
        {
            // The Driver Manager screens a null statement handle.
            context.ColAttributeNumeric(
                IntPtr.Zero,
                1,
                Odbc.SQL_DESC_CONCISE_TYPE,
                ["return"]);
        }),
        new("col_attribute_after_free_stmt_drop", 1, "flex", "dm", context =>
        {
            // SQL_DROP frees the statement; a call on the stale handle is
            // screened by the Driver Manager (use after free).
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectCustomerIds);
            context.FreeStmt(stmt, Odbc.SQL_DROP);
            context.ColAttributeNumeric(
                stmt,
                1,
                Odbc.SQL_DESC_CONCISE_TYPE,
                ["return"]);
        }),
        new("col_attribute_name_truncated", 1, "flex", "portable", context =>
        {
            // "customer_id" is eleven characters; a four-byte buffer keeps
            // three plus the terminator and returns SQL_SUCCESS_WITH_INFO/
            // 01004. The DM thunk leaves StringLengthPtr in wide bytes (22)
            // on the truncation path, while the ANSI reference requires 11;
            // the captured text/length are recorded but not asserted (see the
            // spec's conflict note).
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectCustomers);
            context.ColAttributeCharacter(
                stmt,
                1,
                Odbc.SQL_DESC_NAME,
                bufferLength: 4,
                match: ["return", "sql_state"]);
        }),
        new("col_attribute_null_character_buffer", 1, "flex", "portable", context =>
        {
            // The reference defines a null CharacterAttributePtr: no text is
            // written, but StringLengthPtr still receives the untruncated
            // length. The DM thunk reports wide bytes (22), not the ANSI byte
            // count (11), so the captured result is recorded but not asserted
            // (see the spec's conflict note).
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectCustomers);
            context.ColAttributeCharacter(
                stmt,
                1,
                Odbc.SQL_DESC_NAME,
                nullBuffer: true,
                match: ["return"]);
        }),
        new("col_attribute_count_ignores_column", 1, "flex", "portable", context =>
        {
            // SQL_DESC_COUNT ignores ColumnNumber, so a column past the end
            // still reports the result's column count rather than 07009.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectCustomers);
            context.ColAttributeNumeric(stmt, 99, Odbc.SQL_DESC_COUNT);
        }),
        new("row_count_before_execute", 1, "flex", "portable", context =>
        {
            // The cached row count is valid only after a successful execute;
            // a never-executed statement is a function-sequence error.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.RowCount(stmt, out _, ["return", "sql_state"]);
        }),
        new("row_count_after_close_cursor", 1, "flex", "portable", context =>
        {
            // SQLCloseCursor returns the statement to its initial state, so a
            // subsequent count is a function-sequence error.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectCustomerIds);
            context.CloseCursor(stmt, ["return"]);
            context.RowCount(stmt, out _, ["return", "sql_state"]);
        }),
        new("row_count_after_free_stmt_close", 1, "flex", "portable", context =>
        {
            // SQLFreeStmt(SQL_CLOSE) discards the cursor like SQLCloseCursor.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectCustomerIds);
            context.FreeStmt(stmt, Odbc.SQL_CLOSE);
            context.RowCount(stmt, out _, ["return", "sql_state"]);
        }),
        new("row_count_after_failed_execute", 1, "flex", "portable", context =>
        {
            // A failed execute leaves the statement unexecuted. The SQL carries
            // the mock sidecar's FAIL marker so replay reproduces the failure;
            // only the portable return is asserted, not the server's 42S02.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, InvalidSqlWithReplayMarker, match: ["return"]);
            context.RowCount(stmt, out _, ["return", "sql_state"]);
        }),
        new("row_count_after_non_query", 1, "flex", "portable", context =>
        {
            // set nocount on is a successful non-query. The reference leaves
            // the value driver-defined for a non-DML statement; the capture
            // pins what SQL Server returns.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, NonQuerySql);
            context.RowCount(stmt, out _, ["return", "result"]);
        }),
        new("row_count_empty_result_set", 1, "flex", "portable", context =>
        {
            // A SELECT that returns zero rows is still an executed statement,
            // so the call succeeds rather than returning a sequence error. SQL
            // Server reports 0 here (it can know the result is empty), while a
            // non-empty SELECT and a non-query report -1. The decision is to
            // follow the capture: the host detects an empty initial result page
            // at execute time and returns 0.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, EmptySelectSql);
            context.RowCount(stmt, out _, ["return", "result"]);
        }),
        new("row_count_after_disconnect", 1, "flex", "portable", context =>
        {
            // D1: SQLDisconnect invalidates the connection's live statements.
            (_, IntPtr dbc, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectCustomerIds);
            context.Disconnect(dbc);
            context.RowCount(stmt, out _, ["return", "sql_state"]);
        }),
        new("row_count_null_handle", 1, "flex", "dm", context =>
        {
            // The Driver Manager screens a null statement handle.
            context.RowCount(IntPtr.Zero, out _, ["return"]);
        }),
        new("row_count_after_update", 1, "flex", "portable", context =>
        {
            // A searched UPDATE reports the number of affected rows. The
            // self-assignment updates two rows without changing a value, so the
            // persistent fixture is unchanged.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, UpdateCustomersSelfAssign, match: ["return"]);
            context.RowCount(stmt, out _, ["return", "result"]);
        }),
        new("row_count_after_insert", 1, "flex", "portable", context =>
        {
            // A one-row INSERT reports 1. The connection-scoped #temp table
            // keeps the persistent fixture untouched.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, CreateRowCountTemp, role: "setup");
            context.ExecDirect(stmt, InsertRowCountTempOne, match: ["return"]);
            context.RowCount(stmt, out _, ["return", "result"]);
        }),
        new("row_count_after_delete", 1, "flex", "portable", context =>
        {
            // A searched DELETE reports the number of deleted rows. The two
            // rows live in the connection-scoped #temp table.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, CreateRowCountTemp, role: "setup");
            context.ExecDirect(stmt, InsertRowCountTempTwo, role: "setup");
            context.ExecDirect(stmt, DeleteRowCountTempTwo, match: ["return"]);
            context.RowCount(stmt, out _, ["return", "result"]);
        }),
        new("row_count_after_zero_row_update", 1, "flex", "portable", context =>
        {
            // A searched UPDATE matching no rows is SQL_NO_DATA with no
            // diagnostic; the cached affected-row count is still available.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, CreateRowCountTemp, role: "setup");
            context.ExecDirect(stmt, UpdateRowCountTempNoRows, match: ["return", "sql_state"]);
            context.RowCount(stmt, out _, ["return", "result"]);
        }),
        new("row_count_after_zero_row_delete", 1, "flex", "portable", context =>
        {
            // A searched DELETE matching no rows is SQL_NO_DATA with no
            // diagnostic; the cached affected-row count is still available.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, CreateRowCountTemp, role: "setup");
            context.ExecDirect(stmt, DeleteRowCountTempNoRows, match: ["return", "sql_state"]);
            context.RowCount(stmt, out _, ["return", "result"]);
        }),
        new("row_count_after_execute_update", 1, "flex", "portable", context =>
        {
            // SQLExecute caches the prepared searched UPDATE's affected-row
            // count, which SQLRowCount then reports.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.Prepare(stmt, UpdateCustomersSelfAssign);
            context.Execute(stmt, match: ["return", "sql_state"]);
            context.RowCount(stmt, out _, ["return", "result"]);
        }),
        new("row_count_after_update_nocount", 1, "flex", "portable", context =>
        {
            // SET NOCOUNT ON suppresses the affected-row count, so SQLRowCount
            // reports -1 (not available). NOCOUNT is connection-scoped, and this
            // scenario has its own connection.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, NonQuerySql, role: "setup");
            context.ExecDirect(stmt, UpdateCustomersSelfAssign, match: ["return"]);
            context.RowCount(stmt, out _, ["return", "result"]);
        }),
        new("row_count_after_execute_update_nocount", 1, "flex", "portable", context =>
        {
            // The prepared form of the NOCOUNT probe: SQLExecute of a prepared
            // searched UPDATE with the count suppressed must still cache -1,
            // not the page-less prepared fallback 0.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, NonQuerySql, role: "setup");
            context.Prepare(stmt, UpdateCustomersSelfAssign);
            context.Execute(stmt, match: ["return", "sql_state"]);
            context.RowCount(stmt, out _, ["return", "result"]);
        }),
        new("col_attribute_unnamed_expression", 1, "flex", "portable", context =>
        {
            // "select 1 + 1": an expression with no name or alias reports the
            // reference's SQL_UNNAMED, an empty NAME/LABEL, and the INTEGER
            // type/display/octet fields for column 1.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectUnnamedExpression);
            NumericAttributes(context, stmt, 1, CoreAttributeFields);
            context.ColAttributeNumeric(stmt, 1, Odbc.SQL_DESC_UNSIGNED);
            context.ColAttributeNumeric(stmt, 1, Odbc.SQL_DESC_NUM_PREC_RADIX);
            context.ColAttributeNumeric(stmt, 1, Odbc.SQL_DESC_UNNAMED);
            context.ColAttributeNumeric(stmt, 1, Odbc.SQL_DESC_COUNT);
            context.ColAttributeCharacter(stmt, 1, Odbc.SQL_DESC_NAME);
            context.ColAttributeCharacter(stmt, 1, Odbc.SQL_DESC_LABEL);
            context.ColAttributeCharacter(stmt, 1, Odbc.SQL_DESC_TYPE_NAME);
        }),
        new("col_attribute_negative_buffer_length", 1, "flex", "dm", context =>
        {
            // The reference defines HY090 (DM) when a character field gets a
            // negative BufferLength other than SQL_NTS; the Driver Manager
            // screens it before the driver sees the call.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectCustomers);
            context.ColAttributeCharacter(
                stmt,
                1,
                Odbc.SQL_DESC_NAME,
                bufferLength: -1,
                match: ["return", "sql_state"]);
        }),
        new("col_attribute_null_numeric_output", 1, "flex", "dm", context =>
        {
            // The reference defines no behavior for a null NumericAttributePtr;
            // capture what the Driver Manager does with a numeric field.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectCustomers);
            context.ColAttributeNumeric(
                stmt,
                1,
                Odbc.SQL_DESC_CONCISE_TYPE,
                ["return"],
                nullNumericBuffer: true);
        }),
        new("describe_col_negative_buffer_length", 1, "flex", "dm", context =>
        {
            // The reference defines HY090 (DM) when BufferLength is negative;
            // the Driver Manager screens it before the driver sees the call.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectCustomers);
            context.DescribeCol(
                stmt,
                2,
                out _,
                nameBufferLength: -1,
                match: ["return", "sql_state"]);
        }),
        new("describe_col_null_outputs", 1, "flex", "dm", context =>
        {
            // The reference defines no behavior for a null NameLengthPtr,
            // DataTypePtr, ColumnSizePtr, DecimalDigitsPtr, or NullablePtr.
            // Each is passed as null in turn; the Driver Manager tolerates all
            // five and returns SQL_SUCCESS (probed individually first).
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectCustomers);
            context.DescribeColNullOutput(stmt, 2, DescribeColOutput.NameLength);
            context.DescribeColNullOutput(stmt, 2, DescribeColOutput.DataType);
            context.DescribeColNullOutput(stmt, 2, DescribeColOutput.ColumnSize);
            context.DescribeColNullOutput(stmt, 2, DescribeColOutput.DecimalDigits);
            context.DescribeColNullOutput(stmt, 2, DescribeColOutput.Nullable);
        }),
        new("describe_col_date", 1, "flex", "portable", context =>
        {
            // DATE source family: the source of the SQL_C_TYPE_DATE and
            // SQL_C_TYPE_TIMESTAMP conversions. The ANSI CAST passes through
            // the host normalizer unchanged on the wire.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectDateValue);
            context.DescribeCol(stmt, 1, out _);
        }),
        new("describe_col_time", 1, "flex", "portable", context =>
        {
            // TIME source family: the source of the SQL_C_TYPE_TIME and
            // SQL_C_TYPE_TIMESTAMP conversions. The ANSI CAST passes through
            // the host normalizer unchanged on the wire.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectTimeValue);
            context.DescribeCol(stmt, 1, out _);
        }),
    ];

    private static void NumericAttributes(
        ScenarioContext context,
        IntPtr statement,
        ushort column,
        ushort[] fields)
    {
        foreach (ushort field in fields)
        {
            context.ColAttributeNumeric(statement, column, field);
        }
    }

    private static void CharacterAttributes(
        ScenarioContext context,
        IntPtr statement,
        ushort column,
        ushort[] fields)
    {
        foreach (ushort field in fields)
        {
            context.ColAttributeCharacter(statement, column, field);
        }
    }

    // `set nocount on` returns no result set, exercising the reference's
    // "does not return columns" rule. The mock sidecar fails any exec_direct
    // whose text contains the uppercase FAIL marker, so replay reproduces the
    // failed execute without depending on the server's SQLSTATE.
    private const string NonQuerySql = "set nocount on";
    private const string SelectUnnamedExpression = "select 1 + 1";
    private const string EmptySelectSql =
        "select customer_id from customers where 1 = 0";
    private const string InvalidSqlWithReplayMarker =
        "select * from missing_table /* FAIL */";
    // The searched-DML row-count probes. The UPDATE is a value-preserving
    // self-assignment on the persistent fixture; the INSERT and DELETE use a
    // connection-scoped #temp table so no persistent row is added or removed.
    private const string UpdateCustomersSelfAssign =
        "update customers set name = name where customer_id <= 2";
    private const string CreateRowCountTemp =
        "create table #row_count_temp (id int not null, name varchar(20) null)";
    private const string InsertRowCountTempOne =
        "insert into #row_count_temp (id, name) values (1, 'a')";
    private const string InsertRowCountTempTwo =
        "insert into #row_count_temp (id, name) values (1, 'a'), (2, 'b')";
    private const string DeleteRowCountTempTwo =
        "delete from #row_count_temp where id <= 2";
    private const string UpdateRowCountTempNoRows =
        "update #row_count_temp set name = name where id = 99";
    private const string DeleteRowCountTempNoRows =
        "delete from #row_count_temp where id = 99";
}
