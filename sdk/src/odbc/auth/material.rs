//! Resolved authentication material, certificate selectors, and the
//! pre-connect auth-config merge.

use flex_odbc_proto::{
    AnonymousAuth, ApiKeyAuth, AuthConfigRequest, AuthConfigResponse, AuthMaterial, AuthMethod,
    BasicAuth, BearerAuth, CertificateAuth, CertificateStore, FileCertificate, IntegratedAuth,
    OAuth2Auth, OAuth2Provider, StoreCertificate, UidOnlyAuth, auth_material, certificate_auth,
};

use crate::connstr::ConnectionString;
use crate::secret::{Secret, resolve_token_source};

use super::AuthError;
use super::infer::Family;

/// The selected family after the auth-config exchange.
// The provider is a wire message carried once per connect, so its inline size
// is not a hot-path concern.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, PartialEq)]
pub enum Selection {
    /// Use this family. For the anonymous candidate this is the host's own
    /// inference; for an explicit family the sidecar's answer never switches it.
    Family(Family),
    /// The sidecar requires OAuth2 and supplied provider metadata. The host
    /// merges the provider defaults, acquires one token with the OAuth2 engine,
    /// and sends it as `Connect.auth`.
    OAuth2Acquire(OAuth2Provider),
}

/// The resolved certificate reference: a store lookup or a sidecar-local file.
///
/// `Debug` names the source and shows presence flags only; the passphrase is a
/// [`Secret`] and is never printed (ADR 0011 §9).
#[derive(Clone, PartialEq, Eq)]
pub enum CertificateSource {
    Store {
        store: CertificateStore,
        thumbprint: String,
    },
    File {
        certificate_file: String,
        key_file: Option<String>,
        password: Option<Secret<String>>,
    },
}

impl std::fmt::Debug for CertificateSource {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Store { store, thumbprint } => formatter
                .debug_struct("Store")
                .field("store", store)
                .field("thumbprint_present", &!thumbprint.is_empty())
                .finish(),
            Self::File {
                certificate_file,
                key_file,
                password,
            } => formatter
                .debug_struct("File")
                .field("certificate_file_present", &!certificate_file.is_empty())
                .field("key_file_present", &key_file.is_some())
                .field("password_present", &password.is_some())
                .finish(),
        }
    }
}

/// Consume a resolved certificate reference into its wire message.
fn certificate_material(source: CertificateSource) -> CertificateAuth {
    let source = match source {
        CertificateSource::Store { store, thumbprint } => {
            certificate_auth::Source::Store(StoreCertificate {
                store: store as i32,
                thumbprint,
            })
        }
        CertificateSource::File {
            certificate_file,
            key_file,
            password,
        } => certificate_auth::Source::File(FileCertificate {
            certificate_file,
            key_file: key_file.unwrap_or_default(),
            password: password
                .map(|secret| secret.expose().clone())
                .unwrap_or_default(),
        }),
    };
    CertificateAuth {
        source: Some(source),
    }
}

/// The host's resolved material, before it becomes the proto message.
///
/// `Debug` is safe: every secret is a [`Secret`] and prints `Secret(***)`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResolvedAuth {
    Anonymous,
    /// Windows integrated authentication: the host sends only the policy flag
    /// and the sidecar owns the exchange and the identity (ADR 0011 §2).
    Integrated {
        allow_ui: bool,
    },
    /// Certificate authentication: the host sends a reference, never key bytes
    /// (ADR 0011 decisions 2 and 6).
    Certificate(CertificateSource),
    Basic {
        user: String,
        password: Secret<String>,
    },
    UidOnly {
        user: String,
    },
    Bearer {
        token: Secret<String>,
    },
    ApiKey {
        name: String,
        value: Secret<String>,
    },
    OAuth2 {
        access_token: Secret<String>,
        token_type: String,
        expires_at_unix_seconds: i64,
        scope: String,
        issuer: String,
    },
}

impl ResolvedAuth {
    /// Consume the resolved material into its wire message. The [`Secret`]
    /// values are dropped (and zeroized) once copied.
    pub fn into_material(self) -> AuthMaterial {
        let kind = match self {
            Self::Anonymous => auth_material::Kind::Anonymous(AnonymousAuth {}),
            Self::Integrated { allow_ui } => {
                auth_material::Kind::Integrated(IntegratedAuth { allow_ui })
            }
            Self::Certificate(source) => {
                auth_material::Kind::Certificate(certificate_material(source))
            }
            Self::Basic { user, password } => auth_material::Kind::Basic(BasicAuth {
                user,
                password: password.expose().clone(),
            }),
            Self::UidOnly { user } => auth_material::Kind::UidOnly(UidOnlyAuth { user }),
            Self::Bearer { token } => auth_material::Kind::Bearer(BearerAuth {
                token: token.expose().clone(),
            }),
            Self::ApiKey { name, value } => auth_material::Kind::ApiKey(ApiKeyAuth {
                name,
                value: value.expose().clone(),
            }),
            Self::OAuth2 {
                access_token,
                token_type,
                expires_at_unix_seconds,
                scope,
                issuer,
            } => auth_material::Kind::Oauth2(OAuth2Auth {
                access_token: access_token.expose().clone(),
                token_type,
                expires_at_unix_seconds,
                scope,
                issuer,
            }),
        };
        AuthMaterial { kind: Some(kind) }
    }
}
/// Whether a value is a Windows absolute path: a drive-letter prefix, a UNC
/// prefix, or a rooted path (the sidecar host is Windows).
fn is_absolute_windows_path(path: &str) -> bool {
    let bytes = path.as_bytes();
    if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
        return true;
    }
    path.starts_with("\\\\") || path.starts_with('\\') || path.starts_with('/')
}

/// Whether a value is a SHA-1 thumbprint: exactly 40 ASCII hex digits, with
/// every ASCII space already removed.
fn is_sha1_thumbprint(value: &str) -> bool {
    value.len() == 40 && value.bytes().all(|byte| byte.is_ascii_hexdigit())
}

/// Parse a `CertificateStore` value: `CurrentUser` or `LocalMachine`, ASCII
/// case-insensitive after trimming ASCII whitespace. Anything else, including
/// empty, is `IM001`.
fn parse_certificate_store(value: &str) -> Result<CertificateStore, AuthError> {
    let trimmed = value.trim_matches(|character: char| character.is_ascii_whitespace());
    if trimmed.eq_ignore_ascii_case("CurrentUser") {
        Ok(CertificateStore::CurrentUser)
    } else if trimmed.eq_ignore_ascii_case("LocalMachine") {
        Ok(CertificateStore::LocalMachine)
    } else {
        Err(AuthError::config(
            "the 'CertificateStore' value must be CurrentUser or LocalMachine",
        ))
    }
}

/// Parse and validate the certificate selector into its source (ADR 0011 §6).
///
/// Exactly one of `CertificateThumbprint` and `CertificateFile` is required;
/// `CertificateStore` is store-only and `CertificateKeyFile`/`CertificatePassword`
/// are file-only. Every incomplete or contradictory combination is `IM001`
/// before any `connect`; the diagnostic names the keys and never a value.
pub(super) fn parse_certificate_source(
    connection_string: &ConnectionString,
) -> Result<CertificateSource, AuthError> {
    let thumbprint = connection_string.get("CertificateThumbprint");
    let certificate_file = connection_string.get("CertificateFile");
    let store = connection_string.get("CertificateStore");
    let key_file = connection_string.get("CertificateKeyFile");
    let password = connection_string.get("CertificatePassword");

    match (thumbprint, certificate_file) {
        (Some(_), Some(_)) => Err(AuthError::config(
            "'CertificateThumbprint' and 'CertificateFile' are mutually exclusive; set exactly one",
        )),
        (None, None) => {
            if store.is_some() {
                Err(AuthError::config(
                    "'CertificateStore' requires 'CertificateThumbprint'",
                ))
            } else if key_file.is_some() {
                Err(AuthError::config(
                    "'CertificateKeyFile' requires 'CertificateFile'",
                ))
            } else if password.is_some() {
                Err(AuthError::config(
                    "'CertificatePassword' requires 'CertificateFile'",
                ))
            } else {
                Err(AuthError::config(
                    "certificate authentication requires 'CertificateThumbprint' or 'CertificateFile'",
                ))
            }
        }
        (Some(raw_thumbprint), None) => {
            if key_file.is_some() {
                return Err(AuthError::config(
                    "'CertificateKeyFile' is only valid with 'CertificateFile'",
                ));
            }
            if password.is_some() {
                return Err(AuthError::config(
                    "'CertificatePassword' is only valid with 'CertificateFile'",
                ));
            }
            let thumbprint = raw_thumbprint.replace(' ', "");
            if !is_sha1_thumbprint(&thumbprint) {
                return Err(AuthError::config(
                    "the 'CertificateThumbprint' value must be 40 SHA-1 hex digits",
                ));
            }
            let store = match store {
                Some(value) => parse_certificate_store(value)?,
                None => CertificateStore::CurrentUser,
            };
            Ok(CertificateSource::Store { store, thumbprint })
        }
        (None, Some(certificate_file)) => {
            if store.is_some() {
                return Err(AuthError::config(
                    "'CertificateStore' is only valid with 'CertificateThumbprint'",
                ));
            }
            if !is_absolute_windows_path(certificate_file) {
                return Err(AuthError::config(
                    "the 'CertificateFile' value must be an absolute path on the sidecar host",
                ));
            }
            if let Some(key_file) = key_file
                && !is_absolute_windows_path(key_file)
            {
                return Err(AuthError::config(
                    "the 'CertificateKeyFile' value must be an absolute path on the sidecar host",
                ));
            }
            Ok(CertificateSource::File {
                certificate_file: certificate_file.to_owned(),
                key_file: key_file.map(str::to_owned),
                password: password.map(|value| Secret::new(value.to_owned())),
            })
        }
    }
}
/// Build the material for `family` from its literal credential values.
pub fn build_material(
    family: Family,
    connection_string: &ConnectionString,
) -> Result<ResolvedAuth, AuthError> {
    let resolved = match family {
        Family::Anonymous => ResolvedAuth::Anonymous,
        // The completion mode supplies `allow_ui`; a direct build defaults to
        // the non-interactive policy it can never violate.
        Family::Integrated => ResolvedAuth::Integrated { allow_ui: false },
        Family::Certificate => {
            ResolvedAuth::Certificate(parse_certificate_source(connection_string)?)
        }
        Family::Basic => ResolvedAuth::Basic {
            user: connection_string.get("UID").unwrap_or_default().to_owned(),
            password: Secret::new(connection_string.get("PWD").unwrap_or_default().to_owned()),
        },
        Family::UidOnly => ResolvedAuth::UidOnly {
            user: connection_string.get("UID").unwrap_or_default().to_owned(),
        },
        Family::Bearer => {
            let token = resolve_token_source(connection_string, "AccessToken")
                .ok_or_else(|| AuthError::config("the bearer family requires AccessToken"))?;
            ResolvedAuth::Bearer { token }
        }
        Family::ApiKey => {
            let value = resolve_token_source(connection_string, "ApiKey")
                .ok_or_else(|| AuthError::config("the API-key family requires ApiKey"))?;
            // The name is optional; an empty name means the sidecar default.
            let name = connection_string
                .get("ApiKeyName")
                .unwrap_or_default()
                .to_owned();
            ResolvedAuth::ApiKey { name, value }
        }
        Family::OAuth2 => {
            let access_token = resolve_token_source(connection_string, "OAuth2AccessToken")
                .ok_or_else(|| AuthError::config("the OAuth2 family requires OAuth2AccessToken"))?;
            ResolvedAuth::OAuth2 {
                access_token,
                token_type: "Bearer".to_owned(),
                // A pre-acquired token's expiry is unknown (ADR 0009 decision 5).
                expires_at_unix_seconds: 0,
                // Scope and issuer come from the sidecar provider; a direct
                // build has no provider metadata.
                scope: String::new(),
                issuer: String::new(),
            }
        }
    };
    Ok(resolved)
}

