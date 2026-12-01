namespace FlexOdbc.Sidecar.CSharp.Model
{
    /// <summary>One column of a result descriptor.</summary>
    public sealed record ColumnSpec(
        string Name,
        int TypeCode,
        ulong ColumnSize,
        int DecimalDigits,
        bool Nullable);
}
