//! Host-local statement and connection attributes.
//!
//! `SQLSetStmtAttr`/`SQLGetStmtAttr` and `SQLSetConnectAttr`/
//! `SQLGetConnectAttr` are host-local: the values are recorded on the object
//! and no sidecar frame is sent ([ADR 0003](../../../docs/adr/0003-odbc-object-model.md)).
//!
//! The tables below are the whole policy:
//!
//! - an attribute whose behavior the host honors is stored and read back;
//!   `SQL_ATTR_MAX_ROWS` caps the cursor, and the row bind type, bind offset
//!   pointer, row array size, row status pointer, and rows-fetched pointer are
//!   stored in the statement's implicit descriptors;
//! - an attribute with a fixed value the host already provides reads back that
//!   value and rejects any other with `HYC00`;
//! - an attribute that is defined but whose behavior is not implemented is
//!   `HYC00`;
//! - a read-only attribute rejects a set and reads back its live value;
//! - anything else is not an attribute this driver defines (`HY092`).
//!
//! `SQL_ATTR_MAX_ROWS` and `SQL_ATTR_ROW_ARRAY_SIZE` are the stored attributes
//! with behavior: the cursor returns at most the row limit per result set and
//! each fetch consumes up to the array size rows.

use std::sync::Mutex;
use std::sync::atomic::{AtomicIsize, AtomicUsize, Ordering};
use std::time::Duration;

use crate::odbc::descriptor::Descriptor;
use crate::odbc::result_set::CursorType;
use crate::odbc::*;

// The disconnect-behavior values are `SQLUSMALLINT` constants; patterns need
// their `isize` forms.
const DISCONNECT_NOPROMPT: isize = SQL_DRIVER_NOPROMPT as isize;
const DISCONNECT_COMPLETE: isize = SQL_DRIVER_COMPLETE as isize;
const DISCONNECT_PROMPT: isize = SQL_DRIVER_PROMPT as isize;
const DISCONNECT_COMPLETE_REQUIRED: isize = SQL_DRIVER_COMPLETE_REQUIRED as isize;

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
        | SQL_ATTR_ROW_NUMBER
        | SQL_ATTR_APP_ROW_DESC
        | SQL_ATTR_APP_PARAM_DESC
        | SQL_ATTR_IMP_ROW_DESC
        | SQL_ATTR_IMP_PARAM_DESC => std::mem::size_of::<SQLULEN>(),
        SQL_ATTR_QUIET_MODE
        | SQL_ATTR_ROW_BIND_OFFSET_PTR
        | SQL_ATTR_ROW_STATUS_PTR
        | SQL_ATTR_ROWS_FETCHED_PTR => std::mem::size_of::<SQLPOINTER>(),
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

/// Validate and store `SQL_ATTR_ROW_ARRAY_SIZE` in the statement's ARD header
/// `SQL_DESC_ARRAY_SIZE`.
///
/// Every native value at or above 1 is honored; 0 (including a null
/// `ValuePtr`) and a negative value are `HY024` and leave the stored header
/// unchanged.
pub(crate) fn set_row_array_size(
    ard: &Descriptor,
    value: isize,
) -> Result<AttributeSet, AttributeError> {
    if value < 1 {
        return Err(AttributeError::InvalidValue(
            "SQL_ATTR_ROW_ARRAY_SIZE must be at least 1".to_owned(),
        ));
    }
    ard.set_array_size(value as SQLLEN);
    Ok(AttributeSet::Applied)
}

/// Store `SQL_ATTR_ROW_STATUS_PTR` in the statement's IRD header
/// `SQL_DESC_ARRAY_STATUS_PTR`; any address, including null, is accepted.
pub(crate) fn set_row_status_ptr(ird: &Descriptor, pointer: usize) {
    ird.set_array_status_ptr(pointer);
}

/// Store `SQL_ATTR_ROWS_FETCHED_PTR` in the statement's IRD header
/// `SQL_DESC_ROWS_PROCESSED_PTR`; any address, including null, is accepted.
pub(crate) fn set_rows_fetched_ptr(ird: &Descriptor, pointer: usize) {
    ird.set_rows_processed_ptr(pointer);
}

/// The statement attributes the host can honor or report.
pub struct StatementAttributes {
    max_rows: AtomicUsize,
    noscan: AtomicIsize,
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
    /// `SQL_ATTR_QUERY_TIMEOUT` in seconds; 0 means no deadline.
    query_timeout: AtomicIsize,
}

