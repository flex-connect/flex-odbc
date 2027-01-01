namespace SqlServerBaseline;

internal static partial class Scenarios
{
    // SQLStatistics (Phase 5, ANSI). Like SQLTables/SQLColumns/
    // SQLPrimaryKeys/SQLForeignKeys this catalog is sidecar-backed: the host
    // forwards the three name filters, Unique, and Reserved, and the backend
    // supplies the thirteen-column statistics result set. The SQL Server
    // capture is the oracle for the call's shape, the two Unique values, the
    // Reserved options, filter behavior, sequence rules, and the result-set
    // columns; the row values are backend-specific and reference-only. The
    // helper reads the result set outside the recorded steps and keeps only
    // the sample catalog's tables, so no fixture step matches a value.
    //
    // TableName is required (a null pointer is the reference's HY009) and all
    // three names are literal values, not search patterns.
    internal static IReadOnlyList<ScenarioDefinition> Statistics { get; } =
    [
        new("sql_statistics_table", 5, "flex", "portable", context =>
        {
            // TableName "customers" with SQL_NTS; catalog and schema null,
            // Unique SQL_INDEX_ALL, Reserved SQL_QUICK.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetStatistics(
                stmt,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Nts("customers"),
                Odbc.SQL_INDEX_ALL,
                Odbc.SQL_QUICK);
        }),
        new("sql_statistics_table_orders", 5, "flex", "portable", context =>
        {
            // TableName "orders": the second sample table's statistics and
            // indexes.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetStatistics(
                stmt,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Nts("orders"),
                Odbc.SQL_INDEX_ALL,
                Odbc.SQL_QUICK);
        }),
        new("sql_statistics_unique_only", 5, "flex", "portable", context =>
        {
            // Unique SQL_INDEX_UNIQUE asks for unique indexes only; Reserved
            // stays SQL_QUICK.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetStatistics(
                stmt,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Nts("customers"),
                Odbc.SQL_INDEX_UNIQUE,
                Odbc.SQL_QUICK);
        }),
        new("sql_statistics_reserved_ensure", 5, "flex", "portable", context =>
        {
            // Reserved SQL_ENSURE requests the CARDINALITY and PAGES columns
            // unconditionally; Unique stays SQL_INDEX_ALL.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetStatistics(
                stmt,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Nts("customers"),
                Odbc.SQL_INDEX_ALL,
                Odbc.SQL_ENSURE);
        }),
        new("sql_statistics_table_percent_literal", 5, "flex", "portable", context =>
        {
            // TableName "c%" is a literal value, not a search pattern: the
            // reference says the names cannot contain a string search pattern,
            // so "%" is matched literally and the result is empty.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetStatistics(
                stmt,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Nts("c%"),
                Odbc.SQL_INDEX_ALL,
                Odbc.SQL_QUICK);
        }),
        new("sql_statistics_table_underscore_literal", 5, "flex", "portable", context =>
        {
            // TableName "order_" would match "orders" if "_" were a wildcard.
            // The names are literal, so "_" matches itself and the result is
            // empty.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetStatistics(
                stmt,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Nts("order_"),
                Odbc.SQL_INDEX_ALL,
                Odbc.SQL_QUICK);
        }),
        new("sql_statistics_schema", 5, "flex", "portable", context =>
        {
            // SchemaName "dbo" matches the sample catalog's schema.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetStatistics(
                stmt,
                TableFilter.Null,
                TableFilter.Nts("dbo"),
                TableFilter.Nts("customers"),
                Odbc.SQL_INDEX_ALL,
                Odbc.SQL_QUICK);
        }),
        new("sql_statistics_schema_no_match", 5, "flex", "portable", context =>
        {
            // A schema name that does not exist: a successful, empty result
            // set, not an error.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetStatistics(
                stmt,
                TableFilter.Null,
                TableFilter.Nts("no_such_schema_xyz"),
                TableFilter.Nts("customers"),
                Odbc.SQL_INDEX_ALL,
                Odbc.SQL_QUICK);
        }),
        new("sql_statistics_catalog", 5, "flex", "portable", context =>
        {
            // CatalogName "flex_odbc_test" matches the loaded database.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetStatistics(
                stmt,
                TableFilter.Nts("flex_odbc_test"),
                TableFilter.Null,
                TableFilter.Nts("customers"),
                Odbc.SQL_INDEX_ALL,
                Odbc.SQL_QUICK);
        }),
        new("sql_statistics_catalog_no_match", 5, "flex", "portable", context =>
        {
            // A catalog name that does not exist: a successful, empty result
            // set, not an error.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetStatistics(
                stmt,
                TableFilter.Nts("no_such_catalog_xyz"),
                TableFilter.Null,
                TableFilter.Nts("customers"),
                Odbc.SQL_INDEX_ALL,
                Odbc.SQL_QUICK);
        }),
        new("sql_statistics_no_match", 5, "flex", "portable", context =>
        {
            // A table name that does not exist: a successful, empty result
            // set, not an error.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetStatistics(
                stmt,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Nts("no_such_table_xyz"),
                Odbc.SQL_INDEX_ALL,
                Odbc.SQL_QUICK);
        }),
        new("sql_statistics_all", 5, "flex", "dm", context =>
        {
            // All three filters are null pointers. The reference says
            // TableName cannot be a null pointer (HY009), so this captures the
            // required-argument behavior rather than an unfiltered list.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetStatistics(
                stmt,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Null,
                Odbc.SQL_INDEX_ALL,
                Odbc.SQL_QUICK,
                ["return", "sql_state"]);
        }),
        new("sql_statistics_null_vs_empty", 5, "flex", "dm", context =>
        {
            // A null TableName pointer is the reference's HY009; a valid
            // zero-length TableName is literal and matches only the empty
            // table name. Existing catalog precedent keeps null-vs-empty in
            // one scenario.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetStatistics(
                stmt,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Null,
                Odbc.SQL_INDEX_ALL,
                Odbc.SQL_QUICK,
                ["return", "sql_state"]);
            context.GetStatistics(
                stmt,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Nts(""),
                Odbc.SQL_INDEX_ALL,
                Odbc.SQL_QUICK);
        }),
        new("sql_statistics_negative_length", 5, "flex", "dm", context =>
        {
            // A negative name length other than SQL_NTS is invalid. The
            // reference annotates HY090 as Driver Manager.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetStatistics(
                stmt,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Explicit("customers", -5),
                Odbc.SQL_INDEX_ALL,
                Odbc.SQL_QUICK,
                ["return", "sql_state"]);
        }),
        new("sql_statistics_open_cursor", 5, "flex", "portable", context =>
        {
            // A cursor is open on the statement (SQLExecDirect, no fetch yet).
            // A catalog call must report invalid cursor state rather than
            // replace or close the open cursor.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectCustomers);
            context.GetStatistics(
                stmt,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Nts("customers"),
                Odbc.SQL_INDEX_ALL,
                Odbc.SQL_QUICK,
                ["return", "sql_state"]);
        }),
        new("sql_statistics_after_prepare", 5, "flex", "portable", context =>
        {
            // A catalog call replaces the statement's query state. The helper
            // leaves the catalog cursor open (readResult false), then the
            // recorded SQLCloseCursor closes it so replay reproduces the same
            // cursor state. SQLExecute then shows whether the prepared
            // statement survived.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.Prepare(stmt, SelectCustomers);
            context.GetStatistics(
                stmt,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Nts("customers"),
                Odbc.SQL_INDEX_ALL,
                Odbc.SQL_QUICK,
                readResult: false);
            context.CloseCursor(stmt, ["return"]);
            context.Execute(stmt, match: ["return", "sql_state"]);
        }),
        new("sql_statistics_then_metadata", 5, "flex", "portable", context =>
        {
            // The catalog call installs the IRD, so SQLNumResultCols and
            // SQLDescribeCol report the thirteen reference columns. Only the
            // return codes are matched; the column metadata is
            // backend-specific and reference-only.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetStatistics(
                stmt,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Nts("customers"),
                Odbc.SQL_INDEX_ALL,
                Odbc.SQL_QUICK,
                readResult: false);
            context.NumResultCols(stmt, out _, ["return"]);
            for (ushort column = 1; column <= 13; column++)
            {
                context.DescribeCol(stmt, column, out _, match: ["return"]);
            }
        }),
        new("sql_statistics_then_fetch", 5, "flex", "portable", context =>
        {
            // The catalog result set is read with SQLFetch and SQLGetData
            // like any other cursor. The helper leaves the cursor untouched
            // so these steps are the recorded reads; only the return codes
            // are matched.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetStatistics(
                stmt,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Nts("customers"),
                Odbc.SQL_INDEX_ALL,
                Odbc.SQL_QUICK,
                readResult: false);
            context.Fetch(stmt, match: ["return"]);
            context.GetData(stmt, 1, Odbc.SQL_C_CHAR, 256, ["return"]);
        }),
        new("sql_statistics_after_disconnect", 5, "flex", "portable", context =>
        {
            // ADR 0045 D1: SQLDisconnect invalidates the connection's live statements.
            (_, IntPtr dbc, IntPtr stmt) = SetupWithStatement(context);
            context.Disconnect(dbc);
            context.GetStatistics(
                stmt,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Nts("customers"),
                Odbc.SQL_INDEX_ALL,
                Odbc.SQL_QUICK,
                ["return", "sql_state"]);
        }),
        new("sql_statistics_stale_handle", 5, "flex", "dm", context =>
        {
            // The Driver Manager rejects a freed statement handle before the
            // driver sees the call.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.FreeHandle(Odbc.SQL_HANDLE_STMT, stmt);
            context.GetStatistics(
                stmt,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Nts("customers"),
                Odbc.SQL_INDEX_ALL,
                Odbc.SQL_QUICK,
                ["return"]);
        }),
        new("sql_statistics_null_handle", 5, "flex", "dm", context =>
        {
            // The Driver Manager screens a null statement handle.
            context.GetStatistics(
                IntPtr.Zero,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Nts("customers"),
                Odbc.SQL_INDEX_ALL,
                Odbc.SQL_QUICK,
                ["return"],
                handleName: "null");
        }),
    ];
}
