//! SQL character interval literals to the C `SQL_INTERVAL_STRUCT`.
//!
//! `SQL_INTERVAL_STRUCT` is 28 bytes: a 4-byte interval type, a 2-byte sign,
//! two bytes of padding, and a 20-byte union of the leading and trailing
//! fields. The driver writes the fields at fixed semantic slots (year/day,
//! month/hour, minute, second, fraction), which is the layout the SQL Server
//! capture records for every target.
//!
//! A character source must be an ODBC interval literal (`INTERVAL '<value>'
//! <qualifier>`) whose qualifier names the same interval type as the C target.
//! The default leading precision is 2, so a three-digit leading field does not
//! fit; an unparsable or mismatched literal is `22018`.
//!
//! Interval conversions are character-only. An exact numeric source to a
//! single-field interval C target is declined by policy (`HYC00`, no output);
//! to a multi-field target it is `07006`, because the SQL to C: Numeric table
//! defines no successful outcome for the pair and the reference defines no
//! field decomposition. An approximate, bit, timestamp, or binary source is
//! likewise `07006`.

use super::types::{
    SQL_C_INTERVAL_DAY, SQL_C_INTERVAL_DAY_TO_HOUR, SQL_C_INTERVAL_DAY_TO_MINUTE,
    SQL_C_INTERVAL_DAY_TO_SECOND, SQL_C_INTERVAL_HOUR, SQL_C_INTERVAL_HOUR_TO_MINUTE,
    SQL_C_INTERVAL_HOUR_TO_SECOND, SQL_C_INTERVAL_MINUTE, SQL_C_INTERVAL_MINUTE_TO_SECOND,
    SQL_C_INTERVAL_MONTH, SQL_C_INTERVAL_SECOND, SQL_C_INTERVAL_YEAR, SQL_C_INTERVAL_YEAR_TO_MONTH,
};
use super::{Conversion, ConvertError, TargetData};

/// The interval type codes the C structure and the ODBC literal qualifier use.
const YEAR: u32 = 1;
const MONTH: u32 = 2;
const DAY: u32 = 3;
const HOUR: u32 = 4;
const MINUTE: u32 = 5;
const SECOND: u32 = 6;
const YEAR_TO_MONTH: u32 = 7;
const DAY_TO_HOUR: u32 = 8;
const DAY_TO_MINUTE: u32 = 9;
const DAY_TO_SECOND: u32 = 10;
const HOUR_TO_MINUTE: u32 = 11;
const HOUR_TO_SECOND: u32 = 12;
const MINUTE_TO_SECOND: u32 = 13;

/// One parsed interval literal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IntervalValue {
    pub type_code: u32,
    /// 0 positive, 1 negative.
    pub sign: i16,
    /// The union's five semantic slots: year/day, month/hour, minute, second,
    /// and nanoseconds.
    slots: [u32; 5],
}

impl IntervalValue {
    /// The 28-byte `SQL_INTERVAL_STRUCT` at the capture's fixed field slots.
    pub fn to_struct(self) -> Vec<u8> {
        let mut bytes = vec![0_u8; 28];
        bytes[0..4].copy_from_slice(&self.type_code.to_le_bytes());
        bytes[4..6].copy_from_slice(&self.sign.to_le_bytes());
        for (index, value) in self.slots.iter().enumerate() {
            let offset = 8 + index * 4;
            bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
        }
        bytes
    }
}

