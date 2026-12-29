//! The conservative host SQL scanner (ADR 0017 section 2).
//!
//! The engine works on a `[u16]` code-unit sequence so a wide call can preserve
//! lone surrogates; it never round-trips through a Rust `String`. It recognizes
//! string literals, double-quoted and bracketed identifiers, `--` and nested
//! `/* */` comments, and `?` markers, leaves all of them in place, and rewrites
//! a bracketed identifier to an ANSI delimited identifier. Everything it does
//! not recognize passes through code unit for code unit. The scan is infallible:
//! there is no rejection path.
//!
//! The wire entry points that compose this scan with the section 3 mappings are
//! [`super::mappings::normalize_units`] and [`super::mappings::normalize_ansi`].

use super::ScanRules;

const SINGLE_QUOTE: u16 = b'\'' as u16;
const DOUBLE_QUOTE: u16 = b'"' as u16;
const BRACKET_OPEN: u16 = b'[' as u16;
const BRACKET_CLOSE: u16 = b']' as u16;
const HYPHEN: u16 = b'-' as u16;
const SLASH: u16 = b'/' as u16;
const STAR: u16 = b'*' as u16;
const NEWLINE: u16 = b'\n' as u16;
const PARAMETER_MARKER: u16 = b'?' as u16;
const OPEN_BRACE: u16 = b'{' as u16;
const CLOSE_BRACE: u16 = b'}' as u16;
const OPEN_PAREN: u16 = b'(' as u16;
const CLOSE_PAREN: u16 = b')' as u16;

/// The match-table sentinel for an unmatched brace or parenthesis.
pub(crate) const NO_MATCH: usize = usize::MAX;

/// The construct kind a scanned span represents.
///
/// The mapping task extends the engine by recognizing more constructs; the
/// scanner keeps every preserved construct in its own variant so a rewrite can
/// inspect it without a second pass.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TokenKind {
    /// Ordinary SQL text, including whitespace, keywords, operators, and
    /// punctuation.
    Text,
    /// A single-quoted string literal (`'...''...'`).
    StringLiteral,
    /// A double-quoted delimited identifier (`"..."` with `""`).
    QuotedIdentifier,
    /// A bracketed identifier (`[...]` with `]]`).
    BracketIdentifier,
    /// A `--` line comment; the terminating newline is separate text.
    LineComment,
    /// A (possibly nested) `/* */` block comment.
    BlockComment,
    /// A `?` parameter marker.
    ParameterMarker,
}

/// One scanned span of a `[u16]` SQL text, half-open as `start..end`.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Token {
    pub kind: TokenKind,
    pub start: usize,
    pub end: usize,
    /// Whether the construct reached its closing delimiter. Unterminated
    /// constructs and ordinary text are not rewritten.
    pub terminated: bool,
}

/// Scan a `[u16]` SQL text into preserved-construct spans.
///
/// Adjacent ordinary text is merged into one `Text` span. An unterminated
/// literal, quoted/bracketed identifier, or block comment is reported as one
/// span through the end of the text with `terminated` false.
pub(crate) fn scan_units(units: &[u16], rules: &ScanRules) -> Vec<Token> {
    let mut tokens = Vec::new();
    let mut index = 0;
    while index < units.len() {
        let start = index;
        let (kind, end, terminated) = match units[index] {
            SINGLE_QUOTE => {
                let (end, terminated) = skip_quoted(units, start, SINGLE_QUOTE);
                (TokenKind::StringLiteral, end, terminated)
            }
            DOUBLE_QUOTE => {
                let (end, terminated) = skip_quoted(units, start, DOUBLE_QUOTE);
                (TokenKind::QuotedIdentifier, end, terminated)
            }
            BRACKET_OPEN
                if rules.bracket_identifiers && bracket_starts_identifier(units, index) =>
            {
                let (end, terminated) = skip_bracketed(units, start);
                (TokenKind::BracketIdentifier, end, terminated)
            }
            HYPHEN if starts_with(units, index, &[HYPHEN, HYPHEN]) => (
                TokenKind::LineComment,
                skip_line_comment(units, start),
                true,
            ),
            SLASH if starts_with(units, index, &[SLASH, STAR]) => {
                let (end, terminated) = skip_block_comment(units, start);
                (TokenKind::BlockComment, end, terminated)
            }
            PARAMETER_MARKER => (TokenKind::ParameterMarker, index + 1, true),
            _ => {
                let mut end = start + 1;
                while end < units.len() && !starts_construct(units, end, rules) {
                    end += 1;
                }
                (TokenKind::Text, end, true)
            }
        };
        tokens.push(Token {
            kind,
            start,
            end,
            terminated,
        });
        index = end;
    }
    tokens
}

/// Whether `units` at `index` begins the given code-unit sequence.
fn starts_with(units: &[u16], index: usize, needle: &[u16]) -> bool {
    units
        .get(index..index + needle.len())
        .is_some_and(|window| window == needle)
}

