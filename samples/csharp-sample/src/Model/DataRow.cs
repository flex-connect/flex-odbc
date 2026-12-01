using System.Collections.Generic;

namespace FlexOdbc.Sidecar.CSharp.Model
{
    /// <summary>One ordered result row.</summary>
    public sealed record DataRow(IReadOnlyList<DataCell> Cells)
    {
        public static DataRow Of(params DataCell[] cells) => new(cells);
    }
}
