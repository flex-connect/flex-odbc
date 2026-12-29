//! SQL timestamp to C date/time struct conversions.
//!
//! `SQL_C_TYPE_TIMESTAMP` is the 16-byte `SQL_TIMESTAMP_STRUCT`
//! (`i16 year, u16 month/day/hour/minute/second, u32 nanoseconds`),
//! `SQL_C_TYPE_DATE` is 6 bytes, and `SQL_C_TYPE_TIME` is 6 bytes. The ODBC 2.x
//! `SQL_C_DATE`/`SQL_C_TIME`/`SQL_C_TIMESTAMP` identifiers select the same
//! structures; the output converter normalizes them to the `SQL_C_TYPE_*`
//! forms before calling these helpers. Fixed C targets ignore `BufferLength`;
//! the indicator is the struct size. The timestamp struct carries nanoseconds
//! unchanged; the date struct discards a nonzero time and the time struct
//! discards a nonzero fraction, each with `01S07`.

use crate::odbc::domain::{DateValue, TimeValue, TimestampValue};

use super::to_c::FixedTarget;
use super::types::{SQL_C_TYPE_DATE, SQL_C_TYPE_TIME, SQL_C_TYPE_TIMESTAMP};
use super::value::valid_timestamp;
use super::{Conversion, ConvertError, SQL_STATE_FRACTIONAL_TRUNCATION, TargetData};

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

fn date_fixed(
    year: i32,
    month: u32,
    day: u32,
    warning: Option<&'static str>,
) -> Conversion<'static> {
    let mut bytes = [0_u8; 6];
    bytes[0..2].copy_from_slice(&(year as i16).to_le_bytes());
    bytes[2..4].copy_from_slice(&(month as u16).to_le_bytes());
    bytes[4..6].copy_from_slice(&(day as u16).to_le_bytes());
    fixed_slice(&bytes, warning)
}

fn time_fixed(
    hour: u32,
    minute: u32,
    second: u32,
    warning: Option<&'static str>,
) -> Conversion<'static> {
    let mut bytes = [0_u8; 6];
    bytes[0..2].copy_from_slice(&(hour as u16).to_le_bytes());
    bytes[2..4].copy_from_slice(&(minute as u16).to_le_bytes());
    bytes[4..6].copy_from_slice(&(second as u16).to_le_bytes());
    fixed_slice(&bytes, warning)
}

fn timestamp_fixed(
    timestamp: TimestampValue,
    warning: Option<&'static str>,
) -> Conversion<'static> {
    let mut bytes = [0_u8; 16];
    bytes[0..2].copy_from_slice(&(timestamp.year as i16).to_le_bytes());
    bytes[2..4].copy_from_slice(&(timestamp.month as u16).to_le_bytes());
    bytes[4..6].copy_from_slice(&(timestamp.day as u16).to_le_bytes());
    bytes[6..8].copy_from_slice(&(timestamp.hour as u16).to_le_bytes());
    bytes[8..10].copy_from_slice(&(timestamp.minute as u16).to_le_bytes());
    bytes[10..12].copy_from_slice(&(timestamp.second as u16).to_le_bytes());
    bytes[12..16].copy_from_slice(&timestamp.nanosecond.to_le_bytes());
    fixed_slice(&bytes, warning)
}

/// Convert a date to `SQL_C_TYPE_DATE` or `SQL_C_TYPE_TIMESTAMP` (with zero
/// time fields). Every other target has no defined conversion (`07006`).
pub fn date_to_fixed(date: &DateValue, target: i16) -> Result<Conversion<'static>, ConvertError> {
    match target {
        SQL_C_TYPE_DATE => Ok(date_fixed(date.year, date.month, date.day, None)),
        SQL_C_TYPE_TIMESTAMP => Ok(timestamp_fixed(
            TimestampValue {
                year: date.year,
                month: date.month,
                day: date.day,
                ..TimestampValue::default()
            },
            None,
        )),
        _ => Err(ConvertError::restricted(format!(
            "SQL date to C type {target} has no defined conversion"
        ))),
    }
}

