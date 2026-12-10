//! The OAuth2 key surface and presets (ADR 0009 decision 5).
//!
//! Every key is an ASCII case-insensitive connection-string/DSN attribute. A
//! preset supplies only non-secret defaults (the flow); explicit keys always
//! win. A pre-acquired access token makes the family satisfiable without an
//! issuer, an endpoint, or a client id.

use std::time::Duration;

use flex_odbc_proto::{OAuth2ExpiryMode, OAuth2TokenResponseFields};

use crate::oauth::http::{HttpPolicy, ProxyPolicy, TlsPolicy};
use crate::odbc::auth::{AuthError, resolve_token_source};
use crate::secret::Secret;
use crate::setup_engine::dsn::ConnectionString;

/// The default HTTP deadline.
pub(crate) const DEFAULT_HTTP_TIMEOUT_MS: u64 = 30_000;
/// The default interactive consent wait.
pub(crate) const DEFAULT_INTERACTIVE_TIMEOUT_MS: u64 = 300_000;
/// The default loopback redirect; port `0` means an ephemeral port.
pub(crate) const DEFAULT_REDIRECT_URI: &str = "http://127.0.0.1:0/callback";

/// The grant the engine runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Flow {
    AuthorizationCode,
    ClientCredentials,
    DeviceCode,
}

/// How a configured client secret is presented at the token endpoint.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ClientAuth {
    /// RFC 6749 §2.3.1 HTTP Basic.
    Basic,
    /// `client_secret_post` form fields.
    Post,
}

/// How the effective `expires_in` value is interpreted (auth-wire.md §4).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ExpiryMode {
    /// `expires_in` is a duration from the receipt time.
    RelativeSeconds,
    /// `expires_in` is an absolute Unix timestamp.
    AbsoluteUnixSeconds,
}

/// The effective JSON keys of every token response the host parses, plus the
/// expiry interpretation (auth-wire.md §4, ADR 0009 decision 4).
///
/// An absent or empty sidecar name falls back to the RFC 6749 §5.1 name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TokenResponseFields {
    pub access_token: String,
    pub token_type: String,
    pub expires_in: String,
    pub refresh_token: String,
    pub scope: String,
    pub expiry_mode: ExpiryMode,
}

impl Default for TokenResponseFields {
    fn default() -> Self {
        Self {
            access_token: "access_token".to_owned(),
            token_type: "token_type".to_owned(),
            expires_in: "expires_in".to_owned(),
            refresh_token: "refresh_token".to_owned(),
            scope: "scope".to_owned(),
            expiry_mode: ExpiryMode::RelativeSeconds,
        }
    }
}

impl TokenResponseFields {
    /// Resolve the sidecar's optional map onto the RFC 6749 §5.1 defaults and
    /// validate the five effective names and the expiry mode.
    ///
    /// Diagnostics name the field category, never the supplied name value.
    pub(crate) fn from_provider(fields: &OAuth2TokenResponseFields) -> Result<Self, AuthError> {
        let defaults = Self::default();
        let effective = |name: &str, default: &str| {
            if name.is_empty() {
                default.to_owned()
            } else {
                name.to_owned()
            }
        };
        let expiry_mode = match OAuth2ExpiryMode::try_from(fields.expiry_mode) {
            Ok(
                OAuth2ExpiryMode::Oauth2ExpiryModeUnspecified
                | OAuth2ExpiryMode::Oauth2ExpiryModeRelativeSeconds,
            ) => ExpiryMode::RelativeSeconds,
            Ok(OAuth2ExpiryMode::Oauth2ExpiryModeAbsoluteUnixSeconds) => {
                ExpiryMode::AbsoluteUnixSeconds
            }
            Err(_) => {
                return Err(AuthError::config(
                    "the sidecar token-response expiry mode is not a known value",
                ));
            }
        };
        let resolved = Self {
            access_token: effective(&fields.access_token, &defaults.access_token),
            token_type: effective(&fields.token_type, &defaults.token_type),
            expires_in: effective(&fields.expires_in, &defaults.expires_in),
            refresh_token: effective(&fields.refresh_token, &defaults.refresh_token),
            scope: effective(&fields.scope, &defaults.scope),
            expiry_mode,
        };
        resolved.validate()?;
        Ok(resolved)
    }

    fn validate(&self) -> Result<(), AuthError> {
        let names = [
            ("access-token", &self.access_token),
            ("token-type", &self.token_type),
            ("expires-in", &self.expires_in),
            ("refresh-token", &self.refresh_token),
            ("scope", &self.scope),
        ];
        for (category, name) in names {
            validate_field_name(category, name)?;
        }
        for index in 0..names.len() {
            let (category, name) = names[index];
            if name == "error" {
                return Err(AuthError::config(format!(
                    "the sidecar token-response {category} field name is reserved for the OAuth error object"
                )));
            }
            if names[index + 1..].iter().any(|(_, other)| *other == name) {
                return Err(AuthError::config(format!(
                    "the sidecar token-response {category} field name duplicates another effective name"
                )));
            }
        }
        Ok(())
    }
}