/// Build the integrated marker for a connect completion mode.
///
/// The completion mode is the only input: the sidecar owns the SSPI exchange
/// and the identity, so `IntegratedAuth` carries no token, user, or credential
/// (ADR 0011 decisions 2-3).
pub fn integrated_material(allow_ui: bool) -> AuthMaterial {
    ResolvedAuth::Integrated { allow_ui }.into_material()
}

/// Build, convert, and validate one wire material.
pub fn build_validated_material(
    family: Family,
    connection_string: &ConnectionString,
) -> Result<AuthMaterial, AuthError> {
    let material = build_material(family, connection_string)?.into_material();
    validate_material(&material)?;
    Ok(material)
}

/// Validate the wire shape: exactly one kind, non-empty required fields, and a
/// `Bearer` OAuth2 token type (case-insensitive).
pub fn validate_material(material: &AuthMaterial) -> Result<(), AuthError> {
    let Some(kind) = &material.kind else {
        return Err(AuthError::protocol("auth material carries no kind"));
    };
    match kind {
        auth_material::Kind::Anonymous(_) => Ok(()),
        auth_material::Kind::Integrated(_) => Ok(()),
        auth_material::Kind::Certificate(certificate) => validate_certificate(certificate),
        auth_material::Kind::Basic(basic) => require(&basic.user, "Basic.user"),
        auth_material::Kind::UidOnly(uid_only) => require(&uid_only.user, "UidOnly.user"),
        auth_material::Kind::Bearer(bearer) => require(&bearer.token, "Bearer.token"),
        auth_material::Kind::ApiKey(api_key) => require(&api_key.value, "ApiKey.value"),
        auth_material::Kind::Oauth2(oauth2) => {
            require(&oauth2.access_token, "OAuth2.access_token")?;
            require(&oauth2.token_type, "OAuth2.token_type")?;
            if !oauth2.token_type.eq_ignore_ascii_case("Bearer") {
                return Err(AuthError::protocol(
                    "OAuth2.token_type must be Bearer (case-insensitive)",
                ));
            }
            Ok(())
        }
    }
}

/// Validate a `CertificateAuth` wire message: exactly one source, a well-formed
/// thumbprint or absolute paths, and a known store enum. These are host
/// configuration defects (`IM001`), never a protocol error (ADR 0011 §6, §8).
fn validate_certificate(certificate: &CertificateAuth) -> Result<(), AuthError> {
    match &certificate.source {
        None => Err(AuthError::config(
            "CertificateAuth must set exactly one source",
        )),
        Some(certificate_auth::Source::Store(store)) => {
            if !is_sha1_thumbprint(&store.thumbprint) {
                return Err(AuthError::config(
                    "the 'CertificateThumbprint' value must be 40 SHA-1 hex digits",
                ));
            }
            if CertificateStore::try_from(store.store).is_err() {
                return Err(AuthError::config(
                    "CertificateAuth carries an unknown CertificateStore",
                ));
            }
            Ok(())
        }
        Some(certificate_auth::Source::File(file)) => {
            if !is_absolute_windows_path(&file.certificate_file) {
                return Err(AuthError::config(
                    "the 'CertificateFile' value must be an absolute path on the sidecar host",
                ));
            }
            if !file.key_file.is_empty() && !is_absolute_windows_path(&file.key_file) {
                return Err(AuthError::config(
                    "the 'CertificateKeyFile' value must be an absolute path on the sidecar host",
                ));
            }
            Ok(())
        }
    }
}

fn require(value: &str, field: &str) -> Result<(), AuthError> {
    if value.is_empty() {
        return Err(AuthError::protocol(format!(
            "auth material field {field} is empty"
        )));
    }
    Ok(())
}

/// The pre-connect auth-config request: connection id and the raw string only.
pub fn auth_config_request(connection_id: u64, connection_string: &str) -> AuthConfigRequest {
    AuthConfigRequest {
        connection_id,
        connection_string: connection_string.to_owned(),
    }
}

/// The SQLSTATE and message a failed `auth_config` reply maps to (ADR 0009
/// decision 4). An absent state is `HY000`; an absent message gets a generic
/// one.
pub(crate) fn auth_config_failure(reply: &AuthConfigResponse) -> (&str, &str) {
    let state = if reply.sql_state.is_empty() {
        "HY000"
    } else {
        reply.sql_state.as_str()
    };
    let message = if reply.error_message.is_empty() {
        "The sidecar rejected the auth configuration"
    } else {
        reply.error_message.as_str()
    };
    (state, message)
}

/// Merge the sidecar's answer with the host's inference (ADR 0009 decision 4).
///
/// An empty `methods` list means no auth configuration for non-OAuth2 families;
/// for a selected OAuth2 family it is `IM001`, as is an absent `OAuth2Provider`.
/// An explicit family is never switched; the sidecar validates it on `connect`.
/// With no application family key, `required` selects the family: only
/// `ANONYMOUS` and `OAUTH2` (with provider metadata) are satisfiable.
pub fn merge_selection(
    inferred: Family,
    reply: &AuthConfigResponse,
) -> Result<Selection, AuthError> {
    let required = AuthMethod::try_from(reply.required).map_err(|_| {
        AuthError::protocol("AuthConfigResponse carried an unknown required method")
    })?;
    for method in &reply.methods {
        AuthMethod::try_from(*method).map_err(|_| {
            AuthError::protocol("AuthConfigResponse carried an unknown auth method")
        })?;
    }

    if reply.methods.is_empty() {
        if inferred == Family::OAuth2 {
            return Err(AuthError::config(
                "the sidecar returned an empty auth methods list for an OAuth2 connection",
            ));
        }
        return Ok(Selection::Family(inferred));
    }
    if inferred != Family::Anonymous {
        if inferred == Family::OAuth2 {
            let provider = reply.oauth2.clone().ok_or_else(|| {
                AuthError::config("the sidecar supplied no OAuth2 provider metadata")
            })?;
            return Ok(Selection::OAuth2Acquire(provider));
        }
        return Ok(Selection::Family(inferred));
    }

    match required {
        AuthMethod::Unspecified | AuthMethod::Anonymous => Ok(Selection::Family(Family::Anonymous)),
        // No application family key and the sidecar requires integrated: the
        // host selects it and applies the completion-mode `allow_ui` policy.
        AuthMethod::Integrated => Ok(Selection::Family(Family::Integrated)),
        // v1 has no connect-time certificate picker or enumeration, so a
        // required certificate with no application selector cannot be
        // satisfied (ADR 0011 decisions 4, 10).
        AuthMethod::Certificate => Err(AuthError::config(
            "the sidecar requires certificate authentication but the application supplied no selector; set 'CertificateThumbprint' or 'CertificateFile'",
        )),
        AuthMethod::Oauth2 => {
            let provider = reply.oauth2.clone().ok_or_else(|| {
                AuthError::config("the sidecar requires OAuth2 but supplied no provider metadata")
            })?;
            Ok(Selection::OAuth2Acquire(provider))
        }
        other => Err(AuthError::config(format!(
            "the sidecar requires {} but the application supplied no credential source",
            method_name(other)
        ))),
    }
}

fn method_name(method: AuthMethod) -> &'static str {
    match method {
        AuthMethod::Unspecified => "no family",
        AuthMethod::Anonymous => "anonymous",
        AuthMethod::Basic => "basic",
        AuthMethod::UidOnly => "uid_only",
        AuthMethod::Bearer => "bearer",
        AuthMethod::ApiKey => "api_key",
        AuthMethod::Oauth2 => "oauth2",
        AuthMethod::Integrated => "integrated",
        AuthMethod::Certificate => "certificate",
    }
}
#[cfg(test)]
mod tests {
    use super::super::test_support::*;
    use super::super::*;
    use super::*;

    use flex_odbc_proto::{OAuth2ClientAuth, OAuth2Flow, OAuth2TokenResponseFields};

