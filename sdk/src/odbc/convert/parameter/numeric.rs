use super::*;

/// Decode a 19-byte `SQL_NUMERIC_STRUCT` for input. The struct's precision and
/// scale bytes are never used for input (the source scale comes from the APD),
/// the sign byte is literal (0 negative, any nonzero positive), and bytes 3..19
/// are a 16-byte little-endian unsigned magnitude. The magnitude stays `i128`,
/// so DECIMAL(38) fits.
pub(super) fn decode_numeric(
    bytes: &[u8; NUMERIC_STRUCT_LEN],
    source_scale: SQLLEN,
) -> Result<DecodedNumeric, ConvertError> {
    let scale = i32::try_from(source_scale).map_err(|_| {
        ConvertError::out_of_range("a numeric parameter's source scale is out of range")
    })?;
    if !(0..=NUMERIC_MAX_SCALE).contains(&scale) {
        return Err(ConvertError::out_of_range(
            "a numeric parameter's source scale is out of range",
        ));
    }
    let mut magnitude: u128 = 0;
    for (index, &byte) in bytes[3..NUMERIC_STRUCT_LEN].iter().enumerate() {
        magnitude |= u128::from(byte) << (8 * index);
    }
    let magnitude = i128::try_from(magnitude).map_err(|_| {
        ConvertError::out_of_range(
            "a numeric parameter is outside the representable numeric domain",
        )
    })?;
    let signed = if bytes[2] == 0 { -magnitude } else { magnitude };
    Ok(DecodedNumeric {
        unscaled: signed,
        scale,
    })
}

/// A `SQL_C_NUMERIC` value's canonical ODBC numeric text at the source scale:
/// an optional leading minus, the magnitude digits, and a decimal point with
/// exactly `scale` fractional digits (trailing zeros kept, a leading `0.` when
/// the value is below 1), and no exponent.
pub(super) fn render_numeric(numeric: &DecodedNumeric) -> String {
    let digits = numeric.unscaled.unsigned_abs().to_string();
    let mut text = String::new();
    if numeric.unscaled < 0 {
        text.push('-');
    }
    let scale = numeric.scale as usize;
    if scale == 0 {
        text.push_str(&digits);
        return text;
    }
    if digits.len() <= scale {
        text.push_str("0.");
        for _ in 0..(scale - digits.len()) {
            text.push('0');
        }
        text.push_str(&digits);
    } else {
        let split = digits.len() - scale;
        text.push_str(&digits[..split]);
        text.push('.');
        text.push_str(&digits[split..]);
    }
    text
}

/// A `SQL_C_NUMERIC` value's exact magnitude: the unscaled integer at the
/// source scale.
pub(super) fn numeric_magnitude(numeric: &DecodedNumeric) -> i128 {
    numeric.unscaled
}

/// The power of ten a source or target scale names. The scale is bounded by
/// [`NUMERIC_MAX_SCALE`], so the result fits `i128`.
pub(super) fn numeric_power(scale: i32) -> i128 {
    10i128.pow(scale as u32)
}

/// Rescale an unscaled magnitude from one scale to another. Shifting toward a
/// larger scale can exceed the representable domain; shifting toward a smaller
/// one drops fractional digits, warning `01S07` when any NONZERO digit is
/// discarded.
pub(super) fn rescale_numeric(
    unscaled: i128,
    from: i32,
    to: i32,
) -> Result<(i128, Option<&'static str>), ConvertError> {
    let exponent = i128::from(to) - i128::from(from);
    let value = unscaled;
    if exponent >= 0 {
        let scaled = value
            .checked_mul(numeric_power(exponent as i32))
            .ok_or_else(|| {
                ConvertError::out_of_range(
                    "a numeric parameter is outside the representable numeric domain",
                )
            })?;
        return Ok((scaled, None));
    }
    let factor = numeric_power((-exponent) as i32);
    let quotient = value / factor;
    let remainder = value % factor;
    let warning = (remainder != 0).then_some(super::super::SQL_STATE_FRACTIONAL_TRUNCATION);
    Ok((quotient, warning))
}

