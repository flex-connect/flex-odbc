//! Red contract tests for the FFI hot path spec
//! (`docs/test-specs/phase-11/ffi-hot-path.md`).
//!
//! These read the repository tree directly. They fail on the pre-refactor tree
//! and pass once the coder moves the cursor rules into `result_set::Cursor`,
//! extracts the named long functions, replaces argument lists with `FetchPlan`
//! and `BindTarget`, and adds the `too_many_lines` lint and ratchet.

use std::path::{Path, PathBuf};

const NAMED_FUNCTIONS: [&str; 9] = [
    "set_pos",
    "fetch_static",
    "fetch_forward_only",
    "SQLBindParameter",
    "get_desc_field",
    "write_bound_row",
    "get_data",
    "connect_forwarded_with_deadline",
    "acquire_oauth2",
];

const LINE_LIMIT: usize = 120;
const REMAINING_LONG_FUNCTION_BOUND: usize = 14;
const SERVER_RATCHET_BOUND: usize = 2;
const CATALOG_BACKEND_CALLS: [&str; 10] = [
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
];
const TOO_MANY_ARGUMENTS_BOUND: usize = 14;
const FFI_TOO_MANY_ARGUMENTS_BOUND: usize = 9;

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

#[derive(Debug, Clone)]
struct FnDef {
    name: String,
    fn_index: usize,
    open_line: usize,
    line_count: usize,
}

fn find_functions(cleaned: &str, test_ranges: &[(usize, usize)]) -> Vec<FnDef> {
    let tokens = tokenize_with_offsets(cleaned);
    let line_starts = compute_line_starts(cleaned);
    let lines: Vec<&str> = cleaned.lines().collect();
    let mut defs = Vec::new();
    let mut i = 0;
    while i + 1 < tokens.len() {
        if tokens[i].0 != "fn" {
            i += 1;
            continue;
        }
        let fn_offset = tokens[i].1;
        if test_ranges
            .iter()
            .any(|&(start, end)| fn_offset >= start && fn_offset < end)
        {
            i += 1;
            continue;
        }
        let name = &tokens[i + 1].0;
        if name.is_empty() || !is_ident_start(name.as_bytes()[0]) {
            i += 1;
            continue;
        }
        let mut j = i + 2;
        let mut paren = 0usize;
        let mut bracket = 0usize;
        let mut angle = 0usize;
        let mut open_index = None;
        while j < tokens.len() {
            let token = tokens[j].0.as_str();
            match token {
                "(" => paren += 1,
                ")" => paren = paren.saturating_sub(1),
                "[" => bracket += 1,
                "]" => bracket = bracket.saturating_sub(1),
                "<" => angle += 1,
                ">" => {
                    if j == 0 || tokens[j - 1].0 != "-" {
                        angle = angle.saturating_sub(1);
                    }
                }
                "{" if paren == 0 && bracket == 0 && angle == 0 => {
                    open_index = Some(j);
                    break;
                }
                ";" if paren == 0 && bracket == 0 && angle == 0 => break,
                _ => {}
            }
            j += 1;
        }
        let Some(open_index) = open_index else {
            i += 1;
            continue;
        };
        let mut depth = 0usize;
        let mut close_index = None;
        let mut k = open_index;
        while k < tokens.len() {
            match tokens[k].0.as_str() {
                "{" => depth += 1,
                "}" => {
                    depth -= 1;
                    if depth == 0 {
                        close_index = Some(k);
                        break;
                    }
                }
                _ => {}
            }
            k += 1;
        }
        let Some(close_index) = close_index else {
            i += 1;
            continue;
        };
        let open_line = line_of(&line_starts, tokens[open_index].1);
        let close_line = line_of(&line_starts, tokens[close_index].1);
        let mut line_count = 0usize;
        if close_line > open_line + 1 {
            for line_number in (open_line + 1)..close_line {
                if let Some(line) = lines.get(line_number - 1)
                    && !line.trim().is_empty()
                {
                    line_count += 1;
                }
            }
        }
        defs.push(FnDef {
            name: name.clone(),
            fn_index: i,
            open_line,
            line_count,
        });
        i += 1;
    }
    defs
}

