use crate::model::{CancelFlag, DataPage, DataRow, PagePolicy};

/// One statement's ordered result rows and the index of the next page.
#[derive(Debug, Default)]
pub struct RowCursor {
    rows: Vec<DataRow>,
    next: usize,
}

impl RowCursor {
    pub fn new(rows: Vec<DataRow>) -> Self {
        Self { rows, next: 0 }
    }

    /// Take the next page, observing `cancel` before every row and before
    /// committing the page. `None` means the call was cancelled: the page was
    /// not built and the cursor did not advance.
    pub fn try_take_page(&mut self, max_rows: u32, cancel: &CancelFlag) -> Option<DataPage> {
        let size = PagePolicy::page_size(max_rows);
        let end = (self.next + size).min(self.rows.len());
        let mut rows = Vec::with_capacity(end.saturating_sub(self.next));
        for row in &self.rows[self.next..end] {
            if cancel.is_cancelled() {
                return None;
            }
            rows.push(row.clone());
        }
        if cancel.is_cancelled() {
            return None;
        }
        self.next = end;
        Some(DataPage {
            rows,
            has_more: self.next < self.rows.len(),
            ..Default::default()
        })
    }

    /// Take the page starting at a 1-based absolute row, observing `cancel`
    /// before every row and before committing the page. `None` means the call
    /// was cancelled: the page was not built and the cursor did not advance.
    pub fn try_take_static_page(
        &mut self,
        max_rows: u32,
        start_row: u64,
        row_count: u64,
        cancel: &CancelFlag,
    ) -> Option<DataPage> {
        let size = PagePolicy::page_size(max_rows);
        let start = if start_row == 0 {
            self.next
        } else {
            usize::try_from(start_row - 1).unwrap_or(usize::MAX)
        };
        let end = start.saturating_add(size).min(self.rows.len());
        let mut rows = Vec::new();
        if start < self.rows.len() {
            for row in &self.rows[start..end] {
                if cancel.is_cancelled() {
                    return None;
                }
                rows.push(row.clone());
            }
        }
        if cancel.is_cancelled() {
            return None;
        }
        self.next = end;
        let first_row = if start_row > 0 {
            start_row
        } else if rows.is_empty() {
            0
        } else {
            (start + 1) as u64
        };
        let has_more = !rows.is_empty() && first_row + rows.len() as u64 - 1 < row_count;
        Some(DataPage {
            rows,
            has_more,
            first_row,
            row_count,
        })
    }

    /// The snapshot's total row count.
    pub fn row_count(&self) -> usize {
        self.rows.len()
    }
}
