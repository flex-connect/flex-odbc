namespace FlexOdbc.Sidecar.CSharp.Model;

/// <summary>The reduced starter's one fixture query descriptor.</summary>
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
            new ColumnSpec("rating", 8, 53, 0, false),
        });
}
