use super::*;

/// Whether an SQL interval type is a single-field interval
/// (`SQL_INTERVAL_YEAR` through `SQL_INTERVAL_SECOND`, 101..=106).
pub(super) fn is_single_field_interval_sql_type(sql_type: SQLSMALLINT) -> bool {
    (101..=106).contains(&sql_type)
}

/// Whether an interval C type is a single-field interval
/// (`SQL_C_INTERVAL_YEAR` through `SQL_C_INTERVAL_SECOND`, 101..=106).
pub(super) fn is_single_field_interval_c_type(value_type: SQLSMALLINT) -> bool {
    (101..=106).contains(&value_type)
}
/// Decode the 28-byte `SQL_INTERVAL_STRUCT`: a 4-byte little-endian interval
/// type, a 2-byte little-endian sign, two bytes of padding, and the five 4-byte
/// little-endian semantic slots at offsets 8, 12, 16, 20, and 24. The interval
/// type field is ignored; the governing C `ValueType` is carried instead.
pub(super) fn decode_interval(
    bytes: &[u8; INTERVAL_STRUCT_LEN],
    value_type: SQLSMALLINT,
) -> IntervalInput {
    let sign = i16::from_le_bytes([bytes[4], bytes[5]]);
    let mut slots = [0u32; 5];
    for (index, slot) in slots.iter_mut().enumerate() {
        let offset = 8 + index * 4;
        *slot = u32::from_le_bytes([
            bytes[offset],
            bytes[offset + 1],
            bytes[offset + 2],
            bytes[offset + 3],
        ]);
    }
    IntervalInput {
        value_type,
        sign,
        slots,
    }
}

/// The interval class an interval C or SQL identifier names.
pub(super) fn interval_class(identifier: SQLSMALLINT) -> Option<IntervalClass> {
    match interval_type(identifier)? {
        // SQL_IS_YEAR, SQL_IS_MONTH, SQL_IS_YEAR_TO_MONTH.
        1 | 2 | 7 => Some(IntervalClass::YearMonth),
        // SQL_IS_DAY through SQL_IS_MINUTE_TO_SECOND.
        3..=6 | 8..=13 => Some(IntervalClass::DayTime),
        _ => None,
    }
}

/// The ordered semantic fields an interval identifier carries.
pub(super) fn interval_fields(identifier: SQLSMALLINT) -> Option<&'static [IntervalField]> {
    use IntervalField::{Day, Hour, Minute, Month, Second, Year};
    Some(match interval_type(identifier)? {
        1 => &[Year],
        2 => &[Month],
        3 => &[Day],
        4 => &[Hour],
        5 => &[Minute],
        6 => &[Second],
        7 => &[Year, Month],
        8 => &[Day, Hour],
        9 => &[Day, Hour, Minute],
        10 => &[Day, Hour, Minute, Second],
        11 => &[Hour, Minute],
        12 => &[Hour, Minute, Second],
        13 => &[Minute, Second],
        _ => return None,
    })
}

/// The union slot a semantic field occupies.
pub(super) fn interval_slot(field: IntervalField) -> usize {
    match field {
        IntervalField::Year | IntervalField::Day => 0,
        IntervalField::Month | IntervalField::Hour => 1,
        IntervalField::Minute => 2,
        IntervalField::Second => 3,
    }
}

/// The separator between two adjacent interval fields: `-` between year and
/// month, a space at the day/hour boundary, and `:` between the time fields.
pub(super) fn interval_separator(previous: IntervalField, next: IntervalField) -> char {
    match (previous, next) {
        (IntervalField::Year, IntervalField::Month) => '-',
        (IntervalField::Day, IntervalField::Hour) => ' ',
        _ => ':',
    }
}

