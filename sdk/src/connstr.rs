//! Neutral connection-string and setup-schema types shared by the ODBC host
//! and the setup engine.
//!
//! The connection-string parser follows the `SQLDriverConnect` grammar plus the
//! ADR 0005 §6 additions: attributes separated by `;`, ASCII case-insensitive
//! keys with case-sensitive values, braced values with `}}` escaping, and first
//! occurrence wins for a repeated key. The parsed value also keeps the original
//! text and per-segment spans so echo and wire formatting can preserve the
//! application's spelling.

use serde::Deserialize;
use serde::de::Deserializer;
use serde_json::Value;
use thiserror::Error;

/// ODBC `SQLSMALLINT` width used by the connection-string length rules.
#[allow(clippy::upper_case_acronyms)]
pub(crate) type SQLSMALLINT = i16;

/// ODBC `SQL_NTS`: the length argument says the string is NUL-terminated.
pub(crate) const SQL_NTS: SQLSMALLINT = -3;

/// One connection-string segment with its original text spans.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SegmentSpan {
    /// Whether the segment is a `key=value` pair rather than bare text.
    pub(crate) pair: bool,
    /// The key with surrounding blanks trimmed; empty for a bare segment.
    pub(crate) key: String,
    /// The key through its `=`; empty for a bare segment.
    pub(crate) key_and_equals: String,
    /// The text a non-secret pair preserves: key through value, without the
    /// separating `;`.
    pub(crate) verbatim: String,
    /// Whether a `;` follows the segment.
    pub(crate) separator: bool,
}

/// A parsed, ordered set of connection-string attributes.
///
/// Keys keep the spelling of their first occurrence and are compared ASCII
/// case-insensitively; values are case-sensitive. Equality compares the
/// attributes only, not the original formatting.
#[derive(Debug, Clone, Default)]
pub struct ConnectionString {
    entries: Vec<(String, String)>,
    text: String,
    segments: Vec<SegmentSpan>,
}

impl PartialEq for ConnectionString {
    fn eq(&self, other: &Self) -> bool {
        self.entries == other.entries
    }
}

impl Eq for ConnectionString {}

impl ConnectionString {
    /// Parse an in-memory connection string.
    pub fn parse(text: &str) -> Result<Self, DsnError> {
        let entries = parse_strict_entries(text)?;
        let (segments, _) = scan(text);
        Ok(Self {
            entries,
            text: text.to_owned(),
            segments,
        })
    }

    /// Parse an in-memory connection string without rejecting malformed
    /// segments, keeping the original text and per-segment spans.
    ///
    /// Echo and wire formatting use this so they can preserve the
    /// application's exact spelling, including bare segments and malformed
    /// brace quoting.
    pub fn parse_lenient(text: &str) -> Self {
        let (segments, entries) = scan(text);
        Self {
            entries,
            text: text.to_owned(),
            segments,
        }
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
        let text = render_entries(&entries);
        let (segments, _) = scan(&text);
        Self {
            entries,
            text,
            segments,
        }
    }

    /// Render every attribute as `key=value;` in order.
    pub fn to_connection_string(&self) -> String {
        render_entries(&self.entries)
    }

    /// The original text this value was parsed from.
    pub(crate) fn text(&self) -> &str {
        &self.text
    }

    /// The original segments in order.
    pub(crate) fn segments(&self) -> &[SegmentSpan] {
        &self.segments
    }
}

fn parse_strict_entries(text: &str) -> Result<Vec<(String, String)>, DsnError> {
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
                    let Some(character) = text[index..].chars().next() else {
                        return Err(DsnError::UnterminatedBrace);
                    };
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

    Ok(entries)
}

