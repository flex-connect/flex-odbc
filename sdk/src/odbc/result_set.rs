//! Result-set state: the result metadata, the cursor over the buffered page,
//! and the `SQLGetData` state machine.
//!
//! The generated protobuf payloads (`Result`, `Page`, `Row`, `Cell`, `Column`)
//! are the transport shape, so the result set owns them directly and adds the
//! cursor behavior on top.

use std::borrow::Cow;
use std::collections::HashSet;
use std::sync::Arc;

use flex_odbc_proto::{Page, Result as ResultMeta, Row};

use crate::odbc::SQLSMALLINT;
use crate::odbc::convert::TargetData;
use crate::odbc::convert::interval::IntervalPrecision;
use crate::odbc::convert::text::ansi_part_boundary;
use crate::odbc::convert::to_c::convert_with_interval_precision;
use crate::odbc::convert::types::{
    CType, SQL_BINARY, SQL_CHAR, SQL_LONGVARBINARY, SQL_LONGVARCHAR, SQL_VARBINARY, SQL_VARCHAR,
    SQL_WCHAR, SQL_WLONGVARCHAR, SQL_WVARCHAR,
};
use crate::odbc::convert::{
    Conversion, SQL_STATE_FRACTIONAL_TRUNCATION, SqlValueRef, convert, value_from_cell,
};
use crate::odbc::descriptor::{ColumnBinding, Descriptor};
use crate::odbc::diag::{DiagSink, Severity, SqlState};
use crate::odbc::domain;
use crate::odbc::*;
use crate::platform::{encode_ansi, is_ansi_lead_byte};

/// The progress of a `SQLGetData` read on the current row. A read is keyed by
/// the column and the C target type, so changing either starts over.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadState {
    /// The 0-based column being read.
    pub column: usize,
    /// The C target type the application requested.
    pub target_type: SQLSMALLINT,
    /// Bytes of the encoded target already returned.
    pub offset: usize,
    /// All data for the column was returned; the next read is `SQL_NO_DATA`.
    pub consumed: bool,
    /// The whole encoded value for a character target (ANSI bytes for
    /// `SQL_C_CHAR`, UTF-16LE for `SQL_C_WCHAR`), so a continuation slices it
    /// instead of decoding and re-encoding the value. `None` for a fixed,
    /// binary, or NULL read.
    pub encoded: Option<Vec<u8>>,
    /// The conversion warning (`01S07`) the cached value was produced with.
    pub warning: Option<&'static str>,
    /// The `BufferLength` the whole-part conversion was validated at; a
    /// length-sensitive continuation with a different length re-runs the
    /// conversion.
    pub validated_buffer_length: SQLLEN,
    /// The cached encoding does not depend on `BufferLength`, so a continuation
    /// at a changed length slices it without re-decoding. True for a character
    /// source (a text or binary value rendered as text); false for the
    /// length-sensitive whole-part categories (numeric, bit, temporal, GUID).
    pub length_independent: bool,
    /// The cached value's unit width in bytes: 1 for ANSI, 2 for UTF-16LE.
    pub unit: usize,
    /// The `SQL_ATTR_MAX_LENGTH` cap selected on the first read of this
    /// column, when the source is character or binary. `None` means the
    /// source is not capped; `Some(0)` means the first read was uncapped.
    pub source_cap: Option<usize>,
}

impl ReadState {
    /// A fresh, unconsumed read state for `column` and `target_type` with no
    /// cached value.
    fn new(column: usize, target_type: SQLSMALLINT) -> Self {
        Self {
            column,
            target_type,
            offset: 0,
            consumed: false,
            encoded: None,
            warning: None,
            validated_buffer_length: 0,
            length_independent: false,
            unit: 0,
            source_cap: None,
        }
    }
}

/// Whether `type_code` names a character (`Some(true)`) or binary
/// (`Some(false)`) source column that `SQL_ATTR_MAX_LENGTH` truncates.
fn max_length_source_kind(type_code: i32) -> Option<bool> {
    let code = i16::try_from(type_code).ok()?;
    match code {
        SQL_CHAR | SQL_VARCHAR | SQL_LONGVARCHAR | SQL_WCHAR | SQL_WVARCHAR | SQL_WLONGVARCHAR => {
            Some(true)
        }
        SQL_BINARY | SQL_VARBINARY | SQL_LONGVARBINARY => Some(false),
        _ => None,
    }
}

/// The effective source cap for one read: the first read's recorded cap is
/// reused for later target changes, otherwise the current attribute applies.
fn source_cap_for(
    read_state: Option<&ReadState>,
    column: usize,
    type_code: i32,
    max_length: usize,
) -> Option<usize> {
    max_length_source_kind(type_code)?;
    let prior_cap = read_state
        .filter(|state| state.column == column)
        .and_then(|state| state.source_cap);
    Some(prior_cap.unwrap_or(max_length))
}

/// Apply a `SQL_ATTR_MAX_LENGTH` source-byte cap before conversion. Returns
/// the possibly truncated value and the cap when truncation happened.
fn apply_max_length<'a>(
    value: SqlValueRef<'a>,
    type_code: i32,
    max_length: usize,
) -> (SqlValueRef<'a>, Option<usize>) {
    if max_length == 0 {
        return (value, None);
    }
    match (max_length_source_kind(type_code), value) {
        (Some(true), SqlValueRef::Text(text)) => {
            if text.len() <= max_length {
                return (SqlValueRef::Text(text), None);
            }
            let mut end = max_length;
            while end > 0 && !text.is_char_boundary(end) {
                end -= 1;
            }
            let truncated = match text {
                Cow::Borrowed(text) => Cow::Borrowed(&text[..end]),
                Cow::Owned(text) => Cow::Owned(text[..end].to_owned()),
            };
            (SqlValueRef::Text(truncated), Some(max_length))
        }
        (Some(false), SqlValueRef::Binary(bytes)) => {
            if bytes.len() <= max_length {
                return (SqlValueRef::Binary(bytes), None);
            }
            let truncated = match bytes {
                Cow::Borrowed(bytes) => Cow::Borrowed(&bytes[..max_length]),
                Cow::Owned(mut bytes) => {
                    bytes.truncate(max_length);
                    Cow::Owned(bytes)
                }
            };
            (SqlValueRef::Binary(truncated), Some(max_length))
        }
        (_, value) => (value, None),
    }
}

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

/// The cursor's current rowset position (ADR 0010 decision 4).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RowsetPosition {
    /// Before the first rowset (the position when a cursor opens).
    BeforeStart,
    /// The current rowset starts at this 1-based row.
    At(usize),
    /// Past the end of the result set.
    AfterEnd,
}

/// Which fetch entrypoint family positioned the cursor (ADR 0010 decisions 4
/// and 7). `SQLFetch` and `SQLFetchScroll` may be mixed; `SQLExtendedFetch`
/// may not be mixed with either until the cursor is closed again.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FetchMode {
    /// No fetch has positioned this cursor.
    None,
    /// `SQLFetch` or `SQLFetchScroll`.
    Standard,
    /// `SQLExtendedFetch`.
    Extended,
}

/// A `SQLFetchScroll` orientation with its offset.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FetchOrientation {
    Next,
    Prior,
    First,
    Last,
    Absolute(SQLLEN),
    Relative(SQLLEN),
    /// `SQL_FETCH_BOOKMARK`: a 1-based snapshot row plus the call's offset.
    /// Valid only with a static cursor and bookmarks on.
    Bookmark {
        bookmark: u64,
        offset: i64,
    },
}

/// Where the reference's positioning rules place the new rowset.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OrientationOutcome {
    /// The rowset starts at this row; `overlap_start` asks for `01S06`.
    Start {
        start: usize,
        overlap_start: bool,
    },
    BeforeStart,
    AfterEnd,
}

/// Apply the reference's `SQLFetchScroll` positioning rules (ADR 0010
/// decision 4) to the cursor's current state.
///
/// `previous_rowset_size` is the rowset size used by the previous fetch, `R`
/// is the size requested now, and `last_result_row` is the snapshot's last row.
#[allow(clippy::too_many_lines)]
pub fn resolve_orientation(
    orientation: FetchOrientation,
    position: RowsetPosition,
    previous_rowset_size: usize,
    rowset_size: usize,
    last_result_row: usize,
) -> OrientationOutcome {
    let last = last_result_row as i64;
    let size = rowset_size as i64;
    match orientation {
        FetchOrientation::Next => match position {
            RowsetPosition::BeforeStart => OrientationOutcome::Start {
                start: 1,
                overlap_start: false,
            },
            RowsetPosition::At(current) => {
                let next = current as i64 + previous_rowset_size as i64;
                if next <= last {
                    OrientationOutcome::Start {
                        start: next as usize,
                        overlap_start: false,
                    }
                } else {
                    OrientationOutcome::AfterEnd
                }
            }
            RowsetPosition::AfterEnd => OrientationOutcome::AfterEnd,
        },
        FetchOrientation::Prior => match position {
            RowsetPosition::BeforeStart => OrientationOutcome::BeforeStart,
            RowsetPosition::At(current) => {
                let current = current as i64;
                if current == 1 {
                    OrientationOutcome::BeforeStart
                } else if current <= size {
                    OrientationOutcome::Start {
                        start: 1,
                        overlap_start: true,
                    }
                } else {
                    OrientationOutcome::Start {
                        start: (current - size) as usize,
                        overlap_start: false,
                    }
                }
            }
            RowsetPosition::AfterEnd => {
                if last < size {
                    OrientationOutcome::Start {
                        start: 1,
                        overlap_start: true,
                    }
                } else {
                    OrientationOutcome::Start {
                        start: (last - size + 1) as usize,
                        overlap_start: false,
                    }
                }
            }
        },
        FetchOrientation::Relative(offset) => {
            let offset = offset as i64;
            match position {
                RowsetPosition::BeforeStart => {
                    if offset > 0 {
                        resolve_absolute(offset, size, last)
                    } else {
                        OrientationOutcome::BeforeStart
                    }
                }
                RowsetPosition::AfterEnd => {
                    if offset < 0 {
                        resolve_absolute(offset, size, last)
                    } else {
                        OrientationOutcome::AfterEnd
                    }
                }
                RowsetPosition::At(current) => {
                    let current = current as i64;
                    if current == 1 && offset < 0 {
                        return OrientationOutcome::BeforeStart;
                    }
                    let target = current + offset;
                    if target < 1 {
                        if offset.abs() > size {
                            OrientationOutcome::BeforeStart
                        } else {
                            OrientationOutcome::Start {
                                start: 1,
                                overlap_start: true,
                            }
                        }
                    } else if target <= last {
                        OrientationOutcome::Start {
                            start: target as usize,
                            overlap_start: false,
                        }
                    } else {
                        OrientationOutcome::AfterEnd
                    }
                }
            }
        }
        FetchOrientation::Absolute(offset) => resolve_absolute(offset as i64, size, last),
        FetchOrientation::First => OrientationOutcome::Start {
            start: 1,
            overlap_start: false,
        },
        FetchOrientation::Last => OrientationOutcome::Start {
            start: if size <= last {
                (last - size + 1) as usize
            } else {
                1
            },
            overlap_start: false,
        },
        FetchOrientation::Bookmark { bookmark, offset } => {
            // The new rowset starts at the bookmark row plus the call's
            // offset. A target before the first row is the start of the
            // result; there is no `01S06` overlap warning for a bookmark.
            let target = i64::try_from(bookmark)
                .unwrap_or(i64::MAX)
                .saturating_add(offset);
            if target < 1 {
                OrientationOutcome::BeforeStart
            } else if target <= last {
                OrientationOutcome::Start {
                    start: target as usize,
                    overlap_start: false,
                }
            } else {
                OrientationOutcome::AfterEnd
            }
        }
    }
}

fn resolve_absolute(offset: i64, size: i64, last: i64) -> OrientationOutcome {
    if offset < 0 {
        let magnitude = offset.abs();
        if magnitude <= last {
            OrientationOutcome::Start {
                start: (last + offset + 1) as usize,
                overlap_start: false,
            }
        } else if magnitude > size {
            OrientationOutcome::BeforeStart
        } else {
            OrientationOutcome::Start {
                start: 1,
                overlap_start: true,
            }
        }
    } else if offset == 0 {
        OrientationOutcome::BeforeStart
    } else if offset <= last {
        OrientationOutcome::Start {
            start: offset as usize,
            overlap_start: false,
        }
    } else {
        OrientationOutcome::AfterEnd
    }
}

/// A malformed static-snapshot page: the sidecar's `row_count`, `first_row`,
/// or `has_more` contradict the rows it returned.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PageError {
    pub message: String,
}

impl PageError {
    fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }
}

/// The position of the cursor within the current page.
pub struct Cursor {
    /// The page the cursor is positioned in.
    page: Page,
    /// Number of rows already returned from `page`.
    next_row: usize,
    /// No more rows can be returned from this result set.
    exhausted: bool,
    /// The `SQL_ATTR_MAX_ROWS` limit; `None` means unlimited.
    limit: Option<usize>,
    /// Rows returned for this result set, for the `SQL_ATTR_MAX_ROWS` limit and
    /// the next rowset's start.
    delivered: usize,
    /// The partial `SQLGetData` read for the current row, if any.
    read_state: Option<ReadState>,
    /// The 1-based absolute row number of the current page's first row; 0 when
    /// the sidecar did not report it (forward-only).
    first_row: usize,
    /// The static snapshot's total row count, clamped to the row limit; 0 when
    /// unknown (forward-only).
    last_result_row: usize,
    /// The current row's data. After a block fetch this is the first row of the
    /// new rowset, which may have come from an earlier page than `page`.
    current: Option<Arc<Row>>,
    /// The 1-based number of the current row, or 0 before the first row. It is
    /// kept after the end so `advance`-level tests can read the last number;
    /// [`Self::current_row`] is `None` once the cursor is past the end.
    current_number: usize,
    /// The positioned rowset for scrollable fetches (ADR 0010 decision 4).
    position: RowsetPosition,
    /// The rowset size used by the previous fetch, for the NEXT rule.
    previous_rowset_size: usize,
    /// Whether the current row is valid for `SQL_ATTR_ROW_NUMBER`: it was
    /// fetched and has not been deleted.
    current_valid: bool,
    /// Absolute row numbers deleted through `SQLSetPos`.
    deleted_rows: HashSet<usize>,
    /// Absolute row numbers updated through `SQLSetPos` and not since
    /// refreshed or deleted.
    updated_rows: HashSet<usize>,
}

/// Outcome of advancing the cursor without a sidecar round-trip.
#[derive(Debug, PartialEq, Eq)]
pub enum CursorStep {
    /// A row was consumed; `SQLFetch` returns `SQL_SUCCESS`.
    Row,
    /// The page is consumed and the sidecar reported more rows.
    More,
    /// The result set is exhausted; `SQLFetch` returns `SQL_NO_DATA`.
    NoData,
}

/// Where a rowset step's row data comes from.
#[derive(Debug, PartialEq)]
pub enum RowSource {
    /// A shared row: the rowset's first row, or the current row outside the
    /// buffered page.
    Owned(Arc<Row>),
    /// A 0-based index into the cursor's buffered page, resolved in place by
    /// the FFI without cloning.
    Buffered(usize),
}

/// One step of a rowset fetch: the next row to write, a page request, or the
/// end of the result set.
#[derive(Debug, PartialEq)]
pub enum RowsetStep {
    /// The cursor positioned `row` at 1-based row `number`; the FFI writes it
    /// into the bound buffers at 0-based rowset element `index`.
    Row {
        row: RowSource,
        number: usize,
        index: usize,
    },
    /// The buffered page is consumed and the rowset still needs rows; the FFI
    /// requests the page starting at `start_row` (0 for a forward-only next
    /// page).
    NeedPage { start_row: u64 },
    /// No more rows are available for this rowset.
    Done,
}

impl Cursor {
    pub fn new(page: Page) -> Self {
        Self {
            page,
            next_row: 0,
            exhausted: false,
            limit: None,
            delivered: 0,
            read_state: None,
            first_row: 0,
            last_result_row: 0,
            current: None,
            current_number: 0,
            position: RowsetPosition::BeforeStart,
            previous_rowset_size: 0,
            current_valid: false,
            deleted_rows: HashSet::new(),
            updated_rows: HashSet::new(),
        }
    }

    /// Apply a `SQL_ATTR_MAX_ROWS` limit; 0 means unlimited.
    pub fn set_limit(&mut self, limit: usize) {
        self.limit = (limit > 0).then_some(limit);
    }

    /// The 1-based number of the current row, or 0 before the first row.
    pub fn row_number(&self) -> usize {
        self.current_number
    }

    /// The row the cursor is positioned on, if a fetch has returned one and
    /// the cursor has not run past the result set. After a block fetch this is
    /// the first row of the new rowset.
    pub fn current_row(&self) -> Option<&Row> {
        self.current.as_deref()
    }

    /// Forget the partial `SQLGetData` read for the previous row.
    pub fn reset_read_position(&mut self) {
        self.read_state = None;
    }

    /// Make `row` the current row of a block rowset. The partial `SQLGetData`
    /// read was reset when the rows were consumed.
    pub fn install_rowset_current(&mut self, row: Row, number: usize) {
        self.install_rowset_current_shared(Arc::new(row), number);
    }

    /// Make the shared `row` the current row without another deep clone.
    pub(crate) fn install_rowset_current_shared(&mut self, row: Arc<Row>, number: usize) {
        self.current = Some(row);
        self.current_number = number;
        self.current_valid = !self.deleted_rows.contains(&number);
        self.reset_read_position();
    }

    /// Whether the current row is valid for `SQL_ATTR_ROW_NUMBER`: it was
    /// fetched and has not been deleted.
    pub fn current_is_valid(&self) -> bool {
        self.current.is_some() && self.current_valid
    }

    /// Mark the current row invalid (it could not be fetched).
    pub fn mark_current_invalid(&mut self) {
        self.current_valid = false;
    }

    /// Record that the absolute row was deleted through `SQLSetPos` and
    /// position the cursor on that deleted row. A positioned deleted row
    /// reports `HY109` for `SQLGetData` and `SQL_ATTR_ROW_NUMBER` (ADR 0010
    /// decisions 13 and 15).
    pub fn mark_row_deleted(&mut self, absolute: usize) {
        self.deleted_rows.insert(absolute);
        self.updated_rows.remove(&absolute);
        let row = self.row_at(absolute).unwrap_or(Row {
            cells: Vec::new(),
            bookmark: absolute as u64,
        });
        // `install_rowset_current` derives `current_valid` from `deleted_rows`,
        // so the positioned row is immediately invalid.
        self.install_rowset_current(row, absolute);
    }

    /// The buffered row at `absolute`: the current page's row when the page
    /// covers it, otherwise the current row when it is that row.
    pub fn row_at(&self, absolute: usize) -> Option<Row> {
        if let Some(index) = absolute.checked_sub(self.first_row)
            && let Some(row) = self.page.rows.get(index)
        {
            return Some(row.clone());
        }
        (self.current_number == absolute)
            .then(|| self.current.as_deref().cloned())
            .flatten()
    }

    /// Replace the buffered row at `absolute` with an updated row (an
    /// `SQL_UPDATE` refresh) and make it the current row. Only the buffered
    /// page is updated; the host does not retain rows from earlier pages
    /// (ADR 0010 decision 9).
    pub fn replace_rowset_row(&mut self, row: Row, absolute: usize) {
        if let Some(index) = absolute.checked_sub(self.first_row)
            && let Some(slot) = self.page.rows.get_mut(index)
        {
            *slot = row.clone();
        }
        self.install_rowset_current(row, absolute);
    }

    /// Replace buffered cells for `absolute` without changing the cursor's
    /// current row number, position, or validity (ADR 0040 multirow
    /// `SQLSetPos`). A matching current row keeps its position.
    pub fn merge_rowset_row_in_place(&mut self, row: Row, absolute: usize) {
        if let Some(index) = absolute.checked_sub(self.first_row)
            && let Some(slot) = self.page.rows.get_mut(index)
        {
            *slot = row.clone();
        }
        if self.current_number == absolute && self.current.is_some() {
            self.current = Some(Arc::new(row));
        }
    }

    /// Whether the current row was tombstoned by a multirow delete.
    pub fn current_deleted(&self) -> bool {
        self.current.is_some() && self.deleted_rows.contains(&self.current_number)
    }

    /// Tombstone `absolute` without repositioning or changing the current row
    /// number (ADR 0040 multirow `SQLSetPos` delete). `SQL_ATTR_ROW_NUMBER`
    /// stays unchanged; a later `SQLGetData` on a deleted current row still
    /// reports `HY109`.
    pub fn mark_row_deleted_in_place(&mut self, absolute: usize) {
        self.deleted_rows.insert(absolute);
        self.updated_rows.remove(&absolute);
    }

    /// Record that the absolute row was updated through `SQLSetPos`.
    pub fn mark_row_updated(&mut self, absolute: usize) {
        if !self.deleted_rows.contains(&absolute) {
            self.updated_rows.insert(absolute);
        }
    }

    /// Clear an own-updated mark (a successful `SQL_REFRESH`).
    pub fn clear_row_updated(&mut self, absolute: usize) {
        self.updated_rows.remove(&absolute);
    }

    /// Whether the absolute row was deleted through the cursor's own
    /// `SQLSetPos(SQL_DELETE)`.
    pub fn row_is_deleted(&self, absolute: usize) -> bool {
        self.deleted_rows.contains(&absolute)
    }

    /// Whether the absolute row was updated through the cursor's own
    /// `SQLSetPos(SQL_UPDATE)` and not since refreshed or deleted.
    pub fn row_is_updated(&self, absolute: usize) -> bool {
        self.updated_rows.contains(&absolute)
    }

    /// The cursor's positioned rowset (ADR 0010 decision 4).
    pub fn position(&self) -> RowsetPosition {
        self.position
    }

    /// Record the positioned rowset after a fetch or a before-start/after-end
    /// result.
    pub fn set_position(&mut self, position: RowsetPosition) {
        self.position = position;
    }

    /// The rowset size used by the previous fetch, for the NEXT rule.
    pub fn previous_rowset_size(&self) -> usize {
        self.previous_rowset_size
    }

    /// Record the rowset size a successful fetch just used.
    pub fn set_previous_rowset_size(&mut self, size: usize) {
        self.previous_rowset_size = size;
    }

    /// Clear the positioned row (before start or after end).
    pub fn clear_current(&mut self) {
        self.current = None;
        self.current_valid = false;
    }

    /// Take the row at `absolute_number` from the installed page.
    ///
    /// Unlike [`Self::advance`], this does not maintain the forward-only
    /// `delivered` count or evaluate the `SQL_ATTR_MAX_ROWS` limit; a static
    /// snapshot was already clamped to the limit and the caller stops at
    /// `last_result_row`. The page is addressed by absolute row, so a page that
    /// starts at row 1 (a host-built catalog) still answers `SQL_FETCH_ABSOLUTE`
    /// and `SQL_FETCH_LAST`.
    pub fn take_positioned_row(&mut self, absolute_number: usize) -> Option<Arc<Row>> {
        if self.exhausted {
            return None;
        }
        let row = if let Some(index) = absolute_number.checked_sub(self.first_row)
            && let Some(row) = self.page.rows.get(index)
        {
            self.next_row = index + 1;
            Arc::new(row.clone())
        } else if self.current_number == absolute_number {
            Arc::clone(self.current.as_ref()?)
        } else {
            return None;
        };
        self.current = Some(Arc::clone(&row));
        self.current_number = absolute_number;
        self.current_valid = !self.deleted_rows.contains(&absolute_number);
        self.reset_read_position();
        Some(row)
    }

    /// Mark the cursor past the end of the result set. The last delivered row
    /// number is kept for the cursor-level tests; no current row is positioned.
    /// The buffered page's rows and any partial `SQLGetData` read are released,
    /// while the page's position metadata stays for the row-number report.
    fn finish(&mut self) {
        self.exhausted = true;
        self.current = None;
        self.current_valid = false;
        self.page.rows.clear();
        self.page.rows.shrink_to_fit();
        self.read_state = None;
    }

    /// Release the consumed row buffer of a forward-only page before its
    /// continuation is requested, so the old rows do not stay allocated across
    /// the sidecar round trip. The page's position metadata and `has_more`, the
    /// current row, the row count, and any partial `SQLGetData` read state are
    /// kept.
    pub fn release_consumed_page(&mut self) {
        self.page.rows.clear();
        self.page.rows.shrink_to_fit();
    }

    /// Advance within the buffered page, making the consumed row current.
    pub fn advance(&mut self) -> CursorStep {
        if self.exhausted {
            return CursorStep::NoData;
        }
        if self.limit.is_some_and(|limit| self.delivered >= limit) {
            self.finish();
            return CursorStep::NoData;
        }
        if self.next_row < self.page.rows.len() {
            // A forward-only row is consumed once and never addressed again, so
            // take it out of the page instead of cloning it.
            let row = std::mem::take(&mut self.page.rows[self.next_row]);
            self.next_row += 1;
            self.delivered += 1;
            self.current = Some(Arc::new(row));
            self.current_number = self.delivered;
            self.current_valid = !self.deleted_rows.contains(&self.current_number);
            self.reset_read_position();
            return CursorStep::Row;
        }
        if self.page.has_more {
            return CursorStep::More;
        }
        self.finish();
        CursorStep::NoData
    }

    /// Replace the buffered page with one returned by the sidecar without
    /// consuming a row; a block fetch consumes rows itself. Returns whether the
    /// new page has a row.
    pub fn load_page(&mut self, page: Page) -> bool {
        self.install_page(page, 0, 0)
    }

    /// Replace the buffered page with one a static cursor requested at
    /// `requested_start` (1-based). The reply is validated against the ADR's
    /// snapshot rules; a malformed page is [`PageError`] and leaves the cursor
    /// unchanged.
    pub fn load_page_at(&mut self, page: Page, requested_start: usize) -> Result<bool, PageError> {
        validate_static_page(&page, Some(requested_start))?;
        let first_row = usize::try_from(page.first_row).unwrap_or(usize::MAX);
        let last_result_row = static_row_count(&page, self.limit.unwrap_or(0));
        Ok(self.install_static_page(page, first_row, last_result_row))
    }

    /// Install a static snapshot page without the forward-only `delivered`
    /// limit accounting: the snapshot row count was already clamped to the
    /// limit, so the page is trimmed to `last_result_row` instead.
    fn install_static_page(
        &mut self,
        mut page: Page,
        first_row: usize,
        last_result_row: usize,
    ) -> bool {
        if !page.rows.is_empty() {
            let allowed = last_result_row.saturating_sub(first_row) + 1;
            if page.rows.len() > allowed {
                page.rows.truncate(allowed);
                page.has_more = false;
            }
        }
        self.page = page;
        self.next_row = 0;
        self.exhausted = false;
        self.first_row = first_row;
        self.last_result_row = last_result_row;
        self.reset_read_position();
        let has_rows = !self.page.rows.is_empty();
        if !has_rows {
            self.exhausted = true;
            self.current = None;
            self.current_valid = false;
        }
        has_rows
    }

    /// Install a page and reset the per-page cursor state.
    fn install_page(&mut self, mut page: Page, first_row: usize, last_result_row: usize) -> bool {
        if let Some(limit) = self.limit {
            let remaining = limit.saturating_sub(self.delivered);
            if page.rows.len() > remaining {
                page.rows.truncate(remaining);
                page.has_more = false;
            }
        }
        self.page = page;
        self.next_row = 0;
        self.exhausted = false;
        self.first_row = first_row;
        self.last_result_row = last_result_row;
        self.reset_read_position();
        let has_rows = !self.page.rows.is_empty();
        if !has_rows {
            // An empty page ends the result set (even when `has_more` is set,
            // which a malformed sidecar could report): no row stays current,
            // and later fetches answer `SQL_NO_DATA` without another request.
            self.exhausted = true;
            self.current = None;
            self.current_valid = false;
        }
        has_rows
    }

