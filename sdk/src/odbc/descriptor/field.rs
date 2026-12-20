use super::*;
/// `SQL_INTERVAL`: the verbose `SQL_DESC_TYPE` interval code. ODBC defines it
/// as 10, the same value as the ODBC 2.x concise `SQL_TIME`. The driver's C
/// type table names neither, so the consistency check handles it locally.
pub(super) const SQL_INTERVAL_TYPE_CODE: SQLSMALLINT = 10;
/// The concise `SQL_DESC_CONCISE_TYPE` a verbose datetime or interval
/// `SQL_DESC_TYPE` derives from its `SQL_DESC_DATETIME_INTERVAL_CODE`.
/// `SQLSetDescRec` receives the verbose type and the code separately. Any other
/// type, or a code the verbose type does not map, keeps the type unchanged.
pub(super) fn concise_type_for_subtype(
    type_code: SQLSMALLINT,
    sub_type: SQLSMALLINT,
) -> SQLSMALLINT {
    match type_code {
        SQL_DATETIME => match sub_type {
            SQL_CODE_DATE => SQL_TYPE_DATE,
            SQL_CODE_TIME => SQL_TYPE_TIME,
            SQL_CODE_TIMESTAMP => SQL_TYPE_TIMESTAMP,
            _ => type_code,
        },
        SQL_INTERVAL_TYPE_CODE => match sub_type {
            1..=13 => SQL_INTERVAL_YEAR + (sub_type - 1),
            _ => type_code,
        },
        _ => type_code,
    }
}
/// Whether a concise type is one of the thirteen SQL interval types.
pub(super) fn is_interval_type(type_code: SQLSMALLINT) -> bool {
    (SQL_INTERVAL_YEAR..=SQL_INTERVAL_MINUTE_TO_SECOND).contains(&type_code)
}
/// Whether a `SQL_DESC_TYPE` value is one of the concise datetime or interval
/// types the reference rejects with HY021: `SQL_TIMESTAMP` (11), the ODBC 3.x
/// date/time/timestamp types (91/92/93), and the thirteen interval types
/// (101..=113). The verbose `SQL_DATETIME` (9) and `SQL_INTERVAL` (10) are not
/// concise datetime/interval values in the `SQL_DESC_TYPE` argument position.
pub(super) fn is_concise_datetime_or_interval_type(type_code: SQLSMALLINT) -> bool {
    matches!(
        type_code,
        SQL_TIMESTAMP | SQL_TYPE_DATE | SQL_TYPE_TIME | SQL_TYPE_TIMESTAMP
    ) || is_interval_type(type_code)
}
/// The verbose `SQL_DESC_TYPE` a concise type reports: the datetime family reads
/// as `SQL_DATETIME` and the interval types read as `SQL_INTERVAL`.
pub(super) fn verbose_type(type_code: SQLSMALLINT) -> SQLSMALLINT {
    if ColumnFamily::of(type_code) == ColumnFamily::DateTime {
        SQL_DATETIME
    } else if is_interval_type(type_code) {
        SQL_INTERVAL_TYPE_CODE
    } else {
        type_code
    }
}
/// The `SQL_DESC_DATETIME_INTERVAL_CODE` a concise datetime or interval type
/// derives: 1/2/3 for date/time/timestamp and 1..13 for the interval types.
/// Every other type derives 0.
pub(super) fn derived_datetime_interval_code(type_code: SQLSMALLINT) -> SQLSMALLINT {
    match type_code {
        SQL_TYPE_DATE | SQL_DATE => SQL_CODE_DATE,
        SQL_TYPE_TIME | SQL_TIME => SQL_CODE_TIME,
        SQL_TYPE_TIMESTAMP | SQL_TIMESTAMP => SQL_CODE_TIMESTAMP,
        type_code if is_interval_type(type_code) => {
            (type_code - SQL_INTERVAL_YEAR + 1) as SQLSMALLINT
        }
        _ => 0,
    }
}
/// How the `SQL_DESC_DATA_PTR` consistency check treats `SQL_DESC_SCALE` for one
/// numeric type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum NumericScale {
    /// An exact integer type: a declared scale must be 0.
    Zero,
    /// A decimal or numeric type: 0..=38 and at most a positive precision.
    Decimal,
    /// An approximate numeric type: the scale is undefined and not checked.
    Unchecked,
}
/// The maximum `SQL_DESC_PRECISION` and the scale rule for a numeric type the
/// consistency check recognizes, or `None` for a nonnumeric type. `SQL_BIT` is
/// not numeric here: a single bit has no precision or scale.
pub(super) fn numeric_consistency_bounds(type_code: SQLSMALLINT) -> Option<(SQLLEN, NumericScale)> {
    let bounds = match type_code {
        SQL_NUMERIC | SQL_DECIMAL => (38, NumericScale::Decimal),
        SQL_TINYINT | SQL_C_STINYINT | SQL_C_UTINYINT => (3, NumericScale::Zero),
        SQL_SMALLINT | SQL_C_SSHORT | SQL_C_USHORT => (5, NumericScale::Zero),
        SQL_INTEGER | SQL_C_SLONG | SQL_C_ULONG => (10, NumericScale::Zero),
        SQL_BIGINT | SQL_C_SBIGINT => (19, NumericScale::Zero),
        SQL_C_UBIGINT => (20, NumericScale::Zero),
        SQL_REAL => (24, NumericScale::Unchecked),
        SQL_FLOAT => (53, NumericScale::Unchecked),
        SQL_DOUBLE => (53, NumericScale::Unchecked),
        _ => return None,
    };
    Some(bounds)
}
/// Whether a concise type carries a seconds field, whose `SQL_DESC_PRECISION`
/// is the fractional-seconds count: the time and timestamp types and the
/// interval types with a `SECOND` component.
pub(super) fn has_seconds_precision(type_code: SQLSMALLINT) -> bool {
    matches!(
        type_code,
        SQL_TYPE_TIME
            | SQL_TIME
            | SQL_TYPE_TIMESTAMP
            | SQL_TIMESTAMP
            | SQL_INTERVAL_SECOND
            | SQL_INTERVAL_DAY_TO_SECOND
            | SQL_INTERVAL_HOUR_TO_SECOND
            | SQL_INTERVAL_MINUTE_TO_SECOND
    )
}
/// Whether `ParameterType` maps `ColumnSize` to the IPD `SQL_DESC_LENGTH`: the
/// character, binary, and concise datetime/interval SQL types.
pub(super) fn ipd_length_is_mapped(type_code: SQLSMALLINT) -> bool {
    matches!(
        ColumnFamily::of(type_code),
        ColumnFamily::NarrowCharacter
            | ColumnFamily::WideCharacter
            | ColumnFamily::Binary
            | ColumnFamily::DateTime
    ) || is_interval_type(type_code)
}
/// Whether `ParameterType` maps `ColumnSize` to the IPD `SQL_DESC_PRECISION`:
/// the exact and approximate numeric types.
pub(super) fn ipd_precision_from_column_size(type_code: SQLSMALLINT) -> bool {
    matches!(
        type_code,
        SQL_DECIMAL | SQL_NUMERIC | SQL_FLOAT | SQL_REAL | SQL_DOUBLE
    )
}
/// Whether `ParameterType` maps `DecimalDigits` to the IPD
/// `SQL_DESC_PRECISION`: the time and timestamp types (both identifier
/// families) and the seconds-bearing interval types.
pub(super) fn ipd_precision_from_decimal_digits(type_code: SQLSMALLINT) -> bool {
    has_seconds_precision(type_code)
}
/// Whether `ParameterType` maps `DecimalDigits` to the IPD `SQL_DESC_SCALE`:
/// `SQL_NUMERIC` and `SQL_DECIMAL`.
pub(super) fn ipd_scale_is_mapped(type_code: SQLSMALLINT) -> bool {
    matches!(type_code, SQL_NUMERIC | SQL_DECIMAL)
}
/// `SQL_NAMED`: the `SQL_DESC_UNNAMED` value that says the field has a name.
/// An IPD record accepts only `SQL_UNNAMED` (1) from an application.
pub(super) const SQL_NAMED: SQLLEN = 0;
/// The ODBC value shape a `SQLSetDescField` field identifier expects.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DescriptorFieldValueKind {
    /// An integer whose value travels in `ValuePtr` itself.
    Integer,
    /// An address stored in `ValuePtr`.
    Pointer,
    /// Text in the buffer `ValuePtr` points at (ANSI bytes or decoded
    /// UTF-16LE).
    Text,
}
/// The value an application wrote through `SQLSetDescField`.
#[derive(Debug, Clone)]
pub enum DescriptorFieldValue {
    Integer(SQLLEN),
    Pointer(usize),
    Text(String),
}
/// Why a `SQLSetDescField` write was rejected, with the SQLSTATE it reports.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DescriptorSetError {
    /// `07009`: a negative record index, record 0 on an APD or IPD, or a
    /// negative `SQL_DESC_COUNT`.
    InvalidIndex,
    /// `HY091`: a read-only ODBC-defined field or a field undefined for the
    /// descriptor.
    ReadOnly,
    /// `HY091`: an unknown field identifier.
    InvalidIdentifier,
    /// `HY016`: any field of an implementation row descriptor other than its
    /// two pointer headers.
    ImplementationRow,
    /// `22001`: an ANSI `SQL_DESC_NAME` write whose explicit `BufferLength`
    /// exceeds `MAX_IDENTIFIER_LEN`.
    StringRightTruncated,
    /// `HY021`: a `SQL_DESC_DATA_PTR` write whose record's declared type or
    /// length is invalid or inconsistent.
    InconsistentData,
    /// `HY092`: an IPD `SQL_DESC_UNNAMED` write of `SQL_NAMED`.
    InvalidAttribute,
    /// `HY092`: a `SQL_DESC_ARRAY_SIZE` write above the host cap
    /// `MAX_ROW_ARRAY_SIZE`; the value was not valid for the field identifier.
    InvalidValue,
}

