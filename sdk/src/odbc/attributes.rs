//! Host-local statement and connection attributes.
//!
//! `SQLSetStmtAttr`/`SQLGetStmtAttr` and `SQLSetConnectAttr`/
//! `SQLGetConnectAttr` split the attribute set ([ADR
//! 0012](../../../docs/adr/0012-attribute-passthrough.md)). The host answers
//! the attributes its own machinery needs ([`StatementAttributes`], the
//! statement descriptor headers, and the connection gates/deadline mirror)
//! locally; every other attribute is forwarded to the sidecar.
//!
//! The tables below are the host-owned policy:
//!
//! - an attribute whose behavior the host honors is stored and read back;
//!   `SQL_ATTR_MAX_ROWS` caps the cursor, and the row bind type, bind offset
//!   pointer, row array size, row status pointer, and rows-fetched pointer are
//!   stored in the statement's implicit descriptors;
//! - a read-only attribute rejects a set and reads back its live value;
//! - a forwarded identifier is [`AttributeError::Unknown`] here, so the FFI
//!   adapter sends it to the sidecar instead.
//!
//! `SQL_ATTR_MAX_ROWS`, `SQL_ATTR_KEYSET_SIZE`, and `SQL_ATTR_ROW_ARRAY_SIZE`
//! are the stored attributes with behavior: the cursor returns at most the row
//! limit per result set, a keyset size is substituted with 0 while a cursor is
//! open, and each fetch consumes up to the array size rows. Both substituted
//! values are restored when the cursor closes.

use std::sync::atomic::{AtomicIsize, AtomicU8, AtomicUsize, Ordering};
use std::time::Duration;

use crate::odbc::descriptor::Descriptor;
use crate::odbc::result_set::{BookmarkMode, CursorType};
use crate::odbc::*;

impl AttributeError {
    /// The SQLSTATE the reference assigns to this failure.
    pub fn sql_state(&self) -> &'static str {
        match self {
            Self::Unknown(_) | Self::ReadOnly(_) => "HY092",
            Self::Unsupported(_) => "HYC00",
            Self::InvalidValue(_) => "HY024",
        }
    }

    /// The diagnostic message for this failure.
    pub fn message(&self) -> String {
        match self {
            Self::Unknown(attribute) => {
                format!("Invalid attribute/option identifier: {attribute}")
            }
            Self::Unsupported(what) => {
                format!("Optional feature not implemented: {what}")
            }
            Self::InvalidValue(detail) => {
                format!("Invalid attribute value: {detail}")
            }
            Self::ReadOnly(detail) => {
                format!("Invalid attribute/option identifier: {detail}")
            }
        }
    }
}

/// A value an attribute read returns.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AttributeValue {
    /// An integer attribute, in the width [`value_width`] names.
    Integer(isize),
    /// A character attribute, in the active code page.
    Text(String),
}

/// The outcome of recording an attribute.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AttributeSet {
    /// The requested value was recorded.
    Applied,
    /// The driver cannot honor the requested value, so it substitutes a similar
    /// one; the call returns `SQL_SUCCESS_WITH_INFO`/`01S02`.
    Substituted(&'static str),
}

/// Why an attribute set or get failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AttributeError {
    /// The identifier is not an attribute this driver defines (`HY092`).
    Unknown(SQLINTEGER),
    /// The attribute is defined and the value is legal, but the driver does not
    /// implement its behavior (`HYC00`).
    Unsupported(&'static str),
    /// The attribute is defined but the value is not legal (`HY024`).
    InvalidValue(String),
    /// The attribute is defined but read-only (`HY092`).
    ReadOnly(&'static str),
}

/// The cursor capabilities the connected sidecar advertised, as the
/// parameter object [`StatementAttributes::set`] consults.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CursorCapabilities {
    /// Whether the sidecar advertised a static cursor.
    pub static_cursor: bool,
    /// Whether bookmarks are available on the static snapshot.
    pub bookmarks: bool,
    /// Whether positioned update/delete/refresh is available on the static
    /// snapshot.
    pub set_pos: bool,
}

/// The width of an attribute's integer output.
///
/// The row-count attributes are `SQLULEN` values; the quiet-mode window handle
/// and the row bind offset pointer are pointers, and the rest are
/// `SQLUINTEGER`.
pub fn value_width(attribute: SQLINTEGER) -> usize {
    match attribute {
        SQL_ATTR_MAX_ROWS
        | SQL_ATTR_QUERY_TIMEOUT
        | SQL_ATTR_ROW_ARRAY_SIZE
        | SQL_ATTR_KEYSET_SIZE
        | SQL_ATTR_MAX_LENGTH
        | SQL_ATTR_ROW_NUMBER
        | SQL_ATTR_USE_BOOKMARKS
        | SQL_ATTR_APP_ROW_DESC
        | SQL_ATTR_APP_PARAM_DESC
        | SQL_ATTR_IMP_ROW_DESC
        | SQL_ATTR_IMP_PARAM_DESC
        | SQL_ATTR_PARAM_BIND_TYPE
        | SQL_ATTR_PARAMSET_SIZE => std::mem::size_of::<SQLULEN>(),
        SQL_ATTR_QUIET_MODE
        | SQL_ATTR_ROW_BIND_OFFSET_PTR
        | SQL_ATTR_ROW_OPERATION_PTR
        | SQL_ATTR_ROW_STATUS_PTR
        | SQL_ATTR_ROWS_FETCHED_PTR
        | SQL_ATTR_FETCH_BOOKMARK_PTR
        | SQL_ATTR_PARAM_BIND_OFFSET_PTR
        | SQL_ATTR_PARAM_OPERATION_PTR
        | SQL_ATTR_PARAM_STATUS_PTR
        | SQL_ATTR_PARAMS_PROCESSED_PTR => std::mem::size_of::<SQLPOINTER>(),
        _ => std::mem::size_of::<SQLUINTEGER>(),
    }
}

/// Validate and store `SQL_ATTR_ROW_BIND_TYPE` in the statement's ARD header
/// `SQL_DESC_BIND_TYPE`.
///
/// `SQL_BIND_BY_COLUMN` (0) selects column-wise binding and any positive value
/// is a row-wise element size; a negative value is `HY024` and leaves the
/// stored header unchanged.
pub(crate) fn set_row_bind_type(
    ard: &Descriptor,
    value: isize,
) -> Result<AttributeSet, AttributeError> {
    if value < 0 {
        return Err(AttributeError::InvalidValue(
            "SQL_ATTR_ROW_BIND_TYPE must be SQL_BIND_BY_COLUMN or a row size".to_owned(),
        ));
    }
    ard.set_bind_type(value as SQLLEN);
    Ok(AttributeSet::Applied)
}

/// Store `SQL_ATTR_ROW_BIND_OFFSET_PTR` in the statement's ARD header
/// `SQL_DESC_BIND_OFFSET_PTR`; a null pointer clears it.
pub(crate) fn set_row_bind_offset_ptr(ard: &Descriptor, pointer: usize) {
    ard.set_bind_offset_ptr(pointer);
}

/// The host cap on the fetch rowset size (`SQL_ATTR_ROW_ARRAY_SIZE`, the
/// `SQL_ROWSET_SIZE` alias, and the ARD header `SQL_DESC_ARRAY_SIZE`).
///
/// One fetch writes one `SQLUSMALLINT` row status per rowset element, so this
/// bound keeps that status array at or below 128 KiB. A larger value is
/// `HY024` on the statement-attribute path and `HY092` on the `SQLSetDescField`
/// header write, and leaves the stored size unchanged.
pub(crate) const MAX_ROW_ARRAY_SIZE: usize = 65_535;

/// Validate and store `SQL_ATTR_ROW_ARRAY_SIZE` in the statement's ARD header
/// `SQL_DESC_ARRAY_SIZE`.
///
/// A native value in `1..=MAX_ROW_ARRAY_SIZE` is honored; 0 (including a null
/// `ValuePtr`), a negative value, and a value above the host cap are `HY024`
/// and leave the stored header unchanged.
pub(crate) fn set_row_array_size(
    ard: &Descriptor,
    value: isize,
) -> Result<AttributeSet, AttributeError> {
    if value < 1 {
        return Err(AttributeError::InvalidValue(
            "SQL_ATTR_ROW_ARRAY_SIZE must be at least 1".to_owned(),
        ));
    }
    if value > MAX_ROW_ARRAY_SIZE as isize {
        return Err(AttributeError::InvalidValue(format!(
            "SQL_ATTR_ROW_ARRAY_SIZE must not exceed {MAX_ROW_ARRAY_SIZE}"
        )));
    }
    ard.set_array_size(value as SQLLEN);
    Ok(AttributeSet::Applied)
}

/// Store `SQL_ATTR_ROW_STATUS_PTR` in the statement's IRD header
/// `SQL_DESC_ARRAY_STATUS_PTR`; any address, including null, is accepted.
pub(crate) fn set_row_status_ptr(ird: &Descriptor, pointer: usize) {
    ird.set_array_status_ptr(pointer);
}

/// Store `SQL_ATTR_ROW_OPERATION_PTR` in the statement's effective ARD header
/// `SQL_DESC_ARRAY_STATUS_PTR` (ADR 0040); any address, including null, is
/// accepted.
pub(crate) fn set_row_operation_ptr(ard: &Descriptor, pointer: usize) {
    ard.set_array_status_ptr(pointer);
}

/// Store `SQL_ATTR_ROWS_FETCHED_PTR` in the statement's IRD header
/// `SQL_DESC_ROWS_PROCESSED_PTR`; any address, including null, is accepted.
pub(crate) fn set_rows_fetched_ptr(ird: &Descriptor, pointer: usize) {
    ird.set_rows_processed_ptr(pointer);
}

/// Validate and store `SQL_ATTR_PARAM_BIND_TYPE` in the statement's APD header
/// `SQL_DESC_BIND_TYPE` (ADR 0029).
///
/// `SQL_PARAM_BIND_BY_COLUMN` (0) selects column-wise binding and any positive
/// value is a row-wise element size; a negative value is `HY024` and leaves the
/// stored header unchanged.
pub(crate) fn set_param_bind_type(
    apd: &Descriptor,
    value: isize,
) -> Result<AttributeSet, AttributeError> {
    if value < 0 {
        return Err(AttributeError::InvalidValue(
            "SQL_ATTR_PARAM_BIND_TYPE must be SQL_PARAM_BIND_BY_COLUMN or a row size".to_owned(),
        ));
    }
    apd.set_bind_type(value as SQLLEN);
    Ok(AttributeSet::Applied)
}

/// Store `SQL_ATTR_PARAM_BIND_OFFSET_PTR` in the statement's APD header
/// `SQL_DESC_BIND_OFFSET_PTR`; a null pointer clears it.
pub(crate) fn set_param_bind_offset_ptr(apd: &Descriptor, pointer: usize) {
    apd.set_bind_offset_ptr(pointer);
}