    use crate::oauth::cache::TokenCache;
    use crate::oauth::config::OAuth2Config;

    fn echo_of(text: &str) -> String {
        echo_connection_string(&ConnectionString::parse_lenient(text))
    }

    // --- Certificate inference and grammar (ADR 0011 decisions 1 and 6) ---

    const THUMBPRINT: &str = "0123456789abcdef0123456789abcdef01234567";
    const CERT_FILE: &str = r"C:\flex-test\client.pfx";
    const KEY_FILE: &str = r"C:\flex-test\client.key";

    fn certificate_source(text: &str) -> CertificateSource {
        let connection = cs(text);
        assert_eq!(infer_family(&connection), Ok(Family::Certificate), "{text}");
        match build_material(Family::Certificate, &connection) {
            Ok(ResolvedAuth::Certificate(source)) => source,
            other => panic!("expected certificate material, got {other:?}"),
        }
    }

    fn expect_im001(text: &str, key: &str) {
        let error = infer_family(&cs(text)).expect_err(text);
        assert_eq!(error.sql_state, "IM001", "{text}");
        assert!(error.message.contains(key), "{text}: {}", error.message);
    }

    #[test]
    fn certificate_thumbprint_alone_selects_the_store_source() {
        match certificate_source(&format!("CertificateThumbprint={THUMBPRINT}")) {
            CertificateSource::Store { store, thumbprint } => {
                assert_eq!(store, CertificateStore::CurrentUser);
                assert_eq!(thumbprint, THUMBPRINT);
            }
            other => panic!("expected the store source, got {other:?}"),
        }
    }

    #[test]
    fn certificate_file_alone_selects_the_file_source() {
        match certificate_source(&format!("CertificateFile={CERT_FILE}")) {
            CertificateSource::File {
                certificate_file,
                key_file,
                password,
            } => {
                assert_eq!(certificate_file, CERT_FILE);
                assert_eq!(key_file, None);
                assert_eq!(password, None);
            }
            other => panic!("expected the file source, got {other:?}"),
        }
    }

    #[test]
    fn certificate_store_selects_current_user_or_local_machine_case_insensitively() {
        for value in ["CurrentUser", "currentuser", "CURRENTUSER", " CurrentUser "] {
            match certificate_source(&format!(
                "CertificateThumbprint={THUMBPRINT};CertificateStore={value}"
            )) {
                CertificateSource::Store { store, .. } => {
                    assert_eq!(store, CertificateStore::CurrentUser, "{value}")
                }
                other => panic!("expected the store source, got {other:?}"),
            }
        }
        for value in ["LocalMachine", "localmachine", "LOCALMACHINE"] {
            match certificate_source(&format!(
                "CertificateThumbprint={THUMBPRINT};CertificateStore={value}"
            )) {
                CertificateSource::Store { store, .. } => {
                    assert_eq!(store, CertificateStore::LocalMachine, "{value}")
                }
                other => panic!("expected the store source, got {other:?}"),
            }
        }
    }

    #[test]
    fn certificate_store_absent_defaults_to_current_user() {
        match certificate_source(&format!("CertificateThumbprint={THUMBPRINT}")) {
            CertificateSource::Store { store, .. } => {
                assert_eq!(store, CertificateStore::CurrentUser)
            }
            other => panic!("expected the store source, got {other:?}"),
        }
    }

    #[test]
    fn certificate_store_unknown_or_empty_value_is_im001() {
        for value in ["MyStore", "current-user", ""] {
            expect_im001(
                &format!("CertificateThumbprint={THUMBPRINT};CertificateStore={value}"),
                "CertificateStore",
            );
        }
    }

    #[test]
    fn certificate_thumbprint_and_file_together_are_im001() {
        expect_im001(
            &format!("CertificateThumbprint={THUMBPRINT};CertificateFile={CERT_FILE}"),
            "CertificateThumbprint",
        );
    }

    #[test]
    fn certificate_neither_source_is_im001() {
        for key in [
            "CertificateStore",
            "CertificateKeyFile",
            "CertificatePassword",
        ] {
            expect_im001(&format!("{key}=value"), key);
        }
    }

    #[test]
    fn certificate_store_requires_a_thumbprint() {
        expect_im001(
            &format!("CertificateFile={CERT_FILE};CertificateStore=LocalMachine"),
            "CertificateStore",
        );
    }

    #[test]
    fn certificate_key_file_and_password_require_a_file() {
        for key in ["CertificateKeyFile", "CertificatePassword"] {
            expect_im001(
                &format!("CertificateThumbprint={THUMBPRINT};{key}=value"),
                key,
            );
        }
    }

    #[test]
    fn relative_certificate_paths_are_im001() {
        for path in ["client.pfx", "sub/client.pfx", ""] {
            expect_im001(&format!("CertificateFile={path}"), "CertificateFile");
        }
        for path in ["client.key", "sub/client.key", ""] {
            expect_im001(
                &format!("CertificateFile={CERT_FILE};CertificateKeyFile={path}"),
                "CertificateKeyFile",
            );
        }
    }

    #[test]
    fn certificate_thumbprint_requires_forty_hex_digits_ignoring_spaces() {
        // Spaces are removed and either case passes.
        let spaced = "0123 4567 89AB CDEF 0123 4567 89ab cdef 0123 4567";
        match certificate_source(&format!("CertificateThumbprint={spaced}")) {
            CertificateSource::Store { thumbprint, .. } => {
                assert_eq!(thumbprint, "0123456789ABCDEF0123456789abcdef01234567")
            }
            other => panic!("expected the store source, got {other:?}"),
        }
        for value in [
            "0123456789abcdef0123456789abcdef0123456",   // 39
            "0123456789abcdef0123456789abcdef012345678", // 41
            "0123456789abcdef0123456789abcdef0123456g",  // non-hex
            "",
        ] {
            expect_im001(
                &format!("CertificateThumbprint={value}"),
                "CertificateThumbprint",
            );
        }
    }

    #[test]
    fn empty_certificate_values_count_as_present() {
        // An empty thumbprint is present but malformed.
        expect_im001("CertificateThumbprint=", "CertificateThumbprint");
        // An empty store value is invalid.
        expect_im001(
            &format!("CertificateThumbprint={THUMBPRINT};CertificateStore="),
            "CertificateStore",
        );
        // Empty paths are present but non-absolute.
        expect_im001("CertificateFile=", "CertificateFile");
        expect_im001(
            &format!("CertificateFile={CERT_FILE};CertificateKeyFile="),
            "CertificateKeyFile",
        );
        // An empty passphrase is a present empty passphrase, valid with a file.
        match certificate_source(&format!("CertificateFile={CERT_FILE};CertificatePassword=")) {
            CertificateSource::File { password, .. } => {
                assert_eq!(password, Some(Secret::new(String::new())))
            }
            other => panic!("expected the file source, got {other:?}"),
        }
    }

    #[test]
    fn certificate_keys_are_ascii_case_insensitive() {
        match certificate_source(&format!("certificatethumbprint={THUMBPRINT}")) {
            CertificateSource::Store { thumbprint, .. } => assert_eq!(thumbprint, THUMBPRINT),
            other => panic!("expected the store source, got {other:?}"),
        }
        match certificate_source(&format!("CERTIFICATEFILE={CERT_FILE}")) {
            CertificateSource::File {
                certificate_file, ..
            } => assert_eq!(certificate_file, CERT_FILE),
            other => panic!("expected the file source, got {other:?}"),
        }
        // First occurrence wins.
        let connection = cs(&format!(
            "CertificateThumbprint={THUMBPRINT};CertificateThumbprint=not-a-thumbprint"
        ));
        assert_eq!(infer_family(&connection), Ok(Family::Certificate));
    }

    #[test]
    fn unrecognized_certificate_prefix_key_is_not_a_selector() {
        assert_eq!(
            infer_family(&cs("CertificateFoo=x;UID=u;PWD=p")),
            Ok(Family::Basic)
        );
        assert_eq!(
            infer_family(&cs("CertificateFoo=x;DSN=mock")),
            Ok(Family::Anonymous)
        );
    }

    #[test]
    fn integrated_and_certificate_are_peer_selectors_and_im001() {
        for key in [
            "CertificateStore",
            "CertificateThumbprint",
            "CertificateFile",
            "CertificateKeyFile",
            "CertificatePassword",
        ] {
            let text = format!("Trusted_Connection=yes;{key}=secret-value");
            let error = infer_family(&cs(&text)).expect_err(&text);
            assert_eq!(error.sql_state, "IM001", "{text}");
            assert!(!error.message.contains("secret-value"), "{}", error.message);
        }
        // A falsey integrated key is not a selector, so a valid certificate
        // selector still selects certificate.
        assert_eq!(
            infer_family(&cs(&format!(
                "Trusted_Connection=no;CertificateThumbprint={THUMBPRINT}"
            ))),
            Ok(Family::Certificate)
        );
    }

    #[test]
    fn certificate_wins_over_lower_families_and_copies_no_ignored_value() {
        let connection = cs(&format!(
            "CertificateThumbprint={THUMBPRINT};OAuth2AccessToken=ignored-oauth;\
             ApiKey=ignored-api;ApiKeyName=ignored-name;\
             AccessToken=ignored-bearer;UID=ignored-user;PWD=ignored-password"
        ));
        assert_eq!(infer_family(&connection), Ok(Family::Certificate));
        let material =
            build_validated_material(Family::Certificate, &connection).expect("certificate");
        assert_eq!(material_kind(&material), "certificate");
        let debug = format!("{material:?}");
        for ignored in [
            "ignored-oauth",
            "ignored-api",
            "ignored-name",
            "ignored-bearer",
            "ignored-user",
            "ignored-password",
        ] {
            assert!(!debug.contains(ignored), "{ignored} leaked: {debug}");
        }
    }