impl StatementAttributes {
    pub fn new() -> Self {
        Self {
            max_rows: AtomicUsize::new(0),
            noscan: AtomicIsize::new(SQL_NOSCAN_OFF),
            retrieve_data: AtomicIsize::new(SQL_RD_ON),
            cursor_type: AtomicIsize::new(SQL_CURSOR_FORWARD_ONLY),
            requested_cursor_type: AtomicIsize::new(SQL_CURSOR_FORWARD_ONLY),
            scrollable: AtomicIsize::new(SQL_NONSCROLLABLE),
            sensitivity: AtomicIsize::new(SQL_SENSITIVITY_UNSPECIFIED),
            query_timeout: AtomicIsize::new(0),
        }
    }

    /// The `SQL_ATTR_MAX_ROWS` limit; 0 means unlimited.
    pub fn max_rows(&self) -> usize {
        self.max_rows.load(Ordering::Acquire)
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

    /// Restore the application's requested cursor value in place of a `01S02`
    /// substitute when the cursor closes (ADR 0010 decision 2).
    pub fn restore_requested(&self) {
        let requested = self.requested_cursor_type.load(Ordering::Acquire);
        self.cursor_type.store(requested, Ordering::Release);
        match requested {
            SQL_CURSOR_STATIC => {
                self.scrollable.store(SQL_SCROLLABLE, Ordering::Release);
                self.sensitivity
                    .store(SQL_SENSITIVITY_INSENSITIVE, Ordering::Release);
            }
            _ => {
                self.scrollable.store(SQL_NONSCROLLABLE, Ordering::Release);
            }
        }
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

    /// Record one attribute. `value` is the application's `ValuePtr` cast to an
    /// integer. A static cursor request is substituted with forward-only
    /// because this entry point does not know the sidecar capability.
    pub fn set(&self, attribute: SQLINTEGER, value: isize) -> Result<AttributeSet, AttributeError> {
        self.set_with_capability(attribute, value, false)
    }

    /// Record one attribute, with the connected sidecar's static-cursor
    /// capability. `SQL_ATTR_CURSOR_TYPE = SQL_CURSOR_STATIC` is stored when
    /// `static_supported`; otherwise it is substituted with forward-only and
    /// `01S02` (ADR 0010 decision 2).
    pub fn set_with_capability(
        &self,
        attribute: SQLINTEGER,
        value: isize,
        static_supported: bool,
    ) -> Result<AttributeSet, AttributeError> {
        match attribute {
            SQL_ATTR_MAX_ROWS => {
                if value < 0 {
                    return Err(AttributeError::InvalidValue(
                        "SQL_ATTR_MAX_ROWS must not be negative".to_owned(),
                    ));
                }
                self.max_rows.store(value as usize, Ordering::Release);
                Ok(AttributeSet::Applied)
            }
            SQL_ATTR_NOSCAN => match value {
                SQL_NOSCAN_OFF | SQL_NOSCAN_ON => {
                    self.noscan.store(value, Ordering::Release);
                    Ok(AttributeSet::Applied)
                }
                _ => Err(AttributeError::InvalidValue(format!(
                    "SQL_ATTR_NOSCAN does not accept {value}"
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
            SQL_ATTR_USE_BOOKMARKS => match value {
                SQL_UB_OFF => Ok(AttributeSet::Applied),
                SQL_UB_ON => Err(AttributeError::Unsupported("bookmarks are not implemented")),
                _ => Err(AttributeError::InvalidValue(format!(
                    "SQL_ATTR_USE_BOOKMARKS does not accept {value}"
                ))),
            },
            SQL_ATTR_ASYNC_ENABLE => match value {
                SQL_ASYNC_ENABLE_OFF => Ok(AttributeSet::Applied),
                SQL_ASYNC_ENABLE_ON => Err(AttributeError::Unsupported(
                    "asynchronous execution is not implemented",
                )),
                _ => Err(AttributeError::InvalidValue(format!(
                    "SQL_ATTR_ASYNC_ENABLE does not accept {value}"
                ))),
            },
            SQL_ATTR_CURSOR_TYPE => match value {
                SQL_CURSOR_FORWARD_ONLY => {
                    self.requested_cursor_type
                        .store(SQL_CURSOR_FORWARD_ONLY, Ordering::Release);
                    self.set_effective_cursor_type(SQL_CURSOR_FORWARD_ONLY);
                    Ok(AttributeSet::Applied)
                }
                SQL_CURSOR_STATIC if static_supported => {
                    self.requested_cursor_type
                        .store(SQL_CURSOR_STATIC, Ordering::Release);
                    self.set_effective_cursor_type(SQL_CURSOR_STATIC);
                    self.sensitivity
                        .store(SQL_SENSITIVITY_INSENSITIVE, Ordering::Release);
                    Ok(AttributeSet::Applied)
                }
                SQL_CURSOR_KEYSET_DRIVEN | SQL_CURSOR_DYNAMIC | SQL_CURSOR_STATIC => {
                    self.requested_cursor_type.store(value, Ordering::Release);
                    // Keyset-driven and dynamic substitute static when the
                    // sidecar supports it; everything falls back to forward-only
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
                    Ok(AttributeSet::Substituted(
                        "the requested scrollable cursor is not implemented; the cursor type is substituted",
                    ))
                }
                _ => Err(AttributeError::InvalidValue(format!(
                    "SQL_ATTR_CURSOR_TYPE does not accept {value}"
                ))),
            },
            SQL_ATTR_CONCURRENCY => match value {
                SQL_CONCUR_READ_ONLY => {
                    // Read-only concurrency implies an insensitive cursor
                    // (ADR 0010 decision 2 consistency table).
                    self.sensitivity
                        .store(SQL_SENSITIVITY_INSENSITIVE, Ordering::Release);
                    Ok(AttributeSet::Applied)
                }
                SQL_CONCUR_LOCK | SQL_CONCUR_ROWVER | SQL_CONCUR_VALUES => {
                    self.sensitivity
                        .store(SQL_SENSITIVITY_INSENSITIVE, Ordering::Release);
                    Ok(AttributeSet::Substituted(
                        "updatable cursors are not implemented; the concurrency stays read-only",
                    ))
                }
                _ => Err(AttributeError::InvalidValue(format!(
                    "SQL_ATTR_CONCURRENCY does not accept {value}"
                ))),
            },
            SQL_ATTR_CURSOR_SCROLLABLE => match value {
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
            },
            SQL_ATTR_CURSOR_SENSITIVITY => match value {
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
            },
            SQL_ATTR_KEYSET_SIZE => match value {
                0 => Ok(AttributeSet::Applied),
                value if value > 0 => Ok(AttributeSet::Substituted(
                    "no keyset cursor exists; the keyset size is substituted with 0",
                )),
                _ => Err(AttributeError::InvalidValue(format!(
                    "SQL_ATTR_KEYSET_SIZE does not accept {value}"
                ))),
            },
            SQL_ATTR_ENABLE_AUTO_IPD => match value {
                0 => Ok(AttributeSet::Applied),
                1 => Err(AttributeError::Unsupported(
                    "automatic IPD population is not implemented",
                )),
                _ => Err(AttributeError::InvalidValue(format!(
                    "SQL_ATTR_ENABLE_AUTO_IPD does not accept {value}"
                ))),
            },
            SQL_ATTR_ROW_NUMBER => Err(AttributeError::ReadOnly(
                "SQL_ATTR_ROW_NUMBER is a read-only attribute",
            )),
            SQL_ATTR_METADATA_ID => Err(AttributeError::Unsupported(
                "metadata identifiers are not implemented",
            )),
            SQL_ATTR_MAX_LENGTH => Err(AttributeError::Unsupported(
                "SQL_ATTR_MAX_LENGTH is not implemented",
            )),
            SQL_ATTR_SIMULATE_CURSOR => Err(AttributeError::Unsupported(
                "SQL_ATTR_SIMULATE_CURSOR is not implemented",
            )),
            SQL_ATTR_FETCH_BOOKMARK_PTR
            | SQL_ATTR_PARAM_BIND_OFFSET_PTR
            | SQL_ATTR_PARAM_BIND_TYPE
            | SQL_ATTR_PARAM_OPERATION_PTR
            | SQL_ATTR_PARAM_STATUS_PTR
            | SQL_ATTR_PARAMS_PROCESSED_PTR
            | SQL_ATTR_PARAMSET_SIZE
            | SQL_ATTR_ROW_OPERATION_PTR => Err(AttributeError::Unsupported(
                "parameter arrays and bookmarks are not implemented",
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

    /// Read one attribute. `SQL_ATTR_ROW_NUMBER` is answered by the statement,
    /// not here, because it depends on the cursor.
    pub fn get(&self, attribute: SQLINTEGER) -> Result<AttributeValue, AttributeError> {
        let integer = |value: isize| Ok(AttributeValue::Integer(value));
        match attribute {
            SQL_ATTR_MAX_ROWS => integer(self.max_rows.load(Ordering::Acquire) as isize),
            SQL_ATTR_NOSCAN => integer(self.noscan.load(Ordering::Acquire)),
            SQL_ATTR_RETRIEVE_DATA => integer(self.retrieve_data.load(Ordering::Acquire)),
            SQL_ATTR_QUERY_TIMEOUT => integer(self.query_timeout.load(Ordering::Acquire)),
            SQL_ATTR_USE_BOOKMARKS => integer(SQL_UB_OFF),
            SQL_ATTR_ASYNC_ENABLE => integer(SQL_ASYNC_ENABLE_OFF),
            SQL_ATTR_CURSOR_TYPE => integer(self.cursor_type.load(Ordering::Acquire)),
            SQL_ATTR_CONCURRENCY => integer(SQL_CONCUR_READ_ONLY),
            SQL_ATTR_CURSOR_SCROLLABLE => integer(self.scrollable.load(Ordering::Acquire)),
            SQL_ATTR_CURSOR_SENSITIVITY => integer(self.sensitivity.load(Ordering::Acquire)),
            SQL_ATTR_KEYSET_SIZE => integer(0),
            SQL_ATTR_ENABLE_AUTO_IPD => integer(0),
            SQL_ATTR_METADATA_ID => Err(AttributeError::Unsupported(
                "metadata identifiers are not implemented",
            )),
            SQL_ATTR_MAX_LENGTH => Err(AttributeError::Unsupported(
                "SQL_ATTR_MAX_LENGTH is not implemented",
            )),
            SQL_ATTR_SIMULATE_CURSOR => Err(AttributeError::Unsupported(
                "SQL_ATTR_SIMULATE_CURSOR is not implemented",
            )),
            SQL_ATTR_FETCH_BOOKMARK_PTR
            | SQL_ATTR_PARAM_BIND_OFFSET_PTR
            | SQL_ATTR_PARAM_BIND_TYPE
            | SQL_ATTR_PARAM_OPERATION_PTR
            | SQL_ATTR_PARAM_STATUS_PTR
            | SQL_ATTR_PARAMS_PROCESSED_PTR
            | SQL_ATTR_PARAMSET_SIZE
            | SQL_ATTR_ROW_OPERATION_PTR => Err(AttributeError::Unsupported(
                "parameter arrays and bookmarks are not implemented",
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

/// The connection attributes the host can honor or report.
pub struct ConnectionAttributes {
    access_mode: AtomicIsize,
    login_timeout: AtomicIsize,
    packet_size: AtomicIsize,
    connection_timeout: AtomicIsize,
    quiet_mode: AtomicUsize,
    current_catalog: Mutex<Option<String>>,
}

impl ConnectionAttributes {
    pub fn new() -> Self {
        Self {
            access_mode: AtomicIsize::new(SQL_MODE_READ_WRITE),
            login_timeout: AtomicIsize::new(0),
            packet_size: AtomicIsize::new(0),
            connection_timeout: AtomicIsize::new(0),
            quiet_mode: AtomicUsize::new(0),
            current_catalog: Mutex::new(None),
        }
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

    /// Record one integer-valued attribute.
    pub fn set_integer(&self, attribute: SQLINTEGER, value: isize) -> Result<(), AttributeError> {
        match attribute {
            SQL_ATTR_ACCESS_MODE => match value {
                SQL_MODE_READ_WRITE | SQL_MODE_READ_ONLY => {
                    self.access_mode.store(value, Ordering::Release);
                    Ok(())
                }
                _ => Err(AttributeError::InvalidValue(format!(
                    "SQL_ATTR_ACCESS_MODE does not accept {value}"
                ))),
            },
            // Login and connection timeouts bound their requests; packet size
            // and quiet mode are recorded for the application to read back.
            SQL_ATTR_LOGIN_TIMEOUT => {
                if value < 0 {
                    return Err(AttributeError::InvalidValue(
                        "SQL_ATTR_LOGIN_TIMEOUT must not be negative".to_owned(),
                    ));
                }
                self.login_timeout.store(value, Ordering::Release);
                Ok(())
            }
            SQL_ATTR_PACKET_SIZE => {
                if value < 0 {
                    return Err(AttributeError::InvalidValue(
                        "SQL_ATTR_PACKET_SIZE must not be negative".to_owned(),
                    ));
                }
                self.packet_size.store(value, Ordering::Release);
                Ok(())
            }
            SQL_ATTR_CONNECTION_TIMEOUT => {
                if value < 0 {
                    return Err(AttributeError::InvalidValue(
                        "SQL_ATTR_CONNECTION_TIMEOUT must not be negative".to_owned(),
                    ));
                }
                self.connection_timeout.store(value, Ordering::Release);
                Ok(())
            }
            SQL_ATTR_QUIET_MODE => {
                self.quiet_mode.store(value as usize, Ordering::Release);
                Ok(())
            }
            SQL_ATTR_CURRENT_CATALOG => Err(AttributeError::Unsupported(
                "setting the current catalog is not implemented",
            )),
            SQL_ATTR_METADATA_ID => Err(AttributeError::Unsupported(
                "metadata identifiers are not implemented",
            )),
            SQL_ATTR_AUTOCOMMIT => match value {
                SQL_AUTOCOMMIT_ON => Ok(()),
                SQL_AUTOCOMMIT_OFF => Err(AttributeError::Unsupported(
                    "transaction support is not implemented",
                )),
                _ => Err(AttributeError::InvalidValue(format!(
                    "SQL_ATTR_AUTOCOMMIT does not accept {value}"
                ))),
            },
            SQL_ATTR_TXN_ISOLATION => match value {
                SQL_TXN_READ_COMMITTED => Ok(()),
                SQL_TXN_READ_UNCOMMITTED | SQL_TXN_REPEATABLE_READ | SQL_TXN_SERIALIZABLE => Err(
                    AttributeError::Unsupported("transaction isolation levels are not implemented"),
                ),
                _ => Err(AttributeError::InvalidValue(format!(
                    "SQL_ATTR_TXN_ISOLATION does not accept {value}"
                ))),
            },
            SQL_ATTR_ASYNC_ENABLE => match value {
                SQL_ASYNC_ENABLE_OFF => Ok(()),
                SQL_ASYNC_ENABLE_ON => Err(AttributeError::Unsupported(
                    "asynchronous execution is not implemented",
                )),
                _ => Err(AttributeError::InvalidValue(format!(
                    "SQL_ATTR_ASYNC_ENABLE does not accept {value}"
                ))),
            },
            SQL_ATTR_DISCONNECT_BEHAVIOR => match value {
                DISCONNECT_NOPROMPT => Ok(()),
                DISCONNECT_COMPLETE | DISCONNECT_PROMPT | DISCONNECT_COMPLETE_REQUIRED => Err(
                    AttributeError::Unsupported("disconnect prompting is not implemented"),
                ),
                _ => Err(AttributeError::InvalidValue(format!(
                    "SQL_ATTR_DISCONNECT_BEHAVIOR does not accept {value}"
                ))),
            },
            SQL_ATTR_TRACE
            | SQL_ATTR_TRACEFILE
            | SQL_ATTR_TRANSLATE_LIB
            | SQL_ATTR_TRANSLATE_OPTION
            | SQL_ATTR_ODBC_CURSORS
            | SQL_ATTR_ENLIST_IN_DTC
            | SQL_ATTR_ENLIST_IN_XA => Err(AttributeError::Unsupported(
                "this attribute is managed by the Driver Manager or the environment",
            )),
            SQL_ATTR_AUTO_IPD | SQL_ATTR_CONNECTION_DEAD => {
                Err(AttributeError::ReadOnly("the attribute is read-only"))
            }
            _ => Err(AttributeError::Unknown(attribute)),
        }
    }

    /// Record the current catalog. The fixture backend exposes no catalog
    /// hierarchy, so this is an informational string.
    pub fn set_catalog(&self, catalog: String) -> Result<(), AttributeError> {
        *lock(&self.current_catalog) = Some(catalog);
        Ok(())
    }

    /// The recorded current catalog, or `None` when it was never set. The
    /// reference returns `SQL_NO_DATA` from `SQLGetConnectAttr` in that case.
    pub fn catalog(&self) -> Option<String> {
        lock(&self.current_catalog).clone()
    }

    /// Read one attribute. `SQL_ATTR_CONNECTION_DEAD` is answered by the
    /// connection, not here, because it depends on the connection state.
    pub fn get(&self, attribute: SQLINTEGER) -> Result<AttributeValue, AttributeError> {
        let integer = |value: isize| Ok(AttributeValue::Integer(value));
        match attribute {
            SQL_ATTR_ACCESS_MODE => integer(self.access_mode.load(Ordering::Acquire)),
            SQL_ATTR_LOGIN_TIMEOUT => integer(self.login_timeout.load(Ordering::Acquire)),
            SQL_ATTR_PACKET_SIZE => integer(self.packet_size.load(Ordering::Acquire)),
            SQL_ATTR_CONNECTION_TIMEOUT => integer(self.connection_timeout.load(Ordering::Acquire)),
            SQL_ATTR_QUIET_MODE => integer(self.quiet_mode.load(Ordering::Acquire) as isize),
            SQL_ATTR_CURRENT_CATALOG => {
                Ok(AttributeValue::Text(self.catalog().unwrap_or_default()))
            }
            SQL_ATTR_AUTOCOMMIT => integer(SQL_AUTOCOMMIT_ON),
            SQL_ATTR_TXN_ISOLATION => integer(SQL_TXN_READ_COMMITTED),
            SQL_ATTR_ASYNC_ENABLE => integer(SQL_ASYNC_ENABLE_OFF),
            SQL_ATTR_DISCONNECT_BEHAVIOR => integer(SQL_DRIVER_NOPROMPT as isize),
            SQL_ATTR_AUTO_IPD => integer(0),
            SQL_ATTR_METADATA_ID => Err(AttributeError::Unsupported(
                "metadata identifiers are not implemented",
            )),
            SQL_ATTR_TRACE
            | SQL_ATTR_TRACEFILE
            | SQL_ATTR_TRANSLATE_LIB
            | SQL_ATTR_TRANSLATE_OPTION
            | SQL_ATTR_ODBC_CURSORS
            | SQL_ATTR_ENLIST_IN_DTC
            | SQL_ATTR_ENLIST_IN_XA => Err(AttributeError::Unsupported(
                "this attribute is managed by the Driver Manager or the environment",
            )),
            _ => Err(AttributeError::Unknown(attribute)),
        }
    }
}

impl Default for ConnectionAttributes {
    fn default() -> Self {
        Self::new()
    }
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::odbc::descriptor::DescriptorKind;

    #[test]
    fn statement_defaults_are_reported() {
        let attributes = StatementAttributes::new();
        assert_eq!(attributes.max_rows(), 0);
        assert_eq!(
            attributes.get(SQL_ATTR_MAX_ROWS),
            Ok(AttributeValue::Integer(0))
        );
        assert_eq!(
            attributes.get(SQL_ATTR_NOSCAN),
            Ok(AttributeValue::Integer(SQL_NOSCAN_OFF))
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
    }

    #[test]
    fn statement_query_timeout_round_trips() {
        let attributes = StatementAttributes::new();
        assert_eq!(attributes.query_timeout(), None);

        assert_eq!(
            attributes.set(SQL_ATTR_QUERY_TIMEOUT, 5),
            Ok(AttributeSet::Applied)
        );
        assert_eq!(
            attributes.get(SQL_ATTR_QUERY_TIMEOUT),
            Ok(AttributeValue::Integer(5))
        );
        assert_eq!(attributes.query_timeout(), Some(Duration::from_secs(5)));

        // 0 is accepted and means no deadline.
        assert_eq!(
            attributes.set(SQL_ATTR_QUERY_TIMEOUT, 0),
            Ok(AttributeSet::Applied)
        );
        assert_eq!(
            attributes.get(SQL_ATTR_QUERY_TIMEOUT),
            Ok(AttributeValue::Integer(0))
        );
        assert_eq!(attributes.query_timeout(), None);

        // A negative value is rejected and leaves the stored value unchanged.
        assert_eq!(
            attributes.set(SQL_ATTR_QUERY_TIMEOUT, 7),
            Ok(AttributeSet::Applied)
        );
        assert!(matches!(
            attributes.set(SQL_ATTR_QUERY_TIMEOUT, -1),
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
            attributes.set(SQL_ATTR_MAX_ROWS, 5),
            Ok(AttributeSet::Applied)
        );
        assert_eq!(attributes.max_rows(), 5);
        assert_eq!(
            attributes.get(SQL_ATTR_MAX_ROWS),
            Ok(AttributeValue::Integer(5))
        );
        assert!(matches!(
            attributes.set(SQL_ATTR_MAX_ROWS, -1),
            Err(AttributeError::InvalidValue(_))
        ));
        assert_eq!(attributes.max_rows(), 5);
    }

    #[test]
    fn statement_unimplemented_attributes_are_rejected() {
        let attributes = StatementAttributes::new();
        assert_eq!(
            attributes.set(SQL_ATTR_USE_BOOKMARKS, SQL_UB_ON),
            Err(AttributeError::Unsupported("bookmarks are not implemented"))
        );
        assert!(matches!(
            attributes.set(SQL_ATTR_USE_BOOKMARKS, 99),
            Err(AttributeError::InvalidValue(_))
        ));
        assert_eq!(
            attributes.set(SQL_ATTR_METADATA_ID, 1),
            Err(AttributeError::Unsupported(
                "metadata identifiers are not implemented"
            ))
        );
        assert_eq!(
            attributes.get(SQL_ATTR_METADATA_ID),
            Err(AttributeError::Unsupported(
                "metadata identifiers are not implemented"
            ))
        );
    }

    #[test]
    fn static_cursor_type_is_accepted_only_with_sidecar_support() {
        let attributes = StatementAttributes::new();
        assert_eq!(
            attributes.set_with_capability(SQL_ATTR_CURSOR_TYPE, SQL_CURSOR_STATIC, true),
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
            unsupported.set_with_capability(SQL_ATTR_CURSOR_TYPE, SQL_CURSOR_STATIC, false),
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
            attributes.set_with_capability(SQL_ATTR_CURSOR_TYPE, SQL_CURSOR_FORWARD_ONLY, true),
            Ok(AttributeSet::Applied)
        );
        assert_eq!(attributes.cursor_type(), CursorType::ForwardOnly);
    }

    #[test]
    fn scroll_attributes_are_gated_by_sidecar_capability() {
        let unsupported = StatementAttributes::new();
        assert_eq!(
            unsupported.set_with_capability(SQL_ATTR_CURSOR_SCROLLABLE, SQL_SCROLLABLE, false),
            Err(AttributeError::Unsupported(
                "scrollable cursors are not supported by this sidecar"
            ))
        );
        assert_eq!(
            unsupported.set_with_capability(
                SQL_ATTR_CURSOR_SENSITIVITY,
                SQL_SENSITIVITY_INSENSITIVE,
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
            attributes.set_with_capability(SQL_ATTR_CURSOR_SCROLLABLE, SQL_SCROLLABLE, true),
            Ok(AttributeSet::Applied)
        );
        assert_eq!(attributes.cursor_type(), CursorType::Static);
        assert_eq!(
            attributes.get(SQL_ATTR_CURSOR_SENSITIVITY),
            Ok(AttributeValue::Integer(SQL_SENSITIVITY_INSENSITIVE))
        );

        assert_eq!(
            attributes.set_with_capability(
                SQL_ATTR_CURSOR_SENSITIVITY,
                SQL_SENSITIVITY_INSENSITIVE,
                true
            ),
            Ok(AttributeSet::Applied)
        );
        assert_eq!(attributes.cursor_type(), CursorType::Static);

        let concurrency = StatementAttributes::new();
        assert_eq!(
            concurrency.set(SQL_ATTR_CONCURRENCY, SQL_CONCUR_READ_ONLY),
            Ok(AttributeSet::Applied)
        );
        assert_eq!(
            concurrency.get(SQL_ATTR_CURSOR_SENSITIVITY),
            Ok(AttributeValue::Integer(SQL_SENSITIVITY_INSENSITIVE))
        );

        assert_eq!(
            attributes.set(SQL_ATTR_CURSOR_SCROLLABLE, SQL_NONSCROLLABLE),
            Ok(AttributeSet::Applied)
        );
        assert_eq!(attributes.cursor_type(), CursorType::ForwardOnly);
    }

    #[test]
    fn unspecified_sensitivity_round_trips() {
        let attributes = StatementAttributes::new();
        assert_eq!(
            attributes.set_with_capability(
                SQL_ATTR_CURSOR_SENSITIVITY,
                SQL_SENSITIVITY_INSENSITIVE,
                true
            ),
            Ok(AttributeSet::Applied)
        );
        assert_eq!(
            attributes.get(SQL_ATTR_CURSOR_SENSITIVITY),
            Ok(AttributeValue::Integer(SQL_SENSITIVITY_INSENSITIVE))
        );
        assert_eq!(attributes.cursor_type(), CursorType::Static);

        assert_eq!(
            attributes.set(SQL_ATTR_CURSOR_SENSITIVITY, SQL_SENSITIVITY_UNSPECIFIED),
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
    fn positive_keyset_size_is_substituted_with_zero() {
        let attributes = StatementAttributes::new();
        assert_eq!(
            attributes.set(SQL_ATTR_KEYSET_SIZE, 5),
            Ok(AttributeSet::Substituted(
                "no keyset cursor exists; the keyset size is substituted with 0"
            ))
        );
        assert_eq!(
            attributes.get(SQL_ATTR_KEYSET_SIZE),
            Ok(AttributeValue::Integer(0))
        );
        assert_eq!(
            attributes.set(SQL_ATTR_KEYSET_SIZE, 0),
            Ok(AttributeSet::Applied)
        );
        assert!(matches!(
            attributes.set(SQL_ATTR_KEYSET_SIZE, -1),
            Err(AttributeError::InvalidValue(_))
        ));
    }

    #[test]
    fn closing_a_cursor_restores_the_requested_cursor_type() {
        let attributes = StatementAttributes::new();
        assert_eq!(
            attributes.set_with_capability(SQL_ATTR_CURSOR_TYPE, SQL_CURSOR_KEYSET_DRIVEN, true),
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
    fn statement_unhonored_values_are_substituted() {
        let attributes = StatementAttributes::new();
        for cursor_type in [
            SQL_CURSOR_KEYSET_DRIVEN,
            SQL_CURSOR_DYNAMIC,
            SQL_CURSOR_STATIC,
        ] {
            assert_eq!(
                attributes.set(SQL_ATTR_CURSOR_TYPE, cursor_type),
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
                attributes.set(SQL_ATTR_CONCURRENCY, concurrency),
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
            attributes.set(SQL_ATTR_USE_BOOKMARKS, SQL_UB_OFF),
            Ok(AttributeSet::Applied)
        );
        assert_eq!(
            attributes.set(SQL_ATTR_CURSOR_TYPE, SQL_CURSOR_FORWARD_ONLY),
            Ok(AttributeSet::Applied)
        );
    }

    #[test]
    fn statement_unknown_and_read_only_attributes_are_distinct() {
        let attributes = StatementAttributes::new();
        assert_eq!(
            attributes.set(SQL_ATTR_ROW_NUMBER, 1),
            Err(AttributeError::ReadOnly(
                "SQL_ATTR_ROW_NUMBER is a read-only attribute"
            ))
        );
        assert_eq!(attributes.set(9999, 1), Err(AttributeError::Unknown(9999)));
        assert_eq!(attributes.get(9999), Err(AttributeError::Unknown(9999)));
    }

    #[test]
    fn connection_defaults_and_stored_values_round_trip() {
        let attributes = ConnectionAttributes::new();
        assert_eq!(
            attributes.get(SQL_ATTR_ACCESS_MODE),
            Ok(AttributeValue::Integer(SQL_MODE_READ_WRITE))
        );
        assert_eq!(
            attributes.set_integer(SQL_ATTR_ACCESS_MODE, SQL_MODE_READ_ONLY),
            Ok(())
        );
        assert_eq!(
            attributes.get(SQL_ATTR_ACCESS_MODE),
            Ok(AttributeValue::Integer(SQL_MODE_READ_ONLY))
        );
        assert_eq!(attributes.set_integer(SQL_ATTR_LOGIN_TIMEOUT, 30), Ok(()));
        assert_eq!(
            attributes.get(SQL_ATTR_LOGIN_TIMEOUT),
            Ok(AttributeValue::Integer(30))
        );
        assert_eq!(attributes.set_integer(SQL_ATTR_QUIET_MODE, 0x1234), Ok(()));
        assert_eq!(
            attributes.get(SQL_ATTR_QUIET_MODE),
            Ok(AttributeValue::Integer(0x1234))
        );
        assert_eq!(attributes.set_catalog("sales".to_owned()), Ok(()));
        assert_eq!(
            attributes.get(SQL_ATTR_CURRENT_CATALOG),
            Ok(AttributeValue::Text("sales".to_owned()))
        );
    }

    #[test]
    fn connection_catalog_is_unset_until_recorded() {
        let attributes = ConnectionAttributes::new();
        assert_eq!(attributes.catalog(), None);
        assert_eq!(
            attributes.get(SQL_ATTR_CURRENT_CATALOG),
            Ok(AttributeValue::Text(String::new()))
        );
    }

    #[test]
    fn connection_refuses_unsupported_behavior() {
        let attributes = ConnectionAttributes::new();
        assert_eq!(
            attributes.set_integer(SQL_ATTR_AUTOCOMMIT, SQL_AUTOCOMMIT_OFF),
            Err(AttributeError::Unsupported(
                "transaction support is not implemented"
            ))
        );
        assert_eq!(
            attributes.set_integer(SQL_ATTR_TXN_ISOLATION, SQL_TXN_SERIALIZABLE),
            Err(AttributeError::Unsupported(
                "transaction isolation levels are not implemented"
            ))
        );
        assert_eq!(
            attributes.set_integer(SQL_ATTR_ASYNC_ENABLE, SQL_ASYNC_ENABLE_ON),
            Err(AttributeError::Unsupported(
                "asynchronous execution is not implemented"
            ))
        );
        assert_eq!(
            attributes.set_integer(SQL_ATTR_DISCONNECT_BEHAVIOR, SQL_DRIVER_PROMPT as isize),
            Err(AttributeError::Unsupported(
                "disconnect prompting is not implemented"
            ))
        );
        assert_eq!(
            attributes.get(SQL_ATTR_AUTO_IPD),
            Ok(AttributeValue::Integer(0))
        );
        assert_eq!(
            attributes.set_integer(SQL_ATTR_AUTO_IPD, 0),
            Err(AttributeError::ReadOnly("the attribute is read-only"))
        );
        assert_eq!(
            attributes.set_integer(SQL_ATTR_METADATA_ID, 1),
            Err(AttributeError::Unsupported(
                "metadata identifiers are not implemented"
            ))
        );
        assert_eq!(
            attributes.get(SQL_ATTR_METADATA_ID),
            Err(AttributeError::Unsupported(
                "metadata identifiers are not implemented"
            ))
        );
        assert_eq!(
            attributes.set_integer(9999, 0),
            Err(AttributeError::Unknown(9999))
        );
    }

    #[test]
    fn row_bind_type_accepts_column_and_positive_sizes() {
        let ard = Descriptor::implicit(DescriptorKind::Ard, 1);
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
        let ard = Descriptor::implicit(DescriptorKind::Ard, 1);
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
        let ard = Descriptor::implicit(DescriptorKind::Ard, 1);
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
    fn row_status_and_rows_fetched_ptr_are_pointer_attributes() {
        let ird = Descriptor::implicit(DescriptorKind::Ird, 1);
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
    }
}
