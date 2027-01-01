//! Application-buffer binding types and address arithmetic shared by
//! descriptors, conversion, and result-set writes.

use crate::odbc::sql_types::{
    CType, SQL_BIGINT, SQL_BINARY, SQL_BIT, SQL_CHAR, SQL_DATE, SQL_DECIMAL, SQL_DOUBLE, SQL_FLOAT,
    SQL_INTEGER, SQL_LONGVARBINARY, SQL_LONGVARCHAR, SQL_NUMERIC, SQL_REAL, SQL_SMALLINT, SQL_TIME,
    SQL_TIMESTAMP, SQL_TINYINT, SQL_TYPE_DATE, SQL_TYPE_TIME, SQL_TYPE_TIMESTAMP, SQL_VARBINARY,
    SQL_VARCHAR, SQL_WCHAR, SQL_WLONGVARCHAR, SQL_WVARCHAR,
};
use crate::odbc_types::{SQLLEN, SQLSMALLINT};

/// The driver-defined default `SQL_DESC_PRECISION` of a `SQL_C_NUMERIC`
/// source value: the `SQL_NUMERIC_STRUCT` maximum. The C API's unset value is
/// 0; the reference makes the actual default driver-defined.
pub const NUMERIC_SOURCE_PRECISION_DEFAULT: SQLLEN = 38;

/// The width the host writes through `SQL_DESC_ROWS_PROCESSED_PTR` (ADR 0029 decision 1).
///
/// The statement attribute `SQL_ATTR_PARAMS_PROCESSED_PTR` is `SQLULEN *` and
/// the IRD `SQL_ATTR_ROWS_FETCHED_PTR` is `SQLULEN *`; the `SQLSetDescField`
/// prose types the IPD field as `SQLUINTEGER *`. The IPD header stores the
/// width tag so the host writes the width the application selected.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RowsProcessedWidth {
    Ulen,
    Uinteger,
}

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
pub(crate) enum ColumnFamily {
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
    pub(crate) fn of(type_code: SQLSMALLINT) -> Self {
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

    pub(crate) fn is_character(self) -> bool {
        matches!(self, Self::NarrowCharacter | Self::WideCharacter)
    }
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
pub(crate) fn is_variable_c_type(target_type: SQLSMALLINT) -> bool {
    matches!(
        target_type,
        crate::odbc::sql_types::SQL_C_CHAR
            | crate::odbc::sql_types::SQL_C_WCHAR
            | crate::odbc::sql_types::SQL_C_BINARY
    )
}
