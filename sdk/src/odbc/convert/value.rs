//! Decoding the typed wire cell into a host value.
//!
//! `Column.type_code` names the SQL type and the `Value` variant must belong to
//! that type's family. A mismatch, a NULL cell that carries a value, a non-NULL
//! cell without one, or a malformed value is a protocol error; `SQLGetData`
//! surfaces it as `SQL_ERROR`/`HY000` rather than panicking or failing the
//! fetch that produced the row.

use std::borrow::Cow;

use crate::odbc::domain::{Cell, Column, DateValue, TimeValue, TimestampValue, Value, ValueKind};

use super::ConvertError;
use super::types::{
    SQL_BIGINT, SQL_BINARY, SQL_BIT, SQL_CHAR, SQL_DECIMAL, SQL_DOUBLE, SQL_FLOAT, SQL_GUID,
    SQL_INTEGER, SQL_LONGVARBINARY, SQL_LONGVARCHAR, SQL_NUMERIC, SQL_REAL, SQL_SMALLINT,
    SQL_TINYINT, SQL_TYPE_DATE, SQL_TYPE_TIME, SQL_TYPE_TIMESTAMP, SQL_VARBINARY, SQL_VARCHAR,
    SQL_WCHAR, SQL_WLONGVARCHAR, SQL_WVARCHAR,
};

/// One decoded, validated cell value.
#[derive(Debug, Clone, PartialEq)]
pub enum SqlValue {
    Null,
    Integer(i64),
    Decimal { unscaled: i128, scale: i32 },
    Double(f64),
    Bit(bool),
    Text(String),
    Timestamp(TimestampValue),
    Date(DateValue),
    Time(TimeValue),
    Binary(Vec<u8>),
}

/// A borrowed decoded cell value.
///
/// Text and binary cells borrow from the wire or domain cell; the others are
/// scalars. This is what the fetch and conversion paths decode into, so a
/// per-cell conversion does not clone the cell payload.
#[derive(Debug, Clone, PartialEq)]
pub enum SqlValueRef<'a> {
    Null,
    Integer(i64),
    Decimal { unscaled: i128, scale: i32 },
    Double(f64),
    Bit(bool),
    Text(Cow<'a, str>),
    Timestamp(TimestampValue),
    Date(DateValue),
    Time(TimeValue),
    Binary(Cow<'a, [u8]>),
}

impl SqlValueRef<'_> {
    /// Take an owned copy of the borrowed value.
    pub fn into_owned(self) -> SqlValue {
        match self {
            Self::Null => SqlValue::Null,
            Self::Integer(integer) => SqlValue::Integer(integer),
            Self::Decimal { unscaled, scale } => SqlValue::Decimal { unscaled, scale },
            Self::Double(double) => SqlValue::Double(double),
            Self::Bit(bit) => SqlValue::Bit(bit),
            Self::Text(text) => SqlValue::Text(text.into_owned()),
            Self::Timestamp(timestamp) => SqlValue::Timestamp(timestamp),
            Self::Date(date) => SqlValue::Date(date),
            Self::Time(time) => SqlValue::Time(time),
            Self::Binary(bytes) => SqlValue::Binary(bytes.into_owned()),
        }
    }
}

impl PartialEq<SqlValue> for SqlValueRef<'_> {
    fn eq(&self, other: &SqlValue) -> bool {
        match (self, other) {
            (Self::Null, SqlValue::Null) => true,
            (Self::Integer(left), SqlValue::Integer(right)) => left == right,
            (
                Self::Decimal {
                    unscaled: left_unscaled,
                    scale: left_scale,
                },
                SqlValue::Decimal {
                    unscaled: right_unscaled,
                    scale: right_scale,
                },
            ) => left_unscaled == right_unscaled && left_scale == right_scale,
            (Self::Double(left), SqlValue::Double(right)) => left == right,
            (Self::Bit(left), SqlValue::Bit(right)) => left == right,
            (Self::Text(left), SqlValue::Text(right)) => left.as_ref() == right,
            (Self::Timestamp(left), SqlValue::Timestamp(right)) => left == right,
            (Self::Date(left), SqlValue::Date(right)) => left == right,
            (Self::Time(left), SqlValue::Time(right)) => left == right,
            (Self::Binary(left), SqlValue::Binary(right)) => left.as_ref() == right.as_slice(),
            _ => false,
        }
    }
}

/// A borrowed view of a value for conversion: owned `SqlValue` or `SqlValueRef`.
pub trait ValueSource {
    fn view(&self) -> SqlValueRef<'_>;
}

