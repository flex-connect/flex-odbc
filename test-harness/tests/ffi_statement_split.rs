//! Red contract tests for the FFI statement split spec
//! (`docs/test-specs/phase-11/ffi-statement-split.md`).
//!
//! These read the repository tree directly. They fail on the pre-split tree and
//! pass once the coder splits `sdk/src/odbc/ffi/statement.rs` into
//! `sdk/src/odbc/ffi/statement/{mod.rs, exec.rs, fetch.rs, catalog.rs,
//! descriptor.rs, attributes.rs}` and amends ADR 0003 §4 to allow sub-domain
//! FFI modules.

#![allow(clippy::too_many_lines)]

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

const STATEMENT_SUBMODULES: [&str; 6] = [
    "exec",
    "fetch",
    "catalog",
    "descriptor",
    "attributes",
    "bulk",
];

const STATEMENT_FILES: [&str; 7] = [
    "mod.rs",
    "exec.rs",
    "fetch.rs",
    "catalog.rs",
    "descriptor.rs",
    "attributes.rs",
    "bulk.rs",
];

const STATEMENT_ENTRYPOINTS: [&str; 64] = [
    "SQLExecDirect",
    "SQLExecDirectW",
    "SQLPrepare",
    "SQLPrepareW",
    "SQLExecute",
    "SQLParamData",
    "SQLPutData",
    "SQLMoreResults",
    "SQLBindParameter",
    "SQLNumParams",
    "SQLDescribeParam",
    "SQLBindCol",
    "SQLSetPos",
    "SQLBulkOperations",
    "SQLFetch",
    "SQLFetchScroll",
    "SQLExtendedFetch",
    "SQLGetData",
    "SQLNumResultCols",
    "SQLDescribeCol",
    "SQLDescribeColW",
    "SQLColAttribute",
    "SQLColAttributeW",
    "SQLRowCount",
    "SQLGetTypeInfo",
    "SQLGetTypeInfoW",
    "SQLTables",
    "SQLTablesW",
    "SQLColumns",
    "SQLColumnsW",
    "SQLPrimaryKeys",
    "SQLPrimaryKeysW",
    "SQLStatistics",
    "SQLStatisticsW",
    "SQLSpecialColumns",
    "SQLSpecialColumnsW",
    "SQLForeignKeys",
    "SQLForeignKeysW",
    "SQLProcedures",
    "SQLProceduresW",
    "SQLTablePrivileges",
    "SQLTablePrivilegesW",
    "SQLColumnPrivileges",
    "SQLColumnPrivilegesW",
    "SQLProcedureColumns",
    "SQLProcedureColumnsW",
    "SQLSetCursorName",
    "SQLSetCursorNameW",
    "SQLGetCursorName",
    "SQLGetCursorNameW",
    "SQLCloseCursor",
    "SQLFreeStmt",
    "SQLSetStmtAttr",
    "SQLSetStmtAttrW",
    "SQLGetStmtAttr",
    "SQLGetStmtAttrW",
    "SQLGetDescField",
    "SQLGetDescFieldW",
    "SQLGetDescRec",
    "SQLGetDescRecW",
    "SQLSetDescRec",
    "SQLSetDescField",
    "SQLSetDescFieldW",
    "SQLCopyDesc",
];

