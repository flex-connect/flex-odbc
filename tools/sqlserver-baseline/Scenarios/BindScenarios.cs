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
            // D1: SQLDisconnect invalidates the connection's live statements.
            (_, IntPtr dbc, IntPtr stmt) = SetupWithStatement(context);
            context.Disconnect(dbc);
            context.BindCol(stmt, 1, Odbc.SQL_C_CHAR, 64, match: ["return", "sql_state"]);
        }),
        new("bind_col_null_handle", 2, "flex", "dm", context =>
        {
            // The Driver Manager screens a null statement handle.
            context.BindCol(IntPtr.Zero, 1, Odbc.SQL_C_CHAR, 64, match: ["return"]);
        }),
    ];
}
