//! OpenID Connect Discovery 1.0 (ADR 0009 decision 6).
//!
//! `<issuer>/.well-known/openid-configuration` is fetched over HTTPS when an
//! endpoint is absent and an issuer is known. The document's `issuer` must
//! match the configured issuer after exactly one trailing slash is removed from
//! each side. Metadata is cached per issuer for the process lifetime.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use serde_json::{Map, Value};

use crate::oauth::http::HttpTransport;
use crate::odbc::auth::AuthError;

/// The endpoints discovery supplies.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DiscoveryMetadata {
    pub issuer: String,
    pub authorization_endpoint: Option<String>,
    pub token_endpoint: String,
    pub device_authorization_endpoint: Option<String>,
}

/// A per-issuer metadata cache. The engine uses [`global_cache`]; tests build a
/// local one so they never share state.
#[derive(Default)]
pub(crate) struct DiscoveryCache {
    entries: Mutex<HashMap<String, DiscoveryMetadata>>,
}

impl DiscoveryCache {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    fn get(&self, issuer: &str) -> Option<DiscoveryMetadata> {
        self.entries
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .get(issuer)
            .cloned()
    }

    fn insert(&self, issuer: String, metadata: DiscoveryMetadata) {
        self.entries
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .insert(issuer, metadata);
    }
}

/// The process-lifetime metadata cache.
pub(crate) fn global_cache() -> &'static DiscoveryCache {
    static CACHE: OnceLock<DiscoveryCache> = OnceLock::new();
    CACHE.get_or_init(DiscoveryCache::new)
}

/// Fetch or reuse the metadata for `issuer`.
pub(crate) fn discover(
    issuer: &str,
    transport: &dyn HttpTransport,
    timeout: Duration,
) -> Result<DiscoveryMetadata, AuthError> {
    discover_with_cache(global_cache(), issuer, transport, timeout)
}

/// Fetch or reuse metadata against an explicit cache.
pub(crate) fn discover_with_cache(
    cache: &DiscoveryCache,
    issuer: &str,
    transport: &dyn HttpTransport,
    timeout: Duration,
) -> Result<DiscoveryMetadata, AuthError> {
    let key = strip_one_trailing_slash(issuer).to_owned();
    if let Some(metadata) = cache.get(&key) {
        return Ok(metadata);
    }

    let url = format!("{key}/.well-known/openid-configuration");
    let response = transport.get_json(&url, timeout).map_err(|error| {
        AuthError::connection(format!(
            "the OIDC discovery request failed: {}",
            error.message
        ))
    })?;
    if !(200..300).contains(&response.status) {
        return Err(AuthError::connection(format!(
            "the OIDC discovery endpoint returned HTTP {}",
            response.status
        )));
    }

    let metadata = parse(&key, &response.body)?;
    cache.insert(key, metadata.clone());
    Ok(metadata)
}

/// Remove exactly one trailing `/` (the spec's trailing-slash rule).
fn strip_one_trailing_slash(value: &str) -> &str {
    value.strip_suffix('/').unwrap_or(value)
}

fn parse(configured_issuer: &str, body: &[u8]) -> Result<DiscoveryMetadata, AuthError> {
    let value: Value = serde_json::from_slice(body)
        .map_err(|_| AuthError::protocol("the OIDC discovery document is not valid JSON"))?;
    let object = value
        .as_object()
        .ok_or_else(|| AuthError::protocol("the OIDC discovery document is not a JSON object"))?;

    let issuer = required_string(object, "issuer")?;
    let authorization_endpoint = optional_string(object, "authorization_endpoint");
    let token_endpoint = required_string(object, "token_endpoint")?;
    let device_authorization_endpoint = optional_string(object, "device_authorization_endpoint");

    if strip_one_trailing_slash(&issuer) != strip_one_trailing_slash(configured_issuer) {
        return Err(AuthError::config(
            "the OIDC discovery issuer does not match the configured OAuth2Issuer",
        ));
    }
    for endpoint in [
        authorization_endpoint.as_deref(),
        Some(token_endpoint.as_str()),
        device_authorization_endpoint.as_deref(),
    ]
    .into_iter()
    .flatten()
    {
        if !endpoint.to_ascii_lowercase().starts_with("https://") {
            return Err(AuthError::protocol(
                "the OIDC discovery endpoints must use https",
            ));
        }
    }

    Ok(DiscoveryMetadata {
        issuer,
        authorization_endpoint,
        token_endpoint,
        device_authorization_endpoint,
    })
}

