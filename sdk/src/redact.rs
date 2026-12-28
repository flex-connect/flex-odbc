//! Connection-string redaction for the driver-owned call trace (ADR 0030
//! decision 3).

use crate::connstr::{ConnectionString, Schema};

/// The seven reserved secret keys the trace redactor always replaces with
/// `***`: the union of the six `SAVEFILE` reserved keys and the four
/// `REDACTED_KEYS` (ADR 0030 decision 3).
const TRACE_RESERVED_SECRET_KEYS: [&str; 7] = [
    "PWD",
    "OAuth2ClientSecret",
    "OAuth2AccessToken",
    "OAuth2RefreshToken",
    "ApiKey",
    "AccessToken",
    "CertificatePassword",
];

/// Whether the trace redactor replaces `key`'s value with `***`: one of the
/// seven reserved secret keys or a keyword the resolved driver's setup schema
/// marks secret.
fn is_trace_secret(key: &str, schema: Option<&Schema>) -> bool {
    TRACE_RESERVED_SECRET_KEYS
        .iter()
        .any(|reserved| key.eq_ignore_ascii_case(reserved))
        || schema.is_some_and(|schema| {
            schema
                .property(key)
                .is_some_and(|property| property.is_secret())
        })
}

/// Redact a connection string for the driver-owned call trace (ADR 0030
/// decision 3).
///
/// The redactor is fail-closed: a string that fails strict
/// [`ConnectionString::parse`] becomes `<unparseable>`, so no partial secret
/// can leak from a malformed string. For a parsed string, every secret-valued
/// keyword's value is replaced with `***` while keys, `=`, separators,
/// whitespace around keys and values, and non-secret values keep their
/// original spelling, order, and format. The secret set is the seven reserved
/// keys plus any keyword the resolved driver's setup schema marks secret; a
/// missing schema falls back to the seven reserved keys. Unlike the `SAVEFILE`
/// echo rule, secret segments are kept with `***` values rather than omitted.
pub(crate) fn trace_redact_connection_string(text: &str, schema: Option<&Schema>) -> String {
    let Ok(parsed) = ConnectionString::parse(text) else {
        return "<unparseable>".to_owned();
    };
    let mut redacted = String::with_capacity(parsed.text().len());
    for segment in parsed.segments() {
        if !segment.pair {
            redacted.push_str(&segment.verbatim);
            continue;
        }
        if is_trace_secret(&segment.key, schema) {
            redacted.push_str(&segment.key_and_equals);
            let rest = segment
                .verbatim
                .strip_prefix(&segment.key_and_equals)
                .unwrap_or("");
            let leading_len = rest.len() - rest.trim_start_matches([' ', '\t']).len();
            let after_leading = &rest[leading_len..];
            let trailing_len =
                after_leading.len() - after_leading.trim_end_matches([' ', '\t']).len();
            redacted.push_str(&rest[..leading_len]);
            redacted.push_str("***");
            redacted.push_str(&after_leading[after_leading.len() - trailing_len..]);
        } else {
            redacted.push_str(&segment.verbatim);
        }
        if segment.separator {
            redacted.push(';');
        }
    }
    redacted
}

#[cfg(test)]
mod tests {
    use super::*;

    fn trace_redact(text: &str) -> String {
        trace_redact_connection_string(text, None)
    }

    #[test]
    fn trace_redactor_replaces_the_seven_reserved_secret_keys_with_stars() {
        for key in [
            "PWD",
            "OAuth2ClientSecret",
            "OAuth2AccessToken",
            "OAuth2RefreshToken",
            "ApiKey",
            "AccessToken",
            "CertificatePassword",
        ] {
            let text = format!("DRIVER={{x}};UID=u;{key}=secret-sentinel;DATABASE=db");
            let redacted = trace_redact(&text);
            assert!(
                redacted == format!("DRIVER={{x}};UID=u;{key}=***;DATABASE=db"),
                "reserved secret key is redacted with keys and separators kept"
            );
            assert!(
                !redacted.contains("secret-sentinel"),
                "reserved secret value is not logged"
            );
            // Keys are ASCII case-insensitive.
            let lower = key.to_ascii_lowercase();
            let text = format!("{lower}=secret-sentinel;UID=u");
            let redacted = trace_redact(&text);
            assert!(
                redacted == format!("{lower}=***;UID=u"),
                "lowercase reserved secret key is redacted"
            );
            assert!(
                !redacted.contains("secret-sentinel"),
                "reserved secret value is not logged"
            );
        }
    }