const STATEMENT_TESTS: [&str; 41] = [
    "header_field_ignores_rec_number_on_ard_and_explicit_descriptor",
    "cursor_name_copy_keeps_whole_encoded_characters",
    "catalog_pages_map_datetime_codes_and_binary_precision",
    "catalog_approximate_numeric_size_passes_through_under_odbc3",
    "a_multi_row_parameter_array_is_rejected_before_any_request",
    "sqlsetposirow_is_sqlulen_and_64_bit",
    "set_pos_accepts_a_row_number_wider_than_16_bits",
    "bind_parameter_validates_column_size_only_for_mapped_types",
    "bind_parameter_validates_decimal_digits_only_for_mapped_types",
    "bind_parameter_accepts_odbc2_temporal_c_types",
    "bind_parameter_accepts_odbc2_numeric_c_types",
    "bind_parameter_apd_reports_odbc2_temporal_c_type_fields",
    "bind_parameter_accepts_a_null_indicator_with_a_non_null_value",
    "bind_parameter_rejects_a_null_value_and_indicator_except_output",
    "ird_nullability_reports_the_wire_tri_state_through_every_reader",
    "invalid_column_nullability_is_a_malformed_reply",
    "data_at_execution_chunks_stop_at_the_total_request_limit",
    "wide_data_at_execution_chunks_shrink_on_the_wire_and_are_not_rejected",
    "a_one_row_fetch_reuses_the_scratch_buffers",
    "a_bound_fetch_reuses_the_binding_buffer",
    "a_failed_fetch_still_sets_the_fetch_family",
    "forward_only_fetch_across_pages_preserves_rows_and_limit",
    "failed_forward_page_request_leaves_the_cursor_retryable",
    "install_result_leaves_no_ird_records_for_a_rejected_static_page",
    "need_data_blocks_the_statement_entrypoints",
    "invalid_statement_encoding_posts_22018",
    "a_release_failure_keeps_the_page_for_every_error_class",
    "malformed_detail_in_prepare_leaves_empty_ird_and_unprepared",
    "malformed_detail_in_exec_direct_leaves_no_ird",
    "malformed_detail_in_execute_keeps_the_prepared_ird",
    "malformed_detail_in_catalog_reply_leaves_an_empty_ird",
    "malformed_detail_in_more_results_discards_the_current_result",
    "get_type_info_uses_the_detail_fallbacks",
    "close_cursor_restores_prepared_detail_values",
    "describe_col_and_get_desc_rec_ignore_column_detail",
    "non_ascii_type_name_ansi_and_wide_use_their_code_pages",
    "wide_column_detail_truncation_is_pair_safe",
    "bulk_budget_stops_before_the_row_that_exceeds_the_limit",
    "bulk_request_reserve_and_row_lengths_match_the_encoded_envelope",
    "cursor_name_w_lone_surrogate_is_22018",
    "set_desc_fieldw_lone_surrogate_is_22018",
];

const EXPORTED_SYMBOL_COUNT: usize = 96;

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
    non_test: String,
}

fn read_cleaned_source(path: &Path) -> Result<CleanedSource, String> {
    let text = read_normalized(path)?;
    let original = strip_rust(&text, false);
    let (non_test, _) = strip_test_code_with_ranges(&original);
    Ok(CleanedSource { non_test })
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

fn collect_rs_files_recursive(dir: &Path, out: &mut Vec<PathBuf>) -> Result<(), String> {
    let entries =
        std::fs::read_dir(dir).map_err(|error| format!("read {}: {error}", dir.display()))?;
    for entry in entries {
        let entry = entry.map_err(|error| format!("read {}: {error}", dir.display()))?;
        let path = entry.path();
        if path.is_dir() {
            collect_rs_files_recursive(&path, out)?;
        } else if path.extension().and_then(|ext| ext.to_str()) == Some("rs") {
            out.push(path);
        }
    }
    out.sort();
    Ok(())
}

/// True when `source` declares `mod <name>;` (any visibility).
fn declares_mod(source: &str, name: &str) -> bool {
    let cleaned = strip_rust(source, true);
    let tokens = tokenize(&cleaned);
    let mut i = 0;
    while i + 2 < tokens.len() {
        if tokens[i] == "mod" && tokens[i + 1] == name && tokens[i + 2] == ";" {
            return true;
        }
        i += 1;
    }
    false
}

/// Collect the names re-exported by `pub use statement::...;` in `source`, and
/// whether a glob (`pub use statement::*;`) is present.
fn parse_pub_use_statement(source: &str) -> (BTreeSet<String>, bool) {
    let cleaned = strip_rust(source, true);
    let tokens = tokenize(&cleaned);
    let mut names = BTreeSet::new();
    let mut glob = false;
    let mut i = 0;
    while i < tokens.len() {
        if tokens[i] != "pub" {
            i += 1;
            continue;
        }
        let mut j = i + 1;
        if tokens.get(j).map(String::as_str) == Some("(") {
            let mut depth = 1usize;
            j += 1;
            while j < tokens.len() && depth > 0 {
                match tokens[j].as_str() {
                    "(" => depth += 1,
                    ")" => depth -= 1,
                    _ => {}
                }
                j += 1;
            }
        }
        if tokens.get(j).map(String::as_str) != Some("use") {
            i += 1;
            continue;
        }
        let mut end = j + 1;
        while end < tokens.len() && tokens[end] != ";" {
            end += 1;
        }
        let tree = &tokens[j + 1..end];
        if tree.len() >= 3 && tree[0] == "statement" && tree[1] == ":" && tree[2] == ":" {
            let rest = &tree[3..];
            if rest.len() == 1 && rest[0] == "*" {
                glob = true;
            } else if rest.first().map(String::as_str) == Some("{") {
                let mut depth = 0usize;
                let mut idx = 0;
                while idx < rest.len() {
                    match rest[idx].as_str() {
                        "{" => depth += 1,
                        "}" => depth = depth.saturating_sub(1),
                        "as" => {
                            if let Some(alias) = rest.get(idx + 1)
                                && is_ident_start(alias.as_bytes()[0])
                            {
                                names.insert(alias.clone());
                            }
                            idx += 2;
                            continue;
                        }
                        token if depth == 1 && is_ident_start(token.as_bytes()[0]) => {
                            let next = rest.get(idx + 1).map(String::as_str);
                            if matches!(next, Some(",") | Some("}"))
                                && !matches!(token, "self" | "super" | "crate")
                            {
                                names.insert(token.to_string());
                            }
                        }
                        _ => {}
                    }
                    idx += 1;
                }
            } else if rest.len() == 1 && is_ident_start(rest[0].as_bytes()[0]) {
                names.insert(rest[0].clone());
            }
        }
        i = end;
    }
    (names, glob)
}

/// Collect the names of `fn SQL*` definitions in cleaned source.
fn collect_fn_sql_names(source: &str) -> Vec<String> {
    let cleaned = strip_rust(source, true);
    let tokens = tokenize(&cleaned);
    let mut names = Vec::new();
    let mut i = 0;
    while i + 1 < tokens.len() {
        if tokens[i] == "fn" && tokens[i + 1].starts_with("SQL") {
            names.push(tokens[i + 1].clone());
        }
        i += 1;
    }
    names
}

fn skip_attribute_tokens(tokens: &[String], start: usize) -> usize {
    let mut index = start + 1;
    let mut depth = 0usize;
    while index < tokens.len() {
        match tokens[index].as_str() {
            "[" => depth += 1,
            "]" => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return index + 1;
                }
            }
            _ => {}
        }
        index += 1;
    }
    tokens.len()
}

