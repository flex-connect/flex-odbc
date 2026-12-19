//! Red contract tests for the catalog-call-template spec
//! (`docs/test-specs/phase-11/catalog-call-template.md`).
//!
//! These read the repository tree directly. They fail on the pre-refactor tree
//! and pass once the coder adds the `CatalogCall` trait and `run_catalog`
//! runner, folds the ten catalog entry points and `get_type_info` onto the
//! template, folds the ten `*Filters::request` methods, and replaces the
//! repeated FFI preamble ladders with `StmtCtx::resolve`/`DbcCtx::resolve` and
//! `finish()`.

#![allow(clippy::too_many_lines)]

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// The ten sidecar-backed catalog entry points folded onto `run_catalog`.
const CATALOG_ENTRY_POINTS: [&str; 10] = [
    "tables",
    "columns",
    "primary_keys",
    "statistics",
    "special_columns",
    "foreign_keys",
    "procedures",
    "table_privileges",
    "column_privileges",
    "procedure_columns",
];

/// The ten filter structs whose inherent `request` methods are folded.
const FILTER_STRUCTS: [&str; 10] = [
    "TableFilters",
    "ColumnFilters",
    "PrimaryKeyFilters",
    "StatisticsFilters",
    "SpecialColumnFilters",
    "ProceduresFilters",
    "ProcedureColumnFilters",
    "TablePrivilegeFilters",
    "ColumnPrivilegeFilters",
    "ForeignKeyFilters",
];