    #[test]
    fn ignored_pwd_is_dropped_from_the_forwarded_connection_string_and_is_not_used() {
        let text = format!(
            "CertificateThumbprint={THUMBPRINT};CertificateStore=LocalMachine;\
             PWD=ignored-pwd-sentinel;OAuth2ClientSecret=ignored-secret-sentinel;\
             ApiKey=ignored-api-sentinel"
        );
        let connection = cs(&text);
        assert_eq!(infer_family(&connection), Ok(Family::Certificate));
        let material =
            build_validated_material(Family::Certificate, &connection).expect("certificate");
        assert_eq!(material_kind(&material), "certificate");
        let debug = format!("{material:?}");
        // The wire string drops PWD and every other secret key; only the
        // non-secret certificate keys remain and no secret is logged.
        let wire = wire_connection_string(&text);
        assert_eq!(
            wire,
            format!("CertificateThumbprint={THUMBPRINT};CertificateStore=LocalMachine;")
        );
        for sentinel in [
            "ignored-pwd-sentinel",
            "ignored-secret-sentinel",
            "ignored-api-sentinel",
        ] {
            assert!(!debug.contains(sentinel), "{sentinel} leaked: {debug}");
            assert!(!wire.contains(sentinel), "{sentinel} leaked: {wire}");
        }
    }

    // --- Certificate wire shape and capability (ADR 0011 decisions 3-4) ---

    #[test]
    fn certificate_material_builds_the_store_arm() {
        let spaced = "0123 4567 89AB CDEF 0123 4567 89ab cdef 0123 4567";
        let material = build_validated_material(
            Family::Certificate,
            &cs(&format!(
                "CertificateThumbprint={spaced};CertificateStore=LocalMachine"
            )),
        )
        .expect("certificate material");
        match material.kind.expect("kind") {
            auth_material::Kind::Certificate(certificate) => {
                match certificate.source.expect("source") {
                    certificate_auth::Source::Store(store) => {
                        assert_eq!(store.store, CertificateStore::LocalMachine as i32);
                        assert_eq!(store.thumbprint, "0123456789ABCDEF0123456789abcdef01234567");
                    }
                    other => panic!("expected the store source, got {other:?}"),
                }
            }
            other => panic!("expected Certificate, got {}", kind_name(&other)),
        }
    }

    #[test]
    fn certificate_material_builds_the_file_arm() {
        for (text, expected_key, expected_password) in [
            (format!("CertificateFile={CERT_FILE}"), "", ""),
            (
                format!(
                    "CertificateFile={CERT_FILE};CertificateKeyFile={KEY_FILE};CertificatePassword=pass"
                ),
                KEY_FILE,
                "pass",
            ),
        ] {
            let material = build_validated_material(Family::Certificate, &cs(&text)).expect(&text);
            match material.kind.expect("kind") {
                auth_material::Kind::Certificate(certificate) => {
                    match certificate.source.expect("source") {
                        certificate_auth::Source::File(file) => {
                            assert_eq!(file.certificate_file, CERT_FILE);
                            assert_eq!(file.key_file, expected_key, "{text}");
                            assert_eq!(file.password, expected_password, "{text}");
                        }
                        other => panic!("expected the file source, got {other:?}"),
                    }
                }
                other => panic!("expected Certificate, got {}", kind_name(&other)),
            }
        }
    }

    #[test]
    fn certificate_material_requires_exactly_one_source() {
        let material = AuthMaterial {
            kind: Some(auth_material::Kind::Certificate(CertificateAuth {
                source: None,
            })),
        };
        let error = validate_material(&material).expect_err("no source is IM001");
        assert_eq!(error.sql_state, "IM001");
    }

    #[test]
    fn certificate_material_never_carries_the_private_key() {
        let material = build_validated_material(
            Family::Certificate,
            &cs(&format!(
                "CertificateFile={CERT_FILE};CertificateKeyFile={KEY_FILE}"
            )),
        )
        .expect("certificate material");
        let debug = format!("{material:?}");
        assert!(!debug.contains("PRIVATE KEY"), "{debug}");
        // The file arm names a path, never key bytes.
        match material.kind.expect("kind") {
            auth_material::Kind::Certificate(certificate) => {
                assert!(matches!(
                    certificate.source,
                    Some(certificate_auth::Source::File(_))
                ));
            }
            other => panic!("expected Certificate, got {}", kind_name(&other)),
        }
    }

    #[test]
    fn certificate_password_is_held_behind_secret_and_zeroized() {
        let sentinel = "flex-test-certificate-password-sentinel";
        match certificate_source(&format!(
            "CertificateFile={CERT_FILE};CertificatePassword={sentinel}"
        )) {
            CertificateSource::File {
                password: Some(password),
                ..
            } => {
                assert_eq!(password.expose(), sentinel);
                // The Secret wrapper redacts and zeroizes on drop.
                assert_eq!(format!("{password:?}"), "Secret(***)");
            }
            other => panic!("expected a file password, got {other:?}"),
        }
    }

    #[test]
    fn hello_fields_carry_supports_certificate_auth_in_both_directions() {
        use flex_odbc_proto::{HelloRequest, HelloResponse};
        use prost::Message;

        for value in [false, true] {
            let request = HelloRequest {
                supports_certificate_auth: value,
                ..Default::default()
            };
            let decoded =
                HelloRequest::decode(request.encode_to_vec().as_slice()).expect("hello request");
            assert_eq!(decoded.supports_certificate_auth, value);

            let response = HelloResponse {
                supports_certificate_auth: value,
                ..Default::default()
            };
            let decoded =
                HelloResponse::decode(response.encode_to_vec().as_slice()).expect("hello reply");
            assert_eq!(decoded.supports_certificate_auth, value);
        }
    }

    #[test]
    fn certificate_bit_is_ignored_without_supports_auth_material() {
        let capabilities = AuthCapabilities {
            supports_auth_material: false,
            supports_auth_config: false,
            supports_integrated_auth: false,
            supports_certificate_auth: true,
        };
        assert!(!capabilities.sends_certificate_auth());
        assert!(Family::Certificate.requires_auth_material());
    }

    #[test]
    fn certificate_material_is_sent_only_when_both_bits_are_advertised() {
        let both = AuthCapabilities {
            supports_auth_material: true,
            supports_auth_config: false,
            supports_integrated_auth: false,
            supports_certificate_auth: true,
        };
        assert!(both.sends_certificate_auth());

        let material_only = AuthCapabilities {
            supports_auth_material: true,
            supports_auth_config: false,
            supports_integrated_auth: false,
            supports_certificate_auth: false,
        };
        assert!(!material_only.sends_certificate_auth());

        let certificate_only = AuthCapabilities {
            supports_auth_material: false,
            supports_auth_config: false,
            supports_integrated_auth: false,
            supports_certificate_auth: true,
        };
        assert!(!certificate_only.sends_certificate_auth());
    }

    #[test]
    fn required_certificate_without_the_bit_is_im001() {
        let capabilities = AuthCapabilities {
            supports_auth_material: true,
            supports_auth_config: false,
            supports_integrated_auth: false,
            supports_certificate_auth: false,
        };
        assert!(!capabilities.sends_certificate_auth());

        let reply = AuthConfigResponse {
            success: true,
            methods: vec![AuthMethod::Certificate as i32],
            required: AuthMethod::Certificate as i32,
            ..Default::default()
        };
        let error = merge_selection(Family::Anonymous, &reply).expect_err("no selector");
        assert_eq!(error.sql_state, "IM001");
    }

    #[test]
    fn sidecar_without_the_material_bit_rejects_certificate_im001() {
        let capabilities = AuthCapabilities {
            supports_auth_material: false,
            supports_auth_config: true,
            supports_integrated_auth: false,
            supports_certificate_auth: true,
        };
        assert!(!capabilities.sends_certificate_auth());
    }

    // --- Certificate auth-config merge (ADR 0011 decisions 4 and 7) ---

    #[test]
    fn required_certificate_without_a_selector_is_im001_naming_the_two_keys() {
        let reply = AuthConfigResponse {
            success: true,
            methods: vec![AuthMethod::Certificate as i32],
            required: AuthMethod::Certificate as i32,
            ..Default::default()
        };
        let error = merge_selection(Family::Anonymous, &reply).expect_err("no selector");
        assert_eq!(error.sql_state, "IM001");
        assert!(
            error.message.contains("CertificateThumbprint"),
            "{}",
            error.message
        );
        assert!(
            error.message.contains("CertificateFile"),
            "{}",
            error.message
        );
    }

    #[test]
    fn required_certificate_with_a_selector_sends_it() {
        let reply = AuthConfigResponse {
            success: true,
            methods: vec![AuthMethod::Certificate as i32],
            required: AuthMethod::Certificate as i32,
            ..Default::default()
        };
        assert_eq!(
            merge_selection(Family::Certificate, &reply),
            Ok(Selection::Family(Family::Certificate))
        );
        // The present valid selector builds the material that is sent.
        let material = build_validated_material(
            Family::Certificate,
            &cs(&format!("CertificateThumbprint={THUMBPRINT}")),
        )
        .expect("certificate material");
        assert_eq!(material_kind(&material), "certificate");
    }

    #[test]
    fn explicit_family_wins_over_required_certificate() {
        let reply = AuthConfigResponse {
            success: true,
            methods: vec![AuthMethod::Certificate as i32],
            required: AuthMethod::Certificate as i32,
            ..Default::default()
        };
        assert_eq!(
            merge_selection(Family::Basic, &reply),
            Ok(Selection::Family(Family::Basic))
        );
    }

    #[test]
    fn empty_methods_list_keeps_host_certificate_inference() {
        let reply = AuthConfigResponse {
            success: true,
            ..Default::default()
        };
        assert_eq!(
            merge_selection(Family::Certificate, &reply),
            Ok(Selection::Family(Family::Certificate))
        );
    }

    #[test]
    fn certificate_is_listed_in_methods() {
        assert_eq!(
            AuthMethod::try_from(AuthMethod::Certificate as i32),
            Ok(AuthMethod::Certificate)
        );
        let reply = AuthConfigResponse {
            success: true,
            methods: vec![AuthMethod::Certificate as i32],
            required: AuthMethod::Certificate as i32,
            ..Default::default()
        };
        assert_eq!(reply.methods, vec![AuthMethod::Certificate as i32]);
        assert_eq!(reply.required, AuthMethod::Certificate as i32);
    }

