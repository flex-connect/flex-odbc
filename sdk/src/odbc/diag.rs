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

/// Length of an ODBC SQLSTATE in bytes (`"HY000"`).
pub const SQL_STATE_LEN: usize = 5;

/// The standard message for a right-truncated character value.
pub const STRING_TRUNCATED_MESSAGE: &str = "String data, right truncated";

/// The standard message for an invalid string or buffer length.
pub const INVALID_LENGTH_MESSAGE: &str = "Invalid string or buffer length";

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

/// A five-byte SQLSTATE value accepted by the diagnostic sink.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StateCode([u8; SQL_STATE_LEN]);

impl StateCode {
    /// The stored SQLSTATE as a string, without trailing NUL padding.
    pub fn as_str(&self) -> &str {
        std::str::from_utf8(&self.0)
            .unwrap_or("HY000")
            .trim_end_matches('\0')
    }
}

impl From<SqlState> for StateCode {
    fn from(state: SqlState) -> Self {
        Self(state_bytes(state.as_str()))
    }
}

impl From<&str> for StateCode {
    fn from(state: &str) -> Self {
        Self(state_bytes(state))
    }
}

impl From<String> for StateCode {
    fn from(state: String) -> Self {
        Self(state_bytes(&state))
    }
}

impl From<&String> for StateCode {
    fn from(state: &String) -> Self {
        Self(state_bytes(state))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiagRecord {
    /// Five bytes, not NUL-terminated in storage; use [`Self::state_str`].
    pub sql_state: [u8; SQL_STATE_LEN],
    pub native_error: i32,
    pub message: String,
    /// `SQL_DIAG_ROW_NUMBER`; 0 when the record is not row-associated.
    pub row_number: i64,
    /// `SQL_DIAG_COLUMN_NUMBER`; 0 when the record is not column-associated.
    pub column_number: i32,
    /// `SQL_DIAG_CLASS_ORIGIN`; `None` means the host derives it.
    pub class_origin: Option<String>,
}

impl DiagRecord {
    /// A record with no row, column, or class-origin association.
    pub fn new(
        sql_state: impl Into<StateCode>,
        native_error: i32,
        message: impl Into<String>,
    ) -> Self {
        Self {
            sql_state: sql_state.into().0,
            native_error,
            message: message.into(),
            row_number: 0,
            column_number: 0,
            class_origin: None,
        }
    }

    /// Convert one reply diagnostic; an empty `class_origin` stays absent.
    pub fn from_reply(diagnostic: &Diagnostic) -> Self {
        Self {
            sql_state: state_bytes(&diagnostic.sql_state),
            native_error: diagnostic.native_error,
            message: diagnostic.message.clone(),
            row_number: diagnostic.row_number,
            column_number: diagnostic.column_number,
            class_origin: if diagnostic.class_origin.is_empty() {
                None
            } else {
                Some(diagnostic.class_origin.clone())
            },
        }
    }

    pub fn state_str(&self) -> &str {
        std::str::from_utf8(&self.sql_state)
            .unwrap_or("HY000")
            .trim_end_matches('\0')
    }
}

/// Records and the return code of the operation that produced them.
struct DiagState {
    records: VecDeque<DiagRecord>,
    last_return_code: SQLRETURN,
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
        push_bounded(
            &mut state.records,
            DiagRecord::new(sql_state, native_error, message),
        );
        state.last_return_code = SQL_ERROR;
    }

    /// Replace all records with `records` in order and record `return_code` as
    /// the operation's outcome.
    pub fn set_records(&self, records: Vec<DiagRecord>, return_code: SQLRETURN) {
        let mut state = self.lock();
        state.records.clear();
        for record in records {
            push_bounded(&mut state.records, record);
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
        push_bounded(
            &mut state.records,
            DiagRecord::new(sql_state, native_error, message),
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
        self.set(
            state,
            0,
            format!("Sidecar communication failed{context}: {error}"),
        );
    }

    /// Append the standard right-truncation warning (`01004`).
    pub fn truncated(&self) {
        self.push(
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
    pub fn push_reply(&self, diagnostics: &[Diagnostic], fallback: DiagRecord) {
        let mut state = self.lock();
        if diagnostics.is_empty() {
            push_bounded(&mut state.records, fallback);
        } else {
            for diagnostic in diagnostics {
                push_bounded(&mut state.records, DiagRecord::from_reply(diagnostic));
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
        fallback: DiagRecord,
        return_code: SQLRETURN,
    ) {
        let mut state = self.lock();
        state.records.clear();
        if diagnostics.is_empty() {
            push_bounded(&mut state.records, fallback);
        } else {
            for diagnostic in diagnostics {
                push_bounded(&mut state.records, DiagRecord::from_reply(diagnostic));
            }
        }
        state.last_return_code = return_code;
    }

    /// Append a record, evicting the oldest when the sink is full.
    ///
    /// A record appended after an operation failed does not downgrade the
    /// operation's `SQL_ERROR` to `SQL_SUCCESS_WITH_INFO`.
    pub fn push(
        &self,
        sql_state: impl Into<StateCode>,
        native_error: i32,
        message: impl Into<String>,
    ) {
        let mut state = self.lock();
        push_bounded(
            &mut state.records,
            DiagRecord::new(sql_state, native_error, message),
        );
        if state.last_return_code != SQL_ERROR {
            state.last_return_code = SQL_SUCCESS_WITH_INFO;
        }
    }

    /// Append a prepared record, evicting the oldest when the sink is full.
    ///
    /// A record appended after an operation failed does not downgrade the
    /// operation's `SQL_ERROR` to `SQL_SUCCESS_WITH_INFO`.
    pub fn push_record(&self, record: DiagRecord) {
        let mut state = self.lock();
        push_bounded(&mut state.records, record);
        if state.last_return_code != SQL_ERROR {
            state.last_return_code = SQL_SUCCESS_WITH_INFO;
        }
    }

    /// Associate every unassociated record with `row_number` (the original
    /// parameter-set number) and `SQL_COLUMN_NUMBER_UNKNOWN`, as
    /// `SQLMoreResults` does for an error batch item (ADR 0029).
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

/// Append one record, evicting the oldest when the list is full.
///
/// The message is bounded and sanitized here so every entry point (`set`,
/// `set_warning`, `push`, `set_reply`, and `push_reply`) stores the same shape.
fn push_bounded(records: &mut VecDeque<DiagRecord>, mut record: DiagRecord) {
    record.message = bound_diagnostic_message(&record.message);
    if records.len() == MAX_RECORDS {
        records.pop_front();
    }
    records.push_back(record);
}

/// Normalise a SQLSTATE to exactly five bytes, padding with NUL and truncating
/// anything longer.
pub fn state_bytes(sql_state: &str) -> [u8; SQL_STATE_LEN] {
    let bytes = sql_state.as_bytes();
    let mut out = [0u8; SQL_STATE_LEN];
    let n = bytes.len().min(SQL_STATE_LEN);
    out[..n].copy_from_slice(&bytes[..n]);
    out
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

    #[test]
    fn state_is_padded_and_truncated() {
        assert_eq!(state_bytes("HY"), [b'H', b'Y', 0, 0, 0]);
        assert_eq!(state_bytes("HY000"), [b'H', b'Y', b'0', b'0', b'0']);
        assert_eq!(state_bytes("0123456789"), [b'0', b'1', b'2', b'3', b'4']);
    }

    #[test]
    fn set_replaces_and_push_appends() {
        let sink = DiagSink::new();
        sink.set("HY000", 1, "first");
        assert_eq!(sink.records().len(), 1);
        sink.push("08001", 2, "second");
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
        sink.push("HY000", 1, "first");
        sink.push("08001", 2, "second");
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
            sink.push("HY000", i as i32, format!("message {i}"));
        }
        assert_eq!(sink.len(), MAX_RECORDS);
        assert_eq!(sink.records()[0].message, "message 5");
    }

    #[test]
    fn last_return_code_follows_the_operation() {
        let sink = DiagSink::new();
        assert_eq!(sink.last_return_code(), SQL_SUCCESS);
        sink.push("01004", 0, "String data, right truncated");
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

    #[test]
    fn push_does_not_downgrade_an_error() {
        let sink = DiagSink::new();
        sink.set("HY000", 0, "failed");
        sink.push("01000", 0, "warning");
        assert_eq!(sink.last_return_code(), SQL_ERROR);
        assert_eq!(sink.len(), 2);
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
        assert_eq!(records[0].message, "record 3");
        assert_eq!(records[MAX_RECORDS - 1].message, "record 18");
        assert_eq!(records[0].row_number, 3);
        assert_eq!(records[0].column_number, 3);
        assert_eq!(sink.last_return_code(), SQL_SUCCESS_WITH_INFO);
    }

    #[test]
    fn set_reply_falls_back_when_diagnostics_are_empty() {
        let sink = DiagSink::new();
        sink.push("01000", 0, "old");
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
        sink.push("01000", 0, "first");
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

        sink.push("01004", 0, "String data, right truncated");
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
    fn record_returns_one_record_by_index() {
        let sink = DiagSink::new();
        sink.set("HY000", 1, "first");
        sink.push("08001", 2, "second");
        assert_eq!(sink.record(0).expect("first").state_str(), "HY000");
        assert_eq!(sink.record(1).expect("second").message, "second");
        assert!(sink.record(2).is_none());
    }
}
