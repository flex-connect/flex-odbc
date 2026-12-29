//! Character renderings of a typed value.
//!
//! [`render_sql_c_char`] produces the fixture/producer text shape (exact-scale
//! decimals, shortest round-trip doubles, `true`/`false` bits, ISO-8601
//! timestamps) used by the harness's typed page comparison. It is not the
//! ODBC conversion path for `SQLGetData`.
//!
//! The `render_*` canonical helpers produce the ODBC SQL-to-C character forms:
//! bit `0`/`1`, a fixed-scale decimal, and `YYYY-MM-DD HH:MM:SS[.f...]` with
//! the column's declared fractional precision.

use std::borrow::Cow;

use crate::odbc::domain::{Cell, DateValue, TimeValue, TimestampValue};

use super::types::SQL_GUID;
use super::value::{ColumnMeta, SqlValue, SqlValueRef, ValueSource};
use super::{ConvertError, guid};

/// Converted-character SQLSTATE categories that shape the buffer-length rules.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CharacterSource {
    /// Character data: any truncation is `01004`.
    Character,
    /// Exact or approximate numeric: losing a whole digit is `22003`.
    Numeric,
    /// Bit data renders `"0"`/`"1"` and needs room for the terminator.
    Bit,
    /// Date text has a 10-character whole form plus the terminator.
    Date,
    /// Time text has an 8-character whole form plus the terminator.
    Time,
    /// Timestamp text has a 19-character whole form plus optional fraction.
    Timestamp,
    /// GUID data renders the 36-character canonical text and needs room for
    /// the terminator; anything shorter is `22003`.
    Guid,
}

/// Render a non-NULL value as the fixture/producer text shape used by the
/// harness's typed page comparison.
pub fn render_sql_c_char<V: ValueSource + ?Sized>(value: &V) -> Result<String, ConvertError> {
    render_sql_c_char_view(value.view())
}

/// The borrowed-view form of [`render_sql_c_char`].
pub(crate) fn render_sql_c_char_view(value: SqlValueRef<'_>) -> Result<String, ConvertError> {
    match value {
        SqlValueRef::Null => Err(ConvertError::protocol(
            "a NULL value has no SQL_C_CHAR form".to_owned(),
        )),
        SqlValueRef::Integer(integer) => Ok(integer.to_string()),
        SqlValueRef::Decimal { unscaled, scale } => render_decimal(unscaled, scale),
        SqlValueRef::Double(double) => Ok(double.to_string()),
        SqlValueRef::Bit(bit) => Ok(if bit { "true" } else { "false" }.to_owned()),
        SqlValueRef::Text(text) => Ok(text.into_owned()),
        SqlValueRef::Timestamp(timestamp) => render_timestamp(&timestamp),
        SqlValueRef::Date(date) => Ok(render_date_text(&date)),
        SqlValueRef::Time(time) => Ok(render_time_iso(&time)),
        SqlValueRef::Binary(_) => Err(ConvertError::unsupported(
            "SQL_C_CHAR conversion for binary data is not supported",
        )),
    }
}

/// Render a raw cell as text without a column descriptor. Used by the harness's
/// typed page comparison, which has no result metadata.
pub fn cell_text(cell: &Cell) -> Result<String, ConvertError> {
    if cell.null {
        return Err(ConvertError::protocol(
            "a NULL cell has no text form".to_owned(),
        ));
    }
    let Some(value) = &cell.value else {
        return Err(ConvertError::protocol(
            "a non-NULL cell has no value".to_owned(),
        ));
    };
    let value = SqlValue::from_value(value)?;
    render_sql_c_char(&value)
}

