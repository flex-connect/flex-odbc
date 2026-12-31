use flex_odbc_proto::{
    Cell, DateValue, DecimalValue, OutputParameter, TimeValue, TimestampValue, Value, value,
};

use super::super::types::{
    SQL_C_INTERVAL_DAY, SQL_C_INTERVAL_DAY_TO_HOUR, SQL_C_INTERVAL_DAY_TO_MINUTE,
    SQL_C_INTERVAL_DAY_TO_SECOND, SQL_C_INTERVAL_HOUR, SQL_C_INTERVAL_HOUR_TO_MINUTE,
    SQL_C_INTERVAL_HOUR_TO_SECOND, SQL_C_INTERVAL_MINUTE, SQL_C_INTERVAL_MINUTE_TO_SECOND,
    SQL_C_INTERVAL_MONTH, SQL_C_INTERVAL_SECOND, SQL_C_INTERVAL_YEAR, SQL_C_INTERVAL_YEAR_TO_MONTH,
    SQL_INTERVAL_DAY, SQL_INTERVAL_DAY_TO_HOUR, SQL_INTERVAL_DAY_TO_MINUTE,
    SQL_INTERVAL_DAY_TO_SECOND, SQL_INTERVAL_HOUR_TO_MINUTE, SQL_INTERVAL_HOUR_TO_SECOND,
    SQL_INTERVAL_MINUTE_TO_SECOND, SQL_INTERVAL_MONTH, SQL_INTERVAL_SECOND, SQL_INTERVAL_YEAR,
    SQL_INTERVAL_YEAR_TO_MONTH,
};
use super::super::types::{SQL_INTERVAL_HOUR, SQL_INTERVAL_MINUTE};
use super::*;

/// The `SQLGUID` bytes from the spec's worked example: `Data1`/`Data2`/
/// `Data3` little-endian and `Data4` unchanged.
const GUID_STRUCT: [u8; 16] = [
    0xff, 0x19, 0x96, 0x6f, 0x86, 0x8b, 0x11, 0xd0, 0xb4, 0x2d, 0x00, 0xc0, 0x4f, 0xc9, 0x64, 0xff,
];
/// The canonical wire bytes of [`GUID_STRUCT`].
const GUID_CANONICAL: [u8; 16] = [
    0x6f, 0x96, 0x19, 0xff, 0x8b, 0x86, 0xd0, 0x11, 0xb4, 0x2d, 0x00, 0xc0, 0x4f, 0xc9, 0x64, 0xff,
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

fn unaligned_ptr<T: Copy>(storage: &mut [u8], init: T) -> *mut T {
    assert!(storage.len() >= std::mem::size_of::<T>() + 1);
    let ptr = storage.as_mut_ptr().wrapping_add(1).cast::<T>();
    unsafe { ptr.write_unaligned(init) };
    ptr
}

#[test]
fn integer_and_timestamp_reads_tolerate_unaligned_app_pointers() {
    let mut indicator: SQLLEN = 0;
    let mut long_buf = [0u8; std::mem::size_of::<i32>() + 1];
    let long = unaligned_ptr::<i32>(&mut long_buf, 42);
    let mut apd = binding(SQL_C_SLONG, SQL_INTEGER);
    apd.value = long as usize;
    apd.indicator = (&mut indicator as *mut SQLLEN) as usize;
    // SAFETY: the offset-1 i32 and the indicator outlive the call.
    let kind = materialize_one(apd).expect("unaligned SLONG");
    assert_eq!(kind, value::Kind::Integer(42));

    let timestamp = super::TimestampStruct {
        year: 2026,
        month: 12,
        day: 31,
        hour: 1,
        minute: 2,
        second: 3,
        fraction: 0,
    };
    let mut ts_buf = [0u8; std::mem::size_of::<TimestampStruct>() + 1];
    let ts = unaligned_ptr(&mut ts_buf, timestamp);
    let mut ts_apd = binding(SQL_C_TYPE_TIMESTAMP, SQL_TYPE_TIMESTAMP);
    ts_apd.value = ts as usize;
    ts_apd.indicator = (&mut indicator as *mut SQLLEN) as usize;
    // SAFETY: the offset-1 timestamp struct and the indicator outlive the call.
    let kind = materialize_one(ts_apd).expect("unaligned timestamp");
    assert_eq!(
        kind,
        value::Kind::Timestamp(TimestampValue {
            year: 2026,
            month: 12,
            day: 31,
            hour: 1,
            minute: 2,
            second: 3,
            nanosecond: 0,
        })
    );
}

#[test]
fn character_and_binary_bytes_tolerate_unaligned_app_pointers() {
    let text = b"abc\0";
    let mut char_buf = vec![0u8; text.len() + 1];
    char_buf[1..].copy_from_slice(text);
    let char_ptr = char_buf.as_ptr().wrapping_add(1);
    // SAFETY: `char_ptr` is an offset-1 NUL-terminated buffer.
    let bytes = unsafe { character_bytes(char_ptr, SQLLEN::from(SQL_NTS), 0, 1) }.expect("char");
    assert_eq!(bytes, b"abc");

    let binary = b"xy\0";
    let mut bin_buf = vec![0u8; binary.len() + 1];
    bin_buf[1..].copy_from_slice(binary);
    let bin_ptr = bin_buf.as_ptr().wrapping_add(1);
    // SAFETY: `bin_ptr` is an offset-1 NUL-terminated binary buffer.
    let bytes = unsafe { binary_bytes(bin_ptr, SQLLEN::from(SQL_NTS), 0) }.expect("binary");
    assert_eq!(bytes, b"xy");

    // SAFETY: a zero-length copy must not form an aligned slice from the
    // offset-1 pointer.
    let empty = unsafe { character_bytes(char_ptr, 0, 0, 1) }.expect("empty");
    assert!(empty.is_empty());
}

mod binary;
mod character;
mod data_at_execution;
mod diagnostics;
mod guid;
mod interval;
mod numeric;
mod odbc2;
mod output;
mod pairs;
mod temporal;
