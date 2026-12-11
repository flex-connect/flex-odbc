using System;
using System.Data.Odbc;
using FlexOdbc.Sidecar.CSharp.Model;

namespace FlexOdbc.Sidecar.CSharp.Backend;

/// <summary>A forward row reader over one executed ODBC command.</summary>
internal sealed class OdbcRowReader : IRowReader
{
    private readonly OdbcCommand command;
    private readonly OdbcDataReader reader;

    public OdbcRowReader(OdbcCommand command, OdbcDataReader reader)
    {
        this.command = command;
        this.reader = reader;
    }

    public int FieldCount => reader.FieldCount;

    public string GetName(int ordinal) => reader.GetName(ordinal);

    /// <summary>
    /// The current row's cell as text; a database NULL stays a NULL cell. The
    /// reader schema is not mapped yet, so every non-NULL value is text.
    /// </summary>
    public DataCell GetValue(int ordinal)
    {
        object value = reader.GetValue(ordinal);
        return value is DBNull
            ? DataCell.Null
            : DataCell.FromText(value.ToString() ?? string.Empty);
    }

    public bool Read() => reader.Read();

    public void Dispose()
    {
        reader.Dispose();
        command.Dispose();
    }
}
