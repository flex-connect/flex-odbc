//! Query fixtures and expected-result validation.
//!
//! The CSVs under `test-harness/data` model two upstream collections
//! (`customers` and `orders`). A sidecar may fetch them from a REST API, join
//! them locally, and return a `RowSet`; the harness compares that result with
//! the expected rows derived from these files. The samples and sidecars must
//! not read the fixtures directly.
//!
//! Each expected file starts with a `# query:` line; the CSV section below it
//! is the expected result. The fixtures are not driven against implementations
//! yet: the harness currently validates the connection lifecycle. Execute/fetch
//! (#10) will use `query_cases()` and `compare_row_set`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use flex_odbc_proto::RowSet;

#[derive(Debug, Clone, PartialEq)]
pub struct Customer {
    pub customer_id: u64,
    pub name: String,
    pub country: String,
    /// ISO-8601 UTC timestamp (`YYYY-MM-DDTHH:MM:SSZ`).
    pub created_at: String,
    pub credit_limit: f64,
    pub active: bool,
    pub rating: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Order {
    pub order_id: u64,
    pub customer_id: u64,
    /// Revenue in cents, so sums are exact.
    pub revenue_cents: i64,
    /// ISO-8601 UTC timestamp (`YYYY-MM-DDTHH:MM:SSZ`).
    pub order_ts: String,
    pub discount_rate: f64,
    pub quantity: i64,
    pub paid: bool,
}

/// A query and its expected rows (cell values as text, in result order).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueryCase {
    pub name: &'static str,
    pub sql: String,
    pub expected: Vec<Vec<String>>,
}

pub fn data_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("data")
}

/// Read a comma-separated fixture.
///
/// Fields are split on commas and trimmed; quoting is not supported, so fixture
/// values must not contain commas. Blank lines and lines starting with `#`
/// (including `# query:`) are ignored.
fn read_csv(file: &str, expected_header: &[&str]) -> Result<Vec<Vec<String>>, String> {
    let path = data_dir().join(file);
    let text =
        std::fs::read_to_string(&path).map_err(|error| format!("{}: {error}", path.display()))?;

    let mut rows = Vec::new();
    let mut header_seen = false;

    for (index, line) in text.lines().enumerate() {
        let line_number = index + 1;
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }

        let fields: Vec<String> = line
            .split(',')
            .map(|field| field.trim().to_owned())
            .collect();

        if !header_seen {
            let names: Vec<&str> = fields.iter().map(String::as_str).collect();
            if names.as_slice() != expected_header {
                return Err(format!(
                    "{}:{}: unexpected header {names:?}; expected {expected_header:?}",
                    path.display(),
                    line_number
                ));
            }
            header_seen = true;
            continue;
        }

        if fields.len() != expected_header.len() {
            return Err(format!(
                "{}:{}: expected {} fields, got {}",
                path.display(),
                line_number,
                expected_header.len(),
                fields.len()
            ));
        }
        rows.push(fields);
    }

    if !header_seen {
        return Err(format!("{}: missing header", path.display()));
    }
    Ok(rows)
}

/// Read the reference query from the first `# query:` line of an expected file.
fn read_query(file: &str) -> Result<String, String> {
    let path = data_dir().join(file);
    let text =
        std::fs::read_to_string(&path).map_err(|error| format!("{}: {error}", path.display()))?;
    for line in text.lines() {
        let line = line.trim();
        if let Some(query) = line.strip_prefix("# query:") {
            let query = query.trim();
            if !query.is_empty() {
                return Ok(query.to_owned());
            }
        }
    }
    Err(format!("{}: missing a '# query:' line", path.display()))
}

fn parse_u64(value: &str, what: &str) -> Result<u64, String> {
    value
        .parse()
        .map_err(|error| format!("invalid {what} {value:?}: {error}"))
}

fn parse_i64(value: &str, what: &str) -> Result<i64, String> {
    value
        .parse()
        .map_err(|error| format!("invalid {what} {value:?}: {error}"))
}

fn parse_f64(value: &str, what: &str) -> Result<f64, String> {
    let value = value.trim();
    let parsed: f64 = value
        .parse()
        .map_err(|error| format!("invalid {what} {value:?}: {error}"))?;
    if !parsed.is_finite() {
        return Err(format!("invalid {what} {value:?}: not finite"));
    }
    Ok(parsed)
}

fn parse_bool_value(value: &str) -> Option<bool> {
    match value.trim().to_ascii_lowercase().as_str() {
        "true" | "1" => Some(true),
        "false" | "0" => Some(false),
        _ => None,
    }
}

fn parse_bool_field(value: &str, what: &str) -> Result<bool, String> {
    parse_bool_value(value)
        .ok_or_else(|| format!("invalid {what} {value:?}; expected true or false"))
}

