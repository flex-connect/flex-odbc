//! Parameter-marker scanning for host-local statement metadata.
//!
//! `SQLNumParams` reports the number of parameter markers (`?`) in the prepared
//! statement. The host has the prepared text, so it can answer without a
//! sidecar round trip. The scan skips literals, double-quoted identifiers, and
//! comments; an unterminated construct swallows the rest of the text, so a
//! malformed statement never reports a spurious count. `[` is ordinary text:
//! the host uses the SQLGetInfo default `"` identifier quote char, and a driver
//! that quotes identifiers with another character is a documented limitation.

use crate::odbc::*;

/// Count the `?` parameter markers in a statement's text.
///
/// A marker inside a single-quoted string, a double-quoted identifier, a `--`
/// line comment, or a (possibly nested) `/* */` block comment is not counted;
/// a marker after `[` is counted.
pub fn parameter_marker_count(sql: &str) -> usize {
    const SINGLE_QUOTE: u16 = b'\'' as u16;
    const DOUBLE_QUOTE: u16 = b'"' as u16;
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
pub(crate) fn fewer_bindings_than_markers(query: &str, bound_count: usize) -> bool {
    bound_count < parameter_marker_count(query)
}

/// Report the parameter count the prepared statement should answer.
///
/// The count is the prepared text's marker count, clamped to the `SQLSMALLINT`
/// output type; bindings do not change it.
pub(crate) fn prepared_parameter_count(prepared_query: Option<&str>) -> SQLSMALLINT {
    let count = prepared_query.map_or(0, parameter_marker_count);
    count.min(SQLSMALLINT::MAX as usize) as SQLSMALLINT
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_statement_without_markers_has_none() {
        assert_eq!(parameter_marker_count("select 1"), 0);
        assert_eq!(parameter_marker_count("select * from customers"), 0);
        assert_eq!(prepared_parameter_count(None), 0);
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
        assert!(fewer_bindings_than_markers("select ?", 0));
        assert!(fewer_bindings_than_markers("select ?, ?", 1));
        assert!(!fewer_bindings_than_markers("select ?, ?", 2));
        assert!(!fewer_bindings_than_markers("select ?, ?", 3));
        assert!(!fewer_bindings_than_markers("select 1", 1));
        assert!(!fewer_bindings_than_markers("select '?' -- ?", 0));
    }

    #[test]
    fn the_prepared_count_reports_the_text_markers() {
        assert_eq!(prepared_parameter_count(Some("select ?")), 1);
        assert_eq!(prepared_parameter_count(Some("select 1")), 0);
    }

    #[test]
    fn sql_num_params_ansi_marker_counting() {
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
            assert_eq!(parameter_marker_count(sql), expected, "{sql:?}");
            assert_eq!(
                prepared_parameter_count(Some(sql)),
                expected as SQLSMALLINT,
                "{sql:?} prepared"
            );
        }
    }
}
