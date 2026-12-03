using System;
using System.Collections.Generic;
using System.Linq;

namespace FlexOdbc.Sidecar.CSharp.Model
{
    /// <summary>
    /// The four <c>SQLTables</c> filters. A null value is the application's null
    /// pointer; a non-null string is the filter text, including a valid
    /// zero-length filter.
    /// </summary>
    public sealed record TableFilters(
        string? Catalog,
        string? Schema,
        string? Table,
        string? TableType);

    /// <summary>
    /// The sample data source's table catalog. It has no catalog or schema, so
    /// <c>TABLE_CAT</c>, <c>TABLE_SCHEM</c>, and <c>REMARKS</c> are NULL;
    /// <c>customers</c> and <c>orders</c> are the only tables and both are
    /// <c>TABLE</c>.
    /// </summary>
    public static class TableCatalog
    {
        private const int SqlWVarchar = -9;
        private const int SqlVarchar = 12;
        private const string TableType = "TABLE";

        private static readonly string[] SampleTables = { "customers", "orders" };

        public static ResultSchema Schema()
        {
            return new ResultSchema(new[]
            {
                new ColumnSpec("TABLE_CAT", SqlWVarchar, 128, 0, true),
                new ColumnSpec("TABLE_SCHEM", SqlWVarchar, 128, 0, true),
                new ColumnSpec("TABLE_NAME", SqlWVarchar, 128, 0, true),
                new ColumnSpec("TABLE_TYPE", SqlVarchar, 32, 0, true),
                new ColumnSpec("REMARKS", SqlVarchar, 254, 0, true),
            });
        }

        /// <summary>Apply the filters to the sample catalog.</summary>
        public static IReadOnlyList<DataRow> Rows(TableFilters filters)
        {
            // The sample has no catalog or schema, so only a null filter matches.
            if (filters.Catalog is not null || filters.Schema is not null)
            {
                return Array.Empty<DataRow>();
            }

            return SampleTables
                .Where(name => TableMatches(filters.Table, name))
                .Where(_ => TableTypeMatches(filters.TableType, TableType))
                .Select(name => DataRow.Of(
                    DataCell.Null,
                    DataCell.Null,
                    DataCell.FromText(name),
                    DataCell.FromText(TableType),
                    DataCell.Null))
                .ToList();
        }

        private static bool TableMatches(string? pattern, string name)
        {
            return pattern is null || Like(pattern, name);
        }

        /// <summary>SQL LIKE matching: <c>%</c> is zero or more characters and
        /// <c>_</c> is exactly one.</summary>
        internal static bool Like(string pattern, string text)
        {
            char[] patternChars = pattern.ToCharArray();
            char[] textChars = text.ToCharArray();
            var matches = new bool[patternChars.Length + 1, textChars.Length + 1];
            matches[0, 0] = true;
            for (int index = 1; index <= patternChars.Length; index++)
            {
                if (patternChars[index - 1] == '%')
                {
                    matches[index, 0] = matches[index - 1, 0];
                }
            }
            for (int index = 1; index <= patternChars.Length; index++)
            {
                for (int position = 1; position <= textChars.Length; position++)
                {
                    matches[index, position] = patternChars[index - 1] switch
                    {
                        '%' => matches[index - 1, position] || matches[index, position - 1],
                        '_' => matches[index - 1, position - 1],
                        char literal => matches[index - 1, position - 1]
                            && literal == textChars[position - 1],
                    };
                }
            }
            return matches[patternChars.Length, textChars.Length];
        }

        /// <summary>Whether a table type is selected by the value-list filter.
        /// A null filter is unconstrained and an empty list applies no
        /// restriction.</summary>
        private static bool TableTypeMatches(string? list, string tableType)
        {
            if (list is null || list.Length == 0)
            {
                return true;
            }
            return list
                .Split(',')
                .Select(item => item.Trim().Trim('\''))
                .Any(item => string.Equals(item, tableType, StringComparison.OrdinalIgnoreCase));
        }
    }
}
