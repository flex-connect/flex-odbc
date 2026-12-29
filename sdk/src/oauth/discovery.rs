//! OpenID Connect Discovery 1.0 (ADR 0009 decision 6).
//!
//! An explicit discovery URL is fetched exactly as supplied over HTTPS; with no
//! discovery URL, `<issuer>/.well-known/openid-configuration` is fetched when an
//! endpoint is absent and an issuer is known. When an issuer is supplied
//! (explicit or sidecar) the document's `issuer` must match it after exactly
//! one trailing slash is removed from each side; with no supplied issuer the
//! document's issuer is adopted. Metadata is cached under the normalized
//! supplied issuer, else the exact discovery URL, for a fixed five-minute TTL
//! measured from fetch completion on a monotonic clock.

use std::collections::HashMap;
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::time::Duration;

use serde_json::{Map, Value};

use crate::auth_error::AuthError;
use crate::oauth::http::{HttpTransport, reject_redirect};
use crate::sync::{CondvarExt, MutexExt};

/// The fixed metadata lifetime, measured from fetch completion (ADR 0009
/// decision 6). It has no configuration key.
const DISCOVERY_TTL: Duration = Duration::from_secs(300);

/// The fixed entry bound, the same as the persistent token store's cap.
const MAX_ENTRIES: usize = crate::oauth::protected_store::MAX_ENTRIES;

/// The bounded slice a follower waits on the flight condition variable before
/// re-checking its caller's cancellation predicate.
const DISCOVERY_WAIT_INTERVAL: Duration = Duration::from_millis(5);

/// The endpoints discovery supplies.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DiscoveryMetadata {
    pub issuer: String,
    pub authorization_endpoint: Option<String>,
    pub token_endpoint: String,
    pub device_authorization_endpoint: Option<String>,
}

/// One cached document and the monotonic time its fetch completed.
struct CacheEntry {
    metadata: DiscoveryMetadata,
    fetched_at: Duration,
}

/// One in-flight fetch, shared by every acquisition for the same issuer.
struct Flight {
    result: Mutex<Option<Result<DiscoveryMetadata, AuthError>>>,
    done: Condvar,
    #[cfg(test)]
    waiters: std::sync::atomic::AtomicUsize,
}

impl Flight {
    fn new() -> Self {
        Self {
            result: Mutex::new(None),
            done: Condvar::new(),
            #[cfg(test)]
            waiters: std::sync::atomic::AtomicUsize::new(0),
        }
    }
}

/// Releases a leader's flight when its scope ends. On an unwind before the
/// result was published, waiters receive a protocol error instead of blocking
/// forever, and the flight is always removed.
struct LeaderGuard<'a> {
    cache: &'a DiscoveryCache,
    key: String,
    flight: Arc<Flight>,
    published: bool,
}

impl Drop for LeaderGuard<'_> {
    fn drop(&mut self) {
        if !self.published {
            let error = AuthError::protocol("the OIDC discovery fetch panicked");
            let mut published = self.flight.result.lock_recover();
            *published = Some(Err(error));
            self.flight.done.notify_all();
        }
        self.cache.flights.lock_recover().remove(&self.key);
    }
}

/// A per-issuer metadata cache. The engine uses [`global_cache`]; tests build a
/// local one so they never share state.
#[derive(Default)]
pub(crate) struct DiscoveryCache {
    entries: Mutex<HashMap<String, CacheEntry>>,
    flights: Mutex<HashMap<String, Arc<Flight>>>,
}

impl DiscoveryCache {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    /// A metadata clone when the entry is younger than [`DISCOVERY_TTL`]. A
    /// stale entry is never served.
    fn fresh(&self, key: &str, now: Duration) -> Option<DiscoveryMetadata> {
        let entries = self.entries.lock_recover();
        entries.get(key).and_then(|entry| {
            (now.saturating_sub(entry.fetched_at) < DISCOVERY_TTL).then(|| entry.metadata.clone())
        })
    }

    /// Fetch `key` once, sharing the result with every concurrent acquisition.
    ///
    /// The leader runs `fetch` without holding a lock; a waiter blocks until
    /// the leader publishes. A success replaces the entry and sets its
    /// `fetched_at` to the clock reading taken after the fetch returned; a
    /// failure leaves any previous entry unchanged and is returned to every
    /// waiter. A non-forced leader re-checks freshness after it wins the
    /// flight, so a delayed acquisition cannot issue a second GET for an entry
    /// a previous leader already refreshed.
    fn acquire<F>(
        &self,
        key: &str,
        cancel: &dyn Fn() -> bool,
        clock: &dyn Fn() -> Duration,
        reuse_fresh: bool,
        fetch: F,
    ) -> Result<DiscoveryMetadata, AuthError>
    where
        F: FnOnce() -> Result<DiscoveryMetadata, AuthError>,
    {
        let (flight, leader) = {
            let mut flights = self.flights.lock_recover();
            match flights.get(key) {
                Some(flight) => (Arc::clone(flight), false),
                None => {
                    let flight = Arc::new(Flight::new());
                    flights.insert(key.to_owned(), Arc::clone(&flight));
                    (flight, true)
                }
            }
        };

        if leader {
            let mut guard = LeaderGuard {
                cache: self,
                key: key.to_owned(),
                flight: Arc::clone(&flight),
                published: false,
            };
            let result = if reuse_fresh {
                match self.fresh(key, clock()) {
                    Some(metadata) => Ok(metadata),
                    None => {
                        let fetched = fetch();
                        self.store(key, fetched, clock())
                    }
                }
            } else {
                let fetched = fetch();
                self.store(key, fetched, clock())
            };
            {
                let mut published = flight.result.lock_recover();
                *published = Some(result.clone());
                flight.done.notify_all();
            }
            guard.published = true;
            result
        } else {
            #[cfg(test)]
            flight
                .waiters
                .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            let mut published = flight.result.lock_recover();
            loop {
                if let Some(result) = published.as_ref() {
                    return result.clone();
                }
                if cancel() {
                    return Err(AuthError::timeout("the OIDC discovery wait was canceled"));
                }
                let (guard, _) = flight
                    .done
                    .wait_timeout_recover(published, DISCOVERY_WAIT_INTERVAL);
                published = guard;
            }
        }
    }

    /// Store a successful fetch and return it. `fetched_at` is the clock
    /// reading taken after the fetch completed. The map is kept at
    /// [`MAX_ENTRIES`] by evicting the entry with the smallest `fetched_at`,
    /// never the one just stored.
    fn store(
        &self,
        key: &str,
        result: Result<DiscoveryMetadata, AuthError>,
        fetched_at: Duration,
    ) -> Result<DiscoveryMetadata, AuthError> {
        if let Ok(metadata) = &result {
            let mut entries = self.entries.lock_recover();
            entries.insert(
                key.to_owned(),
                CacheEntry {
                    metadata: metadata.clone(),
                    fetched_at,
                },
            );
            if entries.len() > MAX_ENTRIES {
                let victim = entries
                    .iter()
                    .filter(|(candidate, _)| candidate.as_str() != key)
                    .min_by_key(|(_, entry)| entry.fetched_at)
                    .map(|(candidate, _)| candidate.as_str().to_owned());
                if let Some(victim) = victim {
                    entries.remove(&victim);
                }
            }
        }
        result
    }

