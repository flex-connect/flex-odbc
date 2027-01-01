//! The `SQLGetInfo` value vocabulary shared by `config`, the environment
//! advertisement path, and the ODBC information module.
//!
//! It holds the resolved values, the ODBC 3.5 format table, the per-driver
//! override names and decoding, the host capability defaults, and the
//! advertisable-info validation. It depends only on the neutral C types and
//! constants and the wire message shape, so `config` and the other lower
//! modules do not import the ODBC core.

use std::collections::{BTreeMap, BTreeSet};

use flex_odbc_proto::{GetInfoValue, get_info_value};

use crate::odbc_types::MAX_STATEMENT_UNITS;
use crate::odbc_types::*;

/// A resolved information value. The numeric variants carry the C width the
/// InfoType names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InfoValue {
    /// A null-terminated character string.
    Text(String),
    /// A `SQLUSMALLINT` value.
    SmallInt(SQLUSMALLINT),
    /// A `SQLUINTEGER` value.
    Integer(SQLUINTEGER),
    /// A `SQLULEN` value.
    Size(SQLULEN),
}

impl InfoValue {
    /// The byte width of a numeric value, or `None` for character output.
    pub fn numeric_width(&self) -> Option<usize> {
        match self {
            Self::SmallInt(_) => Some(std::mem::size_of::<SQLUSMALLINT>()),
            Self::Integer(_) => Some(std::mem::size_of::<SQLUINTEGER>()),
            Self::Size(_) => Some(std::mem::size_of::<SQLULEN>()),
            Self::Text(_) => None,
        }
    }
}

/// The output format the reference's "Information Types" table names for a
/// defined InfoType.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum InfoFormat {
    /// A character string whose only values are `"Y"` and `"N"`.
    YesNo,
    /// Any other character string.
    Text,
    /// An `SQLUSMALLINT` value.
    SmallInt,
    /// A binary value: an `SQLUINTEGER` bitmask, binary value, or plain value.
    Integer,
    /// A `SQLULEN` value.
    Size,
}

impl InfoFormat {
    /// The reference's default value for a defined but inapplicable InfoType.
    /// The reference table omits plain `SQLUINTEGER` and `SQLULEN`; the
    /// architect decision returns 0 at the C width the InfoType names.
    pub(crate) fn default_value(self) -> InfoValue {
        match self {
            Self::YesNo => InfoValue::Text("N".to_owned()),
            Self::Text => InfoValue::Text(String::new()),
            Self::SmallInt => InfoValue::SmallInt(0),
            Self::Integer => InfoValue::Integer(0),
            Self::Size => InfoValue::Size(0),
        }
    }
}

/// The ODBC 3.5 output format for a defined InfoType, or `None` when ODBC 3.5
/// does not define it. The numeric keys are the Windows SDK values, recorded
/// with the format in `docs/test-specs/phase-4/sql-get-info.md`; the output
/// format is the reference page's "Information Types" table.
pub(crate) fn defined_format(info_type: SQLUSMALLINT) -> Option<InfoFormat> {
    Some(match info_type {
        // Y/N character.
        11 | 19 | 20 | 21 | 25 | 27 | 36 | 37 | 73 | 87 | 90 | 103 | 111 | 113 | 10002 | 10003 => {
            InfoFormat::YesNo
        }
        // Other character.
        2 | 6 | 7 | 10 | 13 | 14 | 16 | 17 | 18 | 29 | 38 | 39 | 40 | 41 | 42 | 45 | 77 | 89
        | 94 | 171 | 10000 | 10004 | SQL_USER_NAME => InfoFormat::Text,
        // SQLUSMALLINT.
        0 | 1 | 9 | 15 | 22 | 23 | 24 | 28 | 30 | 31 | 32 | 33 | 34 | 35 | 74 | 75 | 84 | 85
        | 88 | 93 | 97 | 98 | 99 | 100 | 101 | 106 | 107 | 114 | 116 | 10005 | SQL_TXN_CAPABLE => {
            InfoFormat::SmallInt
        }
        // SQLULEN.
        3 | 4 | 5 | 76 | 135 => InfoFormat::Size,
        // Plain SQLUINTEGER (not a bitmask or binary value).
        26 | 102 | 104 | 105 | 108 | 112 | 118 | 152 | 153 | 154 | 170 | 10001 | 10021 | 10022 => {
            InfoFormat::Integer
        }
        // SQLUINTEGER bitmask.
        8 | 43 | 44 | 48 | 49 | 50 | 51 | 52 | 53 | 54 | 55 | 56 | 57 | 58 | 59 | 60 | 61 | 62
        | 63 | 64 | 65 | 66 | 67 | 68 | 69 | 70 | 71 | 72 | 78 | 79 | 80 | 81 | 82 | 83 | 86
        | 91 | 92 | 95 | 96 | 109 | 110 | 115 | 117 | 119 | 120 | 121 | 122 | 123 | 124 | 125
        | 126 | 127 | 128 | 129 | 130 | 131 | 132 | 133 | 134 | 136 | 137 | 138 | 139 | 140
        | 141 | 142 | 143 | 144 | 145 | 146 | 147 | 148 | 149 | 150 | 151 | 155 | 156 | 157
        | 158 | 159 | 160 | 161 | 162 | 163 | 164 | 165 | 166 | 167 | 168 | 169 | 172 | 173 => {
            InfoFormat::Integer
        }
        _ => return None,
    })
}

