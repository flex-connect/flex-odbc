use flex_odbc_proto::{Cell, Column, Page, Result as ResultMeta, Row};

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
        match cell {
            DataCell::Null => Cell {
                null: true,
                ..Default::default()
            },
            DataCell::Text(value) => Cell {
                null: false,
                indicator: value.len() as i64,
                value: value.as_bytes().to_vec(),
            },
        }
    }

    pub fn row(row: &DataRow) -> Row {
        Row {
            cells: row.cells.iter().map(Self::cell).collect(),
        }
    }

    pub fn page(page: &DataPage) -> Page {
        Page {
            rows: page.rows.iter().map(Self::row).collect(),
            has_more: page.has_more,
        }
    }
}
