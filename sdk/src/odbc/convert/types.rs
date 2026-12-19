//! ODBC SQL and C data-type identifiers and fixed-target sizes.
//!
//! Values are verified against the Windows SDK headers (`um/sql.h`,
//! `um/sqlext.h`, and `um/sqlucode.h`). This module is the single source of the
//! identifiers; `crate::odbc` re-exports the ones its entrypoints use.

use crate::odbc::SQLSMALLINT;

pub const SQL_CHAR: SQLSMALLINT = 1;
pub const SQL_NUMERIC: SQLSMALLINT = 2;
pub const SQL_DECIMAL: SQLSMALLINT = 3;
pub const SQL_INTEGER: SQLSMALLINT = 4;
pub const SQL_SMALLINT: SQLSMALLINT = 5;
pub const SQL_FLOAT: SQLSMALLINT = 6;
pub const SQL_REAL: SQLSMALLINT = 7;
pub const SQL_DOUBLE: SQLSMALLINT = 8;
pub const SQL_VARCHAR: SQLSMALLINT = 12;
/// The datetime concise type family (`SQL_DESC_TYPE` for date/time/timestamp).
pub const SQL_DATETIME: SQLSMALLINT = 9;
/// The `SQL_DATETIME_SUB` subcodes.
pub const SQL_CODE_DATE: SQLSMALLINT = 1;
pub const SQL_CODE_TIME: SQLSMALLINT = 2;
pub const SQL_CODE_TIMESTAMP: SQLSMALLINT = 3;
pub const SQL_TYPE_DATE: SQLSMALLINT = 91;
pub const SQL_TYPE_TIME: SQLSMALLINT = 92;
pub const SQL_TYPE_TIMESTAMP: SQLSMALLINT = 93;
pub const SQL_LONGVARCHAR: SQLSMALLINT = -1;
pub const SQL_BINARY: SQLSMALLINT = -2;
pub const SQL_VARBINARY: SQLSMALLINT = -3;
pub const SQL_LONGVARBINARY: SQLSMALLINT = -4;
pub const SQL_BIGINT: SQLSMALLINT = -5;
pub const SQL_TINYINT: SQLSMALLINT = -6;
pub const SQL_BIT: SQLSMALLINT = -7;
pub const SQL_WCHAR: SQLSMALLINT = -8;
pub const SQL_WVARCHAR: SQLSMALLINT = -9;
pub const SQL_WLONGVARCHAR: SQLSMALLINT = -10;
pub const SQL_GUID: SQLSMALLINT = -11;
/// ODBC 2.x datetime identifiers; the 3.x forms are the `SQL_TYPE_*` values.
pub const SQL_DATE: SQLSMALLINT = 9;
pub const SQL_TIME: SQLSMALLINT = 10;
pub const SQL_TIMESTAMP: SQLSMALLINT = 11;
/// ODBC 3 interval SQL type identifiers.
pub const SQL_INTERVAL_YEAR: SQLSMALLINT = 101;
pub const SQL_INTERVAL_MONTH: SQLSMALLINT = 102;
pub const SQL_INTERVAL_DAY: SQLSMALLINT = 103;
pub const SQL_INTERVAL_HOUR: SQLSMALLINT = 104;
pub const SQL_INTERVAL_MINUTE: SQLSMALLINT = 105;
pub const SQL_INTERVAL_SECOND: SQLSMALLINT = 106;
pub const SQL_INTERVAL_YEAR_TO_MONTH: SQLSMALLINT = 107;
pub const SQL_INTERVAL_DAY_TO_HOUR: SQLSMALLINT = 108;
pub const SQL_INTERVAL_DAY_TO_MINUTE: SQLSMALLINT = 109;
pub const SQL_INTERVAL_DAY_TO_SECOND: SQLSMALLINT = 110;
pub const SQL_INTERVAL_HOUR_TO_MINUTE: SQLSMALLINT = 111;
pub const SQL_INTERVAL_HOUR_TO_SECOND: SQLSMALLINT = 112;
pub const SQL_INTERVAL_MINUTE_TO_SECOND: SQLSMALLINT = 113;

