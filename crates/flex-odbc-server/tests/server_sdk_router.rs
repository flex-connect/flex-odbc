//! Red contract tests for the server SDK typed router and capability-split
//! traits spec (`docs/test-specs/phase-11/server-sdk-router.md`, ADR 0023
//! stage 1).
//!
//! These read the repository tree directly and do not depend on the new API,
//! so they compile on the pre-refactor tree, fail there for the missing traits,
//! Router, sample migration, docs, and deferred resolution, and pass once the
//! implementation lands.

#![allow(clippy::too_many_lines)]

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

const CAPABILITY_TRAITS: [&str; 12] = [
    "EnvironmentBackend",
    "ConnectionBackend",
    "StatementBackend",
    "CatalogBackend",
    "AttributeBackend",
    "InfoBackend",
    "SetPosBackend",
    "AuthRefreshBackend",
    "EnumerationBackend",
    "AuthConfigBackend",
    "TypeInfoBackend",
    "EndTranBackend",
];

const CATALOG_METHODS: [&str; 10] = [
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

const RESPONSE_BODY_VARIANTS: [&str; 10] = [
    "Hello",
    "Operation",
    "GetInfo",
    "DescribeParam",
    "AuthConfig",
    "RefreshAuth",
    "Attribute",
    "Enumerate",
    "Cancel",
    "BrowseConnect",
];

const RESPONSE_PROTO_BODY_VARIANTS: [&str; 10] = [
    "hello",
    "operation",
    "get_info",
    "describe_param",
    "auth_config",
    "refresh_auth",
    "attribute",
    "enumerate",
    "cancel",
    "browse_connect",
];

const REQUEST_BODY_VARIANTS: [&str; 38] = [
    "hello",
    "alloc_env",
    "free_env",
    "set_env_attr",
    "alloc_connect",
    "connect",
    "disconnect",
    "free_connect",
    "prepare",
    "execute",
    "exec_direct",
    "fetch",
    "free_stmt",
    "get_info",
    "get_tables",
    "get_columns",
    "describe_param",
    "get_primary_keys",
    "get_foreign_keys",
    "get_statistics",
    "get_procedures",
    "get_procedure_columns",
    "get_table_privileges",
    "get_column_privileges",
    "get_special_columns",
    "auth_config",
    "refresh_auth",
    "cancel",
    "set_attribute",
    "get_attribute",
    "free_cursor",
    "more_results",
    "set_pos",
    "enumerate",
    "get_type_info",
    "end_tran",
    "bulk",
    "browse_connect",
];

const CAPABILITIES_FIELDS: [&str; 16] = [
    "implementation",
    "unimplemented_functions",
    "supports_cancel",
    "supports_auth_material",
    "supports_static_cursor",
    "supports_bookmarks",
    "supports_output_parameters",
    "supports_integrated_auth",
    "supports_certificate_auth",
    "supports_wide_decimal",
    "supports_raw_sql",
    "supports_txn_capable",
    "supports_get_info_advertisement",
    "get_info_values",
    "supports_parameter_arrays",
    "supports_user_name",
];

const SDK_UNIT_TESTS: [&str; 28] = [
    "router_dispatches_every_request_body_variant",
    "router_echoes_request_id_and_protocol_version",
    "router_passes_typed_request_messages_to_capabilities",
    "router_rejects_unsupported_protocol_version_with_08001_and_close",
    "router_rejects_missing_body_with_08001_and_close",
    "router_hello_maps_capabilities_and_registered_optional_capabilities",
    "router_hello_derives_absent_capabilities_and_unimplemented_functions",
    "router_absent_optional_capability_answers_hyc00_in_matching_shape",
    "router_absent_enumeration_answers_not_supported_without_hyc00",
    "router_auth_config_and_refresh_auth_call_registered_backends",
    "router_enumerate_calls_registered_backend",
    "router_free_env_replies_success_with_close_and_calls_free_env",
    "router_close_and_free_env_are_idempotent",
    "router_direct_call_cancel_refusal_ignores_supports_cancel",
    "router_attribute_scope_is_validated_before_absent_attribute_backend",
    "router_passes_cancel_token_to_scanning_methods",
    "router_connected_count_delegates_to_connection_backend",
    "router_connected_count_keeps_connected_idle_watcher_alive",
    "router_missing_required_capability_names_the_slot",
    "capability_traits_are_object_safe",
    "shared_backend_shares_state_across_clones",
    "shared_backend_delegates_every_capability_trait",
    "shared_backend_recovers_from_poisoning",
    "shared_backend_is_not_reentrant",
    "router_session_factory_wraps_router_constructor",
    "router_implements_session_handler_compatibility_adapter",
    "router_dispatch_match_is_exhaustive_without_wildcard",
    "router_dispatches_type_info_set_pos_and_end_tran_capabilities",
];

const SAMPLE_TESTS: [&str; 19] = [
    "hello_advertises_auth_refresh",
    "hello_declares_the_starter_gaps",
    "hello_advertises_supports_integrated_auth",
    "hello_advertises_supports_certificate_auth",
    "hello_omits_the_enumeration_capability",
    "enumerate_request_answers_the_enumerate_not_supported_shape",
    "end_tran_request_is_refused_as_unsupported",
    "auth_config_lists_certificate",
    "accepts_the_certificate_marker",
    "auth_config_lists_integrated",
    "accepts_the_integrated_marker",
    "rejects_an_unknown_auth_family",
    "refresh_auth_replies_with_its_own_body",
    "grpc_session_routes_hello_alloc_env_and_free_env",
    "grpc_flag_parsing_requires_tls_and_a_credential",
    "grpc_end_to_end_serves_the_sample_over_tls",
    "router_keeps_the_08003_gate_for_catalog_attributes_and_info",
    "router_refuses_a_direct_cancel_call",
    "router_advertises_type_info_and_dispatches_it",
];

const SAMPLE_REQUIRED_TRAITS: [&str; 11] = [
    "EnvironmentBackend",
    "ConnectionBackend",
    "StatementBackend",
    "CatalogBackend",
    "AttributeBackend",
    "InfoBackend",
    "SetPosBackend",
    "AuthRefreshBackend",
    "AuthConfigBackend",
    "TypeInfoBackend",
    "BulkBackend",
];

const SAMPLE_FORBIDDEN_TRAITS: [&str; 2] = ["EnumerationBackend", "EndTranBackend"];

const LIB_REEXPORTS: [&str; 18] = [
    "EnvironmentBackend",
    "ConnectionBackend",
    "StatementBackend",
    "CatalogBackend",
    "AttributeBackend",
    "InfoBackend",
    "SetPosBackend",
    "AuthRefreshBackend",
    "EnumerationBackend",
    "AuthConfigBackend",
    "TypeInfoBackend",
    "EndTranBackend",
    "Router",
    "RouterBuilder",
    "Capabilities",
    "RouterError",
    "Shared",
    "RouterSessionFactory",
];

const ROUTER_CALL_METHODS: [&str; 38] = [
    "alloc_env",
    "free_env",
    "set_env_attr",
    "alloc_connect",
    "connect",
    "disconnect",
    "free_connect",
    "prepare",
    "execute",
    "exec_direct",
    "fetch",
    "free_stmt",
    "free_cursor",
    "more_results",
    "describe_param",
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
    "set_statement_attribute",
    "get_statement_attribute",
    "set_connection_attribute",
    "get_connection_attribute",
    "get_info",
    "set_pos",
    "refresh_auth",
    "enumerate",
    "auth_config",
    "get_type_info",
    "end_tran",
    "alloc_env",
    "free_env",
];

fn repo_root() -> PathBuf {
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    match manifest.parent().and_then(Path::parent) {
        Some(root) => root.to_path_buf(),
        None => manifest,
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

#[derive(Clone)]
struct Source {
    path: PathBuf,
    raw: String,
    full_tokens: Vec<String>,
    tokens: Vec<String>,
}

fn load_sources(dir: &Path) -> Result<Vec<Source>, String> {
    let mut files = Vec::new();
    collect_rs_files_recursive(dir, &mut files)?;
    let mut sources = Vec::new();
    for path in files {
        let raw = read_normalized(&path)?;
        let stripped = strip_rust_comments_and_strings(&raw);
        let full_tokens = tokenize(&stripped);
        let tokens = tokenize(&strip_test_code(&stripped));
        sources.push(Source {
            path,
            raw,
            full_tokens,
            tokens,
        });
    }
    Ok(sources)
}

fn all_non_test_tokens(sources: &[Source]) -> Vec<String> {
    let mut tokens = Vec::new();
    for source in sources {
        tokens.extend(source.tokens.iter().cloned());
    }
    tokens
}

fn all_full_tokens(sources: &[Source]) -> Vec<String> {
    let mut tokens = Vec::new();
    for source in sources {
        tokens.extend(source.full_tokens.iter().cloned());
    }
    tokens
}

fn parse_struct_fields_vis(body: &[String]) -> BTreeMap<String, (bool, String)> {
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
        let mut is_pub = false;
        if body[i] == "pub" {
            is_pub = true;
            i += 1;
            if i < body.len()
                && body[i] == "("
                && let Some(end) = matching_close(body, i, "(", ")")
            {
                i = end + 1;
            }
        }
        if i >= body.len() || !is_ident_start(body[i].as_bytes()[0]) {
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
        fields.insert(name, (is_pub, ty));
        if i < body.len() && body[i] == "," {
            i += 1;
        }
    }
    fields
}

fn find_struct_body(tokens: &[String], name: &str) -> Option<Vec<String>> {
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
                return Some(tokens[j + 1..end].to_vec());
            }
            if j < tokens.len() && tokens[j] == "(" {
                let end = matching_close(tokens, j, "(", ")")?;
                return Some(tokens[j..=end].to_vec());
            }
            return None;
        }
        i += 1;
    }
    None
}

