//! DSN name validation and the ODBC connection-string grammar.
//!
//! The parser follows the `SQLDriverConnect` grammar plus the ADR 0005 §6
//! additions: attributes separated by `;`, ASCII case-insensitive keys with
//! case-sensitive values, braced values with `}}` escaping, and first
//! occurrence wins for a repeated key.

use crate::odbc::{SQL_NTS, SQLSMALLINT};
use thiserror::Error;

/// `SQL_MAX_DSN_LENGTH`: the maximum data source name length in characters.
pub const MAX_DSN_LENGTH: usize = 32;

/// A parsed, ordered set of connection-string attributes.
///
/// Keys keep the spelling of their first occurrence and are compared ASCII
/// case-insensitively; values are case-sensitive.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConnectionString {
    entries: Vec<(String, String)>,
}

impl ConnectionString {
    /// Parse an in-memory connection string.
    pub fn parse(text: &str) -> Result<Self, DsnError> {
        let bytes = text.as_bytes();
        let len = bytes.len();
        let mut entries: Vec<(String, String)> = Vec::new();
        let mut index = 0;

        while index < len {
            while index < len && is_blank(bytes[index]) {
                index += 1;
            }
            if index >= len {
                break;
            }
            if bytes[index] == b';' {
                index += 1;
                continue;
            }

            let key_start = index;
            while index < len && bytes[index] != b'=' && bytes[index] != b';' {
                index += 1;
            }
            let key = text[key_start..index]
                .trim_matches(is_blank_char)
                .to_owned();

            if index >= len || bytes[index] == b';' {
                if index < len {
                    index += 1;
                }
                if key.is_empty() {
                    continue;
                }
                return Err(DsnError::MissingEquals);
            }

            // `bytes[index] == b'='`.
            index += 1;
            if key.is_empty() {
                return Err(DsnError::EmptyKey);
            }
            if let Some(character) = key.chars().find(|c| matches!(c, '{' | '}')) {
                return Err(DsnError::InvalidKeyCharacter { character });
            }

            while index < len && is_blank(bytes[index]) {
                index += 1;
            }

            let value = if index < len && bytes[index] == b'{' {
                index += 1;
                let mut decoded = String::new();
                loop {
                    if index >= len {
                        return Err(DsnError::UnterminatedBrace);
                    }
                    if bytes[index] == b'}' {
                        if index + 1 < len && bytes[index + 1] == b'}' {
                            decoded.push('}');
                            index += 2;
                        } else {
                            index += 1;
                            break;
                        }
                    } else {
                        let character = text[index..]
                            .chars()
                            .next()
                            .expect("index is on a character boundary");
                        decoded.push(character);
                        index += character.len_utf8();
                    }
                }
                while index < len && is_blank(bytes[index]) {
                    index += 1;
                }
                if index < len && bytes[index] != b';' {
                    return Err(DsnError::TextAfterBrace);
                }
                if index < len {
                    index += 1;
                }
                decoded
            } else {
                let value_start = index;
                while index < len && bytes[index] != b';' {
                    index += 1;
                }
                let value = text[value_start..index].trim_matches(is_blank_char);
                if let Some(character) = value.chars().find(|c| matches!(c, '{' | '}')) {
                    return Err(DsnError::UnbracedBrace { character });
                }
                let value = value.to_owned();
                if index < len {
                    index += 1;
                }
                value
            };

            if !entries
                .iter()
                .any(|(existing, _)| existing.eq_ignore_ascii_case(&key))
            {
                entries.push((key, value));
            }
        }

        Ok(Self { entries })
    }

    /// Parse a byte buffer whose length follows the ODBC `SQL_NTS` rule.
    pub fn parse_bytes(input: &[u8], length: SQLSMALLINT) -> Result<Self, DsnError> {
        let selected = if length == SQL_NTS {
            match input.iter().position(|&byte| byte == 0) {
                Some(end) => &input[..end],
                None => input,
            }
        } else if length >= 0 {
            let length = length as usize;
            if length > input.len() {
                return Err(DsnError::LengthBeyondInput {
                    length,
                    available: input.len(),
                });
            }
            &input[..length]
        } else {
            return Err(DsnError::InvalidLength { length });
        };

        let text = std::str::from_utf8(selected)?;
        Self::parse(text)
    }