pub const SQL_C_CHAR: SQLSMALLINT = 1;
pub const SQL_C_WCHAR: SQLSMALLINT = -8;
pub const SQL_C_BIT: SQLSMALLINT = -7;
pub const SQL_C_STINYINT: SQLSMALLINT = -26;
pub const SQL_C_UTINYINT: SQLSMALLINT = -28;
pub const SQL_C_SSHORT: SQLSMALLINT = -15;
pub const SQL_C_USHORT: SQLSMALLINT = -17;
pub const SQL_C_SLONG: SQLSMALLINT = -16;
pub const SQL_C_ULONG: SQLSMALLINT = -18;
pub const SQL_C_SBIGINT: SQLSMALLINT = -25;
pub const SQL_C_UBIGINT: SQLSMALLINT = -27;
pub const SQL_C_FLOAT: SQLSMALLINT = 7;
pub const SQL_C_DOUBLE: SQLSMALLINT = 8;
pub const SQL_C_TYPE_DATE: SQLSMALLINT = 91;
pub const SQL_C_TYPE_TIME: SQLSMALLINT = 92;
pub const SQL_C_TYPE_TIMESTAMP: SQLSMALLINT = 93;
/// ODBC 2.x C date/time/timestamp identifiers. The values equal the 2.x concise
/// SQL types (`SQL_DATE`/`SQL_TIME`/`SQL_TIMESTAMP`); the driver interprets a
/// value by argument position.
pub const SQL_C_DATE: SQLSMALLINT = 9;
pub const SQL_C_TIME: SQLSMALLINT = 10;
pub const SQL_C_TIMESTAMP: SQLSMALLINT = 11;
/// ODBC 2.x numeric C identifiers. The values equal the 2.x concise SQL types
/// (`SQL_INTEGER`/`SQL_SMALLINT`/`SQL_TINYINT`); the driver interprets a value
/// by argument position. They name the same data types as `SQL_C_SLONG`,
/// `SQL_C_SSHORT`, and `SQL_C_STINYINT`.
pub const SQL_C_LONG: SQLSMALLINT = 4;
pub const SQL_C_SHORT: SQLSMALLINT = 5;
pub const SQL_C_TINYINT: SQLSMALLINT = -6;

/// The remaining ODBC 3.x C target identifiers. `SQL_C_DEFAULT` asks the
/// driver to choose the default C type from the column's SQL type.
pub const SQL_C_NUMERIC: SQLSMALLINT = 2;
pub const SQL_C_DEFAULT: SQLSMALLINT = 99;
/// Pseudo C target types that select the concise type recorded in the ARD or
/// APD. They are not C data types, so they stay outside [`is_known_c_type`]
/// and are resolved by `SQLGetData`/`SQLBindParameter` before the gate.
pub const SQL_ARD_TYPE: SQLSMALLINT = -99;
pub const SQL_APD_TYPE: SQLSMALLINT = -100;
pub const SQL_C_BINARY: SQLSMALLINT = -2;
pub const SQL_C_GUID: SQLSMALLINT = -11;
pub const SQL_C_INTERVAL_YEAR: SQLSMALLINT = 101;
pub const SQL_C_INTERVAL_MONTH: SQLSMALLINT = 102;
pub const SQL_C_INTERVAL_DAY: SQLSMALLINT = 103;
pub const SQL_C_INTERVAL_HOUR: SQLSMALLINT = 104;
pub const SQL_C_INTERVAL_MINUTE: SQLSMALLINT = 105;
pub const SQL_C_INTERVAL_SECOND: SQLSMALLINT = 106;
pub const SQL_C_INTERVAL_YEAR_TO_MONTH: SQLSMALLINT = 107;
pub const SQL_C_INTERVAL_DAY_TO_HOUR: SQLSMALLINT = 108;
pub const SQL_C_INTERVAL_DAY_TO_MINUTE: SQLSMALLINT = 109;
pub const SQL_C_INTERVAL_DAY_TO_SECOND: SQLSMALLINT = 110;
pub const SQL_C_INTERVAL_HOUR_TO_MINUTE: SQLSMALLINT = 111;
pub const SQL_C_INTERVAL_HOUR_TO_SECOND: SQLSMALLINT = 112;
pub const SQL_C_INTERVAL_MINUTE_TO_SECOND: SQLSMALLINT = 113;

