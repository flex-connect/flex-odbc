//! Red structural contract tests for the mock report append-race spec
//! (`docs/test-specs/phase-0/refactor-t8-mock-report-race.md`).
//!
//! These read `test-harness/src/bin/mock_sidecar/mod.rs` directly. They fail on
//! the current tree and pass once `report_line`/`record_connection_string`
//! serialize their report-file append through a process-global lock (or a
//! single writer thread) and `bench_entry` releases the `BENCH_CACHE` lock
//! before calling `report_line`.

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

/// Index of a lock acquisition (`.lock(`, or an `RwLock` `.read(`/`.write(`) in
/// `tokens`.
fn lock_acquire_index(tokens: &[String]) -> Option<usize> {
    tokens.windows(3).position(|window| {
        window[0] == "."
            && matches!(window[1].as_str(), "lock" | "read" | "write")
            && window[2] == "("
    })
}

/// Index of a file-append construct (`OpenOptions` or `writeln!`).
fn append_index(tokens: &[String]) -> Option<usize> {
    tokens
        .iter()
        .position(|token| token == "writeln" || token == "OpenOptions")
}

/// Calls in `body` that resolve to a function defined in the same file,
/// returning `(call token index, function body)`. Method calls and `Type::f(`
/// associated calls are ignored.
fn call_sites(body: &[String], all_tokens: &[String]) -> Vec<(usize, Vec<String>)> {
    let mut sites = Vec::new();
    for index in 0..body.len().saturating_sub(1) {
        if body[index + 1] != "(" {
            continue;
        }
        if index > 0 && (body[index - 1] == "." || body[index - 1] == ":") {
            continue;
        }
        let name = body[index].as_str();
        if !is_ident_start(name.as_bytes().first().copied().unwrap_or(0))
            || CALL_KEYWORDS.contains(&name)
        {
            continue;
        }
        if let Some(callee) = find_fn_body(all_tokens, name) {
            sites.push((index, callee));
        }
    }
    sites
}

fn body_has_any_lock(tokens: &[String], all_tokens: &[String], depth: usize) -> bool {
    if lock_acquire_index(tokens).is_some() {
        return true;
    }
    if depth == 0 {
        return false;
    }
    call_sites(tokens, all_tokens)
        .into_iter()
        .any(|(_, callee)| body_has_any_lock(&callee, all_tokens, depth - 1))
}

fn body_has_any_append(tokens: &[String], all_tokens: &[String], depth: usize) -> bool {
    if append_index(tokens).is_some() {
        return true;
    }
    if depth == 0 {
        return false;
    }
    call_sites(tokens, all_tokens)
        .into_iter()
        .any(|(_, callee)| body_has_any_append(&callee, all_tokens, depth - 1))
}

/// True when the append in `tokens` (or in a same-file helper it calls) runs
/// while a lock guard acquired earlier is alive.
fn body_is_serialized(tokens: &[String], all_tokens: &[String], depth: usize) -> bool {
    let direct_lock = lock_acquire_index(tokens);
    if let Some(append_at) = append_index(tokens) {
        if direct_lock.is_some_and(|lock_at| lock_at < append_at) {
            return true;
        }
        if depth == 0 {
            return false;
        }
        return call_sites(tokens, all_tokens)
            .into_iter()
            .any(|(call_at, callee)| {
                call_at < append_at && body_has_any_lock(&callee, all_tokens, depth - 1)
            });
    }
    if depth == 0 {
        return false;
    }
    call_sites(tokens, all_tokens)
        .into_iter()
        .any(|(call_at, callee)| {
            body_has_any_append(&callee, all_tokens, depth - 1)
                && (direct_lock.is_some_and(|lock_at| lock_at < call_at)
                    || body_is_serialized(&callee, all_tokens, depth - 1))
        })
}

/// Names of file-scope (`static`) items whose declaration mentions `Mutex` or
/// `RwLock`.
fn static_lock_names(tokens: &[String]) -> Vec<String> {
    let mut names = Vec::new();
    let mut index = 0;
    while index + 2 < tokens.len() {
        if tokens[index] != "static" {
            index += 1;
            continue;
        }
        let mut cursor = index + 1;
        if tokens.get(cursor).map(String::as_str) == Some("mut") {
            cursor += 1;
        }
        if cursor >= tokens.len() {
            break;
        }
        let name = tokens[cursor].clone();
        let mut end = cursor + 1;
        let mut has_sync = false;
        while end < tokens.len() && tokens[end] != ";" {
            if tokens[end] == "Mutex" || tokens[end] == "RwLock" {
                has_sync = true;
            }
            end += 1;
        }
        if has_sync && is_ident_start(name.as_bytes().first().copied().unwrap_or(0)) {
            names.push(name);
        }
        index = end + 1;
    }
    names
}