fn find_enum_variants(tokens: &[String], name: &str) -> Option<BTreeMap<String, String>> {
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
                while k < body.len() && body[k] != "," {
                    k += 1;
                }
                variants.insert(variant, payload.join(""));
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

fn fn_receiver(tokens: &[String], name: &str) -> Option<String> {
    let mut i = 0;
    while i + 1 < tokens.len() {
        if tokens[i] == "fn" && tokens[i + 1] == name {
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
                return None;
            }
            let close = matching_close(tokens, j, "(", ")")?;
            let params = &tokens[j + 1..close];
            let mut end = 0;
            let mut angle = 0usize;
            let mut paren = 0usize;
            while end < params.len() {
                let token = params[end].as_str();
                match token {
                    "<" => angle += 1,
                    ">" => angle = angle.saturating_sub(1),
                    "(" => paren += 1,
                    ")" => paren = paren.saturating_sub(1),
                    "," if angle == 0 && paren == 0 => break,
                    _ => {}
                }
                end += 1;
            }
            return Some(params[..end].join(""));
        }
        i += 1;
    }
    None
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

#[derive(Debug, Clone)]
struct ImplBlock {
    header: Vec<String>,
    body: Vec<String>,
}

fn all_impl_blocks(tokens: &[String]) -> Vec<ImplBlock> {
    let mut blocks = Vec::new();
    let mut i = 0;
    while i < tokens.len() {
        if tokens[i] != "impl" {
            i += 1;
            continue;
        }
        if i >= 2 && tokens[i - 1] == ">" && tokens[i - 2] == "-" {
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
                ">" => {
                    if j > 0 && tokens[j - 1] == "-" {
                    } else {
                        angle = angle.saturating_sub(1);
                    }
                }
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
        let Some(end) = matching_close(tokens, brace_index, "{", "}") else {
            i += 1;
            continue;
        };
        blocks.push(ImplBlock {
            header: tokens[i + 1..brace_index].to_vec(),
            body: tokens[brace_index + 1..end].to_vec(),
        });
        i = end + 1;
    }
    blocks
}

fn header_for_index(header: &[String]) -> Option<usize> {
    header.iter().position(|token| token == "for")
}

fn impl_for_type<'a>(
    sources: &'a [Source],
    trait_name: Option<&str>,
    type_name: &str,
) -> Vec<(&'a Source, ImplBlock)> {
    let mut found = Vec::new();
    for source in sources {
        for block in all_impl_blocks(&source.tokens) {
            let for_index = header_for_index(&block.header);
            match trait_name {
                Some(trait_name) => {
                    let Some(for_index) = for_index else {
                        continue;
                    };
                    let trait_ok = block.header[..for_index]
                        .iter()
                        .any(|token| token == trait_name);
                    let type_ok = block.header[for_index + 1..]
                        .iter()
                        .any(|token| token == type_name);
                    if trait_ok && type_ok {
                        found.push((source, block));
                    }
                }
                None => {
                    if for_index.is_some() {
                        continue;
                    }
                    let type_ok = block.header.iter().any(|token| token == type_name);
                    if type_ok {
                        found.push((source, block));
                    }
                }
            }
        }
    }
    found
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

fn type_matches(actual: &str, expected: &str) -> bool {
    let (a_ref, a_ty) = match actual.strip_prefix('&') {
        Some(rest) => ("&", rest),
        None => ("", actual),
    };
    let (e_ref, e_ty) = match expected.strip_prefix('&') {
        Some(rest) => ("&", rest),
        None => ("", expected),
    };
    if a_ref != e_ref {
        return false;
    }
    let a_last = a_ty.rsplit("::").next().unwrap_or(a_ty);
    let e_last = e_ty.rsplit("::").next().unwrap_or(e_ty);
    a_last == e_last
}

fn check_return(sig: &FnSig, expected: Option<&str>, failures: &mut Vec<String>, label: &str) {
    match expected {
        None => {
            if let Some(ret) = &sig.ret
                && ret != "()"
            {
                failures.push(format!("{label}: expected no return value, found {ret:?}"));
            }
        }
        Some(expected) => match &sig.ret {
            Some(ret) if type_matches(ret, expected) => {}
            Some(ret) => failures.push(format!(
                "{label}: expected return {expected}, found {ret:?}"
            )),
            None => failures.push(format!("{label}: expected return {expected}, found none")),
        },
    }
}

fn expected_trait_methods(
    trait_name: &str,
) -> Vec<(&'static str, Vec<&'static str>, Option<&'static str>, bool)> {
    // (method, params, return, takes_mut_self)
    match trait_name {
        "EnvironmentBackend" => vec![
            ("alloc_env", vec![], Some("OperationResponse"), true),
            ("free_env", vec![], None, true),
            (
                "set_env_attr",
                vec!["SetEnvAttrRequest"],
                Some("OperationResponse"),
                true,
            ),
        ],
        "ConnectionBackend" => vec![
            ("alloc_connect", vec![], Some("OperationResponse"), true),
            (
                "connect",
                vec!["ConnectRequest"],
                Some("OperationResponse"),
                true,
            ),
            (
                "disconnect",
                vec!["DisconnectRequest"],
                Some("OperationResponse"),
                true,
            ),
            (
                "free_connect",
                vec!["FreeConnectRequest"],
                Some("OperationResponse"),
                true,
            ),
            ("connected_count", vec![], Some("usize"), false),
        ],
        "StatementBackend" => vec![
            (
                "prepare",
                vec!["PrepareRequest", "&CancelToken"],
                Some("OperationResponse"),
                true,
            ),
            (
                "execute",
                vec!["ExecuteRequest", "&CancelToken"],
                Some("OperationResponse"),
                true,
            ),
            (
                "exec_direct",
                vec!["ExecDirectRequest", "&CancelToken"],
                Some("OperationResponse"),
                true,
            ),
            (
                "fetch",
                vec!["FetchRequest", "&CancelToken"],
                Some("OperationResponse"),
                true,
            ),
            (
                "free_stmt",
                vec!["FreeStmtRequest"],
                Some("OperationResponse"),
                true,
            ),
            (
                "free_cursor",
                vec!["FreeCursorRequest"],
                Some("OperationResponse"),
                true,
            ),
            (
                "more_results",
                vec!["MoreResultsRequest", "&CancelToken"],
                Some("OperationResponse"),
                true,
            ),
            (
                "describe_param",
                vec!["DescribeParamRequest"],
                Some("DescribeParamResponse"),
                true,
            ),
        ],
        "CatalogBackend" => vec![
            (
                "get_tables",
                vec!["GetTablesRequest", "&CancelToken"],
                Some("OperationResponse"),
                true,
            ),
            (
                "get_columns",
                vec!["GetColumnsRequest", "&CancelToken"],
                Some("OperationResponse"),
                true,
            ),
            (
                "get_primary_keys",
                vec!["GetPrimaryKeysRequest", "&CancelToken"],
                Some("OperationResponse"),
                true,
            ),
            (
                "get_foreign_keys",
                vec!["GetForeignKeysRequest", "&CancelToken"],
                Some("OperationResponse"),
                true,
            ),
            (
                "get_statistics",
                vec!["GetStatisticsRequest", "&CancelToken"],
                Some("OperationResponse"),
                true,
            ),
            (
                "get_procedures",
                vec!["GetProceduresRequest", "&CancelToken"],
                Some("OperationResponse"),
                true,
            ),
            (
                "get_procedure_columns",
                vec!["GetProcedureColumnsRequest", "&CancelToken"],
                Some("OperationResponse"),
                true,
            ),
            (
                "get_table_privileges",
                vec!["GetTablePrivilegesRequest", "&CancelToken"],
                Some("OperationResponse"),
                true,
            ),
            (
                "get_column_privileges",
                vec!["GetColumnPrivilegesRequest", "&CancelToken"],
                Some("OperationResponse"),
                true,
            ),
            (
                "get_special_columns",
                vec!["GetSpecialColumnsRequest", "&CancelToken"],
                Some("OperationResponse"),
                true,
            ),
        ],
        "AttributeBackend" => vec![
            (
                "set_statement_attribute",
                vec!["SetAttributeRequest"],
                Some("AttributeResponse"),
                true,
            ),
            (
                "get_statement_attribute",
                vec!["GetAttributeRequest"],
                Some("AttributeResponse"),
                true,
            ),
            (
                "set_connection_attribute",
                vec!["SetAttributeRequest"],
                Some("AttributeResponse"),
                true,
            ),
            (
                "get_connection_attribute",
                vec!["GetAttributeRequest"],
                Some("AttributeResponse"),
                true,
            ),
        ],
        "InfoBackend" => vec![(
            "get_info",
            vec!["GetInfoRequest"],
            Some("GetInfoResponse"),
            true,
        )],
        "SetPosBackend" => vec![(
            "set_pos",
            vec!["SetPosRequest"],
            Some("OperationResponse"),
            true,
        )],
        "AuthRefreshBackend" => {
            vec![(
                "refresh_auth",
                vec!["RefreshAuthRequest"],
                Some("RefreshAuthResponse"),
                true,
            )]
        }
        "EnumerationBackend" => {
            vec![(
                "enumerate",
                vec!["EnumerateRequest"],
                Some("EnumerateResponse"),
                true,
            )]
        }
        "AuthConfigBackend" => {
            vec![(
                "auth_config",
                vec!["AuthConfigRequest"],
                Some("AuthConfigResponse"),
                true,
            )]
        }
        "TypeInfoBackend" => {
            vec![(
                "get_type_info",
                vec!["GetTypeInfoRequest", "&CancelToken"],
                Some("OperationResponse"),
                true,
            )]
        }
        "EndTranBackend" => vec![(
            "end_tran",
            vec!["EndTranRequest"],
            Some("OperationResponse"),
            true,
        )],
        _ => vec![],
    }
}

fn check_capability_traits(sources: &[Source], failures: &mut Vec<String>) {
    for trait_name in CAPABILITY_TRAITS {
        let mut declaration = None;
        for source in sources {
            let tokens = &source.tokens;
            let mut i = 0;
            while i + 1 < tokens.len() {
                if tokens[i] == "trait" && tokens[i + 1] == trait_name {
                    declaration = Some((source, i));
                    break;
                }
                i += 1;
            }
            if declaration.is_some() {
                break;
            }
        }
        let Some((source, index)) = declaration else {
            failures.push(format!("server src: missing `trait {trait_name}`"));
            continue;
        };
        let tokens = &source.tokens;
        if index == 0 || tokens[index - 1] != "pub" {
            failures.push(format!("server src: `{trait_name}` must be `pub`"));
        }
        let mut j = index + 2;
        while j < tokens.len() && tokens[j] != "{" {
            j += 1;
        }
        if j >= tokens.len() {
            failures.push(format!("server src: `{trait_name}` has no body"));
            continue;
        }
        let bounds = &tokens[index + 2..j];
        if !bounds.iter().any(|token| token == "Send") {
            failures.push(format!("server src: `{trait_name}` must be `Send`"));
        }
        let has_static = bounds
            .windows(2)
            .any(|window| window[0] == "'" && window[1] == "static");
        if !has_static {
            failures.push(format!("server src: `{trait_name}` must be `'static`"));
        }
        let Some(body) = find_trait_body(tokens, trait_name) else {
            failures.push(format!("server src: `{trait_name}` body not found"));
            continue;
        };
        if body.iter().any(|token| token == "type" || token == "const") {
            failures.push(format!(
                "server src: `{trait_name}` must not declare associated types or constants"
            ));
        }
        if body.iter().any(|token| token == "where") {
            failures.push(format!(
                "server src: `{trait_name}` must not use a where clause"
            ));
        }
        let mut k = 0;
        while k + 1 < body.len() {
            if body[k] == "fn" {
                if k + 2 < body.len() && body[k + 2] == "<" {
                    failures.push(format!(
                        "server src: `{trait_name}::{}` must not be generic",
                        body[k + 1]
                    ));
                }
                for forbidden in ["set_cancel", "exec_direct_with", "execute_with", "fetch_at"] {
                    if body[k + 1] == forbidden {
                        failures.push(format!(
                            "server src: `{trait_name}` must not declare `{forbidden}`"
                        ));
                    }
                }
                if body[k + 1].ends_with("_with") || body[k + 1].ends_with("_at") {
                    failures.push(format!(
                        "server src: `{trait_name}` must not declare duplicate `{}`",
                        body[k + 1]
                    ));
                }
            }
            k += 1;
        }
        let sigs = parse_fn_signatures_tokens(&body);
        let expected = expected_trait_methods(trait_name);
        let expected_names: BTreeSet<&str> = expected.iter().map(|(name, ..)| *name).collect();
        for name in sigs.keys() {
            if !expected_names.contains(name.as_str()) {
                failures.push(format!(
                    "server src: `{trait_name}` declares unexpected method `{name}`"
                ));
            }
        }
        for (name, params, ret, takes_mut) in expected {
            let label = format!("server src: `{trait_name}::{name}`");
            let Some(sig) = sigs.get(name) else {
                failures.push(format!("{label} is missing"));
                continue;
            };
            if sig.params.len() != params.len() {
                failures.push(format!(
                    "{label} must take {} parameters, found {:?}",
                    params.len(),
                    sig.params
                ));
            } else {
                for (actual, expected_ty) in sig.params.iter().zip(params.iter()) {
                    if !type_matches(actual, expected_ty) {
                        failures.push(format!(
                            "{label} parameter must be `{expected_ty}`, found `{actual}`"
                        ));
                    }
                }
            }
            check_return(sig, ret, failures, &label);
            let receiver = fn_receiver(&body, name).unwrap_or_default();
            let expected_receiver = if takes_mut { "&mutself" } else { "&self" };
            if receiver != expected_receiver {
                failures.push(format!(
                    "{label} must take `{}`, found `{receiver}`",
                    if takes_mut { "&mut self" } else { "&self" }
                ));
            }
        }
    }
}

fn derive_names_before(tokens: &[String], item_index: usize) -> BTreeSet<String> {
    let mut names = BTreeSet::new();
    let start = item_index.saturating_sub(60);
    let mut index = start;
    while index + 3 < item_index {
        if tokens[index] == "#"
            && tokens[index + 1] == "["
            && tokens[index + 2] == "derive"
            && tokens[index + 3] == "("
        {
            let mut end = index + 4;
            let mut depth = 1usize;
            while end < item_index && depth > 0 {
                if tokens[end] == "(" {
                    depth += 1;
                } else if tokens[end] == ")" {
                    depth -= 1;
                } else if depth == 1 && is_ident_start(tokens[end].as_bytes()[0]) {
                    names.insert(tokens[end].clone());
                }
                end += 1;
            }
        }
        index += 1;
    }
    names
}

fn has_test_fn(tokens: &[String], name: &str) -> bool {
    let mut i = 0;
    while i + 1 < tokens.len() {
        if tokens[i] == "fn" && tokens[i + 1] == name {
            let start = i.saturating_sub(40);
            let mut j = i;
            while j > start {
                j -= 1;
                if tokens[j] == "fn" {
                    break;
                }
                if tokens[j] == "test" && j >= 2 && tokens[j - 1] == "[" && tokens[j - 2] == "#" {
                    return true;
                }
            }
        }
        i += 1;
    }
    false
}

struct UseImport {
    name: String,
    is_pub: bool,
}

fn parse_use_tree(tokens: &[String], pos: &mut usize, is_pub: bool, out: &mut Vec<UseImport>) {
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
                    parse_use_tree(tokens, pos, is_pub, out);
                }
            }
            ":" => {
                *pos += 1;
            }
            "," | "}" | ";" => return,
            "as" => {
                *pos += 1;
                if *pos < tokens.len() {
                    out.push(UseImport {
                        name: tokens[*pos].clone(),
                        is_pub,
                    });
                    *pos += 1;
                }
                return;
            }
            "self" => {
                *pos += 1;
                return;
            }
            _ => {
                let ident = tokens[*pos].clone();
                *pos += 1;
                if *pos < tokens.len() && tokens[*pos] == ":" {
                    while *pos < tokens.len() && tokens[*pos] == ":" {
                        *pos += 1;
                    }
                    continue;
                }
                if *pos < tokens.len() && (tokens[*pos] == "{" || tokens[*pos] == "as") {
                    continue;
                }
                out.push(UseImport {
                    name: ident,
                    is_pub,
                });
                return;
            }
        }
    }
}

