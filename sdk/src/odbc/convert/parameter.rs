//! Materializing `SQLBindParameter` input values for execute requests.
//!
//! The application binds a C type and an SQL type; the wire carries the
//! SQL-typed value (ADR 0004). This module reads each bound application buffer,
//! converts it to the binding's SQL type family, and returns one proto
//! `Parameter` per bound number. A NULL binding becomes a NULL `Cell`; an
//! unbound number is omitted from the request.
//!
//! Character C data (`SQL_C_CHAR`/`SQL_C_WCHAR`) converts to the exact-numeric
//! and timestamp SQL targets; date/time SQL targets, binary values,
//! approximate-to-decimal, and data-at-execution remain deferred.

use std::collections::BTreeMap;
use std::time::{SystemTime, UNIX_EPOCH};

use flex_odbc_proto::{
    Cell, DecimalValue, OutputParameter, Parameter, TimestampValue, Value, value,
};

use super::ConvertError;
use super::types::{
    SQL_BIGINT, SQL_BIT, SQL_C_BIT, SQL_C_CHAR, SQL_C_DOUBLE, SQL_C_FLOAT, SQL_C_SBIGINT,
    SQL_C_SLONG, SQL_C_SSHORT, SQL_C_STINYINT, SQL_C_TYPE_TIMESTAMP, SQL_C_UBIGINT, SQL_C_ULONG,
    SQL_C_USHORT, SQL_C_UTINYINT, SQL_C_WCHAR, SQL_CHAR, SQL_DATE, SQL_DECIMAL, SQL_DOUBLE,
    SQL_FLOAT, SQL_GUID, SQL_INTEGER, SQL_LONGVARCHAR, SQL_NUMERIC, SQL_REAL, SQL_SMALLINT,
    SQL_TIME, SQL_TIMESTAMP, SQL_TINYINT, SQL_TYPE_DATE, SQL_TYPE_TIME, SQL_TYPE_TIMESTAMP,
    SQL_VARCHAR, SQL_WCHAR, SQL_WLONGVARCHAR, SQL_WVARCHAR, descriptor_c_type_size,
    is_character_c_type,
};
use super::value::{integer_in_range, valid_timestamp};
use crate::ipc::grpc::MAX_MESSAGE_SIZE;
use crate::odbc::descriptor::{ColumnBinding, ParameterBinding};
use crate::odbc::{
    SQL_DATA_AT_EXEC, SQL_DEFAULT_PARAM, SQL_LEN_DATA_AT_EXEC_OFFSET, SQL_NTS, SQL_NULL_DATA,
    SQL_PARAM_INPUT, SQL_PARAM_INPUT_OUTPUT, SQL_PARAM_OUTPUT, SQLLEN, SQLSMALLINT,
};
use crate::platform::{decode_ansi, encode_ansi, is_ansi_lead_byte};

/// Upper bound for one parameter's character data, matching the other
/// application-string reads.
pub(crate) const MAX_PARAMETER_BYTES: usize = 1 << 20;

/// Whether an SQL type is a character family target.
pub fn is_character_sql_type(sql_type: SQLSMALLINT) -> bool {
    matches!(
        sql_type,
        SQL_CHAR | SQL_VARCHAR | SQL_LONGVARCHAR | SQL_WCHAR | SQL_WVARCHAR | SQL_WLONGVARCHAR
    )
}

/// Whether an SQL type is a binary family target.
pub fn is_binary_sql_type(sql_type: SQLSMALLINT) -> bool {
    matches!(
        sql_type,
        super::types::SQL_BINARY | super::types::SQL_VARBINARY | super::types::SQL_LONGVARBINARY
    )
}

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