fn collect_reachable_tokens(
    tokens: &[String],
    all_tokens: &[String],
    depth: usize,
    out: &mut Vec<String>,
) {
    out.extend(tokens.iter().cloned());
    if depth == 0 {
        return;
    }
    for (_, callee) in call_sites(tokens, all_tokens) {
        collect_reachable_tokens(&callee, all_tokens, depth - 1, out);
    }
}

fn has_static_lock_reference(reachable: &[String], all_tokens: &[String]) -> bool {
    let names = static_lock_names(all_tokens);
    names
        .iter()
        .any(|name| reachable.iter().any(|token| token == name))
}

fn has_writer_thread_channel(reachable: &[String], all_tokens: &[String]) -> bool {
    let sends = reachable
        .windows(3)
        .any(|window| window[0] == "." && window[1] == "send" && window[2] == "(");
    let spawns = all_tokens.iter().any(|token| token == "spawn");
    let channels = all_tokens
        .iter()
        .any(|token| token == "channel" || token == "mpsc" || token == "Sender");
    sends && spawns && channels
}

fn brace_depths(tokens: &[String]) -> Vec<usize> {
    let mut depths = Vec::with_capacity(tokens.len());
    let mut depth = 0usize;
    for token in tokens {
        depths.push(depth);
        if token == "{" {
            depth += 1;
        } else if token == "}" {
            depth = depth.saturating_sub(1);
        }
    }
    depths
}

/// The local variable bound to the result of the `.lock(` at `lock_at`, with
/// its token index, when the lock result is stored in a `let` binding.
fn guard_binding(tokens: &[String], lock_at: usize) -> Option<(usize, String)> {
    let start = tokens[..lock_at]
        .iter()
        .rposition(|token| token == ";" || token == "{" || token == "}")
        .map_or(0, |index| index + 1);
    let let_offset = tokens[start..=lock_at]
        .iter()
        .position(|token| token == "let")?;
    let mut cursor = start + let_offset + 1;
    if tokens.get(cursor).map(String::as_str) == Some("mut") {
        cursor += 1;
    }
    let name = tokens.get(cursor)?.clone();
    if !is_ident_start(name.as_bytes().first().copied().unwrap_or(0)) {
        return None;
    }
    let end = tokens[lock_at..]
        .iter()
        .position(|token| token == ";")
        .map_or(tokens.len(), |offset| lock_at + offset);
    let has_assign = tokens
        .get(cursor + 1..end)
        .is_some_and(|slice| slice.iter().any(|token| token == "="));
    if has_assign {
        Some((cursor, name))
    } else {
        None
    }
}

#[test]
fn report_and_record_appends_are_serialized() {
    let root = repo_root();
    let path = root.join("test-harness/src/bin/mock_sidecar/mod.rs");
    let text = match read_normalized(&path) {
        Ok(text) => text,
        Err(error) => panic!("{error}"),
    };
    let cleaned = strip_rust_comments_and_strings(&text);
    let tokens = tokenize(&cleaned);

    let mut failures = Vec::new();
    for name in ["report_line", "record_connection_string"] {
        let Some(body) = find_fn_body(&tokens, name) else {
            failures.push(format!("`fn {name}` not found in mock_sidecar/mod.rs"));
            continue;
        };
        if !body_has_any_append(&body, &tokens, 4) {
            failures.push(format!(
                "`{name}` must keep appending its line via `OpenOptions`/`writeln!`"
            ));
        }
        if !body_is_serialized(&body, &tokens, 4) {
            failures.push(format!(
                "`{name}` must serialize its report-file append: acquire a lock before \
                 opening/writing the file (or send to a single writer thread)"
            ));
        }
        let mut reachable = Vec::new();
        collect_reachable_tokens(&body, &tokens, 4, &mut reachable);
        if !has_static_lock_reference(&reachable, &tokens)
            && !has_writer_thread_channel(&reachable, &tokens)
        {
            failures.push(format!(
                "`{name}` must use a process-global report lock (a `static` Mutex/RwLock \
                 reachable from the append path) or a single writer thread, not a per-call lock"
            ));
        }
    }

    assert!(
        failures.is_empty(),
        "mock report append contract failed:\n  - {}",
        failures.join("\n  - ")
    );
}