/// Store `SQL_ATTR_PARAM_OPERATION_PTR` in the statement's APD header
/// `SQL_DESC_ARRAY_STATUS_PTR`; a null pointer means every set proceeds.
pub(crate) fn set_param_operation_ptr(apd: &Descriptor, pointer: usize) {
    apd.set_array_status_ptr(pointer);
}

/// Store `SQL_ATTR_PARAM_STATUS_PTR` in the statement's IPD header
/// `SQL_DESC_ARRAY_STATUS_PTR`; a null pointer means no status values.
pub(crate) fn set_param_status_ptr(ipd: &Descriptor, pointer: usize) {
    ipd.set_array_status_ptr(pointer);
}

/// Store `SQL_ATTR_PARAMS_PROCESSED_PTR` in the statement's IPD header
/// `SQL_DESC_ROWS_PROCESSED_PTR` at `SQLULEN *` width (ADR 0029).
pub(crate) fn set_param_processed_ptr(ipd: &Descriptor, pointer: usize) {
    ipd.set_rows_processed_ptr(pointer);
}

/// Validate and store `SQL_ATTR_PARAMSET_SIZE` in the statement's APD header
/// `SQL_DESC_ARRAY_SIZE` (ADR 0029).
///
/// A value in `1..=MAX_ROW_ARRAY_SIZE` is honored; 0, a negative value, and a
/// value above the host cap are `HY024` and leave the stored size unchanged. A
/// value above one against a sidecar without `supports_parameter_arrays` is
/// `HYC00` and also leaves the stored size unchanged.
pub(crate) fn set_param_set_size(
    apd: &Descriptor,
    value: isize,
    supported: bool,
) -> Result<AttributeSet, AttributeError> {
    if value < 1 {
        return Err(AttributeError::InvalidValue(
            "SQL_ATTR_PARAMSET_SIZE must be at least 1".to_owned(),
        ));
    }
    if value > MAX_ROW_ARRAY_SIZE as isize {
        return Err(AttributeError::InvalidValue(format!(
            "SQL_ATTR_PARAMSET_SIZE must not exceed {MAX_ROW_ARRAY_SIZE}"
        )));
    }
    if value > 1 && !supported {
        return Err(AttributeError::Unsupported(
            "parameter arrays are not supported by this sidecar",
        ));
    }
    apd.set_array_size(value as SQLLEN);
    Ok(AttributeSet::Applied)
}

/// The statement attributes the host can honor or report.
pub struct StatementAttributes {
    /// The effective `SQL_ATTR_MAX_ROWS` limit the open cursor was installed
    /// with; 0 means unlimited.
    max_rows: AtomicUsize,
    /// The application's last requested `SQL_ATTR_MAX_ROWS`, restored in place
    /// of the open-cursor substitute when the cursor closes.
    requested_max_rows: AtomicUsize,
    /// The effective `SQL_ATTR_KEYSET_SIZE`; always 0 while a cursor is open.
    keyset_size: AtomicUsize,
    /// The application's last requested `SQL_ATTR_KEYSET_SIZE`, restored when
    /// the cursor closes and re-substituted when the next cursor opens.
    requested_keyset_size: AtomicUsize,
    retrieve_data: AtomicIsize,
    /// The effective cursor type (forward-only or static). A static request is
    /// stored only when the connected sidecar advertises support (ADR 0010
    /// decision 2).
    cursor_type: AtomicIsize,
    /// The application's last requested cursor type (any of the four ODBC
    /// values), restored in place of a `01S02` substitute when the cursor
    /// closes.
    requested_cursor_type: AtomicIsize,
    /// The effective `SQL_ATTR_CURSOR_SCROLLABLE` value implied by the cursor
    /// consistency table (ADR 0010 decision 2).
    scrollable: AtomicIsize,
    /// The effective `SQL_ATTR_CURSOR_SENSITIVITY` value implied by the cursor
    /// consistency table.
    sensitivity: AtomicIsize,
    /// The effective `SQL_ATTR_CONCURRENCY`; `SQL_CONCUR_READ_ONLY` while the
    /// cursor is open because this driver supports no updatable cursor.
    concurrency: AtomicIsize,
    /// The application's last requested concurrency (any of the four ODBC
    /// values), restored in place of a `01S02` substitute when the cursor
    /// closes.
    requested_concurrency: AtomicIsize,
    /// `SQL_ATTR_QUERY_TIMEOUT` in seconds; 0 means no deadline.
    query_timeout: AtomicIsize,
    /// The effective `SQL_ATTR_USE_BOOKMARKS` mode, snapshotted into the result
    /// set when the cursor opens (ADR 0010 decision 12).
    bookmark_mode: AtomicIsize,
    /// `SQL_ATTR_FETCH_BOOKMARK_PTR`, the application's bookmark cell address;
    /// 0 is the default null pointer.
    fetch_bookmark_ptr: AtomicUsize,
    /// `SQL_ATTR_MAX_LENGTH`: the pre-conversion source-byte cap; 0 means
    /// unlimited.
    max_length: AtomicUsize,
    /// The statement-level `SQL_ATTR_ASYNC_ENABLE` override, or -1 when the
    /// statement inherits the connection value.
    async_enable: AtomicIsize,
}

impl StatementAttributes {
    pub fn new() -> Self {
        Self {
            max_rows: AtomicUsize::new(0),
            requested_max_rows: AtomicUsize::new(0),
            keyset_size: AtomicUsize::new(0),
            requested_keyset_size: AtomicUsize::new(0),
            retrieve_data: AtomicIsize::new(SQL_RD_ON),
            cursor_type: AtomicIsize::new(SQL_CURSOR_FORWARD_ONLY),
            requested_cursor_type: AtomicIsize::new(SQL_CURSOR_FORWARD_ONLY),
            scrollable: AtomicIsize::new(SQL_NONSCROLLABLE),
            sensitivity: AtomicIsize::new(SQL_SENSITIVITY_UNSPECIFIED),
            concurrency: AtomicIsize::new(SQL_CONCUR_READ_ONLY),
            requested_concurrency: AtomicIsize::new(SQL_CONCUR_READ_ONLY),
            query_timeout: AtomicIsize::new(0),
            bookmark_mode: AtomicIsize::new(SQL_UB_OFF),
            fetch_bookmark_ptr: AtomicUsize::new(0),
            max_length: AtomicUsize::new(0),
            async_enable: AtomicIsize::new(-1),
        }
    }

    /// Whether the host answers this statement attribute locally. Every other
    /// identifier is forwarded to the sidecar (ADR 0012 decision 3).
    pub fn owns(attribute: SQLINTEGER) -> bool {
        matches!(
            attribute,
            SQL_ATTR_MAX_ROWS
                | SQL_ATTR_KEYSET_SIZE
                | SQL_ATTR_MAX_LENGTH
                | SQL_ATTR_ASYNC_ENABLE
                | SQL_ATTR_QUERY_TIMEOUT
                | SQL_ATTR_RETRIEVE_DATA
                | SQL_ATTR_CURSOR_TYPE
                | SQL_ATTR_CURSOR_SCROLLABLE
                | SQL_ATTR_CURSOR_SENSITIVITY
                | SQL_ATTR_CONCURRENCY
                | SQL_ATTR_ROW_BIND_TYPE
                | SQL_ATTR_ROW_BIND_OFFSET_PTR
                | SQL_ATTR_ROW_ARRAY_SIZE
                | SQL_ROWSET_SIZE
                | SQL_ATTR_ROW_STATUS_PTR
                | SQL_ATTR_ROW_OPERATION_PTR
                | SQL_ATTR_ROWS_FETCHED_PTR
                | SQL_ATTR_APP_ROW_DESC
                | SQL_ATTR_APP_PARAM_DESC
                | SQL_ATTR_IMP_ROW_DESC
                | SQL_ATTR_IMP_PARAM_DESC
                | SQL_ATTR_ROW_NUMBER
                | SQL_ATTR_USE_BOOKMARKS
                | SQL_ATTR_FETCH_BOOKMARK_PTR
                | SQL_ATTR_PARAM_BIND_OFFSET_PTR
                | SQL_ATTR_PARAM_BIND_TYPE
                | SQL_ATTR_PARAM_OPERATION_PTR
                | SQL_ATTR_PARAM_STATUS_PTR
                | SQL_ATTR_PARAMS_PROCESSED_PTR
                | SQL_ATTR_PARAMSET_SIZE
        )
    }

    /// The `SQL_ATTR_MAX_ROWS` limit; 0 means unlimited.
    pub fn max_rows(&self) -> usize {
        self.max_rows.load(Ordering::Acquire)
    }

    /// `SQL_ATTR_MAX_LENGTH`; 0 means unlimited.
    pub fn max_length(&self) -> usize {
        self.max_length.load(Ordering::Acquire)
    }

    /// The statement-level `SQL_ATTR_ASYNC_ENABLE` override, if one was set.
    pub fn async_enable_override(&self) -> Option<isize> {
        let value = self.async_enable.load(Ordering::Acquire);
        (value >= 0).then_some(value)
    }

    /// The effective `SQL_ATTR_ASYNC_ENABLE` value: the statement override
    /// when set, otherwise the connection value.
    pub fn effective_async_enable(&self, connection_value: isize) -> isize {
        self.async_enable_override().unwrap_or(connection_value)
    }

    /// The effective `SQL_ATTR_ASYNC_ENABLE` boolean.
    pub fn async_enabled(&self, connection_value: isize) -> bool {
        self.effective_async_enable(connection_value) == SQL_ASYNC_ENABLE_ON
    }

    /// The effective bookmark mode. A non-OFF mode is stored only when the
    /// sidecar advertised bookmark support (ADR 0010 decision 12).
    pub fn bookmark_mode(&self) -> BookmarkMode {
        match self.bookmark_mode.load(Ordering::Acquire) {
            SQL_UB_VARIABLE => BookmarkMode::Variable,
            SQL_UB_ON => BookmarkMode::Fixed,
            _ => BookmarkMode::Off,
        }
    }

    /// `SQL_ATTR_FETCH_BOOKMARK_PTR`; 0 is the default null pointer.
    pub fn fetch_bookmark_ptr(&self) -> usize {
        self.fetch_bookmark_ptr.load(Ordering::Acquire)
    }

    /// `SQL_ATTR_RETRIEVE_DATA`: `true` for `SQL_RD_ON` (the default) and
    /// `false` for `SQL_RD_OFF`, which suppresses bound-column retrieval.
    pub fn retrieve_data(&self) -> bool {
        self.retrieve_data.load(Ordering::Acquire) != SQL_RD_OFF
    }

    /// The statement operation deadline `SQL_ATTR_QUERY_TIMEOUT` names; `None`
    /// when it is 0.
    pub fn query_timeout(&self) -> Option<Duration> {
        seconds_deadline(self.query_timeout.load(Ordering::Acquire))
    }