/// A known ODBC C target identifier. An identifier outside this enum is
/// `HY003` (invalid application buffer type).
#[repr(i16)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CType {
    Char = SQL_C_CHAR,
    Wchar = SQL_C_WCHAR,
    Bit = SQL_C_BIT,
    Stinyint = SQL_C_STINYINT,
    Utinyint = SQL_C_UTINYINT,
    Sshort = SQL_C_SSHORT,
    Ushort = SQL_C_USHORT,
    Slong = SQL_C_SLONG,
    Ulong = SQL_C_ULONG,
    Sbigint = SQL_C_SBIGINT,
    Ubigint = SQL_C_UBIGINT,
    Float = SQL_C_FLOAT,
    Double = SQL_C_DOUBLE,
    TypeDate = SQL_C_TYPE_DATE,
    TypeTime = SQL_C_TYPE_TIME,
    TypeTimestamp = SQL_C_TYPE_TIMESTAMP,
    Date = SQL_C_DATE,
    Time = SQL_C_TIME,
    Timestamp = SQL_C_TIMESTAMP,
    Long = SQL_C_LONG,
    Short = SQL_C_SHORT,
    Tinyint = SQL_C_TINYINT,
    Numeric = SQL_C_NUMERIC,
    Default = SQL_C_DEFAULT,
    Binary = SQL_C_BINARY,
    Guid = SQL_C_GUID,
    IntervalYear = SQL_C_INTERVAL_YEAR,
    IntervalMonth = SQL_C_INTERVAL_MONTH,
    IntervalDay = SQL_C_INTERVAL_DAY,
    IntervalHour = SQL_C_INTERVAL_HOUR,
    IntervalMinute = SQL_C_INTERVAL_MINUTE,
    IntervalSecond = SQL_C_INTERVAL_SECOND,
    IntervalYearToMonth = SQL_C_INTERVAL_YEAR_TO_MONTH,
    IntervalDayToHour = SQL_C_INTERVAL_DAY_TO_HOUR,
    IntervalDayToMinute = SQL_C_INTERVAL_DAY_TO_MINUTE,
    IntervalDayToSecond = SQL_C_INTERVAL_DAY_TO_SECOND,
    IntervalHourToMinute = SQL_C_INTERVAL_HOUR_TO_MINUTE,
    IntervalHourToSecond = SQL_C_INTERVAL_HOUR_TO_SECOND,
    IntervalMinuteToSecond = SQL_C_INTERVAL_MINUTE_TO_SECOND,
}

impl TryFrom<i16> for CType {
    type Error = ();

    fn try_from(value: i16) -> Result<Self, Self::Error> {
        Ok(match value {
            SQL_C_CHAR => Self::Char,
            SQL_C_WCHAR => Self::Wchar,
            SQL_C_BIT => Self::Bit,
            SQL_C_STINYINT => Self::Stinyint,
            SQL_C_UTINYINT => Self::Utinyint,
            SQL_C_SSHORT => Self::Sshort,
            SQL_C_USHORT => Self::Ushort,
            SQL_C_SLONG => Self::Slong,
            SQL_C_ULONG => Self::Ulong,
            SQL_C_SBIGINT => Self::Sbigint,
            SQL_C_UBIGINT => Self::Ubigint,
            SQL_C_FLOAT => Self::Float,
            SQL_C_DOUBLE => Self::Double,
            SQL_C_TYPE_DATE => Self::TypeDate,
            SQL_C_TYPE_TIME => Self::TypeTime,
            SQL_C_TYPE_TIMESTAMP => Self::TypeTimestamp,
            SQL_C_DATE => Self::Date,
            SQL_C_TIME => Self::Time,
            SQL_C_TIMESTAMP => Self::Timestamp,
            SQL_C_LONG => Self::Long,
            SQL_C_SHORT => Self::Short,
            SQL_C_TINYINT => Self::Tinyint,
            SQL_C_NUMERIC => Self::Numeric,
            SQL_C_DEFAULT => Self::Default,
            SQL_C_BINARY => Self::Binary,
            SQL_C_GUID => Self::Guid,
            SQL_C_INTERVAL_YEAR => Self::IntervalYear,
            SQL_C_INTERVAL_MONTH => Self::IntervalMonth,
            SQL_C_INTERVAL_DAY => Self::IntervalDay,
            SQL_C_INTERVAL_HOUR => Self::IntervalHour,
            SQL_C_INTERVAL_MINUTE => Self::IntervalMinute,
            SQL_C_INTERVAL_SECOND => Self::IntervalSecond,
            SQL_C_INTERVAL_YEAR_TO_MONTH => Self::IntervalYearToMonth,
            SQL_C_INTERVAL_DAY_TO_HOUR => Self::IntervalDayToHour,
            SQL_C_INTERVAL_DAY_TO_MINUTE => Self::IntervalDayToMinute,
            SQL_C_INTERVAL_DAY_TO_SECOND => Self::IntervalDayToSecond,
            SQL_C_INTERVAL_HOUR_TO_MINUTE => Self::IntervalHourToMinute,
            SQL_C_INTERVAL_HOUR_TO_SECOND => Self::IntervalHourToSecond,
            SQL_C_INTERVAL_MINUTE_TO_SECOND => Self::IntervalMinuteToSecond,
            _ => return Err(()),
        })
    }
}