fn parse_timestamp(value: &str, what: &str) -> Result<String, String> {
    let value = value.trim();
    let bytes = value.as_bytes();
    let digits = |range: std::ops::Range<usize>| {
        bytes
            .get(range)
            .is_some_and(|part| part.iter().all(u8::is_ascii_digit))
    };
    let number = |start: usize, end: usize| {
        bytes
            .get(start..end)
            .and_then(|part| std::str::from_utf8(part).ok())
            .and_then(|part| part.parse::<u32>().ok())
    };

    let valid_shape = bytes.len() == 20
        && bytes[4] == b'-'
        && bytes[7] == b'-'
        && bytes[10] == b'T'
        && bytes[13] == b':'
        && bytes[16] == b':'
        && bytes[19] == b'Z'
        && digits(0..4)
        && digits(5..7)
        && digits(8..10)
        && digits(11..13)
        && digits(14..16)
        && digits(17..19);
    let valid_ranges = number(5, 7).is_some_and(|month| (1..=12).contains(&month))
        && number(8, 10).is_some_and(|day| (1..=31).contains(&day))
        && number(11, 13).is_some_and(|hour| hour <= 23)
        && number(14, 16).is_some_and(|minute| minute <= 59)
        && number(17, 19).is_some_and(|second| second <= 59);

    if valid_shape && valid_ranges {
        Ok(value.to_owned())
    } else {
        Err(format!(
            "invalid {what} {value:?}; expected YYYY-MM-DDTHH:MM:SSZ"
        ))
    }
}

fn parse_money_cents(value: &str) -> Result<i64, String> {
    let value = value.trim();
    let (sign, value) = match value.strip_prefix('-') {
        Some(value) => (-1i64, value),
        None => (1i64, value),
    };
    let (whole, fraction) = value.split_once('.').unwrap_or((value, ""));
    if fraction.len() > 2 {
        return Err(format!("invalid money value {value:?}"));
    }

    let whole: i64 = if whole.is_empty() {
        0
    } else {
        whole
            .parse()
            .map_err(|error| format!("invalid money value {value:?}: {error}"))?
    };
    let fraction = format!("{fraction:0<2}");
    let fraction: i64 = fraction
        .parse()
        .map_err(|error| format!("invalid money value {value:?}: {error}"))?;

    whole
        .checked_mul(100)
        .and_then(|cents| cents.checked_add(fraction))
        .map(|cents| sign * cents)
        .ok_or_else(|| format!("money value {value:?} is out of range"))
}

fn format_money_cents(cents: i64) -> String {
    let sign = if cents < 0 { "-" } else { "" };
    let cents = cents.unsigned_abs();
    format!("{sign}{}.{:02}", cents / 100, cents % 100)
}

pub fn load_customers() -> Result<Vec<Customer>, String> {
    read_csv(
        "customers.csv",
        &[
            "customer_id",
            "name",
            "country",
            "created_at",
            "credit_limit",
            "active",
            "rating",
        ],
    )?
    .into_iter()
    .map(|fields| {
        Ok(Customer {
            customer_id: parse_u64(&fields[0], "customer_id")?,
            name: fields[1].clone(),
            country: fields[2].clone(),
            created_at: parse_timestamp(&fields[3], "created_at")?,
            credit_limit: parse_f64(&fields[4], "credit_limit")?,
            active: parse_bool_field(&fields[5], "active")?,
            rating: parse_f64(&fields[6], "rating")?,
        })
    })
    .collect()
}

pub fn load_orders() -> Result<Vec<Order>, String> {
    read_csv(
        "orders.csv",
        &[
            "order_id",
            "customer_id",
            "revenue",
            "order_ts",
            "discount_rate",
            "quantity",
            "paid",
        ],
    )?
    .into_iter()
    .map(|fields| {
        Ok(Order {
            order_id: parse_u64(&fields[0], "order_id")?,
            customer_id: parse_u64(&fields[1], "customer_id")?,
            revenue_cents: parse_money_cents(&fields[2])?,
            order_ts: parse_timestamp(&fields[3], "order_ts")?,
            discount_rate: parse_f64(&fields[4], "discount_rate")?,
            quantity: parse_i64(&fields[5], "quantity")?,
            paid: parse_bool_field(&fields[6], "paid")?,
        })
    })
    .collect()
}

/// Expected rows for the country/revenue query from `data/expected`.
pub fn load_expected_country_revenue() -> Result<Vec<Vec<String>>, String> {
    read_csv("expected/country-revenue.csv", &["country", "revenue"])
}

