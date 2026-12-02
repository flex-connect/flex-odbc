namespace SqlServerBaseline;

internal static partial class Scenarios
{
    // SQLPrepare (Phase 0, ANSI). These scenarios capture the prepared state
    // and the statement-sequence rules around it: preparing replaces a direct
    // statement, a second prepare is allowed, an open cursor blocks prepare
    // with 24000, and the metadata functions read the prepared IRD. SQLExecute
    // itself is a separate PR; the two scenarios that need it to open a cursor
    // stay pending on that entrypoint.
    internal static IReadOnlyList<ScenarioDefinition> Prepare { get; } =
    [
        new("prepare_after_exec_direct", 0, "flex", "dm", context =>
        {
            // Preparing on a statement that was just executed directly with a
            // SELECT. The capture shows the driver refuses the prepare with
            // 24000: an unfetched direct cursor is still open, so the direct
            // statement is NOT replaced here (the reference's other 24000 case).
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectCustomers, match: ["return"]);
            context.Prepare(stmt, SelectCustomerIds, match: ["return", "sql_state"]);
        }),
        new("prepare_twice", 0, "flex", "portable", context =>
        {
            // A statement handle can be prepared again with different SQL.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.Prepare(stmt, SelectCustomerIds);
            context.Prepare(stmt, SelectCustomers, match: ["return", "sql_state"]);
        }),
        new("prepare_after_open_cursor", 0, "flex", "dm", context =>
        {
            // Reference 24000: a cursor is open and SQLFetch has been called.
            // The Driver Manager screens this before the driver.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.Prepare(stmt, SelectCustomers);
            context.Execute(stmt);
            context.Fetch(stmt);
            context.Prepare(stmt, SelectCustomerIds, match: ["return", "sql_state"]);
        }),
        new("prepare_after_open_cursor_no_fetch", 0, "flex", "dm", context =>
        {
            // Reference 24000: a cursor is open but SQLFetch has not been
            // called. The Driver Manager screens this before the driver.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.Prepare(stmt, SelectCustomers);
            context.Execute(stmt);
            context.Prepare(stmt, SelectCustomerIds, match: ["return", "sql_state"]);
        }),
        new("prepare_after_close_cursor", 0, "flex", "portable", context =>
        {
            // Closing the cursor returns the statement to the prepared state,
            // so a new prepare succeeds.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectCustomers);
            context.CloseCursor(stmt);
            context.Prepare(stmt, SelectCustomerIds, match: ["return", "sql_state"]);
        }),
        new("prepare_explicit_length", 0, "flex", "portable", context =>
        {
            // TextLength ends at the 1; the trailing comment is inert, so a
            // success proves the call carries the explicit length. The prefix
            // is recorded as preparedText for the replay decoder.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            const string text = "SELECT 1 -- ignored";
            const int length = 8;
            context.Prepare(stmt, text, textLength: length, match: ["return"]);
        }),
        new("prepare_negative_length", 0, "flex", "dm", context =>
        {
            // A negative TextLength other than SQL_NTS is HY090 (DM).
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.Prepare(
                stmt,
                "SELECT 1",
                textLength: -5,
                match: ["return", "sql_state"]);
        }),
        new("prepare_null_handle", 0, "flex", "dm", context =>
        {
            // The Driver Manager screens a null statement handle. The older
            // invalid_handle_prepare scenario covers the same behavior; this one
            // records the handle it passed explicitly as "null".
            context.Prepare(
                IntPtr.Zero,
                "select 1",
                handleName: "null",
                match: ["return"]);
        }),
        new("num_result_cols_after_prepare", 0, "flex", "portable", context =>
        {
            // The IRD is installed from the prepare reply, so the count is
            // available before SQLExecute.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.Prepare(stmt, SelectCustomers);
            context.NumResultCols(stmt, out _, ["return", "result"]);
        }),
        new("num_result_cols_after_prepare_non_query", 0, "flex", "portable", context =>
        {
            // A prepared non-query has no result columns: the count is 0.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.Prepare(stmt, "set nocount on");
            context.NumResultCols(stmt, out _, ["return", "result"]);
        }),
        new("describe_col_after_prepare", 0, "flex", "portable", context =>
        {
            // DescribeCol reads the prepared IRD before execution.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.Prepare(stmt, SelectCustomers);
            context.DescribeCol(stmt, 2, out _);
        }),
        new("col_attribute_after_prepare", 0, "flex", "portable", context =>
        {
            // SQLColAttribute reads the prepared IRD: a numeric field, a
            // character field, and the header count.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.Prepare(stmt, SelectCustomers);
            context.ColAttributeNumeric(stmt, 1, Odbc.SQL_DESC_CONCISE_TYPE);
            context.ColAttributeCharacter(stmt, 2, Odbc.SQL_DESC_NAME);
            context.ColAttributeNumeric(stmt, 1, Odbc.SQL_DESC_COUNT);
        }),
        new("row_count_after_prepare", 0, "flex", "portable", context =>
        {
            // No statement has executed, so there is no cached row count.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.Prepare(stmt, SelectCustomers);
            context.RowCount(stmt, out _, ["return", "sql_state"]);
        }),
        new("get_data_after_prepare", 0, "flex", "portable", context =>
        {
            // The statement is prepared but has not executed, so there is no
            // row to read.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.Prepare(stmt, SelectCustomers);
            context.GetData(stmt, 1, Odbc.SQL_C_CHAR, 64, ["return", "sql_state"]);
        }),
        new("close_cursor_after_prepare", 0, "flex", "portable", context =>
        {
            // No cursor was opened by prepare, so SQLCloseCursor is 24000
            // (unlike SQLFreeStmt(SQL_CLOSE), which succeeds).
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.Prepare(stmt, SelectCustomers);
            context.CloseCursor(stmt, ["return", "sql_state"]);
        }),
        new("free_stmt_close_after_prepare", 0, "flex", "portable", context =>
        {
            // SQLFreeStmt(SQL_CLOSE) has no effect when no cursor is open and
            // succeeds; SQLExecute afterwards remains pending on that
            // entrypoint, so this scenario asserts only the close.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.Prepare(stmt, SelectCustomers);
            context.FreeStmt(stmt, Odbc.SQL_CLOSE);
        }),
    ];
}
