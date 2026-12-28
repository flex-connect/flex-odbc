//! Red structural contract tests for the proto-boundary visibility spec
//! (`docs/test-specs/phase-0/refactor-f34-proto-boundary.md`).
//!
//! These read `sdk/src/odbc/result_set.rs`, `sdk/src/odbc/type_info.rs`, and
//! the caller files directly. They fail on the current tree and pass once
//! `ResultSet.result` and `TypeInfo`'s fields are private, the intent methods
//! exist as `pub fn`, and the callers route through them. `Cursor.page` is
//! already private at base and stays pinned as a regression assertion.

#![allow(clippy::panic)]
#![allow(clippy::too_many_lines)]

use std::path::{Path, PathBuf};

const PROTO_TYPE_NAMES: [&str; 7] = [
    "Page",
    "ResultMeta",
    "Result",
    "Row",
    "Cell",
    "Column",
    "Value",
];

const CALLER_FILES: [&str; 4] = [
    "sdk/src/odbc/ffi/statement/catalog.rs",
    "sdk/src/odbc/ffi/statement/fetch.rs",
    "sdk/src/odbc/ffi/statement/mod.rs",
    "sdk/src/odbc/handles/statement.rs",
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

fn read_source(relative: &str) -> String {
    let path = repo_root().join(relative);
    match read_normalized(&path) {
        Ok(text) => text,
        Err(error) => panic!("{error}"),
    }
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

/// Tokenize production code, dropping every inline `mod tests { ... }` block.
fn production_tokens(source: &str) -> Vec<String> {
    let tokens = tokenize(&strip_rust_comments_and_strings(source));
    let mut out = Vec::new();
    let mut index = 0;
    while index < tokens.len() {
        if index + 2 < tokens.len()
            && tokens[index] == "mod"
            && tokens[index + 1] == "tests"
            && tokens[index + 2] == "{"
        {
            let mut depth = 1usize;
            let mut cursor = index + 3;
            while cursor < tokens.len() && depth > 0 {
                match tokens[cursor].as_str() {
                    "{" => depth += 1,
                    "}" => depth -= 1,
                    _ => {}
                }
                cursor += 1;
            }
            index = cursor;
            continue;
        }
        out.push(tokens[index].clone());
        index += 1;
    }
    out
}

fn contains_seq(tokens: &[String], pattern: &[&str]) -> bool {
    if pattern.is_empty() || tokens.len() < pattern.len() {
        return false;
    }
    tokens.windows(pattern.len()).any(|window| {
        window
            .iter()
            .zip(pattern.iter())
            .all(|(a, b)| a.as_str() == *b)
    })
}

/// Body of the brace block opening at `open`, with the matching `}` index.
fn block_body(tokens: &[String], open: usize) -> Option<(Vec<String>, usize)> {
    if tokens.get(open).map(String::as_str) != Some("{") {
        return None;
    }
    let mut depth = 1usize;
    let mut cursor = open + 1;
    let start = cursor;
    while cursor < tokens.len() {
        if tokens[cursor] == "{" {
            depth += 1;
        } else if tokens[cursor] == "}" {
            depth -= 1;
            if depth == 0 {
                return Some((tokens[start..cursor].to_vec(), cursor));
            }
        }
        cursor += 1;
    }
    None
}

struct Field {
    name: String,
    is_pub: bool,
    type_tokens: Vec<String>,
}

fn parse_field(segment: &[String]) -> Option<Field> {
    let mut index = 0;
    // Skip field attributes such as `#[cfg(...)]`.
    while segment.get(index).map(String::as_str) == Some("#") {
        index += 1;
        if segment.get(index).map(String::as_str) == Some("!") {
            index += 1;
        }
        if segment.get(index).map(String::as_str) != Some("[") {
            return None;
        }
        let mut depth = 0usize;
        while index < segment.len() {
            match segment[index].as_str() {
                "[" => depth += 1,
                "]" => {
                    depth -= 1;
                    if depth == 0 {
                        index += 1;
                        break;
                    }
                }
                _ => {}
            }
            index += 1;
        }
    }
    if index >= segment.len() {
        return None;
    }
    let mut is_pub = false;
    if segment[index] == "pub" {
        is_pub = true;
        index += 1;
        if segment.get(index).map(String::as_str) == Some("(") {
            let mut depth = 0usize;
            while index < segment.len() {
                match segment[index].as_str() {
                    "(" => depth += 1,
                    ")" => {
                        depth -= 1;
                        if depth == 0 {
                            index += 1;
                            break;
                        }
                    }
                    _ => {}
                }
                index += 1;
            }
        }
    }
    let colon = index
        + segment[index..]
            .iter()
            .position(|token| token.as_str() == ":")?;
    if colon == index {
        return None;
    }
    let name = segment[colon - 1].clone();
    let type_tokens = segment[colon + 1..].to_vec();
    Some(Field {
        name,
        is_pub,
        type_tokens,
    })
}

fn parse_fields(body: &[String]) -> Vec<Field> {
    let mut segments: Vec<Vec<String>> = Vec::new();
    let mut current = Vec::new();
    let mut paren = 0usize;
    let mut bracket = 0usize;
    let mut brace = 0usize;
    let mut angle = 0usize;
    for token in body {
        match token.as_str() {
            "(" => paren += 1,
            ")" => paren = paren.saturating_sub(1),
            "[" => bracket += 1,
            "]" => bracket = bracket.saturating_sub(1),
            "{" => brace += 1,
            "}" => brace = brace.saturating_sub(1),
            "<" => angle += 1,
            ">" => angle = angle.saturating_sub(1),
            "," if paren == 0 && bracket == 0 && brace == 0 && angle == 0 => {
                segments.push(std::mem::take(&mut current));
                continue;
            }
            _ => {}
        }
        current.push(token.clone());
    }
    if !current.is_empty() {
        segments.push(current);
    }
    segments
        .iter()
        .filter_map(|segment| parse_field(segment))
        .collect()
}

/// The declared fields of `struct <name> { ... }`.
fn struct_fields(tokens: &[String], name: &str) -> Option<Vec<Field>> {
    let mut index = 0;
    while index + 1 < tokens.len() {
        if tokens[index] == "struct" && tokens[index + 1] == name {
            let mut cursor = index + 2;
            while cursor < tokens.len() && !matches!(tokens[cursor].as_str(), "{" | ";" | "(") {
                cursor += 1;
            }
            if tokens.get(cursor).map(String::as_str) != Some("{") {
                return None;
            }
            let (body, _) = block_body(tokens, cursor)?;
            return Some(parse_fields(&body));
        }
        index += 1;
    }
    None
}

fn is_proto_typed(field: &Field) -> bool {
    field
        .type_tokens
        .iter()
        .any(|token| PROTO_TYPE_NAMES.contains(&token.as_str()))
}

/// The signature header of `pub fn <method>` inside `impl <type_name> { ... }`.
fn method_header(tokens: &[String], type_name: &str, method: &str) -> Option<Vec<String>> {
    let mut index = 0;
    while index < tokens.len() {
        if tokens[index] != "impl" {
            index += 1;
            continue;
        }
        let mut cursor = index + 1;
        let mut header = Vec::new();
        while cursor < tokens.len() && tokens[cursor] != "{" {
            header.push(tokens[cursor].as_str());
            cursor += 1;
        }
        if cursor >= tokens.len() {
            break;
        }
        let inherent = header.len() == 1 && header[0] == type_name;
        let (body, end) = match block_body(tokens, cursor) {
            Some(block) => block,
            None => break,
        };
        if inherent {
            let mut position = 0;
            while position + 2 < body.len() {
                if body[position] == "pub"
                    && body[position + 1] == "fn"
                    && body[position + 2] == method
                {
                    let mut signature = Vec::new();
                    let mut scan = position + 3;
                    while scan < body.len() && !matches!(body[scan].as_str(), "{" | ";") {
                        signature.push(body[scan].clone());
                        scan += 1;
                    }
                    return Some(signature);
                }
                position += 1;
            }
        }
        index = end + 1;
    }
    None
}

fn has_arrow(header: &[String]) -> bool {
    header
        .windows(2)
        .any(|window| window[0] == "-" && window[1] == ">")
}

fn check_methods(
    tokens: &[String],
    type_name: &str,
    checks: &[(&str, &[&str])],
    failures: &mut Vec<String>,
) {
    for &(method, type_names) in checks {
        let Some(header) = method_header(tokens, type_name, method) else {
            failures.push(format!(
                "impl {type_name} must define `pub fn {method}` (not found)"
            ));
            continue;
        };
        if !header.iter().any(|token| token.as_str() == "self") {
            failures.push(format!("`{type_name}::{method}` must take `self`"));
        }
        if !has_arrow(&header) {
            failures.push(format!(
                "`{type_name}::{method}` must declare an explicit return type"
            ));
        }
        for &type_name_token in type_names {
            if !header.iter().any(|token| token.as_str() == type_name_token) {
                failures.push(format!(
                    "`{type_name}::{method}` signature must name type `{type_name_token}` \
                     (signature: `{}`)",
                    header.join(" ")
                ));
            }
        }
    }
}

#[test]
fn cursor_page_stays_private() {
    let source = read_source("sdk/src/odbc/result_set.rs");
    let tokens = production_tokens(&source);
    let Some(fields) = struct_fields(&tokens, "Cursor") else {
        panic!("`struct Cursor` not found in sdk/src/odbc/result_set.rs");
    };
    let Some(page) = fields.iter().find(|field| field.name == "page") else {
        panic!("`Cursor.page` not found in sdk/src/odbc/result_set.rs");
    };
    assert!(
        !page.is_pub,
        "`Cursor.page` must stay private (no `pub`, `pub(crate)`, `pub(super)`, or \
         `pub(in ...)`): it exposes the proto `Page` type"
    );
    let public_proto: Vec<&str> = fields
        .iter()
        .filter(|field| field.is_pub && is_proto_typed(field))
        .map(|field| field.name.as_str())
        .collect();
    assert!(
        public_proto.is_empty(),
        "`Cursor` must not expose proto-typed public fields: {public_proto:?}"
    );
}

#[test]
fn result_set_result_is_private() {
    let source = read_source("sdk/src/odbc/result_set.rs");
    let tokens = production_tokens(&source);
    let Some(fields) = struct_fields(&tokens, "ResultSet") else {
        panic!("`struct ResultSet` not found in sdk/src/odbc/result_set.rs");
    };
    let Some(result) = fields.iter().find(|field| field.name == "result") else {
        panic!("`ResultSet.result` not found in sdk/src/odbc/result_set.rs");
    };
    assert!(
        !result.is_pub,
        "`ResultSet.result` must be private (no `pub`, `pub(crate)`, `pub(super)`, or \
         `pub(in ...)`): it exposes the proto `ResultMeta` type"
    );
    let public_proto: Vec<&str> = fields
        .iter()
        .filter(|field| field.is_pub && is_proto_typed(field))
        .map(|field| field.name.as_str())
        .collect();
    assert!(
        public_proto.is_empty(),
        "`ResultSet` must not expose proto-typed public fields: {public_proto:?}"
    );
}

#[test]
fn type_info_has_no_public_fields() {
    let source = read_source("sdk/src/odbc/type_info.rs");
    let tokens = production_tokens(&source);
    let Some(fields) = struct_fields(&tokens, "TypeInfo") else {
        panic!("`struct TypeInfo` not found in sdk/src/odbc/type_info.rs");
    };
    for name in ["result", "page"] {
        let Some(field) = fields.iter().find(|field| field.name == name) else {
            panic!("`TypeInfo.{name}` not found in sdk/src/odbc/type_info.rs");
        };
        assert!(
            !field.is_pub,
            "`TypeInfo.{name}` must be private (no `pub`, `pub(crate)`, `pub(super)`, or \
             `pub(in ...)`): it exposes a proto type"
        );
    }
    let public: Vec<&str> = fields
        .iter()
        .filter(|field| field.is_pub)
        .map(|field| field.name.as_str())
        .collect();
    assert!(
        public.is_empty(),
        "`TypeInfo` must have no public fields: {public:?}"
    );
}

#[test]
fn result_set_intent_methods_are_public() {
    let source = read_source("sdk/src/odbc/result_set.rs");
    let tokens = production_tokens(&source);
    let mut failures = Vec::new();
    check_methods(
        &tokens,
        "ResultSet",
        &[
            ("columns", &["Vec", "Column"]),
            ("column_names", &["Iterator", "str"]),
            ("column_type_code", &["usize", "Option", "i32"]),
        ],
        &mut failures,
    );
    assert!(
        failures.is_empty(),
        "ResultSet intent-method contract failed:\n  - {}",
        failures.join("\n  - ")
    );
}

#[test]
fn type_info_intent_methods_are_public() {
    let source = read_source("sdk/src/odbc/type_info.rs");
    let tokens = production_tokens(&source);
    let mut failures = Vec::new();
    check_methods(
        &tokens,
        "TypeInfo",
        &[
            ("columns", &["Vec", "Column"]),
            ("is_empty", &["bool"]),
            (
                "into_result_set",
                &["usize", "CursorType", "Result", "PageError"],
            ),
        ],
        &mut failures,
    );
    assert!(
        failures.is_empty(),
        "TypeInfo intent-method contract failed:\n  - {}",
        failures.join("\n  - ")
    );
}

#[test]
fn callers_use_intent_methods() {
    let mut failures = Vec::new();
    let forbidden: [(&str, &[&str]); 4] = [
        ("catalog.result", &["catalog", ".", "result"]),
        ("catalog.page", &["catalog", ".", "page"]),
        ("result_set.result", &["result_set", ".", "result"]),
        (
            "result_set.cursor.page",
            &["result_set", ".", "cursor", ".", "page"],
        ),
    ];
    for file in CALLER_FILES {
        let source = read_source(file);
        let tokens = production_tokens(&source);
        for (label, pattern) in forbidden {
            if contains_seq(&tokens, pattern) {
                failures.push(format!("`{file}` still accesses `{label}` directly"));
            }
        }
    }

    let required: [(&str, &[&str]); 7] = [
        (
            "sdk/src/odbc/ffi/statement/catalog.rs",
            &["catalog", ".", "is_empty", "("],
        ),
        (
            "sdk/src/odbc/ffi/statement/catalog.rs",
            &["catalog", ".", "columns", "("],
        ),
        (
            "sdk/src/odbc/ffi/statement/catalog.rs",
            &["catalog", ".", "into_result_set", "("],
        ),
        (
            "sdk/src/odbc/ffi/statement/fetch.rs",
            &["result_set", ".", "column_names", "("],
        ),
        (
            "sdk/src/odbc/ffi/statement/fetch.rs",
            &["result_set", ".", "column_type_code", "("],
        ),
        (
            "sdk/src/odbc/ffi/statement/mod.rs",
            &["result_set", ".", "columns", "("],
        ),
        (
            "sdk/src/odbc/handles/statement.rs",
            &["result_set", ".", "columns", "("],
        ),
    ];
    for (file, pattern) in required {
        let source = read_source(file);
        let tokens = production_tokens(&source);
        if !contains_seq(&tokens, pattern) {
            failures.push(format!("`{file}` must call `{}`", pattern.join("")));
        }
    }

    assert!(
        failures.is_empty(),
        "caller proto-boundary contract failed:\n  - {}",
        failures.join("\n  - ")
    );
}
