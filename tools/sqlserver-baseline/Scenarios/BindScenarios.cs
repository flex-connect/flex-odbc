namespace SqlServerBaseline;

internal static partial class Scenarios
{
    // SQLBindCol binds an application buffer to a result-set column; the
    // driver writes it on the next SQLFetch. The capture records the C target,
    // BufferLength, and whether a data/indicator pointer was null, then what
    // the fetch wrote into each bound buffer plus its length/indicator value.
    // The catalog appends this domain last so the checked-in order stays
    // insertion-only.
    internal static IReadOnlyList<ScenarioDefinition> Bind { get; } =
    [
        new("bind_col_char_target", 2, "flex", "portable", context =>
        {
            // VARCHAR/WVARCHAR -> ANSI text in an application buffer. The
            // indicator is the length in bytes (including the terminator).
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectNames);
            context.BindCol(stmt, 1, Odbc.SQL_C_CHAR, 64);
            context.Fetch(stmt, match: ["return", "result"]);
        }),
        new("bind_col_wchar_target", 2, "flex", "portable", context =>
        {
            // The same NVARCHAR column -> UTF-16LE text. The indicator's units
            // are recorded but not matched: the SQL-to-C table says
            // characters while the SQL Server driver reports bytes (the
            // SQLGetData fixture's decision is to follow the driver).
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectNames);
            context.BindCol(stmt, 1, Odbc.SQL_C_WCHAR, 64);
            context.Fetch(stmt);
        }),
        new("bind_col_integer_target", 2, "flex", "portable", context =>
        {
            // INTEGER -> SQL_C_SLONG. BufferLength is ignored for a
            // fixed-length target; the capture authors 0.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectCustomerIds);
            context.BindCol(stmt, 1, Odbc.SQL_C_SLONG, 0);
            context.Fetch(stmt, match: ["return", "result"]);
        }),
        new("bind_col_double_target", 2, "flex", "portable", context =>
        {
            // FLOAT (approximate numeric) -> SQL_C_DOUBLE.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectRatings);
            context.BindCol(stmt, 1, Odbc.SQL_C_DOUBLE, 0);
            context.Fetch(stmt, match: ["return", "result"]);
        }),
        new("bind_col_bit_target", 2, "flex", "portable", context =>
        {
            // BIT -> SQL_C_BIT, a one-byte target.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectActive);
            context.BindCol(stmt, 1, Odbc.SQL_C_BIT, 0);
            context.Fetch(stmt, match: ["return", "result"]);
        }),
        new("bind_col_timestamp_target", 2, "flex", "portable", context =>
        {
            // TIMESTAMP -> the 16-byte TIMESTAMP_STRUCT.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectCreatedAt);
            context.BindCol(stmt, 1, Odbc.SQL_C_TYPE_TIMESTAMP, 0);
            context.Fetch(stmt, match: ["return", "result"]);
        }),
        new("bind_col_two_columns", 2, "flex", "portable", context =>
        {
            // Two columns bound with different targets in one fetch; the
            // result records both buffers in column order.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectCustomers);
            context.BindCol(stmt, 1, Odbc.SQL_C_SLONG, 0);
            context.BindCol(stmt, 2, Odbc.SQL_C_CHAR, 64);
            context.Fetch(stmt, match: ["return", "result"]);
        }),
        new("bind_col_null_value", 2, "flex", "portable", context =>
        {
            // A NULL cell sets the bound indicator to SQL_NULL_DATA and does
            // not touch the fixed-length data buffer.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectNullableValue);
            context.BindCol(stmt, 1, Odbc.SQL_C_SLONG, 0);
            context.Fetch(stmt, match: ["return", "result"]);
        }),
        new("bind_col_null_value_no_indicator", 2, "flex", "portable", context =>
        {
            // The reference defines a null StrLen_or_IndPtr: no length is
            // returned, and fetching NULL data is an error. The bind itself
            // succeeds; the SQLFetch state is captured.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectNullableValue);
            context.BindCol(stmt, 1, Odbc.SQL_C_SLONG, 0, nullIndicator: true);
            context.Fetch(stmt, match: ["return", "sql_state"]);
        }),
        new("bind_col_char_truncation", 2, "flex", "portable", context =>
        {
            // "Alice" in a three-byte buffer: the driver keeps two characters
            // plus the terminator and returns 01004. The truncated buffer and
            // the indicator are recorded; only return/SQLSTATE are matched
            // (SQL Server reports source-byte lengths, the reference the
            // converted length).
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectNames);
            context.BindCol(stmt, 1, Odbc.SQL_C_CHAR, 3);
            context.Fetch(stmt, match: ["return", "sql_state"]);
        }),
        new("bind_col_unbind_null_target", 2, "flex", "portable", context =>
        {
            // SQLBindCol with a null TargetValuePtr unbinds the column. The
            // reference says unbinding an already-unbound column still
            // returns SQL_SUCCESS; the follow-up fetch writes no data.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectNames);
            context.BindCol(stmt, 1, Odbc.SQL_C_CHAR, 64);
            context.BindCol(stmt, 1, Odbc.SQL_C_CHAR, 64, nullTarget: true);
            context.BindCol(stmt, 1, Odbc.SQL_C_CHAR, 64, nullTarget: true);
            context.Fetch(stmt);
        }),
        new("bind_col_unbind_free_stmt", 2, "flex", "portable", context =>
        {
            // The first fetch fills the bound buffer; SQLFreeStmt(SQL_UNBIND)
            // drops every binding, so the second fetch returns no data.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectNames);
            context.BindCol(stmt, 1, Odbc.SQL_C_CHAR, 64);
            context.Fetch(stmt, match: ["return", "result"]);
            context.FreeStmt(stmt, Odbc.SQL_UNBIND);
            context.Fetch(stmt);
        }),
        new("bind_col_rebind", 2, "flex", "portable", context =>
        {
            // Rebinding a column takes effect on the next fetch, not the row
            // already fetched: the first buffer keeps row 1, the new buffer
            // receives row 2.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectNames);
            context.BindCol(stmt, 1, Odbc.SQL_C_CHAR, 64);
            context.Fetch(stmt, match: ["return", "result"]);
            context.BindCol(stmt, 1, Odbc.SQL_C_CHAR, 64);
            context.Fetch(stmt, match: ["return", "result"]);
        }),
        new("bind_col_across_close_cursor", 2, "flex", "portable", context =>
        {
            // SQLCloseCursor discards the result but not the ARD binding: a
            // new execute and fetch fill the same buffer again.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectNames);
            context.BindCol(stmt, 1, Odbc.SQL_C_CHAR, 64);
            context.Fetch(stmt, match: ["return", "result"]);
            context.CloseCursor(stmt);
            context.ExecDirect(stmt, SelectNames);
            context.Fetch(stmt, match: ["return", "result"]);
        }),
        new("bind_col_across_free_stmt_close", 2, "flex", "portable", context =>
        {
            // SQLFreeStmt(SQL_CLOSE) likewise discards the cursor without
            // unbinding.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectNames);
            context.BindCol(stmt, 1, Odbc.SQL_C_CHAR, 64);
            context.Fetch(stmt, match: ["return", "result"]);
            context.FreeStmt(stmt, Odbc.SQL_CLOSE);
            context.ExecDirect(stmt, SelectNames);
            context.Fetch(stmt, match: ["return", "result"]);
        }),
        new("bind_col_get_data_after_fetch", 2, "flex", "dm", context =>
        {
            // SQLGetData on a column that is also bound: the reference marks
            // the bound-column 07009 (DM) unless the driver advertises
            // SQL_GD_BOUND. SQL Server does not, so the Driver Manager screens
            // the call before the driver and the capture is reference-only.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectCustomerIds);
            context.BindCol(stmt, 1, Odbc.SQL_C_SLONG, 0);
            context.Fetch(stmt);
            context.GetData(stmt, 1, Odbc.SQL_C_CHAR, 64, ["return", "sql_state"]);
        }),
        new("bind_col_column_zero", 2, "flex", "dm", context =>
        {
            // Column 0 is the bookmark column; with SQL_ATTR_USE_BOOKMARKS
            // off and a non-bookmark target type the reference's 07006 (DM)
            // applies.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectCustomers);
            context.BindCol(stmt, 0, Odbc.SQL_C_CHAR, 64, match: ["return", "sql_state"]);
        }),
        new("bind_col_column_out_of_range", 2, "flex", "dm", context =>
        {
            // A ColumnNumber past the result's column count. The reference
            // documents 07009, but SQL Server is a server deviation: it
            // accepts the bind and extends SQL_DESC_COUNT. The host follows
            // the reference, so this capture is reference-only (flex/dm).
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectCustomers);
            context.BindCol(stmt, 3, Odbc.SQL_C_CHAR, 64, match: ["return", "sql_state"]);
        }),
        new("bind_col_unknown_c_type", 2, "flex", "dm", context =>
        {
            // 9999 is not a defined C type: the reference's HY003, marked DM.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectCustomerIds);
            context.BindCol(stmt, 1, 9999, 64, match: ["return", "sql_state"]);
        }),
        new("bind_col_deferred_c_types", 2, "flex", "portable", context =>
        {
            // C targets the host will defer (SQL_C_DEFAULT, BINARY, NUMERIC,
            // GUID, and an interval type). The bind itself is reference-
            // defined; the capture pins what SQL Server returns before any
            // conversion slice lands.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectCustomerIds);
            context.BindCol(stmt, 1, Odbc.SQL_C_DEFAULT, 64, match: ["return", "sql_state"]);
            context.BindCol(stmt, 1, Odbc.SQL_C_BINARY, 64, match: ["return", "sql_state"]);
            context.BindCol(stmt, 1, Odbc.SQL_C_NUMERIC, 64, match: ["return", "sql_state"]);
            context.BindCol(stmt, 1, Odbc.SQL_C_GUID, 64, match: ["return", "sql_state"]);
            context.BindCol(stmt, 1, Odbc.SQL_C_INTERVAL_YEAR, 64, match: ["return", "sql_state"]);
        }),
        new("bind_col_negative_buffer_length", 2, "flex", "dm", context =>
        {
            // The reference's HY090 for a negative BufferLength, marked DM.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectCustomerIds);
            context.BindCol(stmt, 1, Odbc.SQL_C_CHAR, -1, match: ["return", "sql_state"]);
        }),
        new("bind_col_stale_handle", 2, "flex", "dm", context =>
        {
            // The Driver Manager rejects a freed statement handle before the
            // driver sees the call.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.FreeHandle(Odbc.SQL_HANDLE_STMT, stmt);
            context.BindCol(stmt, 1, Odbc.SQL_C_CHAR, 64, match: ["return"]);
        }),
        new("bind_col_after_disconnect", 2, "flex", "portable", context =>
        {
            // ADR 0045 D1: SQLDisconnect invalidates the connection's live statements.
            (_, IntPtr dbc, IntPtr stmt) = SetupWithStatement(context);
            context.Disconnect(dbc);
            context.BindCol(stmt, 1, Odbc.SQL_C_CHAR, 64, match: ["return", "sql_state"]);
        }),
        new("bind_col_null_handle", 2, "flex", "dm", context =>
        {
            // The Driver Manager screens a null statement handle.
            context.BindCol(IntPtr.Zero, 1, Odbc.SQL_C_CHAR, 64, match: ["return"]);
        }),
        // Remaining SQL-to-C targets on the shared bound-fetch conversion
        // (Phase 2). These bind successfully today; the fetch conversion lands
        // with the SQLGetData matrix, so they are pending until then.
        new("bind_col_default_target", 2, "flex", "portable", context =>
        {
            // SQL_C_DEFAULT resolves from the source column; INTEGER -> SLONG.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectCustomerIds);
            context.BindCol(stmt, 1, Odbc.SQL_C_DEFAULT, 64);
            context.Fetch(stmt, match: ["return", "result"]);
        }),
        new("bind_col_default_wvarchar_deviation", 2, "flex", "portable", context =>
        {
            // The reference's default for SQL_WVARCHAR is SQL_C_WCHAR;
            // SQLSRV32 binds ANSI text (docs/tracking/items/).
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectNames);
            context.BindCol(stmt, 1, Odbc.SQL_C_DEFAULT, 64);
            context.Fetch(stmt, match: ["return", "result"]);
        }),
        new("bind_col_numeric_target", 2, "flex", "portable", context =>
        {
            // DECIMAL -> SQL_C_NUMERIC with the default scale 0.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectCreditLimits);
            context.BindCol(stmt, 1, Odbc.SQL_C_NUMERIC, 0);
            context.Fetch(stmt, match: ["return", "result"]);
        }),
        new("bind_col_interval_targets", 2, "flex", "portable", context =>
        {
            // Every interval C target bound to its matching interval literal
            // column; one fetch writes all thirteen SQL_INTERVAL_STRUCTs.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectIntervalAll);
            context.BindCol(stmt, 1, Odbc.SQL_C_INTERVAL_YEAR, 0);
            context.BindCol(stmt, 2, Odbc.SQL_C_INTERVAL_MONTH, 0);
            context.BindCol(stmt, 3, Odbc.SQL_C_INTERVAL_DAY, 0);
            context.BindCol(stmt, 4, Odbc.SQL_C_INTERVAL_HOUR, 0);
            context.BindCol(stmt, 5, Odbc.SQL_C_INTERVAL_MINUTE, 0);
            context.BindCol(stmt, 6, Odbc.SQL_C_INTERVAL_SECOND, 0);
            context.BindCol(stmt, 7, Odbc.SQL_C_INTERVAL_YEAR_TO_MONTH, 0);
            context.BindCol(stmt, 8, Odbc.SQL_C_INTERVAL_DAY_TO_HOUR, 0);
            context.BindCol(stmt, 9, Odbc.SQL_C_INTERVAL_DAY_TO_MINUTE, 0);
            context.BindCol(stmt, 10, Odbc.SQL_C_INTERVAL_DAY_TO_SECOND, 0);
            context.BindCol(stmt, 11, Odbc.SQL_C_INTERVAL_HOUR_TO_MINUTE, 0);
            context.BindCol(stmt, 12, Odbc.SQL_C_INTERVAL_HOUR_TO_SECOND, 0);
            context.BindCol(stmt, 13, Odbc.SQL_C_INTERVAL_MINUTE_TO_SECOND, 0);
            context.Fetch(stmt, match: ["return", "result"]);
        }),
        new("bind_col_char_to_numeric", 2, "flex", "portable", context =>
        {
            // Character '1234.56' -> SQL_C_DOUBLE.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectNumericText);
            context.BindCol(stmt, 1, Odbc.SQL_C_DOUBLE, 0);
            context.Fetch(stmt, match: ["return", "result"]);
        }),
        new("bind_col_char_to_temporal", 2, "flex", "portable", context =>
        {
            // Character '2023-01-15' -> the 6-byte DATE_STRUCT.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectDateText);
            context.BindCol(stmt, 1, Odbc.SQL_C_TYPE_DATE, 0);
            context.Fetch(stmt, match: ["return", "result"]);
        }),
        new("bind_col_decimal_to_char", 2, "flex", "portable", context =>
        {
            // DECIMAL -> ANSI text with its exact scale. The conversion is
            // already shared, so this scenario replays green.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectCreditLimits);
            context.BindCol(stmt, 1, Odbc.SQL_C_CHAR, 64);
            context.Fetch(stmt, match: ["return", "result"]);
        }),
        new("bind_col_null_new_targets", 2, "flex", "portable", context =>
        {
            // A NULL cell sets SQL_NULL_DATA for the new targets before any
            // conversion; the fixed buffer stays untouched.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectNullableValue);
            context.BindCol(stmt, 1, Odbc.SQL_C_BINARY, 8);
            context.Fetch(stmt, match: ["return", "result"]);
            context.CloseCursor(stmt);
            context.ExecDirect(stmt, SelectNullableValue);
            context.BindCol(stmt, 1, Odbc.SQL_C_NUMERIC, 0);
            context.Fetch(stmt, match: ["return", "result"]);
        }),
        // SQLBindParameter (Phase 3). The capture pins the driver/DM answer to
        // the argument rules; a success bind sends nothing, so the shape is the
        // call's return and state. The reference marks 07009, HY090, HY105, and
        // the both-null HY009 as (DM); those captures are reference-only.
        new("bind_parameter_input_integer", 3, "flex", "portable", context =>
        {
            // The ordinary input bind: SQL_C_SLONG to SQL_INTEGER.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.BindParameter(stmt, 1, Odbc.SQL_C_SLONG, Odbc.SQL_INTEGER, 10, 0);
        }),
        new("bind_parameter_input_character", 3, "flex", "portable", context =>
        {
            // Character input: SQL_C_CHAR to SQL_VARCHAR with its column size.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.BindParameter(stmt, 1, Odbc.SQL_C_CHAR, Odbc.SQL_VARCHAR, 20, 0);
        }),
        new("bind_parameter_rebind_same_number", 3, "flex", "portable", context =>
        {
            // A later bind replaces the earlier binding for the same number and
            // succeeds without any reset.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.BindParameter(stmt, 1, Odbc.SQL_C_SLONG, Odbc.SQL_INTEGER, 10, 0);
            context.BindParameter(stmt, 1, Odbc.SQL_C_CHAR, Odbc.SQL_VARCHAR, 20, 0);
        }),
        new("bind_parameter_parameter_number_grows_count", 3, "flex", "portable", context =>
        {
            // The reference grows the APD SQL_DESC_COUNT to ParameterNumber;
            // there is no upper bound below SQLUSMALLINT.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.BindParameter(stmt, 3, Odbc.SQL_C_SLONG, Odbc.SQL_INTEGER, 10, 0);
            context.BindParameter(stmt, 1, Odbc.SQL_C_SLONG, Odbc.SQL_INTEGER, 10, 0);
        }),
        new("bind_parameter_parameter_number_zero", 3, "flex", "dm", context =>
        {
            // ParameterNumber below 1: the reference's 07009 (DM).
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.BindParameter(
                stmt, 0, Odbc.SQL_C_SLONG, Odbc.SQL_INTEGER, 10, 0,
                ["return", "sql_state"]);
        }),
        new("bind_parameter_output_kind", 3, "flex", "portable", context =>
        {
            // SQL_PARAM_OUTPUT is defined; SQL Server supports it and binds,
            // while this driver reports HYC00 at bind (the reference's
            // optional-feature rule). The captured success is the deviation.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.BindParameter(
                stmt, 1, Odbc.SQL_C_SLONG, Odbc.SQL_INTEGER, 10, 0,
                inputOutputType: Odbc.SQL_PARAM_OUTPUT);
        }),
        new("bind_parameter_input_output_kind", 3, "flex", "portable", context =>
        {
            // SQL_PARAM_INPUT_OUTPUT: the same defined-but-unimplemented kind.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.BindParameter(
                stmt, 1, Odbc.SQL_C_SLONG, Odbc.SQL_INTEGER, 10, 0,
                inputOutputType: Odbc.SQL_PARAM_INPUT_OUTPUT);
        }),
        new("bind_parameter_streamed_output_kinds", 3, "flex", "portable", context =>
        {
            // The ODBC 3.8 streamed kinds, bound as data-at-execution input
            // with an application token. SQL Server accepts them; this driver
            // reports HYC00.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.BindParameter(
                stmt, 1, Odbc.SQL_C_CHAR, Odbc.SQL_VARCHAR, 20, 0,
                ["return", "sql_state"],
                inputOutputType: Odbc.SQL_PARAM_INPUT_OUTPUT_STREAM,
                indicatorValue: Odbc.SQL_DATA_AT_EXEC);
            context.BindParameter(
                stmt, 2, Odbc.SQL_C_CHAR, Odbc.SQL_VARCHAR, 20, 0,
                ["return", "sql_state"],
                inputOutputType: Odbc.SQL_PARAM_OUTPUT_STREAM,
                indicatorValue: Odbc.SQL_DATA_AT_EXEC);
        }),
        new("bind_parameter_invalid_kind", 3, "flex", "dm", context =>
        {
            // An InputOutputType outside the defined kinds: the reference's
            // HY105 (DM).
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.BindParameter(
                stmt, 1, Odbc.SQL_C_SLONG, Odbc.SQL_INTEGER, 10, 0,
                ["return", "sql_state"],
                inputOutputType: 99);
        }),
        new("bind_parameter_unknown_value_type", 3, "flex", "dm", context =>
        {
            // 9999 is not a C data type: the reference's HY003. The legacy DM
            // screens it even though the reference assigns HY003 to the driver.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.BindParameter(
                stmt, 1, 9999, Odbc.SQL_INTEGER, 10, 0,
                ["return", "sql_state"]);
        }),
        new("bind_parameter_deferred_c_types", 3, "flex", "portable", context =>
        {
            // Known C targets whose execution conversion this driver defers
            // still bind successfully at the reference level.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.BindParameter(stmt, 1, Odbc.SQL_C_DEFAULT, Odbc.SQL_VARCHAR, 20, 0);
            context.BindParameter(stmt, 2, Odbc.SQL_C_BINARY, Odbc.SQL_VARBINARY, 16, 0);
            context.BindParameter(stmt, 3, Odbc.SQL_C_NUMERIC, Odbc.SQL_NUMERIC, 10, 2);
        }),
        new("bind_parameter_unknown_sql_type", 3, "flex", "portable", context =>
        {
            // 9999 is not an ODBC SQL data type: the reference's HY004.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.BindParameter(
                stmt, 1, Odbc.SQL_C_CHAR, 9999, 20, 0,
                ["return", "sql_state"]);
        }),
        new("bind_parameter_negative_buffer_length", 3, "flex", "dm", context =>
        {
            // The reference's HY090 for BufferLength below 0, marked (DM).
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.BindParameter(
                stmt, 1, Odbc.SQL_C_CHAR, Odbc.SQL_VARCHAR, 20, 0,
                ["return", "sql_state"],
                bufferLength: -1);
        }),
        new("bind_parameter_null_indicator", 3, "flex", "portable", context =>
        {
            // The reference assumes non-NULL input and NTS character data for
            // a null StrLen_or_IndPtr; this driver rejects it with HY009 (the
            // documented deviation).
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.BindParameter(
                stmt, 1, Odbc.SQL_C_CHAR, Odbc.SQL_VARCHAR, 20, 0,
                ["return", "sql_state"],
                nullIndicator: true);
        }),
        new("bind_parameter_null_value_and_indicator", 3, "flex", "dm", context =>
        {
            // Both pointers null with an input kind: the reference's HY009 (DM).
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.BindParameter(
                stmt, 1, Odbc.SQL_C_CHAR, Odbc.SQL_VARCHAR, 20, 0,
                ["return", "sql_state"],
                nullValue: true,
                nullIndicator: true);
        }),
        new("bind_parameter_null_value_ordinary_indicator", 3, "flex", "portable", context =>
        {
            // A null value pointer with an ordinary length: not a NULL
            // parameter, so the reference's NULL rules do not apply; the
            // driver-defined answer is captured (this driver is HY009).
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.BindParameter(
                stmt, 1, Odbc.SQL_C_CHAR, Odbc.SQL_VARCHAR, 20, 0,
                ["return", "sql_state"],
                nullValue: true,
                indicatorValue: 9);
        }),
        new("bind_parameter_null_value_null_data", 3, "flex", "portable", context =>
        {
            // A null value pointer with SQL_NULL_DATA binds a NULL parameter;
            // it is not an unbind.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.BindParameter(
                stmt, 1, Odbc.SQL_C_CHAR, Odbc.SQL_VARCHAR, 20, 0,
                nullValue: true,
                indicatorValue: Odbc.SQL_NULL_DATA);
        }),
        new("bind_parameter_null_value_data_at_exec", 3, "flex", "portable", context =>
        {
            // A null value pointer with SQL_DATA_AT_EXEC binds a
            // data-at-execution parameter, which is valid at bind.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.BindParameter(
                stmt, 1, Odbc.SQL_C_CHAR, Odbc.SQL_VARCHAR, 20, 0,
                nullValue: true,
                indicatorValue: Odbc.SQL_DATA_AT_EXEC);
        }),
        new("bind_parameter_negative_decimal_digits_ignored", 3, "flex", "portable", context =>
        {
            // DecimalDigits is ignored for SQL_INTEGER, so a negative value is
            // not outside any supported range; the reference does not make it
            // HY104 for a type whose DecimalDigits is ignored.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.BindParameter(
                stmt, 1, Odbc.SQL_C_SLONG, Odbc.SQL_INTEGER, 10, -1,
                ["return", "sql_state"]);
        }),
        new("bind_parameter_negative_decimal_digits_numeric", 3, "flex", "portable", context =>
        {
            // For SQL_DECIMAL the SQL_DESC_SCALE is set from DecimalDigits; a
            // negative scale is outside the data source's range (HY104).
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.BindParameter(
                stmt, 1, Odbc.SQL_C_SLONG, Odbc.SQL_DECIMAL, 10, -1,
                ["return", "sql_state"]);
        }),
        new("bind_parameter_column_size_ignored_for_integer", 3, "flex", "portable", context =>
        {
            // ColumnSize is ignored for SQL_INTEGER, so an unrepresentable
            // value is not out of range for the column's type; the reference
            // does not make it HY104 for a type whose ColumnSize is ignored.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.BindParameter(
                stmt, 1, Odbc.SQL_C_SLONG, Odbc.SQL_INTEGER, nuint.MaxValue, 0,
                ["return", "sql_state"]);
        }),
        new("bind_parameter_column_size_out_of_range_character", 3, "flex", "portable", context =>
        {
            // For SQL_VARCHAR the SQL_DESC_LENGTH is set from ColumnSize; a
            // value above SQLLEN's range cannot be represented (HY104).
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.BindParameter(
                stmt, 1, Odbc.SQL_C_CHAR, Odbc.SQL_VARCHAR, nuint.MaxValue, 0,
                ["return", "sql_state"]);
        }),
        // SQLBindParameter + SQLExecute with real bound values (Phase 3
        // execution capture). Each scenario prepares a statement, binds a
        // typed C value, executes, and reads the row the bound value selects
        // (or the output write-back). The date/time SQL parameter targets are
        // the SQLSRV32 exception: the capture stops at the failed bind. The
        // prepare/bind/execute steps are host-local (they send nothing) and
        // the execute-time conversion is what the capture pins.
        new("bind_parameter_execute_character_integer", 3, "flex", "portable", context =>
        {
            // SQL_C_CHAR "3" bound as SQL_INTEGER converts to the numeric
            // literal 3 and selects Carol.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.Prepare(stmt, ExecuteLookup);
            context.BindParameter(
                stmt, 1, Odbc.SQL_C_CHAR, Odbc.SQL_INTEGER, 10, 0,
                textValue: "3");
            context.Execute(stmt, match: ["return"]);
            context.Fetch(stmt, match: ["return"]);
            context.GetData(stmt, 1, Odbc.SQL_C_CHAR, 64, ["return", "result"]);
        }),
        new("bind_parameter_execute_character_varchar", 3, "flex", "portable", context =>
        {
            // SQL_C_CHAR "Alice" bound as SQL_VARCHAR selects the row by name.
            // The value stays a character literal; the mock does not model a
            // character-equality parameter predicate (PENDING_REPLAY).
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.Prepare(stmt, ExecuteNameLookup);
            context.BindParameter(
                stmt, 1, Odbc.SQL_C_CHAR, Odbc.SQL_VARCHAR, 5, 0,
                textValue: "Alice");
            context.Execute(stmt, match: ["return"]);
            context.Fetch(stmt, match: ["return"]);
            context.GetData(stmt, 1, Odbc.SQL_C_CHAR, 64, ["return", "result"]);
        }),
        new("bind_parameter_execute_integer", 3, "flex", "portable", context =>
        {
            // The ordinary integer input: SQL_C_SLONG 3 to SQL_INTEGER
            // selects Carol.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.Prepare(stmt, ExecuteLookup);
            context.BindParameter(
                stmt, 1, Odbc.SQL_C_SLONG, Odbc.SQL_INTEGER, 10, 0,
                typedIntegerValue: 3);
            context.Execute(stmt, match: ["return"]);
            context.Fetch(stmt, match: ["return"]);
            context.GetData(stmt, 1, Odbc.SQL_C_CHAR, 64, ["return", "result"]);
        }),
        new("bind_parameter_execute_double", 3, "flex", "portable", context =>
        {
            // Approximate to approximate: SQL_C_DOUBLE 3.0 to SQL_DOUBLE.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.Prepare(stmt, ExecuteLookup);
            context.BindParameter(
                stmt, 1, Odbc.SQL_C_DOUBLE, Odbc.SQL_DOUBLE, 15, 0,
                doubleValue: 3.0);
            context.Execute(stmt, match: ["return"]);
            context.Fetch(stmt, match: ["return"]);
            context.GetData(stmt, 1, Odbc.SQL_C_CHAR, 64, ["return", "result"]);
        }),
        new("bind_parameter_execute_double_to_decimal", 3, "flex", "portable", context =>
        {
            // Approximate to exact numeric truncates fractional digits:
            // SQL_C_DOUBLE 3.4 to SQL_DECIMAL(10,0) becomes 3 and selects Carol.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.Prepare(stmt, ExecuteLookup);
            context.BindParameter(
                stmt, 1, Odbc.SQL_C_DOUBLE, Odbc.SQL_DECIMAL, 10, 0,
                doubleValue: 3.4);
            context.Execute(stmt, match: ["return"]);
            context.Fetch(stmt, match: ["return"]);
            context.GetData(stmt, 1, Odbc.SQL_C_CHAR, 64, ["return", "result"]);
        }),
        new("bind_parameter_execute_float", 3, "flex", "portable", context =>
        {
            // SQL_C_FLOAT 3.0 to SQL_REAL, an approximate target.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.Prepare(stmt, ExecuteLookup);
            context.BindParameter(
                stmt, 1, Odbc.SQL_C_FLOAT, Odbc.SQL_REAL, 7, 0,
                floatValue: 3.0f);
            context.Execute(stmt, match: ["return"]);
            context.Fetch(stmt, match: ["return"]);
            context.GetData(stmt, 1, Odbc.SQL_C_CHAR, 64, ["return", "result"]);
        }),
        new("bind_parameter_execute_timestamp", 3, "flex", "portable", context =>
        {
            // SQL_C_TYPE_TIMESTAMP 2023-01-15 10:30:00 to SQL_TYPE_TIMESTAMP:
            // the equal created_at value selects Alice.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.Prepare(stmt, ExecuteTimestampLookup);
            context.BindParameter(
                stmt, 1, Odbc.SQL_C_TYPE_TIMESTAMP, Odbc.SQL_TYPE_TIMESTAMP, 23, 0,
                timestampValue: (2023, 1, 15, 10, 30, 0, 0u));
            context.Execute(stmt, match: ["return"]);
            context.Fetch(stmt, match: ["return"]);
            context.GetData(stmt, 1, Odbc.SQL_C_CHAR, 64, ["return", "result"]);
        }),
        new("bind_parameter_execute_date", 3, "flex", "portable", context =>
        {
            // SQL_C_TYPE_DATE 2023-01-15 to the ODBC 3.x SQL_TYPE_DATE target.
            // SQLSRV32 rejects the date/time SQL parameter targets with HYC00
            // (driver limitation, docs/tracking/items/), so the capture stops at
            // the failed bind: there is no value to execute.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.Prepare(stmt, ExecuteDateLookup);
            context.BindParameter(
                stmt, 1, Odbc.SQL_C_TYPE_DATE, Odbc.SQL_TYPE_DATE, 10, 0,
                dateValue: (2023, 1, 15));
        }),
        new("bind_parameter_execute_time", 3, "flex", "portable", context =>
        {
            // SQL_C_TYPE_TIME 10:30:00 to the ODBC 3.x SQL_TYPE_TIME target.
            // SQLSRV32 rejects it with HYC00 like SQL_TYPE_DATE
            // (docs/tracking/items/), so the capture stops at the failed bind.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.Prepare(stmt, ExecuteTimeLookup);
            context.BindParameter(
                stmt, 1, Odbc.SQL_C_TYPE_TIME, Odbc.SQL_TYPE_TIME, 8, 0,
                timeValue: (10, 30, 0));
        }),
        new("bind_parameter_execute_date_to_timestamp", 3, "flex", "portable", context =>
        {
            // The date structure to the SQL_TYPE_TIMESTAMP target is the
            // temporal input pair SQLSRV32 does support: 2023-01-15 at
            // midnight selects Alice's date-cast row.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.Prepare(stmt, ExecuteDateLookup);
            context.BindParameter(
                stmt, 1, Odbc.SQL_C_TYPE_DATE, Odbc.SQL_TYPE_TIMESTAMP, 19, 0,
                dateValue: (2023, 1, 15));
            context.Execute(stmt, match: ["return"]);
            context.Fetch(stmt, match: ["return"]);
            context.GetData(stmt, 1, Odbc.SQL_C_CHAR, 64, ["return", "result"]);
        }),
        new("bind_parameter_execute_null", 3, "flex", "portable", context =>
        {
            // A NULL binding (SQL_C_SLONG with a null value pointer and
            // SQL_NULL_DATA) executes without error; `customer_id = NULL`
            // matches no row, so the fetch is SQL_NO_DATA.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.Prepare(stmt, ExecuteLookup);
            context.BindParameter(
                stmt, 1, Odbc.SQL_C_SLONG, Odbc.SQL_INTEGER, 10, 0,
                nullValue: true,
                indicatorValue: Odbc.SQL_NULL_DATA);
            context.Execute(stmt, match: ["return"]);
            context.Fetch(stmt, match: ["return"]);
        }),
        new("bind_parameter_execute_input_output_value", 3, "flex", "portable", context =>
        {
            // SQL_PARAM_INPUT_OUTPUT against a real procedure OUTPUT
            // parameter: the input 3 is supplied and the procedure's 4 comes
            // back through the same buffer.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, CreateEchoProcedure, role: "setup");
            context.Prepare(stmt, ExecuteEchoProcedure);
            context.BindParameter(
                stmt, 1, Odbc.SQL_C_SLONG, Odbc.SQL_INTEGER, 10, 0,
                typedIntegerValue: 3);
            context.BindParameter(
                stmt, 2, Odbc.SQL_C_SLONG, Odbc.SQL_INTEGER, 10, 0,
                typedIntegerValue: 0,
                inputOutputType: Odbc.SQL_PARAM_INPUT_OUTPUT);
            context.Execute(stmt, match: ["return", "result"], readOutputs: [2]);
            context.ExecDirect(stmt, DropEchoProcedure, role: "setup");
        }),
        new("bind_parameter_execute_output_value", 3, "flex", "portable", context =>
        {
            // SQL_PARAM_OUTPUT with a real value: the procedure writes 4 into
            // the bound output buffer.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, CreateEchoProcedure, role: "setup");
            context.Prepare(stmt, ExecuteEchoProcedure);
            context.BindParameter(
                stmt, 1, Odbc.SQL_C_SLONG, Odbc.SQL_INTEGER, 10, 0,
                typedIntegerValue: 3);
            context.BindParameter(
                stmt, 2, Odbc.SQL_C_SLONG, Odbc.SQL_INTEGER, 10, 0,
                typedIntegerValue: 0,
                inputOutputType: Odbc.SQL_PARAM_OUTPUT);
            context.Execute(stmt, match: ["return", "result"], readOutputs: [2]);
            context.ExecDirect(stmt, DropEchoProcedure, role: "setup");
        }),
        // SQL_C_DEFAULT resolves to the bound SQL type's default C type before
        // classification (Phase 3 converter pass, D8), and the output write-back
        // gate defers to the SQL-to-C matrix.
        new("bind_parameter_execute_default_integer", 3, "flex", "portable", context =>
        {
            // SQL_C_DEFAULT bound to SQL_INTEGER resolves to SQL_C_SLONG; 3
            // selects Carol.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.Prepare(stmt, ExecuteLookup);
            context.BindParameter(
                stmt, 1, Odbc.SQL_C_DEFAULT, Odbc.SQL_INTEGER, 10, 0,
                typedIntegerValue: 3);
            context.Execute(stmt, match: ["return"]);
            context.Fetch(stmt, match: ["return"]);
            context.GetData(stmt, 1, Odbc.SQL_C_CHAR, 64, ["return", "result"]);
        }),
        new("bind_parameter_execute_default_varchar", 3, "flex", "portable", context =>
        {
            // SQL_C_DEFAULT bound to SQL_VARCHAR resolves to SQL_C_CHAR;
            // "Alice" selects Alice.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.Prepare(stmt, ExecuteNameLookup);
            context.BindParameter(
                stmt, 1, Odbc.SQL_C_DEFAULT, Odbc.SQL_VARCHAR, 5, 0,
                textValue: "Alice");
            context.Execute(stmt, match: ["return"]);
            context.Fetch(stmt, match: ["return"]);
            context.GetData(stmt, 1, Odbc.SQL_C_CHAR, 64, ["return", "result"]);
        }),
        new("bind_parameter_execute_default_decimal", 3, "flex", "portable", context =>
        {
            // SQL_C_DEFAULT bound to SQL_DECIMAL resolves to SQL_C_CHAR; "3"
            // at scale 0 selects Carol.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.Prepare(stmt, ExecuteLookup);
            context.BindParameter(
                stmt, 1, Odbc.SQL_C_DEFAULT, Odbc.SQL_DECIMAL, 10, 0,
                textValue: "3");
            context.Execute(stmt, match: ["return"]);
            context.Fetch(stmt, match: ["return"]);
            context.GetData(stmt, 1, Odbc.SQL_C_CHAR, 64, ["return", "result"]);
        }),
        new("bind_parameter_execute_default_double", 3, "flex", "portable", context =>
        {
            // SQL_C_DEFAULT bound to SQL_DOUBLE resolves to SQL_C_DOUBLE.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.Prepare(stmt, ExecuteLookup);
            context.BindParameter(
                stmt, 1, Odbc.SQL_C_DEFAULT, Odbc.SQL_DOUBLE, 15, 0,
                doubleValue: 3.0);
            context.Execute(stmt, match: ["return"]);
            context.Fetch(stmt, match: ["return"]);
            context.GetData(stmt, 1, Odbc.SQL_C_CHAR, 64, ["return", "result"]);
        }),
        new("bind_parameter_execute_default_float", 3, "flex", "portable", context =>
        {
            // SQL_C_DEFAULT bound to SQL_REAL resolves to SQL_C_FLOAT.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.Prepare(stmt, ExecuteLookup);
            context.BindParameter(
                stmt, 1, Odbc.SQL_C_DEFAULT, Odbc.SQL_REAL, 7, 0,
                floatValue: 3.0f);
            context.Execute(stmt, match: ["return"]);
            context.Fetch(stmt, match: ["return"]);
            context.GetData(stmt, 1, Odbc.SQL_C_CHAR, 64, ["return", "result"]);
        }),
        new("bind_parameter_execute_default_timestamp", 3, "flex", "portable", context =>
        {
            // SQL_C_DEFAULT bound to SQL_TYPE_TIMESTAMP resolves to
            // SQL_C_TYPE_TIMESTAMP; the equal created_at selects Alice.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.Prepare(stmt, ExecuteTimestampLookup);
            context.BindParameter(
                stmt, 1, Odbc.SQL_C_DEFAULT, Odbc.SQL_TYPE_TIMESTAMP, 23, 0,
                timestampValue: (2023, 1, 15, 10, 30, 0, 0u));
            context.Execute(stmt, match: ["return"]);
            context.Fetch(stmt, match: ["return"]);
            context.GetData(stmt, 1, Odbc.SQL_C_CHAR, 64, ["return", "result"]);
        }),
        new("bind_parameter_execute_default_input_output", 3, "flex", "portable", context =>
        {
            // SQL_C_DEFAULT on an SQL_PARAM_INPUT_OUTPUT SQL_INTEGER binding:
            // the input 0 is sent, and the returned 4 is written back through
            // the SQL_C_SLONG default.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, CreateEchoProcedure, role: "setup");
            context.Prepare(stmt, ExecuteEchoProcedure);
            context.BindParameter(
                stmt, 1, Odbc.SQL_C_SLONG, Odbc.SQL_INTEGER, 10, 0,
                typedIntegerValue: 3);
            context.BindParameter(
                stmt, 2, Odbc.SQL_C_DEFAULT, Odbc.SQL_INTEGER, 10, 0,
                typedIntegerValue: 0,
                inputOutputType: Odbc.SQL_PARAM_INPUT_OUTPUT);
            context.Execute(stmt, match: ["return", "result"], readOutputs: [2]);
            context.ExecDirect(stmt, DropEchoProcedure, role: "setup");
        }),
        new("bind_parameter_execute_default_output", 3, "flex", "portable", context =>
        {
            // SQL_C_DEFAULT output binding: the procedure's 4 is written back
            // into the SQL_C_SLONG default buffer.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, CreateEchoProcedure, role: "setup");
            context.Prepare(stmt, ExecuteEchoProcedure);
            context.BindParameter(
                stmt, 1, Odbc.SQL_C_SLONG, Odbc.SQL_INTEGER, 10, 0,
                typedIntegerValue: 3);
            context.BindParameter(
                stmt, 2, Odbc.SQL_C_DEFAULT, Odbc.SQL_INTEGER, 10, 0,
                typedIntegerValue: 0,
                inputOutputType: Odbc.SQL_PARAM_OUTPUT);
            context.Execute(stmt, match: ["return", "result"], readOutputs: [2]);
            context.ExecDirect(stmt, DropEchoProcedure, role: "setup");
        }),
        new("bind_parameter_execute_output_binary", 3, "flex", "portable", context =>
        {
            // Output write-back to SQL_C_BINARY: the integer 4 converts to its
            // 4-byte little-endian image.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, CreateEchoProcedure, role: "setup");
            context.Prepare(stmt, ExecuteEchoProcedure);
            context.BindParameter(
                stmt, 1, Odbc.SQL_C_SLONG, Odbc.SQL_INTEGER, 10, 0,
                typedIntegerValue: 3);
            context.BindParameter(
                stmt, 2, Odbc.SQL_C_BINARY, Odbc.SQL_INTEGER, 10, 0,
                typedIntegerValue: 0,
                inputOutputType: Odbc.SQL_PARAM_OUTPUT);
            context.Execute(stmt, match: ["return", "result"], readOutputs: [2]);
            context.ExecDirect(stmt, DropEchoProcedure, role: "setup");
        }),
        new("bind_parameter_execute_output_numeric", 3, "flex", "portable", context =>
        {
            // Output write-back to SQL_C_NUMERIC: the integer 4 converts to
            // the 19-byte SQL_NUMERIC_STRUCT.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, CreateEchoProcedure, role: "setup");
            context.Prepare(stmt, ExecuteEchoProcedure);
            context.BindParameter(
                stmt, 1, Odbc.SQL_C_SLONG, Odbc.SQL_INTEGER, 10, 0,
                typedIntegerValue: 3);
            context.BindParameter(
                stmt, 2, Odbc.SQL_C_NUMERIC, Odbc.SQL_INTEGER, 10, 0,
                typedIntegerValue: 0,
                inputOutputType: Odbc.SQL_PARAM_OUTPUT);
            context.Execute(stmt, match: ["return", "result"], readOutputs: [2]);
            context.ExecDirect(stmt, DropEchoProcedure, role: "setup");
        }),
        new("bind_parameter_execute_output_guid", 3, "flex", "portable", context =>
        {
            // Output write-back to SQL_C_GUID from a real uniqueidentifier
            // OUTPUT parameter: the 16-byte SQLGUID form.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, CreateGuidProcedure, role: "setup");
            context.Prepare(stmt, ExecuteGuidProcedure);
            context.BindParameter(
                stmt, 1, Odbc.SQL_C_SLONG, Odbc.SQL_INTEGER, 10, 0,
                typedIntegerValue: 3);
            context.BindParameter(
                stmt, 2, Odbc.SQL_C_GUID, Odbc.SQL_GUID, 16, 0,
                typedIntegerValue: 0,
                inputOutputType: Odbc.SQL_PARAM_OUTPUT);
            context.Execute(stmt, match: ["return", "result"], readOutputs: [2]);
            context.ExecDirect(stmt, DropGuidProcedure, role: "setup");
        }),
        // Bind before execute (Phase 2). The reference's binding is deferred:
        // SQLBindCol stores the buffers and the next SQLFetch reads them, so a
        // bind with no result set yet must succeed and the column-number check
        // moves to the first fetch. These capture that timing on the direct and
        // prepared paths, including a column outside the eventual result.
        new("bind_col_before_exec_direct", 2, "flex", "portable", context =>
        {
            // bind -> exec_direct -> fetch: the bind succeeds with no result
            // set, and the fetch writes the bound name buffer.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.BindCol(stmt, 1, Odbc.SQL_C_CHAR, 64);
            context.ExecDirect(stmt, SelectNames);
            context.Fetch(stmt, match: ["return", "result"]);
        }),
        new("bind_col_before_prepare_execute", 2, "flex", "portable", context =>
        {
            // The prepared path: bind -> prepare -> execute -> fetch. The
            // binding survives the prepare and execute and fills the buffer at
            // the fetch.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.BindCol(stmt, 1, Odbc.SQL_C_SLONG, 0);
            context.Prepare(stmt, SelectCustomerIds);
            context.Execute(stmt, match: ["return"]);
            context.Fetch(stmt, match: ["return", "result"]);
        }),
        new("bind_col_before_execute_column_out_of_range", 2, "flex", "dm", context =>
        {
            // Column 2 of the eventual one-column result, bound before
            // execute. The bind has no result set to check against and
            // succeeds; SQL Server's fetch then also succeeds and writes an
            // empty indicator, while the reference's 07009 says the fetch is
            // an error. The host follows the reference, so the capture is
            // reference-only (docs/tracking/items/).
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.BindCol(stmt, 2, Odbc.SQL_C_CHAR, 64);
            context.ExecDirect(stmt, SelectNames);
            context.Fetch(stmt, match: ["return", "sql_state"]);
        }),
        new("bind_col_before_prepare_execute_column_out_of_range", 2, "flex", "dm", context =>
        {
            // The same out-of-range bind ahead of SQLPrepare: the bind is
            // stored before the prepared result exists, so the column check is
            // still deferred to the fetch. The captured fetch succeeds like the
            // direct path; the host follows the reference's 07009.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.BindCol(stmt, 2, Odbc.SQL_C_CHAR, 64);
            context.Prepare(stmt, SelectNames);
            context.Execute(stmt, match: ["return"]);
            context.Fetch(stmt, match: ["return", "sql_state"]);
        }),
    ];

    // The execution-capture statements. The lookups select the row a bound
    // value matches; the procedure pairs an input with a real OUTPUT parameter.
    private const string ExecuteLookup =
        "select name from customers where customer_id = ?";
    private const string ExecuteNameLookup =
        "select name from customers where name = ?";
    private const string ExecuteTimestampLookup =
        "select name from customers where created_at = ?";
    private const string ExecuteDateLookup =
        "select name from customers where cast(created_at as date) = ?";
    private const string ExecuteTimeLookup =
        "select name from customers where cast(created_at as time) = ?";
    private const string ExecuteEchoProcedure = "{call usp_parameter_echo(?, ?)}";
    // T-SQL is allowed in a role: "setup" step, which the matcher skips. The
    // procedure is created and dropped inside each scenario so the shared
    // fixture's catalog captures never see it.
    private const string CreateEchoProcedure =
        "create procedure dbo.usp_parameter_echo @in int, @out int output "
        + "as begin set nocount on; set @out = @in + 1; end";
    private const string DropEchoProcedure = "drop procedure dbo.usp_parameter_echo";
    private const string ExecuteGuidProcedure = "{call usp_parameter_guid_echo(?, ?)}";
    private const string CreateGuidProcedure =
        "create procedure dbo.usp_parameter_guid_echo @in int, @out uniqueidentifier output "
        + "as begin set nocount on; set @out = '6F9619FF-8B86-D011-B42D-00C04FC964FF'; end";
    private const string DropGuidProcedure = "drop procedure dbo.usp_parameter_guid_echo";
}
