/// Rows per page unless the caller asks for a smaller non-zero page.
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
