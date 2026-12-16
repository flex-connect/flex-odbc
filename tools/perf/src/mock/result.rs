//! The perf sidecar's deterministic results, rows, and pages.
//!
//! Everything is a pure function of the query and a 1-based row index, so no
//! fixture data file is needed and the 1,000,000-row scan is generated one
//! page at a time.

use flex_odbc::odbc::convert::types::{
    SQL_BIT, SQL_DECIMAL, SQL_DOUBLE, SQL_FLOAT, SQL_INTEGER, SQL_TYPE_TIMESTAMP, SQL_VARBINARY,
    SQL_VARCHAR, SQL_WVARCHAR,
};
use flex_odbc_proto::value;
use flex_odbc_proto::{
    Cell, Column, DecimalValue, Page, Result as ResultMeta, Row, TimestampValue, Value,
};

/// The page size the host requests (`sdk/src/odbc/mod.rs`).
pub const PAGE_SIZE: usize = 500;

/// The fixed row window each scan page phase times, independent of the host's
/// page size, so `mock.scan.*.page` stays comparable across page-size changes.
pub const SCAN_PAGE_ROWS: usize = 100;

/// The row count the `--serve` process serves for `perf_scan`; the client scans
/// the `--scan-rows` prefix of it.
pub const SCAN_ROWS: usize = 1_000_000;

pub const QUERY_SMALL: &str = "select n from perf_small";
pub const QUERY_PAGES: &str = "select n from perf_pages";
pub const QUERY_ROW: &str = "select n from perf_row";
pub const QUERY_SCAN: &str = "select n from perf_scan";

/// The Java/H2 sample's `QueryCatalog.Kind.CUSTOMER_IDS` query.
pub const QUERY_CUSTOMERS_SMALL: &str = "select customer_id from customers order by customer_id";
/// The Java/H2 sample's `QueryCatalog.Kind.CUSTOMER_TYPES` query.
pub const QUERY_CUSTOMERS_ROW: &str = "select customer_id, name, country, created_at, \
credit_limit, active, rating from customers order by customer_id";

fn text(value: &str) -> Cell {
    Cell {
        null: false,
        value: Some(Value {
            kind: Some(value::Kind::Text(value.to_owned())),
        }),
    }
}

fn integer(value: i64) -> Cell {
    Cell {
        null: false,
        value: Some(Value {
            kind: Some(value::Kind::Integer(value)),
        }),
    }
}

fn decimal(unscaled: i64, scale: i32) -> Cell {
    Cell {
        null: false,
        value: Some(Value {
            kind: Some(value::Kind::DecimalValue(DecimalValue { unscaled, scale })),
        }),
    }
}

fn double(value: f64) -> Cell {
    Cell {
        null: false,
        value: Some(Value {
            kind: Some(value::Kind::DoubleValue(value)),
        }),
    }
}

fn bit(value: bool) -> Cell {
    Cell {
        null: false,
        value: Some(Value {
            kind: Some(value::Kind::Bit(value)),
        }),
    }
}

fn timestamp(
    year: i32,
    month: u32,
    day: u32,
    hour: u32,
    minute: u32,
    second: u32,
    nanosecond: u32,
) -> Cell {
    Cell {
        null: false,
        value: Some(Value {
            kind: Some(value::Kind::Timestamp(TimestampValue {
                year,
                month,
                day,
                hour,
                minute,
                second,
                nanosecond,
            })),
        }),
    }
}

fn binary(bytes: &[u8]) -> Cell {
    Cell {
        null: false,
        value: Some(Value {
            kind: Some(value::Kind::Binary(bytes.to_vec())),
        }),
    }
}

fn column(name: &str, type_code: i16, column_size: u64, decimal_digits: i32) -> Column {
    Column {
        name: name.to_owned(),
        type_code: i32::from(type_code),
        column_size,
        decimal_digits,
        nullable: false,
        nullability: None,
    }
}

