namespace SqlServerBaseline;

internal static partial class Scenarios
{
    internal static IReadOnlyList<ScenarioDefinition> ConnectionLifecycle { get; } =
    [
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
    ];

    internal static IReadOnlyList<ScenarioDefinition> ConnectionTeardown { get; } =
    [
        new("free_dbc_with_live_stmt", 0, "flex", "portable", context =>
        {
            (_, IntPtr dbc, _) = SetupWithStatement(context);
            context.FreeHandle(Odbc.SQL_HANDLE_DBC, dbc, ["return", "sql_state"]);
        }),
    ];
}
