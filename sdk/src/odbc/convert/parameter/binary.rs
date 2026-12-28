use super::*;

/// Whether an SQL type is a binary family target.
pub fn is_binary_sql_type(sql_type: SQLSMALLINT) -> bool {
    matches!(
        sql_type,
        super::super::types::SQL_BINARY
            | super::super::types::SQL_VARBINARY
            | super::super::types::SQL_LONGVARBINARY
    )
}
/// Reorder a 16-byte `SQLGUID` into the canonical wire byte order. The same
/// field reorder is its own inverse, so it reuses [`guid::sqlguid_bytes`].
pub(super) fn canonical_sqlguid(raw: [u8; 16]) -> Result<[u8; 16], ConvertError> {
    guid::sqlguid_bytes(&raw)
        .ok_or_else(|| ConvertError::invalid_length("a SQLGUID value must be exactly 16 bytes"))
}
/// Read a binary parameter's bytes. The indicator is the byte count; `SQL_NTS`
/// reads through a NUL terminator (the reference permits it for `SQL_C_BINARY`),
/// and a null indicator pointer is read as the ordinary length zero, so binary
/// data is never implicitly NUL-terminated.
///
/// # Safety
///
/// The caller guarantees the buffer is readable for the length the indicator
/// describes, or NUL-terminated when the indicator is `SQL_NTS`.
pub(super) unsafe fn binary_bytes(
    pointer: *const u8,
    indicator: SQLLEN,
    buffer_length: SQLLEN,
) -> Result<Vec<u8>, ConvertError> {
    if indicator == SQLLEN::from(SQL_NTS) {
        let bounded = buffer_length > 0;
        let cap = if bounded {
            (buffer_length as usize).min(MAX_PARAMETER_BYTES)
        } else {
            MAX_PARAMETER_BYTES
        };
        let mut length = 0usize;
        while length < cap {
            // SAFETY: forwarded from the caller; a NUL-terminated buffer is
            // readable through its terminator, and the bound above keeps the
            // scan within the caller's `buffer_length`.
            if unsafe { *pointer.add(length) } == 0 {
                // SAFETY: `length` readable bytes precede the terminator.
                return Ok(unsafe { std::slice::from_raw_parts(pointer, length) }.to_vec());
            }
            length += 1;
        }
        if bounded && (buffer_length as usize) <= MAX_PARAMETER_BYTES {
            return Err(ConvertError::invalid_length(format!(
                "no NUL terminator within the bound buffer length {buffer_length}"
            )));
        }
        return Err(ConvertError::invalid_length(
            "binary parameter data is longer than 1 MiB",
        ));
    }

    if indicator < 0 {
        return Err(ConvertError::invalid_length(format!(
            "invalid binary parameter length indicator {indicator}"
        )));
    }
    let length = indicator as usize;
    if length > MAX_PARAMETER_BYTES {
        return Err(ConvertError::invalid_length(
            "binary parameter data is longer than 1 MiB",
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
/// Convert a `SQL_C_GUID` value to the binding's SQL type family. The C to
/// SQL: GUID table defines the six character targets and `SQL_GUID`.
pub(super) fn guid_cell(
    canonical: [u8; 16],
    binding: &ParameterBinding,
) -> Result<Cell, ConvertError> {
    let kind = match target_family(binding.parameter_type) {
        TargetFamily::Character => guid_text_target(&canonical, binding)?,
        TargetFamily::Guid => ValueKind::Binary(canonical.to_vec()),
        _ => {
            return Err(ConvertError::restricted(format!(
                "GUID data cannot bind to SQL type {}",
                binding.parameter_type
            )));
        }
    };
    Ok(Cell {
        null: false,
        value: Some(Value { kind: Some(kind) }),
    })
}

/// The C to SQL: GUID character rows test the target column length: the
/// 36-character canonical text fits a column of 36 or more and is `22001`
/// below that. There is no NUL terminator in the SQL value, so the hard
/// threshold is 36 rather than the `limit > 0` sentinel the text targets use.
pub(super) fn guid_text_target(
    canonical: &[u8; 16],
    binding: &ParameterBinding,
) -> Result<ValueKind, ConvertError> {
    let text = guid::render_text(canonical)
        .ok_or_else(|| ConvertError::invalid_length("a SQLGUID value must be exactly 16 bytes"))?;
    let limit = binding.column_size;
    if limit < 36 {
        return Err(ConvertError::right_truncation(format!(
            "GUID text is 36 characters but the column holds {limit}"
        )));
    }
    Ok(ValueKind::Text(text))
}

/// Convert a binary C value to the binding's SQL type family. The C to SQL:
/// Binary table tests only the byte length against the target's SQL data length.
pub(super) fn binary_cell(bytes: &[u8], binding: &ParameterBinding) -> Result<Cell, ConvertError> {
    let kind = match target_family(binding.parameter_type) {
        TargetFamily::Character => binary_text_target(bytes, binding)?,
        TargetFamily::Binary => binary_bytes_target(bytes, binding)?,
        TargetFamily::ExactNumeric => match binding.parameter_type {
            SQL_NUMERIC | SQL_DECIMAL => ValueKind::DecimalValue(binary_decimal(bytes)?.to_wire()),
            _ => ValueKind::Integer(binary_integer(bytes, binding.parameter_type)?),
        },
        TargetFamily::Approximate => {
            ValueKind::DoubleValue(binary_double(bytes, binding.parameter_type)?)
        }
        TargetFamily::Bit => ValueKind::Bit(binary_bit(bytes)?),
        TargetFamily::Date => ValueKind::Date(binary_date(bytes)?),
        TargetFamily::Time => ValueKind::Time(binary_time(bytes)?),
        TargetFamily::Timestamp => ValueKind::Timestamp(binary_timestamp(bytes)?),
        _ => {
            return Err(ConvertError::restricted(format!(
                "binary data cannot bind to SQL type {}",
                binding.parameter_type
            )));
        }
    };
    Ok(Cell {
        null: false,
        value: Some(Value { kind: Some(kind) }),
    })
}
/// The SQL data length a binary C value must have for a fixed target. The
/// reference leaves this driver-defined for the exact numeric targets; the host
/// uses the 19-byte `SQL_NUMERIC_STRUCT` layout, matching
/// `CType::Numeric.size()`.
pub(super) fn binary_sql_length(sql_type: SQLSMALLINT) -> Option<usize> {
    match sql_type {
        SQL_TINYINT | SQL_BIT => Some(1),
        SQL_SMALLINT => Some(2),
        SQL_INTEGER | SQL_REAL => Some(4),
        SQL_BIGINT | SQL_FLOAT | SQL_DOUBLE => Some(8),
        SQL_TYPE_DATE | SQL_DATE | SQL_TYPE_TIME | SQL_TIME => Some(6),
        SQL_TYPE_TIMESTAMP | SQL_TIMESTAMP => Some(16),
        SQL_NUMERIC | SQL_DECIMAL => Some(19),
        _ => None,
    }
}

pub(super) fn require_binary_length(
    bytes: &[u8],
    sql_type: SQLSMALLINT,
) -> Result<(), ConvertError> {
    let expected = binary_sql_length(sql_type).ok_or_else(|| {
        ConvertError::restricted(format!("binary data cannot bind to SQL type {sql_type}"))
    })?;
    if bytes.len() != expected {
        return Err(ConvertError::out_of_range(format!(
            "binary parameter is {} bytes but SQL type {sql_type} expects {expected}",
            bytes.len()
        )));
    }
    Ok(())
}

pub(super) fn binary_integer(bytes: &[u8], sql_type: SQLSMALLINT) -> Result<i64, ConvertError> {
    require_binary_length(bytes, sql_type)?;
    Ok(match sql_type {
        SQL_TINYINT => i64::from(bytes[0] as i8),
        SQL_SMALLINT => i64::from(i16::from_le_bytes([bytes[0], bytes[1]])),
        SQL_INTEGER => i64::from(i32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])),
        SQL_BIGINT => i64::from_le_bytes([
            bytes[0], bytes[1], bytes[2], bytes[3], bytes[4], bytes[5], bytes[6], bytes[7],
        ]),
        _ => {
            return Err(ConvertError::restricted(format!(
                "binary data cannot bind to SQL type {sql_type}"
            )));
        }
    })
}

pub(super) fn binary_double(bytes: &[u8], sql_type: SQLSMALLINT) -> Result<f64, ConvertError> {
    require_binary_length(bytes, sql_type)?;
    Ok(match sql_type {
        SQL_REAL => f64::from(f32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])),
        SQL_FLOAT | SQL_DOUBLE => f64::from_le_bytes([
            bytes[0], bytes[1], bytes[2], bytes[3], bytes[4], bytes[5], bytes[6], bytes[7],
        ]),
        _ => {
            return Err(ConvertError::restricted(format!(
                "binary data cannot bind to SQL type {sql_type}"
            )));
        }
    })
}

