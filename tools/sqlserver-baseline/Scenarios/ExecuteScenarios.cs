namespace SqlServerBaseline;

internal static partial class Scenarios
{
    // SQLExecute (Phase 0, ANSI). These scenarios capture what executing a
    // prepared statement does after the cursor is closed, on the non-query
    // path, in the row count fixed at execute, and in the prepared IRD that
    // closing an executed statement's cursor restores. The cursor and handle
    // sequences the Driver Manager screens (open cursor, null handle) are
    // reference-only. SQLExecDirect itself is covered by the Statement domain.
    internal static IReadOnlyList<ScenarioDefinition> Execute { get; } =
    [
        new("execute_after_close_cursor", 0, "flex", "portable", context =>
        {
            // The reference says a prepared SELECT can be re-executed after
            // SQLCloseCursor; closing returns the statement to the prepared
            // state.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.Prepare(stmt, SelectCustomers);
            context.Execute(stmt);
            context.CloseCursor(stmt);
            context.Execute(stmt, match: ["return", "sql_state"]);
        }),
        new("execute_after_close_fetched", 0, "flex", "portable", context =>
        {
            // A fetched-but-not-exhausted cursor can be closed and the
            // prepared statement re-executed.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.Prepare(stmt, SelectCustomers);
            context.Execute(stmt);
            context.Fetch(stmt);
            context.CloseCursor(stmt);
            context.Execute(stmt, match: ["return", "sql_state"]);
        }),
        new("execute_after_free_stmt_close", 0, "flex", "portable", context =>
        {
            // SQLFreeStmt(SQL_CLOSE) is equivalent to SQLCloseCursor, so the
            // prepared statement is re-executable afterwards.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.Prepare(stmt, SelectCustomers);
            context.Execute(stmt);
            context.FreeStmt(stmt, Odbc.SQL_CLOSE);
            context.Execute(stmt, match: ["return", "sql_state"]);
        }),
        new("execute_after_exec_direct_then_prepare", 0, "flex", "dm", context =>
        {
            // A direct SELECT leaves an unfetched cursor open (see
            // prepare_after_exec_direct): the prepare is 24000 and a
            // following execute is HY010 because the handle was never
            // prepared. The direct statement is not replaced.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectCustomers);
            context.Prepare(stmt, SelectCustomerIds, match: ["return", "sql_state"]);
            context.Execute(stmt, match: ["return", "sql_state"]);
        }),
        new("execute_after_exec_direct_non_query", 0, "flex", "portable", context =>
        {
            // A non-query direct statement opens no cursor, so the prepare
            // replaces it and the execute runs the prepared SELECT.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, "set nocount on");
            context.Prepare(stmt, SelectCustomerIds, match: ["return", "sql_state"]);
            context.Execute(stmt, match: ["return", "sql_state"]);
        }),
        new("execute_non_query_twice", 0, "flex", "portable", context =>
        {
            // A non-query opens no cursor, so a second execute is not the
            // 24000 invalid-cursor-state path of double_execute_after_prepare.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.Prepare(stmt, "set nocount on");
            context.Execute(stmt, match: ["return"]);
            context.Execute(stmt, match: ["return", "sql_state"]);
        }),
        new("execute_with_open_cursor_fetched", 0, "flex", "dm", context =>
        {
            // Reference 24000: a cursor is open and SQLFetch has been called;
            // the Driver Manager screens the second execute.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.Prepare(stmt, SelectCustomers);
            context.Execute(stmt);
            context.Fetch(stmt);
            context.Execute(stmt, match: ["return", "sql_state"]);
        }),
        new("execute_null_handle", 0, "flex", "dm", context =>
        {
            // The Driver Manager screens a null statement handle.
            context.Execute(
                IntPtr.Zero,
                match: ["return"],
                handleName: "null");
        }),
        new("num_result_cols_after_execute_close", 0, "flex", "portable", context =>
        {
            // Closing an executed prepared statement's cursor returns it to
            // the prepared state, so the IRD count should be available again
            // (resolves the deferred close-cursor IRD question).
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.Prepare(stmt, SelectCustomers);
            context.Execute(stmt);
            context.CloseCursor(stmt);
            context.NumResultCols(stmt, out _, ["return", "result"]);
        }),
        new("describe_col_after_execute_close", 0, "flex", "portable", context =>
        {
            // The prepared IRD is available to SQLDescribeCol after closing
            // the executed cursor.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.Prepare(stmt, SelectCustomers);
            context.Execute(stmt);
            context.CloseCursor(stmt);
            context.DescribeCol(stmt, 2, out _);
        }),
        new("col_attribute_after_execute_close", 0, "flex", "portable", context =>
        {
            // The prepared IRD is available to SQLColAttribute after closing
            // the executed cursor: a numeric field and the header count.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.Prepare(stmt, SelectCustomers);
            context.Execute(stmt);
            context.CloseCursor(stmt);
            context.ColAttributeNumeric(stmt, 1, Odbc.SQL_DESC_CONCISE_TYPE);
            context.ColAttributeNumeric(stmt, 1, Odbc.SQL_DESC_COUNT);
        }),
        new("row_count_after_execute", 0, "flex", "portable", context =>
        {
            // The row count is fixed at execute: a non-empty SELECT is -1.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.Prepare(stmt, SelectCustomers);
            context.Execute(stmt, match: ["return"]);
            context.RowCount(stmt, out _, ["return", "result"]);
        }),
        new("row_count_after_execute_empty_result", 0, "flex", "portable", context =>
        {
            // A zero-row SELECT reports 0, the same as the direct-execute
            // capture.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.Prepare(
                stmt,
                "select customer_id from customers where 1 = 0");
            context.Execute(stmt, match: ["return"]);
            context.RowCount(stmt, out _, ["return", "result"]);
        }),
        new("row_count_after_execute_non_query", 0, "flex", "portable", context =>
        {
            // A prepared non-query execute reports 0 (captured, stable), unlike
            // the direct non-query capture's -1. The row count is
            // driver-defined for non-DML; the host follows each capture.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.Prepare(stmt, "set nocount on");
            context.Execute(stmt, match: ["return"]);
            context.RowCount(stmt, out _, ["return", "result"]);
        }),
        new("fetch_after_execute_prepared", 0, "flex", "portable", context =>
        {
            // Execute opens the cursor and the prepared result page feeds
            // SQLFetch and SQLGetData.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.Prepare(stmt, SelectCustomers);
            context.Execute(stmt);
            context.Fetch(stmt);
            context.GetData(stmt, 1, Odbc.SQL_C_CHAR, 64, ["return", "result"]);
        }),
        new("execute_empty_string_prepared", 0, "flex", "portable", context =>
        {
            // Preparing and executing an empty statement both succeed; the
            // server raises no error for it.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.Prepare(stmt, string.Empty, match: ["return", "sql_state"]);
            context.Execute(stmt, match: ["return", "sql_state"]);
        }),
    ];
}