/// Render an interval's value form: the leading field in its natural digits,
/// every trailing field two digits, the type's field separators, and a `.`
/// before the seconds fraction at `seconds_precision` digits. A nonzero sign
/// prefixes `-`. The reference defines this form for character-to-C only, so
/// the C-to-character text is the host's convention.
pub(super) fn render_interval(
    fields: &[IntervalField],
    sign: i16,
    slots: &[u32; 5],
    seconds_precision: usize,
) -> String {
    let mut text = String::new();
    if sign != 0 {
        text.push('-');
    }
    let mut previous = None;
    for (index, &field) in fields.iter().enumerate() {
        if let Some(previous) = previous {
            text.push(interval_separator(previous, field));
        }
        let value = slots[interval_slot(field)];
        if index == 0 {
            text.push_str(&value.to_string());
        } else {
            text.push_str(&format!("{value:02}"));
        }
        previous = Some(field);
    }
    if fields.contains(&IntervalField::Second) && seconds_precision > 0 {
        text.push('.');
        let fraction = slots[4] % 1_000_000_000;
        let digits = format!("{fraction:09}");
        text.push_str(&digits[..seconds_precision]);
    }
    text
}

/// The character display length the Interval Data Type Length rules fix at the
/// default leading precision 2 and seconds precision 6.
pub(super) fn interval_display_length(identifier: SQLSMALLINT) -> Option<usize> {
    let fields = interval_fields(identifier)?;
    let mut length = 2;
    for _ in fields.iter().skip(1) {
        length += 2 + 1;
    }
    if fields.contains(&IntervalField::Second) {
        length += 1 + 6;
    }
    Some(length)
}

/// Convert an interval C value to a character target. The character row tests
/// the target column length against the interval type's display length; the
/// length formula does not reserve the sign, so a negative value needs one more
/// column position. ANSI counts bytes and wide counts characters, and the
/// interval text is ASCII, so the two counts coincide.
pub(super) fn interval_character_target(
    interval: IntervalInput,
    binding: &ParameterBinding,
) -> Result<value::Kind, ConvertError> {
    let fields = interval_fields(interval.value_type)
        .ok_or_else(|| ConvertError::restricted("the C type is not an interval"))?;
    let text = render_interval(fields, interval.sign, &interval.slots, 6);
    let display = interval_display_length(interval.value_type)
        .ok_or_else(|| ConvertError::restricted("the C type is not an interval"))?;
    let required = display + usize::from(interval.sign != 0);
    let limit = binding.column_size;
    if limit < required as SQLLEN {
        return Err(ConvertError::right_truncation(format!(
            "interval text is {required} characters but the column holds {limit}"
        )));
    }
    Ok(value::Kind::Text(text))
}

/// The leading field of a single-field interval C value as a signed integer.
/// The `SECOND` fraction is dropped: the exact numeric row defines only
/// whole-digit truncation (`22003`).
pub(super) fn interval_leading_integer(interval: IntervalInput) -> Result<i64, ConvertError> {
    if !is_single_field_interval_c_type(interval.value_type) {
        return Err(ConvertError::restricted(
            "only a single-field interval C value binds to an exact numeric parameter",
        ));
    }
    let field = interval_fields(interval.value_type)
        .and_then(|fields| fields.first().copied())
        .ok_or_else(|| ConvertError::restricted("the C type is not an interval"))?;
    let magnitude = i64::from(interval.slots[interval_slot(field)]);
    Ok(if interval.sign != 0 {
        -magnitude
    } else {
        magnitude
    })
}

