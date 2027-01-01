namespace SqlServerBaseline;

internal static partial class Scenarios
{
    // SQLColumnPrivileges (Phase 5, ANSI). Like SQLTables/SQLColumns/
    // SQLPrimaryKeys/SQLForeignKeys/SQLStatistics/SQLProcedures/
    // SQLProcedureColumns/SQLTablePrivileges this catalog is sidecar-backed: the
    // host forwards the four filters and the backend supplies the
    // column-privilege rows. The SQL Server capture is the oracle for the call's
    // shape, the four filter kinds, the literal-vs-pattern split (CatalogName,
    // SchemaName, and TableName are literal values; ColumnName is the string
    // search pattern), the required TableName, NULL/empty behavior, sequence
    // rules, and the eight result-set columns; the row values are
    // backend-specific and reference-only. The helper reads the result set
    // outside the recorded steps and keeps only the sample catalog's tables, so
    // no fixture step matches a value.
    //
    // CatalogName is a literal value; SchemaName and TableName are literal
    // values too; ColumnName is a string search pattern. SQL_ATTR_METADATA_ID is
    // not implemented by the host (HYC00) and its default is SQL_FALSE, so all
    // four names are ordinary arguments: a null CatalogName/SchemaName/ColumnName
    // leaves that dimension unconstrained, a null TableName is the reference's
    // HY009, and a valid zero-length string stays a distinct value.
    internal static IReadOnlyList<ScenarioDefinition> ColumnPrivileges { get; } =
    [
        new("sql_column_privileges_all", 5, "flex", "portable", context =>
        {
            // Catalog and schema null, ColumnName null: every column privilege
            // for the sample table, with the reference's eight columns.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetColumnPrivileges(
                stmt,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Nts("customers"),
                TableFilter.Null);
        }),
        new("sql_column_privileges_catalog", 5, "flex", "portable", context =>
        {
            // CatalogName "flex_odbc_test" with a null schema and column: the
            // loaded database's column privileges for the sample table.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetColumnPrivileges(
                stmt,
                TableFilter.Nts("flex_odbc_test"),
                TableFilter.Null,
                TableFilter.Nts("customers"),
                TableFilter.Null);
        }),
        new("sql_column_privileges_catalog_no_match", 5, "flex", "portable", context =>
        {
            // A catalog name that does not exist: a successful, empty result
            // set, not an error.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetColumnPrivileges(
                stmt,
                TableFilter.Nts("no_such_catalog_xyz"),
                TableFilter.Null,
                TableFilter.Nts("customers"),
                TableFilter.Null);
        }),
        new("sql_column_privileges_catalog_percent_literal", 5, "flex", "portable", context =>
        {
            // CatalogName "fl%" is a literal value, not a search pattern: the
            // reference says the catalog cannot contain a string search
            // pattern, so "%" is matched literally and the result is empty.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetColumnPrivileges(
                stmt,
                TableFilter.Nts("fl%"),
                TableFilter.Null,
                TableFilter.Nts("customers"),
                TableFilter.Null);
        }),
        new("sql_column_privileges_schema", 5, "flex", "portable", context =>
        {
            // SchemaName "dbo" with a null column: the sample schema's column
            // privileges for the sample table.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetColumnPrivileges(
                stmt,
                TableFilter.Null,
                TableFilter.Nts("dbo"),
                TableFilter.Nts("customers"),
                TableFilter.Null);
        }),
        new("sql_column_privileges_schema_no_match", 5, "flex", "portable", context =>
        {
            // A schema name that does not exist: a successful, empty result
            // set, not an error.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetColumnPrivileges(
                stmt,
                TableFilter.Null,
                TableFilter.Nts("no_such_schema_xyz"),
                TableFilter.Nts("customers"),
                TableFilter.Null);
        }),
        new("sql_column_privileges_schema_percent_literal", 5, "flex", "portable", context =>
        {
            // SchemaName "d%" is a literal value, not a search pattern: the
            // reference says the schema cannot contain a string search pattern,
            // so "%" is matched literally and the result is empty.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetColumnPrivileges(
                stmt,
                TableFilter.Null,
                TableFilter.Nts("d%"),
                TableFilter.Nts("customers"),
                TableFilter.Null);
        }),
        new("sql_column_privileges_table", 5, "flex", "portable", context =>
        {
            // TableName "customers" with SQL_NTS and a null column: one table's
            // column privileges.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetColumnPrivileges(
                stmt,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Nts("customers"),
                TableFilter.Null);
        }),
        new("sql_column_privileges_table_percent_literal", 5, "flex", "portable", context =>
        {
            // TableName "custom%" is a literal value, not a search pattern: the
            // reference says the table cannot contain a string search pattern,
            // so "%" is matched literally and the result is empty.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetColumnPrivileges(
                stmt,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Nts("custom%"),
                TableFilter.Null);
        }),
        new("sql_column_privileges_table_no_match", 5, "flex", "portable", context =>
        {
            // A table name that does not exist: a successful, empty result
            // set, not an error.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetColumnPrivileges(
                stmt,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Nts("no_such_table_xyz"),
                TableFilter.Null);
        }),
        new("sql_column_privileges_column", 5, "flex", "portable", context =>
        {
            // ColumnName "name" with SQL_NTS: one column's privileges.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetColumnPrivileges(
                stmt,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Nts("customers"),
                TableFilter.Nts("name"));
        }),
        new("sql_column_privileges_column_pattern_percent", 5, "flex", "portable", context =>
        {
            // ColumnName "cust%" is a search pattern: "%" matches the rest of
            // the column name (customer_id).
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetColumnPrivileges(
                stmt,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Nts("customers"),
                TableFilter.Nts("cust%"));
        }),
        new("sql_column_privileges_column_pattern_underscore", 5, "flex", "portable", context =>
        {
            // ColumnName "ratin_" uses "_" as a single-character wildcard: it
            // matches rating.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetColumnPrivileges(
                stmt,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Nts("customers"),
                TableFilter.Nts("ratin_"));
        }),
        new("sql_column_privileges_column_no_match", 5, "flex", "portable", context =>
        {
            // A column name that does not exist: a successful, empty result
            // set, not an error.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetColumnPrivileges(
                stmt,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Nts("customers"),
                TableFilter.Nts("no_such_column_xyz"));
        }),
        new("sql_column_privileges_combined", 5, "flex", "portable", context =>
        {
            // The catalog/schema/table are literal and the column is a
            // pattern; all four given together are a conjunction over the
            // sample table.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetColumnPrivileges(
                stmt,
                TableFilter.Nts("flex_odbc_test"),
                TableFilter.Nts("dbo"),
                TableFilter.Nts("customers"),
                TableFilter.Nts("name"));
        }),
        new("sql_column_privileges_null_vs_empty", 5, "flex", "portable", context =>
        {
            // A null ColumnName is unconstrained, so the call lists every column
            // privilege for the table. A valid zero-length ColumnName is a
            // pattern that matches only the empty column name, so it returns an
            // empty result. The first call leaves its cursor open, so close it
            // before the second catalog call (a catalog call on an open cursor
            // is 24000).
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetColumnPrivileges(
                stmt,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Nts("customers"),
                TableFilter.Null);
            context.CloseCursor(stmt, ["return"]);
            context.GetColumnPrivileges(
                stmt,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Nts("customers"),
                TableFilter.Nts(""));
        }),
        new("sql_column_privileges_table_name_null", 5, "flex", "portable", context =>
        {
            // TableName cannot be a null pointer: the reference's HY009 for the
            // TableName argument (not conditioned on METADATA_ID).
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetColumnPrivileges(
                stmt,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Null,
                ["return", "sql_state"]);
        }),
        new("sql_column_privileges_negative_length", 5, "flex", "dm", context =>
        {
            // A negative name length other than SQL_NTS is invalid. The
            // reference annotates HY090 as Driver Manager.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetColumnPrivileges(
                stmt,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Nts("customers"),
                TableFilter.Explicit("name", -5),
                ["return", "sql_state"]);
        }),
        new("sql_column_privileges_open_cursor", 5, "flex", "portable", context =>
        {
            // A cursor is open on the statement (SQLExecDirect, no fetch yet).
            // A catalog call must report invalid cursor state rather than
            // replace or close the open cursor.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectCustomers);
            context.GetColumnPrivileges(
                stmt,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Nts("customers"),
                TableFilter.Null,
                ["return", "sql_state"]);
        }),
        new("sql_column_privileges_after_prepare", 5, "flex", "portable", context =>
        {
            // A catalog call replaces the statement's query state. The helper
            // leaves the catalog cursor open (readResult false), then the
            // recorded SQLCloseCursor closes it so replay reproduces the same
            // cursor state. SQLExecute then shows whether the prepared
            // statement survived.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.Prepare(stmt, SelectCustomers);
            context.GetColumnPrivileges(
                stmt,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Nts("customers"),
                TableFilter.Null,
                readResult: false);
            context.CloseCursor(stmt, ["return"]);
            context.Execute(stmt, match: ["return", "sql_state"]);
        }),
        new("sql_column_privileges_then_metadata", 5, "flex", "portable", context =>
        {
            // The catalog call installs the IRD, so SQLNumResultCols and
            // SQLDescribeCol report the eight reference columns. Only the
            // return codes are matched; the column metadata is
            // backend-specific and reference-only.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetColumnPrivileges(
                stmt,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Nts("customers"),
                TableFilter.Null,
                readResult: false);
            context.NumResultCols(stmt, out _, ["return"]);
            for (ushort column = 1; column <= 8; column++)
            {
                context.DescribeCol(stmt, column, out _, match: ["return"]);
            }
        }),
        new("sql_column_privileges_then_fetch", 5, "flex", "portable", context =>
        {
            // The catalog result set is read with SQLFetch and SQLGetData
            // like any other cursor. The helper leaves the cursor untouched
            // so these steps are the recorded reads; only the return codes
            // are matched.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetColumnPrivileges(
                stmt,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Nts("customers"),
                TableFilter.Null,
                readResult: false);
            context.Fetch(stmt, match: ["return"]);
            context.GetData(stmt, 1, Odbc.SQL_C_CHAR, 256, ["return"]);
        }),
        new("sql_column_privileges_after_disconnect", 5, "flex", "portable", context =>
        {
            // ADR 0045 D1: SQLDisconnect invalidates the connection's live statements.
            (_, IntPtr dbc, IntPtr stmt) = SetupWithStatement(context);
            context.Disconnect(dbc);
            context.GetColumnPrivileges(
                stmt,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Nts("customers"),
                TableFilter.Null,
                ["return", "sql_state"]);
        }),
        new("sql_column_privileges_stale_handle", 5, "flex", "dm", context =>
        {
            // The Driver Manager rejects a freed statement handle before the
            // driver sees the call.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.FreeHandle(Odbc.SQL_HANDLE_STMT, stmt);
            context.GetColumnPrivileges(
                stmt,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Nts("customers"),
                TableFilter.Null,
                ["return"]);
        }),
        new("sql_column_privileges_null_handle", 5, "flex", "dm", context =>
        {
            // The Driver Manager screens a null statement handle.
            context.GetColumnPrivileges(
                IntPtr.Zero,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Nts("customers"),
                TableFilter.Null,
                ["return"],
                handleName: "null");
        }),
    ];
}