fn is_test_attr(tokens: &[String], start: usize) -> bool {
    tokens.get(start).map(String::as_str) == Some("#")
        && tokens.get(start + 1).map(String::as_str) == Some("[")
        && tokens.get(start + 2).map(String::as_str) == Some("test")
        && tokens.get(start + 3).map(String::as_str) == Some("]")
}

fn count_test_attrs(tokens: &[String]) -> usize {
    let mut count = 0;
    let mut i = 0;
    while i + 3 < tokens.len() {
        if is_test_attr(tokens, i) {
            count += 1;
            i += 4;
        } else {
            i += 1;
        }
    }
    count
}

fn collect_test_fn_names(tokens: &[String]) -> Vec<String> {
    let mut names = Vec::new();
    let mut i = 0;
    while i + 3 < tokens.len() {
        if is_test_attr(tokens, i) {
            let mut j = i + 4;
            while j + 1 < tokens.len() && tokens[j] == "#" && tokens[j + 1] == "[" {
                j = skip_attribute_tokens(tokens, j);
            }
            if tokens.get(j).map(String::as_str) == Some("fn")
                && let Some(name) = tokens.get(j + 1)
                && is_ident_start(name.as_bytes()[0])
            {
                names.push(name.clone());
            }
            i = j;
        } else {
            i += 1;
        }
    }
    names
}

fn match_cfg_test_tokens(tokens: &[String], start: usize) -> Option<usize> {
    if tokens.get(start).map(String::as_str) == Some("#")
        && tokens.get(start + 1).map(String::as_str) == Some("[")
        && tokens.get(start + 2).map(String::as_str) == Some("cfg")
        && tokens.get(start + 3).map(String::as_str) == Some("(")
        && tokens.get(start + 4).map(String::as_str) == Some("test")
        && tokens.get(start + 5).map(String::as_str) == Some(")")
        && tokens.get(start + 6).map(String::as_str) == Some("]")
    {
        Some(start + 7)
    } else {
        None
    }
}

