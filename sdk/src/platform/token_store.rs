//! The protected OAuth2 token cache: a per-user DPAPI file store under
//! `%LOCALAPPDATA%\flex-odbc\oauth2-token-cache\` (ADR 0009 decision 6).

use std::ffi::OsStr;
use std::io::Write;
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use windows_sys::Win32::Foundation::LocalFree;
use windows_sys::Win32::Security::Cryptography::{
    CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData,
};
use windows_sys::Win32::Storage::FileSystem::{
    MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH, MoveFileExW,
};

use crate::token_cache::{
    self, CacheEntry, CacheKey, MAX_AGE_SECONDS, MAX_ENTRIES, MAX_ENTRY_BYTES, Plaintext,
    ProtectedTokenStore,
};

/// The test/deployment override for the cache directory. A non-empty value
/// replaces the `%LOCALAPPDATA%` root; empty or unset is production.
const CACHE_ROOT_ENV: &str = "FLEX_ODBC_OAUTH_CACHE_ROOT";

/// The fixed application entropy, used in both DPAPI phases.
const ENTROPY: &[u8] = b"flex-odbc oauth2 token cache v1";

/// The production protected store.
pub(crate) struct DpapiTokenStore {
    /// A test-only probe: set immediately before the entry file is read, so
    /// a test can prove an oversized entry is rejected without being read.
    #[cfg(test)]
    read_probe: Option<std::sync::Arc<std::sync::atomic::AtomicBool>>,
}

impl DpapiTokenStore {
    pub(crate) fn new() -> Self {
        Self {
            #[cfg(test)]
            read_probe: None,
        }
    }

    #[cfg(test)]
    pub(crate) fn set_read_probe(&mut self, probe: std::sync::Arc<std::sync::atomic::AtomicBool>) {
        self.read_probe = Some(probe);
    }
}

impl ProtectedTokenStore for DpapiTokenStore {
    fn load(&self, key: &CacheKey, now: u64) -> Option<CacheEntry> {
        let root = cache_root()?;
        let path = entry_path(&root, key);
        let len = std::fs::metadata(&path).ok()?.len();
        if len > MAX_ENTRY_BYTES {
            drop(std::fs::remove_file(&path));
            return None;
        }
        #[cfg(test)]
        if let Some(probe) = self.read_probe.as_ref() {
            probe.store(true, Ordering::SeqCst);
        }
        let protected = std::fs::read(&path).ok()?;
        let plaintext = match unprotect(&protected) {
            Some(plaintext) => plaintext,
            None => {
                drop(std::fs::remove_file(&path));
                return None;
            }
        };
        match token_cache::parse(key, plaintext.bytes(), now) {
            Some(entry) => Some(entry),
            None => {
                drop(std::fs::remove_file(&path));
                None
            }
        }
    }

    fn save(&self, key: &CacheKey, entry: &CacheEntry, now: u64) {
        let Some(root) = cache_root() else {
            return;
        };
        if std::fs::create_dir_all(&root).is_err() {
            return;
        }
        let Some(payload) = token_cache::serialize(key, entry, now) else {
            return;
        };
        let Some(protected) = protect(payload.bytes()) else {
            return;
        };
        drop(payload);
        let name = entry_name(key);
        if replace(&root, &name, &protected).is_err() {
            return;
        }
        prune(&root, now);
    }

    fn delete(&self, key: &CacheKey) {
        let Some(root) = cache_root() else {
            return;
        };
        drop(std::fs::remove_file(entry_path(&root, key)));
    }
}

/// The resolved cache directory: a non-empty override wins, otherwise
/// `%LOCALAPPDATA%\flex-odbc\oauth2-token-cache\`.
fn cache_root() -> Option<PathBuf> {
    if let Some(value) = std::env::var_os(CACHE_ROOT_ENV) {
        let path = PathBuf::from(value);
        if !path.as_os_str().is_empty() {
            return Some(path);
        }
    }
    let local = std::env::var_os("LOCALAPPDATA")?;
    let local = PathBuf::from(local);
    if local.as_os_str().is_empty() {
        return None;
    }
    Some(local.join("flex-odbc").join("oauth2-token-cache"))
}

fn entry_name(key: &CacheKey) -> String {
    format!("{}.bin", hex(key.digest()))
}

fn entry_path(root: &Path, key: &CacheKey) -> PathBuf {
    root.join(entry_name(key))
}

