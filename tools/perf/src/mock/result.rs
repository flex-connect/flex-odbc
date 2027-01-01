//! The perf sidecar's deterministic results, rows, and pages.
//!
//! Everything is a pure function of the query and a 1-based row index, so no
//! fixture data file is needed and the 1,000,000-row scan is generated one
//! page at a time.

use flex_odbc::odbc::convert::types::{
    SQL_BIGINT, SQL_BIT, SQL_DECIMAL, SQL_DOUBLE, SQL_FLOAT, SQL_INTEGER, SQL_LONGVARCHAR,
    SQL_TYPE_DATE, SQL_TYPE_TIME, SQL_TYPE_TIMESTAMP, SQL_VARBINARY, SQL_VARCHAR, SQL_WVARCHAR,
};
use flex_odbc_proto::value;
use flex_odbc_proto::{
    Cell, Column, DateValue, DecimalValue, Page, Result as ResultMeta, Row, TimeValue,
    TimestampValue, Value,
};
use prost::Message as _;

/// The page size the host requests (`sdk/src/odbc/mod.rs`).
pub const PAGE_SIZE: usize = 500;

/// The fixed row window each scan page phase times, independent of the host's
/// page size, so `mock.scan.*.page` stays comparable across page-size changes.
pub const SCAN_PAGE_ROWS: usize = 100;

/// The row count the `--serve` process serves for `perf_scan`; the client scans
/// the `--scan-rows` prefix of it.
pub const SCAN_ROWS: usize = 1_000_000;

pub const QUERY_SMALL: &str = "select n from perf_small";
/// The parameterized small query; the mock ignores the bound parameter.
pub const QUERY_SMALL_PARAM: &str = "select n from perf_small where n = ?";
pub const QUERY_PAGES: &str = "select n from perf_pages";
pub const QUERY_ROW: &str = "select n from perf_row";
pub const QUERY_SCAN: &str = "select n from perf_scan";
/// The PRF009 200-column row query.
pub const QUERY_COLUMNS200: &str = "select * from perf_columns200";
/// The internal cursor key for the bulk `SQLTables` catalog; not a client
/// query (`result()` rejects it).
pub const QUERY_BULK_CATALOG: &str = "select * from perf_bulk_catalog";

/// The PRF009 LOB query: one `LONGVARCHAR` column of [`LOB_ROW_BYTES`] bytes per
/// row, so a row-count-only page would exceed the 64 MiB transport bound.
pub const QUERY_LOB: &str = "select lob from perf_lob";

/// The bytes in one PRF009 LOB value.
pub const LOB_ROW_BYTES: usize = 200_000;

/// The rows the PRF009 LOB query serves: the 600 the spec requires, so a
/// byte-bounded run streams several pages.
pub const LOB_ROWS: usize = 600;

/// The PRF015 mixed-type fact query: one 500-row page of sixteen columns, each
/// read with a non-default conversion target.
pub const QUERY_CONVERT: &str = "select n * 1000003 + 7 as order_id, n * 7919 + 101 as invoice_id, n * 17 + 3 as quantity, mod(n - 1, 8) as warehouse_code, cast(n * 0.37 + 12.5 as decimal(12,2)) as unit_price, cast(n * 25000.19 + 0.99 as decimal(12,2)) as revenue, cast(null as integer) as promo_id, cast(date '2024-01-01' + (n - 1) * interval '1' day + (n + 510) * interval '1' minute as timestamp) as order_ts, date '2024-01-01' + n * interval '1' day as ship_date, time '06:00:00' + n * interval '1' second as delivery_time, status, country, category, notes, cast(n as varbinary(8)) as payload, cast(n * 0.13 as decimal(12,2)) as tax from perf_convert";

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
            kind: Some(value::Kind::DecimalValue(DecimalValue {
                unscaled,
                scale,
                unscaled_be: Vec::new(),
            })),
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

fn date(year: i32, month: u32, day: u32) -> Cell {
    Cell {
        null: false,
        value: Some(Value {
            kind: Some(value::Kind::Date(DateValue { year, month, day })),
        }),
    }
}