/// Scan every segment leniently, returning its spans and first-occurrence
/// attributes.
fn scan(text: &str) -> (Vec<SegmentSpan>, Vec<(String, String)>) {
    let bytes = text.as_bytes();
    let mut segments = Vec::new();
    let mut entries: Vec<(String, String)> = Vec::new();
    let mut start = 0;
    while start < bytes.len() {
        let mut index = start;
        while index < bytes.len() && bytes[index] != b'=' && bytes[index] != b';' {
            index += 1;
        }
        if index >= bytes.len() || bytes[index] == b';' {
            let next = (index + 1).min(bytes.len());
            segments.push(SegmentSpan {
                pair: false,
                key: String::new(),
                key_and_equals: String::new(),
                verbatim: text[start..next].to_owned(),
                separator: false,
            });
            start = next;
            continue;
        }

        let equals = index;
        let key = text[start..equals].trim().to_owned();
        let key_and_equals = text[start..=equals].to_owned();
        index += 1;
        while index < bytes.len() && is_blank(bytes[index]) {
            index += 1;
        }
        let value = if index < bytes.len() && bytes[index] == b'{' {
            index += 1;
            let mut decoded = String::new();
            while index < bytes.len() {
                if bytes[index] == b'}' {
                    if index + 1 < bytes.len() && bytes[index + 1] == b'}' {
                        decoded.push('}');
                        index += 2;
                    } else {
                        index += 1;
                        break;
                    }
                } else {
                    let Some(character) = text[index..].chars().next() else {
                        break;
                    };
                    decoded.push(character);
                    index += character.len_utf8();
                }
            }
            while index < bytes.len() && is_blank(bytes[index]) {
                index += 1;
            }
            decoded
        } else {
            let value_start = index;
            while index < bytes.len() && bytes[index] != b';' {
                index += 1;
            }
            text[value_start..index]
                .trim_matches(is_blank_char)
                .to_owned()
        };
        let verbatim = text[start..index].to_owned();
        let separator = index < bytes.len() && bytes[index] == b';';
        if separator {
            index += 1;
        }
        if !entries
            .iter()
            .any(|(existing, _)| existing.eq_ignore_ascii_case(&key))
        {
            entries.push((key.clone(), value));
        }
        segments.push(SegmentSpan {
            pair: true,
            key,
            key_and_equals,
            verbatim,
            separator,
        });
        start = index;
    }
    (segments, entries)
}

fn render_entries(entries: &[(String, String)]) -> String {
    let mut out = String::new();
    for (key, value) in entries {
        out.push_str(key);
        out.push('=');
        out.push_str(&quote_value(value));
        out.push(';');
    }
    out
}

fn is_blank(byte: u8) -> bool {
    byte == b' ' || byte == b'\t'
}

fn is_blank_char(character: char) -> bool {
    matches!(character, ' ' | '\t')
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

/// The largest schema document accepted, in bytes.
pub const MAX_SCHEMA_BYTES: usize = 1024 * 1024;

/// A validated version-1 schema.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Schema {
    pub version: u32,
    pub groups: Vec<Group>,
}

/// A schema group; each group renders as one dialog tab.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Group {
    pub name: String,
    pub properties: Vec<Property>,
}

/// The declared type of a property.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PropertyType {
    String,
    Int,
    Bool,
    Path,
    Password,
    Enum,
}

impl PropertyType {
    fn name(self) -> &'static str {
        match self {
            Self::String => "string",
            Self::Int => "int",
            Self::Bool => "bool",
            Self::Path => "path",
            Self::Password => "password",
            Self::Enum => "enum",
        }
    }
}

/// A typed property default or current value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PropertyValue {
    String(String),
    Int(i64),
    Bool(bool),
}

/// One declared connection property.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Property {
    pub key: String,
    pub label: String,
    pub kind: PropertyType,
    pub required: bool,
    pub default: Option<PropertyValue>,
    pub choices: Vec<String>,
    pub secret: bool,
    pub help: Option<String>,
    pub min: Option<i64>,
    pub max: Option<i64>,
    /// A dialog-only control role. `Some("auth")` marks the authentication
    /// type selector: it drives which credential fields are shown and is never
    /// stored in the connection string or DSN.
    pub ui: Option<String>,
}

