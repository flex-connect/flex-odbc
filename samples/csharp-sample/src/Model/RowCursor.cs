using System;
using System.Collections.Generic;

namespace FlexOdbc.Sidecar.CSharp.Model;

/// <summary>
/// A backend page provider: builds one bounded page per request from a data
/// source without retaining the whole result.
/// </summary>
public interface IPageProvider
{
    /// <summary>Total rows in the result, or -1 when the total is unknown.</summary>
    int RowCount { get; }

    /// <summary>
    /// Build the page starting at 0-based <paramref name="start"/> with at most
    /// <paramref name="size"/> rows, observing <paramref name="token"/> before
    /// every row and before committing the page. <c>null</c> means the call was
    /// cancelled: no page was built and the provider position is unchanged.
    /// </summary>
    DataPage? FetchPage(int start, int size, ICancelToken token);

    /// <summary>The row at a 1-based absolute row number.</summary>
    DataRow? Row(ulong rowNumber);

    /// <summary>Release the provider; called exactly once.</summary>
    void Release();
}

/// <summary>One statement's provider-backed result cursor.</summary>
public sealed class RowCursor : IDisposable
{
    private readonly IPageProvider provider;
    private readonly Dictionary<ulong, DataRow> overrides = new();
    private readonly HashSet<ulong> deleted = new();
    private DataPage buffered = DataPage.Empty;
    private int next;
    private ulong rowLimit;
    private int total;
    private bool released;
    private bool staticMode;
    private bool exhausted;

    public RowCursor(IPageProvider provider)
    {
        this.provider = provider;
        total = provider.RowCount;
    }

    /// <summary>The number of rows currently buffered (at most one page).</summary>
    public int BufferedRowCount => buffered.Rows.Count;

    public DataPage TakePage(
        uint maxRows,
        uint maxBytes = 0,
        RowLength? rowLength = null)
    {
        return TryTakePage(maxRows, NeverCancelToken.Instance, maxBytes, rowLength)
            ?? throw new InvalidOperationException("a never-cancelled cursor finishes");
    }

    /// <summary>
    /// Take the next page, observing <paramref name="token"/> before every row
    /// and before committing the page. The page stops at the row bound or at
    /// <paramref name="maxBytes"/> encoded Page bytes, whichever comes first;
    /// <c>0</c> disables the byte stop. <c>null</c> means the call was
    /// cancelled: the page was not built and the cursor did not advance.
    /// </summary>
    public DataPage? TryTakePage(
        uint maxRows,
        ICancelToken token,
        uint maxBytes = 0,
        RowLength? rowLength = null)
    {
        if (released || exhausted)
        {
            return DataPage.Empty;
        }
        int size = PagePolicy.PageSize(maxRows);
        if (rowLimit > 0)
        {
            if ((ulong)next >= rowLimit)
            {
                exhausted = true;
                if (!staticMode)
                {
                    Release();
                }
                return DataPage.Empty;
            }
            size = Math.Min(size, (int)Math.Min(rowLimit - (ulong)next, (ulong)int.MaxValue));
        }
        int start = next;
        DataPage? page = provider.FetchPage(start, size, token);
        if (page is null)
        {
            return null;
        }
        int totalRows = page.Rows.Count;
        int kept = TrimRows(
            page.Rows,
            maxBytes,
            page.FirstRow,
            page.RowCount,
            rowLength,
            count => (count < totalRows || page.HasMore)
                && (rowLimit == 0 || (ulong)(start + count) < rowLimit));
        IReadOnlyList<DataRow> rows = kept == totalRows
            ? page.Rows
            : new List<DataRow>(page.Rows).GetRange(0, kept);
        next = start + kept;
        bool hasMore = (kept < totalRows || page.HasMore)
            && (rowLimit == 0 || (ulong)next < rowLimit);
        var result = page with { Rows = rows, HasMore = hasMore };
        buffered = result;
        if (!hasMore)
        {
            exhausted = true;
            if (!staticMode)
            {
                Release();
            }
        }
        return result;
    }

    /// <summary>
    /// Take the page starting at a 1-based absolute row (0 = the initial
    /// page). <paramref name="rowCount"/> is the snapshot's total. An empty
    /// page echoes the requested start, and <c>HasMore</c> is set only when
    /// rows remain after this page.
    /// </summary>
    public DataPage TakeStaticPage(
        uint maxRows,
        ulong startRow,
        ulong rowCount,
        uint maxBytes = 0,
        RowLength? rowLength = null)
    {
        return TryTakeStaticPage(
                maxRows,
                startRow,
                rowCount,
                NeverCancelToken.Instance,
                maxBytes,
                rowLength)
            ?? throw new InvalidOperationException("a never-cancelled cursor finishes");
    }

