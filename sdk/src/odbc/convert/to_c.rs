//! SQL-to-C target dispatch for `SQLGetData`.
//!
//! Target classification precedes conversion: an identifier that is not a
//! known C type is `HY003`, a known-but-deferred target is `HYC00`, and an
//! implemented target with no conversion for the source family is `07006`.
//! Character targets apply the ODBC buffer-length rules here (whole-digit
//! loss for numeric sources is `22003`); the entrypoint owns part-read offsets
//! and the `01004` truncation warning.

use flex_odbc_proto::Column;

use super::ConvertError;
use super::numeric;
use super::temporal;
use super::text::{self, CharacterSource};
use super::types::{
    SQL_C_CHAR, SQL_C_WCHAR, c_type_size, is_character_c_type, is_deferred_c_type, is_known_c_type,
};
use super::value::SqlValue;

/// The C representation a conversion produced.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TargetData {
    /// A fixed-size C target; the bytes are native little-endian.
    Fixed(Vec<u8>),
    /// ANSI character text; the entrypoint encodes it in the active code page.
    Char(String),
    /// Wide character text; the entrypoint encodes UTF-16LE.
    Wchar(String),
}

/// A successful conversion to a C target.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Conversion {
    pub data: TargetData,
    /// A conversion warning (`01S07`) that accompanies `SQL_SUCCESS_WITH_INFO`.
    pub warning: Option<&'static str>,
}

/// Convert a decoded SQL value to the C target the application requested.
///
/// `buffer_length` is the caller's `BufferLength` in bytes. It is ignored for
/// fixed-size targets and used for the numeric-to-character range rules.
pub fn convert(
    value: &SqlValue,
    column: &Column,
    target_type: i16,
    buffer_length: isize,
) -> Result<Conversion, ConvertError> {
    if !is_known_c_type(target_type) {
        return Err(ConvertError::invalid_target(target_type));
    }
    if is_deferred_c_type(target_type) {
        return Err(ConvertError::unsupported(format!(
            "Optional feature not implemented: C type {target_type} is not supported"
        )));
    }

    if is_character_c_type(target_type) {
        return convert_character(value, column, target_type, buffer_length);
    }

    // Every remaining known target is fixed-size; `c_type_size` is the guard
    // that this assumption still holds as targets are added.
    debug_assert!(c_type_size(target_type).is_some());
    convert_fixed(value, target_type)
}

fn convert_fixed(value: &SqlValue, target_type: i16) -> Result<Conversion, ConvertError> {
    match value {
        SqlValue::Null => Err(ConvertError::protocol(
            "a NULL value has no fixed C form".to_owned(),
        )),
        SqlValue::Integer(integer) => numeric::integer_to_fixed(*integer, target_type),
        SqlValue::Decimal { unscaled, scale } => {
            numeric::decimal_to_fixed(*unscaled, *scale, target_type)
        }
        SqlValue::Double(double) => numeric::double_to_fixed(*double, target_type),
        SqlValue::Bit(bit) => numeric::bit_to_fixed(*bit, target_type),
        SqlValue::Timestamp(timestamp) => temporal::timestamp_to_fixed(timestamp, target_type),
        // Character-to-numeric and character-to-temporal conversions are
        // deferred, and binary has no C target in this slice.
        SqlValue::Text(_) | SqlValue::Binary(_) => Err(ConvertError::restricted(format!(
            "Restricted data type attribute violation: C type {target_type} has no \
             conversion from the source SQL type"
        ))),
    }
}