/// The interval type code a C interval target names.
pub fn interval_type(target: i16) -> Option<u32> {
    match target {
        SQL_C_INTERVAL_YEAR => Some(YEAR),
        SQL_C_INTERVAL_MONTH => Some(MONTH),
        SQL_C_INTERVAL_DAY => Some(DAY),
        SQL_C_INTERVAL_HOUR => Some(HOUR),
        SQL_C_INTERVAL_MINUTE => Some(MINUTE),
        SQL_C_INTERVAL_SECOND => Some(SECOND),
        SQL_C_INTERVAL_YEAR_TO_MONTH => Some(YEAR_TO_MONTH),
        SQL_C_INTERVAL_DAY_TO_HOUR => Some(DAY_TO_HOUR),
        SQL_C_INTERVAL_DAY_TO_MINUTE => Some(DAY_TO_MINUTE),
        SQL_C_INTERVAL_DAY_TO_SECOND => Some(DAY_TO_SECOND),
        SQL_C_INTERVAL_HOUR_TO_MINUTE => Some(HOUR_TO_MINUTE),
        SQL_C_INTERVAL_HOUR_TO_SECOND => Some(HOUR_TO_SECOND),
        SQL_C_INTERVAL_MINUTE_TO_SECOND => Some(MINUTE_TO_SECOND),
        _ => None,
    }
}

/// Whether a C interval target names a single field rather than a field range.
pub fn is_single_field_target(target: i16) -> bool {
    matches!(
        interval_type(target),
        Some(YEAR | MONTH | DAY | HOUR | MINUTE | SECOND)
    )
}

/// Convert an interval literal to the matching C interval structure.
pub fn text_to_fixed(text: &str, target: i16) -> Result<Conversion, ConvertError> {
    let Some(expected) = interval_type(target) else {
        return Err(invalid());
    };
    let parsed = parse(text).ok_or_else(invalid)?;
    if parsed.type_code != expected {
        return Err(invalid());
    }
    Ok(Conversion {
        data: TargetData::Fixed(parsed.to_struct()),
        warning: None,
        length_independent: false,
    })
}

fn invalid() -> ConvertError {
    ConvertError::invalid_character(
        "Invalid character value for cast specification: not a valid interval literal",
    )
}

/// Parse `INTERVAL '<value>' <qualifier>`.
fn parse(text: &str) -> Option<IntervalValue> {
    let rest = text.trim_start();
    let rest = rest
        .strip_prefix("INTERVAL")
        .or_else(|| rest.strip_prefix("interval"))?;
    let rest = rest.trim_start();
    let rest = rest.strip_prefix('\'')?;
    let end = rest.find('\'')?;
    let value = &rest[..end];
    let qualifier = rest[end + 1..].trim();

    let type_code = qualifier_type(qualifier)?;
    let (sign, value) = match value.strip_prefix('-') {
        Some(rest) => (1, rest),
        None => (0, value.strip_prefix('+').unwrap_or(value)),
    };
    let mut interval = IntervalValue {
        type_code,
        sign,
        slots: [0; 5],
    };
    parse_value(value, type_code, &mut interval)?;
    Some(interval)
}

/// Map the literal qualifier (without the `(precision)`) to an interval type.
fn qualifier_type(qualifier: &str) -> Option<u32> {
    let qualifier = strip_seconds_precision(qualifier);
    match qualifier {
        "YEAR" => Some(YEAR),
        "MONTH" => Some(MONTH),
        "DAY" => Some(DAY),
        "HOUR" => Some(HOUR),
        "MINUTE" => Some(MINUTE),
        "SECOND" => Some(SECOND),
        "YEAR TO MONTH" => Some(YEAR_TO_MONTH),
        "DAY TO HOUR" => Some(DAY_TO_HOUR),
        "DAY TO MINUTE" => Some(DAY_TO_MINUTE),
        "DAY TO SECOND" => Some(DAY_TO_SECOND),
        "HOUR TO MINUTE" => Some(HOUR_TO_MINUTE),
        "HOUR TO SECOND" => Some(HOUR_TO_SECOND),
        "MINUTE TO SECOND" => Some(MINUTE_TO_SECOND),
        _ => None,
    }
}

