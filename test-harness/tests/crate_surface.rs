//! Red contract tests for the crate-surface spec
//! (`docs/test-specs/phase-11/crate-surface.md`).
//!
//! These read the repository tree directly. They fail on the pre-implementation
//! tree and pass once the coder adds the visibility facade and `sdk-internals`
//! feature, gates the test seams behind `test-seams`, and lands the repo
//! hygiene items.

#![allow(clippy::too_many_lines)]

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

const INTERNAL_MODULES: [&str; 14] = [
    "config",
    "connstr",
    "error",
    "ipc",
    "launcher",
    "oauth",
    "odbc",
    "platform",
    "secret",
    "session",
    "setup_engine",
    "sidecar",
    "transport",
    "test_certs",
];

const SDK_INTERNALS_MODULES: [&str; 7] = [
    "config",
    "error",
    "ipc",
    "odbc",
    "platform",
    "setup_engine",
    "transport",
];

const API_REEXPORTS: &[(&[&str], &str)] = &[
    (&["config"], "DriverConfig"),
    (&["error"], "ConfigError"),
    (&["odbc", "connect"], "HostConnectionTester"),
    (&["odbc", "connect"], "HostEnumerator"),
    (&["platform"], "decode_ansi"),
    (&["platform"], "encode_ansi"),
    (&["platform"], "registry"),
    (&["setup_engine", "dialog"], "Win32Dialog"),
    (&["setup_engine"], "dsn"),
    (&["setup_engine", "engine"], "Confirmation"),
    (&["setup_engine", "engine"], "DialogOutcome"),
    (&["setup_engine", "engine"], "EngineError"),
    (&["setup_engine", "engine"], "Mode"),
    (&["setup_engine", "engine"], "NameField"),
    (&["setup_engine", "engine"], "Outcome"),
    (&["setup_engine", "engine"], "PWD_KEY"),
    (&["setup_engine", "engine"], "RunOptions"),
    (&["setup_engine", "engine"], "ScriptedDialog"),
    (&["setup_engine", "engine"], "SetupConfirm"),
    (&["setup_engine", "engine"], "SetupDialog"),
    (&["setup_engine", "engine"], "SetupEngine"),
    (&["setup_engine", "registry"], "ODBCINI_ROOT_ENV"),
    (&["setup_engine", "registry"], "OdbcIni"),
    (&["setup_engine", "registry"], "Scope"),
];

const SETUP_API_NAMES: [&str; 24] = [
    "DriverConfig",
    "ConfigError",
    "HostConnectionTester",
    "HostEnumerator",
    "decode_ansi",
    "encode_ansi",
    "registry",
    "Win32Dialog",
    "dsn",
    "Confirmation",
    "DialogOutcome",
    "EngineError",
    "Mode",
    "NameField",
    "Outcome",
    "PWD_KEY",
    "RunOptions",
    "ScriptedDialog",
    "SetupConfirm",
    "SetupDialog",
    "SetupEngine",
    "ODBCINI_ROOT_ENV",
    "OdbcIni",
    "Scope",
];

const SEAM_ITEMS: &[(&str, &[&str])] = &[
    (
        "sdk/src/oauth/browser.rs",
        &[
            "SCRIPTED_BROWSER",
            "install_scripted_browser",
            "take_scripted_browser",
        ],
    ),
    (
        "sdk/src/oauth/device.rs",
        &[
            "SCRIPTED_PRESENTER",
            "SCRIPTED_CLOCK",
            "install_scripted_device_code_presenter",
            "take_scripted_device_code_presenter",
            "install_scripted_device_code_clock",
            "take_scripted_device_code_clock",
        ],
    ),
    (
        "sdk/src/oauth/discovery.rs",
        &[
            "SCRIPTED_DISCOVERY_CLOCK",
            "install_scripted_discovery_clock",
            "take_scripted_discovery_clock",
        ],
    ),
    (
        "sdk/src/oauth/http.rs",
        &[
            "SCRIPTED_TRANSPORT",
            "install_scripted_transport",
            "take_scripted_transport",
        ],
    ),
    (
        "sdk/src/odbc/auth/seams.rs",
        &[
            "SCRIPTED_TOKEN_CLOCK",
            "install_scripted_token_clock",
            "take_scripted_token_clock",
            "clear_token_cache",
        ],
    ),
    (
        "sdk/src/setup_engine/engine.rs",
        &[
            "SCRIPTED_DIALOG",
            "install_scripted_dialog",
            "take_scripted_dialog",
        ],
    ),
];

fn repo_root() -> PathBuf {
    match PathBuf::from(env!("CARGO_MANIFEST_DIR")).parent() {
        Some(parent) => parent.to_path_buf(),
        None => PathBuf::from(env!("CARGO_MANIFEST_DIR")),
    }
}

fn read_normalized(path: &Path) -> Result<String, String> {
    std::fs::read_to_string(path)
        .map(|text| text.replace("\r\n", "\n"))
        .map_err(|error| format!("read {}: {error}", path.display()))
}

fn strip_comment(line: &str) -> &str {
    let mut in_string = false;
    let mut escaped = false;
    for (index, ch) in line.char_indices() {
        if in_string {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_string = false;
            }
        } else if ch == '"' {
            in_string = true;
        } else if ch == '#' {
            return &line[..index];
        }
    }
    line
}

fn parse_sections(text: &str) -> BTreeMap<String, BTreeMap<String, String>> {
    let mut sections: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();
    let mut current = String::new();
    for raw_line in text.lines() {
        let line = strip_comment(raw_line).trim();
        if line.is_empty() {
            continue;
        }
        if let Some(rest) = line.strip_prefix('[')
            && let Some(name) = rest.strip_suffix(']')
        {
            current = name.trim().to_string();
            sections.entry(current.clone()).or_default();
            continue;
        }
        if let Some((key, value)) = line.split_once('=') {
            sections
                .entry(current.clone())
                .or_default()
                .insert(key.trim().to_string(), value.trim().to_string());
        }
    }
    sections
}

fn unquote(value: &str) -> &str {
    value
        .strip_prefix('"')
        .and_then(|rest| rest.strip_suffix('"'))
        .unwrap_or(value)
}

fn parse_toml_array(value: &str) -> Vec<String> {
    let trimmed = value.trim();
    let inner = trimmed
        .strip_prefix('[')
        .and_then(|rest| rest.strip_suffix(']'))
        .unwrap_or("");
    let mut items = Vec::new();
    let mut current = String::new();
    let mut in_string = false;
    let mut escaped = false;
    for ch in inner.chars() {
        if in_string {
            if escaped {
                current.push(ch);
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_string = false;
                items.push(current.trim().to_string());
                current.clear();
            } else {
                current.push(ch);
            }
        } else if ch == '"' {
            in_string = true;
            current.clear();
        }
    }
    items
}

fn parse_inline_table(value: &str) -> BTreeMap<String, String> {
    let trimmed = value.trim();
    let inner = trimmed
        .strip_prefix('{')
        .and_then(|rest| rest.strip_suffix('}'))
        .unwrap_or("");
    let mut map = BTreeMap::new();
    let mut depth = 0usize;
    let mut in_string = false;
    let mut escaped = false;
    let mut start = 0usize;
    let mut parts = Vec::new();
    for (index, ch) in inner.char_indices() {
        if in_string {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_string = false;
            }
        } else {
            match ch {
                '"' => in_string = true,
                '[' | '{' | '(' => depth += 1,
                ']' | '}' | ')' => depth = depth.saturating_sub(1),
                ',' if depth == 0 => {
                    parts.push(&inner[start..index]);
                    start = index + 1;
                }
                _ => {}
            }
        }
    }
    parts.push(&inner[start..]);
    for part in parts {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }
        if let Some((key, val)) = part.split_once('=') {
            map.insert(key.trim().to_string(), val.trim().to_string());
        }
    }
    map
}

