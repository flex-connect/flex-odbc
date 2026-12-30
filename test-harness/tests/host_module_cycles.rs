//! Structural contract tests for the host module-cycle spec
//! (`docs/test-specs/phase-0/refactor-f30-host-module-cycles.md`).
//!
//! These read `sdk/src/**/*.rs` directly, strip Rust comments, string-literal
//! contents, and `#[cfg(test)]` items (plus files declared only under
//! `#[cfg(test)]`), and inspect the production `crate::<module>` references
//! among the seven owning modules and the five neutral modules. They fail on
//! the pre-refactor tree (`platform -> oauth` and `oauth -> setup_engine`) and
//! pass for any acyclic arrangement; the new neutral module names and file
//! layout are not pinned.

#![allow(clippy::panic)]
#![allow(clippy::too_many_lines)]

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

const HOST_MODULES: [&str; 7] = [
    "config",
    "launcher",
    "oauth",
    "odbc",
    "platform",
    "setup_engine",
    "trace",
];

const NEUTRAL_MODULES: [&str; 5] = [
    "auth_error",
    "connstr",
    "odbc_info",
    "odbc_types",
    "sql_dialect",
];

/// Edges that must be absent from production code: the two edges this task
/// removes plus the edges already broken at base.
const REMOVED_EDGES: [(&str, &str); 8] = [
    ("platform", "oauth"),
    ("oauth", "setup_engine"),
    ("oauth", "odbc"),
    ("config", "odbc"),
    ("trace", "odbc"),
    ("setup_engine", "odbc"),
    ("launcher", "odbc"),
    ("config", "setup_engine"),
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

/// Collect every crate-root module name referenced by `crate::<name>` or
/// `crate::{<name>, ...}` in the token stream.
fn crate_root_references(tokens: &[String]) -> BTreeSet<String> {
    let mut references = BTreeSet::new();
    let mut index = 0;
    while index + 2 < tokens.len() {
        if tokens[index] != "crate" || tokens[index + 1] != ":" || tokens[index + 2] != ":" {
            index += 1;
            continue;
        }
        let next = index + 3;
        if next >= tokens.len() {
            break;
        }
        if tokens[next] == "{" {
            let mut depth = 0usize;
            let mut at = next;
            let mut expect_segment = true;
            while at < tokens.len() {
                match tokens[at].as_str() {
                    "{" => {
                        depth += 1;
                        if depth == 1 {
                            expect_segment = true;
                        }
                    }
                    "}" => {
                        depth = depth.saturating_sub(1);
                        if depth == 0 {
                            break;
                        }
                    }
                    "," if depth == 1 => expect_segment = true,
                    token if depth == 1 && expect_segment && is_ident_start_byte(token) => {
                        references.insert(token.to_string());
                        expect_segment = false;
                    }
                    _ => {
                        if depth == 1 && expect_segment {
                            expect_segment = false;
                        }
                    }
                }
                at += 1;
            }
            index = at + 1;
            continue;
        }
        if is_ident_start_byte(&tokens[next]) {
            references.insert(tokens[next].clone());
        }
        index = next;
    }
    references
}

fn is_ident_start_byte(token: &str) -> bool {
    token
        .as_bytes()
        .first()
        .is_some_and(|&byte| is_ident_start(byte))
}

fn skip_visibility(text: &str, mut index: usize) -> usize {
    let bytes = text.as_bytes();
    index = skip_ws(bytes, index);
    if !starts_with_ident(text, index, "pub") {
        return index;
    }
    index += 3;
    let after_pub = index;
    index = skip_ws(bytes, index);
    if bytes.get(index) != Some(&b'(') {
        return after_pub;
    }
    let mut depth = 0usize;
    while index < bytes.len() {
        if bytes[index] == b'(' {
            depth += 1;
        } else if bytes[index] == b')' {
            depth -= 1;
            if depth == 0 {
                return index + 1;
            }
        }
        index += 1;
    }
    index
}

/// External module files declared under `#[cfg(test)] mod <name>;`.
fn cfg_test_external_mod_names(cleaned: &str) -> Vec<String> {
    let bytes = cleaned.as_bytes();
    let mut names = Vec::new();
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
            let item = skip_visibility(cleaned, cursor);
            let item = skip_ws(bytes, item);
            if starts_with_ident(cleaned, item, "mod") {
                let after_mod = skip_ws(bytes, item + 3);
                if after_mod < bytes.len() && is_ident_start(bytes[after_mod]) {
                    let mut end = after_mod;
                    while end < bytes.len() && is_ident_char(bytes[end]) {
                        end += 1;
                    }
                    let tail = skip_ws(bytes, end);
                    if bytes.get(tail) == Some(&b';') {
                        names.push(cleaned[after_mod..end].to_string());
                    }
                }
            }
            index = attr_end;
            continue;
        }
        let ch = cleaned[index..].chars().next().unwrap_or('\0');
        index += ch.len_utf8();
    }
    names
}

