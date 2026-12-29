//! SQL character interval literals to the C `SQL_INTERVAL_STRUCT`.
//!
//! `SQL_INTERVAL_STRUCT` is 28 bytes: a 4-byte interval type, a 2-byte sign,
//! two bytes of padding, and a 20-byte union of the leading and trailing
//! fields. The driver writes the fields at fixed semantic slots (year/day,
//! month/hour, minute, second, fraction), which is the layout the SQL Server
//! capture records for every target.
//!
//! A character SQL source (and an interval SQL source's canonical text cell)
//! must be an ODBC interval literal (`INTERVAL '<value>' <qualifier>`) whose
//! qualifier names the same interval type as the C target. The target leading
//! precision defaults to 2 and seconds precision to 6 (`SQLGetData` can override
//! both through the ARD when `TargetType` is `SQL_ARD_TYPE`). Trailing field or
//! seconds-fraction truncation is `01S07`, leading-precision loss is `22015`,
//! and an unparsable or mismatched literal is `22018`.
//!
//! Interval conversions are character-only. An exact numeric source to a
//! single-field interval C target is declined by policy (`HYC00`, no output);
//! to a multi-field target it is `07006`, because the SQL to C: Numeric table
//! defines no successful outcome for the pair and the reference defines no
//! field decomposition. An approximate, bit, timestamp, or binary source is
//! likewise `07006`.

use super::to_c::FixedTarget;
use super::types::{
    SQL_C_INTERVAL_DAY, SQL_C_INTERVAL_DAY_TO_HOUR, SQL_C_INTERVAL_DAY_TO_MINUTE,
    SQL_C_INTERVAL_DAY_TO_SECOND, SQL_C_INTERVAL_HOUR, SQL_C_INTERVAL_HOUR_TO_MINUTE,
    SQL_C_INTERVAL_HOUR_TO_SECOND, SQL_C_INTERVAL_MINUTE, SQL_C_INTERVAL_MINUTE_TO_SECOND,
    SQL_C_INTERVAL_MONTH, SQL_C_INTERVAL_SECOND, SQL_C_INTERVAL_YEAR, SQL_C_INTERVAL_YEAR_TO_MONTH,
};
use super::{Conversion, ConvertError, SQL_STATE_FRACTIONAL_TRUNCATION, TargetData};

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
    pub fn to_struct(self) -> FixedTarget {
        let mut bytes = [0_u8; 28];
        bytes[0..4].copy_from_slice(&self.type_code.to_le_bytes());
        bytes[4..6].copy_from_slice(&self.sign.to_le_bytes());
        for (index, value) in self.slots.iter().enumerate() {
            let offset = 8 + index * 4;
            bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
        }
        FixedTarget::from_slice(&bytes)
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

/// Target interval precision overrides from the ARD.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct IntervalPrecision {
    /// `SQL_DESC_DATETIME_INTERVAL_PRECISION`; defaults to 2.
    pub leading: Option<usize>,
    /// `SQL_DESC_PRECISION`; defaults to 6.
    pub seconds: Option<usize>,
}

impl IntervalPrecision {
    pub fn leading(self) -> usize {
        self.leading.unwrap_or(2)
    }

    pub fn seconds(self) -> usize {
        self.seconds.unwrap_or(6)
    }
}

/// Convert an interval literal to the matching C interval structure with the
/// default target precision (leading 2, seconds 6).
pub fn text_to_fixed(text: &str, target: i16) -> Result<Conversion<'static>, ConvertError> {
    text_to_fixed_with_precision(text, target, IntervalPrecision::default())
}

