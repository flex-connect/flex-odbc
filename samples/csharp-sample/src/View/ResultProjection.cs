using System;
using FlexConnect.Odbc.Proto;
using FlexOdbc.Sidecar.CSharp.Model;
using ModelDecimalValue = FlexOdbc.Sidecar.CSharp.Model.DecimalValue;
using ProtoDecimalValue = FlexConnect.Odbc.Proto.DecimalValue;
using ProtoTimestampValue = FlexConnect.Odbc.Proto.TimestampValue;
using ProtoDateValue = FlexConnect.Odbc.Proto.DateValue;
using ProtoTimeValue = FlexConnect.Odbc.Proto.TimeValue;

namespace FlexOdbc.Sidecar.CSharp.View;

/// <summary>Projects the domain model onto the protobuf result/page messages.</summary>
public static class ResultProjection
{
    public static Column ToColumn(ColumnSpec spec)
    {
        return new Column
        {
            Name = spec.Name,
            TypeCode = spec.TypeCode,
            ColumnSize = spec.ColumnSize,
            DecimalDigits = spec.DecimalDigits,
            Nullable = spec.Nullable,
        };
    }

    public static Result ToResult(ResultSchema schema)
    {
        var result = new Result();
        foreach (ColumnSpec spec in schema.Columns)
        {
            result.Columns.Add(ToColumn(spec));
        }
        return result;
    }

    public static Cell ToCell(DataCell cell)
    {
        return cell switch
        {
            DataCell.NullCell => new Cell { Null = true },
            DataCell.IntegerCell integer => NonNull(new Value { Integer = integer.Value }),
            DataCell.DecimalCell dec => NonNull(new Value
            {
                DecimalValue = ToProtoDecimal(dec.Value),
            }),
            DataCell.DoubleCell real => NonNull(new Value { DoubleValue = real.Value }),
            DataCell.BitCell bit => NonNull(new Value { Bit = bit.Value }),
            DataCell.TextCell text => NonNull(new Value { Text = text.Value }),
            DataCell.BinaryCell binary => NonNull(new Value
            {
                Binary = Google.Protobuf.ByteString.CopyFrom(binary.Value),
            }),
            DataCell.TimestampCell timestamp => NonNull(new Value
            {
                Timestamp = new ProtoTimestampValue
                {
                    Year = timestamp.Value.Year,
                    Month = timestamp.Value.Month,
                    Day = timestamp.Value.Day,
                    Hour = timestamp.Value.Hour,
                    Minute = timestamp.Value.Minute,
                    Second = timestamp.Value.Second,
                    Nanosecond = timestamp.Value.Nanosecond,
                },
            }),
            DataCell.DateCell date => NonNull(new Value
            {
                Date = new ProtoDateValue
                {
                    Year = date.Value.Year,
                    Month = date.Value.Month,
                    Day = date.Value.Day,
                },
            }),
            DataCell.TimeCell time => NonNull(new Value
            {
                Time = new ProtoTimeValue
                {
                    Hour = time.Value.Hour,
                    Minute = time.Value.Minute,
                    Second = time.Value.Second,
                    Nanosecond = time.Value.Nanosecond,
                },
            }),
            _ => throw new ArgumentOutOfRangeException(nameof(cell), cell, "unknown cell type"),
        };
    }

    private static Cell NonNull(Value value)
    {
        return new Cell { Null = false, Value = value };
    }

    /// <summary>
    /// Encode a decimal for the wire: a value that fits the legacy 64-bit field
    /// keeps it, and a wider value carries the minimal big-endian form.
    /// </summary>
    private static ProtoDecimalValue ToProtoDecimal(ModelDecimalValue value)
    {
        var proto = new ProtoDecimalValue { Scale = value.Scale };
        if (value.Unscaled >= long.MinValue && value.Unscaled <= long.MaxValue)
        {
            proto.Unscaled = (long)value.Unscaled;
        }
        else
        {
            proto.UnscaledBe = Google.Protobuf.ByteString.CopyFrom(value.ToUnscaledBe());
        }
        return proto;
    }

    /// <summary>Decode a wire decimal, preferring the wide big-endian form.</summary>
    private static ModelDecimalValue FromProtoDecimal(ProtoDecimalValue proto)
    {
        Int128 unscaled = proto.UnscaledBe.Length == 0
            ? proto.Unscaled
            : ModelDecimalValue.FromUnscaledBe(proto.UnscaledBe.ToByteArray());
        return new ModelDecimalValue(unscaled, proto.Scale);
    }

    /// <summary>Read one application-supplied SQLSetPos update cell.</summary>
    public static DataCell ToDataCell(Cell cell)
    {
        if (cell.Null || cell.Value is null)
        {
            return DataCell.Null;
        }
        return cell.Value.KindCase switch
        {
            Value.KindOneofCase.Integer => DataCell.FromInteger(cell.Value.Integer),
            Value.KindOneofCase.DecimalValue => DataCell.FromDecimal(FromProtoDecimal(
                cell.Value.DecimalValue)),
            Value.KindOneofCase.DoubleValue => DataCell.FromDouble(cell.Value.DoubleValue),
            Value.KindOneofCase.Bit => DataCell.FromBit(cell.Value.Bit),
            Value.KindOneofCase.Text => DataCell.FromText(cell.Value.Text),
            Value.KindOneofCase.Timestamp => DataCell.FromTimestamp(
                new FlexOdbc.Sidecar.CSharp.Model.TimestampValue(
                    cell.Value.Timestamp.Year,
                    cell.Value.Timestamp.Month,
                    cell.Value.Timestamp.Day,
                    cell.Value.Timestamp.Hour,
                    cell.Value.Timestamp.Minute,
                    cell.Value.Timestamp.Second,
                    cell.Value.Timestamp.Nanosecond)),
            Value.KindOneofCase.Date => DataCell.FromDate(
                new FlexOdbc.Sidecar.CSharp.Model.DateValue(
                    cell.Value.Date.Year,
                    cell.Value.Date.Month,
                    cell.Value.Date.Day)),
            Value.KindOneofCase.Time => DataCell.FromTime(
                new FlexOdbc.Sidecar.CSharp.Model.TimeValue(
                    cell.Value.Time.Hour,
                    cell.Value.Time.Minute,
                    cell.Value.Time.Second,
                    cell.Value.Time.Nanosecond)),
            Value.KindOneofCase.Binary => DataCell.FromBinary(cell.Value.Binary.ToByteArray()),
            _ => DataCell.Null,
        };
    }

    /// <summary>
    /// Project one row with its 1-based static-snapshot bookmark; 0 means the
    /// row has none (a forward-only row).
    /// </summary>
    public static Row ToRow(DataRow row, ulong bookmark)
    {
        var projected = new Row { Bookmark = bookmark };
        foreach (DataCell cell in row.Cells)
        {
            projected.Cells.Add(ToCell(cell));
        }
        return projected;
    }

    /// <summary>The encoded protobuf length of one row for its bookmark.</summary>
    public static int RowLength(DataRow row, ulong bookmark)
    {
        return ToRow(row, bookmark).CalculateSize();
    }

    public static Page ToPage(DataPage page)
    {
        var projected = new Page
        {
            HasMore = page.HasMore,
            FirstRow = page.FirstRow,
            RowCount = page.RowCount,
        };
        for (int index = 0; index < page.Rows.Count; index++)
        {
            ulong bookmark = page.FirstRow > 0
                ? page.FirstRow + (ulong)index
                : 0;
            projected.Rows.Add(ToRow(page.Rows[index], bookmark));
        }
        return projected;
    }
}