/// The `ODBCINST.INI` `SqlGetInfo.<InfoTypeName>` spellings the host accepts,
/// including the ODBC 2.0 aliases that share an id. The values the host
/// answers itself plus `SQL_TXN_CAPABLE` and `SQL_USER_NAME` are overridable;
/// a name outside this table is not an override.
pub(crate) const INFO_OVERRIDE_NAMES: &[(&str, SQLUSMALLINT)] = &[
    ("SQL_ACTIVE_STATEMENTS", SQL_ACTIVE_STATEMENTS),
    (
        "SQL_MAX_CONCURRENT_ACTIVITIES",
        SQL_MAX_CONCURRENT_ACTIVITIES,
    ),
    ("SQL_DRIVER_NAME", SQL_DRIVER_NAME),
    ("SQL_DRIVER_VER", SQL_DRIVER_VER),
    ("SQL_DRIVER_ODBC_VER", SQL_DRIVER_ODBC_VER),
    ("SQL_ODBC_VER", SQL_ODBC_VER),
    ("SQL_GETDATA_EXTENSIONS", SQL_GETDATA_EXTENSIONS),
    ("SQL_GROUP_BY", SQL_GROUP_BY),
    ("SQL_MAX_COLUMNS_IN_GROUP_BY", SQL_MAX_COLUMNS_IN_GROUP_BY),
    ("SQL_MAX_COLUMNS_IN_ORDER_BY", SQL_MAX_COLUMNS_IN_ORDER_BY),
    ("SQL_MAX_COLUMNS_IN_SELECT", SQL_MAX_COLUMNS_IN_SELECT),
    ("SQL_MAX_IDENTIFIER_LEN", SQL_MAX_IDENTIFIER_LEN),
    ("SQL_MAX_CATALOG_NAME_LEN", SQL_MAX_CATALOG_NAME_LEN),
    ("SQL_MAX_SCHEMA_NAME_LEN", SQL_MAX_SCHEMA_NAME_LEN),
    ("SQL_MAX_TABLE_NAME_LEN", SQL_MAX_TABLE_NAME_LEN),
    ("SQL_MAX_COLUMN_NAME_LEN", SQL_MAX_COLUMN_NAME_LEN),
    ("SQL_CATALOG_LOCATION", SQL_CATALOG_LOCATION),
    ("SQL_QUALIFIER_LOCATION", SQL_QUALIFIER_LOCATION),
    ("SQL_COLUMN_ALIAS", SQL_COLUMN_ALIAS),
    ("SQL_CATALOG_NAME", SQL_CATALOG_NAME),
    (
        "SQL_ORDER_BY_COLUMNS_IN_SELECT",
        SQL_ORDER_BY_COLUMNS_IN_SELECT,
    ),
    ("SQL_IDENTIFIER_QUOTE_CHAR", SQL_IDENTIFIER_QUOTE_CHAR),
    ("SQL_CATALOG_NAME_SEPARATOR", SQL_CATALOG_NAME_SEPARATOR),
    ("SQL_QUALIFIER_NAME_SEPARATOR", SQL_QUALIFIER_NAME_SEPARATOR),
    ("SQL_CATALOG_TERM", SQL_CATALOG_TERM),
    ("SQL_QUALIFIER_TERM", SQL_QUALIFIER_TERM),
    ("SQL_SCHEMA_TERM", SQL_SCHEMA_TERM),
    ("SQL_TABLE_TERM", SQL_TABLE_TERM),
    ("SQL_OJ_CAPABILITIES", SQL_OJ_CAPABILITIES),
    (
        "SQL_SQL92_RELATIONAL_JOIN_OPERATORS",
        SQL_SQL92_RELATIONAL_JOIN_OPERATORS,
    ),
    ("SQL_SQL92_VALUE_EXPRESSIONS", SQL_SQL92_VALUE_EXPRESSIONS),
    ("SQL_CONVERT_FUNCTIONS", SQL_CONVERT_FUNCTIONS),
    ("SQL_CONVERT_BIGINT", SQL_CONVERT_BIGINT),
    ("SQL_CONVERT_BIT", SQL_CONVERT_BIT),
    ("SQL_CONVERT_DECIMAL", SQL_CONVERT_DECIMAL),
    ("SQL_CONVERT_DOUBLE", SQL_CONVERT_DOUBLE),
    ("SQL_CONVERT_FLOAT", SQL_CONVERT_FLOAT),
    ("SQL_CONVERT_INTEGER", SQL_CONVERT_INTEGER),
    ("SQL_CONVERT_NUMERIC", SQL_CONVERT_NUMERIC),
    ("SQL_CONVERT_REAL", SQL_CONVERT_REAL),
    ("SQL_CONVERT_SMALLINT", SQL_CONVERT_SMALLINT),
    ("SQL_CONVERT_TINYINT", SQL_CONVERT_TINYINT),
    ("SQL_CONVERT_BINARY", SQL_CONVERT_BINARY),
    ("SQL_CONVERT_VARBINARY", SQL_CONVERT_VARBINARY),
    ("SQL_CONVERT_LONGVARBINARY", SQL_CONVERT_LONGVARBINARY),
    ("SQL_CONVERT_CHAR", SQL_CONVERT_CHAR),
    ("SQL_CONVERT_LONGVARCHAR", SQL_CONVERT_LONGVARCHAR),
    ("SQL_CONVERT_VARCHAR", SQL_CONVERT_VARCHAR),
    ("SQL_CONVERT_WCHAR", SQL_CONVERT_WCHAR),
    ("SQL_CONVERT_WLONGVARCHAR", SQL_CONVERT_WLONGVARCHAR),
    ("SQL_CONVERT_WVARCHAR", SQL_CONVERT_WVARCHAR),
    ("SQL_CONVERT_DATE", SQL_CONVERT_DATE),
    ("SQL_CONVERT_TIME", SQL_CONVERT_TIME),
    ("SQL_CONVERT_TIMESTAMP", SQL_CONVERT_TIMESTAMP),
    (
        "SQL_CONVERT_INTERVAL_DAY_TIME",
        SQL_CONVERT_INTERVAL_DAY_TIME,
    ),
    (
        "SQL_CONVERT_INTERVAL_YEAR_MONTH",
        SQL_CONVERT_INTERVAL_YEAR_MONTH,
    ),
    ("SQL_CONVERT_GUID", SQL_CONVERT_GUID),
    ("SQL_STRING_FUNCTIONS", SQL_STRING_FUNCTIONS),
    ("SQL_NUMERIC_FUNCTIONS", SQL_NUMERIC_FUNCTIONS),
    ("SQL_TIMEDATE_FUNCTIONS", SQL_TIMEDATE_FUNCTIONS),
    ("SQL_SYSTEM_FUNCTIONS", SQL_SYSTEM_FUNCTIONS),
    ("SQL_TIMEDATE_ADD_INTERVALS", SQL_TIMEDATE_ADD_INTERVALS),
    ("SQL_TIMEDATE_DIFF_INTERVALS", SQL_TIMEDATE_DIFF_INTERVALS),
    ("SQL_SQL_CONFORMANCE", SQL_SQL_CONFORMANCE),
    (
        "SQL_ODBC_INTERFACE_CONFORMANCE",
        SQL_ODBC_INTERFACE_CONFORMANCE,
    ),
    ("SQL_CATALOG_USAGE", SQL_CATALOG_USAGE),
    ("SQL_QUALIFIER_USAGE", SQL_QUALIFIER_USAGE),
    ("SQL_SCHEMA_USAGE", SQL_SCHEMA_USAGE),
    ("SQL_AGGREGATE_FUNCTIONS", SQL_AGGREGATE_FUNCTIONS),
    ("SQL_CORRELATION_NAME", SQL_CORRELATION_NAME),
    ("SQL_IDENTIFIER_CASE", SQL_IDENTIFIER_CASE),
    ("SQL_QUOTED_IDENTIFIER_CASE", SQL_QUOTED_IDENTIFIER_CASE),
    ("SQL_MULT_RESULT_SETS", SQL_MULT_RESULT_SETS),
    ("SQL_SEARCH_PATTERN_ESCAPE", SQL_SEARCH_PATTERN_ESCAPE),
    ("SQL_MAX_STATEMENT_LEN", SQL_MAX_STATEMENT_LEN),
    ("SQL_ASYNC_MODE", SQL_ASYNC_MODE),
    ("SQL_SQL92_PREDICATES", SQL_SQL92_PREDICATES),
    ("SQL_TXN_CAPABLE", SQL_TXN_CAPABLE),
    ("SQL_USER_NAME", SQL_USER_NAME),
];