impl CType {
    /// The byte size of a fixed-size C target type, or `None` for character,
    /// binary, and other variable-length targets.
    pub fn size(self) -> Option<usize> {
        match self {
            Self::Bit | Self::Stinyint | Self::Utinyint | Self::Tinyint => Some(1),
            Self::Sshort | Self::Ushort | Self::Short => Some(2),
            Self::Slong | Self::Ulong | Self::Float | Self::Long => Some(4),
            Self::Sbigint | Self::Ubigint | Self::Double => Some(8),
            Self::TypeDate | Self::TypeTime | Self::Date | Self::Time => Some(6),
            Self::TypeTimestamp | Self::Timestamp | Self::Guid => Some(16),
            Self::Numeric => Some(19),
            Self::IntervalYear
            | Self::IntervalMonth
            | Self::IntervalDay
            | Self::IntervalHour
            | Self::IntervalMinute
            | Self::IntervalSecond
            | Self::IntervalYearToMonth
            | Self::IntervalDayToHour
            | Self::IntervalDayToMinute
            | Self::IntervalDayToSecond
            | Self::IntervalHourToMinute
            | Self::IntervalHourToSecond
            | Self::IntervalMinuteToSecond => Some(28),
            Self::Char | Self::Wchar | Self::Default | Self::Binary => None,
        }
    }

    /// Whether this is a character C target, whose `BufferLength` is in bytes.
    pub fn is_character(self) -> bool {
        match self {
            Self::Char | Self::Wchar => true,
            Self::Bit
            | Self::Stinyint
            | Self::Utinyint
            | Self::Sshort
            | Self::Ushort
            | Self::Slong
            | Self::Ulong
            | Self::Sbigint
            | Self::Ubigint
            | Self::Float
            | Self::Double
            | Self::TypeDate
            | Self::TypeTime
            | Self::TypeTimestamp
            | Self::Date
            | Self::Time
            | Self::Timestamp
            | Self::Long
            | Self::Short
            | Self::Tinyint
            | Self::Numeric
            | Self::Default
            | Self::Binary
            | Self::Guid
            | Self::IntervalYear
            | Self::IntervalMonth
            | Self::IntervalDay
            | Self::IntervalHour
            | Self::IntervalMinute
            | Self::IntervalSecond
            | Self::IntervalYearToMonth
            | Self::IntervalDayToHour
            | Self::IntervalDayToMinute
            | Self::IntervalDayToSecond
            | Self::IntervalHourToMinute
            | Self::IntervalHourToSecond
            | Self::IntervalMinuteToSecond => false,
        }
    }

    /// Normalize the ODBC 2.x C identifiers that name an ODBC 3.x C layout: the
    /// datetime family (`SQL_C_DATE`/`SQL_C_TIME`/`SQL_C_TIMESTAMP`) and the
    /// signed integer family (`SQL_C_LONG`/`SQL_C_SHORT`/`SQL_C_TINYINT`).
    /// Every other identifier is returned unchanged.
    pub fn normalized(self) -> Self {
        match self {
            Self::Date => Self::TypeDate,
            Self::Time => Self::TypeTime,
            Self::Timestamp => Self::TypeTimestamp,
            Self::Long => Self::Slong,
            Self::Short => Self::Sshort,
            Self::Tinyint => Self::Stinyint,
            Self::Char
            | Self::Wchar
            | Self::Bit
            | Self::Stinyint
            | Self::Utinyint
            | Self::Sshort
            | Self::Ushort
            | Self::Slong
            | Self::Ulong
            | Self::Sbigint
            | Self::Ubigint
            | Self::Float
            | Self::Double
            | Self::TypeDate
            | Self::TypeTime
            | Self::TypeTimestamp
            | Self::Numeric
            | Self::Default
            | Self::Binary
            | Self::Guid
            | Self::IntervalYear
            | Self::IntervalMonth
            | Self::IntervalDay
            | Self::IntervalHour
            | Self::IntervalMinute
            | Self::IntervalSecond
            | Self::IntervalYearToMonth
            | Self::IntervalDayToHour
            | Self::IntervalDayToMinute
            | Self::IntervalDayToSecond
            | Self::IntervalHourToMinute
            | Self::IntervalHourToSecond
            | Self::IntervalMinuteToSecond => self,
        }
    }
}

