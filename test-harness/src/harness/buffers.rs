use crate::parameter_baselines::ParameterValue;
use crate::*;
use flex_odbc::odbc::convert::types::{
    CType, SQL_C_BINARY, SQL_C_DEFAULT, SQL_C_GUID, SQL_C_NUMERIC, SQL_C_WCHAR, SqlType,
};
use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard};

/// How a `SQLTables` filter argument is shaped: a null pointer, a
/// NUL-terminated buffer (`SQL_NTS`), or an explicit byte length.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FilterKind {
    Null,
    Nts,
    Explicit,
}

/// One `SQLTables` filter argument.
///
/// The text is owned so the caller can build all four filters before the call.
/// A NULL filter is the application's null pointer (unconstrained); an empty
/// `text` with [`FilterKind::Explicit`] is a valid zero-length filter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FilterArg {
    pub kind: FilterKind,
    pub text: Vec<u8>,
    pub length: SQLSMALLINT,
}

impl FilterArg {
    pub fn null() -> Self {
        Self {
            kind: FilterKind::Null,
            text: Vec::new(),
            length: 0,
        }
    }

    pub fn nts(text: &[u8]) -> Self {
        let mut text = text.to_vec();
        text.push(0);
        Self {
            kind: FilterKind::Nts,
            text,
            length: SQL_NTS_LEN,
        }
    }

    pub fn explicit(text: &[u8], length: SQLSMALLINT) -> Self {
        debug_assert!(
            length < 0 || usize::try_from(length).unwrap_or(usize::MAX) <= text.len(),
            "explicit filter length {length} exceeds the {} byte text",
            text.len()
        );
        Self {
            kind: FilterKind::Explicit,
            text: text.to_vec(),
            length,
        }
    }

    pub(crate) fn pointer_length(&mut self) -> (*mut SQLCHAR, SQLSMALLINT) {
        match self.kind {
            FilterKind::Null => (std::ptr::null_mut(), 0),
            FilterKind::Nts => (self.text.as_mut_ptr(), SQL_NTS_LEN),
            FilterKind::Explicit => (self.text.as_mut_ptr(), self.length),
        }
    }
}

/// The buffers a bound fetch wrote for one column.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BoundValue {
    pub column: SQLUSMALLINT,
    pub target_type: SQLSMALLINT,
    /// The indicator the driver wrote, or `None` when the application passed
    /// a null indicator pointer.
    pub indicator: Option<SQLLEN>,
    /// The data buffer after the fetch (the C type's size for fixed targets,
    /// `BufferLength` bytes for character targets).
    pub bytes: Vec<u8>,
}

/// The bookmark cell an application points `SQL_ATTR_FETCH_BOOKMARK_PTR` at.
/// The variable-length bookmark is driver-defined, so the replay feeds back the
/// value the driver itself wrote instead of an asserted literal.
#[derive(Debug, Clone, Copy)]
pub enum FetchBookmarkSource {
    /// The retained data buffer bound to this column (column 0 after a fetch).
    Column(SQLUSMALLINT),
    /// A little-endian 8-byte cell holding this value. A fixed-length bookmark
    /// reads its low 4 bytes.
    Value(u64),
}

/// One bound column's retained application buffers.
pub(crate) struct BoundColumn {
    target_type: SQLSMALLINT,
    data: Vec<u8>,
    /// The application's logical buffer size (the C type's size for a fixed
    /// target or `BufferLength` for a character target).
    size: usize,
    /// The indicator cell, padded so a positive `SQL_ATTR_ROW_BIND_OFFSET_PTR`
    /// shift stays in bounds.
    indicator: Option<Vec<u8>>,
}