impl ValueSource for SqlValue {
    fn view(&self) -> SqlValueRef<'_> {
        match self {
            Self::Null => SqlValueRef::Null,
            Self::Integer(integer) => SqlValueRef::Integer(*integer),
            Self::Decimal { unscaled, scale } => SqlValueRef::Decimal {
                unscaled: *unscaled,
                scale: *scale,
            },
            Self::Double(double) => SqlValueRef::Double(*double),
            Self::Bit(bit) => SqlValueRef::Bit(*bit),
            Self::Text(text) => SqlValueRef::Text(Cow::Borrowed(text.as_str())),
            Self::Timestamp(timestamp) => SqlValueRef::Timestamp(*timestamp),
            Self::Date(date) => SqlValueRef::Date(*date),
            Self::Time(time) => SqlValueRef::Time(*time),
            Self::Binary(bytes) => SqlValueRef::Binary(Cow::Borrowed(bytes.as_slice())),
        }
    }
}

impl ValueSource for SqlValueRef<'_> {
    fn view(&self) -> SqlValueRef<'_> {
        match self {
            Self::Null => SqlValueRef::Null,
            Self::Integer(integer) => SqlValueRef::Integer(*integer),
            Self::Decimal { unscaled, scale } => SqlValueRef::Decimal {
                unscaled: *unscaled,
                scale: *scale,
            },
            Self::Double(double) => SqlValueRef::Double(*double),
            Self::Bit(bit) => SqlValueRef::Bit(*bit),
            Self::Text(text) => SqlValueRef::Text(Cow::Borrowed(text.as_ref())),
            Self::Timestamp(timestamp) => SqlValueRef::Timestamp(*timestamp),
            Self::Date(date) => SqlValueRef::Date(*date),
            Self::Time(time) => SqlValueRef::Time(*time),
            Self::Binary(bytes) => SqlValueRef::Binary(Cow::Borrowed(bytes.as_ref())),
        }
    }
}

/// The column descriptor fields conversion reads, for the domain and wire types.
pub trait ColumnMeta {
    fn name(&self) -> &str;
    fn type_code(&self) -> i32;
    fn decimal_digits(&self) -> i32;
}

impl ColumnMeta for Column {
    fn name(&self) -> &str {
        &self.name
    }

    fn type_code(&self) -> i32 {
        self.type_code
    }

    fn decimal_digits(&self) -> i32 {
        self.decimal_digits
    }
}

impl ColumnMeta for flex_odbc_proto::Column {
    fn name(&self) -> &str {
        &self.name
    }

    fn type_code(&self) -> i32 {
        self.type_code
    }

    fn decimal_digits(&self) -> i32 {
        self.decimal_digits
    }
}

/// A wire or domain cell that can be decoded without cloning its payload.
pub trait CellSource {
    fn is_null(&self) -> bool;
    fn has_value(&self) -> bool;
    fn decode(&self) -> Result<SqlValueRef<'_>, ConvertError>;
}

impl CellSource for Cell {
    fn is_null(&self) -> bool {
        self.null
    }

    fn has_value(&self) -> bool {
        self.value.is_some()
    }

    fn decode(&self) -> Result<SqlValueRef<'_>, ConvertError> {
        let Some(value) = &self.value else {
            return Err(ConvertError::protocol(
                "a non-NULL cell has no value".to_owned(),
            ));
        };
        let Some(kind) = value.kind.as_ref() else {
            return Err(ConvertError::protocol(
                "a non-NULL cell has no value kind".to_owned(),
            ));
        };
        match kind {
            ValueKind::Integer(integer) => Ok(SqlValueRef::Integer(*integer)),
            ValueKind::DecimalValue(decimal) => {
                decode_decimal(decimal.unscaled, decimal.scale, &decimal.unscaled_be)
            }
            ValueKind::DoubleValue(double) => decode_double(*double),
            ValueKind::Bit(bit) => Ok(SqlValueRef::Bit(*bit)),
            ValueKind::Text(text) => Ok(SqlValueRef::Text(Cow::Borrowed(text.as_str()))),
            ValueKind::Timestamp(timestamp) => decode_timestamp(timestamp),
            ValueKind::Binary(binary) => Ok(SqlValueRef::Binary(Cow::Borrowed(binary.as_slice()))),
            ValueKind::Date(date) => decode_date(date),
            ValueKind::Time(time) => decode_time(time),
        }
    }
}

impl CellSource for flex_odbc_proto::Cell {
    fn is_null(&self) -> bool {
        self.null
    }

    fn has_value(&self) -> bool {
        self.value.is_some()
    }

    fn decode(&self) -> Result<SqlValueRef<'_>, ConvertError> {
        use flex_odbc_proto::value::Kind;

