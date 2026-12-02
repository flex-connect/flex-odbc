namespace SqlServerBaseline;

internal static partial class Scenarios
{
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
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectCustomers);
            context.RowCount(stmt, out _);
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
    ];

    // `set nocount on` returns no result set, exercising the reference's
    // "does not return columns" rule. The mock sidecar fails any exec_direct
    // whose text contains the uppercase FAIL marker, so replay reproduces the
    // failed execute without depending on the server's SQLSTATE.
    private const string NonQuerySql = "set nocount on";
    private const string InvalidSqlWithReplayMarker =
        "select * from missing_table /* FAIL */";
}