/// Lowercase hex, the frozen file-name form.
fn hex(bytes: &[u8]) -> String {
    let mut text = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        text.push_str(&format!("{byte:02x}"));
    }
    text
}

fn wide(path: &Path) -> Vec<u16> {
    OsStr::new(path)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

fn blob(bytes: &[u8]) -> CRYPT_INTEGER_BLOB {
    CRYPT_INTEGER_BLOB {
        cbData: bytes.len() as u32,
        pbData: bytes.as_ptr() as *mut u8,
    }
}

fn entropy() -> CRYPT_INTEGER_BLOB {
    CRYPT_INTEGER_BLOB {
        cbData: ENTROPY.len() as u32,
        pbData: ENTROPY.as_ptr() as *mut u8,
    }
}

/// `CryptProtectData` with user scope, the fixed entropy, and no UI.
fn protect(plaintext: &[u8]) -> Option<Vec<u8>> {
    protect_with(plaintext, ENTROPY)
}

fn protect_with(plaintext: &[u8], entropy_bytes: &[u8]) -> Option<Vec<u8>> {
    let input = blob(plaintext);
    let entropy = blob(entropy_bytes);
    let mut output = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: std::ptr::null_mut(),
    };
    // SAFETY: `input` and `entropy` borrow live buffers for the call; the
    // description, reserved pointer, and prompt structure are null, which
    // the API permits; `output` is writable.
    let protected = unsafe {
        CryptProtectData(
            &input,
            std::ptr::null(),
            &entropy,
            std::ptr::null(),
            std::ptr::null(),
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut output,
        )
    };
    if protected == 0 {
        return None;
    }
    // SAFETY: on success `output.pbData` holds `output.cbData` bytes.
    let bytes =
        unsafe { std::slice::from_raw_parts(output.pbData, output.cbData as usize) }.to_vec();
    // SAFETY: `output.pbData` came from CryptProtectData and is freed once.
    unsafe {
        LocalFree(output.pbData.cast());
    }
    Some(bytes)
}

/// Protect with an arbitrary entropy, for the foreign-ciphertext test.
#[cfg(test)]
pub(crate) fn protect_for_test(plaintext: &[u8], entropy: &[u8]) -> Option<Vec<u8>> {
    protect_with(plaintext, entropy)
}

/// The on-disk path for `key` under `root`, for the adapter tests.
#[cfg(test)]
pub(crate) fn entry_path_for_test(root: &Path, key: &CacheKey) -> PathBuf {
    entry_path(root, key)
}

/// A test-only probe: set when the `CryptUnprotectData` output buffer is
/// observed all-zero before `LocalFree`.
#[cfg(test)]
pub(crate) mod unprotect_probe {
    use std::sync::atomic::AtomicBool;
    use std::sync::{Arc, Mutex};

    use crate::sync::MutexExt;

    static PROBE: Mutex<Option<Arc<AtomicBool>>> = Mutex::new(None);

    /// Install a probe and return the handle the caller asserts.
    pub(crate) fn install() -> Arc<AtomicBool> {
        let probe = Arc::new(AtomicBool::new(false));
        *PROBE.lock_recover() = Some(Arc::clone(&probe));
        probe
    }

    /// Remove and return the installed probe, if any.
    pub(crate) fn take() -> Option<Arc<AtomicBool>> {
        PROBE.lock_recover().take()
    }

    pub(super) fn active() -> Option<Arc<AtomicBool>> {
        PROBE.lock_recover().clone()
    }
}

