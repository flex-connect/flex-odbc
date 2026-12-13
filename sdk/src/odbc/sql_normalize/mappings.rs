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
//! passes through code unit for code unit, and the output is idempotent.
//!
//! While the normalized-SQL epic is in flight the layer is map-or-reject: a
//! recognized T-SQL-only construct ([`super::mappings::Rejection`]) is reported
//! instead of being forwarded. The decision inspects only the scanner's
//! ordinary-text spans, so a rejected word inside a literal, comment, quoted
//! identifier, or bracketed identifier never matches; the mapping output of
//! forwarded text is unchanged.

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

/// The exact diagnostic prefix the host reports for a rejected construct.
const REJECTION_PREFIX: &str = "T-SQL-only construct rejected by host SQL normalization: ";

/// The single-word statement-initial `SET` directives and their canonical
/// construct spelling (ADR 0017 section 3, detection rules).
const SET_DIRECTIVES: &[(&str, &str)] = &[
    ("nocount", "SET NOCOUNT"),
    ("xact_abort", "SET XACT_ABORT"),
    ("ansi_nulls", "SET ANSI_NULLS"),
    ("ansi_padding", "SET ANSI_PADDING"),
    ("ansi_warnings", "SET ANSI_WARNINGS"),
    ("arithabort", "SET ARITHABORT"),
    ("concat_null_yields_null", "SET CONCAT_NULL_YIELDS_NULL"),
    ("datefirst", "SET DATEFIRST"),
    ("dateformat", "SET DATEFORMAT"),
    ("fmtonly", "SET FMTONLY"),
    ("implicit_transactions", "SET IMPLICIT_TRANSACTIONS"),
    ("language", "SET LANGUAGE"),
    ("lock_timeout", "SET LOCK_TIMEOUT"),
    ("noexec", "SET NOEXEC"),
    ("quoted_identifier", "SET QUOTED_IDENTIFIER"),
    ("rowcount", "SET ROWCOUNT"),
    ("textsize", "SET TEXTSIZE"),
    ("showplan_all", "SET SHOWPLAN_ALL"),
    ("showplan_text", "SET SHOWPLAN_TEXT"),
    ("showplan_xml", "SET SHOWPLAN_XML"),
];

/// The `SET STATISTICS <group>` directives and their canonical spelling.
const STATISTICS_DIRECTIVES: &[(&str, &str)] = &[
    ("io", "SET STATISTICS IO"),
    ("profile", "SET STATISTICS PROFILE"),
    ("time", "SET STATISTICS TIME"),
    ("xml", "SET STATISTICS XML"),
];

/// A recognized T-SQL-only construct that the host normalizer rejects.
///
/// The construct string is the golden fixture's spelling (`SET NOCOUNT`,
/// `TOP PERCENT`, and so on); [`Rejection::message`] is the exact diagnostic
/// text the SQL-bearing entrypoints report.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rejection {
    construct: &'static str,
}

impl Rejection {
    fn new(construct: &'static str) -> Self {
        Self { construct }
    }

    /// The rejected construct's canonical spelling.
    pub fn construct(self) -> &'static str {
        self.construct
    }

    /// The exact SQLGetDiagRec message text for this rejection.
    pub fn message(self) -> String {
        format!("{REJECTION_PREFIX}{}", self.construct)
    }
}

/// Normalize a `[u16]` code-unit SQL text to its ANSI form.
///
/// Applies the section 3 mappings and the bracket-identifier rewrite in one
/// scan. Literals, quoted identifiers, comments, markers, and unrecognized text
/// pass through unchanged; a wide call keeps its lone surrogates because
/// nothing round-trips through a Rust `String`. A recognized T-SQL-only
/// construct is rejected before any mapping.
pub fn normalize_units(units: &[u16]) -> Result<Vec<u16>, Rejection> {
    let tokens = scan_units(units);
    if let Some(construct) = detect_rejection(units, &tokens) {
        return Err(Rejection::new(construct));
    }
    Ok(match top_rewrite(units) {
        Some(rewritten) => rewritten,
        None => normalize_core(units),
    })
}