fn time(hour: u32, minute: u32, second: u32, nanosecond: u32) -> Cell {
    Cell {
        null: false,
        value: Some(Value {
            kind: Some(value::Kind::Time(TimeValue {
                hour,
                minute,
                second,
                nanosecond,
            })),
        }),
    }
}

fn null() -> Cell {
    Cell {
        null: true,
        value: None,
    }
}

fn column(name: &str, type_code: i16, column_size: u64, decimal_digits: i32) -> Column {
    column_nullable(name, type_code, column_size, decimal_digits, false)
}

fn column_nullable(
    name: &str,
    type_code: i16,
    column_size: u64,
    decimal_digits: i32,
    nullable: bool,
) -> Column {
    Column {
        name: name.to_owned(),
        type_code: i32::from(type_code),
        column_size,
        decimal_digits,
        nullable,
        nullability: None,
        detail: None,
    }
}

/// The eight all-family column shapes in family order: name, SQL type,
/// `column_size`, `decimal_digits`.
fn family_shape(family: usize) -> (&'static str, i16, u64, i32) {
    match family % 8 {
        0 => ("varchar_col", SQL_VARCHAR, 32, 0),
        1 => ("wvarchar_col", SQL_WVARCHAR, 32, 0),
        2 => ("bit_col", SQL_BIT, 1, 0),
        3 => ("decimal_col", SQL_DECIMAL, 10, 2),
        4 => ("integer_col", SQL_INTEGER, 10, 0),
        5 => ("double_col", SQL_DOUBLE, 15, 0),
        6 => ("timestamp_col", SQL_TYPE_TIMESTAMP, 23, 3),
        _ => ("binary_col", SQL_VARBINARY, 8, 0),
    }
}

/// The result metadata of a known query, or `None` for an unknown query.
pub fn result(query: &str) -> Option<ResultMeta> {
    let query = query.trim().to_lowercase();
    let columns = match query.as_str() {
        QUERY_SMALL | QUERY_SMALL_PARAM | QUERY_PAGES => vec![column("n", SQL_INTEGER, 10, 0)],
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
        QUERY_LOB => vec![column("lob", SQL_LONGVARCHAR, LOB_ROW_BYTES as u64, 0)],
        QUERY_ROW | QUERY_SCAN => (0..8)
            .map(|family| {
                let (name, type_code, column_size, decimal_digits) = family_shape(family);
                column(name, type_code, column_size, decimal_digits)
            })
            .collect(),
        QUERY_COLUMNS200 => (1..=200)
            .map(|j| {
                let (_, type_code, column_size, decimal_digits) = family_shape((j - 1) % 8);
                column(
                    &format!("col_{j:03}"),
                    type_code,
                    column_size,
                    decimal_digits,
                )
            })
            .collect(),
        QUERY_CONVERT => vec![
            column("order_id", SQL_BIGINT, 19, 0),
            column("invoice_id", SQL_BIGINT, 19, 0),
            column("quantity", SQL_INTEGER, 10, 0),
            column("warehouse_code", SQL_INTEGER, 10, 0),
            column("unit_price", SQL_DECIMAL, 12, 2),
            column("revenue", SQL_DECIMAL, 12, 2),
            column_nullable("promo_id", SQL_INTEGER, 10, 0, true),
            column("order_ts", SQL_TYPE_TIMESTAMP, 19, 0),
            column("ship_date", SQL_TYPE_DATE, 10, 0),
            column("delivery_time", SQL_TYPE_TIME, 8, 0),
            column("status", SQL_VARCHAR, 8, 0),
            column("country", SQL_VARCHAR, 2, 0),
            column("category", SQL_WVARCHAR, 16, 0),
            column("notes", SQL_VARCHAR, 64, 0),
            column("payload", SQL_VARBINARY, 8, 0),
            column("tax", SQL_DECIMAL, 12, 2),
        ],
        _ => return None,
    };
    Some(ResultMeta { columns })
}

