namespace SqlServerBaseline;

internal static partial class Scenarios
{
    // SQLTables (Phase 4, ANSI). Unlike SQLGetTypeInfo this catalog is
    // sidecar-backed: the host forwards the four filters and the backend
    // supplies the table rows. The SQL Server capture is the oracle for the
    // call's shape, filter/wildcard behavior, sequence rules, and result-set
    // columns; the row values are backend-specific and reference-only. The
    // helper reads the result set outside the recorded steps and keeps only
    // the sample catalog's tables, so no fixture step matches a value.
    internal static IReadOnlyList<ScenarioDefinition> Tables { get; } =
    [
        new("sql_tables_all", 4, "flex", "portable", context =>
        {
            // All four filters are null pointers: no constraint on catalog,
            // schema, table, or type.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetTables(
                stmt,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Null);
        }),
        new("sql_tables_exact", 4, "flex", "portable", context =>
        {
            // TableName "customers" with SQL_NTS; the other filters are null.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetTables(
                stmt,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Nts("customers"),
                TableFilter.Null);
        }),
        new("sql_tables_wildcard", 4, "flex", "portable", context =>
        {
            // TableName "c%" is a search pattern: "%" matches zero or more
            // characters. The reference says a null TableName and "%" are
            // equivalent, which sql_tables_all already captures.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetTables(
                stmt,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Nts("c%"),
                TableFilter.Null);
        }),
        new("sql_tables_no_match", 4, "flex", "portable", context =>
        {
            // A table name that does not exist: a successful, empty result
            // set, not an error.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetTables(
                stmt,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Nts("no_such_table_xyz"),
                TableFilter.Null);
        }),
        new("sql_tables_table_type", 4, "flex", "portable", context =>
        {
            // TableType is a value list: "TABLE" limits the result to base
            // tables, an empty string applies no type restriction, and
            // "VIEW" returns views (or nothing when the data source has
            // none). Each catalog call opens a cursor, so the close returns
            // the statement to a reusable state between calls.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetTables(
                stmt,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Nts("TABLE"));
            context.CloseCursor(stmt, ["return"], role: "setup");
            context.GetTables(
                stmt,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Nts(""));
            context.CloseCursor(stmt, ["return"], role: "setup");
            context.GetTables(
                stmt,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Nts("VIEW"));
        }),
        new("sql_tables_null_vs_empty", 4, "flex", "portable", context =>
        {
            // A null pattern pointer does not constrain the search; a valid
            // zero-length pattern matches only the empty string. The null
            // side is sql_tables_all; these calls capture the empty side for
            // TableName, CatalogName, and SchemaName.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetTables(
                stmt,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Nts(""),
                TableFilter.Null);
            context.CloseCursor(stmt, ["return"], role: "setup");
            context.GetTables(
                stmt,
                TableFilter.Nts(""),
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Null);
            context.CloseCursor(stmt, ["return"], role: "setup");
            context.GetTables(
                stmt,
                TableFilter.Null,
                TableFilter.Nts(""),
                TableFilter.Null,
                TableFilter.Null);
        }),
        new("sql_tables_open_cursor", 4, "flex", "portable", context =>
        {
            // A cursor is open on the statement (SQLExecDirect, no fetch
            // yet). A catalog call must report invalid cursor state rather
            // than replace or close the open cursor.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectCustomers);
            context.GetTables(
                stmt,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Null,
                ["return", "sql_state"]);
        }),
        new("sql_tables_after_prepare", 4, "flex", "portable", context =>
        {
            // A catalog call replaces the statement's query state. The helper
            // leaves the catalog cursor open (readResult false), then the
            // recorded SQLCloseCursor closes it so replay reproduces the same
            // cursor state. SQLExecute then shows whether the prepared
            // statement survived.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.Prepare(stmt, SelectCustomers);
            context.GetTables(
                stmt,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Null,
                readResult: false);
            context.CloseCursor(stmt, ["return"]);
            context.Execute(stmt, match: ["return", "sql_state"]);
        }),
        new("sql_tables_then_metadata", 4, "flex", "portable", context =>
        {
            // The catalog call installs the IRD, so SQLNumResultCols and
            // SQLDescribeCol report the five reference columns. Only the
            // return codes are matched; the column metadata is
            // backend-specific and reference-only.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetTables(
                stmt,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Null,
                readResult: false);
            context.NumResultCols(stmt, out _, ["return"]);
            for (ushort column = 1; column <= 5; column++)
            {
                context.DescribeCol(stmt, column, out _, match: ["return"]);
            }
        }),
        new("sql_tables_then_fetch", 4, "flex", "portable", context =>
        {
            // The catalog result set is read with SQLFetch and SQLGetData
            // like any other cursor. The helper leaves the cursor untouched
            // so these steps are the recorded reads; only the return codes
            // are matched.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetTables(
                stmt,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Null,
                readResult: false);
            context.Fetch(stmt, match: ["return"]);
            context.GetData(stmt, 1, Odbc.SQL_C_CHAR, 256, ["return"]);
        }),
        new("sql_tables_null_handle", 4, "flex", "dm", context =>
        {
            // The Driver Manager screens a null statement handle.
            context.GetTables(
                IntPtr.Zero,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Null,
                ["return"],
                handleName: "null");
        }),
    ];
}
