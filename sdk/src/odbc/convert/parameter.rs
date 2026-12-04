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
use crate::odbc::descriptor::ParameterBinding;
use crate::odbc::{
    SQL_DATA_AT_EXEC, SQL_LEN_DATA_AT_EXEC_OFFSET, SQL_NTS, SQL_NULL_DATA, SQLLEN, SQLSMALLINT,
};
use crate::platform::decode_ansi;

/// Upper bound for one parameter's character data, matching the other
/// application-string reads.
const MAX_PARAMETER_BYTES: usize = 1 << 20;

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
    bindings
        .iter()
        .map(|(number, binding)| {
            // SAFETY: forwarded from the caller; the APD binding contract
            // guarantees the buffers outlive the execution.
            let input = unsafe { read_input(binding)? };
            let value = convert(input, binding)?;
            let number = u32::try_from(*number).map_err(|_| {
                ConvertError::out_of_range("parameter number exceeds the wire range")
            })?;
            Ok(Parameter {
                number,
                sql_type: i32::from(binding.parameter_type),
                value: Some(value),
            })
        })
        .collect()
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
            let value = unsafe { read_unaligned::<u64>(pointer) };
            InputValue::Integer(i64::try_from(value).map_err(|_| {
                ConvertError::out_of_range(
                    "an unsigned 64-bit parameter does not fit the wire integer",
                )
            })?)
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
        | SQL_GUID => value::Kind::Text(text_form(&input)?),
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

fn text_form(input: &InputValue) -> Result<String, ConvertError> {
    Ok(match input {
        InputValue::Text(text) => text.clone(),
        InputValue::Integer(integer) => integer.to_string(),
        InputValue::Double(double) => {
            if !double.is_finite() {
                return Err(ConvertError::restricted(
                    "a non-finite approximate value has no text form",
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
    let value = match input {
        InputValue::Integer(value) => value,
        InputValue::Bit(bit) => i64::from(bit),
        InputValue::Text(text) => text.trim().parse::<i64>().map_err(|_| {
            ConvertError::invalid_character(format!("parameter text {text:?} is not an integer"))
        })?,
        InputValue::Double(_) => {
            return Err(ConvertError::restricted(
                "an approximate value cannot bind to an integer parameter",
            ));
        }
        InputValue::Timestamp(_) => {
            return Err(ConvertError::restricted(
                "a timestamp cannot bind to an integer parameter",
            ));
        }
    };
    if !integer_in_range(sql_type, value) {
        return Err(ConvertError::out_of_range(format!(
            "parameter value {value} is out of range for SQL type {sql_type}"
        )));
    }
    Ok(value)
}

fn double_target(input: InputValue, sql_type: SQLSMALLINT) -> Result<f64, ConvertError> {
    let value = match input {
        InputValue::Double(value) => value,
        InputValue::Integer(value) => value as f64,
        InputValue::Bit(bit) => {
            if bit {
                1.0
            } else {
                0.0
            }
        }
        InputValue::Text(text) => text.trim().parse::<f64>().map_err(|_| {
            ConvertError::invalid_character(format!("parameter text {text:?} is not a number"))
        })?,
        InputValue::Timestamp(_) => {
            return Err(ConvertError::restricted(
                "a timestamp cannot bind to an approximate parameter",
            ));
        }
    };
    if !value.is_finite() {
        return Err(ConvertError::invalid_character(
            "an approximate parameter is not finite",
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
        InputValue::Integer(value) => Ok(value != 0),
        InputValue::Text(text) => match text.trim().to_ascii_lowercase().as_str() {
            "0" | "false" => Ok(false),
            "1" | "true" => Ok(true),
            _ => Err(ConvertError::invalid_character(format!(
                "parameter text {text:?} is not a bit"
            ))),
        },
        InputValue::Double(_) => Err(ConvertError::restricted(
            "an approximate value cannot bind to a bit parameter",
        )),
        InputValue::Timestamp(_) => Err(ConvertError::restricted(
            "a timestamp cannot bind to a bit parameter",
        )),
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
        InputValue::Text(_) => {
            return Err(ConvertError::restricted(
                "character-to-decimal parameter conversion is not implemented",
            ));
        }
        InputValue::Double(_) | InputValue::Bit(_) | InputValue::Timestamp(_) => {
            return Err(ConvertError::restricted(
                "only an integer C value can bind to a decimal parameter",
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

        let mut truth = b"true\0".to_vec();
        let mut bit_indicator: SQLLEN = 4;
        let mut bit = binding(SQL_C_CHAR, SQL_BIT);
        bit.value = truth.as_mut_ptr() as usize;
        bit.buffer_length = truth.len() as SQLLEN;
        bit.indicator = (&mut bit_indicator as *mut SQLLEN) as usize;
        // SAFETY: the buffers above outlive the call.
        let parameters = unsafe { parameter_values(&[(1, bit)]) }.expect("materialize");
        assert_eq!(kind_of(&parameters[0]), &value::Kind::Bit(true));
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
}
