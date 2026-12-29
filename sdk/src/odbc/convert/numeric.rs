//! SQL numeric (integer, exact decimal, approximate, bit) to C numeric
//! conversions.
//!
//! Fixed-size C targets ignore `BufferLength`; each successful conversion
//! writes exactly the C type's size and reports it as the indicator. Range
//! loss is `22003`, a discarded fractional part is `01S07`, and a target with
//! no numeric conversion is `07006`.

use super::to_c::FixedTarget;
use super::types::{
    SQL_C_BIT, SQL_C_DOUBLE, SQL_C_FLOAT, SQL_C_NUMERIC, SQL_C_SBIGINT, SQL_C_SLONG, SQL_C_SSHORT,
    SQL_C_STINYINT, SQL_C_UBIGINT, SQL_C_ULONG, SQL_C_USHORT, SQL_C_UTINYINT,
};
use super::value::{SqlValueRef, ValueSource};
use super::{Conversion, ConvertError, SQL_STATE_FRACTIONAL_TRUNCATION, TargetData};

/// The inclusive integer range of a fixed integer C target.
fn integer_range(target: i16) -> Option<(i128, i128)> {
    match target {
        SQL_C_STINYINT => Some((-128, 127)),
        SQL_C_UTINYINT => Some((0, 255)),
        SQL_C_SSHORT => Some((-32_768, 32_767)),
        SQL_C_USHORT => Some((0, 65_535)),
        SQL_C_SLONG => Some((-2_147_483_648, 2_147_483_647)),
        SQL_C_ULONG => Some((0, 4_294_967_295)),
        SQL_C_SBIGINT => Some((i64::MIN as i128, i64::MAX as i128)),
        SQL_C_UBIGINT => Some((0, u64::MAX as i128)),
        _ => None,
    }
}

/// Write an in-range integer in native little-endian byte order.
fn write_integer(target: i16, value: i128) -> FixedTarget {
    match target {
        SQL_C_STINYINT => FixedTarget::from_slice(&(value as i8).to_le_bytes()),
        SQL_C_UTINYINT => FixedTarget::from_slice(&(value as u8).to_le_bytes()),
        SQL_C_SSHORT => FixedTarget::from_slice(&(value as i16).to_le_bytes()),
        SQL_C_USHORT => FixedTarget::from_slice(&(value as u16).to_le_bytes()),
        SQL_C_SLONG => FixedTarget::from_slice(&(value as i32).to_le_bytes()),
        SQL_C_ULONG => FixedTarget::from_slice(&(value as u32).to_le_bytes()),
        SQL_C_SBIGINT => FixedTarget::from_slice(&(value as i64).to_le_bytes()),
        SQL_C_UBIGINT => FixedTarget::from_slice(&(value as u64).to_le_bytes()),
        _ => unreachable!("write_integer called for a non-integer target"),
    }
}

fn fixed(bytes: FixedTarget, warning: Option<&'static str>) -> Conversion<'static> {
    Conversion {
        data: TargetData::Fixed(bytes),
        warning,
        length_independent: false,
    }
}

fn fixed_slice(bytes: &[u8], warning: Option<&'static str>) -> Conversion<'static> {
    fixed(FixedTarget::from_slice(bytes), warning)
}

/// Check an integer-sized value against a fixed integer target.
fn integer_target(target: i16, value: i128, warning: Option<&'static str>) -> Conversion<'static> {
    match integer_range(target) {
        Some((min, max)) if value >= min && value <= max => {
            fixed(write_integer(target, value), warning)
        }
        Some(_) => unreachable!("integer_target is only called for in-range values"),
        None => unreachable!("integer_target is only called for integer targets"),
    }
}

fn range_error() -> ConvertError {
    ConvertError::out_of_range("Numeric value out of range")
}

/// Convert an integer SQL value.
pub fn integer_to_fixed(value: i64, target: i16) -> Result<Conversion<'static>, ConvertError> {
    if let Some((min, max)) = integer_range(target) {
        let value = i128::from(value);
        if value < min || value > max {
            return Err(range_error());
        }
        return Ok(integer_target(target, value, None));
    }
    match target {
        SQL_C_FLOAT => Ok(fixed_slice(&(value as f32).to_le_bytes(), None)),
        SQL_C_DOUBLE => Ok(fixed_slice(&(value as f64).to_le_bytes(), None)),
        SQL_C_BIT => match value {
            0 => Ok(fixed_slice(&[0], None)),
            1 => Ok(fixed_slice(&[1], None)),
            _ => Err(range_error()),
        },
        _ => Err(ConvertError::restricted(format!(
            "SQL integer to C type {target} is not defined"
        ))),
    }
}

/// Convert an exact decimal (`unscaled * 10^-scale`).
pub fn decimal_to_fixed(
    unscaled: i128,
    scale: i32,
    target: i16,
) -> Result<Conversion<'static>, ConvertError> {
    let divisor = 10_i128.pow(scale as u32);
    let value = unscaled;
    // Rust's integer division truncates toward zero, which is the ODBC rule.
    let whole = value / divisor;
    let fraction = value % divisor;
    let warning = (fraction != 0).then_some(SQL_STATE_FRACTIONAL_TRUNCATION);

    if let Some((min, max)) = integer_range(target) {
        if whole < min || whole > max {
            return Err(range_error());
        }
        return Ok(integer_target(target, whole, warning));
    }

    let as_f64 = decimals_as_f64(unscaled, scale);
    match target {
        SQL_C_FLOAT => {
            let as_f32 = as_f64 as f32;
            if !as_f32.is_finite() {
                return Err(range_error());
            }
            Ok(fixed_slice(&as_f32.to_le_bytes(), None))
        }
        SQL_C_DOUBLE => Ok(fixed_slice(&as_f64.to_le_bytes(), None)),
        SQL_C_BIT => decimal_to_bit(unscaled, scale),
        _ => Err(ConvertError::restricted(format!(
            "SQL decimal to C type {target} is not defined"
        ))),
    }
}

fn decimals_as_f64(unscaled: i128, scale: i32) -> f64 {
    (unscaled as f64) / 10_f64.powi(scale)
}

/// Convert an approximate-numeric SQL value.
pub fn double_to_fixed(value: f64, target: i16) -> Result<Conversion<'static>, ConvertError> {
    if let Some((min, max)) = integer_range(target) {
        let truncated = value.trunc();
        // `as i128` saturates, so an out-of-i128 value still fails the range
        // check below rather than wrapping.
        let as_i128 = truncated as i128;
        if as_i128 < min || as_i128 > max {
            return Err(range_error());
        }
        let warning = (truncated != value).then_some(SQL_STATE_FRACTIONAL_TRUNCATION);
        return Ok(integer_target(target, as_i128, warning));
    }
    match target {
        SQL_C_FLOAT => {
            let as_f32 = value as f32;
            if !as_f32.is_finite() {
                return Err(range_error());
            }
            Ok(fixed_slice(&as_f32.to_le_bytes(), None))
        }
        SQL_C_DOUBLE => Ok(fixed_slice(&value.to_le_bytes(), None)),
        SQL_C_BIT => bit_from_number(value),
        _ => Err(ConvertError::restricted(format!(
            "SQL approximate number to C type {target} is not defined"
        ))),
    }
}

