use crate::model::{DataRow, ResultSchema};

/// A schema plus the full row list for one normalized query.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuerySelection {
    pub schema: ResultSchema,
    pub rows: Vec<DataRow>,
}
