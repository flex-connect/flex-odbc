//! The OAuth2 configuration surface (ADR 0009 decision 5).
//!
//! The sidecar is the admin-configured source of truth for OAuth2 provider and
//! client configuration: endpoints, discovery, issuer, client id, flow, client
//! authentication, scope, redirect URI, and timeouts come from
//! `AuthConfigResponse.oauth2`. The host-side keys are `OAuth2ClientSecret`,
//! `OAuth2AccessToken`, `OAuth2RefreshToken`, `OAuth2Proxy`, and `UID`. A
//! pre-acquired access token makes the family satisfiable without an issuer, an
//! endpoint, or a client id.

use std::time::Duration;

use flex_odbc_proto::{
    OAuth2ClientAuth, OAuth2ExpiryMode, OAuth2Flow, OAuth2Provider, OAuth2TokenResponseFields,
};

use crate::auth_error::AuthError;
use crate::oauth::http::{HttpPolicy, ProxyPolicy, TlsPolicy};
use crate::secret::{Secret, resolve_token_source};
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
            ("access-token", self.access_token.as_str()),
            ("token-type", self.token_type.as_str()),
            ("expires-in", self.expires_in.as_str()),
            ("refresh-token", self.refresh_token.as_str()),
            ("scope", self.scope.as_str()),
        ];
        for (category, name) in names {
            validate_field_name(category, name)?;
        }
        // The RFC 6749 §5.1 default names, in the same slot order as `names`,
        // plus the OpenID Connect ID-token name, which no slot may read.
        const RESERVED_NAMES: [&str; 6] = [
            "access_token",
            "token_type",
            "expires_in",
            "refresh_token",
            "scope",
            "id_token",
        ];
        for (index, (category, name)) in names.iter().enumerate() {
            if *name == "error" {
                return Err(AuthError::config(format!(
                    "the sidecar token-response {category} field name is reserved for the OAuth error object"
                )));
            }
            if names[index + 1..].iter().any(|(_, other)| *other == *name) {
                return Err(AuthError::config(format!(
                    "the sidecar token-response {category} field name duplicates another effective name"
                )));
            }
            for (other_index, reserved_name) in RESERVED_NAMES.iter().enumerate() {
                if index != other_index && *name == *reserved_name {
                    return Err(AuthError::config(format!(
                        "the sidecar token-response {category} field name reuses a reserved token-response field name"
                    )));
                }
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
    /// Build and validate the OAuth2 configuration from the sidecar provider
    /// message and the host-side connection-string keys.
    ///
    /// The sidecar is the only source of provider and client configuration;
    /// the host-side keys are `OAuth2ClientSecret`, `OAuth2AccessToken`,
    /// `OAuth2RefreshToken`, `OAuth2Proxy`, and `UID`. Every provided provider
    /// value is validated fail-closed as `IM001`, even when a literal access
    /// token means no request is made.
    pub(crate) fn from_provider(
        provider: &OAuth2Provider,
        connection_string: &ConnectionString,
    ) -> Result<Self, AuthError> {
        let flow = parse_provider_flow(provider.default_flow)?;
        validate_provider_flows(&provider.flows, flow)?;
        let client_auth = parse_provider_client_auth(provider.client_auth)?;
        let http_timeout = provider_timeout(provider.http_timeout_ms, DEFAULT_HTTP_TIMEOUT_MS);
        let interactive_timeout = provider_timeout(
            provider.interactive_timeout_ms,
            DEFAULT_INTERACTIVE_TIMEOUT_MS,
        );

        let http_policy = HttpPolicy {
            tls: TlsPolicy::System,
            proxy: parse_proxy(connection_string)?,
        };

        let access_token = resolve_token_source(connection_string, "OAuth2AccessToken");
        let refresh_token = resolve_token_source(connection_string, "OAuth2RefreshToken");

        let issuer = non_empty(&provider.issuer).map(str::to_owned);
        let discovery_url = non_empty(&provider.discovery_url).map(str::to_owned);
        let authorization_endpoint = non_empty(&provider.authorization_endpoint).map(str::to_owned);
        let token_endpoint = non_empty(&provider.token_endpoint).map(str::to_owned);
        let device_authorization_endpoint =
            non_empty(&provider.device_authorization_endpoint).map(str::to_owned);
        for (field, endpoint) in [
            ("discovery_url", &discovery_url),
            ("authorization_endpoint", &authorization_endpoint),
            ("token_endpoint", &token_endpoint),
            (
                "device_authorization_endpoint",
                &device_authorization_endpoint,
            ),
        ] {
            if let Some(endpoint) = endpoint {
                validate_endpoint(field, endpoint)?;
            }
        }

        // Only the authorization-code flow reads the provider `redirect_uri`.
        // The client-credentials and device-code flows ignore it: they make no
        // redirect request, so a non-loopback value is neither validated nor
        // normalized there.
        let redirect_uri = match non_empty(&provider.redirect_uri) {
            Some(value) if flow == Flow::AuthorizationCode => validate_redirect(value)?,
            Some(value) => value.to_owned(),
            None => DEFAULT_REDIRECT_URI.to_owned(),
        };

        let client_id = non_empty(&provider.default_client_id).map(str::to_owned);
        let client_secret = value(connection_string, "OAuth2ClientSecret")
            .map(|value| Secret::new(value.to_owned()));
        let scope = non_empty(&provider.default_scope).map(str::to_owned);

        let absent = OAuth2TokenResponseFields::default();
        let fields = provider.token_response_fields.as_ref().unwrap_or(&absent);
        let token_response_fields = TokenResponseFields::from_provider(fields)?;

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
            access_token,
            refresh_token,
            http_timeout,
            interactive_timeout,
            http_policy,
            token_response_fields,
        };
        config.validate()?;
        Ok(config)
    }

    /// Whether a pre-acquired access token short-circuits discovery and
    /// acquisition.
    pub(crate) fn has_pre_acquired_access_token(&self) -> bool {
        self.access_token.is_some()
    }

    /// Whether a configured discovery point can supply absent endpoints: an
    /// explicit discovery URL or an issuer.
    pub(crate) fn has_discovery_point(&self) -> bool {
        self.discovery_url.is_some() || self.issuer.is_some()
    }

    fn validate(&self) -> Result<(), AuthError> {
        // The device-code flow is public-client-only; the prohibition applies
        // even when a literal access token short-circuits the flow.
        if self.flow == Flow::DeviceCode && self.client_secret.is_some() {
            return Err(AuthError::config(
                "the device_code flow supports only a public client; OAuth2ClientSecret must not be set",
            ));
        }
        if self.has_pre_acquired_access_token() {
            // A pre-acquired token skips discovery and acquisition, so the
            // issuer, endpoints, and client id are not required (decision 5).
            return Ok(());
        }
        if self.refresh_token.is_some() {
            // A silent refresh needs the token endpoint and the client identity.
            self.require_client_id()?;
            self.require_token_endpoint()?;
            return Ok(());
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
            return Err(AuthError::config(
                "the OAuth2 flow requires the sidecar provider default_client_id",
            ));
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
                "the authorization-code flow requires the sidecar provider authorization_endpoint, issuer, or discovery_url",
            ));
        }
        Ok(())
    }

    fn require_token_endpoint(&self) -> Result<(), AuthError> {
        if self.token_endpoint.is_none() && !self.has_discovery_point() {
            return Err(AuthError::config(
                "the OAuth2 flow requires the sidecar provider token_endpoint, issuer, or discovery_url",
            ));
        }
        Ok(())
    }

    fn require_device_authorization_endpoint(&self) -> Result<(), AuthError> {
        if self.device_authorization_endpoint.is_none() && !self.has_discovery_point() {
            return Err(AuthError::config(
                "the device_code flow requires the sidecar provider device_authorization_endpoint, issuer, or discovery_url",
            ));
        }
        Ok(())
    }
}

