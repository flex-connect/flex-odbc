using System;
using FlexConnect.Odbc.Proto;
using FlexOdbc.Sidecar.CSharp.Model;
using ProtoDecimalValue = FlexConnect.Odbc.Proto.DecimalValue;
using ProtoTimestampValue = FlexConnect.Odbc.Proto.TimestampValue;

namespace FlexOdbc.Sidecar.CSharp.View
{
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
                    DecimalValue = new ProtoDecimalValue
                    {
                        Unscaled = dec.Value.Unscaled,
                        Scale = dec.Value.Scale,
                    },
                }),
                DataCell.DoubleCell real => NonNull(new Value { DoubleValue = real.Value }),
                DataCell.BitCell bit => NonNull(new Value { Bit = bit.Value }),
                DataCell.TextCell text => NonNull(new Value { Text = text.Value }),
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
                _ => throw new ArgumentOutOfRangeException(nameof(cell), cell, "unknown cell type"),
            };
        }

        private static Cell NonNull(Value value)
        {
            return new Cell { Null = false, Value = value };
        }

        public static Row ToRow(DataRow row)
        {
            var projected = new Row();
            foreach (DataCell cell in row.Cells)
            {
                projected.Cells.Add(ToCell(cell));
            }
            return projected;
        }

        public static Page ToPage(DataPage page)
        {
            var projected = new Page
            {
                HasMore = page.HasMore,
                FirstRow = page.FirstRow,
                RowCount = page.RowCount,
            };
            foreach (DataRow row in page.Rows)
            {
                projected.Rows.Add(ToRow(row));
            }
            return projected;
        }
    }
}
