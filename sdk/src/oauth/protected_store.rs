//! The protected second-tier token store seam and its payload format
//! (ADR 0009 decision 6).
//!
//! The in-memory tier is consulted first; this store survives process exit.
//! Every method is best-effort: an adapter failure is a miss or a no-op, never
//! an error or a panic, because persistence must not fail a connect. The
//! production adapter is the DPAPI file store in `platform.rs`; tests inject
//! [`ScriptedStore`], which keeps the serialized payload in memory and records
//! per-operation faults and call counts.
//!
//! The payload is the frozen decision-6 layout: the `FXOTOK01` tag, the
//! 32-byte partition key, a one-byte flow tag, length-prefixed UTF-8
//! `access_token`, `token_type`, `refresh_token`, and `scope`, then
//! little-endian `expires_at` and `last_written_at` Unix seconds, with no
//! trailing bytes.

#[cfg(test)]
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use zeroize::Zeroize;

use crate::oauth::cache::{CacheEntry, CacheKey};
use crate::oauth::config::Flow;
use crate::secret::Secret;
#[cfg(test)]
use crate::sync::MutexExt;

/// The payload version tag.
pub(crate) const PAYLOAD_TAG: &[u8; 8] = b"FXOTOK01";

/// The fixed directory bound (ADR 0009 decision 6).
pub(crate) const MAX_ENTRIES: usize = 64;

/// The fixed age cap: 30 days in seconds (ADR 0009 decision 6).
pub(crate) const MAX_AGE_SECONDS: u64 = 30 * 86_400;

/// The per-entry byte cap for a protected entry file. A real DPAPI entry is a
/// few hundred bytes; an entry file larger than this is corrupt or hostile and
/// is deleted unread instead of being brought fully resident (M5).
pub(crate) const MAX_ENTRY_BYTES: u64 = 64 * 1024;

/// The second-tier store. `load` returns `None` on every failure and on a
/// stale or invalid entry; `save` and `delete` never report anything.
pub(crate) trait ProtectedTokenStore: Send + Sync {
    fn load(&self, key: &CacheKey, now: u64) -> Option<CacheEntry>;
    fn save(&self, key: &CacheKey, entry: &CacheEntry, now: u64);
    fn delete(&self, key: &CacheKey);
}

/// A plaintext payload buffer, zeroized when dropped.
///
/// The DPAPI adapter protects the serialized bytes from one of these and
/// copies the `CryptUnprotectData` output into another before `LocalFree`.
pub(crate) struct Plaintext {
    bytes: Vec<u8>,
    #[cfg(test)]
    pub(crate) zeroize_probe: Option<std::sync::Arc<AtomicBool>>,
}

impl Plaintext {
    pub(crate) fn new(bytes: Vec<u8>) -> Self {
        Self {
            bytes,
            #[cfg(test)]
            zeroize_probe: None,
        }
    }

    pub(crate) fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    #[cfg(test)]
    pub(crate) fn bytes_mut(&mut self) -> &mut [u8] {
        &mut self.bytes
    }

    fn push(&mut self, bytes: &[u8]) {
        self.bytes.extend_from_slice(bytes);
    }

    /// Overwrite the buffer in place.
    pub(crate) fn zeroize_now(&mut self) {
        self.bytes.zeroize();
    }
}

impl Drop for Plaintext {
    fn drop(&mut self) {
        self.zeroize_now();
        #[cfg(test)]
        if let Some(probe) = self.zeroize_probe.take() {
            probe.store(true, Ordering::SeqCst);
        }
    }
}

/// The one-byte flow tag, or `None` for a flow that is never persisted.
fn flow_tag(flow: Flow) -> Option<u8> {
    match flow {
        Flow::AuthorizationCode => Some(1),
        Flow::DeviceCode => Some(2),
        Flow::ClientCredentials => None,
    }
}

