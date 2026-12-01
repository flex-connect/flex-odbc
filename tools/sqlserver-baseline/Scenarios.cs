namespace SqlServerBaseline;

/// <summary>
/// A named call sequence. The catalog is the only hand-authored part of the
/// capture: every expected value is whatever SQL Server returns when the
/// sequence runs.
/// </summary>
internal sealed record ScenarioDefinition(
    string Name,
    int Phase,
    string Replay,
    string Portability,
    Action<ScenarioContext> Run)
{
    internal ScenarioRecord Capture(string connectionString)
    {
        ScenarioContext context = new(connectionString);
        try
        {
            Run(context);
            return new ScenarioRecord
            {
                Name = Name,
                Phase = Phase,
                Replay = Replay,
                Portability = Portability,
                Steps = [.. context.Steps],
            };
        }
        catch (Exception ex)
        {
            throw new InvalidOperationException(
                $"scenario '{Name}' failed: {ex.Message}", ex);
        }
        finally
        {
            context.Cleanup();
        }
    }
}

internal static class Scenarios
{
    private const string SelectCustomers =
        "select customer_id, name from customers order by customer_id";
    private const string SelectCustomerIds =
        "select customer_id from customers order by customer_id";
    private const string SelectNames =
        "select name from customers order by customer_id";
    private const string SelectOrderRevenue =
        "select revenue from orders order by order_id";
    private const string SelectNullableValue =
        "select cast(null as int) as nullable_value";
    private const string SelectCountry =
        "select country from customers order by customer_id";
    private const string SelectCountryRevenue =
        "select c.country, sum(o.revenue) as revenue "
        + "from customers c join orders o on c.customer_id = o.customer_id "
        + "group by c.country order by c.country";
    private const string InvalidSql = "select * from missing_table";

    internal static IReadOnlyList<ScenarioDefinition> All { get; } =
    [
        // Existing environment and connection surface.
        new("set_env_attr_valid_odbc3", 0, "flex", "portable", context =>
        {
            IntPtr env = context.AllocEnv();
            context.SetEnvAttr(env, Odbc.SQL_ATTR_ODBC_VERSION, Odbc.SQL_OV_ODBC3);
        }),
        new("set_env_attr_invalid_attribute", 0, "flex", "portable", context =>
        {
            IntPtr env = context.AllocEnv();
            context.SetEnvAttr(env, 1234, Odbc.SQL_OV_ODBC3, "assert", ["return", "sql_state"]);
        }),
        new("set_env_attr_invalid_value", 0, "flex", "portable", context =>
        {
            IntPtr env = context.AllocEnv();
            context.SetEnvAttr(env, Odbc.SQL_ATTR_ODBC_VERSION, 99, "assert", ["return", "sql_state"]);
        }),
        new("set_env_attr_after_alloc_connect", 0, "flex", "portable", context =>
        {
            IntPtr env = context.AllocEnv();
            context.SetEnvAttr(env, Odbc.SQL_ATTR_ODBC_VERSION, Odbc.SQL_OV_ODBC3, "setup");
            context.AllocDbc(env);
            context.SetEnvAttr(env, Odbc.SQL_ATTR_ODBC_VERSION, Odbc.SQL_OV_ODBC3, "assert", ["return", "sql_state"]);
        }),
        new("connect_empty_connection_string", 0, "flex", "portable", context =>
        {
            (_, IntPtr dbc) = Setup(context, connect: false);
            context.ConnectEmpty(dbc);
        }),
        new("connect_reconnect", 0, "flex", "portable", context =>
        {
            (_, IntPtr dbc) = Setup(context);
            context.Connect(dbc, role: "assert", match: ["return", "sql_state"]);
        }),
        new("connect_truncated_output", 0, "flex", "portable", context =>
        {
            (_, IntPtr dbc) = Setup(context, connect: false);
            context.ConnectTruncated(dbc);
        }),
        new("disconnect_when_closed", 0, "flex", "portable", context =>
        {
            (_, IntPtr dbc) = Setup(context, connect: false);
            context.Disconnect(dbc);
        }),
        new("sqlconnect_empty_dsn", 0, "flex", "portable", context =>
        {
            (_, IntPtr dbc) = Setup(context, connect: false);
            context.SqlConnect(dbc, string.Empty);
        }),
        new("free_env_with_live_dbc", 0, "flex", "portable", context =>
        {
            IntPtr env = context.AllocEnv();
            context.SetEnvAttr(env, Odbc.SQL_ATTR_ODBC_VERSION, Odbc.SQL_OV_ODBC3, "setup");
            context.AllocDbc(env);
            context.FreeHandle(Odbc.SQL_HANDLE_ENV, env, ["return", "sql_state"]);
        }),
        new("free_dbc_with_live_stmt", 0, "flex", "portable", context =>
        {
            (_, IntPtr dbc, _) = SetupWithStatement(context);
            context.FreeHandle(Odbc.SQL_HANDLE_DBC, dbc, ["return", "sql_state"]);
        }),
        new("diag_rec_iteration", 0, "flex", "portable", context =>
        {
            IntPtr env = context.AllocEnv();
            context.SetEnvAttr(env, 1234, Odbc.SQL_OV_ODBC3, "assert", ["return", "sql_state"]);
            context.GetDiagRecord(Odbc.SQL_HANDLE_ENV, env, 0);
            context.GetDiagRecord(Odbc.SQL_HANDLE_ENV, env, 1);
            context.GetDiagRecord(Odbc.SQL_HANDLE_ENV, env, 2);
            context.GetDiagNumber(Odbc.SQL_HANDLE_ENV, env, out _);
        }),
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

        // Phase 0: statement spine.
        new("alloc_stmt_on_allocated_connection", 0, "flex", "portable", context =>
        {
            (_, IntPtr dbc) = Setup(context, connect: false);
            context.AllocStmt(dbc, "assert");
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

        // Phase 1: result metadata.
        new("num_result_cols_after_execute", 1, "flex", "portable", context =>
        {
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectCustomers);
            context.NumResultCols(stmt, out _);
        }),
        new("num_result_cols_country_revenue", 1, "flex", "portable", context =>
        {
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectCountryRevenue);
            context.NumResultCols(stmt, out _);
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

        // Phase 2: fetch path.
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
    ];

    private static (IntPtr Env, IntPtr Dbc) Setup(
        ScenarioContext context,
        bool connect = true)
    {
        IntPtr env = context.AllocEnv();
        context.SetEnvAttr(env, Odbc.SQL_ATTR_ODBC_VERSION, Odbc.SQL_OV_ODBC3, "setup");
        IntPtr dbc = context.AllocDbc(env);
        if (connect)
        {
            context.Connect(dbc, role: "setup");
        }
        return (env, dbc);
    }

    private static (IntPtr Env, IntPtr Dbc, IntPtr Stmt) SetupWithStatement(
        ScenarioContext context,
        bool connect = true)
    {
        (IntPtr env, IntPtr dbc) = Setup(context, connect);
        IntPtr stmt = context.AllocStmt(dbc, "setup");
        return (env, dbc, stmt);
    }
}