struct DependencySpec {
    features: Vec<String>,
    default_features: Option<bool>,
}

fn dependency_spec(
    sections: &BTreeMap<String, BTreeMap<String, String>>,
    section: &str,
    name: &str,
) -> Option<DependencySpec> {
    let value = sections.get(section)?.get(name)?;
    let trimmed = value.trim();
    if trimmed.starts_with('{') {
        let table = parse_inline_table(trimmed);
        let features = table
            .get("features")
            .map(|value| parse_toml_array(value))
            .unwrap_or_default();
        let default_features = table
            .get("default-features")
            .map(|value| value.trim() == "true");
        Some(DependencySpec {
            features,
            default_features,
        })
    } else {
        Some(DependencySpec {
            features: Vec::new(),
            default_features: None,
        })
    }
}

fn is_ident_start(byte: u8) -> bool {
    byte.is_ascii_alphabetic() || byte == b'_'
}

fn is_ident_char(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
}

fn raw_string_start(bytes: &[u8], index: usize) -> Option<(usize, usize)> {
    let mut cursor = index;
    if cursor >= bytes.len() {
        return None;
    }
    if bytes[cursor] == b'b' || bytes[cursor] == b'c' {
        if cursor + 1 < bytes.len() && bytes[cursor + 1] == b'r' {
            cursor += 1;
        } else {
            return None;
        }
    }
    if bytes[cursor] != b'r' {
        return None;
    }
    if index > 0 && is_ident_char(bytes[index - 1]) {
        return None;
    }
    cursor += 1;
    let mut hashes = 0usize;
    while cursor < bytes.len() && bytes[cursor] == b'#' {
        hashes += 1;
        cursor += 1;
    }
    if cursor < bytes.len() && bytes[cursor] == b'"' {
        Some((cursor + 1, hashes))
    } else {
        None
    }
}

fn char_literal_end(bytes: &[u8], index: usize) -> Option<usize> {
    if bytes.get(index) != Some(&b'\'') {
        return None;
    }
    let mut cursor = index + 1;
    if cursor >= bytes.len() {
        return None;
    }
    if bytes[cursor] == b'\\' {
        cursor += 1;
        if cursor >= bytes.len() {
            return None;
        }
        if bytes[cursor] == b'x' {
            cursor += 1;
            let mut count = 0;
            while cursor < bytes.len() && count < 2 && bytes[cursor].is_ascii_hexdigit() {
                cursor += 1;
                count += 1;
            }
        } else if bytes[cursor] == b'u' {
            cursor += 1;
            if cursor < bytes.len() && bytes[cursor] == b'{' {
                cursor += 1;
                while cursor < bytes.len() && bytes[cursor] != b'}' {
                    cursor += 1;
                }
                if cursor < bytes.len() {
                    cursor += 1;
                }
            }
        } else {
            cursor += 1;
        }
        if bytes.get(cursor) == Some(&b'\'') {
            Some(cursor + 1)
        } else {
            None
        }
    } else {
        let ch = std::str::from_utf8(&bytes[cursor..]).ok()?.chars().next()?;
        cursor += ch.len_utf8();
        if bytes.get(cursor) == Some(&b'\'') {
            Some(cursor + 1)
        } else {
            None
        }
    }
}

fn strip_rust(source: &str, strip_strings: bool) -> String {
    let bytes = source.as_bytes();
    let mut out = String::with_capacity(source.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'/' && index + 1 < bytes.len() && bytes[index + 1] == b'/' {
            index += 2;
            while index < bytes.len() && bytes[index] != b'\n' {
                index += 1;
            }
            continue;
        }
        if bytes[index] == b'/' && index + 1 < bytes.len() && bytes[index + 1] == b'*' {
            index += 2;
            let mut depth = 1usize;
            while index < bytes.len() && depth > 0 {
                if bytes[index] == b'/' && index + 1 < bytes.len() && bytes[index + 1] == b'*' {
                    depth += 1;
                    index += 2;
                } else if bytes[index] == b'*'
                    && index + 1 < bytes.len()
                    && bytes[index + 1] == b'/'
                {
                    depth -= 1;
                    index += 2;
                } else {
                    if bytes[index] == b'\n' {
                        out.push('\n');
                    }
                    index += 1;
                }
            }
            continue;
        }
        if let Some((content_start, hash_count)) = raw_string_start(bytes, index) {
            let start = index;
            let mut cursor = content_start;
            let mut end = bytes.len();
            while cursor < bytes.len() {
                if bytes[cursor] == b'"' {
                    let mut hashes = 0usize;
                    while cursor + 1 + hashes < bytes.len() && bytes[cursor + 1 + hashes] == b'#' {
                        hashes += 1;
                    }
                    if hashes >= hash_count {
                        end = cursor + 1 + hash_count;
                        break;
                    }
                }
                cursor += 1;
            }
            if strip_strings {
                out.push(' ');
                for &byte in &bytes[content_start..end] {
                    if byte == b'\n' {
                        out.push('\n');
                    }
                }
            } else {
                out.push_str(&source[start..end]);
            }
            index = end;
            continue;
        }
        if let Some(end) = char_literal_end(bytes, index) {
            if strip_strings {
                out.push(' ');
            } else {
                out.push_str(&source[index..end]);
            }
            index = end;
            continue;
        }
        if bytes[index] == b'"' {
            let start = index;
            index += 1;
            while index < bytes.len() {
                if bytes[index] == b'\\' {
                    index += 2;
                } else if bytes[index] == b'"' {
                    index += 1;
                    break;
                } else {
                    index += 1;
                }
            }
            if strip_strings {
                out.push(' ');
                for &byte in &bytes[start..index] {
                    if byte == b'\n' {
                        out.push('\n');
                    }
                }
            } else {
                out.push_str(&source[start..index]);
            }
            continue;
        }
        let ch = source[index..].chars().next().unwrap_or('\0');
        out.push(ch);
        index += ch.len_utf8();
    }
    out
}

fn strip_rust_comments_and_strings(source: &str) -> String {
    strip_rust(source, true)
}

fn strip_rust_comments_only(source: &str) -> String {
    strip_rust(source, false)
}

fn tokenize(text: &str) -> Vec<String> {
    let bytes = text.as_bytes();
    let mut tokens = Vec::new();
    let mut index = 0;
    while index < bytes.len() {
        if is_ident_start(bytes[index]) {
            let start = index;
            while index < bytes.len() && is_ident_char(bytes[index]) {
                index += 1;
            }
            tokens.push(text[start..index].to_string());
        } else {
            let ch = text[index..].chars().next().unwrap_or('\0');
            if !ch.is_whitespace() {
                tokens.push(ch.to_string());
            }
            index += ch.len_utf8();
        }
    }
    tokens
}

fn tokenize_with_strings(text: &str) -> Vec<String> {
    let bytes = text.as_bytes();
    let mut tokens = Vec::new();
    let mut index = 0;
    while index < bytes.len() {
        if is_ident_start(bytes[index]) {
            let start = index;
            while index < bytes.len() && is_ident_char(bytes[index]) {
                index += 1;
            }
            tokens.push(text[start..index].to_string());
        } else if bytes[index] == b'"' {
            let start = index;
            index += 1;
            while index < bytes.len() {
                if bytes[index] == b'\\' {
                    index += 2;
                } else if bytes[index] == b'"' {
                    index += 1;
                    break;
                } else {
                    index += 1;
                }
            }
            tokens.push(text[start..index].to_string());
        } else if bytes[index] == b'\'' {
            if let Some(end) = char_literal_end(bytes, index) {
                tokens.push(text[index..end].to_string());
                index = end;
            } else {
                tokens.push("'".to_string());
                index += 1;
            }
        } else {
            let ch = text[index..].chars().next().unwrap_or('\0');
            if !ch.is_whitespace() {
                tokens.push(ch.to_string());
            }
            index += ch.len_utf8();
        }
    }
    tokens
}

