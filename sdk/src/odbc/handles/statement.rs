//! Statement handle.

use crate::odbc::diag::DiagSink;

pub struct Statement {
    pub connection: usize,
    pub diags: DiagSink,
}

impl Statement {
    pub(super) fn new(connection: usize) -> Self {
        Self {
            connection,
            diags: DiagSink::new(),
        }
    }
}