/// Expected rows for the typed customer query from `data/expected`.
pub fn load_expected_customers() -> Result<Vec<Vec<String>>, String> {
    read_csv(
        "expected/customers.csv",
        &[
            "customer_id",
            "name",
            "country",
            "created_at",
            "credit_limit",
            "active",
            "rating",
        ],
    )
}

/// Expected rows for the typed order query from `data/expected`.
pub fn load_expected_orders() -> Result<Vec<Vec<String>>, String> {
    read_csv(
        "expected/orders.csv",
        &[
            "order_id",
            "customer_id",
            "revenue",
            "order_ts",
            "discount_rate",
            "quantity",
            "paid",
        ],
    )
}

/// Compute the country/revenue result by joining the fixture CSVs.
pub fn country_revenue() -> Result<Vec<(String, i64)>, String> {
    let customers = load_customers()?;
    let orders = load_orders()?;
    let mut totals: BTreeMap<String, i64> = BTreeMap::new();

    for order in &orders {
        let Some(customer) = customers
            .iter()
            .find(|customer| customer.customer_id == order.customer_id)
        else {
            continue;
        };
        let total = totals.entry(customer.country.clone()).or_insert(0);
        *total = total
            .checked_add(order.revenue_cents)
            .ok_or_else(|| "revenue overflow".to_owned())?;
    }

    Ok(totals.into_iter().collect())
}

/// Computed country/revenue rows in text form, for comparison with a `RowSet`.
pub fn country_revenue_rows() -> Result<Vec<Vec<String>>, String> {
    Ok(country_revenue()?
        .into_iter()
        .map(|(country, cents)| vec![country, format_money_cents(cents)])
        .collect())
}

pub fn country_revenue_case() -> Result<QueryCase, String> {
    Ok(QueryCase {
        name: "country_revenue",
        sql: read_query("expected/country-revenue.csv")?,
        expected: load_expected_country_revenue()?,
    })
}

pub fn customer_types_case() -> Result<QueryCase, String> {
    Ok(QueryCase {
        name: "customer_types",
        sql: read_query("expected/customers.csv")?,
        expected: load_expected_customers()?,
    })
}

pub fn order_types_case() -> Result<QueryCase, String> {
    Ok(QueryCase {
        name: "order_types",
        sql: read_query("expected/orders.csv")?,
        expected: load_expected_orders()?,
    })
}

/// Every reference query case, for driving a sidecar once execute/fetch lands.
pub fn query_cases() -> Result<Vec<QueryCase>, String> {
    Ok(vec![
        country_revenue_case()?,
        customer_types_case()?,
        order_types_case()?,
    ])
}