fn contains_identifier(text: &str, name: &str) -> bool {
    let bytes = text.as_bytes();
    for (offset, _) in text.match_indices(name) {
        let before_ok = offset == 0 || !is_ident_char(bytes[offset - 1]);
        let after = offset + name.len();
        let after_ok = after >= bytes.len() || !is_ident_char(bytes[after]);
        if before_ok && after_ok {
            return true;
        }
    }
    false
}

fn path_is(path: &[String], expected: &[&str]) -> bool {
    path.len() == expected.len()
        && path
            .iter()
            .zip(expected.iter())
            .all(|(segment, want)| segment == want)
}

#[derive(Debug, Clone)]
struct UseImport {
    path: Vec<String>,
    name: String,
    is_pub: bool,
}

fn is_pub_before(tokens: &[String], use_index: usize) -> bool {
    if use_index == 0 {
        return false;
    }
    let previous = &tokens[use_index - 1];
    if previous == "pub" {
        return true;
    }
    if previous == ")" {
        let mut depth = 1usize;
        let mut index = use_index - 1;
        while index > 0 {
            index -= 1;
            if tokens[index] == ")" {
                depth += 1;
            } else if tokens[index] == "(" {
                depth -= 1;
                if depth == 0 {
                    return index > 0 && tokens[index - 1] == "pub";
                }
            }
        }
    }
    false
}

fn parse_use_tree(
    tokens: &[String],
    pos: &mut usize,
    prefix: &mut Vec<String>,
    is_pub: bool,
    out: &mut Vec<UseImport>,
) {
    loop {
        if *pos >= tokens.len() {
            return;
        }
        let token = tokens[*pos].as_str();
        match token {
            "{" => {
                *pos += 1;
                loop {
                    if *pos >= tokens.len() {
                        return;
                    }
                    if tokens[*pos] == "}" {
                        *pos += 1;
                        return;
                    }
                    if tokens[*pos] == "," {
                        *pos += 1;
                        continue;
                    }
                    parse_use_tree(tokens, pos, prefix, is_pub, out);
                }
            }
            "*" => {
                out.push(UseImport {
                    path: prefix.clone(),
                    name: "*".to_string(),
                    is_pub,
                });
                *pos += 1;
                return;
            }
            "as" => {
                *pos += 1;
                if *pos < tokens.len() {
                    out.push(UseImport {
                        path: prefix.clone(),
                        name: tokens[*pos].clone(),
                        is_pub,
                    });
                    *pos += 1;
                }
                return;
            }
            "self" => {
                let name = prefix.last().cloned().unwrap_or_default();
                let path = if prefix.is_empty() {
                    Vec::new()
                } else {
                    prefix[..prefix.len() - 1].to_vec()
                };
                out.push(UseImport { path, name, is_pub });
                *pos += 1;
                return;
            }
            ":" => {
                *pos += 1;
            }
            "," | "}" | ";" => return,
            _ => {
                let ident = tokens[*pos].clone();
                *pos += 1;
                if *pos < tokens.len() && tokens[*pos] == ":" {
                    prefix.push(ident);
                    while *pos < tokens.len() && tokens[*pos] == ":" {
                        *pos += 1;
                    }
                    continue;
                }
                if *pos < tokens.len() && (tokens[*pos] == "{" || tokens[*pos] == "as") {
                    prefix.push(ident);
                    continue;
                }
                out.push(UseImport {
                    path: prefix.clone(),
                    name: ident,
                    is_pub,
                });
                return;
            }
        }
    }
}

fn parse_use_statements(cleaned: &str) -> Vec<UseImport> {
    let tokens = tokenize(cleaned);
    let mut imports = Vec::new();
    let mut index = 0;
    while index < tokens.len() {
        if tokens[index] == "use" {
            let is_pub = is_pub_before(&tokens, index);
            let mut cursor = index + 1;
            let mut prefix = Vec::new();
            parse_use_tree(&tokens, &mut cursor, &mut prefix, is_pub, &mut imports);
            while cursor < tokens.len() && tokens[cursor] != ";" {
                cursor += 1;
            }
            index = cursor + 1;
        } else {
            index += 1;
        }
    }
    imports
}

fn collect_definitions(cleaned: &str) -> BTreeSet<String> {
    let tokens = tokenize(cleaned);
    let mut defined = BTreeSet::new();
    let mut index = 0;
    while index < tokens.len() {
        let token = tokens[index].as_str();
        if matches!(
            token,
            "struct" | "enum" | "fn" | "const" | "static" | "type" | "trait"
        ) {
            if token == "const"
                && tokens.get(index + 1).is_some_and(|next| {
                    matches!(next.as_str(), "fn" | "unsafe" | "async" | "extern")
                })
            {
                index += 1;
                continue;
            }
            if let Some(name) = tokens.get(index + 1)
                && is_ident_start(name.as_bytes()[0])
            {
                defined.insert(name.clone());
            }
        }
        index += 1;
    }
    defined
}

fn declares_mod(source: &str, name: &str) -> bool {
    let cleaned = strip_rust_comments_and_strings(source);
    let tokens = tokenize(&cleaned);
    tokens
        .windows(3)
        .any(|window| window[0] == "mod" && window[1] == name && window[2] == ";")
}

fn read_non_test_cleaned(path: &Path) -> Result<String, String> {
    let text = read_normalized(path)?;
    let cleaned = strip_rust_comments_and_strings(&text);
    Ok(strip_test_code(&cleaned))
}

fn match_cfg_test_attr(text: &str, start: usize) -> Option<usize> {
    let bytes = text.as_bytes();
    if bytes.get(start) != Some(&b'#') {
        return None;
    }
    let mut index = start + 1;
    while index < bytes.len() && bytes[index].is_ascii_whitespace() {
        index += 1;
    }
    if bytes.get(index) != Some(&b'[') {
        return None;
    }
    index += 1;
    while index < bytes.len() && bytes[index].is_ascii_whitespace() {
        index += 1;
    }
    if !text[index..].starts_with("cfg") {
        return None;
    }
    index += 3;
    while index < bytes.len() && bytes[index].is_ascii_whitespace() {
        index += 1;
    }
    if bytes.get(index) != Some(&b'(') {
        return None;
    }
    index += 1;
    while index < bytes.len() && bytes[index].is_ascii_whitespace() {
        index += 1;
    }
    if !text[index..].starts_with("test") {
        return None;
    }
    index += 4;
    while index < bytes.len() && bytes[index].is_ascii_whitespace() {
        index += 1;
    }
    if bytes.get(index) != Some(&b')') {
        return None;
    }
    index += 1;
    while index < bytes.len() && bytes[index].is_ascii_whitespace() {
        index += 1;
    }
    if bytes.get(index) != Some(&b']') {
        return None;
    }
    Some(index + 1)
}

fn skip_attribute(text: &str, start: usize) -> Option<usize> {
    let bytes = text.as_bytes();
    let mut index = start;
    if bytes.get(index) != Some(&b'#') {
        return None;
    }
    index += 1;
    if bytes.get(index) == Some(&b'!') {
        index += 1;
    }
    if bytes.get(index) != Some(&b'[') {
        return None;
    }
    let mut depth = 0usize;
    while index < bytes.len() {
        match bytes[index] {
            b'[' => depth += 1,
            b']' => {
                depth -= 1;
                if depth == 0 {
                    return Some(index + 1);
                }
            }
            _ => {}
        }
        index += 1;
    }
    None
}

