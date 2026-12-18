//! Data-source authentication: inference, bare credential values, wire
//! material, and the pre-connect auth-config exchange (ADR 0009 decisions 1-4
//! and 9).
//!
//! The family is inferred from the completed connection string; the host then
//! reads the family's literal value, builds one [`AuthMaterial`], and sends it
//! on `connect` only when the sidecar advertised `supports_auth_material`.
//! Secret values live behind [`Secret`] until the proto message is built, and
//! diagnostics name the key, never the value.

use std::sync::{Arc, Mutex};

use flex_odbc_proto::{
    AnonymousAuth, ApiKeyAuth, AuthConfigRequest, AuthConfigResponse, AuthMaterial, AuthMethod,
    BasicAuth, BearerAuth, CertificateAuth, CertificateStore, Diagnostic, FileCertificate,
    GetInfoResponse, IntegratedAuth, OAuth2Auth, OAuth2Provider, OperationResponse,
    RefreshAuthRequest, StoreCertificate, UidOnlyAuth, auth_material, certificate_auth, request,
    response,
};

use crate::error::IpcError;

use crate::oauth::browser::BrowserLauncher;
use crate::oauth::cache::{CacheKey, TokenCache};
use crate::oauth::config::{ExpiryMode, Flow, OAuth2Config};
use crate::oauth::device::{DeviceCodeClock, DeviceCodePresenter};
use crate::oauth::http::{ExchangeCancel, HttpTransport};
use crate::oauth::pkce::{self, CodeVerifier};
use crate::oauth::{ConnectCancel, InteractiveConsent, device, discovery, token};
use crate::secret::Secret;
use crate::setup_engine::dsn::ConnectionString;
use crate::setup_engine::schema::Schema;

// The OAuth2 engine stays crate-private; the scripted browser, OIDC transport,
// and device-code seams are re-exported so the SDK conformance tier can drive
// interactive consent, token acquisition, and the device grant without a real
// network, browser, message box, or clock.
pub use crate::oauth::browser::{
    LaunchRecord, ScriptedBrowser, install_scripted_browser, take_scripted_browser,
};
pub use crate::oauth::device::{
    DeviceCodePrompt, ScriptedDeviceCodeClock, ScriptedDeviceCodePresenter,
    install_scripted_device_code_clock, install_scripted_device_code_presenter,
    take_scripted_device_code_clock, take_scripted_device_code_presenter,
};
pub use crate::oauth::discovery::{
    ScriptedDiscoveryClock, install_scripted_discovery_clock, take_scripted_discovery_clock,
};
pub use crate::oauth::http::{
    DeviceAuthorizationMode, DiscoveryMode, HttpPolicy, ProxyPolicy, RecordedHttpPolicy,
    RecordedHttpRequest, RecordedProxyPolicy, RecordedTlsPolicy, ScriptedTransport, TlsPolicy,
    TokenMode, install_scripted_transport, take_scripted_transport,
};

/// A host auth configuration defect (ADR 0009 decision 8).
pub const STATE_CONFIG: &str = "IM001";
/// A malformed auth-config reply or auth material (ADR 0009 decision 8).
pub const STATE_PROTOCOL: &str = "HY000";
/// A data-source connection-establishment failure (ADR 0009 decision 8).
pub const STATE_CONNECTION: &str = "08001";
/// A transport failure during the refresh or retry stage: the channel is gone,
/// so the operation reports the session's connection state.
const STATE_TRANSPORT: &str = "08S01";
/// An invalid authorization specification (ADR 0009 decision 8).
pub const STATE_AUTHORIZATION: &str = "28000";
/// The interactive consent wait expired or was cancelled, and it backs a
/// cancelled host-side acquisition (ADR 0009 decisions 7 and 11). The same
/// state serves the mid-session acquisition window.
pub const STATE_TIMEOUT: &str = "HY008";

/// A host-side auth failure with the SQLSTATE the connect entrypoint posts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthError {
    pub sql_state: &'static str,
    pub message: String,
    invalid_grant: bool,
    transport: bool,
}

impl AuthError {
    pub fn config(message: impl Into<String>) -> Self {
        Self {
            sql_state: STATE_CONFIG,
            message: message.into(),
            invalid_grant: false,
            transport: false,
        }
    }

    pub fn protocol(message: impl Into<String>) -> Self {
        Self {
            sql_state: STATE_PROTOCOL,
            message: message.into(),
            invalid_grant: false,
            transport: false,
        }
    }

    /// A token or discovery endpoint could not be reached (network or TLS).
    pub fn connection(message: impl Into<String>) -> Self {
        Self {
            sql_state: STATE_CONNECTION,
            message: message.into(),
            invalid_grant: false,
            transport: false,
        }
    }

    /// A genuine transport failure (network, TLS, or timeout), which permits
    /// the one best-effort discovery re-fetch. A bare non-2xx endpoint reply
    /// is [`AuthError::connection`], not this.
    pub fn transport(message: impl Into<String>) -> Self {
        Self {
            sql_state: STATE_CONNECTION,
            message: message.into(),
            invalid_grant: false,
            transport: true,
        }
    }

    /// A credential the authorization server or data source rejected.
    pub fn authorization(message: impl Into<String>) -> Self {
        Self {
            sql_state: STATE_AUTHORIZATION,
            message: message.into(),
            invalid_grant: false,
            transport: false,
        }
    }

    /// An OAuth `invalid_grant` response, which permits a fresh-flow fallback.
    pub fn invalid_grant(message: impl Into<String>) -> Self {
        Self {
            sql_state: STATE_AUTHORIZATION,
            message: message.into(),
            invalid_grant: true,
            transport: false,
        }
    }

    /// The interactive consent wait expired or was cancelled, or a host-side
    /// acquisition window was signalled (the mid-session refresh included).
    pub fn timeout(message: impl Into<String>) -> Self {
        Self {
            sql_state: STATE_TIMEOUT,
            message: message.into(),
            invalid_grant: false,
            transport: false,
        }
    }

    /// Whether the authorization server answered `invalid_grant`.
    pub fn is_invalid_grant(&self) -> bool {
        self.invalid_grant
    }

    /// Whether the failure was a genuine transport error (network, TLS, or
    /// timeout) rather than an endpoint reply.
    pub fn is_transport(&self) -> bool {
        self.transport
    }
}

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
    /// Whether the family needs a secret or exchange the legacy
    /// connection-string path cannot deliver without `supports_auth_material`.
    pub fn requires_auth_material(self) -> bool {
        matches!(
            self,
            Self::Integrated | Self::Certificate | Self::OAuth2 | Self::ApiKey | Self::Bearer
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

/// The hello capability bits that gate structured authentication.
///
/// The bits describe the transport handshake, so the type lives beside the
/// sidecar and is re-exported here for the ODBC layer.
pub use crate::sidecar::AuthCapabilities;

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
fn parse_certificate_source(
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
        (false, true) => Err(AuthError::config(
            "PWD was supplied without UID; both are required for Basic authentication",
        )),
        (false, false) => Ok(Family::Anonymous),
    }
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
                // A pre-acquired token's expiry is unknown (ADR 0009 §5).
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

/// Read one literal, non-empty credential value. An empty value counts as
/// absent (ADR 0009 decision 1); the host never reads a file or environment
/// variable (decision 2).
pub(crate) fn resolve_token_source(
    connection_string: &ConnectionString,
    literal_key: &str,
) -> Option<Secret<String>> {
    connection_string
        .get(literal_key)
        .filter(|value| !value.is_empty())
        .map(|value| Secret::new(value.to_owned()))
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

/// One connection-string segment as [`echo_connection_string`] reads it.
struct Segment<'a> {
    /// Whether the segment is a `key=value` pair rather than bare text.
    pair: bool,
    /// The key with surrounding blanks trimmed; empty for a bare segment.
    key: &'a str,
    /// The key through its `=`; empty for a bare segment.
    key_and_equals: &'a str,
    /// The value with brace quoting removed and blanks trimmed.
    value: String,
    /// The text a non-secret pair preserves: key through value, without the
    /// separating `;`.
    verbatim: &'a str,
    /// Whether a `;` follows the segment.
    separator: bool,
    /// Byte index just past the segment, including a consumed `;`.
    next: usize,
}

fn is_blank(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t')
}

fn is_blank_char(character: char) -> bool {
    matches!(character, ' ' | '\t')
}

/// Read one connection-string segment from `start`.
fn scan_segment(completed: &str, start: usize) -> Segment<'_> {
    let bytes = completed.as_bytes();
    let mut index = start;
    while index < bytes.len() && bytes[index] != b'=' && bytes[index] != b';' {
        index += 1;
    }
    if index >= bytes.len() || bytes[index] == b';' {
        // No `=`: a bare segment, copied or skipped with its separator.
        let next = (index + 1).min(bytes.len());
        return Segment {
            pair: false,
            key: "",
            key_and_equals: "",
            value: String::new(),
            verbatim: &completed[start..next],
            separator: false,
            next,
        };
    }

    // `bytes[index] == b'='`. A brace-quoted value may contain `;` and a
    // doubled `}}` escape, so the value span follows the connection-string
    // grammar rather than the next `;`.
    let equals = index;
    let key = completed[start..equals].trim();
    let key_and_equals = &completed[start..=equals];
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
                let character = completed[index..]
                    .chars()
                    .next()
                    .expect("index is on a character boundary");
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
        completed[value_start..index]
            .trim_matches(is_blank_char)
            .to_owned()
    };
    let verbatim = &completed[start..index];
    let separator = index < bytes.len() && bytes[index] == b';';
    if separator {
        index += 1;
    }
    Segment {
        pair: true,
        key,
        key_and_equals,
        value,
        verbatim,
        separator,
        next: index,
    }
}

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

