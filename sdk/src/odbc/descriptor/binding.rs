use super::*;
/// One application-buffer binding on the ARD. The application's addresses are
/// stored as `usize` so the descriptor stays `Send + Sync`; they are converted
/// back to pointers only where the bound buffers are written.
///
/// These are the record fields `SQLGetDescField`/`SQLSetDescField` will expose:
/// `SQL_DESC_DATA_PTR`, `SQL_DESC_INDICATOR_PTR`, `SQL_DESC_OCTET_LENGTH_PTR`,
/// and the bound `SQL_DESC_CONCISE_TYPE`/`SQL_DESC_OCTET_LENGTH`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ColumnBinding {
    /// The C target type the application requested for `SQLFetch`.
    pub target_type: SQLSMALLINT,
    /// The application data buffer address. Zero for an indicator-only binding
    /// (a null `TargetValuePtr` with a non-zero indicator/octet-length
    /// pointer); an unbound column has no `ColumnBinding` at all.
    pub target_value: usize,
    /// `BufferLength` in bytes; ignored for fixed-size targets.
    pub buffer_length: SQLLEN,
    /// The `StrLen_or_IndPtr` address, or zero when the application supplied
    /// no indicator pointer.
    pub indicator: usize,
    /// The `SQL_DESC_OCTET_LENGTH_PTR` address. `SQLBindCol` sets it to the
    /// same address as the indicator; a later descriptor write may separate
    /// them. Zero falls back to the indicator cell.
    pub octet_length: usize,
}

impl ColumnBinding {
    /// Whether this is an indicator-only binding: the application unbound the
    /// data buffer but kept the length/indicator binding. The fetch writes the
    /// converted length or `SQL_NULL_DATA` to the indicator cells and no data
    /// buffer.
    pub fn is_indicator_only(&self) -> bool {
        self.target_value == 0
    }
}

/// One application-buffer binding on the APD (`SQLBindParameter`). It keeps the
/// input buffer and its length, the output buffer the driver may fill, the
/// parameter's C and SQL types, and the descriptor fields the reference assigns
/// from the call's arguments. The addresses are `usize` so the descriptor stays
/// `Send + Sync`; they are converted back only where the buffers are read or
/// written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ParameterBinding {
    /// `SQL_DESC_CONCISE_TYPE` of the APD record (`ValueType`).
    pub value_type: SQLSMALLINT,
    /// `SQL_DESC_CONCISE_TYPE` of the IPD record (`ParameterType`).
    pub parameter_type: SQLSMALLINT,
    /// `SQL_DESC_PARAMETER_TYPE`: `SQL_PARAM_INPUT`, `OUTPUT`, or
    /// `INPUT_OUTPUT`.
    pub parameter_kind: SQLSMALLINT,
    /// The input/output buffer (`ParameterValuePtr`).
    pub value: usize,
    /// `BufferLength` (the C buffer's capacity).
    pub buffer_length: SQLLEN,
    /// The input length / output indicator pointer (`StrLen_or_IndPtr`).
    pub indicator: usize,
    /// `ColumnSize`: the SQL column size / precision.
    pub column_size: SQLLEN,
    /// `DecimalDigits`: the scale.
    pub decimal_digits: SQLLEN,
    /// The APD's effective `SQL_DESC_PRECISION`: the source precision of a
    /// `SQL_C_NUMERIC` input value (default
    /// [`NUMERIC_SOURCE_PRECISION_DEFAULT`] when unset).
    pub source_precision: SQLLEN,
    /// The APD's `SQL_DESC_SCALE`: the source scale of a `SQL_C_NUMERIC` input
    /// value (default 0).
    pub source_scale: SQLLEN,
}
/// The SQL type families the descriptor-field derivation distinguishes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ColumnFamily {
    NarrowCharacter,
    WideCharacter,
    ExactNumeric,
    ApproximateNumeric,
    Bit,
    DateTime,
    Binary,
    Other,
}

impl ColumnFamily {
    pub(super) fn of(type_code: SQLSMALLINT) -> Self {
        match type_code {
            SQL_CHAR | SQL_VARCHAR | SQL_LONGVARCHAR => Self::NarrowCharacter,
            SQL_WCHAR | SQL_WVARCHAR | SQL_WLONGVARCHAR => Self::WideCharacter,
            SQL_NUMERIC | SQL_DECIMAL | SQL_INTEGER | SQL_SMALLINT | SQL_TINYINT | SQL_BIGINT => {
                Self::ExactNumeric
            }
            SQL_FLOAT | SQL_REAL | SQL_DOUBLE => Self::ApproximateNumeric,
            SQL_BIT => Self::Bit,
            SQL_TYPE_DATE | SQL_TYPE_TIME | SQL_TYPE_TIMESTAMP | SQL_DATE | SQL_TIME
            | SQL_TIMESTAMP => Self::DateTime,
            SQL_BINARY | SQL_VARBINARY | SQL_LONGVARBINARY => Self::Binary,
            _ => Self::Other,
        }
    }

    pub(super) fn is_character(self) -> bool {
        matches!(self, Self::NarrowCharacter | Self::WideCharacter)
    }
}
