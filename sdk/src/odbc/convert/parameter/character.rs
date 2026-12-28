use super::*;

/// Whether an SQL type is a character family target.
pub fn is_character_sql_type(sql_type: SQLSMALLINT) -> bool {
    matches!(
        sql_type,
        SQL_CHAR | SQL_VARCHAR | SQL_LONGVARCHAR | SQL_WCHAR | SQL_WVARCHAR | SQL_WLONGVARCHAR
    )
}
/// Read a character parameter's bytes. `unit` is 1 for `SQL_C_CHAR` and 2 for
/// `SQL_C_WCHAR` (the length indicator is in bytes for both).
///
/// # Safety
///
/// The caller guarantees the buffer is readable for the length the indicator
/// describes, or NUL-terminated when the indicator is `SQL_NTS`.
pub(super) unsafe fn character_bytes(
    pointer: *const u8,
    indicator: SQLLEN,
    buffer_length: SQLLEN,
    unit: usize,
) -> Result<Vec<u8>, ConvertError> {
    if indicator == SQLLEN::from(SQL_NTS) {
        let bounded = buffer_length > 0;
        let cap = if bounded {
            (buffer_length as usize).min(MAX_PARAMETER_BYTES)
        } else {
            MAX_PARAMETER_BYTES
        };
        let mut length = 0usize;
        while length + unit <= cap {
            // SAFETY: forwarded from the caller; a NUL-terminated buffer is
            // readable through its terminator, and the bound above keeps the
            // scan within the caller's `buffer_length`.
            let terminated = (0..unit).all(|offset| unsafe { *pointer.add(length + offset) } == 0);
            if terminated {
                // SAFETY: `length` readable bytes precede the terminator.
                return Ok(unsafe { std::slice::from_raw_parts(pointer, length) }.to_vec());
            }
            length += unit;
        }
        if bounded && (buffer_length as usize) <= MAX_PARAMETER_BYTES {
            return Err(ConvertError::invalid_length(format!(
                "no NUL terminator within the bound buffer length {buffer_length}"
            )));
        }
        return Err(ConvertError::invalid_length(
            "parameter text is longer than 1 MiB",
        ));
    }

    if indicator < 0 {
        return Err(ConvertError::invalid_length(format!(
            "invalid parameter length indicator {indicator}"
        )));
    }
    let length = indicator as usize;
    if length > MAX_PARAMETER_BYTES {
        return Err(ConvertError::invalid_length(
            "parameter text is longer than 1 MiB",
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
pub(super) fn timestamp_value(timestamp: TimestampStruct) -> TimestampValue {
    TimestampValue {
        year: i32::from(timestamp.year),
        month: u32::from(timestamp.month),
        day: u32::from(timestamp.day),
        hour: u32::from(timestamp.hour),
        minute: u32::from(timestamp.minute),
        second: u32::from(timestamp.second),
        nanosecond: timestamp.fraction,
    }
}

pub(super) fn date_value(date: DateStruct) -> DateValue {
    DateValue {
        year: i32::from(date.year),
        month: u32::from(date.month),
        day: u32::from(date.day),
    }
}

pub(super) fn time_value(time: TimeStruct) -> TimeValue {
    TimeValue {
        hour: u32::from(time.hour),
        minute: u32::from(time.minute),
        second: u32::from(time.second),
        nanosecond: 0,
    }
}
/// Render a non-binary C value to a character target, rejecting an invalid
/// temporal structure with `22008` before it is rendered.
pub(super) fn character_target(
    input: &InputValue,
    binding: &ParameterBinding,
) -> Result<ValueKind, ConvertError> {
    // The interval character row tests the column against the type's display
    // length, not the rendered text's length, so it renders separately.
    if let InputValue::Interval(interval) = input {
        return interval_character_target(*interval, binding);
    }
    match input {
        InputValue::Date(date) => {
            if !valid_date(date) {
                return Err(datetime_overflow(
                    "a date parameter has an invalid calendar field",
                ));
            }
        }
        InputValue::Time(time) => {
            if !valid_time(time) {
                return Err(datetime_overflow(
                    "a time parameter has an invalid calendar field",
                ));
            }
        }
        InputValue::Timestamp(timestamp) if !valid_timestamp(timestamp) => {
            return Err(datetime_overflow(
                "a timestamp parameter has an invalid calendar field",
            ));
        }
        _ => {}
    }
    text_target(input, binding)
}

/// The date target rows: a character date/timestamp literal, a date structure,
/// or a timestamp structure with zero time. A binary source is handled by
/// [`binary_cell`].
pub(super) fn temporal_date_target(
    input: InputValue,
    binding: &ParameterBinding,
) -> Result<ValueKind, ConvertError> {
    let date = match input {
        InputValue::Text(text) => character_date_text(&text, binding)?,
        InputValue::Date(date) => {
            if !valid_date(&date) {
                return Err(ConvertError::invalid_datetime(
                    "a date parameter has an invalid calendar field",
                ));
            }
            date
        }
        InputValue::Timestamp(timestamp) => {
            let date = DateValue {
                year: timestamp.year,
                month: timestamp.month,
                day: timestamp.day,
            };
            if !valid_date(&date) {
                return Err(ConvertError::invalid_datetime(
                    "a timestamp parameter does not contain a valid date",
                ));
            }
            if timestamp.hour != 0
                || timestamp.minute != 0
                || timestamp.second != 0
                || timestamp.nanosecond != 0
            {
                return Err(datetime_overflow(
                    "a timestamp with a nonzero time cannot bind to a date parameter",
                ));
            }
            date
        }
        _ => {
            return Err(ConvertError::restricted(
                "only a character, date, or timestamp C value can bind to a date parameter",
            ));
        }
    };
    Ok(ValueKind::Date(date))
}

/// The time target rows: a character time/timestamp literal, a time structure,
/// or a timestamp structure with zero fractional seconds (its date is ignored).
pub(super) fn temporal_time_target(
    input: InputValue,
    binding: &ParameterBinding,
) -> Result<ValueKind, ConvertError> {
    let time = match input {
        InputValue::Text(text) => character_time_text(&text, binding)?,
        InputValue::Time(time) => {
            if !valid_time(&time) {
                return Err(ConvertError::invalid_datetime(
                    "a time parameter has an invalid calendar field",
                ));
            }
            time
        }
        InputValue::Timestamp(timestamp) => {
            let time = TimeValue {
                hour: timestamp.hour,
                minute: timestamp.minute,
                second: timestamp.second,
                nanosecond: timestamp.nanosecond,
            };
            if !valid_time(&time) {
                return Err(ConvertError::invalid_datetime(
                    "a timestamp parameter does not contain a valid time",
                ));
            }
            if timestamp.nanosecond != 0 {
                return Err(datetime_overflow(
                    "a timestamp with fractional seconds cannot bind to a time parameter",
                ));
            }
            TimeValue {
                nanosecond: 0,
                ..time
            }
        }
        _ => {
            return Err(ConvertError::restricted(
                "only a character, time, or timestamp C value can bind to a time parameter",
            ));
        }
    };
    Ok(ValueKind::Time(time))
}

/// The timestamp target rows: a character literal, a timestamp structure, a date
/// structure (time zero), or a time structure (current date, zero fraction).
pub(super) fn temporal_timestamp_target(
    input: InputValue,
    binding: &ParameterBinding,
) -> Result<ValueKind, ConvertError> {
    let timestamp = match input {
        InputValue::Text(text) => timestamp_text(&text, binding)?,
        InputValue::Timestamp(timestamp) => {
            if !valid_timestamp(&timestamp) {
                return Err(ConvertError::invalid_datetime(
                    "a timestamp parameter has an invalid calendar field",
                ));
            }
            if fraction_truncated(timestamp.nanosecond, binding.decimal_digits) {
                return Err(datetime_overflow(
                    "timestamp fractional seconds are truncated at the bound precision",
                ));
            }
            timestamp
        }
        InputValue::Date(date) => {
            if !valid_date(&date) {
                return Err(ConvertError::invalid_datetime(
                    "a date parameter has an invalid calendar field",
                ));
            }
            TimestampValue {
                year: date.year,
                month: date.month,
                day: date.day,
                hour: 0,
                minute: 0,
                second: 0,
                nanosecond: 0,
            }
        }
        InputValue::Time(time) => {
            if !valid_time(&time) {
                return Err(ConvertError::invalid_datetime(
                    "a time parameter has an invalid calendar field",
                ));
            }
            let (year, month, day) = current_date();
            TimestampValue {
                year,
                month,
                day,
                hour: time.hour,
                minute: time.minute,
                second: time.second,
                nanosecond: 0,
            }
        }
        _ => {
            return Err(ConvertError::restricted(
                "only a character, date, time, or timestamp C value can bind to a timestamp parameter",
            ));
        }
    };
    Ok(ValueKind::Timestamp(timestamp))
}

/// Whether a timestamp structure's nanoseconds have digits below the bound
/// seconds precision; the C to SQL: Timestamp table reports the truncation as
/// `22008`.
pub(super) fn fraction_truncated(nanosecond: u32, decimal_digits: SQLLEN) -> bool {
    let precision = usize::try_from(decimal_digits.max(0)).unwrap_or(0);
    if precision >= 9 {
        return false;
    }
    let unit = 10u32.pow((9 - precision) as u32);
    !nanosecond.is_multiple_of(unit)
}

/// Convert character text to a date target. A date literal and a timestamp
/// literal with zero time are accepted; a nonzero time portion is `22008`, an
/// invalid literal or calendar field is `22018`, and text longer than the bound
/// column is the host's driver-defined `22001`.
pub(super) fn character_date_text(
    text: &str,
    binding: &ParameterBinding,
) -> Result<DateValue, ConvertError> {
    let trimmed = text.trim();
    let invalid = || {
        ConvertError::invalid_character("parameter text is not a valid date or timestamp literal")
    };

    let date = if let Some((date_part, time_part)) = trimmed.split_once(' ') {
        if time_part.contains(' ') {
            return Err(invalid());
        }
        let (year, month, day) = parse_date(date_part).ok_or_else(invalid)?;
        let date = DateValue { year, month, day };
        if !valid_date(&date) {
            return Err(invalid());
        }
        let (hour, minute, second, fraction) = parse_time(time_part).ok_or_else(invalid)?;
        if !valid_time(&TimeValue {
            hour,
            minute,
            second,
            nanosecond: 0,
        }) {
            return Err(invalid());
        }
        let nonzero_fraction =
            fraction.is_some_and(|digits| digits.bytes().any(|byte| byte != b'0'));
        if hour != 0 || minute != 0 || second != 0 || nonzero_fraction {
            return Err(datetime_overflow(
                "a timestamp literal with a nonzero time cannot bind to a date parameter",
            ));
        }
        date
    } else if trimmed.contains('-') {
        let (year, month, day) = parse_date(trimmed).ok_or_else(invalid)?;
        let date = DateValue { year, month, day };
        if !valid_date(&date) {
            return Err(invalid());
        }
        date
    } else {
        return Err(invalid());
    };

    check_character_length(trimmed, binding)?;
    Ok(date)
}

/// Convert character text to a time target. A time literal is accepted
/// whatever its fractional seconds (the fraction is part of the literal); a
/// timestamp literal with a nonzero fraction is `22008`, an invalid literal or
/// calendar field is `22018`, and text longer than the bound column is the
/// host's driver-defined `22001`.
pub(super) fn character_time_text(
    text: &str,
    binding: &ParameterBinding,
) -> Result<TimeValue, ConvertError> {
    let trimmed = text.trim();
    let invalid = || {
        ConvertError::invalid_character("parameter text is not a valid time or timestamp literal")
    };

    let (time, length_text) = if let Some((date_part, time_part)) = trimmed.split_once(' ') {
        if time_part.contains(' ') {
            return Err(invalid());
        }
        let (year, month, day) = parse_date(date_part).ok_or_else(invalid)?;
        if !valid_date(&DateValue { year, month, day }) {
            return Err(invalid());
        }
        let (hour, minute, second, fraction) = parse_time(time_part).ok_or_else(invalid)?;
        if !valid_time(&TimeValue {
            hour,
            minute,
            second,
            nanosecond: 0,
        }) {
            return Err(invalid());
        }
        // The C to SQL: Character time row treats any nonzero fractional
        // seconds in a timestamp literal as `22008`, whatever the precision.
        if fraction.is_some_and(|digits| digits.bytes().any(|byte| byte != b'0')) {
            return Err(datetime_overflow(
                "a timestamp literal with fractional seconds cannot bind to a time parameter",
            ));
        }
        (
            TimeValue {
                hour,
                minute,
                second,
                nanosecond: 0,
            },
            trimmed,
        )
    } else if trimmed.contains(':') {
        let (hour, minute, second, fraction) = parse_time(trimmed).ok_or_else(invalid)?;
        if !valid_time(&TimeValue {
            hour,
            minute,
            second,
            nanosecond: 0,
        }) {
            return Err(invalid());
        }
        (
            TimeValue {
                hour,
                minute,
                second,
                nanosecond: literal_nanoseconds(fraction),
            },
            // A time literal's fraction is part of the literal, so the
            // driver-defined over-length rule measures the `hh:mm:ss` base.
            &trimmed[..8],
        )
    } else {
        return Err(invalid());
    };

    check_character_length(length_text, binding)?;
    Ok(time)
}

/// Apply the host's driver-defined right-truncation rule to character data
/// converted to a datetime target: the trimmed text longer than `ColumnSize` is
/// `22001`.
pub(super) fn check_character_length(
    trimmed: &str,
    binding: &ParameterBinding,
) -> Result<(), ConvertError> {
    let limit = binding.column_size;
    if limit > 0 {
        let length = trimmed.chars().count();
        if length > limit as usize {
            return Err(ConvertError::right_truncation(format!(
                "parameter text is {length} characters but the column holds {limit}"
            )));
        }
    }
    Ok(())
}
pub(super) fn text_target(
    input: &InputValue,
    binding: &ParameterBinding,
) -> Result<ValueKind, ConvertError> {
    character_text(text_form(input)?, binding)
}

/// Apply the character-target right-truncation rule to rendered text: data
/// longer than the column length is `22001` and is not sent.
pub(super) fn character_text(
    text: String,
    binding: &ParameterBinding,
) -> Result<ValueKind, ConvertError> {
    let limit = binding.column_size;
    if limit > 0 {
        let wide = matches!(
            binding.parameter_type,
            SQL_WCHAR | SQL_WVARCHAR | SQL_WLONGVARCHAR
        );
        let length = if wide {
            text.chars().count()
        } else {
            text.len()
        };
        // The reference's character table: data longer than the column length
        // is `22001` and is not sent.
        if length > limit as usize {
            return Err(ConvertError::right_truncation(format!(
                "parameter text is {length} characters but the column holds {limit}"
            )));
        }
    }
    Ok(ValueKind::Text(text))
}

pub(super) fn text_form(input: &InputValue) -> Result<String, ConvertError> {
    Ok(match input {
        InputValue::Text(text) => text.clone(),
        InputValue::Integer(integer) => integer.to_string(),
        InputValue::Unsigned(integer) => integer.to_string(),
        InputValue::Double(double) => {
            if !double.is_finite() {
                return Err(ConvertError::invalid_character(
                    "a non-finite approximate value is not a numeric literal",
                ));
            }
            double.to_string()
        }
        InputValue::Bit(bit) => if *bit { "1" } else { "0" }.to_owned(),
        // The `SQL_C_NUMERIC` path renders its text through
        // [`numeric_target`] after the family and value checks.
        InputValue::Numeric(_) => {
            return Err(ConvertError::restricted(
                "a numeric value is rendered by the numeric target path",
            ));
        }
        InputValue::Date(date) => format!("{:04}-{:02}-{:02}", date.year, date.month, date.day),
        InputValue::Time(time) => {
            format!("{:02}:{:02}:{:02}", time.hour, time.minute, time.second)
        }
        InputValue::Timestamp(timestamp) => render_timestamp(timestamp),
        InputValue::Binary(_) => {
            return Err(ConvertError::restricted(
                "binary data cannot bind to a character parameter",
            ));
        }
        InputValue::Guid(_) => {
            return Err(ConvertError::restricted(
                "a GUID value is rendered by the GUID target path",
            ));
        }
        InputValue::Interval(_) => {
            return Err(ConvertError::restricted(
                "an interval value is rendered by the interval target path",
            ));
        }
    })
}

pub(super) fn render_timestamp(timestamp: &TimestampValue) -> String {
    let base = format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02}",
        timestamp.year,
        timestamp.month,
        timestamp.day,
        timestamp.hour,
        timestamp.minute,
        timestamp.second
    );
    if timestamp.nanosecond == 0 {
        base
    } else {
        format!("{base}.{:09}", timestamp.nanosecond)
    }
}
/// Convert character data to a timestamp. An ODBC-timestamp-literal, an
/// ODBC-date-literal (time zero), and an ODBC-time-literal (current date) are
/// accepted; fractional seconds beyond the binding's `DecimalDigits` are
/// `22008` for a timestamp literal, while a time literal's fraction is part of
/// the literal and is not truncated. A malformed literal or invalid calendar
/// field is `22018`.
pub(super) fn timestamp_text(
    text: &str,
    binding: &ParameterBinding,
) -> Result<TimestampValue, ConvertError> {
    let trimmed = text.trim();
    let invalid = || {
        ConvertError::invalid_character(
            "parameter text is not a valid date, time, or timestamp literal",
        )
    };

    let (year, month, day, hour, minute, second, nanosecond, length_text) =
        if let Some((date_part, time_part)) = trimmed.split_once(' ') {
            if time_part.contains(' ') {
                return Err(invalid());
            }
            let (year, month, day) = parse_date(date_part).ok_or_else(invalid)?;
            let (hour, minute, second, fraction) = parse_time(time_part).ok_or_else(invalid)?;
            (
                year,
                month,
                day,
                hour,
                minute,
                second,
                fraction_nanoseconds(fraction, binding)?,
                trimmed,
            )
        } else if trimmed.contains('-') {
            let (year, month, day) = parse_date(trimmed).ok_or_else(invalid)?;
            (year, month, day, 0, 0, 0, 0, trimmed)
        } else if trimmed.contains(':') {
            let (hour, minute, second, fraction) = parse_time(trimmed).ok_or_else(invalid)?;
            let (year, month, day) = current_date();
            (
                year,
                month,
                day,
                hour,
                minute,
                second,
                literal_nanoseconds(fraction),
                // A time literal's fraction is part of the literal, so the
                // driver-defined over-length rule measures the `hh:mm:ss` base.
                &trimmed[..8],
            )
        } else {
            return Err(invalid());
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
    if !valid_timestamp(&timestamp) {
        return Err(invalid());
    }
    check_character_length(length_text, binding)?;
    Ok(timestamp)
}

/// Parse an ODBC-date-value (`yyyy-mm-dd`) with the grammar's fixed widths.
pub(super) fn parse_date(text: &str) -> Option<(i32, u32, u32)> {
    let bytes = text.as_bytes();
    if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
        return None;
    }
    let year = i32::try_from(parse_digits(&bytes[0..4])?).ok()?;
    Some((
        year,
        parse_digits(&bytes[5..7])?,
        parse_digits(&bytes[8..10])?,
    ))
}

/// Parse an ODBC-time-value (`hh:mm:ss[.f...]`) and return its optional
/// fractional-seconds digits.
pub(super) fn parse_time(text: &str) -> Option<(u32, u32, u32, Option<&str>)> {
    let bytes = text.as_bytes();
    if bytes.len() < 8 || bytes[2] != b':' || bytes[5] != b':' {
        return None;
    }
    let hour = parse_digits(&bytes[0..2])?;
    let minute = parse_digits(&bytes[3..5])?;
    let second = parse_digits(&bytes[6..8])?;
    let fraction = if bytes.len() == 8 {
        None
    } else if bytes[8] == b'.' && bytes.len() > 9 {
        let digits = text.get(9..)?;
        if !digits.bytes().all(|byte| byte.is_ascii_digit()) {
            return None;
        }
        Some(digits)
    } else {
        return None;
    };
    Some((hour, minute, second, fraction))
}

/// Parse a fixed-width run of ASCII decimal digits.
pub(super) fn parse_digits(bytes: &[u8]) -> Option<u32> {
    let mut value = 0u32;
    for &byte in bytes {
        if !byte.is_ascii_digit() {
            return None;
        }
        value = value * 10 + u32::from(byte - b'0');
    }
    Some(value)
}

/// Pad fractional-seconds digits to the wire's nanoseconds, rejecting a
/// fraction longer than the binding's precision (or than nanoseconds can hold).
pub(super) fn fraction_nanoseconds(
    fraction: Option<&str>,
    binding: &ParameterBinding,
) -> Result<u32, ConvertError> {
    let Some(digits) = fraction else {
        return Ok(0);
    };
    let precision = usize::try_from(binding.decimal_digits.max(0))
        .unwrap_or(0)
        .min(9);
    if digits.len() > precision {
        return Err(fractional_truncation(format!(
            "timestamp text has {} fractional digits but the precision is {precision}",
            digits.len()
        )));
    }
    let mut nanosecond = 0u32;
    for position in 0..9 {
        let digit = digits
            .as_bytes()
            .get(position)
            .map_or(0, |byte| u32::from(byte - b'0'));
        nanosecond = nanosecond * 10 + digit;
    }
    Ok(nanosecond)
}

/// Parse a time-literal's fractional seconds. The fraction is part of the
/// literal, and neither C to SQL table defines a time-literal truncation state,
/// so at most nine digits are kept and any beyond are ignored.
pub(super) fn literal_nanoseconds(fraction: Option<&str>) -> u32 {
    let mut nanosecond = 0u32;
    for position in 0..9 {
        let digit = fraction
            .and_then(|digits| digits.as_bytes().get(position))
            .map_or(0, |byte| u32::from(byte - b'0'));
        nanosecond = nanosecond * 10 + digit;
    }
    nanosecond
}

pub(super) fn fractional_truncation(message: impl Into<String>) -> ConvertError {
    datetime_overflow(message)
}

/// A datetime field overflow (`22008`): a valid datetime value that the target
/// cannot represent without truncating a field.
pub(super) fn datetime_overflow(message: impl Into<String>) -> ConvertError {
    ConvertError {
        sql_state: "22008",
        message: message.into(),
    }
}

/// The current UTC date, used for an ODBC-time-literal's driver-defined date
/// and for the date of time-only text converted to a timestamp.
pub(in crate::odbc::convert) fn current_date() -> (i32, u32, u32) {
    let days = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| (elapsed.as_secs() / 86_400) as i64)
        .unwrap_or(0);
    civil_date_from_days(days)
}

/// Convert days since 1970-01-01 to a proleptic Gregorian date.
pub(super) fn civil_date_from_days(days_since_epoch: i64) -> (i32, u32, u32) {
    let shifted = days_since_epoch + 719_468;
    let era = if shifted >= 0 {
        shifted
    } else {
        shifted - 146_096
    } / 146_097;
    let day_of_era = (shifted - era * 146_097) as u64;
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let year = year_of_era as i64 + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_prime = (5 * day_of_year + 2) / 153;
    let day = (day_of_year - (153 * month_prime + 2) / 5 + 1) as u32;
    let month_prime = if month_prime < 10 {
        month_prime + 3
    } else {
        month_prime - 9
    } as u32;
    let year = if month_prime <= 2 { year + 1 } else { year };
    (year as i32, month_prime, day)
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

    fn wide_bytes(text: &str) -> Vec<u8> {
        text.encode_utf16().flat_map(u16::to_le_bytes).collect()
    }

    #[test]
    fn nts_character_text_within_the_bound_succeeds() {
        let mut ansi = b"text\0".to_vec();
        let mut indicator: SQLLEN = SQLLEN::from(SQL_NTS);
        let mut apd = binding(SQL_C_CHAR, SQL_VARCHAR);
        apd.value = ansi.as_mut_ptr() as usize;
        apd.buffer_length = ansi.len() as SQLLEN;
        apd.indicator = (&mut indicator as *mut SQLLEN) as usize;
        // SAFETY: the value buffer is NUL-terminated within its bound length.
        let parameters = unsafe { parameter_values(&[(1, apd)]) }.expect("bounded NTS");
        assert_eq!(
            kind_of(&parameters[0]),
            &value::Kind::Text("text".to_owned())
        );

        let mut wide = wide_bytes("wide");
        wide.extend_from_slice(&[0, 0]);
        let mut indicator: SQLLEN = SQLLEN::from(SQL_NTS);
        let mut apd = binding(SQL_C_WCHAR, SQL_VARCHAR);
        apd.value = wide.as_mut_ptr() as usize;
        apd.buffer_length = wide.len() as SQLLEN;
        apd.indicator = (&mut indicator as *mut SQLLEN) as usize;
        // SAFETY: the value buffer is NUL-terminated within its bound length.
        let parameters = unsafe { parameter_values(&[(1, apd)]) }.expect("bounded wide NTS");
        assert_eq!(
            kind_of(&parameters[0]),
            &value::Kind::Text("wide".to_owned())
        );
    }

    #[test]
    fn nts_character_text_without_a_terminator_in_the_bound_is_hy090() {
        // The NUL sits one byte past the bound; it must not be read.
        let mut ansi = b"abcd\0".to_vec();
        let mut indicator: SQLLEN = SQLLEN::from(SQL_NTS);
        let mut apd = binding(SQL_C_CHAR, SQL_VARCHAR);
        apd.value = ansi.as_mut_ptr() as usize;
        apd.buffer_length = 4;
        apd.indicator = (&mut indicator as *mut SQLLEN) as usize;
        // SAFETY: the buffer holds at least `buffer_length` bytes.
        let error = unsafe { parameter_values(&[(1, apd)]) }.expect_err("unbounded NTS");
        assert_eq!(error.sql_state, "HY090");
        assert!(
            error.message.contains("no NUL terminator"),
            "{}",
            error.message
        );
    }

    #[test]
    fn nts_wide_text_without_a_terminator_in_the_bound_is_hy090() {
        // Even bound: the two-byte terminator starts just past it.
        let mut wide = wide_bytes("ab");
        wide.extend_from_slice(&[0, 0]);
        let mut indicator: SQLLEN = SQLLEN::from(SQL_NTS);
        let mut apd = binding(SQL_C_WCHAR, SQL_VARCHAR);
        apd.value = wide.as_mut_ptr() as usize;
        apd.buffer_length = 4;
        apd.indicator = (&mut indicator as *mut SQLLEN) as usize;
        // SAFETY: the buffer holds at least `buffer_length` bytes.
        let error = unsafe { parameter_values(&[(1, apd)]) }.expect_err("even bound");
        assert_eq!(error.sql_state, "HY090");
        assert!(
            error.message.contains("no NUL terminator"),
            "{}",
            error.message
        );

        // Odd bound: a full two-byte unit no longer fits, so the terminator
        // past it must not be read.
        let mut indicator: SQLLEN = SQLLEN::from(SQL_NTS);
        let mut apd = binding(SQL_C_WCHAR, SQL_VARCHAR);
        apd.value = wide.as_mut_ptr() as usize;
        apd.buffer_length = 5;
        apd.indicator = (&mut indicator as *mut SQLLEN) as usize;
        // SAFETY: the buffer holds at least `buffer_length` bytes.
        let error = unsafe { parameter_values(&[(1, apd)]) }.expect_err("odd bound");
        assert_eq!(error.sql_state, "HY090");
        assert!(
            error.message.contains("no NUL terminator"),
            "{}",
            error.message
        );
    }

    #[test]
    fn nts_character_with_zero_buffer_length_scans_to_the_terminator() {
        let mut ansi = b"text\0".to_vec();
        let mut indicator: SQLLEN = SQLLEN::from(SQL_NTS);
        let mut apd = binding(SQL_C_CHAR, SQL_VARCHAR);
        apd.value = ansi.as_mut_ptr() as usize;
        apd.buffer_length = 0;
        apd.indicator = (&mut indicator as *mut SQLLEN) as usize;
        // SAFETY: the value buffer is NUL-terminated.
        let parameters = unsafe { parameter_values(&[(1, apd)]) }.expect("unbounded NTS");
        assert_eq!(
            kind_of(&parameters[0]),
            &value::Kind::Text("text".to_owned())
        );

        let mut wide = wide_bytes("wide");
        wide.extend_from_slice(&[0, 0]);
        let mut indicator: SQLLEN = SQLLEN::from(SQL_NTS);
        let mut apd = binding(SQL_C_WCHAR, SQL_VARCHAR);
        apd.value = wide.as_mut_ptr() as usize;
        apd.buffer_length = 0;
        apd.indicator = (&mut indicator as *mut SQLLEN) as usize;
        // SAFETY: the value buffer is NUL-terminated in two-byte units.
        let parameters = unsafe { parameter_values(&[(1, apd)]) }.expect("unbounded wide NTS");
        assert_eq!(
            kind_of(&parameters[0]),
            &value::Kind::Text("wide".to_owned())
        );
    }

    #[test]
    fn nts_character_scan_past_the_cap_reports_the_one_mib_message() {
        let mut ansi = vec![b'a'; MAX_PARAMETER_BYTES + 1];

        // A bound above the cap still scans only the cap and reports 1 MiB.
        let mut indicator: SQLLEN = SQLLEN::from(SQL_NTS);
        let mut apd = binding(SQL_C_CHAR, SQL_VARCHAR);
        apd.value = ansi.as_mut_ptr() as usize;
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
        let mut apd = binding(SQL_C_CHAR, SQL_VARCHAR);
        apd.value = ansi.as_mut_ptr() as usize;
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
