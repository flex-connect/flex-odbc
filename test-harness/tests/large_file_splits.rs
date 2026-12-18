//! Red contract tests for the large-file-splits spec
//! (`docs/test-specs/phase-11/large-file-splits.md`).
//!
//! These read the repository tree directly. They fail on the pre-split tree and
//! pass once the coder splits the ABI tests, the mock sidecar,
//! `convert/parameter`, and `descriptor` into the required layout.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

const STATEMENT_TEST_COUNT: usize = 68;
const CATALOG_TEST_COUNT: usize = 21;

const PARAMETER_PUBLIC_ITEMS: [&str; 14] = [
    "is_character_sql_type",
    "is_binary_sql_type",
    "ParameterValues",
    "apply_wide_decimal",
    "is_output_capable",
    "MAX_PARAMETER_BYTES",
    "bound_column_value",
    "parameter_values",
    "parameter_values_with_capabilities",
    "data_at_execution_numbers",
    "validate_parameter_values",
    "parameter_values_with_data_at_execution",
    "write_output_parameters",
    "current_date",
];

const PARAMETER_SUBMODULES: [&str; 4] = ["character", "numeric", "binary", "interval"];

const DESCRIPTOR_PUBLIC_ITEMS: [&str; 16] = [
    "MAX_IDENTIFIER_LEN",
    "NUMERIC_SOURCE_PRECISION_DEFAULT",
    "DescriptorKind",
    "RecordOverrides",
    "DescriptorRecord",
    "column_nullability",
    "ColumnBinding",
    "ParameterBinding",
    "Descriptor",
    "HeaderSnapshot",
    "DescriptorFieldValueKind",
    "DescriptorFieldValue",
    "DescriptorSetError",
    "set_field_value_kind",
    "is_header_field",
    "ParameterMetadata",
];

const DESCRIPTOR_SUBMODULES: [&str; 3] = ["record", "field", "binding"];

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

/// Replace Rust comments and string-literal contents with spaces, preserving
/// newlines, so attribute and `use` scanning ignores them.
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

fn count_test_attributes(source: &str) -> usize {
    strip_rust_comments_and_strings(source)
        .matches("#[test]")
        .count()
}

fn declares_mod_common(source: &str) -> bool {
    let cleaned = strip_rust_comments_and_strings(source);
    let bytes = cleaned.as_bytes();
    let mut index = 0;
    while index < bytes.len() {
        if is_ident_start(bytes[index]) {
            let start = index;
            while index < bytes.len() && is_ident_char(bytes[index]) {
                index += 1;
            }
            if &cleaned[start..index] == "mod" {
                let mut cursor = index;
                while cursor < bytes.len() && bytes[cursor].is_ascii_whitespace() {
                    cursor += 1;
                }
                let name_start = cursor;
                while cursor < bytes.len() && is_ident_char(bytes[cursor]) {
                    cursor += 1;
                }
                if &cleaned[name_start..cursor] == "common" {
                    while cursor < bytes.len() && bytes[cursor].is_ascii_whitespace() {
                        cursor += 1;
                    }
                    if cursor < bytes.len() && bytes[cursor] == b';' {
                        return true;
                    }
                }
            }
        } else {
            index += 1;
        }
    }
    false
}

fn collect_rs_files(dir: &Path, prefix: &str) -> Result<Vec<PathBuf>, String> {
    let entries =
        std::fs::read_dir(dir).map_err(|error| format!("read {}: {error}", dir.display()))?;
    let mut files = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|error| format!("read {}: {error}", dir.display()))?;
        let path = entry.path();
        let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        if path.is_file() && name.starts_with(prefix) && name.ends_with(".rs") {
            files.push(path);
        }
    }
    files.sort();
    Ok(files)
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

