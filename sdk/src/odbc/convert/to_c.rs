//! SQL-to-C target dispatch for `SQLGetData` and the bound fetch.
//!
//! Target classification precedes conversion: an identifier that is not a
//! known C type is `HY003`, and `SQL_C_DEFAULT` resolves to the column's
//! default C type. Every source family the appendix maps to a target this
//! driver has not implemented is `HYC00`: `SQL_C_BINARY` accepts a binary
//! source and reports `HYC00` for every other non-null family (character,
//! exact and approximate numeric, bit, date, time, timestamp, and interval),
//! because the appendix defines those pairs but this driver implements no byte
//! layout.
//! `07006` remains for a source/target pair the appendix does not define; for
//! `SQL_C_BINARY` that is unreachable on the representable standard families.
//! Character targets apply the ODBC buffer-length rules here
//! (whole-digit loss for numeric sources and a too-short GUID form are
//! `22003`); the entrypoint owns part-read offsets and the `01004`
//! truncation warning.

use flex_odbc_proto::Column;

use super::ConvertError;
use super::guid;
use super::interval;
use super::numeric;
use super::temporal;
use super::text::{self, CharacterSource};
use super::types::{
    SQL_BIGINT, SQL_BINARY, SQL_BIT, SQL_C_BINARY, SQL_C_BIT, SQL_C_CHAR, SQL_C_DEFAULT,
    SQL_C_DOUBLE, SQL_C_FLOAT, SQL_C_GUID, SQL_C_INTERVAL_DAY, SQL_C_INTERVAL_DAY_TO_HOUR,
    SQL_C_INTERVAL_DAY_TO_MINUTE, SQL_C_INTERVAL_DAY_TO_SECOND, SQL_C_INTERVAL_HOUR,
    SQL_C_INTERVAL_HOUR_TO_MINUTE, SQL_C_INTERVAL_HOUR_TO_SECOND, SQL_C_INTERVAL_MINUTE,
    SQL_C_INTERVAL_MINUTE_TO_SECOND, SQL_C_INTERVAL_MONTH, SQL_C_INTERVAL_SECOND,
    SQL_C_INTERVAL_YEAR, SQL_C_INTERVAL_YEAR_TO_MONTH, SQL_C_NUMERIC, SQL_C_SBIGINT, SQL_C_SLONG,
    SQL_C_SSHORT, SQL_C_STINYINT, SQL_C_TYPE_DATE, SQL_C_TYPE_TIME, SQL_C_TYPE_TIMESTAMP,
    SQL_C_WCHAR, SQL_CHAR, SQL_DATE, SQL_DECIMAL, SQL_DOUBLE, SQL_FLOAT, SQL_GUID, SQL_INTEGER,
    SQL_INTERVAL_DAY, SQL_INTERVAL_DAY_TO_HOUR, SQL_INTERVAL_DAY_TO_MINUTE,
    SQL_INTERVAL_DAY_TO_SECOND, SQL_INTERVAL_HOUR, SQL_INTERVAL_HOUR_TO_MINUTE,
    SQL_INTERVAL_HOUR_TO_SECOND, SQL_INTERVAL_MINUTE, SQL_INTERVAL_MINUTE_TO_SECOND,
    SQL_INTERVAL_MONTH, SQL_INTERVAL_SECOND, SQL_INTERVAL_YEAR, SQL_INTERVAL_YEAR_TO_MONTH,
    SQL_LONGVARBINARY, SQL_LONGVARCHAR, SQL_NUMERIC, SQL_REAL, SQL_SMALLINT, SQL_TIME,
    SQL_TIMESTAMP, SQL_TINYINT, SQL_TYPE_DATE, SQL_TYPE_TIME, SQL_TYPE_TIMESTAMP, SQL_VARBINARY,
    SQL_VARCHAR, SQL_WCHAR, SQL_WLONGVARCHAR, SQL_WVARCHAR, c_type_size, is_character_c_type,
    is_known_c_type,
};
use super::value::SqlValue;

