use crate::*;

/// A successful `get_info` reply carrying a character value.
pub(crate) fn info_text(request_id: u64, text: &str) -> Response {
    response(
        request_id,
        response::Body::GetInfo(GetInfoResponse {
            success: true,
            sql_state: String::new(),
            error_message: String::new(),
            value: Some(get_info_response::Value::Text(text.to_owned())),
            diagnostics: Vec::new(),
        }),
    )
}

/// A successful `get_info` reply carrying a numeric value.
pub(crate) fn info_number(request_id: u64, number: i64) -> Response {
    response(
        request_id,
        response::Body::GetInfo(GetInfoResponse {
            success: true,
            sql_state: String::new(),
            error_message: String::new(),
            value: Some(get_info_response::Value::Number(number)),
            diagnostics: Vec::new(),
        }),
    )
}

/// A failed `get_info` reply.
pub(crate) fn info_failure(request_id: u64, sql_state: &str, error_message: &str) -> Response {
    response(
        request_id,
        response::Body::GetInfo(GetInfoResponse {
            success: false,
            sql_state: sql_state.to_owned(),
            error_message: error_message.to_owned(),
            value: None,
            diagnostics: Vec::new(),
        }),
    )
}

/// A successful `get_info` reply with no value: a protocol mismatch the host
/// must reject rather than treat as an empty string.
pub(crate) fn info_malformed(request_id: u64) -> Response {
    response(
        request_id,
        response::Body::GetInfo(GetInfoResponse {
            success: true,
            sql_state: String::new(),
            error_message: String::new(),
            value: None,
            diagnostics: Vec::new(),
        }),
    )
}

/// Whether the mock advertises `HelloResponse.supports_wide_decimal`. On by
/// default; `MOCK_SIDECAR_WIDE_DECIMAL=0` disables it so the missing-capability
/// path is testable.
pub(crate) fn wide_decimal_advertised() -> bool {
    env_var("MOCK_SIDECAR_WIDE_DECIMAL").is_none_or(|value| value != "0")
}

/// Whether the mock advertises `HelloResponse.supports_type_info` (ADR 0026).
/// On by default; `MOCK_SIDECAR_TYPE_INFO=0` withholds it so the host-local
/// fallback stays testable.
pub(crate) fn type_info_advertised() -> bool {
    env_var("MOCK_SIDECAR_TYPE_INFO").is_none_or(|value| value != "0")
}

/// Whether the mock advertises `HelloResponse.supports_raw_sql`: only the
/// `raw-sql` mode opts out of host normalization (ADR 0022 §4).
pub(crate) fn raw_sql_advertised(mode: &str) -> bool {
    mode == "raw-sql"
}

/// Whether the mock advertises `HelloResponse.supports_get_info_advertisement`
/// (ADR 0028). On by default with an empty value list;
/// `MOCK_SIDECAR_WITHHOLD_GET_INFO_VALUES=1` withholds the bit.
pub(crate) fn get_info_advertised() -> bool {
    !env_flag("MOCK_SIDECAR_WITHHOLD_GET_INFO_VALUES")
}

/// Whether the mock advertises `HelloResponse.supports_txn_capable` (ADR 0027).
/// On by default; `MOCK_SIDECAR_WITHHOLD_TXN_CAPABLE=1` withholds it.
pub(crate) fn txn_capable_advertised() -> bool {
    !env_flag("MOCK_SIDECAR_WITHHOLD_TXN_CAPABLE")
}

/// Whether the transaction fixture mode is enabled (`MOCK_SIDECAR_TRANSACTIONS=1`,
/// ADR 0036). The mode only takes effect when the host also advertised
/// `HelloRequest.supports_transactions`.
pub(crate) fn transactions_mode() -> bool {
    env_flag("MOCK_SIDECAR_TRANSACTIONS")
}

/// Whether the mock advertises `HelloResponse.supports_parameter_arrays`
/// (ADR 0029). On by default; `MOCK_SIDECAR_WITHHOLD_PARAMETER_ARRAYS=1`
/// withholds it so the host's `HYC00` gate stays testable.
pub(crate) fn parameter_arrays_advertised() -> bool {
    !env_flag("MOCK_SIDECAR_WITHHOLD_PARAMETER_ARRAYS")
}

