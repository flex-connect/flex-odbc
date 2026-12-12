//! The `?` marker scan used by the starter's retained `prepare` and
//! `describe_param` handlers.

/// Byte offsets of `?` markers outside SQL literals, quoted or bracketed
/// identifiers, and `--`/`/* */` comments. This mirrors the host's
/// `SQLNumParams` scan so a quoted or commented `?` is not a parameter.
pub fn marker_positions(query: &str) -> Vec<usize> {
    #[derive(Clone, Copy, PartialEq)]
    enum State {
        Plain,
        Single,
        Double,
        Bracket,
        LineComment,
        BlockComment,
    }

    let bytes = query.as_bytes();
    let mut state = State::Plain;
    let mut positions = Vec::new();
    let mut index = 0;
    while index < bytes.len() {
        let byte = bytes[index];
        match state {
            State::Plain => match byte {
                b'\'' => state = State::Single,
                b'"' => state = State::Double,
                b'[' => state = State::Bracket,
                b'-' if bytes.get(index + 1) == Some(&b'-') => {
                    state = State::LineComment;
                    index += 1;
                }
                b'/' if bytes.get(index + 1) == Some(&b'*') => {
                    state = State::BlockComment;
                    index += 1;
                }
                b'?' => positions.push(index),
                _ => {}
            },
            State::Single => {
                if byte == b'\'' {
                    if bytes.get(index + 1) == Some(&b'\'') {
                        index += 1;
                    } else {
                        state = State::Plain;
                    }
                }
            }
            State::Double => {
                if byte == b'"' {
                    if bytes.get(index + 1) == Some(&b'"') {
                        index += 1;
                    } else {
                        state = State::Plain;
                    }
                }
            }
            State::Bracket => {
                if byte == b']' {
                    state = State::Plain;
                }
            }
            State::LineComment => {
                if byte == b'\n' {
                    state = State::Plain;
                }
            }
            State::BlockComment => {
                if byte == b'*' && bytes.get(index + 1) == Some(&b'/') {
                    state = State::Plain;
                    index += 1;
                }
            }
        }
        index += 1;
    }
    positions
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
}
