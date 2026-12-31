use crate::*;

/// The first browse level the mock returns: server, user, and password.
const LEVEL_ONE: &str = "SERVER:Server={db1,db2};UID:User=?;PWD:Password=?";
/// The first browse level with a surrogate pair, for `SQLBrowseConnectW`
/// truncation tests (`MOCK_SIDECAR_BROWSE_SURROGATE=1`).
const LEVEL_ONE_SURROGATE: &str = "SERVER:Server={\u{1F600}db1,db2};UID:User=?;PWD:Password=?";
/// The second browse level the mock returns: the database.
const LEVEL_TWO: &str = "*DATABASE:Database={app,test}";

/// Per-connection browse state: the current level and the recorded keywords.
#[derive(Default)]
pub(crate) struct BrowseState {
    step: u8,
    keywords: HashMap<String, String>,
}

/// Whether the mock advertises `HelloResponse.supports_browse_connect`.
/// Advertised by default; `MOCK_SIDECAR_BROWSE_CONNECT=0` withholds it.
pub(crate) fn browse_connect_advertised() -> bool {
    env_var("MOCK_SIDECAR_BROWSE_CONNECT").is_none_or(|value| value != "0")
}

/// Answer one `browse_connect` request with the deterministic three-level
/// sequence, or the configured failure.
pub(crate) fn browse_connect_reply(
    request_id: u64,
    connection_id: u64,
    input: &str,
    auth: Option<&AuthMaterial>,
    mode: Mode,
    connections: &HashMap<u64, bool>,
    browse: &mut HashMap<u64, BrowseState>,
) -> Response {
    if matches!(mode, Mode::BrowseFail) {
        let state = env_var("MOCK_SIDECAR_SQLSTATE").unwrap_or_else(|| "08001".to_owned());
        let message =
            env_var("MOCK_SIDECAR_MESSAGE").unwrap_or_else(|| "mock browse failure".to_owned());
        return browse_failure(request_id, &state, &message);
    }
    if !connections.contains_key(&connection_id) {
        return browse_failure(request_id, "08003", "connection not open");
    }
    // Reject malformed material without recording it or advancing the step.
    if let Some(material) = auth {
        match validate_auth(material) {
            Err(message) => return browse_failure(request_id, "HY000", &message),
            Ok(_) => record_auth(material),
        }
    }

    let submitted = parse_keywords(input);
    let state = browse.entry(connection_id).or_default();
    match state.step {
        0 => {
            record_keywords(state, &submitted);
            record_basic_material(state, auth);
            state.step = 1;
            browse_success(request_id, false, level_one(), Vec::new())
        }
        1 => {
            let server = submitted
                .iter()
                .find(|(key, _)| key == "SERVER")
                .map(|(_, value)| value.as_str());
            if server.is_none_or(|value| value.trim().is_empty()) {
                return browse_success(
                    request_id,
                    false,
                    level_one(),
                    vec![browse_diagnostic(
                        "01S00",
                        "mock browse request is missing a required attribute",
                    )],
                );
            }
            record_keywords(state, &submitted);
            record_basic_material(state, auth);
            state.step = 2;
            browse_success(request_id, false, LEVEL_TWO.to_owned(), Vec::new())
        }
        _ => {
            record_keywords(state, &submitted);
            record_basic_material(state, auth);
            let completed = completed_string(state);
            let mut diagnostics = Vec::new();
            if env_flag("MOCK_SIDECAR_BROWSE_WARN") {
                diagnostics.push(browse_diagnostic("01000", "mock browse warning"));
            }
            state.step = state.step.saturating_add(1);
            browse_success(request_id, true, completed, diagnostics)
        }
    }
}

/// Leftover `UID`/`PWD` from Basic material fill the completed string only
/// when the wire strings did not already record them (first occurrence wins).
fn record_basic_material(state: &mut BrowseState, auth: Option<&AuthMaterial>) {
    let Some(AuthMaterial {
        kind: Some(auth_material::Kind::Basic(basic)),
    }) = auth
    else {
        return;
    };
    if !basic.user.is_empty() {
        state
            .keywords
            .entry("UID".to_owned())
            .or_insert_with(|| basic.user.clone());
    }
    state
        .keywords
        .entry("PWD".to_owned())
        .or_insert_with(|| basic.password.clone());
}

/// The level-1 result string; a test-only knob injects a surrogate pair for
/// the wide pair-safe truncation host test.
fn level_one() -> String {
    if env_flag("MOCK_SIDECAR_BROWSE_SURROGATE") {
        LEVEL_ONE_SURROGATE.to_owned()
    } else {
        LEVEL_ONE.to_owned()
    }
}