/// Normalize SQL text supplied through an ANSI entrypoint.
///
/// The input is decoded from the active code page, normalized, and re-encoded
/// to the active code page. A recognized T-SQL-only construct is rejected.
pub fn normalize_ansi(bytes: &[u8]) -> Result<Vec<u8>, Rejection> {
    let text = crate::platform::decode_ansi(bytes);
    let units: Vec<u16> = text.encode_utf16().collect();
    let normalized = normalize_units(&units)?;
    let text = String::from_utf16_lossy(&normalized);
    Ok(crate::platform::encode_ansi(&text))
}

/// Decide which recognized T-SQL-only construct, if any, rejects the text.
///
/// Only ordinary-text spans are inspected. When several constructs occur, the
/// first in the documented priority order names the diagnostic.
fn detect_rejection(units: &[u16], tokens: &[Token]) -> Option<&'static str> {
    statement_set_rejection(units, tokens)
        .or_else(|| go_rejection(units, tokens))
        .or_else(|| temp_table_rejection(units, tokens))
        .or_else(|| binary_literal_rejection(units, tokens))
        .or_else(|| uniqueidentifier_rejection(units, tokens))
        .or_else(|| top_rejection(units, tokens))
        .or_else(|| call_rejection(units, tokens, "isnull", "ISNULL call"))
        .or_else(|| call_rejection(units, tokens, "getdate", "GETDATE call"))
}

/// A statement-initial `SET` followed by a known T-SQL session directive.
///
/// Leading whitespace and `--`/`/* */` comments are skipped; the first word
/// must then be `SET`. A leading literal, identifier, marker, or punctuation
/// makes `SET` non-initial and forwards.
fn statement_set_rejection(units: &[u16], tokens: &[Token]) -> Option<&'static str> {
    let (set_start, set_end) = first_word(units, tokens)?;
    if !word_eq(&units[set_start..set_end], "set") {
        return None;
    }

    let directive = skip_space(units, set_end);
    let (word_start, word_end) = word_at(units, directive);
    if word_start != directive {
        return None;
    }
    let word = &units[word_start..word_end];

    if let Some((_, construct)) = SET_DIRECTIVES
        .iter()
        .find(|(directive, _)| word_eq(word, directive))
    {
        return Some(construct);
    }

    if word_eq(word, "transaction") {
        let isolation = skip_space(units, word_end);
        let (isolation_start, isolation_end) = word_at(units, isolation);
        if isolation_start == isolation
            && word_eq(&units[isolation_start..isolation_end], "isolation")
        {
            let level = skip_space(units, isolation_end);
            let (level_start, level_end) = word_at(units, level);
            if level_start == level && word_eq(&units[level_start..level_end], "level") {
                return Some("SET TRANSACTION ISOLATION LEVEL");
            }
        }
        return None;
    }

    if word_eq(word, "statistics") {
        let group = skip_space(units, word_end);
        let (group_start, group_end) = word_at(units, group);
        if group_start == group {
            let group = &units[group_start..group_end];
            if let Some((_, construct)) = STATISTICS_DIRECTIVES
                .iter()
                .find(|(directive, _)| word_eq(group, directive))
            {
                return Some(construct);
            }
        }
    }

    None
}

/// A standalone `GO` batch-separator line.
fn go_rejection(units: &[u16], tokens: &[Token]) -> Option<&'static str> {
    let mut line_start = 0usize;
    loop {
        let line_end = units[line_start..]
            .iter()
            .position(|&unit| unit == b'\n' as u16)
            .map_or(units.len(), |offset| line_start + offset);
        if line_is_ordinary_text(tokens, line_start, line_end) {
            let (start, end) = trim(units, line_start, line_end);
            if end > start && word_eq(&units[start..end], "go") {
                return Some("GO batch separator");
            }
        }
        if line_end >= units.len() {
            return None;
        }
        line_start = line_end + 1;
    }
}

/// An unquoted `#name` / `##name` temp-table identifier.
fn temp_table_rejection(units: &[u16], tokens: &[Token]) -> Option<&'static str> {
    let hash = b'#' as u16;
    for token in tokens.iter().filter(|token| token.kind == TokenKind::Text) {
        let mut index = token.start;
        while index < token.end {
            if units[index] == hash && index + 1 < token.end && is_word_unit(units[index + 1]) {
                return Some("temp table identifier");
            }
            index += 1;
        }
    }
    None
}

