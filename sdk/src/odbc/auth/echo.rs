//! Connection-string echo and wire formatting.
//!
//! Both functions read the parsed [`ConnectionString`] and its original
//! per-segment spans, so the application's spelling, order, and separators are
//! preserved while secret segments are redacted or removed.

use crate::connstr::{ConnectionString, Schema};

/// Whether a `SAVEFILE` echo omits `key`: one of the six reserved secret
/// keywords or a keyword the resolved driver's setup schema marks secret.
fn omits_from_savefile(key: &str, schema: Option<&Schema>) -> bool {
    const RESERVED_KEYS: [&str; 6] = [
        "PWD",
        "OAuth2ClientSecret",
        "OAuth2AccessToken",
        "OAuth2RefreshToken",
        "ApiKey",
        "AccessToken",
    ];
    RESERVED_KEYS
        .iter()
        .any(|reserved| key.eq_ignore_ascii_case(reserved))
        || schema.is_some_and(|schema| {
            schema
                .property(key)
                .is_some_and(|property| property.is_secret())
        })
}

/// The connection-string text the sidecar receives: secret segments removed.
///
/// Every `OAuth2ClientSecret`, `OAuth2RefreshToken`, `OAuth2AccessToken`,
/// `CertificatePassword`, `PWD`, `ApiKey`, and `AccessToken` segment is dropped
/// unconditionally; structured authentication is mandatory, so no secret key
/// ever crosses the wire in the connection string. A dropped pair removes its
/// key, `=`, value (including braces), and its own trailing `;`; every other
/// pair and bare segment keeps its original text, order, and separator
/// (ADR 0009 decision 9).
pub fn wire_connection_string(completed: &str) -> String {
    const DROPPED: [&str; 7] = [
        "OAuth2ClientSecret",
        "OAuth2RefreshToken",
        "OAuth2AccessToken",
        "CertificatePassword",
        "PWD",
        "ApiKey",
        "AccessToken",
    ];
    drop_connection_segments(completed, &DROPPED)
}

/// The `browse_connect` request text: only the four OAuth2/certificate secrets
/// are removed; `PWD`, `ApiKey`, and `AccessToken` stay (the browse residual,
/// `DEF-2026-12-24-browse-connect-pwd-residual`).
pub fn browse_wire_connection_string(completed: &str) -> String {
    const DROPPED: [&str; 4] = [
        "OAuth2ClientSecret",
        "OAuth2RefreshToken",
        "OAuth2AccessToken",
        "CertificatePassword",
    ];
    drop_connection_segments(completed, &DROPPED)
}

/// Parse `completed` leniently and copy every segment whose pair key is not in
/// `dropped_keys`, preserving order, text, and separators.
fn drop_connection_segments(completed: &str, dropped_keys: &[&str]) -> String {
    let completed = ConnectionString::parse_lenient(completed);
    let mut wire = String::with_capacity(completed.text().len());
    for segment in completed.segments() {
        if !segment.pair {
            wire.push_str(&segment.verbatim);
            continue;
        }
        let dropped = dropped_keys
            .iter()
            .any(|key| segment.key.eq_ignore_ascii_case(key));
        if dropped {
            continue;
        }
        wire.push_str(&segment.verbatim);
        if segment.separator {
            wire.push(';');
        }
    }
    wire
}