/// Collect the test function names that live inside `#[cfg(test)] mod ...`
/// items (inline or in a separate file declared by `#[cfg(test)] mod name;`).
fn collect_cfg_test_gated_names(
    files: &BTreeMap<PathBuf, Vec<String>>,
    failures: &mut Vec<String>,
) -> BTreeSet<String> {
    let mut gated = BTreeSet::new();
    for (path, tokens) in files {
        let mut i = 0;
        while i < tokens.len() {
            let Some(mut j) = match_cfg_test_tokens(tokens, i) else {
                i += 1;
                continue;
            };
            while j + 1 < tokens.len() && tokens[j] == "#" && tokens[j + 1] == "[" {
                j = skip_attribute_tokens(tokens, j);
            }
            if tokens.get(j).map(String::as_str) == Some("pub") {
                j += 1;
                if tokens.get(j).map(String::as_str) == Some("(") {
                    let mut depth = 1usize;
                    j += 1;
                    while j < tokens.len() && depth > 0 {
                        match tokens[j].as_str() {
                            "(" => depth += 1,
                            ")" => depth -= 1,
                            _ => {}
                        }
                        j += 1;
                    }
                }
            }
            if tokens.get(j).map(String::as_str) != Some("mod") {
                i += 1;
                continue;
            }
            let Some(name) = tokens.get(j + 1) else {
                i += 1;
                continue;
            };
            match tokens.get(j + 2).map(String::as_str) {
                Some("{") => {
                    let mut depth = 0usize;
                    let mut k = j + 2;
                    let mut end = tokens.len();
                    while k < tokens.len() {
                        match tokens[k].as_str() {
                            "{" => depth += 1,
                            "}" => {
                                depth = depth.saturating_sub(1);
                                if depth == 0 {
                                    end = k;
                                    break;
                                }
                            }
                            _ => {}
                        }
                        k += 1;
                    }
                    for test_name in collect_test_fn_names(&tokens[j + 3..end]) {
                        gated.insert(test_name);
                    }
                    i = end + 1;
                }
                Some(";") => {
                    let dir = path.parent().unwrap_or_else(|| Path::new("."));
                    let candidates = [
                        dir.join(format!("{name}.rs")),
                        dir.join(name.as_str()).join("mod.rs"),
                    ];
                    let mut found = false;
                    for candidate in &candidates {
                        if let Some(sub_tokens) = files.get(candidate) {
                            for test_name in collect_test_fn_names(sub_tokens) {
                                gated.insert(test_name);
                            }
                            found = true;
                            break;
                        }
                    }
                    if !found {
                        failures.push(format!(
                            "{}: #[cfg(test)] mod {name}; has no matching file",
                            path.display()
                        ));
                    }
                    i = j + 3;
                }
                _ => {
                    i += 1;
                }
            }
        }
    }
    gated
}

fn extract_adr_section_4(text: &str) -> Option<String> {
    let mut in_section = false;
    let mut out = String::new();
    for line in text.lines() {
        if !in_section {
            if line.starts_with("### 4.") || line.starts_with("### 4 ") {
                in_section = true;
                out.push_str(line);
                out.push('\n');
            }
        } else {
            if line.starts_with("### ") || line.starts_with("## ") {
                break;
            }
            out.push_str(line);
            out.push('\n');
        }
    }
    if in_section { Some(out) } else { None }
}

fn normalize_words(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut last_space = true;
    for ch in text.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            last_space = false;
        } else if !last_space {
            out.push(' ');
            last_space = true;
        }
    }
    out.trim().to_string()
}

fn negates_phrase(normalized: &str, phrase: &str) -> bool {
    for (pos, _) in normalized.match_indices(phrase) {
        let before_start = pos.saturating_sub(80);
        let before = &normalized[before_start..pos];
        if before.contains("no ")
            || before.contains("not ")
            || before.contains("never ")
            || before.contains("rather than")
            || before.contains("instead of")
            || before.contains("without")
        {
            return true;
        }
        let after_start = pos + phrase.len();
        let after_end = (after_start + 80).min(normalized.len());
        let after = &normalized[after_start..after_end];
        if after.contains("not allowed")
            || after.contains("is not")
            || after.contains("forbidden")
            || after.contains("disallowed")
        {
            return true;
        }
    }
    false
}

fn negates_module_per_function(normalized: &str) -> bool {
    negates_phrase(normalized, "module per function")
        || negates_phrase(normalized, "per function module")
}

