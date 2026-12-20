use std::fmt;

use crate::model::{CancelFlag, DataPage, PagePolicy};

/// A backend page provider: builds one bounded page per request from a data
/// source without retaining the whole result.
pub trait PageProvider: Send + fmt::Debug {
    /// Total rows in the result, or `None` when the provider streams without a
    /// known total.
    fn row_count(&self) -> Option<usize>;

    /// Build the page starting at 0-based `start` with at most `size` rows,
    /// observing `cancel` before every row and before committing the page.
    /// `None` means the call was cancelled: no page was built and the provider
    /// position is unchanged.
    fn fetch_page(&mut self, start: usize, size: usize, cancel: &CancelFlag) -> Option<DataPage>;

    /// Release the provider; called exactly once.
    fn release(&mut self);
}

/// One statement's provider-backed result cursor.
#[derive(Debug)]
pub struct RowCursor {
    provider: Box<dyn PageProvider>,
    buffered: DataPage,
    next: usize,
    row_limit: usize,
    total: Option<usize>,
    released: bool,
    static_mode: bool,
    exhausted: bool,
}

impl RowCursor {
    pub fn new(provider: Box<dyn PageProvider>) -> Self {
        let total = provider.row_count();
        Self {
            provider,
            buffered: DataPage::default(),
            next: 0,
            row_limit: 0,
            total,
            released: false,
            static_mode: false,
            exhausted: false,
        }
    }

    /// The number of rows currently buffered by the cursor (at most one page).
    #[allow(dead_code)]
    pub fn buffered_rows(&self) -> usize {
        self.buffered.rows.len()
    }

    /// Truncate the result to a `SQL_ATTR_MAX_ROWS` limit.
    pub fn truncate(&mut self, row_limit: usize) {
        if row_limit > 0 && self.total.is_none_or(|total| row_limit < total) {
            self.row_limit = row_limit;
        }
    }

    /// Take the next page, observing `cancel` before every row and before
    /// committing the page. `None` means the call was cancelled: the page was
    /// not built and the cursor did not advance.
    pub fn try_take_page(&mut self, max_rows: u32, cancel: &CancelFlag) -> Option<DataPage> {
        if self.released || self.exhausted {
            return Some(DataPage::default());
        }
        let mut size = PagePolicy::page_size(max_rows);
        if self.row_limit > 0 {
            if self.next >= self.row_limit {
                self.exhausted = true;
                if !self.static_mode {
                    self.release();
                }
                return Some(DataPage::default());
            }
            size = size.min(self.row_limit - self.next);
        }
        let page = self.provider.fetch_page(self.next, size, cancel)?;
        self.next = self.next.saturating_add(page.rows.len());
        let has_more = page.has_more && (self.row_limit == 0 || self.next < self.row_limit);
        let page = DataPage { has_more, ..page };
        self.buffered = page.clone();
        if !has_more {
            self.exhausted = true;
            if !self.static_mode {
                self.release();
            }
        }
        Some(page)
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
        self.static_mode = true;
        if self.released {
            return Some(DataPage {
                first_row: if start_row > 0 { start_row } else { 0 },
                row_count,
                ..Default::default()
            });
        }
        let mut size = PagePolicy::page_size(max_rows);
        let start = if start_row == 0 {
            self.next
        } else {
            usize::try_from(start_row - 1).unwrap_or(usize::MAX)
        };
        if self.row_limit > 0 {
            if start >= self.row_limit {
                return Some(DataPage {
                    first_row: if start_row > 0 { start_row } else { 0 },
                    row_count,
                    ..Default::default()
                });
            }
            size = size.min(self.row_limit - start);
        }
        let page = self.provider.fetch_page(start, size, cancel)?;
        self.next = start.saturating_add(page.rows.len());
        let first_row = if start_row > 0 {
            start_row
        } else if page.rows.is_empty() {
            0
        } else {
            (start + 1) as u64
        };
        let has_more = !page.rows.is_empty() && first_row + page.rows.len() as u64 - 1 < row_count;
        let result = DataPage {
            rows: page.rows,
            has_more,
            first_row,
            row_count,
        };
        self.buffered = result.clone();
        Some(result)
    }

    /// The snapshot's total row count.
    pub fn row_count(&self) -> usize {
        let Some(total) = self.total.or_else(|| self.provider.row_count()) else {
            return 0;
        };
        if self.row_limit > 0 {
            total.min(self.row_limit)
        } else {
            total
        }
    }

    /// Release the provider exactly once.
    pub fn release(&mut self) {
        if self.released {
            return;
        }
        self.released = true;
        self.buffered = DataPage::default();
        self.provider.release();
    }
}