/// Whether a preserved construct opens at `index`.
fn starts_construct(units: &[u16], index: usize, rules: &ScanRules) -> bool {
    match units[index] {
        SINGLE_QUOTE | DOUBLE_QUOTE | PARAMETER_MARKER => true,
        BRACKET_OPEN => rules.bracket_identifiers && bracket_starts_identifier(units, index),
        HYPHEN => starts_with(units, index, &[HYPHEN, HYPHEN]),
        SLASH => starts_with(units, index, &[SLASH, STAR]),
        _ => false,
    }
}

/// Whether a `[` at `index` starts a bracketed identifier rather than a
/// subscript.
///
/// A delimited identifier can appear at start-of-input, after whitespace, or
/// after one of the punctuation units that can precede an expression. After an
/// identifier character, digit, `_`, `]`, `)`, quote, marker, `#`, or a
/// non-ASCII unit, the `[` is a subscript and stays ordinary text.
pub(crate) fn bracket_starts_identifier(units: &[u16], index: usize) -> bool {
    if index == 0 {
        return true;
    }
    let previous = units[index - 1];
    if previous > u16::from(u8::MAX) {
        return false;
    }
    matches!(
        previous as u8,
        b' ' | b'\t'
            | b'\r'
            | b'\n'
            | b'('
            | b','
            | b'.'
            | b';'
            | b'+'
            | b'-'
            | b'*'
            | b'/'
            | b'%'
            | b'='
            | b'<'
            | b'>'
            | b'!'
            | b'&'
            | b'|'
            | b'^'
            | b'~'
            | b'{'
            | b'}'
            | b':'
    )
}

/// The index after a quoted construct opening at `start`, plus whether it
/// terminated.
fn skip_quoted(units: &[u16], start: usize, delimiter: u16) -> (usize, bool) {
    let mut index = start + 1;
    while index < units.len() {
        if units[index] == delimiter {
            if units.get(index + 1) == Some(&delimiter) {
                index += 2;
            } else {
                return (index + 1, true);
            }
        } else {
            index += 1;
        }
    }
    (units.len(), false)
}

/// The index after a bracketed identifier opening at `start`, plus whether it
/// terminated.
fn skip_bracketed(units: &[u16], start: usize) -> (usize, bool) {
    let mut index = start + 1;
    while index < units.len() {
        if units[index] == BRACKET_CLOSE {
            if units.get(index + 1) == Some(&BRACKET_CLOSE) {
                index += 2;
            } else {
                return (index + 1, true);
            }
        } else {
            index += 1;
        }
    }
    (units.len(), false)
}

/// The index of the newline that ends a `--` comment (or the text's end).
fn skip_line_comment(units: &[u16], start: usize) -> usize {
    let mut index = start + 2;
    while index < units.len() {
        if units[index] == NEWLINE {
            return index;
        }
        index += 1;
    }
    units.len()
}

/// The index after a `/* */` comment opening at `start`, plus whether it
/// terminated.
fn skip_block_comment(units: &[u16], start: usize) -> (usize, bool) {
    let mut depth = 1usize;
    let mut index = start + 2;
    while index < units.len() {
        if starts_with(units, index, &[SLASH, STAR]) {
            depth += 1;
            index += 2;
        } else if starts_with(units, index, &[STAR, SLASH]) {
            depth -= 1;
            index += 2;
            if depth == 0 {
                return (index, true);
            }
        } else {
            index += 1;
        }
    }
    (units.len(), false)
}

/// Build the brace and parenthesis match table in one pass.
///
/// `table[open]` is the index of the balanced closing unit for a `{` or `(`,
/// or [`NO_MATCH`]. Preserved constructs are skipped, so a brace or parenthesis
/// inside a literal, identifier, comment, or marker never participates.
pub(crate) fn build_match_table(units: &[u16], tokens: &[Token]) -> Vec<usize> {
    let mut table = vec![NO_MATCH; units.len()];
    let mut braces: Vec<usize> = Vec::new();
    let mut parens: Vec<usize> = Vec::new();
    let mut token_index = 0usize;
    let mut index = 0usize;
    while index < units.len() {
        while token_index < tokens.len() && tokens[token_index].end <= index {
            token_index += 1;
        }
        if let Some(token) = tokens.get(token_index)
            && index == token.start
            && token.kind != TokenKind::Text
        {
            index = token.end;
            continue;
        }
        match units[index] {
            OPEN_BRACE => braces.push(index),
            CLOSE_BRACE => {
                if let Some(open) = braces.pop() {
                    table[open] = index;
                }
            }
            OPEN_PAREN => parens.push(index),
            CLOSE_PAREN => {
                if let Some(open) = parens.pop() {
                    table[open] = index;
                }
            }
            _ => {}
        }
        index += 1;
    }
    table
}

