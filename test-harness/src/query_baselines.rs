//! Query baselines and expected-result validation.
//!
//! `tools/sqlserver-baseline` captures three query cases and writes
//! `test-data/expected/query-baselines.json` alongside the human-readable
//! `test-data/expected/*.csv` views. This module loads the JSON oracle; it does
//! not parse CSV. The samples read the **source** files
//! (`test-data/customers.csv`, `test-data/orders.csv`) from
//! `FLEX_ODBC_SAMPLE_DATA`, which is implementation data, not a test-layer
//! concern.
//!
//! The `--queries` tier drives execute -> fetch -> get-data end to end and
//! compares the accumulated rows with the captured ones.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use flex_odbc::odbc::convert::cell_text;
use flex_odbc_proto::Page;
use serde::Deserialize;

use crate::function_baselines::CapturedWith;

/// The query-baseline schema this module understands.
pub const QUERY_SCHEMA_VERSION: u32 = 1;

/// A captured query baseline document.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QueryBaselineDocument {
    pub schema_version: u32,
    #[serde(default)]
    pub captured_with: Option<CapturedWith>,
    pub cases: Vec<QueryCaseRecord>,
}

/// One query case as written by the capture tool.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QueryCaseRecord {
    pub name: String,
    pub sql: String,
    #[serde(default = "ordered_by_default")]
    pub ordered: bool,
    pub columns: Vec<String>,
    pub rows: Vec<Vec<String>>,
}

fn ordered_by_default() -> bool {
    true
}

/// A query and its expected rows (cell values as text, in result order).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueryCase {
    pub name: String,
    pub sql: String,
    pub ordered: bool,
    pub columns: Vec<String>,
    pub expected: Vec<Vec<String>>,
}

/// The shared fixture directory that also holds the samples' source CSVs.
pub fn data_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("test-data")
}

/// Path to the checked-in query baselines.
pub fn query_baselines_path() -> PathBuf {
    data_dir().join("expected").join("query-baselines.json")
}

/// Read and deserialize a query-baseline document.
pub fn load(path: &Path) -> Result<QueryBaselineDocument, String> {
    let text =
        std::fs::read_to_string(path).map_err(|error| format!("{}: {error}", path.display()))?;
    serde_json::from_str(&text).map_err(|error| format!("{}: {error}", path.display()))
}

/// Every golden query case.
pub fn query_cases() -> Result<Vec<QueryCase>, String> {
    let document = load(&query_baselines_path())?;
    validate(&document)?;
    Ok(document
        .cases
        .into_iter()
        .map(|case| QueryCase {
            name: case.name,
            sql: case.sql,
            ordered: case.ordered,
            columns: case.columns,
            expected: case.rows,
        })
        .collect())
}

fn validate(document: &QueryBaselineDocument) -> Result<(), String> {
    if document.schema_version != QUERY_SCHEMA_VERSION {
        return Err(format!(
            "{}: unsupported schemaVersion {}; expected {QUERY_SCHEMA_VERSION}",
            query_baselines_path().display(),
            document.schema_version
        ));
    }
    if document.cases.is_empty() {
        return Err(format!(
            "{}: no query cases",
            query_baselines_path().display()
        ));
    }

    let mut names = BTreeSet::new();
    for case in &document.cases {
        if case.name.trim().is_empty() {
            return Err("query baseline: a case has an empty name".to_owned());
        }
        if !names.insert(case.name.as_str()) {
            return Err(format!("query baseline: duplicate case '{}'", case.name));
        }
        if case.sql.trim().is_empty() {
            return Err(format!("query baseline '{}': empty sql", case.name));
        }
        if case.columns.is_empty() {
            return Err(format!("query baseline '{}': no columns", case.name));
        }
        for (index, row) in case.rows.iter().enumerate() {
            if row.len() != case.columns.len() {
                return Err(format!(
                    "query baseline '{}': row {index} has {} cells; expected {}",
                    case.name,
                    row.len(),
                    case.columns.len()
                ));
            }
        }
    }
    Ok(())
}

