using System;
using System.Collections.Generic;
using System.Linq;

namespace FlexOdbc.Sidecar.CSharp.Model
{
    /// <summary>
    /// The three <c>SQLProcedures</c> filters. A null filter is the
    /// application's null pointer (unconstrained). The catalog is a literal
    /// value argument; the schema and procedure names are string search
    /// patterns.
    /// </summary>
    public sealed record ProceduresFilters(
        string? Catalog,
        string? Schema,
        string? Proc);

    /// <summary>
    /// The sample data source's procedure catalog. It has no catalog, so
    /// <c>PROCEDURE_CAT</c> is NULL and the two procedures live in the
    /// <c>dbo</c> schema. The catalog filter is literal; the schema and
    /// procedure-name filters are search patterns.
    /// </summary>
    public static class ProceduresCatalog
    {
        private const int SqlInteger = 4;
        private const int SqlSmallint = 5;
        private const int SqlWVarchar = -9;
        private const int SqlVarchar = 12;

        private sealed record SampleProcedure(
            string Schema,
            string Name,
            long ProcedureType);

        private static readonly SampleProcedure[] SampleProcedureRows =
        {
            new("dbo", "usp_customers", 2),
            new("dbo", "usp_orders", 2),
        };

        /// <summary>The eight reference columns of a SQLProcedures result set.</summary>
        public static ResultSchema Schema()
        {
            return new ResultSchema(new[]
            {
                new ColumnSpec("PROCEDURE_CAT", SqlWVarchar, 128, 0, true),
                new ColumnSpec("PROCEDURE_SCHEM", SqlWVarchar, 128, 0, true),
                new ColumnSpec("PROCEDURE_NAME", SqlWVarchar, 134, 0, false),
                new ColumnSpec("NUM_INPUT_PARAMS", SqlInteger, 10, 0, true),
                new ColumnSpec("NUM_OUTPUT_PARAMS", SqlInteger, 10, 0, true),
                new ColumnSpec("NUM_RESULT_SETS", SqlInteger, 10, 0, true),
                new ColumnSpec("REMARKS", SqlVarchar, 254, 0, true),
                new ColumnSpec("PROCEDURE_TYPE", SqlSmallint, 5, 0, true),
            });
        }

        /// <summary>Apply the literal and pattern filters to the sample catalog.</summary>
        public static IReadOnlyList<DataRow> Rows(ProceduresFilters filters)
        {
            // The sample has no catalog, so only a null catalog matches.
            if (filters.Catalog is not null)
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
                DataCell.FromInteger(-1),
                DataCell.FromInteger(-1),
                DataCell.FromInteger(-1),
                DataCell.Null,
                DataCell.FromInteger(procedure.ProcedureType));
        }
    }
}
