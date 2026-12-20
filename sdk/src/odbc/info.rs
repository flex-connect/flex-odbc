//! Connection information types (`SQLGetInfo`).
//!
//! This is the connection-information domain — the value table, the
//! forwarding policy, and the error mapping — not a per-entrypoint object;
//! the FFI adapter and the `Connection` handle stay thin (ADR 0003).
//!
//! Host-owned values are answered without IPC. `SQL_DBMS_NAME` and
//! `SQL_DBMS_VER` are backend-specific and cross the process boundary through
//! the versioned `get_info` request. Every other information type is
//! classified by ODBC 3.5: the ANSI-sidecar capability defaults in
//! [`capability_value`] and the driver identity values are host-owned, a
//! defined type that does not apply returns its default at the named C width,
//! an ODBC-reserved value ODBC 3.5 does not define is `HY096`, and an
//! unsupported driver-specific value is `HYC00`.

use flex_odbc_proto::{Diagnostic, GetInfoRequest, get_info_response, request, response};

use crate::error::IpcError;
use crate::odbc::handles::{self, Connection};
use crate::odbc::statement_text::MAX_STATEMENT_UNITS;
use crate::odbc::*;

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
enum InfoFormat {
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
    fn default_value(self) -> InfoValue {
        match self {
            Self::YesNo => InfoValue::Text("N".to_owned()),
            Self::Text => InfoValue::Text(String::new()),
            Self::SmallInt => InfoValue::SmallInt(0),
            Self::Integer => InfoValue::Integer(0),
            Self::Size => InfoValue::Size(0),
        }
    }
}

/// A failure resolving an information type.
#[derive(Debug)]
pub enum InfoError {
    /// The driver does not implement this InfoType (`HYC00`).
    Unsupported,
    /// The InfoType is in an ODBC-reserved range that ODBC 3.5 does not define
    /// (`HY096`).
    Reserved,
    /// The connection's environment is unavailable (`08001`).
    NoEnvironment,
    /// The sidecar answered with a failure record.
    Sidecar {
        state: String,
        message: String,
        diagnostics: Vec<Diagnostic>,
    },
    /// The sidecar's reply did not carry the value shape the InfoType needs
    /// (`HY000`).
    Malformed,
    /// The transport failed (`08S01`); whether the environment shuts down
    /// depends on the transport's own session fate.
    Transport(IpcError),
}

/// Resolve one information type for a connection.
pub fn get_info(dbc: &Connection, info_type: SQLUSMALLINT) -> Result<InfoValue, InfoError> {
    // Cursor values depend on the connected sidecar's capabilities; a
    // per-driver override does not replace them.
    if let Some(value) = cursor_value(dbc, info_type) {
        return Ok(value);
    }
    match info_type {
        SQL_DBMS_NAME | SQL_DBMS_VER => forward(dbc, info_type),
        _ => match defined_format(info_type) {
            // A per-driver `ODBCINST.INI` override replaces only the value; the
            // InfoType's classification, format, and availability are
            // unchanged. It is consulted before the host-owned and default
            // values, so it reaches every defined InfoType the driver answers.
            Some(format) => Ok(handles::get_env(dbc.env())
                .and_then(|env| env.info_override(info_type))
                .or_else(|| host_value(info_type))
                .unwrap_or_else(|| format.default_value())),
            None => Err(range_error(info_type)),
        },
    }
}

/// The `SQL_CA2_*` mask a forward-only cursor reports. Positioned updates need
/// a static snapshot, so it never advertises `SQL_CA2_LOCK_CONCURRENCY`
/// (ADR 0010 decision 13).
fn forward_only_cursor_attributes2() -> SQLUINTEGER {
    SQL_CA2_READ_ONLY_CONCURRENCY | SQL_CA2_MAX_ROWS_SELECT | SQL_CA2_MAX_ROWS_CATALOG
}

/// The `SQL_CA2_*` mask a static cursor reports. It adds the exact-CRC bit
/// unconditionally and `SQL_CA2_LOCK_CONCURRENCY` only when the sidecar
/// supports positioned updates.
fn static_cursor_attributes2(set_pos_supported: bool) -> SQLUINTEGER {
    forward_only_cursor_attributes2()
        | SQL_CA2_CRC_EXACT
        | if set_pos_supported {
            SQL_CA2_LOCK_CONCURRENCY
        } else {
            0
        }
}

