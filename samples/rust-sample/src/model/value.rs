use crate::model::{Decimal, Timestamp};

/// One result cell: a typed SQL value or NULL.
#[derive(Debug, Clone, PartialEq)]
pub enum DataCell {
    Null,
    Integer(i64),
    Decimal(Decimal),
    Double(f64),
    Bit(bool),
    Text(String),
    Timestamp(Timestamp),
    Binary(Vec<u8>),
}

impl DataCell {
    pub fn integer(value: i64) -> Self {
        Self::Integer(value)
    }

    pub fn decimal(value: Decimal) -> Self {
        Self::Decimal(value)
    }

    pub fn double(value: f64) -> Self {
        Self::Double(value)
    }

    pub fn bit(value: bool) -> Self {
        Self::Bit(value)
    }

    pub fn text(value: impl Into<String>) -> Self {
        Self::Text(value.into())
    }

    pub fn timestamp(value: Timestamp) -> Self {
        Self::Timestamp(value)
    }

    pub fn binary(value: impl Into<Vec<u8>>) -> Self {
        Self::Binary(value.into())
    }
}

/// One ordered result row.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct DataRow {
    pub cells: Vec<DataCell>,
}

impl DataRow {
    pub fn new(cells: Vec<DataCell>) -> Self {
        Self { cells }
    }
}

/// A bounded batch of result rows.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct DataPage {
    pub rows: Vec<DataRow>,
    pub has_more: bool,
    /// 1-based row number of `rows[0]`; 0 for a forward-only cursor.
    pub first_row: u64,
    /// Total snapshot rows; 0 for a forward-only cursor.
    pub row_count: u64,
}
