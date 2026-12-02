namespace SqlServerBaseline;

internal static partial class Scenarios
{
    internal static IReadOnlyList<ScenarioDefinition> Metadata { get; } =
    [
        new("num_result_cols_after_execute", 1, "flex", "portable", context =>
        {
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectCustomers);
            context.NumResultCols(stmt, out _);
        }),
        new("num_result_cols_country_revenue", 1, "flex", "portable", context =>
        {
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectCountryRevenue);
            context.NumResultCols(stmt, out _);
        }),
        new("describe_col_identity", 1, "flex", "portable", context =>
        {
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectCustomers);
            context.DescribeCol(stmt, 1, out _);
        }),
        new("describe_col_name", 1, "flex", "portable", context =>
        {
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectCustomers);
            context.DescribeCol(stmt, 2, out _);
        }),
        new("describe_col_type", 1, "flex", "portable", context =>
        {
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectOrderRevenue);
            context.DescribeCol(stmt, 1, out _);
        }),
        new("describe_col_size", 1, "flex", "portable", context =>
        {
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectCountry);
            context.DescribeCol(stmt, 1, out _);
        }),
        new("describe_col_nullable", 1, "flex", "portable", context =>
        {
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectNullableValue);
            context.DescribeCol(stmt, 1, out _);
        }),
        new("row_count_for_select", 1, "flex", "portable", context =>
        {
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectCustomers);
            context.RowCount(stmt, out _);
        }),
        new("describe_col_timestamp", 1, "flex", "portable", context =>
        {
            // created_at TIMESTAMP: the source of the timestamp conversions.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectCustomerTypes);
            context.DescribeCol(stmt, 1, out _);
        }),
        new("describe_col_bit", 1, "flex", "portable", context =>
        {
            // active BIT: the source of the bit conversions.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectCustomerTypes);
            context.DescribeCol(stmt, 2, out _);
        }),
        new("describe_col_double", 1, "flex", "portable", context =>
        {
            // rating FLOAT/DOUBLE: the source of the double conversions.
            (_, _, IntPtr stmt) = SetupWithStatement(context);
            context.ExecDirect(stmt, SelectCustomerTypes);
            context.DescribeCol(stmt, 3, out _);
        }),
    ];
}