/// Convert a SQL bit value (`0`/`1`).
pub fn bit_to_fixed(bit: bool, target: i16) -> Result<Conversion<'static>, ConvertError> {
    let value: i128 = if bit { 1 } else { 0 };
    if integer_range(target).is_some() {
        return Ok(integer_target(target, value, None));
    }
    match target {
        SQL_C_FLOAT => Ok(fixed_slice(
            &(if bit { 1.0_f32 } else { 0.0 }).to_le_bytes(),
            None,
        )),
        SQL_C_DOUBLE => Ok(fixed_slice(
            &(if bit { 1.0_f64 } else { 0.0 }).to_le_bytes(),
            None,
        )),
        SQL_C_BIT => Ok(fixed_slice(&[u8::from(bit)], None)),
        _ => Err(ConvertError::restricted(format!(
            "SQL bit to C type {target} is not defined"
        ))),
    }
}

/// SQL exact numeric to `SQL_C_BIT`, compared exactly rather than through
/// `f64` so a value just below 2 does not round to 2.
fn decimal_to_bit(unscaled: i128, scale: i32) -> Result<Conversion<'static>, ConvertError> {
    let divisor = 10_i128.pow(scale as u32);
    let value = unscaled;
    if value < 0 {
        return Err(range_error());
    }
    if value == 0 {
        return Ok(fixed_slice(&[0], None));
    }
    if value == divisor {
        return Ok(fixed_slice(&[1], None));
    }
    if value < divisor.saturating_mul(2) {
        // 0 < value < 2 and value != 1: truncate toward zero with 01S07.
        let truncated = u8::from(value >= divisor);
        return Ok(fixed_slice(
            &[truncated],
            Some(SQL_STATE_FRACTIONAL_TRUNCATION),
        ));
    }
    Err(range_error())
}

/// SQL numeric to `SQL_C_BIT`: `0`/`1` are exact, a value strictly between
/// them truncates with `01S07`, and a negative value or one at least 2 is out
/// of range.
fn bit_from_number(value: f64) -> Result<Conversion<'static>, ConvertError> {
    if !(0.0..2.0).contains(&value) {
        return Err(range_error());
    }
    if value == 1.0 {
        return Ok(fixed_slice(&[1], None));
    }
    if value == 0.0 {
        return Ok(fixed_slice(&[0], None));
    }
    let truncated = value.trunc() as u8;
    Ok(fixed_slice(
        &[truncated],
        Some(SQL_STATE_FRACTIONAL_TRUNCATION),
    ))
}

/// Convert a SQL value to `SQL_NUMERIC_STRUCT`: precision, signed scale, sign,
/// and a 16-byte little-endian scaled integer. `SQLGetData` supplies no target
/// scale, so the scale is 0 and a source fraction truncates with `01S07`.
pub fn to_numeric_struct<V: ValueSource + ?Sized>(
    value: &V,
) -> Result<Conversion<'static>, ConvertError> {
    to_numeric_struct_view(value.view())
}

