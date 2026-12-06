using System;
using System.Collections.Generic;
using System.Linq;

namespace FlexOdbc.Sidecar.CSharp.Model
{
    /// <summary>
    /// The three <c>SQLTablePrivileges</c> filters. A null filter is the
    /// application's null pointer (unconstrained). The catalog is a literal
    /// value argument; the schema and table names are string search patterns.
    /// </summary>
    public sealed record TablePrivilegeFilters(
        string? Catalog,
        string? Schema,
        string? Table);

    /// <summary>
    /// The sample data source's table-privilege catalog. It has no catalog, so
    /// <c>TABLE_CAT</c> is NULL and the two tables live in the <c>dbo</c>
    /// schema. Every table grants the five reference privileges by and to
    /// <c>dbo</c>, grantable. The catalog filter is literal; the schema and
    /// table-name filters are search patterns.
    /// </summary>
    public static class TablePrivilegesCatalog
    {
        private const int SqlWVarchar = -9;
        private const int SqlVarchar = 12;

        private const string SampleSchema = "dbo";
        private const string SampleGrantee = "dbo";
        private const string SampleIsGrantable = "YES";

        private static readonly string[] SampleTables = { "customers", "orders" };
        private static readonly string[] SamplePrivileges =
        {
            "DELETE", "INSERT", "REFERENCES", "SELECT", "UPDATE",
        };

        /// <summary>The seven reference columns of a SQLTablePrivileges result set.</summary>
        public static ResultSchema Schema()
        {
            return new ResultSchema(new[]
            {
                new ColumnSpec("TABLE_CAT", SqlWVarchar, 128, 0, true),
                new ColumnSpec("TABLE_SCHEM", SqlWVarchar, 128, 0, true),
                new ColumnSpec("TABLE_NAME", SqlWVarchar, 128, 0, false),
                new ColumnSpec("GRANTOR", SqlWVarchar, 128, 0, true),
                new ColumnSpec("GRANTEE", SqlWVarchar, 128, 0, false),
                new ColumnSpec("PRIVILEGE", SqlVarchar, 32, 0, false),
                new ColumnSpec("IS_GRANTABLE", SqlVarchar, 3, 0, true),
            });
        }

        /// <summary>Apply the literal and pattern filters to the sample catalog.</summary>
        public static IReadOnlyList<DataRow> Rows(TablePrivilegeFilters filters)
        {
            // The sample has no catalog, so only a null catalog matches.
            if (filters.Catalog is not null
                || !PatternMatches(filters.Schema, SampleSchema))
            {
                return Array.Empty<DataRow>();
            }
            return SampleTables
                .Where(table => PatternMatches(filters.Table, table))
                .SelectMany(table => SamplePrivileges.Select(
                    privilege => Row(table, privilege)))
                .ToList();
        }

        private static bool PatternMatches(string? pattern, string name)
        {
            return pattern is null || TableCatalog.Like(pattern, name);
        }

        private static DataRow Row(string table, string privilege)
        {
            return DataRow.Of(
                DataCell.Null,
                DataCell.FromText(SampleSchema),
                DataCell.FromText(table),
                DataCell.FromText(SampleSchema),
                DataCell.FromText(SampleGrantee),
                DataCell.FromText(privilege),
                DataCell.FromText(SampleIsGrantable));
        }
    }
}