fn validate_field_name(category: &str, name: &str) -> Result<(), AuthError> {
    if name.is_empty() {
        return Err(AuthError::config(format!(
            "the sidecar token-response {category} field name is empty"
        )));
    }
    if name.len() > 128 {
        return Err(AuthError::config(format!(
            "the sidecar token-response {category} field name is longer than 128 UTF-8 bytes"
        )));
    }
    if name
        .chars()
        .any(|character| (character as u32) < 0x20 || character == '\u{7f}')
    {
        return Err(AuthError::config(format!(
            "the sidecar token-response {category} field name contains a control character"
        )));
    }
    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Preset {
    Oidc,
    AuthorizationCode,
    ClientCredentials,
    DeviceCode,
}

impl Preset {
    fn flow(self) -> Flow {
        match self {
            Self::Oidc | Self::AuthorizationCode => Flow::AuthorizationCode,
            Self::ClientCredentials => Flow::ClientCredentials,
            Self::DeviceCode => Flow::DeviceCode,
        }
    }
}

/// A validated OAuth2 configuration.
#[derive(Debug, Clone)]
pub(crate) struct OAuth2Config {
    pub flow: Flow,
    pub client_id: Option<String>,
    pub client_secret: Option<Secret<String>>,
    pub client_auth: ClientAuth,
    pub issuer: Option<String>,
    /// The exact discovery document URL. When present it is the discovery
    /// point and wins over `issuer`.
    pub discovery_url: Option<String>,
    pub authorization_endpoint: Option<String>,
    pub token_endpoint: Option<String>,
    pub device_authorization_endpoint: Option<String>,
    pub scope: Option<String>,
    pub redirect_uri: String,
    /// The normalized lowercase scheme of a private-use custom-scheme redirect
    /// (ADR 0009 decision 12). `None` for the loopback default and for flows
    /// that ignore `OAuth2RedirectUri`.
    pub custom_scheme: Option<String>,
    pub access_token: Option<Secret<String>>,
    pub refresh_token: Option<Secret<String>>,
    pub http_timeout: Duration,
    pub interactive_timeout: Duration,
    /// The proxy applied to every OAuth2 request. The TLS trust source is
    /// always the Windows system store.
    pub http_policy: HttpPolicy,
    /// The effective JSON keys of every token response the host parses.
    pub token_response_fields: TokenResponseFields,
}

impl OAuth2Config {
    /// Parse and validate the OAuth2 keys. Pre-acquired tokens are literal
    /// connection-string values only (ADR 0009 decision 2).
    pub(crate) fn parse(connection_string: &ConnectionString) -> Result<Self, AuthError> {
        let preset = match value(connection_string, "OAuth2Preset") {
            None => None,
            Some(value) if value.eq_ignore_ascii_case("oidc") => Some(Preset::Oidc),
            Some(value) if value.eq_ignore_ascii_case("authorization_code") => {
                Some(Preset::AuthorizationCode)
            }
            Some(value) if value.eq_ignore_ascii_case("client_credentials") => {
                Some(Preset::ClientCredentials)
            }
            Some(value) if value.eq_ignore_ascii_case("device_code") => Some(Preset::DeviceCode),
            Some(value) => {
                return Err(AuthError::config(format!(
                    "unknown OAuth2Preset '{value}'; expected 'oidc', 'authorization_code', 'client_credentials', or 'device_code'"
                )));
            }
        };

        let explicit_flow = match value(connection_string, "OAuth2Flow") {
            None => None,
            Some(value) if value.eq_ignore_ascii_case("authorization_code") => {
                Some(Flow::AuthorizationCode)
            }
            Some(value) if value.eq_ignore_ascii_case("client_credentials") => {
                Some(Flow::ClientCredentials)
            }
            Some(value) if value.eq_ignore_ascii_case("device_code") => Some(Flow::DeviceCode),
            Some(value) => {
                return Err(AuthError::config(format!(
                    "unknown OAuth2Flow '{value}'; expected 'authorization_code', 'client_credentials', or 'device_code'"
                )));
            }
        };
        let flow = explicit_flow
            .or_else(|| preset.map(Preset::flow))
            .unwrap_or(Flow::AuthorizationCode);

        let client_auth = match value(connection_string, "OAuth2ClientAuth") {
            None => ClientAuth::Basic,
            Some(value) if value.eq_ignore_ascii_case("basic") => ClientAuth::Basic,
            Some(value) if value.eq_ignore_ascii_case("post") => ClientAuth::Post,
            Some(value) => {
                return Err(AuthError::config(format!(
                    "unknown OAuth2ClientAuth '{value}'; expected 'basic' or 'post'"
                )));
            }
        };

        let http_timeout = positive_timeout(
            connection_string,
            "OAuth2HttpTimeoutMs",
            DEFAULT_HTTP_TIMEOUT_MS,
        )?;
        let interactive_timeout = positive_timeout(
            connection_string,
            "OAuth2InteractiveTimeoutMs",
            DEFAULT_INTERACTIVE_TIMEOUT_MS,
        )?;

        // The Windows system trust store is the only trust source. A supplied
        // CA key is rejected rather than ignored, so a user is not misled into
        // believing certificate pinning is active (ADR 0009 decision 6).
        for key in ["OAuth2CaFile", "OAuth2CaCert"] {
            if connection_string.get(key).is_some() {
                return Err(AuthError::config(format!(
                    "{key} is not supported; the OAuth2 provider is validated against the Windows system trust store only"
                )));
            }
        }
        let http_policy = HttpPolicy {
            tls: TlsPolicy::System,
            proxy: parse_proxy(connection_string)?,
        };

        let access_token = resolve_token_source(connection_string, "OAuth2AccessToken");
        let refresh_token = resolve_token_source(connection_string, "OAuth2RefreshToken");

        let issuer = value(connection_string, "OAuth2Issuer").map(str::to_owned);
        let discovery_url = value(connection_string, "OAuth2DiscoveryUrl").map(str::to_owned);
        let authorization_endpoint =
            value(connection_string, "OAuth2AuthorizationEndpoint").map(str::to_owned);
        let token_endpoint = value(connection_string, "OAuth2TokenEndpoint").map(str::to_owned);
        let device_authorization_endpoint =
            value(connection_string, "OAuth2DeviceAuthorizationEndpoint").map(str::to_owned);
        for (key, endpoint) in [
            ("OAuth2DiscoveryUrl", &discovery_url),
            ("OAuth2AuthorizationEndpoint", &authorization_endpoint),
            ("OAuth2TokenEndpoint", &token_endpoint),
            (
                "OAuth2DeviceAuthorizationEndpoint",
                &device_authorization_endpoint,
            ),
        ] {
            if let Some(endpoint) = endpoint {
                require_https(key, endpoint)?;
            }
        }

        // Only the authorization-code flow reads `OAuth2RedirectUri`. The
        // client-credentials and device-code flows ignore it: they make no
        // redirect request, so a custom-scheme value is neither validated nor
        // normalized there (ADR 0009 decision 12).
        let (redirect_uri, custom_scheme) = match value(connection_string, "OAuth2RedirectUri") {
            Some(value) if flow == Flow::AuthorizationCode => validate_redirect(value)?,
            Some(value) => (value.to_owned(), None),
            None => (DEFAULT_REDIRECT_URI.to_owned(), None),
        };

        let client_id = value(connection_string, "OAuth2ClientId").map(str::to_owned);
        let client_secret = value(connection_string, "OAuth2ClientSecret")
            .map(|value| Secret::new(value.to_owned()));
        let scope = value(connection_string, "OAuth2Scope").map(str::to_owned);

        let config = Self {
            flow,
            client_id,
            client_secret,
            client_auth,
            issuer,
            discovery_url,
            authorization_endpoint,
            token_endpoint,
            device_authorization_endpoint,
            scope,
            redirect_uri,
            custom_scheme,
            access_token,
            refresh_token,
            http_timeout,
            interactive_timeout,
            http_policy,
            token_response_fields: TokenResponseFields::default(),
        };
        config.validate(preset)?;
        Ok(config)
    }

    /// Whether a pre-acquired access token short-circuits discovery and
    /// acquisition.
    pub(crate) fn has_pre_acquired_access_token(&self) -> bool {
        self.access_token.is_some()
    }

    /// Whether a configured secret selects confidential-client presentation.
    pub(crate) fn is_confidential(&self) -> bool {
        self.client_secret.is_some()
    }

    /// Whether a configured discovery point can supply absent endpoints: an
    /// explicit discovery URL or an issuer.
    pub(crate) fn has_discovery_point(&self) -> bool {
        self.discovery_url.is_some() || self.issuer.is_some()
    }

    fn validate(&self, preset: Option<Preset>) -> Result<(), AuthError> {
        if self.has_pre_acquired_access_token() {
            // A pre-acquired token skips discovery and acquisition, so the
            // issuer, endpoints, and client id are not required (decision 5).
            return Ok(());
        }
        if self.flow == Flow::DeviceCode && self.client_secret.is_some() {
            return Err(AuthError::config(
                "the device_code flow supports only a public client; OAuth2ClientSecret must not be set",
            ));
        }
        if self.refresh_token.is_some() {
            // A silent refresh needs the token endpoint and the client identity.
            self.require_client_id()?;
            self.require_token_endpoint()?;
            return Ok(());
        }
        if preset == Some(Preset::Oidc) && !self.has_discovery_point() {
            return Err(AuthError::config(
                "OAuth2Preset=oidc requires OAuth2Issuer or OAuth2DiscoveryUrl for discovery",
            ));
        }
        match self.flow {
            Flow::ClientCredentials => {
                self.require_client_id()?;
                self.require_client_secret()?;
                self.require_token_endpoint()?;
            }
            Flow::AuthorizationCode => {
                self.require_client_id()?;
                self.require_authorization_endpoint()?;
                self.require_token_endpoint()?;
            }
            Flow::DeviceCode => {
                self.require_client_id()?;
                self.require_device_authorization_endpoint()?;
                self.require_token_endpoint()?;
            }
        }
        Ok(())
    }

    fn require_client_id(&self) -> Result<(), AuthError> {
        if self.client_id.as_deref().is_none_or(str::is_empty) {
            return Err(AuthError::config("the OAuth2 flow requires OAuth2ClientId"));
        }
        Ok(())
    }

    fn require_client_secret(&self) -> Result<(), AuthError> {
        if self.client_secret.is_none() {
            return Err(AuthError::config(
                "the client-credentials flow requires OAuth2ClientSecret",
            ));
        }
        Ok(())
    }

    fn require_authorization_endpoint(&self) -> Result<(), AuthError> {
        if self.authorization_endpoint.is_none() && !self.has_discovery_point() {
            return Err(AuthError::config(
                "the authorization-code flow requires OAuth2AuthorizationEndpoint, OAuth2Issuer, or OAuth2DiscoveryUrl",
            ));
        }
        Ok(())
    }

    fn require_token_endpoint(&self) -> Result<(), AuthError> {
        if self.token_endpoint.is_none() && !self.has_discovery_point() {
            return Err(AuthError::config(
                "the OAuth2 flow requires OAuth2TokenEndpoint, OAuth2Issuer, or OAuth2DiscoveryUrl",
            ));
        }
        Ok(())
    }

    fn require_device_authorization_endpoint(&self) -> Result<(), AuthError> {
        if self.device_authorization_endpoint.is_none() && !self.has_discovery_point() {
            return Err(AuthError::config(
                "the device_code flow requires OAuth2DeviceAuthorizationEndpoint, OAuth2Issuer, or OAuth2DiscoveryUrl",
            ));
        }
        Ok(())
    }
}

fn value<'a>(connection_string: &'a ConnectionString, key: &str) -> Option<&'a str> {
    connection_string.get(key).filter(|value| !value.is_empty())
}