/// The C representation a conversion produced.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TargetData {
    /// A fixed-size C target; the bytes are native little-endian.
    Fixed(Vec<u8>),
    /// A variable-length binary target; the entrypoint applies `BufferLength`
    /// and reports the full available length in the indicator.
    Binary(Vec<u8>),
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
/// fixed-size targets and used for the character range rules, including the
/// GUID source's fixed form, and the binary target's length.
pub fn convert(
    value: &SqlValue,
    column: &Column,
    target_type: i16,
    buffer_length: isize,
) -> Result<Conversion, ConvertError> {
    if !is_known_c_type(target_type) {
        return Err(ConvertError::invalid_target(target_type));
    }
    let target = if target_type == SQL_C_DEFAULT {
        default_c_type(column.type_code).ok_or_else(|| {
            ConvertError::unsupported(format!(
                "Optional feature not implemented: SQL type {} has no default C type",
                column.type_code
            ))
        })?
    } else {
        target_type
    };

    if is_character_c_type(target) {
        return convert_character(value, column, target, buffer_length);
    }

    match target {
        SQL_C_BINARY => convert_binary(value, column, buffer_length),
        SQL_C_NUMERIC => numeric::to_numeric_struct(value),
        SQL_C_GUID => convert_guid(value, column),
        _ if interval::interval_type(target).is_some() => convert_interval(value, target),
        _ => {
            // Every remaining known target is fixed-size; `c_type_size` is the
            // guard that this assumption still holds as targets are added.
            debug_assert!(c_type_size(target).is_some());
            convert_fixed(value, target)
        }
    }
}

/// The appendix's default C type for a concise SQL type, or `None` when the
/// type has no default.
fn default_c_type(type_code: i32) -> Option<i16> {
    let type_code = i16::try_from(type_code).ok()?;
    Some(match type_code {
        SQL_CHAR | SQL_VARCHAR | SQL_LONGVARCHAR | SQL_NUMERIC | SQL_DECIMAL => SQL_C_CHAR,
        SQL_WCHAR | SQL_WVARCHAR | SQL_WLONGVARCHAR => SQL_C_WCHAR,
        SQL_INTEGER => SQL_C_SLONG,
        SQL_SMALLINT => SQL_C_SSHORT,
        SQL_TINYINT => SQL_C_STINYINT,
        SQL_BIGINT => SQL_C_SBIGINT,
        SQL_REAL => SQL_C_FLOAT,
        SQL_FLOAT | SQL_DOUBLE => SQL_C_DOUBLE,
        SQL_BIT => SQL_C_BIT,
        SQL_BINARY | SQL_VARBINARY | SQL_LONGVARBINARY => SQL_C_BINARY,
        SQL_TYPE_DATE | SQL_DATE => SQL_C_TYPE_DATE,
        SQL_TYPE_TIME | SQL_TIME => SQL_C_TYPE_TIME,
        SQL_TYPE_TIMESTAMP | SQL_TIMESTAMP => SQL_C_TYPE_TIMESTAMP,
        SQL_GUID => SQL_C_GUID,
        SQL_INTERVAL_YEAR => SQL_C_INTERVAL_YEAR,
        SQL_INTERVAL_MONTH => SQL_C_INTERVAL_MONTH,
        SQL_INTERVAL_DAY => SQL_C_INTERVAL_DAY,
        SQL_INTERVAL_HOUR => SQL_C_INTERVAL_HOUR,
        SQL_INTERVAL_MINUTE => SQL_C_INTERVAL_MINUTE,
        SQL_INTERVAL_SECOND => SQL_C_INTERVAL_SECOND,
        SQL_INTERVAL_YEAR_TO_MONTH => SQL_C_INTERVAL_YEAR_TO_MONTH,
        SQL_INTERVAL_DAY_TO_HOUR => SQL_C_INTERVAL_DAY_TO_HOUR,
        SQL_INTERVAL_DAY_TO_MINUTE => SQL_C_INTERVAL_DAY_TO_MINUTE,
        SQL_INTERVAL_DAY_TO_SECOND => SQL_C_INTERVAL_DAY_TO_SECOND,
        SQL_INTERVAL_HOUR_TO_MINUTE => SQL_C_INTERVAL_HOUR_TO_MINUTE,
        SQL_INTERVAL_HOUR_TO_SECOND => SQL_C_INTERVAL_HOUR_TO_SECOND,
        SQL_INTERVAL_MINUTE_TO_SECOND => SQL_C_INTERVAL_MINUTE_TO_SECOND,
        _ => return None,
    })
}

