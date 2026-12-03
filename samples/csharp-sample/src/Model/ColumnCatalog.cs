using System;
using System.Collections.Generic;

namespace FlexOdbc.Sidecar.CSharp.Model
{
    /// <summary>
    /// The four <c>SQLColumns</c> filters. A null value is the application's
    /// null pointer; a non-null string is the filter text, including a valid
    /// zero-length filter.
    /// </summary>
    public sealed record ColumnFilters(
        string? Catalog,
        string? Schema,
        string? Table,
        string? Column);

    /// <summary>
    /// The sample data source's column catalog. It has no catalog or schema, so
    /// <c>TABLE_CAT</c>, <c>TABLE_SCHEM</c>, <c>REMARKS</c>, and
    /// <c>COLUMN_DEF</c> are NULL; the <c>customers</c> and <c>orders</c>
    /// columns carry the metadata their SQL type implies.
    /// </summary>
    public static class ColumnCatalog
    {
        private const int SqlInteger = 4;
        private const int SqlSmallint = 5;
        private const int SqlWVarchar = -9;
        private const int SqlVarchar = 12;
        private const int SqlTypeTimestamp = 93;
        private const int SqlDecimal = 3;
        private const int SqlBit = -7;
        private const int SqlDouble = 8;
        private const int SqlFloat = 6;

        private sealed record SampleColumn(
            string Table,
            string Name,
            int TypeCode,
            ulong ColumnSize,
            int DecimalDigits,
            bool Nullable);

        private static readonly SampleColumn[] SampleColumns =
        {
            new("customers", "customer_id", SqlInteger, 10, 0, false),
            new("customers", "name", SqlWVarchar, 64, 0, false),
            new("customers", "country", SqlVarchar, 2, 0, false),
            new("customers", "created_at", SqlTypeTimestamp, 23, 3, false),
            new("customers", "credit_limit", SqlDecimal, 10, 2, false),
            new("customers", "active", SqlBit, 1, 0, false),
            new("customers", "rating", SqlDouble, 53, 0, false),
            new("orders", "order_id", SqlInteger, 10, 0, false),
            new("orders", "customer_id", SqlInteger, 10, 0, false),
            new("orders", "revenue", SqlDecimal, 10, 2, false),
            new("orders", "order_ts", SqlTypeTimestamp, 23, 3, false),
            new("orders", "discount_rate", SqlDouble, 53, 0, false),
            new("orders", "quantity", SqlInteger, 10, 0, false),
            new("orders", "paid", SqlBit, 1, 0, false),
        };

        /// <summary>The eighteen reference columns of a SQLColumns result set.</summary>
        public static ResultSchema Schema()
        {
            return new ResultSchema(new[]
            {
                new ColumnSpec("TABLE_CAT", SqlVarchar, 128, 0, true),
                new ColumnSpec("TABLE_SCHEM", SqlVarchar, 128, 0, true),
                new ColumnSpec("TABLE_NAME", SqlVarchar, 128, 0, false),
                new ColumnSpec("COLUMN_NAME", SqlVarchar, 128, 0, false),
                new ColumnSpec("DATA_TYPE", SqlSmallint, 5, 0, false),
                new ColumnSpec("TYPE_NAME", SqlVarchar, 128, 0, false),
                new ColumnSpec("COLUMN_SIZE", SqlInteger, 10, 0, true),
                new ColumnSpec("BUFFER_LENGTH", SqlInteger, 10, 0, true),
                new ColumnSpec("DECIMAL_DIGITS", SqlSmallint, 5, 0, true),
                new ColumnSpec("NUM_PREC_RADIX", SqlSmallint, 5, 0, true),
                new ColumnSpec("NULLABLE", SqlSmallint, 5, 0, false),
                new ColumnSpec("REMARKS", SqlVarchar, 254, 0, true),
                new ColumnSpec("COLUMN_DEF", SqlVarchar, 4000, 0, true),
                new ColumnSpec("SQL_DATA_TYPE", SqlSmallint, 5, 0, false),
                new ColumnSpec("SQL_DATETIME_SUB", SqlSmallint, 5, 0, true),
                new ColumnSpec("CHAR_OCTET_LENGTH", SqlInteger, 10, 0, true),
                new ColumnSpec("ORDINAL_POSITION", SqlInteger, 10, 0, false),
                new ColumnSpec("IS_NULLABLE", SqlVarchar, 254, 0, true),
            });
        }