/// Convert an interval literal to the matching C interval structure, applying
/// the target's leading and seconds precision overrides.
pub fn text_to_fixed_with_precision(
    text: &str,
    target: i16,
    precision: IntervalPrecision,
) -> Result<Conversion<'static>, ConvertError> {
    let Some(expected) = interval_type(target) else {
        return Err(invalid());
    };
    let target_fields = type_fields(expected).ok_or_else(invalid)?;
    let parsed = parse(text).ok_or_else(invalid)?;
    let source_fields = type_fields(parsed.type_code).ok_or_else(invalid)?;
    if !source_fields.starts_with(target_fields) {
        return Err(invalid());
    }

    let leading_field = target_fields[0];
    let leading_value = parsed.slots[interval_slot(leading_field)];
    if decimal_digits(leading_value) > precision.leading() {
        return Err(ConvertError {
            sql_state: "22015",
            message: "Interval leading precision lost in conversion".into(),
        });
    }

    let mut truncated = false;
    let mut slots = [0_u32; 5];
    for &field in target_fields {
        slots[interval_slot(field)] = parsed.slots[interval_slot(field)];
    }
    for &field in &source_fields[target_fields.len()..] {
        if parsed.slots[interval_slot(field)] != 0 {
            truncated = true;
        }
    }
    if target_fields.contains(&Field::Second) {
        let target_seconds = precision.seconds();
        if target_seconds < 9 {
            let unit = 10_u32.pow((9 - target_seconds) as u32);
            if !parsed.slots[4].is_multiple_of(unit) || parsed.fraction_extra_nonzero {
                truncated = true;
            }
            slots[4] = (parsed.slots[4] / unit) * unit;
        } else if parsed.fraction_extra_nonzero {
            truncated = true;
        }
    } else if parsed.slots[4] != 0 || parsed.fraction_extra_nonzero {
        truncated = true;
    }

    let nonzero = slots.iter().any(|&value| value != 0);
    let interval = IntervalValue {
        type_code: expected,
        sign: if nonzero { parsed.sign } else { 0 },
        slots,
    };
    Ok(Conversion {
        data: TargetData::Fixed(interval.to_struct()),
        warning: truncated.then_some(SQL_STATE_FRACTIONAL_TRUNCATION),
        length_independent: false,
    })
}

fn invalid() -> ConvertError {
    ConvertError::invalid_character(
        "Invalid character value for cast specification: not a valid interval literal",
    )
}

fn decimal_digits(value: u32) -> usize {
    let mut digits = 1;
    let mut remaining = value;
    while remaining >= 10 {
        remaining /= 10;
        digits += 1;
    }
    digits
}

