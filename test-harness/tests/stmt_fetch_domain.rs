//! Red structural contract tests for the DP8 statement fetch-domain spec
//! (`docs/test-specs/phase-0/refactor-dp8-stmt-fetch.md`).
//!
//! These read the repository tree relative to `CARGO_MANIFEST_DIR`'s parent
//! and normalize CRLF to LF. Production scans strip Rust comments and
//! string-literal contents and remove `#[cfg(test)]` items. They fail on the
//! pre-refactor tree (there is no `sdk/src/odbc/stmt/` module, the fetch domain
//! functions still live in `sdk/src/odbc/ffi/statement/fetch.rs`, and DP8 is
//! `open`) and pass once the fetch family is moved to `sdk/src/odbc/stmt/fetch.rs`
//! with the three FFI entrypoints kept as thin adapters, the FFI file is below
//! 3,000 lines, and the DP8 status is updated. Internal helper names, the
//! typed-input struct name, and the `SqlOk` shape for multi-record errors are
//! not pinned.

#![allow(clippy::panic, clippy::too_many_lines)]

use std::path::{Path, PathBuf};

const STMT_MOD_REL: &str = "sdk/src/odbc/stmt/mod.rs";
const STMT_FETCH_REL: &str = "sdk/src/odbc/stmt/fetch.rs";
const ODBC_MOD_REL: &str = "sdk/src/odbc/mod.rs";
const FFI_FETCH_REL: &str = "sdk/src/odbc/ffi/statement/fetch.rs";
const DP8_FINDINGS_REL: &str = "docs/design-patterns/agreed-findings.md";

const FETCH_DOMAIN_FUNCTIONS: [&str; 10] = [
    "fetch_forward_only",
    "fetch_static",
    "fetch_static_remote",
    "serve_static_buffered_rows",
    "request_forward_page",
    "request_static_page",
    "absorb_forward_page",
    "write_forward_rows",
    "write_fetch_outputs",
    "fetch_no_data",
];

const FETCH_DOMAIN_TYPES: [&str; 2] = ["FetchPlan", "FetchContract"];

const FFI_FETCH_ENTRYPOINTS: [&str; 3] = ["SQLFetch", "SQLFetchScroll", "SQLExtendedFetch"];

/// `sdk/src/odbc/ffi/statement/fetch.rs` base is 3,494 lines at `21b58a97`;
/// the fetch-family move must bring it below this budget.
const FFI_FETCH_LINE_BUDGET: usize = 3_000;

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

fn defines_fn(tokens: &[String], name: &str) -> bool {
    tokens
        .windows(2)
        .any(|window| window[0].as_str() == "fn" && window[1].as_str() == name)
}

fn defines_type(tokens: &[String], name: &str) -> bool {
    tokens.windows(2).any(|window| {
        matches!(window[0].as_str(), "struct" | "enum" | "union" | "type")
            && window[1].as_str() == name
    })
}

/// True when the token stream declares `mod <name>;` (any visibility).
fn declares_mod(tokens: &[String], name: &str) -> bool {
    tokens.windows(3).any(|window| {
        window[0].as_str() == "mod" && window[1].as_str() == name && window[2].as_str() == ";"
    })
}

/// True when the token stream contains `Result<SqlOk, OdbcError>` (the token
/// stream normalizes whitespace and line breaks).
fn returns_result_sqlok_odbc_error(tokens: &[String]) -> bool {
    const PATTERN: [&str; 6] = ["Result", "<", "SqlOk", ",", "OdbcError", ">"];
    tokens.windows(PATTERN.len()).any(|window| {
        window
            .iter()
            .zip(PATTERN.iter())
            .all(|(token, expected)| token.as_str() == *expected)
    })
}

fn is_cfg_test_attr(tokens: &[String], start: usize) -> Option<usize> {
    const PATTERN: [&str; 7] = ["#", "[", "cfg", "(", "test", ")", "]"];
    let end = start.checked_add(PATTERN.len())?;
    if end > tokens.len() {
        return None;
    }
    if tokens[start..end]
        .iter()
        .zip(PATTERN.iter())
        .all(|(token, expected)| token.as_str() == *expected)
    {
        Some(end)
    } else {
        None
    }
}

