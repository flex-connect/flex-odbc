//! Cursor type and bookmark mode shared by attributes, descriptors, and the
//! result set.

/// The cursor type snapshotted when the cursor opens (ADR 0010 decision 2).
///
/// A static cursor's sidecar snapshot reports `row_count`/`first_row`, so the
/// host tracks the snapshot's last row and requests position-addressed pages.
/// A forward-only cursor keeps the sequential page model.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CursorType {
    ForwardOnly,
    Static,
}

/// The effective `SQL_ATTR_USE_BOOKMARKS` mode, snapshotted when the cursor
/// opens (ADR 0010 decision 12). A static snapshot's bookmark is the row's
/// 1-based position; the variable form is 8 bytes little-endian and the fixed
/// form its low 4 bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BookmarkMode {
    Off,
    Fixed,
    Variable,
}
