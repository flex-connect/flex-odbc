//! The `?` marker scan used by the starter's retained `prepare` and
//! `describe_param` handlers. It mirrors the host's `SQLNumParams` scan.

/// Byte offsets of `?` markers in `query`, skipping SQL literals, quoted and
/// bracketed identifiers, and `--`/nested `/* */` comments. An unterminated
/// construct swallows the rest of the text, so no later `?` is a marker.
pub fn marker_positions(query: &str) -> Vec<usize> {
    let bytes = query.as_bytes();
    let mut positions = Vec::new();
    let mut index = 0;
    while index < bytes.len() {
        index = match bytes[index] {
            b'\'' => skip_quoted(bytes, index, b'\''),
            b'"' => skip_quoted(bytes, index, b'"'),
            b'[' => skip_bracketed(bytes, index),
            b'-' if bytes.get(index + 1) == Some(&b'-') => skip_line_comment(bytes, index),
            b'/' if bytes.get(index + 1) == Some(&b'*') => skip_block_comment(bytes, index),
            b'?' => {
                positions.push(index);
                index + 1
            }
            _ => index + 1,
        };
    }
    positions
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

#[cfg(test)]
mod tests {
    use super::marker_positions;

    #[test]
    fn counts_only_unquoted_and_uncommented_markers() {
        assert_eq!(
            marker_positions("select a from t where a = ? and b = ?"),
            vec![26, 36]
        );
        assert_eq!(
            marker_positions("'?', \"?\", [?], -- ?\n, /* ? */ ?"),
            vec![30]
        );
        assert_eq!(marker_positions("'it''s ?' ?"), vec![10]);
        assert!(marker_positions("select a from t").is_empty());
    }

    #[test]
    fn nested_comments_and_bracket_escapes_hide_markers() {
        assert_eq!(
            marker_positions("select ? -- and a ?\nfrom t /* ? /* nested ? */ ? */").len(),
            1
        );
        assert_eq!(
            marker_positions("select 'it''s ?' , \"a\"\"?\" , [a]]?] , ?").len(),
            1
        );
        assert!(marker_positions("select /* unterminated ?").is_empty());
    }
}