/// Convert a time to `SQL_C_TYPE_TIME` (dropping a nonzero fraction with
/// `01S07`) or `SQL_C_TYPE_TIMESTAMP` (with the current date and a zero
/// fraction). Every other target has no defined conversion (`07006`).
pub fn time_to_fixed(time: &TimeValue, target: i16) -> Result<Conversion<'static>, ConvertError> {
    match target {
        SQL_C_TYPE_TIME => Ok(time_fixed(
            time.hour,
            time.minute,
            time.second,
            (time.nanosecond != 0).then_some(SQL_STATE_FRACTIONAL_TRUNCATION),
        )),
        SQL_C_TYPE_TIMESTAMP => {
            let (year, month, day) = super::parameter::current_date();
            Ok(timestamp_fixed(
                TimestampValue {
                    year,
                    month,
                    day,
                    hour: time.hour,
                    minute: time.minute,
                    second: time.second,
                    nanosecond: 0,
                },
                None,
            ))
        }
        _ => Err(ConvertError::restricted(format!(
            "SQL time to C type {target} has no defined conversion"
        ))),
    }
}

/// Convert a timestamp to `SQL_C_TYPE_TIMESTAMP`, `SQL_C_TYPE_DATE`, or
/// `SQL_C_TYPE_TIME`. Any other target has no defined conversion (`07006`).
pub fn timestamp_to_fixed(
    timestamp: &TimestampValue,
    target: i16,
) -> Result<Conversion<'static>, ConvertError> {
    match target {
        SQL_C_TYPE_TIMESTAMP => Ok(timestamp_fixed(*timestamp, None)),
        SQL_C_TYPE_DATE => {
            let time_present = timestamp.hour != 0
                || timestamp.minute != 0
                || timestamp.second != 0
                || timestamp.nanosecond != 0;
            Ok(date_fixed(
                timestamp.year,
                timestamp.month,
                timestamp.day,
                time_present.then_some(SQL_STATE_FRACTIONAL_TRUNCATION),
            ))
        }
        SQL_C_TYPE_TIME => Ok(time_fixed(
            timestamp.hour,
            timestamp.minute,
            timestamp.second,
            (timestamp.nanosecond != 0).then_some(SQL_STATE_FRACTIONAL_TRUNCATION),
        )),
        _ => Err(ConvertError::restricted(format!(
            "SQL timestamp to C type {target} has no defined conversion"
        ))),
    }
}

/// The shape of a character date/time literal.
#[derive(Clone, Copy, PartialEq, Eq)]
enum TextKind {
    /// `YYYY-MM-DD`.
    Date,
    /// `HH:MM:SS[.f...]`, with no date part.
    Time,
    /// `YYYY-MM-DD HH:MM:SS[.f...]`.
    Timestamp,
}

/// Convert character date/time/timestamp text to a date, time, or timestamp
/// structure. Unparsable or out-of-range text is `22007`; a valid literal of a
/// different temporal kind is `22018`.
pub fn text_to_fixed(text: &str, target: i16) -> Result<Conversion<'static>, ConvertError> {
    let (kind, mut timestamp) = parse_timestamp_text(text.trim()).ok_or_else(|| {
        ConvertError::invalid_datetime(
            "Invalid datetime value: not a valid date/time/timestamp literal",
        )
    })?;
    match target {
        SQL_C_TYPE_DATE => match kind {
            TextKind::Time => Err(ConvertError::invalid_character(
                "Time value is not a valid date or timestamp value",
            )),
            TextKind::Date | TextKind::Timestamp => timestamp_to_fixed(&timestamp, target),
        },
        SQL_C_TYPE_TIME => match kind {
            TextKind::Date => Err(ConvertError::invalid_character(
                "Date value is not a valid time or timestamp value",
            )),
            TextKind::Time | TextKind::Timestamp => timestamp_to_fixed(&timestamp, target),
        },
        SQL_C_TYPE_TIMESTAMP => {
            if kind == TextKind::Time {
                let (year, month, day) = super::parameter::current_date();
                timestamp.year = year;
                timestamp.month = month;
                timestamp.day = day;
            }
            timestamp_to_fixed(&timestamp, target)
        }
        _ => Err(ConvertError::restricted(format!(
            "SQL character data to C type {target} has no defined conversion"
        ))),
    }
}

fn parse_timestamp_text(text: &str) -> Option<(TextKind, TimestampValue)> {
    let (kind, date_part, time_part) = match text.split_once(' ') {
        Some((date, time)) => (TextKind::Timestamp, date, Some(time)),
        None if text.contains(':') => (TextKind::Time, "1970-01-01", Some(text)),
        None => (TextKind::Date, text, None),
    };
    let (year, month, day) = parse_date(date_part)?;
    let (hour, minute, second, nanosecond) = match time_part {
        Some(time) => parse_time(time)?,
        None => (0, 0, 0, 0),
    };
    let timestamp = TimestampValue {
        year,
        month,
        day,
        hour,
        minute,
        second,
        nanosecond,
    };
    valid_timestamp(&timestamp).then_some((kind, timestamp))
}