/// Remove a trailing `(n)` seconds precision, which does not change parsing.
fn strip_seconds_precision(qualifier: &str) -> &str {
    if let Some(open) = qualifier.find('(') {
        let precision = &qualifier[open + 1..];
        if let Some(digits) = precision.strip_suffix(')')
            && !digits.is_empty()
            && digits.bytes().all(|byte| byte.is_ascii_digit())
        {
            return qualifier[..open].trim_end();
        }
    }
    qualifier
}

fn parse_value(value: &str, type_code: u32, interval: &mut IntervalValue) -> Option<()> {
    match type_code {
        YEAR => interval.slots[0] = parse_field(value)?,
        MONTH => interval.slots[1] = parse_field(value)?,
        DAY => interval.slots[0] = parse_field(value)?,
        HOUR => interval.slots[1] = parse_field(value)?,
        MINUTE => interval.slots[2] = parse_field(value)?,
        SECOND => parse_second(value, interval)?,
        YEAR_TO_MONTH => {
            let (year, month) = value.split_once('-')?;
            interval.slots[0] = parse_field(year)?;
            interval.slots[1] = parse_field(month)?;
        }
        DAY_TO_HOUR => {
            let (day, hour) = value.split_once(' ')?;
            interval.slots[0] = parse_field(day)?;
            interval.slots[1] = parse_field(hour)?;
        }
        DAY_TO_MINUTE => {
            let (day, time) = value.split_once(' ')?;
            interval.slots[0] = parse_field(day)?;
            let (hour, minute) = time.split_once(':')?;
            interval.slots[1] = parse_field(hour)?;
            interval.slots[2] = parse_field(minute)?;
        }
        DAY_TO_SECOND => {
            let (day, time) = value.split_once(' ')?;
            interval.slots[0] = parse_field(day)?;
            parse_time(time, interval)?;
        }
        HOUR_TO_MINUTE => {
            let (hour, minute) = value.split_once(':')?;
            interval.slots[1] = parse_field(hour)?;
            interval.slots[2] = parse_field(minute)?;
        }
        HOUR_TO_SECOND => parse_time(value, interval)?,
        MINUTE_TO_SECOND => {
            let (minute, second) = value.split_once(':')?;
            interval.slots[2] = parse_field(minute)?;
            parse_second(second, interval)?;
        }
        _ => return None,
    }
    Some(())
}

fn parse_time(value: &str, interval: &mut IntervalValue) -> Option<()> {
    let mut parts = value.split(':');
    let hour = parts.next()?;
    let minute = parts.next()?;
    let second = parts.next()?;
    if parts.next().is_some() {
        return None;
    }
    interval.slots[1] = parse_field(hour)?;
    interval.slots[2] = parse_field(minute)?;
    parse_second(second, interval)
}

fn parse_second(value: &str, interval: &mut IntervalValue) -> Option<()> {
    let (second, fraction) = match value.split_once('.') {
        Some((second, fraction)) => (second, Some(fraction)),
        None => (value, None),
    };
    interval.slots[3] = parse_field(second)?;
    if let Some(fraction) = fraction {
        if fraction.is_empty()
            || fraction.len() > 9
            || !fraction.bytes().all(|b| b.is_ascii_digit())
        {
            return None;
        }
        let padded = format!("{fraction:0<9}");
        interval.slots[4] = padded.parse().ok()?;
    }
    Some(())
}

/// A two-digit leading-precision field: all ASCII digits and at most 99.
fn parse_field(value: &str) -> Option<u32> {
    if value.is_empty() || !value.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let parsed: u32 = value.parse().ok()?;
    (parsed <= 99).then_some(parsed)
}

#[cfg(test)]
mod tests {
    use flex_odbc_proto::{
        Cell, Column, Page, Result as ResultMeta, Row, TimestampValue, Value, value,
    };

    use super::*;
    use crate::odbc::convert::SqlValue;
    use crate::odbc::convert::to_c::convert;
    use crate::odbc::convert::types::SQL_INTEGER;
    use crate::odbc::diag::DiagSink;
    use crate::odbc::result_set::{CursorStep, ResultSet};
    use crate::odbc::{SQL_ERROR, SQL_NULL_DATA, SQL_SUCCESS, SQLLEN, SQLPOINTER};