/// Whether the mock advertises `HelloResponse.supports_user_name` (ADR 0037).
/// On by default; `MOCK_SIDECAR_WITHHOLD_USER_NAME=1` withholds it so the host
/// fallback stays testable.
pub(crate) fn user_name_advertised() -> bool {
    !env_flag("MOCK_SIDECAR_WITHHOLD_USER_NAME")
}

/// Whether any per-InfoType `SQL_USER_NAME` fixture switch is configured.
pub(crate) fn user_name_configured() -> bool {
    std::env::var("MOCK_SIDECAR_USER_NAME").is_ok()
        || env_var("MOCK_SIDECAR_USER_NAME_FAIL_SQLSTATE").is_some()
        || env_var("MOCK_SIDECAR_USER_NAME_MALFORMED").is_some()
}

/// Answer a connected `get_info` request for `SQL_USER_NAME` (InfoType 47)
/// from the per-InfoType fixture switches (ADR 0037).
pub(crate) fn user_name_reply(request_id: u64) -> Response {
    if let Some(state) = env_var("MOCK_SIDECAR_USER_NAME_FAIL_SQLSTATE") {
        let message = env_var("MOCK_SIDECAR_USER_NAME_FAIL_MESSAGE")
            .unwrap_or_else(|| "mock SQL_USER_NAME failure".to_owned());
        return info_failure(request_id, &state, &message);
    }
    if let Some(case) = env_var("MOCK_SIDECAR_USER_NAME_MALFORMED") {
        return match case.as_str() {
            "number" => info_number(request_id, 47),
            "missing" => info_malformed(request_id),
            _ => info_failure(
                request_id,
                "HY000",
                &format!("unknown MOCK_SIDECAR_USER_NAME_MALFORMED case {case:?}"),
            ),
        };
    }
    // Read directly (not the empty-filtering `env_var` helper) so
    // `MOCK_SIDECAR_USER_NAME=` expresses an empty-string reply.
    let value = std::env::var("MOCK_SIDECAR_USER_NAME").unwrap_or_else(|_| "mock_user".to_owned());
    info_text(request_id, &value)
}

/// Whether any per-InfoType `SQL_TXN_CAPABLE` fixture switch is configured.
pub(crate) fn txn_capable_configured() -> bool {
    env_var("MOCK_SIDECAR_TXN_CAPABLE").is_some()
        || env_var("MOCK_SIDECAR_TXN_CAPABLE_FAIL_SQLSTATE").is_some()
        || env_var("MOCK_SIDECAR_TXN_CAPABLE_MALFORMED").is_some()
}