        let Some(value) = &self.value else {
            return Err(ConvertError::protocol(
                "a non-NULL cell has no value".to_owned(),
            ));
        };
        let Some(kind) = value.kind.as_ref() else {
            return Err(ConvertError::protocol(
                "a non-NULL cell has no value kind".to_owned(),
            ));
        };
        match kind {
            Kind::Integer(integer) => Ok(SqlValueRef::Integer(*integer)),
            Kind::DecimalValue(decimal) => {
                decode_decimal(decimal.unscaled, decimal.scale, &decimal.unscaled_be)
            }
            Kind::DoubleValue(double) => decode_double(*double),
            Kind::Bit(bit) => Ok(SqlValueRef::Bit(*bit)),
            Kind::Text(text) => Ok(SqlValueRef::Text(Cow::Borrowed(text.as_str()))),
            Kind::Timestamp(timestamp) => decode_timestamp(&TimestampValue {
                year: timestamp.year,
                month: timestamp.month,
                day: timestamp.day,
                hour: timestamp.hour,
                minute: timestamp.minute,
                second: timestamp.second,
                nanosecond: timestamp.nanosecond,
            }),
            Kind::Binary(binary) => Ok(SqlValueRef::Binary(Cow::Borrowed(binary.as_slice()))),
            Kind::Date(date) => decode_date(&DateValue {
                year: date.year,
                month: date.month,
                day: date.day,
            }),
            Kind::Time(time) => decode_time(&TimeValue {
                hour: time.hour,
                minute: time.minute,
                second: time.second,
                nanosecond: time.nanosecond,
            }),
        }
    }
}

fn decode_decimal(
    unscaled: i64,
    scale: i32,
    unscaled_be: &[u8],
) -> Result<SqlValueRef<'static>, ConvertError> {
    // ODBC's maximum numeric precision is 38 digits; a scale above it is
    // malformed and would otherwise drive an unbounded text allocation in the
    // renderer.
    if !(0..=38).contains(&scale) {
        return Err(ConvertError::protocol(format!(
            "decimal scale {scale} is outside 0..=38"
        )));
    }
    // A non-empty `unscaled_be` is authoritative and widens the value to
    // `i128`; an empty or absent field falls back to the legacy `i64` form.
    let unscaled = if unscaled_be.is_empty() {
        i128::from(unscaled)
    } else {
        super::decimal::decode_unscaled_be(unscaled_be).map_err(|_| {
            ConvertError::protocol(
                "a decimal unscaled_be value is outside the i128 range".to_owned(),
            )
        })?
    };
    Ok(SqlValueRef::Decimal { unscaled, scale })
}

fn decode_double(double: f64) -> Result<SqlValueRef<'static>, ConvertError> {
    if !double.is_finite() {
        return Err(ConvertError::protocol(
            "a double value is not finite".to_owned(),
        ));
    }
    Ok(SqlValueRef::Double(double))
}

fn decode_timestamp(timestamp: &TimestampValue) -> Result<SqlValueRef<'static>, ConvertError> {
    if !valid_timestamp(timestamp) {
        return Err(ConvertError::protocol(
            "a timestamp value has an invalid calendar field".to_owned(),
        ));
    }
    Ok(SqlValueRef::Timestamp(*timestamp))
}

fn decode_date(date: &DateValue) -> Result<SqlValueRef<'static>, ConvertError> {
    if !valid_date(date) {
        return Err(ConvertError::protocol(
            "a date value has an invalid calendar field".to_owned(),
        ));
    }
    Ok(SqlValueRef::Date(*date))
}

fn decode_time(time: &TimeValue) -> Result<SqlValueRef<'static>, ConvertError> {
    if !valid_time(time) {
        return Err(ConvertError::protocol(
            "a time value has an invalid clock field".to_owned(),
        ));
    }
    Ok(SqlValueRef::Time(*time))
}

/// Decode and validate a cell against its column descriptor, borrowing its payload.
pub fn value_from_cell<'a, C, K>(column: &C, cell: &'a K) -> Result<SqlValueRef<'a>, ConvertError>
where
    C: ColumnMeta + ?Sized,
    K: CellSource + ?Sized,
{
    if cell.is_null() {
        if cell.has_value() {
            return Err(ConvertError::protocol(format!(
                "column {:?}: a NULL cell carries a value",
                column.name()
            )));
        }
        return Ok(SqlValueRef::Null);
    }

    let decoded = cell.decode().map_err(|error| {
        ConvertError::protocol(format!("column {:?}: {}", column.name(), error.message))
    })?;
    decoded.validate_family(column)?;
    Ok(decoded)
}

