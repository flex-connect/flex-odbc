using System;

namespace FlexOdbc.Sidecar.CSharp.Model;

/// <summary>
/// One statement's forward row source. A successful <see cref="Read"/> makes
/// the next row current; <see cref="GetValue"/> reads its cells.
/// </summary>
internal interface IRowReader : IDisposable
{
    int FieldCount { get; }

    string GetName(int ordinal);

    /// <summary>The current row's cell at a zero-based ordinal.</summary>
    DataCell GetValue(int ordinal);

    bool Read();
}
