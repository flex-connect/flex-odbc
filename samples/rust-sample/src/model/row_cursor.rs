use crate::model::{CancelFlag, DataCell, DataPage, DataRow, PagePolicy};

/// One statement's ordered result rows and the index of the next page.
#[derive(Debug, Default)]
pub struct RowCursor {
    rows: Vec<DataRow>,
    /// Rows a positioned delete tombstoned; the insensitive snapshot keeps the
    /// row so a later fetch still serves it.
    deleted: Vec<bool>,
    next: usize,
}

impl RowCursor {
    pub fn new(rows: Vec<DataRow>) -> Self {
        let deleted = vec![false; rows.len()];
        Self {
            rows,
            deleted,
            next: 0,
        }
    }

    /// The snapshot row at a 1-based absolute row number.
    pub fn row(&self, row_number: u64) -> Option<&DataRow> {
        let index = usize::try_from(row_number).ok()?.checked_sub(1)?;
        self.rows.get(index)
    }

    /// Replace one cell of a 1-based absolute row (`SQLSetPos` update).
    pub fn set_cell(&mut self, row_number: u64, column: usize, cell: DataCell) -> bool {
        let Some(index) = usize::try_from(row_number)
            .ok()
            .and_then(|number| number.checked_sub(1))
        else {
            return false;
        };
        let Some(row) = self.rows.get_mut(index) else {
            return false;
        };
        let Some(target) = row.cells.get_mut(column) else {
            return false;
        };
        *target = cell;
        true
    }

    /// Tombstone a 1-based absolute row (`SQLSetPos` delete).
    pub fn mark_deleted(&mut self, row_number: u64) -> bool {
        let Some(index) = usize::try_from(row_number)
            .ok()
            .and_then(|number| number.checked_sub(1))
        else {
            return false;
        };
        let Some(deleted) = self.deleted.get_mut(index) else {
            return false;
        };
        *deleted = true;
        true
    }

    /// Whether a 1-based absolute row was tombstoned.
    pub fn is_deleted(&self, row_number: u64) -> bool {
        usize::try_from(row_number)
            .ok()
            .and_then(|number| number.checked_sub(1))
            .and_then(|index| self.deleted.get(index))
            .copied()
            .unwrap_or(false)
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

    /// Truncate the retained snapshot to a `SQL_ATTR_MAX_ROWS` limit.
    pub fn truncate(&mut self, row_limit: u64) {
        if row_limit > 0 {
            let limit = usize::try_from(row_limit).unwrap_or(usize::MAX);
            self.rows.truncate(limit);
            self.deleted.truncate(limit);
        }
    }

    /// Take a catalog snapshot's initial page, reporting its total and first
    /// row so a static catalog cursor can page by absolute row. Observes
    /// `cancel`; `None` means the page was not built and the cursor did not
    /// advance.
    pub fn try_take_catalog_page(
        &mut self,
        max_rows: u32,
        cancel: &CancelFlag,
    ) -> Option<DataPage> {
        let total = self.row_count() as u64;
        self.try_take_static_page(max_rows, 0, total, cancel)
    }

    /// The snapshot's total row count.
    pub fn row_count(&self) -> usize {
        self.rows.len()
    }
}
