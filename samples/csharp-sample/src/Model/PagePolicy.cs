namespace FlexOdbc.Sidecar.CSharp.Model;

/// <summary>Returns one row's encoded protobuf length for its bookmark.</summary>
public delegate int RowLength(DataRow row, ulong bookmark);

/// <summary>Rows per page unless the caller asks for a smaller non-zero page.</summary>
public static class PagePolicy
{
    public const int PageRows = 2;

    public static int PageSize(uint maxRows)
    {
        return maxRows != 0 && maxRows < (uint)PageRows ? (int)maxRows : PageRows;
    }

    /// <summary>Protobuf varint length of a non-negative value.</summary>
    public static int VarintLength(ulong value)
    {
        int length = 1;
        while (value >= 0x80)
        {
            value >>= 7;
            length++;
        }
        return length;
    }

    /// <summary>Encoded length of one repeated Row field in a Page.</summary>
    public static int RowFieldLength(int rowBytes)
    {
        return 1 + VarintLength((ulong)rowBytes) + rowBytes;
    }
}
