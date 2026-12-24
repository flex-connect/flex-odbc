//! Red contract tests for the server-operation-enum spec
//! (`docs/test-specs/phase-11/server-operation-enum.md`).
//!
//! These read the repository tree directly. They fail on the current tree and
//! pass once the coder generates `Operation` from the `Request.body` oneof,
//! changes `RequestContext.operation` to that enum, makes the C# and Java
//! dispatchers exhaustive, and amends ADR 0007 §4a.

#![allow(clippy::too_many_lines)]

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

const GOVERNED: [&str; 27] = [
    "connect",
    "prepare",
    "execute",
    "exec_direct",
    "fetch",
    "get_info",
    "get_type_info",
    "get_tables",
    "get_columns",
    "get_primary_keys",
    "get_foreign_keys",
    "get_statistics",
    "get_procedures",
    "get_procedure_columns",
    "get_table_privileges",
    "get_column_privileges",
    "get_special_columns",
    "describe_param",
    "set_attribute",
    "get_attribute",
    "refresh_auth",
    "set_pos",
    "bulk",
    "more_results",
    "enumerate",
    "end_tran",
    "browse_connect",
];

const EXEMPT: [&str; 11] = [
    "hello",
    "alloc_env",
    "free_env",
    "set_env_attr",
    "alloc_connect",
    "disconnect",
    "free_connect",
    "free_stmt",
    "free_cursor",
    "auth_config",
    "cancel",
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

/// Collect the contents of Rust string literals (normal and raw), skipping
/// comments and char literals.
fn rust_string_literals(source: &str) -> Vec<String> {
    let bytes = source.as_bytes();
    let mut out = Vec::new();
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
                        end = cursor;
                        break;
                    }
                }
                cursor += 1;
            }
            out.push(source[content_start..end].to_string());
            index = if end < bytes.len() {
                end + 1 + hash_count
            } else {
                bytes.len()
            };
            continue;
        }
        if let Some(end) = char_literal_end(bytes, index) {
            index = end;
            continue;
        }
        if bytes[index] == b'"' {
            index += 1;
            let mut content = String::new();
            while index < bytes.len() {
                if bytes[index] == b'\\' && index + 1 < bytes.len() {
                    content.push(bytes[index + 1] as char);
                    index += 2;
                } else if bytes[index] == b'"' {
                    index += 1;
                    break;
                } else {
                    let ch = source[index..].chars().next().unwrap_or('\0');
                    content.push(ch);
                    index += ch.len_utf8();
                }
            }
            out.push(content);
            continue;
        }
        let ch = source[index..].chars().next().unwrap_or('\0');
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

fn contains_wildcard_arm(tokens: &[String]) -> bool {
    tokens
        .windows(3)
        .any(|window| window[0] == "_" && window[1] == "=" && window[2] == ">")
}

