/// Rows per page unless the caller asks for a smaller non-zero page.
///
/// The 2-row cap is intentional: it is a conformance fixture choice so small
/// result sets exercise paging (multiple `has_more` pages) in the sample
/// sidecar. It is not a wire default; the host and protocol page size is 500
/// (`PAGE_SIZE` in `sdk/src/odbc_types.rs`, re-exported by `sdk/src/odbc/mod.rs`).
/// Raise it only if the sample stops being used as a paging fixture.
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
