//! OAuth2 token request construction and response parsing (ADR 0009 decision
//! 6; RFC 6749 §2.3.1, §4.1.3, §4.4, §6).
//!
//! The client secret is presented with HTTP Basic (the default) or
//! `client_secret_post`. A public client sends only its `client_id`. A token
//! response must carry an access token and a `Bearer` token type; an OAuth
//! `error` response is classified by its code, never by echoing the body.

use std::time::Duration;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde_json::{Map, Value};
use zeroize::{Zeroize, Zeroizing};

use crate::auth_error::AuthError;
use crate::oauth::config::{ClientAuth, ExpiryMode, OAuth2Config, TokenResponseFields};
use crate::oauth::http::{
    ExchangeCancel, FormRequest, HttpResponse, HttpTransport, reject_redirect,
};
use crate::secret::Secret;

/// One successful token response.
#[derive(Debug, Clone)]
pub(crate) struct AccessToken {
    pub access_token: Secret<String>,
    pub token_type: String,
    pub expires_in: Option<u64>,
    /// How `expires_in` is interpreted. `None` expiry is unknown.
    pub expiry_mode: ExpiryMode,
    pub refresh_token: Option<Secret<String>>,
    pub scope: Option<String>,
}

/// Build the client-credentials form.
pub(crate) fn client_credentials_request(
    config: &OAuth2Config,
    token_endpoint: &str,
) -> Result<FormRequest, AuthError> {
    let mut fields = vec![("grant_type".to_owned(), "client_credentials".to_owned())];
    if let Some(scope) = config.scope.as_deref().filter(|scope| !scope.is_empty()) {
        fields.push(("scope".to_owned(), scope.to_owned()));
    }
    let basic_authorization = apply_client_auth(config, &mut fields)?;
    Ok(FormRequest {
        url: token_endpoint.to_owned(),
        fields,
        basic_authorization,
    })
}

/// Build the authorization-code exchange form.
pub(crate) fn authorization_code_request(
    config: &OAuth2Config,
    token_endpoint: &str,
    code: &str,
    code_verifier: &str,
) -> Result<FormRequest, AuthError> {
    let mut fields = vec![
        ("grant_type".to_owned(), "authorization_code".to_owned()),
        ("code".to_owned(), code.to_owned()),
        ("redirect_uri".to_owned(), config.redirect_uri.clone()),
        ("code_verifier".to_owned(), code_verifier.to_owned()),
    ];
    let basic_authorization = apply_client_auth(config, &mut fields)?;
    Ok(FormRequest {
        url: token_endpoint.to_owned(),
        fields,
        basic_authorization,
    })
}

/// Build the refresh-grant form.
pub(crate) fn refresh_request(
    config: &OAuth2Config,
    token_endpoint: &str,
    refresh_token: &str,
) -> Result<FormRequest, AuthError> {
    let mut fields = vec![
        ("grant_type".to_owned(), "refresh_token".to_owned()),
        ("refresh_token".to_owned(), refresh_token.to_owned()),
    ];
    let basic_authorization = apply_client_auth(config, &mut fields)?;
    Ok(FormRequest {
        url: token_endpoint.to_owned(),
        fields,
        basic_authorization,
    })
}

/// RFC 6749 §2.3.1 / HTML 4.01 Appendix B
/// `application/x-www-form-urlencoded` encoding for the Basic credentials: a
/// space is `+`, the ASCII alphanumerics and `*`, `-`, `.`, `_` are literal,
/// and every other byte is `%HH`. This differs from the RFC 3986 query encoder
/// in `http.rs`, which leaves `~` and uses `%20` for a space.
fn form_urlencode_component(value: &str) -> String {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let mut encoded = String::with_capacity(value.len());
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'*' | b'-' | b'.' | b'_' => {
                encoded.push(byte as char);
            }
            b' ' => encoded.push('+'),
            _ => {
                encoded.push('%');
                encoded.push(HEX[(byte >> 4) as usize] as char);
                encoded.push(HEX[(byte & 0x0F) as usize] as char);
            }
        }
    }
    encoded
}

