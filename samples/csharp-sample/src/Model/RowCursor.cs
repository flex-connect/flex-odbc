using System;
using System.Collections.Generic;
using System.Linq;

namespace FlexOdbc.Sidecar.CSharp.Model;

/// <summary>One statement's ordered result rows and the index of the next page.</summary>
public sealed class RowCursor
{
    private List<DataRow> rows;
    private readonly HashSet<int> deleted = new();
    private int next;

    public RowCursor(IReadOnlyList<DataRow> rows)
    {
        this.rows = rows.ToList();
    }

    public DataPage TakePage(uint maxRows)
    {
        return TryTakePage(maxRows, NeverCancelToken.Instance)
            ?? throw new System.InvalidOperationException("a never-cancelled cursor finishes");
    }

    /// <summary>
    /// Take the next page, observing <paramref name="token"/> before every row
    /// and before committing the page. <c>null</c> means the call was
    /// cancelled: the page was not built and the cursor did not advance.
    /// </summary>
    public DataPage? TryTakePage(uint maxRows, ICancelToken token)
    {
        int size = PagePolicy.PageSize(maxRows);
        int end = Math.Min(next + size, rows.Count);
        var pageRows = new List<DataRow>();
        for (int index = next; index < end; index++)
        {
            if (token.IsCancelled)
            {
                return null;
            }
            pageRows.Add(rows[index]);
        }
        if (token.IsCancelled)
        {
            return null;
        }
        next = end;
        return new DataPage(pageRows, next < rows.Count);
    }

    /// <summary>
    /// Take the page starting at a 1-based absolute row (0 = the initial
    /// page). <paramref name="rowCount"/> is the snapshot's total. An empty
    /// page echoes the requested start, and <c>HasMore</c> is set only when
    /// rows remain after this page.
    /// </summary>
    public DataPage TakeStaticPage(uint maxRows, ulong startRow, ulong rowCount)
    {
        return TryTakeStaticPage(maxRows, startRow, rowCount, NeverCancelToken.Instance)
            ?? throw new System.InvalidOperationException("a never-cancelled cursor finishes");
    }

    /// <summary>
    /// Take the page starting at a 1-based absolute row, observing
    /// <paramref name="token"/> before every row and before committing the
    /// page. <c>null</c> means the call was cancelled: the page was not built
    /// and the cursor did not advance.
    /// </summary>
    public DataPage? TryTakeStaticPage(
        uint maxRows,
        ulong startRow,
        ulong rowCount,
        ICancelToken token)
    {
        int size = PagePolicy.PageSize(maxRows);
        int start = startRow == 0 ? next : (int)Math.Min(startRow - 1, int.MaxValue);
        int end = Math.Min(start + size, rows.Count);
        var pageRows = new List<DataRow>();
        for (int index = start; index < end; index++)
        {
            if (token.IsCancelled)
            {
                return null;
            }
            pageRows.Add(rows[index]);
        }
        if (token.IsCancelled)
        {
            return null;
        }
        next = end;
        ulong firstRow = startRow > 0
            ? startRow
            : pageRows.Count == 0 ? 0UL : (ulong)(start + 1);
        bool hasMore = pageRows.Count > 0
            && firstRow + (ulong)pageRows.Count - 1 < rowCount;
        return new DataPage(pageRows, hasMore, firstRow, rowCount);
    }

    /// <summary>
    /// Take a catalog snapshot's initial page, reporting its total and
    /// first row so a static catalog cursor can page by absolute row.
    /// </summary>
    public DataPage TakeCatalogPage(uint maxRows)
    {
        return TakeStaticPage(maxRows, 0, (ulong)RowCount);
    }

    /// <summary>
    /// Take a catalog snapshot's initial page, observing
    /// <paramref name="token"/>. <c>null</c> means the page was not built and
    /// the cursor did not advance.
    /// </summary>
    public DataPage? TryTakeCatalogPage(uint maxRows, ICancelToken token)
    {
        return TryTakeStaticPage(maxRows, 0, (ulong)RowCount, token);
    }

    /// <summary>Truncate the retained snapshot to a SQL_ATTR_MAX_ROWS limit.</summary>
    public void Truncate(ulong rowLimit)
    {
        if (rowLimit > 0 && rowLimit < (ulong)rows.Count)
        {
            rows = rows.Take((int)rowLimit).ToList();
            deleted.RemoveWhere(index => index >= rows.Count);
        }
    }

    /// <summary>The snapshot row at a 1-based absolute row number.</summary>
    public DataRow? Row(ulong rowNumber)
    {
        if (rowNumber < 1 || rowNumber > (ulong)rows.Count)
        {
            return null;
        }
        return rows[(int)(rowNumber - 1)];
    }

    /// <summary>Replace one cell of a 1-based absolute row.</summary>
    public bool SetCell(ulong rowNumber, int column, DataCell cell)
    {
        DataRow? row = Row(rowNumber);
        if (row is null || column < 0 || column >= row.Cells.Count)
        {
            return false;
        }
        var cells = new List<DataCell>(row.Cells);
        cells[column] = cell;
        rows[(int)(rowNumber - 1)] = new DataRow(cells);
        return true;
    }

    /// <summary>Tombstone a 1-based absolute row.</summary>
    public void MarkDeleted(ulong rowNumber)
    {
        if (rowNumber >= 1 && rowNumber <= (ulong)rows.Count)
        {
            deleted.Add((int)(rowNumber - 1));
        }
    }

    /// <summary>Whether a 1-based absolute row was tombstoned.</summary>
    public bool IsDeleted(ulong rowNumber)
    {
        return rowNumber >= 1
            && rowNumber <= (ulong)rows.Count
            && deleted.Contains((int)(rowNumber - 1));
    }

    /// <summary>The snapshot's total row count.</summary>
    public int RowCount => rows.Count;
}
