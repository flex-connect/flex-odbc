//! Parameter-marker scanning for host-local statement metadata.
//!
//! `SQLNumParams` reports the number of parameter markers (`?`) in the prepared
//! statement. The host has the prepared text, so it can answer without a
//! sidecar round trip. The scan skips literals, quoted identifiers, comments,
//! and — only under a [`ScanRules`] that preserves bracketed identifiers — a
//! `[` that starts an identifier; an unterminated construct swallows the rest
//! of the text, so a malformed statement never reports a spurious count.
//! Production profiles all use `bracket_identifiers: false` (ADR 0043).

use crate::odbc::sql_normalize::ScanRules;
use crate::odbc::sql_normalize::engine::bracket_starts_identifier;
use crate::odbc::*;

/// Count the `?` parameter markers in a statement's text.
///
/// Brackets are ordinary text (`bracket_identifiers: false`), matching every
/// production [`ScanRules`] (ADR 0043). A marker inside a single-quoted string,
/// a double-quoted identifier, a `--` line comment, or a (possibly nested)
/// `/* */` block comment is not counted; a marker after `[` is counted.
pub fn parameter_marker_count(sql: &str) -> usize {
    parameter_marker_count_with_rules(
        sql,
        &ScanRules {
            bracket_identifiers: false,
        },
    )
}

/// Count the `?` parameter markers under a dialect profile's preserved-construct
/// rules.
///
/// The scan runs on UTF-16 code units so a non-ASCII preceding character is not
/// a bracket start. A `[` skips a bracketed identifier (with `]]`) only when
/// `rules.bracket_identifiers` is true and the same predicate the normalizer
/// uses holds on the preceding code unit; otherwise `[` is ordinary text and a
/// `?` after it counts.
pub(crate) fn parameter_marker_count_with_rules(sql: &str, rules: &ScanRules) -> usize {
    const SINGLE_QUOTE: u16 = b'\'' as u16;
    const DOUBLE_QUOTE: u16 = b'"' as u16;
    const BRACKET_OPEN: u16 = b'[' as u16;
    const HYPHEN: u16 = b'-' as u16;
    const SLASH: u16 = b'/' as u16;
    const STAR: u16 = b'*' as u16;
    const QUESTION: u16 = b'?' as u16;

    let units: Vec<u16> = sql.encode_utf16().collect();
    let mut count = 0;
    let mut index = 0;
    while index < units.len() {
        let unit = units[index];
        index = if unit == SINGLE_QUOTE {
            skip_quoted(&units, index, b'\'')
        } else if unit == DOUBLE_QUOTE {
            skip_quoted(&units, index, b'"')
        } else if unit == BRACKET_OPEN {
            if rules.bracket_identifiers && bracket_starts_identifier(&units, index) {
                skip_bracketed(&units, index)
            } else {
                index + 1
            }
        } else if unit == HYPHEN && units.get(index + 1) == Some(&HYPHEN) {
            skip_line_comment(&units, index)
        } else if unit == SLASH && units.get(index + 1) == Some(&STAR) {
            skip_block_comment(&units, index)
        } else if unit == QUESTION {
            count += 1;
            index + 1
        } else {
            index + 1
        };
    }
    count
}

/// The index of the first code unit after a quoted string or identifier that
/// opens at `start`, honoring the doubled-delimiter escape.
fn skip_quoted(units: &[u16], start: usize, delimiter: u8) -> usize {
    let delimiter = u16::from(delimiter);
    let mut index = start + 1;
    while index < units.len() {
        if units[index] == delimiter {
            if units.get(index + 1) == Some(&delimiter) {
                index += 2;
            } else {
                return index + 1;
            }
        } else {
            index += 1;
        }
    }
    units.len()
}

/// The index of the first code unit after a bracketed identifier that opens at
/// `start`, honoring the `]]` escape.
fn skip_bracketed(units: &[u16], start: usize) -> usize {
    let close = u16::from(b']');
    let mut index = start + 1;
    while index < units.len() {
        if units[index] == close {
            if units.get(index + 1) == Some(&close) {
                index += 2;
            } else {
                return index + 1;
            }
        } else {
            index += 1;
        }
    }
    units.len()
}

