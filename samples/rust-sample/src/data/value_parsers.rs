//! Field parsers for the fixture CSV files.

use crate::model::Timestamp;

pub(crate) fn parse_i64(value: &str, what: &str) -> Result<i64, String> {
    value
        .parse()
        .map_err(|error| format!("invalid {what} {value:?}: {error}"))
}

pub(crate) fn parse_f64(value: &str, what: &str) -> Result<f64, String> {
    let value = value.trim();
    let parsed: f64 = value
        .parse()
        .map_err(|error| format!("invalid {what} {value:?}: {error}"))?;
    if !parsed.is_finite() {
        return Err(format!("invalid {what} {value:?}: not finite"));
    }
    Ok(parsed)
}

pub(crate) fn parse_bool_field(value: &str, what: &str) -> Result<bool, String> {
    match value.trim().to_ascii_lowercase().as_str() {
        "true" | "1" => Ok(true),
        "false" | "0" => Ok(false),
        _ => Err(format!("invalid {what} {value:?}; expected true or false")),
    }
}

/// Parse `YYYY-MM-DDTHH:MM:SSZ` into components. The literal `Z` is dropped:
/// `SQL_TYPE_TIMESTAMP` has no time zone on the wire.
pub(crate) fn parse_timestamp(value: &str, what: &str) -> Result<Timestamp, String> {
    let value = value.trim();
    let bytes = value.as_bytes();
    let digits = |range: std::ops::Range<usize>| {
        bytes
            .get(range)
            .is_some_and(|part| part.iter().all(u8::is_ascii_digit))
    };
    let number = |start: usize, end: usize| {
        bytes
            .get(start..end)
            .and_then(|part| std::str::from_utf8(part).ok())
            .and_then(|part| part.parse::<u32>().ok())
    };

    let valid_shape = bytes.len() == 20
        && bytes[4] == b'-'
        && bytes[7] == b'-'
        && bytes[10] == b'T'
        && bytes[13] == b':'
        && bytes[16] == b':'
        && bytes[19] == b'Z'
        && digits(0..4)
        && digits(5..7)
        && digits(8..10)
        && digits(11..13)
        && digits(14..16)
        && digits(17..19);
    let year = number(0, 4);
    let month = number(5, 7);
    let day = number(8, 10);
    let valid_date = matches!(
        (year, month, day),
        (Some(year), Some(month), Some(day))
            if (1..=days_in_month(year, month)).contains(&day)
    );
    let valid_ranges = valid_date
        && number(11, 13).is_some_and(|hour| hour <= 23)
        && number(14, 16).is_some_and(|minute| minute <= 59)
        && number(17, 19).is_some_and(|second| second <= 59);

    if !valid_shape || !valid_ranges {
        return Err(format!(
            "invalid {what} {value:?}; expected YYYY-MM-DDTHH:MM:SSZ"
        ));
    }

    let (Some(year), Some(month), Some(day), Some(hour), Some(minute), Some(second)) = (
        year,
        month,
        day,
        number(11, 13),
        number(14, 16),
        number(17, 19),
    ) else {
        return Err(format!(
            "invalid {what} {value:?}; expected YYYY-MM-DDTHH:MM:SSZ"
        ));
    };
    Ok(Timestamp {
        year: i32::try_from(year).map_err(|_| format!("invalid {what} {value:?}"))?,
        month,
        day,
        hour,
        minute,
        second,
        nanosecond: 0,
    })
}

fn is_leap_year(year: u32) -> bool {
    year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400))
}

fn days_in_month(year: u32, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if is_leap_year(year) => 29,
        2 => 28,
        _ => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::parse_timestamp;

    #[test]
    fn rejects_impossible_calendar_dates() {
        assert!(parse_timestamp("2023-02-31T00:00:00Z", "created_at").is_err());
        assert!(parse_timestamp("2023-02-29T00:00:00Z", "created_at").is_err());
        assert!(parse_timestamp("1900-02-29T00:00:00Z", "created_at").is_err());
        assert!(parse_timestamp("2024-02-29T00:00:00Z", "created_at").is_ok());
        assert!(parse_timestamp("2000-02-29T00:00:00Z", "created_at").is_ok());
        assert!(parse_timestamp("2023-04-31T00:00:00Z", "created_at").is_err());
    }

    #[test]
    fn parses_timestamp_components_and_drops_the_z() {
        let timestamp = parse_timestamp("2023-01-15T10:30:05Z", "created_at").expect("valid");
        assert_eq!(timestamp.year, 2023);
        assert_eq!(timestamp.month, 1);
        assert_eq!(timestamp.day, 15);
        assert_eq!(timestamp.hour, 10);
        assert_eq!(timestamp.minute, 30);
        assert_eq!(timestamp.second, 5);
        assert_eq!(timestamp.nanosecond, 0);
    }
}