/// `CryptUnprotectData` with the same entropy. The output buffer is copied
/// into a [`Plaintext`] and cleared before `LocalFree`.
fn unprotect(protected: &[u8]) -> Option<Plaintext> {
    let input = blob(protected);
    let entropy = entropy();
    let mut output = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: std::ptr::null_mut(),
    };
    let mut description: *mut u16 = std::ptr::null_mut();
    // SAFETY: `input` and `entropy` borrow live buffers for the call; the
    // reserved pointer and prompt structure are null; `description` and
    // `output` are writable.
    let unprotected = unsafe {
        CryptUnprotectData(
            &input,
            &mut description,
            &entropy,
            std::ptr::null(),
            std::ptr::null(),
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut output,
        )
    };
    if unprotected == 0 {
        return None;
    }
    // SAFETY: on success `output.pbData` holds `output.cbData` bytes.
    let plaintext = Plaintext::new(
        unsafe { std::slice::from_raw_parts(output.pbData, output.cbData as usize) }.to_vec(),
    );
    #[cfg(test)]
    let probe = unprotect_probe::active();
    // SAFETY: the buffer came from CryptUnprotectData and is non-null when
    // the call succeeded; it is cleared before being freed.
    unsafe {
        std::ptr::write_bytes(output.pbData, 0, output.cbData as usize);
        #[cfg(test)]
        if let Some(probe) = probe {
            let cleared = std::slice::from_raw_parts(output.pbData, output.cbData as usize)
                .iter()
                .all(|byte| *byte == 0);
            probe.store(cleared, Ordering::SeqCst);
        }
        LocalFree(output.pbData.cast());
        if !description.is_null() {
            LocalFree(description.cast());
        }
    }
    Some(plaintext)
}

/// Write through a unique temporary file in `root`, flushed, then replace
/// the destination with `MoveFileExW`.
fn replace(root: &Path, name: &str, bytes: &[u8]) -> std::io::Result<()> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let sequence = NEXT.fetch_add(1, Ordering::Relaxed);
    let temporary = root.join(format!("{name}.{}.{sequence}.tmp", std::process::id()));
    let mut file = std::fs::File::create(&temporary)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    drop(file);

    let from = wide(&temporary);
    let to = wide(&root.join(name));
    // SAFETY: both paths are NUL-terminated UTF-16 buffers that outlive the
    // call; the flags replace an existing destination and force the move
    // to disk.
    let moved = unsafe {
        MoveFileExW(
            from.as_ptr(),
            to.as_ptr(),
            MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
        )
    };
    if moved == 0 {
        drop(std::fs::remove_file(&temporary));
        return Err(std::io::Error::last_os_error());
    }
    Ok(())
}