impl SqlValueRef<'_> {
    fn validate_family<C: ColumnMeta + ?Sized>(&self, column: &C) -> Result<(), ConvertError> {
        let Ok(type_code) = i16::try_from(column.type_code()) else {
            return Err(ConvertError::protocol(format!(
                "column {:?}: SQL type {} is outside the SQLSMALLINT range",
                column.name(),
                column.type_code()
            )));
        };
        let matches = match self {
            Self::Null => true,
            Self::Integer(integer) => integer_in_range(type_code, *integer),
            Self::Decimal { scale, .. } => {
                matches!(type_code, SQL_NUMERIC | SQL_DECIMAL) && *scale == column.decimal_digits()
            }
            Self::Double(_) => matches!(type_code, SQL_REAL | SQL_FLOAT | SQL_DOUBLE),
            Self::Bit(_) => type_code == SQL_BIT,
            Self::Text(_) => {
                matches!(
                    type_code,
                    SQL_CHAR
                        | SQL_VARCHAR
                        | SQL_LONGVARCHAR
                        | SQL_WCHAR
                        | SQL_WVARCHAR
                        | SQL_WLONGVARCHAR
                ) || (101..=113).contains(&type_code)
            }
            Self::Timestamp(_) => type_code == SQL_TYPE_TIMESTAMP,
            Self::Date(_) => type_code == SQL_TYPE_DATE,
            Self::Time(_) => type_code == SQL_TYPE_TIME,
            Self::Binary(bytes) => {
                matches!(
                    type_code,
                    SQL_BINARY | SQL_VARBINARY | SQL_LONGVARBINARY | SQL_GUID
                ) && (type_code != SQL_GUID || bytes.len() == 16)
            }
        };

        if matches {
            return Ok(());
        }

        let detail = match self {
            Self::Integer(_) => "an integer is out of range".to_owned(),
            Self::Decimal { scale, .. } => {
                if matches!(type_code, SQL_NUMERIC | SQL_DECIMAL) {
                    format!("decimal scale {scale} does not match decimal_digits")
                } else {
                    "the cell carries a decimal".to_owned()
                }
            }
            _ => format!("the cell carries {}", self.variant_name()),
        };
        Err(ConvertError::protocol(format!(
            "column {:?}: SQL type {type_code} does not accept {detail}",
            column.name()
        )))
    }

    fn variant_name(&self) -> &'static str {
        match self {
            Self::Null => "NULL",
            Self::Integer(_) => "an integer",
            Self::Decimal { .. } => "a decimal",
            Self::Double(_) => "a double",
            Self::Bit(_) => "a bit",
            Self::Text(_) => "text",
            Self::Timestamp(_) => "a timestamp",
            Self::Date(_) => "a date",
            Self::Time(_) => "a time",
            Self::Binary(_) => "binary data",
        }
    }
}

impl SqlValue {
    /// Decode the variant's intrinsic shape. This does not check the column's
    /// SQL type family; that is [`value_from_cell`]'s job.
    pub fn from_value(value: &Value) -> Result<Self, ConvertError> {
        match &value.kind {
            Some(ValueKind::Integer(integer)) => Ok(Self::Integer(*integer)),
            Some(ValueKind::DecimalValue(decimal)) => {
                // ODBC's maximum numeric precision is 38 digits; a scale above
                // it is malformed and would otherwise drive an unbounded text
                // allocation in the renderer.
                if !(0..=38).contains(&decimal.scale) {
                    return Err(ConvertError::protocol(format!(
                        "decimal scale {} is outside 0..=38",
                        decimal.scale
                    )));
                }
                // A non-empty `unscaled_be` is authoritative and widens the
                // value to `i128`; an empty or absent field falls back to the
                // legacy `i64` form.
                let unscaled = if decimal.unscaled_be.is_empty() {
                    i128::from(decimal.unscaled)
                } else {
                    super::decimal::decode_unscaled_be(&decimal.unscaled_be).map_err(|_| {
                        ConvertError::protocol(
                            "a decimal unscaled_be value is outside the i128 range".to_owned(),
                        )
                    })?
                };
                Ok(Self::Decimal {
                    unscaled,
                    scale: decimal.scale,
                })
            }
            Some(ValueKind::DoubleValue(double)) => {
                if !double.is_finite() {
                    return Err(ConvertError::protocol(
                        "a double value is not finite".to_owned(),
                    ));
                }
                Ok(Self::Double(*double))
            }
            Some(ValueKind::Bit(bit)) => Ok(Self::Bit(*bit)),
            Some(ValueKind::Text(text)) => Ok(Self::Text(text.clone())),
            Some(ValueKind::Timestamp(timestamp)) => {
                if !valid_timestamp(timestamp) {
                    return Err(ConvertError::protocol(
                        "a timestamp value has an invalid calendar field".to_owned(),
                    ));
                }
                Ok(Self::Timestamp(*timestamp))
            }
            Some(ValueKind::Date(date)) => {
                if !valid_date(date) {
                    return Err(ConvertError::protocol(
                        "a date value has an invalid calendar field".to_owned(),
                    ));
                }
                Ok(Self::Date(*date))
            }
            Some(ValueKind::Time(time)) => {
                if !valid_time(time) {
                    return Err(ConvertError::protocol(
                        "a time value has an invalid clock field".to_owned(),
                    ));
                }
                Ok(Self::Time(*time))
            }
            Some(ValueKind::Binary(binary)) => Ok(Self::Binary(binary.clone())),
            None => Err(ConvertError::protocol(
                "a non-NULL cell has no value kind".to_owned(),
            )),
        }
    }
}