    /// The effective cursor type. A static cursor is stored only when the
    /// sidecar advertised support; every other type is forward-only.
    pub fn cursor_type(&self) -> CursorType {
        if self.cursor_type.load(Ordering::Acquire) == SQL_CURSOR_STATIC {
            CursorType::Static
        } else {
            CursorType::ForwardOnly
        }
    }

    /// Restore the application's requested cursor, concurrency, row-limit, and
    /// keyset values in place of their `01S02` substitutes when the cursor
    /// closes (ADR 0010 decision 2, ADR 0012 decision 2).
    pub fn restore_requested(&self) {
        let requested = self.requested_cursor_type.load(Ordering::Acquire);
        self.cursor_type.store(requested, Ordering::Release);
        if requested == SQL_CURSOR_STATIC {
            self.scrollable.store(SQL_SCROLLABLE, Ordering::Release);
            self.sensitivity
                .store(SQL_SENSITIVITY_INSENSITIVE, Ordering::Release);
        } else {
            self.scrollable.store(SQL_NONSCROLLABLE, Ordering::Release);
        }
        self.concurrency.store(
            self.requested_concurrency.load(Ordering::Acquire),
            Ordering::Release,
        );
        self.max_rows.store(
            self.requested_max_rows.load(Ordering::Acquire),
            Ordering::Release,
        );
        self.keyset_size.store(
            self.requested_keyset_size.load(Ordering::Acquire),
            Ordering::Release,
        );
    }

    /// Apply the `01S02` substitutes for a cursor that is opening: the
    /// concurrency falls back to what this driver supports, and a requested
    /// keyset size is substituted with 0 because this driver has no keyset.
    /// The reference validates the requested value at execution time, so a
    /// value restored when the previous cursor closed is substituted again for
    /// this cursor's lifetime.
    pub fn substitute_for_open_cursor(&self) {
        self.substitute_for_open_cursor_with_capability(false);
    }

    /// Apply the `01S02` concurrency substitute for a cursor that is opening,
    /// with the connected sidecar's positioned-update capability. With
    /// `supports_set_pos` a requested `SQL_CONCUR_LOCK` stays locked and the
    /// optimistic modes substitute `SQL_CONCUR_LOCK`; without it every
    /// non-read-only request substitutes `SQL_CONCUR_READ_ONLY` (ADR 0010
    /// decision 13).
    pub fn substitute_for_open_cursor_with_capability(&self, set_pos_supported: bool) {
        let requested = self.requested_concurrency.load(Ordering::Acquire);
        let effective = match requested {
            SQL_CONCUR_LOCK if set_pos_supported => SQL_CONCUR_LOCK,
            SQL_CONCUR_VALUES | SQL_CONCUR_ROWVER if set_pos_supported => SQL_CONCUR_LOCK,
            SQL_CONCUR_VALUES | SQL_CONCUR_ROWVER | SQL_CONCUR_LOCK => SQL_CONCUR_READ_ONLY,
            _ => requested,
        };
        self.concurrency.store(effective, Ordering::Release);
        let requested_keyset = self.requested_keyset_size.load(Ordering::Acquire);
        self.keyset_size.store(
            if requested_keyset > 0 {
                0
            } else {
                requested_keyset
            },
            Ordering::Release,
        );
    }

    /// The effective `SQL_ATTR_CONCURRENCY` value.
    pub fn concurrency(&self) -> isize {
        self.concurrency.load(Ordering::Acquire)
    }

    /// Store the effective cursor type and its implied scrollability.
    fn set_effective_cursor_type(&self, cursor_type: isize) {
        self.cursor_type.store(cursor_type, Ordering::Release);
        self.scrollable.store(
            if cursor_type == SQL_CURSOR_STATIC {
                SQL_SCROLLABLE
            } else {
                SQL_NONSCROLLABLE
            },
            Ordering::Release,
        );
    }

    /// Apply the effective cursor type and implied sensitivity for a
    /// requested cursor type, substituting a requested keyset-driven,
    /// dynamic, or unsupported static cursor (ADR 0010 decision 2).
    fn apply_cursor_type(&self, requested: isize, static_supported: bool) -> AttributeSet {
        match requested {
            SQL_CURSOR_FORWARD_ONLY => {
                self.set_effective_cursor_type(SQL_CURSOR_FORWARD_ONLY);
                AttributeSet::Applied
            }
            SQL_CURSOR_STATIC if static_supported => {
                self.set_effective_cursor_type(SQL_CURSOR_STATIC);
                self.sensitivity
                    .store(SQL_SENSITIVITY_INSENSITIVE, Ordering::Release);
                AttributeSet::Applied
            }
            SQL_CURSOR_KEYSET_DRIVEN | SQL_CURSOR_DYNAMIC | SQL_CURSOR_STATIC => {
                // Keyset-driven and dynamic substitute static when the sidecar
                // supports it; everything falls back to forward-only
                // otherwise (ADR 0010 decision 1).
                let effective = if static_supported {
                    SQL_CURSOR_STATIC
                } else {
                    SQL_CURSOR_FORWARD_ONLY
                };
                self.set_effective_cursor_type(effective);
                self.sensitivity.store(
                    if effective == SQL_CURSOR_STATIC {
                        SQL_SENSITIVITY_INSENSITIVE
                    } else {
                        SQL_SENSITIVITY_UNSPECIFIED
                    },
                    Ordering::Release,
                );
                AttributeSet::Substituted(
                    "the requested scrollable cursor is not implemented; the cursor type is substituted",
                )
            }
            _ => {
                self.set_effective_cursor_type(SQL_CURSOR_FORWARD_ONLY);
                AttributeSet::Applied
            }
        }
    }

    /// Re-apply the effective cursor type for a cursor opening from the
    /// application's requested value, which a close restored. A requested
    /// keyset-driven, dynamic, or unsupported static cursor substitutes again
    /// for the new cursor's lifetime.
    pub fn substitute_cursor_type_for_open_cursor(&self, static_supported: bool) {
        let requested = self.requested_cursor_type.load(Ordering::Acquire);
        self.apply_cursor_type(requested, static_supported);
    }

    /// Record one attribute. `value` is the application's `ValuePtr` cast to an
    /// integer. `caps` carries the connected sidecar's cursor capabilities:
    /// `static_cursor` gates `SQL_ATTR_CURSOR_TYPE`, `bookmarks` gates a
    /// non-OFF `SQL_ATTR_USE_BOOKMARKS` (ADR 0010 decision 12), and
    /// `static_cursor && set_pos` gates `SQL_CONCUR_LOCK` (ADR 0010 decision
    /// 13).
    ///
    /// `cursor_open` is true when a cursor is open on the statement. It makes
    /// `SQL_ATTR_MAX_ROWS` and `SQL_ATTR_KEYSET_SIZE` record only the
    /// application's request while the open cursor keeps its installed
    /// effective limit and keyset substitute.
    pub fn set(
        &self,
        attribute: SQLINTEGER,
        value: isize,
        caps: CursorCapabilities,
        cursor_open: bool,
    ) -> Result<AttributeSet, AttributeError> {
        let static_supported = caps.static_cursor;
        match attribute {
            SQL_ATTR_MAX_ROWS => self.set_max_rows(value, cursor_open),
            SQL_ATTR_KEYSET_SIZE => self.set_keyset_size(value, cursor_open),
            SQL_ATTR_MAX_LENGTH => {
                // This driver defines no data-source bounds: any value is
                // stored and read back at SQLULEN width.
                self.max_length.store(value as usize, Ordering::Release);
                Ok(AttributeSet::Applied)
            }
            SQL_ATTR_ASYNC_ENABLE => match value {
                SQL_ASYNC_ENABLE_OFF | SQL_ASYNC_ENABLE_ON => {
                    self.async_enable.store(value, Ordering::Release);
                    Ok(AttributeSet::Applied)
                }
                _ => Err(AttributeError::InvalidValue(format!(
                    "SQL_ATTR_ASYNC_ENABLE does not accept {value}"
                ))),
            },
            SQL_ATTR_RETRIEVE_DATA => match value {
                SQL_RD_OFF | SQL_RD_ON => {
                    self.retrieve_data.store(value, Ordering::Release);
                    Ok(AttributeSet::Applied)
                }
                _ => Err(AttributeError::InvalidValue(format!(
                    "SQL_ATTR_RETRIEVE_DATA does not accept {value}"
                ))),
            },
            // The driver has no data-source minimum or maximum, so every
            // nonnegative value is stored and read back without a `01S02`
            // substitute. 0 means no deadline.
            SQL_ATTR_QUERY_TIMEOUT => {
                if value < 0 {
                    return Err(AttributeError::InvalidValue(
                        "SQL_ATTR_QUERY_TIMEOUT must not be negative".to_owned(),
                    ));
                }
                self.query_timeout.store(value, Ordering::Release);
                Ok(AttributeSet::Applied)
            }
            SQL_ATTR_CURSOR_TYPE => self.set_cursor_type(value, static_supported),
            SQL_ATTR_CONCURRENCY => self.set_concurrency(value, caps),
            SQL_ATTR_CURSOR_SCROLLABLE => self.set_cursor_scrollable(value, static_supported),
            SQL_ATTR_CURSOR_SENSITIVITY => self.set_cursor_sensitivity(value, static_supported),
            SQL_ATTR_USE_BOOKMARKS => self.set_use_bookmarks(value, caps.bookmarks),
            SQL_ATTR_FETCH_BOOKMARK_PTR => {
                self.fetch_bookmark_ptr
                    .store(value as usize, Ordering::Release);
                Ok(AttributeSet::Applied)
            }
            SQL_ATTR_ROW_NUMBER => Err(AttributeError::ReadOnly(
                "SQL_ATTR_ROW_NUMBER is a read-only attribute",
            )),
            SQL_ATTR_APP_ROW_DESC
            | SQL_ATTR_APP_PARAM_DESC
            | SQL_ATTR_IMP_ROW_DESC
            | SQL_ATTR_IMP_PARAM_DESC => Err(AttributeError::Unsupported(
                "explicit descriptor attributes are not implemented",
            )),
            _ => Err(AttributeError::Unknown(attribute)),
        }
    }

    fn set_max_rows(
        &self,
        value: isize,
        cursor_open: bool,
    ) -> Result<AttributeSet, AttributeError> {
        if value < 0 {
            return Err(AttributeError::InvalidValue(
                "SQL_ATTR_MAX_ROWS must not be negative".to_owned(),
            ));
        }
        self.requested_max_rows
            .store(value as usize, Ordering::Release);
        if cursor_open {
            // The open cursor keeps the limit it was installed with;
            // the request applies to later result sets and is restored
            // when this cursor closes.
            Ok(AttributeSet::Substituted(
                "Option value changed: the open cursor keeps its row limit",
            ))
        } else {
            self.max_rows.store(value as usize, Ordering::Release);
            Ok(AttributeSet::Applied)
        }
    }