fn flow_for_tag(tag: u8) -> Option<Flow> {
    match tag {
        1 => Some(Flow::AuthorizationCode),
        2 => Some(Flow::DeviceCode),
        _ => None,
    }
}

/// Whether the decision-6 persist table admits this entry: the
/// authorization-code or device-code flow, a non-empty refresh token, and a
/// known non-zero expiry.
pub(crate) fn persistable(key: &CacheKey, entry: &CacheEntry) -> bool {
    flow_tag(key.flow()).is_some()
        && entry.expires_at != 0
        && entry
            .refresh_token
            .as_ref()
            .is_some_and(|token| !token.expose().is_empty())
}

/// Serialize a persistable entry. A non-persistable entry yields `None`, so a
/// caller that reaches the serialization with one writes nothing.
pub(crate) fn serialize(key: &CacheKey, entry: &CacheEntry, now: u64) -> Option<Plaintext> {
    if !persistable(key, entry) {
        return None;
    }
    let flow = flow_tag(key.flow())?;
    let refresh = entry.refresh_token.as_ref()?;
    let fields = [
        entry.access_token.expose().as_str(),
        entry.token_type.as_str(),
        refresh.expose().as_str(),
        entry.scope.as_str(),
    ];
    if fields
        .iter()
        .any(|field| u32::try_from(field.len()).is_err())
    {
        return None;
    }

    let capacity = PAYLOAD_TAG.len()
        + key.digest().len()
        + 1
        + fields.iter().map(|f| 4 + f.len()).sum::<usize>()
        + 16;
    let mut payload = Plaintext::new(Vec::with_capacity(capacity));
    payload.push(PAYLOAD_TAG);
    payload.push(key.digest());
    payload.push(&[flow]);
    for field in fields {
        payload.push(&(field.len() as u32).to_le_bytes());
        payload.push(field.as_bytes());
    }
    payload.push(&entry.expires_at.to_le_bytes());
    payload.push(&now.to_le_bytes());
    Some(payload)
}

/// Parse a decrypted payload, validating the tag, embedded key, flow, token
/// type, field lengths, trailing bytes, and the 30-day age cap. Any failure is
/// `None`; the caller deletes the file.
pub(crate) fn parse(key: &CacheKey, plaintext: &[u8], now: u64) -> Option<CacheEntry> {
    let mut cursor = Cursor::new(plaintext);
    if cursor.take(PAYLOAD_TAG.len())? != PAYLOAD_TAG {
        return None;
    }
    if cursor.take(key.digest().len())? != key.digest() {
        return None;
    }
    let flow = flow_for_tag(cursor.one()?)?;
    if flow != key.flow() {
        return None;
    }

    let access_token = Secret::new(read_text(&mut cursor)?);
    let token_type = read_text(&mut cursor)?;
    let refresh_token = Secret::new(read_text(&mut cursor)?);
    let scope = read_text(&mut cursor)?;
    let expires_at = cursor.u64()?;
    let last_written_at = cursor.u64()?;
    if cursor.remaining() != 0 {
        return None;
    }
    if !token_type.eq_ignore_ascii_case("Bearer") {
        return None;
    }
    if now.saturating_sub(last_written_at) >= MAX_AGE_SECONDS {
        return None;
    }

    Some(CacheEntry {
        access_token,
        token_type,
        expires_at,
        refresh_token: (!refresh_token.expose().is_empty()).then_some(refresh_token),
        scope,
        #[cfg(test)]
        zeroize_probe: None,
    })
}

fn read_text(cursor: &mut Cursor<'_>) -> Option<String> {
    let length = cursor.u32()? as usize;
    let bytes = cursor.take(length)?;
    std::str::from_utf8(bytes).ok().map(str::to_owned)
}

struct Cursor<'a> {
    bytes: &'a [u8],
    position: usize,
}

