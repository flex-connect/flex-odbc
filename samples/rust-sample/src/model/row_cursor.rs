use std::fmt;

use crate::model::{CancelFlag, DataPage, DataRow, PagePolicy};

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
    buffered_rows: usize,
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
            buffered_rows: 0,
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
        self.buffered_rows
    }

    /// Truncate the result to a `SQL_ATTR_MAX_ROWS` limit.
    pub fn truncate(&mut self, row_limit: usize) {
        if row_limit > 0 && self.total.is_none_or(|total| row_limit < total) {
            self.row_limit = row_limit;
        }
    }

    /// Take the next page, observing `cancel` before every row and before
    /// committing the page. The page stops at the row bound or at `max_bytes`
    /// encoded `Page` bytes, whichever comes first; `max_bytes = 0` disables
    /// the byte stop. `row_len` returns one row's encoded length for a 1-based
    /// bookmark (0 = none). `None` means the call was cancelled: the page was
    /// not built and the cursor did not advance.
    pub fn try_take_page<F>(
        &mut self,
        max_rows: u32,
        max_bytes: u32,
        row_len: &F,
        cancel: &CancelFlag,
    ) -> Option<DataPage>
    where
        F: Fn(&DataRow, u64) -> usize,
    {
        if self.released || self.exhausted {
            return Some(DataPage::default());
        }
        let mut size = PagePolicy::page_size(max_rows);
        let row_limit = self.row_limit;
        if row_limit > 0 {
            if self.next >= row_limit {
                self.exhausted = true;
                if !self.static_mode {
                    self.release();
                }
                return Some(DataPage::default());
            }
            size = size.min(row_limit - self.next);
        }
        let start = self.next;
        let fetched = self.provider.fetch_page(start, size, cancel)?;
        let provider_has_more = fetched.has_more;
        let total_rows = fetched.rows.len();
        let kept = if max_bytes == 0 {
            total_rows
        } else {
            trim_rows(
                &fetched.rows,
                max_bytes,
                fetched.first_row,
                fetched.row_count,
                row_len,
                |kept_count| {
                    let more_in_source = kept_count < total_rows || provider_has_more;
                    more_in_source && (row_limit == 0 || start + kept_count < row_limit)
                },
            )
        };
        let mut rows = fetched.rows;
        rows.truncate(kept);
        self.next = start.saturating_add(rows.len());
        let has_more =
            (kept < total_rows || provider_has_more) && (row_limit == 0 || self.next < row_limit);
        let page = DataPage {
            rows,
            has_more,
            first_row: fetched.first_row,
            row_count: fetched.row_count,
        };
        self.buffered_rows = page.rows.len();
        if !has_more {
            self.exhausted = true;
            if !self.static_mode {
                self.release();
            }
        }
        Some(page)
    }

    /// Take the page starting at a 1-based absolute row, observing `cancel`
    /// before every row and before committing the page. The page stops at the
    /// row bound or at `max_bytes` encoded `Page` bytes, whichever comes first;
    /// `max_bytes = 0` disables the byte stop. `row_len` returns one row's
    /// encoded length for a 1-based bookmark (0 = none). `None` means the call
    /// was cancelled: the page was not built and the cursor did not advance.
    pub fn try_take_static_page<F>(
        &mut self,
        max_rows: u32,
        max_bytes: u32,
        start_row: u64,
        row_count: u64,
        row_len: &F,
        cancel: &CancelFlag,
    ) -> Option<DataPage>
    where
        F: Fn(&DataRow, u64) -> usize,
    {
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
        let row_limit = self.row_limit;
        if row_limit > 0 {
            if start >= row_limit {
                return Some(DataPage {
                    first_row: if start_row > 0 { start_row } else { 0 },
                    row_count,
                    ..Default::default()
                });
            }
            size = size.min(row_limit - start);
        }
        let fetched = self.provider.fetch_page(start, size, cancel)?;
        let first_row = if start_row > 0 {
            start_row
        } else if fetched.rows.is_empty() {
            0
        } else {
            (start + 1) as u64
        };
        let total_rows = fetched.rows.len();
        let kept = if max_bytes == 0 {
            total_rows
        } else {
            trim_rows(
                &fetched.rows,
                max_bytes,
                first_row,
                row_count,
                row_len,
                |kept_count| first_row + kept_count as u64 - 1 < row_count,
            )
        };
        let mut rows = fetched.rows;
        rows.truncate(kept);
        self.next = start.saturating_add(rows.len());
        let has_more = !rows.is_empty() && first_row + rows.len() as u64 - 1 < row_count;
        let result = DataPage {
            rows,
            has_more,
            first_row,
            row_count,
        };
        self.buffered_rows = result.rows.len();
        Some(result)
    }

    /// Whether the cursor serves a static snapshot (so forward fetches keep
    /// static page framing and bookmarks).
    pub fn is_static(&self) -> bool {
        self.static_mode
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
        self.buffered_rows = 0;
        self.provider.release();
    }
}

