//! Red contract tests for the server-JoinSet reap spec
//! (`docs/test-specs/phase-0/refactor-m13-server-joinset.md`).
//!
//! These read `crates/flex-odbc-server/src/server.rs` directly. They fail on
//! the current tree and pass once the accept loop reaps finished connection
//! tasks while it is still running, with accept, spawn, shutdown, and post-loop
//! drain behavior preserved.

#![allow(clippy::panic)]
#![allow(clippy::too_many_lines)]

use std::path::{Path, PathBuf};

const REAP_NAMES: [&str; 2] = ["try_join_next", "join_next"];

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

fn has_sequence(tokens: &[String], sequence: &[&str]) -> bool {
    if sequence.is_empty() || tokens.len() < sequence.len() {
        return false;
    }
    tokens.windows(sequence.len()).any(|window| {
        window
            .iter()
            .zip(sequence)
            .all(|(token, want)| token == want)
    })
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

fn loop_blocks(tokens: &[String]) -> Vec<(usize, usize)> {
    let mut blocks = Vec::new();
    let mut index = 0;
    while index + 1 < tokens.len() {
        if tokens[index] == "loop" && tokens[index + 1] == "{" {
            let mut depth = 1usize;
            let start = index + 2;
            let mut cursor = start;
            while cursor < tokens.len() {
                if tokens[cursor] == "{" {
                    depth += 1;
                } else if tokens[cursor] == "}" {
                    depth -= 1;
                    if depth == 0 {
                        blocks.push((start, cursor));
                        break;
                    }
                }
                cursor += 1;
            }
            index = cursor + 1;
        } else {
            index += 1;
        }
    }
    blocks
}

fn contains_reap_token(tokens: &[String]) -> bool {
    tokens
        .iter()
        .any(|token| REAP_NAMES.contains(&token.as_str()))
}

fn arm_breaks_on_shutdown(tokens: &[String]) -> bool {
    for (index, token) in tokens.iter().enumerate() {
        if token != "shutdown" {
            continue;
        }
        let limit = (index + 16).min(tokens.len().saturating_sub(3));
        let mut cursor = index + 1;
        while cursor <= limit {
            if tokens[cursor] == "=" && tokens[cursor + 1] == ">" && tokens[cursor + 2] == "break" {
                return true;
            }
            cursor += 1;
        }
    }
    false
}

/// True when the loop either calls `try_join_next`/`join_next` directly on
/// `tasks` or calls a helper function defined in the same file whose body uses
/// one of them.
fn reaps_finished_tasks(loop_tokens: &[String], server_tokens: &[String], reaps: &mut bool) {
    if contains_reap_token(loop_tokens) {
        *reaps = true;
        return;
    }
    let keywords = [
        "if", "while", "loop", "match", "async", "move", "let", "for", "in", "return", "fn",
        "Some", "Ok", "Err", "None",
    ];
    for index in 0..loop_tokens.len().saturating_sub(1) {
        if loop_tokens[index + 1] != "(" {
            continue;
        }
        if index > 0 && loop_tokens[index - 1] == "." {
            continue;
        }
        let name = loop_tokens[index].as_str();
        if !is_ident_start(name.as_bytes().first().copied().unwrap_or(0))
            || keywords.contains(&name)
        {
            continue;
        }
        if let Some(body) = find_fn_body(server_tokens, name)
            && contains_reap_token(&body)
        {
            *reaps = true;
            return;
        }
    }
}

#[test]
fn serve_accept_loop_reaps_finished_tasks_while_running() {
    let root = repo_root();
    let path = root.join("crates/flex-odbc-server/src/server.rs");
    let text = match read_normalized(&path) {
        Ok(text) => text,
        Err(error) => panic!("{error}"),
    };
    let cleaned = strip_rust_comments_and_strings(&text);
    let tokens = tokenize(&cleaned);

    let serve = match find_fn_body(&tokens, "serve") {
        Some(body) => body,
        None => panic!("crates/flex-odbc-server/src/server.rs: `fn serve` not found"),
    };

    let mut failures = Vec::new();

    if !has_sequence(&serve, &["JoinSet", ":", ":", "new", "("]) {
        failures.push("`serve` must create the connection task JoinSet".to_string());
    }

    let loop_block = loop_blocks(&serve).into_iter().find(|(start, end)| {
        let body = &serve[*start..*end];
        has_sequence(body, &["accept", "("]) && body.iter().any(|token| token == "serve_connection")
    });

    match loop_block {
        Some((start, end)) => {
            let body = &serve[start..end];
            if !has_sequence(body, &["listener", ".", "accept", "("]) {
                failures.push("the accept loop must keep accepting on the listener".to_string());
            }
            if !has_sequence(body, &[".", "spawn", "("])
                || !body.iter().any(|token| token == "serve_connection")
            {
                failures.push(
                    "the accept loop must keep spawning `serve_connection` into the JoinSet"
                        .to_string(),
                );
            }
            if !arm_breaks_on_shutdown(body) {
                failures.push(
                    "the accept loop must keep the shutdown arm that breaks out of the loop"
                        .to_string(),
                );
            }
            let mut reaps = false;
            reaps_finished_tasks(body, &tokens, &mut reaps);
            if !reaps {
                failures.push(
                    "the accept loop must reap finished connection tasks while running \
                     (`try_join_next`, a looped `join_next`, or a helper that calls one of them)"
                        .to_string(),
                );
            }

            let after = &serve[end..];
            if !has_sequence(after, &["shutdown_tx", ".", "send", "(", "true", ")"]) {
                failures.push(
                    "after the accept loop, `serve` must keep `shutdown_tx.send(true)`".to_string(),
                );
            }
            let send_at = after.windows(4).position(|window| {
                window[0] == "shutdown_tx" && window[1] == "." && window[2] == "send"
            });
            let drain_at = after
                .iter()
                .position(|token| token == "join_next" || token == "drain");
            match (send_at, drain_at) {
                (Some(send), Some(drain)) if send < drain => {}
                (Some(_), Some(_)) => failures.push(
                    "the post-loop drain must run after `shutdown_tx.send(true)`".to_string(),
                ),
                (_, None) => failures.push(
                    "after the accept loop, `serve` must keep draining the JoinSet".to_string(),
                ),
                (None, _) => failures.push(
                    "after the accept loop, `serve` must keep `shutdown_tx.send(true)`".to_string(),
                ),
            }
        }
        None => failures.push(
            "crates/flex-odbc-server/src/server.rs: `serve` accept loop not found".to_string(),
        ),
    }

    assert!(
        failures.is_empty(),
        "server.rs accept loop contract failed:\n  - {}",
        failures.join("\n  - ")
    );
}
