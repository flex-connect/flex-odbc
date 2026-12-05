using System;
using System.Collections.Generic;

namespace FlexOdbc.Sidecar.CSharp.Model
{
    /// <summary>
    /// The six <c>SQLForeignKeys</c> filters. Each null value is the
    /// application's null pointer; a null table selects one of the reference's
    /// modes, and the host rejects both table names being null. All six are
    /// literal values, not search patterns.
    /// </summary>
    public sealed record ForeignKeyFilters(
        string? PkCatalog,
        string? PkSchema,
        string? PkTable,
        string? FkCatalog,
        string? FkSchema,
        string? FkTable);

    /// <summary>
    /// The sample data source's foreign-key catalog. It has no catalog or
    /// schema, so the four catalog/schema columns are NULL. The sample has one
    /// relationship: <c>orders.customer_id</c> refers to
    /// <c>customers.customer_id</c>.
    /// </summary>
    public static class ForeignKeyCatalog
    {
        private const int SqlSmallint = 5;
        private const int SqlWVarchar = -9;

        private sealed record SampleForeignKey(
            string PkTable,
            string PkColumn,
            string FkTable,
            string FkColumn,
            string FkName,
            string PkName);

        private static readonly SampleForeignKey Sample =
            new("customers", "customer_id", "orders", "customer_id",
                "FK_orders_customers", "PK_customers");

        /// <summary>The fourteen reference columns of a SQLForeignKeys result set.</summary>
        public static ResultSchema Schema()
        {
            return new ResultSchema(new[]
            {
                new ColumnSpec("PKTABLE_CAT", SqlWVarchar, 128, 0, true),
                new ColumnSpec("PKTABLE_SCHEM", SqlWVarchar, 128, 0, true),
                new ColumnSpec("PKTABLE_NAME", SqlWVarchar, 128, 0, false),
                new ColumnSpec("PKCOLUMN_NAME", SqlWVarchar, 128, 0, false),
                new ColumnSpec("FKTABLE_CAT", SqlWVarchar, 128, 0, true),
                new ColumnSpec("FKTABLE_SCHEM", SqlWVarchar, 128, 0, true),
                new ColumnSpec("FKTABLE_NAME", SqlWVarchar, 128, 0, false),
                new ColumnSpec("FKCOLUMN_NAME", SqlWVarchar, 128, 0, false),
                new ColumnSpec("KEY_SEQ", SqlSmallint, 5, 0, false),
                new ColumnSpec("UPDATE_RULE", SqlSmallint, 5, 0, true),
                new ColumnSpec("DELETE_RULE", SqlSmallint, 5, 0, true),
                new ColumnSpec("FK_NAME", SqlWVarchar, 128, 0, true),
                new ColumnSpec("PK_NAME", SqlWVarchar, 128, 0, true),
                new ColumnSpec("DEFERRABILITY", SqlSmallint, 5, 0, true),
            });
        }

        /// <summary>Apply the literal filters to the sample catalog.</summary>
        public static IReadOnlyList<DataRow> Rows(ForeignKeyFilters filters)
        {
            // The sample has no catalog or schema, so only a null filter matches.
            if (filters.PkCatalog is not null || filters.PkSchema is not null
                || filters.FkCatalog is not null || filters.FkSchema is not null)
            {
                return Array.Empty<DataRow>();
            }
            return Matches(filters) ? new[] { Row() } : Array.Empty<DataRow>();
        }

        private static bool Matches(ForeignKeyFilters filters)
        {
            bool pkMatches = filters.PkTable is null
                ? false
                : string.Equals(filters.PkTable, Sample.PkTable, StringComparison.Ordinal);
            bool fkMatches = filters.FkTable is null
                ? false
                : string.Equals(filters.FkTable, Sample.FkTable, StringComparison.Ordinal);
            return (filters.PkTable is null || pkMatches)
                && (filters.FkTable is null || fkMatches)
                && (filters.PkTable is not null || filters.FkTable is not null);
        }

        private static DataRow Row()
        {
            return DataRow.Of(
                DataCell.Null,
                DataCell.Null,
                DataCell.FromText(Sample.PkTable),
                DataCell.FromText(Sample.PkColumn),
                DataCell.Null,
                DataCell.Null,
                DataCell.FromText(Sample.FkTable),
                DataCell.FromText(Sample.FkColumn),
                DataCell.FromInteger(1),
                DataCell.FromInteger(1),
                DataCell.FromInteger(1),
                DataCell.FromText(Sample.FkName),
                DataCell.FromText(Sample.PkName),
                DataCell.FromInteger(7));
        }
    }
}