fn parse_pub_use_names(tokens: &[String]) -> BTreeSet<String> {
    let mut names = BTreeSet::new();
    let mut index = 0;
    while index < tokens.len() {
        if tokens[index] == "use" {
            let is_pub = index > 0 && tokens[index - 1] == "pub";
            let mut cursor = index + 1;
            let mut imports = Vec::new();
            parse_use_tree(tokens, &mut cursor, is_pub, &mut imports);
            for import in imports {
                if import.is_pub {
                    names.insert(import.name);
                }
            }
            while cursor < tokens.len() && tokens[cursor] != ";" {
                cursor += 1;
            }
            index = cursor + 1;
        } else {
            index += 1;
        }
    }
    names
}

fn check_router_types(sources: &[Source], failures: &mut Vec<String>) {
    // Router struct.
    let has_router_struct = sources
        .iter()
        .any(|source| has_sequence(&source.tokens, &["pub", "struct", "Router"]));
    if !has_router_struct {
        failures.push("server src: missing `pub struct Router`".to_string());
    }

    // Router implements SessionHandler with the three methods.
    let router_impls = impl_for_type(sources, Some("SessionHandler"), "Router");
    if router_impls.is_empty() {
        failures.push("server src: missing `impl SessionHandler for Router`".to_string());
    } else {
        let (_, block) = &router_impls[0];
        let sigs = parse_fn_signatures_tokens(&block.body);
        let expected = [
            (
                "call",
                vec!["Request", "CancelToken"],
                Some("SessionReply"),
                "&mutself",
            ),
            ("connected_count", vec![], Some("usize"), "&self"),
            ("close", vec![], None, "&mutself"),
        ];
        for (name, params, ret, receiver) in expected {
            let label = format!("server src: `impl SessionHandler for Router::{name}`");
            match sigs.get(name) {
                Some(sig) => {
                    if sig.params.len() != params.len()
                        || sig
                            .params
                            .iter()
                            .zip(params.iter())
                            .any(|(actual, expected_ty)| !type_matches(actual, expected_ty))
                    {
                        failures.push(format!(
                            "{label} must take {params:?}, found {:?}",
                            sig.params
                        ));
                    }
                    check_return(sig, ret, failures, &label);
                }
                None => failures.push(format!("{label} is missing")),
            }
            let actual_receiver = fn_receiver(&block.body, name).unwrap_or_default();
            if actual_receiver != receiver {
                failures.push(format!(
                    "{label} must take `{receiver}`, found `{actual_receiver}`"
                ));
            }
        }
    }

    // RouterBuilder struct and methods.
    let has_builder_struct = sources
        .iter()
        .any(|source| has_sequence(&source.tokens, &["pub", "struct", "RouterBuilder"]));
    if !has_builder_struct {
        failures.push("server src: missing `pub struct RouterBuilder`".to_string());
    }
    let builder_impls = impl_for_type(sources, None, "RouterBuilder");
    if builder_impls.is_empty() {
        failures.push("server src: missing inherent `impl RouterBuilder`".to_string());
    } else {
        let mut sigs = BTreeMap::new();
        let mut receivers = BTreeMap::new();
        for (_, block) in &builder_impls {
            for (name, sig) in parse_fn_signatures_tokens(&block.body) {
                receivers.insert(
                    name.clone(),
                    fn_receiver(&block.body, &name).unwrap_or_default(),
                );
                sigs.insert(name, sig);
            }
        }
        let expected_builders = [
            ("new", "Capabilities"),
            ("environment", "EnvironmentBackend"),
            ("connection", "ConnectionBackend"),
            ("statement", "StatementBackend"),
            ("catalog", "CatalogBackend"),
            ("attributes", "AttributeBackend"),
            ("info", "InfoBackend"),
            ("set_pos", "SetPosBackend"),
            ("auth_refresh", "AuthRefreshBackend"),
            ("enumeration", "EnumerationBackend"),
            ("auth_config", "AuthConfigBackend"),
            ("type_info", "TypeInfoBackend"),
            ("end_tran", "EndTranBackend"),
        ];
        for (name, ty) in expected_builders {
            match sigs.get(name) {
                Some(sig) => {
                    if name == "new" {
                        if sig.params.len() != 1 || !type_matches(&sig.params[0], ty) {
                            failures.push(format!(
                                "server src: `RouterBuilder::new` must take `{ty}`, found {:?}",
                                sig.params
                            ));
                        }
                    } else {
                        if sig.params.len() != 1
                            || !sig.params[0].contains("impl")
                            || !sig.params[0].contains(ty)
                        {
                            failures.push(format!(
                                "server src: `RouterBuilder::{name}` must take `impl {ty}`, found {:?}",
                                sig.params
                            ));
                        }
                        if !sig
                            .ret
                            .as_deref()
                            .is_some_and(|ret| ret == "Self" || ret.contains("RouterBuilder"))
                        {
                            failures.push(format!(
                                "server src: `RouterBuilder::{name}` must return `Self`, found {:?}",
                                sig.ret
                            ));
                        }
                        let receiver = receivers.get(name).map(String::as_str).unwrap_or("");
                        if receiver != "self" && receiver != "mutself" {
                            failures.push(format!(
                                "server src: `RouterBuilder::{name}` must take `self` by value, found `{receiver}`"
                            ));
                        }
                    }
                }
                None => failures.push(format!("server src: missing `RouterBuilder::{name}`")),
            }
        }
        match sigs.get("build") {
            Some(sig) => {
                if !sig.params.is_empty() {
                    failures.push(
                        "server src: `RouterBuilder::build` must take no parameters".to_string(),
                    );
                }
                let ret = sig.ret.as_deref().unwrap_or("");
                if !ret.contains("Result")
                    || !ret.contains("Router")
                    || !ret.contains("RouterError")
                {
                    failures.push(format!(
                        "server src: `RouterBuilder::build` must return `Result<Router, RouterError>`, found {ret:?}"
                    ));
                }
            }
            None => failures.push("server src: missing `RouterBuilder::build`".to_string()),
        }
    }

    // Capabilities struct and public fields.
    let capabilities = sources.iter().find_map(|source| {
        find_struct_body(&source.tokens, "Capabilities").map(|body| (source, body))
    });
    match capabilities {
        Some((source, body)) => {
            let has_pub = has_sequence(&source.tokens, &["pub", "struct", "Capabilities"]);
            if !has_pub {
                failures.push("server src: `Capabilities` must be `pub`".to_string());
            }
            let fields = parse_struct_fields_vis(&body);
            let expected: BTreeSet<&str> = CAPABILITIES_FIELDS.iter().copied().collect();
            for field in CAPABILITIES_FIELDS {
                match fields.get(field) {
                    Some((true, ty)) => {
                        if field.starts_with("supports_") && ty != "bool" {
                            failures.push(format!(
                                "server src: `Capabilities::{field}` must be `bool`, found `{ty}`"
                            ));
                        }
                        if field == "implementation" && ty != "String" {
                            failures.push(format!(
                                "server src: `Capabilities::implementation` must be `String`, found `{ty}`"
                            ));
                        }
                        if field == "unimplemented_functions" && !ty.contains("String") {
                            failures.push(format!(
                                "server src: `Capabilities::unimplemented_functions` must be `Vec<String>`, found `{ty}`"
                            ));
                        }
                        if field == "get_info_values" && !ty.contains("GetInfoValue") {
                            failures.push(format!(
                                "server src: `Capabilities::get_info_values` must hold `GetInfoValue`, found `{ty}`"
                            ));
                        }
                    }
                    Some((false, _)) => {
                        failures.push(format!("server src: `Capabilities::{field}` must be `pub`"));
                    }
                    None => {
                        failures.push(format!("server src: missing `Capabilities::{field}`"));
                    }
                }
            }
            for field in fields.keys() {
                if !expected.contains(field.as_str()) {
                    failures.push(format!(
                        "server src: unexpected `Capabilities::{field}` (hello mapping contract)"
                    ));
                }
            }
        }
        None => failures.push("server src: missing `pub struct Capabilities`".to_string()),
    }

    // RouterError enum, derives, Display and Error.
    let mut error_found = None;
    for source in sources {
        let tokens = &source.tokens;
        if let Some(index) = tokens
            .windows(2)
            .position(|window| window[0] == "enum" && window[1] == "RouterError")
        {
            error_found = Some((source, index));
            break;
        }
    }
    match error_found {
        Some((source, index)) => {
            let tokens = &source.tokens;
            if index == 0 || tokens[index - 1] != "pub" {
                failures.push("server src: `RouterError` must be `pub`".to_string());
            }
            let derives = derive_names_before(tokens, index);
            for required in ["Debug", "Clone", "PartialEq", "Eq"] {
                if !derives.contains(required) {
                    failures.push(format!(
                        "server src: `RouterError` must derive `{required}`"
                    ));
                }
            }
            match find_enum_variants(tokens, "RouterError") {
                Some(variants) => {
                    if variants.get("MissingCapability").map(String::as_str) != Some("&'staticstr")
                    {
                        failures.push(
                            "server src: `RouterError::MissingCapability` must carry `&'static str`"
                                .to_string(),
                        );
                    }
                }
                None => failures.push("server src: `RouterError` variants not found".to_string()),
            }
        }
        None => failures.push("server src: missing `pub enum RouterError`".to_string()),
    }
    if impl_for_type(sources, Some("Display"), "RouterError").is_empty() {
        failures.push("server src: missing `impl Display for RouterError`".to_string());
    }
    if impl_for_type(sources, Some("Error"), "RouterError").is_empty() {
        failures.push("server src: missing `impl Error for RouterError`".to_string());
    }
    let display_message = sources
        .iter()
        .any(|source| source.raw.contains("missing required capability: "));
    if !display_message {
        failures.push(
            "server src: `RouterError` Display must say `missing required capability: <slot>`"
                .to_string(),
        );
    }

    // Shared<B>.
    let shared_source = sources
        .iter()
        .find(|source| find_struct_body(&source.tokens, "Shared").is_some());
    match shared_source {
        Some(source) => {
            if !has_sequence(&source.tokens, &["pub", "struct", "Shared"]) {
                failures.push("server src: `Shared` must be `pub`".to_string());
            }
            let body = find_struct_body(&source.tokens, "Shared").unwrap_or_default();
            let body_tokens = body.join(" ");
            if !body_tokens.contains("Arc") || !body_tokens.contains("Mutex") {
                failures.push("server src: `Shared<B>` must hold `Arc<Mutex<B>>`".to_string());
            }
            let shared_impls = impl_for_type(sources, None, "Shared");
            if shared_impls.is_empty() {
                failures.push("server src: missing inherent `impl<B> Shared<B>`".to_string());
            } else {
                let mut has_new = false;
                for (_, block) in &shared_impls {
                    let sigs = parse_fn_signatures_tokens(&block.body);
                    if let Some(sig) = sigs.get("new") {
                        has_new = true;
                        if sig.params.len() != 1 || !type_matches(&sig.params[0], "B") {
                            failures.push(format!(
                                "server src: `Shared::new` must take `B`, found {:?}",
                                sig.params
                            ));
                        }
                    }
                }
                if !has_new {
                    failures.push("server src: missing `Shared::new`".to_string());
                }
            }
            let clone_impls = impl_for_type(sources, Some("Clone"), "Shared");
            match clone_impls.first() {
                Some((_, block)) => {
                    let before_for = match header_for_index(&block.header) {
                        Some(index) => &block.header[..index],
                        None => &block.header[..],
                    };
                    let clone_count = before_for
                        .iter()
                        .filter(|token| token.as_str() == "Clone")
                        .count();
                    if clone_count != 1 {
                        failures.push(
                            "server src: `impl Clone for Shared<B>` must not require `B: Clone`"
                                .to_string(),
                        );
                    }
                }
                None => failures.push("server src: missing `impl Clone for Shared<B>`".to_string()),
            }
            for trait_name in CAPABILITY_TRAITS {
                let impls = impl_for_type(sources, Some(trait_name), "Shared");
                let matching = impls.iter().any(|(_, block)| {
                    let for_index = header_for_index(&block.header).unwrap_or(block.header.len());
                    let before = &block.header[..for_index];
                    before
                        .iter()
                        .filter(|token| token.as_str() == trait_name)
                        .count()
                        >= 2
                });
                if !matching {
                    failures.push(format!(
                        "server src: missing `impl {trait_name} for Shared<B>` with `B: {trait_name}`"
                    ));
                }
            }
            if !has_sequence(&source.tokens, &["unwrap_or_else"])
                || !has_sequence(&source.tokens, &["into_inner"])
            {
                failures.push(
                    "server src: `Shared<B>` must recover mutex poisoning with `unwrap_or_else(|poisoned| poisoned.into_inner())`"
                        .to_string(),
                );
            }
        }
        None => failures.push("server src: missing `pub struct Shared<B>`".to_string()),
    }

    // RouterSessionFactory.
    let factory_source = sources
        .iter()
        .find(|source| find_struct_body(&source.tokens, "RouterSessionFactory").is_some());
    match factory_source {
        Some(source) => {
            if !has_sequence(&source.tokens, &["pub", "struct", "RouterSessionFactory"]) {
                failures.push("server src: `RouterSessionFactory` must be `pub`".to_string());
            }
            let factory_impls = impl_for_type(sources, None, "RouterSessionFactory");
            let has_new = factory_impls
                .iter()
                .any(|(_, block)| parse_fn_signatures_tokens(&block.body).contains_key("new"));
            if !has_new {
                failures.push("server src: missing `RouterSessionFactory::new`".to_string());
            }
            let session_factory =
                impl_for_type(sources, Some("SessionFactory"), "RouterSessionFactory");
            match session_factory.first() {
                Some((_, block)) => {
                    let type_ok = has_sequence(&block.body, &["type", "Session", "=", "Router"]);
                    if !type_ok {
                        failures.push(
                            "server src: `impl SessionFactory for RouterSessionFactory` must declare `type Session = Router`"
                                .to_string(),
                        );
                    }
                    let sigs = parse_fn_signatures_tokens(&block.body);
                    match sigs.get("create") {
                        Some(sig) => {
                            if !sig.params.is_empty() {
                                failures.push(
                                    "server src: `RouterSessionFactory::create` must take no parameters"
                                        .to_string(),
                                );
                            }
                            let ret = sig.ret.as_deref().unwrap_or("");
                            if !ret.contains("Result") || !ret.contains("String") {
                                failures.push(format!(
                                    "server src: `RouterSessionFactory::create` must return `Result<Router, String>`, found {ret:?}"
                                ));
                            }
                        }
                        None => failures.push(
                            "server src: `RouterSessionFactory` must implement `SessionFactory::create`"
                                .to_string(),
                        ),
                    }
                    if !has_sequence(&block.body, &["to_string"]) {
                        failures.push(
                            "server src: `RouterSessionFactory::create` must map `RouterError` with `to_string()`"
                                .to_string(),
                        );
                    }
                }
                None => failures.push(
                    "server src: missing `impl SessionFactory for RouterSessionFactory`"
                        .to_string(),
                ),
            }
            for token in ["Fn", "RouterError", "Send", "Sync", "'", "static"] {
                if !source.tokens.iter().any(|actual| actual == token) {
                    failures.push(format!(
                        "server src: `RouterSessionFactory<F>` bounds must mention `{token}`"
                    ));
                }
            }
        }
        None => {
            failures.push("server src: missing `pub struct RouterSessionFactory<F>`".to_string())
        }
    }

    // lib.rs re-exports.
    let lib_path = repo_root().join("crates/flex-odbc-server/src/lib.rs");
    match read_normalized(&lib_path) {
        Ok(raw) => {
            let tokens = tokenize(&strip_test_code(&strip_rust_comments_and_strings(&raw)));
            let names = parse_pub_use_names(&tokens);
            for required in LIB_REEXPORTS {
                if !names.contains(required) {
                    failures.push(format!(
                        "server src/lib.rs: `{required}` must be publicly re-exported"
                    ));
                }
            }
        }
        Err(error) => failures.push(error),
    }
}