        /// <summary>Apply the filters to the sample catalog.</summary>
        public static IReadOnlyList<DataRow> Rows(ColumnFilters filters)
        {
            // The sample has no catalog or schema, so only a null filter matches.
            if (filters.Catalog is not null || filters.Schema is not null)
            {
                return Array.Empty<DataRow>();
            }

            var rows = new List<DataRow>();
            string currentTable = string.Empty;
            long ordinal = 0;
            foreach (SampleColumn column in SampleColumns)
            {
                if (column.Table != currentTable)
                {
                    currentTable = column.Table;
                    ordinal = 0;
                }
                ordinal++;
                if (!NameMatches(filters.Table, column.Table)
                    || !NameMatches(filters.Column, column.Name))
                {
                    continue;
                }
                rows.Add(Row(column, ordinal));
            }
            return rows;
        }

        private static bool NameMatches(string? pattern, string name)
        {
            return pattern is null || TableCatalog.Like(pattern, name);
        }

        private static DataRow Row(SampleColumn column, long ordinal)
        {
            return DataRow.Of(
                DataCell.Null,
                DataCell.Null,
                DataCell.FromText(column.Table),
                DataCell.FromText(column.Name),
                DataCell.FromInteger(column.TypeCode),
                DataCell.FromText(TypeName(column.TypeCode)),
                DataCell.FromInteger((long)column.ColumnSize),
                DataCell.FromInteger((long)BufferLength(column.TypeCode, column.ColumnSize)),
                IsCharacter(column.TypeCode)
                    ? DataCell.Null
                    : DataCell.FromInteger(column.DecimalDigits),
                OptionalInteger(NumPrecRadix(column.TypeCode)),
                DataCell.FromInteger(column.Nullable ? 1 : 0),
                DataCell.Null,
                DataCell.Null,
                DataCell.FromInteger(SqlDataType(column.TypeCode)),
                OptionalInteger(SqlDatetimeSub(column.TypeCode)),
                OptionalInteger(CharOctetLength(column.TypeCode, column.ColumnSize)),
                DataCell.FromInteger(ordinal),
                DataCell.FromText(column.Nullable ? "YES" : "NO"));
        }

        private static DataCell OptionalInteger(long? value)
        {
            return value is null ? DataCell.Null : DataCell.FromInteger(value.Value);
        }

        private static bool IsCharacter(int typeCode)
        {
            return typeCode is SqlVarchar or SqlWVarchar;
        }

        private static string TypeName(int typeCode)
        {
            return typeCode switch
            {
                SqlInteger => "int",
                SqlSmallint => "smallint",
                SqlWVarchar => "wvarchar",
                SqlVarchar => "varchar",
                SqlTypeTimestamp => "timestamp",
                SqlDecimal => "decimal",
                SqlBit => "bit",
                SqlDouble => "double",
                SqlFloat => "float",
                _ => "unknown",
            };
        }

        private static long? NumPrecRadix(int typeCode)
        {
            return typeCode switch
            {
                SqlInteger or SqlSmallint or SqlDecimal or SqlBit => 10,
                SqlDouble or SqlFloat => 2,
                _ => null,
            };
        }

        private static ulong BufferLength(int typeCode, ulong columnSize)
        {
            return typeCode switch
            {
                SqlInteger => 4,
                SqlSmallint => 2,
                SqlBit => 1,
                SqlDouble => 8,
                SqlFloat => 4,
                SqlTypeTimestamp => 16,
                SqlDecimal => columnSize + 2,
                SqlWVarchar => columnSize * 2,
                _ => columnSize,
            };
        }

        private static long SqlDataType(int typeCode)
        {
            return typeCode == SqlTypeTimestamp ? 9 : typeCode;
        }

        private static long? SqlDatetimeSub(int typeCode)
        {
            return typeCode == SqlTypeTimestamp ? 3 : null;
        }

        private static long? CharOctetLength(int typeCode, ulong columnSize)
        {
            return typeCode switch
            {
                SqlWVarchar => (long)(columnSize * 2),
                SqlVarchar => (long)columnSize,
                _ => null,
            };
        }
    }
}
