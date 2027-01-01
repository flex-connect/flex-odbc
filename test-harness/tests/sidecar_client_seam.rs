//! Red contract tests for the sidecar client seam and explicit handle parents
//! spec (`docs/test-specs/phase-11/sidecar-client-seam.md`, ADR 0024).
//!
//! These read the repository tree directly. They fail on the pre-refactor tree
//! and pass once the coder adds `SidecarClient`/`SidecarConnector` and the
//! connector injection, explicit parent handles with `Weak` child maps, the
//! FFI context extractor and removal guard, narrowed visibility, the fake
//! client/connector seam, and the named unit tests.

#![allow(clippy::too_many_lines)]

use std::collections::{BTreeMap, BTreeSet};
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

fn is_test_only_file(root: &Path, relative: &str) -> bool {
    if relative.contains("/tests/") {
        return true;
    }
    declared_under_cfg_test(root, relative)
}

fn declared_under_cfg_test(root: &Path, relative: &str) -> bool {
    let path = Path::new(relative);
    let (parent_dir, module_name) =
        if path.file_name().and_then(|name| name.to_str()) == Some("mod.rs") {
            let Some(dir) = path.parent() else {
                return false;
            };
            let Some(name) = dir.file_name().and_then(|name| name.to_str()) else {
                return false;
            };
            let Some(grandparent) = dir.parent() else {
                return false;
            };
            (grandparent.to_path_buf(), name.to_string())
        } else {
            let Some(stem) = path.file_stem().and_then(|stem| stem.to_str()) else {
                return false;
            };
            (
                path.parent().unwrap_or_else(|| Path::new("")).to_path_buf(),
                stem.to_string(),
            )
        };
    let parent_mod = root.join(&parent_dir).join("mod.rs");
    let parent_file = if parent_mod.is_file() {
        parent_mod
    } else {
        let mut name = parent_dir.as_os_str().to_os_string();
        name.push(".rs");
        root.join(name)
    };
    let Ok(parent_text) = read_normalized(&parent_file) else {
        return false;
    };
    let cleaned = strip_rust_comments_and_strings(&parent_text);
    let bytes = cleaned.as_bytes();
    let mut index = 0;
    while index < cleaned.len() {
        if let Some(attr_end) = match_cfg_test_attr(&cleaned, index) {
            let mut cursor = attr_end;
            loop {
                cursor = skip_ws(bytes, cursor);
                if bytes.get(cursor) == Some(&b'#')
                    && let Some(end) = skip_attribute(&cleaned, cursor)
                {
                    cursor = end;
                    continue;
                }
                break;
            }
            cursor = skip_ws(bytes, cursor);
            if starts_with_ident(&cleaned, cursor, "mod") {
                cursor += 3;
                cursor = skip_ws(bytes, cursor);
                if starts_with_ident(&cleaned, cursor, &module_name) {
                    cursor += module_name.len();
                    cursor = skip_ws(bytes, cursor);
                    if bytes.get(cursor) == Some(&b';') {
                        return true;
                    }
                }
            }
            index += 1;
            continue;
        }
        let ch = cleaned[index..].chars().next().unwrap_or('\0');
        index += ch.len_utf8();
    }
    false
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

fn has_sequence(tokens: &[String], sequence: &[&str]) -> bool {
    if sequence.is_empty() || sequence.len() > tokens.len() {
        return false;
    }
    tokens.windows(sequence.len()).any(|window| {
        window
            .iter()
            .zip(sequence)
            .all(|(actual, want)| actual.as_str() == *want)
    })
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
            if j < tokens.len() && tokens[j] == "{" {
                let end = matching_close(tokens, j, "{", "}")?;
                return Some(parse_fields(&tokens[j + 1..end]));
            }
            return None;
        }
        i += 1;
    }
    None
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

fn fn_signatures_in_impls(tokens: &[String], type_name: &str) -> BTreeMap<String, FnSig> {
    let mut sigs = BTreeMap::new();
    for block in impl_blocks_tokens(tokens, type_name) {
        for (name, sig) in parse_fn_signatures_tokens(&block) {
            sigs.insert(name, sig);
        }
    }
    sigs
}

fn find_trait_body(tokens: &[String], name: &str) -> Option<Vec<String>> {
    let mut i = 0;
    while i + 1 < tokens.len() {
        if tokens[i] == "trait" && tokens[i + 1] == name {
            let mut j = i + 2;
            while j < tokens.len() && tokens[j] != "{" {
                j += 1;
            }
            if j >= tokens.len() {
                return None;
            }
            let end = matching_close(tokens, j, "{", "}")?;
            return Some(tokens[j + 1..end].to_vec());
        }
        i += 1;
    }
    None
}

fn find_impl_block_range(tokens: &[String], type_name: &str) -> Option<(usize, usize)> {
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
            return Some((brace_index + 1, end));
        }
        i = brace_index + 1;
    }
    None
}

fn find_fn_body_range(tokens: &[String], name: &str) -> Option<(usize, usize)> {
    let mut i = 0;
    while i + 1 < tokens.len() {
        if tokens[i] == "fn" && tokens[i + 1] == name {
            let mut j = i + 2;
            while j < tokens.len() && tokens[j] != "(" {
                j += 1;
            }
            if j >= tokens.len() {
                return None;
            }
            let close = matching_close(tokens, j, "(", ")")?;
            let mut k = close + 1;
            while k < tokens.len() && tokens[k] != "{" && tokens[k] != ";" {
                k += 1;
            }
            if k >= tokens.len() || tokens[k] == ";" {
                return None;
            }
            let end = matching_close(tokens, k, "{", "}")?;
            return Some((k + 1, end));
        }
        i += 1;
    }
    None
}

fn impl_resolve_range(tokens: &[String], type_name: &str) -> Option<(usize, usize)> {
    let (start, end) = find_impl_block_range(tokens, type_name)?;
    let (rel_start, rel_end) = find_fn_body_range(&tokens[start..end], "resolve")?;
    Some((start + rel_start, start + rel_end))
}

fn has_pub_crate_before(tokens: &[String], index: usize) -> bool {
    index >= 4
        && tokens[index - 4] == "pub"
        && tokens[index - 3] == "("
        && tokens[index - 2] == "crate"
        && tokens[index - 1] == ")"
}

fn assert_pub_crate_fn(tokens: &[String], name: &str, label: &str, failures: &mut Vec<String>) {
    if !has_sequence(tokens, &["pub", "(", "crate", ")", "fn", name]) {
        failures.push(format!(
            "{label}: `fn {name}` must be declared `pub(crate)`"
        ));
    }
    if has_sequence(tokens, &["pub", "fn", name]) {
        failures.push(format!("{label}: `fn {name}` must not be plain `pub`"));
    }
}