    fn bytes(target: i16, text: &str) -> Vec<u8> {
        match text_to_fixed(text, target).unwrap().data {
            TargetData::Fixed(bytes) => bytes,
            other => panic!("expected a fixed target, got {other:?}"),
        }
    }

    #[test]
    fn every_capture_struct_matches() {
        let cases = [
            (
                SQL_C_INTERVAL_YEAR,
                "INTERVAL '63' YEAR",
                "01000000000000003f00000000000000000000000000000000000000",
            ),
            (
                SQL_C_INTERVAL_MONTH,
                "INTERVAL '11' MONTH",
                "0200000000000000000000000b000000000000000000000000000000",
            ),
            (
                SQL_C_INTERVAL_DAY,
                "INTERVAL '63' DAY",
                "03000000000000003f00000000000000000000000000000000000000",
            ),
            (
                SQL_C_INTERVAL_HOUR,
                "INTERVAL '12' HOUR",
                "0400000000000000000000000c000000000000000000000000000000",
            ),
            (
                SQL_C_INTERVAL_MINUTE,
                "INTERVAL '39' MINUTE",
                "05000000000000000000000000000000270000000000000000000000",
            ),
            (
                SQL_C_INTERVAL_SECOND,
                "INTERVAL '59.163' SECOND(3)",
                "06000000000000000000000000000000000000003b000000c02eb709",
            ),
            (
                SQL_C_INTERVAL_YEAR_TO_MONTH,
                "INTERVAL '63-11' YEAR TO MONTH",
                "07000000000000003f0000000b000000000000000000000000000000",
            ),
            (
                SQL_C_INTERVAL_DAY_TO_HOUR,
                "INTERVAL '63 12' DAY TO HOUR",
                "08000000000000003f0000000c000000000000000000000000000000",
            ),
            (
                SQL_C_INTERVAL_DAY_TO_MINUTE,
                "INTERVAL '63 12:39' DAY TO MINUTE",
                "09000000000000003f0000000c000000270000000000000000000000",
            ),
            (
                SQL_C_INTERVAL_DAY_TO_SECOND,
                "INTERVAL '63 12:39:59.163' DAY TO SECOND(3)",
                "0a000000000000003f0000000c000000270000003b000000c02eb709",
            ),
            (
                SQL_C_INTERVAL_HOUR_TO_MINUTE,
                "INTERVAL '12:39' HOUR TO MINUTE",
                "0b00000000000000000000000c000000270000000000000000000000",
            ),
            (
                SQL_C_INTERVAL_HOUR_TO_SECOND,
                "INTERVAL '12:39:59.163' HOUR TO SECOND(3)",
                "0c00000000000000000000000c000000270000003b000000c02eb709",
            ),
            (
                SQL_C_INTERVAL_MINUTE_TO_SECOND,
                "INTERVAL '39:59.163' MINUTE TO SECOND(3)",
                "0d000000000000000000000000000000270000003b000000c02eb709",
            ),
        ];
        for (target, text, expected) in cases {
            let actual = bytes(target, text);
            let actual: Vec<String> = actual.iter().map(|byte| format!("{byte:02x}")).collect();
            assert_eq!(actual.concat(), expected, "{text}");
        }
    }

    #[test]
    fn a_three_digit_leading_field_is_invalid() {
        let error = text_to_fixed("INTERVAL '163' YEAR", SQL_C_INTERVAL_YEAR).unwrap_err();
        assert_eq!(error.sql_state, "22018");
    }

