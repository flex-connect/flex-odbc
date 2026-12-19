//! Red contract tests for the SQLSTATE enum and diagnostic helpers spec
//! (`docs/test-specs/phase-11/sqlstate-diag.md`).
//!
//! These read the repository tree directly. They fail on the pre-refactor tree
//! and pass once the coder adds `enum SqlState`/`StateCode`, changes
//! `DiagSink::set`/`push` to take `impl Into<StateCode>`, adds the `DiagSink`
//! constructors and `truncated()`, renames `narrow` to `saturate_to_smallint`,
//! keeps only `handle_operation`, and adds `StatusReply` and `map_reply`.

#![allow(clippy::too_many_lines)]

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// The 61 distinct SQLSTATE codes used in non-test host code under `sdk/src`.
const HOST_SQLSTATES: [&str; 61] = [
    "01000", "01002", "01004", "01S01", "01S02", "01S06", "01S07", "07005", "07006", "07009",
    "07S01", "08001", "08002", "08003", "08S01", "21S02", "22001", "22002", "22003", "22007",
    "22008", "22015", "22018", "24000", "28000", "34000", "3C000", "HY000", "HY003", "HY004",
    "HY007", "HY008", "HY009", "HY010", "HY011", "HY012", "HY016", "HY017", "HY019", "HY020",
    "HY021", "HY024", "HY090", "HY091", "HY092", "HY095", "HY096", "HY097", "HY104", "HY105",
    "HY106", "HY107", "HY109", "HY110", "HY111", "HYC00", "HYT00", "HYT01", "IM001", "IM002",
    "IM008",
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

/// Strip Rust comments (and, when `strip_strings` is true, string-literal
/// contents), preserving newlines.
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

fn skip_string_literal(bytes: &[u8], index: usize) -> usize {
    let mut cursor = index + 1;
    while cursor < bytes.len() {
        if bytes[cursor] == b'\\' {
            cursor += 2;
        } else if bytes[cursor] == b'"' {
            return cursor + 1;
        } else {
            cursor += 1;
        }
    }
    bytes.len()
}

fn skip_raw_string(bytes: &[u8], content_start: usize, hash_count: usize) -> usize {
    let mut cursor = content_start;
    while cursor < bytes.len() {
        if bytes[cursor] == b'"' {
            let mut hashes = 0usize;
            while cursor + 1 + hashes < bytes.len() && bytes[cursor + 1 + hashes] == b'#' {
                hashes += 1;
            }
            if hashes >= hash_count {
                return cursor + 1 + hash_count;
            }
        }
        cursor += 1;
    }
    bytes.len()
}

fn skip_item_preserving_strings(text: &str, start: usize) -> usize {
    let bytes = text.as_bytes();
    let mut index = start;
    let mut paren = 0usize;
    let mut bracket = 0usize;
    let mut brace = 0usize;
    while index < bytes.len() {
        if let Some((content_start, hash_count)) = raw_string_start(bytes, index) {
            index = skip_raw_string(bytes, content_start, hash_count);
            continue;
        }
        if let Some(end) = char_literal_end(bytes, index) {
            index = end;
            continue;
        }
        if bytes[index] == b'"' {
            index = skip_string_literal(bytes, index);
            continue;
        }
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
                        if let Some((content_start, hash_count)) = raw_string_start(bytes, index) {
                            index = skip_raw_string(bytes, content_start, hash_count);
                            continue;
                        }
                        if let Some(end) = char_literal_end(bytes, index) {
                            index = end;
                            continue;
                        }
                        if bytes[index] == b'"' {
                            index = skip_string_literal(bytes, index);
                            continue;
                        }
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

/// Remove `#[cfg(test)]` attributes and the items they annotate from
/// comment-stripped source, preserving string literals. Field-level
/// `#[cfg(test)]` attributes are dropped while the field stays.
fn strip_test_code_preserving_strings(cleaned: &str) -> String {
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
            index = skip_item_preserving_strings(cleaned, cursor);
            continue;
        }
        let ch = cleaned[index..].chars().next().unwrap_or('\0');
        out.push(ch);
        index += ch.len_utf8();
    }
    out
}

fn read_non_test_with_strings(path: &Path) -> Result<String, String> {
    let text = read_normalized(path)?;
    let no_comments = strip_rust(&text, false);
    Ok(strip_test_code_preserving_strings(&no_comments))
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
        } else if bytes[index].is_ascii_digit() {
            let start = index;
            while index < bytes.len() && bytes[index].is_ascii_digit() {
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

fn collect_non_test_files() -> Result<Vec<(PathBuf, Vec<String>)>, String> {
    let mut paths = Vec::new();
    collect_rs_files_recursive(&repo_root().join("sdk").join("src"), &mut paths)?;
    let mut out = Vec::new();
    for path in paths {
        let text = read_non_test_with_strings(&path)?;
        let tokens = tokenize_with_strings(&text);
        out.push((path, tokens));
    }
    Ok(out)
}

fn matching_close(tokens: &[String], open_index: usize, open: &str, close: &str) -> Option<usize> {
    let mut depth = 0usize;
    let mut index = open_index;
    while index < tokens.len() {
        if tokens[index] == open {
            depth += 1;
        } else if tokens[index] == close {
            depth -= 1;
            if depth == 0 {
                return Some(index);
            }
        }
        index += 1;
    }
    None
}

fn unescape_rust_string(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            match chars.next() {
                Some('n') => out.push('\n'),
                Some('r') => out.push('\r'),
                Some('t') => out.push('\t'),
                Some('"') => out.push('"'),
                Some('\\') => out.push('\\'),
                Some(other) => {
                    out.push('\\');
                    out.push(other);
                }
                None => out.push('\\'),
            }
        } else {
            out.push(ch);
        }
    }
    out
}

fn string_literal_contents(tokens: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    for token in tokens {
        if token.len() >= 2 && token.starts_with('"') && token.ends_with('"') {
            let inner = &token[1..token.len() - 1];
            out.push(unescape_rust_string(inner));
        }
    }
    out
}

fn is_sqlstate_like(text: &str) -> bool {
    text.len() == 5
        && text
            .bytes()
            .all(|byte| byte.is_ascii_uppercase() || byte.is_ascii_digit())
}

fn find_enum_body(tokens: &[String], name: &str) -> Option<Vec<String>> {
    let mut i = 0;
    while i + 1 < tokens.len() {
        if tokens[i] == "enum" && tokens[i + 1] == name {
            let mut j = i + 2;
            while j < tokens.len() && tokens[j] != "{" && tokens[j] != ";" {
                j += 1;
            }
            if j < tokens.len() && tokens[j] == "{" {
                let close = matching_close(tokens, j, "{", "}")?;
                return Some(tokens[j + 1..close].to_vec());
            }
        }
        i += 1;
    }
    None
}

fn inherent_impl_bodies(tokens: &[String], type_name: &str) -> Vec<Vec<String>> {
    let mut bodies = Vec::new();
    let mut i = 0;
    while i < tokens.len() {
        if tokens[i] == "impl" {
            let mut j = i + 1;
            if j < tokens.len()
                && tokens[j] == "<"
                && let Some(close) = matching_close(tokens, j, "<", ">")
            {
                j = close + 1;
            }
            if j < tokens.len() && tokens[j] == type_name {
                let mut k = j + 1;
                if k < tokens.len()
                    && tokens[k] == "<"
                    && let Some(close) = matching_close(tokens, k, "<", ">")
                {
                    k = close + 1;
                }
                while k < tokens.len() && tokens[k] != "{" && tokens[k] != ";" {
                    k += 1;
                }
                if k < tokens.len()
                    && tokens[k] == "{"
                    && let Some(close) = matching_close(tokens, k, "{", "}")
                {
                    bodies.push(tokens[k + 1..close].to_vec());
                    i = close + 1;
                    continue;
                }
            }
        }
        i += 1;
    }
    bodies
}

fn trait_body(tokens: &[String], trait_name: &str) -> Option<Vec<String>> {
    let mut i = 0;
    while i + 1 < tokens.len() {
        if tokens[i] == "trait" && tokens[i + 1] == trait_name {
            let mut j = i + 2;
            while j < tokens.len() && tokens[j] != "{" && tokens[j] != ";" {
                j += 1;
            }
            if j < tokens.len() && tokens[j] == "{" {
                let close = matching_close(tokens, j, "{", "}")?;
                return Some(tokens[j + 1..close].to_vec());
            }
        }
        i += 1;
    }
    None
}

#[derive(Debug, Clone)]
struct FnSig {
    name: String,
    generics: Vec<String>,
    params: Vec<String>,
    ret: Vec<String>,
}

fn parse_fn_at(tokens: &[String], fn_index: usize) -> Option<FnSig> {
    if tokens.get(fn_index).map(String::as_str) != Some("fn") {
        return None;
    }
    let name = tokens.get(fn_index + 1)?.clone();
    let mut j = fn_index + 2;
    let mut generics = Vec::new();
    if j < tokens.len() && tokens[j] == "<" {
        let close = matching_close(tokens, j, "<", ">")?;
        generics = tokens[j + 1..close].to_vec();
        j = close + 1;
    }
    if j >= tokens.len() || tokens[j] != "(" {
        return None;
    }
    let close = matching_close(tokens, j, "(", ")")?;
    let params = tokens[j + 1..close].to_vec();
    j = close + 1;
    let mut ret = Vec::new();
    if j + 1 < tokens.len() && tokens[j] == "-" && tokens[j + 1] == ">" {
        j += 2;
        while j < tokens.len() && !matches!(tokens[j].as_str(), "{" | ";" | "where") {
            ret.push(tokens[j].clone());
            j += 1;
        }
    }
    Some(FnSig {
        name,
        generics,
        params,
        ret,
    })
}

fn fn_signatures_in_body(body: &[String]) -> Vec<FnSig> {
    let mut sigs = Vec::new();
    let mut depth = 0usize;
    let mut i = 0;
    while i < body.len() {
        match body[i].as_str() {
            "{" => depth += 1,
            "}" => depth = depth.saturating_sub(1),
            "fn" if depth == 0 => {
                if let Some(sig) = parse_fn_at(body, i) {
                    sigs.push(sig);
                }
            }
            _ => {}
        }
        i += 1;
    }
    sigs
}

fn find_method(impl_bodies: &[Vec<String>], name: &str) -> Option<FnSig> {
    for body in impl_bodies {
        for sig in fn_signatures_in_body(body) {
            if sig.name == name {
                return Some(sig);
            }
        }
    }
    None
}

fn method_body_in_impl(impl_bodies: &[Vec<String>], name: &str) -> Option<Vec<String>> {
    for body in impl_bodies {
        let mut depth = 0usize;
        let mut i = 0;
        while i < body.len() {
            match body[i].as_str() {
                "{" => depth += 1,
                "}" => depth = depth.saturating_sub(1),
                "fn" if depth == 0 && body.get(i + 1).map(String::as_str) == Some(name) => {
                    let mut j = i + 2;
                    if j < body.len()
                        && body[j] == "<"
                        && let Some(close) = matching_close(body, j, "<", ">")
                    {
                        j = close + 1;
                    }
                    if j < body.len()
                        && body[j] == "("
                        && let Some(close) = matching_close(body, j, "(", ")")
                    {
                        j = close + 1;
                    }
                    while j < body.len() && body[j] != "{" && body[j] != ";" {
                        j += 1;
                    }
                    if j < body.len() && body[j] == "{" {
                        let close = matching_close(body, j, "{", "}")?;
                        return Some(body[j + 1..close].to_vec());
                    }
                }
                _ => {}
            }
            i += 1;
        }
    }
    None
}

fn find_free_fn(tokens: &[String], name: &str) -> Option<FnSig> {
    let mut i = 0;
    while i + 1 < tokens.len() {
        if tokens[i] == "fn"
            && tokens[i + 1] == name
            && let Some(sig) = parse_fn_at(tokens, i)
        {
            return Some(sig);
        }
        i += 1;
    }
    None
}

fn has_type_definition(tokens: &[String], name: &str) -> bool {
    tokens
        .windows(2)
        .any(|window| matches!(window[0].as_str(), "struct" | "enum" | "type") && window[1] == name)
}

fn has_trait_impl(tokens: &[String], trait_name: &str, type_name: &str) -> bool {
    let mut i = 0;
    while i < tokens.len() {
        if tokens[i] == "impl" {
            let mut j = i + 1;
            if j < tokens.len()
                && tokens[j] == "<"
                && let Some(close) = matching_close(tokens, j, "<", ">")
            {
                j = close + 1;
            }
            if j < tokens.len() && tokens[j] == trait_name {
                j += 1;
                if j < tokens.len() && tokens[j] == "for" {
                    j += 1;
                    let mut last_ident = None;
                    while j < tokens.len() && tokens[j] != "{" && tokens[j] != "where" {
                        if is_ident_start(tokens[j].as_bytes()[0]) {
                            last_ident = Some(tokens[j].clone());
                        }
                        j += 1;
                    }
                    if last_ident.as_deref() == Some(type_name) {
                        return true;
                    }
                }
            }
        }
        i += 1;
    }
    false
}

fn count_identifier(tokens: &[String], name: &str) -> usize {
    tokens.iter().filter(|token| token.as_str() == name).count()
}

fn count_call_sites(tokens: &[String], name: &str) -> usize {
    let mut count = 0;
    for i in 0..tokens.len().saturating_sub(1) {
        if tokens[i] == name && tokens[i + 1] == "(" {
            if i > 0 && tokens[i - 1] == "fn" {
                continue;
            }
            count += 1;
        }
    }
    count
}

fn total_call_sites(files: &[(PathBuf, Vec<String>)], name: &str) -> usize {
    files
        .iter()
        .map(|(_, tokens)| count_call_sites(tokens, name))
        .sum()
}

fn contains_impl_into_state_code(tokens: &[String]) -> bool {
    let mut i = 0;
    while i + 3 < tokens.len() {
        if tokens[i] == "impl"
            && tokens[i + 1] == "Into"
            && tokens[i + 2] == "<"
            && let Some(close) = matching_close(tokens, i + 2, "<", ">")
            && tokens[i + 3..close].last().map(String::as_str) == Some("StateCode")
        {
            return true;
        }
        i += 1;
    }
    false
}

#[test]
fn sqlstate_enum_covers_every_host_code() {
    let files = collect_non_test_files().expect("read sdk/src");
    let mut enum_found = false;
    let mut as_str_codes = BTreeSet::new();
    let mut state_code_defined = false;
    let mut set_sig = None;
    let mut push_sig = None;

    for (_path, tokens) in &files {
        if find_enum_body(tokens, "SqlState").is_some() {
            enum_found = true;
            let impls = inherent_impl_bodies(tokens, "SqlState");
            if let Some(body) = method_body_in_impl(&impls, "as_str") {
                for literal in string_literal_contents(&body) {
                    if is_sqlstate_like(&literal) {
                        as_str_codes.insert(literal);
                    }
                }
            }
        }
        if has_type_definition(tokens, "StateCode") {
            state_code_defined = true;
        }
        let diag_impls = inherent_impl_bodies(tokens, "DiagSink");
        if set_sig.is_none() {
            set_sig = find_method(&diag_impls, "set");
        }
        if push_sig.is_none() {
            push_sig = find_method(&diag_impls, "push");
        }
    }

    assert!(enum_found, "enum SqlState is not defined under sdk/src");
    assert!(state_code_defined, "StateCode is not defined under sdk/src");
    for code in HOST_SQLSTATES {
        assert!(
            as_str_codes.contains(code),
            "SqlState::as_str does not cover host SQLSTATE {code}; found {as_str_codes:?}"
        );
    }
    let set_sig = set_sig.expect("DiagSink::set is not defined");
    assert!(
        contains_impl_into_state_code(&set_sig.params),
        "DiagSink::set must take impl Into<StateCode>; params: {:?}",
        set_sig.params
    );
    let push_sig = push_sig.expect("DiagSink::push is not defined");
    assert!(
        contains_impl_into_state_code(&push_sig.params),
        "DiagSink::push must take impl Into<StateCode>; params: {:?}",
        push_sig.params
    );
}

#[test]
fn diag_sink_constructors_and_truncated_replace_messages() {
    let files = collect_non_test_files().expect("read sdk/src");
    let mut diag_methods = BTreeSet::new();
    let mut all_tokens = Vec::new();
    let mut statement_tokens = None;
    let mut handle_operation_sig = None;

    for (path, tokens) in &files {
        let diag_impls = inherent_impl_bodies(tokens, "DiagSink");
        for body in &diag_impls {
            for sig in fn_signatures_in_body(body) {
                diag_methods.insert(sig.name);
            }
        }
        all_tokens.extend(tokens.iter().cloned());
        if path
            .to_string_lossy()
            .replace('\\', "/")
            .contains("sdk/src/odbc/ffi/statement/")
        {
            statement_tokens
                .get_or_insert_with(Vec::new)
                .extend(tokens.iter().cloned());
        }
        if handle_operation_sig.is_none() {
            handle_operation_sig = find_free_fn(tokens, "handle_operation");
        }
    }

    for method in [
        "invalid_length",
        "open_cursor",
        "unexpected_reply",
        "transport",
        "truncated",
    ] {
        assert!(
            diag_methods.contains(method),
            "DiagSink::{method} is not defined; found {diag_methods:?}"
        );
        assert!(
            total_call_sites(&files, method) >= 1,
            "DiagSink::{method} is not called in non-test code"
        );
    }

    let mut literals = Vec::new();
    for (_path, tokens) in &files {
        literals.extend(string_literal_contents(tokens));
    }
    let exact_count = |needle: &str| {
        literals
            .iter()
            .filter(|text| text.as_str() == needle)
            .count()
    };
    let contains_count =
        |needle: &str| literals.iter().filter(|text| text.contains(needle)).count();

    assert!(
        exact_count("Invalid string or buffer length") <= 2,
        "the invalid-length message is still duplicated ({} exact occurrences)",
        exact_count("Invalid string or buffer length")
    );
    assert!(
        contains_count("Invalid string or buffer length") <= 10,
        "the invalid-length message prefix is still duplicated ({} occurrences)",
        contains_count("Invalid string or buffer length")
    );
    assert!(
        exact_count("Sidecar communication failed") <= 2,
        "the transport message is still duplicated ({} exact occurrences)",
        exact_count("Sidecar communication failed")
    );
    assert!(
        contains_count("Sidecar communication failed") <= 10,
        "the transport message prefix is still duplicated ({} occurrences)",
        contains_count("Sidecar communication failed")
    );
    assert!(
        contains_count("returned an unexpected response") <= 4,
        "the unexpected-response message is still duplicated ({} occurrences)",
        contains_count("returned an unexpected response")
    );
    assert!(
        exact_count("String data, right truncated") <= 2,
        "the truncation message is still duplicated ({} exact occurrences)",
        exact_count("String data, right truncated")
    );
    assert!(
        contains_count("String data, right truncated") <= 5,
        "the truncation message prefix is still duplicated ({} occurrences)",
        contains_count("String data, right truncated")
    );
    assert!(
        exact_count("Invalid cursor state: the statement has an open cursor") <= 1,
        "the open-cursor message is still duplicated"
    );

    let statement_tokens = statement_tokens.expect("sdk/src/odbc/ffi/statement/ not found");
    assert!(
        find_free_fn(&statement_tokens, "saturate_to_smallint").is_some(),
        "ffi/statement/ does not define fn saturate_to_smallint"
    );
    assert!(
        find_free_fn(&statement_tokens, "narrow").is_none(),
        "ffi/statement/ still defines fn narrow"
    );
    assert!(
        count_call_sites(&statement_tokens, "saturate_to_smallint") >= 1,
        "saturate_to_smallint is not called in ffi/statement/"
    );

    let handle_operation_sig = handle_operation_sig.expect("fn handle_operation is not defined");
    assert!(
        handle_operation_sig
            .params
            .windows(2)
            .any(|window| window[0] == "&" && window[1] == "OperationResponse"),
        "handle_operation must take &OperationResponse; params: {:?}",
        handle_operation_sig.params
    );
    assert!(
        count_identifier(&all_tokens, "handle_operation_ref") == 0,
        "handle_operation_ref is still present in non-test code"
    );
}

#[test]
fn status_reply_trait_and_map_reply_replace_old_helpers() {
    let files = collect_non_test_files().expect("read sdk/src");
    let mut trait_body_tokens = None;
    let mut operation_impl = false;
    let mut attribute_impl = false;
    let mut map_reply_sig = None;
    let mut all_tokens = Vec::new();

    for (_path, tokens) in &files {
        if trait_body_tokens.is_none() {
            trait_body_tokens = trait_body(tokens, "StatusReply");
        }
        if has_trait_impl(tokens, "StatusReply", "OperationResponse") {
            operation_impl = true;
        }
        if has_trait_impl(tokens, "StatusReply", "AttributeResponse") {
            attribute_impl = true;
        }
        if map_reply_sig.is_none() {
            map_reply_sig = find_free_fn(tokens, "map_reply");
        }
        all_tokens.extend(tokens.iter().cloned());
    }

    let trait_body_tokens = trait_body_tokens.expect("trait StatusReply is not defined");
    for item in ["status", "success", "sql_state", "message", "diagnostics"] {
        assert!(
            trait_body_tokens
                .windows(2)
                .any(|window| window[0] == "fn" && window[1] == item),
            "trait StatusReply does not declare fn {item}"
        );
    }
    assert!(
        trait_body_tokens
            .windows(2)
            .any(|window| window[0] == "const" && window[1] == "REJECTED"),
        "trait StatusReply does not declare const REJECTED"
    );
    assert!(
        operation_impl,
        "impl StatusReply for OperationResponse is missing"
    );
    assert!(
        attribute_impl,
        "impl StatusReply for AttributeResponse is missing"
    );

    let map_reply_sig = map_reply_sig.expect("fn map_reply is not defined");
    assert!(
        map_reply_sig
            .generics
            .windows(3)
            .any(|window| window[0] == "R" && window[1] == ":" && window[2] == "StatusReply"),
        "map_reply must be generic over R: StatusReply; generics: {:?}",
        map_reply_sig.generics
    );
    assert!(
        map_reply_sig.params.iter().any(|token| token == "DiagSink"),
        "map_reply must take a DiagSink; params: {:?}",
        map_reply_sig.params
    );
    assert!(
        map_reply_sig.params.iter().any(|token| token == "R"),
        "map_reply must take an R; params: {:?}",
        map_reply_sig.params
    );
    assert!(
        map_reply_sig.ret.iter().any(|token| token == "SQLRETURN"),
        "map_reply must return SQLRETURN; ret: {:?}",
        map_reply_sig.ret
    );
    assert!(
        total_call_sites(&files, "map_reply") >= 1,
        "map_reply is not called in non-test code"
    );

    for old in [
        "handle_operation_ref",
        "operation_error",
        "handle_attribute_reply",
        "attribute_error",
        "attribute_status",
    ] {
        assert!(
            count_identifier(&all_tokens, old) == 0,
            "{old} is still present in non-test code"
        );
    }
}

#[test]
fn existing_sqlstate_behavior_unchanged_and_old_helpers_gone() {
    let files = collect_non_test_files().expect("read sdk/src");
    let mut as_str_codes = BTreeSet::new();
    let mut enum_found = false;
    let mut all_tokens = Vec::new();
    let mut set_found = false;
    let mut push_found = false;

    for (_path, tokens) in &files {
        if find_enum_body(tokens, "SqlState").is_some() {
            enum_found = true;
            let impls = inherent_impl_bodies(tokens, "SqlState");
            if let Some(body) = method_body_in_impl(&impls, "as_str") {
                for literal in string_literal_contents(&body) {
                    if is_sqlstate_like(&literal) {
                        as_str_codes.insert(literal);
                    }
                }
            }
        }
        let diag_impls = inherent_impl_bodies(tokens, "DiagSink");
        if find_method(&diag_impls, "set").is_some() {
            set_found = true;
        }
        if find_method(&diag_impls, "push").is_some() {
            push_found = true;
        }
        all_tokens.extend(tokens.iter().cloned());
    }

    assert!(enum_found, "enum SqlState is not defined under sdk/src");
    for code in HOST_SQLSTATES {
        assert!(
            as_str_codes.contains(code),
            "SqlState::as_str does not return {code}; found {as_str_codes:?}"
        );
    }
    assert!(set_found, "DiagSink::set is not defined");
    assert!(push_found, "DiagSink::push is not defined");

    for old in [
        "handle_operation_ref",
        "operation_error",
        "handle_attribute_reply",
        "attribute_error",
        "attribute_status",
    ] {
        assert!(
            count_identifier(&all_tokens, old) == 0,
            "{old} is still present in non-test code"
        );
    }
    for (path, tokens) in &files {
        if path
            .to_string_lossy()
            .replace('\\', "/")
            .contains("sdk/src/odbc/ffi/statement/")
        {
            assert!(
                find_free_fn(tokens, "narrow").is_none(),
                "ffi/statement/ still defines fn narrow"
            );
        }
    }
}