/// Whether the connection string has a `key` attribute, ASCII
/// case-insensitively and by presence only.
fn connection_string_has_key(completed: &str, name: &str) -> bool {
    let mut index = 0;
    while index < completed.len() {
        let segment = scan_segment(completed, index);
        index = segment.next;
        if segment.pair && segment.key.eq_ignore_ascii_case(name) {
            return true;
        }
    }
    false
}

/// The first value of a `key` attribute, ASCII case-insensitively.
fn connection_string_value(completed: &str, name: &str) -> Option<String> {
    let mut index = 0;
    while index < completed.len() {
        let segment = scan_segment(completed, index);
        index = segment.next;
        if segment.pair && segment.key.eq_ignore_ascii_case(name) {
            return Some(segment.value);
        }
    }
    None
}

/// The connection-string text the sidecar receives: secret segments removed.
///
/// Every `OAuth2ClientSecret`, `OAuth2RefreshToken`, `OAuth2AccessToken`, and
/// `CertificatePassword` segment is dropped. `PWD`, `ApiKey`, and `AccessToken`
/// are dropped when `auth_is_structured` is true, because the credential then
/// crosses the wire only as structured authentication material. A dropped pair
/// removes its key, `=`, value (including braces), and its own trailing `;`;
/// every other pair and bare segment keeps its original text, order, and
/// separator (ADR 0009 decision 9).
pub fn wire_connection_string(completed: &str, auth_is_structured: bool) -> String {
    const ALWAYS_DROPPED: [&str; 4] = [
        "OAuth2ClientSecret",
        "OAuth2RefreshToken",
        "OAuth2AccessToken",
        "CertificatePassword",
    ];
    const CONDITIONAL_DROPPED: [&str; 3] = ["PWD", "ApiKey", "AccessToken"];

    let mut wire = String::with_capacity(completed.len());
    let mut index = 0;
    while index < completed.len() {
        let segment = scan_segment(completed, index);
        index = segment.next;
        if !segment.pair {
            wire.push_str(segment.verbatim);
            continue;
        }
        let dropped = ALWAYS_DROPPED
            .iter()
            .any(|key| segment.key.eq_ignore_ascii_case(key))
            || (auth_is_structured
                && CONDITIONAL_DROPPED
                    .iter()
                    .any(|key| segment.key.eq_ignore_ascii_case(key)));
        if dropped {
            continue;
        }
        wire.push_str(segment.verbatim);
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
pub fn echo_connection_string(completed: &str) -> String {
    const REDACTED_KEYS: [&str; 4] = [
        "OAuth2AccessToken",
        "OAuth2RefreshToken",
        "OAuth2ClientSecret",
        "CertificatePassword",
    ];

    let savefile = connection_string_has_key(completed, "SAVEFILE");
    let schema = if savefile {
        let driver = connection_string_value(completed, "DRIVER");
        crate::config::setup_schema_for_driver(driver.as_deref())
    } else {
        None
    };

    let mut echo = String::with_capacity(completed.len());
    let mut index = 0;
    while index < completed.len() {
        let segment = scan_segment(completed, index);
        index = segment.next;
        if !segment.pair {
            echo.push_str(segment.verbatim);
            continue;
        }
        if savefile && omits_from_savefile(segment.key, schema.as_ref()) {
            continue;
        }
        if REDACTED_KEYS
            .iter()
            .any(|key| segment.key.eq_ignore_ascii_case(key))
        {
            echo.push_str(segment.key_and_equals);
            echo.push_str("***");
        } else {
            echo.push_str(segment.verbatim);
        }
        if segment.separator {
            echo.push(';');
        }
    }
    echo
}

/// The endpoints a flow needs after discovery fills any absent value.
#[derive(Debug)]
pub(crate) struct Endpoints {
    pub(crate) issuer: Option<String>,
    pub(crate) authorization: Option<String>,
    pub(crate) token: String,
    pub(crate) device_authorization: Option<String>,
    /// Whether the token endpoint came from discovery rather than an explicit
    /// `OAuth2TokenEndpoint` (ADR 0009 decision 6).
    pub(crate) token_discovered: bool,
    /// The discovery point the endpoints came from, for the one best-effort
    /// re-fetch after a token transport failure.
    pub(crate) discovery: Option<discovery::DiscoveryPoint>,
}

/// Resolve the token endpoint (and the flow's other endpoint), fetching OIDC
/// discovery only when an endpoint is absent.
pub(crate) fn resolve_endpoints(
    config: &OAuth2Config,
    transport: &dyn HttpTransport,
) -> Result<Endpoints, AuthError> {
    // A pre-acquired refresh token runs the refresh grant, which needs only the
    // token endpoint; no other endpoint is part of that flow.
    let needs_authorization =
        config.flow == Flow::AuthorizationCode && config.refresh_token.is_none();
    let needs_device = config.flow == Flow::DeviceCode && config.refresh_token.is_none();
    let endpoints = if let Some(token) = config.token_endpoint.clone()
        && (!needs_authorization || config.authorization_endpoint.is_some())
        && (!needs_device || config.device_authorization_endpoint.is_some())
    {
        Endpoints {
            issuer: config.issuer.clone(),
            authorization: config.authorization_endpoint.clone(),
            token,
            device_authorization: config.device_authorization_endpoint.clone(),
            token_discovered: false,
            discovery: None,
        }
    } else {
        // The discovery point is an explicit discovery URL, else an issuer;
        // discovery never runs when the explicit or sidecar endpoints already
        // satisfy the flow (the branch above).
        let point = discovery::DiscoveryPoint::new(
            config.discovery_url.as_deref(),
            config.issuer.as_deref(),
        )
        .ok_or_else(|| {
            AuthError::config(
                "the OAuth2 flow requires an endpoint, discovery_url, or issuer for discovery",
            )
        })?;
        let metadata = discovery::discover(&point, transport, config.http_timeout)?;
        Endpoints {
            issuer: Some(metadata.issuer),
            authorization: config
                .authorization_endpoint
                .clone()
                .or(metadata.authorization_endpoint),
            token: config
                .token_endpoint
                .clone()
                .unwrap_or(metadata.token_endpoint),
            device_authorization: config
                .device_authorization_endpoint
                .clone()
                .or(metadata.device_authorization_endpoint),
            token_discovered: config.token_endpoint.is_none(),
            discovery: Some(point),
        }
    };

    // The authorization-code flow cannot run without its endpoint (ADR 0009
    // decision 6); the device flow checks its own endpoint only once a request
    // is actually needed, so a cached token still short-circuits.
    if needs_authorization && endpoints.authorization.is_none() {
        return Err(AuthError::protocol(
            "the OIDC discovery document is missing the required 'authorization_endpoint' field",
        ));
    }

    Ok(endpoints)
}

/// One acquired OAuth2 token and the cache partition it occupies.
///
/// `cache_key` is `None` for a pre-acquired access token, which has no cache
/// entry to evict when the data source later rejects it. `config`,
/// `token_endpoint`, and `refresh_token` are retained so the connection can
/// refresh mid-session (ADR 0009 decision 6).
pub(crate) struct TokenAcquisition {
    pub auth: ResolvedAuth,
    pub cache_key: Option<CacheKey>,
    pub config: OAuth2Config,
    pub token_endpoint: Option<String>,
    pub refresh_token: Option<Secret<String>>,
}

/// The device-grant seams one acquisition uses (RFC 8628).
///
/// The presenter and clock are process-global installable seams in tests; the
/// browser is the same launcher the authorization-code consent uses.
pub(crate) struct DeviceFlowSeams<'a> {
    pub presenter: &'a dyn DeviceCodePresenter,
    /// `None` lets production start its clock from the device authorization
    /// response time; tests install a scripted clock.
    pub clock: Option<&'a dyn DeviceCodeClock>,
    pub browser: &'a dyn BrowserLauncher,
}

/// The interactive seams one acquisition may use: authorization-code consent
/// and the device-grant presenter, clock, and browser.
pub(crate) struct AcquisitionSeams<'a> {
    pub interactive: Option<&'a dyn InteractiveConsent>,
    pub device: Option<DeviceFlowSeams<'a>>,
    /// The DBC's connect-in-progress signal; a cancel wakes an interactive
    /// wait without a sidecar frame (ADR 0009 decision 11).
    pub cancel: Option<&'a ConnectCancel>,
}

/// Classify a token-exchange result against the connect window.
///
/// A signalled window that aborted the exchange is the connect's own `HY008`,
/// not a transport failure: the host-side cancel won before any endpoint
/// result existed, and no discovery re-fetch may run for it (ADR 0009
/// decisions 7 and 11).
fn cancelled_acquisition(
    cancel: Option<&dyn ExchangeCancel>,
    result: Result<token::AccessToken, AuthError>,
) -> Result<token::AccessToken, AuthError> {
    match result {
        Err(_) if cancel.is_some_and(|window| window.is_cancelled()) => Err(AuthError::timeout(
            "the OAuth2 token acquisition was canceled",
        )),
        other => other,
    }
}

