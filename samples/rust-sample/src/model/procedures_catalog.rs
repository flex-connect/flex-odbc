//! The sample data source's procedure catalog (`SQLProcedures`).
//!
//! The catalog has no catalog, so `PROCEDURE_CAT` is NULL and the sample's two
//! procedures live in the `dbo` schema. `catalog` is a literal value argument:
//! a null filter is unconstrained and any non-null value matches no procedure
//! (the sample has no catalog). `schema` and `proc` are string search patterns:
//! a null filter is unconstrained, a zero-length pattern matches only the empty
//! name, and `%`/`_` are wildcards. Rows are ordered by `PROCEDURE_CAT`,
//! `PROCEDURE_SCHEM`, and `PROCEDURE_NAME`.

use crate::model::table_catalog::like;
use crate::model::{ColumnSpec, DataCell, DataRow, ResultSchema};

const SQL_INTEGER: i32 = 4;
const SQL_SMALLINT: i32 = 5;
const SQL_WVARCHAR: i32 = -9;
const SQL_VARCHAR: i32 = 12;

/// The three `SQLProcedures` filters. `None` is the application's null
/// pointer (unconstrained); `Some` carries the text, including a valid
/// zero-length filter.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ProceduresFilters {
    pub catalog: Option<String>,
    pub schema: Option<String>,
    pub proc: Option<String>,
}

struct SampleProcedure {
    schema: &'static str,
    name: &'static str,
    procedure_type: i64,
}

const SAMPLE_PROCEDURES: &[SampleProcedure] = &[
    SampleProcedure {
        schema: "dbo",
        name: "usp_customers",
        procedure_type: 2,
    },
    SampleProcedure {
        schema: "dbo",
        name: "usp_orders",
        procedure_type: 2,
    },
];

/// The reference's eight-column result set for the sample catalog.
pub struct ProceduresCatalog;

impl ProceduresCatalog {
    pub fn schema() -> ResultSchema {
        ResultSchema::new(vec![
            ColumnSpec::new("PROCEDURE_CAT", SQL_WVARCHAR, 128, 0, true),
            ColumnSpec::new("PROCEDURE_SCHEM", SQL_WVARCHAR, 128, 0, true),
            ColumnSpec::new("PROCEDURE_NAME", SQL_WVARCHAR, 134, 0, false),
            ColumnSpec::new("NUM_INPUT_PARAMS", SQL_INTEGER, 10, 0, true),
            ColumnSpec::new("NUM_OUTPUT_PARAMS", SQL_INTEGER, 10, 0, true),
            ColumnSpec::new("NUM_RESULT_SETS", SQL_INTEGER, 10, 0, true),
            ColumnSpec::new("REMARKS", SQL_VARCHAR, 254, 0, true),
            ColumnSpec::new("PROCEDURE_TYPE", SQL_SMALLINT, 5, 0, true),
        ])
    }

    /// Apply the filters to the sample catalog and return its columns and rows.
    pub fn select(filters: &ProceduresFilters) -> (ResultSchema, Vec<DataRow>) {
        (Self::schema(), Self::rows(filters))
    }

    pub fn rows(filters: &ProceduresFilters) -> Vec<DataRow> {
        // The sample has no catalog, so only a null catalog matches.
        if filters.catalog.is_some() {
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
                    DataCell::integer(-1),
                    DataCell::integer(-1),
                    DataCell::integer(-1),
                    DataCell::Null,
                    DataCell::integer(procedure.procedure_type),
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
    use super::{ProceduresCatalog, ProceduresFilters};

    fn filters() -> ProceduresFilters {
        ProceduresFilters::default()
    }

    fn names(filters: &ProceduresFilters) -> Vec<String> {
        ProceduresCatalog::rows(filters)
            .into_iter()
            .map(|row| match &row.cells[2] {
                crate::model::DataCell::Text(name) => name.clone(),
                other => panic!("unexpected PROCEDURE_NAME cell: {other:?}"),
            })
            .collect()
    }

    #[test]
    fn the_catalog_has_eight_reference_columns() {
        let schema = ProceduresCatalog::schema();
        let names: Vec<&str> = schema.columns.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(
            names,
            [
                "PROCEDURE_CAT",
                "PROCEDURE_SCHEM",
                "PROCEDURE_NAME",
                "NUM_INPUT_PARAMS",
                "NUM_OUTPUT_PARAMS",
                "NUM_RESULT_SETS",
                "REMARKS",
                "PROCEDURE_TYPE",
            ]
        );
    }

    #[test]
    fn the_catalog_is_a_literal_value_not_a_pattern() {
        assert_eq!(
            names(&filters()),
            ["usp_customers".to_owned(), "usp_orders".to_owned()]
        );
        let catalog = ProceduresFilters {
            catalog: Some(String::new()),
            ..filters()
        };
        assert!(names(&catalog).is_empty());
        let catalog = ProceduresFilters {
            catalog: Some("flex_odbc_test".to_owned()),
            ..filters()
        };
        assert!(names(&catalog).is_empty());
        let catalog = ProceduresFilters {
            catalog: Some("fl%".to_owned()),
            ..filters()
        };
        assert!(names(&catalog).is_empty());
    }

    #[test]
    fn schema_and_proc_are_search_patterns() {
        let schema = ProceduresFilters {
            schema: Some("dbo".to_owned()),
            ..filters()
        };
        assert_eq!(
            names(&schema),
            ["usp_customers".to_owned(), "usp_orders".to_owned()]
        );
        let schema = ProceduresFilters {
            schema: Some("d%".to_owned()),
            ..filters()
        };
        assert_eq!(
            names(&schema),
            ["usp_customers".to_owned(), "usp_orders".to_owned()]
        );
        let proc = ProceduresFilters {
            proc: Some("usp_%".to_owned()),
            ..filters()
        };
        assert_eq!(
            names(&proc),
            ["usp_customers".to_owned(), "usp_orders".to_owned()]
        );
        let proc = ProceduresFilters {
            proc: Some("usp_customer_".to_owned()),
            ..filters()
        };
        assert_eq!(names(&proc), ["usp_customers".to_owned()]);
        let empty = ProceduresFilters {
            proc: Some(String::new()),
            ..filters()
        };
        assert!(names(&empty).is_empty());
        let no_match = ProceduresFilters {
            proc: Some("no_such_proc_xyz".to_owned()),
            ..filters()
        };
        assert!(names(&no_match).is_empty());
    }

    #[test]
    fn rows_carry_the_reference_shape() {
        let rows = ProceduresCatalog::rows(&ProceduresFilters {
            proc: Some("usp_customers".to_owned()),
            ..filters()
        });
        assert_eq!(rows.len(), 1);
        let cells = &rows[0].cells;
        assert_eq!(cells[0], crate::model::DataCell::Null);
        assert_eq!(cells[1], crate::model::DataCell::text("dbo"));
        assert_eq!(cells[2], crate::model::DataCell::text("usp_customers"));
        assert_eq!(cells[3], crate::model::DataCell::integer(-1));
        assert_eq!(cells[4], crate::model::DataCell::integer(-1));
        assert_eq!(cells[5], crate::model::DataCell::integer(-1));
        assert_eq!(cells[6], crate::model::DataCell::Null);
        assert_eq!(cells[7], crate::model::DataCell::integer(2));
    }
}
