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
    BasicAuth, BearerAuth, IntegratedAuth, OAuth2Auth, OAuth2Provider, OAuth2TokenResponseFields,
    UidOnlyAuth, auth_material,
};

use crate::oauth::browser::BrowserLauncher;
use crate::oauth::cache::{CacheKey, TokenCache};
use crate::oauth::config::{ExpiryMode, Flow, OAuth2Config, TokenResponseFields};
use crate::oauth::device::{DeviceCodeClock, DeviceCodePresenter};
use crate::oauth::http::{ExchangeCancel, HttpTransport};
use crate::oauth::pkce::{self, CodeVerifier};
use crate::oauth::{ConnectCancel, InteractiveConsent, device, discovery, token};
use crate::secret::Secret;
use crate::setup_engine::dsn::{ConnectionString, quote_value};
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
pub use crate::oauth::scheme::{
    CustomSchemeLaunchRecord, ScriptedCustomSchemeLauncher, custom_scheme_pipe_name,
    install_scripted_custom_scheme_launcher, take_scripted_custom_scheme_launcher,
};

/// A host auth configuration defect (ADR 0009 decision 8).
pub const STATE_CONFIG: &str = "IM001";
/// A malformed auth-config reply or auth material (ADR 0009 decision 8).
pub const STATE_PROTOCOL: &str = "HY000";
/// A data-source connection-establishment failure (ADR 0009 decision 8).
pub const STATE_CONNECTION: &str = "08001";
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
            Self::Integrated | Self::OAuth2 | Self::ApiKey | Self::Bearer
        )
    }

    pub fn method(self) -> AuthMethod {
        match self {
            Self::Integrated => AuthMethod::Integrated,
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
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct AuthCapabilities {
    pub supports_auth_material: bool,
    pub supports_auth_config: bool,
    pub supports_integrated_auth: bool,
}

impl AuthCapabilities {
    /// The full structured path: `auth_config`, then `auth`.
    pub fn sends_auth_config(self) -> bool {
        self.supports_auth_material && self.supports_auth_config
    }

    /// `ConnectRequest.auth` is gated by the material bit alone.
    pub fn sends_connect_auth(self) -> bool {
        self.supports_auth_material
    }

    /// `IntegratedAuth` needs both the material bit and the integrated bit; a
    /// bit set without the material bit is ignored (ADR 0011 decision 4).
    pub fn sends_integrated_auth(self) -> bool {
        self.supports_auth_material && self.supports_integrated_auth
    }
}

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

/// The credential-string keys removed in favor of bare values and
/// sidecar-owned API-key placement (ADR 0009 decision 2). The second element is
/// the replacement key; `None` means the sidecar owns placement.
const REMOVED_KEYS: [(&str, Option<&str>); 10] = [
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
];

fn removed_key_error(key: &str) -> AuthError {
    let replacement = REMOVED_KEYS
        .iter()
        .find(|(removed, _)| removed.eq_ignore_ascii_case(key))
        .and_then(|(_, replacement)| *replacement);
    match replacement {
        Some(replacement) => AuthError::config(format!(
            "the '{key}' key was removed; use '{replacement}' with a literal value"
        )),
        None => AuthError::config(
            "the 'ApiKeyLocation' key was removed; the sidecar owns API-key header/query placement",
        ),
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

/// The two Windows integrated selectors (ADR 0011 decision 1). They are the
/// same values under either spelling.
const INTEGRATED_KEYS: [&str; 2] = ["Trusted_Connection", "Integrated Security"];

/// The five recognized certificate selectors (ADR 0011 decisions 1 and 10).
/// Certificate authentication is deferred, so any of these fails closed.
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

/// Reject the deferred certificate family. Any recognized certificate key is a
/// configuration defect because certificate authentication is not implemented
/// (ADR 0011 decisions 1 and 10). It never falls through to a weaker family.
fn reject_certificate_keys(connection_string: &ConnectionString) -> Result<(), AuthError> {
    for (key, _) in connection_string.iter() {
        if let Some(recognized) = CERTIFICATE_KEYS
            .iter()
            .find(|candidate| key.eq_ignore_ascii_case(candidate))
        {
            return Err(AuthError::config(format!(
                "certificate authentication is not implemented; '{recognized}' selects the deferred certificate family"
            )));
        }
    }
    Ok(())
}

/// Infer the credential family from a completed connection string.
///
/// Removed credential keys are rejected before inference. Keys are ASCII
/// case-insensitive and the parser keeps the first occurrence. Empty values
/// count as absent for the bare credential keys but not for `UID`/`PWD`.
///
/// Integrated is the highest-precedence family. Certificate authentication is
/// deferred and fails closed; that check sits between integrated and OAuth2.
pub fn infer_family(connection_string: &ConnectionString) -> Result<Family, AuthError> {
    reject_removed_keys(connection_string)?;
    let integrated = infer_integrated(connection_string)?;
    // Integrated and certificate are peer identity selectors; the v1 wire
    // carries one, so both selected is `IM001` (ADR 0011 decision 1).
    reject_certificate_keys(connection_string)?;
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
                scope: connection_string
                    .get("OAuth2Scope")
                    .unwrap_or_default()
                    .to_owned(),
                issuer: connection_string
                    .get("OAuth2Issuer")
                    .unwrap_or_default()
                    .to_owned(),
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

/// Merge the sidecar's answer with the host's inference (ADR 0009 decision 4).
///
/// An empty `methods` list means no auth configuration. An explicit family is
/// never switched; the sidecar validates it on `connect`. With no application
/// family key, `required` selects the family: only `ANONYMOUS` and `OAUTH2`
/// (with provider metadata) are satisfiable.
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
        return Ok(Selection::Family(inferred));
    }
    if inferred != Family::Anonymous {
        return Ok(Selection::Family(inferred));
    }

    match required {
        AuthMethod::Unspecified | AuthMethod::Anonymous => Ok(Selection::Family(Family::Anonymous)),
        // No application family key and the sidecar requires integrated: the
        // host selects it and applies the completion-mode `allow_ui` policy.
        AuthMethod::Integrated => Ok(Selection::Family(Family::Integrated)),
        AuthMethod::Oauth2 => {
            let provider = reply.oauth2.clone().ok_or_else(|| {
                AuthError::config("the sidecar requires OAuth2 but supplied no provider metadata")
            })?;
            if provider.issuer.is_empty()
                && provider.authorization_endpoint.is_empty()
                && provider.token_endpoint.is_empty()
                && provider.discovery_url.is_empty()
                && provider.device_authorization_endpoint.is_empty()
            {
                return Err(AuthError::config(
                    "the sidecar requires OAuth2 but supplied no provider endpoint",
                ));
            }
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
    }
}

/// Fill the OAuth2 provider defaults the application left absent. Explicit
/// connection-string values always win.
///
/// A sidecar `discovery_url` fills an absent discovery point and wins over a
/// sidecar `issuer`; an explicit `OAuth2DiscoveryUrl` or `OAuth2Issuer` is
/// kept. The sidecar never supplies a client secret, access token, or refresh
/// token.
pub fn merge_provider_defaults(
    explicit: &ConnectionString,
    provider: &OAuth2Provider,
) -> ConnectionString {
    let explicit_discovery_point =
        explicit.get("OAuth2DiscoveryUrl").is_some() || explicit.get("OAuth2Issuer").is_some();
    let mut defaults = String::new();
    let mut push = |key: &str, value: &str| {
        if !value.is_empty() && explicit.get(key).is_none() {
            defaults.push_str(key);
            defaults.push('=');
            defaults.push_str(&quote_value(value));
            defaults.push(';');
        }
    };
    for (key, value) in [
        (
            "OAuth2AuthorizationEndpoint",
            provider.authorization_endpoint.as_str(),
        ),
        ("OAuth2TokenEndpoint", provider.token_endpoint.as_str()),
        ("OAuth2Scope", provider.default_scope.as_str()),
        ("OAuth2ClientId", provider.default_client_id.as_str()),
        (
            "OAuth2DeviceAuthorizationEndpoint",
            provider.device_authorization_endpoint.as_str(),
        ),
    ] {
        push(key, value);
    }
    // A sidecar discovery URL wins over a sidecar issuer, but not over an
    // explicit discovery point.
    if !explicit_discovery_point && !provider.discovery_url.is_empty() {
        push("OAuth2DiscoveryUrl", provider.discovery_url.as_str());
    } else {
        push("OAuth2Issuer", provider.issuer.as_str());
    }
    match ConnectionString::parse(&defaults) {
        Ok(defaults) => explicit.merge(&defaults),
        Err(_) => explicit.clone(),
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
struct Endpoints {
    issuer: Option<String>,
    authorization: Option<String>,
    token: String,
    device_authorization: Option<String>,
    /// Whether the token endpoint came from discovery rather than an explicit
    /// `OAuth2TokenEndpoint` (ADR 0009 decision 6).
    token_discovered: bool,
    /// The discovery point the endpoints came from, for the one best-effort
    /// re-fetch after a token transport failure.
    discovery: Option<discovery::DiscoveryPoint>,
}

/// Resolve the token endpoint (and the flow's other endpoint), fetching OIDC
/// discovery only when an endpoint is absent.
fn resolve_endpoints(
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
                "the OAuth2 flow requires an endpoint, OAuth2DiscoveryUrl, or OAuth2Issuer for discovery",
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
                let request =
                    token::refresh_request(config, &token_endpoint, refresh_token.expose())?;
                return refetch.guard(
                    token_discovered,
                    cancelled_acquisition(
                        cancel,
                        token::exchange(
                            transport,
                            &request,
                            config.http_timeout,
                            &config.token_response_fields,
                            cancel,
                        ),
                    ),
                );
            }
            match config.flow {
                Flow::ClientCredentials => {
                    let request = token::client_credentials_request(config, &token_endpoint)?;
                    refetch.guard(
                        token_discovered,
                        cancelled_acquisition(
                            cancel,
                            token::exchange(
                                transport,
                                &request,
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
                    let request = token::authorization_code_request(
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
                                &request,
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
                |request| {
                    cancelled_acquisition(
                        cancel,
                        token::exchange(
                            transport,
                            &request,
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
        let request = token::refresh_request(&context.config, endpoint, refresh_token)?;
        // The POST observes the same window, so a cancel aborts the blocking
        // request instead of waiting for the one whole-exchange deadline.
        let result = token::exchange(
            &*transport,
            &request,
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

/// Resolve the merged OAuth2 configuration and acquire one access token.
///
/// Explicit connection-string values win; the sidecar provider fills only an
/// absent issuer, client id, scope, or endpoint, and never a secret, refresh
/// token, or access token. The returned material is validated before it can be
/// placed on the wire.
pub(crate) fn oauth2_material(
    explicit: &ConnectionString,
    provider: Option<&OAuth2Provider>,
    allow_interactive: bool,
    cancel: Option<&ConnectCancel>,
) -> Result<(AuthMaterial, Option<CacheKey>, RefreshContext), AuthError> {
    let merged = match provider {
        Some(provider) => merge_provider_defaults(explicit, provider),
        None => explicit.clone(),
    };
    let mut config = OAuth2Config::parse(&merged)?;
    if let Some(provider) = provider {
        // The map is validated whenever the sidecar provider is consumed,
        // even when a literal access token means no response is parsed.
        let absent = OAuth2TokenResponseFields::default();
        let fields = provider.token_response_fields.as_ref().unwrap_or(&absent);
        config.token_response_fields = TokenResponseFields::from_provider(fields)?;
    }
    let uid = merged.get("UID").filter(|uid| !uid.is_empty());

    let transport = crate::oauth::http::transport(&config.http_policy);
    let launcher = crate::oauth::browser::browser_launcher();
    let consent: Box<dyn InteractiveConsent> = match config.custom_scheme.as_deref() {
        Some(scheme) => Box::new(crate::oauth::interactive::CustomSchemeConsent::new(
            scheme.to_owned(),
            config.redirect_uri.clone(),
            config.interactive_timeout,
            &*launcher,
            cancel,
        )),
        None => Box::new(crate::oauth::interactive::LoopbackConsent::new(
            config.redirect_uri.clone(),
            config.interactive_timeout,
            &*launcher,
            cancel,
        )),
    };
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
    use flex_odbc_proto::{ApiKeyAuth, OAuth2Auth};
    use std::sync::Mutex;
    use std::time::Duration;

    use crate::oauth::ConsentGrant;
    use crate::oauth::config::{ClientAuth, Flow, OAuth2Config};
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
        let defect = cs("OAuth2Preset=oidc;UID=u;PWD=p");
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
             OAuth2AccessToken=ignored-oauth;OAuth2ClientId=ignored-client;\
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

    #[test]
    fn certificate_keys_without_integrated_are_im001() {
        for key in [
            "CertificateStore",
            "CertificateThumbprint",
            "CertificateFile",
            "CertificateKeyFile",
            "CertificatePassword",
        ] {
            for text in [format!("{key}=value"), format!("{key}=")] {
                let error = infer_family(&cs(&text)).expect_err(&text);
                assert_eq!(error.sql_state, "IM001", "{text}");
                assert!(error.message.contains(key), "{text}: {}", error.message);
                assert!(
                    error.message.contains("not implemented"),
                    "{text}: {}",
                    error.message
                );
                assert!(
                    !error.message.contains("value"),
                    "{text}: {}",
                    error.message
                );
            }
        }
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
        let cases: [(&str, Option<&str>); 10] = [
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
        ] {
            let error = infer_family(&cs(text)).expect_err(text);
            assert_eq!(error.sql_state, "IM001", "{text}");
        }
    }

    #[test]
    fn removed_key_is_case_insensitive_and_presence_only() {
        for text in ["bEaReRtOkEn=", "apikeylocation=", "OAuth2AccessTokenFile="] {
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
        assert_eq!(infer_family(&cs("OAuth2Scope=")), Ok(Family::OAuth2));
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
        let connection = cs(
            "OAuth2AccessToken=token;OAuth2Scope=a b;OAuth2Issuer=https://issuer;OAuth2RefreshToken=refresh;OAuth2ClientSecret=secret",
        );
        let material = build_validated_material(Family::OAuth2, &connection).expect("oauth2");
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
        };
        assert!(both.sends_connect_auth());
        assert!(both.sends_integrated_auth());

        let material_only = AuthCapabilities {
            supports_auth_material: true,
            supports_auth_config: false,
            supports_integrated_auth: false,
        };
        assert!(material_only.sends_connect_auth());
        assert!(!material_only.sends_integrated_auth());

        let integrated_only = AuthCapabilities {
            supports_auth_material: false,
            supports_auth_config: false,
            supports_integrated_auth: true,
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
        };
        assert!(both.sends_auth_config());

        let config_only = AuthCapabilities {
            supports_auth_material: false,
            supports_auth_config: true,
            supports_integrated_auth: false,
        };
        assert!(!config_only.sends_auth_config());

        let material_only = AuthCapabilities {
            supports_auth_material: true,
            supports_auth_config: false,
            supports_integrated_auth: false,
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
            }
            .sends_connect_auth()
        );
        assert!(
            !AuthCapabilities {
                supports_auth_material: false,
                supports_auth_config: true,
                supports_integrated_auth: false,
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
        };
        assert!(material_only.sends_connect_auth());
        assert!(!material_only.sends_auth_config());

        let config_only = AuthCapabilities {
            supports_auth_material: false,
            supports_auth_config: true,
            supports_integrated_auth: false,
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
    fn explicit_values_win_over_sidecar_defaults() {
        let explicit = cs("OAuth2ClientId=app-client;OAuth2Scope=app-scope");
        let provider = OAuth2Provider {
            issuer: "https://issuer".to_owned(),
            authorization_endpoint: "https://issuer/authorize".to_owned(),
            token_endpoint: "https://issuer/token".to_owned(),
            default_scope: "sidecar-scope".to_owned(),
            default_client_id: "sidecar-client".to_owned(),
            flows: Vec::new(),
            discovery_url: String::new(),
            device_authorization_endpoint: String::new(),
            token_response_fields: None,
        };
        let merged = merge_provider_defaults(&explicit, &provider);
        assert_eq!(merged.get("OAuth2ClientId"), Some("app-client"));
        assert_eq!(merged.get("OAuth2Scope"), Some("app-scope"));
        assert_eq!(merged.get("OAuth2Issuer"), Some("https://issuer"));
        assert_eq!(
            merged.get("OAuth2TokenEndpoint"),
            Some("https://issuer/token")
        );
    }

    #[test]
    fn sidecar_discovery_url_fills_an_absent_discovery_point() {
        let explicit = cs("OAuth2Preset=client_credentials;OAuth2ClientId=c;OAuth2ClientSecret=s");
        let provider = OAuth2Provider {
            issuer: "https://sidecar-issuer.example".to_owned(),
            discovery_url: "https://sidecar.example/oidc-config".to_owned(),
            token_endpoint: "https://sidecar.example/token".to_owned(),
            ..Default::default()
        };
        let merged = merge_provider_defaults(&explicit, &provider);
        assert_eq!(
            merged.get("OAuth2DiscoveryUrl"),
            Some("https://sidecar.example/oidc-config"),
            "the sidecar discovery URL supplies the absent discovery point"
        );
        assert_eq!(
            merged.get("OAuth2Issuer"),
            None,
            "the sidecar issuer loses to the sidecar discovery URL"
        );
        assert_eq!(
            merged.get("OAuth2TokenEndpoint"),
            Some("https://sidecar.example/token")
        );
    }

    #[test]
    fn sidecar_provider_is_ignored_when_an_explicit_discovery_point_exists() {
        let provider = OAuth2Provider {
            issuer: "https://sidecar-issuer.example".to_owned(),
            discovery_url: "https://sidecar.example/oidc-config".to_owned(),
            ..Default::default()
        };
        // An explicit issuer is a discovery point; the sidecar discovery URL
        // is not used.
        let explicit = cs("OAuth2Issuer=https://app.example;OAuth2ClientId=c;OAuth2ClientSecret=s");
        let merged = merge_provider_defaults(&explicit, &provider);
        assert_eq!(merged.get("OAuth2Issuer"), Some("https://app.example"));
        assert_eq!(merged.get("OAuth2DiscoveryUrl"), None);

        // An explicit discovery URL wins too.
        let explicit = cs(
            "OAuth2DiscoveryUrl=https://app.example/oidc-config;OAuth2ClientId=c;OAuth2ClientSecret=s",
        );
        let merged = merge_provider_defaults(&explicit, &provider);
        assert_eq!(
            merged.get("OAuth2DiscoveryUrl"),
            Some("https://app.example/oidc-config")
        );
    }

    #[test]
    fn sidecar_device_authorization_endpoint_fills_an_absent_value() {
        let explicit = cs("OAuth2Flow=device_code;OAuth2ClientId=c");
        let provider = OAuth2Provider {
            token_endpoint: "https://sidecar.example/token".to_owned(),
            device_authorization_endpoint: "https://sidecar.example/device".to_owned(),
            ..Default::default()
        };
        let merged = merge_provider_defaults(&explicit, &provider);
        assert_eq!(
            merged.get("OAuth2DeviceAuthorizationEndpoint"),
            Some("https://sidecar.example/device")
        );

        let explicit = cs(
            "OAuth2Flow=device_code;OAuth2ClientId=c;OAuth2DeviceAuthorizationEndpoint=https://app.example/device",
        );
        let merged = merge_provider_defaults(&explicit, &provider);
        assert_eq!(
            merged.get("OAuth2DeviceAuthorizationEndpoint"),
            Some("https://app.example/device"),
            "an explicit endpoint wins"
        );
    }

    #[test]
    fn token_response_field_map_is_validated_without_a_token_request() {
        let explicit = cs(
            "OAuth2AccessToken=literal;OAuth2Preset=client_credentials;OAuth2ClientId=c;OAuth2ClientSecret=s",
        );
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
            let error = oauth2_material(&explicit, Some(&provider), false, None)
                .expect_err("an invalid map fails closed even with a literal token");
            assert_eq!(error.sql_state, "IM001");
        }
    }

    #[test]
    fn no_discovery_when_explicit_or_sidecar_endpoints_are_complete() {
        // Explicit endpoints satisfy the flow.
        let explicit = cs(
            "OAuth2Preset=authorization_code;OAuth2ClientId=c;OAuth2AuthorizationEndpoint=https://app.example/authorize;OAuth2TokenEndpoint=https://app.example/token",
        );
        let config = OAuth2Config::parse(&explicit).expect("explicit endpoints");
        let endpoints = resolve_endpoints(&config, &PanicTransport).expect("no discovery");
        assert_eq!(endpoints.token, "https://app.example/token");
        assert!(endpoints.discovery.is_none());

        // Sidecar-supplied endpoints satisfy it too.
        let provider = OAuth2Provider {
            authorization_endpoint: "https://sidecar.example/authorize".to_owned(),
            token_endpoint: "https://sidecar.example/token".to_owned(),
            default_client_id: "sidecar-client".to_owned(),
            ..Default::default()
        };
        let merged = merge_provider_defaults(&cs("OAuth2Preset=authorization_code"), &provider);
        let config = OAuth2Config::parse(&merged).expect("sidecar endpoints");
        let endpoints = resolve_endpoints(&config, &PanicTransport).expect("no discovery");
        assert_eq!(endpoints.token, "https://sidecar.example/token");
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
        let config = OAuth2Config::parse(&cs(&format!(
            "OAuth2Flow=client_credentials;OAuth2ClientId=c;OAuth2ClientSecret={CLIENT};\
             OAuth2TokenEndpoint=https://token.example/token;\
             OAuth2AccessToken={ACCESS};OAuth2RefreshToken={REFRESH}"
        )))
        .expect("configuration");
        let rendered = format!("{config:?}");
        for secret in secrets {
            assert!(
                !rendered.contains(secret),
                "Debug leaked {secret}: {rendered}"
            );
        }

        // A host configuration diagnostic names the key, never a value.
        let error = OAuth2Config::parse(&cs(&format!(
            "OAuth2AccessToken={ACCESS};OAuth2RefreshToken={REFRESH};\
             OAuth2ClientSecret={CLIENT};OAuth2DiscoveryUrl=http://issuer/config"
        )))
        .expect_err("non-https discovery URL");
        assert_eq!(error.sql_state, "IM001");
        for secret in secrets {
            assert!(!error.message.contains(secret), "{}", error.message);
        }

        // A recorded token request stores a secret field's name, never its
        // value, so no recorded body carries a supplied secret.
        let config = OAuth2Config::parse(&cs(&format!(
            "OAuth2RefreshToken={REFRESH};OAuth2TokenEndpoint=https://token.example/token;\
             OAuth2ClientId=c;OAuth2ClientSecret={CLIENT};OAuth2ClientAuth=post"
        )))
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

        fn post_form(&self, request: &FormRequest, _: Duration) -> Result<HttpResponse, HttpError> {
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
            custom_scheme: None,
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
    }

    /// Fails the test if endpoint resolution attempts any request.
    struct PanicTransport;

    impl HttpTransport for PanicTransport {
        fn get_json(&self, _: &str, _: Duration) -> Result<HttpResponse, HttpError> {
            panic!("complete endpoints must not run discovery")
        }

        fn post_form(&self, _: &FormRequest, _: Duration) -> Result<HttpResponse, HttpError> {
            panic!("endpoint resolution must not POST")
        }
    }

    impl HttpTransport for DiscoveryTransport {
        fn get_json(&self, _: &str, _: Duration) -> Result<HttpResponse, HttpError> {
            Ok(HttpResponse {
                status: 200,
                headers: Vec::new(),
                body: self.body.to_vec(),
            })
        }

        fn post_form(&self, _: &FormRequest, _: Duration) -> Result<HttpResponse, HttpError> {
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
            custom_scheme: None,
            access_token: None,
            refresh_token: None,
            http_timeout: Duration::from_secs(5),
            interactive_timeout: Duration::from_secs(5),
            http_policy: HttpPolicy::default(),
            token_response_fields: TokenResponseFields::default(),
        };
        let transport = DiscoveryTransport {
            body: br#"{"issuer":"https://issuer-no-authz.example","token_endpoint":"https://issuer-no-authz.example/token"}"#,
        };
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
        let text = format!(
            "OAuth2AccessToken=rejected-{unique};\
             OAuth2RefreshToken=refresh-{unique};\
             OAuth2ClientId=client-{unique};\
             OAuth2TokenEndpoint=https://token-{unique}.invalid/token;\
             OAuth2HttpTimeoutMs={timeout_ms}"
        );
        let config =
            OAuth2Config::parse(&ConnectionString::parse(&text).expect("connection string"))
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
}
