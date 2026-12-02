namespace SqlServerBaseline;

internal static partial class Scenarios
{
    // SQLGetInfo returns driver and data-source metadata. The captured values
    // are driver/back-end specific (the SQL Server driver's file name, version,
    // DBMS name, and version), so the scenarios assert only the return code --
    // and the SQLSTATE where the reference defines an error. The values are
    // recorded for reference only. The catalog appends this domain last so the
    // checked-in order stays insertion-only.
    internal static IReadOnlyList<ScenarioDefinition> Info { get; } =
    [
        new("get_info_driver_name", 4, "flex", "portable", context =>
        {
            // Character string: the driver file name (SQL_DRIVER_NAME).
            (_, IntPtr dbc) = Setup(context);
            context.GetInfo(dbc, Odbc.SQL_DRIVER_NAME, 256);
        }),
        new("get_info_driver_ver", 4, "flex", "portable", context =>
        {
            // Character string: the driver version, form ##.##.####.
            (_, IntPtr dbc) = Setup(context);
            context.GetInfo(dbc, Odbc.SQL_DRIVER_VER, 256);
        }),
        new("get_info_driver_odbc_ver", 4, "flex", "portable", context =>
        {
            // Character string: the ODBC version the driver supports. The
            // driver controls this value; the DM does not rewrite it.
            (_, IntPtr dbc) = Setup(context);
            context.GetInfo(dbc, Odbc.SQL_DRIVER_ODBC_VER, 256);
        }),
        new("get_info_dbms_name", 4, "flex", "portable", context =>
        {
            // Character string answered by the data source (sidecar).
            (_, IntPtr dbc) = Setup(context);
            context.GetInfo(dbc, Odbc.SQL_DBMS_NAME, 256);
        }),
        new("get_info_dbms_ver", 4, "flex", "portable", context =>
        {
            // Character string answered by the data source (sidecar).
            (_, IntPtr dbc) = Setup(context);
            context.GetInfo(dbc, Odbc.SQL_DBMS_VER, 256);
        }),
        new("get_info_getdata_extensions", 4, "flex", "portable", context =>
        {
            // SQLUINTEGER bitmask; BufferLength is ignored for numeric output.
            (_, IntPtr dbc) = Setup(context);
            context.GetInfo(dbc, Odbc.SQL_GETDATA_EXTENSIONS, sizeof(uint));
        }),
        new("get_info_max_concurrent_activities", 4, "flex", "portable", context =>
        {
            // SQLUSMALLINT per the reference. The host reports 1 (roadmap D17);
            // the captured value is recorded but not asserted.
            (_, IntPtr dbc) = Setup(context);
            context.GetInfo(
                dbc,
                Odbc.SQL_MAX_CONCURRENT_ACTIVITIES,
                sizeof(ushort),
                infoTypeName: "SQL_MAX_CONCURRENT_ACTIVITIES");
        }),
        new("get_info_active_statements", 4, "flex", "portable", context =>
        {
            // The ODBC 2.0 alias for SQL_MAX_CONCURRENT_ACTIVITIES. The rename
            // kept the value (both are InfoType 1), so this is the same driver
            // call; the scenario records the alias name it intends.
            (_, IntPtr dbc) = Setup(context);
            context.GetInfo(
                dbc,
                Odbc.SQL_ACTIVE_STATEMENTS,
                sizeof(ushort),
                infoTypeName: "SQL_ACTIVE_STATEMENTS");
        }),
        new("get_info_name_truncated", 4, "flex", "portable", context =>
        {
            // A four-byte character buffer keeps three bytes plus the
            // terminator and returns SQL_SUCCESS_WITH_INFO/01004 with the
            // untruncated length. Match the SQLSTATE as well as the return.
            (_, IntPtr dbc) = Setup(context);
            context.GetInfo(
                dbc,
                Odbc.SQL_DRIVER_NAME,
                4,
                match: ["return", "sql_state"]);
        }),
        new("get_info_buffer_length_zero", 4, "flex", "portable", context =>
        {
            // BufferLength 0 for a character InfoType: the capture shows
            // SQL_SUCCESS with no text and the available length. There is no
            // SQLSTATE, so only the return is asserted.
            (_, IntPtr dbc) = Setup(context);
            context.GetInfo(dbc, Odbc.SQL_DRIVER_NAME, 0);
        }),
        new("get_info_null_info_value", 4, "flex", "portable", context =>
        {
            // A null InfoValuePtr is reference-defined: no value is written,
            // but StringLengthPtr still receives the available length. The
            // result records only the length.
            (_, IntPtr dbc) = Setup(context);
            context.GetInfo(dbc, Odbc.SQL_DRIVER_NAME, 256, nullInfoValue: true);
        }),
        new("get_info_invalid_info_type", 4, "flex", "portable", context =>
        {
            // 9999 is an out-of-range, driver-specific value, so the reference's
            // HYC00 applies; the capture confirms SQL_ERROR/HYC00. The host
            // slice's planned HY096 path and this deviation are recorded in
            // docs/deferred.md and the test spec.
            (_, IntPtr dbc) = Setup(context);
            context.GetInfo(dbc, 9999, 256, match: ["return", "sql_state"]);
        }),
        new("get_info_before_connect", 4, "flex", "dm", context =>
        {
            // Every SQLGetInfo call except SQL_ODBC_VER requires an open
            // connection (reference 08003). The capture shows the Driver
            // Manager screens it ("[Microsoft][ODBC Driver Manager] Connection
            // not open"), so this is reference-only; direct-FFI callers still
            // get the host's 08003.
            (_, IntPtr dbc) = Setup(context, connect: false);
            context.GetInfo(
                dbc,
                Odbc.SQL_DRIVER_NAME,
                256,
                match: ["return", "sql_state"]);
        }),
        new("get_info_after_disconnect", 4, "flex", "dm", context =>
        {
            // SQLDisconnect returns the connection to the allocated state, so
            // the same open-connection rule applies to a later call; the Driver
            // Manager screens it with 08003.
            (_, IntPtr dbc) = Setup(context);
            context.Disconnect(dbc);
            context.GetInfo(
                dbc,
                Odbc.SQL_DRIVER_NAME,
                256,
                match: ["return", "sql_state"]);
        }),
        new("get_info_negative_buffer_length", 4, "flex", "dm", context =>
        {
            // The reference marks the negative-BufferLength HY090 (DM); the
            // capture confirms the Driver Manager returns it. Reference-only;
            // direct-FFI callers still get the host's HY090.
            (_, IntPtr dbc) = Setup(context);
            context.GetInfo(
                dbc,
                Odbc.SQL_DRIVER_NAME,
                -1,
                match: ["return", "sql_state"]);
        }),
        new("get_info_invalid_handle", 4, "flex", "dm", context =>
        {
            // The Driver Manager screens a null connection handle.
            context.GetInfo(IntPtr.Zero, Odbc.SQL_DRIVER_NAME, 256, match: ["return"]);
        }),
    ];
}
