//! The perf sidecar's deterministic results, rows, and pages.
//!
//! Everything is a pure function of the query and a 1-based row index, so no
//! fixture data file is needed and the 1,000,000-row scan is generated one
//! page at a time.

use flex_odbc::odbc::convert::types::{
    SQL_BIT, SQL_DECIMAL, SQL_DOUBLE, SQL_INTEGER, SQL_TYPE_TIMESTAMP, SQL_VARBINARY, SQL_VARCHAR,
    SQL_WVARCHAR,
};
use flex_odbc_proto::value;
use flex_odbc_proto::{
    Cell, Column, DecimalValue, Page, Result as ResultMeta, Row, TimestampValue, Value,
};

/// The page size the host requests (`sdk/src/odbc/mod.rs`).
pub const PAGE_SIZE: usize = 100;

/// The row count the `--serve` process serves for `perf_scan`; the client scans
/// the `--scan-rows` prefix of it.
pub const SCAN_ROWS: usize = 1_000_000;

pub const QUERY_SMALL: &str = "select n from perf_small";
pub const QUERY_PAGES: &str = "select n from perf_pages";
pub const QUERY_ROW: &str = "select n from perf_row";
pub const QUERY_SCAN: &str = "select n from perf_scan";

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
    }
}

/// The result metadata of a known query, or `None` for an unknown query.
pub fn result(query: &str) -> Option<ResultMeta> {
    let query = query.trim().to_lowercase();
    let columns = match query.as_str() {
        QUERY_SMALL | QUERY_PAGES => vec![column("n", SQL_INTEGER, 10, 0)],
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
        QUERY_PAGES => Some(250),
        QUERY_ROW => Some(1),
        QUERY_SCAN => Some(scan_rows as u64),
        _ => None,
    }
}

/// One 1-based row of a known query.
pub fn row(query: &str, index: u64) -> Option<Row> {
    let query = query.trim().to_lowercase();
    let cells = match query.as_str() {
        QUERY_SMALL | QUERY_PAGES => vec![integer(index as i64)],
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
        let first = page(QUERY_SCAN, 1, PAGE_SIZE, 250).expect("page 1");
        assert_eq!(
            (first.first_row, first.row_count, first.has_more),
            (1, 100, true)
        );
        let second = page(QUERY_SCAN, 2, PAGE_SIZE, 250).expect("page 2");
        assert_eq!(
            (second.first_row, second.row_count, second.has_more),
            (101, 100, true)
        );
        let third = page(QUERY_SCAN, 3, PAGE_SIZE, 250).expect("page 3");
        assert_eq!(
            (third.first_row, third.row_count, third.has_more),
            (201, 50, false)
        );
    }
}
