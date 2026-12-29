//! The process-global OAuth2 token cache, refresh, and single-flight
//! (ADR 0009 decision 6).
//!
//! An entry is partitioned by a SHA-256 key over the client identity and grant.
//! A token with a known expiry is reused while `expires_at - now > 60`; a token
//! with unknown expiry is not reused. Concurrent connects with one key share
//! one acquisition. An expired entry with a refresh token is refreshed; a
//! rotated refresh token replaces the cached one. An `invalid_grant` evicts the
//! entry and falls back to a fresh flow only when the caller permits it.
//!
//! The persistent tier is consulted only after an in-memory miss, under the
//! same per-key single flight. A loaded entry enters the in-memory tier and
//! follows the ordinary rules unchanged; only a successful acquisition or
//! refresh of a persistable entry rewrites it (ADR 0009 decision 6).

use std::collections::HashMap;
#[cfg(test)]
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock, TryLockError};
use std::time::Duration;

use sha2::{Digest, Sha256};

use crate::auth_error::AuthError;
use crate::oauth::config::{ExpiryMode, Flow};
use crate::oauth::protected_store::{self, ProtectedTokenStore};
use crate::oauth::token::AccessToken;
use crate::secret::Secret;
use crate::sync::MutexExt;

/// The 60-second reuse margin.
const REUSE_MARGIN_SECONDS: u64 = 60;

/// The bounded slice a shared-flight waiter waits before re-checking its
/// caller's cancellation predicate.
const FLIGHT_WAIT_INTERVAL: Duration = Duration::from_millis(5);

/// Wait for the per-key `flight` mutex in bounded slices so a waiter observes
/// its caller's cancellation predicate. A signalled waiter returns HY008
/// without taking the flight, so the leader keeps its guard and finishes.
fn lock_flight<'a>(
    flight: &'a Mutex<()>,
    cancel: &dyn Fn() -> bool,
) -> Result<std::sync::MutexGuard<'a, ()>, AuthError> {
    loop {
        if cancel() {
            return Err(AuthError::timeout(
                "the OAuth2 token acquisition wait was canceled",
            ));
        }
        match flight.try_lock() {
            Ok(guard) => return Ok(guard),
            Err(TryLockError::Poisoned(poisoned)) => return Ok(poisoned.into_inner()),
            Err(TryLockError::WouldBlock) => std::thread::sleep(FLIGHT_WAIT_INTERVAL),
        }
    }
}

/// A partition key: a SHA-256 digest over the client identity and grant, with
/// the non-secret flow kept beside it for payload validation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct CacheKey {
    digest: [u8; 32],
    flow: Flow,
}

impl CacheKey {
    pub(crate) fn new(
        issuer_or_endpoint: &str,
        client_id: &str,
        scope: &str,
        flow: Flow,
        client_secret: Option<&Secret<String>>,
        uid: Option<&str>,
    ) -> Self {
        let mut hasher = Sha256::new();
        hasher.update(b"flex-odbc-oauth2-cache-v1");
        feed(&mut hasher, issuer_or_endpoint.as_bytes());
        feed(&mut hasher, client_id.as_bytes());
        feed(&mut hasher, scope.as_bytes());
        feed(
            &mut hasher,
            match flow {
                Flow::AuthorizationCode => b"authorization_code",
                Flow::ClientCredentials => b"client_credentials",
                Flow::DeviceCode => b"device_code",
            },
        );
        match client_secret {
            Some(secret) => {
                hasher.update([1_u8]);
                hasher.update(Sha256::digest(secret.expose().as_bytes()));
            }
            None => hasher.update([0_u8]),
        }
        match uid {
            Some(uid) => {
                hasher.update([1_u8]);
                feed(&mut hasher, uid.as_bytes());
            }
            None => hasher.update([0_u8]),
        }

        let digest = hasher.finalize();
        let mut key = [0_u8; 32];
        key.copy_from_slice(&digest);
        Self { digest: key, flow }
    }

    /// The grant this partition belongs to. The flow is not secret and is part
    /// of the digest input; the store validates a payload's flow against it.
    pub(crate) fn flow(&self) -> Flow {
        self.flow
    }

    /// The 32-byte partition digest, used for the file name and the embedded
    /// payload key.
    pub(crate) fn digest(&self) -> &[u8; 32] {
        &self.digest
    }
}

fn feed(hasher: &mut Sha256, bytes: &[u8]) {
    hasher.update((bytes.len() as u64).to_le_bytes());
    hasher.update(bytes);
}

/// One cached token. The secret fields are zeroized on drop.
#[derive(Debug, Clone)]
pub(crate) struct CacheEntry {
    pub access_token: Secret<String>,
    pub token_type: String,
    /// Absolute Unix seconds; `0` means unknown.
    pub expires_at: u64,
    pub refresh_token: Option<Secret<String>>,
    pub scope: String,
    #[cfg(test)]
    pub(crate) zeroize_probe: Option<Arc<AtomicBool>>,
}

impl CacheEntry {
    fn from_token(token: AccessToken, now: u64, previous_refresh: Option<Secret<String>>) -> Self {
        let expires_at = token
            .expires_in
            .map(|value| match token.expiry_mode {
                ExpiryMode::RelativeSeconds => now.saturating_add(value),
                ExpiryMode::AbsoluteUnixSeconds => value,
            })
            .unwrap_or(0);
        Self {
            access_token: token.access_token,
            token_type: token.token_type,
            expires_at,
            refresh_token: token.refresh_token.or(previous_refresh),
            scope: token.scope.unwrap_or_default(),
            #[cfg(test)]
            zeroize_probe: None,
        }
    }

    #[cfg(test)]
    pub(crate) fn test(expires_at: u64, refresh_token: Option<&str>) -> Self {
        Self {
            access_token: Secret::new("cached-access".to_owned()),
            token_type: "Bearer".to_owned(),
            expires_at,
            refresh_token: refresh_token.map(|token| Secret::new(token.to_owned())),
            scope: String::new(),
            zeroize_probe: None,
        }
    }
}

impl Drop for CacheEntry {
    fn drop(&mut self) {
        self.access_token.zeroize();
        if let Some(refresh_token) = &mut self.refresh_token {
            refresh_token.zeroize();
        }
        #[cfg(test)]
        if let Some(probe) = self.zeroize_probe.take() {
            probe.store(true, Ordering::SeqCst);
        }
    }
}

/// The two-tier token cache: process-global in memory, optionally backed by
/// the protected store.
pub(crate) struct TokenCache {
    entries: Mutex<HashMap<CacheKey, CacheEntry>>,
    flights: Mutex<HashMap<CacheKey, Arc<Mutex<()>>>>,
    store: Option<Arc<dyn ProtectedTokenStore>>,
}

impl Default for TokenCache {
    fn default() -> Self {
        Self {
            entries: Mutex::new(HashMap::new()),
            flights: Mutex::new(HashMap::new()),
            store: None,
        }
    }
}

impl TokenCache {
    /// A memory-only cache. Existing unit tests stay hermetic, and the
    /// non-Windows `global()` fallback has no protected store to attach.
    #[cfg(any(not(windows), test))]
    pub(crate) fn new() -> Self {
        Self::default()
    }

    /// A cache whose second tier is `store`.
    pub(crate) fn with_store(store: Arc<dyn ProtectedTokenStore>) -> Self {
        Self {
            store: Some(store),
            ..Self::default()
        }
    }