pub(crate) fn to_numeric_struct_view(
    value: SqlValueRef<'_>,
) -> Result<Conversion<'static>, ConvertError> {
    match value {
        SqlValueRef::Null => Err(ConvertError::protocol(
            "a NULL value has no numeric structure".to_owned(),
        )),
        SqlValueRef::Integer(integer) => {
            numeric_struct(i128::from(integer).unsigned_abs(), integer < 0, None)
        }
        SqlValueRef::Decimal { unscaled, scale } => {
            let divisor = 10_i128.pow(scale as u32);
            let whole = unscaled / divisor;
            let warning = (unscaled % divisor != 0).then_some(SQL_STATE_FRACTIONAL_TRUNCATION);
            numeric_struct(whole.unsigned_abs(), unscaled < 0, warning)
        }
        SqlValueRef::Double(double) => {
            let truncated = double.trunc();
            if !truncated.is_finite() || truncated.abs() > u128::MAX as f64 {
                return Err(range_error());
            }
            let warning = (truncated != double).then_some(SQL_STATE_FRACTIONAL_TRUNCATION);
            numeric_struct(truncated.abs() as u128, truncated < 0.0, warning)
        }
        SqlValueRef::Bit(bit) => numeric_struct(u128::from(bit), false, None),
        SqlValueRef::Text(text) => text_to_fixed(text.as_ref(), SQL_C_NUMERIC),
        SqlValueRef::Timestamp(_)
        | SqlValueRef::Date(_)
        | SqlValueRef::Time(_)
        | SqlValueRef::Binary(_) => Err(ConvertError::restricted(
            "SQL data to SQL_C_NUMERIC is not defined",
        )),
    }
}

fn numeric_struct(
    magnitude: u128,
    negative: bool,
    warning: Option<&'static str>,
) -> Result<Conversion<'static>, ConvertError> {
    // The struct's precision field holds 1..=38; a wider magnitude (reachable
    // from a wide wire decimal or a large double) is out of range, not a
    // 39-digit precision.
    if magnitude > MAX_NUMERIC_MAGNITUDE {
        return Err(range_error());
    }
    let mut bytes = [0_u8; 19];
    // The precision byte is driver-defined; the driver writes the default 38
    // for every output, matching SQLSRV32 and `NUMERIC_SOURCE_PRECISION_DEFAULT`.
    bytes[0] = OUTPUT_PRECISION_DEFAULT;
    // The target scale is 0; byte 1 is the signed scale.
    bytes[2] = u8::from(!negative);
    bytes[3..19].copy_from_slice(&magnitude.to_le_bytes());
    Ok(fixed_slice(&bytes, warning))
}

/// The driver-defined default precision byte written into every output
/// `SQL_NUMERIC_STRUCT` (matches `NUMERIC_SOURCE_PRECISION_DEFAULT`).
const OUTPUT_PRECISION_DEFAULT: u8 = 38;

/// Convert character numeric text to an exact or approximate numeric target.
/// `SQL_C_NUMERIC` parses the magnitude into `u128` so its 16-byte field holds
/// the full 38 digits; the integer and approximate targets stay bounded by
/// `i64`. Invalid text is `22018`; whole-part loss is `22003`; a discarded
/// fraction is `01S07`.
pub fn text_to_fixed(text: &str, target: i16) -> Result<Conversion<'static>, ConvertError> {
    let trimmed = text.trim();
    if !plausible_number(trimmed) {
        return Err(invalid_number());
    }
    if matches!(target, SQL_C_FLOAT | SQL_C_DOUBLE) {
        let value: f64 = trimmed.parse().map_err(|_| invalid_number())?;
        if !value.is_finite() {
            return Err(invalid_number());
        }
        return double_to_fixed(value, target);
    }
    if target == SQL_C_NUMERIC {
        let (magnitude, negative, lost_fraction) =
            parse_numeric_text_magnitude(trimmed).map_err(|error| match error {
                DecimalParseError::Syntax => invalid_number(),
                DecimalParseError::Range => range_error(),
            })?;
        let warning = lost_fraction.then_some(SQL_STATE_FRACTIONAL_TRUNCATION);
        return numeric_struct(magnitude, negative, warning);
    }
    let (unscaled, scale) = parse_exact_decimal(trimmed).map_err(|error| match error {
        DecimalParseError::Syntax => invalid_number(),
        DecimalParseError::Range => range_error(),
    })?;
    decimal_to_fixed(unscaled, scale, target)
}

fn invalid_number() -> ConvertError {
    ConvertError::invalid_character(
        "Invalid character value for cast specification: not a numeric literal",
    )
}

/// A conservative numeric-literal shape check. The exact parser and the `f64`
/// parser below reject anything else, but this keeps `inf`/`NaN` out.
fn plausible_number(text: &str) -> bool {
    !text.is_empty()
        && text.bytes().any(|byte| byte.is_ascii_digit())
        && text
            .bytes()
            .all(|byte| byte.is_ascii_digit() || matches!(byte, b'+' | b'-' | b'.' | b'e' | b'E'))
}

enum DecimalParseError {
    Syntax,
    Range,
}

