using System;
using System.Collections.Generic;
using System.Linq;

namespace FlexOdbc.Sidecar.CSharp.Model
{
    /// <summary>
    /// The four <c>SQLColumnPrivileges</c> filters. A null filter is the
    /// application's null pointer (unconstrained). The catalog, schema, and
    /// table names are literal value arguments; the column name is a string
    /// search pattern. The table name is required.
    /// </summary>
    public sealed record ColumnPrivilegeFilters(
        string? Catalog,
        string? Schema,
        string Table,
        string? Column);

    /// <summary>
    /// The sample data source's column-privilege catalog. It has no catalog, so
    /// <c>TABLE_CAT</c> is NULL and the two tables live in the <c>dbo</c>
    /// schema. Every column grants the four reference column privileges by and
    /// to <c>dbo</c>, grantable. The catalog, schema, and table filters are
    /// literal; the column filter is a search pattern.
    /// </summary>
    public static class ColumnPrivilegesCatalog
    {
        private const int SqlWVarchar = -9;
        private const int SqlVarchar = 12;

        private const string SampleSchema = "dbo";
        private const string SampleGrantee = "dbo";
        private const string SampleIsGrantable = "YES";

        private static readonly (string Table, string Column)[] SampleColumns =
        {
            ("customers", "customer_id"),
            ("customers", "name"),
            ("customers", "country"),
            ("customers", "created_at"),
            ("customers", "credit_limit"),
            ("customers", "active"),
            ("customers", "rating"),
            ("orders", "order_id"),
            ("orders", "customer_id"),
            ("orders", "revenue"),
            ("orders", "order_ts"),
            ("orders", "discount_rate"),
            ("orders", "quantity"),
            ("orders", "paid"),
        };

        private static readonly string[] SamplePrivileges =
        {
            "INSERT", "REFERENCES", "SELECT", "UPDATE",
        };

        /// <summary>The eight reference columns of a SQLColumnPrivileges result set.</summary>
        public static ResultSchema Schema()
        {
            return new ResultSchema(new[]
            {
                new ColumnSpec("TABLE_CAT", SqlWVarchar, 128, 0, true),
                new ColumnSpec("TABLE_SCHEM", SqlWVarchar, 128, 0, true),
                new ColumnSpec("TABLE_NAME", SqlWVarchar, 128, 0, false),
                new ColumnSpec("COLUMN_NAME", SqlWVarchar, 128, 0, false),
                new ColumnSpec("GRANTOR", SqlWVarchar, 128, 0, true),
                new ColumnSpec("GRANTEE", SqlWVarchar, 128, 0, false),
                new ColumnSpec("PRIVILEGE", SqlVarchar, 32, 0, false),
                new ColumnSpec("IS_GRANTABLE", SqlVarchar, 3, 0, true),
            });
        }

        /// <summary>Apply the literal and pattern filters to the sample catalog.</summary>
        public static IReadOnlyList<DataRow> Rows(ColumnPrivilegeFilters filters)
        {
            // The sample has no catalog, so only a null catalog matches.
            if (filters.Catalog is not null
                || !LiteralMatches(filters.Schema, SampleSchema))
            {
                return Array.Empty<DataRow>();
            }
            // The reference orders the rows by TABLE_CAT, TABLE_SCHEM,
            // TABLE_NAME, COLUMN_NAME, PRIVILEGE. TABLE_CAT is NULL and
            // TABLE_SCHEM is the constant dbo, so ordering the selected columns
            // by table and name, then the privileges, gives the reference order.
            // Do not reorder SampleColumns: it is the sample's ordinal order.
            return SampleColumns
                .Where(sample => LiteralMatches(filters.Table, sample.Table))
                .Where(sample => PatternMatches(filters.Column, sample.Column))
                .OrderBy(sample => sample.Table, StringComparer.Ordinal)
                .ThenBy(sample => sample.Column, StringComparer.Ordinal)
                .SelectMany(sample => SamplePrivileges
                    .OrderBy(privilege => privilege, StringComparer.Ordinal)
                    .Select(privilege => Row(sample.Table, sample.Column, privilege)))
                .ToList();
        }

        private static bool LiteralMatches(string? value, string name)
        {
            return value is null || value == name;
        }

        private static bool PatternMatches(string? pattern, string name)
        {
            return pattern is null || TableCatalog.Like(pattern, name);
        }

        private static DataRow Row(string table, string column, string privilege)
        {
            return DataRow.Of(
                DataCell.Null,
                DataCell.FromText(SampleSchema),
                DataCell.FromText(table),
                DataCell.FromText(column),
                DataCell.FromText(SampleSchema),
                DataCell.FromText(SampleGrantee),
                DataCell.FromText(privilege),
                DataCell.FromText(SampleIsGrantable));
        }
    }
}
