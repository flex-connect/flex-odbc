//! Red structural contract tests for the DP9 connect module-family spec
//! (`docs/test-specs/phase-0/refactor-dp9-connect-odbc-error.md`).
//!
//! These read the repository tree relative to `CARGO_MANIFEST_DIR`'s parent
//! and normalize CRLF to LF. Production scans strip Rust comments and
//! string-literal contents and remove `#[cfg(test)]` items. They fail on the
//! pre-refactor tree (the eight connect-family functions return
//! `Result<_, SQLRETURN>`, post diagnostics in their own bodies, and DP9 is
//! `open`) and pass once the family returns `Result<_, OdbcError>` and the
//! callers post the converted errors through `finish`/`finish_dbc`/
//! `finish_session`. The Ok type of `replay_autocommit_after_connect`, helper
//! names, the exact `finish` variant per call site, and tracking-item closure
//! are not pinned.

#![allow(clippy::panic, clippy::too_many_lines)]

use std::path::{Path, PathBuf};

const CONNECT_REL: &str = "sdk/src/odbc/connect.rs";
const DP9_FINDINGS_REL: &str = "docs/design-patterns/agreed-findings.md";

const CONNECT_FAMILY_FUNCTIONS: [&str; 8] = [
    "connect_forwarded_inner_result",
    "session_for_connect",
    "bind_connection",
    "replay_pre_connect_attributes",
    "replay_autocommit_after_connect",
    "ensure_connect_sidecar",
    "resolve_auth_selection",
    "build_connect_auth",
];

/// Diagnostic-posting call names banned from the eight function bodies.
const BANNED_CALLS: [&str; 9] = [
    "set_reply",
    "unexpected_reply",
    "push_reply",
    "push",
    "set_warning",
    "record_return",
    "clear",
    "handle_operation",
    "map_reply",
];

const POST_INFO_ERROR: &str = "post_info_error";

const FINISH_FUNCTIONS: [&str; 3] = ["finish", "finish_dbc", "finish_session"];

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

fn is_ident_start(byte: u8) -> bool {
    byte.is_ascii_alphabetic() || byte == b'_'
}

fn is_ident_char(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
}

fn is_ident_token(token: &str) -> bool {
    let mut chars = token.chars();
    match chars.next() {
        Some(ch) if ch.is_ascii_alphabetic() || ch == '_' => {}
        _ => return false,
    }
    chars.all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
}

fn skip_ws(bytes: &[u8], mut index: usize) -> usize {
    while index < bytes.len() && bytes[index].is_ascii_whitespace() {
        index += 1;
    }
    index
}

fn starts_with_ident(text: &str, start: usize, name: &str) -> bool {
    let bytes = text.as_bytes();
    if start > bytes.len() || !text[start..].starts_with(name) {
        return false;
    }
    let after = start + name.len();
    after >= bytes.len() || !is_ident_char(bytes[after])
}

/// If `index` starts a raw string (`r"..."`, `r#"..."#`, `br#"..."#`, or
/// `cr#"..."#`), return the byte index just past the opening quote and the
/// number of `#` delimiters.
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

/// If `index` starts a char or byte-char literal (`'x'`, `'\n'`, `b'"'`),
/// return the byte index just past the closing quote. Lifetimes (`'a`) return
/// `None`.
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

/// Strip Rust comments and string-literal contents, preserving newlines.
fn strip_rust_comments_and_strings(source: &str) -> String {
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
            out.push(' ');
            for &byte in &bytes[content_start..end] {
                if byte == b'\n' {
                    out.push('\n');
                }
            }
            index = end;
            continue;
        }
        if let Some(end) = char_literal_end(bytes, index) {
            out.push(' ');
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
            out.push(' ');
            for &byte in &bytes[start..index] {
                if byte == b'\n' {
                    out.push('\n');
                }
            }
            continue;
        }
        let ch = source[index..].chars().next().unwrap_or('\0');
        out.push(ch);
        index += ch.len_utf8();
    }
    out
}