impl Drop for RowCursor {
    fn drop(&mut self) {
        self.release();
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::{PageProvider, RowCursor};
    use crate::model::{CancelCheck, CancelFlag, DataCell, DataPage, DataRow, PagePolicy};

    #[derive(Debug)]
    struct CountingCancel {
        checks: AtomicUsize,
        trip_at: usize,
    }

    impl CountingCancel {
        fn new(trip_at: usize) -> Self {
            Self {
                checks: AtomicUsize::new(0),
                trip_at,
            }
        }
    }

    impl CancelCheck for CountingCancel {
        fn is_cancelled(&self) -> bool {
            self.checks.fetch_add(1, Ordering::SeqCst) + 1 >= self.trip_at
        }
    }

    #[derive(Debug)]
    struct CountingProvider {
        rows: Vec<DataRow>,
        page_requests: Arc<AtomicUsize>,
        releases: Arc<AtomicUsize>,
    }

    impl CountingProvider {
        fn new(rows: Vec<DataRow>) -> (Self, Arc<AtomicUsize>, Arc<AtomicUsize>) {
            let page_requests = Arc::new(AtomicUsize::new(0));
            let releases = Arc::new(AtomicUsize::new(0));
            (
                Self {
                    rows,
                    page_requests: Arc::clone(&page_requests),
                    releases: Arc::clone(&releases),
                },
                page_requests,
                releases,
            )
        }
    }

    impl PageProvider for CountingProvider {
        fn row_count(&self) -> Option<usize> {
            Some(self.rows.len())
        }

        fn fetch_page(
            &mut self,
            start: usize,
            size: usize,
            cancel: &CancelFlag,
        ) -> Option<DataPage> {
            self.page_requests.fetch_add(1, Ordering::SeqCst);
            let end = (start + size).min(self.rows.len());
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
            Some(DataPage {
                rows,
                has_more: end < self.rows.len(),
                ..Default::default()
            })
        }

        fn release(&mut self) {
            self.releases.fetch_add(1, Ordering::SeqCst);
        }
    }

    fn six_rows() -> Vec<DataRow> {
        (1..=6)
            .map(|number| DataRow::new(vec![DataCell::integer(number)]))
            .collect()
    }

    #[test]
    fn cursor_pages_with_at_most_one_page_buffered() {
        let (provider, page_requests, _) = CountingProvider::new(six_rows());
        let mut cursor = RowCursor::new(Box::new(provider));
        let cancel = CancelFlag::default();
        let mut pages = Vec::new();
        loop {
            let page = cursor.try_take_page(0, &cancel).expect("not cancelled");
            assert!(cursor.buffered_rows() <= PagePolicy::page_size(0));
            let has_more = page.has_more;
            pages.push(page.rows);
            if !has_more {
                break;
            }
        }
        let expected = six_rows();
        assert_eq!(
            pages,
            vec![
                expected[0..2].to_vec(),
                expected[2..4].to_vec(),
                expected[4..6].to_vec(),
            ]
        );
        assert_eq!(page_requests.load(Ordering::SeqCst), 3);
    }

    #[test]
    fn cursor_releases_the_provider_on_exhaustion_and_release() {
        let (provider, _, releases) = CountingProvider::new(six_rows());
        let mut cursor = RowCursor::new(Box::new(provider));
        let cancel = CancelFlag::default();
        loop {
            let page = cursor.try_take_page(0, &cancel).expect("not cancelled");
            if !page.has_more {
                break;
            }
        }
        assert_eq!(releases.load(Ordering::SeqCst), 1);
        cursor.release();
        assert_eq!(releases.load(Ordering::SeqCst), 1);
        drop(cursor);
        assert_eq!(releases.load(Ordering::SeqCst), 1);

        let (provider, _, releases) = CountingProvider::new(six_rows());
        let mut cursor = RowCursor::new(Box::new(provider));
        let _ = cursor.try_take_page(0, &cancel).expect("not cancelled");
        cursor.release();
        assert_eq!(releases.load(Ordering::SeqCst), 1);
        cursor.release();
        assert_eq!(releases.load(Ordering::SeqCst), 1);
        drop(cursor);
        assert_eq!(releases.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn row_limit_exhaustion_releases_the_provider() {
        let (provider, page_requests, releases) = CountingProvider::new(six_rows());
        let mut cursor = RowCursor::new(Box::new(provider));
        let cancel = CancelFlag::default();
        let first = cursor.try_take_page(0, &cancel).expect("not cancelled");
        assert_eq!(first.rows.len(), 2);
        assert_eq!(releases.load(Ordering::SeqCst), 0);

        cursor.truncate(1);
        let page = cursor.try_take_page(0, &cancel).expect("not cancelled");
        assert!(page.rows.is_empty());
        assert!(!page.has_more);
        assert_eq!(releases.load(Ordering::SeqCst), 1);
        assert_eq!(page_requests.load(Ordering::SeqCst), 1);

        let again = cursor.try_take_page(0, &cancel).expect("not cancelled");
        assert!(again.rows.is_empty());
        assert_eq!(releases.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn cancelled_fetch_leaves_the_cursor_unchanged() {
        let expected = six_rows();
        for trip_at in 1..=3 {
            let (provider, _, _) = CountingProvider::new(expected.clone());
            let mut cursor = RowCursor::new(Box::new(provider));
            let first = cursor
                .try_take_page(0, &CancelFlag::default())
                .expect("not cancelled");
            assert_eq!(first.rows, expected[0..2].to_vec());
            assert_eq!(cursor.buffered_rows(), 2);

            let cancel = CancelFlag::new(Arc::new(CountingCancel::new(trip_at)));
            assert!(cursor.try_take_page(0, &cancel).is_none());
            assert_eq!(cursor.buffered_rows(), 2);

            let retried = cursor
                .try_take_page(0, &CancelFlag::default())
                .expect("not cancelled");
            assert_eq!(retried.rows, expected[2..4].to_vec());
            assert!(retried.has_more);
            let last = cursor
                .try_take_page(0, &CancelFlag::default())
                .expect("not cancelled");
            assert_eq!(last.rows, expected[4..6].to_vec());
            assert!(!last.has_more);
        }
    }
}
