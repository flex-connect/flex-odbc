//! Red structural contract tests for the deferred teardown notice flush spec
//! (`docs/test-specs/phase-0/refactor-f33-deferred-notices.md`).
//!
//! These read `sdk/src/sidecar.rs` directly. They fail on the current tree and
//! pass once a production slot-release guard flushes deferred teardown notices
//! from its `Drop` while the round-trip slot is still held, and both
//! `request_as` and `notify` wrap their slot acquisition in that guard while
//! keeping the pre-frame `flush_deferred` call.

#![allow(clippy::panic)]
#![allow(clippy::too_many_lines)]

use std::path::{Path, PathBuf};

const CALL_KEYWORDS: [&str; 15] = [
    "if", "while", "loop", "match", "async", "move", "let", "for", "in", "return", "fn", "Some",
    "Ok", "Err", "None",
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

fn is_ident_start(byte: u8) -> bool {
    byte.is_ascii_alphabetic() || byte == b'_'
}

fn is_ident_char(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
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

fn sidecar_tokens() -> Vec<String> {
    let root = repo_root();
    let path = root.join("sdk/src/sidecar.rs");
    let text = match read_normalized(&path) {
        Ok(text) => text,
        Err(error) => panic!("{error}"),
    };
    let cleaned = strip_rust_comments_and_strings(&text);
    tokenize(&cleaned)
}

/// The tokens before the first `mod tests` item, excluding inline unit tests.
fn production_tokens(tokens: &[String]) -> Vec<String> {
    let mut index = 0;
    while index + 2 < tokens.len() {
        if tokens[index] == "mod" && tokens[index + 1] == "tests" && tokens[index + 2] == "{" {
            return tokens[..index].to_vec();
        }
        index += 1;
    }
    tokens.to_vec()
}

fn find_fn_body(tokens: &[String], name: &str) -> Option<Vec<String>> {
    let mut index = 0;
    while index + 1 < tokens.len() {
        if tokens[index] == "fn" && tokens[index + 1] == name {
            let mut cursor = index + 2;
            while cursor < tokens.len() && tokens[cursor] != "{" {
                cursor += 1;
            }
            if cursor >= tokens.len() {
                return None;
            }
            let mut depth = 1usize;
            cursor += 1;
            let start = cursor;
            while cursor < tokens.len() {
                if tokens[cursor] == "{" {
                    depth += 1;
                } else if tokens[cursor] == "}" {
                    depth -= 1;
                    if depth == 0 {
                        return Some(tokens[start..cursor].to_vec());
                    }
                }
                cursor += 1;
            }
            return None;
        }
        index += 1;
    }
    None
}

/// Body tokens of the brace block opening at `open`, with the matching `}`.
fn block_body(tokens: &[String], open: usize) -> Option<(Vec<String>, usize)> {
    if tokens.get(open).map(String::as_str) != Some("{") {
        return None;
    }
    let mut depth = 1usize;
    let mut cursor = open + 1;
    let start = cursor;
    while cursor < tokens.len() {
        if tokens[cursor] == "{" {
            depth += 1;
        } else if tokens[cursor] == "}" {
            depth -= 1;
            if depth == 0 {
                return Some((tokens[start..cursor].to_vec(), cursor));
            }
        }
        cursor += 1;
    }
    None
}

/// Every production `impl Drop for <T>` in `tokens`, with the impl's body.
fn drop_impls(tokens: &[String]) -> Vec<(String, Vec<String>)> {
    let mut impls = Vec::new();
    let mut index = 0;
    while index < tokens.len() {
        if tokens[index] != "impl" {
            index += 1;
            continue;
        }
        let mut cursor = index + 1;
        let mut header = Vec::new();
        while cursor < tokens.len() && tokens[cursor] != "{" {
            header.push(tokens[cursor].as_str());
            cursor += 1;
        }
        if cursor >= tokens.len() {
            break;
        }
        if let Some(position) = header
            .windows(2)
            .position(|window| window[0] == "Drop" && window[1] == "for")
        {
            let mut type_name = None;
            for token in &header[position + 2..] {
                if *token == "<" || *token == "where" {
                    break;
                }
                if is_ident_start(token.as_bytes().first().copied().unwrap_or(0)) {
                    type_name = Some((*token).to_string());
                }
            }
            if let Some(name) = type_name
                && let Some((body, end)) = block_body(tokens, cursor)
            {
                impls.push((name, body));
                index = end + 1;
                continue;
            }
        }
        index = cursor + 1;
    }
    impls
}

/// Names called as `name(` in `tokens`, excluding keywords and declarations.
fn called_names(tokens: &[String]) -> Vec<String> {
    let mut names = Vec::new();
    for index in 0..tokens.len().saturating_sub(1) {
        if tokens[index + 1] != "(" {
            continue;
        }
        if index > 0 && tokens[index - 1] == "fn" {
            continue;
        }
        let name = tokens[index].as_str();
        if !is_ident_start(name.as_bytes().first().copied().unwrap_or(0))
            || CALL_KEYWORDS.contains(&name)
        {
            continue;
        }
        names.push(name.to_string());
    }
    names
}

fn calls_name(tokens: &[String], name: &str) -> bool {
    tokens
        .windows(2)
        .any(|window| window[0] == name && window[1] == "(")
}

/// True when `body` calls `name` directly or through a same-file helper whose
/// body reaches it.
fn body_reaches_call(body: &[String], name: &str, all: &[String], depth: usize) -> bool {
    if calls_name(body, name) {
        return true;
    }
    if depth == 0 {
        return false;
    }
    for called in called_names(body) {
        if let Some(callee) = find_fn_body(all, &called)
            && body_reaches_call(&callee, name, all, depth - 1)
        {
            return true;
        }
    }
    false
}

/// Index of the call `name(` in `body`.
fn call_index(body: &[String], name: &str) -> Option<usize> {
    body.windows(2)
        .position(|window| window[0] == name && window[1] == "(")
}

/// Position in `body` of the slot acquisition: the direct `name(` call, or the
/// same-file helper call that reaches it.
fn acquire_position(body: &[String], acquire: &str, all: &[String]) -> Option<usize> {
    if let Some(index) = call_index(body, acquire) {
        return Some(index);
    }
    for index in 0..body.len().saturating_sub(1) {
        if body[index + 1] != "(" {
            continue;
        }
        if index > 0 && body[index - 1] == "fn" {
            continue;
        }
        let name = body[index].as_str();
        if !is_ident_start(name.as_bytes().first().copied().unwrap_or(0))
            || CALL_KEYWORDS.contains(&name)
        {
            continue;
        }
        if let Some(callee) = find_fn_body(all, name)
            && body_reaches_call(&callee, acquire, all, 2)
        {
            return Some(index);
        }
    }
    None
}

/// True when `tokens` constructs `type_name` (struct literal, tuple-struct
/// literal, or associated call).
fn constructs_type(tokens: &[String], type_name: &str) -> bool {
    tokens
        .windows(2)
        .any(|window| window[0] == type_name && matches!(window[1].as_str(), "{" | "::" | "("))
}

/// Byte/token start of the statement containing `index`.
fn statement_start(tokens: &[String], index: usize) -> usize {
    tokens[..index]
        .iter()
        .rposition(|token| matches!(token.as_str(), ";" | "{" | "}"))
        .map_or(0, |position| position + 1)
}

/// True when `body` constructs the guard type directly after the acquisition,
/// or in the same statement as the acquisition (for example
/// `Guard::new(self, self.session.acquire_until(...)?)`).
fn direct_wrap(body: &[String], acquire_at: usize, type_name: &str) -> bool {
    let start = statement_start(body, acquire_at);
    for index in 0..body.len().saturating_sub(1) {
        if body[index] != type_name {
            continue;
        }
        if !matches!(body[index + 1].as_str(), "{" | "::" | "(") {
            continue;
        }
        if index > acquire_at || (index >= start && index <= acquire_at) {
            return true;
        }
    }
    false
}

/// True when a same-file helper called after the acquisition, or in the same
/// statement as the acquisition, constructs the guard type.
fn helper_wrap(body: &[String], acquire_at: usize, type_name: &str, all: &[String]) -> bool {
    let start = statement_start(body, acquire_at);
    for index in 0..body.len().saturating_sub(1) {
        if body[index + 1] != "(" {
            continue;
        }
        if index > 0 && body[index - 1] == "fn" {
            continue;
        }
        let name = body[index].as_str();
        if !is_ident_start(name.as_bytes().first().copied().unwrap_or(0))
            || CALL_KEYWORDS.contains(&name)
        {
            continue;
        }
        if !(index > acquire_at || (index >= start && index <= acquire_at)) {
            continue;
        }
        if let Some(callee) = find_fn_body(all, name)
            && constructs_type(&callee, type_name)
        {
            return true;
        }
    }
    false
}

fn guard_types_with_flush(tokens: &[String]) -> Vec<String> {
    drop_impls(tokens)
        .into_iter()
        .filter(|(_, body)| body_reaches_call(body, "flush_deferred", tokens, 3))
        .map(|(name, _)| name)
        .collect()
}

#[test]
fn a_production_drop_guard_flushes_deferred_notices() {
    let all = sidecar_tokens();
    let production = production_tokens(&all);
    let drops = drop_impls(&production);
    let guard_types = guard_types_with_flush(&production);
    assert!(
        !guard_types.is_empty(),
        "sdk/src/sidecar.rs must define a production `impl Drop` guard that calls \
         `flush_deferred` (directly or through a same-file helper) so an idle session does \
         not keep deferred teardown notices queued; production Drop impls found: {:?}",
        drops.iter().map(|(name, _)| name).collect::<Vec<_>>()
    );
}

#[test]
fn request_and_notify_wrap_slot_acquisition_in_the_flush_guard() {
    let all = sidecar_tokens();
    let production = production_tokens(&all);
    let guard_types = guard_types_with_flush(&production);

    let mut failures = Vec::new();
    if guard_types.is_empty() {
        failures.push("no production `impl Drop` guard calls `flush_deferred`".to_string());
    }

    for (function, acquire) in [("request_as", "acquire_until"), ("notify", "try_acquire")] {
        let Some(body) = find_fn_body(&production, function) else {
            failures.push(format!("`fn {function}` not found in sdk/src/sidecar.rs"));
            continue;
        };
        let Some(acquire_at) = acquire_position(&body, acquire, &production) else {
            failures.push(format!(
                "`{function}` must keep acquiring the round-trip slot via `{acquire}`"
            ));
            continue;
        };
        let wrapped = guard_types.iter().any(|type_name| {
            direct_wrap(&body, acquire_at, type_name)
                || helper_wrap(&body, acquire_at, type_name, &production)
        });
        if !wrapped {
            failures.push(format!(
                "`{function}` must wrap its `{acquire}` slot acquisition in the `Drop` guard \
                 that flushes deferred notices (directly or through a same-file helper that \
                 constructs it), so the slot release flushes queued teardown notices"
            ));
        }
    }

    assert!(
        failures.is_empty(),
        "slot-release guard contract failed:\n  - {}",
        failures.join("\n  - ")
    );
}

#[test]
fn request_and_notify_flush_deferred_before_their_frame() {
    let all = sidecar_tokens();
    let production = production_tokens(&all);

    let mut failures = Vec::new();
    for (function, acquire, frame_call) in [
        ("request_as", "acquire_until", "write_after"),
        ("notify", "try_acquire", "send_notice"),
    ] {
        let Some(body) = find_fn_body(&production, function) else {
            failures.push(format!("`fn {function}` not found in sdk/src/sidecar.rs"));
            continue;
        };
        let Some(acquire_at) = acquire_position(&body, acquire, &production) else {
            failures.push(format!(
                "`{function}` must keep acquiring the round-trip slot via `{acquire}`"
            ));
            continue;
        };
        let Some(flush_at) = call_index(&body, "flush_deferred") else {
            failures.push(format!(
                "`{function}` must keep calling `flush_deferred` before its own frame"
            ));
            continue;
        };
        let Some(frame_at) = call_index(&body, frame_call) else {
            failures.push(format!(
                "`{function}` must keep writing its own frame via `{frame_call}`"
            ));
            continue;
        };
        if !(acquire_at < flush_at && flush_at < frame_at) {
            failures.push(format!(
                "`{function}` must call `flush_deferred` while it holds the slot and before \
                 writing its own frame (`{acquire}` then `flush_deferred` then `{frame_call}`)"
            ));
        }
    }

    assert!(
        failures.is_empty(),
        "pre-frame flush contract failed:\n  - {}",
        failures.join("\n  - ")
    );
}
