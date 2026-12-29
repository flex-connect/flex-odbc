//! Red structural contract tests for the OAuth shared-flight cancellation spec
//! (`docs/test-specs/phase-0/feat-t1-oauth-flight-cancel.md`).
//!
//! These read `sdk/src/oauth/cache.rs`, `sdk/src/oauth/discovery.rs`,
//! `sdk/src/odbc/auth/oauth_flow.rs`, and `sdk/src/odbc/connect.rs` directly.
//! The first four tests fail on the current tree and pass once the shared
//! flight waits observe the caller's cancellation predicate with a bounded
//! wait and map a cancelled waiter to `AuthError::timeout` (HY008) while the
//! leader keeps running. The remaining tests are regression pins for the
//! post-acquire connect cancel check, the existing single-flight behavior and
//! idle-flight pruning, and the discovery panic release.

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

fn is_identifier(token: &str) -> bool {
    let bytes = token.as_bytes();
    bytes.first().is_some_and(|&byte| is_ident_start(byte))
        && bytes.iter().all(|&byte| is_ident_char(byte))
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

#[derive(Clone)]
struct FnInfo {
    name: String,
    params: Vec<Vec<String>>,
    body: Vec<String>,
}

/// The index of the token that closes the `open` token at `index`.
fn matching_close(tokens: &[String], index: usize, open: &str, close: &str) -> Option<usize> {
    let mut depth = 0i32;
    let mut cursor = index;
    while cursor < tokens.len() {
        if tokens[cursor] == open {
            depth += 1;
        } else if tokens[cursor] == close {
            depth -= 1;
            if depth == 0 {
                return Some(cursor);
            }
        }
        cursor += 1;
    }
    None
}

/// Split a parameter or argument list at top-level commas.
fn split_top_level(tokens: &[String]) -> Vec<Vec<String>> {
    let mut parts = Vec::new();
    let mut current = Vec::new();
    let mut depth = 0i32;
    for (index, token) in tokens.iter().enumerate() {
        match token.as_str() {
            "(" | "[" | "{" | "<" => depth += 1,
            ")" | "]" | "}" => depth -= 1,
            ">" if index > 0 && tokens[index - 1] == "-" => {}
            ">" => depth -= 1,
            "," if depth == 0 => {
                if !current.is_empty() {
                    parts.push(std::mem::take(&mut current));
                }
                continue;
            }
            _ => {}
        }
        current.push(token.clone());
    }
    if !current.is_empty() {
        parts.push(current);
    }
    parts
}

fn collect_fns(tokens: &[String]) -> Vec<FnInfo> {
    let mut functions = Vec::new();
    let mut index = 0;
    while index + 1 < tokens.len() {
        if tokens[index] == "fn" && is_identifier(&tokens[index + 1]) {
            let name = tokens[index + 1].clone();
            let mut cursor = index + 2;
            while cursor < tokens.len()
                && tokens[cursor] != "("
                && tokens[cursor] != ";"
                && tokens[cursor] != "{"
            {
                cursor += 1;
            }
            if cursor >= tokens.len() || tokens[cursor] != "(" {
                index += 1;
                continue;
            }
            let Some(close) = matching_close(tokens, cursor, "(", ")") else {
                index += 1;
                continue;
            };
            let params = split_top_level(&tokens[cursor + 1..close]);
            let mut body_open = close + 1;
            while body_open < tokens.len() && tokens[body_open] != "{" && tokens[body_open] != ";" {
                body_open += 1;
            }
            if body_open >= tokens.len() {
                break;
            }
            if tokens[body_open] == ";" {
                index = body_open + 1;
                continue;
            }
            let Some(body_end) = matching_close(tokens, body_open, "{", "}") else {
                break;
            };
            functions.push(FnInfo {
                name,
                params,
                body: tokens[body_open + 1..body_end].to_vec(),
            });
            index = body_end + 1;
            continue;
        }
        index += 1;
    }
    functions
}

/// The function named `name` whose body contains `marker`, else the first
/// function named `name` (a same-named helper on another type may appear
/// first in the file).
fn find_fn<'a>(functions: &'a [FnInfo], name: &str, marker: &str) -> Option<&'a FnInfo> {
    functions
        .iter()
        .find(|function| function.name == name && function.body.iter().any(|token| token == marker))
        .or_else(|| functions.iter().find(|function| function.name == name))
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
    let end = matching_close(tokens, cursor, "{", "}")?;
    Some(tokens[cursor + 1..end].to_vec())
}