/// A `0x`/`0X` binary literal followed by a hex digit.
fn binary_literal_rejection(units: &[u16], tokens: &[Token]) -> Option<&'static str> {
    let zero = b'0' as u16;
    let lower_x = b'x' as u16;
    let upper_x = b'X' as u16;
    for token in tokens.iter().filter(|token| token.kind == TokenKind::Text) {
        let mut index = token.start;
        while index + 2 < token.end {
            if units[index] == zero
                && (units[index + 1] == lower_x || units[index + 1] == upper_x)
                && is_ascii_hexdigit(units[index + 2])
            {
                return Some("binary literal");
            }
            index += 1;
        }
    }
    None
}

/// The bare `uniqueidentifier` type word.
fn uniqueidentifier_rejection(units: &[u16], tokens: &[Token]) -> Option<&'static str> {
    for (start, end) in text_words(units, tokens) {
        if word_eq(&units[start..end], "uniqueidentifier") {
            return Some("uniqueidentifier type");
        }
    }
    None
}

/// A `TOP` clause that is not the mapped plain outermost `SELECT TOP n`.
fn top_rejection(units: &[u16], tokens: &[Token]) -> Option<&'static str> {
    let positions = top_clause_positions(units, tokens);
    if positions.is_empty() {
        return None;
    }
    // A plain outermost `SELECT TOP n` / `TOP (n)` is the one clause
    // `top_rewrite` moves; every other clause rejects.
    let allowed = if top_rewrite(units).is_some() {
        positions.first().copied()
    } else {
        None
    };
    for position in positions {
        if Some(position) == allowed {
            continue;
        }
        return Some(classify_top(units, tokens, position));
    }
    None
}

/// The word-start of every `TOP` clause in ordinary text, left to right.
///
/// A `top` word not followed, after optional whitespace, by a digit, `(`, or
/// `@` (where a clause operand would be) is an identifier and does not count.
fn top_clause_positions(units: &[u16], tokens: &[Token]) -> Vec<usize> {
    let mut positions = Vec::new();
    for (start, end) in text_words(units, tokens) {
        if !word_eq(&units[start..end], "top") {
            continue;
        }
        let operand = skip_space(units, end);
        let begins_clause = units
            .get(operand)
            .is_some_and(|&unit| is_ascii_digit(unit) || unit == OPEN_PAREN || unit == b'@' as u16);
        if begins_clause {
            positions.push(start);
        }
    }
    positions
}

/// Classify a non-plain `TOP` clause into its construct string.
fn classify_top(units: &[u16], tokens: &[Token], top_start: usize) -> &'static str {
    let (_, top_end) = word_at(units, top_start);
    let operand = skip_space(units, top_end);
    let (kind, after_operand) = top_operand(units, tokens, operand);

    let mut next = skip_space(units, after_operand);
    let (word_start, word_end) = word_at(units, next);
    if word_start == next {
        if word_eq(&units[word_start..word_end], "percent") {
            return "TOP PERCENT";
        }
        if word_eq(&units[word_start..word_end], "with") {
            next = skip_space(units, word_end);
            let (ties_start, ties_end) = word_at(units, next);
            if ties_start == next && word_eq(&units[ties_start..ties_end], "ties") {
                return "TOP WITH TIES";
            }
        }
    }

    match kind {
        TopOperandKind::Parameter => "TOP parameter",
        TopOperandKind::Expression => "TOP expression",
        TopOperandKind::Integer => {
            let leading = first_word(units, tokens);
            let is_update =
                leading.is_some_and(|(start, end)| word_eq(&units[start..end], "update"));
            let is_delete =
                leading.is_some_and(|(start, end)| word_eq(&units[start..end], "delete"));
            if is_update {
                return "TOP in UPDATE";
            }
            if is_delete {
                return "TOP in DELETE";
            }
            if paren_depth_at(units, tokens, top_start) > 0 {
                return "TOP nested";
            }
            if has_top_level_set_operator(units, tokens) {
                return "TOP in UNION";
            }
            "TOP not plain"
        }
        TopOperandKind::NotClause => "TOP not plain",
    }
}

