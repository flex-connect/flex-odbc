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

use super::engine::{
    NO_MATCH, Token, TokenKind, build_match_table, push_bracket_identifier, scan_units,
};
use super::{Mode, Normalizer, Rewrite, ScanRules, SqlDialect, SqlText};

const OPEN_BRACE: u16 = b'{' as u16;
const OPEN_PAREN: u16 = b'(' as u16;
const CLOSE_PAREN: u16 = b')' as u16;
const COMMA: u16 = b',' as u16;
const QUESTION: u16 = b'?' as u16;
const DOT: u16 = b'.' as u16;
const SPACE: u16 = b' ' as u16;

/// The maximum nesting depth of recursive rewrites.
///
/// The outermost 64 nested constructs rewrite; the 65th and deeper pass
/// through verbatim as their whole original span.
const MAX_ESCAPE_DEPTH: usize = 64;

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

/// Which dialect's escape mapping rules a recursive rewrite applies.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum EscapeDialect {
    /// The default T-SQL/ODBC profile: `{fn name(args)}` unwraps generically,
    /// unknown braces are ordinary text, and `COUNT_BIG` is rewritten.
    Tsql,
    /// The ANSI/ODBC profile: Appendix E scalar functions map or pass through,
    /// unknown/malformed escapes keep their whole span, and no T-SQL rewrites
    /// apply.
    Ansi,
}

/// The `tsql` profile's single rewrite: today's T-SQL/ODBC mappings.
///
/// It composes the `TOP` rewrite, the ODBC escape and bracket-identifier
/// mappings, and the `COUNT_BIG` rewrite in one pass. Its output is
/// byte-identical to the pre-seam normalizer.
pub(crate) struct TsqlOdbcRewrite;

impl Rewrite for TsqlOdbcRewrite {
    fn name(&self) -> &'static str {
        "tsql-odbc"
    }

    fn rewrite(&self, text: &SqlText<'_>) -> Vec<u16> {
        let rules = ScanRules {
            bracket_identifiers: true,
        };
        match top_rewrite(text.units, &rules) {
            Some(rewritten) => rewritten,
            None => normalize_core(text.units, 0, &rules, EscapeDialect::Tsql),
        }
    }
}

/// The `ansi` profile's single rewrite: the shared ODBC escape rewrite.
///
/// It maps the ODBC escapes (`{d}`, `{t}`, `{ts}`, `{oj}`, `{interval}`, and
/// `{fn}` per the Appendix E scalar-function classification) to their ANSI
/// forms, leaves `{call}`, `{? = call}`, `{escape}`, `{guid}`, unknown
/// functions, and malformed escapes byte-for-byte unchanged, and applies no
/// T-SQL rewrites (`[identifier]`, `TOP`, and `COUNT_BIG` stay literal).
pub(crate) struct AnsiOdbcRewrite;

impl Rewrite for AnsiOdbcRewrite {
    fn name(&self) -> &'static str {
        "ansi-odbc"
    }

    fn rewrite(&self, text: &SqlText<'_>) -> Vec<u16> {
        let rules = ScanRules {
            bracket_identifiers: false,
        };
        normalize_core(text.units, 0, &rules, EscapeDialect::Ansi)
    }
}

/// Appendix E scalar functions renamed to their ANSI form (ODBC lowercase
/// name, canonical ANSI uppercase name).
const ANSI_RENAMES: &[(&str, &str)] = &[
    ("lcase", "LOWER"),
    ("ucase", "UPPER"),
    ("log", "LN"),
    ("curdate", "CURRENT_DATE"),
    ("curtime", "CURRENT_TIME"),
    ("now", "CURRENT_TIMESTAMP"),
    ("ifnull", "COALESCE"),
];