/// The numeric InfoType an override name resolves to (the host-owned set plus
/// `SQL_TXN_CAPABLE` and `SQL_USER_NAME`). The name is matched ASCII
/// case-insensitively; a name outside [`INFO_OVERRIDE_NAMES`] is not an
/// override.
pub(crate) fn override_info_type(name: &str) -> Option<SQLUSMALLINT> {
    INFO_OVERRIDE_NAMES
        .iter()
        .find(|(spelling, _)| spelling.eq_ignore_ascii_case(name))
        .map(|(_, info_type)| *info_type)
}

/// Parse one override payload at the InfoType's defined output format.
///
/// The caller gates the name with [`override_info_type`]; this only decodes the
/// text, so the `SQLULEN` arm (which no host-owned InfoType uses today) is
/// reachable through a format-complete helper. An empty value is absent, and a
/// malformed payload is `None`: the built-in default applies.
pub(crate) fn parse_override_value(info_type: SQLUSMALLINT, value: &str) -> Option<InfoValue> {
    if value.is_empty() {
        return None;
    }
    if info_type == SQL_TXN_CAPABLE {
        return parse_unsigned(value, u64::from(SQL_TC_DDL_IGNORE))
            .map(|value| InfoValue::SmallInt(value as SQLUSMALLINT));
    }
    parse_payload(defined_format(info_type)?, value)
}