fn skip_attr_tokens(tokens: &[String], start: usize) -> usize {
    let mut index = start + 1;
    if tokens.get(index).map(String::as_str) == Some("!") {
        index += 1;
    }
    if tokens.get(index).map(String::as_str) != Some("[") {
        return start + 1;
    }
    let mut depth = 0usize;
    while index < tokens.len() {
        match tokens[index].as_str() {
            "[" => depth += 1,
            "]" => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return index + 1;
                }
            }
            _ => {}
        }
        index += 1;
    }
    tokens.len()
}

fn has_test_attr(tokens: &[String]) -> bool {
    tokens.windows(4).any(|window| {
        window[0].as_str() == "#"
            && window[1].as_str() == "["
            && window[2].as_str() == "test"
            && window[3].as_str() == "]"
    })
}

/// True when the file has a `#[cfg(test)] mod <name> { ... }` block containing
/// at least one `#[test]`.
fn has_cfg_test_module_with_test(tokens: &[String]) -> bool {
    let mut index = 0;
    while index < tokens.len() {
        let Some(mut cursor) = is_cfg_test_attr(tokens, index) else {
            index += 1;
            continue;
        };
        loop {
            if tokens.get(cursor).map(String::as_str) == Some("#") {
                cursor = skip_attr_tokens(tokens, cursor);
                continue;
            }
            break;
        }
        if tokens.get(cursor).map(String::as_str) != Some("mod") {
            index += 1;
            continue;
        }
        let brace = cursor + 2;
        if tokens.get(brace).map(String::as_str) != Some("{") {
            index += 1;
            continue;
        }
        let body_start = brace + 1;
        let mut depth = 1usize;
        let mut end = body_start;
        while end < tokens.len() && depth > 0 {
            match tokens[end].as_str() {
                "{" => depth += 1,
                "}" => depth = depth.saturating_sub(1),
                _ => {}
            }
            end += 1;
        }
        let body_end = end.saturating_sub(1).min(tokens.len());
        if has_test_attr(&tokens[body_start..body_end]) {
            return true;
        }
        index = end;
    }
    false
}

fn heading_is(line: &str, prefix: &str) -> bool {
    let trimmed = line.trim_start();
    match trimmed.strip_prefix(prefix) {
        Some(rest) => rest.is_empty() || !rest.as_bytes()[0].is_ascii_alphanumeric(),
        None => false,
    }
}