    #[test]
    fn failed_auth_config_maps_the_reply_sql_state() {
        let reply = AuthConfigResponse {
            success: false,
            sql_state: "28000".to_owned(),
            error_message: "rejected".to_owned(),
            ..Default::default()
        };
        assert_eq!(auth_config_failure(&reply), ("28000", "rejected"));
        let empty = AuthConfigResponse {
            success: false,
            ..Default::default()
        };
        let (state, message) = auth_config_failure(&empty);
        assert_eq!(state, "HY000");
        assert!(!message.is_empty());
    }

    // --- Certificate redaction (ADR 0011 decision 9) ---

    #[test]
    fn certificate_password_is_in_the_redaction_list() {
        let echo = echo_of(&format!(
            "CertificateFile={CERT_FILE};CertificatePassword=sentinel;"
        ));
        assert!(echo.contains("CertificatePassword=***"), "{echo}");
        assert!(!echo.contains("sentinel"), "{echo}");
    }

    #[test]
    fn certificate_password_echo_is_substituted_and_kept_only_when_supplied() {
        let supplied = echo_of(&format!(
            "CertificateFile={CERT_FILE};CertificatePassword=pass-sentinel"
        ));
        assert!(supplied.contains("CertificatePassword=***"), "{supplied}");
        assert!(!supplied.contains("pass-sentinel"), "{supplied}");
        assert!(supplied.contains(CERT_FILE), "{supplied}");

        let absent = echo_of(&format!("CertificateFile={CERT_FILE}"));
        assert!(!absent.contains("CertificatePassword"), "{absent}");
        assert_eq!(absent, format!("CertificateFile={CERT_FILE}"));
    }

    #[test]
    fn certificate_diagnostics_name_the_key_never_the_path_thumbprint_or_password() {
        let error = infer_family(&cs("CertificateThumbprint=thumbprint-sentinel"))
            .expect_err("malformed thumbprint");
        assert!(
            error.message.contains("CertificateThumbprint"),
            "{}",
            error.message
        );
        assert!(
            !error.message.contains("thumbprint-sentinel"),
            "{}",
            error.message
        );

        let error = infer_family(&cs("CertificateFile=path-sentinel")).expect_err("relative path");
        assert!(
            error.message.contains("CertificateFile"),
            "{}",
            error.message
        );
        assert!(
            !error.message.contains("path-sentinel"),
            "{}",
            error.message
        );

        let error = infer_family(&cs(&format!(
            "CertificateThumbprint={THUMBPRINT};CertificatePassword=password-sentinel"
        )))
        .expect_err("password with a thumbprint");
        assert!(
            error.message.contains("CertificatePassword"),
            "{}",
            error.message
        );
        assert!(
            !error.message.contains("password-sentinel"),
            "{}",
            error.message
        );
    }

    #[test]
    fn certificate_material_debug_shows_only_kind_and_source() {
        let sentinel = "debug-password-sentinel";
        let material = build_material(
            Family::Certificate,
            &cs(&format!(
                "CertificateFile={CERT_FILE};CertificateKeyFile={KEY_FILE};CertificatePassword={sentinel}"
            )),
        )
        .expect("certificate material");
        let rendered = format!("{material:?}");
        assert!(rendered.contains("Certificate"), "{rendered}");
        assert!(rendered.contains("File"), "{rendered}");
        assert!(rendered.contains("password_present: true"), "{rendered}");
        assert!(!rendered.contains(sentinel), "{rendered}");
        assert!(!rendered.contains(CERT_FILE), "{rendered}");
    }

    #[test]
    fn certificate_private_key_never_crosses_the_wire() {
        let material = build_validated_material(
            Family::Certificate,
            &cs(&format!("CertificateThumbprint={THUMBPRINT}")),
        )
        .expect("certificate material");
        let debug = format!("{material:?}");
        assert!(!debug.contains("PRIVATE KEY"), "{debug}");
        assert!(!debug.contains("BEGIN"), "{debug}");
    }

    #[test]
    fn connection_string_is_forwarded_unchanged_and_never_logged() {
        let text = format!(
            "DSN=mock;CertificateFile={CERT_FILE};CertificateKeyFile={KEY_FILE};PWD=pwd-sentinel"
        );
        let echo = echo_of(&text);
        assert_eq!(
            echo, text,
            "the echo is byte-identical with no supplied secret"
        );
        assert!(echo.contains("PWD=pwd-sentinel"));
        // The echo is unchanged, while the wire string drops PWD; the
        // certificate keys do not rewrite it.
        let wire = wire_connection_string(&text);
        assert_eq!(
            wire,
            format!("DSN=mock;CertificateFile={CERT_FILE};CertificateKeyFile={KEY_FILE};")
        );
        assert!(!wire.contains("pwd-sentinel"));
        assert_eq!(infer_family(&cs(&text)), Ok(Family::Certificate));
    }

    #[test]
    fn integrated_plus_a_certificate_key_is_im001() {
        for key in [
            "CertificateStore",
            "CertificateThumbprint",
            "CertificateFile",
            "CertificateKeyFile",
            "CertificatePassword",
        ] {
            let text = format!("Trusted_Connection=yes;{key}=secret-value");
            let error = infer_family(&cs(&text)).expect_err(&text);
            assert_eq!(error.sql_state, "IM001", "{text}");
            assert!(!error.message.contains("secret-value"), "{}", error.message);
        }
    }

    #[test]
    fn certificate_rule_recognizes_exactly_the_five_adr_keys() {
        for key in [
            "certificatestore",
            "certificatethumbprint",
            "certificatefile",
            "certificatekeyfile",
            "certificatepassword",
        ] {
            let text = format!("{key}=x");
            let error = infer_family(&cs(&text)).expect_err(&text);
            assert_eq!(error.sql_state, "IM001", "{key}");
        }
        // An unrecognized Certificate* key is an unknown forwarded key.
        assert_eq!(
            infer_family(&cs("CertificateFoo=x;UID=u;PWD=p")),
            Ok(Family::Basic)
        );
    }

    // --- Bare values and removed keys ---

    #[test]
    fn api_key_is_selected_by_a_value_or_a_name() {
        assert_eq!(infer_family(&cs("ApiKey=k")), Ok(Family::ApiKey));
        assert_eq!(infer_family(&cs("ApiKeyName=key")), Ok(Family::ApiKey));
        assert_eq!(
            infer_family(&cs("ApiKey=;ApiKeyName=key")),
            Ok(Family::ApiKey)
        );
    }

    #[test]
    fn api_key_name_alone_is_im001() {
        let connection = cs("ApiKeyName=key");
        assert_eq!(infer_family(&connection), Ok(Family::ApiKey));
        let error = build_validated_material(Family::ApiKey, &connection)
            .expect_err("a name without a value is IM001");
        assert_eq!(error.sql_state, "IM001");
    }

    #[test]
    fn api_key_requires_a_value_not_a_name() {
        for (text, expected_name) in [
            ("ApiKey=k", ""),
            ("ApiKey=k;ApiKeyName=", ""),
            ("ApiKey=k;ApiKeyName=X-Api-Key", "X-Api-Key"),
        ] {
            let material = build_validated_material(Family::ApiKey, &cs(text)).expect(text);
            match material.kind.expect("kind") {
                auth_material::Kind::ApiKey(api_key) => {
                    assert_eq!(api_key.name, expected_name, "{text}");
                    assert_eq!(api_key.value, "k", "{text}");
                }
                other => panic!("expected ApiKey, got {other:?}"),
            }
        }

        let error = build_validated_material(Family::ApiKey, &cs("ApiKeyName=key"))
            .expect_err("only a missing value is IM001");
        assert_eq!(error.sql_state, "IM001");
    }

    #[test]
    fn bearer_is_selected_by_a_non_empty_access_token() {
        assert_eq!(infer_family(&cs("AccessToken=t")), Ok(Family::Bearer));
        assert_eq!(infer_family(&cs("AccessToken=")), Ok(Family::Anonymous));

        let error = infer_family(&cs("BearerToken=t")).expect_err("BearerToken is removed");
        assert_eq!(error.sql_state, "IM001");
        assert!(error.message.contains("BearerToken"), "{}", error.message);
        assert!(error.message.contains("AccessToken"), "{}", error.message);
    }

    #[test]
    fn removed_keys_are_im001_naming_the_replacement() {
        let cases: [(&str, Option<&str>); 12] = [
            ("ApiKeyFile", Some("ApiKey")),
            ("ApiKeyEnv", Some("ApiKey")),
            ("ApiKeyLocation", None),
            ("BearerToken", Some("AccessToken")),
            ("BearerTokenFile", Some("AccessToken")),
            ("BearerTokenEnv", Some("AccessToken")),
            ("OAuth2AccessTokenFile", Some("OAuth2AccessToken")),
            ("OAuth2AccessTokenEnv", Some("OAuth2AccessToken")),
            ("OAuth2RefreshTokenFile", Some("OAuth2RefreshToken")),
            ("OAuth2RefreshTokenEnv", Some("OAuth2RefreshToken")),
            ("OAuth2CaFile", Some("system trust store")),
            ("OAuth2CaCert", Some("system trust store")),
        ];
        for (key, replacement) in cases {
            let text = format!("DSN=mock;{key}=value");
            let error = infer_family(&cs(&text)).expect_err(key);
            assert_eq!(error.sql_state, "IM001", "{key}");
            assert!(error.message.contains(key), "{key}: {}", error.message);
            match replacement {
                Some(replacement) => {
                    assert!(
                        error.message.contains(replacement),
                        "{key}: {}",
                        error.message
                    );
                }
                None => assert!(
                    error.message.to_ascii_lowercase().contains("placement"),
                    "{key}: {}",
                    error.message
                ),
            }
        }
    }

