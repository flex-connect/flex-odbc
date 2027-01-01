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
            // ADR 0045 D1: SQLDisconnect invalidates the connection's live statements.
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
        new("set_cursor_name_allocated_statement", 5, "flex", "portable", context =>
        {
            // The reference allows a name in the allocated state; no cursor is
            // open and the call is host-local.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.SetCursorName(stmt, "cursor_allocated");
        }),
        new("set_cursor_name_prepared_statement", 5, "flex", "portable", context =>
        {
            // The reference allows a name in the prepared state; preparing
            // opens no cursor.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.Prepare(stmt, SelectCustomerIds);
            context.SetCursorName(stmt, "cursor_prepared");
        }),
        new("set_cursor_name_rename_same_statement", 5, "flex", "portable", context =>
        {
            // The reference allows renaming while the cursor is allocated or
            // prepared. The second statement's identical name is a duplicate
            // only if the rename replaced the first name.
            (_, IntPtr dbc, IntPtr stmt) = SetupWithStatement(context);
            IntPtr stmt2 = context.AllocExtraStmt(dbc);
            context.SetCursorName(stmt, "rename_first");
            context.SetCursorName(stmt, "rename_second");
            context.SetCursorName(stmt2, "rename_second", match: ["return", "sql_state"]);
        }),
        new("set_cursor_name_executed_cursor", 5, "flex", "dm", context =>
        {
            // The captured 24000 carries the Driver Manager's "Invalid cursor
            // state" message, so the DM screens the call before the driver.
            // The reference's executed-state rule is still 24000.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectCustomerIds);
            context.SetCursorName(stmt, "cursor_executed", match: ["return", "sql_state"]);
        }),
        new("set_cursor_name_after_fetch", 5, "flex", "dm", context =>
        {
            // The captured 24000 carries the Driver Manager's "Invalid cursor
            // state" message, so the DM screens the positioned-state call.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectCustomerIds);
            context.Fetch(stmt);
            context.SetCursorName(stmt, "cursor_positioned", match: ["return", "sql_state"]);
        }),
        new("set_cursor_name_after_close_cursor", 5, "flex", "portable", context =>
        {
            // Closing the cursor returns the statement to a settable state.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectCustomerIds);
            context.CloseCursor(stmt);
            context.SetCursorName(stmt, "cursor_after_close");
        }),
        new("set_cursor_name_after_free_stmt_close", 5, "flex", "portable", context =>
        {
            // SQLFreeStmt(SQL_CLOSE) also returns the statement to a settable
            // state, unlike SQLCloseCursor's 24000 with no cursor.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectCustomerIds);
            context.FreeStmt(stmt, Odbc.SQL_CLOSE);
            context.SetCursorName(stmt, "cursor_after_free_close");
        }),
        new("set_cursor_name_duplicate", 5, "flex", "portable", context =>
        {
            // Cursor names are unique per connection.
            (_, IntPtr dbc, IntPtr stmt) = SetupWithStatement(context);
            IntPtr stmt2 = context.AllocExtraStmt(dbc);
            context.SetCursorName(stmt, "duplicate_name");
            context.SetCursorName(stmt2, "duplicate_name", match: ["return", "sql_state"]);
        }),
        new("set_cursor_name_duplicate_case_variant", 5, "flex", "portable", context =>
        {
            // A bare identifier is compared with the SQL Server collation;
            // capture whether the case variant is a duplicate.
            (_, IntPtr dbc, IntPtr stmt) = SetupWithStatement(context);
            IntPtr stmt2 = context.AllocExtraStmt(dbc);
            context.SetCursorName(stmt, "CursorCase");
            context.SetCursorName(stmt2, "cursorcase", match: ["return", "sql_state"]);
        }),
        new("set_cursor_name_sqlcur_prefix", 5, "flex", "portable", context =>
        {
            // The reference reserves a name beginning with SQLCUR (34000).
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.SetCursorName(stmt, "SQLCURprobe", match: ["return", "sql_state"]);
        }),
        new("set_cursor_name_sql_cur_prefix", 5, "flex", "portable", context =>
        {
            // The reference reserves a name beginning with SQL_CUR (34000).
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.SetCursorName(stmt, "SQL_CURprobe", match: ["return", "sql_state"]);
        }),
        new("set_cursor_name_empty", 5, "flex", "dm", context =>
        {
            // The captured 34000 carries the Driver Manager's "Invalid cursor
            // name" message: the DM rejects a zero-length name before the
            // driver. It is distinct from a null pointer (HY009).
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.SetCursorName(stmt, string.Empty, match: ["return", "sql_state"]);
        }),
        new("set_cursor_name_explicit_length", 5, "flex", "portable", context =>
        {
            // NameLength selects the prefix "prefix" from "prefix_length"; the
            // second statement's exact name is a duplicate only if the prefix
            // was used.
            (_, IntPtr dbc, IntPtr stmt) = SetupWithStatement(context);
            IntPtr stmt2 = context.AllocExtraStmt(dbc);
            context.SetCursorName(stmt, "prefix_length", nameLength: 6);
            context.SetCursorName(stmt2, "prefix", match: ["return", "sql_state"]);
        }),
        new("set_cursor_name_length_18", 5, "flex", "portable", context =>
        {
            // The reference's interoperability guidance: at most 18 characters.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.SetCursorName(stmt, CursorName(18));
        }),
        new("set_cursor_name_length_19", 5, "flex", "portable", context =>
        {
            // One past the interoperability guidance; the driver-defined
            // maximum may still accept it.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.SetCursorName(stmt, CursorName(19), match: ["return", "sql_state"]);
        }),
        new("set_cursor_name_length_32", 5, "flex", "portable", context =>
        {
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.SetCursorName(stmt, CursorName(32), match: ["return", "sql_state"]);
        }),
        new("set_cursor_name_length_64", 5, "flex", "portable", context =>
        {
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.SetCursorName(stmt, CursorName(64), match: ["return", "sql_state"]);
        }),
        new("set_cursor_name_length_128", 5, "flex", "portable", context =>
        {
            // SQL Server's identifier limit; probe whether the cursor-name
            // limit matches it.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.SetCursorName(stmt, CursorName(128), match: ["return", "sql_state"]);
        }),
        new("set_cursor_name_length_129", 5, "flex", "portable", context =>
        {
            // One past SQL Server's identifier limit; capture 01004 truncation
            // versus 34000 rejection.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.SetCursorName(stmt, CursorName(129), match: ["return", "sql_state"]);
        }),
        new("set_cursor_name_length_256", 5, "flex", "portable", context =>
        {
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.SetCursorName(stmt, CursorName(256), match: ["return", "sql_state"]);
        }),
        new("set_cursor_name_length_512", 5, "flex", "portable", context =>
        {
            // Far past the limit, to distinguish a truncating driver from a
            // rejecting one.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.SetCursorName(stmt, CursorName(512), match: ["return", "sql_state"]);
        }),
        new("set_cursor_name_persists_after_close_cursor", 5, "flex", "portable", context =>
        {
            // The name remains set until SQLFreeHandle, so closing the cursor
            // does not release it to another statement.
            (_, IntPtr dbc, IntPtr stmt) = SetupWithStatement(context);
            IntPtr stmt2 = context.AllocExtraStmt(dbc);
            context.SetCursorName(stmt, "persist_name");
            context.ExecDirect(stmt, SelectCustomerIds);
            context.CloseCursor(stmt);
            context.SetCursorName(stmt2, "persist_name", match: ["return", "sql_state"]);
        }),
        new("set_cursor_name_released_on_free_handle", 5, "flex", "portable", context =>
        {
            // Freeing the statement releases its name, so the second statement
            // can take it.
            (_, IntPtr dbc, IntPtr stmt) = SetupWithStatement(context);
            IntPtr stmt2 = context.AllocExtraStmt(dbc);
            context.SetCursorName(stmt, "released_name");
            context.FreeHandle(Odbc.SQL_HANDLE_STMT, stmt);
            context.SetCursorName(stmt2, "released_name");
        }),
        new("set_cursor_name_null_name", 5, "flex", "dm", context =>
        {
            // The Driver Manager screens a null CursorName (HY009).
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.SetCursorName(stmt, null, nullPointer: true, match: ["return", "sql_state"]);
        }),
        new("set_cursor_name_negative_length", 5, "flex", "dm", context =>
        {
            // The Driver Manager screens a negative NameLength other than
            // SQL_NTS before the driver (HY090).
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.SetCursorName(stmt, "negative_length", nameLength: -4, match: ["return", "sql_state"]);
        }),
        new("set_cursor_name_null_handle", 5, "flex", "dm", context =>
        {
            // The Driver Manager screens a null statement handle.
            context.SetCursorName(IntPtr.Zero, "null_handle", match: ["return"]);
        }),
        new("set_cursor_name_after_free", 5, "flex", "dm", context =>
        {
            // The Driver Manager rejects the stale handle before the driver.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.FreeHandle(Odbc.SQL_HANDLE_STMT, stmt);
            context.SetCursorName(stmt, "after_free", match: ["return"]);
        }),
        new("get_cursor_name_after_set", 5, "flex", "portable", context =>
        {
            // The natural anchor: a name set with SQLSetCursorName (SQL_NTS)
            // reads back unchanged, with the untruncated length.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.SetCursorName(stmt, "read_back_name");
            context.GetCursorName(stmt);
        }),
        new("get_cursor_name_after_rename", 5, "flex", "portable", context =>
        {
            // Renaming replaces the name, so the read-back returns the second.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.SetCursorName(stmt, "first_name");
            context.SetCursorName(stmt, "second_name");
            context.GetCursorName(stmt);
        }),
        new("get_cursor_name_prepared_after_set", 5, "flex", "portable", context =>
        {
            // The name survives SQLPrepare, and a prepared statement returns it.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.SetCursorName(stmt, "prepared_name");
            context.Prepare(stmt, SelectCustomerIds);
            context.GetCursorName(stmt);
        }),
        new("get_cursor_name_after_execute", 5, "flex", "portable", context =>
        {
            // ODBC 3.x always returns a name, including with an open unfetched
            // cursor (no HY015).
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.SetCursorName(stmt, "executed_name");
            context.ExecDirect(stmt, SelectCustomerIds);
            context.GetCursorName(stmt);
        }),
        new("get_cursor_name_after_fetch", 5, "flex", "portable", context =>
        {
            // A positioned cursor still reports its name.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.SetCursorName(stmt, "fetched_name");
            context.ExecDirect(stmt, SelectCustomerIds);
            context.Fetch(stmt);
            context.GetCursorName(stmt);
        }),
        new("get_cursor_name_after_close_cursor", 5, "flex", "portable", context =>
        {
            // The name remains set until the statement is freed.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.SetCursorName(stmt, "closed_name");
            context.ExecDirect(stmt, SelectCustomerIds);
            context.Fetch(stmt);
            context.CloseCursor(stmt);
            context.GetCursorName(stmt);
        }),
        new("get_cursor_name_after_free_stmt_close", 5, "flex", "portable", context =>
        {
            // SQLFreeStmt(SQL_CLOSE) also leaves the name set.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.SetCursorName(stmt, "free_close_name");
            context.ExecDirect(stmt, SelectCustomerIds);
            context.Fetch(stmt);
            context.FreeStmt(stmt, Odbc.SQL_CLOSE);
            context.GetCursorName(stmt);
        }),
        new("get_cursor_name_truncated", 5, "flex", "portable", context =>
        {
            // A small buffer truncates to BufferLength - 1 characters plus a
            // terminator, warns 01004, and still reports the full length.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.SetCursorName(stmt, "read_back_name");
            context.GetCursorName(stmt, bufferLength: 4, match: ["return", "sql_state", "result"]);
        }),
        new("get_cursor_name_buffer_length_one", 5, "flex", "portable", context =>
        {
            // The smallest non-empty buffer holds only the terminator.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.SetCursorName(stmt, "read_back_name");
            context.GetCursorName(stmt, bufferLength: 1, match: ["return", "sql_state", "result"]);
        }),
        new("get_cursor_name_exact_fit", 5, "flex", "portable", context =>
        {
            // BufferLength = name length + terminator is not a truncation.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.SetCursorName(stmt, "read_back_name");
            context.GetCursorName(stmt, bufferLength: 15);
        }),
        new("get_cursor_name_zero_buffer_length", 5, "flex", "portable", context =>
        {
            // BufferLength 0: no text fits, but the length is still reported.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.SetCursorName(stmt, "read_back_name");
            context.GetCursorName(stmt, bufferLength: 0, match: ["return", "sql_state", "result"]);
        }),
        new("get_cursor_name_null_buffer", 5, "flex", "portable", context =>
        {
            // A null CursorName returns the length but no text (reference).
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.SetCursorName(stmt, "read_back_name");
            context.GetCursorName(stmt, nullCursorName: true);
        }),
        new("get_cursor_name_default_allocated", 5, "flex", "portable", context =>
        {
            // With no SQLSetCursorName the driver generates a name beginning
            // SQL_CUR. The exact text is driver-specific and unstable across
            // captures, so it is not recorded and only the return is matched;
            // the host generates its own.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetCursorName(stmt, recordResult: false, match: ["return"]);
        }),
        new("get_cursor_name_default_prepared", 5, "flex", "portable", context =>
        {
            // A prepared statement with no set name also returns a generated
            // default; the text is driver-specific and unstable.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.Prepare(stmt, SelectCustomerIds);
            context.GetCursorName(stmt, recordResult: false, match: ["return"]);
        }),
        new("get_cursor_name_default_after_execute", 5, "flex", "portable", context =>
        {
            // A name is generated on execution; the read-back still succeeds
            // with an open cursor. The text is driver-specific and unstable.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectCustomerIds);
            context.GetCursorName(stmt, recordResult: false, match: ["return"]);
        }),
        new("get_cursor_name_after_disconnect", 5, "flex", "portable", context =>
        {
            // ADR 0045 D1: SQLDisconnect invalidates the connection's live statements.
            (_, IntPtr dbc, IntPtr stmt) = SetupWithStatement(context);
            context.SetCursorName(stmt, "disconnect_name");
            context.Disconnect(dbc);
            context.GetCursorName(stmt, match: ["return", "sql_state"]);
        }),
        new("get_cursor_name_null_handle", 5, "flex", "dm", context =>
        {
            // The Driver Manager screens a null statement handle.
            context.GetCursorName(IntPtr.Zero, match: ["return"]);
        }),
        new("get_cursor_name_after_free", 5, "flex", "dm", context =>
        {
            // The Driver Manager rejects the stale handle before the driver.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.FreeHandle(Odbc.SQL_HANDLE_STMT, stmt);
            context.GetCursorName(stmt, match: ["return"]);
        }),
        new("get_cursor_name_negative_buffer_length", 5, "flex", "dm", context =>
        {
            // The reference assigns a negative BufferLength to HY090 (DM).
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.SetCursorName(stmt, "read_back_name");
            context.GetCursorName(stmt, bufferLength: -1, match: ["return", "sql_state"]);
        }),
        new("get_cursor_name_sql_nts_buffer_length", 5, "flex", "dm", context =>
        {
            // SQL_NTS (-3) is a named negative BufferLength; capture whether
            // the Driver Manager screens it as HY090.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.SetCursorName(stmt, "read_back_name");
            context.GetCursorName(stmt, bufferLength: Odbc.SQL_NTS, match: ["return", "sql_state"]);
        }),
        new("set_cursor_name_w_allocated_statement", 5, "flex", "portable", context =>
        {
            // The wide entrypoint accepts a UTF-16 name on an allocated
            // statement (no cursor is open; the call is host-local).
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.SetCursorNameW(stmt, "w_cursor_allocated");
        }),
        new("set_cursor_name_w_prepared_statement", 5, "flex", "portable", context =>
        {
            // A prepared statement (no cursor open) accepts a wide name.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.Prepare(stmt, SelectCustomerIds);
            context.SetCursorNameW(stmt, "w_cursor_prepared");
        }),
        new("set_cursor_name_w_explicit_length", 5, "flex", "portable", context =>
        {
            // NameLength counts SQLWCHAR units, not bytes: 1 selects the single
            // unit "é" from "é_prefix". The second statement's exact "é" is a
            // duplicate only if that unit prefix was applied (a byte count
            // would select a partial unit).
            (_, IntPtr dbc, IntPtr stmt) = SetupWithStatement(context);
            IntPtr stmt2 = context.AllocExtraStmt(dbc);
            context.SetCursorNameW(stmt, "é_prefix", nameLength: 1);
            context.SetCursorNameW(stmt2, "é", match: ["return", "sql_state"]);
        }),
        new("set_cursor_name_w_duplicate", 5, "flex", "portable", context =>
        {
            // The wide name is unique per connection, like the ANSI form.
            (_, IntPtr dbc, IntPtr stmt) = SetupWithStatement(context);
            IntPtr stmt2 = context.AllocExtraStmt(dbc);
            context.SetCursorNameW(stmt, "w_duplicate");
            context.SetCursorNameW(stmt2, "w_duplicate", match: ["return", "sql_state"]);
        }),
        new("set_cursor_name_w_duplicate_case_variant", 5, "flex", "portable", context =>
        {
            // A bare wide identifier is compared case-insensitively.
            (_, IntPtr dbc, IntPtr stmt) = SetupWithStatement(context);
            IntPtr stmt2 = context.AllocExtraStmt(dbc);
            context.SetCursorNameW(stmt, "W_CursorCase");
            context.SetCursorNameW(stmt2, "w_cursorcase", match: ["return", "sql_state"]);
        }),
        new("set_cursor_name_w_sqlcur_prefix", 5, "flex", "portable", context =>
        {
            // The reserved SQLCUR prefix is rejected for the wide form too.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.SetCursorNameW(stmt, "SQLCURwprobe", match: ["return", "sql_state"]);
        }),
        new("set_cursor_name_w_sql_cur_prefix", 5, "flex", "portable", context =>
        {
            // The reserved SQL_CUR prefix is rejected for the wide form too.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.SetCursorNameW(stmt, "SQL_CURwprobe", match: ["return", "sql_state"]);
        }),
        new("set_cursor_name_w_length_18", 5, "flex", "portable", context =>
        {
            // The reference's 18-character interoperability guidance.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.SetCursorNameW(stmt, CursorName(18));
        }),
        new("set_cursor_name_w_length_128", 5, "flex", "portable", context =>
        {
            // Re-confirm the driver maximum for the wide entrypoint (128
            // ASCII SQLWCHAR units).
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.SetCursorNameW(stmt, CursorName(128), match: ["return", "sql_state"]);
        }),
        new("set_cursor_name_w_length_129", 5, "flex", "portable", context =>
        {
            // One SQLWCHAR unit past the captured maximum is 34000 (no 01004
            // truncation in the ANSI capture).
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.SetCursorNameW(stmt, CursorName(129), match: ["return", "sql_state"]);
        }),
        new("set_cursor_name_w_length_256", 5, "flex", "portable", context =>
        {
            // Far past the maximum, to distinguish a truncating driver from a
            // rejecting one on the wide path.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.SetCursorNameW(stmt, CursorName(256), match: ["return", "sql_state"]);
        }),
        new("set_cursor_name_w_non_ascii_length_128", 5, "flex", "portable", context =>
        {
            // 128 non-ASCII BMP units: accepted only if the maximum counts
            // SQLWCHAR units, not UTF-16 bytes (a 128-unit swath is 256 bytes).
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.SetCursorNameW(stmt, NonAsciiCursorName(128), match: ["return", "sql_state"]);
        }),
        new("set_cursor_name_w_non_ascii_length_129", 5, "flex", "portable", context =>
        {
            // 129 non-ASCII BMP units are over the unit maximum (34000).
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.SetCursorNameW(stmt, NonAsciiCursorName(129), match: ["return", "sql_state"]);
        }),
        new("set_cursor_name_w_non_bmp_length_128", 5, "flex", "portable", context =>
        {
            // A surrogate pair counts two SQLWCHAR units: 126 ASCII units plus
            // one non-BMP character is 128 units but 127 code points, so it is
            // at the maximum under unit counting.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.SetCursorNameW(stmt, NonBmpCursorName(128), match: ["return", "sql_state"]);
        }),
        new("set_cursor_name_w_non_bmp_length_129", 5, "flex", "portable", context =>
        {
            // 127 ASCII units plus one non-BMP character is 129 units but only
            // 128 code points: 34000 proves the maximum counts units, not code
            // points.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.SetCursorNameW(stmt, NonBmpCursorName(129), match: ["return", "sql_state"]);
        }),
        new("set_cursor_name_w_non_bmp_duplicate", 5, "flex", "portable", context =>
        {
            // Duplicate comparison uses the SQLWCHAR sequence; a surrogate pair
            // matches itself and is not down-converted to a different name.
            (_, IntPtr dbc, IntPtr stmt) = SetupWithStatement(context);
            IntPtr stmt2 = context.AllocExtraStmt(dbc);
            context.SetCursorNameW(stmt, "dup\U0001F600name");
            context.SetCursorNameW(stmt2, "dup\U0001F600name", match: ["return", "sql_state"]);
        }),
        new("set_cursor_name_w_executed_cursor", 5, "flex", "dm", context =>
        {
            // An executed, un-fetched cursor is not settable (24000, DM-screened).
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectCustomerIds);
            context.SetCursorNameW(stmt, "w_cursor_executed", match: ["return", "sql_state"]);
        }),
        new("set_cursor_name_w_after_fetch", 5, "flex", "dm", context =>
        {
            // A positioned cursor is not settable (24000, DM-screened).
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectCustomerIds);
            context.Fetch(stmt);
            context.SetCursorNameW(stmt, "w_cursor_positioned", match: ["return", "sql_state"]);
        }),
        new("set_cursor_name_w_empty", 5, "flex", "dm", context =>
        {
            // A zero-length wide name is 34000 (DM-screened), distinct from a
            // null pointer.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.SetCursorNameW(stmt, string.Empty, match: ["return", "sql_state"]);
        }),
        new("set_cursor_name_w_null_name", 5, "flex", "dm", context =>
        {
            // A null CursorName pointer is HY009 (DM-screened).
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.SetCursorNameW(stmt, null, nullPointer: true, match: ["return", "sql_state"]);
        }),
        new("set_cursor_name_w_negative_length", 5, "flex", "dm", context =>
        {
            // A negative NameLength other than SQL_NTS is HY090 (DM-screened).
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.SetCursorNameW(stmt, "w_negative_length", nameLength: -4, match: ["return", "sql_state"]);
        }),
        new("set_cursor_name_w_null_handle", 5, "flex", "dm", context =>
        {
            // The Driver Manager screens a null statement handle.
            context.SetCursorNameW(IntPtr.Zero, "w_null_handle", match: ["return"]);
        }),
        new("set_cursor_name_w_after_free", 5, "flex", "dm", context =>
        {
            // The Driver Manager rejects a stale statement handle.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.FreeHandle(Odbc.SQL_HANDLE_STMT, stmt);
            context.SetCursorNameW(stmt, "w_after_free", match: ["return"]);
        }),
        new("set_cursor_name_quoted_case_variant", 5, "flex", "portable", context =>
        {
            // A quoted identifier is case-sensitive (reference): capture whether
            // two quoted names differing only in case collide.
            (_, IntPtr dbc, IntPtr stmt) = SetupWithStatement(context);
            IntPtr stmt2 = context.AllocExtraStmt(dbc);
            context.SetCursorName(stmt, "\"Foo\"");
            context.SetCursorName(stmt2, "\"foo\"", match: ["return", "sql_state"]);
        }),
        new("set_cursor_name_quoted_vs_bare", 5, "flex", "portable", context =>
        {
            // A quoted name and the same text as a bare identifier: capture
            // whether the quoted form shares the bare identifier's namespace.
            (_, IntPtr dbc, IntPtr stmt) = SetupWithStatement(context);
            IntPtr stmt2 = context.AllocExtraStmt(dbc);
            context.SetCursorName(stmt, "\"Foo\"");
            context.SetCursorName(stmt2, "Foo", match: ["return"]);
        }),
        new("set_cursor_name_quoted_duplicate", 5, "flex", "portable", context =>
        {
            // Identical quoted names are still the same name (duplicate).
            (_, IntPtr dbc, IntPtr stmt) = SetupWithStatement(context);
            IntPtr stmt2 = context.AllocExtraStmt(dbc);
            context.SetCursorName(stmt, "\"Foo\"");
            context.SetCursorName(stmt2, "\"Foo\"", match: ["return", "sql_state"]);
        }),
        new("set_cursor_name_quoted_space", 5, "flex", "portable", context =>
        {
            // A quoted name may contain a character a bare identifier cannot
            // (a blank).
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.SetCursorName(stmt, "\"cursor name\"");
        }),
        new("set_cursor_name_w_quoted_case_variant", 5, "flex", "portable", context =>
        {
            // The wide entrypoint mirrors the quoted case-sensitivity rule.
            (_, IntPtr dbc, IntPtr stmt) = SetupWithStatement(context);
            IntPtr stmt2 = context.AllocExtraStmt(dbc);
            context.SetCursorNameW(stmt, "\"Foo\"");
            context.SetCursorNameW(stmt2, "\"foo\"", match: ["return", "sql_state"]);
        }),
        new("get_cursor_name_w_after_set", 5, "flex", "portable", context =>
        {
            // A wide name set with SQLSetCursorNameW (SQL_NTS) reads back
            // unchanged, with the untruncated length in SQLWCHAR units.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.SetCursorNameW(stmt, "read_back_name");
            context.GetCursorNameW(stmt);
        }),
        new("get_cursor_name_w_after_rename", 5, "flex", "portable", context =>
        {
            // Renaming replaces the wide name, so the read-back is the second.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.SetCursorNameW(stmt, "first_name");
            context.SetCursorNameW(stmt, "second_name");
            context.GetCursorNameW(stmt);
        }),
        new("get_cursor_name_w_prepared_after_set", 5, "flex", "portable", context =>
        {
            // The wide name survives SQLPrepare and reads back on it.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.SetCursorNameW(stmt, "prepared_name");
            context.Prepare(stmt, SelectCustomerIds);
            context.GetCursorNameW(stmt);
        }),
        new("get_cursor_name_w_after_execute", 5, "flex", "portable", context =>
        {
            // ODBC 3.x always returns a name, including with an open unfetched
            // cursor (no HY015).
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.SetCursorNameW(stmt, "executed_name");
            context.ExecDirect(stmt, SelectCustomerIds);
            context.GetCursorNameW(stmt);
        }),
        new("get_cursor_name_w_after_fetch", 5, "flex", "portable", context =>
        {
            // A positioned cursor still reports its wide name.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.SetCursorNameW(stmt, "fetched_name");
            context.ExecDirect(stmt, SelectCustomerIds);
            context.Fetch(stmt);
            context.GetCursorNameW(stmt);
        }),
        new("get_cursor_name_w_after_close_cursor", 5, "flex", "portable", context =>
        {
            // SQLCloseCursor leaves the wide name set.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.SetCursorNameW(stmt, "closed_name");
            context.ExecDirect(stmt, SelectCustomerIds);
            context.Fetch(stmt);
            context.CloseCursor(stmt);
            context.GetCursorNameW(stmt);
        }),
        new("get_cursor_name_w_after_free_stmt_close", 5, "flex", "portable", context =>
        {
            // SQLFreeStmt(SQL_CLOSE) also leaves the wide name set.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.SetCursorNameW(stmt, "free_close_name");
            context.ExecDirect(stmt, SelectCustomerIds);
            context.Fetch(stmt);
            context.FreeStmt(stmt, Odbc.SQL_CLOSE);
            context.GetCursorNameW(stmt);
        }),
        new("get_cursor_name_w_truncated", 5, "flex", "portable", context =>
        {
            // BufferLength 4 keeps three SQLWCHAR units plus the NUL, warns
            // 01004, and still reports the full unit length.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.SetCursorNameW(stmt, "read_back_name");
            context.GetCursorNameW(stmt, bufferLength: 4, match: ["return", "sql_state", "result"]);
        }),
        new("get_cursor_name_w_buffer_length_one", 5, "flex", "portable", context =>
        {
            // The smallest non-empty buffer holds only the NUL unit.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.SetCursorNameW(stmt, "read_back_name");
            context.GetCursorNameW(stmt, bufferLength: 1, match: ["return", "sql_state", "result"]);
        }),
        new("get_cursor_name_w_exact_fit", 5, "flex", "portable", context =>
        {
            // BufferLength = unit length + NUL is not a truncation.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.SetCursorNameW(stmt, "read_back_name");
            context.GetCursorNameW(stmt, bufferLength: 15);
        }),
        new("get_cursor_name_w_zero_buffer_length", 5, "flex", "portable", context =>
        {
            // BufferLength 0: no unit fits, but the length is still reported.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.SetCursorNameW(stmt, "read_back_name");
            context.GetCursorNameW(stmt, bufferLength: 0, match: ["return", "sql_state", "result"]);
        }),
        new("get_cursor_name_w_null_buffer", 5, "flex", "portable", context =>
        {
            // A null CursorName returns the length but no text (reference).
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.SetCursorNameW(stmt, "read_back_name");
            context.GetCursorNameW(stmt, nullCursorName: true);
        }),
        new("get_cursor_name_w_default_allocated", 5, "flex", "portable", context =>
        {
            // With no SQLSetCursorNameW the driver generates a SQL_CUR name.
            // The exact text is driver-specific and unstable across captures,
            // so it is not recorded and only the return is matched.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetCursorNameW(stmt, recordResult: false, match: ["return"]);
        }),
        new("get_cursor_name_w_default_prepared", 5, "flex", "portable", context =>
        {
            // A prepared statement with no set name also returns a generated
            // default; the text is driver-specific and unstable.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.Prepare(stmt, SelectCustomerIds);
            context.GetCursorNameW(stmt, recordResult: false, match: ["return"]);
        }),
        new("get_cursor_name_w_default_after_execute", 5, "flex", "portable", context =>
        {
            // A name is generated on execution; the read-back still succeeds
            // with an open cursor. The text is driver-specific and unstable.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectCustomerIds);
            context.GetCursorNameW(stmt, recordResult: false, match: ["return"]);
        }),
        new("get_cursor_name_w_after_disconnect", 5, "flex", "portable", context =>
        {
            // ADR 0045 D1: SQLDisconnect invalidates the connection's live statements.
            (_, IntPtr dbc, IntPtr stmt) = SetupWithStatement(context);
            context.SetCursorNameW(stmt, "disconnect_name");
            context.Disconnect(dbc);
            context.GetCursorNameW(stmt, match: ["return", "sql_state"]);
        }),
        new("get_cursor_name_w_truncated_surrogate_pair", 5, "flex", "portable", context =>
        {
            // "ab😀cd" is six SQLWCHAR units. BufferLength 4 leaves room for
            // three units plus the NUL, exactly splitting the surrogate pair
            // straddling units 3-4. The captured driver splits the pair and
            // the host mirrors that unit-boundary truncation.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.SetCursorNameW(stmt, "ab\U0001F600cd");
            context.GetCursorNameW(stmt, bufferLength: 4, match: ["return", "sql_state", "result"]);
        }),
        new("get_cursor_name_w_non_ascii_round_trip", 5, "flex", "portable", context =>
        {
            // A BMP name with non-ASCII units reads back unchanged, proving
            // the buffer is UTF-16LE and the lengths count units, not bytes.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.SetCursorNameW(stmt, "é_wïde");
            context.GetCursorNameW(stmt, bufferLength: 7);
        }),
        new("get_cursor_name_w_non_ascii_truncated", 5, "flex", "portable", context =>
        {
            // "é_wïde" is six SQLWCHAR units but twelve UTF-16 bytes.
            // BufferLength 3 keeps two units plus the NUL, proving the buffer
            // is measured in units, not bytes.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.SetCursorNameW(stmt, "é_wïde");
            context.GetCursorNameW(stmt, bufferLength: 3, match: ["return", "sql_state", "result"]);
        }),
        new("get_cursor_name_w_non_bmp_round_trip", 5, "flex", "portable", context =>
        {
            // A surrogate pair survives an exact-fit read: six units + NUL.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.SetCursorNameW(stmt, "ab\U0001F600cd");
            context.GetCursorNameW(stmt, bufferLength: 7);
        }),
        new("get_cursor_name_w_null_handle", 5, "flex", "dm", context =>
        {
            // The Driver Manager screens a null statement handle.
            context.GetCursorNameW(IntPtr.Zero, match: ["return"]);
        }),
        new("get_cursor_name_w_after_free", 5, "flex", "dm", context =>
        {
            // The Driver Manager rejects a stale statement handle.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.FreeHandle(Odbc.SQL_HANDLE_STMT, stmt);
            context.GetCursorNameW(stmt, match: ["return"]);
        }),
        new("get_cursor_name_w_negative_buffer_length", 5, "flex", "dm", context =>
        {
            // The reference assigns a negative BufferLength to HY090 (DM).
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.SetCursorNameW(stmt, "read_back_name");
            context.GetCursorNameW(stmt, bufferLength: -1, match: ["return", "sql_state"]);
        }),
        new("get_cursor_name_w_sql_nts_buffer_length", 5, "flex", "dm", context =>
        {
            // SQL_NTS (-3) is a named negative BufferLength; capture whether
            // the Driver Manager screens it as HY090.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.SetCursorNameW(stmt, "read_back_name");
            context.GetCursorNameW(stmt, bufferLength: Odbc.SQL_NTS, match: ["return", "sql_state"]);
        }),
        new("concurrency_limit_second_statement_busy", 5, "flex", "portable", context =>
        {
            // ADR 0045 D17: SQL_MAX_CONCURRENT_ACTIVITIES is 1, so a second statement
            // cannot execute while the first has results pending. Freeing the
            // first statement sends free_stmt to the sidecar and releases the
            // connection; the close scenarios below cover the cursor-release
            // paths.
            (_, IntPtr dbc, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectCustomerIds);
            IntPtr stmt2 = context.AllocExtraStmt(dbc);
            context.ExecDirect(stmt2, SelectCustomerIds, match: ["return", "sql_state"], handle: "stmt2");
            context.FreeHandle(Odbc.SQL_HANDLE_STMT, stmt);
            context.ExecDirect(stmt2, SelectCustomerIds, handle: "stmt2");
        }),
        new("concurrency_limit_close_cursor_releases", 5, "flex", "portable", context =>
        {
            // ADR 0045 D17: closing the cursor releases the connection's active-statement
            // slot, so a second statement can execute after SQLCloseCursor
            // instead of only after SQLFreeHandle(SQL_HANDLE_STMT).
            (_, IntPtr dbc, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectCustomerIds);
            IntPtr stmt2 = context.AllocExtraStmt(dbc);
            context.ExecDirect(stmt2, SelectCustomerIds, match: ["return", "sql_state"], handle: "stmt2");
            context.CloseCursor(stmt, ["return"]);
            context.ExecDirect(stmt2, SelectCustomerIds, handle: "stmt2");
        }),
        new("concurrency_limit_free_stmt_close_releases", 5, "flex", "portable", context =>
        {
            // The same release through SQLFreeStmt(SQL_CLOSE): it closes the
            // cursor and discards pending results, releasing the slot.
            (_, IntPtr dbc, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectCustomerIds);
            IntPtr stmt2 = context.AllocExtraStmt(dbc);
            context.ExecDirect(stmt2, SelectCustomerIds, match: ["return", "sql_state"], handle: "stmt2");
            context.FreeStmt(stmt, Odbc.SQL_CLOSE, ["return"]);
            context.ExecDirect(stmt2, SelectCustomerIds, handle: "stmt2");
        }),
        // SQLMoreResults: a two-result-set batch, direct and prepared. The
        // second SELECT has different column metadata (three columns) and a
        // different row count (three rows) from the first.
        new("more_results_direct_two_result_sets", 2, "flex", "portable", context =>
        {
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, MoreResultsTwoSelects);
            context.NumResultCols(stmt, out _);
            context.DescribeCol(stmt, 1, out _);
            context.Fetch(stmt);
            context.GetData(stmt, 1, Odbc.SQL_C_CHAR, 64, ["return", "result"]);
            context.RowCount(stmt, out _);
            context.MoreResults(stmt);
            context.NumResultCols(stmt, out _);
            context.DescribeCol(stmt, 1, out _);
            context.Fetch(stmt);
            context.GetData(stmt, 1, Odbc.SQL_C_CHAR, 64, ["return", "result"]);
            context.RowCount(stmt, out _);
            context.MoreResults(stmt);
            context.MoreResults(stmt);
        }),
        new("more_results_prepared_two_result_sets", 2, "flex", "portable", context =>
        {
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.Prepare(stmt, MoreResultsTwoSelects);
            context.Execute(stmt);
            context.NumResultCols(stmt, out _);
            context.DescribeCol(stmt, 1, out _);
            context.Fetch(stmt);
            context.GetData(stmt, 1, Odbc.SQL_C_CHAR, 64, ["return", "result"]);
            context.RowCount(stmt, out _);
            context.MoreResults(stmt);
            context.NumResultCols(stmt, out _);
            context.DescribeCol(stmt, 1, out _);
            context.Fetch(stmt);
            context.GetData(stmt, 1, Odbc.SQL_C_CHAR, 64, ["return", "result"]);
            context.RowCount(stmt, out _);
            context.MoreResults(stmt);
            context.MoreResults(stmt);
        }),
        // Advancing discards the current result set even with unfetched rows.
        new("more_results_direct_discards_unfetched_set", 2, "flex", "portable", context =>
        {
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, MoreResultsTwoSelects);
            context.MoreResults(stmt);
            context.NumResultCols(stmt, out _);
            context.DescribeCol(stmt, 3, out _);
            context.Fetch(stmt);
            context.GetData(stmt, 1, Odbc.SQL_C_CHAR, 64, ["return", "result"]);
            context.MoreResults(stmt);
        }),
        new("more_results_prepared_discards_unfetched_set", 2, "flex", "portable", context =>
        {
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.Prepare(stmt, MoreResultsTwoSelects);
            context.Execute(stmt);
            context.MoreResults(stmt);
            context.NumResultCols(stmt, out _);
            context.DescribeCol(stmt, 3, out _);
            context.Fetch(stmt);
            context.GetData(stmt, 1, Odbc.SQL_C_CHAR, 64, ["return", "result"]);
            context.MoreResults(stmt);
        }),
        // A row-count-only intermediate DML result is stepped over; SQLRowCount
        // reports its affected-row count before the next result set.
        new("more_results_direct_row_count_only_intermediate", 2, "flex", "portable", context =>
        {
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, MoreResultsDmlBetweenSelects);
            context.NumResultCols(stmt, out _);
            context.MoreResults(stmt);
            context.NumResultCols(stmt, out _);
            context.RowCount(stmt, out _);
            context.MoreResults(stmt);
            context.NumResultCols(stmt, out _);
            context.Fetch(stmt);
            context.MoreResults(stmt);
        }),
        // A searched DML in a batch that affects no rows: SQLMoreResults returns
        // SQL_SUCCESS (not SQL_NO_DATA) when it steps onto that result.
        new("more_results_zero_row_searched_dml", 2, "flex", "portable", context =>
        {
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, MoreResultsZeroRowDmlBetweenSelects);
            context.NumResultCols(stmt, out _);
            context.MoreResults(stmt);
            context.NumResultCols(stmt, out _);
            context.RowCount(stmt, out _, ["return", "sql_state"]);
            context.MoreResults(stmt);
            context.NumResultCols(stmt, out _);
            context.Fetch(stmt);
            context.MoreResults(stmt);
        }),
        new("more_results_last_and_repeat_no_data", 2, "flex", "portable", context =>
        {
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, MoreResultsTwoSelects);
            context.MoreResults(stmt);
            context.MoreResults(stmt);
            context.MoreResults(stmt);
        }),
        // SQLCloseCursor and SQLFreeStmt(SQL_CLOSE) discard every remaining
        // result set; the statement is re-executable afterwards.
        new("more_results_close_cursor_discards_prepared", 2, "flex", "portable", context =>
        {
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.Prepare(stmt, MoreResultsTwoSelects);
            context.Execute(stmt);
            context.NumResultCols(stmt, out _);
            context.CloseCursor(stmt);
            context.Execute(stmt);
            context.NumResultCols(stmt, out _);
            context.Fetch(stmt);
            context.MoreResults(stmt);
            context.NumResultCols(stmt, out _);
            context.MoreResults(stmt);
        }),
        new("more_results_free_stmt_close_discards_prepared", 2, "flex", "portable", context =>
        {
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.Prepare(stmt, MoreResultsTwoSelects);
            context.Execute(stmt);
            context.NumResultCols(stmt, out _);
            context.FreeStmt(stmt, Odbc.SQL_CLOSE);
            context.Execute(stmt);
            context.NumResultCols(stmt, out _);
            context.Fetch(stmt);
            context.MoreResults(stmt);
            context.NumResultCols(stmt, out _);
            context.MoreResults(stmt);
        }),
        new("more_results_close_cursor_discards_direct", 2, "flex", "portable", context =>
        {
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, MoreResultsTwoSelects);
            context.NumResultCols(stmt, out _);
            context.CloseCursor(stmt);
            context.ExecDirect(stmt, MoreResultsTwoSelects);
            context.NumResultCols(stmt, out _);
            context.Fetch(stmt);
            context.MoreResults(stmt);
            context.NumResultCols(stmt, out _);
            context.MoreResults(stmt);
        }),
        new("more_results_free_stmt_close_discards_direct", 2, "flex", "portable", context =>
        {
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, MoreResultsTwoSelects);
            context.NumResultCols(stmt, out _);
            context.FreeStmt(stmt, Odbc.SQL_CLOSE);
            context.ExecDirect(stmt, MoreResultsTwoSelects);
            context.NumResultCols(stmt, out _);
            context.Fetch(stmt);
            context.MoreResults(stmt);
            context.NumResultCols(stmt, out _);
            context.MoreResults(stmt);
        }),
        // Statement-state errors.
        new("more_results_idle_statement", 2, "flex", "portable", context =>
        {
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.MoreResults(stmt);
        }),
        new("more_results_prepared_not_executed", 2, "flex", "portable", context =>
        {
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.Prepare(stmt, MoreResultsTwoSelects);
            context.MoreResults(stmt);
        }),
        new("more_results_after_close_cursor_no_cursor", 2, "flex", "portable", context =>
        {
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, MoreResultsTwoSelects);
            context.CloseCursor(stmt);
            context.MoreResults(stmt);
        }),
        // Advancing to the second set leaves the cursor open, so a second
        // SQLExecute is refused before it can replace the batch.
        new("more_results_execute_open_cursor", 2, "flex", "portable", context =>
        {
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.Prepare(stmt, MoreResultsTwoSelects);
            context.Execute(stmt);
            context.MoreResults(stmt);
            context.Execute(stmt);
            context.CloseCursor(stmt);
        }),
        // SQLParamData / SQLPutData data-at-execution input parameters (Phase
        // 3). SQLExecDirect/SQLExecute returns SQL_NEED_DATA without sending a
        // request; SQLParamData returns the next parameter's bind token in
        // ascending parameter order, SQLPutData supplies the chunks, and the
        // call after the last chunk performs the execution. The captured
        // returns and SQLSTATEs follow the reference; the insert scenario
        // verifies the server-stored value and is capture-only.
        new("param_data_length_known_multi_chunk", 3, "flex", "portable", context =>
        {
            // SQL_LEN_DATA_AT_EXEC(2) with two one-byte chunks. The final
            // SQLParamData assembles "01", executes, and returns SQL_SUCCESS.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.BindParameter(
                stmt, 1, Odbc.SQL_C_CHAR, Odbc.SQL_LONGVARCHAR, 2, 0,
                ["return"],
                indicatorValue: Odbc.SQL_LEN_DATA_AT_EXEC(2),
                bufferLength: 0,
                valueToken: 1);
            context.ExecDirect(stmt, ParamDataSelect, match: ["return"]);
            context.ParamData(stmt, match: ["return", "result"]);
            context.PutData(stmt, "0", match: ["return"]);
            context.PutData(stmt, "1", match: ["return"]);
            context.ParamData(stmt, match: ["return"]);
        }),
        new("param_data_unknown_length", 3, "flex", "portable", context =>
        {
            // SQL_DATA_AT_EXEC leaves the total length unknown; SQL_NTS chunk
            // lengths are used and the final SQLParamData executes.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.BindParameter(
                stmt, 1, Odbc.SQL_C_CHAR, Odbc.SQL_VARCHAR, 10, 0,
                ["return"],
                indicatorValue: Odbc.SQL_DATA_AT_EXEC,
                bufferLength: 0,
                valueToken: 1);
            context.ExecDirect(stmt, ParamDataSelect, match: ["return"]);
            context.ParamData(stmt, match: ["return", "result"]);
            context.PutData(stmt, "2", strLenOrInd: Odbc.SQL_NTS, match: ["return"]);
            context.ParamData(stmt, match: ["return"]);
        }),
        new("param_data_two_parameters_order", 3, "flex", "portable", context =>
        {
            // Two data-at-execution parameters: SQLParamData returns the first
            // parameter's token, then the second's, in ascending number order.
            // Each is one chunk; the third SQLParamData executes.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.BindParameter(
                stmt, 1, Odbc.SQL_C_CHAR, Odbc.SQL_VARCHAR, 10, 0,
                ["return"],
                indicatorValue: Odbc.SQL_DATA_AT_EXEC,
                bufferLength: 0,
                valueToken: 11);
            context.BindParameter(
                stmt, 2, Odbc.SQL_C_CHAR, Odbc.SQL_VARCHAR, 10, 0,
                ["return"],
                indicatorValue: Odbc.SQL_DATA_AT_EXEC,
                bufferLength: 0,
                valueToken: 22);
            context.ExecDirect(stmt, ParamDataTwoParameterSelect, match: ["return"]);
            context.ParamData(stmt, match: ["return", "result"]);
            context.PutData(stmt, "1", match: ["return"]);
            context.ParamData(stmt, match: ["return", "result"]);
            context.PutData(stmt, "2", match: ["return"]);
            context.ParamData(stmt, match: ["return"]);
        }),
        new("param_data_prepared_path", 3, "flex", "portable", context =>
        {
            // SQLPrepare then SQLExecute enters SQL_NEED_DATA exactly like the
            // direct path; the final SQLParamData returns the execution code.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.BindParameter(
                stmt, 1, Odbc.SQL_C_CHAR, Odbc.SQL_VARCHAR, 10, 0,
                ["return"],
                indicatorValue: Odbc.SQL_DATA_AT_EXEC,
                bufferLength: 0,
                valueToken: 1);
            context.Prepare(stmt, ParamDataSelect, match: ["return"]);
            context.Execute(stmt, match: ["return"]);
            context.ParamData(stmt, match: ["return", "result"]);
            context.PutData(stmt, "3", match: ["return"]);
            context.ParamData(stmt, match: ["return"]);
        }),
        new("param_data_null_value_ptr", 3, "flex", "dm", context =>
        {
            // The reference page's SQLSTATE table omits a null ValuePtrPtr;
            // the general argument rule makes a required output pointer null an
            // error. The capture goes through the Driver Manager and returns
            // SQL_NEED_DATA instead, so this is a flex/dm reference gap
            // (docs/tracking/items/), not a host expectation.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.BindParameter(
                stmt, 1, Odbc.SQL_C_CHAR, Odbc.SQL_VARCHAR, 10, 0,
                ["return"],
                indicatorValue: Odbc.SQL_DATA_AT_EXEC,
                bufferLength: 0,
                valueToken: 1);
            context.ExecDirect(stmt, ParamDataSelect, match: ["return"]);
            context.ParamDataNullOutput(stmt);
        }),
        new("param_data_zero_row_searched_dml", 3, "flex", "portable", context =>
        {
            // The searched UPDATE compares the data-at-execution value to 0, so
            // a value of 1 affects no rows; the final SQLParamData returns
            // SQL_NO_DATA rather than SQL_SUCCESS.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.BindParameter(
                stmt, 1, Odbc.SQL_C_SLONG, Odbc.SQL_INTEGER, 10, 0,
                ["return"],
                indicatorValue: Odbc.SQL_DATA_AT_EXEC,
                bufferLength: 0,
                valueToken: 1);
            context.ExecDirect(stmt, ParamDataZeroRowUpdate, match: ["return"]);
            context.ParamData(stmt, match: ["return", "result"]);
            context.PutDataInteger(stmt, 1, match: ["return"]);
            context.ParamData(stmt);
        }),
        new("param_data_wrong_state", 3, "flex", "portable", context =>
        {
            // No preceding execute returned SQL_NEED_DATA, so SQLParamData is
            // a function sequence error (HY010).
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ParamData(stmt);
        }),
        new("put_data_null_value", 3, "flex", "portable", context =>
        {
            // SQLPutData with SQL_NULL_DATA supplies a NULL parameter value.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.BindParameter(
                stmt, 1, Odbc.SQL_C_CHAR, Odbc.SQL_VARCHAR, 10, 0,
                ["return"],
                indicatorValue: Odbc.SQL_DATA_AT_EXEC,
                bufferLength: 0,
                valueToken: 1);
            context.ExecDirect(stmt, ParamDataSelect, match: ["return"]);
            context.ParamData(stmt, match: ["return", "result"]);
            context.PutData(stmt, string.Empty, nullData: true, match: ["return"]);
            context.ParamData(stmt, match: ["return"]);
        }),
        new("put_data_negative_length", 3, "flex", "portable", context =>
        {
            // A negative StrLen_or_Ind other than SQL_NTS or SQL_NULL_DATA is
            // HY090 (not DM; the reference assigns the check to the driver).
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.BindParameter(
                stmt, 1, Odbc.SQL_C_CHAR, Odbc.SQL_VARCHAR, 10, 0,
                ["return"],
                indicatorValue: Odbc.SQL_DATA_AT_EXEC,
                bufferLength: 0,
                valueToken: 1);
            context.ExecDirect(stmt, ParamDataSelect, match: ["return"]);
            context.ParamData(stmt, match: ["return", "result"]);
            context.PutData(stmt, "x", strLenOrInd: -7);
        }),
        new("put_data_null_data_ptr", 3, "flex", "dm", context =>
        {
            // A null DataPtr with a non-null, non-SQL_NULL_DATA length is the
            // reference's HY009 (DM).
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.BindParameter(
                stmt, 1, Odbc.SQL_C_CHAR, Odbc.SQL_VARCHAR, 10, 0,
                ["return"],
                indicatorValue: Odbc.SQL_DATA_AT_EXEC,
                bufferLength: 0,
                valueToken: 1);
            context.ExecDirect(stmt, ParamDataSelect, match: ["return"]);
            context.ParamData(stmt, match: ["return", "result"]);
            context.PutDataNullPointer(stmt, 1);
        }),
        new("put_data_multiple_non_character", 3, "flex", "portable", context =>
        {
            // Multiple SQLPutData calls are allowed only for character or
            // binary C data; a second call for a fixed-width SQL_C_SLONG
            // parameter is HY019.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.BindParameter(
                stmt, 1, Odbc.SQL_C_SLONG, Odbc.SQL_INTEGER, 10, 0,
                ["return"],
                indicatorValue: Odbc.SQL_DATA_AT_EXEC,
                bufferLength: 0,
                valueToken: 1);
            context.ExecDirect(stmt, ParamDataZeroRowUpdate, match: ["return"]);
            context.ParamData(stmt, match: ["return", "result"]);
            context.PutDataInteger(stmt, 1, match: ["return"]);
            context.PutDataInteger(stmt, 2);
        }),
        new("put_data_null_then_data", 3, "flex", "portable", context =>
        {
            // More than one SQLPutData since SQL_NEED_DATA where one of them was
            // SQL_NULL_DATA is HY020 (attempt to concatenate a null value).
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.BindParameter(
                stmt, 1, Odbc.SQL_C_CHAR, Odbc.SQL_VARCHAR, 10, 0,
                ["return"],
                indicatorValue: Odbc.SQL_DATA_AT_EXEC,
                bufferLength: 0,
                valueToken: 1);
            context.ExecDirect(stmt, ParamDataSelect, match: ["return"]);
            context.ParamData(stmt, match: ["return", "result"]);
            context.PutData(stmt, string.Empty, nullData: true, match: ["return"]);
            context.PutData(stmt, "x", strLenOrInd: 1);
        }),
        new("put_data_wrong_state", 3, "flex", "portable", context =>
        {
            // No preceding SQLParamData or SQLPutData, so SQLPutData is a
            // function sequence error (HY010).
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.PutData(stmt, "x", strLenOrInd: 1);
        }),
        new("put_data_insert_multi_chunk_verified", 3, "capture-only", "server", context =>
        {
            // A chunked insert into a connection-scoped temp table, then a
            // SELECT that verifies the server stored the concatenated value.
            // The stored value is server state, so the scenario is
            // capture-only.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, ParamDataCreateTemp, match: ["return"]);
            context.BindParameter(
                stmt, 1, Odbc.SQL_C_CHAR, Odbc.SQL_LONGVARCHAR, 10, 0,
                ["return"],
                indicatorValue: Odbc.SQL_LEN_DATA_AT_EXEC(10),
                bufferLength: 0,
                valueToken: 1);
            context.ExecDirect(stmt, ParamDataInsertTemp, match: ["return"]);
            context.ParamData(stmt, match: ["return", "result"]);
            context.PutData(stmt, "abcdefgh", match: ["return"]);
            context.PutData(stmt, "ij", match: ["return"]);
            context.ParamData(stmt, match: ["return"]);
            context.ExecDirect(stmt, ParamDataSelectTemp, match: ["return"]);
            context.BindCol(stmt, 1, Odbc.SQL_C_CHAR, 64);
            context.Fetch(stmt, match: ["return", "result"]);
        }),
        new("get_cursor_name_ansi_multibyte_truncation", 5, "flex", "portable", context =>
        {
            // The capture manifest sets CP_ACP to UTF-8 (65001). A name with a
            // three-byte character read back into a 4-byte buffer leaves three
            // bytes for text, which straddles that character. The reference
            // counts BufferLength in characters (three fit); the driver's ANSI
            // ABI truncates at a whole-character byte boundary instead, so the
            // result is "ab" with NameLengthPtr 5 (the three characters) and
            // 01004.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.SetCursorName(stmt, "ab中cd");
            context.GetCursorName(stmt, bufferLength: 4, match: ["return", "sql_state", "result"]);
        }),
    ];

    // The data-at-execution probe statements. The SELECT substitutes the
    // assembled character value into a numeric comparison; the searched UPDATE
    // compares an integer data-at-execution value to 0, so a value of 1
    // affects no rows (the final SQLParamData is SQL_NO_DATA). The temp table
    // is connection-scoped and is created by the capture-only insert scenario.
    private const string ParamDataSelect =
        "select name from customers where cast(customer_id as varchar(10)) = cast(? as varchar(10))";
    private const string ParamDataTwoParameterSelect =
        "select name from customers where cast(customer_id as varchar(10)) in (?, ?)";
    private const string ParamDataZeroRowUpdate =
        "update customers set name = name where ? = 0";
    private const string ParamDataCreateTemp =
        "create table #param_data_temp (id int not null, name varchar(64) null)";
    private const string ParamDataInsertTemp =
        "insert into #param_data_temp (id, name) values (1, ?)";
    private const string ParamDataSelectTemp =
        "select name from #param_data_temp where id = 1";

    // A two-result-set batch: the second SELECT has different column metadata
    // (three columns) and a different row count (three rows) from the first.
    private const string MoreResultsTwoSelects =
        "select customer_id, name from customers where customer_id <= 2 order by customer_id; "
        + "select order_id, customer_id, revenue from orders where order_id <= 1003 order by order_id";

    // The same pair with a row-count-only DML result in between. The update
    // writes each name back to itself, so the fixture is unchanged.
    private const string MoreResultsDmlBetweenSelects =
        "select customer_id from customers where customer_id <= 2 order by customer_id; "
        + "update customers set name = name where customer_id <= 3; "
        + "select order_id from orders where order_id <= 1003 order by order_id";

    // A searched DML that affects no rows returns SQL_SUCCESS (not SQL_NO_DATA)
    // when SQLMoreResults steps onto it.
    private const string MoreResultsZeroRowDmlBetweenSelects =
        "select customer_id from customers where customer_id <= 2 order by customer_id; "
        + "update customers set name = name where 1 = 0; "
        + "select order_id from orders where order_id <= 1003 order by order_id";

    /// <summary>
    /// A deterministic ASCII cursor name of exactly <paramref name="length"/>
    /// characters, used to probe the driver-defined maximum.
    /// </summary>
    private static string CursorName(int length)
    {
        return "c" + new string('x', length - 1);
    }

    /// <summary>
    /// A cursor name of exactly <paramref name="length"/> non-ASCII BMP
    /// SQLWCHAR units (two UTF-16 bytes each), used to separate a unit maximum
    /// from a byte maximum.
    /// </summary>
    private static string NonAsciiCursorName(int length)
    {
        return new string('é', length);
    }

    /// <summary>
    /// A cursor name of exactly <paramref name="units"/> SQLWCHAR units ending
    /// in one non-BMP character (a surrogate pair, two units and one code
    /// point), used to separate a unit maximum from a code-point maximum.
    /// </summary>
    private static string NonBmpCursorName(int units)
    {
        return new string('x', units - 2) + "\U0001F600";
    }
}