pub(super) fn binary_bit(bytes: &[u8]) -> Result<bool, ConvertError> {
    require_binary_length(bytes, SQL_BIT)?;
    Ok(bytes[0] != 0)
}

/// Decode a 19-byte `SQL_NUMERIC_STRUCT`: precision, signed scale, sign
/// (`1` positive, `0` negative), and a 16-byte little-endian magnitude.
pub(super) fn binary_decimal(bytes: &[u8]) -> Result<DecimalOutput, ConvertError> {
    require_binary_length(bytes, SQL_NUMERIC)?;
    let scale = i32::from(bytes[1] as i8);
    if !(0..=38).contains(&scale) {
        return Err(ConvertError::out_of_range(
            "a binary numeric parameter has an out-of-range scale",
        ));
    }
    let mut magnitude: u128 = 0;
    for (index, &byte) in bytes[3..19].iter().enumerate() {
        magnitude |= u128::from(byte) << (8 * index);
    }
    let magnitude = i128::try_from(magnitude)
        .map_err(|_| ConvertError::out_of_range("a binary numeric parameter is out of range"))?;
    let signed = if bytes[2] == 0 { -magnitude } else { magnitude };
    Ok(DecimalOutput {
        unscaled: signed,
        scale,
    })
}
pub(super) fn binary_date(bytes: &[u8]) -> Result<DateValue, ConvertError> {
    require_binary_length(bytes, SQL_TYPE_DATE)?;
    // SAFETY: the length check covers the 6-byte `DATE_STRUCT` read.
    let raw = unsafe { std::ptr::read_unaligned(bytes.as_ptr().cast::<DateStruct>()) };
    Ok(date_value(raw))
}