    #[test]
    fn removed_key_wins_over_a_valid_replacement() {
        for text in [
            "BearerToken=b;AccessToken=t",
            "ApiKeyLocation=query;ApiKey=k",
            "OAuth2AccessTokenFile=missing.txt;OAuth2AccessToken=t",
            "OAuth2CaFile=missing.pem;OAuth2ClientSecret=s",
        ] {
            let error = infer_family(&cs(text)).expect_err(text);
            assert_eq!(error.sql_state, "IM001", "{text}");
        }
    }

    #[test]
    fn removed_key_is_case_insensitive_and_presence_only() {
        for text in [
            "bEaReRtOkEn=",
            "apikeylocation=",
            "OAuth2AccessTokenFile=",
            "oauth2cafile=",
        ] {
            let error = infer_family(&cs(text)).expect_err(text);
            assert_eq!(error.sql_state, "IM001", "{text}");
        }
    }

    #[test]
    fn empty_value_is_absent_for_values_but_not_for_uid_pwd() {
        assert_eq!(infer_family(&cs("AccessToken=")), Ok(Family::Anonymous));
        assert_eq!(infer_family(&cs("ApiKey=")), Ok(Family::Anonymous));
        assert_eq!(infer_family(&cs("ApiKeyName=")), Ok(Family::Anonymous));

        let basic = cs("UID=u;PWD=");
        assert_eq!(infer_family(&basic), Ok(Family::Basic));

        // Non-token configuration keys select their family by presence.
        assert_eq!(infer_family(&cs("OAuth2ClientSecret=")), Ok(Family::OAuth2));
        assert_eq!(infer_family(&cs("OAuth2Proxy=")), Ok(Family::OAuth2));
    }

    // --- Wire shape ---

    #[test]
    fn auth_material_builds_exactly_one_kind_per_family() {
        let cases = [
            (Family::Anonymous, "DSN=mock", "anonymous"),
            (Family::Basic, "UID=u;PWD=p", "basic"),
            (Family::UidOnly, "UID=u", "uid_only"),
            (Family::Bearer, "AccessToken=t", "bearer"),
            (Family::ApiKey, "ApiKey=k;ApiKeyName=key", "api_key"),
            (Family::OAuth2, "OAuth2AccessToken=t", "oauth2"),
        ];
        for (family, text, expected) in cases {
            let material = build_validated_material(family, &cs(text)).expect("build material");
            assert_eq!(material_kind(&material), expected, "{family:?}");
        }
    }

    #[test]
    fn auth_material_rejects_empty_required_fields() {
        let cases = [
            AuthMaterial {
                kind: Some(auth_material::Kind::Basic(BasicAuth {
                    user: String::new(),
                    password: "p".to_owned(),
                })),
            },
            AuthMaterial {
                kind: Some(auth_material::Kind::UidOnly(UidOnlyAuth {
                    user: String::new(),
                })),
            },
            AuthMaterial {
                kind: Some(auth_material::Kind::Bearer(BearerAuth {
                    token: String::new(),
                })),
            },
            AuthMaterial {
                kind: Some(auth_material::Kind::ApiKey(ApiKeyAuth {
                    name: "n".to_owned(),
                    value: String::new(),
                })),
            },
            AuthMaterial {
                kind: Some(auth_material::Kind::Oauth2(OAuth2Auth {
                    access_token: String::new(),
                    token_type: "Bearer".to_owned(),
                    expires_at_unix_seconds: 0,
                    scope: String::new(),
                    issuer: String::new(),
                })),
            },
            AuthMaterial {
                kind: Some(auth_material::Kind::Oauth2(OAuth2Auth {
                    access_token: "t".to_owned(),
                    token_type: String::new(),
                    expires_at_unix_seconds: 0,
                    scope: String::new(),
                    issuer: String::new(),
                })),
            },
        ];
        for material in cases {
            let error = validate_material(&material).expect_err("empty required field");
            assert_eq!(error.sql_state, "HY000");
        }

        // Basic.password and ApiKey.name may be empty.
        let basic = AuthMaterial {
            kind: Some(auth_material::Kind::Basic(BasicAuth {
                user: "u".to_owned(),
                password: String::new(),
            })),
        };
        validate_material(&basic).expect("an empty password is valid");

        let api_key = AuthMaterial {
            kind: Some(auth_material::Kind::ApiKey(ApiKeyAuth {
                name: String::new(),
                value: "v".to_owned(),
            })),
        };
        validate_material(&api_key).expect("an empty API-key name is valid");
    }

    #[test]
    fn api_key_material_carries_an_optional_name_and_a_value() {
        for (text, expected_name) in [
            ("ApiKey=k", ""),
            ("ApiKey=k;ApiKeyName=", ""),
            ("ApiKey=k;ApiKeyName=X-Api-Key", "X-Api-Key"),
        ] {
            let material = build_validated_material(Family::ApiKey, &cs(text)).expect(text);
            match material.kind.expect("kind") {
                auth_material::Kind::ApiKey(api_key) => {
                    assert_eq!(api_key.name, expected_name, "{text}");
                    assert_eq!(api_key.value, "k", "{text}");
                }
                other => panic!("expected ApiKey, got {other:?}"),
            }
        }
    }

    #[test]
    fn non_bearer_oauth2_token_type_is_hy000() {
        for token_type in ["MAC", "bearer-ish", ""] {
            let material = AuthMaterial {
                kind: Some(auth_material::Kind::Oauth2(OAuth2Auth {
                    access_token: "t".to_owned(),
                    token_type: token_type.to_owned(),
                    expires_at_unix_seconds: 0,
                    scope: String::new(),
                    issuer: String::new(),
                })),
            };
            let error = validate_material(&material).expect_err("non-Bearer type");
            assert_eq!(error.sql_state, "HY000", "{token_type}");
        }

        let material = AuthMaterial {
            kind: Some(auth_material::Kind::Oauth2(OAuth2Auth {
                access_token: "t".to_owned(),
                token_type: "bEaReR".to_owned(),
                expires_at_unix_seconds: 0,
                scope: String::new(),
                issuer: String::new(),
            })),
        };
        validate_material(&material).expect("case-insensitive Bearer");
    }

    #[test]
    fn oauth2_auth_carries_only_access_token_expiry_scope_issuer() {
        let provider = OAuth2Provider {
            default_scope: "a b".to_owned(),
            issuer: "https://issuer".to_owned(),
            ..Default::default()
        };
        let config = OAuth2Config::from_provider(
            &provider,
            &cs("OAuth2AccessToken=token;OAuth2RefreshToken=refresh;OAuth2ClientSecret=secret"),
        )
        .expect("config");
        let acquisition = acquire_oauth2(
            &config,
            &PanicTransport,
            &TokenCache::new(),
            0,
            None,
            false,
            &AcquisitionSeams {
                interactive: None,
                device: None,
                cancel: None,
                discovery_clock: &|| std::time::Duration::ZERO,
            },
        )
        .expect("oauth2");
        let material = acquisition.auth.into_material();
        match material.kind.expect("kind") {
            auth_material::Kind::Oauth2(oauth2) => {
                assert_eq!(oauth2.access_token, "token");
                assert_eq!(oauth2.token_type, "Bearer");
                assert_eq!(oauth2.expires_at_unix_seconds, 0);
                assert_eq!(oauth2.scope, "a b");
                assert_eq!(oauth2.issuer, "https://issuer");
            }
            other => panic!("expected OAuth2, got {other:?}"),
        }
    }

    // --- Integrated wire shape and capability (ADR 0011 decisions 3-4) ---

    #[test]
    fn integrated_material_builds_the_integrated_arm() {
        for allow_ui in [false, true] {
            let material = integrated_material(allow_ui);
            match material.kind.expect("kind") {
                auth_material::Kind::Integrated(integrated) => {
                    assert_eq!(integrated.allow_ui, allow_ui);
                }
                other => panic!("expected Integrated, got {}", kind_name(&other)),
            }
        }
    }

    #[test]
    fn integrated_material_carries_only_allow_ui() {
        use prost::Message;

        // `IntegratedAuth` has exactly one field: `allow_ui = 1` is a varint.
        // `AuthMaterial.integrated = 7` is a length-delimited arm: tag 0x3a,
        // length 2, then field 1 = true.
        let encoded = integrated_material(true).encode_to_vec();
        assert_eq!(encoded, vec![0x3a, 0x02, 0x08, 0x01]);
        let debug = format!("{:?}", integrated_material(true));
        assert!(debug.contains("Integrated"));
        assert!(debug.contains("allow_ui: true"));
    }

    #[test]
    fn integrated_material_passes_validation() {
        for allow_ui in [false, true] {
            validate_material(&integrated_material(allow_ui)).expect("no required field");
        }
    }

    #[test]
    fn hello_fields_carry_supports_integrated_auth_in_both_directions() {
        use flex_odbc_proto::{HelloRequest, HelloResponse};
        use prost::Message;

        for value in [false, true] {
            let request = HelloRequest {
                supports_integrated_auth: value,
                ..Default::default()
            };
            let decoded =
                HelloRequest::decode(request.encode_to_vec().as_slice()).expect("hello request");
            assert_eq!(decoded.supports_integrated_auth, value);

            let response = HelloResponse {
                supports_integrated_auth: value,
                ..Default::default()
            };
            let decoded =
                HelloResponse::decode(response.encode_to_vec().as_slice()).expect("hello reply");
            assert_eq!(decoded.supports_integrated_auth, value);
        }
    }

    #[test]
    fn protocol_version_remains_one() {
        assert_eq!(crate::ipc::PROTOCOL_VERSION, 1);
    }

