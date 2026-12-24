//! Credential-family inference from a completed connection string.

use flex_odbc_proto::AuthMethod;

use crate::connstr::ConnectionString;

use super::AuthError;
use super::material::parse_certificate_source;

/// The credential family inferred from the connection string.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Family {
    Integrated,
    Certificate,
    OAuth2,
    ApiKey,
    Bearer,
    Basic,
    UidOnly,
    Anonymous,
}

impl Family {
    /// Whether the family needs a secret or exchange that must cross the wire
    /// as structured authentication material. Structured authentication is
    /// mandatory, so a material family against a sidecar without
    /// `supports_auth_material` is `IM001`; only the UID-only/anonymous
    /// carve-out carries no secret.
    pub fn requires_auth_material(self) -> bool {
        matches!(
            self,
            Self::Integrated
                | Self::Certificate
                | Self::OAuth2
                | Self::ApiKey
                | Self::Bearer
                | Self::Basic
        )
    }

    pub fn method(self) -> AuthMethod {
        match self {
            Self::Integrated => AuthMethod::Integrated,
            Self::Certificate => AuthMethod::Certificate,
            Self::OAuth2 => AuthMethod::Oauth2,
            Self::ApiKey => AuthMethod::ApiKey,
            Self::Bearer => AuthMethod::Bearer,
            Self::Basic => AuthMethod::Basic,
            Self::UidOnly => AuthMethod::UidOnly,
            Self::Anonymous => AuthMethod::Anonymous,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Integrated => "integrated",
            Self::Certificate => "certificate",
            Self::OAuth2 => "oauth2",
            Self::ApiKey => "api_key",
            Self::Bearer => "bearer",
            Self::Basic => "basic",
            Self::UidOnly => "uid_only",
            Self::Anonymous => "anonymous",
        }
    }
}
/// What a removed credential key's diagnostic names as its replacement.
#[derive(Clone, Copy)]
enum RemovedAction {
    /// Use this literal key instead.
    Replace(&'static str),
    /// The sidecar owns API-key header/query placement.
    SidecarPlacement,
    /// The Windows system trust store is the only trust source.
    SystemTrustStore,
}

/// The credential-string keys removed in favor of bare values, sidecar-owned
/// API-key placement, and system-only trust (ADR 0009 decision 2).
const REMOVED_KEYS: [(&str, RemovedAction); 12] = [
    ("ApiKeyFile", RemovedAction::Replace("ApiKey")),
    ("ApiKeyEnv", RemovedAction::Replace("ApiKey")),
    ("ApiKeyLocation", RemovedAction::SidecarPlacement),
    ("BearerToken", RemovedAction::Replace("AccessToken")),
    ("BearerTokenFile", RemovedAction::Replace("AccessToken")),
    ("BearerTokenEnv", RemovedAction::Replace("AccessToken")),
    (
        "OAuth2AccessTokenFile",
        RemovedAction::Replace("OAuth2AccessToken"),
    ),
    (
        "OAuth2AccessTokenEnv",
        RemovedAction::Replace("OAuth2AccessToken"),
    ),
    (
        "OAuth2RefreshTokenFile",
        RemovedAction::Replace("OAuth2RefreshToken"),
    ),
    (
        "OAuth2RefreshTokenEnv",
        RemovedAction::Replace("OAuth2RefreshToken"),
    ),
    ("OAuth2CaFile", RemovedAction::SystemTrustStore),
    ("OAuth2CaCert", RemovedAction::SystemTrustStore),
];

fn removed_key_error(key: &str) -> AuthError {
    let action = REMOVED_KEYS
        .iter()
        .find(|(removed, _)| removed.eq_ignore_ascii_case(key))
        .map(|(_, action)| *action);
    match action {
        Some(RemovedAction::Replace(replacement)) => AuthError::config(format!(
            "the '{key}' key was removed; use '{replacement}' with a literal value"
        )),
        Some(RemovedAction::SidecarPlacement) => AuthError::config(
            "the 'ApiKeyLocation' key was removed; the sidecar owns API-key header/query placement",
        ),
        Some(RemovedAction::SystemTrustStore) => AuthError::config(format!(
            "the '{key}' key was removed; the Windows system trust store is the only OAuth2 trust source"
        )),
        None => AuthError::config(format!("the '{key}' key was removed")),
    }
}

/// Reject any removed credential key before inference. Presence is the signal:
/// an empty value is still removed, and a valid replacement does not excuse it.
fn reject_removed_keys(connection_string: &ConnectionString) -> Result<(), AuthError> {
    for (key, _) in connection_string.iter() {
        if REMOVED_KEYS
            .iter()
            .any(|(removed, _)| key.eq_ignore_ascii_case(removed))
        {
            return Err(removed_key_error(key));
        }
    }
    Ok(())
}

/// The OAuth2 provider and client configuration keys the sidecar owns (owner
/// decision 2026-12-17). Presence is `IM001` before inference, the auth-config
/// exchange, and `connect`; there is no override or fallback.
const SIDECAR_OWNED_KEYS: [&str; 13] = [
    "OAuth2Preset",
    "OAuth2Flow",
    "OAuth2ClientId",
    "OAuth2ClientAuth",
    "OAuth2DiscoveryUrl",
    "OAuth2Issuer",
    "OAuth2AuthorizationEndpoint",
    "OAuth2TokenEndpoint",
    "OAuth2DeviceAuthorizationEndpoint",
    "OAuth2Scope",
    "OAuth2RedirectUri",
    "OAuth2HttpTimeoutMs",
    "OAuth2InteractiveTimeoutMs",
];

/// Reject any sidecar-owned OAuth2 provider key before inference. Presence is
/// the signal: an empty value is still rejected, and a valid host-side key does
/// not excuse it. The diagnostic names the key and sidecar ownership, never the
/// value.
fn reject_sidecar_owned_keys(connection_string: &ConnectionString) -> Result<(), AuthError> {
    for (key, _) in connection_string.iter() {
        if let Some(owned) = SIDECAR_OWNED_KEYS
            .iter()
            .find(|owned| key.eq_ignore_ascii_case(owned))
        {
            return Err(AuthError::config(format!(
                "the '{owned}' key is not supported; the sidecar owns OAuth2 provider configuration"
            )));
        }
    }
    Ok(())
}

/// The two Windows integrated selectors (ADR 0011 decision 1). They are the
/// same values under either spelling.
const INTEGRATED_KEYS: [&str; 2] = ["Trusted_Connection", "Integrated Security"];

/// The five recognized certificate keys (ADR 0011 decisions 1 and 6). Any one
/// selects the certificate family by presence, including an empty value; an
/// unrecognized `Certificate*` key is an unknown forwarded key.
const CERTIFICATE_KEYS: [&str; 5] = [
    "CertificateStore",
    "CertificateThumbprint",
    "CertificateFile",
    "CertificateKeyFile",
    "CertificatePassword",
];

/// Whether an integrated selector value is truthy, falsey, or invalid.
///
/// Truthy tokens are `yes`, `true`, `sspi`, and `1`; falsey tokens are `no`,
/// `false`, `0`, and empty. Comparison is ASCII case-insensitive after trimming
/// ASCII whitespace.
fn integrated_value(value: &str) -> Option<bool> {
    match value.trim_matches(|character: char| character.is_ascii_whitespace()) {
        value if value.eq_ignore_ascii_case("yes") => Some(true),
        value if value.eq_ignore_ascii_case("true") => Some(true),
        value if value.eq_ignore_ascii_case("sspi") => Some(true),
        "1" => Some(true),
        value if value.eq_ignore_ascii_case("no") => Some(false),
        value if value.eq_ignore_ascii_case("false") => Some(false),
        "0" => Some(false),
        "" => Some(false),
        _ => None,
    }
}

/// Infer Windows integrated authentication from its two selectors.
///
/// Returns `Ok(false)` when neither key selects integrated. A recognized key
/// with an unknown value is `IM001`; a truthy key whose peer is present and
/// falsey is also `IM001` (the keys disagree). Both truthy agree on integrated;
/// both falsey or empty are ignored.
fn infer_integrated(connection_string: &ConnectionString) -> Result<bool, AuthError> {
    let mut truthy = false;
    let mut falsey_key: Option<&str> = None;
    for key in INTEGRATED_KEYS {
        let Some(value) = connection_string.get(key) else {
            continue;
        };
        let Some(selected) = integrated_value(value) else {
            return Err(AuthError::config(format!(
                "the '{key}' value is invalid; use yes, true, sspi, 1, no, false, 0, or an empty value"
            )));
        };
        if selected {
            truthy = true;
        } else {
            falsey_key = Some(key);
        }
    }
    if truthy {
        if let Some(key) = falsey_key {
            let other = INTEGRATED_KEYS
                .iter()
                .find(|candidate| !candidate.eq_ignore_ascii_case(key))
                .copied()
                .unwrap_or(key);
            return Err(AuthError::config(format!(
                "'{other}' and '{key}' disagree on Windows integrated authentication"
            )));
        }
        return Ok(true);
    }
    Ok(false)
}

/// Whether any recognized certificate key is present, ASCII case-insensitively
/// and by presence only (an empty value counts).
fn has_recognized_certificate_key(connection_string: &ConnectionString) -> bool {
    connection_string.iter().any(|(key, _)| {
        CERTIFICATE_KEYS
            .iter()
            .any(|candidate| key.eq_ignore_ascii_case(candidate))
    })
}
/// Infer the certificate family. A recognized key selects it; the selector
/// grammar is validated here so a defect never falls through to a weaker
/// family (ADR 0011 decisions 1 and 6).
fn infer_certificate(connection_string: &ConnectionString) -> Result<bool, AuthError> {
    if !has_recognized_certificate_key(connection_string) {
        return Ok(false);
    }
    parse_certificate_source(connection_string)?;
    Ok(true)
}

/// Infer the credential family from a completed connection string.
///
/// Removed credential keys are rejected before inference. Keys are ASCII
/// case-insensitive and the parser keeps the first occurrence. Empty values
/// count as absent for the bare credential keys but not for `UID`/`PWD`.
///
/// Integrated and certificate are the two identity selectors. A truthy
/// integrated key plus any recognized certificate key is `IM001` (the v1 wire
/// carries one family); otherwise certificate sits between integrated and
/// OAuth2 and validates its selector grammar (ADR 0011 decision 1).
pub fn infer_family(connection_string: &ConnectionString) -> Result<Family, AuthError> {
    reject_removed_keys(connection_string)?;
    reject_sidecar_owned_keys(connection_string)?;
    let integrated = infer_integrated(connection_string)?;
    let certificate_key_present = has_recognized_certificate_key(connection_string);
    if integrated && certificate_key_present {
        return Err(AuthError::config(
            "'Trusted_Connection'/'Integrated Security' and a certificate key both select an identity; v1 carries one family",
        ));
    }
    if infer_certificate(connection_string)? {
        return Ok(Family::Certificate);
    }
    if integrated {
        return Ok(Family::Integrated);
    }
    if has_non_empty_oauth2_key(connection_string) {
        return Ok(Family::OAuth2);
    }
    // The API-key family is selected by a non-empty value or name; an empty
    // value counts as absent.
    if has_non_empty(connection_string, "ApiKey") || has_non_empty(connection_string, "ApiKeyName")
    {
        return Ok(Family::ApiKey);
    }
    if has_non_empty(connection_string, "AccessToken") {
        return Ok(Family::Bearer);
    }

    let uid = connection_string.get("UID").is_some();
    let pwd = connection_string.get("PWD").is_some();
    match (uid, pwd) {
        (true, true) => Ok(Family::Basic),
        (true, false) => Ok(Family::UidOnly),
        (false, true) => Err(pwd_without_uid_error()),
        (false, false) => Ok(Family::Anonymous),
    }
}

const PWD_WITHOUT_UID_MESSAGE: &str =
    "PWD was supplied without UID; both are required for Basic authentication";

fn pwd_without_uid_error() -> AuthError {
    AuthError::config(PWD_WITHOUT_UID_MESSAGE)
}

/// Whether `error` is the Basic-family inference error for a supplied `PWD`
/// with no `UID`.
pub(crate) fn is_pwd_without_uid_error(error: &AuthError) -> bool {
    error.sql_state == super::STATE_CONFIG && error.message == PWD_WITHOUT_UID_MESSAGE
}

fn has_non_empty(connection_string: &ConnectionString, key: &str) -> bool {
    connection_string
        .get(key)
        .is_some_and(|value| !value.is_empty())
}

fn has_non_empty_oauth2_key(connection_string: &ConnectionString) -> bool {
    connection_string.iter().any(|(key, value)| {
        if !key.to_ascii_lowercase().starts_with("oauth2") {
            return false;
        }
        // The access/refresh token sources count as absent when empty; every
        // other OAuth2 key selects the family by presence.
        if is_oauth2_token_source(key) {
            !value.is_empty()
        } else {
            true
        }
    })
}

fn is_oauth2_token_source(key: &str) -> bool {
    ["OAuth2AccessToken", "OAuth2RefreshToken"]
        .iter()
        .any(|source| key.eq_ignore_ascii_case(source))
}
#[cfg(test)]
mod tests {
    use super::super::test_support::*;
    use super::super::*;
    use super::*;