/// Record the recognized browse keywords, keeping the first occurrence across
/// the whole sequence.
fn record_keywords(state: &mut BrowseState, submitted: &[(String, String)]) {
    const RECOGNIZED: [&str; 6] = ["SERVER", "UID", "PWD", "DATABASE", "DSN", "DRIVER"];
    for (key, value) in submitted {
        if !RECOGNIZED.contains(&key.as_str()) {
            continue;
        }
        state
            .keywords
            .entry(key.clone())
            .or_insert_with(|| value.clone());
    }
}

/// Render the completed connection string from the recorded keywords in the
/// frozen order, ignoring `DSN`, `DRIVER`, and unknown keys.
fn completed_string(state: &BrowseState) -> String {
    let mut out = String::new();
    for key in ["SERVER", "UID", "PWD", "DATABASE"] {
        if let Some(value) = state.keywords.get(key) {
            out.push_str(key);
            out.push('=');
            out.push_str(&quote_value(value));
            out.push(';');
        }
    }
    out
}

/// Parse a browse request string into first-occurrence uppercase keywords.
fn parse_keywords(text: &str) -> Vec<(String, String)> {
    let bytes = text.as_bytes();
    let len = bytes.len();
    let mut entries: Vec<(String, String)> = Vec::new();
    let mut index = 0;
    while index < len {
        let start = index;
        while index < len && bytes[index] != b'=' && bytes[index] != b';' {
            index += 1;
        }
        if index >= len {
            break;
        }
        if bytes[index] == b';' {
            index += 1;
            continue;
        }
        let key = text[start..index].trim().to_ascii_uppercase();
        index += 1;
        while index < len && matches!(bytes[index], b' ' | b'\t') {
            index += 1;
        }
        let value = if index < len && bytes[index] == b'{' {
            index += 1;
            let mut decoded = String::new();
            while index < len {
                if bytes[index] == b'}' {
                    if index + 1 < len && bytes[index + 1] == b'}' {
                        decoded.push('}');
                        index += 2;
                    } else {
                        index += 1;
                        break;
                    }
                } else {
                    let Some(character) = text[index..].chars().next() else {
                        break;
                    };
                    decoded.push(character);
                    index += character.len_utf8();
                }
            }
            while index < len && bytes[index] != b';' {
                index += 1;
            }
            decoded
        } else {
            let value_start = index;
            while index < len && bytes[index] != b';' {
                index += 1;
            }
            text[value_start..index]
                .trim_matches(|character| matches!(character, ' ' | '\t'))
                .to_owned()
        };
        if index < len && bytes[index] == b';' {
            index += 1;
        }
        if !key.is_empty()
            && !entries
                .iter()
                .any(|(existing, _)| existing.eq_ignore_ascii_case(&key))
        {
            entries.push((key, value));
        }
    }
    entries
}

/// Quote a completed connection-string value with the ODBC grammar.
fn quote_value(value: &str) -> String {
    let needs_braces = value.contains([
        '[', ']', '{', '}', '(', ')', ',', ';', '?', '*', '=', '!', '@',
    ]) || value.trim() != value;
    if !needs_braces {
        return value.to_owned();
    }
    format!("{{{}}}", value.replace('}', "}}"))
}

fn browse_diagnostic(sql_state: &str, message: &str) -> Diagnostic {
    Diagnostic {
        sql_state: sql_state.to_owned(),
        native_error: 0,
        message: message.to_owned(),
        row_number: 0,
        column_number: 0,
        class_origin: String::new(),
    }
}

fn browse_success(
    request_id: u64,
    complete: bool,
    out_connection_string: String,
    diagnostics: Vec<Diagnostic>,
) -> Response {
    response(
        request_id,
        response::Body::BrowseConnect(BrowseConnectResponse {
            success: true,
            sql_state: String::new(),
            error_message: String::new(),
            complete,
            out_connection_string,
            diagnostics,
        }),
    )
}

fn browse_failure(request_id: u64, sql_state: &str, error_message: &str) -> Response {
    response(
        request_id,
        response::Body::BrowseConnect(BrowseConnectResponse {
            success: false,
            sql_state: sql_state.to_owned(),
            error_message: error_message.to_owned(),
            complete: false,
            out_connection_string: String::new(),
            diagnostics: Vec::new(),
        }),
    )
}