/// Add the client identity and authentication to `fields`.
fn apply_client_auth(
    config: &OAuth2Config,
    fields: &mut Vec<(String, String)>,
) -> Result<Option<Secret<String>>, AuthError> {
    let client_id = config
        .client_id
        .as_deref()
        .filter(|client_id| !client_id.is_empty())
        .ok_or_else(|| AuthError::config("the OAuth2 flow requires OAuth2ClientId"))?;
    fields.push(("client_id".to_owned(), client_id.to_owned()));

    let Some(secret) = &config.client_secret else {
        return Ok(None);
    };
    match config.client_auth {
        ClientAuth::Basic => {
            let encoded_client_id = Zeroizing::new(form_urlencode_component(client_id));
            let encoded_secret = Zeroizing::new(form_urlencode_component(secret.expose()));
            let credentials = Zeroizing::new(format!(
                "{}:{}",
                encoded_client_id.as_str(),
                encoded_secret.as_str()
            ));
            let encoded = Zeroizing::new(STANDARD.encode(credentials.as_bytes()));
            Ok(Some(Secret::new(format!("Basic {}", encoded.as_str()))))
        }
        ClientAuth::Post => {
            fields.push(("client_secret".to_owned(), secret.expose().clone()));
            Ok(None)
        }
    }
}

/// Send a token request and parse the response through the effective field
/// map.
///
/// `timeout` is one whole-exchange deadline: the transport bounds resolution,
/// connection, send, and receive together, not each phase separately (ARC007).
/// `cancel` is the host-side cancellation window the blocking request
/// observes; a signalled window aborts the request instead of waiting for the
/// deadline.
pub(crate) fn exchange(
    transport: &dyn HttpTransport,
    request: &mut FormRequest,
    timeout: Duration,
    fields: &TokenResponseFields,
    cancel: Option<&dyn ExchangeCancel>,
) -> Result<AccessToken, AuthError> {
    let response = transport
        .post_form_with_cancel(request, timeout, cancel)
        .map_err(|error| {
            AuthError::transport(format!(
                "the OAuth2 token request failed: {}",
                error.message
            ))
        })?;
    parse_token_response(&response, fields)
}

/// A parsed JSON value whose remaining strings are zeroized on drop.
///
/// Secret strings are moved out of the value into [`Secret`] without copying;
/// every string left behind (unknown fields such as `id_token` and
/// `error_description` included) is wiped before the value drops.
pub(crate) struct ZeroizingValue(Value);

impl ZeroizingValue {
    pub(crate) fn parse(bytes: &[u8]) -> Result<Self, serde_json::Error> {
        serde_json::from_slice(bytes).map(Self)
    }

    pub(crate) fn as_object_mut(&mut self) -> Option<&mut Map<String, Value>> {
        self.0.as_object_mut()
    }

    pub(crate) fn string(&self, key: &str) -> Option<&str> {
        self.0.get(key).and_then(Value::as_str)
    }

    pub(crate) fn take_string(&mut self, key: &str) -> Option<String> {
        take_string_from_object(self.0.as_object_mut()?, key)
    }
}

impl Drop for ZeroizingValue {
    fn drop(&mut self) {
        let value = std::mem::replace(&mut self.0, Value::Null);
        zeroize_value(value);
    }
}

/// Move one string field out of `object`, zeroizing a non-string value.
pub(crate) fn take_string_from_object(
    object: &mut Map<String, Value>,
    key: &str,
) -> Option<String> {
    match object.remove(key) {
        Some(Value::String(text)) => Some(text),
        Some(other) => {
            zeroize_value(other);
            None
        }
        None => None,
    }
}