    /// Look up a value by an ASCII case-insensitive key.
    pub fn get(&self, key: &str) -> Option<&str> {
        self.entries
            .iter()
            .find(|(existing, _)| existing.eq_ignore_ascii_case(key))
            .map(|(_, value)| value.as_str())
    }

    /// Iterate the attributes in first-occurrence order.
    pub fn iter(&self) -> impl Iterator<Item = (&str, &str)> + '_ {
        self.entries
            .iter()
            .map(|(key, value)| (key.as_str(), value.as_str()))
    }

    /// Whether any attribute is present.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// The `DSN` attribute, if present.
    pub fn dsn_name(&self) -> Option<&str> {
        self.get("DSN")
    }

    /// Return a copy where each explicit value replaces the matching value in
    /// `self` in place; keys absent from `self` are appended in explicit order.
    pub fn merge(&self, explicit: &Self) -> Self {
        let mut entries = self.entries.clone();
        for (key, value) in &explicit.entries {
            if let Some(entry) = entries
                .iter_mut()
                .find(|(existing, _)| existing.eq_ignore_ascii_case(key))
            {
                entry.1 = value.clone();
            } else {
                entries.push((key.clone(), value.clone()));
            }
        }
        Self { entries }
    }

    /// Render every attribute as `key=value;` in order.
    pub fn to_connection_string(&self) -> String {
        let mut out = String::new();
        for (key, value) in &self.entries {
            out.push_str(key);
            out.push('=');
            out.push_str(&quote_value(value));
            out.push(';');
        }
        out
    }
}

/// Quote a connection-string value when ODBC's grammar requires it.
///
/// A value is braced when it has a leading or trailing blank or contains any of
/// `[]{}(),;?*=!@`, and a literal `}` inside the braces is doubled.
pub fn quote_value(value: &str) -> String {
    let needs_braces = value.contains([
        '[', ']', '{', '}', '(', ')', ',', ';', '?', '*', '=', '!', '@',
    ]) || value.trim() != value;
    if !needs_braces {
        return value.to_owned();
    }
    format!("{{{}}}", value.replace('}', "}}"))
}

/// Render the canonical completed connection string for a resolved DSN.
///
/// `DSN` comes first, then `DRIVER`, then the application's remaining keywords
/// in their input order, then the stored DSN values that are not already
/// present, in registry order. The reserved keywords `DSN`, `DRIVER`, `UID`, and
/// `PWD` are upper-cased; values keep their case and are brace-quoted per
/// [`quote_value`].
///
/// An application value wins over the stored value for the same keyword, and
/// the parser has already kept only the first occurrence of a repeated keyword.
/// An application `DRIVER`/`Driver=` wins over the DSN entry's `Driver` value;
/// a section without a usable `Driver` emits no `DRIVER`.
pub fn complete_connection_string<'a>(
    explicit: &ConnectionString,
    stored: impl IntoIterator<Item = (&'a str, &'a str)>,
) -> String {
    let stored: Vec<(&str, &str)> = stored.into_iter().collect();

    let driver = match explicit.get("DRIVER") {
        Some(value) => Some(value),
        None => stored
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case("Driver"))
            .map(|(_, value)| *value)
            .filter(|value| !value.trim().is_empty()),
    };

    let mut out = String::new();
    if let Some(name) = explicit.dsn_name() {
        write_attribute(&mut out, "DSN", name);
    }
    if let Some(value) = driver {
        write_attribute(&mut out, "DRIVER", value);
    }
    for (name, value) in explicit.iter() {
        if name.eq_ignore_ascii_case("DSN") || name.eq_ignore_ascii_case("DRIVER") {
            continue;
        }
        write_attribute(&mut out, name, value);
    }
    for (name, value) in &stored {
        if name.eq_ignore_ascii_case("Driver") || explicit.get(name).is_some() {
            continue;
        }
        write_attribute(&mut out, name, value);
    }
    out
}

