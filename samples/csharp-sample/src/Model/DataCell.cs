using System;
using System.Globalization;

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
    public sealed record DateCell(DateValue Value) : DataCell;
    public sealed record TimeCell(TimeValue Value) : DataCell;
    public sealed record BinaryCell(byte[] Value) : DataCell;

    public static DataCell Null { get; } = new NullCell();

    public static DataCell FromInteger(long value) => new IntegerCell(value);

    public static DataCell FromDecimal(DecimalValue value) => new DecimalCell(value);

    public static DataCell FromDouble(double value) => new DoubleCell(value);

    public static DataCell FromBit(bool value) => new BitCell(value);

    public static DataCell FromText(string value) => new TextCell(value);

    public static DataCell FromTimestamp(TimestampValue value) => new TimestampCell(value);

    public static DataCell FromDate(DateValue value) => new DateCell(value);

    public static DataCell FromTime(TimeValue value) => new TimeCell(value);

    public static DataCell FromBinary(byte[] value) => new BinaryCell(value);

    /// <summary>
    /// Map a reader value to the typed cell for its CLR type. A database NULL
    /// stays a NULL cell; an unmapped CLR type falls back to invariant-culture
    /// text so the cell always belongs to the column's type family.
    /// </summary>
    public static DataCell FromValue(object? value)
    {
        return value switch
        {
            null => Null,
            DBNull => Null,
            sbyte number => FromInteger(number),
            byte number => FromInteger(number),
            short number => FromInteger(number),
            ushort number => FromInteger(number),
            int number => FromInteger(number),
            uint number => FromInteger(number),
            long number => FromInteger(number),
            decimal number => FromDecimal(ToDecimalValue(number)),
            float number => FromDouble(Finite(number)),
            double number => FromDouble(Finite(number)),
            bool number => FromBit(number),
            string text => FromText(text),
            DateTime timestamp => FromTimestamp(ToTimestamp(timestamp)),
            byte[] bytes => FromBinary(bytes),
            _ => FromText(Convert.ToString(value, CultureInfo.InvariantCulture) ?? string.Empty),
        };
    }

    /// <summary>
    /// Split a <see cref="decimal"/> into its unscaled integer and scale. An
    /// unscaled magnitude that does not fit <see cref="long"/> is rejected
    /// rather than truncated.
    /// </summary>
    private static DecimalValue ToDecimalValue(decimal value)
    {
        int[] bits = decimal.GetBits(value);
        ulong magnitude = ((ulong)(uint)bits[1] << 32) | (uint)bits[0];
        if (bits[2] != 0 || magnitude > (ulong)long.MaxValue)
        {
            throw new OverflowException(
                "the decimal magnitude does not fit a 64-bit unscaled value");
        }
        long unscaled = (long)magnitude;
        if (bits[3] < 0)
        {
            unscaled = -unscaled;
        }
        int scale = (bits[3] >> 16) & 0x7F;
        return new DecimalValue(unscaled, scale);
    }

    /// <summary>
    /// Map a <see cref="DateTime"/> to its components. Ticks are 100 ns, so
    /// the nanosecond is the sub-second remainder times 100.
    /// </summary>
    private static TimestampValue ToTimestamp(DateTime value)
    {
        uint nanosecond = (uint)((value.Ticks % TimeSpan.TicksPerSecond) * 100);
        return new TimestampValue(
            value.Year,
            (uint)value.Month,
            (uint)value.Day,
            (uint)value.Hour,
            (uint)value.Minute,
            (uint)value.Second,
            nanosecond);
    }

    private static double Finite(float value) => Finite((double)value);

    private static double Finite(double value)
    {
        if (!double.IsFinite(value))
        {
            throw new ArgumentOutOfRangeException(
                nameof(value),
                value,
                "the value is not a finite number");
        }
        return value;
    }
}