    #[test]
    fn trace_redactor_replaces_schema_marked_secret_keys_with_stars() {
        let schema = Schema::parse(
            r#"{"version":1,"groups":[{"name":"Connection","properties":[
                {"key":"MyToken","label":"Token","type":"string","secret":true},
                {"key":"MyRegion","label":"Region","type":"string","secret":false}
            ]}]}"#,
        )
        .expect("schema");
        let redacted = trace_redact_connection_string(
            "UID=u;MyToken=token-sentinel;MyRegion=west;PWD=pwd-sentinel",
            Some(&schema),
        );
        assert!(
            redacted == "UID=u;MyToken=***;MyRegion=west;PWD=***",
            "schema-marked secret is redacted and non-secret schema key is kept"
        );
        assert!(!redacted.contains("token-sentinel"));
        assert!(!redacted.contains("pwd-sentinel"));
        // A missing schema falls back to the seven reserved keys.
        let redacted =
            trace_redact_connection_string("UID=u;MyToken=token-sentinel;PWD=pwd-sentinel", None);
        assert!(
            redacted == "UID=u;MyToken=token-sentinel;PWD=***",
            "missing schema falls back to the reserved keys"
        );
    }

    #[test]
    fn trace_redactor_keeps_keys_separators_and_non_secret_values() {
        assert!(
            trace_redact("DRIVER={x};UID=u;PWD=s;DATABASE=d")
                == "DRIVER={x};UID=u;PWD=***;DATABASE=d",
            "keys, separators, and non-secret values are kept"
        );
        assert!(
            trace_redact("DRIVER={a;b};PWD={c;d};UID=u") == "DRIVER={a;b};PWD=***;UID=u",
            "braced values and semicolons inside braces are preserved"
        );
        assert!(
            trace_redact("UID=u;PWD=s;") == "UID=u;PWD=***;",
            "trailing separator is preserved"
        );
        assert!(
            trace_redact("UID=u;PWD=s;DATABASE=d") == "UID=u;PWD=***;DATABASE=d",
            "order and spelling are preserved"
        );
        assert!(
            trace_redact("  DRIVER = {x} ; UID = u ; PWD = s ; DATABASE = d ")
                == "  DRIVER = {x} ; UID = u ; PWD = *** ; DATABASE = d ",
            "whitespace around keys and values is preserved"
        );
        assert!(trace_redact("").is_empty(), "empty string stays empty");
    }

    #[test]
    fn trace_redactor_is_fail_closed_on_malformed_connection_strings() {
        for malformed in [
            "PWD=secret-sentinel;UID",
            "PWD={secret-sentinel;UID=u",
            "PWD=secret-sentinel};UID=u",
            "=secret-sentinel;UID=u",
            "PW{D=secret-sentinel",
            "PWD=secret-sentinel;UID=u;PWD={unterminated",
        ] {
            let redacted = trace_redact(malformed);
            assert!(
                redacted == "<unparseable>",
                "a malformed connection string is fail-closed"
            );
            assert!(
                !redacted.contains("secret-sentinel"),
                "a malformed connection string never logs a secret"
            );
        }
    }

    #[test]
    fn trace_redactor_never_logs_a_partial_secret() {
        let secret = "s".repeat(600);
        let text = format!("UID=u;PWD={secret};DATABASE=db");
        let redacted = trace_redact(&text);
        assert!(
            redacted == "UID=u;PWD=***;DATABASE=db",
            "a long secret is replaced with stars"
        );
        assert!(!redacted.contains("ssss"));
        let formatted = crate::trace::format_string(&redacted);
        assert!(formatted.contains("PWD=***"));
        assert!(!formatted.contains("ssss"));
    }

    #[test]
    fn trace_redactor_redacts_the_full_string_up_to_max_string_bytes() {
        // MAX_STRING_BYTES is 1 MiB; the redactor sees the full string and the
        // trace formatter truncates the redacted output to 512 bytes.
        let max_string_bytes = 1 << 20;
        let prefix = "UID=u;DATABASE=db;PAD=";
        let secret = "secret-sentinel";
        let padding_len = max_string_bytes - prefix.len() - ";PWD=".len() - secret.len();
        let padding = "a".repeat(padding_len);
        let text = format!("{prefix}{padding};PWD={secret}");
        assert_eq!(text.len(), max_string_bytes);
        let redacted = trace_redact(&text);
        assert!(redacted.ends_with("PWD=***"));
        assert!(!redacted.contains(secret));
        let formatted = crate::trace::format_string(&redacted);
        assert!(formatted.ends_with("...\""));
        assert!(!formatted.contains(secret));
        let inner = &formatted[1..formatted.len() - 4];
        assert_eq!(inner.len(), 512);
    }

    #[test]
    fn trace_redactor_does_not_use_the_savefile_omission_rule() {
        let redacted = trace_redact(
            "SAVEFILE=x.dsn;DRIVER=flex-odbc;UID=u;PWD=pwd-sentinel;\
             OAuth2ClientSecret=client-sentinel;ApiKey=api-sentinel",
        );
        assert!(
            redacted
                == "SAVEFILE=x.dsn;DRIVER=flex-odbc;UID=u;PWD=***;\
             OAuth2ClientSecret=***;ApiKey=***",
            "the trace redactor keeps secret keys with stars instead of omitting them"
        );
        for secret in ["pwd-sentinel", "client-sentinel", "api-sentinel"] {
            assert!(!redacted.contains(secret));
        }
    }

    #[test]
    fn trace_redactor_handles_duplicate_braced_empty_and_whitespace_secret_values() {
        assert!(
            trace_redact("PWD=first-sentinel;PWD=second-sentinel") == "PWD=***;PWD=***",
            "duplicate secret keys redact both values"
        );
        assert!(
            trace_redact("PWD={a;b}") == "PWD=***",
            "a braced secret value is redacted"
        );
        assert!(
            trace_redact("PWD=") == "PWD=***",
            "an empty secret value is redacted"
        );
        assert!(
            trace_redact("PWD= ;UID=u") == "PWD= ***;UID=u",
            "whitespace around an empty secret value is preserved"
        );
        assert!(
            trace_redact(" PWD = s ;UID=u") == " PWD = *** ;UID=u",
            "whitespace around a secret key and value is preserved"
        );
        assert!(
            trace_redact("PWD= {a;b} ;UID=u") == "PWD= *** ;UID=u",
            "whitespace around a braced secret value is preserved"
        );
        assert!(
            trace_redact("PWD=s ;UID=u") == "PWD=*** ;UID=u",
            "trailing whitespace after a secret value is preserved"
        );
    }

    #[test]
    fn trace_redactor_does_not_redact_non_secret_values() {
        assert!(
            trace_redact("UID=alice;DATABASE=db") == "UID=alice;DATABASE=db",
            "non-secret values are unchanged"
        );
        assert!(
            trace_redact("DSN=mock;Trusted_Connection=yes;Integrated Security=sspi")
                == "DSN=mock;Trusted_Connection=yes;Integrated Security=sspi",
            "non-secret connection values are unchanged"
        );
    }

    #[test]
    fn trace_redactor_does_not_read_out_connection_string() {
        // The redactor takes only the input connection string and the setup
        // schema; there is no output-buffer parameter.
        let redact: fn(&str, Option<&Schema>) -> String = trace_redact_connection_string;
        let redacted = redact("DSN=mock;UID=u;PWD=secret-sentinel", None);
        assert!(
            redacted == "DSN=mock;UID=u;PWD=***",
            "the redactor takes only the input connection string"
        );
        assert!(!redacted.contains("secret-sentinel"));
    }
}
