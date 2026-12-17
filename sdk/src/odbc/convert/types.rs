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

/// Whether `c_type` is a C target identifier this driver knows. An identifier
/// outside this set is `HY003` (invalid application buffer type).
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
            | SQL_C_DATE
            | SQL_C_TIME
            | SQL_C_TIMESTAMP
            | SQL_C_LONG
            | SQL_C_SHORT
            | SQL_C_TINYINT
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

/// Whether `c_type` is a C value type the driver accepts at `SQLBindParameter`'s
/// *ValueType* position. The ODBC 2.x numeric identifiers 4, 5, and -6 are
/// known C types, so this matches [`is_known_c_type`]; the separate name keeps
/// the input gate explicit at the call site.
pub fn is_known_parameter_c_type(c_type: SQLSMALLINT) -> bool {
    matches!(c_type, SQL_C_LONG | SQL_C_SHORT | SQL_C_TINYINT) || is_known_c_type(c_type)
}

/// Normalize the ODBC 2.x C identifiers that name an ODBC 3.x C layout: the
/// datetime family (`SQL_C_DATE`/`SQL_C_TIME`/`SQL_C_TIMESTAMP`) and the signed
/// integer family (`SQL_C_LONG`/`SQL_C_SHORT`/`SQL_C_TINYINT`). Every other
/// identifier is returned unchanged.
pub fn normalize_output_c_type(c_type: SQLSMALLINT) -> SQLSMALLINT {
    match c_type {
        SQL_C_DATE => SQL_C_TYPE_DATE,
        SQL_C_TIME => SQL_C_TYPE_TIME,
        SQL_C_TIMESTAMP => SQL_C_TYPE_TIMESTAMP,
        SQL_C_LONG => SQL_C_SLONG,
        SQL_C_SHORT => SQL_C_SSHORT,
        SQL_C_TINYINT => SQL_C_STINYINT,
        other => other,
    }
}

/// Whether `sql_type` is a valid ODBC SQL type identifier this driver
/// recognizes, implemented or deferred. An identifier outside this set is
/// `HY004` (invalid SQL data type) at `SQLBindParameter`.
pub fn is_known_sql_type(sql_type: SQLSMALLINT) -> bool {
    matches!(
        sql_type,
        SQL_CHAR
            | SQL_VARCHAR
            | SQL_LONGVARCHAR
            | SQL_WCHAR
            | SQL_WVARCHAR
            | SQL_WLONGVARCHAR
            | SQL_GUID
            | SQL_NUMERIC
            | SQL_DECIMAL
            | SQL_INTEGER
            | SQL_SMALLINT
            | SQL_TINYINT
            | SQL_BIGINT
            | SQL_FLOAT
            | SQL_REAL
            | SQL_DOUBLE
            | SQL_BIT
            | SQL_DATE
            | SQL_TIME
            | SQL_TIMESTAMP
            | SQL_TYPE_DATE
            | SQL_TYPE_TIME
            | SQL_TYPE_TIMESTAMP
            | SQL_BINARY
            | SQL_VARBINARY
            | SQL_LONGVARBINARY
            | SQL_INTERVAL_YEAR
            | SQL_INTERVAL_MONTH
            | SQL_INTERVAL_DAY
            | SQL_INTERVAL_HOUR
            | SQL_INTERVAL_MINUTE
            | SQL_INTERVAL_SECOND
            | SQL_INTERVAL_YEAR_TO_MONTH
            | SQL_INTERVAL_DAY_TO_HOUR
            | SQL_INTERVAL_DAY_TO_MINUTE
            | SQL_INTERVAL_DAY_TO_SECOND
            | SQL_INTERVAL_HOUR_TO_MINUTE
            | SQL_INTERVAL_HOUR_TO_SECOND
            | SQL_INTERVAL_MINUTE_TO_SECOND
    )
}

/// Whether `c_type` is a character C target, whose `BufferLength` is in bytes.
pub fn is_character_c_type(c_type: SQLSMALLINT) -> bool {
    matches!(c_type, SQL_C_CHAR | SQL_C_WCHAR)
}