impl<'a> Cursor<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, position: 0 }
    }

    fn remaining(&self) -> usize {
        self.bytes.len() - self.position
    }

    fn take(&mut self, length: usize) -> Option<&'a [u8]> {
        let end = self.position.checked_add(length)?;
        let slice = self.bytes.get(self.position..end)?;
        self.position = end;
        Some(slice)
    }

    fn one(&mut self) -> Option<u8> {
        Some(self.take(1)?[0])
    }

    fn u32(&mut self) -> Option<u32> {
        Some(u32::from_le_bytes(self.take(4)?.try_into().ok()?))
    }

    fn u64(&mut self) -> Option<u64> {
        Some(u64::from_le_bytes(self.take(8)?.try_into().ok()?))
    }
}

/// A crafted payload for the seam tests.
#[cfg(test)]
#[allow(clippy::too_many_arguments)]
pub(crate) fn test_payload(
    key: &CacheKey,
    flow_tag: u8,
    tag: &[u8; 8],
    access_token: &str,
    token_type: &str,
    refresh_token: &str,
    scope: &str,
    expires_at: u64,
    last_written_at: u64,
) -> Vec<u8> {
    let mut bytes = Vec::new();
    bytes.extend_from_slice(tag);
    bytes.extend_from_slice(key.digest());
    bytes.push(flow_tag);
    for field in [access_token, token_type, refresh_token, scope] {
        bytes.extend_from_slice(&(field.len() as u32).to_le_bytes());
        bytes.extend_from_slice(field.as_bytes());
    }
    bytes.extend_from_slice(&expires_at.to_le_bytes());
    bytes.extend_from_slice(&last_written_at.to_le_bytes());
    bytes
}

/// The `expires_at` and `last_written_at` tail of a serialized payload.
#[cfg(test)]
pub(crate) fn payload_times(bytes: &[u8]) -> Option<(u64, u64)> {
    let tail = bytes.get(bytes.len().checked_sub(16)?..)?;
    Some((
        u64::from_le_bytes(tail[..8].try_into().ok()?),
        u64::from_le_bytes(tail[8..].try_into().ok()?),
    ))
}

/// An in-memory store with call counters and per-operation fault injection.
///
/// It stores the serialized payload, so the seam's serialization, validation,
/// and deletion rules are exercised without DPAPI or the file system.
#[cfg(test)]
pub(crate) struct ScriptedStore {
    files: std::sync::Mutex<std::collections::HashMap<CacheKey, Plaintext>>,
    loads: AtomicUsize,
    saves: AtomicUsize,
    deletes: AtomicUsize,
    fail_load: AtomicBool,
    fail_save: AtomicBool,
    fail_delete: AtomicBool,
}

/// One store operation, for fault injection.
#[cfg(test)]
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum StoreOperation {
    Load,
    Save,
    Delete,
}

#[cfg(test)]
impl ScriptedStore {
    pub(crate) fn new() -> Self {
        Self {
            files: std::sync::Mutex::new(std::collections::HashMap::new()),
            loads: AtomicUsize::new(0),
            saves: AtomicUsize::new(0),
            deletes: AtomicUsize::new(0),
            fail_load: AtomicBool::new(false),
            fail_save: AtomicBool::new(false),
            fail_delete: AtomicBool::new(false),
        }
    }

    /// Make one operation fail from now on.
    pub(crate) fn fail(&self, operation: StoreOperation) {
        match operation {
            StoreOperation::Load => self.fail_load.store(true, Ordering::SeqCst),
            StoreOperation::Save => self.fail_save.store(true, Ordering::SeqCst),
            StoreOperation::Delete => self.fail_delete.store(true, Ordering::SeqCst),
        }
    }

    pub(crate) fn calls(&self, operation: StoreOperation) -> usize {
        match operation {
            StoreOperation::Load => self.loads.load(Ordering::SeqCst),
            StoreOperation::Save => self.saves.load(Ordering::SeqCst),
            StoreOperation::Delete => self.deletes.load(Ordering::SeqCst),
        }
    }