fn parse_proto_message_fields(text: &str, message: &str) -> Vec<String> {
    let mut fields = Vec::new();
    let mut in_message = false;
    let mut depth = 0usize;
    for line in text.lines() {
        let line = match line.split_once("//") {
            Some((before, _)) => before,
            None => line,
        };
        let trimmed = line.trim();
        if !in_message {
            if trimmed.starts_with("message ")
                && trimmed.contains(message)
                && trimmed.ends_with('{')
            {
                in_message = true;
                depth = 1;
            }
            continue;
        }
        for ch in trimmed.chars() {
            match ch {
                '{' => depth += 1,
                '}' => depth = depth.saturating_sub(1),
                _ => {}
            }
        }
        if trimmed == "}" && depth == 0 {
            break;
        }
        if depth != 1 {
            continue;
        }
        if trimmed.starts_with("reserved")
            || trimmed.starts_with("oneof")
            || trimmed.starts_with("message")
            || trimmed.starts_with("enum")
        {
            continue;
        }
        if let Some(eq) = trimmed.find('=') {
            let before = trimmed[..eq].trim();
            if let Some(name) = before.split_whitespace().last()
                && !name.is_empty()
            {
                fields.push(name.to_string());
            }
        }
    }
    fields
}

fn parse_proto_oneof_variants(text: &str, message: &str, oneof: &str) -> Vec<String> {
    let mut variants = Vec::new();
    let mut in_message = false;
    let mut message_depth = 0usize;
    let mut in_oneof = false;
    let mut oneof_depth = 0usize;
    for line in text.lines() {
        let line = match line.split_once("//") {
            Some((before, _)) => before,
            None => line,
        };
        let trimmed = line.trim();
        if !in_message {
            let header = trimmed
                .strip_prefix("message ")
                .and_then(|rest| rest.split_whitespace().next());
            if header == Some(message) && trimmed.ends_with('{') {
                in_message = true;
                message_depth = 1;
            }
            continue;
        }
        if !in_oneof {
            if trimmed.starts_with("oneof ") && trimmed.contains(oneof) && trimmed.ends_with('{') {
                in_oneof = true;
                oneof_depth = 1;
                continue;
            }
            for ch in trimmed.chars() {
                match ch {
                    '{' => message_depth += 1,
                    '}' => message_depth = message_depth.saturating_sub(1),
                    _ => {}
                }
            }
            if message_depth == 0 {
                break;
            }
            continue;
        }
        for ch in trimmed.chars() {
            match ch {
                '{' => oneof_depth += 1,
                '}' => oneof_depth = oneof_depth.saturating_sub(1),
                _ => {}
            }
        }
        if oneof_depth == 0 {
            in_oneof = false;
            continue;
        }
        if oneof_depth != 1 || trimmed.is_empty() || trimmed.starts_with("//") {
            continue;
        }
        let tokens: Vec<&str> = trimmed.split_whitespace().collect();
        if tokens.len() >= 3 && tokens[2] == "=" {
            variants.push(tokens[1].to_string());
        }
    }
    variants
}

