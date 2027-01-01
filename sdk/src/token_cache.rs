//! Neutral token-cache types and payload format shared by `oauth` and
//! `platform` (ADR 0009 decision 6).
//!
//! Both the OAuth2 engine and the DPAPI file store depend on this module, so
//! it holds no reference to either owning host module.

#[cfg(test)]
use std::sync::Arc;
#[cfg(test)]
use std::sync::atomic::{AtomicBool, Ordering};

use sha2::{Digest, Sha256};
use zeroize::Zeroize;

use crate::secret::Secret;

/// The grant the engine runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Flow {
    AuthorizationCode,
    ClientCredentials,
    DeviceCode,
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

/// The payload version tag.
pub(crate) const PAYLOAD_TAG: &[u8; 8] = b"FXOTOK01";

/// The fixed directory bound (ADR 0009 decision 6).
pub(crate) const MAX_ENTRIES: usize = 64;

/// The fixed age cap: 30 days in seconds (ADR 0009 decision 6).
pub(crate) const MAX_AGE_SECONDS: u64 = 30 * 86_400;

/// The per-entry byte cap for a protected entry file. A real DPAPI entry is a
/// few hundred bytes; an entry file larger than this is corrupt or hostile and
/// is deleted unread instead of being brought fully resident (MEM005).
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