    /// The 1-based absolute row a static cursor's next page starts at.
    pub fn next_start_row(&self) -> usize {
        self.delivered.saturating_add(1)
    }

    /// Replace the buffered page with one returned by the sidecar and consume
    /// its first row. An empty reply means no rows are left.
    pub fn replace_page(&mut self, page: Page) -> CursorStep {
        if !self.load_page(page) {
            self.finish();
            return CursorStep::NoData;
        }
        self.advance()
    }

    /// The static snapshot's total row count, clamped to the row limit; 0 when
    /// unknown (forward-only).
    pub fn last_result_row(&self) -> usize {
        self.last_result_row
    }

    /// Whether a forward-only fetch of `rowset_size` rows will need a sidecar
    /// page request after consuming the buffered rows.
    pub fn forward_fetch_needs_page(&self, rowset_size: usize) -> bool {
        if self.exhausted || !self.page.has_more {
            return false;
        }
        let available = self.page.rows.len().saturating_sub(self.next_row);
        if available >= rowset_size {
            return false;
        }
        let remaining_limit = self.limit.map(|limit| limit.saturating_sub(self.delivered));
        !remaining_limit.is_some_and(|remaining| remaining <= available)
    }

    /// Whether the static rowset starting at `start` is served by the
    /// buffered page without a `FetchRequest`.
    ///
    /// A rowset is buffered when its rows to the snapshot end lie within the
    /// current page. A start past the snapshot ends needs no page, and an empty
    /// rowset needs nothing.
    pub fn static_rowset_buffered(&self, start: usize, rowset_size: usize) -> bool {
        if rowset_size == 0 || !self.contains_row(start) {
            return true;
        }
        let page = &self.page;
        if page.rows.is_empty() || self.first_row > start {
            return false;
        }
        let last_needed = start
            .saturating_add(rowset_size - 1)
            .min(self.last_result_row);
        let page_end = self.first_row + page.rows.len() - 1;
        last_needed <= page_end
    }

    /// Whether a 1-based absolute row is in the currently buffered page (not
    /// merely the current row).
    pub fn row_in_buffered_page(&self, absolute: usize) -> bool {
        absolute
            .checked_sub(self.first_row)
            .is_some_and(|index| index < self.page.rows.len())
    }

    /// The buffered page row at 0-based page offset `index`.
    ///
    /// The index comes from a [`RowSource::Buffered`] produced by
    /// [`Cursor::next_rowset`], which validates it against the page that cannot
    /// change before the row is resolved.
    pub(crate) fn buffered_row(&self, index: usize) -> &Row {
        &self.page.rows[index]
    }

    /// Whether a 1-based absolute row lies within the static snapshot's clamped
    /// row count.
    pub fn contains_row(&self, absolute: usize) -> bool {
        absolute >= 1 && absolute <= self.last_result_row
    }

    /// Whether a 1-based bookmark names a row in the static snapshot.
    pub fn contains_bookmark(&self, bookmark: u64) -> bool {
        bookmark != 0 && bookmark <= self.last_result_row as u64
    }

    /// Produce the next row of a rowset fetch.
    ///
    /// A forward-only cursor advances within the buffered page and reports
    /// [`RowsetStep::NeedPage`] when the page is consumed and the sidecar
    /// reported more rows. A static cursor addresses the absolute row
    /// `start + filled`, clamped to the snapshot's last row, and reports
    /// [`RowsetStep::Done`] when that row is past the snapshot or not in the
    /// buffered page. Only the rowset's first static row is cloned into
    /// `current`; later buffered rows are read in place by page index.
    pub fn next_rowset(
        &mut self,
        cursor_type: CursorType,
        start: usize,
        filled: usize,
    ) -> RowsetStep {
        match cursor_type {
            CursorType::ForwardOnly => match self.advance() {
                CursorStep::Row => {
                    let number = self.row_number();
                    match self.current.take() {
                        Some(row) => RowsetStep::Row {
                            row: RowSource::Owned(row),
                            number,
                            index: filled,
                        },
                        None => RowsetStep::Done,
                    }
                }
                CursorStep::More => RowsetStep::NeedPage { start_row: 0 },
                CursorStep::NoData => RowsetStep::Done,
            },
            CursorType::Static => {
                if self.exhausted {
                    return RowsetStep::Done;
                }
                let absolute = start.saturating_add(filled);
                if !self.contains_row(absolute) {
                    return RowsetStep::Done;
                }
                if filled == 0 {
                    return match self.take_positioned_row(absolute) {
                        Some(row) => RowsetStep::Row {
                            row: RowSource::Owned(row),
                            number: absolute,
                            index: filled,
                        },
                        None => RowsetStep::Done,
                    };
                }
                if let Some(page_index) = absolute.checked_sub(self.first_row)
                    && page_index < self.page.rows.len()
                {
                    self.next_row = page_index + 1;
                    self.reset_read_position();
                    return RowsetStep::Row {
                        row: RowSource::Buffered(page_index),
                        number: absolute,
                        index: filled,
                    };
                }
                match self.take_positioned_row(absolute) {
                    Some(row) => RowsetStep::Row {
                        row: RowSource::Owned(row),
                        number: absolute,
                        index: filled,
                    },
                    None => RowsetStep::Done,
                }
            }
        }
    }

    /// Whether the rowset still needs rows from another page after `filled`
    /// rows were written, and the absolute row the next page starts at (0 for
    /// a forward-only next page).
    pub fn needs_page(
        &self,
        cursor_type: CursorType,
        start: usize,
        filled: usize,
        rowset_size: usize,
    ) -> Option<u64> {
        if filled >= rowset_size {
            return None;
        }
        match cursor_type {
            CursorType::Static => {
                let next = start.saturating_add(filled);
                if !self.contains_row(next) {
                    return None;
                }
                if self.static_rowset_buffered(next, rowset_size - filled) {
                    return None;
                }
                Some(next as u64)
            }
            CursorType::ForwardOnly => (self.page.has_more && !self.exhausted).then_some(0),
        }
    }

    /// Install a page returned by the sidecar for the current cursor.
    ///
    /// A static cursor validates the page against the snapshot rules and trims
    /// it to the `SQL_ATTR_MAX_ROWS`-clamped row count; a forward-only cursor
    /// clamps the page to the remaining row limit. Returns whether the page has
    /// a row.
    pub fn absorb(
        &mut self,
        page: Page,
        cursor_type: CursorType,
        requested_start: usize,
    ) -> Result<bool, PageError> {
        match cursor_type {
            CursorType::Static => self.load_page_at(page, requested_start),
            CursorType::ForwardOnly => Ok(self.load_page(page)),
        }
    }
}

/// The snapshot row count a page reports, clamped to the row limit.
fn static_row_count(page: &Page, limit: usize) -> usize {
    let count = usize::try_from(page.row_count).unwrap_or(usize::MAX);
    if limit > 0 { count.min(limit) } else { count }
}

/// Validate a static-snapshot page against the ADR 0010 decision 3 rules.
///
/// A non-empty page starts at the requested row (or row 1 for an execute
/// reply), cannot extend past `row_count`, and sets `has_more` only when the
/// snapshot has rows after it. An empty page reports `has_more = false` and
/// echoes the requested start; an empty execute page reports `first_row = 0`.
///
/// Consistency is checked against the page's raw `row_count`, not the
/// `SQL_ATTR_MAX_ROWS`-clamped value: a sidecar that ignores `row_limit` and
/// returns more rows is trimmed by the cursor instead of rejected.
pub(crate) fn validate_static_page(
    page: &Page,
    requested_start: Option<usize>,
) -> Result<(), PageError> {
    let row_count = usize::try_from(page.row_count).unwrap_or(usize::MAX);
    let first_row = usize::try_from(page.first_row).unwrap_or(usize::MAX);
    if page.rows.is_empty() {
        if page.has_more {
            return Err(PageError::new(
                "a static cursor returned an empty page with has_more set",
            ));
        }
        let expected = requested_start.unwrap_or(0);
        if first_row != expected {
            return Err(PageError::new(format!(
                "a static cursor returned an empty page starting at row {first_row}, expected {expected}"
            )));
        }
        return Ok(());
    }

    let expected_start = requested_start.unwrap_or(1);
    if first_row != expected_start {
        return Err(PageError::new(format!(
            "a static cursor returned rows starting at {first_row}, expected {expected_start}"
        )));
    }
    let last_row = first_row.saturating_add(page.rows.len()).saturating_sub(1);
    if page.row_count != 0 && last_row > row_count {
        return Err(PageError::new(format!(
            "a static cursor returned row {last_row} past its reported row count {row_count}"
        )));
    }
    if page.has_more && (page.row_count == 0 || last_row >= row_count) {
        return Err(PageError::new(
            "a static cursor reported has_more with no rows left in its snapshot",
        ));
    }
    Ok(())
}

/// A result set: the column metadata from the most recent successful execute
/// plus the cursor over its buffered page.
pub struct ResultSet {
    /// The column metadata used for conversion; it survives across fetched
    /// pages. The statement's implicit IRD mirrors these columns for the
    /// metadata functions.
    result: ResultMeta,
    /// The cursor over the current page.
    pub cursor: Cursor,
    /// The cursor type snapshotted when this result set opened.
    pub cursor_type: CursorType,
    /// The bookmark mode snapshotted when this result set opened (ADR 0010
    /// decision 12).
    pub bookmark_mode: BookmarkMode,
    /// The entrypoint family that positioned this cursor (ADR 0010 decision 7).
    pub fetch_mode: FetchMode,
    /// The rows live in the host-built page rather than in a sidecar snapshot.
    ///
    /// `SQLGetTypeInfo` builds its catalog in the host, so no sidecar ever
    /// received that result set. A static cursor over it serves every
    /// orientation from the buffered page and never sends a `FetchRequest`
    /// (ADR 0010 decision 3).
    pub host_local: bool,
    /// The result is a sidecar-backed catalog (`SQLColumns` and its peers, and
    /// a capability-gated `SQLGetTypeInfo`).
    pub catalog: bool,
    /// Every fetched catalog page maps `DATA_TYPE` and approximate-numeric
    /// `COLUMN_SIZE` to the application's ODBC version. `SQLGetTypeInfo` sets
    /// this false: the backend owns its version code family (ADR 0026
    /// decision 4).
    pub catalog_map: bool,
}

/// The ARD interval precision overrides for one column: the
/// `SQL_DESC_DATETIME_INTERVAL_PRECISION` leading precision and the
/// `SQL_DESC_PRECISION` seconds precision, or the conversion defaults when
/// unset.
pub(crate) fn ard_interval_precision(ard: &Descriptor, column_number: usize) -> IntervalPrecision {
    u16::try_from(column_number)
        .ok()
        .and_then(|column| ard.record(column))
        .map(|record| IntervalPrecision {
            leading: record
                .interval_leading_precision()
                .and_then(|value| usize::try_from(value).ok())
                .filter(|&precision| precision > 0),
            seconds: record
                .interval_seconds_precision()
                .and_then(|value| usize::try_from(value).ok()),
        })
        .unwrap_or_default()
}

/// Target buffer and C type for one streamed parameter `SQLGetData` read.
#[derive(Clone, Copy)]
pub(crate) struct ParameterReadTarget {
    pub target_type: SQLSMALLINT,
    pub target_value: SQLPOINTER,
    pub buffer_length: SQLLEN,
    pub length_or_indicator: *mut SQLLEN,
}

impl ResultSet {
    pub fn new(result: ResultMeta, page: Page) -> Self {
        Self {
            result,
            cursor: Cursor::new(page),
            cursor_type: CursorType::ForwardOnly,
            bookmark_mode: BookmarkMode::Off,
            fetch_mode: FetchMode::None,
            host_local: false,
            catalog: false,
            catalog_map: false,
        }
    }

    /// A result set that returns at most `limit` rows; 0 means unlimited.
    pub fn with_limit(result: ResultMeta, page: Page, limit: usize) -> Self {
        let mut cursor = Cursor::new(page);
        cursor.set_limit(limit);
        Self {
            result,
            cursor,
            cursor_type: CursorType::ForwardOnly,
            bookmark_mode: BookmarkMode::Off,
            fetch_mode: FetchMode::None,
            host_local: false,
            catalog: false,
            catalog_map: false,
        }
    }

    /// Open a result set with the cursor type snapshotted from the statement's
    /// effective `SQL_ATTR_CURSOR_TYPE`. A static result set validates the
    /// execute reply's snapshot fields and records its row count.
    pub fn from_page(
        result: ResultMeta,
        page: Page,
        limit: usize,
        cursor_type: CursorType,
    ) -> Result<Self, PageError> {
        if cursor_type == CursorType::Static {
            validate_static_page(&page, None)?;
        }
        let first_row = if cursor_type == CursorType::Static {
            usize::try_from(page.first_row).unwrap_or(usize::MAX)
        } else {
            0
        };
        let last_result_row = if cursor_type == CursorType::Static {
            static_row_count(&page, limit)
        } else {
            0
        };
        let mut cursor = Cursor::new(page);
        cursor.set_limit(limit);
        cursor.first_row = first_row;
        cursor.last_result_row = last_result_row;
        Ok(Self {
            result,
            cursor,
            cursor_type,
            bookmark_mode: BookmarkMode::Off,
            fetch_mode: FetchMode::None,
            host_local: false,
            catalog: false,
            catalog_map: false,
        })
    }

    /// The host domain columns for the result metadata, in column order.
    pub fn columns(&self) -> Vec<domain::Column> {
        self.result
            .columns
            .iter()
            .cloned()
            .map(Into::into)
            .collect()
    }

    /// The column names of the result metadata, in column order.
    pub fn column_names(&self) -> impl Iterator<Item = &str> {
        self.result
            .columns
            .iter()
            .map(|column| column.name.as_str())
    }

    /// The SQL type code of the 0-based column, or `None` past the result
    /// columns.
    pub fn column_type_code(&self, index: usize) -> Option<i32> {
        self.result
            .columns
            .get(index)
            .map(|column| column.type_code)
    }

    /// Read one unbound column of the current row. The caller has validated the
    /// statement and connection handles; this method owns the cursor-state and
    /// buffer checks.
    ///
    /// # Safety
    ///
    /// `target_value` must be writable for the bytes the chosen C target writes
    /// (the C type's size for fixed targets, `buffer_length` for character
    /// targets), and `length_or_indicator` must be null or writable.
    #[cfg(test)]
    pub(crate) unsafe fn get_data_defaults(
        &mut self,
        diags: &DiagSink,
        column_number: SQLUSMALLINT,
        target_type: SQLSMALLINT,
        target_value: SQLPOINTER,
        buffer_length: SQLLEN,
        length_or_indicator: *mut SQLLEN,
    ) -> SQLRETURN {
        // SAFETY: forwarded from the caller with the same buffer contract.
        unsafe {
            self.get_data(
                diags,
                column_number,
                ParameterReadTarget {
                    target_type,
                    target_value,
                    buffer_length,
                    length_or_indicator,
                },
                IntervalPrecision::default(),
                0,
            )
        }
    }

    /// `SQLGetData` with target interval precision overrides from the ARD.
    ///
    /// # Safety
    ///
    /// Same buffer contract as the `SQLGetData` entrypoint.
    pub(crate) unsafe fn get_data(
        &mut self,
        diags: &DiagSink,
        column_number: SQLUSMALLINT,
        target: ParameterReadTarget,
        interval_precision: IntervalPrecision,
        max_length: usize,
    ) -> SQLRETURN {
        let ParameterReadTarget {
            target_type,
            target_value,
            buffer_length,
            length_or_indicator,
        } = target;
        let Some(row) = self.current_row_for_get_data(diags) else {
            return SQL_ERROR;
        };

        let column = usize::from(column_number);
        if column == 0 {
            // SAFETY: forwarded from the caller; the same buffer contract as a
            // regular column.
            return unsafe {
                self.get_bookmark_data(
                    diags,
                    target_type,
                    target_value,
                    buffer_length,
                    length_or_indicator,
                )
            };
        }
        let column = match self.validate_get_data_target(
            diags,
            column,
            target_type,
            target_value,
            buffer_length,
        ) {
            Ok(column) => column,
            Err(return_code) => return return_code,
        };

        // The column bounds check above guarantees this metadata entry exists.
        let column_metadata = &self.result.columns[column - 1];
        let Some(cell) = row.cells.get(column - 1) else {
            diags.set(
                SqlState::GeneralError,
                0,
                "The sidecar returned a row with too few cells",
            );
            return SQL_ERROR;
        };

        // Decide the continuation fast path before decoding the cell.
        let (fresh, consumed, continuation) =
            self.get_data_continuation(column, target_type, buffer_length);
        if continuation {
            // SAFETY: forwarded from the caller; the same character-target
            // buffer contract as the full path.
            return unsafe {
                write_character(
                    &mut self.cursor.read_state,
                    diags,
                    target_value,
                    buffer_length,
                    length_or_indicator,
                    false,
                )
            };
        }

        // A consumed column answers SQL_NO_DATA for any later read, including
        // one with a different C target: once all data for a column has been
        // returned, the reference says SQL_NO_DATA for all calls after the
        // first. The check runs before the cell is decoded so a consumed column
        // never pays a decode and never fails on a malformed cell.
        if consumed {
            diags.record_return(SQL_NO_DATA);
            return SQL_NO_DATA;
        }

        let value = match value_from_cell(column_metadata, cell) {
            Ok(value) => value,
            Err(error) => {
                diags.set(error.sql_state, 0, error.message);
                return SQL_ERROR;
            }
        };

        if matches!(&value, SqlValueRef::Null) {
            return self.get_data_null(diags, column, target_type, length_or_indicator);
        }

        // The cap is chosen on the first read of the column and reused for
        // later target changes so a changed attribute never re-truncates.
        let source_cap = source_cap_for(
            self.cursor.read_state.as_ref(),
            column - 1,
            column_metadata.type_code,
            max_length,
        );
        let (value, truncated_cap) =
            apply_max_length(value, column_metadata.type_code, source_cap.unwrap_or(0));

        let mut conversion = match convert_with_interval_precision(
            &value,
            column_metadata,
            target_type,
            buffer_length,
            interval_precision,
        ) {
            Ok(conversion) => conversion,
            Err(error) => {
                diags.set(error.sql_state, 0, error.message);
                return SQL_ERROR;
            }
        };
        if truncated_cap.is_some() {
            conversion.warning = None;
        }

        if fresh {
            let mut state = ReadState::new(column - 1, target_type);
            state.source_cap = source_cap;
            self.cursor.read_state = Some(state);
        } else if let Some(state) = self.cursor.read_state.as_mut() {
            state.source_cap = source_cap;
        }

        // SAFETY: forwarded from the caller; the target buffer contract is the
        // same as the full path.
        let result = unsafe {
            write_get_data_conversion_inner(
                &mut self.cursor.read_state,
                diags,
                target_value,
                buffer_length,
                length_or_indicator,
                fresh,
                conversion,
            )
        };
        if let Some(cap) = truncated_cap {
            // SAFETY: the caller supplies a writable SQLLEN when non-null.
            unsafe { write_indicator_override(length_or_indicator, cap as SQLLEN) };
        }
        result
    }

    /// Answer a `SQLGetData` read of a NULL cell, consuming the column.
    fn get_data_null(
        &mut self,
        diags: &DiagSink,
        column: usize,
        target_type: SQLSMALLINT,
        length_or_indicator: *mut SQLLEN,
    ) -> SQLRETURN {
        if length_or_indicator.is_null() {
            // The reference's step 2: NULL data requires an indicator, and
            // the driver returns 22002 rather than success. The column is
            // not consumed by the failed call.
            diags.set(
                SqlState::IndicatorVariableRequired,
                0,
                "Indicator variable required but not supplied",
            );
            return SQL_ERROR;
        }
        // SAFETY: the caller supplies a writable SQLLEN when the pointer
        // is non-null.
        unsafe { *length_or_indicator = SQL_NULL_DATA };
        self.cursor.read_state = Some(ReadState {
            consumed: true,
            ..ReadState::new(column - 1, target_type)
        });
        SQL_SUCCESS
    }

    /// The positioned row for a `SQLGetData` read, or a diagnostic when the
    /// cursor is unpositioned or the row was deleted or could not be fetched.
    fn current_row_for_get_data(&self, diags: &DiagSink) -> Option<Arc<Row>> {
        let Some(row) = self.cursor.current.clone() else {
            diags.set(
                SqlState::InvalidCursorState,
                0,
                "Invalid cursor state: SQLFetch has not positioned the cursor on a row",
            );
            return None;
        };
        if !self.cursor.current_is_valid() || self.cursor.current_deleted() {
            diags.set(
                SqlState::InvalidCursorPosition,
                0,
                "Invalid cursor position: the positioned row was deleted or could not be fetched",
            );
            return None;
        }
        Some(row)
    }

    /// Validate the column, C target, buffer length, and target pointer of one
    /// `SQLGetData` read.
    fn validate_get_data_target(
        &self,
        diags: &DiagSink,
        column: usize,
        target_type: SQLSMALLINT,
        target_value: SQLPOINTER,
        buffer_length: SQLLEN,
    ) -> Result<usize, SQLRETURN> {
        if column > self.result.columns.len() {
            diags.set(
                SqlState::InvalidDescriptorIndex,
                0,
                "Invalid descriptor index",
            );
            return Err(SQL_ERROR);
        }
        if CType::try_from(target_type).is_err() {
            diags.set(
                SqlState::InvalidApplicationBufferType,
                0,
                format!("Invalid application buffer type: C type {target_type}"),
            );
            return Err(SQL_ERROR);
        }
        if buffer_length < 0 {
            diags.invalid_length();
            return Err(SQL_ERROR);
        }
        if target_value.is_null() {
            diags.set(
                SqlState::InvalidUseOfNullPointer,
                0,
                "Invalid use of null pointer",
            );
            return Err(SQL_ERROR);
        }
        Ok(column)
    }

    /// Classify a `SQLGetData` read as fresh, consumed, or a continuation.
    ///
    /// A continuation is the same column and target type, not yet consumed,
    /// with a cached whole-value encoding. A character source's encoding is
    /// independent of `BufferLength`, so a changed length still slices it; a
    /// length-sensitive whole-part category only continues at the same length
    /// and otherwise re-runs its validation through the full path. Reading the
    /// state here is side-effect free.
    fn get_data_continuation(
        &self,
        column: usize,
        target_type: SQLSMALLINT,
        buffer_length: SQLLEN,
    ) -> (bool, bool, bool) {
        let read_state = self.cursor.read_state.as_ref();
        let same_column = read_state.is_some_and(|state| state.column == column - 1);
        let consumed = same_column && read_state.is_some_and(|state| state.consumed);
        let fresh =
            !same_column || !read_state.is_some_and(|state| state.target_type == target_type);
        let continuation = !fresh
            && !consumed
            && read_state.is_some_and(|state| {
                state.encoded.is_some()
                    && (state.length_independent || state.validated_buffer_length == buffer_length)
            });
        (fresh, consumed, continuation)
    }

    /// Read a streamed output parameter through the same SQL-to-C conversion
    /// and read-state rules as a result column.
    ///
    /// # Safety
    ///
    /// `target_value` must be writable for the bytes the chosen C target writes
    /// (the C type's size for fixed targets, `buffer_length` for character
    /// targets), and `length_or_indicator` must be null or writable.
    pub(crate) unsafe fn read_parameter_data(
        diags: &DiagSink,
        read_state: &mut Option<ReadState>,
        column_metadata: &domain::Column,
        cell: Option<&domain::Cell>,
        target: ParameterReadTarget,
    ) -> SQLRETURN {
        let ParameterReadTarget {
            target_type,
            target_value,
            buffer_length,
            length_or_indicator,
        } = target;
        let same_column = read_state.as_ref().is_some_and(|state| state.column == 0);
        let consumed = same_column && read_state.as_ref().is_some_and(|state| state.consumed);
        let fresh = !same_column
            || !read_state
                .as_ref()
                .is_some_and(|state| state.target_type == target_type);
        let continuation = !fresh
            && !consumed
            && read_state.as_ref().is_some_and(|state| {
                state.encoded.is_some()
                    && (state.length_independent || state.validated_buffer_length == buffer_length)
            });
        if continuation {
            // SAFETY: forwarded from the caller, with the same character-target
            // buffer contract as the full path.
            return unsafe {
                write_character(
                    read_state,
                    diags,
                    target_value,
                    buffer_length,
                    length_or_indicator,
                    false,
                )
            };
        }
        if consumed {
            diags.record_return(SQL_NO_DATA);
            return SQL_NO_DATA;
        }

        let value = match cell {
            None => SqlValueRef::Null,
            Some(cell) => match value_from_cell(column_metadata, cell) {
                Ok(value) => value,
                Err(error) => {
                    diags.set(error.sql_state, 0, error.message);
                    return SQL_ERROR;
                }
            },
        };
        if matches!(&value, SqlValueRef::Null) {
            if length_or_indicator.is_null() {
                diags.set(
                    SqlState::IndicatorVariableRequired,
                    0,
                    "Indicator variable required but not supplied",
                );
                return SQL_ERROR;
            }
            // SAFETY: the caller supplies a writable SQLLEN when non-null.
            unsafe { *length_or_indicator = SQL_NULL_DATA };
            *read_state = Some(ReadState {
                consumed: true,
                ..ReadState::new(0, target_type)
            });
            return SQL_SUCCESS;
        }
        let conversion = match convert(&value, column_metadata, target_type, buffer_length) {
            Ok(conversion) => conversion,
            Err(error) => {
                diags.set(error.sql_state, 0, error.message);
                return SQL_ERROR;
            }
        };
        if fresh {
            *read_state = Some(ReadState::new(0, target_type));
        }
        // SAFETY: forwarded from the caller; the target buffer contract is the
        // same as the full path.
        unsafe {
            write_get_data_conversion_inner(
                read_state,
                diags,
                target_value,
                buffer_length,
                length_or_indicator,
                fresh,
                conversion,
            )
        }
    }

