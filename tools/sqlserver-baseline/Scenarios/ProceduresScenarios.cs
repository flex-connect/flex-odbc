namespace SqlServerBaseline;

internal static partial class Scenarios
{
    // SQLProcedures (Phase 5, ANSI). Like SQLTables/SQLColumns/
    // SQLPrimaryKeys/SQLForeignKeys/SQLStatistics this catalog is
    // sidecar-backed: the host forwards the three filters and the backend
    // supplies the procedure rows. The SQL Server capture is the oracle for the
    // call's shape, the three filter kinds, pattern matching, NULL/empty
    // behavior, sequence rules, and the eight result-set columns; the row
    // values are backend-specific and reference-only. The helper reads the
    // result set outside the recorded steps and keeps only the baseline's two
    // procedures, so no fixture step matches a value.
    //
    // CatalogName is a literal value; SchemaName and ProcName are string search
    // patterns. Unlike SQLStatistics/SQLForeignKeys, all three names may be
    // null: a null filter leaves that dimension unconstrained, so the all-null
    // call is the unfiltered list, not HY009.
    internal static IReadOnlyList<ScenarioDefinition> Procedures { get; } =
    [
        new("sql_procedures_all", 5, "flex", "portable", context =>
        {
            // All three filters are null: every procedure in the catalog, with
            // the reference's eight columns.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetProcedures(
                stmt,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Null);
        }),
        new("sql_procedures_catalog", 5, "flex", "portable", context =>
        {
            // CatalogName "flex_odbc_test" with a null schema and procedure:
            // the loaded database's procedures.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetProcedures(
                stmt,
                TableFilter.Nts("flex_odbc_test"),
                TableFilter.Null,
                TableFilter.Null);
        }),
        new("sql_procedures_catalog_no_match", 5, "flex", "portable", context =>
        {
            // A catalog name that does not exist: a successful, empty result
            // set, not an error.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetProcedures(
                stmt,
                TableFilter.Nts("no_such_catalog_xyz"),
                TableFilter.Null,
                TableFilter.Null);
        }),
        new("sql_procedures_catalog_percent_literal", 5, "flex", "portable", context =>
        {
            // CatalogName "fl%" is a literal value, not a search pattern: the
            // reference says the catalog cannot contain a string search
            // pattern, so "%" is matched literally and the result is empty.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetProcedures(
                stmt,
                TableFilter.Nts("fl%"),
                TableFilter.Null,
                TableFilter.Null);
        }),
        new("sql_procedures_schema", 5, "flex", "portable", context =>
        {
            // SchemaName "dbo" with a null procedure: the sample schema's
            // procedures.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetProcedures(
                stmt,
                TableFilter.Null,
                TableFilter.Nts("dbo"),
                TableFilter.Null);
        }),
        new("sql_procedures_schema_pattern_percent", 5, "flex", "portable", context =>
        {
            // SchemaName "d%" is a search pattern: it matches dbo, so the
            // sample procedures are returned.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetProcedures(
                stmt,
                TableFilter.Null,
                TableFilter.Nts("d%"),
                TableFilter.Null);
        }),
        new("sql_procedures_schema_no_match", 5, "flex", "portable", context =>
        {
            // A schema name that does not exist: a successful, empty result
            // set, not an error.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetProcedures(
                stmt,
                TableFilter.Null,
                TableFilter.Nts("no_such_schema_xyz"),
                TableFilter.Null);
        }),
        new("sql_procedures_proc", 5, "flex", "portable", context =>
        {
            // ProcName "usp_customers" with SQL_NTS: one procedure.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetProcedures(
                stmt,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Nts("usp_customers"));
        }),
        new("sql_procedures_proc_pattern_percent", 5, "flex", "portable", context =>
        {
            // ProcName "usp_%" is a search pattern: "%" matches the rest of
            // both sample procedure names.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetProcedures(
                stmt,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Nts("usp_%"));
        }),
        new("sql_procedures_proc_pattern_underscore", 5, "flex", "portable", context =>
        {
            // ProcName "usp_customer_" uses "_" as a single-character
            // wildcard: it matches usp_customers and not usp_orders.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetProcedures(
                stmt,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Nts("usp_customer_"));
        }),
        new("sql_procedures_proc_no_match", 5, "flex", "portable", context =>
        {
            // A procedure name that does not exist: a successful, empty result
            // set, not an error.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetProcedures(
                stmt,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Nts("no_such_proc_xyz"));
        }),
        new("sql_procedures_null_vs_empty", 5, "flex", "portable", context =>
        {
            // Null filters are unconstrained, so the all-null call lists every
            // procedure. A valid zero-length ProcName is a pattern that matches
            // only the empty procedure name, so it returns an empty result.
            // The first call leaves its cursor open, so close it before the
            // second catalog call (a catalog call on an open cursor is 24000).
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetProcedures(
                stmt,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Null);
            context.CloseCursor(stmt, ["return"]);
            context.GetProcedures(
                stmt,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Nts(""));
        }),
        new("sql_procedures_negative_length", 5, "flex", "dm", context =>
        {
            // A negative name length other than SQL_NTS is invalid. The
            // reference annotates HY090 as Driver Manager.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetProcedures(
                stmt,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Explicit("usp_customers", -5),
                ["return", "sql_state"]);
        }),
        new("sql_procedures_open_cursor", 5, "flex", "portable", context =>
        {
            // A cursor is open on the statement (SQLExecDirect, no fetch yet).
            // A catalog call must report invalid cursor state rather than
            // replace or close the open cursor.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectCustomers);
            context.GetProcedures(
                stmt,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Null,
                ["return", "sql_state"]);
        }),
        new("sql_procedures_after_prepare", 5, "flex", "portable", context =>
        {
            // A catalog call replaces the statement's query state. The helper
            // leaves the catalog cursor open (readResult false), then the
            // recorded SQLCloseCursor closes it so replay reproduces the same
            // cursor state. SQLExecute then shows whether the prepared
            // statement survived.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.Prepare(stmt, SelectCustomers);
            context.GetProcedures(
                stmt,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Null,
                readResult: false);
            context.CloseCursor(stmt, ["return"]);
            context.Execute(stmt, match: ["return", "sql_state"]);
        }),
        new("sql_procedures_then_metadata", 5, "flex", "portable", context =>
        {
            // The catalog call installs the IRD, so SQLNumResultCols and
            // SQLDescribeCol report the eight reference columns. Only the
            // return codes are matched; the column metadata is
            // backend-specific and reference-only.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetProcedures(
                stmt,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Null,
                readResult: false);
            context.NumResultCols(stmt, out _, ["return"]);
            for (ushort column = 1; column <= 8; column++)
            {
                context.DescribeCol(stmt, column, out _, match: ["return"]);
            }
        }),
        new("sql_procedures_then_fetch", 5, "flex", "portable", context =>
        {
            // The catalog result set is read with SQLFetch and SQLGetData
            // like any other cursor. The helper leaves the cursor untouched
            // so these steps are the recorded reads; only the return codes
            // are matched.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetProcedures(
                stmt,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Null,
                readResult: false);
            context.Fetch(stmt, match: ["return"]);
            context.GetData(stmt, 1, Odbc.SQL_C_CHAR, 256, ["return"]);
        }),
        new("sql_procedures_after_disconnect", 5, "flex", "portable", context =>
        {
            // ADR 0045 D1: SQLDisconnect invalidates the connection's live statements.
            (_, IntPtr dbc, IntPtr stmt) = SetupWithStatement(context);
            context.Disconnect(dbc);
            context.GetProcedures(
                stmt,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Null,
                ["return", "sql_state"]);
        }),
        new("sql_procedures_stale_handle", 5, "flex", "dm", context =>
        {
            // The Driver Manager rejects a freed statement handle before the
            // driver sees the call.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.FreeHandle(Odbc.SQL_HANDLE_STMT, stmt);
            context.GetProcedures(
                stmt,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Null,
                ["return"]);
        }),
        new("sql_procedures_null_handle", 5, "flex", "dm", context =>
        {
            // The Driver Manager screens a null statement handle.
            context.GetProcedures(
                IntPtr.Zero,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Null,
                ["return"],
                handleName: "null");
        }),
    ];
}
