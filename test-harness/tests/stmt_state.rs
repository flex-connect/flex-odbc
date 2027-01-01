//! Red contract tests for the statement-state spec
//! (`docs/test-specs/phase-11/stmt-state.md`).
//!
//! These read the repository tree directly. They fail on the pre-refactor tree
//! and pass once the coder replaces the ad-hoc statement flags with one
//! `Mutex<StmtState>` sum type and takes the `ResultSet` out around I/O.

#![allow(clippy::too_many_lines)]

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

const OLD_STATE_FIELDS: [&str; 9] = [
    "result",
    "executed",
    "row_count",
    "zero_row_searched_dml",
    "prepared",
    "prepared_query",
    "direct_executed_query",
    "prepared_columns",
    "data_at_execution",
];

const IPC_METHODS: [&str; 6] = [
    "request",
    "request_with_connection",
    "request_with_connection_then",
    "notify",
    "request_with_refresh",
    "request_with_refresh_after_enqueue",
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
fn strip_test_code_with_ranges(cleaned: &str) -> (String, Vec<(usize, usize)>) {
    let bytes = cleaned.as_bytes();
    let mut out = String::with_capacity(cleaned.len());
    let mut ranges = Vec::new();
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
                ranges.push((index, cursor));
                index = cursor;
                continue;
            }
            let end = skip_item_preserving_strings(cleaned, cursor);
            ranges.push((index, end));
            index = end;
            continue;
        }
        let ch = cleaned[index..].chars().next().unwrap_or('\0');
        out.push(ch);
        index += ch.len_utf8();
    }
    (out, ranges)
}

struct CleanedSource {
    non_test: String,
}

fn read_cleaned_source(path: &Path) -> Result<CleanedSource, String> {
    let text = read_normalized(path)?;
    let original = strip_rust(&text, false);
    let (non_test, _test_ranges) = strip_test_code_with_ranges(&original);
    Ok(CleanedSource { non_test })
}

