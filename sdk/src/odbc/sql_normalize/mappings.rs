//! The host SQL mapping layer (ADR 0017 section 3).
//!
//! This composes with [`super::engine`]: one scan preserves string literals,
//! quoted and bracketed identifiers, comments, and `?` markers, and the mapping
//! rewrites are recognized only in the scanner's ordinary-text regions. A
//! mapping construct (`{...}`) may span preserved constructs, so the escape
//! matcher walks the scanner's token spans instead of emitting them out of
//! order. Bracket identifiers still decode and re-encode to ANSI in the same
//! pass.
//!
//! Only the constructs ADR 0017 section 3 names are rewritten; everything else
//! passes through code unit for code unit, and the output is idempotent. There
//! is no rejection path: text the normalizer does not recognize, including
//! vendor SQL such as `SET NOCOUNT`, `GO`, `#temp`, `0x` literals,
//! `uniqueidentifier`, non-plain `TOP`, `ISNULL`, and `GETDATE()`, is forwarded
//! unchanged (ADR 0017 section 2).

use super::engine::{Token, TokenKind, push_bracket_identifier, scan_units};

const OPEN_BRACE: u16 = b'{' as u16;
const CLOSE_BRACE: u16 = b'}' as u16;
const OPEN_PAREN: u16 = b'(' as u16;
const CLOSE_PAREN: u16 = b')' as u16;
const COMMA: u16 = b',' as u16;
const QUESTION: u16 = b'?' as u16;
const DOT: u16 = b'.' as u16;
const SPACE: u16 = b' ' as u16;

/// The explicit `{fn CONVERT(expr, sql_type)}` type map, matched
/// case-insensitively (ADR 0017 section 3).
const CONVERT_TYPES: &[(&str, &str)] = &[
    ("sql_char", "CHAR"),
    ("sql_varchar", "VARCHAR"),
    ("sql_longvarchar", "CLOB"),
    ("sql_wchar", "NCHAR"),
    ("sql_wvarchar", "NVARCHAR"),
    ("sql_wlongvarchar", "NCLOB"),
    ("sql_decimal", "DECIMAL"),
    ("sql_numeric", "NUMERIC"),
    ("sql_smallint", "SMALLINT"),
    ("sql_integer", "INTEGER"),
    ("sql_bigint", "BIGINT"),
    ("sql_real", "REAL"),
    ("sql_float", "DOUBLE PRECISION"),
    ("sql_double", "DOUBLE PRECISION"),
    ("sql_bit", "BOOLEAN"),
    ("sql_binary", "BINARY"),
    ("sql_varbinary", "VARBINARY"),
    ("sql_longvarbinary", "BLOB"),
    ("sql_date", "DATE"),
    ("sql_time", "TIME"),
    ("sql_timestamp", "TIMESTAMP"),
];

/// Normalize a `[u16]` code-unit SQL text to its ANSI form.
///
/// Applies the section 3 mappings and the bracket-identifier rewrite in one
/// scan. Literals, quoted identifiers, comments, markers, and unrecognized text
/// pass through unchanged; a wide call keeps its lone surrogates because
/// nothing round-trips through a Rust `String`.
pub fn normalize_units(units: &[u16]) -> Vec<u16> {
    match top_rewrite(units) {
        Some(rewritten) => rewritten,
        None => normalize_core(units),
    }
}

/// Normalize SQL text supplied through an ANSI entrypoint.
///
/// The input is decoded from the active code page, normalized, and re-encoded
/// to the active code page. The decode/encode wrapper is the only difference
/// from [`normalize_units`], so text that is not a mapping fixed point still
/// round-trips through `CP_ACP` exactly.
pub fn normalize_ansi(bytes: &[u8]) -> Vec<u8> {
    let text = crate::platform::decode_ansi(bytes);
    let units: Vec<u16> = text.encode_utf16().collect();
    let normalized = normalize_units(&units);
    let text = String::from_utf16_lossy(&normalized);
    crate::platform::encode_ansi(&text)
}