fn parse_message_field_names(text: &str, message: &str) -> Vec<String> {
    parse_proto_message_fields(text, message)
}

fn find_router_source(sources: &[Source]) -> Option<&Source> {
    impl_for_type(sources, Some("SessionHandler"), "Router")
        .first()
        .map(|(source, _)| *source)
}

fn router_call_body(sources: &[Source]) -> Option<(Source, Vec<String>)> {
    let (source, block) = impl_for_type(sources, Some("SessionHandler"), "Router")
        .into_iter()
        .next()?;
    let (start, end) = find_fn_body_range(&block.body, "call")?;
    Some((source.clone(), block.body[start..end].to_vec()))
}

fn pascal_case(snake: &str) -> String {
    let mut out = String::with_capacity(snake.len());
    for part in snake.split('_') {
        let mut chars = part.chars();
        if let Some(first) = chars.next() {
            out.push(first.to_ascii_uppercase());
            out.extend(chars);
        }
    }
    out
}

fn check_router_call_arms(tokens: &[String], failures: &mut Vec<String>) {
    let mut match_bodies = Vec::new();
    let mut i = 0;
    while i < tokens.len() {
        if tokens[i] != "match" {
            i += 1;
            continue;
        }
        let mut j = i + 1;
        let mut angle = 0usize;
        let mut paren = 0usize;
        let mut bracket = 0usize;
        let mut brace = None;
        while j < tokens.len() {
            match tokens[j].as_str() {
                "<" => angle += 1,
                ">" => angle = angle.saturating_sub(1),
                "(" => paren += 1,
                ")" => paren = paren.saturating_sub(1),
                "[" => bracket += 1,
                "]" => bracket = bracket.saturating_sub(1),
                "{" if angle == 0 && paren == 0 && bracket == 0 => {
                    brace = Some(j);
                    break;
                }
                _ => {}
            }
            j += 1;
        }
        let Some(brace) = brace else {
            i += 1;
            continue;
        };
        let scrutinee = &tokens[i + 1..brace];
        let Some(end) = matching_close(tokens, brace, "{", "}") else {
            i += 1;
            continue;
        };
        if scrutinee.iter().any(|token| token == "body") {
            let arms = &tokens[brace + 1..end];
            if arms.iter().any(|token| token == "Body") {
                match_bodies.push(arms.to_vec());
            }
        }
        i = end + 1;
    }
    let Some(arms) = match_bodies.first() else {
        failures.push(
            "server src: the Router must `match` on the request body and match `request::Body`"
                .to_string(),
        );
        return;
    };
    for variant in REQUEST_BODY_VARIANTS {
        let rust_variant = pascal_case(variant);
        let present = arms.windows(4).any(|window| {
            window[0] == "Body"
                && window[1] == ":"
                && window[2] == ":"
                && window[3] == rust_variant.as_str()
        });
        if !present {
            failures.push(format!(
                "server src: the Router dispatch must match `request::Body::{rust_variant}`"
            ));
        }
    }
    // No wildcard/non-Body arm: walk top-level arms.
    let mut arm_start = 0usize;
    let mut index = 0;
    while index < arms.len() {
        if arms[index] == "=" && index + 1 < arms.len() && arms[index + 1] == ">" {
            let pattern = &arms[arm_start..index];
            if pattern.iter().all(|token| token != "Body") {
                failures.push(format!(
                    "server src: the Router dispatch has a non-Body/wildcard match arm: {}",
                    pattern.join(" ")
                ));
            }
            let mut k = index + 2;
            if k < arms.len() && arms[k] == "{" {
                if let Some(end) = matching_close(arms, k, "{", "}") {
                    k = end + 1;
                }
            } else {
                let mut local_depth = 0usize;
                while k < arms.len() {
                    match arms[k].as_str() {
                        "(" | "[" | "{" => local_depth += 1,
                        ")" | "]" | "}" => local_depth = local_depth.saturating_sub(1),
                        "," if local_depth == 0 => break,
                        _ => {}
                    }
                    k += 1;
                }
            }
            if k < arms.len() && arms[k] == "," {
                k += 1;
            }
            arm_start = k;
            index = k;
            continue;
        }
        index += 1;
    }
}