/// Acquire one OAuth2 access token for the host connect slice (ADR 0009
/// decisions 5-7).
///
/// The pre-connect auth-config merge resolves the configuration; callers pass
/// the parsed config, the HTTP transport, the process-global cache, the current
/// Unix time, the application `UID`, the completion-mode consent policy, and
/// the interactive seams the flow needs.
pub(crate) fn acquire_oauth2(
    config: &OAuth2Config,
    transport: &dyn HttpTransport,
    cache: &TokenCache,
    now: u64,
    uid: Option<&str>,
    allow_interactive: bool,
    seams: AcquisitionSeams<'_>,
) -> Result<TokenAcquisition, AuthError> {
    // A pre-acquired access token skips discovery and acquisition entirely.
    if let Some(access_token) = &config.access_token {
        return Ok(TokenAcquisition {
            auth: ResolvedAuth::OAuth2 {
                access_token: access_token.clone(),
                token_type: "Bearer".to_owned(),
                expires_at_unix_seconds: 0,
                scope: config.scope.clone().unwrap_or_default(),
                issuer: config.issuer.clone().unwrap_or_default(),
            },
            cache_key: None,
            config: config.clone(),
            token_endpoint: config.token_endpoint.clone(),
            refresh_token: config.refresh_token.clone(),
        });
    }

    let endpoints = resolve_endpoints(config, transport)?;
    let token_discovered = endpoints.token_discovered;
    let token_endpoint = endpoints.token.clone();
    let issuer = endpoints.issuer.clone();
    let key = CacheKey::new(
        issuer.as_deref().unwrap_or(&token_endpoint),
        config.client_id.as_deref().unwrap_or_default(),
        config.scope.as_deref().unwrap_or_default(),
        config.flow,
        config.client_secret.as_ref(),
        uid,
    );

    // A transport failure against a discovered token endpoint forces one
    // best-effort metadata re-fetch of the same discovery point; the original
    // error is still returned and the token request is never retried
    // (ADR 0009 decision 6).
    let refetch_point = endpoints.discovery.clone();
    let refetch_clock = discovery::now;
    let refetch = discovery::TokenFailureRefetch::new(
        discovery::global_cache(),
        refetch_point,
        transport,
        config.http_timeout,
        &refetch_clock,
    );

    // A connect cancel aborts an in-flight token POST through the same
    // whole-exchange seam the mid-session refresh uses (ADR 0009 decision 11).
    let cancel = seams.cancel.map(|window| window as &dyn ExchangeCancel);

    let entry = cache.acquire(
        &key,
        now,
        allow_interactive,
        || {
            if let Some(refresh_token) = &config.refresh_token {
                let mut request =
                    token::refresh_request(config, &token_endpoint, refresh_token.expose())?;
                return refetch.guard(
                    token_discovered,
                    cancelled_acquisition(
                        cancel,
                        token::exchange(
                            transport,
                            &mut request,
                            config.http_timeout,
                            &config.token_response_fields,
                            cancel,
                        ),
                    ),
                );
            }
            match config.flow {
                Flow::ClientCredentials => {
                    let mut request = token::client_credentials_request(config, &token_endpoint)?;
                    refetch.guard(
                        token_discovered,
                        cancelled_acquisition(
                            cancel,
                            token::exchange(
                                transport,
                                &mut request,
                                config.http_timeout,
                                &config.token_response_fields,
                                cancel,
                            ),
                        ),
                    )
                }
                Flow::AuthorizationCode => {
                    let Some(interactive) = seams.interactive else {
                        return Err(AuthError::authorization(
                            "interactive consent is required for the OAuth2 authorization-code flow",
                        ));
                    };
                    if !allow_interactive {
                        return Err(AuthError::authorization(
                            "interactive consent is required for the OAuth2 authorization-code flow",
                        ));
                    }
                    let verifier = CodeVerifier::generate()?;
                    let state = pkce::generate_state()?;
                    let mut endpoint_config = config.clone();
                    endpoint_config.authorization_endpoint = endpoints.authorization.clone();
                    let url = pkce::authorization_url(&endpoint_config, &verifier, &state)?;
                    let grant = interactive.authorize(&url, &state, &verifier)?;
                    let mut exchange_config = config.clone();
                    exchange_config.redirect_uri = grant.redirect_uri;
                    let mut request = token::authorization_code_request(
                        &exchange_config,
                        &token_endpoint,
                        &grant.code,
                        verifier.expose(),
                    )?;
                    refetch.guard(
                        token_discovered,
                        cancelled_acquisition(
                            cancel,
                            token::exchange(
                                transport,
                                &mut request,
                                config.http_timeout,
                                &config.token_response_fields,
                                cancel,
                            ),
                        ),
                    )
                }
                Flow::DeviceCode => {
                    // The consent check runs before the device authorization
                    // request, so a NOPROMPT connect issues no code.
                    if !allow_interactive {
                        return Err(AuthError::authorization(
                            "interactive consent is required for the OAuth2 device authorization grant",
                        ));
                    }
                    let Some(device_seams) = seams.device.as_ref() else {
                        return Err(AuthError::protocol(
                            "the OAuth2 device-flow seams are unavailable",
                        ));
                    };
                    let device_endpoint = discovery::device_authorization_endpoint(
                        endpoints.device_authorization.as_deref(),
                    )?;
                    // Only the token poll triggers the re-fetch; a failed
                    // device-authorization request is not a token request.
                    let authorization =
                        device::request_authorization(config, transport, device_endpoint)?;
                    let token = cancelled_acquisition(
                        cancel,
                        device::poll(
                            config,
                            transport,
                            &token_endpoint,
                            &authorization,
                            device::DeviceRunner {
                                presenter: device_seams.presenter,
                                clock: device_seams.clock,
                                browser: device_seams.browser,
                                cancel: seams.cancel,
                            },
                        ),
                    );
                    refetch.guard(token_discovered, token)
                }
            }
        },
        |refresh_token| {
            let token = token::refresh_request(config, &token_endpoint, refresh_token).and_then(
                |mut request| {
                    cancelled_acquisition(
                        cancel,
                        token::exchange(
                            transport,
                            &mut request,
                            config.http_timeout,
                            &config.token_response_fields,
                            cancel,
                        ),
                    )
                },
            );
            refetch.guard(token_discovered, token)
        },
    );
    // A cancel that wins anywhere in the acquisition is the connect's `HY008`,
    // whatever the inner call reported; the exchange itself already avoids the
    // discovery re-fetch above (ADR 0009 decision 11).
    let entry = match entry {
        Ok(entry) => entry,
        Err(_) if cancel.is_some_and(|window| window.is_cancelled()) => {
            return Err(AuthError::timeout(
                "the OAuth2 token acquisition was canceled",
            ));
        }
        Err(error) => return Err(error),
    };

    Ok(TokenAcquisition {
        auth: ResolvedAuth::OAuth2 {
            access_token: entry.access_token.clone(),
            token_type: entry.token_type.clone(),
            expires_at_unix_seconds: entry.expires_at as i64,
            scope: if entry.scope.is_empty() {
                config.scope.clone().unwrap_or_default()
            } else {
                entry.scope.clone()
            },
            issuer: issuer.clone().unwrap_or_default(),
        },
        cache_key: Some(key),
        config: config.clone(),
        token_endpoint: Some(token_endpoint),
        refresh_token: entry
            .refresh_token
            .clone()
            .or_else(|| config.refresh_token.clone()),
    })
}

/// The per-connection state a mid-session access-token refresh needs
/// (ADR 0009 decision 6).
///
/// The tokens are secret; `Debug` prints only the endpoint and partition.
pub(crate) struct RefreshContext {
    config: OAuth2Config,
    token_endpoint: Option<String>,
    cache_key: Option<CacheKey>,
    issuer: String,
    current: Mutex<Secret<String>>,
    refresh_token: Mutex<Option<Secret<String>>>,
    /// The host-side acquisition window a DBC cancel signals (F7). The
    /// blocking `POST` observes it, and it wraps the refresh frame; each of
    /// the frame and retry boundaries closes it atomically with the cancel
    /// check. `SQLCancelHandle(SQL_HANDLE_DBC, ...)` returns `SQL_SUCCESS`
    /// with no DBC diagnostic while it is open (ADR 0009 decisions 6 and 11).
    host: ConnectCancel,
}

impl RefreshContext {
    pub(crate) fn new(
        config: OAuth2Config,
        token_endpoint: Option<String>,
        cache_key: Option<CacheKey>,
        access_token: Secret<String>,
        refresh_token: Option<Secret<String>>,
        issuer: String,
    ) -> Self {
        Self {
            config,
            token_endpoint,
            cache_key,
            issuer,
            current: Mutex::new(access_token),
            refresh_token: Mutex::new(refresh_token),
            host: ConnectCancel::new(),
        }
    }

    /// Open the host-side acquisition window. The guard closes it on every
    /// return, including an unwinding panic caught at the FFI boundary.
    pub(crate) fn begin_host_work(&self) -> HostWorkGuard<'_> {
        self.host.begin();
        HostWorkGuard(self)
    }

    fn finish_host_work(&self) {
        self.host.finish();
    }

    /// Signal the host-side acquisition window. Returns whether it was open; a
    /// signal after the retry began is the sidecar's in-flight path instead.
    pub(crate) fn signal_host_work(&self) -> bool {
        self.host.signal()
    }

    /// Close the host-side acquisition window, atomically reporting whether a
    /// cancel was signalled while it was open. A signal after this close is
    /// advisory; the acquisition won the race.
    pub(crate) fn close_host_work(&self) -> bool {
        self.host.close()
    }

    /// Whether a cancel won the host-side acquisition window.
    pub(crate) fn host_work_cancelled(&self) -> bool {
        self.host.is_cancelled()
    }

    /// The blocking exchange's cancellation seam.
    fn cancel_signal(&self) -> &dyn ExchangeCancel {
        &self.host
    }

    fn rejected(&self) -> Secret<String> {
        Secret::new(
            self.current
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .expose()
                .clone(),
        )
    }

    fn fallback_refresh(&self) -> Option<Secret<String>> {
        self.refresh_token
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .as_ref()
            .map(|token| Secret::new(token.expose().clone()))
    }

    fn replace(&self, access_token: Secret<String>, refresh_token: Option<Secret<String>>) {
        *self
            .current
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = access_token;
        *self
            .refresh_token
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = refresh_token;
    }
}

