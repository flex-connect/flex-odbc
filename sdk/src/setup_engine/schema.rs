//! The versioned declarative property schema used by the setup dialog.
//!
//! The schema is host-internal: it is parsed and validated without spawning a
//! sidecar so the dialog can render even when the implementation command is
//! broken. Version 1 is the only accepted version.

pub use crate::connstr::{
    Group, MAX_SCHEMA_BYTES, Property, PropertyType, PropertyValue, Schema, SchemaError,
};

/// The password keyword; always secret and never persisted, declared or not.
pub const PASSWORD_KEY: &str = "PWD";

/// Whether `key` names the password keyword (ASCII case-insensitive).
pub fn is_password_key(key: &str) -> bool {
    key.eq_ignore_ascii_case(PASSWORD_KEY)
}

/// Whether `property` is the schema's password property.
pub fn is_password_property(property: &Property) -> bool {
    is_password_key(&property.key)
}

/// The schema's password property. Its key is `PWD` case-insensitively.
pub fn password_property(schema: &Schema) -> Option<&Property> {
    schema
        .groups
        .iter()
        .flat_map(|group| &group.properties)
        .find(|property| is_password_property(property))
}

/// Whether `key` names the user keyword (ASCII case-insensitive).
pub fn is_user_key(key: &str) -> bool {
    key.eq_ignore_ascii_case("UID")
}

/// The schema's user property. Its key is `UID` case-insensitively.
pub fn user_property(schema: &Schema) -> Option<&Property> {
    schema
        .groups
        .iter()
        .flat_map(|group| &group.properties)
        .find(|property| is_user_key(&property.key))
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

    #[test]
    fn ui_auth_is_an_enum_only_optional_control() {
        let doc = property_doc(
            r#"{"key":"AuthType","label":"Authentication","type":"enum","choices":["Anonymous","OAuth"],"default":"Anonymous","ui":"auth"}"#,
        );
        let schema = Schema::parse(&doc).unwrap();
        let auth = schema.property("AuthType").unwrap();
        assert_eq!(auth.ui.as_deref(), Some("auth"));
        assert!(auth.is_ui_only());
        assert!(!auth.required);

        let unknown = error(&property_doc(
            r#"{"key":"AuthType","label":"Authentication","type":"enum","choices":["Anonymous"],"ui":"other"}"#,
        ));
        assert!(unknown.contains("unknown ui"), "{unknown}");

        let not_enum = error(&property_doc(
            r#"{"key":"AuthType","label":"Authentication","type":"string","ui":"auth"}"#,
        ));
        assert!(not_enum.contains("cannot have ui"), "{not_enum}");

        let required = error(&property_doc(
            r#"{"key":"AuthType","label":"Authentication","type":"enum","choices":["Anonymous"],"required":true,"ui":"auth"}"#,
        ));
        assert!(required.contains("cannot be required"), "{required}");
    }
}
