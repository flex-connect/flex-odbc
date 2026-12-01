//! Statement handle.

use std::sync::Mutex;

use flex_odbc_proto::RowSet;

use crate::odbc::diag::DiagSink;

/// The result batch buffered by the most recent successful execute, and the
/// position of the cursor within it.
pub struct Cursor {
    pub row_set: RowSet,
    /// Number of rows already returned from `row_set`.
    pub next_row: usize,
    /// No more rows can be returned from this result set.
    pub exhausted: bool,
}

/// Outcome of advancing the cursor without a sidecar round-trip.
#[derive(Debug, PartialEq, Eq)]
pub enum CursorStep {
    /// A row was consumed; `SQLFetch` returns `SQL_SUCCESS`.
    Row,
    /// The batch is consumed and the sidecar reported more rows.
    More,
    /// The result set is exhausted; `SQLFetch` returns `SQL_NO_DATA`.
    NoData,
}

impl Cursor {
    pub fn new(row_set: RowSet) -> Self {
        Self {
            row_set,
            next_row: 0,
            exhausted: false,
        }
    }

    /// Advance within the buffered batch.
    pub fn advance(&mut self) -> CursorStep {
        if self.exhausted {
            return CursorStep::NoData;
        }
        if self.next_row < self.row_set.rows.len() {
            self.next_row += 1;
            return CursorStep::Row;
        }
        if self.row_set.has_more {
            return CursorStep::More;
        }
        self.exhausted = true;
        CursorStep::NoData
    }

    /// Replace the buffered batch with one returned by the sidecar and consume
    /// its first row. An empty reply means no rows are left. The batch's column
    /// metadata is kept when the fetch reply carries none.
    pub fn replace_batch(&mut self, mut row_set: RowSet) -> CursorStep {
        if row_set.columns.is_empty() {
            row_set.columns = self.row_set.columns.clone();
        }
        self.row_set = row_set;
        self.next_row = 0;
        self.exhausted = false;
        if self.row_set.rows.is_empty() {
            self.exhausted = true;
            return CursorStep::NoData;
        }
        self.advance()
    }
}

pub struct Statement {
    pub connection: usize,
    /// Cursor state for the most recent result set. `None` means nothing has
    /// been executed or the statement has no result set.
    pub cursor: Mutex<Option<Cursor>>,
    pub diags: DiagSink,
}

impl Statement {
    pub(super) fn new(connection: usize) -> Self {
        Self {
            connection,
            cursor: Mutex::new(None),
            diags: DiagSink::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use flex_odbc_proto::{ColumnDesc, Row, RowSet};

    use super::{Cursor, CursorStep};

    fn row_set(rows: usize, has_more: bool) -> RowSet {
        RowSet {
            columns: Vec::new(),
            rows: (0..rows).map(|_| Row::default()).collect(),
            has_more,
        }
    }

    #[test]
    fn returns_every_buffered_row_then_no_data() {
        let mut cursor = Cursor::new(row_set(2, false));

        assert_eq!(cursor.advance(), CursorStep::Row);
        assert_eq!(cursor.advance(), CursorStep::Row);
        assert_eq!(cursor.advance(), CursorStep::NoData);
        assert_eq!(cursor.advance(), CursorStep::NoData);
    }

    #[test]
    fn asks_for_more_rows_at_the_end_of_a_batch() {
        let mut cursor = Cursor::new(row_set(1, true));

        assert_eq!(cursor.advance(), CursorStep::Row);
        assert_eq!(cursor.advance(), CursorStep::More);
        assert_eq!(cursor.advance(), CursorStep::More);
    }

    #[test]
    fn an_empty_batch_is_exhausted() {
        let mut cursor = Cursor::new(row_set(0, false));

        assert_eq!(cursor.advance(), CursorStep::NoData);
        assert_eq!(cursor.advance(), CursorStep::NoData);
    }

    #[test]
    fn replacing_a_batch_consumes_its_first_row_and_keeps_columns() {
        let mut first = row_set(1, true);
        first.columns = vec![ColumnDesc {
            name: "customer_id".to_owned(),
            ..Default::default()
        }];
        let mut cursor = Cursor::new(first);
        assert_eq!(cursor.advance(), CursorStep::Row);

        assert_eq!(cursor.replace_batch(row_set(2, false)), CursorStep::Row);
        assert_eq!(cursor.next_row, 1);
        assert_eq!(cursor.row_set.columns.len(), 1);
        assert_eq!(cursor.advance(), CursorStep::Row);
        assert_eq!(cursor.advance(), CursorStep::NoData);
    }

    #[test]
    fn replacing_with_an_empty_batch_is_no_data() {
        let mut cursor = Cursor::new(row_set(1, true));
        assert_eq!(cursor.advance(), CursorStep::Row);

        assert_eq!(cursor.replace_batch(row_set(0, true)), CursorStep::NoData);
        assert!(cursor.exhausted);
        assert_eq!(cursor.advance(), CursorStep::NoData);
    }
}
