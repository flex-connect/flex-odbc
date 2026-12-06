//! The installer's attribute list: a doubly-null-terminated set of
//! keyword-value pairs.
//!
//! Keys are ASCII case-insensitive and values are case-sensitive. The parser
//! keeps every pair in input order (duplicates included); lookup uses the first
//! occurrence. Values are otherwise used verbatim: no trimming, and a value may
//! contain `=`.

use flex_odbc::platform::decode_ansi;
use thiserror::Error;

/// The maximum bytes read from an ANSI list; a wide list is read as at most
/// `MAX_SETUP_STRING_BYTES / 2` UTF-16 units.
pub const MAX_SETUP_STRING_BYTES: usize = 64 * 1024;

/// The data source name keyword.
pub const DSN_KEY: &str = "DSN";
/// The headless scope keyword accepted by `ConfigDSN` only.
pub const SCOPE_KEY: &str = "FlexOdbcScope";
/// The driver keyword, which `ConfigDSN` rejects.
pub const DRIVER_KEY: &str = "DRIVER";

/// An ordered set of installer keyword-value pairs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Attributes {
    entries: Vec<(String, String)>,
}

impl Attributes {
    /// Decode and parse an ANSI doubly-null-terminated list.
    pub fn parse_ansi(input: &[u8]) -> Result<Self, AttributeError> {
        let mut entries = Vec::new();
        let mut start = 0;
        for (index, byte) in input.iter().enumerate() {
            if *byte != 0 {
                continue;
            }
            if index == start {
                if start == 0 {
                    // A lone leading NUL is not the second NUL of a
                    // terminator; only `\0\0` is the empty list.
                    start = 1;
                    continue;
                }
                return Ok(Self { entries });
            }
            let raw = &input[start..index];
            let Some(equals) = raw.iter().position(|byte| *byte == b'=') else {
                return Err(AttributeError::MissingEquals {
                    entry: decode_ansi(raw),
                });
            };
            entries.push(validate_pair(
                decode_ansi(&raw[..equals]),
                decode_ansi(&raw[equals + 1..]),
                decode_ansi(raw),
            )?);
            start = index + 1;
        }
        Err(AttributeError::Unterminated)
    }

    /// Decode and parse a UTF-16LE doubly-null-terminated list.
    pub fn parse_wide(input: &[u16]) -> Result<Self, AttributeError> {
        let mut entries = Vec::new();
        let mut start = 0;
        for (index, unit) in input.iter().enumerate() {
            if *unit != 0 {
                continue;
            }
            if index == start {
                if start == 0 {
                    // A lone leading NUL is not the second NUL of a
                    // terminator; only `0, 0` is the empty list.
                    start = 1;
                    continue;
                }
                return Ok(Self { entries });
            }
            let entry =
                String::from_utf16(&input[start..index]).map_err(|_| AttributeError::Encoding)?;
            let Some((key, value)) = entry.split_once('=') else {
                return Err(AttributeError::MissingEquals { entry });
            };
            entries.push(validate_pair(key.to_owned(), value.to_owned(), entry)?);
            start = index + 1;
        }
        Err(AttributeError::Unterminated)
    }

    /// First value for `key`, ASCII case-insensitive.
    pub fn get(&self, key: &str) -> Option<&str> {
        self.entries
            .iter()
            .find(|(existing, _)| existing.eq_ignore_ascii_case(key))
            .map(|(_, value)| value.as_str())
    }

    /// Whether `key` is present, ASCII case-insensitive.
    pub fn contains(&self, key: &str) -> bool {
        self.get(key).is_some()
    }

    /// Every pair in input order, including duplicates.
    pub fn iter(&self) -> impl Iterator<Item = (&str, &str)> + '_ {
        self.entries
            .iter()
            .map(|(key, value)| (key.as_str(), value.as_str()))
    }
}

/// One attribute-list grammar failure.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum AttributeError {
    #[error("the attribute list is not doubly null-terminated")]
    Unterminated,
    #[error("attribute `{entry}` is missing `=`")]
    MissingEquals { entry: String },
    #[error("attribute `{entry}` has an empty key")]
    EmptyKey { entry: String },
    #[error("attribute `{entry}` has a blank next to `=`")]
    SpaceAroundEquals { entry: String },
    #[error("attribute text is not valid UTF-16")]
    Encoding,
}

fn validate_pair(
    key: String,
    value: String,
    entry: String,
) -> Result<(String, String), AttributeError> {
    if key.is_empty() {
        return Err(AttributeError::EmptyKey { entry });
    }
    // A value that is only blanks is equivalent to a blank DSN value; the
    // caller's blank-only check handles it. A blank before non-blank value
    // text is the "space around `=`" the installer rejects.
    let value_starts_blank = value.chars().next().is_some_and(is_blank_char);
    let value_is_blank = value.chars().all(is_blank_char);
    if starts_or_ends_blank(&key) || (value_starts_blank && !value_is_blank) {
        return Err(AttributeError::SpaceAroundEquals { entry });
    }
    Ok((key, value))
}