fn positive_timeout(
    connection_string: &ConnectionString,
    key: &str,
    default_ms: u64,
) -> Result<Duration, AuthError> {
    let Some(raw) = connection_string.get(key) else {
        return Ok(Duration::from_millis(default_ms));
    };
    let millis = raw.parse::<u64>().map_err(|_| {
        AuthError::config(format!(
            "{key} '{raw}' is invalid; expected a positive integer of milliseconds"
        ))
    })?;
    if millis == 0 {
        return Err(AuthError::config(format!(
            "{key} must be a positive integer of milliseconds"
        )));
    }
    Ok(Duration::from_millis(millis))
}

fn require_https(key: &str, endpoint: &str) -> Result<(), AuthError> {
    if !endpoint.to_ascii_lowercase().starts_with("https://") {
        return Err(AuthError::config(format!("{key} must use https")));
    }
    Ok(())
}

/// Parse `OAuth2Proxy`: absent/empty and `system` are the system policy, `none`
/// is direct, and an explicit proxy must be `http://host:port` with no
/// userinfo, path, query, or fragment. An `https://` proxy is deferred and is
/// a configuration defect in v1.
fn parse_proxy(connection_string: &ConnectionString) -> Result<ProxyPolicy, AuthError> {
    let Some(raw) = value(connection_string, "OAuth2Proxy") else {
        return Ok(ProxyPolicy::System);
    };
    if raw.eq_ignore_ascii_case("system") {
        return Ok(ProxyPolicy::System);
    }
    if raw.eq_ignore_ascii_case("none") {
        return Ok(ProxyPolicy::None);
    }

    let Some(authority) = strip_prefix_ignore_ascii_case(raw, "http://") else {
        return Err(invalid_proxy(raw));
    };
    if authority.is_empty()
        || authority
            .chars()
            .any(|character| matches!(character, '/' | '?' | '#' | '@'))
    {
        return Err(invalid_proxy(raw));
    }

    let (host, port) = if let Some(inner) = authority.strip_prefix('[') {
        let end = inner.find(']').ok_or_else(|| invalid_proxy(raw))?;
        let host = &inner[..end];
        let rest = &inner[end + 1..];
        let port = rest.strip_prefix(':').ok_or_else(|| invalid_proxy(raw))?;
        (host, port)
    } else {
        let (host, port) = authority
            .rsplit_once(':')
            .ok_or_else(|| invalid_proxy(raw))?;
        if host.contains(':') {
            return Err(invalid_proxy(raw));
        }
        (host, port)
    };
    if host.is_empty()
        || host
            .chars()
            .any(|character| character.is_whitespace() || character.is_control())
    {
        return Err(invalid_proxy(raw));
    }
    // Only ASCII digits form a port: `+80`, `-1`, and whitespace are defects.
    if !port.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(invalid_proxy(raw));
    }
    let port: u16 = port.parse().map_err(|_| invalid_proxy(raw))?;
    if port == 0 {
        return Err(invalid_proxy(raw));
    }
    Ok(ProxyPolicy::Explicit {
        host: host.to_owned(),
        port,
    })
}

fn strip_prefix_ignore_ascii_case<'a>(value: &'a str, prefix: &str) -> Option<&'a str> {
    value
        .get(..prefix.len())
        .filter(|candidate| candidate.eq_ignore_ascii_case(prefix))
        .map(|_| &value[prefix.len()..])
}

fn invalid_proxy(raw: &str) -> AuthError {
    AuthError::config(format!(
        "OAuth2Proxy '{raw}' is invalid; expected 'system', 'none', or 'http://host:port'"
    ))
}

/// Validate `OAuth2RedirectUri`, returning the value to send as `redirect_uri`
/// and, for a private-use custom scheme, its normalized lowercase scheme.
///
/// A loopback `http://` URI keeps its existing grammar. Anything else is
/// parsed as the path-absolute private-use form `scheme:/path` (ADR 0009
/// decision 12).
fn validate_redirect(value: &str) -> Result<(String, Option<String>), AuthError> {
    if value.to_ascii_lowercase().starts_with("http://") {
        return Ok((validate_loopback_redirect(value)?, None));
    }
    let scheme = validate_custom_scheme_redirect(value)?;
    Ok((value.to_owned(), Some(scheme)))
}

/// The normalized scheme of a valid custom-scheme redirect, or `None` for a
/// loopback URI or an invalid value. The setup engine uses this to decide
/// whether a saved DSN needs a per-user scheme registration.
pub(crate) fn custom_scheme_of(value: &str) -> Option<String> {
    if value.to_ascii_lowercase().starts_with("http://") {
        return None;
    }
    validate_custom_scheme_redirect(value).ok()
}

