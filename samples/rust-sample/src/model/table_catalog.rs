//! The sample data source's table catalog (`SQLTables`).
//!
//! The catalog has no catalog or schema, so `TABLE_CAT`, `TABLE_SCHEM`, and
//! `REMARKS` are NULL; `customers` and `orders` are the only tables and both are
//! `TABLE`. The filter semantics follow the ODBC pattern-value and value-list
//! rules: a null filter is unconstrained, a zero-length pattern matches only the
//! empty string, `%` matches zero or more characters, `_` matches one, and the
//! comma-separated table type list may single-quote its items.

use crate::model::{ColumnSpec, DataCell, DataRow, ResultSchema};

const SQL_WVARCHAR: i32 = -9;
const SQL_VARCHAR: i32 = 12;
const TABLE_TYPE: &str = "TABLE";

const SAMPLE_TABLES: [&str; 2] = ["customers", "orders"];

/// The four `SQLTables` filters. `None` is the application's null pointer;
/// `Some` carries the text, including a valid zero-length filter.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TableFilters {
    pub catalog: Option<String>,
    pub schema: Option<String>,
    pub table: Option<String>,
    pub table_type: Option<String>,
}

/// The reference's five-column result set for the sample catalog.
pub struct TableCatalog;

impl TableCatalog {
    pub fn schema() -> ResultSchema {
        ResultSchema::new(vec![
            ColumnSpec::new("TABLE_CAT", SQL_WVARCHAR, 128, 0, true),
            ColumnSpec::new("TABLE_SCHEM", SQL_WVARCHAR, 128, 0, true),
            ColumnSpec::new("TABLE_NAME", SQL_WVARCHAR, 128, 0, true),
            ColumnSpec::new("TABLE_TYPE", SQL_VARCHAR, 32, 0, true),
            ColumnSpec::new("REMARKS", SQL_VARCHAR, 254, 0, true),
        ])
    }

    /// Apply the filters to the sample catalog and return its columns and rows.
    pub fn select(filters: &TableFilters) -> (ResultSchema, Vec<DataRow>) {
        (Self::schema(), Self::rows(filters))
    }

    pub fn rows(filters: &TableFilters) -> Vec<DataRow> {
        // The sample has no catalog or schema, so only a null filter matches.
        if filters.catalog.is_some() || filters.schema.is_some() {
            return Vec::new();
        }
        SAMPLE_TABLES
            .iter()
            .filter(|name| table_matches(filters.table.as_deref(), name))
            .filter(|_| table_type_matches(filters.table_type.as_deref(), TABLE_TYPE))
            .map(|name| {
                DataRow::new(vec![
                    DataCell::Null,
                    DataCell::Null,
                    DataCell::text(*name),
                    DataCell::text(TABLE_TYPE),
                    DataCell::Null,
                ])
            })
            .collect()
    }
}

/// Whether a table name matches the pattern filter.
fn table_matches(pattern: Option<&str>, name: &str) -> bool {
    match pattern {
        None => true,
        Some(pattern) => like(pattern, name),
    }
}

/// SQL LIKE matching: `%` is zero or more characters and `_` is exactly one.
pub(crate) fn like(pattern: &str, text: &str) -> bool {
    let pattern: Vec<char> = pattern.chars().collect();
    let text: Vec<char> = text.chars().collect();
    let mut matches = vec![vec![false; text.len() + 1]; pattern.len() + 1];
    matches[0][0] = true;
    for index in 1..=pattern.len() {
        if pattern[index - 1] == '%' {
            matches[index][0] = matches[index - 1][0];
        }
    }
    for index in 1..=pattern.len() {
        for position in 1..=text.len() {
            matches[index][position] = match pattern[index - 1] {
                '%' => matches[index - 1][position] || matches[index][position - 1],
                '_' => matches[index - 1][position - 1],
                literal => matches[index - 1][position - 1] && literal == text[position - 1],
            };
        }
    }
    matches[pattern.len()][text.len()]
}

/// Whether a table type is selected by the value-list filter. A null filter is
/// unconstrained and an empty list applies no restriction.
fn table_type_matches(list: Option<&str>, table_type: &str) -> bool {
    match list {
        None => true,
        Some("") => true,
        Some(list) => list
            .split(',')
            .map(|item| item.trim().trim_matches('\''))
            .any(|item| item.eq_ignore_ascii_case(table_type)),
    }
}

