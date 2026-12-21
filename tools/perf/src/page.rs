//! The all-types buffered page the local benchmark installs.
//!
//! One ANSI result matrix: four rows covering a normal value, NULL, an
//! empty/zero value, and a long or variant value per column family. The
//! columns and rows match the task's data-page contract.

use flex_odbc::odbc::convert::types::{
    SQL_BIT, SQL_DECIMAL, SQL_DOUBLE, SQL_INTEGER, SQL_TYPE_TIMESTAMP, SQL_VARBINARY, SQL_VARCHAR,
    SQL_WVARCHAR,
};
use flex_odbc_proto::value;
use flex_odbc_proto::{
    Cell, Column, DecimalValue, Page, Result as ResultMeta, Row, TimestampValue, Value,
};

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

fn null() -> Cell {
    Cell {
        null: true,
        value: None,
    }
}

fn column(name: &str, type_code: i16, column_size: u64, decimal_digits: i32) -> Column {
    Column {
        name: name.to_owned(),
        type_code: i32::from(type_code),
        column_size,
        decimal_digits,
        nullable: true,
        nullability: None,
        detail: None,
    }
}

/// Build the pristine result metadata and page. The caller keeps clones for
/// the per-iteration reinstall.
pub(crate) fn build() -> (ResultMeta, Page) {
    let columns = vec![
        column("varchar_col", SQL_VARCHAR, 512, 0),
        column("wvarchar_col", SQL_WVARCHAR, 64, 0),
        column("numeric_text_col", SQL_VARCHAR, 16, 0),
        column("bit_col", SQL_BIT, 1, 0),
        column("decimal_col", SQL_DECIMAL, 10, 2),
        column("integer_col", SQL_INTEGER, 10, 0),
        column("double_col", SQL_DOUBLE, 15, 0),
        column("timestamp_col", SQL_TYPE_TIMESTAMP, 23, 3),
        column("date_value_col", SQL_TYPE_TIMESTAMP, 19, 0),
        column("binary_col", SQL_VARBINARY, 8, 0),
    ];

    let long_text = "x".repeat(300);
    let rows = vec![
        Row {
            cells: vec![
                text("Alice"),
                text("Bob"),
                text("1"),
                bit(true),
                decimal(500_000, 2),
                integer(42),
                double(4.5),
                timestamp(2023, 1, 15, 10, 30, 0, 0),
                timestamp(2023, 1, 15, 0, 0, 0, 0),
                binary(&[0x00, 0x01, 0xFF]),
            ],
            bookmark: 0,
        },
        Row {
            cells: vec![
                null(),
                null(),
                null(),
                null(),
                null(),
                null(),
                null(),
                null(),
                null(),
                null(),
            ],
            bookmark: 0,
        },
        Row {
            cells: vec![
                text(""),
                text(""),
                text(""),
                bit(false),
                decimal(0, 2),
                integer(0),
                double(0.0),
                timestamp(2023, 1, 15, 0, 0, 0, 0),
                timestamp(2023, 1, 15, 0, 0, 0, 0),
                binary(&[]),
            ],
            bookmark: 0,
        },
        Row {
            cells: vec![
                text(&long_text),
                text("Bob"),
                text("1"),
                bit(true),
                decimal(1_234, 2),
                integer(-7),
                double(-3.25),
                timestamp(2024, 2, 29, 23, 59, 59, 500_000_000),
                timestamp(2024, 2, 29, 0, 0, 0, 0),
                binary(&[0xDE, 0xAD, 0xBE, 0xEF]),
            ],
            bookmark: 0,
        },
    ];

    (
        ResultMeta { columns },
        Page {
            rows,
            has_more: false,
            first_row: 1,
            row_count: 4,
        },
    )
}