/// The bound name and type tokens of one parameter, if it has a `name: type`
/// binding.
fn param_binding(param: &[String]) -> Option<(String, &[String])> {
    let mut depth = 0i32;
    for (index, token) in param.iter().enumerate() {
        match token.as_str() {
            "(" | "[" | "{" | "<" => depth += 1,
            ")" | "]" | "}" => depth -= 1,
            ">" if index > 0 && param[index - 1] == "-" => {}
            ">" => depth -= 1,
            ":" if depth == 0 => {
                if index == 0 {
                    return None;
                }
                let name = param[index - 1].clone();
                if !is_identifier(&name) || name == "self" {
                    return None;
                }
                return Some((name, &param[index + 1..]));
            }
            _ => {}
        }
    }
    None
}

/// Whether a parameter carries a caller cancellation predicate: a cancel-named
/// parameter, a type whose name mentions cancel, or a `Fn..() -> bool` type.
fn is_cancel_param(name: &str, type_tokens: &[String]) -> bool {
    let lower = name.to_ascii_lowercase();
    if lower.contains("cancel") || lower.contains("predicate") {
        return true;
    }
    if type_tokens
        .iter()
        .any(|token| token.to_ascii_lowercase().contains("cancel"))
    {
        return true;
    }
    let callable = type_tokens
        .iter()
        .any(|token| matches!(token.as_str(), "Fn" | "FnMut" | "FnOnce"));
    let boolean = type_tokens.iter().any(|token| token == "bool");
    callable && boolean
}

fn cancel_param_names(function: &FnInfo) -> Vec<String> {
    function
        .params
        .iter()
        .filter_map(|param| {
            let (name, type_tokens) = param_binding(param)?;
            is_cancel_param(&name, type_tokens).then_some(name)
        })
        .collect()
}

/// Local names bound by `let <name> = |...| ...;` closures that mention a
/// cancel predicate and are not the token-exchange refresh closure.
fn let_bound_cancel_predicates(body: &[String]) -> Vec<String> {
    let mut names = Vec::new();
    let mut index = 0;
    while index + 3 < body.len() {
        if body[index] == "let" {
            let mut name_at = index + 1;
            if body.get(name_at).is_some_and(|token| token == "mut") {
                name_at += 1;
            }
            if let Some(name) = body.get(name_at)
                && is_identifier(name)
                && body.get(name_at + 1).is_some_and(|token| token == "=")
            {
                let mut depth = 0i32;
                let mut cursor = name_at + 2;
                let mut rhs = Vec::new();
                while cursor < body.len() {
                    match body[cursor].as_str() {
                        "(" | "[" | "{" => depth += 1,
                        ")" | "]" | "}" => depth -= 1,
                        ";" if depth <= 0 => break,
                        _ => {}
                    }
                    rhs.push(body[cursor].clone());
                    cursor += 1;
                }
                let starts_like_closure = rhs.iter().take(3).any(|token| token == "|");
                let mentions_cancel = rhs
                    .iter()
                    .any(|token| token.to_ascii_lowercase().contains("cancel"));
                let looks_like_refresh_exchange = rhs
                    .iter()
                    .any(|token| token == "exchange" || token == "refresh_request");
                if starts_like_closure && mentions_cancel && !looks_like_refresh_exchange {
                    names.push(name.clone());
                }
                index = cursor;
                continue;
            }
        }
        index += 1;
    }
    names
}

fn args_pass_cancel_predicate(args: &[String], function: &FnInfo) -> bool {
    let cancel_names = cancel_param_names(function);
    let let_names = let_bound_cancel_predicates(&function.body);
    args.iter().any(|token| {
        token.to_ascii_lowercase().contains("cancel")
            || cancel_names.iter().any(|name| name == token)
            || let_names.iter().any(|name| name == token)
    })
}

/// The argument tokens of the first call to the exact identifier `callee`.
fn call_args(body: &[String], callee: &str) -> Option<Vec<String>> {
    let mut index = 0;
    while index + 1 < body.len() {
        if body[index] == callee && body[index + 1] == "(" {
            let end = matching_close(body, index + 1, "(", ")")?;
            return Some(body[index + 2..end].to_vec());
        }
        index += 1;
    }
    None
}