fn read_non_test_stripped(path: &Path) -> Result<String, String> {
    read_cleaned_source(path).map(|source| strip_rust(&source.non_test, true))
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

fn tokenize_with_offsets(text: &str) -> Vec<(String, usize)> {
    let bytes = text.as_bytes();
    let mut tokens = Vec::new();
    let mut index = 0;
    while index < bytes.len() {
        if let Some((content_start, hash_count)) = raw_string_start(bytes, index) {
            let end = skip_raw_string(bytes, content_start, hash_count);
            tokens.push((text[index..end].to_string(), index));
            index = end;
        } else if is_ident_start(bytes[index]) {
            let start = index;
            while index < bytes.len() && is_ident_char(bytes[index]) {
                index += 1;
            }
            tokens.push((text[start..index].to_string(), start));
        } else if bytes[index].is_ascii_digit() {
            let start = index;
            while index < bytes.len()
                && (bytes[index].is_ascii_alphanumeric() || bytes[index] == b'_')
            {
                index += 1;
            }
            tokens.push((text[start..index].to_string(), start));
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
            tokens.push((text[start..index].to_string(), start));
        } else if bytes[index] == b'\'' {
            if let Some(end) = char_literal_end(bytes, index) {
                tokens.push((text[index..end].to_string(), index));
                index = end;
            } else {
                tokens.push(("'".to_string(), index));
                index += 1;
            }
        } else {
            let ch = text[index..].chars().next().unwrap_or('\0');
            if !ch.is_whitespace() {
                tokens.push((ch.to_string(), index));
            }
            index += ch.len_utf8();
        }
    }
    tokens
}

fn token_strings(tokens: &[(String, usize)]) -> Vec<String> {
    tokens.iter().map(|(token, _)| token.clone()).collect()
}

fn compute_line_starts(text: &str) -> Vec<usize> {
    let mut starts = vec![0usize];
    for (index, byte) in text.bytes().enumerate() {
        if byte == b'\n' {
            starts.push(index + 1);
        }
    }
    starts
}

fn line_of(line_starts: &[usize], offset: usize) -> usize {
    line_starts.partition_point(|&start| start <= offset)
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

fn parse_fields(body: &[String]) -> BTreeMap<String, String> {
    let mut fields = BTreeMap::new();
    let mut i = 0;
    while i < body.len() {
        if body[i] == "#"
            && i + 1 < body.len()
            && body[i + 1] == "["
            && let Some(end) = matching_close(body, i + 1, "[", "]")
        {
            i = end + 1;
            continue;
        }
        if body[i] == "pub" {
            i += 1;
            if i < body.len()
                && body[i] == "("
                && let Some(end) = matching_close(body, i, "(", ")")
            {
                i = end + 1;
            }
            continue;
        }
        if !is_ident_start(body[i].as_bytes()[0]) {
            i += 1;
            continue;
        }
        let name = body[i].clone();
        i += 1;
        if i >= body.len() || body[i] != ":" || (i + 1 < body.len() && body[i + 1] == ":") {
            continue;
        }
        i += 1;
        let start = i;
        let mut angle = 0usize;
        let mut paren = 0usize;
        let mut bracket = 0usize;
        let mut brace = 0usize;
        while i < body.len() {
            let token = body[i].as_str();
            match token {
                "<" => angle += 1,
                ">" => {
                    if i > 0 && body[i - 1] == "-" {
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
        let ty = body[start..i].join("");
        fields.insert(name, ty);
        if i < body.len() && body[i] == "," {
            i += 1;
        }
    }
    fields
}

fn find_struct_fields(tokens: &[String], name: &str) -> Option<BTreeMap<String, String>> {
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
            if j >= tokens.len() {
                return None;
            }
            if tokens[j] == "{" {
                let end = matching_close(tokens, j, "{", "}")?;
                return Some(parse_fields(&tokens[j + 1..end]));
            }
            return None;
        }
        i += 1;
    }
    None
}

#[derive(Debug, Clone)]
enum VariantShape {
    Unit,
    Tuple,
    Named(BTreeMap<String, String>),
}

fn parse_variants(body: &[String]) -> Option<BTreeMap<String, VariantShape>> {
    let mut variants = BTreeMap::new();
    let mut k = 0;
    while k < body.len() {
        if body[k] == "#"
            && k + 1 < body.len()
            && body[k + 1] == "["
            && let Some(attr_end) = matching_close(body, k + 1, "[", "]")
        {
            k = attr_end + 1;
            continue;
        }
        if !is_ident_start(body[k].as_bytes()[0]) {
            k += 1;
            continue;
        }
        let variant = body[k].clone();
        k += 1;
        let shape = if k < body.len() && body[k] == "(" {
            let close = matching_close(body, k, "(", ")")?;
            k = close + 1;
            VariantShape::Tuple
        } else if k < body.len() && body[k] == "{" {
            let close = matching_close(body, k, "{", "}")?;
            let payload = parse_fields(&body[k + 1..close]);
            k = close + 1;
            VariantShape::Named(payload)
        } else {
            VariantShape::Unit
        };
        let mut angle = 0usize;
        let mut paren = 0usize;
        let mut bracket = 0usize;
        let mut brace = 0usize;
        while k < body.len() {
            let token = body[k].as_str();
            match token {
                "<" => angle += 1,
                ">" => angle = angle.saturating_sub(1),
                "(" => paren += 1,
                ")" => paren = paren.saturating_sub(1),
                "[" => bracket += 1,
                "]" => bracket = bracket.saturating_sub(1),
                "{" => brace += 1,
                "}" => brace = brace.saturating_sub(1),
                "," if angle == 0 && paren == 0 && bracket == 0 && brace == 0 => break,
                _ => {}
            }
            k += 1;
        }
        variants.insert(variant, shape);
        if k < body.len() && body[k] == "," {
            k += 1;
        }
    }
    Some(variants)
}

fn parse_enum_at(
    tokens: &[String],
    enum_index: usize,
) -> Option<(String, BTreeMap<String, VariantShape>, usize)> {
    if tokens.get(enum_index).map(String::as_str) != Some("enum") {
        return None;
    }
    let name = tokens.get(enum_index + 1)?.clone();
    if !is_ident_start(name.as_bytes()[0]) {
        return None;
    }
    let mut j = enum_index + 2;
    if tokens.get(j).map(String::as_str) == Some("<") {
        let mut depth = 1usize;
        j += 1;
        while j < tokens.len() && depth > 0 {
            match tokens[j].as_str() {
                "<" => depth += 1,
                ">" => depth -= 1,
                _ => {}
            }
            j += 1;
        }
    }
    if tokens.get(j).map(String::as_str) == Some("where") {
        while j < tokens.len() && tokens[j] != "{" {
            j += 1;
        }
    }
    if tokens.get(j).map(String::as_str) != Some("{") {
        return None;
    }
    let end = matching_close(tokens, j, "{", "}")?;
    let variants = parse_variants(&tokens[j + 1..end])?;
    Some((name, variants, end))
}

fn collect_enums(tokens: &[String]) -> Vec<(String, BTreeMap<String, VariantShape>)> {
    let mut enums = Vec::new();
    let mut i = 0;
    while i < tokens.len() {
        if tokens[i] == "enum"
            && let Some((name, variants, end)) = parse_enum_at(tokens, i)
        {
            enums.push((name, variants));
            i = end + 1;
            continue;
        }
        i += 1;
    }
    enums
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

#[derive(Debug, Clone)]
struct MethodSig {
    name: String,
    params: Vec<String>,
    ret: Option<String>,
}

fn parse_fn_sig_at(
    tokens: &[String],
    fn_index: usize,
) -> Option<(String, Vec<String>, Option<String>)> {
    if tokens.get(fn_index).map(String::as_str) != Some("fn") {
        return None;
    }
    let name = tokens.get(fn_index + 1)?.clone();
    if !is_ident_start(name.as_bytes()[0]) {
        return None;
    }
    let mut j = fn_index + 2;
    if tokens.get(j).map(String::as_str) == Some("<") {
        let mut depth = 1usize;
        j += 1;
        while j < tokens.len() && depth > 0 {
            match tokens[j].as_str() {
                "<" => depth += 1,
                ">" => depth -= 1,
                _ => {}
            }
            j += 1;
        }
    }
    if tokens.get(j).map(String::as_str) != Some("(") {
        return None;
    }
    let close = matching_close(tokens, j, "(", ")")?;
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
                    if !(k > 0 && tokens[k - 1] == "-") {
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
    Some((name, params, ret))
}

fn find_impl_methods(tokens: &[String], type_name: &str) -> Vec<MethodSig> {
    let mut methods = Vec::new();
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
        let mut open = None;
        while j < tokens.len() {
            match tokens[j].as_str() {
                "<" => angle += 1,
                ">" => angle = angle.saturating_sub(1),
                "(" => paren += 1,
                ")" => paren = paren.saturating_sub(1),
                "[" => bracket += 1,
                "]" => bracket = bracket.saturating_sub(1),
                "{" if angle == 0 && paren == 0 && bracket == 0 => {
                    open = Some(j);
                    break;
                }
                ";" if angle == 0 && paren == 0 && bracket == 0 => break,
                _ => {}
            }
            j += 1;
        }
        let Some(open) = open else {
            i += 1;
            continue;
        };
        let header: Vec<&str> = tokens[i + 1..open].iter().map(String::as_str).collect();
        let is_inherent = header.contains(&type_name) && !header.contains(&"for");
        let Some(close) = matching_close(tokens, open, "{", "}") else {
            i += 1;
            continue;
        };
        if is_inherent {
            let mut depth = 0usize;
            let mut m = open + 1;
            while m < close {
                match tokens[m].as_str() {
                    "{" => depth += 1,
                    "}" => depth = depth.saturating_sub(1),
                    "fn" if depth == 0 => {
                        if let Some((name, params, ret)) = parse_fn_sig_at(tokens, m) {
                            methods.push(MethodSig { name, params, ret });
                        }
                    }
                    _ => {}
                }
                m += 1;
            }
        }
        i = close + 1;
    }
    methods
}

fn has_method_call(tokens: &[String], name: &str) -> bool {
    let mut i = 1;
    while i + 1 < tokens.len() {
        if tokens[i] == name && tokens[i + 1] == "(" {
            let method_call = tokens[i - 1] == ".";
            let associated_call = i >= 2 && tokens[i - 1] == ":" && tokens[i - 2] == ":";
            if method_call || associated_call {
                return true;
            }
        }
        i += 1;
    }
    false
}

fn strip_generics(ty: &str) -> &str {
    match ty.find('<') {
        Some(index) => &ty[..index],
        None => ty,
    }
}

fn last_path_segment(ty: &str) -> &str {
    let base = strip_generics(ty);
    base.rsplit("::").next().unwrap_or(base)
}

fn generic_inner<'a>(ty: &'a str, outer: &str) -> Option<&'a str> {
    let base = strip_generics(ty);
    if last_path_segment(base) != outer {
        return None;
    }
    let start = ty.find('<')? + 1;
    let end = ty.rfind('>')?;
    if start >= end {
        return None;
    }
    Some(&ty[start..end])
}

fn is_mutex_of(ty: &str, inner_name: &str) -> bool {
    generic_inner(ty, "Mutex").is_some_and(|inner| last_path_segment(inner) == inner_name)
}

fn is_option_of(ty: &str, inner_name: &str) -> bool {
    generic_inner(ty, "Option").is_some_and(|inner| last_path_segment(inner) == inner_name)
}

fn is_box_of(ty: &str, inner_name: &str) -> bool {
    generic_inner(ty, "Box").is_some_and(|inner| last_path_segment(inner) == inner_name)
}

fn is_mutex_option_of(ty: &str, inner_name: &str) -> bool {
    generic_inner(ty, "Mutex")
        .and_then(|inner| generic_inner(inner, "Option"))
        .is_some_and(|inner| last_path_segment(inner) == inner_name)
}

fn enum_type_name(ty: &str) -> Option<String> {
    let mut current = ty;
    if let Some(inner) = generic_inner(current, "Option") {
        current = inner;
    }
    if let Some(inner) = generic_inner(current, "Box") {
        current = inner;
    }
    let base = strip_generics(current);
    let name = base.rsplit("::").next()?.trim();
    if name.is_empty() {
        None
    } else {
        Some(name.to_string())
    }
}

fn find_fn_body_range(tokens: &[String], fn_index: usize) -> Option<(usize, usize)> {
    let mut j = fn_index + 2;
    if tokens.get(j).map(String::as_str) == Some("<") {
        let mut depth = 1usize;
        j += 1;
        while j < tokens.len() && depth > 0 {
            match tokens[j].as_str() {
                "<" => depth += 1,
                ">" => depth -= 1,
                _ => {}
            }
            j += 1;
        }
    }
    while j < tokens.len() && tokens[j] != "(" {
        j += 1;
    }
    if j >= tokens.len() {
        return None;
    }
    let close = matching_close(tokens, j, "(", ")")?;
    let mut k = close + 1;
    let mut angle = 0usize;
    let mut paren = 0usize;
    let mut bracket = 0usize;
    while k < tokens.len() {
        match tokens[k].as_str() {
            "<" => angle += 1,
            ">" => angle = angle.saturating_sub(1),
            "(" => paren += 1,
            ")" => paren = paren.saturating_sub(1),
            "[" => bracket += 1,
            "]" => bracket = bracket.saturating_sub(1),
            "{" if angle == 0 && paren == 0 && bracket == 0 => {
                let end = matching_close(tokens, k, "{", "}")?;
                return Some((k, end));
            }
            ";" if angle == 0 && paren == 0 && bracket == 0 => return None,
            _ => {}
        }
        k += 1;
    }
    None
}

fn enum_has_variants(
    enums: &BTreeMap<String, Vec<BTreeMap<String, VariantShape>>>,
    type_name: &str,
    required: &[&str],
) -> bool {
    let matches = |def: &BTreeMap<String, VariantShape>| {
        required.iter().all(|variant| def.contains_key(*variant))
    };
    if let Some(defs) = enums.get(type_name)
        && defs.iter().any(matches)
    {
        return true;
    }
    enums.values().flatten().any(matches)
}

fn statement_start(tokens: &[String], depth_before: &[usize], index: usize) -> usize {
    let depth = depth_before[index];
    let mut j = index;
    while j > 0 {
        j -= 1;
        let token = tokens[j].as_str();
        let d = depth_before[j];
        if (token == ";" && d == depth)
            || (token == "{" && d + 1 == depth)
            || (token == "}" && d == depth)
        {
            return j + 1;
        }
    }
    0
}

fn check_no_guard_across_ipc(
    path: &Path,
    guard_methods: &[String],
    closure_methods: &[String],
) -> Vec<String> {
    let mut failures = Vec::new();
    let source = match read_non_test_stripped(path) {
        Ok(source) => source,
        Err(error) => return vec![error],
    };
    let raw_tokens = tokenize_with_offsets(&source);
    let tokens = token_strings(&raw_tokens);
    let offsets: Vec<usize> = raw_tokens.iter().map(|(_, offset)| *offset).collect();
    let line_starts = compute_line_starts(&source);
    let mut depth_before = vec![0usize; tokens.len()];
    let mut depth = 0usize;
    for (i, token) in tokens.iter().enumerate() {
        depth_before[i] = depth;
        match token.as_str() {
            "{" => depth += 1,
            "}" => depth = depth.saturating_sub(1),
            _ => {}
        }
    }

    let mut ipc_calls = Vec::new();
    for i in 1..tokens.len().saturating_sub(1) {
        if tokens[i - 1] == "." && IPC_METHODS.contains(&tokens[i].as_str()) && tokens[i + 1] == "("
        {
            ipc_calls.push(i);
        }
    }

    for i in 1..tokens.len().saturating_sub(1) {
        if tokens[i - 1] != "." || tokens[i + 1] != "(" {
            continue;
        }
        let method = tokens[i].as_str();
        if guard_methods.iter().any(|name| name == method) {
            let Some(close) = matching_close(&tokens, i + 1, "(", ")") else {
                continue;
            };
            let start = statement_start(&tokens, &depth_before, i);
            let is_let = tokens.get(start).map(String::as_str) == Some("let");
            let direct_binding = tokens.get(close + 1).map(String::as_str) == Some(";");
            let mut live_end = if is_let && direct_binding {
                let depth = depth_before[i];
                let mut end = tokens.len();
                let mut j = i;
                while j < tokens.len() {
                    if tokens[j] == "}" && depth_before[j] == depth {
                        end = j;
                        break;
                    }
                    j += 1;
                }
                end
            } else {
                let depth = depth_before[i];
                let mut end = tokens.len();
                let mut j = i;
                while j < tokens.len() {
                    if tokens[j] == ";" && depth_before[j] == depth {
                        end = j;
                        break;
                    }
                    j += 1;
                }
                end
            };
            if is_let && direct_binding {
                let mut p = start + 1;
                if tokens.get(p).map(String::as_str) == Some("mut") {
                    p += 1;
                }
                if let Some(var) = tokens.get(p)
                    && is_ident_start(var.as_bytes()[0])
                {
                    let mut j = i;
                    while j < live_end {
                        if tokens[j] == "drop"
                            && tokens.get(j + 1).map(String::as_str) == Some("(")
                            && tokens.get(j + 2) == Some(var)
                            && tokens.get(j + 3).map(String::as_str) == Some(")")
                        {
                            live_end = j;
                            break;
                        }
                        j += 1;
                    }
                }
            }
            for &ipc in &ipc_calls {
                if ipc > i && ipc < live_end {
                    let line = line_of(&line_starts, offsets[ipc]);
                    failures.push(format!(
                        "{}:{line}: state-lock guard from `{method}` is live across IPC call `{}`",
                        path.display(),
                        tokens[ipc]
                    ));
                }
            }
        }
        if closure_methods.iter().any(|name| name == method) {
            let Some(close) = matching_close(&tokens, i + 1, "(", ")") else {
                continue;
            };
            for &ipc in &ipc_calls {
                if ipc > i && ipc < close {
                    let line = line_of(&line_starts, offsets[ipc]);
                    failures.push(format!(
                        "{}:{line}: closure-based state accessor `{method}` contains IPC call `{}`",
                        path.display(),
                        tokens[ipc]
                    ));
                }
            }
        }
    }

    for fn_index in 0..tokens.len() {
        if tokens[fn_index] != "fn" {
            continue;
        }
        let Some((name, params, _ret)) = parse_fn_sig_at(&tokens, fn_index) else {
            continue;
        };
        if !params.iter().any(|param| param.contains("MutexGuard")) {
            continue;
        }
        let Some((open, close)) = find_fn_body_range(&tokens, fn_index) else {
            continue;
        };
        for &ipc in &ipc_calls {
            if ipc > open && ipc < close {
                let line = line_of(&line_starts, offsets[ipc]);
                failures.push(format!(
                    "{}:{line}: function `{name}` takes a MutexGuard and calls IPC `{}`",
                    path.display(),
                    tokens[ipc]
                ));
            }
        }
    }
    failures
}

#[test]
fn stmt_state_enum_mirrors_appendix_b() {
    let root = repo_root();
    let mut failures = Vec::new();
    let mut files = Vec::new();
    if let Err(error) = collect_rs_files_recursive(&root.join("sdk/src"), &mut files) {
        failures.push(error);
    }
    let mut enums: BTreeMap<String, Vec<BTreeMap<String, VariantShape>>> = BTreeMap::new();
    for path in &files {
        let source = match read_non_test_stripped(path) {
            Ok(source) => source,
            Err(error) => {
                failures.push(error);
                continue;
            }
        };
        let tokens = token_strings(&tokenize_with_offsets(&source));
        for (name, variants) in collect_enums(&tokens) {
            enums.entry(name).or_default().push(variants);
        }
    }

    let Some(stmt_states) = enums.get("StmtState") else {
        failures.push("sdk/src must define `enum StmtState`".to_string());
        assert!(
            failures.is_empty(),
            "statement state enum:\n{}",
            failures.join("\n")
        );
        return;
    };
    for variants in stmt_states {
        for required in ["Allocated", "Prepared", "Executed", "NeedData"] {
            if !variants.contains_key(required) {
                failures.push(format!("StmtState must have variant `{required}`"));
            }
        }
        match variants.get("Allocated") {
            Some(VariantShape::Unit) => {}
            Some(_) => failures.push("StmtState::Allocated must be a unit variant".to_string()),
            None => {}
        }
        match variants.get("Prepared") {
            Some(VariantShape::Named(fields)) => {
                for field in ["query", "columns"] {
                    if !fields.contains_key(field) {
                        failures.push(format!("StmtState::Prepared must carry `{field}`"));
                    }
                }
            }
            Some(_) => {
                failures.push("StmtState::Prepared must be a named-field variant".to_string())
            }
            None => {}
        }
        match variants.get("Executed") {
            Some(VariantShape::Named(fields)) => {
                for field in ["origin", "row_count", "cursor"] {
                    if !fields.contains_key(field) {
                        failures.push(format!("StmtState::Executed must carry `{field}`"));
                    }
                }
                if let Some(cursor) = fields.get("cursor")
                    && !is_option_of(cursor, "ResultSet")
                {
                    failures.push(format!(
                        "StmtState::Executed.cursor must be Option<ResultSet>, found `{cursor}`"
                    ));
                }
                if let Some(origin) = fields.get("origin") {
                    match enum_type_name(origin) {
                        Some(name) => {
                            if !enum_has_variants(&enums, &name, &["Direct", "Prepared", "Catalog"])
                            {
                                failures.push(format!(
                                    "StmtState::Executed.origin type `{name}` must be an enum with Direct, Prepared, and Catalog"
                                ));
                            }
                        }
                        None => failures.push(format!(
                            "StmtState::Executed.origin has an unresolvable type `{origin}`"
                        )),
                    }
                }
                if let Some(row_count) = fields.get("row_count") {
                    match enum_type_name(row_count) {
                        Some(name) => {
                            if !enum_has_variants(&enums, &name, &["Known", "ZeroRowSearchedDml"]) {
                                failures.push(format!(
                                    "StmtState::Executed.row_count type `{name}` must be an enum with Known and ZeroRowSearchedDml"
                                ));
                            }
                        }
                        None => failures.push(format!(
                            "StmtState::Executed.row_count has an unresolvable type `{row_count}`"
                        )),
                    }
                }
            }
            Some(_) => {
                failures.push("StmtState::Executed must be a named-field variant".to_string())
            }
            None => {}
        }
        match variants.get("NeedData") {
            Some(VariantShape::Named(fields)) => {
                for field in ["prior", "dae"] {
                    if !fields.contains_key(field) {
                        failures.push(format!("StmtState::NeedData must carry `{field}`"));
                    }
                }
                if let Some(prior) = fields.get("prior")
                    && !is_box_of(prior, "StmtState")
                {
                    failures.push(format!(
                        "StmtState::NeedData.prior must be Box<StmtState>, found `{prior}`"
                    ));
                }
            }
            Some(_) => {
                failures.push("StmtState::NeedData must be a named-field variant".to_string())
            }
            None => {}
        }
    }

    assert!(
        failures.is_empty(),
        "statement state enum:\n{}",
        failures.join("\n")
    );
}

#[test]
fn statement_holds_one_state_mutex_and_no_ad_hoc_fields() {
    let root = repo_root();
    let mut failures = Vec::new();
    let mut files = Vec::new();
    if let Err(error) = collect_rs_files_recursive(&root.join("sdk/src"), &mut files) {
        failures.push(error);
    }
    let mut statements = Vec::new();
    for path in &files {
        let source = match read_non_test_stripped(path) {
            Ok(source) => source,
            Err(error) => {
                failures.push(error);
                continue;
            }
        };
        let tokens = token_strings(&tokenize_with_offsets(&source));
        if let Some(fields) = find_struct_fields(&tokens, "Statement") {
            statements.push((path.clone(), fields));
        }
    }
    if statements.is_empty() {
        failures.push("sdk/src must define `struct Statement`".to_string());
    }
    for (path, fields) in &statements {
        let state_mutexes: Vec<&String> = fields
            .iter()
            .filter(|(_, ty)| is_mutex_of(ty, "StmtState"))
            .map(|(name, _)| name)
            .collect();
        if state_mutexes.len() != 1 {
            failures.push(format!(
                "{}: Statement must hold exactly one Mutex<StmtState>, found {}",
                path.display(),
                state_mutexes.len()
            ));
        }
        for old in OLD_STATE_FIELDS {
            if fields.contains_key(old) {
                failures.push(format!(
                    "{}: Statement must not have the ad-hoc state field `{old}`",
                    path.display()
                ));
            }
        }
        for (name, ty) in fields {
            if is_mutex_option_of(ty, "ResultSet") {
                failures.push(format!(
                    "{}: Statement field `{name}` is still Mutex<Option<ResultSet>>",
                    path.display()
                ));
            }
            if is_mutex_option_of(ty, "DataAtExecutionState") {
                failures.push(format!(
                    "{}: Statement field `{name}` is still Mutex<Option<DataAtExecutionState>>",
                    path.display()
                ));
            }
        }
    }

    assert!(
        failures.is_empty(),
        "statement state mutex:\n{}",
        failures.join("\n")
    );
}

#[test]
fn state_lock_is_not_held_across_io() {
    let root = repo_root();
    let mut failures = Vec::new();
    let mut files = Vec::new();
    if let Err(error) = collect_rs_files_recursive(&root.join("sdk/src"), &mut files) {
        failures.push(error);
    }
    let mut statement_methods = Vec::new();
    for path in &files {
        let source = match read_non_test_stripped(path) {
            Ok(source) => source,
            Err(error) => {
                failures.push(error);
                continue;
            }
        };
        let tokens = token_strings(&tokenize_with_offsets(&source));
        statement_methods.extend(find_impl_methods(&tokens, "Statement"));
    }

    for method in ["lock_result", "with_cursor"] {
        if statement_methods.iter().any(|sig| sig.name == method) {
            failures.push(format!(
                "Statement must not define the old closure-based accessor `{method}`"
            ));
        }
    }

    let guard_methods: Vec<String> = statement_methods
        .iter()
        .filter(|sig| {
            sig.ret
                .as_deref()
                .is_some_and(|ret| ret.contains("MutexGuard"))
        })
        .map(|sig| sig.name.clone())
        .collect();
    let closure_methods: Vec<String> = statement_methods
        .iter()
        .filter(|sig| {
            sig.params.iter().any(|param| {
                param.contains("FnOnce") || param.contains("FnMut") || param.contains("Fn(")
            })
        })
        .map(|sig| sig.name.clone())
        .collect();
    let take_methods: Vec<String> = statement_methods
        .iter()
        .filter(|sig| {
            sig.ret.as_deref().is_some_and(|ret| {
                !ret.contains('&')
                    && !ret.contains("MutexGuard")
                    && (ret.contains("ResultSet") || ret.contains("StmtState"))
            })
        })
        .map(|sig| sig.name.clone())
        .collect();
    let restore_methods: Vec<String> = statement_methods
        .iter()
        .filter(|sig| {
            !sig.params.iter().any(|param| {
                param.contains("FnOnce") || param.contains("FnMut") || param.contains("Fn(")
            }) && sig
                .params
                .iter()
                .any(|param| param.contains("ResultSet") || param.contains("StmtState"))
        })
        .map(|sig| sig.name.clone())
        .collect();

    let statement_dirs = [
        root.join("sdk/src/odbc/ffi/statement"),
        root.join("sdk/src/odbc/stmt"),
    ];
    let mut statement_files = Vec::new();
    for statement_dir in &statement_dirs {
        if let Err(error) = collect_rs_files_recursive(statement_dir, &mut statement_files) {
            failures.push(error);
        }
    }
    let mut statement_tokens = Vec::new();
    for path in &statement_files {
        match read_non_test_stripped(path) {
            Ok(source) => {
                statement_tokens.extend(token_strings(&tokenize_with_offsets(&source)));
            }
            Err(error) => failures.push(error),
        }
        failures.extend(check_no_guard_across_ipc(
            path,
            &guard_methods,
            &closure_methods,
        ));
    }
    for method in ["lock_result", "with_cursor"] {
        if has_method_call(&statement_tokens, method) {
            failures.push(format!(
                "sdk/src/odbc/ffi/statement/ or sdk/src/odbc/stmt/ must not call `{method}`"
            ));
        }
    }
    if !take_methods
        .iter()
        .any(|method| has_method_call(&statement_tokens, method))
    {
        failures.push(
            "sdk/src/odbc/ffi/statement/ or sdk/src/odbc/stmt/ must call a Statement take accessor returning ResultSet or StmtState"
                .to_string(),
        );
    }
    if !restore_methods
        .iter()
        .any(|method| has_method_call(&statement_tokens, method))
    {
        failures.push(
            "sdk/src/odbc/ffi/statement/ or sdk/src/odbc/stmt/ must call a Statement restore accessor taking ResultSet or StmtState"
                .to_string(),
        );
    }

    assert!(
        failures.is_empty(),
        "state lock across I/O:\n{}",
        failures.join("\n")
    );
}