/// Render the completed connection string after a connect prompt.
///
/// The base is the phase-3a merge: `DSN` first, `DRIVER` next, the
/// application's remaining keywords in input order, then the stored DSN values
/// that are not already present, in registry order. Every prompted or defaulted
/// value is then overlaid in place; a prompted key that was not present is
/// appended in the schema's document order. Rendering uses the same
/// [`write_attribute`] rule as [`complete_connection_string`], so reserved keys
/// are upper-cased and values are brace-quoted. `PWD` appears only when it is
/// in `explicit`/`stored` or in `prompted`.
pub fn complete_prompted_connection_string<'a>(
    explicit: &ConnectionString,
    stored: impl IntoIterator<Item = (&'a str, &'a str)>,
    prompted: &[(String, String)],
) -> String {
    let stored: Vec<(&str, &str)> = stored.into_iter().collect();
    let mut entries: Vec<(String, String)> = Vec::new();

    if let Some(name) = explicit.dsn_name() {
        entries.push(("DSN".to_owned(), name.to_owned()));
    }
    let driver = match explicit.get("DRIVER") {
        Some(value) => Some(value),
        None => stored
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case("Driver"))
            .map(|(_, value)| *value)
            .filter(|value| !value.trim().is_empty()),
    };
    if let Some(value) = driver {
        entries.push(("DRIVER".to_owned(), value.to_owned()));
    }
    for (name, value) in explicit.iter() {
        if name.eq_ignore_ascii_case("DSN") || name.eq_ignore_ascii_case("DRIVER") {
            continue;
        }
        entries.push((name.to_owned(), value.to_owned()));
    }
    for (name, value) in &stored {
        if name.eq_ignore_ascii_case("Driver") || explicit.get(name).is_some() {
            continue;
        }
        entries.push(((*name).to_owned(), (*value).to_owned()));
    }

    for (name, value) in prompted {
        if let Some(entry) = entries
            .iter_mut()
            .find(|(existing, _)| existing.eq_ignore_ascii_case(name))
        {
            entry.1 = value.clone();
        } else {
            entries.push((name.clone(), value.clone()));
        }
    }

    let mut out = String::new();
    for (name, value) in &entries {
        write_attribute(&mut out, name, value);
    }
    out
}

fn write_attribute(out: &mut String, name: &str, value: &str) {
    let name = if ["DSN", "DRIVER", "UID", "PWD"]
        .iter()
        .any(|reserved| name.eq_ignore_ascii_case(reserved))
    {
        name.to_ascii_uppercase()
    } else {
        name.to_owned()
    };
    out.push_str(&name);
    out.push('=');
    out.push_str(&quote_value(value));
    out.push(';');
}

/// Validate a data source name against the `SQLValidDSN` rules.
pub fn validate_dsn_name(name: &str) -> Result<(), DsnError> {
    if name.is_empty() {
        return Err(DsnError::EmptyName);
    }
    if name.chars().all(is_blank_char) {
        return Err(DsnError::BlankName);
    }
    if name.chars().next().is_some_and(is_blank_char) {
        return Err(DsnError::LeadingBlank);
    }
    if name.contains('\\') {
        return Err(DsnError::Backslash);
    }
    if let Some(character) = name.chars().find(|character| {
        matches!(
            character,
            '[' | ']' | '{' | '}' | '(' | ')' | ',' | ';' | '?' | '*' | '=' | '!' | '@'
        )
    }) {
        return Err(DsnError::InvalidCharacter { character });
    }
    let length = name.chars().count();
    if length > MAX_DSN_LENGTH {
        return Err(DsnError::NameTooLong {
            length,
            max: MAX_DSN_LENGTH,
        });
    }
    Ok(())
}