/// Validate the path-absolute private-use form `scheme:/path`.
///
/// The scheme is `ALPHA *( ALPHA / DIGIT / "+" / "-" / "." )`, 2..=64 ASCII
/// characters, and case-insensitive; `http`, `https`, and `file` are reserved.
/// The path begins with `/`, has one or more non-empty segments, is preserved
/// exactly, and carries no authority, userinfo, port, query, fragment, or
/// non-ASCII character. The whole URI is at most 2048 bytes. The authority
/// form `scheme://host` is rejected.
fn validate_custom_scheme_redirect(value: &str) -> Result<String, AuthError> {
    if value.len() > 2048 {
        return Err(AuthError::config(
            "OAuth2RedirectUri must be at most 2048 bytes",
        ));
    }
    if !value.is_ascii() {
        return Err(AuthError::config(
            "OAuth2RedirectUri must contain only ASCII characters",
        ));
    }
    let Some((scheme, rest)) = value.split_once(':') else {
        return Err(AuthError::config(
            "OAuth2RedirectUri must be http on a loopback host or a private-use scheme:/path",
        ));
    };
    if scheme.len() < 2 || scheme.len() > 64 {
        return Err(AuthError::config(
            "OAuth2RedirectUri scheme must be 2 to 64 characters",
        ));
    }
    let mut characters = scheme.chars();
    let first = characters.next().expect("the scheme is non-empty");
    if !first.is_ascii_alphabetic()
        || !characters.all(|character| {
            character.is_ascii_alphanumeric() || matches!(character, '+' | '-' | '.')
        })
    {
        return Err(AuthError::config(
            "OAuth2RedirectUri scheme must match ALPHA *( ALPHA / DIGIT / \"+\" / \"-\" / \".\" )",
        ));
    }
    let normalized = scheme.to_ascii_lowercase();
    if matches!(normalized.as_str(), "http" | "https" | "file") {
        return Err(AuthError::config(
            "OAuth2RedirectUri must not use the reserved http, https, or file scheme",
        ));
    }
    if rest.contains('?') || rest.contains('#') {
        return Err(AuthError::config(
            "OAuth2RedirectUri must not have a query or fragment",
        ));
    }
    if !rest.starts_with('/') {
        return Err(AuthError::config(
            "OAuth2RedirectUri path must begin with '/'",
        ));
    }
    if rest.starts_with("//") {
        return Err(AuthError::config(
            "OAuth2RedirectUri must use the path-absolute form scheme:/path, not an authority",
        ));
    }
    let segments: Vec<&str> = rest.split('/').collect();
    if segments.len() < 2 || segments[1..].iter().any(|segment| segment.is_empty()) {
        return Err(AuthError::config(
            "OAuth2RedirectUri path must have one or more non-empty segments",
        ));
    }
    Ok(normalized)
}

/// Validate a loopback redirect: `http`, a loopback host, no query or
/// fragment, and a `/callback` default path.
fn validate_loopback_redirect(value: &str) -> Result<String, AuthError> {
    if value.contains('?') || value.contains('#') {
        return Err(AuthError::config(
            "OAuth2RedirectUri must not have a query or fragment",
        ));
    }
    if !value.to_ascii_lowercase().starts_with("http://") {
        return Err(AuthError::config(
            "OAuth2RedirectUri must use http on a loopback host",
        ));
    }
    let rest = &value["http://".len()..];
    let (authority, path) = match rest.find('/') {
        Some(index) => (&rest[..index], &rest[index..]),
        None => (rest, ""),
    };
    if authority.is_empty() || authority.contains('@') {
        return Err(AuthError::config(
            "OAuth2RedirectUri must name a loopback host",
        ));
    }
    let host = loopback_host(authority)?;
    if host.is_empty() {
        return Err(AuthError::config(
            "OAuth2RedirectUri must name a loopback host",
        ));
    }
    let path = if path.is_empty() { "/callback" } else { path };
    if !path.starts_with('/') {
        return Err(AuthError::config(
            "OAuth2RedirectUri path must start with '/'",
        ));
    }
    Ok(format!("http://{authority}{path}"))
}

