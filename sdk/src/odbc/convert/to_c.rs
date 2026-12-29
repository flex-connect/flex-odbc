//! SQL-to-C target dispatch for `SQLGetData` and the bound fetch.
//!
//! Target classification precedes conversion: an identifier that is not a
//! known C type is `HY003`, and `SQL_C_DEFAULT` resolves to the column's
//! default C type. `07006` remains for a source/target pair the appendix does
//! not define.
//!
//! `SQL_C_BINARY` exposes every represented source family as a canonical
//! little-endian image: a character source as its ANSI or UTF-16LE text bytes,
//! exact numeric at its natural width or as exact-scale decimal text,
//! approximate numeric as IEEE-754, bit as one byte, and temporal as a
//! date/time/timestamp C struct. A character source returns the full image and
//! the entrypoint applies `BufferLength` with `01004`; every other family
//! rejects an undersized buffer here with `22003`. A binary source keeps its
//! variable length, and a GUID column its 16-byte `SQLGUID` form.
//!
//! The ODBC 2.x C identifiers denote the same layouts as their ODBC 3.x
//! counterparts: `SQL_C_DATE`/`SQL_C_TIME`/`SQL_C_TIMESTAMP` select the
//! `SQL_C_TYPE_*` structures, and `SQL_C_LONG`/`SQL_C_SHORT`/`SQL_C_TINYINT`
//! select the signed integer widths. They are normalized before dispatch and
//! follow the identical conversion rows, warnings, and SQLSTATEs.
//!
//! Character targets apply the ODBC buffer-length rules here
//! (whole-digit loss for numeric sources and a too-short GUID form are
//! `22003`); the entrypoint owns part-read offsets and the `01004`
//! truncation warning.

use std::borrow::Cow;
use std::ops::Deref;

use super::ConvertError;
use super::guid;
use super::interval;
use super::numeric;
use super::temporal;
use super::text::{self, CharacterSource};
use super::types::{
    CType, SQL_BIGINT, SQL_C_CHAR, SQL_C_TYPE_DATE, SQL_C_TYPE_TIME, SQL_C_TYPE_TIMESTAMP,
    SQL_C_WCHAR, SQL_DOUBLE, SQL_FLOAT, SQL_GUID, SQL_INTEGER, SQL_REAL, SQL_SMALLINT, SQL_TINYINT,
    SQL_WCHAR, SQL_WLONGVARCHAR, SQL_WVARCHAR, SqlType,
};
use super::value::{ColumnMeta, SqlValueRef, ValueSource};

/// The largest fixed C target image: every `SQL_C_INTERVAL_*` is 28 bytes
/// (`SQL_C_NUMERIC` is 19 and `SQL_C_TYPE_TIMESTAMP` is 16).
pub const FIXED_TARGET_BYTES: usize = 28;

/// An inline fixed-size C target image.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FixedTarget {
    bytes: [u8; FIXED_TARGET_BYTES],
    len: usize,
}

impl FixedTarget {
    /// Copy a fixed image no larger than [`FIXED_TARGET_BYTES`] inline.
    pub(crate) fn from_slice(bytes: &[u8]) -> Self {
        assert!(
            bytes.len() <= FIXED_TARGET_BYTES,
            "a fixed C target image is at most {FIXED_TARGET_BYTES} bytes, got {}",
            bytes.len()
        );
        let mut target = Self {
            bytes: [0; FIXED_TARGET_BYTES],
            len: bytes.len(),
        };
        target.bytes[..bytes.len()].copy_from_slice(bytes);
        target
    }

    /// The image bytes.
    pub fn as_slice(&self) -> &[u8] {
        &self.bytes[..self.len]
    }
}

impl Deref for FixedTarget {
    type Target = [u8];

    fn deref(&self) -> &Self::Target {
        self.as_slice()
    }
}

/// The C representation a conversion produced.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TargetData<'a> {
    /// A fixed-size C target; the bytes are native little-endian.
    Fixed(FixedTarget),
    /// A variable-length binary target; the entrypoint applies `BufferLength`
    /// and reports the full available length in the indicator.
    Binary(Cow<'a, [u8]>),
    /// ANSI character text; the entrypoint encodes it in the active code page.
    Char(Cow<'a, str>),
    /// Wide character text; the entrypoint encodes UTF-16LE.
    Wchar(Cow<'a, str>),
}

/// A successful conversion to a C target.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Conversion<'a> {
    pub data: TargetData<'a>,
    /// A conversion warning (`01S07`) that accompanies `SQL_SUCCESS_WITH_INFO`.
    pub warning: Option<&'static str>,
    /// A character conversion whose encoding does not depend on `BufferLength`,
    /// so a part-read continuation at a changed length can slice the cached
    /// bytes. False for every other conversion, including the length-sensitive
    /// whole-part character categories (numeric, bit, temporal, GUID).
    pub length_independent: bool,
}

/// Convert a decoded SQL value to the C target the application requested.
///
/// `buffer_length` is the caller's `BufferLength` in bytes. It is ignored for
/// fixed-size targets and used for the character range rules, including the
/// GUID source's fixed form, and the binary target's length.
///
/// The ODBC 2.x `SQL_C_DATE`/`SQL_C_TIME`/`SQL_C_TIMESTAMP` identifiers select
/// the same structures as `SQL_C_TYPE_DATE`/`SQL_C_TYPE_TIME`/
/// `SQL_C_TYPE_TIMESTAMP` and follow the same conversion rows.
pub fn convert<'a, V, C>(
    value: &'a V,
    column: &C,
    target_type: i16,
    buffer_length: isize,
) -> Result<Conversion<'a>, ConvertError>
where
    V: ValueSource + ?Sized,
    C: ColumnMeta + ?Sized,
{
    convert_with_interval_precision(
        value,
        column,
        target_type,
        buffer_length,
        interval::IntervalPrecision::default(),
    )
}

/// Convert a decoded SQL value with target interval precision overrides from
/// the application row descriptor.
pub fn convert_with_interval_precision<'a, V, C>(
    value: &'a V,
    column: &C,
    target_type: i16,
    buffer_length: isize,
    interval_precision: interval::IntervalPrecision,
) -> Result<Conversion<'a>, ConvertError>
where
    V: ValueSource + ?Sized,
    C: ColumnMeta + ?Sized,
{
    let requested =
        CType::try_from(target_type).map_err(|_| ConvertError::invalid_target(target_type))?;
    let target = if requested == CType::Default {
        let sql_type = i16::try_from(column.type_code())
            .ok()
            .and_then(|code| SqlType::try_from(code).ok())
            .ok_or_else(|| {
                ConvertError::unsupported(format!(
                    "Optional feature not implemented: SQL type {} has no default C type",
                    column.type_code()
                ))
            })?;
        sql_type.default_c_type()
    } else {
        requested.normalized()
    };

    let view = value.view();
    if target.is_character() {
        return convert_character(view, column, target as i16, buffer_length);
    }

    match target {
        CType::Binary => convert_binary(view, column, buffer_length),
        CType::Numeric => numeric::to_numeric_struct_view(view),
        CType::Guid => convert_guid(view, column),
        _ if interval::interval_type(target as i16).is_some() => match &view {
            SqlValueRef::Integer(_) | SqlValueRef::Decimal { .. }
                if interval::is_single_field_target(target as i16) =>
            {
                Err(ConvertError::unsupported(
                    "Optional feature not implemented: exact numeric to a single-field interval C type is not supported",
                ))
            }
            _ => convert_interval(view, target as i16, interval_precision),
        },
        _ => convert_fixed(view, target as i16),
    }
}

