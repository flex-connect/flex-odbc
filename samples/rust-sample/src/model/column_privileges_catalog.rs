//! The sample data source's column-privilege catalog (`SQLColumnPrivileges`).
//!
//! The catalog has no catalog, so `TABLE_CAT` is NULL and the sample's two
//! tables live in the `dbo` schema. The catalog, schema, and table filters are
//! literal value arguments: a null filter is unconstrained, while a
//! zero-length or wildcard value matches itself. The column filter is a string
//! search pattern: a null filter is unconstrained, a zero-length pattern
//! matches only the empty name, and `%`/`_` are wildcards. Every column is
//! granted the four reference column privileges by and to `dbo`, grantable;
//! rows are ordered by `TABLE_CAT`, `TABLE_SCHEM`, `TABLE_NAME`, `COLUMN_NAME`,
//! and `PRIVILEGE`.

use crate::model::table_catalog::like;
use crate::model::{ColumnSpec, DataCell, DataRow, ResultSchema};

const SQL_WVARCHAR: i32 = -9;
const SQL_VARCHAR: i32 = 12;

/// The sample tables' column names, in table and ordinal order.
const SAMPLE_COLUMNS: [(&str, &str); 14] = [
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
];
const SAMPLE_SCHEMA: &str = "dbo";
const SAMPLE_GRANTEE: &str = "dbo";
const SAMPLE_IS_GRANTABLE: &str = "YES";
const SAMPLE_PRIVILEGES: [&str; 4] = ["INSERT", "REFERENCES", "SELECT", "UPDATE"];

/// The four `SQLColumnPrivileges` filters. `None` is the application's null
/// pointer (unconstrained); `Some` carries the text, including a valid
/// zero-length filter. The table name is required.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ColumnPrivilegeFilters {
    pub catalog: Option<String>,
    pub schema: Option<String>,
    pub table: String,
    pub column: Option<String>,
}

/// The reference's eight-column result set for the sample catalog.
pub struct ColumnPrivilegesCatalog;

impl ColumnPrivilegesCatalog {
    pub fn schema() -> ResultSchema {
        ResultSchema::new(vec![
            ColumnSpec::new("TABLE_CAT", SQL_WVARCHAR, 128, 0, true),
            ColumnSpec::new("TABLE_SCHEM", SQL_WVARCHAR, 128, 0, true),
            ColumnSpec::new("TABLE_NAME", SQL_WVARCHAR, 128, 0, false),
            ColumnSpec::new("COLUMN_NAME", SQL_WVARCHAR, 128, 0, false),
            ColumnSpec::new("GRANTOR", SQL_WVARCHAR, 128, 0, true),
            ColumnSpec::new("GRANTEE", SQL_WVARCHAR, 128, 0, false),
            ColumnSpec::new("PRIVILEGE", SQL_VARCHAR, 32, 0, false),
            ColumnSpec::new("IS_GRANTABLE", SQL_VARCHAR, 3, 0, true),
        ])
    }

    /// Apply the filters to the sample catalog and return its columns and rows.
    pub fn select(filters: &ColumnPrivilegeFilters) -> (ResultSchema, Vec<DataRow>) {
        (Self::schema(), Self::rows(filters))
    }

    pub fn rows(filters: &ColumnPrivilegeFilters) -> Vec<DataRow> {
        // The sample has no catalog, so only a null catalog matches.
        if filters.catalog.is_some() || !literal_matches(filters.schema.as_deref(), SAMPLE_SCHEMA) {
            return Vec::new();
        }
        // The reference orders the rows by TABLE_CAT, TABLE_SCHEM, TABLE_NAME,
        // COLUMN_NAME, PRIVILEGE. `TABLE_CAT` is NULL and `TABLE_SCHEM` is the
        // constant `dbo`; `SAMPLE_PRIVILEGES` is already in privilege order, so
        // sorting the selected columns by table and name gives the reference
        // order. Do not reorder `SAMPLE_COLUMNS`: it is the sample's ordinal
        // order.
        let mut selected: Vec<(&str, &str)> = SAMPLE_COLUMNS
            .iter()
            .copied()
            .filter(|sample| literal_matches(Some(filters.table.as_str()), sample.0))
            .filter(|sample| pattern_matches(filters.column.as_deref(), sample.1))
            .collect();
        selected.sort_by(|left, right| left.0.cmp(right.0).then_with(|| left.1.cmp(right.1)));
        selected
            .into_iter()
            .flat_map(|(table, column)| {
                SAMPLE_PRIVILEGES.iter().map(move |privilege| {
                    DataRow::new(vec![
                        DataCell::Null,
                        DataCell::text(SAMPLE_SCHEMA),
                        DataCell::text(table),
                        DataCell::text(column),
                        DataCell::text(SAMPLE_SCHEMA),
                        DataCell::text(SAMPLE_GRANTEE),
                        DataCell::text(*privilege),
                        DataCell::text(SAMPLE_IS_GRANTABLE),
                    ])
                })
            })
            .collect()
    }
}