/// Answer a connected `get_info` request for `SQL_TXN_CAPABLE` (InfoType 46)
/// from the per-InfoType fixture switches (ADR 0027). `default_value` is
/// `SQL_TC_DML` (1) in transaction mode and `SQL_TC_NONE` (0) otherwise
/// (ADR 0036).
pub(crate) fn txn_capable_reply(request_id: u64, default_value: i64) -> Response {
    if let Some(state) = env_var("MOCK_SIDECAR_TXN_CAPABLE_FAIL_SQLSTATE") {
        let message = env_var("MOCK_SIDECAR_TXN_CAPABLE_FAIL_MESSAGE")
            .unwrap_or_else(|| "mock SQL_TXN_CAPABLE failure".to_owned());
        return info_failure(request_id, &state, &message);
    }
    if let Some(case) = env_var("MOCK_SIDECAR_TXN_CAPABLE_MALFORMED") {
        return match case.as_str() {
            "text" => info_text(request_id, "2"),
            "missing" => info_malformed(request_id),
            "out-of-range" => info_number(request_id, 5),
            _ => info_failure(
                request_id,
                "HY000",
                &format!("unknown MOCK_SIDECAR_TXN_CAPABLE_MALFORMED case {case:?}"),
            ),
        };
    }
    let value = env_var("MOCK_SIDECAR_TXN_CAPABLE")
        .and_then(|raw| raw.trim().parse::<i64>().ok())
        .filter(|value| (0..=4).contains(value))
        .unwrap_or(default_value);
    info_number(request_id, value)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum GetInfoFixtureFormat {
    YesNo,
    Text,
    SmallInt,
    Integer,
}

/// The mock's own table of the 61 advertisable InfoTypes (canonical ODBC 3.x
/// names, ids, and formats), independent of the host's `info` module.
const GET_INFO_FIXTURE: &[(&str, u32, GetInfoFixtureFormat)] = &[
    (
        "SQL_AGGREGATE_FUNCTIONS",
        169,
        GetInfoFixtureFormat::Integer,
    ),
    ("SQL_CORRELATION_NAME", 74, GetInfoFixtureFormat::SmallInt),
    ("SQL_IDENTIFIER_CASE", 28, GetInfoFixtureFormat::SmallInt),
    (
        "SQL_QUOTED_IDENTIFIER_CASE",
        93,
        GetInfoFixtureFormat::SmallInt,
    ),
    ("SQL_MULT_RESULT_SETS", 36, GetInfoFixtureFormat::YesNo),
    ("SQL_SEARCH_PATTERN_ESCAPE", 14, GetInfoFixtureFormat::Text),
    ("SQL_SQL92_PREDICATES", 160, GetInfoFixtureFormat::Integer),
    ("SQL_GROUP_BY", 88, GetInfoFixtureFormat::SmallInt),
    (
        "SQL_MAX_COLUMNS_IN_GROUP_BY",
        97,
        GetInfoFixtureFormat::SmallInt,
    ),
    (
        "SQL_MAX_COLUMNS_IN_ORDER_BY",
        99,
        GetInfoFixtureFormat::SmallInt,
    ),
    (
        "SQL_MAX_COLUMNS_IN_SELECT",
        100,
        GetInfoFixtureFormat::SmallInt,
    ),
    (
        "SQL_MAX_CATALOG_NAME_LEN",
        34,
        GetInfoFixtureFormat::SmallInt,
    ),
    (
        "SQL_MAX_SCHEMA_NAME_LEN",
        32,
        GetInfoFixtureFormat::SmallInt,
    ),
    ("SQL_MAX_TABLE_NAME_LEN", 35, GetInfoFixtureFormat::SmallInt),
    (
        "SQL_MAX_COLUMN_NAME_LEN",
        30,
        GetInfoFixtureFormat::SmallInt,
    ),
    ("SQL_CATALOG_LOCATION", 114, GetInfoFixtureFormat::SmallInt),
    ("SQL_COLUMN_ALIAS", 87, GetInfoFixtureFormat::YesNo),
    ("SQL_CATALOG_NAME", 10003, GetInfoFixtureFormat::YesNo),
    (
        "SQL_ORDER_BY_COLUMNS_IN_SELECT",
        90,
        GetInfoFixtureFormat::YesNo,
    ),
    ("SQL_IDENTIFIER_QUOTE_CHAR", 29, GetInfoFixtureFormat::Text),
    ("SQL_CATALOG_NAME_SEPARATOR", 41, GetInfoFixtureFormat::Text),
    ("SQL_CATALOG_TERM", 42, GetInfoFixtureFormat::Text),
    ("SQL_SCHEMA_TERM", 39, GetInfoFixtureFormat::Text),
    ("SQL_TABLE_TERM", 45, GetInfoFixtureFormat::Text),
    ("SQL_OJ_CAPABILITIES", 115, GetInfoFixtureFormat::Integer),
    (
        "SQL_SQL92_RELATIONAL_JOIN_OPERATORS",
        161,
        GetInfoFixtureFormat::Integer,
    ),
    (
        "SQL_SQL92_VALUE_EXPRESSIONS",
        165,
        GetInfoFixtureFormat::Integer,
    ),
    ("SQL_CONVERT_FUNCTIONS", 48, GetInfoFixtureFormat::Integer),
    ("SQL_CONVERT_BIGINT", 53, GetInfoFixtureFormat::Integer),
    ("SQL_CONVERT_BIT", 55, GetInfoFixtureFormat::Integer),
    ("SQL_CONVERT_DECIMAL", 58, GetInfoFixtureFormat::Integer),
    ("SQL_CONVERT_DOUBLE", 59, GetInfoFixtureFormat::Integer),
    ("SQL_CONVERT_FLOAT", 60, GetInfoFixtureFormat::Integer),
    ("SQL_CONVERT_INTEGER", 61, GetInfoFixtureFormat::Integer),
    ("SQL_CONVERT_NUMERIC", 63, GetInfoFixtureFormat::Integer),
    ("SQL_CONVERT_REAL", 64, GetInfoFixtureFormat::Integer),
    ("SQL_CONVERT_SMALLINT", 65, GetInfoFixtureFormat::Integer),
    ("SQL_CONVERT_TINYINT", 68, GetInfoFixtureFormat::Integer),
    ("SQL_CONVERT_BINARY", 54, GetInfoFixtureFormat::Integer),
    ("SQL_CONVERT_VARBINARY", 69, GetInfoFixtureFormat::Integer),
    (
        "SQL_CONVERT_LONGVARBINARY",
        71,
        GetInfoFixtureFormat::Integer,
    ),
    ("SQL_CONVERT_CHAR", 56, GetInfoFixtureFormat::Integer),
    ("SQL_CONVERT_LONGVARCHAR", 62, GetInfoFixtureFormat::Integer),
    ("SQL_CONVERT_VARCHAR", 70, GetInfoFixtureFormat::Integer),
    ("SQL_CONVERT_WCHAR", 122, GetInfoFixtureFormat::Integer),
    (
        "SQL_CONVERT_WLONGVARCHAR",
        125,
        GetInfoFixtureFormat::Integer,
    ),
    ("SQL_CONVERT_WVARCHAR", 126, GetInfoFixtureFormat::Integer),
    ("SQL_CONVERT_DATE", 57, GetInfoFixtureFormat::Integer),
    ("SQL_CONVERT_TIME", 66, GetInfoFixtureFormat::Integer),
    ("SQL_CONVERT_TIMESTAMP", 67, GetInfoFixtureFormat::Integer),
    (
        "SQL_CONVERT_INTERVAL_DAY_TIME",
        123,
        GetInfoFixtureFormat::Integer,
    ),
    (
        "SQL_CONVERT_INTERVAL_YEAR_MONTH",
        124,
        GetInfoFixtureFormat::Integer,
    ),
    ("SQL_CONVERT_GUID", 173, GetInfoFixtureFormat::Integer),
    ("SQL_STRING_FUNCTIONS", 50, GetInfoFixtureFormat::Integer),
    ("SQL_NUMERIC_FUNCTIONS", 49, GetInfoFixtureFormat::Integer),
    ("SQL_TIMEDATE_FUNCTIONS", 52, GetInfoFixtureFormat::Integer),
    ("SQL_SYSTEM_FUNCTIONS", 51, GetInfoFixtureFormat::Integer),
    (
        "SQL_TIMEDATE_ADD_INTERVALS",
        109,
        GetInfoFixtureFormat::Integer,
    ),
    (
        "SQL_TIMEDATE_DIFF_INTERVALS",
        110,
        GetInfoFixtureFormat::Integer,
    ),
    ("SQL_CATALOG_USAGE", 92, GetInfoFixtureFormat::Integer),
    ("SQL_SCHEMA_USAGE", 91, GetInfoFixtureFormat::Integer),
];

fn fixture_value(info_type: u32, value: get_info_value::Value) -> GetInfoValue {
    GetInfoValue {
        info_type,
        value: Some(value),
    }
}

fn parse_fixture_unsigned(name: &str, payload: &str, max: u64) -> Result<u64, String> {
    if payload.is_empty() || !payload.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(format!(
            "MOCK_SIDECAR_GET_INFO_VALUES {name}: payload {payload:?} is not an unsigned decimal number"
        ));
    }
    let number: u64 = payload.parse().map_err(|_| {
        format!(
            "MOCK_SIDECAR_GET_INFO_VALUES {name}: payload {payload:?} does not fit the InfoType width"
        )
    })?;
    if number > max {
        return Err(format!(
            "MOCK_SIDECAR_GET_INFO_VALUES {name}: payload {payload:?} does not fit the InfoType width"
        ));
    }
    Ok(number)
}

