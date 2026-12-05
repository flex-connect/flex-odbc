namespace SqlServerBaseline;

internal static partial class Scenarios
{
    // SQLPrimaryKeys (Phase 4, ANSI). Like SQLTables/SQLColumns this catalog
    // is sidecar-backed: the host forwards the three filters and the backend
    // supplies the primary-key rows. The SQL Server capture is the oracle for
    // the call's shape, filter behavior, sequence rules, and result-set
    // columns; the row values are backend-specific and reference-only. The
    // helper reads the result set outside the recorded steps and keeps only
    // the sample catalog's tables, so no fixture step matches a value.
    //
    // Unlike SQLTables/SQLColumns, TableName is required (a null pointer is
    // the reference's HY009) and all three names are literal values, not
    // search patterns.
    internal static IReadOnlyList<ScenarioDefinition> PrimaryKeys { get; } =
    [
        new("sql_primary_keys_all", 4, "flex", "dm", context =>
        {
            // All three filters are null pointers. The reference says
            // TableName cannot be a null pointer (HY009), so this captures
            // the required-argument behavior rather than an unfiltered list.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetPrimaryKeys(
                stmt,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Null,
                ["return", "sql_state"]);
        }),
        new("sql_primary_keys_table", 4, "flex", "portable", context =>
        {
            // TableName "customers" with SQL_NTS; catalog and schema are null.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetPrimaryKeys(
                stmt,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Nts("customers"));
        }),
        new("sql_primary_keys_table_orders", 4, "flex", "portable", context =>
        {
            // TableName "orders" with SQL_NTS; its primary key is on
            // order_id, so the second sample table's KEY_SEQ and PK_NAME are
            // captured too.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetPrimaryKeys(
                stmt,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Nts("orders"));
        }),
        new("sql_primary_keys_table_wildcard", 4, "flex", "portable", context =>
        {
            // TableName "c%" is a literal value, not a search pattern: the
            // reference says TableName cannot contain a string search pattern,
            // so "%" is matched literally and the result is empty.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetPrimaryKeys(
                stmt,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Nts("c%"));
        }),
        new("sql_primary_keys_schema", 4, "flex", "portable", context =>
        {
            // SchemaName "dbo" matches the sample catalog's schema.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetPrimaryKeys(
                stmt,
                TableFilter.Null,
                TableFilter.Nts("dbo"),
                TableFilter.Nts("customers"));
        }),
        new("sql_primary_keys_schema_no_match", 4, "flex", "portable", context =>
        {
            // A schema name that does not exist: a successful, empty result
            // set, not an error.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetPrimaryKeys(
                stmt,
                TableFilter.Null,
                TableFilter.Nts("no_such_schema_xyz"),
                TableFilter.Nts("customers"));
        }),
        new("sql_primary_keys_catalog", 4, "flex", "portable", context =>
        {
            // CatalogName "flex_odbc_test" matches the loaded database.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetPrimaryKeys(
                stmt,
                TableFilter.Nts("flex_odbc_test"),
                TableFilter.Null,
                TableFilter.Nts("customers"));
        }),
        new("sql_primary_keys_catalog_no_match", 4, "flex", "portable", context =>
        {
            // A catalog name that does not exist: a successful, empty result
            // set, not an error.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetPrimaryKeys(
                stmt,
                TableFilter.Nts("no_such_catalog_xyz"),
                TableFilter.Null,
                TableFilter.Nts("customers"));
        }),
        new("sql_primary_keys_no_match", 4, "flex", "portable", context =>
        {
            // A table name that does not exist: a successful, empty result
            // set, not an error.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetPrimaryKeys(
                stmt,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Nts("no_such_table_xyz"));
        }),
        new("sql_primary_keys_null_vs_empty", 4, "flex", "dm", context =>
        {
            // A null TableName pointer is the reference's HY009; a valid
            // zero-length TableName is literal and matches only the empty
            // table name. Existing catalog precedent keeps null-vs-empty in
            // one scenario.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetPrimaryKeys(
                stmt,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Null,
                ["return", "sql_state"]);
            context.GetPrimaryKeys(
                stmt,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Nts(""));
        }),
        new("sql_primary_keys_negative_length", 4, "flex", "dm", context =>
        {
            // A negative name length other than SQL_NTS is invalid. The
            // reference annotates HY090 as Driver Manager.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetPrimaryKeys(
                stmt,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Explicit("customers", -5),
                ["return", "sql_state"]);
        }),
        new("sql_primary_keys_open_cursor", 4, "flex", "portable", context =>
        {
            // A cursor is open on the statement (SQLExecDirect, no fetch
            // yet). A catalog call must report invalid cursor state rather
            // than replace or close the open cursor.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectCustomers);
            context.GetPrimaryKeys(
                stmt,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Nts("customers"),
                ["return", "sql_state"]);
        }),
        new("sql_primary_keys_after_prepare", 4, "flex", "portable", context =>
        {
            // A catalog call replaces the statement's query state. The helper
            // leaves the catalog cursor open (readResult false), then the
            // recorded SQLCloseCursor closes it so replay reproduces the same
            // cursor state. SQLExecute then shows whether the prepared
            // statement survived.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.Prepare(stmt, SelectCustomers);
            context.GetPrimaryKeys(
                stmt,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Nts("customers"),
                readResult: false);
            context.CloseCursor(stmt, ["return"]);
            context.Execute(stmt, match: ["return", "sql_state"]);
        }),
        new("sql_primary_keys_then_metadata", 4, "flex", "portable", context =>
        {
            // The catalog call installs the IRD, so SQLNumResultCols and
            // SQLDescribeCol report the six reference columns. Only the
            // return codes are matched; the column metadata is
            // backend-specific and reference-only.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetPrimaryKeys(
                stmt,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Nts("customers"),
                readResult: false);
            context.NumResultCols(stmt, out _, ["return"]);
            for (ushort column = 1; column <= 6; column++)
            {
                context.DescribeCol(stmt, column, out _, match: ["return"]);
            }
        }),
        new("sql_primary_keys_then_fetch", 4, "flex", "portable", context =>
        {
            // The catalog result set is read with SQLFetch and SQLGetData
            // like any other cursor. The helper leaves the cursor untouched
            // so these steps are the recorded reads; only the return codes
            // are matched.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetPrimaryKeys(
                stmt,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Nts("customers"),
                readResult: false);
            context.Fetch(stmt, match: ["return"]);
            context.GetData(stmt, 1, Odbc.SQL_C_CHAR, 256, ["return"]);
        }),
        new("sql_primary_keys_null_handle", 4, "flex", "dm", context =>
        {
            // The Driver Manager screens a null statement handle.
            context.GetPrimaryKeys(
                IntPtr.Zero,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Nts("customers"),
                ["return"],
                handleName: "null");
        }),
    ];
}
