namespace FlexOdbc.Sidecar.CSharp.Model;

/// <summary>One result cell: a typed SQL value or NULL.</summary>
public abstract record DataCell
{
    public sealed record NullCell : DataCell;
    public sealed record IntegerCell(long Value) : DataCell;
    public sealed record DecimalCell(DecimalValue Value) : DataCell;
    public sealed record DoubleCell(double Value) : DataCell;
    public sealed record BitCell(bool Value) : DataCell;
    public sealed record TextCell(string Value) : DataCell;
    public sealed record TimestampCell(TimestampValue Value) : DataCell;
    public sealed record BinaryCell(byte[] Value) : DataCell;

    public static DataCell Null { get; } = new NullCell();

    public static DataCell FromInteger(long value) => new IntegerCell(value);

    public static DataCell FromDecimal(DecimalValue value) => new DecimalCell(value);

    public static DataCell FromDouble(double value) => new DoubleCell(value);

    public static DataCell FromBit(bool value) => new BitCell(value);

    public static DataCell FromText(string value) => new TextCell(value);

    public static DataCell FromTimestamp(TimestampValue value) => new TimestampCell(value);

    public static DataCell FromBinary(byte[] value) => new BinaryCell(value);
}
