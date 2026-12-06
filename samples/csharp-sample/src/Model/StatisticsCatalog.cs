using System;
using System.Collections.Generic;
using System.Linq;

namespace FlexOdbc.Sidecar.CSharp.Model
{
    /// <summary>
    /// The three <c>SQLStatistics</c> filters plus its <c>Unique</c> and
    /// <c>Reserved</c> options. A null catalog/schema is the application's null
    /// pointer (unconstrained); <c>Table</c> is required. All three are literal
    /// values, not search patterns.
    /// </summary>
    public sealed record StatisticsFilters(
        string? Catalog,
        string? Schema,
        string Table,
        ushort Unique,
        ushort Reserved);

    /// <summary>
    /// The sample data source's statistics catalog. It has no catalog or
    /// schema, so <c>TABLE_CAT</c> and <c>TABLE_SCHEM</c> are NULL. Each table
    /// returns its table statistic and its unique primary-key index; the table
    /// statistic is returned for either <c>Unique</c> value.
    /// </summary>
    public static class StatisticsCatalog
    {
        private const int SqlChar = 1;
        private const int SqlInteger = 4;
        private const int SqlSmallint = 5;
        private const int SqlVarchar = 12;
        private const int SqlWVarchar = -9;

        private const long SqlTableStat = 0;
        private const long SqlIndexClustered = 1;

        private const ushort SqlIndexUnique = 0;
        private const ushort SqlIndexAll = 1;

        private sealed record SampleStatistics(
            string Table,
            string Column,
            string IndexName,
            long TableRows);

        private static readonly SampleStatistics[] SampleStatisticsRows =
        {
            new("customers", "customer_id", "PK_customers", 6),
            new("orders", "order_id", "PK_orders", 7),
        };

        /// <summary>The thirteen reference columns of a SQLStatistics result set.</summary>
        public static ResultSchema Schema()
        {
            return new ResultSchema(new[]
            {
                new ColumnSpec("TABLE_CAT", SqlWVarchar, 128, 0, true),
                new ColumnSpec("TABLE_SCHEM", SqlWVarchar, 128, 0, true),
                new ColumnSpec("TABLE_NAME", SqlWVarchar, 128, 0, false),
                new ColumnSpec("NON_UNIQUE", SqlSmallint, 5, 0, true),
                new ColumnSpec("INDEX_QUALIFIER", SqlWVarchar, 128, 0, true),
                new ColumnSpec("INDEX_NAME", SqlWVarchar, 128, 0, true),
                new ColumnSpec("TYPE", SqlSmallint, 5, 0, false),
                new ColumnSpec("ORDINAL_POSITION", SqlSmallint, 5, 0, true),
                new ColumnSpec("COLUMN_NAME", SqlWVarchar, 128, 0, true),
                new ColumnSpec("ASC_OR_DESC", SqlChar, 1, 0, true),
                new ColumnSpec("CARDINALITY", SqlInteger, 10, 0, true),
                new ColumnSpec("PAGES", SqlInteger, 10, 0, true),
                new ColumnSpec("FILTER_CONDITION", SqlVarchar, 128, 0, true),
            });
        }

        /// <summary>Apply the literal filters to the sample catalog.</summary>
        public static IReadOnlyList<DataRow> Rows(StatisticsFilters filters)
        {
            // The sample has no catalog or schema, so only a null filter matches.
            if (filters.Catalog is not null || filters.Schema is not null)
            {
                return Array.Empty<DataRow>();
            }
            var rows = new List<DataRow>();
            foreach (SampleStatistics statistics in SampleStatisticsRows)
            {
                if (!string.Equals(statistics.Table, filters.Table, StringComparison.Ordinal))
                {
                    continue;
                }
                rows.Add(TableRow(statistics));
                // Every sample index is unique, so both Unique values include it.
                if (filters.Unique == SqlIndexAll || filters.Unique == SqlIndexUnique)
                {
                    rows.Add(IndexRow(statistics));
                }
            }
            return rows;
        }

        private static DataRow TableRow(SampleStatistics statistics)
        {
            return DataRow.Of(
                DataCell.Null,
                DataCell.Null,
                DataCell.FromText(statistics.Table),
                DataCell.Null,
                DataCell.Null,
                DataCell.Null,
                DataCell.FromInteger(SqlTableStat),
                DataCell.Null,
                DataCell.Null,
                DataCell.Null,
                DataCell.FromInteger(statistics.TableRows),
                DataCell.FromInteger(1),
                DataCell.Null);
        }

        private static DataRow IndexRow(SampleStatistics statistics)
        {
            return DataRow.Of(
                DataCell.Null,
                DataCell.Null,
                DataCell.FromText(statistics.Table),
                DataCell.FromInteger(0),
                DataCell.Null,
                DataCell.FromText(statistics.IndexName),
                DataCell.FromInteger(SqlIndexClustered),
                DataCell.FromInteger(1),
                DataCell.FromText(statistics.Column),
                DataCell.FromText("A"),
                DataCell.FromInteger(statistics.TableRows),
                DataCell.FromInteger(1),
                DataCell.Null);
        }
    }
}