fn looks_like_field(text: &str, start: usize) -> bool {
    let bytes = text.as_bytes();
    let mut index = start;
    while index < bytes.len() && bytes[index].is_ascii_whitespace() {
        index += 1;
    }
    if text[index..].starts_with("pub") {
        index += 3;
        while index < bytes.len() && bytes[index].is_ascii_whitespace() {
            index += 1;
        }
        if bytes.get(index) == Some(&b'(') {
            let mut depth = 0usize;
            while index < bytes.len() {
                if bytes[index] == b'(' {
                    depth += 1;
                } else if bytes[index] == b')' {
                    depth -= 1;
                    if depth == 0 {
                        index += 1;
                        break;
                    }
                }
                index += 1;
            }
            while index < bytes.len() && bytes[index].is_ascii_whitespace() {
                index += 1;
            }
        }
    }
    if index >= bytes.len() || !is_ident_start(bytes[index]) {
        return false;
    }
    while index < bytes.len() && is_ident_char(bytes[index]) {
        index += 1;
    }
    while index < bytes.len() && bytes[index].is_ascii_whitespace() {
        index += 1;
    }
    bytes.get(index) == Some(&b':') && bytes.get(index + 1) != Some(&b':')
}

fn skip_item(text: &str, start: usize) -> usize {
    let bytes = text.as_bytes();
    let mut index = start;
    let mut paren = 0usize;
    let mut bracket = 0usize;
    let mut brace = 0usize;
    while index < bytes.len() {
        match bytes[index] {
            b'(' => paren += 1,
            b')' => paren = paren.saturating_sub(1),
            b'[' => bracket += 1,
            b']' => bracket = bracket.saturating_sub(1),
            b'{' => {
                if paren == 0 && bracket == 0 && brace == 0 {
                    let mut depth = 1usize;
                    index += 1;
                    while index < bytes.len() && depth > 0 {
                        match bytes[index] {
                            b'{' => depth += 1,
                            b'}' => depth -= 1,
                            _ => {}
                        }
                        index += 1;
                    }
                    return index;
                }
                brace += 1;
            }
            b'}' => brace = brace.saturating_sub(1),
            b';' if paren == 0 && bracket == 0 && brace == 0 => return index + 1,
            _ => {}
        }
        index += 1;
    }
    index
}

fn strip_test_code(cleaned: &str) -> String {
    let bytes = cleaned.as_bytes();
    let mut out = String::with_capacity(cleaned.len());
    let mut index = 0;
    while index < bytes.len() {
        if let Some(attr_end) = match_cfg_test_attr(cleaned, index) {
            let mut cursor = attr_end;
            loop {
                while cursor < bytes.len() && bytes[cursor].is_ascii_whitespace() {
                    cursor += 1;
                }
                if cursor < bytes.len()
                    && bytes[cursor] == b'#'
                    && let Some(end) = skip_attribute(cleaned, cursor)
                {
                    cursor = end;
                    continue;
                }
                break;
            }
            if looks_like_field(cleaned, cursor) {
                index = cursor;
                continue;
            }
            index = skip_item(cleaned, cursor);
            continue;
        }
        let ch = cleaned[index..].chars().next().unwrap_or('\0');
        out.push(ch);
        index += ch.len_utf8();
    }
    out
}

fn collect_rs_files_recursive(dir: &Path, out: &mut Vec<PathBuf>) -> Result<(), String> {
    let entries =
        std::fs::read_dir(dir).map_err(|error| format!("read {}: {error}", dir.display()))?;
    for entry in entries {
        let entry = entry.map_err(|error| format!("read {}: {error}", dir.display()))?;
        let path = entry.path();
        if path.is_dir() {
            collect_rs_files_recursive(&path, out)?;
        } else if path.is_file() && path.extension().and_then(|ext| ext.to_str()) == Some("rs") {
            out.push(path);
        }
    }
    out.sort();
    Ok(())
}

fn function_body(cleaned: &str, name: &str) -> Option<String> {
    let tokens = tokenize(cleaned);
    let mut index = 0;
    while index + 1 < tokens.len() {
        if tokens[index] == "fn" && tokens[index + 1] == name {
            let mut cursor = index + 2;
            let mut paren = 0usize;
            while cursor < tokens.len() {
                match tokens[cursor].as_str() {
                    "(" => paren += 1,
                    ")" => paren = paren.saturating_sub(1),
                    "{" if paren == 0 => {
                        let mut depth = 1usize;
                        let mut body = String::new();
                        cursor += 1;
                        while cursor < tokens.len() && depth > 0 {
                            match tokens[cursor].as_str() {
                                "{" => {
                                    depth += 1;
                                    body.push_str(" { ");
                                }
                                "}" => {
                                    depth -= 1;
                                    if depth > 0 {
                                        body.push_str(" } ");
                                    }
                                }
                                other => {
                                    body.push_str(other);
                                    body.push(' ');
                                }
                            }
                            cursor += 1;
                        }
                        return Some(body);
                    }
                    ";" if paren == 0 => return None,
                    _ => {}
                }
                cursor += 1;
            }
        }
        index += 1;
    }
    None
}

fn function_signature(cleaned: &str, name: &str) -> Option<String> {
    let tokens = tokenize(cleaned);
    let mut index = 0;
    while index + 1 < tokens.len() {
        if tokens[index] == "fn" && tokens[index + 1] == name {
            let mut cursor = index + 2;
            while cursor < tokens.len() && tokens[cursor] != "(" {
                cursor += 1;
            }
            if cursor >= tokens.len() {
                return None;
            }
            let mut depth = 0usize;
            let mut signature = String::new();
            while cursor < tokens.len() {
                match tokens[cursor].as_str() {
                    "(" => {
                        depth += 1;
                        if depth > 1 {
                            signature.push_str(" ( ");
                        }
                    }
                    ")" => {
                        depth -= 1;
                        if depth == 0 {
                            break;
                        }
                        signature.push_str(" ) ");
                    }
                    other => {
                        signature.push_str(other);
                        signature.push(' ');
                    }
                }
                cursor += 1;
            }
            return Some(signature);
        }
        index += 1;
    }
    None
}

fn struct_body(cleaned: &str, name: &str) -> Option<String> {
    let tokens = tokenize(cleaned);
    let mut index = 0;
    while index + 1 < tokens.len() {
        if tokens[index] == "struct" && tokens[index + 1] == name {
            let mut cursor = index + 2;
            while cursor < tokens.len() && tokens[cursor] != "{" && tokens[cursor] != ";" {
                cursor += 1;
            }
            if cursor >= tokens.len() || tokens[cursor] == ";" {
                return None;
            }
            let mut depth = 1usize;
            let mut body = String::new();
            cursor += 1;
            while cursor < tokens.len() && depth > 0 {
                match tokens[cursor].as_str() {
                    "{" => {
                        depth += 1;
                        body.push_str(" { ");
                    }
                    "}" => {
                        depth -= 1;
                        if depth > 0 {
                            body.push_str(" } ");
                        }
                    }
                    other => {
                        body.push_str(other);
                        body.push(' ');
                    }
                }
                cursor += 1;
            }
            return Some(body);
        }
        index += 1;
    }
    None
}

fn collect_crate_paths(tokens: &[String], crate_name: &str) -> Vec<Vec<String>> {
    let mut paths = Vec::new();
    let mut index = 0;
    while index < tokens.len() {
        if tokens[index] == crate_name && tokens.get(index + 1).map(String::as_str) == Some(":") {
            let mut path = vec![crate_name.to_string()];
            let mut cursor = index + 1;
            loop {
                if tokens.get(cursor).map(String::as_str) != Some(":") {
                    break;
                }
                if tokens.get(cursor + 1).map(String::as_str) != Some(":") {
                    break;
                }
                cursor += 2;
                let Some(segment) = tokens.get(cursor) else {
                    break;
                };
                if !is_ident_start(segment.as_bytes()[0]) {
                    break;
                }
                path.push(segment.clone());
                cursor += 1;
            }
            if path.len() > 1 {
                paths.push(path);
            }
            index = cursor;
        } else {
            index += 1;
        }
    }
    paths
}