/// The byte size of a fixed-size C target type, or `None` for character,
/// binary, and other variable-length targets.
pub fn c_type_size(c_type: SQLSMALLINT) -> Option<usize> {
    match c_type {
        SQL_C_BIT | SQL_C_STINYINT | SQL_C_UTINYINT | SQL_C_TINYINT => Some(1),
        SQL_C_SSHORT | SQL_C_USHORT | SQL_C_SHORT => Some(2),
        SQL_C_SLONG | SQL_C_ULONG | SQL_C_FLOAT | SQL_C_LONG => Some(4),
        SQL_C_SBIGINT | SQL_C_UBIGINT | SQL_C_DOUBLE => Some(8),
        SQL_C_TYPE_DATE | SQL_C_TYPE_TIME | SQL_C_DATE | SQL_C_TIME => Some(6),
        SQL_C_TYPE_TIMESTAMP | SQL_C_TIMESTAMP | SQL_C_GUID => Some(16),
        SQL_C_NUMERIC => Some(19),
        SQL_C_INTERVAL_YEAR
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
        | SQL_C_INTERVAL_MINUTE_TO_SECOND => Some(28),
        _ => None,
    }
}

/// The byte size a descriptor's octet-length consistency check uses for a
/// fixed-size C type.
///
/// `SQL_C_NUMERIC`, `SQL_C_GUID`, and the interval C types are fixed-size
/// conversion targets but are outside the reference's fixed-size list for the
/// descriptor check, so a descriptor record accepts any non-negative length for
/// them (`docs/test-specs/phase-5/sql-set-desc-field.md`).
pub fn descriptor_c_type_size(c_type: SQLSMALLINT) -> Option<usize> {
    match c_type {
        SQL_C_NUMERIC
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
        | SQL_C_INTERVAL_MINUTE_TO_SECOND => None,
        _ => c_type_size(c_type),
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
            assert!(is_known_c_type(c_type));
            assert_eq!(c_type_size(c_type), Some(28));
        }

        // The ODBC 2.x interval block is not an ODBC 3.x C target.
        assert!(!is_known_c_type(-80));
    }

    #[test]
    fn new_fixed_targets_have_their_odbc_sizes() {
        assert_eq!(c_type_size(SQL_C_NUMERIC), Some(19));
        assert_eq!(c_type_size(SQL_C_GUID), Some(16));
        assert_eq!(c_type_size(SQL_C_DEFAULT), None);
        assert_eq!(c_type_size(SQL_C_BINARY), None);
    }

    #[test]
    fn odbc2_temporal_c_types_are_known_fixed_targets() {
        assert_eq!((SQL_C_DATE, SQL_C_TIME, SQL_C_TIMESTAMP), (9, 10, 11));
        for c_type in [SQL_C_DATE, SQL_C_TIME, SQL_C_TIMESTAMP] {
            assert!(is_known_c_type(c_type));
        }
        assert_eq!(c_type_size(SQL_C_DATE), Some(6));
        assert_eq!(c_type_size(SQL_C_TIME), Some(6));
        assert_eq!(c_type_size(SQL_C_TIMESTAMP), Some(16));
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
            assert!(is_known_c_type(c_type), "C type {c_type}");
            assert!(is_known_parameter_c_type(c_type), "C type {c_type}");
            assert_eq!(normalize_output_c_type(c_type), normalized);
            assert_eq!(c_type_size(c_type), Some(size));
            assert_eq!(descriptor_c_type_size(c_type), Some(size));
        }

        // The 3.x signed names are unchanged by normalization.
        for c_type in [SQL_C_SLONG, SQL_C_SSHORT, SQL_C_STINYINT] {
            assert_eq!(normalize_output_c_type(c_type), c_type);
        }

        // The parameter set includes the 3.x signed names and rejects 3 and 6,
        // which are outside both sets.
        assert!(is_known_parameter_c_type(SQL_C_SLONG));
        for unknown in [3, 6] {
            assert!(!is_known_parameter_c_type(unknown), "C type {unknown}");
        }
    }
}