    /// <summary>
    /// Take the page starting at a 1-based absolute row, observing
    /// <paramref name="token"/> before every row and before committing the
    /// page. The page stops at the row bound or at <paramref name="maxBytes"/>
    /// encoded Page bytes, whichever comes first. <c>null</c> means the call
    /// was cancelled: the page was not built and the cursor did not advance.
    /// </summary>
    public DataPage? TryTakeStaticPage(
        uint maxRows,
        ulong startRow,
        ulong rowCount,
        ICancelToken token,
        uint maxBytes = 0,
        RowLength? rowLength = null)
    {
        staticMode = true;
        if (released)
        {
            return new DataPage(
                Array.Empty<DataRow>(),
                false,
                startRow > 0 ? startRow : 0UL,
                rowCount);
        }
        int size = PagePolicy.PageSize(maxRows);
        int start = startRow == 0 ? next : (int)Math.Min(startRow - 1, int.MaxValue);
        if (rowLimit > 0)
        {
            if ((ulong)start >= rowLimit)
            {
                return new DataPage(
                    Array.Empty<DataRow>(),
                    false,
                    startRow > 0 ? startRow : 0UL,
                    rowCount);
            }
            size = Math.Min(size, (int)Math.Min(rowLimit - (ulong)start, (ulong)int.MaxValue));
        }
        DataPage? page = provider.FetchPage(start, size, token);
        if (page is null)
        {
            return null;
        }
        ulong firstRow = startRow > 0
            ? startRow
            : page.Rows.Count == 0 ? 0UL : (ulong)(start + 1);
        int kept = TrimRows(
            page.Rows,
            maxBytes,
            firstRow,
            rowCount,
            rowLength,
            count => count > 0 && firstRow + (ulong)count - 1 < rowCount);
        IReadOnlyList<DataRow> rows = kept == page.Rows.Count
            ? page.Rows
            : new List<DataRow>(page.Rows).GetRange(0, kept);
        next = start + kept;
        bool hasMore = kept > 0
            && firstRow + (ulong)kept - 1 < rowCount;
        var result = new DataPage(rows, hasMore, firstRow, rowCount);
        buffered = result;
        return result;
    }

    private static int TrimRows(
        IReadOnlyList<DataRow> rows,
        uint maxBytes,
        ulong firstRow,
        ulong rowCount,
        RowLength? rowLength,
        Func<int, bool> hasMoreForCount)
    {
        if (maxBytes == 0)
        {
            return rows.Count;
        }
        if (rowLength is null)
        {
            throw new ArgumentNullException(
                nameof(rowLength),
                "rowLength is required when maxBytes is set");
        }
        if (rows.Count == 0)
        {
            return rows.Count;
        }
        int kept = 0;
        int rowBytes = 0;
        int framing = (firstRow != 0 ? 1 + PagePolicy.VarintLength(firstRow) : 0)
            + (rowCount != 0 ? 1 + PagePolicy.VarintLength(rowCount) : 0);
        for (int index = 0; index < rows.Count; index++)
        {
            ulong bookmark = firstRow > 0 ? firstRow + (ulong)index : 0UL;
            int field = PagePolicy.RowFieldLength(rowLength(rows[index], bookmark));
            int candidate = kept + 1;
            int length = rowBytes + field + framing
                + (hasMoreForCount(candidate) ? 2 : 0);
            if (length > maxBytes && kept > 0)
            {
                break;
            }
            rowBytes += field;
            kept = candidate;
        }
        return kept;
    }

    /// <summary>
    /// Take a catalog snapshot's initial page, reporting its total and
    /// first row so a static catalog cursor can page by absolute row.
    /// </summary>
    public DataPage TakeCatalogPage(
        uint maxRows,
        uint maxBytes = 0,
        RowLength? rowLength = null)
    {
        return TakeStaticPage(maxRows, 0, (ulong)RowCount, maxBytes, rowLength);
    }

    /// <summary>
    /// Take a catalog snapshot's initial page, observing
    /// <paramref name="token"/>. <c>null</c> means the page was not built and
    /// the cursor did not advance.
    /// </summary>
    public DataPage? TryTakeCatalogPage(
        uint maxRows,
        ICancelToken token,
        uint maxBytes = 0,
        RowLength? rowLength = null)
    {
        return TryTakeStaticPage(maxRows, 0, (ulong)RowCount, token, maxBytes, rowLength);
    }

    /// <summary>Whether the cursor serves a static snapshot.</summary>
    public bool IsStatic => staticMode;

    /// <summary>Truncate the retained snapshot to a SQL_ATTR_MAX_ROWS limit.</summary>
    public void Truncate(ulong rowLimit)
    {
        if (rowLimit > 0 && (total < 0 || rowLimit < (ulong)total))
        {
            this.rowLimit = rowLimit;
            deleted.RemoveWhere(rowNumber => rowNumber > rowLimit);
            foreach (ulong rowNumber in new List<ulong>(overrides.Keys))
            {
                if (rowNumber > rowLimit)
                {
                    overrides.Remove(rowNumber);
                }
            }
        }
    }

    /// <summary>The snapshot row at a 1-based absolute row number.</summary>
    public DataRow? Row(ulong rowNumber)
    {
        if (rowNumber < 1 || rowNumber > (ulong)RowCount)
        {
            return null;
        }
        if (overrides.TryGetValue(rowNumber, out DataRow? overridden))
        {
            return overridden;
        }
        return provider.Row(rowNumber);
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
        overrides[rowNumber] = new DataRow(cells);
        return true;
    }

    /// <summary>Tombstone a 1-based absolute row.</summary>
    public void MarkDeleted(ulong rowNumber)
    {
        if (rowNumber >= 1 && rowNumber <= (ulong)RowCount)
        {
            deleted.Add(rowNumber);
        }
    }

    /// <summary>Whether a 1-based absolute row was tombstoned.</summary>
    public bool IsDeleted(ulong rowNumber)
    {
        return rowNumber >= 1
            && rowNumber <= (ulong)RowCount
            && deleted.Contains(rowNumber);
    }

    /// <summary>The snapshot's total row count.</summary>
    public int RowCount
    {
        get
        {
            int count = total < 0 ? 0 : total;
            if (rowLimit > 0 && (ulong)count > rowLimit)
            {
                count = (int)rowLimit;
            }
            return count;
        }
    }

    /// <summary>Release the provider exactly once.</summary>
    public void Release()
    {
        if (released)
        {
            return;
        }
        released = true;
        buffered = DataPage.Empty;
        provider.Release();
    }

    public void Dispose()
    {
        Release();
    }
}