    /// Place raw bytes under `key`, bypassing serialization.
    pub(crate) fn put_raw(&self, key: CacheKey, bytes: Vec<u8>) {
        self.lock().insert(key, Plaintext::new(bytes));
    }

    pub(crate) fn raw(&self, key: &CacheKey) -> Option<Vec<u8>> {
        self.lock().get(key).map(|payload| payload.bytes().to_vec())
    }

    pub(crate) fn contains(&self, key: &CacheKey) -> bool {
        self.lock().contains_key(key)
    }

    pub(crate) fn len(&self) -> usize {
        self.lock().len()
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, std::collections::HashMap<CacheKey, Plaintext>> {
        self.files.lock_recover()
    }
}

#[cfg(test)]
impl ProtectedTokenStore for ScriptedStore {
    fn load(&self, key: &CacheKey, now: u64) -> Option<CacheEntry> {
        self.loads.fetch_add(1, Ordering::SeqCst);
        if self.fail_load.load(Ordering::SeqCst) {
            return None;
        }
        let mut files = self.lock();
        let payload = files.get(key)?;
        match parse(key, payload.bytes(), now) {
            Some(entry) => Some(entry),
            None => {
                files.remove(key);
                None
            }
        }
    }

    fn save(&self, key: &CacheKey, entry: &CacheEntry, now: u64) {
        self.saves.fetch_add(1, Ordering::SeqCst);
        if self.fail_save.load(Ordering::SeqCst) {
            return;
        }
        if let Some(payload) = serialize(key, entry, now) {
            self.lock().insert(*key, payload);
        }
    }

    fn delete(&self, key: &CacheKey) {
        self.deletes.fetch_add(1, Ordering::SeqCst);
        if self.fail_delete.load(Ordering::SeqCst) {
            return;
        }
        self.lock().remove(key);
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};

    use super::*;

    const NOW: u64 = 1_800_000_000;

    /// A throwaway `FLEX_ODBC_OAUTH_CACHE_ROOT` for the real-adapter
    /// sub-cases; it is removed on drop.
    #[cfg(windows)]
    struct Root {
        dir: tempfile::TempDir,
    }

    #[cfg(windows)]
    impl Root {
        fn new() -> Self {
            let dir = tempfile::tempdir().expect("cache root");
            // SAFETY: the crate's tests run with `--test-threads=1`.
            unsafe { std::env::set_var("FLEX_ODBC_OAUTH_CACHE_ROOT", dir.path()) };
            Self { dir }
        }

        fn path(&self) -> &std::path::Path {
            self.dir.path()
        }
    }

    #[cfg(windows)]
    impl Drop for Root {
        fn drop(&mut self) {
            // SAFETY: as in `Root::new`.
            unsafe { std::env::remove_var("FLEX_ODBC_OAUTH_CACHE_ROOT") };
        }
    }

    /// The real Unix-seconds clock, so the write-time mtime prune keeps a
    /// just-written file.
    #[cfg(windows)]
    fn real_now() -> u64 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("system time")
            .as_secs()
    }

    fn key(flow: Flow) -> CacheKey {
        CacheKey::new(
            "https://issuer.example",
            "client",
            "scope",
            flow,
            None,
            None,
        )
    }

    fn entry(access: &str, refresh: Option<&str>, expires_at: u64) -> CacheEntry {
        CacheEntry {
            access_token: Secret::new(access.to_owned()),
            token_type: "Bearer".to_owned(),
            expires_at,
            refresh_token: refresh.map(|token| Secret::new(token.to_owned())),
            scope: "scope".to_owned(),
            #[cfg(test)]
            zeroize_probe: None,
        }
    }