    fn set_keyset_size(
        &self,
        value: isize,
        cursor_open: bool,
    ) -> Result<AttributeSet, AttributeError> {
        if value < 0 {
            return Err(AttributeError::InvalidValue(
                "SQL_ATTR_KEYSET_SIZE must not be negative".to_owned(),
            ));
        }
        self.requested_keyset_size
            .store(value as usize, Ordering::Release);
        if value == 0 {
            self.keyset_size.store(0, Ordering::Release);
            Ok(AttributeSet::Applied)
        } else {
            // This driver has no keyset, so positively sized cursors
            // are substituted with 0. The open cursor keeps the
            // substitute it was installed with; the request is
            // restored when the cursor closes.
            if !cursor_open {
                self.keyset_size.store(0, Ordering::Release);
            }
            Ok(AttributeSet::Substituted(
                "Option value changed: the keyset size is substituted with 0",
            ))
        }
    }

    fn set_cursor_type(
        &self,
        value: isize,
        static_supported: bool,
    ) -> Result<AttributeSet, AttributeError> {
        match value {
            SQL_CURSOR_FORWARD_ONLY
            | SQL_CURSOR_KEYSET_DRIVEN
            | SQL_CURSOR_DYNAMIC
            | SQL_CURSOR_STATIC => {
                self.requested_cursor_type.store(value, Ordering::Release);
                Ok(self.apply_cursor_type(value, static_supported))
            }
            _ => Err(AttributeError::InvalidValue(format!(
                "SQL_ATTR_CURSOR_TYPE does not accept {value}"
            ))),
        }
    }

    fn set_concurrency(
        &self,
        value: isize,
        caps: CursorCapabilities,
    ) -> Result<AttributeSet, AttributeError> {
        let static_supported = caps.static_cursor;
        let set_pos_supported = caps.set_pos;
        match value {
            SQL_CONCUR_READ_ONLY => {
                // Read-only concurrency implies an insensitive cursor
                // (ADR 0010 decision 2 consistency table).
                self.requested_concurrency
                    .store(SQL_CONCUR_READ_ONLY, Ordering::Release);
                self.concurrency
                    .store(SQL_CONCUR_READ_ONLY, Ordering::Release);
                self.sensitivity
                    .store(SQL_SENSITIVITY_INSENSITIVE, Ordering::Release);
                Ok(AttributeSet::Applied)
            }
            SQL_CONCUR_LOCK if static_supported && set_pos_supported => {
                // A static snapshot can position and lock the target row.
                self.requested_concurrency.store(value, Ordering::Release);
                self.concurrency.store(SQL_CONCUR_LOCK, Ordering::Release);
                self.sensitivity
                    .store(SQL_SENSITIVITY_INSENSITIVE, Ordering::Release);
                Ok(AttributeSet::Applied)
            }
            SQL_CONCUR_LOCK | SQL_CONCUR_ROWVER | SQL_CONCUR_VALUES
                if static_supported && set_pos_supported =>
            {
                // Only LOCK is implemented; the optimistic modes substitute
                // LOCK with 01S02 (ADR 0010 decision 13).
                self.requested_concurrency.store(value, Ordering::Release);
                self.concurrency.store(SQL_CONCUR_LOCK, Ordering::Release);
                self.sensitivity
                    .store(SQL_SENSITIVITY_INSENSITIVE, Ordering::Release);
                Ok(AttributeSet::Substituted(
                    "optimistic concurrency is not implemented; the concurrency is substituted with SQL_CONCUR_LOCK",
                ))
            }
            SQL_CONCUR_LOCK | SQL_CONCUR_ROWVER | SQL_CONCUR_VALUES => {
                // Every ordered substitute is itself unsupported, so the
                // chain terminates at read-only; the request is restored
                // when the cursor closes.
                self.requested_concurrency.store(value, Ordering::Release);
                self.concurrency
                    .store(SQL_CONCUR_READ_ONLY, Ordering::Release);
                self.sensitivity
                    .store(SQL_SENSITIVITY_INSENSITIVE, Ordering::Release);
                Ok(AttributeSet::Substituted(
                    "updatable cursors are not implemented; the concurrency stays read-only",
                ))
            }
            _ => Err(AttributeError::InvalidValue(format!(
                "SQL_ATTR_CONCURRENCY does not accept {value}"
            ))),
        }
    }

    fn set_cursor_scrollable(
        &self,
        value: isize,
        static_supported: bool,
    ) -> Result<AttributeSet, AttributeError> {
        match value {
            SQL_NONSCROLLABLE => {
                self.set_effective_cursor_type(SQL_CURSOR_FORWARD_ONLY);
                Ok(AttributeSet::Applied)
            }
            SQL_SCROLLABLE if static_supported => {
                self.requested_cursor_type
                    .store(SQL_CURSOR_STATIC, Ordering::Release);
                self.set_effective_cursor_type(SQL_CURSOR_STATIC);
                self.sensitivity
                    .store(SQL_SENSITIVITY_INSENSITIVE, Ordering::Release);
                Ok(AttributeSet::Applied)
            }
            // A valid value this environment cannot provide; the reference
            // does not include this attribute in its 01S02 list.
            SQL_SCROLLABLE => Err(AttributeError::Unsupported(
                "scrollable cursors are not supported by this sidecar",
            )),
            _ => Err(AttributeError::InvalidValue(format!(
                "SQL_ATTR_CURSOR_SCROLLABLE does not accept {value}"
            ))),
        }
    }

    fn set_cursor_sensitivity(
        &self,
        value: isize,
        static_supported: bool,
    ) -> Result<AttributeSet, AttributeError> {
        match value {
            // The consistency table has no implied cursor-type change for
            // UNSPECIFIED; the application's value is simply read back.
            SQL_SENSITIVITY_UNSPECIFIED => {
                self.sensitivity
                    .store(SQL_SENSITIVITY_UNSPECIFIED, Ordering::Release);
                Ok(AttributeSet::Applied)
            }
            SQL_SENSITIVITY_INSENSITIVE if static_supported => {
                self.requested_cursor_type
                    .store(SQL_CURSOR_STATIC, Ordering::Release);
                self.set_effective_cursor_type(SQL_CURSOR_STATIC);
                self.sensitivity
                    .store(SQL_SENSITIVITY_INSENSITIVE, Ordering::Release);
                Ok(AttributeSet::Applied)
            }
            SQL_SENSITIVITY_INSENSITIVE | SQL_SENSITIVITY_SENSITIVE => Err(
                AttributeError::Unsupported("cursor sensitivity is not supported"),
            ),
            _ => Err(AttributeError::InvalidValue(format!(
                "SQL_ATTR_CURSOR_SENSITIVITY does not accept {value}"
            ))),
        }
    }

    fn set_use_bookmarks(
        &self,
        value: isize,
        bookmarks_supported: bool,
    ) -> Result<AttributeSet, AttributeError> {
        match value {
            SQL_UB_OFF => {
                self.bookmark_mode.store(SQL_UB_OFF, Ordering::Release);
                Ok(AttributeSet::Applied)
            }
            SQL_UB_ON | SQL_UB_VARIABLE if bookmarks_supported => {
                self.bookmark_mode.store(value, Ordering::Release);
                Ok(AttributeSet::Applied)
            }
            SQL_UB_ON | SQL_UB_VARIABLE => Err(AttributeError::Unsupported(
                "bookmarks are not supported by this sidecar",
            )),
            _ => Err(AttributeError::InvalidValue(format!(
                "SQL_ATTR_USE_BOOKMARKS does not accept {value}"
            ))),
        }
    }

    /// Read one attribute. `SQL_ATTR_ROW_NUMBER` is answered by the statement,
    /// not here, because it depends on the cursor.
    pub fn get(&self, attribute: SQLINTEGER) -> Result<AttributeValue, AttributeError> {
        let integer = |value: isize| Ok(AttributeValue::Integer(value));
        match attribute {
            SQL_ATTR_MAX_ROWS => integer(self.max_rows.load(Ordering::Acquire) as isize),
            SQL_ATTR_KEYSET_SIZE => integer(self.keyset_size.load(Ordering::Acquire) as isize),
            SQL_ATTR_MAX_LENGTH => integer(self.max_length.load(Ordering::Acquire) as isize),
            SQL_ATTR_ASYNC_ENABLE => {
                integer(self.async_enable_override().unwrap_or(SQL_ASYNC_ENABLE_OFF))
            }
            SQL_ATTR_RETRIEVE_DATA => integer(self.retrieve_data.load(Ordering::Acquire)),
            SQL_ATTR_QUERY_TIMEOUT => integer(self.query_timeout.load(Ordering::Acquire)),
            SQL_ATTR_CURSOR_TYPE => integer(self.cursor_type.load(Ordering::Acquire)),
            SQL_ATTR_CONCURRENCY => integer(self.concurrency.load(Ordering::Acquire)),
            SQL_ATTR_CURSOR_SCROLLABLE => integer(self.scrollable.load(Ordering::Acquire)),
            SQL_ATTR_CURSOR_SENSITIVITY => integer(self.sensitivity.load(Ordering::Acquire)),
            SQL_ATTR_USE_BOOKMARKS => integer(self.bookmark_mode.load(Ordering::Acquire)),
            SQL_ATTR_FETCH_BOOKMARK_PTR => {
                integer(self.fetch_bookmark_ptr.load(Ordering::Acquire) as isize)
            }
            SQL_ATTR_APP_ROW_DESC
            | SQL_ATTR_APP_PARAM_DESC
            | SQL_ATTR_IMP_ROW_DESC
            | SQL_ATTR_IMP_PARAM_DESC => Err(AttributeError::Unsupported(
                "explicit descriptor attributes are not implemented",
            )),
            _ => Err(AttributeError::Unknown(attribute)),
        }
    }
}

impl Default for StatementAttributes {
    fn default() -> Self {
        Self::new()
    }
}

/// Convert a stored timeout attribute in seconds to a deadline; 0 means no
/// deadline.
fn seconds_deadline(seconds: isize) -> Option<Duration> {
    (seconds > 0).then(|| Duration::from_secs(u64::try_from(seconds).unwrap_or(u64::MAX)))
}

/// The host's read-only mirror of the sidecar-owned `SQL_ATTR_AUTOCOMMIT`
/// value (ADR 0036).
///
/// The sidecar owns the attribute policy and read-back; the host keeps this
/// tri-state only to decide whether `SQLEndTran` crosses the wire and whether
/// `SQLDisconnect` takes the observing path. It is never read for
/// `SQLGetConnectAttr`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AutocommitMirror {
    On,
    Off,
    Unknown,
}

impl AutocommitMirror {
    const fn code(self) -> u8 {
        match self {
            Self::On => 0,
            Self::Off => 1,
            Self::Unknown => 2,
        }
    }