/// Number of whole encoded ANSI characters at `offset` that fit in `capacity`
/// bytes.
///
/// A character is two bytes when its first byte satisfies `is_lead_byte` and
/// one byte otherwise. A two-byte character that does not fit in the remaining
/// capacity is held for the next call, so the driver never copies a lead byte
/// without its trail byte. `capacity` is the data capacity of the caller's
/// buffer (`BufferLength - 1`, clamped at zero); the terminator is the caller's
/// responsibility. On a single-byte code page, whose predicate is false for
/// every byte, this is the plain byte prefix.
pub fn ansi_part_boundary(
    encoded: &[u8],
    offset: usize,
    capacity: usize,
    is_lead_byte: impl Fn(u8) -> bool,
) -> usize {
    let mut copied = 0;
    let mut position = offset;
    while position < encoded.len() {
        // Valid encoded data always has a trail byte. A dangling lead byte
        // cannot occur from the host's encoder; treat it as one byte so it is
        // not dropped forever.
        let width = if is_lead_byte(encoded[position]) && position + 1 < encoded.len() {
            2
        } else {
            1
        };
        if copied + width > capacity {
            break;
        }
        copied += width;
        position += width;
    }
    copied
}

/// Render a non-NULL value as canonical ODBC character text and name the
/// source category that governs the buffer-length rules.
///
/// A `SQL_GUID` column's binary value renders as the canonical 36-character
/// GUID text with [`CharacterSource::Guid`]; any other binary value renders as
/// uppercase hexadecimal with [`CharacterSource::Character`].
pub fn render_character_text<'a, V, C>(
    value: &'a V,
    column: &C,
) -> Result<(Cow<'a, str>, CharacterSource), ConvertError>
where
    V: ValueSource + ?Sized,
    C: ColumnMeta + ?Sized,
{
    render_character_text_view(value.view(), column)
}

/// Render a borrowed value view as canonical ODBC character text.
pub(crate) fn render_character_text_view<'a, C: ColumnMeta + ?Sized>(
    value: SqlValueRef<'a>,
    column: &C,
) -> Result<(Cow<'a, str>, CharacterSource), ConvertError> {
    match value {
        SqlValueRef::Null => Err(ConvertError::protocol(
            "a NULL value has no character form".to_owned(),
        )),
        SqlValueRef::Integer(integer) => {
            Ok((Cow::Owned(integer.to_string()), CharacterSource::Numeric))
        }
        SqlValueRef::Decimal { unscaled, scale } => Ok((
            Cow::Owned(render_decimal(unscaled, scale)?),
            CharacterSource::Numeric,
        )),
        SqlValueRef::Double(double) => {
            Ok((Cow::Owned(double.to_string()), CharacterSource::Numeric))
        }
        SqlValueRef::Bit(bit) => Ok((
            Cow::Borrowed(if bit { "1" } else { "0" }),
            CharacterSource::Bit,
        )),
        SqlValueRef::Text(text) => Ok((text, CharacterSource::Character)),
        SqlValueRef::Timestamp(timestamp) => Ok((
            Cow::Owned(render_timestamp_text(&timestamp, column.decimal_digits())?),
            CharacterSource::Timestamp,
        )),
        SqlValueRef::Date(date) => Ok((Cow::Owned(render_date_text(&date)), CharacterSource::Date)),
        SqlValueRef::Time(time) => Ok((
            Cow::Owned(render_time_text(&time, column.decimal_digits())),
            CharacterSource::Time,
        )),
        SqlValueRef::Binary(bytes) => {
            if column.type_code() == i32::from(SQL_GUID) {
                let text = guid::render_text(bytes.as_ref()).ok_or_else(|| {
                    ConvertError::protocol("a GUID value is not 16 bytes".to_owned())
                })?;
                return Ok((Cow::Owned(text), CharacterSource::Guid));
            }
            Ok((
                Cow::Owned(render_hex(bytes.as_ref())),
                CharacterSource::Character,
            ))
        }
    }
}

/// Uppercase hexadecimal text, two characters per byte.
fn render_hex(bytes: &[u8]) -> String {
    const NIBBLES: [u8; 16] = *b"0123456789ABCDEF";
    let mut text = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        text.push(char::from(NIBBLES[usize::from(byte >> 4)]));
        text.push(char::from(NIBBLES[usize::from(byte & 0x0F)]));
    }
    text
}