    #[test]
    fn renamed_file_or_embedded_key_mismatch_is_deleted_and_is_a_miss() {
        let store = ScriptedStore::new();
        let source = key(Flow::AuthorizationCode);
        let other = CacheKey::new(
            "https://issuer.example",
            "other-client",
            "scope",
            Flow::AuthorizationCode,
            None,
            None,
        );
        let saved = serialize(&source, &entry("access", Some("refresh"), NOW + 3600), NOW)
            .expect("payload");
        store.put_raw(other, saved.bytes().to_vec());
        assert!(store.load(&other, NOW).is_none());
        assert!(!store.contains(&other), "a renamed file is deleted");

        // A payload whose embedded key differs from the file's key.
        let wrong = test_payload(
            &other,
            1,
            PAYLOAD_TAG,
            "access",
            "Bearer",
            "refresh",
            "scope",
            NOW + 3600,
            NOW,
        );
        store.put_raw(source, wrong);
        assert!(store.load(&source, NOW).is_none());
        assert!(
            !store.contains(&source),
            "an embedded key mismatch is deleted"
        );
    }

    #[test]
    fn embedded_flow_mismatch_and_wrong_version_are_misses_and_deleted() {
        let store = ScriptedStore::new();
        let auth_code = key(Flow::AuthorizationCode);
        let device = key(Flow::DeviceCode);

        store.put_raw(
            auth_code,
            test_payload(
                &auth_code,
                2,
                PAYLOAD_TAG,
                "access",
                "Bearer",
                "refresh",
                "scope",
                NOW + 3600,
                NOW,
            ),
        );
        assert!(store.load(&auth_code, NOW).is_none());
        assert!(!store.contains(&auth_code), "a flow mismatch is deleted");

        store.put_raw(
            device,
            test_payload(
                &device,
                2,
                b"FXOTOK02",
                "access",
                "Bearer",
                "refresh",
                "scope",
                NOW + 3600,
                NOW,
            ),
        );
        assert!(store.load(&device, NOW).is_none());
        assert!(!store.contains(&device), "a wrong version is deleted");
    }

    #[test]
    fn non_bearer_token_type_is_a_miss_and_is_deleted() {
        let store = ScriptedStore::new();
        let key = key(Flow::AuthorizationCode);
        store.put_raw(
            key,
            test_payload(
                &key,
                1,
                PAYLOAD_TAG,
                "access",
                "MAC",
                "refresh",
                "scope",
                NOW + 3600,
                NOW,
            ),
        );
        assert!(store.load(&key, NOW).is_none());
        assert!(!store.contains(&key), "a non-Bearer token type is deleted");
    }

    #[test]
    fn corrupt_foreign_and_truncated_payloads_are_deleted_and_are_misses() {
        let store = ScriptedStore::new();
        let key = key(Flow::AuthorizationCode);

        store.put_raw(key, vec![0xA5; 64]);
        assert!(store.load(&key, NOW).is_none());
        assert!(!store.contains(&key), "random bytes are deleted");

        let mut truncated = test_payload(
            &key,
            1,
            PAYLOAD_TAG,
            "access",
            "Bearer",
            "refresh",
            "scope",
            NOW + 3600,
            NOW,
        );
        truncated.truncate(truncated.len() - 9);
        store.put_raw(key, truncated);
        assert!(store.load(&key, NOW).is_none());
        assert!(!store.contains(&key), "a truncated payload is deleted");

        // No trailing bytes are permitted.
        let mut trailing = test_payload(
            &key,
            1,
            PAYLOAD_TAG,
            "access",
            "Bearer",
            "refresh",
            "scope",
            NOW + 3600,
            NOW,
        );
        trailing.push(0);
        store.put_raw(key, trailing);
        assert!(store.load(&key, NOW).is_none());
        assert!(!store.contains(&key), "a trailing byte is deleted");

        // Foreign ciphertext protected under a different entropy is a miss
        // and the real adapter deletes the file.
        #[cfg(windows)]
        {
            use crate::platform::token_store::{
                DpapiTokenStore, entry_path_for_test, protect_for_test,
            };

            let root = Root::new();
            let adapter = DpapiTokenStore::new();
            let now = real_now();
            let payload = test_payload(
                &key,
                1,
                PAYLOAD_TAG,
                "access",
                "Bearer",
                "refresh",
                "scope",
                now + 3600,
                now,
            );
            let foreign =
                protect_for_test(&payload, b"different application entropy").expect("ciphertext");
            let path = entry_path_for_test(root.path(), &key);
            std::fs::write(&path, foreign).expect("write foreign ciphertext");
            assert!(
                adapter.load(&key, now).is_none(),
                "foreign entropy is a miss"
            );
            assert!(!path.exists(), "foreign ciphertext is deleted on load");
        }
    }