/// Rewrite a plain `SELECT TOP n` / `SELECT TOP (n)` to append
/// `FETCH FIRST n ROWS ONLY`, or return `None` when the text is not that form.
///
/// Only an integer-literal operand in the outermost `SELECT` is rewritten. A
/// `PERCENT`, `WITH TIES`, parameter, or expression operand, a top-level
/// `UNION`/`EXCEPT`/`INTERSECT`, a semicolon batch, a trailing line comment, a
/// top-level `OPTION` or `FOR` clause, and any leading keyword other than
/// `SELECT` leave the text alone. The host never invents an `ORDER BY`, and the
/// appended clause never lands inside a line comment or after a trailing
/// clause that must stay last (ADR 0017 section 2).
fn top_rewrite(units: &[u16]) -> Option<Vec<u16>> {
    let after_select = skip_space(units, 0);
    let (select_start, select_end) = word_at(units, after_select);
    if select_start != after_select || !word_eq(&units[select_start..select_end], "select") {
        return None;
    }

    let after_select_space = skip_space(units, select_end);
    if after_select_space == select_end {
        return None;
    }
    let (top_start, top_end) = word_at(units, after_select_space);
    if top_start != after_select_space || !word_eq(&units[top_start..top_end], "top") {
        return None;
    }

    let operand = skip_space(units, top_end);
    let (digits_start, digits_end, after_operand) = if units.get(operand) == Some(&OPEN_PAREN) {
        let digit_start = skip_space(units, operand + 1);
        let (digit_start, digit_end) = digits_at(units, digit_start);
        if digit_start == digit_end {
            return None;
        }
        let close = skip_space(units, digit_end);
        if units.get(close) != Some(&CLOSE_PAREN) {
            return None;
        }
        (digit_start, digit_end, close + 1)
    } else {
        let (digit_start, digit_end) = digits_at(units, operand);
        if digit_start == digit_end {
            return None;
        }
        if let Some(&next) = units.get(digit_end)
            && (is_word_unit(next) || next == DOT)
        {
            return None;
        }
        (digit_start, digit_end, digit_end)
    };

    // `TOP (n) PERCENT` and `TOP (n) WITH TIES` are not plain `TOP`.
    let mut next = skip_space(units, after_operand);
    let (word_start, word_end) = word_at(units, next);
    if word_start == next {
        if word_eq(&units[word_start..word_end], "percent") {
            return None;
        }
        if word_eq(&units[word_start..word_end], "with") {
            next = skip_space(units, word_end);
            let (ties_start, ties_end) = word_at(units, next);
            if ties_start == next && word_eq(&units[ties_start..ties_end], "ties") {
                return None;
            }
        }
    }

    // A top-level set operator, a semicolon batch, a trailing `OPTION`/`FOR`
    // clause, or a trailing line comment is not a query the appended clause can
    // follow safely; leave the statement unchanged.
    if has_top_level_disqualifier(units) || ends_with_line_comment(units) {
        return None;
    }

    // Drop `TOP <operand>` and the whitespace that follows it.
    let mut remove_end = after_operand;
    while remove_end < units.len() && is_space(units[remove_end]) {
        remove_end += 1;
    }
    let mut middle = Vec::with_capacity(units.len());
    middle.extend_from_slice(&units[..top_start]);
    middle.extend_from_slice(&units[remove_end..]);

    let mut output = normalize_core(&middle);
    while matches!(output.last(), Some(&unit) if is_space(unit)) {
        output.pop();
    }
    output.push(SPACE);
    push_ascii(&mut output, "FETCH FIRST ");
    output.extend_from_slice(&units[digits_start..digits_end]);
    push_ascii(&mut output, " ROWS ONLY");
    Some(output)
}