/// Binary targets: raw binary data, or a GUID column's `SQLGUID` bytes.
///
/// Every non-binary source family the driver represents (character, exact and
/// approximate numeric, bit, date, time, timestamp, and interval) is `HYC00`:
/// the appendix maps it to `SQL_C_BINARY`, but this driver implements no byte
/// layout. A
/// pair the appendix does not define is `07006`; with the current value enum
/// the only such arm is the defensive `SqlValue::Null` one, since the
/// entrypoint handles NULL cells before conversion.
///
/// The reference fixes a GUID source's binary form at 16 bytes: a smaller
/// buffer is `22003` rather than the entrypoint's `01004` part read. A
/// non-GUID binary source stays variable length and ignores `buffer_length`
/// here.
fn convert_binary(
    value: &SqlValue,
    column: &Column,
    buffer_length: isize,
) -> Result<Conversion, ConvertError> {
    let bytes = match value {
        SqlValue::Binary(bytes) => bytes,
        // Every non-binary source family the driver represents is mapped to
        // `SQL_C_BINARY` by an appendix table, but this driver implements no
        // byte layout for any of them.
        SqlValue::Text(_)
        | SqlValue::Integer(_)
        | SqlValue::Decimal { .. }
        | SqlValue::Double(_)
        | SqlValue::Bit(_)
        | SqlValue::Timestamp(_)
        | SqlValue::Date(_)
        | SqlValue::Time(_) => {
            return Err(ConvertError::unsupported(format!(
                "Optional feature not implemented: SQL data to SQL_C_BINARY from {}",
                source_name(value)
            )));
        }
        // Defensive only: the appendix defines `SQL_C_BINARY` for every
        // representable source family, and NULL cells are handled before
        // conversion.
        _ => {
            return Err(ConvertError::restricted(format!(
                "SQL data to SQL_C_BINARY has no defined conversion from {}",
                source_name(value)
            )));
        }
    };
    if column.type_code == i32::from(SQL_GUID) {
        if buffer_length < 16 {
            return Err(ConvertError::out_of_range(
                "Numeric value out of range: the buffer cannot hold the 16-byte GUID",
            ));
        }
        let guid = guid::sqlguid_bytes(bytes)
            .ok_or_else(|| ConvertError::protocol("a GUID value is not 16 bytes".to_owned()))?;
        return Ok(Conversion {
            data: TargetData::Binary(guid.to_vec()),
            warning: None,
        });
    }
    Ok(Conversion {
        data: TargetData::Binary(bytes.clone()),
        warning: None,
    })
}

/// `SQL_C_GUID`: only a GUID column has the 16-byte `SQLGUID` form.
fn convert_guid(value: &SqlValue, column: &Column) -> Result<Conversion, ConvertError> {
    let SqlValue::Binary(bytes) = value else {
        return Err(ConvertError::restricted(format!(
            "SQL data to SQL_C_GUID has no defined conversion from {}",
            source_name(value)
        )));
    };
    if column.type_code != i32::from(SQL_GUID) {
        return Err(ConvertError::restricted(
            "SQL data to SQL_C_GUID has no defined conversion from a binary column",
        ));
    }
    let guid = guid::sqlguid_bytes(bytes)
        .ok_or_else(|| ConvertError::protocol("a GUID value is not 16 bytes".to_owned()))?;
    Ok(Conversion {
        data: TargetData::Fixed(guid.to_vec()),
        warning: None,
    })
}