    /// Read the bookmark column (column 0) of the current row.
    ///
    /// A static snapshot's bookmark is the row's 1-based position, written as
    /// 8 little-endian bytes for `SQL_UB_VARIABLE` or 4 for `SQL_UB_FIXED`. A
    /// forward-only cursor has no bookmark, so the cell is `SQL_NULL_DATA`.
    /// Variable part reads continue with `01004` (ADR 0010 decision 12).
    ///
    /// # Safety
    ///
    /// `target_value` must be writable for `buffer_length` bytes (variable)
    /// or the four fixed bytes, and `length_or_indicator` must be null or
    /// writable.
    unsafe fn get_bookmark_data(
        &mut self,
        diags: &DiagSink,
        target_type: SQLSMALLINT,
        target_value: SQLPOINTER,
        buffer_length: SQLLEN,
        length_or_indicator: *mut SQLLEN,
    ) -> SQLRETURN {
        let mode = self.bookmark_mode;
        if mode == BookmarkMode::Off {
            diags.set(
                SqlState::InvalidDescriptorIndex,
                0,
                "Invalid descriptor index",
            );
            return SQL_ERROR;
        }
        let expected = match mode {
            BookmarkMode::Variable => SQL_C_VARBOOKMARK,
            BookmarkMode::Fixed => SQL_C_BOOKMARK,
            BookmarkMode::Off => unreachable!(),
        };
        if target_type != expected {
            diags.set(
                SqlState::InvalidApplicationBufferType,
                0,
                "Program type out of range: column 0 requires the bookmark C type",
            );
            return SQL_ERROR;
        }
        if buffer_length < 0 {
            diags.invalid_length();
            return SQL_ERROR;
        }
        if target_value.is_null() {
            diags.set(
                SqlState::InvalidUseOfNullPointer,
                0,
                "Invalid use of null pointer",
            );
            return SQL_ERROR;
        }

        // A bookmark read is keyed by the marker sentinel so it never collides
        // with a real column's 0-based index.
        const BOOKMARK_COLUMN: usize = usize::MAX;
        let read_state = self.cursor.read_state.as_ref();
        let same_target = read_state.is_some_and(|state| {
            state.column == BOOKMARK_COLUMN && state.target_type == target_type
        });
        if same_target && read_state.is_some_and(|state| state.consumed) {
            diags.record_return(SQL_NO_DATA);
            return SQL_NO_DATA;
        }
        let fresh = !same_target;

        let bookmark = if self.cursor_type == CursorType::Static {
            self.cursor.current_row().map_or(0, |row| row.bookmark)
        } else {
            0
        };
        if bookmark == 0 {
            if length_or_indicator.is_null() {
                diags.set(
                    SqlState::IndicatorVariableRequired,
                    0,
                    "Indicator variable required but not supplied",
                );
                return SQL_ERROR;
            }
            // SAFETY: the caller supplies a writable SQLLEN when non-null.
            unsafe { *length_or_indicator = SQL_NULL_DATA };
            self.cursor.read_state = Some(ReadState {
                consumed: true,
                ..ReadState::new(BOOKMARK_COLUMN, target_type)
            });
            return SQL_SUCCESS;
        }

        match mode {
            BookmarkMode::Variable => {
                if fresh {
                    self.cursor.read_state = Some(ReadState::new(BOOKMARK_COLUMN, target_type));
                }
                // SAFETY: forwarded from the caller, with the variable-bookmark
                // buffer contract.
                unsafe {
                    write_binary(
                        &mut self.cursor.read_state,
                        diags,
                        target_value,
                        buffer_length,
                        length_or_indicator,
                        &bookmark.to_le_bytes(),
                        None,
                        fresh,
                    )
                }
            }
            BookmarkMode::Fixed => {
                let bytes = (bookmark as u32).to_le_bytes();
                // SAFETY: the caller guarantees a writable four-byte fixed
                // bookmark target.
                unsafe {
                    std::ptr::copy_nonoverlapping(
                        bytes.as_ptr(),
                        target_value as *mut u8,
                        bytes.len(),
                    );
                }
                if !length_or_indicator.is_null() {
                    // SAFETY: as above.
                    unsafe { *length_or_indicator = bytes.len() as SQLLEN };
                }
                self.cursor.read_state = Some(ReadState {
                    offset: bytes.len(),
                    consumed: true,
                    ..ReadState::new(BOOKMARK_COLUMN, target_type)
                });
                SQL_SUCCESS
            }
            BookmarkMode::Off => unreachable!(),
        }
    }

    /// Whether `SQLGetData` is blocked by a positioned block rowset.
    ///
    /// A forward-only cursor with `SQL_ATTR_ROW_ARRAY_SIZE` greater than 1 and
    /// a positioned row is `HY109`. A scrollable (static) cursor reads the
    /// positioned row of the block rowset (ADR 0010 decision 15). With no
    /// positioned row the existing `24000` check applies.
    pub fn getdata_blocked(&self, rowset_size: usize) -> bool {
        self.cursor_type == CursorType::ForwardOnly
            && rowset_size > 1
            && self.cursor.current_row().is_some()
    }

    /// Write one row into the application's bound column buffers, matching the
    /// `SQLGetData` conversion matrix.
    ///
    /// Every binding is written in ascending column order at that row's buffer
    /// addresses. A NULL cell sets the indicator to `SQL_NULL_DATA` and leaves
    /// the data buffer untouched; a NULL cell with no indicator is the row's
    /// `22002` error. Fixed targets write the C type's size regardless of
    /// `BufferLength`; character targets write at most `BufferLength - 1`
    /// bytes/units plus the terminator and report the full converted length in
    /// the indicator. An indicator-only binding writes only the length/indicator
    /// cells (the converted length or `SQL_NULL_DATA`) and no data buffer, so a
    /// too-small `BufferLength` does not truncate and does not warn `01004`.
    ///
    /// A conversion warning (`01004` or `01S07`) makes the row
    /// [`RowOutcome::SuccessWithInfo`]; a row-level conversion error (including
    /// `22002`) makes it [`RowOutcome::Error`] and stops that row's columns. A
    /// bound column or malformed sidecar value is a whole-function error, which
    /// the caller reports as `SQL_ERROR`.
    ///
    /// # Safety
    ///
    /// Each binding's target buffer must be writable for the C type's size
    /// (fixed targets) or `BufferLength` bytes (character targets) when the
    /// binding has a data buffer, and a non-zero indicator address must be
    /// writable for an `SQLLEN`.
    pub(crate) unsafe fn write_bound_row(
        &self,
        diags: &DiagSink,
        row: &Row,
        bindings: &[(usize, ColumnBinding)],
        layout: BoundRowLayout<'_>,
        max_length: usize,
    ) -> BoundRow {
        let mut outcome = RowOutcome::Success;
        // Column 0 is written first when it is bound. A forward-only row has no
        // bookmark, so its bound cell is `SQL_NULL_DATA` (ADR 0010 decision 12).
        if let Some(binding) = layout.bookmark {
            // SAFETY: forwarded from the caller; the bookmark binding's target
            // buffer and indicator are the application's SQLBindCol contract.
            if let Err(bound) = unsafe { self.write_bound_bookmark(diags, row, binding, layout) } {
                return bound;
            }
        }
        for (column_number, binding) in bindings {
            // SAFETY: forwarded from the caller; each binding's target buffer
            // and indicator are the application's SQLBindCol contract.
            match unsafe {
                self.write_bound_column(diags, row, *column_number, binding, layout, max_length)
            } {
                Ok(column_outcome) => {
                    if column_outcome == RowOutcome::SuccessWithInfo {
                        outcome = RowOutcome::SuccessWithInfo;
                    }
                }
                Err(bound) => return bound,
            }
        }
        BoundRow::Row(outcome)
    }

    /// Write the bound bookmark column (column 0) of one row.
    ///
    /// # Safety
    ///
    /// The bookmark binding's target buffer and indicator must be writable for
    /// the C type's size or `BufferLength` bytes, as the application's
    /// `SQLBindCol` contract guarantees.
    unsafe fn write_bound_bookmark(
        &self,
        diags: &DiagSink,
        row: &Row,
        binding: ColumnBinding,
        layout: BoundRowLayout<'_>,
    ) -> Result<(), BoundRow> {
        let bookmark_value = if self.cursor_type == CursorType::Static {
            row.bookmark
        } else {
            0
        };
        let data_element = binding_element_size(
            layout.bind_type,
            binding.target_type,
            binding.buffer_length,
            false,
        );
        let indicator_element = binding_element_size(
            layout.bind_type,
            binding.target_type,
            binding.buffer_length,
            true,
        );
        let target_value = bound_address(
            binding.target_value,
            layout.offset,
            data_element,
            layout.row_index,
        );
        let indicator = bound_address(
            binding.indicator,
            layout.offset,
            indicator_element,
            layout.row_index,
        );
        let octet_length = bound_address(
            binding.octet_length,
            layout.offset,
            indicator_element,
            layout.row_index,
        );
        match self.bookmark_mode {
            BookmarkMode::Off => {
                // The bind is rejected when bookmarks are off, so a stored
                // column-0 binding cannot reach a fetch.
                diags.set(
                    SqlState::InvalidDescriptorIndex,
                    0,
                    "Invalid descriptor index",
                );
                Err(BoundRow::FunctionError)
            }
            BookmarkMode::Variable | BookmarkMode::Fixed => {
                if bookmark_value == 0 {
                    if indicator == 0 {
                        diags.push(
                            Severity::Error,
                            SqlState::IndicatorVariableRequired,
                            0,
                            "Indicator variable required but not supplied",
                        );
                        return Err(BoundRow::Row(RowOutcome::Error));
                    }
                    // SAFETY: the application supplied a writable SQLLEN
                    // indicator for the bound column.
                    unsafe { write_bound_lengths(indicator, octet_length, 0, true) };
                    Ok(())
                } else {
                    let bytes = match self.bookmark_mode {
                        BookmarkMode::Variable => bookmark_value.to_le_bytes().to_vec(),
                        BookmarkMode::Fixed => (bookmark_value as u32).to_le_bytes().to_vec(),
                        BookmarkMode::Off => unreachable!(),
                    };
                    // A fixed bookmark is a 4-byte SQL_C_BOOKMARK cell and,
                    // like any fixed C target, ignores BufferLength; a
                    // variable bookmark uses BufferLength as its capacity.
                    let capacity = match self.bookmark_mode {
                        BookmarkMode::Variable => {
                            usize::try_from(binding.buffer_length.max(0)).unwrap_or(0)
                        }
                        BookmarkMode::Fixed => 4,
                        BookmarkMode::Off => unreachable!(),
                    };
                    let copied = capacity.min(bytes.len());
                    if copied > 0 {
                        // SAFETY: the application guarantees `BufferLength`
                        // writable bytes for the bound bookmark buffer.
                        unsafe {
                            std::ptr::copy_nonoverlapping(
                                bytes.as_ptr(),
                                target_value as *mut u8,
                                copied,
                            );
                        }
                    }
                    if indicator != 0 || octet_length != 0 {
                        // SAFETY: as above, for the writable length cells.
                        unsafe {
                            write_bound_lengths(
                                indicator,
                                octet_length,
                                bytes.len() as SQLLEN,
                                false,
                            )
                        };
                    }
                    if copied < bytes.len() {
                        // A bookmark truncated by a fetch is the reference's
                        // 22001, not a success-with-info warning.
                        diags.push(
                            Severity::Error,
                            SqlState::StringDataRightTruncation,
                            0,
                            "String data, right truncated: the bookmark buffer is too small",
                        );
                        return Err(BoundRow::Row(RowOutcome::Error));
                    }
                    Ok(())
                }
            }
        }
    }

    /// Write one bound column of one row.
    ///
    /// # Safety
    ///
    /// The binding's target buffer (when it has one) and indicator must be
    /// writable for the C type's size or `BufferLength` bytes, as the
    /// application's `SQLBindCol` contract guarantees. An indicator-only
    /// binding has no target buffer.
    unsafe fn write_bound_column(
        &self,
        diags: &DiagSink,
        row: &Row,
        column_number: usize,
        binding: &ColumnBinding,
        layout: BoundRowLayout<'_>,
        max_length: usize,
    ) -> Result<RowOutcome, BoundRow> {
        if column_number == 0 || column_number > self.result.columns.len() {
            diags.set(
                SqlState::InvalidDescriptorIndex,
                0,
                "Invalid descriptor index",
            );
            return Err(BoundRow::FunctionError);
        }
        let column = &self.result.columns[column_number - 1];
        let Some(cell) = row.cells.get(column_number - 1) else {
            diags.set(
                SqlState::GeneralError,
                0,
                "The sidecar returned a row with too few cells",
            );
            return Err(BoundRow::FunctionError);
        };
        let value = match value_from_cell(column, cell) {
            Ok(value) => value,
            Err(error) => {
                diags.set(error.sql_state, 0, error.message);
                return Err(BoundRow::FunctionError);
            }
        };

        // The reference's buffer address adds the binding offset and the
        // 0-based row index times the element size. Row-wise binding uses the
        // bind type for both buffers; column-wise binding uses the target's
        // stride and the native indicator size. A missing indicator stays 0 so
        // the 22002 rule below still fires.
        let data_element = binding_element_size(
            layout.bind_type,
            binding.target_type,
            binding.buffer_length,
            false,
        );
        let indicator_element = binding_element_size(
            layout.bind_type,
            binding.target_type,
            binding.buffer_length,
            true,
        );
        let target_value = bound_address(
            binding.target_value,
            layout.offset,
            data_element,
            layout.row_index,
        );
        let indicator = bound_address(
            binding.indicator,
            layout.offset,
            indicator_element,
            layout.row_index,
        );
        let octet_length = bound_address(
            binding.octet_length,
            layout.offset,
            indicator_element,
            layout.row_index,
        );

        if matches!(&value, SqlValueRef::Null) {
            if indicator == 0 {
                diags.push(
                    Severity::Error,
                    SqlState::IndicatorVariableRequired,
                    0,
                    "Indicator variable required but not supplied",
                );
                return Err(BoundRow::Row(RowOutcome::Error));
            }
            // SAFETY: the binding stores a non-zero indicator address the
            // application supplied for a writable SQLLEN. The address may be
            // unaligned when a bind offset shifts it.
            unsafe { write_bound_lengths(indicator, octet_length, 0, true) };
            return Ok(RowOutcome::Success);
        }

        let (value, truncated_cap) = apply_max_length(value, column.type_code, max_length);
        let interval_precision = layout.ard.map_or_else(IntervalPrecision::default, |ard| {
            ard_interval_precision(ard, column_number)
        });
        let mut conversion = match convert_with_interval_precision(
            &value,
            column,
            binding.target_type,
            binding.buffer_length,
            interval_precision,
        ) {
            Ok(conversion) => conversion,
            Err(error) => {
                diags.push(Severity::Error, error.sql_state, 0, error.message);
                return Err(BoundRow::Row(RowOutcome::Error));
            }
        };
        if truncated_cap.is_some() {
            conversion.warning = None;
        }

        // An indicator-only binding has a null target address; the write path
        // skips the data buffer. Otherwise the target address is non-null and
        // writable for the conversion the driver selected.
        let target_value = target_value as *mut u8;
        // SAFETY: forwarded from the caller; the target buffer (when present)
        // and indicator are the application's SQLBindCol contract.
        Ok(unsafe {
            write_bound_conversion(
                diags,
                binding,
                target_value,
                indicator,
                octet_length,
                conversion,
                truncated_cap.map(|cap| cap as SQLLEN),
            )
        })
    }
}

/// The bound-buffer placement and ARD snapshot for one row write.
#[derive(Clone, Copy)]
pub(crate) struct BoundRowLayout<'a> {
    pub(crate) bind_type: SQLLEN,
    pub(crate) offset: isize,
    pub(crate) row_index: usize,
    pub(crate) bookmark: Option<ColumnBinding>,
    pub(crate) ard: Option<&'a Descriptor>,
}

/// Write one converted bound column into the application's target buffers.
///
/// An indicator-only binding (`target_value` null) writes only the
/// length/indicator cells: the converted length or `SQL_NULL_DATA`, with no
/// data-buffer write and no truncation warning. Conversion still ran, so its
/// warnings and errors apply.
///
/// # Safety
///
/// `target_value` must be writable for the C type's size or `BufferLength`
/// bytes, or null for an indicator-only binding, and a non-zero
/// `indicator`/`octet_length` address must be writable for an `SQLLEN`.
unsafe fn write_bound_conversion(
    diags: &DiagSink,
    binding: &ColumnBinding,
    target_value: *mut u8,
    indicator: usize,
    octet_length: usize,
    conversion: Conversion<'_>,
    indicator_override: Option<SQLLEN>,
) -> RowOutcome {
    let mut outcome = RowOutcome::Success;
    let indicator_only = binding.is_indicator_only();
    let reported = |len: usize| indicator_override.unwrap_or(len as SQLLEN);
    match conversion.data {
        TargetData::Fixed(bytes) => {
            if !indicator_only {
                // SAFETY: a fixed target ignores BufferLength and the
                // application guarantees room for the C type's size.
                unsafe {
                    std::ptr::copy_nonoverlapping(bytes.as_ptr(), target_value, bytes.len());
                }
            }
            if indicator != 0 || octet_length != 0 {
                // SAFETY: as above, for the writable length cells. A bind
                // offset may leave them unaligned.
                unsafe {
                    write_bound_lengths(indicator, octet_length, reported(bytes.len()), false)
                };
            }
            if let Some(warning) = conversion.warning {
                push_conversion_warning(diags, warning);
                outcome = RowOutcome::SuccessWithInfo;
            }
        }
        TargetData::Binary(bytes) => {
            if indicator_only {
                if indicator != 0 || octet_length != 0 {
                    // SAFETY: as above, for the writable length cells. A bind
                    // offset may leave them unaligned.
                    unsafe {
                        write_bound_lengths(indicator, octet_length, reported(bytes.len()), false)
                    };
                }
                if let Some(warning) = conversion.warning {
                    push_conversion_warning(diags, warning);
                    outcome = RowOutcome::SuccessWithInfo;
                }
            } else {
                let capacity = usize::try_from(binding.buffer_length.max(0)).unwrap_or(0);
                let copied = capacity.min(bytes.len());
                if copied > 0 {
                    // SAFETY: the caller guarantees `BufferLength` writable
                    // bytes for a binary target, and `copied <= capacity`.
                    unsafe {
                        std::ptr::copy_nonoverlapping(bytes.as_ptr(), target_value, copied);
                    }
                }
                if indicator != 0 || octet_length != 0 {
                    // SAFETY: as above, for the writable length cells. A bind
                    // offset may leave them unaligned.
                    unsafe {
                        write_bound_lengths(indicator, octet_length, reported(bytes.len()), false)
                    };
                }
                if let Some(warning) = conversion.warning {
                    push_conversion_warning(diags, warning);
                    outcome = RowOutcome::SuccessWithInfo;
                }
                if copied < bytes.len() {
                    diags.truncated();
                    outcome = RowOutcome::SuccessWithInfo;
                }
            }
        }
        TargetData::Char(text) => {
            let encoded = if text.is_ascii() {
                Cow::Borrowed(text.as_bytes())
            } else {
                Cow::Owned(encode_ansi(&text))
            };
            if indicator_only {
                if indicator != 0 || octet_length != 0 {
                    // SAFETY: as above, for the writable length cells. A bind
                    // offset may leave them unaligned.
                    unsafe {
                        write_bound_lengths(indicator, octet_length, reported(encoded.len()), false)
                    };
                }
            } else {
                // SAFETY: the caller guarantees `buffer_length` writable bytes
                // for a character target.
                let truncated = unsafe {
                    write_bound_character(
                        target_value,
                        binding.buffer_length,
                        indicator,
                        octet_length,
                        encoded.as_ref(),
                        1,
                        indicator_override,
                    )
                };
                if truncated {
                    diags.truncated();
                    outcome = RowOutcome::SuccessWithInfo;
                }
            }
        }
        TargetData::Wchar(text) => {
            if indicator_only {
                let total = text.encode_utf16().count() * 2;
                if indicator != 0 || octet_length != 0 {
                    // SAFETY: as above, for the writable length cells. A bind
                    // offset may leave them unaligned.
                    unsafe { write_bound_lengths(indicator, octet_length, reported(total), false) };
                }
            } else {
                // SAFETY: as above, with UTF-16LE units written directly into
                // the application's buffer in one pass.
                let truncated = unsafe {
                    write_bound_utf16(
                        target_value,
                        binding.buffer_length,
                        indicator,
                        octet_length,
                        text.as_ref(),
                        indicator_override,
                    )
                };
                if truncated {
                    diags.truncated();
                    outcome = RowOutcome::SuccessWithInfo;
                }
            }
        }
    }
    outcome
}

/// Post a conversion warning with its reference message.
fn push_conversion_warning(diags: &DiagSink, warning: &'static str) {
    let message = if warning == SQL_STATE_FRACTIONAL_TRUNCATION {
        "Fractional truncation"
    } else {
        "Conversion warning"
    };
    diags.push(Severity::Warning, warning, 0, message);
}

/// The per-row result of writing one row's bound columns.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RowOutcome {
    Success,
    SuccessWithInfo,
    Error,
}

/// The reusable per-fetch outcome and row-status buffers.
///
/// A statement owns one so a repeated fetch reuses the allocations rather than
/// building a fresh `Vec` per call. The read path takes the buffers out for the
/// duration of one fetch and returns them, so no lock is held across I/O.
#[derive(Default)]
pub(crate) struct FetchScratch {
    pub(crate) outcomes: Vec<RowOutcome>,
    pub(crate) statuses: Vec<SQLUSMALLINT>,
    /// Per-row own-change marks (`SQL_ROW_UPDATED`/`SQL_ROW_DELETED`), parallel
    /// to `outcomes`; `None` means no own change.
    pub(crate) marks: Vec<Option<SQLUSMALLINT>>,
}

/// The outcome of one row's bound-column write.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BoundRow {
    /// The row converted, with or without a warning.
    Row(RowOutcome),
    /// A bound column or malformed sidecar value failed the whole call; the
    /// diagnostic is already recorded.
    FunctionError,
}

/// The status array for one fetched rowset.
///
/// One element per real row, then `SQL_ROW_NOROW` for the elements past the
/// end of the result set. The rows-fetched count is the number of real rows,
/// which includes error rows. `SQLExtendedFetch` reports a per-row warning as
/// `SQL_ROW_SUCCESS`, not `SQL_ROW_SUCCESS_WITH_INFO` (ADR 0010 decision 7).
#[cfg(test)]
pub(crate) fn rowset_statuses(
    outcomes: &[RowOutcome],
    rowset_size: usize,
    extended: bool,
) -> Vec<SQLUSMALLINT> {
    let mut statuses = Vec::with_capacity(rowset_size);
    fill_rowset_statuses(outcomes, &[], rowset_size, extended, &mut statuses);
    statuses
}

/// Fill a reusable buffer with one fetched rowset's status array.
///
/// `marks` carries the cursor's own per-row changes (`SQL_ROW_UPDATED` /
/// `SQL_ROW_DELETED`). A deleted row reports `SQL_ROW_DELETED`; an updated row
/// reports `SQL_ROW_UPDATED` unless its conversion warned or failed, which
/// keeps `SQL_ROW_SUCCESS_WITH_INFO`/`SQL_ROW_ERROR` over the update mark.
///
/// The buffer is cleared first, so a caller may pass the per-statement scratch
/// buffer and keep its capacity across calls.
pub(crate) fn fill_rowset_statuses(
    outcomes: &[RowOutcome],
    marks: &[Option<SQLUSMALLINT>],
    rowset_size: usize,
    extended: bool,
    statuses: &mut Vec<SQLUSMALLINT>,
) {
    statuses.clear();
    statuses.extend(outcomes.iter().enumerate().map(|(index, outcome)| {
        let base = match outcome {
            RowOutcome::Success => SQL_ROW_SUCCESS,
            RowOutcome::SuccessWithInfo if extended => SQL_ROW_SUCCESS,
            RowOutcome::SuccessWithInfo => SQL_ROW_SUCCESS_WITH_INFO,
            RowOutcome::Error => SQL_ROW_ERROR,
        };
        match marks.get(index).copied().flatten() {
            Some(SQL_ROW_DELETED) => SQL_ROW_DELETED,
            Some(SQL_ROW_UPDATED) if *outcome == RowOutcome::Success => SQL_ROW_UPDATED,
            _ => base,
        }
    }));
    statuses.resize(rowset_size, SQL_ROW_NOROW);
}

/// The return code for a fetched rowset.
///
/// A rowset whose every real row errored is `SQL_ERROR` (which preserves the
/// single-row case); any other warning or error is `SQL_SUCCESS_WITH_INFO`; an
/// all-success rowset is `SQL_SUCCESS`. An empty rowset is the caller's
/// `SQL_NO_DATA` case. `SQLExtendedFetch` reports an all-error rowset as
/// `SQL_SUCCESS_WITH_INFO`, not `SQL_ERROR` (ADR 0010 decision 7).
pub(crate) fn rowset_return_code(outcomes: &[RowOutcome], extended: bool) -> SQLRETURN {
    if outcomes.is_empty() {
        return SQL_NO_DATA;
    }
    if outcomes.iter().all(|outcome| *outcome == RowOutcome::Error) {
        return if extended {
            SQL_SUCCESS_WITH_INFO
        } else {
            SQL_ERROR
        };
    }
    if outcomes
        .iter()
        .any(|outcome| *outcome != RowOutcome::Success)
    {
        return SQL_SUCCESS_WITH_INFO;
    }
    SQL_SUCCESS
}

/// The address a bound buffer is written at on the current row, from the
/// reference formula `Bound Address + Binding Offset + ((Row Number - 1) x
/// Element Size)`.
///
/// The host passes the 0-based row index, so the element-size term is
/// `row_index x element_size`. A bound address of 0 (no indicator pointer)
/// stays 0 so the missing-indicator rule still fires.
pub(crate) fn bound_address(
    base: usize,
    offset: isize,
    element_size: SQLLEN,
    row_index: usize,
) -> usize {
    if base == 0 {
        return 0;
    }
    let row_term = (row_index as isize).wrapping_mul(element_size);
    (base as isize).wrapping_add(offset).wrapping_add(row_term) as usize
}

/// The row-wise stride of one bound buffer.
///
/// Row-wise binding (`bind_type > 0`) uses the bind type for both the data and
/// indicator buffers. Column-wise binding (`SQL_BIND_BY_COLUMN`) uses
/// `BufferLength` for a variable-length data target and the C type's size for a
/// fixed one; the indicator stride is the host's `sizeof(SQLLEN)` (8). The
/// reference words the column-wise indicator size as `sizeof(SQLINTEGER)`; this
/// host stores and reads an `SQLLEN`, matching `SQLBindCol`'s pointer type.
pub(crate) fn binding_element_size(
    bind_type: SQLLEN,
    target_type: SQLSMALLINT,
    buffer_length: SQLLEN,
    indicator: bool,
) -> SQLLEN {
    if bind_type > 0 {
        return bind_type;
    }
    if indicator {
        return std::mem::size_of::<SQLLEN>() as SQLLEN;
    }
    if is_variable_c_type(target_type) {
        buffer_length
    } else {
        CType::try_from(target_type)
            .ok()
            .and_then(CType::size)
            .unwrap_or(0) as SQLLEN
    }
}

/// Whether a C target is variable length, so column-wise binding uses
/// `BufferLength` as its element stride.
fn is_variable_c_type(target_type: SQLSMALLINT) -> bool {
    matches!(
        target_type,
        crate::odbc::convert::types::SQL_C_CHAR
            | crate::odbc::convert::types::SQL_C_WCHAR
            | crate::odbc::convert::types::SQL_C_BINARY
    )
}

/// The row-wise binding offset `SQLFetch` applies: the value stored at
/// `SQL_DESC_BIND_OFFSET_PTR`, or 0 when the binding is column-wise
/// (`bind_type` is not positive) or the pointer is null.
///
/// A negative pointed-to value subtracts. The pointer is dereferenced only for
/// row-wise binding.
///
/// # Safety
///
/// A non-null `offset_pointer` must point at a readable native integer. The
/// application owns the offset cell and the reference makes the resulting
/// buffer addresses its responsibility.
pub(crate) unsafe fn bind_offset(bind_type: SQLLEN, offset_pointer: usize) -> isize {
    if bind_type <= 0 || offset_pointer == 0 {
        return 0;
    }
    // SAFETY: forwarded from the caller.
    unsafe { *(offset_pointer as *const isize) }
}

