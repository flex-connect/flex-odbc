//! Materializing `SQLBindParameter` input values for execute requests.
//!
//! The application binds a C type and an SQL type; the wire carries the
//! SQL-typed value (ADR 0004). This module reads each bound application buffer,
//! converts it to the binding's SQL type family, and returns one proto
//! `Parameter` per bound number. A NULL binding becomes a NULL `Cell`; an
//! unbound number is omitted from the request.
//!
//! Character C data (`SQL_C_CHAR`/`SQL_C_WCHAR`) converts to the exact-numeric,
//! timestamp, binary, and interval SQL targets (the interval literal grammar
//! produces the target literal text with `22015`/`22018`), and this module also
//! implements the date/time targets from character and temporal C sources,
//! approximate-to-exact numeric, binary values, the `SQL_C_NUMERIC`
//! `SQL_NUMERIC_STRUCT` source for every pair its C-to-SQL table defines, and
//! the `SQL_C_GUID` `SQLGUID` source for the six character targets and
//! `SQL_GUID`. The interval C sources (`SQL_C_INTERVAL_*`) decode the 28-byte
//! `SQL_INTERVAL_STRUCT` and convert to the character, single-field exact
//! numeric, and same-class interval targets. `SQL_C_DEFAULT` resolves to the
//! bound SQL type's default C type before classification, for input,
//! input/output, and output write-back. The C source family selects the
//! governing C-to-SQL table: an undefined pair is `07006` and a
//! defined-but-deferred pair is `HYC00`, both before any value or length state.

use std::collections::BTreeMap;
use std::time::{SystemTime, UNIX_EPOCH};

use flex_odbc_proto::{OutputParameter, Parameter};

use super::ConvertError;
use super::guid;
use super::interval::interval_type;
use super::types::{
    SQL_BIGINT, SQL_BINARY, SQL_BIT, SQL_C_BINARY, SQL_C_BIT, SQL_C_CHAR, SQL_C_DATE,
    SQL_C_DEFAULT, SQL_C_DOUBLE, SQL_C_FLOAT, SQL_C_GUID, SQL_C_LONG, SQL_C_NUMERIC, SQL_C_SBIGINT,
    SQL_C_SHORT, SQL_C_SLONG, SQL_C_SSHORT, SQL_C_STINYINT, SQL_C_TIME, SQL_C_TIMESTAMP,
    SQL_C_TINYINT, SQL_C_TYPE_DATE, SQL_C_TYPE_TIME, SQL_C_TYPE_TIMESTAMP, SQL_C_UBIGINT,
    SQL_C_ULONG, SQL_C_USHORT, SQL_C_UTINYINT, SQL_C_WCHAR, SQL_CHAR, SQL_DATE, SQL_DECIMAL,
    SQL_DOUBLE, SQL_FLOAT, SQL_GUID, SQL_INTEGER, SQL_LONGVARBINARY, SQL_LONGVARCHAR, SQL_NUMERIC,
    SQL_REAL, SQL_SMALLINT, SQL_TIME, SQL_TIMESTAMP, SQL_TINYINT, SQL_TYPE_DATE, SQL_TYPE_TIME,
    SQL_TYPE_TIMESTAMP, SQL_VARBINARY, SQL_VARCHAR, SQL_WCHAR, SQL_WLONGVARCHAR, SQL_WVARCHAR,
    SqlType,
};
use super::value::{integer_in_range, valid_date, valid_time, valid_timestamp};
use crate::ipc::grpc::MAX_MESSAGE_SIZE;
use crate::odbc::descriptor::{ColumnBinding, ParameterBinding};
use crate::odbc::domain::{
    Cell, Column, DateValue, DecimalValue, TimeValue, TimestampValue, Value, ValueKind,
};
use crate::odbc::{
    SQL_DATA_AT_EXEC, SQL_DEFAULT_PARAM, SQL_LEN_DATA_AT_EXEC_OFFSET, SQL_NTS, SQL_NULL_DATA,
    SQL_PARAM_INPUT, SQL_PARAM_INPUT_OUTPUT, SQL_PARAM_INPUT_OUTPUT_STREAM, SQL_PARAM_OUTPUT,
    SQL_PARAM_OUTPUT_STREAM, SQLLEN, SQLSMALLINT,
};
use crate::platform::{decode_ansi, encode_ansi, is_ansi_lead_byte};

mod array;
mod binary;
mod character;
mod interval;
mod numeric;

pub use array::*;
pub use binary::*;
pub(super) use character::current_date;
pub use character::*;
use interval::*;
use numeric::*;

/// Upper bound for one parameter's character data, matching the other
/// application-string reads.
pub(crate) const MAX_PARAMETER_BYTES: usize = 1 << 20;

/// Cap on a parsed numeric-literal exponent magnitude. It must exceed
/// [`MAX_PARAMETER_BYTES`] so a mantissa of up to that many digits is never
/// clamped into a plausible value: a larger positive exponent is outside the
/// representable domain and a larger negative exponent loses fractional digits.
/// The cap also keeps the following arithmetic far from overflow.
const MAX_NUMERIC_EXPONENT: i128 = 1 << 21;

/// Encoded overhead of one `repeated Parameter` entry: its field tag plus the
/// length prefix, at the widest varint.
const PARAMETER_FIELD_OVERHEAD: usize = 1 + 5;

/// The ODBC `SQL_TIMESTAMP_STRUCT` layout (`um/sqltypes.h`).
#[repr(C)]
#[derive(Clone, Copy)]
struct TimestampStruct {
    year: i16,
    month: u16,
    day: u16,
    hour: u16,
    minute: u16,
    second: u16,
    fraction: u32,
}

/// The ODBC `DATE_STRUCT` layout: 6 bytes.
#[repr(C)]
#[derive(Clone, Copy)]
struct DateStruct {
    year: i16,
    month: u16,
    day: u16,
}

/// The ODBC `TIME_STRUCT` layout: 6 bytes.
#[repr(C)]
#[derive(Clone, Copy)]
struct TimeStruct {
    hour: u16,
    minute: u16,
    second: u16,
}

/// The byte length of the C `SQL_NUMERIC_STRUCT`: precision, scale, sign, and
/// the 16-byte `SQL_MAX_NUMERIC_LEN` magnitude.
const NUMERIC_STRUCT_LEN: usize = 19;

/// The maximum `SQL_NUMERIC_STRUCT` scale (`SQL_DESC_SCALE` range).
const NUMERIC_MAX_SCALE: i32 = 38;

/// A raw `SQL_C_NUMERIC` value: the 19-byte `SQL_NUMERIC_STRUCT` and the APD
/// source scale. The family check precedes its value states, so the struct is
/// decoded only after the pair is known to be defined and implemented.
#[derive(Clone, Copy, Debug)]
struct NumericInput {
    bytes: [u8; NUMERIC_STRUCT_LEN],
    source_scale: SQLLEN,
}

/// A decoded `SQL_C_NUMERIC` value: a signed unscaled magnitude and the source
/// scale from the APD. The value is `unscaled / 10^scale`.
#[derive(Clone, Copy, Debug)]
struct DecodedNumeric {
    unscaled: i128,
    scale: i32,
}

/// One exact-decimal target value before it is widened to the wire form. The
/// unscaled integer stays `i128` so DECIMAL(38) survives; the wire encoder
/// chooses `unscaled_be` or the `i64` fallback from the negotiated capability.
#[derive(Clone, Copy, Debug)]
struct DecimalOutput {
    unscaled: i128,
    scale: i32,
}

impl DecimalOutput {
    /// The proto form. A value that fits `i64` keeps the legacy `unscaled`
    /// field and leaves `unscaled_be` empty; a wider value carries the minimal
    /// `unscaled_be` and a zero `unscaled` placeholder, so a sidecar without the
    /// capability sees an out-of-range value rather than a truncated one.
    fn to_wire(self) -> DecimalValue {
        match i64::try_from(self.unscaled) {
            Ok(unscaled) => DecimalValue {
                unscaled,
                scale: self.scale,
                unscaled_be: Vec::new(),
            },
            Err(_) => DecimalValue {
                unscaled: 0,
                scale: self.scale,
                unscaled_be: super::decimal::encode_unscaled_be(self.unscaled),
            },
        }
    }
}

/// The byte length of the C `SQL_INTERVAL_STRUCT`.
const INTERVAL_STRUCT_LEN: usize = 28;

/// A decoded `SQL_C_INTERVAL_*` value. The governing C `ValueType` decides the
/// class, the fields, and the leading slot; the structure's own `interval_type`
/// field is ignored (C Interval Structure page). The five slots are the union's
/// semantic slots: year/day, month/hour, minute, second, and nanoseconds.
#[derive(Clone, Copy, Debug)]
struct IntervalInput {
    value_type: SQLSMALLINT,
    /// `SQL_FALSE` (0) is positive; any other value is negative. The slot
    /// magnitudes stay unsigned.
    sign: i16,
    slots: [u32; 5],
}

/// The two interval classes. A C source reaches only its own class's SQL
/// interval targets.
#[derive(Clone, Copy, PartialEq, Eq)]
enum IntervalClass {
    YearMonth,
    DayTime,
}

/// One semantic interval field.
#[derive(Clone, Copy, PartialEq, Eq)]
enum IntervalField {
    Year,
    Month,
    Day,
    Hour,
    Minute,
    Second,
}

/// One C buffer read from the application, before SQL-type conversion.
enum InputValue {
    Integer(i64),
    Unsigned(u64),
    Double(f64),
    Bit(bool),
    Text(String),
    Date(DateValue),
    Time(TimeValue),
    Timestamp(TimestampValue),
    Binary(Vec<u8>),
    Numeric(NumericInput),
    /// A `SQL_C_INTERVAL_*` value decoded from the 28-byte
    /// `SQL_INTERVAL_STRUCT`.
    Interval(IntervalInput),
    /// A `SQL_C_GUID` value in canonical wire byte order (the `SQLGUID`
    /// struct's leading fields reordered big-endian).
    Guid([u8; 16]),
}

/// The C source family that selects the governing C-to-SQL conversion table.
#[derive(Clone, Copy, PartialEq, Eq)]
enum SourceFamily {
    Character,
    ExactNumeric,
    Approximate,
    Bit,
    Numeric,
    Guid,
    Binary,
    Date,
    Time,
    Timestamp,
    Interval,
    Default,
}

/// The SQL target family a conversion row belongs to.
#[derive(Clone, Copy, PartialEq, Eq)]
enum TargetFamily {
    Character,
    ExactNumeric,
    Approximate,
    Bit,
    Binary,
    Date,
    Time,
    Timestamp,
    Interval,
    Guid,
    Unknown,
}

fn source_family(value_type: SQLSMALLINT) -> SourceFamily {
    match value_type {
        SQL_C_CHAR | SQL_C_WCHAR => SourceFamily::Character,
        SQL_C_STINYINT | SQL_C_UTINYINT | SQL_C_SSHORT | SQL_C_USHORT | SQL_C_SLONG
        | SQL_C_ULONG | SQL_C_SBIGINT | SQL_C_UBIGINT | SQL_C_TINYINT | SQL_C_SHORT
        | SQL_C_LONG => SourceFamily::ExactNumeric,
        SQL_C_FLOAT | SQL_C_DOUBLE => SourceFamily::Approximate,
        SQL_C_BIT => SourceFamily::Bit,
        SQL_C_NUMERIC => SourceFamily::Numeric,
        SQL_C_GUID => SourceFamily::Guid,
        SQL_C_BINARY => SourceFamily::Binary,
        SQL_C_TYPE_DATE | SQL_C_DATE => SourceFamily::Date,
        SQL_C_TYPE_TIME | SQL_C_TIME => SourceFamily::Time,
        SQL_C_TYPE_TIMESTAMP | SQL_C_TIMESTAMP => SourceFamily::Timestamp,
        // The ODBC 3 interval C identifiers are the 101..=113 block.
        101..=113 => SourceFamily::Interval,
        // `SQL_C_DEFAULT` and any identifier the bind gate let through are
        // known-but-deferred: `HYC00`.
        _ => SourceFamily::Default,
    }
}

fn target_family(sql_type: SQLSMALLINT) -> TargetFamily {
    match sql_type {
        SQL_CHAR | SQL_VARCHAR | SQL_LONGVARCHAR | SQL_WCHAR | SQL_WVARCHAR | SQL_WLONGVARCHAR => {
            TargetFamily::Character
        }
        SQL_DECIMAL | SQL_NUMERIC | SQL_TINYINT | SQL_SMALLINT | SQL_INTEGER | SQL_BIGINT => {
            TargetFamily::ExactNumeric
        }
        SQL_REAL | SQL_FLOAT | SQL_DOUBLE => TargetFamily::Approximate,
        SQL_BIT => TargetFamily::Bit,
        SQL_BINARY | SQL_VARBINARY | SQL_LONGVARBINARY => TargetFamily::Binary,
        SQL_TYPE_DATE | SQL_DATE => TargetFamily::Date,
        SQL_TYPE_TIME | SQL_TIME => TargetFamily::Time,
        SQL_TYPE_TIMESTAMP | SQL_TIMESTAMP => TargetFamily::Timestamp,
        // The ODBC SQL interval identifiers are the 101..=113 block.
        101..=113 => TargetFamily::Interval,
        SQL_GUID => TargetFamily::Guid,
        _ => TargetFamily::Unknown,
    }
}

/// Whether the governing C source table lists the target SQL type.
fn pair_is_defined(source: SourceFamily, target: TargetFamily) -> bool {
    match source {
        SourceFamily::Character => matches!(
            target,
            TargetFamily::Character
                | TargetFamily::ExactNumeric
                | TargetFamily::Approximate
                | TargetFamily::Bit
                | TargetFamily::Binary
                | TargetFamily::Date
                | TargetFamily::Time
                | TargetFamily::Timestamp
                | TargetFamily::Interval
        ),
        // An exact numeric source reaches an interval target only when the
        // interval is a single field (footnote [a]); the caller applies that
        // boundary before this predicate.
        SourceFamily::ExactNumeric => matches!(
            target,
            TargetFamily::Character
                | TargetFamily::ExactNumeric
                | TargetFamily::Approximate
                | TargetFamily::Bit
        ),
        // The C to SQL: Bit table lists only cut (the integral targets), not the
        // SQL interval types.
        SourceFamily::Bit => matches!(
            target,
            TargetFamily::Character
                | TargetFamily::ExactNumeric
                | TargetFamily::Approximate
                | TargetFamily::Bit
        ),
        SourceFamily::Approximate => matches!(
            target,
            TargetFamily::Character
                | TargetFamily::ExactNumeric
                | TargetFamily::Approximate
                | TargetFamily::Bit
        ),
        // The C to SQL: Numeric table lists the character, exact numeric,
        // approximate, bit, and single-field interval targets. The interval row
        // is limited to a single-field target (footnote [a]); the caller applies
        // that boundary before this predicate.
        SourceFamily::Numeric => matches!(
            target,
            TargetFamily::Character
                | TargetFamily::ExactNumeric
                | TargetFamily::Approximate
                | TargetFamily::Bit
        ),
        // The function-specific C to SQL: GUID table names the six character
        // SQL types and SQL_GUID.
        SourceFamily::Guid => matches!(target, TargetFamily::Character | TargetFamily::Guid),
        SourceFamily::Binary => matches!(
            target,
            TargetFamily::Character
                | TargetFamily::ExactNumeric
                | TargetFamily::Approximate
                | TargetFamily::Bit
                | TargetFamily::Binary
                | TargetFamily::Date
                | TargetFamily::Time
                | TargetFamily::Timestamp
        ),
        SourceFamily::Date => matches!(
            target,
            TargetFamily::Character | TargetFamily::Date | TargetFamily::Timestamp
        ),
        SourceFamily::Time => matches!(
            target,
            TargetFamily::Character | TargetFamily::Time | TargetFamily::Timestamp
        ),
        SourceFamily::Timestamp => matches!(
            target,
            TargetFamily::Character
                | TargetFamily::Date
                | TargetFamily::Time
                | TargetFamily::Timestamp
        ),
        // An interval source reaches an exact numeric target only when the C
        // interval is a single field (footnote [b]) and a SQL interval target
        // only when it is in the same class; the caller applies both boundaries
        // before this predicate. An approximate target is never in either
        // interval table.
        SourceFamily::Interval => {
            matches!(target, TargetFamily::Character | TargetFamily::Interval)
        }
        SourceFamily::Default => true,
    }
}

/// Whether a defined pair is one this slice does not implement (`HYC00`).
fn pair_is_deferred(source: SourceFamily, target: TargetFamily) -> bool {
    match source {
        // A `SQL_C_NUMERIC` value implements every defined pair except the
        // single-field interval target, whose cross-family pair the caller
        // narrows to `TargetFamily::Interval`.
        SourceFamily::Numeric => target == TargetFamily::Interval,
        // The interval C sources convert to their defined targets; only
        // `SQL_C_DEFAULT` and the identifiers the bind gate let through stay
        // deferred.
        SourceFamily::Default => true,
        SourceFamily::ExactNumeric => target == TargetFamily::Interval,
        _ => false,
    }
}

/// Resolve `SQL_C_DEFAULT` to the bound SQL type's default C type before the
/// family classification. An SQL type with no default C type stays `HYC00`.
fn resolve_value_type(
    value_type: SQLSMALLINT,
    parameter_type: SQLSMALLINT,
) -> Result<SQLSMALLINT, ConvertError> {
    if value_type != SQL_C_DEFAULT {
        return Ok(value_type);
    }
    let sql_type = SqlType::try_from(parameter_type).map_err(|_| {
        ConvertError::unsupported(format!(
            "Optional feature not implemented: SQL type {parameter_type} has no default C type"
        ))
    })?;
    Ok(sql_type.default_c_type() as SQLSMALLINT)
}

/// The family check precedes every value and length state: an undefined pair is
/// `07006` and a defined-but-deferred pair is `HYC00`.
fn check_pair(value_type: SQLSMALLINT, parameter_type: SQLSMALLINT) -> Result<(), ConvertError> {
    let value_type = resolve_value_type(value_type, parameter_type)?;
    let source = source_family(value_type);
    let target = target_family(parameter_type);
    // A single-field interval boundary decides the cross-family pairs: an
    // exact or numeric source reaches only a single-field interval target, and
    // an interval C source reaches an exact numeric target only when the C
    // interval structure is single-field. The two interval tables are
    // class-local, so an interval source reaches only a target in its class.
    let defined = match (source, target) {
        (SourceFamily::ExactNumeric | SourceFamily::Numeric, TargetFamily::Interval) => {
            is_single_field_interval_sql_type(parameter_type)
        }
        (SourceFamily::Interval, TargetFamily::ExactNumeric) => {
            is_single_field_interval_c_type(value_type)
        }
        (SourceFamily::Interval, TargetFamily::Interval) => {
            interval_class(value_type).is_some()
                && interval_class(value_type) == interval_class(parameter_type)
        }
        _ => pair_is_defined(source, target),
    };
    if !defined {
        return Err(ConvertError::restricted(format!(
            "C type {value_type} cannot be converted to SQL type {parameter_type}"
        )));
    }
    if pair_is_deferred(source, target) {
        return Err(ConvertError::unsupported(format!(
            "conversion from C type {value_type} to SQL type {parameter_type} is not implemented"
        )));
    }
    Ok(())
}

/// Read one bound result column's buffer for a positioned `SQLSetPos` UPDATE
/// and convert it to the result column's SQL type family.
///
/// The caller applies the `SQLSetPos` length/indicator rules first: a NULL cell
/// and an omitted (`SQL_COLUMN_IGNORE`) column never reach this function. A
/// missing indicator pointer reads a character target as NUL-terminated and a
/// fixed one at its C type's size.
///
/// # Safety
///
/// The binding's value buffer and indicator must be readable for the lengths
/// the binding and its indicator describe, as the `SQLBindCol` contract
/// requires.
pub unsafe fn bound_column_value(
    binding: &ColumnBinding,
    sql_type: SQLSMALLINT,
    column_size: SQLLEN,
    target_decimal_digits: SQLLEN,
    source_precision: SQLLEN,
    source_scale: SQLLEN,
) -> Result<Cell, ConvertError> {
    let value_type = resolve_value_type(binding.target_type, sql_type)?;
    let local_indicator: SQLLEN;
    let indicator = if binding.indicator == 0 {
        local_indicator = match value_type {
            SQL_C_CHAR | SQL_C_WCHAR => SQLLEN::from(SQL_NTS),
            _ => 0,
        };
        std::ptr::addr_of!(local_indicator) as usize
    } else {
        binding.indicator
    };
    let parameter = ParameterBinding {
        value_type,
        parameter_type: sql_type,
        parameter_kind: SQL_PARAM_INPUT,
        value: binding.target_value,
        buffer_length: binding.buffer_length,
        indicator,
        column_size,
        decimal_digits: target_decimal_digits,
        source_precision,
        source_scale,
    };
    // SAFETY: forwarded from the caller; the binding contract covers the read.
    let input = unsafe { read_input(&parameter)? };
    convert(input, &parameter).map(|converted| converted.cell)
}

/// Build the `ParameterBinding` for one bound result column's
/// data-at-execution value without reading the application buffer.
///
/// Mirrors [`bound_column_value`]'s binding construction. `SQL_C_DEFAULT`
/// resolves to the SQL type's default C type when one exists; otherwise the raw
/// target type is kept so the final conversion reports the reference error.
pub fn bound_column_parameter_binding(
    binding: &ColumnBinding,
    sql_type: SQLSMALLINT,
    column_size: SQLLEN,
    target_decimal_digits: SQLLEN,
    source_precision: SQLLEN,
    source_scale: SQLLEN,
) -> ParameterBinding {
    let value_type =
        resolve_value_type(binding.target_type, sql_type).unwrap_or(binding.target_type);
    ParameterBinding {
        value_type,
        parameter_type: sql_type,
        parameter_kind: SQL_PARAM_INPUT,
        value: binding.target_value,
        buffer_length: binding.buffer_length,
        indicator: binding.indicator,
        column_size,
        decimal_digits: target_decimal_digits,
        source_precision,
        source_scale,
    }
}

/// Convert one bound result column's assembled data-at-execution bytes to its
/// SQL type family.
///
/// `None` is a `SQL_NULL_DATA` value and yields a null cell.
///
/// # Safety
///
/// For a fixed-width C type `bytes` must hold at least the C type's size; the
/// state machine stores exactly that much.
pub unsafe fn bound_column_assembled_value(
    binding: &ParameterBinding,
    bytes: Option<&[u8]>,
) -> Result<Cell, ConvertError> {
    let input = match bytes {
        Some(bytes) => {
            check_pair(binding.value_type, binding.parameter_type)?;
            // SAFETY: forwarded from the caller; the state machine validated
            // the chunk sizes.
            Some(unsafe { input_from_bytes(binding, bytes)? })
        }
        None => None,
    };
    convert(input, binding).map(|converted| converted.cell)
}

/// One execution's wire parameters and the conversion warning, if any.
///
/// The slice dereference exposes the parameters in binding order.
#[derive(Debug)]
pub struct ParameterValues {
    pub parameters: Vec<Parameter>,
    /// The first parameter conversion's warning, posted after a successful
    /// reply.
    pub warning: Option<&'static str>,
}

impl std::ops::Deref for ParameterValues {
    type Target = [Parameter];

    fn deref(&self) -> &Self::Target {
        &self.parameters
    }
}

/// Keep the first conversion warning and return the converted cell.
fn record_conversion(converted: Converted, warning: &mut Option<&'static str>) -> Cell {
    if warning.is_none() {
        *warning = converted.warning;
    }
    converted.cell
}

/// Materialize the APD bindings into the wire parameters of one execution.
///
/// # Safety
///
/// Every binding's value buffer and indicator must be readable for the lengths
/// the binding and its indicator describe. The `SQLBindParameter` contract
/// requires the application to keep them valid until the statement is executed.
pub unsafe fn parameter_values(
    bindings: &[(usize, ParameterBinding)],
) -> Result<ParameterValues, ConvertError> {
    // SAFETY: forwarded from the caller.
    unsafe { parameter_values_with_capabilities(bindings, false, 0) }
}

/// Materialize the APD bindings with the sidecar's negotiated wide-decimal
/// capability. A decimal that does not fit the legacy `i64` field is emitted as
/// `unscaled_be` when `wide_decimal` is set and is `22003` otherwise.
///
/// `reserve` is the encoded length of the request skeleton (envelope, query,
/// and fixed fields) the parameters will join; the parameter bytes are capped
/// at `MAX_MESSAGE_SIZE - reserve` so the assembled request fits the transport.
///
/// # Safety
///
/// As [`parameter_values`].
pub unsafe fn parameter_values_with_capabilities(
    bindings: &[(usize, ParameterBinding)],
    wide_decimal: bool,
    reserve: usize,
) -> Result<ParameterValues, ConvertError> {
    // SAFETY: forwarded from the caller.
    unsafe { parameter_values_with_data_at_execution(bindings, None, wide_decimal, reserve) }
}

/// The 1-based numbers of the bindings whose indicator is a data-at-execution
/// marker (`SQL_DATA_AT_EXEC` or `SQL_LEN_DATA_AT_EXEC(length)`).
///
/// # Safety
///
/// Every non-null binding indicator must be readable; a null indicator is
/// treated as an ordinary (non-data-at-execution) binding.
pub unsafe fn data_at_execution_numbers(bindings: &[(usize, ParameterBinding)]) -> Vec<usize> {
    bindings
        .iter()
        .filter(|(_, binding)| {
            if is_output_only_kind(binding.parameter_kind) {
                return false;
            }
            // SAFETY: the caller guarantees every binding's indicator is readable.
            unsafe { is_data_at_execution(binding) }
        })
        .map(|(number, _)| *number)
        .collect()
}

/// Read one binding's indicator and report whether it is a data-at-execution
/// marker.
///
/// # Safety
///
/// The indicator must be readable; an output-only binding may carry a null one
/// and is never a data-at-execution value.
unsafe fn is_data_at_execution(binding: &ParameterBinding) -> bool {
    if binding.indicator == 0 {
        return false;
    }
    // SAFETY: forwarded from the caller.
    let indicator = unsafe { *(binding.indicator as *const SQLLEN) };
    indicator == SQL_DATA_AT_EXEC || indicator <= SQL_LEN_DATA_AT_EXEC_OFFSET
}

/// Whether a binding's kind is one of the ODBC 3.8 streamed kinds.
pub fn is_streamed_kind(kind: SQLSMALLINT) -> bool {
    matches!(
        kind,
        SQL_PARAM_INPUT_OUTPUT_STREAM | SQL_PARAM_OUTPUT_STREAM
    )
}

/// Whether a binding's kind is output-only (carries no input value).
pub fn is_output_only_kind(kind: SQLSMALLINT) -> bool {
    matches!(kind, SQL_PARAM_OUTPUT | SQL_PARAM_OUTPUT_STREAM)
}

