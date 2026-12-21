use crate::model::{DateValue, Decimal, TimeValue, Timestamp};

/// One result cell: a typed SQL value.
#[derive(Debug, Clone, PartialEq)]
pub enum DataCell {
    /// An explicit SQL NULL cell.
    Null,
    Integer(i64),
    Decimal(Decimal),
    Double(f64),
    Bit(bool),
    Text(String),
    Timestamp(Timestamp),
    // The CSV fixture has no DATE/TIME column, so the sample never constructs
    // these; they are the parity surface the projection and its tests cover.
    #[allow(dead_code)]
    Date(DateValue),
    #[allow(dead_code)]
    Time(TimeValue),
}

impl DataCell {
    pub fn null() -> Self {
        Self::Null
    }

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

    #[allow(dead_code)]
    pub fn date(value: DateValue) -> Self {
        Self::Date(value)
    }

    #[allow(dead_code)]
    pub fn time(value: TimeValue) -> Self {
        Self::Time(value)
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