/// Compare the rows of a sidecar `Page` with expected text rows.
pub fn compare_page(actual: &Page, expected: &[Vec<String>], ordered: bool) -> Result<(), String> {
    let actual_rows: Vec<Vec<String>> = actual
        .rows
        .iter()
        .map(|row| {
            row.cells
                .iter()
                .map(|cell| cell_text(cell).map_err(|error| error.message))
                .collect::<Result<Vec<_>, _>>()
        })
        .collect::<Result<Vec<_>, _>>()?;
    compare_rows(&actual_rows, expected, ordered)
}

/// Compare text rows, normalising numeric cells and optionally ignoring order.
pub fn compare_rows(
    actual: &[Vec<String>],
    expected: &[Vec<String>],
    ordered: bool,
) -> Result<(), String> {
    if actual.len() != expected.len() {
        return Err(format!(
            "row count: expected {}, got {}",
            expected.len(),
            actual.len()
        ));
    }

    let mut actual: Vec<Vec<String>> = actual.to_vec();
    let mut expected: Vec<Vec<String>> = expected.to_vec();
    if !ordered {
        actual.sort();
        expected.sort();
    }

    for (row_index, (actual_row, expected_row)) in actual.iter().zip(expected.iter()).enumerate() {
        if actual_row.len() != expected_row.len() {
            return Err(format!(
                "row {row_index}: expected {} columns, got {}",
                expected_row.len(),
                actual_row.len()
            ));
        }
        for (column_index, (actual_cell, expected_cell)) in
            actual_row.iter().zip(expected_row.iter()).enumerate()
        {
            if !cells_equal(actual_cell, expected_cell) {
                return Err(format!(
                    "row {row_index}, column {column_index}: expected {expected_cell:?}, got {actual_cell:?}"
                ));
            }
        }
    }
    Ok(())
}

fn cells_equal(actual: &str, expected: &str) -> bool {
    let actual = actual.trim();
    let expected = expected.trim();
    if let (Ok(actual), Ok(expected)) = (actual.parse::<f64>(), expected.parse::<f64>()) {
        return (actual - expected).abs() <= 1e-9;
    }
    if let (Some(actual), Some(expected)) = (parse_bool_value(actual), parse_bool_value(expected)) {
        return actual == expected;
    }
    actual == expected
}

