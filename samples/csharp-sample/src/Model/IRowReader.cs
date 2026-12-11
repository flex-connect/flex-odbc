using System;

namespace FlexOdbc.Sidecar.CSharp.Model;

/// <summary>
/// One statement's forward row source. A successful <see cref="Read"/> makes
/// the next row current; <see cref="GetColumn"/> describes a column and
/// <see cref="GetValue"/> reads the current row's cells.
/// </summary>
internal interface IRowReader : IDisposable
{
    int FieldCount { get; }

    /// <summary>The column descriptor at a zero-based ordinal.</summary>
    ColumnSpec GetColumn(int ordinal);

    /// <summary>The current row's cell at a zero-based ordinal.</summary>
    DataCell GetValue(int ordinal);

    bool Read();
}