fn convert_character(
    value: &SqlValue,
    column: &Column,
    target_type: i16,
    buffer_length: isize,
) -> Result<Conversion, ConvertError> {
    let (text, source) = text::render_character_text(value, column)?;
    let unit = if target_type == SQL_C_WCHAR { 2 } else { 1 };
    let units = usize::try_from(buffer_length.max(0)).unwrap_or(0) / unit;

    match source {
        CharacterSource::Character => {}
        CharacterSource::Numeric => {
            if text::whole_digit_count(&text) >= units {
                return Err(ConvertError::out_of_range(
                    "Numeric value out of range: the buffer cannot hold the whole part",
                ));
            }
        }
        CharacterSource::Bit => {
            if units <= 1 {
                return Err(ConvertError::out_of_range(
                    "Numeric value out of range: the buffer cannot hold the bit and terminator",
                ));
            }
        }
        CharacterSource::Timestamp => {
            // The whole timestamp form is 19 characters plus the terminator.
            if units < 20 {
                return Err(ConvertError::out_of_range(
                    "Numeric value out of range: the buffer cannot hold the timestamp",
                ));
            }
        }
    }

    let data = if target_type == SQL_C_CHAR {
        TargetData::Char(text)
    } else {
        TargetData::Wchar(text)
    };
    Ok(Conversion {
        data,
        warning: None,
    })
}

#[cfg(test)]
mod tests {
    use flex_odbc_proto::{Column, TimestampValue};

    use super::*;
    use crate::odbc::convert::SqlValue;
    use crate::odbc::convert::types::{
        SQL_C_BINARY, SQL_C_BIT, SQL_C_DEFAULT, SQL_C_DOUBLE, SQL_C_FLOAT, SQL_C_GUID,
        SQL_C_INTERVAL_MINUTE_TO_SECOND, SQL_C_INTERVAL_YEAR, SQL_C_NUMERIC, SQL_C_SLONG,
        SQL_C_TYPE_TIMESTAMP,
    };

    fn column(type_code: i16, decimal_digits: i32) -> Column {
        Column {
            name: "c".to_owned(),
            type_code: i32::from(type_code),
            decimal_digits,
            ..Default::default()
        }
    }

    fn timestamp() -> TimestampValue {
        TimestampValue {
            year: 2023,
            month: 1,
            day: 15,
            hour: 10,
            minute: 30,
            second: 0,
            nanosecond: 0,
        }
    }

    fn text(conversion: Conversion) -> String {
        match conversion.data {
            TargetData::Char(text) | TargetData::Wchar(text) => text,
            other => panic!("expected a character target, got {other:?}"),
        }
    }

    #[test]
    fn unknown_target_is_hy003() {
        let error = convert(&SqlValue::Integer(1), &column(4, 0), 4, 64).unwrap_err();
        assert_eq!(error.sql_state, "HY003");
    }

    #[test]
    fn deferred_targets_are_hyc00() {
        for target in [
            SQL_C_DEFAULT,
            SQL_C_NUMERIC,
            SQL_C_BINARY,
            SQL_C_GUID,
            SQL_C_INTERVAL_YEAR,
            SQL_C_INTERVAL_MINUTE_TO_SECOND,
        ] {
            let error = convert(&SqlValue::Integer(1), &column(4, 0), target, 64).unwrap_err();
            assert_eq!(error.sql_state, "HYC00", "target {target}");
        }
    }

    #[test]
    fn integer_character_forms() {
        assert_eq!(
            text(convert(&SqlValue::Integer(1), &column(4, 0), SQL_C_CHAR, 64).unwrap()),
            "1"
        );
        assert_eq!(
            text(convert(&SqlValue::Integer(1), &column(4, 0), SQL_C_WCHAR, 64).unwrap()),
            "1"
        );
    }

    #[test]
    fn numeric_whole_part_loss_is_22003() {
        for (value, target, buffer) in [
            (SqlValue::Integer(1), SQL_C_CHAR, 0),
            (SqlValue::Integer(1), SQL_C_CHAR, 1),
            (SqlValue::Double(4.5), SQL_C_CHAR, 1),
            (
                SqlValue::Decimal {
                    unscaled: 500_000,
                    scale: 2,
                },
                SQL_C_CHAR,
                1,
            ),
        ] {
            let error = convert(&value, &column(4, 0), target, buffer).unwrap_err();
            assert_eq!(error.sql_state, "22003", "{value:?} buffer {buffer}");
        }
    }