pub(super) fn binary_time(bytes: &[u8]) -> Result<TimeValue, ConvertError> {
    require_binary_length(bytes, SQL_TYPE_TIME)?;
    // SAFETY: the length check covers the 6-byte `TIME_STRUCT` read.
    let raw = unsafe { std::ptr::read_unaligned(bytes.as_ptr().cast::<TimeStruct>()) };
    Ok(time_value(raw))
}

pub(super) fn binary_timestamp(bytes: &[u8]) -> Result<TimestampValue, ConvertError> {
    require_binary_length(bytes, SQL_TYPE_TIMESTAMP)?;
    // SAFETY: the length check covers the 16-byte `TIMESTAMP_STRUCT` read.
    let raw = unsafe { std::ptr::read_unaligned(bytes.as_ptr().cast::<TimestampStruct>()) };
    Ok(timestamp_value(raw))
}

/// Binary data to a character target: the C to SQL: Binary table compares the
/// byte length with the column length (`22001`), and each byte is one character
/// in the active code page.
pub(super) fn binary_text_target(
    bytes: &[u8],
    binding: &ParameterBinding,
) -> Result<ValueKind, ConvertError> {
    let text = decode_ansi(bytes);
    let limit = binding.column_size;
    if limit > 0 {
        let wide = matches!(
            binding.parameter_type,
            SQL_WCHAR | SQL_WVARCHAR | SQL_WLONGVARCHAR
        );
        let length = if wide {
            text.chars().count()
        } else {
            bytes.len()
        };
        if length > limit as usize {
            return Err(ConvertError::right_truncation(format!(
                "binary parameter length {length} exceeds the column length {limit}"
            )));
        }
    }
    Ok(ValueKind::Text(text))
}

