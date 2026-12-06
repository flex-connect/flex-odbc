//! The sample data source's table-privilege catalog (`SQLTablePrivileges`).
//!
//! The catalog has no catalog, so `TABLE_CAT` is NULL and the sample's two
//! tables live in the `dbo` schema. `catalog` is a literal value argument: a
//! null filter is unconstrained and any non-null value matches no table (the
//! sample has no catalog). `schema` and `table` are string search patterns: a
//! null filter is unconstrained, a zero-length pattern matches only the empty
//! name, and `%`/`_` are wildcards. Every table is granted the five reference
//! privileges by and to `dbo`, grantable; rows are ordered by `TABLE_CAT`,
//! `TABLE_SCHEM`, `TABLE_NAME`, `PRIVILEGE`, and `GRANTEE`.

use crate::model::table_catalog::like;
use crate::model::{ColumnSpec, DataCell, DataRow, ResultSchema};

const SQL_WVARCHAR: i32 = -9;
const SQL_VARCHAR: i32 = 12;

const SAMPLE_TABLES: [&str; 2] = ["customers", "orders"];
const SAMPLE_SCHEMA: &str = "dbo";
const SAMPLE_GRANTEE: &str = "dbo";
const SAMPLE_IS_GRANTABLE: &str = "YES";
const SAMPLE_PRIVILEGES: [&str; 5] = ["DELETE", "INSERT", "REFERENCES", "SELECT", "UPDATE"];

/// The three `SQLTablePrivileges` filters. `None` is the application's null
/// pointer (unconstrained); `Some` carries the text, including a valid
/// zero-length filter.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TablePrivilegeFilters {
    pub catalog: Option<String>,
    pub schema: Option<String>,
    pub table: Option<String>,
}

/// The reference's seven-column result set for the sample catalog.
pub struct TablePrivilegesCatalog;

impl TablePrivilegesCatalog {
    pub fn schema() -> ResultSchema {
        ResultSchema::new(vec![
            ColumnSpec::new("TABLE_CAT", SQL_WVARCHAR, 128, 0, true),
            ColumnSpec::new("TABLE_SCHEM", SQL_WVARCHAR, 128, 0, true),
            ColumnSpec::new("TABLE_NAME", SQL_WVARCHAR, 128, 0, false),
            ColumnSpec::new("GRANTOR", SQL_WVARCHAR, 128, 0, true),
            ColumnSpec::new("GRANTEE", SQL_WVARCHAR, 128, 0, false),
            ColumnSpec::new("PRIVILEGE", SQL_VARCHAR, 32, 0, false),
            ColumnSpec::new("IS_GRANTABLE", SQL_VARCHAR, 3, 0, true),
        ])
    }

    /// Apply the filters to the sample catalog and return its columns and rows.
    pub fn select(filters: &TablePrivilegeFilters) -> (ResultSchema, Vec<DataRow>) {
        (Self::schema(), Self::rows(filters))
    }

    pub fn rows(filters: &TablePrivilegeFilters) -> Vec<DataRow> {
        // The sample has no catalog, so only a null catalog matches.
        if filters.catalog.is_some() || !pattern_matches(filters.schema.as_deref(), SAMPLE_SCHEMA) {
            return Vec::new();
        }
        SAMPLE_TABLES
            .iter()
            .filter(|table| pattern_matches(filters.table.as_deref(), table))
            .flat_map(|table| {
                SAMPLE_PRIVILEGES.iter().map(move |privilege| {
                    DataRow::new(vec![
                        DataCell::Null,
                        DataCell::text(SAMPLE_SCHEMA),
                        DataCell::text(*table),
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

/// Whether a name matches the pattern filter: a null filter is unconstrained.
fn pattern_matches(pattern: Option<&str>, name: &str) -> bool {
    match pattern {
        None => true,
        Some(pattern) => like(pattern, name),
    }
}

#[cfg(test)]
mod tests {
    use super::{TablePrivilegeFilters, TablePrivilegesCatalog};

    fn filters() -> TablePrivilegeFilters {
        TablePrivilegeFilters::default()
    }

    fn names(filters: &TablePrivilegeFilters) -> Vec<String> {
        TablePrivilegesCatalog::rows(filters)
            .into_iter()
            .map(|row| match &row.cells[2] {
                crate::model::DataCell::Text(name) => name.clone(),
                other => panic!("unexpected TABLE_NAME cell: {other:?}"),
            })
            .collect()
    }

    #[test]
    fn the_catalog_has_seven_reference_columns() {
        let schema = TablePrivilegesCatalog::schema();
        let names: Vec<&str> = schema.columns.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(
            names,
            [
                "TABLE_CAT",
                "TABLE_SCHEM",
                "TABLE_NAME",
                "GRANTOR",
                "GRANTEE",
                "PRIVILEGE",
                "IS_GRANTABLE",
            ]
        );
    }

    #[test]
    fn the_catalog_is_a_literal_value_not_a_pattern() {
        assert_eq!(names(&filters()).len(), 10);
        let catalog = TablePrivilegeFilters {
            catalog: Some(String::new()),
            ..filters()
        };
        assert!(names(&catalog).is_empty());
        let catalog = TablePrivilegeFilters {
            catalog: Some("flex_odbc_test".to_owned()),
            ..filters()
        };
        assert!(names(&catalog).is_empty());
        let catalog = TablePrivilegeFilters {
            catalog: Some("fl%".to_owned()),
            ..filters()
        };
        assert!(names(&catalog).is_empty());
    }

    #[test]
    fn schema_and_table_are_search_patterns() {
        let schema = TablePrivilegeFilters {
            schema: Some("dbo".to_owned()),
            ..filters()
        };
        assert_eq!(names(&schema).len(), 10);
        let schema = TablePrivilegeFilters {
            schema: Some("d%".to_owned()),
            ..filters()
        };
        assert_eq!(names(&schema).len(), 10);
        let table = TablePrivilegeFilters {
            table: Some("custom%".to_owned()),
            ..filters()
        };
        assert_eq!(names(&table), vec!["customers".to_owned(); 5]);
        let table = TablePrivilegeFilters {
            table: Some("customer_".to_owned()),
            ..filters()
        };
        assert_eq!(names(&table), vec!["customers".to_owned(); 5]);
        let empty = TablePrivilegeFilters {
            table: Some(String::new()),
            ..filters()
        };
        assert!(names(&empty).is_empty());
        let no_match = TablePrivilegeFilters {
            table: Some("no_such_table_xyz".to_owned()),
            ..filters()
        };
        assert!(names(&no_match).is_empty());
    }

    #[test]
    fn rows_carry_the_reference_shape() {
        let rows = TablePrivilegesCatalog::rows(&TablePrivilegeFilters {
            table: Some("customers".to_owned()),
            ..filters()
        });
        assert_eq!(rows.len(), 5);
        let cells = &rows[0].cells;
        assert_eq!(cells[0], crate::model::DataCell::Null);
        assert_eq!(cells[1], crate::model::DataCell::text("dbo"));
        assert_eq!(cells[2], crate::model::DataCell::text("customers"));
        assert_eq!(cells[3], crate::model::DataCell::text("dbo"));
        assert_eq!(cells[4], crate::model::DataCell::text("dbo"));
        assert_eq!(cells[5], crate::model::DataCell::text("DELETE"));
        assert_eq!(cells[6], crate::model::DataCell::text("YES"));
    }
}