fn malformed_fixture_entries(case: &str) -> Result<Vec<GetInfoValue>, String> {
    let entries = match case {
        "unknown" => vec![fixture_value(180, get_info_value::Value::Number(0))],
        "non-advertisable" => vec![fixture_value(118, get_info_value::Value::Number(0))],
        "txn-capable" => vec![fixture_value(46, get_info_value::Value::Number(4))],
        "driver-name" => vec![fixture_value(
            6,
            get_info_value::Value::Text("advertised.dll".to_owned()),
        )],
        "wrong-variant" => vec![fixture_value(
            88,
            get_info_value::Value::Text("1".to_owned()),
        )],
        "out-of-width" => vec![fixture_value(88, get_info_value::Value::Number(65_536))],
        "missing-value" => vec![GetInfoValue {
            info_type: 88,
            value: None,
        }],
        "duplicate" => vec![
            fixture_value(88, get_info_value::Value::Number(1)),
            fixture_value(88, get_info_value::Value::Number(2)),
        ],
        "bad-yes-no" => vec![fixture_value(
            87,
            get_info_value::Value::Text("y".to_owned()),
        )],
        "long-text" => vec![fixture_value(
            42,
            get_info_value::Value::Text("x".repeat(129)),
        )],
        "name-len-over-128" => vec![fixture_value(35, get_info_value::Value::Number(129))],
        other => {
            return Err(format!(
                "MOCK_SIDECAR_GET_INFO_VALUES_MALFORMED names an unknown case {other:?}"
            ));
        }
    };
    Ok(entries)
}