    use flex_odbc_proto::auth_material;

    // --- Inference ---

    #[test]
    fn inference_selects_the_highest_family() {
        let all = cs("OAuth2AccessToken=t;ApiKey=k;ApiKeyName=x;AccessToken=b;UID=u;PWD=p");
        assert_eq!(infer_family(&all), Ok(Family::OAuth2));

        let api = cs("ApiKey=k;ApiKeyName=x;AccessToken=b;UID=u;PWD=p");
        assert_eq!(infer_family(&api), Ok(Family::ApiKey));
    }

    #[test]
    fn inference_does_not_fall_through_on_a_defect() {
        let defect = cs("OAuth2ClientSecret=s;UID=u;PWD=p");
        assert_eq!(infer_family(&defect), Ok(Family::OAuth2));
        let error = build_validated_material(Family::OAuth2, &defect)
            .expect_err("a missing access token is IM001");
        assert_eq!(error.sql_state, "IM001");
    }

    #[test]
    fn pwd_without_uid_is_im001() {
        let error = infer_family(&cs("PWD=p")).expect_err("PWD without UID");
        assert_eq!(error.sql_state, "IM001");
    }

    #[test]
    fn uid_with_empty_pwd_is_basic() {
        let connection = cs("UID=u;PWD=");
        assert_eq!(infer_family(&connection), Ok(Family::Basic));
        let material = build_validated_material(Family::Basic, &connection).expect("basic");
        match material.kind.expect("kind") {
            auth_material::Kind::Basic(basic) => {
                assert_eq!(basic.user, "u");
                assert_eq!(basic.password, "");
            }
            other => panic!("expected Basic, got {other:?}"),
        }
    }

