namespace SqlServerBaseline;

internal static partial class Scenarios
{
    // SQLProcedureColumns (Phase 5, ANSI). Like SQLProcedures this catalog is
    // sidecar-backed: the host forwards the four filters and the backend
    // supplies the procedure-column rows. The SQL Server capture is the oracle
    // for the call's shape, the four filter kinds, literal-catalog versus
    // search-pattern behavior, NULL/empty behavior, sequence rules, and the
    // 19 reference result-set columns; the row values are backend-specific and
    // reference-only. The helper reads the result set outside the recorded
    // steps and keeps only rows for the baseline's two procedures, so no
    // fixture step matches a value.
    //
    // CatalogName is a literal value; SchemaName, ProcName, and ColumnName are
    // string search patterns. All four names may be null: SQL_ATTR_METADATA_ID
    // is not implemented and defaults to SQL_FALSE, so the reference's HY009
    // (which requires SQL_TRUE) does not apply.
    internal static IReadOnlyList<ScenarioDefinition> ProcedureColumns { get; } =
    [
        new("sql_procedure_columns_all", 5, "flex", "portable", context =>
        {
            // All four filters are null: every procedure column in the
            // requested range, with the reference's 19 columns.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetProcedureColumns(
                stmt,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Null);
        }),
        new("sql_procedure_columns_catalog", 5, "flex", "portable", context =>
        {
            // CatalogName "flex_odbc_test" with null schema, procedure, and
            // column: the loaded database's procedure columns.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetProcedureColumns(
                stmt,
                TableFilter.Nts("flex_odbc_test"),
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Null);
        }),
        new("sql_procedure_columns_catalog_no_match", 5, "flex", "portable", context =>
        {
            // A catalog name that does not exist: a successful, empty result
            // set, not an error.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetProcedureColumns(
                stmt,
                TableFilter.Nts("no_such_catalog_xyz"),
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Null);
        }),
        new("sql_procedure_columns_catalog_percent_literal", 5, "flex", "portable", context =>
        {
            // CatalogName "fl%" is a literal value, not a search pattern: the
            // reference says the catalog cannot contain a string search
            // pattern, so "%" is matched literally and the result is empty.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetProcedureColumns(
                stmt,
                TableFilter.Nts("fl%"),
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Null);
        }),
        new("sql_procedure_columns_schema", 5, "flex", "portable", context =>
        {
            // SchemaName "dbo" with null procedure and column: the sample
            // schema's procedure columns.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetProcedureColumns(
                stmt,
                TableFilter.Null,
                TableFilter.Nts("dbo"),
                TableFilter.Null,
                TableFilter.Null);
        }),
        new("sql_procedure_columns_schema_pattern_percent", 5, "flex", "portable", context =>
        {
            // SchemaName "d%" is a search pattern: it matches dbo, so the
            // sample procedure columns are returned.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetProcedureColumns(
                stmt,
                TableFilter.Null,
                TableFilter.Nts("d%"),
                TableFilter.Null,
                TableFilter.Null);
        }),
        new("sql_procedure_columns_schema_no_match", 5, "flex", "portable", context =>
        {
            // A schema name that does not exist: a successful, empty result
            // set, not an error.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetProcedureColumns(
                stmt,
                TableFilter.Null,
                TableFilter.Nts("no_such_schema_xyz"),
                TableFilter.Null,
                TableFilter.Null);
        }),
        new("sql_procedure_columns_proc", 5, "flex", "portable", context =>
        {
            // ProcName "usp_customers" with SQL_NTS: one procedure's columns.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetProcedureColumns(
                stmt,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Nts("usp_customers"),
                TableFilter.Null);
        }),
        new("sql_procedure_columns_proc_pattern_percent", 5, "flex", "portable", context =>
        {
            // ProcName "usp_%" is a search pattern: "%" matches the rest of
            // both sample procedure names.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetProcedureColumns(
                stmt,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Nts("usp_%"),
                TableFilter.Null);
        }),
        new("sql_procedure_columns_proc_pattern_underscore", 5, "flex", "portable", context =>
        {
            // ProcName "usp_customer_" uses "_" as a single-character
            // wildcard: it matches usp_customers and not usp_orders.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetProcedureColumns(
                stmt,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Nts("usp_customer_"),
                TableFilter.Null);
        }),
        new("sql_procedure_columns_proc_no_match", 5, "flex", "portable", context =>
        {
            // A procedure name that does not exist: a successful, empty result
            // set, not an error.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetProcedureColumns(
                stmt,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Nts("no_such_proc_xyz"),
                TableFilter.Null);
        }),
        new("sql_procedure_columns_column", 5, "flex", "portable", context =>
        {
            // ColumnName "@RETURN_VALUE" of the sample procedure. SQL Server
            // reports the return value as that row's column name.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetProcedureColumns(
                stmt,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Nts("usp_customers"),
                TableFilter.Nts("@RETURN_VALUE"));
        }),
        new("sql_procedure_columns_column_pattern_percent", 5, "flex", "portable", context =>
        {
            // ColumnName "@RETURN%" is a search pattern: "%" matches the rest
            // of the return-value column name.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetProcedureColumns(
                stmt,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Nts("usp_customers"),
                TableFilter.Nts("@RETURN%"));
        }),
        new("sql_procedure_columns_column_pattern_underscore", 5, "flex", "portable", context =>
        {
            // ColumnName "@RETURN_VALU_" uses "_" as a single-character
            // wildcard: it matches @RETURN_VALUE.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetProcedureColumns(
                stmt,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Nts("usp_customers"),
                TableFilter.Nts("@RETURN_VALU_"));
        }),
        new("sql_procedure_columns_column_no_match", 5, "flex", "portable", context =>
        {
            // A column name that does not exist: a successful, empty result
            // set, not an error.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetProcedureColumns(
                stmt,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Nts("usp_customers"),
                TableFilter.Nts("no_such_column_xyz"));
        }),
        new("sql_procedure_columns_null_vs_empty", 5, "flex", "portable", context =>
        {
            // Null filters are unconstrained, so the all-null call lists every
            // procedure column. A valid zero-length ProcName is a pattern that
            // matches only the empty procedure name, so it returns an empty
            // result. The first call leaves its cursor open, so close it before
            // the second catalog call (a catalog call on an open cursor is
            // 24000).
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetProcedureColumns(
                stmt,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Null);
            context.CloseCursor(stmt, ["return"]);
            context.GetProcedureColumns(
                stmt,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Nts(""),
                TableFilter.Null);
        }),
        new("sql_procedure_columns_negative_length", 5, "flex", "dm", context =>
        {
            // A negative name length other than SQL_NTS is invalid. The
            // reference annotates HY090 as Driver Manager.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetProcedureColumns(
                stmt,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Explicit("usp_customers", -5),
                TableFilter.Null,
                ["return", "sql_state"]);
        }),
        new("sql_procedure_columns_open_cursor", 5, "flex", "portable", context =>
        {
            // A cursor is open on the statement (SQLExecDirect, no fetch yet).
            // A catalog call must report invalid cursor state rather than
            // replace or close the open cursor.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectCustomers);
            context.GetProcedureColumns(
                stmt,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Null,
                ["return", "sql_state"]);
        }),
        new("sql_procedure_columns_after_prepare", 5, "flex", "portable", context =>
        {
            // A catalog call replaces the statement's query state. The helper
            // leaves the catalog cursor open (readResult false), then the
            // recorded SQLCloseCursor closes it so replay reproduces the same
            // cursor state. SQLExecute then shows whether the prepared
            // statement survived.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.Prepare(stmt, SelectCustomers);
            context.GetProcedureColumns(
                stmt,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Null,
                readResult: false);
            context.CloseCursor(stmt, ["return"]);
            context.Execute(stmt, match: ["return", "sql_state"]);
        }),
        new("sql_procedure_columns_then_metadata", 5, "flex", "portable", context =>
        {
            // The catalog call installs the IRD, so SQLNumResultCols and
            // SQLDescribeCol report the 19 reference columns. Only the return
            // codes are matched; the column metadata is backend-specific and
            // reference-only.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetProcedureColumns(
                stmt,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Null,
                readResult: false);
            context.NumResultCols(stmt, out _, ["return"]);
            for (ushort column = 1; column <= 19; column++)
            {
                context.DescribeCol(stmt, column, out _, match: ["return"]);
            }
        }),
        new("sql_procedure_columns_then_fetch", 5, "flex", "portable", context =>
        {
            // The catalog result set is read with SQLFetch and SQLGetData like
            // any other cursor. The helper leaves the cursor untouched so these
            // steps are the recorded reads; only the return codes are matched.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetProcedureColumns(
                stmt,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Null,
                readResult: false);
            context.Fetch(stmt, match: ["return"]);
            context.GetData(stmt, 1, Odbc.SQL_C_CHAR, 256, ["return"]);
        }),
        new("sql_procedure_columns_after_disconnect", 5, "flex", "portable", context =>
        {
            // ADR 0045 D1: SQLDisconnect invalidates the connection's live statements.
            (_, IntPtr dbc, IntPtr stmt) = SetupWithStatement(context);
            context.Disconnect(dbc);
            context.GetProcedureColumns(
                stmt,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Null,
                ["return", "sql_state"]);
        }),
        new("sql_procedure_columns_stale_handle", 5, "flex", "dm", context =>
        {
            // The Driver Manager rejects a freed statement handle before the
            // driver sees the call.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.FreeHandle(Odbc.SQL_HANDLE_STMT, stmt);
            context.GetProcedureColumns(
                stmt,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Null,
                ["return"]);
        }),
        new("sql_procedure_columns_null_handle", 5, "flex", "dm", context =>
        {
            // The Driver Manager screens a null statement handle.
            context.GetProcedureColumns(
                IntPtr.Zero,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Null,
                ["return"],
                handleName: "null");
        }),
        new("sql_procedure_columns_catalog_empty", 5, "flex", "portable", context =>
        {
            // CatalogName "" is an ordinary literal argument that denotes
            // procedures without a catalog. SQL Server gives every procedure a
            // catalog, so its capture is a successful empty result; the sample
            // backends report a NULL PROCEDURE_CAT, so "" selects their
            // procedures. Row counts stay reference-only and are never matched.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetProcedureColumns(
                stmt,
                TableFilter.Nts(""),
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Null);
        }),
    ];
}