/// The semantic fields an interval type names, in leading-to-trailing order.
fn type_fields(type_code: u32) -> Option<&'static [Field]> {
    match type_code {
        YEAR => Some(&[Field::Year]),
        MONTH => Some(&[Field::Month]),
        DAY => Some(&[Field::Day]),
        HOUR => Some(&[Field::Hour]),
        MINUTE => Some(&[Field::Minute]),
        SECOND => Some(&[Field::Second]),
        YEAR_TO_MONTH => Some(&[Field::Year, Field::Month]),
        DAY_TO_HOUR => Some(&[Field::Day, Field::Hour]),
        DAY_TO_MINUTE => Some(&[Field::Day, Field::Hour, Field::Minute]),
        DAY_TO_SECOND => Some(&[Field::Day, Field::Hour, Field::Minute, Field::Second]),
        HOUR_TO_MINUTE => Some(&[Field::Hour, Field::Minute]),
        HOUR_TO_SECOND => Some(&[Field::Hour, Field::Minute, Field::Second]),
        MINUTE_TO_SECOND => Some(&[Field::Minute, Field::Second]),
        _ => None,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Field {
    Year,
    Month,
    Day,
    Hour,
    Minute,
    Second,
}

/// The semantic slot: year/day, month/hour, minute, second, nanoseconds.
fn interval_slot(field: Field) -> usize {
    match field {
        Field::Year | Field::Day => 0,
        Field::Month | Field::Hour => 1,
        Field::Minute => 2,
        Field::Second => 3,
    }
}

/// A valid character interval literal before target precision is applied.
struct ParsedLiteral {
    type_code: u32,
    sign: i16,
    slots: [u32; 5],
    fraction_extra_nonzero: bool,
}

/// Parse `INTERVAL [<sign>] '<value>' <qualifier>` with leading and trailing
/// spaces ignored. The optional sign is outside the quotes. An unspecified
/// leading precision defaults to 2 and seconds precision to 6, so every
/// leading field and fraction is checked against the literal's own effective
/// precision while parsing; the target's precision is checked afterwards.
fn parse(text: &str) -> Option<ParsedLiteral> {
    let text = text.trim_matches(' ');
    if text.len() < 8 || !text.get(..8)?.eq_ignore_ascii_case("INTERVAL") {
        return None;
    }
    let mut rest = text.get(8..)?.trim_start_matches(' ');
    let sign = if let Some(after) = rest.strip_prefix('+') {
        rest = after.trim_start_matches(' ');
        0
    } else if let Some(after) = rest.strip_prefix('-') {
        rest = after.trim_start_matches(' ');
        1
    } else {
        0
    };
    let rest = rest.strip_prefix('\'')?;
    let end = rest.find('\'')?;
    let value = &rest[..end];
    let qualifier = rest.get(end + 1..)?.trim_matches(' ');

    let (type_code, declared_leading, declared_seconds) = parse_qualifier(qualifier)?;
    let leading_precision = declared_leading.unwrap_or(2);
    let seconds_precision = declared_seconds.unwrap_or(6);
    let fields = type_fields(type_code)?;
    let mut slots = [0_u32; 5];
    let mut rest = value;
    let mut fraction_extra_nonzero = false;
    for (index, &field) in fields.iter().enumerate() {
        if index > 0 {
            let separator = separator(fields[index - 1], field);
            rest = rest.strip_prefix(separator)?;
        }
        let last = index + 1 == fields.len();
        if last && field == Field::Second {
            let (seconds, fraction) = match rest.split_once('.') {
                Some((seconds, fraction)) => (seconds, Some(fraction)),
                None => (rest, None),
            };
            if seconds.is_empty() || !seconds.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            let parsed = seconds.parse::<u32>().ok()?;
            if index > 0 {
                if seconds.len() > 2 || parsed > 59 {
                    return None;
                }
            } else if seconds.len() > leading_precision {
                return None;
            }
            slots[3] = parsed;
            if let Some(fraction) = fraction {
                let (nanos, extra_nonzero) = parse_fraction(fraction, seconds_precision)?;
                slots[4] = nanos;
                fraction_extra_nonzero |= extra_nonzero;
            }
            rest = "";
            break;
        }
        let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
        if digits == 0 {
            return None;
        }
        let segment = &rest[..digits];
        rest = &rest[digits..];
        let parsed = segment.parse::<u32>().ok()?;
        if index == 0 {
            if segment.len() > leading_precision {
                return None;
            }
        } else {
            let valid = match field {
                Field::Month => (1..=12).contains(&parsed),
                Field::Hour => parsed <= 23,
                Field::Minute | Field::Second => parsed <= 59,
                Field::Year | Field::Day => true,
            };
            if !valid || segment.len() > 2 {
                return None;
            }
        }
        slots[interval_slot(field)] = parsed;
        if last && !rest.is_empty() {
            return None;
        }
    }
    if !rest.is_empty() {
        return None;
    }
    let nonzero = slots.iter().any(|&value| value != 0) || fraction_extra_nonzero;
    Some(ParsedLiteral {
        type_code,
        sign: if nonzero { sign } else { 0 },
        slots,
        fraction_extra_nonzero,
    })
}

/// Parse a seconds fraction into nanoseconds padded to nine digits plus whether
/// any digit beyond the nine stored digits is nonzero.
fn parse_fraction(fraction: &str, limit: usize) -> Option<(u32, bool)> {
    if fraction.is_empty() || !fraction.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    if fraction.len() > limit {
        return None;
    }
    let mut nanos = 0_u32;
    let mut extra_nonzero = false;
    for (position, byte) in fraction.bytes().enumerate() {
        let digit = u32::from(byte - b'0');
        if position < 9 {
            nanos = nanos * 10 + digit;
        } else if digit != 0 {
            extra_nonzero = true;
        }
    }
    let significant = fraction.len().min(9);
    for _ in significant..9 {
        nanos *= 10;
    }
    Some((nanos, extra_nonzero))
}

fn separator(previous: Field, field: Field) -> &'static str {
    match (previous, field) {
        (Field::Year, Field::Month) => "-",
        (Field::Day, Field::Hour) => " ",
        _ => ":",
    }
}