/// The argument tokens of every call whose callee identifier satisfies
/// `matches_callee`.
fn call_args_where<F: Fn(&str) -> bool>(body: &[String], matches_callee: F) -> Vec<Vec<String>> {
    let mut calls = Vec::new();
    let mut index = 0;
    while index + 1 < body.len() {
        if matches_callee(&body[index])
            && body[index + 1] == "("
            && let Some(end) = matching_close(body, index + 1, "(", ")")
        {
            calls.push(body[index + 2..end].to_vec());
            index = end + 1;
            continue;
        }
        index += 1;
    }
    calls
}

fn has_bounded_wait(body: &[String]) -> bool {
    body.iter().any(|token| {
        matches!(
            token.as_str(),
            "try_lock" | "try_lock_recover" | "wait_timeout" | "wait_timeout_recover"
        )
    })
}

fn has_condvar_timeout_wait(body: &[String]) -> bool {
    body.iter()
        .any(|token| matches!(token.as_str(), "wait_timeout" | "wait_timeout_recover"))
}

fn has_loop(body: &[String]) -> bool {
    body.iter()
        .any(|token| matches!(token.as_str(), "loop" | "while"))
}

fn has_timeout_error(body: &[String]) -> bool {
    sequence_index(body, &["AuthError", ":", ":", "timeout"]).is_some()
}

fn calls_named(body: &[String], name: &str) -> bool {
    body.windows(2)
        .any(|window| window[0] == name && window[1] == "(")
}

fn wait_path_satisfied(function: &FnInfo, condvar_only: bool) -> bool {
    let wait = if condvar_only {
        has_condvar_timeout_wait(&function.body)
    } else {
        has_bounded_wait(&function.body)
    };
    let names = cancel_param_names(function);
    names.iter().any(|name| {
        wait && has_loop(&function.body)
            && has_timeout_error(&function.body)
            && function.body.iter().any(|token| token == name)
    })
}

fn token_present(tokens: &[String], name: &str) -> bool {
    tokens.iter().any(|token| token == name)
}

#[test]
fn token_cache_acquire_accepts_cancel_predicate_and_waits_bounded() {
    let production = production_tokens(&tokens_for("sdk/src/oauth/cache.rs"));
    let functions = collect_fns(&production);
    let Some(acquire) = find_fn(&functions, "acquire", "reusable") else {
        panic!("sdk/src/oauth/cache.rs: `fn acquire` not found");
    };

    let mut failures = Vec::new();
    let cancel_names = cancel_param_names(acquire);
    if cancel_names.is_empty() {
        failures.push(
            "`TokenCache::acquire` must accept the caller's cancellation predicate parameter \
             (for example `cancel: impl Fn() -> bool` or `cancel: Option<&dyn Fn() -> bool>`) so \
             a waiter blocked on the shared flight can observe SQLCancelHandle"
                .to_string(),
        );
    } else {
        for name in &cancel_names {
            if !acquire.body.iter().any(|token| token == name) {
                failures.push(format!(
                    "`TokenCache::acquire` must check its cancellation predicate `{name}` while \
                     waiting for the shared flight"
                ));
            }
        }
        let direct = wait_path_satisfied(acquire, false);
        let via_helper = functions
            .iter()
            .filter(|function| wait_path_satisfied(function, false))
            .any(|helper| calls_named(&acquire.body, &helper.name));
        if !direct && !via_helper {
            failures.push(
                "`TokenCache::acquire` must wait for the shared flight with a bounded wait (a \
                 `try_lock` loop or `wait_timeout`/`wait_timeout_recover`) that checks the \
                 cancellation predicate and returns `AuthError::timeout` (HY008), leaving the \
                 leader running"
                    .to_string(),
            );
        }
    }

    assert!(
        failures.is_empty(),
        "TokenCache::acquire cancellation contract failed:\n  - {}",
        failures.join("\n  - ")
    );
}