    /// How many acquisitions are waiting on the in-flight fetch for `key`.
    #[cfg(test)]
    fn waiters(&self, key: &str) -> usize {
        self.flights
            .lock_recover()
            .get(key)
            .map(|flight| flight.waiters.load(std::sync::atomic::Ordering::SeqCst))
            .unwrap_or(0)
    }
}

/// The process-global metadata cache.
pub(crate) fn global_cache() -> &'static DiscoveryCache {
    static CACHE: OnceLock<DiscoveryCache> = OnceLock::new();
    CACHE.get_or_init(DiscoveryCache::new)
}

/// The discovery point metadata is fetched from (ADR 0009 decision 6, §2).
///
/// An explicit discovery URL is fetched exactly as supplied; otherwise an
/// issuer-derived `<issuer>/.well-known/openid-configuration` is fetched. The
/// supplied issuer is matched against the document when known (explicit or
/// sidecar), and the same normalized issuer keys the cache entry; with no
/// supplied issuer the exact discovery URL keys it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DiscoveryPoint {
    url: String,
    issuer: Option<String>,
    cache_key: String,
}

impl DiscoveryPoint {
    /// The discovery point for an explicit discovery URL, else an issuer.
    ///
    /// The explicit discovery URL wins over the issuer; both are already
    /// resolved for the sidecar/application precedence before this point.
    pub(crate) fn new(discovery_url: Option<&str>, issuer: Option<&str>) -> Option<Self> {
        let issuer = issuer.filter(|value| !value.is_empty());
        if let Some(url) = discovery_url.filter(|value| !value.is_empty()) {
            let cache_key = issuer
                .map(|issuer| strip_one_trailing_slash(issuer).to_owned())
                .unwrap_or_else(|| url.to_owned());
            return Some(Self {
                url: url.to_owned(),
                issuer: issuer.map(str::to_owned),
                cache_key,
            });
        }
        issuer.map(|issuer| {
            let normalized = strip_one_trailing_slash(issuer);
            Self {
                url: format!("{normalized}/.well-known/openid-configuration"),
                issuer: Some(issuer.to_owned()),
                cache_key: normalized.to_owned(),
            }
        })
    }

    /// The metadata cache key: the normalized supplied issuer when known, else
    /// the exact discovery URL.
    fn cache_key(&self) -> &str {
        &self.cache_key
    }
}

/// Fetch or reuse the metadata for `point`.
pub(crate) fn discover(
    point: &DiscoveryPoint,
    transport: &dyn HttpTransport,
    timeout: Duration,
    clock: &dyn Fn() -> Duration,
    cancel: &dyn Fn() -> bool,
) -> Result<DiscoveryMetadata, AuthError> {
    discover_with_cache(global_cache(), point, transport, timeout, clock, cancel)
}

/// Fetch or reuse metadata against an explicit cache and clock source.
///
/// `clock` is read for the freshness check and again after a fetch returns, so
/// `fetched_at` is the monotonic time the fetch completed.
pub(crate) fn discover_with_cache(
    cache: &DiscoveryCache,
    point: &DiscoveryPoint,
    transport: &dyn HttpTransport,
    timeout: Duration,
    clock: &dyn Fn() -> Duration,
    cancel: &dyn Fn() -> bool,
) -> Result<DiscoveryMetadata, AuthError> {
    let key = point.cache_key();
    if let Some(metadata) = cache.fresh(key, clock()) {
        return Ok(metadata);
    }
    cache.acquire(key, cancel, clock, true, || {
        fetch(point, transport, timeout)
    })
}

/// Force one metadata re-fetch, bypassing the freshness check, against an
/// explicit cache and clock source. The completion reading is stored.
pub(crate) fn refetch_with_cache(
    cache: &DiscoveryCache,
    point: &DiscoveryPoint,
    transport: &dyn HttpTransport,
    timeout: Duration,
    clock: &dyn Fn() -> Duration,
    cancel: &dyn Fn() -> bool,
) -> Result<DiscoveryMetadata, AuthError> {
    cache.acquire(point.cache_key(), cancel, clock, false, || {
        fetch(point, transport, timeout)
    })
}

/// Fetch and parse one discovery document.
fn fetch(
    point: &DiscoveryPoint,
    transport: &dyn HttpTransport,
    timeout: Duration,
) -> Result<DiscoveryMetadata, AuthError> {
    let response = transport.get_json(&point.url, timeout).map_err(|error| {
        AuthError::transport(format!(
            "the OIDC discovery request failed: {}",
            error.message
        ))
    })?;
    reject_redirect(response.status)?;
    if !(200..300).contains(&response.status) {
        return Err(AuthError::connection(format!(
            "the OIDC discovery endpoint returned HTTP {}",
            response.status
        )));
    }
    parse(point, &response.body)
}

/// The best-effort metadata re-fetch after a token request's transport failure
/// (ADR 0009 decision 6).
///
/// When the token endpoint came from discovery and the request failed with a
/// transport error, one forced re-fetch of the same discovery point runs. The
/// caller keeps the original error and does not retry the token request; a
/// failed re-fetch leaves the previous metadata unchanged.
pub(crate) struct TokenFailureRefetch<'a> {
    cache: &'a DiscoveryCache,
    point: Option<DiscoveryPoint>,
    transport: &'a dyn HttpTransport,
    timeout: Duration,
    clock: &'a dyn Fn() -> Duration,
    cancel: &'a dyn Fn() -> bool,
}

impl<'a> TokenFailureRefetch<'a> {
    pub(crate) fn new(
        cache: &'a DiscoveryCache,
        point: Option<DiscoveryPoint>,
        transport: &'a dyn HttpTransport,
        timeout: Duration,
        clock: &'a dyn Fn() -> Duration,
        cancel: &'a dyn Fn() -> bool,
    ) -> Self {
        Self {
            cache,
            point,
            transport,
            timeout,
            clock,
            cancel,
        }
    }

    /// Return `token` unchanged, after at most one forced re-fetch when it is a
    /// transport failure against a discovered endpoint.
    pub(crate) fn guard<T>(
        &self,
        token_discovered: bool,
        token: Result<T, AuthError>,
    ) -> Result<T, AuthError> {
        if token_discovered
            && let Some(point) = &self.point
            && let Err(error) = &token
            && error.is_transport()
        {
            drop(refetch_with_cache(
                self.cache,
                point,
                self.transport,
                self.timeout,
                self.clock,
                self.cancel,
            ));
        }
        token
    }
}

/// A scripted monotonic clock for the discovery TTL tests.
pub struct ScriptedDiscoveryClock {
    now: Mutex<Duration>,
}

