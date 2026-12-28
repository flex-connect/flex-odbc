//! Red structural contract tests for the trace writer I/O spec
//! (`docs/test-specs/phase-0/refactor-t4-trace-writer-io.md`).
//!
//! These read `sdk/src/trace.rs` directly. They fail on the current tree and
//! pass once `write_call_line` enqueues the bounded line non-blocking into a
//! bounded queue drained by a dedicated process-global trace writer thread that
//! owns all file I/O, so no traced ODBC call blocks on the trace file.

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

fn trace_tokens() -> Vec<String> {
    let root = repo_root();
    let path = root.join("sdk/src/trace.rs");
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

fn has_token(tokens: &[String], needle: &str) -> bool {
    tokens.iter().any(|token| token == needle)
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

/// All `fn <name>` bodies in `tokens` with their names.
fn fn_bodies_with_names(tokens: &[String]) -> Vec<(String, Vec<String>)> {
    let mut bodies = Vec::new();
    let mut index = 0;
    while index + 1 < tokens.len() {
        if tokens[index] == "fn" && is_ident_start_token(&tokens[index + 1]) {
            let name = tokens[index + 1].clone();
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
                        bodies.push((name, tokens[start..cursor].to_vec()));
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

fn is_ident_start_token(token: &str) -> bool {
    token
        .as_bytes()
        .first()
        .is_some_and(|byte| is_ident_start(*byte))
}

/// The body of `fn <name>` (the first one found).
fn find_fn_body(tokens: &[String], name: &str) -> Option<Vec<String>> {
    fn_bodies_with_names(tokens)
        .into_iter()
        .find(|(candidate, _)| candidate == name)
        .map(|(_, body)| body)
}

#[test]
fn write_call_line_does_no_file_io_and_enqueues_non_blocking() {
    let all = trace_tokens();
    let production = production_tokens(&all);
    let mut failures = Vec::new();

    let Some(body) = find_fn_body(&production, "write_call_line") else {
        panic!("sdk/src/trace.rs: `fn write_call_line` not found");
    };

    for forbidden in [
        "metadata",
        "remove_file",
        "rename",
        "OpenOptions",
        "write_all",
    ] {
        if has_token(&body, forbidden) {
            failures.push(format!(
                "`write_call_line` must not perform file I/O on the caller thread; found \
                 `{forbidden}` in its body"
            ));
        }
    }
    if sequence_index(&body, &["std", ":", ":", "fs"]).is_some() {
        failures
            .push("`write_call_line` must not touch `std::fs` on the caller thread".to_string());
    }

    if !has_token(&body, "is_enabled") {
        failures.push(
            "`write_call_line` must still return early when the config is disabled or empty \
             (`is_enabled`)"
                .to_string(),
        );
    }
    if !has_token(&body, "return") {
        failures.push(
            "`write_call_line` must still return early for a disabled or empty config".to_string(),
        );
    }
    if !has_token(&body, "bound_line") {
        failures.push(
            "`write_call_line` must still bound the line with `bound_line` before enqueueing"
                .to_string(),
        );
    }
    if has_token(&body, "send") {
        failures.push(
            "`write_call_line` must enqueue non-blocking, not with a blocking `.send`".to_string(),
        );
    }
    if has_token(&body, "recv") {
        failures.push("`write_call_line` must not wait on the writer thread (`recv`)".to_string());
    }
    for wait in ["sleep", "park", "yield_now"] {
        if has_token(&body, wait) {
            failures.push(format!(
                "`write_call_line` must not wait or spin on the writer thread (`{wait}`)"
            ));
        }
    }

    let has_try_send = has_token(&production, "try_send");
    let has_try_push = has_token(&production, "try_push");
    let has_sync_channel = has_token(&production, "sync_channel");
    let has_custom_bounded = has_token(&production, "try_lock")
        && (has_token(&production, "push") || has_token(&production, "push_back"))
        && has_token(&production, "len");

    if !(has_try_send || has_try_push || has_custom_bounded) {
        failures.push(
            "the trace queue must use a non-blocking bounded push (`sync_channel` + `try_send`, \
             `try_push`, or a `try_lock` bounded buffer); none found"
                .to_string(),
        );
    } else if has_try_send && !has_sync_channel {
        failures.push(
            "`try_send` requires a bounded `sync_channel` queue (fixed capacity)".to_string(),
        );
    }
    if !has_sync_channel && !has_custom_bounded {
        failures.push(
            "the trace queue must be bounded with a fixed capacity (`sync_channel` or an \
             equivalent bounded queue)"
                .to_string(),
        );
    }

    assert!(
        failures.is_empty(),
        "trace writer enqueue contract failed:\n  - {}",
        failures.join("\n  - ")
    );
}

#[test]
fn writer_thread_owns_file_io_without_a_mutex_across_io() {
    let all = trace_tokens();
    let production = production_tokens(&all);
    let bodies = fn_bodies_with_names(&production);
    let mut failures = Vec::new();

    let io_writers: Vec<(&str, &Vec<String>)> = bodies
        .iter()
        .filter(|(_, body)| has_token(body, "write_all"))
        .map(|(name, body)| (name.as_str(), body))
        .collect();

    match io_writers.as_slice() {
        [] => failures.push(
            "no production function owns `write_all` for the trace writer thread".to_string(),
        ),
        [(name, body), ..] => {
            if *name == "write_call_line" {
                failures.push(
                    "the trace file I/O (`write_all`) is still inside `write_call_line`; move it \
                     to the dedicated writer thread"
                        .to_string(),
                );
            }
            if *name == "warn" {
                failures.push("`warn` must stay independent of the call-trace writer".to_string());
            }
            for required in [
                "metadata",
                "remove_file",
                "rename",
                "OpenOptions",
                "backup_path",
                "saturating_add",
                "NotFound",
            ] {
                if !has_token(body, required) {
                    failures.push(format!(
                        "the trace writer file-I/O function must own `{required}`"
                    ));
                }
            }
        }
    }

    if io_writers.len() > 1 {
        let names: Vec<&str> = io_writers.iter().map(|(name, _)| *name).collect();
        failures.push(format!(
            "only the single writer thread may perform `write_all`; found in {names:?}"
        ));
    }

    // Trace-file I/O markers; `OpenOptions` alone is shared with `warn`.
    let trace_io_tokens = [
        "metadata",
        "remove_file",
        "rename",
        "write_all",
        "backup_path",
        "saturating_add",
    ];
    for (name, body) in &bodies {
        if !trace_io_tokens.iter().any(|token| has_token(body, token)) {
            continue;
        }
        for lock in [
            "lock",
            "lock_recover",
            "read_recover",
            "write_recover",
            "WRITER_MUTEX",
        ] {
            if has_token(body, lock) {
                failures.push(format!(
                    "`{name}` performs trace file I/O while acquiring a mutex (`{lock}`); no \
                     process-global mutex may be held across file I/O; the single writer thread \
                     must serialize writes"
                ));
            }
        }
    }

    if !has_token(&production, "spawn") {
        failures.push(
            "the trace writer thread must be spawned from production code (started lazily on the \
             first enqueue)"
                .to_string(),
        );
    }
    if !has_token(&production, "thread") {
        failures.push(
            "the trace writer must run on a dedicated `std::thread` writer thread".to_string(),
        );
    }

    assert!(
        failures.is_empty(),
        "trace writer thread contract failed:\n  - {}",
        failures.join("\n  - ")
    );
}

#[test]
fn flush_seam_exists_and_obsolete_poison_mutex_test_is_removed() {
    let all = trace_tokens();
    let mut failures = Vec::new();

    let has_flush = fn_bodies_with_names(&all)
        .iter()
        .any(|(name, _)| name.contains("flush") || name.contains("drain"));
    if !has_flush {
        failures.push(
            "sdk/src/trace.rs must expose a test-visible flush/drain helper (e.g. \
             `#[cfg(test)] pub(crate) fn flush_writer()`) so unit tests wait for queued lines \
             before reading the trace file"
                .to_string(),
        );
    }

    if has_token(&all, "poisoned_writer_mutex_is_recovered") {
        failures.push(
            "the obsolete `poisoned_writer_mutex_is_recovered` test must be removed or replaced \
             with an equivalent best-effort writer-failure test"
                .to_string(),
        );
    }

    assert!(
        failures.is_empty(),
        "trace writer test-seam contract failed:\n  - {}",
        failures.join("\n  - ")
    );
}

#[test]
fn line_bounding_rotation_and_drop_on_failure_stay_present() {
    let all = trace_tokens();
    let production = production_tokens(&all);
    let mut failures = Vec::new();

    match find_fn_body(&production, "bound_line") {
        None => failures.push("`fn bound_line` must stay present".to_string()),
        Some(body) => {
            for token in [
                "min",
                "MAX_TRACE_LINE_BYTES",
                "saturating_sub",
                "is_char_boundary",
            ] {
                if !has_token(&body, token) {
                    failures.push(format!(
                        "`bound_line` must keep its `{token}` bounding logic"
                    ));
                }
            }
        }
    }

    for token in [
        "backup_path",
        "metadata",
        "remove_file",
        "rename",
        "NotFound",
        "saturating_add",
        "OpenOptions",
        "create",
        "append",
        "write_all",
        "bound_line",
        "is_enabled",
        "MAX_TRACE_LINE_BYTES",
        "MAX_TRACE_STRING_BYTES",
    ] {
        if !has_token(&production, token) {
            failures.push(format!(
                "sdk/src/trace.rs must keep the trace `{token}` logic"
            ));
        }
    }

    match find_fn_body(&production, "write_call_line") {
        None => failures.push("`fn write_call_line` must stay present".to_string()),
        Some(body) => {
            for token in ["is_enabled", "bound_line"] {
                if !has_token(&body, token) {
                    failures.push(format!("`write_call_line` must keep `{token}`"));
                }
            }
        }
    }

    match find_fn_body(&production, "backup_path") {
        None => failures.push("`fn backup_path` must stay present".to_string()),
        Some(body) => {
            if !has_token(&body, "push") {
                failures.push("`backup_path` must keep deriving `<path>.1`".to_string());
            }
        }
    }

    for (name, body) in &fn_bodies_with_names(&production) {
        if !has_token(body, "write_all") {
            continue;
        }
        for panic_token in ["unwrap", "expect", "panic"] {
            if has_token(body, panic_token) {
                failures.push(format!(
                    "the trace writer function `{name}` must ignore file errors without \
                     `{panic_token}`"
                ));
            }
        }
    }

    assert!(
        failures.is_empty(),
        "trace line/rotation/drop-on-failure contract failed:\n  - {}",
        failures.join("\n  - ")
    );
}

#[test]
fn warn_stays_unchanged_and_independent_of_the_call_trace() {
    let all = trace_tokens();
    let production = production_tokens(&all);
    let mut failures = Vec::new();

    let Some(body) = find_fn_body(&production, "warn") else {
        panic!("sdk/src/trace.rs: `fn warn` not found");
    };

    for required in [
        "env",
        "var",
        "is_empty",
        "OpenOptions",
        "create",
        "append",
        "open",
        "writeln",
        "stderr",
    ] {
        if !has_token(&body, required) {
            failures.push(format!("`warn` must stay unchanged: missing `{required}`"));
        }
    }

    for forbidden in [
        "bound_line",
        "backup_path",
        "metadata",
        "remove_file",
        "rename",
        "write_call_line",
        "WRITER_MUTEX",
        "sync_channel",
        "try_send",
        "try_push",
        "flush",
        "drain",
    ] {
        if has_token(&body, forbidden) {
            failures.push(format!(
                "`warn` must stay independent of the call trace: found `{forbidden}`"
            ));
        }
    }

    assert!(
        failures.is_empty(),
        "warn channel contract failed:\n  - {}",
        failures.join("\n  - ")
    );
}
