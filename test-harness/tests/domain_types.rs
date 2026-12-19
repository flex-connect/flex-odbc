//! Red contract tests for the domain-types spec
//! (`docs/test-specs/phase-11/domain-types.md`).
//!
//! These read the repository tree directly. They fail on the pre-refactor tree
//! and pass once the coder adds the `CType`/`SqlType` enums, the
//! `SidecarCapabilities` value object and `CursorCapabilities` parameter
//! object, the `RecordBinding`/`DescriptorRole` descriptor types, and the
//! named-field `BASIC` table in `type_info.rs`.

#![allow(clippy::too_many_lines)]

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

const OLD_PARALLEL_FUNCTIONS: [&str; 6] = [
    "is_known_c_type",
    "is_known_parameter_c_type",
    "normalize_output_c_type",
    "is_character_c_type",
    "c_type_size",
    "default_c_type",
];

const ENV_CAPABILITY_WRAPPERS: [&str; 5] = [
    "supports_static_cursor",
    "supports_wide_decimal",
    "supports_bookmarks",
    "supports_output_parameters",
    "supports_set_pos",
];

const TELESCOPING_SET_METHODS: [&str; 3] = [
    "set_with_capability",
    "set_with_cursor_capabilities",
    "set_with_all_cursor_capabilities",
];

/// The existing `SQLGetTypeInfo` catalog: type name, data type, column size,
/// and literal prefix, in `DATA_TYPE` order.
const EXPECTED_CATALOG: [(&str, &str, &str, &str); 18] = [
    ("wvarchar", "-9", "4000", "Some(')"),
    ("wchar", "-8", "4000", "Some(')"),
    ("bit", "-7", "1", "None"),
    ("bigint", "-5", "19", "None"),
    ("varbinary", "-3", "8000", "Some(X')"),
    ("char", "1", "8000", "Some(')"),
    ("decimal", "3", "38", "None"),
    ("integer", "4", "10", "None"),
    ("smallint", "5", "5", "None"),
    ("real", "7", "24", "None"),
    ("double precision", "8", "53", "None"),
    ("date", "9", "10", "Some(')"),
    ("time", "10", "8", "Some(')"),
    ("timestamp", "11", "23", "Some(')"),
    ("varchar", "12", "8000", "Some(')"),
    ("date", "91", "10", "Some(')"),
    ("time", "92", "8", "Some(')"),
    ("timestamp", "93", "23", "Some(')"),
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

fn strip_rust_comments_only(source: &str) -> String {
    strip_rust(source, false)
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

fn read_non_test_comments_only(path: &Path) -> Result<String, String> {
    let text = read_normalized(path)?;
    let cleaned = strip_rust_comments_only(&text);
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

enum StructShape {
    Named(BTreeMap<String, String>),
    Tuple,
    Unit,
}

fn find_struct_shape(tokens: &[String], name: &str) -> Option<StructShape> {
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
                let body = &tokens[j + 1..end];
                return Some(StructShape::Named(parse_fields(body)));
            }
            if tokens[j] == "(" {
                matching_close(tokens, j, "(", ")")?;
                return Some(StructShape::Tuple);
            }
            if tokens[j] == ";" {
                return Some(StructShape::Unit);
            }
        }
        i += 1;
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

fn find_enum_variants(tokens: &[String], name: &str) -> Option<BTreeMap<String, Vec<String>>> {
    let mut i = 0;
    while i + 1 < tokens.len() {
        if tokens[i] == "enum" && tokens[i + 1] == name {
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
                while j < tokens.len() && tokens[j] != "{" {
                    j += 1;
                }
            }
            if j >= tokens.len() || tokens[j] != "{" {
                return None;
            }
            let end = matching_close(tokens, j, "{", "}")?;
            let body = &tokens[j + 1..end];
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
                let mut payload = Vec::new();
                if k < body.len() && body[k] == "(" {
                    let close = matching_close(body, k, "(", ")")?;
                    payload = body[k + 1..close].to_vec();
                    k = close + 1;
                } else if k < body.len() && body[k] == "{" {
                    let close = matching_close(body, k, "{", "}")?;
                    payload = body[k + 1..close].to_vec();
                    k = close + 1;
                }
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
                variants.insert(variant, payload);
                if k < body.len() && body[k] == "," {
                    k += 1;
                }
            }
            return Some(variants);
        }
        i += 1;
    }
    None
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

fn fn_bodies_in_impls(files: &[PathBuf], type_name: &str) -> BTreeMap<String, Vec<String>> {
    let mut bodies = BTreeMap::new();
    for file in files {
        let Ok(cleaned) = read_non_test_cleaned(file) else {
            continue;
        };
        let tokens = tokenize(&cleaned);
        for body in inherent_impl_bodies(&tokens, type_name) {
            for (name, fn_body) in fn_bodies_in_tokens(&body) {
                bodies.insert(name, fn_body);
            }
        }
    }
    bodies
}

fn find_struct_file(dir: &Path, name: &str) -> Option<PathBuf> {
    let mut files = Vec::new();
    collect_rs_files_recursive(dir, &mut files).ok()?;
    for file in files {
        let Ok(cleaned) = read_non_test_cleaned(&file) else {
            continue;
        };
        let tokens = tokenize(&cleaned);
        if find_struct_shape(&tokens, name).is_some() {
            return Some(file);
        }
    }
    None
}

fn struct_fields(path: &Path, name: &str) -> Result<BTreeMap<String, String>, String> {
    let cleaned = read_non_test_cleaned(path)?;
    let tokens = tokenize(&cleaned);
    match find_struct_shape(&tokens, name) {
        Some(StructShape::Named(fields)) => Ok(fields),
        Some(StructShape::Tuple) => Err(format!(
            "{}: {name} is a tuple struct, expected named fields",
            path.display()
        )),
        Some(StructShape::Unit) => Err(format!(
            "{}: {name} is a unit struct, expected named fields",
            path.display()
        )),
        None => Err(format!("{}: struct {name} not found", path.display())),
    }
}

fn struct_body_tokens(path: &Path, name: &str) -> Result<Vec<String>, String> {
    let cleaned = read_non_test_cleaned(path)?;
    let tokens = tokenize(&cleaned);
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
            if j < tokens.len()
                && tokens[j] == "{"
                && let Some(end) = matching_close(&tokens, j, "{", "}")
            {
                return Ok(tokens[j + 1..end].to_vec());
            }
            if j < tokens.len()
                && tokens[j] == "("
                && let Some(end) = matching_close(&tokens, j, "(", ")")
            {
                return Ok(tokens[j + 1..end].to_vec());
            }
            if j < tokens.len() && tokens[j] == ";" {
                return Ok(Vec::new());
            }
        }
        i += 1;
    }
    Err(format!("{}: struct {name} not found", path.display()))
}