fn non_empty(value: &str) -> Option<&str> {
    if value.is_empty() { None } else { Some(value) }
}

fn parse_provider_flow(raw: i32) -> Result<Flow, AuthError> {
    match OAuth2Flow::try_from(raw) {
        Ok(OAuth2Flow::Oauth2FlowUnspecified | OAuth2Flow::Oauth2FlowAuthorizationCode) => {
            Ok(Flow::AuthorizationCode)
        }
        Ok(OAuth2Flow::Oauth2FlowClientCredentials) => Ok(Flow::ClientCredentials),
        Ok(OAuth2Flow::Oauth2FlowDeviceCode) => Ok(Flow::DeviceCode),
        Err(_) => Err(AuthError::config(
            "the sidecar provider default_flow is not a known OAuth2 flow",
        )),
    }
}

fn validate_provider_flows(raw: &[i32], default_flow: Flow) -> Result<(), AuthError> {
    if raw.is_empty() {
        return Ok(());
    }
    let mut listed = Vec::with_capacity(raw.len());
    for value in raw {
        let flow = match OAuth2Flow::try_from(*value) {
            Ok(OAuth2Flow::Oauth2FlowAuthorizationCode) => Flow::AuthorizationCode,
            Ok(OAuth2Flow::Oauth2FlowClientCredentials) => Flow::ClientCredentials,
            Ok(OAuth2Flow::Oauth2FlowDeviceCode) => Flow::DeviceCode,
            Ok(OAuth2Flow::Oauth2FlowUnspecified) | Err(_) => {
                return Err(AuthError::config(
                    "the sidecar provider flows list contains an unknown or unspecified flow",
                ));
            }
        };
        listed.push(flow);
    }
    if !listed.contains(&default_flow) {
        return Err(AuthError::config(
            "the sidecar provider flows list omits the effective default flow",
        ));
    }
    Ok(())
}

fn parse_provider_client_auth(raw: i32) -> Result<ClientAuth, AuthError> {
    match OAuth2ClientAuth::try_from(raw) {
        Ok(
            OAuth2ClientAuth::Oauth2ClientAuthUnspecified | OAuth2ClientAuth::Oauth2ClientAuthBasic,
        ) => Ok(ClientAuth::Basic),
        Ok(OAuth2ClientAuth::Oauth2ClientAuthPost) => Ok(ClientAuth::Post),
        Err(_) => Err(AuthError::config(
            "the sidecar provider client_auth is not a known value",
        )),
    }
}

fn provider_timeout(raw: u64, default_ms: u64) -> Duration {
    Duration::from_millis(if raw == 0 { default_ms } else { raw })
}

fn value<'a>(connection_string: &'a ConnectionString, key: &str) -> Option<&'a str> {
    connection_string.get(key).filter(|value| !value.is_empty())
}

/// Validate a provider endpoint or discovery URL: an absolute `https` URL with
/// a non-empty host, no userinfo, and no fragment. The scheme is
/// case-insensitive, the port defaults to 443, and a query is preserved as part
/// of the request target.
fn validate_endpoint(field: &str, endpoint: &str) -> Result<(), AuthError> {
    let Some(rest) = strip_prefix_ignore_ascii_case(endpoint, "https://") else {
        return Err(AuthError::config(format!(
            "the sidecar provider {field} must be an absolute https URL"
        )));
    };
    if endpoint
        .chars()
        .any(|character| character.is_whitespace() || character.is_control())
    {
        return Err(AuthError::config(format!(
            "the sidecar provider {field} contains whitespace or a control character"
        )));
    }
    if rest.contains('#') {
        return Err(AuthError::config(format!(
            "the sidecar provider {field} must not have a fragment"
        )));
    }
    let authority_end = rest.find(['/', '?']).unwrap_or(rest.len());
    let authority = &rest[..authority_end];
    if authority.is_empty() {
        return Err(AuthError::config(format!(
            "the sidecar provider {field} must name a host"
        )));
    }
    if authority.contains('@') {
        return Err(AuthError::config(format!(
            "the sidecar provider {field} must not have a userinfo component"
        )));
    }
    let host = if let Some(inner) = authority.strip_prefix('[') {
        let Some(end) = inner.find(']') else {
            return Err(AuthError::config(format!(
                "the sidecar provider {field} has an invalid IPv6 host"
            )));
        };
        let host = &inner[..end];
        let rest = &inner[end + 1..];
        if !rest.is_empty() {
            let Some(port) = rest.strip_prefix(':') else {
                return Err(AuthError::config(format!(
                    "the sidecar provider {field} has an invalid authority"
                )));
            };
            validate_port(field, port)?;
        }
        host
    } else {
        let (host, port) = match authority.rsplit_once(':') {
            Some((host, port)) if !host.contains(':') => (host, Some(port)),
            Some(_) => {
                return Err(AuthError::config(format!(
                    "the sidecar provider {field} has an invalid authority"
                )));
            }
            None => (authority, None),
        };
        if let Some(port) = port {
            validate_port(field, port)?;
        }
        host
    };
    if host.is_empty() {
        return Err(AuthError::config(format!(
            "the sidecar provider {field} must name a host"
        )));
    }
    Ok(())
}