/// Appendix E scalar functions whose ANSI name has the same shape.
const ANSI_IDENTITY_FUNCTIONS: &[(&str, &str)] = &[
    ("bit_length", "BIT_LENGTH"),
    ("char_length", "CHAR_LENGTH"),
    ("character_length", "CHARACTER_LENGTH"),
    ("octet_length", "OCTET_LENGTH"),
    ("position", "POSITION"),
    ("substring", "SUBSTRING"),
    ("abs", "ABS"),
    ("acos", "ACOS"),
    ("asin", "ASIN"),
    ("atan", "ATAN"),
    ("atan2", "ATAN2"),
    ("ceiling", "CEILING"),
    ("cos", "COS"),
    ("cot", "COT"),
    ("degrees", "DEGREES"),
    ("exp", "EXP"),
    ("floor", "FLOOR"),
    ("log10", "LOG10"),
    ("mod", "MOD"),
    ("pi", "PI"),
    ("power", "POWER"),
    ("radians", "RADIANS"),
    ("round", "ROUND"),
    ("sign", "SIGN"),
    ("sin", "SIN"),
    ("sqrt", "SQRT"),
    ("tan", "TAN"),
    ("current_date", "CURRENT_DATE"),
    ("current_time", "CURRENT_TIME"),
    ("current_timestamp", "CURRENT_TIMESTAMP"),
    ("extract", "EXTRACT"),
    ("user", "USER"),
    ("cast", "CAST"),
];

/// Appendix E scalar functions recognized as ODBC escapes with no same-shape
/// ANSI equivalent: the whole escape span passes through unchanged.
const ANSI_PASSTHROUGH_FUNCTIONS: &[&str] = &[
    "ascii",
    "char",
    "concat",
    "difference",
    "insert",
    "left",
    "length",
    "locate",
    "ltrim",
    "repeat",
    "replace",
    "right",
    "rtrim",
    "soundex",
    "space",
    "rand",
    "truncate",
    "dayname",
    "dayofmonth",
    "dayofweek",
    "dayofyear",
    "hour",
    "minute",
    "month",
    "monthname",
    "quarter",
    "second",
    "timestampadd",
    "timestampdiff",
    "week",
    "year",
    "database",
];

/// ANSI niladic keywords emitted without parentheses when their argument list
/// is empty or whitespace-only.
const ANSI_NILADIC_KEYWORDS: &[&str] =
    &["CURRENT_DATE", "CURRENT_TIME", "CURRENT_TIMESTAMP", "USER"];

/// Normalize a `[u16]` code-unit SQL text to its ANSI form.
///
/// Thin wrapper over [`Normalizer::for_dialect`] for [`SqlDialect::Tsql`] in
/// [`Mode::Normalized`]. Applies the section 3 mappings and the
/// bracket-identifier rewrite in one scan. Literals, quoted identifiers,
/// comments, markers, and unrecognized text pass through unchanged; a wide
/// call keeps its lone surrogates because nothing round-trips through a Rust
/// `String`.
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

/// Rewrite a plain `SELECT TOP n` / `SELECT TOP (n)` to append
/// `FETCH FIRST n ROWS ONLY`, or return `None` when the text is not that form.
///
/// Only an integer-literal operand in the outermost `SELECT` is rewritten. A
/// `PERCENT`, `WITH TIES`, parameter, or expression operand, a top-level
/// `UNION`/`EXCEPT`/`INTERSECT`, a semicolon batch, a trailing line comment, a
/// top-level `OPTION` or `FOR` clause, a top-level `OFFSET`/`FETCH`/`LIMIT`,
/// a second top-level `TOP`, and any leading keyword other than `SELECT` leave
/// the text alone. The host never invents an `ORDER BY`, and the appended
/// clause never lands inside a line comment or after a trailing clause that
/// must stay last (ADR 0017 section 2).
fn top_rewrite(units: &[u16], rules: &ScanRules) -> Option<Vec<u16>> {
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
    if has_top_level_disqualifier(units, rules) || ends_with_line_comment(units, rules) {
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

    let mut output = normalize_core(&middle, 0, rules, EscapeDialect::Tsql);
    while matches!(output.last(), Some(&unit) if is_space(unit)) {
        output.pop();
    }
    output.push(SPACE);
    push_ascii(&mut output, "FETCH FIRST ");
    output.extend_from_slice(&units[digits_start..digits_end]);
    push_ascii(&mut output, " ROWS ONLY");
    Some(output)
}

/// The scanned view and dialect rules shared by the escape helpers.
struct EscapeScan<'a> {
    units: &'a [u16],
    tokens: &'a [Token],
    table: &'a [usize],
    rules: &'a ScanRules,
    dialect: EscapeDialect,
}