impl Schema {
    /// Parse and validate a schema document.
    pub fn parse(text: &str) -> Result<Self, SchemaError> {
        if text.len() > MAX_SCHEMA_BYTES {
            return Err(SchemaError::TooLarge {
                length: text.len(),
                max: MAX_SCHEMA_BYTES,
            });
        }
        Self::validate(text)
    }

    /// Parse and validate a schema document from bytes.
    pub fn parse_bytes(input: &[u8]) -> Result<Self, SchemaError> {
        if input.len() > MAX_SCHEMA_BYTES {
            return Err(SchemaError::TooLarge {
                length: input.len(),
                max: MAX_SCHEMA_BYTES,
            });
        }
        let text = std::str::from_utf8(input)?;
        Self::validate(text)
    }

    /// Look up a property by key, ASCII case-insensitively.
    pub fn property(&self, key: &str) -> Option<&Property> {
        self.groups
            .iter()
            .flat_map(|group| &group.properties)
            .find(|property| property.key.eq_ignore_ascii_case(key))
    }

    fn validate(text: &str) -> Result<Self, SchemaError> {
        let document: RawDocument = serde_json::from_str(text)?;
        let version = match &document.version {
            Value::Number(number) => {
                if let Some(value) = number.as_u64() {
                    if value == 1 {
                        1
                    } else {
                        return Err(SchemaError::UnsupportedVersion {
                            found: value.to_string(),
                        });
                    }
                } else if let Some(value) = number.as_i64() {
                    return Err(SchemaError::UnsupportedVersion {
                        found: value.to_string(),
                    });
                } else {
                    return Err(SchemaError::VersionNotInteger {
                        found: number.to_string(),
                    });
                }
            }
            other => {
                return Err(SchemaError::VersionNotInteger {
                    found: other.to_string(),
                });
            }
        };

        let mut group_names: Vec<String> = Vec::new();
        let mut keys: Vec<(String, String)> = Vec::new();
        let mut groups = Vec::with_capacity(document.groups.len());
        for (index, raw_group) in document.groups.into_iter().enumerate() {
            if raw_group.name.is_empty() {
                return Err(SchemaError::EmptyGroupName { index });
            }
            if group_names
                .iter()
                .any(|name| name.eq_ignore_ascii_case(&raw_group.name))
            {
                return Err(SchemaError::DuplicateGroupName {
                    name: raw_group.name,
                });
            }
            group_names.push(raw_group.name.clone());

            let mut properties = Vec::with_capacity(raw_group.properties.len());
            for raw_property in raw_group.properties {
                properties.push(validate_property(raw_property, &raw_group.name, &mut keys)?);
            }
            groups.push(Group {
                name: raw_group.name,
                properties,
            });
        }

        Ok(Self { version, groups })
    }
}

impl Property {
    /// Whether the property holds a secret: declared `secret` or a password.
    pub fn is_secret(&self) -> bool {
        self.secret || self.kind == PropertyType::Password
    }

    /// Whether the property is a dialog-only control and is never stored.
    pub fn is_ui_only(&self) -> bool {
        self.ui.is_some()
    }

    /// Whether `value` is acceptable for this property's type and bounds.
    pub fn accepts(&self, value: &PropertyValue) -> bool {
        match (self.kind, value) {
            (PropertyType::Int, PropertyValue::Int(value)) => {
                self.min.is_none_or(|min| *value >= min) && self.max.is_none_or(|max| *value <= max)
            }
            (PropertyType::Bool, PropertyValue::Bool(_)) => true,
            (
                PropertyType::String | PropertyType::Path | PropertyType::Password,
                PropertyValue::String(_),
            ) => true,
            (PropertyType::Enum, PropertyValue::String(value)) => {
                self.choices.iter().any(|choice| choice == value)
            }
            _ => false,
        }
    }
}

