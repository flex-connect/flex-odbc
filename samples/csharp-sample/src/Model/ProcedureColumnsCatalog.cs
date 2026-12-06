using System;
using System.Collections.Generic;
using System.Linq;

namespace FlexOdbc.Sidecar.CSharp.Model
{
    /// <summary>
    /// The four <c>SQLProcedureColumns</c> filters. A null filter is the
    /// application's null pointer (unconstrained). The catalog is a literal
    /// value argument; the schema, procedure, and column names are string
    /// search patterns.
    /// </summary>
    public sealed record ProcedureColumnFilters(
        string? Catalog,
        string? Schema,
        string? Proc,
        string? Column);

    /// <summary>
    /// The sample data source's procedure-column catalog. It has no catalog, so
    /// <c>PROCEDURE_CAT</c> is NULL and the two procedures live in the
    /// <c>dbo</c> schema. Each procedure contributes one <c>@RETURN_VALUE</c>
    /// return-value column. The catalog filter is literal; the schema,
    /// procedure-name, and column-name filters are search patterns.
    /// </summary>
    public static class ProcedureColumnsCatalog
    {
        private const int SqlInteger = 4;
        private const int SqlSmallint = 5;
        private const int SqlWVarchar = -9;
        private const int SqlVarchar = 12;

        private const string ReturnValueColumn = "@RETURN_VALUE";

        private sealed record SampleProcedure(string Schema, string Name);

        private static readonly SampleProcedure[] SampleProcedureRows =
        {
            new("dbo", "usp_customers"),
            new("dbo", "usp_orders"),
        };

        /// <summary>The nineteen reference columns of a SQLProcedureColumns result set.</summary>
        public static ResultSchema Schema()
        {
            return new ResultSchema(new[]
            {
                new ColumnSpec("PROCEDURE_CAT", SqlWVarchar, 128, 0, true),
                new ColumnSpec("PROCEDURE_SCHEM", SqlWVarchar, 128, 0, true),
                new ColumnSpec("PROCEDURE_NAME", SqlWVarchar, 134, 0, false),
                new ColumnSpec("COLUMN_NAME", SqlWVarchar, 128, 0, false),
                new ColumnSpec("COLUMN_TYPE", SqlSmallint, 5, 0, false),
                new ColumnSpec("DATA_TYPE", SqlSmallint, 5, 0, false),
                new ColumnSpec("TYPE_NAME", SqlWVarchar, 128, 0, false),
                new ColumnSpec("COLUMN_SIZE", SqlInteger, 10, 0, true),
                new ColumnSpec("BUFFER_LENGTH", SqlInteger, 10, 0, true),
                new ColumnSpec("DECIMAL_DIGITS", SqlSmallint, 5, 0, true),
                new ColumnSpec("NUM_PREC_RADIX", SqlSmallint, 5, 0, true),
                new ColumnSpec("NULLABLE", SqlSmallint, 5, 0, false),
                new ColumnSpec("REMARKS", SqlVarchar, 254, 0, true),
                new ColumnSpec("COLUMN_DEF", SqlWVarchar, 4000, 0, true),
                new ColumnSpec("SQL_DATA_TYPE", SqlSmallint, 5, 0, false),
                new ColumnSpec("SQL_DATETIME_SUB", SqlSmallint, 5, 0, true),
                new ColumnSpec("CHAR_OCTET_LENGTH", SqlInteger, 10, 0, true),
                new ColumnSpec("ORDINAL_POSITION", SqlInteger, 10, 0, false),
                new ColumnSpec("IS_NULLABLE", SqlVarchar, 254, 0, true),
            });
        }

        /// <summary>Apply the literal and pattern filters to the sample catalog.</summary>
        public static IReadOnlyList<DataRow> Rows(ProcedureColumnFilters filters)
        {
            // The sample has no catalog, so only a null catalog matches.
            if (filters.Catalog is not null)
            {
                return Array.Empty<DataRow>();
            }
            if (!PatternMatches(filters.Column, ReturnValueColumn))
            {
                return Array.Empty<DataRow>();
            }
            return SampleProcedureRows
                .Where(procedure => PatternMatches(filters.Schema, procedure.Schema))
                .Where(procedure => PatternMatches(filters.Proc, procedure.Name))
                .Select(procedure => Row(procedure))
                .ToList();
        }

        private static bool PatternMatches(string? pattern, string name)
        {
            return pattern is null || TableCatalog.Like(pattern, name);
        }

        private static DataRow Row(SampleProcedure procedure)
        {
            return DataRow.Of(
                DataCell.Null,
                DataCell.FromText(procedure.Schema),
                DataCell.FromText(procedure.Name),
                DataCell.FromText(ReturnValueColumn),
                DataCell.FromInteger(5),
                DataCell.FromInteger(4),
                DataCell.FromText("int"),
                DataCell.FromInteger(10),
                DataCell.FromInteger(4),
                DataCell.FromInteger(0),
                DataCell.FromInteger(10),
                DataCell.FromInteger(0),
                DataCell.Null,
                DataCell.Null,
                DataCell.FromInteger(4),
                DataCell.Null,
                DataCell.Null,
                DataCell.FromInteger(0),
                DataCell.FromText("NO"));
        }
    }
}