/// Per-driver application buffers retained by [`DriverApi::bind_col`] so
/// [`DriverApi::fetch_bound`] can report what the driver wrote. The driver
/// stores the raw addresses, so the buffers must outlive the binding.
#[derive(Default)]
pub(crate) struct BoundBuffers {
    columns: Mutex<HashMap<(usize, SQLUSMALLINT), BoundColumn>>,
    /// The row-wise bind offset cell per statement, when the application set
    /// `SQL_ATTR_ROW_BIND_OFFSET_PTR`.
    offsets: Mutex<HashMap<usize, Box<isize>>>,
    /// The bookmark cell per statement, when the application points
    /// `SQL_ATTR_FETCH_BOOKMARK_PTR` at an explicit value.
    fetch_bookmarks: Mutex<HashMap<usize, Box<[u8; 8]>>>,
}

/// Bytes of headroom added to every retained data buffer so a positive
/// `SQL_ATTR_ROW_BIND_OFFSET_PTR` shift stays in bounds.
const BIND_OFFSET_HEADROOM: usize = 64;

/// Rows a retained binding buffer must accommodate: the host writes one
/// element per rowset element, and a replay scenario's rowset size is at most
/// this. Row-wise binding multiplies this by the bind type.
const BOUND_ARRAY_ROWS: usize = 16;

impl BoundBuffers {
    pub(crate) fn lock(&self) -> MutexGuard<'_, HashMap<(usize, SQLUSMALLINT), BoundColumn>> {
        self.columns
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    pub(crate) fn remove(&self, stmt: SQLHSTMT, column: SQLUSMALLINT) {
        self.lock().remove(&(stmt as usize, column));
    }

    /// Drop every retained buffer for a statement after the host has released
    /// its bindings (`SQL_UNBIND`, `SQL_DROP`, or the handle free).
    pub(crate) fn remove_statement(&self, stmt: SQLHSTMT) {
        self.lock()
            .retain(|(handle, _), _| *handle != stmt as usize);
        self.offsets
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .remove(&(stmt as usize));
        self.fetch_bookmarks
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .remove(&(stmt as usize));
    }

    /// Store the row-wise bind offset cell and return its address for the
    /// driver's `SQL_ATTR_ROW_BIND_OFFSET_PTR`.
    pub(crate) fn set_bind_offset(&self, stmt: SQLHSTMT, offset: isize) -> *mut SQLLEN {
        let mut cell = Box::new(offset as SQLLEN);
        let pointer = &mut *cell as *mut SQLLEN;
        self.offsets
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .insert(stmt as usize, cell);
        pointer
    }

    pub(crate) fn bind_offset(&self, stmt: SQLHSTMT) -> isize {
        self.offsets
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .get(&(stmt as usize))
            .map(|cell| **cell)
            .unwrap_or(0)
    }

    /// Resolve a `SQL_ATTR_FETCH_BOOKMARK_PTR` source to a retained cell. A
    /// column source points at that column's bound data buffer, which the
    /// driver itself filled with the bookmark; the value source stores an
    /// explicit little-endian 8-byte cell.
    pub(crate) fn fetch_bookmark_pointer(
        &self,
        stmt: SQLHSTMT,
        source: FetchBookmarkSource,
    ) -> *mut std::ffi::c_void {
        match source {
            FetchBookmarkSource::Column(column) => {
                let mut columns = self.lock();
                columns
                    .get_mut(&(stmt as usize, column))
                    .map(|entry| entry.data.as_mut_ptr().cast())
                    .unwrap_or(std::ptr::null_mut())
            }
            FetchBookmarkSource::Value(value) => {
                let mut cell = Box::new(value.to_le_bytes());
                let pointer = cell.as_mut_ptr().cast();
                self.fetch_bookmarks
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner())
                    .insert(stmt as usize, cell);
                pointer
            }
        }
    }

    pub(crate) fn store(
        &self,
        stmt: SQLHSTMT,
        column: SQLUSMALLINT,
        target_type: SQLSMALLINT,
        data: Vec<u8>,
        size: usize,
        indicator: Option<Vec<u8>>,
    ) {
        self.lock().insert(
            (stmt as usize, column),
            BoundColumn {
                target_type,
                data,
                size,
                indicator,
            },
        );
    }

    /// The bound columns of a statement in ascending column order, applying
    /// the current row-wise bind offset.
    pub(crate) fn snapshot(&self, stmt: SQLHSTMT) -> Vec<BoundValue> {
        let offset = self.bind_offset(stmt);
        let shift = usize::try_from(offset).unwrap_or(0);
        let columns = self.lock();
        let mut values: Vec<BoundValue> = columns
            .iter()
            .filter(|((handle, _), _)| *handle == stmt as usize)
            .map(|((_, column), entry)| {
                let start = shift.min(entry.data.len());
                let end = start.saturating_add(entry.size).min(entry.data.len());
                let indicator = entry.indicator.as_ref().map(|bytes| {
                    let mut cell = [0_u8; std::mem::size_of::<SQLLEN>()];
                    if let Some(slice) = bytes.get(shift..shift + cell.len()) {
                        cell.copy_from_slice(slice);
                    }
                    SQLLEN::from_le_bytes(cell)
                });
                BoundValue {
                    column: *column,
                    target_type: entry.target_type,
                    indicator,
                    bytes: entry.data[start..end].to_vec(),
                }
            })
            .collect();
        values.sort_by_key(|value| value.column);
        values
    }
}

