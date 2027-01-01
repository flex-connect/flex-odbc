namespace SqlServerBaseline;

internal static partial class Scenarios
{
    // SQLGetTypeInfo (Phase 4, ANSI). The call returns a result set describing
    // the data types the data source supports; it opens a cursor on the
    // statement like a query. The capture records the call's return, sequence
    // rules, and result-set columns. The row values are the SQL Server
    // driver's full type list and are not portable: the host reports only
    // SQL_INTEGER, SQL_DECIMAL, SQL_DOUBLE, SQL_BIT, SQL_VARCHAR, SQL_WVARCHAR,
    // and SQL_TYPE_TIMESTAMP, pinned by a host-only conformance test. The
    // helper reads the catalog result set for reference only, so the fixture
    // matches `return` (and `sql_state` for errors), never `result`.
    internal static IReadOnlyList<ScenarioDefinition> TypeInfo { get; } =
    [
        new("get_type_info_all_types", 4, "flex", "portable", context =>
        {
            // SQL_ALL_TYPES (0): every type the data source supports.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetTypeInfo(stmt, Odbc.SQL_ALL_TYPES);
        }),
        new("get_type_info_integer", 4, "flex", "portable", context =>
        {
            // SQL_INTEGER (4).
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetTypeInfo(stmt, Odbc.SQL_INTEGER);
        }),
        new("get_type_info_decimal", 4, "flex", "portable", context =>
        {
            // SQL_DECIMAL (3).
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetTypeInfo(stmt, Odbc.SQL_DECIMAL);
        }),
        new("get_type_info_double", 4, "flex", "portable", context =>
        {
            // SQL_DOUBLE (8).
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetTypeInfo(stmt, Odbc.SQL_DOUBLE);
        }),
        new("get_type_info_bit", 4, "flex", "portable", context =>
        {
            // SQL_BIT (-7).
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetTypeInfo(stmt, Odbc.SQL_BIT);
        }),
        new("get_type_info_varchar", 4, "flex", "portable", context =>
        {
            // SQL_VARCHAR (12).
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetTypeInfo(stmt, Odbc.SQL_VARCHAR);
        }),
        new("get_type_info_wvarchar", 4, "flex", "portable", context =>
        {
            // SQL_WVARCHAR (-9).
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetTypeInfo(stmt, Odbc.SQL_WVARCHAR);
        }),
        new("get_type_info_timestamp", 4, "flex", "portable", context =>
        {
            // SQL_TYPE_TIMESTAMP (93).
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetTypeInfo(stmt, Odbc.SQL_TYPE_TIMESTAMP);
        }),
        new("get_type_info_unknown_type", 4, "flex", "portable", context =>
        {
            // SQL_INTERVAL_YEAR (101) is a valid ODBC 3.x type the SQL Server
            // driver does not support. The reference says a valid-for-the-
            // version type the driver does not support returns an empty result
            // set; the capture records what actually happens.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetTypeInfo(stmt, Odbc.SQL_INTERVAL_YEAR);
        }),
        new("get_type_info_invalid_type", 4, "flex", "portable", context =>
        {
            // 9999 is neither an ODBC data type nor a driver-specific type, so
            // the reference's HY004 (invalid SQL data type) applies. The
            // capture shows the SQL Server driver itself answers
            // SQL_ERROR/HY004 (not the Driver Manager), so the host must
            // reproduce the distinction between an invalid type (HY004) and a
            // valid-but-unsupported type (empty result set).
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetTypeInfo(stmt, 9999, ["return", "sql_state"]);
        }),
        new("get_type_info_after_disconnect", 4, "flex", "portable", context =>
        {
            // SQLDisconnect invalidates the connection's live statements (ADR 0045 D1),
            // so the statement handle is no longer usable.
            (_, IntPtr dbc, IntPtr stmt) = SetupWithStatement(context);
            context.Disconnect(dbc);
            context.GetTypeInfo(stmt, Odbc.SQL_ALL_TYPES, ["return", "sql_state"]);
        }),
        new("get_type_info_null_handle", 4, "flex", "dm", context =>
        {
            // The Driver Manager screens a null statement handle.
            context.GetTypeInfo(
                IntPtr.Zero,
                Odbc.SQL_ALL_TYPES,
                ["return"],
                handleName: "null");
        }),
        new("get_type_info_with_open_cursor", 4, "flex", "portable", context =>
        {
            // A result set is open on the statement (SQLExecDirect, no fetch
            // yet). The capture shows SQL_ERROR/24000 from the SQL Server
            // driver ("Invalid cursor state"): SQLGetTypeInfo does not replace
            // or close the open cursor. Origin is the driver, so the host must
            // reproduce the reference's 24000 rule.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectCustomers);
            context.GetTypeInfo(stmt, Odbc.SQL_ALL_TYPES, ["return", "sql_state"]);
        }),
        new("get_type_info_after_prepare", 4, "flex", "portable", context =>
        {
            // A catalog call replaces the statement's query state. The helper
            // leaves the catalog cursor open (readResult false), then the
            // recorded SQLCloseCursor closes it so replay reproduces the same
            // cursor state. SQLExecute then shows whether the prepared
            // statement survived: the capture is HY010, so the catalog call
            // cleared the prepared state.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.Prepare(stmt, SelectCustomers);
            context.GetTypeInfo(stmt, Odbc.SQL_ALL_TYPES, readResult: false);
            context.CloseCursor(stmt, ["return"]);
            context.Execute(stmt, match: ["return", "sql_state"]);
        }),
        new("get_type_info_then_metadata", 4, "flex", "portable", context =>
        {
            // The catalog call installs the IRD, so SQLNumResultCols and
            // SQLDescribeCol report the 19 reference-defined columns. The
            // result values are recorded but not matched (the host pins them in
            // its own conformance test).
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetTypeInfo(stmt, Odbc.SQL_ALL_TYPES, readResult: false);
            context.NumResultCols(stmt, out _, ["return"]);
            context.DescribeCol(stmt, 1, out _, match: ["return"]);
            context.DescribeCol(stmt, 2, out _, match: ["return"]);
            context.DescribeCol(stmt, 19, out _, match: ["return"]);
        }),
        new("get_type_info_then_fetch", 4, "flex", "portable", context =>
        {
            // The catalog result set is read with SQLFetch and SQLGetData like
            // any other cursor. The helper leaves the cursor untouched
            // (readResult false) so these steps are the recorded reads.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetTypeInfo(stmt, Odbc.SQL_ALL_TYPES, readResult: false);
            context.Fetch(stmt, match: ["return"]);
            context.GetData(stmt, 1, Odbc.SQL_C_CHAR, 256, ["return"]);
        }),
    ];
}
