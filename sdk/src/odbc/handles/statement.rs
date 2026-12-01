//! Statement handle.

use std::sync::Mutex;

use flex_odbc_proto::RowSet;

use crate::odbc::diag::DiagSink;

pub struct Statement {
    pub connection: usize,
    /// The most recent result batch, held for Phase 1 metadata and Phase 2
    /// fetch.
    pub row_set: Mutex<Option<RowSet>>,
    pub diags: DiagSink,
}

impl Statement {
    pub(super) fn new(connection: usize) -> Self {
        Self {
            connection,
            row_set: Mutex::new(None),
            diags: DiagSink::new(),
        }
    }
}