fn validate_property(
    raw: RawProperty,
    group: &str,
    keys: &mut Vec<(String, String)>,
) -> Result<Property, SchemaError> {
    validate_key(&raw.key, group, keys)?;

    if raw.label.is_empty() {
        return Err(SchemaError::EmptyLabel {
            group: group.to_owned(),
            key: raw.key,
        });
    }

    let kind = parse_kind(&raw.kind, group, &raw.key)?;
    let choices = validate_choices(&raw, kind, group)?;
    let ui = validate_ui(&raw, kind, group)?;
    let secret = validate_secret_and_bounds(&raw, kind, group)?;
    let default = validate_default(&raw, kind, group)?;

    if kind == PropertyType::Enum
        && let Some(PropertyValue::String(value)) = &default
        && !choices.contains(value)
    {
        return Err(SchemaError::EnumDefaultNotChoice {
            group: group.to_owned(),
            key: raw.key,
            value: value.clone(),
        });
    }

    Ok(Property {
        key: raw.key,
        label: raw.label,
        kind,
        required: raw.required.unwrap_or(false),
        default,
        choices,
        secret,
        help: raw.help,
        min: raw.min,
        max: raw.max,
        ui,
    })
}

fn validate_key(
    key: &str,
    group: &str,
    keys: &mut Vec<(String, String)>,
) -> Result<(), SchemaError> {
    if key.is_empty() {
        return Err(SchemaError::EmptyKey {
            group: group.to_owned(),
        });
    }
    if let Some(character) = key.chars().find(|c| matches!(c, '=' | ';' | '{' | '}')) {
        return Err(SchemaError::InvalidKeyCharacter {
            group: group.to_owned(),
            key: key.to_owned(),
            character,
        });
    }
    if let Some((_, first_group)) = keys
        .iter()
        .find(|(existing, _)| existing.eq_ignore_ascii_case(key))
    {
        return Err(SchemaError::DuplicateKey {
            key: key.to_owned(),
            first_group: first_group.clone(),
        });
    }
    keys.push((key.to_owned(), group.to_owned()));
    Ok(())
}

fn parse_kind(kind: &str, group: &str, key: &str) -> Result<PropertyType, SchemaError> {
    match kind {
        "string" => Ok(PropertyType::String),
        "int" => Ok(PropertyType::Int),
        "bool" => Ok(PropertyType::Bool),
        "path" => Ok(PropertyType::Path),
        "password" => Ok(PropertyType::Password),
        "enum" => Ok(PropertyType::Enum),
        _ => Err(SchemaError::UnknownType {
            group: group.to_owned(),
            key: key.to_owned(),
            kind: kind.to_owned(),
        }),
    }
}

fn validate_choices(
    raw: &RawProperty,
    kind: PropertyType,
    group: &str,
) -> Result<Vec<String>, SchemaError> {
    let mut choices = Vec::new();
    if kind == PropertyType::Enum {
        let declared = raw
            .choices
            .as_ref()
            .ok_or_else(|| SchemaError::MissingChoices {
                group: group.to_owned(),
                key: raw.key.clone(),
            })?;
        if declared.is_empty() {
            return Err(SchemaError::MissingChoices {
                group: group.to_owned(),
                key: raw.key.clone(),
            });
        }
        for choice in declared {
            if choice.is_empty() {
                return Err(SchemaError::EmptyChoice {
                    group: group.to_owned(),
                    key: raw.key.clone(),
                });
            }
            if choices.contains(choice) {
                return Err(SchemaError::DuplicateChoice {
                    group: group.to_owned(),
                    key: raw.key.clone(),
                    choice: choice.clone(),
                });
            }
            choices.push(choice.clone());
        }
    } else if raw.choices.is_some() {
        return Err(SchemaError::ChoicesNotAllowed {
            group: group.to_owned(),
            key: raw.key.clone(),
            kind: kind.name(),
        });
    }
    Ok(choices)
}