/// The connection-scoped cursor capability values (ADR 0010 section 8).
///
/// These are host-local but depend on the connected sidecar's
/// `supports_static_cursor` hello bit, so they are not in [`host_value`] and
/// require an open connection like any other connection-scoped value.
fn cursor_value(dbc: &Connection, info_type: SQLUSMALLINT) -> Option<InfoValue> {
    let static_supported =
        handles::get_env(dbc.env()).is_some_and(|env| env.capabilities().supports_static_cursor);
    let bookmarks_supported = static_supported
        && handles::get_env(dbc.env()).is_some_and(|env| env.capabilities().bookmarks());
    let set_pos_supported = static_supported
        && handles::get_env(dbc.env()).is_some_and(|env| env.capabilities().supports_set_pos);
    let static_bits = if static_supported { SQL_SO_STATIC } else { 0 };
    let fetch_direction = SQL_FD_FETCH_NEXT
        | if static_supported {
            SQL_FD_FETCH_FIRST
                | SQL_FD_FETCH_LAST
                | SQL_FD_FETCH_PRIOR
                | SQL_FD_FETCH_ABSOLUTE
                | SQL_FD_FETCH_RELATIVE
        } else {
            0
        }
        | if bookmarks_supported {
            SQL_FD_FETCH_BOOKMARK
        } else {
            0
        };
    let cursor_attributes1 = SQL_CA1_NEXT
        | SQL_CA1_ABSOLUTE
        | SQL_CA1_RELATIVE
        | if bookmarks_supported {
            SQL_CA1_BOOKMARK
        } else {
            0
        }
        | if set_pos_supported {
            SQL_CA1_POS_POSITION
                | SQL_CA1_POS_UPDATE
                | SQL_CA1_POS_DELETE
                | SQL_CA1_POS_REFRESH
                | SQL_CA1_LOCK_NO_CHANGE
        } else {
            0
        };
    let forward_only_bits = forward_only_cursor_attributes2();
    let static_attributes2 = static_cursor_attributes2(set_pos_supported);
    Some(match info_type {
        SQL_SCROLL_OPTIONS => InfoValue::Integer(SQL_SO_FORWARD_ONLY | static_bits),
        SQL_SCROLL_CONCURRENCY => InfoValue::Integer(
            SQL_SCCO_READ_ONLY | if set_pos_supported { SQL_SCCO_LOCK } else { 0 },
        ),
        SQL_FETCH_DIRECTION => InfoValue::Integer(fetch_direction),
        SQL_STATIC_SENSITIVITY => InfoValue::Integer(0),
        SQL_ROW_UPDATES => InfoValue::Text("N".to_owned()),
        SQL_FORWARD_ONLY_CURSOR_ATTRIBUTES1 => InfoValue::Integer(SQL_CA1_NEXT),
        SQL_FORWARD_ONLY_CURSOR_ATTRIBUTES2 => InfoValue::Integer(forward_only_bits),
        SQL_STATIC_CURSOR_ATTRIBUTES1 => InfoValue::Integer(if static_supported {
            cursor_attributes1
        } else {
            0
        }),
        SQL_STATIC_CURSOR_ATTRIBUTES2 => InfoValue::Integer(if static_supported {
            static_attributes2
        } else {
            0
        }),
        SQL_KEYSET_CURSOR_ATTRIBUTES1
        | SQL_KEYSET_CURSOR_ATTRIBUTES2
        | SQL_DYNAMIC_CURSOR_ATTRIBUTES1
        | SQL_DYNAMIC_CURSOR_ATTRIBUTES2 => InfoValue::Integer(0),
        SQL_CURSOR_COMMIT_BEHAVIOR | SQL_CURSOR_ROLLBACK_BEHAVIOR => {
            InfoValue::SmallInt(SQL_CB_PRESERVE)
        }
        _ => return None,
    })
}

/// Classify a value ODBC 3.5 does not define: the ODBC-reserved blocks are
/// 0-999 and 10000-19999 (`HY096`), while the driver-specific blocks are
/// 1000-9999 and 20000 and above (`HYC00`).
fn range_error(info_type: SQLUSMALLINT) -> InfoError {
    if info_type < SQL_INFO_DRIVER_START || (10000..20000).contains(&info_type) {
        InfoError::Reserved
    } else {
        InfoError::Unsupported
    }
}

