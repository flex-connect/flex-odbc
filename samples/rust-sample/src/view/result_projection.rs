use flex_odbc_proto::{
    Cell, Column, DecimalValue, Page, Result as ResultMeta, Row, TimestampValue, Value, value,
};
use flex_odbc_proto::{DateValue as ProtoDateValue, TimeValue as ProtoTimeValue};
use prost::Message;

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
            nullability: Some(if spec.nullable { 1 } else { 0 }),
            detail: None,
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
                value: None,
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
                unscaled_be: Vec::new(),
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
            DataCell::Date(date) => value::Kind::Date(ProtoDateValue {
                year: date.year,
                month: date.month,
                day: date.day,
            }),
            DataCell::Time(time) => value::Kind::Time(ProtoTimeValue {
                hour: time.hour,
                minute: time.minute,
                second: time.second,
                nanosecond: time.nanosecond,
            }),
        })
    }

    /// Project one row with its 1-based static-snapshot bookmark; 0 means the
    /// row has none (a forward-only page).
    pub fn row(row: &DataRow, bookmark: u64) -> Row {
        Row {
            cells: row.cells.iter().map(Self::cell).collect(),
            bookmark,
        }
    }

    /// The encoded wire length of one row carrying `bookmark` (0 = none).
    pub fn row_encoded_len(row: &DataRow, bookmark: u64) -> usize {
        Self::row(row, bookmark).encoded_len()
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
                    Self::row(row, bookmark)
                })
                .collect(),
            has_more: page.has_more,
            first_row: page.first_row,
            row_count: page.row_count,
        }
    }
}

#[cfg(test)]
mod tests {
    use flex_odbc_proto::value;

    use super::ResultProjection;
    use crate::model::{DataCell, DateValue, TimeValue};

    #[test]
    fn projects_date_and_time_cells_to_their_wire_variants() {
        let date = ResultProjection::cell(&DataCell::date(DateValue {
            year: 2023,
            month: 1,
            day: 15,
        }));
        assert_eq!(
            date.value.unwrap().kind,
            Some(value::Kind::Date(flex_odbc_proto::DateValue {
                year: 2023,
                month: 1,
                day: 15,
            }))
        );

        let time = ResultProjection::cell(&DataCell::time(TimeValue {
            hour: 10,
            minute: 30,
            second: 0,
            nanosecond: 123_456_700,
        }));
        assert_eq!(
            time.value.unwrap().kind,
            Some(value::Kind::Time(flex_odbc_proto::TimeValue {
                hour: 10,
                minute: 30,
                second: 0,
                nanosecond: 123_456_700,
            }))
        );
    }
}
