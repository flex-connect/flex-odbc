use crate::model::{CancelFlag, DataCell, DataPage, DataRow, PageProvider};

/// Builds the one-row page of the `longvarchar_20kb` query: one
/// 20,000-byte ASCII `a` cell.
#[derive(Debug)]
pub struct LongVarchar20KbPageProvider {
    row: DataRow,
}

impl LongVarchar20KbPageProvider {
    pub fn new() -> Self {
        Self {
            row: DataRow::new(vec![DataCell::text("a".repeat(20_000))]),
        }
    }
}

impl PageProvider for LongVarchar20KbPageProvider {
    fn row_count(&self) -> Option<usize> {
        Some(1)
    }

    fn fetch_page(&mut self, start: usize, size: usize, cancel: &CancelFlag) -> Option<DataPage> {
        if cancel.is_cancelled() {
            return None;
        }
        let rows = if start == 0 && size > 0 {
            vec![self.row.clone()]
        } else {
            Vec::new()
        };
        if cancel.is_cancelled() {
            return None;
        }
        Some(DataPage {
            rows,
            has_more: false,
            ..Default::default()
        })
    }

    fn release(&mut self) {}
}