/// The result metadata of a known query, or `None` for an unknown query.
pub fn result(query: &str) -> Option<ResultMeta> {
    let query = query.trim().to_lowercase();
    let columns = match query.as_str() {
        QUERY_SMALL | QUERY_PAGES => vec![column("n", SQL_INTEGER, 10, 0)],
        QUERY_CUSTOMERS_SMALL => vec![column("customer_id", SQL_INTEGER, 10, 0)],
        QUERY_CUSTOMERS_ROW => vec![
            column("customer_id", SQL_INTEGER, 10, 0),
            column("name", SQL_WVARCHAR, 64, 0),
            column("country", SQL_VARCHAR, 2, 0),
            column("created_at", SQL_TYPE_TIMESTAMP, 23, 3),
            column("credit_limit", SQL_DECIMAL, 10, 2),
            column("active", SQL_BIT, 1, 0),
            column("rating", SQL_FLOAT, 53, 0),
        ],
        QUERY_ROW | QUERY_SCAN => vec![
            column("varchar_col", SQL_VARCHAR, 32, 0),
            column("wvarchar_col", SQL_WVARCHAR, 32, 0),
            column("bit_col", SQL_BIT, 1, 0),
            column("decimal_col", SQL_DECIMAL, 10, 2),
            column("integer_col", SQL_INTEGER, 10, 0),
            column("double_col", SQL_DOUBLE, 15, 0),
            column("timestamp_col", SQL_TYPE_TIMESTAMP, 23, 3),
            column("binary_col", SQL_VARBINARY, 8, 0),
        ],
        _ => return None,
    };
    Some(ResultMeta { columns })
}

/// The total rows a known query serves.
pub fn row_count(query: &str, scan_rows: usize) -> Option<u64> {
    let query = query.trim().to_lowercase();
    match query.as_str() {
        QUERY_SMALL => Some(10),
        QUERY_PAGES => Some(750),
        QUERY_ROW => Some(1),
        QUERY_CUSTOMERS_SMALL | QUERY_CUSTOMERS_ROW => Some(6),
        QUERY_SCAN => Some(scan_rows as u64),
        _ => None,
    }
}

/// The six customers rows, in `customer_id` order.
fn customer_row(index: u64) -> Option<Vec<Cell>> {
    let (name, country, (year, month, day, hour, minute, second), unscaled, active, rating) =
        match index {
            1 => ("Alice", "US", (2023, 1, 15, 10, 30, 0), 500_000, true, 4.5),
            2 => ("Bob", "US", (2023, 2, 20, 8, 0, 0), 250_050, true, 3.8),
            3 => ("Carol", "CA", (2023, 3, 5, 12, 15, 30), 750_000, false, 4.9),
            4 => ("Dan", "DE", (2023, 4, 10, 16, 45, 0), 100_000, true, 2.5),
            5 => ("Eve", "FR", (2023, 5, 25, 9, 5, 10), 300_075, true, 4.2),
            6 => ("Frank", "US", (2023, 6, 30, 23, 59, 59), 0, false, 1.0),
            _ => return None,
        };
    Some(vec![
        integer(index as i64),
        text(name),
        text(country),
        timestamp(year, month, day, hour, minute, second, 0),
        decimal(unscaled, 2),
        bit(active),
        double(rating),
    ])
}

/// One 1-based row of a known query.
pub fn row(query: &str, index: u64) -> Option<Row> {
    let query = query.trim().to_lowercase();
    let cells = match query.as_str() {
        QUERY_SMALL | QUERY_PAGES => vec![integer(index as i64)],
        QUERY_CUSTOMERS_SMALL => vec![integer(index as i64)],
        QUERY_CUSTOMERS_ROW => customer_row(index)?,
        QUERY_ROW | QUERY_SCAN => {
            let i = index;
            vec![
                text(&format!("row-{i}")),
                text(&format!("row-{i}")),
                bit(i % 2 == 0),
                decimal((i % 1_000_000) as i64, 2),
                integer(i as i64),
                double(i as f64 / 8.0),
                timestamp(
                    2023,
                    1,
                    15,
                    ((i / 3600) % 24) as u32,
                    ((i / 60) % 60) as u32,
                    (i % 60) as u32,
                    0,
                ),
                binary(&[i as u8, (i >> 8) as u8, (i >> 16) as u8, (i >> 24) as u8]),
            ]
        }
        _ => return None,
    };
    Some(Row { cells, bookmark: 0 })
}