#[cfg(test)]
/// Write the ANSI form of a decoded bracket-identifier content.
///
/// Escaping is decoded and re-encoded, not copied: a `]]` escape and an
/// embedded `"` both become the ANSI doubled quote `""` (ADR 0017 section 2).
pub(crate) fn push_bracket_identifier(output: &mut Vec<u16>, content: &[u16]) {
    output.push(DOUBLE_QUOTE);
    let mut index = 0;
    while index < content.len() {
        if starts_with(content, index, &[BRACKET_CLOSE, BRACKET_CLOSE]) {
            output.extend_from_slice(&[DOUBLE_QUOTE, DOUBLE_QUOTE]);
            index += 2;
        } else if content[index] == DOUBLE_QUOTE {
            output.extend_from_slice(&[DOUBLE_QUOTE, DOUBLE_QUOTE]);
            index += 1;
        } else {
            output.push(content[index]);
            index += 1;
        }
    }
    output.push(DOUBLE_QUOTE);
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    /// The scanner-level normalizer: rewrite bracketed identifiers only.
    ///
    /// The wire normalizer composes this scan with the section 3 mappings in
    /// [`super::super::mappings`]; these tests pin the scanner boundary, so a
    /// mapping construct such as a plain `SELECT TOP n` stays untouched here.
    fn normalize_units(units: &[u16]) -> Vec<u16> {
        let rules = ScanRules {
            bracket_identifiers: true,
        };
        let mut output = Vec::with_capacity(units.len());
        for token in scan_units(units, &rules) {
            if token.kind == TokenKind::BracketIdentifier && token.terminated {
                push_bracket_identifier(&mut output, &units[token.start + 1..token.end - 1]);
            } else {
                output.extend_from_slice(&units[token.start..token.end]);
            }
        }
        output
    }

    /// Decode `CP_ACP` strictly and normalize the decoded units.
    fn normalize_ansi(bytes: &[u8]) -> String {
        let text = crate::platform::decode_ansi_strict(bytes).expect("valid CP_ACP");
        let units: Vec<u16> = text.encode_utf16().collect();
        let normalized = normalize_units(&units);
        String::from_utf16(&normalized).expect("valid UTF-16")
    }

    /// Load the hand-authored engine golden (`test-data/expected/`).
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
        normalize_ansi(&bytes)
    }

    fn string_cases<'a>(golden: &'a Value, group: &str) -> &'a [Value] {
        golden["engine"][group]
            .as_array()
            .unwrap_or_else(|| panic!("engine.{group} is an array"))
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
        for case in golden["engine"]["wide_cases"]
            .as_array()
            .expect("engine.wide_cases is an array")
        {
            let name = case_str(case, "name");
            let input = case_units(case, "input_units");
            let expected = case_units(case, "expected_units");
            assert_eq!(normalize_units(&input), expected, "wide_cases/{name}");
        }
    }

    #[test]
    fn bracket_identifiers_off_treats_bracket_as_text() {
        let rules = ScanRules {
            bracket_identifiers: false,
        };
        let units: Vec<u16> = "SELECT [col] FROM [t]".encode_utf16().collect();
        let tokens = scan_units(&units, &rules);
        assert_eq!(tokens.len(), 1, "the whole input is one ordinary text span");
        assert_eq!(tokens[0].kind, TokenKind::Text);
        assert_eq!((tokens[0].start, tokens[0].end), (0, units.len()));
        assert!(tokens[0].terminated);

        // `starts_construct` agrees: `[` opens no construct when the rule is
        // off, and still opens one when it is on.
        assert!(!starts_construct(&units, 7, &rules));
        assert!(starts_construct(
            &units,
            7,
            &ScanRules {
                bracket_identifiers: true,
            }
        ));

        // Other preserved constructs are still recognized with brackets off.
        let mixed: Vec<u16> = "SELECT 'a' FROM [t]".encode_utf16().collect();
        let tokens = scan_units(&mixed, &rules);
        let kinds: Vec<TokenKind> = tokens.iter().map(|token| token.kind).collect();
        assert_eq!(
            kinds,
            vec![TokenKind::Text, TokenKind::StringLiteral, TokenKind::Text]
        );
    }

    #[test]
    fn bracket_identifier_context_boundaries() {
        let allowed = [
            "", " ", "\t", "\r", "\n", "(", ",", ".", ";", "+", "-", "*", "/", "%", "=", "<", ">",
            "!", "&", "|", "^", "~", "{", "}", ":",
        ];
        for prefix in allowed {
            let input: Vec<u16> = format!("{prefix}[x]").encode_utf16().collect();
            let expected: Vec<u16> = format!("{prefix}\"x\"").encode_utf16().collect();
            assert_eq!(normalize_units(&input), expected, "prefix {prefix:?}");
        }

        let subscripts = ["a", "0", "_", "]", ")", "'", "\"", "?", "#", "é"];
        for prefix in subscripts {
            let input: Vec<u16> = format!("{prefix}[x]").encode_utf16().collect();
            assert_eq!(
                normalize_units(&input),
                input,
                "subscript prefix {prefix:?}"
            );
        }
    }
}