/// Zeroize every string in `value`, including object keys.
pub(crate) fn zeroize_value(value: Value) {
    match value {
        Value::String(mut text) => text.zeroize(),
        Value::Array(items) => {
            for item in items {
                zeroize_value(item);
            }
        }
        Value::Object(map) => {
            for (mut key, item) in map {
                key.zeroize();
                zeroize_value(item);
            }
        }
        Value::Null | Value::Bool(_) | Value::Number(_) => {}
    }
}

/// Parse one token response through the effective field map, classifying an
/// OAuth error by its code.
pub(crate) fn parse_token_response(
    response: &HttpResponse,
    fields: &TokenResponseFields,
) -> Result<AccessToken, AuthError> {
    reject_redirect(response.status)?;
    if !(200..300).contains(&response.status) {
        if let Some(mut code) = oauth_error(response.body.as_slice()) {
            let error = classify(&code);
            code.zeroize();
            return Err(error);
        }
        return Err(AuthError::connection(format!(
            "the OAuth2 token endpoint returned HTTP {}",
            response.status
        )));
    }

    let mut value = ZeroizingValue::parse(response.body.as_slice())
        .map_err(|_| AuthError::protocol("the OAuth2 token response is not valid JSON"))?;
    let object = value
        .as_object_mut()
        .ok_or_else(|| AuthError::protocol("the OAuth2 token response is not a JSON object"))?;

    match object.remove("error") {
        Some(Value::String(mut code)) => {
            let error = classify(&code);
            code.zeroize();
            return Err(error);
        }
        Some(other) => zeroize_value(other),
        None => {}
    }

    let access_token = Secret::new(take_required_string(
        object,
        &fields.access_token,
        "access token",
    )?);
    let token_type = take_required_string(object, &fields.token_type, "token type")?;
    if !token_type.eq_ignore_ascii_case("Bearer") {
        return Err(AuthError::protocol(
            "the OAuth2 token_type must be Bearer (case-insensitive)",
        ));
    }

    let expires_in = match object.get(&fields.expires_in) {
        None | Some(Value::Null) => None,
        Some(Value::Number(number)) => Some(number.as_u64().ok_or_else(|| {
            AuthError::protocol("the OAuth2 expires_in is not a non-negative integer")
        })?),
        Some(Value::String(text)) => Some(text.parse::<u64>().map_err(|_| {
            AuthError::protocol("the OAuth2 expires_in is not a non-negative integer")
        })?),
        Some(_) => {
            return Err(AuthError::protocol(
                "the OAuth2 expires_in is not a non-negative integer",
            ));
        }
    };
    let refresh_token = take_optional_secret(object, &fields.refresh_token);
    let scope = take_optional_string(object, &fields.scope);

    Ok(AccessToken {
        access_token,
        token_type,
        expires_in,
        expiry_mode: fields.expiry_mode,
        refresh_token,
        scope,
    })
}

fn take_required_string(
    object: &mut Map<String, Value>,
    key: &str,
    category: &str,
) -> Result<String, AuthError> {
    match take_string_from_object(object, key) {
        Some(text) if !text.is_empty() => Ok(text),
        Some(mut text) => {
            text.zeroize();
            Err(AuthError::protocol(format!(
                "the OAuth2 token response is missing the required {category}"
            )))
        }
        None => Err(AuthError::protocol(format!(
            "the OAuth2 token response is missing the required {category}"
        ))),
    }
}

fn take_optional_secret(object: &mut Map<String, Value>, key: &str) -> Option<Secret<String>> {
    match take_string_from_object(object, key) {
        Some(text) if !text.is_empty() => Some(Secret::new(text)),
        Some(mut text) => {
            text.zeroize();
            None
        }
        None => None,
    }
}

fn take_optional_string(object: &mut Map<String, Value>, key: &str) -> Option<String> {
    take_string_from_object(object, key)
}

fn oauth_error(body: &[u8]) -> Option<String> {
    let mut value = ZeroizingValue::parse(body).ok()?;
    value.take_string("error")
}