fn match_cfg_test_attr(text: &str, start: usize) -> Option<usize> {
    let bytes = text.as_bytes();
    if bytes.get(start) != Some(&b'#') {
        return None;
    }
    let mut index = start + 1;
    index = skip_ws(bytes, index);
    if bytes.get(index) != Some(&b'[') {
        return None;
    }
    index += 1;
    index = skip_ws(bytes, index);
    if !starts_with_ident(text, index, "cfg") {
        return None;
    }
    index += 3;
    index = skip_ws(bytes, index);
    if bytes.get(index) != Some(&b'(') {
        return None;
    }
    index += 1;
    index = skip_ws(bytes, index);
    if !starts_with_ident(text, index, "test") {
        return None;
    }
    index += 4;
    index = skip_ws(bytes, index);
    if bytes.get(index) != Some(&b')') {
        return None;
    }
    index += 1;
    index = skip_ws(bytes, index);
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
    let mut index = skip_ws(bytes, start);
    if starts_with_ident(text, index, "pub") {
        index += 3;
        index = skip_ws(bytes, index);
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
            index = skip_ws(bytes, index);
        }
    }
    if index >= bytes.len() || !is_ident_start(bytes[index]) {
        return false;
    }
    while index < bytes.len() && is_ident_char(bytes[index]) {
        index += 1;
    }
    index = skip_ws(bytes, index);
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

