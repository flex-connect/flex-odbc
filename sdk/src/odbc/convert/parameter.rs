//! Materializing `SQLBindParameter` input values for execute requests.
//!
//! The application binds a C type and an SQL type; the wire carries the
//! SQL-typed value (ADR 0004). This module reads each bound application buffer,
//! converts it to the binding's SQL type family, and returns one proto
//! `Parameter` per bound number. A NULL binding becomes a NULL `Cell`; an
//! unbound number is omitted from the request.

use flex_odbc_proto::{Cell, DecimalValue, Parameter, TimestampValue, Value, value};

use super::ConvertError;
use super::types::{
    SQL_BIGINT, SQL_BIT, SQL_C_BIT, SQL_C_CHAR, SQL_C_DOUBLE, SQL_C_FLOAT, SQL_C_SBIGINT,
    SQL_C_SLONG, SQL_C_SSHORT, SQL_C_STINYINT, SQL_C_TYPE_TIMESTAMP, SQL_C_UBIGINT, SQL_C_ULONG,
    SQL_C_USHORT, SQL_C_UTINYINT, SQL_C_WCHAR, SQL_CHAR, SQL_DATE, SQL_DECIMAL, SQL_DOUBLE,
    SQL_FLOAT, SQL_GUID, SQL_INTEGER, SQL_LONGVARCHAR, SQL_NUMERIC, SQL_REAL, SQL_SMALLINT,
    SQL_TIME, SQL_TIMESTAMP, SQL_TINYINT, SQL_TYPE_DATE, SQL_TYPE_TIME, SQL_TYPE_TIMESTAMP,
    SQL_VARCHAR, SQL_WCHAR, SQL_WLONGVARCHAR, SQL_WVARCHAR,
};
use super::value::{integer_in_range, valid_timestamp};
use crate::ipc::grpc::MAX_MESSAGE_SIZE;
use crate::odbc::descriptor::ParameterBinding;
use crate::odbc::{
    SQL_DATA_AT_EXEC, SQL_DEFAULT_PARAM, SQL_LEN_DATA_AT_EXEC_OFFSET, SQL_NTS, SQL_NULL_DATA,
    SQLLEN, SQLSMALLINT,
};
use crate::platform::decode_ansi;

/// Upper bound for one parameter's character data, matching the other
/// application-string reads.
const MAX_PARAMETER_BYTES: usize = 1 << 20;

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
    use prost::Message as _;

    let mut parameters = Vec::with_capacity(bindings.len());
    let mut total = 0usize;
    for (number, binding) in bindings {
        // SAFETY: forwarded from the caller; the APD binding contract
        // guarantees the buffers outlive the execution.
        let input = unsafe { read_input(binding)? };
        let value = convert(input, binding)?;
        let number = u32::try_from(*number)
            .map_err(|_| ConvertError::out_of_range("parameter number exceeds the wire range"))?;
        let parameter = Parameter {
            number,
            sql_type: i32::from(binding.parameter_type),
            value: Some(value),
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

/// Read one binding's indicator and C value. `Ok(None)` is a NULL parameter.
unsafe fn read_input(binding: &ParameterBinding) -> Result<Option<InputValue>, ConvertError> {
    // SAFETY: the caller guarantees the indicator is readable; SQLBindParameter
    // rejected a null indicator pointer.
    let indicator = unsafe { *(binding.indicator as *const SQLLEN) };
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
            InputValue::Text(_) => {
                return Err(ConvertError::unsupported(
                    "character-to-timestamp parameter conversion is not implemented",
                ));
            }
            _ => {
                return Err(ConvertError::restricted(
                    "only a timestamp C value can bind to a timestamp parameter",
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
        InputValue::Text(_) => {
            return Err(ConvertError::unsupported(
                "character-to-decimal parameter conversion is not implemented",
            ));
        }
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

        // Defined-but-deferred conversions are HYC00, not 07006.
        assert_eq!(
            integer_error(b"2024-01-01 10:00:00\0", SQL_TIMESTAMP),
            "HYC00"
        );
        let mut decimal = b"1.5\0".to_vec();
        let mut decimal_indicator: SQLLEN = 3;
        let mut apd = binding(SQL_C_CHAR, SQL_DECIMAL);
        apd.value = decimal.as_mut_ptr() as usize;
        apd.buffer_length = decimal.len() as SQLLEN;
        apd.indicator = (&mut decimal_indicator as *mut SQLLEN) as usize;
        // SAFETY: the buffers above outlive the call.
        let error = unsafe { parameter_values(&[(1, apd)]) }.expect_err("deferred decimal");
        assert_eq!(error.sql_state, "HYC00");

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
}