/// The canonical timestamp text: `YYYY-MM-DD HH:MM:SS` followed by a dot and
/// exactly `scale` fractional digits when the column declares a fractional
/// precision. Nanoseconds beyond `scale` are truncated (not rounded).
pub fn render_timestamp_text(
    timestamp: &TimestampValue,
    scale: i32,
) -> Result<String, ConvertError> {
    if !(1..=9999).contains(&timestamp.year)
        || !(1..=12).contains(&timestamp.month)
        || !(1..=31).contains(&timestamp.day)
    {
        return Err(ConvertError::protocol(
            "a timestamp has an invalid calendar field".to_owned(),
        ));
    }

    let mut text = format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02}",
        timestamp.year,
        timestamp.month,
        timestamp.day,
        timestamp.hour,
        timestamp.minute,
        timestamp.second
    );
    let scale = scale.clamp(0, 9);
    if scale > 0 {
        let fraction = format!("{:09}", timestamp.nanosecond);
        text.push('.');
        text.push_str(&fraction[..scale as usize]);
    }
    Ok(text)
}

/// The canonical date text: `YYYY-MM-DD`.
pub fn render_date_text(date: &DateValue) -> String {
    format!("{:04}-{:02}-{:02}", date.year, date.month, date.day)
}

/// The canonical time text: `HH:MM:SS` followed by a dot and exactly `scale`
/// fractional digits when the column declares a fractional precision.
/// Nanoseconds beyond `scale` are truncated (not rounded).
pub fn render_time_text(time: &TimeValue, scale: i32) -> String {
    let mut text = format!("{:02}:{:02}:{:02}", time.hour, time.minute, time.second);
    let scale = scale.clamp(0, 9);
    if scale > 0 {
        let fraction = format!("{:09}", time.nanosecond);
        text.push('.');
        text.push_str(&fraction[..scale as usize]);
    }
    text
}

/// The fixture/producer time text: `HH:MM:SS`, plus a fraction trimmed to at
/// least three digits when the nanosecond is nonzero.
fn render_time_iso(time: &TimeValue) -> String {
    let mut text = format!("{:02}:{:02}:{:02}", time.hour, time.minute, time.second);
    if time.nanosecond != 0 {
        let mut fraction = format!("{:09}", time.nanosecond);
        while fraction.len() > 3 && fraction.ends_with('0') {
            fraction.pop();
        }
        text.push('.');
        text.push_str(&fraction);
    }
    text
}

/// Number of whole-value characters (sign plus integer digits) before the
/// decimal point. ODBC's numeric-to-character rule rejects a buffer that
/// cannot hold all of them.
pub fn whole_digit_count(text: &str) -> usize {
    text.split('.').next().unwrap_or(text).chars().count()
}

fn render_decimal(unscaled: i128, scale: i32) -> Result<String, ConvertError> {
    if scale < 0 {
        return Err(ConvertError::protocol(
            "a decimal scale is negative".to_owned(),
        ));
    }
    if scale == 0 {
        return Ok(unscaled.to_string());
    }

    let scale = scale as usize;
    let digits = unscaled.unsigned_abs().to_string();
    let negative = unscaled < 0;
    // One capacity-sized buffer: sign, integer digits, the point, and the
    // fraction. A value below one keeps a single integer digit.
    let integer_len = digits.len().max(scale + 1) - scale;
    let mut text = String::with_capacity(usize::from(negative) + integer_len + 1 + scale);
    if negative {
        text.push('-');
    }
    if digits.len() <= scale {
        text.push('0');
        text.push('.');
        for _ in 0..(scale - digits.len()) {
            text.push('0');
        }
        text.push_str(&digits);
    } else {
        let split = digits.len() - scale;
        text.push_str(&digits[..split]);
        text.push('.');
        text.push_str(&digits[split..]);
    }
    Ok(text)
}

