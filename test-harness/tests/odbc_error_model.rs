//! Red contract tests for the ODBC error model spec
//! (`docs/test-specs/phase-11/odbc-error-model.md`).
//!
//! These read the repository tree directly. They fail on the pre-refactor tree
//! and pass once the coder introduces `OdbcError`, `SqlOk`, `Fate`, the new
//! `finish`, `EnvReady`, `classify`/`EstablishOutcome`, and typed error sources.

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

fn find_struct_body(tokens: &[String], name: &str) -> Option<Vec<String>> {
    let mut i = 0;
    while i + 1 < tokens.len() {
        if tokens[i] == "struct" && tokens[i + 1] == name {
            let mut j = i + 2;
            while j < tokens.len() && tokens[j] != "{" && tokens[j] != ";" && tokens[j] != "(" {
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

/// Split tokens at top-level `separator`, respecting `()`, `[]`, `{}`, and
/// `<>` nesting. `->` does not close an angle bracket.
fn split_top_level(tokens: &[String], separator: &str) -> Vec<Vec<String>> {
    let mut parts = Vec::new();
    let mut current = Vec::new();
    let mut paren = 0usize;
    let mut bracket = 0usize;
    let mut brace = 0usize;
    let mut angle = 0usize;
    for (index, token) in tokens.iter().enumerate() {
        let previous = if index > 0 {
            tokens[index - 1].as_str()
        } else {
            ""
        };
        match token.as_str() {
            "(" => paren += 1,
            ")" => paren = paren.saturating_sub(1),
            "[" => bracket += 1,
            "]" => bracket = bracket.saturating_sub(1),
            "{" => brace += 1,
            "}" => brace = brace.saturating_sub(1),
            "<" => angle += 1,
            ">" if previous != "-" => angle = angle.saturating_sub(1),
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

fn skip_leading_attributes(part: &[String]) -> usize {
    let mut index = 0;
    while index < part.len() && part[index] == "#" {
        if index + 1 < part.len()
            && part[index + 1] == "["
            && let Some(close) = matching_close(part, index + 1, "[", "]")
        {
            index = close + 1;
            continue;
        }
        break;
    }
    index
}

fn parse_enum_variants(tokens: &[String], name: &str) -> Option<Vec<(String, Vec<String>)>> {
    let body = find_enum_body(tokens, name)?;
    let mut variants = Vec::new();
    for part in split_top_level(&body, ",") {
        let index = skip_leading_attributes(&part);
        if index >= part.len() {
            continue;
        }
        let variant_name = part[index].clone();
        let payload = part[index + 1..].to_vec();
        variants.push((variant_name, payload));
    }
    Some(variants)
}

fn parse_struct_fields(tokens: &[String], name: &str) -> Option<Vec<(String, Vec<String>)>> {
    let body = find_struct_body(tokens, name)?;
    let mut fields = Vec::new();
    for part in split_top_level(&body, ",") {
        let mut index = skip_leading_attributes(&part);
        if index < part.len() && part[index] == "pub" {
            index += 1;
            if index < part.len()
                && part[index] == "("
                && let Some(close) = matching_close(&part, index, "(", ")")
            {
                index = close + 1;
            }
        }
        if index >= part.len() {
            continue;
        }
        let field_name = part[index].clone();
        index += 1;
        if index < part.len() && part[index] == ":" {
            let field_type = part[index + 1..].to_vec();
            fields.push((field_name, field_type));
        }
    }
    Some(fields)
}

fn enum_variants_across(
    files: &[(PathBuf, Vec<String>)],
    name: &str,
) -> Option<Vec<(String, Vec<String>)>> {
    for (_path, tokens) in files {
        if let Some(variants) = parse_enum_variants(tokens, name) {
            return Some(variants);
        }
    }
    None
}

fn struct_fields_across(
    files: &[(PathBuf, Vec<String>)],
    name: &str,
) -> Option<Vec<(String, Vec<String>)>> {
    for (_path, tokens) in files {
        if let Some(fields) = parse_struct_fields(tokens, name) {
            return Some(fields);
        }
    }
    None
}

fn find_variant<'a>(variants: &'a [(String, Vec<String>)], name: &str) -> Option<&'a [String]> {
    variants
        .iter()
        .find(|(variant, _)| variant == name)
        .map(|(_, payload)| payload.as_slice())
}

fn struct_field_type<'a>(fields: &'a [(String, Vec<String>)], name: &str) -> Option<&'a [String]> {
    fields
        .iter()
        .find(|(field, _)| field == name)
        .map(|(_, field_type)| field_type.as_slice())
}

fn type_last_ident(tokens: &[String]) -> Option<&str> {
    tokens.iter().rev().find_map(|token| {
        let bytes = token.as_bytes();
        if !bytes.is_empty() && is_ident_start(bytes[0]) {
            Some(token.as_str())
        } else {
            None
        }
    })
}

fn payload_contains_ident(payload: &[String], name: &str) -> bool {
    payload.iter().any(|token| token == name)
}

fn payload_is_string(payload: &[String]) -> bool {
    payload.iter().any(|token| token == "String")
}

fn payload_has_source(payload: &[String]) -> bool {
    payload
        .iter()
        .any(|token| token == "source" || token == "from")
}

fn has_struct_or_enum(tokens: &[String], name: &str) -> bool {
    tokens
        .windows(2)
        .any(|window| matches!(window[0].as_str(), "struct" | "enum") && window[1] == name)
}

fn has_from_impl(tokens: &[String], source: &str, target: &str) -> bool {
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
            if j < tokens.len() && tokens[j] == "From" {
                j += 1;
                if j < tokens.len()
                    && tokens[j] == "<"
                    && let Some(close) = matching_close(tokens, j, "<", ">")
                {
                    let inner = &tokens[j + 1..close];
                    let source_ok = type_last_ident(inner) == Some(source);
                    j = close + 1;
                    if source_ok && j < tokens.len() && tokens[j] == "for" {
                        j += 1;
                        let mut k = j;
                        while k < tokens.len() && tokens[k] != "{" && tokens[k] != "where" {
                            k += 1;
                        }
                        if type_last_ident(&tokens[j..k]) == Some(target) {
                            return true;
                        }
                    }
                }
            }
        }
        i += 1;
    }
    false
}

fn contains_result_type(tokens: &[String], ok: &str, err: &str) -> bool {
    let mut i = 0;
    while i + 1 < tokens.len() {
        if tokens[i] == "Result"
            && tokens[i + 1] == "<"
            && let Some(close) = matching_close(tokens, i + 1, "<", ">")
        {
            let inner = &tokens[i + 2..close];
            let parts = split_top_level(inner, ",");
            if parts.len() == 2
                && type_last_ident(&parts[0]) == Some(ok)
                && type_last_ident(&parts[1]) == Some(err)
            {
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
    ret: Vec<String>,
}

fn parse_fn_at(tokens: &[String], fn_index: usize) -> Option<FnSig> {
    if tokens.get(fn_index).map(String::as_str) != Some("fn") {
        return None;
    }
    let mut j = fn_index + 2;
    if j < tokens.len() && tokens[j] == "<" {
        let close = matching_close(tokens, j, "<", ">")?;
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
    Some(FnSig { params, ret })
}

fn find_fn_defs(tokens: &[String], name: &str) -> Vec<(FnSig, Vec<String>)> {
    let mut defs = Vec::new();
    let mut i = 0;
    while i + 1 < tokens.len() {
        if tokens[i] == "fn"
            && tokens[i + 1] == name
            && let Some(sig) = parse_fn_at(tokens, i)
        {
            let mut j = i + 2;
            if j < tokens.len()
                && tokens[j] == "<"
                && let Some(close) = matching_close(tokens, j, "<", ">")
            {
                j = close + 1;
            }
            if j < tokens.len()
                && tokens[j] == "("
                && let Some(close) = matching_close(tokens, j, "(", ")")
            {
                j = close + 1;
            }
            while j < tokens.len() && tokens[j] != "{" && tokens[j] != ";" {
                j += 1;
            }
            if j < tokens.len()
                && tokens[j] == "{"
                && let Some(close) = matching_close(tokens, j, "{", "}")
            {
                defs.push((sig, tokens[j + 1..close].to_vec()));
                i = close + 1;
                continue;
            }
        }
        i += 1;
    }
    defs
}

fn call_args(tokens: &[String], name: &str) -> Vec<Vec<Vec<String>>> {
    let mut calls = Vec::new();
    let mut i = 0;
    while i + 1 < tokens.len() {
        if tokens[i] == name && tokens[i + 1] == "(" {
            if i > 0 && tokens[i - 1] == "fn" {
                i += 1;
                continue;
            }
            if let Some(close) = matching_close(tokens, i + 1, "(", ")") {
                let inner = &tokens[i + 2..close];
                calls.push(split_top_level(inner, ","));
                i = close + 1;
                continue;
            }
        }
        i += 1;
    }
    calls
}

fn qualified_call_args(tokens: &[String], qualifier: &str, name: &str) -> Vec<Vec<Vec<String>>> {
    let mut calls = Vec::new();
    let mut i = 0;
    while i + 3 < tokens.len() {
        if tokens[i] == qualifier
            && tokens[i + 1] == "::"
            && tokens[i + 2] == name
            && tokens[i + 3] == "("
            && let Some(close) = matching_close(tokens, i + 3, "(", ")")
        {
            let inner = &tokens[i + 4..close];
            calls.push(split_top_level(inner, ","));
            i = close + 1;
            continue;
        }
        i += 1;
    }
    calls
}

fn args_contain_ident(args: &[Vec<String>], name: &str) -> bool {
    args.iter().any(|arg| arg.iter().any(|token| token == name))
}

#[test]
fn odbc_error_struct_and_conversions() {
    let files = collect_non_test_files().expect("read sdk/src");
    let fields = struct_fields_across(&files, "OdbcError")
        .expect("struct OdbcError is not defined under sdk/src");

    let state = struct_field_type(&fields, "state").expect("OdbcError has no field state");
    assert_eq!(
        type_last_ident(state),
        Some("SqlState"),
        "OdbcError.state must be SqlState; type: {state:?}"
    );
    let native = struct_field_type(&fields, "native").expect("OdbcError has no field native");
    assert_eq!(
        type_last_ident(native),
        Some("i32"),
        "OdbcError.native must be i32; type: {native:?}"
    );
    let message = struct_field_type(&fields, "message").expect("OdbcError has no field message");
    assert!(
        message.iter().any(|token| token == "Cow")
            && message.iter().any(|token| token == "str")
            && message.iter().any(|token| token == "static"),
        "OdbcError.message must be Cow<'static, str>; type: {message:?}"
    );
    let source = struct_field_type(&fields, "source").expect("OdbcError has no field source");
    for token in ["Option", "Box", "dyn", "Error", "Send", "Sync"] {
        assert!(
            source.iter().any(|part| part == token),
            "OdbcError.source must be Option<Box<dyn Error + Send + Sync>>; missing {token}; type: {source:?}"
        );
    }
    let fate = struct_field_type(&fields, "fate").expect("OdbcError has no field fate");
    assert_eq!(
        type_last_ident(fate),
        Some("Fate"),
        "OdbcError.fate must be Fate; type: {fate:?}"
    );

    let fate_variants =
        enum_variants_across(&files, "Fate").expect("enum Fate is not defined under sdk/src");
    assert!(
        find_variant(&fate_variants, "ShutdownTransport").is_some(),
        "enum Fate has no variant ShutdownTransport; variants: {:?}",
        fate_variants
            .iter()
            .map(|(variant, _)| variant)
            .collect::<Vec<_>>()
    );

    for source_type in [
        "ConvertError",
        "AuthError",
        "AttributeError",
        "DescriptorSetError",
    ] {
        assert!(
            files
                .iter()
                .any(|(_, tokens)| has_from_impl(tokens, source_type, "OdbcError")),
            "impl From<{source_type}> for OdbcError is missing"
        );
    }
}

#[test]
fn sql_ok_variants_and_finish_signature() {
    let files = collect_non_test_files().expect("read sdk/src");
    let variants =
        enum_variants_across(&files, "SqlOk").expect("enum SqlOk is not defined under sdk/src");
    for unit in ["Success", "NoData", "NeedData"] {
        let payload =
            find_variant(&variants, unit).unwrap_or_else(|| panic!("SqlOk has no variant {unit}"));
        assert!(
            payload.is_empty(),
            "SqlOk::{unit} must be a unit variant; payload: {payload:?}"
        );
    }
    let with_info = find_variant(&variants, "WithInfo").expect("SqlOk has no variant WithInfo");
    assert!(
        payload_contains_ident(with_info, "Vec") && payload_contains_ident(with_info, "DiagRecord"),
        "SqlOk::WithInfo must carry Vec<DiagRecord>; payload: {with_info:?}"
    );

    let mut new_finish = None;
    let mut old_finish = false;
    for (path, tokens) in &files {
        for (sig, body) in find_fn_defs(tokens, "finish") {
            if contains_result_type(&sig.params, "SQLRETURN", "SQLRETURN") {
                old_finish = true;
            }
            if split_top_level(&sig.params, ",").len() == 3
                && sig.params.iter().any(|token| token == "DiagSink")
                && sig.params.iter().any(|token| token == "Environment")
                && contains_result_type(&sig.params, "SqlOk", "OdbcError")
                && sig.ret.iter().any(|token| token == "SQLRETURN")
            {
                new_finish = Some((path.clone(), body));
            }
        }
    }
    let (_path, body) = new_finish.expect(
        "fn finish(diags: &DiagSink, env: &Environment, Result<SqlOk, OdbcError>) -> SQLRETURN is not defined",
    );
    assert!(
        body.iter().any(|token| token == "ShutdownTransport"),
        "finish must apply Fate::ShutdownTransport"
    );
    assert!(
        body.iter().any(|token| token == "shutdown"),
        "finish must shut the environment down for Fate::ShutdownTransport"
    );
    assert!(
        !old_finish,
        "the old fn finish(Result<SQLRETURN, SQLRETURN>) is still defined"
    );
    assert!(
        !files
            .iter()
            .any(|(_, tokens)| contains_result_type(tokens, "SQLRETURN", "SQLRETURN")),
        "Result<SQLRETURN, SQLRETURN> is still present in non-test code"
    );

    let mut finish_called = false;
    for (path, tokens) in &files {
        if !path
            .to_string_lossy()
            .replace('\\', "/")
            .contains("sdk/src/odbc/ffi/")
        {
            continue;
        }
        for args in call_args(tokens, "finish") {
            if args.len() == 3
                && args_contain_ident(&args, "diags")
                && args_contain_ident(&args, "env")
            {
                finish_called = true;
            }
        }
    }
    assert!(
        finish_called,
        "finish(diags, env, ...) is not called under sdk/src/odbc/ffi/"
    );
}

#[test]
fn env_ready_and_classify_used_by_establish_and_reopen() {
    let files = collect_non_test_files().expect("read sdk/src");
    let env_ready = enum_variants_across(&files, "EnvReady")
        .expect("enum EnvReady is not defined under sdk/src");
    let connected =
        find_variant(&env_ready, "Connected").expect("EnvReady has no variant Connected");
    assert!(
        connected.is_empty(),
        "EnvReady::Connected must be a unit variant; payload: {connected:?}"
    );
    let host_only = find_variant(&env_ready, "HostOnly").expect("EnvReady has no variant HostOnly");
    assert!(
        payload_contains_ident(host_only, "ConfigFailure"),
        "EnvReady::HostOnly must carry ConfigFailure; payload: {host_only:?}"
    );

    let outcome = enum_variants_across(&files, "EstablishOutcome")
        .expect("enum EstablishOutcome is not defined under sdk/src");
    let config_defect = find_variant(&outcome, "ConfigDefect")
        .expect("EstablishOutcome has no variant ConfigDefect");
    assert!(
        payload_contains_ident(config_defect, "ConfigError"),
        "EstablishOutcome::ConfigDefect must carry ConfigError; payload: {config_defect:?}"
    );
    let launch_failed = find_variant(&outcome, "LaunchFailed")
        .expect("EstablishOutcome has no variant LaunchFailed");
    assert!(
        payload_contains_ident(launch_failed, "LaunchError"),
        "EstablishOutcome::LaunchFailed must carry LaunchError; payload: {launch_failed:?}"
    );
    let transport =
        find_variant(&outcome, "Transport").expect("EstablishOutcome has no variant Transport");
    assert!(
        payload_contains_ident(transport, "SidecarError"),
        "EstablishOutcome::Transport must carry SidecarError; payload: {transport:?}"
    );

    assert!(
        files
            .iter()
            .any(|(_, tokens)| has_struct_or_enum(tokens, "LaunchError")),
        "LaunchError is not defined under sdk/src"
    );

    let mut establish_sig = None;
    let mut establish_body = None;
    let mut reopen_body = None;
    let mut classify_body = None;
    for (_path, tokens) in &files {
        for (sig, body) in find_fn_defs(tokens, "establish_sidecar") {
            establish_sig = Some(sig);
            establish_body = Some(body);
        }
        for (_sig, body) in find_fn_defs(tokens, "reopen") {
            reopen_body = Some(body);
        }
        for (sig, body) in find_fn_defs(tokens, "classify") {
            if sig.params.iter().any(|token| token == "SidecarError")
                && !sig
                    .params
                    .windows(2)
                    .any(|window| window[0] == "&" && window[1] == "SidecarError")
                && sig.ret.iter().any(|token| token == "EstablishOutcome")
            {
                classify_body = Some(body);
            }
        }
    }

    let establish_sig = establish_sig.expect("fn establish_sidecar is not defined");
    assert!(
        establish_sig.ret.iter().any(|token| token == "EnvReady"),
        "establish_sidecar must return EnvReady; ret: {:?}",
        establish_sig.ret
    );
    assert!(
        !establish_sig.ret.iter().any(|token| token == "String"),
        "establish_sidecar must not return a String error; ret: {:?}",
        establish_sig.ret
    );
    let establish_body = establish_body.expect("establish_sidecar body not found");
    assert!(
        !call_args(&establish_body, "classify").is_empty(),
        "establish_sidecar must call classify"
    );
    let reopen_body = reopen_body.expect("fn reopen is not defined");
    assert!(
        !call_args(&reopen_body, "classify").is_empty(),
        "reopen must call classify"
    );
    let classify_body =
        classify_body.expect("fn classify(e: SidecarError) -> EstablishOutcome is not defined");
    for variant in ["ConfigDefect", "LaunchFailed", "Transport"] {
        assert!(
            classify_body.iter().any(|token| token == variant),
            "classify must construct EstablishOutcome::{variant}"
        );
    }
}

#[test]
fn typed_error_sources_and_old_stringly_forms_gone() {
    let files = collect_non_test_files().expect("read sdk/src");

    let sidecar = enum_variants_across(&files, "SidecarError")
        .expect("enum SidecarError is not defined under sdk/src");
    let launch = find_variant(&sidecar, "Launch").expect("SidecarError has no variant Launch");
    assert!(
        payload_contains_ident(launch, "LaunchError"),
        "SidecarError::Launch must carry LaunchError; payload: {launch:?}"
    );
    assert!(
        !payload_is_string(launch),
        "SidecarError::Launch still carries String; payload: {launch:?}"
    );
    assert!(
        payload_has_source(launch),
        "SidecarError::Launch must mark its typed source; payload: {launch:?}"
    );

    let ipc = enum_variants_across(&files, "IpcError")
        .expect("enum IpcError is not defined under sdk/src");
    for variant in ["Reestablish", "Protocol"] {
        let payload = find_variant(&ipc, variant)
            .unwrap_or_else(|| panic!("IpcError has no variant {variant}"));
        assert!(
            !payload_is_string(payload),
            "IpcError::{variant} still carries String; payload: {payload:?}"
        );
        assert!(
            payload_has_source(payload),
            "IpcError::{variant} must mark its typed source; payload: {payload:?}"
        );
    }

    let establish = enum_variants_across(&files, "EstablishFailure")
        .expect("enum EstablishFailure is not defined under sdk/src");
    let transport =
        find_variant(&establish, "Transport").expect("EstablishFailure has no variant Transport");
    assert!(
        !payload_is_string(transport),
        "EstablishFailure::Transport still carries String; payload: {transport:?}"
    );
    assert!(
        payload_has_source(transport),
        "EstablishFailure::Transport must mark its typed source; payload: {transport:?}"
    );

    for (path, tokens) in &files {
        for qualifier in ["EstablishFailure", "Self"] {
            for args in qualified_call_args(tokens, qualifier, "Transport") {
                assert!(
                    !args
                        .iter()
                        .any(|arg| arg.iter().any(|token| token == "to_string")),
                    "{} still converts a Transport error with to_string",
                    path.display()
                );
            }
        }
    }
}
