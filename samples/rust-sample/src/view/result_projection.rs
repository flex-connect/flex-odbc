use flex_odbc_proto::{
    Cell, Column, DecimalValue, Page, Result as ResultMeta, Row, TimestampValue, Value, value,
};

use crate::model::{ColumnSpec, DataCell, DataPage, DataRow, ResultSchema};

/// Projects the domain model onto the protobuf result/page messages.
pub struct ResultProjection;

impl ResultProjection {
    pub fn column(spec: &ColumnSpec) -> Column {
        Column {
            name: spec.name.clone(),
            type_code: spec.type_code,
            column_size: spec.column_size,
            decimal_digits: spec.decimal_digits,
            nullable: spec.nullable,
        }
    }

    pub fn result(schema: &ResultSchema) -> ResultMeta {
        ResultMeta {
            columns: schema.columns.iter().map(Self::column).collect(),
        }
    }

    pub fn cell(cell: &DataCell) -> Cell {
        match Self::kind(cell) {
            Some(kind) => Cell {
                null: false,
                value: Some(Value { kind: Some(kind) }),
            },
            None => Cell {
                null: true,
                ..Default::default()
            },
        }
    }

    fn kind(cell: &DataCell) -> Option<value::Kind> {
        Some(match cell {
            DataCell::Null => return None,
            DataCell::Integer(integer) => value::Kind::Integer(*integer),
            DataCell::Decimal(decimal) => value::Kind::DecimalValue(DecimalValue {
                unscaled: decimal.unscaled,
                scale: decimal.scale,
            }),
            DataCell::Double(double) => value::Kind::DoubleValue(*double),
            DataCell::Bit(bit) => value::Kind::Bit(*bit),
            DataCell::Text(text) => value::Kind::Text(text.clone()),
            DataCell::Timestamp(timestamp) => value::Kind::Timestamp(TimestampValue {
                year: timestamp.year,
                month: timestamp.month,
                day: timestamp.day,
                hour: timestamp.hour,
                minute: timestamp.minute,
                second: timestamp.second,
                nanosecond: timestamp.nanosecond,
            }),
            DataCell::Binary(bytes) => value::Kind::Binary(bytes.clone()),
        })
    }

    /// Project one row with its 1-based static-snapshot bookmark; 0 means the
    /// row has none (a forward-only page).
    fn row_at(row: &DataRow, bookmark: u64) -> Row {
        Row {
            cells: row.cells.iter().map(Self::cell).collect(),
            bookmark,
        }
    }

    pub fn page(page: &DataPage) -> Page {
        Page {
            rows: page
                .rows
                .iter()
                .enumerate()
                .map(|(index, row)| {
                    let bookmark = if page.first_row > 0 {
                        page.first_row + index as u64
                    } else {
                        0
                    };
                    Self::row_at(row, bookmark)
                })
                .collect(),
            has_more: page.has_more,
            first_row: page.first_row,
            row_count: page.row_count,
        }
    }
}
