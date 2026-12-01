use crate::model::{DataPage, DataRow, PagePolicy};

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

    pub fn take_page(&mut self, max_rows: u32) -> DataPage {
        let size = PagePolicy::page_size(max_rows);
        let end = (self.next + size).min(self.rows.len());
        let rows = self.rows[self.next..end].to_vec();
        self.next = end;
        DataPage {
            rows,
            has_more: self.next < self.rows.len(),
        }
    }
}
