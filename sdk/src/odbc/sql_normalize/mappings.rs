//! The dialect-neutral ODBC escape unescaping layer (ADR 0043).
//!
//! This composes with [`super::engine`]: one scan preserves string literals,
//! double-quoted identifiers, comments, and `?` markers, and the escape
//! rewrites are recognized only in the scanner's ordinary-text regions. A
//! mapping construct (`{...}`) may span preserved constructs, so the escape
//! matcher walks the scanner's token spans instead of emitting them out of
//! order.
//!
//! Only the recognized ODBC escape sequences `{d}`, `{t}`, `{ts}`,
//! `{interval}`, `{oj}`, and `{fn}` are unescaped. `{call}`, `{? = call}`,
//! `{escape}`, `{guid}`, unknown/malformed escapes, T-SQL constructs (`TOP`,
//! `COUNT_BIG`, bracketed identifiers), and ODBC scalar function names pass
//! through unchanged. Everything else passes through code unit for code unit,
//! and the output is idempotent. There is no rejection path.

use super::engine::{NO_MATCH, Token, TokenKind, build_match_table, scan_units};
use super::{Mode, Normalizer, Rewrite, ScanRules, SqlDialect, SqlText};

const OPEN_BRACE: u16 = b'{' as u16;
const OPEN_PAREN: u16 = b'(' as u16;
const QUESTION: u16 = b'?' as u16;
const SPACE: u16 = b' ' as u16;
const PLUS: u16 = b'+' as u16;
const MINUS: u16 = b'-' as u16;

/// The maximum nesting depth of recursive escape unescaping.
///
/// The outermost 64 nested constructs rewrite; the 65th and deeper pass
/// through verbatim as their whole original span.
const MAX_ESCAPE_DEPTH: usize = 64;

/// The dialect-neutral ODBC escape rewrite shared by every profile.
pub(crate) struct OdbcEscapeRewrite;

impl Rewrite for OdbcEscapeRewrite {
    fn name(&self) -> &'static str {
        "odbc-escape"
    }

    fn rewrite(&self, text: &SqlText<'_>) -> Vec<u16> {
        let rules = ScanRules {
            bracket_identifiers: false,
        };
        normalize_core(text.units, 0, &rules)
    }
}

/// Normalize a `[u16]` code-unit SQL text with the dialect-neutral escape
/// unescaping.
///
/// Thin wrapper over [`Normalizer::for_dialect`] for [`SqlDialect::Tsql`] in
/// [`Mode::Normalized`]. Literals, quoted identifiers, comments, markers, and
/// unrecognized text pass through unchanged; a wide call keeps its lone
/// surrogates because nothing round-trips through a Rust `String`.
pub fn normalize_units(units: &[u16]) -> Vec<u16> {
    Normalizer::for_dialect(SqlDialect::Tsql).normalize_units(units, Mode::Normalized)
}

/// Normalize SQL text supplied through an ANSI entrypoint.
///
/// Thin wrapper over [`Normalizer::for_dialect`] for [`SqlDialect::Tsql`] in
/// [`Mode::Normalized`]. The input is decoded strictly from the active code
/// page and normalized once; the decoded `String` is returned directly, with
/// no re-encode/decode round trip. Returns `None` when the bytes are not valid
/// in the active code page.
pub fn normalize_ansi(bytes: &[u8]) -> Option<String> {
    Normalizer::for_dialect(SqlDialect::Tsql).normalize_ansi(bytes, Mode::Normalized)
}

/// The scanned view shared by the escape helpers.
struct EscapeScan<'a> {
    units: &'a [u16],
    tokens: &'a [Token],
    table: &'a [usize],
    rules: &'a ScanRules,
}

