namespace SqlServerBaseline;

internal static partial class Scenarios
{
    // SQLSpecialColumns (Phase 5, ANSI). Like the other catalog functions this
    // is sidecar-backed: the host forwards IdentifierType, the three name
    // filters, Scope, and Nullable, and the backend supplies the eight-column
    // result set ordered by SCOPE. The SQL Server capture is the oracle for
    // the call's shape, the IdentifierType/Scope/Nullable values, filter
    // behavior, sequence rules, and the result-set columns; the row values are
    // backend-specific and reference-only. The helper reads the result set
    // outside the recorded steps and keeps every row, so no fixture step
    // matches a value.
    //
    // TableName is required (a null pointer is the reference's HY009) and all
    // three names are literal values, not search patterns. The identifier,
    // scope, and nullability values are forwarded verbatim; only IdentifierType
    // has an approved direct-FFI host check (HY097), which the Driver Manager
    // also screens in the capture, so the invalid-value scenarios are dm-only.
    internal static IReadOnlyList<ScenarioDefinition> SpecialColumns { get; } =
    [
        new("sql_special_columns_best_rowid_customers", 5, "flex", "portable", context =>
        {
            // The optimal row identifier of "customers": IdentifierType
            // SQL_BEST_ROWID, catalog/schema null, Scope SQL_SCOPE_CURROW, and
            // Nullable SQL_NO_NULLS.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetSpecialColumns(
                stmt,
                Odbc.SQL_BEST_ROWID,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Nts("customers"),
                Odbc.SQL_SCOPE_CURROW,
                Odbc.SQL_NO_NULLS);
        }),
        new("sql_special_columns_best_rowid_orders", 5, "flex", "portable", context =>
        {
            // The second sample table's row identifier.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetSpecialColumns(
                stmt,
                Odbc.SQL_BEST_ROWID,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Nts("orders"),
                Odbc.SQL_SCOPE_CURROW,
                Odbc.SQL_NO_NULLS);
        }),
        new("sql_special_columns_rowver", 5, "flex", "portable", context =>
        {
            // IdentifierType SQL_ROWVER asks for automatically updated
            // columns; the fixture tables declare none, so the capture shows
            // whether SQL Server reports an empty result set.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetSpecialColumns(
                stmt,
                Odbc.SQL_ROWVER,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Nts("customers"),
                Odbc.SQL_SCOPE_CURROW,
                Odbc.SQL_NO_NULLS);
        }),
        new("sql_special_columns_nullable", 5, "flex", "portable", context =>
        {
            // Nullable SQL_NULLABLE asks for special columns even when they can
            // be NULL, the other value of the Nullable argument.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetSpecialColumns(
                stmt,
                Odbc.SQL_BEST_ROWID,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Nts("customers"),
                Odbc.SQL_SCOPE_CURROW,
                Odbc.SQL_NULLABLE);
        }),
        new("sql_special_columns_scope_transaction", 5, "flex", "portable", context =>
        {
            // Scope SQL_SCOPE_TRANSACTION requests a transaction-lifetime
            // rowid; the result may report a greater scope.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetSpecialColumns(
                stmt,
                Odbc.SQL_BEST_ROWID,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Nts("customers"),
                Odbc.SQL_SCOPE_TRANSACTION,
                Odbc.SQL_NO_NULLS);
        }),
        new("sql_special_columns_scope_session", 5, "flex", "portable", context =>
        {
            // Scope SQL_SCOPE_SESSION requests a session-lifetime rowid.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetSpecialColumns(
                stmt,
                Odbc.SQL_BEST_ROWID,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Nts("customers"),
                Odbc.SQL_SCOPE_SESSION,
                Odbc.SQL_NO_NULLS);
        }),
        new("sql_special_columns_catalog", 5, "flex", "portable", context =>
        {
            // CatalogName "flex_odbc_test" matches the loaded database.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetSpecialColumns(
                stmt,
                Odbc.SQL_BEST_ROWID,
                TableFilter.Nts("flex_odbc_test"),
                TableFilter.Null,
                TableFilter.Nts("customers"),
                Odbc.SQL_SCOPE_CURROW,
                Odbc.SQL_NO_NULLS);
        }),
        new("sql_special_columns_catalog_no_match", 5, "flex", "portable", context =>
        {
            // A catalog name that does not exist: a successful, empty result
            // set, not an error.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetSpecialColumns(
                stmt,
                Odbc.SQL_BEST_ROWID,
                TableFilter.Nts("no_such_catalog_xyz"),
                TableFilter.Null,
                TableFilter.Nts("customers"),
                Odbc.SQL_SCOPE_CURROW,
                Odbc.SQL_NO_NULLS);
        }),
        new("sql_special_columns_schema", 5, "flex", "portable", context =>
        {
            // SchemaName "dbo" matches the sample catalog's schema.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetSpecialColumns(
                stmt,
                Odbc.SQL_BEST_ROWID,
                TableFilter.Null,
                TableFilter.Nts("dbo"),
                TableFilter.Nts("customers"),
                Odbc.SQL_SCOPE_CURROW,
                Odbc.SQL_NO_NULLS);
        }),
        new("sql_special_columns_schema_no_match", 5, "flex", "portable", context =>
        {
            // A schema name that does not exist: a successful, empty result
            // set, not an error.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetSpecialColumns(
                stmt,
                Odbc.SQL_BEST_ROWID,
                TableFilter.Null,
                TableFilter.Nts("no_such_schema_xyz"),
                TableFilter.Nts("customers"),
                Odbc.SQL_SCOPE_CURROW,
                Odbc.SQL_NO_NULLS);
        }),
        new("sql_special_columns_null_vs_empty_names", 5, "flex", "portable", context =>
        {
            // The base scenarios pass null catalog/schema pointers (no
            // constraint). A zero-length name is literal: "" catalog and ""
            // schema each denote a table with no catalog/schema, so they can
            // produce a successful empty result rather than an error.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetSpecialColumns(
                stmt,
                Odbc.SQL_BEST_ROWID,
                TableFilter.Nts(""),
                TableFilter.Null,
                TableFilter.Nts("customers"),
                Odbc.SQL_SCOPE_CURROW,
                Odbc.SQL_NO_NULLS);
            context.CloseCursor(stmt);
            context.GetSpecialColumns(
                stmt,
                Odbc.SQL_BEST_ROWID,
                TableFilter.Null,
                TableFilter.Nts(""),
                TableFilter.Nts("customers"),
                Odbc.SQL_SCOPE_CURROW,
                Odbc.SQL_NO_NULLS);
        }),
        new("sql_special_columns_no_match", 5, "flex", "portable", context =>
        {
            // A table name that does not exist: a successful, empty result
            // set, not an error.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetSpecialColumns(
                stmt,
                Odbc.SQL_BEST_ROWID,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Nts("no_such_table_xyz"),
                Odbc.SQL_SCOPE_CURROW,
                Odbc.SQL_NO_NULLS);
        }),
        new("sql_special_columns_table_percent_literal", 5, "flex", "portable", context =>
        {
            // TableName "c%" is a literal value, not a search pattern: the
            // reference says the names cannot contain a string search pattern,
            // so "%" is matched literally and the result is empty.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetSpecialColumns(
                stmt,
                Odbc.SQL_BEST_ROWID,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Nts("c%"),
                Odbc.SQL_SCOPE_CURROW,
                Odbc.SQL_NO_NULLS);
        }),
        new("sql_special_columns_table_underscore_literal", 5, "flex", "portable", context =>
        {
            // TableName "order_" would match "orders" if "_" were a wildcard.
            // The names are literal, so "_" matches itself and the result is
            // empty.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetSpecialColumns(
                stmt,
                Odbc.SQL_BEST_ROWID,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Nts("order_"),
                Odbc.SQL_SCOPE_CURROW,
                Odbc.SQL_NO_NULLS);
        }),
        new("sql_special_columns_invalid_identifier_type", 5, "flex", "dm", context =>
        {
            // IdentifierType 0 is neither SQL_BEST_ROWID nor SQL_ROWVER. The
            // reference annotates HY097 as Driver Manager; the approved
            // host-side direct-FFI check returns the same SQLSTATE, so this is
            // reference-only and never replays.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetSpecialColumns(
                stmt,
                0,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Nts("customers"),
                Odbc.SQL_SCOPE_CURROW,
                Odbc.SQL_NO_NULLS,
                ["return", "sql_state"]);
        }),
        new("sql_special_columns_invalid_scope", 5, "flex", "dm", context =>
        {
            // Scope 99 is out of range. The reference annotates HY098 as
            // Driver Manager, and the host forwards Scope verbatim, so this is
            // reference-only.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetSpecialColumns(
                stmt,
                Odbc.SQL_BEST_ROWID,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Nts("customers"),
                99,
                Odbc.SQL_NO_NULLS,
                ["return", "sql_state"]);
        }),
        new("sql_special_columns_invalid_nullable", 5, "flex", "dm", context =>
        {
            // Nullable 99 is out of range. The reference annotates HY099 as
            // Driver Manager, and the host forwards Nullable verbatim, so this
            // is reference-only.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetSpecialColumns(
                stmt,
                Odbc.SQL_BEST_ROWID,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Nts("customers"),
                Odbc.SQL_SCOPE_CURROW,
                99,
                ["return", "sql_state"]);
        }),
        new("sql_special_columns_open_cursor", 5, "flex", "portable", context =>
        {
            // A cursor is open on the statement (SQLExecDirect, no fetch yet).
            // A catalog call must report invalid cursor state rather than
            // replace or close the open cursor.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectCustomers);
            context.GetSpecialColumns(
                stmt,
                Odbc.SQL_BEST_ROWID,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Nts("customers"),
                Odbc.SQL_SCOPE_CURROW,
                Odbc.SQL_NO_NULLS,
                ["return", "sql_state"]);
        }),
        new("sql_special_columns_after_prepare", 5, "flex", "portable", context =>
        {
            // A catalog call replaces the statement's query state. The helper
            // leaves the catalog cursor open (readResult false), then the
            // recorded SQLCloseCursor closes it so replay reproduces the same
            // cursor state. SQLExecute then shows whether the prepared
            // statement survived.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.Prepare(stmt, SelectCustomers);
            context.GetSpecialColumns(
                stmt,
                Odbc.SQL_BEST_ROWID,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Nts("customers"),
                Odbc.SQL_SCOPE_CURROW,
                Odbc.SQL_NO_NULLS,
                readResult: false);
            context.CloseCursor(stmt, ["return"]);
            context.Execute(stmt, match: ["return", "sql_state"]);
        }),
        new("sql_special_columns_then_metadata", 5, "flex", "portable", context =>
        {
            // The catalog call installs the IRD, so SQLNumResultCols and
            // SQLDescribeCol report the eight reference columns. Only the
            // return codes are matched; the column metadata is
            // backend-specific and reference-only.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetSpecialColumns(
                stmt,
                Odbc.SQL_BEST_ROWID,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Nts("customers"),
                Odbc.SQL_SCOPE_CURROW,
                Odbc.SQL_NO_NULLS,
                readResult: false);
            context.NumResultCols(stmt, out _, ["return"]);
            for (ushort column = 1; column <= 8; column++)
            {
                context.DescribeCol(stmt, column, out _, match: ["return"]);
            }
        }),
        new("sql_special_columns_then_fetch", 5, "flex", "portable", context =>
        {
            // The catalog result set is read with SQLFetch and SQLGetData
            // like any other cursor. The helper leaves the cursor untouched
            // so these steps are the recorded reads; only the return codes
            // are matched.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetSpecialColumns(
                stmt,
                Odbc.SQL_BEST_ROWID,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Nts("customers"),
                Odbc.SQL_SCOPE_CURROW,
                Odbc.SQL_NO_NULLS,
                readResult: false);
            context.Fetch(stmt, match: ["return"]);
            context.GetData(stmt, 1, Odbc.SQL_C_CHAR, 256, ["return"]);
        }),
        new("sql_special_columns_negative_length", 5, "flex", "dm", context =>
        {
            // A negative name length other than SQL_NTS is invalid. The
            // reference annotates HY090 as Driver Manager.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetSpecialColumns(
                stmt,
                Odbc.SQL_BEST_ROWID,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Explicit("customers", -5),
                Odbc.SQL_SCOPE_CURROW,
                Odbc.SQL_NO_NULLS,
                ["return", "sql_state"]);
        }),
        new("sql_special_columns_null_table", 5, "flex", "dm", context =>
        {
            // The reference says TableName cannot be a null pointer (HY009);
            // the Driver Manager screens it before the driver sees the call.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.GetSpecialColumns(
                stmt,
                Odbc.SQL_BEST_ROWID,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Null,
                Odbc.SQL_SCOPE_CURROW,
                Odbc.SQL_NO_NULLS,
                ["return", "sql_state"]);
        }),
        new("sql_special_columns_null_handle", 5, "flex", "dm", context =>
        {
            // The Driver Manager screens a null statement handle.
            context.GetSpecialColumns(
                IntPtr.Zero,
                Odbc.SQL_BEST_ROWID,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Nts("customers"),
                Odbc.SQL_SCOPE_CURROW,
                Odbc.SQL_NO_NULLS,
                ["return"],
                handleName: "null");
        }),
        new("sql_special_columns_stale_handle", 5, "flex", "dm", context =>
        {
            // The Driver Manager rejects a freed statement handle before the
            // driver sees the call.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.FreeHandle(Odbc.SQL_HANDLE_STMT, stmt);
            context.GetSpecialColumns(
                stmt,
                Odbc.SQL_BEST_ROWID,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Nts("customers"),
                Odbc.SQL_SCOPE_CURROW,
                Odbc.SQL_NO_NULLS,
                ["return"]);
        }),
        new("sql_special_columns_after_disconnect", 5, "flex", "portable", context =>
        {
            // ADR 0045 D1: SQLDisconnect invalidates the connection's live statements.
            (_, IntPtr dbc, IntPtr stmt) = SetupWithStatement(context);
            context.Disconnect(dbc);
            context.GetSpecialColumns(
                stmt,
                Odbc.SQL_BEST_ROWID,
                TableFilter.Null,
                TableFilter.Null,
                TableFilter.Nts("customers"),
                Odbc.SQL_SCOPE_CURROW,
                Odbc.SQL_NO_NULLS,
                ["return", "sql_state"]);
        }),
    ];
}
