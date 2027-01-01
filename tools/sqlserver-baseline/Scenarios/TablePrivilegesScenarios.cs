namespace SqlServerBaseline;

internal static partial class Scenarios
{
    // SQLTablePrivileges (Phase 5, ANSI). Like SQLTables/SQLColumns/
    // SQLPrimaryKeys/SQLForeignKeys/SQLStatistics/SQLProcedures/
    // SQLProcedureColumns this catalog is sidecar-backed: the host forwards the
    // three filters and the backend supplies the table-privilege rows. The SQL
    // Server capture is the oracle for the call's shape, the three filter
    // kinds, pattern matching, NULL/empty behavior, sequence rules, and the
    // seven result-set columns; the row values are backend-specific and
    // reference-only. The helper reads the result set outside the recorded
    // steps and keeps only the sample catalog's tables, so no fixture step
    // matches a value.
    //
    // CatalogName is a literal value; SchemaName and TableName are string
    // search patterns. SQL_ATTR_METADATA_ID is not implemented by the host
    // (HYC00) and its default is SQL_FALSE, so all three names are ordinary
    // arguments: a null filter leaves that dimension unconstrained (the
    // reference's HY009 clauses need METADATA_ID SQL_TRUE and do not apply),
    // and a valid zero-length string stays a distinct value.
    internal static IReadOnlyList<ScenarioDefinition> TablePrivileges { get; } =
    [
        new("sql_table_privileges_all", 5, "flex", "portable", context =>
        {
            // All three filters are null: every table privilege in the
            // catalog, with the reference's seven columns.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetTablePrivileges(
                stmt,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Null);
        }),
        new("sql_table_privileges_catalog", 5, "flex", "portable", context =>
        {
            // CatalogName "flex_odbc_test" with a null schema and table: the
            // loaded database's table privileges.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetTablePrivileges(
                stmt,
                TableFilter.Nts("flex_odbc_test"),
                TableFilter.Null,
                TableFilter.Null);
        }),
        new("sql_table_privileges_catalog_no_match", 5, "flex", "portable", context =>
        {
            // A catalog name that does not exist: a successful, empty result
            // set, not an error.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetTablePrivileges(
                stmt,
                TableFilter.Nts("no_such_catalog_xyz"),
                TableFilter.Null,
                TableFilter.Null);
        }),
        new("sql_table_privileges_catalog_percent_literal", 5, "flex", "portable", context =>
        {
            // CatalogName "fl%" is a literal value, not a search pattern: the
            // reference says the catalog cannot contain a string search
            // pattern, so "%" is matched literally and the result is empty.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetTablePrivileges(
                stmt,
                TableFilter.Nts("fl%"),
                TableFilter.Null,
                TableFilter.Null);
        }),
        new("sql_table_privileges_schema", 5, "flex", "portable", context =>
        {
            // SchemaName "dbo" with a null table: the sample schema's table
            // privileges.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetTablePrivileges(
                stmt,
                TableFilter.Null,
                TableFilter.Nts("dbo"),
                TableFilter.Null);
        }),
        new("sql_table_privileges_schema_pattern_percent", 5, "flex", "portable", context =>
        {
            // SchemaName "d%" is a search pattern: it matches dbo, so the
            // sample tables' privileges are returned.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetTablePrivileges(
                stmt,
                TableFilter.Null,
                TableFilter.Nts("d%"),
                TableFilter.Null);
        }),
        new("sql_table_privileges_schema_no_match", 5, "flex", "portable", context =>
        {
            // A schema name that does not exist: a successful, empty result
            // set, not an error.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetTablePrivileges(
                stmt,
                TableFilter.Null,
                TableFilter.Nts("no_such_schema_xyz"),
                TableFilter.Null);
        }),
        new("sql_table_privileges_table", 5, "flex", "portable", context =>
        {
            // TableName "customers" with SQL_NTS: one table's privileges.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetTablePrivileges(
                stmt,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Nts("customers"));
        }),
        new("sql_table_privileges_table_pattern_percent", 5, "flex", "portable", context =>
        {
            // TableName "custom%" is a search pattern: "%" matches the rest of
            // the table name.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetTablePrivileges(
                stmt,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Nts("custom%"));
        }),
        new("sql_table_privileges_table_pattern_underscore", 5, "flex", "portable", context =>
        {
            // TableName "customer_" uses "_" as a single-character wildcard:
            // it matches customers and not orders.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetTablePrivileges(
                stmt,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Nts("customer_"));
        }),
        new("sql_table_privileges_table_no_match", 5, "flex", "portable", context =>
        {
            // A table name that does not exist: a successful, empty result
            // set, not an error.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetTablePrivileges(
                stmt,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Nts("no_such_table_xyz"));
        }),
        new("sql_table_privileges_combined", 5, "flex", "portable", context =>
        {
            // The catalog is literal and the schema/table are patterns; all
            // three given together are a conjunction over the sample table.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetTablePrivileges(
                stmt,
                TableFilter.Nts("flex_odbc_test"),
                TableFilter.Nts("dbo"),
                TableFilter.Nts("customers"));
        }),
        new("sql_table_privileges_null_vs_empty", 5, "flex", "portable", context =>
        {
            // Null filters are unconstrained, so the all-null call lists every
            // table privilege. A valid zero-length TableName is a pattern that
            // matches only the empty table name, so it returns an empty result.
            // The first call leaves its cursor open, so close it before the
            // second catalog call (a catalog call on an open cursor is 24000).
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetTablePrivileges(
                stmt,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Null);
            context.CloseCursor(stmt, ["return"]);
            context.GetTablePrivileges(
                stmt,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Nts(""));
        }),
        new("sql_table_privileges_negative_length", 5, "flex", "dm", context =>
        {
            // A negative name length other than SQL_NTS is invalid. The
            // reference annotates HY090 as Driver Manager.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetTablePrivileges(
                stmt,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Explicit("customers", -5),
                ["return", "sql_state"]);
        }),
        new("sql_table_privileges_open_cursor", 5, "flex", "portable", context =>
        {
            // A cursor is open on the statement (SQLExecDirect, no fetch yet).
            // A catalog call must report invalid cursor state rather than
            // replace or close the open cursor.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectCustomers);
            context.GetTablePrivileges(
                stmt,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Null,
                ["return", "sql_state"]);
        }),
        new("sql_table_privileges_after_prepare", 5, "flex", "portable", context =>
        {
            // A catalog call replaces the statement's query state. The helper
            // leaves the catalog cursor open (readResult false), then the
            // recorded SQLCloseCursor closes it so replay reproduces the same
            // cursor state. SQLExecute then shows whether the prepared
            // statement survived.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.Prepare(stmt, SelectCustomers);
            context.GetTablePrivileges(
                stmt,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Null,
                readResult: false);
            context.CloseCursor(stmt, ["return"]);
            context.Execute(stmt, match: ["return", "sql_state"]);
        }),
        new("sql_table_privileges_then_metadata", 5, "flex", "portable", context =>
        {
            // The catalog call installs the IRD, so SQLNumResultCols and
            // SQLDescribeCol report the seven reference columns. Only the
            // return codes are matched; the column metadata is
            // backend-specific and reference-only.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetTablePrivileges(
                stmt,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Null,
                readResult: false);
            context.NumResultCols(stmt, out _, ["return"]);
            for (ushort column = 1; column <= 7; column++)
            {
                context.DescribeCol(stmt, column, out _, match: ["return"]);
            }
        }),
        new("sql_table_privileges_then_fetch", 5, "flex", "portable", context =>
        {
            // The catalog result set is read with SQLFetch and SQLGetData
            // like any other cursor. The helper leaves the cursor untouched
            // so these steps are the recorded reads; only the return codes
            // are matched.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetTablePrivileges(
                stmt,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Null,
                readResult: false);
            context.Fetch(stmt, match: ["return"]);
            context.GetData(stmt, 1, Odbc.SQL_C_CHAR, 256, ["return"]);
        }),
        new("sql_table_privileges_after_disconnect", 5, "flex", "portable", context =>
        {
            // ADR 0045 D1: SQLDisconnect invalidates the connection's live statements.
            (_, IntPtr dbc, IntPtr stmt) = SetupWithStatement(context);
            context.Disconnect(dbc);
            context.GetTablePrivileges(
                stmt,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Null,
                ["return", "sql_state"]);
        }),
        new("sql_table_privileges_stale_handle", 5, "flex", "dm", context =>
        {
            // The Driver Manager rejects a freed statement handle before the
            // driver sees the call.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.FreeHandle(Odbc.SQL_HANDLE_STMT, stmt);
            context.GetTablePrivileges(
                stmt,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Null,
                ["return"]);
        }),
        new("sql_table_privileges_null_handle", 5, "flex", "dm", context =>
        {
            // The Driver Manager screens a null statement handle.
            context.GetTablePrivileges(
                IntPtr.Zero,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Null,
                ["return"],
                handleName: "null");
        }),
    ];
}
