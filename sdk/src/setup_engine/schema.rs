//! The versioned declarative property schema used by the setup dialog.
//!
//! The schema is host-internal: it is parsed and validated without spawning a
//! sidecar so the dialog can render even when the implementation command is
//! broken. Version 1 is the only accepted version.

use serde::Deserialize;
use serde::de::Deserializer;
use serde_json::Value;
use thiserror::Error;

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
    if raw.key.is_empty() {
        return Err(SchemaError::EmptyKey {
            group: group.to_owned(),
        });
    }
    if let Some(character) = raw.key.chars().find(|c| matches!(c, '=' | ';' | '{' | '}')) {
        return Err(SchemaError::InvalidKeyCharacter {
            group: group.to_owned(),
            key: raw.key,
            character,
        });
    }
    if let Some((_, first_group)) = keys
        .iter()
        .find(|(key, _)| key.eq_ignore_ascii_case(&raw.key))
    {
        return Err(SchemaError::DuplicateKey {
            key: raw.key,
            first_group: first_group.clone(),
        });
    }
    keys.push((raw.key.clone(), group.to_owned()));

    if raw.label.is_empty() {
        return Err(SchemaError::EmptyLabel {
            group: group.to_owned(),
            key: raw.key,
        });
    }

    let kind = match raw.kind.as_str() {
        "string" => PropertyType::String,
        "int" => PropertyType::Int,
        "bool" => PropertyType::Bool,
        "path" => PropertyType::Path,
        "password" => PropertyType::Password,
        "enum" => PropertyType::Enum,
        _ => {
            return Err(SchemaError::UnknownType {
                group: group.to_owned(),
                key: raw.key,
                kind: raw.kind,
            });
        }
    };

    let mut choices = Vec::new();
    if kind == PropertyType::Enum {
        let declared = raw.choices.ok_or_else(|| SchemaError::MissingChoices {
            group: group.to_owned(),
            key: raw.key.clone(),
        })?;
        if declared.is_empty() {
            return Err(SchemaError::MissingChoices {
                group: group.to_owned(),
                key: raw.key,
            });
        }
        for choice in declared {
            if choice.is_empty() {
                return Err(SchemaError::EmptyChoice {
                    group: group.to_owned(),
                    key: raw.key,
                });
            }
            if choices.contains(&choice) {
                return Err(SchemaError::DuplicateChoice {
                    group: group.to_owned(),
                    key: raw.key,
                    choice,
                });
            }
            choices.push(choice);
        }
    } else if raw.choices.is_some() {
        return Err(SchemaError::ChoicesNotAllowed {
            group: group.to_owned(),
            key: raw.key,
            kind: kind.name(),
        });
    }

    let secret = raw.secret.unwrap_or(false);
    if secret
        && matches!(
            kind,
            PropertyType::Int | PropertyType::Bool | PropertyType::Enum
        )
    {
        return Err(SchemaError::SecretNotAllowed {
            group: group.to_owned(),
            key: raw.key,
            kind: kind.name(),
        });
    }

    if kind != PropertyType::Int && (raw.min.is_some() || raw.max.is_some()) {
        return Err(SchemaError::BoundsNotAllowed {
            group: group.to_owned(),
            key: raw.key,
            kind: kind.name(),
        });
    }
    if let (Some(min), Some(max)) = (raw.min, raw.max) {
        if min > max {
            return Err(SchemaError::MinGreaterThanMax {
                group: group.to_owned(),
                key: raw.key,
                min,
                max,
            });
        }
    }

    let default = match raw.default {
        None => None,
        Some(Value::String(value))
            if matches!(
                kind,
                PropertyType::String
                    | PropertyType::Path
                    | PropertyType::Password
                    | PropertyType::Enum
            ) =>
        {
            Some(PropertyValue::String(value))
        }
        Some(Value::Number(number)) if kind == PropertyType::Int => match number.as_i64() {
            Some(value) => Some(PropertyValue::Int(value)),
            None => {
                return Err(SchemaError::DefaultTypeMismatch {
                    group: group.to_owned(),
                    key: raw.key,
                    kind: kind.name(),
                    found: number.to_string(),
                });
            }
        },
        Some(Value::Bool(value)) if kind == PropertyType::Bool => Some(PropertyValue::Bool(value)),
        Some(other) => {
            return Err(SchemaError::DefaultTypeMismatch {
                group: group.to_owned(),
                key: raw.key,
                kind: kind.name(),
                found: other.to_string(),
            });
        }
    };

    if kind == PropertyType::Enum {
        if let Some(PropertyValue::String(value)) = &default {
            if !choices.contains(value) {
                return Err(SchemaError::EnumDefaultNotChoice {
                    group: group.to_owned(),
                    key: raw.key,
                    value: value.clone(),
                });
            }
        }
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
    })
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