impl Default for ScriptedDiscoveryClock {
    fn default() -> Self {
        Self::new()
    }
}

impl ScriptedDiscoveryClock {
    /// A clock starting at zero.
    pub fn new() -> Self {
        Self {
            now: Mutex::new(Duration::ZERO),
        }
    }

    /// Advance the monotonic time.
    pub fn advance(&self, duration: Duration) {
        let mut now = self.now.lock_recover();
        *now = now.saturating_add(duration);
    }

    /// The current monotonic time.
    pub fn now(&self) -> Duration {
        *self.now.lock_recover()
    }
}

/// Test seam: the clock the discovery TTL uses instead of the system clock.
#[cfg(any(test, feature = "test-seams"))]
static SCRIPTED_DISCOVERY_CLOCK: Mutex<Option<Arc<ScriptedDiscoveryClock>>> = Mutex::new(None);

/// Install a scripted discovery clock and return a handle the caller keeps to
/// advance it.
#[cfg(any(test, feature = "test-seams"))]
pub fn install_scripted_discovery_clock(
    clock: ScriptedDiscoveryClock,
) -> Arc<ScriptedDiscoveryClock> {
    let clock = Arc::new(clock);
    *SCRIPTED_DISCOVERY_CLOCK.lock_recover() = Some(Arc::clone(&clock));
    clock
}

/// Remove and return the installed scripted discovery clock, if any.
#[cfg(any(test, feature = "test-seams"))]
pub fn take_scripted_discovery_clock() -> Option<Arc<ScriptedDiscoveryClock>> {
    SCRIPTED_DISCOVERY_CLOCK.lock_recover().take()
}

/// The installed scripted discovery clock, captured into an environment's
/// seams.
#[cfg(any(test, feature = "test-seams"))]
pub(crate) fn installed_clock() -> Option<Arc<ScriptedDiscoveryClock>> {
    SCRIPTED_DISCOVERY_CLOCK.lock_recover().clone()
}

/// Remove exactly one trailing `/` (the spec's trailing-slash rule).
fn strip_one_trailing_slash(value: &str) -> &str {
    value.strip_suffix('/').unwrap_or(value)
}

