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

/// Targets recognized but not implemented in this slice. `SQL_C_DEFAULT` asks
/// the driver to choose a default C type; the others have no conversion yet.
pub const SQL_C_NUMERIC: SQLSMALLINT = 2;
pub const SQL_C_DEFAULT: SQLSMALLINT = 99;
pub const SQL_C_BINARY: SQLSMALLINT = -2;
pub const SQL_C_GUID: SQLSMALLINT = -11;
pub const SQL_C_INTERVAL_YEAR: SQLSMALLINT = -80;
pub const SQL_C_INTERVAL_MONTH: SQLSMALLINT = -81;
pub const SQL_C_INTERVAL_DAY: SQLSMALLINT = -82;
pub const SQL_C_INTERVAL_HOUR: SQLSMALLINT = -83;
pub const SQL_C_INTERVAL_MINUTE: SQLSMALLINT = -84;
pub const SQL_C_INTERVAL_SECOND: SQLSMALLINT = -85;
pub const SQL_C_INTERVAL_YEAR_TO_MONTH: SQLSMALLINT = -86;
pub const SQL_C_INTERVAL_DAY_TO_HOUR: SQLSMALLINT = -87;
pub const SQL_C_INTERVAL_DAY_TO_MINUTE: SQLSMALLINT = -88;
pub const SQL_C_INTERVAL_DAY_TO_SECOND: SQLSMALLINT = -89;
pub const SQL_C_INTERVAL_HOUR_TO_MINUTE: SQLSMALLINT = -90;
pub const SQL_C_INTERVAL_HOUR_TO_SECOND: SQLSMALLINT = -91;
pub const SQL_C_INTERVAL_MINUTE_TO_SECOND: SQLSMALLINT = -92;

/// Whether `c_type` is a C target identifier this driver knows, implemented or
/// deferred. An identifier outside this set is `HY003` (invalid application
/// buffer type).
pub fn is_known_c_type(c_type: SQLSMALLINT) -> bool {
    matches!(
        c_type,
        SQL_C_CHAR
            | SQL_C_WCHAR
            | SQL_C_BIT
            | SQL_C_STINYINT
            | SQL_C_UTINYINT
            | SQL_C_SSHORT
            | SQL_C_USHORT
            | SQL_C_SLONG
            | SQL_C_ULONG
            | SQL_C_SBIGINT
            | SQL_C_UBIGINT
            | SQL_C_FLOAT
            | SQL_C_DOUBLE
            | SQL_C_TYPE_DATE
            | SQL_C_TYPE_TIME
            | SQL_C_TYPE_TIMESTAMP
            | SQL_C_NUMERIC
            | SQL_C_DEFAULT
            | SQL_C_BINARY
            | SQL_C_GUID
            | SQL_C_INTERVAL_YEAR
            | SQL_C_INTERVAL_MONTH
            | SQL_C_INTERVAL_DAY
            | SQL_C_INTERVAL_HOUR
            | SQL_C_INTERVAL_MINUTE
            | SQL_C_INTERVAL_SECOND
            | SQL_C_INTERVAL_YEAR_TO_MONTH
            | SQL_C_INTERVAL_DAY_TO_HOUR
            | SQL_C_INTERVAL_DAY_TO_MINUTE
            | SQL_C_INTERVAL_DAY_TO_SECOND
            | SQL_C_INTERVAL_HOUR_TO_MINUTE
            | SQL_C_INTERVAL_HOUR_TO_SECOND
            | SQL_C_INTERVAL_MINUTE_TO_SECOND
    )
}

/// Whether `c_type` is a known target this slice deliberately does not
/// implement: `HYC00`.
pub fn is_deferred_c_type(c_type: SQLSMALLINT) -> bool {
    matches!(
        c_type,
        SQL_C_NUMERIC
            | SQL_C_DEFAULT
            | SQL_C_BINARY
            | SQL_C_GUID
            | SQL_C_INTERVAL_YEAR
            | SQL_C_INTERVAL_MONTH
            | SQL_C_INTERVAL_DAY
            | SQL_C_INTERVAL_HOUR
            | SQL_C_INTERVAL_MINUTE
            | SQL_C_INTERVAL_SECOND
            | SQL_C_INTERVAL_YEAR_TO_MONTH
            | SQL_C_INTERVAL_DAY_TO_HOUR
            | SQL_C_INTERVAL_DAY_TO_MINUTE
            | SQL_C_INTERVAL_DAY_TO_SECOND
            | SQL_C_INTERVAL_HOUR_TO_MINUTE
            | SQL_C_INTERVAL_HOUR_TO_SECOND
            | SQL_C_INTERVAL_MINUTE_TO_SECOND
    )
}

/// Whether `c_type` is a character C target, whose `BufferLength` is in bytes.
pub fn is_character_c_type(c_type: SQLSMALLINT) -> bool {
    matches!(c_type, SQL_C_CHAR | SQL_C_WCHAR)
}

/// The byte size of a fixed-size C target type, or `None` for character and
/// other variable-length targets.
pub fn c_type_size(c_type: SQLSMALLINT) -> Option<usize> {
    match c_type {
        SQL_C_BIT | SQL_C_STINYINT | SQL_C_UTINYINT => Some(1),
        SQL_C_SSHORT | SQL_C_USHORT => Some(2),
        SQL_C_SLONG | SQL_C_ULONG | SQL_C_FLOAT => Some(4),
        SQL_C_SBIGINT | SQL_C_UBIGINT | SQL_C_DOUBLE => Some(8),
        SQL_C_TYPE_DATE | SQL_C_TYPE_TIME => Some(6),
        SQL_C_TYPE_TIMESTAMP => Some(16),
        _ => None,
    }
}

/// The width in bytes of one character unit for a character C target.
pub fn c_type_unit(c_type: SQLSMALLINT) -> Option<usize> {
    match c_type {
        SQL_C_CHAR => Some(1),
        SQL_C_WCHAR => Some(2),
        _ => None,
    }
}