pub(super) fn binary_bytes_target(
    bytes: &[u8],
    binding: &ParameterBinding,
) -> Result<ValueKind, ConvertError> {
    let limit = binding.column_size;
    if limit > 0 && bytes.len() > limit as usize {
        return Err(ConvertError::right_truncation(format!(
            "binary parameter is {} bytes but the column holds {limit}",
            bytes.len()
        )));
    }
    Ok(ValueKind::Binary(bytes.to_vec()))
}

/// Convert character data to a binary target: each pair of hexadecimal digits
/// is one byte. `D` is the C-unit count (UTF-16 code units for `SQL_C_WCHAR`;
/// the ASCII-byte count on the supported active code page for `SQL_C_CHAR`) and
/// `N = floor(D / 2)` is the produced byte count. The C to SQL: Character table
/// tests `N` against `ColumnSize` before validity, so an over-length value is
/// `22001` even when it also contains a non-hex unit. The trailing unit of an
/// odd-length value is dropped and is not validated.
pub(super) fn character_binary_target(
    input: &InputValue,
    binding: &ParameterBinding,
) -> Result<ValueKind, ConvertError> {
    let InputValue::Text(text) = input else {
        return Err(ConvertError::restricted(
            "only character C data can bind to a binary parameter",
        ));
    };
    let units: Vec<u16> = text.encode_utf16().collect();
    let produced = units.len() / 2;
    let limit = usize::try_from(binding.column_size).unwrap_or(0);
    if produced > limit {
        return Err(ConvertError::right_truncation(format!(
            "character parameter converts to {produced} bytes but the column holds {}",
            binding.column_size
        )));
    }
    let mut bytes = Vec::with_capacity(produced);
    for pair in units.as_chunks::<2>().0 {
        let high = hex_digit(pair[0]).ok_or_else(non_hexadecimal_pair)?;
        let low = hex_digit(pair[1]).ok_or_else(non_hexadecimal_pair)?;
        bytes.push((high << 4) | low);
    }
    Ok(ValueKind::Binary(bytes))
}

/// The value of one ASCII hexadecimal code unit, or `None` for any other unit.
pub(super) fn hex_digit(unit: u16) -> Option<u8> {
    match unit {
        0x30..=0x39 => Some((unit - 0x30) as u8),
        0x61..=0x66 => Some((unit - 0x61 + 10) as u8),
        0x41..=0x46 => Some((unit - 0x41 + 10) as u8),
        _ => None,
    }
}

pub(super) fn non_hexadecimal_pair() -> ConvertError {
    ConvertError::invalid_character("character parameter pair is not hexadecimal")
}

#[cfg(test)]
mod tests {
    use flex_odbc_proto::value;

    use super::*;
    use crate::odbc::convert::parameter::parameter_values;
    use crate::odbc::descriptor::{NUMERIC_SOURCE_PRECISION_DEFAULT, ParameterBinding};

    fn binding(value_type: SQLSMALLINT, parameter_type: SQLSMALLINT) -> ParameterBinding {
        ParameterBinding {
            value_type,
            parameter_type,
            parameter_kind: SQL_PARAM_INPUT,
            value: 0,
            buffer_length: 0,
            indicator: 0,
            column_size: 0,
            decimal_digits: 0,
            source_precision: NUMERIC_SOURCE_PRECISION_DEFAULT,
            source_scale: 0,
        }
    }

    fn kind_of(parameter: &flex_odbc_proto::Parameter) -> &value::Kind {
        parameter
            .value
            .as_ref()
            .and_then(|cell| cell.value.as_ref())
            .and_then(|value| value.kind.as_ref())
            .expect("a typed parameter")
    }