/// Compare a sidecar `RowSet` with expected text rows.
pub fn compare_row_set(
    actual: &RowSet,
    expected: &[Vec<String>],
    ordered: bool,
) -> Result<(), String> {
    let actual_rows: Vec<Vec<String>> = actual
        .rows
        .iter()
        .map(|row| {
            row.cells
                .iter()
                .map(|cell| {
                    if cell.null {
                        return Err("a null cell has no expected-text representation".to_owned());
                    }
                    String::from_utf8(cell.value.clone())
                        .map_err(|error| format!("column is not UTF-8: {error}"))
                })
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

#[cfg(test)]
mod tests {
    use super::*;
    use flex_odbc_proto::{Cell, Row};

    fn row_set(rows: &[&[&str]]) -> RowSet {
        RowSet {
            rows: rows
                .iter()
                .map(|row| Row {
                    cells: row
                        .iter()
                        .map(|cell| Cell {
                            null: false,
                            indicator: cell.len() as i64,
                            value: cell.as_bytes().to_vec(),
                        })
                        .collect(),
                })
                .collect(),
            ..Default::default()
        }
    }

    #[test]
    fn fixtures_have_expected_shape() {
        assert_eq!(load_customers().expect("customers").len(), 6);
        assert_eq!(load_orders().expect("orders").len(), 7);
    }

    #[test]
    fn parses_typed_customer_and_order_columns() {
        let customers = load_customers().expect("customers");
        let alice = &customers[0];
        assert_eq!(alice.created_at, "2023-01-15T10:30:00Z");
        assert!((alice.credit_limit - 5000.0).abs() < 1e-9);
        assert!(alice.active);
        assert!((alice.rating - 4.5).abs() < 1e-9);
        assert!(!customers[2].active);

        let orders = load_orders().expect("orders");
        let first = &orders[0];
        assert_eq!(first.order_ts, "2024-01-02T13:00:00Z");
        assert!((first.discount_rate - 0.05).abs() < 1e-9);
        assert_eq!(first.quantity, 3);
        assert!(first.paid);
        assert!(!orders[2].paid);
    }

    #[test]
    fn query_cases_include_sql_from_expected_files() {
        for case in query_cases().expect("cases") {
            assert!(
                !case.sql.trim().is_empty(),
                "{} has no query line",
                case.name
            );
        }
    }

    #[test]
    fn timestamp_validation_checks_ranges() {
        assert!(parse_timestamp("2023-01-15T10:30:00Z", "ts").is_ok());
        assert!(parse_timestamp("2023-13-15T10:30:00Z", "ts").is_err());
        assert!(parse_timestamp("2023-01-32T10:30:00Z", "ts").is_err());
        assert!(parse_timestamp("2023-01-15T24:30:00Z", "ts").is_err());
        assert!(parse_timestamp("2023-01-15T10:60:00Z", "ts").is_err());
        assert!(parse_timestamp("2023-01-15T10:30:60Z", "ts").is_err());
    }

    #[test]
    fn expected_typed_rows_match_sources() {
        let customers = load_customers().expect("customers");
        let expected = load_expected_customers().expect("expected customers");
        let rows: Vec<Vec<String>> = customers
            .iter()
            .map(|customer| {
                vec![
                    customer.customer_id.to_string(),
                    customer.name.clone(),
                    customer.country.clone(),
                    customer.created_at.clone(),
                    customer.credit_limit.to_string(),
                    customer.active.to_string(),
                    customer.rating.to_string(),
                ]
            })
            .collect();
        compare_rows(&rows, &expected, true).expect("expected customers should match the source");

        let orders = load_orders().expect("orders");
        let expected = load_expected_orders().expect("expected orders");
        let rows: Vec<Vec<String>> = orders
            .iter()
            .map(|order| {
                vec![
                    order.order_id.to_string(),
                    order.customer_id.to_string(),
                    format_money_cents(order.revenue_cents),
                    order.order_ts.clone(),
                    order.discount_rate.to_string(),
                    order.quantity.to_string(),
                    order.paid.to_string(),
                ]
            })
            .collect();
        compare_rows(&rows, &expected, true).expect("expected orders should match the source");
    }

    #[test]
    fn query_cases_cover_all_tables() {
        let cases = query_cases().expect("cases");
        assert_eq!(cases.len(), 3);
        assert_eq!(cases[0].expected.len(), 4);
        assert_eq!(cases[1].name, "customer_types");
        assert_eq!(cases[1].expected.len(), 6);
        assert_eq!(cases[2].name, "order_types");
        assert_eq!(cases[2].expected.len(), 7);
    }

    #[test]
    fn boolean_cells_are_normalized_by_comparison() {
        let actual = vec![vec!["1".to_owned(), "false".to_owned()]];
        let expected = vec![vec!["true".to_owned(), "0".to_owned()]];
        compare_rows(&actual, &expected, true).expect("booleans should normalize");
    }

    #[test]
    fn computed_revenue_matches_expected_csv() {
        let computed = country_revenue_rows().expect("computed");
        let expected = load_expected_country_revenue().expect("expected");
        assert_eq!(computed, expected);
    }

    #[test]
    fn query_case_exposes_expected_rows() {
        let case = country_revenue_case().expect("case");
        assert_eq!(case.name, "country_revenue");
        assert!(case.sql.contains("group by c.country"));
        assert_eq!(case.expected.len(), 4);
    }

    #[test]
    fn compare_row_set_accepts_expected_rows() {
        let case = country_revenue_case().expect("case");
        let actual = row_set(&[
            &["CA", "50.25"],
            &["DE", "300.0"],
            &["FR", "100.00"],
            &["US", "400"],
        ]);
        compare_row_set(&actual, &case.expected, true).expect("rows should match");
    }

    #[test]
    fn compare_row_set_rejects_wrong_values() {
        let case = country_revenue_case().expect("case");
        let actual = row_set(&[
            &["CA", "50.25"],
            &["DE", "300.00"],
            &["FR", "100.00"],
            &["US", "1"],
        ]);
        let error = compare_row_set(&actual, &case.expected, true).expect_err("should differ");
        assert!(error.contains("400.00"), "unexpected error: {error}");
    }

    #[test]
    fn unordered_comparison_ignores_row_order() {
        let expected = country_revenue_case().expect("case").expected;
        let mut actual = expected.clone();
        actual.reverse();
        compare_rows(&actual, &expected, false).expect("unordered rows should match");
    }

    #[test]
    fn money_round_trip() {
        assert_eq!(parse_money_cents("120.5").expect("parse"), 12050);
        assert_eq!(parse_money_cents("-0.01").expect("parse"), -1);
        assert_eq!(format_money_cents(100), "1.00");
        assert_eq!(format_money_cents(-1), "-0.01");
    }
}