/// Validate the execute-time streamed-parameter rules.
///
/// A `SQL_PARAM_INPUT_OUTPUT_STREAM` binding must carry one of the reference's
/// four indicators (`SQL_NULL_DATA`, `SQL_DEFAULT_PARAM`, `SQL_DATA_AT_EXEC`,
/// or `SQL_LEN_DATA_AT_EXEC(len)`); an input bound buffer (including a null
/// indicator pointer) is `07007`. `SQL_PARAM_OUTPUT_STREAM` ignores its
/// indicator at input, so it is never `07007`.
///
/// # Safety
///
/// Every non-null binding indicator must be readable.
pub unsafe fn validate_streamed_parameters(
    bindings: &[(usize, ParameterBinding)],
) -> Result<(), ConvertError> {
    for (_, binding) in bindings {
        if binding.parameter_kind != SQL_PARAM_INPUT_OUTPUT_STREAM {
            continue;
        }
        let allowed = if binding.indicator == 0 {
            false
        } else {
            // SAFETY: the caller guarantees every non-null indicator is readable.
            let indicator = unsafe { *(binding.indicator as *const SQLLEN) };
            indicator == SQL_NULL_DATA
                || indicator == SQL_DEFAULT_PARAM
                || indicator == SQL_DATA_AT_EXEC
                || indicator <= SQL_LEN_DATA_AT_EXEC_OFFSET
        };
        if !allowed {
            return Err(ConvertError::restricted_parameter_value(
                "Restricted parameter value violation: SQL_PARAM_INPUT_OUTPUT_STREAM requires a data-at-execution indicator",
            ));
        }
    }
    Ok(())
}

/// Validate every non-data-at-execution binding without reading a
/// data-at-execution value buffer.
///
/// `SQLExecDirect`/`SQLExecute` call this when any binding is data-at-execution
/// so a conversion error still surfaces at execute time, before the statement
/// returns `SQL_NEED_DATA`.
///
/// # Safety
///
/// Every non-data-at-execution binding's value buffer and indicator must be
/// readable, as [`parameter_values`] requires.
pub unsafe fn validate_parameter_values(
    bindings: &[(usize, ParameterBinding)],
) -> Result<(), ConvertError> {
    for (_, binding) in bindings {
        if is_output_only_kind(binding.parameter_kind) {
            continue;
        }
        // SAFETY: the caller guarantees every non-data-at-execution indicator is
        // readable.
        if unsafe { is_data_at_execution(binding) } {
            continue;
        }
        // SAFETY: forwarded from the caller.
        let input = unsafe { read_input(binding)? };
        convert(input, binding)?;
    }
    Ok(())
}

/// Materialize the APD bindings, using `assembled` for each data-at-execution
/// parameter instead of reading its application buffer.
///
/// `assembled` maps a parameter number to its `SQLPutData` chunks (`None` for a
/// `SQL_NULL_DATA` value). Bindings absent from the map are read normally.
/// `None` for the whole map is the validation/normal-execution form and never
/// encounters a data-at-execution indicator.
///
/// # Safety
///
/// Every non-assembled binding's value buffer and indicator must be readable
/// for the lengths the binding and its indicator describe.
pub unsafe fn parameter_values_with_data_at_execution(
    bindings: &[(usize, ParameterBinding)],
    assembled: Option<&BTreeMap<usize, Option<Vec<u8>>>>,
    wide_decimal: bool,
    reserve: usize,
) -> Result<ParameterValues, ConvertError> {
    use prost::Message as _;

    let budget = MAX_MESSAGE_SIZE.saturating_sub(reserve);
    let mut parameters = Vec::with_capacity(bindings.len());
    let mut warning = None;
    let mut total = 0usize;
    for (number, binding) in bindings {
        // An output-only binding carries its direction and no input value; the
        // application's buffers are written after a successful reply.
        let value = if is_output_only_kind(binding.parameter_kind) {
            None
        } else if let Some(bytes) = assembled.and_then(|values| values.get(number)) {
            let input = match bytes {
                Some(bytes) => {
                    // The family check precedes decoding an assembled value: a
                    // deferred C type with an undefined target answers `07006`
                    // rather than an unsupported-chunk error.
                    check_pair(binding.value_type, binding.parameter_type)?;
                    // SAFETY: the assembled bytes came from the application's
                    // SQLPutData chunks, which the state machine validated.
                    Some(unsafe { input_from_bytes(binding, bytes)? })
                }
                None => None,
            };
            Some(record_conversion(convert(input, binding)?, &mut warning).into())
        } else {
            // SAFETY: forwarded from the caller; the APD binding contract
            // guarantees the buffers outlive the execution.
            let input = unsafe { read_input(binding)? };
            Some(record_conversion(convert(input, binding)?, &mut warning).into())
        };
        let number = u32::try_from(*number)
            .map_err(|_| ConvertError::out_of_range("parameter number exceeds the wire range"))?;
        let parameter = Parameter {
            number,
            sql_type: i32::from(binding.parameter_type),
            value,
            input_output_type: input_output_type(binding.parameter_kind),
            values: Vec::new(),
        };
        let element_len = parameter
            .encoded_len()
            .checked_add(PARAMETER_FIELD_OVERHEAD)
            .and_then(|element_len| total.checked_add(element_len))
            .ok_or_else(|| {
                ConvertError::invalid_length("the bound parameters exceed the 64 MiB request limit")
            })?;
        if element_len > budget {
            return Err(ConvertError::invalid_length(
                "the bound parameters exceed the 64 MiB request limit",
            ));
        }
        total = element_len;
        parameters.push(parameter);
    }
    apply_wide_decimal(&mut parameters, wide_decimal)?;
    Ok(ParameterValues {
        parameters,
        warning,
    })
}

/// Apply the negotiated wide-decimal capability to materialized parameters.
///
/// With `wide_decimal` the minimal `unscaled_be` is authoritative and
/// `unscaled` carries the value only when it fits `i64`. Without it, a value
/// that does not fit `i64` is `22003` (never truncated) and a fitting value
/// falls back to `unscaled`.
pub fn apply_wide_decimal(
    parameters: &mut [Parameter],
    wide_decimal: bool,
) -> Result<(), ConvertError> {
    for parameter in parameters {
        if let Some(cell) = parameter.value.as_mut() {
            apply_wide_decimal_cell(cell, wide_decimal)?;
        }
        for cell in &mut parameter.values {
            apply_wide_decimal_cell(cell, wide_decimal)?;
        }
    }
    Ok(())
}

/// Apply the negotiated wide-decimal capability to one materialized cell.
pub fn apply_wide_decimal_cell(
    cell: &mut flex_odbc_proto::Cell,
    wide_decimal: bool,
) -> Result<(), ConvertError> {
    let Some(flex_odbc_proto::Value {
        kind: Some(flex_odbc_proto::value::Kind::DecimalValue(decimal)),
    }) = cell.value.as_mut()
    else {
        return Ok(());
    };
    if decimal.unscaled_be.is_empty() {
        return Ok(());
    }
    let unscaled = super::decimal::decode_unscaled_be(&decimal.unscaled_be)
        .map_err(|_| ConvertError::out_of_range("a decimal parameter is outside i128"))?;
    if wide_decimal {
        decimal.unscaled = i64::try_from(unscaled).unwrap_or(0);
    } else {
        decimal.unscaled = i64::try_from(unscaled).map_err(|_| {
            ConvertError::out_of_range(
                "a decimal parameter is outside the sidecar's 64-bit decimal range",
            )
        })?;
        decimal.unscaled_be.clear();
    }
    Ok(())
}

/// Decode the bytes a data-at-execution parameter accumulated from its
/// `SQLPutData` chunks according to the binding's C type.
///
/// # Safety
///
/// For a fixed-width C type `bytes` must hold at least the C type's size; the
/// state machine stores exactly that much.
unsafe fn input_from_bytes(
    binding: &ParameterBinding,
    bytes: &[u8],
) -> Result<InputValue, ConvertError> {
    let value_type = resolve_value_type(binding.value_type, binding.parameter_type)?;
    let input = match value_type {
        SQL_C_CHAR => InputValue::Text(decode_ansi(bytes)),
        SQL_C_WCHAR => {
            let units: Vec<u16> = bytes
                .as_chunks::<2>()
                .0
                .iter()
                .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
                .collect();
            let text = String::from_utf16(&units).map_err(|_| {
                ConvertError::invalid_character("a SQL_C_WCHAR parameter is not valid UTF-16")
            })?;
            InputValue::Text(text)
        }
        SQL_C_STINYINT | SQL_C_TINYINT => {
            // SAFETY: the state machine stores a fixed C value at its type's size.
            InputValue::Integer(i64::from(unsafe { fixed::<i8>(bytes)? }))
        }
        SQL_C_UTINYINT => {
            // SAFETY: the state machine stores a fixed C value at its type's size.
            InputValue::Integer(i64::from(unsafe { fixed::<u8>(bytes)? }))
        }
        SQL_C_SSHORT | SQL_C_SHORT => {
            // SAFETY: the state machine stores a fixed C value at its type's size.
            InputValue::Integer(i64::from(unsafe { fixed::<i16>(bytes)? }))
        }
        SQL_C_USHORT => {
            // SAFETY: the state machine stores a fixed C value at its type's size.
            InputValue::Integer(i64::from(unsafe { fixed::<u16>(bytes)? }))
        }
        SQL_C_SLONG | SQL_C_LONG => {
            // SAFETY: the state machine stores a fixed C value at its type's size.
            InputValue::Integer(i64::from(unsafe { fixed::<i32>(bytes)? }))
        }
        SQL_C_ULONG => {
            // SAFETY: the state machine stores a fixed C value at its type's size.
            InputValue::Integer(i64::from(unsafe { fixed::<u32>(bytes)? }))
        }
        SQL_C_SBIGINT => {
            // SAFETY: the state machine stores a fixed C value at its type's size.
            InputValue::Integer(unsafe { fixed::<i64>(bytes)? })
        }
        SQL_C_UBIGINT => {
            // SAFETY: the state machine stores a fixed C value at its type's size.
            InputValue::Unsigned(unsafe { fixed::<u64>(bytes)? })
        }
        SQL_C_FLOAT => {
            // SAFETY: the state machine stores a fixed C value at its type's size.
            InputValue::Double(f64::from(unsafe { fixed::<f32>(bytes)? }))
        }
        SQL_C_DOUBLE => {
            // SAFETY: the state machine stores a fixed C value at its type's size.
            InputValue::Double(unsafe { fixed::<f64>(bytes)? })
        }
        SQL_C_BIT => {
            // SAFETY: the state machine stores a fixed C value at its type's size.
            InputValue::Bit(unsafe { fixed::<u8>(bytes)? } != 0)
        }
        SQL_C_TYPE_TIMESTAMP | SQL_C_TIMESTAMP => {
            // SAFETY: the state machine stores a fixed C value at its type's size.
            let timestamp = unsafe { fixed::<TimestampStruct>(bytes)? };
            InputValue::Timestamp(timestamp_value(timestamp))
        }
        SQL_C_TYPE_DATE | SQL_C_DATE => {
            // SAFETY: the state machine stores a fixed C value at its type's size.
            let date = unsafe { fixed::<DateStruct>(bytes)? };
            InputValue::Date(date_value(date))
        }
        SQL_C_TYPE_TIME | SQL_C_TIME => {
            // SAFETY: the state machine stores a fixed C value at its type's size.
            let time = unsafe { fixed::<TimeStruct>(bytes)? };
            InputValue::Time(time_value(time))
        }
        SQL_C_BINARY => InputValue::Binary(bytes.to_vec()),
        SQL_C_GUID => {
            // SAFETY: the state machine stores a fixed C value at its type's
            // size; a `SQLGUID` is 16 bytes.
            let raw = unsafe { fixed::<[u8; 16]>(bytes)? };
            InputValue::Guid(canonical_sqlguid(raw)?)
        }
        SQL_C_NUMERIC => {
            if bytes.len() < NUMERIC_STRUCT_LEN {
                return Err(ConvertError::invalid_length(
                    "a data-at-execution numeric value is shorter than SQL_NUMERIC_STRUCT",
                ));
            }
            let mut raw = [0u8; NUMERIC_STRUCT_LEN];
            raw.copy_from_slice(&bytes[..NUMERIC_STRUCT_LEN]);
            InputValue::Numeric(NumericInput {
                bytes: raw,
                source_scale: binding.source_scale,
            })
        }
        // The ODBC 3 interval C identifiers are the 101..=113 block; the
        // assembled buffer is the 28-byte `SQL_INTERVAL_STRUCT`.
        101..=113 => {
            if bytes.len() < INTERVAL_STRUCT_LEN {
                return Err(ConvertError::invalid_length(
                    "a data-at-execution interval value is shorter than SQL_INTERVAL_STRUCT",
                ));
            }
            let mut raw = [0u8; INTERVAL_STRUCT_LEN];
            raw.copy_from_slice(&bytes[..INTERVAL_STRUCT_LEN]);
            InputValue::Interval(decode_interval(&raw, value_type))
        }
        other => {
            return Err(ConvertError::unsupported(format!(
                "parameter C type {other} is not implemented"
            )));
        }
    };
    Ok(input)
}

/// Read one fixed-width C value from an assembled chunk buffer.
///
/// # Safety
///
/// `bytes` must hold at least `size_of::<T>()` bytes.
unsafe fn fixed<T: Copy>(bytes: &[u8]) -> Result<T, ConvertError> {
    if bytes.len() < std::mem::size_of::<T>() {
        return Err(ConvertError::invalid_length(
            "a data-at-execution fixed value is shorter than its C type",
        ));
    }
    // SAFETY: the length check above covers the read.
    Ok(unsafe { std::ptr::read_unaligned(bytes.as_ptr().cast::<T>()) })
}

/// Read one binding's indicator and C value. `Ok(None)` is a NULL parameter.
/// A null indicator pointer reads a character target as NUL-terminated
/// (`SQL_NTS`) and a fixed C target as an ordinary length (the fixed read uses
/// the C type's size and ignores the indicator), the rule
/// [`bound_column_value`] applies for a bound column.
#[allow(clippy::too_many_lines)]
unsafe fn read_input(binding: &ParameterBinding) -> Result<Option<InputValue>, ConvertError> {
    let value_type = resolve_value_type(binding.value_type, binding.parameter_type)?;
    let local_indicator: SQLLEN;
    let indicator = if binding.indicator == 0 {
        local_indicator = match value_type {
            SQL_C_CHAR | SQL_C_WCHAR => SQLLEN::from(SQL_NTS),
            _ => 0,
        };
        local_indicator
    } else {
        // SAFETY: the caller guarantees a non-null indicator is readable.
        unsafe { *(binding.indicator as *const SQLLEN) }
    };
    if indicator == SQL_NULL_DATA {
        return Ok(None);
    }
    if indicator == SQL_DATA_AT_EXEC || indicator <= SQL_LEN_DATA_AT_EXEC_OFFSET {
        return Err(ConvertError::unsupported(
            "data-at-execution parameters are not implemented",
        ));
    }
    if indicator == SQL_DEFAULT_PARAM {
        return Err(ConvertError::invalid_default(
            "a default parameter has no procedure default value",
        ));
    }

    // The C-to-SQL family check precedes reading any value: a deferred C source
    // still answers `07006` for a target outside its table rather than `HYC00`.
    check_pair(binding.value_type, binding.parameter_type)?;

    let pointer = binding.value as *const u8;
    if pointer.is_null() {
        // SQLBindParameter permits a null value pointer only with a NULL or
        // data-at-execution indicator, both handled above.
        return Err(ConvertError::invalid_length(
            "a bound parameter has no value buffer",
        ));
    }

    let input = match value_type {
        SQL_C_CHAR => {
            // SAFETY: forwarded from the caller.
            let bytes = unsafe { character_bytes(pointer, indicator, binding.buffer_length, 1)? };
            InputValue::Text(decode_ansi(&bytes))
        }
        SQL_C_WCHAR => {
            // SAFETY: forwarded from the caller.
            let bytes = unsafe { character_bytes(pointer, indicator, binding.buffer_length, 2)? };
            let units: Vec<u16> = bytes
                .as_chunks::<2>()
                .0
                .iter()
                .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
                .collect();
            let text = String::from_utf16(&units).map_err(|_| {
                ConvertError::invalid_character("a SQL_C_WCHAR parameter is not valid UTF-16")
            })?;
            InputValue::Text(text)
        }
        SQL_C_STINYINT | SQL_C_TINYINT => {
            // SAFETY: a fixed-size C target has its type's size.
            InputValue::Integer(i64::from(unsafe { *pointer.cast::<i8>() }))
        }
        SQL_C_UTINYINT => {
            // SAFETY: a fixed-size C target has its type's size.
            InputValue::Integer(i64::from(unsafe { *pointer }))
        }
        SQL_C_SSHORT | SQL_C_SHORT => {
            // SAFETY: a fixed-size C target has its type's size.
            InputValue::Integer(i64::from(unsafe { read_unaligned::<i16>(pointer) }))
        }
        SQL_C_USHORT => {
            // SAFETY: a fixed-size C target has its type's size.
            InputValue::Integer(i64::from(unsafe { read_unaligned::<u16>(pointer) }))
        }
        SQL_C_SLONG | SQL_C_LONG => {
            // SAFETY: a fixed-size C target has its type's size.
            InputValue::Integer(i64::from(unsafe { read_unaligned::<i32>(pointer) }))
        }
        SQL_C_ULONG => {
            // SAFETY: a fixed-size C target has its type's size.
            InputValue::Integer(i64::from(unsafe { read_unaligned::<u32>(pointer) }))
        }
        SQL_C_SBIGINT => {
            // SAFETY: a fixed-size C target has its type's size.
            InputValue::Integer(unsafe { read_unaligned::<i64>(pointer) })
        }
        SQL_C_UBIGINT => {
            // SAFETY: a fixed-size C target has its type's size.
            InputValue::Unsigned(unsafe { read_unaligned::<u64>(pointer) })
        }
        SQL_C_FLOAT => {
            // SAFETY: a fixed-size C target has its type's size.
            InputValue::Double(f64::from(unsafe { read_unaligned::<f32>(pointer) }))
        }
        SQL_C_DOUBLE => {
            // SAFETY: a fixed-size C target has its type's size.
            InputValue::Double(unsafe { read_unaligned::<f64>(pointer) })
        }
        SQL_C_BIT => {
            // SAFETY: a fixed-size C target has its type's size.
            InputValue::Bit(unsafe { *pointer } != 0)
        }
        SQL_C_TYPE_TIMESTAMP | SQL_C_TIMESTAMP => {
            // SAFETY: a fixed-size C target has its type's size.
            let timestamp = unsafe { read_unaligned::<TimestampStruct>(pointer) };
            InputValue::Timestamp(timestamp_value(timestamp))
        }
        SQL_C_TYPE_DATE | SQL_C_DATE => {
            // SAFETY: a fixed-size C target has its type's size.
            let date = unsafe { read_unaligned::<DateStruct>(pointer) };
            InputValue::Date(date_value(date))
        }
        SQL_C_TYPE_TIME | SQL_C_TIME => {
            // SAFETY: a fixed-size C target has its type's size.
            let time = unsafe { read_unaligned::<TimeStruct>(pointer) };
            InputValue::Time(time_value(time))
        }
        SQL_C_BINARY => {
            // SAFETY: forwarded from the caller.
            let bytes = unsafe { binary_bytes(pointer, indicator, binding.buffer_length)? };
            InputValue::Binary(bytes)
        }
        SQL_C_GUID => {
            // The length/indicator and `BufferLength` are ignored: the buffer
            // is assumed to be the C type's size, so the full 16-byte `SQLGUID`
            // struct is read whatever the indicator says.
            let mut raw = [0u8; 16];
            // SAFETY: the binding contract keeps a `SQLGUID` readable for its
            // 16 bytes.
            unsafe {
                std::ptr::copy_nonoverlapping(pointer, raw.as_mut_ptr(), raw.len());
            }
            InputValue::Guid(canonical_sqlguid(raw)?)
        }
        SQL_C_NUMERIC => {
            // The length/indicator and `BufferLength` are ignored: the buffer
            // is assumed to be the C type's size, so the full 19-byte struct is
            // read whatever the indicator says.
            let mut bytes = [0u8; NUMERIC_STRUCT_LEN];
            // SAFETY: the binding contract keeps a SQL_NUMERIC_STRUCT readable
            // for its 19 bytes.
            unsafe {
                std::ptr::copy_nonoverlapping(pointer, bytes.as_mut_ptr(), NUMERIC_STRUCT_LEN);
            }
            InputValue::Numeric(NumericInput {
                bytes,
                source_scale: binding.source_scale,
            })
        }
        // The length/indicator and `BufferLength` are ignored: the driver
        // assumes the buffer is the C type's size, so the full 28-byte
        // `SQL_INTERVAL_STRUCT` is read whatever the indicator says.
        101..=113 => {
            let mut bytes = [0u8; INTERVAL_STRUCT_LEN];
            // SAFETY: the binding contract keeps a SQL_INTERVAL_STRUCT readable
            // for its 28 bytes.
            unsafe {
                std::ptr::copy_nonoverlapping(pointer, bytes.as_mut_ptr(), INTERVAL_STRUCT_LEN);
            }
            InputValue::Interval(decode_interval(&bytes, value_type))
        }
        other => {
            return Err(ConvertError::unsupported(format!(
                "parameter C type {other} is not implemented"
            )));
        }
    };
    Ok(Some(input))
}

/// # Safety
///
/// The caller guarantees the pointer is readable for the target's size.
unsafe fn read_unaligned<T: Copy>(pointer: *const u8) -> T {
    // SAFETY: forwarded from the caller.
    unsafe { std::ptr::read_unaligned(pointer.cast::<T>()) }
}

/// One converted parameter cell and any conversion warning the caller surfaces
/// as `SQL_SUCCESS_WITH_INFO`.
pub(super) struct Converted {
    cell: Cell,
    warning: Option<&'static str>,
}

impl Converted {
    fn plain(cell: Cell) -> Self {
        Self {
            cell,
            warning: None,
        }
    }
}

/// Convert one read C value to the binding's SQL type family.
///
/// The family check runs first (an undefined pair is `07006`, a defined-but-
/// deferred pair is `HYC00`), then the source-specific value and length states.
/// A `SQL_C_NUMERIC` value that discards fractional digits reports the optional
/// `01S07` warning.
fn convert(
    input: Option<InputValue>,
    binding: &ParameterBinding,
) -> Result<Converted, ConvertError> {
    check_pair(binding.value_type, binding.parameter_type)?;
    let resolved = resolve_value_type(binding.value_type, binding.parameter_type)?;
    let binding = &ParameterBinding {
        value_type: resolved,
        ..*binding
    };
    let Some(input) = input else {
        return Ok(Converted::plain(Cell {
            null: true,
            value: None,
        }));
    };

    match input {
        // Binary C data is a byte string; each fixed target reads its SQL data
        // length from it.
        InputValue::Binary(bytes) => Ok(Converted::plain(binary_cell(&bytes, binding)?)),
        // A `SQL_C_GUID` value is the structured 16-byte `SQLGUID`: it renders
        // the canonical text for a character target or the canonical bytes for
        // `SQL_GUID`.
        InputValue::Guid(canonical) => Ok(Converted::plain(guid_cell(canonical, binding)?)),
        InputValue::Numeric(raw) => {
            // The numeric conversion path renders its own text after the
            // family and value checks.
            let numeric = decode_numeric(&raw.bytes, raw.source_scale)?;
            let (kind, warning) = numeric_target(&numeric, binding)?;
            Ok(Converted {
                cell: Cell {
                    null: false,
                    value: Some(Value { kind: Some(kind) }),
                },
                warning,
            })
        }
        input => {
            let kind = match target_family(binding.parameter_type) {
                TargetFamily::Character => character_target(&input, binding)?,
                TargetFamily::ExactNumeric => match binding.parameter_type {
                    SQL_NUMERIC | SQL_DECIMAL => {
                        ValueKind::DecimalValue(decimal_target(input, binding)?.to_wire())
                    }
                    _ => ValueKind::Integer(integer_target(input, binding.parameter_type)?),
                },
                TargetFamily::Approximate => {
                    ValueKind::DoubleValue(double_target(input, binding.parameter_type)?)
                }
                TargetFamily::Bit => ValueKind::Bit(bit_target(input)?),
                TargetFamily::Binary => character_binary_target(&input, binding)?,
                TargetFamily::Date => temporal_date_target(input, binding)?,
                TargetFamily::Time => temporal_time_target(input, binding)?,
                TargetFamily::Timestamp => temporal_timestamp_target(input, binding)?,
                TargetFamily::Interval => interval_target(&input, binding)?,
                // The family check already rejected every other target.
                _ => {
                    return Err(ConvertError::unsupported(format!(
                        "SQL parameter type {} is not implemented",
                        binding.parameter_type
                    )));
                }
            };
            Ok(Converted::plain(Cell {
                null: false,
                value: Some(Value { kind: Some(kind) }),
            }))
        }
    }
}

/// The ODBC `InputOutputType` wire value for a bound parameter kind.
fn input_output_type(kind: SQLSMALLINT) -> i32 {
    match kind {
        SQL_PARAM_INPUT_OUTPUT | SQL_PARAM_INPUT_OUTPUT_STREAM => 2,
        SQL_PARAM_OUTPUT | SQL_PARAM_OUTPUT_STREAM => 4,
        _ => 0,
    }
}

/// Whether a binding's kind can return a bound output value written back into
/// the application's buffer (input/output or output).
pub fn is_output_capable(binding: &ParameterBinding) -> bool {
    matches!(
        binding.parameter_kind,
        SQL_PARAM_INPUT_OUTPUT | SQL_PARAM_OUTPUT
    )
}

/// Whether a binding's kind requires the sidecar's output-parameter
/// capability: the bound output kinds and the ODBC 3.8 streamed kinds.
pub fn requires_output_capability(binding: &ParameterBinding) -> bool {
    is_output_capable(binding) || is_streamed_kind(binding.parameter_kind)
}