/// Parse one `SqlGetInfo.<InfoTypeName>` name and payload into an override.
pub(crate) fn parse_override(name: &str, value: &str) -> Option<(SQLUSMALLINT, InfoValue)> {
    let info_type = override_info_type(name)?;
    Some((info_type, parse_override_value(info_type, value)?))
}

/// Decode a payload at its format. Numeric text is ASCII decimal digits only
/// (no sign, whitespace, or `0x`) and must fit the C width; a Y/N value is
/// exactly `Y` or `N`; other character text is literal.
fn parse_payload(format: InfoFormat, value: &str) -> Option<InfoValue> {
    match format {
        InfoFormat::YesNo => matches!(value, "Y" | "N").then(|| InfoValue::Text(value.to_owned())),
        InfoFormat::Text => Some(InfoValue::Text(value.to_owned())),
        InfoFormat::SmallInt => parse_unsigned(value, u64::from(u16::MAX))
            .map(|value| InfoValue::SmallInt(value as SQLUSMALLINT)),
        InfoFormat::Integer => parse_unsigned(value, u64::from(u32::MAX))
            .map(|value| InfoValue::Integer(value as SQLUINTEGER)),
        InfoFormat::Size => {
            parse_unsigned(value, u64::MAX).map(|value| InfoValue::Size(value as SQLULEN))
        }
    }
}

/// One or more ASCII decimal digits (leading zeros accepted) within `max`.
fn parse_unsigned(text: &str, max: u64) -> Option<u64> {
    if text.is_empty() || !text.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let value: u64 = text.parse().ok()?;
    (value <= max).then_some(value)
}

/// All character conversion targets the host can run through its SQL/C
/// conversion matrix plus the sidecar's ANSI `CAST` (`0xE00301`).
pub(crate) fn character_targets() -> SQLUINTEGER {
    SQL_CVT_CHAR
        | SQL_CVT_VARCHAR
        | SQL_CVT_LONGVARCHAR
        | SQL_CVT_WCHAR
        | SQL_CVT_WLONGVARCHAR
        | SQL_CVT_WVARCHAR
}

/// The exact numeric conversion targets (`0x601E`).
pub(crate) fn exact_numeric_targets() -> SQLUINTEGER {
    SQL_CVT_NUMERIC
        | SQL_CVT_DECIMAL
        | SQL_CVT_INTEGER
        | SQL_CVT_SMALLINT
        | SQL_CVT_TINYINT
        | SQL_CVT_BIGINT
}

/// The approximate numeric conversion targets (`0xE0`).
pub(crate) fn approximate_numeric_targets() -> SQLUINTEGER {
    SQL_CVT_FLOAT | SQL_CVT_REAL | SQL_CVT_DOUBLE
}

/// The temporal conversion targets (`0x38000`).
pub(crate) fn temporal_targets() -> SQLUINTEGER {
    SQL_CVT_DATE | SQL_CVT_TIME | SQL_CVT_TIMESTAMP
}

/// The conversion targets of an exact- or approximate-numeric or `BIT` source:
/// character, numeric, and `BIT` targets (`0xE073FF`).
pub(crate) fn numeric_source_targets() -> SQLUINTEGER {
    character_targets() | exact_numeric_targets() | approximate_numeric_targets() | SQL_CVT_BIT
}

