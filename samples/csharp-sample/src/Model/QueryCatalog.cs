namespace FlexOdbc.Sidecar.CSharp.Model;

/// <summary>The reduced starter's fixture query descriptors.</summary>
public static class QueryCatalog
{
    /// <summary>The <c>customer_types</c> ordered columns.</summary>
    public static ResultSchema CustomerTypes { get; } = new(
        new[]
        {
            new ColumnSpec("customer_id", 4, 10, 0, false),
            new ColumnSpec("name", -9, 64, 0, false),
            new ColumnSpec("country", 12, 2, 0, false),
            new ColumnSpec("created_at", 93, 23, 3, false),
            new ColumnSpec("credit_limit", 3, 10, 2, false),
            new ColumnSpec("active", -7, 1, 0, false),
            new ColumnSpec("rating", 6, 53, 0, false),
        });

    /// <summary>The <c>longvarchar_200kb</c> ordered columns.</summary>
    public static ResultSchema LongVarchar200Kb { get; } = new(
        new[]
        {
            new ColumnSpec("long_text", -1, 2_147_483_647, 0, true),
        });
}