    #[test]
    fn uid_without_pwd_is_uid_only() {
        assert_eq!(infer_family(&cs("UID=u")), Ok(Family::UidOnly));
    }

    #[test]
    fn no_credential_key_is_anonymous() {
        assert_eq!(
            infer_family(&cs("DSN=mock;Server=x")),
            Ok(Family::Anonymous)
        );
    }

    #[test]
    fn unknown_and_vendor_keys_do_not_select_a_family() {
        assert_eq!(
            infer_family(&cs("Authentication=ActiveDirectoryPassword")),
            Ok(Family::Anonymous)
        );
    }

    #[test]
    fn sidecar_owned_oauth2_keys_are_im001_before_inference() {
        const KEYS: [&str; 13] = [
            "OAuth2Preset",
            "OAuth2Flow",
            "OAuth2ClientId",
            "OAuth2ClientAuth",
            "OAuth2DiscoveryUrl",
            "OAuth2Issuer",
            "OAuth2AuthorizationEndpoint",
            "OAuth2TokenEndpoint",
            "OAuth2DeviceAuthorizationEndpoint",
            "OAuth2Scope",
            "OAuth2RedirectUri",
            "OAuth2HttpTimeoutMs",
            "OAuth2InteractiveTimeoutMs",
        ];
        const SENTINEL: &str = "value-sentinel";
        for key in KEYS {
            for text in [
                format!("{key}={SENTINEL}"),
                format!("{key}="),
                format!("{}={SENTINEL}", key.to_ascii_lowercase()),
                format!("OAuth2AccessToken=t;{key}={SENTINEL}"),
                format!("UID=u;PWD=p;{key}={SENTINEL}"),
            ] {
                let error = infer_family(&cs(&text)).expect_err(&text);
                assert_eq!(error.sql_state, "IM001", "{text}");
                assert!(error.message.contains(key), "{text}: {}", error.message);
                assert!(
                    error
                        .message
                        .contains("sidecar owns OAuth2 provider configuration"),
                    "{text}: {}",
                    error.message
                );
                assert!(
                    !error.message.contains(SENTINEL),
                    "{text}: the diagnostic must not echo the value: {}",
                    error.message
                );
            }
        }
    }

