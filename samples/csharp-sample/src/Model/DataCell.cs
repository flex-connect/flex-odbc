namespace FlexOdbc.Sidecar.CSharp.Model
{
    /// <summary>One result cell: SQL NULL or its text form.</summary>
    public sealed record DataCell(bool IsNull, string Text)
    {
        public static DataCell Null { get; } = new(true, string.Empty);

        public static DataCell FromText(string value) => new(false, value);
    }
}