fn starts_or_ends_blank(text: &str) -> bool {
    text.chars().next().is_some_and(is_blank_char) || text.chars().last().is_some_and(is_blank_char)
}

fn is_blank_char(character: char) -> bool {
    matches!(character, ' ' | '\t')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_two_pairs_in_order_and_looks_up_case_insensitively() {
        let attributes = Attributes::parse_ansi(b"DSN=Sales\0Server=db\0\0").unwrap();
        assert_eq!(attributes.get("dsn"), Some("Sales"));
        assert_eq!(attributes.get("SERVER"), Some("db"));
        assert!(attributes.contains("Server"));
        assert_eq!(
            attributes.iter().collect::<Vec<_>>(),
            vec![("DSN", "Sales"), ("Server", "db")]
        );
    }

    #[test]
    fn keeps_duplicates_but_lookup_uses_the_first() {
        let attributes = Attributes::parse_ansi(b"A=one\0a=two\0\0").unwrap();
        assert_eq!(attributes.get("A"), Some("one"));
        assert_eq!(
            attributes.iter().collect::<Vec<_>>(),
            vec![("A", "one"), ("a", "two")]
        );
    }

    #[test]
    fn rejects_grammar_errors() {
        assert_eq!(
            Attributes::parse_ansi(b"Server\0\0").unwrap_err(),
            AttributeError::MissingEquals {
                entry: "Server".to_owned()
            }
        );
        assert_eq!(
            Attributes::parse_ansi(b"=value\0\0").unwrap_err(),
            AttributeError::EmptyKey {
                entry: "=value".to_owned()
            }
        );
        assert_eq!(
            Attributes::parse_ansi(b" A=value\0\0").unwrap_err(),
            AttributeError::SpaceAroundEquals {
                entry: " A=value".to_owned()
            }
        );
        assert_eq!(
            Attributes::parse_ansi(b"A =value\0\0").unwrap_err(),
            AttributeError::SpaceAroundEquals {
                entry: "A =value".to_owned()
            }
        );
        assert_eq!(
            Attributes::parse_ansi(b"A=\tvalue\0\0").unwrap_err(),
            AttributeError::SpaceAroundEquals {
                entry: "A=\tvalue".to_owned()
            }
        );
        assert_eq!(
            Attributes::parse_ansi(b"DSN=Sales\0Server=db\0").unwrap_err(),
            AttributeError::Unterminated
        );
        assert_eq!(
            Attributes::parse_ansi(b"\0").unwrap_err(),
            AttributeError::Unterminated,
            "a lone leading NUL is not the empty list"
        );
        assert_eq!(Attributes::parse_ansi(b"\0\0").unwrap().iter().count(), 0);
        assert_eq!(
            Attributes::parse_ansi(b"A=   \0\0").unwrap().get("A"),
            Some("   "),
            "an all-blank value is the blank value, not SpaceAroundEquals"
        );
    }

    #[test]
    fn keeps_equals_and_allows_empty_values_and_trailing_bytes() {
        let attributes = Attributes::parse_ansi(b"A=b=c\0Empty=\0\0ignored\0x").unwrap();
        assert_eq!(attributes.get("A"), Some("b=c"));
        assert_eq!(attributes.get("Empty"), Some(""));
        assert_eq!(
            attributes.iter().collect::<Vec<_>>(),
            vec![("A", "b=c"), ("Empty", "")]
        );
    }

    #[test]
    fn parses_wide_values_and_rejects_unpaired_surrogates() {
        let mut input: Vec<u16> = "DSN=Sales\0Server=d\u{00e4}nn\0\0".encode_utf16().collect();
        let attributes = Attributes::parse_wide(&input).unwrap();
        assert_eq!(attributes.get("Server"), Some("d\u{00e4}nn"));

        input = "A=\u{1f600}\0\0".encode_utf16().collect();
        assert_eq!(
            Attributes::parse_wide(&input).unwrap().get("A"),
            Some("\u{1f600}")
        );

        assert_eq!(
            Attributes::parse_wide(&[0xD800, 0, 0]).unwrap_err(),
            AttributeError::Encoding
        );
        assert_eq!(
            Attributes::parse_wide(&"A=1".encode_utf16().collect::<Vec<_>>()).unwrap_err(),
            AttributeError::Unterminated
        );
        assert_eq!(
            Attributes::parse_wide(&[0]).unwrap_err(),
            AttributeError::Unterminated,
            "a lone leading NUL is not the empty list"
        );
        assert_eq!(Attributes::parse_wide(&[0, 0]).unwrap().iter().count(), 0);
        assert_eq!(
            Attributes::parse_wide(&[b'A' as u16, b'=' as u16, b' ' as u16, b' ' as u16, 0, 0])
                .unwrap()
                .get("A"),
            Some("  ")
        );
    }
}