/// Truncate a `SQL_C_NUMERIC` value to its integer part. Any nonzero fractional
/// digit is discarded with the `01S07` warning.
pub(super) fn numeric_integer(
    numeric: &DecodedNumeric,
) -> Result<(i128, Option<&'static str>), ConvertError> {
    if numeric.scale == 0 {
        return Ok((numeric.unscaled, None));
    }
    let factor = numeric_power(numeric.scale);
    let quotient = numeric_magnitude(numeric) / factor;
    let remainder = numeric_magnitude(numeric) % factor;
    let warning = (remainder != 0).then_some(super::super::SQL_STATE_FRACTIONAL_TRUNCATION);
    Ok((quotient, warning))
}

/// Convert a `SQL_C_NUMERIC` value to the binding's SQL target family. The
/// caller has already applied the family check, so only the target families the
/// C to SQL: Numeric table defines reach here.
pub(super) fn numeric_target(
    numeric: &DecodedNumeric,
    binding: &ParameterBinding,
) -> Result<(value::Kind, Option<&'static str>), ConvertError> {
    match target_family(binding.parameter_type) {
        TargetFamily::Character => Ok((character_text(render_numeric(numeric), binding)?, None)),
        TargetFamily::ExactNumeric => match binding.parameter_type {
            SQL_NUMERIC | SQL_DECIMAL => {
                let scale = i32::try_from(binding.decimal_digits).map_err(|_| {
                    ConvertError::out_of_range("decimal scale is outside the wire range")
                })?;
                if !(0..=NUMERIC_MAX_SCALE).contains(&scale) {
                    return Err(ConvertError::out_of_range(format!(
                        "decimal scale {scale} is outside 0..=38"
                    )));
                }
                let (unscaled, warning) = rescale_numeric(numeric.unscaled, numeric.scale, scale)?;
                let precision = binding.column_size;
                if precision > 0 && digit_count(unscaled) > precision as usize {
                    return Err(ConvertError::out_of_range(format!(
                        "decimal parameter value does not fit precision {precision}"
                    )));
                }
                Ok((
                    value::Kind::DecimalValue(DecimalOutput { unscaled, scale }.to_wire()),
                    warning,
                ))
            }
            _ => {
                let (whole, warning) = numeric_integer(numeric)?;
                let whole = i64::try_from(whole).map_err(|_| {
                    ConvertError::out_of_range(
                        "a numeric parameter is outside the representable integer domain",
                    )
                })?;
                let value = integer_in_target(whole, binding.parameter_type)?;
                Ok((value::Kind::Integer(value), warning))
            }
        },
        TargetFamily::Approximate => {
            let value = numeric_magnitude(numeric) as f64 / numeric_power(numeric.scale) as f64;
            if !value.is_finite() {
                return Err(ConvertError::out_of_range(
                    "an approximate parameter is outside the SQL type's range",
                ));
            }
            if binding.parameter_type == SQL_REAL && value.abs() > f64::from(f32::MAX) {
                return Err(ConvertError::out_of_range(
                    "an approximate parameter is out of range for SQL_REAL",
                ));
            }
            Ok((value::Kind::DoubleValue(value), None))
        }
        TargetFamily::Bit => Ok((value::Kind::Bit(numeric_to_bit(numeric)?), None)),
        _ => Err(ConvertError::restricted(format!(
            "a numeric parameter cannot bind to SQL type {}",
            binding.parameter_type
        ))),
    }
}

/// The C to SQL: Numeric bit row: 0 and 1 convert, a value greater than 0 and
/// less than 2 but not 1 is a fractional truncation (`22001`), and anything
/// else is out of range (`22003`).
pub(super) fn numeric_to_bit(numeric: &DecodedNumeric) -> Result<bool, ConvertError> {
    if numeric.unscaled == 0 {
        return Ok(false);
    }
    if numeric.unscaled < 0 {
        return Err(ConvertError::out_of_range(
            "a numeric parameter is out of range for SQL_BIT",
        ));
    }
    let factor = numeric_power(numeric.scale);
    let whole = numeric_magnitude(numeric) / factor;
    let remainder = numeric_magnitude(numeric) % factor;
    if whole == 1 && remainder == 0 {
        return Ok(true);
    }
    if whole == 0 || whole == 1 {
        return Err(ConvertError::right_truncation(
            "a numeric parameter truncates fractional digits for SQL_BIT",
        ));
    }
    Err(ConvertError::out_of_range(
        "a numeric parameter is out of range for SQL_BIT",
    ))
}
pub(super) fn integer_target(
    input: InputValue,
    sql_type: SQLSMALLINT,
) -> Result<i64, ConvertError> {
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
        // A single-field interval's leading field is the value; its sign is
        // carried separately and a `SECOND` fraction is dropped.
        InputValue::Interval(interval) => {
            integer_in_target(interval_leading_integer(interval)?, sql_type)
        }
        InputValue::Date(_)
        | InputValue::Time(_)
        | InputValue::Timestamp(_)
        | InputValue::Numeric(_)
        | InputValue::Binary(_)
        | InputValue::Guid(_) => Err(ConvertError::restricted(
            "only a numeric or character C value can bind to an integer parameter",
        )),
    }
}

