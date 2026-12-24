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

use std::collections::{BTreeMap, BTreeSet};

use flex_odbc_proto::{
    Diagnostic, GetInfoRequest, GetInfoValue, get_info_response, get_info_value, request, response,
};

use crate::error::IpcError;
use crate::odbc::handles::Connection;
use crate::odbc::statement_text::MAX_STATEMENT_UNITS;
use crate::odbc::*;
use crate::sidecar::SidecarCapabilities;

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
    /// The connection's environment is unavailable (`08S01`).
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
    if let Some(value) = parameter_array_value(dbc, info_type) {
        return Ok(value);
    }
    match info_type {
        SQL_DBMS_NAME | SQL_DBMS_VER => forward(dbc, info_type),
        SQL_TXN_CAPABLE => txn_capable(dbc),
        SQL_USER_NAME => user_name(dbc),
        // The connection's stored server name, recorded at the connect attempt;
        // empty when unknown. It is host-owned and never crosses the wire.
        SQL_DATA_SOURCE_NAME => Ok(InfoValue::Text(dbc.server_name())),
        _ => match defined_format(info_type) {
            // A per-driver `ODBCINST.INI` override replaces only the value; the
            // InfoType's classification, format, and availability are
            // unchanged. It is consulted before the hello advertisement, the
            // host-owned value, and the default, so it reaches every defined
            // InfoType the driver answers (ADR 0028).
            Some(format) => Ok(dbc
                .info_override(info_type)
                .or_else(|| dbc.advertised_info(info_type))
                .or_else(|| host_value(info_type))
                .unwrap_or_else(|| format.default_value())),
            None => Err(range_error(info_type)),
        },
    }
}

/// Whether resolving `info_type` on this connection would send a sidecar
/// `get_info` request. Used by the asynchronous in-flight gate so host-local
/// values remain callable while the data round-trip slot is occupied.
pub fn would_request(dbc: &Connection, info_type: SQLUSMALLINT) -> bool {
    if cursor_value(dbc, info_type).is_some() || parameter_array_value(dbc, info_type).is_some() {
        return false;
    }
    match info_type {
        SQL_DBMS_NAME => dbc.cached_dbms_name().is_none(),
        SQL_DBMS_VER => dbc.cached_dbms_version().is_none(),
        SQL_TXN_CAPABLE => {
            dbc.info_override(SQL_TXN_CAPABLE).is_none()
                && dbc.capabilities().supports_txn_capable
                && dbc.cached_txn_capable().is_none()
        }
        SQL_USER_NAME => {
            dbc.info_override(SQL_USER_NAME).is_none()
                && dbc.capabilities().supports_user_name
                && dbc.cached_user_name().is_none()
        }
        _ => false,
    }
}

/// The `SQL_CA2_*` mask a forward-only cursor reports. Positioned updates need
/// a static snapshot, so it never advertises `SQL_CA2_LOCK_CONCURRENCY`
/// (ADR 0010 decision 13).
fn forward_only_cursor_attributes2() -> SQLUINTEGER {
    SQL_CA2_READ_ONLY_CONCURRENCY | SQL_CA2_MAX_ROWS_SELECT | SQL_CA2_MAX_ROWS_CATALOG
}

/// `SQL_STATIC_CURSOR_ATTRIBUTES1` for the sidecar's effective capabilities
/// (ADR 0010 section 8, ADR 0040).
fn static_cursor_attributes1(capabilities: &SidecarCapabilities) -> SQLUINTEGER {
    if !capabilities.supports_static_cursor {
        return 0;
    }
    let bookmarks_supported = capabilities.bookmarks();
    let set_pos_supported = capabilities.supports_set_pos;
    SQL_CA1_NEXT
        | SQL_CA1_ABSOLUTE
        | SQL_CA1_RELATIVE
        | SQL_CA1_POS_POSITION
        | if bookmarks_supported {
            SQL_CA1_BOOKMARK
        } else {
            0
        }
        | if set_pos_supported {
            SQL_CA1_POS_UPDATE
                | SQL_CA1_POS_DELETE
                | SQL_CA1_POS_REFRESH
                | SQL_CA1_LOCK_NO_CHANGE
                | SQL_CA1_LOCK_EXCLUSIVE
                | SQL_CA1_LOCK_UNLOCK
        } else {
            0
        }
        | if capabilities.bulk_write() {
            SQL_CA1_BULK_ADD
        } else {
            0
        }
        | if capabilities.bulk_by_bookmark_write() {
            SQL_CA1_BULK_UPDATE_BY_BOOKMARK | SQL_CA1_BULK_DELETE_BY_BOOKMARK
        } else {
            0
        }
        | if capabilities.bulk_by_bookmark_read() {
            SQL_CA1_BULK_FETCH_BY_BOOKMARK
        } else {
            0
        }
}