/// The shape of a `TOP` clause operand and the index just past it.
#[derive(Clone, Copy)]
enum TopOperandKind {
    Integer,
    Parameter,
    Expression,
    NotClause,
}

/// Classify a `TOP` operand and return the index just past it.
fn top_operand(units: &[u16], tokens: &[Token], operand: usize) -> (TopOperandKind, usize) {
    let Some(&first) = units.get(operand) else {
        return (TopOperandKind::NotClause, operand);
    };
    if first == b'@' as u16 {
        let mut end = operand + 1;
        while end < units.len() && is_word_unit(units[end]) {
            end += 1;
        }
        return (TopOperandKind::Parameter, end);
    }
    if first == OPEN_PAREN {
        let after = find_matching_paren(units, tokens, operand).unwrap_or(operand + 1);
        let inner = skip_space(units, operand + 1);
        if units.get(inner) == Some(&(b'@' as u16)) {
            return (TopOperandKind::Parameter, after);
        }
        let (digits_start, digits_end) = digits_at(units, inner);
        if digits_start != digits_end && skip_space(units, digits_end) == after - 1 {
            return (TopOperandKind::Integer, after);
        }
        return (TopOperandKind::Expression, after);
    }
    if is_ascii_digit(first) {
        let (_, digits_end) = digits_at(units, operand);
        return (TopOperandKind::Integer, digits_end);
    }
    (TopOperandKind::NotClause, operand)
}

/// Whether `units` contains a top-level `UNION`, `EXCEPT`, or `INTERSECT`.
fn has_top_level_set_operator(units: &[u16], tokens: &[Token]) -> bool {
    let mut depth = 0usize;
    let mut index = 0usize;
    while index < units.len() {
        if let Some(token) = token_at(tokens, index)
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
        } else if depth == 0 && is_ascii_letter(unit) {
            let (_, word_end) = word_at(units, index);
            let word = &units[index..word_end];
            if ["union", "except", "intersect"]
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

/// The parenthesis depth at `index`, ignoring preserved constructs.
fn paren_depth_at(units: &[u16], tokens: &[Token], index: usize) -> usize {
    let mut depth = 0usize;
    let mut cursor = 0usize;
    while cursor < index {
        if let Some(token) = token_at(tokens, cursor)
            && token.kind != TokenKind::Text
        {
            cursor = token.end;
            continue;
        }
        match units[cursor] {
            OPEN_PAREN => depth += 1,
            CLOSE_PAREN => depth = depth.saturating_sub(1),
            _ => {}
        }
        cursor += 1;
    }
    depth
}

/// An `isnull` or `getdate` word immediately followed, after optional
/// whitespace, by an open parenthesis.
fn call_rejection(
    units: &[u16],
    tokens: &[Token],
    name: &str,
    construct: &'static str,
) -> Option<&'static str> {
    for (start, end) in text_words(units, tokens) {
        if !word_eq(&units[start..end], name) {
            continue;
        }
        let paren = skip_space(units, end);
        if units.get(paren) == Some(&OPEN_PAREN) {
            return Some(construct);
        }
    }
    None
}

/// The first word of the statement, skipping leading whitespace and comments.
fn first_word(units: &[u16], tokens: &[Token]) -> Option<(usize, usize)> {
    for token in tokens {
        match token.kind {
            TokenKind::LineComment | TokenKind::BlockComment => continue,
            TokenKind::Text => {
                let start = skip_space(units, token.start);
                if start >= token.end {
                    continue;
                }
                let (word_start, word_end) = word_at(units, start);
                if word_start == word_end {
                    return None;
                }
                return Some((word_start, word_end));
            }
            _ => return None,
        }
    }
    None
}

/// Every word in the scanner's ordinary-text spans, half-open as `start..end`.
fn text_words(units: &[u16], tokens: &[Token]) -> Vec<(usize, usize)> {
    let mut words = Vec::new();
    for token in tokens.iter().filter(|token| token.kind == TokenKind::Text) {
        let mut index = token.start;
        while index < token.end {
            if is_word_unit(units[index]) && (index == 0 || !is_word_unit(units[index - 1])) {
                let (_, word_end) = word_at(units, index);
                let word_end = word_end.min(token.end);
                words.push((index, word_end));
                index = word_end.max(index + 1);
            } else {
                index += 1;
            }
        }
    }
    words
}

/// Whether every unit of the `start..end` line belongs to an ordinary-text
/// span.
fn line_is_ordinary_text(tokens: &[Token], start: usize, end: usize) -> bool {
    let mut index = tokens.partition_point(|token| token.end <= start);
    while index < tokens.len() && tokens[index].start < end {
        if tokens[index].kind != TokenKind::Text {
            return false;
        }
        index += 1;
    }
    true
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
        } else {
            output.push(units[index]);
            index += 1;
        }
    }
    output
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