/// Closes a [`RefreshContext`] host-side acquisition window when dropped.
pub(crate) struct HostWorkGuard<'a>(&'a RefreshContext);

impl Drop for HostWorkGuard<'_> {
    fn drop(&mut self) {
        self.0.finish_host_work();
    }
}

impl std::fmt::Debug for RefreshContext {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("RefreshContext")
            .field("token_endpoint", &self.token_endpoint)
            .field("cache_key", &self.cache_key)
            .finish_non_exhaustive()
    }
}

/// The access token a mid-session refresh produced, with the metadata the
/// `refresh_auth` frame carries.
pub(crate) struct RefreshedToken {
    pub access_token: Secret<String>,
    pub token_type: String,
    pub expires_at_unix_seconds: i64,
    pub scope: String,
    pub issuer: String,
}

/// Why a mid-operation refresh stage failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RefreshFailure {
    /// The host-side acquisition window ran out (`SQL_ATTR_LOGIN_TIMEOUT`).
    AcquisitionTimeout,
    /// The token acquisition itself failed.
    AcquisitionFailure,
    /// The sidecar rejected the `refresh_auth` frame.
    Rejected,
    /// The `refresh_auth` reply was malformed.
    Malformed,
    /// The transport failed during the refresh or the retry.
    Transport,
    /// A cancel won before the retry.
    Cancelled,
}

/// The outcome of one `refresh_auth` exchange.
pub(crate) enum RefreshReply {
    /// The sidecar replaced the held token.
    Accepted,
    /// The sidecar answered `success = false`. `sql_state` is the server's
    /// state verbatim, which may be empty.
    Rejected {
        sql_state: String,
        message: String,
        diagnostics: Vec<Diagnostic>,
    },
    /// The reply body was not a `RefreshAuthResponse`.
    Malformed,
    /// The sidecar answered the refresh as a canceled operation (`HY008`).
    Cancelled,
}

/// The refresh/retry policy for a rejected access token, owned by the ODBC
/// layer (ADR 0009 decision 6).
///
/// The transport only carries envelopes; this type decides when a `28000`
/// reply triggers a refresh, classifies the `refresh_auth` reply, and maps each
/// failure onto the SQLSTATE the original operation reports. It also drives the
/// one retry, sending through the caller's closure so it never touches the
/// transport directly.
pub(crate) struct RetryPolicy;

impl RetryPolicy {
    /// The SQLSTATE the original operation reports for `failure`.
    pub(crate) fn sql_state(failure: RefreshFailure, server_state: &str) -> &str {
        match failure {
            RefreshFailure::AcquisitionTimeout | RefreshFailure::Cancelled => "HY008",
            RefreshFailure::AcquisitionFailure => STATE_AUTHORIZATION,
            RefreshFailure::Rejected => {
                if server_state.is_empty() {
                    STATE_PROTOCOL
                } else {
                    server_state
                }
            }
            RefreshFailure::Malformed => STATE_PROTOCOL,
            RefreshFailure::Transport => STATE_TRANSPORT,
        }
    }

    /// Whether a reply carries the OAuth2 rejection a refresh is triggered by.
    pub(crate) fn is_refresh_trigger(body: &response::Body) -> bool {
        match body {
            response::Body::Operation(operation) => {
                !operation.success && operation.sql_state == STATE_AUTHORIZATION
            }
            response::Body::GetInfo(reply) => {
                !reply.success && reply.sql_state == STATE_AUTHORIZATION
            }
            _ => false,
        }
    }

    /// Map a `refresh_auth` reply onto its outcome.
    pub(crate) fn classify_refresh_reply(body: response::Body) -> RefreshReply {
        match body {
            response::Body::RefreshAuth(reply) if reply.success => RefreshReply::Accepted,
            response::Body::RefreshAuth(reply) => RefreshReply::Rejected {
                sql_state: reply.sql_state,
                message: if reply.error_message.is_empty() {
                    "The sidecar rejected the refreshed access token".to_owned()
                } else {
                    reply.error_message
                },
                diagnostics: reply.diagnostics,
            },
            response::Body::Operation(operation) if operation.sql_state == STATE_TIMEOUT => {
                RefreshReply::Cancelled
            }
            _ => RefreshReply::Malformed,
        }
    }

    /// Run one data request, refreshing the OAuth2 access token and retrying
    /// once when the sidecar rejected it (ADR 0009 decision 6).
    ///
    /// `send` writes one envelope and reports the reply; `internal` marks the
    /// refresh and retry frames, which carry no statement id, so a
    /// statement-level cancel stays advisory while a connection cancel still
    /// targets them. The refresh and retry are ordinary in-flight requests on
    /// the connection.
    ///
    /// The body is cloned once, before the first send, only when a refresh
    /// retry is possible (`context.is_some() && supports_refresh`); every other
    /// request moves its body. The returned flag reports whether that clone
    /// happened.
    pub(crate) fn run<Send, Shutdown>(
        connection_id: u64,
        context: Option<&RefreshContext>,
        supports_refresh: bool,
        body: request::Body,
        mut send: Send,
        shutdown: Shutdown,
    ) -> (Result<response::Body, IpcError>, bool)
    where
        Send: FnMut(request::Body, bool) -> Result<response::Body, IpcError>,
        Shutdown: Fn(),
    {
        let retry_possible = context.is_some() && supports_refresh;
        // Keep the original for a retry only when one is possible; otherwise
        // the first send moves it. The original stays in an `Option` so the
        // retry path can move it after the first send borrowed it.
        let mut body = Some(body);
        let first_body = if retry_possible {
            body.as_ref().expect("the original body is present").clone()
        } else {
            body.take().expect("the original body is present")
        };
        let first = match send(first_body, false) {
            Ok(first) => first,
            Err(error) => return (Err(error), retry_possible),
        };
        let Some(context) = context else {
            return (Ok(first), retry_possible);
        };
        if !supports_refresh || !Self::is_refresh_trigger(&first) {
            return (Ok(first), retry_possible);
        }

        // The host-side acquisition window spans the token exchange and the
        // `refresh_auth` frame, so a DBC cancel that arrives anywhere before
        // the retry is observed. It needs no sidecar frame and no
        // `supports_cancel` bit; the original operation owns the `HY008`
        // record (F7; ADR 0009 decisions 6 and 11).
        let window = context.begin_host_work();

        let refreshed = match refresh_oauth2(context) {
            Ok(token) => token,
            Err(error) if error.sql_state == STATE_TIMEOUT => {
                return (
                    Ok(failure_body(
                        body.as_ref()
                            .expect("the retry path keeps the original body"),
                        Self::sql_state(RefreshFailure::AcquisitionTimeout, ""),
                        "Operation canceled",
                    )),
                    retry_possible,
                );
            }
            Err(error) => {
                return (
                    Ok(failure_body(
                        body.as_ref()
                            .expect("the retry path keeps the original body"),
                        Self::sql_state(RefreshFailure::AcquisitionFailure, ""),
                        &refresh_failure_message(&error),
                    )),
                    retry_possible,
                );
            }
        };
        // (b) The POST returned. Close the window atomically before the frame:
        // a cancel that already won suppresses the frame, and one signalled
        // after this close is advisory because the acquisition won the race.
        if context.close_host_work() {
            return (
                Ok(failure_body(
                    body.as_ref()
                        .expect("the retry path keeps the original body"),
                    Self::sql_state(RefreshFailure::Cancelled, ""),
                    "Operation canceled",
                )),
                retry_possible,
            );
        }
        // Reopen across the in-flight frame so a cancel that arrives while it
        // is on the wire is still observed at the final close; the frame
        // itself is targeted through the existing sidecar cancel path.
        drop(window);
        let window = context.begin_host_work();

        let refresh_body = request::Body::RefreshAuth(RefreshAuthRequest {
            connection_id,
            auth: Some(OAuth2Auth {
                access_token: refreshed.access_token.expose().clone(),
                token_type: refreshed.token_type,
                expires_at_unix_seconds: refreshed.expires_at_unix_seconds,
                scope: refreshed.scope,
                issuer: refreshed.issuer,
            }),
        });
        let reply = match send(refresh_body, true) {
            Ok(reply) => Self::classify_refresh_reply(reply),
            Err(IpcError::Cancelled) => {
                return (
                    Ok(failure_body(
                        body.as_ref()
                            .expect("the retry path keeps the original body"),
                        Self::sql_state(RefreshFailure::Cancelled, ""),
                        "Operation canceled",
                    )),
                    retry_possible,
                );
            }
            Err(error) => {
                // A missed deadline or transport failure kills the sidecar and
                // is reported as the connection state, not the operation's
                // timeout state.
                shutdown();
                return (
                    Ok(failure_body(
                        body.as_ref()
                            .expect("the retry path keeps the original body"),
                        Self::sql_state(RefreshFailure::Transport, ""),
                        &format!("Sidecar communication failed during refresh_auth: {error}"),
                    )),
                    retry_possible,
                );
            }
        };

        match reply {
            RefreshReply::Accepted => {
                // (c) After the frame: close the window atomically before the
                // retry. A cancel that already won suppresses the retry; one
                // signalled after this close is advisory.
                if context.close_host_work() {
                    return (
                        Ok(failure_body(
                            body.as_ref()
                                .expect("the retry path keeps the original body"),
                            Self::sql_state(RefreshFailure::Cancelled, ""),
                            "Operation canceled",
                        )),
                        retry_possible,
                    );
                }
                drop(window);
                // The retry moves the original body, so its operation shape is
                // captured first for a failure reply.
                let get_info = matches!(
                    body.as_ref()
                        .expect("the retry path keeps the original body"),
                    request::Body::GetInfo(_)
                );
                match send(
                    body.take().expect("the retry path keeps the original body"),
                    true,
                ) {
                    Ok(reply) => (Ok(reply), retry_possible),
                    Err(IpcError::Cancelled) => (
                        Ok(failure_body_for(
                            get_info,
                            Self::sql_state(RefreshFailure::Cancelled, ""),
                            "Operation canceled",
                        )),
                        retry_possible,
                    ),
                    Err(error) => {
                        shutdown();
                        (
                            Ok(failure_body_for(
                                get_info,
                                Self::sql_state(RefreshFailure::Transport, ""),
                                &format!(
                                    "Sidecar communication failed during the OAuth2 retry: {error}"
                                ),
                            )),
                            retry_possible,
                        )
                    }
                }
            }
            RefreshReply::Rejected {
                sql_state,
                message,
                diagnostics,
            } => (
                Ok(failure_body_with(
                    body.as_ref()
                        .expect("the retry path keeps the original body"),
                    Self::sql_state(RefreshFailure::Rejected, &sql_state),
                    &message,
                    diagnostics,
                )),
                retry_possible,
            ),
            RefreshReply::Malformed => (
                Ok(failure_body(
                    body.as_ref()
                        .expect("the retry path keeps the original body"),
                    Self::sql_state(RefreshFailure::Malformed, ""),
                    "The sidecar returned an unexpected response to refresh_auth",
                )),
                retry_possible,
            ),
            RefreshReply::Cancelled => (
                Ok(failure_body(
                    body.as_ref()
                        .expect("the retry path keeps the original body"),
                    Self::sql_state(RefreshFailure::Cancelled, ""),
                    "Operation canceled",
                )),
                retry_possible,
            ),
        }
    }
}

