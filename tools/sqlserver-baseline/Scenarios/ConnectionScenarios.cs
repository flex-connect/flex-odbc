namespace SqlServerBaseline;

internal static partial class Scenarios
{
    // A short ASCII statement so BufferLength math is unambiguous. SQLNativeSql
    // does not execute it, so no objects are needed.
    private const string NativeSqlText = "SELECT 1";
    private const string NativeSqlEscape =
        "SELECT { fn CONVERT (empid, SQL_SMALLINT) } FROM employee";

    // A supplementary character (a surrogate pair, two SQLWCHAR units) proves
    // the W form counts units rather than bytes. "SELECT '😀'" is 11 units.
    private const string NativeSqlNonBmpText = "SELECT '\U0001F600'";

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
        new("native_sql_passthrough", 5, "flex", "portable", context =>
        {
            // A plain statement is returned unchanged; the driver has no
            // translation to apply.
            (_, IntPtr dbc) = Setup(context);
            context.NativeSql(dbc, SelectCustomerIds, match: ["return", "result"]);
        }),
        new("native_sql_explicit_length_prefix", 5, "flex", "portable", context =>
        {
            // TextLength1 selects a prefix; the trailing comment is inert.
            (_, IntPtr dbc) = Setup(context);
            context.NativeSql(
                dbc,
                "SELECT 1 -- ignored",
                textLength: 8,
                match: ["return", "result"]);
        }),
        new("native_sql_explicit_length_zero", 5, "flex", "portable", context =>
        {
            // An explicit zero length carries an empty statement regardless of
            // the bytes present in the buffer.
            (_, IntPtr dbc) = Setup(context);
            context.NativeSql(
                dbc,
                NativeSqlText,
                textLength: 0,
                match: ["return", "result"]);
        }),
        new("native_sql_exact_fit", 5, "flex", "portable", context =>
        {
            // BufferLength exactly length + 1 returns the text with no warning.
            (_, IntPtr dbc) = Setup(context);
            context.NativeSql(dbc, NativeSqlText, bufferLength: 9, match: ["return", "result"]);
        }),
        new("native_sql_truncated", 5, "flex", "portable", context =>
        {
            // A too-small buffer keeps BufferLength - 1 bytes plus a
            // terminator and reports the untruncated length with 01004.
            (_, IntPtr dbc) = Setup(context);
            context.NativeSql(
                dbc,
                NativeSqlText,
                bufferLength: 4,
                match: ["return", "sql_state", "result"]);
        }),
        new("native_sql_zero_buffer_length", 5, "flex", "portable", context =>
        {
            // BufferLength 0 writes no text but still reports the length and
            // warns 01004.
            (_, IntPtr dbc) = Setup(context);
            context.NativeSql(
                dbc,
                NativeSqlText,
                bufferLength: 0,
                match: ["return", "sql_state", "result"]);
        }),
        new("native_sql_null_output", 5, "flex", "portable", context =>
        {
            // A null OutStatementText returns the untruncated length and no
            // text.
            (_, IntPtr dbc) = Setup(context);
            context.NativeSql(
                dbc,
                NativeSqlText,
                nullOutput: true,
                match: ["return", "result"]);
        }),
        new("native_sql_negative_buffer_length_null_output", 5, "flex", "portable", context =>
        {
            // The reference's HY090 applies only when OutStatementText is not
            // null, so a negative BufferLength with a null output succeeds.
            (_, IntPtr dbc) = Setup(context);
            context.NativeSql(
                dbc,
                NativeSqlText,
                bufferLength: -1,
                nullOutput: true,
                match: ["return", "result"]);
        }),
        new("native_sql_unconnected_connection", 5, "flex", "portable", context =>
        {
            // An allocated but unconnected DBC is 08003.
            (_, IntPtr dbc) = Setup(context, connect: false);
            context.NativeSql(dbc, NativeSqlText, match: ["return", "sql_state"]);
        }),
        new("native_sql_after_disconnect", 5, "flex", "portable", context =>
        {
            // Disconnect leaves the DBC allocated but not connected: 08003.
            (_, IntPtr dbc) = Setup(context);
            context.Disconnect(dbc);
            context.NativeSql(dbc, NativeSqlText, match: ["return", "sql_state"]);
        }),
        new("native_sql_null_input", 5, "flex", "dm", context =>
        {
            // The Driver Manager screens a null InStatementText (HY009).
            (_, IntPtr dbc) = Setup(context);
            context.NativeSql(dbc, null, nullInput: true, match: ["return", "sql_state"]);
        }),
        new("native_sql_negative_text_length", 5, "flex", "dm", context =>
        {
            // The Driver Manager screens a negative TextLength1 other than
            // SQL_NTS (HY090).
            (_, IntPtr dbc) = Setup(context);
            context.NativeSql(
                dbc,
                NativeSqlText,
                textLength: -1,
                match: ["return", "sql_state"]);
        }),
        new("native_sql_negative_buffer_length", 5, "flex", "dm", context =>
        {
            // A negative BufferLength with a non-null output is HY090 (DM).
            (_, IntPtr dbc) = Setup(context);
            context.NativeSql(
                dbc,
                NativeSqlText,
                bufferLength: -1,
                match: ["return", "sql_state"]);
        }),
        new("native_sql_null_handle", 5, "flex", "dm", context =>
        {
            // The Driver Manager rejects a null connection handle.
            context.NativeSql(IntPtr.Zero, NativeSqlText, match: ["return"]);
        }),
        new("native_sql_after_free", 5, "flex", "dm", context =>
        {
            // A connected DBC cannot be freed; disconnect first, then free, so
            // the NativeSql call sees a genuinely stale handle, which the
            // Driver Manager rejects.
            (_, IntPtr dbc) = Setup(context);
            context.Disconnect(dbc);
            context.FreeHandle(Odbc.SQL_HANDLE_DBC, dbc);
            context.NativeSql(dbc, NativeSqlText, match: ["return"]);
        }),
        new("native_sql_escape_clause", 5, "capture-only", "server", context =>
        {
            // The returned text for an ODBC escape clause is driver-specific
            // and reference-only; this legacy driver passes it through
            // unchanged.
            (_, IntPtr dbc) = Setup(context);
            context.NativeSql(dbc, NativeSqlEscape, match: ["return"]);
        }),
        new("native_sql_w_passthrough", 5, "flex", "portable", context =>
        {
            // A plain statement is returned unchanged; TextLength2Ptr counts
            // SQLWCHAR units (8 for "SELECT 1").
            (_, IntPtr dbc) = Setup(context);
            context.NativeSqlW(dbc, NativeSqlText, match: ["return", "result"]);
        }),
        new("native_sql_w_explicit_length_prefix", 5, "flex", "portable", context =>
        {
            // TextLength1 selects a prefix; the trailing comment is inert.
            (_, IntPtr dbc) = Setup(context);
            context.NativeSqlW(
                dbc,
                "SELECT 1 -- ignored",
                textLength: 8,
                match: ["return", "result"]);
        }),
        new("native_sql_w_explicit_text_length_units", 5, "flex", "portable", context =>
        {
            // TextLength1 counts SQLWCHAR units: 10 selects the 8 ASCII units
            // plus the two-unit surrogate pair, not 10 bytes.
            (_, IntPtr dbc) = Setup(context);
            context.NativeSqlW(
                dbc,
                NativeSqlNonBmpText,
                textLength: 10,
                match: ["return", "result"]);
        }),
        new("native_sql_w_explicit_length_zero", 5, "flex", "portable", context =>
        {
            // An explicit zero length carries an empty statement regardless of
            // the units present in the buffer.
            (_, IntPtr dbc) = Setup(context);
            context.NativeSqlW(
                dbc,
                NativeSqlText,
                textLength: 0,
                match: ["return", "result"]);
        }),
        new("native_sql_w_exact_fit", 5, "flex", "portable", context =>
        {
            // BufferLength exactly units + 1 returns the text with no warning.
            (_, IntPtr dbc) = Setup(context);
            context.NativeSqlW(dbc, NativeSqlText, bufferLength: 9, match: ["return", "result"]);
        }),
        new("native_sql_w_truncated", 5, "flex", "portable", context =>
        {
            // A too-small buffer keeps BufferLength - 1 units plus a NUL and
            // reports the untruncated unit length with 01004.
            (_, IntPtr dbc) = Setup(context);
            context.NativeSqlW(
                dbc,
                NativeSqlText,
                bufferLength: 4,
                match: ["return", "sql_state", "result"]);
        }),
        new("native_sql_w_zero_buffer_length", 5, "flex", "portable", context =>
        {
            // BufferLength 0 writes no text but still reports the unit length
            // and warns 01004.
            (_, IntPtr dbc) = Setup(context);
            context.NativeSqlW(
                dbc,
                NativeSqlText,
                bufferLength: 0,
                match: ["return", "sql_state", "result"]);
        }),
        new("native_sql_w_null_output", 5, "flex", "portable", context =>
        {
            // A null OutStatementText returns the untruncated unit length and
            // no text.
            (_, IntPtr dbc) = Setup(context);
            context.NativeSqlW(
                dbc,
                NativeSqlText,
                nullOutput: true,
                match: ["return", "result"]);
        }),
        new("native_sql_w_negative_buffer_length_null_output", 5, "flex", "portable", context =>
        {
            // The reference's HY090 applies only when OutStatementText is not
            // null, so a negative BufferLength with a null output succeeds.
            (_, IntPtr dbc) = Setup(context);
            context.NativeSqlW(
                dbc,
                NativeSqlText,
                bufferLength: -1,
                nullOutput: true,
                match: ["return", "result"]);
        }),
        new("native_sql_w_unconnected_connection", 5, "flex", "portable", context =>
        {
            // An allocated but unconnected DBC is 08003.
            (_, IntPtr dbc) = Setup(context, connect: false);
            context.NativeSqlW(dbc, NativeSqlText, match: ["return", "sql_state"]);
        }),
        new("native_sql_w_after_disconnect", 5, "flex", "portable", context =>
        {
            // Disconnect leaves the DBC allocated but not connected: 08003.
            (_, IntPtr dbc) = Setup(context);
            context.Disconnect(dbc);
            context.NativeSqlW(dbc, NativeSqlText, match: ["return", "sql_state"]);
        }),
        new("native_sql_w_non_bmp_round_trip", 5, "flex", "portable", context =>
        {
            // A surrogate pair survives an exact-fit read (BufferLength 12) and
            // TextLength2Ptr is 11 units, not 22 UTF-16 bytes.
            (_, IntPtr dbc) = Setup(context);
            context.NativeSqlW(
                dbc,
                NativeSqlNonBmpText,
                bufferLength: 12,
                match: ["return", "result"]);
        }),
        new("native_sql_w_truncated_surrogate_pair", 5, "flex", "portable", context =>
        {
            // BufferLength 10 would keep 9 units: the 8 ASCII units plus the
            // high surrogate of the pair. Records whether the driver splits the
            // pair (unit boundary) or backs off pair-safely.
            (_, IntPtr dbc) = Setup(context);
            context.NativeSqlW(
                dbc,
                NativeSqlNonBmpText,
                bufferLength: 10,
                match: ["return", "sql_state", "result"]);
        }),
        new("native_sql_w_null_input", 5, "flex", "dm", context =>
        {
            // The Driver Manager screens a null InStatementText (HY009).
            (_, IntPtr dbc) = Setup(context);
            context.NativeSqlW(dbc, null, nullInput: true, match: ["return", "sql_state"]);
        }),
        new("native_sql_w_negative_text_length", 5, "flex", "dm", context =>
        {
            // The Driver Manager screens a negative TextLength1 other than
            // SQL_NTS (HY090).
            (_, IntPtr dbc) = Setup(context);
            context.NativeSqlW(
                dbc,
                NativeSqlText,
                textLength: -1,
                match: ["return", "sql_state"]);
        }),
        new("native_sql_w_negative_buffer_length", 5, "flex", "dm", context =>
        {
            // A negative BufferLength with a non-null output is HY090 (DM).
            (_, IntPtr dbc) = Setup(context);
            context.NativeSqlW(
                dbc,
                NativeSqlText,
                bufferLength: -1,
                match: ["return", "sql_state"]);
        }),
        new("native_sql_w_null_handle", 5, "flex", "dm", context =>
        {
            // The Driver Manager rejects a null connection handle.
            context.NativeSqlW(IntPtr.Zero, NativeSqlText, match: ["return"]);
        }),
        // No wide after-free (or bogus-token) scenario: the Driver Manager's
        // SQLNativeSqlW path access-violates on a non-null invalid DBC (it is
        // undefined behavior there, and the case is reference-only); the null
        // handle below pins SQL_INVALID_HANDLE.
        new("native_sql_w_escape_clause", 5, "capture-only", "server", context =>
        {
            // The wide form's escape-clause text is driver-specific and
            // reference-only; capture it but never assert it.
            (_, IntPtr dbc) = Setup(context);
            context.NativeSqlW(dbc, NativeSqlEscape, match: ["return"]);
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