/// The total rows a known query serves.
pub fn row_count(query: &str, scan_rows: usize) -> Option<u64> {
    let query = query.trim().to_lowercase();
    match query.as_str() {
        QUERY_SMALL | QUERY_SMALL_PARAM => Some(10),
        QUERY_PAGES => Some(750),
        QUERY_ROW => Some(1),
        QUERY_COLUMNS200 => Some(1),
        QUERY_BULK_CATALOG => Some(1_000),
        QUERY_CUSTOMERS_SMALL | QUERY_CUSTOMERS_ROW => Some(6),
        QUERY_SCAN => Some(scan_rows as u64),
        QUERY_CONVERT => Some(PAGE_SIZE as u64),
        QUERY_LOB => Some(LOB_ROWS as u64),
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

/// The calendar date `days` after `year-month-day`.
fn add_days(year: i32, month: u32, day: u32, days: u32) -> (i32, u32, u32) {
    fn days_in_month(year: i32, month: u32) -> u32 {
        match month {
            1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
            4 | 6 | 9 | 11 => 30,
            2 if year % 4 == 0 && (year % 100 != 0 || year % 400 == 0) => 29,
            _ => 28,
        }
    }
    let mut year = year;
    let mut month = month;
    let mut day = day + days;
    loop {
        let month_days = days_in_month(year, month);
        if day <= month_days {
            break;
        }
        day -= month_days;
        month += 1;
        if month > 12 {
            month = 1;
            year += 1;
        }
    }
    (year, month, day)
}

/// One 1-based row of the PRF015 mixed-type fact query.
fn convert_row(index: u64) -> Option<Vec<Cell>> {
    if index == 0 || index > PAGE_SIZE as u64 {
        return None;
    }
    let n = index;
    let (order_year, order_month, order_day) = add_days(2024, 1, 1, (n - 1) as u32);
    let order_minute = 30 + n as u32;
    let (ship_year, ship_month, ship_day) = add_days(2024, 1, 1, n as u32);
    let delivery_second = n as u32;
    let statuses = ["10", "20", "30", "40"];
    let countries = ["US", "CA", "DE", "FR"];
    let categories = ["hardware", "software", "services"];
    let offset = (n - 1) as usize;
    Some(vec![
        integer(1_000_003 * n as i64 + 7),
        integer(7_919 * n as i64 + 101),
        integer(17 * n as i64 + 3),
        integer((n - 1) as i64 % 8),
        decimal(37 * n as i64 + 1_250, 2),
        decimal(2_500_019 * n as i64 + 99, 2),
        null(),
        timestamp(
            order_year,
            order_month,
            order_day,
            8 + order_minute / 60,
            order_minute % 60,
            0,
            0,
        ),
        date(ship_year, ship_month, ship_day),
        time(
            6 + delivery_second / 3_600,
            (delivery_second / 60) % 60,
            delivery_second % 60,
            0,
        ),
        text(statuses[offset % statuses.len()]),
        text(countries[offset % countries.len()]),
        text(categories[offset % categories.len()]),
        text(&format!("note {n}")),
        binary(&n.to_be_bytes()),
        decimal(13 * n as i64, 2),
    ])
}

/// The deterministic ASCII text of one PRF009 LOB value: exactly
/// [`LOB_ROW_BYTES`] bytes, prefixed with the row number.
fn lob_text(index: u64) -> String {
    const CHUNK: &str = "flex-odbc-perf-lob-0123456789-";
    let mut text = format!("row-{index}:");
    while text.len() < LOB_ROW_BYTES {
        let take = (LOB_ROW_BYTES - text.len()).min(CHUNK.len());
        let chunk = CHUNK.get(..take).unwrap_or(CHUNK);
        text.push_str(chunk);
    }
    text
}

/// The eight deterministic all-family cells of one 1-based row.
fn all_family_cells(i: u64) -> Vec<Cell> {
    vec![
        text(&format!("row-{i}")),
        text(&format!("row-{i}")),
        bit(i.is_multiple_of(2)),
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

/// One 1-based row of a known query.
pub fn row(query: &str, index: u64) -> Option<Row> {
    let query = query.trim().to_lowercase();
    let cells = match query.as_str() {
        QUERY_SMALL | QUERY_SMALL_PARAM | QUERY_PAGES => vec![integer(index as i64)],
        QUERY_CUSTOMERS_SMALL => vec![integer(index as i64)],
        QUERY_CUSTOMERS_ROW => customer_row(index)?,
        QUERY_CONVERT => convert_row(index)?,
        QUERY_LOB => {
            if index == 0 || index > LOB_ROWS as u64 {
                return None;
            }
            vec![text(&lob_text(index))]
        }
        QUERY_ROW | QUERY_SCAN => all_family_cells(index),
        QUERY_COLUMNS200 => {
            if index != 1 {
                return None;
            }
            let families = all_family_cells(1);
            (0..200).map(|j| families[j % 8].clone()).collect()
        }
        QUERY_BULK_CATALOG => {
            if index == 0 || index > 1_000 {
                return None;
            }
            vec![
                null(),
                null(),
                text(&format!("perf_table_{index:04}")),
                text("TABLE"),
                null(),
            ]
        }
        _ => return None,
    };
    Some(Row { cells, bookmark: 0 })
}

/// Page `page_index` (1-based) of a known query with `page_size` rows per page,
/// without a byte bound. A page past the end is an empty page with
/// `has_more: false`.
pub fn page(query: &str, page_index: u64, page_size: usize, scan_rows: usize) -> Option<Page> {
    let page_size = page_size.max(1) as u64;
    let start = page_index
        .saturating_sub(1)
        .saturating_mul(page_size)
        .saturating_add(1);
    if page_index == 0 {
        return Some(Page {
            rows: Vec::new(),
            has_more: false,
            first_row: start,
            row_count: 0,
        });
    }
    Some(page_at(query, start, page_size as usize, 0, scan_rows)?.0)
}

/// The number of bytes a varint needs.
fn varint_len(value: u64) -> usize {
    let mut value = value;
    let mut len = 1;
    while value >= 0x80 {
        value >>= 7;
        len += 1;
    }
    len
}

/// The encoded length of a `Page` carrying `row_lens`, without building it.
///
/// Repeated message fields cost a one-byte tag, the length varint, and the
/// row; proto3 omits zero-valued scalars.
fn page_len(row_lens: &[usize], has_more: bool, first_row: u64, row_count: u64) -> usize {
    let mut len = 0;
    for &row in row_lens {
        len += 1 + varint_len(row as u64) + row;
    }
    if has_more {
        len += 2;
    }
    if first_row != 0 {
        len += 1 + varint_len(first_row);
    }
    if row_count != 0 {
        len += 1 + varint_len(row_count);
    }
    len
}

/// One page of a known query starting at the 1-based `start_row`, stopping at
/// `page_size` rows or the encoded `Page` length, whichever comes first.
///
/// At least one row is taken when the source has one, so a row larger than
/// `max_bytes` becomes a one-row page. `max_bytes = 0` disables the byte stop.
/// Returns the page and the next unconsumed 1-based row.
pub fn page_at(
    query: &str,
    start_row: u64,
    page_size: usize,
    max_bytes: u32,
    scan_rows: usize,
) -> Option<(Page, u64)> {
    let total = row_count(query, scan_rows)?;
    let start = start_row.max(1);
    if start > total {
        return Some((
            Page {
                rows: Vec::new(),
                has_more: false,
                first_row: start,
                row_count: 0,
            },
            start,
        ));
    }
    let page_size = page_size.max(1) as u64;
    let end = start.saturating_add(page_size - 1).min(total);
    let budget = max_bytes as usize;
    let mut rows = Vec::with_capacity((end - start + 1) as usize);
    let mut row_lens = Vec::with_capacity((end - start + 1) as usize);
    let mut next = start;
    for index in start..=end {
        let row = row(query, index)?;
        row_lens.push(row.encoded_len());
        let has_more = index < total;
        if budget != 0
            && page_len(&row_lens, has_more, start, row_lens.len() as u64) > budget
            && !rows.is_empty()
        {
            row_lens.pop();
            break;
        }
        rows.push(row);
        next = index + 1;
    }
    Some((
        Page {
            rows,
            has_more: next <= total,
            first_row: start,
            row_count: next - start,
        },
        next,
    ))
}

/// The five-column `SQLTables` catalog metadata.
pub fn catalog_result() -> ResultMeta {
    let column = |name: &str, type_code: i16, column_size: u64| Column {
        name: name.to_owned(),
        type_code: i32::from(type_code),
        column_size,
        decimal_digits: 0,
        nullable: true,
        nullability: None,
        detail: None,
    };
    ResultMeta {
        columns: vec![
            column("TABLE_CAT", SQL_WVARCHAR, 128),
            column("TABLE_SCHEM", SQL_WVARCHAR, 128),
            column("TABLE_NAME", SQL_WVARCHAR, 128),
            column("TABLE_TYPE", SQL_VARCHAR, 32),
            column("REMARKS", SQL_VARCHAR, 254),
        ],
    }
}

/// The five-column `SQLTables` catalog and its single-row page.
pub fn catalog() -> (ResultMeta, Page) {
    let result = catalog_result();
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
                value::Kind::Bit(bit) => assert_eq!(*bit, i.is_multiple_of(2), "bit of row {i}"),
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
    #[allow(clippy::too_many_lines)]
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

    #[test]
    fn convert_result_shape() {
        let meta = result(QUERY_CONVERT).expect("the convert result");
        let expected: [(&str, i32, u64, i32, bool); 16] = [
            ("order_id", -5, 19, 0, false),
            ("invoice_id", -5, 19, 0, false),
            ("quantity", 4, 10, 0, false),
            ("warehouse_code", 4, 10, 0, false),
            ("unit_price", 3, 12, 2, false),
            ("revenue", 3, 12, 2, false),
            ("promo_id", 4, 10, 0, true),
            ("order_ts", 93, 19, 0, false),
            ("ship_date", 91, 10, 0, false),
            ("delivery_time", 92, 8, 0, false),
            ("status", 12, 8, 0, false),
            ("country", 12, 2, 0, false),
            ("category", -9, 16, 0, false),
            ("notes", 12, 64, 0, false),
            ("payload", -3, 8, 0, false),
            ("tax", 3, 12, 2, false),
        ];
        assert_eq!(meta.columns.len(), expected.len());
        for (column, (name, type_code, column_size, decimal_digits, nullable)) in
            meta.columns.iter().zip(expected)
        {
            assert_eq!(
                (
                    column.name.as_str(),
                    column.type_code,
                    column.column_size,
                    column.decimal_digits,
                    column.nullable,
                ),
                (name, type_code, column_size, decimal_digits, nullable),
                "column {name}"
            );
        }

        assert_eq!(row_count(QUERY_CONVERT, 0), Some(500));
        let first = page(QUERY_CONVERT, 1, PAGE_SIZE, 0).expect("convert page 1");
        assert_eq!(
            (first.first_row, first.row_count, first.has_more),
            (1, 500, false)
        );
        assert_eq!(first.rows.len(), 500);
        let second = page(QUERY_CONVERT, 2, PAGE_SIZE, 0).expect("convert page 2");
        assert_eq!(
            (second.first_row, second.row_count, second.has_more),
            (501, 0, false)
        );
        assert!(second.rows.is_empty());
        assert!(result("select n from unknown").is_none());
    }

    struct ConvertAnchors {
        integers: [i64; 4],
        decimals: [(i64, i32); 2],
        timestamp: (i32, u32, u32, u32, u32, u32, u32),
        date: (i32, u32, u32),
        time: (u32, u32, u32, u32),
        texts: [&'static str; 4],
    }

    fn assert_convert_row(index: u64, anchors: &ConvertAnchors) {
        let row = row(QUERY_CONVERT, index).expect("a convert row");
        assert_eq!(row.cells.len(), 16, "row {index} has sixteen cells");

        for (column, expected) in anchors.integers.iter().enumerate() {
            match kind(&row, column) {
                value::Kind::Integer(value) => {
                    assert_eq!(value, expected, "row {index} column {column}")
                }
                other => panic!("row {index} column {column} is not an integer: {other:?}"),
            }
        }
        for (offset, (unscaled, scale)) in anchors.decimals.iter().enumerate() {
            let column = 4 + offset;
            match kind(&row, column) {
                value::Kind::DecimalValue(decimal) => {
                    assert_eq!(decimal.unscaled, *unscaled, "row {index} column {column}");
                    assert_eq!(decimal.scale, *scale, "row {index} column {column} scale");
                }
                other => panic!("row {index} column {column} is not a decimal: {other:?}"),
            }
        }

        assert!(row.cells[6].null, "row {index} promo_id is NULL");
        assert!(
            row.cells[6].value.is_none(),
            "row {index} promo_id has no value"
        );

        match kind(&row, 7) {
            value::Kind::Timestamp(stamp) => assert_eq!(
                (
                    stamp.year,
                    stamp.month,
                    stamp.day,
                    stamp.hour,
                    stamp.minute,
                    stamp.second,
                    stamp.nanosecond,
                ),
                anchors.timestamp,
                "row {index} order_ts"
            ),
            other => panic!("row {index} order_ts is not a timestamp: {other:?}"),
        }
        match kind(&row, 8) {
            value::Kind::Date(date) => assert_eq!(
                (date.year, date.month, date.day),
                anchors.date,
                "row {index} ship_date"
            ),
            other => panic!("row {index} ship_date is not a date: {other:?}"),
        }
        match kind(&row, 9) {
            value::Kind::Time(time) => assert_eq!(
                (time.hour, time.minute, time.second, time.nanosecond),
                anchors.time,
                "row {index} delivery_time"
            ),
            other => panic!("row {index} delivery_time is not a time: {other:?}"),
        }
        for (offset, expected) in anchors.texts.iter().enumerate() {
            let column = 10 + offset;
            match kind(&row, column) {
                value::Kind::Text(text) => {
                    assert_eq!(text, expected, "row {index} column {column}")
                }
                other => panic!("row {index} column {column} is not text: {other:?}"),
            }
        }
    }

    #[test]
    fn lob_result_shape() {
        let meta = result(QUERY_LOB).expect("the LOB result");
        assert_eq!(meta.columns.len(), 1);
        let column = &meta.columns[0];
        assert_eq!(
            (
                column.name.as_str(),
                column.type_code,
                column.column_size,
                column.decimal_digits,
            ),
            ("lob", i32::from(SQL_LONGVARCHAR), LOB_ROW_BYTES as u64, 0)
        );
        assert_eq!(row_count(QUERY_LOB, 0), Some(LOB_ROWS as u64));

        let first = row(QUERY_LOB, 1).expect("LOB row 1");
        match kind(&first, 0) {
            value::Kind::Text(text) => {
                assert_eq!(text.len(), LOB_ROW_BYTES, "row 1 value length");
                assert!(text.starts_with("row-1:"), "row 1 prefix");
            }
            other => panic!("lob is not text: {other:?}"),
        }
        let last = row(QUERY_LOB, LOB_ROWS as u64).expect("the last LOB row");
        match kind(&last, 0) {
            value::Kind::Text(text) => {
                assert_eq!(text.len(), LOB_ROW_BYTES, "last row value length");
                assert!(
                    text.starts_with(&format!("row-{LOB_ROWS}:")),
                    "last row prefix"
                );
            }
            other => panic!("lob is not text: {other:?}"),
        }
        assert!(row(QUERY_LOB, 0).is_none());
        assert!(row(QUERY_LOB, LOB_ROWS as u64 + 1).is_none());
    }

    #[test]
    fn a_byte_bound_stops_a_page_before_the_row_count() {
        let budget = 4_194_304;
        let (page, next) = page_at(QUERY_LOB, 1, PAGE_SIZE, budget, 0).expect("LOB page 1");
        assert_eq!(page.rows.len(), 20, "twenty 200 KB rows fit the budget");
        assert!(page.has_more);
        assert_eq!((page.first_row, page.row_count), (1, 20));
        assert_eq!(next, 21);
        assert!(page.encoded_len() <= budget as usize);

        let (second, next) = page_at(QUERY_LOB, next, PAGE_SIZE, budget, 0).expect("LOB page 2");
        assert_eq!(
            second.first_row, 21,
            "the next page starts where the last stopped"
        );
        assert_eq!(second.rows.len(), 20);
        assert_eq!(next, 41);
    }

    #[test]
    fn a_row_larger_than_the_budget_is_a_one_row_page() {
        let (page, next) = page_at(QUERY_LOB, 1, PAGE_SIZE, 1_000, 0).expect("LOB page");
        assert_eq!(page.rows.len(), 1);
        assert!(page.has_more);
        assert_eq!((page.first_row, page.row_count), (1, 1));
        assert_eq!(next, 2);
    }

    #[test]
    fn max_bytes_zero_disables_the_byte_stop() {
        let (page, next) = page_at(QUERY_LOB, 1, 4, 0, 0).expect("LOB page");
        assert_eq!(page.rows.len(), 4);
        assert!(page.has_more);
        assert_eq!(next, 5);
        let (page, next) = page_at(QUERY_LOB, LOB_ROWS as u64, 4, 0, 0).expect("last page");
        assert_eq!(page.rows.len(), 1);
        assert!(!page.has_more);
        assert_eq!(next, LOB_ROWS as u64 + 1);
    }

    #[test]
    fn page_at_unknown_query_is_none() {
        assert!(page_at("select n from unknown", 1, PAGE_SIZE, 0, 0).is_none());
    }

    #[test]
    fn server_columns200_result() {
        let meta = result(QUERY_COLUMNS200).expect("columns200 result");
        assert_eq!(meta.columns.len(), 200);
        for (index, col) in meta.columns.iter().enumerate() {
            let j = index + 1;
            assert_eq!(col.name, format!("col_{j:03}"), "column name {j}");
            let (_, type_code, column_size, decimal_digits) = family_shape(index % 8);
            assert_eq!(col.type_code, i32::from(type_code), "column {j} type");
            assert_eq!(col.column_size, column_size, "column {j} size");
            assert_eq!(
                col.decimal_digits, decimal_digits,
                "column {j} decimal digits"
            );
        }
        assert_eq!(row_count(QUERY_COLUMNS200, 0), Some(1));
        let row = row(QUERY_COLUMNS200, 1).expect("columns200 row 1");
        assert_eq!(row.cells.len(), 200);
        let expected = all_family_cells(1);
        for (index, cell) in row.cells.iter().enumerate() {
            assert_eq!(cell, &expected[index % 8], "cell {}", index + 1);
        }
        let (page, next) = page_at(QUERY_COLUMNS200, 1, PAGE_SIZE, 0, 0).expect("columns200 page");
        assert_eq!(
            (page.first_row, page.row_count, page.has_more, next),
            (1, 1, false, 2)
        );
        assert_eq!(page.rows.len(), 1);
    }

    #[test]
    fn convert_deterministic_rows() {
        assert_convert_row(
            1,
            &ConvertAnchors {
                integers: [1_000_010, 8_020, 20, 0],
                decimals: [(1_287, 2), (2_500_118, 2)],
                timestamp: (2024, 1, 1, 8, 31, 0, 0),
                date: (2024, 1, 2),
                time: (6, 0, 1, 0),
                texts: ["10", "US", "hardware", "note 1"],
            },
        );
        assert_convert_row(
            366,
            &ConvertAnchors {
                integers: [366_001_105, 2_898_455, 6_225, 5],
                decimals: [(14_792, 2), (915_007_053, 2)],
                timestamp: (2024, 12, 31, 14, 36, 0, 0),
                date: (2025, 1, 1),
                time: (6, 6, 6, 0),
                texts: ["20", "CA", "services", "note 366"],
            },
        );
        assert_convert_row(
            500,
            &ConvertAnchors {
                integers: [500_001_507, 3_959_601, 8_503, 3],
                decimals: [(19_750, 2), (1_250_009_599, 2)],
                timestamp: (2025, 5, 14, 16, 50, 0, 0),
                date: (2025, 5, 15),
                time: (6, 8, 20, 0),
                texts: ["40", "FR", "software", "note 500"],
            },
        );
    }
}