/// One parameter's retained data buffer and indicator cell.
type RetainedParameter = (Vec<u8>, Option<Box<SQLLEN>>);

/// Per-driver parameter buffers retained by [`DriverApi::bind_parameter`] so the
/// APD/IPD pointer fields stay non-null for the whole binding. The driver stores
/// the raw addresses, so the buffers must outlive the binding.
#[derive(Default)]
pub(crate) struct ParamBuffers {
    parameters: Mutex<HashMap<(usize, SQLUSMALLINT), RetainedParameter>>,
}

impl ParamBuffers {
    pub(crate) fn lock(&self) -> MutexGuard<'_, HashMap<(usize, SQLUSMALLINT), RetainedParameter>> {
        self.parameters
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    pub(crate) fn store(
        &self,
        stmt: SQLHSTMT,
        parameter: SQLUSMALLINT,
        data: Vec<u8>,
        indicator: Option<Box<SQLLEN>>,
    ) {
        self.lock()
            .insert((stmt as usize, parameter), (data, indicator));
    }

    /// The retained value buffer and indicator of a bound parameter, as the
    /// driver left them after the last execute. `None` when the parameter was
    /// not bound with a value buffer, or when its indicator pointer was null.
    pub(crate) fn read(
        &self,
        stmt: SQLHSTMT,
        parameter: SQLUSMALLINT,
    ) -> Option<(Vec<u8>, SQLLEN)> {
        let guard = self.lock();
        let (data, indicator) = guard.get(&(stmt as usize, parameter))?;
        let indicator = indicator.as_ref().map(|value| **value)?;
        Some((data.clone(), indicator))
    }
}

/// Bind one parameter through a driver call, retaining the buffers on success.
///
/// `buffer_length` overrides the value buffer's length (for example a negative
/// authored length); `indicator` is `None` for a null `StrLen_or_IndPtr` or the
/// seeded indicator cell for a real buffer.
///
/// # Safety
///
/// `bind` must be the driver's `SQLBindParameter`, and `stmt` a live statement
/// handle. The returned buffers are handed to that driver only.
#[allow(clippy::too_many_arguments)]
pub(crate) unsafe fn bind_parameter_retained(
    buffers: &ParamBuffers,
    bind: impl FnOnce(*mut std::ffi::c_void, SQLLEN, *mut SQLLEN) -> SQLRETURN,
    stmt: SQLHSTMT,
    parameter: SQLUSMALLINT,
    value_type: SQLSMALLINT,
    value: ParameterValuePointer,
    buffer_length: Option<SQLLEN>,
    indicator: Option<SQLLEN>,
) -> SQLRETURN {
    let mut data = if value == ParameterValuePointer::Buffer {
        // Fixed targets use their C size; character and other variable targets
        // get a representative buffer. The value is not read by these captures.
        let length = buffer_length
            .and_then(|length| usize::try_from(length).ok())
            .unwrap_or_else(|| {
                CType::try_from(value_type)
                    .ok()
                    .and_then(CType::size)
                    .unwrap_or(256)
            });
        vec![0u8; length]
    } else {
        Vec::new()
    };
    let data_ptr = match value {
        ParameterValuePointer::Buffer => data.as_mut_ptr().cast(),
        ParameterValuePointer::Null => std::ptr::null_mut(),
        ParameterValuePointer::Token(token) => token as *mut std::ffi::c_void,
    };
    let passed_length = buffer_length.unwrap_or(data.len() as SQLLEN);
    let mut indicator_value: Option<Box<SQLLEN>> = indicator.map(Box::new);
    let indicator_ptr = indicator_value
        .as_mut()
        .map_or(std::ptr::null_mut(), |value| &mut **value as *mut SQLLEN);
    let return_code = bind(data_ptr, passed_length, indicator_ptr);
    if return_code == SQL_SUCCESS || return_code == SQL_SUCCESS_WITH_INFO {
        buffers.store(stmt, parameter, data, indicator_value);
    }
    return_code
}