/// The `HelloResponse.get_info_values` fixture list: the configured valid
/// entries followed by one malformed entry when a malformed case is set.
pub(crate) fn get_info_values_fixture() -> Result<Vec<GetInfoValue>, String> {
    let mut values = Vec::new();
    if let Some(raw) = env_var("MOCK_SIDECAR_GET_INFO_VALUES") {
        for segment in raw.split(',') {
            if segment.trim().is_empty() {
                continue;
            }
            let Some((name, payload)) = segment.split_once('=') else {
                return Err(format!(
                    "MOCK_SIDECAR_GET_INFO_VALUES entry {segment:?} must be <InfoTypeName>=<payload>"
                ));
            };
            let name = name.trim();
            let Some((info_type, format)) = GET_INFO_FIXTURE
                .iter()
                .find(|(candidate, _, _)| *candidate == name)
                .map(|(_, info_type, format)| (*info_type, *format))
            else {
                return Err(format!(
                    "MOCK_SIDECAR_GET_INFO_VALUES names an unknown InfoType {name:?}"
                ));
            };
            let value = match format {
                GetInfoFixtureFormat::Text | GetInfoFixtureFormat::YesNo => {
                    get_info_value::Value::Text(payload.to_owned())
                }
                GetInfoFixtureFormat::SmallInt => get_info_value::Value::Number(
                    parse_fixture_unsigned(name, payload, u64::from(u16::MAX))?,
                ),
                GetInfoFixtureFormat::Integer => get_info_value::Value::Number(
                    parse_fixture_unsigned(name, payload, u64::from(u32::MAX))?,
                ),
            };
            values.push(fixture_value(info_type, value));
        }
    }
    if let Some(case) = env_var("MOCK_SIDECAR_GET_INFO_VALUES_MALFORMED") {
        values.extend(malformed_fixture_entries(&case)?);
    }
    Ok(values)
}

/// Whether any enumeration fixture variable opts the mock into advertising
/// `HelloResponse.supports_enumeration` (ADR 0019).
pub(crate) fn enumeration_advertised() -> bool {
    [
        "MOCK_SIDECAR_ENUMERATE",
        "MOCK_SIDECAR_ENUMERATE_SCHEMAS",
        "MOCK_SIDECAR_ENUMERATE_UNSUPPORTED_SCOPES",
        "MOCK_SIDECAR_ENUMERATE_FAIL_SQLSTATE",
        "MOCK_SIDECAR_ENUMERATE_FAIL_MESSAGE",
        "MOCK_SIDECAR_ENUMERATE_HANG_MS",
    ]
    .iter()
    .any(|name| env_var(name).is_some())
}