/// Parse a numeric literal into `unscaled * 10^-scale`. Fraction digits beyond
/// 38 are truncated toward zero; an integer magnitude that does not fit the
/// DECIMAL(38) domain is `Range`.
fn parse_exact_decimal(text: &str) -> Result<(i128, i32), DecimalParseError> {
    let mut chars = text.chars().peekable();
    let negative = match chars.peek() {
        Some('-') => {
            chars.next();
            true
        }
        Some('+') => {
            chars.next();
            false
        }
        _ => false,
    };

    let mut digits = String::new();
    let mut fraction_digits: i32 = 0;
    let mut seen_dot = false;
    let mut seen_digit = false;
    while let Some(&character) = chars.peek() {
        if character.is_ascii_digit() {
            chars.next();
            digits.push(character);
            seen_digit = true;
            if seen_dot {
                fraction_digits += 1;
            }
        } else if character == '.' && !seen_dot {
            chars.next();
            seen_dot = true;
        } else {
            break;
        }
    }
    if !seen_digit {
        return Err(DecimalParseError::Syntax);
    }

    let mut exponent: i32 = 0;
    if matches!(chars.peek(), Some('e') | Some('E')) {
        chars.next();
        let exponent_negative = match chars.peek() {
            Some('-') => {
                chars.next();
                true
            }
            Some('+') => {
                chars.next();
                false
            }
            _ => false,
        };
        let mut exponent_text = String::new();
        while let Some(&character) = chars.peek() {
            if !character.is_ascii_digit() {
                return Err(DecimalParseError::Syntax);
            }
            exponent_text.push(character);
            chars.next();
        }
        if exponent_text.is_empty() {
            return Err(DecimalParseError::Syntax);
        }
        exponent = exponent_text
            .parse()
            .map_err(|_| DecimalParseError::Range)?;
        if exponent_negative {
            exponent = -exponent;
        }
    }
    if chars.next().is_some() {
        return Err(DecimalParseError::Syntax);
    }

    let significant = digits.trim_start_matches('0');
    if significant.is_empty() {
        return Ok((0, 0));
    }
    let mut magnitude: i128 = significant.parse().map_err(|_| DecimalParseError::Range)?;
    let mut scale = i64::from(fraction_digits) - i64::from(exponent);
    if scale > 38 {
        let divisor = 10_i128
            .checked_pow(u32::try_from(scale - 38).map_err(|_| DecimalParseError::Range)?)
            .ok_or(DecimalParseError::Range)?;
        magnitude /= divisor;
        scale = 38;
    }
    while scale < 0 {
        magnitude = magnitude.checked_mul(10).ok_or(DecimalParseError::Range)?;
        scale += 1;
    }
    if magnitude > super::decimal::MAX_NUMERIC_MAGNITUDE {
        return Err(DecimalParseError::Range);
    }
    let mut unscaled = magnitude;
    if negative {
        unscaled = -unscaled;
    }
    Ok((unscaled, scale as i32))
}

/// The largest magnitude a `SQL_NUMERIC_STRUCT` field holds: `10^38 - 1`.
const MAX_NUMERIC_MAGNITUDE: u128 = super::decimal::MAX_NUMERIC_MAGNITUDE as u128;