fn parse(point: &DiscoveryPoint, body: &[u8]) -> Result<DiscoveryMetadata, AuthError> {
    let value: Value = serde_json::from_slice(body)
        .map_err(|_| AuthError::protocol("the OIDC discovery document is not valid JSON"))?;
    let object = value
        .as_object()
        .ok_or_else(|| AuthError::protocol("the OIDC discovery document is not a JSON object"))?;

    let issuer = required_string(object, "issuer")?;
    let authorization_endpoint = optional_string(object, "authorization_endpoint");
    let token_endpoint = required_string(object, "token_endpoint")?;
    let device_authorization_endpoint = optional_string(object, "device_authorization_endpoint");

    // The issuer match applies only when an issuer is known; with no supplied
    // issuer the document's issuer is adopted without a match.
    if let Some(configured_issuer) = point.issuer.as_deref()
        && strip_one_trailing_slash(&issuer) != strip_one_trailing_slash(configured_issuer)
    {
        return Err(AuthError::config(
            "the OIDC discovery issuer does not match the configured sidecar provider issuer",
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
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{Arc, Mutex};

    use super::*;
    use crate::oauth::http::{FormRequest, HttpError, HttpResponse};
    use zeroize::Zeroizing;

    const TIMEOUT: Duration = Duration::from_secs(5);
    const ISSUER: &str = "https://issuer.example";
    const OTHER_ISSUER: &str = "https://other.example";

    /// A clock source frozen at one explicit reading.
    fn constant(now: Duration) -> impl Fn() -> Duration {
        move || now
    }

    /// Discovery by issuer, the shape most tests use.
    fn issuer_point(issuer: &str) -> DiscoveryPoint {
        DiscoveryPoint::new(None, Some(issuer)).expect("an issuer discovery point")
    }

    /// The issuer form of [`super::discover_with_cache`].
    fn discover_with_cache(
        cache: &DiscoveryCache,
        issuer: &str,
        transport: &dyn HttpTransport,
        timeout: Duration,
        clock: &dyn Fn() -> Duration,
    ) -> Result<DiscoveryMetadata, AuthError> {
        discover_with_cache_never(cache, &issuer_point(issuer), transport, timeout, clock)
    }

    /// The point form of [`super::discover_with_cache`] with a never-cancelled
    /// predicate for the existing non-cancel tests.
    fn discover_with_cache_never(
        cache: &DiscoveryCache,
        point: &DiscoveryPoint,
        transport: &dyn HttpTransport,
        timeout: Duration,
        clock: &dyn Fn() -> Duration,
    ) -> Result<DiscoveryMetadata, AuthError> {
        super::discover_with_cache(cache, point, transport, timeout, clock, &|| false)
    }

    fn response(body: &str) -> Result<HttpResponse, HttpError> {
        Ok(HttpResponse {
            status: 200,
            headers: Vec::new(),
            body: Zeroizing::new(body.as_bytes().to_vec()),
        })
    }

    fn network_failure() -> Result<HttpResponse, HttpError> {
        Err(HttpError::new("TLS handshake failed"))
    }

    /// A transport with a queue of discovery replies (the last repeats) and a
    /// token reply.
    struct FakeTransport {
        requests: Mutex<Vec<String>>,
        replies: Mutex<Vec<Result<HttpResponse, HttpError>>>,
        reply_index: AtomicUsize,
        post_reply: Mutex<Result<HttpResponse, HttpError>>,
        posts: AtomicUsize,
    }

    impl FakeTransport {
        fn responding(body: &str) -> Self {
            Self::sequence(vec![response(body)])
        }

        fn failing() -> Self {
            Self::sequence(vec![network_failure()])
        }

        fn sequence(replies: Vec<Result<HttpResponse, HttpError>>) -> Self {
            Self {
                requests: Mutex::new(Vec::new()),
                replies: Mutex::new(replies),
                reply_index: AtomicUsize::new(0),
                post_reply: Mutex::new(network_failure()),
                posts: AtomicUsize::new(0),
            }
        }

        fn requests(&self) -> Vec<String> {
            self.requests.lock_recover().clone()
        }

        fn gets(&self) -> usize {
            self.requests.lock_recover().len()
        }

        fn posts(&self) -> usize {
            self.posts.load(Ordering::SeqCst)
        }
    }

    impl HttpTransport for FakeTransport {
        fn get_json(&self, url: &str, _: Duration) -> Result<HttpResponse, HttpError> {
            self.requests.lock_recover().push(url.to_owned());
            let index = self.reply_index.fetch_add(1, Ordering::SeqCst);
            let replies = self.replies.lock_recover();
            replies
                .get(index)
                .cloned()
                .unwrap_or_else(|| replies.last().expect("a discovery reply").clone())
        }

        fn post_form(&self, _: &mut FormRequest, _: Duration) -> Result<HttpResponse, HttpError> {
            self.posts.fetch_add(1, Ordering::SeqCst);
            self.post_reply.lock_recover().clone()
        }
    }

    fn document(issuer: &str, authorization: &str, token: &str) -> String {
        format!(
            r#"{{"issuer":"{issuer}","authorization_endpoint":"{authorization}","token_endpoint":"{token}"}}"#
        )
    }

    fn issuer_document(issuer: &str) -> String {
        document(
            issuer,
            "https://issuer.example/authorize",
            "https://issuer.example/token",
        )
    }

    fn discover(transport: &FakeTransport, issuer: &str) -> Result<DiscoveryMetadata, AuthError> {
        discover_with_cache(
            &DiscoveryCache::new(),
            issuer,
            transport,
            TIMEOUT,
            &constant(Duration::ZERO),
        )
    }

    fn token_attempt(transport: &FakeTransport) -> Result<(), AuthError> {
        let mut request = FormRequest {
            url: "https://issuer.example/token".to_owned(),
            fields: vec![("grant_type".to_owned(), "client_credentials".to_owned())],
            basic_authorization: None,
        };
        transport
            .post_form(&mut request, TIMEOUT)
            .map(|_| ())
            .map_err(|error| AuthError::transport(error.message))
    }

    #[test]
    fn redirect_status_is_protocol_error() {
        let transport = FakeTransport::sequence(vec![Ok(HttpResponse {
            status: 307,
            headers: Vec::new(),
            body: Zeroizing::new(br#"{"issuer":"https://issuer.example"}"#.to_vec()),
        })]);
        let error = discover(&transport, "https://issuer.example")
            .expect_err("a redirect is a protocol error");
        assert_eq!(error.sql_state, "HY000");
        assert_eq!(transport.gets(), 1, "exactly one discovery GET is recorded");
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
    fn discovery_metadata_is_cached_per_issuer_for_the_ttl() {
        let transport = FakeTransport::sequence(vec![
            response(&issuer_document(ISSUER)),
            response(&document(
                OTHER_ISSUER,
                "https://other.example/authorize",
                "https://other.example/token",
            )),
        ]);
        let cache = DiscoveryCache::new();
        discover_with_cache(
            &cache,
            ISSUER,
            &transport,
            TIMEOUT,
            &constant(Duration::ZERO),
        )
        .expect("first");
        discover_with_cache(
            &cache,
            ISSUER,
            &transport,
            TIMEOUT,
            &constant(Duration::from_secs(299)),
        )
        .expect("reused within the TTL");
        // A trailing slash normalizes to the same entry.
        discover_with_cache(
            &cache,
            "https://issuer.example/",
            &transport,
            TIMEOUT,
            &constant(Duration::from_secs(299)),
        )
        .expect("normalized reuse");
        assert_eq!(
            transport.gets(),
            1,
            "the fresh entry must not be re-fetched"
        );

        // A different normalized issuer is a different key.
        discover_with_cache(
            &cache,
            OTHER_ISSUER,
            &transport,
            TIMEOUT,
            &constant(Duration::from_secs(299)),
        )
        .expect("a different issuer fetches");
        assert_eq!(transport.gets(), 2);
    }

    #[test]
    fn discovery_metadata_is_refetched_at_the_ttl_boundary() {
        let transport = FakeTransport::responding(&issuer_document(ISSUER));
        let cache = DiscoveryCache::new();
        discover_with_cache(
            &cache,
            ISSUER,
            &transport,
            TIMEOUT,
            &constant(Duration::ZERO),
        )
        .expect("first");
        discover_with_cache(
            &cache,
            ISSUER,
            &transport,
            TIMEOUT,
            &constant(Duration::from_secs(299)),
        )
        .expect("299 s is fresh");
        assert_eq!(transport.gets(), 1);

        discover_with_cache(
            &cache,
            ISSUER,
            &transport,
            TIMEOUT,
            &constant(Duration::from_secs(300)),
        )
        .expect("300 s is stale");
        assert_eq!(transport.gets(), 2, "exactly one re-fetch at the boundary");

        discover_with_cache(
            &cache,
            ISSUER,
            &transport,
            TIMEOUT,
            &constant(Duration::from_secs(599)),
        )
        .expect("299 s after the reset is fresh");
        assert_eq!(transport.gets(), 2);
        discover_with_cache(
            &cache,
            ISSUER,
            &transport,
            TIMEOUT,
            &constant(Duration::from_secs(600)),
        )
        .expect("300 s after the reset is stale");
        assert_eq!(transport.gets(), 3);
    }

    #[test]
    fn expired_discovery_refetch_failure_surfaces_the_discovery_mapping() {
        for (second, state) in [
            (response("{ this is not JSON"), "HY000"),
            (
                response(&document(
                    OTHER_ISSUER,
                    "https://other.example/authorize",
                    "https://other.example/token",
                )),
                "IM001",
            ),
            (network_failure(), "08001"),
        ] {
            let transport =
                FakeTransport::sequence(vec![response(&issuer_document(ISSUER)), second]);
            let cache = DiscoveryCache::new();
            discover_with_cache(
                &cache,
                ISSUER,
                &transport,
                TIMEOUT,
                &constant(Duration::ZERO),
            )
            .expect("seed");
            let error = discover_with_cache(
                &cache,
                ISSUER,
                &transport,
                TIMEOUT,
                &constant(Duration::from_secs(300)),
            )
            .expect_err("the stale entry is not served");
            assert_eq!(error.sql_state, state);
            assert_eq!(transport.gets(), 2);

            // The failed entry stays stale, so the next acquisition fetches
            // again instead of serving metadata past its TTL.
            let error = discover_with_cache(
                &cache,
                ISSUER,
                &transport,
                TIMEOUT,
                &constant(Duration::from_secs(301)),
            )
            .expect_err("the next acquisition fetches again");
            assert_eq!(error.sql_state, state);
            assert_eq!(transport.gets(), 3);
        }
    }

    /// A transport whose first GET blocks until a second acquisition joins the
    /// shared flight, then fails every GET.
    struct GatedFailingTransport {
        cache: Arc<DiscoveryCache>,
        key: String,
        gets: AtomicUsize,
    }

    impl HttpTransport for GatedFailingTransport {
        fn get_json(&self, _: &str, _: Duration) -> Result<HttpResponse, HttpError> {
            if self.gets.fetch_add(1, Ordering::SeqCst) == 0 {
                while self.cache.waiters(&self.key) == 0 {
                    std::thread::yield_now();
                }
            }
            network_failure()
        }

        fn post_form(&self, _: &mut FormRequest, _: Duration) -> Result<HttpResponse, HttpError> {
            panic!("discovery must not POST")
        }
    }

    #[test]
    fn discovery_refetch_is_single_flight_per_issuer() {
        let cache = Arc::new(DiscoveryCache::new());
        let seed = FakeTransport::responding(&issuer_document(ISSUER));
        discover_with_cache(&cache, ISSUER, &seed, TIMEOUT, &constant(Duration::ZERO))
            .expect("seed");

        let transport = Arc::new(GatedFailingTransport {
            cache: Arc::clone(&cache),
            key: ISSUER.to_owned(),
            gets: AtomicUsize::new(0),
        });
        let handles: Vec<_> = (0..2)
            .map(|_| {
                let cache = Arc::clone(&cache);
                let transport = Arc::clone(&transport);
                std::thread::spawn(move || {
                    discover_with_cache(
                        &cache,
                        ISSUER,
                        &*transport,
                        TIMEOUT,
                        &constant(Duration::from_secs(300)),
                    )
                })
            })
            .collect();

        let results: Vec<_> = handles
            .into_iter()
            .map(|handle| handle.join().expect("thread"))
            .collect();
        assert_eq!(
            transport.gets.load(Ordering::SeqCst),
            1,
            "two concurrent acquisitions share one GET"
        );
        for result in results {
            let error = result.expect_err("the shared failure");
            assert_eq!(error.sql_state, "08001");
        }
    }

    /// A transport whose first GET blocks until a waiter joins, then panics.
    struct PanickingTransport {
        cache: Arc<DiscoveryCache>,
        key: String,
        gets: AtomicUsize,
    }

    impl HttpTransport for PanickingTransport {
        fn get_json(&self, _: &str, _: Duration) -> Result<HttpResponse, HttpError> {
            if self.gets.fetch_add(1, Ordering::SeqCst) == 0 {
                while self.cache.waiters(&self.key) == 0 {
                    std::thread::yield_now();
                }
                panic!("the scripted discovery fetch panicked");
            }
            network_failure()
        }

        fn post_form(&self, _: &mut FormRequest, _: Duration) -> Result<HttpResponse, HttpError> {
            panic!("discovery must not POST")
        }
    }

    #[test]
    fn discovery_leader_panic_releases_the_flight() {
        let cache = Arc::new(DiscoveryCache::new());
        let transport = Arc::new(PanickingTransport {
            cache: Arc::clone(&cache),
            key: ISSUER.to_owned(),
            gets: AtomicUsize::new(0),
        });

        let leader = {
            let cache = Arc::clone(&cache);
            let transport = Arc::clone(&transport);
            std::thread::spawn(move || {
                drop(discover_with_cache(
                    &cache,
                    ISSUER,
                    &*transport,
                    TIMEOUT,
                    &constant(Duration::ZERO),
                ));
            })
        };
        // The leader inserts its flight before its first GET; wait for that GET
        // to start so the second acquisition becomes a waiter.
        while transport.gets.load(Ordering::SeqCst) == 0 {
            std::thread::yield_now();
        }

        let (sender, receiver) = std::sync::mpsc::channel();
        let waiter = {
            let cache = Arc::clone(&cache);
            let transport = Arc::clone(&transport);
            std::thread::spawn(move || {
                let result = discover_with_cache(
                    &cache,
                    ISSUER,
                    &*transport,
                    TIMEOUT,
                    &constant(Duration::ZERO),
                );
                sender.send(result).expect("send the shared result");
            })
        };

        let result = receiver
            .recv_timeout(Duration::from_secs(5))
            .expect("a panicking leader must not leave waiters blocked");
        assert_eq!(
            result
                .expect_err("the panic becomes a protocol error")
                .sql_state,
            "HY000"
        );
        assert!(leader.join().is_err(), "the leader thread panicked");
        waiter.join().expect("waiter");

        // The flight was removed, so a later acquisition fetches again.
        let transport = FakeTransport::responding(&issuer_document(ISSUER));
        let (sender, receiver) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let result = discover_with_cache(
                &cache,
                ISSUER,
                &transport,
                TIMEOUT,
                &constant(Duration::ZERO),
            );
            sender.send(result).expect("send the fetch result");
        });
        receiver
            .recv_timeout(Duration::from_secs(5))
            .expect("a leaked flight would block this acquisition")
            .expect("the later acquisition fetches");
    }

    #[test]
    fn token_transport_failure_refetches_discovery_once_without_retrying_the_token_request() {
        let transport = FakeTransport::responding(&issuer_document(ISSUER));
        let cache = DiscoveryCache::new();
        discover_with_cache(
            &cache,
            ISSUER,
            &transport,
            TIMEOUT,
            &constant(Duration::ZERO),
        )
        .expect("seed");

        let clock = constant(Duration::from_secs(10));
        let refetch = TokenFailureRefetch::new(
            &cache,
            Some(issuer_point(ISSUER)),
            &transport,
            TIMEOUT,
            &clock,
            &|| false,
        );
        let guarded = refetch.guard(true, token_attempt(&transport));
        assert_eq!(guarded.expect_err("the original error").sql_state, "08001");
        assert_eq!(transport.posts(), 1, "the token request is not retried");
        assert_eq!(transport.gets(), 2, "exactly one metadata re-fetch");

        // The successful re-fetch reset the TTL from now = 10.
        discover_with_cache(
            &cache,
            ISSUER,
            &transport,
            TIMEOUT,
            &constant(Duration::from_secs(309)),
        )
        .expect("299 s after the reset is fresh");
        assert_eq!(transport.gets(), 2);
        discover_with_cache(
            &cache,
            ISSUER,
            &transport,
            TIMEOUT,
            &constant(Duration::from_secs(310)),
        )
        .expect("300 s after the reset is stale");
        assert_eq!(transport.gets(), 3);
    }

    #[test]
    fn token_transport_failure_with_a_failed_refetch_keeps_the_previous_metadata() {
        let transport =
            FakeTransport::sequence(vec![response(&issuer_document(ISSUER)), network_failure()]);
        let cache = DiscoveryCache::new();
        discover_with_cache(
            &cache,
            ISSUER,
            &transport,
            TIMEOUT,
            &constant(Duration::ZERO),
        )
        .expect("seed");

        let clock = constant(Duration::from_secs(250));
        let refetch = TokenFailureRefetch::new(
            &cache,
            Some(issuer_point(ISSUER)),
            &transport,
            TIMEOUT,
            &clock,
            &|| false,
        );
        let guarded = refetch.guard(true, token_attempt(&transport));
        assert_eq!(guarded.expect_err("the original error").sql_state, "08001");
        assert_eq!(transport.gets(), 2);

        // The previous metadata and its original `fetched_at` are unchanged.
        let metadata = discover_with_cache(
            &cache,
            ISSUER,
            &transport,
            TIMEOUT,
            &constant(Duration::from_secs(299)),
        )
        .expect("the previous metadata");
        assert_eq!(metadata.token_endpoint, "https://issuer.example/token");
        assert_eq!(transport.gets(), 2);
        discover_with_cache(
            &cache,
            ISSUER,
            &transport,
            TIMEOUT,
            &constant(Duration::from_secs(300)),
        )
        .expect_err("the original 300 s boundary is still in force");
        assert_eq!(transport.gets(), 3);
    }

    #[test]
    fn non_transport_token_failure_does_not_refetch_discovery() {
        let transport = FakeTransport::responding(&issuer_document(ISSUER));
        let cache = DiscoveryCache::new();
        discover_with_cache(
            &cache,
            ISSUER,
            &transport,
            TIMEOUT,
            &constant(Duration::ZERO),
        )
        .expect("seed");
        let clock = constant(Duration::from_secs(10));
        let refetch = TokenFailureRefetch::new(
            &cache,
            Some(issuer_point(ISSUER)),
            &transport,
            TIMEOUT,
            &clock,
            &|| false,
        );

        for error in [
            AuthError::authorization("the token endpoint rejected the grant"),
            AuthError::protocol("the token response is malformed"),
        ] {
            let guarded: Result<(), AuthError> = refetch.guard(true, Err(error));
            assert!(guarded.is_err());
        }

        // A bare non-2xx token reply with no OAuth `error` is `08001` but not a
        // transport failure, so it must not trigger a re-fetch.
        let http_error = crate::oauth::token::parse_token_response(
            &HttpResponse {
                status: 500,
                headers: Vec::new(),
                body: Zeroizing::new(b"body-sentinel".to_vec()),
            },
            &crate::oauth::config::TokenResponseFields::default(),
        )
        .expect_err("a bare non-2xx is an endpoint failure");
        assert_eq!(http_error.sql_state, "08001");
        assert!(!http_error.is_transport());
        let guarded: Result<(), AuthError> = refetch.guard(true, Err(http_error));
        assert!(guarded.is_err());

        assert_eq!(transport.gets(), 1, "only the seed fetch");
    }

    #[test]
    fn provider_token_endpoint_does_not_refetch_discovery() {
        let transport = FakeTransport::responding(&issuer_document(ISSUER));
        let cache = DiscoveryCache::new();
        discover_with_cache(
            &cache,
            ISSUER,
            &transport,
            TIMEOUT,
            &constant(Duration::ZERO),
        )
        .expect("seed");
        let clock = constant(Duration::from_secs(10));
        let refetch = TokenFailureRefetch::new(
            &cache,
            Some(issuer_point(ISSUER)),
            &transport,
            TIMEOUT,
            &clock,
            &|| false,
        );
        let guarded: Result<(), AuthError> = refetch.guard(false, Err(AuthError::transport("x")));
        assert_eq!(guarded.expect_err("the original error").sql_state, "08001");
        assert_eq!(transport.gets(), 1, "an explicit endpoint never refetches");
    }

    #[test]
    fn discovery_url_fetches_the_exact_supplied_url() {
        let url = "https://discovery.example/oidc-config";
        let point = DiscoveryPoint::new(Some(url), None).expect("discovery URL point");
        let transport = FakeTransport::responding(&issuer_document("https://adopted.example"));

        let metadata = discover_with_cache_never(
            &DiscoveryCache::new(),
            &point,
            &transport,
            TIMEOUT,
            &constant(Duration::ZERO),
        )
        .expect("discovery");

        assert_eq!(
            transport.requests(),
            vec![url.to_owned()],
            "the exact supplied URL must be fetched, not the issuer's well-known URL"
        );
        assert_eq!(metadata.issuer, "https://adopted.example");
    }

    #[test]
    fn sidecar_discovery_url_wins_over_sidecar_issuer() {
        let discovery_url = "https://discovery.example/oidc-config";
        let supplied_issuer = "https://issuer.example";
        let point = DiscoveryPoint::new(Some(discovery_url), Some(supplied_issuer))
            .expect("provider point");
        assert_eq!(
            point.url, discovery_url,
            "the provider discovery URL wins over the provider issuer"
        );
        assert_eq!(
            point.cache_key(),
            supplied_issuer,
            "a known issuer keys the entry"
        );

        // Without a discovery URL the issuer's well-known URL is fetched.
        let point = DiscoveryPoint::new(None, Some(supplied_issuer)).expect("issuer point");
        assert_eq!(
            point.url,
            "https://issuer.example/.well-known/openid-configuration"
        );
    }

    #[test]
    fn non_https_discovery_url_is_im001() {
        use crate::oauth::config::OAuth2Config;
        use crate::setup_engine::dsn::ConnectionString;

        let provider = flex_odbc_proto::OAuth2Provider {
            discovery_url: "http://issuer.example/config".to_owned(),
            ..Default::default()
        };
        let error = OAuth2Config::from_provider(
            &provider,
            &ConnectionString::parse("OAuth2AccessToken=t").expect("connection string"),
        )
        .expect_err("non-https discovery URL");
        assert_eq!(error.sql_state, "IM001");

        // The explicit connection-string key is sidecar-owned.
        let error = crate::odbc::auth::infer_family(
            &ConnectionString::parse("OAuth2DiscoveryUrl=https://issuer.example/config")
                .expect("connection string"),
        )
        .expect_err("sidecar-owned discovery URL key");
        assert_eq!(error.sql_state, "IM001");
    }

    #[test]
    fn device_code_discovery_url_fetches_the_exact_supplied_url() {
        use crate::oauth::config::OAuth2Config;
        use crate::setup_engine::dsn::ConnectionString;

        let discovery_url = "https://discovery.example/device-config";
        let provider = flex_odbc_proto::OAuth2Provider {
            default_flow: flex_odbc_proto::OAuth2Flow::Oauth2FlowDeviceCode as i32,
            issuer: "https://issuer.example".to_owned(),
            discovery_url: discovery_url.to_owned(),
            default_client_id: "device-client".to_owned(),
            ..Default::default()
        };
        let config = OAuth2Config::from_provider(
            &provider,
            &ConnectionString::parse("").expect("connection string"),
        )
        .expect("device provider config");

        let transport = FakeTransport::responding(
            r#"{"issuer":"https://issuer.example","token_endpoint":"https://issuer.example/token","device_authorization_endpoint":"https://issuer.example/device"}"#,
        );
        let endpoints =
            crate::odbc::auth::resolve_endpoints(&config, &transport, &|| Duration::ZERO, &|| {
                false
            })
            .expect("device discovery");
        assert_eq!(
            transport.requests(),
            vec![discovery_url.to_owned()],
            "the exact provider discovery URL is fetched and wins over the provider issuer"
        );
        assert_eq!(
            endpoints.device_authorization.as_deref(),
            Some("https://issuer.example/device"),
            "discovery supplies the device authorization endpoint"
        );
        assert_eq!(endpoints.token, "https://issuer.example/token");

        // Complete provider endpoints satisfy the flow, so no discovery runs.
        let complete = flex_odbc_proto::OAuth2Provider {
            default_flow: flex_odbc_proto::OAuth2Flow::Oauth2FlowDeviceCode as i32,
            issuer: "https://issuer.example".to_owned(),
            discovery_url: discovery_url.to_owned(),
            device_authorization_endpoint: "https://provider.example/device".to_owned(),
            token_endpoint: "https://provider.example/token".to_owned(),
            default_client_id: "device-client".to_owned(),
            ..Default::default()
        };
        let config = OAuth2Config::from_provider(
            &complete,
            &ConnectionString::parse("").expect("connection string"),
        )
        .expect("complete device provider config");
        let transport = FakeTransport::responding("{}");
        let endpoints =
            crate::odbc::auth::resolve_endpoints(&config, &transport, &|| Duration::ZERO, &|| {
                false
            })
            .expect("complete endpoints");
        assert!(
            transport.requests().is_empty(),
            "complete provider endpoints must not run discovery"
        );
        assert_eq!(
            endpoints.device_authorization.as_deref(),
            Some("https://provider.example/device")
        );
        assert_eq!(endpoints.token, "https://provider.example/token");
        assert!(endpoints.discovery.is_none());
    }

    #[test]
    fn device_code_non_https_discovery_url_is_im001() {
        use crate::oauth::config::OAuth2Config;
        use crate::setup_engine::dsn::ConnectionString;

        let provider = flex_odbc_proto::OAuth2Provider {
            default_flow: flex_odbc_proto::OAuth2Flow::Oauth2FlowDeviceCode as i32,
            discovery_url: "http://issuer.example/device-config".to_owned(),
            default_client_id: "device-client".to_owned(),
            ..Default::default()
        };
        let error = OAuth2Config::from_provider(
            &provider,
            &ConnectionString::parse("").expect("connection string"),
        )
        .expect_err("non-https device discovery URL");
        assert_eq!(error.sql_state, "IM001");

        // The explicit connection-string key is sidecar-owned.
        let error = crate::odbc::auth::infer_family(
            &ConnectionString::parse("OAuth2DiscoveryUrl=https://issuer.example/device-config")
                .expect("connection string"),
        )
        .expect_err("sidecar-owned discovery URL key");
        assert_eq!(error.sql_state, "IM001");
    }

    #[test]
    fn sidecar_default_scope_is_the_full_space_delimited_string() {
        use crate::oauth::config::OAuth2Config;
        use crate::setup_engine::dsn::ConnectionString;

        let provider = flex_odbc_proto::OAuth2Provider {
            default_scope: "read write admin".to_owned(),
            ..Default::default()
        };
        let config = OAuth2Config::from_provider(
            &provider,
            &ConnectionString::parse("OAuth2AccessToken=t").expect("connection string"),
        )
        .expect("config");
        assert_eq!(config.scope.as_deref(), Some("read write admin"));
    }

    #[test]
    fn discovery_url_issuer_must_match_when_supplied() {
        let point =
            DiscoveryPoint::new(Some("https://discovery.example/oidc-config"), Some(ISSUER))
                .expect("point");
        let mismatch = FakeTransport::responding(&document(
            OTHER_ISSUER,
            "https://other.example/authorize",
            "https://other.example/token",
        ));
        let error = discover_with_cache_never(
            &DiscoveryCache::new(),
            &point,
            &mismatch,
            TIMEOUT,
            &constant(Duration::ZERO),
        )
        .expect_err("issuer mismatch");
        assert_eq!(error.sql_state, "IM001");

        let normalized = FakeTransport::responding(&document(
            "https://issuer.example/",
            "https://issuer.example/authorize",
            "https://issuer.example/token",
        ));
        discover_with_cache_never(
            &DiscoveryCache::new(),
            &point,
            &normalized,
            TIMEOUT,
            &constant(Duration::ZERO),
        )
        .expect("one trailing slash is normalized");
    }

    #[test]
    fn discovery_url_without_an_issuer_adopts_the_document_issuer() {
        let point = DiscoveryPoint::new(Some("https://discovery.example/oidc-config"), None)
            .expect("point");
        let transport = FakeTransport::responding(&issuer_document(OTHER_ISSUER));
        let metadata = discover_with_cache_never(
            &DiscoveryCache::new(),
            &point,
            &transport,
            TIMEOUT,
            &constant(Duration::ZERO),
        )
        .expect("no match is performed without a supplied issuer");
        assert_eq!(metadata.issuer, OTHER_ISSUER);
    }

    #[test]
    fn discovery_cache_key_is_the_normalized_issuer_or_the_discovery_url() {
        // A known issuer keys the entry, so two exact discovery URLs for the
        // same normalized issuer share it.
        let cache = DiscoveryCache::new();
        let first = DiscoveryPoint::new(
            Some("https://a.example/config"),
            Some("https://issuer.example/"),
        )
        .expect("point");
        let second = DiscoveryPoint::new(
            Some("https://b.example/config"),
            Some("https://issuer.example"),
        )
        .expect("point");
        assert_eq!(first.cache_key(), "https://issuer.example");
        let transport = FakeTransport::responding(&issuer_document(ISSUER));
        discover_with_cache_never(
            &cache,
            &first,
            &transport,
            TIMEOUT,
            &constant(Duration::ZERO),
        )
        .expect("first");
        discover_with_cache_never(
            &cache,
            &second,
            &transport,
            TIMEOUT,
            &constant(Duration::ZERO),
        )
        .expect("shared issuer key");
        assert_eq!(transport.gets(), 1, "the normalized issuer keys the entry");

        // With no issuer the exact discovery URL keys the entry.
        let cache = DiscoveryCache::new();
        let point =
            DiscoveryPoint::new(Some("https://discovery.example/config"), None).expect("point");
        assert_eq!(point.cache_key(), "https://discovery.example/config");
        let transport = FakeTransport::responding(&issuer_document(OTHER_ISSUER));
        discover_with_cache_never(
            &cache,
            &point,
            &transport,
            TIMEOUT,
            &constant(Duration::ZERO),
        )
        .expect("first");
        discover_with_cache_never(
            &cache,
            &point,
            &transport,
            TIMEOUT,
            &constant(Duration::from_secs(299)),
        )
        .expect("the same URL reuses the entry");
        assert_eq!(transport.gets(), 1);
        let other = DiscoveryPoint::new(Some("https://other.example/config"), None).expect("point");
        discover_with_cache_never(
            &cache,
            &other,
            &transport,
            TIMEOUT,
            &constant(Duration::ZERO),
        )
        .expect("a different URL fetches");
        assert_eq!(transport.gets(), 2);
    }

    #[test]
    fn token_transport_failure_refetches_the_same_discovery_url() {
        let url = "https://discovery.example/oidc-config";
        let point = DiscoveryPoint::new(Some(url), None).expect("point");
        let transport = FakeTransport::responding(&issuer_document(OTHER_ISSUER));
        let cache = DiscoveryCache::new();
        discover_with_cache_never(
            &cache,
            &point,
            &transport,
            TIMEOUT,
            &constant(Duration::ZERO),
        )
        .expect("seed");

        let clock = constant(Duration::from_secs(10));
        let refetch =
            TokenFailureRefetch::new(&cache, Some(point), &transport, TIMEOUT, &clock, &|| false);
        let guarded = refetch.guard(true, token_attempt(&transport));
        assert_eq!(guarded.expect_err("the original error").sql_state, "08001");
        assert_eq!(transport.posts(), 1, "the token request is not retried");
        assert_eq!(
            transport.requests(),
            vec![url.to_owned(), url.to_owned()],
            "the re-fetch repeats the exact discovery URL, not an issuer URL"
        );
    }

    #[test]
    fn discovery_cache_entries_are_bounded_to_the_cap() {
        let cache = DiscoveryCache::new();
        for index in 0..64 + 16 {
            let issuer = format!("issuer-{index}");
            let metadata = DiscoveryMetadata {
                issuer: issuer.clone(),
                authorization_endpoint: None,
                token_endpoint: format!("https://{issuer}/token"),
                device_authorization_endpoint: None,
            };
            cache
                .store(&issuer, Ok(metadata), Duration::from_secs(index as u64 + 1))
                .expect("a successful store");
        }
        assert_eq!(cache.entries.lock_recover().len(), 64);
    }

    #[test]
    fn discovery_cache_evicts_the_oldest_entry_at_the_cap() {
        let cache = DiscoveryCache::new();
        let oldest = "issuer-oldest";
        cache
            .store(
                oldest,
                Ok(DiscoveryMetadata {
                    issuer: oldest.to_owned(),
                    authorization_endpoint: None,
                    token_endpoint: "https://oldest/token".to_owned(),
                    device_authorization_endpoint: None,
                }),
                Duration::from_secs(1),
            )
            .expect("a successful store");
        for index in 0..63_u64 {
            let issuer = format!("issuer-{index}");
            cache
                .store(
                    &issuer,
                    Ok(DiscoveryMetadata {
                        issuer: issuer.clone(),
                        authorization_endpoint: None,
                        token_endpoint: format!("https://{issuer}/token"),
                        device_authorization_endpoint: None,
                    }),
                    Duration::from_secs(1000 + index),
                )
                .expect("a successful store");
        }
        for index in 0..16_u64 {
            let issuer = format!("issuer-late-{index}");
            cache
                .store(
                    &issuer,
                    Ok(DiscoveryMetadata {
                        issuer: issuer.clone(),
                        authorization_endpoint: None,
                        token_endpoint: format!("https://{issuer}/token"),
                        device_authorization_endpoint: None,
                    }),
                    Duration::from_secs(2000 + index),
                )
                .expect("a successful store");
        }
        assert!(
            !cache.entries.lock_recover().contains_key(oldest),
            "the oldest entry is evicted first"
        );
        assert_eq!(cache.entries.lock_recover().len(), 64);
    }

    struct GateRelease(Option<std::sync::mpsc::Sender<()>>);

    impl GateRelease {
        fn new() -> (Self, std::sync::mpsc::Receiver<()>) {
            let (sender, receiver) = std::sync::mpsc::channel();
            (Self(Some(sender)), receiver)
        }

        fn release(&mut self) {
            if let Some(sender) = self.0.take() {
                sender.send(()).unwrap_or(());
            }
        }
    }

    impl Drop for GateRelease {
        fn drop(&mut self) {
            self.release();
        }
    }

    struct GatedTransport {
        document: String,
        requests: AtomicUsize,
        entered: Mutex<Option<std::sync::mpsc::Sender<()>>>,
        release: Mutex<std::sync::mpsc::Receiver<()>>,
    }

    impl HttpTransport for GatedTransport {
        fn get_json(&self, _: &str, _: Duration) -> Result<HttpResponse, HttpError> {
            self.requests.fetch_add(1, Ordering::SeqCst);
            if let Some(entered) = self.entered.lock_recover().take() {
                entered.send(()).unwrap_or(());
            }
            self.release
                .lock_recover()
                .recv()
                .expect("the discovery gate opens");
            Ok(HttpResponse {
                status: 200,
                headers: Vec::new(),
                body: Zeroizing::new(self.document.as_bytes().to_vec()),
            })
        }

        fn post_form(&self, _: &mut FormRequest, _: Duration) -> Result<HttpResponse, HttpError> {
            panic!("discovery must not POST");
        }
    }

    #[test]
    fn discovery_follower_cancel_returns_hy008_while_the_leader_fetches() {
        let cache = Arc::new(DiscoveryCache::new());
        let (entered_tx, entered_rx) = std::sync::mpsc::channel();
        let (mut release, release_rx) = GateRelease::new();
        let transport = Arc::new(GatedTransport {
            document: issuer_document(ISSUER),
            requests: AtomicUsize::new(0),
            entered: Mutex::new(Some(entered_tx)),
            release: Mutex::new(release_rx),
        });
        let point = issuer_point(ISSUER);
        let leader = {
            let cache = Arc::clone(&cache);
            let transport = Arc::clone(&transport);
            let point = point.clone();
            std::thread::spawn(move || {
                super::discover_with_cache(
                    &cache,
                    &point,
                    &*transport,
                    TIMEOUT,
                    &|| Duration::ZERO,
                    &|| false,
                )
            })
        };
        entered_rx
            .recv_timeout(Duration::from_secs(5))
            .expect("the leader reached get_json");

        let cancelled = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let waiter_cancel = Arc::clone(&cancelled);
        let (result_tx, result_rx) = std::sync::mpsc::channel();
        let waiter = {
            let cache = Arc::clone(&cache);
            let transport = Arc::clone(&transport);
            let point = point.clone();
            std::thread::spawn(move || {
                let result = super::discover_with_cache(
                    &cache,
                    &point,
                    &*transport,
                    TIMEOUT,
                    &|| Duration::ZERO,
                    &|| waiter_cancel.load(Ordering::SeqCst),
                );
                drop(result_tx.send(result));
            })
        };
        let deadline = std::time::Instant::now() + Duration::from_secs(2);
        while cache.waiters(ISSUER) == 0 {
            assert!(
                std::time::Instant::now() < deadline,
                "the follower never waited on the flight"
            );
            std::thread::sleep(Duration::from_millis(5));
        }

        let cancelled_at = std::time::Instant::now();
        cancelled.store(true, Ordering::SeqCst);
        let waiter_result = result_rx
            .recv_timeout(Duration::from_secs(2))
            .expect("the cancelled follower returns promptly");
        let error = waiter_result.expect_err("a cancelled follower returns HY008");
        assert_eq!(error.sql_state, "HY008");
        assert!(
            cancelled_at.elapsed() < Duration::from_secs(2),
            "the follower observes the cancel while the leader fetches"
        );
        assert_eq!(transport.requests.load(Ordering::SeqCst), 1);

        release.release();
        let metadata = leader
            .join()
            .expect("leader thread")
            .expect("the leader still completes");
        assert_eq!(metadata.token_endpoint, "https://issuer.example/token");
        waiter.join().expect("waiter thread");

        let again = super::discover_with_cache(
            &cache,
            &point,
            &*transport,
            TIMEOUT,
            &|| Duration::ZERO,
            &|| false,
        )
        .expect("the leader stored the metadata");
        assert_eq!(again, metadata);
        assert_eq!(
            transport.requests.load(Ordering::SeqCst),
            1,
            "a later acquisition serves the stored metadata with no second GET"
        );
    }
}
