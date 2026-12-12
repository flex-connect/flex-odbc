//! The sample data source's procedure-column catalog (`SQLProcedureColumns`).
//!
//! The catalog has no catalog, so `PROCEDURE_CAT` is NULL and the sample's two
//! procedures live in the `dbo` schema. `catalog` is a literal value argument:
//! a null filter is unconstrained and the empty literal denotes procedures
//! without a catalog, so both match the sample; any other non-null value names
//! a catalog the sample does not have. `schema`, `proc`, and `column` are
//! string search patterns: a null filter is unconstrained, a zero-length
//! pattern matches only the empty name, and `%`/`_` are wildcards. Each
//! procedure contributes one `@RETURN_VALUE` return-value column. Rows are
//! ordered by `PROCEDURE_CAT`, `PROCEDURE_SCHEM`, `PROCEDURE_NAME`, and
//! `COLUMN_TYPE`.

use crate::model::table_catalog::like;
use crate::model::{ColumnSpec, DataCell, DataRow, ResultSchema};

const SQL_INTEGER: i32 = 4;
const SQL_SMALLINT: i32 = 5;
const SQL_WVARCHAR: i32 = -9;
const SQL_VARCHAR: i32 = 12;

/// The four `SQLProcedureColumns` filters. `None` is the application's null
/// pointer (unconstrained); `Some` carries the text, including a valid
/// zero-length filter.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ProcedureColumnFilters {
    pub catalog: Option<String>,
    pub schema: Option<String>,
    pub proc: Option<String>,
    pub column: Option<String>,
}

struct SampleProcedure {
    schema: &'static str,
    name: &'static str,
}

const SAMPLE_PROCEDURES: &[SampleProcedure] = &[
    SampleProcedure {
        schema: "dbo",
        name: "usp_customers",
    },
    SampleProcedure {
        schema: "dbo",
        name: "usp_orders",
    },
];

const RETURN_VALUE_COLUMN: &str = "@RETURN_VALUE";

/// The reference's nineteen-column result set for the sample catalog.
pub struct ProcedureColumnsCatalog;

impl ProcedureColumnsCatalog {
    pub fn schema() -> ResultSchema {
        ResultSchema::new(vec![
            ColumnSpec::new("PROCEDURE_CAT", SQL_WVARCHAR, 128, 0, true),
            ColumnSpec::new("PROCEDURE_SCHEM", SQL_WVARCHAR, 128, 0, true),
            ColumnSpec::new("PROCEDURE_NAME", SQL_WVARCHAR, 134, 0, false),
            ColumnSpec::new("COLUMN_NAME", SQL_WVARCHAR, 128, 0, false),
            ColumnSpec::new("COLUMN_TYPE", SQL_SMALLINT, 5, 0, false),
            ColumnSpec::new("DATA_TYPE", SQL_SMALLINT, 5, 0, false),
            ColumnSpec::new("TYPE_NAME", SQL_WVARCHAR, 128, 0, false),
            ColumnSpec::new("COLUMN_SIZE", SQL_INTEGER, 10, 0, true),
            ColumnSpec::new("BUFFER_LENGTH", SQL_INTEGER, 10, 0, true),
            ColumnSpec::new("DECIMAL_DIGITS", SQL_SMALLINT, 5, 0, true),
            ColumnSpec::new("NUM_PREC_RADIX", SQL_SMALLINT, 5, 0, true),
            ColumnSpec::new("NULLABLE", SQL_SMALLINT, 5, 0, false),
            ColumnSpec::new("REMARKS", SQL_VARCHAR, 254, 0, true),
            ColumnSpec::new("COLUMN_DEF", SQL_WVARCHAR, 4000, 0, true),
            ColumnSpec::new("SQL_DATA_TYPE", SQL_SMALLINT, 5, 0, false),
            ColumnSpec::new("SQL_DATETIME_SUB", SQL_SMALLINT, 5, 0, true),
            ColumnSpec::new("CHAR_OCTET_LENGTH", SQL_INTEGER, 10, 0, true),
            ColumnSpec::new("ORDINAL_POSITION", SQL_INTEGER, 10, 0, false),
            ColumnSpec::new("IS_NULLABLE", SQL_VARCHAR, 254, 0, true),
        ])
    }

    /// Apply the filters to the sample catalog and return its columns and rows.
    pub fn select(filters: &ProcedureColumnFilters) -> (ResultSchema, Vec<DataRow>) {
        (Self::schema(), Self::rows(filters))
    }

    pub fn rows(filters: &ProcedureColumnFilters) -> Vec<DataRow> {
        // The sample has no catalog: a null catalog is unconstrained and the
        // empty literal denotes procedures without a catalog, so both match.
        // Any other literal names a catalog the sample does not have.
        if filters
            .catalog
            .as_deref()
            .is_some_and(|catalog| !catalog.is_empty())
        {
            return Vec::new();
        }
        if !pattern_matches(filters.column.as_deref(), RETURN_VALUE_COLUMN) {
            return Vec::new();
        }
        SAMPLE_PROCEDURES
            .iter()
            .filter(|procedure| pattern_matches(filters.schema.as_deref(), procedure.schema))
            .filter(|procedure| pattern_matches(filters.proc.as_deref(), procedure.name))
            .map(|procedure| {
                DataRow::new(vec![
                    DataCell::Null,
                    DataCell::text(procedure.schema),
                    DataCell::text(procedure.name),
                    DataCell::text(RETURN_VALUE_COLUMN),
                    DataCell::integer(5),
                    DataCell::integer(4),
                    DataCell::text("int"),
                    DataCell::integer(10),
                    DataCell::integer(4),
                    DataCell::integer(0),
                    DataCell::integer(10),
                    DataCell::integer(0),
                    DataCell::Null,
                    DataCell::Null,
                    DataCell::integer(4),
                    DataCell::Null,
                    DataCell::Null,
                    DataCell::integer(0),
                    DataCell::text("NO"),
                ])
            })
            .collect()
    }
}

