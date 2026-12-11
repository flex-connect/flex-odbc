using System;

namespace FlexOdbc.Sidecar.CSharp.Model;

/// <summary>One column of a result descriptor.</summary>
public sealed record ColumnSpec(
    string Name,
    int TypeCode,
    ulong ColumnSize,
    int DecimalDigits,
    bool Nullable)
{
    private const int SqlInteger = 4;
    private const int SqlBigInt = -5;
    private const int SqlDecimal = 3;
    private const int SqlReal = 7;
    private const int SqlDouble = 8;
    private const int SqlBit = -7;
    private const int SqlVarchar = 12;
    private const int SqlTypeTimestamp = 93;
    private const int SqlVarBinary = -3;

    /// <summary>
    /// Build a column descriptor from a reader's CLR field type and
    /// schema-table values. Unmapped CLR types report <c>SQL_VARCHAR</c>.
    /// </summary>
    public static ColumnSpec FromClrType(
        string name,
        Type fieldType,
        ulong columnSize,
        int decimalDigits,
        bool nullable)
    {
        return new ColumnSpec(
            name,
            TypeCodeFor(fieldType),
            columnSize,
            decimalDigits,
            nullable);
    }

    /// <summary>The ODBC SQL type code for a CLR field type.</summary>
    public static int TypeCodeFor(Type fieldType)
    {
        if (fieldType == typeof(string))
        {
            return SqlVarchar;
        }
        if (fieldType == typeof(DateTime))
        {
            return SqlTypeTimestamp;
        }
        if (fieldType == typeof(byte[]))
        {
            return SqlVarBinary;
        }
        if (fieldType == typeof(decimal))
        {
            return SqlDecimal;
        }
        if (fieldType == typeof(float))
        {
            return SqlReal;
        }
        if (fieldType == typeof(double))
        {
            return SqlDouble;
        }
        if (fieldType == typeof(bool))
        {
            return SqlBit;
        }
        if (fieldType == typeof(sbyte)
            || fieldType == typeof(byte)
            || fieldType == typeof(short)
            || fieldType == typeof(ushort)
            || fieldType == typeof(int))
        {
            return SqlInteger;
        }
        if (fieldType == typeof(uint) || fieldType == typeof(long))
        {
            return SqlBigInt;
        }
        return SqlVarchar;
    }
}