fn lookup_call_at(tokens: &[String], index: usize) -> Option<&'static str> {
    let token = tokens.get(index)?.as_str();
    if matches!(
        token,
        "get_env" | "get_dbc" | "get_stmt" | "get_desc" | "get_stmt_and_dbc"
    ) && tokens.get(index + 1).map(String::as_str) == Some("(")
    {
        return Some(match token {
            "get_env" => "get_env",
            "get_dbc" => "get_dbc",
            "get_stmt" => "get_stmt",
            "get_desc" => "get_desc",
            _ => "get_stmt_and_dbc",
        });
    }
    if token == "get"
        && tokens.get(index + 1).map(String::as_str) == Some("(")
        && index >= 3
        && tokens[index - 1] == ":"
        && tokens[index - 2] == ":"
        && matches!(
            tokens[index - 3].as_str(),
            "handles" | "super" | "registry" | "odbc"
        )
    {
        return Some("get");
    }
    None
}

fn lookup_indices(tokens: &[String]) -> Vec<(usize, &'static str)> {
    let mut found = Vec::new();
    for index in 0..tokens.len() {
        if let Some(name) = lookup_call_at(tokens, index) {
            found.push((index, name));
        }
    }
    found
}

#[derive(Debug, Clone)]
struct UseImport {
    path: Vec<String>,
    name: String,
    is_pub: bool,
}