    #[test]
    fn integrated_material_is_sent_only_when_both_bits_are_advertised() {
        let both = AuthCapabilities {
            supports_auth_material: true,
            supports_auth_config: false,
            supports_integrated_auth: true,
            supports_certificate_auth: false,
        };
        assert!(both.sends_connect_auth());
        assert!(both.sends_integrated_auth());

        let material_only = AuthCapabilities {
            supports_auth_material: true,
            supports_auth_config: false,
            supports_integrated_auth: false,
            supports_certificate_auth: false,
        };
        assert!(material_only.sends_connect_auth());
        assert!(!material_only.sends_integrated_auth());

        let integrated_only = AuthCapabilities {
            supports_auth_material: false,
            supports_auth_config: false,
            supports_integrated_auth: true,
            supports_certificate_auth: false,
        };
        assert!(!integrated_only.sends_connect_auth());
        assert!(!integrated_only.sends_integrated_auth());
    }

    #[test]
    fn anonymous_candidate_with_required_integrated_selects_integrated() {
        let reply = AuthConfigResponse {
            success: true,
            methods: vec![AuthMethod::Integrated as i32],
            required: AuthMethod::Integrated as i32,
            ..Default::default()
        };
        assert_eq!(
            merge_selection(Family::Anonymous, &reply),
            Ok(Selection::Family(Family::Integrated))
        );
    }

    #[test]
    fn explicit_family_wins_over_required_integrated() {
        let reply = AuthConfigResponse {
            success: true,
            methods: vec![AuthMethod::Integrated as i32],
            required: AuthMethod::Integrated as i32,
            ..Default::default()
        };
        assert_eq!(
            merge_selection(Family::Basic, &reply),
            Ok(Selection::Family(Family::Basic))
        );
    }

    #[test]
    fn empty_methods_list_keeps_host_integrated_inference() {
        let reply = AuthConfigResponse {
            success: true,
            ..Default::default()
        };
        assert_eq!(
            merge_selection(Family::Integrated, &reply),
            Ok(Selection::Family(Family::Integrated))
        );
    }

    // --- Capability and merge ---

    #[test]
    fn auth_config_is_requested_only_when_advertised() {
        let both = AuthCapabilities {
            supports_auth_material: true,
            supports_auth_config: true,
            supports_integrated_auth: false,
            supports_certificate_auth: false,
        };
        assert!(both.sends_auth_config());

        let config_only = AuthCapabilities {
            supports_auth_material: false,
            supports_auth_config: true,
            supports_integrated_auth: false,
            supports_certificate_auth: false,
        };
        assert!(!config_only.sends_auth_config());

        let material_only = AuthCapabilities {
            supports_auth_material: true,
            supports_auth_config: false,
            supports_integrated_auth: false,
            supports_certificate_auth: false,
        };
        assert!(!material_only.sends_auth_config());
    }

    #[test]
    fn connect_auth_is_sent_only_when_advertised() {
        assert!(
            AuthCapabilities {
                supports_auth_material: true,
                supports_auth_config: false,
                supports_integrated_auth: false,
                supports_certificate_auth: false,
            }
            .sends_connect_auth()
        );
        assert!(
            !AuthCapabilities {
                supports_auth_material: false,
                supports_auth_config: true,
                supports_integrated_auth: false,
                supports_certificate_auth: false,
            }
            .sends_connect_auth()
        );
        assert!(!AuthCapabilities::default().sends_connect_auth());
    }

    #[test]
    fn material_bit_alone_permits_connect_auth_and_config_alone_is_ignored() {
        let material_only = AuthCapabilities {
            supports_auth_material: true,
            supports_auth_config: false,
            supports_integrated_auth: false,
            supports_certificate_auth: false,
        };
        assert!(material_only.sends_connect_auth());
        assert!(!material_only.sends_auth_config());

        let config_only = AuthCapabilities {
            supports_auth_material: false,
            supports_auth_config: true,
            supports_integrated_auth: false,
            supports_certificate_auth: false,
        };
        assert!(!config_only.sends_connect_auth());
        assert!(!config_only.sends_auth_config());
    }

    #[test]
    fn sidecar_with_neither_bit_makes_material_families_im001() {
        let capabilities = AuthCapabilities::default();
        assert!(!capabilities.sends_connect_auth());
        assert!(!capabilities.sends_auth_config());
        assert!(Family::Basic.requires_auth_material());
        assert!(Family::Integrated.requires_auth_material());
        assert!(Family::Certificate.requires_auth_material());
        assert!(Family::OAuth2.requires_auth_material());
        assert!(Family::Bearer.requires_auth_material());
        assert!(Family::ApiKey.requires_auth_material());
        assert!(!Family::UidOnly.requires_auth_material());
        assert!(!Family::Anonymous.requires_auth_material());
    }

    #[test]
    fn empty_methods_list_means_no_auth_configuration() {
        let reply = AuthConfigResponse {
            success: true,
            ..Default::default()
        };
        assert_eq!(
            merge_selection(Family::Basic, &reply),
            Ok(Selection::Family(Family::Basic))
        );
    }

    #[test]
    fn sidecar_provider_is_authoritative() {
        let provider = OAuth2Provider {
            issuer: "https://issuer".to_owned(),
            authorization_endpoint: "https://issuer/authorize".to_owned(),
            token_endpoint: "https://issuer/token".to_owned(),
            default_scope: "sidecar-scope".to_owned(),
            default_client_id: "sidecar-client".to_owned(),
            ..Default::default()
        };
        let config = OAuth2Config::from_provider(&provider, &cs("OAuth2ClientSecret=s"))
            .expect("provider config");
        assert_eq!(config.client_id.as_deref(), Some("sidecar-client"));
        assert_eq!(config.scope.as_deref(), Some("sidecar-scope"));
        assert_eq!(config.issuer.as_deref(), Some("https://issuer"));
        assert_eq!(
            config.token_endpoint.as_deref(),
            Some("https://issuer/token")
        );

        // The connection-string provider keys are rejected before inference.
        for key in [
            "OAuth2ClientId=app-client",
            "OAuth2Scope=app-scope",
            "OAuth2Issuer=https://app.example",
            "OAuth2TokenEndpoint=https://app.example/token",
        ] {
            let error = infer_family(&cs(key)).expect_err(key);
            assert_eq!(error.sql_state, "IM001", "{key}");
        }
    }

    #[test]
    fn oauth2_selection_requires_a_provider_message() {
        let reply = AuthConfigResponse {
            success: true,
            methods: vec![AuthMethod::Oauth2 as i32],
            required: AuthMethod::Oauth2 as i32,
            oauth2: None,
            ..Default::default()
        };
        let error =
            merge_selection(Family::OAuth2, &reply).expect_err("explicit OAuth2 without provider");
        assert_eq!(error.sql_state, "IM001");
        let error = merge_selection(Family::Anonymous, &reply)
            .expect_err("required OAuth2 without provider");
        assert_eq!(error.sql_state, "IM001");
    }

    #[test]
    fn sidecar_provider_never_carries_a_secret() {
        // The provider message has exactly these 14 public fields; constructing
        // it without `..Default::default()` is a compile-time check that no
        // client secret, refresh token, or access token field exists on it.
        let provider = OAuth2Provider {
            issuer: "https://issuer.example".to_owned(),
            authorization_endpoint: "https://issuer.example/authorize".to_owned(),
            token_endpoint: "https://issuer.example/token".to_owned(),
            default_scope: "scope".to_owned(),
            default_client_id: "public-client".to_owned(),
            flows: vec![OAuth2Flow::Oauth2FlowAuthorizationCode as i32],
            discovery_url: "https://issuer.example/.well-known/openid-configuration".to_owned(),
            device_authorization_endpoint: "https://issuer.example/device".to_owned(),
            token_response_fields: Some(OAuth2TokenResponseFields::default()),
            default_flow: OAuth2Flow::Oauth2FlowAuthorizationCode as i32,
            client_auth: OAuth2ClientAuth::Oauth2ClientAuthBasic as i32,
            redirect_uri: "http://127.0.0.1:8080/callback".to_owned(),
            http_timeout_ms: 1000,
            interactive_timeout_ms: 2000,
        };
        let config =
            OAuth2Config::from_provider(&provider, &cs("UID=user")).expect("provider config");
        assert!(config.client_secret.is_none());
        assert!(config.access_token.is_none());
        assert!(config.refresh_token.is_none());
        assert_eq!(config.client_id.as_deref(), Some("public-client"));

        // The host-side keys remain the only source of the three secrets.
        let host = OAuth2Config::from_provider(
            &provider,
            &cs("OAuth2ClientSecret=host-secret;OAuth2AccessToken=host-access;OAuth2RefreshToken=host-refresh"),
        )
        .expect("host secrets");
        assert_eq!(
            host.client_secret.as_ref().expect("secret").expose(),
            "host-secret"
        );
        assert_eq!(
            host.access_token.as_ref().expect("access").expose(),
            "host-access"
        );
        assert_eq!(
            host.refresh_token.as_ref().expect("refresh").expose(),
            "host-refresh"
        );
    }

    #[test]
    fn sidecar_full_endpoints_mean_no_discovery() {
        let authorization = OAuth2Provider {
            authorization_endpoint: "https://sidecar.example/authorize".to_owned(),
            token_endpoint: "https://sidecar.example/token".to_owned(),
            default_client_id: "sidecar-client".to_owned(),
            ..Default::default()
        };
        let config =
            OAuth2Config::from_provider(&authorization, &cs("")).expect("authorization code");
        let endpoints = resolve_endpoints(
            &config,
            &PanicTransport,
            &|| std::time::Duration::ZERO,
            &|| false,
        )
        .expect("no discovery");
        assert_eq!(
            endpoints.authorization.as_deref(),
            Some("https://sidecar.example/authorize")
        );
        assert_eq!(endpoints.token, "https://sidecar.example/token");
        assert!(endpoints.discovery.is_none());

        let device = OAuth2Provider {
            default_flow: OAuth2Flow::Oauth2FlowDeviceCode as i32,
            device_authorization_endpoint: "https://sidecar.example/device".to_owned(),
            token_endpoint: "https://sidecar.example/token".to_owned(),
            default_client_id: "sidecar-client".to_owned(),
            ..Default::default()
        };
        let config = OAuth2Config::from_provider(&device, &cs("")).expect("device code");
        let endpoints = resolve_endpoints(
            &config,
            &PanicTransport,
            &|| std::time::Duration::ZERO,
            &|| false,
        )
        .expect("no discovery");
        assert_eq!(
            endpoints.device_authorization.as_deref(),
            Some("https://sidecar.example/device")
        );
        assert_eq!(endpoints.token, "https://sidecar.example/token");
        assert!(endpoints.discovery.is_none());

        let client_credentials = OAuth2Provider {
            default_flow: OAuth2Flow::Oauth2FlowClientCredentials as i32,
            token_endpoint: "https://sidecar.example/token".to_owned(),
            default_client_id: "sidecar-client".to_owned(),
            ..Default::default()
        };
        let config = OAuth2Config::from_provider(&client_credentials, &cs("OAuth2ClientSecret=s"))
            .expect("client credentials");
        let endpoints = resolve_endpoints(
            &config,
            &PanicTransport,
            &|| std::time::Duration::ZERO,
            &|| false,
        )
        .expect("no discovery");
        assert_eq!(endpoints.token, "https://sidecar.example/token");
        assert!(endpoints.discovery.is_none());
    }

