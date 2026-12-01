namespace SqlServerBaseline;

internal static partial class Scenarios
{
    // A well-formed select against an existing table that matches no rows, so
    // the result set is created but empty and the first fetch is past the end.
    private const string SelectNoCustomers =
        "select customer_id from customers where 1 = 0";

    internal static IReadOnlyList<ScenarioDefinition> Fetch { get; } =
    [
        new("fetch_until_end", 2, "flex", "portable", context =>
        {
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectCustomerIds);
            for (int index = 1; index <= 20; index++)
            {
                short rc = context.Fetch(stmt, $"fetch_{index}");
                if (rc != Odbc.SQL_SUCCESS && rc != Odbc.SQL_SUCCESS_WITH_INFO)
                {
                    break;
                }
            }
        }),
        new("fetch_before_execute", 2, "flex", "portable", context =>
        {
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.Prepare(stmt, SelectCustomerIds);
            context.Fetch(stmt);
        }),
        new("get_data_by_column", 2, "flex", "portable", context =>
        {
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectCustomerIds);
            context.Fetch(stmt);
            context.GetData(stmt, 1, Odbc.SQL_C_CHAR, 64, ["return"]);
        }),
        new("get_data_truncation", 2, "flex", "portable", context =>
        {
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectNames);
            context.Fetch(stmt);
            context.GetData(stmt, 1, Odbc.SQL_C_CHAR, 3);
            context.GetData(stmt, 1, Odbc.SQL_C_CHAR, 64, ["return"]);
        }),
        new("close_cursor_then_fetch", 2, "flex", "portable", context =>
        {
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectCustomerIds);
            context.Fetch(stmt);
            context.CloseCursor(stmt, ["return"]);
            context.Fetch(stmt);
        }),
        new("fetch_before_exec_direct", 2, "flex", "portable", context =>
        {
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.Fetch(stmt);
        }),
        new("fetch_empty_result_set", 2, "flex", "portable", context =>
        {
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectNoCustomers);
            context.Fetch(stmt);
        }),
        new("get_data_before_fetch", 2, "flex", "portable", context =>
        {
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectCustomerIds);
            context.GetData(stmt, 1, Odbc.SQL_C_CHAR, 64);
        }),
        new("get_data_null_value", 2, "flex", "portable", context =>
        {
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectNullableValue);
            context.Fetch(stmt);
            context.GetData(stmt, 1, Odbc.SQL_C_CHAR, 64, ["return", "result"]);
        }),
        new("get_data_invalid_column", 2, "flex", "portable", context =>
        {
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectCustomerIds);
            context.Fetch(stmt);
            context.GetData(stmt, 0, Odbc.SQL_C_CHAR, 64);
            context.GetData(stmt, 2, Odbc.SQL_C_CHAR, 64);
        }),
        new("get_data_no_data_after_read", 2, "flex", "portable", context =>
        {
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectCustomerIds);
            context.Fetch(stmt);
            context.GetData(stmt, 1, Odbc.SQL_C_CHAR, 64, ["return"]);
            context.GetData(stmt, 1, Odbc.SQL_C_CHAR, 64);
        }),
        new("get_data_buffer_length_zero", 2, "flex", "portable", context =>
        {
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectNames);
            context.Fetch(stmt);
            context.GetData(stmt, 1, Odbc.SQL_C_CHAR, 0);
        }),
    ];
}