#[test]
fn statement_module_is_split_by_sub_domain() {
    let root = repo_root();
    let ffi_dir = root.join("sdk/src/odbc/ffi");
    let statement_dir = ffi_dir.join("statement");
    let mut failures = Vec::new();

    if ffi_dir.join("statement.rs").exists() {
        failures.push("sdk/src/odbc/ffi/statement.rs must be removed".to_string());
    }
    for file in STATEMENT_FILES {
        if !statement_dir.join(file).is_file() {
            failures.push(format!("sdk/src/odbc/ffi/statement/{file} must exist"));
        }
    }
    let mod_rs = statement_dir.join("mod.rs");
    if mod_rs.is_file() {
        match read_normalized(&mod_rs) {
            Ok(text) => {
                for submodule in STATEMENT_SUBMODULES {
                    if !declares_mod(&text, submodule) {
                        failures.push(format!(
                            "sdk/src/odbc/ffi/statement/mod.rs must declare `mod {submodule};`"
                        ));
                    }
                }
            }
            Err(error) => failures.push(error),
        }
    }
    for file in STATEMENT_FILES {
        let path = statement_dir.join(file);
        if !path.is_file() {
            continue;
        }
        match read_normalized(&path) {
            Ok(text) => {
                if strip_rust(&text, true).trim().is_empty() {
                    failures.push(format!(
                        "sdk/src/odbc/ffi/statement/{file} must not be empty"
                    ));
                }
            }
            Err(error) => failures.push(error),
        }
    }

    assert!(
        failures.is_empty(),
        "statement module split:\n{}",
        failures.join("\n")
    );
}

#[test]
fn statement_exports_are_preserved() {
    let root = repo_root();
    let ffi_dir = root.join("sdk/src/odbc/ffi");
    let statement_dir = ffi_dir.join("statement");
    let mut failures = Vec::new();

    let ffi_mod = ffi_dir.join("mod.rs");
    match read_normalized(&ffi_mod) {
        Ok(text) => {
            if !declares_mod(&text, "statement") {
                failures.push("sdk/src/odbc/ffi/mod.rs must declare `mod statement;`".to_string());
            }
            let (names, glob) = parse_pub_use_statement(&text);
            if !glob {
                let expected: BTreeSet<String> = STATEMENT_ENTRYPOINTS
                    .iter()
                    .map(|name| (*name).to_string())
                    .collect();
                for missing in expected.difference(&names) {
                    failures.push(format!(
                        "sdk/src/odbc/ffi/mod.rs: missing re-export of {missing}"
                    ));
                }
                for extra in names.difference(&expected) {
                    failures.push(format!(
                        "sdk/src/odbc/ffi/mod.rs: unexpected statement re-export {extra}"
                    ));
                }
            }
        }
        Err(error) => failures.push(error),
    }

    let mut files = Vec::new();
    if statement_dir.is_dir() {
        if let Err(error) = collect_rs_files_recursive(&statement_dir, &mut files) {
            failures.push(error);
        }
    } else {
        failures.push("sdk/src/odbc/ffi/statement/ must exist".to_string());
    }
    let mut definitions: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for file in &files {
        let name = file
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("<non-utf8>")
            .to_string();
        match read_cleaned_source(file) {
            Ok(source) => {
                let non_test = strip_rust(&source.non_test, true);
                for fn_name in collect_fn_sql_names(&non_test) {
                    definitions.entry(fn_name).or_default().push(name.clone());
                }
            }
            Err(error) => failures.push(error),
        }
    }
    let expected: BTreeSet<String> = STATEMENT_ENTRYPOINTS
        .iter()
        .map(|name| (*name).to_string())
        .collect();
    for entrypoint in &expected {
        match definitions.get(entrypoint) {
            None => failures.push(format!(
                "statement module files: missing definition of {entrypoint}"
            )),
            Some(locations) if locations.len() != 1 => failures.push(format!(
                "statement module files: {entrypoint} is defined {} times ({})",
                locations.len(),
                locations.join(", ")
            )),
            Some(_) => {}
        }
    }
    for defined in definitions.keys() {
        if !expected.contains(defined) {
            failures.push(format!(
                "statement module files: unexpected SQL entrypoint definition {defined}"
            ));
        }
    }

    let symbols_path = root.join("sdk/abi-tests/exported-symbols.txt");
    match read_normalized(&symbols_path) {
        Ok(text) => {
            let mut symbols = Vec::new();
            for line in text.lines() {
                let trimmed = line.trim();
                if trimmed.is_empty() || trimmed.starts_with('#') {
                    continue;
                }
                if let Some(symbol) = trimmed.split_whitespace().next() {
                    symbols.push(symbol.to_string());
                }
            }
            if symbols.len() != EXPORTED_SYMBOL_COUNT {
                failures.push(format!(
                    "sdk/abi-tests/exported-symbols.txt: expected {EXPORTED_SYMBOL_COUNT} symbols, found {}",
                    symbols.len()
                ));
            }
            let mut seen = BTreeSet::new();
            for symbol in &symbols {
                if !seen.insert(symbol.clone()) {
                    failures.push(format!(
                        "sdk/abi-tests/exported-symbols.txt: duplicate symbol {symbol}"
                    ));
                }
            }
            for entrypoint in &expected {
                if !seen.contains(entrypoint) {
                    failures.push(format!(
                        "sdk/abi-tests/exported-symbols.txt: missing statement symbol {entrypoint}"
                    ));
                }
            }
        }
        Err(error) => failures.push(error),
    }

    assert!(
        failures.is_empty(),
        "statement exports:\n{}",
        failures.join("\n")
    );
}

