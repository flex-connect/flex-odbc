use crate::model::ColumnSpec;

/// The ordered columns of one result set.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ResultSchema {
    pub columns: Vec<ColumnSpec>,
}

impl ResultSchema {
    pub fn new(columns: Vec<ColumnSpec>) -> Self {
        Self { columns }
    }
}