/// Write the indicator and octet-length cells for one bound value.
///
/// Separate addresses follow the reference: the indicator reports
/// `SQL_NULL_DATA` (0 for non-NULL data) and the octet-length cell reports the
/// converted length. A NULL value writes `SQL_NULL_DATA` to the indicator only
/// and leaves a separate octet-length cell unmodified; a shared cell gets it.
///
/// # Safety
///
/// Each non-zero address must be writable for an `SQLLEN`.
unsafe fn write_bound_lengths(indicator: usize, octet_length: usize, value: SQLLEN, null: bool) {
    let separate = octet_length != 0 && octet_length != indicator;
    if null {
        if indicator != 0 {
            // SAFETY: the caller supplies a writable indicator cell; a bind
            // offset may leave it unaligned.
            unsafe { (indicator as *mut SQLLEN).write_unaligned(SQL_NULL_DATA) };
        }
        return;
    }
    if separate {
        if indicator != 0 {
            // SAFETY: as above.
            unsafe { (indicator as *mut SQLLEN).write_unaligned(0) };
        }
        // SAFETY: as above, for the separate octet-length cell.
        unsafe { (octet_length as *mut SQLLEN).write_unaligned(value) };
    } else if octet_length != 0 || indicator != 0 {
        let cell = match octet_length {
            0 => indicator,
            _ => octet_length,
        };
        // SAFETY: as above.
        unsafe { (cell as *mut SQLLEN).write_unaligned(value) };
    }
}

/// Write a complete encoded character target into a bound buffer.
///
/// Copies at most `BufferLength - unit` bytes to leave room for the
/// terminator, reports the full converted byte length in the length cells, and
/// returns whether the value was truncated. A buffer smaller than one unit
/// writes no terminator, matching the zero-length `SQLGetData` behavior.
unsafe fn write_bound_character(
    target_value: *mut u8,
    buffer_length: SQLLEN,
    indicator: usize,
    octet_length: usize,
    encoded: &[u8],
    unit: usize,
    indicator_override: Option<SQLLEN>,
) -> bool {
    let capacity_units = if buffer_length >= unit as SQLLEN {
        (buffer_length as usize / unit) - 1
    } else {
        0
    };
    let capacity_bytes = capacity_units * unit;
    let copied = capacity_bytes.min(encoded.len());

    if copied > 0 {
        // SAFETY: the caller guarantees the target buffer is writable for
        // `buffer_length` bytes, and `copied <= buffer_length`.
        unsafe {
            std::ptr::copy_nonoverlapping(encoded.as_ptr(), target_value, copied);
        }
    }
    if buffer_length >= unit as SQLLEN {
        // SAFETY: `copied <= capacity_bytes <= buffer_length - unit`, so the
        // terminator fits.
        unsafe { std::ptr::write_bytes(target_value.add(copied), 0, unit) };
    }
    if indicator != 0 || octet_length != 0 {
        // SAFETY: as above, for the writable length cells. A bind offset may
        // leave them unaligned.
        unsafe {
            write_bound_lengths(
                indicator,
                octet_length,
                indicator_override.unwrap_or(encoded.len() as SQLLEN),
                false,
            )
        };
    }

    copied < encoded.len() || buffer_length < unit as SQLLEN
}

/// Write UTF-16LE text straight into a bound `SQL_C_WCHAR` buffer in one pass,
/// computing the full byte length for the indicator as it goes.
///
/// # Safety
///
/// The caller guarantees the target buffer is writable for `buffer_length`
/// bytes when non-null, and non-zero `indicator`/`octet_length` addresses are
/// writable for an `SQLLEN`.
unsafe fn write_bound_utf16(
    target_value: *mut u8,
    buffer_length: SQLLEN,
    indicator: usize,
    octet_length: usize,
    text: &str,
    indicator_override: Option<SQLLEN>,
) -> bool {
    let capacity_bytes = if buffer_length >= 2 {
        ((buffer_length as usize / 2) - 1) * 2
    } else {
        0
    };
    let mut written = 0;
    let mut total = 0;
    for unit in text.encode_utf16() {
        total += 2;
        if written + 2 <= capacity_bytes {
            let bytes = unit.to_le_bytes();
            // SAFETY: the caller guarantees `buffer_length` writable bytes and
            // `written + 2 <= capacity_bytes <= buffer_length`.
            unsafe {
                std::ptr::copy_nonoverlapping(bytes.as_ptr(), target_value.add(written), 2);
            }
            written += 2;
        }
    }
    if buffer_length >= 2 {
        // SAFETY: `written <= capacity_bytes <= buffer_length - 2`, so the
        // terminator fits.
        unsafe { std::ptr::write_bytes(target_value.add(written), 0, 2) };
    }
    if indicator != 0 || octet_length != 0 {
        // SAFETY: as above, for the writable length cells. A bind offset may
        // leave them unaligned.
        unsafe {
            write_bound_lengths(
                indicator,
                octet_length,
                indicator_override.unwrap_or(total as SQLLEN),
                false,
            )
        };
    }
    written < total || buffer_length < 2
}

/// Write a converted `SQLGetData` value into the application's target.
///
/// # Safety
///
/// `target_value` must be writable for the bytes the chosen C target writes
/// (the C type's size for fixed targets, `buffer_length` for character
/// targets), and `length_or_indicator` must be null or writable.
/// Replace a `SQLGetData` indicator with an attribute- or cap-driven value.
///
/// # Safety
///
/// `length_or_indicator` must be null or writable as a `SQLLEN`.
unsafe fn write_indicator_override(length_or_indicator: *mut SQLLEN, value: SQLLEN) {
    if !length_or_indicator.is_null() {
        // SAFETY: the caller supplies a writable SQLLEN when non-null.
        unsafe { *length_or_indicator = value };
    }
}

/// Write a converted `SQLGetData` value into the application's target.
///
/// # Safety
///
/// `target_value` must be writable for the bytes the chosen C target writes
/// (the C type's size for fixed targets, `buffer_length` for character
/// targets), and `length_or_indicator` must be null or writable.
unsafe fn write_get_data_conversion_inner(
    read_state: &mut Option<ReadState>,
    diags: &DiagSink,
    target_value: SQLPOINTER,
    buffer_length: SQLLEN,
    length_or_indicator: *mut SQLLEN,
    fresh: bool,
    conversion: Conversion<'_>,
) -> SQLRETURN {
    match conversion.data {
        TargetData::Fixed(bytes) => {
            // SAFETY: the caller guarantees the fixed target is writable for
            // the C type's size, and the pointer was checked non-null.
            unsafe {
                std::ptr::copy_nonoverlapping(bytes.as_ptr(), target_value as *mut u8, bytes.len());
            }
            if !length_or_indicator.is_null() {
                // SAFETY: as above.
                unsafe { *length_or_indicator = bytes.len() as SQLLEN };
            }
            if let Some(state) = read_state.as_mut() {
                state.consumed = true;
            }
            if let Some(warning) = conversion.warning {
                diags.push(Severity::Warning, warning, 0, "Fractional truncation");
                return SQL_SUCCESS_WITH_INFO;
            }
            SQL_SUCCESS
        }
        TargetData::Binary(bytes) => {
            // SAFETY: the caller guarantees the binary target is writable
            // for `buffer_length` bytes.
            unsafe {
                write_binary(
                    read_state,
                    diags,
                    target_value,
                    buffer_length,
                    length_or_indicator,
                    &bytes,
                    conversion.warning,
                    fresh,
                )
            }
        }
        TargetData::Char(text) => {
            // Cache the whole encoded value so a continuation at the same
            // `BufferLength` slices it instead of re-encoding.
            if let Some(state) = read_state.as_mut() {
                state.encoded = Some(if text.is_ascii() {
                    text.as_bytes().to_vec()
                } else {
                    encode_ansi(&text)
                });
                state.warning = conversion.warning;
                state.validated_buffer_length = buffer_length;
                state.length_independent = conversion.length_independent;
                state.unit = 1;
            }
            // SAFETY: the caller guarantees the character target is writable
            // for `buffer_length` bytes.
            unsafe {
                write_character(
                    read_state,
                    diags,
                    target_value,
                    buffer_length,
                    length_or_indicator,
                    fresh,
                )
            }
        }
        TargetData::Wchar(text) => {
            // Cache the whole UTF-16LE value so a continuation at the same
            // `BufferLength` slices it instead of re-encoding.
            let mut encoded = Vec::with_capacity(text.encode_utf16().count() * 2);
            for unit in text.encode_utf16() {
                encoded.extend_from_slice(&unit.to_le_bytes());
            }
            if let Some(state) = read_state.as_mut() {
                state.encoded = Some(encoded);
                state.warning = conversion.warning;
                state.validated_buffer_length = buffer_length;
                state.length_independent = conversion.length_independent;
                state.unit = 2;
            }
            // SAFETY: as above, with UTF-16LE units.
            unsafe {
                write_character(
                    read_state,
                    diags,
                    target_value,
                    buffer_length,
                    length_or_indicator,
                    fresh,
                )
            }
        }
    }
}

/// Copy the next part of an encoded character target and report its
/// indicator, truncation warning, and consumption.
///
/// The whole encoded value and the conversion warning are read from the read
/// state's cache; a continuation slices it rather than receiving an owned
/// copy.
///
/// For a `SQL_C_CHAR` target (`unit` 1), the copy stops on a whole-character
/// boundary in the active ANSI code page: a two-byte character that does not
/// fit in `BufferLength - 1` bytes is held for the next call. On a single-byte
/// code page this is the plain byte prefix.
///
/// For a `SQL_C_WCHAR` target (`unit` 2), a part-read boundary that would end
/// after the high surrogate of a non-BMP code point backs off that unit so the
/// pair stays whole for the next call; the indicator and `01004` rule still
/// describe the bytes remaining at the start of the call.
unsafe fn write_character(
    read_state: &mut Option<ReadState>,
    diags: &DiagSink,
    target_value: SQLPOINTER,
    buffer_length: SQLLEN,
    length_or_indicator: *mut SQLLEN,
    fresh: bool,
) -> SQLRETURN {
    let Some(state) = read_state.as_mut() else {
        // The caller always installs the state before dispatching here.
        diags.set(
            SqlState::GeneralError,
            0,
            "Internal error: no SQLGetData read state",
        );
        return SQL_ERROR;
    };
    let unit = state.unit;
    let warning = state.warning;
    let Some(encoded) = state.encoded.as_deref() else {
        diags.set(
            SqlState::GeneralError,
            0,
            "Internal error: no cached character value",
        );
        return SQL_ERROR;
    };
    if state.offset > encoded.len() {
        // A malformed stream or a changed target cannot walk past the value.
        state.offset = encoded.len();
    }
    if !fresh && state.offset >= encoded.len() {
        state.consumed = true;
        diags.record_return(SQL_NO_DATA);
        return SQL_NO_DATA;
    }

    let offset = state.offset;
    let remaining = encoded.len() - offset;
    let capacity_units = if buffer_length >= unit as SQLLEN {
        (buffer_length as usize / unit) - 1
    } else {
        0
    };
    let capacity_bytes = capacity_units * unit;
    let mut copied = if unit == 1 {
        // ANSI part reads stop on an active-code-page character boundary; on a
        // single-byte code page this is the plain byte prefix.
        ansi_part_boundary(encoded, offset, capacity_bytes, is_ansi_lead_byte)
    } else {
        capacity_bytes.min(remaining)
    };

    // Pair safety: a `SQL_C_WCHAR` part read must not end after a high
    // surrogate when the value continues, so hold that unit for the next call.
    // A high surrogate that is the value's last unit is ordinary data.
    if unit == 2 && copied > 0 && copied < remaining {
        let last = offset + copied;
        let high = u16::from_le_bytes([encoded[last - 2], encoded[last - 1]]);
        if (0xD800..=0xDBFF).contains(&high) {
            copied -= 2;
        }
    }

    if copied > 0 {
        // SAFETY: the caller guarantees the target buffer is writable for
        // `buffer_length` bytes, and `copied <= buffer_length`.
        unsafe {
            std::ptr::copy_nonoverlapping(
                encoded.as_ptr().add(offset),
                target_value as *mut u8,
                copied,
            );
        }
    }
    if buffer_length >= unit as SQLLEN {
        // SAFETY: `copied <= capacity_bytes <= buffer_length - unit`, so the
        // terminator fits.
        unsafe {
            std::ptr::write_bytes((target_value as *mut u8).add(copied), 0, unit);
        }
    }
    state.offset += copied;
    if copied == remaining {
        state.consumed = true;
    }

    if !length_or_indicator.is_null() {
        // SAFETY: as above.
        unsafe { *length_or_indicator = remaining as SQLLEN };
    }

    // Warning precedence: fractional truncation (a conversion warning) is more
    // specific than right truncation.
    if let Some(warning) = warning {
        diags.push(Severity::Warning, warning, 0, "Fractional truncation");
        return SQL_SUCCESS_WITH_INFO;
    }
    if remaining > capacity_bytes || buffer_length < unit as SQLLEN {
        diags.truncated();
        return SQL_SUCCESS_WITH_INFO;
    }
    SQL_SUCCESS
}