#[test]
fn token_cache_refresh_rejected_accepts_cancel_predicate_and_waits_bounded() {
    let production = production_tokens(&tokens_for("sdk/src/oauth/cache.rs"));
    let functions = collect_fns(&production);
    let Some(refresh_rejected) = find_fn(&functions, "refresh_rejected", "rejected") else {
        panic!("sdk/src/oauth/cache.rs: `fn refresh_rejected` not found");
    };

    let mut failures = Vec::new();
    let cancel_names = cancel_param_names(refresh_rejected);
    if cancel_names.is_empty() {
        failures.push(
            "`TokenCache::refresh_rejected` must accept the caller's cancellation predicate \
             parameter so a waiter blocked on the shared refresh flight can observe a cancel"
                .to_string(),
        );
    } else {
        for name in &cancel_names {
            if !refresh_rejected.body.iter().any(|token| token == name) {
                failures.push(format!(
                    "`TokenCache::refresh_rejected` must check its cancellation predicate \
                     `{name}` while waiting for the shared flight"
                ));
            }
        }
        let direct = wait_path_satisfied(refresh_rejected, false);
        let via_helper = functions
            .iter()
            .filter(|function| wait_path_satisfied(function, false))
            .any(|helper| calls_named(&refresh_rejected.body, &helper.name));
        if !direct && !via_helper {
            failures.push(
                "`TokenCache::refresh_rejected` must wait for the shared flight with a bounded \
                 wait (a `try_lock` loop or `wait_timeout`/`wait_timeout_recover`) that checks \
                 the cancellation predicate and returns `AuthError::timeout` (HY008), leaving the \
                 leader running"
                    .to_string(),
            );
        }
    }

    assert!(
        failures.is_empty(),
        "TokenCache::refresh_rejected cancellation contract failed:\n  - {}",
        failures.join("\n  - ")
    );
}

#[test]
fn discovery_cache_follower_wait_is_cancellable() {
    let production = production_tokens(&tokens_for("sdk/src/oauth/discovery.rs"));
    let functions = collect_fns(&production);
    let Some(acquire) = find_fn(&functions, "acquire", "store") else {
        panic!("sdk/src/oauth/discovery.rs: `fn acquire` not found");
    };

    let mut failures = Vec::new();
    let cancel_names = cancel_param_names(acquire);
    if cancel_names.is_empty() {
        failures.push(
            "`DiscoveryCache::acquire` must accept the caller's cancellation predicate parameter \
             so a follower waiting on the shared discovery flight can observe a cancel"
                .to_string(),
        );
    } else {
        for name in &cancel_names {
            if !acquire.body.iter().any(|token| token == name) {
                failures.push(format!(
                    "`DiscoveryCache::acquire` must check its cancellation predicate `{name}` in \
                     the follower wait loop"
                ));
            }
        }
        let direct = wait_path_satisfied(acquire, true);
        let via_helper = functions
            .iter()
            .filter(|function| wait_path_satisfied(function, true))
            .any(|helper| calls_named(&acquire.body, &helper.name));
        if !direct && !via_helper {
            failures.push(
                "`DiscoveryCache::acquire` must wait on the flight condition variable with \
                 `wait_timeout_recover`/`wait_timeout` in a loop that checks the cancellation \
                 predicate and returns `AuthError::timeout` (HY008), leaving the leader's fetch \
                 running"
                    .to_string(),
            );
        }
        if acquire.body.iter().any(|token| token == "wait_recover") {
            failures.push(
                "`DiscoveryCache::acquire` must not block the follower on an unbounded \
                 `wait_recover`; the wait must be bounded and re-check the cancellation predicate"
                    .to_string(),
            );
        }
    }

    assert!(
        failures.is_empty(),
        "DiscoveryCache::acquire follower-cancel contract failed:\n  - {}",
        failures.join("\n  - ")
    );
}

#[test]
fn oauth_flow_threads_cancel_predicate_into_discovery_and_token_acquire() {
    let production = production_tokens(&tokens_for("sdk/src/odbc/auth/oauth_flow.rs"));
    let functions = collect_fns(&production);
    let Some(resolve) = find_fn(&functions, "resolve_endpoints", "discover") else {
        panic!("sdk/src/odbc/auth/oauth_flow.rs: `fn resolve_endpoints` not found");
    };
    let Some(acquire) = find_fn(&functions, "acquire_oauth2", "resolve_endpoints") else {
        panic!("sdk/src/odbc/auth/oauth_flow.rs: `fn acquire_oauth2` not found");
    };

    let mut failures = Vec::new();

    let resolve_cancel_names = cancel_param_names(resolve);
    if resolve_cancel_names.is_empty() {
        failures.push(
            "`resolve_endpoints` must accept the caller's cancellation predicate so discovery \
             can return HY008 while a follower waits on another connection's fetch"
                .to_string(),
        );
    } else {
        let discovery_calls = call_args_where(&resolve.body, |callee| {
            callee.to_ascii_lowercase().contains("discover")
        });
        if discovery_calls.is_empty() {
            failures.push(
                "`resolve_endpoints` must still call discovery (`discover`/`discover_with_cache`)"
                    .to_string(),
            );
        } else if !discovery_calls
            .iter()
            .any(|args| args_pass_cancel_predicate(args, resolve))
        {
            failures.push(
                "`resolve_endpoints` must pass the cancellation predicate into discovery so the \
                 follower wait can be cancelled"
                    .to_string(),
            );
        }
    }

    match call_args(&acquire.body, "resolve_endpoints") {
        None => failures.push("`acquire_oauth2` must still call `resolve_endpoints`".to_string()),
        Some(args) => {
            if !args_pass_cancel_predicate(&args, acquire) {
                failures.push(
                    "`acquire_oauth2` must pass the caller's cancellation predicate into \
                     `resolve_endpoints` (discovery)"
                        .to_string(),
                );
            }
        }
    }

    match call_args(&acquire.body, "acquire") {
        None => failures.push("`acquire_oauth2` must still call `cache.acquire`".to_string()),
        Some(args) => {
            if !args_pass_cancel_predicate(&args, acquire) {
                failures.push(
                    "`acquire_oauth2` must pass the caller's cancellation predicate into \
                     `cache.acquire` so a waiter on the shared token flight returns HY008"
                        .to_string(),
                );
            }
        }
    }

    assert!(
        failures.is_empty(),
        "oauth_flow acquisition cancellation-plumbing contract failed:\n  - {}",
        failures.join("\n  - ")
    );
}