/// Parse the qualifier and its optional leading and seconds precisions.
fn parse_qualifier(qualifier: &str) -> Option<(u32, Option<usize>, Option<usize>)> {
    let (leading_field, rest) = parse_field_name(qualifier)?;
    let (parameters, tail) = take_parenthesized(rest)?;
    if leading_field == Field::Second {
        if !tail.is_empty() {
            return None;
        }
        let (leading, seconds) = parse_second_parameters(parameters)?;
        return Some((SECOND, leading, seconds));
    }
    let leading = match parameters {
        Some(parameters) => Some(parse_one_number(parameters)?),
        None => None,
    };
    let leading_code = match leading_field {
        Field::Year => YEAR,
        Field::Month => MONTH,
        Field::Day => DAY,
        Field::Hour => HOUR,
        Field::Minute => MINUTE,
        Field::Second => SECOND,
    };
    if tail.is_empty() {
        return Some((leading_code, leading, None));
    }
    let tail = tail.strip_prefix(" TO ")?;
    let (trailing_field, tail_rest) = parse_field_name(tail)?;
    let (trailing_parameters, tail_tail) = take_parenthesized(tail_rest)?;
    if !tail_tail.is_empty() {
        return None;
    }
    let seconds = if trailing_field == Field::Second {
        match trailing_parameters {
            Some(parameters) => Some(parse_one_number(parameters)?),
            None => None,
        }
    } else {
        if trailing_parameters.is_some() {
            return None;
        }
        None
    };
    let type_code = match (leading_field, trailing_field) {
        (Field::Year, Field::Month) => YEAR_TO_MONTH,
        (Field::Day, Field::Hour) => DAY_TO_HOUR,
        (Field::Day, Field::Minute) => DAY_TO_MINUTE,
        (Field::Day, Field::Second) => DAY_TO_SECOND,
        (Field::Hour, Field::Minute) => HOUR_TO_MINUTE,
        (Field::Hour, Field::Second) => HOUR_TO_SECOND,
        (Field::Minute, Field::Second) => MINUTE_TO_SECOND,
        _ => return None,
    };
    Some((type_code, leading, seconds))
}

fn parse_field_name(text: &str) -> Option<(Field, &str)> {
    for (name, field) in [
        ("YEAR", Field::Year),
        ("MONTH", Field::Month),
        ("DAY", Field::Day),
        ("HOUR", Field::Hour),
        ("MINUTE", Field::Minute),
        ("SECOND", Field::Second),
    ] {
        if let Some(rest) = text.strip_prefix(name) {
            if rest.starts_with(|character: char| character.is_ascii_alphabetic()) {
                continue;
            }
            return Some((field, rest));
        }
    }
    None
}

fn take_parenthesized(text: &str) -> Option<(Option<&str>, &str)> {
    let Some(rest) = text.strip_prefix('(') else {
        return Some((None, text));
    };
    let close = rest.find(')')?;
    Some((Some(&rest[..close]), &rest[close + 1..]))
}

fn parse_one_number(text: &str) -> Option<usize> {
    if text.is_empty() || !text.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    text.parse().ok()
}

fn parse_second_parameters(parameters: Option<&str>) -> Option<(Option<usize>, Option<usize>)> {
    let Some(parameters) = parameters else {
        return Some((None, None));
    };
    match parameters.split_once(',') {
        Some((leading, seconds)) => {
            if seconds.contains(',') {
                return None;
            }
            Some((
                Some(parse_one_number(leading)?),
                Some(parse_one_number(seconds)?),
            ))
        }
        None => Some((Some(parse_one_number(parameters)?), None)),
    }
}

#[cfg(test)]
mod tests {
    use flex_odbc_proto::{
        Cell, Column as ProtoColumn, Page, Result as ResultMeta, Row, Value, value,
    };

    use super::*;
    use crate::odbc::convert::SqlValue;
    use crate::odbc::convert::to_c::convert;
    use crate::odbc::convert::types::SQL_INTEGER;
    use crate::odbc::diag::DiagSink;
    use crate::odbc::domain::{Column, TimestampValue};
    use crate::odbc::result_set::{CursorStep, ResultSet};
    use crate::odbc::{SQL_ERROR, SQL_NULL_DATA, SQL_SUCCESS, SQLLEN, SQLPOINTER};