/// Page `page_index` (1-based) of a known query with `page_size` rows per page.
/// A page past the end is an empty page with `has_more: false`.
pub fn page(query: &str, page_index: u64, page_size: usize, scan_rows: usize) -> Option<Page> {
    let total = row_count(query, scan_rows)?;
    let page_size = page_size.max(1) as u64;
    let start = page_index
        .saturating_sub(1)
        .saturating_mul(page_size)
        .saturating_add(1);
    if page_index == 0 || start > total {
        return Some(Page {
            rows: Vec::new(),
            has_more: false,
            first_row: start,
            row_count: 0,
        });
    }
    let end = (start + page_size - 1).min(total);
    let mut rows = Vec::with_capacity((end - start + 1) as usize);
    for index in start..=end {
        rows.push(row(query, index).expect("a known query row"));
    }
    Some(Page {
        rows,
        has_more: end < total,
        first_row: start,
        row_count: end - start + 1,
    })
}

/// The five-column `SQLTables` catalog and its single-row page.
pub fn catalog() -> (ResultMeta, Page) {
    let column = |name: &str, type_code: i16, column_size: u64| Column {
        name: name.to_owned(),
        type_code: i32::from(type_code),
        column_size,
        decimal_digits: 0,
        nullable: true,
        nullability: None,
    };
    let result = ResultMeta {
        columns: vec![
            column("TABLE_CAT", SQL_WVARCHAR, 128),
            column("TABLE_SCHEM", SQL_WVARCHAR, 128),
            column("TABLE_NAME", SQL_WVARCHAR, 128),
            column("TABLE_TYPE", SQL_VARCHAR, 32),
            column("REMARKS", SQL_VARCHAR, 254),
        ],
    };
    let page = Page {
        rows: vec![Row {
            bookmark: 0,
            cells: vec![
                Cell {
                    null: true,
                    value: None,
                },
                Cell {
                    null: true,
                    value: None,
                },
                text("perf_table"),
                text("TABLE"),
                Cell {
                    null: true,
                    value: None,
                },
            ],
        }],
        has_more: false,
        first_row: 1,
        row_count: 1,
    };
    (result, page)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cell(row: &Row, index: usize) -> &Value {
        row.cells[index].value.as_ref().expect("a non-null cell")
    }

    fn kind(row: &Row, index: usize) -> &value::Kind {
        cell(row, index).kind.as_ref().expect("a non-null kind")
    }

    #[test]
    fn deterministic_rows() {
        fn assert_row(row: &Row, i: u64) {
            let expected = format!("row-{i}");
            for column in [0, 1] {
                match kind(row, column) {
                    value::Kind::Text(text) => assert_eq!(text, &expected, "column {column}"),
                    _ => panic!("column {column} of row {i} is not text"),
                }
            }
            match kind(row, 2) {
                value::Kind::Bit(bit) => assert_eq!(*bit, i % 2 == 0, "bit of row {i}"),
                _ => panic!("column 2 of row {i} is not bit"),
            }
            match kind(row, 3) {
                value::Kind::DecimalValue(decimal) => {
                    assert_eq!(
                        decimal.unscaled,
                        (i % 1_000_000) as i64,
                        "decimal of row {i}"
                    );
                    assert_eq!(decimal.scale, 2, "decimal scale of row {i}");
                }
                _ => panic!("column 3 of row {i} is not decimal"),
            }
            match kind(row, 4) {
                value::Kind::Integer(integer) => {
                    assert_eq!(*integer, i as i64, "integer of row {i}");
                }
                _ => panic!("column 4 of row {i} is not integer"),
            }
            match kind(row, 5) {
                value::Kind::DoubleValue(double) => {
                    assert_eq!(*double, i as f64 / 8.0, "double of row {i}");
                }
                _ => panic!("column 5 of row {i} is not double"),
            }
            match kind(row, 6) {
                value::Kind::Timestamp(timestamp) => {
                    assert_eq!(timestamp.year, 2023, "timestamp year of row {i}");
                    assert_eq!(timestamp.month, 1, "timestamp month of row {i}");
                    assert_eq!(timestamp.day, 15, "timestamp day of row {i}");
                    assert_eq!(
                        timestamp.hour,
                        ((i / 3600) % 24) as u32,
                        "timestamp hour of row {i}"
                    );
                    assert_eq!(
                        timestamp.minute,
                        ((i / 60) % 60) as u32,
                        "timestamp minute of row {i}"
                    );
                    assert_eq!(
                        timestamp.second,
                        (i % 60) as u32,
                        "timestamp second of row {i}"
                    );
                    assert_eq!(timestamp.nanosecond, 0, "timestamp nanosecond of row {i}");
                }
                _ => panic!("column 6 of row {i} is not a timestamp"),
            }
            match kind(row, 7) {
                value::Kind::Binary(bytes) => assert_eq!(
                    bytes,
                    &[i as u8, (i >> 8) as u8, (i >> 16) as u8, (i >> 24) as u8],
                    "binary of row {i}"
                ),
                _ => panic!("column 7 of row {i} is not binary"),
            }
        }

        for i in [1, 101, 250] {
            let row = row(QUERY_SCAN, i).expect("a deterministic row");
            assert_row(&row, i);
        }
    }

    #[test]
    fn pages_bound() {
        let first = page(QUERY_SCAN, 1, PAGE_SIZE, 1250).expect("page 1");
        assert_eq!(
            (first.first_row, first.row_count, first.has_more),
            (1, 500, true)
        );
        let second = page(QUERY_SCAN, 2, PAGE_SIZE, 1250).expect("page 2");
        assert_eq!(
            (second.first_row, second.row_count, second.has_more),
            (501, 500, true)
        );
        let third = page(QUERY_SCAN, 3, PAGE_SIZE, 1250).expect("page 3");
        assert_eq!(
            (third.first_row, third.row_count, third.has_more),
            (1001, 250, false)
        );
    }

    const CUSTOMERS_SMALL: &str = "select customer_id from customers order by customer_id";
    const CUSTOMERS_ROW: &str = "select customer_id, name, country, created_at, credit_limit, active, rating from customers order by customer_id";

    fn integer_of(cell: &Cell) -> i64 {
        match cell.value.as_ref().and_then(|value| value.kind.as_ref()) {
            Some(value::Kind::Integer(value)) => *value,
            other => panic!("expected an integer cell, got {other:?}"),
        }
    }

    #[test]
    fn server_customers_queries() {
        // SMALL: one integer column and six rows in customer_id order.
        let small = result(CUSTOMERS_SMALL).expect("SMALL result");
        assert_eq!(small.columns.len(), 1);
        let column = &small.columns[0];
        assert_eq!(
            (
                column.name.as_str(),
                column.type_code,
                column.column_size,
                column.decimal_digits,
                column.nullable,
            ),
            ("customer_id", i32::from(SQL_INTEGER), 10, 0, false)
        );
        assert_eq!(row_count(CUSTOMERS_SMALL, 0), Some(6));
        let small_page = page(CUSTOMERS_SMALL, 1, PAGE_SIZE, 0).expect("SMALL page");
        assert_eq!(
            (
                small_page.first_row,
                small_page.row_count,
                small_page.has_more,
            ),
            (1, 6, false)
        );
        assert_eq!(small_page.rows.len(), 6);
        assert_eq!(integer_of(&small_page.rows[0].cells[0]), 1);
        assert_eq!(integer_of(&small_page.rows[5].cells[0]), 6);

        // ROW: the seven columns of the Java/H2 CUSTOMER_TYPES result.
        let row_meta = result(CUSTOMERS_ROW).expect("ROW result");
        let expected: [(&str, i32, u64, i32, bool); 7] = [
            ("customer_id", 4, 10, 0, false),
            ("name", -9, 64, 0, false),
            ("country", 12, 2, 0, false),
            ("created_at", 93, 23, 3, false),
            ("credit_limit", 3, 10, 2, false),
            ("active", -7, 1, 0, false),
            ("rating", 6, 53, 0, false),
        ];
        assert_eq!(row_meta.columns.len(), expected.len());
        for (column, (name, type_code, size, digits, nullable)) in
            row_meta.columns.iter().zip(expected)
        {
            assert_eq!(
                (
                    column.name.as_str(),
                    column.type_code,
                    column.column_size,
                    column.decimal_digits,
                    column.nullable,
                ),
                (name, type_code, size, digits, nullable),
                "column {name}"
            );
        }
        assert_eq!(row_count(CUSTOMERS_ROW, 0), Some(6));
        let row_page = page(CUSTOMERS_ROW, 1, PAGE_SIZE, 0).expect("ROW page");
        assert_eq!(
            (row_page.first_row, row_page.row_count, row_page.has_more),
            (1, 6, false)
        );
        assert_eq!(row_page.rows.len(), 6);

        // Row 1 cells.
        let first = &row_page.rows[0];
        assert_eq!(integer_of(&first.cells[0]), 1);
        match kind(first, 1) {
            value::Kind::Text(text) => assert_eq!(text, "Alice"),
            other => panic!("name is not text: {other:?}"),
        }
        match kind(first, 2) {
            value::Kind::Text(text) => assert_eq!(text, "US"),
            other => panic!("country is not text: {other:?}"),
        }
        match kind(first, 3) {
            value::Kind::Timestamp(stamp) => {
                assert_eq!(
                    (
                        stamp.year,
                        stamp.month,
                        stamp.day,
                        stamp.hour,
                        stamp.minute,
                        stamp.second,
                        stamp.nanosecond,
                    ),
                    (2023, 1, 15, 10, 30, 0, 0)
                );
            }
            other => panic!("created_at is not a timestamp: {other:?}"),
        }
        match kind(first, 4) {
            value::Kind::DecimalValue(decimal) => {
                assert_eq!((decimal.unscaled, decimal.scale), (500_000, 2));
            }
            other => panic!("credit_limit is not a decimal: {other:?}"),
        }
        match kind(first, 5) {
            value::Kind::Bit(bit) => assert!(*bit),
            other => panic!("active is not a bit: {other:?}"),
        }
        match kind(first, 6) {
            value::Kind::DoubleValue(double) => assert_eq!(*double, 4.5),
            other => panic!("rating is not a double: {other:?}"),
        }

        // Row 6 cells.
        let last = &row_page.rows[5];
        assert_eq!(integer_of(&last.cells[0]), 6);
        match kind(last, 1) {
            value::Kind::Text(text) => assert_eq!(text, "Frank"),
            other => panic!("name is not text: {other:?}"),
        }
        match kind(last, 2) {
            value::Kind::Text(text) => assert_eq!(text, "US"),
            other => panic!("country is not text: {other:?}"),
        }
        match kind(last, 3) {
            value::Kind::Timestamp(stamp) => {
                assert_eq!(
                    (
                        stamp.year,
                        stamp.month,
                        stamp.day,
                        stamp.hour,
                        stamp.minute,
                        stamp.second,
                        stamp.nanosecond,
                    ),
                    (2023, 6, 30, 23, 59, 59, 0)
                );
            }
            other => panic!("created_at is not a timestamp: {other:?}"),
        }
        match kind(last, 4) {
            value::Kind::DecimalValue(decimal) => {
                assert_eq!((decimal.unscaled, decimal.scale), (0, 2));
            }
            other => panic!("credit_limit is not a decimal: {other:?}"),
        }
        match kind(last, 5) {
            value::Kind::Bit(bit) => assert!(!*bit),
            other => panic!("active is not a bit: {other:?}"),
        }
        match kind(last, 6) {
            value::Kind::DoubleValue(double) => assert_eq!(*double, 1.0),
            other => panic!("rating is not a double: {other:?}"),
        }

        // The existing perf queries still answer.
        for query in [QUERY_SMALL, QUERY_PAGES, QUERY_ROW, QUERY_SCAN] {
            assert!(result(query).is_some(), "result {query}");
            assert!(row_count(query, 250).is_some(), "row_count {query}");
            assert!(row(query, 1).is_some(), "row {query}");
        }
    }
}
