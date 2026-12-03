//! Parameter-marker scanning for host-local statement metadata.
//!
//! `SQLNumParams` reports the number of parameter markers (`?`) in the prepared
//! statement. The host has the prepared text, so it can answer without a
//! sidecar round trip. The scan skips SQL Server's literals, quoted and
//! bracketed identifiers, and comments; an unterminated construct swallows the
//! rest of the text, so a malformed statement never reports a spurious count.

use crate::odbc::*;

/// Count the `?` parameter markers in a statement's text.
///
/// A marker inside a single-quoted string, a double-quoted or bracketed
/// identifier, a `--` line comment, or a (possibly nested) `/* */` block comment
/// is not counted.
pub fn parameter_marker_count(sql: &str) -> usize {
    let bytes = sql.as_bytes();
    let mut count = 0;
    let mut index = 0;
    while index < bytes.len() {
        index = match bytes[index] {
            b'\'' => skip_quoted(bytes, index, b'\''),
            b'"' => skip_quoted(bytes, index, b'"'),
            b'[' => skip_bracketed(bytes, index),
            b'-' if bytes.get(index + 1) == Some(&b'-') => skip_line_comment(bytes, index),
            b'/' if bytes.get(index + 1) == Some(&b'*') => skip_block_comment(bytes, index),
            b'?' => {
                count += 1;
                index + 1
            }
            _ => index + 1,
        };
    }
    count
}

/// The index of the first byte after a quoted string or identifier that opens
/// at `start`, honoring the doubled-delimiter escape.
fn skip_quoted(bytes: &[u8], start: usize, delimiter: u8) -> usize {
    let mut index = start + 1;
    while index < bytes.len() {
        if bytes[index] == delimiter {
            if bytes.get(index + 1) == Some(&delimiter) {
                index += 2;
            } else {
                return index + 1;
            }
        } else {
            index += 1;
        }
    }
    bytes.len()
}

/// The index of the first byte after a bracketed identifier that opens at
/// `start`, honoring the `]]` escape.
fn skip_bracketed(bytes: &[u8], start: usize) -> usize {
    let mut index = start + 1;
    while index < bytes.len() {
        if bytes[index] == b']' {
            if bytes.get(index + 1) == Some(&b']') {
                index += 2;
            } else {
                return index + 1;
            }
        } else {
            index += 1;
        }
    }
    bytes.len()
}

/// The index of the line break that ends a `--` comment (or the text's end).
fn skip_line_comment(bytes: &[u8], start: usize) -> usize {
    let mut index = start + 2;
    while index < bytes.len() {
        if bytes[index] == b'\n' {
            return index;
        }
        index += 1;
    }
    bytes.len()
}

/// The index of the first byte after a `/* */` comment, including nested ones.
fn skip_block_comment(bytes: &[u8], start: usize) -> usize {
    let mut depth = 1;
    let mut index = start + 2;
    while index < bytes.len() {
        if bytes[index] == b'/' && bytes.get(index + 1) == Some(&b'*') {
            depth += 1;
            index += 2;
        } else if bytes[index] == b'*' && bytes.get(index + 1) == Some(&b'/') {
            depth -= 1;
            index += 2;
            if depth == 0 {
                return index;
            }
        } else {
            index += 1;
        }
    }
    bytes.len()
}

/// Report the parameter count the prepared statement should answer.
///
/// The count is the prepared text's marker count, clamped to the
/// `SQLSMALLINT` output type; bindings do not change it.
pub fn prepared_parameter_count(prepared_query: Option<&str>) -> SQLSMALLINT {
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
            parameter_marker_count("select '?' as marker, \"?\" as quoted, [?] as bracketed"),
            0
        );
        // Doubled delimiters escape, so the marker after the literal counts.
        assert_eq!(
            parameter_marker_count("select 'it''s ?' , \"a\"\"?\" , [a]]?] , ?"),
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
        assert_eq!(parameter_marker_count("select [unterminated ?"), 0);
        assert_eq!(parameter_marker_count("select /* unterminated ?"), 0);
        assert_eq!(parameter_marker_count("select \"unterminated ?"), 0);
    }

    #[test]
    fn the_prepared_count_reports_the_text_markers() {
        assert_eq!(prepared_parameter_count(Some("select ?")), 1);
        assert_eq!(prepared_parameter_count(Some("select 1")), 0);
    }
}