impl DescriptorSetError {
    pub fn sql_state(self) -> &'static str {
        match self {
            Self::InvalidIndex => "07009",
            Self::ReadOnly | Self::InvalidIdentifier => "HY091",
            Self::ImplementationRow => "HY016",
            Self::StringRightTruncated => "22001",
            Self::InconsistentData => "HY021",
            Self::InvalidAttribute | Self::InvalidValue => "HY092",
        }
    }

    pub fn message(self) -> &'static str {
        match self {
            Self::InvalidIndex => "Invalid descriptor index",
            Self::ReadOnly | Self::InvalidIdentifier => "Invalid descriptor field identifier",
            Self::ImplementationRow => "Cannot modify an implementation row descriptor",
            Self::StringRightTruncated => crate::odbc::diag::STRING_TRUNCATED_MESSAGE,
            Self::InconsistentData => "Inconsistent descriptor information",
            Self::InvalidAttribute => "Invalid attribute/option identifier",
            Self::InvalidValue => "The value was not valid for the field identifier",
        }
    }
}
/// The value shape `SQLSetDescField` expects for a field identifier, or `None`
/// when this driver does not define the identifier for a write.
pub fn set_field_value_kind(field: SQLUSMALLINT) -> Option<DescriptorFieldValueKind> {
    use DescriptorFieldValueKind::{Integer, Pointer, Text};
    Some(match field {
        SQL_DESC_ALLOC_TYPE
        | SQL_DESC_COUNT
        | SQL_DESC_ARRAY_SIZE
        | SQL_DESC_BIND_TYPE
        | SQL_DESC_CONCISE_TYPE
        | SQL_DESC_TYPE
        | SQL_DESC_OCTET_LENGTH
        | SQL_DESC_PRECISION
        | SQL_DESC_SCALE
        | SQL_DESC_NUM_PREC_RADIX
        | SQL_DESC_LENGTH
        | SQL_DESC_DATETIME_INTERVAL_CODE
        | SQL_DESC_PARAMETER_TYPE
        | SQL_DESC_UNNAMED => Integer,
        SQL_DESC_ARRAY_STATUS_PTR
        | SQL_DESC_BIND_OFFSET_PTR
        | SQL_DESC_ROWS_PROCESSED_PTR
        | SQL_DESC_DATA_PTR
        | SQL_DESC_INDICATOR_PTR
        | SQL_DESC_OCTET_LENGTH_PTR => Pointer,
        SQL_DESC_NAME => Text,
        _ => return None,
    })
}
/// Whether `field` is a descriptor header field, whose `RecNumber` is ignored
/// unless it is out of the record range.
pub fn is_header_field(field: SQLUSMALLINT) -> bool {
    matches!(
        field,
        SQL_DESC_ALLOC_TYPE
            | SQL_DESC_COUNT
            | SQL_DESC_ARRAY_SIZE
            | SQL_DESC_ARRAY_STATUS_PTR
            | SQL_DESC_BIND_OFFSET_PTR
            | SQL_DESC_BIND_TYPE
            | SQL_DESC_ROWS_PROCESSED_PTR
    )
}
/// The SQL metadata `SQLDescribeParam` reports for one parameter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ParameterMetadata {
    pub data_type: SQLSMALLINT,
    pub column_size: SQLLEN,
    pub decimal_digits: SQLLEN,
    pub nullable: SQLSMALLINT,
}
/// Narrow a wire `int32` type code to the ODBC `SQLSMALLINT` identifier,
/// clamping rather than wrapping values the descriptor can never hold.
pub(super) fn concise_type(type_code: i32) -> SQLSMALLINT {
    type_code.clamp(SQLSMALLINT::MIN as i32, SQLSMALLINT::MAX as i32) as SQLSMALLINT
}