#[test]
fn statement_tests_are_preserved() {
    let root = repo_root();
    let statement_dir = root.join("sdk/src/odbc/ffi/statement");
    let mut failures = Vec::new();

    let mut files = Vec::new();
    if statement_dir.is_dir() {
        if let Err(error) = collect_rs_files_recursive(&statement_dir, &mut files) {
            failures.push(error);
        }
    } else {
        failures.push("sdk/src/odbc/ffi/statement/ must exist".to_string());
    }

    let mut token_files: BTreeMap<PathBuf, Vec<String>> = BTreeMap::new();
    let mut total_test_attrs = 0usize;
    let mut test_names = Vec::new();
    for file in &files {
        match read_normalized(file) {
            Ok(text) => {
                let cleaned = strip_rust(&text, true);
                let tokens = tokenize(&cleaned);
                total_test_attrs += count_test_attrs(&tokens);
                test_names.extend(collect_test_fn_names(&tokens));
                token_files.insert(file.clone(), tokens);
            }
            Err(error) => failures.push(error),
        }
    }

    if total_test_attrs != STATEMENT_TESTS.len() {
        failures.push(format!(
            "statement module files: total #[test] count is {total_test_attrs}, expected {}",
            STATEMENT_TESTS.len()
        ));
    }
    let expected: BTreeSet<String> = STATEMENT_TESTS
        .iter()
        .map(|name| (*name).to_string())
        .collect();
    let actual: BTreeSet<String> = test_names.iter().cloned().collect();
    for missing in expected.difference(&actual) {
        failures.push(format!("statement module files: missing test {missing}"));
    }
    for extra in actual.difference(&expected) {
        failures.push(format!("statement module files: unexpected test {extra}"));
    }
    if test_names.len() != actual.len() {
        failures.push("statement module files: duplicate #[test] function names".to_string());
    }

    let gated = collect_cfg_test_gated_names(&token_files, &mut failures);
    for missing in expected.difference(&gated) {
        failures.push(format!(
            "statement module files: test {missing} is not inside a #[cfg(test)] module"
        ));
    }

    assert!(
        failures.is_empty(),
        "statement tests:\n{}",
        failures.join("\n")
    );
}

#[test]
fn adr_0003_allows_sub_domain_ffi_modules() {
    let root = repo_root();
    let adr_path = root.join("docs/adr/0003-odbc-object-model.md");
    let mut failures = Vec::new();

    match read_normalized(&adr_path) {
        Ok(text) => match extract_adr_section_4(&text) {
            None => failures.push(
                "docs/adr/0003-odbc-object-model.md: section 4 heading not found".to_string(),
            ),
            Some(section) => {
                let normalized = normalize_words(&section);
                if !(normalized.contains("sub domain") || normalized.contains("subdomain")) {
                    failures.push(
                        "ADR 0003 §4: amendment must state that sub-domain FFI modules are allowed (missing \"sub-domain\")"
                            .to_string(),
                    );
                }
                if !normalized.contains("module") {
                    failures.push("ADR 0003 §4: amendment must mention modules".to_string());
                }
                let allows = normalized.contains("allowed")
                    || normalized.contains("permitted")
                    || normalized.contains("may be")
                    || normalized.contains("can be");
                if !allows {
                    failures.push(
                        "ADR 0003 §4: amendment must state that sub-domain FFI modules are allowed"
                            .to_string(),
                    );
                }
                if !negates_module_per_function(&normalized) {
                    failures.push(
                        "ADR 0003 §4: amendment must keep the no-module-per-function rule"
                            .to_string(),
                    );
                }
            }
        },
        Err(error) => failures.push(error),
    }

    assert!(failures.is_empty(), "ADR 0003 §4:\n{}", failures.join("\n"));
}