fn is_blank(byte: u8) -> bool {
    byte == b' ' || byte == b'\t'
}

fn is_blank_char(character: char) -> bool {
    matches!(character, ' ' | '\t')
}

/// A DSN name or connection-string error.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum DsnError {
    #[error("the DSN name is empty")]
    EmptyName,
    #[error("the DSN name consists only of blanks")]
    BlankName,
    #[error("the DSN name starts with a blank")]
    LeadingBlank,
    #[error("the DSN name contains a backslash")]
    Backslash,
    #[error("the DSN name contains the invalid character `{character}`")]
    InvalidCharacter { character: char },
    #[error("the DSN name is {length} characters long; the maximum is {max}")]
    NameTooLong { length: usize, max: usize },
    #[error("connection-string attribute is missing `=`")]
    MissingEquals,
    #[error("connection-string attribute has an empty key")]
    EmptyKey,
    #[error("connection-string key contains `{character}`")]
    InvalidKeyCharacter { character: char },
    #[error("connection-string value has an unterminated `{{`")]
    UnterminatedBrace,
    #[error("connection-string value has text after its closing `}}`")]
    TextAfterBrace,
    #[error("connection-string value contains `{character}` outside braces")]
    UnbracedBrace { character: char },
    #[error("connection-string length {length} exceeds the {available} bytes supplied")]
    LengthBeyondInput { length: usize, available: usize },
    #[error("connection-string length {length} is invalid")]
    InvalidLength { length: SQLSMALLINT },
    #[error("connection string is not valid UTF-8: {0}")]
    Encoding(#[from] std::str::Utf8Error),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dsn_name_accepts_short_and_maximum_names() {
        assert!(validate_dsn_name("Sales").is_ok());
        let maximum = "a".repeat(MAX_DSN_LENGTH);
        assert!(validate_dsn_name(&maximum).is_ok());
        assert!(validate_dsn_name("Interior blank").is_ok());
    }

    #[test]
    fn dsn_name_counts_characters_not_bytes() {
        let name = "\u{00e9}".repeat(MAX_DSN_LENGTH);
        assert_eq!(name.chars().count(), MAX_DSN_LENGTH);
        assert!(name.len() > MAX_DSN_LENGTH);
        assert!(validate_dsn_name(&name).is_ok());
    }

    #[test]
    fn dsn_name_rejects_too_long() {
        let name = "a".repeat(MAX_DSN_LENGTH + 1);
        assert_eq!(
            validate_dsn_name(&name).unwrap_err(),
            DsnError::NameTooLong {
                length: MAX_DSN_LENGTH + 1,
                max: MAX_DSN_LENGTH,
            }
        );
    }

    #[test]
    fn dsn_name_rejects_empty_blank_leading_and_backslash() {
        assert_eq!(validate_dsn_name("").unwrap_err(), DsnError::EmptyName);
        assert_eq!(validate_dsn_name("   ").unwrap_err(), DsnError::BlankName);
        assert_eq!(validate_dsn_name(" \t ").unwrap_err(), DsnError::BlankName);
        assert_eq!(
            validate_dsn_name(" Sales").unwrap_err(),
            DsnError::LeadingBlank
        );
        assert_eq!(
            validate_dsn_name("Sales\\DSN").unwrap_err(),
            DsnError::Backslash
        );
    }

    #[test]
    fn dsn_name_rejects_sql_valid_dsn_characters() {
        for character in [
            '[', ']', '{', '}', '(', ')', ',', ';', '?', '*', '=', '!', '@',
        ] {
            assert_eq!(
                validate_dsn_name(&format!("Sales{character}Prod")).unwrap_err(),
                DsnError::InvalidCharacter { character },
                "{character}"
            );
        }
        let too_long = format!("{};", "a".repeat(MAX_DSN_LENGTH));
        assert_eq!(
            validate_dsn_name(&too_long).unwrap_err(),
            DsnError::InvalidCharacter { character: ';' },
            "the character check precedes the length check"
        );
    }

    #[test]
    fn parses_empty_and_semicolon_only_input() {
        assert!(ConnectionString::parse("").unwrap().is_empty());
        assert!(ConnectionString::parse(";;;").unwrap().is_empty());
        assert!(ConnectionString::parse("   ").unwrap().is_empty());
    }

    #[test]
    fn parses_one_pair_with_trailing_and_consecutive_semicolons() {
        let cs = ConnectionString::parse(";;DSN=Sales;;;").unwrap();
        assert_eq!(cs.dsn_name(), Some("Sales"));
        assert_eq!(cs.iter().collect::<Vec<_>>(), vec![("DSN", "Sales")]);
    }

    #[test]
    fn ignores_blank_only_segments() {
        let cs = ConnectionString::parse("A=1;   ;B=2").unwrap();
        assert_eq!(cs.get("A"), Some("1"));
        assert_eq!(cs.get("B"), Some("2"));
        assert_eq!(cs.iter().count(), 2);
    }

    #[test]
    fn keys_are_case_insensitive_and_values_case_sensitive() {
        let cs = ConnectionString::parse("Server=CaseSensitive").unwrap();
        assert_eq!(cs.get("server"), Some("CaseSensitive"));
        assert_eq!(cs.get("SERVER"), Some("CaseSensitive"));
        assert_eq!(
            cs.iter().collect::<Vec<_>>(),
            vec![("Server", "CaseSensitive")]
        );
    }

    #[test]
    fn trims_blanks_around_keys_equals_and_unbraced_values() {
        let cs = ConnectionString::parse(" A = b ;\tB\t=\t c \t;").unwrap();
        assert_eq!(cs.get("A"), Some("b"));
        assert_eq!(cs.get("B"), Some("c"));
    }

    #[test]
    fn keeps_blanks_inside_braces() {
        let cs = ConnectionString::parse("A={  b  }").unwrap();
        assert_eq!(cs.get("A"), Some("  b  "));
    }

    #[test]
    fn decodes_braced_values() {
        let cs = ConnectionString::parse("A={a;b=c{d};B={a}}b};C={}").unwrap();
        assert_eq!(cs.get("A"), Some("a;b=c{d"));
        assert_eq!(cs.get("B"), Some("a}b"));
        assert_eq!(cs.get("C"), Some(""));
    }

    #[test]
    fn allows_blank_after_closing_brace_before_semicolon() {
        let cs = ConnectionString::parse("A={x} ; B=1").unwrap();
        assert_eq!(cs.get("A"), Some("x"));
        assert_eq!(cs.get("B"), Some("1"));
    }

    #[test]
    fn rejects_grammar_errors() {
        assert_eq!(
            ConnectionString::parse("ABC").unwrap_err(),
            DsnError::MissingEquals
        );
        assert_eq!(
            ConnectionString::parse("=v").unwrap_err(),
            DsnError::EmptyKey
        );
        assert_eq!(
            ConnectionString::parse("k{=v").unwrap_err(),
            DsnError::InvalidKeyCharacter { character: '{' }
        );
        assert_eq!(
            ConnectionString::parse("k}=v").unwrap_err(),
            DsnError::InvalidKeyCharacter { character: '}' }
        );
        assert_eq!(
            ConnectionString::parse("A={abc").unwrap_err(),
            DsnError::UnterminatedBrace
        );
        assert_eq!(
            ConnectionString::parse("A={abc}x").unwrap_err(),
            DsnError::TextAfterBrace
        );
        assert_eq!(
            ConnectionString::parse("A=a{b").unwrap_err(),
            DsnError::UnbracedBrace { character: '{' }
        );
        assert_eq!(
            ConnectionString::parse("A=a}b").unwrap_err(),
            DsnError::UnbracedBrace { character: '}' }
        );
    }

    #[test]
    fn repeated_key_keeps_first_occurrence() {
        let cs = ConnectionString::parse("Server=one;server=two").unwrap();
        assert_eq!(cs.get("SERVER"), Some("one"));
        assert_eq!(cs.iter().collect::<Vec<_>>(), vec![("Server", "one")]);
    }

    #[test]
    fn empty_value_is_valid() {
        let cs = ConnectionString::parse("A=;B=1").unwrap();
        assert_eq!(cs.get("A"), Some(""));
        assert_eq!(cs.get("B"), Some("1"));
    }

    #[test]
    fn parse_bytes_follows_sql_nts_and_lengths() {
        let with_nul = ConnectionString::parse_bytes(b"DSN=A\0DSN=B", SQL_NTS).unwrap();
        assert_eq!(with_nul.dsn_name(), Some("A"));

        let without_nul = ConnectionString::parse_bytes(b"DSN=A", SQL_NTS).unwrap();
        assert_eq!(without_nul.dsn_name(), Some("A"));

        let explicit = ConnectionString::parse_bytes(b"DSN=ABCD", 5).unwrap();
        assert_eq!(explicit.dsn_name(), Some("A"));

        assert_eq!(
            ConnectionString::parse_bytes(b"DSN=A", 100).unwrap_err(),
            DsnError::LengthBeyondInput {
                length: 100,
                available: 5,
            }
        );
        assert_eq!(
            ConnectionString::parse_bytes(b"DSN=A", -1).unwrap_err(),
            DsnError::InvalidLength { length: -1 }
        );
        assert!(matches!(
            ConnectionString::parse_bytes(&[b'A', b'=', 0xff], SQL_NTS),
            Err(DsnError::Encoding(_))
        ));
    }

    #[test]
    fn merge_overrides_in_place_and_appends_new_keys() {
        let base = ConnectionString::parse("A=1;B=2").unwrap();
        let explicit = ConnectionString::parse("B=9;C=3").unwrap();
        let merged = base.merge(&explicit);
        assert_eq!(
            merged.iter().collect::<Vec<_>>(),
            vec![("A", "1"), ("B", "9"), ("C", "3")]
        );
    }

    #[test]
    fn merge_matches_case_insensitively_and_keeps_base_spelling() {
        let base = ConnectionString::parse("Server=1").unwrap();
        let explicit = ConnectionString::parse("server=2").unwrap();
        let merged = base.merge(&explicit);
        assert_eq!(merged.iter().collect::<Vec<_>>(), vec![("Server", "2")]);
    }

    #[test]
    fn merge_explicit_empty_value_overrides() {
        let base = ConnectionString::parse("A=1").unwrap();
        let explicit = ConnectionString::parse("A=").unwrap();
        assert_eq!(base.merge(&explicit).get("A"), Some(""));
    }

    #[test]
    fn merge_keeps_base_order_then_explicit_order() {
        let base = ConnectionString::parse("A=1;B=2").unwrap();
        let explicit = ConnectionString::parse("C=3;A=9").unwrap();
        let merged = base.merge(&explicit);
        assert_eq!(
            merged.iter().collect::<Vec<_>>(),
            vec![("A", "9"), ("B", "2"), ("C", "3")]
        );
    }

    #[test]
    fn quote_value_wraps_each_trigger_and_doubles_braces() {
        assert_eq!(quote_value("plain"), "plain");
        assert_eq!(quote_value(""), "");
        assert_eq!(quote_value("a;b"), "{a;b}");
        assert_eq!(quote_value("a=b"), "{a=b}");
        assert_eq!(quote_value("a{b"), "{a{b}");
        assert_eq!(quote_value("a}b"), "{a}}b}");
        assert_eq!(quote_value(" padded "), "{ padded }");
    }

    #[test]
    fn renders_entries_with_trailing_semicolon() {
        let cs = ConnectionString::parse("A=1;B=2").unwrap();
        assert_eq!(cs.to_connection_string(), "A=1;B=2;");
        assert_eq!(
            ConnectionString::parse("").unwrap().to_connection_string(),
            ""
        );
    }

    #[test]
    fn round_trips_through_to_connection_string() {
        let text = "Server=lo cal;PWD={p;w=d}}x};Empty=;Padded={ x }";
        let cs = ConnectionString::parse(text).unwrap();
        let rendered = cs.to_connection_string();
        assert_eq!(
            rendered,
            "Server=lo cal;PWD={p;w=d}}x};Empty=;Padded={ x };"
        );
        assert_eq!(ConnectionString::parse(&rendered).unwrap(), cs);
    }

    #[test]
    fn completion_orders_dsn_driver_explicit_then_stored() {
        let explicit = ConnectionString::parse("DSN=Sales;Server=explicit;UID=u").unwrap();
        let stored = [
            ("Driver", "Sample Driver"),
            ("Server", "stored"),
            ("Database", "db"),
            ("PWD", "pw"),
        ];
        assert_eq!(
            complete_connection_string(&explicit, stored),
            "DSN=Sales;DRIVER=Sample Driver;Server=explicit;UID=u;Database=db;PWD=pw;"
        );
    }

    #[test]
    fn completion_keeps_the_first_explicit_occurrence() {
        let explicit = ConnectionString::parse("DSN=Sales;Server=one;server=two").unwrap();
        assert_eq!(
            complete_connection_string(&explicit, [("Driver", "D")]),
            "DSN=Sales;DRIVER=D;Server=one;"
        );
    }

    #[test]
    fn completion_prefers_an_explicit_driver_over_the_stored_value() {
        let explicit = ConnectionString::parse("DSN=Sales;Driver=App Driver").unwrap();
        assert_eq!(
            complete_connection_string(&explicit, [("Driver", "Stored Driver")]),
            "DSN=Sales;DRIVER=App Driver;"
        );
    }

    #[test]
    fn completion_uses_the_stored_driver_when_the_application_supplies_none() {
        let explicit = ConnectionString::parse("DSN=Sales").unwrap();
        assert_eq!(
            complete_connection_string(&explicit, [("Driver", "Stored Driver")]),
            "DSN=Sales;DRIVER=Stored Driver;"
        );
    }

    #[test]
    fn completion_emits_no_driver_when_the_stored_value_is_missing_or_blank() {
        let explicit = ConnectionString::parse("DSN=Sales").unwrap();
        assert_eq!(
            complete_connection_string(&explicit, [("Server", "s")]),
            "DSN=Sales;Server=s;"
        );
        assert_eq!(
            complete_connection_string(&explicit, [("Driver", "   "), ("Server", "s")]),
            "DSN=Sales;Server=s;"
        );
    }

    #[test]
    fn completion_uppercases_reserved_keys_and_preserves_values() {
        let explicit =
            ConnectionString::parse("dsn=Sales;uid=User;Pwd={p;w=d}}x};server=Host").unwrap();
        assert_eq!(
            complete_connection_string(&explicit, [("Driver", "D")]),
            "DSN=Sales;DRIVER=D;UID=User;PWD={p;w=d}}x};server=Host;"
        );
    }

    #[test]
    fn completion_quotes_stored_values_per_the_grammar() {
        let explicit = ConnectionString::parse("DSN=Sales").unwrap();
        let stored = [("Driver", "D"), ("Database", "a;b"), ("Note", " padded ")];
        assert_eq!(
            complete_connection_string(&explicit, stored),
            "DSN=Sales;DRIVER=D;Database={a;b};Note={ padded };"
        );
    }

    #[test]
    fn quote_value_wraps_the_reference_grammar_characters() {
        for character in [
            '[', ']', '{', '}', '(', ')', ',', ';', '?', '*', '=', '!', '@',
        ] {
            let value = format!("a{character}b");
            let expected = if character == '}' {
                "{a}}b}".to_owned()
            } else {
                format!("{{{value}}}")
            };
            assert_eq!(quote_value(&value), expected, "{character}");
        }
    }
}
