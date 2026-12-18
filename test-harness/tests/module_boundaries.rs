//! Red contract tests for the module-boundaries spec
//! (`docs/test-specs/phase-11/module-boundaries.md`).
//!
//! These read the repository tree directly. They fail on the pre-refactor tree
//! and pass once the coder moves the connection-string/schema grammar into a
//! neutral `connstr` module, breaks the `odbc` <-> `setup_engine` edges, splits
//! `odbc/auth.rs` and `platform.rs`, and removes the duplicate connection-string
//! scanner.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

const AUTH_ROOT_MAX_LINES: usize = 600;

const AUTH_SUBMODULES: [&str; 5] = ["infer", "material", "echo", "oauth_flow", "seams"];

const AUTH_REEXPORTS: &[&str] = &[
    "AuthError",
    "Family",
    "Selection",
    "ResolvedAuth",
    "CertificateSource",
    "STATE_CONFIG",
    "STATE_PROTOCOL",
    "STATE_CONNECTION",
    "STATE_AUTHORIZATION",
    "STATE_TIMEOUT",
    "AuthCapabilities",
    "infer_family",
    "build_material",
    "integrated_material",
    "build_validated_material",
    "validate_material",
    "auth_config_request",
    "merge_selection",
    "wire_connection_string",
    "echo_connection_string",
    "ScriptedTokenClock",
    "install_scripted_token_clock",
    "take_scripted_token_clock",
    "clear_token_cache",
    // Scripted seam re-exports.
    "LaunchRecord",
    "ScriptedBrowser",
    "install_scripted_browser",
    "take_scripted_browser",
    "DeviceCodePrompt",
    "ScriptedDeviceCodeClock",
    "ScriptedDeviceCodePresenter",
    "install_scripted_device_code_clock",
    "install_scripted_device_code_presenter",
    "take_scripted_device_code_clock",
    "take_scripted_device_code_presenter",
    "ScriptedDiscoveryClock",
    "install_scripted_discovery_clock",
    "take_scripted_discovery_clock",
    "DeviceAuthorizationMode",
    "DiscoveryMode",
    "HttpPolicy",
    "ProxyPolicy",
    "RecordedHttpPolicy",
    "RecordedHttpRequest",
    "RecordedProxyPolicy",
    "RecordedTlsPolicy",
    "ScriptedTransport",
    "TlsPolicy",
    "TokenMode",
    "install_scripted_transport",
    "take_scripted_transport",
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
                if cursor < bytes.len() && bytes[cursor] == b'#' {
                    if let Some(end) = skip_attribute(cleaned, cursor) {
                        cursor = end;
                        continue;
                    }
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

fn contains_path(tokens: &[String], segments: &[&str]) -> bool {
    let mut expected: Vec<&str> = Vec::new();
    for (index, segment) in segments.iter().enumerate() {
        if index > 0 {
            expected.push(":");
            expected.push(":");
        }
        expected.push(segment);
    }
    if expected.is_empty() {
        return true;
    }
    tokens.windows(expected.len()).any(|window| {
        window
            .iter()
            .zip(expected.iter())
            .all(|(token, want)| token == want)
    })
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
            if let Some(name) = tokens.get(index + 1) {
                if is_ident_start(name.as_bytes()[0]) {
                    defined.insert(name.clone());
                }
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

fn declares_pub_mod(source: &str, name: &str) -> bool {
    let cleaned = strip_rust_comments_and_strings(source);
    let tokens = tokenize(&cleaned);
    tokens.windows(4).any(|window| {
        window[0] == "pub" && window[1] == "mod" && window[2] == name && window[3] == ";"
    })
}

fn defines_pub_fn(cleaned: &str, name: &str) -> bool {
    let tokens = tokenize(cleaned);
    tokens
        .windows(3)
        .any(|window| window[0] == "pub" && window[1] == "fn" && window[2] == name)
}

#[derive(Debug, Clone)]
struct UseImport {
    path: Vec<String>,
    name: String,
    is_pub: bool,
}

fn is_pub_before(tokens: &[String], use_index: usize) -> bool {
    if use_index == 0 {
        return false;
    }
    let previous = &tokens[use_index - 1];
    if previous == "pub" {
        return true;
    }
    if previous == ")" {
        let mut depth = 1usize;
        let mut index = use_index - 1;
        while index > 0 {
            index -= 1;
            if tokens[index] == ")" {
                depth += 1;
            } else if tokens[index] == "(" {
                depth -= 1;
                if depth == 0 {
                    return index > 0 && tokens[index - 1] == "pub";
                }
            }
        }
    }
    false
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

fn read_use_imports(path: &Path) -> Result<Vec<UseImport>, String> {
    let text = read_normalized(path)?;
    let cleaned = strip_rust_comments_and_strings(&text);
    Ok(parse_use_statements(&cleaned))
}

fn path_is(path: &[String], expected: &[&str]) -> bool {
    path.len() == expected.len()
        && path
            .iter()
            .zip(expected.iter())
            .all(|(segment, want)| segment == want)
}

fn pub_use_from_path(cleaned: &str, path: &[&str]) -> (BTreeSet<String>, bool) {
    let imports = parse_use_statements(cleaned);
    let mut names = BTreeSet::new();
    let mut glob = false;
    for import in imports {
        if import.is_pub && path_is(&import.path, path) {
            if import.name == "*" {
                glob = true;
            } else {
                names.insert(import.name);
            }
        }
    }
    (names, glob)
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

/// Collect the names imported by `pub`-visibility `use` statements and the
/// module names of any glob re-exports (`pub use module::*;`).
fn collect_pub_use_names(cleaned: &str) -> (BTreeSet<String>, BTreeSet<String>) {
    let bytes = cleaned.as_bytes();
    let mut explicit = BTreeSet::new();
    let mut globs = BTreeSet::new();
    let mut index = 0;
    while index < bytes.len() {
        if is_ident_start(bytes[index]) {
            let start = index;
            while index < bytes.len() && is_ident_char(bytes[index]) {
                index += 1;
            }
            if &cleaned[start..index] == "use" {
                let mut boundary = start;
                while boundary > 0 {
                    let previous = bytes[boundary - 1];
                    if previous == b';' || previous == b'{' || previous == b'}' {
                        break;
                    }
                    boundary -= 1;
                }
                let prefix = &cleaned[boundary..start];
                if contains_identifier(prefix, "pub") {
                    let mut end = index;
                    while end < bytes.len() && bytes[end] != b';' {
                        end += 1;
                    }
                    let tree = &cleaned[index..end];
                    let names = identifiers(tree);
                    if tree.contains('*') {
                        if let Some(module) = names.last() {
                            globs.insert(module.clone());
                        }
                    }
                    let mut cursor = 0;
                    while cursor < names.len() {
                        let name = &names[cursor];
                        if name == "as" {
                            if cursor + 1 < names.len() {
                                explicit.insert(names[cursor + 1].clone());
                                cursor += 2;
                                continue;
                            }
                        } else if cursor + 1 < names.len() && names[cursor + 1] == "as" {
                            cursor += 1;
                            continue;
                        } else if name != "self" && name != "super" && name != "crate" {
                            explicit.insert(name.clone());
                        }
                        cursor += 1;
                    }
                }
            }
        } else {
            index += 1;
        }
    }
    (explicit, globs)
}

fn identifiers(text: &str) -> Vec<String> {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut index = 0;
    while index < bytes.len() {
        if is_ident_start(bytes[index]) {
            let start = index;
            while index < bytes.len() && is_ident_char(bytes[index]) {
                index += 1;
            }
            out.push(text[start..index].to_string());
        } else {
            index += 1;
        }
    }
    out
}

/// Collect the names of items defined directly in `cleaned` with `pub`
/// visibility (`pub`, `pub(crate)`, `pub(super)`, `pub(in ...)`) as a
/// `struct`, `enum`, `fn`, `unsafe fn`, `const`, `static`, `type`, or `trait`.
fn collect_pub_definitions(cleaned: &str) -> BTreeSet<String> {
    let tokens = tokenize(cleaned);
    let mut defined = BTreeSet::new();
    let mut index = 0;
    while index < tokens.len() {
        if tokens[index] != "pub" {
            index += 1;
            continue;
        }
        let mut cursor = index + 1;
        if cursor < tokens.len() && tokens[cursor] == "(" {
            let mut depth = 1usize;
            cursor += 1;
            while cursor < tokens.len() && depth > 0 {
                if tokens[cursor] == "(" {
                    depth += 1;
                } else if tokens[cursor] == ")" {
                    depth -= 1;
                }
                cursor += 1;
            }
        }
        while let Some(token) = tokens.get(cursor).map(String::as_str) {
            if matches!(token, "unsafe" | "async" | "extern") {
                cursor += 1;
                continue;
            }
            if token == "const"
                && tokens.get(cursor + 1).is_some_and(|next| {
                    matches!(next.as_str(), "fn" | "unsafe" | "async" | "extern")
                })
            {
                cursor += 1;
                continue;
            }
            break;
        }
        let Some(keyword) = tokens.get(cursor).map(String::as_str) else {
            index += 1;
            continue;
        };
        if matches!(
            keyword,
            "struct" | "enum" | "fn" | "const" | "static" | "type" | "trait"
        ) {
            if let Some(name) = tokens.get(cursor + 1) {
                if is_ident_start(name.as_bytes()[0]) {
                    defined.insert(name.clone());
                }
            }
        }
        index += 1;
    }
    defined
}

fn assert_reexports_in_dir(
    mod_rs: &Path,
    submodule_dir: &Path,
    required: &[&str],
    submodules: &[&str],
    label: &str,
    failures: &mut Vec<String>,
) {
    let text = match read_non_test_cleaned(mod_rs) {
        Ok(text) => text,
        Err(error) => {
            failures.push(error);
            return;
        }
    };
    let (explicit, globs) = collect_pub_use_names(&text);
    let defined = collect_pub_definitions(&text);
    let mut submodule_texts = BTreeMap::new();
    for submodule in submodules {
        let path = submodule_dir.join(format!("{submodule}.rs"));
        if let Ok(text) = read_non_test_cleaned(&path) {
            submodule_texts.insert((*submodule).to_string(), text);
        }
    }
    for item in required {
        if explicit.contains(*item) || defined.contains(*item) {
            continue;
        }
        let covered_by_glob = globs.iter().any(|module| {
            submodule_texts
                .get(module)
                .is_some_and(|text| contains_identifier(text, item))
        });
        if !covered_by_glob {
            failures.push(format!("{label}: missing re-export of {item}"));
        }
    }
}

fn assert_submodules_non_empty(
    dir: &Path,
    submodules: &[&str],
    label: &str,
    failures: &mut Vec<String>,
) {
    for submodule in submodules {
        let path = dir.join(format!("{submodule}.rs"));
        if !path.is_file() {
            continue;
        }
        match read_non_test_cleaned(&path) {
            Ok(text) => {
                if text.trim().is_empty() {
                    failures.push(format!("{label}/{submodule}.rs must not be empty"));
                }
            }
            Err(error) => failures.push(error),
        }
    }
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

#[test]
fn connstr_module_is_neutral() {
    let root = repo_root();
    let mut failures = Vec::new();

    let connstr_path = root.join("sdk/src/connstr.rs");
    if !connstr_path.is_file() {
        failures.push("sdk/src/connstr.rs must exist".to_string());
    }

    let lib_rs = root.join("sdk/src/lib.rs");
    match read_normalized(&lib_rs) {
        Ok(text) => {
            if !declares_pub_mod(&text, "connstr") {
                failures.push("sdk/src/lib.rs must declare `pub mod connstr;`".to_string());
            }
        }
        Err(error) => failures.push(error),
    }

    let connstr_defs = match read_non_test_cleaned(&connstr_path) {
        Ok(cleaned) => {
            let tokens = tokenize(&cleaned);
            if contains_crate_path(&tokens) {
                failures.push(
                    "sdk/src/connstr.rs non-test code must not reference `crate::`".to_string(),
                );
            }
            collect_definitions(&cleaned)
        }
        Err(error) => {
            failures.push(error);
            BTreeSet::new()
        }
    };
    for name in [
        "ConnectionString",
        "quote_value",
        "DsnError",
        "Schema",
        "Group",
        "Property",
        "PropertyType",
        "PropertyValue",
        "SchemaError",
        "MAX_SCHEMA_BYTES",
        "SQLSMALLINT",
        "SQL_NTS",
    ] {
        if !connstr_defs.contains(name) {
            failures.push(format!("sdk/src/connstr.rs must define {name}"));
        }
    }

    let dsn_path = root.join("sdk/src/setup_engine/dsn.rs");
    match read_non_test_cleaned(&dsn_path) {
        Ok(cleaned) => {
            let tokens = tokenize(&cleaned);
            if contains_path(&tokens, &["crate", "odbc"]) {
                failures
                    .push("sdk/src/setup_engine/dsn.rs must not reference crate::odbc".to_string());
            }
            let (names, glob) = pub_use_from_path(&cleaned, &["crate", "connstr"]);
            for name in ["ConnectionString", "quote_value", "DsnError"] {
                if !names.contains(name) && !(glob && connstr_defs.contains(name)) {
                    failures.push(format!(
                        "sdk/src/setup_engine/dsn.rs must re-export {name} from crate::connstr"
                    ));
                }
            }
        }
        Err(error) => failures.push(error),
    }

    let schema_path = root.join("sdk/src/setup_engine/schema.rs");
    match read_non_test_cleaned(&schema_path) {
        Ok(cleaned) => {
            let (names, glob) = pub_use_from_path(&cleaned, &["crate", "connstr"]);
            for name in [
                "Schema",
                "Group",
                "Property",
                "PropertyType",
                "PropertyValue",
                "SchemaError",
                "MAX_SCHEMA_BYTES",
            ] {
                if !names.contains(name) && !(glob && connstr_defs.contains(name)) {
                    failures.push(format!(
                        "sdk/src/setup_engine/schema.rs must re-export {name} from crate::connstr"
                    ));
                }
            }
        }
        Err(error) => failures.push(error),
    }

    let setup_dir = root.join("sdk/src/setup_engine");
    let mut files = Vec::new();
    if let Err(error) = collect_rs_files_recursive(&setup_dir, &mut files) {
        failures.push(error);
    }
    for file in files {
        match read_non_test_cleaned(&file) {
            Ok(cleaned) => {
                let tokens = tokenize(&cleaned);
                if contains_path(&tokens, &["crate", "odbc"]) {
                    let rel = file.strip_prefix(&root).unwrap_or(&file);
                    failures.push(format!(
                        "{}: non-test code must not reference crate::odbc",
                        rel.display()
                    ));
                }
            }
            Err(error) => failures.push(error),
        }
    }

    assert!(
        failures.is_empty(),
        "connstr module:\n{}",
        failures.join("\n")
    );
}

#[test]
fn odbc_setup_edges_are_broken() {
    let root = repo_root();
    let mut failures = Vec::new();

    let strings_path = root.join("sdk/src/odbc/ffi/strings.rs");
    match read_non_test_cleaned(&strings_path) {
        Ok(cleaned) => {
            if contains_identifier(&cleaned, "setup_engine") {
                failures.push(
                    "sdk/src/odbc/ffi/strings.rs must not reference setup_engine".to_string(),
                );
            }
            let tokens = tokenize(&cleaned);
            if !contains_path(&tokens, &["crate", "connstr", "quote_value"]) {
                failures.push(
                    "sdk/src/odbc/ffi/strings.rs must use crate::connstr::quote_value".to_string(),
                );
            }
        }
        Err(error) => failures.push(error),
    }

    let setup_glue_path = root.join("sdk/src/odbc/setup_glue.rs");
    let setup_glue_defs = match read_non_test_cleaned(&setup_glue_path) {
        Ok(cleaned) => {
            if cleaned.trim().is_empty() {
                failures.push("sdk/src/odbc/setup_glue.rs must not be empty".to_string());
            }
            collect_definitions(&cleaned)
        }
        Err(error) => {
            failures.push(error);
            BTreeSet::new()
        }
    };
    for name in ["HostConnectionTester", "HostEnumerator", "plan_connect"] {
        if !setup_glue_defs.contains(name) {
            failures.push(format!("sdk/src/odbc/setup_glue.rs must define {name}"));
        }
    }

    let connect_path = root.join("sdk/src/odbc/connect.rs");
    match read_non_test_cleaned(&connect_path) {
        Ok(cleaned) => {
            if contains_identifier(&cleaned, "setup_engine") {
                failures
                    .push("sdk/src/odbc/connect.rs must not reference setup_engine".to_string());
            }
            let (names, glob) = pub_use_from_module_suffix(&cleaned, "setup_glue");
            for name in ["HostConnectionTester", "HostEnumerator"] {
                if !names.contains(name) && !(glob && setup_glue_defs.contains(name)) {
                    failures.push(format!(
                        "sdk/src/odbc/connect.rs must re-export {name} from setup_glue"
                    ));
                }
            }
        }
        Err(error) => failures.push(error),
    }

    let odbc_enumerate_path = root.join("sdk/src/odbc/enumerate.rs");
    if !odbc_enumerate_path.is_file() {
        failures.push("sdk/src/odbc/enumerate.rs must exist".to_string());
    }
    let odbc_mod_path = root.join("sdk/src/odbc/mod.rs");
    match read_normalized(&odbc_mod_path) {
        Ok(text) => {
            if !declares_mod(&text, "enumerate") {
                failures.push("sdk/src/odbc/mod.rs must declare `mod enumerate;`".to_string());
            }
        }
        Err(error) => failures.push(error),
    }
    match read_non_test_cleaned(&odbc_enumerate_path) {
        Ok(cleaned) => {
            if !defines_pub_fn(&cleaned, "enumerate") {
                failures
                    .push("sdk/src/odbc/enumerate.rs must define `pub fn enumerate`".to_string());
            }
        }
        Err(error) => failures.push(error),
    }

    let setup_enumerate_path = root.join("sdk/src/setup_engine/enumerate.rs");
    match read_non_test_cleaned(&setup_enumerate_path) {
        Ok(cleaned) => {
            let tokens = tokenize(&cleaned);
            if contains_path(&tokens, &["crate", "odbc"]) {
                failures.push(
                    "sdk/src/setup_engine/enumerate.rs must not reference crate::odbc".to_string(),
                );
            }
            if defines_pub_fn(&cleaned, "enumerate") {
                failures.push(
                    "sdk/src/setup_engine/enumerate.rs must not define `pub fn enumerate`"
                        .to_string(),
                );
            }
            let defs = collect_definitions(&cleaned);
            for name in [
                "DEFAULT_MAX_ITEMS",
                "DEFAULT_ENUMERATE_TIMEOUT",
                "EnumerateScope",
                "EnumerateLimits",
                "EnumerateOutcome",
            ] {
                if !defs.contains(name) {
                    failures.push(format!(
                        "sdk/src/setup_engine/enumerate.rs must define {name}"
                    ));
                }
            }
        }
        Err(error) => failures.push(error),
    }

    assert!(
        failures.is_empty(),
        "odbc/setup edges:\n{}",
        failures.join("\n")
    );
}

#[test]
fn external_import_paths_are_preserved() {
    let root = repo_root();
    let mut failures = Vec::new();

    let enum_test_path = root.join("test-harness/tests/setup_schema_enumeration.rs");
    match read_use_imports(&enum_test_path) {
        Ok(imports) => {
            let enumerate_from_odbc = imports.iter().any(|import| {
                (path_is(&import.path, &["flex_odbc", "odbc", "enumerate"])
                    && import.name == "enumerate")
                    || (path_is(&import.path, &["flex_odbc", "odbc"]) && import.name == "enumerate")
            });
            if !enumerate_from_odbc {
                failures.push(
                    "test-harness/tests/setup_schema_enumeration.rs must import `enumerate` from flex_odbc::odbc::enumerate"
                        .to_string(),
                );
            }
            for name in [
                "DEFAULT_MAX_ITEMS",
                "EnumerateLimits",
                "EnumerateOutcome",
                "EnumerateScope",
            ] {
                let found = imports.iter().any(|import| {
                    path_is(&import.path, &["flex_odbc", "setup_engine", "enumerate"])
                        && import.name == name
                });
                if !found {
                    failures.push(format!(
                        "test-harness/tests/setup_schema_enumeration.rs must import {name} from flex_odbc::setup_engine::enumerate"
                    ));
                }
            }
            let enumerate_from_setup = imports.iter().any(|import| {
                path_is(&import.path, &["flex_odbc", "setup_engine", "enumerate"])
                    && import.name == "enumerate"
            });
            if enumerate_from_setup {
                failures.push(
                    "test-harness/tests/setup_schema_enumeration.rs must not import `enumerate` from flex_odbc::setup_engine::enumerate"
                        .to_string(),
                );
            }
        }
        Err(error) => failures.push(error),
    }

    let fuzz_path = root.join("fuzz/fuzz_targets/config.rs");
    match read_use_imports(&fuzz_path) {
        Ok(imports) => {
            let has_connection_string = imports.iter().any(|import| {
                path_is(&import.path, &["flex_odbc", "setup_engine", "dsn"])
                    && import.name == "ConnectionString"
            });
            if !has_connection_string {
                failures.push(
                    "fuzz/fuzz_targets/config.rs must import ConnectionString from flex_odbc::setup_engine::dsn"
                        .to_string(),
                );
            }
            let has_schema = imports.iter().any(|import| {
                path_is(&import.path, &["flex_odbc", "setup_engine", "schema"])
                    && import.name == "Schema"
            });
            if !has_schema {
                failures.push(
                    "fuzz/fuzz_targets/config.rs must import Schema from flex_odbc::setup_engine::schema"
                        .to_string(),
                );
            }
        }
        Err(error) => failures.push(error),
    }

    let config_dsn_path = root.join("setup/src/config_dsn.rs");
    match read_use_imports(&config_dsn_path) {
        Ok(imports) => {
            for name in ["HostConnectionTester", "HostEnumerator"] {
                let found = imports.iter().any(|import| {
                    path_is(&import.path, &["flex_odbc", "odbc", "connect"]) && import.name == name
                });
                if !found {
                    failures.push(format!(
                        "setup/src/config_dsn.rs must import {name} from flex_odbc::odbc::connect"
                    ));
                }
            }
        }
        Err(error) => failures.push(error),
    }

    assert!(
        failures.is_empty(),
        "external import paths:\n{}",
        failures.join("\n")
    );
}

#[test]
fn auth_module_is_split_by_responsibility() {
    let root = repo_root();
    let auth_root = root.join("sdk/src/odbc/auth.rs");
    let auth_dir = root.join("sdk/src/odbc/auth");
    let mut failures = Vec::new();

    match read_normalized(&auth_root) {
        Ok(text) => {
            let line_count = text.lines().count();
            if line_count >= AUTH_ROOT_MAX_LINES {
                failures.push(format!(
                    "sdk/src/odbc/auth.rs has {line_count} lines, expected fewer than {AUTH_ROOT_MAX_LINES}"
                ));
            }
            for submodule in AUTH_SUBMODULES {
                if !declares_mod(&text, submodule) {
                    failures.push(format!(
                        "sdk/src/odbc/auth.rs must declare `mod {submodule};`"
                    ));
                }
            }
        }
        Err(error) => failures.push(error),
    }

    for submodule in AUTH_SUBMODULES {
        let path = auth_dir.join(format!("{submodule}.rs"));
        if !path.is_file() {
            failures.push(format!("sdk/src/odbc/auth/{submodule}.rs must exist"));
        }
    }
    assert_submodules_non_empty(
        &auth_dir,
        &AUTH_SUBMODULES,
        "sdk/src/odbc/auth",
        &mut failures,
    );

    assert_reexports_in_dir(
        &auth_root,
        &auth_dir,
        AUTH_REEXPORTS,
        &AUTH_SUBMODULES,
        "sdk/src/odbc/auth.rs",
        &mut failures,
    );

    let echo_path = auth_dir.join("echo.rs");
    match read_non_test_cleaned(&echo_path) {
        Ok(cleaned) => {
            if !contains_identifier(&cleaned, "ConnectionString") {
                failures
                    .push("sdk/src/odbc/auth/echo.rs must reference ConnectionString".to_string());
            }
        }
        Err(error) => failures.push(error),
    }

    let mut auth_files = vec![auth_root.clone()];
    if let Err(error) = collect_rs_files_recursive(&auth_dir, &mut auth_files) {
        failures.push(error);
    }
    for file in auth_files {
        match read_non_test_cleaned(&file) {
            Ok(cleaned) => {
                if contains_identifier(&cleaned, "setup_engine") {
                    let rel = file.strip_prefix(&root).unwrap_or(&file);
                    failures.push(format!(
                        "{}: non-test code must not reference setup_engine",
                        rel.display()
                    ));
                }
            }
            Err(error) => failures.push(error),
        }
    }

    assert!(failures.is_empty(), "auth split:\n{}", failures.join("\n"));
}

#[test]
fn duplicate_connection_string_scanner_is_removed() {
    let root = repo_root();
    let odbc_dir = root.join("sdk/src/odbc");
    let mut failures = Vec::new();
    let mut files = Vec::new();
    if let Err(error) = collect_rs_files_recursive(&odbc_dir, &mut files) {
        failures.push(error);
    }
    let banned = [
        "Segment",
        "scan_segment",
        "connection_string_value",
        "connection_string_has_key",
    ];
    for file in files {
        match read_non_test_cleaned(&file) {
            Ok(cleaned) => {
                for name in banned {
                    if contains_identifier(&cleaned, name) {
                        let rel = file.strip_prefix(&root).unwrap_or(&file);
                        failures.push(format!(
                            "{}: non-test code must not contain `{name}`",
                            rel.display()
                        ));
                    }
                }
            }
            Err(error) => failures.push(error),
        }
    }
    assert!(
        failures.is_empty(),
        "duplicate connection-string scanner:\n{}",
        failures.join("\n")
    );
}

#[test]
fn platform_module_is_split_by_responsibility() {
    let root = repo_root();
    let platform_root = root.join("sdk/src/platform.rs");
    let platform_dir = root.join("sdk/src/platform");
    let mut failures = Vec::new();

    if !platform_root.is_file() {
        failures.push("sdk/src/platform.rs must exist".to_string());
    }

    match read_normalized(&platform_root) {
        Ok(text) => {
            if !declares_mod(&text, "imp") {
                failures.push("sdk/src/platform.rs must declare `mod imp;`".to_string());
            }
            let comment_stripped = strip_rust_comments_only(&text);
            let compact: String = comment_stripped
                .chars()
                .filter(|ch| !ch.is_whitespace())
                .collect();
            if !compact.contains("#[cfg_attr(windows,path=\"platform/windows.rs\")]") {
                failures.push(
                    "sdk/src/platform.rs must declare `#[cfg_attr(windows, path = \"platform/windows.rs\")]`"
                        .to_string(),
                );
            }
            if !compact.contains("#[cfg_attr(not(windows),path=\"platform/fallback.rs\")]") {
                failures.push(
                    "sdk/src/platform.rs must declare `#[cfg_attr(not(windows), path = \"platform/fallback.rs\")]`"
                        .to_string(),
                );
            }
        }
        Err(error) => failures.push(error),
    }

    match read_non_test_cleaned(&platform_root) {
        Ok(cleaned) => {
            if contains_identifier(&cleaned, "windows_sys") {
                failures.push(
                    "sdk/src/platform.rs non-test code must not reference windows_sys".to_string(),
                );
            }
            let compact: String = cleaned.chars().filter(|ch| !ch.is_whitespace()).collect();
            if compact.contains("cfg(not(windows))") {
                failures.push(
                    "sdk/src/platform.rs non-test code must not contain a cfg(not(windows)) block"
                        .to_string(),
                );
            }
        }
        Err(error) => failures.push(error),
    }

    for file in [
        "windows.rs",
        "fallback.rs",
        "token_store.rs",
        "registry.rs",
        "winhttp.rs",
        "security.rs",
    ] {
        let path = platform_dir.join(file);
        if !path.is_file() {
            failures.push(format!("sdk/src/platform/{file} must exist"));
        }
    }
    assert_submodules_non_empty(
        &platform_dir,
        &["windows", "fallback", "token_store", "registry"],
        "sdk/src/platform",
        &mut failures,
    );

    match read_non_test_cleaned(&platform_dir.join("windows.rs")) {
        Ok(cleaned) => {
            for name in [
                "windows_sys",
                "split_command_line",
                "decode_ansi",
                "Job",
                "spawn_child",
                "open_browser",
                "device_prompt",
            ] {
                if !contains_identifier(&cleaned, name) {
                    failures.push(format!("sdk/src/platform/windows.rs must contain {name}"));
                }
            }
        }
        Err(error) => failures.push(error),
    }

    match read_non_test_cleaned(&platform_dir.join("fallback.rs")) {
        Ok(cleaned) => {
            for name in ["split_command_line", "decode_ansi", "open_browser"] {
                if !contains_identifier(&cleaned, name) {
                    failures.push(format!("sdk/src/platform/fallback.rs must contain {name}"));
                }
            }
        }
        Err(error) => failures.push(error),
    }

    match read_non_test_cleaned(&platform_dir.join("token_store.rs")) {
        Ok(cleaned) => {
            if !contains_identifier(&cleaned, "DpapiTokenStore") {
                failures.push(
                    "sdk/src/platform/token_store.rs must contain DpapiTokenStore".to_string(),
                );
            }
        }
        Err(error) => failures.push(error),
    }

    match read_non_test_cleaned(&platform_dir.join("registry.rs")) {
        Ok(cleaned) => {
            for name in ["Root", "Key", "open", "read_string"] {
                if !contains_identifier(&cleaned, name) {
                    failures.push(format!("sdk/src/platform/registry.rs must contain {name}"));
                }
            }
        }
        Err(error) => failures.push(error),
    }

    for doc in ["CLAUDE.md", "docs/adr/0005-dsn-setup-dialog.md"] {
        match read_normalized(&root.join(doc)) {
            Ok(text) => {
                if !text.contains("sdk/src/platform.rs") {
                    failures.push(format!("{doc} must still contain `sdk/src/platform.rs`"));
                }
            }
            Err(error) => failures.push(error),
        }
    }

    assert!(
        failures.is_empty(),
        "platform split:\n{}",
        failures.join("\n")
    );
}
