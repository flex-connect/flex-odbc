using System.Collections.Generic;

namespace FlexOdbc.Sidecar.CSharp.Model
{
    /// <summary>A schema plus the full row list for one normalized query.</summary>
    public sealed record QuerySelection(ResultSchema Schema, IReadOnlyList<DataRow> Rows);
}