/// Remove `#[cfg(test)]` attributes and the items they annotate from cleaned
/// source. Field-level `#[cfg(test)]` attributes are dropped while the field
/// stays.
fn strip_test_code(cleaned: &str) -> String {
    let bytes = cleaned.as_bytes();
    let mut out = String::with_capacity(cleaned.len());
    let mut index = 0;
    while index < bytes.len() {
        if let Some(attr_end) = match_cfg_test_attr(cleaned, index) {
            let mut cursor = attr_end;
            loop {
                cursor = skip_ws(bytes, cursor);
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

/// Reads a file and returns its production (non-test) comment/string-stripped
/// source, tokenized so whitespace and newlines are normalized away.
fn production_tokens(root: &Path, rel: &str) -> Result<Vec<String>, String> {
    let path = root.join(rel);
    let text = read_normalized(&path)?;
    let cleaned = strip_rust_comments_and_strings(&text);
    Ok(tokenize(&strip_test_code(&cleaned)))
}

struct FnDef {
    name: String,
    return_type: Vec<String>,
    body: Vec<String>,
}

fn skip_balanced(tokens: &[String], start: usize, open: &str, close: &str) -> usize {
    if tokens.get(start).map(String::as_str) != Some(open) {
        return start;
    }
    let mut depth = 0usize;
    let mut index = start;
    while index < tokens.len() {
        let token = tokens[index].as_str();
        if token == open {
            depth += 1;
        } else if token == close {
            depth = depth.saturating_sub(1);
            if depth == 0 {
                return index + 1;
            }
        }
        index += 1;
    }
    tokens.len()
}

/// Parse every `fn <name>` item in a token stream: its return type tokens and
/// its brace-balanced body tokens. Closures and function-pointer types are not
/// `fn <ident>` items.
fn parse_functions(tokens: &[String]) -> Vec<FnDef> {
    let mut functions = Vec::new();
    let mut index = 0;
    while index < tokens.len() {
        if tokens[index] != "fn" || index + 1 >= tokens.len() || !is_ident_token(&tokens[index + 1])
        {
            index += 1;
            continue;
        }
        let name = tokens[index + 1].clone();
        let mut cursor = index + 2;
        if tokens.get(cursor).map(String::as_str) == Some("<") {
            cursor = skip_balanced(tokens, cursor, "<", ">");
        }
        if tokens.get(cursor).map(String::as_str) != Some("(") {
            index += 1;
            continue;
        }
        cursor = skip_balanced(tokens, cursor, "(", ")");

        let mut return_type = Vec::new();
        if tokens.get(cursor).map(String::as_str) == Some("-")
            && tokens.get(cursor + 1).map(String::as_str) == Some(">")
        {
            cursor += 2;
            let start = cursor;
            let mut angle = 0usize;
            let mut paren = 0usize;
            let mut bracket = 0usize;
            while cursor < tokens.len() {
                let token = tokens[cursor].as_str();
                if angle == 0 && paren == 0 && bracket == 0 && matches!(token, "{" | ";" | "where")
                {
                    break;
                }
                match token {
                    "<" => angle += 1,
                    ">" if cursor > start && tokens[cursor - 1] == "-" => {}
                    ">" => angle = angle.saturating_sub(1),
                    "(" => paren += 1,
                    ")" => paren = paren.saturating_sub(1),
                    "[" => bracket += 1,
                    "]" => bracket = bracket.saturating_sub(1),
                    _ => {}
                }
                cursor += 1;
            }
            return_type = tokens[start..cursor].to_vec();
        }

        if tokens.get(cursor).map(String::as_str) == Some("where") {
            cursor += 1;
            let mut angle = 0usize;
            let mut paren = 0usize;
            let mut bracket = 0usize;
            while cursor < tokens.len() {
                let token = tokens[cursor].as_str();
                if angle == 0 && paren == 0 && bracket == 0 && matches!(token, "{" | ";") {
                    break;
                }
                match token {
                    "<" => angle += 1,
                    ">" if cursor > 0 && tokens[cursor - 1] == "-" => {}
                    ">" => angle = angle.saturating_sub(1),
                    "(" => paren += 1,
                    ")" => paren = paren.saturating_sub(1),
                    "[" => bracket += 1,
                    "]" => bracket = bracket.saturating_sub(1),
                    _ => {}
                }
                cursor += 1;
            }
        }

        let (body, next) = if tokens.get(cursor).map(String::as_str) == Some("{") {
            let body_start = cursor + 1;
            let after = skip_balanced(tokens, cursor, "{", "}");
            let body_end = after.saturating_sub(1).min(tokens.len());
            (tokens[body_start..body_end].to_vec(), after)
        } else if tokens.get(cursor).map(String::as_str) == Some(";") {
            (Vec::new(), cursor + 1)
        } else {
            (Vec::new(), cursor)
        };
        functions.push(FnDef {
            name,
            return_type,
            body,
        });
        index = next.max(index + 1);
    }
    functions
}

/// Split a generic argument list at top-level commas.
fn split_top_level_args(tokens: &[String]) -> Option<Vec<Vec<String>>> {
    let mut args = Vec::new();
    let mut current = Vec::new();
    let mut angle = 0usize;
    let mut paren = 0usize;
    let mut bracket = 0usize;
    let mut brace = 0usize;
    for (index, token) in tokens.iter().enumerate() {
        match token.as_str() {
            "<" => angle += 1,
            ">" => {
                if index > 0 && tokens[index - 1] == "-" {
                    // Part of `->`.
                } else if angle == 0 {
                    return None;
                } else {
                    angle -= 1;
                }
            }
            "(" => paren += 1,
            ")" => {
                if paren == 0 {
                    return None;
                }
                paren -= 1;
            }
            "[" => bracket += 1,
            "]" => {
                if bracket == 0 {
                    return None;
                }
                bracket -= 1;
            }
            "{" => brace += 1,
            "}" => {
                if brace == 0 {
                    return None;
                }
                brace -= 1;
            }
            "," if angle == 0 && paren == 0 && bracket == 0 && brace == 0 => {
                args.push(std::mem::take(&mut current));
                continue;
            }
            _ => {}
        }
        current.push(token.clone());
    }
    if angle != 0 || paren != 0 || bracket != 0 || brace != 0 {
        return None;
    }
    args.push(current);
    Some(args)
}

/// Return the two top-level arguments of a `Result<Ok, Err>` return type, or
/// `None` when the return type is not a `Result` with two arguments.
fn result_type_args(return_type: &[String]) -> Option<Vec<Vec<String>>> {
    let result_position = return_type
        .iter()
        .position(|token| token == "Result")
        .or_else(|| return_type.iter().position(|token| token == "result"))?;
    if return_type.get(result_position + 1).map(String::as_str) != Some("<") {
        return None;
    }
    let prefix = &return_type[..result_position];
    if !prefix
        .iter()
        .all(|token| is_ident_token(token) || token == ":")
    {
        return None;
    }
    let open = result_position + 1;
    let mut depth = 0usize;
    let mut close = None;
    for (index, token) in return_type.iter().enumerate().skip(open) {
        match token.as_str() {
            "<" => depth += 1,
            ">" => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    close = Some(index);
                    break;
                }
            }
            _ => {}
        }
    }
    let close = close?;
    if close + 1 != return_type.len() {
        return None;
    }
    let args = split_top_level_args(&return_type[open + 1..close])?;
    if args.len() == 2 { Some(args) } else { None }
}

fn type_is(tokens: &[String], expected: &str) -> bool {
    if tokens.len() == 1 {
        return tokens[0] == expected;
    }
    if tokens.len() >= 4 {
        let tail = tokens.len();
        let path = &tokens[..tail - 3];
        return tokens[tail - 1] == expected
            && tokens[tail - 2] == ":"
            && tokens[tail - 3] == ":"
            && !path.is_empty()
            && path
                .iter()
                .all(|token| is_ident_token(token) || token == ":");
    }
    false
}

fn returns_result_with(return_type: &[String], error_type: &str) -> bool {
    let Some(args) = result_type_args(return_type) else {
        return false;
    };
    !args[0].is_empty() && type_is(&args[1], error_type)
}

fn contains_sequence(tokens: &[String], pattern: &[&str]) -> bool {
    if pattern.is_empty() || pattern.len() > tokens.len() {
        return false;
    }
    tokens.windows(pattern.len()).any(|window| {
        window
            .iter()
            .zip(pattern.iter())
            .all(|(token, expected)| token == expected)
    })
}

fn diagnostics_posted_in(body: &[String]) -> Vec<String> {
    let mut postings = Vec::new();
    if contains_sequence(body, &["diags", "(", ")", ".", "set", "("]) {
        postings.push("diags().set(".to_string());
    }
    if contains_sequence(body, &["diags", ".", "set", "("]) {
        postings.push("diags.set(".to_string());
    }
    for name in BANNED_CALLS {
        if contains_sequence(body, &[name, "("]) {
            postings.push(format!("{name}("));
        }
    }
    if contains_sequence(body, &[POST_INFO_ERROR, "("]) {
        postings.push(format!("{POST_INFO_ERROR}("));
    }
    postings
}

/// Spans of `finish`/`finish_dbc`/`finish_session` calls that pass an `Err(...)`
/// argument, as token index ranges `[start, end)`.
fn finish_calls_with_err(tokens: &[String]) -> Vec<(usize, usize)> {
    let mut spans = Vec::new();
    let mut index = 0;
    while index < tokens.len() {
        if FINISH_FUNCTIONS.contains(&tokens[index].as_str())
            && tokens.get(index + 1).map(String::as_str) == Some("(")
        {
            let open = index + 1;
            let end = skip_balanced(tokens, open, "(", ")");
            let has_err = (open + 1..end.saturating_sub(1).min(tokens.len())).any(|position| {
                tokens[position] == "Err"
                    && tokens.get(position + 1).map(String::as_str) == Some("(")
            });
            if has_err {
                spans.push((index, end));
            }
            index = end.max(index + 1);
        } else {
            index += 1;
        }
    }
    spans
}

fn heading_is(line: &str, prefix: &str) -> bool {
    let trimmed = line.trim_start();
    match trimmed.strip_prefix(prefix) {
        Some(rest) => rest.is_empty() || !rest.as_bytes()[0].is_ascii_alphanumeric(),
        None => false,
    }
}

fn dp9_section_lines(text: &str) -> Vec<&str> {
    let mut lines = Vec::new();
    let mut inside = false;
    for line in text.lines() {
        if !inside {
            if heading_is(line, "### DP9") {
                inside = true;
            }
            continue;
        }
        if line.starts_with("### ") || line.starts_with("## ") {
            break;
        }
        lines.push(line);
    }
    lines
}

fn grok_only_findings_rows(text: &str) -> Vec<Vec<String>> {
    let mut rows = Vec::new();
    let mut inside = false;
    for line in text.lines() {
        let trimmed = line.trim_start();
        if !inside {
            if trimmed.starts_with("### Grok-only findings") {
                inside = true;
            }
            continue;
        }
        if trimmed.starts_with("### ") || trimmed.starts_with("## ") {
            break;
        }
        if !trimmed.starts_with('|') {
            continue;
        }
        let cells = trimmed
            .trim_matches('|')
            .split('|')
            .map(|cell| cell.trim().to_string())
            .collect();
        rows.push(cells);
    }
    rows
}

fn render_type(tokens: &[String]) -> String {
    if tokens.is_empty() {
        "()".to_string()
    } else {
        tokens.join(" ")
    }
}

#[test]
fn connect_rs_has_no_sqlreturn_result_signatures() {
    let root = repo_root();
    let tokens = match production_tokens(&root, CONNECT_REL) {
        Ok(tokens) => tokens,
        Err(error) => panic!("{error}"),
    };
    let functions = parse_functions(&tokens);
    assert!(
        !functions.is_empty(),
        "{CONNECT_REL}: no production `fn` definitions were found"
    );
    let mut failures = Vec::new();
    for function in &functions {
        if returns_result_with(&function.return_type, "SQLRETURN") {
            failures.push(format!(
                "`fn {}` returns `Result<_, SQLRETURN>` (found `{}`)",
                function.name,
                render_type(&function.return_type)
            ));
        }
    }
    assert!(
        failures.is_empty(),
        "{CONNECT_REL} non-test code must have no `Result<..., SQLRETURN>` \
         function signature:\n{}",
        failures.join("\n")
    );
}

#[test]
fn connect_family_functions_return_odbc_error() {
    let root = repo_root();
    let tokens = match production_tokens(&root, CONNECT_REL) {
        Ok(tokens) => tokens,
        Err(error) => panic!("{error}"),
    };
    let functions = parse_functions(&tokens);
    let mut failures = Vec::new();
    for name in CONNECT_FAMILY_FUNCTIONS {
        let matches: Vec<&FnDef> = functions
            .iter()
            .filter(|function| function.name == name)
            .collect();
        if matches.is_empty() {
            failures.push(format!(
                "{CONNECT_REL} must define `fn {name}` in non-test code"
            ));
            continue;
        }
        for function in matches {
            if !returns_result_with(&function.return_type, "OdbcError") {
                failures.push(format!(
                    "`fn {name}` must return `Result<..., OdbcError>`; found `{}`",
                    render_type(&function.return_type)
                ));
            }
        }
    }
    assert!(
        failures.is_empty(),
        "connect module family must return `Result<_, OdbcError>`:\n{}",
        failures.join("\n")
    );
}

#[test]
fn connect_family_functions_do_not_post_diagnostics() {
    let root = repo_root();
    let tokens = match production_tokens(&root, CONNECT_REL) {
        Ok(tokens) => tokens,
        Err(error) => panic!("{error}"),
    };
    let functions = parse_functions(&tokens);
    let mut failures = Vec::new();
    for name in CONNECT_FAMILY_FUNCTIONS {
        let matches: Vec<&FnDef> = functions
            .iter()
            .filter(|function| function.name == name)
            .collect();
        if matches.is_empty() {
            failures.push(format!(
                "{CONNECT_REL} must define `fn {name}` in non-test code"
            ));
            continue;
        }
        for function in matches {
            let postings = diagnostics_posted_in(&function.body);
            if !postings.is_empty() {
                failures.push(format!(
                    "`fn {name}` posts diagnostics itself: {}",
                    postings.join(", ")
                ));
            }
        }
    }
    assert!(
        failures.is_empty(),
        "connect module family functions must not post diagnostics \
         themselves:\n{}",
        failures.join("\n")
    );
}

#[test]
fn connect_callers_post_through_finish() {
    let root = repo_root();
    let tokens = match production_tokens(&root, CONNECT_REL) {
        Ok(tokens) => tokens,
        Err(error) => panic!("{error}"),
    };
    let functions = parse_functions(&tokens);
    let mut failures = Vec::new();

    if finish_calls_with_err(&tokens).is_empty() {
        failures.push(format!(
            "{CONNECT_REL} non-test code must call `finish`/`finish_dbc`/\
             `finish_session` with an `Err(...)` argument to post the \
             converted errors at the boundary"
        ));
    }

    for name in CONNECT_FAMILY_FUNCTIONS {
        for function in functions.iter().filter(|function| function.name == name) {
            let spans = finish_calls_with_err(&function.body);
            if !spans.is_empty() {
                failures.push(format!(
                    "`fn {name}` must return its `OdbcError` instead of posting \
                     through `finish`/`finish_dbc`/`finish_session` ({} call(s) found \
                     in its body)",
                    spans.len()
                ));
            }
        }
    }

    assert!(
        failures.is_empty(),
        "connect callers must post converted errors through finish:\n{}",
        failures.join("\n")
    );
}

#[test]
fn dp9_status_updated() {
    let root = repo_root();
    let path = root.join(DP9_FINDINGS_REL);
    let text = match read_normalized(&path) {
        Ok(text) => text,
        Err(error) => panic!("{error}"),
    };
    let mut failures = Vec::new();

    let section = dp9_section_lines(&text);
    if section.is_empty() {
        failures.push(format!("{DP9_FINDINGS_REL}: no `### DP9` section found"));
    }
    let statuses: Vec<String> = section
        .iter()
        .filter_map(|line| {
            line.trim_start()
                .strip_prefix("- **Status.**")
                .map(|rest| rest.trim().to_string())
        })
        .collect();
    if statuses.is_empty() {
        failures.push(format!(
            "{DP9_FINDINGS_REL}: the `### DP9` section has no `- **Status.**` line"
        ));
    }
    for status in &statuses {
        let lower = status.to_ascii_lowercase();
        if lower.starts_with("open") {
            failures.push(format!("DP9 status still starts with `open`: {status}"));
        }
        if !lower.contains("fixed") {
            failures.push(format!(
                "DP9 status must mention fixed/partly fixed: {status}"
            ));
        }
    }

    let dp9_rows: Vec<Vec<String>> = grok_only_findings_rows(&text)
        .into_iter()
        .filter(|cells| cells.iter().any(|cell| cell == "DP9"))
        .collect();
    if dp9_rows.is_empty() {
        failures.push(format!(
            "{DP9_FINDINGS_REL}: no Grok-only findings table row for DP9 found"
        ));
    }
    for row in &dp9_rows {
        let status = row.last().map(String::as_str).unwrap_or("");
        let lower = status.to_ascii_lowercase();
        if lower == "open" || lower.starts_with("open") {
            failures.push(format!(
                "Grok-only findings DP9 row still says `open`: {row:?}"
            ));
        }
    }

    assert!(
        failures.is_empty(),
        "DP9 status update:\n{}",
        failures.join("\n")
    );
}
