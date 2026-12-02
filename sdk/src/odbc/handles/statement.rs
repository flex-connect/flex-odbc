//! Statement handle.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::odbc::SQLSMALLINT;
use crate::odbc::descriptor::{Descriptor, DescriptorKind};
use crate::odbc::diag::DiagSink;
use crate::odbc::result_set::ResultSet;

pub struct Statement {
    pub connection: usize,
    /// The most recent result set. `None` means nothing has been executed or
    /// the statement has no result set.
    pub result: Mutex<Option<ResultSet>>,
    /// The most recent execute completed successfully. A successful non-query
    /// execute sets this even though it installs no result set, which
    /// distinguishes it from a never-executed or closed statement.
    executed: AtomicBool,
    /// Application row descriptor.
    pub ard: Descriptor,
    /// Application parameter descriptor.
    pub apd: Descriptor,
    /// Implementation row descriptor.
    pub ird: Descriptor,
    /// Implementation parameter descriptor.
    pub ipd: Descriptor,
    pub diags: DiagSink,
}

impl Statement {
    pub(super) fn new(handle: usize, connection: usize) -> Self {
        Self {
            connection,
            result: Mutex::new(None),
            executed: AtomicBool::new(false),
            ard: Descriptor::implicit(DescriptorKind::Ard, handle),
            apd: Descriptor::implicit(DescriptorKind::Apd, handle),
            ird: Descriptor::implicit(DescriptorKind::Ird, handle),
            ipd: Descriptor::implicit(DescriptorKind::Ipd, handle),
            diags: DiagSink::new(),
        }
    }

    /// Mark the statement unexecuted before a new execution starts or when the
    /// cursor is closed.
    pub fn reset_execution(&self) {
        self.executed.store(false, Ordering::Release);
    }

    /// Record a successful execute, with or without a result set.
    pub fn mark_executed(&self) {
        self.executed.store(true, Ordering::Release);
    }

    /// The number of columns in the implementation row descriptor, or `None`
    /// when the statement has not completed a successful execute.
    pub fn num_result_cols(&self) -> Option<SQLSMALLINT> {
        if !self.executed.load(Ordering::Acquire) {
            return None;
        }
        // A descriptor cannot realistically exceed SQLSMALLINT, but the count
        // is not bounded by the wire, so clamp rather than wrap.
        Some(SQLSMALLINT::try_from(self.ird.records().len()).unwrap_or(SQLSMALLINT::MAX))
    }
}

#[cfg(test)]
mod tests {
    use super::Statement;

    #[test]
    fn a_new_statement_is_unexecuted() {
        let statement = Statement::new(1, 2);

        assert_eq!(statement.num_result_cols(), None);
    }

    #[test]
    fn a_successful_execute_reports_the_descriptor_count_until_it_is_reset() {
        let statement = Statement::new(1, 2);
        statement.ird.materialize(&[
            flex_odbc_proto::Column {
                name: "customer_id".to_owned(),
                ..Default::default()
            },
            flex_odbc_proto::Column {
                name: "name".to_owned(),
                ..Default::default()
            },
        ]);

        // A non-query execute sets the state without installing a descriptor.
        statement.mark_executed();
        assert_eq!(statement.num_result_cols(), Some(2));

        statement.ird.clear_records();
        assert_eq!(statement.num_result_cols(), Some(0));

        statement.reset_execution();
        assert_eq!(statement.num_result_cols(), None);
    }
}
