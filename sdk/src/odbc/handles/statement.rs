//! Statement handle.

use std::sync::Mutex;

use flex_odbc_proto::{Page, Result as ResultMeta, Row};

use crate::odbc::SQLSMALLINT;
use crate::odbc::diag::DiagSink;

/// The progress of a `SQLGetData` read on the current row. A read is keyed by
/// the column and the C target type, so changing either starts over.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadState {
    /// The 0-based column being read.
    pub column: usize,
    /// The C target type the application requested.
    pub target_type: SQLSMALLINT,
    /// Bytes of the encoded target already returned.
    pub offset: usize,
    /// All data for the column was returned; the next read is `SQL_NO_DATA`.
    pub consumed: bool,
}

/// The result metadata and current page buffered by the most recent successful
/// execute, and the position of the cursor within the page.
pub struct Cursor {
    /// The column metadata; it survives across fetched pages.
    pub result: ResultMeta,
    /// The page the cursor is positioned in.
    pub page: Page,
    /// Number of rows already returned from `page`.
    pub next_row: usize,
    /// No more rows can be returned from this result set.
    pub exhausted: bool,
    /// The partial `SQLGetData` read for the current row, if any.
    pub read_state: Option<ReadState>,
}

/// Outcome of advancing the cursor without a sidecar round-trip.
#[derive(Debug, PartialEq, Eq)]
pub enum CursorStep {
    /// A row was consumed; `SQLFetch` returns `SQL_SUCCESS`.
    Row,
    /// The page is consumed and the sidecar reported more rows.
    More,
    /// The result set is exhausted; `SQLFetch` returns `SQL_NO_DATA`.
    NoData,
}

impl Cursor {
    pub fn new(result: ResultMeta, page: Page) -> Self {
        Self {
            result,
            page,
            next_row: 0,
            exhausted: false,
            read_state: None,
        }
    }

    /// The row the cursor is positioned on, if `SQLFetch` has returned one and
    /// the cursor has not run past the result set.
    pub fn current_row(&self) -> Option<&Row> {
        if self.exhausted || self.next_row == 0 {
            return None;
        }
        self.page.rows.get(self.next_row - 1)
    }

    /// Forget the partial `SQLGetData` read for the previous row.
    pub fn reset_read_position(&mut self) {
        self.read_state = None;
    }

    /// Advance within the buffered page.
    pub fn advance(&mut self) -> CursorStep {
        if self.exhausted {
            return CursorStep::NoData;
        }
        if self.next_row < self.page.rows.len() {
            self.next_row += 1;
            self.reset_read_position();
            return CursorStep::Row;
        }
        if self.page.has_more {
            return CursorStep::More;
        }
        self.exhausted = true;
        CursorStep::NoData
    }

    /// Replace the buffered page with one returned by the sidecar and consume
    /// its first row. An empty reply means no rows are left. The result
    /// metadata is kept.
    pub fn replace_page(&mut self, page: Page) -> CursorStep {
        self.page = page;
        self.next_row = 0;
        self.exhausted = false;
        self.reset_read_position();
        if self.page.rows.is_empty() {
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
    use flex_odbc_proto::{Column, Page, Result as ResultMeta, Row};

    use super::{Cursor, CursorStep, ReadState};

    fn result() -> ResultMeta {
        ResultMeta {
            columns: vec![Column {
                name: "customer_id".to_owned(),
                ..Default::default()
            }],
        }
    }

    fn page(rows: usize, has_more: bool) -> Page {
        Page {
            rows: (0..rows).map(|_| Row::default()).collect(),
            has_more,
        }
    }

    #[test]
    fn returns_every_buffered_row_then_no_data() {
        let mut cursor = Cursor::new(result(), page(2, false));

        assert_eq!(cursor.advance(), CursorStep::Row);
        assert_eq!(cursor.advance(), CursorStep::Row);
        assert_eq!(cursor.advance(), CursorStep::NoData);
        assert_eq!(cursor.advance(), CursorStep::NoData);
    }

    #[test]
    fn asks_for_more_rows_at_the_end_of_a_page() {
        let mut cursor = Cursor::new(result(), page(1, true));

        assert_eq!(cursor.advance(), CursorStep::Row);
        assert_eq!(cursor.advance(), CursorStep::More);
        assert_eq!(cursor.advance(), CursorStep::More);
    }

    #[test]
    fn an_empty_page_is_exhausted() {
        let mut cursor = Cursor::new(result(), page(0, false));

        assert_eq!(cursor.advance(), CursorStep::NoData);
        assert_eq!(cursor.advance(), CursorStep::NoData);
    }

    #[test]
    fn replacing_a_page_consumes_its_first_row_and_keeps_the_result() {
        let mut cursor = Cursor::new(result(), page(1, true));
        assert_eq!(cursor.advance(), CursorStep::Row);

        assert_eq!(cursor.replace_page(page(2, false)), CursorStep::Row);
        assert_eq!(cursor.next_row, 1);
        assert_eq!(cursor.result.columns.len(), 1);
        assert_eq!(cursor.advance(), CursorStep::Row);
        assert_eq!(cursor.advance(), CursorStep::NoData);
    }

    #[test]
    fn replacing_with_an_empty_page_is_no_data() {
        let mut cursor = Cursor::new(result(), page(1, true));
        assert_eq!(cursor.advance(), CursorStep::Row);

        assert_eq!(cursor.replace_page(page(0, true)), CursorStep::NoData);
        assert!(cursor.exhausted);
        assert_eq!(cursor.advance(), CursorStep::NoData);
    }

    fn read_state() -> ReadState {
        ReadState {
            column: 0,
            target_type: 1,
            offset: 3,
            consumed: false,
        }
    }

    #[test]
    fn advancing_to_a_new_row_resets_the_get_data_offset() {
        let mut cursor = Cursor::new(result(), page(2, false));
        assert_eq!(cursor.advance(), CursorStep::Row);
        cursor.read_state = Some(read_state());

        assert_eq!(cursor.advance(), CursorStep::Row);
        assert_eq!(cursor.read_state, None);
    }

    #[test]
    fn replacing_a_page_resets_the_get_data_offset() {
        let mut cursor = Cursor::new(result(), page(1, true));
        assert_eq!(cursor.advance(), CursorStep::Row);
        cursor.read_state = Some(read_state());

        assert_eq!(cursor.replace_page(page(1, false)), CursorStep::Row);
        assert_eq!(cursor.read_state, None);
    }
}