fn render_timestamp(timestamp: &TimestampValue) -> Result<String, ConvertError> {
    if !(1..=9999).contains(&timestamp.year)
        || !(1..=12).contains(&timestamp.month)
        || !(1..=31).contains(&timestamp.day)
    {
        return Err(ConvertError::protocol(
            "a timestamp has an invalid calendar field".to_owned(),
        ));
    }

    let mut text = format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}",
        timestamp.year,
        timestamp.month,
        timestamp.day,
        timestamp.hour,
        timestamp.minute,
        timestamp.second
    );
    if timestamp.nanosecond != 0 {
        let mut fraction = format!("{:09}", timestamp.nanosecond);
        while fraction.len() > 3 && fraction.ends_with('0') {
            fraction.pop();
        }
        text.push('.');
        text.push_str(&fraction);
    }
    text.push('Z');
    Ok(text)
}

#[cfg(test)]
mod tests {
    use crate::odbc::domain::{
        Cell, Column, DateValue, DecimalValue, TimeValue, TimestampValue, Value, ValueKind,
    };

    use super::{
        CharacterSource, ansi_part_boundary, cell_text, render_character_text, render_decimal,
        render_hex, render_sql_c_char,
    };
    use crate::odbc::convert::types::SQL_VARCHAR;
    use crate::odbc::convert::value_from_cell;
    use crate::odbc::convert::{SqlValue, alloc_counter};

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

    #[test]
    fn integers_render_as_decimal_text() {
        assert_eq!(
            render_sql_c_char(&SqlValue::Integer(-42)).as_deref(),
            Ok("-42")
        );
    }

    #[test]
    fn decimals_keep_their_exact_scale() {
        let cases = [
            (500_000, 2, "5000.00"),
            (250_050, 2, "2500.50"),
            (0, 2, "0.00"),
            (1, 2, "0.01"),
            (-123, 2, "-1.23"),
            (42, 0, "42"),
        ];
        for (unscaled, scale, expected) in cases {
            assert_eq!(
                render_sql_c_char(&SqlValue::Decimal { unscaled, scale }).as_deref(),
                Ok(expected),
                "{unscaled} at scale {scale}"
            );
        }
    }

    #[test]
    fn doubles_use_the_shortest_round_trip_form() {
        for (value, expected) in [(4.5, "4.5"), (1.0, "1"), (0.0, "0"), (0.025, "0.025")] {
            assert_eq!(
                render_sql_c_char(&SqlValue::Double(value)).as_deref(),
                Ok(expected)
            );
        }
    }

    #[test]
    fn bits_render_true_and_false() {
        assert_eq!(
            render_sql_c_char(&SqlValue::Bit(true)).as_deref(),
            Ok("true")
        );
        assert_eq!(
            render_sql_c_char(&SqlValue::Bit(false)).as_deref(),
            Ok("false")
        );
    }

    #[test]
    fn text_is_unchanged() {
        assert_eq!(
            render_sql_c_char(&SqlValue::Text("Alice".to_owned())).as_deref(),
            Ok("Alice")
        );
    }