    #[test]
    fn keys_are_ascii_case_insensitive_and_first_occurrence_wins() {
        let mixed = cs("uid=first;UID=second;pwd=");
        assert_eq!(infer_family(&mixed), Ok(Family::Basic));
        let material = build_validated_material(Family::Basic, &mixed).expect("basic");
        match material.kind.expect("kind") {
            auth_material::Kind::Basic(basic) => assert_eq!(basic.user, "first"),
            other => panic!("expected Basic, got {other:?}"),
        }

        let token = cs("accesstoken=first;AccessToken=second");
        assert_eq!(infer_family(&token), Ok(Family::Bearer));
        match build_validated_material(Family::Bearer, &token)
            .expect("bearer")
            .kind
            .expect("kind")
        {
            auth_material::Kind::Bearer(bearer) => assert_eq!(bearer.token, "first"),
            other => panic!("expected Bearer, got {other:?}"),
        }
    }

    // --- Windows integrated inference (ADR 0011 decision 1) ---

    #[test]
    fn integrated_is_the_highest_precedence_family() {
        let all = cs(
            "Trusted_Connection=yes;OAuth2AccessToken=t;ApiKey=k;ApiKeyName=x;\
             AccessToken=b;UID=u;PWD=p",
        );
        assert_eq!(infer_family(&all), Ok(Family::Integrated));
    }