/// Unescape the recognized ODBC escape sequences without dialect rewrites.
///
/// `depth` counts the enclosing recursive rewrites. At
/// [`MAX_ESCAPE_DEPTH`] and deeper, a construct is emitted verbatim as its
/// whole original span with no inner normalization.
fn normalize_core(units: &[u16], depth: usize, rules: &ScanRules) -> Vec<u16> {
    let tokens = scan_units(units, rules);
    let table = build_match_table(units, &tokens);
    let scan = EscapeScan {
        units,
        tokens: &tokens,
        table: &table,
        rules,
    };
    let mut output = Vec::with_capacity(units.len());
    let mut token_index = 0usize;
    let mut index = 0usize;
    while index < units.len() {
        while token_index < tokens.len() && tokens[token_index].end <= index {
            token_index += 1;
        }
        let token = &tokens[token_index];
        if index == token.start && token.kind != TokenKind::Text {
            output.extend_from_slice(&units[token.start..token.end]);
            index = token.end;
        } else if units[index] == OPEN_BRACE {
            match escape_span(units, &table, index) {
                Some(after) => {
                    if depth >= MAX_ESCAPE_DEPTH {
                        output.extend_from_slice(&units[index..after]);
                    } else {
                        match map_escape(&scan, index, token_index, depth) {
                            Some(replacement) => output.extend_from_slice(&replacement),
                            None => output.extend_from_slice(&units[index..after]),
                        }
                    }
                    index = after;
                }
                None => {
                    output.push(units[index]);
                    index += 1;
                }
            }
        } else {
            output.push(units[index]);
            index += 1;
        }
    }
    output
}

/// The index just past the `}` matching the `{` at `open`, when `open` starts a
/// recognized escape whose braces balance outside preserved constructs.
///
/// Only a recognized escape keyword (or an ODBC call assignment `{? = call}`)
/// starts an escape span. An unknown brace span is ordinary text, so a
/// recognized escape nested inside it still unescapes.
fn escape_span(units: &[u16], table: &[usize], open: usize) -> Option<usize> {
    let close = table.get(open).copied().unwrap_or(NO_MATCH);
    if close == NO_MATCH {
        return None;
    }
    let keyword_start = skip_space(units, open + 1);
    let assignment_call = units.get(keyword_start) == Some(&QUESTION);
    if !assignment_call && !is_escape_keyword(units, keyword_start) {
        return None;
    }
    Some(close + 1)
}

/// Map one braced escape, or return `None` to emit its original span verbatim.
///
/// The outer scan's token list and match table are reused with absolute
/// indices, so the escape content is never rescanned.
fn map_escape(
    scan: &EscapeScan<'_>,
    open: usize,
    token_index: usize,
    depth: usize,
) -> Option<Vec<u16>> {
    let units = scan.units;
    let tokens = scan.tokens;
    let table = scan.table;
    let rules = scan.rules;
    let start = open + 1;
    let end = table
        .get(open)
        .copied()
        .filter(|&close| close != NO_MATCH)?;
    let keyword_start = skip_space(units, start);
    if keyword_start < end && units[keyword_start] == QUESTION {
        return None;
    }
    let (_, keyword_end) = word_at(units, keyword_start);
    let keyword = &units[keyword_start..keyword_end];

    if word_eq(keyword, "d") || word_eq(keyword, "t") || word_eq(keyword, "ts") {
        return map_datetime_escape(units, tokens, end, keyword, keyword_end, token_index);
    }

    if word_eq(keyword, "interval") {
        let value_start = skip_space(units, keyword_end);
        let mut literal_start = value_start;
        if matches!(units.get(literal_start), Some(&unit) if unit == PLUS || unit == MINUS) {
            literal_start = skip_space(units, literal_start + 1);
        }
        let token = token_at_from(tokens, token_index, literal_start)?;
        if token.kind != TokenKind::StringLiteral || !token.terminated || token.end > end {
            return None;
        }
        let qualifier = skip_space(units, token.end);
        if qualifier >= end {
            return None;
        }
        let (body_start, body_end) = trim(units, value_start, end);
        let mut output = Vec::new();
        push_ascii(&mut output, "INTERVAL");
        output.push(SPACE);
        output.extend_from_slice(&normalize_core(
            &units[body_start..body_end],
            depth + 1,
            rules,
        ));
        return Some(output);
    }

    if word_eq(keyword, "oj") {
        let (body_start, body_end) = trim(units, keyword_end, end);
        if body_start >= body_end {
            return None;
        }
        return Some(normalize_core(
            &units[body_start..body_end],
            depth + 1,
            rules,
        ));
    }

    if word_eq(keyword, "fn") {
        let function_start = skip_space(units, keyword_end);
        let (name_start, name_end) = word_at(units, function_start);
        if name_start != function_start || name_start == name_end {
            return None;
        }
        if !is_ascii_letter(units[name_start]) && units[name_start] != b'_' as u16 {
            return None;
        }
        let paren = skip_space(units, name_end);
        if units.get(paren) != Some(&OPEN_PAREN) {
            return None;
        }
        let close = find_matching_paren(table, paren)?;
        if close > end {
            return None;
        }
        if skip_space(units, close) != end {
            return None;
        }
        // Unwrap `{fn name(args)}` to `name(args)` with the function name
        // unchanged and the arguments (and whitespace before `(`) normalized.
        return Some(normalize_core(
            &units[function_start..close],
            depth + 1,
            rules,
        ));
    }

    // `guid`, `call`, `escape`, and `{? = call ...}` pass through unchanged.
    None
}