/// Whether a name matches a literal value filter: a null filter is
/// unconstrained and `%`/`_` match themselves.
fn literal_matches(filter: Option<&str>, name: &str) -> bool {
    match filter {
        None => true,
        Some(value) => value == name,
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
    use super::{ColumnPrivilegeFilters, ColumnPrivilegesCatalog};

    fn filters() -> ColumnPrivilegeFilters {
        ColumnPrivilegeFilters {
            table: "customers".to_owned(),
            ..Default::default()
        }
    }

    fn names(filters: &ColumnPrivilegeFilters) -> Vec<String> {
        ColumnPrivilegesCatalog::rows(filters)
            .into_iter()
            .map(|row| match &row.cells[3] {
                crate::model::DataCell::Text(name) => name.clone(),
                other => panic!("unexpected COLUMN_NAME cell: {other:?}"),
            })
            .collect()
    }

    #[test]
    fn the_catalog_has_eight_reference_columns() {
        let schema = ColumnPrivilegesCatalog::schema();
        let names: Vec<&str> = schema.columns.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(
            names,
            [
                "TABLE_CAT",
                "TABLE_SCHEM",
                "TABLE_NAME",
                "COLUMN_NAME",
                "GRANTOR",
                "GRANTEE",
                "PRIVILEGE",
                "IS_GRANTABLE",
            ]
        );
    }

    #[test]
    fn catalog_schema_and_table_are_literal_values() {
        assert_eq!(names(&filters()).len(), 28);
        let catalog = ColumnPrivilegeFilters {
            catalog: Some(String::new()),
            ..filters()
        };
        assert!(names(&catalog).is_empty());
        let catalog = ColumnPrivilegeFilters {
            catalog: Some("flex_odbc_test".to_owned()),
            ..filters()
        };
        assert!(names(&catalog).is_empty());
        let catalog = ColumnPrivilegeFilters {
            catalog: Some("fl%".to_owned()),
            ..filters()
        };
        assert!(names(&catalog).is_empty());
        let schema = ColumnPrivilegeFilters {
            schema: Some("d%".to_owned()),
            ..filters()
        };
        assert!(names(&schema).is_empty());
        let schema = ColumnPrivilegeFilters {
            schema: Some("dbo".to_owned()),
            ..filters()
        };
        assert_eq!(names(&schema).len(), 28);
        let table = ColumnPrivilegeFilters {
            table: "custom%".to_owned(),
            ..filters()
        };
        assert!(names(&table).is_empty());
        let table = ColumnPrivilegeFilters {
            table: "orders".to_owned(),
            ..filters()
        };
        assert_eq!(names(&table).len(), 28);
    }

    #[test]
    fn column_is_a_search_pattern() {
        let name = ColumnPrivilegeFilters {
            column: Some("name".to_owned()),
            ..filters()
        };
        assert_eq!(names(&name), vec!["name".to_owned(); 4]);
        let customer_id = ColumnPrivilegeFilters {
            column: Some("cust%".to_owned()),
            ..filters()
        };
        assert_eq!(names(&customer_id), vec!["customer_id".to_owned(); 4]);
        let rating = ColumnPrivilegeFilters {
            column: Some("ratin_".to_owned()),
            ..filters()
        };
        assert_eq!(names(&rating), vec!["rating".to_owned(); 4]);
        let empty = ColumnPrivilegeFilters {
            column: Some(String::new()),
            ..filters()
        };
        assert!(names(&empty).is_empty());
        let no_match = ColumnPrivilegeFilters {
            column: Some("no_such_column_xyz".to_owned()),
            ..filters()
        };
        assert!(names(&no_match).is_empty());
    }

    #[test]
    fn rows_are_ordered_by_table_column_and_privilege() {
        let rows = ColumnPrivilegesCatalog::rows(&filters());
        assert_eq!(rows.len(), 28);
        assert_eq!(rows[0].cells[3], crate::model::DataCell::text("active"));
        assert_eq!(rows[0].cells[6], crate::model::DataCell::text("INSERT"));
        assert_eq!(rows[27].cells[3], crate::model::DataCell::text("rating"));
        assert_eq!(rows[27].cells[6], crate::model::DataCell::text("UPDATE"));
    }

    #[test]
    fn rows_carry_the_reference_shape() {
        let rows = ColumnPrivilegesCatalog::rows(&ColumnPrivilegeFilters {
            column: Some("name".to_owned()),
            ..filters()
        });
        assert_eq!(rows.len(), 4);
        let cells = &rows[0].cells;
        assert_eq!(cells[0], crate::model::DataCell::Null);
        assert_eq!(cells[1], crate::model::DataCell::text("dbo"));
        assert_eq!(cells[2], crate::model::DataCell::text("customers"));
        assert_eq!(cells[3], crate::model::DataCell::text("name"));
        assert_eq!(cells[4], crate::model::DataCell::text("dbo"));
        assert_eq!(cells[5], crate::model::DataCell::text("dbo"));
        assert_eq!(cells[6], crate::model::DataCell::text("INSERT"));
        assert_eq!(cells[7], crate::model::DataCell::text("YES"));
    }
}