fn fn_body_tokens(cleaned: &str, name: &str) -> Option<Vec<String>> {
    let tokens = tokenize(cleaned);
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

fn struct_field_type(cleaned: &str, struct_name: &str, field_name: &str) -> Option<String> {
    let tokens = tokenize(cleaned);
    let mut index = 0;
    while index + 1 < tokens.len() {
        if tokens[index] == "struct" && tokens[index + 1] == struct_name {
            let mut cursor = index + 2;
            while cursor < tokens.len() && tokens[cursor] != "{" {
                cursor += 1;
            }
            if cursor >= tokens.len() {
                return None;
            }
            cursor += 1;
            let mut depth = 1usize;
            while cursor < tokens.len() {
                if tokens[cursor] == "{" {
                    depth += 1;
                } else if tokens[cursor] == "}" {
                    depth -= 1;
                    if depth == 0 {
                        return None;
                    }
                } else if depth == 1
                    && tokens[cursor] == field_name
                    && tokens.get(cursor + 1).map(String::as_str) == Some(":")
                {
                    let mut type_tokens = Vec::new();
                    let mut type_cursor = cursor + 2;
                    let mut inner_depth = 0usize;
                    while type_cursor < tokens.len() {
                        let token = tokens[type_cursor].as_str();
                        if token == "(" || token == "[" || token == "<" {
                            inner_depth += 1;
                        } else if token == ")" || token == "]" || token == ">" {
                            if inner_depth == 0 {
                                break;
                            }
                            inner_depth -= 1;
                        } else if inner_depth == 0 && (token == "," || token == "}") {
                            break;
                        }
                        type_tokens.push(tokens[type_cursor].clone());
                        type_cursor += 1;
                    }
                    return Some(type_tokens.join(""));
                }
                cursor += 1;
            }
            return None;
        }
        index += 1;
    }
    None
}

fn uses_proto_operation(cleaned: &str) -> bool {
    let tokens = tokenize(cleaned);
    let mut index = 0;
    while index < tokens.len() {
        if tokens[index] == "use" {
            let mut cursor = index + 1;
            let mut has_proto = false;
            let mut has_operation = false;
            while cursor < tokens.len() && tokens[cursor] != ";" {
                if tokens[cursor] == "flex_odbc_proto" {
                    has_proto = true;
                }
                if tokens[cursor] == "Operation" {
                    has_operation = true;
                }
                cursor += 1;
            }
            if has_proto && has_operation {
                return true;
            }
            index = cursor + 1;
        } else {
            index += 1;
        }
    }
    tokens.windows(4).any(|window| {
        window[0] == "flex_odbc_proto"
            && window[1] == ":"
            && window[2] == ":"
            && window[3] == "Operation"
    })
}

fn pub_use_exports(cleaned: &str, name: &str) -> bool {
    let tokens = tokenize(cleaned);
    let mut index = 0;
    while index + 1 < tokens.len() {
        if tokens[index] == "pub" && tokens[index + 1] == "use" {
            let mut cursor = index + 2;
            while cursor < tokens.len() && tokens[cursor] != ";" {
                if tokens[cursor] == name {
                    return true;
                }
                cursor += 1;
            }
            index = cursor + 1;
        } else {
            index += 1;
        }
    }
    false
}

fn defines_enum(cleaned: &str, name: &str) -> bool {
    let tokens = tokenize(cleaned);
    tokens
        .windows(2)
        .any(|window| window[0] == "enum" && window[1] == name)
}

fn is_operation_type(field_type: &str) -> bool {
    if field_type.contains('&') || field_type.contains("str") {
        return false;
    }
    field_type == "Operation" || field_type.ends_with("::Operation")
}

fn proto_implements_display(root: &Path) -> bool {
    for relative in [
        "crates/flex-odbc-proto/build.rs",
        "crates/flex-odbc-proto/src/lib.rs",
    ] {
        if let Ok(text) = read_normalized(&root.join(relative))
            && strip_rust_comments_only(&text).contains("Display")
        {
            return true;
        }
    }
    false
}

fn request_oneof_fields(root: &Path) -> Result<Vec<String>, String> {
    let text = read_normalized(&root.join("proto/driver.proto"))?;
    let mut in_oneof = false;
    let mut fields = Vec::new();
    for line in text.lines() {
        let trimmed = line.trim();
        if !in_oneof {
            if trimmed.starts_with("oneof body") && trimmed.contains('{') {
                in_oneof = true;
            }
            continue;
        }
        if trimmed.starts_with('}') {
            break;
        }
        let without_comment = match trimmed.split_once("//") {
            Some((before, _)) => before.trim(),
            None => trimmed,
        };
        if without_comment.is_empty() {
            continue;
        }
        let Some((before_eq, _)) = without_comment.split_once('=') else {
            continue;
        };
        let Some(name) = before_eq.split_whitespace().last() else {
            continue;
        };
        fields.push(name.to_string());
    }
    if fields.is_empty() {
        return Err("proto/driver.proto: no Request.body oneof fields found".to_string());
    }
    Ok(fields)
}

fn snake_to_pascal(name: &str) -> String {
    let mut out = String::new();
    for segment in name.split('_') {
        let mut chars = segment.chars();
        if let Some(first) = chars.next() {
            out.extend(first.to_uppercase());
            out.push_str(chars.as_str());
        }
    }
    out
}

fn snake_to_upper(name: &str) -> String {
    name.to_ascii_uppercase()
}

fn strip_c_like_comments(source: &str) -> String {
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
            while index < bytes.len() {
                if bytes[index] == b'*' && index + 1 < bytes.len() && bytes[index + 1] == b'/' {
                    index += 2;
                    break;
                }
                if bytes[index] == b'\n' {
                    out.push('\n');
                }
                index += 1;
            }
            continue;
        }
        if bytes[index] == b'"' {
            out.push('"');
            index += 1;
            while index < bytes.len() {
                if bytes[index] == b'\\' && index + 1 < bytes.len() {
                    out.push(bytes[index] as char);
                    out.push(bytes[index + 1] as char);
                    index += 2;
                } else if bytes[index] == b'"' {
                    out.push('"');
                    index += 1;
                    break;
                } else {
                    let ch = source[index..].chars().next().unwrap_or('\0');
                    out.push(ch);
                    index += ch.len_utf8();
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

fn strip_c_like_strings(source: &str) -> String {
    let bytes = source.as_bytes();
    let mut out = String::with_capacity(source.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'"' {
            out.push(' ');
            index += 1;
            while index < bytes.len() {
                if bytes[index] == b'\\' && index + 1 < bytes.len() {
                    index += 2;
                } else if bytes[index] == b'"' {
                    index += 1;
                    break;
                } else {
                    if bytes[index] == b'\n' {
                        out.push('\n');
                    }
                    index += 1;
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

fn method_body(text: &str, signature: &str) -> Option<String> {
    let start = text.find(signature)?;
    let after = &text[start..];
    let open = after.find('{')?;
    let body_start = start + open + 1;
    let bytes = text.as_bytes();
    let mut depth = 1usize;
    let mut index = body_start;
    while index < bytes.len() {
        match bytes[index] {
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(text[body_start..index].to_string());
                }
            }
            _ => {}
        }
        index += 1;
    }
    None
}

fn c_like_string_literals(source: &str) -> Vec<String> {
    let bytes = source.as_bytes();
    let mut out = Vec::new();
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'"' {
            index += 1;
            let mut content = String::new();
            while index < bytes.len() {
                if bytes[index] == b'\\' && index + 1 < bytes.len() {
                    content.push(bytes[index + 1] as char);
                    index += 2;
                } else if bytes[index] == b'"' {
                    index += 1;
                    break;
                } else {
                    let ch = source[index..].chars().next().unwrap_or('\0');
                    content.push(ch);
                    index += ch.len_utf8();
                }
            }
            out.push(content);
            continue;
        }
        let ch = source[index..].chars().next().unwrap_or('\0');
        index += ch.len_utf8();
    }
    out
}

fn markdown_section<'a>(text: &'a str, heading_prefix: &str) -> Option<&'a str> {
    let start = text.find(heading_prefix)?;
    let after_start = &text[start..];
    let body_start = match after_start.find('\n') {
        Some(offset) => start + offset + 1,
        None => text.len(),
    };
    let tail = &text[body_start..];
    let end = match tail.find("\n### ") {
        Some(offset) => body_start + offset,
        None => text.len(),
    };
    Some(&text[start..end])
}

#[test]
fn operation_enum_is_generated_from_the_request_oneof() {
    let root = repo_root();
    let mut failures = Vec::new();

    let build_rs_path = root.join("crates/flex-odbc-proto/build.rs");
    match read_normalized(&build_rs_path) {
        Ok(text) => {
            let comment_stripped = strip_rust_comments_only(&text);
            let compact: String = comment_stripped
                .chars()
                .filter(|ch| !ch.is_whitespace())
                .collect();
            if !comment_stripped.contains("driver.proto") {
                failures.push(
                    "crates/flex-odbc-proto/build.rs must read proto/driver.proto".to_string(),
                );
            }
            if !comment_stripped.contains("oneof") {
                failures.push(
                    "crates/flex-odbc-proto/build.rs must parse the Request.body oneof".to_string(),
                );
            }
            if !compact.contains("pubenumOperation") {
                failures.push(
                    "crates/flex-odbc-proto/build.rs must emit `pub enum Operation`".to_string(),
                );
            }
            if !compact.contains("Copy") {
                failures.push(
                    "crates/flex-odbc-proto/build.rs must derive Copy for Operation".to_string(),
                );
            }
            if !compact.contains("pubfnof") || !compact.contains("->Operation") {
                failures.push(
                    "crates/flex-odbc-proto/build.rs must emit `pub fn of(...) -> Operation`"
                        .to_string(),
                );
            }
            if !compact.contains("pubconstfngoverned") || !compact.contains("->bool") {
                failures.push(
                    "crates/flex-odbc-proto/build.rs must emit `pub const fn governed(self) -> bool`"
                        .to_string(),
                );
            }
            if !compact.contains("pubconstfnas_str") || !compact.contains("->&'staticstr") {
                failures.push(
                    "crates/flex-odbc-proto/build.rs must emit `pub const fn as_str(self) -> &'static str`"
                        .to_string(),
                );
            }
            let literals = rust_string_literals(&text);
            let joined: String = literals.join("\n");
            if !joined.contains("request::Body::") {
                failures.push(
                    "crates/flex-odbc-proto/build.rs must emit request::Body match arms"
                        .to_string(),
                );
            }
            for literal in &literals {
                let compact_literal: String =
                    literal.chars().filter(|ch| !ch.is_whitespace()).collect();
                if compact_literal.contains("_=>") {
                    failures.push(format!(
                        "crates/flex-odbc-proto/build.rs emits a wildcard arm in generated code: {literal:?}"
                    ));
                }
            }
        }
        Err(error) => failures.push(error),
    }

    let lib_rs_path = root.join("crates/flex-odbc-proto/src/lib.rs");
    match read_normalized(&lib_rs_path) {
        Ok(text) => {
            let comment_stripped = strip_rust_comments_only(&text);
            if !comment_stripped.contains("include!")
                || !comment_stripped.contains("dev.flexconnect.odbc.rs")
            {
                failures.push(
                    "crates/flex-odbc-proto/src/lib.rs must include the generated module"
                        .to_string(),
                );
            }
            let cleaned = strip_rust_comments_and_strings(&text);
            if defines_enum(&cleaned, "Operation") {
                failures.push(
                    "crates/flex-odbc-proto/src/lib.rs must not hand-write `enum Operation`; it is generated"
                        .to_string(),
                );
            }
        }
        Err(error) => failures.push(error),
    }

    match request_oneof_fields(&root) {
        Ok(fields) => {
            if fields.len() != 38 {
                failures.push(format!(
                    "proto/driver.proto Request.body oneof has {} fields, expected 38",
                    fields.len()
                ));
            }
            let field_set: BTreeSet<String> = fields.iter().cloned().collect();
            let governed_set: BTreeSet<String> =
                GOVERNED.iter().map(|name| (*name).to_string()).collect();
            let exempt_set: BTreeSet<String> =
                EXEMPT.iter().map(|name| (*name).to_string()).collect();
            if governed_set.len() != 27 || exempt_set.len() != 11 {
                failures.push(
                    "the governed/exempt lists must contain 27 and 11 distinct names".to_string(),
                );
            }
            if governed_set.intersection(&exempt_set).next().is_some() {
                failures.push("the governed and exempt lists must be disjoint".to_string());
            }
            let mut union = governed_set;
            union.extend(exempt_set);
            if union != field_set {
                failures.push(
                    "the governed and exempt lists must partition the Request.body oneof fields"
                        .to_string(),
                );
            }
        }
        Err(error) => failures.push(error),
    }

    assert!(
        failures.is_empty(),
        "generated Operation enum:\n{}",
        failures.join("\n")
    );
}

#[test]
fn server_request_context_uses_the_generated_operation() {
    let root = repo_root();
    let mut failures = Vec::new();

    let auth_path = root.join("crates/flex-odbc-server/src/authorization.rs");
    match read_normalized(&auth_path) {
        Ok(text) => {
            let cleaned = strip_rust_comments_and_strings(&text);

            if !uses_proto_operation(&cleaned) {
                failures.push(
                    "crates/flex-odbc-server/src/authorization.rs must import/use flex_odbc_proto::Operation"
                        .to_string(),
                );
            }
            if defines_enum(&cleaned, "Operation") {
                failures.push(
                    "crates/flex-odbc-server/src/authorization.rs must not define its own `enum Operation`"
                        .to_string(),
                );
            }
            match struct_field_type(&cleaned, "RequestContext", "operation") {
                Some(field_type) => {
                    if !is_operation_type(&field_type) {
                        failures.push(format!(
                            "RequestContext.operation must be the generated Operation type, found `{field_type}`"
                        ));
                    }
                }
                None => failures.push(
                    "crates/flex-odbc-server/src/authorization.rs: RequestContext.operation field not found"
                        .to_string(),
                ),
            }
            match fn_body_tokens(&cleaned, "request_context") {
                Some(body) => {
                    if contains_wildcard_arm(&body) {
                        failures.push(
                            "crates/flex-odbc-server/src/authorization.rs: request_context must not have a `_ =>` wildcard arm"
                                .to_string(),
                        );
                    }
                }
                None => failures.push(
                    "crates/flex-odbc-server/src/authorization.rs: request_context function not found"
                        .to_string(),
                ),
            }
            match fn_body_tokens(&cleaned, "governed_operation") {
                Some(body) => {
                    if contains_wildcard_arm(&body) {
                        failures.push(
                            "crates/flex-odbc-server/src/authorization.rs: governed_operation must not have a `_ =>` wildcard arm"
                                .to_string(),
                        );
                    }
                }
                None => failures.push(
                    "crates/flex-odbc-server/src/authorization.rs: governed_operation function not found"
                        .to_string(),
                ),
            }
            let literals = rust_string_literals(&text);
            if !literals
                .iter()
                .any(|literal| literal.contains("operation={}"))
            {
                failures.push(
                    "crates/flex-odbc-server/src/authorization.rs: format_audit_line must keep `operation={}`"
                        .to_string(),
                );
            }
            match fn_body_tokens(&cleaned, "format_audit_line") {
                Some(body) => {
                    if !body.iter().any(|token| token == "operation") {
                        failures.push(
                            "crates/flex-odbc-server/src/authorization.rs: format_audit_line must render the operation"
                                .to_string(),
                        );
                    }
                    let uses_as_str = body.iter().any(|token| token == "as_str");
                    if !uses_as_str && !proto_implements_display(&root) {
                        failures.push(
                            "crates/flex-odbc-server/src/authorization.rs: format_audit_line must render the frozen entry name via as_str or Display"
                                .to_string(),
                        );
                    }
                }
                None => failures.push(
                    "crates/flex-odbc-server/src/authorization.rs: format_audit_line function not found"
                        .to_string(),
                ),
            }
        }
        Err(error) => failures.push(error),
    }

    let lib_path = root.join("crates/flex-odbc-server/src/lib.rs");
    match read_normalized(&lib_path) {
        Ok(text) => {
            let cleaned = strip_rust_comments_and_strings(&text);
            if !pub_use_exports(&cleaned, "Operation") {
                failures.push(
                    "crates/flex-odbc-server/src/lib.rs must re-export Operation".to_string(),
                );
            }
        }
        Err(error) => failures.push(error),
    }

    assert!(
        failures.is_empty(),
        "server RequestContext operation type:\n{}",
        failures.join("\n")
    );
}

#[test]
fn csharp_dispatcher_is_exhaustive() {
    let root = repo_root();
    let mut failures = Vec::new();

    let fields = match request_oneof_fields(&root) {
        Ok(fields) => fields,
        Err(error) => {
            failures.push(error);
            Vec::new()
        }
    };
    if fields.len() != 38 {
        failures.push(format!(
            "proto/driver.proto Request.body oneof has {} fields, expected 38",
            fields.len()
        ));
    }

    let path = root.join("samples/csharp-sample/src/Server/GrpcService.cs");
    match read_normalized(&path) {
        Ok(text) => {
            let comment_stripped = strip_c_like_comments(&text);
            let body = match method_body(&comment_stripped, "GovernedOperation(Request request)") {
                Some(body) => body,
                None => {
                    failures.push(
                        "samples/csharp-sample/src/Server/GrpcService.cs: GovernedOperation method not found"
                            .to_string(),
                    );
                    String::new()
                }
            };
            let compact: String = body.chars().filter(|ch| !ch.is_whitespace()).collect();
            if compact.contains("_=>") {
                failures.push(
                    "samples/csharp-sample/src/Server/GrpcService.cs: GovernedOperation must not have a `_ =>` arm"
                        .to_string(),
                );
            }
            for field in &fields {
                let member = snake_to_pascal(field);
                let needle = format!("Request.BodyOneofCase.{member}");
                if !body.contains(&needle) {
                    failures.push(format!(
                        "samples/csharp-sample/src/Server/GrpcService.cs: GovernedOperation must list {needle}"
                    ));
                }
            }
            if !body.contains("Request.BodyOneofCase.None") {
                failures.push(
                    "samples/csharp-sample/src/Server/GrpcService.cs: GovernedOperation must list Request.BodyOneofCase.None"
                        .to_string(),
                );
            }
            let literal_set: BTreeSet<String> = c_like_string_literals(&body).into_iter().collect();
            let governed_set: BTreeSet<String> =
                GOVERNED.iter().map(|name| (*name).to_string()).collect();
            if literal_set != governed_set {
                failures.push(format!(
                    "samples/csharp-sample/src/Server/GrpcService.cs: GovernedOperation string literals must be exactly the 27 governed names; found {literal_set:?}"
                ));
            }
            for name in GOVERNED {
                let member = snake_to_pascal(name);
                let arrow = format!("Request.BodyOneofCase.{member}=>\"{name}\"");
                let colon = format!("Request.BodyOneofCase.{member}:return\"{name}\"");
                if !compact.contains(&arrow) && !compact.contains(&colon) {
                    failures.push(format!(
                        "samples/csharp-sample/src/Server/GrpcService.cs: GovernedOperation must map {member} to \"{name}\""
                    ));
                }
            }
            if !contains_identifier(&body, "null") {
                failures.push(
                    "samples/csharp-sample/src/Server/GrpcService.cs: GovernedOperation must return null for exempt/None cases"
                        .to_string(),
                );
            }
        }
        Err(error) => failures.push(error),
    }

    assert!(
        failures.is_empty(),
        "C# dispatcher:\n{}",
        failures.join("\n")
    );
}

#[test]
fn java_dispatcher_is_exhaustive() {
    let root = repo_root();
    let mut failures = Vec::new();

    let fields = match request_oneof_fields(&root) {
        Ok(fields) => fields,
        Err(error) => {
            failures.push(error);
            Vec::new()
        }
    };
    if fields.len() != 38 {
        failures.push(format!(
            "proto/driver.proto Request.body oneof has {} fields, expected 38",
            fields.len()
        ));
    }

    let path =
        root.join("samples/java-sample/src/main/java/dev/flexconnect/odbc/server/GrpcService.java");
    match read_normalized(&path) {
        Ok(text) => {
            let comment_stripped = strip_c_like_comments(&text);
            let body = match method_body(&comment_stripped, "governedOperation(Request request)") {
                Some(body) => body,
                None => {
                    failures.push(
                        "samples/java-sample/src/main/java/dev/flexconnect/odbc/server/GrpcService.java: governedOperation method not found"
                            .to_string(),
                    );
                    String::new()
                }
            };
            let body_no_strings = strip_c_like_strings(&body);
            let tokens = tokenize(&body_no_strings);
            if tokens.iter().any(|token| token == "default") {
                failures.push(
                    "samples/java-sample/src/main/java/dev/flexconnect/odbc/server/GrpcService.java: governedOperation must not have a `default` arm"
                        .to_string(),
                );
            }
            for field in &fields {
                let member = snake_to_upper(field);
                if !contains_identifier(&body_no_strings, &member) {
                    failures.push(format!(
                        "samples/java-sample/src/main/java/dev/flexconnect/odbc/server/GrpcService.java: governedOperation must list {member}"
                    ));
                }
            }
            if !contains_identifier(&body_no_strings, "BODY_NOT_SET") {
                failures.push(
                    "samples/java-sample/src/main/java/dev/flexconnect/odbc/server/GrpcService.java: governedOperation must list BODY_NOT_SET"
                        .to_string(),
                );
            }
            let literal_set: BTreeSet<String> = c_like_string_literals(&body).into_iter().collect();
            let governed_set: BTreeSet<String> =
                GOVERNED.iter().map(|name| (*name).to_string()).collect();
            if literal_set != governed_set {
                failures.push(format!(
                    "samples/java-sample/src/main/java/dev/flexconnect/odbc/server/GrpcService.java: governedOperation string literals must be exactly the 27 governed names; found {literal_set:?}"
                ));
            }
            let compact: String = body.chars().filter(|ch| !ch.is_whitespace()).collect();
            for name in GOVERNED {
                let member = snake_to_upper(name);
                let arrow = format!("case{member}->\"{name}\"");
                let colon = format!("case{member}:return\"{name}\"");
                if !compact.contains(&arrow) && !compact.contains(&colon) {
                    failures.push(format!(
                        "samples/java-sample/src/main/java/dev/flexconnect/odbc/server/GrpcService.java: governedOperation must map {member} to \"{name}\""
                    ));
                }
            }
            if !contains_identifier(&body_no_strings, "null") {
                failures.push(
                    "samples/java-sample/src/main/java/dev/flexconnect/odbc/server/GrpcService.java: governedOperation must return null for exempt/BODY_NOT_SET cases"
                        .to_string(),
                );
            }
        }
        Err(error) => failures.push(error),
    }

    assert!(
        failures.is_empty(),
        "Java dispatcher:\n{}",
        failures.join("\n")
    );
}

#[test]
fn adr_0007_section_4a_records_the_operation_enum() {
    let root = repo_root();
    let mut failures = Vec::new();

    let adr_path = root.join("docs/adr/0007-grpc-transport.md");
    match read_normalized(&adr_path) {
        Ok(text) => {
            let section = match markdown_section(&text, "### 4a.") {
                Some(section) => section,
                None => {
                    failures
                        .push("docs/adr/0007-grpc-transport.md: section 4a not found".to_string());
                    ""
                }
            };
            if !contains_identifier(section, "Operation") {
                failures.push(
                    "docs/adr/0007-grpc-transport.md §4a must mention the generated `Operation` enum"
                        .to_string(),
                );
            }
            let lower = section.to_ascii_lowercase();
            if !lower.contains("generated") {
                failures.push(
                    "docs/adr/0007-grpc-transport.md §4a must record that the classification is generated from the proto oneof"
                        .to_string(),
                );
            }
            if !lower.contains("exhaustive") {
                failures.push(
                    "docs/adr/0007-grpc-transport.md §4a must record the exhaustive classification"
                        .to_string(),
                );
            }
            if section.contains("operation name (the frozen") {
                failures.push(
                    "docs/adr/0007-grpc-transport.md §4a must no longer describe the request context as carrying a string operation name"
                        .to_string(),
                );
            }
            if !section.contains("C#") || !section.contains("Java") {
                failures.push(
                    "docs/adr/0007-grpc-transport.md §4a must record that the C# and Java dispatchers are exhaustive"
                        .to_string(),
                );
            }
            if !section.contains("Amendment") {
                failures.push(
                    "docs/adr/0007-grpc-transport.md §4a must record the amendment inline"
                        .to_string(),
                );
            }
        }
        Err(error) => failures.push(error),
    }

    let grill_notes = root.join("docs/adr/0007-grpc-transport-grill-notes.md");
    if grill_notes.exists() {
        failures.push(
            "docs/adr/0007-grpc-transport-grill-notes.md must not be created; ADR 0007 is grandfathered"
                .to_string(),
        );
    }

    assert!(
        failures.is_empty(),
        "ADR 0007 §4a:\n{}",
        failures.join("\n")
    );
}