    const fn from_code(code: u8) -> Self {
        match code {
            1 => Self::Off,
            2 => Self::Unknown,
            _ => Self::On,
        }
    }
}

/// The connection-scope host state.
///
/// Every connection attribute except `SQL_ATTR_CONNECTION_DEAD` and the
/// character `SQL_ATTR_CURRENT_CATALOG` ABI is forwarded to the sidecar, which
/// owns the per-connection store and policy (ADR 0012). The host keeps only
/// the deadlines its own requests derive from a successful forwarded
/// `SQL_ATTR_LOGIN_TIMEOUT`/`SQL_ATTR_CONNECTION_TIMEOUT` set, and the
/// read-only autocommit mirror (ADR 0036).
pub struct ConnectionAttributes {
    login_timeout: AtomicIsize,
    connection_timeout: AtomicIsize,
    autocommit: AtomicU8,
    async_enable: AtomicIsize,
}

impl ConnectionAttributes {
    pub fn new() -> Self {
        Self {
            login_timeout: AtomicIsize::new(0),
            connection_timeout: AtomicIsize::new(0),
            autocommit: AtomicU8::new(AutocommitMirror::On.code()),
            async_enable: AtomicIsize::new(SQL_ASYNC_ENABLE_OFF),
        }
    }

    /// The connection-level `SQL_ATTR_ASYNC_ENABLE` value; default OFF.
    pub fn async_enable(&self) -> isize {
        self.async_enable.load(Ordering::Acquire)
    }

    /// Store a validated connection-level `SQL_ATTR_ASYNC_ENABLE` value.
    pub fn set_async_enable(&self, value: isize) {
        self.async_enable.store(value, Ordering::Release);
    }

    /// The autocommit mirror. Defaults to `On`; never read for
    /// `SQLGetConnectAttr`.
    pub fn autocommit(&self) -> AutocommitMirror {
        AutocommitMirror::from_code(self.autocommit.load(Ordering::Acquire))
    }

    /// Record a successful forwarded `SQL_ATTR_AUTOCOMMIT` set: `Off` for
    /// `SQL_AUTOCOMMIT_OFF`, `On` otherwise.
    pub fn record_autocommit(&self, value: isize) {
        let mirror = if value == SQL_AUTOCOMMIT_OFF {
            AutocommitMirror::Off
        } else {
            AutocommitMirror::On
        };
        self.autocommit.store(mirror.code(), Ordering::Release);
    }

    /// Record an outcome-unknown `SQL_ATTR_AUTOCOMMIT` set (timeout, cancel,
    /// transport failure, or malformed/unexpected reply).
    pub fn record_autocommit_unknown(&self) {
        self.autocommit
            .store(AutocommitMirror::Unknown.code(), Ordering::Release);
    }

    /// Reset the mirror to `On` (successful disconnect, failed connect,
    /// release, and transparent reopen).
    pub fn reset_autocommit(&self) {
        self.autocommit
            .store(AutocommitMirror::On.code(), Ordering::Release);
    }

    /// The connect and auth-exchange deadline `SQL_ATTR_LOGIN_TIMEOUT` names;
    /// `None` when it is 0.
    pub fn login_timeout(&self) -> Option<Duration> {
        seconds_deadline(self.login_timeout.load(Ordering::Acquire))
    }

    /// The catalog and information request deadline
    /// `SQL_ATTR_CONNECTION_TIMEOUT` names; `None` when it is 0.
    pub fn connection_timeout(&self) -> Option<Duration> {
        seconds_deadline(self.connection_timeout.load(Ordering::Acquire))
    }

    /// Record the deadline a successfully forwarded timeout set names. The
    /// mirror changes only when the sidecar accepted the set; every other
    /// identifier leaves it unchanged.
    pub fn record_timeout(&self, attribute: SQLINTEGER, seconds: isize) {
        match attribute {
            SQL_ATTR_LOGIN_TIMEOUT => self.login_timeout.store(seconds, Ordering::Release),
            SQL_ATTR_CONNECTION_TIMEOUT => {
                self.connection_timeout.store(seconds, Ordering::Release)
            }
            _ => {}
        }
    }
}

impl Default for ConnectionAttributes {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::odbc::descriptor::DescriptorKind;
    use crate::odbc::handles::StmtId;

    fn set(
        attributes: &StatementAttributes,
        attribute: SQLINTEGER,
        value: isize,
        cursor_open: bool,
    ) -> Result<AttributeSet, AttributeError> {
        attributes.set(attribute, value, CursorCapabilities::default(), cursor_open)
    }

    fn caps(static_cursor: bool, bookmarks: bool, set_pos: bool) -> CursorCapabilities {
        CursorCapabilities {
            static_cursor,
            bookmarks,
            set_pos,
        }
    }

    #[test]
    fn statement_defaults_are_reported() {
        let attributes = StatementAttributes::new();
        assert_eq!(attributes.max_rows(), 0);
        assert_eq!(
            attributes.get(SQL_ATTR_MAX_ROWS),
            Ok(AttributeValue::Integer(0))
        );
        assert_eq!(
            attributes.get(SQL_ATTR_KEYSET_SIZE),
            Ok(AttributeValue::Integer(0))
        );
        assert_eq!(
            attributes.get(SQL_ATTR_RETRIEVE_DATA),
            Ok(AttributeValue::Integer(SQL_RD_ON))
        );
        assert_eq!(
            attributes.get(SQL_ATTR_CURSOR_TYPE),
            Ok(AttributeValue::Integer(SQL_CURSOR_FORWARD_ONLY))
        );
        assert_eq!(
            attributes.get(SQL_ATTR_CONCURRENCY),
            Ok(AttributeValue::Integer(SQL_CONCUR_READ_ONLY))
        );
        assert_eq!(attributes.max_length(), 0);
        assert_eq!(
            attributes.get(SQL_ATTR_MAX_LENGTH),
            Ok(AttributeValue::Integer(0))
        );
        assert_eq!(attributes.async_enable_override(), None);
        assert_eq!(
            attributes.get(SQL_ATTR_ASYNC_ENABLE),
            Ok(AttributeValue::Integer(SQL_ASYNC_ENABLE_OFF))
        );
    }

    #[test]
    fn statement_max_length_accepts_any_ulen_and_ignores_cursor_state() {
        let attributes = StatementAttributes::new();
        for value in [0, 1, 17, 4096] {
            assert_eq!(
                set(&attributes, SQL_ATTR_MAX_LENGTH, value, false),
                Ok(AttributeSet::Applied)
            );
            assert_eq!(attributes.max_length(), value as usize);
            assert_eq!(
                attributes.get(SQL_ATTR_MAX_LENGTH),
                Ok(AttributeValue::Integer(value))
            );
        }
        // A set while a cursor reports open still stores the value without a
        // substitution (it is not an open-cursor option).
        assert_eq!(
            set(&attributes, SQL_ATTR_MAX_LENGTH, 7, true),
            Ok(AttributeSet::Applied)
        );
        assert_eq!(
            attributes.get(SQL_ATTR_MAX_LENGTH),
            Ok(AttributeValue::Integer(7))
        );
    }

    #[test]
    fn statement_async_enable_override_and_effective_value() {
        let attributes = StatementAttributes::new();
        assert_eq!(attributes.async_enable_override(), None);
        assert_eq!(
            attributes.effective_async_enable(SQL_ASYNC_ENABLE_OFF),
            SQL_ASYNC_ENABLE_OFF
        );
        assert_eq!(
            attributes.effective_async_enable(SQL_ASYNC_ENABLE_ON),
            SQL_ASYNC_ENABLE_ON
        );
        assert!(!attributes.async_enabled(SQL_ASYNC_ENABLE_OFF));
        assert!(attributes.async_enabled(SQL_ASYNC_ENABLE_ON));

        for value in [SQL_ASYNC_ENABLE_OFF, SQL_ASYNC_ENABLE_ON] {
            assert_eq!(
                set(&attributes, SQL_ATTR_ASYNC_ENABLE, value, false),
                Ok(AttributeSet::Applied)
            );
            assert_eq!(attributes.async_enable_override(), Some(value));
            assert_eq!(
                attributes.effective_async_enable(SQL_ASYNC_ENABLE_OFF),
                value
            );
            assert_eq!(
                attributes.effective_async_enable(SQL_ASYNC_ENABLE_ON),
                value
            );
        }
        for invalid in [2, -1, 100] {
            assert!(matches!(
                set(&attributes, SQL_ATTR_ASYNC_ENABLE, invalid, false),
                Err(AttributeError::InvalidValue(_))
            ));
            // The rejected value leaves the previous override in place.
            assert_eq!(
                attributes.async_enable_override(),
                Some(SQL_ASYNC_ENABLE_ON)
            );
        }
    }

    #[test]
    fn connection_async_enable_defaults_off_and_round_trips() {
        let attributes = ConnectionAttributes::new();
        assert_eq!(attributes.async_enable(), SQL_ASYNC_ENABLE_OFF);
        attributes.set_async_enable(SQL_ASYNC_ENABLE_ON);
        assert_eq!(attributes.async_enable(), SQL_ASYNC_ENABLE_ON);
        attributes.set_async_enable(SQL_ASYNC_ENABLE_OFF);
        assert_eq!(attributes.async_enable(), SQL_ASYNC_ENABLE_OFF);
    }

    #[test]
    fn statement_query_timeout_round_trips() {
        let attributes = StatementAttributes::new();
        assert_eq!(attributes.query_timeout(), None);

        assert_eq!(
            set(&attributes, SQL_ATTR_QUERY_TIMEOUT, 5, false),
            Ok(AttributeSet::Applied)
        );
        assert_eq!(
            attributes.get(SQL_ATTR_QUERY_TIMEOUT),
            Ok(AttributeValue::Integer(5))
        );
        assert_eq!(attributes.query_timeout(), Some(Duration::from_secs(5)));

        // 0 is accepted and means no deadline.
        assert_eq!(
            set(&attributes, SQL_ATTR_QUERY_TIMEOUT, 0, false),
            Ok(AttributeSet::Applied)
        );
        assert_eq!(
            attributes.get(SQL_ATTR_QUERY_TIMEOUT),
            Ok(AttributeValue::Integer(0))
        );
        assert_eq!(attributes.query_timeout(), None);

        // A negative value is rejected and leaves the stored value unchanged.
        assert_eq!(
            set(&attributes, SQL_ATTR_QUERY_TIMEOUT, 7, false),
            Ok(AttributeSet::Applied)
        );
        assert!(matches!(
            set(&attributes, SQL_ATTR_QUERY_TIMEOUT, -1, false),
            Err(AttributeError::InvalidValue(_))
        ));
        assert_eq!(
            attributes.get(SQL_ATTR_QUERY_TIMEOUT),
            Ok(AttributeValue::Integer(7))
        );
    }

