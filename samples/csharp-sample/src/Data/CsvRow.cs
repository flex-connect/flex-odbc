namespace FlexOdbc.Sidecar.CSharp.Data
{
    /// <summary>One data row read from a CSV file after the header.</summary>
    public sealed class CsvRow
    {
        public CsvRow(int line, string[] fields)
        {
            Line = line;
            Fields = fields;
        }

        public int Line { get; }
        public string[] Fields { get; }
    }
}
