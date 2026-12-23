//! DSN name validation and the ODBC connection-string grammar.
//!
//! The parser follows the `SQLDriverConnect` grammar plus the ADR 0005 §6
//! additions: attributes separated by `;`, ASCII case-insensitive keys with
//! case-sensitive values, braced values with `}}` escaping, and first
//! occurrence wins for a repeated key.

pub use crate::connstr::{ConnectionString, DsnError, quote_value};

use crate::setup_engine::schema;

#[cfg(test)]
use crate::connstr::SQL_NTS;

/// `SQL_MAX_DSN_LENGTH`: the maximum data source name length in characters.
pub const MAX_DSN_LENGTH: usize = 32;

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
/// non-blank in `explicit`/`stored` or in `prompted`; a blank password is
/// omitted.
pub fn complete_prompted_connection_string<'a>(
    explicit: &ConnectionString,
    stored: impl IntoIterator<Item = (&'a str, &'a str)>,
    prompted: &[(String, String)],
) -> String {
    complete_prompted_connection_string_cleared(explicit, stored, prompted, &[])
}

/// As [`complete_prompted_connection_string`], but keywords named in `cleared`
/// are omitted from the explicit and stored base before the prompted values are
/// overlaid.
pub fn complete_prompted_connection_string_cleared<'a>(
    explicit: &ConnectionString,
    stored: impl IntoIterator<Item = (&'a str, &'a str)>,
    prompted: &[(String, String)],
    cleared: &[&str],
) -> String {
    let stored: Vec<(&str, &str)> = stored.into_iter().collect();
    let is_cleared = |name: &str| cleared.iter().any(|key| key.eq_ignore_ascii_case(name));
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
        if name.eq_ignore_ascii_case("DSN")
            || name.eq_ignore_ascii_case("DRIVER")
            || is_cleared(name)
        {
            continue;
        }
        entries.push((name.to_owned(), value.to_owned()));
    }
    for (name, value) in &stored {
        if name.eq_ignore_ascii_case("Driver") || explicit.get(name).is_some() || is_cleared(name) {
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
        if schema::is_password_key(name) && is_blank_value(value) {
            continue;
        }
        write_attribute(&mut out, name, value);
    }
    out
}

fn is_blank_value(value: &str) -> bool {
    value
        .chars()
        .all(|character| matches!(character, ' ' | '\t'))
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

fn is_blank_char(character: char) -> bool {
    matches!(character, ' ' | '\t')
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