/// A known ODBC SQL type identifier, implemented or deferred. An identifier
/// outside this enum is `HY004` (invalid SQL data type) at `SQLBindParameter`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SqlType {
    Char,
    Numeric,
    Decimal,
    Integer,
    Smallint,
    Float,
    Real,
    Double,
    Date,
    Time,
    Timestamp,
    Varchar,
    TypeDate,
    TypeTime,
    TypeTimestamp,
    Longvarchar,
    Binary,
    Varbinary,
    Longvarbinary,
    Bigint,
    Tinyint,
    Bit,
    Wchar,
    Wvarchar,
    Wlongvarchar,
    Guid,
    IntervalYear,
    IntervalMonth,
    IntervalDay,
    IntervalHour,
    IntervalMinute,
    IntervalSecond,
    IntervalYearToMonth,
    IntervalDayToHour,
    IntervalDayToMinute,
    IntervalDayToSecond,
    IntervalHourToMinute,
    IntervalHourToSecond,
    IntervalMinuteToSecond,
}

impl TryFrom<i16> for SqlType {
    type Error = ();

    fn try_from(value: i16) -> Result<Self, Self::Error> {
        Ok(match value {
            SQL_CHAR => Self::Char,
            SQL_NUMERIC => Self::Numeric,
            SQL_DECIMAL => Self::Decimal,
            SQL_INTEGER => Self::Integer,
            SQL_SMALLINT => Self::Smallint,
            SQL_FLOAT => Self::Float,
            SQL_REAL => Self::Real,
            SQL_DOUBLE => Self::Double,
            SQL_DATE => Self::Date,
            SQL_TIME => Self::Time,
            SQL_TIMESTAMP => Self::Timestamp,
            SQL_VARCHAR => Self::Varchar,
            SQL_TYPE_DATE => Self::TypeDate,
            SQL_TYPE_TIME => Self::TypeTime,
            SQL_TYPE_TIMESTAMP => Self::TypeTimestamp,
            SQL_LONGVARCHAR => Self::Longvarchar,
            SQL_BINARY => Self::Binary,
            SQL_VARBINARY => Self::Varbinary,
            SQL_LONGVARBINARY => Self::Longvarbinary,
            SQL_BIGINT => Self::Bigint,
            SQL_TINYINT => Self::Tinyint,
            SQL_BIT => Self::Bit,
            SQL_WCHAR => Self::Wchar,
            SQL_WVARCHAR => Self::Wvarchar,
            SQL_WLONGVARCHAR => Self::Wlongvarchar,
            SQL_GUID => Self::Guid,
            SQL_INTERVAL_YEAR => Self::IntervalYear,
            SQL_INTERVAL_MONTH => Self::IntervalMonth,
            SQL_INTERVAL_DAY => Self::IntervalDay,
            SQL_INTERVAL_HOUR => Self::IntervalHour,
            SQL_INTERVAL_MINUTE => Self::IntervalMinute,
            SQL_INTERVAL_SECOND => Self::IntervalSecond,
            SQL_INTERVAL_YEAR_TO_MONTH => Self::IntervalYearToMonth,
            SQL_INTERVAL_DAY_TO_HOUR => Self::IntervalDayToHour,
            SQL_INTERVAL_DAY_TO_MINUTE => Self::IntervalDayToMinute,
            SQL_INTERVAL_DAY_TO_SECOND => Self::IntervalDayToSecond,
            SQL_INTERVAL_HOUR_TO_MINUTE => Self::IntervalHourToMinute,
            SQL_INTERVAL_HOUR_TO_SECOND => Self::IntervalHourToSecond,
            SQL_INTERVAL_MINUTE_TO_SECOND => Self::IntervalMinuteToSecond,
            _ => return Err(()),
        })
    }
}