/// Return the authority with its port removed after checking the host is a
/// loopback name. `[::1]`, `127.0.0.1`, and `localhost` are accepted.
fn loopback_host(authority: &str) -> Result<&str, AuthError> {
    let (host, port) = if let Some(inner) = authority.strip_prefix('[') {
        let end = inner
            .find(']')
            .ok_or_else(|| AuthError::config("OAuth2RedirectUri has an invalid IPv6 host"))?;
        let host = &authority[..end + 2];
        let rest = &inner[end + 1..];
        let port = match rest.strip_prefix(':') {
            Some(port) => Some(port),
            None if rest.is_empty() => None,
            None => {
                return Err(AuthError::config(
                    "OAuth2RedirectUri has an invalid authority",
                ));
            }
        };
        (host, port)
    } else {
        match authority.rsplit_once(':') {
            Some((host, port)) if !host.contains(':') => (host, Some(port)),
            Some(_) => {
                return Err(AuthError::config(
                    "OAuth2RedirectUri has an invalid authority",
                ));
            }
            None => (authority, None),
        }
    };
    if let Some(port) = port {
        port.parse::<u16>()
            .map_err(|_| AuthError::config("OAuth2RedirectUri has an invalid port"))?;
    }
    let loopback = host.eq_ignore_ascii_case("[::1]")
        || host.eq_ignore_ascii_case("localhost")
        || host == "127.0.0.1";
    if !loopback {
        return Err(AuthError::config(
            "OAuth2RedirectUri must name 127.0.0.1, [::1], or localhost",
        ));
    }
    Ok(host)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::oauth::cache::{CacheKey, TokenCache};
    use crate::oauth::http::HttpError;
    use crate::odbc::auth::{AcquisitionSeams, acquire_oauth2};

    fn cs(text: &str) -> ConnectionString {
        ConnectionString::parse(text).expect("connection string")
    }

    fn parse(text: &str) -> Result<OAuth2Config, AuthError> {
        OAuth2Config::parse(&cs(text))
    }

    /// A transport that fails the test if the engine makes any request.
    struct PanicTransport;

    impl crate::oauth::http::HttpTransport for PanicTransport {
        fn get_json(
            &self,
            _: &str,
            _: Duration,
        ) -> Result<crate::oauth::http::HttpResponse, HttpError> {
            panic!("a pre-acquired token must not make an HTTP request")
        }

        fn post_form(
            &self,
            _: &crate::oauth::http::FormRequest,
            _: Duration,
        ) -> Result<crate::oauth::http::HttpResponse, HttpError> {
            panic!("a pre-acquired token must not make an HTTP request")
        }
    }

    #[test]
    fn token_response_field_map_defaults_to_the_standard_names() {
        let fields = TokenResponseFields::from_provider(&OAuth2TokenResponseFields::default())
            .expect("defaults");
        assert_eq!(fields, TokenResponseFields::default());
        assert_eq!(fields.expiry_mode, ExpiryMode::RelativeSeconds);

        let relative = OAuth2TokenResponseFields {
            expiry_mode: OAuth2ExpiryMode::Oauth2ExpiryModeRelativeSeconds as i32,
            ..Default::default()
        };
        assert_eq!(
            TokenResponseFields::from_provider(&relative)
                .expect("relative")
                .expiry_mode,
            ExpiryMode::RelativeSeconds
        );
        let absolute = OAuth2TokenResponseFields {
            expiry_mode: OAuth2ExpiryMode::Oauth2ExpiryModeAbsoluteUnixSeconds as i32,
            ..Default::default()
        };
        assert_eq!(
            TokenResponseFields::from_provider(&absolute)
                .expect("absolute")
                .expiry_mode,
            ExpiryMode::AbsoluteUnixSeconds
        );
    }

    #[test]
    fn invalid_token_response_field_name_is_im001() {
        let over_length = "x".repeat(129);
        for name in [over_length.as_str(), "bad\u{1}name", "bad\u{7f}name"] {
            let provider = OAuth2TokenResponseFields {
                access_token: name.to_owned(),
                ..Default::default()
            };
            let error = TokenResponseFields::from_provider(&provider).expect_err(name);
            assert_eq!(error.sql_state, "IM001", "{name:?}");
            assert!(
                !error.message.contains(name),
                "diagnostics must not echo the name value: {}",
                error.message
            );
        }
    }

    #[test]
    fn reserved_or_duplicate_token_response_field_name_is_im001() {
        let reserved = OAuth2TokenResponseFields {
            access_token: "error".to_owned(),
            ..Default::default()
        };
        let error = TokenResponseFields::from_provider(&reserved).expect_err("reserved");
        assert_eq!(error.sql_state, "IM001");
        assert!(error.message.contains("access-token"), "{}", error.message);

        let duplicate = OAuth2TokenResponseFields {
            access_token: "duplicate_name".to_owned(),
            token_type: "duplicate_name".to_owned(),
            ..Default::default()
        };
        let error = TokenResponseFields::from_provider(&duplicate).expect_err("duplicate");
        assert_eq!(error.sql_state, "IM001");
        assert!(
            !error.message.contains("duplicate_name"),
            "diagnostics must not echo the name value: {}",
            error.message
        );
    }

    #[test]
    fn unknown_token_response_expiry_mode_is_im001() {
        let provider = OAuth2TokenResponseFields {
            expiry_mode: 99,
            ..Default::default()
        };
        let error = TokenResponseFields::from_provider(&provider).expect_err("unknown mode");
        assert_eq!(error.sql_state, "IM001");
    }

    #[test]
    fn preset_oidc_requires_an_issuer() {
        let error = parse("OAuth2Preset=oidc;OAuth2ClientId=client").expect_err("missing issuer");
        assert_eq!(error.sql_state, "IM001");

        let config = parse("OAuth2Preset=oidc;OAuth2Issuer=https://issuer;OAuth2ClientId=client")
            .expect("issuer supplied");
        assert_eq!(config.flow, Flow::AuthorizationCode);
    }

    #[test]
    fn preset_authorization_code_requires_endpoints_and_client_id() {
        for text in [
            "OAuth2Preset=authorization_code;OAuth2TokenEndpoint=https://t;OAuth2ClientId=c",
            "OAuth2Preset=authorization_code;OAuth2AuthorizationEndpoint=https://a;OAuth2ClientId=c",
            "OAuth2Preset=authorization_code;OAuth2AuthorizationEndpoint=https://a;OAuth2TokenEndpoint=https://t",
        ] {
            let error = parse(text).expect_err(text);
            assert_eq!(error.sql_state, "IM001", "{text}");
        }
        parse(
            "OAuth2Preset=authorization_code;OAuth2AuthorizationEndpoint=https://a;OAuth2TokenEndpoint=https://t;OAuth2ClientId=c",
        )
        .expect("all supplied");
    }

    #[test]
    fn preset_client_credentials_requires_token_endpoint_client_id_and_secret() {
        for text in [
            "OAuth2Preset=client_credentials;OAuth2ClientId=c;OAuth2ClientSecret=s",
            "OAuth2Preset=client_credentials;OAuth2TokenEndpoint=https://t;OAuth2ClientSecret=s",
            "OAuth2Preset=client_credentials;OAuth2TokenEndpoint=https://t;OAuth2ClientId=c",
        ] {
            let error = parse(text).expect_err(text);
            assert_eq!(error.sql_state, "IM001", "{text}");
        }
        let config = parse(
            "OAuth2Preset=client_credentials;OAuth2TokenEndpoint=https://t;OAuth2ClientId=c;OAuth2ClientSecret=s",
        )
        .expect("all supplied");
        assert_eq!(config.flow, Flow::ClientCredentials);
    }

    #[test]
    fn oauth2_flow_overrides_the_preset_flow() {
        let config = parse(
            "OAuth2Preset=client_credentials;OAuth2Flow=authorization_code;OAuth2Issuer=https://issuer;OAuth2ClientId=c",
        )
        .expect("flow override");
        assert_eq!(config.flow, Flow::AuthorizationCode);

        let config = parse(
            "OAuth2Preset=authorization_code;OAuth2Flow=client_credentials;OAuth2Issuer=https://issuer;OAuth2ClientId=c;OAuth2ClientSecret=s",
        )
        .expect("flow override");
        assert_eq!(config.flow, Flow::ClientCredentials);
    }

    #[test]
    fn unknown_preset_or_flow_is_im001() {
        for text in [
            "OAuth2Preset=vendor;OAuth2ClientId=c",
            "OAuth2Flow=implicit;OAuth2ClientId=c",
        ] {
            let error = parse(text).expect_err(text);
            assert_eq!(error.sql_state, "IM001", "{text}");
        }
    }

    #[test]
    fn device_code_is_a_valid_flow_and_preset() {
        let config = parse(
            "OAuth2Flow=device_code;OAuth2ClientId=c;OAuth2DeviceAuthorizationEndpoint=https://d;OAuth2TokenEndpoint=https://t",
        )
        .expect("device_code flow");
        assert_eq!(config.flow, Flow::DeviceCode);

        let config = parse(
            "OAuth2Preset=device_code;OAuth2ClientId=c;OAuth2DeviceAuthorizationEndpoint=https://d;OAuth2TokenEndpoint=https://t",
        )
        .expect("device_code preset");
        assert_eq!(config.flow, Flow::DeviceCode);
    }

    #[test]
    fn device_code_requires_device_and_token_endpoints_and_client_id() {
        for text in [
            "OAuth2Flow=device_code;OAuth2DeviceAuthorizationEndpoint=https://d;OAuth2TokenEndpoint=https://t",
            "OAuth2Flow=device_code;OAuth2ClientId=c;OAuth2TokenEndpoint=https://t",
            "OAuth2Flow=device_code;OAuth2ClientId=c;OAuth2DeviceAuthorizationEndpoint=https://d",
        ] {
            let error = parse(text).expect_err(text);
            assert_eq!(error.sql_state, "IM001", "{text}");
        }

        // Discovery supplies an absent endpoint.
        parse("OAuth2Flow=device_code;OAuth2ClientId=c;OAuth2Issuer=https://issuer")
            .expect("discovery supplies both endpoints");
    }

    #[test]
    fn device_code_rejects_a_configured_client_secret() {
        let error = parse(
            "OAuth2Flow=device_code;OAuth2ClientId=c;OAuth2ClientSecret=s;OAuth2DeviceAuthorizationEndpoint=https://d;OAuth2TokenEndpoint=https://t",
        )
        .expect_err("a public client only");
        assert_eq!(error.sql_state, "IM001");
    }

    #[test]
    fn device_code_accepts_an_explicit_device_authorization_endpoint() {
        let config = parse(
            "OAuth2Flow=device_code;OAuth2ClientId=c;OAuth2DeviceAuthorizationEndpoint=https://device.example/device;OAuth2TokenEndpoint=https://token.example/token;OAuth2Issuer=https://issuer.example",
        )
        .expect("explicit device endpoint");
        assert_eq!(
            config.device_authorization_endpoint.as_deref(),
            Some("https://device.example/device")
        );
        assert_eq!(
            config.token_endpoint.as_deref(),
            Some("https://token.example/token")
        );
    }

    #[test]
    fn device_code_bad_device_endpoint_is_im001() {
        for endpoint in ["http://device.example/device", "device.example/device"] {
            let text = format!(
                "OAuth2Flow=device_code;OAuth2ClientId=c;OAuth2DeviceAuthorizationEndpoint={endpoint};OAuth2TokenEndpoint=https://token.example/token"
            );
            let error = parse(&text).expect_err(&text);
            assert_eq!(error.sql_state, "IM001", "{endpoint}");
        }
    }

    #[test]
    fn device_code_ignores_the_redirect_uri() {
        // A value the other flows reject is ignored, not validated, here.
        let config = parse(
            "OAuth2Flow=device_code;OAuth2ClientId=c;OAuth2DeviceAuthorizationEndpoint=https://d;OAuth2TokenEndpoint=https://t;OAuth2RedirectUri=https://example.com/not-loopback",
        )
        .expect("the redirect URI does not apply");
        assert_eq!(config.flow, Flow::DeviceCode);
    }

    #[test]
    fn endpoints_must_be_https() {
        for text in [
            "OAuth2AccessToken=t;OAuth2AuthorizationEndpoint=http://issuer/authorize",
            "OAuth2AccessToken=t;OAuth2TokenEndpoint=http://issuer/token",
        ] {
            let error = parse(text).expect_err(text);
            assert_eq!(error.sql_state, "IM001", "{text}");
        }
        parse("OAuth2AccessToken=t;OAuth2TokenEndpoint=https://issuer/token").expect("https");
    }

    #[test]
    fn non_https_discovery_url_is_im001() {
        // Validated whenever present, including with a literal pre-acquired
        // token that short-circuits discovery (fail closed).
        for text in [
            "OAuth2AccessToken=t;OAuth2DiscoveryUrl=http://issuer/.well-known/openid-configuration",
            "OAuth2Preset=client_credentials;OAuth2ClientId=c;OAuth2ClientSecret=s;OAuth2DiscoveryUrl=http://issuer/.well-known/openid-configuration",
        ] {
            let error = parse(text).expect_err(text);
            assert_eq!(error.sql_state, "IM001", "{text}");
        }
        let config = parse("OAuth2AccessToken=t;OAuth2DiscoveryUrl=https://issuer/oidc-config")
            .expect("https discovery URL");
        assert_eq!(
            config.discovery_url.as_deref(),
            Some("https://issuer/oidc-config")
        );
    }

    #[test]
    fn non_https_endpoint_diagnostic_names_the_connection_string_key() {
        for (text, key) in [
            (
                "OAuth2AccessToken=t;OAuth2DiscoveryUrl=http://issuer/config",
                "OAuth2DiscoveryUrl",
            ),
            (
                "OAuth2AccessToken=t;OAuth2AuthorizationEndpoint=http://issuer/authorize",
                "OAuth2AuthorizationEndpoint",
            ),
            (
                "OAuth2AccessToken=t;OAuth2TokenEndpoint=http://issuer/token",
                "OAuth2TokenEndpoint",
            ),
            (
                "OAuth2AccessToken=t;OAuth2DeviceAuthorizationEndpoint=http://issuer/device",
                "OAuth2DeviceAuthorizationEndpoint",
            ),
        ] {
            let error = parse(text).expect_err(text);
            assert_eq!(error.sql_state, "IM001", "{text}");
            assert!(error.message.contains(key), "{}", error.message);
        }
    }

    #[test]
    fn discovery_url_is_a_discovery_point_for_presets() {
        // `oidc` accepts a discovery URL instead of an issuer.
        let config = parse(
            "OAuth2Preset=oidc;OAuth2DiscoveryUrl=https://issuer/oidc-config;OAuth2ClientId=c",
        )
        .expect("a discovery URL supplies the endpoints");
        assert!(config.has_discovery_point());
        assert_eq!(config.issuer, None);

        // Any endpoint requirement is satisfiable from the discovery URL.
        parse(
            "OAuth2Preset=client_credentials;OAuth2DiscoveryUrl=https://issuer/oidc-config;OAuth2ClientId=c;OAuth2ClientSecret=s",
        )
        .expect("client credentials discovers the token endpoint");
        parse("OAuth2Preset=oidc;OAuth2ClientId=c").expect_err("no discovery point");
    }

    #[test]
    fn discovery_url_is_validated_without_a_token_request() {
        // With a literal access token the engine makes no request, but a bad
        // discovery URL is still a host configuration defect (fail closed).
        let config = parse("OAuth2AccessToken=t").expect("literal token");
        assert!(config.has_pre_acquired_access_token());
        let error = parse("OAuth2AccessToken=t;OAuth2DiscoveryUrl=http://issuer/config")
            .expect_err("non-https discovery URL");
        assert_eq!(error.sql_state, "IM001");
    }

    #[test]
    fn redirect_must_be_http_loopback_without_query_or_fragment() {
        for text in [
            "OAuth2AccessToken=t;OAuth2RedirectUri=https://127.0.0.1/callback",
            "OAuth2AccessToken=t;OAuth2RedirectUri=http://example.com/callback",
            "OAuth2AccessToken=t;OAuth2RedirectUri=http://127.0.0.1/callback?x=1",
            "OAuth2AccessToken=t;OAuth2RedirectUri=http://127.0.0.1/callback#fragment",
        ] {
            let error = parse(text).expect_err(text);
            assert_eq!(error.sql_state, "IM001", "{text}");
        }
        for text in [
            "OAuth2AccessToken=t;OAuth2RedirectUri=http://127.0.0.1:1234/callback",
            "OAuth2AccessToken=t;OAuth2RedirectUri=http://[::1]:1234/callback",
            "OAuth2AccessToken=t;OAuth2RedirectUri=http://localhost/callback",
        ] {
            parse(text).expect(text);
        }
    }

    #[test]
    fn redirect_defaults_to_ephemeral_loopback_callback() {
        let config = parse("OAuth2AccessToken=t").expect("default redirect");
        assert_eq!(config.redirect_uri, DEFAULT_REDIRECT_URI);
        assert!(config.redirect_uri.starts_with("http://127.0.0.1:0/"));
        assert!(config.redirect_uri.ends_with("/callback"));

        // An explicit redirect without a path gets the default path.
        let config =
            parse("OAuth2AccessToken=t;OAuth2RedirectUri=http://127.0.0.1").expect("path default");
        assert_eq!(config.redirect_uri, "http://127.0.0.1/callback");
    }

    #[test]
    fn timeouts_must_be_positive_integers() {
        for text in [
            "OAuth2AccessToken=t;OAuth2HttpTimeoutMs=0",
            "OAuth2AccessToken=t;OAuth2HttpTimeoutMs=-1",
            "OAuth2AccessToken=t;OAuth2HttpTimeoutMs=soon",
            "OAuth2AccessToken=t;OAuth2InteractiveTimeoutMs=0",
            "OAuth2AccessToken=t;OAuth2InteractiveTimeoutMs=-1",
            "OAuth2AccessToken=t;OAuth2InteractiveTimeoutMs=soon",
        ] {
            let error = parse(text).expect_err(text);
            assert_eq!(error.sql_state, "IM001", "{text}");
        }

        let config = parse("OAuth2AccessToken=t").expect("defaults");
        assert_eq!(
            config.http_timeout,
            Duration::from_millis(DEFAULT_HTTP_TIMEOUT_MS)
        );
        assert_eq!(
            config.interactive_timeout,
            Duration::from_millis(DEFAULT_INTERACTIVE_TIMEOUT_MS)
        );

        let config =
            parse("OAuth2AccessToken=t;OAuth2HttpTimeoutMs=1500;OAuth2InteractiveTimeoutMs=2500")
                .expect("explicit");
        assert_eq!(config.http_timeout, Duration::from_millis(1500));
        assert_eq!(config.interactive_timeout, Duration::from_millis(2500));
    }

    #[test]
    fn client_auth_defaults_to_basic_and_accepts_post() {
        let config = parse("OAuth2AccessToken=t").expect("default");
        assert_eq!(config.client_auth, ClientAuth::Basic);

        let config = parse("OAuth2AccessToken=t;OAuth2ClientAuth=post").expect("post");
        assert_eq!(config.client_auth, ClientAuth::Post);

        let config = parse("OAuth2AccessToken=t;OAuth2ClientAuth=BASIC").expect("basic");
        assert_eq!(config.client_auth, ClientAuth::Basic);

        let error =
            parse("OAuth2AccessToken=t;OAuth2ClientAuth=digest").expect_err("unknown client auth");
        assert_eq!(error.sql_state, "IM001");
    }

    #[test]
    fn pre_acquired_access_token_requires_no_issuer_endpoints_or_client_id() {
        let config = parse("OAuth2AccessToken=token").expect("token source");
        assert!(config.has_pre_acquired_access_token());
        assert_eq!(config.issuer, None);
        assert_eq!(config.authorization_endpoint, None);
        assert_eq!(config.token_endpoint, None);
        assert_eq!(config.client_id, None);

        // The acquisition path short-circuits before discovery or a token
        // request; a transport that panics proves no network call happens.
        let cache = TokenCache::new();
        let resolved = acquire_oauth2(
            &config,
            &PanicTransport,
            &cache,
            0,
            None,
            false,
            AcquisitionSeams {
                interactive: None,
                device: None,
                cancel: None,
            },
        )
        .expect("pre-acquired token");
        match resolved.auth {
            crate::odbc::auth::ResolvedAuth::OAuth2 {
                expires_at_unix_seconds,
                ..
            } => assert_eq!(expires_at_unix_seconds, 0),
            other => panic!("expected OAuth2, got {other:?}"),
        }
    }

    #[test]
    fn proxy_defaults_to_system_and_accepts_none_and_explicit_http() {
        assert_eq!(
            parse("OAuth2AccessToken=t")
                .expect("absent")
                .http_policy
                .proxy,
            ProxyPolicy::System
        );
        assert_eq!(
            parse("OAuth2AccessToken=t;OAuth2Proxy=")
                .expect("empty")
                .http_policy
                .proxy,
            ProxyPolicy::System
        );
        assert_eq!(
            parse("OAuth2AccessToken=t;OAuth2Proxy=system")
                .expect("system")
                .http_policy
                .proxy,
            ProxyPolicy::System
        );
        assert_eq!(
            parse("OAuth2AccessToken=t;OAuth2Proxy=SYSTEM")
                .expect("system is case-insensitive")
                .http_policy
                .proxy,
            ProxyPolicy::System
        );
        assert_eq!(
            parse("OAuth2AccessToken=t;OAuth2Proxy=none")
                .expect("none")
                .http_policy
                .proxy,
            ProxyPolicy::None
        );

        let http =
            parse("OAuth2AccessToken=t;OAuth2Proxy=http://proxy.example:3128").expect("http proxy");
        assert_eq!(
            http.http_policy.proxy,
            ProxyPolicy::Explicit {
                host: "proxy.example".to_owned(),
                port: 3128,
            }
        );
        assert_eq!(http.http_policy.tls, TlsPolicy::System);

        let scheme_case = parse("OAuth2AccessToken=t;OAuth2Proxy=HTTP://Proxy.Example:443")
            .expect("scheme is case-insensitive");
        assert_eq!(
            scheme_case.http_policy.proxy,
            ProxyPolicy::Explicit {
                host: "Proxy.Example".to_owned(),
                port: 443,
            }
        );

        let ipv6 =
            parse("OAuth2AccessToken=t;OAuth2Proxy=http://[::1]:8080").expect("bracketed IPv6");
        assert_eq!(
            ipv6.http_policy.proxy,
            ProxyPolicy::Explicit {
                host: "::1".to_owned(),
                port: 8080,
            }
        );
    }

    #[test]
    fn proxy_requires_a_valid_port_and_rejects_userinfo_path_query_fragment() {
        for value in [
            "http://proxy.example",
            "http://proxy.example:",
            "http://proxy.example:0",
            "http://proxy.example:65536",
            "http://proxy.example:abc",
            "http://proxy.example:+80",
            "http://proxy.example:-1",
            "http://user:pass@proxy.example:80",
            "http://proxy.example:80/",
            "http://proxy.example:80/path",
            "http://proxy.example:80?x=1",
            "http://proxy.example:80#fragment",
            "http://[::1]",
        ] {
            let text = format!("OAuth2AccessToken=t;OAuth2Proxy={value}");
            let error = parse(&text).expect_err(value);
            assert_eq!(error.sql_state, "IM001", "{value}");
        }
    }

    #[test]
    fn unknown_proxy_value_is_im001() {
        for value in [
            "proxy.example:3128",
            "socks5://proxy.example:1080",
            "auto",
            "direct",
            "http://",
            "http://:80",
        ] {
            let text = format!("OAuth2AccessToken=t;OAuth2Proxy={value}");
            let error = parse(&text).expect_err(value);
            assert_eq!(error.sql_state, "IM001", "{value}");
        }
    }

    #[test]
    fn https_proxy_is_im001() {
        for value in ["https://127.0.0.1:3128", "HTTPS://proxy.example:443"] {
            let text = format!("OAuth2AccessToken=t;OAuth2Proxy={value}");
            let error = parse(&text).expect_err(value);
            assert_eq!(error.sql_state, "IM001", "{value}");
        }
    }

    #[test]
    fn system_trust_is_the_only_tls_policy() {
        for text in [
            "OAuth2AccessToken=t",
            "OAuth2AccessToken=t;OAuth2Proxy=http://127.0.0.1:3128",
            "OAuth2Preset=client_credentials;OAuth2TokenEndpoint=https://t;OAuth2ClientId=c;OAuth2ClientSecret=s",
        ] {
            let config = parse(text).expect(text);
            assert_eq!(config.http_policy.tls, TlsPolicy::System, "{text}");
        }
    }

    #[test]
    fn proxy_is_validated_without_an_http_request() {
        // A pre-acquired token would connect without any request, so a bad
        // proxy value must fail during configuration parse.
        for value in ["https://127.0.0.1:3128", "http://h:+80", "socks5://h:1"] {
            let text = format!("OAuth2AccessToken=t;OAuth2Proxy={value}");
            let error = parse(&text).expect_err(value);
            assert_eq!(error.sql_state, "IM001", "{value}");
        }
    }

    fn partition_key(config: &OAuth2Config) -> CacheKey {
        CacheKey::new(
            config
                .issuer
                .as_deref()
                .or(config.token_endpoint.as_deref())
                .unwrap_or_default(),
            config.client_id.as_deref().unwrap_or_default(),
            config.scope.as_deref().unwrap_or_default(),
            config.flow,
            config.client_secret.as_ref(),
            None,
        )
    }

    #[test]
    fn proxy_does_not_change_the_cache_partition_key() {
        let base = "OAuth2Preset=client_credentials;OAuth2TokenEndpoint=https://t;OAuth2ClientId=c;OAuth2ClientSecret=s";
        let without = parse(base).expect("no proxy");
        let with = parse(&format!("{base};OAuth2Proxy=http://127.0.0.1:3128")).expect("proxy");
        assert_eq!(partition_key(&without), partition_key(&with));
    }

    #[test]
    fn supplied_ca_keys_are_im001_and_name_the_system_store() {
        for extra in [
            "OAuth2CaFile=C:/does-not-exist.pem",
            "OAuth2CaCert=not-a-certificate",
            "OAuth2CaFile=C:/does-not-exist.pem;OAuth2CaCert=not-a-certificate",
        ] {
            let text = format!("OAuth2AccessToken=pre-acquired;{extra}");
            let error = parse(&text).expect_err(extra);
            assert_eq!(error.sql_state, "IM001", "{extra}");
            assert!(
                error.message.contains("system trust store"),
                "{extra}: {}",
                error.message
            );
        }
    }

    #[test]
    fn pre_acquired_tokens_are_literal_only() {
        // A leftover file/env key is not a token source and is never read: the
        // path below does not exist, so a file branch would be IM001.
        let config = parse(
            "OAuth2Preset=client_credentials;OAuth2TokenEndpoint=https://t;OAuth2ClientId=c;OAuth2ClientSecret=s;OAuth2AccessTokenFile=missing.txt;OAuth2RefreshTokenEnv=FLEX_ODBC_UNSET_TOKEN",
        )
        .expect("no literal token");
        assert!(config.access_token.is_none());
        assert!(config.refresh_token.is_none());

        // An empty literal counts as absent.
        let config = parse(
            "OAuth2Preset=client_credentials;OAuth2TokenEndpoint=https://t;OAuth2ClientId=c;OAuth2ClientSecret=s;OAuth2AccessToken=;OAuth2RefreshToken=",
        )
        .expect("empty literals");
        assert!(config.access_token.is_none());
        assert!(config.refresh_token.is_none());

        // The literal wins even when a stale file/env key is also present.
        let config = parse(
            "OAuth2AccessToken=literal;OAuth2AccessTokenFile=missing.txt;OAuth2AccessTokenEnv=FLEX_ODBC_UNSET_TOKEN",
        )
        .expect("literal token");
        assert_eq!(
            config.access_token.as_ref().expect("access token").expose(),
            "literal"
        );
    }

    #[test]
    fn pre_acquired_refresh_token_requires_a_token_endpoint_and_client_id() {
        let config =
            parse("OAuth2RefreshToken=r;OAuth2TokenEndpoint=https://issuer/token;OAuth2ClientId=c")
                .expect("silent refresh");

        // A confidential client may also carry a secret.
        parse(
            "OAuth2RefreshToken=r;OAuth2TokenEndpoint=https://issuer/token;OAuth2ClientId=c;OAuth2ClientSecret=s",
        )
        .expect("confidential client");

        for text in [
            "OAuth2RefreshToken=r;OAuth2ClientId=c",
            "OAuth2RefreshToken=r;OAuth2TokenEndpoint=https://issuer/token",
        ] {
            let error = parse(text).expect_err(text);
            assert_eq!(error.sql_state, "IM001", "{text}");
        }

        // The refresh token is the only acquisition source; the flow is not
        // authorization code, so no authorization endpoint is required.
        assert_eq!(config.flow, Flow::AuthorizationCode);
    }

    #[test]
    fn custom_scheme_redirect_accepts_path_absolute_private_scheme() {
        for (text, scheme) in [
            ("myapp:/callback", "myapp"),
            ("com.example.app:/oauth2redirect", "com.example.app"),
            ("my-app+1:/cb", "my-app+1"),
            ("MyApp:/Cb", "myapp"),
        ] {
            let config =
                parse(&format!("OAuth2AccessToken=t;OAuth2RedirectUri={text}")).expect(text);
            assert_eq!(config.custom_scheme.as_deref(), Some(scheme), "{text}");
            // The configured spelling is sent verbatim to the authorization
            // server; only the channel identity is lowercased.
            assert_eq!(config.redirect_uri, text, "{text}");
        }
    }

    #[test]
    fn custom_scheme_redirect_rejects_authority_reserved_and_malformed_forms() {
        let over_long_uri = format!("myapp:/{}", "a".repeat(2048));
        let over_long_scheme = format!("{}:/cb", "a".repeat(65));
        for text in [
            "myapp://callback".to_owned(),
            "myapp:/callback?x=1".to_owned(),
            "myapp:/callback#fragment".to_owned(),
            "http:/cb".to_owned(),
            "https:/cb".to_owned(),
            "file:/cb".to_owned(),
            "m:/cb".to_owned(),
            "myapp:/callb\u{e4}ck".to_owned(),
            "myapp:".to_owned(),
            "myapp:/".to_owned(),
            "myapp:/a//b".to_owned(),
            over_long_uri,
            over_long_scheme,
        ] {
            let error =
                parse(&format!("OAuth2AccessToken=t;OAuth2RedirectUri={text}")).expect_err(&text);
            assert_eq!(error.sql_state, "IM001", "{text}");
        }
    }

    #[test]
    fn loopback_default_and_grammar_are_unchanged_with_custom_schemes() {
        let config = parse("OAuth2AccessToken=t").expect("default redirect");
        assert_eq!(config.redirect_uri, DEFAULT_REDIRECT_URI);
        assert_eq!(config.custom_scheme, None);

        for text in [
            "http://127.0.0.1:1234/callback",
            "http://localhost/callback",
            "http://[::1]:1234/callback",
        ] {
            let config =
                parse(&format!("OAuth2AccessToken=t;OAuth2RedirectUri={text}")).expect("loopback");
            assert_eq!(config.custom_scheme, None, "{text}");
        }
        for text in ["https://127.0.0.1/callback", "http://example.com/callback"] {
            let error =
                parse(&format!("OAuth2AccessToken=t;OAuth2RedirectUri={text}")).expect_err(text);
            assert_eq!(error.sql_state, "IM001", "{text}");
        }
    }

    #[test]
    fn custom_scheme_is_ignored_for_client_credentials_and_device_code() {
        // A value the authorization-code flow rejects is ignored, not
        // validated, by the flows that make no redirect request.
        parse(
            "OAuth2Preset=client_credentials;OAuth2TokenEndpoint=https://t;OAuth2ClientId=c;OAuth2ClientSecret=s;OAuth2RedirectUri=myapp://callback",
        )
        .expect("client credentials ignore the redirect URI");

        parse(
            "OAuth2Flow=device_code;OAuth2ClientId=c;OAuth2DeviceAuthorizationEndpoint=https://d;OAuth2TokenEndpoint=https://t;OAuth2RedirectUri=myapp://callback",
        )
        .expect("device code ignores the redirect URI");
    }

    #[cfg(windows)]
    #[test]
    fn custom_scheme_redirect_requires_a_matching_per_user_registration() {
        use crate::setup_engine::scheme;

        struct Root(String);
        impl Drop for Root {
            fn drop(&mut self) {
                let _ = crate::platform::registry::delete(
                    crate::platform::registry::Root::CurrentUser,
                    &self.0,
                );
                // SAFETY: the crate's tests run with `--test-threads=1`.
                unsafe { std::env::remove_var(scheme::SCHEME_ROOT_ENV) };
            }
        }

        let root = format!(
            "Software\\flex-odbc-tests\\config-scheme-{}",
            std::process::id()
        );
        // SAFETY: the crate's tests run with `--test-threads=1`.
        unsafe { std::env::set_var(scheme::SCHEME_ROOT_ENV, &root) };
        let _root = Root(root);

        let error = crate::oauth::scheme::check_registration("myapp").expect_err("missing");
        assert_eq!(error.sql_state, "IM001");

        scheme::register("myapp").expect("register the driver helper");
        crate::oauth::scheme::check_registration("myapp").expect("the driver helper is accepted");

        // Another application's command is rejected before any launch.
        let scheme_root = std::env::var(scheme::SCHEME_ROOT_ENV).expect("root");
        let other_key = format!("{scheme_root}\\other");
        let key = crate::platform::registry::create(
            crate::platform::registry::Root::CurrentUser,
            &other_key,
        )
        .expect("foreign scheme key");
        crate::platform::registry::write_string(&key, "", "URL:other")
            .expect("foreign URL protocol");
        crate::platform::registry::write_string(&key, "URL Protocol", "")
            .expect("foreign URL Protocol");
        let command_key = format!("{other_key}\\shell\\open\\command");
        let key = crate::platform::registry::create(
            crate::platform::registry::Root::CurrentUser,
            &command_key,
        )
        .expect("foreign command key");
        crate::platform::registry::write_string(&key, "", r#""C:\Other\other.exe" "%1""#)
            .expect("foreign command");
        let error = crate::oauth::scheme::check_registration("other").expect_err("foreign");
        assert_eq!(error.sql_state, "IM001");
    }
}
