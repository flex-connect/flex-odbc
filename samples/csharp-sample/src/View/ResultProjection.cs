using System.Text;
using FlexConnect.Odbc.Proto;
using FlexOdbc.Sidecar.CSharp.Model;
using Google.Protobuf;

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
            if (cell.IsNull)
            {
                return new Cell { Null = true };
            }
            return new Cell
            {
                Null = false,
                Indicator = Encoding.UTF8.GetByteCount(cell.Text),
                Value = ByteString.CopyFromUtf8(cell.Text),
            };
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
            var projected = new Page { HasMore = page.HasMore };
            foreach (DataRow row in page.Rows)
            {
                projected.Rows.Add(ToRow(row));
            }
            return projected;
        }
    }
}