/// Delete files at or past the 30-day cap by last-write time, then the
/// oldest files until at most [`MAX_ENTRIES`] remain. The scan never
/// decrypts a file.
fn prune(root: &Path, now: u64) {
    let Ok(entries) = std::fs::read_dir(root) else {
        return;
    };
    let mut remaining: Vec<(PathBuf, u64)> = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(OsStr::to_str) != Some("bin") {
            continue;
        }
        let Some(modified) = entry
            .metadata()
            .ok()
            .and_then(|metadata| metadata.modified().ok())
        else {
            continue;
        };
        let Some(modified) = modified
            .duration_since(std::time::UNIX_EPOCH)
            .ok()
            .map(|duration| duration.as_secs())
        else {
            continue;
        };
        if now.saturating_sub(modified) >= MAX_AGE_SECONDS {
            drop(std::fs::remove_file(&path));
        } else {
            remaining.push((path, modified));
        }
    }
    if remaining.len() > MAX_ENTRIES {
        remaining.sort_by_key(|(_, modified)| *modified);
        for (path, _) in remaining.iter().take(remaining.len() - MAX_ENTRIES) {
            drop(std::fs::remove_file(path));
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::time::{Duration, SystemTime, UNIX_EPOCH};

    use super::*;
    use crate::oauth::cache::TokenCache;
    use crate::oauth::config::Flow;
    use crate::oauth::token::AccessToken;
    use crate::secret::Secret;

    struct Root {
        dir: tempfile::TempDir,
        prior_cache_root: Option<std::ffi::OsString>,
    }

    impl Root {
        fn new() -> Self {
            let dir = tempfile::tempdir().expect("cache root");
            let prior_cache_root = std::env::var_os(CACHE_ROOT_ENV);
            // SAFETY: the crate's tests run with `--test-threads=1`.
            unsafe { std::env::set_var(CACHE_ROOT_ENV, dir.path()) };
            Self {
                dir,
                prior_cache_root,
            }
        }

        fn path(&self) -> &Path {
            self.dir.path()
        }

        fn files(&self) -> Vec<PathBuf> {
            std::fs::read_dir(self.path())
                .expect("cache directory")
                .flatten()
                .map(|entry| entry.path())
                .filter(|path| path.extension().and_then(OsStr::to_str) == Some("bin"))
                .collect()
        }
    }

    impl Drop for Root {
        fn drop(&mut self) {
            // SAFETY: as in `Root::new`.
            unsafe {
                match self.prior_cache_root.take() {
                    Some(value) => std::env::set_var(CACHE_ROOT_ENV, value),
                    None => std::env::remove_var(CACHE_ROOT_ENV),
                }
            }
        }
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

    fn entry(access: &str, refresh: &str, expires_at: u64) -> CacheEntry {
        CacheEntry {
            access_token: Secret::new(access.to_owned()),
            token_type: "Bearer".to_owned(),
            expires_at,
            refresh_token: Some(Secret::new(refresh.to_owned())),
            scope: "scope".to_owned(),
            #[cfg(test)]
            zeroize_probe: None,
        }
    }

    fn token(access: &str, refresh: &str) -> AccessToken {
        AccessToken {
            access_token: Secret::new(access.to_owned()),
            token_type: "Bearer".to_owned(),
            expires_in: Some(3600),
            expiry_mode: crate::oauth::config::ExpiryMode::RelativeSeconds,
            refresh_token: Some(Secret::new(refresh.to_owned())),
            scope: None,
        }
    }

    fn now() -> u64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system time")
            .as_secs()
    }

    fn set_modified(path: &Path, ago_seconds: u64) {
        let modified = SystemTime::now() - Duration::from_secs(ago_seconds);
        let file = std::fs::File::options()
            .write(true)
            .open(path)
            .expect("open for mtime");
        file.set_times(std::fs::FileTimes::new().set_modified(modified))
            .expect("set mtime");
    }

    #[test]
    fn cache_root_override_takes_precedence_and_empty_is_unset() {
        struct Restore(Option<std::ffi::OsString>);

        impl Drop for Restore {
            fn drop(&mut self) {
                // SAFETY: the crate's tests run with `--test-threads=1`.
                unsafe {
                    match self.0.take() {
                        Some(value) => std::env::set_var(CACHE_ROOT_ENV, value),
                        None => std::env::remove_var(CACHE_ROOT_ENV),
                    }
                }
            }
        }

        let _restore = Restore(std::env::var_os(CACHE_ROOT_ENV));
        let override_root = PathBuf::from(r"C:\throwaway\oauth2-cache");
        // SAFETY: as above.
        unsafe { std::env::set_var(CACHE_ROOT_ENV, &override_root) };
        assert_eq!(cache_root(), Some(override_root));

        // SAFETY: as above.
        unsafe { std::env::set_var(CACHE_ROOT_ENV, "") };
        let expected = std::env::var_os("LOCALAPPDATA").map(|local| {
            PathBuf::from(local)
                .join("flex-odbc")
                .join("oauth2-token-cache")
        });
        assert_eq!(cache_root(), expected);
    }

    #[test]
    fn save_and_load_round_trips_a_persistable_entry() {
        let root = Root::new();
        let store = DpapiTokenStore::new();
        let key = key(Flow::AuthorizationCode);
        let entry = entry("access-token", "refresh-token", 1_000);
        store.save(&key, &entry, 900);

        let expected_name = format!("{}.bin", hex(key.digest()));
        assert_eq!(store_paths(&root), vec![expected_name]);

        let loaded = store.load(&key, 950).expect("the entry loads");
        assert_eq!(loaded.access_token.expose(), "access-token");
        assert_eq!(loaded.token_type, "Bearer");
        assert_eq!(loaded.expires_at, 1_000);
        assert_eq!(
            loaded.refresh_token.as_ref().expect("refresh").expose(),
            "refresh-token"
        );
        assert_eq!(loaded.scope, "scope");
    }

    fn store_paths(root: &Root) -> Vec<String> {
        let mut names: Vec<String> = root
            .files()
            .into_iter()
            .filter_map(|path| path.file_name().and_then(OsStr::to_str).map(str::to_owned))
            .collect();
        names.sort();
        names
    }

    #[test]
    fn authorization_code_and_device_code_entries_with_refresh_and_expiry_are_persisted() {
        let root = Root::new();
        let store = DpapiTokenStore::new();
        let auth_code = key(Flow::AuthorizationCode);
        let device = key(Flow::DeviceCode);

        store.save(
            &auth_code,
            &entry("code-access", "code-refresh", 1_000),
            900,
        );
        store.save(
            &device,
            &entry("device-access", "device-refresh", 1_000),
            900,
        );

        let mut expected = vec![
            format!("{}.bin", hex(auth_code.digest())),
            format!("{}.bin", hex(device.digest())),
        ];
        expected.sort();
        assert_eq!(store_paths(&root), expected);
        assert_eq!(
            store
                .load(&auth_code, 950)
                .expect("code entry")
                .access_token
                .expose(),
            "code-access"
        );
        assert_eq!(
            store
                .load(&device, 950)
                .expect("device entry")
                .access_token
                .expose(),
            "device-access"
        );
    }

    #[test]
    fn connect_succeeds_when_the_cache_root_is_unusable() {
        let directory = tempfile::tempdir().expect("directory");
        let file = directory.path().join("not-a-directory");
        std::fs::write(&file, b"a regular file").expect("write file");
        let prior_cache_root = std::env::var_os(CACHE_ROOT_ENV);
        struct Restore(Option<std::ffi::OsString>);
        impl Drop for Restore {
            fn drop(&mut self) {
                // SAFETY: as above.
                unsafe {
                    match self.0.take() {
                        Some(value) => std::env::set_var(CACHE_ROOT_ENV, value),
                        None => std::env::remove_var(CACHE_ROOT_ENV),
                    }
                }
            }
        }
        let _restore = Restore(prior_cache_root);
        // SAFETY: the crate's tests run with `--test-threads=1`.
        unsafe { std::env::set_var(CACHE_ROOT_ENV, &file) };

        let cache = TokenCache::with_store(Arc::new(DpapiTokenStore::new()));
        let key = key(Flow::AuthorizationCode);
        let entry = cache
            .acquire(
                &|| false,
                &key,
                now(),
                false,
                || Ok(token("acquired", "refresh")),
                |_| panic!("a fresh acquisition must not refresh"),
            )
            .expect("the connect still succeeds");
        assert_eq!(entry.access_token.expose(), "acquired");
    }

    #[test]
    fn write_prunes_entries_past_30_days_and_the_oldest_beyond_64() {
        let root = Root::new();
        let store = DpapiTokenStore::new();
        let stamp = now();

        // 64 young files (one minute apart, the first index oldest) plus
        // one beyond the 30-day cap.
        let stale = root.path().join(format!("{:064x}.bin", 0));
        std::fs::write(&stale, b"stale").expect("stale file");
        set_modified(&stale, 40 * 86_400);
        let mut young = Vec::new();
        for index in 1..=64_u64 {
            let path = root.path().join(format!("{index:064x}.bin"));
            std::fs::write(&path, b"young").expect("young file");
            set_modified(&path, (65 - index) * 60);
            young.push(path);
        }
        assert_eq!(root.files().len(), 65);

        let key = key(Flow::AuthorizationCode);
        store.save(&key, &entry("access", "refresh", stamp + 3600), stamp);
        assert_eq!(
            root.files().len(),
            64,
            "the write ran and the prune bounded the directory"
        );

        let files = root.files();
        assert_eq!(files.len(), 64, "the directory is bounded at 64 entries");
        assert!(!stale.exists(), "a past-30-day entry is pruned");
        assert!(
            !young[0].exists(),
            "the oldest remaining entry is pruned beyond 64"
        );
        assert!(young[63].exists(), "the newest entries survive");
        assert!(
            files
                .iter()
                .any(|path| path.file_name().and_then(OsStr::to_str)
                    == Some(&*format!("{}.bin", hex(key.digest())))),
            "the just-written file is kept"
        );
    }

    #[test]
    fn sentinel_token_is_absent_from_debug_diagnostics_and_file_bytes() {
        let root = Root::new();
        let store = DpapiTokenStore::new();
        let key = key(Flow::AuthorizationCode);
        let sentinel_access = "SENTINEL-access-5b1f";
        let sentinel_refresh = "SENTINEL-refresh-5b1f";
        let entry = entry(sentinel_access, sentinel_refresh, 1_000);
        store.save(&key, &entry, 900);

        let bytes = std::fs::read(root.path().join(format!("{}.bin", hex(key.digest()))))
            .expect("protected file");
        for sentinel in [sentinel_access, sentinel_refresh] {
            assert!(
                !contains(&bytes, sentinel.as_bytes()),
                "the ciphertext must not contain {sentinel}"
            );
            assert!(!format!("{entry:?}").contains(sentinel));
            assert!(!format!("{key:?}").contains(sentinel));
        }

        // `DriverConfig` holds only the registry transport values, not
        // OAuth2 tokens; the config type that carries literal tokens from
        // the connection string redacts them in `Debug`.
        let connection = crate::setup_engine::dsn::ConnectionString::parse(&format!(
            "OAuth2AccessToken={sentinel_access};OAuth2RefreshToken={sentinel_refresh}"
        ))
        .expect("connection string");
        let config = crate::oauth::config::OAuth2Config::from_provider(
            &flex_odbc_proto::OAuth2Provider::default(),
            &connection,
        )
        .expect("OAuth2 config");
        let debug = format!("{config:?}");
        for sentinel in [sentinel_access, sentinel_refresh] {
            assert!(
                !debug.contains(sentinel),
                "OAuth2Config Debug carries {sentinel}"
            );
        }
    }

    fn contains(haystack: &[u8], needle: &[u8]) -> bool {
        haystack
            .windows(needle.len())
            .any(|window| window == needle)
    }

    #[test]
    fn dpapi_adapter_round_trips_under_a_throwaway_root() {
        let root = Root::new();
        let store = DpapiTokenStore::new();
        let key = key(Flow::AuthorizationCode);
        let path = root.path().join(format!("{}.bin", hex(key.digest())));

        store.save(
            &key,
            &entry("SENTINEL-access", "SENTINEL-refresh", 1_000),
            900,
        );
        let bytes = std::fs::read(&path).expect("protected file");
        assert!(!contains(&bytes, b"SENTINEL-access"));
        let loaded = store.load(&key, 950).expect("the entry loads");
        assert_eq!(loaded.access_token.expose(), "SENTINEL-access");

        store.delete(&key);
        assert!(!path.exists(), "delete removes the file");

        // Random bytes (foreign ciphertext) are a miss and are deleted.
        std::fs::write(&path, [0xA5u8; 128]).expect("foreign bytes");
        assert!(store.load(&key, 950).is_none());
        assert!(!path.exists(), "an undecryptable file is deleted");

        // A truncated ciphertext is likewise a miss and is deleted.
        store.save(&key, &entry("access", "refresh", 1_000), 900);
        let bytes = std::fs::read(&path).expect("protected file");
        std::fs::write(&path, &bytes[..bytes.len() / 2]).expect("truncated file");
        assert!(store.load(&key, 950).is_none());
        assert!(!path.exists(), "a truncated file is deleted");
    }

    #[test]
    fn oversized_entry_is_rejected_without_being_read() {
        use std::sync::atomic::{AtomicBool, Ordering};

        let root = Root::new();
        let key = key(Flow::AuthorizationCode);
        let path = root.path().join(format!("{}.bin", hex(key.digest())));
        std::fs::write(
            &path,
            vec![0u8; crate::oauth::protected_store::MAX_ENTRY_BYTES as usize + 1],
        )
        .expect("oversized entry");

        let mut store = DpapiTokenStore::new();
        let probe = Arc::new(AtomicBool::new(false));
        store.set_read_probe(Arc::clone(&probe));

        assert!(
            store.load(&key, now()).is_none(),
            "an oversized entry is a miss"
        );
        assert!(!path.exists(), "an oversized entry is deleted");
        assert!(
            !probe.load(Ordering::SeqCst),
            "an oversized entry must be rejected before std::fs::read brings it resident"
        );
    }

    #[test]
    fn entry_at_the_byte_cap_is_not_rejected_by_the_size_gate() {
        use std::sync::atomic::{AtomicBool, Ordering};

        let root = Root::new();
        let key = key(Flow::AuthorizationCode);
        let path = root.path().join(format!("{}.bin", hex(key.digest())));
        std::fs::write(
            &path,
            vec![0xA5u8; crate::oauth::protected_store::MAX_ENTRY_BYTES as usize],
        )
        .expect("cap-sized entry");

        let mut store = DpapiTokenStore::new();
        let probe = Arc::new(AtomicBool::new(false));
        store.set_read_probe(Arc::clone(&probe));

        assert!(
            store.load(&key, now()).is_none(),
            "a corrupt entry is a miss"
        );
        assert!(!path.exists(), "a corrupt entry is deleted");
        assert!(
            probe.load(Ordering::SeqCst),
            "an entry exactly at the cap must reach the read/decrypt path"
        );
    }
}
