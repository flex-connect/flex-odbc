//! The sample data source's foreign-key catalog (`SQLForeignKeys`).
//!
//! The catalog has no catalog or schema, so the four catalog/schema columns are
//! NULL. All six filters are literal value arguments, not search patterns. A
//! null table selects one of the reference's modes; the host rejects both table
//! names being null before the request. The sample has one relationship:
//! `orders.customer_id` refers to `customers.customer_id`.

use crate::model::{ColumnSpec, DataCell, DataRow, ResultSchema};

const SQL_SMALLINT: i32 = 5;
const SQL_WVARCHAR: i32 = -9;

/// The six `SQLForeignKeys` filters. Each null `Option` is the application's
/// null pointer; `Some` carries its text, including a zero-length string.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ForeignKeyFilters {
    pub pk_catalog: Option<String>,
    pub pk_schema: Option<String>,
    pub pk_table: Option<String>,
    pub fk_catalog: Option<String>,
    pub fk_schema: Option<String>,
    pub fk_table: Option<String>,
}

/// The sample's one foreign-key relationship.
struct SampleForeignKey {
    pk_table: &'static str,
    pk_column: &'static str,
    fk_table: &'static str,
    fk_column: &'static str,
    fk_name: &'static str,
    pk_name: &'static str,
}

const SAMPLE_FOREIGN_KEY: SampleForeignKey = SampleForeignKey {
    pk_table: "customers",
    pk_column: "customer_id",
    fk_table: "orders",
    fk_column: "customer_id",
    fk_name: "FK_orders_customers",
    pk_name: "PK_customers",
};

/// The reference's fourteen-column result set for the sample catalog.
pub struct ForeignKeyCatalog;

impl ForeignKeyCatalog {
    pub fn schema() -> ResultSchema {
        ResultSchema::new(vec![
            ColumnSpec::new("PKTABLE_CAT", SQL_WVARCHAR, 128, 0, true),
            ColumnSpec::new("PKTABLE_SCHEM", SQL_WVARCHAR, 128, 0, true),
            ColumnSpec::new("PKTABLE_NAME", SQL_WVARCHAR, 128, 0, false),
            ColumnSpec::new("PKCOLUMN_NAME", SQL_WVARCHAR, 128, 0, false),
            ColumnSpec::new("FKTABLE_CAT", SQL_WVARCHAR, 128, 0, true),
            ColumnSpec::new("FKTABLE_SCHEM", SQL_WVARCHAR, 128, 0, true),
            ColumnSpec::new("FKTABLE_NAME", SQL_WVARCHAR, 128, 0, false),
            ColumnSpec::new("FKCOLUMN_NAME", SQL_WVARCHAR, 128, 0, false),
            ColumnSpec::new("KEY_SEQ", SQL_SMALLINT, 5, 0, false),
            ColumnSpec::new("UPDATE_RULE", SQL_SMALLINT, 5, 0, true),
            ColumnSpec::new("DELETE_RULE", SQL_SMALLINT, 5, 0, true),
            ColumnSpec::new("FK_NAME", SQL_WVARCHAR, 128, 0, true),
            ColumnSpec::new("PK_NAME", SQL_WVARCHAR, 128, 0, true),
            ColumnSpec::new("DEFERRABILITY", SQL_SMALLINT, 5, 0, true),
        ])
    }

    /// Apply the filters to the sample catalog and return its schema and rows.
    pub fn select(filters: &ForeignKeyFilters) -> (ResultSchema, Vec<DataRow>) {
        (Self::schema(), Self::rows(filters))
    }

    pub fn rows(filters: &ForeignKeyFilters) -> Vec<DataRow> {
        // The sample has no catalog or schema, so only a null filter matches.
        if filters.pk_catalog.is_some()
            || filters.pk_schema.is_some()
            || filters.fk_catalog.is_some()
            || filters.fk_schema.is_some()
        {
            return Vec::new();
        }
        if Self::matches(filters) {
            vec![key_row(&SAMPLE_FOREIGN_KEY)]
        } else {
            Vec::new()
        }
    }

    fn matches(filters: &ForeignKeyFilters) -> bool {
        match (filters.pk_table.as_deref(), filters.fk_table.as_deref()) {
            (Some(pk), Some(fk)) => {
                pk == SAMPLE_FOREIGN_KEY.pk_table && fk == SAMPLE_FOREIGN_KEY.fk_table
            }
            (Some(pk), None) => pk == SAMPLE_FOREIGN_KEY.pk_table,
            (None, Some(fk)) => fk == SAMPLE_FOREIGN_KEY.fk_table,
            (None, None) => false,
        }
    }
}

