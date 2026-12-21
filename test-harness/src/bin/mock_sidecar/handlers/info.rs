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

/// Whether the mock advertises `HelloResponse.supports_raw_sql`: only the
/// `raw-sql` mode opts out of host normalization (ADR 0022 §4).
pub(crate) fn raw_sql_advertised(mode: &str) -> bool {
    mode == "raw-sql"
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