    #[test]
    fn unparsable_text_and_a_mismatched_qualifier_are_invalid() {
        assert_eq!(
            text_to_fixed("INTERVAL 'abc' YEAR", SQL_C_INTERVAL_YEAR)
                .unwrap_err()
                .sql_state,
            "22018"
        );
        assert_eq!(
            text_to_fixed("INTERVAL '11' MONTH", SQL_C_INTERVAL_YEAR)
                .unwrap_err()
                .sql_state,
            "22018"
        );
        assert_eq!(
            text_to_fixed("not an interval", SQL_C_INTERVAL_YEAR)
                .unwrap_err()
                .sql_state,
            "22018"
        );
    }

    #[test]
    fn conversion_diagnostics_do_not_echo_the_source_interval() {
        const SENTINEL: &str = "s3cr3t-value";
        let error = text_to_fixed(SENTINEL, SQL_C_INTERVAL_YEAR).expect_err("unparsable literal");
        assert_eq!(error.sql_state, "22018");
        assert!(!error.message.contains(SENTINEL), "{}", error.message);

        let mismatched = "INTERVAL '11' MONTH";
        let error =
            text_to_fixed(mismatched, SQL_C_INTERVAL_YEAR).expect_err("mismatched qualifier");
        assert_eq!(error.sql_state, "22018");
        assert!(!error.message.contains(mismatched), "{}", error.message);

        let unknown = "INTERVAL '63' YEAR";
        let error = text_to_fixed(unknown, 0).expect_err("unknown target");
        assert_eq!(error.sql_state, "22018");
        assert!(!error.message.contains(unknown), "{}", error.message);
    }

    #[test]
    fn a_negative_interval_sets_the_sign() {
        let parsed = parse("INTERVAL '-63' YEAR").unwrap();
        assert_eq!(parsed.sign, 1);
        assert_eq!(parsed.slots[0], 63);
    }

    fn hex(bytes: &[u8]) -> String {
        bytes.iter().map(|byte| format!("{byte:02x}")).collect()
    }

    fn conversion_error(value: &SqlValue, target: i16) -> ConvertError {
        convert(value, &Column::default(), target, 0).unwrap_err()
    }

    const SINGLE_FIELD_TARGETS: [i16; 6] = [
        SQL_C_INTERVAL_YEAR,
        SQL_C_INTERVAL_MONTH,
        SQL_C_INTERVAL_DAY,
        SQL_C_INTERVAL_HOUR,
        SQL_C_INTERVAL_MINUTE,
        SQL_C_INTERVAL_SECOND,
    ];

    const MULTI_FIELD_TARGETS: [i16; 7] = [
        SQL_C_INTERVAL_YEAR_TO_MONTH,
        SQL_C_INTERVAL_DAY_TO_HOUR,
        SQL_C_INTERVAL_DAY_TO_MINUTE,
        SQL_C_INTERVAL_DAY_TO_SECOND,
        SQL_C_INTERVAL_HOUR_TO_MINUTE,
        SQL_C_INTERVAL_HOUR_TO_SECOND,
        SQL_C_INTERVAL_MINUTE_TO_SECOND,
    ];

    #[test]
    fn numeric_to_interval_single_field_targets_are_hyc00() {
        let values = [SqlValue::Integer(63), SqlValue::Integer(100)];
        for target in SINGLE_FIELD_TARGETS {
            for value in &values {
                let error = conversion_error(value, target);
                assert_eq!(error.sql_state, "HYC00", "{value:?} -> {target}");
            }
        }
    }

    #[test]
    fn numeric_to_interval_decimal_values_are_hyc00() {
        let values = [
            SqlValue::Decimal {
                unscaled: 6_300,
                scale: 2,
            },
            SqlValue::Decimal {
                unscaled: 9_999,
                scale: 2,
            },
            SqlValue::Decimal {
                unscaled: 10_000,
                scale: 2,
            },
            SqlValue::Decimal {
                unscaled: 123_456,
                scale: 2,
            },
            SqlValue::Decimal {
                unscaled: 12_345_678,
                scale: 7,
            },
            SqlValue::Decimal {
                unscaled: -1_234,
                scale: 2,
            },
        ];
        for target in SINGLE_FIELD_TARGETS {
            for value in &values {
                let error = conversion_error(value, target);
                assert_eq!(error.sql_state, "HYC00", "{value:?} -> {target}");
            }
        }
    }