    #[test]
    fn entry_at_30_days_is_deleted_on_load() {
        let store = ScriptedStore::new();
        let key = key(Flow::AuthorizationCode);
        store.put_raw(
            key,
            test_payload(
                &key,
                1,
                PAYLOAD_TAG,
                "access",
                "Bearer",
                "refresh",
                "scope",
                NOW + 3600,
                NOW,
            ),
        );

        // One second before the cap still loads.
        assert!(
            store.load(&key, NOW + MAX_AGE_SECONDS - 1).is_some(),
            "an entry one second inside the cap loads"
        );

        // Exactly at the cap deletes it.
        let fresh = ScriptedStore::new();
        fresh.put_raw(
            key,
            test_payload(
                &key,
                1,
                PAYLOAD_TAG,
                "access",
                "Bearer",
                "refresh",
                "scope",
                NOW + 3600,
                NOW,
            ),
        );
        assert!(
            fresh.load(&key, NOW + MAX_AGE_SECONDS).is_none(),
            "an entry exactly at the 30-day cap is a miss"
        );
        assert!(!fresh.contains(&key), "a stale entry is deleted");
    }

    #[test]
    fn last_written_at_resets_on_every_successful_write() {
        let store = Arc::new(ScriptedStore::new());
        let cache = crate::oauth::cache::TokenCache::with_store(store.clone());
        let key = key(Flow::AuthorizationCode);
        let token =
            |access: &'static str, refresh: &'static str| crate::oauth::token::AccessToken {
                access_token: Secret::new(access.to_owned()),
                token_type: "Bearer".to_owned(),
                expires_in: Some(10),
                expiry_mode: crate::oauth::config::ExpiryMode::RelativeSeconds,
                refresh_token: Some(Secret::new(refresh.to_owned())),
                scope: None,
            };

        cache
            .acquire(
                &|| false,
                &key,
                1000,
                false,
                || Ok(token("first", "refresh-1")),
                |_| panic!("no refresh token"),
            )
            .expect("acquisition");
        let (_, written) = payload_times(&store.raw(&key).expect("payload")).expect("times");
        assert_eq!(written, 1000, "the acquisition stamps the caller's now");

        cache
            .acquire(
                &|| false,
                &key,
                20_000,
                false,
                || panic!("the refresh token drives the refresh"),
                |_| Ok(token("second", "refresh-2")),
            )
            .expect("refresh");
        let (_, written) = payload_times(&store.raw(&key).expect("payload")).expect("times");
        assert_eq!(written, 20_000, "the rotation stamps the refresh's now");

        // A load inside the cap from the last write still succeeds.
        let restarted = crate::oauth::cache::TokenCache::with_store(store);
        let entry = restarted
            .acquire(
                &|| false,
                &key,
                20_000 + MAX_AGE_SECONDS - 1,
                false,
                || panic!("the persisted refresh token drives the refresh"),
                |_| Ok(token("third", "refresh-3")),
            )
            .expect("refresh after a restart");
        assert_eq!(entry.access_token.expose(), "third");
    }