fn validate_ui(
    raw: &RawProperty,
    kind: PropertyType,
    group: &str,
) -> Result<Option<String>, SchemaError> {
    match &raw.ui {
        None => Ok(None),
        Some(ui) => {
            if ui.as_str() != "auth" {
                return Err(SchemaError::UnknownUi {
                    group: group.to_owned(),
                    key: raw.key.clone(),
                    ui: ui.clone(),
                });
            }
            if kind != PropertyType::Enum {
                return Err(SchemaError::UiNotAllowed {
                    group: group.to_owned(),
                    key: raw.key.clone(),
                    kind: kind.name(),
                });
            }
            if raw.required == Some(true) {
                return Err(SchemaError::UiRequiredNotAllowed {
                    group: group.to_owned(),
                    key: raw.key.clone(),
                });
            }
            Ok(Some(ui.clone()))
        }
    }
}

fn validate_secret_and_bounds(
    raw: &RawProperty,
    kind: PropertyType,
    group: &str,
) -> Result<bool, SchemaError> {
    let secret = raw.secret.unwrap_or(false);
    if secret
        && matches!(
            kind,
            PropertyType::Int | PropertyType::Bool | PropertyType::Enum
        )
    {
        return Err(SchemaError::SecretNotAllowed {
            group: group.to_owned(),
            key: raw.key.clone(),
            kind: kind.name(),
        });
    }

    if kind != PropertyType::Int && (raw.min.is_some() || raw.max.is_some()) {
        return Err(SchemaError::BoundsNotAllowed {
            group: group.to_owned(),
            key: raw.key.clone(),
            kind: kind.name(),
        });
    }
    if let (Some(min), Some(max)) = (raw.min, raw.max)
        && min > max
    {
        return Err(SchemaError::MinGreaterThanMax {
            group: group.to_owned(),
            key: raw.key.clone(),
            min,
            max,
        });
    }
    Ok(secret)
}

