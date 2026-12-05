namespace SqlServerBaseline;

internal static partial class Scenarios
{
    // SQLForeignKeys (Phase 5, ANSI). Like SQLTables/SQLColumns/SQLPrimaryKeys
    // this catalog is sidecar-backed: the host forwards the six filters and
    // the backend supplies the foreign-key rows. The SQL Server capture is the
    // oracle for the call's shape, the three modes, filter behavior, sequence
    // rules, and the fourteen result-set columns; the row values are
    // backend-specific and reference-only. The helper reads the result set
    // outside the recorded steps and keeps only the sample catalog's tables,
    // so no fixture step matches a value.
    //
    // All six names are literal value arguments, not search patterns.
    // PKTableName and FKTableName may each be null to select one of the three
    // reference modes, but both may not be null at once (the reference's
    // HY009). The sample schema has orders.customer_id -> customers.customer_id
    // (FK_orders_customers -> PK_customers).
    internal static IReadOnlyList<ScenarioDefinition> ForeignKeys { get; } =
    [
        new("sql_foreign_keys_both_null", 5, "flex", "dm", context =>
        {
            // PKTableName and FKTableName are both null pointers. The
            // reference assigns that combination to HY009, so this captures
            // the required-argument behavior rather than an unfiltered list.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetForeignKeys(
                stmt,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Null,
                ["return", "sql_state"]);
        }),
        new("sql_foreign_keys_pk_table", 5, "flex", "portable", context =>
        {
            // PKTableName "customers" with SQL_NTS, everything else null:
            // foreign keys in other tables that refer to the customers
            // primary key.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetForeignKeys(
                stmt,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Nts("customers"),
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Null);
        }),
        new("sql_foreign_keys_fk_table", 5, "flex", "portable", context =>
        {
            // FKTableName "orders" with SQL_NTS, everything else null: the
            // foreign keys in orders and the primary keys they refer to.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetForeignKeys(
                stmt,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Nts("orders"));
        }),
        new("sql_foreign_keys_both_tables", 5, "flex", "portable", context =>
        {
            // Both table names given: the one foreign key in orders that
            // refers to the customers primary key.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetForeignKeys(
                stmt,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Nts("customers"),
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Nts("orders"));
        }),
        new("sql_foreign_keys_pk_table_wildcard", 5, "flex", "portable", context =>
        {
            // PKTableName "c%" is a literal value, not a search pattern: the
            // reference says the names cannot contain a string search pattern,
            // so "%" is matched literally and the result is empty.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetForeignKeys(
                stmt,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Nts("c%"),
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Null);
        }),
        new("sql_foreign_keys_schema", 5, "flex", "portable", context =>
        {
            // Both schema names "dbo" with both table names: schema match on
            // each side of the key.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetForeignKeys(
                stmt,
                TableFilter.Null,
                TableFilter.Nts("dbo"),
                TableFilter.Nts("customers"),
                TableFilter.Null,
                TableFilter.Nts("dbo"),
                TableFilter.Nts("orders"));
        }),
        new("sql_foreign_keys_schema_no_match", 5, "flex", "portable", context =>
        {
            // A foreign-key schema that does not exist: a successful, empty
            // result set, not an error.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetForeignKeys(
                stmt,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Nts("no_such_schema_xyz"),
                TableFilter.Nts("orders"));
        }),
        new("sql_foreign_keys_catalog", 5, "flex", "portable", context =>
        {
            // Both catalogs "flex_odbc_test" with both table names: catalog
            // match on each side of the key.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetForeignKeys(
                stmt,
                TableFilter.Nts("flex_odbc_test"),
                TableFilter.Null,
                TableFilter.Nts("customers"),
                TableFilter.Nts("flex_odbc_test"),
                TableFilter.Null,
                TableFilter.Nts("orders"));
        }),
        new("sql_foreign_keys_catalog_no_match", 5, "flex", "portable", context =>
        {
            // A foreign-key catalog that does not exist: a successful, empty
            // result set, not an error.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetForeignKeys(
                stmt,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Nts("no_such_catalog_xyz"),
                TableFilter.Null,
                TableFilter.Nts("orders"));
        }),
        new("sql_foreign_keys_no_match", 5, "flex", "portable", context =>
        {
            // A foreign-key table that does not exist: a successful, empty
            // result set, not an error.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetForeignKeys(
                stmt,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Nts("no_such_table_xyz"));
        }),
        new("sql_foreign_keys_null_vs_empty", 5, "flex", "dm", context =>
        {
            // Both table names null is the reference's HY009; a valid
            // zero-length FKTableName is literal and matches only the empty
            // table name, with the null PK side unconstrained. Existing
            // catalog precedent keeps null-vs-empty in one scenario.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetForeignKeys(
                stmt,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Null,
                ["return", "sql_state"]);
            context.GetForeignKeys(
                stmt,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Nts(""));
        }),
        new("sql_foreign_keys_negative_length", 5, "flex", "dm", context =>
        {
            // A negative name length other than SQL_NTS is invalid. The
            // reference annotates HY090 as Driver Manager.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetForeignKeys(
                stmt,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Explicit("orders", -5),
                ["return", "sql_state"]);
        }),
        new("sql_foreign_keys_open_cursor", 5, "flex", "portable", context =>
        {
            // A cursor is open on the statement (SQLExecDirect, no fetch
            // yet). A catalog call must report invalid cursor state rather
            // than replace or close the open cursor.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectCustomers);
            context.GetForeignKeys(
                stmt,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Nts("orders"),
                ["return", "sql_state"]);
        }),
        new("sql_foreign_keys_after_prepare", 5, "flex", "portable", context =>
        {
            // A catalog call replaces the statement's query state. The helper
            // leaves the catalog cursor open (readResult false), then the
            // recorded SQLCloseCursor closes it so replay reproduces the same
            // cursor state. SQLExecute then shows whether the prepared
            // statement survived.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.Prepare(stmt, SelectCustomers);
            context.GetForeignKeys(
                stmt,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Nts("orders"),
                readResult: false);
            context.CloseCursor(stmt, ["return"]);
            context.Execute(stmt, match: ["return", "sql_state"]);
        }),
        new("sql_foreign_keys_then_metadata", 5, "flex", "portable", context =>
        {
            // The catalog call installs the IRD, so SQLNumResultCols and
            // SQLDescribeCol report the fourteen reference columns. Only the
            // return codes are matched; the column metadata is
            // backend-specific and reference-only.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetForeignKeys(
                stmt,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Nts("orders"),
                readResult: false);
            context.NumResultCols(stmt, out _, ["return"]);
            for (ushort column = 1; column <= 14; column++)
            {
                context.DescribeCol(stmt, column, out _, match: ["return"]);
            }
        }),
        new("sql_foreign_keys_then_fetch", 5, "flex", "portable", context =>
        {
            // The catalog result set is read with SQLFetch and SQLGetData
            // like any other cursor. The helper leaves the cursor untouched
            // so these steps are the recorded reads; only the return codes
            // are matched.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetForeignKeys(
                stmt,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Nts("orders"),
                readResult: false);
            context.Fetch(stmt, match: ["return"]);
            context.GetData(stmt, 1, Odbc.SQL_C_CHAR, 256, ["return"]);
        }),
        new("sql_foreign_keys_null_handle", 5, "flex", "dm", context =>
        {
            // The Driver Manager screens a null statement handle.
            context.GetForeignKeys(
                IntPtr.Zero,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Nts("orders"),
                ["return"],
                handleName: "null");
        }),
    ];
}