/// One C buffer read from the application, before SQL-type conversion.
enum InputValue {
    Integer(i64),
    Unsigned(u64),
    Double(f64),
    Bit(bool),
    Text(String),
    Timestamp(TimestampValue),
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
) -> Result<Cell, ConvertError> {
    let local_indicator: SQLLEN;
    let indicator = if binding.indicator == 0 {
        local_indicator = match binding.target_type {
            SQL_C_CHAR | SQL_C_WCHAR => SQLLEN::from(SQL_NTS),
            _ => 0,
        };
        std::ptr::addr_of!(local_indicator) as usize
    } else {
        binding.indicator
    };
    let parameter = ParameterBinding {
        value_type: binding.target_type,
        parameter_type: sql_type,
        parameter_kind: SQL_PARAM_INPUT,
        value: binding.target_value,
        buffer_length: binding.buffer_length,
        indicator,
        column_size,
        decimal_digits: 0,
    };
    // SAFETY: forwarded from the caller; the binding contract covers the read.
    let input = unsafe { read_input(&parameter)? };
    convert(input, &parameter)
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
) -> Result<Vec<Parameter>, ConvertError> {
    // SAFETY: forwarded from the caller.
    unsafe { parameter_values_with_data_at_execution(bindings, None) }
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
            if binding.parameter_kind == SQL_PARAM_OUTPUT {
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
        if binding.parameter_kind == SQL_PARAM_OUTPUT {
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
) -> Result<Vec<Parameter>, ConvertError> {
    use prost::Message as _;

    let mut parameters = Vec::with_capacity(bindings.len());
    let mut total = 0usize;
    for (number, binding) in bindings {
        // An output-only binding carries its direction and no input value; the
        // application's buffers are written after a successful reply.
        let value = if binding.parameter_kind == SQL_PARAM_OUTPUT {
            None
        } else if let Some(bytes) = assembled.and_then(|values| values.get(number)) {
            let input = match bytes {
                // SAFETY: the assembled bytes came from the application's
                // SQLPutData chunks, which the state machine validated.
                Some(bytes) => Some(unsafe { input_from_bytes(binding, bytes)? }),
                None => None,
            };
            Some(convert(input, binding)?)
        } else {
            // SAFETY: forwarded from the caller; the APD binding contract
            // guarantees the buffers outlive the execution.
            let input = unsafe { read_input(binding)? };
            Some(convert(input, binding)?)
        };
        let number = u32::try_from(*number)
            .map_err(|_| ConvertError::out_of_range("parameter number exceeds the wire range"))?;
        let parameter = Parameter {
            number,
            sql_type: i32::from(binding.parameter_type),
            value,
            input_output_type: input_output_type(binding.parameter_kind),
        };
        let element_len = parameter
            .encoded_len()
            .checked_add(PARAMETER_FIELD_OVERHEAD)
            .and_then(|element_len| total.checked_add(element_len))
            .ok_or_else(|| {
                ConvertError::invalid_length("the bound parameters exceed the 64 MiB request limit")
            })?;
        if element_len > MAX_MESSAGE_SIZE {
            return Err(ConvertError::invalid_length(
                "the bound parameters exceed the 64 MiB request limit",
            ));
        }
        total = element_len;
        parameters.push(parameter);
    }
    Ok(parameters)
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
    let input = match binding.value_type {
        SQL_C_CHAR => InputValue::Text(decode_ansi(bytes)),
        SQL_C_WCHAR => {
            let units: Vec<u16> = bytes
                .chunks_exact(2)
                .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
                .collect();
            InputValue::Text(String::from_utf16_lossy(&units))
        }
        SQL_C_STINYINT => {
            // SAFETY: the state machine stores a fixed C value at its type's size.
            InputValue::Integer(i64::from(unsafe { fixed::<i8>(bytes)? }))
        }
        SQL_C_UTINYINT => {
            // SAFETY: the state machine stores a fixed C value at its type's size.
            InputValue::Integer(i64::from(unsafe { fixed::<u8>(bytes)? }))
        }
        SQL_C_SSHORT => {
            // SAFETY: the state machine stores a fixed C value at its type's size.
            InputValue::Integer(i64::from(unsafe { fixed::<i16>(bytes)? }))
        }
        SQL_C_USHORT => {
            // SAFETY: the state machine stores a fixed C value at its type's size.
            InputValue::Integer(i64::from(unsafe { fixed::<u16>(bytes)? }))
        }
        SQL_C_SLONG => {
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
        SQL_C_TYPE_TIMESTAMP => {
            // SAFETY: the state machine stores a fixed C value at its type's size.
            let timestamp = unsafe { fixed::<TimestampStruct>(bytes)? };
            InputValue::Timestamp(timestamp_value(timestamp)?)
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
unsafe fn read_input(binding: &ParameterBinding) -> Result<Option<InputValue>, ConvertError> {
    let local_indicator: SQLLEN;
    let indicator = if binding.indicator == 0 {
        local_indicator = match binding.value_type {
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

    let pointer = binding.value as *const u8;
    if pointer.is_null() {
        // SQLBindParameter permits a null value pointer only with a NULL or
        // data-at-execution indicator, both handled above.
        return Err(ConvertError::invalid_length(
            "a bound parameter has no value buffer",
        ));
    }

    let input = match binding.value_type {
        SQL_C_CHAR => {
            // SAFETY: forwarded from the caller.
            let bytes = unsafe { character_bytes(pointer, indicator, binding.buffer_length, 1)? };
            InputValue::Text(decode_ansi(&bytes))
        }
        SQL_C_WCHAR => {
            // SAFETY: forwarded from the caller.
            let bytes = unsafe { character_bytes(pointer, indicator, binding.buffer_length, 2)? };
            let units: Vec<u16> = bytes
                .chunks_exact(2)
                .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
                .collect();
            InputValue::Text(String::from_utf16_lossy(&units))
        }
        SQL_C_STINYINT => {
            // SAFETY: a fixed-size C target has its type's size.
            InputValue::Integer(i64::from(unsafe { *pointer.cast::<i8>() }))
        }
        SQL_C_UTINYINT => {
            // SAFETY: a fixed-size C target has its type's size.
            InputValue::Integer(i64::from(unsafe { *pointer }))
        }
        SQL_C_SSHORT => {
            // SAFETY: a fixed-size C target has its type's size.
            InputValue::Integer(i64::from(unsafe { read_unaligned::<i16>(pointer) }))
        }
        SQL_C_USHORT => {
            // SAFETY: a fixed-size C target has its type's size.
            InputValue::Integer(i64::from(unsafe { read_unaligned::<u16>(pointer) }))
        }
        SQL_C_SLONG => {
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
        SQL_C_TYPE_TIMESTAMP => {
            // SAFETY: a fixed-size C target has its type's size.
            let timestamp = unsafe { read_unaligned::<TimestampStruct>(pointer) };
            InputValue::Timestamp(timestamp_value(timestamp)?)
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

/// Read a character parameter's bytes. `unit` is 1 for `SQL_C_CHAR` and 2 for
/// `SQL_C_WCHAR` (the length indicator is in bytes for both).
///
/// # Safety
///
/// The caller guarantees the buffer is readable for the length the indicator
/// describes, or NUL-terminated when the indicator is `SQL_NTS`.
unsafe fn character_bytes(
    pointer: *const u8,
    indicator: SQLLEN,
    buffer_length: SQLLEN,
    unit: usize,
) -> Result<Vec<u8>, ConvertError> {
    if indicator == SQLLEN::from(SQL_NTS) {
        let mut length = 0usize;
        while length < MAX_PARAMETER_BYTES {
            // SAFETY: forwarded from the caller; a NUL-terminated buffer is
            // readable through its terminator.
            let terminated = (0..unit).all(|offset| unsafe { *pointer.add(length + offset) } == 0);
            if terminated {
                // SAFETY: `length` readable bytes precede the terminator.
                return Ok(unsafe { std::slice::from_raw_parts(pointer, length) }.to_vec());
            }
            length += unit;
        }
        return Err(ConvertError::invalid_length(
            "parameter text is longer than 1 MiB",
        ));
    }

    if indicator < 0 {
        return Err(ConvertError::invalid_length(format!(
            "invalid parameter length indicator {indicator}"
        )));
    }
    let length = indicator as usize;
    if length > MAX_PARAMETER_BYTES {
        return Err(ConvertError::invalid_length(
            "parameter text is longer than 1 MiB",
        ));
    }
    if buffer_length > 0 && length > buffer_length as usize {
        return Err(ConvertError::invalid_length(format!(
            "parameter length {length} exceeds the bound buffer length {buffer_length}"
        )));
    }
    // SAFETY: the caller guarantees `length` readable bytes, and the bound
    // buffer length covers them when the application supplied one.
    Ok(unsafe { std::slice::from_raw_parts(pointer, length) }.to_vec())
}

fn timestamp_value(timestamp: TimestampStruct) -> Result<TimestampValue, ConvertError> {
    let value = TimestampValue {
        year: i32::from(timestamp.year),
        month: u32::from(timestamp.month),
        day: u32::from(timestamp.day),
        hour: u32::from(timestamp.hour),
        minute: u32::from(timestamp.minute),
        second: u32::from(timestamp.second),
        nanosecond: timestamp.fraction,
    };
    if !valid_timestamp(&value) {
        return Err(ConvertError::invalid_datetime(
            "a timestamp parameter has an invalid calendar field",
        ));
    }
    Ok(value)
}

/// Convert one read C value to the binding's SQL type family.
fn convert(input: Option<InputValue>, binding: &ParameterBinding) -> Result<Cell, ConvertError> {
    let Some(input) = input else {
        return Ok(Cell {
            null: true,
            value: None,
        });
    };

    let kind = match binding.parameter_type {
        SQL_CHAR | SQL_VARCHAR | SQL_LONGVARCHAR | SQL_WCHAR | SQL_WVARCHAR | SQL_WLONGVARCHAR
        | SQL_GUID => text_target(&input, binding)?,
        SQL_TINYINT | SQL_SMALLINT | SQL_INTEGER | SQL_BIGINT => {
            value::Kind::Integer(integer_target(input, binding.parameter_type)?)
        }
        SQL_REAL | SQL_FLOAT | SQL_DOUBLE => {
            value::Kind::DoubleValue(double_target(input, binding.parameter_type)?)
        }
        SQL_BIT => value::Kind::Bit(bit_target(input)?),
        SQL_NUMERIC | SQL_DECIMAL => value::Kind::DecimalValue(decimal_target(input, binding)?),
        SQL_TIMESTAMP | SQL_TYPE_TIMESTAMP => match input {
            InputValue::Timestamp(timestamp) => value::Kind::Timestamp(timestamp),
            InputValue::Text(text) => value::Kind::Timestamp(timestamp_text(&text, binding)?),
            _ => {
                return Err(ConvertError::restricted(
                    "only a timestamp or character C value can bind to a timestamp parameter",
                ));
            }
        },
        SQL_TYPE_DATE | SQL_TYPE_TIME | SQL_DATE | SQL_TIME => {
            return Err(ConvertError::unsupported(
                "date and time parameter targets are not implemented",
            ));
        }
        other => {
            return Err(ConvertError::unsupported(format!(
                "SQL parameter type {other} is not implemented"
            )));
        }
    };

    Ok(Cell {
        null: false,
        value: Some(Value { kind: Some(kind) }),
    })
}

fn text_target(
    input: &InputValue,
    binding: &ParameterBinding,
) -> Result<value::Kind, ConvertError> {
    let text = text_form(input)?;
    let limit = binding.column_size;
    if limit > 0 {
        let wide = matches!(
            binding.parameter_type,
            SQL_WCHAR | SQL_WVARCHAR | SQL_WLONGVARCHAR
        );
        let length = if wide {
            text.chars().count()
        } else {
            text.len()
        };
        // The reference's character table: data longer than the column length
        // is `22001` and is not sent.
        if length > limit as usize {
            return Err(ConvertError::right_truncation(format!(
                "parameter text is {length} characters but the column holds {limit}"
            )));
        }
    }
    Ok(value::Kind::Text(text))
}

fn text_form(input: &InputValue) -> Result<String, ConvertError> {
    Ok(match input {
        InputValue::Text(text) => text.clone(),
        InputValue::Integer(integer) => integer.to_string(),
        InputValue::Unsigned(integer) => integer.to_string(),
        InputValue::Double(double) => {
            if !double.is_finite() {
                return Err(ConvertError::invalid_character(
                    "a non-finite approximate value is not a numeric literal",
                ));
            }
            double.to_string()
        }
        InputValue::Bit(bit) => if *bit { "1" } else { "0" }.to_owned(),
        InputValue::Timestamp(timestamp) => render_timestamp(timestamp),
    })
}

fn render_timestamp(timestamp: &TimestampValue) -> String {
    let base = format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02}",
        timestamp.year,
        timestamp.month,
        timestamp.day,
        timestamp.hour,
        timestamp.minute,
        timestamp.second
    );
    if timestamp.nanosecond == 0 {
        base
    } else {
        format!("{base}.{:09}", timestamp.nanosecond)
    }
}

fn integer_target(input: InputValue, sql_type: SQLSMALLINT) -> Result<i64, ConvertError> {
    match input {
        InputValue::Integer(value) => integer_in_target(value, sql_type),
        InputValue::Unsigned(value) => {
            let value = i64::try_from(value).map_err(|_| {
                ConvertError::out_of_range(
                    "an unsigned 64-bit parameter does not fit the SQL integer",
                )
            })?;
            integer_in_target(value, sql_type)
        }
        InputValue::Bit(bit) => Ok(i64::from(bit)),
        // Approximate to exact numeric truncates fractional digits without a
        // diagnostic; only a whole-digit loss is `22003`.
        InputValue::Double(double) => double_in_target(double, sql_type),
        // Character to exact numeric is `22001` for either fractional
        // truncation or a whole-digit loss, and `22018` for a non-literal.
        InputValue::Text(text) => text_in_target(&text, sql_type),
        InputValue::Timestamp(_) => Err(ConvertError::restricted(
            "a timestamp cannot bind to an integer parameter",
        )),
    }
}

fn integer_in_target(value: i64, sql_type: SQLSMALLINT) -> Result<i64, ConvertError> {
    if integer_in_range(sql_type, value) {
        Ok(value)
    } else {
        Err(ConvertError::out_of_range(format!(
            "parameter value {value} is out of range for SQL type {sql_type}"
        )))
    }
}

fn double_in_target(double: f64, sql_type: SQLSMALLINT) -> Result<i64, ConvertError> {
    let truncated = double.trunc();
    if !double.is_finite() || truncated < i64::MIN as f64 || truncated >= i64::MAX as f64 {
        return Err(ConvertError::out_of_range(format!(
            "parameter value {double} is out of range for SQL type {sql_type}"
        )));
    }
    let value = truncated as i64;
    integer_in_target(value, sql_type).map_err(|_| {
        ConvertError::out_of_range(format!(
            "parameter value {double} is out of range for SQL type {sql_type}"
        ))
    })
}

fn text_in_target(text: &str, sql_type: SQLSMALLINT) -> Result<i64, ConvertError> {
    let trimmed = text.trim();
    if let Ok(value) = trimmed.parse::<i64>() {
        return integer_in_target(value, sql_type).map_err(|_| {
            ConvertError::right_truncation(format!(
                "parameter text {text:?} loses whole digits for SQL type {sql_type}"
            ))
        });
    }
    let value = parse_numeric_literal(text)?;
    let truncated = value.trunc();
    if !value.is_finite() || truncated < i64::MIN as f64 || truncated >= i64::MAX as f64 {
        return Err(ConvertError::right_truncation(format!(
            "parameter text {text:?} loses whole digits for SQL type {sql_type}"
        )));
    }
    if truncated != value {
        return Err(ConvertError::right_truncation(format!(
            "parameter text {text:?} truncates fractional digits for SQL type {sql_type}"
        )));
    }
    integer_in_target(truncated as i64, sql_type).map_err(|_| {
        ConvertError::right_truncation(format!(
            "parameter text {text:?} loses whole digits for SQL type {sql_type}"
        ))
    })
}

/// Parse character data as a SQL numeric literal. `inf`, `infinity`, and `NaN`
/// parse as floating point but are not numeric literals; an overflowing
/// exponent does, and each caller reports it as the target's range state.
fn parse_numeric_literal(text: &str) -> Result<f64, ConvertError> {
    let trimmed = text.trim();
    let value = trimmed.parse::<f64>().map_err(|_| {
        ConvertError::invalid_character(format!("parameter text {text:?} is not a numeric literal"))
    })?;
    let has_exponent = trimmed.bytes().any(|byte| byte == b'e' || byte == b'E');
    if !value.is_finite() && !has_exponent {
        return Err(ConvertError::invalid_character(format!(
            "parameter text {text:?} is not a numeric literal"
        )));
    }
    Ok(value)
}

fn double_target(input: InputValue, sql_type: SQLSMALLINT) -> Result<f64, ConvertError> {
    let value = match input {
        InputValue::Double(value) => value,
        InputValue::Integer(value) => value as f64,
        InputValue::Unsigned(value) => value as f64,
        InputValue::Bit(bit) => {
            if bit {
                1.0
            } else {
                0.0
            }
        }
        InputValue::Text(text) => parse_numeric_literal(&text)?,
        InputValue::Timestamp(_) => {
            return Err(ConvertError::restricted(
                "a timestamp cannot bind to an approximate parameter",
            ));
        }
    };
    if !value.is_finite() {
        return Err(ConvertError::out_of_range(
            "an approximate parameter is outside the SQL type's range",
        ));
    }
    if sql_type == SQL_REAL && value.abs() > f64::from(f32::MAX) {
        return Err(ConvertError::out_of_range(
            "an approximate parameter is out of range for SQL_REAL",
        ));
    }
    Ok(value)
}

fn bit_target(input: InputValue) -> Result<bool, ConvertError> {
    match input {
        InputValue::Bit(bit) => Ok(bit),
        InputValue::Integer(value) => numeric_bit(value as f64),
        InputValue::Unsigned(value) => numeric_bit(value as f64),
        InputValue::Double(value) => numeric_bit(value),
        InputValue::Text(text) => numeric_bit(parse_numeric_literal(&text)?),
        InputValue::Timestamp(_) => Err(ConvertError::restricted(
            "a timestamp cannot bind to a bit parameter",
        )),
    }
}

/// The reference's numeric-to-bit rule: 0 and 1 convert, a value between them
/// is a fractional truncation (`22001`), and anything else is out of range.
fn numeric_bit(value: f64) -> Result<bool, ConvertError> {
    if value == 0.0 {
        Ok(false)
    } else if value == 1.0 {
        Ok(true)
    } else if value > 0.0 && value < 2.0 {
        Err(ConvertError::right_truncation(format!(
            "parameter value {value} truncates fractional digits for SQL_BIT"
        )))
    } else {
        Err(ConvertError::out_of_range(format!(
            "parameter value {value} is out of range for SQL_BIT"
        )))
    }
}

fn decimal_target(
    input: InputValue,
    binding: &ParameterBinding,
) -> Result<DecimalValue, ConvertError> {
    let scale = i32::try_from(binding.decimal_digits)
        .map_err(|_| ConvertError::out_of_range("decimal scale is outside the wire range"))?;
    if !(0..=38).contains(&scale) {
        return Err(ConvertError::out_of_range(format!(
            "decimal scale {scale} is outside 0..=38"
        )));
    }
    let integer = match input {
        InputValue::Integer(value) => value,
        InputValue::Unsigned(value) => i64::try_from(value)
            .map_err(|_| ConvertError::out_of_range("decimal parameter value is out of range"))?,
        InputValue::Bit(bit) => i64::from(bit),
        InputValue::Text(text) => return decimal_text(&text, binding, scale),
        InputValue::Double(_) => {
            return Err(ConvertError::unsupported(
                "approximate-to-decimal parameter conversion is not implemented",
            ));
        }
        InputValue::Timestamp(_) => {
            return Err(ConvertError::restricted(
                "a timestamp cannot bind to a decimal parameter",
            ));
        }
    };
    let factor = 10i64.checked_pow(scale as u32).ok_or_else(|| {
        ConvertError::out_of_range(format!("decimal scale {scale} is out of range"))
    })?;
    let unscaled = integer
        .checked_mul(factor)
        .ok_or_else(|| ConvertError::out_of_range("decimal parameter value is out of range"))?;
    let precision = binding.column_size;
    if precision > 0 && digit_count(unscaled) > precision as usize {
        return Err(ConvertError::out_of_range(format!(
            "decimal parameter value does not fit precision {precision}"
        )));
    }
    Ok(DecimalValue { unscaled, scale })
}

fn digit_count(value: i64) -> usize {
    value.unsigned_abs().to_string().len()
}

/// Convert character data to an exact numeric at the binding's scale and
/// precision. The reference's C to SQL: Character table governs the states:
/// fractional or whole-digit truncation is `22001`, a value outside the
/// representable numeric domain is `22003`, and text that is not a
/// numeric-literal is `22018`.
fn decimal_text(
    text: &str,
    binding: &ParameterBinding,
    scale: i32,
) -> Result<DecimalValue, ConvertError> {
    let (negative, digits, exponent) = parse_numeric_text(text)?;
    // Leading zeroes do not change the value; a literal whose digits are all
    // zero is exactly zero whatever its exponent.
    let significant = match digits.iter().position(|&digit| digit != 0) {
        Some(first) => &digits[first..],
        None => {
            return Ok(DecimalValue { unscaled: 0, scale });
        }
    };

    // `unscaled = significant * 10^(exponent + scale)`. Apply the scale by
    // appending zeros or dropping fractional digits, exactly, before any
    // integer conversion so a large mantissa is not rounded.
    let total_exponent = exponent + i128::from(scale);
    let magnitude: i128 = if total_exponent >= 0 {
        let total_digits = significant.len() as i128 + total_exponent;
        // Anything longer than `i64::MAX`'s digits cannot be represented.
        if total_digits > 19 {
            return Err(ConvertError::out_of_range(format!(
                "parameter text {text:?} is outside the representable numeric domain"
            )));
        }
        let mut value = 0i128;
        for &digit in significant {
            value = value * 10 + i128::from(digit);
        }
        for _ in 0..total_exponent {
            value *= 10;
        }
        value
    } else {
        let drop = (-total_exponent) as u128;
        if drop >= significant.len() as u128 {
            // Every significant digit lies beyond the bound scale.
            return Err(ConvertError::right_truncation(format!(
                "parameter text {text:?} truncates fractional digits at scale {scale}"
            )));
        }
        let drop = drop as usize;
        let kept = significant.len() - drop;
        if significant[kept..].iter().any(|&digit| digit != 0) {
            return Err(ConvertError::right_truncation(format!(
                "parameter text {text:?} truncates fractional digits at scale {scale}"
            )));
        }
        let kept = &significant[..kept];
        if kept.len() > 19 {
            return Err(ConvertError::out_of_range(format!(
                "parameter text {text:?} is outside the representable numeric domain"
            )));
        }
        let mut value = 0i128;
        for &digit in kept {
            value = value * 10 + i128::from(digit);
        }
        value
    };

    // Apply the sign in `i128` so `i64::MIN`'s magnitude is accepted; only the
    // signed value has to fit `i64`.
    let signed = if negative { -magnitude } else { magnitude };
    if signed < i128::from(i64::MIN) || signed > i128::from(i64::MAX) {
        return Err(ConvertError::out_of_range(format!(
            "parameter text {text:?} is outside the representable numeric domain"
        )));
    }
    let unscaled = signed as i64;

    let precision = binding.column_size;
    if precision > 0 && digit_count(unscaled) > precision as usize {
        return Err(ConvertError::right_truncation(format!(
            "parameter text {text:?} loses whole digits for precision {precision}"
        )));
    }
    Ok(DecimalValue { unscaled, scale })
}

/// Parse character data as an ODBC numeric-literal and return its sign, its
/// mantissa digits (integer part followed by fractional part), and the power of
/// ten to apply (`explicit exponent - fractional digit count`). Leading and
/// trailing blanks are ignored.
fn parse_numeric_text(text: &str) -> Result<(bool, Vec<u8>, i128), ConvertError> {
    let trimmed = text.trim();
    let bytes = trimmed.as_bytes();
    let invalid = || {
        ConvertError::invalid_character(format!("parameter text {text:?} is not a numeric literal"))
    };
    if bytes.is_empty() {
        return Err(invalid());
    }

    let mut index = 0;
    let negative = match bytes[0] {
        b'+' => {
            index += 1;
            false
        }
        b'-' => {
            index += 1;
            true
        }
        _ => false,
    };

    let mut digits = Vec::new();
    let mut fraction_len = 0usize;
    let mut seen_period = false;
    let mut seen_digit = false;
    while index < bytes.len() {
        match bytes[index] {
            digit @ b'0'..=b'9' => {
                digits.push(digit - b'0');
                seen_digit = true;
                if seen_period {
                    fraction_len += 1;
                }
                index += 1;
            }
            b'.' if !seen_period => {
                seen_period = true;
                index += 1;
            }
            // The reference grammar's approximate form uses `E`; accept `e`
            // too, matching the other character-to-number paths.
            b'E' | b'e' => break,
            _ => return Err(invalid()),
        }
    }
    // An exact-numeric-literal needs at least one digit; a lone sign or period
    // is not a literal.
    if !seen_digit {
        return Err(invalid());
    }

    let mut exponent = 0i128;
    if index < bytes.len() {
        index += 1; // the `E`
        let mut exponent_negative = false;
        if index < bytes.len() {
            match bytes[index] {
                b'+' => index += 1,
                b'-' => {
                    exponent_negative = true;
                    index += 1;
                }
                _ => {}
            }
        }
        let exponent_start = index;
        let mut magnitude = 0i128;
        while index < bytes.len() {
            let byte = bytes[index];
            if !byte.is_ascii_digit() {
                return Err(invalid());
            }
            // Clamp instead of saturating at `i128::MAX`: the cap is already
            // far beyond any representable value's exponent and keeps the
            // scale arithmetic below from overflowing.
            magnitude = (magnitude * 10 + i128::from(byte - b'0')).min(MAX_NUMERIC_EXPONENT);
            index += 1;
        }
        if index == exponent_start {
            return Err(invalid());
        }
        exponent = if exponent_negative {
            -magnitude
        } else {
            magnitude
        };
    }

    Ok((negative, digits, exponent - fraction_len as i128))
}

/// Convert character data to a timestamp. An ODBC-timestamp-literal, an
/// ODBC-date-literal (time zero), and an ODBC-time-literal (current date) are
/// accepted; fractional seconds beyond the binding's `DecimalDigits` are
/// `22008`, and a malformed literal or invalid calendar field is `22018`.
fn timestamp_text(text: &str, binding: &ParameterBinding) -> Result<TimestampValue, ConvertError> {
    let trimmed = text.trim();
    let invalid = || {
        ConvertError::invalid_character(format!(
            "parameter text {text:?} is not a valid date, time, or timestamp literal"
        ))
    };

    let (year, month, day, hour, minute, second, nanosecond) =
        if let Some((date_part, time_part)) = trimmed.split_once(' ') {
            if time_part.contains(' ') {
                return Err(invalid());
            }
            let (year, month, day) = parse_date(date_part).ok_or_else(invalid)?;
            let (hour, minute, second, fraction) = parse_time(time_part).ok_or_else(invalid)?;
            (
                year,
                month,
                day,
                hour,
                minute,
                second,
                fraction_nanoseconds(fraction, binding)?,
            )
        } else if trimmed.contains('-') {
            let (year, month, day) = parse_date(trimmed).ok_or_else(invalid)?;
            (year, month, day, 0, 0, 0, 0)
        } else if trimmed.contains(':') {
            let (hour, minute, second, fraction) = parse_time(trimmed).ok_or_else(invalid)?;
            let (year, month, day) = current_date();
            (
                year,
                month,
                day,
                hour,
                minute,
                second,
                fraction_nanoseconds(fraction, binding)?,
            )
        } else {
            return Err(invalid());
        };

    let timestamp = TimestampValue {
        year,
        month,
        day,
        hour,
        minute,
        second,
        nanosecond,
    };
    if !valid_timestamp(&timestamp) {
        return Err(invalid());
    }
    Ok(timestamp)
}

/// Parse an ODBC-date-value (`yyyy-mm-dd`) with the grammar's fixed widths.
fn parse_date(text: &str) -> Option<(i32, u32, u32)> {
    let bytes = text.as_bytes();
    if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
        return None;
    }
    let year = i32::try_from(parse_digits(&bytes[0..4])?).ok()?;
    Some((
        year,
        parse_digits(&bytes[5..7])?,
        parse_digits(&bytes[8..10])?,
    ))
}

/// Parse an ODBC-time-value (`hh:mm:ss[.f...]`) and return its optional
/// fractional-seconds digits.
fn parse_time(text: &str) -> Option<(u32, u32, u32, Option<&str>)> {
    let bytes = text.as_bytes();
    if bytes.len() < 8 || bytes[2] != b':' || bytes[5] != b':' {
        return None;
    }
    let hour = parse_digits(&bytes[0..2])?;
    let minute = parse_digits(&bytes[3..5])?;
    let second = parse_digits(&bytes[6..8])?;
    let fraction = if bytes.len() == 8 {
        None
    } else if bytes[8] == b'.' && bytes.len() > 9 {
        let digits = text.get(9..)?;
        if !digits.bytes().all(|byte| byte.is_ascii_digit()) {
            return None;
        }
        Some(digits)
    } else {
        return None;
    };
    Some((hour, minute, second, fraction))
}

/// Parse a fixed-width run of ASCII decimal digits.
fn parse_digits(bytes: &[u8]) -> Option<u32> {
    let mut value = 0u32;
    for &byte in bytes {
        if !byte.is_ascii_digit() {
            return None;
        }
        value = value * 10 + u32::from(byte - b'0');
    }
    Some(value)
}

/// Pad fractional-seconds digits to the wire's nanoseconds, rejecting a
/// fraction longer than the binding's precision (or than nanoseconds can hold).
fn fraction_nanoseconds(
    fraction: Option<&str>,
    binding: &ParameterBinding,
) -> Result<u32, ConvertError> {
    let Some(digits) = fraction else {
        return Ok(0);
    };
    let precision = usize::try_from(binding.decimal_digits.max(0))
        .unwrap_or(0)
        .min(9);
    if digits.len() > precision {
        return Err(fractional_truncation(format!(
            "timestamp text has {} fractional digits but the precision is {precision}",
            digits.len()
        )));
    }
    let mut nanosecond = 0u32;
    for position in 0..9 {
        let digit = digits
            .as_bytes()
            .get(position)
            .map_or(0, |byte| u32::from(byte - b'0'));
        nanosecond = nanosecond * 10 + digit;
    }
    Ok(nanosecond)
}

fn fractional_truncation(message: impl Into<String>) -> ConvertError {
    ConvertError {
        sql_state: "22008",
        message: message.into(),
    }
}

/// The current UTC date, used for an ODBC-time-literal's driver-defined date
/// and for the date of time-only text converted to a timestamp.
pub(super) fn current_date() -> (i32, u32, u32) {
    let days = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| (elapsed.as_secs() / 86_400) as i64)
        .unwrap_or(0);
    civil_date_from_days(days)
}

/// Convert days since 1970-01-01 to a proleptic Gregorian date.
fn civil_date_from_days(days_since_epoch: i64) -> (i32, u32, u32) {
    let shifted = days_since_epoch + 719_468;
    let era = if shifted >= 0 {
        shifted
    } else {
        shifted - 146_096
    } / 146_097;
    let day_of_era = (shifted - era * 146_097) as u64;
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let year = year_of_era as i64 + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_prime = (5 * day_of_year + 2) / 153;
    let day = (day_of_year - (153 * month_prime + 2) / 5 + 1) as u32;
    let month_prime = if month_prime < 10 {
        month_prime + 3
    } else {
        month_prime - 9
    } as u32;
    let year = if month_prime <= 2 { year + 1 } else { year };
    (year as i32, month_prime, day)
}

/// The ODBC `InputOutputType` wire value for a bound parameter kind.
fn input_output_type(kind: SQLSMALLINT) -> i32 {
    match kind {
        SQL_PARAM_INPUT_OUTPUT => 2,
        SQL_PARAM_OUTPUT => 4,
        _ => 0,
    }
}

/// Whether a binding's kind can return an output value.
pub fn is_output_capable(binding: &ParameterBinding) -> bool {
    matches!(
        binding.parameter_kind,
        SQL_PARAM_INPUT_OUTPUT | SQL_PARAM_OUTPUT
    )
}

/// Write the sidecar's returned output values into the bound application
/// buffers, honoring each binding's C type and `BufferLength`.
///
/// A returned number with no output-capable binding is ignored. A NULL or
/// absent value sets `SQL_NULL_DATA` and leaves the data buffer untouched. A
/// known-but-deferred C target is `HYC00`; the remaining conversion states are
/// the SQLGetData SQL-to-C matrix (`07006`, `22003`, `01S07`, `01004`). The
/// return is `Ok(Some(sql_state))` for a warning (`01S07` or `01004`).
///
/// # Safety
///
/// Every binding's data buffer and indicator must be writable for what the
/// bound C type and `BufferLength` write, as `SQLBindParameter` requires them
/// to remain valid until execution completes.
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
        let null = match output.value.as_ref() {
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

        // A known-but-deferred C target cannot be written back.
        if !is_character_c_type(binding.value_type)
            && descriptor_c_type_size(binding.value_type).is_none()
        {
            return Err(ConvertError::unsupported(format!(
                "output parameter C type {} is not implemented",
                binding.value_type
            )));
        }

        let Some(cell) = output.value.as_ref() else {
            // The NULL check above handles `value: None`; reaching here means
            // the sidecar sent a non-NULL cell with no typed value.
            return Err(ConvertError::protocol(format!(
                "output parameter {number} is not NULL but carries no value"
            )));
        };
        let mut column = flex_odbc_proto::Column {
            name: format!("parameter {number}"),
            type_code: i32::from(binding.parameter_type),
            decimal_digits: i32::try_from(binding.decimal_digits).unwrap_or(0),
            ..Default::default()
        };
        // The returned decimal carries its own scale; the IPD's DecimalDigits
        // is the application's input scale and need not match.
        if let Some(value) = cell.value.as_ref()
            && let Some(value::Kind::DecimalValue(decimal)) = value.kind.as_ref()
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
                    // for the C type's size; the gate above excluded variable
                    // targets other than the two character forms.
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
                        encode_ansi(&text),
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
                        bytes,
                        2,
                    )
                }
            }
            // The deferred-target gate above rejects the binary target.
            super::TargetData::Binary(_) => {
                return Err(ConvertError::unsupported(format!(
                    "output parameter C type {} is not implemented",
                    binding.value_type
                )));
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
    encoded: Vec<u8>,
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
        super::text::ansi_part_boundary(&encoded, 0, capacity_bytes, is_ansi_lead_byte)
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
    use super::*;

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
    }

    #[test]
    fn unsigned_bindings_use_the_full_range() {
        let mut value: u64 = u64::MAX;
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
        let mut value: u8 = 0;
        let mut indicator: SQLLEN = 0;
        let mut numeric = binding(super::super::types::SQL_C_NUMERIC, SQL_DECIMAL);
        numeric.value = (&mut value as *mut u8) as usize;
        numeric.indicator = (&mut indicator as *mut SQLLEN) as usize;
        // SAFETY: the buffers above outlive the call.
        let error = unsafe { parameter_values(&[(1, numeric)]) }.expect_err("deferred target");
        assert_eq!(error.sql_state, "HYC00");

        let mut data_at_exec: SQLLEN = SQL_DATA_AT_EXEC;
        let mut apd = binding(SQL_C_CHAR, SQL_VARCHAR);
        apd.indicator = (&mut data_at_exec as *mut SQLLEN) as usize;
        // SAFETY: the indicator above outlives the call.
        let error = unsafe { parameter_values(&[(1, apd)]) }.expect_err("data at execution");
        assert_eq!(error.sql_state, "HYC00");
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
            value::Kind::DecimalValue(decimal) => Ok(*decimal),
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
            19,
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
            }
        );
        assert_eq!(
            decimal_text_result("-1234.56", 6, 2).expect("negative decimal"),
            DecimalValue {
                unscaled: -123_456,
                scale: 2,
            }
        );
        assert_eq!(
            decimal_text_result("3", 3, 2).expect("scale padding"),
            DecimalValue {
                unscaled: 300,
                scale: 2,
            }
        );
        assert_eq!(
            decimal_text_result("1.5E2", 4, 1).expect("approximate literal"),
            DecimalValue {
                unscaled: 1_500,
                scale: 1,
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
                },
            ),
            (
                "+3",
                2,
                0,
                DecimalValue {
                    unscaled: 3,
                    scale: 0,
                },
            ),
            (
                "-3",
                2,
                0,
                DecimalValue {
                    unscaled: -3,
                    scale: 0,
                },
            ),
            (
                ".5",
                1,
                1,
                DecimalValue {
                    unscaled: 5,
                    scale: 1,
                },
            ),
            (
                "5.",
                2,
                0,
                DecimalValue {
                    unscaled: 5,
                    scale: 0,
                },
            ),
            (
                "+3.5",
                2,
                1,
                DecimalValue {
                    unscaled: 35,
                    scale: 1,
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
}