    #[test]
    fn malformed_reply_enum_is_hy000() {
        let bad_methods = AuthConfigResponse {
            success: true,
            methods: vec![999],
            ..Default::default()
        };
        let error = merge_selection(Family::Basic, &bad_methods).expect_err("out-of-enum methods");
        assert_eq!(error.sql_state, "HY000");

        let bad_required = AuthConfigResponse {
            success: true,
            methods: vec![AuthMethod::Basic as i32],
            required: 999,
            ..Default::default()
        };
        let error =
            merge_selection(Family::Basic, &bad_required).expect_err("out-of-enum required");
        assert_eq!(error.sql_state, "HY000");
    }

    #[test]
    fn sidecar_discovery_url_wins_over_sidecar_issuer() {
        let provider = OAuth2Provider {
            issuer: "https://sidecar-issuer.example".to_owned(),
            discovery_url: "https://sidecar.example/oidc-config".to_owned(),
            default_client_id: "c".to_owned(),
            ..Default::default()
        };
        let config = OAuth2Config::from_provider(&provider, &cs("OAuth2ClientSecret=s"))
            .expect("provider config");
        let transport = DiscoveryTransport::new(
            br#"{"issuer":"https://sidecar-issuer.example","authorization_endpoint":"https://sidecar-issuer.example/authorize","token_endpoint":"https://sidecar-issuer.example/token"}"#,
        );
        let endpoints =
            resolve_endpoints(&config, &transport, &|| std::time::Duration::ZERO, &|| {
                false
            })
            .expect("discovery");
        assert_eq!(
            transport.requests(),
            vec!["https://sidecar.example/oidc-config".to_owned()],
            "the provider discovery URL is fetched and the provider issuer is ignored"
        );
        assert_eq!(endpoints.token, "https://sidecar-issuer.example/token");
    }

    #[test]
    fn token_response_field_map_is_validated_without_a_token_request() {
        let explicit = cs("OAuth2AccessToken=literal;OAuth2ClientSecret=s");
        for fields in [
            OAuth2TokenResponseFields {
                access_token: "error".to_owned(),
                ..Default::default()
            },
            OAuth2TokenResponseFields {
                expiry_mode: 99,
                ..Default::default()
            },
        ] {
            let provider = OAuth2Provider {
                token_response_fields: Some(fields),
                ..Default::default()
            };
            let error = oauth2_material(&explicit, &provider, false, None, &Seams::capture())
                .expect_err("an invalid map fails closed even with a literal token");
            assert_eq!(error.sql_state, "IM001");
        }
    }

    #[test]
    fn no_discovery_when_provider_endpoints_are_complete() {
        let provider = OAuth2Provider {
            authorization_endpoint: "https://sidecar.example/authorize".to_owned(),
            token_endpoint: "https://sidecar.example/token".to_owned(),
            default_client_id: "sidecar-client".to_owned(),
            ..Default::default()
        };
        let config = OAuth2Config::from_provider(&provider, &cs("")).expect("provider endpoints");
        let endpoints = resolve_endpoints(
            &config,
            &PanicTransport,
            &|| std::time::Duration::ZERO,
            &|| false,
        )
        .expect("no discovery");
        assert_eq!(endpoints.token, "https://sidecar.example/token");
        assert!(endpoints.discovery.is_none());
    }

    #[test]
    fn sidecar_required_anonymous_is_selected_when_no_family_key_is_present() {
        let reply = AuthConfigResponse {
            success: true,
            methods: vec![AuthMethod::Anonymous as i32],
            required: AuthMethod::Anonymous as i32,
            ..Default::default()
        };
        assert_eq!(
            merge_selection(Family::Anonymous, &reply),
            Ok(Selection::Family(Family::Anonymous))
        );
    }

    #[test]
    fn sidecar_required_family_without_a_material_source_is_im001() {
        for required in [
            AuthMethod::Basic,
            AuthMethod::UidOnly,
            AuthMethod::Bearer,
            AuthMethod::ApiKey,
        ] {
            let reply = AuthConfigResponse {
                success: true,
                methods: vec![required as i32],
                required: required as i32,
                ..Default::default()
            };
            let error = merge_selection(Family::Anonymous, &reply)
                .expect_err("no material source is IM001");
            assert_eq!(error.sql_state, "IM001", "{required:?}");
        }

        let oauth2 = AuthConfigResponse {
            success: true,
            methods: vec![AuthMethod::Oauth2 as i32],
            required: AuthMethod::Oauth2 as i32,
            oauth2: Some(OAuth2Provider {
                issuer: "https://issuer".to_owned(),
                ..Default::default()
            }),
            ..Default::default()
        };
        assert!(matches!(
            merge_selection(Family::Anonymous, &oauth2),
            Ok(Selection::OAuth2Acquire(_))
        ));
    }

    #[test]
    fn auth_config_request_carries_connection_id_and_raw_string_with_no_secret() {
        let redacted = wire_connection_string("DSN=mock;UID=u;PWD=p");
        assert_eq!(redacted, "DSN=mock;UID=u;");
        let request = auth_config_request(7, &redacted);
        assert_eq!(request.connection_id, 7);
        assert_eq!(request.connection_string, "DSN=mock;UID=u;");
        assert!(!request.connection_string.contains("PWD"));
        // The message has exactly the two fields the spec defines.
        let encoded = flex_odbc_proto::AuthConfigRequest {
            connection_id: request.connection_id,
            connection_string: request.connection_string.clone(),
        };
        assert_eq!(encoded, request);
    }

    // --- Redaction ---

    #[test]
    fn driver_config_debug_redacts_every_auth_secret() {
        let resolved = build_material(
            Family::Basic,
            &cs("UID=user-sentinel;PWD=password-sentinel"),
        )
        .expect("basic");
        let rendered = format!("{resolved:?}");
        assert!(!rendered.contains("password-sentinel"), "{rendered}");

        let resolved =
            build_material(Family::Bearer, &cs("AccessToken=bearer-sentinel")).expect("bearer");
        assert!(!format!("{resolved:?}").contains("bearer-sentinel"));

        let resolved = build_material(
            Family::ApiKey,
            &cs("ApiKey=api-key-sentinel;ApiKeyName=key"),
        )
        .expect("api key");
        assert!(!format!("{resolved:?}").contains("api-key-sentinel"));

        let resolved = build_material(
            Family::OAuth2,
            &cs("OAuth2AccessToken=access-sentinel;OAuth2RefreshToken=refresh-sentinel;OAuth2ClientSecret=client-sentinel"),
        )
        .expect("oauth2");
        let rendered = format!("{resolved:?}");
        assert!(!rendered.contains("access-sentinel"), "{rendered}");
        assert!(!rendered.contains("refresh-sentinel"), "{rendered}");
        assert!(!rendered.contains("client-sentinel"), "{rendered}");
    }

    #[test]
    fn auth_diagnostics_name_the_key_never_the_value() {
        let error = infer_family(&cs("PWD=pwd-sentinel")).expect_err("PWD without UID");
        assert!(error.message.contains("PWD"), "{}", error.message);
        assert!(!error.message.contains("pwd-sentinel"), "{}", error.message);

        let error = infer_family(&cs("BearerToken=bearer-sentinel")).expect_err("removed key");
        assert!(error.message.contains("BearerToken"), "{}", error.message);
        assert!(error.message.contains("AccessToken"), "{}", error.message);
        assert!(
            !error.message.contains("bearer-sentinel"),
            "{}",
            error.message
        );

        let connection = cs("ApiKeyName=name-sentinel");
        assert_eq!(infer_family(&connection), Ok(Family::ApiKey));
        let error = build_validated_material(Family::ApiKey, &connection)
            .expect_err("a missing value is IM001");
        assert!(error.message.contains("ApiKey"), "{}", error.message);
        assert!(
            !error.message.contains("name-sentinel"),
            "{}",
            error.message
        );
    }

    #[test]
    fn integrated_diagnostics_name_the_key_never_the_value() {
        for (text, key) in [
            (
                "Trusted_Connection=integrated-sentinel",
                "Trusted_Connection",
            ),
            (
                "Integrated Security=integrated-sentinel",
                "Integrated Security",
            ),
        ] {
            let error = infer_family(&cs(text)).expect_err(text);
            assert!(error.message.contains(key), "{text}: {}", error.message);
            assert!(
                !error.message.contains("integrated-sentinel"),
                "{text}: {}",
                error.message
            );
        }
    }

    #[test]
    fn integrated_material_debug_shows_only_kind_and_allow_ui() {
        let rendered = format!("{:?}", ResolvedAuth::Integrated { allow_ui: true });
        assert!(rendered.contains("Integrated"), "{rendered}");
        assert!(rendered.contains("allow_ui: true"), "{rendered}");
        assert_eq!(rendered, "Integrated { allow_ui: true }");
    }
}