/// Apply the escape and bracket mappings without the `TOP` rewrite.
///
/// `depth` counts the enclosing recursive rewrites. At
/// [`MAX_ESCAPE_DEPTH`] and deeper, a construct is emitted verbatim as its
/// whole original span with no inner normalization.
fn normalize_core(
    units: &[u16],
    depth: usize,
    rules: &ScanRules,
    dialect: EscapeDialect,
) -> Vec<u16> {
    let tokens = scan_units(units, rules);
    let table = build_match_table(units, &tokens);
    let scan = EscapeScan {
        units,
        tokens: &tokens,
        table: &table,
        rules,
        dialect,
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
            if token.kind == TokenKind::BracketIdentifier && token.terminated {
                push_bracket_identifier(&mut output, &units[token.start + 1..token.end - 1]);
            } else {
                output.extend_from_slice(&units[token.start..token.end]);
            }
            index = token.end;
        } else if units[index] == OPEN_BRACE {
            match escape_span(units, &table, index, dialect) {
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
        } else if dialect == EscapeDialect::Tsql
            && is_ascii_letter(units[index])
            && (index == 0 || !is_word_unit(units[index - 1]))
            && let Some((after, replacement)) = rewrite_count_big(&scan, index, token_index, depth)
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
/// optional. At [`MAX_ESCAPE_DEPTH`] and deeper the whole original span is
/// returned verbatim.
fn rewrite_count_big(
    scan: &EscapeScan<'_>,
    start: usize,
    token_index: usize,
    depth: usize,
) -> Option<(usize, Vec<u16>)> {
    let units = scan.units;
    let tokens = scan.tokens;
    let table = scan.table;
    let rules = scan.rules;
    let dialect = scan.dialect;
    let (_, word_end) = word_at(units, start);
    if !word_eq(&units[start..word_end], "count_big") {
        return None;
    }
    let open = skip_space(units, word_end);
    if units.get(open) != Some(&OPEN_PAREN) {
        return None;
    }
    let close = table.get(open).copied().unwrap_or(NO_MATCH);
    if close == NO_MATCH {
        return None;
    }
    if is_qualified_name(units, tokens, start, token_index) {
        return None;
    }
    let after = close + 1;
    let (inner_start, inner_end) = trim(units, open + 1, close);
    if inner_start >= inner_end {
        return None;
    }
    let mut cursor = token_index;
    while cursor < tokens.len() && tokens[cursor].end <= after {
        cursor += 1;
    }
    let next = skip_space_and_comments(units, tokens, after, cursor);
    let (next_start, next_end) = word_at(units, next);
    if next_start == next && word_eq(&units[next_start..next_end], "over") {
        return None;
    }
    if depth >= MAX_ESCAPE_DEPTH {
        return Some((after, units[start..after].to_vec()));
    }

    let mut output = Vec::new();
    push_ascii(&mut output, "CAST(COUNT(");
    output.extend_from_slice(&normalize_core(
        &units[inner_start..inner_end],
        depth + 1,
        rules,
        dialect,
    ));
    push_ascii(&mut output, ") AS BIGINT)");
    Some((after, output))
}

/// Whether the word at `start` carries a `.` qualifier before it, allowing
/// whitespace and comments around the dot.
fn is_qualified_name(units: &[u16], tokens: &[Token], start: usize, token_index: usize) -> bool {
    let mut index = start;
    let mut position = token_index;
    loop {
        while index > 0 && is_space(units[index - 1]) {
            index -= 1;
        }
        if index == 0 {
            return false;
        }
        while position > 0 && tokens[position - 1].end >= index {
            position -= 1;
        }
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
///
/// Under the ANSI profile every balanced brace span is an escape candidate:
/// an unknown keyword or malformed body is emitted verbatim as the whole span,
/// including any nested escape inside it.
fn escape_span(
    units: &[u16],
    table: &[usize],
    open: usize,
    dialect: EscapeDialect,
) -> Option<usize> {
    let close = table.get(open).copied().unwrap_or(NO_MATCH);
    if dialect == EscapeDialect::Ansi {
        return if close == NO_MATCH {
            None
        } else {
            Some(close + 1)
        };
    }
    let keyword_start = skip_space(units, open + 1);
    let assignment_call = units.get(keyword_start) == Some(&QUESTION);
    if !assignment_call && !is_escape_keyword(units, keyword_start) {
        return None;
    }
    if close == NO_MATCH {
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
    let dialect = scan.dialect;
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
        let token = token_at_from(tokens, token_index, value_start)?;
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
            dialect,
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
            dialect,
        ));
    }

    if word_eq(keyword, "fn") {
        if dialect == EscapeDialect::Ansi {
            return map_ansi_fn(scan, keyword_end, end, token_index, depth);
        }
        let function_start = skip_space(units, keyword_end);
        let (name_start, name_end) = word_at(units, function_start);
        if name_start != function_start || name_start == name_end {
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
        let name = &units[name_start..name_end];
        if !word_eq(name, "convert") {
            // Any other scalar function: drop `{ fn ` and the trailing `}` and
            // normalize the arguments in this same pass, so brackets and nested
            // escapes reach the fixed point in one call.
            return Some(normalize_core(
                &units[function_start..close],
                depth + 1,
                rules,
                dialect,
            ));
        }

        let args_start = paren + 1;
        let args_end = close - 1;
        return map_convert(scan, args_start, args_end, token_index, depth);
    }

    // `guid`, `call`, `escape`, and `{? = call ...}` pass through unchanged.
    None
}

/// Map an ANSI-profile `{fn scalar-function}` escape.
///
/// Returns `None` to emit the whole original span verbatim: a pass-through
/// Appendix E function, an unknown function, or a malformed shape.
fn map_ansi_fn(
    scan: &EscapeScan<'_>,
    keyword_end: usize,
    end: usize,
    token_index: usize,
    depth: usize,
) -> Option<Vec<u16>> {
    let units = scan.units;
    let table = scan.table;
    let rules = scan.rules;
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
    let args_start = paren + 1;
    let args_end = close - 1;
    let name = &units[name_start..name_end];
    if word_eq(name, "convert") {
        return map_convert(scan, args_start, args_end, token_index, depth);
    }
    if ANSI_PASSTHROUGH_FUNCTIONS
        .iter()
        .any(|function| word_eq(name, function))
    {
        return None;
    }
    let target = ANSI_RENAMES
        .iter()
        .chain(ANSI_IDENTITY_FUNCTIONS.iter())
        .find(|(odbc, _)| word_eq(name, odbc))
        .map(|(_, ansi)| *ansi)?;
    let (trim_start, trim_end) = trim(units, args_start, args_end);
    let niladic = trim_start >= trim_end && ANSI_NILADIC_KEYWORDS.contains(&target);
    let mut output = Vec::new();
    push_ascii(&mut output, target);
    if !niladic {
        output.push(OPEN_PAREN);
        output.extend_from_slice(&normalize_core(
            &units[args_start..args_end],
            depth + 1,
            rules,
            EscapeDialect::Ansi,
        ));
        output.push(CLOSE_PAREN);
    }
    Some(output)
}

/// Map `{fn CONVERT(value, sql_type)}` to `CAST(value AS <ANSI type>)`.
///
/// Returns `None` for a wrong arity, an empty argument, or a `sql_type`
/// outside the 21-entry map, so the whole escape span passes through.
fn map_convert(
    scan: &EscapeScan<'_>,
    args_start: usize,
    args_end: usize,
    token_index: usize,
    depth: usize,
) -> Option<Vec<u16>> {
    let units = scan.units;
    let tokens = scan.tokens;
    let table = scan.table;
    let rules = scan.rules;
    let dialect = scan.dialect;
    let mut cursor = token_index;
    while cursor < tokens.len() && tokens[cursor].end <= args_start {
        cursor += 1;
    }
    let comma = find_top_level_comma(units, tokens, table, args_start, args_end, cursor)?;
    let mut second_cursor = cursor;
    while second_cursor < tokens.len() && tokens[second_cursor].end <= comma + 1 {
        second_cursor += 1;
    }
    if find_top_level_comma(units, tokens, table, comma + 1, args_end, second_cursor).is_some() {
        return None;
    }
    let (expr_start, expr_end) = trim(units, args_start, comma);
    let (type_start, type_end) = trim(units, comma + 1, args_end);
    if expr_start >= expr_end || type_start >= type_end {
        return None;
    }
    let ansi_type = convert_type(&units[type_start..type_end])?;

    let mut output = Vec::new();
    push_ascii(&mut output, "CAST(");
    output.extend_from_slice(&normalize_core(
        &units[expr_start..expr_end],
        depth + 1,
        rules,
        dialect,
    ));
    push_ascii(&mut output, " AS ");
    push_ascii(&mut output, ansi_type);
    output.push(CLOSE_PAREN);
    Some(output)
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

/// The explicit ANSI target type for an ODBC `sql_type`, case-insensitively.
fn convert_type(sql_type: &[u16]) -> Option<&'static str> {
    CONVERT_TYPES
        .iter()
        .find(|(odbc, _)| word_eq(sql_type, odbc))
        .map(|(_, ansi)| *ansi)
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

/// The first comma at parenthesis depth zero within `start..end`.
fn find_top_level_comma(
    units: &[u16],
    tokens: &[Token],
    table: &[usize],
    start: usize,
    end: usize,
    mut token_index: usize,
) -> Option<usize> {
    let mut index = start;
    while index < end {
        while token_index < tokens.len() && tokens[token_index].end <= index {
            token_index += 1;
        }
        if let Some(token) = tokens.get(token_index)
            && index == token.start
            && token.kind != TokenKind::Text
        {
            index = token.end.min(end);
            continue;
        }
        match units[index] {
            OPEN_PAREN => {
                let close = table.get(index).copied().unwrap_or(NO_MATCH);
                if close == NO_MATCH || close >= end {
                    return None;
                }
                index = close + 1;
            }
            CLOSE_PAREN => return None,
            COMMA => return Some(index),
            _ => index += 1,
        }
    }
    None
}

/// Whether the text contains something at the top level that disqualifies the
/// `TOP` rewrite: a `;` batch separator, one of the set operators
/// `UNION`/`EXCEPT`/`INTERSECT`, a trailing `OPTION`/`FOR` clause, a top-level
/// `OFFSET`/`FETCH`/`LIMIT`, or a second top-level `TOP`.
fn has_top_level_disqualifier(units: &[u16], rules: &ScanRules) -> bool {
    let tokens = scan_units(units, rules);
    let mut depth = 0usize;
    let mut top_count = 0usize;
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
            if depth == 0 {
                if [
                    "union",
                    "except",
                    "intersect",
                    "option",
                    "for",
                    "offset",
                    "fetch",
                    "limit",
                ]
                .iter()
                .any(|keyword| word_eq(word, keyword))
                {
                    return true;
                }
                if word_eq(word, "top") {
                    top_count += 1;
                    if top_count >= 2 {
                        return true;
                    }
                }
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
fn ends_with_line_comment(units: &[u16], rules: &ScanRules) -> bool {
    let mut end = units.len();
    while end > 0 && is_space(units[end - 1]) {
        end -= 1;
    }
    if end == 0 {
        return false;
    }
    let tokens = scan_units(units, rules);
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
fn skip_space_and_comments(
    units: &[u16],
    tokens: &[Token],
    start: usize,
    mut token_index: usize,
) -> usize {
    let mut index = start;
    loop {
        index = skip_space(units, index);
        while token_index < tokens.len() && tokens[token_index].end <= index {
            token_index += 1;
        }
        match tokens.get(token_index) {
            Some(token)
                if index == token.start
                    && matches!(token.kind, TokenKind::LineComment | TokenKind::BlockComment) =>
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

    #[test]
    fn ansi_normalizer_returns_decoded_string() {
        let bytes = crate::platform::encode_ansi("SELECT [café] FROM t");
        assert_eq!(
            normalize_ansi(&bytes).as_deref(),
            Some("SELECT \"café\" FROM t")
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
    fn deeply_nested_count_big_is_capped_at_max_escape_depth() {
        let depth = 10_000usize;
        let mut input = String::new();
        for _ in 0..depth {
            input.push_str("COUNT_BIG(");
        }
        input.push('x');
        for _ in 0..depth {
            input.push(')');
        }

        let mut expected = String::new();
        for _ in 0..MAX_ESCAPE_DEPTH {
            expected.push_str("CAST(COUNT(");
        }
        for _ in 0..(depth - MAX_ESCAPE_DEPTH) {
            expected.push_str("COUNT_BIG(");
        }
        expected.push('x');
        for _ in 0..(depth - MAX_ESCAPE_DEPTH) {
            expected.push(')');
        }
        for _ in 0..MAX_ESCAPE_DEPTH {
            expected.push_str(") AS BIGINT)");
        }

        assert_eq!(normalize_str(&input), expected);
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
    fn top_rewrite_disqualifies_offset_fetch_limit_and_second_top() {
        let disqualifiers = [
            "SELECT TOP 5 a FROM t ORDER BY a OFFSET 10 ROWS FETCH NEXT 5 ROWS ONLY",
            "SELECT TOP 5 a FROM t ORDER BY a OFFSET 10 ROWS",
            "SELECT TOP 5 a FROM t FETCH FIRST 5 ROWS ONLY",
            "SELECT TOP 5 a FROM t LIMIT 10",
            "SELECT TOP 5 TOP 3 a FROM t",
            "SELECT TOP 5 a FROM t WHERE top = 1",
        ];
        for input in disqualifiers {
            assert_eq!(ansi_roundtrip(input), input, "{input}");
        }

        let rewritten = [
            (
                "SELECT TOP 5 a FROM t WHERE x = 'OFFSET'",
                "SELECT a FROM t WHERE x = 'OFFSET' FETCH FIRST 5 ROWS ONLY",
            ),
            (
                "SELECT TOP 5 a FROM t WHERE x = \"LIMIT\"",
                "SELECT a FROM t WHERE x = \"LIMIT\" FETCH FIRST 5 ROWS ONLY",
            ),
            (
                "SELECT TOP 5 a FROM t WHERE x = [FETCH]",
                "SELECT a FROM t WHERE x = \"FETCH\" FETCH FIRST 5 ROWS ONLY",
            ),
            (
                "SELECT TOP 5 a FROM t WHERE x = 1 /* OFFSET */",
                "SELECT a FROM t WHERE x = 1 /* OFFSET */ FETCH FIRST 5 ROWS ONLY",
            ),
            (
                "SELECT TOP 5 a FROM t WHERE x = (SELECT TOP 2 b FROM u)",
                "SELECT a FROM t WHERE x = (SELECT TOP 2 b FROM u) FETCH FIRST 5 ROWS ONLY",
            ),
        ];
        for (input, expected) in rewritten {
            assert_eq!(ansi_roundtrip(input), expected, "{input}");
        }
    }
}