fn module_exports(root: &Path, module_path: &[&str], name: &str) -> bool {
    let joined = module_path.join("/");
    let candidates = [
        root.join(format!("sdk/src/{joined}.rs")),
        root.join(format!("sdk/src/{joined}/mod.rs")),
    ];
    for path in candidates {
        if let Ok(cleaned) = read_non_test_cleaned(&path) {
            if collect_definitions(&cleaned).contains(name) {
                return true;
            }
            if declares_mod(&cleaned, name) {
                return true;
            }
            let imports = parse_use_statements(&cleaned);
            if imports
                .iter()
                .any(|import| import.is_pub && import.name == name)
            {
                return true;
            }
        }
    }
    false
}

enum TopLevelItem {
    Mod {
        name: String,
        visibility: String,
        attrs: Vec<String>,
    },
    Use {
        imports: Vec<UseImport>,
        visibility: String,
        attrs: Vec<String>,
    },
}

fn collect_top_level_items(source: &str) -> Vec<TopLevelItem> {
    let cleaned = strip_rust_comments_only(source);
    let tokens = tokenize_with_strings(&cleaned);
    let mut items = Vec::new();
    let mut pending_attrs: Vec<String> = Vec::new();
    let mut index = 0;
    let mut brace_depth = 0usize;
    while index < tokens.len() {
        let token = tokens[index].as_str();
        if brace_depth > 0 {
            if token == "{" {
                brace_depth += 1;
            } else if token == "}" {
                brace_depth -= 1;
            }
            index += 1;
            continue;
        }
        if token == "#" {
            let inner = tokens.get(index + 1).map(String::as_str) == Some("!");
            let bracket_start = if inner { index + 2 } else { index + 1 };
            if tokens.get(bracket_start).map(String::as_str) == Some("[") {
                let mut depth = 0usize;
                let mut cursor = bracket_start;
                let mut attr_tokens = Vec::new();
                while cursor < tokens.len() {
                    let t = tokens[cursor].as_str();
                    if t == "[" {
                        depth += 1;
                        if depth > 1 {
                            attr_tokens.push(t.to_string());
                        }
                    } else if t == "]" {
                        depth -= 1;
                        if depth == 0 {
                            cursor += 1;
                            break;
                        }
                        attr_tokens.push(t.to_string());
                    } else {
                        attr_tokens.push(t.to_string());
                    }
                    cursor += 1;
                }
                if !inner {
                    pending_attrs.push(attr_tokens.join(" "));
                }
                index = cursor;
                continue;
            }
        }
        let mut visibility = String::new();
        let mut cursor = index;
        if token == "pub" {
            visibility = "pub".to_string();
            cursor += 1;
            if tokens.get(cursor).map(String::as_str) == Some("(") {
                let mut depth = 0usize;
                let mut vis = String::from("pub(");
                while cursor < tokens.len() {
                    let t = tokens[cursor].as_str();
                    if t == "(" {
                        depth += 1;
                        if depth > 1 {
                            vis.push_str(t);
                        }
                    } else if t == ")" {
                        depth -= 1;
                        if depth == 0 {
                            vis.push(')');
                            cursor += 1;
                            break;
                        }
                        vis.push_str(t);
                    } else {
                        vis.push_str(t);
                    }
                    cursor += 1;
                }
                visibility = vis;
            }
        }
        let keyword = tokens.get(cursor).map(String::as_str);
        if keyword == Some("mod") {
            if let Some(name) = tokens.get(cursor + 1)
                && is_ident_start(name.as_bytes()[0])
            {
                items.push(TopLevelItem::Mod {
                    name: name.clone(),
                    visibility,
                    attrs: pending_attrs.clone(),
                });
            }
            pending_attrs.clear();
            let mut j = cursor + 2;
            while j < tokens.len() && tokens[j] != ";" && tokens[j] != "{" {
                j += 1;
            }
            if j < tokens.len() && tokens[j] == "{" {
                brace_depth = 1;
                index = j + 1;
            } else {
                index = j + 1;
            }
            continue;
        }
        if keyword == Some("use") {
            let mut j = cursor + 1;
            let mut prefix = Vec::new();
            let mut imports = Vec::new();
            parse_use_tree(
                &tokens,
                &mut j,
                &mut prefix,
                visibility == "pub",
                &mut imports,
            );
            while j < tokens.len() && tokens[j] != ";" {
                j += 1;
            }
            items.push(TopLevelItem::Use {
                imports,
                visibility,
                attrs: pending_attrs.clone(),
            });
            pending_attrs.clear();
            index = j + 1;
            continue;
        }
        pending_attrs.clear();
        let mut j = cursor;
        while j < tokens.len() && tokens[j] != ";" && tokens[j] != "{" {
            j += 1;
        }
        if j < tokens.len() && tokens[j] == "{" {
            brace_depth = 1;
            index = j + 1;
        } else {
            index = j + 1;
        }
    }
    items
}

fn has_cfg_attr(attrs: &[String]) -> bool {
    attrs.iter().any(|attr| {
        let trimmed = attr.trim_start();
        trimmed.starts_with("cfg ") || trimmed.starts_with("cfg(")
    })
}

fn attr_has_feature(attr: &str, feature: &str) -> bool {
    let compact: String = attr.chars().filter(|ch| !ch.is_whitespace()).collect();
    compact.contains(&format!("feature=\"{feature}\""))
}

fn attr_is_test_seams(attr_tokens: &[String]) -> bool {
    if attr_tokens.first().map(String::as_str) != Some("cfg") {
        return false;
    }
    let compact: String = attr_tokens.concat();
    compact.starts_with("cfg(any(")
        && compact.contains("test")
        && compact.contains("feature=\"test-seams\"")
}

fn collect_cfg_gated_items(source: &str) -> BTreeSet<String> {
    let cleaned = strip_rust_comments_only(source);
    let tokens = tokenize_with_strings(&cleaned);
    let mut gated = BTreeSet::new();
    let mut pending_attrs: Vec<Vec<String>> = Vec::new();
    let mut scopes: Vec<Vec<Vec<String>>> = Vec::new();
    let mut index = 0;
    while index < tokens.len() {
        let token = tokens[index].as_str();
        if token == "#" {
            let inner = tokens.get(index + 1).map(String::as_str) == Some("!");
            let bracket_start = if inner { index + 2 } else { index + 1 };
            if tokens.get(bracket_start).map(String::as_str) == Some("[") {
                let mut depth = 0usize;
                let mut cursor = bracket_start;
                let mut attr_tokens = Vec::new();
                while cursor < tokens.len() {
                    let t = tokens[cursor].as_str();
                    if t == "[" {
                        depth += 1;
                        if depth > 1 {
                            attr_tokens.push(t.to_string());
                        }
                    } else if t == "]" {
                        depth -= 1;
                        if depth == 0 {
                            cursor += 1;
                            break;
                        }
                        attr_tokens.push(t.to_string());
                    } else {
                        attr_tokens.push(t.to_string());
                    }
                    cursor += 1;
                }
                if !inner {
                    pending_attrs.push(attr_tokens);
                }
                index = cursor;
                continue;
            }
        }
        if token == "{" {
            scopes.push(pending_attrs.clone());
            pending_attrs.clear();
            index += 1;
            continue;
        }
        if token == "}" {
            scopes.pop();
            pending_attrs.clear();
            index += 1;
            continue;
        }
        if token == ";" {
            pending_attrs.clear();
            index += 1;
            continue;
        }
        if token == "static" || token == "fn" {
            let mut name_index = index + 1;
            if tokens.get(name_index).map(String::as_str) == Some("mut") {
                name_index += 1;
            }
            if let Some(name) = tokens.get(name_index)
                && is_ident_start(name.as_bytes()[0])
            {
                let is_gated = pending_attrs.iter().any(|attr| attr_is_test_seams(attr))
                    || scopes
                        .iter()
                        .any(|scope| scope.iter().any(|attr| attr_is_test_seams(attr)));
                if is_gated {
                    gated.insert(name.clone());
                }
            }
            index += 1;
            continue;
        }
        index += 1;
    }
    gated
}