/// Build a failure reply in the original operation's shape, so the caller's
/// existing handler maps it unchanged.
fn failure_body(original: &request::Body, sql_state: &str, message: &str) -> response::Body {
    failure_body_for(
        matches!(original, request::Body::GetInfo(_)),
        sql_state,
        message,
    )
}

/// [`failure_body`] for a caller that already moved the original body and only
/// knows whether it was a `get_info` request.
fn failure_body_for(get_info: bool, sql_state: &str, message: &str) -> response::Body {
    failure_body_with_for(get_info, sql_state, message, Vec::new())
}

/// [`failure_body`] carrying the reply's multi-record diagnostics.
fn failure_body_with(
    original: &request::Body,
    sql_state: &str,
    message: &str,
    diagnostics: Vec<Diagnostic>,
) -> response::Body {
    failure_body_with_for(
        matches!(original, request::Body::GetInfo(_)),
        sql_state,
        message,
        diagnostics,
    )
}

fn failure_body_with_for(
    get_info: bool,
    sql_state: &str,
    message: &str,
    diagnostics: Vec<Diagnostic>,
) -> response::Body {
    if get_info {
        response::Body::GetInfo(GetInfoResponse {
            success: false,
            sql_state: sql_state.to_owned(),
            error_message: message.to_owned(),
            value: None,
            diagnostics,
        })
    } else {
        response::Body::Operation(OperationResponse {
            success: false,
            sql_state: sql_state.to_owned(),
            error_message: message.to_owned(),
            diagnostics,
            ..Default::default()
        })
    }
}

/// The category-only diagnostic a failed acquisition posts; never a token or
/// raw body.
fn refresh_failure_message(error: &AuthError) -> String {
    format!("The OAuth2 access token refresh failed: {}", error.message)
}

/// Acquire a replacement access token for a rejected one (ADR 0009 decision
/// 6).
///
/// Non-interactive only: it reuses another connection's fresher token under
/// the same cache partition, or runs the refresh grant with a cached or
/// fallback refresh token. It never starts an authorization-code, device-code,
/// or client-credentials flow. An `invalid_grant` evicts the cache entry.
pub(crate) fn refresh_oauth2(context: &RefreshContext) -> Result<RefreshedToken, AuthError> {
    // A cancel that won before the token POST prevents the exchange entirely:
    // the original operation owns `HY008` and nothing goes on the wire (F7).
    if context.host_work_cancelled() {
        return Err(AuthError::timeout(
            "the OAuth2 access token refresh was canceled",
        ));
    }
    let now = unix_now();
    let rejected = context.rejected();
    let fallback = context.fallback_refresh();
    let transport = crate::oauth::http::transport(&context.config.http_policy);
    let refresh = |refresh_token: &str| -> Result<token::AccessToken, AuthError> {
        // Re-check just before the POST: the cache may have done other work
        // first, and a cancel during that work must still win.
        if context.host_work_cancelled() {
            return Err(AuthError::timeout(
                "the OAuth2 access token refresh was canceled",
            ));
        }
        let Some(endpoint) = context.token_endpoint.as_deref() else {
            return Err(AuthError::authorization(
                "the OAuth2 access token was rejected and no token endpoint is available to refresh it",
            ));
        };
        let mut request = token::refresh_request(&context.config, endpoint, refresh_token)?;
        // The POST observes the same window, so a cancel aborts the blocking
        // request instead of waiting for the one whole-exchange deadline.
        let result = token::exchange(
            &*transport,
            &mut request,
            context.config.http_timeout,
            &context.config.token_response_fields,
            Some(context.cancel_signal()),
        );
        // A cancel that arrives while the POST was outstanding is observed
        // before any further work; it never leaks into a refresh frame.
        if context.host_work_cancelled() {
            return Err(AuthError::timeout(
                "the OAuth2 access token refresh was canceled",
            ));
        }
        result
    };

    let entry = match context.cache_key {
        Some(key) => TokenCache::global().refresh_rejected(
            &key,
            now,
            rejected.expose(),
            fallback.as_ref().map(|token| token.expose().as_str()),
            refresh,
        )?,
        None => {
            let Some(refresh_token) = fallback.as_ref() else {
                return Err(AuthError::authorization(
                    "the OAuth2 access token was rejected and no refresh token is available",
                ));
            };
            let refresh_token = refresh_token.expose();
            let token = refresh(refresh_token)?;
            return Ok(finish_refresh(context, token, now, refresh_token));
        }
    };

    let refreshed = RefreshedToken {
        access_token: entry.access_token.clone(),
        token_type: entry.token_type.clone(),
        expires_at_unix_seconds: entry.expires_at as i64,
        scope: if entry.scope.is_empty() {
            context.config.scope.clone().unwrap_or_default()
        } else {
            entry.scope.clone()
        },
        issuer: context.issuer.clone(),
    };
    context.replace(refreshed.access_token.clone(), entry.refresh_token.clone());
    Ok(refreshed)
}

fn finish_refresh(
    context: &RefreshContext,
    token: token::AccessToken,
    now: u64,
    used_refresh: &str,
) -> RefreshedToken {
    let expires_at = token
        .expires_in
        .map(|value| match token.expiry_mode {
            ExpiryMode::RelativeSeconds => now.saturating_add(value),
            ExpiryMode::AbsoluteUnixSeconds => value,
        })
        .unwrap_or(0);
    let scope = token
        .scope
        .clone()
        .unwrap_or_else(|| context.config.scope.clone().unwrap_or_default());
    let rotated = token
        .refresh_token
        .clone()
        .or_else(|| Some(Secret::new(used_refresh.to_owned())));
    let refreshed = RefreshedToken {
        access_token: token.access_token.clone(),
        token_type: token.token_type.clone(),
        expires_at_unix_seconds: expires_at as i64,
        scope,
        issuer: context.issuer.clone(),
    };
    context.replace(refreshed.access_token.clone(), rotated);
    refreshed
}

/// Build the OAuth2 configuration from the sidecar provider and the host-side
/// keys, then acquire one access token.
///
/// The sidecar is the only source of provider and client configuration; the
/// host-side keys are `OAuth2ClientSecret`, `OAuth2AccessToken`,
/// `OAuth2RefreshToken`, `OAuth2Proxy`, and `UID`. The returned material is
/// validated before it can be placed on the wire.
pub(crate) fn oauth2_material(
    explicit: &ConnectionString,
    provider: &OAuth2Provider,
    allow_interactive: bool,
    cancel: Option<&ConnectCancel>,
) -> Result<(AuthMaterial, Option<CacheKey>, RefreshContext), AuthError> {
    let config = OAuth2Config::from_provider(provider, explicit)?;
    let uid = explicit.get("UID").filter(|uid| !uid.is_empty());

    let transport = crate::oauth::http::transport(&config.http_policy);
    let launcher = crate::oauth::browser::browser_launcher();
    let consent: Box<dyn InteractiveConsent> =
        Box::new(crate::oauth::interactive::LoopbackConsent::new(
            config.redirect_uri.clone(),
            config.interactive_timeout,
            &*launcher,
            cancel,
        ));
    let presenter = device::device_code_presenter();
    let clock = device::device_code_clock();
    let seams = DeviceFlowSeams {
        presenter: &*presenter,
        clock: clock.as_deref(),
        browser: &*launcher,
    };
    let acquisition = acquire_oauth2(
        &config,
        &*transport,
        TokenCache::global(),
        unix_now(),
        uid,
        allow_interactive,
        AcquisitionSeams {
            interactive: Some(&*consent),
            device: Some(seams),
            cancel,
        },
    )?;
    let TokenAcquisition {
        auth,
        cache_key,
        config,
        token_endpoint,
        refresh_token,
    } = acquisition;
    let (access_token, issuer) = match &auth {
        ResolvedAuth::OAuth2 {
            access_token,
            issuer,
            ..
        } => (access_token.clone(), issuer.clone()),
        _ => unreachable!("acquire_oauth2 always returns OAuth2 material"),
    };
    let context = RefreshContext::new(
        config,
        token_endpoint,
        cache_key,
        access_token,
        refresh_token,
        issuer,
    );
    let material = auth.into_material();
    validate_material(&material)?;
    Ok((material, cache_key, context))
}

