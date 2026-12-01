using System;
using System.Collections.Generic;

namespace FlexOdbc.Sidecar.CSharp.Model
{
    /// <summary>A bounded batch of result rows.</summary>
    public sealed record DataPage(IReadOnlyList<DataRow> Rows, bool HasMore)
    {
        public static DataPage Empty { get; } = new(Array.Empty<DataRow>(), false);
    }
}