    /// The process-lifetime cache, backed by the production protected store.
    pub(crate) fn global() -> &'static TokenCache {
        static CACHE: OnceLock<TokenCache> = OnceLock::new();
        CACHE.get_or_init(|| {
            #[cfg(windows)]
            {
                TokenCache::with_store(Arc::new(
                    crate::platform::token_store::DpapiTokenStore::new(),
                ))
            }
            #[cfg(not(windows))]
            {
                TokenCache::new()
            }
        })
    }

    /// Acquire a token for `key`, reusing, refreshing, or acquiring fresh.
    ///
    /// `now` is Unix seconds. The protected store is read only after an
    /// in-memory miss, under the same flight. `fresh` runs only when the cache
    /// cannot serve or refresh the entry; `refresh` receives the cached refresh
    /// token. Two concurrent callers with one key share one acquisition.
    pub(crate) fn acquire<F, R>(
        &self,
        cancel: &dyn Fn() -> bool,
        key: &CacheKey,
        now: u64,
        allow_interactive: bool,
        fresh: F,
        refresh: R,
    ) -> Result<CacheEntry, AuthError>
    where
        F: FnOnce() -> Result<AccessToken, AuthError>,
        R: FnOnce(&str) -> Result<AccessToken, AuthError>,
    {
        if let Some(entry) = self.reusable(key, now) {
            return Ok(entry);
        }

        let flight = self.flight(key);
        let _guard = lock_flight(flight.as_ref(), cancel)?;
        if let Some(entry) = self.reusable(key, now) {
            return Ok(entry);
        }

        let entry = self.peek(key).or_else(|| self.load_persisted(key, now));
        if let Some(entry) = entry {
            let expired = entry.expires_at != 0
                && entry.expires_at.saturating_sub(now) <= REUSE_MARGIN_SECONDS;
            if expired {
                if let Some(refresh_token) = entry.refresh_token.clone() {
                    match refresh(refresh_token.expose()) {
                        Ok(token) => {
                            let entry = CacheEntry::from_token(token, now, Some(refresh_token));
                            self.insert(*key, entry.clone());
                            self.persist(key, &entry, now);
                            return Ok(entry);
                        }
                        Err(error) if error.is_invalid_grant() => {
                            self.delete_persisted(key);
                            self.evict(key);
                        }
                        Err(error) => return Err(error),
                    }
                } else if !allow_interactive {
                    self.evict(key);
                    return Err(AuthError::authorization(
                        "interactive consent is required for the OAuth2 authorization-code flow",
                    ));
                } else {
                    self.evict(key);
                }
            } else if entry.expires_at == 0 {
                // Unknown expiry is not reused; discard it and acquire fresh.
                self.evict(key);
            } else {
                // More than the margin remains: the first `reusable` check
                // missed only because the entry came from the store.
                return Ok(entry);
            }
        }

        let token = fresh()?;
        let entry = CacheEntry::from_token(token, now, None);
        self.insert(*key, entry.clone());
        self.persist(key, &entry, now);
        Ok(entry)
    }

    /// Acquire a replacement token after the data source rejected `rejected`
    /// (ADR 0009 decision 6).
    ///
    /// Under the partition's flight, a different unexpired token that another
    /// connection already refreshed is reused. Otherwise the cached entry's
    /// refresh token, or `fallback_refresh`, drives the refresh grant; a
    /// rotated token replaces the cached one. A missing refresh token or an
    /// `invalid_grant` fails the attempt, and `invalid_grant` evicts the entry.
    /// Other failures leave the entry so a later call can try again.
    pub(crate) fn refresh_rejected<F>(
        &self,
        cancel: &dyn Fn() -> bool,
        key: &CacheKey,
        now: u64,
        rejected: &str,
        fallback_refresh: Option<&str>,
        refresh: F,
    ) -> Result<CacheEntry, AuthError>
    where
        F: FnOnce(&str) -> Result<AccessToken, AuthError>,
    {
        let flight = self.flight(key);
        let _guard = lock_flight(flight.as_ref(), cancel)?;

        if let Some(entry) = self.reusable(key, now)
            && entry.access_token.expose() != rejected
        {
            return Ok(entry);
        }

        if self.peek(key).is_none() {
            self.load_persisted(key, now);
        }
        if let Some(entry) = self.reusable(key, now)
            && entry.access_token.expose() != rejected
        {
            return Ok(entry);
        }

        let entry = self.peek(key);
        let refresh_token = entry
            .as_ref()
            .and_then(|entry| entry.refresh_token.clone())
            .or_else(|| fallback_refresh.map(|token| Secret::new(token.to_owned())));
        let Some(refresh_token) = refresh_token else {
            return Err(AuthError::authorization(
                "the OAuth2 access token was rejected and no refresh token is available",
            ));
        };

        match refresh(refresh_token.expose()) {
            Ok(token) => {
                let entry = CacheEntry::from_token(token, now, Some(refresh_token));
                self.insert(*key, entry.clone());
                self.persist(key, &entry, now);
                Ok(entry)
            }
            Err(error) if error.is_invalid_grant() => {
                self.delete_persisted(key);
                self.evict(key);
                Err(error)
            }
            Err(error) => Err(error),
        }
    }

    /// Clear the in-memory tier (a conformance-test seam).
    #[cfg(any(test, feature = "test-seams"))]
    pub(crate) fn clear(&self) {
        self.entries.lock_recover().clear();
    }

    /// Load a persisted entry on an in-memory miss and enter it into the
    /// in-memory tier. The store validates the payload and deletes an invalid
    /// or stale file itself.
    fn load_persisted(&self, key: &CacheKey, now: u64) -> Option<CacheEntry> {
        let store = self.store.as_ref()?;
        let entry = store.load(key, now)?;
        self.insert(*key, entry.clone());
        Some(entry)
    }

    /// Write a successful acquisition or refresh when the entry is
    /// persistable. A plain memory or store reuse never calls this.
    fn persist(&self, key: &CacheKey, entry: &CacheEntry, now: u64) {
        let Some(store) = self.store.as_ref() else {
            return;
        };
        if protected_store::persistable(key, entry) {
            store.save(key, entry, now);
        }
    }

    /// Delete the persisted entry (`invalid_grant` only).
    fn delete_persisted(&self, key: &CacheKey) {
        if let Some(store) = self.store.as_ref() {
            store.delete(key);
        }
    }

    fn reusable(&self, key: &CacheKey, now: u64) -> Option<CacheEntry> {
        let entries = self.entries.lock_recover();
        let entry = entries.get(key)?;
        if entry.expires_at == 0 {
            return None;
        }
        if entry.expires_at.saturating_sub(now) > REUSE_MARGIN_SECONDS {
            Some(entry.clone())
        } else {
            None
        }
    }

    fn peek(&self, key: &CacheKey) -> Option<CacheEntry> {
        self.entries.lock_recover().get(key).cloned()
    }

    /// Insert or replace an entry, then keep the map at the persistent store's
    /// bound by evicting the entry with the smallest expiry, never the one just
    /// inserted. An unknown or expired expiry is therefore evicted first, and a
    /// removed entry drops normally so its secrets zeroize.
    pub(crate) fn insert(&self, key: CacheKey, entry: CacheEntry) {
        let mut entries = self.entries.lock_recover();
        entries.insert(key, entry);
        if entries.len() > protected_store::MAX_ENTRIES {
            let victim = entries
                .iter()
                .filter(|(candidate, _)| **candidate != key)
                .min_by_key(|(_, entry)| entry.expires_at)
                .map(|(candidate, _)| *candidate);
            if let Some(victim) = victim {
                entries.remove(&victim);
            }
        }
    }

    pub(crate) fn evict(&self, key: &CacheKey) {
        self.entries.lock_recover().remove(key);
    }

    /// The flight for `key`, after dropping every idle flight. A flight is idle
    /// when only the map holds it, so a holder or waiter is never pruned and
    /// the map is bounded by the number of concurrent flights.
    fn flight(&self, key: &CacheKey) -> Arc<Mutex<()>> {
        let mut flights = self.flights.lock_recover();
        flights.retain(|_, flight| Arc::strong_count(flight) > 1);
        flights
            .entry(*key)
            .or_insert_with(|| Arc::new(Mutex::new(())))
            .clone()
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::AtomicUsize;
    use std::time::Duration;

    use super::*;
    use crate::oauth::config::OAuth2Config;
    use crate::oauth::pkce::CodeVerifier;
    use crate::oauth::token::refresh_request;
    use crate::setup_engine::dsn::ConnectionString;

    fn access(access_token: &str, expires_in: Option<u64>, refresh: Option<&str>) -> AccessToken {
        AccessToken {
            access_token: Secret::new(access_token.to_owned()),
            token_type: "Bearer".to_owned(),
            expires_in,
            expiry_mode: ExpiryMode::RelativeSeconds,
            refresh_token: refresh.map(|token| Secret::new(token.to_owned())),
            scope: None,
        }
    }

    fn key() -> CacheKey {
        CacheKey::new(
            "https://issuer.example",
            "client",
            "scope",
            Flow::AuthorizationCode,
            None,
            None,
        )
    }

    fn refresh_config() -> OAuth2Config {
        OAuth2Config::from_provider(
            &flex_odbc_proto::OAuth2Provider {
                token_endpoint: "https://issuer/token".to_owned(),
                default_client_id: "client".to_owned(),
                ..Default::default()
            },
            &ConnectionString::parse("OAuth2RefreshToken=r").expect("connection string"),
        )
        .expect("config")
    }

    #[test]
    fn cache_key_partitions_by_issuer_client_scope_flow_secret_hash_and_uid() {
        let secret = Secret::new("client-secret".to_owned());
        let base = CacheKey::new(
            "https://issuer.example",
            "client",
            "scope",
            Flow::AuthorizationCode,
            Some(&secret),
            Some("uid"),
        );
        assert_eq!(
            base,
            CacheKey::new(
                "https://issuer.example",
                "client",
                "scope",
                Flow::AuthorizationCode,
                Some(&Secret::new("client-secret".to_owned())),
                Some("uid"),
            )
        );

        let variants = [
            CacheKey::new(
                "https://other.example",
                "client",
                "scope",
                Flow::AuthorizationCode,
                Some(&secret),
                Some("uid"),
            ),
            CacheKey::new(
                "https://issuer.example",
                "other-client",
                "scope",
                Flow::AuthorizationCode,
                Some(&secret),
                Some("uid"),
            ),
            CacheKey::new(
                "https://issuer.example",
                "client",
                "other-scope",
                Flow::AuthorizationCode,
                Some(&secret),
                Some("uid"),
            ),
            CacheKey::new(
                "https://issuer.example",
                "client",
                "scope",
                Flow::ClientCredentials,
                Some(&secret),
                Some("uid"),
            ),
            CacheKey::new(
                "https://issuer.example",
                "client",
                "scope",
                Flow::AuthorizationCode,
                Some(&Secret::new("other-secret".to_owned())),
                Some("uid"),
            ),
            CacheKey::new(
                "https://issuer.example",
                "client",
                "scope",
                Flow::AuthorizationCode,
                Some(&secret),
                Some("other-uid"),
            ),
            CacheKey::new(
                "https://issuer.example",
                "client",
                "scope",
                Flow::AuthorizationCode,
                None,
                Some("uid"),
            ),
        ];
        for variant in variants {
            assert_ne!(base, variant);
        }
    }

    #[test]
    fn known_expiry_is_reused_while_more_than_60_seconds_remain() {
        let cache = TokenCache::new();
        let key = key();

        cache.insert(key, CacheEntry::test(61, None));
        assert!(cache.reusable(&key, 0).is_some());

        cache.insert(key, CacheEntry::test(59, None));
        assert!(cache.reusable(&key, 0).is_none());

        // The boundary is strict: exactly 60 seconds is not reused.
        cache.insert(key, CacheEntry::test(60, None));
        assert!(cache.reusable(&key, 0).is_none());
    }

    #[test]
    fn absolute_expiry_mode_uses_the_value_as_expires_at() {
        let future = 2_000_000_000;
        let token = AccessToken {
            access_token: Secret::new("absolute".to_owned()),
            token_type: "Bearer".to_owned(),
            expires_in: Some(future),
            expiry_mode: ExpiryMode::AbsoluteUnixSeconds,
            refresh_token: None,
            scope: None,
        };
        let entry = CacheEntry::from_token(token, 1_000_000_000, None);
        assert_eq!(entry.expires_at, future, "the value is used directly");

        let cache = TokenCache::new();
        let key = key();
        cache.insert(key, entry);
        assert!(
            cache.reusable(&key, 1_000_000_000).is_some(),
            "a future absolute expiry is reused"
        );

        // A past absolute value is already expired and is not reused.
        let token = AccessToken {
            access_token: Secret::new("past".to_owned()),
            token_type: "Bearer".to_owned(),
            expires_in: Some(3600),
            expiry_mode: ExpiryMode::AbsoluteUnixSeconds,
            refresh_token: None,
            scope: None,
        };
        let entry = CacheEntry::from_token(token, 2_000_000_000, None);
        assert_eq!(entry.expires_at, 3600);
        cache.insert(key, entry);
        assert!(cache.reusable(&key, 2_000_000_000).is_none());
    }

    #[test]
    fn unknown_expiry_is_not_reused() {
        let cache = TokenCache::new();
        let key = key();
        cache.insert(key, CacheEntry::test(0, None));
        assert!(cache.reusable(&key, 0).is_none());

        // The acquire path discards an unknown-expiry entry and acquires fresh
        // instead of failing a client-credentials connect.
        let fresh = cache
            .acquire(
                &|| false,
                &key,
                0,
                false,
                || Ok(access("fresh", Some(3600), None)),
                |_| panic!("no refresh token"),
            )
            .expect("fresh acquisition");
        assert_eq!(fresh.access_token.expose(), "fresh");
    }

    #[test]
    fn concurrent_connects_with_one_key_share_one_acquisition() {
        let cache = Arc::new(TokenCache::new());
        let key = key();
        let acquisitions = Arc::new(AtomicUsize::new(0));

        let mut handles = Vec::new();
        for _ in 0..2 {
            let cache = Arc::clone(&cache);
            let acquisitions = Arc::clone(&acquisitions);
            handles.push(std::thread::spawn(move || {
                cache
                    .acquire(
                        &|| false,
                        &key,
                        0,
                        false,
                        || {
                            acquisitions.fetch_add(1, Ordering::SeqCst);
                            std::thread::sleep(Duration::from_millis(50));
                            Ok(access("shared", Some(3600), None))
                        },
                        |_| panic!("no refresh token"),
                    )
                    .expect("acquisition")
            }));
        }
        for handle in handles {
            let entry = handle.join().expect("thread");
            assert_eq!(entry.access_token.expose(), "shared");
        }
        assert_eq!(acquisitions.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn expired_entry_refreshes_with_the_refresh_grant() {
        let cache = TokenCache::new();
        let key = key();
        cache.insert(key, CacheEntry::test(10, Some("old-refresh")));
        let config = refresh_config();
        let refreshed = Arc::new(AtomicUsize::new(0));

        let entry = cache
            .acquire(
                &|| false,
                &key,
                100,
                false,
                || panic!("a refresh token must be used first"),
                |refresh_token| {
                    let request = refresh_request(&config, "https://issuer/token", refresh_token)
                        .expect("refresh request");
                    assert!(
                        request.fields.iter().any(|(name, value)| {
                            name == "grant_type" && value == "refresh_token"
                        })
                    );
                    refreshed.fetch_add(1, Ordering::SeqCst);
                    Ok(access("refreshed", Some(3600), None))
                },
            )
            .expect("refresh");
        assert_eq!(entry.access_token.expose(), "refreshed");
        assert_eq!(refreshed.load(Ordering::SeqCst), 1);
        // The refresh token is retained when the response does not rotate it.
        assert_eq!(
            cache
                .peek(&key)
                .expect("entry")
                .refresh_token
                .clone()
                .expect("refresh token")
                .expose(),
            "old-refresh"
        );
    }

    #[test]
    fn rotated_refresh_token_replaces_the_cached_one() {
        let cache = TokenCache::new();
        let key = key();
        cache.insert(key, CacheEntry::test(10, Some("old-refresh")));

        cache
            .acquire(
                &|| false,
                &key,
                100,
                false,
                || panic!("refresh first"),
                |refresh_token| {
                    assert_eq!(refresh_token, "old-refresh");
                    Ok(access("first", Some(3600), Some("new-refresh")))
                },
            )
            .expect("first refresh");
        assert_eq!(
            cache
                .peek(&key)
                .expect("entry")
                .refresh_token
                .clone()
                .expect("refresh token")
                .expose(),
            "new-refresh"
        );

        // Expire the new entry and refresh again: the rotated token is used.
        cache
            .acquire(
                &|| false,
                &key,
                3700,
                false,
                || panic!("refresh first"),
                |refresh_token| {
                    assert_eq!(refresh_token, "new-refresh");
                    Ok(access("second", Some(3600), None))
                },
            )
            .expect("second refresh");
    }

    #[test]
    fn invalid_grant_evicts_and_falls_back_to_a_fresh_flow() {
        let cache = TokenCache::new();
        let key = key();
        cache.insert(key, CacheEntry::test(10, Some("stale-refresh")));
        let fresh = Arc::new(AtomicUsize::new(0));

        let entry = cache
            .acquire(
                &|| false,
                &key,
                100,
                false,
                || {
                    fresh.fetch_add(1, Ordering::SeqCst);
                    Ok(access("fresh", Some(3600), None))
                },
                |_| Err(AuthError::invalid_grant("invalid_grant")),
            )
            .expect("fresh fallback");
        assert_eq!(entry.access_token.expose(), "fresh");
        assert_eq!(fresh.load(Ordering::SeqCst), 1);
        assert_eq!(
            cache.peek(&key).expect("fresh entry").access_token.expose(),
            "fresh"
        );
    }

    #[test]
    fn invalid_grant_without_a_permitted_flow_is_28000() {
        let cache = TokenCache::new();
        let key = key();
        cache.insert(key, CacheEntry::test(10, None));

        let error = cache
            .acquire(
                &|| false,
                &key,
                100,
                false,
                || panic!("NOPROMPT must not start a fresh interactive flow"),
                |_| panic!("no refresh token"),
            )
            .expect_err("interactive consent required");
        assert_eq!(error.sql_state, "28000");
        assert!(cache.peek(&key).is_none(), "the expired entry is evicted");
    }

    #[test]
    fn cache_entries_and_code_verifier_zeroize_on_drop() {
        let entry_probe = Arc::new(AtomicBool::new(false));
        let mut entry = CacheEntry::test(3600, Some("refresh"));
        entry.zeroize_probe = Some(Arc::clone(&entry_probe));
        entry.access_token.zeroize();
        assert!(
            entry.access_token.expose().is_empty(),
            "an explicit zeroize clears the access token"
        );
        drop(entry);
        assert!(entry_probe.load(Ordering::SeqCst));

        let verifier_probe = Arc::new(AtomicBool::new(false));
        let mut verifier = CodeVerifier::generate().expect("verifier");
        verifier.set_zeroize_probe(Arc::clone(&verifier_probe));
        assert!(!verifier.expose().is_empty());
        drop(verifier);
        assert!(verifier_probe.load(Ordering::SeqCst));
    }

    #[test]
    fn refresh_uses_the_cached_refresh_token_and_replaces_a_rotated_one() {
        let cache = TokenCache::new();
        let key = key();
        cache.insert(key, CacheEntry::test(0, Some("old-refresh")));

        let entry = cache
            .refresh_rejected(
                &|| false,
                &key,
                100,
                "cached-access",
                None,
                |refresh_token| {
                    assert_eq!(refresh_token, "old-refresh");
                    Ok(access("refreshed", Some(3600), Some("new-refresh")))
                },
            )
            .expect("refresh");
        assert_eq!(entry.access_token.expose(), "refreshed");
        assert_eq!(
            cache
                .peek(&key)
                .expect("entry")
                .refresh_token
                .clone()
                .expect("refresh token")
                .expose(),
            "new-refresh"
        );
    }

    #[test]
    fn invalid_grant_during_refresh_evicts_the_entry_and_is_28000() {
        let cache = TokenCache::new();
        let key = key();
        cache.insert(key, CacheEntry::test(0, Some("stale-refresh")));

        let error = cache
            .refresh_rejected(&|| false, &key, 100, "cached-access", None, |_| {
                Err(AuthError::invalid_grant("invalid_grant"))
            })
            .expect_err("invalid_grant fails the refresh");
        assert!(error.is_invalid_grant());
        assert_eq!(error.sql_state, "28000");
        assert!(
            cache.peek(&key).is_none(),
            "an invalid_grant evicts the cache entry"
        );
    }

    // --- Second tier (ADR 0009 decision 6) ---

    use crate::oauth::protected_store::{
        PAYLOAD_TAG, ScriptedStore, StoreOperation, parse, payload_times, test_payload,
    };

    fn scripted() -> Arc<ScriptedStore> {
        Arc::new(ScriptedStore::new())
    }

    fn partition(flow: Flow) -> CacheKey {
        CacheKey::new(
            "https://issuer.example",
            "client",
            "scope",
            flow,
            None,
            None,
        )
    }

    #[test]
    fn load_is_consulted_only_on_an_in_memory_miss() {
        let store = scripted();
        let cache = TokenCache::with_store(store.clone());
        let key = key();
        cache
            .acquire(
                &|| false,
                &key,
                100,
                false,
                || Ok(access("first", Some(3600), Some("refresh"))),
                |_| panic!("a fresh acquisition must not refresh"),
            )
            .expect("acquisition");
        assert_eq!(store.calls(StoreOperation::Load), 1);

        let warm = cache
            .acquire(
                &|| false,
                &key,
                100,
                false,
                || panic!("a warm hit must not acquire"),
                |_| panic!("a warm hit must not refresh"),
            )
            .expect("warm hit");
        assert_eq!(warm.access_token.expose(), "first");
        assert_eq!(
            store.calls(StoreOperation::Load),
            1,
            "a warm in-memory hit performs zero store loads"
        );

        let restarted = TokenCache::with_store(store.clone());
        let loaded = restarted
            .acquire(
                &|| false,
                &key,
                100,
                false,
                || panic!("a loaded entry must not acquire"),
                |_| panic!("a loaded entry must not refresh"),
            )
            .expect("loaded entry");
        assert_eq!(loaded.access_token.expose(), "first");
        assert_eq!(
            store.calls(StoreOperation::Load),
            2,
            "a fresh cache over the same store performs one load"
        );
    }

    #[test]
    fn client_credentials_is_never_persisted() {
        let store = scripted();
        let cache = TokenCache::with_store(store.clone());
        let key = partition(Flow::ClientCredentials);
        let entry = cache
            .acquire(
                &|| false,
                &key,
                100,
                false,
                || Ok(access("cc-access", Some(3600), Some("cc-refresh"))),
                |_| panic!("a fresh acquisition must not refresh"),
            )
            .expect("client credentials");
        assert_eq!(entry.access_token.expose(), "cc-access");
        assert_eq!(
            store.calls(StoreOperation::Save),
            0,
            "client credentials call no save"
        );
        assert_eq!(store.len(), 0, "client credentials write no file");

        // It is still reused in memory for the ordinary margin.
        let reused = cache
            .acquire(
                &|| false,
                &key,
                100,
                false,
                || panic!("the in-memory entry must be reused"),
                |_| panic!("the in-memory entry must be reused"),
            )
            .expect("memory reuse");
        assert_eq!(reused.access_token.expose(), "cc-access");
    }

    #[test]
    fn entry_without_a_refresh_token_is_never_persisted() {
        for refresh in [None, Some("")] {
            let store = scripted();
            let cache = TokenCache::with_store(store.clone());
            let key = partition(Flow::AuthorizationCode);
            cache
                .acquire(
                    &|| false,
                    &key,
                    100,
                    false,
                    || Ok(access("no-refresh", Some(3600), refresh)),
                    |_| panic!("a fresh acquisition must not refresh"),
                )
                .expect("acquisition");
            assert_eq!(
                store.calls(StoreOperation::Save),
                0,
                "an entry without a refresh token calls no save"
            );
            assert_eq!(
                store.len(),
                0,
                "an entry without a refresh token is not written"
            );
        }
    }

    #[test]
    fn unknown_expiry_is_never_persisted() {
        let store = scripted();
        let cache = TokenCache::with_store(store.clone());
        let key = partition(Flow::AuthorizationCode);
        cache
            .acquire(
                &|| false,
                &key,
                100,
                false,
                || Ok(access("unknown-expiry", None, Some("refresh"))),
                |_| panic!("a fresh acquisition must not refresh"),
            )
            .expect("acquisition");
        assert_eq!(store.calls(StoreOperation::Save), 0);
        assert_eq!(store.len(), 0, "an unknown expiry writes no file");
    }

    #[test]
    fn static_credential_families_are_never_persisted() {
        use crate::odbc::auth::Family;

        for (text, family) in [
            ("AccessToken=literal", Family::Bearer),
            ("ApiKey=literal", Family::ApiKey),
            ("UID=user;PWD=password", Family::Basic),
            ("UID=user", Family::UidOnly),
        ] {
            let parsed = ConnectionString::parse(text).expect("connection string");
            assert_eq!(
                crate::odbc::auth::infer_family(&parsed).expect("family"),
                family,
                "{text}"
            );
        }

        // The explicit `OAuth2AccessToken` path returns before the cache.
        let store = scripted();
        let cache = TokenCache::with_store(store.clone());
        let config = OAuth2Config::from_provider(
            &flex_odbc_proto::OAuth2Provider::default(),
            &ConnectionString::parse("OAuth2AccessToken=literal-sentinel")
                .expect("connection string"),
        )
        .expect("config");
        let transport = crate::oauth::http::ScriptedTransport::new();
        crate::odbc::auth::acquire_oauth2(
            &config,
            &transport,
            &cache,
            100,
            None,
            false,
            &crate::odbc::auth::AcquisitionSeams {
                interactive: None,
                device: None,
                cancel: None,
                discovery_clock: &|| Duration::ZERO,
            },
        )
        .expect("explicit token");
        assert_eq!(store.calls(StoreOperation::Load), 0);
        assert_eq!(store.calls(StoreOperation::Save), 0);
        assert_eq!(store.len(), 0);
    }

    #[test]
    fn in_flight_device_code_is_never_persisted() {
        let store = scripted();
        let cache = TokenCache::with_store(store.clone());
        let key = partition(Flow::DeviceCode);

        let entry = cache
            .acquire(
                &|| false,
                &key,
                100,
                true,
                || {
                    // The device authorization is in flight here: no token
                    // exists yet, so nothing is written before the poll.
                    assert_eq!(
                        store.calls(StoreOperation::Save),
                        0,
                        "an in-flight device authorization writes no file"
                    );
                    assert!(store.raw(&key).is_none());
                    Ok(access("device-access", Some(3600), Some("device-refresh")))
                },
                |_| panic!("a fresh acquisition must not refresh"),
            )
            .expect("device token");
        assert_eq!(entry.access_token.expose(), "device-access");
        assert_eq!(
            store.calls(StoreOperation::Save),
            1,
            "only the acquired token is written"
        );
        assert_eq!(store.len(), 1);
    }

    #[test]
    fn persisted_entry_is_not_loaded_under_a_different_partition_key() {
        let store = scripted();
        let cache = TokenCache::with_store(store.clone());
        let base = CacheKey::new(
            "https://issuer.example",
            "client",
            "scope",
            Flow::AuthorizationCode,
            Some(&Secret::new("secret".to_owned())),
            Some("uid"),
        );
        cache
            .acquire(
                &|| false,
                &base,
                100,
                false,
                || Ok(access("persisted", Some(3600), Some("refresh"))),
                |_| panic!("a fresh acquisition must not refresh"),
            )
            .expect("acquisition");
        assert_eq!(store.len(), 1);

        let variants = [
            CacheKey::new(
                "https://other.example",
                "client",
                "scope",
                Flow::AuthorizationCode,
                Some(&Secret::new("secret".to_owned())),
                Some("uid"),
            ),
            CacheKey::new(
                "https://issuer.example",
                "other-client",
                "scope",
                Flow::AuthorizationCode,
                Some(&Secret::new("secret".to_owned())),
                Some("uid"),
            ),
            CacheKey::new(
                "https://issuer.example",
                "client",
                "other-scope",
                Flow::AuthorizationCode,
                Some(&Secret::new("secret".to_owned())),
                Some("uid"),
            ),
            CacheKey::new(
                "https://issuer.example",
                "client",
                "scope",
                Flow::AuthorizationCode,
                Some(&Secret::new("other-secret".to_owned())),
                Some("uid"),
            ),
            CacheKey::new(
                "https://issuer.example",
                "client",
                "scope",
                Flow::AuthorizationCode,
                Some(&Secret::new("secret".to_owned())),
                Some("other-uid"),
            ),
            CacheKey::new(
                "https://issuer.example",
                "client",
                "scope",
                Flow::DeviceCode,
                Some(&Secret::new("secret".to_owned())),
                Some("uid"),
            ),
        ];
        for variant in variants {
            let restarted = TokenCache::with_store(store.clone());
            let entry = restarted
                .acquire(
                    &|| false,
                    &variant,
                    100,
                    false,
                    || Ok(access("fresh", Some(3600), Some("refresh"))),
                    |_| panic!("a different identity must not refresh"),
                )
                .expect("fresh acquisition");
            assert_eq!(
                entry.access_token.expose(),
                "fresh",
                "a different identity never reads the persisted entry"
            );
        }
    }

    #[test]
    fn loaded_entry_with_more_than_60_seconds_remaining_is_reused_across_a_restart() {
        let store = scripted();
        let first = TokenCache::with_store(store.clone());
        let key = key();
        first
            .acquire(
                &|| false,
                &key,
                100,
                false,
                || Ok(access("persisted", Some(61), Some("refresh"))),
                |_| panic!("a fresh acquisition must not refresh"),
            )
            .expect("acquisition");

        let restarted = TokenCache::with_store(store.clone());
        let reused = restarted
            .acquire(
                &|| false,
                &key,
                100,
                false,
                || panic!("61 seconds remain: no acquisition"),
                |_| panic!("61 seconds remain: no refresh"),
            )
            .expect("reuse");
        assert_eq!(reused.access_token.expose(), "persisted");

        // Exactly 60 seconds is not reused; the stored refresh token drives the
        // refresh path.
        let boundary = TokenCache::with_store(store);
        let refreshed = boundary
            .acquire(
                &|| false,
                &key,
                101,
                false,
                || panic!("the stored refresh token must be used"),
                |refresh_token| {
                    assert_eq!(refresh_token, "refresh");
                    Ok(access("refreshed", Some(3600), None))
                },
            )
            .expect("refresh at the boundary");
        assert_eq!(refreshed.access_token.expose(), "refreshed");
    }

    #[test]
    fn loaded_expired_entry_with_a_refresh_token_refreshes_and_rewrites_the_file() {
        let store = scripted();
        let first = TokenCache::with_store(store.clone());
        let key = key();
        first
            .acquire(
                &|| false,
                &key,
                100,
                false,
                || Ok(access("expired", Some(0), Some("refresh"))),
                |_| panic!("a fresh acquisition must not refresh"),
            )
            .expect("acquisition");

        let restarted = TokenCache::with_store(store.clone());
        let refreshed = restarted
            .acquire(
                &|| false,
                &key,
                1000,
                false,
                || panic!("the persisted refresh token must be used"),
                |refresh_token| {
                    assert_eq!(refresh_token, "refresh");
                    Ok(access("refreshed", Some(3600), Some("rotated")))
                },
            )
            .expect("refresh after a restart");
        assert_eq!(refreshed.access_token.expose(), "refreshed");

        let payload = store.raw(&key).expect("the file is rewritten");
        let parsed = parse(&key, &payload, 1000).expect("the new payload is valid");
        assert_eq!(parsed.access_token.expose(), "refreshed");
        assert_eq!(parsed.expires_at, 4600);
        assert_eq!(
            parsed.refresh_token.as_ref().expect("refresh").expose(),
            "rotated"
        );

        let third = TokenCache::with_store(store);
        let reused = third
            .acquire(
                &|| false,
                &key,
                1000,
                false,
                || panic!("the rewritten entry must be reused"),
                |_| panic!("the rewritten entry must be reused"),
            )
            .expect("reuse");
        assert_eq!(reused.access_token.expose(), "refreshed");
    }

    #[test]
    fn expired_entry_without_a_refresh_token_is_discarded() {
        let store = scripted();
        let cache = TokenCache::with_store(store);
        let key = key();
        cache.insert(key, CacheEntry::test(10, None));
        let entry = cache
            .acquire(
                &|| false,
                &key,
                100,
                true,
                || Ok(access("fresh", Some(3600), None)),
                |_| panic!("no refresh token exists"),
            )
            .expect("fresh acquisition");
        assert_eq!(entry.access_token.expose(), "fresh");

        // A scripted-store entry with an empty refresh field is discarded too.
        let store = scripted();
        let cache = TokenCache::with_store(store.clone());
        let expired = key;
        store.put_raw(
            expired,
            test_payload(
                &expired,
                1,
                PAYLOAD_TAG,
                "stored",
                "Bearer",
                "",
                "scope",
                10,
                50,
            ),
        );
        let entry = cache
            .acquire(
                &|| false,
                &expired,
                100,
                true,
                || Ok(access("fresh", Some(3600), None)),
                |_| panic!("no refresh token exists"),
            )
            .expect("fresh acquisition");
        assert_eq!(entry.access_token.expose(), "fresh");
        assert!(
            !protected_store::persistable(&expired, &entry),
            "the fresh entry carries no refresh token and is not rewritten"
        );
    }

    #[test]
    fn invalid_grant_deletes_the_persisted_and_in_memory_entries() {
        // With a permitted fresh flow the new entry is written.
        let store = scripted();
        let cache = TokenCache::with_store(store.clone());
        let key = key();
        cache
            .acquire(
                &|| false,
                &key,
                100,
                false,
                || Ok(access("persisted", Some(0), Some("stale-refresh"))),
                |_| panic!("a fresh acquisition must not refresh"),
            )
            .expect("acquisition");
        assert!(store.contains(&key));

        let entry = cache
            .acquire(
                &|| false,
                &key,
                1000,
                true,
                || Ok(access("reacquired", Some(3600), Some("new-refresh"))),
                |_| Err(AuthError::invalid_grant("invalid_grant")),
            )
            .expect("fresh fallback");
        assert_eq!(entry.access_token.expose(), "reacquired");
        assert_eq!(
            store.calls(StoreOperation::Delete),
            1,
            "invalid_grant deletes before the fallback"
        );
        let payload = store.raw(&key).expect("the fallback writes a new entry");
        let parsed = parse(&key, &payload, 1000).expect("valid payload");
        assert_eq!(parsed.access_token.expose(), "reacquired");

        // Without a permitted flow the connect is 28000 and the file is gone.
        let store = scripted();
        let cache = TokenCache::with_store(store.clone());
        let key = partition(Flow::AuthorizationCode);
        cache
            .acquire(
                &|| false,
                &key,
                100,
                false,
                || Ok(access("persisted", Some(0), Some("stale-refresh"))),
                |_| panic!("a fresh acquisition must not refresh"),
            )
            .expect("acquisition");
        let error = cache
            .acquire(
                &|| false,
                &key,
                1000,
                false,
                || {
                    Err(AuthError::authorization(
                        "interactive consent is required for the OAuth2 authorization-code flow",
                    ))
                },
                |_| Err(AuthError::invalid_grant("invalid_grant")),
            )
            .expect_err("interactive consent required");
        assert_eq!(error.sql_state, "28000");
        assert!(!store.contains(&key), "the persisted entry is deleted");
        assert!(cache.peek(&key).is_none(), "the memory entry is evicted");
    }

    #[test]
    fn post_acquisition_28000_leaves_both_tiers_unchanged() {
        let store = scripted();
        let cache = TokenCache::with_store(store.clone());
        let key = key();
        cache
            .acquire(
                &|| false,
                &key,
                100,
                false,
                || Ok(access("persisted", Some(3600), Some("refresh"))),
                |_| panic!("a fresh acquisition must not refresh"),
            )
            .expect("acquisition");
        assert!(store.contains(&key));

        let error = cache
            .refresh_rejected(&|| false, &key, 1000, "persisted", None, |_| {
                Err(AuthError::authorization(
                    "the data source rejected the token",
                ))
            })
            .expect_err("28000");
        assert_eq!(error.sql_state, "28000");
        assert!(store.contains(&key), "the file is unchanged");
        assert_eq!(store.calls(StoreOperation::Delete), 0);
        assert!(
            cache.peek(&key).is_some(),
            "the in-memory entry is unchanged"
        );
    }

    #[test]
    fn refresh_token_rotation_rewrites_the_file() {
        let store = scripted();
        let cache = TokenCache::with_store(store.clone());
        let key = key();
        cache
            .acquire(
                &|| false,
                &key,
                100,
                false,
                || Ok(access("first", Some(0), Some("old-refresh"))),
                |_| panic!("a fresh acquisition must not refresh"),
            )
            .expect("acquisition");

        cache
            .acquire(
                &|| false,
                &key,
                1000,
                false,
                || panic!("the stored refresh token must be used"),
                |refresh_token| {
                    assert_eq!(refresh_token, "old-refresh");
                    Ok(access("second", Some(3600), Some("new-refresh")))
                },
            )
            .expect("refresh");
        let payload = store.raw(&key).expect("payload");
        let parsed = parse(&key, &payload, 1000).expect("valid payload");
        assert_eq!(parsed.access_token.expose(), "second");
        assert_eq!(
            parsed.refresh_token.as_ref().expect("refresh").expose(),
            "new-refresh"
        );

        // A later load refreshes with the rotated token.
        let restarted = TokenCache::with_store(store);
        restarted
            .acquire(
                &|| false,
                &key,
                5000,
                false,
                || panic!("the rotated refresh token must be used"),
                |refresh_token| {
                    assert_eq!(refresh_token, "new-refresh");
                    Ok(access("third", Some(3600), None))
                },
            )
            .expect("refresh with the rotated token");
    }

    #[test]
    fn cross_process_rotation_loser_gets_invalid_grant_and_deletes() {
        let store = scripted();
        let key = key();

        // Process A acquires and persists a refresh token.
        let a = TokenCache::with_store(store.clone());
        a.acquire(
            &|| false,
            &key,
            100,
            false,
            || Ok(access("first", Some(100), Some("refresh-0"))),
            |_| panic!("a fresh acquisition must not refresh"),
        )
        .expect("acquisition");

        // Process B loads the same entry while it is fresh.
        let b = TokenCache::with_store(store.clone());
        b.acquire(
            &|| false,
            &key,
            100,
            false,
            || panic!("the persisted entry must load"),
            |_| panic!("the persisted entry is fresh"),
        )
        .expect("loaded entry");

        // A rotates the refresh token.
        a.acquire(
            &|| false,
            &key,
            200,
            false,
            || panic!("the stored refresh token must be used"),
            |refresh_token| {
                assert_eq!(refresh_token, "refresh-0");
                Ok(access("rotated", Some(3600), Some("refresh-1")))
            },
        )
        .expect("rotation");

        // B's stale token is rejected; the loser deletes and follows the
        // decision-6 fallback.
        let error = b
            .acquire(
                &|| false,
                &key,
                200,
                false,
                || {
                    Err(AuthError::authorization(
                        "interactive consent is required for the OAuth2 authorization-code flow",
                    ))
                },
                |refresh_token| {
                    assert_eq!(refresh_token, "refresh-0");
                    Err(AuthError::invalid_grant("invalid_grant"))
                },
            )
            .expect_err("the loser receives invalid_grant");
        assert_eq!(error.sql_state, "28000");
        assert_eq!(store.calls(StoreOperation::Delete), 1);
        assert!(!store.contains(&key), "the loser deletes the entry");
    }

    #[test]
    fn store_load_failure_is_an_in_memory_miss() {
        let store = scripted();
        let cache = TokenCache::with_store(store.clone());
        let key = key();
        cache
            .acquire(
                &|| false,
                &key,
                100,
                false,
                || Ok(access("persisted", Some(3600), Some("refresh"))),
                |_| panic!("a fresh acquisition must not refresh"),
            )
            .expect("acquisition");

        store.fail(StoreOperation::Load);
        let restarted = TokenCache::with_store(store);
        let entry = restarted
            .acquire(
                &|| false,
                &key,
                100,
                false,
                || Ok(access("fresh", Some(3600), Some("refresh"))),
                |_| panic!("a failed load is a miss"),
            )
            .expect("normal fresh acquisition");
        assert_eq!(entry.access_token.expose(), "fresh");
    }

    #[test]
    fn store_save_and_delete_failures_are_ignored() {
        let store = scripted();
        store.fail(StoreOperation::Save);
        let cache = TokenCache::with_store(store.clone());
        let key = key();
        let entry = cache
            .acquire(
                &|| false,
                &key,
                100,
                false,
                || Ok(access("acquired", Some(3600), Some("refresh"))),
                |_| panic!("a fresh acquisition must not refresh"),
            )
            .expect("a failed save is a no-op");
        assert_eq!(entry.access_token.expose(), "acquired");
        assert_eq!(store.len(), 0);

        // A failed delete on invalid_grant is likewise ignored.
        let store = scripted();
        let cache = TokenCache::with_store(store.clone());
        let key = partition(Flow::AuthorizationCode);
        cache
            .acquire(
                &|| false,
                &key,
                100,
                false,
                || Ok(access("persisted", Some(0), Some("stale-refresh"))),
                |_| panic!("a fresh acquisition must not refresh"),
            )
            .expect("acquisition");
        store.fail(StoreOperation::Delete);
        let error = cache
            .acquire(
                &|| false,
                &key,
                1000,
                false,
                || {
                    Err(AuthError::authorization(
                        "interactive consent is required for the OAuth2 authorization-code flow",
                    ))
                },
                |_| Err(AuthError::invalid_grant("invalid_grant")),
            )
            .expect_err("interactive consent required");
        assert_eq!(error.sql_state, "28000");
        assert!(
            cache.peek(&key).is_none(),
            "the memory entry is still evicted"
        );
        let _ = payload_times(&store.raw(&key).expect("the file remains"));
    }

    #[test]
    fn token_cache_entries_are_bounded_to_the_persistent_cap() {
        let cache = TokenCache::new();
        for index in 0..protected_store::MAX_ENTRIES + 16 {
            let key = CacheKey::new(
                "https://issuer.example",
                &format!("client-{index}"),
                "scope",
                Flow::ClientCredentials,
                None,
                None,
            );
            cache.insert(key, CacheEntry::test(1_000_000, None));
        }
        assert_eq!(
            cache.entries.lock_recover().len(),
            protected_store::MAX_ENTRIES
        );
    }

    #[test]
    fn token_cache_evicts_an_expired_entry_at_the_cap() {
        let cache = TokenCache::new();
        let expired = CacheKey::new(
            "https://issuer.example",
            "expired-client",
            "scope",
            Flow::ClientCredentials,
            None,
            None,
        );
        cache.insert(expired, CacheEntry::test(10, None));
        for index in 0..protected_store::MAX_ENTRIES - 1 {
            let key = CacheKey::new(
                "https://issuer.example",
                &format!("live-{index}"),
                "scope",
                Flow::ClientCredentials,
                None,
                None,
            );
            cache.insert(key, CacheEntry::test(1_000_000, None));
        }
        for index in 0..16 {
            let key = CacheKey::new(
                "https://issuer.example",
                &format!("late-{index}"),
                "scope",
                Flow::ClientCredentials,
                None,
                None,
            );
            cache.insert(key, CacheEntry::test(1_000_000, None));
        }
        assert!(
            cache.peek(&expired).is_none(),
            "the expired entry is evicted first"
        );
        assert_eq!(
            cache.entries.lock_recover().len(),
            protected_store::MAX_ENTRIES
        );
    }

    #[test]
    fn token_cache_flights_are_pruned_when_idle() {
        let cache = TokenCache::new();
        for index in 0..2 * protected_store::MAX_ENTRIES {
            let key = CacheKey::new(
                "https://issuer.example",
                &format!("flight-{index}"),
                "scope",
                Flow::ClientCredentials,
                None,
                None,
            );
            let flight = cache.flight(&key);
            drop(flight);
        }
        assert!(
            cache.flights.lock_recover().len() <= protected_store::MAX_ENTRIES,
            "idle flights are pruned to the cap"
        );
    }

    #[test]
    fn token_cache_keeps_an_active_flight() {
        let cache = TokenCache::new();
        let held_key = CacheKey::new(
            "https://issuer.example",
            "held-client",
            "scope",
            Flow::ClientCredentials,
            None,
            None,
        );
        let held = cache.flight(&held_key);
        for index in 0..2 * protected_store::MAX_ENTRIES {
            let key = CacheKey::new(
                "https://issuer.example",
                &format!("other-flight-{index}"),
                "scope",
                Flow::ClientCredentials,
                None,
                None,
            );
            let flight = cache.flight(&key);
            drop(flight);
        }
        assert!(
            cache.flights.lock_recover().len() <= protected_store::MAX_ENTRIES,
            "idle flights are pruned to the cap"
        );
        assert!(
            Arc::ptr_eq(&held, &cache.flight(&held_key)),
            "a held flight is never pruned"
        );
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

    #[test]
    fn acquire_waiter_cancel_returns_hy008_while_the_leader_publishes() {
        let cache = Arc::new(TokenCache::new());
        let key = key();
        let acquisitions = Arc::new(AtomicUsize::new(0));
        let (entered_tx, entered_rx) = std::sync::mpsc::channel();
        let (mut release, release_rx) = GateRelease::new();
        let leader = {
            let cache = Arc::clone(&cache);
            let acquisitions = Arc::clone(&acquisitions);
            std::thread::spawn(move || {
                cache.acquire(
                    &|| false,
                    &key,
                    0,
                    false,
                    || {
                        acquisitions.fetch_add(1, Ordering::SeqCst);
                        entered_tx.send(()).expect("leader signals entry");
                        release_rx.recv().expect("leader gate opens");
                        Ok(access("leader", Some(3600), None))
                    },
                    |_| panic!("no refresh token"),
                )
            })
        };
        entered_rx
            .recv_timeout(Duration::from_secs(5))
            .expect("the leader reached fresh");

        let cancelled = Arc::new(AtomicBool::new(false));
        let waiter_cancel = Arc::clone(&cancelled);
        let (result_tx, result_rx) = std::sync::mpsc::channel();
        let waiter = {
            let cache = Arc::clone(&cache);
            std::thread::spawn(move || {
                let result = cache.acquire(
                    &|| waiter_cancel.load(Ordering::SeqCst),
                    &key,
                    0,
                    false,
                    || panic!("a cancelled waiter must not become leader"),
                    |_| panic!("no refresh token"),
                );
                drop(result_tx.send(result));
            })
        };
        std::thread::sleep(Duration::from_millis(50));
        assert!(
            matches!(
                result_rx.try_recv(),
                Err(std::sync::mpsc::TryRecvError::Empty)
            ),
            "the waiter is blocked on the leader's flight"
        );

        let cancelled_at = std::time::Instant::now();
        cancelled.store(true, Ordering::SeqCst);
        let waiter_result = result_rx
            .recv_timeout(Duration::from_secs(2))
            .expect("the cancelled waiter returns promptly");
        let error = waiter_result.expect_err("a cancelled waiter returns HY008");
        assert_eq!(error.sql_state, "HY008");
        assert!(
            cancelled_at.elapsed() < Duration::from_secs(2),
            "the waiter observes the cancel while the leader holds the flight"
        );
        assert_eq!(
            acquisitions.load(Ordering::SeqCst),
            1,
            "the cancelled waiter did not run fresh"
        );

        release.release();
        let leader_result = leader
            .join()
            .expect("leader thread")
            .expect("the leader still completes");
        assert_eq!(leader_result.access_token.expose(), "leader");
        waiter.join().expect("waiter thread");

        let shared = cache
            .acquire(
                &|| false,
                &key,
                10,
                false,
                || panic!("the leader published the shared token"),
                |_| panic!("no refresh token"),
            )
            .expect("shared token");
        assert_eq!(shared.access_token.expose(), "leader");
        assert_eq!(acquisitions.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn acquire_recovers_from_a_poisoned_leader_flight() {
        let cache = Arc::new(TokenCache::new());
        let key = key();
        // Keep the flight alive so the recovery acquire reuses the poisoned
        // mutex instead of pruning it as idle.
        let _flight = cache.flight(&key);
        let leader = {
            let cache = Arc::clone(&cache);
            std::thread::spawn(move || {
                cache.acquire(
                    &|| false,
                    &key,
                    0,
                    false,
                    || panic!("the leader panics while holding the flight"),
                    |_| panic!("no refresh token"),
                )
            })
        };
        assert!(
            leader.join().is_err(),
            "the leader thread panics while holding the flight"
        );

        let (result_tx, result_rx) = std::sync::mpsc::channel();
        let recovery = {
            let cache = Arc::clone(&cache);
            std::thread::spawn(move || {
                let result = cache.acquire(
                    &|| false,
                    &key,
                    0,
                    false,
                    || Ok(access("recovered", Some(3600), None)),
                    |_| panic!("no refresh token"),
                );
                drop(result_tx.send(result));
            })
        };
        let entry = result_rx
            .recv_timeout(Duration::from_secs(2))
            .expect("the recovery acquire returns instead of hanging")
            .expect("the poisoned flight recovers");
        assert_eq!(entry.access_token.expose(), "recovered");
        recovery.join().expect("recovery thread");

        let shared = cache
            .acquire(
                &|| false,
                &key,
                0,
                false,
                || panic!("the recovered token was published"),
                |_| panic!("no refresh token"),
            )
            .expect("shared token");
        assert_eq!(shared.access_token.expose(), "recovered");
    }

    #[test]
    fn refresh_rejected_waiter_cancel_returns_hy008_while_the_leader_rotates() {
        let cache = Arc::new(TokenCache::new());
        let key = key();
        cache.insert(key, CacheEntry::test(0, Some("old-refresh")));
        let (entered_tx, entered_rx) = std::sync::mpsc::channel();
        let (mut release, release_rx) = GateRelease::new();
        let leader = {
            let cache = Arc::clone(&cache);
            std::thread::spawn(move || {
                cache.refresh_rejected(
                    &|| false,
                    &key,
                    100,
                    "cached-access",
                    None,
                    |refresh_token| {
                        assert_eq!(refresh_token, "old-refresh");
                        entered_tx.send(()).expect("leader signals entry");
                        release_rx.recv().expect("leader gate opens");
                        Ok(access("rotated", Some(3600), Some("new-refresh")))
                    },
                )
            })
        };
        entered_rx
            .recv_timeout(Duration::from_secs(5))
            .expect("the leader reached refresh");

        let cancelled = Arc::new(AtomicBool::new(false));
        let waiter_cancel = Arc::clone(&cancelled);
        let (result_tx, result_rx) = std::sync::mpsc::channel();
        let waiter = {
            let cache = Arc::clone(&cache);
            std::thread::spawn(move || {
                let result = cache.refresh_rejected(
                    &|| waiter_cancel.load(Ordering::SeqCst),
                    &key,
                    100,
                    "cached-access",
                    None,
                    |_| panic!("a cancelled waiter must not refresh"),
                );
                drop(result_tx.send(result));
            })
        };
        std::thread::sleep(Duration::from_millis(50));
        assert!(
            matches!(
                result_rx.try_recv(),
                Err(std::sync::mpsc::TryRecvError::Empty)
            ),
            "the waiter is blocked on the leader's refresh flight"
        );

        let cancelled_at = std::time::Instant::now();
        cancelled.store(true, Ordering::SeqCst);
        let waiter_result = result_rx
            .recv_timeout(Duration::from_secs(2))
            .expect("the cancelled waiter returns promptly");
        let error = waiter_result.expect_err("a cancelled waiter returns HY008");
        assert_eq!(error.sql_state, "HY008");
        assert!(
            cancelled_at.elapsed() < Duration::from_secs(2),
            "the waiter observes the cancel while the leader holds the flight"
        );

        release.release();
        let leader_entry = leader
            .join()
            .expect("leader thread")
            .expect("the leader still completes its refresh");
        assert_eq!(leader_entry.access_token.expose(), "rotated");
        waiter.join().expect("waiter thread");
        let cached = cache.peek(&key).expect("the rotated entry is cached");
        assert_eq!(cached.access_token.expose(), "rotated");
        assert_eq!(
            cached
                .refresh_token
                .as_ref()
                .expect("rotated refresh token")
                .expose(),
            "new-refresh"
        );
    }
}
