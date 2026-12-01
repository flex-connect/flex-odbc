using System;
using System.Collections.Generic;

namespace FlexOdbc.Sidecar.CSharp.Model
{
    /// <summary>One statement's ordered result rows and the index of the next page.</summary>
    public sealed class RowCursor
    {
        private readonly IReadOnlyList<DataRow> rows;
        private int next;

        public RowCursor(IReadOnlyList<DataRow> rows)
        {
            this.rows = rows;
        }

        public DataPage TakePage(uint maxRows)
        {
            int size = PagePolicy.PageSize(maxRows);
            int end = Math.Min(next + size, rows.Count);
            var pageRows = new List<DataRow>();
            for (int index = next; index < end; index++)
            {
                pageRows.Add(rows[index]);
            }
            next = end;
            return new DataPage(pageRows, next < rows.Count);
        }
    }
}