    #[test]
    #[allow(non_snake_case)]
    fn numeric_to_interval_no_22015_or_01S07() {
        let values = [
            SqlValue::Integer(100),
            SqlValue::Integer(i64::MIN),
            SqlValue::Decimal {
                unscaled: 123_456,
                scale: 2,
            },
            SqlValue::Decimal {
                unscaled: 1_234,
                scale: 2,
            },
        ];
        for target in SINGLE_FIELD_TARGETS {
            for value in &values {
                let error = conversion_error(value, target);
                assert_eq!(error.sql_state, "HYC00", "{value:?} -> {target}");
                assert_ne!(error.sql_state, "22015", "{value:?} -> {target}");
                assert_ne!(error.sql_state, "01S07", "{value:?} -> {target}");
            }
        }
    }

    #[test]
    fn numeric_to_interval_error_writes_nothing() {
        let diags = DiagSink::new();
        let mut result_set = positioned_integer(63);
        let sentinel = [0xAA_u8; 28];
        let sentinel_indicator: SQLLEN = 0x5A5A;
        for target in SINGLE_FIELD_TARGETS {
            let mut data = sentinel;
            let mut indicator = sentinel_indicator;
            // SAFETY: the 28-byte interval target and the indicator are live.
            let return_code = unsafe {
                result_set.get_data(
                    &diags,
                    1,
                    target,
                    data.as_mut_ptr() as SQLPOINTER,
                    0,
                    &mut indicator,
                )
            };
            assert_eq!(return_code, SQL_ERROR, "target {target}");
            let records = diags.records();
            assert_eq!(
                records.last().map(|record| record.state_str()),
                Some("HYC00"),
                "target {target}"
            );
            assert_eq!(data, sentinel, "target {target} wrote the target buffer");
            assert_eq!(
                indicator, sentinel_indicator,
                "target {target} wrote the indicator"
            );
        }
    }

    #[test]
    fn numeric_to_interval_null_is_sql_null_data() {
        let diags = DiagSink::new();
        let sentinel = [0xAA_u8; 28];
        for target in SINGLE_FIELD_TARGETS {
            let mut result_set = positioned_null();
            let mut data = sentinel;
            let mut indicator: SQLLEN = 0;
            // SAFETY: the 28-byte interval target and the indicator are live.
            let return_code = unsafe {
                result_set.get_data(
                    &diags,
                    1,
                    target,
                    data.as_mut_ptr() as SQLPOINTER,
                    0,
                    &mut indicator,
                )
            };
            assert_eq!(return_code, SQL_SUCCESS, "target {target}");
            assert_eq!(indicator, SQL_NULL_DATA, "target {target}");
            assert_eq!(data, sentinel, "target {target} wrote the target buffer");
        }
    }

    #[test]
    fn numeric_to_interval_approximate_is_07006() {
        let column = Column::default();
        let values = [
            SqlValue::Double(4.5),
            SqlValue::Bit(true),
            SqlValue::Timestamp(TimestampValue::default()),
            SqlValue::Binary(vec![0, 1]),
        ];
        for target in SINGLE_FIELD_TARGETS {
            for value in &values {
                let error = convert(value, &column, target, 0).unwrap_err();
                assert_eq!(error.sql_state, "07006", "{value:?} -> {target}");
            }
        }
    }

    #[test]
    fn numeric_to_interval_scope_guards() {
        for target in MULTI_FIELD_TARGETS {
            let error = conversion_error(&SqlValue::Integer(63), target);
            assert_eq!(error.sql_state, "07006", "{target}");
        }
        assert!(
            text_to_fixed(
                "INTERVAL '63-11' YEAR TO MONTH",
                SQL_C_INTERVAL_YEAR_TO_MONTH
            )
            .is_ok()
        );
    }