/// Write the sidecar's returned output values into the bound application
/// buffers, honoring each binding's C type and `BufferLength`.
///
/// A returned number with no output-capable binding is ignored. A NULL or
/// absent value sets `SQL_NULL_DATA` and leaves the data buffer untouched. The
/// conversion states are the SQLGetData SQL-to-C matrix (`07006`, `HYC00` for a
/// defined-but-deferred pair, `22003`, `01S07`, `01004`). The return is
/// `Ok(Some(sql_state))` for a warning (`01S07` or `01004`).
///
/// # Safety
///
/// Every binding's data buffer and indicator must be writable for what the
/// bound C type and `BufferLength` write, as `SQLBindParameter` requires them
/// to remain valid until execution completes.
#[allow(clippy::too_many_lines)]
pub unsafe fn write_output_parameters(
    bindings: &[(usize, ParameterBinding)],
    outputs: &[OutputParameter],
) -> Result<Option<&'static str>, ConvertError> {
    let mut ordered: Vec<&OutputParameter> = outputs.iter().collect();
    ordered.sort_by_key(|output| output.number);

    let mut warning = None;
    for output in ordered {
        let Ok(number) = usize::try_from(output.number) else {
            continue;
        };
        let Some((_, binding)) = bindings.iter().find(|(bound, _)| *bound == number) else {
            continue;
        };
        if !is_output_capable(binding) {
            continue;
        }
        // Both pointers null discards the value (the reference's SQL_PARAM_OUTPUT
        // form), so there is nothing to write back.
        if binding.value == 0 && binding.indicator == 0 {
            continue;
        }

        let indicator = binding.indicator as *mut SQLLEN;
        let cell: Option<Cell> = output.value.clone().map(Into::into);
        let null = match cell.as_ref() {
            None => true,
            Some(cell) => cell.null && cell.value.is_none(),
        };
        if null {
            // The both-null discard was handled above, so a null indicator
            // here means a non-null value with nowhere to report SQL_NULL_DATA.
            if indicator.is_null() {
                return Err(ConvertError::indicator_required(format!(
                    "output parameter {number} is NULL but has no indicator buffer"
                )));
            }
            // SAFETY: the binding contract makes the indicator writable.
            unsafe { *indicator = SQL_NULL_DATA };
            continue;
        }

        let Some(cell) = cell.as_ref() else {
            // The NULL check above handles `value: None`; reaching here means
            // the sidecar sent a non-NULL cell with no typed value.
            return Err(ConvertError::protocol(format!(
                "output parameter {number} is not NULL but carries no value"
            )));
        };
        let mut column = Column {
            name: format!("parameter {number}"),
            type_code: i32::from(binding.parameter_type),
            decimal_digits: i32::try_from(binding.decimal_digits).unwrap_or(0),
            ..Default::default()
        };
        // The returned decimal carries its own scale; the IPD's DecimalDigits
        // is the application's input scale and need not match.
        if let Some(value) = cell.value.as_ref()
            && let Some(ValueKind::DecimalValue(decimal)) = value.kind.as_ref()
            && matches!(binding.parameter_type, SQL_NUMERIC | SQL_DECIMAL)
        {
            column.decimal_digits = decimal.scale;
        }
        let value = super::value::value_from_cell(&column, cell)?;
        let conversion =
            super::to_c::convert(&value, &column, binding.value_type, binding.buffer_length)?;

        let truncated = match conversion.data {
            super::TargetData::Fixed(bytes) => {
                if binding.value != 0 {
                    // SAFETY: the binding contract makes a fixed target writable
                    // for the C type's size.
                    unsafe {
                        std::ptr::copy_nonoverlapping(
                            bytes.as_ptr(),
                            binding.value as *mut u8,
                            bytes.len(),
                        )
                    };
                }
                if !indicator.is_null() {
                    // SAFETY: as above.
                    unsafe { *indicator = bytes.len() as SQLLEN };
                }
                false
            }
            super::TargetData::Char(text) => {
                // SAFETY: forwarded from the caller.
                unsafe {
                    write_character_output(
                        binding.value,
                        binding.buffer_length,
                        indicator,
                        &encode_ansi(&text),
                        1,
                    )
                }
            }
            super::TargetData::Wchar(text) => {
                let mut bytes = Vec::with_capacity(text.len() * 2);
                for unit in text.encode_utf16() {
                    bytes.extend_from_slice(&unit.to_le_bytes());
                }
                // SAFETY: as above.
                unsafe {
                    write_character_output(
                        binding.value,
                        binding.buffer_length,
                        indicator,
                        &bytes,
                        2,
                    )
                }
            }
            super::TargetData::Binary(bytes) => {
                let capacity = usize::try_from(binding.buffer_length.max(0)).unwrap_or(0);
                let copied = capacity.min(bytes.len());
                if copied > 0 && binding.value != 0 {
                    // SAFETY: the binding contract makes the output buffer
                    // writable for `BufferLength` bytes.
                    unsafe {
                        std::ptr::copy_nonoverlapping(
                            bytes.as_ptr(),
                            binding.value as *mut u8,
                            copied,
                        );
                    }
                }
                if !indicator.is_null() {
                    // SAFETY: the indicator is writable under the binding
                    // contract.
                    unsafe { *indicator = bytes.len() as SQLLEN };
                }
                binding.value != 0 && copied < bytes.len()
            }
        };

        // Fractional truncation is more specific than right truncation.
        warning = warning.or(conversion.warning);
        if truncated {
            warning = warning.or(Some(super::SQL_STATE_STRING_TRUNCATION));
        }
    }

    // A bound output parameter with no returned record has no value: the
    // sidecar omits the record when the output is unavailable, so report NULL
    // rather than leaving a stale indicator. A both-null discard binding has
    // no indicator to write; a non-null value with a null indicator has
    // nowhere to report the NULL.
    for (number, binding) in bindings {
        if !is_output_capable(binding) {
            continue;
        }
        if binding.value == 0 && binding.indicator == 0 {
            continue;
        }
        if outputs
            .iter()
            .any(|output| usize::try_from(output.number) == Ok(*number))
        {
            continue;
        }
        if binding.indicator == 0 {
            return Err(ConvertError::indicator_required(format!(
                "output parameter {number} has no returned value and no indicator buffer"
            )));
        }
        // SAFETY: the binding contract makes the indicator writable.
        unsafe { *(binding.indicator as *mut SQLLEN) = SQL_NULL_DATA };
    }
    Ok(warning)
}

/// Write one character output value, NUL-terminated, at most `BufferLength`
/// bytes including the terminator. Reports the untruncated encoded byte length
/// in the indicator and returns whether the value was truncated.
///
/// # Safety
///
/// The caller guarantees `target` is writable for `buffer_length` bytes and
/// `indicator` is null or writable.
unsafe fn write_character_output(
    target: usize,
    buffer_length: SQLLEN,
    indicator: *mut SQLLEN,
    encoded: &[u8],
    unit: usize,
) -> bool {
    let length = usize::try_from(buffer_length.max(0)).unwrap_or(0);
    let capacity_units = if length >= unit {
        (length / unit) - 1
    } else {
        0
    };
    let capacity_bytes = capacity_units * unit;
    let mut copied = if unit == 1 {
        super::text::ansi_part_boundary(encoded, 0, capacity_bytes, is_ansi_lead_byte)
    } else {
        capacity_bytes.min(encoded.len())
    };
    if unit == 2 && copied > 0 && copied < encoded.len() {
        // Keep a surrogate pair whole for the terminator.
        let high = u16::from_le_bytes([encoded[copied - 2], encoded[copied - 1]]);
        if (0xD800..=0xDBFF).contains(&high) {
            copied -= 2;
        }
    }
    if copied > 0 && target != 0 {
        // SAFETY: the caller guarantees the buffer holds `buffer_length` bytes.
        unsafe {
            std::ptr::copy_nonoverlapping(encoded.as_ptr(), target as *mut u8, copied);
        }
    }
    if length >= unit && target != 0 {
        // SAFETY: `copied + unit <= capacity_bytes + unit <= length`.
        unsafe { std::ptr::write_bytes((target as *mut u8).add(copied), 0, unit) };
    }
    if !indicator.is_null() {
        // SAFETY: the caller guarantees the indicator is writable.
        unsafe { *indicator = encoded.len() as SQLLEN };
    }
    copied < encoded.len() || length < unit
}

#[cfg(test)]
mod tests {
    use flex_odbc_proto::{
        Cell, DateValue, DecimalValue, OutputParameter, TimeValue, TimestampValue, Value, value,
    };

    use super::super::types::{
        SQL_C_INTERVAL_DAY, SQL_C_INTERVAL_DAY_TO_HOUR, SQL_C_INTERVAL_DAY_TO_MINUTE,
        SQL_C_INTERVAL_DAY_TO_SECOND, SQL_C_INTERVAL_HOUR, SQL_C_INTERVAL_HOUR_TO_MINUTE,
        SQL_C_INTERVAL_HOUR_TO_SECOND, SQL_C_INTERVAL_MINUTE, SQL_C_INTERVAL_MINUTE_TO_SECOND,
        SQL_C_INTERVAL_MONTH, SQL_C_INTERVAL_SECOND, SQL_C_INTERVAL_YEAR,
        SQL_C_INTERVAL_YEAR_TO_MONTH, SQL_INTERVAL_DAY, SQL_INTERVAL_DAY_TO_HOUR,
        SQL_INTERVAL_DAY_TO_MINUTE, SQL_INTERVAL_DAY_TO_SECOND, SQL_INTERVAL_HOUR_TO_MINUTE,
        SQL_INTERVAL_HOUR_TO_SECOND, SQL_INTERVAL_MINUTE_TO_SECOND, SQL_INTERVAL_MONTH,
        SQL_INTERVAL_SECOND, SQL_INTERVAL_YEAR, SQL_INTERVAL_YEAR_TO_MONTH,
    };
    use super::super::types::{SQL_INTERVAL_HOUR, SQL_INTERVAL_MINUTE};
    use super::*;

    /// The `SQLGUID` bytes from the spec's worked example: `Data1`/`Data2`/
    /// `Data3` little-endian and `Data4` unchanged.
    const GUID_STRUCT: [u8; 16] = [
        0xff, 0x19, 0x96, 0x6f, 0x86, 0x8b, 0x11, 0xd0, 0xb4, 0x2d, 0x00, 0xc0, 0x4f, 0xc9, 0x64,
        0xff,
    ];
    /// The canonical wire bytes of [`GUID_STRUCT`].
    const GUID_CANONICAL: [u8; 16] = [
        0x6f, 0x96, 0x19, 0xff, 0x8b, 0x86, 0xd0, 0x11, 0xb4, 0x2d, 0x00, 0xc0, 0x4f, 0xc9, 0x64,
        0xff,
    ];
    /// The 36-character uppercase canonical text of [`GUID_CANONICAL`].
    const GUID_TEXT: &str = "6F9619FF-8B86-D011-B42D-00C04FC964FF";

    fn binding(value_type: SQLSMALLINT, parameter_type: SQLSMALLINT) -> ParameterBinding {
        ParameterBinding {
            value_type,
            parameter_type,
            parameter_kind: 1,
            value: 0,
            buffer_length: 0,
            indicator: 0,
            column_size: 0,
            decimal_digits: 0,
            source_precision: crate::odbc::descriptor::NUMERIC_SOURCE_PRECISION_DEFAULT,
            source_scale: 0,
        }
    }

    fn kind_of(parameter: &Parameter) -> &value::Kind {
        parameter
            .value
            .as_ref()
            .and_then(|cell| cell.value.as_ref())
            .and_then(|value| value.kind.as_ref())
            .expect("a typed parameter")
    }

    #[test]
    fn text_is_parsed_for_integer_and_bit_targets() {
        let mut text = b"42\0".to_vec();
        let mut indicator: SQLLEN = 2;
        let mut apd = binding(SQL_C_CHAR, SQL_INTEGER);
        apd.value = text.as_mut_ptr() as usize;
        apd.buffer_length = text.len() as SQLLEN;
        apd.indicator = (&mut indicator as *mut SQLLEN) as usize;

        // SAFETY: the buffers above outlive the call.
        let parameters = unsafe { parameter_values(&[(1, apd)]) }.expect("materialize");
        assert_eq!(parameters.len(), 1);
        assert_eq!(parameters[0].number, 1);
        assert_eq!(parameters[0].sql_type, i32::from(SQL_INTEGER));
        assert_eq!(kind_of(&parameters[0]), &value::Kind::Integer(42));

        let mut one = b"1\0".to_vec();
        let mut bit_indicator: SQLLEN = 1;
        let mut bit = binding(SQL_C_CHAR, SQL_BIT);
        bit.value = one.as_mut_ptr() as usize;
        bit.buffer_length = one.len() as SQLLEN;
        bit.indicator = (&mut bit_indicator as *mut SQLLEN) as usize;
        // SAFETY: the buffers above outlive the call.
        let parameters = unsafe { parameter_values(&[(1, bit)]) }.expect("materialize");
        assert_eq!(kind_of(&parameters[0]), &value::Kind::Bit(true));
    }

    #[test]
    fn conversion_states_follow_the_reference_tables() {
        fn integer_error(text: &[u8], sql_type: SQLSMALLINT) -> &'static str {
            let mut buffer = text.to_vec();
            let mut indicator: SQLLEN = (buffer.len() - 1) as SQLLEN;
            let mut apd = binding(SQL_C_CHAR, sql_type);
            apd.value = buffer.as_mut_ptr() as usize;
            apd.buffer_length = buffer.len() as SQLLEN;
            apd.indicator = (&mut indicator as *mut SQLLEN) as usize;
            // SAFETY: the buffers above outlive the call.
            unsafe { parameter_values(&[(1, apd)]) }
                .expect_err("rejected text")
                .sql_state
        }

        // Character to exact numeric: fractional or whole-digit truncation is
        // 22001; a non-literal is 22018.
        assert_eq!(integer_error(b"3.5\0", SQL_INTEGER), "22001");
        assert_eq!(integer_error(b"9999999999\0", SQL_INTEGER), "22001");
        assert_eq!(integer_error(b"x\0", SQL_INTEGER), "22018");

        // Approximate to exact numeric truncates fractional digits silently;
        // only a whole-digit loss is 22003.
        let mut double = 3.5f64;
        let mut indicator: SQLLEN = 0;
        let mut apd = binding(SQL_C_DOUBLE, SQL_INTEGER);
        apd.value = (&mut double as *mut f64) as usize;
        apd.indicator = (&mut indicator as *mut SQLLEN) as usize;
        // SAFETY: the buffers above outlive the call.
        let parameters = unsafe { parameter_values(&[(1, apd)]) }.expect("materialize");
        assert_eq!(kind_of(&parameters[0]), &value::Kind::Integer(3));

        // Character to bit follows the numeric-literal rule.
        assert_eq!(integer_error(b"1.5\0", SQL_BIT), "22001");
        assert_eq!(integer_error(b"2\0", SQL_BIT), "22003");
        assert_eq!(integer_error(b"true\0", SQL_BIT), "22018");

        // Character to timestamp converts a valid literal; text that is not a
        // date, time, or timestamp literal is 22018.
        let mut timestamp = b"2024-01-01 10:00:00\0".to_vec();
        let mut timestamp_indicator: SQLLEN = 19;
        let mut apd = binding(SQL_C_CHAR, SQL_TIMESTAMP);
        apd.value = timestamp.as_mut_ptr() as usize;
        apd.buffer_length = timestamp.len() as SQLLEN;
        apd.indicator = (&mut timestamp_indicator as *mut SQLLEN) as usize;
        // SAFETY: the buffers above outlive the call.
        let parameters = unsafe { parameter_values(&[(1, apd)]) }.expect("timestamp literal");
        assert!(matches!(kind_of(&parameters[0]), value::Kind::Timestamp(_)));
        assert_eq!(integer_error(b"not-a-timestamp\0", SQL_TIMESTAMP), "22018");

        // Character to decimal with fractional digits beyond a zero scale is
        // the character table's fractional truncation state.
        assert_eq!(integer_error(b"1.5\0", SQL_DECIMAL), "22001");

        // Character data longer than the bound column size is 22001.
        let mut wide_text = b"abcdef\0".to_vec();
        let mut wide_indicator: SQLLEN = 6;
        let mut apd = binding(SQL_C_CHAR, SQL_VARCHAR);
        apd.value = wide_text.as_mut_ptr() as usize;
        apd.buffer_length = wide_text.len() as SQLLEN;
        apd.indicator = (&mut wide_indicator as *mut SQLLEN) as usize;
        apd.column_size = 3;
        // SAFETY: the buffers above outlive the call.
        let error = unsafe { parameter_values(&[(1, apd)]) }.expect_err("column length");
        assert_eq!(error.sql_state, "22001");