/// Convert an interval C value to a same-class interval SQL target. A source
/// field the target does not carry, a leading field beyond the target's leading
/// precision (the default 2), or a seconds fraction beyond the target's seconds
/// precision (the default 6) is a truncated field (`22015`).
///
/// The wire has no interval value variant, so the converted value is carried
/// host-locally as its rendered literal text; the `Parameter`'s SQL type still
/// identifies the interval.
pub(super) fn interval_target(
    input: &InputValue,
    binding: &ParameterBinding,
) -> Result<value::Kind, ConvertError> {
    let target_fields = interval_fields(binding.parameter_type)
        .ok_or_else(|| ConvertError::restricted("the SQL type is not an interval"))?;
    if let InputValue::Text(text) = input {
        return character_interval_target(text, binding, target_fields);
    }
    let InputValue::Interval(interval) = input else {
        return Err(ConvertError::restricted(
            "only character or interval C data can bind to an interval parameter",
        ));
    };
    let source_fields = interval_fields(interval.value_type)
        .ok_or_else(|| ConvertError::restricted("the C type is not an interval"))?;
    // The pair check already confined the target to the source's class.
    if source_fields
        .iter()
        .any(|field| !target_fields.contains(field))
    {
        return Err(interval_truncation(
            "an interval field is truncated by the target",
        ));
    }

    // A widening target carries fields the source type does not; those slots
    // are not part of the source value and are rendered as zero.
    let mut slots = interval.slots;
    for field in target_fields {
        if !source_fields.contains(field) {
            slots[interval_slot(*field)] = 0;
        }
    }
    if !source_fields.contains(&IntervalField::Second) {
        slots[4] = 0;
    }

    let leading = slots[interval_slot(target_fields[0])];
    if leading >= 100 {
        return Err(interval_truncation(
            "the leading field exceeds the target's leading precision",
        ));
    }

    let seconds_precision = if target_fields.contains(&IntervalField::Second) {
        interval_seconds_precision(binding.decimal_digits)
    } else {
        0
    };
    if interval_fraction_truncated(slots[4], seconds_precision) {
        return Err(interval_truncation(
            "the seconds fraction is truncated by the target",
        ));
    }

    Ok(value::Kind::Text(render_interval(
        target_fields,
        interval.sign,
        &slots,
        seconds_precision,
    )))
}

/// A valid input interval literal before it is checked against the target's
/// precision.
struct ParsedLiteral {
    sign: i16,
    slots: [u32; 5],
    fraction_digits: usize,
    fraction_extra_nonzero: bool,
}

/// Convert a character interval literal to the target interval SQL type. The
/// literal's own expressed or implied precision decides validity (`22018`);
/// a valid literal whose leading field or seconds fraction exceeds the target
/// precision is `22015`. The success text is the target interval's value form.
fn character_interval_target(
    text: &str,
    binding: &ParameterBinding,
    target_fields: &[IntervalField],
) -> Result<value::Kind, ConvertError> {
    let parsed = parse_input_literal(text, binding.parameter_type, target_fields)?;
    let leading = parsed.slots[interval_slot(target_fields[0])];
    if leading.to_string().len() > 2 {
        return Err(interval_truncation(
            "the leading field exceeds the target's leading precision",
        ));
    }
    let seconds_precision = if target_fields.contains(&IntervalField::Second) {
        interval_seconds_precision(binding.decimal_digits)
    } else {
        0
    };
    if target_fields.contains(&IntervalField::Second)
        && literal_fraction_exceeds(
            parsed.slots[4],
            parsed.fraction_digits,
            parsed.fraction_extra_nonzero,
            seconds_precision,
        )
    {
        return Err(interval_truncation(
            "the seconds fraction is truncated by the target",
        ));
    }
    let mut slots = parsed.slots;
    if target_fields.contains(&IntervalField::Second) {
        if seconds_precision < 9 {
            let unit = 10u32.pow((9 - seconds_precision) as u32);
            slots[4] = (slots[4] / unit) * unit;
        }
    } else {
        slots[4] = 0;
    }
    Ok(value::Kind::Text(render_interval(
        target_fields,
        parsed.sign,
        &slots,
        seconds_precision,
    )))
}

fn invalid_literal() -> ConvertError {
    ConvertError::invalid_character(
        "Invalid character value for cast specification: not a valid interval literal",
    )
}

fn literal_fraction_exceeds(
    nanoseconds: u32,
    digits: usize,
    extra_nonzero: bool,
    target_precision: usize,
) -> bool {
    if target_precision >= 9 {
        digits > 9 && extra_nonzero
    } else {
        digits > target_precision && interval_fraction_truncated(nanoseconds, target_precision)
    }
}