/// The ODBC 3.5 output format for a defined InfoType, or `None` when ODBC 3.5
/// does not define it. The numeric keys are the Windows SDK values, recorded
/// with the format in `docs/test-specs/phase-4/sql-get-info.md`; the output
/// format is the reference page's "Information Types" table.
fn defined_format(info_type: SQLUSMALLINT) -> Option<InfoFormat> {
    Some(match info_type {
        // Y/N character.
        11 | 19 | 20 | 21 | 25 | 27 | 36 | 37 | 73 | 87 | 90 | 103 | 111 | 113 | 10002 | 10003 => {
            InfoFormat::YesNo
        }
        // Other character.
        2 | 6 | 7 | 10 | 13 | 14 | 16 | 17 | 18 | 29 | 38 | 39 | 40 | 41 | 42 | 45 | 47 | 77
        | 89 | 94 | 171 | 10000 | 10004 => InfoFormat::Text,
        // SQLUSMALLINT.
        0 | 1 | 9 | 15 | 22 | 23 | 24 | 28 | 30 | 31 | 32 | 33 | 34 | 35 | 46 | 74 | 75 | 84
        | 85 | 88 | 93 | 97 | 98 | 99 | 100 | 101 | 106 | 107 | 114 | 116 | 10005 => {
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
/// including the ODBC 2.0 aliases that share an id. Only the values [`host_value`]
/// answers itself are overridable; a name outside this table is not an override.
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
    ("SQL_SQL92_PREDICATES", SQL_SQL92_PREDICATES),
];

/// The numeric InfoType a host-owned override name resolves to. The name is
/// matched ASCII case-insensitively; a name outside [`INFO_OVERRIDE_NAMES`] is
/// not an override.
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

/// True for values the driver owns and answers without a sidecar session.
/// The FFI adapter answers them on an allocated-but-unconnected DBC so the
/// Windows DM can classify the driver before `SQLConnect`; `SQL_ODBC_VER` is
/// also answerable after a later disconnect.
pub fn is_host_owned(info_type: SQLUSMALLINT) -> bool {
    host_value(info_type).is_some()
}

/// The values the driver owns; these never cross the process boundary.
fn host_value(info_type: SQLUSMALLINT) -> Option<InfoValue> {
    Some(match info_type {
        // Roadmap D17: one activity, also reported under its ODBC 2.0 alias
        // `SQL_ACTIVE_STATEMENTS` (the same ABI value).
        SQL_MAX_CONCURRENT_ACTIVITIES => InfoValue::SmallInt(1),
        SQL_DRIVER_NAME => InfoValue::Text("flex_odbc.dll".to_owned()),
        SQL_DRIVER_VER => InfoValue::Text(driver_version()),
        SQL_DRIVER_ODBC_VER => InfoValue::Text("03.50".to_owned()),
        // The reference implements `SQL_ODBC_VER` only in the Driver Manager;
        // a driver answers the default for a defined but inapplicable
        // other-character InfoType (empty string). It is the sole value
        // answerable without an open connection.
        SQL_ODBC_VER => InfoValue::Text(String::new()),
        // `SQLGetData` may read any column in any order.
        SQL_GETDATA_EXTENSIONS => {
            InfoValue::Integer(SQL_GD_ANY_COLUMN | SQL_GD_ANY_ORDER | SQL_GD_BLOCK)
        }
        _ => return capability_value(info_type),
    })
}

/// All character conversion targets the host can run through its SQL/C
/// conversion matrix plus the sidecar's ANSI `CAST` (`0xE00301`).
fn character_targets() -> SQLUINTEGER {
    SQL_CVT_CHAR
        | SQL_CVT_VARCHAR
        | SQL_CVT_LONGVARCHAR
        | SQL_CVT_WCHAR
        | SQL_CVT_WLONGVARCHAR
        | SQL_CVT_WVARCHAR
}

/// The exact numeric conversion targets (`0x601E`).
fn exact_numeric_targets() -> SQLUINTEGER {
    SQL_CVT_NUMERIC
        | SQL_CVT_DECIMAL
        | SQL_CVT_INTEGER
        | SQL_CVT_SMALLINT
        | SQL_CVT_TINYINT
        | SQL_CVT_BIGINT
}

/// The approximate numeric conversion targets (`0xE0`).
fn approximate_numeric_targets() -> SQLUINTEGER {
    SQL_CVT_FLOAT | SQL_CVT_REAL | SQL_CVT_DOUBLE
}

/// The temporal conversion targets (`0x38000`).
fn temporal_targets() -> SQLUINTEGER {
    SQL_CVT_DATE | SQL_CVT_TIME | SQL_CVT_TIMESTAMP
}

/// The conversion targets of an exact- or approximate-numeric or `BIT` source:
/// character, numeric, and `BIT` targets (`0xE073FF`).
fn numeric_source_targets() -> SQLUINTEGER {
    character_targets() | exact_numeric_targets() | approximate_numeric_targets() | SQL_CVT_BIT
}

/// The conversion targets of a character source: every numeric-family target
/// plus the temporal targets (`0xE3F3FF`).
fn character_source_targets() -> SQLUINTEGER {
    numeric_source_targets() | temporal_targets()
}

/// The conversion targets of a binary source: binary targets only
/// (`0x40C00`); the host conversion matrix defines no character cast from
/// `SQL_C_BINARY`.
fn binary_targets() -> SQLUINTEGER {
    SQL_CVT_BINARY | SQL_CVT_VARBINARY | SQL_CVT_LONGVARBINARY
}

/// The ANSI-sidecar capability defaults.
///
/// These are host-designed values (the SQL Server capture is a checklist and
/// its values are never matched): a folding client gets grouping, sorting,
/// conversion, function, interval, conformance, and catalog identity
/// capabilities the ANSI sidecar contract exercises. The composed bitmasks
/// are checked against the spec's hex literals by the unit tests.
fn capability_value(info_type: SQLUSMALLINT) -> Option<InfoValue> {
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
        SQL_MAX_IDENTIFIER_LEN => {
            InfoValue::SmallInt(descriptor::MAX_IDENTIFIER_LEN as SQLUSMALLINT)
        }
        SQL_MAX_CATALOG_NAME_LEN
        | SQL_MAX_SCHEMA_NAME_LEN
        | SQL_MAX_TABLE_NAME_LEN
        | SQL_MAX_COLUMN_NAME_LEN => {
            InfoValue::SmallInt(descriptor::MAX_IDENTIFIER_LEN as SQLUSMALLINT)
        }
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

/// The crate version in the `##.##.####` form ODBC specifies.
fn driver_version() -> String {
    let mut parts = env!("CARGO_PKG_VERSION").split('.');
    let major: u32 = parts
        .next()
        .and_then(|value| value.parse().ok())
        .unwrap_or(0);
    let minor: u32 = parts
        .next()
        .and_then(|value| value.parse().ok())
        .unwrap_or(0);
    let patch: u32 = parts
        .next()
        .and_then(|value| value.parse().ok())
        .unwrap_or(0);
    format!("{major:02}.{minor:02}.{patch:04}")
}

/// Ask the sidecar for a backend-specific value (`DBMS name/version`).
///
/// The value cannot change for a connection, so the first successful reply is
/// cached on the `Connection` and later calls reuse it without a request. A
/// failed call caches nothing, and disconnect clears the cache.
fn forward(dbc: &Connection, info_type: SQLUSMALLINT) -> Result<InfoValue, InfoError> {
    let cached = match info_type {
        SQL_DBMS_NAME => dbc.cached_dbms_name(),
        SQL_DBMS_VER => dbc.cached_dbms_version(),
        _ => None,
    };
    if let Some(text) = cached {
        return Ok(InfoValue::Text(text));
    }
    let env = handles::get_env(dbc.env()).ok_or(InfoError::NoEnvironment)?;
    match env.request_with_refresh(
        dbc,
        |connection_id| {
            request::Body::GetInfo(GetInfoRequest {
                connection_id,
                info_type: u32::from(info_type),
            })
        },
        dbc.attributes().connection_timeout(),
    ) {
        Ok(response::Body::GetInfo(reply)) if reply.success => match reply.value {
            Some(get_info_response::Value::Text(text)) => {
                match info_type {
                    SQL_DBMS_NAME => dbc.cache_dbms_name(&text),
                    SQL_DBMS_VER => dbc.cache_dbms_version(&text),
                    _ => {}
                }
                Ok(InfoValue::Text(text))
            }
            // Both values the host forwards are character strings; a numeric
            // value is a protocol mismatch.
            Some(get_info_response::Value::Number(_)) | None => Err(InfoError::Malformed),
        },
        Ok(response::Body::GetInfo(reply)) => Err(InfoError::Sidecar {
            state: reply.sql_state,
            message: reply.error_message,
            diagnostics: reply.diagnostics,
        }),
        Ok(_) => Err(InfoError::Malformed),
        Err(error) => Err(InfoError::Transport(error)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cursor_attribute_masks_gate_the_crc_bits_on_static_support() {
        let env = handles::alloc_env();
        let dbc = handles::alloc_dbc(env, handles::WireConnId::new(1)).expect("dbc");
        let connection = handles::get_dbc(dbc).expect("dbc");
        // A host-only environment advertises no static cursor, so the
        // forward-only pair keeps both CRC bits clear and the static pair is 0.
        assert_eq!(
            cursor_value(&connection, SQL_FORWARD_ONLY_CURSOR_ATTRIBUTES2),
            Some(InfoValue::Integer(
                SQL_CA2_READ_ONLY_CONCURRENCY | SQL_CA2_MAX_ROWS_SELECT | SQL_CA2_MAX_ROWS_CATALOG
            ))
        );
        assert_eq!(
            cursor_value(&connection, SQL_STATIC_CURSOR_ATTRIBUTES2),
            Some(InfoValue::Integer(0))
        );
        assert_eq!(
            handles::free(SQL_HANDLE_DBC, handles::to_handle(dbc.get())),
            SQL_SUCCESS
        );
        assert_eq!(
            handles::free(SQL_HANDLE_ENV, handles::to_handle(env.get())),
            SQL_SUCCESS
        );
    }

    #[test]
    fn only_the_static_cursor_advertises_lock_concurrency_with_set_pos() {
        let forward_only = forward_only_cursor_attributes2();
        assert_eq!(
            forward_only,
            SQL_CA2_READ_ONLY_CONCURRENCY | SQL_CA2_MAX_ROWS_SELECT | SQL_CA2_MAX_ROWS_CATALOG
        );
        assert_eq!(forward_only & SQL_CA2_LOCK_CONCURRENCY, 0);

        let static_with_set_pos = static_cursor_attributes2(true);
        assert_ne!(static_with_set_pos & SQL_CA2_LOCK_CONCURRENCY, 0);
        assert_ne!(static_with_set_pos & SQL_CA2_CRC_EXACT, 0);
        assert_eq!(
            static_with_set_pos & !SQL_CA2_LOCK_CONCURRENCY,
            forward_only | SQL_CA2_CRC_EXACT
        );
        assert_eq!(
            static_cursor_attributes2(false) & SQL_CA2_LOCK_CONCURRENCY,
            0
        );
    }

    #[test]
    fn driver_version_uses_the_odbc_field_widths() {
        assert_eq!(driver_version(), "00.01.0000");
    }

    #[test]
    fn host_values_cover_the_implemented_information_types() {
        assert_eq!(
            host_value(SQL_DRIVER_NAME),
            Some(InfoValue::Text("flex_odbc.dll".to_owned()))
        );
        assert_eq!(
            host_value(SQL_DRIVER_ODBC_VER),
            Some(InfoValue::Text("03.50".to_owned()))
        );
        assert_eq!(
            host_value(SQL_ODBC_VER),
            Some(InfoValue::Text(String::new()))
        );
        assert_eq!(
            host_value(SQL_MAX_CONCURRENT_ACTIVITIES),
            Some(InfoValue::SmallInt(1))
        );
        assert_eq!(
            host_value(SQL_ACTIVE_STATEMENTS),
            Some(InfoValue::SmallInt(1))
        );
        assert_eq!(
            host_value(SQL_GETDATA_EXTENSIONS),
            Some(InfoValue::Integer(7))
        );
        assert_eq!(host_value(SQL_DBMS_NAME), None);
        assert_eq!(host_value(9999), None);
    }

    #[test]
    fn numeric_widths_follow_the_information_type() {
        assert_eq!(InfoValue::SmallInt(1).numeric_width(), Some(2));
        assert_eq!(InfoValue::Integer(3).numeric_width(), Some(4));
        assert_eq!(
            InfoValue::Size(0).numeric_width(),
            Some(std::mem::size_of::<SQLULEN>())
        );
        assert_eq!(InfoValue::Text(String::new()).numeric_width(), None);
    }

    #[test]
    fn defined_information_types_take_their_default_format() {
        assert_eq!(defined_format(SQL_ROW_UPDATES), Some(InfoFormat::YesNo));
        assert_eq!(
            defined_format(SQL_SEARCH_PATTERN_ESCAPE),
            Some(InfoFormat::Text)
        );
        assert_eq!(
            defined_format(SQL_MAX_DRIVER_CONNECTIONS),
            Some(InfoFormat::SmallInt)
        );
        assert_eq!(
            defined_format(SQL_STRING_FUNCTIONS),
            Some(InfoFormat::Integer)
        );
        assert_eq!(defined_format(SQL_ASYNC_MODE), Some(InfoFormat::Integer));
        assert_eq!(defined_format(SQL_DRIVER_HDBC), Some(InfoFormat::Size));
        // Defined types that are host-owned or forwarded still carry a format.
        assert_eq!(defined_format(SQL_DRIVER_NAME), Some(InfoFormat::Text));
        assert_eq!(
            defined_format(SQL_GETDATA_EXTENSIONS),
            Some(InfoFormat::Integer)
        );
        assert_eq!(
            defined_format(SQL_MAX_CONCURRENT_ACTIVITIES),
            Some(InfoFormat::SmallInt)
        );
        assert_eq!(defined_format(SQL_DBMS_NAME), Some(InfoFormat::Text));
        assert_eq!(defined_format(SQL_DBMS_VER), Some(InfoFormat::Text));
    }

    #[test]
    fn wide_conversion_information_types_are_uint_bitmasks() {
        // SQL_CONVERT_WCHAR (122), SQL_CONVERT_WLONGVARCHAR (125), and
        // SQL_CONVERT_WVARCHAR (126) are SQLUINTEGER bitmasks from the ODBC
        // 3.0 block; as character sources they advertise the character-source
        // conversion mask.
        for info_type in [
            SQL_CONVERT_WCHAR,
            SQL_CONVERT_WLONGVARCHAR,
            SQL_CONVERT_WVARCHAR,
        ] {
            assert_eq!(defined_format(info_type), Some(InfoFormat::Integer));
            assert_eq!(
                host_value(info_type),
                Some(InfoValue::Integer(character_source_targets()))
            );
            assert_eq!(
                host_value(info_type).unwrap().numeric_width(),
                Some(std::mem::size_of::<SQLUINTEGER>())
            );
        }
    }

    #[test]
    fn catalog_matches_the_odbc_35_table() {
        let defined = (0..=u16::MAX)
            .filter(|info_type| defined_format(*info_type).is_some())
            .count();
        assert_eq!(defined, 181);
        // ODBC 3.8 types are outside the ODBC 3.5 catalog.
        assert_eq!(defined_format(10023), None);
        assert_eq!(defined_format(10024), None);
        assert_eq!(defined_format(10025), None);
    }

    #[test]
    fn undefined_information_types_split_into_reserved_and_driver_specific() {
        // ODBC-reserved blocks: 0-999 and 10000-19999.
        assert!(matches!(range_error(999), InfoError::Reserved));
        assert!(matches!(range_error(10023), InfoError::Reserved));
        assert!(matches!(range_error(19999), InfoError::Reserved));
        // Driver-specific blocks: 1000-9999 and 20000 and above.
        assert!(matches!(range_error(1000), InfoError::Unsupported));
        assert!(matches!(range_error(9999), InfoError::Unsupported));
        assert!(matches!(range_error(20000), InfoError::Unsupported));
        assert!(matches!(range_error(u16::MAX), InfoError::Unsupported));
    }

    #[test]
    fn capability_values_replace_the_inapplicable_default() {
        let expected = [
            (SQL_GROUP_BY, InfoValue::SmallInt(SQL_GB_NO_RELATION)),
            (SQL_MAX_COLUMNS_IN_GROUP_BY, InfoValue::SmallInt(64)),
            (SQL_MAX_COLUMNS_IN_ORDER_BY, InfoValue::SmallInt(64)),
            (SQL_MAX_COLUMNS_IN_SELECT, InfoValue::SmallInt(255)),
            (SQL_OJ_CAPABILITIES, InfoValue::Integer(63)),
            (SQL_COLUMN_ALIAS, InfoValue::Text("Y".to_owned())),
            (SQL_MAX_IDENTIFIER_LEN, InfoValue::SmallInt(128)),
            (SQL_IDENTIFIER_QUOTE_CHAR, InfoValue::Text("\"".to_owned())),
            (SQL_SQL92_RELATIONAL_JOIN_OPERATORS, InfoValue::Integer(346)),
            (SQL_SQL92_VALUE_EXPRESSIONS, InfoValue::Integer(15)),
            (SQL_CONVERT_FUNCTIONS, InfoValue::Integer(2)),
            (SQL_CONVERT_BIGINT, InfoValue::Integer(14_709_759)),
            (SQL_CONVERT_BINARY, InfoValue::Integer(265_216)),
            (SQL_CONVERT_BIT, InfoValue::Integer(14_709_759)),
            (SQL_CONVERT_CHAR, InfoValue::Integer(14_939_135)),
            (SQL_CONVERT_DATE, InfoValue::Integer(14_844_673)),
            (SQL_CONVERT_DECIMAL, InfoValue::Integer(14_709_759)),
            (SQL_CONVERT_DOUBLE, InfoValue::Integer(14_709_759)),
            (SQL_CONVERT_FLOAT, InfoValue::Integer(14_709_759)),
            (SQL_CONVERT_INTEGER, InfoValue::Integer(14_709_759)),
            (SQL_CONVERT_LONGVARCHAR, InfoValue::Integer(14_939_135)),
            (SQL_CONVERT_NUMERIC, InfoValue::Integer(14_709_759)),
            (SQL_CONVERT_REAL, InfoValue::Integer(14_709_759)),
            (SQL_CONVERT_SMALLINT, InfoValue::Integer(14_709_759)),
            (SQL_CONVERT_TIME, InfoValue::Integer(14_877_441)),
            (SQL_CONVERT_TIMESTAMP, InfoValue::Integer(14_910_209)),
            (SQL_CONVERT_TINYINT, InfoValue::Integer(14_709_759)),
            (SQL_CONVERT_VARBINARY, InfoValue::Integer(265_216)),
            (SQL_CONVERT_VARCHAR, InfoValue::Integer(14_939_135)),
            (SQL_CONVERT_LONGVARBINARY, InfoValue::Integer(265_216)),
            (SQL_CONVERT_WCHAR, InfoValue::Integer(14_939_135)),
            (SQL_CONVERT_INTERVAL_DAY_TIME, InfoValue::Integer(1_048_576)),
            (SQL_CONVERT_INTERVAL_YEAR_MONTH, InfoValue::Integer(524_288)),
            (SQL_CONVERT_WLONGVARCHAR, InfoValue::Integer(14_939_135)),
            (SQL_CONVERT_WVARCHAR, InfoValue::Integer(14_939_135)),
            (SQL_CONVERT_GUID, InfoValue::Integer(31_458_049)),
            (SQL_STRING_FUNCTIONS, InfoValue::Integer(6_225)),
            (SQL_NUMERIC_FUNCTIONS, InfoValue::Integer(4_200_993)),
            (SQL_TIMEDATE_FUNCTIONS, InfoValue::Integer(1_998_116)),
            (SQL_SYSTEM_FUNCTIONS, InfoValue::Integer(4)),
            (SQL_TIMEDATE_ADD_INTERVALS, InfoValue::Integer(350)),
            (SQL_TIMEDATE_DIFF_INTERVALS, InfoValue::Integer(350)),
            (
                SQL_ORDER_BY_COLUMNS_IN_SELECT,
                InfoValue::Text("N".to_owned()),
            ),
            (SQL_SQL_CONFORMANCE, InfoValue::Integer(1)),
            (SQL_ODBC_INTERFACE_CONFORMANCE, InfoValue::Integer(1)),
            (SQL_CATALOG_NAME, InfoValue::Text("Y".to_owned())),
            (SQL_CATALOG_NAME_SEPARATOR, InfoValue::Text(".".to_owned())),
            (SQL_CATALOG_LOCATION, InfoValue::SmallInt(SQL_CL_START)),
            (SQL_CATALOG_USAGE, InfoValue::Integer(5)),
            (SQL_SCHEMA_USAGE, InfoValue::Integer(5)),
            (SQL_MAX_CATALOG_NAME_LEN, InfoValue::SmallInt(128)),
            (SQL_MAX_SCHEMA_NAME_LEN, InfoValue::SmallInt(128)),
            (SQL_MAX_TABLE_NAME_LEN, InfoValue::SmallInt(128)),
            (SQL_MAX_COLUMN_NAME_LEN, InfoValue::SmallInt(128)),
            (SQL_CATALOG_TERM, InfoValue::Text("catalog".to_owned())),
            (SQL_SCHEMA_TERM, InfoValue::Text("schema".to_owned())),
            (SQL_TABLE_TERM, InfoValue::Text("table".to_owned())),
            (SQL_AGGREGATE_FUNCTIONS, InfoValue::Integer(SQL_AF_ALL)),
            (SQL_CORRELATION_NAME, InfoValue::SmallInt(SQL_CN_ANY)),
            (SQL_IDENTIFIER_CASE, InfoValue::SmallInt(SQL_IC_MIXED)),
            (
                SQL_QUOTED_IDENTIFIER_CASE,
                InfoValue::SmallInt(SQL_IC_SENSITIVE),
            ),
            (SQL_MULT_RESULT_SETS, InfoValue::Text("Y".to_owned())),
            (SQL_SEARCH_PATTERN_ESCAPE, InfoValue::Text("\\".to_owned())),
            (SQL_MAX_STATEMENT_LEN, InfoValue::Integer(33_521_664)),
            (
                SQL_SQL92_PREDICATES,
                InfoValue::Integer(SQL_SQL92_PREDICATES_ENTRY),
            ),
        ];
        assert_eq!(expected.len(), 65);
        for (info_type, value) in expected {
            assert_eq!(host_value(info_type), Some(value), "InfoType {info_type}");
        }
    }

    #[test]
    fn composed_conversion_masks_match_the_spec_literals() {
        assert_eq!(character_targets(), 0x00E0_0301);
        assert_eq!(exact_numeric_targets(), 0x0000_601E);
        assert_eq!(approximate_numeric_targets(), 0x0000_00E0);
        assert_eq!(numeric_source_targets(), 0x00E0_73FF);
        assert_eq!(character_source_targets(), 0x00E3_F3FF);
        assert_eq!(binary_targets(), 0x0004_0C00);
        assert_eq!(
            character_targets() | SQL_CVT_DATE | SQL_CVT_TIMESTAMP,
            0x00E2_8301
        );
        assert_eq!(
            character_targets() | SQL_CVT_TIME | SQL_CVT_TIMESTAMP,
            0x00E3_0301
        );
        assert_eq!(character_targets() | temporal_targets(), 0x00E3_8301);
        assert_eq!(character_targets() | SQL_CVT_GUID, 0x01E0_0301);
        assert_eq!(SQL_CVT_INTERVAL_DAY_TIME, 0x0010_0000);
        assert_eq!(SQL_CVT_INTERVAL_YEAR_MONTH, 0x0008_0000);
        assert_eq!(
            SQL_OJ_LEFT
                | SQL_OJ_RIGHT
                | SQL_OJ_FULL
                | SQL_OJ_NESTED
                | SQL_OJ_NOT_ORDERED
                | SQL_OJ_INNER,
            63
        );
        assert_eq!(
            SQL_SRJO_CROSS_JOIN
                | SQL_SRJO_FULL_OUTER_JOIN
                | SQL_SRJO_INNER_JOIN
                | SQL_SRJO_LEFT_OUTER_JOIN
                | SQL_SRJO_RIGHT_OUTER_JOIN,
            346
        );
        assert_eq!(
            SQL_SVE_CASE | SQL_SVE_CAST | SQL_SVE_COALESCE | SQL_SVE_NULLIF,
            15
        );
    }

    #[test]
    fn capability_values_are_host_owned_without_a_connection() {
        for info_type in [
            SQL_GROUP_BY,
            SQL_MAX_COLUMNS_IN_SELECT,
            SQL_OJ_CAPABILITIES,
            SQL_COLUMN_ALIAS,
            SQL_CONVERT_GUID,
            SQL_STRING_FUNCTIONS,
            SQL_SQL_CONFORMANCE,
            SQL_CATALOG_TERM,
        ] {
            assert!(
                is_host_owned(info_type),
                "InfoType {info_type} is host-owned"
            );
        }
        assert!(!is_host_owned(SQL_ROW_UPDATES));
        assert!(!is_host_owned(SQL_DBMS_NAME));

        // A host-owned value resolves without the environment, so an
        // allocated-but-never-connected DBC still returns it.
        let env = handles::alloc_env();
        let dbc = handles::alloc_dbc(env, handles::WireConnId::new(1)).expect("dbc");
        let connection = handles::get_dbc(dbc).expect("dbc");
        assert_eq!(
            get_info(&connection, SQL_STRING_FUNCTIONS).unwrap(),
            InfoValue::Integer(6_225)
        );
        assert_eq!(
            get_info(&connection, SQL_CATALOG_TERM).unwrap(),
            InfoValue::Text("catalog".to_owned())
        );
        assert_eq!(
            handles::free(SQL_HANDLE_DBC, handles::to_handle(dbc.get())),
            SQL_SUCCESS
        );
        assert_eq!(
            handles::free(SQL_HANDLE_ENV, handles::to_handle(env.get())),
            SQL_SUCCESS
        );
    }

    fn with_env_and_dbc(overrides: Vec<(SQLUSMALLINT, InfoValue)>, body: impl FnOnce(&Connection)) {
        let env = handles::alloc_env();
        handles::get_env(env)
            .expect("env")
            .install_info_overrides(overrides);
        let dbc = handles::alloc_dbc(env, handles::WireConnId::new(1)).expect("dbc");
        body(&handles::get_dbc(dbc).expect("dbc"));
        assert_eq!(
            handles::free(SQL_HANDLE_DBC, handles::to_handle(dbc.get())),
            SQL_SUCCESS
        );
        assert_eq!(
            handles::free(SQL_HANDLE_ENV, handles::to_handle(env.get())),
            SQL_SUCCESS
        );
    }

    #[test]
    fn sqlgetinfo_name_parses_to_info_type() {
        for (name, info_type) in INFO_OVERRIDE_NAMES {
            assert_eq!(override_info_type(name), Some(*info_type), "{name}");
        }

        // Exactly the host-owned set, with no id missing and no extra id.
        let host_owned: std::collections::BTreeSet<SQLUSMALLINT> = (0..=u16::MAX)
            .filter(|info_type| host_value(*info_type).is_some())
            .collect();
        let spelled: std::collections::BTreeSet<SQLUSMALLINT> =
            INFO_OVERRIDE_NAMES.iter().map(|(_, id)| *id).collect();
        assert_eq!(spelled, host_owned);
        assert_eq!(spelled.len(), 71);

        for name in [
            "SQL_NOT_A_REAL_NAME",
            "88",
            "GROUP_BY",
            "SQL_CL_START",
            "SQL_DBMS_NAME",
            "SQL_TXN_CAPABLE",
            "SQL_ROW_UPDATES",
        ] {
            assert_eq!(override_info_type(name), None, "{name}");
        }
    }

    #[test]
    fn numeric_payload_parses_at_the_information_type_width() {
        assert_eq!(
            parse_override("SQL_GROUP_BY", "0"),
            Some((SQL_GROUP_BY, InfoValue::SmallInt(0)))
        );
        assert_eq!(
            parse_override("SQL_GROUP_BY", "65535"),
            Some((SQL_GROUP_BY, InfoValue::SmallInt(u16::MAX)))
        );
        assert_eq!(
            parse_override("SQL_GETDATA_EXTENSIONS", "0"),
            Some((SQL_GETDATA_EXTENSIONS, InfoValue::Integer(0)))
        );
        assert_eq!(
            parse_override("SQL_GETDATA_EXTENSIONS", "4294967295"),
            Some((SQL_GETDATA_EXTENSIONS, InfoValue::Integer(u32::MAX)))
        );
        // No host-owned InfoType is SQLULEN today; the helper arm is complete.
        assert_eq!(
            parse_override_value(SQL_DRIVER_HDBC, "0"),
            Some(InfoValue::Size(0))
        );
        assert_eq!(
            parse_override_value(SQL_DRIVER_HDBC, "18446744073709551615"),
            Some(InfoValue::Size(u64::MAX as usize))
        );
        // Leading zeros are accepted.
        assert_eq!(
            parse_override("SQL_GROUP_BY", "0007"),
            Some((SQL_GROUP_BY, InfoValue::SmallInt(7)))
        );
    }

    #[test]
    fn numeric_payload_outside_the_width_is_malformed() {
        assert_eq!(parse_override("SQL_GROUP_BY", "65536"), None);
        assert_eq!(parse_override("SQL_GETDATA_EXTENSIONS", "4294967296"), None);
        assert_eq!(
            parse_override_value(SQL_DRIVER_HDBC, "18446744073709551616"),
            None
        );
    }

    #[test]
    fn override_takes_precedence_over_the_capability_default() {
        with_env_and_dbc(
            vec![
                (SQL_GROUP_BY, InfoValue::SmallInt(1)),
                (SQL_MAX_COLUMNS_IN_SELECT, InfoValue::SmallInt(100)),
                (SQL_STRING_FUNCTIONS, InfoValue::Integer(0)),
                (SQL_COLUMN_ALIAS, InfoValue::Text("N".to_owned())),
                (SQL_CATALOG_TERM, InfoValue::Text("katalog".to_owned())),
            ],
            |connection| {
                assert_eq!(
                    get_info(connection, SQL_GROUP_BY).unwrap(),
                    InfoValue::SmallInt(1)
                );
                assert_eq!(
                    get_info(connection, SQL_MAX_COLUMNS_IN_SELECT).unwrap(),
                    InfoValue::SmallInt(100)
                );
                assert_eq!(
                    get_info(connection, SQL_STRING_FUNCTIONS).unwrap(),
                    InfoValue::Integer(0)
                );
                assert_eq!(
                    get_info(connection, SQL_COLUMN_ALIAS).unwrap(),
                    InfoValue::Text("N".to_owned())
                );
                assert_eq!(
                    get_info(connection, SQL_CATALOG_TERM).unwrap(),
                    InfoValue::Text("katalog".to_owned())
                );
            },
        );
    }

    #[test]
    fn absent_override_keeps_every_built_in_value() {
        with_env_and_dbc(Vec::new(), |connection| {
            let mut host_owned = Vec::new();
            for info_type in 0..=u16::MAX {
                if let Some(built_in) = host_value(info_type) {
                    host_owned.push(info_type);
                    assert_eq!(
                        get_info(connection, info_type).unwrap(),
                        built_in,
                        "InfoType {info_type}"
                    );
                }
            }
            assert_eq!(host_owned.len(), 71);
            assert_eq!(
                get_info(connection, SQL_DRIVER_NAME).unwrap(),
                InfoValue::Text("flex_odbc.dll".to_owned())
            );
            assert_eq!(
                get_info(connection, SQL_ACTIVE_STATEMENTS).unwrap(),
                InfoValue::SmallInt(1)
            );
            assert_eq!(
                get_info(connection, SQL_STRING_FUNCTIONS).unwrap(),
                InfoValue::Integer(6_225)
            );
            assert_eq!(
                get_info(connection, SQL_CATALOG_TERM).unwrap(),
                InfoValue::Text("catalog".to_owned())
            );
        });
    }

    #[test]
    fn non_host_owned_names_are_ignored() {
        for name in [
            "SQL_DBMS_NAME",
            "SQL_ROW_UPDATES",
            "SQL_SCROLL_OPTIONS",
            "SQL_TXN_CAPABLE",
            "SQL_CURSOR_COMMIT_BEHAVIOR",
        ] {
            assert_eq!(
                override_info_type(name),
                None,
                "{name} is not an overridable InfoType"
            );
            assert_eq!(parse_override(name, "1"), None, "{name}");
        }

        // A connected path keeps the built-in/cursor value for each defined
        // non-host-owned value even if a map somehow carries one of these ids.
        // SQL_DBMS_NAME stays forwarded, so on a host-only environment it is an
        // I/O error rather than an override.
        with_env_and_dbc(
            vec![
                (SQL_DBMS_NAME, InfoValue::Text("ignored".to_owned())),
                (SQL_ROW_UPDATES, InfoValue::Text("Y".to_owned())),
                (SQL_SCROLL_OPTIONS, InfoValue::Integer(0)),
                (SQL_CURSOR_COMMIT_BEHAVIOR, InfoValue::SmallInt(0)),
            ],
            |connection| {
                connection.mark_connected();
                assert!(get_info(connection, SQL_DBMS_NAME).is_err());
                assert_eq!(
                    get_info(connection, SQL_ROW_UPDATES).unwrap(),
                    InfoValue::Text("N".to_owned())
                );
                assert_eq!(
                    get_info(connection, SQL_SCROLL_OPTIONS).unwrap(),
                    InfoValue::Integer(SQL_SO_FORWARD_ONLY)
                );
                // SQL_TXN_CAPABLE (26) is defined but has no override name.
                assert_eq!(get_info(connection, 26).unwrap(), InfoValue::Integer(0));
                assert_eq!(
                    get_info(connection, SQL_CURSOR_COMMIT_BEHAVIOR).unwrap(),
                    InfoValue::SmallInt(SQL_CB_PRESERVE)
                );
            },
        );
    }

    #[test]
    fn override_resolves_on_an_allocated_but_unconnected_dbc() {
        with_env_and_dbc(
            vec![
                (SQL_GROUP_BY, InfoValue::SmallInt(1)),
                (SQL_DRIVER_ODBC_VER, InfoValue::Text("03.60".to_owned())),
                (SQL_ODBC_VER, InfoValue::Text("override".to_owned())),
            ],
            |connection| {
                assert_eq!(
                    get_info(connection, SQL_GROUP_BY).unwrap(),
                    InfoValue::SmallInt(1)
                );
                assert_eq!(
                    get_info(connection, SQL_DRIVER_ODBC_VER).unwrap(),
                    InfoValue::Text("03.60".to_owned())
                );
                assert_eq!(
                    get_info(connection, SQL_ODBC_VER).unwrap(),
                    InfoValue::Text("override".to_owned())
                );
            },
        );
    }

    #[test]
    fn override_does_not_change_the_output_format() {
        assert_eq!(defined_format(SQL_GROUP_BY), Some(InfoFormat::SmallInt));
        assert_eq!(defined_format(SQL_CATALOG_TERM), Some(InfoFormat::Text));
        let parsed = parse_override("SQL_GROUP_BY", "7").expect("override");
        assert_eq!(parsed.1.numeric_width(), Some(2));
        let text = parse_override("SQL_CATALOG_TERM", "katalog").expect("override");
        assert_eq!(text.1, InfoValue::Text("katalog".to_owned()));
        assert_eq!(text.1.numeric_width(), None);
        assert_eq!(
            InfoValue::SmallInt(7).numeric_width(),
            Some(std::mem::size_of::<SQLUSMALLINT>())
        );
    }
}