/// Apply the escape and bracket mappings without the `TOP` rewrite.
fn normalize_core(units: &[u16]) -> Vec<u16> {
    let tokens = scan_units(units);
    let mut output = Vec::with_capacity(units.len());
    let mut token_index = 0usize;
    let mut index = 0usize;
    while index < units.len() {
        while token_index < tokens.len() && tokens[token_index].end <= index {
            token_index += 1;
        }
        let token = &tokens[token_index];
        if index == token.start && token.kind != TokenKind::Text {
            if token.kind == TokenKind::BracketIdentifier && token.terminated {
                push_bracket_identifier(&mut output, &units[token.start + 1..token.end - 1]);
            } else {
                output.extend_from_slice(&units[token.start..token.end]);
            }
            index = token.end;
        } else if units[index] == OPEN_BRACE {
            match escape_span(units, &tokens, index) {
                Some(after) => {
                    match map_escape(units, index, after) {
                        Some(replacement) => output.extend_from_slice(&replacement),
                        None => output.extend_from_slice(&units[index..after]),
                    }
                    index = after;
                }
                None => {
                    output.push(units[index]);
                    index += 1;
                }
            }
        } else if is_ascii_letter(units[index])
            && (index == 0 || !is_word_unit(units[index - 1]))
            && let Some((after, replacement)) = rewrite_count_big(units, &tokens, index)
        {
            output.extend_from_slice(&replacement);
            index = after;
        } else {
            output.push(units[index]);
            index += 1;
        }
    }
    output
}

/// Rewrite the aggregate `COUNT_BIG(<arg>)` starting at `start` to
/// `CAST(COUNT(<arg>) AS BIGINT)`, or return `None` to pass the text through.
///
/// The argument is trimmed and normalized recursively, so nested mappings and
/// bracket rewrites compose with the outer rewrite in this one pass. A
/// qualified name, an analytic form (a following `OVER`), an empty argument,
/// and an unterminated call are left unchanged. The qualification and `OVER`
/// checks skip whitespace and comments; only the whitespace before `(` is
/// optional.
fn rewrite_count_big(units: &[u16], tokens: &[Token], start: usize) -> Option<(usize, Vec<u16>)> {
    let (_, word_end) = word_at(units, start);
    if !word_eq(&units[start..word_end], "count_big") {
        return None;
    }
    if is_qualified_name(units, tokens, start) {
        return None;
    }
    let open = skip_space(units, word_end);
    if units.get(open) != Some(&OPEN_PAREN) {
        return None;
    }
    let after = find_matching_paren(units, tokens, open)?;
    let (inner_start, inner_end) = trim(units, open + 1, after - 1);
    if inner_start >= inner_end {
        return None;
    }
    let next = skip_space_and_comments(units, tokens, after);
    let (next_start, next_end) = word_at(units, next);
    if next_start == next && word_eq(&units[next_start..next_end], "over") {
        return None;
    }

    let mut output = Vec::new();
    push_ascii(&mut output, "CAST(COUNT(");
    output.extend_from_slice(&normalize_core(&units[inner_start..inner_end]));
    push_ascii(&mut output, ") AS BIGINT)");
    Some((after, output))
}

/// Whether the word at `start` carries a `.` qualifier before it, allowing
/// whitespace and comments around the dot.
fn is_qualified_name(units: &[u16], tokens: &[Token], start: usize) -> bool {
    let mut index = start;
    loop {
        while index > 0 && is_space(units[index - 1]) {
            index -= 1;
        }
        if index == 0 {
            return false;
        }
        let position = tokens.partition_point(|token| token.end < index);
        if let Some(token) = tokens.get(position)
            && token.start < index
            && matches!(token.kind, TokenKind::LineComment | TokenKind::BlockComment)
        {
            index = token.start;
            continue;
        }
        return units[index - 1] == DOT;
    }
}

