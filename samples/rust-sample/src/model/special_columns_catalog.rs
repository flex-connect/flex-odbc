//! The sample data source's special-columns catalog (`SQLSpecialColumns`).
//!
//! The catalog has no catalog or schema, so only a null `catalog`/`schema`
//! filter matches. All three names are literal value arguments, not search
//! patterns: `catalog`/`schema` null is unconstrained and any non-null value
//! matches no table, while `table` is required and compared for equality. Only
//! `SQL_BEST_ROWID` with `SQL_SCOPE_CURROW` returns the table's primary-key
//! columns; `SQL_ROWVER` and any other scope are a successful, empty result
//! set. The primary-key columns are non-null, so `SQL_NO_NULLS` does not
//! exclude them.

use crate::model::{ColumnSpec, DataCell, DataRow, ResultSchema};

const SQL_INTEGER: i32 = 4;
const SQL_SMALLINT: i32 = 5;
const SQL_WVARCHAR: i32 = -9;

/// `SQLSpecialColumns.IdentifierType`, `Scope`, and `PSEUDO_COLUMN` values.
const SQL_BEST_ROWID: u16 = 1;
const SQL_SCOPE_CURROW: u16 = 0;
const SQL_PC_NOT_PSEUDO: i64 = 1;

/// The three `SQLSpecialColumns` name filters plus its `IdentifierType`,
/// `Scope`, and `Nullable` options. `table` is required, so it always carries
/// the application's text; `catalog`/`schema` null is unconstrained.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SpecialColumnFilters {
    pub catalog: Option<String>,
    pub schema: Option<String>,
    pub table: String,
    pub identifier_type: u16,
    pub scope: u16,
    pub nullable: u16,
}

struct SamplePrimaryKey {
    table: &'static str,
    column: &'static str,
}

const SAMPLE_PRIMARY_KEYS: &[SamplePrimaryKey] = &[
    SamplePrimaryKey {
        table: "customers",
        column: "customer_id",
    },
    SamplePrimaryKey {
        table: "orders",
        column: "order_id",
    },
];

/// The reference's eight-column result set for the sample catalog.
pub struct SpecialColumnsCatalog;

impl SpecialColumnsCatalog {
    pub fn schema() -> ResultSchema {
        ResultSchema::new(vec![
            ColumnSpec::new("SCOPE", SQL_SMALLINT, 5, 0, true),
            ColumnSpec::new("COLUMN_NAME", SQL_WVARCHAR, 128, 0, false),
            ColumnSpec::new("DATA_TYPE", SQL_SMALLINT, 5, 0, false),
            ColumnSpec::new("TYPE_NAME", SQL_WVARCHAR, 128, 0, false),
            ColumnSpec::new("COLUMN_SIZE", SQL_INTEGER, 10, 0, true),
            ColumnSpec::new("BUFFER_LENGTH", SQL_INTEGER, 10, 0, true),
            ColumnSpec::new("DECIMAL_DIGITS", SQL_SMALLINT, 5, 0, true),
            ColumnSpec::new("PSEUDO_COLUMN", SQL_SMALLINT, 5, 0, true),
        ])
    }

    /// Apply the filters to the sample catalog and return its columns and rows.
    pub fn select(filters: &SpecialColumnFilters) -> (ResultSchema, Vec<DataRow>) {
        (Self::schema(), Self::rows(filters))
    }

    pub fn rows(filters: &SpecialColumnFilters) -> Vec<DataRow> {
        // Only the current-row rowid of a primary key is available.
        if filters.identifier_type != SQL_BEST_ROWID || filters.scope != SQL_SCOPE_CURROW {
            return Vec::new();
        }
        // The sample has no catalog or schema, so only a null filter matches.
        if filters.catalog.is_some() || filters.schema.is_some() {
            return Vec::new();
        }
        SAMPLE_PRIMARY_KEYS
            .iter()
            .filter(|key| key.table == filters.table)
            .map(|key| special_column_row(key.column))
            .collect()
    }
}