impl SqlType {
    /// The appendix's default C type for this concise SQL type.
    pub fn default_c_type(self) -> CType {
        match self {
            Self::Char | Self::Varchar | Self::Longvarchar | Self::Numeric | Self::Decimal => {
                CType::Char
            }
            Self::Wchar | Self::Wvarchar | Self::Wlongvarchar => CType::Wchar,
            Self::Integer => CType::Slong,
            Self::Smallint => CType::Sshort,
            Self::Tinyint => CType::Stinyint,
            Self::Bigint => CType::Sbigint,
            Self::Real => CType::Float,
            Self::Float | Self::Double => CType::Double,
            Self::Bit => CType::Bit,
            Self::Binary | Self::Varbinary | Self::Longvarbinary => CType::Binary,
            Self::TypeDate | Self::Date => CType::TypeDate,
            Self::TypeTime | Self::Time => CType::TypeTime,
            Self::TypeTimestamp | Self::Timestamp => CType::TypeTimestamp,
            Self::Guid => CType::Guid,
            Self::IntervalYear => CType::IntervalYear,
            Self::IntervalMonth => CType::IntervalMonth,
            Self::IntervalDay => CType::IntervalDay,
            Self::IntervalHour => CType::IntervalHour,
            Self::IntervalMinute => CType::IntervalMinute,
            Self::IntervalSecond => CType::IntervalSecond,
            Self::IntervalYearToMonth => CType::IntervalYearToMonth,
            Self::IntervalDayToHour => CType::IntervalDayToHour,
            Self::IntervalDayToMinute => CType::IntervalDayToMinute,
            Self::IntervalDayToSecond => CType::IntervalDayToSecond,
            Self::IntervalHourToMinute => CType::IntervalHourToMinute,
            Self::IntervalHourToSecond => CType::IntervalHourToSecond,
            Self::IntervalMinuteToSecond => CType::IntervalMinuteToSecond,
        }
    }
}

/// Whether `sql_type` is a valid ODBC SQL type identifier this driver
/// recognizes, implemented or deferred. An identifier outside this set is
/// `HY004` (invalid SQL data type) at `SQLBindParameter`.
pub fn is_known_sql_type(sql_type: SQLSMALLINT) -> bool {
    SqlType::try_from(sql_type).is_ok()
}