/// The index just past the `}` matching the `{` at `open`, when `open` starts a
/// recognized escape whose braces balance outside preserved constructs.
fn escape_span(units: &[u16], tokens: &[Token], open: usize) -> Option<usize> {
    let keyword_start = skip_space(units, open + 1);
    let assignment_call = units.get(keyword_start) == Some(&QUESTION);
    if !assignment_call && !is_escape_keyword(units, keyword_start) {
        return None;
    }

    let mut depth = 0usize;
    let mut index = open;
    while index < units.len() {
        if let Some(token) = token_at(tokens, index)
            && token.kind != TokenKind::Text
        {
            index = token.end;
            continue;
        }
        match units[index] {
            OPEN_BRACE => depth += 1,
            CLOSE_BRACE => {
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

/// Map one braced escape, or return `None` to emit its original span verbatim.
fn map_escape(units: &[u16], open: usize, after: usize) -> Option<Vec<u16>> {
    let content = &units[open + 1..after - 1];
    let tokens = scan_units(content);
    let keyword_start = skip_space(content, 0);
    if content.get(keyword_start) == Some(&QUESTION) {
        return None;
    }
    let (_, keyword_end) = word_at(content, keyword_start);
    let keyword = &content[keyword_start..keyword_end];

    if word_eq(keyword, "d") || word_eq(keyword, "t") || word_eq(keyword, "ts") {
        let ansi_type = if word_eq(keyword, "d") {
            "DATE"
        } else if word_eq(keyword, "t") {
            "TIME"
        } else {
            "TIMESTAMP"
        };
        let literal_start = skip_space(content, keyword_end);
        let token = token_at(&tokens, literal_start)?;
        if token.kind != TokenKind::StringLiteral || !token.terminated {
            return None;
        }
        if skip_space(content, token.end) != content.len() {
            return None;
        }
        let mut output = Vec::new();
        push_ascii(&mut output, ansi_type);
        output.push(SPACE);
        output.extend_from_slice(&content[literal_start..token.end]);
        return Some(output);
    }

    if word_eq(keyword, "interval") {
        let value_start = skip_space(content, keyword_end);
        let token = token_at(&tokens, value_start)?;
        if token.kind != TokenKind::StringLiteral || !token.terminated {
            return None;
        }
        let qualifier = skip_space(content, token.end);
        if qualifier >= content.len() {
            return None;
        }
        let (body_start, body_end) = trim(content, value_start, content.len());
        let mut output = Vec::new();
        push_ascii(&mut output, "INTERVAL");
        output.push(SPACE);
        output.extend_from_slice(&normalize_core(&content[body_start..body_end]));
        return Some(output);
    }

    if word_eq(keyword, "oj") {
        let (body_start, body_end) = trim(content, keyword_end, content.len());
        if body_start >= body_end {
            return None;
        }
        return Some(normalize_core(&content[body_start..body_end]));
    }

    if word_eq(keyword, "fn") {
        let function_start = skip_space(content, keyword_end);
        let (name_start, name_end) = word_at(content, function_start);
        if name_start != function_start || name_start == name_end {
            return None;
        }
        let paren = skip_space(content, name_end);
        if content.get(paren) != Some(&OPEN_PAREN) {
            return None;
        }
        let close = find_matching_paren(content, &tokens, paren)?;
        if skip_space(content, close) != content.len() {
            return None;
        }
        let name = &content[name_start..name_end];
        if !word_eq(name, "convert") {
            // Any other scalar function: drop `{ fn ` and the trailing `}` and
            // normalize the arguments in this same pass, so brackets and nested
            // escapes reach the fixed point in one call.
            return Some(normalize_core(&content[function_start..close]));
        }

        let args = &content[paren + 1..close - 1];
        let arg_tokens = scan_units(args);
        let comma = find_top_level_comma(args, &arg_tokens, 0)?;
        if find_top_level_comma(args, &arg_tokens, comma + 1).is_some() {
            return None;
        }
        let (expr_start, expr_end) = trim(args, 0, comma);
        let (type_start, type_end) = trim(args, comma + 1, args.len());
        if expr_start >= expr_end || type_start >= type_end {
            return None;
        }
        let ansi_type = convert_type(&args[type_start..type_end])?;

        let mut output = Vec::new();
        push_ascii(&mut output, "CAST(");
        output.extend_from_slice(&normalize_core(&args[expr_start..expr_end]));
        push_ascii(&mut output, " AS ");
        push_ascii(&mut output, ansi_type);
        output.push(CLOSE_PAREN);
        return Some(output);
    }

    // `guid`, `call`, `escape`, and `{? = call ...}` pass through unchanged.
    None
}

/// Whether `units` at `start` begins an escape keyword this layer recognizes.
fn is_escape_keyword(units: &[u16], start: usize) -> bool {
    let (word_start, word_end) = word_at(units, start);
    if word_start != start {
        return false;
    }
    let word = &units[word_start..word_end];
    [
        "d", "t", "ts", "fn", "oj", "interval", "guid", "call", "escape",
    ]
    .iter()
    .any(|keyword| word_eq(word, keyword))
}

/// The explicit ANSI target type for an ODBC `sql_type`, case-insensitively.
fn convert_type(sql_type: &[u16]) -> Option<&'static str> {
    CONVERT_TYPES
        .iter()
        .find(|(odbc, _)| word_eq(sql_type, odbc))
        .map(|(_, ansi)| *ansi)
}

/// The token that starts exactly at `index`, if one does.
fn token_at(tokens: &[Token], index: usize) -> Option<&Token> {
    let position = tokens.partition_point(|token| token.end <= index);
    tokens.get(position).filter(|token| token.start == index)
}

/// The index just past the `)` matching the `(` at `open`.
fn find_matching_paren(units: &[u16], tokens: &[Token], open: usize) -> Option<usize> {
    let mut depth = 0usize;
    let mut index = open;
    while index < units.len() {
        if let Some(token) = token_at(tokens, index)
            && token.kind != TokenKind::Text
        {
            index = token.end;
            continue;
        }
        match units[index] {
            OPEN_PAREN => depth += 1,
            CLOSE_PAREN => {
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

/// The first comma at parenthesis depth zero at or after `start`.
fn find_top_level_comma(units: &[u16], tokens: &[Token], start: usize) -> Option<usize> {
    let mut depth = 0usize;
    let mut index = start;
    while index < units.len() {
        if let Some(token) = token_at(tokens, index)
            && token.kind != TokenKind::Text
        {
            index = token.end;
            continue;
        }
        match units[index] {
            OPEN_PAREN => depth += 1,
            CLOSE_PAREN => {
                if depth == 0 {
                    return None;
                }
                depth -= 1;
            }
            COMMA if depth == 0 => return Some(index),
            _ => {}
        }
        index += 1;
    }
    None
}

/// Whether the text contains something at the top level that disqualifies the
/// `TOP` rewrite: a `;` batch separator, one of the set operators
/// `UNION`/`EXCEPT`/`INTERSECT`, or a trailing `OPTION`/`FOR` clause.
fn has_top_level_disqualifier(units: &[u16]) -> bool {
    let tokens = scan_units(units);
    let mut depth = 0usize;
    let mut index = 0usize;
    while index < units.len() {
        if let Some(token) = token_at(&tokens, index)
            && token.kind != TokenKind::Text
        {
            index = token.end;
            continue;
        }
        let unit = units[index];
        if unit == OPEN_PAREN {
            depth += 1;
        } else if unit == CLOSE_PAREN {
            depth = depth.saturating_sub(1);
        } else if depth == 0 && unit == b';' as u16 {
            return true;
        } else if is_ascii_letter(unit) {
            let (word_start, word_end) = word_at(units, index);
            let word = &units[word_start..word_end];
            if depth == 0
                && ["union", "except", "intersect", "option", "for"]
                    .iter()
                    .any(|keyword| word_eq(word, keyword))
            {
                return true;
            }
            index = word_end;
            continue;
        }
        index += 1;
    }
    false
}

/// Whether the last non-whitespace construct in `units` is a `--` line comment.
///
/// Appending a clause after such a comment would place it inside the comment,
/// so the conservative mapping leaves the statement unchanged.
fn ends_with_line_comment(units: &[u16]) -> bool {
    let mut end = units.len();
    while end > 0 && is_space(units[end - 1]) {
        end -= 1;
    }
    if end == 0 {
        return false;
    }
    let tokens = scan_units(units);
    tokens
        .iter()
        .rev()
        .find(|token| token.start < end)
        .is_some_and(|token| token.kind == TokenKind::LineComment)
}

/// The index of the first non-whitespace unit at or after `start`.
fn skip_space(units: &[u16], start: usize) -> usize {
    let mut index = start;
    while index < units.len() && is_space(units[index]) {
        index += 1;
    }
    index
}

/// The index of the first unit at or after `start` that is neither whitespace
/// nor part of a `--`/`/* */` comment.
fn skip_space_and_comments(units: &[u16], tokens: &[Token], start: usize) -> usize {
    let mut index = start;
    loop {
        index = skip_space(units, index);
        match token_at(tokens, index) {
            Some(token)
                if matches!(token.kind, TokenKind::LineComment | TokenKind::BlockComment) =>
            {
                index = token.end;
            }
            _ => return index,
        }
    }
}

/// Trim leading and trailing whitespace within `start..end`.
fn trim(units: &[u16], start: usize, end: usize) -> (usize, usize) {
    let mut start = start;
    let mut end = end;
    while start < end && is_space(units[start]) {
        start += 1;
    }
    while end > start && is_space(units[end - 1]) {
        end -= 1;
    }
    (start, end)
}

/// The word (`[A-Za-z0-9_]`) starting at `start`, as a half-open range.
fn word_at(units: &[u16], start: usize) -> (usize, usize) {
    let mut end = start;
    while end < units.len() && is_word_unit(units[end]) {
        end += 1;
    }
    (start, end)
}

/// The run of ASCII digits starting at `start`, as a half-open range.
fn digits_at(units: &[u16], start: usize) -> (usize, usize) {
    let mut end = start;
    while end < units.len() && is_ascii_digit(units[end]) {
        end += 1;
    }
    (start, end)
}

fn is_space(unit: u16) -> bool {
    unit == b' ' as u16 || unit == b'\t' as u16 || unit == b'\r' as u16 || unit == b'\n' as u16
}

fn is_ascii_letter(unit: u16) -> bool {
    (b'A' as u16..=b'Z' as u16).contains(&unit) || (b'a' as u16..=b'z' as u16).contains(&unit)
}

fn is_ascii_digit(unit: u16) -> bool {
    (b'0' as u16..=b'9' as u16).contains(&unit)
}

fn is_word_unit(unit: u16) -> bool {
    is_ascii_letter(unit) || is_ascii_digit(unit) || unit == b'_' as u16
}

/// Case-insensitive ASCII comparison of a code-unit slice with a lowercase word.
fn word_eq(units: &[u16], want: &str) -> bool {
    let bytes = want.as_bytes();
    units.len() == bytes.len()
        && units
            .iter()
            .zip(bytes)
            .all(|(&unit, &byte)| ascii_lower(unit) == byte as u16)
}

fn ascii_lower(unit: u16) -> u16 {
    if (b'A' as u16..=b'Z' as u16).contains(&unit) {
        unit + (b'a' - b'A') as u16
    } else {
        unit
    }
}

fn push_ascii(output: &mut Vec<u16>, text: &str) {
    output.extend(text.bytes().map(u16::from));
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    /// Load the hand-authored golden (`test-data/expected/`).
    fn golden() -> Value {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../test-data/expected/sql-normalization.json");
        let text = std::fs::read_to_string(&path)
            .unwrap_or_else(|err| panic!("read {}: {err}", path.display()));
        serde_json::from_str(&text).expect("parse sql-normalization.json")
    }

    /// Round-trip a character string through `CP_ACP` like an ANSI entrypoint.
    fn ansi_roundtrip(input: &str) -> String {
        let bytes = crate::platform::encode_ansi(input);
        let normalized = normalize_ansi(&bytes);
        crate::platform::decode_ansi(&normalized)
    }

    fn string_cases<'a>(golden: &'a Value, group: &str) -> &'a [Value] {
        golden["mappings"][group]
            .as_array()
            .unwrap_or_else(|| panic!("mappings.{group} is an array"))
    }

    fn case_str<'a>(case: &'a Value, key: &str) -> &'a str {
        case[key]
            .as_str()
            .unwrap_or_else(|| panic!("case field {key} is a string"))
    }

    fn case_units(case: &Value, key: &str) -> Vec<u16> {
        case[key]
            .as_array()
            .unwrap_or_else(|| panic!("case field {key} is an array"))
            .iter()
            .map(|unit| {
                u16::try_from(
                    unit.as_u64()
                        .unwrap_or_else(|| panic!("unit {unit} is an integer")),
                )
                .unwrap_or_else(|_| panic!("unit {unit} fits u16"))
            })
            .collect()
    }

    #[test]
    fn ansi_cases_normalize_as_expected() {
        let golden = golden();
        for group in ["cases", "ansi_cases"] {
            for case in string_cases(&golden, group) {
                let name = case_str(case, "name");
                let input = case_str(case, "input");
                let expected = case_str(case, "expected");
                assert_eq!(ansi_roundtrip(input), expected, "{group}/{name}");
            }
        }
    }

    #[test]
    fn expected_values_are_idempotent() {
        let golden = golden();
        for group in ["cases", "ansi_cases"] {
            for case in string_cases(&golden, group) {
                let name = case_str(case, "name");
                let expected = case_str(case, "expected");
                assert_eq!(ansi_roundtrip(expected), expected, "{group}/{name}");
            }
        }
    }

    #[test]
    fn wide_cases_normalize_as_expected() {
        let golden = golden();
        for case in golden["mappings"]["wide_cases"]
            .as_array()
            .expect("mappings.wide_cases is an array")
        {
            let name = case_str(case, "name");
            let input = case_units(case, "input_units");
            let expected = case_units(case, "expected_units");
            assert_eq!(normalize_units(&input), expected, "wide_cases/{name}");
        }
    }

    #[test]
    fn passthrough_cases_pass_through_unchanged() {
        let golden = golden();
        for case in golden["passthrough"]["cases"]
            .as_array()
            .expect("passthrough.cases is an array")
        {
            let name = case_str(case, "name");
            let input = case_str(case, "input");
            let expected = case_str(case, "expected");
            assert_eq!(ansi_roundtrip(input), expected, "passthrough/{name}");
        }
    }

    #[test]
    fn wide_passthrough_cases_pass_through_units_unchanged() {
        let golden = golden();
        for case in golden["passthrough"]["wide_cases"]
            .as_array()
            .expect("passthrough.wide_cases is an array")
        {
            let name = case_str(case, "name");
            let input = case_units(case, "input_units");
            let expected = case_units(case, "expected_units");
            assert_eq!(
                normalize_units(&input),
                expected,
                "passthrough.wide_cases/{name}"
            );
        }
    }

    #[test]
    fn count_big_conservative_forms_pass_through() {
        // The golden pins the tight qualified, empty, and unterminated forms.
        // A whitespace-only argument, a bare name with no argument list, and a
        // qualified name with spaces around the dot are also not the aggregate.
        let cases = [
            ("SELECT COUNT_BIG(  ) FROM t", "SELECT COUNT_BIG(  ) FROM t"),
            ("SELECT COUNT_BIG FROM t", "SELECT COUNT_BIG FROM t"),
            (
                "SELECT dbo . COUNT_BIG(*) FROM t",
                "SELECT dbo . COUNT_BIG(*) FROM t",
            ),
        ];
        for (input, expected) in cases {
            assert_eq!(ansi_roundtrip(input), expected, "{input}");
            assert_eq!(ansi_roundtrip(expected), expected, "{input} idempotent");
        }
    }

    #[test]
    fn count_big_comment_placement_matches_golden_rules() {
        // A comment is insignificant between `)` and `OVER` and around a
        // qualifying dot, but not between the name and `(`; a comment after the
        // argument that is not `OVER` does not block the rewrite.
        let pass_through = [
            "SELECT COUNT_BIG(x) /* c */ OVER (PARTITION BY a) FROM t",
            "SELECT COUNT_BIG(x) -- c\nOVER (PARTITION BY a) FROM t",
            "SELECT dbo. /* c */ COUNT_BIG(*) FROM t",
            "SELECT COUNT_BIG /* c */ (*) FROM t",
        ];
        for input in pass_through {
            assert_eq!(ansi_roundtrip(input), input, "{input}");
        }
        assert_eq!(
            ansi_roundtrip("SELECT COUNT_BIG(x) /* c */ + 1 FROM t"),
            "SELECT CAST(COUNT(x) AS BIGINT) /* c */ + 1 FROM t"
        );
    }

    #[test]
    fn generic_function_arguments_reach_fixed_point_in_one_pass() {
        let cases = [
            ("{fn UCASE([a])}", "UCASE(\"a\")"),
            (
                "{fn COALESCE({fn UCASE([a])}, [b])}",
                "COALESCE(UCASE(\"a\"), \"b\")",
            ),
        ];
        for (input, expected) in cases {
            let once = ansi_roundtrip(input);
            assert_eq!(once, expected, "{input}");
            assert_eq!(ansi_roundtrip(&once), expected, "{input} idempotent");
        }
    }
}