#[cfg(test)]
mod tests {
    use super::{TableCatalog, TableFilters, like, table_type_matches};

    fn names(filters: &TableFilters) -> Vec<String> {
        TableCatalog::rows(filters)
            .into_iter()
            .map(|row| match &row.cells[2] {
                crate::model::DataCell::Text(name) => name.clone(),
                other => panic!("unexpected table name cell: {other:?}"),
            })
            .collect()
    }

    fn table(pattern: Option<&str>) -> TableFilters {
        TableFilters {
            table: pattern.map(str::to_owned),
            ..Default::default()
        }
    }

    #[test]
    fn patterns_use_sql_like_wildcards() {
        assert!(like("%", "anything"));
        assert!(like("c%", "customers"));
        assert!(like("c%", "c"));
        assert!(like("_ustomers", "customers"));
        assert!(!like("_ustomers", "customersx"));
        assert!(like("customers", "customers"));
        assert!(!like("customers", "orders"));
        assert!(!like("", "customers"));
        assert!(like("", ""));
    }

    #[test]
    fn the_catalog_has_five_reference_columns() {
        let schema = TableCatalog::schema();
        let names: Vec<&str> = schema.columns.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(
            names,
            [
                "TABLE_CAT",
                "TABLE_SCHEM",
                "TABLE_NAME",
                "TABLE_TYPE",
                "REMARKS"
            ]
        );
        assert!(schema.columns.iter().all(|column| column.nullable));
    }

    #[test]
    fn a_null_filter_returns_the_whole_catalog() {
        assert_eq!(
            names(&TableFilters::default()),
            ["customers", "orders"],
            "ordered by name; catalog and schema are NULL"
        );
    }

    #[test]
    fn exact_and_wildcard_table_filters_select_rows() {
        assert_eq!(names(&table(Some("customers"))), ["customers"]);
        assert_eq!(names(&table(Some("c%"))), ["customers"]);
        assert_eq!(names(&table(Some("_ustomers"))), ["customers"]);
        assert!(names(&table(Some("no_such_table_xyz"))).is_empty());
    }

    #[test]
    fn a_zero_length_filter_matches_only_the_empty_string() {
        assert!(names(&table(Some(""))).is_empty());
        let catalog = TableFilters {
            catalog: Some(String::new()),
            ..Default::default()
        };
        assert!(names(&catalog).is_empty());
        let schema = TableFilters {
            schema: Some(String::new()),
            ..Default::default()
        };
        assert!(names(&schema).is_empty());
        // A pattern still cannot match a NULL catalog or schema.
        let catalog_pattern = TableFilters {
            catalog: Some("%".to_owned()),
            ..Default::default()
        };
        assert!(names(&catalog_pattern).is_empty());
    }

    #[test]
    fn table_type_is_a_value_list() {
        assert!(table_type_matches(None, "TABLE"));
        assert!(table_type_matches(Some(""), "TABLE"));
        assert!(table_type_matches(Some("TABLE"), "TABLE"));
        assert!(table_type_matches(Some("'TABLE'"), "TABLE"));
        assert!(table_type_matches(Some("VIEW, TABLE"), "TABLE"));
        assert!(!table_type_matches(Some("VIEW"), "TABLE"));
    }

    #[test]
    fn the_table_type_filter_applies_to_the_catalog() {
        let matching = TableFilters {
            table_type: Some("TABLE".to_owned()),
            ..Default::default()
        };
        assert_eq!(names(&matching), ["customers", "orders"]);

        let empty = TableFilters {
            table_type: Some(String::new()),
            ..Default::default()
        };
        assert_eq!(names(&empty), ["customers", "orders"]);

        let view = TableFilters {
            table_type: Some("VIEW".to_owned()),
            ..Default::default()
        };
        assert!(names(&view).is_empty());
    }

    #[test]
    fn rows_carry_null_catalog_schema_and_remarks() {
        let rows = TableCatalog::rows(&TableFilters::default());
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].cells[0], crate::model::DataCell::Null);
        assert_eq!(rows[0].cells[1], crate::model::DataCell::Null);
        assert_eq!(rows[0].cells[2], crate::model::DataCell::text("customers"));
        assert_eq!(rows[0].cells[3], crate::model::DataCell::text("TABLE"));
        assert_eq!(rows[0].cells[4], crate::model::DataCell::Null);
    }
}
