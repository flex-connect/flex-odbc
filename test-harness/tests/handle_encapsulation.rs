//! Red contract tests for the handle-encapsulation spec
//! (`docs/test-specs/phase-11/handle-encapsulation.md`).
//!
//! These read the repository tree directly. They fail on the pre-refactor tree
//! and pass once the coder adds the handle/wire newtypes in
//! `sdk/src/odbc/handles/ids.rs`, replaces the bare integer ids, makes the
//! handle struct fields private, and routes the FFI and perf fixture through
//! the intent methods.

#![allow(clippy::too_many_lines)]

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

const NEWTYPES: [&str; 6] = [
    "StmtId",
    "DbcId",
    "EnvId",
    "DescId",
    "WireConnId",
    "WireStmtId",
];

// ADR 0024 narrows `DescriptorParent` to `pub(crate)` and stops publicly
// re-exporting it; the six newtypes stay publicly re-exported.
const IDS_REEXPORTS: [&str; 6] = [
    "StmtId",
    "DbcId",
    "EnvId",
    "DescId",
    "WireConnId",
    "WireStmtId",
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

fn contains_crate_path(tokens: &[String]) -> bool {
    tokens
        .windows(3)
        .any(|window| window[0] == "crate" && window[1] == ":" && window[2] == ":")
}

fn collect_definitions(cleaned: &str) -> BTreeSet<String> {
    let tokens = tokenize(cleaned);
    let mut defined = BTreeSet::new();
    let mut index = 0;
    while index < tokens.len() {
        let token = tokens[index].as_str();
        if matches!(
            token,
            "struct" | "enum" | "fn" | "const" | "static" | "type" | "trait"
        ) {
            if token == "const"
                && tokens.get(index + 1).is_some_and(|next| {
                    matches!(next.as_str(), "fn" | "unsafe" | "async" | "extern")
                })
            {
                index += 1;
                continue;
            }
            if let Some(name) = tokens.get(index + 1)
                && is_ident_start(name.as_bytes()[0])
            {
                defined.insert(name.clone());
            }
        }
        index += 1;
    }
    defined
}

fn declares_mod(source: &str, name: &str) -> bool {
    let cleaned = strip_rust_comments_and_strings(source);
    let tokens = tokenize(&cleaned);
    tokens
        .windows(3)
        .any(|window| window[0] == "mod" && window[1] == name && window[2] == ";")
}

#[derive(Debug, Clone)]
struct UseImport {
    path: Vec<String>,
    name: String,
    is_pub: bool,
}

fn is_pub_before(tokens: &[String], use_index: usize) -> bool {
    // Only a plain `pub use` is a public re-export; `pub(crate) use` and
    // `pub(super) use` are crate-internal (ADR 0024 narrows `DescriptorParent`).
    use_index > 0 && tokens[use_index - 1] == "pub"
}

fn parse_use_tree(
    tokens: &[String],
    pos: &mut usize,
    prefix: &mut Vec<String>,
    is_pub: bool,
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
                    parse_use_tree(tokens, pos, prefix, is_pub, out);
                }
            }
            "*" => {
                out.push(UseImport {
                    path: prefix.clone(),
                    name: "*".to_string(),
                    is_pub,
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
                        is_pub,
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
                out.push(UseImport { path, name, is_pub });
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
                    is_pub,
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
            let is_pub = is_pub_before(&tokens, index);
            let mut cursor = index + 1;
            let mut prefix = Vec::new();
            parse_use_tree(&tokens, &mut cursor, &mut prefix, is_pub, &mut imports);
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

fn pub_use_from_module_suffix(cleaned: &str, suffix: &str) -> (BTreeSet<String>, bool) {
    let imports = parse_use_statements(cleaned);
    let mut names = BTreeSet::new();
    let mut glob = false;
    for import in imports {
        if import.is_pub && import.path.last().map(String::as_str) == Some(suffix) {
            if import.name == "*" {
                glob = true;
            } else {
                names.insert(import.name);
            }
        }
    }
    (names, glob)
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
    Tuple(Vec<String>),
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
                let end = matching_close(tokens, j, "(", ")")?;
                let body = &tokens[j + 1..end];
                return Some(StructShape::Tuple(parse_tuple_fields(body)));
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

fn parse_tuple_fields(body: &[String]) -> Vec<String> {
    let mut fields = Vec::new();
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
        if start < i {
            fields.push(body[start..i].join(""));
        }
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

fn parse_fn_signatures(cleaned: &str) -> BTreeMap<String, FnSig> {
    parse_fn_signatures_tokens(&tokenize(cleaned))
}

fn impl_blocks_tokens(tokens: &[String], type_name: &str) -> Vec<Vec<String>> {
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
        let header = &tokens[i + 1..brace_index];
        let has_type = header.iter().any(|t| t == type_name);
        let has_for = header.iter().any(|t| t == "for");
        let has_arrow = header.windows(2).any(|w| w[0] == "-" && w[1] == ">");
        if has_type
            && !has_for
            && !has_arrow
            && let Some(end) = matching_close(tokens, brace_index, "{", "}")
        {
            blocks.push(tokens[brace_index + 1..end].to_vec());
            i = end + 1;
            continue;
        }
        i = brace_index + 1;
    }
    blocks
}

fn fn_signatures_in_impls(files: &[PathBuf], type_name: &str) -> BTreeMap<String, FnSig> {
    let mut sigs = BTreeMap::new();
    for file in files {
        let Ok(cleaned) = read_non_test_cleaned(file) else {
            continue;
        };
        let tokens = tokenize(&cleaned);
        for block in impl_blocks_tokens(&tokens, type_name) {
            for (name, sig) in parse_fn_signatures_tokens(&block) {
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
        Some(StructShape::Tuple(_)) => Err(format!(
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

fn chain_contains(tokens: &[String], dot_index: usize, names: &[&str]) -> bool {
    let mut paren = 0usize;
    let mut bracket = 0usize;
    let mut brace = 0usize;
    let mut i = dot_index;
    while i > 0 {
        i -= 1;
        let token = tokens[i].as_str();
        match token {
            ")" => paren += 1,
            "(" => paren = paren.saturating_sub(1),
            "]" => bracket += 1,
            "[" => bracket = bracket.saturating_sub(1),
            "}" => brace += 1,
            "{" => {
                if brace == 0 {
                    break;
                }
                brace -= 1;
            }
            ";" | "=" | "," | "=>" if paren == 0 && bracket == 0 && brace == 0 => break,
            _ => {}
        }
        if paren == 0 && bracket == 0 && brace == 0 && names.contains(&token) {
            return true;
        }
    }
    false
}

fn direct_field_access_violations(tokens: &[String]) -> Vec<String> {
    let mut violations = Vec::new();
    let mut i = 1;
    while i + 1 < tokens.len() {
        if tokens[i] != "." {
            i += 1;
            continue;
        }
        let receiver = tokens[i - 1].as_str();
        let field = tokens[i + 1].as_str();
        match field {
            "result" => {
                if receiver == "stmt" || receiver == "statement" {
                    violations.push(format!("direct `{receiver}.result` access"));
                } else if receiver == ")" && chain_contains(tokens, i, &["get_stmt"]) {
                    violations.push("direct `.result` access on a `get_stmt` result".to_string());
                }
            }
            "connected" | "ever_connected" => {
                if receiver == "dbc" || receiver == "connection" || receiver == "self" {
                    violations.push(format!("direct `{receiver}.{field}` access"));
                } else if receiver == ")" && chain_contains(tokens, i, &["get_dbc", "dbc_object"]) {
                    violations.push(format!(
                        "direct `.{field}` access on a `get_dbc`/`dbc_object` result"
                    ));
                }
            }
            _ => {}
        }
        i += 1;
    }
    violations
}

fn contains_cast_to_u64(tokens: &[String], ident: &str) -> bool {
    tokens
        .windows(3)
        .any(|window| window[0] == ident && window[1] == "as" && window[2] == "u64")
}

fn summarize_violations(label: &str, violations: &[String]) -> Vec<String> {
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    for violation in violations {
        *counts.entry(violation.clone()).or_insert(0) += 1;
    }
    counts
        .into_iter()
        .map(|(message, count)| {
            if count > 1 {
                format!("{label}: {message} ({count}x)")
            } else {
                format!("{label}: {message}")
            }
        })
        .collect()
}

#[test]
fn ids_module_defines_handle_and_wire_newtypes() {
    let root = repo_root();
    let ids_path = root.join("sdk/src/odbc/handles/ids.rs");
    let mut failures = Vec::new();

    if !ids_path.is_file() {
        failures.push("sdk/src/odbc/handles/ids.rs must exist".to_string());
    }

    let ids_cleaned = match read_non_test_cleaned(&ids_path) {
        Ok(cleaned) => {
            if cleaned.trim().is_empty() {
                failures.push("sdk/src/odbc/handles/ids.rs must not be empty".to_string());
            }
            let tokens = tokenize(&cleaned);
            if contains_crate_path(&tokens) {
                failures.push(
                    "sdk/src/odbc/handles/ids.rs non-test code must not reference `crate::`"
                        .to_string(),
                );
            }
            for name in ["StmtId", "DbcId", "EnvId", "DescId"] {
                match find_struct_shape(&tokens, name) {
                    Some(StructShape::Tuple(fields)) => {
                        if fields.len() != 1 || !simple_type_is(&fields[0], "NonZeroUsize") {
                            failures.push(format!(
                                "sdk/src/odbc/handles/ids.rs: {name} must wrap NonZeroUsize, found tuple fields {fields:?}"
                            ));
                        }
                    }
                    Some(StructShape::Named(fields)) => {
                        if fields.len() != 1
                            || !fields
                                .values()
                                .next()
                                .is_some_and(|ty| simple_type_is(ty, "NonZeroUsize"))
                        {
                            failures.push(format!(
                                "sdk/src/odbc/handles/ids.rs: {name} must wrap NonZeroUsize, found fields {fields:?}"
                            ));
                        }
                    }
                    _ => failures.push(format!(
                        "sdk/src/odbc/handles/ids.rs must define {name}(NonZeroUsize)"
                    )),
                }
            }
            for name in ["WireConnId", "WireStmtId"] {
                match find_struct_shape(&tokens, name) {
                    Some(StructShape::Tuple(fields)) => {
                        if fields.len() != 1 || !simple_type_is(&fields[0], "u64") {
                            failures.push(format!(
                                "sdk/src/odbc/handles/ids.rs: {name} must wrap u64, found tuple fields {fields:?}"
                            ));
                        }
                    }
                    Some(StructShape::Named(fields)) => {
                        if fields.len() != 1
                            || !fields
                                .values()
                                .next()
                                .is_some_and(|ty| simple_type_is(ty, "u64"))
                        {
                            failures.push(format!(
                                "sdk/src/odbc/handles/ids.rs: {name} must wrap u64, found fields {fields:?}"
                            ));
                        }
                    }
                    _ => failures.push(format!(
                        "sdk/src/odbc/handles/ids.rs must define {name}(u64)"
                    )),
                }
            }
            match find_enum_variants(&tokens, "DescriptorParent") {
                Some(variants) => {
                    let statement_ok = variants
                        .get("Statement")
                        .is_some_and(|payload| payload.len() == 1 && payload[0] == "StmtId");
                    // ADR 0024: the explicit-descriptor parent holds the
                    // resolved connection, not its token.
                    let connection_ok = variants
                        .get("Connection")
                        .is_some_and(|payload| payload.join("") == "Arc<Connection>");
                    if !statement_ok {
                        failures.push(
                            "sdk/src/odbc/handles/ids.rs: DescriptorParent must have a `Statement(StmtId)` variant"
                                .to_string(),
                        );
                    }
                    if !connection_ok {
                        failures.push(
                            "sdk/src/odbc/handles/ids.rs: DescriptorParent must have a `Connection(Arc<Connection>)` variant"
                                .to_string(),
                        );
                    }
                }
                None => failures.push(
                    "sdk/src/odbc/handles/ids.rs must define enum DescriptorParent".to_string(),
                ),
            }
            let from_impl = tokens.windows(6).any(|window| {
                window[0] == "From"
                    && window[1] == "<"
                    && window[2] == "StmtId"
                    && window[3] == ">"
                    && window[4] == "for"
                    && window[5] == "WireStmtId"
            });
            if !from_impl {
                failures.push(
                    "sdk/src/odbc/handles/ids.rs must implement `From<StmtId> for WireStmtId`"
                        .to_string(),
                );
            }
            cleaned
        }
        Err(error) => {
            failures.push(error);
            String::new()
        }
    };

    let mod_path = root.join("sdk/src/odbc/handles/mod.rs");
    match read_normalized(&mod_path) {
        Ok(text) => {
            if !declares_mod(&text, "ids") {
                failures.push("sdk/src/odbc/handles/mod.rs must declare `mod ids;`".to_string());
            }
            let cleaned = strip_rust_comments_and_strings(&text);
            let (names, glob) = pub_use_from_module_suffix(&cleaned, "ids");
            let ids_defs = collect_definitions(&ids_cleaned);
            for item in IDS_REEXPORTS {
                if !names.contains(item) && !(glob && ids_defs.contains(item)) {
                    failures.push(format!(
                        "sdk/src/odbc/handles/mod.rs must re-export {item} from ids"
                    ));
                }
            }
            // ADR 0024: DescriptorParent is `pub(crate)` and not publicly
            // re-exported from `handles`.
            if names.contains("DescriptorParent") || (glob && ids_defs.contains("DescriptorParent"))
            {
                failures.push(
                    "sdk/src/odbc/handles/mod.rs must not publicly re-export DescriptorParent"
                        .to_string(),
                );
            }
        }
        Err(error) => failures.push(error),
    }

    let src_dir = root.join("sdk/src");
    let mut files = Vec::new();
    if let Err(error) = collect_rs_files_recursive(&src_dir, &mut files) {
        failures.push(error);
    }
    let mut definition_files: BTreeMap<String, Vec<PathBuf>> = BTreeMap::new();
    for name in NEWTYPES.iter().chain(["DescriptorParent"].iter()) {
        definition_files.insert((*name).to_string(), Vec::new());
    }
    for file in files {
        match read_non_test_cleaned(&file) {
            Ok(cleaned) => {
                let defs = collect_definitions(&cleaned);
                for (name, paths) in definition_files.iter_mut() {
                    if defs.contains(name) {
                        paths.push(file.clone());
                    }
                }
            }
            Err(error) => failures.push(error),
        }
    }
    for (name, paths) in &definition_files {
        if paths.len() != 1 {
            let rendered: Vec<String> = paths
                .iter()
                .map(|path| {
                    path.strip_prefix(&root)
                        .unwrap_or(path)
                        .display()
                        .to_string()
                })
                .collect();
            failures.push(format!(
                "{name} must be defined in exactly one file under sdk/src/, found {}: {rendered:?}",
                paths.len()
            ));
        } else if paths[0] != ids_path {
            failures.push(format!(
                "{name} must be defined in sdk/src/odbc/handles/ids.rs, found {}",
                paths[0].strip_prefix(&root).unwrap_or(&paths[0]).display()
            ));
        }
    }

    assert!(
        failures.is_empty(),
        "handle/wire newtypes:\n{}",
        failures.join("\n")
    );
}

#[test]
fn handle_structs_encapsulate_their_fields() {
    let root = repo_root();
    let handles_dir = root.join("sdk/src/odbc/handles");
    let odbc_dir = root.join("sdk/src/odbc");
    let mut failures = Vec::new();

    let mut handle_files = Vec::new();
    if let Err(error) = collect_rs_files_recursive(&handles_dir, &mut handle_files) {
        failures.push(error);
    }

    for struct_name in ["Statement", "Connection", "Environment"] {
        match find_struct_file(&handles_dir, struct_name) {
            Some(path) => match struct_body_tokens(&path, struct_name) {
                Ok(body) => {
                    if body.iter().any(|token| token == "pub") {
                        failures.push(format!(
                            "{}: {struct_name} must have no `pub` fields",
                            path.strip_prefix(&root).unwrap_or(&path).display()
                        ));
                    }
                }
                Err(error) => failures.push(error),
            },
            None => failures.push(format!(
                "sdk/src/odbc/handles: struct {struct_name} not found"
            )),
        }
    }

    match find_struct_file(&handles_dir, "Statement") {
        Some(path) => match struct_fields(&path, "Statement") {
            Ok(fields) => {
                // ADR 0024: explicit parent reference plus own handle token.
                match fields.get("connection") {
                    Some(ty) if ty == "Arc<Connection>" => {}
                    Some(ty) => failures.push(format!(
                        "Statement.connection must be Arc<Connection>, found {ty}"
                    )),
                    None => failures.push("Statement must have a `connection` field".to_string()),
                }
                match fields.get("handle") {
                    Some(ty) if simple_type_is(ty, "StmtId") => {}
                    Some(ty) => {
                        failures.push(format!("Statement.handle must be StmtId, found {ty}"))
                    }
                    None => failures.push("Statement must have a `handle` field".to_string()),
                }
            }
            Err(error) => failures.push(error),
        },
        None => failures.push("sdk/src/odbc/handles: struct Statement not found".to_string()),
    }

    match find_struct_file(&handles_dir, "Connection") {
        Some(path) => match struct_fields(&path, "Connection") {
            Ok(fields) => {
                // ADR 0024: explicit parent reference plus own handle token.
                match fields.get("env") {
                    Some(ty) if ty == "Arc<Environment>" => {}
                    Some(ty) => failures.push(format!(
                        "Connection.env must be Arc<Environment>, found {ty}"
                    )),
                    None => failures.push("Connection must have an `env` field".to_string()),
                }
                match fields.get("handle") {
                    Some(ty) if simple_type_is(ty, "DbcId") => {}
                    Some(ty) => {
                        failures.push(format!("Connection.handle must be DbcId, found {ty}"))
                    }
                    None => failures.push("Connection must have a `handle` field".to_string()),
                }
            }
            Err(error) => failures.push(error),
        },
        None => failures.push("sdk/src/odbc/handles: struct Connection not found".to_string()),
    }

    let statement_sigs = fn_signatures_in_impls(&handle_files, "Statement");
    if !statement_sigs.contains_key("ensure_no_open_cursor") {
        failures.push("Statement must define `ensure_no_open_cursor`".to_string());
    }

    let connection_sigs = fn_signatures_in_impls(&handle_files, "Connection");
    if !connection_sigs.contains_key("is_connected") {
        failures.push("Connection must define `is_connected`".to_string());
    }
    match connection_sigs.get("connection_id") {
        Some(sig) => match sig.ret.as_deref() {
            Some(ret) if simple_type_is(ret, "WireConnId") => {}
            other => failures.push(format!(
                "Connection::connection_id must return WireConnId, found {other:?}"
            )),
        },
        None => failures.push("Connection must define `connection_id`".to_string()),
    }
    match connection_sigs.get("set_connection_id") {
        Some(sig) => {
            if sig.params.len() != 1 || !simple_type_is(&sig.params[0], "WireConnId") {
                failures.push(format!(
                    "Connection::set_connection_id must take WireConnId, found params {:?}",
                    sig.params
                ));
            }
        }
        None => failures.push("Connection must define `set_connection_id`".to_string()),
    }

    match find_struct_file(&odbc_dir, "Descriptor") {
        Some(path) => match struct_fields(&path, "Descriptor") {
            Ok(fields) => match fields.get("parent") {
                Some(ty) if simple_type_is(ty, "DescriptorParent") => {}
                Some(ty) if ty == "usize" => {
                    failures.push("Descriptor.parent must not be usize".to_string())
                }
                Some(ty) => failures.push(format!(
                    "Descriptor.parent must be DescriptorParent, found {ty}"
                )),
                None => failures.push("Descriptor must have a `parent` field".to_string()),
            },
            Err(error) => failures.push(error),
        },
        None => failures.push("sdk/src/odbc: struct Descriptor not found".to_string()),
    }

    let mut odbc_files = Vec::new();
    if let Err(error) = collect_rs_files_recursive(&odbc_dir, &mut odbc_files) {
        failures.push(error);
    }
    let descriptor_sigs = fn_signatures_in_impls(&odbc_files, "Descriptor");
    match descriptor_sigs.get("implicit") {
        Some(sig) => {
            let ok = sig.params.len() == 2
                && simple_type_is(&sig.params[0], "DescriptorKind")
                && simple_type_is(&sig.params[1], "StmtId");
            if !ok {
                failures.push(format!(
                    "Descriptor::implicit must take (DescriptorKind, StmtId), found params {:?}",
                    sig.params
                ));
            }
        }
        None => failures.push("Descriptor must define `implicit`".to_string()),
    }
    match descriptor_sigs.get("explicit") {
        Some(sig) => {
            // ADR 0024: the explicit descriptor holds its parent connection.
            if sig.params.len() != 1 || sig.params[0] != "Arc<Connection>" {
                failures.push(format!(
                    "Descriptor::explicit must take Arc<Connection>, found params {:?}",
                    sig.params
                ));
            }
        }
        None => failures.push("Descriptor must define `explicit`".to_string()),
    }

    match find_struct_file(&handles_dir, "AssociatedDescriptor") {
        Some(path) => match struct_fields(&path, "AssociatedDescriptor") {
            Ok(fields) => match fields.get("handle") {
                Some(ty) if simple_type_is(ty, "DescId") => {}
                Some(ty) => failures.push(format!(
                    "AssociatedDescriptor.handle must be DescId, found {ty}"
                )),
                None => {
                    failures.push("AssociatedDescriptor must have a `handle` field".to_string())
                }
            },
            Err(error) => failures.push(error),
        },
        None => {
            failures.push("sdk/src/odbc/handles: struct AssociatedDescriptor not found".to_string())
        }
    }

    assert!(
        failures.is_empty(),
        "handle encapsulation:\n{}",
        failures.join("\n")
    );
}

#[test]
fn registry_uses_typed_ids() {
    let root = repo_root();
    let registry_path = root.join("sdk/src/odbc/handles/registry.rs");
    let mut failures = Vec::new();

    let sigs = match read_non_test_cleaned(&registry_path) {
        Ok(cleaned) => parse_fn_signatures(&cleaned),
        Err(error) => {
            failures.push(error);
            BTreeMap::new()
        }
    };

    let check_params =
        |name: &str, expected: &[&str], failures: &mut Vec<String>| match sigs.get(name) {
            Some(sig) => {
                let ok = sig.params.len() == expected.len()
                    && sig
                        .params
                        .iter()
                        .zip(expected.iter())
                        .all(|(actual, want)| simple_type_is(actual, want));
                if !ok {
                    failures.push(format!(
                        "registry.rs: {name} must take ({}) , found params {:?}",
                        expected.join(", "),
                        sig.params
                    ));
                }
            }
            None => failures.push(format!("registry.rs: missing fn {name}")),
        };

    match sigs.get("alloc_env") {
        Some(sig) => {
            if !sig.params.is_empty() {
                failures.push(format!(
                    "registry.rs: alloc_env must take no arguments, found params {:?}",
                    sig.params
                ));
            }
            match sig.ret.as_deref() {
                Some(ret) if simple_type_is(ret, "EnvId") => {}
                other => failures.push(format!(
                    "registry.rs: alloc_env must return EnvId, found {other:?}"
                )),
            }
        }
        None => failures.push("registry.rs: missing fn alloc_env".to_string()),
    }

    for (name, params, ret) in [
        ("alloc_dbc", &["EnvId", "WireConnId"][..], "DbcId"),
        ("alloc_stmt", &["DbcId"][..], "StmtId"),
        ("alloc_desc", &["DbcId"][..], "DescId"),
    ] {
        match sigs.get(name) {
            Some(sig) => {
                let params_ok = sig.params.len() == params.len()
                    && sig
                        .params
                        .iter()
                        .zip(params.iter())
                        .all(|(actual, want)| simple_type_is(actual, want));
                if !params_ok {
                    failures.push(format!(
                        "registry.rs: {name} must take ({}) , found params {:?}",
                        params.join(", "),
                        sig.params
                    ));
                }
                match sig.ret.as_deref() {
                    Some(actual) if option_type_is(actual, ret) => {}
                    other => failures.push(format!(
                        "registry.rs: {name} must return Option<{ret}>, found {other:?}"
                    )),
                }
            }
            None => failures.push(format!("registry.rs: missing fn {name}")),
        }
    }

    for (name, expected) in [
        ("get_env", "EnvId"),
        ("get_dbc", "DbcId"),
        ("get_stmt", "StmtId"),
        ("get_desc", "DescId"),
        ("free_statements", "DbcId"),
        ("free_descriptors", "DbcId"),
    ] {
        check_params(name, &[expected], &mut failures);
    }
    // ADR 0024 removes get_stmt_and_dbc: the FFI context extractor resolves
    // the statement once and traverses its explicit parent connection.
    if sigs.contains_key("get_stmt_and_dbc") {
        failures.push("registry.rs: get_stmt_and_dbc must be removed".to_string());
    }

    assert!(
        failures.is_empty(),
        "typed registry ids:\n{}",
        failures.join("\n")
    );
}

#[test]
fn ffi_and_perf_use_intent_methods() {
    let root = repo_root();
    let mut failures = Vec::new();

    let ffi_statement_dir = root.join("sdk/src/odbc/ffi/statement");
    let mut ffi_statement_files = Vec::new();
    if let Err(error) = collect_rs_files_recursive(&ffi_statement_dir, &mut ffi_statement_files) {
        failures.push(error);
    }
    let mut statement_has_wire_stmt_id = false;
    for ffi_statement_path in &ffi_statement_files {
        match read_normalized(ffi_statement_path) {
            Ok(text) => {
                let cleaned = strip_rust_comments_and_strings(&text);
                let tokens = tokenize(&cleaned);
                for ident in ["statement_id", "stmt_id"] {
                    if contains_cast_to_u64(&tokens, ident) {
                        failures.push(format!(
                            "sdk/src/odbc/ffi/statement/ must not cast `{ident} as u64`"
                        ));
                    }
                }
                let violations = direct_field_access_violations(&tokens);
                failures.extend(summarize_violations(
                    "sdk/src/odbc/ffi/statement/",
                    &violations,
                ));
                let non_test = strip_test_code(&cleaned);
                if contains_identifier(&non_test, "WireStmtId") {
                    statement_has_wire_stmt_id = true;
                }
            }
            Err(error) => failures.push(error),
        }
    }
    if !statement_has_wire_stmt_id {
        failures.push("sdk/src/odbc/ffi/statement/ must reference WireStmtId".to_string());
    }

    let perf_local_path = root.join("tools/perf/src/local.rs");
    match read_normalized(&perf_local_path) {
        Ok(text) => {
            let cleaned = strip_rust_comments_and_strings(&text);
            let tokens = tokenize(&cleaned);
            let violations = direct_field_access_violations(&tokens);
            failures.extend(summarize_violations("tools/perf/src/local.rs", &violations));
        }
        Err(error) => failures.push(error),
    }

    let mut scan_dirs = vec![root.join("sdk/src"), root.join("tools/perf/src")];
    let handles_dir = root.join("sdk/src/odbc/handles");
    let mut files = Vec::new();
    for dir in scan_dirs.drain(..) {
        if let Err(error) = collect_rs_files_recursive(&dir, &mut files) {
            failures.push(error);
        }
    }
    for file in files {
        if file.starts_with(&handles_dir)
            || file.starts_with(&ffi_statement_dir)
            || file == perf_local_path
        {
            continue;
        }
        match read_normalized(&file) {
            Ok(text) => {
                let cleaned = strip_rust_comments_and_strings(&text);
                let tokens = tokenize(&cleaned);
                let violations = direct_field_access_violations(&tokens);
                let label = file
                    .strip_prefix(&root)
                    .unwrap_or(&file)
                    .display()
                    .to_string();
                failures.extend(summarize_violations(&label, &violations));
            }
            Err(error) => failures.push(error),
        }
    }

    assert!(
        failures.is_empty(),
        "intent methods and typed wire ids:\n{}",
        failures.join("\n")
    );
}