/// The connection string echoed to the application after connect.
///
/// The host never adds a resolved or sidecar-supplied secret to the echo: the
/// completed application string is returned with every supplied
/// `OAuth2AccessToken`, `OAuth2RefreshToken`, `OAuth2ClientSecret`, and
/// `CertificatePassword` value replaced by `***` (key names and separators
/// unchanged). Every other value, including `PWD` and the non-secret
/// integrated selectors, is echoed unchanged (ADR 0009 decision 9, ADR 0011
/// decision 9).
///
/// When the completed string contains `SAVEFILE`, the echo instead omits each
/// secret-valued keyword: `PWD`, `OAuth2ClientSecret`, `OAuth2AccessToken`,
/// `OAuth2RefreshToken`, `ApiKey`, `AccessToken`, and every keyword the
/// resolved driver's setup schema marks secret. The key, its value, and its
/// separating `;` are removed, while `DRIVER`, `UID`, `DSN`, `SAVEFILE`, and
/// every non-secret keyword keep their order and format. The schema is a
/// driver-key registry read only (ADR 0014 decision 5); a missing, unreadable,
/// or malformed schema still omits the six reserved keys.
pub fn echo_connection_string(completed: &ConnectionString) -> String {
    const REDACTED_KEYS: [&str; 4] = [
        "OAuth2AccessToken",
        "OAuth2RefreshToken",
        "OAuth2ClientSecret",
        "CertificatePassword",
    ];

    let savefile = completed.get("SAVEFILE").is_some();
    let schema = if savefile {
        let driver = completed.get("DRIVER").map(str::to_owned);
        crate::config::setup_schema_for_driver(driver.as_deref())
    } else {
        None
    };

    let mut echo = String::with_capacity(completed.text().len());
    for segment in completed.segments() {
        if !segment.pair {
            echo.push_str(&segment.verbatim);
            continue;
        }
        if savefile && omits_from_savefile(&segment.key, schema.as_ref()) {
            continue;
        }
        if REDACTED_KEYS
            .iter()
            .any(|key| segment.key.eq_ignore_ascii_case(key))
        {
            echo.push_str(&segment.key_and_equals);
            echo.push_str("***");
        } else {
            echo.push_str(&segment.verbatim);
        }
        if segment.separator {
            echo.push(';');
        }
    }
    echo
}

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
    use super::super::test_support::*;
    use super::super::*;
    use super::*;

    fn echo_of(text: &str) -> String {
        echo_connection_string(&ConnectionString::parse_lenient(text))
    }

    fn wire_of(text: &str) -> String {
        wire_connection_string(text)
    }

    fn browse_wire_of(text: &str) -> String {
        browse_wire_connection_string(text)
    }

    #[test]
    fn wire_connection_string_drops_always_secret_keys() {
        assert_eq!(wire_of("OAuth2ClientSecret=s"), "");
        assert_eq!(wire_of("OAuth2RefreshToken=s"), "");
        assert_eq!(wire_of("OAuth2AccessToken=s"), "");
        assert_eq!(wire_of("CertificatePassword=s"), "");
        assert_eq!(wire_of("OAuth2ClientSecret=s"), "");
        assert_eq!(wire_of("OAuth2AccessToken={a;b};DSN=d"), "DSN=d");
    }

    #[test]
    fn wire_connection_string_drops_remaining_secret_keys_unconditionally() {
        for key in ["PWD", "ApiKey", "AccessToken"] {
            let text = format!("{key}=s");
            assert_eq!(wire_of(&text), "", "{text}");
        }
        assert_eq!(wire_of("PWD=s;DSN=d"), "DSN=d");
        assert_eq!(wire_of("ApiKey=s;DSN=d"), "DSN=d");
        assert_eq!(wire_of("AccessToken=s;DSN=d"), "DSN=d");
    }

    #[test]
    fn wire_connection_string_key_match_is_ascii_case_insensitive() {
        assert_eq!(wire_of("pWd=s;Pwd=s;PWD=s"), "");
        assert_eq!(wire_of("oAuTh2ClIeNtSeCrEt=s"), "");
    }

    #[test]
    fn wire_connection_string_preserves_order_and_separators() {
        assert_eq!(wire_of("DRIVER=x;PWD=s;UID=u"), "DRIVER=x;UID=u");
        assert_eq!(wire_of("PWD=s;UID=u"), "UID=u");
        assert_eq!(wire_of("UID=u;PWD=s"), "UID=u;");
        assert_eq!(wire_of(" PWD = s ;UID=u"), "UID=u");
        assert_eq!(
            wire_of("DSN=d;Database=app;UID=u"),
            "DSN=d;Database=app;UID=u"
        );
        assert_eq!(wire_of("bare text;UID=u"), "bare text;UID=u");
    }

    #[test]
    fn wire_connection_string_preserves_brace_quoted_segments() {
        assert_eq!(wire_of("PWD={a;b};UID=u"), "UID=u");
        assert_eq!(wire_of("PWD={a}}b};UID=u"), "UID=u");
        assert_eq!(wire_of("OAuth2AccessToken={a;b};DSN=d"), "DSN=d");
    }

    #[test]
    fn wire_connection_string_empty_and_no_match() {
        assert_eq!(wire_of(""), "");
        assert_eq!(wire_of("bare text;UID=u"), "bare text;UID=u");
    }

    #[test]
    fn wire_connection_string_duplicate_key_drops_every_occurrence() {
        assert_eq!(wire_of("PWD=s;PWD=t"), "");
    }

    #[test]
    fn browse_wire_connection_string_drops_the_four_always_secret_keys() {
        assert_eq!(browse_wire_of("OAuth2ClientSecret=s"), "");
        assert_eq!(browse_wire_of("OAuth2RefreshToken=s"), "");
        assert_eq!(browse_wire_of("OAuth2AccessToken=s"), "");
        assert_eq!(browse_wire_of("CertificatePassword=s"), "");
        assert_eq!(
            browse_wire_of("DSN=d;PWD=s;OAuth2RefreshToken=r;UID=u"),
            "DSN=d;PWD=s;UID=u"
        );
        assert_eq!(
            browse_wire_of("OAuth2ClientSecret=s;OAuth2ClientSecret=t;DSN=d"),
            "DSN=d"
        );
    }

    #[test]
    fn browse_wire_connection_string_keeps_pwd_api_key_and_access_token() {
        assert_eq!(browse_wire_of("PWD=s;UID=u"), "PWD=s;UID=u");
        assert_eq!(
            browse_wire_of("ApiKey=s;AccessToken=t;DSN=d"),
            "ApiKey=s;AccessToken=t;DSN=d"
        );
        assert_eq!(
            browse_wire_of("DSN=d;PWD=s;OAuth2RefreshToken=r;UID=u"),
            "DSN=d;PWD=s;UID=u"
        );
        assert_eq!(
            browse_wire_of("PWD={a;b};ApiKey={c;d};DSN=d"),
            "PWD={a;b};ApiKey={c;d};DSN=d"
        );
    }

    #[test]
    fn trusted_connection_and_integrated_security_may_appear_in_a_trace() {
        let completed = "DSN=mock;Trusted_Connection=yes;Integrated Security=sspi;UID=u;PWD=p;";
        let echo = echo_of(completed);
        assert_eq!(echo, completed);
        assert!(echo.contains("Trusted_Connection=yes"));
        assert!(echo.contains("Integrated Security=sspi"));
    }

    #[test]
    fn certificate_password_stays_in_the_redaction_list() {
        let completed =
            "DSN=mock;CertificateFile=client.pfx;CertificatePassword=certificate-sentinel;";
        let echo = echo_of(completed);
        assert!(echo.contains("CertificatePassword=***"), "{echo}");
        assert!(echo.contains("CertificateFile=client.pfx"), "{echo}");
        assert!(
            !echo.contains("certificate-sentinel"),
            "the certificate passphrase is redacted: {echo}"
        );
    }

    #[test]
    fn integrated_sentinel_never_appears_in_diagnostics_or_debug() {
        let connection =
            cs("Trusted_Connection=yes;PWD=ignored-sentinel;OAuth2ClientSecret=oauth-sentinel");
        assert_eq!(infer_family(&connection), Ok(Family::Integrated));
        let resolved = build_material(Family::Integrated, &connection).expect("integrated");
        let rendered = format!("{resolved:?}");
        assert!(!rendered.contains("ignored-sentinel"), "{rendered}");
        assert!(!rendered.contains("oauth-sentinel"), "{rendered}");

        // A conflicting selector produces a diagnostic without the value.
        let error = infer_family(&cs(
            "Trusted_Connection=yes;Integrated Security=no;PWD=pwd-sentinel",
        ))
        .expect_err("the keys disagree");
        assert_eq!(error.sql_state, "IM001");
        assert!(!error.message.contains("pwd-sentinel"), "{}", error.message);
    }

    #[test]
    fn out_connection_string_echo_adds_no_secret_the_application_did_not_supply() {
        let connection = cs("DSN=mock;UID=u;PWD=app-password;AccessToken=app-token");
        let material = build_validated_material(Family::Bearer, &connection).expect("bearer");

        let completed = "DSN=mock;UID=u;PWD=app-password;AccessToken=app-token;";
        let echo = echo_of(completed);
        assert!(echo.contains("PWD=app-password"));
        assert!(echo.contains("AccessToken=app-token"));
        assert_eq!(echo, completed);
        assert_eq!(material_kind(&material), "bearer");
    }

    #[test]
    fn out_connection_string_redacts_oauth2_secrets_to_stars() {
        let completed = "DSN=mock;PWD=app-password;\
             OAuth2AccessToken=access-sentinel;\
             OAuth2RefreshToken=refresh-sentinel;\
             OAuth2ClientSecret=client-secret-sentinel";
        let echo = echo_of(completed);
        assert_eq!(
            echo,
            "DSN=mock;PWD=app-password;\
             OAuth2AccessToken=***;\
             OAuth2RefreshToken=***;\
             OAuth2ClientSecret=***",
            "each supplied OAuth2 secret is redacted; keys and separators are unchanged"
        );
        for secret in [
            "access-sentinel",
            "refresh-sentinel",
            "client-secret-sentinel",
        ] {
            assert!(!echo.contains(secret), "leaked {secret}: {echo}");
        }

        // The key match is case-insensitive and the original spelling is kept.
        assert_eq!(echo_of("oAuth2accesstoken=x;"), "oAuth2accesstoken=***;");

        // A brace-quoted secret may contain `;` and the doubled-brace `}}`
        // escape; the whole braced value is redacted, braces included, so no
        // part of it leaks and the echo stays parseable.
        assert_eq!(
            echo_of("DSN=mock;OAuth2ClientSecret={abc;def}"),
            "DSN=mock;OAuth2ClientSecret=***"
        );
        assert_eq!(
            echo_of("DSN=mock;OAuth2AccessToken={a}}b};UID=u"),
            "DSN=mock;OAuth2AccessToken=***;UID=u"
        );
        assert_eq!(
            echo_of("OAuth2RefreshToken=  {r;r}  ;DSN=mock"),
            "OAuth2RefreshToken=***;DSN=mock"
        );
        // A braced non-secret value is echoed verbatim, separators included.
        assert_eq!(
            echo_of("PWD={p;w=d}}x};DSN=mock"),
            "PWD={p;w=d}}x};DSN=mock"
        );
    }

    #[test]
    fn pwd_echo_is_unchanged() {
        // PWD is not one of the redacted OAuth2 keys.
        assert_eq!(
            echo_of("DSN=mock;UID=u;PWD=pwd-sentinel;"),
            "DSN=mock;UID=u;PWD=pwd-sentinel;"
        );
        let echo = echo_of("DSN=mock;UID=u;PWD=pwd-sentinel;OAuth2ClientSecret=client");
        assert!(echo.contains("PWD=pwd-sentinel"), "{echo}");
        assert!(echo.contains("OAuth2ClientSecret=***"), "{echo}");
    }

    // --- SAVEFILE secret omission (ADR 0014 decision 5) ---

    #[cfg(windows)]
    use crate::config::test_support::TestDriverKey;

    #[cfg(windows)]
    #[test]
    fn savefile_omits_reserved_secret_keys_and_keeps_non_secret_keys() {
        // An empty driver key: the six reserved keys are omitted without a
        // readable setup schema.
        let _key = TestDriverKey::new();
        let completed = "DRIVER=flex-odbc;UID=u;PWD=pwd-sentinel;DSN=mock;\
             Server=srv;OAuth2ClientSecret=client-sentinel;\
             OAuth2AccessToken=access-sentinel;OAuth2RefreshToken=refresh-sentinel;\
             ApiKey=api-sentinel;AccessToken=bearer-sentinel;\
             CertificatePassword=cert-sentinel;SAVEFILE=C:/saved.dsn;";
        let echo = echo_of(completed);
        assert_eq!(
            echo,
            "DRIVER=flex-odbc;UID=u;DSN=mock;Server=srv;\
             CertificatePassword=***;SAVEFILE=C:/saved.dsn;",
            "the six reserved keys are removed with their separators; \
             CertificatePassword keeps the existing redaction"
        );
        assert!(
            echo.contains("CertificatePassword=***"),
            "a non-reserved secret stays redacted, never raw: {echo}"
        );
        for (index, secret) in [
            "pwd-sentinel",
            "client-sentinel",
            "access-sentinel",
            "refresh-sentinel",
            "api-sentinel",
            "bearer-sentinel",
            "cert-sentinel",
        ]
        .iter()
        .enumerate()
        {
            assert!(
                !echo.contains(secret),
                "a reserved secret value at position {index} leaked into the echo"
            );
        }

        // A brace-quoted value may contain `;` and the `}}` escape; the whole
        // segment and its separator are removed.
        assert_eq!(
            echo_of("DSN=mock;PWD={p;w=d}}x};UID=u;SAVEFILE=x.dsn"),
            "DSN=mock;UID=u;SAVEFILE=x.dsn"
        );
    }

    #[cfg(windows)]
    #[test]
    fn savefile_omits_a_schema_declared_secret_key() {
        let dir = tempfile::tempdir().expect("tempdir");
        let schema_path = dir.path().join("schema.json");
        std::fs::write(
            &schema_path,
            r#"{"version":1,"groups":[{"name":"Connection","properties":[
                {"key":"MyToken","label":"Token","type":"string","secret":true},
                {"key":"Tenant","label":"Tenant","type":"string"}
            ]}]}"#,
        )
        .expect("write the test schema");
        let key = TestDriverKey::new();
        key.set(
            crate::config::REGISTRY_SETUP_SCHEMA,
            &schema_path.display().to_string(),
        );

        let completed =
            "DRIVER=flex-odbc;UID=u;MyToken=token-sentinel;Tenant=acme;SAVEFILE=C:/saved.dsn;";
        let echo = echo_of(completed);
        assert_eq!(
            echo, "DRIVER=flex-odbc;UID=u;Tenant=acme;SAVEFILE=C:/saved.dsn;",
            "the schema-declared secret is omitted and a non-secret stays"
        );
        assert!(!echo.contains("token-sentinel"), "{echo}");
    }

    #[cfg(windows)]
    #[test]
    fn savefile_with_missing_or_malformed_schema_still_omits_reserved_keys() {
        let completed =
            "DRIVER=flex-odbc;UID=u;PWD=pwd-sentinel;ApiKey=api-sentinel;SAVEFILE=x.dsn";
        let expected = "DRIVER=flex-odbc;UID=u;SAVEFILE=x.dsn";
        let dir = tempfile::tempdir().expect("tempdir");

        // No `SetupSchema` value.
        {
            let _key = TestDriverKey::new();
            assert_eq!(echo_of(completed), expected);
        }

        // A `SetupSchema` path that does not exist.
        {
            let key = TestDriverKey::new();
            key.set(
                crate::config::REGISTRY_SETUP_SCHEMA,
                &dir.path().join("missing.json").display().to_string(),
            );
            assert_eq!(echo_of(completed), expected);
        }

        // A malformed schema document.
        {
            let key = TestDriverKey::new();
            let malformed = dir.path().join("malformed.json");
            std::fs::write(&malformed, b"{not-json").expect("write the malformed schema");
            key.set(
                crate::config::REGISTRY_SETUP_SCHEMA,
                &malformed.display().to_string(),
            );
            assert_eq!(echo_of(completed), expected);
        }
    }

    #[test]
    fn without_savefile_the_echo_keeps_pwd_and_redacts_oauth2_secrets() {
        // No registry read runs without SAVEFILE, so no test key is needed.
        let completed = "DSN=mock;UID=u;PWD=pwd-sentinel;AccessToken=bearer-sentinel;\
             ApiKey=api-sentinel;OAuth2AccessToken=access-sentinel;\
             OAuth2RefreshToken=refresh-sentinel;OAuth2ClientSecret=client-sentinel;\
             CertificatePassword=cert-sentinel;";
        let echo = echo_of(completed);
        assert_eq!(
            echo,
            "DSN=mock;UID=u;PWD=pwd-sentinel;AccessToken=bearer-sentinel;\
             ApiKey=api-sentinel;OAuth2AccessToken=***;\
             OAuth2RefreshToken=***;OAuth2ClientSecret=***;\
             CertificatePassword=***;",
            "without SAVEFILE, PWD and the bare values are echoed unchanged"
        );
        for (index, secret) in [
            "access-sentinel",
            "refresh-sentinel",
            "client-sentinel",
            "cert-sentinel",
        ]
        .iter()
        .enumerate()
        {
            assert!(
                !echo.contains(secret),
                "a redacted secret value at position {index} leaked into the echo"
            );
        }
    }

    #[cfg(windows)]
    #[test]
    fn savefile_and_secret_keys_match_case_insensitively() {
        let dir = tempfile::tempdir().expect("tempdir");
        let schema_path = dir.path().join("schema.json");
        std::fs::write(
            &schema_path,
            r#"{"version":1,"groups":[{"name":"Connection","properties":[
                {"key":"MyToken","label":"Token","type":"string","secret":true}
            ]}]}"#,
        )
        .expect("write the test schema");
        let key = TestDriverKey::new();
        key.set(
            crate::config::REGISTRY_SETUP_SCHEMA,
            &schema_path.display().to_string(),
        );

        let completed = "savefile=x.dsn;DRIVER=flex-odbc;uid=u;pWd=p-s;MYTOKEN=t-s;\
             oAuth2AccessToken=a-s;oAuth2RefreshToken=r-s;oAuth2ClientSecret=c-s;\
             aPiKeY=k-s;AcCeSsToKeN=b-s;";
        let echo = echo_of(completed);
        assert_eq!(
            echo, "savefile=x.dsn;DRIVER=flex-odbc;uid=u;",
            "every mixed-case secret key is omitted and the non-secret stays"
        );
        for (index, secret) in ["p-s", "t-s", "a-s", "r-s", "c-s", "k-s", "b-s"]
            .iter()
            .enumerate()
        {
            assert!(
                !echo.contains(secret),
                "a reserved secret value at position {index} leaked into the echo"
            );
        }
    }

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