fn check_dependency_features(
    root: &Path,
    manifest: &str,
    section: &str,
    required: &[&str],
    forbidden: &[&str],
    failures: &mut Vec<String>,
) {
    let path = root.join(manifest);
    let text = match read_normalized(&path) {
        Ok(text) => text,
        Err(error) => {
            failures.push(error);
            return;
        }
    };
    let sections = parse_sections(&text);
    let Some(spec) = dependency_spec(&sections, section, "flex-odbc") else {
        failures.push(format!(
            "{manifest}: missing [{section}] flex-odbc dependency"
        ));
        return;
    };
    for feature in required {
        if !spec.features.iter().any(|candidate| candidate == feature) {
            failures.push(format!(
                "{manifest}: flex-odbc must enable feature `{feature}`"
            ));
        }
    }
    for feature in forbidden {
        if spec.features.iter().any(|candidate| candidate == feature) {
            failures.push(format!(
                "{manifest}: flex-odbc must not enable feature `{feature}`"
            ));
        }
    }
}

#[test]
fn root_manifest_declares_unreachable_pub_and_msrv() {
    let root = repo_root();
    let path = root.join("Cargo.toml");
    let text = read_normalized(&path).expect("read root Cargo.toml");
    let sections = parse_sections(&text);
    let mut failures = Vec::new();
    match sections
        .get("workspace.lints.rust")
        .and_then(|table| table.get("unreachable_pub"))
    {
        Some(value) if unquote(value) == "warn" => {}
        Some(value) => failures.push(format!(
            "[workspace.lints.rust] unreachable_pub = {value}, expected \"warn\""
        )),
        None => failures
            .push("[workspace.lints.rust] is missing unreachable_pub = \"warn\"".to_string()),
    }
    match sections
        .get("workspace.package")
        .and_then(|table| table.get("rust-version"))
    {
        Some(value) if unquote(value) == "1.100.1" => {}
        Some(value) => failures.push(format!(
            "[workspace.package] rust-version = {value}, expected \"1.100.1\""
        )),
        None => {
            failures.push("[workspace.package] is missing rust-version = \"1.100.1\"".to_string())
        }
    }
    assert!(
        failures.is_empty(),
        "root Cargo.toml:\n{}",
        failures.join("\n")
    );
}

#[test]
fn sdk_manifest_declares_publish_and_features() {
    let root = repo_root();
    let path = root.join("sdk/Cargo.toml");
    let text = read_normalized(&path).expect("read sdk/Cargo.toml");
    let sections = parse_sections(&text);
    let mut failures = Vec::new();
    match sections
        .get("package")
        .and_then(|table| table.get("publish"))
    {
        Some(value) if value.trim() == "false" => {}
        Some(value) => failures.push(format!("[package] publish = {value}, expected false")),
        None => failures.push("[package] is missing publish = false".to_string()),
    }
    let features = sections.get("features");
    for (name, expected) in [
        ("default", vec!["driver-exports"]),
        ("driver-exports", vec![]),
        ("test-trust-roots", vec![]),
        ("sdk-internals", vec![]),
        ("test-seams", vec![]),
    ] {
        match features.and_then(|table| table.get(name)) {
            Some(value) => {
                let parsed = parse_toml_array(value);
                if parsed != expected {
                    failures.push(format!(
                        "[features] {name} = {value}, expected {expected:?}"
                    ));
                }
            }
            None => failures.push(format!("[features] is missing {name}")),
        }
    }
    assert!(
        failures.is_empty(),
        "sdk/Cargo.toml:\n{}",
        failures.join("\n")
    );
}

#[test]
fn proto_and_perf_manifests_are_unpublishable() {
    let root = repo_root();
    let mut failures = Vec::new();
    for manifest in ["crates/flex-odbc-proto/Cargo.toml", "tools/perf/Cargo.toml"] {
        let path = root.join(manifest);
        let text = match read_normalized(&path) {
            Ok(text) => text,
            Err(error) => {
                failures.push(error);
                continue;
            }
        };
        let sections = parse_sections(&text);
        match sections
            .get("package")
            .and_then(|table| table.get("publish"))
        {
            Some(value) if value.trim() == "false" => {}
            Some(value) => failures.push(format!(
                "{manifest}: [package] publish = {value}, expected false"
            )),
            None => failures.push(format!("{manifest}: [package] is missing publish = false")),
        }
    }
    assert!(
        failures.is_empty(),
        "unpublishable manifests:\n{}",
        failures.join("\n")
    );
}

#[test]
fn dependent_crates_enable_required_features() {
    let root = repo_root();
    let mut failures = Vec::new();
    check_dependency_features(
        &root,
        "test-harness/Cargo.toml",
        "dependencies",
        &["sdk-internals", "test-seams", "test-trust-roots"],
        &[],
        &mut failures,
    );
    check_dependency_features(
        &root,
        "tools/perf/Cargo.toml",
        "dependencies",
        &["sdk-internals", "test-trust-roots"],
        &["test-seams"],
        &mut failures,
    );
    check_dependency_features(
        &root,
        "tools/client-simulator/Cargo.toml",
        "dependencies",
        &["sdk-internals"],
        &[],
        &mut failures,
    );
    check_dependency_features(
        &root,
        "fuzz/Cargo.toml",
        "dependencies",
        &["sdk-internals"],
        &[],
        &mut failures,
    );
    check_dependency_features(
        &root,
        "sdk/abi-tests/Cargo.toml",
        "dev-dependencies",
        &["sdk-internals"],
        &[],
        &mut failures,
    );
    check_dependency_features(
        &root,
        "setup/Cargo.toml",
        "dependencies",
        &[],
        &["sdk-internals", "test-seams"],
        &mut failures,
    );

    for (manifest, section) in [
        ("sdk/abi-tests/Cargo.toml", "dev-dependencies"),
        ("setup/Cargo.toml", "dependencies"),
    ] {
        let path = root.join(manifest);
        if let Ok(text) = read_normalized(&path) {
            let sections = parse_sections(&text);
            if let Some(spec) = dependency_spec(&sections, section, "flex-odbc")
                && spec.default_features != Some(false)
            {
                failures.push(format!(
                    "{manifest}: flex-odbc must keep default-features = false"
                ));
            }
        }
    }

    let perf_dir = root.join("tools/perf");
    let mut perf_files = Vec::new();
    if let Err(error) = collect_rs_files_recursive(&perf_dir, &mut perf_files) {
        failures.push(error);
    }
    for file in perf_files {
        if let Ok(text) = read_normalized(&file) {
            let cleaned = strip_rust_comments_and_strings(&text);
            for name in [
                "install_scripted_browser",
                "install_scripted_device_code_presenter",
                "install_scripted_device_code_clock",
                "install_scripted_discovery_clock",
                "install_scripted_transport",
                "install_scripted_token_clock",
                "install_scripted_dialog",
                "clear_token_cache",
            ] {
                if contains_identifier(&cleaned, name) {
                    let rel = file.strip_prefix(&root).unwrap_or(&file);
                    failures.push(format!(
                        "{}: tools/perf must not install test seams (`{name}`)",
                        rel.display()
                    ));
                }
            }
        }
    }

    assert!(
        failures.is_empty(),
        "dependent crate features:\n{}",
        failures.join("\n")
    );
}

