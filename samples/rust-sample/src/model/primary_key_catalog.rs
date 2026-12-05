//! The sample data source's primary-key catalog (`SQLPrimaryKeys`).
//!
//! The catalog has no catalog or schema, so `TABLE_CAT` and `TABLE_SCHEM` are
//! NULL. All three filters are literal value arguments, not search patterns:
//! `catalog`/`schema` null is unconstrained and any non-null value matches no
//! table (the sample has neither), while `table` is required and compared for
//! equality. Rows are ordered by table and key sequence.

use crate::model::{ColumnSpec, DataCell, DataRow, ResultSchema};

const SQL_SMALLINT: i32 = 5;
const SQL_WVARCHAR: i32 = -9;

/// The three `SQLPrimaryKeys` filters. `table` is required, so it always
/// carries the application's text; `catalog`/`schema` null is unconstrained.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PrimaryKeyFilters {
    pub catalog: Option<String>,
    pub schema: Option<String>,
    pub table: String,
}

struct SamplePrimaryKey {
    table: &'static str,
    column: &'static str,
    pk_name: &'static str,
}

const SAMPLE_PRIMARY_KEYS: &[SamplePrimaryKey] = &[
    SamplePrimaryKey {
        table: "customers",
        column: "customer_id",
        pk_name: "PK_customers",
    },
    SamplePrimaryKey {
        table: "orders",
        column: "order_id",
        pk_name: "PK_orders",
    },
];

/// The reference's six-column result set for the sample catalog.
pub struct PrimaryKeyCatalog;

impl PrimaryKeyCatalog {
    pub fn schema() -> ResultSchema {
        ResultSchema::new(vec![
            ColumnSpec::new("TABLE_CAT", SQL_WVARCHAR, 128, 0, true),
            ColumnSpec::new("TABLE_SCHEM", SQL_WVARCHAR, 128, 0, true),
            ColumnSpec::new("TABLE_NAME", SQL_WVARCHAR, 128, 0, false),
            ColumnSpec::new("COLUMN_NAME", SQL_WVARCHAR, 128, 0, false),
            ColumnSpec::new("KEY_SEQ", SQL_SMALLINT, 5, 0, false),
            ColumnSpec::new("PK_NAME", SQL_WVARCHAR, 128, 0, true),
        ])
    }

    /// Apply the filters to the sample catalog and return its keys and rows.
    pub fn select(filters: &PrimaryKeyFilters) -> (ResultSchema, Vec<DataRow>) {
        (Self::schema(), Self::rows(filters))
    }

    pub fn rows(filters: &PrimaryKeyFilters) -> Vec<DataRow> {
        // The sample has no catalog or schema, so only a null filter matches.
        if filters.catalog.is_some() || filters.schema.is_some() {
            return Vec::new();
        }
        SAMPLE_PRIMARY_KEYS
            .iter()
            .filter(|key| key.table == filters.table)
            .map(key_row)
            .collect()
    }
}

fn key_row(key: &SamplePrimaryKey) -> DataRow {
    DataRow::new(vec![
        DataCell::Null,
        DataCell::Null,
        DataCell::text(key.table),
        DataCell::text(key.column),
        DataCell::integer(1),
        DataCell::text(key.pk_name),
    ])
}

#[cfg(test)]
mod tests {
    use super::{PrimaryKeyCatalog, PrimaryKeyFilters};

    fn filters(table: &str) -> PrimaryKeyFilters {
        PrimaryKeyFilters {
            table: table.to_owned(),
            ..Default::default()
        }
    }

    fn columns(filters: &PrimaryKeyFilters) -> Vec<String> {
        PrimaryKeyCatalog::rows(filters)
            .into_iter()
            .map(|row| match &row.cells[3] {
                crate::model::DataCell::Text(name) => name.clone(),
                other => panic!("unexpected column name cell: {other:?}"),
            })
            .collect()
    }

    #[test]
    fn the_catalog_has_six_reference_columns() {
        let schema = PrimaryKeyCatalog::schema();
        let names: Vec<&str> = schema.columns.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(
            names,
            [
                "TABLE_CAT",
                "TABLE_SCHEM",
                "TABLE_NAME",
                "COLUMN_NAME",
                "KEY_SEQ",
                "PK_NAME",
            ]
        );
    }

    #[test]
    fn table_is_a_literal_value_not_a_pattern() {
        assert_eq!(columns(&filters("customers")), ["customer_id"]);
        assert_eq!(columns(&filters("orders")), ["order_id"]);
        assert!(columns(&filters("c%")).is_empty());
        assert!(columns(&filters("")).is_empty());
        assert!(columns(&filters("no_such_table_xyz")).is_empty());
    }

    #[test]
    fn the_sample_has_no_catalog_or_schema() {
        let catalog = PrimaryKeyFilters {
            catalog: Some(String::new()),
            ..filters("customers")
        };
        assert!(columns(&catalog).is_empty());
        let schema = PrimaryKeyFilters {
            schema: Some("dbo".to_owned()),
            ..filters("customers")
        };
        assert!(columns(&schema).is_empty());
    }

    #[test]
    fn rows_carry_the_key_metadata() {
        let rows = PrimaryKeyCatalog::rows(&filters("customers"));
        assert_eq!(rows.len(), 1);
        let cells = &rows[0].cells;
        assert_eq!(cells[0], crate::model::DataCell::Null);
        assert_eq!(cells[1], crate::model::DataCell::Null);
        assert_eq!(cells[2], crate::model::DataCell::text("customers"));
        assert_eq!(cells[3], crate::model::DataCell::text("customer_id"));
        assert_eq!(cells[4], crate::model::DataCell::integer(1));
        assert_eq!(cells[5], crate::model::DataCell::text("PK_customers"));
    }
}
