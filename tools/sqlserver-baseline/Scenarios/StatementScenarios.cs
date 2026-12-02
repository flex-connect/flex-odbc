namespace SqlServerBaseline;

internal static partial class Scenarios
{
    internal static IReadOnlyList<ScenarioDefinition> Statement { get; } =
    [
        new("invalid_handle_prepare", 0, "flex", "dm", context =>
        {
            context.Prepare(IntPtr.Zero, "select 1");
        }),
        new("invalid_handle_free", 0, "flex", "dm", context =>
        {
            context.FreeHandle(Odbc.SQL_HANDLE_STMT, IntPtr.Zero);
        }),
        new("invalid_handle_get_diag", 0, "flex", "dm", context =>
        {
            context.GetDiagRecord(Odbc.SQL_HANDLE_STMT, IntPtr.Zero, 1);
        }),
        new("alloc_stmt_on_allocated_connection", 0, "flex", "portable", context =>
        {
            (_, IntPtr dbc) = Setup(context, connect: false);
            context.AllocStmt(dbc, "assert", ["return", "sql_state"]);
        }),
        new("alloc_stmt_with_null_output", 0, "flex", "dm", context =>
        {
            (_, IntPtr dbc) = Setup(context, connect: false);
            context.AllocStmtNullOutput(dbc);
        }),
        new("prepare_on_disconnected_connection", 0, "flex", "portable", context =>
        {
            (_, IntPtr dbc, IntPtr stmt) = SetupWithStatement(context);
            context.Disconnect(dbc, "setup", ["return"]);
            context.Prepare(stmt, SelectCustomerIds, match: ["return"]);
        }),
        new("prepare_execute_valid_select", 0, "flex", "portable", context =>
        {
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.Prepare(stmt, SelectCustomerIds);
            context.Execute(stmt, match: ["return"]);
        }),
        new("prepare_empty_string", 0, "flex", "portable", context =>
        {
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.Prepare(stmt, string.Empty, match: ["return", "sql_state"]);
        }),
        new("prepare_null_string", 0, "flex", "portable", context =>
        {
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.Prepare(stmt, null, nullPointer: true, match: ["return", "sql_state"]);
        }),
        new("prepare_invalid_sql", 0, "capture-only", "server", context =>
        {
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.Prepare(stmt, InvalidSql);
        }),
        new("execute_prepared_invalid_sql", 0, "capture-only", "server", context =>
        {
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.Prepare(stmt, InvalidSql);
            context.Execute(stmt, match: ["return", "sql_state"]);
        }),
        new("execute_before_prepare", 0, "flex", "portable", context =>
        {
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.Execute(stmt, match: ["return", "sql_state"]);
        }),
        new("exec_direct_valid_select", 0, "flex", "portable", context =>
        {
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectCustomers);
        }),
        new("exec_direct_invalid_sql", 0, "capture-only", "server", context =>
        {
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, InvalidSql, match: ["return", "sql_state"]);
        }),
        new("exec_direct_before_connect", 0, "flex", "portable", context =>
        {
            (_, IntPtr dbc, IntPtr stmt) = SetupWithStatement(context);
            context.Disconnect(dbc, "setup", ["return"]);
            context.ExecDirect(stmt, SelectCustomers, match: ["return"]);
        }),
        new("execute_after_exec_direct", 0, "flex", "portable", context =>
        {
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectCustomers);
            context.Execute(stmt, match: ["return", "sql_state"]);
        }),
        new("double_execute_after_prepare", 0, "flex", "portable", context =>
        {
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.Prepare(stmt, SelectCustomerIds);
            context.Execute(stmt, match: ["return"]);
            context.Execute(stmt, match: ["return", "sql_state"]);
        }),
        new("free_stmt_close_with_open_cursor", 0, "flex", "portable", context =>
        {
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectCustomerIds);
            context.Fetch(stmt);
            context.FreeStmt(stmt, Odbc.SQL_CLOSE);
        }),
        new("free_stmt_close_without_cursor", 0, "flex", "portable", context =>
        {
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.FreeStmt(stmt, Odbc.SQL_CLOSE);
        }),
        new("free_stmt_drop_then_use", 0, "flex", "dm", context =>
        {
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.FreeStmt(stmt, Odbc.SQL_DROP);
            context.Execute(stmt);
        }),
        new("free_stmt_unbind", 0, "flex", "portable", context =>
        {
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectCustomerIds);
            context.FreeStmt(stmt, Odbc.SQL_UNBIND);
        }),
        new("free_stmt_reset_params", 0, "flex", "portable", context =>
        {
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.FreeStmt(stmt, Odbc.SQL_RESET_PARAMS);
        }),
        new("free_stmt_invalid_option", 0, "flex", "portable", context =>
        {
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.FreeStmt(stmt, 99, ["return", "sql_state"]);
        }),
        new("free_handle_stmt_double_free", 0, "flex", "dm", context =>
        {
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.FreeHandle(Odbc.SQL_HANDLE_STMT, stmt);
            context.FreeHandle(Odbc.SQL_HANDLE_STMT, stmt);
        }),
        new("disconnect_with_live_statement", 0, "flex", "portable", context =>
        {
            (_, IntPtr dbc, IntPtr stmt) = SetupWithStatement(context);
            context.Prepare(stmt, SelectCustomerIds);
            context.Disconnect(dbc);
            context.Execute(stmt, match: ["return", "sql_state"]);
        }),
        new("alloc_stmt_after_disconnect", 0, "flex", "portable", context =>
        {
            (_, IntPtr dbc) = Setup(context, connect: true);
            context.Disconnect(dbc);
            context.AllocStmt(dbc, "assert", ["return", "sql_state"]);
        }),
        new("free_handle_stmt", 0, "flex", "portable", context =>
        {
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.FreeHandle(Odbc.SQL_HANDLE_STMT, stmt);
        }),
        new("free_handle_stmt_with_open_cursor", 0, "flex", "portable", context =>
        {
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectCustomers);
            context.Fetch(stmt);
            context.FreeHandle(Odbc.SQL_HANDLE_STMT, stmt);
        }),
        new("exec_direct_empty_string", 0, "flex", "portable", context =>
        {
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, string.Empty, match: ["return", "sql_state"]);
        }),
        new("exec_direct_null_sql", 0, "flex", "dm", context =>
        {
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, null, nullPointer: true, match: ["return", "sql_state"]);
        }),
        new("exec_direct_explicit_length", 0, "flex", "portable", context =>
        {
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            // TextLength ends at the 1; the trailing comment is inert, so a
            // success proves the call carries the explicit length, not that
            // SQL Server parsed the trailing text.
            const string text = "SELECT 1 -- ignored";
            const int length = 8;
            context.ExecDirect(stmt, text, textLength: length, match: ["return"]);
        }),
        new("exec_direct_after_prepare", 0, "flex", "portable", context =>
        {
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.Prepare(stmt, SelectCustomerIds);
            context.ExecDirect(stmt, SelectCustomers, match: ["return"]);
        }),
        new("free_stmt_close_then_fetch", 0, "flex", "portable", context =>
        {
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectCustomerIds);
            context.Fetch(stmt);
            context.FreeStmt(stmt, Odbc.SQL_CLOSE);
            context.Fetch(stmt, "fetch_2");
        }),
        new("free_stmt_invalid_handle", 0, "flex", "dm", context =>
        {
            context.FreeStmt(IntPtr.Zero, Odbc.SQL_CLOSE);
        }),
        new("free_stmt_after_free", 0, "flex", "dm", context =>
        {
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.FreeHandle(Odbc.SQL_HANDLE_STMT, stmt);
            context.FreeStmt(stmt, Odbc.SQL_CLOSE);
        }),
        new("free_stmt_after_disconnect", 0, "flex", "portable", context =>
        {
            (_, IntPtr dbc, IntPtr stmt) = SetupWithStatement(context);
            context.Disconnect(dbc);
            context.FreeStmt(stmt, Odbc.SQL_CLOSE, ["return", "sql_state"]);
        }),
        new("close_cursor_without_cursor", 2, "flex", "portable", context =>
        {
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            // No cursor was ever opened: unlike SQLFreeStmt(SQL_CLOSE), the
            // reference requires 24000 rather than success.
            context.CloseCursor(stmt, ["return", "sql_state"]);
        }),
        new("close_cursor_after_execute", 2, "flex", "portable", context =>
        {
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectCustomerIds);
            // A cursor is open as soon as the statement produces a result set,
            // before the first SQLFetch.
            context.CloseCursor(stmt, ["return"]);
        }),
        new("close_cursor_twice", 2, "flex", "portable", context =>
        {
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectCustomerIds);
            context.Fetch(stmt);
            context.CloseCursor(stmt, ["return"]);
            // The first close discards the cursor, so the second is 24000.
            context.CloseCursor(stmt, ["return", "sql_state"]);
        }),
        new("close_cursor_then_execute", 2, "flex", "portable", context =>
        {
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectCustomerIds);
            context.Fetch(stmt);
            context.CloseCursor(stmt, ["return"]);
            // A closed statement is re-executable and opens a new cursor.
            context.ExecDirect(stmt, SelectCustomerIds);
        }),
        new("close_cursor_after_disconnect", 2, "flex", "portable", context =>
        {
            (_, IntPtr dbc, IntPtr stmt) = SetupWithStatement(context);
            // D1: SQLDisconnect invalidates the connection's live statements.
            context.Disconnect(dbc);
            context.CloseCursor(stmt, ["return", "sql_state"]);
        }),
        new("close_cursor_invalid_handle", 2, "flex", "dm", context =>
        {
            // The Driver Manager screens a null statement handle.
            context.CloseCursor(IntPtr.Zero, ["return"]);
        }),
        new("close_cursor_after_free", 2, "flex", "dm", context =>
        {
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.FreeHandle(Odbc.SQL_HANDLE_STMT, stmt);
            // The Driver Manager rejects the stale handle before the driver.
            context.CloseCursor(stmt, ["return"]);
        }),
    ];
}