#[test]
fn sdk_lib_exposes_only_api_publicly() {
    let root = repo_root();
    let lib_path = root.join("sdk/src/lib.rs");
    let text = read_normalized(&lib_path).expect("read sdk/src/lib.rs");
    let items = collect_top_level_items(&text);
    let mut failures = Vec::new();

    let api_is_public = items.iter().any(|item| match item {
        TopLevelItem::Mod {
            name,
            visibility,
            attrs,
        } => name == "api" && visibility == "pub" && !has_cfg_attr(attrs),
        _ => false,
    });
    if !api_is_public {
        failures.push("sdk/src/lib.rs must declare an unconditional `pub mod api;`".to_string());
    }

    for module in INTERNAL_MODULES {
        let declared = items.iter().any(|item| match item {
            TopLevelItem::Mod { name, .. } => name == module,
            _ => false,
        });
        if !declared {
            failures.push(format!("sdk/src/lib.rs must declare `mod {module};`"));
        }
        let unconditional_public = items.iter().any(|item| match item {
            TopLevelItem::Mod {
                name,
                visibility,
                attrs,
            } => name == module && visibility == "pub" && !has_cfg_attr(attrs),
            _ => false,
        });
        if unconditional_public {
            failures.push(format!(
                "sdk/src/lib.rs must not declare an unconditional `pub mod {module};`"
            ));
        }
    }

    for module in SDK_INTERNALS_MODULES {
        let feature_public_mod = items.iter().any(|item| match item {
            TopLevelItem::Mod {
                name,
                visibility,
                attrs,
            } => {
                name == module
                    && visibility == "pub"
                    && attrs
                        .iter()
                        .any(|attr| attr_has_feature(attr, "sdk-internals"))
            }
            _ => false,
        });
        let feature_public_use = items.iter().any(|item| match item {
            TopLevelItem::Use {
                imports,
                visibility,
                attrs,
            } => {
                visibility == "pub"
                    && attrs
                        .iter()
                        .any(|attr| attr_has_feature(attr, "sdk-internals"))
                    && imports.iter().any(|import| {
                        import.name == module
                            && (path_is(&import.path, &["crate"])
                                || path_is(&import.path, &["self"])
                                || path_is(&import.path, &["crate", module]))
                    })
            }
            _ => false,
        });
        if !feature_public_mod && !feature_public_use {
            failures.push(format!(
                "sdk/src/lib.rs must make `{module}` publicly reachable under `feature = \"sdk-internals\"`"
            ));
        }
        let non_public_declaration = items.iter().any(|item| match item {
            TopLevelItem::Mod {
                name, visibility, ..
            } => name == module && visibility != "pub",
            _ => false,
        });
        if !non_public_declaration {
            failures.push(format!(
                "sdk/src/lib.rs must declare `{module}` as `pub(crate)` (or private) by default"
            ));
        }
    }

    for item in &items {
        if let TopLevelItem::Use {
            imports,
            visibility,
            attrs,
        } = item
            && visibility == "pub"
            && !has_cfg_attr(attrs)
        {
            for import in imports {
                if INTERNAL_MODULES.contains(&import.name.as_str()) {
                    failures.push(format!(
                        "sdk/src/lib.rs must not unconditionally re-export internal module `{}`",
                        import.name
                    ));
                }
            }
        }
    }

    assert!(
        failures.is_empty(),
        "sdk/src/lib.rs visibility:\n{}",
        failures.join("\n")
    );
}

#[test]
fn api_facade_reexports_curated_surface() {
    let root = repo_root();
    let api_path = if root.join("sdk/src/api.rs").is_file() {
        root.join("sdk/src/api.rs")
    } else {
        root.join("sdk/src/api/mod.rs")
    };
    let mut failures = Vec::new();
    if !api_path.is_file() {
        failures.push("sdk/src/api.rs (or sdk/src/api/mod.rs) must exist".to_string());
        assert!(failures.is_empty(), "api facade:\n{}", failures.join("\n"));
        return;
    }
    let text = read_normalized(&api_path).expect("read api facade");
    let cleaned = strip_rust_comments_and_strings(&text);
    if cleaned.trim().is_empty() {
        failures.push("sdk/src/api.rs must not be empty".to_string());
    }
    let imports = parse_use_statements(&cleaned);
    for (module_path, name) in API_REEXPORTS {
        let mut expected_path = vec!["crate".to_string()];
        expected_path.extend(module_path.iter().map(|segment| (*segment).to_string()));
        let explicit = imports
            .iter()
            .any(|import| import.is_pub && import.name == *name && import.path == expected_path);
        let glob = imports.iter().any(|import| {
            import.is_pub
                && import.name == "*"
                && import.path == expected_path
                && module_exports(&root, module_path, name)
        });
        if !explicit && !glob {
            failures.push(format!(
                "sdk/src/api.rs must re-export `{name}` from `crate::{}`",
                module_path.join("::")
            ));
        }
    }
    assert!(failures.is_empty(), "api facade:\n{}", failures.join("\n"));
}

#[test]
fn setup_imports_use_api_facade() {
    let root = repo_root();
    let setup_dir = root.join("setup/src");
    let mut files = Vec::new();
    let mut failures = Vec::new();
    if let Err(error) = collect_rs_files_recursive(&setup_dir, &mut files) {
        failures.push(error);
    }
    let mut used_names = BTreeSet::new();
    for file in files {
        let text = match read_normalized(&file) {
            Ok(text) => text,
            Err(error) => {
                failures.push(error);
                continue;
            }
        };
        let cleaned = strip_rust_comments_and_strings(&text);
        let rel = file.strip_prefix(&root).unwrap_or(&file);
        let imports = parse_use_statements(&cleaned);
        for import in &imports {
            if import.path.first().map(String::as_str) != Some("flex_odbc") {
                continue;
            }
            if import.path.len() >= 2 && import.path[1] != "api" {
                failures.push(format!(
                    "{}: must import from flex_odbc::api, found flex_odbc::{}",
                    rel.display(),
                    import.path[1]
                ));
            }
            if import.path.len() >= 2 && import.path[1] == "api" {
                used_names.insert(import.name.clone());
                if let Some(last) = import.path.last() {
                    used_names.insert(last.clone());
                }
            }
        }
        let tokens = tokenize(&cleaned);
        for path in collect_crate_paths(&tokens, "flex_odbc") {
            if path.len() >= 2 && path[1] != "api" {
                failures.push(format!(
                    "{}: must reference flex_odbc::api, found flex_odbc::{}",
                    rel.display(),
                    path[1]
                ));
            }
            if path.len() >= 2 && path[1] == "api" {
                for segment in path.iter().skip(2) {
                    used_names.insert(segment.clone());
                }
            }
        }
    }
    for name in SETUP_API_NAMES {
        if !used_names.contains(name) {
            failures.push(format!(
                "setup/src must import `{name}` from flex_odbc::api"
            ));
        }
    }
    assert!(
        failures.is_empty(),
        "setup api imports:\n{}",
        failures.join("\n")
    );
}