/// The index of the line break that ends a `--` comment (or the text's end).
fn skip_line_comment(units: &[u16], start: usize) -> usize {
    let newline = u16::from(b'\n');
    let mut index = start + 2;
    while index < units.len() {
        if units[index] == newline {
            return index;
        }
        index += 1;
    }
    units.len()
}

/// The index of the first code unit after a `/* */` comment, including nested
/// ones.
fn skip_block_comment(units: &[u16], start: usize) -> usize {
    let slash = u16::from(b'/');
    let star = u16::from(b'*');
    let mut depth = 1;
    let mut index = start + 2;
    while index < units.len() {
        if units[index] == slash && units.get(index + 1) == Some(&star) {
            depth += 1;
            index += 2;
        } else if units[index] == star && units.get(index + 1) == Some(&slash) {
            depth -= 1;
            index += 2;
            if depth == 0 {
                return index;
            }
        } else {
            index += 1;
        }
    }
    units.len()
}

/// Whether the statement has more `?` markers than distinct bound parameter
/// numbers: the reference's `07002` fewer-bound-than-markers condition.
///
/// The host enforces only this direction locally; the greater-than direction
/// and parameter-number ordering stay sidecar-owned.
pub(crate) fn fewer_bindings_than_markers(
    query: &str,
    bound_count: usize,
    rules: &ScanRules,
) -> bool {
    bound_count < parameter_marker_count_with_rules(query, rules)
}