fn is_ascii_hexdigit(unit: u16) -> bool {
    is_ascii_digit(unit)
        || (b'A' as u16..=b'F' as u16).contains(&unit)
        || (b'a' as u16..=b'f' as u16).contains(&unit)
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
        let normalized = normalize_ansi(&bytes)
            .unwrap_or_else(|rejection| panic!("{input:?} rejected as {}", rejection.construct()));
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
            assert_eq!(
                normalize_units(&input).expect("wide case is not rejected"),
                expected,
                "wide_cases/{name}"
            );
        }
    }

    #[test]
    fn rejection_cases_reject_with_the_exact_construct_and_message() {
        let golden = golden();
        for case in golden["rejections"]["cases"]
            .as_array()
            .expect("rejections.cases is an array")
        {
            let name = case_str(case, "name");
            let input = case_str(case, "input");
            let construct = case_str(case, "construct");
            let bytes = crate::platform::encode_ansi(input);
            let rejection = normalize_ansi(&bytes).unwrap_err();
            assert_eq!(rejection.construct(), construct, "{name}");
            assert_eq!(
                rejection.message(),
                format!("T-SQL-only construct rejected by host SQL normalization: {construct}"),
                "{name}"
            );
        }
    }

    #[test]
    fn wide_rejection_cases_reject_without_a_string_round_trip() {
        let golden = golden();
        for case in golden["rejections"]["wide_cases"]
            .as_array()
            .expect("rejections.wide_cases is an array")
        {
            let name = case_str(case, "name");
            let input = case_units(case, "input_units");
            let construct = case_str(case, "construct");
            let rejection = normalize_units(&input).unwrap_err();
            assert_eq!(rejection.construct(), construct, "{name}");
        }
    }

    #[test]
    fn non_plain_top_rejects_instead_of_passing_through() {
        for (input, construct) in [
            ("SELECT TOP 3 a FROM t -- note", "TOP not plain"),
            ("SELECT TOP 3 a FROM t -- note\n", "TOP not plain"),
            ("SELECT TOP (3) a FROM t -- note\n", "TOP not plain"),
            ("SELECT TOP 3 a FROM t OPTION (RECOMPILE)", "TOP not plain"),
            ("SELECT TOP 3 a FROM t FOR JSON PATH", "TOP not plain"),
            ("SELECT TOP (3) a FROM t FOR XML PATH('x')", "TOP not plain"),
            (
                "SELECT TOP 3 a FROM t EXCEPT SELECT a FROM u",
                "TOP in UNION",
            ),
            (
                "SELECT TOP 3 a FROM t INTERSECT SELECT a FROM u",
                "TOP in UNION",
            ),
        ] {
            let bytes = crate::platform::encode_ansi(input);
            let rejection = normalize_ansi(&bytes).unwrap_err();
            assert_eq!(rejection.construct(), construct, "{input:?}");
        }
    }

    #[test]
    fn function_calls_reject_instead_of_passing_through() {
        for (input, construct) in [
            ("SELECT GETDATE()", "GETDATE call"),
            ("SELECT {fn GETDATE()}", "GETDATE call"),
            ("SELECT ISNULL(a, 0) FROM t", "ISNULL call"),
        ] {
            let bytes = crate::platform::encode_ansi(input);
            let rejection = normalize_ansi(&bytes).unwrap_err();
            assert_eq!(rejection.construct(), construct, "{input:?}");
        }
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
