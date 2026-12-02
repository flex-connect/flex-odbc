//! SQL numeric (integer, exact decimal, approximate, bit) to C numeric
//! conversions.
//!
//! Fixed-size C targets ignore `BufferLength`; each successful conversion
//! writes exactly the C type's size and reports it as the indicator. Range
//! loss is `22003`, a discarded fractional part is `01S07`, and a target with
//! no numeric conversion is `07006`.

use super::types::{
    SQL_C_BIT, SQL_C_DOUBLE, SQL_C_FLOAT, SQL_C_SBIGINT, SQL_C_SLONG, SQL_C_SSHORT, SQL_C_STINYINT,
    SQL_C_UBIGINT, SQL_C_ULONG, SQL_C_USHORT, SQL_C_UTINYINT,
};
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
fn write_integer(target: i16, value: i128) -> Vec<u8> {
    match target {
        SQL_C_STINYINT => (value as i8).to_le_bytes().to_vec(),
        SQL_C_UTINYINT => (value as u8).to_le_bytes().to_vec(),
        SQL_C_SSHORT => (value as i16).to_le_bytes().to_vec(),
        SQL_C_USHORT => (value as u16).to_le_bytes().to_vec(),
        SQL_C_SLONG => (value as i32).to_le_bytes().to_vec(),
        SQL_C_ULONG => (value as u32).to_le_bytes().to_vec(),
        SQL_C_SBIGINT => (value as i64).to_le_bytes().to_vec(),
        SQL_C_UBIGINT => (value as u64).to_le_bytes().to_vec(),
        _ => unreachable!("write_integer called for a non-integer target"),
    }
}

fn fixed(bytes: Vec<u8>, warning: Option<&'static str>) -> Conversion {
    Conversion {
        data: TargetData::Fixed(bytes),
        warning,
    }
}

/// Check an integer-sized value against a fixed integer target.
fn integer_target(target: i16, value: i128, warning: Option<&'static str>) -> Conversion {
    match integer_range(target) {
        Some((min, max)) if value >= min && value <= max => {
            fixed(write_integer(target, value), warning)
        }
        Some(_) => unreachable!("integer_target is only called for in-range values"),
        None => unreachable!("integer_target is only called for integer targets"),
    }
}

fn range_error(value: impl std::fmt::Display) -> ConvertError {
    ConvertError::out_of_range(format!("Numeric value out of range: {value}"))
}

/// Convert an integer SQL value.
pub fn integer_to_fixed(value: i64, target: i16) -> Result<Conversion, ConvertError> {
    if let Some((min, max)) = integer_range(target) {
        let value = i128::from(value);
        if value < min || value > max {
            return Err(range_error(value));
        }
        return Ok(integer_target(target, value, None));
    }
    match target {
        SQL_C_FLOAT => Ok(fixed((value as f32).to_le_bytes().to_vec(), None)),
        SQL_C_DOUBLE => Ok(fixed((value as f64).to_le_bytes().to_vec(), None)),
        SQL_C_BIT => match value {
            0 => Ok(fixed(vec![0], None)),
            1 => Ok(fixed(vec![1], None)),
            other => Err(range_error(other)),
        },
        _ => Err(ConvertError::restricted(format!(
            "SQL_C_BIT conversion from a SQL integer to C type {target} is not defined"
        ))),
    }
}

/// Convert an exact decimal (`unscaled * 10^-scale`).
pub fn decimal_to_fixed(
    unscaled: i64,
    scale: i32,
    target: i16,
) -> Result<Conversion, ConvertError> {
    let divisor = 10_i128.pow(scale as u32);
    let value = i128::from(unscaled);
    // Rust's integer division truncates toward zero, which is the ODBC rule.
    let whole = value / divisor;
    let fraction = value % divisor;
    let warning = (fraction != 0).then_some(SQL_STATE_FRACTIONAL_TRUNCATION);

    if let Some((min, max)) = integer_range(target) {
        if whole < min || whole > max {
            return Err(range_error(format!("{unscaled}e-{scale}")));
        }
        return Ok(integer_target(target, whole, warning));
    }

    let as_f64 = decimals_as_f64(unscaled, scale);
    match target {
        SQL_C_FLOAT => {
            let as_f32 = as_f64 as f32;
            if !as_f32.is_finite() {
                return Err(range_error(format!("{unscaled}e-{scale}")));
            }
            Ok(fixed(as_f32.to_le_bytes().to_vec(), None))
        }
        SQL_C_DOUBLE => Ok(fixed(as_f64.to_le_bytes().to_vec(), None)),
        SQL_C_BIT => decimal_to_bit(unscaled, scale),
        _ => Err(ConvertError::restricted(format!(
            "SQL_C_BIT conversion from a SQL decimal to C type {target} is not defined"
        ))),
    }
}