fn key_row(key: &SampleForeignKey) -> DataRow {
    DataRow::new(vec![
        DataCell::Null,
        DataCell::Null,
        DataCell::text(key.pk_table),
        DataCell::text(key.pk_column),
        DataCell::Null,
        DataCell::Null,
        DataCell::text(key.fk_table),
        DataCell::text(key.fk_column),
        DataCell::integer(1),
        DataCell::integer(1),
        DataCell::integer(1),
        DataCell::text(key.fk_name),
        DataCell::text(key.pk_name),
        DataCell::integer(7),
    ])
}

#[cfg(test)]
mod tests {
    use super::{ForeignKeyCatalog, ForeignKeyFilters};

    fn pk(table: &str) -> ForeignKeyFilters {
        ForeignKeyFilters {
            pk_table: Some(table.to_owned()),
            ..Default::default()
        }
    }

    fn fk(table: &str) -> ForeignKeyFilters {
        ForeignKeyFilters {
            fk_table: Some(table.to_owned()),
            ..Default::default()
        }
    }

    #[test]
    fn the_catalog_has_fourteen_reference_columns() {
        let schema = ForeignKeyCatalog::schema();
        let names: Vec<&str> = schema.columns.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(
            names,
            [
                "PKTABLE_CAT",
                "PKTABLE_SCHEM",
                "PKTABLE_NAME",
                "PKCOLUMN_NAME",
                "FKTABLE_CAT",
                "FKTABLE_SCHEM",
                "FKTABLE_NAME",
                "FKCOLUMN_NAME",
                "KEY_SEQ",
                "UPDATE_RULE",
                "DELETE_RULE",
                "FK_NAME",
                "PK_NAME",
                "DEFERRABILITY",
            ]
        );
    }

    #[test]
    fn the_three_modes_select_the_sample_pair() {
        assert_eq!(ForeignKeyCatalog::rows(&pk("customers")).len(), 1);
        assert_eq!(ForeignKeyCatalog::rows(&fk("orders")).len(), 1);
        let both = ForeignKeyFilters {
            pk_table: Some("customers".to_owned()),
            fk_table: Some("orders".to_owned()),
            ..Default::default()
        };
        assert_eq!(ForeignKeyCatalog::rows(&both).len(), 1);
    }

    #[test]
    fn table_names_are_literal_value_not_patterns() {
        assert!(ForeignKeyCatalog::rows(&pk("c%")).is_empty());
        assert!(ForeignKeyCatalog::rows(&fk("no_such_table_xyz")).is_empty());
        assert!(ForeignKeyCatalog::rows(&fk("")).is_empty());
        let mismatched = ForeignKeyFilters {
            pk_table: Some("orders".to_owned()),
            fk_table: Some("customers".to_owned()),
            ..Default::default()
        };
        assert!(ForeignKeyCatalog::rows(&mismatched).is_empty());
    }

    #[test]
    fn the_sample_has_no_catalog_or_schema() {
        for filters in [
            ForeignKeyFilters {
                pk_catalog: Some(String::new()),
                ..pk("customers")
            },
            ForeignKeyFilters {
                fk_schema: Some("dbo".to_owned()),
                ..fk("orders")
            },
        ] {
            assert!(ForeignKeyCatalog::rows(&filters).is_empty());
        }
    }

    #[test]
    fn rows_carry_the_reference_fields() {
        let rows = ForeignKeyCatalog::rows(&pk("customers"));
        assert_eq!(rows.len(), 1);
        let cells = &rows[0].cells;
        assert_eq!(cells[0], crate::model::DataCell::Null);
        assert_eq!(cells[1], crate::model::DataCell::Null);
        assert_eq!(cells[2], crate::model::DataCell::text("customers"));
        assert_eq!(cells[3], crate::model::DataCell::text("customer_id"));
        assert_eq!(cells[4], crate::model::DataCell::Null);
        assert_eq!(cells[5], crate::model::DataCell::Null);
        assert_eq!(cells[6], crate::model::DataCell::text("orders"));
        assert_eq!(cells[7], crate::model::DataCell::text("customer_id"));
        assert_eq!(cells[8], crate::model::DataCell::integer(1));
        assert_eq!(cells[9], crate::model::DataCell::integer(1));
        assert_eq!(cells[10], crate::model::DataCell::integer(1));
        assert_eq!(
            cells[11],
            crate::model::DataCell::text("FK_orders_customers")
        );
        assert_eq!(cells[12], crate::model::DataCell::text("PK_customers"));
        assert_eq!(cells[13], crate::model::DataCell::integer(7));
    }
}