#[cfg(test)]
mod tests {
    use super::*;

    const VALID: &str = r#"
    {
      "version": 1,
      "groups": [
        {
          "name": "Connection",
          "properties": [
            {
              "key": "Server",
              "label": "Server",
              "type": "string",
              "required": true,
              "default": "localhost",
              "help": "Host name or address"
            },
            {
              "key": "Port",
              "label": "Port",
              "type": "int",
              "required": false,
              "default": 1433,
              "min": 1,
              "max": 65535
            },
            {
              "key": "Encrypt",
              "label": "Encrypt",
              "type": "bool",
              "default": true
            },
            {
              "key": "Authentication",
              "label": "Authentication",
              "type": "enum",
              "choices": ["sql", "windows"],
              "default": "sql"
            },
            {
              "key": "PWD",
              "label": "Password",
              "type": "password",
              "required": false,
              "help": "Never persisted"
            }
          ]
        }
      ]
    }
    "#;

    fn error(doc: &str) -> String {
        Schema::parse(doc)
            .expect_err("document should be rejected")
            .to_string()
    }

    fn property_doc(property: &str) -> String {
        format!(r#"{{"version":1,"groups":[{{"name":"G","properties":[{property}]}}]}}"#)
    }

    #[test]
    fn parses_the_full_document_and_looks_up_case_insensitively() {
        let schema = Schema::parse(VALID).unwrap();
        assert_eq!(schema.version, 1);
        assert_eq!(schema.groups.len(), 1);
        assert_eq!(schema.groups[0].name, "Connection");
        assert_eq!(schema.groups[0].properties.len(), 5);

        let port = schema.property("port").unwrap();
        assert_eq!(port.kind, PropertyType::Int);
        assert_eq!(port.default, Some(PropertyValue::Int(1433)));
        assert_eq!(port.min, Some(1));
        assert_eq!(port.max, Some(65535));
        assert!(!port.required);

        let server = schema.property("SERVER").unwrap();
        assert!(server.required);
        assert_eq!(server.help.as_deref(), Some("Host name or address"));

        assert!(schema.property("missing").is_none());
    }

    #[test]
    fn rejects_too_large_input_before_decoding() {
        let too_large = " ".repeat(MAX_SCHEMA_BYTES + 1);
        assert!(matches!(
            Schema::parse(&too_large),
            Err(SchemaError::TooLarge { .. })
        ));
        assert!(matches!(
            Schema::parse_bytes(too_large.as_bytes()),
            Err(SchemaError::TooLarge { .. })
        ));
    }

    #[test]
    fn reports_malformed_json_with_a_position() {
        let message = error("{");
        assert!(message.contains("line 1"), "{message}");
        assert!(message.contains("column"), "{message}");
    }

    #[test]
    fn rejects_a_repeated_json_member() {
        let message = error(r#"{"version":1,"version":1,"groups":[]}"#);
        assert!(message.contains("duplicate"), "{message}");
    }

    #[test]
    fn names_unsupported_and_non_integer_versions() {
        let message = error(r#"{"version":2,"groups":[]}"#);
        assert!(message.contains('2'), "{message}");
        let message = error(r#"{"version":"1","groups":[]}"#);
        assert!(message.contains("version"), "{message}");
        let message = error(r#"{"groups":[]}"#);
        assert!(message.contains("version"), "{message}");
    }

    #[test]
    fn names_the_duplicate_property_key() {
        let doc = property_doc(
            r#"{"key":"Server","label":"L","type":"string"},
               {"key":"server","label":"L","type":"string"}"#,
        );
        let message = error(&doc);
        assert!(message.contains("duplicate"), "{message}");
        assert!(message.contains("server"), "{message}");
    }

    #[test]
    fn rejects_every_invalid_document_shape() {
        let docs = [
            r#"{"version":1,"groups":[],"extra":true}"#,
            r#"{"version":1,"groups":[{"name":"G","properties":[],"extra":1}]}"#,
            r#"{"version":1,"groups":[{"name":"G","properties":[{"key":"K","label":"L","type":"string","group":"G"}]}]}"#,
            r#"{"version":1}"#,
            r#"{"version":1,"groups":{}}"#,
            r#"{"version":1,"groups":[{"properties":[]}]}"#,
            r#"{"version":1,"groups":[{"name":"G"}]}"#,
            r#"{"version":1,"groups":[{"name":"","properties":[]}]}"#,
            r#"{"version":1,"groups":[{"name":"G","properties":[]},{"name":"g","properties":[]}]}"#,
            r#"{"version":1,"groups":[{"name":"G","properties":[{"label":"L","type":"string"}]}]}"#,
            r#"{"version":1,"groups":[{"name":"G","properties":[{"key":"K","type":"string"}]}]}"#,
            r#"{"version":1,"groups":[{"name":"G","properties":[{"key":"K","label":"L"}]}]}"#,
        ];
        for doc in docs {
            assert!(Schema::parse(doc).is_err(), "accepted {doc}");
        }
    }

    #[test]
    fn rejects_invalid_properties() {
        let properties = [
            r#"{"key":"","label":"L","type":"string"}"#,
            r#"{"key":"K","label":"","type":"string"}"#,
            r#"{"key":"a=b","label":"L","type":"string"}"#,
            r#"{"key":"a;b","label":"L","type":"string"}"#,
            r#"{"key":"a{b","label":"L","type":"string"}"#,
            r#"{"key":"a}b","label":"L","type":"string"}"#,
            r#"{"key":"K","label":"L","type":"decimal"}"#,
            r#"{"key":"K","label":"L","type":"int","default":"x"}"#,
            r#"{"key":"K","label":"L","type":"string","default":1}"#,
            r#"{"key":"K","label":"L","type":"bool","default":"true"}"#,
            r#"{"key":"K","label":"L","type":"enum","choices":["a","b"],"default":"c"}"#,
            r#"{"key":"K","label":"L","type":"string","choices":["a"]}"#,
            r#"{"key":"K","label":"L","type":"enum"}"#,
            r#"{"key":"K","label":"L","type":"enum","choices":[]}"#,
            r#"{"key":"K","label":"L","type":"enum","choices":["a",""]}"#,
            r#"{"key":"K","label":"L","type":"enum","choices":["a","a"]}"#,
            r#"{"key":"K","label":"L","type":"int","secret":true}"#,
            r#"{"key":"K","label":"L","type":"bool","secret":true}"#,
            r#"{"key":"K","label":"L","type":"enum","choices":["a"],"secret":true}"#,
            r#"{"key":"K","label":"L","type":"string","min":1}"#,
            r#"{"key":"K","label":"L","type":"string","max":1}"#,
            r#"{"key":"K","label":"L","type":"int","min":5,"max":2}"#,
            r#"{"key":"K","label":"L","type":"int","min":null}"#,
            r#"{"key":"K","label":"L","type":"string","help":null}"#,
            r#"{"key":"K","label":"L","type":"int","default":null}"#,
        ];
        for property in properties {
            let doc = property_doc(property);
            assert!(Schema::parse(&doc).is_err(), "accepted {property}");
        }
    }

    #[test]
    fn secret_enum_is_rejected_by_schema_validation() {
        let doc =
            property_doc(r#"{"key":"K","label":"L","type":"enum","choices":["a"],"secret":true}"#);
        assert!(matches!(
            Schema::parse(&doc),
            Err(SchemaError::SecretNotAllowed { .. })
        ));
        assert!(Schema::parse(include_str!("../../../config/setup-schema.json")).is_ok());
    }

    #[test]
    fn accepts_typed_defaults() {
        let schema = Schema::parse(VALID).unwrap();
        let server = schema.property("Server").unwrap();
        assert_eq!(
            server.default,
            Some(PropertyValue::String("localhost".into()))
        );
        let encrypt = schema.property("Encrypt").unwrap();
        assert_eq!(encrypt.default, Some(PropertyValue::Bool(true)));
        let auth = schema.property("Authentication").unwrap();
        assert_eq!(auth.default, Some(PropertyValue::String("sql".into())));
        assert_eq!(auth.choices, vec!["sql", "windows"]);
    }

    #[test]
    fn is_secret_covers_password_and_secret_strings() {
        let schema = Schema::parse(VALID).unwrap();
        assert!(schema.property("PWD").unwrap().is_secret());
        assert!(!schema.property("Server").unwrap().is_secret());
        assert!(!schema.property("Encrypt").unwrap().is_secret());

        let doc = property_doc(r#"{"key":"Token","label":"L","type":"string","secret":true}"#);
        let schema = Schema::parse(&doc).unwrap();
        assert!(schema.property("Token").unwrap().is_secret());
    }

    #[test]
    fn accepts_matches_each_type() {
        let schema = Schema::parse(VALID).unwrap();
        let server = schema.property("Server").unwrap();
        assert!(server.accepts(&PropertyValue::String("host".into())));
        assert!(!server.accepts(&PropertyValue::Int(1)));
        assert!(!server.accepts(&PropertyValue::Bool(true)));

        let port = schema.property("Port").unwrap();
        assert!(port.accepts(&PropertyValue::Int(1433)));
        assert!(port.accepts(&PropertyValue::Int(1)));
        assert!(port.accepts(&PropertyValue::Int(65535)));
        assert!(!port.accepts(&PropertyValue::Int(0)));
        assert!(!port.accepts(&PropertyValue::Int(70000)));
        assert!(!port.accepts(&PropertyValue::String("1433".into())));

        let encrypt = schema.property("Encrypt").unwrap();
        assert!(encrypt.accepts(&PropertyValue::Bool(false)));
        assert!(!encrypt.accepts(&PropertyValue::String("true".into())));
        assert!(!encrypt.accepts(&PropertyValue::Int(1)));

        let auth = schema.property("Authentication").unwrap();
        assert!(auth.accepts(&PropertyValue::String("sql".into())));
        assert!(auth.accepts(&PropertyValue::String("windows".into())));
        assert!(!auth.accepts(&PropertyValue::String("SQL".into())));
        assert!(!auth.accepts(&PropertyValue::Int(0)));

        let pwd = schema.property("PWD").unwrap();
        assert!(pwd.accepts(&PropertyValue::String("secret".into())));
        assert!(!pwd.accepts(&PropertyValue::Bool(true)));

        let doc = property_doc(r#"{"key":"Dir","label":"Dir","type":"path"}"#);
        let schema = Schema::parse(&doc).unwrap();
        let dir = schema.property("Dir").unwrap();
        assert!(dir.accepts(&PropertyValue::String("C:\\data".into())));
        assert!(!dir.accepts(&PropertyValue::Int(0)));
    }

    #[test]
    fn accepts_empty_groups_and_properties() {
        let schema = Schema::parse(r#"{"version":1,"groups":[]}"#).unwrap();
        assert!(schema.groups.is_empty());
        let schema =
            Schema::parse(r#"{"version":1,"groups":[{"name":"G","properties":[]}]}"#).unwrap();
        assert!(schema.groups[0].properties.is_empty());
    }
}
