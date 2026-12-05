using System;
using System.Collections.Generic;
using System.Linq;

namespace FlexOdbc.Sidecar.CSharp.Model
{
    /// <summary>
    /// The three <c>SQLPrimaryKeys</c> filters. A null catalog/schema is the
    /// application's null pointer (unconstrained); <c>Table</c> is required.
    /// All three are literal values, not search patterns.
    /// </summary>
    public sealed record PrimaryKeyFilters(
        string? Catalog,
        string? Schema,
        string Table);

    /// <summary>
    /// The sample data source's primary-key catalog. It has no catalog or
    /// schema, so <c>TABLE_CAT</c> and <c>TABLE_SCHEM</c> are NULL; the
    /// <c>customers.customer_id</c> and <c>orders.order_id</c> keys are
    /// sequence 1.
    /// </summary>
    public static class PrimaryKeyCatalog
    {
        private const int SqlSmallint = 5;
        private const int SqlWVarchar = -9;

        private sealed record SamplePrimaryKey(
            string Table,
            string Column,
            string PkName);

        private static readonly SamplePrimaryKey[] SamplePrimaryKeys =
        {
            new("customers", "customer_id", "PK_customers"),
            new("orders", "order_id", "PK_orders"),
        };

        /// <summary>The six reference columns of a SQLPrimaryKeys result set.</summary>
        public static ResultSchema Schema()
        {
            return new ResultSchema(new[]
            {
                new ColumnSpec("TABLE_CAT", SqlWVarchar, 128, 0, true),
                new ColumnSpec("TABLE_SCHEM", SqlWVarchar, 128, 0, true),
                new ColumnSpec("TABLE_NAME", SqlWVarchar, 128, 0, false),
                new ColumnSpec("COLUMN_NAME", SqlWVarchar, 128, 0, false),
                new ColumnSpec("KEY_SEQ", SqlSmallint, 5, 0, false),
                new ColumnSpec("PK_NAME", SqlWVarchar, 128, 0, true),
            });
        }

        /// <summary>Apply the literal filters to the sample catalog.</summary>
        public static IReadOnlyList<DataRow> Rows(PrimaryKeyFilters filters)
        {
            // The sample has no catalog or schema, so only a null filter matches.
            if (filters.Catalog is not null || filters.Schema is not null)
            {
                return Array.Empty<DataRow>();
            }
            return SamplePrimaryKeys
                .Where(key => string.Equals(key.Table, filters.Table, StringComparison.Ordinal))
                .Select(Row)
                .ToArray();
        }

        private static DataRow Row(SamplePrimaryKey key)
        {
            return DataRow.Of(
                DataCell.Null,
                DataCell.Null,
                DataCell.FromText(key.Table),
                DataCell.FromText(key.Column),
                DataCell.FromInteger(1),
                DataCell.FromText(key.PkName));
        }
    }
}