    fn bytes(target: i16, text: &str) -> Vec<u8> {
        match text_to_fixed(text, target).unwrap().data {
            TargetData::Fixed(bytes) => bytes.as_slice().to_vec(),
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
    fn a_three_digit_leading_field_loses_leading_precision() {
        let error = text_to_fixed("INTERVAL '163' YEAR", SQL_C_INTERVAL_YEAR).unwrap_err();
        assert_eq!(error.sql_state, "22018");
        let error = text_to_fixed("INTERVAL '123' YEAR(2)", SQL_C_INTERVAL_YEAR).unwrap_err();
        assert_eq!(error.sql_state, "22018");
        let error = text_to_fixed("INTERVAL '123' YEAR(3)", SQL_C_INTERVAL_YEAR).unwrap_err();
        assert_eq!(error.sql_state, "22015");
    }

    #[test]
    fn an_implied_precision_too_small_is_invalid_22018() {
        let cases = [
            ("INTERVAL '123' YEAR", SQL_C_INTERVAL_YEAR),
            ("INTERVAL '123.1' SECOND", SQL_C_INTERVAL_SECOND),
            ("INTERVAL '1.1234567' SECOND", SQL_C_INTERVAL_SECOND),
            ("INTERVAL '123' YEAR(2)", SQL_C_INTERVAL_YEAR),
        ];
        for (text, target) in cases {
            let error = text_to_fixed(text, target).unwrap_err();
            assert_eq!(error.sql_state, "22018", "{text}");
        }
    }

    #[test]
    fn a_multibyte_character_at_the_keyword_or_value_boundary_is_invalid() {
        for text in ["aééééé", "€€€", "INTERVAL 'é' YEAR", "INTERVAL '63' YEAR é"] {
            let error = text_to_fixed(text, SQL_C_INTERVAL_YEAR).unwrap_err();
            assert_eq!(error.sql_state, "22018", "{text}");
        }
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
        let parsed = parse("INTERVAL -'63' YEAR").unwrap();
        assert_eq!(parsed.sign, 1);
        assert_eq!(parsed.slots[0], 63);
        assert!(parse("INTERVAL '-63' YEAR").is_none());
        assert!(parse("INTERVAL '+63' YEAR").is_none());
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
                result_set.get_data_defaults(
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
                result_set.get_data_defaults(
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
            columns: vec![ProtoColumn {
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
            columns: vec![ProtoColumn {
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
                result_set.get_data_defaults(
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
                result_set.get_data_defaults(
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
    fn character_interval_valid_literal_succeeds() {
        let conversion = text_to_fixed("INTERVAL '63' YEAR", SQL_C_INTERVAL_YEAR).unwrap();
        assert_eq!(conversion.warning, None);
        let TargetData::Fixed(bytes) = conversion.data else {
            panic!("expected fixed");
        };
        assert_eq!(u32::from_le_bytes(bytes[8..12].try_into().unwrap()), 63);
        assert_eq!(bytes.len(), 28);
        // Leading and trailing spaces are ignored.
        assert!(text_to_fixed("  INTERVAL '63' YEAR  ", SQL_C_INTERVAL_YEAR).is_ok());
    }

    #[test]
    fn character_interval_trailing_fraction_truncates_01s07() {
        let conversion = text_to_fixed_with_precision(
            "INTERVAL '59.163' SECOND(3)",
            SQL_C_INTERVAL_SECOND,
            IntervalPrecision {
                leading: None,
                seconds: Some(2),
            },
        )
        .unwrap();
        assert_eq!(conversion.warning, Some("01S07"));
        let TargetData::Fixed(bytes) = conversion.data else {
            panic!("expected fixed");
        };
        assert_eq!(
            u32::from_le_bytes(bytes[24..28].try_into().unwrap()),
            160_000_000
        );
    }

    #[test]
    fn character_interval_declared_precision_too_small_is_22018() {
        let error = text_to_fixed("INTERVAL '123' YEAR(2)", SQL_C_INTERVAL_YEAR).unwrap_err();
        assert_eq!(error.sql_state, "22018");
    }

    #[test]
    fn character_interval_ard_leading_precision_allows_three_digits() {
        let conversion = text_to_fixed_with_precision(
            "INTERVAL '163' YEAR(3)",
            SQL_C_INTERVAL_YEAR,
            IntervalPrecision {
                leading: Some(3),
                seconds: None,
            },
        )
        .unwrap();
        let TargetData::Fixed(bytes) = conversion.data else {
            panic!("expected fixed");
        };
        assert_eq!(u32::from_le_bytes(bytes[8..12].try_into().unwrap()), 163);
    }

    #[test]
    fn character_interval_trailing_fields_truncate_01s07() {
        let conversion =
            text_to_fixed("INTERVAL '1-02' YEAR TO MONTH", SQL_C_INTERVAL_YEAR).unwrap();
        assert_eq!(conversion.warning, Some("01S07"));
    }

    fn positioned_text(type_code: i32, text: &str) -> ResultSet {
        let result = ResultMeta {
            columns: vec![ProtoColumn {
                name: "value".to_owned(),
                type_code,
                ..Default::default()
            }],
        };
        let page = Page {
            rows: vec![Row {
                bookmark: 0,
                cells: vec![Cell {
                    null: false,
                    value: Some(Value {
                        kind: Some(value::Kind::Text(text.to_owned())),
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

    #[test]
    fn interval_sql_text_cell_converts_to_interval_c() {
        let diags = DiagSink::new();
        let mut result_set = positioned_text(
            i32::from(super::super::types::SQL_INTERVAL_YEAR_TO_MONTH),
            "INTERVAL '1-02' YEAR TO MONTH",
        );
        let mut data = [0u8; 28];
        let mut indicator: SQLLEN = 0;
        // SAFETY: the 28-byte target and indicator are live.
        let code = unsafe {
            result_set.get_data_defaults(
                &diags,
                1,
                SQL_C_INTERVAL_YEAR_TO_MONTH,
                data.as_mut_ptr() as SQLPOINTER,
                0,
                &mut indicator,
            )
        };
        assert_eq!(code, SQL_SUCCESS);
        assert_eq!(indicator, 28);
        assert_eq!(u32::from_le_bytes(data[8..12].try_into().unwrap()), 1);
        assert_eq!(u32::from_le_bytes(data[12..16].try_into().unwrap()), 2);
    }

    #[test]
    fn interval_sql_text_cell_overflow_is_22015() {
        let diags = DiagSink::new();
        let mut result_set = positioned_text(
            i32::from(super::super::types::SQL_INTERVAL_YEAR),
            "INTERVAL '123' YEAR(3)",
        );
        let mut data = [0u8; 28];
        let mut indicator: SQLLEN = 0;
        // SAFETY: the 28-byte target and indicator are live.
        let code = unsafe {
            result_set.get_data_defaults(
                &diags,
                1,
                SQL_C_INTERVAL_YEAR,
                data.as_mut_ptr() as SQLPOINTER,
                0,
                &mut indicator,
            )
        };
        assert_eq!(code, SQL_ERROR);
        assert_eq!(diags.records().last().map(|r| r.state_str()), Some("22015"));
    }

    #[test]
    fn interval_sql_text_cell_invalid_is_22018() {
        let diags = DiagSink::new();
        let mut result_set = positioned_text(
            i32::from(super::super::types::SQL_INTERVAL_YEAR),
            "not-an-interval",
        );
        let mut data = [0u8; 28];
        let mut indicator: SQLLEN = 0;
        // SAFETY: the 28-byte target and indicator are live.
        let code = unsafe {
            result_set.get_data_defaults(
                &diags,
                1,
                SQL_C_INTERVAL_YEAR,
                data.as_mut_ptr() as SQLPOINTER,
                0,
                &mut indicator,
            )
        };
        assert_eq!(code, SQL_ERROR);
        assert_eq!(diags.records().last().map(|r| r.state_str()), Some("22018"));
    }

    #[test]
    fn numeric_to_multifield_single_field_tests_remain_green() {
        for target in SINGLE_FIELD_TARGETS {
            let error = conversion_error(&SqlValue::Integer(63), target);
            assert_eq!(error.sql_state, "HYC00", "target {target}");
        }
    }
}