/// Collect the names imported by `pub`-visibility `use` statements and the
/// module names of any glob re-exports (`pub use module::*;`).
fn collect_pub_use_names(source: &str) -> (BTreeSet<String>, BTreeSet<String>) {
    let cleaned = strip_rust_comments_and_strings(source);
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

/// Tokenize cleaned Rust source into identifiers and single-character
/// punctuation tokens.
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

/// Collect the names of items defined directly in `source` with `pub`
/// visibility (`pub`, `pub(crate)`, `pub(super)`, `pub(in ...)`) as a
/// `struct`, `enum`, `fn`, `unsafe fn`, `const`, `static`, `type`, or `trait`.
fn collect_pub_definitions(source: &str) -> BTreeSet<String> {
    let cleaned = strip_rust_comments_and_strings(source);
    let tokens = tokenize(&cleaned);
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

/// Strip a `#` comment that is outside a double-quoted string.
fn strip_toml_comment(line: &str) -> &str {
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

fn unquote(value: &str) -> &str {
    value
        .strip_prefix('"')
        .and_then(|rest| rest.strip_suffix('"'))
        .or_else(|| {
            value
                .strip_prefix('\'')
                .and_then(|rest| rest.strip_suffix('\''))
        })
        .unwrap_or(value)
}

/// Parse the `[[bin]]` array-of-tables entries from a Cargo manifest.
fn parse_bin_tables(text: &str) -> Vec<BTreeMap<String, String>> {
    let mut bins = Vec::new();
    let mut current: Option<BTreeMap<String, String>> = None;
    for raw_line in text.lines() {
        let line = strip_toml_comment(raw_line).trim();
        if line.is_empty() {
            continue;
        }
        if let Some(rest) = line.strip_prefix("[[") {
            if let Some(name) = rest.strip_suffix("]]") {
                if let Some(bin) = current.take() {
                    bins.push(bin);
                }
                if name.trim() == "bin" {
                    current = Some(BTreeMap::new());
                }
                continue;
            }
        }
        if let Some(rest) = line.strip_prefix('[') {
            if rest.ends_with(']') {
                if let Some(bin) = current.take() {
                    bins.push(bin);
                }
                continue;
            }
        }
        if let Some(bin) = current.as_mut() {
            if let Some((key, value)) = line.split_once('=') {
                bin.insert(key.trim().to_string(), unquote(value.trim()).to_string());
            }
        }
    }
    if let Some(bin) = current.take() {
        bins.push(bin);
    }
    bins
}

fn assert_reexports(
    mod_rs: &Path,
    required: &[&str],
    submodules: &[&str],
    label: &str,
    failures: &mut Vec<String>,
) {
    let text = match read_normalized(mod_rs) {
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
        let path = mod_rs.with_file_name(format!("{submodule}.rs"));
        if let Ok(text) = read_normalized(&path) {
            submodule_texts.insert(
                (*submodule).to_string(),
                strip_rust_comments_and_strings(&text),
            );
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
        match read_normalized(&path) {
            Ok(text) => {
                if strip_rust_comments_and_strings(&text).trim().is_empty() {
                    failures.push(format!("{label}/{submodule}.rs must not be empty"));
                }
            }
            Err(error) => failures.push(error),
        }
    }
}

#[test]
fn abi_tests_are_split_by_function_group() {
    let root = repo_root();
    let tests_dir = root.join("sdk/abi-tests/tests");
    let mut failures = Vec::new();

    for old in ["statement.rs", "catalog.rs"] {
        if tests_dir.join(old).exists() {
            failures.push(format!("sdk/abi-tests/tests/{old} must be removed"));
        }
    }
    if !tests_dir.join("common/mod.rs").is_file() {
        failures.push("sdk/abi-tests/tests/common/mod.rs must exist".to_string());
    }

    for (prefix, expected) in [
        ("statement_", STATEMENT_TEST_COUNT),
        ("catalog_", CATALOG_TEST_COUNT),
    ] {
        let files = match collect_rs_files(&tests_dir, prefix) {
            Ok(files) => files,
            Err(error) => {
                failures.push(error);
                continue;
            }
        };
        if files.len() < 2 {
            failures.push(format!(
                "sdk/abi-tests/tests/{prefix}*.rs: expected at least 2 split files, found {}",
                files.len()
            ));
        }
        let mut total = 0usize;
        for file in &files {
            let name = file
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or("<non-utf8>");
            match read_normalized(file) {
                Ok(text) => {
                    if !declares_mod_common(&text) {
                        failures.push(format!("sdk/abi-tests/tests/{name}: missing `mod common;`"));
                    }
                    total += count_test_attributes(&text);
                }
                Err(error) => failures.push(error),
            }
        }
        if total != expected {
            failures.push(format!(
                "sdk/abi-tests/tests/{prefix}*.rs: total #[test] count is {total}, expected {expected}"
            ));
        }
    }

    assert!(
        failures.is_empty(),
        "ABI test split:\n{}",
        failures.join("\n")
    );
}

#[test]
fn mock_sidecar_is_split_into_handlers() {
    let root = repo_root();
    let mut failures = Vec::new();

    if root.join("test-harness/src/bin/mock_sidecar.rs").exists() {
        failures.push("test-harness/src/bin/mock_sidecar.rs must be removed".to_string());
    }
    if !root
        .join("test-harness/src/bin/mock_sidecar/mod.rs")
        .is_file()
    {
        failures.push("test-harness/src/bin/mock_sidecar/mod.rs must exist".to_string());
    }

    let handlers_dir = root.join("test-harness/src/bin/mock_sidecar/handlers");
    match std::fs::read_dir(&handlers_dir) {
        Ok(entries) => {
            let mut count = 0usize;
            for entry in entries {
                let entry = match entry {
                    Ok(entry) => entry,
                    Err(error) => {
                        failures.push(format!(
                            "read test-harness/src/bin/mock_sidecar/handlers: {error}"
                        ));
                        continue;
                    }
                };
                let path = entry.path();
                if path.is_file() && path.extension().and_then(|ext| ext.to_str()) == Some("rs") {
                    count += 1;
                }
            }
            if count < 2 {
                failures.push(format!(
                    "test-harness/src/bin/mock_sidecar/handlers: expected at least 2 .rs files, found {count}"
                ));
            }
        }
        Err(error) => failures.push(format!(
            "read test-harness/src/bin/mock_sidecar/handlers: {error}"
        )),
    }

    let manifest_path = root.join("test-harness/Cargo.toml");
    match read_normalized(&manifest_path) {
        Ok(manifest) => {
            let bins = parse_bin_tables(&manifest);
            let mock = bins
                .iter()
                .find(|bin| bin.get("name").map(String::as_str) == Some("flex-odbc-mock-sidecar"));
            match mock {
                Some(bin) => match bin.get("path").map(String::as_str) {
                    Some("src/bin/mock_sidecar/mod.rs") => {}
                    Some(other) => failures.push(format!(
                        "test-harness/Cargo.toml: [[bin]] flex-odbc-mock-sidecar path = {other:?}, expected \"src/bin/mock_sidecar/mod.rs\""
                    )),
                    None => failures.push(
                        "test-harness/Cargo.toml: [[bin]] flex-odbc-mock-sidecar is missing path"
                            .to_string(),
                    ),
                },
                None => failures.push(
                    "test-harness/Cargo.toml: missing [[bin]] name = \"flex-odbc-mock-sidecar\""
                        .to_string(),
                ),
            }
        }
        Err(error) => failures.push(error),
    }

    assert!(
        failures.is_empty(),
        "mock sidecar split:\n{}",
        failures.join("\n")
    );
}

#[test]
fn parameter_module_is_split_by_responsibility() {
    let root = repo_root();
    let dir = root.join("sdk/src/odbc/convert/parameter");
    let mut failures = Vec::new();

    if root.join("sdk/src/odbc/convert/parameter.rs").exists() {
        failures.push("sdk/src/odbc/convert/parameter.rs must be removed".to_string());
    }
    for file in [
        "mod.rs",
        "character.rs",
        "numeric.rs",
        "binary.rs",
        "interval.rs",
    ] {
        if !dir.join(file).is_file() {
            failures.push(format!("sdk/src/odbc/convert/parameter/{file} must exist"));
        }
    }
    assert_submodules_non_empty(
        &dir,
        &PARAMETER_SUBMODULES,
        "sdk/src/odbc/convert/parameter",
        &mut failures,
    );
    assert_reexports(
        &dir.join("mod.rs"),
        &PARAMETER_PUBLIC_ITEMS,
        &PARAMETER_SUBMODULES,
        "sdk/src/odbc/convert/parameter/mod.rs",
        &mut failures,
    );

    assert!(
        failures.is_empty(),
        "parameter module split:\n{}",
        failures.join("\n")
    );
}

#[test]
fn descriptor_module_is_split_by_responsibility() {
    let root = repo_root();
    let dir = root.join("sdk/src/odbc/descriptor");
    let mut failures = Vec::new();

    if root.join("sdk/src/odbc/descriptor.rs").exists() {
        failures.push("sdk/src/odbc/descriptor.rs must be removed".to_string());
    }
    for file in ["mod.rs", "record.rs", "field.rs", "binding.rs"] {
        if !dir.join(file).is_file() {
            failures.push(format!("sdk/src/odbc/descriptor/{file} must exist"));
        }
    }
    assert_submodules_non_empty(
        &dir,
        &DESCRIPTOR_SUBMODULES,
        "sdk/src/odbc/descriptor",
        &mut failures,
    );
    assert_reexports(
        &dir.join("mod.rs"),
        &DESCRIPTOR_PUBLIC_ITEMS,
        &DESCRIPTOR_SUBMODULES,
        "sdk/src/odbc/descriptor/mod.rs",
        &mut failures,
    );

    assert!(
        failures.is_empty(),
        "descriptor module split:\n{}",
        failures.join("\n")
    );
}