    #[test]
    fn statement_max_rows_is_stored_and_negative_is_rejected() {
        let attributes = StatementAttributes::new();
        assert_eq!(
            set(&attributes, SQL_ATTR_MAX_ROWS, 5, false),
            Ok(AttributeSet::Applied)
        );
        assert_eq!(attributes.max_rows(), 5);
        assert_eq!(
            attributes.get(SQL_ATTR_MAX_ROWS),
            Ok(AttributeValue::Integer(5))
        );
        assert!(matches!(
            set(&attributes, SQL_ATTR_MAX_ROWS, -1, false),
            Err(AttributeError::InvalidValue(_))
        ));
        assert_eq!(attributes.max_rows(), 5);
        assert_eq!(
            attributes.get(SQL_ATTR_MAX_ROWS),
            Ok(AttributeValue::Integer(5))
        );

        // A set while the cursor is open records the request but reports the
        // effective limit the cursor was installed with.
        assert_eq!(
            set(&attributes, SQL_ATTR_MAX_ROWS, 7, true),
            Ok(AttributeSet::Substituted(
                "Option value changed: the open cursor keeps its row limit"
            ))
        );
        assert_eq!(attributes.max_rows(), 5);
        assert_eq!(
            attributes.get(SQL_ATTR_MAX_ROWS),
            Ok(AttributeValue::Integer(5))
        );
        // Closing the cursor restores the request.
        attributes.restore_requested();
        assert_eq!(
            attributes.get(SQL_ATTR_MAX_ROWS),
            Ok(AttributeValue::Integer(7))
        );
    }

    #[test]
    fn max_rows_set_while_open_reads_back_the_effective_limit() {
        let attributes = StatementAttributes::new();
        assert_eq!(
            set(&attributes, SQL_ATTR_MAX_ROWS, 3, false),
            Ok(AttributeSet::Applied)
        );
        assert_eq!(
            attributes.get(SQL_ATTR_MAX_ROWS),
            Ok(AttributeValue::Integer(3))
        );

        // Opening a cursor keeps the effective limit 3.
        attributes.substitute_for_open_cursor();
        assert_eq!(
            set(&attributes, SQL_ATTR_MAX_ROWS, 5, true),
            Ok(AttributeSet::Substituted(
                "Option value changed: the open cursor keeps its row limit"
            ))
        );
        assert_eq!(attributes.max_rows(), 3);
        assert_eq!(
            attributes.get(SQL_ATTR_MAX_ROWS),
            Ok(AttributeValue::Integer(3))
        );

        // Closing restores the requested 5, and a new cursor is installed at 5.
        attributes.restore_requested();
        assert_eq!(
            attributes.get(SQL_ATTR_MAX_ROWS),
            Ok(AttributeValue::Integer(5))
        );
        attributes.substitute_for_open_cursor();
        assert_eq!(attributes.max_rows(), 5);
        assert_eq!(
            set(&attributes, SQL_ATTR_MAX_ROWS, 9, true),
            Ok(AttributeSet::Substituted(
                "Option value changed: the open cursor keeps its row limit"
            ))
        );
        assert_eq!(
            attributes.get(SQL_ATTR_MAX_ROWS),
            Ok(AttributeValue::Integer(5))
        );
        attributes.restore_requested();
        assert_eq!(
            attributes.get(SQL_ATTR_MAX_ROWS),
            Ok(AttributeValue::Integer(9))
        );
    }

    #[test]
    fn keyset_size_substitution_is_restored_on_cursor_close() {
        let attributes = StatementAttributes::new();
        assert_eq!(
            attributes.get(SQL_ATTR_KEYSET_SIZE),
            Ok(AttributeValue::Integer(0))
        );

        // Zero is applied with no substitution.
        assert_eq!(
            set(&attributes, SQL_ATTR_KEYSET_SIZE, 0, false),
            Ok(AttributeSet::Applied)
        );
        assert_eq!(
            attributes.get(SQL_ATTR_KEYSET_SIZE),
            Ok(AttributeValue::Integer(0))
        );

        // A positive request is substituted with 0 whether or not a cursor is
        // open; the request is recorded.
        assert_eq!(
            set(&attributes, SQL_ATTR_KEYSET_SIZE, 5, false),
            Ok(AttributeSet::Substituted(
                "Option value changed: the keyset size is substituted with 0"
            ))
        );
        assert_eq!(
            attributes.get(SQL_ATTR_KEYSET_SIZE),
            Ok(AttributeValue::Integer(0))
        );

        // A cursor close restores the request; the next cursor re-applies 0.
        attributes.restore_requested();
        assert_eq!(
            attributes.get(SQL_ATTR_KEYSET_SIZE),
            Ok(AttributeValue::Integer(5))
        );
        attributes.substitute_for_open_cursor();
        assert_eq!(
            attributes.get(SQL_ATTR_KEYSET_SIZE),
            Ok(AttributeValue::Integer(0))
        );

        // While that cursor is open a new positive request keeps the effective
        // 0 and records the new request for the next cursor.
        assert_eq!(
            set(&attributes, SQL_ATTR_KEYSET_SIZE, 7, true),
            Ok(AttributeSet::Substituted(
                "Option value changed: the keyset size is substituted with 0"
            ))
        );
        assert_eq!(
            attributes.get(SQL_ATTR_KEYSET_SIZE),
            Ok(AttributeValue::Integer(0))
        );
        attributes.restore_requested();
        assert_eq!(
            attributes.get(SQL_ATTR_KEYSET_SIZE),
            Ok(AttributeValue::Integer(7))
        );

        // A negative value is rejected and leaves the request unchanged.
        assert!(matches!(
            set(&attributes, SQL_ATTR_KEYSET_SIZE, -1, false),
            Err(AttributeError::InvalidValue(_))
        ));
        assert_eq!(
            attributes.get(SQL_ATTR_KEYSET_SIZE),
            Ok(AttributeValue::Integer(7))
        );
    }

    #[test]
    fn forwarded_attributes_are_not_host_owned() {
        let attributes = StatementAttributes::new();
        // The forwarded set is not answered locally; the FFI adapter routes it
        // to the sidecar.
        for attribute in [
            SQL_ATTR_NOSCAN,
            SQL_ATTR_ENABLE_AUTO_IPD,
            SQL_ATTR_METADATA_ID,
            SQL_ATTR_SIMULATE_CURSOR,
        ] {
            assert!(!StatementAttributes::owns(attribute), "{attribute}");
            assert_eq!(
                set(&attributes, attribute, 0, false),
                Err(AttributeError::Unknown(attribute))
            );
            assert_eq!(
                attributes.get(attribute),
                Err(AttributeError::Unknown(attribute))
            );
        }
        for attribute in [
            SQL_ATTR_MAX_ROWS,
            SQL_ATTR_MAX_LENGTH,
            SQL_ATTR_ASYNC_ENABLE,
            SQL_ATTR_KEYSET_SIZE,
            SQL_ATTR_QUERY_TIMEOUT,
            SQL_ATTR_RETRIEVE_DATA,
            SQL_ATTR_CURSOR_TYPE,
            SQL_ATTR_CONCURRENCY,
            SQL_ATTR_CURSOR_SCROLLABLE,
            SQL_ATTR_CURSOR_SENSITIVITY,
            SQL_ATTR_ROW_BIND_TYPE,
            SQL_ATTR_ROW_ARRAY_SIZE,
            SQL_ATTR_ROW_STATUS_PTR,
            SQL_ATTR_ROWS_FETCHED_PTR,
            SQL_ATTR_APP_ROW_DESC,
            SQL_ATTR_IMP_PARAM_DESC,
            SQL_ATTR_ROW_NUMBER,
            SQL_ATTR_PARAM_BIND_OFFSET_PTR,
            SQL_ATTR_PARAM_BIND_TYPE,
            SQL_ATTR_PARAM_OPERATION_PTR,
            SQL_ATTR_PARAM_STATUS_PTR,
            SQL_ATTR_PARAMS_PROCESSED_PTR,
            SQL_ATTR_PARAMSET_SIZE,
        ] {
            assert!(StatementAttributes::owns(attribute), "{attribute}");
        }
    }

    #[test]
    fn static_cursor_type_is_accepted_only_with_sidecar_support() {
        let attributes = StatementAttributes::new();
        assert_eq!(
            attributes.set(
                SQL_ATTR_CURSOR_TYPE,
                SQL_CURSOR_STATIC,
                caps(true, false, false),
                false
            ),
            Ok(AttributeSet::Applied)
        );
        assert_eq!(attributes.cursor_type(), CursorType::Static);
        assert_eq!(
            attributes.get(SQL_ATTR_CURSOR_TYPE),
            Ok(AttributeValue::Integer(SQL_CURSOR_STATIC))
        );

        // A sidecar that did not advertise the capability substitutes the
        // request with forward-only and reports the substitution.
        let unsupported = StatementAttributes::new();
        assert_eq!(
            unsupported.set(
                SQL_ATTR_CURSOR_TYPE,
                SQL_CURSOR_STATIC,
                caps(false, false, false),
                false
            ),
            Ok(AttributeSet::Substituted(
                "the requested scrollable cursor is not implemented; the cursor type is substituted"
            ))
        );
        assert_eq!(unsupported.cursor_type(), CursorType::ForwardOnly);
        assert_eq!(
            unsupported.get(SQL_ATTR_CURSOR_TYPE),
            Ok(AttributeValue::Integer(SQL_CURSOR_FORWARD_ONLY))
        );

        // A later forward-only set restores the effective type.
        assert_eq!(
            attributes.set(
                SQL_ATTR_CURSOR_TYPE,
                SQL_CURSOR_FORWARD_ONLY,
                caps(true, false, false),
                false
            ),
            Ok(AttributeSet::Applied)
        );
        assert_eq!(attributes.cursor_type(), CursorType::ForwardOnly);
    }

    #[test]
    fn scroll_attributes_are_gated_by_sidecar_capability() {
        let unsupported = StatementAttributes::new();
        assert_eq!(
            unsupported.set(
                SQL_ATTR_CURSOR_SCROLLABLE,
                SQL_SCROLLABLE,
                caps(false, false, false),
                false
            ),
            Err(AttributeError::Unsupported(
                "scrollable cursors are not supported by this sidecar"
            ))
        );
        assert_eq!(
            unsupported.set(
                SQL_ATTR_CURSOR_SENSITIVITY,
                SQL_SENSITIVITY_INSENSITIVE,
                caps(false, false, false),
                false
            ),
            Err(AttributeError::Unsupported(
                "cursor sensitivity is not supported"
            ))
        );
        assert_eq!(unsupported.cursor_type(), CursorType::ForwardOnly);
    }