/// `SQL_C_BINARY`: the driver's canonical little-endian image of the source.
///
/// A character source returns its ANSI or UTF-16LE text bytes and ignores
/// `buffer_length`: the entrypoint applies `BufferLength` and reports `01004`
/// on a part read. Every other represented family returns a fixed image — an
/// exact integer at its column's natural width, a decimal as its exact-scale
/// text, an approximate number as IEEE-754, a bit as one byte, and a temporal
/// value as its `SQL_C_TYPE_*` struct — and an undersized buffer is `22003`
/// here, before the entrypoint writes anything. A binary source stays variable
/// length, and a GUID column's 16-byte `SQLGUID` form below 16 bytes is
/// likewise `22003`.
///
/// The interval SQL source is unreachable: `SqlValue` has no interval variant
/// and SQL Server has no interval column. If one is added it exposes the
/// 28-byte `SQL_INTERVAL_STRUCT` image under the interval section's overflow
/// rule. A pair the appendix does not define is `07006`; with the current
/// value enum the defensive `SqlValue::Null` arm is the only such case, since
/// the entrypoint handles NULL cells before conversion.
fn convert_binary<'a, C: ColumnMeta + ?Sized>(
    value: SqlValueRef<'a>,
    column: &C,
    buffer_length: isize,
) -> Result<Conversion<'a>, ConvertError> {
    match value {
        SqlValueRef::Binary(bytes) => {
            if column.type_code() == i32::from(SQL_GUID) {
                if buffer_length < 16 {
                    return Err(ConvertError::out_of_range(
                        "Numeric value out of range: the buffer cannot hold the 16-byte GUID",
                    ));
                }
                let guid = guid::sqlguid_bytes(bytes.as_ref()).ok_or_else(|| {
                    ConvertError::protocol("a GUID value is not 16 bytes".to_owned())
                })?;
                return Ok(Conversion {
                    data: TargetData::Binary(Cow::Owned(guid.to_vec())),
                    warning: None,
                    length_independent: false,
                });
            }
            Ok(Conversion {
                data: TargetData::Binary(bytes),
                warning: None,
                length_independent: false,
            })
        }
        SqlValueRef::Text(text) => {
            // The wide columns carry UTF-16LE; every other character family
            // uses the active code page. The entrypoint part-reads with `01004`.
            let bytes = match i16::try_from(column.type_code()).ok() {
                Some(SQL_WCHAR | SQL_WVARCHAR | SQL_WLONGVARCHAR) => utf16le_bytes(&text),
                _ => crate::platform::encode_ansi(&text),
            };
            Ok(Conversion {
                data: TargetData::Binary(Cow::Owned(bytes)),
                warning: None,
                length_independent: false,
            })
        }
        other => match other {
            SqlValueRef::Integer(integer) => bounded_binary(
                integer_binary(integer, column.type_code())?,
                None,
                buffer_length,
            ),
            SqlValueRef::Decimal { unscaled, scale } => bounded_binary(
                text::render_sql_c_char_view(SqlValueRef::Decimal { unscaled, scale })?
                    .into_bytes(),
                None,
                buffer_length,
            ),
            SqlValueRef::Double(double) => bounded_binary(
                approximate_binary(double, column.type_code())?,
                None,
                buffer_length,
            ),
            SqlValueRef::Bit(bit) => bounded_binary(vec![u8::from(bit)], None, buffer_length),
            SqlValueRef::Date(date) => temporal_binary(
                temporal::date_to_fixed(&date, SQL_C_TYPE_DATE)?,
                buffer_length,
            ),
            SqlValueRef::Time(time) => temporal_binary(
                temporal::time_to_fixed(&time, SQL_C_TYPE_TIME)?,
                buffer_length,
            ),
            SqlValueRef::Timestamp(timestamp) => temporal_binary(
                temporal::timestamp_to_fixed(&timestamp, SQL_C_TYPE_TIMESTAMP)?,
                buffer_length,
            ),
            // Defensive only: the entrypoint handles NULL cells before
            // conversion, and the interval SQL source has no `SqlValue` variant.
            other => Err(ConvertError::restricted(format!(
                "SQL data to SQL_C_BINARY has no defined conversion from {}",
                source_name(&other)
            ))),
        },
    }
}

/// The UTF-16LE bytes of a wide character value, two per code unit.
fn utf16le_bytes(text: &str) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(text.len() * 2);
    for unit in text.encode_utf16() {
        bytes.extend_from_slice(&unit.to_le_bytes());
    }
    bytes
}

/// The natural-width little-endian image of an exact integer source. A width
/// the appendix does not define for an integer SQL type is `07006`.
fn integer_binary(integer: i64, type_code: i32) -> Result<Vec<u8>, ConvertError> {
    let bytes = match i16::try_from(type_code).ok() {
        Some(SQL_TINYINT) => vec![integer as u8],
        Some(SQL_SMALLINT) => (integer as i16).to_le_bytes().to_vec(),
        Some(SQL_INTEGER) => (integer as i32).to_le_bytes().to_vec(),
        Some(SQL_BIGINT) => integer.to_le_bytes().to_vec(),
        _ => {
            return Err(ConvertError::restricted(format!(
                "Restricted data type attribute violation: SQL type {type_code} has no \
                 SQL_C_BINARY integer image"
            )));
        }
    };
    Ok(bytes)
}

/// The IEEE-754 little-endian image of an approximate numeric source.
fn approximate_binary(double: f64, type_code: i32) -> Result<Vec<u8>, ConvertError> {
    match i16::try_from(type_code).ok() {
        Some(SQL_REAL) => Ok((double as f32).to_le_bytes().to_vec()),
        Some(SQL_FLOAT | SQL_DOUBLE) => Ok(double.to_le_bytes().to_vec()),
        _ => Err(ConvertError::restricted(format!(
            "Restricted data type attribute violation: SQL type {type_code} has no \
             SQL_C_BINARY approximate-numeric image"
        ))),
    }
}

/// Take a temporal helper's fixed `SQL_C_TYPE_*` struct bytes as the binary
/// image, rejecting a buffer that cannot hold them with `22003`.
fn temporal_binary(
    conversion: Conversion<'static>,
    buffer_length: isize,
) -> Result<Conversion<'static>, ConvertError> {
    let TargetData::Fixed(bytes) = conversion.data else {
        return Err(ConvertError::protocol(
            "a temporal conversion did not produce fixed bytes".to_owned(),
        ));
    };
    bounded_binary(bytes.as_slice().to_vec(), conversion.warning, buffer_length)
}

/// A fixed binary image that needs the whole buffer: an undersized
/// `buffer_length` is `22003` with no data, unlike a character source's part
/// read.
fn bounded_binary(
    bytes: Vec<u8>,
    warning: Option<&'static str>,
    buffer_length: isize,
) -> Result<Conversion<'static>, ConvertError> {
    let required = bytes.len();
    if usize::try_from(buffer_length.max(0)).unwrap_or(0) < required {
        return Err(ConvertError::out_of_range(format!(
            "Numeric value out of range: the buffer cannot hold the {required}-byte \
             SQL_C_BINARY image"
        )));
    }
    Ok(Conversion {
        data: TargetData::Binary(Cow::Owned(bytes)),
        warning,
        length_independent: false,
    })
}

/// `SQL_C_GUID`: only a GUID column has the 16-byte `SQLGUID` form.
fn convert_guid<'a, C: ColumnMeta + ?Sized>(
    value: SqlValueRef<'a>,
    column: &C,
) -> Result<Conversion<'a>, ConvertError> {
    let bytes = match value {
        SqlValueRef::Binary(bytes) => bytes,
        other => {
            return Err(ConvertError::restricted(format!(
                "SQL data to SQL_C_GUID has no defined conversion from {}",
                source_name(&other)
            )));
        }
    };
    if column.type_code() != i32::from(SQL_GUID) {
        return Err(ConvertError::restricted(
            "SQL data to SQL_C_GUID has no defined conversion from a binary column",
        ));
    }
    let guid = guid::sqlguid_bytes(bytes.as_ref())
        .ok_or_else(|| ConvertError::protocol("a GUID value is not 16 bytes".to_owned()))?;
    Ok(Conversion {
        data: TargetData::Fixed(FixedTarget::from_slice(&guid)),
        warning: None,
        length_independent: false,
    })
}

/// Interval targets: a character interval literal converts. Every other source
/// family is `07006`; the dispatch declines an exact numeric source to a
/// single-field target as `HYC00` before calling this.
fn convert_interval<'a>(
    value: SqlValueRef<'a>,
    target: i16,
    precision: interval::IntervalPrecision,
) -> Result<Conversion<'a>, ConvertError> {
    match value {
        SqlValueRef::Text(text) => {
            interval::text_to_fixed_with_precision(text.as_ref(), target, precision)
        }
        other => Err(ConvertError::restricted(format!(
            "SQL data to an interval C type has no defined conversion from {}",
            source_name(&other)
        ))),
    }
}