pub(super) fn integer_in_range(type_code: i16, value: i64) -> bool {
    match type_code {
        SQL_TINYINT => (-128..=255).contains(&value),
        SQL_SMALLINT => i16::try_from(value).is_ok(),
        SQL_INTEGER => i32::try_from(value).is_ok(),
        SQL_BIGINT => true,
        _ => false,
    }
}

pub(super) fn valid_timestamp(timestamp: &TimestampValue) -> bool {
    (1..=9999).contains(&timestamp.year)
        && (1..=12).contains(&timestamp.month)
        && timestamp.day >= 1
        && timestamp.day <= days_in_month(timestamp.year, timestamp.month)
        && timestamp.hour <= 23
        && timestamp.minute <= 59
        && timestamp.second <= 61
        && timestamp.nanosecond <= 999_999_999
}

pub(super) fn valid_date(date: &DateValue) -> bool {
    (1..=9999).contains(&date.year)
        && (1..=12).contains(&date.month)
        && date.day >= 1
        && date.day <= days_in_month(date.year, date.month)
}

pub(super) fn valid_time(time: &TimeValue) -> bool {
    // The Gregorian calendar allows a leap second: seconds 0 through 61.9(n).
    time.hour <= 23 && time.minute <= 59 && time.second <= 61 && time.nanosecond <= 999_999_999
}

fn days_in_month(year: i32, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if is_leap_year(year) => 29,
        2 => 28,
        _ => 0,
    }
}

fn is_leap_year(year: i32) -> bool {
    year % 4 == 0 && (year % 100 != 0 || year % 400 == 0)
}

#[cfg(test)]
mod tests {
    use super::{SqlValue, SqlValueRef, value_from_cell};
    use crate::odbc::convert::alloc_counter::count_allocations;
    use crate::odbc::convert::types::{
        SQL_BINARY, SQL_BIT, SQL_DOUBLE, SQL_INTEGER, SQL_NUMERIC, SQL_TYPE_DATE, SQL_TYPE_TIME,
        SQL_TYPE_TIMESTAMP, SQL_VARCHAR,
    };
    use crate::odbc::domain::{
        Cell, Column, DateValue, DecimalValue, TimeValue, TimestampValue, Value, ValueKind,
    };

    fn column(type_code: i16, decimal_digits: i32) -> Column {
        Column {
            name: "c".to_owned(),
            type_code: i32::from(type_code),
            decimal_digits,
            ..Default::default()
        }
    }

    fn cell(kind: ValueKind) -> Cell {
        Cell {
            null: false,
            value: Some(Value { kind: Some(kind) }),
        }
    }

    fn timestamp(year: i32, month: u32, day: u32, nanosecond: u32) -> TimestampValue {
        TimestampValue {
            year,
            month,
            day,
            hour: 10,
            minute: 30,
            second: 0,
            nanosecond,
        }
    }

    #[test]
    fn decodes_integer_families() {
        let value = value_from_cell(&column(4, 0), &cell(ValueKind::Integer(-7)))
            .map(SqlValueRef::into_owned);
        assert_eq!(value, Ok(SqlValue::Integer(-7)));
        assert!(value_from_cell(&column(-5, 0), &cell(ValueKind::Integer(i64::MIN))).is_ok());
    }

    #[test]
    fn rejects_an_integer_out_of_range_for_its_type() {
        assert!(value_from_cell(&column(4, 0), &cell(ValueKind::Integer(i64::MAX))).is_err());
        assert!(value_from_cell(&column(5, 0), &cell(ValueKind::Integer(40_000))).is_err());
    }

    #[test]
    fn tinyint_cell_accepts_the_reference_range() {
        for integer in [-128_i64, -1, 0, 127, 200, 255] {
            assert_eq!(
                value_from_cell(&column(-6, 0), &cell(ValueKind::Integer(integer)))
                    .map(SqlValueRef::into_owned),
                Ok(SqlValue::Integer(integer)),
                "integer {integer}"
            );
        }
        for integer in [-129_i64, 256] {
            let error = value_from_cell(&column(-6, 0), &cell(ValueKind::Integer(integer)))
                .expect_err("out of range");
            assert_eq!(error.sql_state, "HY000", "integer {integer}");
        }
    }

    #[test]
    fn rejects_an_integer_for_a_non_integer_column() {
        assert!(value_from_cell(&column(12, 0), &cell(ValueKind::Integer(1))).is_err());
    }

