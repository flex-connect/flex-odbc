using System;
using System.Collections.Generic;
using System.Linq;
using FlexOdbc.Sidecar.CSharp.Model;
using Xunit;

namespace FlexOdbc.Sidecar.CSharp.Tests;

public class RowCursorTests
{
    private sealed class CountingProvider : IPageProvider
    {
        private readonly IReadOnlyList<DataRow> rows;

        public CountingProvider(IReadOnlyList<DataRow> rows)
        {
            this.rows = rows;
        }

        public int PageRequests { get; private set; }

        public int Releases { get; private set; }

        public int RowCount => rows.Count;

        public DataPage? FetchPage(int start, int size, ICancelToken token)
        {
            PageRequests++;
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
            return new DataPage(pageRows, end < rows.Count);
        }

        public DataRow? Row(ulong rowNumber)
        {
            return rowNumber >= 1 && rowNumber <= (ulong)rows.Count
                ? rows[(int)(rowNumber - 1)]
                : null;
        }

        public void Release()
        {
            Releases++;
        }
    }

    private sealed class CountingToken : ICancelToken
    {
        private readonly int tripAt;
        private int checks;

        public CountingToken(int tripAt)
        {
            this.tripAt = tripAt;
        }

        public bool IsCancelled => ++checks >= tripAt;
    }

    private static List<DataRow> SixRows()
    {
        return Enumerable.Range(1, 6)
            .Select(number => DataRow.Of(DataCell.FromInteger(number)))
            .ToList();
    }

    [Fact]
    public void CursorPagesWithAtMostOnePageBuffered()
    {
        List<DataRow> expected = SixRows();
        var provider = new CountingProvider(expected);
        var cursor = new RowCursor(provider);
        var pages = new List<IReadOnlyList<DataRow>>();
        while (true)
        {
            DataPage page = cursor.TakePage(0);
            Assert.True(cursor.BufferedRowCount <= PagePolicy.PageRows);
            pages.Add(page.Rows);
            if (!page.HasMore)
            {
                break;
            }
        }
        Assert.Equal(3, pages.Count);
        Assert.Equal(expected.Take(2), pages[0]);
        Assert.Equal(expected.Skip(2).Take(2), pages[1]);
        Assert.Equal(expected.Skip(4).Take(2), pages[2]);
        Assert.Equal(3, provider.PageRequests);
    }

    [Fact]
    public void CursorReleasesTheProviderOnExhaustionAndRelease()
    {
        var provider = new CountingProvider(SixRows());
        var cursor = new RowCursor(provider);
        while (true)
        {
            DataPage page = cursor.TakePage(0);
            if (!page.HasMore)
            {
                break;
            }
        }
        Assert.Equal(1, provider.Releases);
        cursor.Release();
        Assert.Equal(1, provider.Releases);
        cursor.Dispose();
        Assert.Equal(1, provider.Releases);

        var secondProvider = new CountingProvider(SixRows());
        var second = new RowCursor(secondProvider);
        second.TakePage(0);
        second.Release();
        Assert.Equal(1, secondProvider.Releases);
        second.Release();
        Assert.Equal(1, secondProvider.Releases);
        second.Dispose();
        Assert.Equal(1, secondProvider.Releases);
    }

    [Fact]
    public void RowLimitExhaustionReleasesTheProvider()
    {
        var provider = new CountingProvider(SixRows());
        var cursor = new RowCursor(provider);
        DataPage first = cursor.TakePage(0);
        Assert.Equal(2, first.Rows.Count);
        Assert.Equal(0, provider.Releases);

        cursor.Truncate(1);
        DataPage page = cursor.TakePage(0);
        Assert.Empty(page.Rows);
        Assert.False(page.HasMore);
        Assert.Equal(1, provider.Releases);
        Assert.Equal(1, provider.PageRequests);

        DataPage again = cursor.TakePage(0);
        Assert.Empty(again.Rows);
        Assert.Equal(1, provider.Releases);
    }

    [Fact]
    public void CancelledFetchLeavesTheCursorUnchanged()
    {
        List<DataRow> expected = SixRows();
        for (int tripAt = 1; tripAt <= 3; tripAt++)
        {
            var provider = new CountingProvider(expected);
            var cursor = new RowCursor(provider);
            DataPage first = cursor.TakePage(0);
            Assert.Equal(expected.Take(2), first.Rows);
            Assert.Equal(2, cursor.BufferedRowCount);

            DataPage? cancelled = cursor.TryTakePage(0, new CountingToken(tripAt));
            Assert.Null(cancelled);
            Assert.Equal(2, cursor.BufferedRowCount);

            DataPage retried = cursor.TakePage(0);
            Assert.Equal(expected.Skip(2).Take(2), retried.Rows);
            Assert.True(retried.HasMore);
            DataPage last = cursor.TakePage(0);
            Assert.Equal(expected.Skip(4).Take(2), last.Rows);
            Assert.False(last.HasMore);
        }
    }
}