/// `SQL_STATIC_CURSOR_ATTRIBUTES2`: the forward-only base plus the exact-CRC
/// bit, and lock concurrency plus update/delete sensitivity when positioned
/// updates are supported.
fn static_cursor_attributes2(set_pos_supported: bool) -> SQLUINTEGER {
    forward_only_cursor_attributes2()
        | SQL_CA2_CRC_EXACT
        | if set_pos_supported {
            SQL_CA2_LOCK_CONCURRENCY | SQL_CA2_SENSITIVITY_UPDATES | SQL_CA2_SENSITIVITY_DELETIONS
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
    let capabilities = dbc.capabilities();
    let static_supported = capabilities.supports_static_cursor;
    let bookmarks_supported = static_supported && capabilities.bookmarks();
    let set_pos_supported = static_supported && capabilities.supports_set_pos;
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
    let cursor_attributes1 = static_cursor_attributes1(&capabilities);
    let forward_only_bits = forward_only_cursor_attributes2();
    let static_attributes2 = static_cursor_attributes2(set_pos_supported);
    Some(match info_type {
        SQL_SCROLL_OPTIONS => InfoValue::Integer(SQL_SO_FORWARD_ONLY | static_bits),
        SQL_SCROLL_CONCURRENCY => InfoValue::Integer(
            SQL_SCCO_READ_ONLY | if set_pos_supported { SQL_SCCO_LOCK } else { 0 },
        ),
        SQL_FETCH_DIRECTION => InfoValue::Integer(fetch_direction),
        SQL_STATIC_SENSITIVITY => InfoValue::Integer(if set_pos_supported {
            SQL_SS_UPDATES | SQL_SS_DELETIONS
        } else {
            0
        }),
        SQL_ROW_UPDATES => InfoValue::Text(if set_pos_supported { "Y" } else { "N" }.to_owned()),
        SQL_FORWARD_ONLY_CURSOR_ATTRIBUTES1 => InfoValue::Integer(SQL_CA1_NEXT),
        SQL_FORWARD_ONLY_CURSOR_ATTRIBUTES2 => InfoValue::Integer(forward_only_bits),
        SQL_STATIC_CURSOR_ATTRIBUTES1 => InfoValue::Integer(cursor_attributes1),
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

/// The connection-scoped parameter-array values (ADR 0029).
///
/// The host reports the batch mode when the connected sidecar advertised
/// `supports_parameter_arrays` and the reference default 0 otherwise. They are
/// not in [`host_value`], so they require an open connection (`08003` before
/// connect or after disconnect).
fn parameter_array_value(dbc: &Connection, info_type: SQLUSMALLINT) -> Option<InfoValue> {
    let supported = dbc.capabilities().supports_parameter_arrays;
    Some(match info_type {
        SQL_PARAM_ARRAY_ROW_COUNTS => {
            InfoValue::Integer(if supported { SQL_PARC_BATCH } else { 0 })
        }
        SQL_PARAM_ARRAY_SELECTS => InfoValue::Integer(if supported { SQL_PAS_BATCH } else { 0 }),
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
/// including the ODBC 2.0 aliases that share an id. The values [`host_value`]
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

/// True for values the driver owns and answers without a sidecar session.
/// The FFI adapter answers them on an allocated-but-unconnected DBC so the
/// Windows DM can classify the driver before `SQLConnect`; `SQL_ODBC_VER` is
/// also answerable after a later disconnect.
pub fn is_host_owned(info_type: SQLUSMALLINT) -> bool {
    info_type == SQL_DATA_SOURCE_NAME || host_value(info_type).is_some()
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
        // `SQLGetData` may read any column in any order and streamed output
        // parameters.
        SQL_GETDATA_EXTENSIONS => InfoValue::Integer(
            SQL_GD_ANY_COLUMN | SQL_GD_ANY_ORDER | SQL_GD_BLOCK | SQL_GD_OUTPUT_PARAMS,
        ),
        // Statement-level asynchronous execution (polling and SQLCompleteAsync).
        SQL_ASYNC_MODE => InfoValue::Integer(SQL_AM_STATEMENT),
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

/// The maximum UTF-8 byte length of an advertised character value.
const MAX_ADVERTISED_TEXT_BYTES: usize = 128;

/// Whether `info_type` is in the 61-id advertisable set: every capability
/// value except the four ids the hello advertisement excludes (ADR 0028).
fn advertisable_info_type(info_type: SQLUSMALLINT) -> bool {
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
            if name_len_id && number > descriptor::MAX_IDENTIFIER_LEN as SQLUSMALLINT {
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
    let env = dbc.env();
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

/// Resolve `SQL_TXN_CAPABLE` (ADR 0027).
///
/// The per-driver override is consulted before the sidecar value and the
/// fallback on every call. Without the sidecar's `supports_txn_capable` bit the
/// host answers `SQL_TC_NONE` without a request. With the bit, the first
/// successful reply is cached on the connection and reused; a failure or
/// malformed reply caches nothing.
fn txn_capable(dbc: &Connection) -> Result<InfoValue, InfoError> {
    if let Some(value) = dbc.info_override(SQL_TXN_CAPABLE) {
        return Ok(value);
    }
    if !dbc.capabilities().supports_txn_capable {
        return Ok(InfoValue::SmallInt(SQL_TC_NONE));
    }
    if let Some(value) = dbc.cached_txn_capable() {
        return Ok(InfoValue::SmallInt(value));
    }
    let env = dbc.env();
    match env.request_with_refresh(
        dbc,
        |connection_id| {
            request::Body::GetInfo(GetInfoRequest {
                connection_id,
                info_type: u32::from(SQL_TXN_CAPABLE),
            })
        },
        dbc.attributes().connection_timeout(),
    ) {
        Ok(response::Body::GetInfo(reply)) if reply.success => match reply.value {
            Some(get_info_response::Value::Number(number)) => {
                let value = SQLUSMALLINT::try_from(number)
                    .ok()
                    .filter(|value| *value <= SQL_TC_DDL_IGNORE)
                    .ok_or(InfoError::Malformed)?;
                dbc.cache_txn_capable(value);
                Ok(InfoValue::SmallInt(value))
            }
            Some(get_info_response::Value::Text(_)) | None => Err(InfoError::Malformed),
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

/// Resolve `SQL_USER_NAME` (ADR 0037).
///
/// The per-driver override is consulted before the sidecar value and the
/// fallback on every call. Without the sidecar's `supports_user_name` bit the
/// host answers the reference's inapplicable-default empty string without a
/// request. With the bit, the first successful reply is cached on the
/// connection and reused; a failure or malformed reply caches nothing.
fn user_name(dbc: &Connection) -> Result<InfoValue, InfoError> {
    if let Some(value) = dbc.info_override(SQL_USER_NAME) {
        return Ok(value);
    }
    if !dbc.capabilities().supports_user_name {
        return Ok(InfoValue::Text(String::new()));
    }
    if let Some(value) = dbc.cached_user_name() {
        return Ok(InfoValue::Text(value));
    }
    let env = dbc.env();
    match env.request_with_refresh(
        dbc,
        |connection_id| {
            request::Body::GetInfo(GetInfoRequest {
                connection_id,
                info_type: u32::from(SQL_USER_NAME),
            })
        },
        dbc.attributes().connection_timeout(),
    ) {
        Ok(response::Body::GetInfo(reply)) if reply.success => match reply.value {
            Some(get_info_response::Value::Text(text)) => {
                dbc.cache_user_name(&text);
                Ok(InfoValue::Text(text))
            }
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
    use crate::odbc::handles;
    use std::cell::RefCell;
    use std::path::{Path, PathBuf};
    use std::sync::{Arc, Mutex};

    use flex_odbc_proto::grpc::sidecar_server::Sidecar as SidecarService;
    use flex_odbc_proto::tonic::codegen::async_trait;
    use flex_odbc_proto::tonic::{Request as TonicRequest, Response as TonicResponse, Status};
    use flex_odbc_proto::{
        AttributeResponse, AuthConfigResponse, GetInfoResponse, HelloResponse, OperationResponse,
        OperationStatus, Request, Response, request, response,
    };

    use crate::config::test_support::TestDriverKey;
    use crate::config::{
        REGISTRY_PROTOCOL_TYPE, REGISTRY_SQL_DIALECT, REGISTRY_TRANSPORT_ENDPOINT,
        REGISTRY_TRANSPORT_TLS_SERVER_NAME, REGISTRY_TRANSPORT_TOKEN_FILE,
    };
    use crate::ipc::PROTOCOL_VERSION;
    use crate::ipc::grpc::test_support::TestServer;
    use crate::ipc::trust_roots::TrustRootsGuard;
    use crate::odbc::ffi::{
        SQLAllocHandle, SQLDisconnect, SQLFreeHandle, SQLGetFunctions, SQLGetInfo, SQLGetTypeInfo,
        SQLNativeSql, SQLSetStmtAttr,
    };
    use crate::odbc::type_info::SQL_ALL_TYPES;
    use crate::platform::registry;
    use crate::sidecar::{Sidecar, SidecarCapabilities};
    use crate::sync::MutexExt;
    use crate::test_certs::TlsIdentity;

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
        assert_ne!(static_with_set_pos & SQL_CA2_SENSITIVITY_UPDATES, 0);
        assert_ne!(static_with_set_pos & SQL_CA2_SENSITIVITY_DELETIONS, 0);
        assert_eq!(
            static_with_set_pos
                & !(SQL_CA2_LOCK_CONCURRENCY
                    | SQL_CA2_SENSITIVITY_UPDATES
                    | SQL_CA2_SENSITIVITY_DELETIONS),
            forward_only | SQL_CA2_CRC_EXACT
        );
        assert_eq!(
            static_cursor_attributes2(false),
            forward_only | SQL_CA2_CRC_EXACT
        );
    }

    fn bulk_capabilities(
        static_cursor: bool,
        bulk: bool,
        set_pos: bool,
        bookmarks: bool,
    ) -> SidecarCapabilities {
        SidecarCapabilities {
            supports_static_cursor: static_cursor,
            supports_bulk_operations: bulk,
            supports_set_pos: set_pos,
            supports_bookmarks: bookmarks,
            ..SidecarCapabilities::default()
        }
    }

    #[test]
    fn get_info_static_cursor_bulk_bits() {
        const BASE: SQLUINTEGER = SQL_CA1_NEXT | SQL_CA1_ABSOLUTE | SQL_CA1_RELATIVE;
        const BOOKMARK: SQLUINTEGER = SQL_CA1_BOOKMARK;
        const POS: SQLUINTEGER = SQL_CA1_POS_UPDATE
            | SQL_CA1_POS_DELETE
            | SQL_CA1_POS_REFRESH
            | SQL_CA1_LOCK_NO_CHANGE
            | SQL_CA1_LOCK_EXCLUSIVE
            | SQL_CA1_LOCK_UNLOCK;
        const BULK_ALL: SQLUINTEGER = SQL_CA1_BULK_ADD
            | SQL_CA1_BULK_UPDATE_BY_BOOKMARK
            | SQL_CA1_BULK_DELETE_BY_BOOKMARK
            | SQL_CA1_BULK_FETCH_BY_BOOKMARK;
        assert_eq!(
            BULK_ALL,
            SQL_CA1_BULK_ADD
                | SQL_CA1_BULK_UPDATE_BY_BOOKMARK
                | SQL_CA1_BULK_DELETE_BY_BOOKMARK
                | SQL_CA1_BULK_FETCH_BY_BOOKMARK
        );

        // Bulk mode: all four bulk bits, with the bookmark and positioned-update
        // bits.
        assert_eq!(
            static_cursor_attributes1(&bulk_capabilities(true, true, true, true)),
            BASE | SQL_CA1_POS_POSITION | BOOKMARK | POS | BULK_ALL
        );
        // Bulk without positioned updates: POS_POSITION plus only
        // SQL_FETCH_BY_BOOKMARK (0x80000).
        assert_eq!(
            static_cursor_attributes1(&bulk_capabilities(true, true, false, true)),
            BASE | SQL_CA1_POS_POSITION | BOOKMARK | SQL_CA1_BULK_FETCH_BY_BOOKMARK
        );
        // Without bookmarks only SQL_CA1_BULK_ADD (0x10000).
        assert_eq!(
            static_cursor_attributes1(&bulk_capabilities(true, true, true, false)),
            BASE | SQL_CA1_POS_POSITION | POS | SQL_CA1_BULK_ADD
        );
        // Default, set-pos-only, and no-static advertise no bulk bits.
        for capabilities in [
            bulk_capabilities(true, false, false, true),
            bulk_capabilities(true, false, true, true),
            bulk_capabilities(false, true, true, true),
        ] {
            assert_eq!(
                static_cursor_attributes1(&capabilities) & BULK_ALL,
                0,
                "{capabilities:?}"
            );
        }
    }

    #[test]
    fn get_info_effective_bulk_capability_matrix() {
        const BASE: SQLUINTEGER = SQL_CA1_NEXT | SQL_CA1_ABSOLUTE | SQL_CA1_RELATIVE;
        const BOOKMARK: SQLUINTEGER = SQL_CA1_BOOKMARK;
        const POS: SQLUINTEGER = SQL_CA1_POS_UPDATE
            | SQL_CA1_POS_DELETE
            | SQL_CA1_POS_REFRESH
            | SQL_CA1_LOCK_NO_CHANGE
            | SQL_CA1_LOCK_EXCLUSIVE
            | SQL_CA1_LOCK_UNLOCK;
        for static_cursor in [false, true] {
            for bulk in [false, true] {
                for set_pos in [false, true] {
                    for bookmarks in [false, true] {
                        let capabilities =
                            bulk_capabilities(static_cursor, bulk, set_pos, bookmarks);
                        let read = static_cursor && bulk;
                        let write = read && set_pos;
                        let bookmark_gate = static_cursor && bookmarks;
                        assert_eq!(capabilities.bulk_read(), read);
                        assert_eq!(capabilities.bulk_write(), write);
                        assert_eq!(capabilities.bulk_by_bookmark_read(), read && bookmark_gate);
                        assert_eq!(
                            capabilities.bulk_by_bookmark_write(),
                            write && bookmark_gate
                        );
                        let expected = if static_cursor {
                            BASE | SQL_CA1_POS_POSITION
                                | if bookmarks { BOOKMARK } else { 0 }
                                | if set_pos { POS } else { 0 }
                                | if write { SQL_CA1_BULK_ADD } else { 0 }
                                | if write && bookmark_gate {
                                    SQL_CA1_BULK_UPDATE_BY_BOOKMARK
                                        | SQL_CA1_BULK_DELETE_BY_BOOKMARK
                                } else {
                                    0
                                }
                                | if read && bookmark_gate {
                                    SQL_CA1_BULK_FETCH_BY_BOOKMARK
                                } else {
                                    0
                                }
                        } else {
                            0
                        };
                        assert_eq!(
                            static_cursor_attributes1(&capabilities),
                            expected,
                            "static={static_cursor} bulk={bulk} set_pos={set_pos} bookmarks={bookmarks}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn driver_version_uses_the_odbc_field_widths() {
        assert_eq!(driver_version(), "00.01.0001");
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
            Some(InfoValue::Integer(23))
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
        with_env_and_dbc_advertised(overrides, &[], body);
    }

    fn with_env_and_dbc_advertised(
        overrides: Vec<(SQLUSMALLINT, InfoValue)>,
        advertised: &[GetInfoValue],
        body: impl FnOnce(&Connection),
    ) {
        let env = handles::alloc_env();
        let environment = handles::get_env(env).expect("env");
        environment.install_info_overrides(overrides);
        environment.install_advertised_info_values(true, advertised);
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

    fn advertised_number(info_type: SQLUSMALLINT, number: u64) -> GetInfoValue {
        GetInfoValue {
            info_type: u32::from(info_type),
            value: Some(get_info_value::Value::Number(number)),
        }
    }

    fn advertised_text(info_type: SQLUSMALLINT, text: &str) -> GetInfoValue {
        GetInfoValue {
            info_type: u32::from(info_type),
            value: Some(get_info_value::Value::Text(text.to_owned())),
        }
    }

    #[test]
    fn sqlgetinfo_name_parses_to_info_type() {
        for (name, info_type) in INFO_OVERRIDE_NAMES {
            assert_eq!(override_info_type(name), Some(*info_type), "{name}");
        }

        // Exactly the host-owned set plus the forwarded SQL_TXN_CAPABLE and
        // SQL_USER_NAME, with no id missing and no extra id.
        let host_owned: std::collections::BTreeSet<SQLUSMALLINT> = (0..=u16::MAX)
            .filter(|info_type| host_value(*info_type).is_some())
            .collect();
        let spelled: std::collections::BTreeSet<SQLUSMALLINT> =
            INFO_OVERRIDE_NAMES.iter().map(|(_, id)| *id).collect();
        let mut expected = host_owned;
        expected.insert(SQL_TXN_CAPABLE);
        expected.insert(SQL_USER_NAME);
        assert_eq!(spelled, expected);
        assert_eq!(spelled.len(), 74);
        assert_eq!(INFO_OVERRIDE_NAMES.len(), 79);
        assert_eq!(override_info_type("SQL_USER_NAME"), Some(SQL_USER_NAME));

        for name in [
            "SQL_NOT_A_REAL_NAME",
            "88",
            "GROUP_BY",
            "SQL_CL_START",
            "SQL_DBMS_NAME",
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
            assert_eq!(host_owned.len(), 72);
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
                // SQL_TXN_CAPABLE (46) is not host-owned; without the sidecar
                // bit it falls back to SQL_TC_NONE.
                assert_eq!(
                    get_info(connection, SQL_TXN_CAPABLE).unwrap(),
                    InfoValue::SmallInt(SQL_TC_NONE)
                );
                // SQL_DEFAULT_TXN_ISOLATION (26) stays a plain SQLUINTEGER
                // default.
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

    #[test]
    fn advertisable_set_is_the_61_capability_ids_minus_four() {
        use std::collections::BTreeSet;

        let capability: BTreeSet<SQLUSMALLINT> = (0..=u16::MAX)
            .filter(|info_type| capability_value(*info_type).is_some())
            .collect();
        let advertisable: BTreeSet<SQLUSMALLINT> = (0..=u16::MAX)
            .filter(|info_type| advertisable_info_type(*info_type))
            .collect();
        let excluded = [
            SQL_MAX_IDENTIFIER_LEN,
            SQL_MAX_STATEMENT_LEN,
            SQL_SQL_CONFORMANCE,
            SQL_ODBC_INTERFACE_CONFORMANCE,
        ];
        assert_eq!(capability.len(), 65);
        assert_eq!(advertisable.len(), 61);
        let excluded_set: BTreeSet<SQLUSMALLINT> = excluded.iter().copied().collect();
        assert_eq!(
            advertisable,
            capability
                .difference(&excluded_set)
                .copied()
                .collect::<BTreeSet<_>>()
        );
        for info_type in &advertisable {
            assert!(
                is_host_owned(*info_type),
                "advertisable InfoType {info_type} is host-owned"
            );
        }
        for info_type in [
            SQL_DRIVER_NAME,
            SQL_DRIVER_VER,
            SQL_DRIVER_ODBC_VER,
            SQL_ODBC_VER,
            SQL_MAX_CONCURRENT_ACTIVITIES,
            SQL_GETDATA_EXTENSIONS,
            SQL_DBMS_NAME,
            SQL_DBMS_VER,
            SQL_ROW_UPDATES,
            SQL_SCROLL_OPTIONS,
            SQL_TXN_CAPABLE,
            999,
            1000,
            20000,
        ] {
            assert!(
                !advertisable_info_type(info_type),
                "InfoType {info_type} is not advertisable"
            );
        }
    }

    #[test]
    fn advertised_values_validate_per_format_and_width() {
        let accepted =
            |entry: GetInfoValue| advertised_info_values(true, std::slice::from_ref(&entry));

        // Text/Number variant must match the InfoType's format.
        assert!(accepted(advertised_text(SQL_GROUP_BY, "1")).is_empty());
        assert!(accepted(advertised_number(SQL_CATALOG_TERM, 1)).is_empty());

        // Oneof presence is required.
        let missing = GetInfoValue {
            info_type: u32::from(SQL_GROUP_BY),
            value: None,
        };
        assert!(accepted(missing).is_empty());

        // SmallInt width.
        assert_eq!(
            accepted(advertised_number(SQL_GROUP_BY, u64::from(u16::MAX))).get(&SQL_GROUP_BY),
            Some(&InfoValue::SmallInt(SQLUSMALLINT::MAX))
        );
        assert!(accepted(advertised_number(SQL_GROUP_BY, 65_536)).is_empty());

        // Integer width.
        assert_eq!(
            accepted(advertised_number(SQL_STRING_FUNCTIONS, u64::from(u32::MAX)))
                .get(&SQL_STRING_FUNCTIONS),
            Some(&InfoValue::Integer(SQLUINTEGER::MAX))
        );
        assert!(
            accepted(advertised_number(
                SQL_STRING_FUNCTIONS,
                u64::from(u32::MAX) + 1
            ))
            .is_empty()
        );

        // Y/N values are exactly uppercase "Y" or "N".
        for text in ["Y", "N"] {
            assert_eq!(
                accepted(advertised_text(SQL_COLUMN_ALIAS, text)).get(&SQL_COLUMN_ALIAS),
                Some(&InfoValue::Text(text.to_owned()))
            );
        }
        for text in ["y", "n", "yes", "", " Y"] {
            assert!(
                accepted(advertised_text(SQL_COLUMN_ALIAS, text)).is_empty(),
                "{text:?} is not a Y/N value"
            );
        }

        // Text is capped at 128 UTF-8 bytes, not characters.
        let text_128 = "x".repeat(128);
        assert_eq!(
            accepted(advertised_text(SQL_CATALOG_TERM, &text_128)).get(&SQL_CATALOG_TERM),
            Some(&InfoValue::Text(text_128.clone()))
        );
        assert!(accepted(advertised_text(SQL_CATALOG_TERM, &"x".repeat(129))).is_empty());
        let multibyte_128 = "é".repeat(64);
        assert_eq!(multibyte_128.len(), 128);
        assert!(
            accepted(advertised_text(SQL_CATALOG_TERM, &multibyte_128))
                .contains_key(&SQL_CATALOG_TERM)
        );
        assert!(accepted(advertised_text(SQL_CATALOG_TERM, &"é".repeat(65))).is_empty());

        // The four name-length ids are capped at MAX_IDENTIFIER_LEN (128).
        for info_type in [
            SQL_MAX_CATALOG_NAME_LEN,
            SQL_MAX_SCHEMA_NAME_LEN,
            SQL_MAX_TABLE_NAME_LEN,
            SQL_MAX_COLUMN_NAME_LEN,
        ] {
            assert_eq!(
                accepted(advertised_number(
                    info_type,
                    descriptor::MAX_IDENTIFIER_LEN as u64
                ))
                .get(&info_type),
                Some(&InfoValue::SmallInt(
                    descriptor::MAX_IDENTIFIER_LEN as SQLUSMALLINT
                ))
            );
            assert!(accepted(advertised_number(info_type, 129)).is_empty());
        }
    }

    #[test]
    fn advertised_values_gate_on_the_response_bit_and_accept_presence() {
        assert!(
            advertised_info_values(false, &[advertised_number(SQL_GROUP_BY, 1)]).is_empty(),
            "a false or absent response bit ignores the list in full"
        );
        assert!(advertised_info_values(true, &[]).is_empty());

        let map = advertised_info_values(
            true,
            &[
                advertised_number(SQL_GROUP_BY, 0),
                advertised_text(SQL_CATALOG_TERM, ""),
            ],
        );
        assert_eq!(map.get(&SQL_GROUP_BY), Some(&InfoValue::SmallInt(0)));
        assert_eq!(
            map.get(&SQL_CATALOG_TERM),
            Some(&InfoValue::Text(String::new()))
        );
    }

    #[test]
    fn advertised_values_ignore_non_advertisable_ids() {
        let entries = [
            advertised_number(SQL_TXN_CAPABLE, 4),
            advertised_number(SQL_SQL_CONFORMANCE, 0),
            advertised_number(SQL_ODBC_INTERFACE_CONFORMANCE, 0),
            advertised_text(SQL_DRIVER_NAME, "advertised.dll"),
            advertised_number(SQL_DRIVER_NAME, 1),
            advertised_text(SQL_DBMS_NAME, "db"),
            advertised_number(SQL_MAX_STATEMENT_LEN, 1),
            advertised_number(SQL_MAX_IDENTIFIER_LEN, 200),
            advertised_number(180, 0),
            GetInfoValue {
                info_type: 70_000,
                value: Some(get_info_value::Value::Number(0)),
            },
        ];
        assert!(advertised_info_values(true, &entries).is_empty());
    }

    #[test]
    fn advertised_values_reject_duplicate_ids_in_any_order() {
        let other = advertised_text(SQL_CATALOG_TERM, "db");
        for duplicate in [
            vec![
                advertised_number(SQL_GROUP_BY, 1),
                advertised_number(SQL_GROUP_BY, 2),
            ],
            vec![
                advertised_text(SQL_GROUP_BY, "1"),
                advertised_number(SQL_GROUP_BY, 1),
            ],
            vec![
                advertised_number(SQL_GROUP_BY, 1),
                advertised_text(SQL_GROUP_BY, "1"),
            ],
        ] {
            let mut entries = duplicate;
            entries.push(other.clone());
            let map = advertised_info_values(true, &entries);
            assert!(!map.contains_key(&SQL_GROUP_BY));
            assert_eq!(
                map.get(&SQL_CATALOG_TERM),
                Some(&InfoValue::Text("db".to_owned()))
            );
        }
    }

    #[test]
    fn override_beats_advertisement_beats_built_in() {
        with_env_and_dbc_advertised(
            vec![(SQL_GROUP_BY, InfoValue::SmallInt(2))],
            &[
                advertised_number(SQL_GROUP_BY, 1),
                advertised_text(SQL_CATALOG_TERM, "db"),
            ],
            |connection| {
                assert_eq!(
                    get_info(connection, SQL_GROUP_BY).unwrap(),
                    InfoValue::SmallInt(2),
                    "the ODBCINST override wins over the advertisement"
                );
                assert_eq!(
                    get_info(connection, SQL_CATALOG_TERM).unwrap(),
                    InfoValue::Text("db".to_owned()),
                    "the advertisement wins over the built-in default"
                );
                assert_eq!(
                    get_info(connection, SQL_STRING_FUNCTIONS).unwrap(),
                    InfoValue::Integer(6_225),
                    "an omitted id keeps the built-in default"
                );
            },
        );
    }

    #[test]
    fn malformed_override_or_advertisement_falls_through() {
        // A malformed override parses to None; conflicting aliases resolve to
        // no override (config tests). The resulting empty override map falls
        // through to the advertisement.
        assert_eq!(parse_override("SQL_GROUP_BY", "65536"), None);
        with_env_and_dbc_advertised(
            Vec::new(),
            &[advertised_number(SQL_GROUP_BY, 1)],
            |connection| {
                assert_eq!(
                    get_info(connection, SQL_GROUP_BY).unwrap(),
                    InfoValue::SmallInt(1)
                );
            },
        );

        // A malformed advertisement falls through to the built-in default.
        with_env_and_dbc_advertised(
            Vec::new(),
            &[advertised_number(SQL_GROUP_BY, 65_536)],
            |connection| {
                assert_eq!(
                    get_info(connection, SQL_GROUP_BY).unwrap(),
                    InfoValue::SmallInt(SQL_GB_NO_RELATION)
                );
            },
        );
    }

    fn txn_plan() -> crate::transport::GrpcClientPlan {
        crate::transport::GrpcClientPlan {
            uri_host: "127.0.0.1".to_owned(),
            port: 443,
            server_name: "localhost".to_owned(),
            loopback: true,
            cert_pem: None,
            key_pem: None,
            token: None,
            token_property: None,
            idle_timeout: None,
            max_call: crate::config::DEFAULT_TRANSPORT_MAX_CALL,
            pin: None,
            launch: None,
        }
    }

    fn txn_response(request_id: u64, body: response::Body) -> flex_odbc_proto::Response {
        flex_odbc_proto::Response {
            protocol_version: crate::ipc::PROTOCOL_VERSION,
            request_id,
            body: Some(body),
        }
    }

    fn with_txn_sidecar(
        advertised: bool,
        overrides: Vec<(SQLUSMALLINT, InfoValue)>,
        replies: Vec<flex_odbc_proto::GetInfoResponse>,
        body: impl FnOnce(&Connection, &std::sync::Arc<std::sync::atomic::AtomicUsize>),
    ) {
        with_txn_sidecar_bodies(
            advertised,
            overrides,
            replies.into_iter().map(response::Body::GetInfo).collect(),
            body,
        );
    }

    fn with_txn_sidecar_bodies(
        advertised: bool,
        overrides: Vec<(SQLUSMALLINT, InfoValue)>,
        replies: Vec<response::Body>,
        body: impl FnOnce(&Connection, &std::sync::Arc<std::sync::atomic::AtomicUsize>),
    ) {
        with_sidecar_capabilities(
            SidecarCapabilities {
                supports_txn_capable: advertised,
                ..Default::default()
            },
            overrides,
            replies,
            body,
        );
    }

    fn with_user_name_sidecar(
        advertised: bool,
        overrides: Vec<(SQLUSMALLINT, InfoValue)>,
        replies: Vec<flex_odbc_proto::GetInfoResponse>,
        body: impl FnOnce(&Connection, &std::sync::Arc<std::sync::atomic::AtomicUsize>),
    ) {
        with_sidecar_capabilities(
            SidecarCapabilities {
                supports_user_name: advertised,
                ..Default::default()
            },
            overrides,
            replies.into_iter().map(response::Body::GetInfo).collect(),
            body,
        );
    }

    fn with_sidecar_capabilities(
        capabilities: SidecarCapabilities,
        overrides: Vec<(SQLUSMALLINT, InfoValue)>,
        replies: Vec<response::Body>,
        body: impl FnOnce(&Connection, &std::sync::Arc<std::sync::atomic::AtomicUsize>),
    ) {
        use std::sync::Arc;
        use std::sync::atomic::{AtomicUsize, Ordering};

        let env_id = handles::alloc_env();
        let env = handles::get_env(env_id).expect("env");
        env.install_info_overrides(overrides);
        let (sidecar, requests) = Sidecar::test_stub();
        let sidecar = Arc::new(sidecar);
        sidecar.install_capabilities(capabilities);
        env.install_sidecar(sidecar.clone(), txn_plan(), 0);
        let handled = Arc::new(AtomicUsize::new(0));
        let responder = {
            let sidecar = Arc::clone(&sidecar);
            let handled = Arc::clone(&handled);
            std::thread::spawn(move || {
                let mut replies = replies.into_iter();
                while let Ok(request) = requests.recv() {
                    let reply = replies.next().expect("unexpected request");
                    handled.fetch_add(1, Ordering::SeqCst);
                    sidecar.dispatch_for_test(txn_response(request.request_id, reply));
                }
            })
        };
        let dbc_id = handles::alloc_dbc(env_id, handles::WireConnId::new(1)).expect("dbc");
        let dbc = handles::get_dbc(dbc_id).expect("dbc");
        dbc.mark_connected();
        body(&dbc, &handled);
        env.shutdown();
        responder.join().expect("responder");
        assert_eq!(
            handles::free(SQL_HANDLE_DBC, handles::to_handle(dbc_id.get())),
            SQL_SUCCESS
        );
        assert_eq!(
            handles::free(SQL_HANDLE_ENV, handles::to_handle(env_id.get())),
            SQL_SUCCESS
        );
    }

    fn txn_number(value: i64) -> flex_odbc_proto::GetInfoResponse {
        flex_odbc_proto::GetInfoResponse {
            success: true,
            value: Some(get_info_response::Value::Number(value)),
            ..Default::default()
        }
    }

    fn user_text(text: &str) -> flex_odbc_proto::GetInfoResponse {
        flex_odbc_proto::GetInfoResponse {
            success: true,
            value: Some(get_info_response::Value::Text(text.to_owned())),
            ..Default::default()
        }
    }

    #[test]
    fn txn_capable_override_parses_only_zero_through_four() {
        for (text, value) in [
            ("0", SQL_TC_NONE),
            ("1", SQL_TC_DML),
            ("2", SQL_TC_ALL),
            ("3", SQL_TC_DDL_COMMIT),
            ("4", SQL_TC_DDL_IGNORE),
        ] {
            assert_eq!(
                parse_override("SQL_TXN_CAPABLE", text),
                Some((SQL_TXN_CAPABLE, InfoValue::SmallInt(value))),
                "{text}"
            );
        }
        for text in ["5", "65535", "65536", "-1", "x", " 1"] {
            assert_eq!(parse_override("SQL_TXN_CAPABLE", text), None, "{text}");
        }
    }

    #[test]
    fn txn_capable_is_not_host_owned() {
        assert!(!is_host_owned(SQL_TXN_CAPABLE));
        assert_eq!(defined_format(SQL_TXN_CAPABLE), Some(InfoFormat::SmallInt));
    }

    #[test]
    fn txn_capable_override_beats_the_sidecar_value_and_the_fallback() {
        with_txn_sidecar(
            true,
            vec![(SQL_TXN_CAPABLE, InfoValue::SmallInt(SQL_TC_DML))],
            Vec::new(),
            |connection, handled| {
                assert_eq!(
                    get_info(connection, SQL_TXN_CAPABLE).unwrap(),
                    InfoValue::SmallInt(SQL_TC_DML)
                );
                assert_eq!(handled.load(std::sync::atomic::Ordering::SeqCst), 0);
            },
        );
        with_txn_sidecar(
            false,
            vec![(SQL_TXN_CAPABLE, InfoValue::SmallInt(SQL_TC_ALL))],
            Vec::new(),
            |connection, handled| {
                assert_eq!(
                    get_info(connection, SQL_TXN_CAPABLE).unwrap(),
                    InfoValue::SmallInt(SQL_TC_ALL)
                );
                assert_eq!(handled.load(std::sync::atomic::Ordering::SeqCst), 0);
            },
        );
    }

    #[test]
    fn txn_capable_falls_back_to_none_without_the_sidecar_bit() {
        with_txn_sidecar(false, Vec::new(), Vec::new(), |connection, handled| {
            assert_eq!(
                get_info(connection, SQL_TXN_CAPABLE).unwrap(),
                InfoValue::SmallInt(SQL_TC_NONE)
            );
            assert_eq!(handled.load(std::sync::atomic::Ordering::SeqCst), 0);
        });
    }

    #[test]
    fn txn_capable_accepts_every_advertised_numeric_value() {
        for value in 0..=4u16 {
            with_txn_sidecar(
                true,
                Vec::new(),
                vec![txn_number(i64::from(value))],
                |connection, handled| {
                    assert_eq!(
                        get_info(connection, SQL_TXN_CAPABLE).unwrap(),
                        InfoValue::SmallInt(value)
                    );
                    assert_eq!(handled.load(std::sync::atomic::Ordering::SeqCst), 1);
                },
            );
        }
    }

    #[test]
    fn txn_capable_rejects_malformed_success_replies() {
        let replies = [
            flex_odbc_proto::GetInfoResponse {
                success: true,
                value: Some(get_info_response::Value::Text("2".to_owned())),
                ..Default::default()
            },
            flex_odbc_proto::GetInfoResponse {
                success: true,
                value: None,
                ..Default::default()
            },
            txn_number(5),
            txn_number(-1),
        ];
        for reply in replies {
            with_txn_sidecar(true, Vec::new(), vec![reply], |connection, handled| {
                assert!(matches!(
                    get_info(connection, SQL_TXN_CAPABLE),
                    Err(InfoError::Malformed)
                ));
                assert_eq!(handled.load(std::sync::atomic::Ordering::SeqCst), 1);
            });
        }
    }

    #[test]
    fn txn_capable_rejects_an_unexpected_response_body() {
        with_txn_sidecar_bodies(
            true,
            Vec::new(),
            vec![response::Body::Operation(
                flex_odbc_proto::OperationResponse {
                    success: true,
                    ..Default::default()
                },
            )],
            |connection, handled| {
                assert!(matches!(
                    get_info(connection, SQL_TXN_CAPABLE),
                    Err(InfoError::Malformed)
                ));
                assert_eq!(handled.load(std::sync::atomic::Ordering::SeqCst), 1);
            },
        );
    }

    #[test]
    fn forward_rejects_an_unexpected_response_body() {
        with_txn_sidecar_bodies(
            false,
            Vec::new(),
            vec![response::Body::Operation(
                flex_odbc_proto::OperationResponse {
                    success: true,
                    ..Default::default()
                },
            )],
            |connection, handled| {
                assert!(matches!(
                    get_info(connection, SQL_DBMS_NAME),
                    Err(InfoError::Malformed)
                ));
                assert_eq!(handled.load(std::sync::atomic::Ordering::SeqCst), 1);
            },
        );
    }

    #[test]
    fn txn_capable_maps_a_sidecar_failure_reply() {
        with_txn_sidecar(
            true,
            Vec::new(),
            vec![flex_odbc_proto::GetInfoResponse {
                success: false,
                sql_state: "HYC00".to_owned(),
                error_message: "not supported".to_owned(),
                ..Default::default()
            }],
            |connection, _| match get_info(connection, SQL_TXN_CAPABLE) {
                Err(InfoError::Sidecar { state, message, .. }) => {
                    assert_eq!(state, "HYC00");
                    assert_eq!(message, "not supported");
                }
                Ok(_) => panic!("expected a sidecar failure, got a success"),
                Err(_) => panic!("expected a sidecar failure, got a different error"),
            },
        );
    }

    #[test]
    fn txn_capable_caches_the_first_successful_reply_and_clears_on_disconnect() {
        with_txn_sidecar(
            true,
            Vec::new(),
            vec![txn_number(2), txn_number(3)],
            |connection, handled| {
                assert_eq!(
                    get_info(connection, SQL_TXN_CAPABLE).unwrap(),
                    InfoValue::SmallInt(SQL_TC_ALL)
                );
                assert_eq!(handled.load(std::sync::atomic::Ordering::SeqCst), 1);
                assert_eq!(
                    get_info(connection, SQL_TXN_CAPABLE).unwrap(),
                    InfoValue::SmallInt(SQL_TC_ALL)
                );
                assert_eq!(
                    handled.load(std::sync::atomic::Ordering::SeqCst),
                    1,
                    "the cache avoids a second request"
                );
                connection.clear_dbms_cache();
                assert_eq!(
                    get_info(connection, SQL_TXN_CAPABLE).unwrap(),
                    InfoValue::SmallInt(SQL_TC_DDL_COMMIT)
                );
                assert_eq!(handled.load(std::sync::atomic::Ordering::SeqCst), 2);
            },
        );
    }

    #[test]
    fn txn_capable_failure_and_malformed_cache_nothing() {
        with_txn_sidecar(
            true,
            Vec::new(),
            vec![
                flex_odbc_proto::GetInfoResponse {
                    success: false,
                    sql_state: "HY000".to_owned(),
                    ..Default::default()
                },
                txn_number(5),
                txn_number(1),
            ],
            |connection, handled| {
                assert!(matches!(
                    get_info(connection, SQL_TXN_CAPABLE),
                    Err(InfoError::Sidecar { .. })
                ));
                assert_eq!(handled.load(std::sync::atomic::Ordering::SeqCst), 1);
                assert!(matches!(
                    get_info(connection, SQL_TXN_CAPABLE),
                    Err(InfoError::Malformed)
                ));
                assert_eq!(handled.load(std::sync::atomic::Ordering::SeqCst), 2);
                assert_eq!(
                    get_info(connection, SQL_TXN_CAPABLE).unwrap(),
                    InfoValue::SmallInt(SQL_TC_DML)
                );
                assert_eq!(handled.load(std::sync::atomic::Ordering::SeqCst), 3);
            },
        );
    }

    #[test]
    fn user_name_override_parses_literal_text_and_empty_is_absent() {
        assert_eq!(
            parse_override("SQL_USER_NAME", "alice"),
            Some((SQL_USER_NAME, InfoValue::Text("alice".to_owned())))
        );
        assert_eq!(
            parse_override("sql_user_name", "alice"),
            Some((SQL_USER_NAME, InfoValue::Text("alice".to_owned())))
        );
        assert_eq!(parse_override("SQL_USER_NAME", ""), None);
        assert_eq!(defined_format(SQL_USER_NAME), Some(InfoFormat::Text));
        assert!(!is_host_owned(SQL_USER_NAME));
    }

    #[test]
    fn user_name_override_beats_the_sidecar_value_and_the_fallback() {
        with_user_name_sidecar(
            true,
            vec![(SQL_USER_NAME, InfoValue::Text("override".to_owned()))],
            Vec::new(),
            |connection, handled| {
                assert_eq!(
                    get_info(connection, SQL_USER_NAME).unwrap(),
                    InfoValue::Text("override".to_owned())
                );
                assert_eq!(handled.load(std::sync::atomic::Ordering::SeqCst), 0);
            },
        );
        with_user_name_sidecar(
            false,
            vec![(SQL_USER_NAME, InfoValue::Text("override".to_owned()))],
            Vec::new(),
            |connection, handled| {
                assert_eq!(
                    get_info(connection, SQL_USER_NAME).unwrap(),
                    InfoValue::Text("override".to_owned())
                );
                assert_eq!(handled.load(std::sync::atomic::Ordering::SeqCst), 0);
            },
        );
    }

    #[test]
    fn user_name_falls_back_to_empty_without_the_sidecar_bit() {
        with_user_name_sidecar(false, Vec::new(), Vec::new(), |connection, handled| {
            assert_eq!(
                get_info(connection, SQL_USER_NAME).unwrap(),
                InfoValue::Text(String::new())
            );
            assert_eq!(handled.load(std::sync::atomic::Ordering::SeqCst), 0);
        });
    }

    #[test]
    fn user_name_accepts_advertised_text_and_empty_reply() {
        with_user_name_sidecar(
            true,
            Vec::new(),
            vec![user_text("alice")],
            |connection, handled| {
                assert_eq!(
                    get_info(connection, SQL_USER_NAME).unwrap(),
                    InfoValue::Text("alice".to_owned())
                );
                assert_eq!(handled.load(std::sync::atomic::Ordering::SeqCst), 1);
            },
        );
        with_user_name_sidecar(
            true,
            Vec::new(),
            vec![user_text("")],
            |connection, handled| {
                assert_eq!(
                    get_info(connection, SQL_USER_NAME).unwrap(),
                    InfoValue::Text(String::new())
                );
                assert_eq!(
                    get_info(connection, SQL_USER_NAME).unwrap(),
                    InfoValue::Text(String::new())
                );
                assert_eq!(
                    handled.load(std::sync::atomic::Ordering::SeqCst),
                    1,
                    "an advertised empty reply is cached"
                );
            },
        );
    }

    #[test]
    fn user_name_rejects_malformed_success_replies() {
        let replies = [
            flex_odbc_proto::GetInfoResponse {
                success: true,
                value: Some(get_info_response::Value::Number(47)),
                ..Default::default()
            },
            flex_odbc_proto::GetInfoResponse {
                success: true,
                value: None,
                ..Default::default()
            },
        ];
        for reply in replies {
            with_user_name_sidecar(true, Vec::new(), vec![reply], |connection, handled| {
                assert!(matches!(
                    get_info(connection, SQL_USER_NAME),
                    Err(InfoError::Malformed)
                ));
                assert_eq!(handled.load(std::sync::atomic::Ordering::SeqCst), 1);
            });
        }
    }

    #[test]
    fn user_name_rejects_an_unexpected_response_body() {
        with_sidecar_capabilities(
            SidecarCapabilities {
                supports_user_name: true,
                ..Default::default()
            },
            Vec::new(),
            vec![response::Body::Operation(
                flex_odbc_proto::OperationResponse {
                    success: true,
                    ..Default::default()
                },
            )],
            |connection, handled| {
                assert!(matches!(
                    get_info(connection, SQL_USER_NAME),
                    Err(InfoError::Malformed)
                ));
                assert_eq!(handled.load(std::sync::atomic::Ordering::SeqCst), 1);
            },
        );
    }

    #[test]
    fn user_name_maps_a_sidecar_failure_reply() {
        with_user_name_sidecar(
            true,
            Vec::new(),
            vec![flex_odbc_proto::GetInfoResponse {
                success: false,
                sql_state: "HYC00".to_owned(),
                error_message: "not supported".to_owned(),
                ..Default::default()
            }],
            |connection, _| match get_info(connection, SQL_USER_NAME) {
                Err(InfoError::Sidecar { state, message, .. }) => {
                    assert_eq!(state, "HYC00");
                    assert_eq!(message, "not supported");
                }
                Ok(_) => panic!("expected a sidecar failure, got a success"),
                Err(_) => panic!("expected a sidecar failure, got a different error"),
            },
        );
    }

    #[test]
    fn user_name_caches_the_first_successful_reply_and_clears_on_disconnect() {
        with_user_name_sidecar(
            true,
            Vec::new(),
            vec![user_text("alice"), user_text("bob")],
            |connection, handled| {
                assert_eq!(
                    get_info(connection, SQL_USER_NAME).unwrap(),
                    InfoValue::Text("alice".to_owned())
                );
                assert_eq!(handled.load(std::sync::atomic::Ordering::SeqCst), 1);
                assert_eq!(
                    get_info(connection, SQL_USER_NAME).unwrap(),
                    InfoValue::Text("alice".to_owned())
                );
                assert_eq!(
                    handled.load(std::sync::atomic::Ordering::SeqCst),
                    1,
                    "the cache avoids a second request"
                );
                connection.clear_dbms_cache();
                assert_eq!(
                    get_info(connection, SQL_USER_NAME).unwrap(),
                    InfoValue::Text("bob".to_owned())
                );
                assert_eq!(handled.load(std::sync::atomic::Ordering::SeqCst), 2);
            },
        );
    }

    #[test]
    fn user_name_failure_and_malformed_cache_nothing() {
        with_user_name_sidecar(
            true,
            Vec::new(),
            vec![
                flex_odbc_proto::GetInfoResponse {
                    success: false,
                    sql_state: "HY000".to_owned(),
                    ..Default::default()
                },
                flex_odbc_proto::GetInfoResponse {
                    success: true,
                    value: Some(get_info_response::Value::Number(47)),
                    ..Default::default()
                },
                user_text("alice"),
            ],
            |connection, handled| {
                assert!(matches!(
                    get_info(connection, SQL_USER_NAME),
                    Err(InfoError::Sidecar { .. })
                ));
                assert_eq!(handled.load(std::sync::atomic::Ordering::SeqCst), 1);
                assert!(matches!(
                    get_info(connection, SQL_USER_NAME),
                    Err(InfoError::Malformed)
                ));
                assert_eq!(handled.load(std::sync::atomic::Ordering::SeqCst), 2);
                assert_eq!(
                    get_info(connection, SQL_USER_NAME).unwrap(),
                    InfoValue::Text("alice".to_owned())
                );
                assert_eq!(handled.load(std::sync::atomic::Ordering::SeqCst), 3);
            },
        );
    }

    #[test]
    fn non_advertisable_hello_entries_keep_the_existing_behavior() {
        with_env_and_dbc_advertised(
            Vec::new(),
            &[
                advertised_number(SQL_TXN_CAPABLE, 4),
                advertised_number(SQL_SQL_CONFORMANCE, 0),
                advertised_text(SQL_DRIVER_NAME, "advertised.dll"),
                advertised_text(SQL_USER_NAME, "advertised"),
            ],
            |connection| {
                assert_eq!(
                    get_info(connection, SQL_TXN_CAPABLE).unwrap(),
                    InfoValue::SmallInt(0),
                    "SQL_TXN_CAPABLE ignores a hello entry"
                );
                assert_eq!(
                    get_info(connection, SQL_USER_NAME).unwrap(),
                    InfoValue::Text(String::new()),
                    "SQL_USER_NAME ignores a hello entry"
                );
                assert_eq!(
                    get_info(connection, SQL_SQL_CONFORMANCE).unwrap(),
                    InfoValue::Integer(SQL_SC_SQL92_ENTRY),
                    "SQL_SQL_CONFORMANCE ignores a hello entry"
                );
                assert_eq!(
                    get_info(connection, SQL_DRIVER_NAME).unwrap(),
                    InfoValue::Text("flex_odbc.dll".to_owned()),
                    "SQL_DRIVER_NAME keeps the host identity"
                );
            },
        );
    }

    // --- Multi-driver-key configuration scope ---

    #[derive(Default)]
    struct InfoState {
        next_connection_id: u64,
        get_info_requests: Vec<(u64, u32)>,
        type_info_requests: usize,
        connect_requests: Vec<(u64, String)>,
    }

    struct KeySpec {
        name: String,
        base_id: u64,
        hello: HelloResponse,
        dbms_name: String,
        dbms_ver: String,
        txn_number: i64,
        overrides: Vec<(String, String)>,
        sql_dialect: Option<String>,
    }

    fn info_hello() -> HelloResponse {
        HelloResponse {
            version: PROTOCOL_VERSION,
            implementation: "info-test".to_owned(),
            ..Default::default()
        }
    }

    fn default_spec() -> KeySpec {
        KeySpec {
            name: "flex-odbc".to_owned(),
            base_id: 100,
            hello: info_hello(),
            dbms_name: "default-dbms".to_owned(),
            dbms_ver: "1.0".to_owned(),
            txn_number: 0,
            overrides: Vec::new(),
            sql_dialect: None,
        }
    }

    fn alt_spec() -> KeySpec {
        KeySpec {
            name: "flex-odbc-alt".to_owned(),
            base_id: 200,
            hello: info_hello(),
            dbms_name: "alt-dbms".to_owned(),
            dbms_ver: "2.0".to_owned(),
            txn_number: 0,
            overrides: Vec::new(),
            sql_dialect: None,
        }
    }

    fn info_operation_success(connection_id: u64) -> response::Body {
        response::Body::Operation(OperationResponse {
            success: true,
            connection_id,
            ..Default::default()
        })
    }

    fn info_operation_error(sql_state: &str, message: &str) -> response::Body {
        response::Body::Operation(OperationResponse {
            success: false,
            status: OperationStatus::Error as i32,
            sql_state: sql_state.to_owned(),
            error_message: message.to_owned(),
            ..Default::default()
        })
    }

    fn info_text_reply(text: &str) -> GetInfoResponse {
        GetInfoResponse {
            success: true,
            value: Some(get_info_response::Value::Text(text.to_owned())),
            ..Default::default()
        }
    }

    struct InfoServer {
        hello: HelloResponse,
        dbms_name: String,
        dbms_ver: String,
        txn_number: i64,
        state: Arc<Mutex<InfoState>>,
    }

    #[async_trait]
    impl SidecarService for InfoServer {
        async fn call(
            &self,
            request: TonicRequest<Request>,
        ) -> Result<TonicResponse<Response>, Status> {
            let request = request.into_inner();
            let request_id = request.request_id;
            let body = {
                let mut state = self.state.lock_recover();
                match request.body {
                    Some(request::Body::Hello(_)) => response::Body::Hello(self.hello.clone()),
                    Some(request::Body::AllocEnv(_)) => info_operation_success(1),
                    Some(request::Body::SetEnvAttr(_)) => info_operation_success(1),
                    Some(request::Body::AllocConnect(_)) => {
                        let connection_id = state.next_connection_id;
                        state.next_connection_id += 1;
                        info_operation_success(connection_id)
                    }
                    Some(request::Body::Connect(connect)) => {
                        state
                            .connect_requests
                            .push((connect.connection_id, connect.connection_string));
                        info_operation_success(connect.connection_id)
                    }
                    Some(request::Body::AuthConfig(_)) => {
                        response::Body::AuthConfig(AuthConfigResponse {
                            success: true,
                            ..Default::default()
                        })
                    }
                    Some(request::Body::SetAttribute(_)) => {
                        response::Body::Attribute(AttributeResponse {
                            success: true,
                            ..Default::default()
                        })
                    }
                    Some(request::Body::GetInfo(get)) => {
                        state
                            .get_info_requests
                            .push((get.connection_id, get.info_type));
                        let reply = match get.info_type as SQLUSMALLINT {
                            SQL_DBMS_NAME => info_text_reply(&self.dbms_name),
                            SQL_DBMS_VER => info_text_reply(&self.dbms_ver),
                            SQL_TXN_CAPABLE => GetInfoResponse {
                                success: true,
                                value: Some(get_info_response::Value::Number(self.txn_number)),
                                ..Default::default()
                            },
                            _ => GetInfoResponse {
                                success: false,
                                sql_state: "HY096".to_owned(),
                                error_message: "unsupported information type".to_owned(),
                                ..Default::default()
                            },
                        };
                        response::Body::GetInfo(reply)
                    }
                    Some(request::Body::GetTypeInfo(_)) => {
                        state.type_info_requests += 1;
                        info_operation_error("HY000", "type info stub")
                    }
                    Some(request::Body::Disconnect(disconnect)) => {
                        info_operation_success(disconnect.connection_id)
                    }
                    Some(request::Body::FreeConnect(free)) => {
                        info_operation_success(free.connection_id)
                    }
                    Some(request::Body::FreeEnv(_)) => info_operation_success(1),
                    _ => info_operation_success(1),
                }
            };
            Ok(TonicResponse::new(Response {
                protocol_version: PROTOCOL_VERSION,
                request_id,
                body: Some(body),
            }))
        }
    }

    trait InfoValueWriter {
        fn write_info_value(&self, name: &str, value: &str);
    }

    impl InfoValueWriter for TestDriverKey {
        fn write_info_value(&self, name: &str, value: &str) {
            self.set(name, value);
        }
    }

    impl InfoValueWriter for registry::Key {
        fn write_info_value(&self, name: &str, value: &str) {
            registry::write_string(self, name, value).expect("write registry value");
        }
    }

    fn write_info_connection_values(key: &impl InfoValueWriter, endpoint: &str, token: &Path) {
        key.write_info_value(REGISTRY_PROTOCOL_TYPE, "protobuf");
        key.write_info_value(REGISTRY_TRANSPORT_ENDPOINT, endpoint);
        key.write_info_value(REGISTRY_TRANSPORT_TOKEN_FILE, &token.display().to_string());
        key.write_info_value(REGISTRY_TRANSPORT_TLS_SERVER_NAME, "localhost");
    }

    fn install_info_server(
        target: &impl InfoValueWriter,
        identity: &TlsIdentity,
        token: &Path,
        spec: &KeySpec,
        servers: &mut Vec<TestServer>,
        states: &mut BTreeMap<String, Arc<Mutex<InfoState>>>,
    ) {
        let state = Arc::new(Mutex::new(InfoState {
            next_connection_id: spec.base_id,
            ..Default::default()
        }));
        let server = TestServer::start_tls(
            InfoServer {
                hello: spec.hello.clone(),
                dbms_name: spec.dbms_name.clone(),
                dbms_ver: spec.dbms_ver.clone(),
                txn_number: spec.txn_number,
                state: Arc::clone(&state),
            },
            identity,
            false,
        );
        write_info_connection_values(target, server.endpoint(), token);
        for (name, value) in &spec.overrides {
            target.write_info_value(name, value);
        }
        if let Some(dialect) = &spec.sql_dialect {
            target.write_info_value(REGISTRY_SQL_DIALECT, dialect);
        }
        servers.push(server);
        states.insert(spec.name.clone(), state);
    }

    struct InfoFixture {
        _key: TestDriverKey,
        _token: PathBuf,
        _identity: TlsIdentity,
        _roots: TrustRootsGuard,
        _temp: tempfile::TempDir,
        _servers: Vec<TestServer>,
        states: BTreeMap<String, Arc<Mutex<InfoState>>>,
        env_id: handles::EnvId,
        dbc_ids: RefCell<Vec<handles::DbcId>>,
    }

    impl InfoFixture {
        fn base_parts() -> (TlsIdentity, TrustRootsGuard, tempfile::TempDir, PathBuf) {
            let identity = TlsIdentity::generate();
            let roots = TrustRootsGuard::install(identity.ca_cert.as_bytes())
                .expect("install the test trust roots");
            let temp = tempfile::tempdir().expect("tempdir");
            let token = temp.path().join("token");
            std::fs::write(&token, b"session-token\n").expect("write token");
            (identity, roots, temp, token)
        }

        fn new(default: &KeySpec, alt: Option<KeySpec>) -> Self {
            let (identity, roots, temp, token) = Self::base_parts();
            let key = TestDriverKey::new();
            let mut servers = Vec::new();
            let mut states = BTreeMap::new();
            install_info_server(&key, &identity, &token, default, &mut servers, &mut states);
            if let Some(alt_spec) = alt {
                let alt_key = key.create_subkey(&alt_spec.name);
                install_info_server(
                    &alt_key,
                    &identity,
                    &token,
                    &alt_spec,
                    &mut servers,
                    &mut states,
                );
            }
            let env_id = handles::alloc_env();
            let env = handles::get_env(env_id).expect("environment");
            env.establish_sidecar().expect("establish environment");
            Self {
                _key: key,
                _token: token,
                _identity: identity,
                _roots: roots,
                _temp: temp,
                _servers: servers,
                states,
                env_id,
                dbc_ids: RefCell::new(Vec::new()),
            }
        }

        fn with_alt() -> Self {
            Self::new(&default_spec(), Some(alt_spec()))
        }

        fn default_only() -> Self {
            Self::new(&default_spec(), None)
        }

        fn env(&self) -> Arc<handles::Environment> {
            handles::get_env(self.env_id).expect("environment")
        }

        fn state(&self, name: &str) -> Arc<Mutex<InfoState>> {
            Arc::clone(
                self.states
                    .get(name)
                    .unwrap_or_else(|| panic!("state {name}")),
            )
        }

        fn get_info_requests(&self, name: &str) -> Vec<(u64, u32)> {
            self.state(name).lock_recover().get_info_requests.clone()
        }

        fn type_info_requests(&self, name: &str) -> usize {
            self.state(name).lock_recover().type_info_requests
        }

        fn connect_requests(&self, name: &str) -> Vec<(u64, String)> {
            self.state(name).lock_recover().connect_requests.clone()
        }

        fn alloc_dbc(&self) -> (handles::DbcId, Arc<Connection>) {
            let allocated = match crate::odbc::connect::alloc_connect(self.env_id, &self.env()) {
                Ok(allocated) => allocated,
                Err(_) => panic!("allocate connection"),
            };
            let id = allocated.id;
            let dbc = handles::get_dbc(id).expect("connection object");
            self.dbc_ids.borrow_mut().push(id);
            (id, dbc)
        }

        fn connect_dbc(&self, connection_string: &str) -> (handles::DbcId, Arc<Connection>) {
            let (id, dbc) = self.alloc_dbc();
            let (return_code, _) = crate::odbc::connect::connect(&dbc, connection_string, false);
            assert_eq!(
                return_code,
                SQL_SUCCESS,
                "{connection_string}: {}",
                diagnostic_text(&dbc)
            );
            (id, dbc)
        }

        fn handle(&self, id: handles::DbcId) -> SQLHANDLE {
            handles::to_handle(id.get())
        }

        fn sql_get_info_text(
            &self,
            handle: SQLHANDLE,
            info_type: SQLUSMALLINT,
        ) -> (SQLRETURN, String) {
            let mut buffer = [0u8; 512];
            let mut length: SQLSMALLINT = 0;
            // SAFETY: the handle is live and the output buffers are writable.
            let return_code = unsafe {
                SQLGetInfo(
                    handle,
                    info_type,
                    buffer.as_mut_ptr().cast::<std::ffi::c_void>(),
                    buffer.len() as SQLSMALLINT,
                    &mut length,
                )
            };
            let text = if return_code == SQL_SUCCESS || return_code == SQL_SUCCESS_WITH_INFO {
                let end = buffer
                    .iter()
                    .position(|byte| *byte == 0)
                    .unwrap_or(buffer.len());
                String::from_utf8_lossy(&buffer[..end]).into_owned()
            } else {
                String::new()
            };
            (return_code, text)
        }

        fn sql_disconnect(&self, handle: SQLHANDLE) -> SQLRETURN {
            // SAFETY: the handle is live and owned by this fixture.
            unsafe { SQLDisconnect(handle) }
        }

        fn sql_get_functions(
            &self,
            handle: SQLHANDLE,
            function_id: SQLUSMALLINT,
        ) -> (SQLRETURN, SQLUSMALLINT) {
            let mut supported: SQLUSMALLINT = 0;
            // SAFETY: the handle is live and `supported` is writable.
            let return_code = unsafe { SQLGetFunctions(handle, function_id, &mut supported) };
            (return_code, supported)
        }

        fn sql_native_sql(&self, handle: SQLHANDLE, input: &str) -> (SQLRETURN, String) {
            let mut input = input.as_bytes().to_vec();
            input.push(0);
            let mut output = [0u8; 512];
            let mut output_length: SQLINTEGER = 0;
            // SAFETY: the handle is live; the input is NUL-terminated and the
            // output buffer is writable.
            let return_code = unsafe {
                SQLNativeSql(
                    handle,
                    input.as_mut_ptr(),
                    SQL_NTS as SQLINTEGER,
                    output.as_mut_ptr(),
                    output.len() as SQLINTEGER,
                    &mut output_length,
                )
            };
            let text = if return_code == SQL_SUCCESS || return_code == SQL_SUCCESS_WITH_INFO {
                let end = output
                    .iter()
                    .position(|byte| *byte == 0)
                    .unwrap_or(output.len());
                String::from_utf8_lossy(&output[..end]).into_owned()
            } else {
                String::new()
            };
            (return_code, text)
        }

        fn alloc_stmt(&self, dbc_handle: SQLHANDLE) -> SQLHANDLE {
            let mut stmt: SQLHANDLE = std::ptr::null_mut();
            // SAFETY: the DBC handle is live and `stmt` is writable.
            let return_code = unsafe { SQLAllocHandle(SQL_HANDLE_STMT, dbc_handle, &mut stmt) };
            assert_eq!(return_code, SQL_SUCCESS, "allocate statement");
            stmt
        }

        fn free_stmt(&self, stmt: SQLHANDLE) {
            // SAFETY: the statement handle is live and owned by this fixture.
            let return_code = unsafe { SQLFreeHandle(SQL_HANDLE_STMT, stmt) };
            assert_eq!(return_code, SQL_SUCCESS, "free statement");
        }

        fn sql_set_stmt_attr(
            &self,
            stmt: SQLHANDLE,
            attribute: SQLINTEGER,
            value: usize,
        ) -> SQLRETURN {
            // SAFETY: the statement handle is live; integer attributes ignore
            // the pointer's pointee.
            unsafe { SQLSetStmtAttr(stmt, attribute, value as SQLPOINTER, 0) }
        }

        fn sql_get_type_info(&self, stmt: SQLHANDLE, data_type: SQLSMALLINT) -> SQLRETURN {
            // SAFETY: the statement handle is live.
            unsafe { SQLGetTypeInfo(stmt, data_type) }
        }
    }

    impl Drop for InfoFixture {
        fn drop(&mut self) {
            for id in self.dbc_ids.borrow().iter().rev() {
                // SAFETY: every tracked handle is live until this drop.
                let _ = unsafe { SQLFreeHandle(SQL_HANDLE_DBC, handles::to_handle(id.get())) };
            }
            // SAFETY: the environment handle is live and owned by this fixture.
            let _ = unsafe { SQLFreeHandle(SQL_HANDLE_ENV, handles::to_handle(self.env_id.get())) };
        }
    }

    fn diagnostic_text(dbc: &Connection) -> String {
        dbc.diags()
            .records()
            .first()
            .map(|record| format!("{}: {}", record.state_str(), record.message))
            .unwrap_or_default()
    }

    fn diagnostic_state(dbc: &Connection) -> String {
        dbc.diags()
            .records()
            .first()
            .map(|record| record.state_str().to_owned())
            .unwrap_or_default()
    }

    #[test]
    fn get_info_uses_the_bound_sessions_overrides_and_advertisement() {
        let mut default = default_spec();
        default
            .overrides
            .push(("SqlGetInfo.SQL_GROUP_BY".to_owned(), "1".to_owned()));
        default.hello.supports_get_info_advertisement = true;
        default.hello.get_info_values = vec![
            advertised_number(SQL_GROUP_BY, 2),
            advertised_text(SQL_CATALOG_TERM, "adv-catalog"),
        ];
        let mut alt = alt_spec();
        alt.overrides
            .push(("SqlGetInfo.SQL_COLUMN_ALIAS".to_owned(), "N".to_owned()));
        alt.hello.supports_get_info_advertisement = true;
        alt.hello.get_info_values = vec![
            advertised_number(SQL_GROUP_BY, 4),
            advertised_text(SQL_CATALOG_TERM, "alt-catalog"),
        ];
        let fixture = InfoFixture::new(&default, Some(alt));
        let (_, default_dbc) = fixture.connect_dbc("DRIVER=flex-odbc;");
        let (_, alt_dbc) = fixture.connect_dbc("DRIVER=flex-odbc-alt;");

        assert_eq!(
            get_info(&default_dbc, SQL_GROUP_BY).unwrap(),
            InfoValue::SmallInt(1),
            "the default key's override wins over its advertisement"
        );
        assert_eq!(
            get_info(&default_dbc, SQL_CATALOG_TERM).unwrap(),
            InfoValue::Text("adv-catalog".to_owned())
        );
        assert_eq!(
            get_info(&alt_dbc, SQL_GROUP_BY).unwrap(),
            InfoValue::SmallInt(4),
            "the alt key's advertisement wins over the host default"
        );
        assert_eq!(
            get_info(&alt_dbc, SQL_CATALOG_TERM).unwrap(),
            InfoValue::Text("alt-catalog".to_owned())
        );
        assert_eq!(
            get_info(&alt_dbc, SQL_COLUMN_ALIAS).unwrap(),
            InfoValue::Text("N".to_owned())
        );
    }

    #[test]
    fn get_info_sql_driver_name_stays_flex_odbc_dll_for_every_driver_key() {
        let fixture = InfoFixture::with_alt();
        let (default_id, _) = fixture.connect_dbc("DRIVER=flex-odbc;");
        let (alt_id, _) = fixture.connect_dbc("DRIVER=flex-odbc-alt;");

        for id in [default_id, alt_id] {
            let (return_code, text) =
                fixture.sql_get_info_text(fixture.handle(id), SQL_DRIVER_NAME);
            assert_eq!(return_code, SQL_SUCCESS);
            assert_eq!(text, "flex_odbc.dll");
        }
    }

    #[test]
    fn get_info_sql_driver_name_override_wins_for_a_driver_key() {
        let mut alt = alt_spec();
        alt.overrides.push((
            "SqlGetInfo.SQL_DRIVER_NAME".to_owned(),
            "alt-driver.dll".to_owned(),
        ));
        let fixture = InfoFixture::new(&default_spec(), Some(alt));
        let (_, default_dbc) = fixture.connect_dbc("DRIVER=flex-odbc;");
        let (_, alt_dbc) = fixture.connect_dbc("DRIVER=flex-odbc-alt;");

        assert_eq!(
            get_info(&default_dbc, SQL_DRIVER_NAME).unwrap(),
            InfoValue::Text("flex_odbc.dll".to_owned())
        );
        assert_eq!(
            get_info(&alt_dbc, SQL_DRIVER_NAME).unwrap(),
            InfoValue::Text("alt-driver.dll".to_owned())
        );
    }

    #[test]
    fn get_info_before_connect_uses_the_default_session() {
        let mut default = default_spec();
        default
            .overrides
            .push(("SqlGetInfo.SQL_GROUP_BY".to_owned(), "1".to_owned()));
        default.hello.supports_get_info_advertisement = true;
        default.hello.get_info_values = vec![advertised_text(SQL_CATALOG_TERM, "adv-catalog")];
        let fixture = InfoFixture::new(&default, Some(alt_spec()));
        let (_, dbc) = fixture.alloc_dbc();
        assert!(!dbc.is_connected());

        assert_eq!(
            get_info(&dbc, SQL_GROUP_BY).unwrap(),
            InfoValue::SmallInt(1)
        );
        assert_eq!(
            get_info(&dbc, SQL_CATALOG_TERM).unwrap(),
            InfoValue::Text("adv-catalog".to_owned())
        );
        assert_eq!(
            get_info(&dbc, SQL_DRIVER_NAME).unwrap(),
            InfoValue::Text("flex_odbc.dll".to_owned())
        );
        assert_eq!(
            get_info(&dbc, SQL_SCROLL_OPTIONS).unwrap(),
            InfoValue::Integer(SQL_SO_FORWARD_ONLY)
        );
    }

    #[test]
    fn get_info_after_disconnect_is_08003_except_sql_odbc_ver() {
        let fixture = InfoFixture::default_only();
        let (id, dbc) = fixture.connect_dbc("DRIVER=flex-odbc;");
        let handle = fixture.handle(id);

        assert_eq!(
            fixture.sql_get_info_text(handle, SQL_DRIVER_NAME).0,
            SQL_SUCCESS
        );
        assert_eq!(fixture.sql_disconnect(handle), SQL_SUCCESS);

        for info_type in [SQL_DRIVER_NAME, SQL_DRIVER_ODBC_VER, SQL_DBMS_NAME] {
            let (return_code, _) = fixture.sql_get_info_text(handle, info_type);
            assert_eq!(return_code, SQL_ERROR, "{info_type}");
            assert_eq!(diagnostic_state(&dbc), "08003", "{info_type}");
        }
        let (return_code, text) = fixture.sql_get_info_text(handle, SQL_ODBC_VER);
        assert_eq!(return_code, SQL_SUCCESS);
        assert_eq!(text, "");
    }

    #[test]
    fn get_info_dbms_cache_is_cleared_on_disconnect_and_rebind() {
        let fixture = InfoFixture::with_alt();
        let (id, dbc) = fixture.connect_dbc("DRIVER=flex-odbc;");

        assert_eq!(
            get_info(&dbc, SQL_DBMS_NAME).unwrap(),
            InfoValue::Text("default-dbms".to_owned())
        );
        assert_eq!(fixture.get_info_requests("flex-odbc").len(), 1);
        assert_eq!(
            get_info(&dbc, SQL_DBMS_NAME).unwrap(),
            InfoValue::Text("default-dbms".to_owned())
        );
        assert_eq!(
            fixture.get_info_requests("flex-odbc").len(),
            1,
            "the DBMS cache avoids a second request"
        );

        assert_eq!(fixture.sql_disconnect(fixture.handle(id)), SQL_SUCCESS);
        assert_eq!(
            get_info(&dbc, SQL_DBMS_NAME).unwrap(),
            InfoValue::Text("default-dbms".to_owned())
        );
        assert_eq!(
            fixture.get_info_requests("flex-odbc").len(),
            2,
            "disconnect clears the DBMS cache"
        );

        let (return_code, _) = crate::odbc::connect::connect(&dbc, "DRIVER=flex-odbc-alt;", false);
        assert_eq!(return_code, SQL_SUCCESS, "{}", diagnostic_text(&dbc));
        assert_eq!(
            get_info(&dbc, SQL_DBMS_NAME).unwrap(),
            InfoValue::Text("alt-dbms".to_owned()),
            "the rebind clears the cached default DBMS name"
        );
        let alt_requests = fixture.get_info_requests("flex-odbc-alt");
        assert_eq!(alt_requests.len(), 1);
        assert_eq!(alt_requests[0].0, dbc.connection_id().get());
        assert_eq!(alt_requests[0].1, u32::from(SQL_DBMS_NAME));
        assert_eq!(
            fixture.get_info_requests("flex-odbc").len(),
            2,
            "the default session receives no request after the rebind"
        );
    }

    #[test]
    fn get_info_cursor_values_and_txn_capable_use_the_bound_session() {
        let mut default = default_spec();
        default.hello.supports_static_cursor = true;
        default.hello.supports_txn_capable = true;
        default.txn_number = i64::from(SQL_TC_DDL_COMMIT);
        let mut alt = alt_spec();
        alt.hello.supports_static_cursor = false;
        alt.hello.supports_txn_capable = true;
        alt.txn_number = i64::from(SQL_TC_ALL);
        let fixture = InfoFixture::new(&default, Some(alt));
        let (_, default_dbc) = fixture.connect_dbc("DRIVER=flex-odbc;");
        let (_, alt_dbc) = fixture.connect_dbc("DRIVER=flex-odbc-alt;");

        assert_eq!(
            get_info(&default_dbc, SQL_SCROLL_OPTIONS).unwrap(),
            InfoValue::Integer(SQL_SO_FORWARD_ONLY | SQL_SO_STATIC)
        );
        assert_eq!(
            get_info(&alt_dbc, SQL_SCROLL_OPTIONS).unwrap(),
            InfoValue::Integer(SQL_SO_FORWARD_ONLY)
        );
        assert_eq!(
            get_info(&default_dbc, SQL_TXN_CAPABLE).unwrap(),
            InfoValue::SmallInt(SQL_TC_DDL_COMMIT)
        );
        assert_eq!(
            get_info(&alt_dbc, SQL_TXN_CAPABLE).unwrap(),
            InfoValue::SmallInt(SQL_TC_ALL)
        );
        let default_requests = fixture.get_info_requests("flex-odbc");
        assert!(default_requests.contains(&(
            default_dbc.connection_id().get(),
            u32::from(SQL_TXN_CAPABLE)
        )));
        let alt_requests = fixture.get_info_requests("flex-odbc-alt");
        assert!(
            alt_requests.contains(&(alt_dbc.connection_id().get(), u32::from(SQL_TXN_CAPABLE)))
        );
    }

    #[test]
    fn get_functions_uses_the_bound_sessions_unimplemented_functions() {
        let mut alt = alt_spec();
        alt.hello.unimplemented_functions = vec!["SQL_API_SQLTABLES".to_owned()];
        let fixture = InfoFixture::new(&default_spec(), Some(alt));
        let (default_id, _) = fixture.connect_dbc("DRIVER=flex-odbc;");
        let (alt_id, _) = fixture.connect_dbc("DRIVER=flex-odbc-alt;");

        let (return_code, supported) = fixture.sql_get_functions(
            fixture.handle(default_id),
            crate::odbc::functions::SQL_API_SQLTABLES,
        );
        assert_eq!(return_code, SQL_SUCCESS);
        assert_eq!(supported, crate::odbc::functions::SQL_TRUE);
        let (return_code, supported) = fixture.sql_get_functions(
            fixture.handle(alt_id),
            crate::odbc::functions::SQL_API_SQLTABLES,
        );
        assert_eq!(return_code, SQL_SUCCESS);
        assert_eq!(supported, crate::odbc::functions::SQL_FALSE);
    }

    #[test]
    fn native_sql_raw_mode_uses_the_bound_session() {
        let mut alt = alt_spec();
        alt.hello.supports_raw_sql = true;
        let fixture = InfoFixture::new(&default_spec(), Some(alt));
        let (default_id, _) = fixture.connect_dbc("DRIVER=flex-odbc;");
        let (alt_id, _) = fixture.connect_dbc("DRIVER=flex-odbc-alt;");
        let input = "SELECT [col] FROM [t]";

        let (return_code, default_text) = fixture.sql_native_sql(fixture.handle(default_id), input);
        assert_eq!(return_code, SQL_SUCCESS);
        assert_ne!(default_text, input, "the default key normalizes");
        assert!(default_text.contains("\"col\""), "{default_text}");
        let (return_code, alt_text) = fixture.sql_native_sql(fixture.handle(alt_id), input);
        assert_eq!(return_code, SQL_SUCCESS);
        assert_eq!(alt_text, input, "the raw key returns the input unchanged");
    }

    #[test]
    fn capability_reads_route_through_the_bound_session() {
        let mut alt = alt_spec();
        alt.hello.supports_cancel = true;
        alt.hello.supports_auth_material = true;
        alt.hello.supports_auth_config = true;
        alt.hello.supports_integrated_auth = true;
        alt.hello.supports_certificate_auth = true;
        alt.hello.supports_static_cursor = true;
        alt.hello.supports_raw_sql = true;
        alt.hello.supports_type_info = true;
        alt.hello.unimplemented_functions = vec!["SQL_API_SQLTABLES".to_owned()];
        let fixture = InfoFixture::new(&default_spec(), Some(alt));
        let (default_id, default_dbc) = fixture.connect_dbc("DRIVER=flex-odbc;");
        let (alt_id, alt_dbc) = fixture.connect_dbc("DRIVER=flex-odbc-alt;");
        let env = fixture.env();
        let alt_location = crate::config::RegistryLocation::for_connection(Some("flex-odbc-alt"));
        let alt_session = env
            .session_by_location(alt_location.key())
            .expect("alt session");

        assert!(Arc::ptr_eq(&env.session_for_dbc(&alt_dbc), &alt_session));
        assert!(Arc::ptr_eq(
            &env.session_for_dbc(&default_dbc),
            &env.default_session()
        ));
        let alt_sidecar = alt_session.sidecar_handle().expect("alt sidecar");
        assert!(Arc::ptr_eq(
            &alt_dbc
                .effective_session()
                .unwrap()
                .sidecar_handle()
                .unwrap(),
            &alt_sidecar
        ));
        assert!(!Arc::ptr_eq(
            &default_dbc
                .effective_session()
                .unwrap()
                .sidecar_handle()
                .unwrap(),
            &alt_sidecar
        ));

        assert!(!default_dbc.capabilities().supports_static_cursor);
        assert!(alt_dbc.capabilities().supports_static_cursor);
        assert!(!default_dbc.capabilities().supports_raw_sql);
        assert!(alt_dbc.capabilities().supports_raw_sql);
        assert!(!default_dbc.capabilities().supports_type_info);
        assert!(alt_dbc.capabilities().supports_type_info);
        assert!(!default_dbc.capabilities().supports_cancel);
        assert!(alt_dbc.capabilities().supports_cancel);
        assert_ne!(default_dbc.auth_capabilities(), alt_dbc.auth_capabilities());
        assert!(alt_dbc.auth_capabilities().sends_auth_config());
        assert!(alt_dbc.auth_capabilities().sends_integrated_auth());
        assert!(alt_dbc.auth_capabilities().sends_certificate_auth());
        assert!(!default_dbc.supports_raw_sql());
        assert!(alt_dbc.supports_raw_sql());
        assert!(default_dbc.unimplemented_functions().is_empty());
        assert_eq!(
            alt_dbc.unimplemented_functions(),
            vec!["SQL_API_SQLTABLES".to_owned()]
        );

        // Statement and catalog gates read the bound session's capabilities.
        let default_stmt = fixture.alloc_stmt(fixture.handle(default_id));
        let alt_stmt = fixture.alloc_stmt(fixture.handle(alt_id));
        assert_eq!(
            fixture.sql_set_stmt_attr(
                default_stmt,
                SQL_ATTR_CURSOR_TYPE,
                SQL_CURSOR_STATIC as usize
            ),
            SQL_SUCCESS_WITH_INFO,
            "the default key substitutes forward-only"
        );
        assert_eq!(
            fixture.sql_set_stmt_attr(alt_stmt, SQL_ATTR_CURSOR_TYPE, SQL_CURSOR_STATIC as usize),
            SQL_SUCCESS,
            "the alt key accepts the static cursor"
        );
        assert_eq!(
            fixture.sql_get_type_info(default_stmt, SQL_ALL_TYPES),
            SQL_SUCCESS,
            "the default key serves the host-local catalog"
        );
        assert_eq!(fixture.type_info_requests("flex-odbc"), 0);
        assert_eq!(
            fixture.sql_get_type_info(alt_stmt, SQL_ALL_TYPES),
            SQL_ERROR,
            "the alt key forwards the sidecar-backed catalog"
        );
        assert_eq!(fixture.type_info_requests("flex-odbc-alt"), 1);
        fixture.free_stmt(default_stmt);
        fixture.free_stmt(alt_stmt);

        assert!(
            fixture
                .connect_requests("flex-odbc")
                .iter()
                .any(|(_, text)| text == "DRIVER=flex-odbc;")
        );
        assert!(
            fixture
                .connect_requests("flex-odbc-alt")
                .iter()
                .any(|(_, text)| text == "DRIVER=flex-odbc-alt;")
        );
    }
}