fn dp8_section_lines(text: &str) -> Vec<&str> {
    let mut lines = Vec::new();
    let mut inside = false;
    for line in text.lines() {
        if !inside {
            if heading_is(line, "### DP8") {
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

#[test]
fn stmt_fetch_domain_module_exists() {
    let root = repo_root();
    let mut failures = Vec::new();

    for rel in [STMT_MOD_REL, STMT_FETCH_REL] {
        let path = root.join(rel);
        match read_normalized(&path) {
            Ok(text) => {
                if text.trim().is_empty() {
                    failures.push(format!("{rel} exists but is empty"));
                }
            }
            Err(error) => failures.push(format!("{rel} is missing: {error}")),
        }
    }

    match production_tokens(&root, ODBC_MOD_REL) {
        Ok(tokens) => {
            if !declares_mod(&tokens, "stmt") {
                failures.push(format!(
                    "{ODBC_MOD_REL} must declare `mod stmt;` (any visibility)"
                ));
            }
        }
        Err(error) => failures.push(error),
    }

    match production_tokens(&root, STMT_MOD_REL) {
        Ok(tokens) => {
            if !declares_mod(&tokens, "fetch") {
                failures.push(format!(
                    "{STMT_MOD_REL} must declare `mod fetch;` (any visibility)"
                ));
            }
        }
        Err(error) => failures.push(error),
    }

    assert!(
        failures.is_empty(),
        "statement fetch-domain module:\n{}",
        failures.join("\n")
    );
}

#[test]
fn fetch_domain_moved_out_of_ffi() {
    let root = repo_root();
    let mut failures = Vec::new();

    match production_tokens(&root, STMT_FETCH_REL) {
        Ok(tokens) => {
            for name in FETCH_DOMAIN_FUNCTIONS {
                if !defines_fn(&tokens, name) {
                    failures.push(format!("{STMT_FETCH_REL} must define `fn {name}`"));
                }
            }
            for name in FETCH_DOMAIN_TYPES {
                if !defines_type(&tokens, name) {
                    failures.push(format!("{STMT_FETCH_REL} must define the `{name}` type"));
                }
            }
            if !returns_result_sqlok_odbc_error(&tokens) {
                failures.push(format!(
                    "{STMT_FETCH_REL} must have at least one function returning \
                     `Result<SqlOk, OdbcError>`"
                ));
            }
        }
        Err(error) => failures.push(error),
    }

    match production_tokens(&root, FFI_FETCH_REL) {
        Ok(tokens) => {
            for name in FETCH_DOMAIN_FUNCTIONS {
                if defines_fn(&tokens, name) {
                    failures.push(format!(
                        "{FFI_FETCH_REL} must no longer define the fetch-domain function `{name}`"
                    ));
                }
            }
            for name in FFI_FETCH_ENTRYPOINTS {
                if !defines_fn(&tokens, name) {
                    failures.push(format!(
                        "{FFI_FETCH_REL} must keep the FFI entrypoint `fn {name}`"
                    ));
                }
            }
        }
        Err(error) => failures.push(error),
    }

    assert!(
        failures.is_empty(),
        "fetch domain move:\n{}",
        failures.join("\n")
    );
}

#[test]
fn fetch_domain_uses_fake_sidecar_seam() {
    let root = repo_root();
    let path = root.join(STMT_FETCH_REL);
    let text = match read_normalized(&path) {
        Ok(text) => text,
        Err(error) => panic!("{error}"),
    };
    let cleaned = strip_rust_comments_and_strings(&text);
    let tokens = tokenize(&cleaned);

    let has_fake_sidecar = tokens.iter().any(|token| token.starts_with("FakeSidecar"));
    assert!(
        has_fake_sidecar,
        "{STMT_FETCH_REL} must drive the fetch domain through the existing \
         `FakeSidecarClient`/`FakeSidecarConnector` seam"
    );
    assert!(
        has_cfg_test_module_with_test(&tokens),
        "{STMT_FETCH_REL} must have at least one `#[test]` inside a \
         `#[cfg(test)] mod ... {{ ... }}` block"
    );
}

#[test]
fn fetch_ffi_file_within_budget() {
    let root = repo_root();
    let path = root.join(FFI_FETCH_REL);
    let text = match read_normalized(&path) {
        Ok(text) => text,
        Err(error) => panic!("{error}"),
    };
    let lines = text.lines().count();
    assert!(
        lines < FFI_FETCH_LINE_BUDGET,
        "{FFI_FETCH_REL} has {lines} lines; it must be below \
         {FFI_FETCH_LINE_BUDGET} after moving the fetch domain out (base 3,494 at 21b58a97)"
    );
}

#[test]
fn dp8_status_updated() {
    let root = repo_root();
    let path = root.join(DP8_FINDINGS_REL);
    let text = match read_normalized(&path) {
        Ok(text) => text,
        Err(error) => panic!("{error}"),
    };
    let mut failures = Vec::new();

    let section = dp8_section_lines(&text);
    if section.is_empty() {
        failures.push(format!("{DP8_FINDINGS_REL}: no `### DP8` section found"));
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
            "{DP8_FINDINGS_REL}: the `### DP8` section has no `- **Status.**` line"
        ));
    }
    for status in &statuses {
        let lower = status.to_ascii_lowercase();
        if lower.starts_with("open") {
            failures.push(format!("DP8 status still starts with `open`: {status}"));
        }
        if !lower.contains("fixed") {
            failures.push(format!(
                "DP8 status must mention fixed/partly fixed: {status}"
            ));
        }
    }

    let dp8_rows: Vec<Vec<String>> = grok_only_findings_rows(&text)
        .into_iter()
        .filter(|cells| cells.iter().any(|cell| cell == "DP8"))
        .collect();
    if dp8_rows.is_empty() {
        failures.push(format!(
            "{DP8_FINDINGS_REL}: no Grok-only findings table row for DP8 found"
        ));
    }
    for row in &dp8_rows {
        let status = row.last().map(String::as_str).unwrap_or("");
        let lower = status.to_ascii_lowercase();
        if lower == "open" || lower.starts_with("open") {
            failures.push(format!(
                "Grok-only findings DP8 row still says `open`: {row:?}"
            ));
        }
    }

    assert!(
        failures.is_empty(),
        "DP8 status update:\n{}",
        failures.join("\n")
    );
}