/// Copy the next part of a `SQL_C_BINARY` value and report its indicator,
/// truncation warning, and consumption.
///
/// A binary target copies at most `BufferLength` bytes with no NUL terminator.
/// The indicator is the number of bytes available at the start of the call;
/// `01004` marks a call that returned fewer than that.
#[allow(clippy::too_many_arguments)]
unsafe fn write_binary(
    read_state: &mut Option<ReadState>,
    diags: &DiagSink,
    target_value: SQLPOINTER,
    buffer_length: SQLLEN,
    length_or_indicator: *mut SQLLEN,
    bytes: &[u8],
    warning: Option<&'static str>,
    fresh: bool,
) -> SQLRETURN {
    let Some(state) = read_state.as_mut() else {
        diags.set(
            SqlState::GeneralError,
            0,
            "Internal error: no SQLGetData read state",
        );
        return SQL_ERROR;
    };
    if state.offset > bytes.len() {
        state.offset = bytes.len();
    }
    if !fresh && state.offset >= bytes.len() {
        state.consumed = true;
        diags.record_return(SQL_NO_DATA);
        return SQL_NO_DATA;
    }

    let offset = state.offset;
    let remaining = bytes.len() - offset;
    let capacity = usize::try_from(buffer_length.max(0)).unwrap_or(0);
    let copied = capacity.min(remaining);
    if copied > 0 {
        // SAFETY: the caller guarantees the target buffer is writable for
        // `buffer_length` bytes, and `copied <= buffer_length`.
        unsafe {
            std::ptr::copy_nonoverlapping(
                bytes.as_ptr().add(offset),
                target_value as *mut u8,
                copied,
            );
        }
    }
    state.offset += copied;
    if copied == remaining {
        state.consumed = true;
    }

    if !length_or_indicator.is_null() {
        // SAFETY: as above.
        unsafe { *length_or_indicator = remaining as SQLLEN };
    }

    if let Some(warning) = warning {
        diags.push(Severity::Warning, warning, 0, "Fractional truncation");
        return SQL_SUCCESS_WITH_INFO;
    }
    if copied < remaining {
        diags.truncated();
        return SQL_SUCCESS_WITH_INFO;
    }
    SQL_SUCCESS
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use flex_odbc_proto::{
        Cell, Column, DateValue, Page, Result as ResultMeta, Row, TimeValue, TimestampValue, Value,
        value,
    };

    use super::{
        BoundRow, BoundRowLayout, CursorStep, CursorType, FetchOrientation, OrientationOutcome,
        ParameterReadTarget, ReadState, ResultSet, RowOutcome, RowsetPosition, RowsetStep,
        bind_offset, binding_element_size, bound_address, resolve_orientation, rowset_return_code,
        rowset_statuses,
    };
    use crate::odbc::convert::alloc_counter::count_allocations;
    use crate::odbc::convert::interval::IntervalPrecision;
    use crate::odbc::convert::types::{
        SQL_BIT, SQL_C_BINARY, SQL_C_CHAR, SQL_C_DOUBLE, SQL_C_SLONG, SQL_C_TYPE_TIMESTAMP,
        SQL_C_WCHAR, SQL_GUID, SQL_INTEGER, SQL_TYPE_DATE, SQL_TYPE_TIME, SQL_TYPE_TIMESTAMP,
        SQL_VARBINARY, SQL_WVARCHAR,
    };
    use crate::odbc::descriptor::ColumnBinding;
    use crate::odbc::diag::DiagSink;
    use crate::odbc::{
        SQL_ERROR, SQL_NO_DATA, SQL_NULL_DATA, SQL_ROW_NOROW, SQL_ROW_SUCCESS, SQL_SUCCESS,
        SQL_SUCCESS_WITH_INFO, SQLLEN, SQLPOINTER, SQLRETURN,
    };

    fn result() -> ResultMeta {
        ResultMeta {
            columns: vec![Column {
                name: "customer_id".to_owned(),
                ..Default::default()
            }],
        }
    }

    fn page(rows: usize, has_more: bool) -> Page {
        Page {
            rows: (0..rows).map(|_| Row::default()).collect(),
            has_more,
            ..Default::default()
        }
    }

    #[test]
    fn columns_returns_host_domain_columns_in_order() {
        let result_set = ResultSet::new(
            ResultMeta {
                columns: vec![
                    Column {
                        name: "customer_id".to_owned(),
                        type_code: 4,
                        ..Default::default()
                    },
                    Column {
                        name: "customer_name".to_owned(),
                        type_code: 12,
                        ..Default::default()
                    },
                ],
            },
            page(0, false),
        );

        let columns = result_set.columns();
        assert_eq!(columns.len(), 2);
        assert_eq!(columns[0].name, "customer_id");
        assert_eq!(columns[0].type_code, 4);
        assert_eq!(columns[1].name, "customer_name");
        assert_eq!(columns[1].type_code, 12);
    }

    #[test]
    fn column_names_yields_every_name_in_order() {
        let result_set = ResultSet::new(
            ResultMeta {
                columns: vec![
                    Column {
                        name: "alpha".to_owned(),
                        ..Default::default()
                    },
                    Column {
                        name: "beta".to_owned(),
                        ..Default::default()
                    },
                    Column {
                        name: "gamma".to_owned(),
                        ..Default::default()
                    },
                ],
            },
            page(0, false),
        );

        let names: Vec<&str> = result_set.column_names().collect();
        assert_eq!(names, ["alpha", "beta", "gamma"]);
        assert_eq!(names.len(), result_set.columns().len());
    }

    #[test]
    fn column_type_code_returns_the_code_or_none_out_of_range() {
        let result_set = ResultSet::new(
            ResultMeta {
                columns: vec![
                    Column {
                        name: "alpha".to_owned(),
                        type_code: 12,
                        ..Default::default()
                    },
                    Column {
                        name: "beta".to_owned(),
                        type_code: -7,
                        ..Default::default()
                    },
                ],
            },
            page(0, false),
        );

        assert_eq!(result_set.column_type_code(0), Some(12));
        assert_eq!(result_set.column_type_code(1), Some(-7));
        assert_eq!(result_set.column_type_code(2), None);
        assert_eq!(result_set.column_type_code(99), None);
    }

    #[test]
    fn returns_every_buffered_row_then_no_data() {
        let mut result_set = ResultSet::new(result(), page(2, false));

        assert_eq!(result_set.cursor.advance(), CursorStep::Row);
        assert_eq!(result_set.cursor.advance(), CursorStep::Row);
        assert_eq!(result_set.cursor.advance(), CursorStep::NoData);
        assert_eq!(result_set.cursor.advance(), CursorStep::NoData);
    }

    #[test]
    fn finishing_releases_the_page_rows_and_read_state() {
        let mut result_set = ResultSet::new(result(), page(2, false));
        assert_eq!(result_set.cursor.advance(), CursorStep::Row);
        assert_eq!(result_set.cursor.advance(), CursorStep::Row);
        result_set.cursor.read_state = Some(read_state());

        assert_eq!(result_set.cursor.advance(), CursorStep::NoData);
        assert!(result_set.cursor.page.rows.is_empty());
        assert_eq!(result_set.cursor.page.rows.capacity(), 0);
        assert_eq!(result_set.cursor.read_state, None);
        assert!(!result_set.cursor.page.has_more);
        assert_eq!(result_set.cursor.row_number(), 2);
        assert_eq!(result_set.cursor.advance(), CursorStep::NoData);
    }

    #[test]
    fn the_row_limit_finish_releases_the_page_rows() {
        let mut result_set = ResultSet::with_limit(result(), page(3, false), 2);
        assert_eq!(result_set.cursor.advance(), CursorStep::Row);
        assert_eq!(result_set.cursor.advance(), CursorStep::Row);
        result_set.cursor.read_state = Some(read_state());

        assert_eq!(result_set.cursor.advance(), CursorStep::NoData);
        assert!(result_set.cursor.page.rows.is_empty());
        assert_eq!(result_set.cursor.read_state, None);
        assert_eq!(result_set.cursor.row_number(), 2);
        assert_eq!(result_set.cursor.advance(), CursorStep::NoData);
    }

    #[test]
    fn releasing_consumed_forward_only_rows_keeps_page_state() {
        let mut initial = page(1, true);
        initial.first_row = 1;
        initial.row_count = 5;
        let mut result_set = ResultSet::new(result(), initial);
        assert_eq!(result_set.cursor.advance(), CursorStep::Row);
        assert_eq!(result_set.cursor.advance(), CursorStep::More);
        let current = result_set.cursor.current_row().cloned();
        let state = Some(read_state());
        result_set.cursor.read_state = state.clone();
        result_set.cursor.mark_row_deleted_in_place(4);

        result_set.cursor.release_consumed_page();

        assert!(result_set.cursor.page.rows.is_empty());
        assert_eq!(result_set.cursor.page.rows.capacity(), 0);
        assert!(result_set.cursor.page.has_more);
        assert_eq!(result_set.cursor.page.first_row, 1);
        assert_eq!(result_set.cursor.page.row_count, 5);
        assert!(!result_set.cursor.exhausted);
        assert_eq!(result_set.cursor.next_row, 1);
        assert_eq!(result_set.cursor.delivered, 1);
        assert_eq!(result_set.cursor.limit, None);
        assert_eq!(result_set.cursor.read_state, state);
        assert_eq!(result_set.cursor.current_row(), current.as_ref());
        assert_eq!(result_set.cursor.row_number(), 1);
        assert!(result_set.cursor.current_is_valid());
        assert!(result_set.cursor.row_is_deleted(4));
        assert_eq!(result_set.cursor.advance(), CursorStep::More);
        assert_eq!(
            result_set
                .cursor
                .needs_page(CursorType::ForwardOnly, 0, 0, 1),
            Some(0)
        );

        assert!(
            result_set
                .cursor
                .absorb(page(2, false), CursorType::ForwardOnly, 0)
                .expect("absorb continuation page")
        );
        assert_eq!(result_set.cursor.advance(), CursorStep::Row);
        assert_eq!(result_set.cursor.row_number(), 2);
        assert_eq!(result_set.cursor.advance(), CursorStep::Row);
        assert_eq!(result_set.cursor.row_number(), 3);
        assert_eq!(result_set.cursor.advance(), CursorStep::NoData);
    }

    #[test]
    fn max_rows_stops_the_cursor_within_a_page() {
        let mut result_set = ResultSet::with_limit(result(), page(3, false), 2);

        assert_eq!(result_set.cursor.advance(), CursorStep::Row);
        assert_eq!(result_set.cursor.row_number(), 1);
        assert_eq!(result_set.cursor.advance(), CursorStep::Row);
        assert_eq!(result_set.cursor.row_number(), 2);
        assert_eq!(result_set.cursor.advance(), CursorStep::NoData);
        assert_eq!(result_set.cursor.advance(), CursorStep::NoData);
        // The cursor never asks for a page the limit cannot use.
        assert_eq!(result_set.cursor.row_number(), 2);
    }

    #[test]
    fn max_rows_trims_a_returned_page_and_stops_at_the_limit() {
        let mut result_set = ResultSet::with_limit(result(), page(1, true), 2);
        assert_eq!(result_set.cursor.advance(), CursorStep::Row);
        assert_eq!(result_set.cursor.advance(), CursorStep::More);

        // The next page carries more rows than the limit allows; the extra rows
        // are dropped and the cursor reports the end instead of asking again.
        assert_eq!(
            result_set.cursor.replace_page(page(3, true)),
            CursorStep::Row
        );
        assert_eq!(result_set.cursor.row_number(), 2);
        assert_eq!(result_set.cursor.page.rows.len(), 1);
        assert_eq!(result_set.cursor.advance(), CursorStep::NoData);
        assert!(result_set.cursor.page.rows.is_empty());
        assert!(!result_set.cursor.page.has_more);
    }

    #[test]
    fn zero_max_rows_is_unlimited() {
        let mut result_set = ResultSet::with_limit(result(), page(2, false), 0);
        assert_eq!(result_set.cursor.advance(), CursorStep::Row);
        assert_eq!(result_set.cursor.advance(), CursorStep::Row);
        assert_eq!(result_set.cursor.advance(), CursorStep::NoData);
        assert_eq!(result_set.cursor.row_number(), 2);
    }

    #[test]
    fn asks_for_more_rows_at_the_end_of_a_page() {
        let mut result_set = ResultSet::new(result(), page(1, true));

        assert_eq!(result_set.cursor.advance(), CursorStep::Row);
        assert_eq!(result_set.cursor.advance(), CursorStep::More);
        assert_eq!(result_set.cursor.advance(), CursorStep::More);
    }

    #[test]
    fn an_empty_page_is_exhausted() {
        let mut result_set = ResultSet::new(result(), page(0, false));

        assert_eq!(result_set.cursor.advance(), CursorStep::NoData);
        assert_eq!(result_set.cursor.advance(), CursorStep::NoData);
    }

    #[test]
    fn replacing_a_page_consumes_its_first_row_and_keeps_the_result() {
        let mut result_set = ResultSet::new(result(), page(1, true));
        assert_eq!(result_set.cursor.advance(), CursorStep::Row);

        assert_eq!(
            result_set.cursor.replace_page(page(2, false)),
            CursorStep::Row
        );
        assert_eq!(result_set.cursor.next_row, 1);
        assert_eq!(result_set.result.columns.len(), 1);
        assert_eq!(result_set.cursor.advance(), CursorStep::Row);
        assert_eq!(result_set.cursor.advance(), CursorStep::NoData);
    }

    #[test]
    fn replacing_with_an_empty_page_is_no_data() {
        let mut result_set = ResultSet::new(result(), page(1, true));
        assert_eq!(result_set.cursor.advance(), CursorStep::Row);

        assert_eq!(
            result_set.cursor.replace_page(page(0, true)),
            CursorStep::NoData
        );
        assert!(result_set.cursor.exhausted);
        assert_eq!(result_set.cursor.advance(), CursorStep::NoData);
    }

    #[test]
    fn loading_an_empty_page_with_more_stops_the_page_loop() {
        let mut result_set = ResultSet::new(result(), page(1, true));
        assert_eq!(result_set.cursor.advance(), CursorStep::Row);
        assert!(result_set.cursor.current_row().is_some());
        assert_eq!(result_set.cursor.advance(), CursorStep::More);
        // An empty page reports no rows even when `has_more` is set, so the
        // fetch loop stops rather than asking again without bound. It also
        // ends the result set and clears the prior current row.
        assert!(!result_set.cursor.load_page(page(0, true)));
        assert!(result_set.cursor.exhausted);
        assert!(result_set.cursor.current_row().is_none());
        assert_eq!(result_set.cursor.advance(), CursorStep::NoData);
    }

    fn read_state() -> ReadState {
        ReadState {
            column: 0,
            target_type: 1,
            offset: 3,
            consumed: false,
            encoded: None,
            warning: None,
            validated_buffer_length: 0,
            length_independent: false,
            unit: 0,
            source_cap: None,
        }
    }

    #[test]
    fn advancing_to_a_new_row_resets_the_get_data_offset() {
        let mut result_set = ResultSet::new(result(), page(2, false));
        assert_eq!(result_set.cursor.advance(), CursorStep::Row);
        result_set.cursor.read_state = Some(read_state());

        assert_eq!(result_set.cursor.advance(), CursorStep::Row);
        assert_eq!(result_set.cursor.read_state, None);
    }

    #[test]
    fn replacing_a_page_resets_the_get_data_offset() {
        let mut result_set = ResultSet::new(result(), page(1, true));
        assert_eq!(result_set.cursor.advance(), CursorStep::Row);
        result_set.cursor.read_state = Some(read_state());

        assert_eq!(
            result_set.cursor.replace_page(page(1, false)),
            CursorStep::Row
        );
        assert_eq!(result_set.cursor.read_state, None);
    }

    fn text_result(type_code: i32) -> ResultMeta {
        ResultMeta {
            columns: vec![Column {
                name: "value".to_owned(),
                type_code,
                column_size: 64,
                ..Default::default()
            }],
        }
    }

    fn one_cell(kind: value::Kind) -> Page {
        Page {
            rows: vec![Row {
                bookmark: 0,
                cells: vec![Cell {
                    null: false,
                    value: Some(Value { kind: Some(kind) }),
                }],
            }],
            has_more: false,
            ..Default::default()
        }
    }

    fn positioned(result: ResultMeta, page: Page) -> ResultSet {
        let mut result_set = ResultSet::new(result, page);
        assert_eq!(result_set.cursor.advance(), CursorStep::Row);
        result_set
    }

    fn binding(target: usize, buffer_length: SQLLEN, indicator: usize) -> ColumnBinding {
        ColumnBinding {
            target_type: SQL_C_CHAR,
            target_value: target,
            buffer_length,
            indicator,
            octet_length: indicator,
        }
    }

    /// Write the positioned row through the per-row API and map its outcome to
    /// the single-row return code these tests assert.
    fn write_current(
        result_set: &ResultSet,
        diags: &DiagSink,
        bindings: &[(usize, ColumnBinding)],
        bind_type: SQLLEN,
        offset: isize,
    ) -> SQLRETURN {
        let row = result_set
            .cursor
            .current_row()
            .expect("a positioned row")
            .clone();
        // SAFETY: each test sizes its buffers for its bindings.
        match unsafe {
            result_set.write_bound_row(
                diags,
                &row,
                bindings,
                BoundRowLayout {
                    bind_type,
                    offset,
                    row_index: 0,
                    bookmark: None,
                    ard: None,
                },
                0,
            )
        } {
            BoundRow::Row(RowOutcome::Success) => SQL_SUCCESS,
            BoundRow::Row(RowOutcome::SuccessWithInfo) => SQL_SUCCESS_WITH_INFO,
            BoundRow::Row(RowOutcome::Error) | BoundRow::FunctionError => SQL_ERROR,
        }
    }

    /// Write one bound column of the positioned row, borrowing the row so a
    /// clone is not counted, and return its outcome with the allocation count.
    fn count_bound_write(
        result_set: &ResultSet,
        diags: &DiagSink,
        target_type: i16,
        data: &mut [u8],
        buffer_length: SQLLEN,
        indicator: &mut SQLLEN,
    ) -> (BoundRow, usize) {
        let row = result_set.cursor.current_row().expect("a positioned row");
        let mut column_binding = binding(
            data.as_mut_ptr() as usize,
            buffer_length,
            indicator as *mut SQLLEN as usize,
        );
        column_binding.target_type = target_type;
        let bindings = [(1usize, column_binding)];
        count_allocations(|| {
            // SAFETY: each test sizes its buffers for its binding.
            unsafe {
                result_set.write_bound_row(
                    diags,
                    row,
                    &bindings,
                    BoundRowLayout {
                        bind_type: 0,
                        offset: 0,
                        row_index: 0,
                        bookmark: None,
                        ard: None,
                    },
                    0,
                )
            }
        })
    }

    /// Call `get_data_defaults` for column 1 and return its return code with
    /// the allocation count.
    fn counted_get_data(
        result_set: &mut ResultSet,
        diags: &DiagSink,
        target_type: i16,
        target: SQLPOINTER,
        buffer_length: SQLLEN,
        indicator: *mut SQLLEN,
    ) -> (SQLRETURN, usize) {
        count_allocations(|| {
            // SAFETY: each test sizes its target buffer for its binding.
            unsafe {
                result_set.get_data_defaults(
                    diags,
                    1,
                    target_type,
                    target,
                    buffer_length,
                    indicator,
                )
            }
        })
    }

    #[test]
    fn bound_character_columns_write_text_and_the_converted_length() {
        let diags = DiagSink::new();
        let result_set = positioned(
            text_result(-9),
            one_cell(value::Kind::Text("Alice".to_owned())),
        );
        let mut data = [0xFFu8; 64];
        let mut indicator: SQLLEN = 0;
        let bindings = [(
            1,
            binding(
                data.as_mut_ptr() as usize,
                64,
                &mut indicator as *mut SQLLEN as usize,
            ),
        )];

        // SAFETY: the buffers are sized for the binding above.
        let return_code = write_current(&result_set, &diags, &bindings, 0, 0);

        assert_eq!(return_code, SQL_SUCCESS);
        assert_eq!(indicator, 5);
        assert_eq!(&data[..6], b"Alice\0");
    }

    #[test]
    fn separate_indicator_and_octet_length_buffers_split_the_report() {
        let diags = DiagSink::new();
        let result_set = positioned(
            text_result(-9),
            one_cell(value::Kind::Text("Alice".to_owned())),
        );
        let mut data = [0xFFu8; 64];
        let mut indicator: SQLLEN = -7;
        let mut length: SQLLEN = -7;
        let mut separate = binding(
            data.as_mut_ptr() as usize,
            64,
            &mut indicator as *mut SQLLEN as usize,
        );
        separate.octet_length = &mut length as *mut SQLLEN as usize;
        let bindings = [(1, separate)];

        // SAFETY: the buffers are sized for the binding above.
        let return_code = write_current(&result_set, &diags, &bindings, 0, 0);

        assert_eq!(return_code, SQL_SUCCESS);
        // A separate indicator cell reports only SQL_NULL_DATA; the length
        // cell carries the converted length.
        assert_eq!(indicator, 0);
        assert_eq!(length, 5);
        assert_eq!(&data[..6], b"Alice\0");
    }

    #[test]
    fn separate_indicator_and_octet_length_buffers_leave_the_length_cell_on_null_data() {
        let diags = DiagSink::new();
        let result_set = positioned(text_result(-9), null_cell_page());
        let mut data = [0xFFu8; 64];
        let mut indicator: SQLLEN = 0;
        let mut length: SQLLEN = 0;
        let mut separate = binding(
            data.as_mut_ptr() as usize,
            64,
            &mut indicator as *mut SQLLEN as usize,
        );
        separate.octet_length = &mut length as *mut SQLLEN as usize;
        let bindings = [(1, separate)];
        // SAFETY: the buffers are sized for the binding above.
        let return_code = write_current(&result_set, &diags, &bindings, 0, 0);
        assert_eq!(return_code, SQL_SUCCESS);
        assert_eq!(indicator, SQL_NULL_DATA);
        assert_eq!(length, 0, "a NULL cell leaves the length cell alone");
        assert_eq!(data, [0xFFu8; 64], "a NULL cell leaves the data untouched");
    }

    #[test]
    fn separate_octet_length_buffer_keeps_its_sentinel_on_null_data() {
        let diags = DiagSink::new();
        let result_set = positioned(text_result(-9), null_cell_page());
        let mut data = [0xFFu8; 64];
        let mut indicator: SQLLEN = 0;
        let mut length: SQLLEN = 77;
        let mut separate = binding(
            data.as_mut_ptr() as usize,
            64,
            &mut indicator as *mut SQLLEN as usize,
        );
        separate.octet_length = &mut length as *mut SQLLEN as usize;
        let bindings = [(1, separate)];
        // SAFETY: the buffers are sized for the binding above.
        let return_code = write_current(&result_set, &diags, &bindings, 0, 0);
        assert_eq!(return_code, SQL_SUCCESS);
        assert_eq!(indicator, SQL_NULL_DATA);
        assert_eq!(length, 77, "a NULL cell leaves the length cell alone");
    }

    #[test]
    fn separate_indicator_and_octet_length_buffers_split_a_fixed_target() {
        let diags = DiagSink::new();
        let result_set = positioned(
            text_result(i32::from(SQL_INTEGER)),
            one_cell(value::Kind::Integer(1)),
        );
        let mut data = [0u8; 4];
        let mut indicator: SQLLEN = -7;
        let mut length: SQLLEN = -7;
        let mut separate = binding(
            data.as_mut_ptr() as usize,
            4,
            &mut indicator as *mut SQLLEN as usize,
        );
        separate.target_type = SQL_C_SLONG;
        separate.octet_length = &mut length as *mut SQLLEN as usize;
        let bindings = [(1, separate)];

        // SAFETY: the buffers are sized for the binding above.
        let return_code = write_current(&result_set, &diags, &bindings, 0, 0);

        assert_eq!(return_code, SQL_SUCCESS);
        assert_eq!(indicator, 0);
        assert_eq!(length, 4);
        assert_eq!(data, 1_i32.to_le_bytes());
    }

    #[test]
    fn bound_character_truncation_reports_the_full_length_and_01004() {
        let diags = DiagSink::new();
        let result_set = positioned(
            text_result(-9),
            one_cell(value::Kind::Text("Alice".to_owned())),
        );
        let mut data = [0xFFu8; 3];
        let mut indicator: SQLLEN = 0;
        let bindings = [(
            1,
            binding(
                data.as_mut_ptr() as usize,
                3,
                &mut indicator as *mut SQLLEN as usize,
            ),
        )];

        // SAFETY: the buffers are sized for the binding above.
        let return_code = write_current(&result_set, &diags, &bindings, 0, 0);

        assert_eq!(return_code, SQL_SUCCESS_WITH_INFO);
        assert_eq!(indicator, 5);
        assert_eq!(&data, b"Al\0");
        assert_eq!(diags.records()[0].state_str(), "01004");
    }

    #[test]
    fn bound_wchar_truncation_reports_the_full_length_and_01004() {
        let diags = DiagSink::new();
        let result_set = positioned(
            text_result(-9),
            one_cell(value::Kind::Text("Alice".to_owned())),
        );
        // Two UTF-16 units: one character plus the terminator.
        let mut data = [0xFFu8; 4];
        let mut indicator: SQLLEN = 0;
        let mut column_binding = binding(
            data.as_mut_ptr() as usize,
            4,
            &mut indicator as *mut SQLLEN as usize,
        );
        column_binding.target_type = SQL_C_WCHAR;
        let bindings = [(1, column_binding)];

        // SAFETY: the buffers are sized for the binding above.
        let return_code = write_current(&result_set, &diags, &bindings, 0, 0);

        assert_eq!(return_code, SQL_SUCCESS_WITH_INFO);
        assert_eq!(indicator, 10);
        assert_eq!(data, [0x41, 0x00, 0x00, 0x00]);
        assert_eq!(diags.records()[0].state_str(), "01004");
    }

    #[test]
    fn bound_wchar_max_length_reports_the_source_cap() {
        let diags = DiagSink::new();
        let result_set = positioned(
            text_result(-9),
            one_cell(value::Kind::Text("Alice".to_owned())),
        );
        let mut data = [0xFFu8; 64];
        let mut indicator: SQLLEN = 0;
        let mut column_binding = binding(
            data.as_mut_ptr() as usize,
            64,
            &mut indicator as *mut SQLLEN as usize,
        );
        column_binding.target_type = SQL_C_WCHAR;
        let bindings = [(1, column_binding)];
        let row = result_set
            .cursor
            .current_row()
            .expect("a positioned row")
            .clone();

        // SAFETY: the buffers are sized for the binding above.
        let outcome = unsafe {
            result_set.write_bound_row(
                &diags,
                &row,
                &bindings,
                BoundRowLayout {
                    bind_type: 0,
                    offset: 0,
                    row_index: 0,
                    bookmark: None,
                    ard: None,
                },
                3,
            )
        };

        assert_eq!(outcome, BoundRow::Row(RowOutcome::Success));
        // The indicator carries the source-byte cap, while the bound data is
        // the truncated value in UTF-16LE.
        assert_eq!(indicator, 3);
        assert_eq!(
            &data[..8],
            &[0x41, 0x00, 0x6c, 0x00, 0x69, 0x00, 0x00, 0x00]
        );
        assert!(diags.records().is_empty());
    }

    #[test]
    fn max_length_truncates_binary_bound_fetch_and_get_data() {
        let source = value::Kind::Binary(vec![0x00, 0x01, 0xff]);
        let result = text_result(i32::from(SQL_VARBINARY));

        // Bound fetch: the source-byte cap slices the borrowed bytes and the
        // indicator reports the cap without a truncation warning.
        let diags = DiagSink::new();
        let result_set = positioned(result.clone(), one_cell(source.clone()));
        let mut data = [0xFFu8; 16];
        let mut indicator: SQLLEN = 0;
        let mut column_binding = binding(
            data.as_mut_ptr() as usize,
            16,
            &mut indicator as *mut SQLLEN as usize,
        );
        column_binding.target_type = SQL_C_BINARY;
        let bindings = [(1, column_binding)];
        let row = result_set
            .cursor
            .current_row()
            .expect("a positioned row")
            .clone();
        // SAFETY: the buffers are sized for the binding above.
        let outcome = unsafe {
            result_set.write_bound_row(
                &diags,
                &row,
                &bindings,
                BoundRowLayout {
                    bind_type: 0,
                    offset: 0,
                    row_index: 0,
                    bookmark: None,
                    ard: None,
                },
                2,
            )
        };
        assert_eq!(outcome, BoundRow::Row(RowOutcome::Success));
        assert_eq!(indicator, 2);
        assert_eq!(&data[..2], &[0x00, 0x01]);
        assert!(diags.records().is_empty());

        // A bound buffer smaller than the capped value warns 01004 and keeps
        // the attribute indicator.
        let diags = DiagSink::new();
        let result_set = positioned(result.clone(), one_cell(source.clone()));
        let mut small = [0xFFu8; 1];
        let mut small_indicator: SQLLEN = 0;
        let mut small_binding = binding(
            small.as_mut_ptr() as usize,
            1,
            &mut small_indicator as *mut SQLLEN as usize,
        );
        small_binding.target_type = SQL_C_BINARY;
        let bindings = [(1, small_binding)];
        let row = result_set
            .cursor
            .current_row()
            .expect("a positioned row")
            .clone();
        // SAFETY: the buffers are sized for the binding above.
        let outcome = unsafe {
            result_set.write_bound_row(
                &diags,
                &row,
                &bindings,
                BoundRowLayout {
                    bind_type: 0,
                    offset: 0,
                    row_index: 0,
                    bookmark: None,
                    ard: None,
                },
                2,
            )
        };
        assert_eq!(outcome, BoundRow::Row(RowOutcome::SuccessWithInfo));
        assert_eq!(small_indicator, 2);
        assert_eq!(&small, &[0x00]);
        assert_eq!(diags.records()[0].state_str(), "01004");

        // SQLGetData: the capped bytes and the attribute indicator.
        let diags = DiagSink::new();
        let mut result_set = positioned(result.clone(), one_cell(source.clone()));
        let mut data = [0xFFu8; 16];
        let mut indicator: SQLLEN = 0;
        // SAFETY: the target buffer and indicator are sized for the target.
        let return_code = unsafe {
            result_set.get_data(
                &diags,
                1,
                ParameterReadTarget {
                    target_type: SQL_C_BINARY,
                    target_value: data.as_mut_ptr() as SQLPOINTER,
                    buffer_length: 16,
                    length_or_indicator: &mut indicator as *mut SQLLEN,
                },
                IntervalPrecision::default(),
                2,
            )
        };
        assert_eq!(return_code, SQL_SUCCESS);
        assert_eq!(indicator, 2);
        assert_eq!(&data[..2], &[0x00, 0x01]);
        assert!(diags.records().is_empty());

        // A too-small SQLGetData buffer also warns 01004 with the cap
        // indicator.
        let diags = DiagSink::new();
        let mut result_set = positioned(result, one_cell(source));
        let mut small = [0xFFu8; 1];
        let mut small_indicator: SQLLEN = 0;
        // SAFETY: the target buffer and indicator are sized for the target.
        let return_code = unsafe {
            result_set.get_data(
                &diags,
                1,
                ParameterReadTarget {
                    target_type: SQL_C_BINARY,
                    target_value: small.as_mut_ptr() as SQLPOINTER,
                    buffer_length: 1,
                    length_or_indicator: &mut small_indicator as *mut SQLLEN,
                },
                IntervalPrecision::default(),
                2,
            )
        };
        assert_eq!(return_code, SQL_SUCCESS_WITH_INFO);
        assert_eq!(small_indicator, 2);
        assert_eq!(&small, &[0x00]);
        assert_eq!(diags.records()[0].state_str(), "01004");
    }

    #[test]
    fn indicator_only_binding_writes_the_indicator_and_no_data() {
        // Character target: the converted length, no data buffer.
        let diags = DiagSink::new();
        let result_set = positioned(
            text_result(-9),
            one_cell(value::Kind::Text("Alice".to_owned())),
        );
        let mut indicator: SQLLEN = 77;
        let bindings = [(
            1,
            ColumnBinding {
                target_type: SQL_C_CHAR,
                target_value: 0,
                buffer_length: 64,
                indicator: &mut indicator as *mut SQLLEN as usize,
                octet_length: &mut indicator as *mut SQLLEN as usize,
            },
        )];
        // SAFETY: the indicator cell is live; an indicator-only binding has no
        // data buffer.
        let return_code = write_current(&result_set, &diags, &bindings, 0, 0);
        assert_eq!(return_code, SQL_SUCCESS);
        assert_eq!(indicator, 5);
        assert!(diags.records().is_empty());

        // Fixed target: the C type's size.
        let diags = DiagSink::new();
        let result_set = positioned(text_result(4), one_cell(value::Kind::Integer(1)));
        let mut indicator: SQLLEN = 77;
        let bindings = [(
            1,
            ColumnBinding {
                target_type: SQL_C_SLONG,
                target_value: 0,
                buffer_length: 0,
                indicator: &mut indicator as *mut SQLLEN as usize,
                octet_length: &mut indicator as *mut SQLLEN as usize,
            },
        )];
        // SAFETY: the indicator cell is live; an indicator-only binding has no
        // data buffer.
        let return_code = write_current(&result_set, &diags, &bindings, 0, 0);
        assert_eq!(return_code, SQL_SUCCESS);
        assert_eq!(indicator, 4);

        // Wide target: UTF-16 bytes.
        let diags = DiagSink::new();
        let result_set = positioned(
            text_result(-9),
            one_cell(value::Kind::Text("Alice".to_owned())),
        );
        let mut indicator: SQLLEN = 77;
        let bindings = [(
            1,
            ColumnBinding {
                target_type: SQL_C_WCHAR,
                target_value: 0,
                buffer_length: 64,
                indicator: &mut indicator as *mut SQLLEN as usize,
                octet_length: &mut indicator as *mut SQLLEN as usize,
            },
        )];
        // SAFETY: the indicator cell is live; an indicator-only binding has no
        // data buffer.
        let return_code = write_current(&result_set, &diags, &bindings, 0, 0);
        assert_eq!(return_code, SQL_SUCCESS);
        assert_eq!(indicator, 10);

        // Binary target: the full converted length.
        let diags = DiagSink::new();
        let result_set = positioned(
            text_result(-2),
            one_cell(value::Kind::Binary(vec![0, 1, 0xff])),
        );
        let mut indicator: SQLLEN = 77;
        let bindings = [(
            1,
            ColumnBinding {
                target_type: SQL_C_BINARY,
                target_value: 0,
                buffer_length: 16,
                indicator: &mut indicator as *mut SQLLEN as usize,
                octet_length: &mut indicator as *mut SQLLEN as usize,
            },
        )];
        // SAFETY: the indicator cell is live; an indicator-only binding has no
        // data buffer.
        let return_code = write_current(&result_set, &diags, &bindings, 0, 0);
        assert_eq!(return_code, SQL_SUCCESS);
        assert_eq!(indicator, 3);

        // NULL cell: SQL_NULL_DATA.
        let diags = DiagSink::new();
        let result_set = positioned(
            text_result(4),
            Page {
                rows: vec![Row {
                    bookmark: 0,
                    cells: vec![Cell {
                        null: true,
                        ..Default::default()
                    }],
                }],
                has_more: false,
                ..Default::default()
            },
        );
        let mut indicator: SQLLEN = 77;
        let bindings = [(
            1,
            ColumnBinding {
                target_type: SQL_C_SLONG,
                target_value: 0,
                buffer_length: 0,
                indicator: &mut indicator as *mut SQLLEN as usize,
                octet_length: &mut indicator as *mut SQLLEN as usize,
            },
        )];
        // SAFETY: the indicator cell is live; an indicator-only binding has no
        // data buffer.
        let return_code = write_current(&result_set, &diags, &bindings, 0, 0);
        assert_eq!(return_code, SQL_SUCCESS);
        assert_eq!(indicator, SQL_NULL_DATA);
    }

    #[test]
    fn indicator_only_binding_does_not_truncate_a_small_buffer() {
        let diags = DiagSink::new();
        let result_set = positioned(
            text_result(-9),
            one_cell(value::Kind::Text("Alice".to_owned())),
        );
        let mut indicator: SQLLEN = 77;
        let bindings = [(
            1,
            ColumnBinding {
                target_type: SQL_C_CHAR,
                target_value: 0,
                buffer_length: 3,
                indicator: &mut indicator as *mut SQLLEN as usize,
                octet_length: &mut indicator as *mut SQLLEN as usize,
            },
        )];
        // SAFETY: the indicator cell is live; an indicator-only binding has no
        // data buffer.
        let return_code = write_current(&result_set, &diags, &bindings, 0, 0);
        assert_eq!(return_code, SQL_SUCCESS);
        assert_eq!(indicator, 5);
        assert!(
            diags.records().is_empty(),
            "no 01004 for an indicator-only binding"
        );

        // The same rule holds for a binary target.
        let diags = DiagSink::new();
        let result_set = positioned(
            text_result(-2),
            one_cell(value::Kind::Binary(vec![0, 1, 0xff])),
        );
        let mut indicator: SQLLEN = 77;
        let bindings = [(
            1,
            ColumnBinding {
                target_type: SQL_C_BINARY,
                target_value: 0,
                buffer_length: 2,
                indicator: &mut indicator as *mut SQLLEN as usize,
                octet_length: &mut indicator as *mut SQLLEN as usize,
            },
        )];
        // SAFETY: the indicator cell is live; an indicator-only binding has no
        // data buffer.
        let return_code = write_current(&result_set, &diags, &bindings, 0, 0);
        assert_eq!(return_code, SQL_SUCCESS);
        assert_eq!(indicator, 3);
        assert!(diags.records().is_empty());
    }

    #[test]
    fn indicator_only_binding_still_runs_conversion() {
        // Fractional truncation still warns 01S07 and reports the converted
        // size.
        let diags = DiagSink::new();
        let result_set = positioned(
            text_result(12),
            one_cell(value::Kind::Text("1234.56".to_owned())),
        );
        let mut indicator: SQLLEN = 77;
        let bindings = [(
            1,
            ColumnBinding {
                target_type: SQL_C_SLONG,
                target_value: 0,
                buffer_length: 0,
                indicator: &mut indicator as *mut SQLLEN as usize,
                octet_length: &mut indicator as *mut SQLLEN as usize,
            },
        )];
        // SAFETY: the indicator cell is live; an indicator-only binding has no
        // data buffer.
        let return_code = write_current(&result_set, &diags, &bindings, 0, 0);
        assert_eq!(return_code, SQL_SUCCESS_WITH_INFO);
        assert_eq!(indicator, 4);
        assert_eq!(diags.records()[0].state_str(), "01S07");

        // An invalid numeric conversion still fails the fetch.
        let diags = DiagSink::new();
        let result_set = positioned(
            text_result(12),
            one_cell(value::Kind::Text("12x".to_owned())),
        );
        let mut indicator: SQLLEN = 77;
        let bindings = [(
            1,
            ColumnBinding {
                target_type: SQL_C_SLONG,
                target_value: 0,
                buffer_length: 0,
                indicator: &mut indicator as *mut SQLLEN as usize,
                octet_length: &mut indicator as *mut SQLLEN as usize,
            },
        )];
        // SAFETY: the indicator cell is live; an indicator-only binding has no
        // data buffer.
        let return_code = write_current(&result_set, &diags, &bindings, 0, 0);
        assert_eq!(return_code, SQL_ERROR);
        assert_eq!(diags.records()[0].state_str(), "22018");
    }

    #[test]
    fn indicator_only_binding_keeps_the_separate_length_rule() {
        let diags = DiagSink::new();
        let result_set = positioned(
            text_result(-9),
            one_cell(value::Kind::Text("Alice".to_owned())),
        );
        let mut indicator: SQLLEN = -7;
        let mut length: SQLLEN = -7;
        let bindings = [(
            1,
            ColumnBinding {
                target_type: SQL_C_CHAR,
                target_value: 0,
                buffer_length: 64,
                indicator: &mut indicator as *mut SQLLEN as usize,
                octet_length: &mut length as *mut SQLLEN as usize,
            },
        )];
        // SAFETY: the indicator and length cells are live; an indicator-only
        // binding has no data buffer.
        let return_code = write_current(&result_set, &diags, &bindings, 0, 0);
        assert_eq!(return_code, SQL_SUCCESS);
        assert_eq!(indicator, 0);
        assert_eq!(length, 5);
    }

    #[test]
    fn fixed_bound_columns_ignore_the_buffer_length() {
        let diags = DiagSink::new();
        let result_set = positioned(text_result(4), one_cell(value::Kind::Integer(1)));
        let mut data = [0u8; 4];
        let mut indicator: SQLLEN = 0;
        let bindings = [(
            1,
            ColumnBinding {
                target_type: SQL_C_SLONG,
                target_value: data.as_mut_ptr() as usize,
                buffer_length: 0,
                indicator: &mut indicator as *mut SQLLEN as usize,
                octet_length: &mut indicator as *mut SQLLEN as usize,
            },
        )];

        // SAFETY: the buffers are sized for the binding above.
        let return_code = write_current(&result_set, &diags, &bindings, 0, 0);

        assert_eq!(return_code, SQL_SUCCESS);
        assert_eq!(indicator, 4);
        assert_eq!(data, 1_i32.to_le_bytes());
    }

    #[test]
    fn bound_binary_from_a_fractional_time_warns_01s07() {
        let diags = DiagSink::new();
        let result_set = positioned(
            text_result(i32::from(SQL_TYPE_TIME)),
            one_cell(value::Kind::Time(TimeValue {
                hour: 10,
                minute: 30,
                second: 15,
                nanosecond: 123_456_700,
            })),
        );
        let mut data = [0xFFu8; 6];
        let mut indicator: SQLLEN = 0;
        let bindings = [(
            1,
            ColumnBinding {
                target_type: SQL_C_BINARY,
                target_value: data.as_mut_ptr() as usize,
                buffer_length: 6,
                indicator: &mut indicator as *mut SQLLEN as usize,
                octet_length: &mut indicator as *mut SQLLEN as usize,
            },
        )];

        // SAFETY: the buffers are sized for the binding above.
        let return_code = write_current(&result_set, &diags, &bindings, 0, 0);

        // The 6-byte SQL_C_TYPE_TIME image drops the fractional part, so the
        // bound fetch reports the same 01S07 SQLGetData does.
        assert_eq!(return_code, SQL_SUCCESS_WITH_INFO);
        assert_eq!(indicator, 6);
        assert_eq!(data, [0x0a, 0x00, 0x1e, 0x00, 0x0f, 0x00]);
        assert!(
            diags
                .records()
                .iter()
                .any(|record| record.state_str() == "01S07")
        );
    }

    #[test]
    fn a_null_cell_uses_the_indicator_and_requires_one() {
        let diags = DiagSink::new();
        let result_set = positioned(
            text_result(4),
            Page {
                rows: vec![Row {
                    bookmark: 0,
                    cells: vec![Cell {
                        null: true,
                        ..Default::default()
                    }],
                }],
                has_more: false,
                ..Default::default()
            },
        );

        let mut data = [0xAAu8; 4];
        let mut indicator: SQLLEN = 0;
        let with_indicator = [(
            1,
            ColumnBinding {
                target_type: SQL_C_SLONG,
                target_value: data.as_mut_ptr() as usize,
                buffer_length: 0,
                indicator: &mut indicator as *mut SQLLEN as usize,
                octet_length: &mut indicator as *mut SQLLEN as usize,
            },
        )];
        // SAFETY: the buffers are sized for the binding above.
        let return_code = write_current(&result_set, &diags, &with_indicator, 0, 0);
        assert_eq!(return_code, SQL_SUCCESS);
        assert_eq!(indicator, SQL_NULL_DATA);
        assert_eq!(data, [0xAA; 4], "a NULL cell leaves the data buffer alone");

        let without_indicator = [(
            1,
            ColumnBinding {
                indicator: 0,
                octet_length: 0,
                ..with_indicator[0].1
            },
        )];
        // SAFETY: the target buffer is sized for the fixed target; the missing
        // indicator is the condition under test.
        let return_code = write_current(&result_set, &diags, &without_indicator, 0, 0);
        assert_eq!(return_code, SQL_ERROR);
        assert_eq!(diags.records()[0].state_str(), "22002");
    }

    #[test]
    fn null_bind_offset_uses_the_bound_addresses() {
        assert_eq!(unsafe { bind_offset(0, 0) }, 0);
        assert_eq!(bound_address(0x1000, 0, 0, 0), 0x1000);
    }

    #[test]
    fn bind_offset_shifts_data_and_indicator_addresses() {
        let diags = DiagSink::new();
        let result_set = positioned(
            text_result(-9),
            one_cell(value::Kind::Text("Alice".to_owned())),
        );
        let mut data = [0xFFu8; 128];
        let mut indicators = [7isize; 3];
        let bindings = [(
            1,
            binding(
                data.as_mut_ptr() as usize + 8,
                64,
                std::ptr::addr_of_mut!(indicators[1]) as usize,
            ),
        )];

        // A row-wise bind type of 32 with an offset of 8 writes at data + 16
        // and indicator + 8; the row-1 element-size term contributes nothing.
        let return_code = write_current(&result_set, &diags, &bindings, 32, 8);

        assert_eq!(return_code, SQL_SUCCESS);
        assert_eq!(
            &data[..16],
            &[0xFF; 16],
            "the unshifted bytes stay untouched"
        );
        assert_eq!(&data[16..22], b"Alice\0");
        assert_eq!(indicators[0], 7);
        assert_eq!(indicators[1], 7, "the unshifted indicator stays untouched");
        assert_eq!(indicators[2], 5);
    }

    #[test]
    fn bind_offset_is_ignored_in_column_wise_mode() {
        // A non-zero offset cell is never read for a column-wise binding (bind
        // type 0): SQLFetch passes offset 0 and the bound addresses are used.
        let offset_cell = 8isize;
        assert_eq!(
            unsafe { bind_offset(0, std::ptr::addr_of!(offset_cell) as usize) },
            0
        );

        let diags = DiagSink::new();
        let result_set = positioned(
            text_result(-9),
            one_cell(value::Kind::Text("Alice".to_owned())),
        );
        let mut data = [0xFFu8; 8];
        let mut indicator: SQLLEN = 0;
        let bindings = [(
            1,
            binding(
                data.as_mut_ptr() as usize,
                data.len() as SQLLEN,
                std::ptr::addr_of_mut!(indicator) as usize,
            ),
        )];

        let return_code = write_current(&result_set, &diags, &bindings, 0, 0);

        assert_eq!(return_code, SQL_SUCCESS);
        assert_eq!(&data[..6], b"Alice\0");
        assert_eq!(indicator, 5);
    }

    #[test]
    fn row_wise_element_size_does_not_shift_a_single_row_fetch() {
        // The reference formula's element-size term is (Row Number - 1), which
        // is 0 for a single-row fetch whatever the row-wise bind type.
        assert_eq!(bound_address(0x1000, 0, 32, 0), 0x1000);
    }

    #[test]
    fn bound_address_applies_the_row_index() {
        // The host passes a 0-based row index: the element-size term is
        // index x element size, and a zero bound address stays zero.
        assert_eq!(bound_address(0x1000, 0, 32, 0), 0x1000);
        assert_eq!(bound_address(0x1000, 0, 32, 2), 0x1040);
        assert_eq!(bound_address(0, 8, 32, 2), 0);
    }

    #[test]
    fn bind_offset_applies_to_every_row() {
        // The row-wise offset is added once per row, including row index 0.
        let offset = 8;
        let element = 16;
        assert_eq!(bound_address(0x1000, offset, element, 0), 0x1008);
        assert_eq!(bound_address(0x1000, offset, element, 1), 0x1018);
        assert_eq!(bound_address(0x1000, offset, element, 2), 0x1028);
    }

    #[test]
    fn column_wise_element_sizes() {
        // Variable-length data uses BufferLength; fixed data uses the C type's
        // size; the indicator uses the native SQLLEN size (8).
        assert_eq!(binding_element_size(0, SQL_C_CHAR, 64, false), 64);
        assert_eq!(binding_element_size(0, SQL_C_WCHAR, 64, false), 64);
        assert_eq!(binding_element_size(0, SQL_C_SLONG, 0, false), 4);
        assert_eq!(binding_element_size(0, SQL_C_DOUBLE, 0, false), 8);
        assert_eq!(binding_element_size(0, SQL_C_TYPE_TIMESTAMP, 0, false), 16);
        assert_eq!(binding_element_size(0, SQL_C_CHAR, 64, true), 8);
        // Row-wise binding uses the bind type for both buffers.
        assert_eq!(binding_element_size(32, SQL_C_CHAR, 64, false), 32);
        assert_eq!(binding_element_size(32, SQL_C_CHAR, 64, true), 32);
    }

    fn collect_rowset(result_set: &mut ResultSet, rowset_size: usize) -> Vec<Row> {
        let mut rows = Vec::new();
        while rows.len() < rowset_size {
            match result_set.cursor.advance() {
                CursorStep::Row => rows.push(
                    result_set
                        .cursor
                        .current_row()
                        .expect("a consumed row")
                        .clone(),
                ),
                CursorStep::More | CursorStep::NoData => break,
            }
        }
        rows
    }

    #[test]
    fn rowset_stops_at_end_and_marks_norow() {
        let mut result_set = ResultSet::new(result(), page(2, false));
        let rows = collect_rowset(&mut result_set, 3);
        assert_eq!(rows.len(), 2);
        let statuses = rowset_statuses(&[RowOutcome::Success, RowOutcome::Success], 3, false);
        assert_eq!(statuses, [0, 0, 3]);

        // A fetch that starts past the last row is NoData.
        assert_eq!(result_set.cursor.advance(), CursorStep::NoData);
        assert!(result_set.cursor.current_row().is_none());
    }

    #[test]
    fn rowset_counts_rows_fetched() {
        // Error rows are counted; SQL_ROW_NOROW is not.
        let outcomes = [RowOutcome::Error, RowOutcome::Success, RowOutcome::Error];
        let statuses = rowset_statuses(&outcomes, 5, false);
        assert_eq!(statuses, [5, 0, 5, 3, 3]);
        assert_eq!(outcomes.len(), 3);
    }

    #[test]
    fn max_rows_caps_a_rowset() {
        let mut result_set = ResultSet::with_limit(result(), page(6, false), 2);
        let rows = collect_rowset(&mut result_set, 3);
        assert_eq!(rows.len(), 2);
        assert_eq!(result_set.cursor.row_number(), 2);
        assert_eq!(result_set.cursor.advance(), CursorStep::NoData);
    }

    #[test]
    fn rowset_return_codes_distinguish_all_errors() {
        assert_eq!(rowset_return_code(&[], false), SQL_NO_DATA);
        assert_eq!(
            rowset_return_code(&[RowOutcome::Success, RowOutcome::Success], false),
            SQL_SUCCESS
        );
        assert_eq!(
            rowset_return_code(&[RowOutcome::Success, RowOutcome::SuccessWithInfo], false),
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(
            rowset_return_code(&[RowOutcome::Error, RowOutcome::Success], false),
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(
            rowset_return_code(&[RowOutcome::Error, RowOutcome::Error], false),
            SQL_ERROR
        );
        // SQLExtendedFetch: an all-error rowset is a warning, not an error,
        // and a per-row warning keeps SQL_ROW_SUCCESS.
        assert_eq!(
            rowset_return_code(&[RowOutcome::Error, RowOutcome::Error], true),
            SQL_SUCCESS_WITH_INFO
        );
        assert_eq!(
            rowset_statuses(&[RowOutcome::Success, RowOutcome::SuccessWithInfo], 3, true),
            [SQL_ROW_SUCCESS, SQL_ROW_SUCCESS, SQL_ROW_NOROW]
        );
    }

    #[test]
    fn getdata_is_blocked_while_a_rowset_is_positioned() {
        let mut result_set = ResultSet::new(result(), page(1, false));
        assert!(!result_set.getdata_blocked(3), "no row is positioned yet");
        assert_eq!(result_set.cursor.advance(), CursorStep::Row);
        assert!(result_set.getdata_blocked(3), "forward-only block rowset");
        assert!(!result_set.getdata_blocked(1), "the size is back to 1");

        let mut static_set =
            ResultSet::from_page(result(), static_page(2, 1, 2, false), 0, CursorType::Static)
                .expect("a valid initial page");
        assert!(!static_set.getdata_blocked(3), "no row is positioned yet");
        assert_eq!(static_set.cursor.advance(), CursorStep::Row);
        assert!(
            !static_set.getdata_blocked(3),
            "a scrollable block rowset reads the positioned row"
        );
    }

    #[test]
    fn bind_offset_reads_the_current_value_each_fetch() {
        let first = 0isize;
        assert_eq!(
            unsafe { bind_offset(32, std::ptr::addr_of!(first) as usize) },
            0
        );
        let second = 8isize;
        assert_eq!(
            unsafe { bind_offset(32, std::ptr::addr_of!(second) as usize) },
            8
        );
        let negative = -8isize;
        assert_eq!(
            unsafe { bind_offset(32, std::ptr::addr_of!(negative) as usize) },
            -8
        );
    }

    #[test]
    fn bind_offset_preserves_null_and_truncation_rules() {
        let diags = DiagSink::new();
        let null_result = positioned(
            text_result(4),
            Page {
                rows: vec![Row {
                    bookmark: 0,
                    cells: vec![Cell {
                        null: true,
                        ..Default::default()
                    }],
                }],
                has_more: false,
                ..Default::default()
            },
        );
        let mut data = [0xAAu8; 128];
        let mut indicators = [7isize; 3];
        let null_bindings = [(
            1,
            ColumnBinding {
                target_type: SQL_C_SLONG,
                target_value: data.as_mut_ptr() as usize + 8,
                buffer_length: 0,
                indicator: std::ptr::addr_of_mut!(indicators[1]) as usize,
                octet_length: std::ptr::addr_of_mut!(indicators[1]) as usize,
            },
        )];
        // SAFETY: the shifted data buffer and indicator are in bounds.
        let return_code = write_current(&null_result, &diags, &null_bindings, 32, 8);
        assert_eq!(return_code, SQL_SUCCESS);
        assert_eq!(indicators[2], SQL_NULL_DATA);
        assert_eq!(data, [0xAAu8; 128], "a NULL cell leaves the data alone");

        let truncating = positioned(
            text_result(-9),
            one_cell(value::Kind::Text("Alice".to_owned())),
        );
        let truncation_bindings = [(
            1,
            binding(
                data.as_mut_ptr() as usize + 8,
                3,
                std::ptr::addr_of_mut!(indicators[1]) as usize,
            ),
        )];
        // SAFETY: the shifted character buffer and indicator are in bounds.
        let return_code = write_current(&truncating, &diags, &truncation_bindings, 32, 8);
        assert_eq!(return_code, SQL_SUCCESS_WITH_INFO);
        assert_eq!(&data[16..19], b"Al\0");
        assert_eq!(indicators[2], 5);
        assert_eq!(diags.records()[0].state_str(), "01004");
    }

    #[test]
    fn negative_bind_offset_subtracts() {
        assert_eq!(bound_address(0x1000, -8, 0, 0), 0x0FF8);
    }

    #[test]
    fn reading_a_null_column_consumes_it_and_the_next_read_is_no_data() {
        let diags = DiagSink::new();
        let mut result_set = positioned(
            text_result(4),
            Page {
                rows: vec![Row {
                    bookmark: 0,
                    cells: vec![Cell {
                        null: true,
                        ..Default::default()
                    }],
                }],
                has_more: false,
                ..Default::default()
            },
        );
        let mut data = [0xAAu8; 4];
        let mut indicator: SQLLEN = 0;

        // SAFETY: the fixed target is writable for its C type's size and the
        // indicator is a live SQLLEN.
        let return_code = unsafe {
            result_set.get_data_defaults(
                &diags,
                1,
                SQL_C_SLONG,
                data.as_mut_ptr() as SQLPOINTER,
                0,
                &mut indicator,
            )
        };
        assert_eq!((return_code, indicator), (SQL_SUCCESS, SQL_NULL_DATA));
        assert_eq!(data, [0xAA; 4], "a NULL cell leaves the data buffer alone");

        // SAFETY: as above; the repeated read returns before writing.
        let return_code = unsafe {
            result_set.get_data_defaults(
                &diags,
                1,
                SQL_C_SLONG,
                data.as_mut_ptr() as SQLPOINTER,
                0,
                &mut indicator,
            )
        };
        assert_eq!(return_code, SQL_NO_DATA);
        assert_eq!(indicator, SQL_NULL_DATA);

        // A different target type does not restart a consumed column.
        let mut text = [0xFFu8; 8];
        // SAFETY: the character target holds 8 bytes and the indicator is live.
        let return_code = unsafe {
            result_set.get_data_defaults(
                &diags,
                1,
                SQL_C_CHAR,
                text.as_mut_ptr() as SQLPOINTER,
                8,
                &mut indicator,
            )
        };
        assert_eq!(return_code, SQL_NO_DATA);
        assert_eq!(text, [0xFF; 8], "a consumed column writes nothing");
    }

    fn null_cell_page() -> Page {
        Page {
            rows: vec![Row {
                bookmark: 0,
                cells: vec![Cell {
                    null: true,
                    ..Default::default()
                }],
            }],
            has_more: false,
            ..Default::default()
        }
    }

    #[test]
    fn a_null_cell_without_an_indicator_is_22002() {
        let diags = DiagSink::new();
        let mut result_set = positioned(text_result(4), null_cell_page());
        let mut data = [0xAAu8; 8];

        // SAFETY: the character target holds 8 bytes; the indicator pointer is
        // intentionally null, which the reference rejects for NULL data.
        let return_code = unsafe {
            result_set.get_data_defaults(
                &diags,
                1,
                SQL_C_CHAR,
                data.as_mut_ptr() as SQLPOINTER,
                8,
                std::ptr::null_mut(),
            )
        };
        assert_eq!(return_code, SQL_ERROR);
        assert_eq!(diags.records()[0].state_str(), "22002");
        assert_eq!(data, [0xAA; 8], "the failed read writes nothing");

        // The failed call does not consume the column: a retry with an
        // indicator still reports SQL_NULL_DATA.
        let mut indicator: SQLLEN = 0;
        // SAFETY: the character target and indicator are live.
        let return_code = unsafe {
            result_set.get_data_defaults(
                &diags,
                1,
                SQL_C_CHAR,
                data.as_mut_ptr() as SQLPOINTER,
                8,
                &mut indicator,
            )
        };
        assert_eq!((return_code, indicator), (SQL_SUCCESS, SQL_NULL_DATA));
    }

    #[test]
    fn a_consumed_null_cell_answers_no_data_before_the_indicator_check() {
        let diags = DiagSink::new();
        let mut result_set = positioned(text_result(4), null_cell_page());
        let mut data = [0xAAu8; 8];
        let mut indicator: SQLLEN = 0;

        // SAFETY: the character target and indicator are live.
        let return_code = unsafe {
            result_set.get_data_defaults(
                &diags,
                1,
                SQL_C_CHAR,
                data.as_mut_ptr() as SQLPOINTER,
                8,
                &mut indicator,
            )
        };
        assert_eq!((return_code, indicator), (SQL_SUCCESS, SQL_NULL_DATA));

        // The consumed-column check runs first, so a second call with no
        // indicator is SQL_NO_DATA rather than 22002.
        // SAFETY: the target is writable; the indicator is intentionally null.
        let return_code = unsafe {
            result_set.get_data_defaults(
                &diags,
                1,
                SQL_C_CHAR,
                data.as_mut_ptr() as SQLPOINTER,
                8,
                std::ptr::null_mut(),
            )
        };
        assert_eq!(return_code, SQL_NO_DATA);
    }

    #[test]
    fn a_null_character_target_is_hy009_at_any_buffer_length() {
        for buffer_length in [64, 0] {
            let diags = DiagSink::new();
            let mut result_set = positioned(text_result(4), one_cell(value::Kind::Integer(1)));

            // SAFETY: the target pointer is intentionally null; the driver
            // rejects it before writing.
            let return_code = unsafe {
                result_set.get_data_defaults(
                    &diags,
                    1,
                    SQL_C_CHAR,
                    std::ptr::null_mut(),
                    buffer_length,
                    std::ptr::null_mut(),
                )
            };
            assert_eq!(return_code, SQL_ERROR, "buffer length {buffer_length}");
            assert_eq!(diags.records()[0].state_str(), "HY009");
        }
    }

    #[test]
    fn wchar_part_read_holds_a_split_surrogate_pair() {
        // "ab😀cd" is six UTF-16LE units (12 bytes); an 8-byte buffer has room
        // for three units, but the third is the high surrogate of the pair.
        let mut result_set = positioned(
            text_result(-9),
            one_cell(value::Kind::Text("ab😀cd".to_owned())),
        );
        let mut data = [0xFFu8; 8];
        let mut indicator: SQLLEN = 0;

        let diags = DiagSink::new();
        // SAFETY: the target holds 8 bytes and the indicator is live.
        let return_code = unsafe {
            result_set.get_data_defaults(
                &diags,
                1,
                SQL_C_WCHAR,
                data.as_mut_ptr() as SQLPOINTER,
                8,
                &mut indicator,
            )
        };
        assert_eq!(return_code, SQL_SUCCESS_WITH_INFO);
        assert_eq!(indicator, 12);
        assert_eq!(&data[..6], &[0x61, 0x00, 0x62, 0x00, 0x00, 0x00]);
        assert_eq!(&data[6..], &[0xFF, 0xFF], "the held pair is not written");
        assert_eq!(diags.records()[0].state_str(), "01004");

        let diags = DiagSink::new();
        // SAFETY: as above.
        let return_code = unsafe {
            result_set.get_data_defaults(
                &diags,
                1,
                SQL_C_WCHAR,
                data.as_mut_ptr() as SQLPOINTER,
                8,
                &mut indicator,
            )
        };
        assert_eq!(return_code, SQL_SUCCESS_WITH_INFO);
        assert_eq!(indicator, 8);
        assert_eq!(&data, &[0x3d, 0xd8, 0x00, 0xde, 0x63, 0x00, 0x00, 0x00]);
        assert_eq!(diags.records()[0].state_str(), "01004");

        let diags = DiagSink::new();
        // SAFETY: as above.
        let return_code = unsafe {
            result_set.get_data_defaults(
                &diags,
                1,
                SQL_C_WCHAR,
                data.as_mut_ptr() as SQLPOINTER,
                8,
                &mut indicator,
            )
        };
        assert_eq!(return_code, SQL_SUCCESS);
        assert_eq!(indicator, 2);
        assert_eq!(&data[..4], &[0x64, 0x00, 0x00, 0x00]);
    }

    #[test]
    fn wchar_part_read_with_one_unit_capacity_writes_only_the_terminator() {
        // "😀" is one pair; a 4-byte buffer holds only one unit, so the pair is
        // held and the call writes just the NUL terminator.
        let mut result_set = positioned(
            text_result(-9),
            one_cell(value::Kind::Text("😀".to_owned())),
        );
        let mut data = [0xFFu8; 4];
        let mut indicator: SQLLEN = 0;

        let diags = DiagSink::new();
        // SAFETY: the target holds 4 bytes and the indicator is live.
        let return_code = unsafe {
            result_set.get_data_defaults(
                &diags,
                1,
                SQL_C_WCHAR,
                data.as_mut_ptr() as SQLPOINTER,
                4,
                &mut indicator,
            )
        };
        assert_eq!(return_code, SQL_SUCCESS_WITH_INFO);
        assert_eq!(indicator, 4);
        assert_eq!(&data, &[0x00, 0x00, 0xFF, 0xFF]);
        assert_eq!(diags.records()[0].state_str(), "01004");

        let mut data = [0xFFu8; 6];
        let mut indicator: SQLLEN = 0;
        let diags = DiagSink::new();
        // SAFETY: the target holds 6 bytes and the indicator is live.
        let return_code = unsafe {
            result_set.get_data_defaults(
                &diags,
                1,
                SQL_C_WCHAR,
                data.as_mut_ptr() as SQLPOINTER,
                6,
                &mut indicator,
            )
        };
        assert_eq!(return_code, SQL_SUCCESS);
        assert_eq!(indicator, 4);
        assert_eq!(&data, &[0x3d, 0xd8, 0x00, 0xde, 0x00, 0x00]);
    }

    fn static_page(rows: usize, first_row: u64, row_count: u64, has_more: bool) -> Page {
        Page {
            rows: (0..rows).map(|_| Row::default()).collect(),
            has_more,
            first_row,
            row_count,
        }
    }

    fn numbered_page(rows: usize, first_row: u64, row_count: u64, has_more: bool) -> Page {
        Page {
            rows: (0..rows)
                .map(|index| Row {
                    cells: Vec::new(),
                    bookmark: first_row + index as u64,
                })
                .collect(),
            has_more,
            first_row,
            row_count,
        }
    }

    fn text_row(bookmark: u64, text: &str) -> Row {
        Row {
            cells: vec![Cell {
                null: false,
                value: Some(Value {
                    kind: Some(value::Kind::Text(text.to_owned())),
                }),
            }],
            bookmark,
        }
    }

    fn static_text_result(
        rows: Vec<Row>,
        first_row: u64,
        row_count: u64,
        has_more: bool,
    ) -> ResultSet {
        ResultSet::from_page(
            result(),
            Page {
                rows,
                has_more,
                first_row,
                row_count,
            },
            0,
            CursorType::Static,
        )
        .expect("a valid static page")
    }

    #[test]
    fn a_static_cursor_records_the_snapshot_and_pages_by_absolute_row() {
        let mut result_set =
            ResultSet::from_page(result(), static_page(2, 1, 4, true), 0, CursorType::Static)
                .expect("a valid initial page");
        assert_eq!(result_set.cursor_type, CursorType::Static);
        assert_eq!(result_set.cursor.first_row, 1);
        assert_eq!(result_set.cursor.last_result_row, 4);
        assert_eq!(result_set.cursor.next_start_row(), 1);

        assert_eq!(result_set.cursor.advance(), CursorStep::Row);
        assert_eq!(result_set.cursor.advance(), CursorStep::Row);
        assert_eq!(result_set.cursor.advance(), CursorStep::More);
        assert_eq!(result_set.cursor.next_start_row(), 3);

        assert!(
            result_set
                .cursor
                .load_page_at(static_page(2, 3, 4, false), 3)
                .expect("a valid addressed page")
        );
        assert_eq!(result_set.cursor.first_row, 3);
        assert_eq!(result_set.cursor.last_result_row, 4);
        assert_eq!(result_set.cursor.advance(), CursorStep::Row);
        assert_eq!(result_set.cursor.advance(), CursorStep::Row);
        assert_eq!(result_set.cursor.advance(), CursorStep::NoData);
    }

    #[test]
    fn a_static_cursor_clamps_its_row_count_to_the_limit() {
        let result_set =
            ResultSet::from_page(result(), static_page(2, 1, 10, true), 4, CursorType::Static)
                .expect("a valid initial page");
        assert_eq!(result_set.cursor.last_result_row, 4);
    }

    #[test]
    fn a_sidecar_that_ignores_row_limit_is_trimmed_not_rejected() {
        // Ten rows with a reported row count of ten under a limit of four is
        // consistent; the host trims delivery and records the clamped count.
        let mut result_set = ResultSet::from_page(
            result(),
            static_page(10, 1, 10, false),
            4,
            CursorType::Static,
        )
        .expect("a sidecar that ignores the limit is still a valid page");
        assert_eq!(result_set.cursor.last_result_row, 4);

        for row in 1..=4 {
            assert_eq!(result_set.cursor.advance(), CursorStep::Row, "row {row}");
        }
        assert_eq!(result_set.cursor.advance(), CursorStep::NoData);
        assert_eq!(result_set.cursor.row_number(), 4);
    }

    #[test]
    fn an_empty_static_fetch_page_echoes_the_requested_start() {
        let mut result_set =
            ResultSet::from_page(result(), static_page(2, 1, 2, false), 0, CursorType::Static)
                .expect("a valid initial page");
        assert_eq!(result_set.cursor.advance(), CursorStep::Row);
        assert_eq!(result_set.cursor.advance(), CursorStep::Row);
        assert_eq!(result_set.cursor.advance(), CursorStep::NoData);
        assert_eq!(result_set.cursor.next_start_row(), 3);

        assert!(
            !result_set
                .cursor
                .load_page_at(static_page(0, 3, 2, false), 3)
                .expect("an empty page past the end is valid")
        );
        assert!(result_set.cursor.exhausted);
        assert_eq!(result_set.cursor.first_row, 3);
    }

    #[test]
    fn malformed_static_pages_are_rejected() {
        // A non-empty execute page must start at row 1.
        assert!(
            ResultSet::from_page(result(), static_page(2, 0, 2, false), 0, CursorType::Static)
                .is_err()
        );
        // has_more cannot claim rows the snapshot does not have.
        assert!(
            ResultSet::from_page(result(), static_page(2, 1, 2, true), 0, CursorType::Static)
                .is_err()
        );
        // A non-empty page cannot extend past the reported row count.
        assert!(
            ResultSet::from_page(result(), static_page(3, 1, 2, false), 0, CursorType::Static)
                .is_err()
        );
        // An empty page must report has_more = false.
        assert!(
            ResultSet::from_page(result(), static_page(0, 0, 0, true), 0, CursorType::Static)
                .is_err()
        );

        // An addressed page must echo the requested start.
        let mut result_set =
            ResultSet::from_page(result(), static_page(1, 1, 3, true), 0, CursorType::Static)
                .expect("a valid initial page");
        assert!(
            result_set
                .cursor
                .load_page_at(static_page(1, 2, 3, false), 3)
                .is_err()
        );
    }

    #[test]
    fn a_static_rowset_covered_by_the_buffered_page_needs_no_page() {
        let result_set =
            ResultSet::from_page(result(), static_page(2, 1, 4, true), 0, CursorType::Static)
                .expect("a valid initial page");
        assert!(result_set.cursor.static_rowset_buffered(1, 2));
        assert!(result_set.cursor.static_rowset_buffered(2, 1));
        assert_eq!(
            result_set.cursor.needs_page(CursorType::Static, 1, 0, 2),
            None
        );
        assert_eq!(
            result_set.cursor.needs_page(CursorType::Static, 1, 1, 2),
            None
        );
        // A full rowset needs nothing even when its next row is not buffered.
        assert_eq!(
            result_set.cursor.needs_page(CursorType::Static, 1, 2, 2),
            None
        );
    }

    #[test]
    fn a_static_rowset_leaving_a_has_more_page_needs_the_next_page() {
        let result_set =
            ResultSet::from_page(result(), static_page(2, 1, 4, true), 0, CursorType::Static)
                .expect("a valid initial page");
        assert!(!result_set.cursor.static_rowset_buffered(2, 2));
        assert_eq!(
            result_set.cursor.needs_page(CursorType::Static, 2, 0, 2),
            Some(2)
        );
        // Filled rows inside the page still leave a rowset that crosses past it.
        assert_eq!(
            result_set.cursor.needs_page(CursorType::Static, 1, 1, 3),
            Some(2)
        );
        // A start past the snapshot ends needs no page.
        assert!(result_set.cursor.static_rowset_buffered(5, 1));
        assert_eq!(
            result_set.cursor.needs_page(CursorType::Static, 5, 0, 1),
            None
        );
    }

    #[test]
    fn a_static_rowset_extending_past_a_snapshot_ending_page_needs_no_page() {
        let mut result_set =
            ResultSet::from_page(result(), static_page(2, 1, 10, true), 0, CursorType::Static)
                .expect("a valid initial page");
        assert!(
            result_set
                .cursor
                .load_page_at(static_page(2, 3, 4, false), 3)
                .expect("a snapshot-ending page")
        );
        assert!(result_set.cursor.static_rowset_buffered(3, 5));
        assert_eq!(
            result_set.cursor.needs_page(CursorType::Static, 3, 0, 5),
            None
        );

        // A short has_more = false page that does not reach the snapshot end
        // does not cover a rowset extending past it.
        let mut short_page =
            ResultSet::from_page(result(), static_page(2, 1, 10, true), 0, CursorType::Static)
                .expect("a valid initial page");
        assert!(
            short_page
                .cursor
                .load_page_at(static_page(2, 3, 10, false), 3)
                .expect("a short page ending before the snapshot")
        );
        assert!(!short_page.cursor.static_rowset_buffered(3, 5));
        assert_eq!(
            short_page.cursor.needs_page(CursorType::Static, 3, 0, 5),
            Some(3)
        );

        // A rowset clamped to the snapshot end is covered by its last page.
        let last_page =
            ResultSet::from_page(result(), static_page(2, 1, 2, false), 0, CursorType::Static)
                .expect("a valid snapshot page");
        assert!(last_page.cursor.static_rowset_buffered(1, 10));
        assert_eq!(
            last_page.cursor.needs_page(CursorType::Static, 1, 0, 10),
            None
        );
    }

    #[test]
    fn a_static_rowset_before_the_buffered_page_needs_the_page() {
        let mut result_set =
            ResultSet::from_page(result(), static_page(2, 1, 4, true), 0, CursorType::Static)
                .expect("a valid initial page");
        assert!(
            result_set
                .cursor
                .load_page_at(static_page(2, 3, 4, false), 3)
                .expect("a valid addressed page")
        );
        assert!(!result_set.cursor.static_rowset_buffered(1, 1));
        assert_eq!(
            result_set.cursor.needs_page(CursorType::Static, 1, 0, 1),
            Some(1)
        );
    }

    #[test]
    fn an_empty_static_page_does_not_cover_a_rowset() {
        // A snapshot row count with an empty buffered page still requests the
        // page covering the start row.
        let result_set =
            ResultSet::from_page(result(), static_page(0, 0, 3, false), 0, CursorType::Static)
                .expect("an empty execute page is valid");
        assert_eq!(result_set.cursor.last_result_row, 3);
        assert!(!result_set.cursor.static_rowset_buffered(1, 1));
        assert_eq!(
            result_set.cursor.needs_page(CursorType::Static, 1, 0, 1),
            Some(1)
        );
    }

    #[test]
    fn a_static_rowset_outside_the_buffered_page_needs_the_page() {
        let mut result_set =
            ResultSet::from_page(result(), static_page(2, 1, 4, true), 0, CursorType::Static)
                .expect("a valid initial page");
        result_set
            .cursor
            .load_page_at(static_page(2, 3, 4, false), 3)
            .expect("a valid addressed page");
        // A refreshed current row outside the buffered page (`SQL_REFRESH`).
        let refreshed = Row {
            cells: Vec::new(),
            bookmark: 1,
        };
        result_set.cursor.replace_rowset_row(refreshed, 1);
        assert_eq!(result_set.cursor.current_row().map(|r| r.bookmark), Some(1));
        assert!(!result_set.cursor.row_in_buffered_page(1));
        assert!(result_set.cursor.row_in_buffered_page(3));
        // A fetch serves rows only from the buffered page, so the out-of-page
        // current row still requests its page.
        assert_eq!(
            result_set.cursor.needs_page(CursorType::Static, 1, 0, 1),
            Some(1)
        );
    }

    #[test]
    fn an_empty_static_rowset_is_always_buffered() {
        let result_set =
            ResultSet::from_page(result(), static_page(2, 1, 4, true), 0, CursorType::Static)
                .expect("a valid initial page");
        assert!(result_set.cursor.static_rowset_buffered(3, 0));
        assert_eq!(
            result_set.cursor.needs_page(CursorType::Static, 3, 0, 0),
            None
        );
    }

    #[test]
    fn a_forward_only_cursor_ignores_the_snapshot_fields() {
        let result_set = ResultSet::with_limit(result(), static_page(1, 1, 9, false), 0);
        assert_eq!(result_set.cursor_type, CursorType::ForwardOnly);
        assert_eq!(result_set.cursor.first_row, 0);
        assert_eq!(result_set.cursor.last_result_row, 0);
    }

    fn orientation(
        orientation: FetchOrientation,
        position: RowsetPosition,
        previous: usize,
        size: usize,
    ) -> OrientationOutcome {
        resolve_orientation(orientation, position, previous, size, 6)
    }

    #[test]
    fn orientation_rules_match_the_reference() {
        use FetchOrientation::{Absolute, First, Last, Next, Prior, Relative};
        use OrientationOutcome::{AfterEnd, BeforeStart, Start};
        use RowsetPosition::At;

        assert_eq!(
            orientation(Next, RowsetPosition::BeforeStart, 0, 1),
            Start {
                start: 1,
                overlap_start: false
            }
        );
        assert_eq!(orientation(Next, At(5), 2, 2), AfterEnd);
        assert_eq!(
            orientation(Next, At(3), 2, 2),
            Start {
                start: 5,
                overlap_start: false
            }
        );

        assert_eq!(
            orientation(Prior, RowsetPosition::BeforeStart, 0, 1),
            BeforeStart
        );
        assert_eq!(orientation(Prior, At(1), 0, 2), BeforeStart);
        assert_eq!(
            orientation(Prior, At(2), 0, 2),
            Start {
                start: 1,
                overlap_start: true
            }
        );
        assert_eq!(
            orientation(Prior, At(5), 0, 2),
            Start {
                start: 3,
                overlap_start: false
            }
        );

        assert_eq!(
            orientation(Absolute(0), RowsetPosition::BeforeStart, 0, 1),
            BeforeStart
        );
        assert_eq!(
            orientation(Absolute(-2), RowsetPosition::BeforeStart, 0, 1),
            Start {
                start: 5,
                overlap_start: false
            }
        );
        assert_eq!(
            orientation(Absolute(99), RowsetPosition::BeforeStart, 0, 1),
            AfterEnd
        );
        assert_eq!(
            orientation(Absolute(-99), RowsetPosition::BeforeStart, 0, 2),
            BeforeStart
        );
        assert_eq!(
            orientation(Absolute(-99), RowsetPosition::BeforeStart, 0, 100),
            Start {
                start: 1,
                overlap_start: true
            }
        );

        assert_eq!(
            orientation(Relative(2), At(1), 1, 1),
            Start {
                start: 3,
                overlap_start: false
            }
        );
        assert_eq!(
            orientation(Relative(-2), At(3), 1, 1),
            Start {
                start: 1,
                overlap_start: false
            }
        );
        assert_eq!(
            orientation(Relative(-2), At(2), 2, 2),
            Start {
                start: 1,
                overlap_start: true
            }
        );
        assert_eq!(orientation(Relative(-2), At(1), 2, 2), BeforeStart);
        assert_eq!(orientation(Relative(9), At(5), 1, 1), AfterEnd);

        assert_eq!(
            orientation(First, At(4), 1, 1),
            Start {
                start: 1,
                overlap_start: false
            }
        );
        assert_eq!(
            orientation(Last, RowsetPosition::BeforeStart, 0, 2),
            Start {
                start: 5,
                overlap_start: false
            }
        );
        assert_eq!(
            orientation(Last, RowsetPosition::BeforeStart, 0, 10),
            Start {
                start: 1,
                overlap_start: false
            }
        );
    }

    #[test]
    fn positioned_rows_do_not_use_the_forward_only_limit() {
        // A limit of 2 is honored by the snapshot row count, so scrolling back
        // to row 1 after delivering past it still returns rows.
        let mut result_set =
            ResultSet::from_page(result(), static_page(2, 1, 3, true), 2, CursorType::Static)
                .expect("a valid initial page");
        assert_eq!(result_set.cursor.last_result_row, 2);
        result_set
            .cursor
            .load_page_at(static_page(1, 2, 3, false), 2)
            .expect("a valid page at row 2");
        assert!(result_set.cursor.take_positioned_row(2).is_some());
        result_set
            .cursor
            .load_page_at(static_page(1, 1, 3, false), 1)
            .expect("a valid page at row 1");
        result_set.cursor.set_position(RowsetPosition::At(1));
        assert!(result_set.cursor.take_positioned_row(1).is_some());
        assert_eq!(result_set.cursor.row_number(), 1);
    }

    #[test]
    fn a_static_rowset_does_not_retain_rows_from_earlier_pages() {
        let mut result_set = ResultSet::from_page(
            result(),
            numbered_page(2, 1, 4, true),
            0,
            CursorType::Static,
        )
        .expect("a valid initial page");

        // Consume a four-row rowset across two pages; the page holds only the
        // second one by the time the rowset is complete.
        assert!(matches!(
            result_set.cursor.next_rowset(CursorType::Static, 1, 0),
            RowsetStep::Row { number: 1, .. }
        ));
        assert!(matches!(
            result_set.cursor.next_rowset(CursorType::Static, 1, 1),
            RowsetStep::Row { number: 2, .. }
        ));
        result_set
            .cursor
            .load_page_at(numbered_page(2, 3, 4, false), 3)
            .expect("a valid second page");
        assert!(matches!(
            result_set.cursor.next_rowset(CursorType::Static, 1, 2),
            RowsetStep::Row { number: 3, .. }
        ));
        assert!(matches!(
            result_set.cursor.next_rowset(CursorType::Static, 1, 3),
            RowsetStep::Row { number: 4, .. }
        ));
        result_set.cursor.set_position(RowsetPosition::At(1));
        result_set.cursor.install_rowset_current(
            Row {
                cells: Vec::new(),
                bookmark: 1,
            },
            1,
        );

        // Rows 1-2 are outside the current page and are not locally buffered
        // (ADR 0010 decision 9 keeps the host O(one page)); only the current
        // row 1 stays addressable, and row 2 cannot be positioned.
        assert_eq!(result_set.cursor.first_row, 3);
        assert_eq!(result_set.cursor.row_at(1).map(|row| row.bookmark), Some(1));
        assert!(result_set.cursor.row_at(2).is_none());
        assert!(result_set.cursor.take_positioned_row(2).is_none());
        assert_eq!(result_set.cursor.row_number(), 1);

        // Rows in the buffered page remain addressable.
        assert_eq!(result_set.cursor.row_at(3).map(|row| row.bookmark), Some(3));
        assert!(result_set.cursor.take_positioned_row(3).is_some());
        assert_eq!(result_set.cursor.row_number(), 3);

        // An update replaces the page copy and makes the row current.
        let updated = Row {
            cells: vec![Cell {
                null: false,
                value: Some(Value {
                    kind: Some(value::Kind::Text("updated".to_owned())),
                }),
            }],
            bookmark: 3,
        };
        result_set.cursor.replace_rowset_row(updated.clone(), 3);
        assert_eq!(result_set.cursor.row_at(3), Some(updated));
        assert_eq!(
            result_set.cursor.current_row().map(|row| row.bookmark),
            Some(3)
        );

        // Deleting a row outside the page positions on a placeholder and
        // invalidates it; the previous page's rows stay gone.
        result_set.cursor.mark_row_deleted(2);
        assert_eq!(
            result_set.cursor.current_row().map(|row| row.bookmark),
            Some(2)
        );
        assert!(!result_set.cursor.current_is_valid());
        assert!(result_set.cursor.row_at(1).is_none());
    }

    #[test]
    fn static_rowset_clones_only_the_first_row() {
        let row1 = text_row(1, "one");
        let row2 = text_row(2, "two");
        let row3 = text_row(3, "three");
        let row4 = text_row(4, "four");
        let mut result_set = static_text_result(
            vec![row1.clone(), row2.clone(), row3.clone(), row4.clone()],
            1,
            4,
            false,
        );

        let (steps, allocations) = count_allocations(|| {
            (
                result_set.cursor.next_rowset(CursorType::Static, 1, 0),
                result_set.cursor.next_rowset(CursorType::Static, 1, 1),
                result_set.cursor.next_rowset(CursorType::Static, 1, 2),
                result_set.cursor.next_rowset(CursorType::Static, 1, 3),
            )
        });

        assert!(
            allocations <= 3,
            "a four-row static rowset allocated {allocations} times"
        );
        for (filled, step) in [steps.0, steps.1, steps.2, steps.3].into_iter().enumerate() {
            assert!(
                matches!(
                    step,
                    RowsetStep::Row { number, index, .. }
                        if number == filled + 1 && index == filled
                ),
                "rowset step {filled} was {step:?}"
            );
        }
        assert_eq!(result_set.cursor.current_row(), Some(&row1));
        assert_eq!(result_set.cursor.row_number(), 1);
        assert!(result_set.cursor.current_is_valid());

        let page_rows = [&row1, &row2, &row3, &row4];
        for (offset, expected) in page_rows.into_iter().enumerate() {
            let absolute = offset + 1;
            assert_eq!(
                result_set.cursor.row_at(absolute),
                Some((*expected).clone())
            );
        }
        for (offset, expected) in page_rows.into_iter().enumerate() {
            let absolute = offset + 1;
            let returned = result_set
                .cursor
                .take_positioned_row(absolute)
                .expect("page row");
            assert_eq!(returned.as_ref(), expected);
        }
    }

    #[test]
    fn static_rowset_rows_after_the_first_allocate_nothing() {
        let row1 = text_row(1, "one");
        let row2 = text_row(2, "two");
        let row3 = text_row(3, "three");
        let row4 = text_row(4, "four");
        let mut result_set = static_text_result(vec![row1, row2, row3, row4], 1, 4, false);

        let _ = result_set.cursor.next_rowset(CursorType::Static, 1, 0);
        for filled in 1..=3 {
            let (step, allocations) =
                count_allocations(|| result_set.cursor.next_rowset(CursorType::Static, 1, filled));
            assert_eq!(
                allocations, 0,
                "rowset row {filled} allocated {allocations} times"
            );
            assert!(
                matches!(
                    step,
                    RowsetStep::Row { number, index, .. }
                        if number == filled + 1 && index == filled
                ),
                "rowset step {filled} was {step:?}"
            );
        }
    }

    #[test]
    fn static_rowset_leaves_the_first_row_current() {
        let row1 = text_row(1, "one");
        let row2 = text_row(2, "two");
        let row3 = text_row(3, "three");
        let row4 = text_row(4, "four");
        let mut result_set = static_text_result(
            vec![row1.clone(), row2.clone(), row3.clone(), row4.clone()],
            1,
            4,
            false,
        );

        assert!(result_set.cursor.take_positioned_row(3).is_some());
        for filled in 0..=2 {
            assert!(matches!(
                result_set.cursor.next_rowset(CursorType::Static, 1, filled),
                RowsetStep::Row { .. }
            ));
        }
        assert_eq!(result_set.cursor.current_row(), Some(&row1));
        assert_eq!(result_set.cursor.row_number(), 1);
        assert!(result_set.cursor.current_is_valid());
        for (offset, expected) in [&row1, &row2, &row3, &row4].into_iter().enumerate() {
            assert_eq!(
                result_set.cursor.row_at(offset + 1),
                Some((*expected).clone())
            );
        }

        for filled in 0..=1 {
            assert!(matches!(
                result_set.cursor.next_rowset(CursorType::Static, 2, filled),
                RowsetStep::Row { number, index, .. }
                    if number == 2 + filled && index == filled
            ));
        }
        assert_eq!(result_set.cursor.current_row(), Some(&row2));
        assert_eq!(result_set.cursor.row_number(), 2);
        for (offset, expected) in [&row1, &row2, &row3, &row4].into_iter().enumerate() {
            assert_eq!(
                result_set.cursor.row_at(offset + 1),
                Some((*expected).clone())
            );
        }
    }

    #[test]
    fn static_rowset_keeps_deleted_and_updated_marks() {
        let row1 = text_row(1, "one");
        let row2 = text_row(2, "two");
        let row3 = text_row(3, "three");
        let row4 = text_row(4, "four");
        let mut result_set = static_text_result(
            vec![row1.clone(), row2.clone(), row3.clone(), row4.clone()],
            1,
            4,
            false,
        );

        result_set.cursor.mark_row_deleted(2);
        result_set.cursor.mark_row_updated(3);
        result_set.cursor.mark_row_updated(2);

        for filled in 0..=3 {
            assert!(matches!(
                result_set.cursor.next_rowset(CursorType::Static, 1, filled),
                RowsetStep::Row { number, index, .. }
                    if number == filled + 1 && index == filled
            ));
        }
        assert!(result_set.cursor.row_is_deleted(2));
        assert!(!result_set.cursor.row_is_deleted(3));
        assert!(result_set.cursor.row_is_updated(3));
        assert!(!result_set.cursor.row_is_updated(2));
        for (offset, expected) in [&row1, &row2, &row3, &row4].into_iter().enumerate() {
            assert_eq!(
                result_set.cursor.row_at(offset + 1),
                Some((*expected).clone())
            );
        }

        let deleted = result_set
            .cursor
            .take_positioned_row(2)
            .expect("deleted row 2");
        assert_eq!(deleted.as_ref(), &row2);
        assert!(!result_set.cursor.current_is_valid());

        let updated = result_set
            .cursor
            .take_positioned_row(3)
            .expect("updated row 3");
        assert_eq!(updated.as_ref(), &row3);
        assert!(result_set.cursor.current_is_valid());
        assert!(result_set.cursor.row_is_updated(3));
        result_set.cursor.clear_row_updated(3);
        assert!(!result_set.cursor.row_is_updated(3));
    }

    #[test]
    fn static_rowset_still_answers_the_current_row_outside_the_page() {
        let row1 = text_row(1, "one");
        let row2 = text_row(2, "two");
        let row3 = text_row(3, "three");
        let row4 = text_row(4, "four");
        let mut result_set = static_text_result(vec![row1, row2.clone()], 1, 4, true);
        assert!(
            result_set
                .cursor
                .load_page_at(
                    Page {
                        rows: vec![row3.clone(), row4.clone()],
                        has_more: false,
                        first_row: 3,
                        row_count: 4,
                    },
                    3,
                )
                .expect("a valid addressed page")
        );
        result_set.cursor.install_rowset_current(row2.clone(), 2);

        assert!(matches!(
            result_set.cursor.next_rowset(CursorType::Static, 2, 0),
            RowsetStep::Row {
                number: 2,
                index: 0,
                ..
            }
        ));
        assert_eq!(result_set.cursor.current_row(), Some(&row2));
        assert_eq!(result_set.cursor.row_number(), 2);
        assert!(result_set.cursor.current_is_valid());
        assert_eq!(result_set.cursor.row_at(2), Some(row2));
        assert_eq!(result_set.cursor.row_at(3), Some(row3.clone()));
        assert_eq!(result_set.cursor.row_at(4), Some(row4.clone()));

        assert_eq!(
            result_set.cursor.next_rowset(CursorType::Static, 1, 0),
            RowsetStep::Done
        );
        assert!(matches!(
            result_set.cursor.next_rowset(CursorType::Static, 3, 0),
            RowsetStep::Row {
                number: 3,
                index: 0,
                ..
            }
        ));
        assert_eq!(result_set.cursor.row_at(3), Some(row3));
        assert_eq!(result_set.cursor.row_at(4), Some(row4));
    }

    #[test]
    fn an_exhausted_static_cursor_returns_done_from_next_rowset() {
        let row1 = text_row(1, "one");
        let row2 = text_row(2, "two");
        let mut result_set = static_text_result(vec![row1, row2], 1, 2, false);
        assert_eq!(result_set.cursor.advance(), CursorStep::Row);
        assert_eq!(result_set.cursor.advance(), CursorStep::Row);
        assert_eq!(result_set.cursor.advance(), CursorStep::NoData);

        assert_eq!(
            result_set.cursor.next_rowset(CursorType::Static, 1, 0),
            RowsetStep::Done
        );
        assert_eq!(
            result_set.cursor.next_rowset(CursorType::Static, 2, 0),
            RowsetStep::Done
        );
        assert!(result_set.cursor.take_positioned_row(1).is_none());
        assert!(result_set.cursor.current_row().is_none());
        assert!(!result_set.cursor.current_is_valid());
        assert_eq!(result_set.cursor.row_number(), 2);
    }

    #[test]
    fn positioning_a_page_row_clones_the_row_at_most_once() {
        let page_row = text_row(1, "one");
        let mut result_set = static_text_result(vec![page_row.clone()], 1, 1, false);

        let (row, allocations) = count_allocations(|| result_set.cursor.take_positioned_row(1));

        assert!(
            allocations <= 3,
            "positioning a page row allocated {allocations} times"
        );
        let row = row.expect("page row 1");
        assert_eq!(row.as_ref(), &page_row);
        assert_eq!(result_set.cursor.current_row(), Some(&page_row));
        assert_eq!(result_set.cursor.row_number(), 1);
        assert!(result_set.cursor.current_is_valid());
    }

    #[test]
    fn positioning_a_page_row_is_repeatable_and_reports_it_current() {
        let row1 = text_row(1, "one");
        let row2 = text_row(2, "two");
        let row3 = text_row(3, "three");
        let mut result_set =
            static_text_result(vec![row1.clone(), row2.clone(), row3.clone()], 1, 3, false);

        let middle = result_set.cursor.take_positioned_row(2).expect("row 2");
        assert_eq!(middle.as_ref(), &row2);
        assert_eq!(result_set.cursor.current_row(), Some(&row2));
        assert_eq!(result_set.cursor.row_number(), 2);
        assert!(result_set.cursor.current_is_valid());
        assert_eq!(result_set.cursor.next_row, 2);

        let repeated = result_set
            .cursor
            .take_positioned_row(2)
            .expect("row 2 again");
        assert_eq!(repeated.as_ref(), &row2);
        assert_eq!(result_set.cursor.current_row(), Some(&row2));
        assert_eq!(result_set.cursor.row_number(), 2);
        assert_eq!(result_set.cursor.next_row, 2);

        let later = result_set.cursor.take_positioned_row(3).expect("row 3");
        assert_eq!(later.as_ref(), &row3);
        assert_eq!(result_set.cursor.current_row(), Some(&row3));
        assert_eq!(result_set.cursor.row_number(), 3);
        assert_eq!(result_set.cursor.next_row, 3);

        let earlier = result_set.cursor.take_positioned_row(1).expect("row 1");
        assert_eq!(earlier.as_ref(), &row1);
        assert_eq!(result_set.cursor.current_row(), Some(&row1));
        assert_eq!(result_set.cursor.row_number(), 1);
        assert_eq!(result_set.cursor.next_row, 1);
    }

    #[test]
    fn positioning_a_current_row_outside_the_page_returns_it() {
        let row1 = text_row(1, "one");
        let row2 = text_row(2, "two");
        let row3 = text_row(3, "three");
        let row4 = text_row(4, "four");
        let mut result_set = static_text_result(vec![row1, row2.clone()], 1, 4, true);
        assert!(
            result_set
                .cursor
                .load_page_at(
                    Page {
                        rows: vec![row3.clone(), row4],
                        has_more: false,
                        first_row: 3,
                        row_count: 4,
                    },
                    3,
                )
                .expect("a valid addressed page")
        );
        result_set.cursor.install_rowset_current(row2.clone(), 2);

        let returned = result_set
            .cursor
            .take_positioned_row(2)
            .expect("current row 2");
        assert_eq!(returned.as_ref(), &row2);
        assert_eq!(result_set.cursor.current_row(), Some(&row2));
        assert_eq!(result_set.cursor.row_number(), 2);
        assert!(result_set.cursor.current_is_valid());
        assert_eq!(result_set.cursor.row_at(3), Some(row3));

        assert!(result_set.cursor.take_positioned_row(1).is_none());
        assert_eq!(result_set.cursor.row_number(), 2);
        assert_eq!(result_set.cursor.current_row(), Some(&row2));
        assert!(result_set.cursor.current_is_valid());
    }

    #[test]
    fn positioning_a_deleted_row_is_invalid() {
        let row1 = text_row(1, "one");
        let row2 = text_row(2, "two");
        let row3 = text_row(3, "three");
        let mut result_set =
            static_text_result(vec![row1.clone(), row2.clone(), row3], 1, 3, false);

        result_set.cursor.mark_row_deleted(2);
        assert!(!result_set.cursor.current_is_valid());

        let returned = result_set
            .cursor
            .take_positioned_row(2)
            .expect("deleted row 2");
        assert_eq!(returned.as_ref(), &row2);
        assert_eq!(result_set.cursor.current_row(), Some(&row2));
        assert_eq!(result_set.cursor.row_number(), 2);
        assert!(!result_set.cursor.current_is_valid());

        let valid = result_set.cursor.take_positioned_row(1).expect("row 1");
        assert_eq!(valid.as_ref(), &row1);
        assert!(result_set.cursor.current_is_valid());

        let deleted_again = result_set
            .cursor
            .take_positioned_row(2)
            .expect("deleted row 2 again");
        assert_eq!(deleted_again.as_ref(), &row2);
        assert!(!result_set.cursor.current_is_valid());
    }

    #[test]
    fn positioning_an_exhausted_cursor_returns_none() {
        let row1 = text_row(1, "one");
        let row2 = text_row(2, "two");
        let mut result_set = static_text_result(vec![row1, row2], 1, 2, false);
        assert_eq!(result_set.cursor.advance(), CursorStep::Row);
        assert_eq!(result_set.cursor.advance(), CursorStep::Row);
        assert_eq!(result_set.cursor.advance(), CursorStep::NoData);

        assert!(result_set.cursor.take_positioned_row(2).is_none());
        assert!(result_set.cursor.take_positioned_row(1).is_none());
        assert_eq!(result_set.cursor.row_number(), 2);
        assert!(result_set.cursor.current_row().is_none());
        assert!(!result_set.cursor.current_is_valid());
    }

    #[test]
    fn positioning_a_page_row_updates_next_row() {
        let row1 = text_row(1, "one");
        let row2 = text_row(2, "two");
        let row3 = text_row(3, "three");
        let mut result_set = static_text_result(vec![row1, row2, row3.clone()], 1, 3, false);

        result_set
            .cursor
            .take_positioned_row(2)
            .expect("page row 2");
        assert_eq!(result_set.cursor.next_row, 2);

        assert_eq!(result_set.cursor.advance(), CursorStep::Row);
        assert_eq!(result_set.cursor.current_row(), Some(&row3));
        assert_eq!(result_set.cursor.next_row, 3);
    }

    #[test]
    fn positioning_a_row_resets_the_get_data_read_state() {
        let row1 = text_row(1, "one");
        let row2 = text_row(2, "two");
        let mut result_set = static_text_result(vec![row1.clone(), row2.clone()], 1, 2, false);

        result_set.cursor.read_state = Some(read_state());
        result_set
            .cursor
            .take_positioned_row(1)
            .expect("page row 1");
        assert_eq!(result_set.cursor.read_state, None);

        assert!(
            result_set
                .cursor
                .load_page_at(
                    Page {
                        rows: vec![row2],
                        has_more: false,
                        first_row: 2,
                        row_count: 2,
                    },
                    2,
                )
                .expect("a valid addressed page")
        );
        result_set.cursor.install_rowset_current(row1.clone(), 1);
        result_set.cursor.read_state = Some(read_state());
        let current = result_set
            .cursor
            .take_positioned_row(1)
            .expect("current row 1");
        assert_eq!(current.as_ref(), &row1);
        assert_eq!(result_set.cursor.read_state, None);
    }

    #[test]
    fn bookmark_orientation_starts_at_the_bookmark_plus_its_offset() {
        // The target row is the bookmark plus the call's offset; a target
        // before the first row is the start of the result with no overlap
        // warning, and one past the snapshot is the end.
        assert_eq!(
            resolve_orientation(
                FetchOrientation::Bookmark {
                    bookmark: 1,
                    offset: 1
                },
                RowsetPosition::BeforeStart,
                0,
                2,
                6,
            ),
            OrientationOutcome::Start {
                start: 2,
                overlap_start: false
            }
        );
        assert_eq!(
            resolve_orientation(
                FetchOrientation::Bookmark {
                    bookmark: 3,
                    offset: -5
                },
                RowsetPosition::At(2),
                2,
                2,
                6,
            ),
            OrientationOutcome::BeforeStart
        );
        assert_eq!(
            resolve_orientation(
                FetchOrientation::Bookmark {
                    bookmark: 6,
                    offset: 1
                },
                RowsetPosition::At(2),
                2,
                2,
                6,
            ),
            OrientationOutcome::AfterEnd
        );
    }

    #[test]
    fn a_static_snapshot_row_reports_its_bookmark() {
        let page = Page {
            rows: vec![
                Row {
                    cells: vec![],
                    bookmark: 1,
                },
                Row {
                    cells: vec![],
                    bookmark: 2,
                },
            ],
            first_row: 1,
            row_count: 2,
            has_more: false,
        };
        let mut result_set =
            ResultSet::from_page(result(), page, 0, CursorType::Static).expect("valid page");
        assert_eq!(result_set.cursor.advance(), CursorStep::Row);
        assert_eq!(
            result_set.cursor.current_row().map(|row| row.bookmark),
            Some(1)
        );
        assert_eq!(result_set.cursor.advance(), CursorStep::Row);
        assert_eq!(
            result_set.cursor.current_row().map(|row| row.bookmark),
            Some(2)
        );
    }

    /// Read column 1 as `SQL_C_CHAR` into a fresh buffer of `buffer_length`
    /// bytes, returning the return code, indicator, and bytes written.
    fn read_char(
        result_set: &mut ResultSet,
        diags: &DiagSink,
        buffer_length: usize,
    ) -> (SQLRETURN, SQLLEN, Vec<u8>) {
        let mut data = vec![0xEEu8; buffer_length];
        let mut indicator: SQLLEN = -1;
        // SAFETY: the buffer holds `buffer_length` bytes and the indicator is a
        // live SQLLEN.
        let return_code = unsafe {
            result_set.get_data_defaults(
                diags,
                1,
                SQL_C_CHAR,
                data.as_mut_ptr() as SQLPOINTER,
                buffer_length as SQLLEN,
                &mut indicator,
            )
        };
        (return_code, indicator, data)
    }

    #[test]
    fn a_changed_buffer_length_continues_a_character_column_from_the_cache() {
        let diags = DiagSink::new();
        let text = "x".repeat(300);
        let mut result_set = positioned(
            text_result(i32::from(SQL_WVARCHAR)),
            one_cell(value::Kind::Text(text)),
        );

        let (code, indicator, data) = read_char(&mut result_set, &diags, 8);
        assert_eq!((code, indicator), (SQL_SUCCESS_WITH_INFO, 300));
        assert_eq!(&data[..7], b"xxxxxxx");
        assert_eq!(data[7], 0, "the terminator fits after seven bytes");
        assert_eq!(diags.records()[0].state_str(), "01004");

        // The positioned cell becomes malformed after the first part. A
        // continuation at a different BufferLength must serve the cached bytes
        // rather than decode the cell again.
        Arc::make_mut(result_set.cursor.current.as_mut().expect("row")).cells[0].value = None;

        let (code, indicator, data) = read_char(&mut result_set, &diags, 512);
        assert_eq!((code, indicator), (SQL_SUCCESS, 293));
        assert!(data[..293].iter().all(|byte| *byte == b'x'));
        assert_eq!(data[293], 0);

        let (code, _, _) = read_char(&mut result_set, &diags, 512);
        assert_eq!(code, SQL_NO_DATA);
    }

    /// A length-sensitive whole-part category rejects a buffer that cannot hold
    /// the whole form, succeeds on a larger retry, and is consumed afterwards.
    fn assert_length_sensitive_retry(
        type_code: i32,
        kind: value::Kind,
        small: usize,
        large: usize,
        expected: &str,
    ) {
        let diags = DiagSink::new();
        let mut result_set = positioned(text_result(type_code), one_cell(kind));

        let (code, _, _) = read_char(&mut result_set, &diags, small);
        assert_eq!(code, SQL_ERROR, "a too-small buffer is rejected");
        assert_eq!(diags.records()[0].state_str(), "22003");

        let (code, indicator, data) = read_char(&mut result_set, &diags, large);
        assert_eq!(code, SQL_SUCCESS);
        assert_eq!(indicator, expected.len() as SQLLEN);
        assert_eq!(&data[..expected.len()], expected.as_bytes());
        assert_eq!(data[expected.len()], 0);

        let (code, _, _) = read_char(&mut result_set, &diags, large);
        assert_eq!(code, SQL_NO_DATA, "a successful read consumes the column");
    }

    #[test]
    fn a_numeric_retry_after_a_small_buffer_revalidates_the_whole_part() {
        assert_length_sensitive_retry(
            i32::from(SQL_INTEGER),
            value::Kind::Integer(12345),
            5,
            16,
            "12345",
        );
    }

    #[test]
    fn a_bit_retry_after_a_small_buffer_revalidates_the_whole_part() {
        assert_length_sensitive_retry(i32::from(SQL_BIT), value::Kind::Bit(true), 1, 4, "1");
    }

    #[test]
    fn a_date_retry_after_a_small_buffer_revalidates_the_whole_part() {
        assert_length_sensitive_retry(
            i32::from(SQL_TYPE_DATE),
            value::Kind::Date(DateValue {
                year: 2023,
                month: 1,
                day: 15,
            }),
            10,
            16,
            "2023-01-15",
        );
    }

    #[test]
    fn a_time_retry_after_a_small_buffer_revalidates_the_whole_part() {
        assert_length_sensitive_retry(
            i32::from(SQL_TYPE_TIME),
            value::Kind::Time(TimeValue {
                hour: 10,
                minute: 30,
                second: 0,
                nanosecond: 0,
            }),
            8,
            16,
            "10:30:00",
        );
    }

    #[test]
    fn a_timestamp_retry_after_a_small_buffer_revalidates_the_whole_part() {
        assert_length_sensitive_retry(
            i32::from(SQL_TYPE_TIMESTAMP),
            value::Kind::Timestamp(TimestampValue {
                year: 2023,
                month: 1,
                day: 15,
                hour: 10,
                minute: 30,
                second: 0,
                nanosecond: 0,
            }),
            19,
            32,
            "2023-01-15 10:30:00",
        );
    }

    #[test]
    fn a_guid_retry_after_a_small_buffer_revalidates_the_whole_part() {
        let canonical = [
            0x6f, 0x96, 0x19, 0xff, 0x8b, 0x86, 0xd0, 0x11, 0xb4, 0x2d, 0x00, 0xc0, 0x4f, 0xc9,
            0x64, 0xff,
        ];
        assert_length_sensitive_retry(
            i32::from(SQL_GUID),
            value::Kind::Binary(canonical.to_vec()),
            36,
            40,
            "6F9619FF-8B86-D011-B42D-00C04FC964FF",
        );
    }

    #[test]
    fn a_consumed_column_does_not_decode_the_cell_again() {
        let diags = DiagSink::new();
        let mut result_set = positioned(
            text_result(i32::from(SQL_INTEGER)),
            one_cell(value::Kind::Integer(1)),
        );
        let mut data = [0u8; 4];
        let mut indicator: SQLLEN = 0;

        // SAFETY: the fixed target is writable for its C type's size and the
        // indicator is a live SQLLEN.
        let code = unsafe {
            result_set.get_data_defaults(
                &diags,
                1,
                SQL_C_SLONG,
                data.as_mut_ptr() as SQLPOINTER,
                0,
                &mut indicator,
            )
        };
        assert_eq!(code, SQL_SUCCESS);

        // The positioned cell becomes malformed after the column was consumed.
        // The consumed check runs before the decode, so the answer stays
        // SQL_NO_DATA rather than a malformed-cell HY000.
        Arc::make_mut(result_set.cursor.current.as_mut().expect("row")).cells[0].value = None;

        // SAFETY: as above; the consumed path returns before writing.
        let code = unsafe {
            result_set.get_data_defaults(
                &diags,
                1,
                SQL_C_SLONG,
                data.as_mut_ptr() as SQLPOINTER,
                0,
                &mut indicator,
            )
        };
        assert_eq!(code, SQL_NO_DATA);
    }

    #[test]
    fn a_consumed_null_column_does_not_decode_the_cell_again() {
        let diags = DiagSink::new();
        let mut result_set = positioned(
            text_result(i32::from(SQL_INTEGER)),
            Page {
                rows: vec![Row {
                    bookmark: 0,
                    cells: vec![Cell {
                        null: true,
                        ..Default::default()
                    }],
                }],
                has_more: false,
                ..Default::default()
            },
        );
        let mut data = [0u8; 4];
        let mut indicator: SQLLEN = 0;

        // SAFETY: the fixed target is writable for its C type's size and the
        // indicator is a live SQLLEN.
        let code = unsafe {
            result_set.get_data_defaults(
                &diags,
                1,
                SQL_C_SLONG,
                data.as_mut_ptr() as SQLPOINTER,
                0,
                &mut indicator,
            )
        };
        assert_eq!((code, indicator), (SQL_SUCCESS, SQL_NULL_DATA));

        // The positioned NULL cell becomes a malformed non-NULL cell after
        // consumption.
        Arc::make_mut(result_set.cursor.current.as_mut().expect("row")).cells[0].null = false;

        // SAFETY: as above; the consumed path returns before writing.
        let code = unsafe {
            result_set.get_data_defaults(
                &diags,
                1,
                SQL_C_SLONG,
                data.as_mut_ptr() as SQLPOINTER,
                0,
                &mut indicator,
            )
        };
        assert_eq!(code, SQL_NO_DATA);
    }

    #[test]
    fn bound_fetch_text_to_wchar_allocates_nothing() {
        let diags = DiagSink::new();
        let result_set = positioned(
            text_result(-9),
            one_cell(value::Kind::Text("Alice".to_owned())),
        );
        let mut data = [0xFFu8; 64];
        let mut indicator: SQLLEN = -1;
        let (outcome, allocations) = count_bound_write(
            &result_set,
            &diags,
            SQL_C_WCHAR,
            &mut data,
            64,
            &mut indicator,
        );
        assert_eq!(allocations, 0, "bound text to SQL_C_WCHAR allocated");
        assert_eq!(outcome, BoundRow::Row(RowOutcome::Success));
        assert_eq!(indicator, 10);
        assert_eq!(
            &data[..12],
            &[
                0x41, 0x00, 0x6c, 0x00, 0x69, 0x00, 0x63, 0x00, 0x65, 0x00, 0x00, 0x00
            ]
        );
    }

    #[test]
    fn bound_fetch_text_to_char_allocates_nothing() {
        let diags = DiagSink::new();
        let result_set = positioned(
            text_result(-9),
            one_cell(value::Kind::Text("Alice".to_owned())),
        );
        let mut data = [0xFFu8; 64];
        let mut indicator: SQLLEN = -1;
        let (outcome, allocations) = count_bound_write(
            &result_set,
            &diags,
            SQL_C_CHAR,
            &mut data,
            64,
            &mut indicator,
        );
        assert_eq!(allocations, 0, "bound ASCII text to SQL_C_CHAR allocated");
        assert_eq!(outcome, BoundRow::Row(RowOutcome::Success));
        assert_eq!(indicator, 5);
        assert_eq!(&data[..6], b"Alice\0");
    }

    #[test]
    fn bound_fetch_binary_allocates_nothing() {
        let diags = DiagSink::new();
        let result_set = positioned(
            text_result(i32::from(SQL_VARBINARY)),
            one_cell(value::Kind::Binary(vec![0, 1, 0xff])),
        );
        let mut data = [0xFFu8; 64];
        let mut indicator: SQLLEN = -1;
        let (outcome, allocations) = count_bound_write(
            &result_set,
            &diags,
            SQL_C_BINARY,
            &mut data,
            64,
            &mut indicator,
        );
        assert_eq!(allocations, 0, "bound binary to SQL_C_BINARY allocated");
        assert_eq!(outcome, BoundRow::Row(RowOutcome::Success));
        assert_eq!(indicator, 3);
        assert_eq!(&data[..3], &[0, 1, 0xff]);
    }

    #[test]
    fn bound_fetch_integer_allocates_nothing() {
        let diags = DiagSink::new();
        let result_set = positioned(
            text_result(i32::from(SQL_INTEGER)),
            one_cell(value::Kind::Integer(7)),
        );
        let mut data = [0xFFu8; 4];
        let mut indicator: SQLLEN = -1;
        let (outcome, allocations) = count_bound_write(
            &result_set,
            &diags,
            SQL_C_SLONG,
            &mut data,
            0,
            &mut indicator,
        );
        assert_eq!(allocations, 0, "bound integer to SQL_C_SLONG allocated");
        assert_eq!(outcome, BoundRow::Row(RowOutcome::Success));
        assert_eq!(indicator, 4);
        assert_eq!(data, 7_i32.to_le_bytes());
    }

    #[test]
    fn bound_fetch_long_text_to_wchar_allocates_nothing() {
        let diags = DiagSink::new();
        let result = ResultMeta {
            columns: vec![Column {
                name: "value".to_owned(),
                type_code: i32::from(SQL_WVARCHAR),
                column_size: 4096,
                ..Default::default()
            }],
        };
        let text = "A".repeat(4096);
        let result_set = positioned(result, one_cell(value::Kind::Text(text)));
        let mut data = vec![0xFFu8; 4096 * 2 + 2];
        let mut indicator: SQLLEN = -1;
        let buffer_length = data.len() as SQLLEN;
        let (outcome, allocations) = count_bound_write(
            &result_set,
            &diags,
            SQL_C_WCHAR,
            &mut data,
            buffer_length,
            &mut indicator,
        );
        assert_eq!(allocations, 0, "long bound text to SQL_C_WCHAR allocated");
        assert_eq!(outcome, BoundRow::Row(RowOutcome::Success));
        assert_eq!(indicator, 8192);
        assert_eq!(&data[..4], &[0x41, 0x00, 0x41, 0x00]);
        assert_eq!(&data[8190..8194], &[0x41, 0x00, 0x00, 0x00]);
    }

    #[test]
    fn getdata_wchar_text_part_read_continues_without_allocating() {
        let diags = DiagSink::new();
        let mut result_set = positioned(
            text_result(-9),
            one_cell(value::Kind::Text("Alice".to_owned())),
        );
        let mut data = [0xFFu8; 8];
        let mut indicator: SQLLEN = -1;
        // SAFETY: the target holds 8 bytes and the indicator is live.
        let return_code = unsafe {
            result_set.get_data_defaults(
                &diags,
                1,
                SQL_C_WCHAR,
                data.as_mut_ptr() as SQLPOINTER,
                8,
                &mut indicator,
            )
        };
        assert_eq!((return_code, indicator), (SQL_SUCCESS_WITH_INFO, 10));
        assert_eq!(&data[..6], &[0x41, 0x00, 0x6c, 0x00, 0x69, 0x00]);
        assert_eq!(&data[6..], &[0x00, 0x00]);
        assert_eq!(diags.records()[0].state_str(), "01004");

        let mut continuation = [0xFFu8; 64];
        let mut continuation_indicator: SQLLEN = -1;
        let (return_code, allocations) = counted_get_data(
            &mut result_set,
            &diags,
            SQL_C_WCHAR,
            continuation.as_mut_ptr() as SQLPOINTER,
            64,
            &mut continuation_indicator,
        );
        assert_eq!(allocations, 0, "WCHAR continuation allocated");
        assert_eq!((return_code, continuation_indicator), (SQL_SUCCESS, 4));
        assert_eq!(&continuation[..4], &[0x63, 0x00, 0x65, 0x00]);
        assert_eq!(&continuation[4..6], &[0x00, 0x00]);
        assert!(
            result_set
                .cursor
                .read_state
                .as_ref()
                .expect("read state")
                .consumed
        );

        let mut consumed_data = [0xFFu8; 64];
        let mut consumed_indicator: SQLLEN = 77;
        let (return_code, allocations) = counted_get_data(
            &mut result_set,
            &diags,
            SQL_C_WCHAR,
            consumed_data.as_mut_ptr() as SQLPOINTER,
            64,
            &mut consumed_indicator,
        );
        assert_eq!(allocations, 0, "consumed WCHAR read allocated");
        assert_eq!(return_code, SQL_NO_DATA);
        assert_eq!(consumed_indicator, 77);
        assert_eq!(consumed_data, [0xFFu8; 64]);
    }

    #[test]
    fn getdata_first_wchar_read_allocates_at_most_the_cache() {
        let diags = DiagSink::new();
        let mut result_set = positioned(
            text_result(-9),
            one_cell(value::Kind::Text("Alice".to_owned())),
        );
        let mut data = [0xFFu8; 64];
        let mut indicator: SQLLEN = -1;
        let (return_code, allocations) = counted_get_data(
            &mut result_set,
            &diags,
            SQL_C_WCHAR,
            data.as_mut_ptr() as SQLPOINTER,
            64,
            &mut indicator,
        );
        assert!(
            allocations <= 1,
            "first WCHAR read allocated {allocations} times; only the encoded cache is allowed"
        );
        assert_eq!((return_code, indicator), (SQL_SUCCESS, 10));
        assert_eq!(
            &data[..10],
            &[0x41, 0x00, 0x6c, 0x00, 0x69, 0x00, 0x63, 0x00, 0x65, 0x00]
        );
        assert_eq!(&data[10..12], &[0x00, 0x00]);
        assert!(
            result_set
                .cursor
                .read_state
                .as_ref()
                .expect("read state")
                .consumed
        );
    }

    #[test]
    fn getdata_char_ascii_part_read_continues_without_allocating() {
        let diags = DiagSink::new();
        let mut result_set = positioned(
            text_result(-9),
            one_cell(value::Kind::Text("Alice".to_owned())),
        );
        let mut data = [0xFFu8; 4];
        let mut indicator: SQLLEN = -1;
        // SAFETY: the target holds 4 bytes and the indicator is live.
        let return_code = unsafe {
            result_set.get_data_defaults(
                &diags,
                1,
                SQL_C_CHAR,
                data.as_mut_ptr() as SQLPOINTER,
                4,
                &mut indicator,
            )
        };
        assert_eq!((return_code, indicator), (SQL_SUCCESS_WITH_INFO, 5));
        assert_eq!(&data[..4], b"Ali\0");
        assert_eq!(diags.records()[0].state_str(), "01004");

        let mut continuation = [0xFFu8; 64];
        let mut continuation_indicator: SQLLEN = -1;
        let (return_code, allocations) = counted_get_data(
            &mut result_set,
            &diags,
            SQL_C_CHAR,
            continuation.as_mut_ptr() as SQLPOINTER,
            64,
            &mut continuation_indicator,
        );
        assert_eq!(allocations, 0, "CHAR continuation allocated");
        assert_eq!((return_code, continuation_indicator), (SQL_SUCCESS, 2));
        assert_eq!(&continuation[..3], b"ce\0");
        assert!(
            result_set
                .cursor
                .read_state
                .as_ref()
                .expect("read state")
                .consumed
        );

        let mut consumed_data = [0xFFu8; 64];
        let mut consumed_indicator: SQLLEN = 77;
        let (return_code, allocations) = counted_get_data(
            &mut result_set,
            &diags,
            SQL_C_CHAR,
            consumed_data.as_mut_ptr() as SQLPOINTER,
            64,
            &mut consumed_indicator,
        );
        assert_eq!(allocations, 0, "consumed CHAR read allocated");
        assert_eq!(return_code, SQL_NO_DATA);
        assert_eq!(consumed_indicator, 77);
        assert_eq!(consumed_data, [0xFFu8; 64]);
    }

    #[test]
    fn getdata_first_char_read_allocates_at_most_the_cache() {
        let diags = DiagSink::new();
        let mut result_set = positioned(
            text_result(-9),
            one_cell(value::Kind::Text("Alice".to_owned())),
        );
        let mut data = [0xFFu8; 64];
        let mut indicator: SQLLEN = -1;
        let (return_code, allocations) = counted_get_data(
            &mut result_set,
            &diags,
            SQL_C_CHAR,
            data.as_mut_ptr() as SQLPOINTER,
            64,
            &mut indicator,
        );
        assert!(
            allocations <= 1,
            "first CHAR read allocated {allocations} times; only the encoded cache is allowed"
        );
        assert_eq!((return_code, indicator), (SQL_SUCCESS, 5));
        assert_eq!(&data[..6], b"Alice\0");
        assert!(
            result_set
                .cursor
                .read_state
                .as_ref()
                .expect("read state")
                .consumed
        );
    }

    #[test]
    fn getdata_fixed_target_allocates_nothing() {
        let diags = DiagSink::new();
        let mut result_set = positioned(
            text_result(i32::from(SQL_INTEGER)),
            one_cell(value::Kind::Integer(7)),
        );
        let mut data = [0xFFu8; 4];
        let mut indicator: SQLLEN = -1;
        let (return_code, allocations) = counted_get_data(
            &mut result_set,
            &diags,
            SQL_C_SLONG,
            data.as_mut_ptr() as SQLPOINTER,
            0,
            &mut indicator,
        );
        assert_eq!(allocations, 0, "fixed SQL_C_SLONG read allocated");
        assert_eq!((return_code, indicator), (SQL_SUCCESS, 4));
        assert_eq!(data, 7_i32.to_le_bytes());
        assert!(
            result_set
                .cursor
                .read_state
                .as_ref()
                .expect("read state")
                .consumed
        );

        let mut second_data = [0xFFu8; 4];
        let mut second_indicator: SQLLEN = 77;
        let (return_code, allocations) = counted_get_data(
            &mut result_set,
            &diags,
            SQL_C_SLONG,
            second_data.as_mut_ptr() as SQLPOINTER,
            0,
            &mut second_indicator,
        );
        assert_eq!(allocations, 0, "consumed fixed read allocated");
        assert_eq!(return_code, SQL_NO_DATA);
        assert_eq!(second_indicator, 77);
        assert_eq!(second_data, [0xFFu8; 4]);
    }

    #[test]
    fn getdata_binary_part_read_continues_without_allocating() {
        let diags = DiagSink::new();
        let mut result_set = positioned(
            text_result(i32::from(SQL_VARBINARY)),
            one_cell(value::Kind::Binary(vec![0, 1, 0xff])),
        );
        let mut data = [0xFFu8; 1];
        let mut indicator: SQLLEN = -1;
        // SAFETY: the target holds 1 byte and the indicator is live.
        let return_code = unsafe {
            result_set.get_data_defaults(
                &diags,
                1,
                SQL_C_BINARY,
                data.as_mut_ptr() as SQLPOINTER,
                1,
                &mut indicator,
            )
        };
        assert_eq!((return_code, indicator), (SQL_SUCCESS_WITH_INFO, 3));
        assert_eq!(&data[..1], &[0]);
        assert_eq!(diags.records()[0].state_str(), "01004");

        let mut continuation = [0xFFu8; 3];
        let mut continuation_indicator: SQLLEN = -1;
        let (return_code, allocations) = counted_get_data(
            &mut result_set,
            &diags,
            SQL_C_BINARY,
            continuation.as_mut_ptr() as SQLPOINTER,
            3,
            &mut continuation_indicator,
        );
        assert_eq!(allocations, 0, "BINARY continuation allocated");
        assert_eq!((return_code, continuation_indicator), (SQL_SUCCESS, 2));
        assert_eq!(&continuation[..2], &[1, 0xff]);
        assert!(
            result_set
                .cursor
                .read_state
                .as_ref()
                .expect("read state")
                .consumed
        );

        let mut consumed_data = [0xFFu8; 3];
        let mut consumed_indicator: SQLLEN = 77;
        let (return_code, allocations) = counted_get_data(
            &mut result_set,
            &diags,
            SQL_C_BINARY,
            consumed_data.as_mut_ptr() as SQLPOINTER,
            3,
            &mut consumed_indicator,
        );
        assert_eq!(allocations, 0, "consumed BINARY read allocated");
        assert_eq!(return_code, SQL_NO_DATA);
        assert_eq!(consumed_indicator, 77);
        assert_eq!(consumed_data, [0xFFu8; 3]);
    }

    #[test]
    fn getdata_first_binary_read_allocates_nothing() {
        let diags = DiagSink::new();
        let mut result_set = positioned(
            text_result(i32::from(SQL_VARBINARY)),
            one_cell(value::Kind::Binary(vec![0, 1, 0xff])),
        );
        let mut data = [0xFFu8; 64];
        let mut indicator: SQLLEN = -1;
        let (return_code, allocations) = counted_get_data(
            &mut result_set,
            &diags,
            SQL_C_BINARY,
            data.as_mut_ptr() as SQLPOINTER,
            64,
            &mut indicator,
        );
        assert_eq!(allocations, 0, "binary read allocated");
        assert_eq!((return_code, indicator), (SQL_SUCCESS, 3));
        assert_eq!(&data[..3], &[0, 1, 0xff]);
        assert!(
            result_set
                .cursor
                .read_state
                .as_ref()
                .expect("read state")
                .consumed
        );
    }
}