fn check_router_envelope(sources: &[Source], failures: &mut Vec<String>) {
    let Some((router_source, _call_body)) = router_call_body(sources) else {
        failures.push("server src: Router::call body not found".to_string());
        return;
    };
    check_router_call_arms(&router_source.tokens, failures);

    for method in ROUTER_CALL_METHODS {
        if !has_sequence(&router_source.tokens, &[method, "("]) {
            failures.push(format!(
                "server src: the Router must dispatch to capability method `{method}`"
            ));
        }
    }
    for variant in RESPONSE_BODY_VARIANTS {
        if !has_sequence(
            &router_source.tokens,
            &["response", ":", ":", "Body", ":", ":", variant],
        ) {
            failures.push(format!(
                "server src: the Router must produce `response::Body::{variant}`"
            ));
        }
    }
    if !router_source
        .tokens
        .iter()
        .any(|token| token == "EnumerateResponse")
    {
        failures.push(
            "server src: the Router must answer absent enumeration with `EnumerateResponse`"
                .to_string(),
        );
    }
    let raw = &router_source.raw;
    for needle in [
        "\"08001\"",
        "unsupported protocol version",
        "request had no body",
        "\"HYC00\"",
        "the sidecar does not support ",
        "\"HY092\"",
        "unsupported attribute scope",
        "the sidecar does not support cancellation",
    ] {
        if !raw.contains(needle) {
            failures.push(format!("server src: Router envelope must contain {needle}"));
        }
    }
    if !router_source
        .tokens
        .iter()
        .any(|token| token == "request_id")
    {
        failures.push("server src: the Router must echo `request_id`".to_string());
    }
    if !router_source
        .tokens
        .iter()
        .any(|token| token == "protocol_version")
    {
        failures.push("server src: the Router must set `protocol_version`".to_string());
    }

    // Router does not authorize.
    for forbidden in ["authorization", "governed_operation", "request_context"] {
        if router_source.tokens.iter().any(|token| token == forbidden) {
            failures.push(format!(
                "server src: the Router must not reference `{forbidden}` (authorization stays in service.rs)"
            ));
        }
    }
    if has_sequence(&router_source.tokens, &["Operation", ":", ":", "of"]) {
        failures.push(
            "server src: the Router must not call `Operation::of` (authorization stays in service.rs)"
                .to_string(),
        );
    }

    // Router::close calls free_env; connected_count delegates.
    let (_, router_block) = impl_for_type(sources, Some("SessionHandler"), "Router")
        .into_iter()
        .next()
        .unwrap_or_else(|| unreachable!("checked above"));
    if let Some((start, end)) = find_fn_body_range(&router_block.body, "close") {
        let close_body = &router_block.body[start..end];
        if !has_sequence(close_body, &["free_env", "("]) {
            failures.push("server src: `Router::close` must call `free_env`".to_string());
        }
    } else {
        failures.push("server src: `Router::close` body not found".to_string());
    }
    if let Some((start, end)) = find_fn_body_range(&router_block.body, "connected_count") {
        let count_body = &router_block.body[start..end];
        if !has_sequence(count_body, &["connected_count", "("]) {
            failures.push(
                "server src: `Router::connected_count` must delegate to `ConnectionBackend::connected_count`"
                    .to_string(),
            );
        }
    } else {
        failures.push("server src: `Router::connected_count` body not found".to_string());
    }

    // service.rs remains authoritative.
    let service_path = repo_root().join("crates/flex-odbc-server/src/service.rs");
    match read_normalized(&service_path) {
        Ok(raw) => {
            let tokens = tokenize(&strip_test_code(&strip_rust_comments_and_strings(&raw)));
            for required in [
                "PROTOCOL_VERSION",
                "FailedPrecondition",
                "InvalidArgument",
                "begin_hello",
                "governed_operation",
                "request_context",
                "advertise_cancel",
            ] {
                if !tokens.iter().any(|token| token == required) {
                    failures.push(format!(
                        "server src/service.rs: must keep `{required}` (stays authoritative)"
                    ));
                }
            }
            if !raw.contains("\"HY008\"") {
                failures.push(
                    "server src/service.rs: must keep cancel `HY008` interception".to_string(),
                );
            }
        }
        Err(error) => failures.push(error),
    }
}

fn impls_with_trait<'a>(sources: &'a [Source], trait_name: &str) -> Vec<(&'a Source, ImplBlock)> {
    let mut found = Vec::new();
    for source in sources {
        for block in all_impl_blocks(&source.tokens) {
            let Some(for_index) = header_for_index(&block.header) else {
                continue;
            };
            if block.header[..for_index]
                .iter()
                .any(|token| token == trait_name)
            {
                found.push((source, block));
            }
        }
    }
    found
}

