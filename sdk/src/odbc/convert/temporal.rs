//! SQL timestamp to C date/time struct conversions.
//!
//! `SQL_C_TYPE_TIMESTAMP` is the 16-byte `SQL_TIMESTAMP_STRUCT`
//! (`i16 year, u16 month/day/hour/minute/second, u32 nanoseconds`),
//! `SQL_C_TYPE_DATE` is 6 bytes, and `SQL_C_TYPE_TIME` is 6 bytes. Fixed C
//! targets ignore `BufferLength`; the indicator is the struct size. The
//! timestamp struct carries nanoseconds unchanged; the date struct discards a
//! nonzero time and the time struct discards a nonzero fraction, each with
//! `01S07`.

use flex_odbc_proto::TimestampValue;

use super::types::{SQL_C_TYPE_DATE, SQL_C_TYPE_TIME, SQL_C_TYPE_TIMESTAMP};
use super::{Conversion, ConvertError, SQL_STATE_FRACTIONAL_TRUNCATION, TargetData};

fn fixed(bytes: Vec<u8>, warning: Option<&'static str>) -> Conversion {
    Conversion {
        data: TargetData::Fixed(bytes),
        warning,
    }
}

/// Convert a timestamp to `SQL_C_TYPE_TIMESTAMP`, `SQL_C_TYPE_DATE`, or
/// `SQL_C_TYPE_TIME`. Any other target has no defined conversion (`07006`).
pub fn timestamp_to_fixed(
    timestamp: &TimestampValue,
    target: i16,
) -> Result<Conversion, ConvertError> {
    match target {
        SQL_C_TYPE_TIMESTAMP => {
            let mut bytes = Vec::with_capacity(16);
            bytes.extend_from_slice(&(timestamp.year as i16).to_le_bytes());
            bytes.extend_from_slice(&(timestamp.month as u16).to_le_bytes());
            bytes.extend_from_slice(&(timestamp.day as u16).to_le_bytes());
            bytes.extend_from_slice(&(timestamp.hour as u16).to_le_bytes());
            bytes.extend_from_slice(&(timestamp.minute as u16).to_le_bytes());
            bytes.extend_from_slice(&(timestamp.second as u16).to_le_bytes());
            bytes.extend_from_slice(&timestamp.nanosecond.to_le_bytes());
            Ok(fixed(bytes, None))
        }
        SQL_C_TYPE_DATE => {
            let time_present = timestamp.hour != 0
                || timestamp.minute != 0
                || timestamp.second != 0
                || timestamp.nanosecond != 0;
            let mut bytes = Vec::with_capacity(6);
            bytes.extend_from_slice(&(timestamp.year as i16).to_le_bytes());
            bytes.extend_from_slice(&(timestamp.month as u16).to_le_bytes());
            bytes.extend_from_slice(&(timestamp.day as u16).to_le_bytes());
            Ok(fixed(
                bytes,
                time_present.then_some(SQL_STATE_FRACTIONAL_TRUNCATION),
            ))
        }
        SQL_C_TYPE_TIME => {
            let mut bytes = Vec::with_capacity(6);
            bytes.extend_from_slice(&(timestamp.hour as u16).to_le_bytes());
            bytes.extend_from_slice(&(timestamp.minute as u16).to_le_bytes());
            bytes.extend_from_slice(&(timestamp.second as u16).to_le_bytes());
            Ok(fixed(
                bytes,
                (timestamp.nanosecond != 0).then_some(SQL_STATE_FRACTIONAL_TRUNCATION),
            ))
        }
        _ => Err(ConvertError::restricted(format!(
            "SQL timestamp to C type {target} has no defined conversion"
        ))),
    }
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

    fn bytes(conversion: Conversion) -> Vec<u8> {
        match conversion.data {
            TargetData::Fixed(bytes) => bytes,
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
}