fn parse_date(text: &str) -> Option<(i32, u32, u32)> {
    let mut parts = text.split('-');
    let year = parse_digits(parts.next()?, 4)?;
    let month = parse_digits(parts.next()?, 2)?;
    let day = parse_digits(parts.next()?, 2)?;
    if parts.next().is_some() {
        return None;
    }
    Some((i32::try_from(year).ok()?, month, day))
}

fn parse_time(text: &str) -> Option<(u32, u32, u32, u32)> {
    let mut parts = text.split(':');
    let hour = parse_digits(parts.next()?, 2)?;
    let minute = parse_digits(parts.next()?, 2)?;
    let second = parts.next()?;
    if parts.next().is_some() {
        return None;
    }
    let (second, fraction) = match second.split_once('.') {
        Some((second, fraction)) => (second, Some(fraction)),
        None => (second, None),
    };
    let second = parse_digits(second, 2)?;
    let nanosecond = match fraction {
        Some(fraction) => {
            if fraction.is_empty()
                || fraction.len() > 9
                || !fraction.bytes().all(|byte| byte.is_ascii_digit())
            {
                return None;
            }
            format!("{fraction:0<9}").parse().ok()?
        }
        None => 0,
    };
    Some((hour, minute, second, nanosecond))
}

fn parse_digits(text: &str, max_digits: usize) -> Option<u32> {
    if text.is_empty() || text.len() > max_digits || !text.bytes().all(|byte| byte.is_ascii_digit())
    {
        return None;
    }
    text.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn timestamp(nanosecond: u32) -> TimestampValue {
        TimestampValue {
            year: 2023,
            month: 1,
            day: 15,
            hour: 10,
            minute: 30,
            second: 0,
            nanosecond,
        }
    }

    fn bytes(conversion: Conversion<'_>) -> Vec<u8> {
        match conversion.data {
            TargetData::Fixed(bytes) => bytes.as_slice().to_vec(),
            other => panic!("expected a fixed target, got {other:?}"),
        }
    }

    #[test]
    fn timestamp_struct_matches_the_capture() {
        let conversion = timestamp_to_fixed(&timestamp(0), SQL_C_TYPE_TIMESTAMP).unwrap();
        assert_eq!(conversion.warning, None);
        assert_eq!(
            bytes(conversion),
            [
                0xe7, 0x07, 0x01, 0x00, 0x0f, 0x00, 0x0a, 0x00, 0x1e, 0x00, 0, 0, 0, 0, 0, 0
            ]
        );
    }

    #[test]
    fn date_struct_matches_the_capture_with_time_truncation() {
        let conversion = timestamp_to_fixed(&timestamp(0), SQL_C_TYPE_DATE).unwrap();
        assert_eq!(conversion.warning, Some("01S07"));
        assert_eq!(bytes(conversion), [0xe7, 0x07, 0x01, 0x00, 0x0f, 0x00]);
    }

    #[test]
    fn date_ignores_a_zero_time() {
        let mut value = timestamp(0);
        value.hour = 0;
        value.minute = 0;
        value.second = 0;
        let conversion = timestamp_to_fixed(&value, SQL_C_TYPE_DATE).unwrap();
        assert_eq!(conversion.warning, None);
    }

    #[test]
    fn time_struct_discards_the_date_and_any_fraction() {
        let conversion = timestamp_to_fixed(&timestamp(0), SQL_C_TYPE_TIME).unwrap();
        assert_eq!(conversion.warning, None);
        assert_eq!(bytes(conversion), [10, 0, 30, 0, 0, 0]);

        let conversion = timestamp_to_fixed(&timestamp(1), SQL_C_TYPE_TIME).unwrap();
        assert_eq!(conversion.warning, Some("01S07"));
        assert_eq!(bytes(conversion), [10, 0, 30, 0, 0, 0]);
    }

    #[test]
    fn timestamp_struct_keeps_the_wire_nanoseconds() {
        let conversion = timestamp_to_fixed(&timestamp(123_456_789), SQL_C_TYPE_TIMESTAMP).unwrap();
        assert_eq!(conversion.warning, None);
        assert_eq!(&bytes(conversion)[12..], &123_456_789_u32.to_le_bytes());
    }

    #[test]
    fn numeric_targets_from_timestamp_are_restricted() {
        for target in [-16, 8, 7, -7, -26] {
            assert_eq!(
                timestamp_to_fixed(&timestamp(0), target)
                    .unwrap_err()
                    .sql_state,
                "07006"
            );
        }
    }

    fn date() -> DateValue {
        DateValue {
            year: 2023,
            month: 1,
            day: 15,
        }
    }

    fn time(nanosecond: u32) -> TimeValue {
        TimeValue {
            hour: 10,
            minute: 30,
            second: 0,
            nanosecond,
        }
    }

    #[test]
    fn date_to_date_struct_has_no_warning() {
        let conversion = date_to_fixed(&date(), SQL_C_TYPE_DATE).unwrap();
        assert_eq!(conversion.warning, None);
        assert_eq!(bytes(conversion), [0xe7, 0x07, 0x01, 0x00, 0x0f, 0x00]);
    }

    #[test]
    fn date_to_timestamp_zeroes_the_time() {
        let conversion = date_to_fixed(&date(), SQL_C_TYPE_TIMESTAMP).unwrap();
        assert_eq!(conversion.warning, None);
        assert_eq!(
            bytes(conversion),
            [
                0xe7, 0x07, 0x01, 0x00, 0x0f, 0x00, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0
            ]
        );
    }

    #[test]
    fn date_to_time_or_numeric_is_07006() {
        for target in [SQL_C_TYPE_TIME, -16, 8, 7, -7] {
            assert_eq!(
                date_to_fixed(&date(), target).unwrap_err().sql_state,
                "07006",
                "target {target}"
            );
        }
    }

    #[test]
    fn time_to_time_struct_drops_a_nonzero_fraction_with_01s07() {
        let conversion = time_to_fixed(&time(0), SQL_C_TYPE_TIME).unwrap();
        assert_eq!(conversion.warning, None);
        assert_eq!(bytes(conversion), [0x0a, 0x00, 0x1e, 0x00, 0, 0]);

        let conversion = time_to_fixed(&time(123_456_700), SQL_C_TYPE_TIME).unwrap();
        assert_eq!(conversion.warning, Some("01S07"));
        assert_eq!(bytes(conversion), [0x0a, 0x00, 0x1e, 0x00, 0, 0]);
    }

    #[test]
    fn time_to_timestamp_uses_the_current_date_and_zero_fraction() {
        // The conversion reads the clock itself, so accept the date captured
        // on either side of the call; a midnight crossing cannot flake.
        let before = super::super::parameter::current_date();
        let conversion = time_to_fixed(&time(123_456_700), SQL_C_TYPE_TIMESTAMP).unwrap();
        let after = super::super::parameter::current_date();
        assert_eq!(conversion.warning, None);
        let bytes = bytes(conversion);
        let prefix = &bytes[..6];
        assert!(
            prefix == &date_prefix(before)[..] || prefix == &date_prefix(after)[..],
            "date prefix {prefix:?} is neither {before:?} nor {after:?}"
        );
        assert_eq!(&bytes[6..12], &[0x0a, 0x00, 0x1e, 0x00, 0, 0]);
        assert_eq!(&bytes[12..], &[0, 0, 0, 0]);
    }

    #[test]
    fn time_to_date_or_numeric_is_07006() {
        for target in [SQL_C_TYPE_DATE, -16, 8, 7, -7] {
            assert_eq!(
                time_to_fixed(&time(0), target).unwrap_err().sql_state,
                "07006",
                "target {target}"
            );
        }
    }

    #[test]
    fn character_text_parses_to_each_structure() {
        assert_eq!(
            bytes(text_to_fixed("2023-01-15", SQL_C_TYPE_DATE).unwrap()),
            [0xe7, 0x07, 0x01, 0x00, 0x0f, 0x00]
        );
        assert_eq!(
            bytes(text_to_fixed("10:30:00", SQL_C_TYPE_TIME).unwrap()),
            [10, 0, 30, 0, 0, 0]
        );
        assert_eq!(
            bytes(text_to_fixed("2023-01-15 10:30:00", SQL_C_TYPE_TIMESTAMP).unwrap()),
            [
                0xe7, 0x07, 0x01, 0x00, 0x0f, 0x00, 0x0a, 0x00, 0x1e, 0x00, 0, 0, 0, 0, 0, 0
            ]
        );

        let conversion = text_to_fixed("2023-01-15 10:30:00", SQL_C_TYPE_DATE).unwrap();
        assert_eq!(conversion.warning, Some("01S07"));
        assert_eq!(bytes(conversion), [0xe7, 0x07, 0x01, 0x00, 0x0f, 0x00]);
    }

    #[test]
    fn character_text_mismatched_temporal_kind_is_22018() {
        assert_eq!(
            text_to_fixed("10:30:00", SQL_C_TYPE_DATE)
                .unwrap_err()
                .sql_state,
            "22018"
        );
        assert_eq!(
            text_to_fixed("2023-01-15", SQL_C_TYPE_TIME)
                .unwrap_err()
                .sql_state,
            "22018"
        );
    }

    #[test]
    fn character_timestamp_text_converts_to_every_temporal_target() {
        let conversion = text_to_fixed("2023-01-15 10:30:00", SQL_C_TYPE_DATE).unwrap();
        assert_eq!(conversion.warning, Some("01S07"));
        assert_eq!(bytes(conversion), [0xe7, 0x07, 0x01, 0x00, 0x0f, 0x00]);

        let conversion = text_to_fixed("2023-01-15 10:30:00", SQL_C_TYPE_TIME).unwrap();
        assert_eq!(conversion.warning, None);
        assert_eq!(bytes(conversion), [0x0a, 0x00, 0x1e, 0x00, 0, 0]);

        let conversion = text_to_fixed("2023-01-15 10:30:00", SQL_C_TYPE_TIMESTAMP).unwrap();
        assert_eq!(conversion.warning, None);
        assert_eq!(
            bytes(conversion),
            [
                0xe7, 0x07, 0x01, 0x00, 0x0f, 0x00, 0x0a, 0x00, 0x1e, 0x00, 0, 0, 0, 0, 0, 0
            ]
        );
    }

    fn date_prefix(date: (i32, u32, u32)) -> Vec<u8> {
        let (year, month, day) = date;
        let mut prefix = Vec::with_capacity(6);
        prefix.extend_from_slice(&(year as i16).to_le_bytes());
        prefix.extend_from_slice(&(month as u16).to_le_bytes());
        prefix.extend_from_slice(&(day as u16).to_le_bytes());
        prefix
    }

    #[test]
    fn character_time_only_text_to_timestamp_uses_the_current_date() {
        // The conversion reads the clock itself, so accept the date captured
        // on either side of the call; a midnight crossing cannot flake.
        let before = super::super::parameter::current_date();
        let conversion = text_to_fixed("10:30:00", SQL_C_TYPE_TIMESTAMP).unwrap();
        let after = super::super::parameter::current_date();
        assert_eq!(conversion.warning, None);
        let bytes = bytes(conversion);
        let prefix = &bytes[..6];
        assert!(
            prefix == &date_prefix(before)[..] || prefix == &date_prefix(after)[..],
            "date prefix {prefix:?} is neither {before:?} nor {after:?}"
        );
        assert_eq!(&bytes[6..12], &[0x0a, 0x00, 0x1e, 0x00, 0, 0]);
        assert_eq!(&bytes[12..], &[0, 0, 0, 0]);
        assert_ne!(prefix, &[0xb2, 0x07, 0x01, 0x00, 0x01, 0x00]);
    }

    #[test]
    fn character_date_only_text_to_timestamp_is_midnight() {
        let conversion = text_to_fixed("2023-01-15", SQL_C_TYPE_TIMESTAMP).unwrap();
        assert_eq!(conversion.warning, None);
        assert_eq!(
            bytes(conversion),
            [
                0xe7, 0x07, 0x01, 0x00, 0x0f, 0x00, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0
            ]
        );
    }

    #[test]
    fn invalid_character_datetime_text_is_22007() {
        for (text, target) in [
            ("2023-13-45", SQL_C_TYPE_TIMESTAMP),
            ("2023-02-29", SQL_C_TYPE_DATE),
            ("25:00:00", SQL_C_TYPE_TIME),
            ("not a date", SQL_C_TYPE_TIMESTAMP),
        ] {
            assert_eq!(
                text_to_fixed(text, target).unwrap_err().sql_state,
                "22007",
                "{text}"
            );
        }
    }

    #[test]
    fn conversion_diagnostics_do_not_echo_the_source_temporal() {
        const SENTINEL: &str = "s3cr3t-value";
        let error = text_to_fixed(SENTINEL, SQL_C_TYPE_TIMESTAMP).expect_err("invalid datetime");
        assert_eq!(error.sql_state, "22007");
        assert!(!error.message.contains(SENTINEL), "{}", error.message);

        for (text, target) in [
            ("10:30:00", SQL_C_TYPE_DATE),
            ("2023-01-15", SQL_C_TYPE_TIME),
        ] {
            let error = text_to_fixed(text, target).expect_err("mismatched temporal kind");
            assert_eq!(error.sql_state, "22018", "text {text}");
            assert!(
                !error.message.contains(text),
                "text {text}: {}",
                error.message
            );
        }
    }
}
