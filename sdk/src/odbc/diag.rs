//! Per-handle diagnostic records.
//!
//! ODBC keeps diagnostics on the handle that was used, not on the environment.
//! A new operation on a handle replaces its previous records, which is what
//! [`DiagSink::set`] does; [`DiagSink::push`] is available for multi-record
//! operations.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex, MutexGuard};

use flex_odbc_proto::Diagnostic;

use crate::error::bound_diagnostic_message;
use crate::odbc::{SQL_ERROR, SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQLRETURN};
use crate::sync::MutexExt;

/// Upper bound on retained records, matching the ODBC minimum guaranteed depth.
pub const MAX_RECORDS: usize = 16;

/// Fixed hard ceiling on retained records for a fetch rowset, independent of
/// the rowset size.
pub const MAX_FETCH_RECORDS: usize = 1_024;

/// The fetch record cap: `rowset_size * (2 * bound_columns + 2)`, clamped to
/// `MAX_RECORDS..=MAX_FETCH_RECORDS`.
pub fn fetch_record_cap(rowset_size: usize, bound_columns: usize) -> usize {
    rowset_size
        .saturating_mul(bound_columns.saturating_mul(2).saturating_add(2))
        .clamp(MAX_RECORDS, MAX_FETCH_RECORDS)
}

/// Length of an ODBC SQLSTATE in bytes (`"HY000"`).
pub const SQL_STATE_LEN: usize = 5;

/// The fallback SQLSTATE for a rejected error-class state.
pub const GENERAL_ERROR_STATE: [u8; SQL_STATE_LEN] = *b"HY000";

/// The fallback SQLSTATE for a rejected warning-class state.
pub const GENERAL_WARNING_STATE: [u8; SQL_STATE_LEN] = *b"01000";

/// The maximum bytes of a rejected raw SQLSTATE kept in the message text.
const RAW_STATE_EXCERPT_LEN: usize = 32;

/// Whether a diagnostic record is an error or a warning.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Severity {
    Error,
    Warning,
}

/// Whether a diagnostic record was originated by the host or a sidecar reply.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DiagOrigin {
    Host,
    Sidecar,
}

/// The standard message for a right-truncated character value.
pub const STRING_TRUNCATED_MESSAGE: &str = "String data, right truncated";

/// The standard message for an invalid string or buffer length.
pub const INVALID_LENGTH_MESSAGE: &str = "Invalid string or buffer length";

/// The message for a sidecar transport failure with `context` inserted after
/// the prefix.
pub(crate) fn sidecar_communication_message(
    context: &str,
    error: impl std::fmt::Display,
) -> String {
    format!("Sidecar communication failed{context}: {error}")
}

/// Every SQLSTATE code the host posts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SqlState {
    GeneralWarning,
    DisconnectError,
    StringDataRightTruncated,
    ErrorInRow,
    OptionValueChanged,
    AttemptToFetchBeforeFirst,
    FractionalTruncation,
    CountFieldIncorrect,
    PreparedStatementNotCursorSpec,
    RestrictedDataTypeAttribute,
    RestrictedParameterValue,
    InvalidDescriptorIndex,
    InvalidUseOfDefaultParameter,
    UnableToConnect,
    ConnectionNameInUse,
    ConnectionNotOpen,
    ConnectionFailureDuringTransaction,
    CommunicationLinkFailure,
    DegreeOfDerivedTableDoesNotMatch,
    StringDataRightTruncation,
    IndicatorVariableRequired,
    NumericValueOutOfRange,
    InvalidDatetimeFormat,
    DatetimeFieldOverflow,
    IntervalFieldOverflow,
    InvalidCharacterValueForCast,
    InvalidCursorState,
    InvalidTransactionState,
    InvalidAuthorizationSpecification,
    InvalidCursorName,
    DuplicateCursorName,
    GeneralError,
    InvalidApplicationBufferType,
    InvalidSqlDataType,
    AssociatedStatementNotPrepared,
    OperationCanceled,
    InvalidUseOfNullPointer,
    FunctionSequenceError,
    AttributeCannotBeSetNow,
    InvalidTransactionOperationCode,
    CannotModifyImplementationRowDesc,
    InvalidUseOfAutoAllocatedDesc,
    NonCharacterDataSentInParts,
    AttemptToConcatenateNullValue,
    InternalDescriptorDoesNotMatch,
    InvalidAttributeValue,
    InvalidStringOrBufferLength,
    InvalidDescriptorFieldIdentifier,
    InvalidAttributeIdentifier,
    FunctionTypeOutOfRange,
    InvalidInformationType,
    ColumnTypeOutOfRange,
    InvalidPrecisionOrScaleValue,
    InvalidParameterType,
    FetchTypeOutOfRange,
    RowValueOutOfRange,
    InvalidCursorPosition,
    InvalidDriverCompletion,
    InvalidBookmarkValue,
    OptionalFeatureNotImplemented,
    TimeoutExpired,
    ConnectionTimeoutExpired,
    DriverDoesNotSupportFunction,
    DataSourceNameNotFound,
    DialogFailed,
}