/// Narrow a descriptor field value to an ODBC `SQLSMALLINT` type identifier,
/// clamping rather than wrapping.
pub(super) fn narrow_type_code(value: SQLLEN) -> SQLSMALLINT {
    value.clamp(
        SQLLEN::from(SQLSMALLINT::MIN),
        SQLLEN::from(SQLSMALLINT::MAX),
    ) as SQLSMALLINT
}

pub(super) fn column_size(column: &Column) -> SQLLEN {
    SQLLEN::try_from(column.column_size).unwrap_or(SQLLEN::MAX)
}

/// The byte size of a fixed-size ODBC SQL type, or `None` for the
/// variable-length character, binary, numeric, and interval types. The sizes
/// are the C-struct sizes the reference names for the corresponding C types.
pub(super) fn fixed_sql_type_size(sql_type: SQLSMALLINT) -> Option<SQLLEN> {
    let size = match sql_type {
        SQL_BIT | SQL_TINYINT => 1,
        SQL_SMALLINT => 2,
        SQL_INTEGER | SQL_REAL => 4,
        SQL_BIGINT | SQL_FLOAT | SQL_DOUBLE => 8,
        SQL_DATE | SQL_TIME | SQL_TYPE_DATE | SQL_TYPE_TIME => 6,
        SQL_TIMESTAMP | SQL_TYPE_TIMESTAMP => 16,
        _ => return None,
    };
    Some(size)
}

