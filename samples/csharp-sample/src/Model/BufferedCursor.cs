using System;
using System.Collections.Generic;
using System.Diagnostics.CodeAnalysis;

namespace FlexOdbc.Sidecar.CSharp.Model;

/// <summary>
/// One statement's forward cursor over a row source. It retains at most one
/// lookahead row so a page can report <c>has_more</c> without losing a row.
/// </summary>
internal sealed class BufferedCursor : IDisposable
{
    private readonly IRowReader reader;
    private DataRow? pending;
    private bool disposed;

    internal BufferedCursor(IRowReader reader)
    {
        this.reader = reader;
    }

    /// <summary>
    /// Take up to <paramref name="maxRows"/> rows; 0 drains the remaining
    /// reader into one page. A page with no rows left disposes the reader.
    /// </summary>
    internal DataPage TakePage(uint maxRows)
    {
        var rows = new List<DataRow>();
        bool hasMore;
        if (maxRows == 0)
        {
            while (TryRead(out DataRow? row))
            {
                rows.Add(row);
            }
            hasMore = false;
        }
        else
        {
            while ((uint)rows.Count < maxRows && TryRead(out DataRow? row))
            {
                rows.Add(row);
            }
            hasMore = TryRead(out DataRow? lookahead);
            if (hasMore)
            {
                pending = lookahead;
            }
        }
        if (!hasMore)
        {
            Dispose();
        }
        return new DataPage(rows, hasMore);
    }

    private bool TryRead([NotNullWhen(true)] out DataRow? row)
    {
        if (pending is not null)
        {
            row = pending;
            pending = null;
            return true;
        }
        if (disposed || !reader.Read())
        {
            row = null;
            return false;
        }
        var cells = new List<DataCell>(reader.FieldCount);
        for (int ordinal = 0; ordinal < reader.FieldCount; ordinal++)
        {
            cells.Add(reader.GetValue(ordinal));
        }
        row = new DataRow(cells);
        return true;
    }

    public void Dispose()
    {
        if (disposed)
        {
            return;
        }
        disposed = true;
        reader.Dispose();
    }
}