/// Interval targets: a character interval literal or an exact numeric source
/// converts; every other source family has no defined conversion (`07006`).
fn convert_interval(value: &SqlValue, target: i16) -> Result<Conversion, ConvertError> {
    match value {
        SqlValue::Text(text) => interval::text_to_fixed(text, target),
        SqlValue::Integer(_) | SqlValue::Decimal { .. } => {
            interval::numeric_to_fixed(value, target)
        }
        _ => Err(ConvertError::restricted(format!(
            "SQL data to an interval C type has no defined conversion from {}",
            source_name(value)
        ))),
    }
}

fn source_name(value: &SqlValue) -> &'static str {
    match value {
        SqlValue::Null => "NULL",
        SqlValue::Integer(_) => "an integer",
        SqlValue::Decimal { .. } => "a decimal",
        SqlValue::Double(_) => "an approximate number",
        SqlValue::Bit(_) => "a bit",
        SqlValue::Text(_) => "character data",
        SqlValue::Timestamp(_) => "a timestamp",
        SqlValue::Date(_) => "a date",
        SqlValue::Time(_) => "a time",
        SqlValue::Binary(_) => "binary data",
    }
}

fn convert_fixed(value: &SqlValue, target: i16) -> Result<Conversion, ConvertError> {
    match value {
        SqlValue::Null => Err(ConvertError::protocol(
            "a NULL value has no fixed C form".to_owned(),
        )),
        SqlValue::Integer(integer) => numeric::integer_to_fixed(*integer, target),
        SqlValue::Decimal { unscaled, scale } => {
            numeric::decimal_to_fixed(*unscaled, *scale, target)
        }
        SqlValue::Double(double) => numeric::double_to_fixed(*double, target),
        SqlValue::Bit(bit) => numeric::bit_to_fixed(*bit, target),
        SqlValue::Timestamp(timestamp) => temporal::timestamp_to_fixed(timestamp, target),
        SqlValue::Date(date) => temporal::date_to_fixed(date, target),
        SqlValue::Time(time) => temporal::time_to_fixed(time, target),
        SqlValue::Text(text) => {
            if is_temporal_c_type(target) {
                temporal::text_to_fixed(text, target)
            } else {
                numeric::text_to_fixed(text, target)
            }
        }
        SqlValue::Binary(_) => Err(ConvertError::restricted(format!(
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
    })
}

#[cfg(test)]
mod tests {
    use flex_odbc_proto::{Column, DateValue, TimeValue, TimestampValue};

    use super::*;
    use crate::odbc::convert::SqlValue;
    use crate::odbc::convert::types::{
        SQL_C_BINARY, SQL_C_BIT, SQL_C_CHAR, SQL_C_DEFAULT, SQL_C_DOUBLE, SQL_C_FLOAT, SQL_C_GUID,
        SQL_C_INTERVAL_MINUTE_TO_SECOND, SQL_C_INTERVAL_YEAR, SQL_C_NUMERIC, SQL_C_SLONG,
        SQL_C_STINYINT, SQL_C_TYPE_DATE, SQL_C_TYPE_TIMESTAMP, SQL_C_WCHAR,
        SQL_INTERVAL_DAY_TO_HOUR, SQL_INTERVAL_MINUTE_TO_SECOND, SQL_INTERVAL_YEAR,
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
    fn default_target_resolves_from_the_sql_type() {
        let integer = convert(&SqlValue::Integer(1), &column(4, 0), SQL_C_DEFAULT, 64).unwrap();
        assert_eq!(
            integer.data,
            TargetData::Fixed(1_i32.to_le_bytes().to_vec())
        );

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

        let binary = convert(
            &SqlValue::Binary(vec![0, 1, 0xff]),
            &column(-2, 0),
            SQL_C_DEFAULT,
            64,
        )
        .unwrap();
        assert_eq!(binary.data, TargetData::Binary(vec![0, 1, 0xff]));

        let timestamp = convert(
            &SqlValue::Timestamp(timestamp()),
            &column(93, 3),
            SQL_C_DEFAULT,
            64,
        )
        .unwrap();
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
    fn non_binary_sources_to_binary_are_hyc00() {
        let cases = [
            (SqlValue::Text("abc".to_owned()), column(12, 0)),
            (SqlValue::Integer(1), column(4, 0)),
            (
                SqlValue::Decimal {
                    unscaled: 1234,
                    scale: 2,
                },
                column(3, 2),
            ),
            (SqlValue::Double(1.5), column(8, 0)),
            (SqlValue::Bit(true), column(-7, 0)),
            (SqlValue::Timestamp(timestamp()), column(93, 3)),
        ];
        for (value, col) in cases {
            let error = convert(&value, &col, SQL_C_BINARY, 16).unwrap_err();
            assert_eq!(error.sql_state, "HYC00", "{value:?}");
        }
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
        assert_eq!(guid.data, TargetData::Fixed(expected.clone()));
        let binary = convert(&canonical, &column(-11, 0), SQL_C_BINARY, 16).unwrap();
        assert_eq!(binary.data, TargetData::Binary(expected));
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
        assert_eq!(exact.data, TargetData::Binary(expected));
        // A non-GUID binary source keeps the variable-length behavior.
        let binary = SqlValue::Binary(vec![0, 1, 0xff]);
        assert_eq!(
            convert(&binary, &column(-2, 0), SQL_C_BINARY, 0)
                .unwrap()
                .data,
            TargetData::Binary(vec![0, 1, 0xff])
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
            TargetData::Fixed(vec![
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
            TargetData::Fixed(1234.56_f64.to_le_bytes().to_vec())
        );

        let date = SqlValue::Text("2023-01-15".to_owned());
        assert_eq!(
            convert(&date, &column(12, 0), SQL_C_TYPE_DATE, 0)
                .unwrap()
                .data,
            TargetData::Fixed(vec![0xe7, 0x07, 0x01, 0x00, 0x0f, 0x00])
        );
        assert_eq!(
            convert(&date, &column(12, 0), SQL_C_TYPE_TIMESTAMP, 0)
                .unwrap()
                .data,
            TargetData::Fixed(vec![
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
            TargetData::Fixed(vec![0xe7, 0x07, 0x01, 0x00, 0x0f, 0x00])
        );

        let timestamp_target = convert(&value, &col, SQL_C_TYPE_TIMESTAMP, 0).unwrap();
        assert_eq!(timestamp_target.warning, None);
        assert_eq!(
            timestamp_target.data,
            TargetData::Fixed(vec![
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
        assert_eq!(
            convert(&value, &col, SQL_C_BINARY, 0)
                .unwrap_err()
                .sql_state,
            "HYC00"
        );
    }

    #[test]
    fn time_source_converts_to_time_and_character() {
        let value = SqlValue::Time(time(0));
        let col = column(92, 0);

        let time_target = convert(&value, &col, SQL_C_TYPE_TIME, 0).unwrap();
        assert_eq!(time_target.warning, None);
        assert_eq!(
            time_target.data,
            TargetData::Fixed(vec![0x0a, 0x00, 0x1e, 0x00, 0, 0])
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
            TargetData::Fixed(vec![0x0a, 0x00, 0x1e, 0x00, 0, 0])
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
        assert_eq!(
            convert(&value, &col, SQL_C_BINARY, 0)
                .unwrap_err()
                .sql_state,
            "HYC00"
        );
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
}