/// The wire request types the folded `CatalogCall::body` impls must still build.
const PROTO_REQUEST_TYPES: [&str; 10] = [
    "GetTablesRequest",
    "GetColumnsRequest",
    "GetPrimaryKeysRequest",
    "GetStatisticsRequest",
    "GetSpecialColumnsRequest",
    "GetForeignKeysRequest",
    "GetProceduresRequest",
    "GetTablePrivilegesRequest",
    "GetColumnPrivilegesRequest",
    "GetProcedureColumnsRequest",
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

fn strip_rust_comments_and_strings(source: &str) -> String {
    strip_rust(source, true)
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

fn read_non_test_cleaned(path: &Path) -> Result<String, String> {
    let text = read_normalized(path)?;
    let cleaned = strip_rust_comments_and_strings(&text);
    Ok(strip_test_code(&cleaned))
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
        } else if bytes[index].is_ascii_digit() {
            let start = index;
            while index < bytes.len() && bytes[index].is_ascii_digit() {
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

fn contains_identifier(text: &str, name: &str) -> bool {
    let bytes = text.as_bytes();
    for (offset, _) in text.match_indices(name) {
        let before_ok = offset == 0 || !is_ident_char(bytes[offset - 1]);
        let after = offset + name.len();
        let after_ok = after >= bytes.len() || !is_ident_char(bytes[after]);
        if before_ok && after_ok {
            return true;
        }
    }
    false
}

fn contains_identifier_tokens(tokens: &[String], name: &str) -> bool {
    tokens.iter().any(|token| token == name)
}

fn contains_call(tokens: &[String], name: &str) -> bool {
    tokens
        .windows(2)
        .any(|window| window[0] == name && window[1] == "(")
}

fn contains_resolve_with_question_mark(tokens: &[String], type_name: &str) -> bool {
    let mut i = 0;
    while i + 4 < tokens.len() {
        if tokens[i] == type_name
            && tokens[i + 1] == ":"
            && tokens[i + 2] == ":"
            && tokens[i + 3] == "resolve"
            && tokens[i + 4] == "("
            && let Some(close) = matching_close(tokens, i + 4, "(", ")")
            && tokens.get(close + 1).map(String::as_str) == Some("?")
        {
            return true;
        }
        i += 1;
    }
    false
}

fn count_token_sequence(tokens: &[String], pattern: &[&str]) -> usize {
    if pattern.is_empty() || tokens.len() < pattern.len() {
        return 0;
    }
    let mut count = 0;
    let mut i = 0;
    while i + pattern.len() <= tokens.len() {
        if pattern
            .iter()
            .enumerate()
            .all(|(offset, expected)| tokens[i + offset] == *expected)
        {
            count += 1;
            i += pattern.len();
        } else {
            i += 1;
        }
    }
    count
}

fn contains_token_sequence(tokens: &[String], pattern: &[&str]) -> bool {
    count_token_sequence(tokens, pattern) > 0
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

fn has_struct_definition(tokens: &[String], name: &str) -> bool {
    let mut i = 0;
    while i + 1 < tokens.len() {
        if tokens[i] == "struct" && tokens[i + 1] == name {
            let mut j = i + 2;
            if j < tokens.len() && tokens[j] == "<" {
                let mut depth = 1usize;
                j += 1;
                while j < tokens.len() && depth > 0 {
                    if tokens[j] == "<" {
                        depth += 1;
                    } else if tokens[j] == ">" {
                        depth -= 1;
                    }
                    j += 1;
                }
            }
            if j < tokens.len() && tokens[j] == "where" {
                while j < tokens.len() && tokens[j] != "{" && tokens[j] != ";" {
                    j += 1;
                }
            }
            if j < tokens.len() && matches!(tokens[j].as_str(), "{" | "(" | ";") {
                return true;
            }
        }
        i += 1;
    }
    false
}

#[derive(Debug, Clone)]
struct FnSig {
    params: Vec<String>,
    ret: Option<String>,
}

fn parse_param_types(tokens: &[String]) -> Vec<String> {
    let mut params = Vec::new();
    let mut i = 0;
    while i < tokens.len() {
        let start = i;
        let mut angle = 0usize;
        let mut paren = 0usize;
        let mut bracket = 0usize;
        let mut brace = 0usize;
        while i < tokens.len() {
            let token = tokens[i].as_str();
            match token {
                "<" => angle += 1,
                ">" => {
                    if i > 0 && tokens[i - 1] == "-" {
                    } else {
                        angle = angle.saturating_sub(1);
                    }
                }
                "(" => paren += 1,
                ")" => paren = paren.saturating_sub(1),
                "[" => bracket += 1,
                "]" => bracket = bracket.saturating_sub(1),
                "{" => brace += 1,
                "}" => brace = brace.saturating_sub(1),
                "," if angle == 0 && paren == 0 && bracket == 0 && brace == 0 => break,
                _ => {}
            }
            i += 1;
        }
        let param = &tokens[start..i];
        if !param.is_empty() {
            let mut colon = None;
            let mut angle = 0usize;
            let mut paren = 0usize;
            let mut bracket = 0usize;
            let mut brace = 0usize;
            let mut k = 0;
            while k < param.len() {
                let token = param[k].as_str();
                match token {
                    "<" => angle += 1,
                    ">" => angle = angle.saturating_sub(1),
                    "(" => paren += 1,
                    ")" => paren = paren.saturating_sub(1),
                    "[" => bracket += 1,
                    "]" => bracket = bracket.saturating_sub(1),
                    "{" => brace += 1,
                    "}" => brace = brace.saturating_sub(1),
                    ":" if angle == 0 && paren == 0 && bracket == 0 && brace == 0 => {
                        if k + 1 < param.len() && param[k + 1] == ":" {
                            k += 2;
                            continue;
                        }
                        colon = Some(k);
                        break;
                    }
                    _ => {}
                }
                k += 1;
            }
            if let Some(colon) = colon {
                let ty = param[colon + 1..].join("");
                if !ty.is_empty() {
                    params.push(ty);
                }
            }
        }
        if i < tokens.len() && tokens[i] == "," {
            i += 1;
        }
    }
    params
}

fn parse_fn_signatures_tokens(tokens: &[String]) -> BTreeMap<String, FnSig> {
    let mut sigs = BTreeMap::new();
    let mut i = 0;
    while i + 1 < tokens.len() {
        if tokens[i] != "fn" {
            i += 1;
            continue;
        }
        let name = tokens[i + 1].clone();
        if !is_ident_start(name.as_bytes()[0]) {
            i += 1;
            continue;
        }
        let mut j = i + 2;
        if j < tokens.len() && tokens[j] == "<" {
            let mut depth = 1usize;
            j += 1;
            while j < tokens.len() && depth > 0 {
                if tokens[j] == "<" {
                    depth += 1;
                } else if tokens[j] == ">" {
                    depth -= 1;
                }
                j += 1;
            }
        }
        if j >= tokens.len() || tokens[j] != "(" {
            i += 1;
            continue;
        }
        let close = match matching_close(tokens, j, "(", ")") {
            Some(close) => close,
            None => {
                i += 1;
                continue;
            }
        };
        let params = parse_param_types(&tokens[j + 1..close]);
        let mut k = close + 1;
        let mut ret = None;
        if k + 1 < tokens.len() && tokens[k] == "-" && tokens[k + 1] == ">" {
            k += 2;
            let start = k;
            let mut angle = 0usize;
            let mut paren = 0usize;
            let mut bracket = 0usize;
            let mut brace = 0usize;
            while k < tokens.len() {
                let token = tokens[k].as_str();
                match token {
                    "<" => angle += 1,
                    ">" => {
                        if k > 0 && tokens[k - 1] == "-" {
                        } else {
                            angle = angle.saturating_sub(1);
                        }
                    }
                    "(" => paren += 1,
                    ")" => paren = paren.saturating_sub(1),
                    "[" => bracket += 1,
                    "]" => bracket = bracket.saturating_sub(1),
                    "{" => {
                        if angle == 0 && paren == 0 && bracket == 0 && brace == 0 {
                            break;
                        }
                        brace += 1;
                    }
                    "}" => brace = brace.saturating_sub(1),
                    ";" if angle == 0 && paren == 0 && bracket == 0 && brace == 0 => break,
                    "where" if angle == 0 && paren == 0 && bracket == 0 && brace == 0 => break,
                    _ => {}
                }
                k += 1;
            }
            if start < k {
                ret = Some(tokens[start..k].join(""));
            }
        }
        sigs.insert(name, FnSig { params, ret });
        i = close + 1;
    }
    sigs
}

fn impl_blocks(tokens: &[String]) -> Vec<(Vec<String>, Vec<String>)> {
    let mut blocks = Vec::new();
    let mut i = 0;
    while i < tokens.len() {
        if tokens[i] != "impl" {
            i += 1;
            continue;
        }
        let mut j = i + 1;
        let mut angle = 0usize;
        let mut paren = 0usize;
        let mut bracket = 0usize;
        let mut brace_index = None;
        while j < tokens.len() {
            let token = tokens[j].as_str();
            match token {
                "<" => angle += 1,
                ">" => angle = angle.saturating_sub(1),
                "(" => paren += 1,
                ")" => paren = paren.saturating_sub(1),
                "[" => bracket += 1,
                "]" => bracket = bracket.saturating_sub(1),
                "{" if angle == 0 && paren == 0 && bracket == 0 => {
                    brace_index = Some(j);
                    break;
                }
                ";" if angle == 0 && paren == 0 && bracket == 0 => break,
                _ => {}
            }
            j += 1;
        }
        let Some(brace_index) = brace_index else {
            i += 1;
            continue;
        };
        let Some(end) = matching_close(tokens, brace_index, "{", "}") else {
            i += 1;
            continue;
        };
        blocks.push((
            tokens[i + 1..brace_index].to_vec(),
            tokens[brace_index + 1..end].to_vec(),
        ));
        i = end + 1;
    }
    blocks
}

fn inherent_impl_bodies(tokens: &[String], type_name: &str) -> Vec<Vec<String>> {
    impl_blocks(tokens)
        .into_iter()
        .filter(|(header, _)| {
            header.iter().any(|token| token == type_name)
                && !header.iter().any(|token| token == "for")
                && !header.windows(2).any(|w| w[0] == "-" && w[1] == ">")
        })
        .map(|(_, body)| body)
        .collect()
}

fn impl_blocks_for_trait(tokens: &[String], trait_name: &str) -> Vec<Vec<String>> {
    impl_blocks(tokens)
        .into_iter()
        .filter(|(header, _)| {
            header.iter().any(|token| token == trait_name)
                && header.iter().any(|token| token == "for")
        })
        .map(|(_, body)| body)
        .collect()
}

fn fn_bodies_in_tokens(tokens: &[String]) -> Vec<(String, Vec<String>)> {
    let mut out = Vec::new();
    let mut i = 0;
    while i + 1 < tokens.len() {
        if tokens[i] != "fn" {
            i += 1;
            continue;
        }
        let name = tokens[i + 1].clone();
        if !is_ident_start(name.as_bytes()[0]) {
            i += 1;
            continue;
        }
        let mut j = i + 2;
        let mut paren = 0usize;
        let mut bracket = 0usize;
        let mut angle = 0usize;
        let mut brace_index = None;
        while j < tokens.len() {
            let token = tokens[j].as_str();
            match token {
                "(" => paren += 1,
                ")" => paren = paren.saturating_sub(1),
                "[" => bracket += 1,
                "]" => bracket = bracket.saturating_sub(1),
                "<" => angle += 1,
                ">" => angle = angle.saturating_sub(1),
                "{" if paren == 0 && bracket == 0 && angle == 0 => {
                    brace_index = Some(j);
                    break;
                }
                ";" if paren == 0 && bracket == 0 && angle == 0 => break,
                _ => {}
            }
            j += 1;
        }
        let Some(brace_index) = brace_index else {
            i += 1;
            continue;
        };
        let Some(end) = matching_close(tokens, brace_index, "{", "}") else {
            i += 1;
            continue;
        };
        out.push((name, tokens[brace_index + 1..end].to_vec()));
        i = end + 1;
    }
    out
}

fn methods_in_impls(files: &[PathBuf], type_name: &str) -> BTreeMap<String, FnSig> {
    let mut sigs = BTreeMap::new();
    for file in files {
        let Ok(cleaned) = read_non_test_cleaned(file) else {
            continue;
        };
        let tokens = tokenize(&cleaned);
        for body in inherent_impl_bodies(&tokens, type_name) {
            for (name, sig) in parse_fn_signatures_tokens(&body) {
                sigs.insert(name, sig);
            }
        }
    }
    sigs
}

fn find_struct_file(dir: &Path, name: &str) -> Option<PathBuf> {
    let mut files = Vec::new();
    collect_rs_files_recursive(dir, &mut files).ok()?;
    for file in files {
        let Ok(cleaned) = read_non_test_cleaned(&file) else {
            continue;
        };
        let tokens = tokenize(&cleaned);
        if has_struct_definition(&tokens, name) {
            return Some(file);
        }
    }
    None
}

fn type_last_segment(ty: &str) -> &str {
    ty.rsplit("::").next().unwrap_or(ty)
}

fn simple_type_is(ty: &str, name: &str) -> bool {
    type_last_segment(ty) == name && !ty.contains('<') && !ty.contains('(') && !ty.contains('[')
}

fn find_type_definition_in_dir(dir: &Path, name: &str) -> Option<(PathBuf, String)> {
    let mut files = Vec::new();
    collect_rs_files_recursive(dir, &mut files).ok()?;
    for file in files {
        let Ok(cleaned) = read_non_test_cleaned(&file) else {
            continue;
        };
        let tokens = tokenize(&cleaned);
        let found = tokens.windows(2).any(|window| {
            matches!(window[0].as_str(), "struct" | "enum" | "type" | "trait") && window[1] == name
        });
        if found {
            return Some((file, cleaned));
        }
    }
    None
}

fn find_trait_body(tokens: &[String], name: &str) -> Option<Vec<String>> {
    let mut i = 0;
    while i + 1 < tokens.len() {
        if tokens[i] == "trait" && tokens[i + 1] == name {
            let mut j = i + 2;
            if j < tokens.len() && tokens[j] == "<" {
                let mut depth = 1usize;
                j += 1;
                while j < tokens.len() && depth > 0 {
                    if tokens[j] == "<" {
                        depth += 1;
                    } else if tokens[j] == ">" {
                        depth -= 1;
                    }
                    j += 1;
                }
            }
            while j < tokens.len() && tokens[j] != "{" && tokens[j] != ";" {
                j += 1;
            }
            if j < tokens.len() && tokens[j] == "{" {
                let end = matching_close(tokens, j, "{", "}")?;
                return Some(tokens[j + 1..end].to_vec());
            }
            return None;
        }
        i += 1;
    }
    None
}

fn find_trait_in_dir(dir: &Path, name: &str) -> Option<(PathBuf, Vec<String>)> {
    let mut files = Vec::new();
    collect_rs_files_recursive(dir, &mut files).ok()?;
    for file in files {
        let Ok(cleaned) = read_non_test_cleaned(&file) else {
            continue;
        };
        let tokens = tokenize(&cleaned);
        if find_trait_body(&tokens, name).is_some() {
            return Some((file, tokens));
        }
    }
    None
}

fn find_fn_body_in_dir(dir: &Path, name: &str) -> Option<(PathBuf, Vec<String>)> {
    let mut files = Vec::new();
    collect_rs_files_recursive(dir, &mut files).ok()?;
    for file in files {
        let Ok(cleaned) = read_non_test_cleaned(&file) else {
            continue;
        };
        let tokens = tokenize(&cleaned);
        for (fn_name, body) in fn_bodies_in_tokens(&tokens) {
            if fn_name == name {
                return Some((file, body));
            }
        }
    }
    None
}

fn impl_ranges(tokens: &[String]) -> Vec<(usize, usize)> {
    let mut ranges = Vec::new();
    let mut i = 0;
    while i < tokens.len() {
        if tokens[i] != "impl" {
            i += 1;
            continue;
        }
        let mut j = i + 1;
        let mut angle = 0usize;
        let mut paren = 0usize;
        let mut bracket = 0usize;
        let mut brace_index = None;
        while j < tokens.len() {
            let token = tokens[j].as_str();
            match token {
                "<" => angle += 1,
                ">" => angle = angle.saturating_sub(1),
                "(" => paren += 1,
                ")" => paren = paren.saturating_sub(1),
                "[" => bracket += 1,
                "]" => bracket = bracket.saturating_sub(1),
                "{" if angle == 0 && paren == 0 && bracket == 0 => {
                    brace_index = Some(j);
                    break;
                }
                ";" if angle == 0 && paren == 0 && bracket == 0 => break,
                _ => {}
            }
            j += 1;
        }
        let Some(brace_index) = brace_index else {
            i += 1;
            continue;
        };
        let Some(end) = matching_close(tokens, brace_index, "{", "}") else {
            i += 1;
            continue;
        };
        ranges.push((brace_index, end));
        i = end + 1;
    }
    ranges
}

fn find_free_fn_signature(tokens: &[String], name: &str) -> Option<FnSig> {
    let ranges = impl_ranges(tokens);
    let mut i = 0;
    while i + 1 < tokens.len() {
        if tokens[i] == "fn" && tokens[i + 1] == name {
            let in_impl = ranges.iter().any(|(start, end)| i > *start && i < *end);
            if !in_impl {
                let sigs = parse_fn_signatures_tokens(&tokens[i..]);
                if let Some(sig) = sigs.get(name) {
                    return Some(sig.clone());
                }
            }
        }
        i += 1;
    }
    None
}

fn fn_generic_tokens(tokens: &[String], fn_name: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut i = 0;
    while i + 1 < tokens.len() {
        if tokens[i] == "fn" && tokens[i + 1] == fn_name {
            let mut j = i + 2;
            while j < tokens.len() && tokens[j] != "(" {
                out.push(tokens[j].clone());
                j += 1;
            }
            if j < tokens.len()
                && tokens[j] == "("
                && let Some(close) = matching_close(tokens, j, "(", ")")
            {
                let mut k = close + 1;
                while k < tokens.len() && tokens[k] != "{" && tokens[k] != ";" {
                    out.push(tokens[k].clone());
                    k += 1;
                }
            }
            return out;
        }
        i += 1;
    }
    out
}

#[test]
fn catalog_call_trait_and_runner_shape() {
    let root = repo_root();
    let ffi_dir = root.join("sdk/src/odbc/ffi");
    let mut failures = Vec::new();

    if find_type_definition_in_dir(&ffi_dir, "OdbcText").is_none() {
        failures.push("sdk/src/odbc/ffi must define `OdbcText`".to_string());
    }
    if find_type_definition_in_dir(&ffi_dir, "RawArgs").is_none() {
        failures.push("sdk/src/odbc/ffi must define `RawArgs`".to_string());
    }

    match find_trait_in_dir(&ffi_dir, "CatalogCall") {
        Some((path, tokens)) => {
            let label = path
                .strip_prefix(&root)
                .unwrap_or(&path)
                .display()
                .to_string();
            match find_trait_body(&tokens, "CatalogCall") {
                Some(body) => {
                    if !body
                        .windows(2)
                        .any(|window| window[0] == "const" && window[1] == "NAME")
                    {
                        failures.push(format!("{label}: CatalogCall must declare `const NAME`"));
                    }
                    if !body
                        .windows(2)
                        .any(|window| window[0] == "type" && window[1] == "Filters")
                    {
                        failures.push(format!("{label}: CatalogCall must declare `type Filters`"));
                    }
                    let sigs = parse_fn_signatures_tokens(&body);
                    match sigs.get("read") {
                        Some(sig) => {
                            let unsafe_fn = body
                                .windows(3)
                                .any(|window| window[0] == "unsafe" && window[1] == "fn" && window[2] == "read");
                            if !unsafe_fn {
                                failures.push(format!(
                                    "{label}: CatalogCall::read must be an `unsafe fn`"
                                ));
                            }
                            if sig.params.len() != 1 || sig.params[0] != "&RawArgs" {
                                failures.push(format!(
                                    "{label}: CatalogCall::read must take `raw: &RawArgs`, found params {:?}",
                                    sig.params
                                ));
                            }
                            match sig.ret.as_deref() {
                                Some(ret)
                                    if ret.starts_with("Result<")
                                        && ret.ends_with("OdbcError>")
                                        && ret.contains("Self::Filters") => {}
                                other => failures.push(format!(
                                    "{label}: CatalogCall::read must return `Result<Self::Filters, OdbcError>`, found {other:?}"
                                )),
                            }
                            let generic = fn_generic_tokens(&body, "read");
                            if !generic.iter().any(|token| token == "OdbcText") {
                                failures.push(format!(
                                    "{label}: CatalogCall::read must be generic over `E: OdbcText`"
                                ));
                            }
                        }
                        None => failures.push(format!(
                            "{label}: CatalogCall must declare `unsafe fn read<E: OdbcText>(raw: &RawArgs) -> Result<Self::Filters, OdbcError>`"
                        )),
                    }
                    match sigs.get("body") {
                        Some(sig) => match sig.ret.as_deref() {
                            Some(ret) if ret.ends_with("request::Body") => {}
                            other => failures.push(format!(
                                "{label}: CatalogCall::body must return `request::Body`, found {other:?}"
                            )),
                        },
                        None => failures.push(format!(
                            "{label}: CatalogCall must declare `fn body(...) -> request::Body`"
                        )),
                    }
                }
                None => failures.push(format!("{label}: CatalogCall trait body not found")),
            }
        }
        None => failures.push("sdk/src/odbc/ffi must define `trait CatalogCall`".to_string()),
    }

    let mut ffi_files = Vec::new();
    if let Err(error) = collect_rs_files_recursive(&ffi_dir, &mut ffi_files) {
        failures.push(error);
    }
    let mut found_run_catalog = false;
    for file in &ffi_files {
        let Ok(cleaned) = read_non_test_cleaned(file) else {
            continue;
        };
        let tokens = tokenize(&cleaned);
        if let Some(sig) = find_free_fn_signature(&tokens, "run_catalog") {
            found_run_catalog = true;
            let label = file
                .strip_prefix(&root)
                .unwrap_or(file)
                .display()
                .to_string();
            let params_ok = sig.params.len() == 2
                && simple_type_is(&sig.params[0], "StmtCtx")
                && sig.params[1] == "C::Filters";
            if !params_ok {
                failures.push(format!(
                    "{label}: run_catalog must take `(StmtCtx, C::Filters)`, found params {:?}",
                    sig.params
                ));
            }
            match sig.ret.as_deref() {
                Some(ret) if simple_type_is(ret, "SQLRETURN") => {}
                other => failures.push(format!(
                    "{label}: run_catalog must return `SQLRETURN`, found {other:?}"
                )),
            }
            let generic = fn_generic_tokens(&tokens, "run_catalog");
            if !generic.iter().any(|token| token == "CatalogCall") {
                failures.push(format!(
                    "{label}: run_catalog must be generic over `C: CatalogCall`"
                ));
            }
            if let Some((_, body)) = fn_bodies_in_tokens(&tokens)
                .into_iter()
                .find(|(name, _)| name == "run_catalog")
                && !contains_token_sequence(&body, &["C", ":", ":"])
            {
                failures.push(format!(
                    "{label}: run_catalog body must use `C::NAME`/`C::body`"
                ));
            }
        }
    }
    if !found_run_catalog {
        failures.push("sdk/src/odbc/ffi must define `fn run_catalog<C>`".to_string());
    }

    assert!(
        failures.is_empty(),
        "CatalogCall trait and run_catalog:\n{}",
        failures.join("\n")
    );
}

#[test]
fn catalog_entry_points_fold_onto_template() {
    let root = repo_root();
    let ffi_dir = root.join("sdk/src/odbc/ffi");
    let mut failures = Vec::new();

    for name in CATALOG_ENTRY_POINTS {
        match find_fn_body_in_dir(&ffi_dir, name) {
            Some((path, body)) => {
                let label = path
                    .strip_prefix(&root)
                    .unwrap_or(&path)
                    .display()
                    .to_string();
                if !contains_identifier_tokens(&body, "run_catalog")
                    && !contains_identifier_tokens(&body, "CatalogCall")
                    && !contains_identifier_tokens(&body, "StmtCtx")
                {
                    failures.push(format!(
                        "{label}: `{name}` must be folded onto run_catalog/CatalogCall/StmtCtx"
                    ));
                }
                for forbidden in [
                    "request_with_refresh",
                    "install_catalog_reply",
                    "handle_request_failure",
                    "handle_statement_operation",
                ] {
                    if contains_identifier_tokens(&body, forbidden) {
                        failures.push(format!(
                            "{label}: `{name}` must not keep the repeated `{forbidden}` block"
                        ));
                    }
                }
                for forbidden in [
                    "from_handle",
                    "get_stmt",
                    "get_dbc",
                    "get_env",
                    "is_connected",
                ] {
                    if contains_identifier_tokens(&body, forbidden) {
                        failures.push(format!(
                            "{label}: `{name}` must not keep the `{forbidden}` preamble ladder"
                        ));
                    }
                }
            }
            None => failures.push(format!("sdk/src/odbc/ffi must define `fn {name}`")),
        }
    }

    match find_fn_body_in_dir(&ffi_dir, "get_type_info") {
        Some((path, body)) => {
            let label = path
                .strip_prefix(&root)
                .unwrap_or(&path)
                .display()
                .to_string();
            if !contains_identifier_tokens(&body, "StmtCtx") {
                failures.push(format!(
                    "{label}: `get_type_info` must use `StmtCtx::resolve`"
                ));
            }
            if !contains_identifier_tokens(&body, "finish")
                && !contains_identifier_tokens(&body, "run_catalog")
            {
                failures.push(format!(
                    "{label}: `get_type_info` must use `finish()` or `run_catalog`"
                ));
            }
            for forbidden in [
                "from_handle",
                "get_stmt",
                "get_dbc",
                "get_env",
                "is_connected",
            ] {
                if contains_identifier_tokens(&body, forbidden) {
                    failures.push(format!(
                        "{label}: `get_type_info` must not keep the `{forbidden}` preamble ladder"
                    ));
                }
            }
            if contains_identifier_tokens(&body, "request_with_refresh") {
                failures.push(format!(
                    "{label}: `get_type_info` is host-local and must not send a request"
                ));
            }
        }
        None => failures.push("sdk/src/odbc/ffi must define `fn get_type_info`".to_string()),
    }

    let mut ffi_files = Vec::new();
    if let Err(error) = collect_rs_files_recursive(&ffi_dir, &mut ffi_files) {
        failures.push(error);
    }
    let mut impl_count = 0usize;
    for file in &ffi_files {
        let Ok(cleaned) = read_non_test_cleaned(file) else {
            continue;
        };
        let tokens = tokenize(&cleaned);
        let label = file
            .strip_prefix(&root)
            .unwrap_or(file)
            .display()
            .to_string();
        for body in impl_blocks_for_trait(&tokens, "CatalogCall") {
            impl_count += 1;
            if !body
                .windows(2)
                .any(|window| window[0] == "const" && window[1] == "NAME")
            {
                failures.push(format!(
                    "{label}: CatalogCall impl must define `const NAME`"
                ));
            }
            if !body
                .windows(2)
                .any(|window| window[0] == "type" && window[1] == "Filters")
            {
                failures.push(format!(
                    "{label}: CatalogCall impl must define `type Filters`"
                ));
            }
            if !body
                .windows(2)
                .any(|window| window[0] == "fn" && window[1] == "read")
            {
                failures.push(format!("{label}: CatalogCall impl must define `fn read`"));
            }
            if !body
                .windows(2)
                .any(|window| window[0] == "fn" && window[1] == "body")
            {
                failures.push(format!("{label}: CatalogCall impl must define `fn body`"));
            }
        }
    }
    if impl_count < CATALOG_ENTRY_POINTS.len() {
        failures.push(format!(
            "sdk/src/odbc/ffi must define at least {} `impl CatalogCall for ...` blocks, found {impl_count}",
            CATALOG_ENTRY_POINTS.len()
        ));
    }

    assert!(
        failures.is_empty(),
        "catalog entry points folded onto template:\n{}",
        failures.join("\n")
    );
}

#[test]
fn filters_request_methods_folded() {
    let root = repo_root();
    let odbc_dir = root.join("sdk/src/odbc");
    let mut failures = Vec::new();

    let mut odbc_files = Vec::new();
    if let Err(error) = collect_rs_files_recursive(&odbc_dir, &mut odbc_files) {
        failures.push(error);
    }
    for struct_name in FILTER_STRUCTS {
        if find_struct_file(&odbc_dir, struct_name).is_none() {
            failures.push(format!("sdk/src/odbc must define `{struct_name}`"));
        }
        let methods = methods_in_impls(&odbc_files, struct_name);
        if methods.contains_key("request") {
            failures.push(format!(
                "{struct_name} must not keep an inherent `request` method"
            ));
        }
    }

    assert!(
        failures.is_empty(),
        "filters request methods folded:\n{}",
        failures.join("\n")
    );
}

#[test]
fn ctx_resolve_and_finish_replace_preamble_ladders() {
    let root = repo_root();
    let ffi_dir = root.join("sdk/src/odbc/ffi");
    let mut failures = Vec::new();

    for name in ["StmtCtx", "DbcCtx"] {
        if find_struct_file(&ffi_dir, name).is_none() {
            failures.push(format!("sdk/src/odbc/ffi must define `struct {name}`"));
        }
    }

    let mut ffi_files = Vec::new();
    if let Err(error) = collect_rs_files_recursive(&ffi_dir, &mut ffi_files) {
        failures.push(error);
    }

    for type_name in ["StmtCtx", "DbcCtx"] {
        let methods = methods_in_impls(&ffi_files, type_name);
        match methods.get("resolve") {
            Some(sig) => {
                if sig.params.len() != 1 {
                    failures.push(format!(
                        "{type_name}::resolve must take one handle parameter, found {:?}",
                        sig.params
                    ));
                }
                match sig.ret.as_deref() {
                    Some(ret) if ret.starts_with("Result<") && ret.ends_with("SQLRETURN>") => {}
                    other => failures.push(format!(
                        "{type_name}::resolve must return `Result<_, SQLRETURN>`, found {other:?}"
                    )),
                }
            }
            None => failures.push(format!("{type_name} must define `resolve`")),
        }
    }

    if find_fn_body_in_dir(&ffi_dir, "finish").is_none() {
        failures.push("sdk/src/odbc/ffi must define a `finish()` helper".to_string());
    }

    let statement_dir = root.join("sdk/src/odbc/ffi/statement");
    let mut statement_files = Vec::new();
    if let Err(error) = collect_rs_files_recursive(&statement_dir, &mut statement_files) {
        failures.push(error);
    }
    let mut statement_cleaned = String::new();
    for path in &statement_files {
        match read_non_test_cleaned(path) {
            Ok(cleaned) => {
                statement_cleaned.push_str(&cleaned);
                statement_cleaned.push('\n');
            }
            Err(error) => failures.push(error),
        }
    }
    {
        let tokens = tokenize(&statement_cleaned);
        let old_ladder = count_token_sequence(
            &tokens,
            &[
                "handles",
                ":",
                ":",
                "from_handle",
                "(",
                "statement_handle",
                ")",
                "else",
                "{",
                "return",
                "SQL_INVALID_HANDLE",
                ";",
                "}",
            ],
        );
        if old_ladder > 0 {
            failures.push(format!(
                "sdk/src/odbc/ffi/statement/ must not keep the `from_handle(statement_handle) else {{ return SQL_INVALID_HANDLE; }}` ladder ({old_ladder}x)"
            ));
        }
        let from_handle_count = count_token_sequence(
            &tokens,
            &[
                "handles",
                ":",
                ":",
                "from_handle",
                "(",
                "statement_handle",
                ")",
            ],
        );
        if from_handle_count > 1 {
            failures.push(format!(
                "sdk/src/odbc/ffi/statement/ must replace the repeated `handles::from_handle(statement_handle)` ladder (found {from_handle_count}x; at most 1 for StmtCtx::resolve)"
            ));
        }
        if !contains_identifier_tokens(&tokens, "StmtCtx") {
            failures.push("sdk/src/odbc/ffi/statement/ must use `StmtCtx::resolve`".to_string());
        }
        if !contains_resolve_with_question_mark(&tokens, "StmtCtx") {
            failures
                .push("sdk/src/odbc/ffi/statement/ must call `StmtCtx::resolve(...)?`".to_string());
        }
        if !contains_call(&tokens, "finish") {
            failures.push("sdk/src/odbc/ffi/statement/ must use the `finish()` helper".to_string());
        }
    }

    let connection_path = root.join("sdk/src/odbc/ffi/connection.rs");
    match read_non_test_cleaned(&connection_path) {
        Ok(cleaned) => {
            let tokens = tokenize(&cleaned);
            let old_ladder = count_token_sequence(
                &tokens,
                &[
                    "handles",
                    ":",
                    ":",
                    "from_handle",
                    "(",
                    "connection_handle",
                    ")",
                    "else",
                    "{",
                    "return",
                    "SQL_INVALID_HANDLE",
                    ";",
                    "}",
                ],
            );
            if old_ladder > 0 {
                failures.push(format!(
                    "sdk/src/odbc/ffi/connection.rs must not keep the `from_handle(connection_handle) else {{ return SQL_INVALID_HANDLE; }}` ladder ({old_ladder}x)"
                ));
            }
            let from_handle_count = count_token_sequence(
                &tokens,
                &[
                    "handles",
                    ":",
                    ":",
                    "from_handle",
                    "(",
                    "connection_handle",
                    ")",
                ],
            );
            if from_handle_count > 1 {
                failures.push(format!(
                    "sdk/src/odbc/ffi/connection.rs must replace the repeated `handles::from_handle(connection_handle)` ladder (found {from_handle_count}x; at most 1 for DbcCtx::resolve)"
                ));
            }
            if !contains_identifier_tokens(&tokens, "DbcCtx") {
                failures
                    .push("sdk/src/odbc/ffi/connection.rs must use `DbcCtx::resolve`".to_string());
            }
            if !contains_resolve_with_question_mark(&tokens, "DbcCtx") {
                failures.push(
                    "sdk/src/odbc/ffi/connection.rs must call `DbcCtx::resolve(...)?`".to_string(),
                );
            }
            if !contains_call(&tokens, "finish") {
                failures.push(
                    "sdk/src/odbc/ffi/connection.rs must use the `finish()` helper".to_string(),
                );
            }
        }
        Err(error) => failures.push(error),
    }

    assert!(
        failures.is_empty(),
        "ctx resolve and finish replace preamble ladders:\n{}",
        failures.join("\n")
    );
}

#[test]
fn catalog_wire_request_types_unchanged() {
    let root = repo_root();
    let ffi_dir = root.join("sdk/src/odbc/ffi");
    let mut failures = Vec::new();

    let mut ffi_files = Vec::new();
    if let Err(error) = collect_rs_files_recursive(&ffi_dir, &mut ffi_files) {
        failures.push(error);
    }
    let mut all_cleaned = String::new();
    for file in &ffi_files {
        if let Ok(cleaned) = read_non_test_cleaned(file) {
            all_cleaned.push_str(&cleaned);
            all_cleaned.push('\n');
        }
    }
    for request_type in PROTO_REQUEST_TYPES {
        if !contains_identifier(&all_cleaned, request_type) {
            failures.push(format!(
                "sdk/src/odbc/ffi must still build `{request_type}` (wire request types unchanged)"
            ));
        }
    }

    assert!(
        failures.is_empty(),
        "catalog wire request types unchanged:\n{}",
        failures.join("\n")
    );
}