    #[test]
    fn loaded_and_rejected_plaintext_is_zeroized() {
        let key = key(Flow::AuthorizationCode);
        let entry = entry("SENTINEL-access", Some("SENTINEL-refresh"), NOW + 3600);
        let serialized = serialize(&key, &entry, NOW).expect("payload");

        // The serialized plaintext buffer is cleared in place.
        let probe = Arc::new(AtomicBool::new(false));
        let mut buffer = Plaintext::new(serialized.bytes().to_vec());
        buffer.zeroize_probe = Some(Arc::clone(&probe));
        assert!(
            buffer
                .bytes()
                .windows(b"SENTINEL-access".len())
                .any(|window| window == b"SENTINEL-access"),
            "the plaintext carries the token before it is cleared"
        );
        buffer.zeroize_now();
        assert!(
            buffer.bytes().iter().all(|byte| *byte == 0),
            "the serialized plaintext buffer is zeroized"
        );
        drop(buffer);
        assert!(probe.load(Ordering::SeqCst), "the drop probe fired");

        // A loaded payload parses, and the buffer is cleared after use.
        let loaded_probe = Arc::new(AtomicBool::new(false));
        let mut loaded = Plaintext::new(serialized.bytes().to_vec());
        loaded.zeroize_probe = Some(Arc::clone(&loaded_probe));
        let parsed = parse(&key, loaded.bytes(), NOW).expect("the payload loads");
        assert_eq!(parsed.access_token.expose(), "SENTINEL-access");
        drop(parsed);
        drop(loaded);
        assert!(loaded_probe.load(Ordering::SeqCst));

        // A validation-rejected payload buffer is cleared too.
        let rejected_probe = Arc::new(AtomicBool::new(false));
        let mut rejected = Plaintext::new(serialized.bytes().to_vec());
        rejected.zeroize_probe = Some(Arc::clone(&rejected_probe));
        rejected.bytes_mut()[0] = b'X';
        assert!(parse(&key, rejected.bytes(), NOW).is_none());
        rejected.zeroize_now();
        assert!(rejected.bytes().iter().all(|byte| *byte == 0));
        drop(rejected);
        assert!(rejected_probe.load(Ordering::SeqCst));

        // The real adapter clears the `CryptUnprotectData` output buffer
        // before `LocalFree`.
        #[cfg(windows)]
        {
            use crate::platform::token_store::{DpapiTokenStore, unprotect_probe};

            let _root = Root::new();
            let adapter = DpapiTokenStore::new();
            let now = real_now();
            let persisted = self::entry("SENTINEL-access", Some("SENTINEL-refresh"), now + 3600);
            adapter.save(&key, &persisted, now);
            let probe = unprotect_probe::install();
            let loaded = adapter.load(&key, now).expect("the entry loads");
            assert_eq!(loaded.access_token.expose(), "SENTINEL-access");
            assert!(
                probe.load(Ordering::SeqCst),
                "the CryptUnprotectData output buffer is cleared before LocalFree"
            );
            let _ = unprotect_probe::take();
        }
    }

    #[test]
    fn save_and_load_round_trips_a_persistable_entry() {
        let store = ScriptedStore::new();
        let key = key(Flow::AuthorizationCode);
        let entry = CacheEntry {
            access_token: Secret::new("access-token".to_owned()),
            token_type: "Bearer".to_owned(),
            expires_at: NOW + 3600,
            refresh_token: Some(Secret::new("refresh-token".to_owned())),
            scope: "scope".to_owned(),
            #[cfg(test)]
            zeroize_probe: None,
        };
        store.save(&key, &entry, NOW);
        assert_eq!(store.len(), 1);
        let loaded = store.load(&key, NOW).expect("the entry loads");
        assert_eq!(loaded.access_token.expose(), "access-token");
        assert_eq!(loaded.token_type, "Bearer");
        assert_eq!(loaded.expires_at, NOW + 3600);
        assert_eq!(
            loaded.refresh_token.as_ref().expect("refresh").expose(),
            "refresh-token"
        );
        assert_eq!(loaded.scope, "scope");
        assert_eq!(key.flow(), Flow::AuthorizationCode);
    }
}