fn validate_port(field: &str, port: &str) -> Result<(), AuthError> {
    if !port.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(AuthError::config(format!(
            "the sidecar provider {field} has an invalid port"
        )));
    }
    let port: u16 = port.parse().map_err(|_| {
        AuthError::config(format!("the sidecar provider {field} has an invalid port"))
    })?;
    if port == 0 {
        return Err(AuthError::config(format!(
            "the sidecar provider {field} has an invalid port"
        )));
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
        return Err(invalid_proxy());
    };
    if authority.is_empty()
        || authority
            .chars()
            .any(|character| matches!(character, '/' | '?' | '#' | '@'))
    {
        return Err(invalid_proxy());
    }

    let (host, port) = if let Some(inner) = authority.strip_prefix('[') {
        let end = inner.find(']').ok_or_else(invalid_proxy)?;
        let host = &inner[..end];
        let rest = &inner[end + 1..];
        let port = rest.strip_prefix(':').ok_or_else(invalid_proxy)?;
        (host, port)
    } else {
        let (host, port) = authority.rsplit_once(':').ok_or_else(invalid_proxy)?;
        if host.contains(':') {
            return Err(invalid_proxy());
        }
        (host, port)
    };
    if host.is_empty()
        || host
            .chars()
            .any(|character| character.is_whitespace() || character.is_control())
    {
        return Err(invalid_proxy());
    }
    // Only ASCII digits form a port: `+80`, `-1`, and whitespace are defects.
    if !port.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(invalid_proxy());
    }
    let port: u16 = port.parse().map_err(|_| invalid_proxy())?;
    if port == 0 {
        return Err(invalid_proxy());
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

fn invalid_proxy() -> AuthError {
    AuthError::config("OAuth2Proxy is invalid; expected 'system', 'none', or 'http://host:port'")
}

/// Validate the provider `redirect_uri`: `http` on a loopback host, no query
/// or fragment, and a `/callback` default path.
fn validate_redirect(value: &str) -> Result<String, AuthError> {
    if value.len() > 2048 {
        return Err(AuthError::config(
            "the sidecar provider redirect_uri is longer than 2048 bytes",
        ));
    }
    if !value.is_ascii() {
        return Err(AuthError::config(
            "the sidecar provider redirect_uri must be ASCII",
        ));
    }
    if value.contains('?') || value.contains('#') {
        return Err(AuthError::config(
            "the sidecar provider redirect_uri must not have a query or fragment",
        ));
    }
    if !value.to_ascii_lowercase().starts_with("http://") {
        return Err(AuthError::config(
            "the sidecar provider redirect_uri must use http on a loopback host",
        ));
    }
    let rest = &value["http://".len()..];
    let (authority, path) = match rest.find('/') {
        Some(index) => (&rest[..index], &rest[index..]),
        None => (rest, ""),
    };
    if authority.is_empty() || authority.contains('@') {
        return Err(AuthError::config(
            "the sidecar provider redirect_uri must name a loopback host",
        ));
    }
    let host = loopback_host(authority)?;
    if host.is_empty() {
        return Err(AuthError::config(
            "the sidecar provider redirect_uri must name a loopback host",
        ));
    }
    let path = if path.is_empty() { "/callback" } else { path };
    if !path.starts_with('/') {
        return Err(AuthError::config(
            "the sidecar provider redirect_uri path must start with '/'",
        ));
    }
    Ok(format!("http://{authority}{path}"))
}

/// Return the authority with its port removed after checking the host is a
/// loopback name. `[::1]`, `127.0.0.1`, and `localhost` are accepted.
fn loopback_host(authority: &str) -> Result<&str, AuthError> {
    let (host, port) = if let Some(inner) = authority.strip_prefix('[') {
        let end = inner.find(']').ok_or_else(|| {
            AuthError::config("the sidecar provider redirect_uri has an invalid IPv6 host")
        })?;
        let host = &authority[..end + 2];
        let rest = &inner[end + 1..];
        let port = match rest.strip_prefix(':') {
            Some(port) => Some(port),
            None if rest.is_empty() => None,
            None => {
                return Err(AuthError::config(
                    "the sidecar provider redirect_uri has an invalid authority",
                ));
            }
        };
        (host, port)
    } else {
        match authority.rsplit_once(':') {
            Some((host, port)) if !host.contains(':') => (host, Some(port)),
            Some(_) => {
                return Err(AuthError::config(
                    "the sidecar provider redirect_uri has an invalid authority",
                ));
            }
            None => (authority, None),
        }
    };
    if let Some(port) = port {
        port.parse::<u16>().map_err(|_| {
            AuthError::config("the sidecar provider redirect_uri has an invalid port")
        })?;
    }
    let loopback = host.eq_ignore_ascii_case("[::1]")
        || host.eq_ignore_ascii_case("localhost")
        || host == "127.0.0.1";
    if !loopback {
        return Err(AuthError::config(
            "the sidecar provider redirect_uri must name 127.0.0.1, [::1], or localhost",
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

    fn parse_with(provider: &OAuth2Provider, text: &str) -> Result<OAuth2Config, AuthError> {
        OAuth2Config::from_provider(provider, &cs(text))
    }

    fn parse(text: &str) -> Result<OAuth2Config, AuthError> {
        parse_with(&OAuth2Provider::default(), text)
    }

    fn client_credentials_provider() -> OAuth2Provider {
        OAuth2Provider {
            default_flow: OAuth2Flow::Oauth2FlowClientCredentials as i32,
            token_endpoint: "https://issuer.example/token".to_owned(),
            default_client_id: "client".to_owned(),
            ..Default::default()
        }
    }

    fn authorization_code_provider() -> OAuth2Provider {
        OAuth2Provider {
            default_flow: OAuth2Flow::Oauth2FlowAuthorizationCode as i32,
            authorization_endpoint: "https://issuer.example/authorize".to_owned(),
            token_endpoint: "https://issuer.example/token".to_owned(),
            default_client_id: "client".to_owned(),
            ..Default::default()
        }
    }

    fn device_code_provider() -> OAuth2Provider {
        OAuth2Provider {
            default_flow: OAuth2Flow::Oauth2FlowDeviceCode as i32,
            device_authorization_endpoint: "https://issuer.example/device".to_owned(),
            token_endpoint: "https://issuer.example/token".to_owned(),
            default_client_id: "client".to_owned(),
            ..Default::default()
        }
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
            _: &mut crate::oauth::http::FormRequest,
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
    fn provider_default_flow_defaults_to_authorization_code() {
        let provider = OAuth2Provider {
            authorization_endpoint: "https://issuer.example/authorize".to_owned(),
            token_endpoint: "https://issuer.example/token".to_owned(),
            default_client_id: "client".to_owned(),
            ..Default::default()
        };
        let config = parse_with(&provider, "").expect("unspecified default flow");
        assert_eq!(config.flow, Flow::AuthorizationCode);

        let explicit = OAuth2Provider {
            default_flow: OAuth2Flow::Oauth2FlowUnspecified as i32,
            ..provider
        };
        let config = parse_with(&explicit, "").expect("explicit unspecified default flow");
        assert_eq!(config.flow, Flow::AuthorizationCode);
    }

    #[test]
    fn provider_default_flow_selects_each_flow() {
        let authorization = OAuth2Provider {
            default_flow: OAuth2Flow::Oauth2FlowAuthorizationCode as i32,
            ..authorization_code_provider()
        };
        assert_eq!(
            parse_with(&authorization, "")
                .expect("authorization code")
                .flow,
            Flow::AuthorizationCode
        );

        let client = OAuth2Provider {
            default_flow: OAuth2Flow::Oauth2FlowClientCredentials as i32,
            ..client_credentials_provider()
        };
        assert_eq!(
            parse_with(&client, "OAuth2ClientSecret=s")
                .expect("client credentials")
                .flow,
            Flow::ClientCredentials
        );

        let device = OAuth2Provider {
            default_flow: OAuth2Flow::Oauth2FlowDeviceCode as i32,
            ..device_code_provider()
        };
        assert_eq!(
            parse_with(&device, "").expect("device code").flow,
            Flow::DeviceCode
        );
    }

    #[test]
    fn unknown_provider_flow_enum_is_im001() {
        let provider = OAuth2Provider {
            default_flow: 99,
            ..Default::default()
        };
        let error = parse_with(&provider, "").expect_err("unknown default flow");
        assert_eq!(error.sql_state, "IM001");
    }

    #[test]
    fn provider_flows_restrict_the_default_flow() {
        let base = client_credentials_provider();

        // A non-empty list must contain the effective default flow.
        let omits_default = OAuth2Provider {
            flows: vec![OAuth2Flow::Oauth2FlowAuthorizationCode as i32],
            ..base.clone()
        };
        let error = parse_with(&omits_default, "OAuth2ClientSecret=s")
            .expect_err("flows omits the default flow");
        assert_eq!(error.sql_state, "IM001");

        let contains_default = OAuth2Provider {
            flows: vec![
                OAuth2Flow::Oauth2FlowAuthorizationCode as i32,
                OAuth2Flow::Oauth2FlowClientCredentials as i32,
            ],
            ..base.clone()
        };
        parse_with(&contains_default, "OAuth2ClientSecret=s").expect("flows contains the default");

        // An unknown or UNSPECIFIED entry is IM001.
        for entry in [99, OAuth2Flow::Oauth2FlowUnspecified as i32] {
            let provider = OAuth2Provider {
                flows: vec![OAuth2Flow::Oauth2FlowClientCredentials as i32, entry],
                ..base.clone()
            };
            let error = parse_with(&provider, "OAuth2ClientSecret=s")
                .expect_err("unknown or unspecified flows entry");
            assert_eq!(error.sql_state, "IM001", "{entry}");
        }

        // An empty list means no restriction.
        let empty = OAuth2Provider {
            flows: Vec::new(),
            ..base
        };
        parse_with(&empty, "OAuth2ClientSecret=s").expect("empty flows");
    }

    #[test]
    fn provider_client_auth_defaults_to_basic_and_accepts_post() {
        let config = parse("OAuth2AccessToken=t").expect("default");
        assert_eq!(config.client_auth, ClientAuth::Basic);

        let basic = OAuth2Provider {
            client_auth: OAuth2ClientAuth::Oauth2ClientAuthBasic as i32,
            ..Default::default()
        };
        assert_eq!(
            parse_with(&basic, "OAuth2AccessToken=t")
                .expect("basic")
                .client_auth,
            ClientAuth::Basic
        );

        let post = OAuth2Provider {
            client_auth: OAuth2ClientAuth::Oauth2ClientAuthPost as i32,
            ..Default::default()
        };
        assert_eq!(
            parse_with(&post, "OAuth2AccessToken=t")
                .expect("post")
                .client_auth,
            ClientAuth::Post
        );

        let unknown = OAuth2Provider {
            client_auth: 99,
            ..Default::default()
        };
        let error = parse_with(&unknown, "OAuth2AccessToken=t").expect_err("unknown client auth");
        assert_eq!(error.sql_state, "IM001");
    }

    #[test]
    fn provider_required_settings_per_flow_are_im001() {
        // client_credentials: client id, secret, and token endpoint (or discovery).
        for provider in [
            OAuth2Provider {
                default_client_id: String::new(),
                ..client_credentials_provider()
            },
            OAuth2Provider {
                token_endpoint: String::new(),
                ..client_credentials_provider()
            },
        ] {
            let error = parse_with(&provider, "OAuth2ClientSecret=s").expect_err("missing setting");
            assert_eq!(error.sql_state, "IM001");
        }
        let error =
            parse_with(&client_credentials_provider(), "").expect_err("missing client secret");
        assert_eq!(error.sql_state, "IM001");

        // authorization_code: client id, authorization endpoint, token endpoint.
        for provider in [
            OAuth2Provider {
                default_client_id: String::new(),
                ..authorization_code_provider()
            },
            OAuth2Provider {
                authorization_endpoint: String::new(),
                ..authorization_code_provider()
            },
            OAuth2Provider {
                token_endpoint: String::new(),
                ..authorization_code_provider()
            },
        ] {
            let error = parse_with(&provider, "").expect_err("missing setting");
            assert_eq!(error.sql_state, "IM001");
        }

        // device_code: client id, device endpoint, token endpoint.
        for provider in [
            OAuth2Provider {
                default_client_id: String::new(),
                ..device_code_provider()
            },
            OAuth2Provider {
                device_authorization_endpoint: String::new(),
                ..device_code_provider()
            },
            OAuth2Provider {
                token_endpoint: String::new(),
                ..device_code_provider()
            },
        ] {
            let error = parse_with(&provider, "").expect_err("missing setting");
            assert_eq!(error.sql_state, "IM001");
        }

        // Discovery supplies an absent endpoint.
        let discovered = OAuth2Provider {
            token_endpoint: String::new(),
            issuer: "https://issuer.example".to_owned(),
            ..client_credentials_provider()
        };
        parse_with(&discovered, "OAuth2ClientSecret=s").expect("discovery supplies the endpoint");

        // device_code forbids a configured client secret.
        let error = parse_with(&device_code_provider(), "OAuth2ClientSecret=s")
            .expect_err("device_code with a client secret");
        assert_eq!(error.sql_state, "IM001");
    }

    #[test]
    fn provider_endpoints_and_discovery_url_must_be_https() {
        for provider in [
            OAuth2Provider {
                discovery_url: "http://issuer.example/config".to_owned(),
                ..Default::default()
            },
            OAuth2Provider {
                authorization_endpoint: "http://issuer.example/authorize".to_owned(),
                ..Default::default()
            },
            OAuth2Provider {
                token_endpoint: "http://issuer.example/token".to_owned(),
                ..Default::default()
            },
            OAuth2Provider {
                device_authorization_endpoint: "http://issuer.example/device".to_owned(),
                ..Default::default()
            },
        ] {
            let error = parse_with(&provider, "OAuth2AccessToken=t").expect_err("non-https");
            assert_eq!(error.sql_state, "IM001");
        }

        // The provider issuer is not an endpoint and is not https-validated.
        let issuer = OAuth2Provider {
            issuer: "issuer.example".to_owned(),
            ..Default::default()
        };
        parse_with(&issuer, "OAuth2AccessToken=t").expect("issuer is not an endpoint");
    }

    #[test]
    fn endpoint_userinfo_or_fragment_is_im001() {
        for endpoint in [
            "https://user:pass@issuer.example/token",
            "https://issuer.example/token#fragment",
        ] {
            let provider = OAuth2Provider {
                token_endpoint: endpoint.to_owned(),
                ..Default::default()
            };
            let error = parse_with(&provider, "OAuth2AccessToken=t").expect_err(endpoint);
            assert_eq!(error.sql_state, "IM001", "{endpoint}");
        }

        let query = OAuth2Provider {
            token_endpoint: "https://issuer.example/token?x=1".to_owned(),
            ..Default::default()
        };
        let config = parse_with(&query, "OAuth2AccessToken=t").expect("query preserved");
        assert_eq!(
            config.token_endpoint.as_deref(),
            Some("https://issuer.example/token?x=1")
        );
    }

    #[test]
    fn provider_values_are_validated_fail_closed_with_a_literal_access_token() {
        // A literal token relaxes the endpoint and client-id requirements.
        parse("OAuth2AccessToken=t").expect("literal token with an empty provider");

        let invalid = [
            OAuth2Provider {
                default_flow: 99,
                ..Default::default()
            },
            OAuth2Provider {
                client_auth: 99,
                ..Default::default()
            },
            OAuth2Provider {
                flows: vec![OAuth2Flow::Oauth2FlowClientCredentials as i32],
                ..Default::default()
            },
            OAuth2Provider {
                token_endpoint: "http://issuer.example/token".to_owned(),
                ..Default::default()
            },
            OAuth2Provider {
                redirect_uri: "https://example.com/callback".to_owned(),
                ..Default::default()
            },
            OAuth2Provider {
                token_response_fields: Some(OAuth2TokenResponseFields {
                    access_token: "refresh_token".to_owned(),
                    ..Default::default()
                }),
                ..Default::default()
            },
        ];
        for provider in invalid {
            let error = parse_with(&provider, "OAuth2AccessToken=t").expect_err("invalid provider");
            assert_eq!(error.sql_state, "IM001");
        }

        // The device_code client-secret prohibition still applies.
        let error = parse_with(
            &device_code_provider(),
            "OAuth2AccessToken=t;OAuth2ClientSecret=s",
        )
        .expect_err("device_code with a client secret");
        assert_eq!(error.sql_state, "IM001");
    }

    #[test]
    fn device_code_is_selected_by_the_provider_default_flow() {
        let config = parse_with(&device_code_provider(), "").expect("device_code flow");
        assert_eq!(config.flow, Flow::DeviceCode);

        let listed = OAuth2Provider {
            flows: vec![OAuth2Flow::Oauth2FlowDeviceCode as i32],
            ..device_code_provider()
        };
        let config = parse_with(&listed, "").expect("device_code listed in flows");
        assert_eq!(config.flow, Flow::DeviceCode);

        // The sidecar-owned flow keys are rejected before inference.
        for key in ["OAuth2Flow=device_code", "OAuth2Preset=device_code"] {
            let error = crate::odbc::auth::infer_family(&cs(key)).expect_err(key);
            assert_eq!(error.sql_state, "IM001", "{key}");
        }
    }

    #[test]
    fn device_code_requires_device_and_token_endpoints_and_client_id() {
        for provider in [
            OAuth2Provider {
                default_client_id: String::new(),
                ..device_code_provider()
            },
            OAuth2Provider {
                device_authorization_endpoint: String::new(),
                ..device_code_provider()
            },
            OAuth2Provider {
                token_endpoint: String::new(),
                ..device_code_provider()
            },
        ] {
            let error = parse_with(&provider, "").expect_err("missing provider item");
            assert_eq!(error.sql_state, "IM001");
        }

        // Discovery supplies an absent endpoint.
        let discovered = OAuth2Provider {
            device_authorization_endpoint: String::new(),
            token_endpoint: String::new(),
            issuer: "https://issuer.example".to_owned(),
            ..device_code_provider()
        };
        parse_with(&discovered, "").expect("discovery supplies both endpoints");
    }

    #[test]
    fn device_code_rejects_a_configured_client_secret() {
        let error = parse_with(&device_code_provider(), "OAuth2ClientSecret=s")
            .expect_err("a public client only");
        assert_eq!(error.sql_state, "IM001");
    }

    #[test]
    fn device_code_accepts_a_provider_device_authorization_endpoint() {
        let provider = OAuth2Provider {
            device_authorization_endpoint: "https://device.example/device".to_owned(),
            token_endpoint: "https://token.example/token".to_owned(),
            issuer: "https://issuer.example".to_owned(),
            ..device_code_provider()
        };
        let config = parse_with(&provider, "").expect("explicit device endpoint");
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
            let provider = OAuth2Provider {
                device_authorization_endpoint: endpoint.to_owned(),
                ..device_code_provider()
            };
            let error = parse_with(&provider, "").expect_err(endpoint);
            assert_eq!(error.sql_state, "IM001", "{endpoint}");
        }
    }

    #[test]
    fn device_code_ignores_the_redirect_uri() {
        // A value the other flows reject is ignored, not validated, here.
        let provider = OAuth2Provider {
            redirect_uri: "https://example.com/not-loopback".to_owned(),
            ..device_code_provider()
        };
        let config = parse_with(&provider, "").expect("the redirect URI does not apply");
        assert_eq!(config.flow, Flow::DeviceCode);

        let error = crate::odbc::auth::infer_family(&cs("OAuth2RedirectUri=http://127.0.0.1/cb"))
            .expect_err("sidecar-owned redirect key");
        assert_eq!(error.sql_state, "IM001");
    }

    #[test]
    fn discovery_url_is_a_discovery_point_for_provider() {
        let provider = OAuth2Provider {
            discovery_url: "https://issuer.example/oidc-config".to_owned(),
            default_client_id: "client".to_owned(),
            ..Default::default()
        };
        let config = parse_with(&provider, "").expect("a discovery URL supplies the endpoints");
        assert!(config.has_discovery_point());
        assert_eq!(config.issuer, None);

        // Any endpoint requirement is satisfiable from the discovery URL.
        let client = OAuth2Provider {
            default_flow: OAuth2Flow::Oauth2FlowClientCredentials as i32,
            ..provider
        };
        parse_with(&client, "OAuth2ClientSecret=s")
            .expect("client credentials discovers the token endpoint");

        let no_point = OAuth2Provider {
            default_client_id: "client".to_owned(),
            ..Default::default()
        };
        parse_with(&no_point, "").expect_err("no discovery point");
    }

    #[test]
    fn discovery_url_is_validated_without_a_token_request() {
        // With a literal access token the engine makes no request, but a bad
        // discovery URL is still a host configuration defect (fail closed).
        let config = parse("OAuth2AccessToken=t").expect("literal token");
        assert!(config.has_pre_acquired_access_token());
        let provider = OAuth2Provider {
            discovery_url: "http://issuer.example/config".to_owned(),
            ..Default::default()
        };
        let error =
            parse_with(&provider, "OAuth2AccessToken=t").expect_err("non-https discovery URL");
        assert_eq!(error.sql_state, "IM001");
    }

    #[test]
    fn provider_redirect_uri_loopback_grammar_and_default() {
        let config = parse("OAuth2AccessToken=t").expect("default redirect");
        assert_eq!(config.redirect_uri, DEFAULT_REDIRECT_URI);
        assert!(config.redirect_uri.starts_with("http://127.0.0.1:0/"));
        assert!(config.redirect_uri.ends_with("/callback"));

        // An explicit redirect without a path gets the default path.
        let no_path = OAuth2Provider {
            redirect_uri: "http://127.0.0.1".to_owned(),
            ..Default::default()
        };
        let config = parse_with(&no_path, "OAuth2AccessToken=t").expect("path default");
        assert_eq!(config.redirect_uri, "http://127.0.0.1/callback");

        let over_long_uri = format!("myapp:/{}", "a".repeat(2048));
        for value in [
            "https://127.0.0.1/callback",
            "http://example.com/callback",
            "http://127.0.0.1/callback?x=1",
            "http://127.0.0.1/callback#fragment",
            "myapp:/callback",
            "myapp://callback",
            "http:/cb",
            "https:/cb",
            "file:/cb",
            "m:/cb",
            "myapp:/callb\u{e4}ck",
            over_long_uri.as_str(),
        ] {
            let provider = OAuth2Provider {
                redirect_uri: value.to_owned(),
                ..Default::default()
            };
            let error = parse_with(&provider, "OAuth2AccessToken=t").expect_err(value);
            assert_eq!(error.sql_state, "IM001", "{value}");
        }
        for value in [
            "http://127.0.0.1:1234/callback",
            "http://[::1]:1234/callback",
            "http://localhost/callback",
        ] {
            let provider = OAuth2Provider {
                redirect_uri: value.to_owned(),
                ..Default::default()
            };
            parse_with(&provider, "OAuth2AccessToken=t").expect(value);
        }
    }

    #[test]
    fn provider_timeouts_default_when_zero_and_apply_when_set() {
        let config = parse("OAuth2AccessToken=t").expect("defaults");
        assert_eq!(
            config.http_timeout,
            Duration::from_millis(DEFAULT_HTTP_TIMEOUT_MS)
        );
        assert_eq!(
            config.interactive_timeout,
            Duration::from_millis(DEFAULT_INTERACTIVE_TIMEOUT_MS)
        );

        let explicit = OAuth2Provider {
            http_timeout_ms: 1500,
            interactive_timeout_ms: 2500,
            ..Default::default()
        };
        let config = parse_with(&explicit, "OAuth2AccessToken=t").expect("explicit");
        assert_eq!(config.http_timeout, Duration::from_millis(1500));
        assert_eq!(config.interactive_timeout, Duration::from_millis(2500));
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
            &AcquisitionSeams {
                interactive: None,
                device: None,
                cancel: None,
                discovery_clock: &|| Duration::ZERO,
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
            assert_eq!(
                error.message,
                "OAuth2Proxy is invalid; expected 'system', 'none', or 'http://host:port'",
                "{value}"
            );
        }

        // A userinfo credential sentinel must never reach the diagnostic.
        let sentinel = "http://user:credential-sentinel@proxy.example:80";
        let error = parse(&format!("OAuth2AccessToken=t;OAuth2Proxy={sentinel}"))
            .expect_err("userinfo is invalid");
        assert_eq!(error.sql_state, "IM001");
        assert!(
            !error.message.contains("credential-sentinel"),
            "the diagnostic leaked the userinfo credential: {}",
            error.message
        );
        assert!(
            !error.message.contains(sentinel),
            "the diagnostic echoed the raw proxy value: {}",
            error.message
        );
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
            assert_eq!(
                error.message,
                "OAuth2Proxy is invalid; expected 'system', 'none', or 'http://host:port'",
                "{value}"
            );
        }
    }

    #[test]
    fn https_proxy_is_im001() {
        for value in ["https://127.0.0.1:3128", "HTTPS://proxy.example:443"] {
            let text = format!("OAuth2AccessToken=t;OAuth2Proxy={value}");
            let error = parse(&text).expect_err(value);
            assert_eq!(error.sql_state, "IM001", "{value}");
            assert_eq!(
                error.message,
                "OAuth2Proxy is invalid; expected 'system', 'none', or 'http://host:port'",
                "{value}"
            );
        }
    }

    #[test]
    fn system_trust_is_the_only_tls_policy() {
        for text in [
            "OAuth2AccessToken=t",
            "OAuth2AccessToken=t;OAuth2Proxy=http://127.0.0.1:3128",
        ] {
            let config = parse(text).expect(text);
            assert_eq!(config.http_policy.tls, TlsPolicy::System, "{text}");
        }
        let config = parse_with(&client_credentials_provider(), "OAuth2ClientSecret=s")
            .expect("client credentials");
        assert_eq!(config.http_policy.tls, TlsPolicy::System);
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
        let provider = client_credentials_provider();
        let without = parse_with(&provider, "OAuth2ClientSecret=s").expect("no proxy");
        let with = parse_with(
            &provider,
            "OAuth2ClientSecret=s;OAuth2Proxy=http://127.0.0.1:3128",
        )
        .expect("proxy");
        assert_eq!(partition_key(&without), partition_key(&with));
    }

    #[test]
    fn supplied_ca_keys_are_im001_naming_the_system_store() {
        for extra in [
            "OAuth2CaFile=C:/does-not-exist.pem",
            "OAuth2CaCert=not-a-certificate",
            "OAuth2CaFile=C:/does-not-exist.pem;OAuth2CaCert=not-a-certificate",
        ] {
            let text = format!("OAuth2AccessToken=pre-acquired;{extra}");
            let error = crate::odbc::auth::infer_family(&cs(&text)).expect_err(extra);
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
        // A leftover file/env key is removed and rejected before inference.
        for key in [
            "OAuth2AccessTokenFile=missing.txt",
            "OAuth2AccessTokenEnv=FLEX_ODBC_UNSET_TOKEN",
            "OAuth2RefreshTokenFile=missing.txt",
            "OAuth2RefreshTokenEnv=FLEX_ODBC_UNSET_TOKEN",
        ] {
            let error = crate::odbc::auth::infer_family(&cs(key)).expect_err(key);
            assert_eq!(error.sql_state, "IM001", "{key}");
        }

        // An empty literal counts as absent.
        let config = parse_with(
            &client_credentials_provider(),
            "OAuth2ClientSecret=s;OAuth2AccessToken=;OAuth2RefreshToken=",
        )
        .expect("empty literals");
        assert!(config.access_token.is_none());
        assert!(config.refresh_token.is_none());

        let config = parse("OAuth2AccessToken=literal").expect("literal token");
        assert_eq!(
            config.access_token.as_ref().expect("access token").expose(),
            "literal"
        );
    }

    #[test]
    fn pre_acquired_refresh_token_requires_a_token_endpoint_and_client_id() {
        let provider = OAuth2Provider {
            token_endpoint: "https://issuer.example/token".to_owned(),
            default_client_id: "client".to_owned(),
            ..Default::default()
        };
        let config = parse_with(&provider, "OAuth2RefreshToken=r").expect("silent refresh");

        // A confidential client may also carry a secret.
        parse_with(&provider, "OAuth2RefreshToken=r;OAuth2ClientSecret=s")
            .expect("confidential client");

        for (provider, text) in [
            (
                OAuth2Provider {
                    token_endpoint: "https://issuer.example/token".to_owned(),
                    ..Default::default()
                },
                "OAuth2RefreshToken=r",
            ),
            (
                OAuth2Provider {
                    default_client_id: "client".to_owned(),
                    ..Default::default()
                },
                "OAuth2RefreshToken=r",
            ),
        ] {
            let error = parse_with(&provider, text).expect_err(text);
            assert_eq!(error.sql_state, "IM001", "{text}");
        }

        // The refresh token is the only acquisition source; the flow is not
        // authorization code, so no authorization endpoint is required.
        assert_eq!(config.flow, Flow::AuthorizationCode);
    }

    #[test]
    fn loopback_default_and_grammar_are_unchanged() {
        let config = parse("OAuth2AccessToken=t").expect("default redirect");
        assert_eq!(config.redirect_uri, DEFAULT_REDIRECT_URI);

        for value in [
            "http://127.0.0.1:1234/callback",
            "http://localhost/callback",
            "http://[::1]:1234/callback",
        ] {
            let provider = OAuth2Provider {
                redirect_uri: value.to_owned(),
                ..Default::default()
            };
            parse_with(&provider, "OAuth2AccessToken=t").expect("loopback");
        }
        for value in [
            "https://127.0.0.1/callback",
            "http://example.com/callback",
            "myapp:/callback",
            "myapp://callback",
        ] {
            let provider = OAuth2Provider {
                redirect_uri: value.to_owned(),
                ..Default::default()
            };
            let error = parse_with(&provider, "OAuth2AccessToken=t").expect_err(value);
            assert_eq!(error.sql_state, "IM001", "{value}");
        }
    }

    #[test]
    fn redirect_uri_is_ignored_for_client_credentials_and_device_code() {
        // A value the authorization-code flow rejects is ignored, not
        // validated, by the flows that make no redirect request.
        let client = OAuth2Provider {
            redirect_uri: "http://example.com/callback".to_owned(),
            ..client_credentials_provider()
        };
        parse_with(&client, "OAuth2ClientSecret=s")
            .expect("client credentials ignore the redirect URI");

        let device = OAuth2Provider {
            redirect_uri: "http://example.com/callback".to_owned(),
            ..device_code_provider()
        };
        parse_with(&device, "").expect("device code ignores the redirect URI");
    }

    #[test]
    fn sidecar_owned_oauth2_keys_are_im001() {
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
        for key in KEYS {
            for text in [
                format!("{key}=value"),
                format!("{}={}", key.to_ascii_lowercase(), "value"),
                format!("{key}="),
                format!("OAuth2AccessToken=t;{key}=value"),
            ] {
                let error = crate::odbc::auth::infer_family(&cs(&text)).expect_err(&text);
                assert_eq!(error.sql_state, "IM001", "{text}");
                assert!(error.message.contains(key), "{}", error.message);
                assert!(
                    error
                        .message
                        .contains("sidecar owns OAuth2 provider configuration"),
                    "{}",
                    error.message
                );
                assert!(!error.message.contains("value"), "{}", error.message);
            }
        }
    }

    #[test]
    fn removed_oauth2_keys_are_im001_naming_the_replacement() {
        for (key, expected) in [
            ("OAuth2CaFile", "system trust store"),
            ("OAuth2CaCert", "system trust store"),
            ("OAuth2AccessTokenFile", "OAuth2AccessToken"),
            ("OAuth2AccessTokenEnv", "OAuth2AccessToken"),
            ("OAuth2RefreshTokenFile", "OAuth2RefreshToken"),
            ("OAuth2RefreshTokenEnv", "OAuth2RefreshToken"),
        ] {
            let text = format!("{key}=value");
            let error = crate::odbc::auth::infer_family(&cs(&text)).expect_err(&text);
            assert_eq!(error.sql_state, "IM001", "{text}");
            assert!(error.message.contains(key), "{}", error.message);
            assert!(error.message.contains(expected), "{}", error.message);
        }

        // A removed key wins over a sidecar-owned key when both appear.
        let error = crate::odbc::auth::infer_family(&cs(
            "OAuth2CaFile=value;OAuth2DiscoveryUrl=https://issuer.example/config",
        ))
        .expect_err("removed key wins");
        assert_eq!(error.sql_state, "IM001");
        assert!(error.message.contains("OAuth2CaFile"), "{}", error.message);
    }

    #[test]
    fn reserved_cross_name_token_response_field_name_is_im001() {
        for (slot, name) in [
            ("access_token", "refresh_token"),
            ("refresh_token", "access_token"),
            ("token_type", "scope"),
            ("scope", "expires_in"),
            ("expires_in", "token_type"),
            ("access_token", "id_token"),
            ("refresh_token", "id_token"),
            ("token_type", "id_token"),
            ("expires_in", "id_token"),
            ("scope", "id_token"),
        ] {
            let mut fields = OAuth2TokenResponseFields::default();
            match slot {
                "access_token" => fields.access_token = name.to_owned(),
                "refresh_token" => fields.refresh_token = name.to_owned(),
                "token_type" => fields.token_type = name.to_owned(),
                "scope" => fields.scope = name.to_owned(),
                "expires_in" => fields.expires_in = name.to_owned(),
                _ => unreachable!(),
            }
            let error = TokenResponseFields::from_provider(&fields).expect_err(name);
            assert_eq!(error.sql_state, "IM001", "{slot}={name}");
            assert!(
                !error.message.contains(name),
                "diagnostics must not echo the name value: {}",
                error.message
            );
        }
    }

    #[test]
    fn token_response_field_map_is_validated_without_a_token_request() {
        // With a literal access token no response is parsed, but an invalid
        // map is still a host configuration defect (fail closed).
        for fields in [
            OAuth2TokenResponseFields {
                access_token: "x".repeat(129),
                ..Default::default()
            },
            OAuth2TokenResponseFields {
                access_token: "refresh_token".to_owned(),
                ..Default::default()
            },
            OAuth2TokenResponseFields {
                access_token: "id_token".to_owned(),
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
            let error = parse_with(&provider, "OAuth2AccessToken=t").expect_err("invalid map");
            assert_eq!(error.sql_state, "IM001");
        }
    }

    #[test]
    fn host_side_oauth2_keys_remain_available() {
        let config = parse(
            "OAuth2ClientSecret=secret-sentinel;OAuth2AccessToken=access-sentinel;OAuth2RefreshToken=refresh-sentinel;OAuth2Proxy=http://127.0.0.1:3128;UID=user",
        )
        .expect("host-side keys");
        assert_eq!(
            config.client_secret.as_ref().expect("secret").expose(),
            "secret-sentinel"
        );
        assert_eq!(
            config.access_token.as_ref().expect("access").expose(),
            "access-sentinel"
        );
        assert_eq!(
            config.refresh_token.as_ref().expect("refresh").expose(),
            "refresh-sentinel"
        );
        assert_eq!(
            config.http_policy.proxy,
            ProxyPolicy::Explicit {
                host: "127.0.0.1".to_owned(),
                port: 3128,
            }
        );
        let debug = format!("{config:?}");
        for secret in ["secret-sentinel", "access-sentinel", "refresh-sentinel"] {
            assert!(!debug.contains(secret), "Debug leaked {secret}: {debug}");
        }
        assert_eq!(
            crate::odbc::auth::infer_family(&cs(
                "OAuth2ClientSecret=secret-sentinel;OAuth2AccessToken=access-sentinel;OAuth2RefreshToken=refresh-sentinel;OAuth2Proxy=http://127.0.0.1:3128;UID=user"
            ))
            .expect("family"),
            crate::odbc::auth::Family::OAuth2
        );
    }
}