/// Map the `{d ...}`, `{t ...}`, and `{ts ...}` literal escapes.
fn map_datetime_escape(
    units: &[u16],
    tokens: &[Token],
    end: usize,
    keyword: &[u16],
    keyword_end: usize,
    token_index: usize,
) -> Option<Vec<u16>> {
    let ansi_type = if word_eq(keyword, "d") {
        "DATE"
    } else if word_eq(keyword, "t") {
        "TIME"
    } else {
        "TIMESTAMP"
    };
    let literal_start = skip_space(units, keyword_end);
    let token = token_at_from(tokens, token_index, literal_start)?;
    if token.kind != TokenKind::StringLiteral || !token.terminated || token.end > end {
        return None;
    }
    if skip_space(units, token.end) != end {
        return None;
    }
    let mut output = Vec::new();
    push_ascii(&mut output, ansi_type);
    output.push(SPACE);
    output.extend_from_slice(&units[literal_start..token.end]);
    Some(output)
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

/// The token that starts exactly at `index`, searching from `position`.
fn token_at_from(tokens: &[Token], mut position: usize, index: usize) -> Option<&Token> {
    while position < tokens.len() && tokens[position].end <= index {
        position += 1;
    }
    tokens.get(position).filter(|token| token.start == index)
}

/// The index just past the `)` matching the `(` at `open`.
fn find_matching_paren(table: &[usize], open: usize) -> Option<usize> {
    let close = table.get(open).copied().unwrap_or(NO_MATCH);
    if close == NO_MATCH {
        None
    } else {
        Some(close + 1)
    }
}

/// The index of the first non-whitespace unit at or after `start`.
fn skip_space(units: &[u16], start: usize) -> usize {
    let mut index = start;
    while index < units.len() && is_space(units[index]) {
        index += 1;
    }
    index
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
        normalize_ansi(&bytes).expect("valid CP_ACP input")
    }

    /// Normalize a character string through the wide entry point.
    fn normalize_str(input: &str) -> String {
        let units: Vec<u16> = input.encode_utf16().collect();
        let output = normalize_units(&units);
        String::from_utf16(&output).expect("valid UTF-16")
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
    fn count_big_forms_pass_through_unchanged() {
        // T-SQL `COUNT_BIG` is not rewritten; every shape passes through.
        let cases = [
            "SELECT COUNT_BIG(  ) FROM t",
            "SELECT COUNT_BIG FROM t",
            "SELECT dbo . COUNT_BIG(*) FROM t",
            "SELECT COUNT_BIG(x) /* c */ OVER (PARTITION BY a) FROM t",
            "SELECT COUNT_BIG(x) -- c\nOVER (PARTITION BY a) FROM t",
            "SELECT dbo. /* c */ COUNT_BIG(*) FROM t",
            "SELECT COUNT_BIG /* c */ (*) FROM t",
            "SELECT COUNT_BIG(x) /* c */ + 1 FROM t",
        ];
        for input in cases {
            assert_eq!(ansi_roundtrip(input), input, "{input}");
            assert_eq!(ansi_roundtrip(input), input, "{input} idempotent");
        }
    }

    #[test]
    fn generic_function_arguments_reach_fixed_point_in_one_pass() {
        let cases = [
            ("{fn UCASE([a])}", "UCASE([a])"),
            (
                "{fn COALESCE({fn UCASE([a])}, [b])}",
                "COALESCE(UCASE([a]), [b])",
            ),
        ];
        for (input, expected) in cases {
            let once = ansi_roundtrip(input);
            assert_eq!(once, expected, "{input}");
            assert_eq!(ansi_roundtrip(&once), expected, "{input} idempotent");
        }
    }

    #[test]
    fn ansi_normalizer_returns_decoded_string() {
        let bytes = crate::platform::encode_ansi("SELECT [café] FROM t");
        assert_eq!(
            normalize_ansi(&bytes).as_deref(),
            Some("SELECT [café] FROM t")
        );
        let bytes = crate::platform::encode_ansi("SELECT {fn UCASE(café)} FROM t");
        assert_eq!(
            normalize_ansi(&bytes).as_deref(),
            Some("SELECT UCASE(café) FROM t")
        );
    }

    #[test]
    fn deeply_nested_fn_escapes_are_capped_at_max_escape_depth() {
        let depth = 10_000usize;
        let mut input = String::new();
        for _ in 0..depth {
            input.push_str("{fn UCASE(");
        }
        input.push('x');
        for _ in 0..depth {
            input.push_str(")}");
        }

        let mut expected = String::new();
        for _ in 0..MAX_ESCAPE_DEPTH {
            expected.push_str("UCASE(");
        }
        for _ in 0..(depth - MAX_ESCAPE_DEPTH) {
            expected.push_str("{fn UCASE(");
        }
        expected.push('x');
        for _ in 0..(depth - MAX_ESCAPE_DEPTH) {
            expected.push_str(")}");
        }
        for _ in 0..MAX_ESCAPE_DEPTH {
            expected.push(')');
        }

        assert_eq!(normalize_str(&input), expected);
    }

    #[test]
    fn deeply_nested_count_big_passes_through_unchanged() {
        let depth = 10_000usize;
        let mut input = String::new();
        for _ in 0..depth {
            input.push_str("COUNT_BIG(");
        }
        input.push('x');
        for _ in 0..depth {
            input.push(')');
        }

        assert_eq!(normalize_str(&input), input);
    }

    #[test]
    fn unterminated_fn_escape_is_linear_and_unchanged() {
        let input = "{fn UCASE(".repeat(10_000);
        let units: Vec<u16> = input.encode_utf16().collect();
        let started = std::time::Instant::now();
        let output = normalize_units(&units);
        let elapsed = started.elapsed();
        assert_eq!(String::from_utf16(&output).expect("valid UTF-16"), input);
        assert!(
            elapsed <= std::time::Duration::from_secs(5),
            "elapsed {elapsed:?}"
        );
    }

    #[test]
    fn unterminated_count_big_is_linear_and_unchanged() {
        let input = "COUNT_BIG(".repeat(10_000);
        let units: Vec<u16> = input.encode_utf16().collect();
        let started = std::time::Instant::now();
        let output = normalize_units(&units);
        let elapsed = started.elapsed();
        assert_eq!(String::from_utf16(&output).expect("valid UTF-16"), input);
        assert!(
            elapsed <= std::time::Duration::from_secs(5),
            "elapsed {elapsed:?}"
        );
    }

    #[test]
    fn top_forms_pass_through_unchanged() {
        for input in [
            "SELECT TOP 5 a FROM t ORDER BY a OFFSET 10 ROWS FETCH NEXT 5 ROWS ONLY",
            "SELECT TOP 5 a FROM t ORDER BY a OFFSET 10 ROWS",
            "SELECT TOP 5 a FROM t FETCH FIRST 5 ROWS ONLY",
            "SELECT TOP 5 a FROM t LIMIT 10",
            "SELECT TOP 5 TOP 3 a FROM t",
            "SELECT TOP 5 a FROM t WHERE top = 1",
            "SELECT TOP 5 a FROM t WHERE x = 'OFFSET'",
            "SELECT TOP 5 a FROM t WHERE x = \"LIMIT\"",
            "SELECT TOP 5 a FROM t WHERE x = [FETCH]",
            "SELECT TOP 5 a FROM t WHERE x = 1 /* OFFSET */",
            "SELECT TOP 5 a FROM t WHERE x = (SELECT TOP 2 b FROM u)",
        ] {
            assert_eq!(ansi_roundtrip(input), input, "{input}");
        }
    }
}