/// A deterministic Unix-seconds clock for the token cache (test seam).
///
/// The 60-second reuse margin, expiry, refresh-token rotation, and the
/// protected store's 30-day cap all use this clock, so no test sleeps.
pub struct ScriptedTokenClock {
    now: Mutex<u64>,
}

impl ScriptedTokenClock {
    pub fn new(now: u64) -> Self {
        Self {
            now: Mutex::new(now),
        }
    }

    /// Set the current Unix seconds.
    pub fn set(&self, now: u64) {
        *self
            .now
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = now;
    }

    /// Advance the current Unix seconds.
    pub fn advance(&self, seconds: u64) {
        let mut now = self
            .now
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        *now = now.saturating_add(seconds);
    }

    pub fn now(&self) -> u64 {
        *self
            .now
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

/// Test seam: the clock the token cache uses instead of the system clock.
static SCRIPTED_TOKEN_CLOCK: Mutex<Option<Arc<ScriptedTokenClock>>> = Mutex::new(None);

/// Install a scripted token clock and return a handle the caller keeps to
/// advance it.
pub fn install_scripted_token_clock(now: u64) -> Arc<ScriptedTokenClock> {
    let clock = Arc::new(ScriptedTokenClock::new(now));
    *SCRIPTED_TOKEN_CLOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(Arc::clone(&clock));
    clock
}

/// Remove and return the installed scripted token clock, if any.
pub fn take_scripted_token_clock() -> Option<Arc<ScriptedTokenClock>> {
    SCRIPTED_TOKEN_CLOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .take()
}

/// Test seam: clear the process-global in-memory token cache tier so the next
/// acquisition goes through the protected store.
pub fn clear_token_cache() {
    crate::oauth::cache::TokenCache::global().clear();
}

fn unix_now() -> u64 {
    if let Some(clock) = SCRIPTED_TOKEN_CLOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .as_ref()
    {
        return clock.now();
    }
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use flex_odbc_proto::{
        ApiKeyAuth, OAuth2Auth, OAuth2ClientAuth, OAuth2Flow, OAuth2TokenResponseFields,
    };
    use std::sync::Mutex;
    use std::time::Duration;

    use crate::oauth::ConsentGrant;
    use crate::oauth::config::{ClientAuth, Flow, OAuth2Config, TokenResponseFields};
    use crate::oauth::http::{FormRequest, HttpError, HttpResponse};
    use crate::oauth::pkce::CodeVerifier;

    fn cs(text: &str) -> ConnectionString {
        ConnectionString::parse(text).expect("connection string")
    }

    // The oneof arm name, never its value: `Kind` carries credential arms, so
    // formatting it with `Debug` would print a secret (`rust/cleartext-logging`).
    fn kind_name(kind: &auth_material::Kind) -> &'static str {
        match kind {
            auth_material::Kind::Anonymous(_) => "anonymous",
            auth_material::Kind::Integrated(_) => "integrated",
            auth_material::Kind::Certificate(_) => "certificate",
            auth_material::Kind::Basic(_) => "basic",
            auth_material::Kind::UidOnly(_) => "uid_only",
            auth_material::Kind::Bearer(_) => "bearer",
            auth_material::Kind::ApiKey(_) => "api_key",
            auth_material::Kind::Oauth2(_) => "oauth2",
        }
    }

    fn material_kind(material: &AuthMaterial) -> &'static str {
        kind_name(material.kind.as_ref().expect("kind"))
    }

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
    fn ignored_pwd_stays_in_the_forwarded_connection_string_and_is_not_used() {
        let text = format!("CertificateThumbprint={THUMBPRINT};PWD=ignored-pwd-sentinel");
        let connection = cs(&text);
        assert_eq!(infer_family(&connection), Ok(Family::Certificate));
        let material =
            build_validated_material(Family::Certificate, &connection).expect("certificate");
        assert_eq!(material_kind(&material), "certificate");
        assert!(!format!("{material:?}").contains("ignored-pwd-sentinel"));
        // The raw string is forwarded unchanged; the host never rewrites it.
        assert!(text.contains("PWD=ignored-pwd-sentinel"));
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
        let echo = echo_connection_string(&format!(
            "CertificateFile={CERT_FILE};CertificatePassword=sentinel;"
        ));
        assert!(echo.contains("CertificatePassword=***"), "{echo}");
        assert!(!echo.contains("sentinel"), "{echo}");
    }