fn special_column_row(column: &str) -> DataRow {
    DataRow::new(vec![
        DataCell::integer(i64::from(SQL_SCOPE_CURROW)),
        DataCell::text(column),
        DataCell::integer(i64::from(SQL_INTEGER)),
        DataCell::text("INTEGER"),
        DataCell::integer(10),
        DataCell::integer(4),
        DataCell::integer(0),
        DataCell::integer(SQL_PC_NOT_PSEUDO),
    ])
}

#[cfg(test)]
mod tests {
    use super::{
        SQL_BEST_ROWID, SQL_PC_NOT_PSEUDO, SQL_SCOPE_CURROW, SpecialColumnFilters,
        SpecialColumnsCatalog,
    };

    fn filters(table: &str) -> SpecialColumnFilters {
        SpecialColumnFilters {
            table: table.to_owned(),
            identifier_type: SQL_BEST_ROWID,
            scope: SQL_SCOPE_CURROW,
            ..Default::default()
        }
    }

    fn column_names(filters: &SpecialColumnFilters) -> Vec<String> {
        SpecialColumnsCatalog::rows(filters)
            .into_iter()
            .map(|row| match &row.cells[1] {
                crate::model::DataCell::Text(name) => name.clone(),
                other => panic!("unexpected COLUMN_NAME cell: {other:?}"),
            })
            .collect()
    }

    #[test]
    fn the_catalog_has_eight_reference_columns() {
        let schema = SpecialColumnsCatalog::schema();
        let names: Vec<&str> = schema.columns.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(
            names,
            [
                "SCOPE",
                "COLUMN_NAME",
                "DATA_TYPE",
                "TYPE_NAME",
                "COLUMN_SIZE",
                "BUFFER_LENGTH",
                "DECIMAL_DIGITS",
                "PSEUDO_COLUMN",
            ]
        );
    }

    #[test]
    fn table_is_a_literal_value_not_a_pattern() {
        assert_eq!(column_names(&filters("customers")), ["customer_id"]);
        assert_eq!(column_names(&filters("orders")), ["order_id"]);
        assert!(column_names(&filters("c%")).is_empty());
        assert!(column_names(&filters("order_")).is_empty());
        assert!(column_names(&filters("")).is_empty());
        assert!(column_names(&filters("no_such_table_xyz")).is_empty());
    }

    #[test]
    fn the_sample_has_no_catalog_or_schema() {
        let catalog = SpecialColumnFilters {
            catalog: Some(String::new()),
            ..filters("customers")
        };
        assert!(column_names(&catalog).is_empty());
        let schema = SpecialColumnFilters {
            schema: Some("dbo".to_owned()),
            ..filters("customers")
        };
        assert!(column_names(&schema).is_empty());
    }

    #[test]
    fn rowver_and_other_scopes_are_empty() {
        let rowver = SpecialColumnFilters {
            identifier_type: 2,
            ..filters("customers")
        };
        assert!(column_names(&rowver).is_empty());
        for scope in [1, 2] {
            let other = SpecialColumnFilters {
                scope,
                ..filters("customers")
            };
            assert!(column_names(&other).is_empty());
        }
    }

    #[test]
    fn rows_carry_the_primary_key_metadata() {
        let rows = SpecialColumnsCatalog::rows(&filters("customers"));
        assert_eq!(rows.len(), 1);
        let cells = &rows[0].cells;
        assert_eq!(cells[0], crate::model::DataCell::integer(0));
        assert_eq!(cells[1], crate::model::DataCell::text("customer_id"));
        assert_eq!(cells[2], crate::model::DataCell::integer(4));
        assert_eq!(cells[3], crate::model::DataCell::text("INTEGER"));
        assert_eq!(cells[4], crate::model::DataCell::integer(10));
        assert_eq!(cells[5], crate::model::DataCell::integer(4));
        assert_eq!(cells[6], crate::model::DataCell::integer(0));
        assert_eq!(cells[7], crate::model::DataCell::integer(SQL_PC_NOT_PSEUDO));
    }
}