/// Report the parameter count the prepared statement should answer.
///
/// The count is the prepared text's marker count under `rules`, clamped to the
/// `SQLSMALLINT` output type; bindings do not change it.
pub(crate) fn prepared_parameter_count(
    prepared_query: Option<&str>,
    rules: &ScanRules,
) -> SQLSMALLINT {
    let count = prepared_query.map_or(0, |query| parameter_marker_count_with_rules(query, rules));
    count.min(SQLSMALLINT::MAX as usize) as SQLSMALLINT
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with_brackets() -> ScanRules {
        ScanRules {
            bracket_identifiers: true,
        }
    }

    fn no_brackets() -> ScanRules {
        ScanRules {
            bracket_identifiers: false,
        }
    }

    #[test]
    fn a_statement_without_markers_has_none() {
        assert_eq!(parameter_marker_count("select 1"), 0);
        assert_eq!(parameter_marker_count("select * from customers"), 0);
        assert_eq!(prepared_parameter_count(None, &with_brackets()), 0);
    }

    #[test]
    fn each_marker_counts_once() {
        assert_eq!(
            parameter_marker_count("select * from customers where name = ? and id = ?"),
            2
        );
        assert_eq!(parameter_marker_count("?"), 1);
        assert_eq!(parameter_marker_count("a=?b"), 1);
    }

    #[test]
    fn markers_inside_strings_and_identifiers_do_not_count() {
        assert_eq!(
            parameter_marker_count("select '?' as marker, \"?\" as quoted"),
            0
        );
        // Brackets are ordinary text, so a marker inside them counts.
        assert_eq!(parameter_marker_count("select [?] as bracketed"), 1);
        // Doubled delimiters escape, so the marker after the literal counts.
        assert_eq!(
            parameter_marker_count("select 'it''s ?' , \"a\"\"?\" , ?"),
            1
        );
    }

    #[test]
    fn markers_inside_comments_do_not_count() {
        assert_eq!(
            parameter_marker_count("select ? -- and a ?\nfrom t /* ? /* nested ? */ ? */"),
            1
        );
    }

    #[test]
    fn unterminated_constructs_are_consumed_to_the_end() {
        assert_eq!(parameter_marker_count("select 'unterminated ?"), 0);
        assert_eq!(parameter_marker_count("select [unterminated ?"), 1);
        assert_eq!(parameter_marker_count("select /* unterminated ?"), 0);
        assert_eq!(parameter_marker_count("select \"unterminated ?"), 0);
    }

    #[test]
    fn fewer_bindings_than_markers_compares_the_marker_count() {
        assert!(fewer_bindings_than_markers("select ?", 0, &with_brackets()));
        assert!(fewer_bindings_than_markers(
            "select ?, ?",
            1,
            &with_brackets()
        ));
        assert!(!fewer_bindings_than_markers(
            "select ?, ?",
            2,
            &with_brackets()
        ));
        assert!(!fewer_bindings_than_markers(
            "select ?, ?",
            3,
            &with_brackets()
        ));
        assert!(!fewer_bindings_than_markers(
            "select 1",
            1,
            &with_brackets()
        ));
        assert!(!fewer_bindings_than_markers(
            "select '?' -- ?",
            0,
            &with_brackets()
        ));
    }

    #[test]
    fn the_prepared_count_reports_the_text_markers() {
        assert_eq!(
            prepared_parameter_count(Some("select ?"), &with_brackets()),
            1
        );
        assert_eq!(
            prepared_parameter_count(Some("select 1"), &with_brackets()),
            0
        );
    }

    #[test]
    fn bracket_identifiers_follow_the_scan_rules() {
        // `[?]` is a bracketed identifier only when the rules preserve them.
        assert_eq!(
            parameter_marker_count_with_rules("select [?] from t", &with_brackets()),
            0
        );
        assert_eq!(
            parameter_marker_count_with_rules("select [?] from t", &no_brackets()),
            1
        );
        // `[a]]?]` is a bracketed identifier with an escaped `]`.
        assert_eq!(
            parameter_marker_count_with_rules("select [a]]?] from t", &with_brackets()),
            0
        );
        // Unterminated `[` swallows the rest when brackets are preserved; as
        // ordinary text the `?` counts.
        assert_eq!(
            parameter_marker_count_with_rules("select [unterminated ?", &with_brackets()),
            0
        );
        assert_eq!(
            parameter_marker_count_with_rules("select [unterminated ?", &no_brackets()),
            1
        );
        // The public helper matches every production profile.
        for dialect in [
            crate::odbc::sql_normalize::SqlDialect::Tsql,
            crate::odbc::sql_normalize::SqlDialect::Postgres,
            crate::odbc::sql_normalize::SqlDialect::Ansi,
        ] {
            let rules = crate::odbc::sql_normalize::Normalizer::for_dialect(dialect).scan_rules();
            assert_eq!(
                parameter_marker_count("select [?] from t"),
                parameter_marker_count_with_rules("select [?] from t", &rules),
                "{dialect:?}"
            );
        }
    }

    #[test]
    fn subscript_markers_are_not_bracket_identifiers() {
        // A `[` after an identifier character is a subscript, so its `?` counts
        // even when the scan preserves bracket identifiers.
        assert_eq!(
            parameter_marker_count_with_rules("select ARRAY[?] from t", &with_brackets()),
            1
        );
        // A non-ASCII preceding character is not a bracket start.
        assert_eq!(
            parameter_marker_count_with_rules("select é[?]", &with_brackets()),
            1
        );
    }

    #[test]
    fn sql_num_params_ansi_marker_counting() {
        use crate::odbc::sql_normalize::{Normalizer, SqlDialect};

        let rules = Normalizer::for_dialect(SqlDialect::Ansi).scan_rules();
        assert!(!rules.bracket_identifiers);
        for (sql, expected) in [
            ("select [?] from t", 1usize),
            ("select ARRAY[?] from t", 1),
            ("select [a]]?]", 1),
            ("select [abc ?", 1),
            ("select {fn UCASE(?)} from t", 1),
            ("select {fn CONVERT(?, SQL_INTEGER)} from t", 1),
            ("select {call myproc(?)}", 1),
            ("select {? = call myproc(?)}", 2),
            ("select '?'", 0),
            ("select \"?\"", 0),
            ("select 1 -- ?\n", 0),
            ("select 1 /* ? /* nested ? */ */", 0),
            ("select 'unterminated ?", 0),
        ] {
            assert_eq!(
                parameter_marker_count_with_rules(sql, &rules),
                expected,
                "{sql:?}"
            );
            assert_eq!(
                prepared_parameter_count(Some(sql), &rules),
                expected as SQLSMALLINT,
                "{sql:?} prepared"
            );
        }
    }
}