/// Parse the complete strict input grammar `INTERVAL[+|-] 'value' qualifier`.
/// The qualifier must name the target interval type; leading/trailing blanks
/// and an inside-quote sign are invalid.
fn parse_input_literal(
    text: &str,
    target_type: SQLSMALLINT,
    target_fields: &[IntervalField],
) -> Result<ParsedLiteral, ConvertError> {
    let bad = invalid_literal;
    let rest = text.strip_prefix("INTERVAL").ok_or_else(bad)?;
    let rest = rest.trim_start_matches(' ');
    let (sign, rest) = if let Some(rest) = rest.strip_prefix('+') {
        (0, rest)
    } else if let Some(rest) = rest.strip_prefix('-') {
        (1, rest)
    } else {
        (0, rest)
    };
    let rest = rest.trim_start_matches(' ');
    let rest = rest.strip_prefix('\'').ok_or_else(bad)?;
    let end = rest.find('\'').ok_or_else(bad)?;
    let value = &rest[..end];
    let after = rest[end + 1..].strip_prefix(' ').ok_or_else(bad)?;
    let qualifier = after.trim_start_matches(' ');
    let (leading_precision, seconds_precision) =
        parse_qualifier(qualifier, target_type, target_fields).ok_or_else(bad)?;

    let mut slots = [0u32; 5];
    let mut rest = value;
    let mut previous = None;
    for (index, &field) in target_fields.iter().enumerate() {
        if let Some(prev) = previous {
            let separator = interval_separator(prev, field);
            rest = rest.strip_prefix(separator).ok_or_else(bad)?;
        }
        let last = index + 1 == target_fields.len();
        if last && field == IntervalField::Second {
            let (seconds, fraction) = match rest.split_once('.') {
                Some((seconds, fraction)) => (seconds, Some(fraction)),
                None => (rest, None),
            };
            check_digits(seconds, index, leading_precision, bad)?;
            let seconds_value = seconds.parse::<u32>().map_err(|_| invalid_literal())?;
            if index > 0 && seconds_value > 59 {
                return Err(invalid_literal());
            }
            slots[3] = seconds_value;
            let mut fraction_digits = 0usize;
            let mut extra_nonzero = false;
            if let Some(fraction) = fraction {
                if fraction.is_empty()
                    || !fraction.bytes().all(|byte| byte.is_ascii_digit())
                    || fraction.len() > seconds_precision
                {
                    return Err(invalid_literal());
                }
                fraction_digits = fraction.len();
                let mut nanos = 0u32;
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
                slots[4] = nanos;
            }
            return finish_literal(sign, slots, fraction_digits, extra_nonzero);
        }

        let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
        if digits == 0 {
            return Err(invalid_literal());
        }
        let segment = &rest[..digits];
        rest = &rest[digits..];
        check_digits(segment, index, leading_precision, bad)?;
        let parsed = segment.parse::<u32>().map_err(|_| invalid_literal())?;
        if index > 0 {
            let valid = match field {
                IntervalField::Month => (1..=12).contains(&parsed),
                IntervalField::Hour => parsed <= 23,
                IntervalField::Minute | IntervalField::Second => parsed <= 59,
                IntervalField::Year | IntervalField::Day => true,
            };
            if !valid {
                return Err(invalid_literal());
            }
        }
        slots[interval_slot(field)] = parsed;
        previous = Some(field);
    }
    if !rest.is_empty() {
        return Err(invalid_literal());
    }
    finish_literal(sign, slots, 0, false)
}

fn finish_literal(
    sign: i16,
    slots: [u32; 5],
    fraction_digits: usize,
    fraction_extra_nonzero: bool,
) -> Result<ParsedLiteral, ConvertError> {
    let nonzero = slots.iter().any(|&value| value != 0) || fraction_extra_nonzero;
    Ok(ParsedLiteral {
        sign: if nonzero { sign } else { 0 },
        slots,
        fraction_digits,
        fraction_extra_nonzero,
    })
}