/// Encode a fixture value for `SQLBindParameter`.
///
/// Character values are the active-code-page bytes plus a NUL for `SQL_C_CHAR`
/// and UTF-16LE plus a NUL for `SQL_C_WCHAR`; the returned indicator is the byte
/// length without the terminator, and `BufferLength` is `data.len()`. A fixed C
/// value is its little-endian representation with the C type's size as the
/// indicator.
// A fixture value whose C type does not match the binding is a test-authoring
// error, so panicking with the mismatch is the intended report.
#[allow(clippy::panic)]
pub(crate) fn parameter_value_bytes(
    value: &ParameterValue,
    value_type: SQLSMALLINT,
    parameter_type: SQLSMALLINT,
) -> (Vec<u8>, SQLLEN) {
    // `SQL_C_DEFAULT` resolves to the bound SQL type's default C type before
    // classification (D8), so the mock seeds the buffer as that C type.
    let value_type = if value_type == SQL_C_DEFAULT {
        SqlType::try_from(parameter_type)
            .map(|sql_type| sql_type.default_c_type() as SQLSMALLINT)
            .unwrap_or(value_type)
    } else {
        value_type
    };
    // `SQL_C_BINARY` and the output-only fixed targets (`SQL_C_NUMERIC`,
    // `SQL_C_GUID`) carry a typed fixture value that is not the C buffer's
    // shape; the mock only needs a correctly sized buffer for the bind.
    if value_type == SQL_C_BINARY {
        return match value {
            ParameterValue::Text(text) => {
                let data = encode_ansi(text);
                let indicator = data.len() as SQLLEN;
                (data, indicator)
            }
            ParameterValue::Integer(number) => (number.to_le_bytes().to_vec(), 4),
            ParameterValue::Float(number) => (number.to_le_bytes().to_vec(), 4),
            ParameterValue::Double(number) => (number.to_le_bytes().to_vec(), 8),
            ParameterValue::Date(date) => (date.to_bytes(), 6),
            ParameterValue::Time(time) => (time.to_bytes(), 6),
            ParameterValue::Timestamp(timestamp) => (timestamp.to_bytes(), 16),
        };
    }
    if matches!(value_type, SQL_C_NUMERIC | SQL_C_GUID) {
        let size = CType::try_from(value_type)
            .ok()
            .and_then(CType::size)
            .unwrap_or(0);
        return (vec![0u8; size], size as SQLLEN);
    }
    if !value.matches_type(value_type) {
        panic!(
            "SQLBindParameter value {value:?} does not match C type {value_type} \
             (expected SQL_C_CHAR, SQL_C_WCHAR, SQL_C_SLONG, SQL_C_FLOAT, \
             SQL_C_DOUBLE, SQL_C_TYPE_DATE, SQL_C_TYPE_TIME, or \
             SQL_C_TYPE_TIMESTAMP)"
        );
    }
    match value {
        ParameterValue::Text(text) => {
            let mut data = if value_type == SQL_C_WCHAR {
                text.encode_utf16()
                    .flat_map(|unit| unit.to_le_bytes())
                    .collect()
            } else {
                encode_ansi(text)
            };
            let indicator = data.len() as SQLLEN;
            data.push(0);
            if value_type == SQL_C_WCHAR {
                data.push(0);
            }
            (data, indicator)
        }
        ParameterValue::Integer(number) => (number.to_le_bytes().to_vec(), 4),
        ParameterValue::Float(number) => (number.to_le_bytes().to_vec(), 4),
        ParameterValue::Double(number) => (number.to_le_bytes().to_vec(), 8),
        ParameterValue::Date(date) => (date.to_bytes(), 6),
        ParameterValue::Time(time) => (time.to_bytes(), 6),
        ParameterValue::Timestamp(timestamp) => (timestamp.to_bytes(), 16),
    }
}

