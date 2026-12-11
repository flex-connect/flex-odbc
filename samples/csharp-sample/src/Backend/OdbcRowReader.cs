using System;
using System.Data;
using System.Data.Odbc;
using System.Globalization;
using FlexOdbc.Sidecar.CSharp.Model;
using SchemaDataRow = System.Data.DataRow;

namespace FlexOdbc.Sidecar.CSharp.Backend;

/// <summary>A forward row reader over one executed ODBC command.</summary>
internal sealed class OdbcRowReader : IRowReader
{
    private readonly OdbcCommand command;
    private readonly OdbcDataReader reader;
    private DataTable? schemaTable;
    private bool schemaTableRead;

    public OdbcRowReader(OdbcCommand command, OdbcDataReader reader)
    {
        this.command = command;
        this.reader = reader;
    }

    public int FieldCount => reader.FieldCount;

    /// <summary>
    /// The column's name, CLR field type, and schema-table metadata. A missing
    /// schema row or value reports size 0, scale 0, and nullable unknown.
    /// </summary>
    public ColumnSpec GetColumn(int ordinal)
    {
        SchemaDataRow? row = SchemaRow(ordinal);
        return ColumnSpec.FromClrType(
            reader.GetName(ordinal),
            reader.GetFieldType(ordinal),
            SchemaColumnSize(row),
            SchemaDecimalDigits(row),
            SchemaNullable(row));
    }

    /// <summary>
    /// The current row's cell as its CLR type; a database NULL stays a NULL
    /// cell and an unmapped CLR type falls back to invariant-culture text.
    /// </summary>
    public DataCell GetValue(int ordinal)
    {
        return DataCell.FromValue(reader.GetValue(ordinal));
    }

    public bool Read() => reader.Read();

    public void Dispose()
    {
        reader.Dispose();
        command.Dispose();
    }

    private SchemaDataRow? SchemaRow(int ordinal)
    {
        if (!schemaTableRead)
        {
            schemaTableRead = true;
            try
            {
                schemaTable = reader.GetSchemaTable();
            }
            catch (InvalidOperationException)
            {
                schemaTable = null;
            }
            catch (NotSupportedException)
            {
                schemaTable = null;
            }
        }
        return schemaTable is not null && ordinal < schemaTable.Rows.Count
            ? schemaTable.Rows[ordinal]
            : null;
    }

    private static object? SchemaValue(SchemaDataRow? row, string column)
    {
        if (row is null || !row.Table.Columns.Contains(column))
        {
            return null;
        }
        object value = row[column];
        return value is DBNull ? null : value;
    }

    private static ulong SchemaColumnSize(SchemaDataRow? row)
    {
        object? value = SchemaValue(row, "ColumnSize");
        if (value is null)
        {
            return 0;
        }
        long size = Convert.ToInt64(value, CultureInfo.InvariantCulture);
        return size > 0 ? (ulong)size : 0;
    }

    private static int SchemaDecimalDigits(SchemaDataRow? row)
    {
        object? value = SchemaValue(row, "NumericScale");
        return value is null ? 0 : Convert.ToInt32(value, CultureInfo.InvariantCulture);
    }

    private static bool SchemaNullable(SchemaDataRow? row)
    {
        object? value = SchemaValue(row, "IsNullable");
        return value is null || Convert.ToBoolean(value, CultureInfo.InvariantCulture);
    }
}