pub(super) fn integer_in_target(value: i64, sql_type: SQLSMALLINT) -> Result<i64, ConvertError> {
    if integer_in_range(sql_type, value) {
        Ok(value)
    } else {
        Err(ConvertError::out_of_range(format!(
            "parameter value is out of range for SQL type {sql_type}"
        )))
    }
}

pub(super) fn double_in_target(double: f64, sql_type: SQLSMALLINT) -> Result<i64, ConvertError> {
    let truncated = double.trunc();
    if !double.is_finite() || truncated < i64::MIN as f64 || truncated >= i64::MAX as f64 {
        return Err(ConvertError::out_of_range(format!(
            "parameter value is out of range for SQL type {sql_type}"
        )));
    }
    let value = truncated as i64;
    integer_in_target(value, sql_type).map_err(|_| {
        ConvertError::out_of_range(format!(
            "parameter value is out of range for SQL type {sql_type}"
        ))
    })
}

pub(super) fn text_in_target(text: &str, sql_type: SQLSMALLINT) -> Result<i64, ConvertError> {
    let trimmed = text.trim();
    if let Ok(value) = trimmed.parse::<i64>() {
        return integer_in_target(value, sql_type).map_err(|_| {
            ConvertError::right_truncation(format!(
                "parameter text loses whole digits for SQL type {sql_type}"
            ))
        });
    }
    let value = parse_numeric_literal(text)?;
    let truncated = value.trunc();
    if !value.is_finite() || truncated < i64::MIN as f64 || truncated >= i64::MAX as f64 {
        return Err(ConvertError::right_truncation(format!(
            "parameter text loses whole digits for SQL type {sql_type}"
        )));
    }
    if truncated != value {
        return Err(ConvertError::right_truncation(format!(
            "parameter text truncates fractional digits for SQL type {sql_type}"
        )));
    }
    integer_in_target(truncated as i64, sql_type).map_err(|_| {
        ConvertError::right_truncation(format!(
            "parameter text loses whole digits for SQL type {sql_type}"
        ))
    })
}

/// Parse character data as a SQL numeric literal. `inf`, `infinity`, and `NaN`
/// parse as floating point but are not numeric literals; an overflowing
/// exponent does, and each caller reports it as the target's range state.
pub(super) fn parse_numeric_literal(text: &str) -> Result<f64, ConvertError> {
    let trimmed = text.trim();
    let value = trimmed
        .parse::<f64>()
        .map_err(|_| ConvertError::invalid_character("parameter text is not a numeric literal"))?;
    let has_exponent = trimmed.bytes().any(|byte| byte == b'e' || byte == b'E');
    if !value.is_finite() && !has_exponent {
        return Err(ConvertError::invalid_character(
            "parameter text is not a numeric literal",
        ));
    }
    Ok(value)
}