/// Bind one parameter with its actual value bytes, retaining the buffers on
/// success.
///
/// # Safety
///
/// `bind` must be the driver's `SQLBindParameter`, and `stmt` a live statement
/// handle. The retained buffers are handed to that driver only.
pub(crate) unsafe fn bind_parameter_value_retained(
    buffers: &ParamBuffers,
    bind: impl FnOnce(*mut std::ffi::c_void, SQLLEN, *mut SQLLEN) -> SQLRETURN,
    stmt: SQLHSTMT,
    parameter: SQLUSMALLINT,
    mut data: Vec<u8>,
    indicator: SQLLEN,
) -> SQLRETURN {
    let buffer_length = data.len() as SQLLEN;
    let data_ptr = data.as_mut_ptr().cast();
    let mut indicator_value = Box::new(indicator);
    let indicator_ptr = &mut *indicator_value as *mut SQLLEN;
    let return_code = bind(data_ptr, buffer_length, indicator_ptr);
    if return_code == SQL_SUCCESS || return_code == SQL_SUCCESS_WITH_INFO {
        buffers.store(stmt, parameter, data, Some(indicator_value));
    }
    return_code
}

/// The data buffer for a C target: the C type's size for fixed targets and
/// `BufferLength` bytes for character and deferred targets, plus headroom for a
/// positive row-wise bind offset.
fn bound_buffer(target_type: SQLSMALLINT, buffer_length: SQLLEN) -> Vec<u8> {
    let size = CType::try_from(target_type)
        .ok()
        .and_then(CType::size)
        .unwrap_or_else(|| usize::try_from(buffer_length).unwrap_or(0));
    // Leave room for a row-wise bind type as well as column-wise array
    // elements: the host writes one element per rowset row.
    vec![0u8; size.max(64) * BOUND_ARRAY_ROWS + BIND_OFFSET_HEADROOM]
}

/// Bind one column through a driver call, retaining the buffers on success.
///
/// # Safety
///
/// `bind` must be the driver's `SQLBindCol`, and `stmt` a live statement
/// handle. The returned buffers are handed to that driver only.
#[allow(clippy::too_many_arguments)]
pub(crate) unsafe fn bind_retained(
    buffers: &BoundBuffers,
    bind: impl FnOnce(SQLPOINTER, SQLLEN, *mut SQLLEN) -> SQLRETURN,
    stmt: SQLHSTMT,
    column: SQLUSMALLINT,
    target_type: SQLSMALLINT,
    buffer_length: SQLLEN,
    target: bool,
    indicator: bool,
) -> SQLRETURN {
    if !target {
        let return_code = bind(std::ptr::null_mut(), buffer_length, std::ptr::null_mut());
        if return_code == SQL_SUCCESS || return_code == SQL_SUCCESS_WITH_INFO {
            buffers.remove(stmt, column);
        }
        return return_code;
    }

    let mut data = bound_buffer(target_type, buffer_length);
    let size = CType::try_from(target_type)
        .ok()
        .and_then(CType::size)
        .unwrap_or_else(|| usize::try_from(buffer_length).unwrap_or(0));
    let mut indicator_value = indicator.then(|| {
        vec![0u8; std::mem::size_of::<SQLLEN>() * BOUND_ARRAY_ROWS + BIND_OFFSET_HEADROOM]
    });
    let indicator_ptr = indicator_value
        .as_mut()
        .map_or(std::ptr::null_mut(), |value| value.as_mut_ptr().cast());
    let return_code = bind(data.as_mut_ptr().cast(), buffer_length, indicator_ptr);
    if return_code == SQL_SUCCESS || return_code == SQL_SUCCESS_WITH_INFO {
        buffers.store(stmt, column, target_type, data, size, indicator_value);
    }
    return_code
}