fn validate_default(
    raw: &RawProperty,
    kind: PropertyType,
    group: &str,
) -> Result<Option<PropertyValue>, SchemaError> {
    match &raw.default {
        None => Ok(None),
        Some(Value::String(value))
            if matches!(
                kind,
                PropertyType::String
                    | PropertyType::Path
                    | PropertyType::Password
                    | PropertyType::Enum
            ) =>
        {
            Ok(Some(PropertyValue::String(value.clone())))
        }
        Some(Value::Number(number)) if kind == PropertyType::Int => match number.as_i64() {
            Some(value) => Ok(Some(PropertyValue::Int(value))),
            None => Err(SchemaError::DefaultTypeMismatch {
                group: group.to_owned(),
                key: raw.key.clone(),
                kind: kind.name(),
                found: number.to_string(),
            }),
        },
        Some(Value::Bool(value)) if kind == PropertyType::Bool => {
            Ok(Some(PropertyValue::Bool(*value)))
        }
        Some(other) => Err(SchemaError::DefaultTypeMismatch {
            group: group.to_owned(),
            key: raw.key.clone(),
            kind: kind.name(),
            found: other.to_string(),
        }),
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawDocument {
    version: Value,
    groups: Vec<RawGroup>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawGroup {
    name: String,
    properties: Vec<RawProperty>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawProperty {
    key: String,
    label: String,
    #[serde(rename = "type")]
    kind: String,
    #[serde(default, deserialize_with = "present")]
    required: Option<bool>,
    #[serde(default, deserialize_with = "present_value")]
    default: Option<Value>,
    #[serde(default, deserialize_with = "present")]
    choices: Option<Vec<String>>,
    #[serde(default, deserialize_with = "present")]
    secret: Option<bool>,
    #[serde(default, deserialize_with = "present")]
    help: Option<String>,
    #[serde(default, deserialize_with = "present")]
    min: Option<i64>,
    #[serde(default, deserialize_with = "present")]
    max: Option<i64>,
    #[serde(default, deserialize_with = "present")]
    ui: Option<String>,
}

/// Deserialize an optional member, rejecting an explicit `null`.
fn present<'de, D, T>(deserializer: D) -> Result<Option<T>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    T::deserialize(deserializer).map(Some)
}

/// Deserialize an optional JSON value, rejecting an explicit `null`.
fn present_value<'de, D>(deserializer: D) -> Result<Option<Value>, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Value::deserialize(deserializer)?;
    if value.is_null() {
        return Err(serde::de::Error::custom(
            "null is not allowed; omit the member instead",
        ));
    }
    Ok(Some(value))
}

/// A schema parse or validation error; the message names the offending
/// document, group, and property where one applies.
#[derive(Debug, Error)]
pub enum SchemaError {
    #[error("schema is {length} bytes; the maximum is {max}")]
    TooLarge { length: usize, max: usize },
    #[error("schema is not valid UTF-8: {0}")]
    Encoding(#[from] std::str::Utf8Error),
    #[error("invalid schema JSON: {0}")]
    Json(#[from] serde_json::Error),
    #[error("schema version must be an integer, found {found}")]
    VersionNotInteger { found: String },
    #[error("unsupported schema version {found}; expected 1")]
    UnsupportedVersion { found: String },
    #[error("group {index} has an empty name")]
    EmptyGroupName { index: usize },
    #[error("duplicate group name `{name}`")]
    DuplicateGroupName { name: String },
    #[error("group `{group}` has an empty property key")]
    EmptyKey { group: String },
    #[error("group `{group}` property key `{key}` contains `{character}`")]
    InvalidKeyCharacter {
        group: String,
        key: String,
        character: char,
    },
    #[error("duplicate property key `{key}` (already defined in group `{first_group}`)")]
    DuplicateKey { key: String, first_group: String },
    #[error("group `{group}` property `{key}` has an empty label")]
    EmptyLabel { group: String, key: String },
    #[error("group `{group}` property `{key}` has unknown type `{kind}`")]
    UnknownType {
        group: String,
        key: String,
        kind: String,
    },
    #[error("group `{group}` property `{key}` default {found} does not match type `{kind}`")]
    DefaultTypeMismatch {
        group: String,
        key: String,
        kind: &'static str,
        found: String,
    },
    #[error("group `{group}` property `{key}` is an enum without choices")]
    MissingChoices { group: String, key: String },
    #[error("group `{group}` property `{key}` cannot have choices for type `{kind}`")]
    ChoicesNotAllowed {
        group: String,
        key: String,
        kind: &'static str,
    },
    #[error("group `{group}` property `{key}` has an empty choice")]
    EmptyChoice { group: String, key: String },
    #[error("group `{group}` property `{key}` has duplicate choice `{choice}`")]
    DuplicateChoice {
        group: String,
        key: String,
        choice: String,
    },
    #[error("group `{group}` property `{key}` enum default `{value}` is not among its choices")]
    EnumDefaultNotChoice {
        group: String,
        key: String,
        value: String,
    },
    #[error("group `{group}` property `{key}` cannot be secret for type `{kind}`")]
    SecretNotAllowed {
        group: String,
        key: String,
        kind: &'static str,
    },
    #[error("group `{group}` property `{key}` has unknown ui `{ui}`")]
    UnknownUi {
        group: String,
        key: String,
        ui: String,
    },
    #[error("group `{group}` property `{key}` cannot have ui for type `{kind}`")]
    UiNotAllowed {
        group: String,
        key: String,
        kind: &'static str,
    },
    #[error("group `{group}` property `{key}` cannot be required when it has a ui")]
    UiRequiredNotAllowed { group: String, key: String },
    #[error("group `{group}` property `{key}` cannot have min/max for type `{kind}`")]
    BoundsNotAllowed {
        group: String,
        key: String,
        kind: &'static str,
    },
    #[error("group `{group}` property `{key}` has min {min} greater than max {max}")]
    MinGreaterThanMax {
        group: String,
        key: String,
        min: i64,
        max: i64,
    },
}