    /// A positioned result set whose one column is an exact integer cell.
    fn positioned_integer(integer: i64) -> ResultSet {
        let result = ResultMeta {
            columns: vec![Column {
                name: "value".to_owned(),
                type_code: i32::from(SQL_INTEGER),
                ..Default::default()
            }],
        };
        let page = Page {
            rows: vec![Row {
                bookmark: 0,
                cells: vec![Cell {
                    null: false,
                    value: Some(Value {
                        kind: Some(value::Kind::Integer(integer)),
                    }),
                }],
            }],
            has_more: false,
            ..Default::default()
        };
        let mut result_set = ResultSet::new(result, page);
        assert_eq!(result_set.cursor.advance(), CursorStep::Row);
        result_set
    }

    /// A positioned result set whose one column is a NULL cell.
    fn positioned_null() -> ResultSet {
        let result = ResultMeta {
            columns: vec![Column {
                name: "value".to_owned(),
                type_code: i32::from(SQL_INTEGER),
                ..Default::default()
            }],
        };
        let page = Page {
            rows: vec![Row {
                bookmark: 0,
                cells: vec![Cell {
                    null: true,
                    value: None,
                }],
            }],
            has_more: false,
            ..Default::default()
        };
        let mut result_set = ResultSet::new(result, page);
        assert_eq!(result_set.cursor.advance(), CursorStep::Row);
        result_set
    }

    #[test]
    fn numeric_to_multifield_all_targets_are_07006() {
        for target in MULTI_FIELD_TARGETS {
            let error = conversion_error(&SqlValue::Integer(63), target);
            assert_eq!(error.sql_state, "07006", "target {target}");
        }
    }

    #[test]
    fn numeric_to_multifield_exact_source_values_are_07006() {
        let values = [
            SqlValue::Integer(0),
            SqlValue::Integer(-63),
            SqlValue::Integer(100),
            SqlValue::Integer(i64::MIN),
            SqlValue::Decimal {
                unscaled: 0,
                scale: 0,
            },
            SqlValue::Decimal {
                unscaled: 202_412,
                scale: 0,
            },
            SqlValue::Decimal {
                unscaled: 123_456,
                scale: 2,
            },
        ];
        for target in MULTI_FIELD_TARGETS {
            for value in &values {
                let error = conversion_error(value, target);
                assert_eq!(error.sql_state, "07006", "{value:?} -> {target}");
            }
        }
    }

    #[test]
    fn numeric_to_multifield_22015_is_never_returned() {
        let values = [
            SqlValue::Integer(100),
            SqlValue::Decimal {
                unscaled: 123_456,
                scale: 2,
            },
        ];
        for target in MULTI_FIELD_TARGETS {
            for value in &values {
                let error = conversion_error(value, target);
                assert_ne!(error.sql_state, "22015", "{value:?} -> {target}");
                assert_ne!(error.sql_state, "01S07", "{value:?} -> {target}");
                assert_eq!(error.sql_state, "07006", "{value:?} -> {target}");
            }
        }
    }

    #[test]
    fn numeric_to_multifield_approximate_is_07006() {
        let column = Column::default();
        for target in MULTI_FIELD_TARGETS {
            let error = convert(&SqlValue::Double(4.5), &column, target, 0).unwrap_err();
            assert_eq!(error.sql_state, "07006", "target {target}");
        }
    }

    #[test]
    fn numeric_to_multifield_minute_to_second_absent_is_07006() {
        let error = conversion_error(&SqlValue::Integer(63), SQL_C_INTERVAL_MINUTE_TO_SECOND);
        assert_eq!(error.sql_state, "07006");
    }