/// The byte size a descriptor's octet-length consistency check uses for a
/// fixed-size C type.
///
/// `SQL_C_NUMERIC`, `SQL_C_GUID`, and the interval C types are fixed-size
/// conversion targets but are outside the reference's fixed-size list for the
/// descriptor check, so a descriptor record accepts any non-negative length for
/// them (`docs/test-specs/phase-5/sql-set-desc-field.md`).
pub fn descriptor_c_type_size(c_type: SQLSMALLINT) -> Option<usize> {
    match CType::try_from(c_type).ok()? {
        CType::Numeric
        | CType::Guid
        | CType::IntervalYear
        | CType::IntervalMonth
        | CType::IntervalDay
        | CType::IntervalHour
        | CType::IntervalMinute
        | CType::IntervalSecond
        | CType::IntervalYearToMonth
        | CType::IntervalDayToHour
        | CType::IntervalDayToMinute
        | CType::IntervalDayToSecond
        | CType::IntervalHourToMinute
        | CType::IntervalHourToSecond
        | CType::IntervalMinuteToSecond => None,
        other => other.size(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn odbc3_interval_c_types_use_the_concise_interval_codes() {
        assert_eq!(SQL_C_INTERVAL_YEAR, 101);
        assert_eq!(SQL_C_INTERVAL_MONTH, 102);
        assert_eq!(SQL_C_INTERVAL_DAY, 103);
        assert_eq!(SQL_C_INTERVAL_HOUR, 104);
        assert_eq!(SQL_C_INTERVAL_MINUTE, 105);
        assert_eq!(SQL_C_INTERVAL_SECOND, 106);
        assert_eq!(SQL_C_INTERVAL_YEAR_TO_MONTH, 107);
        assert_eq!(SQL_C_INTERVAL_DAY_TO_HOUR, 108);
        assert_eq!(SQL_C_INTERVAL_DAY_TO_MINUTE, 109);
        assert_eq!(SQL_C_INTERVAL_DAY_TO_SECOND, 110);
        assert_eq!(SQL_C_INTERVAL_HOUR_TO_MINUTE, 111);
        assert_eq!(SQL_C_INTERVAL_HOUR_TO_SECOND, 112);
        assert_eq!(SQL_C_INTERVAL_MINUTE_TO_SECOND, 113);

        for c_type in [
            SQL_C_INTERVAL_YEAR,
            SQL_C_INTERVAL_MONTH,
            SQL_C_INTERVAL_DAY,
            SQL_C_INTERVAL_HOUR,
            SQL_C_INTERVAL_MINUTE,
            SQL_C_INTERVAL_SECOND,
            SQL_C_INTERVAL_YEAR_TO_MONTH,
            SQL_C_INTERVAL_DAY_TO_HOUR,
            SQL_C_INTERVAL_DAY_TO_MINUTE,
            SQL_C_INTERVAL_DAY_TO_SECOND,
            SQL_C_INTERVAL_HOUR_TO_MINUTE,
            SQL_C_INTERVAL_HOUR_TO_SECOND,
            SQL_C_INTERVAL_MINUTE_TO_SECOND,
        ] {
            assert!(CType::try_from(c_type).is_ok());
            assert_eq!(CType::try_from(c_type).unwrap().size(), Some(28));
        }

        // The ODBC 2.x interval block is not an ODBC 3.x C target.
        assert!(CType::try_from(-80).is_err());
    }

    #[test]
    fn new_fixed_targets_have_their_odbc_sizes() {
        assert_eq!(CType::try_from(SQL_C_NUMERIC).unwrap().size(), Some(19));
        assert_eq!(CType::try_from(SQL_C_GUID).unwrap().size(), Some(16));
        assert_eq!(CType::try_from(SQL_C_DEFAULT).unwrap().size(), None);
        assert_eq!(CType::try_from(SQL_C_BINARY).unwrap().size(), None);
    }

    #[test]
    fn odbc2_temporal_c_types_are_known_fixed_targets() {
        assert_eq!((SQL_C_DATE, SQL_C_TIME, SQL_C_TIMESTAMP), (9, 10, 11));
        for c_type in [SQL_C_DATE, SQL_C_TIME, SQL_C_TIMESTAMP] {
            assert!(CType::try_from(c_type).is_ok());
        }
        assert_eq!(CType::try_from(SQL_C_DATE).unwrap().size(), Some(6));
        assert_eq!(CType::try_from(SQL_C_TIME).unwrap().size(), Some(6));
        assert_eq!(CType::try_from(SQL_C_TIMESTAMP).unwrap().size(), Some(16));
        assert_eq!(descriptor_c_type_size(SQL_C_DATE), Some(6));
        assert_eq!(descriptor_c_type_size(SQL_C_TIMESTAMP), Some(16));
    }

    #[test]
    fn the_descriptor_check_excludes_the_new_fixed_targets() {
        assert_eq!(descriptor_c_type_size(SQL_C_SLONG), Some(4));
        assert_eq!(descriptor_c_type_size(SQL_C_TYPE_TIMESTAMP), Some(16));
        assert_eq!(descriptor_c_type_size(SQL_C_NUMERIC), None);
        assert_eq!(descriptor_c_type_size(SQL_C_GUID), None);
        assert_eq!(descriptor_c_type_size(SQL_C_INTERVAL_YEAR), None);
    }

    #[test]
    fn odbc2_numeric_c_types_are_known_output_and_parameter_types() {
        assert_eq!((SQL_C_LONG, SQL_C_SHORT, SQL_C_TINYINT), (4, 5, -6));
        for (c_type, normalized, size) in [
            (SQL_C_LONG, SQL_C_SLONG, 4),
            (SQL_C_SHORT, SQL_C_SSHORT, 2),
            (SQL_C_TINYINT, SQL_C_STINYINT, 1),
        ] {
            let parsed = CType::try_from(c_type).expect("known C type");
            assert!(CType::try_from(c_type).is_ok(), "C type {c_type}");
            assert_eq!(
                parsed.normalized(),
                CType::try_from(normalized).unwrap(),
                "C type {c_type}"
            );
            assert_eq!(parsed.size(), Some(size));
            assert_eq!(descriptor_c_type_size(c_type), Some(size));
        }

        // The 3.x signed names are unchanged by normalization.
        for c_type in [SQL_C_SLONG, SQL_C_SSHORT, SQL_C_STINYINT] {
            assert_eq!(CType::try_from(c_type).unwrap().normalized() as i16, c_type);
        }

        // The parameter set includes the 3.x signed names and rejects 3 and 6,
        // which are outside both sets.
        assert!(CType::try_from(SQL_C_SLONG).is_ok());
        for unknown in [3, 6] {
            assert!(CType::try_from(unknown).is_err(), "C type {unknown}");
        }
    }
}