#[test]
fn oauth_flow_threads_cancel_predicate_into_refresh_rejected() {
    let production = production_tokens(&tokens_for("sdk/src/odbc/auth/oauth_flow.rs"));
    let functions = collect_fns(&production);
    let Some(refresh) = find_fn(&functions, "refresh_oauth2", "refresh_rejected") else {
        panic!("sdk/src/odbc/auth/oauth_flow.rs: `fn refresh_oauth2` not found");
    };

    let mut failures = Vec::new();
    match call_args(&refresh.body, "refresh_rejected") {
        None => failures
            .push("`refresh_oauth2` must still call `TokenCache::refresh_rejected`".to_string()),
        Some(args) => {
            if !args_pass_cancel_predicate(&args, refresh) {
                failures.push(
                    "`refresh_oauth2` must pass the caller's cancellation predicate (the \
                     context's host-work cancel check) into `refresh_rejected` so a waiter on \
                     the shared refresh flight returns HY008"
                        .to_string(),
                );
            }
        }
    }

    assert!(
        failures.is_empty(),
        "oauth_flow refresh cancellation-plumbing contract failed:\n  - {}",
        failures.join("\n  - ")
    );
}

#[test]
fn connect_keeps_post_acquire_cancel_check() {
    let production = production_tokens(&tokens_for("sdk/src/odbc/connect.rs"));
    let functions = collect_fns(&production);
    let Some(connect) = find_fn(&functions, "connect_forwarded_inner_result", "send_connect")
    else {
        panic!("sdk/src/odbc/connect.rs: `fn connect_forwarded_inner_result` not found");
    };

    let mut failures = Vec::new();
    let check_at = sequence_index(&connect.body, &["cancel", ".", "is_cancelled", "("]);
    let send_at = sequence_index(&connect.body, &["send_connect"]);
    match check_at {
        None => failures.push(
            "`connect_forwarded_inner_result` must keep its post-acquire `cancel.is_cancelled()` \
             check so a cancel that wins the host-side acquisition sends no `connect` request"
                .to_string(),
        ),
        Some(check_at) => {
            if !connect.body[..check_at].iter().any(|token| token == "if") {
                failures.push(
                    "`connect_forwarded_inner_result` must keep the post-acquire cancel check as \
                     a conditional that returns HY008"
                        .to_string(),
                );
            }
            match send_at {
                None => failures.push(
                    "`connect_forwarded_inner_result` must still call `send_connect`".to_string(),
                ),
                Some(send_at) if check_at >= send_at => failures.push(
                    "`connect_forwarded_inner_result` must check `cancel.is_cancelled()` after \
                     building the auth material and before `send_connect`"
                        .to_string(),
                ),
                Some(_) => {}
            }
        }
    }
    if !token_present(&connect.body, "connect_cancel") {
        failures.push(
            "`connect_forwarded_inner_result` must keep reading the DBC's `connect_cancel` \
             window that the post-acquire check observes"
                .to_string(),
        );
    }

    assert!(
        failures.is_empty(),
        "connect post-acquire cancel-check contract failed:\n  - {}",
        failures.join("\n  - ")
    );
}