/// Whether a return code carries a successful result (with or without info).
pub(crate) fn success(return_code: SQLRETURN) -> bool {
    return_code == SQL_SUCCESS || return_code == SQL_SUCCESS_WITH_INFO
}

/// Snapshot bound buffers after a fetch.
pub(crate) fn fetch_bound_values(
    buffers: &BoundBuffers,
    return_code: SQLRETURN,
    stmt: SQLHSTMT,
) -> (SQLRETURN, Vec<BoundValue>) {
    let values = if return_code == SQL_SUCCESS || return_code == SQL_SUCCESS_WITH_INFO {
        buffers.snapshot(stmt)
    } else {
        Vec::new()
    };
    (return_code, values)
}

/// Per-driver rowset output buffers retained by
/// [`DriverApi::set_stmt_attr_row_status_ptr`] and
/// [`DriverApi::set_stmt_attr_rows_fetched_ptr`] so a fetch can report what the
/// driver wrote.
#[derive(Default)]
pub(crate) struct RowsetBuffers {
    row_status: Mutex<HashMap<usize, Vec<SQLUSMALLINT>>>,
    rows_fetched: Mutex<HashMap<usize, Box<SQLULEN>>>,
}

/// The largest status array a replay scenario needs; the driver writes one
/// entry per rowset element.
const ROW_STATUS_CAPACITY: usize = 1024;

impl RowsetBuffers {
    pub(crate) fn set_row_status(&self, stmt: SQLHSTMT) -> *mut SQLUSMALLINT {
        let mut statuses = vec![0u16; ROW_STATUS_CAPACITY];
        let pointer = statuses.as_mut_ptr();
        self.row_status
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .insert(stmt as usize, statuses);
        pointer
    }

    pub(crate) fn set_rows_fetched(&self, stmt: SQLHSTMT) -> *mut SQLULEN {
        let mut cell = Box::new(0usize);
        let pointer = &mut *cell as *mut SQLULEN;
        self.rows_fetched
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .insert(stmt as usize, cell);
        pointer
    }

    pub(crate) fn fetched(&self, stmt: SQLHSTMT) -> Option<SQLULEN> {
        self.rows_fetched
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .get(&(stmt as usize))
            .map(|cell| **cell)
    }

    pub(crate) fn statuses(&self, stmt: SQLHSTMT, rowset_size: usize) -> Vec<SQLUSMALLINT> {
        self.row_status
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .get(&(stmt as usize))
            .map(|statuses| statuses[..rowset_size.min(statuses.len())].to_vec())
            .unwrap_or_default()
    }

    pub(crate) fn remove_statement(&self, stmt: SQLHSTMT) {
        let key = &(stmt as usize);
        self.row_status
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .remove(key);
        self.rows_fetched
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .remove(key);
    }
}

/// The rowset size the host currently has for a statement.
pub(crate) fn current_rowset_size(stmt: SQLHSTMT) -> usize {
    let (return_code, value) = get_stmt_attr_handle(stmt, SQL_ATTR_ROW_ARRAY_SIZE);
    if success(return_code) && value as usize > 0 {
        value as usize
    } else {
        1
    }
}

