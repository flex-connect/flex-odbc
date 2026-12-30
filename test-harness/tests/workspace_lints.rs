//! Red contract tests for the workspace lint guardrails spec
//! (`docs/test-specs/phase-11/workspace-lint-guardrails.md`).
//!
//! These read the repository manifests, `clippy.toml`, and the server crate
//! root directly. They fail on the pre-implementation tree and pass once the
//! coder adds the workspace lints, the member inheritance, the server crate
//! attributes, and the test allowances.

#![allow(clippy::too_many_lines)]

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

const WORKSPACE_CLIPPY_LINTS: [&str; 11] = [
    "unwrap_used",
    "expect_used",
    "panic",
    "todo",
    "dbg_macro",
    "mem_forget",
    "redundant_clone",
    "needless_pass_by_value",
    "large_futures",
    "let_underscore_must_use",
    "let_underscore_future",
];

/// On Rust 1.100.1 these are Clippy lints; the bare rustc names are deprecated
/// and have no effect, so they must not appear in `[workspace.lints.rust]`.
const DEPRECATED_RUST_LINTS: [&str; 2] = ["let_underscore_must_use", "let_underscore_future"];

const SERVER_CRATE_LINTS: [&str; 3] = [
    "missing_docs",
    "clippy::fn_params_excessive_bools",
    "clippy::wildcard_enum_match_arm",
];

const INHERITING_MANIFESTS: [&str; 6] = [
    "crates/flex-odbc-server/Cargo.toml",
    "crates/flex-odbc-test-support/Cargo.toml",
    "samples/rust-sample/Cargo.toml",
    "sdk/abi-tests/Cargo.toml",
    "test-harness/Cargo.toml",
    "tools/client-simulator/Cargo.toml",
];

/// Standalone crates each declare their own `[workspace]`, so they cannot use
/// `[lints] workspace = true` and must mirror the root tables directly.
const STANDALONE_MANIFESTS: [&str; 3] = [
    "fuzz/Cargo.toml",
    "installer/custom-action/Cargo.toml",
    "tools/dm-proxy/Cargo.toml",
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

/// Strip a `#` comment that is outside a double-quoted string.
fn strip_comment(line: &str) -> &str {
    let mut in_string = false;
    let mut escaped = false;
    for (index, ch) in line.char_indices() {
        if in_string {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_string = false;
            }
        } else if ch == '"' {
            in_string = true;
        } else if ch == '#' {
            return &line[..index];
        }
    }
    line
}