#[test]
fn bench_entry_releases_cache_lock_before_report_line() {
    let root = repo_root();
    let path = root.join("test-harness/src/bin/mock_sidecar/handlers/reply.rs");
    let text = match read_normalized(&path) {
        Ok(text) => text,
        Err(error) => panic!("{error}"),
    };
    let cleaned = strip_rust_comments_and_strings(&text);
    let tokens = tokenize(&cleaned);

    let Some(body) = find_fn_body(&tokens, "bench_entry") else {
        panic!("test-harness/src/bin/mock_sidecar/handlers/reply.rs: `fn bench_entry` not found");
    };

    let mut failures = Vec::new();
    if !body.iter().any(|token| token == "BENCH_CACHE") {
        failures.push("`bench_entry` must keep using the `BENCH_CACHE` process cache".to_string());
    }
    if !body.iter().any(|token| token == "build_bench_entry") {
        failures.push(
            "`bench_entry` must keep building a cache miss through `build_bench_entry`".to_string(),
        );
    }

    let lock_at = body
        .windows(3)
        .position(|window| window[0] == "." && window[1] == "lock" && window[2] == "(");
    let report_at = body
        .windows(2)
        .position(|window| window[0] == "report_line" && window[1] == "(");

    match (lock_at, report_at) {
        (None, _) => {
            failures.push("`bench_entry` must keep locking `BENCH_CACHE`".to_string());
        }
        (_, None) => {
            failures
                .push("`bench_entry` must keep calling `report_line` on a cache miss".to_string());
        }
        (Some(lock_at), Some(report_at)) => match guard_binding(&body, lock_at) {
            None => failures.push(
                "`bench_entry` must hold the `BENCH_CACHE` lock in a local guard that can be \
                 released before `report_line`"
                    .to_string(),
            ),
            Some((guard_at, guard)) => {
                if report_at < guard_at {
                    failures.push(
                        "`bench_entry` must call `report_line` after acquiring the cache entry \
                         under the lock"
                            .to_string(),
                    );
                } else {
                    let explicit_drop = body[guard_at..report_at].windows(4).any(|window| {
                        window[0] == "drop"
                            && window[1] == "("
                            && window[2].as_str() == guard.as_str()
                            && window[3] == ")"
                    });
                    let depths = brace_depths(&body);
                    let guard_depth = depths[guard_at];
                    let scoped_out =
                        body[guard_at..report_at]
                            .iter()
                            .enumerate()
                            .any(|(offset, token)| {
                                token == "}" && depths[guard_at + offset] == guard_depth
                            });
                    if !explicit_drop && !scoped_out {
                        failures.push(format!(
                            "`bench_entry` must release the `BENCH_CACHE` lock (guard `{guard}`) \
                             before calling `report_line` (explicit `drop({guard})` or end of the \
                             guard's block)"
                        ));
                    }
                }
            }
        },
    }

    assert!(
        failures.is_empty(),
        "bench_entry lock-drop contract failed:\n  - {}",
        failures.join("\n  - ")
    );
}

/// Every mock report append goes through the locked helpers in
/// `mock_sidecar/mod.rs`. A handler that reads `MOCK_SIDECAR_REPORT` or opens
/// the report file itself bypasses `REPORT_LOCK` and can interleave its chunks
/// with another line (TST018-cancel-during-exec-direct-timeout).
#[test]
fn mock_handler_report_appends_use_the_shared_report_helpers() {
    let root = repo_root();
    let handlers = root.join("test-harness/src/bin/mock_sidecar/handlers");
    let entries = match std::fs::read_dir(&handlers) {
        Ok(entries) => entries,
        Err(error) => panic!("read {}: {error}", handlers.display()),
    };
    let mut failures = Vec::new();
    for entry in entries {
        let path = entry.expect("handler directory entry").path();
        if path.extension().and_then(|extension| extension.to_str()) != Some("rs") {
            continue;
        }
        let text = match read_normalized(&path) {
            Ok(text) => text,
            Err(error) => {
                failures.push(error);
                continue;
            }
        };
        for (index, line) in text.lines().enumerate() {
            let code = line.split("//").next().unwrap_or("");
            if code.contains("MOCK_SIDECAR_REPORT") || code.contains("OpenOptions") {
                failures.push(format!(
                    "{}:{}: report-file access must live in the locked mod.rs helper, not a handler",
                    path.display(),
                    index + 1
                ));
            }
        }
    }
    assert!(
        failures.is_empty(),
        "mock handler report-append contract failed:\n  - {}",
        failures.join("\n  - ")
    );
}