/// The device authorization endpoint a device-flow discovery document must
/// supply (RFC 8628 §4; ADR 0009 decision 6).
pub(crate) fn device_authorization_endpoint(endpoint: Option<&str>) -> Result<&str, AuthError> {
    endpoint.ok_or_else(|| {
        AuthError::protocol(
            "the OIDC discovery document is missing the required 'device_authorization_endpoint' field",
        )
    })
}

fn optional_string(object: &Map<String, Value>, field: &str) -> Option<String> {
    object
        .get(field)
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
}

fn required_string(object: &Map<String, Value>, field: &str) -> Result<String, AuthError> {
    object
        .get(field)
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
        .ok_or_else(|| {
            AuthError::protocol(format!(
                "the OIDC discovery document is missing the required '{field}' field"
            ))
        })
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;
    use crate::oauth::http::{HttpError, HttpResponse};

    struct FakeTransport {
        requests: Mutex<Vec<String>>,
        response: Result<HttpResponse, HttpError>,
        count: AtomicUsize,
    }

    impl FakeTransport {
        fn responding(body: &str) -> Self {
            Self {
                requests: Mutex::new(Vec::new()),
                response: Ok(HttpResponse {
                    status: 200,
                    headers: Vec::new(),
                    body: body.as_bytes().to_vec(),
                }),
                count: AtomicUsize::new(0),
            }
        }

        fn failing() -> Self {
            Self {
                requests: Mutex::new(Vec::new()),
                response: Err(HttpError::new("TLS handshake failed")),
                count: AtomicUsize::new(0),
            }
        }

        fn requests(&self) -> Vec<String> {
            self.requests.lock().expect("requests").clone()
        }
    }

    impl HttpTransport for FakeTransport {
        fn get_json(&self, url: &str, _: Duration) -> Result<HttpResponse, HttpError> {
            self.count.fetch_add(1, Ordering::SeqCst);
            self.requests.lock().expect("requests").push(url.to_owned());
            self.response.clone()
        }

        fn post_form(
            &self,
            _: &crate::oauth::http::FormRequest,
            _: Duration,
        ) -> Result<HttpResponse, HttpError> {
            panic!("discovery must not POST")
        }
    }

    fn document(issuer: &str, authorization: &str, token: &str) -> String {
        format!(
            r#"{{"issuer":"{issuer}","authorization_endpoint":"{authorization}","token_endpoint":"{token}"}}"#
        )
    }

    fn discover(transport: &FakeTransport, issuer: &str) -> Result<DiscoveryMetadata, AuthError> {
        discover_with_cache(
            &DiscoveryCache::new(),
            issuer,
            transport,
            Duration::from_secs(5),
        )
    }

    #[test]
    fn discovery_fetches_the_well_known_document() {
        let transport = FakeTransport::responding(&document(
            "https://issuer.example",
            "https://issuer.example/authorize",
            "https://issuer.example/token",
        ));
        let metadata = discover(&transport, "https://issuer.example").expect("discovery");
        assert_eq!(
            transport.requests(),
            vec!["https://issuer.example/.well-known/openid-configuration"]
        );
        assert_eq!(metadata.token_endpoint, "https://issuer.example/token");

        // Exactly one trailing slash is removed, so there is no double slash.
        let transport = FakeTransport::responding(&document(
            "https://issuer.example",
            "https://issuer.example/authorize",
            "https://issuer.example/token",
        ));
        discover(&transport, "https://issuer.example/").expect("trailing slash");
        assert_eq!(
            transport.requests(),
            vec!["https://issuer.example/.well-known/openid-configuration"]
        );
    }

    #[test]
    fn discovery_issuer_must_match_exactly_with_trailing_slash_normalized() {
        let mismatch = FakeTransport::responding(&document(
            "https://other.example",
            "https://other.example/authorize",
            "https://other.example/token",
        ));
        let error = discover(&mismatch, "https://issuer.example").expect_err("mismatch");
        assert_eq!(error.sql_state, "IM001");

        let normalized = FakeTransport::responding(&document(
            "https://issuer.example/",
            "https://issuer.example/authorize",
            "https://issuer.example/token",
        ));
        discover(&normalized, "https://issuer.example").expect("trailing slash normalized");
    }

    #[test]
    fn discovery_requires_https_present_endpoints() {
        let missing = FakeTransport::responding(
            r#"{"issuer":"https://issuer.example","authorization_endpoint":"https://issuer.example/authorize"}"#,
        );
        let error = discover(&missing, "https://issuer.example").expect_err("missing token");
        assert_eq!(error.sql_state, "HY000");

        let insecure = FakeTransport::responding(&document(
            "https://issuer.example",
            "http://issuer.example/authorize",
            "https://issuer.example/token",
        ));
        let error = discover(&insecure, "https://issuer.example").expect_err("http endpoint");
        assert_eq!(error.sql_state, "HY000");
    }

    #[test]
    fn malformed_discovery_metadata_is_hy000() {
        for body in [
            "not json",
            r#"{"issuer":"https://issuer.example","authorization_endpoint":"https://issuer.example/authorize"}"#,
            r#"{"authorization_endpoint":"https://issuer.example/authorize","token_endpoint":"https://issuer.example/token"}"#,
        ] {
            let transport = FakeTransport::responding(body);
            let error = discover(&transport, "https://issuer.example").expect_err(body);
            assert_eq!(error.sql_state, "HY000", "{body}");
        }
    }

    #[test]
    fn discovery_network_or_tls_failure_is_08001() {
        let transport = FakeTransport::failing();
        let error = discover(&transport, "https://issuer.example").expect_err("transport");
        assert_eq!(error.sql_state, "08001");
    }

    #[test]
    fn discovery_supplies_the_device_authorization_endpoint() {
        let transport = FakeTransport::responding(
            r#"{"issuer":"https://issuer.example","token_endpoint":"https://issuer.example/token","device_authorization_endpoint":"https://issuer.example/device"}"#,
        );
        let metadata = discover(&transport, "https://issuer.example").expect("discovery");
        assert_eq!(
            metadata.device_authorization_endpoint.as_deref(),
            Some("https://issuer.example/device")
        );
        assert_eq!(
            device_authorization_endpoint(metadata.device_authorization_endpoint.as_deref())
                .expect("device endpoint"),
            "https://issuer.example/device"
        );
    }

    #[test]
    fn discovery_without_a_device_authorization_endpoint_is_hy000() {
        let transport = FakeTransport::responding(
            r#"{"issuer":"https://issuer.example","token_endpoint":"https://issuer.example/token"}"#,
        );
        let metadata = discover(&transport, "https://issuer.example")
            .expect("the device endpoint is optional in the document");
        let error =
            device_authorization_endpoint(metadata.device_authorization_endpoint.as_deref())
                .expect_err("missing device endpoint");
        assert_eq!(error.sql_state, "HY000");
    }

    #[test]
    fn discovery_non_https_device_authorization_endpoint_is_hy000() {
        let transport = FakeTransport::responding(
            r#"{"issuer":"https://issuer.example","token_endpoint":"https://issuer.example/token","device_authorization_endpoint":"http://issuer.example/device"}"#,
        );
        let error = discover(&transport, "https://issuer.example").expect_err("http endpoint");
        assert_eq!(error.sql_state, "HY000");
    }

    #[test]
    fn discovery_metadata_is_cached_per_issuer_for_the_process_lifetime() {
        let transport = FakeTransport::responding(&document(
            "https://issuer.example",
            "https://issuer.example/authorize",
            "https://issuer.example/token",
        ));
        let cache = DiscoveryCache::new();
        discover_with_cache(
            &cache,
            "https://issuer.example",
            &transport,
            Duration::from_secs(5),
        )
        .expect("first");
        discover_with_cache(
            &cache,
            "https://issuer.example",
            &transport,
            Duration::from_secs(5),
        )
        .expect("second");
        assert_eq!(transport.count.load(Ordering::SeqCst), 1);
    }
}