fn source_name(value: &SqlValueRef<'_>) -> &'static str {
    match value {
        SqlValueRef::Null => "NULL",
        SqlValueRef::Integer(_) => "an integer",
        SqlValueRef::Decimal { .. } => "a decimal",
        SqlValueRef::Double(_) => "an approximate number",
        SqlValueRef::Bit(_) => "a bit",
        SqlValueRef::Text(_) => "character data",
        SqlValueRef::Timestamp(_) => "a timestamp",
        SqlValueRef::Date(_) => "a date",
        SqlValueRef::Time(_) => "a time",
        SqlValueRef::Binary(_) => "binary data",
    }
}

fn convert_fixed<'a>(value: SqlValueRef<'a>, target: i16) -> Result<Conversion<'a>, ConvertError> {
    match value {
        SqlValueRef::Null => Err(ConvertError::protocol(
            "a NULL value has no fixed C form".to_owned(),
        )),
        SqlValueRef::Integer(integer) => numeric::integer_to_fixed(integer, target),
        SqlValueRef::Decimal { unscaled, scale } => {
            numeric::decimal_to_fixed(unscaled, scale, target)
        }
        SqlValueRef::Double(double) => numeric::double_to_fixed(double, target),
        SqlValueRef::Bit(bit) => numeric::bit_to_fixed(bit, target),
        SqlValueRef::Timestamp(timestamp) => temporal::timestamp_to_fixed(&timestamp, target),
        SqlValueRef::Date(date) => temporal::date_to_fixed(&date, target),
        SqlValueRef::Time(time) => temporal::time_to_fixed(&time, target),
        SqlValueRef::Text(text) => {
            if is_temporal_c_type(target) {
                temporal::text_to_fixed(text.as_ref(), target)
            } else {
                numeric::text_to_fixed(text.as_ref(), target)
            }
        }
        SqlValueRef::Binary(_) => Err(ConvertError::restricted(format!(
            "Restricted data type attribute violation: C type {target} has no \
             conversion from the source SQL type"
        ))),
    }
}

fn is_temporal_c_type(target: i16) -> bool {
    matches!(
        target,
        SQL_C_TYPE_DATE | SQL_C_TYPE_TIME | SQL_C_TYPE_TIMESTAMP
    )
}