/// The scope names the fixture recognizes in a comma-separated list.
pub(crate) fn enumeration_scope(name: &str) -> Option<EnumerateScope> {
    match name {
        "databases" => Some(EnumerateScope::Databases),
        "schemas" => Some(EnumerateScope::Schemas),
        _ => None,
    }
}

/// Answer an `EnumerateRequest` from the fixture environment (ADR 0019).
///
/// Unconfigured frames answer defensively; the no-probe tests never send one.
pub(crate) fn enumerate_reply(request_id: u64, request: &EnumerateRequest) -> Response {
    if let Some(hang) =
        env_var("MOCK_SIDECAR_ENUMERATE_HANG_MS").and_then(|value| value.trim().parse::<u64>().ok())
    {
        std::thread::sleep(std::time::Duration::from_millis(hang));
    }

    let reply = if !enumeration_advertised() {
        EnumerateResponse {
            supported: false,
            success: false,
            sql_state: "HYC00".to_owned(),
            error_message: "enumeration is not configured".to_owned(),
            ..Default::default()
        }
    } else if env_list("MOCK_SIDECAR_ENUMERATE_UNSUPPORTED_SCOPES")
        .iter()
        .filter_map(|name| enumeration_scope(name))
        .any(|scope| scope as i32 == request.scope)
    {
        EnumerateResponse {
            supported: false,
            success: false,
            ..Default::default()
        }
    } else if env_var("MOCK_SIDECAR_ENUMERATE_FAIL_SQLSTATE").is_some()
        || env_var("MOCK_SIDECAR_ENUMERATE_FAIL_MESSAGE").is_some()
    {
        EnumerateResponse {
            supported: true,
            success: false,
            sql_state: env_var("MOCK_SIDECAR_ENUMERATE_FAIL_SQLSTATE").unwrap_or_default(),
            error_message: env_var("MOCK_SIDECAR_ENUMERATE_FAIL_MESSAGE").unwrap_or_default(),
            ..Default::default()
        }
    } else if request.scope == EnumerateScope::Databases as i32 {
        enumeration_success(env_list("MOCK_SIDECAR_ENUMERATE"), request.max_items)
    } else if request.scope == EnumerateScope::Schemas as i32 {
        enumeration_success(
            env_list("MOCK_SIDECAR_ENUMERATE_SCHEMAS"),
            request.max_items,
        )
    } else {
        // The host never sends UNSPECIFIED; treat any unknown scope as not
        // offered rather than panicking on an unexpected frame.
        EnumerateResponse {
            supported: false,
            success: false,
            ..Default::default()
        }
    };

    response(request_id, response::Body::Enumerate(reply))
}

/// A successful enumeration reply bounded by `max_items` (0 means 1,024).
pub(crate) fn enumeration_success(mut names: Vec<String>, max_items: u32) -> EnumerateResponse {
    let limit = if max_items == 0 {
        1_024
    } else {
        max_items as usize
    };
    let truncated = names.len() > limit;
    names.truncate(limit);
    EnumerateResponse {
        supported: true,
        success: true,
        names,
        truncated,
        ..Default::default()
    }
}

/// A comma-separated `MOCK_SIDECAR_*` list: each entry trimmed, empty entries
/// dropped, and an unset or empty variable yields an empty list.
pub(crate) fn env_list(name: &str) -> Vec<String> {
    env_var(name)
        .map(|value| {
            value
                .split(',')
                .map(str::trim)
                .filter(|entry| !entry.is_empty())
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default()
}

/// A truthy `MOCK_SIDECAR_*` switch (`1`, `true`, or `yes`).
pub(crate) fn env_flag(name: &str) -> bool {
    env_var(name).is_some_and(|value| {
        matches!(
            value.trim().to_ascii_lowercase().as_str(),
            "1" | "true" | "yes"
        )
    })
}
