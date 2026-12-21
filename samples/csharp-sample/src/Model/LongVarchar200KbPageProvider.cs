using System.Collections.Generic;

namespace FlexOdbc.Sidecar.CSharp.Model;

/// <summary>
/// Builds the one-row page of the <c>longvarchar_200kb</c> query: one
/// 200,000-byte ASCII <c>a</c> cell.
/// </summary>
public sealed class LongVarchar200KbPageProvider : IPageProvider
{
    private static readonly DataRow LongRow = new(new DataCell[]
    {
        DataCell.FromText(new string('a', 200_000)),
    });

    public int RowCount => 1;

    public DataPage? FetchPage(int start, int size, ICancelToken token)
    {
        if (token.IsCancelled)
        {
            return null;
        }
        var rows = new List<DataRow>();
        if (start == 0 && size > 0)
        {
            rows.Add(LongRow);
        }
        if (token.IsCancelled)
        {
            return null;
        }
        return new DataPage(rows, false);
    }

    public DataRow? Row(ulong rowNumber)
    {
        return rowNumber == 1 ? LongRow : null;
    }

    public void Release()
    {
    }
}