fn check_sample_migration(sources: &[Source], failures: &mut Vec<String>) {
    let tokens = all_non_test_tokens(sources);
    let full_tokens = all_full_tokens(sources);
    for forbidden in [
        "RequestRouter",
        "set_cancel",
        "exec_direct_with",
        "execute_with",
        "fetch_at",
    ] {
        if tokens.iter().any(|token| token == forbidden) {
            failures.push(format!(
                "rust sample: `{forbidden}` must be removed in the Router migration"
            ));
        }
    }
    if has_sequence(&tokens, &["trait", "Backend"]) {
        failures.push("rust sample: `trait Backend` must be removed".to_string());
    }
    if tokens.iter().any(|token| token == "Backend") {
        failures.push("rust sample: the `Backend` trait name must be removed".to_string());
    }
    for source in sources {
        for block in all_impl_blocks(&source.tokens) {
            if block.header.iter().any(|token| token == "SessionHandler")
                && header_for_index(&block.header).is_some()
            {
                failures.push(format!(
                    "rust sample: {} must not implement `SessionHandler`; use the SDK `Router`",
                    source.path.display()
                ));
            }
        }
    }
    for trait_name in SAMPLE_REQUIRED_TRAITS {
        let all_impls = impls_with_trait(sources, trait_name);
        if all_impls.is_empty() {
            failures.push(format!(
                "rust sample: missing `impl {trait_name} for ...` (CsvBackend or a sample type)"
            ));
            continue;
        }
        let bodies: Vec<&[String]> = all_impls
            .iter()
            .map(|(_, block)| block.body.as_slice())
            .collect();
        let expected: Vec<&str> = match trait_name {
            "EnvironmentBackend" => vec!["alloc_env", "free_env", "set_env_attr"],
            "ConnectionBackend" => {
                vec![
                    "alloc_connect",
                    "connect",
                    "disconnect",
                    "free_connect",
                    "connected_count",
                ]
            }
            "StatementBackend" => vec![
                "prepare",
                "execute",
                "exec_direct",
                "fetch",
                "free_stmt",
                "free_cursor",
                "more_results",
                "describe_param",
            ],
            "CatalogBackend" => CATALOG_METHODS.to_vec(),
            "AttributeBackend" => vec![
                "set_statement_attribute",
                "get_statement_attribute",
                "set_connection_attribute",
                "get_connection_attribute",
            ],
            "InfoBackend" => vec!["get_info"],
            "SetPosBackend" => vec!["set_pos"],
            "AuthRefreshBackend" => vec!["refresh_auth"],
            "AuthConfigBackend" => vec!["auth_config"],
            "TypeInfoBackend" => vec!["get_type_info"],
            "BulkBackend" => vec!["bulk"],
            _ => vec![],
        };
        for method in expected {
            let present = bodies
                .iter()
                .any(|body| has_sequence(body, &["fn", method]));
            if !present {
                failures.push(format!(
                    "rust sample: `impl {trait_name}` must implement `fn {method}`"
                ));
            }
        }
    }
    for trait_name in SAMPLE_FORBIDDEN_TRAITS {
        if !impls_with_trait(sources, trait_name).is_empty() {
            failures.push(format!(
                "rust sample: must not implement `{trait_name}` (intentional capability gaps)"
            ));
        }
    }
    for required in ["Shared", "RouterBuilder", "Capabilities", "Router"] {
        if !tokens.iter().any(|token| token == required) {
            failures.push(format!(
                "rust sample: must use `{required}` in the Router wiring"
            ));
        }
    }
    let has_factory = tokens.iter().any(|token| token == "RouterSessionFactory")
        || has_sequence(&tokens, &["type", "Session", "=", "Router"])
        || has_sequence(&tokens, &["Session", "=", "Router"]);
    if !has_factory {
        failures.push(
            "rust sample: `SessionFactory` must return `Router` or use `RouterSessionFactory`"
                .to_string(),
        );
    }
    if !has_sequence(&tokens, &["CancelFlag", ":", ":", "new"]) {
        failures.push(
            "rust sample: scanning methods must convert `&CancelToken` via `CancelFlag::new`"
                .to_string(),
        );
    }
    if !tokens.iter().any(|token| token == "CancelToken") {
        failures.push("rust sample: capability methods must take `&CancelToken`".to_string());
    }
    let grpc_source = sources
        .iter()
        .find(|source| source.path.file_name().and_then(|name| name.to_str()) == Some("grpc.rs"));
    match grpc_source {
        Some(source) => {
            if !source.tokens.iter().any(|token| token == "Router") {
                failures.push(
                    "rust sample: grpc.rs must wire the session through `Router`".to_string(),
                );
            }
        }
        None => failures.push("rust sample: grpc.rs not found".to_string()),
    }
    // Required sample tests.
    for name in SAMPLE_TESTS {
        if !has_test_fn(&full_tokens, name) {
            failures.push(format!("rust sample: missing required `#[test] fn {name}`"));
        }
    }
    if full_tokens.windows(2).any(|window| {
        window[0] == "fn" && window[1] == "enumerate_request_is_refused_as_unsupported"
    }) {
        failures.push(
            "rust sample: the old `enumerate_request_is_refused_as_unsupported` test must be renamed"
                .to_string(),
        );
    }
    for advertised in ["supports_set_pos", "supports_bulk_operations"] {
        if !sources.iter().any(|source| source.raw.contains(advertised)) {
            failures.push(format!(
                "rust sample: the hello test must assert the advertised `{advertised}` capability"
            ));
        }
    }
    if !full_tokens.iter().any(|token| token == "EnumerateResponse") {
        failures.push(
            "rust sample: the updated enumerate test must assert the `EnumerateResponse` shape"
                .to_string(),
        );
    }
}

fn markdown_section(text: &str, start_prefix: &str, stop_prefix: &str) -> Option<String> {
    let mut section = String::new();
    let mut inside = false;
    for line in text.lines() {
        if !inside {
            if line.trim_start().starts_with(start_prefix) {
                inside = true;
                section.push_str(line);
                section.push('\n');
            }
            continue;
        }
        if line.trim_start().starts_with(stop_prefix) {
            break;
        }
        section.push_str(line);
        section.push('\n');
    }
    if inside { Some(section) } else { None }
}

fn section_has_tokens(section: &str, names: &[&str]) -> Vec<String> {
    let tokens = tokenize(section);
    let set: BTreeSet<&str> = tokens.iter().map(String::as_str).collect();
    names
        .iter()
        .filter(|name| !set.contains(*name))
        .map(|name| (*name).to_string())
        .collect()
}

fn check_docs(root: &Path, failures: &mut Vec<String>) {
    let guide_path = root.join("docs/developer/sidecar-guide.md");
    match read_normalized(&guide_path) {
        Ok(text) => {
            let section = markdown_section(&text, "# 12.", "# 13.")
                .or_else(|| markdown_section(&text, "## 12.", "## 13."));
            match section {
                Some(section) => {
                    let required = [
                        "Router",
                        "RouterBuilder",
                        "Capabilities",
                        "Shared",
                        "RouterSessionFactory",
                        "RouterError",
                        "EnvironmentBackend",
                        "ConnectionBackend",
                        "StatementBackend",
                        "CatalogBackend",
                        "AttributeBackend",
                        "InfoBackend",
                        "SetPosBackend",
                        "AuthRefreshBackend",
                        "EnumerationBackend",
                        "AuthConfigBackend",
                        "TypeInfoBackend",
                        "EndTranBackend",
                        "SessionHandler",
                        "SessionFactory",
                    ];
                    for missing in section_has_tokens(&section, &required) {
                        failures.push(format!(
                            "docs/developer/sidecar-guide.md §12: must mention `{missing}`"
                        ));
                    }
                }
                None => failures
                    .push("docs/developer/sidecar-guide.md: §12 section not found".to_string()),
            }
        }
        Err(error) => failures.push(error),
    }
    let deploy_path = root.join("docs/developer/grpc-deployment.md");
    match read_normalized(&deploy_path) {
        Ok(text) => match markdown_section(&text, "## Server side", "## ") {
            Some(section) => {
                let required = [
                    "Router",
                    "RouterBuilder",
                    "Capabilities",
                    "Shared",
                    "RouterSessionFactory",
                    "EnvironmentBackend",
                    "ConnectionBackend",
                    "StatementBackend",
                    "SessionHandler",
                    "SessionFactory",
                ];
                for missing in section_has_tokens(&section, &required) {
                    failures.push(format!(
                        "docs/developer/grpc-deployment.md §Server side: must mention `{missing}`"
                    ));
                }
            }
            None => failures.push(
                "docs/developer/grpc-deployment.md: `## Server side` section not found".to_string(),
            ),
        },
        Err(error) => failures.push(error),
    }
    let adr_path = root.join("docs/adr/0023-server-sdk-router.md");
    match read_normalized(&adr_path) {
        Ok(text) => {
            let proposed = text
                .lines()
                .take(12)
                .any(|line| line.contains("- **Status:** Proposed"));
            if !proposed {
                failures.push(
                    "docs/adr/0023-server-sdk-router.md: Status must stay `Proposed`".to_string(),
                );
            }
        }
        Err(error) => failures.push(error),
    }
}

fn check_deferred(root: &Path, failures: &mut Vec<String>) {
    let open_path = root.join("docs/deferred/open.md");
    let mut open_count: Option<usize> = None;
    match read_normalized(&open_path) {
        Ok(text) => {
            if text.contains("DEF-2026-12-18-server-sdk-router-adr") {
                failures.push(
                    "docs/deferred/open.md: DEF-2026-12-18-server-sdk-router-adr must be removed"
                        .to_string(),
                );
            }
            open_count = Some(
                text.lines()
                    .filter(|line| line.starts_with("### DEF-"))
                    .count(),
            );
        }
        Err(error) => failures.push(error),
    }
    let archive_path = root.join("docs/deferred/archive/2026-12.md");
    match read_normalized(&archive_path) {
        Ok(text) => {
            let lines: Vec<&str> = text.lines().collect();
            let heading_index = lines
                .iter()
                .position(|line| line.contains("DEF-2026-12-18-server-sdk-router-adr"));
            match heading_index {
                Some(index) => {
                    let heading = lines[index];
                    if !heading.contains("resolved (") || heading.trim_end().ends_with("open") {
                        failures.push(
                            "docs/deferred/archive/2026-12.md: DEF-2026-12-18-server-sdk-router-adr heading must be `resolved (...)`"
                                .to_string(),
                        );
                    }
                    let mut entry = String::new();
                    for line in lines.iter().skip(index + 1) {
                        if line.starts_with("### ") || line.starts_with("## ") {
                            break;
                        }
                        entry.push_str(line);
                        entry.push('\n');
                    }
                    if !entry.contains("Resolved:") {
                        failures.push(
                            "docs/deferred/archive/2026-12.md: DEF-2026-12-18-server-sdk-router-adr must have a `Resolved:` bullet"
                                .to_string(),
                        );
                    }
                }
                None => failures.push(
                    "docs/deferred/archive/2026-12.md: DEF-2026-12-18-server-sdk-router-adr entry not found"
                        .to_string(),
                ),
            }
        }
        Err(error) => failures.push(error),
    }
    let deferred_path = root.join("docs/deferred.md");
    match read_normalized(&deferred_path) {
        Ok(text) => {
            let count_line = text.lines().find_map(|line| {
                let rest = line.strip_prefix("Open items: ")?;
                let value = rest.strip_suffix(" in `docs/deferred/open.md`.")?;
                Some(value.trim().to_string())
            });
            match count_line {
                Some(value) => {
                    if let Some(expected) = open_count
                        && value.parse::<usize>().ok() != Some(expected)
                    {
                        failures.push(format!(
                            "docs/deferred.md says {value} open items; open.md has {expected}"
                        ));
                    }
                }
                None => failures.push(
                    "docs/deferred.md: missing `Open items: <n> in `docs/deferred/open.md`.` line"
                        .to_string(),
                ),
            }
            let archive_row = text.lines().any(|line| {
                line.contains("2026-12")
                    && line.contains("docs/deferred/archive/2026-12.md")
                    && line.contains("390")
            });
            if !archive_row {
                failures.push(
                    "docs/deferred.md: the 2026-12 archive index row must stay 390".to_string(),
                );
            }
        }
        Err(error) => failures.push(error),
    }
}