fn module_base_dir(rel: &Path) -> PathBuf {
    let parent = rel.parent().unwrap_or(Path::new("")).to_path_buf();
    let file_name = rel.file_name().and_then(|name| name.to_str()).unwrap_or("");
    if matches!(file_name, "mod.rs" | "lib.rs" | "main.rs") {
        parent
    } else {
        let stem = rel.file_stem().and_then(|stem| stem.to_str()).unwrap_or("");
        parent.join(stem)
    }
}

fn module_child_files(base: &Path, name: &str, files: &BTreeSet<PathBuf>) -> Vec<PathBuf> {
    let mut children = Vec::new();
    let file = base.join(format!("{name}.rs"));
    if files.contains(&file) {
        children.push(file);
    }
    let dir = base.join(name);
    if files.contains(&dir.join("mod.rs")) {
        for candidate in files {
            if candidate.starts_with(&dir) && !children.contains(candidate) {
                children.push(candidate.clone());
            }
        }
    }
    children
}

fn cfg_test_files(files: &BTreeSet<PathBuf>, src_root: &Path) -> Result<BTreeSet<PathBuf>, String> {
    let mut test_files: BTreeSet<PathBuf> = BTreeSet::new();
    loop {
        let mut added = false;
        let parents: Vec<PathBuf> = files
            .iter()
            .filter(|rel| !test_files.contains(*rel))
            .cloned()
            .collect();
        for rel in parents {
            let cleaned = strip_rust_comments_and_strings(&read_normalized(&src_root.join(&rel))?);
            let base = module_base_dir(&rel);
            for name in cfg_test_external_mod_names(&cleaned) {
                for child in module_child_files(&base, &name, files) {
                    if test_files.insert(child) {
                        added = true;
                    }
                }
            }
        }
        if !added {
            return Ok(test_files);
        }
    }
}

fn owner_of(rel: &Path) -> String {
    let mut components = rel.components();
    let first = components
        .next()
        .and_then(|component| component.as_os_str().to_str())
        .unwrap_or("")
        .to_string();
    if components.next().is_some() {
        first
    } else {
        rel.file_stem()
            .and_then(|stem| stem.to_str())
            .unwrap_or("")
            .to_string()
    }
}

struct ProductionSource {
    rel: PathBuf,
    owner: String,
    references: BTreeSet<String>,
}

fn load_production_sources(root: &Path) -> Result<Vec<ProductionSource>, String> {
    let src_root = root.join("sdk/src");
    let mut absolute_files = Vec::new();
    collect_rs_files_recursive(&src_root, &mut absolute_files)?;
    let mut relative_files = BTreeSet::new();
    let mut absolute_by_rel = BTreeMap::new();
    for file in absolute_files {
        if let Ok(rel) = file.strip_prefix(&src_root) {
            let rel = rel.to_path_buf();
            relative_files.insert(rel.clone());
            absolute_by_rel.insert(rel, file);
        }
    }
    let test_files = cfg_test_files(&relative_files, &src_root)?;
    let mut sources = Vec::new();
    for (rel, absolute) in &absolute_by_rel {
        if test_files.contains(rel) {
            continue;
        }
        let cleaned = read_non_test_cleaned(absolute)?;
        let references = crate_root_references(&tokenize(&cleaned));
        sources.push(ProductionSource {
            rel: rel.clone(),
            owner: owner_of(rel),
            references,
        });
    }
    Ok(sources)
}

fn module_edges(sources: &[ProductionSource]) -> BTreeMap<String, BTreeSet<String>> {
    let known: BTreeSet<&str> = HOST_MODULES.into_iter().collect();
    let mut edges: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for module in HOST_MODULES {
        edges.entry(module.to_string()).or_default();
    }
    for source in sources {
        if !known.contains(source.owner.as_str()) {
            continue;
        }
        for target in &source.references {
            if known.contains(target.as_str()) && target != &source.owner {
                edges
                    .entry(source.owner.clone())
                    .or_default()
                    .insert(target.clone());
            }
        }
    }
    edges
}