pub(super) fn double_target(input: InputValue, sql_type: SQLSMALLINT) -> Result<f64, ConvertError> {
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
        InputValue::Date(_)
        | InputValue::Time(_)
        | InputValue::Timestamp(_)
        | InputValue::Numeric(_)
        | InputValue::Binary(_)
        | InputValue::Guid(_)
        | InputValue::Interval(_) => {
            return Err(ConvertError::restricted(
                "only a numeric or character C value can bind to an approximate parameter",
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

pub(super) fn bit_target(input: InputValue) -> Result<bool, ConvertError> {
    match input {
        InputValue::Bit(bit) => Ok(bit),
        InputValue::Integer(value) => numeric_bit(value as f64),
        InputValue::Unsigned(value) => numeric_bit(value as f64),
        InputValue::Double(value) => numeric_bit(value),
        InputValue::Text(text) => numeric_bit(parse_numeric_literal(&text)?),
        InputValue::Date(_)
        | InputValue::Time(_)
        | InputValue::Timestamp(_)
        | InputValue::Numeric(_)
        | InputValue::Binary(_)
        | InputValue::Guid(_)
        | InputValue::Interval(_) => Err(ConvertError::restricted(
            "only a numeric or character C value can bind to a bit parameter",
        )),
    }
}

/// The reference's numeric-to-bit rule: 0 and 1 convert, a value between them
/// is a fractional truncation (`22001`), and anything else is out of range.
pub(super) fn numeric_bit(value: f64) -> Result<bool, ConvertError> {
    if value == 0.0 {
        Ok(false)
    } else if value == 1.0 {
        Ok(true)
    } else if value > 0.0 && value < 2.0 {
        Err(ConvertError::right_truncation(
            "parameter value truncates fractional digits for SQL_BIT",
        ))
    } else {
        Err(ConvertError::out_of_range(
            "parameter value is out of range for SQL_BIT",
        ))
    }
}

pub(super) fn decimal_target(
    input: InputValue,
    binding: &ParameterBinding,
) -> Result<DecimalOutput, ConvertError> {
    let scale = i32::try_from(binding.decimal_digits)
        .map_err(|_| ConvertError::out_of_range("decimal scale is outside the wire range"))?;
    if !(0..=38).contains(&scale) {
        return Err(ConvertError::out_of_range(format!(
            "decimal scale {scale} is outside 0..=38"
        )));
    }
    let integer = match input {
        InputValue::Integer(value) => i128::from(value),
        InputValue::Unsigned(value) => i128::from(value),
        InputValue::Bit(bit) => i128::from(bit),
        InputValue::Text(text) => return decimal_text(&text, binding, scale),
        // Approximate to exact numeric truncates fractional digits without a
        // diagnostic; only a whole-digit loss or an out-of-range value is
        // `22003`.
        InputValue::Double(double) => return decimal_from_double(double, binding, scale),
        // A single-field interval's leading field is the value; its sign is
        // carried separately and a `SECOND` fraction is dropped.
        InputValue::Interval(interval) => i128::from(interval_leading_integer(interval)?),
        InputValue::Date(_)
        | InputValue::Time(_)
        | InputValue::Timestamp(_)
        | InputValue::Numeric(_)
        | InputValue::Binary(_)
        | InputValue::Guid(_) => {
            return Err(ConvertError::restricted(
                "only a numeric or character C value can bind to a decimal parameter",
            ));
        }
    };
    let factor = 10i128.checked_pow(scale as u32).ok_or_else(|| {
        ConvertError::out_of_range(format!("decimal scale {scale} is out of range"))
    })?;
    let unscaled = integer
        .checked_mul(factor)
        .ok_or_else(|| ConvertError::out_of_range("decimal parameter value is out of range"))?;
    if unscaled.unsigned_abs() > super::super::decimal::MAX_NUMERIC_MAGNITUDE.unsigned_abs() {
        return Err(ConvertError::out_of_range(
            "decimal parameter value is outside the DECIMAL(38) domain",
        ));
    }
    let precision = binding.column_size;
    if precision > 0 && digit_count(unscaled) > precision as usize {
        return Err(ConvertError::out_of_range(format!(
            "decimal parameter value does not fit precision {precision}"
        )));
    }
    Ok(DecimalOutput { unscaled, scale })
}

pub(super) fn digit_count(value: i128) -> usize {
    value.unsigned_abs().to_string().len()
}

/// Convert character data to an exact numeric at the binding's scale and
/// precision. The reference's C to SQL: Character table governs the states:
/// fractional or whole-digit truncation is `22001`, a value outside the
/// representable numeric domain is `22003`, and text that is not a
/// numeric-literal is `22018`.
pub(super) fn decimal_text(
    text: &str,
    binding: &ParameterBinding,
    scale: i32,
) -> Result<DecimalOutput, ConvertError> {
    let (negative, digits, exponent) = parse_numeric_text(text)?;
    // Leading zeroes do not change the value; a literal whose digits are all
    // zero is exactly zero whatever its exponent.
    let significant = match digits.iter().position(|&digit| digit != 0) {
        Some(first) => &digits[first..],
        None => {
            return Ok(DecimalOutput { unscaled: 0, scale });
        }
    };

    // `unscaled = significant * 10^(exponent + scale)`. Apply the scale by
    // appending zeros or dropping fractional digits, exactly, before any
    // integer conversion so a large mantissa is not rounded.
    let total_exponent = exponent + i128::from(scale);
    let magnitude: i128 = if total_exponent >= 0 {
        let total_digits = significant.len() as i128 + total_exponent;
        // Anything longer than DECIMAL(38)'s digits cannot be represented.
        if total_digits > 38 {
            return Err(ConvertError::out_of_range(
                "parameter text is outside the representable numeric domain",
            ));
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
                "parameter text truncates fractional digits at scale {scale}"
            )));
        }
        let drop = drop as usize;
        let kept = significant.len() - drop;
        if significant[kept..].iter().any(|&digit| digit != 0) {
            return Err(ConvertError::right_truncation(format!(
                "parameter text truncates fractional digits at scale {scale}"
            )));
        }
        let kept = &significant[..kept];
        if kept.len() > 38 {
            return Err(ConvertError::out_of_range(
                "parameter text is outside the representable numeric domain",
            ));
        }
        let mut value = 0i128;
        for &digit in kept {
            value = value * 10 + i128::from(digit);
        }
        value
    };

    let signed = if negative { -magnitude } else { magnitude };
    if signed.unsigned_abs() > super::super::decimal::MAX_NUMERIC_MAGNITUDE.unsigned_abs() {
        return Err(ConvertError::out_of_range(
            "parameter text is outside the representable numeric domain",
        ));
    }
    let unscaled = signed;

    let precision = binding.column_size;
    if precision > 0 && digit_count(unscaled) > precision as usize {
        return Err(ConvertError::right_truncation(format!(
            "parameter text loses whole digits for precision {precision}"
        )));
    }
    Ok(DecimalOutput { unscaled, scale })
}

/// Convert an approximate C value to an exact numeric at the binding's scale
/// and precision. The C to SQL: Numeric table gives `n/a` for a conversion
/// without truncation or with fractional truncation (the driver may warn
/// `01S07` but this host succeeds silently) and `22003` for a whole-digit loss
/// or a value outside the target's range.
pub(super) fn decimal_from_double(
    double: f64,
    binding: &ParameterBinding,
    scale: i32,
) -> Result<DecimalOutput, ConvertError> {
    if !double.is_finite() {
        return Err(ConvertError::out_of_range(
            "an approximate parameter is outside the decimal range",
        ));
    }
    // The shortest round-trip decimal form keeps the value the application
    // wrote (for example `1234.56`) instead of the binary rounding artifact.
    let text = double.to_string();
    let (negative, digits, exponent) = parse_numeric_text(&text)?;
    let significant = match digits.iter().position(|&digit| digit != 0) {
        Some(first) => &digits[first..],
        None => {
            return Ok(DecimalOutput { unscaled: 0, scale });
        }
    };

    let total_exponent = exponent + i128::from(scale);
    let magnitude: i128 = if total_exponent >= 0 {
        let total_digits = significant.len() as i128 + total_exponent;
        if total_digits > 38 {
            return Err(ConvertError::out_of_range(
                "approximate parameter is outside the representable numeric domain",
            ));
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
        // Every digit beyond the bound scale is a fractional truncation, which
        // the reference permits without a warning.
        let drop = usize::try_from((-total_exponent).min(i128::from(u32::MAX))).unwrap_or(0);
        let kept = significant.len().saturating_sub(drop);
        if kept > 38 {
            return Err(ConvertError::out_of_range(
                "approximate parameter is outside the representable numeric domain",
            ));
        }
        let mut value = 0i128;
        for &digit in &significant[..kept] {
            value = value * 10 + i128::from(digit);
        }
        value
    };

    let signed = if negative { -magnitude } else { magnitude };
    if signed.unsigned_abs() > super::super::decimal::MAX_NUMERIC_MAGNITUDE.unsigned_abs() {
        return Err(ConvertError::out_of_range(
            "approximate parameter is outside the representable numeric domain",
        ));
    }
    let unscaled = signed;

    let precision = binding.column_size;
    if precision > 0 && digit_count(unscaled) > precision as usize {
        return Err(ConvertError::out_of_range(format!(
            "approximate parameter loses whole digits for precision {precision}"
        )));
    }
    Ok(DecimalOutput { unscaled, scale })
}
pub(super) fn parse_numeric_text(text: &str) -> Result<(bool, Vec<u8>, i128), ConvertError> {
    let trimmed = text.trim();
    let bytes = trimmed.as_bytes();
    let invalid = || ConvertError::invalid_character("parameter text is not a numeric literal");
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