    #[test]
    fn certificate_password_echo_is_substituted_and_kept_only_when_supplied() {
        let supplied = echo_connection_string(&format!(
            "CertificateFile={CERT_FILE};CertificatePassword=pass-sentinel"
        ));
        assert!(supplied.contains("CertificatePassword=***"), "{supplied}");
        assert!(!supplied.contains("pass-sentinel"), "{supplied}");
        assert!(supplied.contains(CERT_FILE), "{supplied}");

        let absent = echo_connection_string(&format!("CertificateFile={CERT_FILE}"));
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
        let echo = echo_connection_string(&text);
        assert_eq!(
            echo, text,
            "the echo is byte-identical with no supplied secret"
        );
        assert!(echo.contains("PWD=pwd-sentinel"));
        // The connection string is forwarded verbatim; the certificate keys do
        // not rewrite it.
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
                    ..Default::default()
                })),
            },
            AuthMaterial {
                kind: Some(auth_material::Kind::Oauth2(OAuth2Auth {
                    access_token: "t".to_owned(),
                    token_type: String::new(),
                    ..Default::default()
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
                    ..Default::default()
                })),
            };
            let error = validate_material(&material).expect_err("non-Bearer type");
            assert_eq!(error.sql_state, "HY000", "{token_type}");
        }

        let material = AuthMaterial {
            kind: Some(auth_material::Kind::Oauth2(OAuth2Auth {
                access_token: "t".to_owned(),
                token_type: "bEaReR".to_owned(),
                ..Default::default()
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
            AcquisitionSeams {
                interactive: None,
                device: None,
                cancel: None,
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
    fn sidecar_with_neither_bit_keeps_the_legacy_path() {
        let capabilities = AuthCapabilities::default();
        assert!(!capabilities.sends_connect_auth());
        assert!(!capabilities.sends_auth_config());
        assert!(Family::Integrated.requires_auth_material());
        assert!(Family::Bearer.requires_auth_material());
        assert!(Family::ApiKey.requires_auth_material());
        assert!(Family::OAuth2.requires_auth_material());
        assert!(!Family::Basic.requires_auth_material());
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
        let endpoints = resolve_endpoints(&config, &PanicTransport).expect("no discovery");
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
        let endpoints = resolve_endpoints(&config, &PanicTransport).expect("no discovery");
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
        let endpoints = resolve_endpoints(&config, &PanicTransport).expect("no discovery");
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
        let endpoints = resolve_endpoints(&config, &transport).expect("discovery");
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
            let error = oauth2_material(&explicit, &provider, false, None)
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
        let endpoints = resolve_endpoints(&config, &PanicTransport).expect("no discovery");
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
        let request = auth_config_request(7, "DSN=mock;UID=u;PWD=p");
        assert_eq!(request.connection_id, 7);
        assert_eq!(request.connection_string, "DSN=mock;UID=u;PWD=p");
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

    #[test]
    fn wire_connection_string_drops_always_secret_keys() {
        assert_eq!(wire_connection_string("OAuth2ClientSecret=s", true), "");
        assert_eq!(wire_connection_string("OAuth2RefreshToken=s", true), "");
        assert_eq!(wire_connection_string("OAuth2AccessToken=s", true), "");
        assert_eq!(wire_connection_string("CertificatePassword=s", true), "");
        assert_eq!(wire_connection_string("OAuth2ClientSecret=s", false), "");
        assert_eq!(
            wire_connection_string("OAuth2AccessToken={a;b};DSN=d", true),
            "DSN=d"
        );
    }

    #[test]
    fn wire_connection_string_drops_conditional_keys_only_when_structured() {
        for key in ["PWD", "ApiKey", "AccessToken"] {
            let text = format!("{key}=s");
            assert_eq!(wire_connection_string(&text, true), "", "{text}");
            assert_eq!(wire_connection_string(&text, false), text);
        }
    }

    #[test]
    fn wire_connection_string_key_match_is_ascii_case_insensitive() {
        assert_eq!(wire_connection_string("pWd=s;Pwd=s;PWD=s", true), "");
        assert_eq!(wire_connection_string("oAuTh2ClIeNtSeCrEt=s", true), "");
    }

    #[test]
    fn wire_connection_string_preserves_order_and_separators() {
        assert_eq!(
            wire_connection_string("DRIVER=x;PWD=s;UID=u", true),
            "DRIVER=x;UID=u"
        );
        assert_eq!(wire_connection_string("PWD=s;UID=u", true), "UID=u");
        assert_eq!(wire_connection_string("UID=u;PWD=s", true), "UID=u;");
        assert_eq!(wire_connection_string(" PWD = s ;UID=u", true), "UID=u");
        assert_eq!(
            wire_connection_string("DSN=d;Database=app;UID=u", true),
            "DSN=d;Database=app;UID=u"
        );
        assert_eq!(
            wire_connection_string("bare text;UID=u", true),
            "bare text;UID=u"
        );
    }

    #[test]
    fn wire_connection_string_preserves_brace_quoted_segments() {
        assert_eq!(wire_connection_string("PWD={a;b};UID=u", true), "UID=u");
        assert_eq!(wire_connection_string("PWD={a}}b};UID=u", true), "UID=u");
        assert_eq!(
            wire_connection_string("OAuth2AccessToken={a;b};DSN=d", true),
            "DSN=d"
        );
    }

    #[test]
    fn wire_connection_string_empty_and_no_match() {
        assert_eq!(wire_connection_string("", true), "");
        assert_eq!(
            wire_connection_string("bare text;UID=u", true),
            "bare text;UID=u"
        );
    }

    #[test]
    fn wire_connection_string_duplicate_key_drops_every_occurrence() {
        assert_eq!(wire_connection_string("PWD=s;PWD=t", true), "");
    }

    #[test]
    fn trusted_connection_and_integrated_security_may_appear_in_a_trace() {
        let completed = "DSN=mock;Trusted_Connection=yes;Integrated Security=sspi;UID=u;PWD=p;";
        let echo = echo_connection_string(completed);
        assert_eq!(echo, completed);
        assert!(echo.contains("Trusted_Connection=yes"));
        assert!(echo.contains("Integrated Security=sspi"));
    }

    #[test]
    fn certificate_password_stays_in_the_redaction_list() {
        let completed =
            "DSN=mock;CertificateFile=client.pfx;CertificatePassword=certificate-sentinel;";
        let echo = echo_connection_string(completed);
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
        let echo = echo_connection_string(completed);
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
        let echo = echo_connection_string(completed);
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
        assert_eq!(
            echo_connection_string("oAuth2accesstoken=x;"),
            "oAuth2accesstoken=***;"
        );

        // A brace-quoted secret may contain `;` and the doubled-brace `}}`
        // escape; the whole braced value is redacted, braces included, so no
        // part of it leaks and the echo stays parseable.
        assert_eq!(
            echo_connection_string("DSN=mock;OAuth2ClientSecret={abc;def}"),
            "DSN=mock;OAuth2ClientSecret=***"
        );
        assert_eq!(
            echo_connection_string("DSN=mock;OAuth2AccessToken={a}}b};UID=u"),
            "DSN=mock;OAuth2AccessToken=***;UID=u"
        );
        assert_eq!(
            echo_connection_string("OAuth2RefreshToken=  {r;r}  ;DSN=mock"),
            "OAuth2RefreshToken=***;DSN=mock"
        );
        // A braced non-secret value is echoed verbatim, separators included.
        assert_eq!(
            echo_connection_string("PWD={p;w=d}}x};DSN=mock"),
            "PWD={p;w=d}}x};DSN=mock"
        );
    }

    #[test]
    fn pwd_echo_is_unchanged() {
        // PWD is not one of the redacted OAuth2 keys.
        assert_eq!(
            echo_connection_string("DSN=mock;UID=u;PWD=pwd-sentinel;"),
            "DSN=mock;UID=u;PWD=pwd-sentinel;"
        );
        let echo =
            echo_connection_string("DSN=mock;UID=u;PWD=pwd-sentinel;OAuth2ClientSecret=client");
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
        let echo = echo_connection_string(completed);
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
            echo_connection_string("DSN=mock;PWD={p;w=d}}x};UID=u;SAVEFILE=x.dsn"),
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
        let echo = echo_connection_string(completed);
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
            assert_eq!(echo_connection_string(completed), expected);
        }

        // A `SetupSchema` path that does not exist.
        {
            let key = TestDriverKey::new();
            key.set(
                crate::config::REGISTRY_SETUP_SCHEMA,
                &dir.path().join("missing.json").display().to_string(),
            );
            assert_eq!(echo_connection_string(completed), expected);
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
            assert_eq!(echo_connection_string(completed), expected);
        }
    }

    #[test]
    fn without_savefile_the_echo_keeps_pwd_and_redacts_oauth2_secrets() {
        // No registry read runs without SAVEFILE, so no test key is needed.
        let completed = "DSN=mock;UID=u;PWD=pwd-sentinel;AccessToken=bearer-sentinel;\
             ApiKey=api-sentinel;OAuth2AccessToken=access-sentinel;\
             OAuth2RefreshToken=refresh-sentinel;OAuth2ClientSecret=client-sentinel;\
             CertificatePassword=cert-sentinel;";
        let echo = echo_connection_string(completed);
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
        let echo = echo_connection_string(completed);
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

    #[test]
    fn oauth2_secrets_never_appear_in_diagnostics_trace_debug_or_recorded_http_bodies() {
        const ACCESS: &str = "access-sentinel";
        const REFRESH: &str = "refresh-sentinel";
        const CLIENT: &str = "client-secret-sentinel";
        let secrets = [ACCESS, REFRESH, CLIENT];

        // The parsed configuration's `Debug` keeps every secret behind
        // `Secret(***)`.
        let provider = OAuth2Provider {
            default_flow: OAuth2Flow::Oauth2FlowClientCredentials as i32,
            default_client_id: "c".to_owned(),
            token_endpoint: "https://token.example/token".to_owned(),
            ..Default::default()
        };
        let config = OAuth2Config::from_provider(
            &provider,
            &cs(&format!(
                "OAuth2ClientSecret={CLIENT};OAuth2AccessToken={ACCESS};OAuth2RefreshToken={REFRESH}"
            )),
        )
        .expect("configuration");
        let rendered = format!("{config:?}");
        for secret in secrets {
            assert!(
                !rendered.contains(secret),
                "Debug leaked {secret}: {rendered}"
            );
        }

        // A host configuration diagnostic names the key, never a value.
        let error = OAuth2Config::from_provider(
            &OAuth2Provider {
                discovery_url: "http://issuer/config".to_owned(),
                ..Default::default()
            },
            &cs(&format!(
                "OAuth2AccessToken={ACCESS};OAuth2RefreshToken={REFRESH};OAuth2ClientSecret={CLIENT}"
            )),
        )
        .expect_err("non-https discovery URL");
        assert_eq!(error.sql_state, "IM001");
        for secret in secrets {
            assert!(!error.message.contains(secret), "{}", error.message);
        }

        // A recorded token request stores a secret field's name, never its
        // value, so no recorded body carries a supplied secret.
        let config = OAuth2Config::from_provider(
            &OAuth2Provider {
                token_endpoint: "https://token.example/token".to_owned(),
                default_client_id: "c".to_owned(),
                client_auth: OAuth2ClientAuth::Oauth2ClientAuthPost as i32,
                ..Default::default()
            },
            &cs(&format!(
                "OAuth2RefreshToken={REFRESH};OAuth2ClientSecret={CLIENT}"
            )),
        )
        .expect("refresh configuration");
        let transport = crate::oauth::http::ScriptedTransport::new();
        acquire_oauth2(
            &config,
            &transport,
            &TokenCache::new(),
            0,
            None,
            false,
            AcquisitionSeams {
                interactive: None,
                device: None,
                cancel: None,
            },
        )
        .expect("refresh token acquired");
        let recorded = format!("{:?}", transport.requests());
        for secret in [REFRESH, CLIENT, ACCESS] {
            assert!(
                !recorded.contains(secret),
                "a recorded request leaked {secret}: {recorded}"
            );
        }
    }

    struct CapturingTransport {
        response: HttpResponse,
        request: Mutex<Option<FormRequest>>,
    }

    impl CapturingTransport {
        fn token_response() -> Self {
            Self {
                response: HttpResponse {
                    status: 200,
                    headers: Vec::new(),
                    body: br#"{"access_token":"access","token_type":"Bearer"}"#.to_vec(),
                },
                request: Mutex::new(None),
            }
        }

        fn sent(&self) -> FormRequest {
            self.request
                .lock()
                .expect("request")
                .clone()
                .expect("a token request was sent")
        }
    }

    impl HttpTransport for CapturingTransport {
        fn get_json(&self, _: &str, _: Duration) -> Result<HttpResponse, HttpError> {
            panic!("an authorization-code exchange must not GET");
        }

        fn post_form(
            &self,
            request: &mut FormRequest,
            _: Duration,
        ) -> Result<HttpResponse, HttpError> {
            *self.request.lock().expect("request") = Some(FormRequest {
                url: request.url.clone(),
                fields: request.fields.clone(),
                basic_authorization: request.basic_authorization.clone(),
            });
            Ok(self.response.clone())
        }
    }

    struct FakeConsent {
        code: String,
        redirect_uri: String,
        observed: Mutex<Option<(String, String, String)>>,
    }

    impl FakeConsent {
        fn new(code: &str, redirect_uri: &str) -> Self {
            Self {
                code: code.to_owned(),
                redirect_uri: redirect_uri.to_owned(),
                observed: Mutex::new(None),
            }
        }
    }

    impl InteractiveConsent for FakeConsent {
        fn authorize(
            &self,
            authorization_url: &str,
            state: &str,
            verifier: &CodeVerifier,
        ) -> Result<ConsentGrant, AuthError> {
            *self.observed.lock().expect("observed") = Some((
                authorization_url.to_owned(),
                state.to_owned(),
                verifier.expose().to_owned(),
            ));
            Ok(ConsentGrant {
                code: self.code.clone(),
                redirect_uri: self.redirect_uri.clone(),
            })
        }
    }

    fn authorization_config(redirect_uri: &str) -> OAuth2Config {
        OAuth2Config {
            flow: Flow::AuthorizationCode,
            client_id: Some("client".to_owned()),
            client_secret: None,
            client_auth: ClientAuth::Basic,
            issuer: None,
            discovery_url: None,
            authorization_endpoint: Some("https://issuer.example/authorize".to_owned()),
            token_endpoint: Some("https://issuer.example/token".to_owned()),
            device_authorization_endpoint: None,
            scope: None,
            redirect_uri: redirect_uri.to_owned(),
            access_token: None,
            refresh_token: None,
            http_timeout: Duration::from_secs(5),
            interactive_timeout: Duration::from_secs(5),
            http_policy: HttpPolicy::default(),
            token_response_fields: TokenResponseFields::default(),
        }
    }

    struct DiscoveryTransport {
        body: &'static [u8],
        requests: Mutex<Vec<String>>,
    }

    impl DiscoveryTransport {
        fn new(body: &'static [u8]) -> Self {
            Self {
                body,
                requests: Mutex::new(Vec::new()),
            }
        }

        fn requests(&self) -> Vec<String> {
            self.requests.lock().expect("requests").clone()
        }
    }

    /// Fails the test if endpoint resolution attempts any request.
    struct PanicTransport;

    impl HttpTransport for PanicTransport {
        fn get_json(&self, _: &str, _: Duration) -> Result<HttpResponse, HttpError> {
            panic!("complete endpoints must not run discovery")
        }

        fn post_form(&self, _: &mut FormRequest, _: Duration) -> Result<HttpResponse, HttpError> {
            panic!("endpoint resolution must not POST")
        }
    }

    impl HttpTransport for DiscoveryTransport {
        fn get_json(&self, url: &str, _: Duration) -> Result<HttpResponse, HttpError> {
            self.requests.lock().expect("requests").push(url.to_owned());
            Ok(HttpResponse {
                status: 200,
                headers: Vec::new(),
                body: self.body.to_vec(),
            })
        }

        fn post_form(&self, _: &mut FormRequest, _: Duration) -> Result<HttpResponse, HttpError> {
            panic!("endpoint resolution must not POST");
        }
    }

    #[test]
    fn authorization_code_discovery_without_an_authorization_endpoint_is_hy000() {
        let config = OAuth2Config {
            flow: Flow::AuthorizationCode,
            client_id: Some("client".to_owned()),
            client_secret: None,
            client_auth: ClientAuth::Basic,
            issuer: Some("https://issuer-no-authz.example".to_owned()),
            discovery_url: None,
            authorization_endpoint: None,
            token_endpoint: None,
            device_authorization_endpoint: None,
            scope: None,
            redirect_uri: "http://127.0.0.1:0/callback".to_owned(),
            access_token: None,
            refresh_token: None,
            http_timeout: Duration::from_secs(5),
            interactive_timeout: Duration::from_secs(5),
            http_policy: HttpPolicy::default(),
            token_response_fields: TokenResponseFields::default(),
        };
        let transport = DiscoveryTransport::new(
            br#"{"issuer":"https://issuer-no-authz.example","token_endpoint":"https://issuer-no-authz.example/token"}"#,
        );
        let error = resolve_endpoints(&config, &transport)
            .expect_err("discovery has no authorization endpoint");
        assert_eq!(error.sql_state, "HY000");
        assert!(
            error.message.contains("authorization_endpoint"),
            "{}",
            error.message
        );
    }

    #[test]
    fn authorization_code_exchange_uses_the_consent_redirect_uri() {
        let configured_redirect = "http://127.0.0.1:0/callback";
        let bound_redirect = "http://127.0.0.1:45123/callback";
        let config = authorization_config(configured_redirect);
        let transport = CapturingTransport::token_response();
        let consent = FakeConsent::new("grant-code", bound_redirect);

        let resolved = acquire_oauth2(
            &config,
            &transport,
            &TokenCache::new(),
            0,
            None,
            true,
            AcquisitionSeams {
                interactive: Some(&consent),
                device: None,
                cancel: None,
            },
        )
        .expect("token acquired");

        match resolved.auth {
            ResolvedAuth::OAuth2 { access_token, .. } => {
                assert_eq!(access_token.expose().as_str(), "access");
            }
            other => panic!("expected OAuth2, got {other:?}"),
        }

        let (authorization_url, state, verifier) = consent
            .observed
            .lock()
            .expect("observed")
            .clone()
            .expect("consent observed");
        assert!(
            authorization_url.contains("redirect_uri=http%3A%2F%2F127.0.0.1%3A0%2Fcallback"),
            "{authorization_url}"
        );
        assert!(!state.is_empty());

        let sent = transport.sent();
        let field = |name: &str| {
            sent.fields
                .iter()
                .find(|(field, _)| field == name)
                .map(|(_, value)| value.as_str())
        };
        assert_eq!(field("grant_type"), Some("authorization_code"));
        assert_eq!(field("code"), Some("grant-code"));
        assert_eq!(field("redirect_uri"), Some(bound_redirect));
        assert_eq!(field("code_verifier"), Some(verifier.as_str()));
        assert_eq!(field("client_id"), Some("client"));
    }

    // ---- F7: the host-side acquisition cancellation window ----

    fn refresh_window_context(unique: &str, timeout_ms: u64) -> RefreshContext {
        let text =
            format!("OAuth2AccessToken=rejected-{unique};OAuth2RefreshToken=refresh-{unique}");
        let provider = OAuth2Provider {
            default_client_id: format!("client-{unique}"),
            token_endpoint: format!("https://token-{unique}.invalid/token"),
            http_timeout_ms: timeout_ms,
            ..Default::default()
        };
        let config = OAuth2Config::from_provider(
            &provider,
            &ConnectionString::parse(&text).expect("connection string"),
        )
        .expect("config");
        RefreshContext::new(
            config,
            Some(format!("https://token-{unique}.invalid/token")),
            None,
            Secret::new(format!("rejected-{unique}")),
            Some(Secret::new(format!("refresh-{unique}"))),
            String::new(),
        )
    }

    struct ScriptedGuard;

    impl Drop for ScriptedGuard {
        fn drop(&mut self) {
            let _ = take_scripted_transport();
        }
    }

    #[test]
    fn the_host_side_acquisition_carries_the_connection_cancel_window() {
        let _ = take_scripted_transport();
        let _guard = ScriptedGuard;
        let transport =
            install_scripted_transport(ScriptedTransport::new().token(TokenMode::Stalled));
        let context = refresh_window_context("window", 5000);
        let window = context.begin_host_work();

        let started = std::time::Instant::now();
        let result = std::thread::scope(|scope| {
            let exchange = scope.spawn(|| refresh_oauth2(&context));
            // Wait until the stalled POST is on the wire, then signal the same
            // window a DBC cancel signals.
            let deadline = std::time::Instant::now() + Duration::from_secs(2);
            while transport.token_requests().is_empty() {
                assert!(
                    std::time::Instant::now() < deadline,
                    "the stalled token POST never reached the transport"
                );
                std::thread::sleep(Duration::from_millis(5));
            }
            assert!(
                context.signal_host_work(),
                "the acquisition window is open before the POST"
            );
            exchange.join().expect("the exchange thread finishes")
        });
        let error = result.err().expect("a signaled window aborts the exchange");
        assert_eq!(error.sql_state, "HY008");
        assert!(
            started.elapsed() < Duration::from_secs(2),
            "the window aborts the POST without waiting for the 5 s deadline"
        );
        assert_eq!(
            transport.token_requests().len(),
            1,
            "the POST was attempted"
        );
        assert_eq!(
            transport.token_requests()[0].timeout,
            Duration::from_secs(5),
            "the exchange carries the one configured whole-exchange deadline"
        );
        drop(window);
    }

    #[test]
    fn cancel_before_the_token_post_skips_the_exchange_and_returns_hy008() {
        let _ = take_scripted_transport();
        let _guard = ScriptedGuard;
        let transport = install_scripted_transport(ScriptedTransport::new());
        let context = refresh_window_context("before", 5000);
        let window = context.begin_host_work();
        assert!(context.signal_host_work(), "the window is open");

        let error = refresh_oauth2(&context)
            .err()
            .expect("a cancel before the POST skips the exchange");
        assert_eq!(error.sql_state, "HY008");
        assert!(
            transport.token_requests().is_empty(),
            "no token POST is written"
        );
        drop(window);
    }

    #[test]
    fn retry_policy_maps_refresh_failures_to_sqlstates() {
        use RefreshFailure::{
            AcquisitionFailure, AcquisitionTimeout, Cancelled, Malformed, Rejected, Transport,
        };

        assert_eq!(
            RetryPolicy::sql_state(AcquisitionTimeout, ""),
            "HY008",
            "a missed acquisition window is the cancel state"
        );
        assert_eq!(
            RetryPolicy::sql_state(AcquisitionFailure, ""),
            "28000",
            "a failed acquisition keeps the authorization state"
        );
        assert_eq!(
            RetryPolicy::sql_state(Rejected, ""),
            "HY000",
            "an empty server state defaults to the general error"
        );
        assert_eq!(
            RetryPolicy::sql_state(Rejected, "08003"),
            "08003",
            "a non-empty server state is surfaced verbatim"
        );
        assert_eq!(
            RetryPolicy::sql_state(Malformed, ""),
            "HY000",
            "a malformed refresh reply is a general error"
        );
        assert_eq!(
            RetryPolicy::sql_state(Transport, ""),
            "08S01",
            "a transport failure on the refresh or retry keeps the connection state"
        );
        assert_eq!(
            RetryPolicy::sql_state(Cancelled, ""),
            "HY008",
            "a cancel that wins the retry is the cancel state"
        );
    }
}