    #[test]
    fn nts_binary_data_respects_the_bound() {
        let mut bytes = b"ab\0".to_vec();
        let mut indicator: SQLLEN = SQLLEN::from(SQL_NTS);
        let mut apd = binding(SQL_C_BINARY, SQL_VARBINARY);
        apd.value = bytes.as_mut_ptr() as usize;
        apd.buffer_length = bytes.len() as SQLLEN;
        apd.indicator = (&mut indicator as *mut SQLLEN) as usize;
        // SAFETY: the value buffer is NUL-terminated within its bound length.
        let parameters = unsafe { parameter_values(&[(1, apd)]) }.expect("bounded binary NTS");
        assert_eq!(
            kind_of(&parameters[0]),
            &value::Kind::Binary(b"ab".to_vec())
        );

        // The NUL sits one byte past the bound; it must not be read.
        let mut bytes = b"abcd\0".to_vec();
        let mut indicator: SQLLEN = SQLLEN::from(SQL_NTS);
        let mut apd = binding(SQL_C_BINARY, SQL_VARBINARY);
        apd.value = bytes.as_mut_ptr() as usize;
        apd.buffer_length = 4;
        apd.indicator = (&mut indicator as *mut SQLLEN) as usize;
        // SAFETY: the buffer holds at least `buffer_length` bytes.
        let error = unsafe { parameter_values(&[(1, apd)]) }.expect_err("unbounded binary NTS");
        assert_eq!(error.sql_state, "HY090");
        assert!(
            error.message.contains("no NUL terminator"),
            "{}",
            error.message
        );
    }

    #[test]
    fn nts_binary_with_zero_buffer_length_scans_to_the_terminator() {
        let mut bytes = b"ab\0".to_vec();
        let mut indicator: SQLLEN = SQLLEN::from(SQL_NTS);
        let mut apd = binding(SQL_C_BINARY, SQL_VARBINARY);
        apd.value = bytes.as_mut_ptr() as usize;
        apd.buffer_length = 0;
        apd.indicator = (&mut indicator as *mut SQLLEN) as usize;
        // SAFETY: the value buffer is NUL-terminated.
        let parameters = unsafe { parameter_values(&[(1, apd)]) }.expect("unbounded binary NTS");
        assert_eq!(
            kind_of(&parameters[0]),
            &value::Kind::Binary(b"ab".to_vec())
        );
    }

    #[test]
    fn nts_binary_scan_past_the_cap_reports_the_one_mib_message() {
        let mut bytes = vec![b'a'; MAX_PARAMETER_BYTES + 1];

        // A bound above the cap still scans only the cap and reports 1 MiB.
        let mut indicator: SQLLEN = SQLLEN::from(SQL_NTS);
        let mut apd = binding(SQL_C_BINARY, SQL_VARBINARY);
        apd.value = bytes.as_mut_ptr() as usize;
        apd.buffer_length = (MAX_PARAMETER_BYTES + 1) as SQLLEN;
        apd.indicator = (&mut indicator as *mut SQLLEN) as usize;
        // SAFETY: the buffer holds `buffer_length` bytes and no terminator.
        let error = unsafe { parameter_values(&[(1, apd)]) }.expect_err("bounded past cap");
        assert_eq!(error.sql_state, "HY090");
        assert!(
            error.message.contains("longer than 1 MiB"),
            "{}",
            error.message
        );

        // No bound: the unbounded scan stops at the cap with the same error.
        let mut indicator: SQLLEN = SQLLEN::from(SQL_NTS);
        let mut apd = binding(SQL_C_BINARY, SQL_VARBINARY);
        apd.value = bytes.as_mut_ptr() as usize;
        apd.buffer_length = 0;
        apd.indicator = (&mut indicator as *mut SQLLEN) as usize;
        // SAFETY: the buffer holds `MAX_PARAMETER_BYTES + 1` bytes.
        let error = unsafe { parameter_values(&[(1, apd)]) }.expect_err("unbounded past cap");
        assert_eq!(error.sql_state, "HY090");
        assert!(
            error.message.contains("longer than 1 MiB"),
            "{}",
            error.message
        );
    }
}
