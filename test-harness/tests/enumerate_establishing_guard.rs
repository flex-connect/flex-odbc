//! Red structural contract tests for the enumerate establishing-guard spec
//! (`docs/test-specs/phase-0/refactor-t10-enumerate-establishing.md`).
//!
//! These read `sdk/src/odbc/enumerate.rs` and `sdk/src/launcher.rs` directly.
//! The first test fails on the current tree and passes once `enumerate::establish`
//! holds `launcher::establishing` across `connect_sidecar`, the handshake, and
//! `install_probe_session`, so the launcher idle loop cannot stop the child
//! while the probe establishes its channel. The remaining tests are regression
//! pins for the launch order and the idle-loop guard/drop behavior.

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

fn tokens_for(relative_path: &str) -> Vec<String> {
    let root = repo_root();
    let path = root.join(relative_path);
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

fn enumerate_production_tokens() -> Vec<String> {
    production_tokens(&tokens_for("sdk/src/odbc/enumerate.rs"))
}

fn launcher_production_tokens() -> Vec<String> {
    production_tokens(&tokens_for("sdk/src/launcher.rs"))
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

/// The body of the brace block opened after the first `header` token sequence.
fn find_impl_block(tokens: &[String], header: &[&str]) -> Option<Vec<String>> {
    let start = sequence_index(tokens, header)?;
    let mut cursor = start + header.len();
    while cursor < tokens.len() && tokens[cursor] != "{" {
        cursor += 1;
    }
    if cursor >= tokens.len() {
        return None;
    }
    cursor += 1;
    let body_start = cursor;
    let mut depth = 1usize;
    while cursor < tokens.len() {
        if tokens[cursor] == "{" {
            depth += 1;
        } else if tokens[cursor] == "}" {
            depth -= 1;
            if depth == 0 {
                return Some(tokens[body_start..cursor].to_vec());
            }
        }
        cursor += 1;
    }
    None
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

fn brace_depth_at(tokens: &[String], index: usize) -> isize {
    let mut depth = 0isize;
    for token in tokens.iter().take(index) {
        match token.as_str() {
            "{" => depth += 1,
            "}" => depth -= 1,
            _ => {}
        }
    }
    depth
}

/// Whether `tokens[index]` calls the launcher establishing guard (a path call
/// such as `launcher::establishing`, a method call, or a bare call).
fn is_guard_call(tokens: &[String], index: usize) -> bool {
    if tokens[index] != "establishing" {
        return false;
    }
    // `tokenize` emits each `:` as its own token, so a path call's `::` shows
    // up as two adjacent `:` tokens immediately before `establishing`.
    let preceded_by_colon_pair = index >= 2 && tokens[index - 1] == ":" && tokens[index - 2] == ":";
    let preceded_by_path = index > 0
        && (tokens[index - 1] == "::" || tokens[index - 1] == "." || preceded_by_colon_pair);
    let followed_by_call = index + 1 < tokens.len() && tokens[index + 1] == "(";
    preceded_by_path || followed_by_call
}

/// The `let` statement that binds the guard call: its token index and the
/// bound name.
fn guard_binding_let(body: &[String], guard_at: usize) -> Option<(usize, String)> {
    let mut cursor = guard_at;
    while cursor > 0 {
        cursor -= 1;
        let token = &body[cursor];
        if token == "let" {
            let mut binding_at = cursor + 1;
            if body
                .get(binding_at)
                .is_some_and(|candidate| candidate == "mut")
            {
                binding_at += 1;
            }
            return Some((cursor, body.get(binding_at)?.clone()));
        }
        if token == ";" || token == "{" || token == "}" {
            return None;
        }
    }
    None
}

fn drops_binding(tokens: &[String], start: usize, end: usize, binding: &str) -> bool {
    let end = end.min(tokens.len());
    let mut index = start;
    while index < end {
        if tokens[index] == "drop" {
            let window_end = end.min(index + 5);
            if tokens[index..window_end]
                .iter()
                .any(|token| token == binding)
            {
                return true;
            }
        }
        if tokens[index] == "let"
            && tokens.get(index + 1).is_some_and(|token| token == "_")
            && tokens.get(index + 3).is_some_and(|token| token == binding)
        {
            return true;
        }
        index += 1;
    }
    false
}

#[test]
fn establish_holds_the_launcher_establishing_guard() {
    let production = enumerate_production_tokens();
    let Some(body) = find_fn_body(&production, "establish", "connect_sidecar") else {
        panic!("sdk/src/odbc/enumerate.rs: `fn establish` calling `connect_sidecar` not found");
    };

    let mut failures = Vec::new();
    let connect_at = sequence_index(&body, &["connect_sidecar"]);
    let guard_at = body.iter().enumerate().find_map(|(index, _)| {
        if is_guard_call(&body, index) {
            Some(index)
        } else {
            None
        }
    });
    let launch_at = body.iter().position(|token| token == "launch");
    let install_at = sequence_index(&body, &["install_probe_session"]);

    match guard_at {
        None => failures.push(
            "`establish` must hold the launcher `establishing` guard across `connect_sidecar`, \
             the handshake, and `install_probe_session`; it currently never calls \
             `launcher::establishing`, so the idle loop can stop the child during the probe \
             handshake"
                .to_string(),
        ),
        Some(guard_at) => {
            match connect_at {
                None => failures.push(
                    "`establish` must still call `connect_sidecar` after creating the \
                     establishing guard"
                        .to_string(),
                ),
                Some(connect_at) => {
                    if guard_at >= connect_at {
                        failures.push(
                            "`establish` must create the establishing guard before calling \
                             `connect_sidecar`"
                                .to_string(),
                        );
                    }
                }
            }
            if launch_at.is_none_or(|launch_at| launch_at >= guard_at) {
                failures.push(
                    "`establish` must derive the establishing guard from `plan.launch` (a \
                     `launch` reference before the `establishing` call)"
                        .to_string(),
                );
            }
            match guard_binding_let(&body, guard_at) {
                None => failures.push(
                    "`establish` must bind the establishing guard to a local variable in a \
                     `let` statement before `connect_sidecar`, so it stays alive through \
                     `install_probe_session`"
                        .to_string(),
                ),
                Some((let_at, binding)) => {
                    if binding == "_" {
                        failures.push(
                            "`establish` must bind the establishing guard to a named variable; \
                             `let _ = ...` drops the guard immediately"
                                .to_string(),
                        );
                    } else {
                        if brace_depth_at(&body, let_at) != 0 {
                            failures.push(
                                "`establish` must bind the establishing guard at function scope \
                                 (not inside a block that ends before `install_probe_session`)"
                                    .to_string(),
                            );
                        }
                        if let Some(install_at) = install_at {
                            if let_at >= install_at {
                                failures.push(
                                    "`establish` must create the establishing guard before \
                                     `install_probe_session` installs the probe channel"
                                        .to_string(),
                                );
                            } else if drops_binding(&body, let_at, install_at, &binding) {
                                failures.push(
                                    "`establish` must keep the establishing guard alive through \
                                     `install_probe_session`, not drop it early"
                                        .to_string(),
                                );
                            }
                        }
                    }
                }
            }
        }
    }

    assert!(
        failures.is_empty(),
        "establish establishing-guard contract failed:\n  - {}",
        failures.join("\n  - ")
    );
}

#[test]
fn establish_calls_connect_handshake_and_install_in_order() {
    let production = enumerate_production_tokens();
    let Some(body) = find_fn_body(&production, "establish", "connect_sidecar") else {
        panic!("sdk/src/odbc/enumerate.rs: `fn establish` calling `connect_sidecar` not found");
    };

    let mut failures = Vec::new();
    let steps = [
        (
            "connect_sidecar",
            sequence_index(&body, &["connect_sidecar"]),
        ),
        ("run_handshake", sequence_index(&body, &["run_handshake"])),
        (
            "install_probe_session",
            sequence_index(&body, &["install_probe_session"]),
        ),
    ];
    for (name, index) in steps {
        if index.is_none() {
            failures.push(format!(
                "`establish` must still call `{name}` while establishing the probe session"
            ));
        }
    }
    if let (Some(connect_at), Some(handshake_at), Some(install_at)) =
        (steps[0].1, steps[1].1, steps[2].1)
    {
        if connect_at >= handshake_at {
            failures
                .push("`establish` must call `connect_sidecar` before `run_handshake`".to_string());
        }
        if handshake_at >= install_at {
            failures.push(
                "`establish` must run `run_handshake` before `install_probe_session`".to_string(),
            );
        }
    }

    assert!(
        failures.is_empty(),
        "establish call order contract failed:\n  - {}",
        failures.join("\n  - ")
    );
}

#[test]
fn idle_loop_still_gates_stop_on_establishing() {
    let production = launcher_production_tokens();
    let Some(body) = find_fn_body(&production, "idle_loop", "establishing") else {
        panic!("sdk/src/launcher.rs: `fn idle_loop` gating on `establishing` not found");
    };

    let mut failures = Vec::new();
    let gate = body.iter().enumerate().find_map(|(index, token)| {
        if token != "establishing" {
            return None;
        }
        let next = body.get(index + 1).map(String::as_str);
        let previous = index
            .checked_sub(1)
            .and_then(|at| body.get(at))
            .map(String::as_str);
        let compared = matches!(next, Some(">" | "!=" | "==" | "<"))
            || matches!(previous, Some("<" | "!=" | "==" | ">"));
        compared.then_some(index)
    });
    if gate.is_none() {
        failures.push(
            "`idle_loop` must keep gating the idle stop on the launcher `establishing` count"
                .to_string(),
        );
    }
    if !body.iter().any(|token| token == "idle_deadline") {
        failures.push(
            "`idle_loop` must keep waiting on the `idle_deadline` before stopping".to_string(),
        );
    }

    assert!(
        failures.is_empty(),
        "idle_loop establishing-gate contract failed:\n  - {}",
        failures.join("\n  - ")
    );
}

#[test]
fn establishing_drop_still_decrements_and_rearms_the_idle_deadline() {
    let production = launcher_production_tokens();
    let Some(drop_body) = find_impl_block(&production, &["impl", "Drop", "for", "Establishing"])
    else {
        panic!("sdk/src/launcher.rs: `impl Drop for Establishing` not found");
    };
    let Some(drop_fn) = find_fn_body(&drop_body, "drop", "establishing") else {
        panic!("sdk/src/launcher.rs: `Establishing::drop` touching `establishing` not found");
    };

    let mut failures = Vec::new();
    let decrements = drop_fn.iter().any(|token| {
        matches!(
            token.as_str(),
            "saturating_sub" | "checked_sub" | "wrapping_sub"
        )
    }) || sequence_index(&drop_fn, &["-", "="]).is_some();
    if !decrements {
        failures.push(
            "`Establishing::drop` must keep decrementing the `establishing` count".to_string(),
        );
    }
    if !drop_fn.iter().any(|token| token == "idle_deadline") {
        failures.push(
            "`Establishing::drop` must keep re-arming `idle_deadline` when the last \
             establishment ends"
                .to_string(),
        );
    }
    if !drop_fn.iter().any(|token| token == "idle_timeout") {
        failures.push(
            "`Establishing::drop` must keep deriving the re-armed deadline from \
             `spec.idle_timeout`"
                .to_string(),
        );
    }
    if !drop_fn.iter().any(|token| token == "notify_all") {
        failures.push(
            "`Establishing::drop` must keep notifying the idle loop after releasing the guard"
                .to_string(),
        );
    }

    assert!(
        failures.is_empty(),
        "Establishing::drop contract failed:\n  - {}",
        failures.join("\n  - ")
    );
}
