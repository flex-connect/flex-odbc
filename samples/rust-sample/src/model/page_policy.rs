/// Rows per page unless the caller asks for a smaller non-zero page.
///
/// The 2-row cap is a conformance fixture choice, not a performance default:
/// it keeps result sets small so paging (`has_more` / `fetch`) is exercised
/// on every query. See `docs/performance/agreed-findings.md:38`.
pub const PAGE_ROWS: usize = 2;

#[derive(Debug, Clone, Copy, Default)]
pub struct PagePolicy;

impl PagePolicy {
    pub fn page_size(max_rows: u32) -> usize {
        if max_rows != 0 && (max_rows as usize) < PAGE_ROWS {
            max_rows as usize
        } else {
            PAGE_ROWS
        }
    }
}