pub(super) fn decimal_digits(column: &Column) -> SQLLEN {
    SQLLEN::try_from(column.decimal_digits)
        .unwrap_or(SQLLEN::MAX)
        .max(0)
}

/// The display length of a datetime value, including its fractional seconds.
pub(super) fn datetime_length(type_code: SQLSMALLINT, decimal_digits: SQLLEN) -> SQLLEN {
    match type_code {
        SQL_TYPE_DATE | SQL_DATE => 10,
        SQL_TYPE_TIME | SQL_TIME => 8 + fractional_extra(decimal_digits),
        // `YYYY-MM-DD HH:MM:SS` plus the fractional part.
        _ => 20 + decimal_digits,
    }
}

/// The digits a fractional second adds to a display length, including the
/// decimal point.
pub(super) fn fractional_extra(decimal_digits: SQLLEN) -> SQLLEN {
    if decimal_digits > 0 {
        decimal_digits + 1
    } else {
        0
    }
}

/// The driver's type name for a concise SQL type. Types the wire cannot carry
/// today report an empty name, the reference's "not applicable" value.
pub(super) fn type_name(type_code: SQLSMALLINT) -> &'static str {
    match type_code {
        SQL_CHAR => "char",
        SQL_VARCHAR | SQL_LONGVARCHAR => "varchar",
        SQL_WCHAR => "nchar",
        SQL_WVARCHAR | SQL_WLONGVARCHAR => "nvarchar",
        SQL_NUMERIC => "numeric",
        SQL_DECIMAL => "decimal",
        SQL_INTEGER => "int",
        SQL_SMALLINT => "smallint",
        SQL_TINYINT => "tinyint",
        SQL_BIGINT => "bigint",
        SQL_FLOAT => "float",
        SQL_REAL => "real",
        SQL_DOUBLE => "double",
        SQL_BIT => "bit",
        SQL_TYPE_DATE | SQL_DATE => "date",
        SQL_TYPE_TIME | SQL_TIME => "time",
        SQL_TYPE_TIMESTAMP | SQL_TIMESTAMP => "datetime",
        SQL_BINARY => "binary",
        SQL_VARBINARY | SQL_LONGVARBINARY => "varbinary",
        _ => "",
    }
}

pub(super) fn literal_prefix(family: ColumnFamily) -> &'static str {
    match family {
        ColumnFamily::NarrowCharacter => "'",
        ColumnFamily::WideCharacter => "N'",
        ColumnFamily::DateTime => "'",
        _ => "",
    }
}

pub(super) fn literal_suffix(family: ColumnFamily) -> &'static str {
    match family {
        ColumnFamily::NarrowCharacter | ColumnFamily::WideCharacter | ColumnFamily::DateTime => "'",
        _ => "",
    }
}