fn find_cycle(edges: &BTreeMap<String, BTreeSet<String>>) -> Option<Vec<String>> {
    fn visit(
        node: &str,
        edges: &BTreeMap<String, BTreeSet<String>>,
        state: &mut BTreeMap<String, u8>,
        stack: &mut Vec<String>,
    ) -> Option<Vec<String>> {
        state.insert(node.to_string(), 1);
        stack.push(node.to_string());
        if let Some(neighbors) = edges.get(node) {
            for next in neighbors {
                match state.get(next).copied().unwrap_or(0) {
                    1 => {
                        let start = stack.iter().position(|item| item == next).unwrap_or(0);
                        let mut cycle = stack[start..].to_vec();
                        cycle.push(next.clone());
                        return Some(cycle);
                    }
                    0 => {
                        if let Some(cycle) = visit(next, edges, state, stack) {
                            return Some(cycle);
                        }
                    }
                    _ => {}
                }
            }
        }
        stack.pop();
        state.insert(node.to_string(), 2);
        None
    }

    let mut state = BTreeMap::new();
    let mut stack = Vec::new();
    for node in edges.keys() {
        if state.get(node).copied().unwrap_or(0) == 0
            && let Some(cycle) = visit(node, edges, &mut state, &mut stack)
        {
            return Some(cycle);
        }
    }
    None
}

fn describe_edges(edges: &BTreeMap<String, BTreeSet<String>>) -> String {
    edges
        .iter()
        .map(|(from, targets)| {
            let targets: Vec<&str> = targets.iter().map(String::as_str).collect();
            format!("{from} -> [{}]", targets.join(", "))
        })
        .collect::<Vec<_>>()
        .join("; ")
}

#[test]
fn host_module_production_graph_is_acyclic() {
    let root = repo_root();
    let sources = match load_production_sources(&root) {
        Ok(sources) => sources,
        Err(error) => panic!("{error}"),
    };
    let mut failures = Vec::new();
    for module in HOST_MODULES {
        if !sources.iter().any(|source| source.owner == module) {
            failures.push(format!(
                "no production source files found for host module {module}"
            ));
        }
    }
    let edges = module_edges(&sources);
    if let Some(cycle) = find_cycle(&edges) {
        failures.push(format!(
            "production module dependency cycle: {}\nproduction edges: {}",
            cycle.join(" -> "),
            describe_edges(&edges)
        ));
    }
    assert!(
        failures.is_empty(),
        "host module graph:\n{}",
        failures.join("\n")
    );
}

#[test]
fn removed_module_cycle_edges_stay_absent() {
    let root = repo_root();
    let sources = match load_production_sources(&root) {
        Ok(sources) => sources,
        Err(error) => panic!("{error}"),
    };
    let mut failures = Vec::new();
    for (source_module, target_module) in REMOVED_EDGES {
        for source in &sources {
            if source.owner != source_module {
                continue;
            }
            if source.references.contains(target_module) {
                failures.push(format!(
                    "sdk/src/{}: {source_module} production code must not reference crate::{target_module}",
                    source.rel.display()
                ));
            }
        }
    }
    assert!(
        failures.is_empty(),
        "removed module edges:\n{}",
        failures.join("\n")
    );
}

#[test]
fn neutral_modules_do_not_reference_host_modules() {
    let root = repo_root();
    let sources = match load_production_sources(&root) {
        Ok(sources) => sources,
        Err(error) => panic!("{error}"),
    };
    let host: BTreeSet<&str> = HOST_MODULES.into_iter().collect();
    let mut failures = Vec::new();
    for module in NEUTRAL_MODULES {
        let module_sources: Vec<&ProductionSource> = sources
            .iter()
            .filter(|source| source.owner == module)
            .collect();
        if module_sources.is_empty() {
            failures.push(format!(
                "no production source files found for neutral module {module}"
            ));
            continue;
        }
        for source in module_sources {
            for target in &source.references {
                if host.contains(target.as_str()) {
                    failures.push(format!(
                        "sdk/src/{}: neutral module {module} production code must not reference crate::{target}",
                        source.rel.display()
                    ));
                }
            }
        }
    }
    assert!(
        failures.is_empty(),
        "neutral module references:\n{}",
        failures.join("\n")
    );
}