fn fn_has_allow(tokens: &[(String, usize)], fn_index: usize, lint: &str) -> bool {
    let mut i = fn_index;
    loop {
        if i == 0 {
            return false;
        }
        let prev = tokens[i - 1].0.as_str();
        if matches!(
            prev,
            "pub" | "unsafe" | "extern" | "const" | "async" | "default"
        ) {
            i -= 1;
            if prev == "pub" && i > 0 && tokens[i - 1].0 == ")" {
                let mut depth = 0usize;
                let mut j = i - 1;
                loop {
                    match tokens[j].0.as_str() {
                        ")" => depth += 1,
                        "(" => {
                            depth -= 1;
                            if depth == 0 {
                                break;
                            }
                        }
                        _ => {}
                    }
                    if j == 0 {
                        break;
                    }
                    j -= 1;
                }
                i = j;
            }
            continue;
        }
        if prev == ")" {
            let mut depth = 0usize;
            let mut j = i - 1;
            loop {
                match tokens[j].0.as_str() {
                    ")" => depth += 1,
                    "(" => {
                        depth -= 1;
                        if depth == 0 {
                            break;
                        }
                    }
                    _ => {}
                }
                if j == 0 {
                    break;
                }
                j -= 1;
            }
            if j > 0 && tokens[j - 1].0 == "pub" {
                i = j - 1;
                continue;
            }
            break;
        }
        if prev.starts_with('"') {
            i -= 1;
            continue;
        }
        break;
    }
    loop {
        if i == 0 || tokens[i - 1].0 != "]" {
            return false;
        }
        let mut depth = 0usize;
        let mut j = i - 1;
        loop {
            match tokens[j].0.as_str() {
                "]" => depth += 1,
                "[" => {
                    depth -= 1;
                    if depth == 0 {
                        break;
                    }
                }
                _ => {}
            }
            if j == 0 {
                return false;
            }
            j -= 1;
        }
        if j == 0 || tokens[j - 1].0 != "#" {
            return false;
        }
        let attr_start = j - 1;
        let attr_tokens: Vec<&str> = tokens[attr_start..i]
            .iter()
            .map(|(token, _)| token.as_str())
            .collect();
        if attr_tokens.contains(&"allow") && attr_tokens.contains(&lint) {
            return true;
        }
        i = attr_start;
    }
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

fn impl_method_names(tokens: &[(String, usize)], type_name: &str) -> Vec<String> {
    let mut names = Vec::new();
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
        let is_inherent = header.contains(&type_name) && !header.contains(&"for");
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
        let Some(close) = close else {
            i += 1;
            continue;
        };
        if is_inherent {
            let mut m = open + 1;
            while m + 1 < close {
                if tokens[m].0 == "fn" && is_ident_start(tokens[m + 1].0.as_bytes()[0]) {
                    names.push(tokens[m + 1].0.clone());
                }
                m += 1;
            }
        }
        i = close + 1;
    }
    names
}

fn has_type_definition(tokens: &[(String, usize)], name: &str) -> bool {
    tokens
        .windows(2)
        .any(|window| matches!(window[0].0.as_str(), "struct" | "enum") && window[1].0 == name)
}