fn parse_bool_value(value: &str) -> Option<bool> {
    match value.trim().to_ascii_lowercase().as_str() {
        "true" | "1" => Some(true),
        "false" | "0" => Some(false),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use flex_odbc_proto::{Cell, Row, Value, value};

    fn typed_cell(text: &str) -> Cell {
        let kind = if let Ok(integer) = text.parse::<i64>() {
            value::Kind::Integer(integer)
        } else if let Ok(double) = text.parse::<f64>() {
            value::Kind::DoubleValue(double)
        } else {
            value::Kind::Text(text.to_owned())
        };
        Cell {
            null: false,
            value: Some(Value { kind: Some(kind) }),
        }
    }

    fn page(rows: &[&[&str]]) -> Page {
        Page {
            rows: rows
                .iter()
                .map(|row| Row {
                    cells: row.iter().map(|cell| typed_cell(cell)).collect(),
                    bookmark: 0,
                })
                .collect(),
            has_more: false,
            ..Default::default()
        }
    }

    fn document(cases: Vec<QueryCaseRecord>) -> QueryBaselineDocument {
        QueryBaselineDocument {
            schema_version: QUERY_SCHEMA_VERSION,
            captured_with: None,
            cases,
        }
    }

    fn case(name: &str, columns: &[&str], rows: &[&[&str]]) -> QueryCaseRecord {
        QueryCaseRecord {
            name: name.to_owned(),
            sql: format!("select * from {name}"),
            ordered: true,
            columns: columns.iter().map(|value| (*value).to_owned()).collect(),
            rows: rows
                .iter()
                .map(|row| row.iter().map(|value| (*value).to_owned()).collect())
                .collect(),
        }
    }

    #[test]
    fn checked_in_baselines_load_with_the_expected_cases() {
        let cases = query_cases().expect("query baselines load");
        assert_eq!(cases.len(), 3);

        let by_name = |name: &str| {
            cases
                .iter()
                .find(|case| case.name == name)
                .unwrap_or_else(|| panic!("missing case '{name}'"))
        };

        let country = by_name("country_revenue");
        assert_eq!(country.columns.len(), 2);
        assert_eq!(country.expected.len(), 4);
        assert!(country.sql.contains("group by c.country"));

        let customers = by_name("customer_types");
        assert_eq!(customers.columns.len(), 7);
        assert_eq!(customers.expected.len(), 6);

        let orders = by_name("order_types");
        assert_eq!(orders.columns.len(), 7);
        assert_eq!(orders.expected.len(), 7);

        for case in &cases {
            assert!(!case.sql.trim().is_empty(), "{} has no sql", case.name);
            assert!(case.ordered, "{} should preserve capture order", case.name);
        }
    }

    #[test]
    fn every_checked_in_row_matches_its_column_count() {
        for case in query_cases().expect("query baselines load") {
            for (index, row) in case.expected.iter().enumerate() {
                assert_eq!(row.len(), case.columns.len(), "{} row {index}", case.name);
            }
        }
    }

    #[test]
    fn schema_version_is_checked() {
        let mut document = document(vec![case("one", &["a"], &[&["1"]])]);
        document.schema_version = QUERY_SCHEMA_VERSION + 1;
        let error = validate(&document).expect_err("wrong version should fail");
        assert!(error.contains("schemaVersion"), "{error}");
    }

    #[test]
    fn duplicate_case_names_are_rejected() {
        let document = document(vec![
            case("one", &["a"], &[&["1"]]),
            case("one", &["a"], &[&["2"]]),
        ]);
        let error = validate(&document).expect_err("duplicate names should fail");
        assert!(error.contains("duplicate"), "{error}");
    }

    #[test]
    fn ragged_rows_are_rejected() {
        let document = document(vec![case("one", &["a", "b"], &[&["1"]])]);
        let error = validate(&document).expect_err("ragged row should fail");
        assert!(error.contains("row 0"), "{error}");
    }

    #[test]
    fn source_fixtures_exist_for_the_samples() {
        for name in ["customers.csv", "orders.csv"] {
            let path = data_dir().join(name);
            assert!(
                path.is_file(),
                "{} is missing; the samples load it from FLEX_ODBC_SAMPLE_DATA",
                path.display()
            );
        }
    }

    #[test]
    fn boolean_cells_are_normalized_by_comparison() {
        let actual = vec![vec!["1".to_owned(), "false".to_owned()]];
        let expected = vec![vec!["true".to_owned(), "0".to_owned()]];
        compare_rows(&actual, &expected, true).expect("booleans should normalize");
    }

    #[test]
    fn compare_page_accepts_expected_rows() {
        let case = query_cases()
            .expect("cases")
            .into_iter()
            .find(|case| case.name == "country_revenue")
            .expect("country_revenue");
        let actual = page(&[
            &["CA", "50.25"],
            &["DE", "300.0"],
            &["FR", "100.00"],
            &["US", "400"],
        ]);
        compare_page(&actual, &case.expected, true).expect("rows should match");
    }

    #[test]
    fn compare_page_rejects_wrong_values() {
        let case = query_cases()
            .expect("cases")
            .into_iter()
            .find(|case| case.name == "country_revenue")
            .expect("country_revenue");
        let actual = page(&[
            &["CA", "50.25"],
            &["DE", "300.00"],
            &["FR", "100.00"],
            &["US", "1"],
        ]);
        let error = compare_page(&actual, &case.expected, true).expect_err("should differ");
        assert!(error.contains("400.00"), "unexpected error: {error}");
    }

    #[test]
    fn unordered_comparison_ignores_row_order() {
        let expected = query_cases()
            .expect("cases")
            .into_iter()
            .find(|case| case.name == "country_revenue")
            .expect("country_revenue")
            .expected;
        let mut actual = expected.clone();
        actual.reverse();
        compare_rows(&actual, &expected, false).expect("unordered rows should match");
    }
}
