namespace SqlServerBaseline;

internal static partial class Scenarios
{
    internal static IReadOnlyList<ScenarioDefinition> EnvironmentAttributes { get; } =
    [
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
    ];

    internal static IReadOnlyList<ScenarioDefinition> EnvironmentTeardown { get; } =
    [
        new("free_env_with_live_dbc", 0, "flex", "portable", context =>
        {
            IntPtr env = context.AllocEnv();
            context.SetEnvAttr(env, Odbc.SQL_ATTR_ODBC_VERSION, Odbc.SQL_OV_ODBC3, "setup");
            context.AllocDbc(env);
            context.FreeHandle(Odbc.SQL_HANDLE_ENV, env, ["return", "sql_state"]);
        }),
    ];

    internal static IReadOnlyList<ScenarioDefinition> EnvironmentDiagnostics { get; } =
    [
        new("diag_rec_iteration", 0, "flex", "portable", context =>
        {
            IntPtr env = context.AllocEnv();
            context.SetEnvAttr(env, 1234, Odbc.SQL_OV_ODBC3, "assert", ["return", "sql_state"]);
            context.GetDiagRecord(Odbc.SQL_HANDLE_ENV, env, 0);
            context.GetDiagRecord(Odbc.SQL_HANDLE_ENV, env, 1);
            context.GetDiagRecord(Odbc.SQL_HANDLE_ENV, env, 2);
            context.GetDiagNumber(Odbc.SQL_HANDLE_ENV, env, out _);
        }),
    ];
}