    #[test]
    fn numeric_character_truncation_is_left_to_the_entrypoint() {
        let conversion = convert(&SqlValue::Double(4.5), &column(6, 0), SQL_C_CHAR, 2).unwrap();
        assert_eq!(text(conversion), "4.5");
    }

    #[test]
    fn bit_character_needs_two_units() {
        assert_eq!(
            text(convert(&SqlValue::Bit(true), &column(-7, 0), SQL_C_CHAR, 2).unwrap()),
            "1"
        );
        assert_eq!(
            convert(&SqlValue::Bit(true), &column(-7, 0), SQL_C_CHAR, 1)
                .unwrap_err()
                .sql_state,
            "22003"
        );
        assert_eq!(
            text(convert(&SqlValue::Bit(false), &column(-7, 0), SQL_C_WCHAR, 4).unwrap()),
            "0"
        );
        assert_eq!(
            convert(&SqlValue::Bit(false), &column(-7, 0), SQL_C_WCHAR, 2)
                .unwrap_err()
                .sql_state,
            "22003"
        );
    }

    #[test]
    fn timestamp_character_uses_the_column_scale() {
        let value = SqlValue::Timestamp(timestamp());
        assert_eq!(
            text(convert(&value, &column(93, 3), SQL_C_CHAR, 64).unwrap()),
            "2023-01-15 10:30:00.000"
        );
        assert_eq!(
            text(convert(&value, &column(93, 0), SQL_C_CHAR, 64).unwrap()),
            "2023-01-15 10:30:00"
        );
        assert_eq!(
            text(convert(&value, &column(93, 6), SQL_C_CHAR, 64).unwrap()),
            "2023-01-15 10:30:00.000000"
        );
    }

    #[test]
    fn timestamp_character_buffer_below_the_whole_form_is_22003() {
        let value = SqlValue::Timestamp(timestamp());
        for buffer in [0, 1, 19] {
            assert_eq!(
                convert(&value, &column(93, 3), SQL_C_CHAR, buffer)
                    .unwrap_err()
                    .sql_state,
                "22003",
                "buffer {buffer}"
            );
        }
        // 40 bytes is 20 SQLWCHAR units: the 19-character form plus the
        // two-byte terminator.
        assert!(
            convert(&value, &column(93, 3), SQL_C_WCHAR, 40).is_ok(),
            "20 wide units should hold the whole form"
        );
        assert_eq!(
            convert(&value, &column(93, 3), SQL_C_WCHAR, 38)
                .unwrap_err()
                .sql_state,
            "22003"
        );
    }

    #[test]
    fn character_source_converts_to_character_only() {
        let value = SqlValue::Text("US".to_owned());
        assert_eq!(
            text(convert(&value, &column(12, 0), SQL_C_WCHAR, 64).unwrap()),
            "US"
        );
        for target in [SQL_C_SLONG, SQL_C_DOUBLE, SQL_C_TYPE_TIMESTAMP] {
            assert_eq!(
                convert(&value, &column(12, 0), target, 64)
                    .unwrap_err()
                    .sql_state,
                "07006",
                "target {target}"
            );
        }
    }

    #[test]
    fn timestamp_to_numeric_is_07006() {
        let value = SqlValue::Timestamp(timestamp());
        for target in [SQL_C_SLONG, SQL_C_DOUBLE, SQL_C_FLOAT, SQL_C_BIT] {
            assert_eq!(
                convert(&value, &column(93, 3), target, 0)
                    .unwrap_err()
                    .sql_state,
                "07006",
                "target {target}"
            );
        }
    }

    #[test]
    fn binary_has_no_conversion_in_this_slice() {
        for target in [SQL_C_CHAR, SQL_C_SLONG] {
            assert_eq!(
                convert(&SqlValue::Binary(vec![1]), &column(-3, 0), target, 64)
                    .unwrap_err()
                    .sql_state,
                "07006"
            );
        }
    }
}
