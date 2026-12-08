namespace SqlServerBaseline;

internal static partial class Scenarios
{
    // SQLGetFunctions (Phase 4, ANSI). The capture records what the SQL Server
    // driver and the Windows Driver Manager report. The values are
    // driver-specific and are never matched: the output is recorded for
    // reference only, and the host's table is pinned by a host-only
    // conformance test. The invalid-id, null-handle, and sequence-error paths
    // are Driver-Manager-screened and therefore reference-only (flex/dm).
    internal static IReadOnlyList<ScenarioDefinition> Functions { get; } =
    [
        new("get_functions_supported", 4, "flex", "portable", context =>
        {
            // A single function the SQL Server driver implements: SQLFetch
            // reports SQL_TRUE.
            (_, IntPtr dbc) = Setup(context);
            context.GetFunctions(dbc, Odbc.SQL_API_SQLFETCH);
        }),
        new("get_functions_unsupported", 4, "flex", "portable", context =>
        {
            // SQLCancelHandle (1550) is a valid ODBC 3.8 FunctionId. The SQL
            // Server driver does not advertise it (it is absent from the
            // captured ODBC3 bitmap), so the DM accepts the id and the driver
            // reports SQL_FALSE. The value is reference-only: the host exports
            // both SQLCancel and SQLCancelHandle, so the reference requires it
            // to answer SQL_TRUE, and the host-only test pins that.
            (_, IntPtr dbc) = Setup(context);
            context.GetFunctions(dbc, Odbc.SQL_API_SQLCANCELHANDLE);
        }),
        new("get_functions_invalid_id", 4, "flex", "dm", context =>
        {
            // 9999 is not an ODBC function (and is not the 0/999 array
            // selectors); the reference's HY095 applies and the Driver
            // Manager screens it.
            (_, IntPtr dbc) = Setup(context);
            context.GetFunctions(dbc, 9999, ["return", "sql_state"]);
        }),
        new("get_functions_odbc3_all", 4, "flex", "portable", context =>
        {
            // SQL_API_ODBC3_ALL_FUNCTIONS fills a
            // SQL_API_ODBC3_ALL_FUNCTIONS_SIZE (250-word, 4,000-bit) bitmap
            // indexed by FunctionId; the step records the supported symbols.
            (_, IntPtr dbc) = Setup(context);
            context.GetFunctions(dbc, Odbc.SQL_API_ODBC3_ALL_FUNCTIONS);
        }),
        new("get_functions_all", 4, "flex", "portable", context =>
        {
            // SQL_API_ALL_FUNCTIONS fills the ODBC 2.x 100-element array
            // indexed directly by FunctionId; the step records the supported
            // symbols.
            (_, IntPtr dbc) = Setup(context);
            context.GetFunctions(dbc, Odbc.SQL_API_ALL_FUNCTIONS);
        }),
        new("get_functions_before_connect", 4, "flex", "dm", context =>
        {
            // The reference's HY010 (DM) applies before SQLConnect /
            // SQLBrowseConnect / SQLDriverConnect.
            (_, IntPtr dbc) = Setup(context, connect: false);
            context.GetFunctions(dbc, Odbc.SQL_API_SQLFETCH, ["return", "sql_state"]);
        }),
        new("get_functions_after_disconnect", 4, "flex", "dm", context =>
        {
            // SQLDisconnect returns the connection to the allocated state, so
            // the before-connect rule applies again; capture the state.
            (_, IntPtr dbc) = Setup(context);
            context.Disconnect(dbc);
            context.GetFunctions(dbc, Odbc.SQL_API_SQLFETCH, ["return", "sql_state"]);
        }),
        new("get_functions_null_handle", 4, "flex", "dm", context =>
        {
            // The Driver Manager screens a null connection handle.
            context.GetFunctions(IntPtr.Zero, Odbc.SQL_API_SQLFETCH, ["return"]);
        }),
    ];
}
