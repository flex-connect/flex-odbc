//! Red contract tests for the mechanical sweeps spec
//! (`docs/test-specs/phase-11/mechanical-sweeps.md`).
//!
//! These read the repository tree directly. They fail on the pre-refactor tree
//! and pass once the coder adds the generic `OdbcText` trait with `Ansi`/`Wide`
//! and replaces the `wide: bool` parameters, adds `crate::sync::MutexExt` and
//! the `disallowed_methods` guard, and adds the `crate::trace` facade replacing
//! `eprintln!`.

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
/// `#[cfg(test)]` attributes are dropped while the field stays. Returns the
/// stripped source and the byte ranges of the removed items in `cleaned`.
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
    original: String,
    non_test: String,
    #[allow(dead_code)]
    test_ranges: Vec<(usize, usize)>,
}

fn read_cleaned_source(path: &Path) -> Result<CleanedSource, String> {
    let text = read_normalized(path)?;
    let original = strip_rust(&text, false);
    let (non_test, test_ranges) = strip_test_code_with_ranges(&original);
    Ok(CleanedSource {
        original,
        non_test,
        test_ranges,
    })
}

fn read_non_test_with_strings(path: &Path) -> Result<String, String> {
    read_cleaned_source(path).map(|source| source.non_test)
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

fn count_allow_attributes(tokens: &[(String, usize)], lint: &str) -> usize {
    let mut count = 0usize;
    let mut i = 0;
    while i + 1 < tokens.len() {
        if tokens[i].0 == "#" && tokens[i + 1].0 == "[" {
            let mut depth = 0usize;
            let mut j = i + 1;
            let mut end = None;
            while j < tokens.len() {
                match tokens[j].0.as_str() {
                    "[" => depth += 1,
                    "]" => {
                        depth -= 1;
                        if depth == 0 {
                            end = Some(j);
                            break;
                        }
                    }
                    _ => {}
                }
                j += 1;
            }
            if let Some(end) = end {
                let attr_tokens: Vec<&str> = tokens[i..=end]
                    .iter()
                    .map(|(token, _)| token.as_str())
                    .collect();
                if attr_tokens.contains(&"allow") && attr_tokens.contains(&lint) {
                    count += 1;
                }
                i = end + 1;
                continue;
            }
        }
        i += 1;
    }
    count
}

fn has_crate_level_allow(tokens: &[(String, usize)], lint: &str) -> bool {
    let mut i = 0;
    while i + 2 < tokens.len() {
        if tokens[i].0 == "#" && tokens[i + 1].0 == "!" && tokens[i + 2].0 == "[" {
            let mut depth = 0usize;
            let mut j = i + 2;
            let mut end = None;
            while j < tokens.len() {
                match tokens[j].0.as_str() {
                    "[" => depth += 1,
                    "]" => {
                        depth -= 1;
                        if depth == 0 {
                            end = Some(j);
                            break;
                        }
                    }
                    _ => {}
                }
                j += 1;
            }
            if let Some(end) = end {
                let attr_tokens: Vec<&str> = tokens[i..=end]
                    .iter()
                    .map(|(token, _)| token.as_str())
                    .collect();
                if attr_tokens.contains(&"allow") && attr_tokens.contains(&lint) {
                    return true;
                }
                i = end + 1;
                continue;
            }
        }
        i += 1;
    }
    false
}

fn has_crate_level_lint(tokens: &[(String, usize)], lint: &str, levels: &[&str]) -> bool {
    let mut i = 0;
    while i + 2 < tokens.len() {
        if tokens[i].0 == "#" && tokens[i + 1].0 == "!" && tokens[i + 2].0 == "[" {
            let mut depth = 0usize;
            let mut j = i + 2;
            let mut end = None;
            while j < tokens.len() {
                match tokens[j].0.as_str() {
                    "[" => depth += 1,
                    "]" => {
                        depth -= 1;
                        if depth == 0 {
                            end = Some(j);
                            break;
                        }
                    }
                    _ => {}
                }
                j += 1;
            }
            if let Some(end) = end {
                let attr_tokens: Vec<&str> = tokens[i..=end]
                    .iter()
                    .map(|(token, _)| token.as_str())
                    .collect();
                if attr_tokens.iter().any(|token| levels.contains(token))
                    && attr_tokens.contains(&lint)
                {
                    return true;
                }
                i = end + 1;
                continue;
            }
        }
        i += 1;
    }
    false
}

fn has_allow_lint(tokens: &[(String, usize)], lint: &str) -> bool {
    count_allow_attributes(tokens, lint) > 0 || has_crate_level_allow(tokens, lint)
}

fn find_trait_bodies(tokens: &[(String, usize)], name: &str) -> Vec<Vec<(String, usize)>> {
    let mut bodies = Vec::new();
    let mut i = 0;
    while i + 1 < tokens.len() {
        if tokens[i].0 == "trait" && tokens[i + 1].0 == name {
            let mut j = i + 2;
            let mut paren = 0usize;
            let mut bracket = 0usize;
            let mut angle = 0usize;
            let mut open = None;
            while j < tokens.len() {
                match tokens[j].0.as_str() {
                    "(" => paren += 1,
                    ")" => paren = paren.saturating_sub(1),
                    "[" => bracket += 1,
                    "]" => bracket = bracket.saturating_sub(1),
                    "<" => angle += 1,
                    ">" => {
                        if !(j > 0 && tokens[j - 1].0 == "-") {
                            angle = angle.saturating_sub(1);
                        }
                    }
                    "{" if paren == 0 && bracket == 0 && angle == 0 => {
                        open = Some(j);
                        break;
                    }
                    ";" if paren == 0 && bracket == 0 && angle == 0 => break,
                    _ => {}
                }
                j += 1;
            }
            if let Some(open) = open {
                let mut depth = 0usize;
                let mut close = None;
                let mut k = open;
                while k < tokens.len() {
                    match tokens[k].0.as_str() {
                        "{" => depth += 1,
                        "}" => {
                            depth -= 1;
                            if depth == 0 {
                                close = Some(k);
                                break;
                            }
                        }
                        _ => {}
                    }
                    k += 1;
                }
                if let Some(close) = close {
                    bodies.push(tokens[open + 1..close].to_vec());
                    i = close + 1;
                    continue;
                }
            }
        }
        i += 1;
    }
    bodies
}

fn has_impl_for(tokens: &[(String, usize)], trait_name: &str, type_name: &str) -> bool {
    let mut i = 0;
    while i < tokens.len() {
        if tokens[i].0 != "impl" {
            i += 1;
            continue;
        }
        let mut j = i + 1;
        let mut angle = 0usize;
        let mut paren = 0usize;
        let mut bracket = 0usize;
        let mut open = None;
        while j < tokens.len() {
            match tokens[j].0.as_str() {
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
        let header: Vec<&str> = tokens[i + 1..open]
            .iter()
            .map(|(token, _)| token.as_str())
            .collect();
        if header.contains(&trait_name) && header.contains(&"for") && header.contains(&type_name) {
            return true;
        }
        i = open + 1;
    }
    false
}

fn has_fn_signature_mentioning(tokens: &[(String, usize)], needle: &str) -> bool {
    let mut i = 0;
    while i + 1 < tokens.len() {
        if tokens[i].0 == "fn" && is_ident_start(tokens[i + 1].0.as_bytes()[0]) {
            let mut j = i + 2;
            let mut paren = 0usize;
            let mut bracket = 0usize;
            let mut angle = 0usize;
            while j < tokens.len() {
                let token = tokens[j].0.as_str();
                if token == needle {
                    return true;
                }
                match token {
                    "(" => paren += 1,
                    ")" => paren = paren.saturating_sub(1),
                    "[" => bracket += 1,
                    "]" => bracket = bracket.saturating_sub(1),
                    "<" => angle += 1,
                    ">" => {
                        if !(j > 0 && tokens[j - 1].0 == "-") {
                            angle = angle.saturating_sub(1);
                        }
                    }
                    "{" if paren == 0 && bracket == 0 && angle == 0 => break,
                    ";" if paren == 0 && bracket == 0 && angle == 0 => break,
                    _ => {}
                }
                j += 1;
            }
        }
        i += 1;
    }
    false
}

fn fn_signature_contains(tokens: &[(String, usize)], fn_name: &str, needle: &str) -> bool {
    let mut i = 0;
    while i + 1 < tokens.len() {
        if tokens[i].0 == "fn" && tokens[i + 1].0 == fn_name {
            let mut j = i + 2;
            let mut paren = 0usize;
            let mut bracket = 0usize;
            let mut angle = 0usize;
            while j < tokens.len() {
                let token = tokens[j].0.as_str();
                if token == needle {
                    return true;
                }
                match token {
                    "(" => paren += 1,
                    ")" => paren = paren.saturating_sub(1),
                    "[" => bracket += 1,
                    "]" => bracket = bracket.saturating_sub(1),
                    "<" => angle += 1,
                    ">" => {
                        if !(j > 0 && tokens[j - 1].0 == "-") {
                            angle = angle.saturating_sub(1);
                        }
                    }
                    "{" if paren == 0 && bracket == 0 && angle == 0 => break,
                    ";" if paren == 0 && bracket == 0 && angle == 0 => break,
                    _ => {}
                }
                j += 1;
            }
        }
        i += 1;
    }
    false
}

fn fn_is_pub(tokens: &[(String, usize)], fn_name: &str) -> bool {
    let mut i = 0;
    while i + 1 < tokens.len() {
        if tokens[i].0 == "fn" && tokens[i + 1].0 == fn_name {
            let start = i.saturating_sub(6);
            return tokens[start..i].iter().any(|(token, _)| token == "pub");
        }
        i += 1;
    }
    false
}

fn has_token(tokens: &[(String, usize)], name: &str) -> bool {
    tokens.iter().any(|(token, _)| token == name)
}

fn has_string_containing(tokens: &[(String, usize)], needle: &str) -> bool {
    tokens.iter().any(|(token, _)| {
        (token.starts_with('"') || token.starts_with("r\"") || token.starts_with("r#"))
            && token.contains(needle)
    })
}

fn has_poison_recovery(tokens: &[(String, usize)]) -> bool {
    let mut i = 0;
    while i + 1 < tokens.len() {
        if tokens[i].0 == "unwrap_or_else" && tokens[i + 1].0 == "(" {
            let mut depth = 0usize;
            let mut j = i + 1;
            while j < tokens.len() {
                match tokens[j].0.as_str() {
                    "(" => depth += 1,
                    ")" => {
                        depth -= 1;
                        if depth == 0 {
                            break;
                        }
                    }
                    "into_inner" => return true,
                    _ => {}
                }
                j += 1;
            }
        }
        i += 1;
    }
    false
}

fn has_eprintln_macro(tokens: &[(String, usize)]) -> bool {
    tokens
        .windows(2)
        .any(|window| window[0].0 == "eprintln" && window[1].0 == "!")
}

fn has_warn_call(tokens: &[(String, usize)]) -> bool {
    let mut i = 0;
    while i + 1 < tokens.len() {
        if tokens[i].0 == "warn" && tokens[i + 1].0 == "(" {
            let is_fn_def = i > 0 && tokens[i - 1].0 == "fn";
            if !is_fn_def {
                return true;
            }
        }
        i += 1;
    }
    false
}

fn use_paths_only_std(tokens: &[(String, usize)]) -> Vec<String> {
    let mut bad = Vec::new();
    let mut i = 0;
    while i < tokens.len() {
        if tokens[i].0 == "extern" && i + 1 < tokens.len() && tokens[i + 1].0 == "crate" {
            bad.push("extern crate".to_string());
        }
        if tokens[i].0 == "use" {
            let mut j = i + 1;
            if j < tokens.len() && tokens[j].0 == ":" {
                j += 1;
                if j < tokens.len() && tokens[j].0 == ":" {
                    j += 1;
                }
            }
            if j < tokens.len() && tokens[j].0 == "{" {
                j += 1;
            }
            if j < tokens.len() {
                let first = tokens[j].0.as_str();
                if !matches!(first, "std" | "core" | "crate" | "super" | "self") {
                    bad.push(first.to_string());
                }
            }
        }
        i += 1;
    }
    bad
}

fn path_ends_with(path: &Path, suffix: &str) -> bool {
    path.to_string_lossy().replace('\\', "/").ends_with(suffix)
}

fn strip_comment(line: &str) -> &str {
    match line.find('#') {
        Some(index) => &line[..index],
        None => line,
    }
}

fn unquote(value: &str) -> &str {
    let trimmed = value.trim();
    if trimmed.len() >= 2
        && ((trimmed.starts_with('"') && trimmed.ends_with('"'))
            || (trimmed.starts_with('\'') && trimmed.ends_with('\'')))
    {
        &trimmed[1..trimmed.len() - 1]
    } else {
        trimmed
    }
}

fn parse_sections(
    text: &str,
) -> std::collections::BTreeMap<String, std::collections::BTreeMap<String, String>> {
    let mut sections: std::collections::BTreeMap<
        String,
        std::collections::BTreeMap<String, String>,
    > = std::collections::BTreeMap::new();
    let mut current = String::new();
    for raw_line in text.lines() {
        let line = strip_comment(raw_line).trim();
        if line.is_empty() {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            current = line[1..line.len() - 1].trim().to_string();
            sections.entry(current.clone()).or_default();
            continue;
        }
        if let Some((key, value)) = line.split_once('=') {
            sections
                .entry(current.clone())
                .or_default()
                .insert(key.trim().to_string(), value.trim().to_string());
        }
    }
    sections
}

fn bracket_depth(text: &str) -> i32 {
    let mut depth = 0i32;
    for byte in text.bytes() {
        match byte {
            b'[' => depth += 1,
            b']' => depth -= 1,
            _ => {}
        }
    }
    depth
}

fn value_has_mutex_lock_path(value: &str) -> bool {
    let bytes = value.as_bytes();
    let mut i = 0;
    while i + 4 < bytes.len() {
        if bytes[i..].starts_with(b"path") {
            let mut j = i + 4;
            while j < bytes.len() && bytes[j].is_ascii_whitespace() {
                j += 1;
            }
            if j < bytes.len() && bytes[j] == b'=' {
                j += 1;
                while j < bytes.len() && bytes[j].is_ascii_whitespace() {
                    j += 1;
                }
                if j < bytes.len() && bytes[j] == b'"' {
                    j += 1;
                    let start = j;
                    while j < bytes.len() && bytes[j] != b'"' {
                        j += 1;
                    }
                    let path = std::str::from_utf8(&bytes[start..j]).unwrap_or("");
                    if path.ends_with("Mutex::lock") {
                        return true;
                    }
                }
            }
        }
        i += 1;
    }
    false
}

fn clippy_toml_disallows_mutex_lock(text: &str) -> bool {
    let lines: Vec<&str> = text.lines().collect();
    let mut i = 0;
    while i < lines.len() {
        let line = strip_comment(lines[i]).trim();
        if let Some(rest) = line.strip_prefix("disallowed-methods")
            && let Some(value) = rest.trim_start().strip_prefix('=')
        {
            let mut collected = value.trim().to_string();
            let mut depth = bracket_depth(&collected);
            i += 1;
            while depth > 0 && i < lines.len() {
                let next = strip_comment(lines[i]).trim();
                collected.push(' ');
                collected.push_str(next);
                depth = bracket_depth(&collected);
                i += 1;
            }
            if value_has_mutex_lock_path(&collected) {
                return true;
            }
            continue;
        }
        i += 1;
    }
    false
}

#[test]
fn odbc_text_is_generic() {
    let root = repo_root();
    let mut failures = Vec::new();
    let mut files = Vec::new();
    if let Err(error) = collect_rs_files_recursive(&root.join("sdk/src"), &mut files) {
        failures.push(error);
    }
    let mut cleaned: Vec<(PathBuf, Vec<(String, usize)>)> = Vec::new();
    for path in &files {
        match read_non_test_with_strings(path) {
            Ok(source) => cleaned.push((path.clone(), tokenize_with_offsets(&source))),
            Err(error) => failures.push(error),
        }
    }

    let mut trait_bodies = Vec::new();
    for (path, tokens) in &cleaned {
        for body in find_trait_bodies(tokens, "OdbcText") {
            trait_bodies.push((path.clone(), body));
        }
    }
    if trait_bodies.is_empty() {
        failures.push("sdk/src must define `trait OdbcText`".to_string());
    }
    for (path, body) in &trait_bodies {
        let has_unit = body
            .windows(2)
            .any(|window| window[0].0 == "type" && window[1].0 == "Unit");
        let has_read = body
            .windows(3)
            .any(|window| window[0].0 == "unsafe" && window[1].0 == "fn" && window[2].0 == "read");
        let has_write = body
            .windows(3)
            .any(|window| window[0].0 == "unsafe" && window[1].0 == "fn" && window[2].0 == "write");
        if !has_unit {
            failures.push(format!(
                "{}: `trait OdbcText` must declare `type Unit`",
                path.display()
            ));
        }
        if !has_read {
            failures.push(format!(
                "{}: `trait OdbcText` must declare `unsafe fn read`",
                path.display()
            ));
        }
        if !has_write {
            failures.push(format!(
                "{}: `trait OdbcText` must declare `unsafe fn write`",
                path.display()
            ));
        }
    }

    for type_name in ["Ansi", "Wide"] {
        let defined = cleaned.iter().any(|(_, tokens)| {
            tokens
                .windows(2)
                .any(|window| window[0].0 == "struct" && window[1].0 == type_name)
        });
        if !defined {
            failures.push(format!("sdk/src must define `struct {type_name}`"));
        }
        let implemented = cleaned
            .iter()
            .any(|(_, tokens)| has_impl_for(tokens, "OdbcText", type_name));
        if !implemented {
            failures.push(format!(
                "sdk/src must implement `OdbcText` for `{type_name}`"
            ));
        }
    }

    let statement_dir = root.join("sdk/src/odbc/ffi/statement");
    let mut statement_files = Vec::new();
    if let Err(error) = collect_rs_files_recursive(&statement_dir, &mut statement_files) {
        failures.push(error);
    }
    let mut statement_tokens: Vec<(String, usize)> = Vec::new();
    for path in &statement_files {
        match read_non_test_with_strings(path) {
            Ok(source) => {
                statement_tokens.extend(tokenize_with_offsets(&source));
            }
            Err(error) => failures.push(error),
        }
    }
    if statement_tokens
        .windows(3)
        .any(|window| window[0].0 == "wide" && window[1].0 == ":" && window[2].0 == "bool")
    {
        failures
            .push("sdk/src/odbc/ffi/statement/ must not have `wide: bool` parameters".to_string());
    }
    if !has_fn_signature_mentioning(&statement_tokens, "OdbcText") {
        failures.push(
            "sdk/src/odbc/ffi/statement/ must use `OdbcText` as a generic parameter in a function signature"
                .to_string(),
        );
    }
    for type_name in ["Ansi", "Wide"] {
        if !has_token(&statement_tokens, type_name) {
            failures.push(format!(
                "sdk/src/odbc/ffi/statement/ must use `{type_name}` at the ANSI/wide call sites"
            ));
        }
    }

    for relative in [
        "sdk/src/odbc/ffi/connection.rs",
        "sdk/src/odbc/ffi/common.rs",
    ] {
        let path = root.join(relative);
        match read_non_test_with_strings(&path) {
            Ok(source) => {
                let tokens = tokenize_with_offsets(&source);
                if tokens.windows(3).any(|window| {
                    window[0].0 == "wide" && window[1].0 == ":" && window[2].0 == "bool"
                }) {
                    failures.push(format!("{relative} must not have `wide: bool` parameters"));
                }
                if !has_fn_signature_mentioning(&tokens, "OdbcText") {
                    failures.push(format!(
                        "{relative} must use `OdbcText` as a generic parameter in a function signature"
                    ));
                }
                if relative.ends_with("connection.rs") {
                    for type_name in ["Ansi", "Wide"] {
                        if !has_token(&tokens, type_name) {
                            failures.push(format!(
                                "{relative} must use `{type_name}` at the ANSI/wide call sites"
                            ));
                        }
                    }
                }
            }
            Err(error) => failures.push(error),
        }
    }

    assert!(
        failures.is_empty(),
        "OdbcText generic:\n{}",
        failures.join("\n")
    );
}

#[test]
fn mutex_ext_replaces_inline_poison_recovery() {
    let root = repo_root();
    let mut failures = Vec::new();

    let sync_path = root.join("sdk/src/sync.rs");
    if !sync_path.is_file() {
        failures.push("sdk/src/sync.rs must exist".to_string());
    }
    let lib_path = root.join("sdk/src/lib.rs");
    match read_non_test_with_strings(&lib_path) {
        Ok(source) => {
            let tokens = tokenize_with_offsets(&source);
            if !tokens
                .windows(2)
                .any(|window| window[0].0 == "mod" && window[1].0 == "sync")
            {
                failures.push("sdk/src/lib.rs must declare `mod sync`".to_string());
            }
        }
        Err(error) => failures.push(error),
    }

    match read_non_test_with_strings(&sync_path) {
        Ok(source) => {
            let tokens = tokenize_with_offsets(&source);
            let bodies = find_trait_bodies(&tokens, "MutexExt");
            if bodies.is_empty() {
                failures.push("sdk/src/sync.rs must define `trait MutexExt`".to_string());
            }
            for body in &bodies {
                let has_lock_recover = body
                    .windows(2)
                    .any(|window| window[0].0 == "fn" && window[1].0 == "lock_recover");
                let has_guard = body.iter().any(|(token, _)| token == "MutexGuard");
                if !has_lock_recover {
                    failures.push("`trait MutexExt` must declare `fn lock_recover`".to_string());
                }
                if !has_guard {
                    failures.push(
                        "`trait MutexExt::lock_recover` must return `MutexGuard`".to_string(),
                    );
                }
            }
            if !has_impl_for(&tokens, "MutexExt", "Mutex") {
                failures.push("sdk/src/sync.rs must implement `MutexExt` for `Mutex`".to_string());
            }
            if !has_allow_lint(&tokens, "disallowed_methods") {
                failures.push(
                    "sdk/src/sync.rs must allow `clippy::disallowed_methods` for the trait implementation"
                        .to_string(),
                );
            }
        }
        Err(error) => failures.push(error),
    }

    let clippy_path = root.join("clippy.toml");
    match read_normalized(&clippy_path) {
        Ok(text) => {
            if !clippy_toml_disallows_mutex_lock(&text) {
                failures.push(
                    "clippy.toml must have a `disallowed-methods` entry with `path = \"std::sync::Mutex::lock\"`"
                        .to_string(),
                );
            }
        }
        Err(error) => failures.push(error),
    }

    let manifest_path = root.join("Cargo.toml");
    let mut lint_enabled = false;
    match read_normalized(&manifest_path) {
        Ok(text) => {
            let sections = parse_sections(&text);
            if let Some(value) = sections
                .get("workspace.lints.clippy")
                .and_then(|table| table.get("disallowed_methods"))
            {
                let value = unquote(value);
                if value == "warn" || value == "deny" {
                    lint_enabled = true;
                }
            }
        }
        Err(error) => failures.push(error),
    }
    if !lint_enabled {
        match read_non_test_with_strings(&lib_path) {
            Ok(source) => {
                let tokens = tokenize_with_offsets(&source);
                if has_crate_level_lint(&tokens, "disallowed_methods", &["warn", "deny"]) {
                    lint_enabled = true;
                }
            }
            Err(error) => failures.push(error),
        }
    }
    if !lint_enabled {
        failures.push(
            "`clippy::disallowed_methods` must be enabled (workspace lints or crate-level warn/deny)"
                .to_string(),
        );
    }

    let mut files = Vec::new();
    if let Err(error) = collect_rs_files_recursive(&root.join("sdk/src"), &mut files) {
        failures.push(error);
    }
    for path in &files {
        if path_ends_with(path, "sdk/src/sync.rs") {
            continue;
        }
        match read_cleaned_source(path) {
            Ok(source) => {
                let tokens = tokenize_with_offsets(&source.original);
                if has_poison_recovery(&tokens) {
                    failures.push(format!(
                        "{}: inline poison recovery `.unwrap_or_else(...into_inner...)` must use `crate::sync::MutexExt::lock_recover`",
                        path.display()
                    ));
                }
            }
            Err(error) => failures.push(error),
        }
    }

    assert!(failures.is_empty(), "MutexExt:\n{}", failures.join("\n"));
}

#[test]
fn trace_facade_replaces_eprintln() {
    let root = repo_root();
    let mut failures = Vec::new();

    let lib_path = root.join("sdk/src/lib.rs");
    match read_non_test_with_strings(&lib_path) {
        Ok(source) => {
            let tokens = tokenize_with_offsets(&source);
            if !tokens
                .windows(2)
                .any(|window| window[0].0 == "mod" && window[1].0 == "trace")
            {
                failures.push("sdk/src/lib.rs must declare `mod trace`".to_string());
            }
        }
        Err(error) => failures.push(error),
    }

    let trace_path = [
        root.join("sdk/src/trace.rs"),
        root.join("sdk/src/trace/mod.rs"),
    ]
    .into_iter()
    .find(|path| path.is_file());
    match trace_path {
        Some(path) => match read_non_test_with_strings(&path) {
            Ok(source) => {
                let tokens = tokenize_with_offsets(&source);
                if !fn_signature_contains(&tokens, "warn", "Arguments") {
                    failures.push(
                        "crate::trace must define `fn warn(args: fmt::Arguments)`".to_string(),
                    );
                }
                if !fn_is_pub(&tokens, "warn") {
                    failures.push("crate::trace::warn must be `pub(crate)`".to_string());
                }
                if !has_token(&tokens, "FLEX_ODBC_TRACE_FILE")
                    && !has_string_containing(&tokens, "FLEX_ODBC_TRACE_FILE")
                {
                    failures.push(
                        "crate::trace must read the `FLEX_ODBC_TRACE_FILE` environment variable"
                            .to_string(),
                    );
                }
                if !has_token(&tokens, "stderr") {
                    failures.push(
                        "crate::trace must fall back to stderr when `FLEX_ODBC_TRACE_FILE` is unset or empty"
                            .to_string(),
                    );
                }
                if !(has_token(&tokens, "OpenOptions")
                    || has_token(&tokens, "File")
                    || has_token(&tokens, "fs"))
                {
                    failures.push("crate::trace must write to the env-configured file".to_string());
                }
                let bad_uses = use_paths_only_std(&tokens);
                if !bad_uses.is_empty() {
                    failures.push(format!(
                        "crate::trace must use std only (no new dependencies); found use of {bad_uses:?}"
                    ));
                }
                for forbidden in ["secret", "Secret", "oauth", "password", "credential"] {
                    if has_token(&tokens, forbidden) {
                        failures.push(format!(
                            "crate::trace must not reference `{forbidden}` (no secrets in output)"
                        ));
                    }
                }
            }
            Err(error) => failures.push(error),
        },
        None => failures.push("sdk/src/trace.rs (or sdk/src/trace/mod.rs) must exist".to_string()),
    }

    let mut files = Vec::new();
    if let Err(error) = collect_rs_files_recursive(&root.join("sdk/src"), &mut files) {
        failures.push(error);
    }
    for path in &files {
        match read_non_test_with_strings(path) {
            Ok(source) => {
                let tokens = tokenize_with_offsets(&source);
                if has_eprintln_macro(&tokens) {
                    failures.push(format!(
                        "{}: non-test code must not use `eprintln!`; use `crate::trace::warn`",
                        path.display()
                    ));
                }
            }
            Err(error) => failures.push(error),
        }
    }

    for relative in [
        "sdk/src/launcher.rs",
        "sdk/src/setup_engine/provider.rs",
        "sdk/src/odbc/ffi/allocation.rs",
        "sdk/src/odbc/handles/channel.rs",
        "sdk/src/odbc/handles/env.rs",
        "sdk/src/odbc/ffi/test_trust.rs",
        "sdk/src/sidecar.rs",
    ] {
        let path = root.join(relative);
        match read_non_test_with_strings(&path) {
            Ok(source) => {
                let tokens = tokenize_with_offsets(&source);
                if !has_token(&tokens, "trace") || !has_warn_call(&tokens) {
                    failures.push(format!(
                        "{relative} must replace its `eprintln!` sites with `crate::trace::warn`"
                    ));
                }
            }
            Err(error) => failures.push(error),
        }
    }

    assert!(
        failures.is_empty(),
        "trace facade:\n{}",
        failures.join("\n")
    );
}
