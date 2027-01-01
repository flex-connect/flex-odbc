//! Materializing `SQLBindParameter` input values for execute requests.
//!
//! The application binds a C type and an SQL type; the wire carries the
//! SQL-typed value (ADR 0004 decision 3). This module reads each bound application buffer,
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
use crate::odbc::binding::{ColumnBinding, ParameterBinding};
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
    let indicator = unsafe { (binding.indicator as *const SQLLEN).read_unaligned() };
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
            let indicator = unsafe { (binding.indicator as *const SQLLEN).read_unaligned() };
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
        unsafe { (binding.indicator as *const SQLLEN).read_unaligned() }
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
            InputValue::Integer(i64::from(unsafe { read_unaligned::<i8>(pointer) }))
        }
        SQL_C_UTINYINT => {
            // SAFETY: a fixed-size C target has its type's size.
            InputValue::Integer(i64::from(unsafe { read_unaligned::<u8>(pointer) }))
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
            InputValue::Bit(unsafe { read_unaligned::<u8>(pointer) } != 0)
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

/// Copy `len` bytes from an application pointer that may be unaligned.
///
/// A zero-length copy returns an empty `Vec` without forming a slice from
/// `pointer` (`from_raw_parts` requires alignment even for length 0).
///
/// # Safety
///
/// The caller guarantees `pointer` is readable for `len` bytes.
unsafe fn copy_app_bytes(pointer: *const u8, len: usize) -> Vec<u8> {
    if len == 0 {
        return Vec::new();
    }
    let mut out = Vec::with_capacity(len);
    // SAFETY: the caller guarantees `len` readable bytes; the destination
    // heap buffer is aligned.
    unsafe {
        std::ptr::copy_nonoverlapping(pointer, out.as_mut_ptr(), len);
        out.set_len(len);
    }
    out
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
            unsafe { indicator.write_unaligned(SQL_NULL_DATA) };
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
                    unsafe { indicator.write_unaligned(bytes.len() as SQLLEN) };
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
                    unsafe { indicator.write_unaligned(bytes.len() as SQLLEN) };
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
        unsafe { (binding.indicator as *mut SQLLEN).write_unaligned(SQL_NULL_DATA) };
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
        unsafe { indicator.write_unaligned(encoded.len() as SQLLEN) };
    }
    copied < encoded.len() || length < unit
}

#[cfg(test)]
mod tests;