fn type_last_segment(ty: &str) -> &str {
    ty.rsplit("::").next().unwrap_or(ty)
}

fn simple_type_is(ty: &str, name: &str) -> bool {
    type_last_segment(ty) == name && !ty.contains('<') && !ty.contains('(') && !ty.contains('[')
}

fn option_type_is(ty: &str, inner: &str) -> bool {
    let rest = ty
        .strip_prefix("Option<")
        .or_else(|| ty.split_once("::Option<").map(|(_, rest)| rest));
    let Some(rest) = rest else {
        return false;
    };
    let Some(inner_ty) = rest.strip_suffix('>') else {
        return false;
    };
    simple_type_is(inner_ty, inner)
}

#[derive(Debug, Clone)]
struct UseImport {
    path: Vec<String>,
    name: String,
}

fn parse_use_tree(
    tokens: &[String],
    pos: &mut usize,
    prefix: &mut Vec<String>,
    out: &mut Vec<UseImport>,
) {
    loop {
        if *pos >= tokens.len() {
            return;
        }
        let token = tokens[*pos].as_str();
        match token {
            "{" => {
                *pos += 1;
                loop {
                    if *pos >= tokens.len() {
                        return;
                    }
                    if tokens[*pos] == "}" {
                        *pos += 1;
                        return;
                    }
                    if tokens[*pos] == "," {
                        *pos += 1;
                        continue;
                    }
                    parse_use_tree(tokens, pos, prefix, out);
                }
            }
            "*" => {
                out.push(UseImport {
                    path: prefix.clone(),
                    name: "*".to_string(),
                });
                *pos += 1;
                return;
            }
            "as" => {
                *pos += 1;
                if *pos < tokens.len() {
                    out.push(UseImport {
                        path: prefix.clone(),
                        name: tokens[*pos].clone(),
                    });
                    *pos += 1;
                }
                return;
            }
            "self" => {
                let name = prefix.last().cloned().unwrap_or_default();
                let path = if prefix.is_empty() {
                    Vec::new()
                } else {
                    prefix[..prefix.len() - 1].to_vec()
                };
                out.push(UseImport { path, name });
                *pos += 1;
                return;
            }
            ":" => {
                *pos += 1;
            }
            "," | "}" | ";" => return,
            _ => {
                let ident = tokens[*pos].clone();
                *pos += 1;
                if *pos < tokens.len() && tokens[*pos] == ":" {
                    prefix.push(ident);
                    while *pos < tokens.len() && tokens[*pos] == ":" {
                        *pos += 1;
                    }
                    continue;
                }
                if *pos < tokens.len() && (tokens[*pos] == "{" || tokens[*pos] == "as") {
                    prefix.push(ident);
                    continue;
                }
                out.push(UseImport {
                    path: prefix.clone(),
                    name: ident,
                });
                return;
            }
        }
    }
}

fn parse_use_statements(cleaned: &str) -> Vec<UseImport> {
    let tokens = tokenize(cleaned);
    let mut imports = Vec::new();
    let mut index = 0;
    while index < tokens.len() {
        if tokens[index] == "use" {
            let mut cursor = index + 1;
            let mut prefix = Vec::new();
            parse_use_tree(&tokens, &mut cursor, &mut prefix, &mut imports);
            while cursor < tokens.len() && tokens[cursor] != ";" {
                cursor += 1;
            }
            index = cursor + 1;
        } else {
            index += 1;
        }
    }
    imports
}

fn find_type_definition(root: &Path, name: &str) -> Option<(PathBuf, String)> {
    let mut files = Vec::new();
    collect_rs_files_recursive(&root.join("sdk/src"), &mut files).ok()?;
    for file in files {
        let Ok(cleaned) = read_non_test_cleaned(&file) else {
            continue;
        };
        let tokens = tokenize(&cleaned);
        let found = tokens.windows(2).any(|window| {
            matches!(window[0].as_str(), "struct" | "enum" | "type") && window[1] == name
        });
        if found {
            return Some((file, cleaned));
        }
    }
    None
}

fn fn_names(cleaned: &str) -> BTreeSet<String> {
    let tokens = tokenize(cleaned);
    let mut names = BTreeSet::new();
    let mut i = 0;
    while i + 1 < tokens.len() {
        if tokens[i] == "fn" {
            let name = &tokens[i + 1];
            if is_ident_start(name.as_bytes()[0]) {
                names.insert(name.clone());
            }
        }
        i += 1;
    }
    names
}

