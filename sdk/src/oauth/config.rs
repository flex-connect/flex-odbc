//! The OAuth2 key surface and presets (ADR 0009 decision 5).
//!
//! Every key is an ASCII case-insensitive connection-string/DSN attribute. A
//! preset supplies only non-secret defaults (the flow); explicit keys always
//! win. A pre-acquired access token makes the family satisfiable without an
//! issuer, an endpoint, or a client id.

use std::time::Duration;

use crate::odbc::auth::{AuthError, resolve_token_source};
use crate::secret::Secret;
use crate::setup::dsn::ConnectionString;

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
    pub authorization_endpoint: Option<String>,
    pub token_endpoint: Option<String>,
    pub device_authorization_endpoint: Option<String>,
    pub scope: Option<String>,
    pub redirect_uri: String,
    pub access_token: Option<Secret<String>>,
    pub refresh_token: Option<Secret<String>>,
    pub http_timeout: Duration,
    pub interactive_timeout: Duration,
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

        let access_token = resolve_token_source(connection_string, "OAuth2AccessToken");
        let refresh_token = resolve_token_source(connection_string, "OAuth2RefreshToken");

        let issuer = value(connection_string, "OAuth2Issuer").map(str::to_owned);
        let authorization_endpoint =
            value(connection_string, "OAuth2AuthorizationEndpoint").map(str::to_owned);
        let token_endpoint = value(connection_string, "OAuth2TokenEndpoint").map(str::to_owned);
        let device_authorization_endpoint =
            value(connection_string, "OAuth2DeviceAuthorizationEndpoint").map(str::to_owned);
        for endpoint in [
            &authorization_endpoint,
            &token_endpoint,
            &device_authorization_endpoint,
        ]
        .into_iter()
        .flatten()
        {
            require_https(endpoint)?;
        }

        // The device flow never opens a loopback listener, so `OAuth2RedirectUri`
        // is ignored rather than validated or normalized.
        let redirect_uri = match value(connection_string, "OAuth2RedirectUri") {
            Some(value) if flow == Flow::DeviceCode => value.to_owned(),
            Some(value) => validate_redirect(value)?,
            None => DEFAULT_REDIRECT_URI.to_owned(),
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
            authorization_endpoint,
            token_endpoint,
            device_authorization_endpoint,
            scope,
            redirect_uri,
            access_token,
            refresh_token,
            http_timeout,
            interactive_timeout,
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
        if preset == Some(Preset::Oidc) && self.issuer.is_none() {
            return Err(AuthError::config(
                "OAuth2Preset=oidc requires OAuth2Issuer for discovery",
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
        if self.authorization_endpoint.is_none() && self.issuer.is_none() {
            return Err(AuthError::config(
                "the authorization-code flow requires OAuth2AuthorizationEndpoint or OAuth2Issuer",
            ));
        }
        Ok(())
    }

    fn require_token_endpoint(&self) -> Result<(), AuthError> {
        if self.token_endpoint.is_none() && self.issuer.is_none() {
            return Err(AuthError::config(
                "the OAuth2 flow requires OAuth2TokenEndpoint or OAuth2Issuer",
            ));
        }
        Ok(())
    }

    fn require_device_authorization_endpoint(&self) -> Result<(), AuthError> {
        if self.device_authorization_endpoint.is_none() && self.issuer.is_none() {
            return Err(AuthError::config(
                "the device_code flow requires OAuth2DeviceAuthorizationEndpoint or OAuth2Issuer",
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

fn require_https(endpoint: &str) -> Result<(), AuthError> {
    if !endpoint.to_ascii_lowercase().starts_with("https://") {
        return Err(AuthError::config("an OAuth2 endpoint must use https"));
    }
    Ok(())
}

/// Validate a loopback redirect: `http`, a loopback host, no query or
/// fragment, and a `/callback` default path.
fn validate_redirect(value: &str) -> Result<String, AuthError> {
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
    use crate::oauth::cache::TokenCache;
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
}