#[test]
fn test_seams_are_cfg_gated() {
    let root = repo_root();
    let mut failures = Vec::new();
    for (relative, items) in SEAM_ITEMS {
        let path = root.join(relative);
        let text = match read_normalized(&path) {
            Ok(text) => text,
            Err(error) => {
                failures.push(error);
                continue;
            }
        };
        let gated = collect_cfg_gated_items(&text);
        for item in *items {
            if !gated.contains(*item) {
                failures.push(format!(
                    "{relative}: `{item}` must be gated with `#[cfg(any(test, feature = \"test-seams\"))]`"
                ));
            }
        }
    }
    assert!(
        failures.is_empty(),
        "test seams cfg gate:\n{}",
        failures.join("\n")
    );
}

#[test]
fn environment_holds_seams_and_connect_uses_them() {
    let root = repo_root();
    let mut failures = Vec::new();

    let env_path = root.join("sdk/src/odbc/handles/env.rs");
    match read_non_test_cleaned(&env_path) {
        Ok(cleaned) => {
            match struct_body(&cleaned, "Environment") {
                Some(body) if contains_identifier(&body, "Seams") => {}
                Some(_) => failures.push(
                    "sdk/src/odbc/handles/env.rs: Environment must hold a Seams value".to_string(),
                ),
                None => failures
                    .push("sdk/src/odbc/handles/env.rs: Environment struct not found".to_string()),
            }
            match function_body(&cleaned, "new") {
                Some(body) if contains_identifier(&body, "Seams") => {}
                Some(_) => failures.push(
                    "sdk/src/odbc/handles/env.rs: Environment::new must initialize Seams"
                        .to_string(),
                ),
                None => failures
                    .push("sdk/src/odbc/handles/env.rs: Environment::new not found".to_string()),
            }
        }
        Err(error) => failures.push(error),
    }

    let connect_path = root.join("sdk/src/odbc/connect.rs");
    match read_non_test_cleaned(&connect_path) {
        Ok(cleaned) => {
            if !contains_identifier(&cleaned, "Seams") && !contains_identifier(&cleaned, "seams") {
                failures.push(
                    "sdk/src/odbc/connect.rs: the connect path must use the environment's Seams"
                        .to_string(),
                );
            }
            if !contains_identifier(&cleaned, "oauth2_material") {
                failures.push(
                    "sdk/src/odbc/connect.rs: the connect path must call oauth2_material"
                        .to_string(),
                );
            }
        }
        Err(error) => failures.push(error),
    }

    let flow_path = root.join("sdk/src/odbc/auth/oauth_flow.rs");
    match read_non_test_cleaned(&flow_path) {
        Ok(cleaned) => {
            match function_signature(&cleaned, "oauth2_material") {
                Some(signature) if contains_identifier(&signature, "Seams") => {}
                Some(_) => failures.push(
                    "sdk/src/odbc/auth/oauth_flow.rs: oauth2_material must take a Seams parameter"
                        .to_string(),
                ),
                None => failures
                    .push("sdk/src/odbc/auth/oauth_flow.rs: oauth2_material not found".to_string()),
            }
            match function_body(&cleaned, "oauth2_material") {
                Some(body)
                    if contains_identifier(&body, "AcquisitionSeams")
                        && (contains_identifier(&body, "seams")
                            || contains_identifier(&body, "Seams")) => {}
                Some(_) => failures.push(
                    "sdk/src/odbc/auth/oauth_flow.rs: oauth2_material must build AcquisitionSeams from the Seams value"
                        .to_string(),
                ),
                None => failures.push(
                    "sdk/src/odbc/auth/oauth_flow.rs: oauth2_material body not found".to_string(),
                ),
            }
            match struct_body(&cleaned, "RefreshContext") {
                Some(body) if contains_identifier(&body, "Seams") => {}
                Some(_) => failures.push(
                    "sdk/src/odbc/auth/oauth_flow.rs: RefreshContext must store the Seams value"
                        .to_string(),
                ),
                None => failures.push(
                    "sdk/src/odbc/auth/oauth_flow.rs: RefreshContext struct not found".to_string(),
                ),
            }
            match function_body(&cleaned, "refresh_oauth2") {
                Some(body)
                    if contains_identifier(&body, "seams")
                        || contains_identifier(&body, "Seams") => {}
                Some(_) => failures.push(
                    "sdk/src/odbc/auth/oauth_flow.rs: refresh_oauth2 must use the stored Seams"
                        .to_string(),
                ),
                None => failures
                    .push("sdk/src/odbc/auth/oauth_flow.rs: refresh_oauth2 not found".to_string()),
            }
        }
        Err(error) => failures.push(error),
    }

    let mut sdk_files = Vec::new();
    if let Err(error) = collect_rs_files_recursive(&root.join("sdk/src"), &mut sdk_files) {
        failures.push(error);
    }
    let mut seams_defined = false;
    for file in sdk_files {
        if let Ok(cleaned) = read_non_test_cleaned(&file)
            && collect_definitions(&cleaned).contains("Seams")
        {
            seams_defined = true;
            break;
        }
    }
    if !seams_defined {
        failures.push("sdk/src must define a `Seams` type".to_string());
    }

    assert!(
        failures.is_empty(),
        "environment seams:\n{}",
        failures.join("\n")
    );
}

#[test]
fn repo_hygiene_docs_and_gitattributes() {
    let root = repo_root();
    let mut failures = Vec::new();

    let agents_path = root.join("AGENTS.md");
    match read_normalized(&agents_path) {
        Ok(text) => {
            if !text.contains("CLAUDE.md") {
                failures.push("AGENTS.md must point to CLAUDE.md".to_string());
            }
            let lines = text.lines().count();
            if lines > 20 {
                failures.push(format!(
                    "AGENTS.md must be a short pointer (found {lines} lines, expected at most 20)"
                ));
            }
        }
        Err(error) => failures.push(error),
    }

    let contributing_path = root.join("CONTRIBUTING.md");
    match read_normalized(&contributing_path) {
        Ok(text) => {
            let lower = text.to_lowercase();
            if !lower.contains("pwsh") {
                failures.push("CONTRIBUTING.md must mention PowerShell 7 (`pwsh`)".to_string());
            }
            if !lower.contains("gate.ps1") {
                failures.push("CONTRIBUTING.md must mention `gate.ps1`".to_string());
            }
            if !lower.contains("worktree") || !lower.contains(".worktrees") {
                failures.push(
                    "CONTRIBUTING.md must describe the worktree rule (`.worktrees/lane<N>`)"
                        .to_string(),
                );
            }
            if lower.contains("cargo test --workspace") {
                failures.push(
                    "CONTRIBUTING.md must not use the bash-style `cargo test --workspace` flow"
                        .to_string(),
                );
            }
        }
        Err(error) => failures.push(error),
    }

    let gitattributes_path = root.join(".gitattributes");
    match read_normalized(&gitattributes_path) {
        Ok(text) => {
            let mut patterns = Vec::new();
            for raw_line in text.lines() {
                let line = raw_line.split('#').next().unwrap_or("").trim();
                if line.is_empty() {
                    continue;
                }
                let normalized = line.split_whitespace().collect::<Vec<_>>().join(" ");
                patterns.push(normalized);
            }
            let required = [
                "* text=auto eol=lf",
                "*.ps1 text eol=lf",
                "fuzz/corpus/protobuf/* binary",
                "*.png binary",
            ];
            for rule in required {
                if !patterns.iter().any(|pattern| pattern == rule) {
                    failures.push(format!(
                        ".gitattributes must contain `{rule}` (comments allowed), found: {patterns:?}"
                    ));
                }
            }
            if patterns.iter().any(|pattern| {
                pattern.starts_with("fuzz/corpus/config/") && pattern.ends_with(" binary")
            }) {
                failures
                    .push(".gitattributes must not mark `fuzz/corpus/config/*` binary".to_string());
            }
        }
        Err(error) => failures.push(error),
    }

    assert!(
        failures.is_empty(),
        "repo hygiene:\n{}",
        failures.join("\n")
    );
}
