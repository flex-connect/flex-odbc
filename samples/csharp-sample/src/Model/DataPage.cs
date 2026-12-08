using System;
using System.Collections.Generic;

namespace FlexOdbc.Sidecar.CSharp.Model
{
    /// <summary>A bounded batch of result rows.</summary>
    public sealed record DataPage(
        IReadOnlyList<DataRow> Rows,
        bool HasMore,
        ulong FirstRow = 0,
        ulong RowCount = 0)
    {
        public static DataPage Empty { get; } = new(Array.Empty<DataRow>(), false);
    }
}