fn is_public_use_before(tokens: &[String], use_index: usize) -> bool {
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
            let is_pub = is_public_use_before(&tokens, index);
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

fn module_doc(path: &Path) -> Result<String, String> {
    let text = read_normalized(path)?;
    let mut doc = String::new();
    for line in text.lines() {
        let trimmed = line.trim_start();
        if let Some(rest) = trimmed.strip_prefix("//!") {
            doc.push_str(rest);
            doc.push('\n');
        } else if trimmed.is_empty() {
            continue;
        } else {
            break;
        }
    }
    Ok(doc)
}

#[test]
fn sidecar_client_trait_is_object_safe_and_complete() {
    let root = repo_root();
    let sidecar_path = root.join("sdk/src/sidecar.rs");
    let mut failures = Vec::new();

    let tokens = match read_non_test_cleaned(&sidecar_path) {
        Ok(cleaned) => tokenize(&cleaned),
        Err(error) => {
            failures.push(error);
            Vec::new()
        }
    };

    let full_tokens = match read_normalized(&sidecar_path) {
        Ok(text) => tokenize(&strip_rust_comments_and_strings(&text)),
        Err(error) => {
            failures.push(error);
            Vec::new()
        }
    };

    // Trait declaration: pub(crate) trait SidecarClient: Send + Sync + 'static
    let trait_index = full_tokens
        .windows(2)
        .position(|window| window[0] == "trait" && window[1] == "SidecarClient");
    match trait_index {
        Some(index) => {
            if !has_pub_crate_before(&full_tokens, index) {
                failures.push("sidecar.rs: SidecarClient must be `pub(crate)`".to_string());
            }
            let mut j = index + 2;
            while j < full_tokens.len() && full_tokens[j] != "{" {
                j += 1;
            }
            let bounds = &full_tokens[index + 2..j.min(full_tokens.len())];
            if !bounds.iter().any(|t| t == "Send") || !bounds.iter().any(|t| t == "Sync") {
                failures.push("sidecar.rs: SidecarClient must have Send + Sync bounds".to_string());
            }
            let has_static = bounds
                .windows(2)
                .any(|window| window[0] == "'" && window[1] == "static");
            if !has_static {
                failures.push("sidecar.rs: SidecarClient must have a 'static bound".to_string());
            }
        }
        None => failures.push("sidecar.rs: missing `trait SidecarClient`".to_string()),
    }

    // Object safety: every trait method takes &self, no generics.
    match find_trait_body(&full_tokens, "SidecarClient") {
        Some(body) => {
            let mut i = 0;
            while i + 1 < body.len() {
                if body[i] != "fn" {
                    i += 1;
                    continue;
                }
                let name = body[i + 1].clone();
                if i + 2 < body.len() && body[i + 2] == "<" {
                    failures.push(format!(
                        "sidecar.rs: SidecarClient::{name} must not be generic"
                    ));
                }
                let mut j = i + 2;
                while j < body.len() && body[j] != "(" {
                    j += 1;
                }
                if j >= body.len() {
                    i += 1;
                    continue;
                }
                if let Some(close) = matching_close(&body, j, "(", ")") {
                    let params = &body[j + 1..close];
                    let receiver_ok = params.len() >= 2 && params[0] == "&" && params[1] == "self";
                    if !receiver_ok {
                        failures.push(format!(
                            "sidecar.rs: SidecarClient::{name} must take `&self`"
                        ));
                    }
                    i = close + 1;
                } else {
                    i += 1;
                }
            }
            let sigs = parse_fn_signatures_tokens(&body);
            let expect_params = [
                ("request", 3usize),
                ("request_until", 3),
                ("request_internal", 4),
                ("notify", 5),
                ("cancel", 2),
                ("shutdown", 0),
                ("capabilities", 0),
                ("install_capabilities", 1),
                ("get_info_values", 0),
                ("install_get_info_values", 1),
                ("auth_capabilities", 0),
                ("session_is_dead", 0),
            ];
            for (name, count) in expect_params {
                match sigs.get(name) {
                    Some(sig) => {
                        if sig.params.len() != count {
                            failures.push(format!(
                                "sidecar.rs: SidecarClient::{name} must take {count} parameters, found {:?}",
                                sig.params
                            ));
                        }
                    }
                    None => failures.push(format!(
                        "sidecar.rs: SidecarClient must declare `fn {name}`"
                    )),
                }
            }
            if let Some(sig) = sigs.get("request") {
                let ret = sig.ret.as_deref().unwrap_or("");
                if !ret.contains("response::Body") || !ret.contains("IpcError") {
                    failures.push(format!(
                        "sidecar.rs: SidecarClient::request must return Result<response::Body, IpcError>, found {ret:?}"
                    ));
                }
            }
            if let Some(sig) = sigs.get("request_until")
                && !sig.params.iter().any(|p| p.contains("CallDeadline"))
            {
                failures.push(
                    "sidecar.rs: SidecarClient::request_until must take CallDeadline".to_string(),
                );
            }
            if let Some(sig) = sigs.get("request_internal")
                && !sig.params.iter().any(|p| p.contains("CallDeadline"))
            {
                failures.push(
                    "sidecar.rs: SidecarClient::request_internal must take CallDeadline"
                        .to_string(),
                );
            }
            if let Some(sig) = sigs.get("notify") {
                if !sig
                    .params
                    .iter()
                    .any(|p| p.contains("TeardownFailureReporter"))
                {
                    failures.push(
                        "sidecar.rs: SidecarClient::notify must take TeardownFailureReporter"
                            .to_string(),
                    );
                }
                if !sig.params.iter().any(|p| p.contains("Instant")) {
                    failures.push(
                        "sidecar.rs: SidecarClient::notify must take Option<Instant>".to_string(),
                    );
                }
                let ret = sig.ret.as_deref().unwrap_or("");
                if !ret.contains("NotifyOutcome") {
                    failures.push(
                        "sidecar.rs: SidecarClient::notify must return NotifyOutcome".to_string(),
                    );
                }
            }
            if let Some(sig) = sigs.get("cancel") {
                if !sig.params.iter().any(|p| p.contains("CancelTarget")) {
                    failures.push(
                        "sidecar.rs: SidecarClient::cancel must take CancelTarget".to_string(),
                    );
                }
                let ret = sig.ret.as_deref().unwrap_or("");
                if !ret.contains("CancelOutcome") {
                    failures.push(
                        "sidecar.rs: SidecarClient::cancel must return CancelOutcome".to_string(),
                    );
                }
            }
            if let Some(sig) = sigs.get("capabilities") {
                let ret = sig.ret.as_deref().unwrap_or("");
                if !ret.contains("SidecarCapabilities") {
                    failures.push(
                        "sidecar.rs: SidecarClient::capabilities must return SidecarCapabilities"
                            .to_string(),
                    );
                }
            }
            if let Some(sig) = sigs.get("install_capabilities")
                && !sig.params.iter().any(|p| p.contains("SidecarCapabilities"))
            {
                failures.push(
                    "sidecar.rs: SidecarClient::install_capabilities must take SidecarCapabilities"
                        .to_string(),
                );
            }
            if let Some(sig) = sigs.get("get_info_values") {
                let ret = sig.ret.as_deref().unwrap_or("");
                if !ret.contains("GetInfoValue") {
                    failures.push(
                        "sidecar.rs: SidecarClient::get_info_values must return Vec<GetInfoValue>"
                            .to_string(),
                    );
                }
            }
            if let Some(sig) = sigs.get("install_get_info_values")
                && !sig.params.iter().any(|p| p.contains("GetInfoValue"))
            {
                failures.push(
                    "sidecar.rs: SidecarClient::install_get_info_values must take Vec<GetInfoValue>"
                        .to_string(),
                );
            }
            if let Some(sig) = sigs.get("auth_capabilities") {
                let ret = sig.ret.as_deref().unwrap_or("");
                if !ret.contains("AuthCapabilities") {
                    failures.push(
                        "sidecar.rs: SidecarClient::auth_capabilities must return AuthCapabilities"
                            .to_string(),
                    );
                }
            }
            if let Some(sig) = sigs.get("session_is_dead") {
                let ret = sig.ret.as_deref().unwrap_or("");
                if !ret.contains("bool") {
                    failures.push(
                        "sidecar.rs: SidecarClient::session_is_dead must return bool".to_string(),
                    );
                }
            }
        }
        None => failures.push("sidecar.rs: SidecarClient trait body not found".to_string()),
    }

    if !has_sequence(&full_tokens, &["impl", "SidecarClient", "for", "Sidecar"]) {
        failures.push("sidecar.rs: must implement `SidecarClient for Sidecar`".to_string());
    }

    // run_handshake takes &dyn SidecarClient and is pub(crate).
    let sigs = parse_fn_signatures_tokens(&tokens);
    match sigs.get("run_handshake") {
        Some(sig) => {
            let first = sig.params.first().map(String::as_str).unwrap_or("");
            if !first.contains("dyn") || !first.contains("SidecarClient") {
                failures.push(format!(
                    "sidecar.rs: run_handshake must take `&dyn SidecarClient` first, found {:?}",
                    sig.params
                ));
            }
        }
        None => failures.push("sidecar.rs: missing fn run_handshake".to_string()),
    }
    assert_pub_crate_fn(&tokens, "run_handshake", "sidecar.rs", &mut failures);

    assert!(
        failures.is_empty(),
        "sidecar client trait:\n{}",
        failures.join("\n")
    );
}

#[test]
fn sidecar_connector_and_environment_injection() {
    let root = repo_root();
    let mut failures = Vec::new();

    let sidecar_tokens = match read_non_test_cleaned(&root.join("sdk/src/sidecar.rs")) {
        Ok(cleaned) => tokenize(&cleaned),
        Err(error) => {
            failures.push(error);
            Vec::new()
        }
    };

    match sidecar_tokens
        .windows(2)
        .position(|window| window[0] == "trait" && window[1] == "SidecarConnector")
    {
        Some(index) => {
            if !has_pub_crate_before(&sidecar_tokens, index) {
                failures.push("sidecar.rs: SidecarConnector must be `pub(crate)`".to_string());
            }
            let mut j = index + 2;
            while j < sidecar_tokens.len() && sidecar_tokens[j] != "{" {
                j += 1;
            }
            let bounds = &sidecar_tokens[index + 2..j.min(sidecar_tokens.len())];
            if !bounds.iter().any(|t| t == "Send") || !bounds.iter().any(|t| t == "Sync") {
                failures
                    .push("sidecar.rs: SidecarConnector must have Send + Sync bounds".to_string());
            }
            let has_static = bounds
                .windows(2)
                .any(|window| window[0] == "'" && window[1] == "static");
            if !has_static {
                failures.push("sidecar.rs: SidecarConnector must have a 'static bound".to_string());
            }
        }
        None => failures.push("sidecar.rs: missing `trait SidecarConnector`".to_string()),
    }

    match find_trait_body(&sidecar_tokens, "SidecarConnector") {
        Some(body) => {
            let sigs = parse_fn_signatures_tokens(&body);
            match sigs.get("connect") {
                Some(sig) => {
                    let param = sig.params.first().map(String::as_str).unwrap_or("");
                    if sig.params.len() != 1
                        || !param.contains("GrpcClientPlan")
                        || !param.starts_with('&')
                    {
                        failures.push(format!(
                            "sidecar.rs: SidecarConnector::connect must take &GrpcClientPlan, found {:?}",
                            sig.params
                        ));
                    }
                    let ret = sig.ret.as_deref().unwrap_or("");
                    if !ret.contains("Result")
                        || !ret.contains("SidecarClient")
                        || !ret.contains("SidecarError")
                    {
                        failures.push(format!(
                            "sidecar.rs: SidecarConnector::connect must return Result<Arc<dyn SidecarClient>, SidecarError>, found {ret:?}"
                        ));
                    }
                }
                None => failures
                    .push("sidecar.rs: SidecarConnector must declare `fn connect`".to_string()),
            }
        }
        None => failures.push("sidecar.rs: SidecarConnector trait body not found".to_string()),
    }

    if !has_sequence(&sidecar_tokens, &["struct", "GrpcSidecarConnector"]) {
        failures.push("sidecar.rs: missing `struct GrpcSidecarConnector`".to_string());
    }
    if !has_sequence(
        &sidecar_tokens,
        &["impl", "SidecarConnector", "for", "GrpcSidecarConnector"],
    ) {
        failures.push(
            "sidecar.rs: must implement `SidecarConnector for GrpcSidecarConnector`".to_string(),
        );
    }

    let env_path = root.join("sdk/src/odbc/handles/env.rs");
    let env_tokens = match read_non_test_cleaned(&env_path) {
        Ok(cleaned) => tokenize(&cleaned),
        Err(error) => {
            failures.push(error);
            Vec::new()
        }
    };

    match find_struct_fields(&env_tokens, "Environment") {
        Some(fields) => match fields.get("connector") {
            Some(ty) if ty.contains("Arc") && ty.contains("SidecarConnector") => {}
            Some(ty) => failures.push(format!(
                "env.rs: Environment.connector must be Arc<dyn SidecarConnector>, found {ty}"
            )),
            None => failures.push("env.rs: Environment must have a `connector` field".to_string()),
        },
        None => failures.push("env.rs: struct Environment not found".to_string()),
    }

    let env_sigs = parse_fn_signatures_tokens(&env_tokens);
    match env_sigs.get("with_connector") {
        Some(sig) => {
            let param = sig.params.first().map(String::as_str).unwrap_or("");
            if sig.params.len() != 1 || !param.contains("SidecarConnector") {
                failures.push(format!(
                    "env.rs: with_connector must take Arc<dyn SidecarConnector>, found {:?}",
                    sig.params
                ));
            }
        }
        None => failures.push("env.rs: missing fn with_connector".to_string()),
    }
    assert_pub_crate_fn(&env_tokens, "with_connector", "env.rs", &mut failures);

    match env_sigs.get("establish_with_plan") {
        Some(sig) => {
            let param = sig.params.first().map(String::as_str).unwrap_or("");
            if sig.params.len() != 1 || !param.contains("GrpcClientPlan") {
                failures.push(format!(
                    "env.rs: establish_with_plan must take GrpcClientPlan, found {:?}",
                    sig.params
                ));
            }
            let ret = sig.ret.as_deref().unwrap_or("");
            if !ret.contains("EnvReady") || !ret.contains("EstablishFailure") {
                failures.push(format!(
                    "env.rs: establish_with_plan must return Result<EnvReady, EstablishFailure>, found {ret:?}"
                ));
            }
        }
        None => failures.push("env.rs: missing fn establish_with_plan".to_string()),
    }
    assert_pub_crate_fn(&env_tokens, "establish_with_plan", "env.rs", &mut failures);

    match env_sigs.get("connect_sidecar") {
        Some(sig) => {
            let param = sig.params.first().map(String::as_str).unwrap_or("");
            if sig.params.len() != 1 || !param.contains("GrpcClientPlan") {
                failures.push(format!(
                    "env.rs: connect_sidecar must take &GrpcClientPlan, found {:?}",
                    sig.params
                ));
            }
            let ret = sig.ret.as_deref().unwrap_or("");
            if !ret.contains("SidecarClient") || !ret.contains("SidecarError") {
                failures.push(format!(
                    "env.rs: connect_sidecar must return Result<Arc<dyn SidecarClient>, SidecarError>, found {ret:?}"
                ));
            }
        }
        None => failures.push("env.rs: missing fn connect_sidecar".to_string()),
    }
    assert_pub_crate_fn(&env_tokens, "connect_sidecar", "env.rs", &mut failures);

    // establish_sidecar and reopen route through the connector, directly or
    // through Environment::connect_sidecar.
    let direct_calls = env_tokens
        .windows(4)
        .filter(|window| {
            window[0] == "connector"
                && window[1] == "."
                && window[2] == "connect"
                && window[3] == "("
        })
        .count();
    let helper_calls = env_tokens
        .iter()
        .filter(|token| token.as_str() == "connect_sidecar")
        .count()
        .saturating_sub(1);
    if direct_calls == 0 {
        failures
            .push("env.rs: Environment::connect_sidecar must call connector.connect".to_string());
    }
    if direct_calls + helper_calls < 2 {
        failures.push(format!(
            "env.rs: establish_sidecar and reopen must route through the connector (direct {direct_calls}, helper {helper_calls})"
        ));
    }

    let enumerate_tokens = match read_non_test_cleaned(&root.join("sdk/src/odbc/enumerate.rs")) {
        Ok(cleaned) => tokenize(&cleaned),
        Err(error) => {
            failures.push(error);
            Vec::new()
        }
    };
    if !enumerate_tokens.iter().any(|t| t == "connect_sidecar") {
        failures
            .push("enumerate.rs: enumeration must use Environment::connect_sidecar".to_string());
    }

    let registry_path = root.join("sdk/src/odbc/handles/registry.rs");
    let registry_tokens = match read_non_test_cleaned(&registry_path) {
        Ok(cleaned) => tokenize(&cleaned),
        Err(error) => {
            failures.push(error);
            Vec::new()
        }
    };
    let registry_sigs = parse_fn_signatures_tokens(&registry_tokens);
    match registry_sigs.get("alloc_env_with_connector") {
        Some(sig) => {
            let param = sig.params.first().map(String::as_str).unwrap_or("");
            if sig.params.len() != 1 || !param.contains("SidecarConnector") {
                failures.push(format!(
                    "registry.rs: alloc_env_with_connector must take Arc<dyn SidecarConnector>, found {:?}",
                    sig.params
                ));
            }
            let ret = sig.ret.as_deref().unwrap_or("");
            if !ret.contains("EnvId") {
                failures.push(format!(
                    "registry.rs: alloc_env_with_connector must return EnvId, found {ret:?}"
                ));
            }
        }
        None => failures.push("registry.rs: missing fn alloc_env_with_connector".to_string()),
    }
    assert_pub_crate_fn(
        &registry_tokens,
        "alloc_env_with_connector",
        "registry.rs",
        &mut failures,
    );
    match registry_sigs.get("alloc_env") {
        Some(sig) => {
            let ret = sig.ret.as_deref().unwrap_or("");
            if !sig.params.is_empty() || !ret.contains("EnvId") {
                failures.push(format!(
                    "registry.rs: alloc_env must stay () -> EnvId, found params {:?} ret {ret:?}",
                    sig.params
                ));
            }
        }
        None => failures.push("registry.rs: missing fn alloc_env".to_string()),
    }

    // connect_plan is gone from non-test sdk/src.
    let mut files = Vec::new();
    if let Err(error) = collect_rs_files_recursive(&root.join("sdk/src"), &mut files) {
        failures.push(error);
    }
    for file in files {
        match read_non_test_cleaned(&file) {
            Ok(cleaned) => {
                if contains_identifier(&cleaned, "connect_plan") {
                    failures.push(format!(
                        "{}: connect_plan must be removed",
                        file.strip_prefix(&root).unwrap_or(&file).display()
                    ));
                }
            }
            Err(error) => failures.push(error),
        }
    }

    assert!(
        failures.is_empty(),
        "sidecar connector and injection:\n{}",
        failures.join("\n")
    );
}

#[test]
fn explicit_parent_fields_and_descriptor_parent() {
    let root = repo_root();
    let mut failures = Vec::new();

    let connection_path = root.join("sdk/src/odbc/handles/connection.rs");
    let connection_tokens = match read_non_test_cleaned(&connection_path) {
        Ok(cleaned) => tokenize(&cleaned),
        Err(error) => {
            failures.push(error);
            Vec::new()
        }
    };
    match find_struct_fields(&connection_tokens, "Connection") {
        Some(fields) => {
            match fields.get("env") {
                Some(ty) if ty.contains("Arc") && ty.contains("Environment") => {}
                Some(ty) => failures.push(format!(
                    "connection.rs: Connection.env must be Arc<Environment>, found {ty}"
                )),
                None => {
                    failures.push("connection.rs: Connection must have an `env` field".to_string())
                }
            }
            match fields.get("handle") {
                Some(ty) if ty == "DbcId" => {}
                Some(ty) => failures.push(format!(
                    "connection.rs: Connection.handle must be DbcId, found {ty}"
                )),
                None => failures
                    .push("connection.rs: Connection must have a `handle` field".to_string()),
            }
        }
        None => failures.push("connection.rs: struct Connection not found".to_string()),
    }
    let connection_sigs = fn_signatures_in_impls(&connection_tokens, "Connection");
    match connection_sigs.get("env") {
        Some(sig) => {
            let ret = sig.ret.as_deref().unwrap_or("");
            if !ret.contains("Environment") {
                failures.push(format!(
                    "connection.rs: Connection::env must return the Arc<Environment> parent reference, found {ret:?}"
                ));
            }
        }
        None => failures.push("connection.rs: Connection must define `env`".to_string()),
    }
    assert_pub_crate_fn(&connection_tokens, "env", "connection.rs", &mut failures);

    let statement_path = root.join("sdk/src/odbc/handles/statement.rs");
    let statement_tokens = match read_non_test_cleaned(&statement_path) {
        Ok(cleaned) => tokenize(&cleaned),
        Err(error) => {
            failures.push(error);
            Vec::new()
        }
    };
    match find_struct_fields(&statement_tokens, "Statement") {
        Some(fields) => {
            match fields.get("connection") {
                Some(ty) if ty.contains("Arc") && ty.contains("Connection") => {}
                Some(ty) => failures.push(format!(
                    "statement.rs: Statement.connection must be Arc<Connection>, found {ty}"
                )),
                None => failures
                    .push("statement.rs: Statement must have a `connection` field".to_string()),
            }
            match fields.get("handle") {
                Some(ty) if ty == "StmtId" => {}
                Some(ty) => failures.push(format!(
                    "statement.rs: Statement.handle must be StmtId, found {ty}"
                )),
                None => {
                    failures.push("statement.rs: Statement must have a `handle` field".to_string())
                }
            }
        }
        None => failures.push("statement.rs: struct Statement not found".to_string()),
    }
    let statement_sigs = fn_signatures_in_impls(&statement_tokens, "Statement");
    match statement_sigs.get("connection") {
        Some(sig) => {
            let ret = sig.ret.as_deref().unwrap_or("");
            if !ret.contains("Connection") {
                failures.push(format!(
                    "statement.rs: Statement::connection must return the Arc<Connection> parent reference, found {ret:?}"
                ));
            }
        }
        None => failures.push("statement.rs: Statement must define `connection`".to_string()),
    }
    assert_pub_crate_fn(
        &statement_tokens,
        "connection",
        "statement.rs",
        &mut failures,
    );

    let ids_path = root.join("sdk/src/odbc/handles/ids.rs");
    let ids_tokens = match read_non_test_cleaned(&ids_path) {
        Ok(cleaned) => tokenize(&cleaned),
        Err(error) => {
            failures.push(error);
            Vec::new()
        }
    };
    match ids_tokens
        .windows(2)
        .position(|window| window[0] == "enum" && window[1] == "DescriptorParent")
    {
        Some(index) => {
            if !has_pub_crate_before(&ids_tokens, index) {
                failures.push("ids.rs: DescriptorParent must be `pub(crate)`".to_string());
            }
            if has_sequence(&ids_tokens, &["pub", "enum", "DescriptorParent"]) {
                failures.push("ids.rs: DescriptorParent must not be plain `pub`".to_string());
            }
            // No Copy derive on the enum.
            let mut start = index;
            while start > 0 {
                let token = ids_tokens[start - 1].as_str();
                if token == ";" || token == "}" || token == "{" {
                    break;
                }
                start -= 1;
            }
            if ids_tokens[start..index].iter().any(|t| t == "Copy") {
                failures.push("ids.rs: DescriptorParent must not derive Copy".to_string());
            }
        }
        None => failures.push("ids.rs: missing `enum DescriptorParent`".to_string()),
    }
    match find_enum_variants(&ids_tokens, "DescriptorParent") {
        Some(variants) => {
            let statement_ok = variants
                .get("Statement")
                .is_some_and(|payload| payload.join("") == "StmtId");
            let connection_ok = variants
                .get("Connection")
                .is_some_and(|payload| payload.join("") == "Arc<Connection>");
            if !statement_ok {
                failures.push(
                    "ids.rs: DescriptorParent must have a `Statement(StmtId)` variant".to_string(),
                );
            }
            if !connection_ok {
                failures.push(
                    "ids.rs: DescriptorParent must have a `Connection(Arc<Connection>)` variant"
                        .to_string(),
                );
            }
        }
        None => failures.push("ids.rs: DescriptorParent variants not found".to_string()),
    }
    for trait_name in ["PartialEq", "Eq", "Hash"] {
        let mut found = false;
        let mut i = 0;
        while i + 3 < ids_tokens.len() {
            if ids_tokens[i] == "impl"
                && ids_tokens[i + 1] == trait_name
                && ids_tokens[i + 2] == "for"
                && ids_tokens[i + 3] == "DescriptorParent"
            {
                found = true;
                break;
            }
            i += 1;
        }
        if !found {
            failures.push(format!(
                "ids.rs: DescriptorParent must implement `{trait_name}` manually"
            ));
        }
    }
    if has_sequence(&ids_tokens, &["impl", "Copy", "for", "DescriptorParent"]) {
        failures.push("ids.rs: DescriptorParent must not implement Copy".to_string());
    }
    let parent_sigs = fn_signatures_in_impls(&ids_tokens, "DescriptorParent");
    for accessor in ["statement", "connection"] {
        if !parent_sigs.contains_key(accessor) {
            failures.push(format!(
                "ids.rs: DescriptorParent must keep `fn {accessor}`"
            ));
        }
    }

    // DescriptorParent is not publicly re-exported from handles.
    let handles_mod_path = root.join("sdk/src/odbc/handles/mod.rs");
    match read_normalized(&handles_mod_path) {
        Ok(text) => {
            let cleaned = strip_rust_comments_and_strings(&text);
            let (public_names, glob) = pub_use_from_module_suffix(&cleaned, "ids");
            let ids_defines = ids_tokens.iter().any(|t| t == "DescriptorParent");
            if public_names.contains("DescriptorParent") || (glob && ids_defines) {
                failures.push(
                    "handles/mod.rs: DescriptorParent must not be publicly re-exported".to_string(),
                );
            }
        }
        Err(error) => failures.push(error),
    }

    let descriptor_path = root.join("sdk/src/odbc/handles/descriptor.rs");
    let descriptor_tokens = match read_non_test_cleaned(&descriptor_path) {
        Ok(cleaned) => tokenize(&cleaned),
        Err(error) => {
            failures.push(error);
            Vec::new()
        }
    };
    let descriptor_sigs = fn_signatures_in_impls(&descriptor_tokens, "Descriptor");
    match descriptor_sigs.get("explicit") {
        Some(sig) => {
            let param = sig.params.first().map(String::as_str).unwrap_or("");
            if sig.params.len() != 1 || param != "Arc<Connection>" {
                failures.push(format!(
                    "handles/descriptor.rs: Descriptor::explicit must take Arc<Connection>, found {:?}",
                    sig.params
                ));
            }
        }
        None => {
            failures.push("handles/descriptor.rs: Descriptor must define `explicit`".to_string())
        }
    }
    match descriptor_sigs.get("parent") {
        Some(sig) => {
            let ret = sig.ret.as_deref().unwrap_or("");
            if !ret.contains("DescriptorParent") {
                failures.push(format!(
                    "handles/descriptor.rs: Descriptor::parent must return DescriptorParent, found {ret:?}"
                ));
            }
        }
        None => failures.push("handles/descriptor.rs: Descriptor must define `parent`".to_string()),
    }
    assert_pub_crate_fn(
        &descriptor_tokens,
        "parent",
        "handles/descriptor.rs",
        &mut failures,
    );

    assert!(
        failures.is_empty(),
        "explicit parent fields:\n{}",
        failures.join("\n")
    );
}

#[test]
fn weak_child_maps_and_parent_token_cleanup() {
    let root = repo_root();
    let mut failures = Vec::new();

    let env_path = root.join("sdk/src/odbc/handles/env.rs");
    let env_tokens = match read_non_test_cleaned(&env_path) {
        Ok(cleaned) => tokenize(&cleaned),
        Err(error) => {
            failures.push(error);
            Vec::new()
        }
    };
    match find_struct_fields(&env_tokens, "Environment") {
        Some(fields) => match fields.get("connections") {
            Some(ty) if ty.contains("Weak<Connection>") && ty.contains("HashMap") => {}
            Some(ty) => failures.push(format!(
                "env.rs: Environment.connections must be Mutex<HashMap<usize, Weak<Connection>>>, found {ty}"
            )),
            None => failures.push(
                "env.rs: Environment must have a `connections` field".to_string(),
            ),
        },
        None => failures.push("env.rs: struct Environment not found".to_string()),
    }
    let env_sigs = fn_signatures_in_impls(&env_tokens, "Environment");
    match env_sigs.get("connections") {
        Some(sig) => {
            let ret = sig.ret.as_deref().unwrap_or("");
            if !ret.contains("Weak<Connection>") || !ret.contains("HashMap") {
                failures.push(format!(
                    "env.rs: Environment::connections must return the Weak<Connection> map, found {ret:?}"
                ));
            }
        }
        None => failures.push("env.rs: Environment must define `connections`".to_string()),
    }
    assert_pub_crate_fn(&env_tokens, "connections", "env.rs", &mut failures);

    let connection_path = root.join("sdk/src/odbc/handles/connection.rs");
    let connection_tokens = match read_non_test_cleaned(&connection_path) {
        Ok(cleaned) => tokenize(&cleaned),
        Err(error) => {
            failures.push(error);
            Vec::new()
        }
    };
    match find_struct_fields(&connection_tokens, "Connection") {
        Some(fields) => {
            match fields.get("statements") {
                Some(ty) if ty.contains("Weak<Statement>") && ty.contains("HashMap") => {}
                Some(ty) => failures.push(format!(
                    "connection.rs: Connection.statements must be Mutex<HashMap<usize, Weak<Statement>>>, found {ty}"
                )),
                None => failures.push(
                    "connection.rs: Connection must have a `statements` field".to_string(),
                ),
            }
            match fields.get("descriptors") {
                Some(ty) if ty.contains("HashSet<usize>") && !ty.contains("Weak") => {}
                Some(ty) => failures.push(format!(
                    "connection.rs: Connection.descriptors must stay a HashSet<usize> token set, found {ty}"
                )),
                None => failures.push(
                    "connection.rs: Connection must have a `descriptors` field".to_string(),
                ),
            }
        }
        None => failures.push("connection.rs: struct Connection not found".to_string()),
    }
    let connection_sigs = fn_signatures_in_impls(&connection_tokens, "Connection");
    match connection_sigs.get("statements") {
        Some(sig) => {
            let ret = sig.ret.as_deref().unwrap_or("");
            if !ret.contains("Weak<Statement>") || !ret.contains("HashMap") {
                failures.push(format!(
                    "connection.rs: Connection::statements must return the Weak<Statement> map, found {ret:?}"
                ));
            }
        }
        None => failures.push("connection.rs: Connection must define `statements`".to_string()),
    }
    assert_pub_crate_fn(
        &connection_tokens,
        "statements",
        "connection.rs",
        &mut failures,
    );

    // restore_connections_on upgrades Weak<Connection> and has no look-up.
    match find_fn_body_range(&env_tokens, "restore_connections_on") {
        Some((start, end)) => {
            let body = &env_tokens[start..end];
            if !body.iter().any(|t| t == "upgrade") {
                failures.push(
                    "env.rs: restore_connections_on must upgrade Weak<Connection>".to_string(),
                );
            }
            if let Some((_, name)) = lookup_indices(body).first() {
                failures.push(format!(
                    "env.rs: restore_connections_on must not call registry look-up `{name}`"
                ));
            }
        }
        None => failures.push("env.rs: missing fn restore_connections_on".to_string()),
    }

    let statement_path = root.join("sdk/src/odbc/handles/statement.rs");
    let statement_tokens = match read_non_test_cleaned(&statement_path) {
        Ok(cleaned) => tokenize(&cleaned),
        Err(error) => {
            failures.push(error);
            Vec::new()
        }
    };
    match find_fn_body_range(&statement_tokens, "set_cursor_name_by_length") {
        Some((start, end)) => {
            let body = &statement_tokens[start..end];
            if !body.iter().any(|t| t == "upgrade") {
                failures.push(
                    "statement.rs: set_cursor_name_by_length must upgrade Weak<Statement>"
                        .to_string(),
                );
            }
            if let Some((_, name)) = lookup_indices(body).first() {
                failures.push(format!(
                    "statement.rs: set_cursor_name_by_length must not call registry look-up `{name}`"
                ));
            }
        }
        None => failures.push("statement.rs: missing fn set_cursor_name_by_length".to_string()),
    }

    assert!(
        failures.is_empty(),
        "weak child maps:\n{}",
        failures.join("\n")
    );
}

#[test]
fn ffi_extractor_and_no_domain_registry_lookups() {
    let root = repo_root();
    let mut failures = Vec::new();
    let common_path = root.join("sdk/src/odbc/ffi/common.rs");
    let common_tokens = match read_non_test_cleaned(&common_path) {
        Ok(cleaned) => tokenize(&cleaned),
        Err(error) => {
            failures.push(error);
            Vec::new()
        }
    };

    // DescCtx exists with resolve.
    match impl_resolve_range(&common_tokens, "DescCtx") {
        Some((start, end)) => {
            let body = &common_tokens[start..end];
            if !lookup_indices(body)
                .iter()
                .any(|(_, name)| *name == "get_desc")
            {
                failures.push(
                    "ffi/common.rs: DescCtx::resolve must look up the descriptor with get_desc"
                        .to_string(),
                );
            }
        }
        None => failures.push("ffi/common.rs: missing DescCtx::resolve".to_string()),
    }
    match impl_resolve_range(&common_tokens, "StmtCtx") {
        Some((start, end)) => {
            let body = &common_tokens[start..end];
            let lookups = lookup_indices(body);
            if lookups.len() != 1 || lookups[0].1 != "get_stmt" {
                failures.push(format!(
                    "ffi/common.rs: StmtCtx::resolve must make one get_stmt look-up, found {lookups:?}"
                ));
            }
            if !body.iter().any(|t| t == "connection") {
                failures.push(
                    "ffi/common.rs: StmtCtx::resolve must traverse stmt.connection()".to_string(),
                );
            }
        }
        None => failures.push("ffi/common.rs: missing StmtCtx::resolve".to_string()),
    }
    match impl_resolve_range(&common_tokens, "DbcCtx") {
        Some((start, end)) => {
            let body = &common_tokens[start..end];
            let lookups = lookup_indices(body);
            if lookups.len() != 1 || lookups[0].1 != "get_dbc" {
                failures.push(format!(
                    "ffi/common.rs: DbcCtx::resolve must make one get_dbc look-up, found {lookups:?}"
                ));
            }
        }
        None => failures.push("ffi/common.rs: missing DbcCtx::resolve".to_string()),
    }

    // finish_connection_error / resolve_env must not call look-ups.
    for name in ["finish_connection_error", "resolve_env"] {
        match find_fn_body_range(&common_tokens, name) {
            Some((start, end)) => {
                if let Some((_, lookup)) = lookup_indices(&common_tokens[start..end]).first() {
                    failures.push(format!(
                        "ffi/common.rs: {name} must not call registry look-up `{lookup}`"
                    ));
                }
            }
            None => failures.push(format!("ffi/common.rs: missing fn {name}")),
        }
    }

    // Allowed look-up ranges in common.rs.
    let mut allowed: Vec<(usize, usize)> = Vec::new();
    for helper in [
        "guard_with_handle",
        "guard_with_handle_allow_poisoned",
        "poison_handle",
    ] {
        if let Some(range) = find_fn_body_range(&common_tokens, helper) {
            allowed.push(range);
        }
    }
    for type_name in ["StmtCtx", "DbcCtx", "DescCtx"] {
        if let Some(range) = impl_resolve_range(&common_tokens, type_name) {
            allowed.push(range);
        }
    }
    let in_allowed = |index: usize| {
        allowed
            .iter()
            .any(|&(start, end)| index >= start && index < end)
    };

    let mut files = Vec::new();
    if let Err(error) = collect_rs_files_recursive(&root.join("sdk/src"), &mut files) {
        failures.push(error);
    }
    for file in files {
        let relative = file
            .strip_prefix(&root)
            .unwrap_or(&file)
            .to_string_lossy()
            .replace('\\', "/");
        if relative == "sdk/src/odbc/handles/registry.rs"
            || relative == "sdk/src/odbc/ffi/trace.rs"
            || is_test_only_file(&root, &relative)
        {
            continue;
        }
        let cleaned = match read_non_test_cleaned(&file) {
            Ok(cleaned) => cleaned,
            Err(error) => {
                failures.push(error);
                continue;
            }
        };
        if contains_identifier(&cleaned, "get_stmt_and_dbc") {
            failures.push(format!("{relative}: get_stmt_and_dbc must be removed"));
        }
        let tokens = tokenize(&cleaned);
        for (index, name) in lookup_indices(&tokens) {
            if relative == "sdk/src/odbc/ffi/common.rs" && in_allowed(index) {
                continue;
            }
            failures.push(format!(
                "{relative}: production registry look-up `{name}` is outside the allowed extractor/boundary sites"
            ));
        }
    }

    assert!(
        failures.is_empty(),
        "FFI extractor and removal guard:\n{}",
        failures.join("\n")
    );
}

#[test]
fn narrowed_visibility_and_module_docs() {
    let root = repo_root();
    let mut failures = Vec::new();

    let checks: [(&str, &[&str]); 6] = [
        ("sdk/src/sidecar.rs", &["run_handshake"]),
        (
            "sdk/src/odbc/handles/env.rs",
            &["install_sidecar", "sidecar_handle", "connections"],
        ),
        ("sdk/src/odbc/handles/connection.rs", &["env", "statements"]),
        ("sdk/src/odbc/handles/statement.rs", &["connection"]),
        ("sdk/src/odbc/handles/descriptor.rs", &["parent"]),
        ("sdk/src/odbc/handles/ids.rs", &[]),
    ];
    for (relative, names) in checks {
        let path = root.join(relative);
        match read_non_test_cleaned(&path) {
            Ok(cleaned) => {
                let tokens = tokenize(&cleaned);
                for name in names {
                    assert_pub_crate_fn(&tokens, name, relative, &mut failures);
                }
                if relative == "sdk/src/odbc/handles/ids.rs" {
                    if !has_sequence(
                        &tokens,
                        &["pub", "(", "crate", ")", "enum", "DescriptorParent"],
                    ) {
                        failures.push(
                            "sdk/src/odbc/handles/ids.rs: DescriptorParent must be `pub(crate)`"
                                .to_string(),
                        );
                    }
                    if has_sequence(&tokens, &["pub", "enum", "DescriptorParent"]) {
                        failures.push(
                            "sdk/src/odbc/handles/ids.rs: DescriptorParent must not be plain `pub`"
                                .to_string(),
                        );
                    }
                }
            }
            Err(error) => failures.push(error),
        }
    }

    // Module docs mention the seam and the weak child maps.
    match module_doc(&root.join("sdk/src/sidecar.rs")) {
        Ok(doc) => {
            for name in ["SidecarClient", "SidecarConnector"] {
                if !doc.contains(name) {
                    failures.push(format!(
                        "sdk/src/sidecar.rs: module doc must mention {name}"
                    ));
                }
            }
        }
        Err(error) => failures.push(error),
    }
    match module_doc(&root.join("sdk/src/odbc/handles/mod.rs")) {
        Ok(doc) => {
            for needle in ["Weak", "parent"] {
                if !doc.contains(needle) {
                    failures.push(format!(
                        "sdk/src/odbc/handles/mod.rs: module doc must mention {needle}"
                    ));
                }
            }
        }
        Err(error) => failures.push(error),
    }

    assert!(
        failures.is_empty(),
        "narrowed visibility and module docs:\n{}",
        failures.join("\n")
    );
}

const NAMED_TESTS: [&str; 14] = [
    "fake_client_drives_domain_requests_without_a_transport",
    "fake_connector_records_establishment_plans",
    "run_handshake_against_a_fake_client",
    "sidecar_client_and_connector_are_object_safe",
    "explicit_parent_resolution_skips_the_registry",
    "stale_handle_is_invalid_handle",
    "parent_with_live_children_is_hy010",
    "sql_disconnect_invalidates_statement_and_descriptor_handles",
    "weak_child_upgrade_observes_concurrent_free",
    "set_cursor_name_duplicate_check_uses_sibling_weak",
    "restore_connections_upgrades_weak_children",
    "free_child_removes_parent_token_before_registry_drop",
    "fake_client_records_shutdown_and_cancel_outcome",
    "fake_client_configures_capabilities_and_info_values",
];

#[test]
fn fake_seam_and_named_tests_present() {
    let root = repo_root();
    let mut failures = Vec::new();
    let mut files = Vec::new();
    if let Err(error) = collect_rs_files_recursive(&root.join("sdk/src"), &mut files) {
        failures.push(error);
    }

    let mut has_fake_client_struct = false;
    let mut has_fake_connector_struct = false;
    let mut has_fake_client_impl = false;
    let mut has_fake_connector_impl = false;
    let mut found_tests: BTreeSet<String> = BTreeSet::new();

    for file in &files {
        let full_tokens = match read_normalized(file) {
            Ok(text) => tokenize(&strip_rust_comments_and_strings(&text)),
            Err(error) => {
                failures.push(error);
                continue;
            }
        };
        if has_sequence(&full_tokens, &["struct", "FakeSidecarClient"]) {
            has_fake_client_struct = true;
        }
        if has_sequence(&full_tokens, &["struct", "FakeSidecarConnector"]) {
            has_fake_connector_struct = true;
        }
        if has_sequence(
            &full_tokens,
            &["impl", "SidecarClient", "for", "FakeSidecarClient"],
        ) {
            has_fake_client_impl = true;
        }
        if has_sequence(
            &full_tokens,
            &["impl", "SidecarConnector", "for", "FakeSidecarConnector"],
        ) {
            has_fake_connector_impl = true;
        }
        for name in NAMED_TESTS {
            if has_sequence(&full_tokens, &["fn", name, "("]) {
                found_tests.insert(name.to_string());
            }
        }

        let non_test = match read_non_test_cleaned(file) {
            Ok(cleaned) => cleaned,
            Err(error) => {
                failures.push(error);
                continue;
            }
        };
        let relative = file
            .strip_prefix(&root)
            .unwrap_or(file)
            .to_string_lossy()
            .replace('\\', "/");
        for fake in ["FakeSidecarClient", "FakeSidecarConnector"] {
            if contains_identifier(&non_test, fake) {
                failures.push(format!(
                    "{relative}: {fake} must be gated to test code only"
                ));
            }
        }
    }

    if !has_fake_client_struct {
        failures.push("sdk/src: missing `struct FakeSidecarClient`".to_string());
    }
    if !has_fake_connector_struct {
        failures.push("sdk/src: missing `struct FakeSidecarConnector`".to_string());
    }
    if !has_fake_client_impl {
        failures.push("sdk/src: missing `impl SidecarClient for FakeSidecarClient`".to_string());
    }
    if !has_fake_connector_impl {
        failures
            .push("sdk/src: missing `impl SidecarConnector for FakeSidecarConnector`".to_string());
    }
    for name in NAMED_TESTS {
        if !found_tests.contains(name) {
            failures.push(format!("sdk/src: missing named test `{name}`"));
        }
    }

    assert!(
        failures.is_empty(),
        "fake seam and named tests:\n{}",
        failures.join("\n")
    );
}