/// The conversion targets of a character source: every numeric-family target
/// plus the temporal targets (`0xE3F3FF`).
pub(crate) fn character_source_targets() -> SQLUINTEGER {
    numeric_source_targets() | temporal_targets()
}

/// The conversion targets of a binary source: binary targets only
/// (`0x40C00`); the host conversion matrix defines no character cast from
/// `SQL_C_BINARY`.
pub(crate) fn binary_targets() -> SQLUINTEGER {
    SQL_CVT_BINARY | SQL_CVT_VARBINARY | SQL_CVT_LONGVARBINARY
}

/// The ISO/IEC 9075:1992 (SQL-92) reserved words: uppercase, sorted, no
/// duplicates, comma-separated with no spaces. The ANSI sidecar contract is
/// SQL-92 Entry, so `SQL_KEYWORDS` defaults to this set.
const SQL92_RESERVED_KEYWORDS: &str = concat!(
    "ABSOLUTE,ACTION,ADD,ALL,ALLOCATE,ALTER,AND,ANY,ARE,AS,ASC,ASSERTION,AT,",
    "AUTHORIZATION,AVG,BEGIN,BETWEEN,BIT,BIT_LENGTH,BOTH,BY,CASCADE,CASCADED,CASE,CAST,",
    "CATALOG,CHAR,CHARACTER,CHARACTER_LENGTH,CHAR_LENGTH,CHECK,CLOSE,COALESCE,COLLATE,",
    "COLLATION,COLUMN,COMMIT,CONNECT,CONNECTION,CONSTRAINT,CONSTRAINTS,CONTINUE,",
    "CONVERT,CORRESPONDING,COUNT,CREATE,CROSS,CURRENT,CURRENT_DATE,CURRENT_TIME,",
    "CURRENT_TIMESTAMP,CURRENT_USER,CURSOR,DATE,DAY,DEALLOCATE,DEC,DECIMAL,DECLARE,",
    "DEFAULT,DEFERRABLE,DEFERRED,DELETE,DESC,DESCRIBE,DESCRIPTOR,DIAGNOSTICS,",
    "DISCONNECT,DISTINCT,DOMAIN,DOUBLE,DROP,ELSE,END,END-EXEC,ESCAPE,EXCEPT,",
    "EXCEPTION,EXEC,EXECUTE,EXISTS,EXTERNAL,EXTRACT,FALSE,FETCH,FIRST,FLOAT,FOR,",
    "FOREIGN,FOUND,FROM,FULL,GET,GLOBAL,GO,GOTO,GRANT,GROUP,HAVING,HOUR,IDENTITY,",
    "IMMEDIATE,IN,INDICATOR,INITIALLY,INNER,INPUT,INSENSITIVE,INSERT,INT,INTEGER,",
    "INTERSECT,INTERVAL,INTO,IS,ISOLATION,JOIN,KEY,LANGUAGE,LAST,LEADING,LEFT,",
    "LEVEL,LIKE,LOCAL,LOWER,MATCH,MAX,MIN,MINUTE,MODULE,MONTH,NAMES,NATIONAL,",
    "NATURAL,NCHAR,NEXT,NO,NOT,NULL,NULLIF,NUMERIC,OCTET_LENGTH,OF,ON,ONLY,OPEN,",
    "OPTION,OR,ORDER,OUTER,OUTPUT,OVERLAPS,PAD,PARTIAL,POSITION,PRECISION,PREPARE,",
    "PRESERVE,PRIMARY,PRIOR,PRIVILEGES,PROCEDURE,PUBLIC,READ,REAL,REFERENCES,",
    "RELATIVE,RESTRICT,REVOKE,RIGHT,ROLLBACK,ROWS,SCHEMA,SCROLL,SECOND,SECTION,",
    "SELECT,SESSION,SESSION_USER,SET,SIZE,SMALLINT,SOME,SPACE,SQL,SQLCODE,",
    "SQLERROR,SQLSTATE,SUBSTRING,SUM,SYSTEM_USER,TABLE,TEMPORARY,THEN,TIME,",
    "TIMESTAMP,TIMEZONE_HOUR,TIMEZONE_MINUTE,TO,TRAILING,TRANSACTION,TRANSLATE,",
    "TRANSLATION,TRIM,TRUE,UNION,UNIQUE,UNKNOWN,UPDATE,UPPER,USAGE,USER,USING,",
    "VALUE,VALUES,VARCHAR,VARYING,VIEW,WHEN,WHENEVER,WHERE,WITH,WORK,WRITE,YEAR,",
    "ZONE",
);

