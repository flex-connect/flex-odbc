using System;
using System.Collections.Generic;

namespace FlexOdbc.Sidecar.CSharp.Model
{
    /// <summary>
    /// The three <c>SQLSpecialColumns</c> name filters plus its
    /// <c>IdentifierType</c>, <c>Scope</c>, and <c>Nullable</c> options. A null
    /// catalog/schema is the application's null pointer (unconstrained);
    /// <c>Table</c> is required. All three are literal values, not search
    /// patterns.
    /// </summary>
    public sealed record SpecialColumnFilters(
        string? Catalog,
        string? Schema,
        string Table,
        ushort IdentifierType,
        ushort Scope,
        ushort Nullable);

    /// <summary>
    /// The sample data source's special-columns catalog. It has no catalog or
    /// schema, so only a null catalog/schema filter matches. Only
    /// <c>SQL_BEST_ROWID</c> with <c>SQL_SCOPE_CURROW</c> returns the table's
    /// primary-key columns; <c>SQL_ROWVER</c> and any other scope are a
    /// successful, empty result set. The primary-key columns are non-null, so
    /// <c>SQL_NO_NULLS</c> does not exclude them.
    /// </summary>
    public static class SpecialColumnsCatalog
    {
        private const int SqlInteger = 4;
        private const int SqlSmallint = 5;
        private const int SqlWVarchar = -9;

        private const ushort SqlBestRowId = 1;
        private const ushort SqlScopeCurrow = 0;
        private const long SqlPcNotPseudo = 1;

        private sealed record SamplePrimaryKey(string Table, string Column);

        private static readonly SamplePrimaryKey[] SamplePrimaryKeys =
        {
            new("customers", "customer_id"),
            new("orders", "order_id"),
        };

        /// <summary>The eight reference columns of a SQLSpecialColumns result set.</summary>
        public static ResultSchema Schema()
        {
            return new ResultSchema(new[]
            {
                new ColumnSpec("SCOPE", SqlSmallint, 5, 0, true),
                new ColumnSpec("COLUMN_NAME", SqlWVarchar, 128, 0, false),
                new ColumnSpec("DATA_TYPE", SqlSmallint, 5, 0, false),
                new ColumnSpec("TYPE_NAME", SqlWVarchar, 128, 0, false),
                new ColumnSpec("COLUMN_SIZE", SqlInteger, 10, 0, true),
                new ColumnSpec("BUFFER_LENGTH", SqlInteger, 10, 0, true),
                new ColumnSpec("DECIMAL_DIGITS", SqlSmallint, 5, 0, true),
                new ColumnSpec("PSEUDO_COLUMN", SqlSmallint, 5, 0, true),
            });
        }

        /// <summary>Apply the literal filters to the sample catalog.</summary>
        public static IReadOnlyList<DataRow> Rows(SpecialColumnFilters filters)
        {
            // Only the current-row rowid of a primary key is available.
            if (filters.IdentifierType != SqlBestRowId || filters.Scope != SqlScopeCurrow)
            {
                return Array.Empty<DataRow>();
            }
            // The sample has no catalog or schema, so only a null filter matches.
            if (filters.Catalog is not null || filters.Schema is not null)
            {
                return Array.Empty<DataRow>();
            }
            var rows = new List<DataRow>();
            foreach (SamplePrimaryKey key in SamplePrimaryKeys)
            {
                if (!string.Equals(key.Table, filters.Table, StringComparison.Ordinal))
                {
                    continue;
                }
                rows.Add(SpecialColumnRow(key.Column));
            }
            return rows;
        }

        private static DataRow SpecialColumnRow(string column)
        {
            return DataRow.Of(
                DataCell.FromInteger(SqlScopeCurrow),
                DataCell.FromText(column),
                DataCell.FromInteger(SqlInteger),
                DataCell.FromText("INTEGER"),
                DataCell.FromInteger(10),
                DataCell.FromInteger(4),
                DataCell.FromInteger(0),
                DataCell.FromInteger(SqlPcNotPseudo));
        }
    }
}