    #[test]
    fn timestamps_render_iso_with_a_literal_z() {
        assert_eq!(
            render_sql_c_char(&SqlValue::Timestamp(timestamp(0))).as_deref(),
            Ok("2023-01-15T10:30:00Z")
        );
        assert_eq!(
            render_sql_c_char(&SqlValue::Timestamp(timestamp(123_000_000))).as_deref(),
            Ok("2023-01-15T10:30:00.123Z")
        );
        assert_eq!(
            render_sql_c_char(&SqlValue::Timestamp(timestamp(100_000_000))).as_deref(),
            Ok("2023-01-15T10:30:00.100Z")
        );
        assert_eq!(
            render_sql_c_char(&SqlValue::Timestamp(timestamp(123_456_789))).as_deref(),
            Ok("2023-01-15T10:30:00.123456789Z")
        );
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
    fn dates_and_times_render_their_odbc_and_fixture_forms() {
        assert_eq!(
            render_sql_c_char(&SqlValue::Date(date())).as_deref(),
            Ok("2023-01-15")
        );
        assert_eq!(
            render_sql_c_char(&SqlValue::Time(time(0))).as_deref(),
            Ok("10:30:00")
        );
        assert_eq!(
            render_sql_c_char(&SqlValue::Time(time(123_456_700))).as_deref(),
            Ok("10:30:00.1234567")
        );
        assert_eq!(super::render_time_text(&time(123_456_700), 0), "10:30:00");
        assert_eq!(
            super::render_time_text(&time(123_456_700), 7),
            "10:30:00.1234567"
        );
        assert_eq!(
            super::render_time_text(&time(123_456_700), 9),
            "10:30:00.123456700"
        );
    }

    #[test]
    fn binary_and_null_have_no_text_form() {
        let binary = render_sql_c_char(&SqlValue::Binary(vec![1]));
        assert_eq!(binary.expect_err("binary").sql_state, "HYC00");

        let null = render_sql_c_char(&SqlValue::Null);
        assert_eq!(null.expect_err("null").sql_state, "HY000");
    }

    #[test]
    fn binary_renders_uppercase_hex_and_guid_renders_canonical_text() {
        use super::render_character_text;
        use crate::odbc::convert::text::CharacterSource;

        let binary_column = Column {
            name: "b".to_owned(),
            type_code: i32::from(crate::odbc::convert::types::SQL_BINARY),
            ..Default::default()
        };
        let binary = SqlValue::Binary(vec![0x00, 0x01, 0xff]);
        let (text, source) = render_character_text(&binary, &binary_column).unwrap();
        assert_eq!(text, "0001FF");
        assert_eq!(source, CharacterSource::Character);

        let guid_column = Column {
            name: "g".to_owned(),
            type_code: i32::from(crate::odbc::convert::types::SQL_GUID),
            ..Default::default()
        };
        let canonical = [
            0x6f, 0x96, 0x19, 0xff, 0x8b, 0x86, 0xd0, 0x11, 0xb4, 0x2d, 0x00, 0xc0, 0x4f, 0xc9,
            0x64, 0xff,
        ];
        let guid = SqlValue::Binary(canonical.to_vec());
        let (text, source) = render_character_text(&guid, &guid_column).unwrap();
        assert_eq!(text, "6F9619FF-8B86-D011-B42D-00C04FC964FF");
        assert_eq!(source, CharacterSource::Guid);
    }

    #[test]
    fn cell_text_renders_a_typed_cell() {
        let cell = Cell {
            null: false,
            value: Some(Value {
                kind: Some(ValueKind::DecimalValue(DecimalValue {
                    unscaled: 500_000,
                    scale: 2,
                    unscaled_be: Vec::new(),
                })),
            }),
        };
        assert_eq!(cell_text(&cell).as_deref(), Ok("5000.00"));
    }

    #[test]
    fn cell_text_rejects_a_null_cell() {
        let cell = Cell {
            null: true,
            value: None,
        };
        assert!(cell_text(&cell).is_err());
    }

    #[test]
    fn hex_text_is_exact() {
        assert_eq!(render_hex(&[]), "");
        assert_eq!(render_hex(&[0x00]), "00");
        assert_eq!(render_hex(&[0xFF]), "FF");
        assert_eq!(render_hex(&[0x00, 0xFF, 0x7F]), "00FF7F");
        assert_eq!(render_hex(&[0xde, 0xad, 0xbe, 0xef]), "DEADBEEF");
    }

    #[test]
    fn hex_text_allocates_o1_per_cell() {
        let bytes = [0x00u8, 0xFF, 0x7F, 0x10, 0x20];
        let (text, allocations) = alloc_counter::count_allocations(|| render_hex(&bytes));
        assert_eq!(text, "00FF7F1020");
        assert!(
            allocations <= 2,
            "hex text allocated {allocations} times for {} bytes; it must be O(1)",
            bytes.len()
        );
    }

    #[test]
    fn decimal_text_is_exact() {
        let cases = [
            (0i128, 0i32, "0"),
            (12345, 0, "12345"),
            (-1234, 2, "-12.34"),
            (5, 2, "0.05"),
            (0, 2, "0.00"),
            (500_000, 2, "5000.00"),
            (i128::MIN, 0, "-170141183460469231731687303715884105728"),
        ];
        for (unscaled, scale, expected) in cases {
            assert_eq!(
                render_decimal(unscaled, scale).expect("decimal"),
                expected,
                "{unscaled} at scale {scale}"
            );
        }
        // Maximum scale: 37 zeros then the single digit after the point.
        assert_eq!(
            render_decimal(1, 38).expect("decimal"),
            format!("0.{}1", "0".repeat(37))
        );
    }

    #[test]
    fn decimal_text_allocates_o1_per_cell() {
        // The padded cases (`digits.len() <= scale`) exercise the zero-fill
        // branch.
        for (unscaled, scale) in [(5i128, 2i32), (0, 2), (-1234, 2), (12345, 0)] {
            let (text, allocations) = alloc_counter::count_allocations(|| {
                render_decimal(unscaled, scale).expect("decimal")
            });
            assert!(!text.is_empty());
            assert!(
                allocations <= 2,
                "{unscaled} at scale {scale} allocated {allocations} times; it must be O(1)"
            );
        }
    }

    /// The union of the Windows DBCS lead-byte ranges: `0x81..=0x9F` and
    /// `0xE0..=0xFC`. The trail-byte set is not needed to choose a boundary.
    fn dbcs_lead_byte(byte: u8) -> bool {
        (0x81..=0x9F).contains(&byte) || (0xE0..=0xFC).contains(&byte)
    }

    #[test]
    fn ansi_part_boundary_keeps_a_whole_character() {
        // A byte-prefix copy would return `A 81`, splitting the lead byte.
        let encoded = [0x41, 0x81, 0x40, 0x42];
        assert_eq!(ansi_part_boundary(&encoded, 0, 2, dbcs_lead_byte), 1);
    }

    #[test]
    fn ansi_part_boundary_copies_zero_when_the_next_character_does_not_fit() {
        let encoded = [0x81, 0x40, 0x41];
        assert_eq!(ansi_part_boundary(&encoded, 0, 1, dbcs_lead_byte), 0);
    }

    #[test]
    fn ansi_part_boundary_continuation_resumes_on_the_character() {
        // The offset left by the first case: the held lead byte and its trail.
        let encoded = [0x41, 0x81, 0x40, 0x42];
        assert_eq!(ansi_part_boundary(&encoded, 1, 2, dbcs_lead_byte), 2);
    }

    #[test]
    fn ansi_part_boundary_exact_fit_consumes_the_value() {
        let encoded = [0x81, 0x40];
        let copied = ansi_part_boundary(&encoded, 0, 2, dbcs_lead_byte);
        assert_eq!(copied, 2);
        assert_eq!(copied, encoded.len());
    }

    #[test]
    fn ansi_part_boundary_single_byte_code_page_is_unchanged() {
        let encoded = b"Alice";
        let single_byte = |_: u8| false;
        assert_eq!(ansi_part_boundary(encoded, 0, 2, single_byte), 2);
        assert_eq!(&encoded[..2], b"Al");
        assert_eq!(ansi_part_boundary(encoded, 2, 2, single_byte), 2);
        assert_eq!(&encoded[2..4], b"ic");
        let copied = ansi_part_boundary(encoded, 4, 2, single_byte);
        assert_eq!(copied, 1);
        assert_eq!(&encoded[4..4 + copied], b"e");
    }

    #[test]
    fn rendering_a_decoded_text_value_allocates_nothing() {
        let column = Column {
            name: "c".to_owned(),
            type_code: i32::from(SQL_VARCHAR),
            ..Default::default()
        };
        let cell = Cell {
            null: false,
            value: Some(Value {
                kind: Some(ValueKind::Text("Alice".to_owned())),
            }),
        };
        let value = value_from_cell(&column, &cell).unwrap();
        let ((text, source), allocations) =
            alloc_counter::count_allocations(|| render_character_text(&value, &column).unwrap());
        assert_eq!(
            allocations, 0,
            "text rendering must borrow the decoded text"
        );
        assert_eq!(text, "Alice");
        assert_eq!(source, CharacterSource::Character);
    }
}