impl SqlState {
    /// The five-character SQLSTATE code.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::GeneralWarning => "01000",
            Self::DisconnectError => "01002",
            Self::StringDataRightTruncated => "01004",
            Self::ErrorInRow => "01S01",
            Self::OptionValueChanged => "01S02",
            Self::AttemptToFetchBeforeFirst => "01S06",
            Self::FractionalTruncation => "01S07",
            Self::CountFieldIncorrect => "07002",
            Self::PreparedStatementNotCursorSpec => "07005",
            Self::RestrictedDataTypeAttribute => "07006",
            Self::RestrictedParameterValue => "07007",
            Self::InvalidDescriptorIndex => "07009",
            Self::InvalidUseOfDefaultParameter => "07S01",
            Self::UnableToConnect => "08001",
            Self::ConnectionNameInUse => "08002",
            Self::ConnectionNotOpen => "08003",
            Self::ConnectionFailureDuringTransaction => "08007",
            Self::CommunicationLinkFailure => "08S01",
            Self::DegreeOfDerivedTableDoesNotMatch => "21S02",
            Self::StringDataRightTruncation => "22001",
            Self::IndicatorVariableRequired => "22002",
            Self::NumericValueOutOfRange => "22003",
            Self::InvalidDatetimeFormat => "22007",
            Self::DatetimeFieldOverflow => "22008",
            Self::IntervalFieldOverflow => "22015",
            Self::InvalidCharacterValueForCast => "22018",
            Self::InvalidCursorState => "24000",
            Self::InvalidTransactionState => "25000",
            Self::InvalidAuthorizationSpecification => "28000",
            Self::InvalidCursorName => "34000",
            Self::DuplicateCursorName => "3C000",
            Self::GeneralError => "HY000",
            Self::InvalidApplicationBufferType => "HY003",
            Self::InvalidSqlDataType => "HY004",
            Self::AssociatedStatementNotPrepared => "HY007",
            Self::OperationCanceled => "HY008",
            Self::InvalidUseOfNullPointer => "HY009",
            Self::FunctionSequenceError => "HY010",
            Self::AttributeCannotBeSetNow => "HY011",
            Self::InvalidTransactionOperationCode => "HY012",
            Self::CannotModifyImplementationRowDesc => "HY016",
            Self::InvalidUseOfAutoAllocatedDesc => "HY017",
            Self::NonCharacterDataSentInParts => "HY019",
            Self::AttemptToConcatenateNullValue => "HY020",
            Self::InternalDescriptorDoesNotMatch => "HY021",
            Self::InvalidAttributeValue => "HY024",
            Self::InvalidStringOrBufferLength => "HY090",
            Self::InvalidDescriptorFieldIdentifier => "HY091",
            Self::InvalidAttributeIdentifier => "HY092",
            Self::FunctionTypeOutOfRange => "HY095",
            Self::InvalidInformationType => "HY096",
            Self::ColumnTypeOutOfRange => "HY097",
            Self::InvalidPrecisionOrScaleValue => "HY104",
            Self::InvalidParameterType => "HY105",
            Self::FetchTypeOutOfRange => "HY106",
            Self::RowValueOutOfRange => "HY107",
            Self::InvalidCursorPosition => "HY109",
            Self::InvalidDriverCompletion => "HY110",
            Self::InvalidBookmarkValue => "HY111",
            Self::OptionalFeatureNotImplemented => "HYC00",
            Self::TimeoutExpired => "HYT00",
            Self::ConnectionTimeoutExpired => "HYT01",
            Self::DriverDoesNotSupportFunction => "IM001",
            Self::DataSourceNameNotFound => "IM002",
            Self::DialogFailed => "IM008",
        }
    }

    /// The [`SqlState`] for a five-character SQLSTATE code, or `None` when the
    /// code is not one the host names.
    pub fn from_code(code: &str) -> Option<Self> {
        let state = match code {
            "01000" => Self::GeneralWarning,
            "01002" => Self::DisconnectError,
            "01004" => Self::StringDataRightTruncated,
            "01S01" => Self::ErrorInRow,
            "01S02" => Self::OptionValueChanged,
            "01S06" => Self::AttemptToFetchBeforeFirst,
            "01S07" => Self::FractionalTruncation,
            "07002" => Self::CountFieldIncorrect,
            "07005" => Self::PreparedStatementNotCursorSpec,
            "07006" => Self::RestrictedDataTypeAttribute,
            "07007" => Self::RestrictedParameterValue,
            "07009" => Self::InvalidDescriptorIndex,
            "07S01" => Self::InvalidUseOfDefaultParameter,
            "08001" => Self::UnableToConnect,
            "08002" => Self::ConnectionNameInUse,
            "08003" => Self::ConnectionNotOpen,
            "08007" => Self::ConnectionFailureDuringTransaction,
            "08S01" => Self::CommunicationLinkFailure,
            "21S02" => Self::DegreeOfDerivedTableDoesNotMatch,
            "22001" => Self::StringDataRightTruncation,
            "22002" => Self::IndicatorVariableRequired,
            "22003" => Self::NumericValueOutOfRange,
            "22007" => Self::InvalidDatetimeFormat,
            "22008" => Self::DatetimeFieldOverflow,
            "22015" => Self::IntervalFieldOverflow,
            "22018" => Self::InvalidCharacterValueForCast,
            "24000" => Self::InvalidCursorState,
            "25000" => Self::InvalidTransactionState,
            "28000" => Self::InvalidAuthorizationSpecification,
            "34000" => Self::InvalidCursorName,
            "3C000" => Self::DuplicateCursorName,
            "HY000" => Self::GeneralError,
            "HY003" => Self::InvalidApplicationBufferType,
            "HY004" => Self::InvalidSqlDataType,
            "HY007" => Self::AssociatedStatementNotPrepared,
            "HY008" => Self::OperationCanceled,
            "HY009" => Self::InvalidUseOfNullPointer,
            "HY010" => Self::FunctionSequenceError,
            "HY011" => Self::AttributeCannotBeSetNow,
            "HY012" => Self::InvalidTransactionOperationCode,
            "HY016" => Self::CannotModifyImplementationRowDesc,
            "HY017" => Self::InvalidUseOfAutoAllocatedDesc,
            "HY019" => Self::NonCharacterDataSentInParts,
            "HY020" => Self::AttemptToConcatenateNullValue,
            "HY021" => Self::InternalDescriptorDoesNotMatch,
            "HY024" => Self::InvalidAttributeValue,
            "HY090" => Self::InvalidStringOrBufferLength,
            "HY091" => Self::InvalidDescriptorFieldIdentifier,
            "HY092" => Self::InvalidAttributeIdentifier,
            "HY095" => Self::FunctionTypeOutOfRange,
            "HY096" => Self::InvalidInformationType,
            "HY097" => Self::ColumnTypeOutOfRange,
            "HY104" => Self::InvalidPrecisionOrScaleValue,
            "HY105" => Self::InvalidParameterType,
            "HY106" => Self::FetchTypeOutOfRange,
            "HY107" => Self::RowValueOutOfRange,
            "HY109" => Self::InvalidCursorPosition,
            "HY110" => Self::InvalidDriverCompletion,
            "HY111" => Self::InvalidBookmarkValue,
            "HYC00" => Self::OptionalFeatureNotImplemented,
            "HYT00" => Self::TimeoutExpired,
            "HYT01" => Self::ConnectionTimeoutExpired,
            "IM001" => Self::DriverDoesNotSupportFunction,
            "IM002" => Self::DataSourceNameNotFound,
            "IM008" => Self::DialogFailed,
            _ => return None,
        };
        Some(state)
    }
}

/// A SQLSTATE value accepted by the diagnostic sink, retaining the raw text so
/// the sink can sanitize it against the record's severity when inserted.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StateCode {
    raw: String,
    bytes: [u8; SQL_STATE_LEN],
}

impl StateCode {
    /// The stored SQLSTATE as a string.
    pub fn as_str(&self) -> &str {
        std::str::from_utf8(&self.bytes).unwrap_or("HY000")
    }

    fn raw(&self) -> &str {
        &self.raw
    }
}

impl From<SqlState> for StateCode {
    fn from(state: SqlState) -> Self {
        let raw = state.as_str();
        Self {
            raw: raw.to_owned(),
            bytes: sanitize_state(raw, GENERAL_ERROR_STATE),
        }
    }
}

impl From<&str> for StateCode {
    fn from(state: &str) -> Self {
        Self {
            raw: state.to_owned(),
            bytes: sanitize_state(state, GENERAL_ERROR_STATE),
        }
    }
}

impl From<String> for StateCode {
    fn from(state: String) -> Self {
        Self {
            bytes: sanitize_state(&state, GENERAL_ERROR_STATE),
            raw: state,
        }
    }
}