/// The number of bytes a varint needs.
fn varint_len(mut value: u64) -> usize {
    let mut len = 1;
    while value >= 0x80 {
        value >>= 7;
        len += 1;
    }
    len
}

/// The encoded length of a `Page` carrying rows of the given encoded lengths.
fn page_len(row_lens: &[usize], has_more: bool, first_row: u64, row_count: u64) -> usize {
    let mut len = 0;
    for &row in row_lens {
        len += 1 + varint_len(row as u64) + row;
    }
    if has_more {
        len += 2;
    }
    if first_row != 0 {
        len += 1 + varint_len(first_row);
    }
    if row_count != 0 {
        len += 1 + varint_len(row_count);
    }
    len
}

/// The number of leading rows that fit one page: the whole row window when
/// `max_bytes` is zero, otherwise at least one row and every row that keeps
/// the encoded `Page` within `max_bytes`. `has_more_for` answers whether rows
/// remain after that many kept rows.
fn trim_rows<F>(
    rows: &[DataRow],
    max_bytes: u32,
    first_row: u64,
    row_count: u64,
    row_len: &F,
    mut has_more_for: impl FnMut(usize) -> bool,
) -> usize
where
    F: Fn(&DataRow, u64) -> usize,
{
    if max_bytes == 0 || rows.is_empty() {
        return rows.len();
    }
    let budget = max_bytes as usize;
    let mut row_lens = Vec::with_capacity(rows.len());
    let mut kept = 0;
    for (index, row) in rows.iter().enumerate() {
        let bookmark = if first_row > 0 {
            first_row + index as u64
        } else {
            0
        };
        row_lens.push(row_len(row, bookmark));
        let has_more = has_more_for(index + 1);
        if page_len(&row_lens, has_more, first_row, row_count) > budget && kept > 0 {
            break;
        }
        kept = index + 1;
    }
    kept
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

    fn unused_row_len(_: &DataRow, _: u64) -> usize {
        0
    }

    #[test]
    fn cursor_pages_with_at_most_one_page_buffered() {
        let (provider, page_requests, _) = CountingProvider::new(six_rows());
        let mut cursor = RowCursor::new(Box::new(provider));
        let cancel = CancelFlag::default();
        let mut pages = Vec::new();
        loop {
            let page = cursor
                .try_take_page(0, 0, &unused_row_len, &cancel)
                .expect("not cancelled");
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
            let page = cursor
                .try_take_page(0, 0, &unused_row_len, &cancel)
                .expect("not cancelled");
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
        let _ = cursor
            .try_take_page(0, 0, &unused_row_len, &cancel)
            .expect("not cancelled");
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
        let first = cursor
            .try_take_page(0, 0, &unused_row_len, &cancel)
            .expect("not cancelled");
        assert_eq!(first.rows.len(), 2);
        assert_eq!(releases.load(Ordering::SeqCst), 0);

        cursor.truncate(1);
        let page = cursor
            .try_take_page(0, 0, &unused_row_len, &cancel)
            .expect("not cancelled");
        assert!(page.rows.is_empty());
        assert!(!page.has_more);
        assert_eq!(releases.load(Ordering::SeqCst), 1);
        assert_eq!(page_requests.load(Ordering::SeqCst), 1);

        let again = cursor
            .try_take_page(0, 0, &unused_row_len, &cancel)
            .expect("not cancelled");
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
                .try_take_page(0, 0, &unused_row_len, &CancelFlag::default())
                .expect("not cancelled");
            assert_eq!(first.rows, expected[0..2].to_vec());
            assert_eq!(cursor.buffered_rows(), 2);

            let cancel = CancelFlag::new(Arc::new(CountingCancel::new(trip_at)));
            assert!(
                cursor
                    .try_take_page(0, 0, &unused_row_len, &cancel)
                    .is_none()
            );
            assert_eq!(cursor.buffered_rows(), 2);

            let retried = cursor
                .try_take_page(0, 0, &unused_row_len, &CancelFlag::default())
                .expect("not cancelled");
            assert_eq!(retried.rows, expected[2..4].to_vec());
            assert!(retried.has_more);
            let last = cursor
                .try_take_page(0, 0, &unused_row_len, &CancelFlag::default())
                .expect("not cancelled");
            assert_eq!(last.rows, expected[4..6].to_vec());
            assert!(!last.has_more);
        }
    }
}