    #[test]
    fn decodes_decimal_at_the_column_scale() {
        let value = value_from_cell(
            &column(3, 2),
            &cell(ValueKind::DecimalValue(DecimalValue {
                unscaled: 500_000,
                scale: 2,
                unscaled_be: Vec::new(),
            })),
        )
        .map(SqlValueRef::into_owned);
        assert_eq!(
            value,
            Ok(SqlValue::Decimal {
                unscaled: 500_000,
                scale: 2
            })
        );
    }

    #[test]
    fn decodes_wide_decimals_from_the_legacy_and_big_endian_forms() {
        // An 18-digit value fits the legacy i64 field.
        let legacy = 999_999_999_999_999_999_i64;
        assert_eq!(
            value_from_cell(
                &column(3, 0),
                &cell(ValueKind::DecimalValue(DecimalValue {
                    unscaled: legacy,
                    scale: 0,
                    unscaled_be: Vec::new(),
                })),
            )
            .map(SqlValueRef::into_owned),
            Ok(SqlValue::Decimal {
                unscaled: i128::from(legacy),
                scale: 0,
            })
        );

        // 19- and 38-digit values travel only in `unscaled_be`.
        for unscaled in [
            1_000_000_000_000_000_000_i128,
            super::super::decimal::MAX_NUMERIC_MAGNITUDE,
        ] {
            assert_eq!(
                value_from_cell(
                    &column(3, 0),
                    &cell(ValueKind::DecimalValue(DecimalValue {
                        unscaled: 0,
                        scale: 0,
                        unscaled_be: super::super::decimal::encode_unscaled_be(unscaled),
                    })),
                )
                .map(SqlValueRef::into_owned),
                Ok(SqlValue::Decimal { unscaled, scale: 0 })
            );
        }
    }

    #[test]
    fn a_38_digit_cell_round_trips_from_unscaled_be_to_text_and_numeric() {
        let max = super::super::decimal::MAX_NUMERIC_MAGNITUDE;
        for unscaled in [max, -max] {
            let cell = cell(ValueKind::DecimalValue(DecimalValue {
                unscaled: 0,
                scale: 0,
                unscaled_be: super::super::decimal::encode_unscaled_be(unscaled),
            }));
            let decoded =
                value_from_cell(&column(3, 0), &cell).expect("a 38-digit unscaled_be decodes");
            assert_eq!(decoded, SqlValue::Decimal { unscaled, scale: 0 });

            let text = crate::odbc::convert::text::render_sql_c_char(&decoded).unwrap();
            assert_eq!(
                text.trim_start_matches('-'),
                "99999999999999999999999999999999999999"
            );

            let conversion = crate::odbc::convert::numeric::to_numeric_struct(&decoded).unwrap();
            let crate::odbc::convert::TargetData::Fixed(bytes) = conversion.data else {
                panic!("SQL_C_NUMERIC is a fixed target");
            };
            assert_eq!(bytes.len(), 19);
            assert_eq!(bytes[0], 38);
            assert_eq!(bytes[2], u8::from(unscaled >= 0));
            assert_eq!(bytes[3..].to_vec(), max.to_le_bytes().to_vec());
        }
    }

    #[test]
    fn an_unscaled_be_value_outside_i128_is_a_protocol_error() {
        let error = value_from_cell(
            &column(3, 0),
            &cell(ValueKind::DecimalValue(DecimalValue {
                unscaled: 0,
                scale: 0,
                unscaled_be: vec![0x01; 17],
            })),
        )
        .expect_err("17 significant bytes do not fit i128");
        assert_eq!(error.sql_state, "HY000");
    }

    #[test]
    fn rejects_a_decimal_scale_mismatch_or_negative_scale() {
        assert!(
            value_from_cell(
                &column(3, 2),
                &cell(ValueKind::DecimalValue(DecimalValue {
                    unscaled: 1,
                    scale: 3,
                    unscaled_be: Vec::new(),
                })),
            )
            .is_err()
        );
        assert!(
            value_from_cell(
                &column(2, 0),
                &cell(ValueKind::DecimalValue(DecimalValue {
                    unscaled: 1,
                    scale: -1,
                    unscaled_be: Vec::new(),
                })),
            )
            .is_err()
        );
        assert!(
            value_from_cell(
                &column(8, 0),
                &cell(ValueKind::DecimalValue(DecimalValue {
                    unscaled: 1,
                    scale: 0,
                    unscaled_be: Vec::new(),
                })),
            )
            .is_err()
        );
    }