fn contains_fn_named(cleaned: &str, name: &str) -> bool {
    fn_names(cleaned).contains(name)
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

fn free_functions(cleaned: &str) -> BTreeSet<String> {
    let tokens = tokenize(cleaned);
    let ranges = impl_ranges(&tokens);
    let mut names = BTreeSet::new();
    let mut i = 0;
    while i + 1 < tokens.len() {
        if tokens[i] == "fn" {
            let name = &tokens[i + 1];
            if is_ident_start(name.as_bytes()[0]) {
                let in_impl = ranges.iter().any(|(start, end)| i > *start && i < *end);
                if !in_impl {
                    names.insert(name.clone());
                }
            }
        }
        i += 1;
    }
    names
}

fn has_repr_i16(tokens: &[String], enum_name: &str) -> bool {
    let mut i = 0;
    while i + 1 < tokens.len() {
        if tokens[i] == "enum" && tokens[i + 1] == enum_name {
            let mut cursor = i;
            while cursor > 0 {
                let prev = cursor - 1;
                if tokens[prev] == "pub" {
                    cursor = prev;
                    continue;
                }
                if tokens[prev] == ")" {
                    let mut depth = 1usize;
                    let mut k = prev;
                    while k > 0 {
                        k -= 1;
                        if tokens[k] == ")" {
                            depth += 1;
                        } else if tokens[k] == "(" {
                            depth -= 1;
                            if depth == 0 {
                                break;
                            }
                        }
                    }
                    if k > 0 && tokens[k - 1] == "pub" {
                        cursor = k - 1;
                        continue;
                    }
                    break;
                }
                if tokens[prev] == "]" {
                    let mut depth = 1usize;
                    let mut k = prev;
                    while k > 0 {
                        k -= 1;
                        if tokens[k] == "]" {
                            depth += 1;
                        } else if tokens[k] == "[" {
                            depth -= 1;
                            if depth == 0 {
                                break;
                            }
                        }
                    }
                    if k > 0 && tokens[k - 1] == "#" {
                        let attr = &tokens[k + 1..prev];
                        if attr.len() == 4
                            && attr[0] == "repr"
                            && attr[1] == "("
                            && attr[2] == "i16"
                            && attr[3] == ")"
                        {
                            return true;
                        }
                        cursor = k - 1;
                        continue;
                    }
                    break;
                }
                break;
            }
        }
        i += 1;
    }
    false
}

fn has_try_from_impl(tokens: &[String], target: &str, sources: &[&str]) -> bool {
    for (header, body) in impl_blocks(tokens) {
        let has_try_from = header.iter().any(|token| token == "TryFrom");
        let has_for = header.iter().any(|token| token == "for");
        let has_target = header.iter().any(|token| token == target);
        if !has_try_from || !has_for || !has_target {
            continue;
        }
        let mut i = 0;
        while i + 4 < header.len() {
            if header[i] == "TryFrom" && header[i + 1] == "<" {
                let mut j = i + 2;
                let mut depth = 1usize;
                let mut source_tokens = Vec::new();
                while j < header.len() && depth > 0 {
                    if header[j] == "<" {
                        depth += 1;
                    } else if header[j] == ">" {
                        depth -= 1;
                        if depth == 0 {
                            break;
                        }
                    }
                    source_tokens.push(header[j].clone());
                    j += 1;
                }
                let source_ok = sources
                    .iter()
                    .any(|source| source_tokens.len() == 1 && source_tokens[0] == *source);
                let for_ok =
                    j + 2 < header.len() && header[j + 1] == "for" && header[j + 2] == target;
                if source_ok && for_ok {
                    let has_try_from_fn = fn_bodies_in_tokens(&body)
                        .iter()
                        .any(|(name, _)| name == "try_from");
                    if has_try_from_fn {
                        return true;
                    }
                }
            }
            i += 1;
        }
    }
    false
}

fn has_from_impl(tokens: &[String], target: &str, source: &str) -> bool {
    for (header, _) in impl_blocks(tokens) {
        let has_from = header
            .iter()
            .any(|token| token == "From" || token == "TryFrom");
        let has_for = header.iter().any(|token| token == "for");
        let has_target = header.iter().any(|token| token == target);
        if !has_from || !has_for || !has_target {
            continue;
        }
        let source_pos = header.iter().position(|token| token == source);
        let for_pos = header.iter().position(|token| token == "for");
        let target_pos = header.iter().position(|token| token == target);
        if let (Some(source_pos), Some(for_pos), Some(target_pos)) =
            (source_pos, for_pos, target_pos)
            && source_pos < for_pos
            && for_pos < target_pos
        {
            return true;
        }
    }
    false
}

fn has_hello_response_builder(root: &Path) -> bool {
    let mut files = Vec::new();
    if collect_rs_files_recursive(&root.join("sdk/src"), &mut files).is_err() {
        return false;
    }
    for file in files {
        let Ok(cleaned) = read_non_test_cleaned(&file) else {
            continue;
        };
        let tokens = tokenize(&cleaned);
        for (header, body) in impl_blocks(&tokens) {
            if !header.iter().any(|token| token == "SidecarCapabilities") {
                continue;
            }
            for sig in parse_fn_signatures_tokens(&body).values() {
                if sig
                    .params
                    .iter()
                    .any(|param| param.contains("HelloResponse"))
                    || sig
                        .ret
                        .as_deref()
                        .is_some_and(|ret| ret.contains("HelloResponse"))
                {
                    return true;
                }
            }
        }
        for sig in parse_fn_signatures_tokens(&tokens).values() {
            let has_hello = sig
                .params
                .iter()
                .any(|param| param.contains("HelloResponse"));
            let has_caps = sig
                .ret
                .as_deref()
                .is_some_and(|ret| ret.contains("SidecarCapabilities"));
            if has_hello && has_caps {
                return true;
            }
        }
    }
    false
}

fn uses_functions_id(cleaned: &str) -> bool {
    let tokens = tokenize(cleaned);
    if tokens.windows(4).any(|window| {
        window[0] == "functions" && window[1] == ":" && window[2] == ":" && window[3] == "id"
    }) {
        return true;
    }
    let imports = parse_use_statements(cleaned);
    let imports_id = imports.iter().any(|import| {
        import.name == "id" && import.path.last().map(String::as_str) == Some("functions")
    });
    imports_id
        && tokens
            .windows(2)
            .any(|window| window[0] == "id" && window[1] == "(")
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

fn known_sql_constants() -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    for (name, value) in [
        ("SQL_CHAR", "1"),
        ("SQL_NUMERIC", "2"),
        ("SQL_DECIMAL", "3"),
        ("SQL_INTEGER", "4"),
        ("SQL_SMALLINT", "5"),
        ("SQL_FLOAT", "6"),
        ("SQL_REAL", "7"),
        ("SQL_DOUBLE", "8"),
        ("SQL_DATETIME", "9"),
        ("SQL_DATE", "9"),
        ("SQL_TIME", "10"),
        ("SQL_TIMESTAMP", "11"),
        ("SQL_VARCHAR", "12"),
        ("SQL_TYPE_DATE", "91"),
        ("SQL_TYPE_TIME", "92"),
        ("SQL_TYPE_TIMESTAMP", "93"),
        ("SQL_LONGVARCHAR", "-1"),
        ("SQL_BINARY", "-2"),
        ("SQL_VARBINARY", "-3"),
        ("SQL_LONGVARBINARY", "-4"),
        ("SQL_BIGINT", "-5"),
        ("SQL_TINYINT", "-6"),
        ("SQL_BIT", "-7"),
        ("SQL_WCHAR", "-8"),
        ("SQL_WVARCHAR", "-9"),
        ("SQL_WLONGVARCHAR", "-10"),
        ("SQL_GUID", "-11"),
        ("SQL_CODE_DATE", "1"),
        ("SQL_CODE_TIME", "2"),
        ("SQL_CODE_TIMESTAMP", "3"),
        ("SQL_NULLABLE", "1"),
        ("SQL_NO_NULLS", "0"),
        ("SQL_NULLABLE_UNKNOWN", "2"),
        ("SQL_TRUE", "1"),
        ("SQL_FALSE", "0"),
        ("SQL_PRED_NONE", "0"),
        ("SQL_PRED_CHAR", "1"),
        ("SQL_PRED_BASIC", "2"),
        ("SQL_SEARCHABLE", "3"),
    ] {
        map.insert(name.to_string(), value.to_string());
    }
    map
}

fn resolve_catalog_value(tokens: &[String], consts: &BTreeMap<String, String>) -> String {
    if tokens.is_empty() {
        return String::new();
    }
    if tokens.len() == 1 {
        let token = &tokens[0];
        if token.starts_with('"') && token.ends_with('"') && token.len() >= 2 {
            return unescape_rust_string(&token[1..token.len() - 1]);
        }
        if token.chars().all(|ch| ch.is_ascii_digit()) {
            return token.clone();
        }
        if let Some(value) = consts.get(token) {
            return value.clone();
        }
        return token.clone();
    }
    if tokens.len() == 2 && tokens[0] == "-" && tokens[1].chars().all(|ch| ch.is_ascii_digit()) {
        return format!("-{}", tokens[1]);
    }
    if tokens[0] == "Some" && tokens[1] == "(" && tokens[tokens.len() - 1] == ")" {
        let inner = resolve_catalog_value(&tokens[2..tokens.len() - 1], consts);
        return format!("Some({inner})");
    }
    if tokens[0] == "None" {
        return "None".to_string();
    }
    tokens.join("")
}

fn split_top_level(tokens: &[String], separator: &str) -> Vec<Vec<String>> {
    let mut parts = Vec::new();
    let mut current = Vec::new();
    let mut paren = 0usize;
    let mut bracket = 0usize;
    let mut brace = 0usize;
    let mut angle = 0usize;
    for token in tokens {
        match token.as_str() {
            "(" => paren += 1,
            ")" => paren = paren.saturating_sub(1),
            "[" => bracket += 1,
            "]" => bracket = bracket.saturating_sub(1),
            "{" => brace += 1,
            "}" => brace = brace.saturating_sub(1),
            "<" => angle += 1,
            ">" => angle = angle.saturating_sub(1),
            _ => {}
        }
        if token == separator && paren == 0 && bracket == 0 && brace == 0 && angle == 0 {
            parts.push(std::mem::take(&mut current));
        } else {
            current.push(token.clone());
        }
    }
    if !current.is_empty() {
        parts.push(current);
    }
    parts
}

struct ParsedRow {
    fields: BTreeMap<String, String>,
    uses_charlike: bool,
}

fn parse_type_row_literal(
    tokens: &[String],
    consts: &BTreeMap<String, String>,
) -> Result<ParsedRow, String> {
    if tokens.len() < 3 || (tokens[0] != "TypeRow" && tokens[0] != "Self") || tokens[1] != "{" {
        return Err(format!(
            "type_info.rs: expected a TypeRow {{ ... }} literal, found {}",
            tokens.join(" ")
        ));
    }
    let Some(end) = matching_close(tokens, 1, "{", "}") else {
        return Err("type_info.rs: TypeRow literal is not closed".to_string());
    };
    let inner = &tokens[2..end];
    let mut fields = BTreeMap::new();
    let mut uses_charlike = false;
    for part in split_top_level(inner, ",") {
        if part.is_empty() {
            continue;
        }
        if part.len() >= 2 && part[0] == "." && part[1] == "." {
            let rest = &part[2..];
            let is_charlike = rest.len() == 4
                && (rest[0] == "TypeRow" || rest[0] == "Self")
                && rest[1] == ":"
                && rest[2] == ":"
                && rest[3] == "CHARLIKE";
            if is_charlike {
                uses_charlike = true;
            } else {
                return Err(format!(
                    "type_info.rs: unexpected base update `{}`",
                    part.join(" ")
                ));
            }
            continue;
        }
        let Some(colon) = part.iter().position(|token| token == ":") else {
            return Err(format!(
                "type_info.rs: expected a named field, found `{}`",
                part.join(" ")
            ));
        };
        let name = part[..colon].join("");
        let value = resolve_catalog_value(&part[colon + 1..], consts);
        fields.insert(name, value);
    }
    Ok(ParsedRow {
        fields,
        uses_charlike,
    })
}

fn parse_charlike(
    tokens: &[String],
    consts: &BTreeMap<String, String>,
) -> Result<BTreeMap<String, String>, String> {
    let mut i = 0;
    while i + 1 < tokens.len() {
        if tokens[i] == "const" && tokens[i + 1] == "CHARLIKE" {
            let mut j = i + 2;
            while j < tokens.len() && tokens[j] != "=" && tokens[j] != ";" {
                j += 1;
            }
            if j >= tokens.len() || tokens[j] != "=" {
                return Err("type_info.rs: const CHARLIKE has no initializer".to_string());
            }
            let mut k = j + 1;
            while k < tokens.len() && tokens[k] != "{" && tokens[k] != ";" {
                k += 1;
            }
            if k >= tokens.len() || tokens[k] != "{" {
                return Err("type_info.rs: const CHARLIKE is not a struct literal".to_string());
            }
            let Some(end) = matching_close(tokens, k, "{", "}") else {
                return Err("type_info.rs: const CHARLIKE literal is not closed".to_string());
            };
            let inner = &tokens[k + 1..end];
            let mut fields = BTreeMap::new();
            for part in split_top_level(inner, ",") {
                if part.is_empty() {
                    continue;
                }
                let Some(colon) = part.iter().position(|token| token == ":") else {
                    continue;
                };
                let name = part[..colon].join("");
                let value = resolve_catalog_value(&part[colon + 1..], consts);
                fields.insert(name, value);
            }
            return Ok(fields);
        }
        i += 1;
    }
    Err("type_info.rs: const CHARLIKE not found".to_string())
}

fn parse_basic_rows(
    tokens: &[String],
    consts: &BTreeMap<String, String>,
) -> Result<Vec<ParsedRow>, String> {
    let mut i = 0;
    let mut array_start = None;
    while i + 1 < tokens.len() {
        if tokens[i] == "const" && tokens[i + 1] == "BASIC" {
            let mut j = i + 2;
            let mut bracket = 0usize;
            let mut paren = 0usize;
            let mut brace = 0usize;
            let mut angle = 0usize;
            while j < tokens.len() {
                match tokens[j].as_str() {
                    "[" => bracket += 1,
                    "]" => bracket = bracket.saturating_sub(1),
                    "(" => paren += 1,
                    ")" => paren = paren.saturating_sub(1),
                    "{" => brace += 1,
                    "}" => brace = brace.saturating_sub(1),
                    "<" => angle += 1,
                    ">" => angle = angle.saturating_sub(1),
                    "=" | ";" if bracket == 0 && paren == 0 && brace == 0 && angle == 0 => break,
                    _ => {}
                }
                j += 1;
            }
            if j < tokens.len() && tokens[j] == "=" {
                let mut k = j + 1;
                while k < tokens.len() && tokens[k] != "[" && tokens[k] != ";" {
                    k += 1;
                }
                if k < tokens.len() && tokens[k] == "[" {
                    array_start = Some(k);
                    break;
                }
            }
        }
        i += 1;
    }
    let Some(array_start) = array_start else {
        return Err("type_info.rs: const BASIC array not found".to_string());
    };
    let Some(array_end) = matching_close(tokens, array_start, "[", "]") else {
        return Err("type_info.rs: const BASIC array is not closed".to_string());
    };
    let inner = &tokens[array_start + 1..array_end];
    let mut rows = Vec::new();
    for element in split_top_level(inner, ",") {
        if element.is_empty() {
            continue;
        }
        rows.push(parse_type_row_literal(&element, consts)?);
    }
    Ok(rows)
}

fn has_basic_const_type(tokens: &[String]) -> bool {
    let mut i = 0;
    while i + 1 < tokens.len() {
        if tokens[i] == "const" && tokens[i + 1] == "BASIC" {
            let rest = &tokens[i + 2..];
            if rest.len() >= 6
                && rest[0] == ":"
                && rest[1] == "["
                && rest[2] == "TypeRow"
                && rest[3] == ";"
                && rest[4] == "18"
                && rest[5] == "]"
            {
                return true;
            }
        }
        i += 1;
    }
    false
}

fn collect_simple_consts(tokens: &[String]) -> BTreeMap<String, String> {
    let mut consts = BTreeMap::new();
    let mut i = 0;
    while i + 1 < tokens.len() {
        if tokens[i] == "const" {
            let name = tokens[i + 1].clone();
            let mut j = i + 2;
            let mut depth = 0usize;
            let mut eq = None;
            while j < tokens.len() {
                match tokens[j].as_str() {
                    "(" | "[" | "{" | "<" => depth += 1,
                    ")" | "]" | "}" | ">" => depth = depth.saturating_sub(1),
                    "=" if depth == 0 => {
                        eq = Some(j);
                        break;
                    }
                    ";" if depth == 0 => break,
                    _ => {}
                }
                j += 1;
            }
            if let Some(eq) = eq {
                let mut k = eq + 1;
                let mut depth = 0usize;
                while k < tokens.len() {
                    match tokens[k].as_str() {
                        "(" | "[" | "{" | "<" => depth += 1,
                        ")" | "]" | "}" | ">" => depth = depth.saturating_sub(1),
                        ";" if depth == 0 => break,
                        _ => {}
                    }
                    k += 1;
                }
                let value_tokens = &tokens[eq + 1..k];
                if !value_tokens.iter().any(|token| token == "{") {
                    let resolved = resolve_catalog_value(value_tokens, &BTreeMap::new());
                    consts.insert(name, resolved);
                }
                i = k + 1;
                continue;
            }
        }
        i += 1;
    }
    consts
}

#[test]
fn ctype_and_sqltype_enums_replace_parallel_lists() {
    let root = repo_root();
    let mut failures = Vec::new();
    let mut files = Vec::new();
    if let Err(error) = collect_rs_files_recursive(&root.join("sdk/src"), &mut files) {
        failures.push(error);
    }

    match find_type_definition(&root, "CType") {
        Some((path, cleaned)) => {
            let tokens = tokenize(&cleaned);
            if find_enum_variants(&tokens, "CType").is_none() {
                failures.push(format!(
                    "{}: CType must be an enum",
                    path.strip_prefix(&root).unwrap_or(&path).display()
                ));
            }
            if !has_repr_i16(&tokens, "CType") {
                failures.push("CType must carry #[repr(i16)]".to_string());
            }
            if !has_try_from_impl(&tokens, "CType", &["i16", "SQLSMALLINT"]) {
                failures.push(
                    "CType must implement `TryFrom<i16>` (or `TryFrom<SQLSMALLINT>`)".to_string(),
                );
            }
            let bodies = fn_bodies_in_impls(&files, "CType");
            for method in ["size", "is_character", "normalized"] {
                match bodies.get(method) {
                    Some(body) => {
                        let has_wildcard = body
                            .windows(3)
                            .any(|window| window[0] == "_" && window[1] == "=" && window[2] == ">")
                            || body
                                .windows(2)
                                .any(|window| window[0] == "_" && window[1] == "if");
                        if has_wildcard {
                            failures.push(format!(
                                "CType::{method} must be exhaustive (no `_` wildcard arm)"
                            ));
                        }
                    }
                    None => failures.push(format!("CType must define `{method}`")),
                }
            }
        }
        None => failures.push("sdk/src must define `enum CType`".to_string()),
    }

    match find_type_definition(&root, "SqlType") {
        Some((path, cleaned)) => {
            let tokens = tokenize(&cleaned);
            if find_enum_variants(&tokens, "SqlType").is_none() {
                failures.push(format!(
                    "{}: SqlType must be an enum",
                    path.strip_prefix(&root).unwrap_or(&path).display()
                ));
            }
        }
        None => failures.push("sdk/src must define `enum SqlType`".to_string()),
    }

    for file in &files {
        match read_non_test_cleaned(file) {
            Ok(cleaned) => {
                let free = free_functions(&cleaned);
                for name in OLD_PARALLEL_FUNCTIONS {
                    if free.contains(name) {
                        failures.push(format!(
                            "{}: free function `{name}` must be replaced by CType/SqlType",
                            file.strip_prefix(&root).unwrap_or(file).display()
                        ));
                    }
                }
            }
            Err(error) => failures.push(error),
        }
    }

    let to_c_path = root.join("sdk/src/odbc/convert/to_c.rs");
    match read_non_test_cleaned(&to_c_path) {
        Ok(cleaned) => {
            let tokens = tokenize(&cleaned);
            let has_guard = tokens
                .windows(2)
                .any(|window| window[0] == "debug_assert" && window[1] == "!")
                && tokens
                    .windows(2)
                    .any(|window| window[0] == "c_type_size" && window[1] == "(");
            if has_guard {
                failures.push(
                    "sdk/src/odbc/convert/to_c.rs must not keep the debug_assert!(c_type_size(...)) guard"
                        .to_string(),
                );
            }
        }
        Err(error) => failures.push(error),
    }

    assert!(
        failures.is_empty(),
        "CType/SqlType enums:\n{}",
        failures.join("\n")
    );
}

#[test]
fn sidecar_capabilities_value_object_and_cursor_capabilities() {
    let root = repo_root();
    let mut failures = Vec::new();
    let mut files = Vec::new();
    if let Err(error) = collect_rs_files_recursive(&root.join("sdk/src"), &mut files) {
        failures.push(error);
    }
    let mut holds_capabilities = false;

    match find_type_definition(&root, "SidecarCapabilities") {
        Some((path, cleaned)) => {
            let tokens = tokenize(&cleaned);
            match find_struct_shape(&tokens, "SidecarCapabilities") {
                Some(StructShape::Named(fields)) => {
                    if !fields.values().any(|ty| ty.contains("FunctionBitmap")) {
                        failures.push(
                            "SidecarCapabilities must hold the unimplemented set as a FunctionBitmap"
                                .to_string(),
                        );
                    }
                }
                _ => failures.push(format!(
                    "{}: SidecarCapabilities must be a named-field struct",
                    path.strip_prefix(&root).unwrap_or(&path).display()
                )),
            }
            if !has_from_impl(&tokens, "SidecarCapabilities", "HelloResponse")
                && !has_hello_response_builder(&root)
            {
                failures.push(
                    "SidecarCapabilities must be built from HelloResponse (From/TryFrom or a builder)"
                        .to_string(),
                );
            }
        }
        None => failures.push("sdk/src must define `SidecarCapabilities`".to_string()),
    }

    if find_type_definition(&root, "FunctionBitmap").is_none() {
        failures.push("sdk/src must define `FunctionBitmap`".to_string());
    }

    let mut uses_id = false;
    for file in &files {
        if let Ok(cleaned) = read_non_test_cleaned(file)
            && uses_functions_id(&cleaned)
        {
            uses_id = true;
            break;
        }
    }
    if !uses_id {
        failures.push(
            "the unimplemented-function bitmap must be built through `functions::id`".to_string(),
        );
    }

    match find_struct_file(&root.join("sdk/src"), "Sidecar") {
        Some(path) => {
            match struct_fields(&path, "Sidecar") {
                Ok(fields) => {
                    for (name, ty) in &fields {
                        if name.starts_with("supports_") && ty.contains("AtomicBool") {
                            failures.push(format!(
                                "Sidecar must not keep `{name}: {ty}`; capabilities belong in SidecarCapabilities"
                            ));
                        }
                        if name == "unimplemented_functions"
                            && (ty.contains("Mutex") || ty.contains("Vec"))
                        {
                            failures.push(format!(
                                "Sidecar must not keep `unimplemented_functions: {ty}`; use FunctionBitmap"
                            ));
                        }
                    }
                }
                Err(error) => failures.push(error),
            }
            match struct_body_tokens(&path, "Sidecar") {
                Ok(body) => {
                    if body.iter().any(|token| token == "SidecarCapabilities") {
                        holds_capabilities = true;
                    }
                }
                Err(error) => failures.push(error),
            }
            let methods = methods_in_impls(&files, "Sidecar");
            for name in methods.keys() {
                if name.starts_with("set_supports_") || name.starts_with("supports_") {
                    failures.push(format!("Sidecar must not keep capability method `{name}`"));
                }
                if matches!(
                    name.as_str(),
                    "set_unimplemented_functions"
                        | "unimplemented_functions"
                        | "set_auth_capabilities"
                ) {
                    failures.push(format!("Sidecar must not keep capability method `{name}`"));
                }
            }
        }
        None => failures.push("sdk/src must define `struct Sidecar`".to_string()),
    }

    match find_struct_file(&root.join("sdk/src"), "Session") {
        Some(path) => {
            match struct_fields(&path, "Session") {
                Ok(fields) => {
                    for (name, ty) in &fields {
                        if name.starts_with("supports_") && ty.contains("AtomicBool") {
                            failures.push(format!(
                                "Session must not keep `{name}: {ty}`; capabilities belong in SidecarCapabilities"
                            ));
                        }
                    }
                }
                Err(error) => failures.push(error),
            }
            match struct_body_tokens(&path, "Session") {
                Ok(body) => {
                    if body.iter().any(|token| token == "SidecarCapabilities") {
                        holds_capabilities = true;
                    }
                }
                Err(error) => failures.push(error),
            }
            let methods = methods_in_impls(&files, "Session");
            for name in ["set_supports_cancel", "supports_cancel"] {
                if methods.contains_key(name) {
                    failures.push(format!("Session must not keep capability method `{name}`"));
                }
            }
        }
        None => failures.push("sdk/src must define `struct Session`".to_string()),
    }

    if !holds_capabilities {
        failures.push("Sidecar or Session must hold a SidecarCapabilities value".to_string());
    }

    let env_path = root.join("sdk/src/odbc/handles/env.rs");
    match read_non_test_cleaned(&env_path) {
        Ok(cleaned) => {
            let names = fn_names(&cleaned);
            for name in ENV_CAPABILITY_WRAPPERS {
                if names.contains(name) {
                    failures.push(format!(
                        "sdk/src/odbc/handles/env.rs must not re-wrap `{name}`"
                    ));
                }
            }
        }
        Err(error) => failures.push(error),
    }

    match find_type_definition(&root, "CursorCapabilities") {
        Some((path, cleaned)) => {
            let tokens = tokenize(&cleaned);
            match find_struct_shape(&tokens, "CursorCapabilities") {
                Some(StructShape::Named(fields)) => {
                    let expected = ["static_cursor", "bookmarks", "set_pos"];
                    if fields.len() != expected.len() {
                        failures.push(format!(
                            "CursorCapabilities must have exactly static_cursor, bookmarks, set_pos; found {:?}",
                            fields.keys().collect::<Vec<_>>()
                        ));
                    }
                    for name in expected {
                        match fields.get(name) {
                            Some(ty) if simple_type_is(ty, "bool") => {}
                            Some(ty) => failures.push(format!(
                                "CursorCapabilities::{name} must be bool, found `{ty}`"
                            )),
                            None => failures
                                .push(format!("CursorCapabilities must define `{name}: bool`")),
                        }
                    }
                }
                _ => failures.push(format!(
                    "{}: CursorCapabilities must be a named-field struct",
                    path.strip_prefix(&root).unwrap_or(&path).display()
                )),
            }
        }
        None => failures.push("sdk/src must define `CursorCapabilities`".to_string()),
    }

    match find_struct_file(&root.join("sdk/src"), "StatementAttributes") {
        Some(_path) => {
            let methods = methods_in_impls(&files, "StatementAttributes");
            match methods.get("set") {
                Some(sig) => {
                    if sig.params.len() != 4 {
                        failures.push(format!(
                            "StatementAttributes::set must take 4 parameters (attr, value, caps, cursor), found {}",
                            sig.params.len()
                        ));
                    } else {
                        if !simple_type_is(&sig.params[2], "CursorCapabilities") {
                            failures.push(format!(
                                "StatementAttributes::set third parameter must be CursorCapabilities, found `{}`",
                                sig.params[2]
                            ));
                        }
                        if !simple_type_is(&sig.params[3], "bool") {
                            failures.push(format!(
                                "StatementAttributes::set fourth parameter must be bool, found `{}`",
                                sig.params[3]
                            ));
                        }
                    }
                }
                None => failures.push(
                    "StatementAttributes must define `set(attr, value, caps: CursorCapabilities, cursor)`"
                        .to_string(),
                ),
            }
        }
        None => failures.push("sdk/src must define `struct StatementAttributes`".to_string()),
    }

    for file in &files {
        if let Ok(cleaned) = read_non_test_cleaned(file) {
            for name in TELESCOPING_SET_METHODS {
                if contains_fn_named(&cleaned, name) {
                    failures.push(format!(
                        "{}: telescoping method `{name}` must be replaced by StatementAttributes::set",
                        file.strip_prefix(&root).unwrap_or(file).display()
                    ));
                }
            }
        }
    }

    assert!(
        failures.is_empty(),
        "SidecarCapabilities/CursorCapabilities:\n{}",
        failures.join("\n")
    );
}

#[test]
fn descriptor_record_binding_and_role() {
    let root = repo_root();
    let mut failures = Vec::new();
    let mut files = Vec::new();
    if let Err(error) = collect_rs_files_recursive(&root.join("sdk/src"), &mut files) {
        failures.push(error);
    }

    match find_type_definition(&root, "RecordBinding") {
        Some((path, cleaned)) => {
            let tokens = tokenize(&cleaned);
            match find_enum_variants(&tokens, "RecordBinding") {
                Some(variants) => {
                    if variants.len() != 3 {
                        failures.push(format!(
                            "RecordBinding must have exactly None, Column, Parameter; found {:?}",
                            variants.keys().collect::<Vec<_>>()
                        ));
                    }
                    match variants.get("None") {
                        Some(payload) if payload.is_empty() => {}
                        Some(_) => {
                            failures.push("RecordBinding::None must be a unit variant".to_string())
                        }
                        None => failures.push("RecordBinding must define `None`".to_string()),
                    }
                    match variants.get("Column") {
                        Some(payload) if payload.len() == 1 && payload[0] == "ColumnBinding" => {}
                        Some(payload) => failures.push(format!(
                            "RecordBinding::Column must carry ColumnBinding, found `{}`",
                            payload.join(" ")
                        )),
                        None => failures
                            .push("RecordBinding must define `Column(ColumnBinding)`".to_string()),
                    }
                    match variants.get("Parameter") {
                        Some(payload) if payload.len() == 1 && payload[0] == "ParameterBinding" => {
                        }
                        Some(payload) => failures.push(format!(
                            "RecordBinding::Parameter must carry ParameterBinding, found `{}`",
                            payload.join(" ")
                        )),
                        None => failures.push(
                            "RecordBinding must define `Parameter(ParameterBinding)`".to_string(),
                        ),
                    }
                }
                None => failures.push(format!(
                    "{}: RecordBinding must be an enum",
                    path.strip_prefix(&root).unwrap_or(&path).display()
                )),
            }
        }
        None => failures.push("sdk/src must define `enum RecordBinding`".to_string()),
    }

    match find_struct_file(&root.join("sdk/src"), "DescriptorRecord") {
        Some(path) => match struct_fields(&path, "DescriptorRecord") {
            Ok(fields) => {
                for (name, ty) in &fields {
                    if option_type_is(ty, "ColumnBinding") {
                        failures.push(format!(
                            "DescriptorRecord must not keep `{name}: {ty}`; use RecordBinding"
                        ));
                    }
                    if option_type_is(ty, "ParameterBinding") {
                        failures.push(format!(
                            "DescriptorRecord must not keep `{name}: {ty}`; use RecordBinding"
                        ));
                    }
                }
                if !fields
                    .values()
                    .any(|ty| simple_type_is(ty, "RecordBinding"))
                {
                    failures.push("DescriptorRecord must hold a `RecordBinding` field".to_string());
                }
            }
            Err(error) => failures.push(error),
        },
        None => failures.push("sdk/src must define `struct DescriptorRecord`".to_string()),
    }

    match find_type_definition(&root, "DescriptorRole") {
        Some((path, cleaned)) => {
            let tokens = tokenize(&cleaned);
            match find_enum_variants(&tokens, "DescriptorRole") {
                Some(variants) => {
                    if variants.len() != 2 {
                        failures.push(format!(
                            "DescriptorRole must have exactly Implicit and Explicit; found {:?}",
                            variants.keys().collect::<Vec<_>>()
                        ));
                    }
                    match variants.get("Implicit") {
                        Some(payload) if payload.len() == 1 && payload[0] == "DescriptorKind" => {}
                        Some(payload) => failures.push(format!(
                            "DescriptorRole::Implicit must carry DescriptorKind, found `{}`",
                            payload.join(" ")
                        )),
                        None => failures.push(
                            "DescriptorRole must define `Implicit(DescriptorKind)`".to_string(),
                        ),
                    }
                    match variants.get("Explicit") {
                        Some(payload) if payload.is_empty() => {}
                        Some(_) => failures
                            .push("DescriptorRole::Explicit must be a unit variant".to_string()),
                        None => failures.push("DescriptorRole must define `Explicit`".to_string()),
                    }
                }
                None => failures.push(format!(
                    "{}: DescriptorRole must be an enum",
                    path.strip_prefix(&root).unwrap_or(&path).display()
                )),
            }
        }
        None => failures.push("sdk/src must define `enum DescriptorRole`".to_string()),
    }

    match find_struct_file(&root.join("sdk/src"), "Descriptor") {
        Some(path) => {
            match struct_fields(&path, "Descriptor") {
                Ok(fields) => {
                    match fields.get("kind") {
                        Some(ty) if simple_type_is(ty, "DescriptorRole") => {}
                        Some(ty) => failures.push(format!(
                            "Descriptor.kind must be DescriptorRole, found `{ty}`"
                        )),
                        None => failures
                            .push("Descriptor must define `kind: DescriptorRole`".to_string()),
                    }
                    for (name, ty) in &fields {
                        if option_type_is(ty, "DescriptorKind") {
                            failures.push(format!(
                                "Descriptor must not keep `{name}: {ty}`; use DescriptorRole"
                            ));
                        }
                    }
                }
                Err(error) => failures.push(error),
            }
            let methods = methods_in_impls(&files, "Descriptor");
            match methods.get("require_writable") {
                Some(sig) => {
                    if sig.params.len() != 1 {
                        failures.push(format!(
                            "Descriptor::require_writable must take one field parameter, found {}",
                            sig.params.len()
                        ));
                    } else {
                        let ty = &sig.params[0];
                        let ok = ["SQLUSMALLINT", "SQLSMALLINT", "u16", "i16"]
                            .iter()
                            .any(|name| simple_type_is(ty, name));
                        if !ok {
                            failures.push(format!(
                                "Descriptor::require_writable field parameter must be a SQLUSMALLINT/SQLSMALLINT, found `{ty}`"
                            ));
                        }
                    }
                }
                None => {
                    failures.push("Descriptor must define `require_writable(field)`".to_string())
                }
            }
            let bodies = fn_bodies_in_impls(&files, "Descriptor");
            match bodies.get("set_field") {
                Some(body) => {
                    if !body.iter().any(|token| token == "require_writable") {
                        failures
                            .push("Descriptor::set_field must call require_writable".to_string());
                    }
                }
                None => failures.push("Descriptor must define `set_field`".to_string()),
            }
        }
        None => failures.push("sdk/src must define `struct Descriptor`".to_string()),
    }

    assert!(
        failures.is_empty(),
        "RecordBinding/DescriptorRole:\n{}",
        failures.join("\n")
    );
}

#[test]
fn type_info_basic_table_is_named_field_const() {
    let root = repo_root();
    let mut failures = Vec::new();
    let path = root.join("sdk/src/odbc/type_info.rs");

    let cleaned = match read_non_test_comments_only(&path) {
        Ok(cleaned) => cleaned,
        Err(error) => {
            failures.push(error);
            String::new()
        }
    };
    let tokens = tokenize_with_strings(&cleaned);

    if find_struct_shape(&tokens, "TypeRow").is_none() {
        failures.push("type_info.rs must define `struct TypeRow`".to_string());
    }
    if !has_basic_const_type(&tokens) {
        failures.push("type_info.rs must define `const BASIC: [TypeRow; 18]`".to_string());
    }

    let mut consts = known_sql_constants();
    for (name, value) in collect_simple_consts(&tokens) {
        consts.insert(name, value);
    }

    let charlike = match parse_charlike(&tokens, &consts) {
        Ok(fields) => Some(fields),
        Err(error) => {
            failures.push(error);
            None
        }
    };

    match parse_basic_rows(&tokens, &consts) {
        Ok(rows) => {
            if rows.len() != EXPECTED_CATALOG.len() {
                failures.push(format!(
                    "const BASIC must have {} rows, found {}",
                    EXPECTED_CATALOG.len(),
                    rows.len()
                ));
            }
            for (index, row) in rows.iter().enumerate() {
                if !row.uses_charlike {
                    failures.push(format!(
                        "const BASIC row {} must use `..TypeRow::CHARLIKE`",
                        index + 1
                    ));
                }
                let Some(charlike) = &charlike else {
                    continue;
                };
                let mut merged = charlike.clone();
                for (name, value) in &row.fields {
                    merged.insert(name.clone(), value.clone());
                }
                let Some((type_name, data_type, column_size, literal_prefix)) =
                    EXPECTED_CATALOG.get(index)
                else {
                    continue;
                };
                for (field, expected) in [
                    ("type_name", *type_name),
                    ("data_type", *data_type),
                    ("column_size", *column_size),
                    ("literal_prefix", *literal_prefix),
                ] {
                    match merged.get(field) {
                        Some(actual) if actual == expected => {}
                        Some(actual) => failures.push(format!(
                            "const BASIC row {} `{field}`: expected `{expected}`, found `{actual}`",
                            index + 1
                        )),
                        None => failures.push(format!(
                            "const BASIC row {} is missing `{field}` (expected `{expected}`)",
                            index + 1
                        )),
                    }
                }
            }
        }
        Err(error) => failures.push(error),
    }

    let non_test = match read_non_test_cleaned(&path) {
        Ok(cleaned) => cleaned,
        Err(error) => {
            failures.push(error);
            String::new()
        }
    };
    let clean_tokens = tokenize(&non_test);
    if free_functions(&non_test).contains("basic") {
        failures
            .push("type_info.rs must not keep the 14-argument `fn basic(..)` helper".to_string());
    }
    if clean_tokens
        .windows(2)
        .any(|window| window[0] == "basic" && window[1] == "(")
    {
        failures.push(
            "type_info.rs must not keep the `basic(..)` call list; use the BASIC table".to_string(),
        );
    }
    match fn_bodies_in_tokens(&clean_tokens)
        .into_iter()
        .find(|(name, _)| name == "get_type_info")
    {
        Some((_, body)) => {
            if !body.iter().any(|token| token == "BASIC") {
                failures.push("get_type_info must read the BASIC table".to_string());
            }
        }
        None => failures.push("type_info.rs must define `get_type_info`".to_string()),
    }

    assert!(
        failures.is_empty(),
        "type_info BASIC table:\n{}",
        failures.join("\n")
    );
}