fn check_digits(
    segment: &str,
    index: usize,
    leading_precision: usize,
    bad: fn() -> ConvertError,
) -> Result<(), ConvertError> {
    if segment.is_empty() || !segment.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(bad());
    }
    if index == 0 {
        if segment.len() > leading_precision {
            return Err(bad());
        }
    } else if segment.len() > 2 {
        return Err(bad());
    }
    Ok(())
}

/// Parse the qualifier and return its literal leading and seconds precision.
fn parse_qualifier(
    qualifier: &str,
    target_type: SQLSMALLINT,
    target_fields: &[IntervalField],
) -> Option<(usize, usize)> {
    let (field, rest) = parse_field_name(qualifier)?;
    let (parameters, tail) = take_parenthesized(rest)?;
    if field == IntervalField::Second {
        if !tail.is_empty() {
            return None;
        }
        let (leading, seconds) = parse_second_parameters(parameters)?;
        if target_fields != [IntervalField::Second] || interval_type(target_type) != Some(6) {
            return None;
        }
        return Some((leading.unwrap_or(2), seconds.unwrap_or(6)));
    }
    let leading = match parameters {
        Some(parameters) => Some(parse_one_number(parameters)?),
        None => None,
    };
    if tail.is_empty() {
        if target_fields != [field] {
            return None;
        }
        return Some((
            leading.unwrap_or(2),
            if target_fields.contains(&IntervalField::Second) {
                6
            } else {
                0
            },
        ));
    }
    let tail = tail.strip_prefix(" TO ")?;
    let (last, last_rest) = parse_field_name(tail)?;
    let (last_parameters, last_tail) = take_parenthesized(last_rest)?;
    if !last_tail.is_empty() {
        return None;
    }
    let seconds = if last == IntervalField::Second {
        match last_parameters {
            Some(parameters) => Some(parse_one_number(parameters)?),
            None => None,
        }
    } else {
        if last_parameters.is_some() {
            return None;
        }
        None
    };
    if target_fields.first() != Some(&field) || target_fields.last() != Some(&last) {
        return None;
    }
    let seconds = if target_fields.contains(&IntervalField::Second) {
        seconds.unwrap_or(6)
    } else {
        0
    };
    Some((leading.unwrap_or(2), seconds))
}

fn parse_field_name(text: &str) -> Option<(IntervalField, &str)> {
    for (name, field) in [
        ("YEAR", IntervalField::Year),
        ("MONTH", IntervalField::Month),
        ("DAY", IntervalField::Day),
        ("HOUR", IntervalField::Hour),
        ("MINUTE", IntervalField::Minute),
        ("SECOND", IntervalField::Second),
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

/// The target's seconds precision: `DecimalDigits` when set, else the default
/// 6. The host's APD stores no separate "unset" marker, so zero is the default.
pub(super) fn interval_seconds_precision(decimal_digits: SQLLEN) -> usize {
    if decimal_digits > 0 {
        // The fraction is nanoseconds (at most nine digits); a larger target
        // precision cannot truncate it and must not index past the rendered
        // digits.
        usize::try_from(decimal_digits).map_or(9, |precision| precision.min(9))
    } else {
        6
    }
}

/// Whether a fraction's nanoseconds have digits below `precision` fractional
/// digits.
pub(super) fn interval_fraction_truncated(fraction: u32, precision: usize) -> bool {
    if precision >= 9 {
        return false;
    }
    let unit = 10u32.pow((9 - precision) as u32);
    !fraction.is_multiple_of(unit)
}

/// A truncated interval field (`22015`).
pub(super) fn interval_truncation(message: impl Into<String>) -> ConvertError {
    ConvertError {
        sql_state: "22015",
        message: message.into(),
    }
}
