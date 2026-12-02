//! Statement handle.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};

use crate::odbc::descriptor::{Descriptor, DescriptorKind};
use crate::odbc::diag::DiagSink;
use crate::odbc::result_set::ResultSet;
use crate::odbc::{SQLLEN, SQLSMALLINT};

/// The row count reported when the number of affected or returned rows is not
/// available, as the reference defines it for DML and as the capture reports
/// for a non-empty SELECT and a successful non-query.
pub const UNKNOWN_ROW_COUNT: SQLLEN = -1;

pub struct Statement {
    pub connection: usize,
    /// The most recent result set. `None` means nothing has been executed or
    /// the statement has no result set.
    pub result: Mutex<Option<ResultSet>>,
    /// The most recent execute completed successfully. A successful non-query
    /// execute sets this even though it installs no result set, which
    /// distinguishes it from a never-executed or closed statement.
    executed: AtomicBool,
    /// The row count cached by that execute. It is fixed when the result is
    /// installed, so later fetches do not change it.
    row_count: AtomicIsize,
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
            row_count: AtomicIsize::new(UNKNOWN_ROW_COUNT),
            ard: Descriptor::implicit(DescriptorKind::Ard, handle),
            apd: Descriptor::implicit(DescriptorKind::Apd, handle),
            ird: Descriptor::implicit(DescriptorKind::Ird, handle),
            ipd: Descriptor::implicit(DescriptorKind::Ipd, handle),
            diags: DiagSink::new(),
        }
    }

    /// Mark the statement unexecuted before a new execution starts or when the
    /// cursor is closed, discarding the cached row count.
    pub fn reset_execution(&self) {
        self.row_count.store(UNKNOWN_ROW_COUNT, Ordering::Release);
        self.executed.store(false, Ordering::Release);
    }

    /// Record a successful execute and the row count it cached, with or
    /// without a result set.
    pub fn mark_executed(&self, row_count: SQLLEN) {
        self.row_count.store(row_count, Ordering::Release);
        self.executed.store(true, Ordering::Release);
    }

    /// The row count cached by the last successful execute, or `None` when the
    /// statement has not completed one.
    pub fn row_count(&self) -> Option<SQLLEN> {
        if !self.executed.load(Ordering::Acquire) {
            return None;
        }
        Some(self.row_count.load(Ordering::Acquire))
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
    use super::{Statement, UNKNOWN_ROW_COUNT};

    #[test]
    fn a_new_statement_is_unexecuted() {
        let statement = Statement::new(1, 2);

        assert_eq!(statement.num_result_cols(), None);
        assert_eq!(statement.row_count(), None);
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
        statement.mark_executed(UNKNOWN_ROW_COUNT);
        assert_eq!(statement.num_result_cols(), Some(2));

        statement.ird.clear_records();
        assert_eq!(statement.num_result_cols(), Some(0));

        statement.reset_execution();
        assert_eq!(statement.num_result_cols(), None);
    }

    #[test]
    fn the_row_count_is_fixed_by_the_execute_until_the_statement_resets() {
        let statement = Statement::new(1, 2);

        statement.mark_executed(0);
        assert_eq!(statement.row_count(), Some(0));

        // A later execute replaces the cached count.
        statement.reset_execution();
        assert_eq!(statement.row_count(), None);
        statement.mark_executed(UNKNOWN_ROW_COUNT);
        assert_eq!(statement.row_count(), Some(UNKNOWN_ROW_COUNT));

        // Closing the cursor or a new execution discards it.
        statement.reset_execution();
        assert_eq!(statement.row_count(), None);
    }
}
