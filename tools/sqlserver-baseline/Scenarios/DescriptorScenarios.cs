namespace SqlServerBaseline;

internal static partial class Scenarios
{
    internal static IReadOnlyList<ScenarioDefinition> Descriptor { get; } =
    [
        new("alloc_desc_on_connected_connection", 1, "flex","portable", context =>
        {
            // Explicit descriptors are connection-scoped and require an open
            // connection; allocation itself is the only observable behavior
            // until the field API lands.
            (_, IntPtr dbc) = Setup(context);
            context.AllocDesc(dbc, "assert", ["return"]);
        }),
        new("alloc_desc_on_allocated_connection", 1, "flex","portable", context =>
        {
            // The connection exists but is not open: 08003.
            (_, IntPtr dbc) = Setup(context, connect: false);
            context.AllocDesc(dbc, "assert", ["return", "sql_state"]);
        }),
        new("alloc_desc_after_disconnect", 1, "flex","portable", context =>
        {
            // SQLDisconnect leaves the connection handle allocated but closed,
            // so a later descriptor allocation is 08003 as well.
            (_, IntPtr dbc) = Setup(context);
            context.Disconnect(dbc);
            context.AllocDesc(dbc, "assert", ["return", "sql_state"]);
        }),
        new("alloc_desc_null_output", 1, "flex","dm", context =>
        {
            // The Driver Manager screens a null OutputHandlePtr (HY009).
            (_, IntPtr dbc) = Setup(context);
            context.AllocDescNullOutput(dbc);
        }),
        new("free_desc_handle", 1, "flex","portable", context =>
        {
            (_, IntPtr dbc) = Setup(context);
            IntPtr desc = context.AllocDesc(dbc);
            context.FreeHandle(Odbc.SQL_HANDLE_DESC, desc);
        }),
        new("free_desc_handle_twice", 1, "flex","dm", context =>
        {
            // The Driver Manager rejects the stale handle before the driver.
            (_, IntPtr dbc) = Setup(context);
            IntPtr desc = context.AllocDesc(dbc);
            context.FreeHandle(Odbc.SQL_HANDLE_DESC, desc);
            context.FreeHandle(Odbc.SQL_HANDLE_DESC, desc);
        }),
        new("free_dbc_with_live_desc", 1, "flex","portable", context =>
        {
            // A connection with a subsidiary descriptor cannot be freed: HY010.
            (_, IntPtr dbc) = Setup(context);
            context.AllocDesc(dbc);
            context.FreeHandle(Odbc.SQL_HANDLE_DBC, dbc, ["return", "sql_state"]);
        }),
        new("disconnect_with_live_desc", 1, "flex","portable", context =>
        {
            // SQLDisconnect drops the connection's descriptors. The dropped
            // handle must not be used afterwards (the reference says the Driver
            // Manager does not validate handles), so capture only the defined
            // behavior: disconnect succeeds while the descriptor is live.
            (_, IntPtr dbc) = Setup(context);
            context.AllocDesc(dbc);
            context.Disconnect(dbc);
        }),
        new("alloc_desc_from_env_parent", 1, "flex","dm", context =>
        {
            // SQL_HANDLE_DESC requires a connection handle as InputHandle; a
            // valid environment handle is rejected before the driver.
            IntPtr env = context.AllocEnv();
            context.SetEnvAttr(env, Odbc.SQL_ATTR_ODBC_VERSION, Odbc.SQL_OV_ODBC3, "setup");
            context.AllocDesc(
                env,
                "assert",
                ["return"],
                Odbc.SQL_HANDLE_ENV,
                "env");
        }),
        new("alloc_desc_from_null_parent", 1, "flex","dm", context =>
        {
            // A null InputHandle is rejected before the driver. (Passing a
            // freed connection handle is undefined per the reference and
            // access-violates in the Windows Driver Manager, so it cannot be
            // captured; see the descriptor test spec.)
            context.AllocDesc(
                IntPtr.Zero,
                "assert",
                ["return"],
                Odbc.SQL_HANDLE_DBC,
                "null");
        }),
    ];
}