fn check_wire_and_stage_two(root: &Path, server_sources: &[Source], failures: &mut Vec<String>) {
    let proto_path = root.join("proto/driver.proto");
    match read_normalized(&proto_path) {
        Ok(text) => {
            let request_variants = parse_proto_oneof_variants(&text, "Request", "body");
            let expected_request: BTreeSet<&str> = REQUEST_BODY_VARIANTS.iter().copied().collect();
            let actual_request: BTreeSet<&str> =
                request_variants.iter().map(String::as_str).collect();
            if actual_request != expected_request {
                failures.push(format!(
                    "proto/driver.proto: Request.body variants changed (found {} variants: {:?})",
                    request_variants.len(),
                    request_variants
                ));
            }
            let response_variants = parse_proto_oneof_variants(&text, "Response", "body");
            let expected_response: BTreeSet<&str> =
                RESPONSE_PROTO_BODY_VARIANTS.iter().copied().collect();
            let actual_response: BTreeSet<&str> =
                response_variants.iter().map(String::as_str).collect();
            if actual_response != expected_response {
                failures.push(format!(
                    "proto/driver.proto: Response.body variants changed (found {:?})",
                    response_variants
                ));
            }
            let hello_fields = parse_message_field_names(&text, "HelloResponse");
            if hello_fields.len() != 25 {
                failures.push(format!(
                    "proto/driver.proto: HelloResponse must keep 25 fields, found {}",
                    hello_fields.len()
                ));
            }
            for field in [
                "supports_type_info",
                "supports_txn_capable",
                "supports_get_info_advertisement",
                "get_info_values",
                "supports_parameter_arrays",
                "supports_transactions",
                "supports_user_name",
                "supports_bulk_operations",
                "supports_browse_connect",
            ] {
                if !hello_fields.iter().any(|actual| actual == field) {
                    failures.push(format!(
                        "proto/driver.proto: HelloResponse field `{field}` must stay unchanged"
                    ));
                }
            }
        }
        Err(error) => failures.push(error),
    }

    // Server PROTOCOL_VERSION is 1 and shared with the Router.
    let server_tokens = all_non_test_tokens(server_sources);
    if !has_sequence(
        &server_tokens,
        &["const", "PROTOCOL_VERSION", ":", "u32", "=", "1", ";"],
    ) {
        failures.push(
            "server src: `PROTOCOL_VERSION: u32 = 1` must exist (shared by service.rs and the Router)"
                .to_string(),
        );
    }
    match find_router_source(server_sources) {
        Some(source) => {
            if !source
                .tokens
                .iter()
                .any(|token| token == "PROTOCOL_VERSION")
            {
                failures.push(
                    "server src: the Router must use the shared `PROTOCOL_VERSION` constant"
                        .to_string(),
                );
            }
        }
        None => failures.push("server src: Router source not found".to_string()),
    }

    // Sample PROTOCOL_VERSION is 1.
    let sample_lib = root.join("samples/rust-sample/src/lib.rs");
    match read_normalized(&sample_lib) {
        Ok(raw) => {
            let tokens = tokenize(&strip_test_code(&strip_rust_comments_and_strings(&raw)));
            if !has_sequence(
                &tokens,
                &["const", "PROTOCOL_VERSION", ":", "u32", "=", "1", ";"],
            ) {
                failures.push(
                    "samples/rust-sample/src/lib.rs: `PROTOCOL_VERSION: u32 = 1` must stay unchanged"
                        .to_string(),
                );
            }
        }
        Err(error) => failures.push(error),
    }

    // SessionHandler/SessionFactory surface unchanged.
    let session_path = root.join("crates/flex-odbc-server/src/session.rs");
    match read_normalized(&session_path) {
        Ok(raw) => {
            let tokens = tokenize(&strip_test_code(&strip_rust_comments_and_strings(&raw)));
            for required in [
                "pub trait SessionHandler",
                "pub trait SessionFactory",
                "pub struct SessionReply",
                "pub struct CancelToken",
            ] {
                let sequence: Vec<&str> = required.split_whitespace().collect();
                if !has_sequence(&tokens, &sequence) {
                    failures.push(format!(
                        "server src/session.rs: `{required}` must stay unchanged"
                    ));
                }
            }
            let sigs = parse_fn_signatures_tokens(
                &find_trait_body(&tokens, "SessionHandler").unwrap_or_default(),
            );
            if !sigs.contains_key("call")
                || !sigs.contains_key("connected_count")
                || !sigs.contains_key("close")
            {
                failures.push(
                    "server src/session.rs: SessionHandler must keep call, connected_count, and close"
                        .to_string(),
                );
            }
            let factory = parse_fn_signatures_tokens(
                &find_trait_body(&tokens, "SessionFactory").unwrap_or_default(),
            );
            if !factory.contains_key("create") {
                failures.push("server src/session.rs: SessionFactory must keep create".to_string());
            }
        }
        Err(error) => failures.push(error),
    }

    // C#/Java stage-2 samples stay unchanged.
    for relative in [
        "samples/csharp-sample/src/Controller/RequestRouter.cs",
        "samples/java-sample/src/main/java/dev/flexconnect/odbc/controller/RequestRouter.java",
    ] {
        let path = root.join(relative);
        match read_normalized(&path) {
            Ok(text) => {
                if !text.contains("RequestRouter") {
                    failures.push(format!(
                        "{relative}: stage-2 sample router must stay unchanged"
                    ));
                }
            }
            Err(error) => failures.push(error),
        }
    }
}

fn server_sources(root: &Path, failures: &mut Vec<String>) -> Vec<Source> {
    let dir = root.join("crates/flex-odbc-server/src");
    match load_sources(&dir) {
        Ok(sources) => sources,
        Err(error) => {
            failures.push(error);
            Vec::new()
        }
    }
}

fn sample_sources(root: &Path, failures: &mut Vec<String>) -> Vec<Source> {
    let dir = root.join("samples/rust-sample/src");
    match load_sources(&dir) {
        Ok(sources) => sources,
        Err(error) => {
            failures.push(error);
            Vec::new()
        }
    }
}

#[test]
fn capability_traits_are_defined_object_safe_and_complete() {
    let root = repo_root();
    let mut failures = Vec::new();
    let sources = server_sources(&root, &mut failures);
    check_capability_traits(&sources, &mut failures);
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn router_types_builder_shared_and_factory_are_complete() {
    let root = repo_root();
    let mut failures = Vec::new();
    let sources = server_sources(&root, &mut failures);
    check_router_types(&sources, &mut failures);
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn router_owns_envelope_decisions_and_exhaustive_dispatch() {
    let root = repo_root();
    let mut failures = Vec::new();
    let sources = server_sources(&root, &mut failures);
    check_router_envelope(&sources, &mut failures);
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn rust_sample_migrates_to_capability_traits_and_router() {
    let root = repo_root();
    let mut failures = Vec::new();
    let sources = sample_sources(&root, &mut failures);
    check_sample_migration(&sources, &mut failures);
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn sdk_required_unit_tests_exist() {
    let root = repo_root();
    let mut failures = Vec::new();
    let sources = server_sources(&root, &mut failures);
    let full_tokens = all_full_tokens(&sources);
    for name in SDK_UNIT_TESTS {
        if !has_test_fn(&full_tokens, name) {
            failures.push(format!(
                "crates/flex-odbc-server/src: missing required `#[test] fn {name}`"
            ));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn rust_sample_required_tests_exist() {
    let root = repo_root();
    let mut failures = Vec::new();
    let sources = sample_sources(&root, &mut failures);
    let full_tokens = all_full_tokens(&sources);
    for name in SAMPLE_TESTS {
        if !has_test_fn(&full_tokens, name) {
            failures.push(format!(
                "samples/rust-sample/src: missing required `#[test] fn {name}`"
            ));
        }
    }
    if full_tokens.windows(2).any(|window| {
        window[0] == "fn" && window[1] == "enumerate_request_is_refused_as_unsupported"
    }) {
        failures.push(
            "samples/rust-sample/src: old `enumerate_request_is_refused_as_unsupported` must be removed"
                .to_string(),
        );
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn docs_describe_the_router_and_capability_traits() {
    let root = repo_root();
    let mut failures = Vec::new();
    check_docs(&root, &mut failures);
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn deferred_server_sdk_router_adr_is_resolved() {
    let root = repo_root();
    let mut failures = Vec::new();
    check_deferred(&root, &mut failures);
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn wire_protocol_and_stage_two_samples_are_unchanged() {
    let root = repo_root();
    let mut failures = Vec::new();
    let sources = server_sources(&root, &mut failures);
    check_wire_and_stage_two(&root, &sources, &mut failures);
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
