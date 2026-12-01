/// One result cell: SQL NULL or its text form.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DataCell {
    Null,
    Text(String),
}

impl DataCell {
    pub fn text(value: impl Into<String>) -> Self {
        Self::Text(value.into())
    }
}

/// One ordered result row.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DataRow {
    pub cells: Vec<DataCell>,
}

impl DataRow {
    pub fn new(cells: Vec<DataCell>) -> Self {
        Self { cells }
    }
}

/// A bounded batch of result rows.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DataPage {
    pub rows: Vec<DataRow>,
    pub has_more: bool,
}