    #[test]
    fn cursor_attributes_follow_the_consistency_table() {
        let attributes = StatementAttributes::new();
        assert_eq!(
            attributes.set(
                SQL_ATTR_CURSOR_SCROLLABLE,
                SQL_SCROLLABLE,
                caps(true, false, false),
                false
            ),
            Ok(AttributeSet::Applied)
        );
        assert_eq!(attributes.cursor_type(), CursorType::Static);
        assert_eq!(
            attributes.get(SQL_ATTR_CURSOR_SENSITIVITY),
            Ok(AttributeValue::Integer(SQL_SENSITIVITY_INSENSITIVE))
        );

        assert_eq!(
            attributes.set(
                SQL_ATTR_CURSOR_SENSITIVITY,
                SQL_SENSITIVITY_INSENSITIVE,
                caps(true, false, false),
                false
            ),
            Ok(AttributeSet::Applied)
        );
        assert_eq!(attributes.cursor_type(), CursorType::Static);

        let concurrency = StatementAttributes::new();
        assert_eq!(
            set(
                &concurrency,
                SQL_ATTR_CONCURRENCY,
                SQL_CONCUR_READ_ONLY,
                false
            ),
            Ok(AttributeSet::Applied)
        );
        assert_eq!(
            concurrency.get(SQL_ATTR_CURSOR_SENSITIVITY),
            Ok(AttributeValue::Integer(SQL_SENSITIVITY_INSENSITIVE))
        );

        assert_eq!(
            set(
                &attributes,
                SQL_ATTR_CURSOR_SCROLLABLE,
                SQL_NONSCROLLABLE,
                false
            ),
            Ok(AttributeSet::Applied)
        );
        assert_eq!(attributes.cursor_type(), CursorType::ForwardOnly);
    }

    #[test]
    fn unspecified_sensitivity_round_trips() {
        let attributes = StatementAttributes::new();
        assert_eq!(
            attributes.set(
                SQL_ATTR_CURSOR_SENSITIVITY,
                SQL_SENSITIVITY_INSENSITIVE,
                caps(true, false, false),
                false
            ),
            Ok(AttributeSet::Applied)
        );
        assert_eq!(
            attributes.get(SQL_ATTR_CURSOR_SENSITIVITY),
            Ok(AttributeValue::Integer(SQL_SENSITIVITY_INSENSITIVE))
        );
        assert_eq!(attributes.cursor_type(), CursorType::Static);

        assert_eq!(
            set(
                &attributes,
                SQL_ATTR_CURSOR_SENSITIVITY,
                SQL_SENSITIVITY_UNSPECIFIED,
                false
            ),
            Ok(AttributeSet::Applied)
        );
        assert_eq!(
            attributes.get(SQL_ATTR_CURSOR_SENSITIVITY),
            Ok(AttributeValue::Integer(SQL_SENSITIVITY_UNSPECIFIED))
        );
        // UNSPECIFIED does not imply a cursor-type change (ADR 0010
        // decision 2 has no implied row for it).
        assert_eq!(attributes.cursor_type(), CursorType::Static);
    }

    #[test]
    fn closing_a_cursor_restores_the_requested_cursor_type() {
        let attributes = StatementAttributes::new();
        assert_eq!(
            attributes.set(
                SQL_ATTR_CURSOR_TYPE,
                SQL_CURSOR_KEYSET_DRIVEN,
                caps(true, false, false),
                false
            ),
            Ok(AttributeSet::Substituted(
                "the requested scrollable cursor is not implemented; the cursor type is substituted"
            ))
        );
        assert_eq!(attributes.cursor_type(), CursorType::Static);
        attributes.restore_requested();
        assert_eq!(
            attributes.get(SQL_ATTR_CURSOR_TYPE),
            Ok(AttributeValue::Integer(SQL_CURSOR_KEYSET_DRIVEN))
        );
    }

    #[test]
    fn opening_a_replacement_cursor_reapplies_the_cursor_type_substitute() {
        let attributes = StatementAttributes::new();
        assert_eq!(
            attributes.set(
                SQL_ATTR_CURSOR_TYPE,
                SQL_CURSOR_KEYSET_DRIVEN,
                caps(true, false, false),
                false
            ),
            Ok(AttributeSet::Substituted(
                "the requested scrollable cursor is not implemented; the cursor type is substituted"
            ))
        );
        // The close restores the request; opening the replacement cursor
        // substitutes static again for its lifetime.
        attributes.restore_requested();
        assert_eq!(
            attributes.get(SQL_ATTR_CURSOR_TYPE),
            Ok(AttributeValue::Integer(SQL_CURSOR_KEYSET_DRIVEN))
        );
        attributes.substitute_cursor_type_for_open_cursor(true);
        assert_eq!(attributes.cursor_type(), CursorType::Static);
        assert_eq!(
            attributes.get(SQL_ATTR_CURSOR_TYPE),
            Ok(AttributeValue::Integer(SQL_CURSOR_STATIC))
        );
        // Without the capability the replacement opens forward-only.
        attributes.restore_requested();
        attributes.substitute_cursor_type_for_open_cursor(false);
        assert_eq!(attributes.cursor_type(), CursorType::ForwardOnly);
        assert_eq!(
            attributes.get(SQL_ATTR_CURSOR_TYPE),
            Ok(AttributeValue::Integer(SQL_CURSOR_FORWARD_ONLY))
        );
    }

    #[test]
    fn closing_a_cursor_restores_the_requested_concurrency() {
        let attributes = StatementAttributes::new();
        for requested in [SQL_CONCUR_VALUES, SQL_CONCUR_ROWVER, SQL_CONCUR_LOCK] {
            assert_eq!(
                set(&attributes, SQL_ATTR_CONCURRENCY, requested, false),
                Ok(AttributeSet::Substituted(
                    "updatable cursors are not implemented; the concurrency stays read-only"
                ))
            );
            assert_eq!(
                attributes.get(SQL_ATTR_CONCURRENCY),
                Ok(AttributeValue::Integer(SQL_CONCUR_READ_ONLY))
            );
            attributes.restore_requested();
            assert_eq!(
                attributes.get(SQL_ATTR_CONCURRENCY),
                Ok(AttributeValue::Integer(requested))
            );
            // Opening the next cursor re-applies the substitute.
            attributes.substitute_for_open_cursor();
            assert_eq!(
                attributes.get(SQL_ATTR_CONCURRENCY),
                Ok(AttributeValue::Integer(SQL_CONCUR_READ_ONLY))
            );
            attributes.restore_requested();
            assert_eq!(
                attributes.get(SQL_ATTR_CONCURRENCY),
                Ok(AttributeValue::Integer(requested))
            );
        }
        // A read-only set is recorded and restores as itself.
        assert_eq!(
            set(
                &attributes,
                SQL_ATTR_CONCURRENCY,
                SQL_CONCUR_READ_ONLY,
                false
            ),
            Ok(AttributeSet::Applied)
        );
        attributes.restore_requested();
        assert_eq!(
            attributes.get(SQL_ATTR_CONCURRENCY),
            Ok(AttributeValue::Integer(SQL_CONCUR_READ_ONLY))
        );
    }

    #[test]
    fn lock_concurrency_requires_a_static_cursor_and_set_pos() {
        let attributes = StatementAttributes::new();
        // Positioned updates without a static snapshot leave a forward-only
        // cursor read-only.
        assert_eq!(
            attributes.set(
                SQL_ATTR_CONCURRENCY,
                SQL_CONCUR_LOCK,
                caps(false, false, true),
                false,
            ),
            Ok(AttributeSet::Substituted(
                "updatable cursors are not implemented; the concurrency stays read-only"
            ))
        );
        assert_eq!(
            attributes.get(SQL_ATTR_CONCURRENCY),
            Ok(AttributeValue::Integer(SQL_CONCUR_READ_ONLY))
        );
        // The same request on a static cursor with positioned updates applies.
        attributes.restore_requested();
        assert_eq!(
            attributes.set(
                SQL_ATTR_CONCURRENCY,
                SQL_CONCUR_LOCK,
                caps(true, false, true),
                false,
            ),
            Ok(AttributeSet::Applied)
        );
        assert_eq!(
            attributes.get(SQL_ATTR_CONCURRENCY),
            Ok(AttributeValue::Integer(SQL_CONCUR_LOCK))
        );
        // An optimistic request substitutes LOCK with 01S02.
        assert_eq!(
            attributes.set(
                SQL_ATTR_CONCURRENCY,
                SQL_CONCUR_ROWVER,
                caps(true, false, true),
                false,
            ),
            Ok(AttributeSet::Substituted(
                "optimistic concurrency is not implemented; the concurrency is substituted with SQL_CONCUR_LOCK"
            ))
        );
        assert_eq!(
            attributes.get(SQL_ATTR_CONCURRENCY),
            Ok(AttributeValue::Integer(SQL_CONCUR_LOCK))
        );
        // A forward-only cursor opening with positioned-update support still
        // substitutes the requested lock.
        attributes.restore_requested();
        attributes.substitute_for_open_cursor_with_capability(false);
        assert_eq!(
            attributes.get(SQL_ATTR_CONCURRENCY),
            Ok(AttributeValue::Integer(SQL_CONCUR_READ_ONLY))
        );
    }

    #[test]
    fn statement_unhonored_values_are_substituted() {
        let attributes = StatementAttributes::new();
        for cursor_type in [
            SQL_CURSOR_KEYSET_DRIVEN,
            SQL_CURSOR_DYNAMIC,
            SQL_CURSOR_STATIC,
        ] {
            assert_eq!(
                set(&attributes, SQL_ATTR_CURSOR_TYPE, cursor_type, false),
                Ok(AttributeSet::Substituted(
                    "the requested scrollable cursor is not implemented; the cursor type is substituted"
                ))
            );
        }
        assert_eq!(
            attributes.get(SQL_ATTR_CURSOR_TYPE),
            Ok(AttributeValue::Integer(SQL_CURSOR_FORWARD_ONLY))
        );
        for concurrency in [SQL_CONCUR_LOCK, SQL_CONCUR_ROWVER, SQL_CONCUR_VALUES] {
            assert_eq!(
                set(&attributes, SQL_ATTR_CONCURRENCY, concurrency, false),
                Ok(AttributeSet::Substituted(
                    "updatable cursors are not implemented; the concurrency stays read-only"
                ))
            );
        }
        assert_eq!(
            attributes.get(SQL_ATTR_CONCURRENCY),
            Ok(AttributeValue::Integer(SQL_CONCUR_READ_ONLY))
        );
        assert_eq!(
            set(
                &attributes,
                SQL_ATTR_CURSOR_TYPE,
                SQL_CURSOR_FORWARD_ONLY,
                false
            ),
            Ok(AttributeSet::Applied)
        );
    }