/// Honest connection-scoped host defaults for the folding and metadata
/// information types that have a fixed answer under the ANSI sidecar contract
/// (compliance finding CMP026-getinfo-types-format-default). They are neither host-owned, advertisable, nor
/// overridable, so they require an open connection like other connection-scoped
/// values.
pub(crate) fn host_default_value(info_type: SQLUSMALLINT) -> Option<InfoValue> {
    Some(match info_type {
        SQL_SUBQUERIES => InfoValue::Integer(
            SQL_SQ_COMPARISON
                | SQL_SQ_EXISTS
                | SQL_SQ_IN
                | SQL_SQ_QUANTIFIED
                | SQL_SQ_CORRELATED_SUBQUERIES,
        ),
        SQL_UNION => InfoValue::Integer(SQL_U_UNION | SQL_U_UNION_ALL),
        SQL_LIKE_ESCAPE_CLAUSE => InfoValue::Text("Y".to_owned()),
        // Full nested outer joins are supported.
        SQL_OUTER_JOINS => InfoValue::Text("F".to_owned()),
        SQL_KEYWORDS => InfoValue::Text(SQL92_RESERVED_KEYWORDS.to_owned()),
        SQL_PROCEDURE_TERM => InfoValue::Text("procedure".to_owned()),
        SQL_PROCEDURES => InfoValue::Text("Y".to_owned()),
        SQL_EXPRESSIONS_IN_ORDERBY => InfoValue::Text("Y".to_owned()),
        _ => return None,
    })
}