        // A default parameter has no procedure default here.
        let mut default: SQLLEN = SQL_DEFAULT_PARAM;
        let mut apd = binding(SQL_C_CHAR, SQL_INTEGER);
        apd.indicator = (&mut default as *mut SQLLEN) as usize;
        // SAFETY: the indicator above outlives the call; the value arguments
        // are ignored for SQL_DEFAULT_PARAM.
        let error = unsafe { parameter_values(&[(1, apd)]) }.expect_err("default parameter");
        assert_eq!(error.sql_state, "07S01");
    }

    #[test]
    fn a_null_indicator_becomes_a_null_cell() {
        let mut indicator: SQLLEN = SQL_NULL_DATA;
        let mut apd = binding(SQL_C_CHAR, SQL_VARCHAR);
        apd.indicator = (&mut indicator as *mut SQLLEN) as usize;
        // SAFETY: the indicator above outlives the call; the value pointer is
        // null, which is what a NULL binding stores.
        let parameters = unsafe { parameter_values(&[(1, apd)]) }.expect("materialize");
        let cell = parameters[0].value.as_ref().expect("a cell");
        assert!(cell.null);
        assert!(cell.value.is_none());
    }

    #[test]
    fn a_null_indicator_reads_character_text_to_its_terminator() {
        let mut ansi = b"text\0".to_vec();
        let mut apd = binding(SQL_C_CHAR, SQL_VARCHAR);
        apd.value = ansi.as_mut_ptr() as usize;
        apd.buffer_length = ansi.len() as SQLLEN;
        apd.indicator = 0;
        // SAFETY: the value buffer is NUL-terminated, so a null indicator reads
        // it as SQL_NTS without dereferencing an indicator.
        let parameters = unsafe { parameter_values(&[(1, apd)]) }.expect("materialize");
        assert_eq!(
            kind_of(&parameters[0]),
            &value::Kind::Text("text".to_owned())
        );

        let mut wide: Vec<u8> = "wide"
            .encode_utf16()
            .flat_map(|unit| unit.to_le_bytes())
            .collect();
        wide.extend_from_slice(&[0, 0]);
        let mut apd = binding(SQL_C_WCHAR, SQL_VARCHAR);
        apd.value = wide.as_mut_ptr() as usize;
        apd.buffer_length = wide.len() as SQLLEN;
        apd.indicator = 0;
        // SAFETY: the value buffer is NUL-terminated in two-byte units.
        let parameters = unsafe { parameter_values(&[(1, apd)]) }.expect("materialize");
        assert_eq!(
            kind_of(&parameters[0]),
            &value::Kind::Text("wide".to_owned())
        );
    }

    #[test]
    fn a_null_indicator_reads_a_fixed_c_value_at_its_type_size() {
        let mut value: i64 = 42;
        let mut apd = binding(SQL_C_SBIGINT, SQL_BIGINT);
        apd.value = (&mut value as *mut i64) as usize;
        apd.indicator = 0;
        // SAFETY: the fixed buffer holds the C type's size; a null indicator is
        // read as an ordinary length, which the fixed read ignores.
        let parameters = unsafe { parameter_values(&[(1, apd)]) }.expect("materialize");
        assert_eq!(kind_of(&parameters[0]), &value::Kind::Integer(42));
    }

    #[test]
    fn integer_bindings_are_range_checked() {
        let mut value: i64 = 40_000;
        let mut indicator: SQLLEN = 0;
        let mut apd = binding(SQL_C_SBIGINT, SQL_SMALLINT);
        apd.value = (&mut value as *mut i64) as usize;
        apd.indicator = (&mut indicator as *mut SQLLEN) as usize;
        // SAFETY: the buffers above outlive the call.
        let error = unsafe { parameter_values(&[(1, apd)]) }.expect_err("out of range");
        assert_eq!(error.sql_state, "22003");
        assert!(!error.message.contains("40000"), "{}", error.message);
    }

    #[test]
    fn tinyint_parameter_accepts_the_reference_range() {
        let mut indicator: SQLLEN = 0;
        for value in [-128_i32, -1, 0, 127, 200, 255] {
            let mut long = value;
            let apd = struct_binding(&mut long, &mut indicator, SQL_C_SLONG, SQL_TINYINT);
            assert_eq!(
                materialize_one(apd).expect("in-range tinyint"),
                value::Kind::Integer(i64::from(value)),
                "SQL_C_SLONG {value}"
            );
            let mut long = value;
            let apd = struct_binding(&mut long, &mut indicator, SQL_C_LONG, SQL_TINYINT);
            assert_eq!(
                materialize_one(apd).expect("in-range tinyint"),
                value::Kind::Integer(i64::from(value)),
                "SQL_C_LONG {value}"
            );
        }
        for value in [-129_i32, 256] {
            let mut long = value;
            let apd = struct_binding(&mut long, &mut indicator, SQL_C_SLONG, SQL_TINYINT);
            assert_eq!(
                materialize_one(apd).unwrap_err().sql_state,
                "22003",
                "value {value}"
            );
        }
        let mut tiny: i8 = -128;
        let apd = struct_binding(&mut tiny, &mut indicator, SQL_C_STINYINT, SQL_TINYINT);
        assert_eq!(
            materialize_one(apd).expect("signed tinyint source"),
            value::Kind::Integer(-128)
        );
        let mut utiny: u8 = 200;
        let apd = struct_binding(&mut utiny, &mut indicator, SQL_C_UTINYINT, SQL_TINYINT);
        assert_eq!(
            materialize_one(apd).expect("unsigned tinyint source"),
            value::Kind::Integer(200)
        );
    }

    #[test]
    fn unsigned_bindings_use_the_full_range() {
        let mut value: u64 = u64::MAX;
        let sentinel = value.to_string();
        let mut indicator: SQLLEN = 0;
        let mut approximate = binding(SQL_C_UBIGINT, SQL_DOUBLE);
        approximate.value = (&mut value as *mut u64) as usize;
        approximate.indicator = (&mut indicator as *mut SQLLEN) as usize;
        // SAFETY: the buffers above outlive the call.
        let parameters = unsafe { parameter_values(&[(1, approximate)]) }.expect("materialize");
        assert!(matches!(
            kind_of(&parameters[0]),
            value::Kind::DoubleValue(_)
        ));

        let mut apd = binding(SQL_C_UBIGINT, SQL_BIGINT);
        apd.value = (&mut value as *mut u64) as usize;
        apd.indicator = (&mut indicator as *mut SQLLEN) as usize;
        // SAFETY: the buffers above outlive the call.
        let error = unsafe { parameter_values(&[(1, apd)]) }.expect_err("signed overflow");
        assert_eq!(error.sql_state, "22003");
        assert!(!error.message.contains(&sentinel), "{}", error.message);
    }

    #[test]
    fn fixed_and_text_timestamp_forms_round_trip_through_text_targets() {
        let mut timestamp = TimestampStruct {
            year: 2024,
            month: 2,
            day: 29,
            hour: 10,
            minute: 30,
            second: 0,
            fraction: 0,
        };
        let mut indicator: SQLLEN = 0;
        let mut apd = binding(SQL_C_TYPE_TIMESTAMP, SQL_VARCHAR);
        apd.value = (&mut timestamp as *mut TimestampStruct) as usize;
        apd.indicator = (&mut indicator as *mut SQLLEN) as usize;
        // SAFETY: the buffers above outlive the call.
        let parameters = unsafe { parameter_values(&[(1, apd)]) }.expect("materialize");
        assert_eq!(
            kind_of(&parameters[0]),
            &value::Kind::Text("2024-02-29 10:30:00".to_owned())
        );
    }

    #[test]
    fn unsupported_c_types_and_data_at_execution_are_unimplemented() {
        let mut data_at_exec: SQLLEN = SQL_DATA_AT_EXEC;
        let mut apd = binding(SQL_C_CHAR, SQL_VARCHAR);
        apd.indicator = (&mut data_at_exec as *mut SQLLEN) as usize;
        // SAFETY: the indicator above outlives the call.
        let error = unsafe { parameter_values(&[(1, apd)]) }.expect_err("data at execution");
        assert_eq!(error.sql_state, "HYC00");
    }

    /// Build a 19-byte `SQL_NUMERIC_STRUCT`: precision and scale bytes, the
    /// sign byte, and a 16-byte little-endian magnitude.
    fn numeric_struct_bytes(precision: u8, scale: i8, sign: u8, value: u128) -> [u8; 19] {
        let mut bytes = [0u8; 19];
        bytes[0] = precision;
        bytes[1] = scale as u8;
        bytes[2] = sign;
        bytes[3..].copy_from_slice(&value.to_le_bytes());
        bytes
    }

    #[test]
    fn numeric_struct_decodes_the_little_endian_magnitude() {
        let bytes = numeric_struct_bytes(0, 0, 1, 12_345);
        let decoded = decode_numeric(&bytes, 0).expect("decode");
        assert_eq!(decoded.unscaled, 12_345);
        assert_eq!(decoded.scale, 0);
    }

    #[test]
    fn numeric_struct_ignores_its_precision_and_scale_bytes() {
        // The struct's precision (9) and scale (7) bytes are ignored for input;
        // the source scale comes from the APD.
        let bytes = numeric_struct_bytes(9, 7, 1, 12_345);
        let decoded = decode_numeric(&bytes, 2).expect("decode");
        assert_eq!(decoded.unscaled, 12_345);
        assert_eq!(decoded.scale, 2);

        let mut buffer = bytes.to_vec();
        let mut indicator: SQLLEN = buffer.len() as SQLLEN;
        let mut apd = byte_binding(&mut buffer, &mut indicator, SQL_C_NUMERIC, SQL_NUMERIC);
        apd.source_scale = 2;
        apd.decimal_digits = 2;
        apd.column_size = 5;
        assert_eq!(
            materialize_one(apd).expect("numeric -> decimal"),
            value::Kind::DecimalValue(DecimalValue {
                unscaled: 12_345,
                scale: 2,
                unscaled_be: Vec::new(),
            })
        );
    }

    #[test]
    fn numeric_struct_sign_zero_is_negative() {
        let bytes = numeric_struct_bytes(0, 0, 0, 12_345);
        let decoded = decode_numeric(&bytes, 0).expect("decode");
        assert_eq!(decoded.unscaled, -12_345);
    }

    #[test]
    fn numeric_struct_zero_magnitude_is_zero() {
        for sign in [0u8, 1] {
            let bytes = numeric_struct_bytes(0, 0, sign, 0);
            let decoded = decode_numeric(&bytes, 0).expect("decode");
            assert_eq!(decoded.unscaled, 0);
        }
    }

    #[test]
    fn numeric_struct_rejects_a_magnitude_beyond_i128() {
        // Fits the 16-byte magnitude but not the signed 128-bit domain.
        let bytes = numeric_struct_bytes(0, 0, 1, u128::MAX);
        let error = decode_numeric(&bytes, 0).expect_err("beyond i128");
        assert_eq!(error.sql_state, "22003");
    }

    #[test]
    fn numeric_struct_uses_the_apd_scale() {
        let bytes = numeric_struct_bytes(0, 0, 1, 12_345);
        assert_eq!(decode_numeric(&bytes, 0).expect("scale 0").scale, 0);
        assert_eq!(decode_numeric(&bytes, 2).expect("scale 2").scale, 2);
    }

    #[test]
    fn numeric_struct_reads_nineteen_bytes_whatever_the_indicator() {
        let mut buffer = numeric_struct_bytes(0, 0, 1, 12_345).to_vec();
        // A zero indicator would mean a zero-length character value; the
        // numeric reader ignores the length and reads the full struct.
        let mut indicator: SQLLEN = 0;
        let apd = byte_binding(&mut buffer, &mut indicator, SQL_C_NUMERIC, SQL_NUMERIC);
        assert_eq!(
            materialize_one(apd).expect("indicator ignored"),
            value::Kind::DecimalValue(DecimalValue {
                unscaled: 12_345,
                scale: 0,
                unscaled_be: Vec::new(),
            })
        );
    }

    #[test]
    fn numeric_struct_decodes_assembled_data_at_execution_bytes() {
        let bytes = numeric_struct_bytes(0, 0, 1, 12_345);
        let mut apd = binding(SQL_C_NUMERIC, SQL_NUMERIC);
        apd.source_scale = 2;
        // SAFETY: the buffer holds the full 19-byte struct the state machine
        // stores for this C type.
        let input = unsafe { input_from_bytes(&apd, &bytes) }.expect("decode chunks");
        let InputValue::Numeric(raw) = input else {
            panic!("expected a numeric input");
        };
        assert_eq!(raw.bytes, bytes);
        assert_eq!(raw.source_scale, 2);
        let decoded = decode_numeric(&raw.bytes, raw.source_scale).expect("decode");
        assert_eq!(decoded.unscaled, 12_345);
        assert_eq!(decoded.scale, 2);
    }

    #[test]
    fn decimal_bindings_apply_the_scale_and_precision() {
        let mut value: i64 = 123;
        let mut indicator: SQLLEN = 0;
        let mut apd = binding(SQL_C_SBIGINT, SQL_DECIMAL);
        apd.value = (&mut value as *mut i64) as usize;
        apd.indicator = (&mut indicator as *mut SQLLEN) as usize;
        apd.column_size = 5;
        apd.decimal_digits = 2;
        // SAFETY: the buffers above outlive the call.
        let parameters = unsafe { parameter_values(&[(1, apd)]) }.expect("materialize");
        assert_eq!(
            kind_of(&parameters[0]),
            &value::Kind::DecimalValue(DecimalValue {
                unscaled: 12_300,
                scale: 2,
                unscaled_be: Vec::new(),
            })
        );
    }

    #[test]
    fn aggregate_parameter_size_is_capped_before_the_frame() {
        // `parameter_values` runs before the execute request is built, so an
        // `Err` here means no frame is written and no late framing error.
        const TEXT: usize = 1 << 20;

        fn text_bindings(
            text: &mut [u8],
            indicator: &mut SQLLEN,
            count: usize,
        ) -> Vec<(usize, ParameterBinding)> {
            (1..=count)
                .map(|number| {
                    let mut apd = binding(SQL_C_CHAR, SQL_VARCHAR);
                    apd.value = text.as_mut_ptr() as usize;
                    apd.buffer_length = text.len() as SQLLEN;
                    apd.indicator = (indicator as *mut SQLLEN) as usize;
                    (number, apd)
                })
                .collect()
        }

        let mut text = vec![b'a'; TEXT];
        let mut indicator: SQLLEN = TEXT as SQLLEN;

        let bindings = text_bindings(&mut text, &mut indicator, 63);
        // SAFETY: the shared buffers above outlive the call.
        let parameters = unsafe { parameter_values(&bindings) }.expect("under the aggregate cap");
        assert_eq!(parameters.len(), 63);

        let bindings = text_bindings(&mut text, &mut indicator, 65);
        // SAFETY: the shared buffers above outlive the call.
        let error = unsafe { parameter_values(&bindings) }.expect_err("over the aggregate cap");
        assert_eq!(error.sql_state, "HY090");
    }

    #[test]
    fn the_parameter_budget_subtracts_the_request_reserve() {
        // 60 MiB of parameters fit the 64 MiB transport bound, but not once
        // the execute skeleton reserves another 5 MiB.
        const TEXT: usize = 1 << 20;

        let mut text = vec![b'a'; TEXT];
        let mut indicator: SQLLEN = TEXT as SQLLEN;
        let mut apd = binding(SQL_C_CHAR, SQL_VARCHAR);
        apd.value = text.as_mut_ptr() as usize;
        apd.buffer_length = text.len() as SQLLEN;
        apd.indicator = (&mut indicator as *mut SQLLEN) as usize;
        let bindings: Vec<(usize, ParameterBinding)> = (1..=60).map(|n| (n, apd)).collect();

        // SAFETY: the shared buffers above outlive both calls.
        unsafe { parameter_values_with_capabilities(&bindings, false, 0) }
            .expect("under the transport bound");

        // SAFETY: as above.
        let error = unsafe { parameter_values_with_capabilities(&bindings, false, 5 * (1 << 20)) }
            .expect_err("the reserve leaves too little room");
        assert_eq!(error.sql_state, "HY090");
        assert_eq!(
            error.message,
            "the bound parameters exceed the 64 MiB request limit"
        );
    }

    fn character_binding(
        buffer: &mut Vec<u8>,
        indicator: &mut SQLLEN,
        parameter_type: SQLSMALLINT,
        column_size: SQLLEN,
        decimal_digits: SQLLEN,
    ) -> ParameterBinding {
        let mut apd = binding(SQL_C_CHAR, parameter_type);
        apd.value = buffer.as_mut_ptr() as usize;
        apd.buffer_length = buffer.len() as SQLLEN;
        apd.indicator = (indicator as *mut SQLLEN) as usize;
        apd.column_size = column_size;
        apd.decimal_digits = decimal_digits;
        apd
    }

    /// A `SQL_C_WCHAR` binding over a UTF-16LE byte buffer whose indicator is a
    /// byte count.
    fn wide_character_binding(
        buffer: &mut Vec<u8>,
        indicator: &mut SQLLEN,
        parameter_type: SQLSMALLINT,
        column_size: SQLLEN,
    ) -> ParameterBinding {
        let mut apd = binding(SQL_C_WCHAR, parameter_type);
        apd.value = buffer.as_mut_ptr() as usize;
        apd.buffer_length = buffer.len() as SQLLEN;
        apd.indicator = (indicator as *mut SQLLEN) as usize;
        apd.column_size = column_size;
        apd
    }

    /// The UTF-16LE bytes of `text`, one 16-bit unit per character.
    fn wide_bytes(text: &str) -> Vec<u8> {
        text.encode_utf16().flat_map(u16::to_le_bytes).collect()
    }

    fn decimal_text_result(
        text: &str,
        column_size: SQLLEN,
        decimal_digits: SQLLEN,
    ) -> Result<DecimalValue, ConvertError> {
        let mut buffer = text.as_bytes().to_vec();
        buffer.push(0);
        let mut indicator: SQLLEN = text.len() as SQLLEN;
        let apd = character_binding(
            &mut buffer,
            &mut indicator,
            SQL_DECIMAL,
            column_size,
            decimal_digits,
        );
        // SAFETY: the buffers above outlive the call.
        let parameters = unsafe { parameter_values(&[(1, apd)]) }?;
        match kind_of(&parameters[0]) {
            value::Kind::DecimalValue(decimal) => Ok(decimal.clone()),
            other => panic!("expected a decimal, got {other:?}"),
        }
    }

    fn timestamp_text_result(
        text: &str,
        parameter_type: SQLSMALLINT,
        decimal_digits: SQLLEN,
    ) -> Result<TimestampValue, ConvertError> {
        let mut buffer = text.as_bytes().to_vec();
        buffer.push(0);
        let mut indicator: SQLLEN = text.len() as SQLLEN;
        let apd = character_binding(
            &mut buffer,
            &mut indicator,
            parameter_type,
            text.len() as SQLLEN,
            decimal_digits,
        );
        // SAFETY: the buffers above outlive the call.
        let parameters = unsafe { parameter_values(&[(1, apd)]) }?;
        match kind_of(&parameters[0]) {
            value::Kind::Timestamp(timestamp) => Ok(*timestamp),
            other => panic!("expected a timestamp, got {other:?}"),
        }
    }

    #[test]
    fn character_decimal_text_converts_at_the_bound_precision_and_scale() {
        assert_eq!(
            decimal_text_result("1234.56", 6, 2).expect("decimal"),
            DecimalValue {
                unscaled: 123_456,
                scale: 2,
                unscaled_be: Vec::new(),
            }
        );
        assert_eq!(
            decimal_text_result("-1234.56", 6, 2).expect("negative decimal"),
            DecimalValue {
                unscaled: -123_456,
                scale: 2,
                unscaled_be: Vec::new(),
            }
        );
        assert_eq!(
            decimal_text_result("3", 3, 2).expect("scale padding"),
            DecimalValue {
                unscaled: 300,
                scale: 2,
                unscaled_be: Vec::new(),
            }
        );
        assert_eq!(
            decimal_text_result("1.5E2", 4, 1).expect("approximate literal"),
            DecimalValue {
                unscaled: 1_500,
                scale: 1,
                unscaled_be: Vec::new(),
            }
        );
        for (text, column_size, decimal_digits, expected) in [
            (
                " 3 ",
                2,
                0,
                DecimalValue {
                    unscaled: 3,
                    scale: 0,
                    unscaled_be: Vec::new(),
                },
            ),
            (
                "+3",
                2,
                0,
                DecimalValue {
                    unscaled: 3,
                    scale: 0,
                    unscaled_be: Vec::new(),
                },
            ),
            (
                "-3",
                2,
                0,
                DecimalValue {
                    unscaled: -3,
                    scale: 0,
                    unscaled_be: Vec::new(),
                },
            ),
            (
                ".5",
                1,
                1,
                DecimalValue {
                    unscaled: 5,
                    scale: 1,
                    unscaled_be: Vec::new(),
                },
            ),
            (
                "5.",
                2,
                0,
                DecimalValue {
                    unscaled: 5,
                    scale: 0,
                    unscaled_be: Vec::new(),
                },
            ),
            (
                "+3.5",
                2,
                1,
                DecimalValue {
                    unscaled: 35,
                    scale: 1,
                    unscaled_be: Vec::new(),
                },
            ),
        ] {
            assert_eq!(
                decimal_text_result(text, column_size, decimal_digits).expect(text),
                expected
            );
        }
    }

    #[test]
    fn character_decimal_text_states_follow_the_character_table() {
        assert_eq!(
            decimal_text_result("1234.56", 6, 1)
                .expect_err("fractional truncation")
                .sql_state,
            "22001"
        );
        assert_eq!(
            decimal_text_result("3.56", 3, 1)
                .expect_err("fractional truncation")
                .sql_state,
            "22001"
        );
        assert_eq!(
            decimal_text_result("12345", 4, 0)
                .expect_err("whole-digit loss")
                .sql_state,
            "22001"
        );
        assert_eq!(
            decimal_text_result("123456789012345678901234567890123456789", 38, 0)
                .expect_err("out of range")
                .sql_state,
            "22003"
        );
        for text in ["abc", "12x", "1.2.3", "1e", "", "   "] {
            assert_eq!(
                decimal_text_result(text, 5, 2).expect_err(text).sql_state,
                "22018"
            );
        }

        // A huge exponent must not overflow the scale arithmetic: a positive
        // one is outside the representable domain and a negative one loses
        // every fractional digit.
        let huge_positive = format!("1E{}", "9".repeat(40));
        assert_eq!(
            decimal_text_result(&huge_positive, 38, 0)
                .expect_err("huge positive exponent")
                .sql_state,
            "22003"
        );
        let huge_negative = format!("1E-{}", "9".repeat(40));
        assert_eq!(
            decimal_text_result(&huge_negative, 38, 0)
                .expect_err("huge negative exponent")
                .sql_state,
            "22001"
        );

        // `i64::MIN` is representable; its positive magnitude is not.
        assert_eq!(
            decimal_text_result("-9223372036854775808", 19, 0).expect("i64::MIN decimal"),
            DecimalValue {
                unscaled: i64::MIN,
                scale: 0,
                unscaled_be: Vec::new(),
            }
        );
        assert_eq!(
            decimal_text_result("9223372036854775808", 19, 0)
                .expect_err("i64::MAX plus one")
                .sql_state,
            "22003"
        );
    }

    #[test]
    fn numeric_exponent_cap_covers_the_parameter_size_bound() {
        assert!(MAX_NUMERIC_EXPONENT as usize > MAX_PARAMETER_BYTES);
    }

    #[test]
    fn character_timestamp_text_accepts_the_reference_literals() {
        let timestamp = timestamp_text_result("2024-02-29 10:30:00", SQL_TYPE_TIMESTAMP, 0)
            .expect("timestamp literal");
        assert_eq!(
            (
                timestamp.year,
                timestamp.month,
                timestamp.day,
                timestamp.hour,
                timestamp.minute,
                timestamp.second,
                timestamp.nanosecond,
            ),
            (2024, 2, 29, 10, 30, 0, 0)
        );

        let fractional = timestamp_text_result("2024-02-29 10:30:00.123456", SQL_TYPE_TIMESTAMP, 6)
            .expect("fractional seconds");
        assert_eq!(fractional.nanosecond, 123_456_000);

        let date =
            timestamp_text_result("2024-02-29", SQL_TYPE_TIMESTAMP, 0).expect("date literal");
        assert_eq!(
            (date.year, date.month, date.day, date.hour, date.nanosecond),
            (2024, 2, 29, 0, 0)
        );

        let time = timestamp_text_result("10:30:00", SQL_TYPE_TIMESTAMP, 0).expect("time literal");
        assert_eq!((time.hour, time.minute, time.second), (10, 30, 0));
        assert!((1..=9999).contains(&time.year));

        let blanked = timestamp_text_result("  2024-02-29 10:30:00  ", SQL_TYPE_TIMESTAMP, 0)
            .expect("surrounding blanks");
        assert_eq!(blanked.day, 29);

        let concise =
            timestamp_text_result("2024-02-29 10:30:00", SQL_TIMESTAMP, 0).expect("concise");
        assert_eq!(concise.year, 2024);
    }

    #[test]
    fn character_timestamp_text_error_states_follow_the_character_table() {
        assert_eq!(
            timestamp_text_result("2024-02-29 10:30:00.123456", SQL_TYPE_TIMESTAMP, 3)
                .expect_err("six fractional digits")
                .sql_state,
            "22008"
        );
        assert_eq!(
            timestamp_text_result("2024-02-29 10:30:00.1", SQL_TYPE_TIMESTAMP, 0)
                .expect_err("one fractional digit")
                .sql_state,
            "22008"
        );
        for text in [
            "not-a-timestamp",
            "2024/02/29 10:30:00",
            "2024-02-29T10:30:00",
            "2024-02-30 10:30:00",
            "2024-13-01 00:00:00",
            "2024-02-29 24:00:00",
            "2024-02-29 10:60:00",
        ] {
            assert_eq!(
                timestamp_text_result(text, SQL_TYPE_TIMESTAMP, 0)
                    .expect_err(text)
                    .sql_state,
                "22018"
            );
        }
    }

    #[test]
    fn an_absent_output_record_writes_null_data_and_leaves_the_buffer_untouched() {
        let mut buffer = b"keep\0".to_vec();
        let mut indicator: SQLLEN = 5;
        let mut apd = binding(SQL_C_CHAR, SQL_VARCHAR);
        apd.parameter_kind = SQL_PARAM_INPUT_OUTPUT;
        apd.value = buffer.as_mut_ptr() as usize;
        apd.buffer_length = buffer.len() as SQLLEN;
        apd.indicator = (&mut indicator as *mut SQLLEN) as usize;

        // SAFETY: the buffers above outlive the call.
        let warning = unsafe { write_output_parameters(&[(1, apd)], &[]) }.expect("write back");

        assert_eq!(warning, None);
        assert_eq!(indicator, SQL_NULL_DATA);
        assert_eq!(buffer, b"keep\0");
    }

    #[test]
    fn a_both_null_output_binding_is_discarded_without_writing() {
        let mut apd = binding(SQL_C_CHAR, SQL_VARCHAR);
        apd.parameter_kind = SQL_PARAM_OUTPUT;
        apd.value = 0;
        apd.indicator = 0;

        // SAFETY: a both-null discard binding dereferences no pointer.
        let warning = unsafe { write_output_parameters(&[(1, apd)], &[]) }.expect("discard");

        assert_eq!(warning, None);
    }

    #[test]
    fn an_output_binding_with_a_null_indicator_writes_the_value_without_an_indicator() {
        let mut buffer = b"keep\0".to_vec();
        let mut apd = binding(SQL_C_CHAR, SQL_VARCHAR);
        apd.parameter_kind = SQL_PARAM_OUTPUT;
        apd.value = buffer.as_mut_ptr() as usize;
        apd.buffer_length = buffer.len() as SQLLEN;
        apd.indicator = 0;
        let outputs = [OutputParameter {
            number: 1,
            value: Some(Cell {
                null: false,
                value: Some(Value {
                    kind: Some(value::Kind::Text("out".to_owned())),
                }),
            }),
        }];

        // SAFETY: the value buffer outlives the call; the null indicator is
        // never written.
        let warning =
            unsafe { write_output_parameters(&[(1, apd)], &outputs) }.expect("write back");

        assert_eq!(warning, None);
        assert_eq!(&buffer[..4], b"out\0");
    }

    #[test]
    fn a_null_output_cell_with_a_null_indicator_is_22002() {
        let mut buffer = [0xAAu8; 16];
        let mut apd = binding(SQL_C_CHAR, SQL_VARCHAR);
        apd.parameter_kind = SQL_PARAM_OUTPUT;
        apd.value = buffer.as_mut_ptr() as usize;
        apd.buffer_length = buffer.len() as SQLLEN;
        apd.indicator = 0;
        let outputs = [OutputParameter {
            number: 1,
            value: Some(Cell {
                null: true,
                value: None,
            }),
        }];

        // SAFETY: the value buffer outlives the call; the null indicator is
        // never written.
        let error = unsafe { write_output_parameters(&[(1, apd)], &outputs) }
            .expect_err("a NULL output needs an indicator");

        assert_eq!(error.sql_state, "22002");
        assert_eq!(buffer, [0xAAu8; 16], "22002 writes nothing");
    }

    #[test]
    fn an_absent_output_record_with_a_null_indicator_is_22002() {
        let mut buffer = [0xAAu8; 16];
        let mut apd = binding(SQL_C_CHAR, SQL_VARCHAR);
        apd.parameter_kind = SQL_PARAM_INPUT_OUTPUT;
        apd.value = buffer.as_mut_ptr() as usize;
        apd.buffer_length = buffer.len() as SQLLEN;
        apd.indicator = 0;

        // SAFETY: the value buffer outlives the call; the null indicator is
        // never written.
        let error = unsafe { write_output_parameters(&[(1, apd)], &[]) }
            .expect_err("an absent output needs an indicator");

        assert_eq!(error.sql_state, "22002");
        assert_eq!(buffer, [0xAAu8; 16], "22002 writes nothing");
    }

    #[test]
    fn a_malformed_output_cell_is_a_protocol_error() {
        let mut buffer = b"keep\0".to_vec();
        let mut indicator: SQLLEN = 5;
        let mut apd = binding(SQL_C_CHAR, SQL_VARCHAR);
        apd.parameter_kind = SQL_PARAM_OUTPUT;
        apd.value = buffer.as_mut_ptr() as usize;
        apd.buffer_length = buffer.len() as SQLLEN;
        apd.indicator = (&mut indicator as *mut SQLLEN) as usize;
        let outputs = [OutputParameter {
            number: 1,
            value: Some(Cell {
                null: false,
                value: None,
            }),
        }];

        // SAFETY: the buffers above outlive the call.
        let error =
            unsafe { write_output_parameters(&[(1, apd)], &outputs) }.expect_err("malformed cell");

        assert_eq!(error.sql_state, "HY000");
        assert_eq!(buffer, b"keep\0");
    }

    #[test]
    fn an_output_binding_with_an_odbc2_numeric_c_type_writes_the_signed_layout() {
        let outputs = [OutputParameter {
            number: 1,
            value: Some(Cell {
                null: false,
                value: Some(Value {
                    kind: Some(value::Kind::Integer(7)),
                }),
            }),
        }];
        // 4/5/-6 keep their identifier in the descriptor but write back the
        // SQL_C_SLONG/SSHORT/STINYINT layout.
        for (value_type, expected) in [
            (SQL_C_LONG, &[7u8, 0, 0, 0][..]),
            (SQL_C_SHORT, &[7u8, 0][..]),
            (SQL_C_TINYINT, &[7u8][..]),
        ] {
            let mut buffer = [0u8; 4];
            let mut indicator: SQLLEN = 0;
            let mut apd = byte_binding(&mut buffer, &mut indicator, value_type, SQL_INTEGER);
            apd.parameter_kind = SQL_PARAM_OUTPUT;

            // SAFETY: the value buffer and indicator above outlive the call.
            let warning = unsafe { write_output_parameters(&[(1, apd)], &outputs) }
                .expect("4/5/-6 have an output conversion");

            assert_eq!(warning, None, "C type {value_type}");
            assert_eq!(
                &buffer[..expected.len()],
                expected,
                "C type {value_type} writes the signed layout"
            );
            assert_eq!(indicator, expected.len() as SQLLEN, "C type {value_type}");
        }
    }

    #[test]
    #[allow(clippy::too_many_lines)]
    fn sql_c_default_resolves_to_the_bound_sql_type_default_c_type() {
        let mut text = b"3\0".to_vec();
        let mut indicator: SQLLEN = 1;
        let mut apd = byte_binding(&mut text, &mut indicator, SQL_C_DEFAULT, SQL_VARCHAR);
        apd.column_size = 20;
        assert_eq!(
            materialize_one(apd).expect("varchar default"),
            value::Kind::Text("3".to_owned())
        );

        let mut wide = wide_bytes("3");
        wide.extend_from_slice(&[0, 0]);
        let mut indicator: SQLLEN = 2;
        let mut apd = byte_binding(&mut wide, &mut indicator, SQL_C_DEFAULT, SQL_WVARCHAR);
        apd.column_size = 20;
        assert_eq!(
            materialize_one(apd).expect("wvarchar default"),
            value::Kind::Text("3".to_owned())
        );

        let mut small: i16 = 3;
        let mut indicator: SQLLEN = 0;
        let apd = struct_binding(&mut small, &mut indicator, SQL_C_DEFAULT, SQL_SMALLINT);
        assert_eq!(
            materialize_one(apd).expect("smallint default"),
            value::Kind::Integer(3)
        );

        let mut tiny: i8 = 3;
        let mut indicator: SQLLEN = 0;
        let apd = struct_binding(&mut tiny, &mut indicator, SQL_C_DEFAULT, SQL_TINYINT);
        assert_eq!(
            materialize_one(apd).expect("tinyint default"),
            value::Kind::Integer(3)
        );

        let mut big: i64 = 3;
        let mut indicator: SQLLEN = 0;
        let apd = struct_binding(&mut big, &mut indicator, SQL_C_DEFAULT, SQL_BIGINT);
        assert_eq!(
            materialize_one(apd).expect("bigint default"),
            value::Kind::Integer(3)
        );

        for (sql_type, expected) in [(SQL_DECIMAL, "12.34"), (SQL_NUMERIC, "12.34")] {
            let mut decimal = expected.as_bytes().to_vec();
            decimal.push(0);
            let mut indicator: SQLLEN = expected.len() as SQLLEN;
            let mut apd = byte_binding(&mut decimal, &mut indicator, SQL_C_DEFAULT, sql_type);
            apd.column_size = 6;
            apd.decimal_digits = 2;
            assert_eq!(
                materialize_one(apd).expect("decimal default"),
                value::Kind::DecimalValue(DecimalValue {
                    unscaled: 1_234,
                    scale: 2,
                    unscaled_be: Vec::new(),
                })
            );
        }

        let mut real: f32 = 3.0;
        let mut indicator: SQLLEN = 0;
        let apd = struct_binding(&mut real, &mut indicator, SQL_C_DEFAULT, SQL_REAL);
        assert_eq!(
            materialize_one(apd).expect("real default"),
            value::Kind::DoubleValue(3.0)
        );

        for sql_type in [SQL_FLOAT, SQL_DOUBLE] {
            let mut double: f64 = 3.0;
            let mut indicator: SQLLEN = 0;
            let apd = struct_binding(&mut double, &mut indicator, SQL_C_DEFAULT, sql_type);
            assert_eq!(
                materialize_one(apd).expect("approximate default"),
                value::Kind::DoubleValue(3.0)
            );
        }

        let mut bit = [1u8];
        let mut indicator: SQLLEN = 0;
        let apd = byte_binding(&mut bit, &mut indicator, SQL_C_DEFAULT, SQL_BIT);
        assert_eq!(
            materialize_one(apd).expect("bit default"),
            value::Kind::Bit(true)
        );

        for sql_type in [SQL_BINARY, SQL_VARBINARY] {
            let mut binary = [1u8, 2, 3, 4];
            let mut indicator: SQLLEN = 4;
            let mut apd = byte_binding(&mut binary, &mut indicator, SQL_C_DEFAULT, sql_type);
            apd.column_size = 4;
            assert_eq!(
                materialize_one(apd).expect("binary default"),
                value::Kind::Binary(vec![1, 2, 3, 4])
            );
        }

        let mut date = DateStruct {
            year: 2024,
            month: 2,
            day: 29,
        };
        let mut indicator: SQLLEN = 0;
        let apd = struct_binding(&mut date, &mut indicator, SQL_C_DEFAULT, SQL_TYPE_DATE);
        assert_eq!(
            materialize_one(apd).expect("date default"),
            value::Kind::Date(DateValue {
                year: 2024,
                month: 2,
                day: 29,
            })
        );

        let mut time = TimeStruct {
            hour: 10,
            minute: 30,
            second: 0,
        };
        let mut indicator: SQLLEN = 0;
        let apd = struct_binding(&mut time, &mut indicator, SQL_C_DEFAULT, SQL_TYPE_TIME);
        assert_eq!(
            materialize_one(apd).expect("time default"),
            value::Kind::Time(TimeValue {
                hour: 10,
                minute: 30,
                second: 0,
                nanosecond: 0,
            })
        );

        let mut timestamp = TimestampStruct {
            year: 2024,
            month: 2,
            day: 29,
            hour: 10,
            minute: 30,
            second: 0,
            fraction: 0,
        };
        let mut indicator: SQLLEN = 0;
        let apd = struct_binding(
            &mut timestamp,
            &mut indicator,
            SQL_C_DEFAULT,
            SQL_TYPE_TIMESTAMP,
        );
        assert_eq!(
            materialize_one(apd).expect("timestamp default"),
            value::Kind::Timestamp(TimestampValue {
                year: 2024,
                month: 2,
                day: 29,
                hour: 10,
                minute: 30,
                second: 0,
                nanosecond: 0,
            })
        );

        let mut guid = GUID_STRUCT;
        let mut indicator: SQLLEN = 16;
        let mut apd = byte_binding(&mut guid, &mut indicator, SQL_C_DEFAULT, SQL_GUID);
        apd.column_size = 16;
        assert_eq!(
            materialize_one(apd).expect("guid default"),
            value::Kind::Binary(GUID_CANONICAL.to_vec())
        );

        let mut interval = interval_struct(1, 0, [1, 0, 0, 0, 0]);
        let mut indicator: SQLLEN = 28;
        let apd = byte_binding(
            &mut interval,
            &mut indicator,
            SQL_C_DEFAULT,
            SQL_INTERVAL_YEAR,
        );
        assert_eq!(
            materialize_one(apd).expect("interval default"),
            value::Kind::Text("1".to_owned())
        );

        let mut unknown = [1u8];
        let mut indicator: SQLLEN = 0;
        let apd = byte_binding(&mut unknown, &mut indicator, SQL_C_DEFAULT, 1234);
        assert_eq!(
            materialize_one(apd).unwrap_err().sql_state,
            "HYC00",
            "an SQL type with no default C type"
        );
    }

    #[test]
    fn output_write_back_gate_defers_to_the_sql_to_c_matrix() {
        fn output(kind: value::Kind) -> [OutputParameter; 1] {
            [OutputParameter {
                number: 1,
                value: Some(Cell {
                    null: false,
                    value: Some(Value { kind: Some(kind) }),
                }),
            }]
        }

        // SQL_C_BINARY.
        let mut binary = [0u8; 4];
        let mut indicator: SQLLEN = 0;
        let mut apd = byte_binding(&mut binary, &mut indicator, SQL_C_BINARY, SQL_VARBINARY);
        apd.parameter_kind = SQL_PARAM_OUTPUT;
        let outputs = output(value::Kind::Binary(vec![1, 2, 3, 4]));
        // SAFETY: the buffers above outlive the call.
        assert_eq!(
            unsafe { write_output_parameters(&[(1, apd)], &outputs) }.expect("binary output"),
            None
        );
        assert_eq!(binary, [1, 2, 3, 4]);
        assert_eq!(indicator, 4);

        // SQL_C_NUMERIC writes the 19-byte SQL_NUMERIC_STRUCT.
        let mut numeric = [0xAAu8; 19];
        let mut indicator: SQLLEN = 0;
        let mut apd = byte_binding(&mut numeric, &mut indicator, SQL_C_NUMERIC, SQL_INTEGER);
        apd.parameter_kind = SQL_PARAM_OUTPUT;
        let outputs = output(value::Kind::Integer(7));
        // SAFETY: the buffers above outlive the call.
        assert_eq!(
            unsafe { write_output_parameters(&[(1, apd)], &outputs) }.expect("numeric output"),
            None
        );
        assert_eq!(indicator, 19);
        assert_eq!(&numeric[..4], &[38, 0, 1, 7]);

        // SQL_C_GUID writes the 16-byte SQLGUID struct.
        let mut guid = [0xAAu8; 16];
        let mut indicator: SQLLEN = 0;
        let mut apd = byte_binding(&mut guid, &mut indicator, SQL_C_GUID, SQL_GUID);
        apd.parameter_kind = SQL_PARAM_OUTPUT;
        let outputs = output(value::Kind::Binary(GUID_CANONICAL.to_vec()));
        // SAFETY: the buffers above outlive the call.
        assert_eq!(
            unsafe { write_output_parameters(&[(1, apd)], &outputs) }.expect("guid output"),
            None
        );
        assert_eq!(guid, GUID_STRUCT);
        assert_eq!(indicator, 16);

        // An interval C target writes the 28-byte SQL_INTERVAL_STRUCT.
        let mut interval = [0u8; 28];
        let mut indicator: SQLLEN = 0;
        let mut apd = byte_binding(
            &mut interval,
            &mut indicator,
            SQL_C_INTERVAL_YEAR,
            SQL_VARCHAR,
        );
        apd.parameter_kind = SQL_PARAM_OUTPUT;
        let outputs = output(value::Kind::Text("INTERVAL '63' YEAR".to_owned()));
        // SAFETY: the buffers above outlive the call.
        assert_eq!(
            unsafe { write_output_parameters(&[(1, apd)], &outputs) }.expect("interval output"),
            None
        );
        assert_eq!(interval, interval_struct(1, 0, [63, 0, 0, 0, 0]));
        assert_eq!(indicator, 28);

        // SQL_C_DEFAULT resolves to the bound SQL type's default C type.
        let mut integer = [0u8; 4];
        let mut indicator: SQLLEN = 0;
        let mut apd = byte_binding(&mut integer, &mut indicator, SQL_C_DEFAULT, SQL_INTEGER);
        apd.parameter_kind = SQL_PARAM_OUTPUT;
        let outputs = output(value::Kind::Integer(7));
        // SAFETY: the buffers above outlive the call.
        assert_eq!(
            unsafe { write_output_parameters(&[(1, apd)], &outputs) }.expect("default output"),
            None
        );
        assert_eq!(integer, 7i32.to_ne_bytes());
        assert_eq!(indicator, 4);

        let mut text = [0u8; 8];
        let mut indicator: SQLLEN = 0;
        let mut apd = byte_binding(&mut text, &mut indicator, SQL_C_DEFAULT, SQL_VARCHAR);
        apd.buffer_length = text.len() as SQLLEN;
        apd.parameter_kind = SQL_PARAM_OUTPUT;
        let outputs = output(value::Kind::Text("hi".to_owned()));
        // SAFETY: the buffers above outlive the call.
        assert_eq!(
            unsafe { write_output_parameters(&[(1, apd)], &outputs) }.expect("default char output"),
            None
        );
        assert_eq!(&text[..3], b"hi\0");
        assert_eq!(indicator, 2);

        // A defined-but-deferred pair is HYC00.
        let mut interval = [0u8; 28];
        let mut indicator: SQLLEN = 0;
        let mut apd = byte_binding(
            &mut interval,
            &mut indicator,
            SQL_C_INTERVAL_YEAR,
            SQL_INTEGER,
        );
        apd.parameter_kind = SQL_PARAM_OUTPUT;
        let outputs = output(value::Kind::Integer(7));
        // SAFETY: the buffer is sized for the interval target.
        assert_eq!(
            unsafe { write_output_parameters(&[(1, apd)], &outputs) }
                .expect_err("deferred pair")
                .sql_state,
            "HYC00"
        );

        // A pair the SQL-to-C matrix does not define is 07006.
        let mut guid = [0u8; 16];
        let mut indicator: SQLLEN = 0;
        let mut apd = byte_binding(&mut guid, &mut indicator, SQL_C_GUID, SQL_INTEGER);
        apd.parameter_kind = SQL_PARAM_OUTPUT;
        let outputs = output(value::Kind::Integer(7));
        // SAFETY: the buffer is sized for the GUID target.
        assert_eq!(
            unsafe { write_output_parameters(&[(1, apd)], &outputs) }
                .expect_err("undefined pair")
                .sql_state,
            "07006"
        );
    }

    #[test]
    fn sqlsetpos_bound_column_numeric_uses_ard_precision_and_scale() {
        fn column(
            target_type: SQLSMALLINT,
            value: usize,
            buffer_length: SQLLEN,
            indicator: usize,
        ) -> ColumnBinding {
            ColumnBinding {
                target_type,
                target_value: value,
                buffer_length,
                indicator,
                octet_length: indicator,
            }
        }
        fn kind(cell: &Cell) -> &value::Kind {
            cell.value
                .as_ref()
                .and_then(|value| value.kind.as_ref())
                .expect("a typed cell")
        }

        // ARD precision 5 / scale 2 governs over the struct's precision and
        // scale bytes: magnitude 12345 becomes decimal 123.45.
        let mut numeric = numeric_struct_bytes(9, 7, 1, 12_345);
        let mut indicator: SQLLEN = 19;
        let binding = column(
            SQL_C_NUMERIC,
            numeric.as_mut_ptr() as usize,
            numeric.len() as SQLLEN,
            (&mut indicator as *mut SQLLEN) as usize,
        );
        // SAFETY: the numeric struct and indicator outlive the call.
        let cell: flex_odbc_proto::Cell =
            unsafe { bound_column_value(&binding, SQL_DECIMAL, 5, 2, 5, 2) }
                .expect("ARD scale")
                .into();
        assert_eq!(
            kind(&cell),
            &value::Kind::DecimalValue(DecimalValue {
                unscaled: 12_345,
                scale: 2,
                unscaled_be: Vec::new(),
            })
        );

        // With the ARD unset the defaults 38/0 govern; the struct's pbyte 9 and
        // sbyte 7 are ignored.
        let mut indicator: SQLLEN = 19;
        let binding = column(
            SQL_C_NUMERIC,
            numeric.as_mut_ptr() as usize,
            numeric.len() as SQLLEN,
            (&mut indicator as *mut SQLLEN) as usize,
        );
        // SAFETY: the numeric struct and indicator outlive the call.
        let cell: flex_odbc_proto::Cell =
            unsafe { bound_column_value(&binding, SQL_DECIMAL, 38, 0, 38, 0) }
                .expect("defaults")
                .into();
        assert_eq!(
            kind(&cell),
            &value::Kind::DecimalValue(DecimalValue {
                unscaled: 12_345,
                scale: 0,
                unscaled_be: Vec::new(),
            })
        );

        // Whole-digit loss against the target decimal precision is 22003.
        let mut indicator: SQLLEN = 19;
        let binding = column(
            SQL_C_NUMERIC,
            numeric.as_mut_ptr() as usize,
            numeric.len() as SQLLEN,
            (&mut indicator as *mut SQLLEN) as usize,
        );
        // SAFETY: the numeric struct and indicator outlive the call.
        assert_eq!(
            unsafe { bound_column_value(&binding, SQL_DECIMAL, 3, 2, 5, 2) }
                .expect_err("whole-digit loss")
                .sql_state,
            "22003"
        );

        // SQL_C_DEFAULT resolves to SQL_C_SLONG for an INTEGER column.
        let mut integer: i32 = 42;
        let mut indicator: SQLLEN = 0;
        let binding = column(
            SQL_C_DEFAULT,
            (&mut integer as *mut i32) as usize,
            4,
            (&mut indicator as *mut SQLLEN) as usize,
        );
        // SAFETY: the integer and indicator outlive the call.
        let cell: flex_odbc_proto::Cell =
            unsafe { bound_column_value(&binding, SQL_INTEGER, 10, 0, 38, 0) }
                .expect("default")
                .into();
        assert_eq!(kind(&cell), &value::Kind::Integer(42));
    }

    #[test]
    fn data_at_execution_numbers_follow_the_indicator() {
        let mut length_known: SQLLEN = SQL_LEN_DATA_AT_EXEC_OFFSET - 2;
        let mut unknown: SQLLEN = SQL_DATA_AT_EXEC;
        let mut ordinary: SQLLEN = 3;
        let mut first = binding(SQL_C_CHAR, SQL_VARCHAR);
        first.indicator = (&mut length_known as *mut SQLLEN) as usize;
        let mut second = binding(SQL_C_CHAR, SQL_VARCHAR);
        second.indicator = (&mut ordinary as *mut SQLLEN) as usize;
        let mut third = binding(SQL_C_CHAR, SQL_VARCHAR);
        third.indicator = (&mut unknown as *mut SQLLEN) as usize;

        // SAFETY: the indicator cells above outlive the call.
        let numbers = unsafe { data_at_execution_numbers(&[(1, first), (2, second), (3, third)]) };

        assert_eq!(numbers, vec![1, 3]);
    }

    #[test]
    fn assembled_data_at_execution_values_materialize_without_reading_the_binding() {
        // The binding's value pointer is null: a data-at-execution value is
        // assembled from SQLPutData chunks, never read from ParameterValuePtr.
        let mut indicator: SQLLEN = SQL_DATA_AT_EXEC;
        let mut text = binding(SQL_C_CHAR, SQL_VARCHAR);
        text.value = 0;
        text.indicator = (&mut indicator as *mut SQLLEN) as usize;
        let mut wide = binding(SQL_C_WCHAR, SQL_VARCHAR);
        wide.value = 0;
        wide.indicator = (&mut indicator as *mut SQLLEN) as usize;
        let mut null = binding(SQL_C_CHAR, SQL_VARCHAR);
        null.value = 0;
        null.indicator = (&mut indicator as *mut SQLLEN) as usize;

        let mut assembled = BTreeMap::new();
        assembled.insert(1, Some(b"abc".to_vec()));
        // A two-unit character split across two chunks decodes from the
        // concatenated bytes; the trailing odd byte of a broken unit is dropped.
        assembled.insert(2, Some(vec![b'H', 0, b'i', 0, 0xFF]));
        assembled.insert(3, None);

        // SAFETY: the assembled values cover every data-at-execution binding,
        // so their null application buffers are never read.
        let parameters = unsafe {
            parameter_values_with_data_at_execution(
                &[(1, text), (2, wide), (3, null)],
                Some(&assembled),
                false,
                0,
            )
        }
        .expect("materialize");

        assert_eq!(
            kind_of(&parameters[0]),
            &value::Kind::Text("abc".to_owned())
        );
        assert_eq!(kind_of(&parameters[1]), &value::Kind::Text("Hi".to_owned()));
        let cell = parameters[2].value.as_ref().expect("a cell");
        assert!(cell.null);
        assert!(cell.value.is_none());
    }

    #[test]
    fn validation_skips_data_at_execution_bindings() {
        // The data-at-execution binding's buffer is not readable; validation
        // must not touch it.
        let mut data_at_exec: SQLLEN = SQL_DATA_AT_EXEC;
        let mut deferred = binding(SQL_C_CHAR, SQL_VARCHAR);
        deferred.value = 0;
        deferred.indicator = (&mut data_at_exec as *mut SQLLEN) as usize;
        let mut literal = b"4\0".to_vec();
        let mut indicator: SQLLEN = 1;
        let mut integer = binding(SQL_C_CHAR, SQL_INTEGER);
        integer.value = literal.as_mut_ptr() as usize;
        integer.buffer_length = literal.len() as SQLLEN;
        integer.indicator = (&mut indicator as *mut SQLLEN) as usize;

        // SAFETY: the ordinary binding's buffers above outlive the call.
        unsafe { validate_parameter_values(&[(1, deferred), (2, integer)]) }
            .expect("valid non-data-at-execution binding");
    }

    fn struct_binding<T>(
        value: &mut T,
        indicator: &mut SQLLEN,
        value_type: SQLSMALLINT,
        parameter_type: SQLSMALLINT,
    ) -> ParameterBinding {
        let mut apd = binding(value_type, parameter_type);
        apd.value = (value as *mut T) as usize;
        apd.buffer_length = std::mem::size_of::<T>() as SQLLEN;
        apd.indicator = (indicator as *mut SQLLEN) as usize;
        apd
    }

    fn byte_binding(
        bytes: &mut [u8],
        indicator: &mut SQLLEN,
        value_type: SQLSMALLINT,
        parameter_type: SQLSMALLINT,
    ) -> ParameterBinding {
        let mut apd = binding(value_type, parameter_type);
        apd.value = bytes.as_mut_ptr() as usize;
        apd.buffer_length = bytes.len() as SQLLEN;
        apd.indicator = (indicator as *mut SQLLEN) as usize;
        apd
    }

    fn guid_apd(
        bytes: &mut [u8],
        indicator: &mut SQLLEN,
        parameter_type: SQLSMALLINT,
        column_size: SQLLEN,
    ) -> ParameterBinding {
        let mut apd = byte_binding(bytes, indicator, SQL_C_GUID, parameter_type);
        apd.column_size = column_size;
        apd
    }

    fn struct_bytes<T>(value: &T) -> Vec<u8> {
        // SAFETY: the C structures here are plain-old-data; the slice covers
        // the value and no padding is read back.
        unsafe {
            std::slice::from_raw_parts((value as *const T).cast::<u8>(), std::mem::size_of::<T>())
                .to_vec()
        }
    }

    fn materialize_one(apd: ParameterBinding) -> Result<value::Kind, ConvertError> {
        // SAFETY: every caller keeps the binding's buffers alive across the call.
        let parameters = unsafe { parameter_values(&[(1, apd)]) }?;
        Ok(kind_of(&parameters[0]).clone())
    }

    /// Build the 28-byte `SQL_INTERVAL_STRUCT`: a 4-byte little-endian
    /// `interval_type`, a 2-byte little-endian `interval_sign`, two bytes of
    /// padding, and the five 4-byte little-endian semantic slots
    /// (year/day, month/hour, minute, second, fraction nanoseconds).
    fn interval_struct(interval_type: u16, sign: i16, slots: [u32; 5]) -> [u8; 28] {
        let mut bytes = [0u8; 28];
        bytes[0..4].copy_from_slice(&u32::from(interval_type).to_le_bytes());
        bytes[4..6].copy_from_slice(&sign.to_le_bytes());
        for (index, slot) in slots.iter().enumerate() {
            let offset = 8 + index * 4;
            bytes[offset..offset + 4].copy_from_slice(&slot.to_le_bytes());
        }
        bytes
    }

    /// The union slot the interval C type's leading field occupies.
    fn interval_leading_slot(value_type: SQLSMALLINT) -> usize {
        match value_type {
            SQL_C_INTERVAL_YEAR
            | SQL_C_INTERVAL_YEAR_TO_MONTH
            | SQL_C_INTERVAL_DAY
            | SQL_C_INTERVAL_DAY_TO_HOUR
            | SQL_C_INTERVAL_DAY_TO_MINUTE
            | SQL_C_INTERVAL_DAY_TO_SECOND => 0,
            SQL_C_INTERVAL_MONTH
            | SQL_C_INTERVAL_HOUR
            | SQL_C_INTERVAL_HOUR_TO_MINUTE
            | SQL_C_INTERVAL_HOUR_TO_SECOND => 1,
            SQL_C_INTERVAL_MINUTE | SQL_C_INTERVAL_MINUTE_TO_SECOND => 2,
            SQL_C_INTERVAL_SECOND => 3,
            other => panic!("C type {other} is not an interval"),
        }
    }

    /// The character display length the Interval Data Type Length rules fix at
    /// the default leading precision 2 and seconds precision 6.
    fn interval_display_length(value_type: SQLSMALLINT) -> SQLLEN {
        match value_type {
            SQL_C_INTERVAL_YEAR
            | SQL_C_INTERVAL_MONTH
            | SQL_C_INTERVAL_DAY
            | SQL_C_INTERVAL_HOUR
            | SQL_C_INTERVAL_MINUTE => 2,
            SQL_C_INTERVAL_SECOND => 9,
            SQL_C_INTERVAL_YEAR_TO_MONTH => 5,
            SQL_C_INTERVAL_DAY_TO_HOUR => 5,
            SQL_C_INTERVAL_DAY_TO_MINUTE => 8,
            SQL_C_INTERVAL_DAY_TO_SECOND => 18,
            SQL_C_INTERVAL_HOUR_TO_MINUTE => 5,
            SQL_C_INTERVAL_HOUR_TO_SECOND => 15,
            SQL_C_INTERVAL_MINUTE_TO_SECOND => 12,
            other => panic!("C type {other} is not an interval"),
        }
    }

    #[test]
    fn binary_values_convert_to_binary_character_and_fixed_targets() {
        let raw = [0x01u8, 0x02, 0x03, 0x04];
        let mut buffer = raw.to_vec();
        let mut indicator: SQLLEN = buffer.len() as SQLLEN;
        let apd = byte_binding(&mut buffer, &mut indicator, SQL_C_BINARY, SQL_BINARY);
        assert_eq!(
            materialize_one(apd).expect("binary -> binary"),
            value::Kind::Binary(raw.to_vec())
        );

        let mut buffer = raw.to_vec();
        let mut indicator: SQLLEN = buffer.len() as SQLLEN;
        let apd = byte_binding(&mut buffer, &mut indicator, SQL_C_BINARY, SQL_VARBINARY);
        assert_eq!(
            materialize_one(apd).expect("binary -> varbinary"),
            value::Kind::Binary(raw.to_vec())
        );

        let mut buffer = b"abcd".to_vec();
        let mut indicator: SQLLEN = buffer.len() as SQLLEN;
        let mut apd = byte_binding(&mut buffer, &mut indicator, SQL_C_BINARY, SQL_VARCHAR);
        apd.column_size = 4;
        assert_eq!(
            materialize_one(apd).expect("binary -> character"),
            value::Kind::Text("abcd".to_owned())
        );

        let mut buffer = 42i32.to_le_bytes().to_vec();
        let mut indicator: SQLLEN = buffer.len() as SQLLEN;
        let apd = byte_binding(&mut buffer, &mut indicator, SQL_C_BINARY, SQL_INTEGER);
        assert_eq!(
            materialize_one(apd).expect("binary -> integer"),
            value::Kind::Integer(42)
        );

        // SQL_TINYINT is signed: 0xFF is -1.
        let mut buffer = vec![0xFFu8];
        let mut indicator: SQLLEN = 1;
        let apd = byte_binding(&mut buffer, &mut indicator, SQL_C_BINARY, SQL_TINYINT);
        assert_eq!(
            materialize_one(apd).expect("binary -> tinyint"),
            value::Kind::Integer(-1)
        );

        let mut buffer = vec![1u8];
        let mut indicator: SQLLEN = 1;
        let apd = byte_binding(&mut buffer, &mut indicator, SQL_C_BINARY, SQL_BIT);
        assert_eq!(
            materialize_one(apd).expect("binary -> bit"),
            value::Kind::Bit(true)
        );

        let date = DateStruct {
            year: 2024,
            month: 2,
            day: 29,
        };
        let mut buffer = struct_bytes(&date);
        let mut indicator: SQLLEN = buffer.len() as SQLLEN;
        let apd = byte_binding(&mut buffer, &mut indicator, SQL_C_BINARY, SQL_TYPE_DATE);
        assert_eq!(
            materialize_one(apd).expect("binary -> date"),
            value::Kind::Date(DateValue {
                year: 2024,
                month: 2,
                day: 29,
            })
        );

        let timestamp = TimestampStruct {
            year: 2024,
            month: 2,
            day: 29,
            hour: 10,
            minute: 30,
            second: 0,
            fraction: 0,
        };
        let mut buffer = struct_bytes(&timestamp);
        let mut indicator: SQLLEN = buffer.len() as SQLLEN;
        let apd = byte_binding(
            &mut buffer,
            &mut indicator,
            SQL_C_BINARY,
            SQL_TYPE_TIMESTAMP,
        );
        assert_eq!(
            materialize_one(apd).expect("binary -> timestamp"),
            value::Kind::Timestamp(TimestampValue {
                year: 2024,
                month: 2,
                day: 29,
                hour: 10,
                minute: 30,
                second: 0,
                nanosecond: 0,
            })
        );
    }

    #[test]
    fn binary_length_states_follow_the_binary_table() {
        // A fixed target whose SQL data length differs from the byte count is
        // 22003.
        let mut buffer = 42i32.to_le_bytes().to_vec();
        let mut indicator: SQLLEN = buffer.len() as SQLLEN;
        let apd = byte_binding(&mut buffer, &mut indicator, SQL_C_BINARY, SQL_SMALLINT);
        assert_eq!(materialize_one(apd).unwrap_err().sql_state, "22003");

        // Data longer than the bound column is 22001.
        let mut buffer = b"abcdef".to_vec();
        let mut indicator: SQLLEN = buffer.len() as SQLLEN;
        let mut apd = byte_binding(&mut buffer, &mut indicator, SQL_C_BINARY, SQL_VARCHAR);
        apd.column_size = 4;
        assert_eq!(materialize_one(apd).unwrap_err().sql_state, "22001");

        // A wide character target counts characters, not source bytes.
        let mut buffer = b"abc".to_vec();
        let mut indicator: SQLLEN = 3;
        let mut apd = byte_binding(&mut buffer, &mut indicator, SQL_C_BINARY, SQL_WVARCHAR);
        apd.column_size = 2;
        assert_eq!(materialize_one(apd).unwrap_err().sql_state, "22001");
        let mut apd = byte_binding(&mut buffer, &mut indicator, SQL_C_BINARY, SQL_WVARCHAR);
        apd.column_size = 3;
        assert_eq!(
            materialize_one(apd).expect("binary -> wide character"),
            value::Kind::Text("abc".to_owned())
        );

        // A binary source to an interval target is undefined.
        let mut buffer = b"ab".to_vec();
        let mut indicator: SQLLEN = 2;
        let apd = byte_binding(
            &mut buffer,
            &mut indicator,
            SQL_C_BINARY,
            super::super::types::SQL_INTERVAL_DAY,
        );
        assert_eq!(materialize_one(apd).unwrap_err().sql_state, "07006");

        // A binary source to SQL_GUID is undefined.
        let mut buffer = vec![0u8; 16];
        let mut indicator: SQLLEN = 16;
        let apd = byte_binding(&mut buffer, &mut indicator, SQL_C_BINARY, SQL_GUID);
        assert_eq!(materialize_one(apd).unwrap_err().sql_state, "07006");
    }

    #[test]
    fn binary_sql_length_pins_the_driver_defined_layouts() {
        assert_eq!(binary_sql_length(SQL_TINYINT), Some(1));
        assert_eq!(binary_sql_length(SQL_BIT), Some(1));
        assert_eq!(binary_sql_length(SQL_SMALLINT), Some(2));
        assert_eq!(binary_sql_length(SQL_INTEGER), Some(4));
        assert_eq!(binary_sql_length(SQL_REAL), Some(4));
        assert_eq!(binary_sql_length(SQL_BIGINT), Some(8));
        assert_eq!(binary_sql_length(SQL_FLOAT), Some(8));
        assert_eq!(binary_sql_length(SQL_DOUBLE), Some(8));
        assert_eq!(binary_sql_length(SQL_TYPE_DATE), Some(6));
        assert_eq!(binary_sql_length(SQL_DATE), Some(6));
        assert_eq!(binary_sql_length(SQL_TYPE_TIME), Some(6));
        assert_eq!(binary_sql_length(SQL_TIME), Some(6));
        assert_eq!(binary_sql_length(SQL_TYPE_TIMESTAMP), Some(16));
        assert_eq!(binary_sql_length(SQL_TIMESTAMP), Some(16));
        assert_eq!(binary_sql_length(SQL_NUMERIC), Some(19));
        assert_eq!(binary_sql_length(SQL_DECIMAL), Some(19));
        assert_eq!(binary_sql_length(SQL_VARCHAR), None);
        assert_eq!(binary_sql_length(SQL_BINARY), None);
        assert_eq!(binary_sql_length(SQL_GUID), None);

        // The 19-byte SQL_NUMERIC_STRUCT layout: precision, scale, sign, and a
        // little-endian magnitude.
        let mut bytes = vec![0u8; 19];
        bytes[0] = 5;
        bytes[1] = 2;
        bytes[2] = 1;
        bytes[3..11].copy_from_slice(&12_345u64.to_le_bytes());
        let mut indicator: SQLLEN = bytes.len() as SQLLEN;
        let apd = byte_binding(&mut bytes, &mut indicator, SQL_C_BINARY, SQL_DECIMAL);
        assert_eq!(
            materialize_one(apd).expect("binary numeric"),
            value::Kind::DecimalValue(DecimalValue {
                unscaled: 12_345,
                scale: 2,
                unscaled_be: Vec::new(),
            })
        );

        bytes[2] = 0;
        let mut indicator: SQLLEN = bytes.len() as SQLLEN;
        let apd = byte_binding(&mut bytes, &mut indicator, SQL_C_BINARY, SQL_NUMERIC);
        assert_eq!(
            materialize_one(apd).expect("negative binary numeric"),
            value::Kind::DecimalValue(DecimalValue {
                unscaled: -12_345,
                scale: 2,
                unscaled_be: Vec::new(),
            })
        );
    }

    #[test]
    #[allow(clippy::too_many_lines)]
    fn temporal_structures_convert_across_the_temporal_and_character_targets() {
        let mut date = DateStruct {
            year: 2024,
            month: 2,
            day: 29,
        };
        let mut indicator: SQLLEN = 0;
        let apd = struct_binding(&mut date, &mut indicator, SQL_C_TYPE_DATE, SQL_TYPE_DATE);
        assert_eq!(
            materialize_one(apd).expect("date -> date"),
            value::Kind::Date(DateValue {
                year: 2024,
                month: 2,
                day: 29,
            })
        );

        // The ODBC 2.x identifier routes to the same row.
        let apd = struct_binding(&mut date, &mut indicator, SQL_C_DATE, SQL_DATE);
        assert_eq!(
            materialize_one(apd).expect("2.x date -> date"),
            value::Kind::Date(DateValue {
                year: 2024,
                month: 2,
                day: 29,
            })
        );

        let apd = struct_binding(&mut date, &mut indicator, SQL_C_TYPE_DATE, SQL_CHAR);
        assert_eq!(
            materialize_one(apd).expect("date -> character"),
            value::Kind::Text("2024-02-29".to_owned())
        );

        let apd = struct_binding(
            &mut date,
            &mut indicator,
            SQL_C_TYPE_DATE,
            SQL_TYPE_TIMESTAMP,
        );
        assert_eq!(
            materialize_one(apd).expect("date -> timestamp"),
            value::Kind::Timestamp(TimestampValue {
                year: 2024,
                month: 2,
                day: 29,
                hour: 0,
                minute: 0,
                second: 0,
                nanosecond: 0,
            })
        );

        let mut time = TimeStruct {
            hour: 10,
            minute: 30,
            second: 0,
        };
        let mut indicator: SQLLEN = 0;
        let apd = struct_binding(&mut time, &mut indicator, SQL_C_TYPE_TIME, SQL_TYPE_TIME);
        assert_eq!(
            materialize_one(apd).expect("time -> time"),
            value::Kind::Time(TimeValue {
                hour: 10,
                minute: 30,
                second: 0,
                nanosecond: 0,
            })
        );

        let apd = struct_binding(&mut time, &mut indicator, SQL_C_TIME, SQL_CHAR);
        assert_eq!(
            materialize_one(apd).expect("2.x time -> character"),
            value::Kind::Text("10:30:00".to_owned())
        );

        let mut timestamp = TimestampStruct {
            year: 2024,
            month: 2,
            day: 29,
            hour: 10,
            minute: 30,
            second: 0,
            fraction: 0,
        };
        let mut indicator: SQLLEN = 0;
        let mut apd = struct_binding(
            &mut timestamp,
            &mut indicator,
            SQL_C_TYPE_TIMESTAMP,
            SQL_TYPE_TIMESTAMP,
        );
        apd.decimal_digits = 0;
        assert_eq!(
            materialize_one(apd).expect("timestamp -> timestamp"),
            value::Kind::Timestamp(TimestampValue {
                year: 2024,
                month: 2,
                day: 29,
                hour: 10,
                minute: 30,
                second: 0,
                nanosecond: 0,
            })
        );

        let apd = struct_binding(&mut timestamp, &mut indicator, SQL_C_TIMESTAMP, SQL_CHAR);
        assert_eq!(
            materialize_one(apd).expect("2.x timestamp -> character"),
            value::Kind::Text("2024-02-29 10:30:00".to_owned())
        );

        // A timestamp with a nonzero time cannot bind to a date.
        let apd = struct_binding(
            &mut timestamp,
            &mut indicator,
            SQL_C_TYPE_TIMESTAMP,
            SQL_TYPE_DATE,
        );
        assert_eq!(materialize_one(apd).unwrap_err().sql_state, "22008");

        // A nonzero fraction cannot bind to a time.
        let mut fractional = TimestampStruct {
            fraction: 500_000_000,
            ..timestamp
        };
        let apd = struct_binding(
            &mut fractional,
            &mut indicator,
            SQL_C_TYPE_TIMESTAMP,
            SQL_TYPE_TIME,
        );
        assert_eq!(materialize_one(apd).unwrap_err().sql_state, "22008");

        // A fraction below the bound precision is 22008 for a timestamp target.
        let mut apd = struct_binding(
            &mut fractional,
            &mut indicator,
            SQL_C_TYPE_TIMESTAMP,
            SQL_TYPE_TIMESTAMP,
        );
        apd.decimal_digits = 0;
        assert_eq!(materialize_one(apd).unwrap_err().sql_state, "22008");

        // An invalid calendar field is 22007 when the target preserves it ...
        let mut invalid = DateStruct {
            year: 2024,
            month: 2,
            day: 30,
        };
        let apd = struct_binding(&mut invalid, &mut indicator, SQL_C_TYPE_DATE, SQL_TYPE_DATE);
        assert_eq!(materialize_one(apd).unwrap_err().sql_state, "22007");

        // ... and 22008 when rendering it to character data.
        let apd = struct_binding(&mut invalid, &mut indicator, SQL_C_TYPE_DATE, SQL_CHAR);
        assert_eq!(materialize_one(apd).unwrap_err().sql_state, "22008");

        // A date to a time target is an undefined pair.
        let apd = struct_binding(&mut date, &mut indicator, SQL_C_TYPE_DATE, SQL_TYPE_TIME);
        assert_eq!(materialize_one(apd).unwrap_err().sql_state, "07006");
    }

    #[test]
    fn character_text_converts_to_date_and_time_targets() {
        let mut buffer = b"2024-02-29\0".to_vec();
        let mut indicator: SQLLEN = 10;
        let apd = character_binding(&mut buffer, &mut indicator, SQL_TYPE_DATE, 10, 0);
        assert_eq!(
            materialize_one(apd).expect("date text"),
            value::Kind::Date(DateValue {
                year: 2024,
                month: 2,
                day: 29,
            })
        );

        let mut buffer = b"2024-02-29 00:00:00\0".to_vec();
        let mut indicator: SQLLEN = 19;
        let apd = character_binding(&mut buffer, &mut indicator, SQL_DATE, 19, 0);
        assert_eq!(
            materialize_one(apd).expect("timestamp text -> date"),
            value::Kind::Date(DateValue {
                year: 2024,
                month: 2,
                day: 29,
            })
        );

        let mut buffer = b"10:30:00\0".to_vec();
        let mut indicator: SQLLEN = 8;
        let apd = character_binding(&mut buffer, &mut indicator, SQL_TYPE_TIME, 8, 0);
        assert_eq!(
            materialize_one(apd).expect("time text"),
            value::Kind::Time(TimeValue {
                hour: 10,
                minute: 30,
                second: 0,
                nanosecond: 0,
            })
        );

        // A time literal's fraction is part of the literal: it is accepted at
        // any bound precision, unlike a timestamp literal's fraction.
        let mut buffer = b"10:30:00.5\0".to_vec();
        let mut indicator: SQLLEN = 10;
        let apd = character_binding(&mut buffer, &mut indicator, SQL_TYPE_TIME, 10, 0);
        assert_eq!(
            materialize_one(apd).expect("time literal with a fraction"),
            value::Kind::Time(TimeValue {
                hour: 10,
                minute: 30,
                second: 0,
                nanosecond: 500_000_000,
            })
        );

        let mut buffer = b"10:30:00.123456\0".to_vec();
        let mut indicator: SQLLEN = 15;
        let apd = character_binding(&mut buffer, &mut indicator, SQL_TYPE_TIME, 15, 3);
        assert_eq!(
            materialize_one(apd).expect("six time-literal fraction digits"),
            value::Kind::Time(TimeValue {
                hour: 10,
                minute: 30,
                second: 0,
                nanosecond: 123_456_000,
            })
        );

        // A time literal converted to a timestamp keeps the fraction and uses
        // the current date.
        let mut buffer = b"10:30:00.123456\0".to_vec();
        let mut indicator: SQLLEN = 15;
        let apd = character_binding(&mut buffer, &mut indicator, SQL_TYPE_TIMESTAMP, 23, 3);
        match materialize_one(apd).expect("time literal -> timestamp") {
            value::Kind::Timestamp(timestamp) => {
                assert_eq!(timestamp.hour, 10);
                assert_eq!(timestamp.minute, 30);
                assert_eq!(timestamp.second, 0);
                assert_eq!(timestamp.nanosecond, 123_456_000);
            }
            other => panic!("expected a timestamp, got {other:?}"),
        }

        // An invalid calendar field is 22018.
        let mut buffer = b"2024-02-30\0".to_vec();
        let mut indicator: SQLLEN = 10;
        let apd = character_binding(&mut buffer, &mut indicator, SQL_TYPE_DATE, 10, 0);
        assert_eq!(materialize_one(apd).unwrap_err().sql_state, "22018");

        // Text longer than the bound column is the driver-defined 22001.
        let mut buffer = b"2024-02-29\0".to_vec();
        let mut indicator: SQLLEN = 10;
        let apd = character_binding(&mut buffer, &mut indicator, SQL_TYPE_DATE, 5, 0);
        assert_eq!(materialize_one(apd).unwrap_err().sql_state, "22001");
    }

    #[test]
    fn approximate_values_convert_to_decimal_targets() {
        let mut value: f64 = 1234.56;
        let mut indicator: SQLLEN = 0;
        let mut apd = binding(SQL_C_DOUBLE, SQL_DECIMAL);
        apd.value = (&mut value as *mut f64) as usize;
        apd.indicator = (&mut indicator as *mut SQLLEN) as usize;
        apd.column_size = 6;
        apd.decimal_digits = 2;
        assert_eq!(
            materialize_one(apd).expect("double -> decimal"),
            value::Kind::DecimalValue(DecimalValue {
                unscaled: 123_456,
                scale: 2,
                unscaled_be: Vec::new(),
            })
        );

        // Fractional digits beyond the scale truncate silently.
        let mut float: f32 = 3.5;
        let mut apd = binding(SQL_C_FLOAT, SQL_NUMERIC);
        apd.value = (&mut float as *mut f32) as usize;
        apd.indicator = (&mut indicator as *mut SQLLEN) as usize;
        apd.column_size = 3;
        apd.decimal_digits = 2;
        assert_eq!(
            materialize_one(apd).expect("float -> numeric"),
            value::Kind::DecimalValue(DecimalValue {
                unscaled: 350,
                scale: 2,
                unscaled_be: Vec::new(),
            })
        );

        // A whole-digit loss is 22003.
        let mut value: f64 = 12_345.0;
        let mut apd = binding(SQL_C_DOUBLE, SQL_NUMERIC);
        apd.value = (&mut value as *mut f64) as usize;
        apd.indicator = (&mut indicator as *mut SQLLEN) as usize;
        apd.column_size = 4;
        apd.decimal_digits = 0;
        assert_eq!(materialize_one(apd).unwrap_err().sql_state, "22003");

        // A value outside the representable decimal domain is 22003.
        let mut value: f64 = f64::MAX;
        let mut apd = binding(SQL_C_DOUBLE, SQL_DECIMAL);
        apd.value = (&mut value as *mut f64) as usize;
        apd.indicator = (&mut indicator as *mut SQLLEN) as usize;
        apd.column_size = 38;
        apd.decimal_digits = 0;
        assert_eq!(materialize_one(apd).unwrap_err().sql_state, "22003");

        // Approximate to interval is undefined.
        let mut value: f64 = 1.0;
        let mut apd = binding(SQL_C_DOUBLE, super::super::types::SQL_INTERVAL_DAY);
        apd.value = (&mut value as *mut f64) as usize;
        apd.indicator = (&mut indicator as *mut SQLLEN) as usize;
        assert_eq!(materialize_one(apd).unwrap_err().sql_state, "07006");
    }

    /// Materialize an ANSI `SQL_C_CHAR` value as a binary target. `value` is
    /// the buffer bytes; for `SQL_NTS` the caller includes the NUL terminator.
    fn character_hex_result(
        value: &[u8],
        indicator_value: SQLLEN,
        parameter_type: SQLSMALLINT,
        column_size: SQLLEN,
    ) -> Result<value::Kind, ConvertError> {
        let mut buffer = value.to_vec();
        let mut indicator = indicator_value;
        let apd = character_binding(&mut buffer, &mut indicator, parameter_type, column_size, 0);
        materialize_one(apd)
    }

    #[test]
    fn character_binary_is_a_known_pair() {
        // The C type and the SQL type resolve independently: SQL_C_CHAR (1) as
        // the source and SQL_BINARY (-2) as the target name a defined,
        // implemented pair, as does the wide source to SQL_VARBINARY.
        assert!(check_pair(SQL_C_CHAR, SQL_BINARY).is_ok());
        assert!(check_pair(SQL_C_WCHAR, SQL_VARBINARY).is_ok());
    }

    #[test]
    fn character_hex_pairs_convert_to_binary() {
        assert_eq!(
            character_hex_result(b"01FF", 4, SQL_BINARY, 4).expect("hex pairs"),
            value::Kind::Binary(vec![0x01, 0xFF])
        );
    }

    #[test]
    fn character_hex_varbinary_and_longvarbinary_share_the_row() {
        for parameter_type in [SQL_VARBINARY, SQL_LONGVARBINARY] {
            assert_eq!(
                character_hex_result(b"01FF", 4, parameter_type, 2)
                    .expect("a binary family target"),
                value::Kind::Binary(vec![0x01, 0xFF])
            );
        }
    }

    #[test]
    fn character_hex_pairs_accept_lowercase() {
        for value in [b"01ff".as_slice(), b"01Ff".as_slice()] {
            assert_eq!(
                character_hex_result(value, 4, SQL_BINARY, 2).expect("case-insensitive hex"),
                value::Kind::Binary(vec![0x01, 0xFF])
            );
        }
    }

    #[test]
    fn character_hex_pairs_drop_an_odd_trailing_unit() {
        // The trailing unit is neither converted nor validated.
        for value in [b"01FFA".as_slice(), b"01FFG".as_slice()] {
            assert_eq!(
                character_hex_result(value, 5, SQL_BINARY, 2).expect("odd trailing unit"),
                value::Kind::Binary(vec![0x01, 0xFF])
            );
        }
    }

    #[test]
    fn character_hex_pairs_ignore_the_nts_terminator() {
        assert_eq!(
            character_hex_result(b"01FF\0", SQLLEN::from(SQL_NTS), SQL_BINARY, 2)
                .expect("NTS value"),
            value::Kind::Binary(vec![0x01, 0xFF])
        );
    }

    #[test]
    fn character_hex_pairs_use_the_explicit_length() {
        assert_eq!(
            character_hex_result(b"01FFGG", 4, SQL_BINARY, 2).expect("explicit length"),
            value::Kind::Binary(vec![0x01, 0xFF])
        );
    }

    #[test]
    fn character_hex_empty_and_one_unit_are_empty_binary() {
        assert_eq!(
            character_hex_result(b"", 0, SQL_BINARY, 0).expect("empty value"),
            value::Kind::Binary(Vec::new())
        );
        assert_eq!(
            character_hex_result(b"A", 1, SQL_BINARY, 0).expect("one unit"),
            value::Kind::Binary(Vec::new())
        );
    }

    #[test]
    fn character_hex_column_size_is_a_hard_limit() {
        assert_eq!(
            character_hex_result(b"01FF", 4, SQL_BINARY, 2).expect("two bytes fit"),
            value::Kind::Binary(vec![0x01, 0xFF])
        );
        // ColumnSize 0 is a real zero-byte column, not an "unlimited" sentinel.
        assert_eq!(
            character_hex_result(b"01FF", 4, SQL_BINARY, 1)
                .expect_err("over one byte")
                .sql_state,
            "22001"
        );
        assert_eq!(
            character_hex_result(b"01FF", 4, SQL_BINARY, 0)
                .expect_err("over zero bytes")
                .sql_state,
            "22001"
        );
    }

    #[test]
    fn character_hex_non_hexadecimal_is_22018() {
        assert_eq!(
            character_hex_result(b"0G", 2, SQL_BINARY, 2)
                .expect_err("a non-hex letter")
                .sql_state,
            "22018"
        );
        // An interior NUL with an explicit length is data, not a terminator.
        assert_eq!(
            character_hex_result(b"0\0", 2, SQL_BINARY, 2)
                .expect_err("an interior NUL")
                .sql_state,
            "22018"
        );
    }

    #[test]
    fn character_hex_non_ascii_byte_is_22018() {
        assert_eq!(
            character_hex_result(&[b'0', 0xFF], 2, SQL_BINARY, 2)
                .expect_err("a non-ASCII unit")
                .sql_state,
            "22018"
        );
    }

    #[test]
    fn character_hex_over_length_precedes_validity() {
        assert_eq!(
            character_hex_result(b"0G", 2, SQL_BINARY, 0)
                .expect_err("over length")
                .sql_state,
            "22001"
        );
        assert_eq!(
            character_hex_result(b"0G", 2, SQL_BINARY, 1)
                .expect_err("in length, not hex")
                .sql_state,
            "22018"
        );
    }

    #[test]
    fn wide_character_hex_pairs_convert_like_ansi() {
        let mut buffer = wide_bytes("01FF");
        let mut indicator = buffer.len() as SQLLEN;
        let apd = wide_character_binding(&mut buffer, &mut indicator, SQL_VARBINARY, 2);
        assert_eq!(
            materialize_one(apd).expect("wide hex pairs"),
            value::Kind::Binary(vec![0x01, 0xFF])
        );
    }

    #[test]
    fn wide_character_hex_non_ascii_unit_is_22018() {
        let mut buffer = wide_bytes("0\u{0100}");
        let mut indicator = buffer.len() as SQLLEN;
        let apd = wide_character_binding(&mut buffer, &mut indicator, SQL_BINARY, 2);
        assert_eq!(materialize_one(apd).unwrap_err().sql_state, "22018");
    }

    #[test]
    fn wide_character_hex_pairs_use_the_utf16_unit_count() {
        // "01" + U+1F600 is four UTF-16 code units but three decoded chars, so
        // the unit count governs both the byte count and the pairing.
        let mut buffer = wide_bytes("01\u{1F600}");
        let mut indicator = buffer.len() as SQLLEN;
        let apd = wide_character_binding(&mut buffer, &mut indicator, SQL_BINARY, 2);
        assert_eq!(materialize_one(apd).unwrap_err().sql_state, "22018");

        let mut buffer = wide_bytes("01\u{1F600}");
        let mut indicator = buffer.len() as SQLLEN;
        let apd = wide_character_binding(&mut buffer, &mut indicator, SQL_BINARY, 1);
        assert_eq!(materialize_one(apd).unwrap_err().sql_state, "22001");
    }

    #[test]
    fn wide_parameter_rejects_lone_surrogate() {
        for units in [[0xD800u16, b'a' as u16], [0xDC00u16, b'a' as u16]] {
            let mut buffer: Vec<u8> = units.iter().flat_map(|unit| unit.to_le_bytes()).collect();
            let mut indicator = buffer.len() as SQLLEN;
            let apd = wide_character_binding(&mut buffer, &mut indicator, SQL_VARCHAR, 0);
            let error = materialize_one(apd).expect_err("a lone surrogate must be rejected");
            assert_eq!(error.sql_state, "22018");
        }
    }

    #[test]
    fn wide_data_at_execution_rejects_lone_surrogate() {
        let mut indicator: SQLLEN = SQL_DATA_AT_EXEC;
        let mut apd = binding(SQL_C_WCHAR, SQL_VARCHAR);
        apd.value = 0;
        apd.indicator = (&mut indicator as *mut SQLLEN) as usize;
        let mut assembled = BTreeMap::new();
        assembled.insert(1, Some(vec![0x00, 0xD8, b'a', 0x00]));
        // SAFETY: the assembled value covers the only data-at-execution
        // binding, so its null application buffer is never read.
        let error = unsafe {
            parameter_values_with_data_at_execution(&[(1, apd)], Some(&assembled), false, 0)
        }
        .expect_err("a lone surrogate must be rejected");
        assert_eq!(error.sql_state, "22018");
    }

    #[test]
    fn wide_parameter_decodes_a_valid_surrogate_pair() {
        let mut buffer = wide_bytes("😀");
        let mut indicator = buffer.len() as SQLLEN;
        let apd = wide_character_binding(&mut buffer, &mut indicator, SQL_VARCHAR, 0);
        assert_eq!(
            materialize_one(apd).expect("valid pair"),
            value::Kind::Text("😀".to_owned())
        );
    }

    #[test]
    fn character_hex_null_data_is_a_null_parameter() {
        let mut indicator: SQLLEN = SQL_NULL_DATA;
        let mut apd = binding(SQL_C_CHAR, SQL_VARBINARY);
        apd.value = 0;
        apd.indicator = (&mut indicator as *mut SQLLEN) as usize;
        apd.column_size = 2;
        // SAFETY: the indicator above outlives the call and a null value
        // pointer is permitted with SQL_NULL_DATA.
        let parameters = unsafe { parameter_values(&[(1, apd)]) }.expect("null value");
        let cell = parameters[0].value.as_ref().expect("a null cell");
        assert!(cell.null);
        assert!(cell.value.is_none());
    }

    #[test]
    fn character_hex_default_param_is_07s01() {
        assert_eq!(
            character_hex_result(b"01FF", SQL_DEFAULT_PARAM, SQL_BINARY, 2)
                .expect_err("default parameter")
                .sql_state,
            "07S01"
        );
    }

    #[test]
    fn character_hex_target_guid_is_07006() {
        assert_eq!(
            character_hex_result(b"01FF", 4, SQL_GUID, 16)
                .expect_err("undefined pair")
                .sql_state,
            "07006"
        );
    }

    #[test]
    fn character_interval_target_converts_the_literal() {
        let mut text = b"INTERVAL '1' DAY".to_vec();
        let mut indicator: SQLLEN = text.len() as SQLLEN;
        let mut apd = byte_binding(
            &mut text,
            &mut indicator,
            SQL_C_CHAR,
            super::super::types::SQL_INTERVAL_DAY,
        );
        apd.column_size = 15;
        assert_eq!(
            materialize_one(apd).expect("character interval literal"),
            value::Kind::Text("1".to_owned())
        );
    }

    fn character_interval_result(
        text: &str,
        parameter_type: SQLSMALLINT,
        column_size: SQLLEN,
        decimal_digits: SQLLEN,
    ) -> Result<value::Kind, ConvertError> {
        let mut bytes = text.as_bytes().to_vec();
        let mut indicator: SQLLEN = bytes.len() as SQLLEN;
        let mut apd = byte_binding(&mut bytes, &mut indicator, SQL_C_CHAR, parameter_type);
        apd.column_size = column_size;
        apd.decimal_digits = decimal_digits;
        materialize_one(apd)
    }

    #[test]
    fn character_interval_literal_converts_to_all_thirteen_targets() {
        let cases = [
            (SQL_INTERVAL_YEAR, "INTERVAL '63' YEAR", "63"),
            (SQL_INTERVAL_MONTH, "INTERVAL '11' MONTH", "11"),
            (SQL_INTERVAL_DAY, "INTERVAL '63' DAY", "63"),
            (SQL_INTERVAL_HOUR, "INTERVAL '12' HOUR", "12"),
            (SQL_INTERVAL_MINUTE, "INTERVAL '39' MINUTE", "39"),
            (SQL_INTERVAL_SECOND, "INTERVAL '59' SECOND", "59.000000"),
            (
                SQL_INTERVAL_YEAR_TO_MONTH,
                "INTERVAL '63-11' YEAR TO MONTH",
                "63-11",
            ),
            (
                SQL_INTERVAL_DAY_TO_HOUR,
                "INTERVAL '63 12' DAY TO HOUR",
                "63 12",
            ),
            (
                SQL_INTERVAL_DAY_TO_MINUTE,
                "INTERVAL '63 12:39' DAY TO MINUTE",
                "63 12:39",
            ),
            (
                SQL_INTERVAL_DAY_TO_SECOND,
                "INTERVAL '63 12:39:59.163' DAY TO SECOND(3)",
                "63 12:39:59.163000",
            ),
            (
                SQL_INTERVAL_HOUR_TO_MINUTE,
                "INTERVAL '12:39' HOUR TO MINUTE",
                "12:39",
            ),
            (
                SQL_INTERVAL_HOUR_TO_SECOND,
                "INTERVAL '12:39:59.163' HOUR TO SECOND(3)",
                "12:39:59.163000",
            ),
            (
                SQL_INTERVAL_MINUTE_TO_SECOND,
                "INTERVAL '39:59.163' MINUTE TO SECOND(3)",
                "39:59.163000",
            ),
        ];
        for (parameter_type, literal, expected) in cases {
            let actual = character_interval_result(literal, parameter_type, 32, 0)
                .unwrap_or_else(|error| panic!("{literal}: {error:?}"));
            assert_eq!(actual, value::Kind::Text(expected.to_owned()), "{literal}");
        }
    }

    #[test]
    fn character_interval_literal_requires_the_full_form_and_uppercase_keyword() {
        for bad in [
            "INTERVAL '63'",
            "INTERVAL 63 YEAR",
            "INTERVAL '63' YEAR(2) TO MONTH",
            "interval '63' YEAR",
            " INTERVAL '63' YEAR",
            "INTERVAL '63' YEAR ",
        ] {
            let error = character_interval_result(bad, SQL_INTERVAL_YEAR, 32, 0)
                .expect_err("invalid literal");
            assert_eq!(error.sql_state, "22018", "{bad}");
        }
    }

    #[test]
    fn character_interval_literal_sign_is_outside_the_quotes() {
        assert_eq!(
            character_interval_result("INTERVAL -'63' YEAR", SQL_INTERVAL_YEAR, 32, 0).unwrap(),
            value::Kind::Text("-63".to_owned())
        );
        assert_eq!(
            character_interval_result("INTERVAL '-63' YEAR", SQL_INTERVAL_YEAR, 32, 0)
                .unwrap_err()
                .sql_state,
            "22018"
        );
    }

    #[test]
    fn character_interval_literal_implied_precision_overflow_is_22018() {
        assert_eq!(
            character_interval_result("INTERVAL '123' YEAR", SQL_INTERVAL_YEAR, 32, 0)
                .unwrap_err()
                .sql_state,
            "22018"
        );
        assert_eq!(
            character_interval_result("INTERVAL '1.1234567' SECOND", SQL_INTERVAL_SECOND, 32, 6)
                .unwrap_err()
                .sql_state,
            "22018"
        );
    }

    #[test]
    fn character_interval_literal_declared_precision_overflow_is_22015() {
        let cases = [
            (SQL_INTERVAL_YEAR, "INTERVAL '123' YEAR(3)", 32, 0),
            (SQL_INTERVAL_SECOND, "INTERVAL '123.1' SECOND(3,1)", 32, 0),
            (
                SQL_INTERVAL_SECOND,
                "INTERVAL '1.1234567' SECOND(2,7)",
                32,
                0,
            ),
            (
                SQL_INTERVAL_YEAR_TO_MONTH,
                "INTERVAL '123-01' YEAR(3) TO MONTH",
                32,
                0,
            ),
        ];
        for (parameter_type, literal, column_size, decimal_digits) in cases {
            let error =
                character_interval_result(literal, parameter_type, column_size, decimal_digits)
                    .expect_err("target precision overflow");
            assert_eq!(error.sql_state, "22015", "{literal}");
        }
    }

    #[test]
    fn character_interval_literal_fits_the_target_precision() {
        assert!(
            character_interval_result("INTERVAL '1.1234' SECOND(2,4)", SQL_INTERVAL_SECOND, 32, 4)
                .is_ok()
        );
        assert_eq!(
            character_interval_result("INTERVAL '1.1234' SECOND(2,4)", SQL_INTERVAL_SECOND, 32, 3)
                .unwrap_err()
                .sql_state,
            "22015"
        );
    }

    #[test]
    fn character_interval_literal_calendar_trailing_field_is_22018() {
        let error = character_interval_result(
            "INTERVAL '163-13' YEAR(3) TO MONTH",
            SQL_INTERVAL_YEAR_TO_MONTH,
            32,
            0,
        )
        .unwrap_err();
        assert_eq!(error.sql_state, "22018");
    }

    #[test]
    fn wide_character_interval_literal_converts_like_ansi() {
        let mut buffer = wide_bytes("INTERVAL '63-11' YEAR TO MONTH");
        let mut indicator = buffer.len() as SQLLEN;
        let apd =
            wide_character_binding(&mut buffer, &mut indicator, SQL_INTERVAL_YEAR_TO_MONTH, 32);
        assert_eq!(
            materialize_one(apd).expect("wide interval literal"),
            value::Kind::Text("63-11".to_owned())
        );
    }

    #[test]
    fn character_interval_null_data_is_a_null_parameter() {
        let mut indicator: SQLLEN = SQL_NULL_DATA;
        let mut apd = binding(SQL_C_CHAR, SQL_INTERVAL_DAY);
        apd.value = 0;
        apd.indicator = (&mut indicator as *mut SQLLEN) as usize;
        let parameters = unsafe { parameter_values(&[(1, apd)]) }.expect("null value");
        assert!(parameters[0].value.as_ref().is_some_and(|cell| cell.null));
    }

    #[test]
    fn character_interval_column_size_is_not_a_conversion_bound() {
        assert_eq!(
            character_interval_result("INTERVAL '1' YEAR", SQL_INTERVAL_YEAR, 1, 0).unwrap(),
            value::Kind::Text("1".to_owned())
        );
    }

    #[test]
    fn undefined_and_deferred_pairs_follow_the_family_check() {
        let mut numeric = [0u8; 19];
        let mut indicator: SQLLEN = numeric.len() as SQLLEN;
        // A defined pair answers 07006 for a target outside its table and
        // HYC00 for a target inside it that this slice still defers.
        let apd = byte_binding(&mut numeric, &mut indicator, SQL_C_NUMERIC, SQL_TYPE_DATE);
        assert_eq!(materialize_one(apd).unwrap_err().sql_state, "07006");
        let apd = byte_binding(
            &mut numeric,
            &mut indicator,
            SQL_C_NUMERIC,
            super::super::types::SQL_INTERVAL_DAY,
        );
        assert_eq!(materialize_one(apd).unwrap_err().sql_state, "HYC00");

        // The family check precedes the struct's value states: an out-of-domain
        // magnitude still answers 07006 or HYC00 for the pair.
        let mut beyond = [0u8; 19];
        beyond[2] = 1;
        beyond[3..].copy_from_slice(&12_345_678_901_234_567_890u128.to_le_bytes());
        let apd = byte_binding(&mut beyond, &mut indicator, SQL_C_NUMERIC, SQL_TYPE_DATE);
        assert_eq!(materialize_one(apd).unwrap_err().sql_state, "07006");
        let apd = byte_binding(
            &mut beyond,
            &mut indicator,
            SQL_C_NUMERIC,
            super::super::types::SQL_INTERVAL_DAY,
        );
        assert_eq!(materialize_one(apd).unwrap_err().sql_state, "HYC00");

        let mut guid = GUID_STRUCT.to_vec();
        let mut indicator: SQLLEN = guid.len() as SQLLEN;
        let apd = byte_binding(&mut guid, &mut indicator, SQL_C_GUID, SQL_INTEGER);
        assert_eq!(materialize_one(apd).unwrap_err().sql_state, "07006");
        let mut guid = GUID_STRUCT.to_vec();
        let mut indicator: SQLLEN = guid.len() as SQLLEN;
        let mut apd = byte_binding(&mut guid, &mut indicator, SQL_C_GUID, SQL_CHAR);
        apd.column_size = 36;
        assert_eq!(
            materialize_one(apd).expect("SQL_C_GUID -> SQL_CHAR"),
            value::Kind::Text(GUID_TEXT.to_owned())
        );

        // Character to binary is defined and implemented.
        let mut text = b"01".to_vec();
        let mut indicator: SQLLEN = 2;
        let mut apd = byte_binding(&mut text, &mut indicator, SQL_C_CHAR, SQL_BINARY);
        apd.column_size = 1;
        assert_eq!(
            materialize_one(apd).expect("SQL_C_CHAR -> SQL_BINARY"),
            value::Kind::Binary(vec![0x01])
        );

        // Character to interval is defined and converts the literal.
        let mut literal = b"INTERVAL '1' DAY".to_vec();
        let mut indicator: SQLLEN = literal.len() as SQLLEN;
        let mut apd = byte_binding(
            &mut literal,
            &mut indicator,
            SQL_C_CHAR,
            super::super::types::SQL_INTERVAL_DAY,
        );
        apd.column_size = 15;
        assert_eq!(
            materialize_one(apd).expect("SQL_C_CHAR -> SQL_INTERVAL_DAY"),
            value::Kind::Text("1".to_owned())
        );
    }

    #[test]
    fn interval_and_guid_family_boundaries_follow_the_tables() {
        // The function-specific C to SQL: GUID table defines the six character
        // targets and SQL_GUID; each defined pair converts.
        let mut guid = GUID_STRUCT.to_vec();
        let mut indicator: SQLLEN = guid.len() as SQLLEN;
        let mut apd = byte_binding(&mut guid, &mut indicator, SQL_C_GUID, SQL_VARCHAR);
        apd.column_size = 36;
        assert_eq!(
            materialize_one(apd).expect("SQL_C_GUID -> SQL_VARCHAR"),
            value::Kind::Text(GUID_TEXT.to_owned())
        );
        let mut guid = GUID_STRUCT.to_vec();
        let mut indicator: SQLLEN = guid.len() as SQLLEN;
        let apd = byte_binding(&mut guid, &mut indicator, SQL_C_GUID, SQL_GUID);
        assert_eq!(
            materialize_one(apd).expect("SQL_C_GUID -> SQL_GUID"),
            value::Kind::Binary(GUID_CANONICAL.to_vec())
        );
        // A target outside the GUID table is undefined.
        let mut guid = GUID_STRUCT.to_vec();
        let mut indicator: SQLLEN = guid.len() as SQLLEN;
        let apd = byte_binding(&mut guid, &mut indicator, SQL_C_GUID, SQL_INTEGER);
        assert_eq!(materialize_one(apd).unwrap_err().sql_state, "07006");

        // Footnote [a]: an exact numeric source reaches a single-field interval
        // target only; a multi-field interval target is undefined.
        let mut value: i32 = 42;
        let mut indicator: SQLLEN = 0;
        let mut exact = binding(SQL_C_SLONG, SQL_INTERVAL_YEAR);
        exact.value = (&mut value as *mut i32) as usize;
        exact.indicator = (&mut indicator as *mut SQLLEN) as usize;
        assert_eq!(materialize_one(exact).unwrap_err().sql_state, "HYC00");
        let mut exact = binding(SQL_C_SLONG, SQL_INTERVAL_DAY_TO_SECOND);
        exact.value = (&mut value as *mut i32) as usize;
        exact.indicator = (&mut indicator as *mut SQLLEN) as usize;
        assert_eq!(materialize_one(exact).unwrap_err().sql_state, "07006");

        // A multi-field interval target is outside the numeric table.
        let mut numeric = [0u8; 19];
        let mut numeric_indicator: SQLLEN = numeric.len() as SQLLEN;
        let apd = byte_binding(
            &mut numeric,
            &mut numeric_indicator,
            SQL_C_NUMERIC,
            SQL_INTERVAL_DAY_TO_SECOND,
        );
        assert_eq!(materialize_one(apd).unwrap_err().sql_state, "07006");

        // Footnote [b]: an interval C source reaches an exact numeric target
        // only when its structure is single-field.
        let mut interval = [0u8; 28];
        let mut interval_indicator: SQLLEN = interval.len() as SQLLEN;
        let apd = byte_binding(
            &mut interval,
            &mut interval_indicator,
            SQL_C_INTERVAL_YEAR,
            SQL_INTEGER,
        );
        assert_eq!(
            materialize_one(apd).expect("single-field interval -> exact numeric"),
            value::Kind::Integer(0)
        );
        let apd = byte_binding(
            &mut interval,
            &mut interval_indicator,
            SQL_C_INTERVAL_DAY_TO_SECOND,
            SQL_INTEGER,
        );
        assert_eq!(materialize_one(apd).unwrap_err().sql_state, "07006");

        // The interval tables are class-local: a year-month C type does not
        // reach a day-time interval target, and the reverse.
        let apd = byte_binding(
            &mut interval,
            &mut interval_indicator,
            SQL_C_INTERVAL_YEAR,
            SQL_INTERVAL_DAY,
        );
        assert_eq!(materialize_one(apd).unwrap_err().sql_state, "07006");
        let apd = byte_binding(
            &mut interval,
            &mut interval_indicator,
            SQL_C_INTERVAL_DAY,
            SQL_INTERVAL_YEAR,
        );
        assert_eq!(materialize_one(apd).unwrap_err().sql_state, "07006");

        // A same-class interval target is an ordinary defined pair.
        let apd = byte_binding(
            &mut interval,
            &mut interval_indicator,
            SQL_C_INTERVAL_YEAR,
            SQL_INTERVAL_YEAR,
        );
        assert!(
            materialize_one(apd).is_ok(),
            "SQL_C_INTERVAL_YEAR -> SQL_INTERVAL_YEAR"
        );
        let apd = byte_binding(
            &mut interval,
            &mut interval_indicator,
            SQL_C_INTERVAL_DAY_TO_SECOND,
            SQL_INTERVAL_DAY_TO_SECOND,
        );
        assert!(
            materialize_one(apd).is_ok(),
            "SQL_C_INTERVAL_DAY_TO_SECOND -> SQL_INTERVAL_DAY_TO_SECOND"
        );

        // An approximate source has no interval target.
        let mut approximate: f64 = 1.0;
        let mut approximate_indicator: SQLLEN = 0;
        let mut apd = binding(SQL_C_DOUBLE, SQL_INTERVAL_DAY);
        apd.value = (&mut approximate as *mut f64) as usize;
        apd.indicator = (&mut approximate_indicator as *mut SQLLEN) as usize;
        assert_eq!(materialize_one(apd).unwrap_err().sql_state, "07006");
    }

    #[test]
    fn interval_character_lengths_follow_the_type() {
        let types = [
            SQL_C_INTERVAL_YEAR,
            SQL_C_INTERVAL_MONTH,
            SQL_C_INTERVAL_DAY,
            SQL_C_INTERVAL_HOUR,
            SQL_C_INTERVAL_MINUTE,
            SQL_C_INTERVAL_SECOND,
            SQL_C_INTERVAL_YEAR_TO_MONTH,
            SQL_C_INTERVAL_DAY_TO_HOUR,
            SQL_C_INTERVAL_DAY_TO_MINUTE,
            SQL_C_INTERVAL_DAY_TO_SECOND,
            SQL_C_INTERVAL_HOUR_TO_MINUTE,
            SQL_C_INTERVAL_HOUR_TO_SECOND,
            SQL_C_INTERVAL_MINUTE_TO_SECOND,
        ];
        for value_type in types {
            let display = interval_display_length(value_type);
            let mut slots = [0u32; 5];
            slots[interval_leading_slot(value_type)] = 63;

            let mut bytes = interval_struct(value_type as u16, 0, slots);
            let mut indicator: SQLLEN = bytes.len() as SQLLEN;
            let mut apd = byte_binding(&mut bytes, &mut indicator, value_type, SQL_VARCHAR);
            apd.column_size = display;
            assert!(
                materialize_one(apd).is_ok(),
                "C type {value_type} at the display length {display}"
            );

            let mut bytes = interval_struct(value_type as u16, 0, slots);
            let mut indicator: SQLLEN = bytes.len() as SQLLEN;
            let mut apd = byte_binding(&mut bytes, &mut indicator, value_type, SQL_VARCHAR);
            apd.column_size = display - 1;
            assert_eq!(
                materialize_one(apd).unwrap_err().sql_state,
                "22001",
                "C type {value_type} below the display length {display}"
            );
        }
    }

    #[test]
    fn interval_wide_character_counts_characters() {
        let mut bytes = interval_struct(1, 0, [63, 0, 0, 0, 0]);
        let mut indicator: SQLLEN = bytes.len() as SQLLEN;
        let mut apd = byte_binding(
            &mut bytes,
            &mut indicator,
            SQL_C_INTERVAL_YEAR,
            SQL_WVARCHAR,
        );
        apd.column_size = 2;
        assert!(
            materialize_one(apd).is_ok(),
            "two wide characters hold \"63\""
        );

        let mut bytes = interval_struct(1, 0, [63, 0, 0, 0, 0]);
        let mut indicator: SQLLEN = bytes.len() as SQLLEN;
        let mut apd = byte_binding(
            &mut bytes,
            &mut indicator,
            SQL_C_INTERVAL_YEAR,
            SQL_WVARCHAR,
        );
        apd.column_size = 1;
        assert_eq!(materialize_one(apd).unwrap_err().sql_state, "22001");
    }

    #[test]
    fn interval_negative_character_reserves_the_sign() {
        let mut bytes = interval_struct(1, 1, [63, 0, 0, 0, 0]);
        let mut indicator: SQLLEN = bytes.len() as SQLLEN;
        let mut apd = byte_binding(&mut bytes, &mut indicator, SQL_C_INTERVAL_YEAR, SQL_VARCHAR);
        apd.column_size = 3;
        assert_eq!(
            materialize_one(apd).expect("negative year text"),
            value::Kind::Text("-63".to_owned())
        );

        let mut bytes = interval_struct(1, 1, [63, 0, 0, 0, 0]);
        let mut indicator: SQLLEN = bytes.len() as SQLLEN;
        let mut apd = byte_binding(&mut bytes, &mut indicator, SQL_C_INTERVAL_YEAR, SQL_VARCHAR);
        apd.column_size = 2;
        assert_eq!(materialize_one(apd).unwrap_err().sql_state, "22001");
    }

    #[test]
    fn interval_single_field_to_exact_numeric() {
        let mut bytes = interval_struct(1, 0, [63, 0, 0, 0, 0]);
        let mut indicator: SQLLEN = bytes.len() as SQLLEN;
        let apd = byte_binding(&mut bytes, &mut indicator, SQL_C_INTERVAL_YEAR, SQL_INTEGER);
        assert_eq!(
            materialize_one(apd).expect("positive year -> integer"),
            value::Kind::Integer(63)
        );

        let mut bytes = interval_struct(1, 1, [63, 0, 0, 0, 0]);
        let mut indicator: SQLLEN = bytes.len() as SQLLEN;
        let apd = byte_binding(&mut bytes, &mut indicator, SQL_C_INTERVAL_YEAR, SQL_INTEGER);
        assert_eq!(
            materialize_one(apd).expect("negative year -> integer"),
            value::Kind::Integer(-63)
        );

        let mut bytes = interval_struct(1, 0, [63, 0, 0, 0, 0]);
        let mut indicator: SQLLEN = bytes.len() as SQLLEN;
        let apd = byte_binding(&mut bytes, &mut indicator, SQL_C_INTERVAL_YEAR, SQL_TINYINT);
        assert_eq!(
            materialize_one(apd).expect("year -> tinyint"),
            value::Kind::Integer(63)
        );

        let mut bytes = interval_struct(1, 0, [63, 0, 0, 0, 0]);
        let mut indicator: SQLLEN = bytes.len() as SQLLEN;
        let mut apd = byte_binding(&mut bytes, &mut indicator, SQL_C_INTERVAL_YEAR, SQL_DECIMAL);
        apd.column_size = 2;
        assert_eq!(
            materialize_one(apd).expect("year -> decimal"),
            value::Kind::DecimalValue(DecimalValue {
                unscaled: 63,
                scale: 0,
                unscaled_be: Vec::new(),
            })
        );
    }

    #[test]
    fn interval_single_field_whole_digit_truncation_is_22003() {
        let mut bytes = interval_struct(1, 0, [99, 0, 0, 0, 0]);
        let mut indicator: SQLLEN = bytes.len() as SQLLEN;
        let mut apd = byte_binding(&mut bytes, &mut indicator, SQL_C_INTERVAL_YEAR, SQL_DECIMAL);
        apd.column_size = 1;
        assert_eq!(materialize_one(apd).unwrap_err().sql_state, "22003");
    }

    #[test]
    fn interval_single_field_fraction_to_integer_succeeds() {
        let mut bytes = interval_struct(6, 0, [0, 0, 0, 59, 163_000_000]);
        let mut indicator: SQLLEN = bytes.len() as SQLLEN;
        let apd = byte_binding(
            &mut bytes,
            &mut indicator,
            SQL_C_INTERVAL_SECOND,
            SQL_INTEGER,
        );
        assert_eq!(
            materialize_one(apd).expect("the fraction is dropped"),
            value::Kind::Integer(59)
        );
    }

    #[test]
    fn interval_multi_field_to_exact_numeric_is_07006() {
        let mut bytes = interval_struct(10, 0, [63, 0, 0, 0, 0]);
        let mut indicator: SQLLEN = bytes.len() as SQLLEN;
        let apd = byte_binding(
            &mut bytes,
            &mut indicator,
            SQL_C_INTERVAL_DAY_TO_SECOND,
            SQL_INTEGER,
        );
        assert_eq!(materialize_one(apd).unwrap_err().sql_state, "07006");

        let mut bytes = interval_struct(10, 0, [63, 0, 0, 0, 0]);
        let mut indicator: SQLLEN = bytes.len() as SQLLEN;
        let mut apd = byte_binding(
            &mut bytes,
            &mut indicator,
            SQL_C_INTERVAL_DAY_TO_SECOND,
            SQL_DECIMAL,
        );
        apd.column_size = 10;
        assert_eq!(materialize_one(apd).unwrap_err().sql_state, "07006");
    }

    #[test]
    fn interval_same_class_target_succeeds() {
        let mut bytes = interval_struct(1, 0, [63, 0, 0, 0, 0]);
        let mut indicator: SQLLEN = bytes.len() as SQLLEN;
        let apd = byte_binding(
            &mut bytes,
            &mut indicator,
            SQL_C_INTERVAL_YEAR,
            SQL_INTERVAL_YEAR,
        );
        assert!(
            materialize_one(apd).is_ok(),
            "SQL_C_INTERVAL_YEAR -> SQL_INTERVAL_YEAR"
        );

        let mut bytes = interval_struct(10, 0, [63, 0, 0, 0, 0]);
        let mut indicator: SQLLEN = bytes.len() as SQLLEN;
        let apd = byte_binding(
            &mut bytes,
            &mut indicator,
            SQL_C_INTERVAL_DAY_TO_SECOND,
            SQL_INTERVAL_DAY_TO_SECOND,
        );
        assert!(
            materialize_one(apd).is_ok(),
            "SQL_C_INTERVAL_DAY_TO_SECOND -> SQL_INTERVAL_DAY_TO_SECOND"
        );
    }

    #[test]
    fn interval_field_truncation_is_22015() {
        // The DAY_TO_MINUTE target does not carry the SECOND field.
        let mut bytes = interval_struct(10, 0, [63, 0, 0, 30, 0]);
        let mut indicator: SQLLEN = bytes.len() as SQLLEN;
        let apd = byte_binding(
            &mut bytes,
            &mut indicator,
            SQL_C_INTERVAL_DAY_TO_SECOND,
            SQL_INTERVAL_DAY_TO_MINUTE,
        );
        assert_eq!(materialize_one(apd).unwrap_err().sql_state, "22015");
    }

    #[test]
    fn interval_leading_precision_overflow_is_22015() {
        let mut bytes = interval_struct(1, 0, [123, 0, 0, 0, 0]);
        let mut indicator: SQLLEN = bytes.len() as SQLLEN;
        let apd = byte_binding(
            &mut bytes,
            &mut indicator,
            SQL_C_INTERVAL_YEAR,
            SQL_INTERVAL_YEAR,
        );
        assert_eq!(materialize_one(apd).unwrap_err().sql_state, "22015");
    }

    #[test]
    fn interval_seconds_precision_truncation_is_22015() {
        let mut bytes = interval_struct(6, 0, [0, 0, 0, 0, 123_456_000]);
        let mut indicator: SQLLEN = bytes.len() as SQLLEN;
        let mut apd = byte_binding(
            &mut bytes,
            &mut indicator,
            SQL_C_INTERVAL_SECOND,
            SQL_INTERVAL_SECOND,
        );
        apd.decimal_digits = 3;
        assert_eq!(materialize_one(apd).unwrap_err().sql_state, "22015");

        let mut bytes = interval_struct(6, 0, [0, 0, 0, 0, 123_456_000]);
        let mut indicator: SQLLEN = bytes.len() as SQLLEN;
        let mut apd = byte_binding(
            &mut bytes,
            &mut indicator,
            SQL_C_INTERVAL_SECOND,
            SQL_INTERVAL_SECOND,
        );
        apd.decimal_digits = 6;
        assert!(
            materialize_one(apd).is_ok(),
            "six fractional digits fit the default seconds precision"
        );
    }

    #[test]
    fn interval_cross_class_target_is_07006() {
        let mut bytes = interval_struct(1, 0, [63, 0, 0, 0, 0]);
        let mut indicator: SQLLEN = bytes.len() as SQLLEN;
        let apd = byte_binding(
            &mut bytes,
            &mut indicator,
            SQL_C_INTERVAL_YEAR,
            SQL_INTERVAL_DAY,
        );
        assert_eq!(materialize_one(apd).unwrap_err().sql_state, "07006");

        let mut bytes = interval_struct(3, 0, [63, 0, 0, 0, 0]);
        let mut indicator: SQLLEN = bytes.len() as SQLLEN;
        let apd = byte_binding(
            &mut bytes,
            &mut indicator,
            SQL_C_INTERVAL_DAY,
            SQL_INTERVAL_YEAR,
        );
        assert_eq!(materialize_one(apd).unwrap_err().sql_state, "07006");
    }

    #[test]
    fn interval_approximate_target_is_07006() {
        for target in [SQL_REAL, SQL_DOUBLE] {
            let mut bytes = interval_struct(3, 0, [63, 0, 0, 0, 0]);
            let mut indicator: SQLLEN = bytes.len() as SQLLEN;
            let apd = byte_binding(&mut bytes, &mut indicator, SQL_C_INTERVAL_DAY, target);
            assert_eq!(
                materialize_one(apd).unwrap_err().sql_state,
                "07006",
                "target {target}"
            );
        }
    }

    #[test]
    fn interval_bit_binary_temporal_guid_targets_are_07006() {
        for target in [SQL_BIT, SQL_BINARY, SQL_TYPE_DATE, SQL_TIMESTAMP, SQL_GUID] {
            let mut bytes = interval_struct(3, 0, [63, 0, 0, 0, 0]);
            let mut indicator: SQLLEN = bytes.len() as SQLLEN;
            let apd = byte_binding(&mut bytes, &mut indicator, SQL_C_INTERVAL_DAY, target);
            assert_eq!(
                materialize_one(apd).unwrap_err().sql_state,
                "07006",
                "target {target}"
            );
        }
    }

    #[test]
    fn interval_ignores_indicator_and_buffer_length() {
        for indicator in [0, 99, SQLLEN::from(SQL_NTS)] {
            for buffer_length in [0, 1] {
                let mut bytes = interval_struct(1, 0, [63, 0, 0, 0, 0]);
                let mut indicator = indicator;
                let mut apd =
                    byte_binding(&mut bytes, &mut indicator, SQL_C_INTERVAL_YEAR, SQL_VARCHAR);
                apd.column_size = 2;
                apd.buffer_length = buffer_length;
                assert_eq!(
                    materialize_one(apd).expect("the 28 bytes are read"),
                    value::Kind::Text("63".to_owned()),
                    "indicator {indicator}, buffer length {buffer_length}"
                );
            }
        }
    }

    #[test]
    fn interval_null_data_is_null() {
        // The family check precedes the NULL value: a defined pair is a NULL
        // parameter and an undefined pair is 07006.
        let mut indicator: SQLLEN = SQL_NULL_DATA;
        let mut apd = binding(SQL_C_INTERVAL_YEAR, SQL_VARCHAR);
        apd.column_size = 2;
        apd.value = 0;
        apd.indicator = (&mut indicator as *mut SQLLEN) as usize;
        // SAFETY: a NULL parameter reads no value buffer.
        let parameters = unsafe { parameter_values(&[(1, apd)]) }.expect("null parameter");
        let cell = parameters[0].value.as_ref().expect("a cell");
        assert!(cell.null);
        assert!(cell.value.is_none());

        let mut indicator: SQLLEN = SQL_NULL_DATA;
        let mut apd = binding(SQL_C_INTERVAL_YEAR, SQL_REAL);
        apd.value = 0;
        apd.indicator = (&mut indicator as *mut SQLLEN) as usize;
        // SAFETY: a NULL parameter reads no value buffer.
        let error = unsafe { parameter_values(&[(1, apd)]) }.expect_err("an undefined pair");
        assert_eq!(error.sql_state, "07006");
    }

    #[test]
    fn interval_default_param_is_07s01() {
        let mut bytes = interval_struct(1, 0, [63, 0, 0, 0, 0]);
        let mut indicator: SQLLEN = SQL_DEFAULT_PARAM;
        let apd = byte_binding(&mut bytes, &mut indicator, SQL_C_INTERVAL_YEAR, SQL_VARCHAR);
        assert_eq!(materialize_one(apd).unwrap_err().sql_state, "07S01");
    }

    #[test]
    fn interval_data_at_execution_pair_check() {
        let bytes = interval_struct(1, 0, [63, 0, 0, 0, 0]);
        let assembled = BTreeMap::from([(1, Some(bytes.to_vec()))]);

        // A defined pair assembles the 28 bytes and converts them.
        let mut indicator: SQLLEN = SQL_DATA_AT_EXEC;
        let mut apd = binding(SQL_C_INTERVAL_YEAR, SQL_VARCHAR);
        apd.column_size = 2;
        apd.value = 0;
        apd.indicator = (&mut indicator as *mut SQLLEN) as usize;
        // SAFETY: the assembled bytes are the 28-byte SQL_INTERVAL_STRUCT.
        let parameters = unsafe {
            parameter_values_with_data_at_execution(&[(1, apd)], Some(&assembled), false, 0)
        }
        .expect("assembled interval");
        assert_eq!(kind_of(&parameters[0]), &value::Kind::Text("63".to_owned()));

        // An undefined pair is 07006 at the pair check before the assembled
        // value is decoded.
        let mut indicator: SQLLEN = SQL_DATA_AT_EXEC;
        let mut apd = binding(SQL_C_INTERVAL_YEAR, SQL_REAL);
        apd.value = 0;
        apd.indicator = (&mut indicator as *mut SQLLEN) as usize;
        // SAFETY: the pair check rejects before the assembled bytes are decoded.
        let error = unsafe {
            parameter_values_with_data_at_execution(&[(1, apd)], Some(&assembled), false, 0)
        }
        .expect_err("an undefined pair");
        assert_eq!(error.sql_state, "07006");
    }

    #[test]
    fn guid_struct_reorders_to_canonical() {
        let mut bytes = GUID_STRUCT.to_vec();
        let mut indicator: SQLLEN = bytes.len() as SQLLEN;
        let apd = guid_apd(&mut bytes, &mut indicator, SQL_GUID, 16);
        assert_eq!(
            materialize_one(apd).expect("SQL_C_GUID -> SQL_GUID"),
            value::Kind::Binary(GUID_CANONICAL.to_vec())
        );
    }

    #[test]
    fn guid_struct_renders_canonical_uppercase_text() {
        let mut bytes = GUID_STRUCT.to_vec();
        let mut indicator: SQLLEN = bytes.len() as SQLLEN;
        let apd = guid_apd(&mut bytes, &mut indicator, SQL_VARCHAR, 36);
        assert_eq!(
            materialize_one(apd).expect("SQL_C_GUID -> SQL_VARCHAR"),
            value::Kind::Text(GUID_TEXT.to_owned())
        );
    }

    #[test]
    fn guid_character_target_36_succeeds() {
        let mut bytes = GUID_STRUCT.to_vec();
        let mut indicator: SQLLEN = bytes.len() as SQLLEN;
        let apd = guid_apd(&mut bytes, &mut indicator, SQL_CHAR, 36);
        assert_eq!(
            materialize_one(apd).expect("36-character column"),
            value::Kind::Text(GUID_TEXT.to_owned())
        );
    }

    #[test]
    fn guid_character_target_35_is_22001() {
        let mut bytes = GUID_STRUCT.to_vec();
        let mut indicator: SQLLEN = bytes.len() as SQLLEN;
        let apd = guid_apd(&mut bytes, &mut indicator, SQL_CHAR, 35);
        assert_eq!(materialize_one(apd).unwrap_err().sql_state, "22001");
    }

    #[test]
    fn guid_character_target_zero_is_22001() {
        let mut bytes = GUID_STRUCT.to_vec();
        let mut indicator: SQLLEN = bytes.len() as SQLLEN;
        let apd = guid_apd(&mut bytes, &mut indicator, SQL_CHAR, 0);
        assert_eq!(materialize_one(apd).unwrap_err().sql_state, "22001");
    }

    #[test]
    fn guid_wide_character_target_counts_characters() {
        let mut bytes = GUID_STRUCT.to_vec();
        let mut indicator: SQLLEN = bytes.len() as SQLLEN;
        let apd = guid_apd(&mut bytes, &mut indicator, SQL_WVARCHAR, 36);
        assert_eq!(
            materialize_one(apd).expect("36-character wide column"),
            value::Kind::Text(GUID_TEXT.to_owned())
        );

        let mut bytes = GUID_STRUCT.to_vec();
        let mut indicator: SQLLEN = bytes.len() as SQLLEN;
        let apd = guid_apd(&mut bytes, &mut indicator, SQL_WVARCHAR, 35);
        assert_eq!(materialize_one(apd).unwrap_err().sql_state, "22001");
    }

    #[test]
    fn guid_input_ignores_indicator_and_buffer_length() {
        for indicator in [0, 99, SQLLEN::from(SQL_NTS)] {
            for buffer_length in [0, 1] {
                let mut bytes = GUID_STRUCT.to_vec();
                let mut indicator = indicator;
                let mut apd = guid_apd(&mut bytes, &mut indicator, SQL_VARCHAR, 36);
                apd.buffer_length = buffer_length;
                assert_eq!(
                    materialize_one(apd).expect("the 16 bytes are read"),
                    value::Kind::Text(GUID_TEXT.to_owned()),
                    "indicator {indicator}, buffer length {buffer_length}"
                );
            }
        }
    }

    #[test]
    fn guid_null_data_is_a_null_parameter() {
        let mut indicator: SQLLEN = SQL_NULL_DATA;
        let mut apd = binding(SQL_C_GUID, SQL_VARCHAR);
        apd.column_size = 36;
        apd.value = 0;
        apd.indicator = (&mut indicator as *mut SQLLEN) as usize;
        // SAFETY: a NULL parameter reads no value buffer.
        let parameters = unsafe { parameter_values(&[(1, apd)]) }.expect("null parameter");
        let cell = parameters[0].value.as_ref().expect("a cell");
        assert!(cell.null);
        assert!(cell.value.is_none());
    }

    #[test]
    fn guid_default_param_is_07s01() {
        let mut bytes = GUID_STRUCT.to_vec();
        let mut indicator: SQLLEN = SQL_DEFAULT_PARAM;
        let apd = guid_apd(&mut bytes, &mut indicator, SQL_VARCHAR, 36);
        assert_eq!(materialize_one(apd).unwrap_err().sql_state, "07S01");
    }

    #[test]
    fn guid_undefined_target_is_07006() {
        let mut bytes = GUID_STRUCT.to_vec();
        let mut indicator: SQLLEN = bytes.len() as SQLLEN;
        let apd = guid_apd(&mut bytes, &mut indicator, SQL_INTEGER, 10);
        assert_eq!(materialize_one(apd).unwrap_err().sql_state, "07006");
    }

    #[test]
    fn bit_to_interval_is_undefined() {
        let mut bit: u8 = 1;
        let mut indicator: SQLLEN = 0;
        let mut apd = binding(SQL_C_BIT, super::super::types::SQL_INTERVAL_DAY);
        apd.value = (&mut bit as *mut u8) as usize;
        apd.indicator = (&mut indicator as *mut SQLLEN) as usize;
        // The C to SQL: Bit table has no interval row.
        assert_eq!(materialize_one(apd).unwrap_err().sql_state, "07006");
    }

    #[test]
    fn leap_second_bounds_follow_the_gregorian_calendar() {
        let mut indicator: SQLLEN = 0;
        for second in [60u16, 61u16] {
            let mut time = TimeStruct {
                hour: 10,
                minute: 30,
                second,
            };
            let apd = struct_binding(&mut time, &mut indicator, SQL_C_TYPE_TIME, SQL_TYPE_TIME);
            assert_eq!(
                materialize_one(apd).expect("leap-second time"),
                value::Kind::Time(TimeValue {
                    hour: 10,
                    minute: 30,
                    second: u32::from(second),
                    nanosecond: 0,
                })
            );

            let mut timestamp = TimestampStruct {
                year: 2024,
                month: 2,
                day: 29,
                hour: 10,
                minute: 30,
                second,
                fraction: 0,
            };
            let apd = struct_binding(
                &mut timestamp,
                &mut indicator,
                SQL_C_TYPE_TIMESTAMP,
                SQL_TYPE_TIMESTAMP,
            );
            assert_eq!(
                materialize_one(apd).expect("leap-second timestamp"),
                value::Kind::Timestamp(TimestampValue {
                    year: 2024,
                    month: 2,
                    day: 29,
                    hour: 10,
                    minute: 30,
                    second: u32::from(second),
                    nanosecond: 0,
                })
            );
        }

        // 62 is out of range: an invalid structure is 22007.
        let mut time = TimeStruct {
            hour: 10,
            minute: 30,
            second: 62,
        };
        let apd = struct_binding(&mut time, &mut indicator, SQL_C_TYPE_TIME, SQL_TYPE_TIME);
        assert_eq!(materialize_one(apd).unwrap_err().sql_state, "22007");

        let mut timestamp = TimestampStruct {
            year: 2024,
            month: 2,
            day: 29,
            hour: 10,
            minute: 30,
            second: 62,
            fraction: 0,
        };
        let apd = struct_binding(
            &mut timestamp,
            &mut indicator,
            SQL_C_TYPE_TIMESTAMP,
            SQL_TYPE_TIMESTAMP,
        );
        assert_eq!(materialize_one(apd).unwrap_err().sql_state, "22007");

        // A character time literal with a leap second is accepted.
        let mut buffer = b"10:30:60\0".to_vec();
        let mut indicator: SQLLEN = 8;
        let apd = character_binding(&mut buffer, &mut indicator, SQL_TYPE_TIME, 8, 0);
        assert_eq!(
            materialize_one(apd).expect("character leap-second time"),
            value::Kind::Time(TimeValue {
                hour: 10,
                minute: 30,
                second: 60,
                nanosecond: 0,
            })
        );
    }

    #[test]
    fn odbc2_numeric_c_types_convert_like_the_3x_signed_aliases() {
        let mut indicator: SQLLEN = 0;

        // Success for 4 -> SQL_INTEGER, 5 -> SQL_SMALLINT, -6 -> SQL_TINYINT.
        let mut long: i32 = 42;
        let apd = struct_binding(&mut long, &mut indicator, SQL_C_LONG, SQL_INTEGER);
        assert_eq!(
            materialize_one(apd).expect("long to integer"),
            value::Kind::Integer(42)
        );
        let mut short: i16 = 42;
        let apd = struct_binding(&mut short, &mut indicator, SQL_C_SHORT, SQL_SMALLINT);
        assert_eq!(
            materialize_one(apd).expect("short to smallint"),
            value::Kind::Integer(42)
        );
        let mut tiny: i8 = 42;
        let apd = struct_binding(&mut tiny, &mut indicator, SQL_C_TINYINT, SQL_TINYINT);
        assert_eq!(
            materialize_one(apd).expect("tinyint to tinyint"),
            value::Kind::Integer(42)
        );

        // Each C type accepts its full signed range: i32 -> SQL_BIGINT,
        // i16 -> SQL_INTEGER, i8 -> SQL_SMALLINT.
        for (long, short, tiny) in [(i32::MIN, i16::MIN, i8::MIN), (i32::MAX, i16::MAX, i8::MAX)] {
            let mut long = long;
            let apd = struct_binding(&mut long, &mut indicator, SQL_C_LONG, SQL_BIGINT);
            assert_eq!(
                materialize_one(apd).expect("long range"),
                value::Kind::Integer(i64::from(long))
            );
            let mut short = short;
            let apd = struct_binding(&mut short, &mut indicator, SQL_C_SHORT, SQL_INTEGER);
            assert_eq!(
                materialize_one(apd).expect("short range"),
                value::Kind::Integer(i64::from(short))
            );
            let mut tiny = tiny;
            let apd = struct_binding(&mut tiny, &mut indicator, SQL_C_TINYINT, SQL_SMALLINT);
            assert_eq!(
                materialize_one(apd).expect("tiny range"),
                value::Kind::Integer(i64::from(tiny))
            );
        }

        // The length/indicator is ignored for a fixed read: the whole 4-byte
        // buffer is read whether the indicator says 0 or 1.
        for declared in [0, 1] {
            let mut long: i32 = -7;
            let mut apd = struct_binding(&mut long, &mut indicator, SQL_C_LONG, SQL_BIGINT);
            apd.buffer_length = declared;
            indicator = declared;
            assert_eq!(
                materialize_one(apd).expect("long fixed read"),
                value::Kind::Integer(-7),
                "indicator {declared}"
            );
        }
    }

    #[test]
    fn odbc2_numeric_c_ids_follow_the_c_to_sql_numeric_rows() {
        use super::super::types::{
            SQL_INTERVAL_DAY, SQL_INTERVAL_DAY_TO_SECOND, SQL_INTERVAL_HOUR, SQL_INTERVAL_MONTH,
        };

        let mut indicator: SQLLEN = 0;

        // Character target: the rendered digits must fit ColumnSize (22001).
        let mut long: i32 = 12_345;
        let mut apd = struct_binding(&mut long, &mut indicator, SQL_C_LONG, SQL_VARCHAR);
        apd.column_size = 5;
        assert_eq!(
            materialize_one(apd).expect("long text"),
            value::Kind::Text("12345".to_owned())
        );
        let mut apd = struct_binding(&mut long, &mut indicator, SQL_C_LONG, SQL_VARCHAR);
        apd.column_size = 4;
        assert_eq!(materialize_one(apd).unwrap_err().sql_state, "22001");

        let mut short: i16 = 1234;
        let mut apd = struct_binding(&mut short, &mut indicator, SQL_C_SHORT, SQL_VARCHAR);
        apd.column_size = 4;
        assert_eq!(
            materialize_one(apd).expect("short text"),
            value::Kind::Text("1234".to_owned())
        );
        let mut apd = struct_binding(&mut short, &mut indicator, SQL_C_SHORT, SQL_VARCHAR);
        apd.column_size = 3;
        assert_eq!(materialize_one(apd).unwrap_err().sql_state, "22001");

        let mut tiny: i8 = 100;
        let mut apd = struct_binding(&mut tiny, &mut indicator, SQL_C_TINYINT, SQL_VARCHAR);
        apd.column_size = 3;
        assert_eq!(
            materialize_one(apd).expect("tiny text"),
            value::Kind::Text("100".to_owned())
        );
        let mut apd = struct_binding(&mut tiny, &mut indicator, SQL_C_TINYINT, SQL_VARCHAR);
        apd.column_size = 2;
        assert_eq!(materialize_one(apd).unwrap_err().sql_state, "22001");

        // Whole-digit loss to SQL_TINYINT is 22003.
        let mut long: i32 = 1000;
        let apd = struct_binding(&mut long, &mut indicator, SQL_C_LONG, SQL_TINYINT);
        assert_eq!(materialize_one(apd).unwrap_err().sql_state, "22003");
        let mut short: i16 = 1000;
        let apd = struct_binding(&mut short, &mut indicator, SQL_C_SHORT, SQL_TINYINT);
        assert_eq!(materialize_one(apd).unwrap_err().sql_state, "22003");

        // A decimal target pads the scale: 42 -> 42.00.
        let mut long: i32 = 42;
        let mut apd = struct_binding(&mut long, &mut indicator, SQL_C_LONG, SQL_DECIMAL);
        apd.column_size = 5;
        apd.decimal_digits = 2;
        assert_eq!(
            materialize_one(apd).expect("decimal"),
            value::Kind::DecimalValue(DecimalValue {
                unscaled: 4200,
                scale: 2,
                unscaled_be: Vec::new(),
            })
        );

        // Approximate targets accept every value from these sources.
        let mut long: i32 = 42;
        let apd = struct_binding(&mut long, &mut indicator, SQL_C_LONG, SQL_DOUBLE);
        assert_eq!(
            materialize_one(apd).expect("long double"),
            value::Kind::DoubleValue(42.0)
        );
        let mut short: i16 = -42;
        let apd = struct_binding(&mut short, &mut indicator, SQL_C_SHORT, SQL_DOUBLE);
        assert_eq!(
            materialize_one(apd).expect("short double"),
            value::Kind::DoubleValue(-42.0)
        );
        let mut tiny: i8 = 42;
        let apd = struct_binding(&mut tiny, &mut indicator, SQL_C_TINYINT, SQL_DOUBLE);
        assert_eq!(
            materialize_one(apd).expect("tiny double"),
            value::Kind::DoubleValue(42.0)
        );

        // Bit: 0 and 1 convert; 2 and -1 are out of range (22003).
        for (value, expected) in [(1, true), (0, false)] {
            let mut long: i32 = value;
            let apd = struct_binding(&mut long, &mut indicator, SQL_C_LONG, SQL_BIT);
            assert_eq!(
                materialize_one(apd).expect("bit"),
                value::Kind::Bit(expected),
                "value {value}"
            );
        }
        for value in [2, -1] {
            let mut long: i32 = value;
            let apd = struct_binding(&mut long, &mut indicator, SQL_C_LONG, SQL_BIT);
            assert_eq!(
                materialize_one(apd).unwrap_err().sql_state,
                "22003",
                "value {value}"
            );
        }

        // A defined single-field interval pair is deferred (HYC00); a
        // multi-field interval and a non-numeric target are undefined (07006).
        let mut long: i32 = 42;
        for target in [SQL_INTERVAL_DAY, SQL_INTERVAL_MONTH, SQL_INTERVAL_HOUR] {
            let apd = struct_binding(&mut long, &mut indicator, SQL_C_LONG, target);
            assert_eq!(
                materialize_one(apd).unwrap_err().sql_state,
                "HYC00",
                "target {target}"
            );
        }
        let mut short: i16 = 42;
        let apd = struct_binding(&mut short, &mut indicator, SQL_C_SHORT, SQL_INTERVAL_DAY);
        assert_eq!(materialize_one(apd).unwrap_err().sql_state, "HYC00");
        let mut tiny: i8 = 42;
        let apd = struct_binding(&mut tiny, &mut indicator, SQL_C_TINYINT, SQL_INTERVAL_HOUR);
        assert_eq!(materialize_one(apd).unwrap_err().sql_state, "HYC00");

        let apd = struct_binding(
            &mut long,
            &mut indicator,
            SQL_C_LONG,
            SQL_INTERVAL_DAY_TO_SECOND,
        );
        assert_eq!(materialize_one(apd).unwrap_err().sql_state, "07006");
        let apd = struct_binding(&mut long, &mut indicator, SQL_C_LONG, SQL_TYPE_DATE);
        assert_eq!(materialize_one(apd).unwrap_err().sql_state, "07006");
    }

    #[test]
    fn odbc2_numeric_c_ids_read_by_argument_position() {
        let mut indicator: SQLLEN = 0;

        // The same values also name SQL types; the C reading selects the source
        // rows. A 4-byte 65536 does not fit SQL_SMALLINT, so a two-byte SQL
        // reading (which would see zero) cannot be what produced the result.
        let mut long: i32 = 65_536;
        let apd = struct_binding(&mut long, &mut indicator, SQL_C_LONG, SQL_SMALLINT);
        assert_eq!(materialize_one(apd).unwrap_err().sql_state, "22003");

        // The overlap cases still bind and convert successfully.
        let mut long: i32 = 42;
        let apd = struct_binding(&mut long, &mut indicator, SQL_C_LONG, SQL_SMALLINT);
        assert_eq!(
            materialize_one(apd).expect("(4, SQL_SMALLINT)"),
            value::Kind::Integer(42)
        );
        let mut short: i16 = 42;
        let apd = struct_binding(&mut short, &mut indicator, SQL_C_SHORT, SQL_INTEGER);
        assert_eq!(
            materialize_one(apd).expect("(5, SQL_INTEGER)"),
            value::Kind::Integer(42)
        );
        let mut tiny: i8 = 42;
        let apd = struct_binding(&mut tiny, &mut indicator, SQL_C_TINYINT, SQL_TINYINT);
        assert_eq!(
            materialize_one(apd).expect("(-6, SQL_TINYINT)"),
            value::Kind::Integer(42)
        );
    }

    #[test]
    fn odbc2_numeric_c_ids_decode_data_at_execution_and_indicator_modes() {
        // The assembled chunk decodes at the C type's signed width.
        let apd = binding(SQL_C_LONG, SQL_INTEGER);
        // SAFETY: the slice is exactly the C type's size.
        let long = unsafe { input_from_bytes(&apd, &(-7i32).to_le_bytes()) }.expect("long");
        assert!(matches!(long, InputValue::Integer(-7)));
        let apd = binding(SQL_C_SHORT, SQL_SMALLINT);
        // SAFETY: the slice is exactly the C type's size.
        let short = unsafe { input_from_bytes(&apd, &(-300i16).to_le_bytes()) }.expect("short");
        assert!(matches!(short, InputValue::Integer(-300)));
        let apd = binding(SQL_C_TINYINT, SQL_TINYINT);
        // SAFETY: the slice is exactly the C type's size.
        let tiny = unsafe { input_from_bytes(&apd, &(-5i8).to_le_bytes()) }.expect("tiny");
        assert!(matches!(tiny, InputValue::Integer(-5)));

        // SQL_NULL_DATA binds a NULL parameter without reading the buffer.
        let mut null_indicator: SQLLEN = SQL_NULL_DATA;
        let mut apd = binding(SQL_C_LONG, SQL_BIGINT);
        apd.value = 0;
        apd.indicator = (&mut null_indicator as *mut SQLLEN) as usize;
        // SAFETY: the NULL binding's value buffer is never read.
        let parameters = unsafe { parameter_values(&[(1, apd)]) }.expect("null parameter");
        assert!(parameters[0].value.as_ref().expect("cell").null);

        // A data-at-execution marker is not read as an ordinary length.
        let mut data_at_exec: SQLLEN = SQL_DATA_AT_EXEC;
        let mut apd = binding(SQL_C_LONG, SQL_INTEGER);
        apd.indicator = (&mut data_at_exec as *mut SQLLEN) as usize;
        // SAFETY: the data-at-execution binding's value buffer is not read.
        let error = unsafe { parameter_values(&[(1, apd)]) }.expect_err("data at execution");
        assert_eq!(error.sql_state, "HYC00");

        // SQL_DEFAULT_PARAM is 07S01.
        let mut default: SQLLEN = SQL_DEFAULT_PARAM;
        let mut apd = binding(SQL_C_LONG, SQL_INTEGER);
        apd.indicator = (&mut default as *mut SQLLEN) as usize;
        let error = unsafe { parameter_values(&[(1, apd)]) }.expect_err("default parameter");
        assert_eq!(error.sql_state, "07S01");
    }

    /// Drive an ANSI character binding to a target and return the diagnostic it
    /// rejects.
    fn character_diagnostic(
        text: &str,
        parameter_type: SQLSMALLINT,
        column_size: SQLLEN,
        decimal_digits: SQLLEN,
    ) -> ConvertError {
        let mut buffer = text.as_bytes().to_vec();
        buffer.push(0);
        let mut indicator: SQLLEN = text.len() as SQLLEN;
        let apd = character_binding(
            &mut buffer,
            &mut indicator,
            parameter_type,
            column_size,
            decimal_digits,
        );
        // SAFETY: the buffers above outlive the call.
        unsafe { parameter_values(&[(1, apd)]) }.expect_err("rejected character value")
    }

    /// Drive a `SQL_C_DOUBLE` binding to a target and return the diagnostic it
    /// rejects.
    fn double_diagnostic(
        value: f64,
        parameter_type: SQLSMALLINT,
        column_size: SQLLEN,
        decimal_digits: SQLLEN,
    ) -> ConvertError {
        let mut value = value;
        let mut indicator: SQLLEN = 0;
        let mut apd = binding(SQL_C_DOUBLE, parameter_type);
        apd.value = (&mut value as *mut f64) as usize;
        apd.indicator = (&mut indicator as *mut SQLLEN) as usize;
        apd.column_size = column_size;
        apd.decimal_digits = decimal_digits;
        // SAFETY: the buffers above outlive the call.
        unsafe { parameter_values(&[(1, apd)]) }.expect_err("rejected approximate value")
    }

    #[test]
    fn conversion_diagnostics_do_not_echo_the_bound_text() {
        const SENTINEL: &str = "s3cr3t-value";

        // A text that is not a date, time, timestamp, or numeric literal names
        // the expected family but not the value it rejected.
        for target in [
            SQL_TYPE_DATE,
            SQL_DATE,
            SQL_TYPE_TIME,
            SQL_TIME,
            SQL_TYPE_TIMESTAMP,
            SQL_TIMESTAMP,
        ] {
            let error = character_diagnostic(SENTINEL, target, 10, 0);
            assert_eq!(error.sql_state, "22018", "target {target}");
            assert!(
                !error.message.contains(SENTINEL),
                "target {target}: {}",
                error.message
            );
        }
        for target in [SQL_INTEGER, SQL_DECIMAL] {
            let error = character_diagnostic(SENTINEL, target, 10, 0);
            assert_eq!(error.sql_state, "22018", "target {target}");
            assert!(
                !error.message.contains(SENTINEL),
                "target {target}: {}",
                error.message
            );
        }

        // Whole-digit loss and fractional truncation to an integer target.
        for (text, expected) in [("2147483648", "22001"), ("3.5", "22001")] {
            let error = character_diagnostic(text, SQL_INTEGER, 0, 0);
            assert_eq!(error.sql_state, expected, "text {text}");
            assert!(
                !error.message.contains(text),
                "text {text}: {}",
                error.message
            );
        }

        // Decimal target: numeric literal, fractional truncation at the bound
        // scale, whole-digit loss for the bound precision, and the
        // representable domain.
        for (text, column_size, decimal_digits, expected) in [
            (SENTINEL, 10, 0, "22018"),
            ("1.2345", 10, 2, "22001"),
            ("1234", 2, 0, "22001"),
            ("99999999999999999999", 38, 0, "22003"),
        ] {
            let error = character_diagnostic(text, SQL_DECIMAL, column_size, decimal_digits);
            assert_eq!(error.sql_state, expected, "text {text}");
            assert!(
                !error.message.contains(text),
                "text {text}: {}",
                error.message
            );
        }
    }

    #[test]
    fn conversion_diagnostics_do_not_echo_the_bound_double() {
        const SENTINEL: f64 = 1.0e19;
        let sentinel = SENTINEL.to_string();

        // An approximate value out of range for an integer target.
        let error = double_diagnostic(SENTINEL, SQL_INTEGER, 0, 0);
        assert_eq!(error.sql_state, "22003");
        assert!(
            !error.message.contains(sentinel.as_str()),
            "{}",
            error.message
        );

        // The representable decimal domain.
        let error = double_diagnostic(SENTINEL, SQL_DECIMAL, 38, 0);
        assert_eq!(error.sql_state, "22003");
        assert!(
            !error.message.contains(sentinel.as_str()),
            "{}",
            error.message
        );

        // A whole-digit loss against the bound precision.
        const PRECISION_VALUE: f64 = 98_765.0;
        let precision_value = PRECISION_VALUE.to_string();
        let error = double_diagnostic(PRECISION_VALUE, SQL_DECIMAL, 3, 0);
        assert_eq!(error.sql_state, "22003");
        assert!(
            !error.message.contains(precision_value.as_str()),
            "{}",
            error.message
        );
    }

    #[test]
    fn conversion_diagnostics_do_not_echo_the_bound_bit_or_binary_text() {
        // Character to bit: a fractional value is 22001 and a whole value
        // outside the domain is 22003; neither names the parsed number.
        for (text, expected) in [("1.5", "22001"), ("2", "22003")] {
            let error = character_diagnostic(text, SQL_BIT, 0, 0);
            assert_eq!(error.sql_state, expected, "text {text}");
            assert!(
                !error.message.contains(text),
                "text {text}: {}",
                error.message
            );
        }

        // Character to binary: a non-hexadecimal pair is 22018 and does not
        // echo the sentinel text or its decimal code units.
        let error =
            character_hex_result(b"zz", 2, SQL_BINARY, 2).expect_err("a non-hexadecimal pair");
        assert_eq!(error.sql_state, "22018");
        assert!(!error.message.contains("zz"), "{}", error.message);
        assert!(!error.message.contains("122"), "{}", error.message);
    }
}