fn type_used_in_fn_signature(tokens: &[(String, usize)], type_name: &str) -> bool {
    let mut i = 0;
    while i + 1 < tokens.len() {
        if tokens[i].0 == "fn" && is_ident_start(tokens[i + 1].0.as_bytes()[0]) {
            let mut j = i + 2;
            let mut paren = 0usize;
            let mut bracket = 0usize;
            let mut angle = 0usize;
            while j < tokens.len() {
                let token = tokens[j].0.as_str();
                if token == type_name {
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

fn has_field_access(tokens: &[(String, usize)], object: &str, field: &str) -> bool {
    let mut i = 0;
    while i + 2 < tokens.len() {
        if tokens[i].0 == object && tokens[i + 1].0 == "." && tokens[i + 2].0 == field {
            let is_method_call = i + 3 < tokens.len() && tokens[i + 3].0 == "(";
            if !is_method_call {
                return true;
            }
        }
        i += 1;
    }
    false
}

fn has_method_call(tokens: &[(String, usize)], name: &str) -> bool {
    let mut i = 1;
    while i + 1 < tokens.len() {
        if tokens[i].0 == name && tokens[i + 1].0 == "(" {
            let method_call = tokens[i - 1].0 == ".";
            let associated_call = i >= 2 && tokens[i - 1].0 == ":" && tokens[i - 2].0 == ":";
            if method_call || associated_call {
                return true;
            }
        }
        i += 1;
    }
    false
}

fn find_fn_body_tokens(tokens: &[(String, usize)], name: &str) -> Option<Vec<(String, usize)>> {
    let mut i = 0;
    while i + 1 < tokens.len() {
        if tokens[i].0 == "fn" && tokens[i + 1].0 == name {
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
            let Some(open) = open else {
                i += 1;
                continue;
            };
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
            let Some(close) = close else {
                i += 1;
                continue;
            };
            return Some(tokens[open + 1..close].to_vec());
        }
        i += 1;
    }
    None
}

fn find_impl_block_tokens<'a>(
    tokens: &'a [(String, usize)],
    header: &[&str],
) -> Option<&'a [(String, usize)]> {
    let mut i = 0;
    while i + header.len() <= tokens.len() {
        if header
            .iter()
            .enumerate()
            .all(|(offset, word)| tokens[i + offset].0 == *word)
        {
            let mut j = i + header.len();
            while j < tokens.len() && tokens[j].0 != "{" {
                j += 1;
            }
            if j == tokens.len() {
                return None;
            }
            let mut depth = 0usize;
            let mut k = j;
            while k < tokens.len() {
                match tokens[k].0.as_str() {
                    "{" => depth += 1,
                    "}" => {
                        depth -= 1;
                        if depth == 0 {
                            return Some(&tokens[j + 1..k]);
                        }
                    }
                    _ => {}
                }
                k += 1;
            }
            return None;
        }
        i += 1;
    }
    None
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

#[test]
fn cursor_owns_rowset_rules() {
    let root = repo_root();
    let mut failures = Vec::new();
    let mut files = Vec::new();
    if let Err(error) = collect_rs_files_recursive(&root.join("sdk/src"), &mut files) {
        failures.push(error);
    }
    let mut cleaned_files: Vec<(PathBuf, Vec<(String, usize)>)> = Vec::new();
    for path in &files {
        match read_non_test_with_strings(path) {
            Ok(cleaned) => {
                let tokens = tokenize_with_offsets(&cleaned);
                cleaned_files.push((path.clone(), tokens));
            }
            Err(error) => failures.push(error),
        }
    }

    let mut cursor_methods = Vec::new();
    for (_path, tokens) in &cleaned_files {
        cursor_methods.extend(impl_method_names(tokens, "Cursor"));
    }
    for method in ["next_rowset", "needs_page", "absorb"] {
        if !cursor_methods.iter().any(|name| name == method) {
            failures.push(format!("result_set::Cursor must define `{method}`"));
        }
    }

    if !cleaned_files
        .iter()
        .any(|(_, tokens)| has_type_definition(tokens, "RowsetStep"))
    {
        failures.push("sdk/src must define `RowsetStep` (struct or enum)".to_string());
    }

    let statement_dirs = [
        root.join("sdk/src/odbc/ffi/statement"),
        root.join("sdk/src/odbc/stmt"),
    ];
    let mut statement_tokens: Vec<(String, usize)> = Vec::new();
    for (path, tokens) in &cleaned_files {
        if statement_dirs.iter().any(|dir| path.starts_with(dir)) {
            statement_tokens.extend(tokens.iter().cloned());
        }
    }
    {
        for method in ["next_rowset", "needs_page", "absorb"] {
            if !has_method_call(&statement_tokens, method) {
                failures.push(format!(
                    "sdk/src/odbc/ffi/statement/ or sdk/src/odbc/stmt/ must call Cursor::{method}"
                ));
            }
        }
        if !statement_tokens
            .iter()
            .any(|(token, _)| token == "RowsetStep")
        {
            failures.push(
                "sdk/src/odbc/ffi/statement/ or sdk/src/odbc/stmt/ must use RowsetStep".to_string(),
            );
        }
        if has_field_access(&statement_tokens, "cursor", "last_result_row") {
            failures.push(
                "sdk/src/odbc/ffi/statement/ or sdk/src/odbc/stmt/ must not access cursor.last_result_row directly"
                    .to_string(),
            );
        }
    }

    let stmt_path = root.join("sdk/src/odbc/handles/statement.rs");
    match read_non_test_with_strings(&stmt_path) {
        Ok(cleaned) => {
            let tokens = tokenize_with_offsets(&cleaned);
            match find_fn_body_tokens(&tokens, "cursor_row_count") {
                Some(body) => {
                    if has_field_access(&body, "cursor", "last_result_row") {
                        failures.push(
                            "Statement::cursor_row_count must not access cursor.last_result_row directly"
                                .to_string(),
                        );
                    }
                    let mut has_cursor_method = false;
                    let mut i = 1;
                    while i + 2 < body.len() {
                        let method_on_cursor = body[i - 1].0 == "cursor"
                            && body[i].0 == "."
                            && is_ident_start(body[i + 1].0.as_bytes()[0])
                            && body[i + 2].0 == "(";
                        let associated_on_cursor = i >= 2
                            && body[i - 2].0 == "Cursor"
                            && body[i - 1].0 == ":"
                            && body[i].0 == ":"
                            && is_ident_start(body[i + 1].0.as_bytes()[0])
                            && body[i + 2].0 == "(";
                        if method_on_cursor || associated_on_cursor {
                            has_cursor_method = true;
                            break;
                        }
                        i += 1;
                    }
                    if !has_cursor_method {
                        failures.push(
                            "Statement::cursor_row_count must call a Cursor method".to_string(),
                        );
                    }
                }
                None => failures.push(
                    "sdk/src/odbc/handles/statement.rs must define cursor_row_count".to_string(),
                ),
            }
        }
        Err(error) => failures.push(error),
    }

    assert!(
        failures.is_empty(),
        "cursor ownership:\n{}",
        failures.join("\n")
    );
}

#[test]
fn long_functions_are_extracted() {
    let root = repo_root();
    let mut failures = Vec::new();
    let mut files = Vec::new();
    if let Err(error) = collect_rs_files_recursive(&root.join("sdk/src"), &mut files) {
        failures.push(error);
    }
    let mut all_defs: Vec<(PathBuf, FnDef)> = Vec::new();
    let mut all_tokens: Vec<(PathBuf, Vec<(String, usize)>)> = Vec::new();
    for path in &files {
        match read_cleaned_source(path) {
            Ok(source) => {
                let tokens = tokenize_with_offsets(&source.non_test);
                for def in find_functions(&source.original, &source.test_ranges) {
                    all_defs.push((path.clone(), def));
                }
                all_tokens.push((path.clone(), tokens));
            }
            Err(error) => failures.push(error),
        }
    }

    for name in NAMED_FUNCTIONS {
        let matching: Vec<&FnDef> = all_defs
            .iter()
            .filter(|(_, def)| def.name == name)
            .map(|(_, def)| def)
            .collect();
        if matching.is_empty() {
            failures.push(format!(
                "named function `{name}` is not defined under sdk/src"
            ));
            continue;
        }
        for def in matching {
            if def.line_count > LINE_LIMIT {
                failures.push(format!(
                    "`{name}` is {} lines (limit {LINE_LIMIT})",
                    def.line_count
                ));
            }
        }
    }

    for type_name in ["FetchPlan", "BindTarget"] {
        let defined = all_tokens.iter().any(|(_, tokens)| {
            tokens
                .windows(2)
                .any(|window| window[0].0 == "struct" && window[1].0 == type_name)
        });
        if !defined {
            failures.push(format!("sdk/src must define `struct {type_name}`"));
        }
        let used = all_tokens
            .iter()
            .any(|(_, tokens)| type_used_in_fn_signature(tokens, type_name));
        if !used {
            failures.push(format!(
                "`{type_name}` must be used in a function signature"
            ));
        }
    }

    let mut total_allows = 0usize;
    let mut ffi_allows = 0usize;
    for (path, tokens) in &all_tokens {
        let count = count_allow_attributes(tokens, "too_many_arguments");
        total_allows += count;
        if path.starts_with(root.join("sdk/src/odbc/ffi/statement")) {
            ffi_allows += count;
        }
    }
    if total_allows >= TOO_MANY_ARGUMENTS_BOUND {
        failures.push(format!(
            "sdk/src non-test #[allow(clippy::too_many_arguments)] count is {total_allows}, expected < {TOO_MANY_ARGUMENTS_BOUND}"
        ));
    }
    if ffi_allows >= FFI_TOO_MANY_ARGUMENTS_BOUND {
        failures.push(format!(
            "ffi/statement/ #[allow(clippy::too_many_arguments)] count is {ffi_allows}, expected < {FFI_TOO_MANY_ARGUMENTS_BOUND}"
        ));
    }

    assert!(
        failures.is_empty(),
        "long function extraction:\n{}",
        failures.join("\n")
    );
}

fn check_lint_config(root: &Path, failures: &mut Vec<String>) {
    let manifest_path = root.join("Cargo.toml");
    match read_normalized(&manifest_path) {
        Ok(text) => {
            let sections = parse_sections(&text);
            match sections
                .get("workspace.lints.clippy")
                .and_then(|table| table.get("too_many_lines"))
            {
                Some(value) if unquote(value) == "warn" => {}
                Some(value) => failures.push(format!(
                    "[workspace.lints.clippy] too_many_lines = {value}, expected \"warn\""
                )),
                None => failures.push(
                    "[workspace.lints.clippy] is missing too_many_lines = \"warn\"".to_string(),
                ),
            }
            if sections
                .get("workspace.lints.rust")
                .is_some_and(|table| table.contains_key("too_many_lines"))
            {
                failures.push("[workspace.lints.rust] must not contain too_many_lines".to_string());
            }
        }
        Err(error) => failures.push(error),
    }

    let clippy_path = root.join("clippy.toml");
    match read_normalized(&clippy_path) {
        Ok(text) => {
            let sections = parse_sections(&text);
            match sections
                .get("")
                .and_then(|table| table.get("too-many-lines-threshold"))
            {
                Some(value) if unquote(value) == "120" => {}
                Some(value) => failures.push(format!(
                    "clippy.toml too-many-lines-threshold = {value}, expected 120"
                )),
                None => failures
                    .push("clippy.toml is missing too-many-lines-threshold = 120".to_string()),
            }
        }
        Err(error) => failures.push(error),
    }
}

fn collect_ratchet_files(root: &Path, failures: &mut Vec<String>) -> Vec<(PathBuf, bool)> {
    let mut files = Vec::new();
    if let Err(error) = collect_rs_files_recursive(&root.join("sdk/src"), &mut files) {
        failures.push(error);
    }
    let mut server_files = Vec::new();
    for dir in ["crates/flex-odbc-server/src", "crates/flex-odbc-proto/src"] {
        if let Err(error) = collect_rs_files_recursive(&root.join(dir), &mut server_files) {
            failures.push(error);
        }
    }
    files
        .into_iter()
        .map(|path| (path, true))
        .chain(server_files.into_iter().map(|path| (path, false)))
        .collect()
}

fn scan_ratchet_files(scanned: &[(PathBuf, bool)], failures: &mut Vec<String>) -> (usize, usize) {
    let mut allow_count = 0usize;
    let mut server_allow_count = 0usize;
    for (path, is_sdk) in scanned {
        let source = match read_cleaned_source(path) {
            Ok(source) => source,
            Err(error) => {
                failures.push(error);
                continue;
            }
        };
        let non_test_tokens = tokenize_with_offsets(&source.non_test);
        let allow = count_allow_attributes(&non_test_tokens, "too_many_lines");
        if *is_sdk {
            allow_count += allow;
        } else {
            server_allow_count += allow;
        }
        if has_crate_level_allow(&non_test_tokens, "too_many_lines") {
            failures.push(format!(
                "{}: crate-level #![allow(clippy::too_many_lines)] defeats the ratchet",
                path.display()
            ));
        }
        let original_tokens = tokenize_with_offsets(&source.original);
        for def in find_functions(&source.original, &source.test_ranges) {
            let allowed = fn_has_allow(&original_tokens, def.fn_index, "too_many_lines");
            if def.line_count > LINE_LIMIT && !allowed {
                failures.push(format!(
                    "{}:{} `{}` is {} lines without #[allow(clippy::too_many_lines)]",
                    path.display(),
                    def.open_line,
                    def.name,
                    def.line_count
                ));
            }
            if NAMED_FUNCTIONS.contains(&def.name.as_str()) && allowed {
                failures.push(format!(
                    "{}:{} `{}` must not carry #[allow(clippy::too_many_lines)]",
                    path.display(),
                    def.open_line,
                    def.name
                ));
            }
        }
    }
    (allow_count, server_allow_count)
}

fn check_router_catalog_calls(root: &Path, failures: &mut Vec<String>) {
    let router_path = root.join("crates/flex-odbc-server/src/router.rs");
    let source = match read_cleaned_source(&router_path) {
        Ok(source) => source,
        Err(error) => {
            failures.push(error);
            return;
        }
    };
    let non_test_tokens = tokenize_with_offsets(&source.non_test);
    let Some(impl_tokens) = find_impl_block_tokens(
        &non_test_tokens,
        &["impl", "SessionHandler", "for", "Router"],
    ) else {
        failures.push(format!(
            "{}: non-test `impl SessionHandler for Router` not found",
            router_path.display()
        ));
        return;
    };
    let Some(body) = find_fn_body_tokens(impl_tokens, "call") else {
        failures.push(format!(
            "{}: non-test `Router::call` not found",
            router_path.display()
        ));
        return;
    };
    for backend_call in CATALOG_BACKEND_CALLS {
        if has_method_call(&body, backend_call) {
            failures.push(format!(
                "{}: non-test `Router::call` still contains catalog backend call `{backend_call}`",
                router_path.display()
            ));
        }
    }
}

#[test]
fn lint_config_and_ratchet() {
    let root = repo_root();
    let mut failures = Vec::new();

    check_lint_config(&root, &mut failures);

    let scanned = collect_ratchet_files(&root, &mut failures);
    let (allow_count, server_allow_count) = scan_ratchet_files(&scanned, &mut failures);
    if allow_count > REMAINING_LONG_FUNCTION_BOUND {
        failures.push(format!(
            "sdk/src has {allow_count} #[allow(clippy::too_many_lines)] attributes, ratchet bound is {REMAINING_LONG_FUNCTION_BOUND}"
        ));
    }
    if server_allow_count > SERVER_RATCHET_BOUND {
        failures.push(format!(
            "crates/flex-odbc-server/src + crates/flex-odbc-proto/src have {server_allow_count} non-test #[allow(clippy::too_many_lines)] attributes, ratchet bound is {SERVER_RATCHET_BOUND}"
        ));
    }

    check_router_catalog_calls(&root, &mut failures);

    assert!(
        failures.is_empty(),
        "too_many_lines lint and ratchet:\n{}",
        failures.join("\n")
    );
}