fn classify(code: &str) -> AuthError {
    let message = format!("the authorization server rejected the request: {code}");
    if code == "invalid_grant" {
        AuthError::invalid_grant(message)
    } else {
        AuthError::authorization(message)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::*;
    use crate::oauth::http::{HttpError, HttpResponse};
    use crate::setup_engine::dsn::ConnectionString;
    use crate::sync::MutexExt;
    use flex_odbc_proto::{OAuth2ClientAuth, OAuth2Flow, OAuth2Provider};

    fn config(provider: &OAuth2Provider, host: &str) -> OAuth2Config {
        OAuth2Config::from_provider(
            provider,
            &ConnectionString::parse(host).expect("connection string"),
        )
        .expect("config")
    }

    fn client_credentials_provider() -> OAuth2Provider {
        OAuth2Provider {
            default_flow: OAuth2Flow::Oauth2FlowClientCredentials as i32,
            token_endpoint: "https://issuer/token".to_owned(),
            default_client_id: "client".to_owned(),
            ..Default::default()
        }
    }

    fn authorization_code_provider() -> OAuth2Provider {
        OAuth2Provider {
            default_flow: OAuth2Flow::Oauth2FlowAuthorizationCode as i32,
            authorization_endpoint: "https://issuer/authorize".to_owned(),
            token_endpoint: "https://issuer/token".to_owned(),
            default_client_id: "client".to_owned(),
            ..Default::default()
        }
    }

    fn field<'a>(request: &'a FormRequest, name: &str) -> Option<&'a str> {
        request
            .fields
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    }

    fn decode_basic(value: &str) -> String {
        let encoded = value.strip_prefix("Basic ").expect("Basic prefix");
        String::from_utf8(STANDARD.decode(encoded).expect("base64")).expect("utf8")
    }

    #[test]
    fn client_credentials_posts_grant_type_scope_and_client_auth() {
        let basic = config(
            &OAuth2Provider {
                default_scope: "read write".to_owned(),
                ..client_credentials_provider()
            },
            "OAuth2ClientSecret=secret",
        );
        let request =
            client_credentials_request(&basic, "https://issuer/token").expect("basic request");
        assert_eq!(field(&request, "grant_type"), Some("client_credentials"));
        assert_eq!(field(&request, "scope"), Some("read write"));
        assert_eq!(field(&request, "client_id"), Some("client"));
        assert_eq!(field(&request, "client_secret"), None);
        let authorization = request
            .basic_authorization
            .as_ref()
            .expect("Basic authorization")
            .expose()
            .clone();
        assert_eq!(decode_basic(&authorization), "client:secret");

        let post = config(
            &OAuth2Provider {
                client_auth: OAuth2ClientAuth::Oauth2ClientAuthPost as i32,
                ..client_credentials_provider()
            },
            "OAuth2ClientSecret=secret",
        );
        let request =
            client_credentials_request(&post, "https://issuer/token").expect("post request");
        assert_eq!(field(&request, "grant_type"), Some("client_credentials"));
        assert_eq!(field(&request, "client_secret"), Some("secret"));
        assert!(request.basic_authorization.is_none());

        // A public client has no secret; only the client id is sent.
        let mut public = config(&client_credentials_provider(), "OAuth2ClientSecret=secret");
        public.client_secret = None;
        let request =
            client_credentials_request(&public, "https://issuer/token").expect("public request");
        assert_eq!(field(&request, "client_id"), Some("client"));
        assert!(request.basic_authorization.is_none());
    }

    #[test]
    fn basic_client_authentication_uses_form_urlencoded_credentials() {
        let config = config(
            &OAuth2Provider {
                default_client_id: "id with space+colon:tilde~percent%".to_owned(),
                ..client_credentials_provider()
            },
            "OAuth2ClientSecret=sec ret+colon:~%",
        );
        let request = client_credentials_request(&config, "https://issuer/token").expect("request");
        let authorization = request
            .basic_authorization
            .as_ref()
            .expect("Basic authorization")
            .expose()
            .clone();
        // RFC 6749 §2.3.1 / HTML 4.01 Appendix B: space is '+', '*' '-' '.'
        // '_' are literal, and '+', ':', '~', and '%' are percent-encoded.
        assert_eq!(
            decode_basic(&authorization),
            "id+with+space%2Bcolon%3Atilde%7Epercent%25:sec+ret%2Bcolon%3A%7E%25"
        );
    }

    #[test]
    fn authorization_code_exchanges_code_with_verifier_and_configured_secret() {
        let config = config(
            &OAuth2Provider {
                client_auth: OAuth2ClientAuth::Oauth2ClientAuthPost as i32,
                default_scope: "openid".to_owned(),
                ..authorization_code_provider()
            },
            "OAuth2ClientSecret=secret",
        );
        let verifier = crate::oauth::pkce::CodeVerifier::generate().expect("verifier");
        let mut request = authorization_code_request(
            &config,
            "https://issuer/token",
            "authorization-code",
            verifier.expose(),
        )
        .expect("exchange request");
        assert_eq!(field(&request, "grant_type"), Some("authorization_code"));
        assert_eq!(field(&request, "code"), Some("authorization-code"));
        assert_eq!(
            field(&request, "redirect_uri"),
            Some(config.redirect_uri.as_str())
        );
        assert_eq!(field(&request, "client_id"), Some("client"));
        assert_eq!(field(&request, "code_verifier"), Some(verifier.expose()));
        assert_eq!(field(&request, "client_secret"), Some("secret"));

        let transport = FakeTransport::responding(
            200,
            r#"{"access_token":"access","token_type":"Bearer","expires_in":3600}"#,
        );
        let token = exchange(
            &transport,
            &mut request,
            Duration::from_secs(5),
            &TokenResponseFields::default(),
            None,
        )
        .expect("exchange");
        assert_eq!(token.access_token.expose(), "access");
        let sent = (*transport.request.lock_recover()).clone();
        assert_eq!(sent.url, "https://issuer/token");
        assert_eq!(
            sent.fields
                .iter()
                .find(|(name, _)| name == "code_verifier")
                .map(|(_, value)| value.as_str()),
            Some(verifier.expose())
        );
    }

    #[test]
    fn token_response_requires_access_token_and_bearer_type() {
        for body in [
            r#"{"token_type":"Bearer"}"#,
            r#"{"access_token":"","token_type":"Bearer"}"#,
            r#"{"access_token":"a"}"#,
            r#"{"access_token":"a","token_type":"MAC"}"#,
            "not json",
        ] {
            let response = HttpResponse {
                status: 200,
                headers: Vec::new(),
                body: Zeroizing::new(body.as_bytes().to_vec()),
            };
            let error =
                parse_token_response(&response, &TokenResponseFields::default()).expect_err(body);
            assert_eq!(error.sql_state, "HY000", "{body}");
        }

        let response = HttpResponse {
            status: 200,
            headers: Vec::new(),
            body: Zeroizing::new(
                br#"{"access_token":"a","token_type":"bearer","expires_in":60}"#.to_vec(),
            ),
        };
        let token =
            parse_token_response(&response, &TokenResponseFields::default()).expect("valid");
        assert_eq!(token.token_type, "bearer");
        assert_eq!(token.expires_in, Some(60));
        assert!(token.refresh_token.is_none());
    }

    #[test]
    fn token_response_uses_the_standard_field_names_by_default() {
        let response = HttpResponse {
            status: 200,
            headers: Vec::new(),
            body: Zeroizing::new(
                br#"{"access_token":"a","token_type":"Bearer","expires_in":60,"refresh_token":"r","scope":"read"}"#.to_vec(),
            ),
        };
        let token = parse_token_response(&response, &TokenResponseFields::default())
            .expect("standard names");
        assert_eq!(token.access_token.expose(), "a");
        assert_eq!(token.token_type, "Bearer");
        assert_eq!(token.expires_in, Some(60));
        assert_eq!(token.expiry_mode, ExpiryMode::RelativeSeconds);
        assert_eq!(
            token
                .refresh_token
                .as_ref()
                .map(|token| token.expose().as_str()),
            Some("r")
        );
        assert_eq!(token.scope.as_deref(), Some("read"));
    }

    fn renamed_fields() -> TokenResponseFields {
        TokenResponseFields {
            access_token: "renamed_access_token".to_owned(),
            token_type: "renamed_token_type".to_owned(),
            expires_in: "renamed_expires_in".to_owned(),
            refresh_token: "renamed_refresh_token".to_owned(),
            scope: "renamed_scope".to_owned(),
            expiry_mode: ExpiryMode::RelativeSeconds,
        }
    }

    #[test]
    fn token_response_renamed_fields_are_parsed_for_every_grant() {
        let config = config(&authorization_code_provider(), "OAuth2ClientSecret=secret");
        let body = r#"{"renamed_access_token":"access","renamed_token_type":"Bearer","renamed_expires_in":3600,"renamed_refresh_token":"refresh","renamed_scope":"read"}"#;
        let fields = renamed_fields();
        let requests = [
            client_credentials_request(&config, "https://issuer/token").expect("client request"),
            authorization_code_request(&config, "https://issuer/token", "code", "verifier")
                .expect("authorization request"),
            refresh_request(&config, "https://issuer/token", "seed").expect("refresh request"),
        ];
        for mut request in requests {
            let transport = FakeTransport::responding(200, body);
            let token = exchange(
                &transport,
                &mut request,
                Duration::from_secs(5),
                &fields,
                None,
            )
            .expect("renamed response");
            assert_eq!(token.access_token.expose(), "access");
            assert_eq!(token.token_type, "Bearer");
            assert_eq!(token.expires_in, Some(3600));
            assert_eq!(
                token
                    .refresh_token
                    .as_ref()
                    .map(|token| token.expose().as_str()),
                Some("refresh")
            );
            assert_eq!(token.scope.as_deref(), Some("read"));
        }

        // With a renamed map the standard names are ignored.
        let transport = FakeTransport::responding(
            200,
            r#"{"access_token":"a","token_type":"Bearer","expires_in":60}"#,
        );
        let mut request =
            client_credentials_request(&config, "https://issuer/token").expect("client request");
        let error = exchange(
            &transport,
            &mut request,
            Duration::from_secs(5),
            &fields,
            None,
        )
        .expect_err("standard names are ignored");
        assert_eq!(error.sql_state, "HY000");
    }

    #[test]
    fn missing_expires_in_keeps_unknown_expiry() {
        let fields = renamed_fields();
        for body in [
            r#"{"renamed_access_token":"a","renamed_token_type":"Bearer"}"#,
            r#"{"renamed_access_token":"a","renamed_token_type":"Bearer","renamed_expires_in":null}"#,
        ] {
            let response = HttpResponse {
                status: 200,
                headers: Vec::new(),
                body: Zeroizing::new(body.as_bytes().to_vec()),
            };
            let token = parse_token_response(&response, &fields).expect(body);
            assert_eq!(token.expires_in, None, "{body}");
        }
    }

    #[test]
    fn missing_refresh_token_keeps_the_fresh_or_interactive_fallback() {
        let fields = renamed_fields();
        let response = HttpResponse {
            status: 200,
            headers: Vec::new(),
            body: Zeroizing::new(
                br#"{"renamed_access_token":"a","renamed_token_type":"Bearer","refresh_token":"ignored"}"#.to_vec(),
            ),
        };
        let token = parse_token_response(&response, &fields).expect("token");
        assert!(
            token.refresh_token.is_none(),
            "the standard refresh_token name is ignored under a renamed map"
        );
    }

    #[test]
    fn token_error_is_classified_by_error_code_never_the_body() {
        let invalid_grant = HttpResponse {
            status: 400,
            headers: Vec::new(),
            body: Zeroizing::new(
                br#"{"error":"invalid_grant","error_description":"body-sentinel"}"#.to_vec(),
            ),
        };
        let error = parse_token_response(&invalid_grant, &TokenResponseFields::default())
            .expect_err("invalid grant");
        assert_eq!(error.sql_state, "28000");
        assert!(error.is_invalid_grant());
        assert!(error.message.contains("invalid_grant"), "{}", error.message);
        assert!(
            !error.message.contains("body-sentinel"),
            "{}",
            error.message
        );

        let access_denied = HttpResponse {
            status: 400,
            headers: Vec::new(),
            body: Zeroizing::new(br#"{"error":"access_denied"}"#.to_vec()),
        };
        let error = parse_token_response(&access_denied, &TokenResponseFields::default())
            .expect_err("access denied");
        assert_eq!(error.sql_state, "28000");
        assert!(!error.is_invalid_grant());

        // A non-success status without an OAuth error is an endpoint failure,
        // and the raw body is never echoed.
        let body_sentinel = HttpResponse {
            status: 500,
            headers: Vec::new(),
            body: Zeroizing::new(b"body-sentinel".to_vec()),
        };
        let error = parse_token_response(&body_sentinel, &TokenResponseFields::default())
            .expect_err("http error");
        assert_eq!(error.sql_state, "08001");
        assert!(
            !error.message.contains("body-sentinel"),
            "{}",
            error.message
        );
    }

    #[test]
    fn provider_http_timeout_bounds_the_request() {
        use std::time::Instant;

        use crate::oauth::http::{ScriptedTransport, TokenMode};

        let provider = OAuth2Provider {
            http_timeout_ms: 50,
            ..client_credentials_provider()
        };
        let bounded = config(&provider, "OAuth2ClientSecret=secret");
        assert_eq!(bounded.http_timeout, Duration::from_millis(50));
        let mut request =
            client_credentials_request(&bounded, "https://issuer/token").expect("request");
        let transport = ScriptedTransport::new().token(TokenMode::Stalled);
        let started = Instant::now();
        let error = exchange(
            &transport,
            &mut request,
            bounded.http_timeout,
            &TokenResponseFields::default(),
            None,
        )
        .expect_err("the stalled request exceeds the provider timeout");
        let elapsed = started.elapsed();
        assert_eq!(error.sql_state, "08001");
        assert!(
            elapsed >= Duration::from_millis(50) && elapsed < Duration::from_secs(2),
            "the request must be bounded by the provider timeout: {elapsed:?}"
        );
        let recorded = transport.token_requests();
        assert_eq!(recorded.len(), 1);
        assert_eq!(recorded[0].timeout, Duration::from_millis(50));

        // Zero means the 30000 ms default.
        let provider = OAuth2Provider {
            http_timeout_ms: 0,
            ..client_credentials_provider()
        };
        let defaulted = config(&provider, "OAuth2ClientSecret=secret");
        assert_eq!(defaulted.http_timeout, Duration::from_millis(30000));
        let mut request =
            client_credentials_request(&defaulted, "https://issuer/token").expect("request");
        let transport = ScriptedTransport::new();
        exchange(
            &transport,
            &mut request,
            defaulted.http_timeout,
            &TokenResponseFields::default(),
            None,
        )
        .expect("successful token");
        let recorded = transport.token_requests();
        assert_eq!(recorded.len(), 1);
        assert_eq!(recorded[0].timeout, Duration::from_millis(30000));
    }

    #[test]
    fn redirect_status_is_protocol_error() {
        struct RedirectRecordingTransport {
            bodies: Mutex<Vec<String>>,
        }

        impl HttpTransport for RedirectRecordingTransport {
            fn get_json(&self, _: &str, _: Duration) -> Result<HttpResponse, HttpError> {
                panic!("a token exchange must not GET")
            }

            fn post_form(
                &self,
                request: &mut FormRequest,
                _: Duration,
            ) -> Result<HttpResponse, HttpError> {
                let body = crate::oauth::http::encode_form(request);
                self.bodies.lock_recover().push(body.to_string());
                Ok(HttpResponse {
                    status: 307,
                    headers: Vec::new(),
                    body: Zeroizing::new(br#"{"error":"invalid_grant"}"#.to_vec()),
                })
            }
        }

        let config = config(
            &OAuth2Provider {
                client_auth: OAuth2ClientAuth::Oauth2ClientAuthPost as i32,
                ..authorization_code_provider()
            },
            "OAuth2ClientSecret=client-secret-sentinel",
        );
        let mut request = refresh_request(&config, "https://issuer/token", "refresh-sentinel")
            .expect("refresh request");
        let transport = RedirectRecordingTransport {
            bodies: Mutex::new(Vec::new()),
        };
        let error = exchange(
            &transport,
            &mut request,
            Duration::from_secs(5),
            &TokenResponseFields::default(),
            None,
        )
        .expect_err("a redirect is a protocol error");
        assert_eq!(error.sql_state, "HY000");
        let bodies = transport.bodies.lock_recover();
        assert_eq!(bodies.len(), 1, "exactly one request is recorded");
        assert_eq!(bodies[0].matches("refresh-sentinel").count(), 1);
        assert_eq!(bodies[0].matches("client-secret-sentinel").count(), 1);
        for (name, value) in &request.fields {
            if matches!(name.as_str(), "refresh_token" | "client_secret") {
                assert!(value.is_empty(), "{name} is zeroized after encoding");
            }
        }
    }

    struct FakeTransport {
        status: u16,
        body: String,
        request: Mutex<FormRequest>,
    }

    impl FakeTransport {
        fn responding(status: u16, body: &str) -> Self {
            Self {
                status,
                body: body.to_owned(),
                request: Mutex::new(FormRequest {
                    url: String::new(),
                    fields: Vec::new(),
                    basic_authorization: None,
                }),
            }
        }
    }

    impl HttpTransport for FakeTransport {
        fn get_json(&self, _: &str, _: Duration) -> Result<HttpResponse, HttpError> {
            panic!("a token exchange must not GET")
        }

        fn post_form(
            &self,
            request: &mut FormRequest,
            _: Duration,
        ) -> Result<HttpResponse, HttpError> {
            let copy = FormRequest {
                url: request.url.clone(),
                fields: request.fields.clone(),
                basic_authorization: request.basic_authorization.clone(),
            };
            *self.request.lock_recover() = copy;
            Ok(HttpResponse {
                status: self.status,
                headers: Vec::new(),
                body: Zeroizing::new(self.body.as_bytes().to_vec()),
            })
        }
    }

    #[test]
    fn parsed_token_response_secrets_stay_secret_and_redacted() {
        let response = HttpResponse {
            status: 200,
            headers: Vec::new(),
            body: Zeroizing::new(
                br#"{"access_token":"access-sentinel","token_type":"Bearer","refresh_token":"refresh-sentinel","id_token":"id-token-sentinel","error_description":"error-description-sentinel"}"#.to_vec(),
            ),
        };
        let token = parse_token_response(&response, &TokenResponseFields::default())
            .expect("token response");
        let access_token: &Secret<String> = &token.access_token;
        assert_eq!(access_token.expose(), "access-sentinel");
        let refresh_token: &Option<Secret<String>> = &token.refresh_token;
        assert_eq!(
            refresh_token.as_ref().expect("refresh token").expose(),
            "refresh-sentinel"
        );
        let rendered = format!("{token:?}");
        assert!(rendered.contains("Secret(***)"), "{rendered}");
        for sentinel in [
            "access-sentinel",
            "refresh-sentinel",
            "id-token-sentinel",
            "error-description-sentinel",
        ] {
            assert!(!rendered.contains(sentinel), "{rendered}");
        }
    }
}
