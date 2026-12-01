using System;
using System.Collections.Generic;

namespace FlexOdbc.Sidecar.CSharp.Model
{
    /// <summary>The ordered columns of one result set.</summary>
    public sealed record ResultSchema(IReadOnlyList<ColumnSpec> Columns)
    {
        public static ResultSchema Empty { get; } = new(Array.Empty<ColumnSpec>());
    }
}