    #[test]
    fn decodes_double_and_rejects_non_finite() {
        assert_eq!(
            value_from_cell(&column(8, 0), &cell(ValueKind::DoubleValue(4.5)))
                .map(SqlValueRef::into_owned),
            Ok(SqlValue::Double(4.5))
        );
        assert!(
            value_from_cell(&column(8, 0), &cell(ValueKind::DoubleValue(f64::INFINITY))).is_err()
        );
        assert!(value_from_cell(&column(4, 0), &cell(ValueKind::DoubleValue(1.0))).is_err());
    }

    #[test]
    fn decodes_bit_and_text() {
        assert_eq!(
            value_from_cell(&column(-7, 0), &cell(ValueKind::Bit(true)))
                .map(SqlValueRef::into_owned),
            Ok(SqlValue::Bit(true))
        );
        assert_eq!(
            value_from_cell(&column(-9, 0), &cell(ValueKind::Text("Alice".to_owned())))
                .map(SqlValueRef::into_owned),
            Ok(SqlValue::Text("Alice".to_owned()))
        );
        assert!(value_from_cell(&column(4, 0), &cell(ValueKind::Text("1".to_owned()))).is_err());
    }

    #[test]
    fn validates_timestamp_calendar_fields() {
        let ok = timestamp(2024, 2, 29, 999_999_999);
        assert_eq!(
            value_from_cell(&column(93, 0), &cell(ValueKind::Timestamp(ok)))
                .map(SqlValueRef::into_owned),
            Ok(SqlValue::Timestamp(ok))
        );

        for bad in [
            timestamp(2023, 2, 29, 0),
            timestamp(2023, 13, 1, 0),
            timestamp(2023, 4, 31, 0),
            timestamp(0, 1, 1, 0),
            timestamp(2023, 1, 1, 1_000_000_000),
        ] {
            assert!(
                value_from_cell(&column(93, 0), &cell(ValueKind::Timestamp(bad))).is_err(),
                "{bad:?} should be rejected"
            );
        }
    }

    #[test]
    fn validates_date_calendar_fields() {
        let ok = DateValue {
            year: 2024,
            month: 2,
            day: 29,
        };
        assert_eq!(
            value_from_cell(&column(91, 0), &cell(ValueKind::Date(ok)))
                .map(SqlValueRef::into_owned),
            Ok(SqlValue::Date(ok))
        );

        for bad in [
            DateValue {
                year: 2023,
                month: 2,
                day: 29,
            },
            DateValue {
                year: 2023,
                month: 13,
                day: 1,
            },
            DateValue {
                year: 2023,
                month: 4,
                day: 31,
            },
            DateValue {
                year: 0,
                month: 1,
                day: 1,
            },
            DateValue {
                year: 2023,
                month: 1,
                day: 0,
            },
        ] {
            assert!(
                value_from_cell(&column(91, 0), &cell(ValueKind::Date(bad))).is_err(),
                "{bad:?} should be rejected"
            );
        }
    }

    #[test]
    fn validates_time_clock_fields() {
        let ok = TimeValue {
            hour: 23,
            minute: 59,
            second: 59,
            nanosecond: 999_999_999,
        };
        assert_eq!(
            value_from_cell(&column(92, 7), &cell(ValueKind::Time(ok)))
                .map(SqlValueRef::into_owned),
            Ok(SqlValue::Time(ok))
        );

        for bad in [
            TimeValue {
                hour: 24,
                minute: 0,
                second: 0,
                nanosecond: 0,
            },
            TimeValue {
                hour: 0,
                minute: 60,
                second: 0,
                nanosecond: 0,
            },
            TimeValue {
                hour: 0,
                minute: 0,
                second: 62,
                nanosecond: 0,
            },
            TimeValue {
                hour: 0,
                minute: 0,
                second: 0,
                nanosecond: 1_000_000_000,
            },
        ] {
            assert!(
                value_from_cell(&column(92, 7), &cell(ValueKind::Time(bad))).is_err(),
                "{bad:?} should be rejected"
            );
        }
    }

    #[test]
    fn date_and_time_belong_to_their_own_family() {
        let date = DateValue {
            year: 2023,
            month: 1,
            day: 15,
        };
        let time = TimeValue {
            hour: 10,
            minute: 30,
            second: 0,
            nanosecond: 0,
        };
        assert!(
            value_from_cell(&column(93, 0), &cell(ValueKind::Date(date))).is_err(),
            "a date is not a timestamp"
        );
        assert!(
            value_from_cell(&column(92, 0), &cell(ValueKind::Date(date))).is_err(),
            "a date is not a time"
        );
        assert!(
            value_from_cell(&column(91, 0), &cell(ValueKind::Time(time))).is_err(),
            "a time is not a date"
        );
        assert!(
            value_from_cell(&column(93, 0), &cell(ValueKind::Time(time))).is_err(),
            "a time is not a timestamp"
        );
        assert!(
            value_from_cell(
                &column(91, 0),
                &cell(ValueKind::Timestamp(timestamp(2023, 1, 15, 0)))
            )
            .is_err(),
            "a timestamp is not a date"
        );
    }