#[test]
fn token_cache_single_flight_and_prune_behavior_stays_pinned() {
    let full = tokens_for("sdk/src/oauth/cache.rs");
    let functions = collect_fns(&production_tokens(&full));
    let Some(acquire) = find_fn(&functions, "acquire", "reusable") else {
        panic!("sdk/src/oauth/cache.rs: `fn acquire` not found");
    };
    let Some(refresh_rejected) = find_fn(&functions, "refresh_rejected", "rejected") else {
        panic!("sdk/src/oauth/cache.rs: `fn refresh_rejected` not found");
    };
    let Some(flight) = find_fn(&functions, "flight", "retain") else {
        panic!("sdk/src/oauth/cache.rs: `fn flight` not found");
    };

    let mut failures = Vec::new();
    for (what, body) in [
        ("acquire", &acquire.body),
        ("refresh_rejected", &refresh_rejected.body),
    ] {
        for callee in ["flight", "reusable"] {
            if !calls_named(body, callee) {
                failures.push(format!(
                    "`TokenCache::{what}` must keep sharing the per-key `{callee}` gate"
                ));
            }
        }
        if !calls_named(body, "refresh") {
            failures.push(format!(
                "`TokenCache::{what}` must keep refreshing through the per-key flight"
            ));
        }
    }
    if !calls_named(&acquire.body, "fresh") {
        failures.push(
            "`TokenCache::acquire` must keep acquiring fresh through the per-key flight"
                .to_string(),
        );
    }
    if !flight.body.iter().any(|token| token == "retain")
        || !flight.body.iter().any(|token| token == "strong_count")
    {
        failures.push(
            "`TokenCache::flight` must keep pruning idle flights (`retain` on `strong_count`)"
                .to_string(),
        );
    }
    for test in [
        "concurrent_connects_with_one_key_share_one_acquisition",
        "token_cache_flights_are_pruned_when_idle",
        "token_cache_keeps_an_active_flight",
    ] {
        if !token_present(&full, test) {
            failures.push(format!(
                "existing single-flight/prune test `{test}` must stay green"
            ));
        }
    }

    assert!(
        failures.is_empty(),
        "token cache single-flight regression contract failed:\n  - {}",
        failures.join("\n  - ")
    );
}

#[test]
fn discovery_single_flight_and_panic_release_stay_pinned() {
    let full = tokens_for("sdk/src/oauth/discovery.rs");
    let production = production_tokens(&full);
    let functions = collect_fns(&production);
    let Some(acquire) = find_fn(&functions, "acquire", "store") else {
        panic!("sdk/src/oauth/discovery.rs: `fn acquire` not found");
    };
    let Some(guard_impl) = find_impl_block(&production, &["impl", "Drop", "for", "LeaderGuard"])
    else {
        panic!("sdk/src/oauth/discovery.rs: `impl Drop for LeaderGuard` not found");
    };
    let guard_functions = collect_fns(&guard_impl);
    let Some(drop_fn) = find_fn(&guard_functions, "drop", "published") else {
        panic!("sdk/src/oauth/discovery.rs: `LeaderGuard::drop` not found");
    };

    let mut failures = Vec::new();
    if !calls_named(&acquire.body, "store") {
        failures
            .push("`DiscoveryCache::acquire` must keep storing a leader fetch result".to_string());
    }
    if !calls_named(&acquire.body, "notify_all") || !token_present(&acquire.body, "published") {
        failures.push(
            "`DiscoveryCache::acquire` must keep publishing the leader result and waking waiters"
                .to_string(),
        );
    }
    if !token_present(&acquire.body, "leader") {
        failures.push(
            "`DiscoveryCache::acquire` must keep the leader/follower split for one shared fetch"
                .to_string(),
        );
    }
    if !calls_named(&drop_fn.body, "notify_all")
        || !calls_named(&drop_fn.body, "remove")
        || sequence_index(&drop_fn.body, &["AuthError", ":", ":", "protocol"]).is_none()
    {
        failures.push(
            "`LeaderGuard::drop` must keep publishing a protocol error, notifying waiters, and \
             removing the flight when the leader panics"
                .to_string(),
        );
    }
    for test in [
        "discovery_refetch_is_single_flight_per_issuer",
        "discovery_leader_panic_releases_the_flight",
    ] {
        if !token_present(&full, test) {
            failures.push(format!(
                "existing discovery single-flight/panic test `{test}` must stay green"
            ));
        }
    }

    assert!(
        failures.is_empty(),
        "discovery single-flight regression contract failed:\n  - {}",
        failures.join("\n  - ")
    );
}