impl From<&String> for StateCode {
    fn from(state: &String) -> Self {
        Self::from(state.as_str())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiagRecord {
    /// Five accepted bytes, not NUL-terminated in storage; use
    /// [`Self::state_str`].
    pub sql_state: [u8; SQL_STATE_LEN],
    pub native_error: i32,
    pub message: String,
    /// `SQL_DIAG_ROW_NUMBER`; 0 when the record is not row-associated.
    pub row_number: i64,
    /// `SQL_DIAG_COLUMN_NUMBER`; 0 when the record is not column-associated.
    pub column_number: i32,
    /// `SQL_DIAG_CLASS_ORIGIN`; `None` means the host derives it.
    pub class_origin: Option<String>,
    /// Where the record originated; the message prefix is composed from it.
    pub origin: DiagOrigin,
    /// The raw state supplied before sink insertion.
    raw_sql_state: String,
}

impl DiagRecord {
    /// A record with no row, column, or class-origin association.
    pub fn new(
        sql_state: impl Into<StateCode>,
        native_error: i32,
        message: impl Into<String>,
    ) -> Self {
        let state = sql_state.into();
        Self {
            sql_state: state.bytes,
            raw_sql_state: state.raw().to_owned(),
            native_error,
            message: message.into(),
            row_number: 0,
            column_number: 0,
            class_origin: None,
            origin: DiagOrigin::Host,
        }
    }

    /// Convert one reply diagnostic; an empty `class_origin` stays absent.
    pub fn from_reply(diagnostic: &Diagnostic) -> Self {
        Self {
            sql_state: sanitize_state(&diagnostic.sql_state, GENERAL_ERROR_STATE),
            raw_sql_state: diagnostic.sql_state.clone(),
            native_error: diagnostic.native_error,
            message: diagnostic.message.clone(),
            row_number: diagnostic.row_number,
            column_number: diagnostic.column_number,
            class_origin: if diagnostic.class_origin.is_empty() {
                None
            } else {
                Some(diagnostic.class_origin.clone())
            },
            origin: DiagOrigin::Sidecar,
        }
    }

    pub fn state_str(&self) -> &str {
        std::str::from_utf8(&self.sql_state).unwrap_or("HY000")
    }
}

/// The warning fallback record a reply without diagnostics posts: sidecar
/// origin, sanitized at warning severity. A non-warning raw state becomes
/// `01000` with the raw excerpt appended to the message.
pub(crate) fn reply_warning_fallback(
    sql_state: impl Into<StateCode>,
    message: impl Into<String>,
) -> DiagRecord {
    let mut record = DiagRecord::new(sql_state, 0, message);
    record.origin = DiagOrigin::Sidecar;
    sanitize_record(&mut record, Severity::Warning);
    record
}

/// Whether `raw` is five ASCII bytes in `0-9A-Z`.
fn is_well_formed_state(raw: &str) -> bool {
    raw.len() == SQL_STATE_LEN
        && raw
            .bytes()
            .all(|byte| byte.is_ascii_digit() || byte.is_ascii_uppercase())
}

fn state_array(raw: &str) -> [u8; SQL_STATE_LEN] {
    let mut out = [0u8; SQL_STATE_LEN];
    out.copy_from_slice(&raw.as_bytes()[..SQL_STATE_LEN]);
    out
}

/// A raw SQLSTATE is accepted only as five ASCII bytes in `0-9A-Z`; the
/// class must match the record's severity (warning: `01`; error: not `01` or
/// `00`). Anything else returns `fallback`.
pub fn sanitize_state(raw: &str, fallback: [u8; SQL_STATE_LEN]) -> [u8; SQL_STATE_LEN] {
    if is_well_formed_state(raw) {
        let class = &raw.as_bytes()[..2];
        if fallback == GENERAL_WARNING_STATE {
            if class == b"01" {
                return state_array(raw);
            }
        } else if class != b"01" && class != b"00" {
            return state_array(raw);
        }
    }
    fallback
}

/// Whether `raw` is accepted for `severity`.
fn accepts_raw_state(raw: &str, severity: Severity) -> bool {
    if !is_well_formed_state(raw) {
        return false;
    }
    let class = &raw.as_bytes()[..2];
    match severity {
        Severity::Warning => class == b"01",
        Severity::Error => class != b"01" && class != b"00",
    }
}

fn raw_state_excerpt(raw: &str) -> &str {
    let mut end = raw.len().min(RAW_STATE_EXCERPT_LEN);
    while end > 0 && !raw.is_char_boundary(end) {
        end -= 1;
    }
    &raw[..end]
}

fn append_rejected_raw_state(message: &mut String, raw: &str) {
    let excerpt = raw_state_excerpt(raw);
    if message.is_empty() {
        *message = format!("raw SQLSTATE: {excerpt}");
    } else {
        *message = format!("{message} (raw SQLSTATE: {excerpt})");
    }
}

fn sanitize_record(record: &mut DiagRecord, severity: Severity) {
    let raw = record.raw_sql_state.clone();
    let fallback = match severity {
        Severity::Error => GENERAL_ERROR_STATE,
        Severity::Warning => GENERAL_WARNING_STATE,
    };
    let accepted = sanitize_state(&raw, fallback);
    if !accepts_raw_state(&raw, severity) {
        append_rejected_raw_state(&mut record.message, &raw);
    }
    record.sql_state = accepted;
    record.raw_sql_state = std::str::from_utf8(&accepted).unwrap_or("HY000").to_owned();
}

fn severity_for_raw_state(raw: &str) -> Severity {
    if raw.starts_with("01") {
        Severity::Warning
    } else {
        Severity::Error
    }
}

fn state_rank(sql_state: &[u8; SQL_STATE_LEN]) -> u8 {
    match &sql_state[..2] {
        b"01" => 2,
        b"02" => 1,
        _ => 0,
    }
}

fn state_is_warning(sql_state: &[u8; SQL_STATE_LEN]) -> bool {
    state_rank(sql_state) == 2
}

/// The global ordering key of a record's row number: `SQL_ROW_NUMBER_UNKNOWN`
/// (-2) first, then the no-row group (unset `0` or `SQL_NO_ROW_NUMBER` -1),
/// then positive row numbers ascending.
fn row_number_order(row_number: i64) -> (u8, i64) {
    if row_number == crate::odbc::SQL_ROW_NUMBER_UNKNOWN as i64 {
        (0, 0)
    } else if row_number <= 0 {
        (1, 0)
    } else {
        (2, row_number)
    }
}

fn record_key(record: &DiagRecord) -> (u8, i64, u8) {
    let (group, row) = row_number_order(record.row_number);
    (group, row, state_rank(&record.sql_state))
}

/// Records and the return code of the operation that produced them.
struct DiagState {
    records: VecDeque<DiagRecord>,
    last_return_code: SQLRETURN,
    /// Maximum retained records for the current operation.
    cap: usize,
}

#[derive(Clone)]
pub struct DiagSink {
    state: Arc<Mutex<DiagState>>,
}

impl DiagSink {
    pub fn new() -> Self {
        Self {
            state: Arc::new(Mutex::new(DiagState {
                records: VecDeque::new(),
                last_return_code: SQL_SUCCESS,
                cap: MAX_RECORDS,
            })),
        }
    }

    fn lock(&self) -> MutexGuard<'_, DiagState> {
        self.state.lock_recover()
    }

    /// Drop every record, as at the start of a new ODBC operation.
    pub fn clear(&self) {
        let mut state = self.lock();
        state.records.clear();
        state.last_return_code = SQL_SUCCESS;
        state.cap = MAX_RECORDS;
    }

    /// Raise the retained-record cap for the current operation (at least
    /// [`MAX_RECORDS`]). [`Self::clear`] resets it to [`MAX_RECORDS`].
    pub fn set_record_cap(&self, cap: usize) {
        self.lock().cap = cap.max(MAX_RECORDS);
    }

    /// Clear the sink for one row of a multi-row operation and set its
    /// retained-record cap in one lock.
    pub fn reset_for_row(&self, cap: usize) {
        let mut state = self.lock();
        state.records.clear();
        state.last_return_code = SQL_SUCCESS;
        state.cap = cap.max(MAX_RECORDS);
    }

    /// Drain the sink's records in order, oldest first, in one lock.
    pub fn take_records(&self) -> Vec<DiagRecord> {
        let mut state = self.lock();
        if state.records.is_empty() {
            return Vec::new();
        }
        state.records.drain(..).collect()
    }

    /// Replace all records with a single one.
    pub fn set(
        &self,
        sql_state: impl Into<StateCode>,
        native_error: i32,
        message: impl Into<String>,
    ) {
        let mut state = self.lock();
        state.records.clear();
        insert_record(
            &mut state,
            DiagRecord::new(sql_state, native_error, message),
            Severity::Error,
        );
        state.last_return_code = SQL_ERROR;
    }

    /// Replace all records with `records` in order and record `return_code` as
    /// the operation's outcome.
    pub fn set_records(&self, records: Vec<DiagRecord>, return_code: SQLRETURN) {
        let mut state = self.lock();
        state.records.clear();
        for record in records {
            let severity = severity_for_raw_state(&record.raw_sql_state);
            insert_record(&mut state, record, severity);
        }
        state.last_return_code = return_code;
    }

    /// Replace all records with `records` as error-severity records and
    /// record `return_code` as the operation's outcome.
    pub(crate) fn set_error_records(&self, records: Vec<DiagRecord>, return_code: SQLRETURN) {
        let mut state = self.lock();
        state.records.clear();
        for record in records {
            insert_record(&mut state, record, Severity::Error);
        }
        state.last_return_code = return_code;
    }

    /// Replace all records with a single warning one, recording
    /// `SQL_SUCCESS_WITH_INFO` as the operation's return code.
    pub fn set_warning(
        &self,
        sql_state: impl Into<StateCode>,
        native_error: i32,
        message: impl Into<String>,
    ) {
        let mut state = self.lock();
        state.records.clear();
        insert_record(
            &mut state,
            DiagRecord::new(sql_state, native_error, message),
            Severity::Warning,
        );
        state.last_return_code = SQL_SUCCESS_WITH_INFO;
    }

    /// Post `HY090` with the standard invalid-length message.
    pub fn invalid_length(&self) {
        self.set(
            SqlState::InvalidStringOrBufferLength,
            0,
            INVALID_LENGTH_MESSAGE,
        );
    }

    /// Post `HY090` with the standard invalid-length message and a detail.
    pub fn invalid_length_detail(&self, detail: impl std::fmt::Display) {
        self.set(
            SqlState::InvalidStringOrBufferLength,
            0,
            format!("{INVALID_LENGTH_MESSAGE}: {detail}"),
        );
    }

    /// Post `22018` for character data that cannot be decoded as text.
    pub fn invalid_character_value(&self) {
        self.set(
            SqlState::InvalidCharacterValueForCast,
            0,
            "Invalid character value for cast specification",
        );
    }

    /// Post `24000` for a statement with an open cursor.
    pub fn open_cursor(&self) {
        self.set(
            SqlState::InvalidCursorState,
            0,
            "Invalid cursor state: the statement has an open cursor",
        );
    }

    /// Post an unexpected-response diagnostic for `operation`.
    pub fn unexpected_reply(&self, state: impl Into<StateCode>, operation: &str) {
        self.set(state, 0, unexpected_reply_message(operation));
    }

    /// Post a transport-failure diagnostic with an optional context suffix.
    pub fn transport(
        &self,
        state: impl Into<StateCode>,
        context: &str,
        error: impl std::fmt::Display,
    ) {
        self.set(state, 0, sidecar_communication_message(context, error));
    }

    /// Append the standard right-truncation warning (`01004`).
    pub fn truncated(&self) {
        self.push(
            Severity::Warning,
            SqlState::StringDataRightTruncated,
            0,
            STRING_TRUNCATED_MESSAGE,
        );
    }

    /// Replace the records with the standard right-truncation warning (`01004`).
    pub fn truncated_warning(&self) {
        self.set_warning(
            SqlState::StringDataRightTruncated,
            0,
            STRING_TRUNCATED_MESSAGE,
        );
    }

    /// Append a reply's `diagnostics` list in order when it is non-empty,
    /// otherwise the single `fallback` record. The operation is a warning, so
    /// a prior `SQL_ERROR` is not downgraded.
    pub fn push_reply(&self, diagnostics: &[Diagnostic], mut fallback: DiagRecord) {
        let mut state = self.lock();
        if diagnostics.is_empty() {
            fallback.origin = DiagOrigin::Sidecar;
            insert_record(&mut state, fallback, Severity::Warning);
        } else {
            for diagnostic in diagnostics {
                let record = DiagRecord::from_reply(diagnostic);
                let severity = severity_for_raw_state(&record.raw_sql_state);
                insert_record(&mut state, record, severity);
            }
        }
        if state.last_return_code != SQL_ERROR {
            state.last_return_code = SQL_SUCCESS_WITH_INFO;
        }
    }

    /// Replace all records with a reply's `diagnostics` list in order when it
    /// is non-empty, otherwise with the single `fallback` record. `return_code`
    /// is the operation's outcome, so a failed reply stays `SQL_ERROR` even
    /// when it carries warning-level records.
    pub fn set_reply(
        &self,
        diagnostics: &[Diagnostic],
        mut fallback: DiagRecord,
        return_code: SQLRETURN,
    ) {
        let mut state = self.lock();
        state.records.clear();
        if diagnostics.is_empty() {
            fallback.origin = DiagOrigin::Sidecar;
            let severity = if return_code == SQL_SUCCESS_WITH_INFO {
                Severity::Warning
            } else {
                Severity::Error
            };
            insert_record(&mut state, fallback, severity);
        } else {
            for diagnostic in diagnostics {
                let record = DiagRecord::from_reply(diagnostic);
                let severity = severity_for_raw_state(&record.raw_sql_state);
                insert_record(&mut state, record, severity);
            }
        }
        state.last_return_code = return_code;
    }

    /// Append a record. A prior `SQL_ERROR` is never downgraded.
    pub fn push(
        &self,
        severity: Severity,
        sql_state: impl Into<StateCode>,
        native_error: i32,
        message: impl Into<String>,
    ) {
        let mut state = self.lock();
        insert_record(
            &mut state,
            DiagRecord::new(sql_state, native_error, message),
            severity,
        );
        if state.last_return_code != SQL_ERROR {
            state.last_return_code = SQL_SUCCESS_WITH_INFO;
        }
    }

    /// Append a prepared record. A prior `SQL_ERROR` is never downgraded.
    pub fn push_record(&self, severity: Severity, record: DiagRecord) {
        let mut state = self.lock();
        insert_record(&mut state, record, severity);
        if state.last_return_code != SQL_ERROR {
            state.last_return_code = SQL_SUCCESS_WITH_INFO;
        }
    }

    /// Associate every unassociated record with `row_number` (the original
    /// parameter-set number) and `SQL_COLUMN_NUMBER_UNKNOWN`, as
    /// `SQLMoreResults` does for an error batch item (ADR 0029 decision 4).
    pub fn associate_row(&self, row_number: i64) {
        let mut state = self.lock();
        for record in &mut state.records {
            if record.row_number == 0 {
                record.row_number = row_number;
                if record.column_number == 0 {
                    record.column_number = crate::odbc::SQL_COLUMN_NUMBER_UNKNOWN;
                }
            }
        }
    }

    /// The return code of the last `clear`, `set`, `set_warning`, `push`, or
    /// `record_return` on this handle.
    pub fn last_return_code(&self) -> SQLRETURN {
        self.lock().last_return_code
    }

    /// Record the return code of an operation that posts no record, such as
    /// `SQL_NO_DATA`.
    pub fn record_return(&self, return_code: SQLRETURN) {
        self.lock().last_return_code = return_code;
    }

    /// Snapshot of the current records, oldest first.
    pub fn records(&self) -> Vec<DiagRecord> {
        (0..self.len())
            .filter_map(|index| self.record(index))
            .collect()
    }

    /// Copy record `index` (0-based, oldest first) without copying the others.
    pub fn record(&self, index: usize) -> Option<DiagRecord> {
        self.lock().records.get(index).cloned()
    }

    pub fn len(&self) -> usize {
        self.lock().records.len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

impl Default for DiagSink {
    fn default() -> Self {
        Self::new()
    }
}

/// The standard unexpected-response message for `operation`.
pub(crate) fn unexpected_reply_message(operation: &str) -> String {
    format!("The sidecar returned an unexpected response to {operation}")
}

/// Sanitize, bound, order-insert, and (when full) evict one record.
///
/// The message is sanitized and bounded here so every entry point (`set`,
/// `set_warning`, `push`, `set_records`, `set_reply`, and `push_reply`) stores
/// the same shape. Records sort by row number (unknown, then no-row, then
/// positive rows ascending) and within a row by rank, stable within equal
/// keys. A full sink evicts its newest warning before any error, otherwise its
/// oldest record.
fn insert_record(state: &mut DiagState, mut record: DiagRecord, severity: Severity) {
    sanitize_record(&mut record, severity);
    record.message = bound_diagnostic_message(&record.message);
    let cap = state.cap;
    let records = &mut state.records;
    while records.len() >= cap {
        if let Some(index) = records
            .iter()
            .rposition(|existing| state_is_warning(&existing.sql_state))
        {
            records.remove(index);
        } else {
            records.pop_front();
        }
    }
    let new_key = record_key(&record);
    if records
        .back()
        .is_none_or(|existing| record_key(existing) <= new_key)
    {
        records.push_back(record);
    } else {
        let position = records
            .iter()
            .position(|existing| record_key(existing) > new_key)
            .unwrap_or(records.len());
        records.insert(position, record);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sql_state_round_trips_through_from_code() {
        let all = [
            SqlState::GeneralWarning,
            SqlState::DisconnectError,
            SqlState::StringDataRightTruncated,
            SqlState::ErrorInRow,
            SqlState::OptionValueChanged,
            SqlState::AttemptToFetchBeforeFirst,
            SqlState::FractionalTruncation,
            SqlState::CountFieldIncorrect,
            SqlState::PreparedStatementNotCursorSpec,
            SqlState::RestrictedDataTypeAttribute,
            SqlState::RestrictedParameterValue,
            SqlState::InvalidDescriptorIndex,
            SqlState::InvalidUseOfDefaultParameter,
            SqlState::UnableToConnect,
            SqlState::ConnectionNameInUse,
            SqlState::ConnectionNotOpen,
            SqlState::CommunicationLinkFailure,
            SqlState::DegreeOfDerivedTableDoesNotMatch,
            SqlState::StringDataRightTruncation,
            SqlState::IndicatorVariableRequired,
            SqlState::NumericValueOutOfRange,
            SqlState::InvalidDatetimeFormat,
            SqlState::DatetimeFieldOverflow,
            SqlState::IntervalFieldOverflow,
            SqlState::InvalidCharacterValueForCast,
            SqlState::InvalidCursorState,
            SqlState::InvalidAuthorizationSpecification,
            SqlState::InvalidCursorName,
            SqlState::DuplicateCursorName,
            SqlState::GeneralError,
            SqlState::InvalidApplicationBufferType,
            SqlState::InvalidSqlDataType,
            SqlState::AssociatedStatementNotPrepared,
            SqlState::OperationCanceled,
            SqlState::InvalidUseOfNullPointer,
            SqlState::FunctionSequenceError,
            SqlState::AttributeCannotBeSetNow,
            SqlState::InvalidTransactionOperationCode,
            SqlState::CannotModifyImplementationRowDesc,
            SqlState::InvalidUseOfAutoAllocatedDesc,
            SqlState::NonCharacterDataSentInParts,
            SqlState::AttemptToConcatenateNullValue,
            SqlState::InternalDescriptorDoesNotMatch,
            SqlState::InvalidAttributeValue,
            SqlState::InvalidStringOrBufferLength,
            SqlState::InvalidDescriptorFieldIdentifier,
            SqlState::InvalidAttributeIdentifier,
            SqlState::FunctionTypeOutOfRange,
            SqlState::InvalidInformationType,
            SqlState::ColumnTypeOutOfRange,
            SqlState::InvalidPrecisionOrScaleValue,
            SqlState::InvalidParameterType,
            SqlState::FetchTypeOutOfRange,
            SqlState::RowValueOutOfRange,
            SqlState::InvalidCursorPosition,
            SqlState::InvalidDriverCompletion,
            SqlState::InvalidBookmarkValue,
            SqlState::OptionalFeatureNotImplemented,
            SqlState::TimeoutExpired,
            SqlState::ConnectionTimeoutExpired,
            SqlState::DriverDoesNotSupportFunction,
            SqlState::DataSourceNameNotFound,
            SqlState::DialogFailed,
        ];
        for state in all {
            assert_eq!(
                SqlState::from_code(state.as_str()),
                Some(state),
                "{} must round-trip",
                state.as_str()
            );
        }
    }

    const STATE_TABLE: &[&str] = &[
        "HY000", "42S02", "22003", "08S01", "IM002", "01000", "01004", "01S01", "01S07", "00000",
        "02000", "hy000", "HY00", "HY0000", "HY 00", "", "HYé00",
    ];

    fn state_array(raw: &str) -> [u8; SQL_STATE_LEN] {
        let mut out = [0u8; SQL_STATE_LEN];
        out.copy_from_slice(&raw.as_bytes()[..SQL_STATE_LEN]);
        out
    }

    #[test]
    fn sanitize_state_accepts_and_rejects_by_class() {
        let warnings = ["01000", "01004", "01S01", "01S07"];
        let errors = ["HY000", "42S02", "22003", "08S01", "IM002", "02000"];
        for raw in STATE_TABLE {
            assert_eq!(
                accepts_raw_state(raw, Severity::Warning),
                warnings.contains(raw),
                "warning acceptance for {raw:?}"
            );
            assert_eq!(
                accepts_raw_state(raw, Severity::Error),
                errors.contains(raw),
                "error acceptance for {raw:?}"
            );
        }
    }

    #[test]
    fn sanitize_state_maps_invalid_states_per_severity() {
        let warnings = ["01000", "01004", "01S01", "01S07"];
        let errors = ["HY000", "42S02", "22003", "08S01", "IM002", "02000"];
        for raw in STATE_TABLE {
            let expected_warning = if warnings.contains(raw) {
                state_array(raw)
            } else {
                GENERAL_WARNING_STATE
            };
            assert_eq!(
                sanitize_state(raw, GENERAL_WARNING_STATE),
                expected_warning,
                "warning fallback for {raw:?}"
            );
            let expected_error = if errors.contains(raw) {
                state_array(raw)
            } else {
                GENERAL_ERROR_STATE
            };
            assert_eq!(
                sanitize_state(raw, GENERAL_ERROR_STATE),
                expected_error,
                "error fallback for {raw:?}"
            );
        }
    }

    #[test]
    fn sanitize_state_appends_the_raw_state_to_the_message() {
        let sink = DiagSink::new();
        sink.set("bad", 0, "boom");
        assert_eq!(sink.records()[0].message, "boom (raw SQLSTATE: bad)");
        sink.set("bad", 0, "");
        assert_eq!(sink.records()[0].message, "raw SQLSTATE: bad");

        let long_raw = format!("{}é{}", "a".repeat(31), "b".repeat(10));
        sink.set(long_raw, 0, "m");
        assert_eq!(
            sink.records()[0].message,
            format!("m (raw SQLSTATE: {})", "a".repeat(31)),
            "the excerpt is cut to 32 bytes on a character boundary"
        );

        sink.set("bad\u{1}x", 0, "boom");
        assert_eq!(
            sink.records()[0].message,
            "boom (raw SQLSTATE: badx)",
            "control characters are stripped after the suffix is appended"
        );

        sink.set("bad", 0, "x".repeat(4090));
        let stored = sink.records()[0].message.clone();
        assert_eq!(stored.len(), 4096);
        assert!(stored.ends_with(" (raw "));

        sink.set_warning("01004", 0, "truncated");
        assert_eq!(sink.records()[0].message, "truncated");
    }

    #[test]
    fn sanitize_applies_on_every_sink_entry() {
        let sink = DiagSink::new();
        sink.set("bad", 0, "m");
        assert_eq!(sink.records()[0].state_str(), "HY000");
        assert_eq!(sink.records()[0].message, "m (raw SQLSTATE: bad)");

        sink.set_warning("bad", 0, "m");
        assert_eq!(sink.records()[0].state_str(), "01000");
        assert_eq!(sink.records()[0].message, "m (raw SQLSTATE: bad)");

        sink.clear();
        sink.push(Severity::Error, "bad", 0, "m");
        assert_eq!(sink.records()[0].state_str(), "HY000");
        assert_eq!(sink.records()[0].message, "m (raw SQLSTATE: bad)");

        sink.clear();
        sink.push_record(Severity::Warning, DiagRecord::new("bad", 0, "m"));
        assert_eq!(sink.records()[0].state_str(), "01000");
        assert_eq!(sink.records()[0].message, "m (raw SQLSTATE: bad)");

        sink.set_reply(&[], DiagRecord::new("bad", 0, "m"), SQL_ERROR);
        assert_eq!(sink.records()[0].state_str(), "HY000");
        assert_eq!(sink.records()[0].message, "m (raw SQLSTATE: bad)");

        let mut bad = reply_diagnostic(1);
        bad.sql_state = "bad".to_owned();
        let mut warning = reply_diagnostic(2);
        warning.sql_state = "01004".to_owned();
        sink.set_reply(
            &[bad.clone(), warning.clone()],
            DiagRecord::new("bad", 0, "m"),
            SQL_ERROR,
        );
        let records = sink.records();
        assert_eq!(records[0].state_str(), "HY000");
        assert_eq!(records[0].message, "record 1 (raw SQLSTATE: bad)");
        assert_eq!(records[1].state_str(), "01004");
        assert_eq!(records[1].message, "record 2");

        sink.clear();
        sink.push_reply(&[], DiagRecord::new("bad", 0, "m"));
        assert_eq!(sink.records()[0].state_str(), "01000");
        assert_eq!(sink.records()[0].message, "m (raw SQLSTATE: bad)");

        sink.clear();
        sink.push_reply(&[bad, warning], DiagRecord::new("HY000", 0, "m"));
        let records = sink.records();
        assert_eq!(records[0].state_str(), "HY000");
        assert_eq!(records[0].message, "record 1 (raw SQLSTATE: bad)");
        assert_eq!(records[1].state_str(), "01004");

        sink.set_records(
            vec![
                DiagRecord::new("bad", 0, "m"),
                DiagRecord::new("01004", 0, "w"),
            ],
            SQL_ERROR,
        );
        let records = sink.records();
        assert_eq!(records[0].state_str(), "HY000");
        assert_eq!(records[0].message, "m (raw SQLSTATE: bad)");
        assert_eq!(records[1].state_str(), "01004");
        assert_eq!(records[1].message, "w");
    }

    #[test]
    fn set_replaces_and_push_appends() {
        let sink = DiagSink::new();
        sink.set("HY000", 1, "first");
        assert_eq!(sink.records().len(), 1);
        sink.push(Severity::Error, "08001", 2, "second");
        let records = sink.records();
        assert_eq!(records.len(), 2);
        assert_eq!(records[0].state_str(), "HY000");
        assert_eq!(records[1].state_str(), "08001");
        sink.set("42000", 3, "replaced");
        let records = sink.records();
        assert_eq!(records.len(), 1);
        assert_eq!(records[0].message, "replaced");
    }

    #[test]
    fn set_warning_replaces_records_and_reports_success_with_info() {
        let sink = DiagSink::new();
        sink.push(Severity::Error, "HY000", 1, "first");
        sink.push(Severity::Error, "08001", 2, "second");
        sink.set_warning("01004", 0, "String data, right truncated");
        let records = sink.records();
        assert_eq!(records.len(), 1);
        assert_eq!(records[0].state_str(), "01004");
        assert_eq!(records[0].native_error, 0);
        assert_eq!(records[0].message, "String data, right truncated");
        assert_eq!(sink.last_return_code(), SQL_SUCCESS_WITH_INFO);
    }

    #[test]
    fn sink_is_bounded() {
        let sink = DiagSink::new();
        for i in 0..(MAX_RECORDS + 5) {
            sink.push(Severity::Error, "HY000", i as i32, format!("message {i}"));
        }
        assert_eq!(sink.len(), MAX_RECORDS);
        assert_eq!(sink.records()[0].message, "message 5");
    }

    #[test]
    fn last_return_code_follows_the_operation() {
        let sink = DiagSink::new();
        assert_eq!(sink.last_return_code(), SQL_SUCCESS);
        sink.push(
            Severity::Warning,
            "01004",
            0,
            "String data, right truncated",
        );
        assert_eq!(sink.last_return_code(), SQL_SUCCESS_WITH_INFO);
        sink.set("HY000", 0, "Internal error");
        assert_eq!(sink.last_return_code(), SQL_ERROR);
        sink.clear();
        assert_eq!(sink.last_return_code(), SQL_SUCCESS);
    }

    #[test]
    fn record_return_updates_the_code_without_a_record() {
        let sink = DiagSink::new();
        sink.record_return(crate::odbc::SQL_NO_DATA);
        assert_eq!(sink.last_return_code(), crate::odbc::SQL_NO_DATA);
        assert_eq!(sink.len(), 0);
    }

    fn row_record(state: &str, row_number: i64, message: &str) -> DiagRecord {
        let mut record = DiagRecord::new(state, 0, message);
        record.row_number = row_number;
        record
    }

    #[test]
    fn push_inserts_errors_before_warnings() {
        let sink = DiagSink::new();
        sink.push_record(Severity::Warning, row_record("01004", 1, "first warning"));
        sink.push_record(Severity::Error, row_record("HY000", 1, "error"));
        sink.push_record(Severity::Warning, row_record("01000", 1, "second warning"));
        let records = sink.records();
        assert_eq!(records.len(), 3);
        assert_eq!(records[0].message, "error");
        assert_eq!(records[0].row_number, 1);
        assert_eq!(records[1].message, "first warning");
        assert_eq!(records[1].row_number, 1);
        assert_eq!(records[2].message, "second warning");
        assert_eq!(records[2].row_number, 1);
        assert_eq!(sink.last_return_code(), SQL_SUCCESS_WITH_INFO);
    }

    #[test]
    fn push_orders_class_02_between_error_and_warning() {
        let sink = DiagSink::new();
        sink.push_record(Severity::Warning, row_record("01004", 1, "warning"));
        sink.push_record(Severity::Error, row_record("02000", 1, "no data"));
        sink.push_record(Severity::Error, row_record("HY000", 1, "error"));
        let records = sink.records();
        assert_eq!(records[0].message, "error");
        assert_eq!(records[0].row_number, 1);
        assert_eq!(records[1].message, "no data");
        assert_eq!(records[1].row_number, 1);
        assert_eq!(records[2].message, "warning");
        assert_eq!(records[2].row_number, 1);
    }

    #[test]
    fn insert_orders_by_row_number_then_rank() {
        let sink = DiagSink::new();
        sink.push_record(Severity::Error, row_record("22003", 2, "row2 error"));
        sink.push_record(Severity::Warning, row_record("01004", 0, "no-row warning"));
        sink.push_record(Severity::Error, row_record("22002", 1, "row1 error"));
        sink.push_record(
            Severity::Warning,
            row_record("01004", -2, "unknown warning"),
        );
        sink.push_record(Severity::Warning, row_record("01004", 2, "row2 warning"));
        sink.push_record(Severity::Error, row_record("02000", 1, "row1 class 02"));
        let records = sink.records();
        let summary: Vec<(String, i64)> = records
            .iter()
            .map(|record| (record.state_str().to_owned(), record.row_number))
            .collect();
        assert_eq!(
            summary,
            vec![
                ("01004".to_owned(), -2),
                ("01004".to_owned(), 0),
                ("22002".to_owned(), 1),
                ("02000".to_owned(), 1),
                ("22003".to_owned(), 2),
                ("01004".to_owned(), 2),
            ]
        );
    }

    #[test]
    fn record_cap_is_configurable_and_clear_resets_it() {
        let sink = DiagSink::new();
        sink.set_record_cap(40);
        for i in 0..20 {
            sink.push(Severity::Error, "HY000", i, format!("first {i}"));
        }
        assert_eq!(sink.len(), 20);
        for i in 0..21 {
            sink.push(Severity::Error, "HY000", 100 + i, format!("more {i}"));
        }
        assert_eq!(sink.len(), 40);
        sink.clear();
        for i in 0..17 {
            sink.push(Severity::Error, "HY000", i, format!("reset {i}"));
        }
        assert_eq!(sink.len(), MAX_RECORDS);
        let fresh = DiagSink::new();
        for i in 0..17 {
            fresh.push(Severity::Error, "HY000", i, format!("default {i}"));
        }
        assert_eq!(fresh.len(), MAX_RECORDS);
    }

    #[test]
    fn raised_cap_evicts_newest_warning_before_errors() {
        let sink = DiagSink::new();
        sink.set_record_cap(32);
        for i in 1..=31 {
            sink.push(Severity::Warning, "01004", 0, format!("warning {i}"));
        }
        sink.push(Severity::Error, "HY000", 0, "the error");
        assert_eq!(sink.len(), 32);
        sink.push(Severity::Error, "HY000", 0, "second error");
        let records = sink.records();
        assert_eq!(records.len(), 32);
        assert_eq!(records[0].message, "the error");
        assert_eq!(records[1].message, "second error");
        assert_eq!(records[2].message, "warning 1");
        assert_eq!(records[31].message, "warning 30");
        assert!(
            records.iter().all(|record| record.message != "warning 31"),
            "the newest warning was evicted"
        );

        sink.clear();
        sink.set_record_cap(32);
        for i in 0..32 {
            sink.push(Severity::Error, "HY000", i, format!("error {i}"));
        }
        sink.push(Severity::Error, "HY000", 99, "new error");
        let records = sink.records();
        assert_eq!(records.len(), 32);
        assert_eq!(records[0].message, "error 1");
        assert_eq!(records[31].message, "new error");
    }

    #[test]
    fn fetch_record_cap_clamps_to_16_and_1024() {
        assert_eq!(MAX_FETCH_RECORDS, 1_024);
        assert_eq!(fetch_record_cap(20, 1), 80);
        assert_eq!(fetch_record_cap(1, 0), 16);
        assert_eq!(fetch_record_cap(10, 3), 80);
        assert_eq!(fetch_record_cap(65_535, 1), 1_024);
        assert_eq!(fetch_record_cap(65_535, 3), 1_024);
        assert_eq!(fetch_record_cap(100, 5), 1_024);
    }

    #[test]
    fn fetch_cap_sink_retains_1024_and_evicts_by_rule() {
        let sink = DiagSink::new();
        sink.clear();
        sink.set_record_cap(MAX_FETCH_RECORDS);
        for i in 1..=1_028 {
            sink.push(Severity::Error, "HY000", 0, format!("error {i}"));
        }
        assert_eq!(sink.len(), 1_024);
        let records = sink.records();
        assert_eq!(records[0].message, "error 5");
        assert_eq!(records[1_023].message, "error 1028");

        sink.clear();
        sink.set_record_cap(MAX_FETCH_RECORDS);
        for i in 1..=1_023 {
            sink.push(Severity::Warning, "01004", 0, format!("warning {i}"));
        }
        sink.push(Severity::Error, "HY000", 0, "error");
        sink.push(Severity::Error, "HY000", 0, "second error");
        assert_eq!(sink.len(), 1_024);
        let records = sink.records();
        assert_eq!(records[0].message, "error");
        assert_eq!(records[1].message, "second error");
        assert_eq!(records[2].message, "warning 1");
        assert_eq!(records[1_023].message, "warning 1022");
        assert!(
            records
                .iter()
                .all(|record| record.message != "warning 1023"),
            "the newest warning was evicted"
        );

        for i in 1..=1_022 {
            sink.push(Severity::Error, "HY000", 0, format!("extra {i}"));
        }
        let records = sink.records();
        assert_eq!(records.len(), 1_024);
        assert!(records.iter().all(|record| record.state_str() == "HY000"));
        assert_eq!(records[0].message, "error");
        assert_eq!(records[1_023].message, "extra 1022");

        sink.push(Severity::Error, "HY000", 0, "fifo error");
        let records = sink.records();
        assert_eq!(records.len(), 1_024);
        assert_eq!(records[0].message, "second error");
        assert_eq!(records[1_023].message, "fifo error");
    }

    #[test]
    fn full_sink_evicts_the_newest_warning_before_errors() {
        let sink = DiagSink::new();
        sink.push(Severity::Warning, "01004", 0, "warning");
        for i in 0..(MAX_RECORDS - 1) {
            sink.push(Severity::Error, "HY000", i as i32, format!("error {i}"));
        }
        assert_eq!(sink.len(), MAX_RECORDS);
        sink.push(Severity::Error, "HY000", 99, "new error");
        let records = sink.records();
        assert_eq!(records.len(), MAX_RECORDS);
        assert!(records.iter().all(|record| record.state_str() == "HY000"));
        assert_eq!(records[0].message, "error 0");
        assert_eq!(records[MAX_RECORDS - 1].message, "new error");
    }

    #[test]
    fn full_sink_of_warnings_keeps_the_latest_records() {
        let sink = DiagSink::new();
        for i in 1..=(MAX_RECORDS + 2) {
            sink.push(Severity::Warning, "01004", 0, format!("warning {i}"));
        }
        let records = sink.records();
        assert_eq!(records.len(), MAX_RECORDS);
        assert_eq!(records[0].message, "warning 1");
        assert_eq!(records[MAX_RECORDS - 2].message, "warning 15");
        assert_eq!(records[MAX_RECORDS - 1].message, "warning 18");
    }

    #[test]
    fn push_does_not_downgrade_an_error() {
        let sink = DiagSink::new();
        sink.push(Severity::Error, "HY000", 0, "failed");
        assert_eq!(sink.last_return_code(), SQL_SUCCESS_WITH_INFO);
        sink.clear();
        sink.set("HY000", 0, "failed");
        sink.push(Severity::Warning, "01000", 0, "warning");
        assert_eq!(sink.last_return_code(), SQL_ERROR);
        assert_eq!(sink.len(), 2);
        sink.push_record(Severity::Error, DiagRecord::new("HY000", 0, "more"));
        assert_eq!(sink.last_return_code(), SQL_ERROR);
        sink.push_reply(
            &[reply_diagnostic(1)],
            DiagRecord::new("HY000", 0, "fallback"),
        );
        assert_eq!(sink.last_return_code(), SQL_ERROR);
    }

    #[test]
    fn record_carries_host_or_sidecar_origin() {
        assert_eq!(DiagRecord::new("HY000", 0, "host").origin, DiagOrigin::Host);
        assert_eq!(
            DiagRecord::from_reply(&reply_diagnostic(1)).origin,
            DiagOrigin::Sidecar
        );
        let sink = DiagSink::new();
        sink.set_reply(&[], DiagRecord::new("HY000", 0, "fallback"), SQL_ERROR);
        assert_eq!(sink.records()[0].origin, DiagOrigin::Sidecar);
        sink.clear();
        sink.push_reply(&[], DiagRecord::new("HY000", 0, "fallback"));
        assert_eq!(sink.records()[0].origin, DiagOrigin::Sidecar);
        sink.set_reply(
            &[reply_diagnostic(2)],
            DiagRecord::new("HY000", 0, "fallback"),
            SQL_ERROR,
        );
        assert_eq!(sink.records()[0].origin, DiagOrigin::Sidecar);
    }

    fn reply_diagnostic(index: usize) -> Diagnostic {
        Diagnostic {
            sql_state: "01000".to_owned(),
            native_error: index as i32,
            message: format!("record {index}"),
            row_number: index as i64,
            column_number: index as i32,
            class_origin: String::new(),
        }
    }

    #[test]
    fn set_reply_uses_the_diagnostics_in_order_and_caps_them() {
        let sink = DiagSink::new();
        let diagnostics: Vec<Diagnostic> = (1..=(MAX_RECORDS + 2)).map(reply_diagnostic).collect();
        sink.set_reply(
            &diagnostics,
            DiagRecord::new("HY000", 0, "fallback"),
            SQL_SUCCESS_WITH_INFO,
        );
        let records = sink.records();
        assert_eq!(records.len(), MAX_RECORDS);
        assert_eq!(records[0].message, "record 1");
        assert_eq!(records[MAX_RECORDS - 1].message, "record 18");
        assert_eq!(records[0].row_number, 1);
        assert_eq!(records[0].column_number, 1);
        assert_eq!(sink.last_return_code(), SQL_SUCCESS_WITH_INFO);
    }

    #[test]
    fn set_reply_falls_back_when_diagnostics_are_empty() {
        let sink = DiagSink::new();
        sink.push(Severity::Warning, "01000", 0, "old");
        sink.set_reply(&[], DiagRecord::new("42000", 7, "fallback"), SQL_ERROR);
        let records = sink.records();
        assert_eq!(records.len(), 1);
        assert_eq!(records[0].state_str(), "42000");
        assert_eq!(records[0].native_error, 7);
        assert_eq!(records[0].message, "fallback");
        assert_eq!(sink.last_return_code(), SQL_ERROR);
    }

    #[test]
    fn push_reply_appends_records_without_clearing() {
        let sink = DiagSink::new();
        sink.push(Severity::Warning, "01000", 0, "first");
        sink.push_reply(
            &[reply_diagnostic(2), reply_diagnostic(3)],
            DiagRecord::new("01000", 0, "fallback"),
        );
        let records = sink.records();
        assert_eq!(records.len(), 3);
        assert_eq!(records[0].message, "first");
        assert_eq!(records[1].message, "record 2");
        assert_eq!(records[2].message, "record 3");
        assert_eq!(sink.last_return_code(), SQL_SUCCESS_WITH_INFO);
    }

    const MESSAGE_LIMIT: usize = 4 * 1024;

    #[test]
    fn oversized_message_is_truncated_to_4_kib() {
        let sink = DiagSink::new();
        sink.set("HY000", 0, "x".repeat(10_000));
        let message = sink.records()[0].message.clone();
        assert!(
            message.len() <= MESSAGE_LIMIT,
            "the diagnostic message is bounded to 4 KiB"
        );
        assert!(message.chars().all(|character| character == 'x'));
    }

    #[test]
    fn truncation_keeps_a_whole_character() {
        let sink = DiagSink::new();
        // 4095 ASCII bytes, then a two-byte character that straddles the limit.
        let message = format!("{}é{}", "a".repeat(4095), "b".repeat(10));
        sink.set("HY000", 0, message);
        let stored = sink.records()[0].message.clone();
        assert!(stored.len() <= MESSAGE_LIMIT);
        assert_eq!(stored, "a".repeat(4095), "the split character is dropped");
    }

    #[test]
    fn control_characters_are_stripped_but_newline_and_tab_survive() {
        let sink = DiagSink::new();
        sink.set("HY000", 0, "a\u{0}b\u{1}c\rd\te\nf\u{7f}g");
        assert_eq!(sink.records()[0].message, "abcd\te\nfg");
    }

    #[test]
    fn a_normal_message_is_unchanged() {
        let sink = DiagSink::new();
        sink.set("HY000", 0, "a normal message");
        assert_eq!(sink.records()[0].message, "a normal message");

        sink.push(
            Severity::Warning,
            "01004",
            0,
            "String data, right truncated",
        );
        assert_eq!(sink.records()[1].message, "String data, right truncated");
    }

    #[test]
    fn reply_diagnostics_are_bounded_and_sanitized() {
        let sink = DiagSink::new();
        let mut diagnostic = reply_diagnostic(1);
        diagnostic.message = format!("{}\u{1}", "y".repeat(10_000));
        sink.set_reply(
            &[diagnostic.clone()],
            DiagRecord::new("HY000", 0, "fallback"),
            SQL_ERROR,
        );
        let stored = sink.records()[0].message.clone();
        assert!(stored.len() <= MESSAGE_LIMIT);
        assert!(stored.chars().all(|character| character == 'y'));

        let sink = DiagSink::new();
        sink.push_reply(&[diagnostic], DiagRecord::new("HY000", 0, "fallback"));
        let stored = sink.records()[0].message.clone();
        assert!(stored.len() <= MESSAGE_LIMIT);
        assert!(stored.chars().all(|character| character == 'y'));
    }

    #[test]
    fn reset_for_row_clears_the_sink_and_applies_its_cap() {
        let sink = DiagSink::new();
        sink.set("HY000", 7, "old");
        assert_eq!(sink.last_return_code(), SQL_ERROR);
        sink.reset_for_row(MAX_RECORDS + 4);
        assert!(sink.is_empty(), "reset_for_row clears the records");
        assert_eq!(sink.last_return_code(), SQL_SUCCESS);

        for index in 1..=(MAX_RECORDS + 6) {
            sink.push(
                Severity::Error,
                "HY000",
                index as i32,
                format!("record {index}"),
            );
        }
        let records = sink.take_records();
        assert_eq!(records.len(), MAX_RECORDS + 4, "the row cap is applied");
        assert_eq!(records[0].message, "record 3");
        assert_eq!(records[MAX_RECORDS + 3].message, "record 22");
        assert!(sink.is_empty(), "take_records drains the sink");
        assert!(sink.take_records().is_empty(), "a drained sink stays empty");

        // The cap never drops below MAX_RECORDS.
        sink.reset_for_row(1);
        for index in 1..=(MAX_RECORDS + 2) {
            sink.push(Severity::Error, "HY000", 0, format!("small {index}"));
        }
        assert_eq!(sink.len(), MAX_RECORDS);
    }

    #[test]
    fn record_returns_one_record_by_index() {
        let sink = DiagSink::new();
        sink.set("HY000", 1, "first");
        sink.push(Severity::Error, "08001", 2, "second");
        assert_eq!(sink.record(0).expect("first").state_str(), "HY000");
        assert_eq!(sink.record(1).expect("second").message, "second");
        assert!(sink.record(2).is_none());
    }
}