/// Parse the `key = value` subset of TOML used by Cargo manifests and
/// `clippy.toml` into `section -> key -> raw value`. Top-level keys live under
/// the empty section name.
fn parse_sections(text: &str) -> BTreeMap<String, BTreeMap<String, String>> {
    let mut sections: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();
    let mut current = String::new();
    for raw_line in text.lines() {
        let line = strip_comment(raw_line).trim();
        if line.is_empty() {
            continue;
        }
        if let Some(rest) = line.strip_prefix('[')
            && let Some(name) = rest.strip_suffix(']')
        {
            current = name.trim().to_string();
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

fn unquote(value: &str) -> &str {
    value
        .strip_prefix('"')
        .and_then(|rest| rest.strip_suffix('"'))
        .unwrap_or(value)
}

fn assert_lint(
    sections: &BTreeMap<String, BTreeMap<String, String>>,
    section_name: &str,
    lint: &str,
    expected: &str,
) -> Result<(), String> {
    let table = sections
        .get(section_name)
        .ok_or_else(|| format!("missing [{section_name}] section"))?;
    match table.get(lint) {
        Some(value) if unquote(value) == expected => Ok(()),
        Some(value) => Err(format!(
            "[{section_name}] {lint} = {value}, expected \"{expected}\""
        )),
        None => Err(format!(
            "[{section_name}] is missing {lint} = \"{expected}\""
        )),
    }
}

fn assert_workspace_lints(
    sections: &BTreeMap<String, BTreeMap<String, String>>,
    clippy_section: &str,
    rust_section: &str,
    failures: &mut Vec<String>,
) {
    for lint in WORKSPACE_CLIPPY_LINTS {
        if let Err(error) = assert_lint(sections, clippy_section, lint, "warn") {
            failures.push(error);
        }
    }
    if let Err(error) = assert_lint(
        sections,
        clippy_section,
        "undocumented_unsafe_blocks",
        "deny",
    ) {
        failures.push(error);
    }
    if let Err(error) = assert_lint(sections, rust_section, "unsafe_op_in_unsafe_fn", "deny") {
        failures.push(error);
    }
    for lint in DEPRECATED_RUST_LINTS {
        if sections
            .get(rust_section)
            .is_some_and(|table| table.contains_key(lint))
        {
            failures.push(format!(
                "[{rust_section}] must not contain {lint}; on Rust 1.100.1 it is a Clippy lint and the bare rustc name is deprecated and has no effect"
            ));
        }
    }
}

/// Replace Rust comments and string-literal contents with spaces, preserving
/// newlines, so crate-level attribute scanning ignores them.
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
        if bytes[index] == b'"' {
            out.push(' ');
            index += 1;
            while index < bytes.len() {
                if bytes[index] == b'\\' {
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

/// Collect the lint names declared by crate-level `#![warn(...)]` attributes,
/// ignoring comments and string literals. Handles one attribute per line and
/// comma-separated lists, including attributes split across lines.
fn crate_level_warn_lints(source: &str) -> Vec<String> {
    let cleaned = strip_rust_comments_and_strings(source);
    let bytes = cleaned.as_bytes();
    let mut lints = Vec::new();
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'#' && index + 1 < bytes.len() && bytes[index + 1] == b'!' {
            let mut cursor = index + 2;
            while cursor < bytes.len() && bytes[cursor].is_ascii_whitespace() {
                cursor += 1;
            }
            if cursor < bytes.len() && bytes[cursor] == b'[' {
                cursor += 1;
                while cursor < bytes.len() && bytes[cursor].is_ascii_whitespace() {
                    cursor += 1;
                }
                let name_start = cursor;
                while cursor < bytes.len()
                    && (bytes[cursor].is_ascii_alphanumeric() || bytes[cursor] == b'_')
                {
                    cursor += 1;
                }
                if &cleaned[name_start..cursor] == "warn" {
                    while cursor < bytes.len() && bytes[cursor].is_ascii_whitespace() {
                        cursor += 1;
                    }
                    if cursor < bytes.len() && bytes[cursor] == b'(' {
                        cursor += 1;
                        let content_start = cursor;
                        let mut depth = 1usize;
                        while cursor < bytes.len() && depth > 0 {
                            match bytes[cursor] {
                                b'(' => depth += 1,
                                b')' => depth -= 1,
                                _ => {}
                            }
                            if depth > 0 {
                                cursor += 1;
                            }
                        }
                        let content_end = cursor;
                        if cursor < bytes.len() {
                            cursor += 1;
                        }
                        for lint in cleaned[content_start..content_end].split(',') {
                            let lint = lint.trim();
                            if !lint.is_empty() {
                                lints.push(lint.to_string());
                            }
                        }
                        index = cursor;
                        continue;
                    }
                }
            }
        }
        index += 1;
    }
    lints
}

#[test]
fn member_manifests_inherit_workspace_lints() {
    let root = repo_root();
    let mut failures = Vec::new();
    for manifest in INHERITING_MANIFESTS {
        let path = root.join(manifest);
        let text = match read_normalized(&path) {
            Ok(text) => text,
            Err(error) => {
                failures.push(error);
                continue;
            }
        };
        let sections = parse_sections(&text);
        match sections
            .get("lints")
            .and_then(|lints| lints.get("workspace"))
        {
            Some(value) if value == "true" => {}
            Some(value) => failures.push(format!(
                "{manifest}: [lints] workspace = {value}, expected true"
            )),
            None => failures.push(format!("{manifest}: missing [lints] workspace = true")),
        }
    }
    assert!(
        failures.is_empty(),
        "member manifest lint inheritance:\n{}",
        failures.join("\n")
    );
}

#[test]
fn root_manifest_declares_workspace_lints() {
    let root = repo_root();
    let path = root.join("Cargo.toml");
    let text = read_normalized(&path).expect("read root Cargo.toml");
    let sections = parse_sections(&text);
    let mut failures = Vec::new();
    assert_workspace_lints(
        &sections,
        "workspace.lints.clippy",
        "workspace.lints.rust",
        &mut failures,
    );
    assert!(
        failures.is_empty(),
        "root Cargo.toml workspace lints:\n{}",
        failures.join("\n")
    );
}

#[test]
fn clippy_toml_allows_test_panics() {
    let root = repo_root();
    let path = root.join("clippy.toml");
    let text = read_normalized(&path).expect("read clippy.toml");
    let sections = parse_sections(&text);
    let top = sections.get("").expect("clippy.toml has top-level keys");
    let mut failures = Vec::new();
    for key in [
        "allow-unwrap-in-tests",
        "allow-expect-in-tests",
        "allow-panic-in-tests",
    ] {
        match top.get(key) {
            Some(value) if value == "true" => {}
            Some(value) => failures.push(format!("clippy.toml {key} = {value}, expected true")),
            None => failures.push(format!("clippy.toml is missing {key} = true")),
        }
    }
    assert!(
        failures.is_empty(),
        "clippy.toml test allowances:\n{}",
        failures.join("\n")
    );
}

#[test]
fn server_manifest_declares_workspace_and_server_lints() {
    let root = repo_root();
    let manifest_path = root.join("crates/flex-odbc-server/Cargo.toml");
    let manifest = read_normalized(&manifest_path).expect("read server Cargo.toml");
    let sections = parse_sections(&manifest);
    let mut failures = Vec::new();

    match sections
        .get("lints")
        .and_then(|lints| lints.get("workspace"))
    {
        Some(value) if value == "true" => {}
        Some(value) => failures.push(format!(
            "crates/flex-odbc-server/Cargo.toml: [lints] workspace = {value}, expected true"
        )),
        None => failures.push(
            "crates/flex-odbc-server/Cargo.toml: missing [lints] workspace = true".to_string(),
        ),
    }
    for section_name in ["lints.rust", "lints.clippy"] {
        if sections.contains_key(section_name) {
            failures.push(format!(
                "crates/flex-odbc-server/Cargo.toml: [{section_name}] must not be declared; Cargo rejects combining it with [lints] workspace = true"
            ));
        }
    }

    let lib_path = root.join("crates/flex-odbc-server/src/lib.rs");
    let lib = read_normalized(&lib_path).expect("read server src/lib.rs");
    let declared = crate_level_warn_lints(&lib);
    for lint in SERVER_CRATE_LINTS {
        if !declared.iter().any(|candidate| candidate.as_str() == lint) {
            failures.push(format!(
                "crates/flex-odbc-server/src/lib.rs: missing crate-level #![warn({lint})]"
            ));
        }
    }

    assert!(
        failures.is_empty(),
        "server crate lint contract:\n{}",
        failures.join("\n")
    );
}

#[test]
fn standalone_manifests_mirror_workspace_lints() {
    let root = repo_root();
    let root_text = read_normalized(&root.join("Cargo.toml")).expect("read root Cargo.toml");
    let root_sections = parse_sections(&root_text);
    let mut failures = Vec::new();

    let mut expected: Vec<(&str, &str, BTreeMap<String, String>)> = Vec::new();
    for (target, source) in [
        ("lints.rust", "workspace.lints.rust"),
        ("lints.clippy", "workspace.lints.clippy"),
    ] {
        match root_sections.get(source) {
            Some(table) if !table.is_empty() => expected.push((target, source, table.clone())),
            Some(_) => failures.push(format!("root Cargo.toml [{source}] must not be empty")),
            None => failures.push(format!("root Cargo.toml is missing [{source}]")),
        }
    }

    for manifest in STANDALONE_MANIFESTS {
        let path = root.join(manifest);
        let text = match read_normalized(&path) {
            Ok(text) => text,
            Err(error) => {
                failures.push(error);
                continue;
            }
        };
        let sections = parse_sections(&text);
        for (target, source, table) in &expected {
            let Some(actual) = sections.get(*target) else {
                failures.push(format!("{manifest}: missing [{target}] table"));
                continue;
            };
            for (key, expected_value) in table {
                match actual.get(key) {
                    None => failures.push(format!(
                        "{manifest}: [{target}] is missing {key} = {expected_value}"
                    )),
                    Some(actual_value) if unquote(actual_value) == unquote(expected_value) => {}
                    Some(actual_value) => failures.push(format!(
                        "{manifest}: [{target}] {key} = {actual_value}, expected {expected_value}"
                    )),
                }
            }
            for key in actual.keys() {
                if !table.contains_key(key) {
                    failures.push(format!(
                        "{manifest}: [{target}] has extra {key} not present in root [{source}]"
                    ));
                }
            }
        }
    }

    assert!(
        failures.is_empty(),
        "standalone manifest lint mirror:\n{}",
        failures.join("\n")
    );
}