fn decimals_as_f64(unscaled: i64, scale: i32) -> f64 {
    (unscaled as f64) / 10_f64.powi(scale)
}

/// Convert an approximate-numeric SQL value.
pub fn double_to_fixed(value: f64, target: i16) -> Result<Conversion, ConvertError> {
    if let Some((min, max)) = integer_range(target) {
        let truncated = value.trunc();
        // `as i128` saturates, so an out-of-i128 value still fails the range
        // check below rather than wrapping.
        let as_i128 = truncated as i128;
        if as_i128 < min || as_i128 > max {
            return Err(range_error(value));
        }
        let warning = (truncated != value).then_some(SQL_STATE_FRACTIONAL_TRUNCATION);
        return Ok(integer_target(target, as_i128, warning));
    }
    match target {
        SQL_C_FLOAT => {
            let as_f32 = value as f32;
            if !as_f32.is_finite() {
                return Err(range_error(value));
            }
            Ok(fixed(as_f32.to_le_bytes().to_vec(), None))
        }
        SQL_C_DOUBLE => Ok(fixed(value.to_le_bytes().to_vec(), None)),
        SQL_C_BIT => bit_from_number(value),
        _ => Err(ConvertError::restricted(format!(
            "SQL_C_BIT conversion from a SQL approximate number to C type {target} is not defined"
        ))),
    }
}

/// Convert a SQL bit value (`0`/`1`).
pub fn bit_to_fixed(bit: bool, target: i16) -> Result<Conversion, ConvertError> {
    let value: i128 = if bit { 1 } else { 0 };
    if integer_range(target).is_some() {
        return Ok(integer_target(target, value, None));
    }
    match target {
        SQL_C_FLOAT => Ok(fixed(
            (if bit { 1.0_f32 } else { 0.0 }).to_le_bytes().to_vec(),
            None,
        )),
        SQL_C_DOUBLE => Ok(fixed(
            (if bit { 1.0_f64 } else { 0.0 }).to_le_bytes().to_vec(),
            None,
        )),
        SQL_C_BIT => Ok(fixed(vec![u8::from(bit)], None)),
        _ => Err(ConvertError::restricted(format!(
            "SQL_C_BIT conversion from a SQL bit to C type {target} is not defined"
        ))),
    }
}

/// SQL numeric to `SQL_C_BIT`: `0`/`1` are exact, a value strictly between
/// them truncates with `01S07`, and a negative value or one at least 2 is out
/// of range.
/// SQL exact numeric to `SQL_C_BIT`, compared exactly rather than through
/// `f64` so a value just below 2 does not round to 2.
fn decimal_to_bit(unscaled: i64, scale: i32) -> Result<Conversion, ConvertError> {
    let divisor = 10_i128.pow(scale as u32);
    let value = i128::from(unscaled);
    if value < 0 {
        return Err(range_error(format!("{unscaled}e-{scale}")));
    }
    if value == 0 {
        return Ok(fixed(vec![0], None));
    }
    if value == divisor {
        return Ok(fixed(vec![1], None));
    }
    if value < divisor.saturating_mul(2) {
        // 0 < value < 2 and value != 1: truncate toward zero with 01S07.
        let truncated = u8::from(value >= divisor);
        return Ok(fixed(
            vec![truncated],
            Some(SQL_STATE_FRACTIONAL_TRUNCATION),
        ));
    }
    Err(range_error(format!("{unscaled}e-{scale}")))
}

fn bit_from_number(value: f64) -> Result<Conversion, ConvertError> {
    if !(0.0..2.0).contains(&value) {
        return Err(range_error(value));
    }
    if value == 1.0 {
        return Ok(fixed(vec![1], None));
    }
    if value == 0.0 {
        return Ok(fixed(vec![0], None));
    }
    let truncated = value.trunc() as u8;
    Ok(fixed(
        vec![truncated],
        Some(SQL_STATE_FRACTIONAL_TRUNCATION),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::odbc::convert::TargetData;

    fn bytes(conversion: Conversion) -> Vec<u8> {
        match conversion.data {
            TargetData::Fixed(bytes) => bytes,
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
}
