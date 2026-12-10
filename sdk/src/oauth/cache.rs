//! The process-global OAuth2 token cache, refresh, and single-flight
//! (ADR 0009 decision 6).
//!
//! An entry is partitioned by a SHA-256 key over the client identity and grant.
//! A token with a known expiry is reused while `expires_at - now > 60`; a token
//! with unknown expiry is not reused. Concurrent connects with one key share
//! one acquisition. An expired entry with a refresh token is refreshed; a
//! rotated refresh token replaces the cached one. An `invalid_grant` evicts the
//! entry and falls back to a fresh flow only when the caller permits it.

use std::collections::HashMap;
#[cfg(test)]
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use sha2::{Digest, Sha256};

use crate::oauth::config::Flow;
use crate::oauth::token::AccessToken;
use crate::odbc::auth::AuthError;
use crate::secret::Secret;

/// The 60-second reuse margin.
const REUSE_MARGIN_SECONDS: u64 = 60;

/// A partition key: a SHA-256 digest over the client identity and grant.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct CacheKey([u8; 32]);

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
        Self(key)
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
        Self {
            access_token: token.access_token,
            token_type: token.token_type,
            expires_at: token
                .expires_in
                .map(|seconds| now.saturating_add(seconds))
                .unwrap_or(0),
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

/// The in-memory, process-global token cache.
pub(crate) struct TokenCache {
    entries: Mutex<HashMap<CacheKey, CacheEntry>>,
    flights: Mutex<HashMap<CacheKey, Arc<Mutex<()>>>>,
}

impl Default for TokenCache {
    fn default() -> Self {
        Self {
            entries: Mutex::new(HashMap::new()),
            flights: Mutex::new(HashMap::new()),
        }
    }
}

impl TokenCache {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    /// The process-lifetime cache.
    pub(crate) fn global() -> &'static TokenCache {
        static CACHE: OnceLock<TokenCache> = OnceLock::new();
        CACHE.get_or_init(TokenCache::new)
    }

    /// Acquire a token for `key`, reusing, refreshing, or acquiring fresh.
    ///
    /// `now` is Unix seconds. `fresh` runs only when the cache cannot serve or
    /// refresh the entry; `refresh` receives the cached refresh token. Two
    /// concurrent callers with one key share one acquisition.
    pub(crate) fn acquire<F, R>(
        &self,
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
        let _guard = flight
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some(entry) = self.reusable(key, now) {
            return Ok(entry);
        }

        if let Some(entry) = self.peek(key) {
            let expired = entry.expires_at != 0
                && entry.expires_at.saturating_sub(now) <= REUSE_MARGIN_SECONDS;
            if expired {
                if let Some(refresh_token) = entry.refresh_token.clone() {
                    match refresh(refresh_token.expose()) {
                        Ok(token) => {
                            let entry = CacheEntry::from_token(token, now, Some(refresh_token));
                            self.insert(*key, entry.clone());
                            return Ok(entry);
                        }
                        Err(error) if error.is_invalid_grant() => {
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
            } else {
                // Unknown expiry is not reused; discard it and acquire fresh.
                self.evict(key);
            }
        }

        let token = fresh()?;
        let entry = CacheEntry::from_token(token, now, None);
        self.insert(*key, entry.clone());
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
        let _guard = flight
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());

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
                Ok(entry)
            }
            Err(error) if error.is_invalid_grant() => {
                self.evict(key);
                Err(error)
            }
            Err(error) => Err(error),
        }
    }

    fn reusable(&self, key: &CacheKey, now: u64) -> Option<CacheEntry> {
        let entries = self
            .entries
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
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
        self.entries
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .get(key)
            .cloned()
    }

    pub(crate) fn insert(&self, key: CacheKey, entry: CacheEntry) {
        self.entries
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .insert(key, entry);
    }

    pub(crate) fn evict(&self, key: &CacheKey) {
        self.entries
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .remove(key);
    }

    fn flight(&self, key: &CacheKey) -> Arc<Mutex<()>> {
        let mut flights = self
            .flights
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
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
    use crate::setup::dsn::ConnectionString;

    fn access(access_token: &str, expires_in: Option<u64>, refresh: Option<&str>) -> AccessToken {
        AccessToken {
            access_token: Secret::new(access_token.to_owned()),
            token_type: "Bearer".to_owned(),
            expires_in,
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
        OAuth2Config::parse(
            &ConnectionString::parse(
                "OAuth2RefreshToken=r;OAuth2TokenEndpoint=https://issuer/token;OAuth2ClientId=client",
            )
            .expect("connection string"),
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
    fn unknown_expiry_is_not_reused() {
        let cache = TokenCache::new();
        let key = key();
        cache.insert(key, CacheEntry::test(0, None));
        assert!(cache.reusable(&key, 0).is_none());

        // The acquire path discards an unknown-expiry entry and acquires fresh
        // instead of failing a client-credentials connect.
        let fresh = cache
            .acquire(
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
            .refresh_rejected(&key, 100, "cached-access", None, |refresh_token| {
                assert_eq!(refresh_token, "old-refresh");
                Ok(access("refreshed", Some(3600), Some("new-refresh")))
            })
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
            .refresh_rejected(&key, 100, "cached-access", None, |_| {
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
}