    #[test]
    fn statement_unknown_and_read_only_attributes_are_distinct() {
        let attributes = StatementAttributes::new();
        assert_eq!(
            set(&attributes, SQL_ATTR_ROW_NUMBER, 1, false),
            Err(AttributeError::ReadOnly(
                "SQL_ATTR_ROW_NUMBER is a read-only attribute"
            ))
        );
        assert_eq!(
            set(&attributes, 9999, 1, false),
            Err(AttributeError::Unknown(9999))
        );
        assert_eq!(attributes.get(9999), Err(AttributeError::Unknown(9999)));
    }

    #[test]
    fn connection_deadline_mirror_records_successful_timeout_sets() {
        let attributes = ConnectionAttributes::new();
        assert_eq!(attributes.login_timeout(), None);
        assert_eq!(attributes.connection_timeout(), None);

        attributes.record_timeout(SQL_ATTR_LOGIN_TIMEOUT, 30);
        assert_eq!(attributes.login_timeout(), Some(Duration::from_secs(30)));
        attributes.record_timeout(SQL_ATTR_CONNECTION_TIMEOUT, 15);
        assert_eq!(
            attributes.connection_timeout(),
            Some(Duration::from_secs(15))
        );

        // 0 means no deadline.
        attributes.record_timeout(SQL_ATTR_CONNECTION_TIMEOUT, 0);
        assert_eq!(attributes.connection_timeout(), None);
    }

    #[test]
    fn connection_deadline_mirror_ignores_other_attributes() {
        let attributes = ConnectionAttributes::new();
        attributes.record_timeout(SQL_ATTR_LOGIN_TIMEOUT, 30);

        // A non-timeout set leaves the mirror unchanged.
        attributes.record_timeout(SQL_ATTR_ACCESS_MODE, 1);
        assert_eq!(attributes.login_timeout(), Some(Duration::from_secs(30)));
        assert_eq!(attributes.connection_timeout(), None);
    }

    #[test]
    fn row_bind_type_accepts_column_and_positive_sizes() {
        let ard = Descriptor::implicit(DescriptorKind::Ard, StmtId::from(1));
        // Column-wise (0) and positive row sizes are stored in the ARD header;
        // the statement getter writes only the value's low 32 bits.
        for value in [0, 8, (SQLUINTEGER::MAX as isize) + 1] {
            assert_eq!(set_row_bind_type(&ard, value), Ok(AttributeSet::Applied));
            assert_eq!(ard.bind_type(), value as SQLLEN);
        }
        assert_eq!(ard.bind_type() as SQLUINTEGER, 0);
        // A negative value is HY024 and leaves the stored header unchanged.
        assert!(matches!(
            set_row_bind_type(&ard, -1),
            Err(AttributeError::InvalidValue(_))
        ));
        assert_eq!(ard.bind_type(), (SQLUINTEGER::MAX as isize) + 1);
    }

    #[test]
    fn row_bind_offset_ptr_is_a_pointer_attribute() {
        let ard = Descriptor::implicit(DescriptorKind::Ard, StmtId::from(1));
        set_row_bind_offset_ptr(&ard, 0x2000);
        assert_eq!(ard.bind_offset_ptr(), 0x2000);
        set_row_bind_offset_ptr(&ard, 0);
        assert_eq!(ard.bind_offset_ptr(), 0);
        assert_eq!(
            value_width(SQL_ATTR_ROW_BIND_OFFSET_PTR),
            std::mem::size_of::<SQLPOINTER>()
        );
    }

    #[test]
    fn row_array_size_rejects_zero_and_negatives() {
        let ard = Descriptor::implicit(DescriptorKind::Ard, StmtId::from(1));
        for value in [1, 4, 1000] {
            assert_eq!(set_row_array_size(&ard, value), Ok(AttributeSet::Applied));
            assert_eq!(ard.array_size(), value as SQLLEN);
        }
        for invalid in [0, -1] {
            assert!(matches!(
                set_row_array_size(&ard, invalid),
                Err(AttributeError::InvalidValue(_))
            ));
            assert_eq!(ard.array_size(), 1000);
        }
    }

    #[test]
    fn row_array_size_rejects_values_above_the_host_cap() {
        assert_eq!(MAX_ROW_ARRAY_SIZE, 65_535);
        let ard = Descriptor::implicit(DescriptorKind::Ard, StmtId::from(1));
        assert_eq!(
            set_row_array_size(&ard, MAX_ROW_ARRAY_SIZE as isize),
            Ok(AttributeSet::Applied)
        );
        assert_eq!(ard.array_size(), MAX_ROW_ARRAY_SIZE as SQLLEN);
        assert!(matches!(
            set_row_array_size(&ard, MAX_ROW_ARRAY_SIZE as isize + 1),
            Err(AttributeError::InvalidValue(_))
        ));
        assert_eq!(ard.array_size(), MAX_ROW_ARRAY_SIZE as SQLLEN);
    }

    #[test]
    fn row_status_and_rows_fetched_ptr_are_pointer_attributes() {
        let ird = Descriptor::implicit(DescriptorKind::Ird, StmtId::from(1));
        assert_eq!(ird.array_status_ptr(), 0);
        assert_eq!(ird.rows_processed_ptr(), 0);
        set_row_status_ptr(&ird, 0x2000);
        assert_eq!(ird.array_status_ptr(), 0x2000);
        set_row_status_ptr(&ird, 0);
        assert_eq!(ird.array_status_ptr(), 0);
        set_rows_fetched_ptr(&ird, 0x3000);
        assert_eq!(ird.rows_processed_ptr(), 0x3000);
        set_rows_fetched_ptr(&ird, 0);
        assert_eq!(ird.rows_processed_ptr(), 0);
        assert_eq!(
            value_width(SQL_ATTR_ROW_STATUS_PTR),
            std::mem::size_of::<SQLPOINTER>()
        );
        assert_eq!(
            value_width(SQL_ATTR_ROWS_FETCHED_PTR),
            std::mem::size_of::<SQLPOINTER>()
        );
    }

    #[test]
    fn value_widths_match_the_reference() {
        assert_eq!(
            value_width(SQL_ATTR_MAX_ROWS),
            std::mem::size_of::<SQLULEN>()
        );
        assert_eq!(
            value_width(SQL_ATTR_ROW_ARRAY_SIZE),
            std::mem::size_of::<SQLULEN>()
        );
        assert_eq!(
            value_width(SQL_ATTR_KEYSET_SIZE),
            std::mem::size_of::<SQLULEN>()
        );
        assert_eq!(
            value_width(SQL_ATTR_QUERY_TIMEOUT),
            std::mem::size_of::<SQLULEN>()
        );
        assert_eq!(
            value_width(SQL_ATTR_NOSCAN),
            std::mem::size_of::<SQLUINTEGER>()
        );
        assert_eq!(
            value_width(SQL_ATTR_ROW_BIND_TYPE),
            std::mem::size_of::<SQLUINTEGER>()
        );
        assert_eq!(
            value_width(SQL_ATTR_ROW_BIND_OFFSET_PTR),
            std::mem::size_of::<SQLPOINTER>()
        );
        assert_eq!(
            value_width(SQL_ATTR_ROW_STATUS_PTR),
            std::mem::size_of::<SQLPOINTER>()
        );
        assert_eq!(
            value_width(SQL_ATTR_ROWS_FETCHED_PTR),
            std::mem::size_of::<SQLPOINTER>()
        );
        assert_eq!(
            value_width(SQL_ATTR_QUIET_MODE),
            std::mem::size_of::<SQLPOINTER>()
        );
        assert_eq!(
            value_width(SQL_ATTR_USE_BOOKMARKS),
            std::mem::size_of::<SQLULEN>()
        );
        assert_eq!(
            value_width(SQL_ATTR_FETCH_BOOKMARK_PTR),
            std::mem::size_of::<SQLPOINTER>()
        );
    }

    #[test]
    fn bookmark_mode_and_pointer_are_stored_with_their_capability() {
        let attributes = StatementAttributes::new();
        assert_eq!(attributes.bookmark_mode(), BookmarkMode::Off);
        assert_eq!(attributes.fetch_bookmark_ptr(), 0);

        // A non-OFF mode needs the advertised capability.
        assert_eq!(
            attributes.set(
                SQL_ATTR_USE_BOOKMARKS,
                SQL_UB_VARIABLE,
                caps(true, false, false),
                false
            ),
            Err(AttributeError::Unsupported(
                "bookmarks are not supported by this sidecar"
            ))
        );
        assert_eq!(attributes.bookmark_mode(), BookmarkMode::Off);

        assert_eq!(
            attributes.set(
                SQL_ATTR_USE_BOOKMARKS,
                SQL_UB_VARIABLE,
                caps(true, true, false),
                false
            ),
            Ok(AttributeSet::Applied)
        );
        assert_eq!(attributes.bookmark_mode(), BookmarkMode::Variable);
        assert_eq!(
            attributes.get(SQL_ATTR_USE_BOOKMARKS),
            Ok(AttributeValue::Integer(SQL_UB_VARIABLE))
        );

        assert_eq!(
            attributes.set(
                SQL_ATTR_USE_BOOKMARKS,
                SQL_UB_ON,
                caps(false, true, false),
                false
            ),
            Ok(AttributeSet::Applied)
        );
        assert_eq!(attributes.bookmark_mode(), BookmarkMode::Fixed);

        // An out-of-set value is invalid whatever the capability.
        assert!(matches!(
            attributes.set(SQL_ATTR_USE_BOOKMARKS, 99, caps(true, true, false), false),
            Err(AttributeError::InvalidValue(_))
        ));
        assert_eq!(attributes.bookmark_mode(), BookmarkMode::Fixed);

        let pointer = 0x1234usize;
        assert_eq!(
            attributes.set(
                SQL_ATTR_FETCH_BOOKMARK_PTR,
                pointer as isize,
                caps(false, false, false),
                false
            ),
            Ok(AttributeSet::Applied)
        );
        assert_eq!(attributes.fetch_bookmark_ptr(), pointer);
        assert_eq!(
            attributes.get(SQL_ATTR_FETCH_BOOKMARK_PTR),
            Ok(AttributeValue::Integer(pointer as isize))
        );
    }

    #[test]
    fn connection_autocommit_mirror_is_tri_state_and_resets_on() {
        let attributes = ConnectionAttributes::new();
        assert_eq!(attributes.autocommit(), AutocommitMirror::On);

        attributes.record_autocommit(SQL_AUTOCOMMIT_OFF);
        assert_eq!(attributes.autocommit(), AutocommitMirror::Off);

        attributes.record_autocommit(SQL_AUTOCOMMIT_ON);
        assert_eq!(attributes.autocommit(), AutocommitMirror::On);

        attributes.record_autocommit(SQL_AUTOCOMMIT_OFF);
        attributes.record_autocommit_unknown();
        assert_eq!(attributes.autocommit(), AutocommitMirror::Unknown);

        attributes.reset_autocommit();
        assert_eq!(attributes.autocommit(), AutocommitMirror::On);
    }
}