/// The outputs of one `SQLExtendedFetch` call.
///
/// The statement-level fields report what the driver wrote to
/// `SQL_ATTR_ROWS_FETCHED_PTR`/`SQL_ATTR_ROW_STATUS_PTR`, which the 2.x
/// entrypoint must leave untouched while it fills the call's own buffers.
#[derive(Debug, Default)]
pub struct ExtendedFetchOutcome {
    pub return_code: SQLRETURN,
    pub bindings: Vec<BoundValue>,
    pub row_count: SQLULEN,
    pub row_status: Vec<SQLUSMALLINT>,
    pub stmt_rows_fetched: Option<SQLULEN>,
    pub stmt_row_status: Vec<SQLUSMALLINT>,
}

/// The `SQLBindParameter` `ParameterValuePtr` an application passes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParameterValuePointer {
    /// A scratch buffer the driver may read for an ordinary input value.
    Buffer,
    /// A null `ParameterValuePtr` (a NULL or data-at-execution parameter).
    Null,
    /// An opaque application token passed as the pointer value, returned by
    /// `SQLParamData` while its data is being supplied.
    Token(usize),
}

#[cfg(test)]
mod tests {
    use super::{BoundBuffers, parameter_value_bytes};
    use crate::SQLHSTMT;
    use crate::convert::types::{
        SQL_C_DOUBLE, SQL_C_SLONG, SQL_C_TYPE_TIMESTAMP, SQL_DOUBLE, SQL_INTEGER,
        SQL_TYPE_TIMESTAMP,
    };
    use crate::parameter_baselines::{ParameterValue, Timestamp};

    fn statement(token: usize) -> SQLHSTMT {
        token as SQLHSTMT
    }

    #[test]
    fn fixed_parameter_values_encode_their_c_type() {
        let (data, indicator) =
            parameter_value_bytes(&ParameterValue::Integer(-2), SQL_C_SLONG, SQL_INTEGER);
        assert_eq!(data, (-2i32).to_le_bytes());
        assert_eq!(indicator, 4);

        let (data, indicator) =
            parameter_value_bytes(&ParameterValue::Double(2.5), SQL_C_DOUBLE, SQL_DOUBLE);
        assert_eq!(data, 2.5f64.to_le_bytes());
        assert_eq!(indicator, 8);

        let timestamp = Timestamp::parse("2023-01-01T00:00:00").expect("timestamp");
        let (data, indicator) = parameter_value_bytes(
            &ParameterValue::Timestamp(timestamp),
            SQL_C_TYPE_TIMESTAMP,
            SQL_TYPE_TIMESTAMP,
        );
        assert_eq!(data.len(), 16);
        assert_eq!(&data[..2], &2023i16.to_le_bytes());
        assert_eq!(&data[2..4], &1u16.to_le_bytes());
        assert_eq!(indicator, 16);
    }
    #[test]
    fn retained_buffers_are_keyed_by_statement_and_column() {
        let buffers = BoundBuffers::default();
        let stmt = statement(1);
        let other = statement(2);

        let mut indicator = vec![0u8; 8];
        indicator.copy_from_slice(&5isize.to_le_bytes());
        buffers.store(stmt, 2, -8, vec![0; 4], 4, None);
        buffers.store(stmt, 1, 1, vec![0; 8], 8, Some(indicator));
        buffers.store(other, 1, 1, vec![0; 8], 8, None);

        // Snapshot reports one statement's columns in ascending order.
        let snapshot = buffers.snapshot(stmt);
        assert_eq!(snapshot.len(), 2);
        assert_eq!(snapshot[0].column, 1);
        assert_eq!(snapshot[0].indicator, Some(5));
        assert_eq!(snapshot[1].column, 2);
        assert_eq!(snapshot[1].indicator, None);

        // A single-column unbind leaves the other column's buffers.
        buffers.remove(stmt, 1);
        assert_eq!(buffers.snapshot(stmt).len(), 1);
        assert_eq!(buffers.snapshot(stmt)[0].column, 2);

        // SQL_UNBIND/SQL_DROP drop every buffer for the statement only.
        buffers.remove_statement(stmt);
        assert!(buffers.snapshot(stmt).is_empty());
        assert_eq!(buffers.snapshot(other).len(), 1);
    }
}