    #[test]
    fn decodes_binary_for_the_binary_family() {
        assert_eq!(
            value_from_cell(&column(-3, 0), &cell(ValueKind::Binary(vec![1, 2])))
                .map(SqlValueRef::into_owned),
            Ok(SqlValue::Binary(vec![1, 2]))
        );
        assert!(value_from_cell(&column(12, 0), &cell(ValueKind::Binary(vec![1]))).is_err());
    }

    #[test]
    fn decodes_a_guid_cell_only_at_sixteen_bytes() {
        let bytes = vec![
            0x6f, 0x96, 0x19, 0xff, 0x8b, 0x86, 0xd0, 0x11, 0xb4, 0x2d, 0, 0xc0, 0x4f, 0xc9, 0x64,
            0xff,
        ];
        assert_eq!(
            value_from_cell(&column(-11, 0), &cell(ValueKind::Binary(bytes.clone())))
                .map(SqlValueRef::into_owned),
            Ok(SqlValue::Binary(bytes))
        );
        assert!(
            value_from_cell(&column(-11, 0), &cell(ValueKind::Binary(vec![1]))).is_err(),
            "a GUID cell must be 16 bytes"
        );
    }

    #[test]
    fn rejects_null_with_a_value_and_a_missing_value() {
        let null_with_value = Cell {
            null: true,
            value: Some(Value {
                kind: Some(ValueKind::Integer(1)),
            }),
        };
        assert!(value_from_cell(&column(4, 0), &null_with_value).is_err());

        let missing = Cell {
            null: false,
            value: None,
        };
        assert!(value_from_cell(&column(4, 0), &missing).is_err());

        let null = Cell {
            null: true,
            value: None,
        };
        assert_eq!(
            value_from_cell(&column(4, 0), &null).map(SqlValueRef::into_owned),
            Ok(SqlValue::Null)
        );
    }

    #[test]
    fn conversion_diagnostics_do_not_echo_the_wire_integer() {
        const SENTINEL: i64 = 9_007_199_254_740_993;
        for type_code in [SQL_INTEGER, SQL_VARCHAR] {
            let error = value_from_cell(&column(type_code, 0), &cell(ValueKind::Integer(SENTINEL)))
                .expect_err("wire integer rejected");
            assert_eq!(error.sql_state, "HY000", "type {type_code}");
            assert!(
                !error.message.contains("9007199254740993"),
                "type {type_code}: {}",
                error.message
            );
        }
    }

    #[test]
    fn decoding_text_and_binary_cells_allocates_nothing() {
        let text_column = column(SQL_VARCHAR, 0);
        let text_cell = cell(ValueKind::Text("Alice".to_owned()));
        let (_value, allocations) =
            count_allocations(|| value_from_cell(&text_column, &text_cell).unwrap());
        assert_eq!(allocations, 0, "text cell decode must borrow the text");

        let binary_column = column(SQL_BINARY, 0);
        let binary_cell = cell(ValueKind::Binary(vec![0, 1, 0xff]));
        let (_value, allocations) =
            count_allocations(|| value_from_cell(&binary_column, &binary_cell).unwrap());
        assert_eq!(allocations, 0, "binary cell decode must borrow the bytes");
    }

    #[test]
    fn decoding_scalar_cells_allocates_nothing() {
        let cases = [
            (SQL_INTEGER, 0, ValueKind::Integer(7)),
            (SQL_DOUBLE, 0, ValueKind::DoubleValue(4.5)),
            (
                SQL_NUMERIC,
                2,
                ValueKind::DecimalValue(DecimalValue {
                    unscaled: 500_000,
                    scale: 2,
                    unscaled_be: Vec::new(),
                }),
            ),
            (SQL_BIT, 0, ValueKind::Bit(true)),
            (
                SQL_TYPE_TIMESTAMP,
                0,
                ValueKind::Timestamp(timestamp(2024, 2, 29, 123_456_789)),
            ),
            (
                SQL_TYPE_DATE,
                0,
                ValueKind::Date(DateValue {
                    year: 2024,
                    month: 2,
                    day: 29,
                }),
            ),
            (
                SQL_TYPE_TIME,
                0,
                ValueKind::Time(TimeValue {
                    hour: 10,
                    minute: 30,
                    second: 0,
                    nanosecond: 0,
                }),
            ),
        ];
        for (type_code, decimal_digits, kind) in cases {
            let column = column(type_code, decimal_digits);
            let cell = cell(kind);
            let (_value, allocations) =
                count_allocations(|| value_from_cell(&column, &cell).unwrap());
            assert_eq!(allocations, 0, "SQL type {type_code} decode allocated");
        }
    }
}