    #[test]
    fn numeric_to_multifield_error_writes_nothing() {
        let diags = DiagSink::new();
        let mut result_set = positioned_integer(63);
        let sentinel = [0xAA_u8; 28];
        let sentinel_indicator: SQLLEN = 0x5A5A;
        for target in MULTI_FIELD_TARGETS {
            let mut data = sentinel;
            let mut indicator = sentinel_indicator;
            // SAFETY: the 28-byte interval target and the indicator are live.
            let return_code = unsafe {
                result_set.get_data(
                    &diags,
                    1,
                    target,
                    data.as_mut_ptr() as SQLPOINTER,
                    0,
                    &mut indicator,
                )
            };
            assert_eq!(return_code, SQL_ERROR, "target {target}");
            let records = diags.records();
            assert_eq!(
                records.last().map(|record| record.state_str()),
                Some("07006"),
                "target {target}"
            );
            assert_eq!(data, sentinel, "target {target} wrote the target buffer");
            assert_eq!(
                indicator, sentinel_indicator,
                "target {target} wrote the indicator"
            );
        }
    }

    #[test]
    fn numeric_to_multifield_character_literal_still_parses() {
        let cases = [
            (
                SQL_C_INTERVAL_YEAR_TO_MONTH,
                "INTERVAL '63-11' YEAR TO MONTH",
                "07000000000000003f0000000b000000000000000000000000000000",
            ),
            (
                SQL_C_INTERVAL_DAY_TO_HOUR,
                "INTERVAL '63 12' DAY TO HOUR",
                "08000000000000003f0000000c000000000000000000000000000000",
            ),
            (
                SQL_C_INTERVAL_DAY_TO_MINUTE,
                "INTERVAL '63 12:39' DAY TO MINUTE",
                "09000000000000003f0000000c000000270000000000000000000000",
            ),
            (
                SQL_C_INTERVAL_DAY_TO_SECOND,
                "INTERVAL '63 12:39:59.163' DAY TO SECOND(3)",
                "0a000000000000003f0000000c000000270000003b000000c02eb709",
            ),
            (
                SQL_C_INTERVAL_HOUR_TO_MINUTE,
                "INTERVAL '12:39' HOUR TO MINUTE",
                "0b00000000000000000000000c000000270000000000000000000000",
            ),
            (
                SQL_C_INTERVAL_HOUR_TO_SECOND,
                "INTERVAL '12:39:59.163' HOUR TO SECOND(3)",
                "0c00000000000000000000000c000000270000003b000000c02eb709",
            ),
            (
                SQL_C_INTERVAL_MINUTE_TO_SECOND,
                "INTERVAL '39:59.163' MINUTE TO SECOND(3)",
                "0d000000000000000000000000000000270000003b000000c02eb709",
            ),
        ];
        for (target, text, expected) in cases {
            let actual = hex(&bytes(target, text));
            assert_eq!(actual, expected, "{text}");
        }
    }

    #[test]
    fn numeric_to_multifield_null_is_sql_null_data() {
        let diags = DiagSink::new();
        let sentinel = [0xAA_u8; 28];
        for target in MULTI_FIELD_TARGETS {
            let mut result_set = positioned_null();
            let mut data = sentinel;
            let mut indicator: SQLLEN = 0;
            // SAFETY: the 28-byte interval target and the indicator are live.
            let return_code = unsafe {
                result_set.get_data(
                    &diags,
                    1,
                    target,
                    data.as_mut_ptr() as SQLPOINTER,
                    0,
                    &mut indicator,
                )
            };
            assert_eq!(return_code, SQL_SUCCESS, "target {target}");
            assert_eq!(indicator, SQL_NULL_DATA, "target {target}");
            assert_eq!(data, sentinel, "target {target} wrote the target buffer");
        }
    }

    #[test]
    fn numeric_to_multifield_single_field_tests_remain_green() {
        for target in SINGLE_FIELD_TARGETS {
            let error = conversion_error(&SqlValue::Integer(63), target);
            assert_eq!(error.sql_state, "HYC00", "target {target}");
        }
    }
}