/// The ANSI-sidecar capability defaults.
///
/// These are host-designed values (the SQL Server capture is a checklist and
/// its values are never matched): a folding client gets grouping, sorting,
/// conversion, function, interval, conformance, and catalog identity
/// capabilities the ANSI sidecar contract exercises. The composed bitmasks
/// are checked against the spec's hex literals by the unit tests.
pub(crate) fn capability_value(info_type: SQLUSMALLINT) -> Option<InfoValue> {
    Some(match info_type {
        // A SQL-92 Entry driver supports every listed aggregation function and
        // modifier.
        SQL_AGGREGATE_FUNCTIONS => InfoValue::Integer(SQL_AF_ALL),
        SQL_CORRELATION_NAME => InfoValue::SmallInt(SQL_CN_ANY),
        SQL_IDENTIFIER_CASE => InfoValue::SmallInt(SQL_IC_MIXED),
        SQL_QUOTED_IDENTIFIER_CASE => InfoValue::SmallInt(SQL_IC_SENSITIVE),
        SQL_MULT_RESULT_SETS => InfoValue::Text("Y".to_owned()),
        // `\` escapes `%` and `_` in a search pattern.
        SQL_SEARCH_PATTERN_ESCAPE => InfoValue::Text("\\".to_owned()),
        // One driver-wide character count: the encoding-independent maximum
        // for the statement-text cap (64 MiB minus envelope headroom, in
        // `SQLWCHAR` units).
        SQL_MAX_STATEMENT_LEN => InfoValue::Integer(MAX_STATEMENT_UNITS as u32),
        SQL_SQL92_PREDICATES => InfoValue::Integer(SQL_SQL92_PREDICATES_ENTRY),
        // `SQL_GB_NO_RELATION` lets a folding client group without the
        // select-list relationship constraint.
        SQL_GROUP_BY => InfoValue::SmallInt(SQL_GB_NO_RELATION),
        SQL_MAX_COLUMNS_IN_GROUP_BY | SQL_MAX_COLUMNS_IN_ORDER_BY => InfoValue::SmallInt(64),
        SQL_MAX_COLUMNS_IN_SELECT => InfoValue::SmallInt(255),
        SQL_MAX_IDENTIFIER_LEN => InfoValue::SmallInt(MAX_IDENTIFIER_LEN as SQLUSMALLINT),
        SQL_MAX_CATALOG_NAME_LEN
        | SQL_MAX_SCHEMA_NAME_LEN
        | SQL_MAX_TABLE_NAME_LEN
        | SQL_MAX_COLUMN_NAME_LEN => InfoValue::SmallInt(MAX_IDENTIFIER_LEN as SQLUSMALLINT),
        SQL_CATALOG_LOCATION => InfoValue::SmallInt(SQL_CL_START),
        SQL_COLUMN_ALIAS | SQL_CATALOG_NAME => InfoValue::Text("Y".to_owned()),
        SQL_ORDER_BY_COLUMNS_IN_SELECT => InfoValue::Text("N".to_owned()),
        SQL_IDENTIFIER_QUOTE_CHAR => InfoValue::Text("\"".to_owned()),
        SQL_CATALOG_NAME_SEPARATOR => InfoValue::Text(".".to_owned()),
        SQL_CATALOG_TERM => InfoValue::Text("catalog".to_owned()),
        SQL_SCHEMA_TERM => InfoValue::Text("schema".to_owned()),
        SQL_TABLE_TERM => InfoValue::Text("table".to_owned()),
        SQL_OJ_CAPABILITIES => InfoValue::Integer(
            SQL_OJ_LEFT
                | SQL_OJ_RIGHT
                | SQL_OJ_FULL
                | SQL_OJ_NESTED
                | SQL_OJ_NOT_ORDERED
                | SQL_OJ_INNER,
        ),
        SQL_SQL92_RELATIONAL_JOIN_OPERATORS => InfoValue::Integer(
            SQL_SRJO_CROSS_JOIN
                | SQL_SRJO_FULL_OUTER_JOIN
                | SQL_SRJO_INNER_JOIN
                | SQL_SRJO_LEFT_OUTER_JOIN
                | SQL_SRJO_RIGHT_OUTER_JOIN,
        ),
        SQL_SQL92_VALUE_EXPRESSIONS => {
            InfoValue::Integer(SQL_SVE_CASE | SQL_SVE_CAST | SQL_SVE_COALESCE | SQL_SVE_NULLIF)
        }
        SQL_CONVERT_FUNCTIONS => InfoValue::Integer(SQL_FN_CVT_CAST),
        // Exact- and approximate-numeric and `BIT` sources.
        SQL_CONVERT_BIGINT | SQL_CONVERT_BIT | SQL_CONVERT_DECIMAL | SQL_CONVERT_DOUBLE
        | SQL_CONVERT_FLOAT | SQL_CONVERT_INTEGER | SQL_CONVERT_NUMERIC | SQL_CONVERT_REAL
        | SQL_CONVERT_SMALLINT | SQL_CONVERT_TINYINT => {
            InfoValue::Integer(numeric_source_targets())
        }
        // Binary sources.
        SQL_CONVERT_BINARY | SQL_CONVERT_VARBINARY | SQL_CONVERT_LONGVARBINARY => {
            InfoValue::Integer(binary_targets())
        }
        // Character sources.
        SQL_CONVERT_CHAR
        | SQL_CONVERT_LONGVARCHAR
        | SQL_CONVERT_VARCHAR
        | SQL_CONVERT_WCHAR
        | SQL_CONVERT_WLONGVARCHAR
        | SQL_CONVERT_WVARCHAR => InfoValue::Integer(character_source_targets()),
        // Temporal sources: a date-to-time cast has no defined pair, a
        // time-to-timestamp uses the current date, and a timestamp-to-date or
        // -time truncates.
        SQL_CONVERT_DATE => {
            InfoValue::Integer(character_targets() | SQL_CVT_DATE | SQL_CVT_TIMESTAMP)
        }
        SQL_CONVERT_TIME => {
            InfoValue::Integer(character_targets() | SQL_CVT_TIME | SQL_CVT_TIMESTAMP)
        }
        SQL_CONVERT_TIMESTAMP => InfoValue::Integer(
            character_targets() | SQL_CVT_DATE | SQL_CVT_TIME | SQL_CVT_TIMESTAMP,
        ),
        SQL_CONVERT_INTERVAL_DAY_TIME => InfoValue::Integer(SQL_CVT_INTERVAL_DAY_TIME),
        SQL_CONVERT_INTERVAL_YEAR_MONTH => InfoValue::Integer(SQL_CVT_INTERVAL_YEAR_MONTH),
        SQL_CONVERT_GUID => InfoValue::Integer(character_targets() | SQL_CVT_GUID),
        SQL_STRING_FUNCTIONS => InfoValue::Integer(
            SQL_FN_STR_CONCAT
                | SQL_FN_STR_LENGTH
                | SQL_FN_STR_LCASE
                | SQL_FN_STR_SUBSTRING
                | SQL_FN_STR_UCASE,
        ),
        SQL_NUMERIC_FUNCTIONS => InfoValue::Integer(
            SQL_FN_NUM_ABS
                | SQL_FN_NUM_CEILING
                | SQL_FN_NUM_FLOOR
                | SQL_FN_NUM_MOD
                | SQL_FN_NUM_SIGN
                | SQL_FN_NUM_ROUND,
        ),
        SQL_TIMEDATE_FUNCTIONS => InfoValue::Integer(
            SQL_FN_TD_CURRENT_DATE
                | SQL_FN_TD_CURRENT_TIME
                | SQL_FN_TD_CURRENT_TIMESTAMP
                | SQL_FN_TD_EXTRACT
                | SQL_FN_TD_YEAR
                | SQL_FN_TD_MONTH
                | SQL_FN_TD_DAYOFMONTH
                | SQL_FN_TD_HOUR
                | SQL_FN_TD_MINUTE
                | SQL_FN_TD_SECOND
                | SQL_FN_TD_TIMESTAMPADD
                | SQL_FN_TD_TIMESTAMPDIFF,
        ),
        SQL_SYSTEM_FUNCTIONS => InfoValue::Integer(SQL_FN_SYS_IFNULL),
        SQL_TIMEDATE_ADD_INTERVALS | SQL_TIMEDATE_DIFF_INTERVALS => InfoValue::Integer(
            SQL_FN_TSI_YEAR
                | SQL_FN_TSI_MONTH
                | SQL_FN_TSI_DAY
                | SQL_FN_TSI_HOUR
                | SQL_FN_TSI_MINUTE
                | SQL_FN_TSI_SECOND,
        ),
        SQL_SQL_CONFORMANCE => InfoValue::Integer(SQL_SC_SQL92_ENTRY),
        SQL_ODBC_INTERFACE_CONFORMANCE => InfoValue::Integer(SQL_OIC_CORE),
        // Usage bits advertise DML and table-definition qualification only.
        SQL_CATALOG_USAGE => InfoValue::Integer(SQL_CU_DML_STATEMENTS | SQL_CU_TABLE_DEFINITION),
        SQL_SCHEMA_USAGE => InfoValue::Integer(SQL_SU_DML_STATEMENTS | SQL_SU_TABLE_DEFINITION),
        _ => return None,
    })
}