/// Parse character numeric text into a `SQL_C_NUMERIC` magnitude, sign, and
/// whether a nonzero fraction was discarded at target scale 0. The accepted
/// literal shape matches [`parse_exact_decimal`]; the magnitude is `u128` so
/// the 16-byte field holds up to `10^38 - 1`.
fn parse_numeric_text_magnitude(text: &str) -> Result<(u128, bool, bool), DecimalParseError> {
    let mut chars = text.chars().peekable();
    let negative = match chars.peek() {
        Some('-') => {
            chars.next();
            true
        }
        Some('+') => {
            chars.next();
            false
        }
        _ => false,
    };

    let mut digits = String::new();
    let mut fraction_digits: i64 = 0;
    let mut seen_dot = false;
    let mut seen_digit = false;
    while let Some(&character) = chars.peek() {
        if character.is_ascii_digit() {
            chars.next();
            digits.push(character);
            seen_digit = true;
            if seen_dot {
                fraction_digits += 1;
            }
        } else if character == '.' && !seen_dot {
            chars.next();
            seen_dot = true;
        } else {
            break;
        }
    }
    if !seen_digit {
        return Err(DecimalParseError::Syntax);
    }

    let mut exponent: i64 = 0;
    if matches!(chars.peek(), Some('e') | Some('E')) {
        chars.next();
        let exponent_negative = match chars.peek() {
            Some('-') => {
                chars.next();
                true
            }
            Some('+') => {
                chars.next();
                false
            }
            _ => false,
        };
        let mut exponent_text = String::new();
        while let Some(&character) = chars.peek() {
            if !character.is_ascii_digit() {
                return Err(DecimalParseError::Syntax);
            }
            exponent_text.push(character);
            chars.next();
        }
        if exponent_text.is_empty() {
            return Err(DecimalParseError::Syntax);
        }
        exponent = exponent_text
            .parse()
            .map_err(|_| DecimalParseError::Range)?;
        if exponent_negative {
            exponent = -exponent;
        }
    }
    if chars.next().is_some() {
        return Err(DecimalParseError::Syntax);
    }

    let significant = digits.trim_start_matches('0');
    if significant.is_empty() {
        return Ok((0, negative, false));
    }
    let shift = exponent
        .checked_sub(fraction_digits)
        .ok_or(DecimalParseError::Range)?;
    if shift >= 0 {
        let shift = u32::try_from(shift).map_err(|_| DecimalParseError::Range)?;
        let width = u32::try_from(significant.len())
            .map_err(|_| DecimalParseError::Range)?
            .checked_add(shift)
            .ok_or(DecimalParseError::Range)?;
        if width > 38 {
            return Err(DecimalParseError::Range);
        }
        let magnitude: u128 = significant.parse().map_err(|_| DecimalParseError::Range)?;
        let magnitude = magnitude
            .checked_mul(10_u128.pow(shift))
            .ok_or(DecimalParseError::Range)?;
        if magnitude > MAX_NUMERIC_MAGNITUDE {
            return Err(DecimalParseError::Range);
        }
        Ok((magnitude, negative, false))
    } else {
        let dropped = usize::try_from(shift.checked_neg().ok_or(DecimalParseError::Range)?)
            .map_err(|_| DecimalParseError::Range)?;
        let (whole, fraction) = if dropped >= significant.len() {
            ("", significant)
        } else {
            significant.split_at(significant.len() - dropped)
        };
        let lost_fraction = fraction.bytes().any(|byte| byte != b'0');
        let magnitude: u128 = if whole.is_empty() {
            0
        } else {
            whole.parse().map_err(|_| DecimalParseError::Range)?
        };
        if magnitude > MAX_NUMERIC_MAGNITUDE {
            return Err(DecimalParseError::Range);
        }
        Ok((magnitude, negative, lost_fraction))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::odbc::convert::{SqlValue, TargetData};

    fn bytes(conversion: Conversion<'_>) -> Vec<u8> {
        match conversion.data {
            TargetData::Fixed(bytes) => bytes.as_slice().to_vec(),
            other => panic!("expected a fixed target, got {other:?}"),
        }
    }

    #[test]
    fn integers_convert_to_every_integer_width() {
        assert_eq!(bytes(integer_to_fixed(1, SQL_C_STINYINT).unwrap()), [1]);
        assert_eq!(bytes(integer_to_fixed(200, SQL_C_UTINYINT).unwrap()), [200]);
        assert_eq!(
            bytes(integer_to_fixed(-2, SQL_C_SSHORT).unwrap()),
            (-2_i16).to_le_bytes()
        );
        assert_eq!(
            bytes(integer_to_fixed(60_000, SQL_C_USHORT).unwrap()),
            60_000_u16.to_le_bytes()
        );
        assert_eq!(
            bytes(integer_to_fixed(5_000, SQL_C_SLONG).unwrap()),
            5_000_i32.to_le_bytes()
        );
        assert_eq!(
            bytes(integer_to_fixed(4_000_000_000, SQL_C_ULONG).unwrap()),
            4_000_000_000_u32.to_le_bytes()
        );
        assert_eq!(
            bytes(integer_to_fixed(-9, SQL_C_SBIGINT).unwrap()),
            (-9_i64).to_le_bytes()
        );
        assert_eq!(
            bytes(integer_to_fixed(10, SQL_C_UBIGINT).unwrap()),
            10_u64.to_le_bytes()
        );
    }

    #[test]
    fn integer_range_loss_is_out_of_range() {
        for (value, target) in [
            (128, SQL_C_STINYINT),
            (-1, SQL_C_UTINYINT),
            (256, SQL_C_UTINYINT),
            (32_768, SQL_C_SSHORT),
            (65_536, SQL_C_USHORT),
            (2_147_483_648, SQL_C_SLONG),
            (4_294_967_296, SQL_C_ULONG),
            (-1, SQL_C_UBIGINT),
        ] {
            let error = integer_to_fixed(value, target).expect_err("out of range");
            assert_eq!(error.sql_state, "22003", "{value} -> {target}");
        }
    }

    #[test]
    fn integer_to_float_double_and_bit() {
        assert_eq!(
            bytes(integer_to_fixed(7, SQL_C_FLOAT).unwrap()),
            7.0_f32.to_le_bytes()
        );
        assert_eq!(
            bytes(integer_to_fixed(7, SQL_C_DOUBLE).unwrap()),
            7.0_f64.to_le_bytes()
        );
        assert_eq!(bytes(integer_to_fixed(1, SQL_C_BIT).unwrap()), [1]);
        assert_eq!(bytes(integer_to_fixed(0, SQL_C_BIT).unwrap()), [0]);
        assert_eq!(
            integer_to_fixed(2, SQL_C_BIT).unwrap_err().sql_state,
            "22003"
        );
        assert_eq!(
            integer_to_fixed(-1, SQL_C_BIT).unwrap_err().sql_state,
            "22003"
        );
    }

    #[test]
    fn decimals_truncate_fraction_and_report_it() {
        let conversion = decimal_to_fixed(500_000, 2, SQL_C_SLONG).unwrap();
        assert_eq!(conversion.warning, None);
        assert_eq!(bytes(conversion), 5_000_i32.to_le_bytes());

        let conversion = decimal_to_fixed(1_250, 2, SQL_C_SLONG).unwrap();
        assert_eq!(conversion.warning, Some("01S07"));
        assert_eq!(bytes(conversion), 12_i32.to_le_bytes());

        let conversion = decimal_to_fixed(250_050, 2, SQL_C_DOUBLE).unwrap();
        assert_eq!(conversion.warning, None);
        assert_eq!(bytes(conversion), 2_500.5_f64.to_le_bytes());
    }

    #[test]
    fn decimal_whole_loss_is_out_of_range() {
        let error = decimal_to_fixed(500_000, 2, SQL_C_STINYINT).unwrap_err();
        assert_eq!(error.sql_state, "22003");
        // 1.99 truncates to 1, which fits a signed byte.
        let conversion = decimal_to_fixed(199, 2, SQL_C_STINYINT).unwrap();
        assert_eq!(conversion.warning, Some("01S07"));
        assert_eq!(bytes(conversion), [1]);
    }

    #[test]
    fn decimals_convert_to_bit() {
        assert_eq!(bytes(decimal_to_fixed(0, 2, SQL_C_BIT).unwrap()), [0]);
        assert_eq!(bytes(decimal_to_fixed(100, 2, SQL_C_BIT).unwrap()), [1]);
        let conversion = decimal_to_fixed(150, 2, SQL_C_BIT).unwrap();
        assert_eq!(conversion.warning, Some("01S07"));
        assert_eq!(bytes(conversion), [1]);
        let conversion = decimal_to_fixed(50, 2, SQL_C_BIT).unwrap();
        assert_eq!(conversion.warning, Some("01S07"));
        assert_eq!(bytes(conversion), [0]);
        assert_eq!(
            decimal_to_fixed(200, 2, SQL_C_BIT).unwrap_err().sql_state,
            "22003"
        );

        // A long fraction just below 2 must not round to 2 through f64:
        // 1.9999999999999999 at scale 16 truncates to 1 with 01S07.
        let conversion = decimal_to_fixed(19_999_999_999_999_999, 16, SQL_C_BIT).unwrap();
        assert_eq!(conversion.warning, Some("01S07"));
        assert_eq!(bytes(conversion), [1]);
        assert_eq!(
            decimal_to_fixed(20_000_000_000_000_000, 16, SQL_C_BIT)
                .unwrap_err()
                .sql_state,
            "22003"
        );
    }

    #[test]
    fn decimals_to_float_check_the_float_range() {
        assert_eq!(
            bytes(decimal_to_fixed(45, 1, SQL_C_FLOAT).unwrap()),
            4.5_f32.to_le_bytes()
        );
    }

    #[test]
    fn doubles_truncate_toward_zero_with_fractional_warning() {
        let conversion = double_to_fixed(4.5, SQL_C_SLONG).unwrap();
        assert_eq!(conversion.warning, Some("01S07"));
        assert_eq!(bytes(conversion), 4_i32.to_le_bytes());

        let conversion = double_to_fixed(-4.5, SQL_C_SLONG).unwrap();
        assert_eq!(conversion.warning, Some("01S07"));
        assert_eq!(bytes(conversion), (-4_i32).to_le_bytes());

        let conversion = double_to_fixed(4.0, SQL_C_SLONG).unwrap();
        assert_eq!(conversion.warning, None);
        assert_eq!(bytes(conversion), 4_i32.to_le_bytes());
    }

    #[test]
    fn doubles_out_of_integer_range_are_out_of_range() {
        for (value, target) in [
            (1.0e20, SQL_C_SLONG),
            (-1.0, SQL_C_UTINYINT),
            (128.0, SQL_C_STINYINT),
            (2.0e19, SQL_C_UBIGINT),
            (f64::MAX, SQL_C_SBIGINT),
        ] {
            assert_eq!(
                double_to_fixed(value, target).unwrap_err().sql_state,
                "22003",
                "{value} -> {target}"
            );
        }
    }

    #[test]
    fn doubles_to_float_check_the_float_range() {
        assert_eq!(
            bytes(double_to_fixed(4.5, SQL_C_FLOAT).unwrap()),
            4.5_f32.to_le_bytes()
        );
        assert_eq!(
            bytes(double_to_fixed(4.5, SQL_C_DOUBLE).unwrap()),
            4.5_f64.to_le_bytes()
        );
        assert_eq!(
            double_to_fixed(f64::MAX, SQL_C_FLOAT)
                .unwrap_err()
                .sql_state,
            "22003"
        );
    }

    #[test]
    fn doubles_convert_to_bit() {
        assert_eq!(bytes(double_to_fixed(0.0, SQL_C_BIT).unwrap()), [0]);
        assert_eq!(bytes(double_to_fixed(1.0, SQL_C_BIT).unwrap()), [1]);
        let conversion = double_to_fixed(1.5, SQL_C_BIT).unwrap();
        assert_eq!(conversion.warning, Some("01S07"));
        assert_eq!(bytes(conversion), [1]);
        assert_eq!(
            double_to_fixed(2.0, SQL_C_BIT).unwrap_err().sql_state,
            "22003"
        );
        assert_eq!(
            double_to_fixed(-0.5, SQL_C_BIT).unwrap_err().sql_state,
            "22003"
        );
    }

    #[test]
    fn bits_convert_to_the_numeric_family() {
        assert_eq!(bytes(bit_to_fixed(true, SQL_C_SSHORT).unwrap()), [1, 0]);
        assert_eq!(bytes(bit_to_fixed(false, SQL_C_SLONG).unwrap()), [0; 4]);
        assert_eq!(
            bytes(bit_to_fixed(true, SQL_C_FLOAT).unwrap()),
            1.0_f32.to_le_bytes()
        );
        assert_eq!(
            bytes(bit_to_fixed(false, SQL_C_DOUBLE).unwrap()),
            0.0_f64.to_le_bytes()
        );
        assert_eq!(bytes(bit_to_fixed(true, SQL_C_BIT).unwrap()), [1]);
    }

    #[test]
    fn temporal_targets_from_numeric_are_restricted() {
        for target in [93, 91, 92] {
            assert_eq!(integer_to_fixed(1, target).unwrap_err().sql_state, "07006");
            assert_eq!(
                decimal_to_fixed(1, 0, target).unwrap_err().sql_state,
                "07006"
            );
            assert_eq!(double_to_fixed(1.0, target).unwrap_err().sql_state, "07006");
            assert_eq!(bit_to_fixed(true, target).unwrap_err().sql_state, "07006");
        }
    }

    #[test]
    fn character_numeric_text_parses_to_each_target() {
        assert_eq!(
            bytes(text_to_fixed("1234.56", SQL_C_DOUBLE).unwrap()),
            1234.56_f64.to_le_bytes()
        );
        let conversion = text_to_fixed("1234.56", SQL_C_SLONG).unwrap();
        assert_eq!(conversion.warning, Some("01S07"));
        assert_eq!(bytes(conversion), 1234_i32.to_le_bytes());
        assert_eq!(
            text_to_fixed("1234.56", SQL_C_STINYINT)
                .unwrap_err()
                .sql_state,
            "22003"
        );
        assert_eq!(
            text_to_fixed("12x", SQL_C_SLONG).unwrap_err().sql_state,
            "22018"
        );
        assert_eq!(
            text_to_fixed("", SQL_C_SLONG).unwrap_err().sql_state,
            "22018"
        );
    }

    #[test]
    fn character_numeric_text_handles_signs_and_exponents() {
        assert_eq!(
            bytes(text_to_fixed(" -42 ", SQL_C_SLONG).unwrap()),
            (-42_i32).to_le_bytes()
        );
        assert_eq!(
            bytes(text_to_fixed("1.5e2", SQL_C_SLONG).unwrap()),
            150_i32.to_le_bytes()
        );
        assert_eq!(
            bytes(text_to_fixed("1e3", SQL_C_DOUBLE).unwrap()),
            1000.0_f64.to_le_bytes()
        );
    }

    #[test]
    fn decimal_to_numeric_struct_matches_the_capture() {
        let conversion = to_numeric_struct(&SqlValue::Decimal {
            unscaled: 500_000,
            scale: 2,
        })
        .unwrap();
        assert_eq!(conversion.warning, None);
        let encoded = bytes(conversion);
        assert_eq!(encoded.len(), 19);
        assert_eq!(encoded[1], 0);
        assert_eq!(encoded[2], 1);
        assert_eq!(
            encoded[3..].to_vec(),
            vec![0x88, 0x13, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]
        );

        let conversion = to_numeric_struct(&SqlValue::Decimal {
            unscaled: 250_050,
            scale: 2,
        })
        .unwrap();
        assert_eq!(conversion.warning, Some("01S07"));
        let encoded = bytes(conversion);
        assert_eq!(
            encoded[3..].to_vec(),
            vec![0xc4, 0x09, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]
        );
    }

    #[test]
    fn numeric_struct_carries_the_sign() {
        let encoded = bytes(to_numeric_struct(&SqlValue::Integer(-7)).unwrap());
        assert_eq!(encoded[2], 0);
        assert_eq!(encoded[3], 7);
        let encoded = bytes(to_numeric_struct(&SqlValue::Bit(true)).unwrap());
        assert_eq!(encoded[2], 1);
        assert_eq!(encoded[3], 1);
    }

    #[test]
    fn decimal_38_digit_round_trips_through_text_and_numeric_struct() {
        for unscaled in [
            MAX_NUMERIC_MAGNITUDE as i128,
            -(MAX_NUMERIC_MAGNITUDE as i128),
        ] {
            let value = SqlValue::Decimal { unscaled, scale: 0 };
            let text = crate::odbc::convert::text::render_sql_c_char(&value).unwrap();
            assert_eq!(
                text.trim_start_matches('-'),
                "99999999999999999999999999999999999999"
            );
            assert_eq!(text.trim_start_matches('-').len(), 38);

            let conversion = to_numeric_struct(&value).unwrap();
            assert_eq!(conversion.warning, None);
            let encoded = bytes(conversion);
            assert_eq!(encoded.len(), 19);
            assert_eq!(encoded[0], 38);
            assert_eq!(encoded[1], 0);
            assert_eq!(encoded[2], u8::from(unscaled >= 0));
            assert_eq!(
                encoded[3..19].to_vec(),
                MAX_NUMERIC_MAGNITUDE.to_le_bytes().to_vec()
            );
        }
    }

    #[test]
    fn numeric_struct_rejects_a_magnitude_above_38_digits() {
        // 10^38 is 39 digits and fits i128; it is reachable from a wire decimal.
        let decimal = SqlValue::Decimal {
            unscaled: 100_000_000_000_000_000_000_000_000_000_000_000_000,
            scale: 0,
        };
        let error = to_numeric_struct(&decimal).expect_err("10^38 exceeds the 38-digit field");
        assert_eq!(error.sql_state, "22003");

        // The same bound applies to a large double (2e38 is above 10^38 - 1 but
        // still below u128::MAX).
        let error = to_numeric_struct(&SqlValue::Double(2e38)).expect_err("2e38 exceeds the field");
        assert_eq!(error.sql_state, "22003");
    }

    #[test]
    fn character_text_to_numeric_struct_keeps_full_precision() {
        for (text, magnitude) in [
            ("1234567890123456789", 1_234_567_890_123_456_789_u128),
            ("12345678901234567890", 12_345_678_901_234_567_890_u128),
            (
                "99999999999999999999999999999999999999",
                MAX_NUMERIC_MAGNITUDE,
            ),
            ("0", 0),
        ] {
            let conversion = text_to_fixed(text, SQL_C_NUMERIC).unwrap();
            assert_eq!(conversion.warning, None, "{text}");
            let encoded = bytes(conversion);
            assert_eq!(encoded.len(), 19, "{text}");
            assert_eq!(encoded[0], OUTPUT_PRECISION_DEFAULT, "{text}");
            assert_eq!(encoded[1], 0, "{text}");
            assert_eq!(encoded[2], 1, "{text}");
            assert_eq!(
                encoded[3..19].to_vec(),
                magnitude.to_le_bytes().to_vec(),
                "{text}"
            );
        }

        for (text, sign) in [("1234.56", 1_u8), ("-1234.56", 0_u8)] {
            let conversion = text_to_fixed(text, SQL_C_NUMERIC).unwrap();
            assert_eq!(conversion.warning, Some("01S07"), "{text}");
            let encoded = bytes(conversion);
            assert_eq!(encoded[0], OUTPUT_PRECISION_DEFAULT, "{text}");
            assert_eq!(encoded[1], 0, "{text}");
            assert_eq!(encoded[2], sign, "{text}");
            assert_eq!(
                encoded[3..19].to_vec(),
                1234_u128.to_le_bytes().to_vec(),
                "{text}"
            );
        }

        // The struct path reaches the same character parse.
        let conversion =
            to_numeric_struct(&SqlValue::Text("12345678901234567890".to_owned())).unwrap();
        assert_eq!(conversion.warning, None);
        let encoded = bytes(conversion);
        assert_eq!(encoded[0], OUTPUT_PRECISION_DEFAULT);
        assert_eq!(encoded[2], 1);
        assert_eq!(
            encoded[3..19].to_vec(),
            12_345_678_901_234_567_890_u128.to_le_bytes().to_vec()
        );
    }

    #[test]
    fn character_text_to_numeric_struct_rejects_more_than_38_digits() {
        let error = text_to_fixed("100000000000000000000000000000000000000", SQL_C_NUMERIC)
            .expect_err("10^38 exceeds the 38-digit field");
        assert_eq!(error.sql_state, "22003");

        for text in ["12x", ""] {
            let error = text_to_fixed(text, SQL_C_NUMERIC).expect_err("invalid text");
            assert_eq!(error.sql_state, "22018", "{text}");
        }
    }

    #[test]
    fn conversion_diagnostics_do_not_echo_the_source_text() {
        const SENTINEL: &str = "s3cr3t-value";
        for target in [SQL_C_SLONG, SQL_C_NUMERIC] {
            let error = text_to_fixed(SENTINEL, target).expect_err("invalid character literal");
            assert_eq!(error.sql_state, "22018", "target {target}");
            assert!(
                !error.message.contains(SENTINEL),
                "target {target}: {}",
                error.message
            );
        }

        for (text, target) in [
            ("99999999999999999999", SQL_C_SLONG),
            ("100000000000000000000000000000000000000", SQL_C_NUMERIC),
        ] {
            let error = text_to_fixed(text, target).expect_err("out-of-range character text");
            assert_eq!(error.sql_state, "22003", "text {text}");
            assert!(
                !error.message.contains(text),
                "text {text}: {}",
                error.message
            );
        }
    }

    #[test]
    fn conversion_diagnostics_do_not_echo_the_source_double() {
        let sentinel = 1.0e19_f64.to_string();
        let error = double_to_fixed(1.0e19, SQL_C_SLONG).expect_err("out of integer range");
        assert_eq!(error.sql_state, "22003");
        assert!(!error.message.contains(&sentinel), "{}", error.message);

        let error = double_to_fixed(2.5, SQL_C_BIT).expect_err("out of bit range");
        assert_eq!(error.sql_state, "22003");
        assert!(!error.message.contains("2.5"), "{}", error.message);

        let sentinel = (2.0e38_f64 as u128).to_string();
        let error = to_numeric_struct(&SqlValue::Double(2.0e38)).expect_err("above 38 digits");
        assert_eq!(error.sql_state, "22003");
        assert!(!error.message.contains(&sentinel), "{}", error.message);
    }

    #[test]
    fn conversion_diagnostics_do_not_echo_the_source_integer_or_decimal() {
        for target in [SQL_C_SSHORT, SQL_C_BIT] {
            let error = integer_to_fixed(40_000, target).expect_err("integer out of range");
            assert_eq!(error.sql_state, "22003", "target {target}");
            assert!(
                !error.message.contains("40000"),
                "target {target}: {}",
                error.message
            );
        }

        for target in [SQL_C_STINYINT, SQL_C_BIT] {
            let error = decimal_to_fixed(500_000, 2, target).expect_err("decimal out of range");
            assert_eq!(error.sql_state, "22003", "target {target}");
            assert!(
                !error.message.contains("500000"),
                "target {target}: {}",
                error.message
            );
        }

        let decimal = SqlValue::Decimal {
            unscaled: 100_000_000_000_000_000_000_000_000_000_000_000_000,
            scale: 0,
        };
        let error = to_numeric_struct(&decimal).expect_err("above 38 digits");
        assert_eq!(error.sql_state, "22003");
        assert!(
            !error
                .message
                .contains("100000000000000000000000000000000000000"),
            "{}",
            error.message
        );
    }
}