fn convert_character<'a, C: ColumnMeta + ?Sized>(
    value: SqlValueRef<'a>,
    column: &C,
    target_type: i16,
    buffer_length: isize,
) -> Result<Conversion<'a>, ConvertError> {
    let (text, source) = text::render_character_text_view(value, column)?;
    let unit = if target_type == SQL_C_WCHAR { 2 } else { 1 };
    let units = usize::try_from(buffer_length.max(0)).unwrap_or(0) / unit;

    match source {
        CharacterSource::Character => {}
        CharacterSource::Numeric => {
            if text::whole_digit_count(text.as_ref()) >= units {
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
        CharacterSource::Date => {
            // The whole date form is 10 characters plus the terminator.
            if units < 11 {
                return Err(ConvertError::out_of_range(
                    "Numeric value out of range: the buffer cannot hold the date",
                ));
            }
        }
        CharacterSource::Time => {
            // The whole time form is 8 characters plus the terminator.
            if units < 9 {
                return Err(ConvertError::out_of_range(
                    "Numeric value out of range: the buffer cannot hold the time",
                ));
            }
        }
        CharacterSource::Guid => {
            // The canonical GUID form is 36 characters plus the terminator.
            if units < 37 {
                return Err(ConvertError::out_of_range(
                    "Numeric value out of range: the buffer cannot hold the GUID",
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
        // Only a character source's encoding is independent of `BufferLength`;
        // every whole-part category above validated against it.
        length_independent: source == CharacterSource::Character,
    })
}

#[cfg(test)]
mod tests {
    use crate::odbc::domain::{
        Cell, Column, DateValue, DecimalValue, TimeValue, TimestampValue, Value, ValueKind,
    };

    use super::*;
    use crate::odbc::convert::SqlValue;
    use crate::odbc::convert::alloc_counter::count_allocations;
    use crate::odbc::convert::types::{
        SQL_BINARY, SQL_BIT, SQL_C_BINARY, SQL_C_BIT, SQL_C_CHAR, SQL_C_DATE, SQL_C_DEFAULT,
        SQL_C_DOUBLE, SQL_C_FLOAT, SQL_C_GUID, SQL_C_INTERVAL_DAY, SQL_C_INTERVAL_DAY_TO_HOUR,
        SQL_C_INTERVAL_MINUTE_TO_SECOND, SQL_C_INTERVAL_MONTH, SQL_C_INTERVAL_YEAR, SQL_C_LONG,
        SQL_C_NUMERIC, SQL_C_SHORT, SQL_C_SLONG, SQL_C_SSHORT, SQL_C_STINYINT, SQL_C_TIME,
        SQL_C_TIMESTAMP, SQL_C_TINYINT, SQL_C_TYPE_DATE, SQL_C_TYPE_TIME, SQL_C_TYPE_TIMESTAMP,
        SQL_C_UTINYINT, SQL_C_WCHAR, SQL_DECIMAL, SQL_DOUBLE, SQL_INTEGER,
        SQL_INTERVAL_DAY_TO_HOUR, SQL_INTERVAL_MINUTE_TO_SECOND, SQL_INTERVAL_YEAR, SQL_NUMERIC,
        SQL_TYPE_DATE, SQL_TYPE_TIME, SQL_TYPE_TIMESTAMP, SQL_VARCHAR,
    };
    use crate::odbc::convert::value_from_cell;

    fn fixed_data(bytes: impl AsRef<[u8]>) -> TargetData<'static> {
        TargetData::Fixed(FixedTarget::from_slice(bytes.as_ref()))
    }

    fn binary_target(bytes: Vec<u8>) -> TargetData<'static> {
        TargetData::Binary(Cow::Owned(bytes))
    }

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

    fn text(conversion: Conversion<'_>) -> String {
        match conversion.data {
            TargetData::Char(text) | TargetData::Wchar(text) => text.into_owned(),
            other => panic!("expected a character target, got {other:?}"),
        }
    }

    #[test]
    fn fixed_target_accepts_the_largest_image() {
        let bytes = [0xA5u8; FIXED_TARGET_BYTES];
        let target = FixedTarget::from_slice(&bytes);
        assert_eq!(target.as_slice(), bytes);
        assert_eq!(target.len(), FIXED_TARGET_BYTES);
    }

    #[test]
    #[should_panic(expected = "at most 28 bytes, got 29")]
    fn fixed_target_rejects_an_oversized_image() {
        let _ = FixedTarget::from_slice(&[0u8; FIXED_TARGET_BYTES + 1]);
    }

    #[test]
    fn unknown_target_is_hy003() {
        let error = convert(&SqlValue::Integer(1), &column(4, 0), 9999, 64).unwrap_err();
        assert_eq!(error.sql_state, "HY003");
    }

    #[test]
    fn default_target_resolves_from_the_sql_type() {
        let integer = convert(&SqlValue::Integer(1), &column(4, 0), SQL_C_DEFAULT, 64).unwrap();
        assert_eq!(integer.data, fixed_data(1_i32.to_le_bytes()));

        let decimal = convert(
            &SqlValue::Decimal {
                unscaled: 500_000,
                scale: 2,
            },
            &column(3, 2),
            SQL_C_DEFAULT,
            64,
        )
        .unwrap();
        assert_eq!(text(decimal), "5000.00");

        let binary_value = SqlValue::Binary(vec![0, 1, 0xff]);
        let binary = convert(&binary_value, &column(-2, 0), SQL_C_DEFAULT, 64).unwrap();
        assert_eq!(binary.data, binary_target(vec![0, 1, 0xff]));

        let timestamp_value = SqlValue::Timestamp(timestamp());
        let timestamp = convert(&timestamp_value, &column(93, 3), SQL_C_DEFAULT, 64).unwrap();
        assert!(matches!(timestamp.data, TargetData::Fixed(ref bytes) if bytes.len() == 16));
    }

    #[test]
    fn default_target_resolves_interval_sql_types() {
        let cases = [
            (SQL_INTERVAL_YEAR, SQL_C_INTERVAL_YEAR, "INTERVAL '63' YEAR"),
            (
                SQL_INTERVAL_DAY_TO_HOUR,
                SQL_C_INTERVAL_DAY_TO_HOUR,
                "INTERVAL '63 12' DAY TO HOUR",
            ),
            (
                SQL_INTERVAL_MINUTE_TO_SECOND,
                SQL_C_INTERVAL_MINUTE_TO_SECOND,
                "INTERVAL '39:59.163' MINUTE TO SECOND(3)",
            ),
        ];
        for (sql_type, target, literal) in cases {
            let value = SqlValue::Text(literal.to_owned());
            let col = column(sql_type, 0);
            assert_eq!(
                convert(&value, &col, SQL_C_DEFAULT, 0).unwrap(),
                convert(&value, &col, target, 0).unwrap(),
                "SQL type {sql_type}"
            );
        }
    }

    #[test]
    fn default_target_of_an_unknown_sql_type_is_hyc00() {
        let error =
            convert(&SqlValue::Integer(1), &column(1234, 0), SQL_C_DEFAULT, 64).unwrap_err();
        assert_eq!(error.sql_state, "HYC00");
    }

    #[test]
    fn binary_from_character_is_text_bytes() {
        let ansi_value = SqlValue::Text("Alice".to_owned());
        let ansi = convert(&ansi_value, &column(SQL_VARCHAR, 0), SQL_C_BINARY, 64).unwrap();
        assert_eq!(ansi.warning, None);
        assert_eq!(ansi.data, binary_target(b"Alice".to_vec()));

        let wide_value = SqlValue::Text("Alice".to_owned());
        let wide = convert(&wide_value, &column(SQL_WVARCHAR, 0), SQL_C_BINARY, 64).unwrap();
        assert_eq!(
            wide.data,
            binary_target(vec![
                0x41, 0x00, 0x6c, 0x00, 0x69, 0x00, 0x63, 0x00, 0x65, 0x00,
            ])
        );

        // A zero buffer still returns the full image; the entrypoint part-reads
        // it with `01004`.
        let zero_value = SqlValue::Text("Alice".to_owned());
        let zero = convert(&zero_value, &column(SQL_VARCHAR, 0), SQL_C_BINARY, 0).unwrap();
        assert_eq!(zero.data, binary_target(b"Alice".to_vec()));
    }

    #[test]
    fn binary_from_integer_is_natural_width() {
        let cases = [
            (SqlValue::Integer(200), column(SQL_TINYINT, 0), vec![0xc8]),
            (
                SqlValue::Integer(-2),
                column(SQL_SMALLINT, 0),
                vec![0xfe, 0xff],
            ),
            (
                SqlValue::Integer(5000),
                column(SQL_INTEGER, 0),
                vec![0x88, 0x13, 0x00, 0x00],
            ),
            (
                SqlValue::Integer(-9),
                column(SQL_BIGINT, 0),
                vec![0xf7, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff],
            ),
        ];
        for (value, col, expected) in cases {
            let conversion = convert(&value, &col, SQL_C_BINARY, expected.len() as isize).unwrap();
            assert_eq!(conversion.warning, None);
            assert_eq!(conversion.data, binary_target(expected), "{value:?}");
        }
        // An undersized buffer is `22003` with no image.
        assert_eq!(
            convert(
                &SqlValue::Integer(5000),
                &column(SQL_INTEGER, 0),
                SQL_C_BINARY,
                3
            )
            .unwrap_err()
            .sql_state,
            "22003"
        );
    }

    #[test]
    fn tinyint_cell_converts_to_signed_targets_binary_and_text() {
        let value = SqlValue::Integer(-1);
        let col = column(SQL_TINYINT, 0);

        let signed = convert(&value, &col, SQL_C_STINYINT, 1).unwrap();
        assert_eq!(signed.warning, None);
        assert_eq!(signed.data, fixed_data(vec![0xff]));
        assert_eq!(fixed(&signed).len(), 1);

        let default = convert(&value, &col, SQL_C_DEFAULT, 1).unwrap();
        assert_eq!(default, signed);

        let binary = convert(&value, &col, SQL_C_BINARY, 1).unwrap();
        assert_eq!(binary.warning, None);
        assert_eq!(binary.data, binary_target(vec![0xff]));

        let text = convert(&value, &col, SQL_C_CHAR, 4).unwrap();
        assert_eq!(text.data, TargetData::Char(Cow::Owned("-1".to_owned())));

        assert_eq!(
            convert(&value, &col, SQL_C_UTINYINT, 1)
                .unwrap_err()
                .sql_state,
            "22003"
        );
    }

    #[test]
    fn binary_from_decimal_is_exact_text() {
        let value = SqlValue::Decimal {
            unscaled: 500_000,
            scale: 2,
        };
        let conversion = convert(&value, &column(SQL_DECIMAL, 2), SQL_C_BINARY, 7).unwrap();
        assert_eq!(conversion.warning, None);
        assert_eq!(conversion.data, binary_target(b"5000.00".to_vec()));
        assert_eq!(
            convert(&value, &column(SQL_DECIMAL, 2), SQL_C_BINARY, 6)
                .unwrap_err()
                .sql_state,
            "22003"
        );
    }

    #[test]
    fn binary_from_approximate_is_ieee() {
        let real = convert(
            &SqlValue::Double(4.5),
            &column(SQL_REAL, 0),
            SQL_C_BINARY,
            4,
        )
        .unwrap();
        assert_eq!(real.warning, None);
        assert_eq!(real.data, binary_target(vec![0x00, 0x00, 0x90, 0x40]));

        let double = convert(
            &SqlValue::Double(4.5),
            &column(SQL_DOUBLE, 0),
            SQL_C_BINARY,
            8,
        )
        .unwrap();
        assert_eq!(
            double.data,
            binary_target(vec![0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x12, 0x40])
        );

        assert_eq!(
            convert(
                &SqlValue::Double(4.5),
                &column(SQL_REAL, 0),
                SQL_C_BINARY,
                3
            )
            .unwrap_err()
            .sql_state,
            "22003"
        );
    }

    #[test]
    fn binary_from_bit_is_one_byte() {
        let yes = convert(&SqlValue::Bit(true), &column(SQL_BIT, 0), SQL_C_BINARY, 1).unwrap();
        assert_eq!(yes.data, binary_target(vec![0x01]));
        let no = convert(&SqlValue::Bit(false), &column(SQL_BIT, 0), SQL_C_BINARY, 1).unwrap();
        assert_eq!(no.data, binary_target(vec![0x00]));
        assert_eq!(
            convert(&SqlValue::Bit(true), &column(SQL_BIT, 0), SQL_C_BINARY, 0)
                .unwrap_err()
                .sql_state,
            "22003"
        );
    }

    #[test]
    fn binary_from_temporal_is_c_struct() {
        let date_value = SqlValue::Date(date());
        let date_image = convert(&date_value, &column(SQL_TYPE_DATE, 0), SQL_C_BINARY, 6).unwrap();
        assert_eq!(
            date_image.data,
            binary_target(vec![0xe7, 0x07, 0x01, 0x00, 0x0f, 0x00])
        );

        let time_value = SqlValue::Time(time(0));
        let time_image = convert(&time_value, &column(SQL_TYPE_TIME, 0), SQL_C_BINARY, 6).unwrap();
        assert_eq!(
            time_image.data,
            binary_target(vec![0x0a, 0x00, 0x1e, 0x00, 0x00, 0x00])
        );

        let timestamp_value = SqlValue::Timestamp(timestamp());
        let timestamp_image = convert(
            &timestamp_value,
            &column(SQL_TYPE_TIMESTAMP, 3),
            SQL_C_BINARY,
            16,
        )
        .unwrap();
        assert_eq!(
            timestamp_image.data,
            binary_target(vec![
                0xe7, 0x07, 0x01, 0x00, 0x0f, 0x00, 0x0a, 0x00, 0x1e, 0x00, 0x00, 0x00, 0x00, 0x00,
                0x00, 0x00,
            ])
        );

        assert_eq!(
            convert(
                &SqlValue::Date(date()),
                &column(SQL_TYPE_DATE, 0),
                SQL_C_BINARY,
                5
            )
            .unwrap_err()
            .sql_state,
            "22003"
        );
    }

    #[test]
    fn binary_from_binary_and_guid_are_unchanged() {
        let binary = SqlValue::Binary(vec![0x00, 0x01, 0xff]);
        let full = convert(&binary, &column(SQL_BINARY, 0), SQL_C_BINARY, 3).unwrap();
        assert_eq!(full.data, binary_target(vec![0x00, 0x01, 0xff]));
        // A zero buffer returns the full image; the entrypoint part-reads it
        // with `01004`.
        let zero = convert(&binary, &column(SQL_BINARY, 0), SQL_C_BINARY, 0).unwrap();
        assert_eq!(zero.data, binary_target(vec![0x00, 0x01, 0xff]));

        let canonical = SqlValue::Binary(vec![
            0x6f, 0x96, 0x19, 0xff, 0x8b, 0x86, 0xd0, 0x11, 0xb4, 0x2d, 0x00, 0xc0, 0x4f, 0xc9,
            0x64, 0xff,
        ]);
        let expected = vec![
            0xff, 0x19, 0x96, 0x6f, 0x86, 0x8b, 0x11, 0xd0, 0xb4, 0x2d, 0x00, 0xc0, 0x4f, 0xc9,
            0x64, 0xff,
        ];
        let exact = convert(&canonical, &column(SQL_GUID, 0), SQL_C_BINARY, 16).unwrap();
        assert_eq!(exact.data, binary_target(expected));
        assert_eq!(
            convert(&canonical, &column(SQL_GUID, 0), SQL_C_BINARY, 15)
                .unwrap_err()
                .sql_state,
            "22003"
        );
    }

    #[test]
    fn new_targets_with_no_defined_source_are_07006() {
        for target in [
            SQL_C_NUMERIC,
            SQL_C_GUID,
            SQL_C_INTERVAL_YEAR,
            SQL_C_INTERVAL_MINUTE_TO_SECOND,
        ] {
            // A timestamp has no conversion to any of these targets.
            let error = convert(
                &SqlValue::Timestamp(timestamp()),
                &column(93, 3),
                target,
                64,
            )
            .unwrap_err();
            assert_eq!(error.sql_state, "07006", "target {target}");
        }
    }

    #[test]
    fn guid_column_converts_to_guid_and_binary() {
        let canonical = SqlValue::Binary(vec![
            0x6f, 0x96, 0x19, 0xff, 0x8b, 0x86, 0xd0, 0x11, 0xb4, 0x2d, 0x00, 0xc0, 0x4f, 0xc9,
            0x64, 0xff,
        ]);
        let expected = vec![
            0xff, 0x19, 0x96, 0x6f, 0x86, 0x8b, 0x11, 0xd0, 0xb4, 0x2d, 0x00, 0xc0, 0x4f, 0xc9,
            0x64, 0xff,
        ];
        let guid = convert(&canonical, &column(-11, 0), SQL_C_GUID, 0).unwrap();
        assert_eq!(guid.data, fixed_data(expected.clone()));
        let binary = convert(&canonical, &column(-11, 0), SQL_C_BINARY, 16).unwrap();
        assert_eq!(binary.data, binary_target(expected));
        assert_eq!(
            text(convert(&canonical, &column(-11, 0), SQL_C_CHAR, 40).unwrap()),
            "6F9619FF-8B86-D011-B42D-00C04FC964FF"
        );
        // A binary column is not a GUID.
        assert_eq!(
            convert(&canonical, &column(-2, 0), SQL_C_GUID, 0)
                .unwrap_err()
                .sql_state,
            "07006"
        );
    }

    #[test]
    fn guid_character_buffer_below_the_whole_form_is_22003() {
        let canonical = SqlValue::Binary(vec![
            0x6f, 0x96, 0x19, 0xff, 0x8b, 0x86, 0xd0, 0x11, 0xb4, 0x2d, 0x00, 0xc0, 0x4f, 0xc9,
            0x64, 0xff,
        ]);
        // ANSI: the 36-character form plus the terminator is 37 bytes.
        for buffer in [0, 1, 36] {
            assert_eq!(
                convert(&canonical, &column(-11, 0), SQL_C_CHAR, buffer)
                    .unwrap_err()
                    .sql_state,
                "22003",
                "buffer {buffer}"
            );
        }
        let ansi = convert(&canonical, &column(-11, 0), SQL_C_CHAR, 37).unwrap();
        assert_eq!(text(ansi), "6F9619FF-8B86-D011-B42D-00C04FC964FF");

        // Wide: 37 SQLWCHAR units is 74 bytes; 72 bytes is only 36 units.
        assert_eq!(
            convert(&canonical, &column(-11, 0), SQL_C_WCHAR, 72)
                .unwrap_err()
                .sql_state,
            "22003"
        );
        let wide = convert(&canonical, &column(-11, 0), SQL_C_WCHAR, 74).unwrap();
        assert_eq!(text(wide), "6F9619FF-8B86-D011-B42D-00C04FC964FF");
    }

    #[test]
    fn guid_binary_buffer_below_the_raw_form_is_22003() {
        let canonical = SqlValue::Binary(vec![
            0x6f, 0x96, 0x19, 0xff, 0x8b, 0x86, 0xd0, 0x11, 0xb4, 0x2d, 0x00, 0xc0, 0x4f, 0xc9,
            0x64, 0xff,
        ]);
        let expected = vec![
            0xff, 0x19, 0x96, 0x6f, 0x86, 0x8b, 0x11, 0xd0, 0xb4, 0x2d, 0x00, 0xc0, 0x4f, 0xc9,
            0x64, 0xff,
        ];
        for buffer in [0, 15] {
            assert_eq!(
                convert(&canonical, &column(-11, 0), SQL_C_BINARY, buffer)
                    .unwrap_err()
                    .sql_state,
                "22003",
                "buffer {buffer}"
            );
        }
        let exact = convert(&canonical, &column(-11, 0), SQL_C_BINARY, 16).unwrap();
        assert_eq!(exact.data, binary_target(expected));
        // A non-GUID binary source keeps the variable-length behavior.
        let binary = SqlValue::Binary(vec![0, 1, 0xff]);
        assert_eq!(
            convert(&binary, &column(-2, 0), SQL_C_BINARY, 0)
                .unwrap()
                .data,
            binary_target(vec![0, 1, 0xff])
        );
    }

    #[test]
    fn binary_column_renders_hex_to_character() {
        let binary = SqlValue::Binary(vec![0, 1, 0xff]);
        assert_eq!(
            text(convert(&binary, &column(-2, 0), SQL_C_CHAR, 16).unwrap()),
            "0001FF"
        );
        assert_eq!(
            convert(&binary, &column(-2, 0), SQL_C_SLONG, 64)
                .unwrap_err()
                .sql_state,
            "07006"
        );
    }

    #[test]
    fn interval_targets_parse_character_literals() {
        let value = SqlValue::Text("INTERVAL '63' YEAR".to_owned());
        let conversion = convert(&value, &column(12, 0), SQL_C_INTERVAL_YEAR, 0).unwrap();
        assert_eq!(
            conversion.data,
            fixed_data(vec![
                0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x3f, 0x00, 0x00, 0x00, 0x00, 0x00,
                0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00
            ])
        );
        assert_eq!(
            convert(&value, &column(12, 0), SQL_C_INTERVAL_MONTH, 0)
                .unwrap_err()
                .sql_state,
            "22018"
        );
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
    fn character_source_converts_to_character_and_parses_typed_targets() {
        let value = SqlValue::Text("US".to_owned());
        assert_eq!(
            text(convert(&value, &column(12, 0), SQL_C_WCHAR, 64).unwrap()),
            "US"
        );
        // Character data has no numeric or temporal form: invalid text.
        for target in [SQL_C_SLONG, SQL_C_DOUBLE] {
            assert_eq!(
                convert(&value, &column(12, 0), target, 64)
                    .unwrap_err()
                    .sql_state,
                "22018",
                "target {target}"
            );
        }
        assert_eq!(
            convert(&value, &column(12, 0), SQL_C_TYPE_TIMESTAMP, 64)
                .unwrap_err()
                .sql_state,
            "22007"
        );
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
    fn character_numeric_and_temporal_text_dispatch_by_target() {
        let numeric = SqlValue::Text("1234.56".to_owned());
        assert_eq!(
            convert(&numeric, &column(12, 0), SQL_C_SLONG, 0)
                .unwrap()
                .warning,
            Some("01S07")
        );
        assert_eq!(
            convert(&numeric, &column(12, 0), SQL_C_STINYINT, 0)
                .unwrap_err()
                .sql_state,
            "22003"
        );
        assert_eq!(
            convert(&numeric, &column(12, 0), SQL_C_DOUBLE, 0)
                .unwrap()
                .data,
            fixed_data(1234.56_f64.to_le_bytes())
        );

        let date = SqlValue::Text("2023-01-15".to_owned());
        assert_eq!(
            convert(&date, &column(12, 0), SQL_C_TYPE_DATE, 0)
                .unwrap()
                .data,
            fixed_data(vec![0xe7, 0x07, 0x01, 0x00, 0x0f, 0x00])
        );
        assert_eq!(
            convert(&date, &column(12, 0), SQL_C_TYPE_TIMESTAMP, 0)
                .unwrap()
                .data,
            fixed_data(vec![
                0xe7, 0x07, 0x01, 0x00, 0x0f, 0x00, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0
            ])
        );
    }

    #[test]
    fn date_source_converts_to_date_timestamp_and_character() {
        let value = SqlValue::Date(date());
        let col = column(91, 0);

        let date_target = convert(&value, &col, SQL_C_TYPE_DATE, 0).unwrap();
        assert_eq!(date_target.warning, None);
        assert_eq!(
            date_target.data,
            fixed_data(vec![0xe7, 0x07, 0x01, 0x00, 0x0f, 0x00])
        );

        let timestamp_target = convert(&value, &col, SQL_C_TYPE_TIMESTAMP, 0).unwrap();
        assert_eq!(timestamp_target.warning, None);
        assert_eq!(
            timestamp_target.data,
            fixed_data(vec![
                0xe7, 0x07, 0x01, 0x00, 0x0f, 0x00, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0
            ])
        );

        assert_eq!(
            text(convert(&value, &col, SQL_C_CHAR, 64).unwrap()),
            "2023-01-15"
        );
        assert_eq!(
            text(convert(&value, &col, SQL_C_WCHAR, 22).unwrap()),
            "2023-01-15"
        );
    }

    #[test]
    fn date_character_buffer_below_eleven_units_is_22003() {
        let value = SqlValue::Date(date());
        let col = column(91, 0);
        for buffer in [0, 1, 10] {
            assert_eq!(
                convert(&value, &col, SQL_C_CHAR, buffer)
                    .unwrap_err()
                    .sql_state,
                "22003",
                "buffer {buffer}"
            );
        }
        // Wide: 11 SQLWCHAR units is 22 bytes.
        assert_eq!(
            convert(&value, &col, SQL_C_WCHAR, 20)
                .unwrap_err()
                .sql_state,
            "22003"
        );
        assert!(convert(&value, &col, SQL_C_WCHAR, 22).is_ok());
    }

    #[test]
    fn date_to_time_numeric_or_binary_follows_the_matrix() {
        let value = SqlValue::Date(date());
        let col = column(91, 0);
        for target in [
            SQL_C_TYPE_TIME,
            SQL_C_SLONG,
            SQL_C_DOUBLE,
            SQL_C_FLOAT,
            SQL_C_BIT,
        ] {
            assert_eq!(
                convert(&value, &col, target, 0).unwrap_err().sql_state,
                "07006",
                "target {target}"
            );
        }
    }

    #[test]
    fn time_source_converts_to_time_and_character() {
        let value = SqlValue::Time(time(0));
        let col = column(92, 0);

        let time_target = convert(&value, &col, SQL_C_TYPE_TIME, 0).unwrap();
        assert_eq!(time_target.warning, None);
        assert_eq!(
            time_target.data,
            fixed_data(vec![0x0a, 0x00, 0x1e, 0x00, 0, 0])
        );

        assert_eq!(
            text(convert(&value, &col, SQL_C_CHAR, 64).unwrap()),
            "10:30:00"
        );
    }

    #[test]
    fn fractional_time_to_time_struct_warns_01s07() {
        let value = SqlValue::Time(time(123_456_700));
        let conversion = convert(&value, &column(92, 7), SQL_C_TYPE_TIME, 0).unwrap();
        assert_eq!(conversion.warning, Some("01S07"));
        assert_eq!(
            conversion.data,
            fixed_data(vec![0x0a, 0x00, 0x1e, 0x00, 0, 0])
        );
    }

    #[test]
    fn fractional_time_character_uses_the_column_scale() {
        let value = SqlValue::Time(time(123_456_700));
        assert_eq!(
            text(convert(&value, &column(92, 7), SQL_C_CHAR, 64).unwrap()),
            "10:30:00.1234567"
        );
        assert_eq!(
            text(convert(&value, &column(92, 0), SQL_C_CHAR, 64).unwrap()),
            "10:30:00"
        );
    }

    #[test]
    fn time_character_buffer_below_nine_units_is_22003() {
        let value = SqlValue::Time(time(0));
        let col = column(92, 0);
        for buffer in [0, 1, 8] {
            assert_eq!(
                convert(&value, &col, SQL_C_CHAR, buffer)
                    .unwrap_err()
                    .sql_state,
                "22003",
                "buffer {buffer}"
            );
        }
        assert!(convert(&value, &col, SQL_C_CHAR, 9).is_ok());
    }

    #[test]
    fn time_to_date_numeric_or_binary_follows_the_matrix() {
        let value = SqlValue::Time(time(0));
        let col = column(92, 0);
        for target in [
            SQL_C_TYPE_DATE,
            SQL_C_SLONG,
            SQL_C_DOUBLE,
            SQL_C_FLOAT,
            SQL_C_BIT,
        ] {
            assert_eq!(
                convert(&value, &col, target, 0).unwrap_err().sql_state,
                "07006",
                "target {target}"
            );
        }
    }

    #[test]
    fn time_to_timestamp_uses_the_current_date() {
        use crate::odbc::convert::parameter::current_date;
        let value = SqlValue::Time(time(123_456_700));
        let before = current_date();
        let conversion = convert(&value, &column(92, 7), SQL_C_TYPE_TIMESTAMP, 0).unwrap();
        let after = current_date();
        assert_eq!(conversion.warning, None);
        let TargetData::Fixed(bytes) = conversion.data else {
            panic!("expected a fixed timestamp");
        };
        let prefix = &bytes[..6];
        let date_prefix = |date: (i32, u32, u32)| {
            let (year, month, day) = date;
            let mut prefix = Vec::with_capacity(6);
            prefix.extend_from_slice(&(year as i16).to_le_bytes());
            prefix.extend_from_slice(&(month as u16).to_le_bytes());
            prefix.extend_from_slice(&(day as u16).to_le_bytes());
            prefix
        };
        assert!(
            prefix == &date_prefix(before)[..] || prefix == &date_prefix(after)[..],
            "date prefix {prefix:?} is neither {before:?} nor {after:?}"
        );
        assert_eq!(&bytes[6..12], &[0x0a, 0x00, 0x1e, 0x00, 0, 0]);
        assert_eq!(&bytes[12..], &[0, 0, 0, 0]);
    }

    fn fixed<'a>(conversion: &'a Conversion<'_>) -> &'a [u8] {
        match &conversion.data {
            TargetData::Fixed(bytes) => bytes.as_slice(),
            other => panic!("expected a fixed target, got {other:?}"),
        }
    }

    fn date_image(date: (i32, u32, u32)) -> Vec<u8> {
        let (year, month, day) = date;
        let mut image = Vec::with_capacity(6);
        image.extend_from_slice(&(year as i16).to_le_bytes());
        image.extend_from_slice(&(month as u16).to_le_bytes());
        image.extend_from_slice(&(day as u16).to_le_bytes());
        image
    }

    /// A time-only value converted to a timestamp target reads the clock, so
    /// the 2.x and 3.x calls may legitimately straddle midnight; the date
    /// prefix must be one of the two observed dates and everything else must
    /// match.
    fn assert_same_current_date(
        aliased: &Conversion<'_>,
        typed: &Conversion<'_>,
        before: (i32, u32, u32),
        after: (i32, u32, u32),
    ) {
        assert_eq!(aliased.warning, typed.warning);
        let aliased = fixed(aliased);
        let typed = fixed(typed);
        assert_eq!(aliased.len(), 16);
        assert_eq!(typed.len(), 16);
        assert_eq!(&aliased[6..], &typed[6..]);
        for bytes in [aliased, typed] {
            assert!(
                bytes[..6] == date_image(before)[..] || bytes[..6] == date_image(after)[..],
                "date prefix {:?} is neither {before:?} nor {after:?}",
                &bytes[..6]
            );
        }
    }

    #[test]
    fn twodigit_date_target_aliases_type_date() {
        let value = SqlValue::Date(date());
        let col = column(SQL_TYPE_DATE, 0);
        let aliased = convert(&value, &col, SQL_C_DATE, 0).unwrap();
        let typed = convert(&value, &col, SQL_C_TYPE_DATE, 0).unwrap();
        assert_eq!(aliased, typed);
        assert_eq!(aliased.warning, None);
        assert_eq!(
            aliased.data,
            fixed_data(vec![0xe7, 0x07, 0x01, 0x00, 0x0f, 0x00])
        );

        let time = SqlValue::Time(time(0));
        let time_col = column(SQL_TYPE_TIME, 0);
        let aliased = convert(&time, &time_col, SQL_C_DATE, 0)
            .unwrap_err()
            .sql_state;
        assert_eq!(aliased, "07006");
        assert_eq!(
            aliased,
            convert(&time, &time_col, SQL_C_TYPE_DATE, 0)
                .unwrap_err()
                .sql_state
        );
    }

    #[test]
    fn twodigit_time_target_aliases_type_time() {
        let value = SqlValue::Time(time(0));
        let col = column(SQL_TYPE_TIME, 0);
        let aliased = convert(&value, &col, SQL_C_TIME, 0).unwrap();
        let typed = convert(&value, &col, SQL_C_TYPE_TIME, 0).unwrap();
        assert_eq!(aliased, typed);
        assert_eq!(aliased.warning, None);
        assert_eq!(aliased.data, fixed_data(vec![0x0a, 0x00, 0x1e, 0x00, 0, 0]));

        let fractional = SqlValue::Time(time(123_456_700));
        let fractional_col = column(SQL_TYPE_TIME, 7);
        let aliased = convert(&fractional, &fractional_col, SQL_C_TIME, 0).unwrap();
        let typed = convert(&fractional, &fractional_col, SQL_C_TYPE_TIME, 0).unwrap();
        assert_eq!(aliased, typed);
        assert_eq!(aliased.warning, Some("01S07"));
        assert_eq!(aliased.data, fixed_data(vec![0x0a, 0x00, 0x1e, 0x00, 0, 0]));

        let date_value = SqlValue::Date(date());
        let date_col = column(SQL_TYPE_DATE, 0);
        assert_eq!(
            convert(&date_value, &date_col, SQL_C_TIME, 0)
                .unwrap_err()
                .sql_state,
            "07006"
        );
        assert_eq!(
            convert(&date_value, &date_col, SQL_C_TYPE_TIME, 0)
                .unwrap_err()
                .sql_state,
            "07006"
        );
    }

    #[test]
    fn twodigit_timestamp_target_aliases_type_timestamp() {
        let value = SqlValue::Timestamp(timestamp());
        let col = column(SQL_TYPE_TIMESTAMP, 0);
        let aliased = convert(&value, &col, SQL_C_TIMESTAMP, 0).unwrap();
        let typed = convert(&value, &col, SQL_C_TYPE_TIMESTAMP, 0).unwrap();
        assert_eq!(aliased, typed);
        assert_eq!(aliased.warning, None);
        assert_eq!(
            aliased.data,
            fixed_data(vec![
                0xe7, 0x07, 0x01, 0x00, 0x0f, 0x00, 0x0a, 0x00, 0x1e, 0x00, 0, 0, 0, 0, 0, 0
            ])
        );

        let date_value = SqlValue::Date(date());
        let date_col = column(SQL_TYPE_DATE, 0);
        let aliased = convert(&date_value, &date_col, SQL_C_TIMESTAMP, 0).unwrap();
        let typed = convert(&date_value, &date_col, SQL_C_TYPE_TIMESTAMP, 0).unwrap();
        assert_eq!(aliased, typed);
        assert_eq!(aliased.warning, None);
        assert_eq!(
            aliased.data,
            fixed_data(vec![
                0xe7, 0x07, 0x01, 0x00, 0x0f, 0x00, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0
            ])
        );

        let time_value = SqlValue::Time(time(123_456_700));
        let time_col = column(SQL_TYPE_TIME, 7);
        let before = crate::odbc::convert::parameter::current_date();
        let aliased = convert(&time_value, &time_col, SQL_C_TIMESTAMP, 0).unwrap();
        let typed = convert(&time_value, &time_col, SQL_C_TYPE_TIMESTAMP, 0).unwrap();
        let after = crate::odbc::convert::parameter::current_date();
        assert_same_current_date(&aliased, &typed, before, after);
        assert_eq!(&fixed(&aliased)[12..], &[0, 0, 0, 0]);
    }

    #[test]
    fn twodigit_targets_from_timestamp_truncate_like_type_targets() {
        let whole = SqlValue::Timestamp(timestamp());
        let col = column(SQL_TYPE_TIMESTAMP, 0);
        let aliased = convert(&whole, &col, SQL_C_DATE, 0).unwrap();
        let typed = convert(&whole, &col, SQL_C_TYPE_DATE, 0).unwrap();
        assert_eq!(aliased, typed);
        assert_eq!(aliased.warning, Some("01S07"));
        assert_eq!(
            aliased.data,
            fixed_data(vec![0xe7, 0x07, 0x01, 0x00, 0x0f, 0x00])
        );

        let mut fractional = timestamp();
        fractional.nanosecond = 123_456_789;
        let fractional_value = SqlValue::Timestamp(fractional);
        let aliased = convert(&fractional_value, &col, SQL_C_TIME, 0).unwrap();
        let typed = convert(&fractional_value, &col, SQL_C_TYPE_TIME, 0).unwrap();
        assert_eq!(aliased, typed);
        assert_eq!(aliased.warning, Some("01S07"));
        assert_eq!(aliased.data, fixed_data(vec![0x0a, 0x00, 0x1e, 0x00, 0, 0]));

        let aliased = convert(&whole, &col, SQL_C_TIMESTAMP, 0).unwrap();
        let typed = convert(&whole, &col, SQL_C_TYPE_TIMESTAMP, 0).unwrap();
        assert_eq!(aliased, typed);
        assert_eq!(aliased.warning, None);
        assert_eq!(
            aliased.data,
            fixed_data(vec![
                0xe7, 0x07, 0x01, 0x00, 0x0f, 0x00, 0x0a, 0x00, 0x1e, 0x00, 0, 0, 0, 0, 0, 0
            ])
        );
    }

    #[test]
    fn twodigit_targets_from_text_parse_like_type_targets() {
        let col = column(SQL_VARCHAR, 0);
        let cases = [
            (
                "2023-01-15",
                SQL_C_DATE,
                SQL_C_TYPE_DATE,
                vec![0xe7, 0x07, 0x01, 0x00, 0x0f, 0x00],
            ),
            (
                "10:30:00",
                SQL_C_TIME,
                SQL_C_TYPE_TIME,
                vec![0x0a, 0x00, 0x1e, 0x00, 0, 0],
            ),
            (
                "2023-01-15 10:30:00",
                SQL_C_TIMESTAMP,
                SQL_C_TYPE_TIMESTAMP,
                vec![
                    0xe7, 0x07, 0x01, 0x00, 0x0f, 0x00, 0x0a, 0x00, 0x1e, 0x00, 0, 0, 0, 0, 0, 0,
                ],
            ),
        ];
        for (text_value, two, three, expected) in cases {
            let value = SqlValue::Text(text_value.to_owned());
            let aliased = convert(&value, &col, two, 0).unwrap();
            let typed = convert(&value, &col, three, 0).unwrap();
            assert_eq!(aliased, typed, "{text_value}");
            assert_eq!(aliased.warning, None, "{text_value}");
            assert_eq!(aliased.data, fixed_data(expected), "{text_value}");
        }

        for target in [SQL_C_DATE, SQL_C_TIME, SQL_C_TIMESTAMP] {
            assert_eq!(
                convert(&SqlValue::Text("not a date".to_owned()), &col, target, 0)
                    .unwrap_err()
                    .sql_state,
                "22007",
                "target {target}"
            );
        }
        assert_eq!(
            convert(&SqlValue::Text("10:30:00".to_owned()), &col, SQL_C_DATE, 0)
                .unwrap_err()
                .sql_state,
            "22018"
        );
        assert_eq!(
            convert(
                &SqlValue::Text("2023-01-15".to_owned()),
                &col,
                SQL_C_TIME,
                0
            )
            .unwrap_err()
            .sql_state,
            "22018"
        );
    }

    #[test]
    fn twodigit_targets_reject_undefined_pairs_with_07006() {
        let date_value = SqlValue::Date(date());
        let time_value = SqlValue::Time(time(0));
        for (value, sql_type, two, three) in [
            (&date_value, SQL_TYPE_DATE, SQL_C_TIME, SQL_C_TYPE_TIME),
            (&time_value, SQL_TYPE_TIME, SQL_C_DATE, SQL_C_TYPE_DATE),
        ] {
            let col = column(sql_type, 0);
            let aliased = convert(value, &col, two, 0).unwrap_err().sql_state;
            assert_eq!(aliased, "07006", "SQL type {sql_type} target {two}");
            assert_eq!(
                aliased,
                convert(value, &col, three, 0).unwrap_err().sql_state
            );
        }

        let integer = SqlValue::Integer(1);
        let double = SqlValue::Double(1.5);
        let bit = SqlValue::Bit(true);
        for (value, sql_type) in [
            (&integer, SQL_INTEGER),
            (&double, SQL_DOUBLE),
            (&bit, SQL_BIT),
        ] {
            let col = column(sql_type, 0);
            for (two, three) in [
                (SQL_C_DATE, SQL_C_TYPE_DATE),
                (SQL_C_TIME, SQL_C_TYPE_TIME),
                (SQL_C_TIMESTAMP, SQL_C_TYPE_TIMESTAMP),
            ] {
                let aliased = convert(value, &col, two, 0).unwrap_err().sql_state;
                assert_eq!(aliased, "07006", "SQL type {sql_type} target {two}");
                assert_eq!(
                    aliased,
                    convert(value, &col, three, 0).unwrap_err().sql_state
                );
            }
        }
    }

    #[test]
    fn twodigit_fixed_targets_ignore_buffer_length() {
        let cases = [
            (SqlValue::Date(date()), SQL_TYPE_DATE, SQL_C_DATE, 6),
            (SqlValue::Time(time(0)), SQL_TYPE_TIME, SQL_C_TIME, 6),
            (
                SqlValue::Timestamp(timestamp()),
                SQL_TYPE_TIMESTAMP,
                SQL_C_TIMESTAMP,
                16,
            ),
        ];
        for (value, sql_type, target, size) in cases {
            let conversion = convert(&value, &column(sql_type, 0), target, 0).unwrap();
            assert_eq!(conversion.warning, None);
            assert_eq!(fixed(&conversion).len(), size, "target {target}");
            assert_eq!(
                CType::try_from(target).unwrap().size(),
                Some(size),
                "target {target}"
            );
        }
    }

    #[test]
    fn twodigit_identifiers_stay_known_and_outside_id_is_hy003() {
        for c_type in [SQL_C_DATE, SQL_C_TIME, SQL_C_TIMESTAMP] {
            assert!(CType::try_from(c_type).is_ok(), "C type {c_type}");
        }
        assert_eq!(
            convert(&SqlValue::Integer(1), &column(SQL_INTEGER, 0), 94, 64)
                .unwrap_err()
                .sql_state,
            "HY003"
        );
    }

    #[test]
    fn odbc2_numeric_targets_alias_the_signed_layouts() {
        let col = column(SQL_INTEGER, 0);
        for (two, three) in [
            (SQL_C_LONG, SQL_C_SLONG),
            (SQL_C_SHORT, SQL_C_SSHORT),
            (SQL_C_TINYINT, SQL_C_STINYINT),
        ] {
            let aliased = convert(&SqlValue::Integer(1), &col, two, 64).unwrap();
            let typed = convert(&SqlValue::Integer(1), &col, three, 64).unwrap();
            assert_eq!(aliased, typed, "C type {two}");
            assert_eq!(aliased.warning, None);
            assert_eq!(
                fixed(&aliased).len(),
                CType::try_from(three).unwrap().size().unwrap()
            );
        }
    }

    fn cell(kind: ValueKind) -> Cell {
        Cell {
            null: false,
            value: Some(Value { kind: Some(kind) }),
        }
    }

    #[test]
    fn fixed_target_conversions_allocate_nothing() {
        let cases = [
            (SQL_INTEGER, 0, ValueKind::Integer(7), SQL_C_SLONG, 4),
            (SQL_DOUBLE, 0, ValueKind::DoubleValue(4.5), SQL_C_DOUBLE, 8),
            (
                SQL_NUMERIC,
                2,
                ValueKind::DecimalValue(DecimalValue {
                    unscaled: 500_000,
                    scale: 2,
                    unscaled_be: Vec::new(),
                }),
                SQL_C_NUMERIC,
                19,
            ),
            (
                SQL_TYPE_TIMESTAMP,
                0,
                ValueKind::Timestamp(timestamp()),
                SQL_C_TYPE_TIMESTAMP,
                16,
            ),
            (
                SQL_VARCHAR,
                0,
                ValueKind::Text("INTERVAL '63' DAY".to_owned()),
                SQL_C_INTERVAL_DAY,
                28,
            ),
        ];
        for (source_type, decimal_digits, kind, target, buffer_length) in cases {
            let col = column(source_type, decimal_digits);
            let source = cell(kind);
            let value = value_from_cell(&col, &source).unwrap();
            let (conversion, allocations) =
                count_allocations(|| convert(&value, &col, target, buffer_length).unwrap());
            let _ = conversion;
            assert_eq!(allocations, 0, "target {target} allocated");
        }
    }

    #[test]
    fn character_and_binary_target_conversions_allocate_nothing() {
        let text_col = column(SQL_VARCHAR, 0);
        let text_cell = cell(ValueKind::Text("Alice".to_owned()));
        let text_value = value_from_cell(&text_col, &text_cell).unwrap();
        for target in [SQL_C_CHAR, SQL_C_WCHAR] {
            let (conversion, allocations) =
                count_allocations(|| convert(&text_value, &text_col, target, 64).unwrap());
            let _ = conversion;
            assert_eq!(allocations, 0, "ASCII text to target {target} allocated");
        }

        let binary_col = column(SQL_BINARY, 0);
        let binary_cell = cell(ValueKind::Binary(vec![0, 1, 0xff]));
        let binary_value = value_from_cell(&binary_col, &binary_cell).unwrap();
        let (conversion, allocations) =
            count_allocations(|| convert(&binary_value, &binary_col, SQL_C_BINARY, 3).unwrap());
        let _ = conversion;
        assert_eq!(allocations, 0, "binary source to SQL_C_BINARY allocated");
    }
}