/// The maximum UTF-8 byte length of an advertised character value.
const MAX_ADVERTISED_TEXT_BYTES: usize = 128;

/// Whether `info_type` is in the 61-id advertisable set: every capability
/// value except the four ids the hello advertisement excludes (ADR 0028 decision 3).
pub(crate) fn advertisable_info_type(info_type: SQLUSMALLINT) -> bool {
    capability_value(info_type).is_some()
        && !matches!(
            info_type,
            SQL_MAX_IDENTIFIER_LEN
                | SQL_MAX_STATEMENT_LEN
                | SQL_SQL_CONFORMANCE
                | SQL_ODBC_INTERFACE_CONFORMANCE
        )
}

/// Validate `HelloResponse.get_info_values` into the environment-scoped map.
///
/// A false or absent response bit ignores the list in full. Otherwise the list
/// is scanned once: entries outside the advertisable set are dropped, an entry
/// that fails validation is malformed-as-absent, and a duplicated advertisable
/// id is malformed-as-absent regardless of list order.
pub(crate) fn advertised_info_values(
    supports_get_info_advertisement: bool,
    values: &[GetInfoValue],
) -> BTreeMap<SQLUSMALLINT, InfoValue> {
    let mut accepted = BTreeMap::new();
    if !supports_get_info_advertisement {
        return accepted;
    }
    let mut seen = BTreeSet::new();
    for entry in values {
        let Ok(info_type) = SQLUSMALLINT::try_from(entry.info_type) else {
            continue;
        };
        if !advertisable_info_type(info_type) {
            continue;
        }
        if !seen.insert(info_type) {
            accepted.remove(&info_type);
            continue;
        }
        if let Some(value) = validate_advertised_value(info_type, entry) {
            accepted.insert(info_type, value);
        }
    }
    accepted
}

/// Validate one advertisable entry against its InfoType's format and bounds.
fn validate_advertised_value(info_type: SQLUSMALLINT, entry: &GetInfoValue) -> Option<InfoValue> {
    let format = defined_format(info_type)?;
    match (format, entry.value.as_ref()?) {
        (InfoFormat::Text | InfoFormat::YesNo, get_info_value::Value::Text(text)) => {
            if text.len() > MAX_ADVERTISED_TEXT_BYTES {
                return None;
            }
            if format == InfoFormat::YesNo && !matches!(text.as_str(), "Y" | "N") {
                return None;
            }
            Some(InfoValue::Text(text.clone()))
        }
        (InfoFormat::SmallInt, get_info_value::Value::Number(number)) => {
            let number = SQLUSMALLINT::try_from(*number).ok()?;
            let name_len_id = matches!(
                info_type,
                SQL_MAX_CATALOG_NAME_LEN
                    | SQL_MAX_SCHEMA_NAME_LEN
                    | SQL_MAX_TABLE_NAME_LEN
                    | SQL_MAX_COLUMN_NAME_LEN
            );
            if name_len_id && number > MAX_IDENTIFIER_LEN as SQLUSMALLINT {
                return None;
            }
            Some(InfoValue::SmallInt(number))
        }
        (InfoFormat::Integer, get_info_value::Value::Number(number)) => {
            SQLUINTEGER::try_from(*number).ok().map(InfoValue::Integer)
        }
        (InfoFormat::Size, get_info_value::Value::Number(number)) => {
            SQLULEN::try_from(*number).ok().map(InfoValue::Size)
        }
        _ => None,
    }
}