    #[test]
    fn trusted_connection_and_integrated_security_both_select_integrated() {
        assert_eq!(
            infer_family(&cs("Trusted_Connection=yes")),
            Ok(Family::Integrated)
        );
        assert_eq!(
            infer_family(&cs("Integrated Security=sspi")),
            Ok(Family::Integrated)
        );
    }

    #[test]
    fn integrated_tokens_are_ascii_case_insensitive_after_trimming() {
        for token in [" YES ", "True", "SSPI", "1"] {
            let text = format!("Trusted_Connection={token}");
            assert_eq!(
                infer_family(&cs(&text)),
                Ok(Family::Integrated),
                "{token:?}"
            );
        }
    }

    #[test]
    fn falsey_integrated_values_are_not_selectors() {
        for value in ["no", "false", "0", ""] {
            let text = format!("Trusted_Connection={value}");
            assert_eq!(infer_family(&cs(&text)), Ok(Family::Anonymous), "{value:?}");
        }
        assert_eq!(
            infer_family(&cs("Trusted_Connection=no;UID=u;PWD=p")),
            Ok(Family::Basic)
        );
        assert_eq!(
            infer_family(&cs("Integrated Security=false;UID=u")),
            Ok(Family::UidOnly)
        );
    }

    #[test]
    fn unknown_integrated_value_is_im001() {
        for text in ["Trusted_Connection=maybe", "Integrated Security=enabled"] {
            let error = infer_family(&cs(text)).expect_err(text);
            assert_eq!(error.sql_state, "IM001", "{text}");
            assert!(
                text.split('=')
                    .next()
                    .is_some_and(|key| error.message.contains(key)),
                "{text}: {}",
                error.message
            );
        }
    }

    #[test]
    fn disagreeing_integrated_keys_are_im001() {
        for text in [
            "Trusted_Connection=yes;Integrated Security=no",
            "Trusted_Connection=0;Integrated Security=sspi",
        ] {
            let error = infer_family(&cs(text)).expect_err(text);
            assert_eq!(error.sql_state, "IM001", "{text}");
        }
    }

    #[test]
    fn both_truthy_integrated_keys_agree() {
        assert_eq!(
            infer_family(&cs("Trusted_Connection=yes;Integrated Security=true")),
            Ok(Family::Integrated)
        );
    }

    #[test]
    fn both_falsey_integrated_keys_are_ignored() {
        assert_eq!(
            infer_family(&cs("Trusted_Connection=no;Integrated Security=")),
            Ok(Family::Anonymous)
        );
        assert_eq!(
            infer_family(&cs(
                "Trusted_Connection=0;Integrated Security=false;UID=u;PWD=p"
            )),
            Ok(Family::Basic)
        );
    }

    #[test]
    fn integrated_ignores_lower_family_keys_without_error() {
        let connection = cs(
            "Trusted_Connection=yes;UID=ignored-user;PWD=ignored-password;\
             OAuth2AccessToken=ignored-oauth;\
             AccessToken=ignored-bearer;ApiKey=ignored-api;ApiKeyName=ignored-name",
        );
        assert_eq!(infer_family(&connection), Ok(Family::Integrated));
        let material =
            build_validated_material(Family::Integrated, &connection).expect("integrated material");
        match material.kind.as_ref().expect("kind") {
            auth_material::Kind::Integrated(integrated) => assert!(!integrated.allow_ui),
            other => panic!("expected Integrated, got {}", kind_name(other)),
        }
        let debug = format!("{material:?}");
        for ignored in [
            "ignored-user",
            "ignored-password",
            "ignored-oauth",
            "ignored-bearer",
            "ignored-api",
        ] {
            assert!(!debug.contains(ignored), "{ignored} leaked: {debug}");
        }
    }

    #[test]
    fn vendor_authentication_key_does_not_select_integrated() {
        assert_eq!(
            infer_family(&cs("Authentication=ActiveDirectoryIntegrated")),
            Ok(Family::Anonymous)
        );
    }

    #[test]
    fn empty_integrated_key_value_counts_as_falsey() {
        assert_eq!(
            infer_family(&cs("Trusted_Connection=")),
            Ok(Family::Anonymous)
        );
        assert_eq!(
            infer_family(&cs("Integrated Security=")),
            Ok(Family::Anonymous)
        );
    }
}