/// Whether a name matches the pattern filter: a null filter is unconstrained.
fn pattern_matches(pattern: Option<&str>, name: &str) -> bool {
    match pattern {
        None => true,
        Some(pattern) => like(pattern, name),
    }
}

#[cfg(test)]
mod tests {
    use super::{ProcedureColumnFilters, ProcedureColumnsCatalog};

    fn filters() -> ProcedureColumnFilters {
        ProcedureColumnFilters::default()
    }

    fn names(filters: &ProcedureColumnFilters) -> Vec<String> {
        ProcedureColumnsCatalog::rows(filters)
            .into_iter()
            .map(|row| match &row.cells[2] {
                crate::model::DataCell::Text(name) => name.clone(),
                other => panic!("unexpected PROCEDURE_NAME cell: {other:?}"),
            })
            .collect()
    }

    #[test]
    fn the_catalog_has_nineteen_reference_columns() {
        let schema = ProcedureColumnsCatalog::schema();
        let names: Vec<&str> = schema.columns.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(
            names,
            [
                "PROCEDURE_CAT",
                "PROCEDURE_SCHEM",
                "PROCEDURE_NAME",
                "COLUMN_NAME",
                "COLUMN_TYPE",
                "DATA_TYPE",
                "TYPE_NAME",
                "COLUMN_SIZE",
                "BUFFER_LENGTH",
                "DECIMAL_DIGITS",
                "NUM_PREC_RADIX",
                "NULLABLE",
                "REMARKS",
                "COLUMN_DEF",
                "SQL_DATA_TYPE",
                "SQL_DATETIME_SUB",
                "CHAR_OCTET_LENGTH",
                "ORDINAL_POSITION",
                "IS_NULLABLE",
            ]
        );
    }

    #[test]
    fn the_catalog_is_a_literal_value_not_a_pattern() {
        assert_eq!(
            names(&filters()),
            ["usp_customers".to_owned(), "usp_orders".to_owned()]
        );
        for catalog in ["flex_odbc_test", "fl%"] {
            let catalog = ProcedureColumnFilters {
                catalog: Some(catalog.to_owned()),
                ..filters()
            };
            assert!(names(&catalog).is_empty(), "catalog {catalog:?}");
        }
        let empty = ProcedureColumnFilters {
            catalog: Some(String::new()),
            ..filters()
        };
        assert_eq!(
            names(&empty),
            ["usp_customers".to_owned(), "usp_orders".to_owned()]
        );
    }

    #[test]
    fn schema_proc_and_column_are_search_patterns() {
        let schema = ProcedureColumnFilters {
            schema: Some("d%".to_owned()),
            ..filters()
        };
        assert_eq!(
            names(&schema),
            ["usp_customers".to_owned(), "usp_orders".to_owned()]
        );
        let proc = ProcedureColumnFilters {
            proc: Some("usp_customer_".to_owned()),
            ..filters()
        };
        assert_eq!(names(&proc), ["usp_customers".to_owned()]);
        let column = ProcedureColumnFilters {
            column: Some("@RETURN%".to_owned()),
            ..filters()
        };
        assert_eq!(
            names(&column),
            ["usp_customers".to_owned(), "usp_orders".to_owned()]
        );
        let column = ProcedureColumnFilters {
            column: Some("@RETURN_VALU_".to_owned()),
            ..filters()
        };
        assert_eq!(
            names(&column),
            ["usp_customers".to_owned(), "usp_orders".to_owned()]
        );
        let proc = ProcedureColumnFilters {
            proc: Some(String::new()),
            ..filters()
        };
        assert!(names(&proc).is_empty());
        let column = ProcedureColumnFilters {
            column: Some("no_such_column_xyz".to_owned()),
            ..filters()
        };
        assert!(names(&column).is_empty());
    }

    #[test]
    fn rows_carry_the_reference_shape() {
        let rows = ProcedureColumnsCatalog::rows(&ProcedureColumnFilters {
            proc: Some("usp_customers".to_owned()),
            ..filters()
        });
        assert_eq!(rows.len(), 1);
        let cells = &rows[0].cells;
        assert_eq!(cells[0], crate::model::DataCell::Null);
        assert_eq!(cells[1], crate::model::DataCell::text("dbo"));
        assert_eq!(cells[2], crate::model::DataCell::text("usp_customers"));
        assert_eq!(cells[3], crate::model::DataCell::text("@RETURN_VALUE"));
        assert_eq!(cells[4], crate::model::DataCell::integer(5));
        assert_eq!(cells[5], crate::model::DataCell::integer(4));
        assert_eq!(cells[6], crate::model::DataCell::text("int"));
        assert_eq!(cells[7], crate::model::DataCell::integer(10));
        assert_eq!(cells[8], crate::model::DataCell::integer(4));
        assert_eq!(cells[17], crate::model::DataCell::integer(0));
        assert_eq!(cells[18], crate::model::DataCell::text("NO"));
    }
}
