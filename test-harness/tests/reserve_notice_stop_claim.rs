//! Red structural contract tests for the reserve_notice stop-claim spec
//! (`docs/test-specs/phase-0/refactor-t9-reserve-notice-stop-claim.md`).
//!
//! These read `sdk/src/odbc/handles/channel.rs` directly. They fail on the
//! current tree and pass once `reserve_notice` honors the process-stop claim:
//! when `stop_claim` is set it returns `Reservation::NoSession` without
//! reserving an in-flight slot, so `close_for_process_stop` cannot take the
//! channel away from a notice that raced with the launcher idle stop.

#![allow(clippy::panic)]
#![allow(clippy::too_many_lines)]

use std::path::{Path, PathBuf};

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

fn channel_tokens() -> Vec<String> {
    let root = repo_root();
    let path = root.join("sdk/src/odbc/handles/channel.rs");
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

/// All `fn <name>` bodies in `tokens` (a trait impl method and its inherent
/// counterpart can share a name).
fn find_fn_bodies(tokens: &[String], name: &str) -> Vec<Vec<String>> {
    let mut bodies = Vec::new();
    let mut index = 0;
    while index + 1 < tokens.len() {
        if tokens[index] == "fn" && tokens[index + 1] == name {
            let mut cursor = index + 2;
            while cursor < tokens.len() && tokens[cursor] != "{" {
                cursor += 1;
            }
            if cursor >= tokens.len() {
                break;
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
                        bodies.push(tokens[start..cursor].to_vec());
                        index = cursor;
                        break;
                    }
                }
                cursor += 1;
            }
            if cursor >= tokens.len() {
                break;
            }
        }
        index += 1;
    }
    bodies
}

/// The body of `fn <name>` that contains `marker`; trait-delegation wrappers
/// with the same name do not contain the implementation marker.
fn find_fn_body(tokens: &[String], name: &str, marker: &str) -> Option<Vec<String>> {
    find_fn_bodies(tokens, name)
        .into_iter()
        .find(|body| body.iter().any(|token| token == marker))
}

/// Token index of the first occurrence of `pattern` in `tokens`.
fn sequence_index(tokens: &[String], pattern: &[&str]) -> Option<usize> {
    if pattern.is_empty() || tokens.len() < pattern.len() {
        return None;
    }
    tokens.windows(pattern.len()).position(|window| {
        window
            .iter()
            .zip(pattern.iter())
            .all(|(token, expected)| token.as_str() == *expected)
    })
}

#[test]
fn reserve_notice_honors_the_process_stop_claim() {
    let all = channel_tokens();
    let production = production_tokens(&all);
    let Some(body) = find_fn_body(&production, "reserve_notice", "in_flight") else {
        panic!(
            "sdk/src/odbc/handles/channel.rs: `fn reserve_notice` with an in-flight slot not found"
        );
    };

    let mut failures = Vec::new();
    let stop_at = body.iter().position(|token| token == "stop_claim");
    let no_session_at = sequence_index(&body, &["Reservation", ":", ":", "NoSession"]);
    let acquired_at = sequence_index(&body, &["Reservation", ":", ":", "Acquired"]);
    let dead_at = sequence_index(&body, &["Reservation", ":", ":", "Dead"]);
    let in_flight_at = body.iter().position(|token| token == "in_flight");

    match stop_at {
        None => failures.push(
            "`reserve_notice` must check `stop_claim` before reserving a slot and return \
             `Reservation::NoSession` when a process stop claimed the channel; it currently \
             ignores `stop_claim` and can acquire an in-flight slot on an `Open` channel"
                .to_string(),
        ),
        Some(stop_at) => {
            let negated = stop_at > 0 && body[stop_at - 1] == "!";
            let compared_false = body
                .get(stop_at + 1..stop_at + 4)
                .is_some_and(|next| next[0] == "==" && next[1] == "false");
            if negated || compared_false {
                failures.push(
                    "`reserve_notice` must return `Reservation::NoSession` when `stop_claim` \
                     is true, not when it is false"
                        .to_string(),
                );
            }
            match no_session_at {
                None => failures.push(
                    "`reserve_notice` must return `Reservation::NoSession` on the stop-claim \
                     path (the no-session outcome, not `Dead`)"
                        .to_string(),
                ),
                Some(no_session_at) => {
                    if no_session_at <= stop_at {
                        failures.push(
                            "`reserve_notice` must return `Reservation::NoSession` after \
                             checking `stop_claim`, not before"
                                .to_string(),
                        );
                    }
                    if let Some(acquired_at) = acquired_at
                        && no_session_at >= acquired_at
                    {
                        failures.push(
                            "`reserve_notice` must take the stop-claim `NoSession` path before \
                             the `Acquired` path so no slot is reserved while a stop is claimed"
                                .to_string(),
                        );
                    }
                }
            }
        }
    }

    match acquired_at {
        None => failures.push(
            "`reserve_notice` must still return `Reservation::Acquired` for an open, \
             unclaimed channel"
                .to_string(),
        ),
        Some(acquired_at) => {
            if let Some(stop_at) = stop_at
                && stop_at >= acquired_at
            {
                failures.push(
                    "`reserve_notice` must check `stop_claim` before returning \
                     `Reservation::Acquired`"
                        .to_string(),
                );
            }
        }
    }

    if in_flight_at.is_none() {
        failures.push(
            "`reserve_notice` must still reserve the in-flight slot for an acquired notice"
                .to_string(),
        );
    } else if let (Some(stop_at), Some(in_flight_at)) = (stop_at, in_flight_at)
        && stop_at >= in_flight_at
    {
        failures.push(
            "`reserve_notice` must check `stop_claim` before incrementing `in_flight`".to_string(),
        );
    }

    if dead_at.is_none() {
        failures.push(
            "`reserve_notice` must keep reporting `Reservation::Dead` for a dead channel"
                .to_string(),
        );
    }

    assert!(
        failures.is_empty(),
        "reserve_notice stop-claim contract failed:\n  - {}",
        failures.join("\n  - ")
    );
}

#[test]
fn process_stop_claim_and_close_contract_stays_intact() {
    let all = channel_tokens();
    let production = production_tokens(&all);

    let mut failures = Vec::new();
    match find_fn_body(&production, "claim_process_stop", "connected") {
        None => failures.push(
            "sdk/src/odbc/handles/channel.rs: `fn claim_process_stop` gating on `connected` \
             not found"
                .to_string(),
        ),
        Some(claim) => {
            for token in ["stop_claim", "in_flight", "connected"] {
                if !claim.iter().any(|candidate| candidate == token) {
                    failures.push(format!(
                        "`claim_process_stop` must keep gating the claim on `{token}`"
                    ));
                }
            }
        }
    }

    match find_fn_body(&production, "close_for_process_stop", "IdleClosed") {
        None => failures.push(
            "sdk/src/odbc/handles/channel.rs: `fn close_for_process_stop` closing to \
             `IdleClosed` not found"
                .to_string(),
        ),
        Some(close) => {
            if !close.iter().any(|token| token == "IdleClosed") {
                failures.push(
                    "`close_for_process_stop` must keep moving the channel to `IdleClosed`"
                        .to_string(),
                );
            }
            if !close.iter().any(|token| token == "shutdown") {
                failures.push(
                    "`close_for_process_stop` must keep shutting the sidecar down".to_string(),
                );
            }
        }
    }

    assert!(
        failures.is_empty(),
        "process-stop contract failed:\n  - {}",
        failures.join("\n  - ")
    );
}
