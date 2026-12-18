//! Platform helpers.
//!
//! Windows specifics are isolated here so a Unix implementation can replace
//! them later without touching the ODBC layer.

use std::path::{Path, PathBuf};

use crate::error::PlatformError;

/// Blocking WinHTTP requests used by the OAuth2 HTTP client.
#[cfg(windows)]
pub(crate) mod winhttp;

/// The launch-path access-control check.
#[cfg(windows)]
pub(crate) mod security;

/// The protected OAuth2 token cache: a per-user DPAPI file store under
/// `%LOCALAPPDATA%\flex-odbc\oauth2-token-cache\` (ADR 0009 decision 6).
///
/// One file per partition key named `<lowercase hex of the 32-byte key>.bin`.
/// `CryptProtectData`/`CryptUnprotectData` use user scope, a fixed
/// non-empty application entropy blob for both phases, and
/// `CRYPTPROTECT_UI_FORBIDDEN`. Every failure is a miss or a no-op, never an
/// error or a panic: persistence must not fail a connect.
#[cfg(windows)]
pub(crate) mod token_store {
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

    use crate::oauth::cache::{CacheEntry, CacheKey};
    use crate::oauth::protected_store::{
        self, MAX_AGE_SECONDS, MAX_ENTRIES, MAX_ENTRY_BYTES, Plaintext, ProtectedTokenStore,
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
        pub(crate) fn set_read_probe(
            &mut self,
            probe: std::sync::Arc<std::sync::atomic::AtomicBool>,
        ) {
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
            match protected_store::parse(key, plaintext.bytes(), now) {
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
            let Some(payload) = protected_store::serialize(key, entry, now) else {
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

        static PROBE: Mutex<Option<Arc<AtomicBool>>> = Mutex::new(None);

        /// Install a probe and return the handle the caller asserts.
        pub(crate) fn install() -> Arc<AtomicBool> {
            let probe = Arc::new(AtomicBool::new(false));
            *PROBE
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(Arc::clone(&probe));
            probe
        }

        /// Remove and return the installed probe, if any.
        pub(crate) fn take() -> Option<Arc<AtomicBool>> {
            PROBE
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .take()
        }

        pub(super) fn active() -> Option<Arc<AtomicBool>> {
            PROBE
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .clone()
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
        }

        impl Root {
            fn new() -> Self {
                let dir = tempfile::tempdir().expect("cache root");
                // SAFETY: the crate's tests run with `--test-threads=1`.
                unsafe { std::env::set_var(CACHE_ROOT_ENV, dir.path()) };
                Self { dir }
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
                unsafe { std::env::remove_var(CACHE_ROOT_ENV) };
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
            // SAFETY: the crate's tests run with `--test-threads=1`.
            unsafe { std::env::set_var(CACHE_ROOT_ENV, &file) };
            struct Restore;
            impl Drop for Restore {
                fn drop(&mut self) {
                    // SAFETY: as above.
                    unsafe { std::env::remove_var(CACHE_ROOT_ENV) };
                }
            }
            let _restore = Restore;

            let cache = TokenCache::with_store(Arc::new(DpapiTokenStore::new()));
            let key = key(Flow::AuthorizationCode);
            let entry = cache
                .acquire(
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
}

/// Windows registry access used by configuration discovery.
///
/// All Win32 registry FFI lives here so `config.rs` stays discovery, precedence,
/// and parsing. Production uses `LocalMachine` for the driver key and
/// `CurrentUser`/`LocalMachine` for user/system ODBC.INI; tests inject
/// `CurrentUser` with a throwaway key.
#[cfg(windows)]
pub mod registry {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;

    use windows_sys::Win32::Foundation::{
        ERROR_FILE_NOT_FOUND, ERROR_NO_MORE_ITEMS, ERROR_SUCCESS, WIN32_ERROR,
    };
    use windows_sys::Win32::System::Registry::{
        HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_WOW64_64KEY, KEY_WRITE,
        REG_EXPAND_SZ, REG_SZ, RegCloseKey, RegOpenKeyExW, RegQueryValueExW,
    };

    const READ_ACCESS: u32 = KEY_READ | KEY_WOW64_64KEY;

    /// The hive a lookup runs against.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum Root {
        LocalMachine,
        CurrentUser,
    }

    impl Root {
        fn handle(self) -> HKEY {
            match self {
                Root::LocalMachine => HKEY_LOCAL_MACHINE,
                Root::CurrentUser => HKEY_CURRENT_USER,
            }
        }
    }

    /// An open key handle, closed on drop.
    pub struct Key(HKEY);

    impl Drop for Key {
        fn drop(&mut self) {
            // SAFETY: `self.0` came from RegOpenKeyExW/RegCreateKeyExW and is
            // closed exactly once here.
            unsafe { RegCloseKey(self.0) };
        }
    }

    pub enum RegistryValueError {
        Read(WIN32_ERROR),
        Type(u32),
    }

    fn wide(text: &str) -> Vec<u16> {
        OsStr::new(text)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect()
    }

    /// Open `path` under `root`. A missing key is `Ok(None)`; any other failure
    /// is its Win32 error code.
    pub fn open(root: Root, path: &str) -> Result<Option<Key>, WIN32_ERROR> {
        open_with_access(root, path, READ_ACCESS)
    }

    fn open_with_access(root: Root, path: &str, access: u32) -> Result<Option<Key>, WIN32_ERROR> {
        let path = wide(path);
        let mut key: HKEY = std::ptr::null_mut();
        // SAFETY: `path` is NUL-terminated and `key` is writable.
        let status = unsafe { RegOpenKeyExW(root.handle(), path.as_ptr(), 0, access, &mut key) };
        match status {
            ERROR_SUCCESS => Ok(Some(Key(key))),
            ERROR_FILE_NOT_FOUND => Ok(None),
            code => Err(code),
        }
    }

    /// Read a string value. A missing value is `Ok(None)`.
    pub fn read_string(key: &Key, name: &str) -> Result<Option<String>, RegistryValueError> {
        let name = wide(name);
        let mut kind = 0u32;
        let mut size = 0u32;
        // SAFETY: a null data pointer with a zero size asks for the type and
        // required byte length.
        let status = unsafe {
            RegQueryValueExW(
                key.0,
                name.as_ptr(),
                std::ptr::null(),
                &mut kind,
                std::ptr::null_mut(),
                &mut size,
            )
        };
        match status {
            ERROR_FILE_NOT_FOUND => return Ok(None),
            ERROR_SUCCESS => {}
            code => return Err(RegistryValueError::Read(code)),
        }
        if kind != REG_SZ && kind != REG_EXPAND_SZ {
            return Err(RegistryValueError::Type(kind));
        }

        let mut bytes = vec![0u8; size as usize];
        // SAFETY: `bytes` is writable for `size` bytes.
        let status = unsafe {
            RegQueryValueExW(
                key.0,
                name.as_ptr(),
                std::ptr::null(),
                &mut kind,
                bytes.as_mut_ptr(),
                &mut size,
            )
        };
        if status != ERROR_SUCCESS {
            return Err(RegistryValueError::Read(status));
        }
        bytes.truncate(size as usize);

        let text = decode_utf16(&bytes);
        Ok(Some(if kind == REG_EXPAND_SZ {
            expand(&text)
        } else {
            text
        }))
    }

    fn decode_utf16(bytes: &[u8]) -> String {
        let units: Vec<u16> = bytes
            .chunks_exact(2)
            .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
            .collect();
        let end = units
            .iter()
            .position(|&unit| unit == 0)
            .unwrap_or(units.len());
        String::from_utf16_lossy(&units[..end])
    }

    fn expand(text: &str) -> String {
        use windows_sys::Win32::System::Environment::ExpandEnvironmentStringsW;

        let source = wide(text);
        // SAFETY: `source` is NUL-terminated; a null destination with a zero
        // size asks for the required length.
        let needed = unsafe { ExpandEnvironmentStringsW(source.as_ptr(), std::ptr::null_mut(), 0) };
        if needed == 0 {
            return text.to_owned();
        }

        let mut buffer = vec![0u16; needed as usize];
        // SAFETY: `buffer` is writable for `buffer.len()` UTF-16 units.
        let written = unsafe {
            ExpandEnvironmentStringsW(source.as_ptr(), buffer.as_mut_ptr(), buffer.len() as u32)
        };
        if written == 0 || written as usize > buffer.len() {
            return text.to_owned();
        }
        buffer.truncate(written as usize - 1);
        String::from_utf16_lossy(&buffer)
    }

    /// Create `path` under `root`, making intermediates one component at a
    /// time. The returned key is open for reading and writing.
    pub fn create(root: Root, path: &str) -> Result<Key, WIN32_ERROR> {
        use windows_sys::Win32::System::Registry::{
            KEY_WRITE, REG_OPTION_NON_VOLATILE, RegCreateKeyExW,
        };

        let mut current = root.handle();
        let mut leaf = None;
        for component in path.split('\\').filter(|component| !component.is_empty()) {
            let component = wide(component);
            let mut key: HKEY = std::ptr::null_mut();
            let mut disposition = 0u32;
            // SAFETY: `component` is NUL-terminated, the optional class and
            // security pointers are null, and `key`/`disposition` are writable.
            let status = unsafe {
                RegCreateKeyExW(
                    current,
                    component.as_ptr(),
                    0,
                    std::ptr::null(),
                    REG_OPTION_NON_VOLATILE,
                    KEY_READ | KEY_WRITE | KEY_WOW64_64KEY,
                    std::ptr::null(),
                    &mut key,
                    &mut disposition,
                )
            };
            if status != ERROR_SUCCESS {
                return Err(status);
            }
            // Dropping the previous handle is safe: `current` is updated to the
            // new key first.
            leaf = Some(Key(key));
            current = key;
        }
        leaf.ok_or(ERROR_FILE_NOT_FOUND)
    }

    /// Write a `REG_SZ` value.
    pub fn write_string(key: &Key, name: &str, value: &str) -> Result<(), WIN32_ERROR> {
        use windows_sys::Win32::System::Registry::RegSetValueExW;

        let name = wide(name);
        let data: Vec<u16> = OsStr::new(value)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        // SAFETY: `name` is NUL-terminated and `data` is a UTF-16 buffer of the
        // reported byte length.
        let status = unsafe {
            RegSetValueExW(
                key.0,
                name.as_ptr(),
                0,
                REG_SZ,
                data.as_ptr().cast(),
                (data.len() * std::mem::size_of::<u16>()) as u32,
            )
        };
        if status == ERROR_SUCCESS {
            Ok(())
        } else {
            Err(status)
        }
    }

    /// Remove `path` and its contents. Deletion is idempotent: a key that is
    /// already gone is success. `RegDeleteTreeW` may or may not remove an empty
    /// leaf on a given Windows build, so the leaf is deleted explicitly after
    /// the tree.
    pub fn delete(root: Root, path: &str) -> Result<(), WIN32_ERROR> {
        use windows_sys::Win32::System::Registry::{RegDeleteKeyExW, RegDeleteTreeW};

        let root = root.handle();
        let path = wide(path);
        // SAFETY: `path` is NUL-terminated and `root` is a valid hive handle.
        let status = unsafe { RegDeleteTreeW(root, path.as_ptr()) };
        if status != ERROR_SUCCESS && status != ERROR_FILE_NOT_FOUND {
            return Err(status);
        }
        // SAFETY: as above; the leaf no longer has subkeys.
        let status = unsafe { RegDeleteKeyExW(root, path.as_ptr(), KEY_WOW64_64KEY, 0) };
        match status {
            ERROR_SUCCESS | ERROR_FILE_NOT_FOUND => Ok(()),
            code => Err(code),
        }
    }

    /// The names of `key`'s immediate subkeys.
    pub fn enum_subkeys(key: &Key) -> Result<Vec<String>, WIN32_ERROR> {
        use windows_sys::Win32::System::Registry::RegEnumKeyExW;

        let mut names = Vec::new();
        let mut index = 0u32;
        loop {
            // A registry key name is at most 255 characters.
            let mut buffer = vec![0u16; 256];
            let mut length = buffer.len() as u32;
            // SAFETY: `buffer` is writable for `length` UTF-16 units; the
            // reserved, class, and last-write-time pointers are null.
            let status = unsafe {
                RegEnumKeyExW(
                    key.0,
                    index,
                    buffer.as_mut_ptr(),
                    &mut length,
                    std::ptr::null(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                )
            };
            match status {
                ERROR_SUCCESS => {
                    names.push(String::from_utf16_lossy(&buffer[..length as usize]));
                    index += 1;
                }
                ERROR_NO_MORE_ITEMS => break,
                code => return Err(code),
            }
        }
        Ok(names)
    }

    /// The names of `key`'s values, in the registry's enumeration order.
    ///
    /// The type is deliberately not filtered here: callers that need strings
    /// read each value with [`read_string`], which reports a non-string type.
    pub fn enum_value_names(key: &Key) -> Result<Vec<String>, WIN32_ERROR> {
        use windows_sys::Win32::System::Registry::RegEnumValueW;

        let mut names = Vec::new();
        let mut index = 0u32;
        loop {
            // A registry value name is at most 16383 characters.
            let mut buffer = vec![0u16; 16_384];
            let mut length = buffer.len() as u32;
            let mut kind = 0u32;
            // SAFETY: `buffer` is writable for `length` UTF-16 units; a null
            // data pointer with a null size asks only for the name and type.
            let status = unsafe {
                RegEnumValueW(
                    key.0,
                    index,
                    buffer.as_mut_ptr(),
                    &mut length,
                    std::ptr::null(),
                    &mut kind,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                )
            };
            match status {
                ERROR_SUCCESS => {
                    names.push(String::from_utf16_lossy(&buffer[..length as usize]));
                    index += 1;
                }
                ERROR_NO_MORE_ITEMS => break,
                code => return Err(code),
            }
        }
        Ok(names)
    }

    /// Delete one value from `path` under `root`. A missing key or value is
    /// success.
    pub fn delete_value(root: Root, path: &str, name: &str) -> Result<(), WIN32_ERROR> {
        use windows_sys::Win32::System::Registry::RegDeleteValueW;

        let Some(key) = open_with_access(root, path, READ_ACCESS | KEY_WRITE)? else {
            return Ok(());
        };
        let name = wide(name);
        // SAFETY: `name` is NUL-terminated and `key` came from
        // RegOpenKeyExW.
        let status = unsafe { RegDeleteValueW(key.0, name.as_ptr()) };
        match status {
            ERROR_SUCCESS | ERROR_FILE_NOT_FOUND => Ok(()),
            code => Err(code),
        }
    }

    /// Write a `REG_DWORD` value. Used by tests that need a non-string value.
    #[cfg(test)]
    pub fn write_u32(key: &Key, name: &str, value: u32) -> Result<(), WIN32_ERROR> {
        use windows_sys::Win32::System::Registry::{REG_DWORD, RegSetValueExW};

        let name = wide(name);
        let data = value.to_le_bytes();
        // SAFETY: `name` is NUL-terminated and `data` is a 4-byte buffer of the
        // reported length.
        let status = unsafe {
            RegSetValueExW(
                key.0,
                name.as_ptr(),
                0,
                REG_DWORD,
                data.as_ptr(),
                data.len() as u32,
            )
        };
        if status == ERROR_SUCCESS {
            Ok(())
        } else {
            Err(status)
        }
    }
}

/// A parsed command line: the program plus its arguments.
///
/// A full command line, so passing it straight to `Command::new` would fail
/// for anything with arguments or a quoted path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandSpec {
    pub program: PathBuf,
    pub args: Vec<String>,
}

impl CommandSpec {
    /// Parse a command line whose program must be an absolute path.
    ///
    /// No shell, no `PATH` lookup, and no current-directory fallback.
    pub fn parse_absolute(raw: &str) -> Result<Self, PlatformError> {
        if raw.trim().is_empty() {
            return Err(PlatformError::CommandLine(
                "the command line is empty".to_owned(),
            ));
        }

        let mut tokens = split_command_line(raw)?;
        if tokens.is_empty() {
            return Err(PlatformError::CommandLine(
                "the command line is empty".to_owned(),
            ));
        }

        let program = tokens.remove(0);
        if program.trim().is_empty() {
            return Err(PlatformError::CommandLine(
                "the command line has no program".to_owned(),
            ));
        }

        let candidate = Path::new(&program);
        if !candidate.is_absolute() {
            return Err(PlatformError::ProgramNotAbsolute { program });
        }
        if !candidate.is_file() {
            return Err(PlatformError::ProgramNotFound {
                tried: vec![candidate.to_path_buf()],
            });
        }

        Ok(Self {
            program: candidate.to_path_buf(),
            args: tokens,
        })
    }
}

/// Split a Windows command line using the same rules as the C runtime.
#[cfg(windows)]
fn split_command_line(raw: &str) -> Result<Vec<String>, PlatformError> {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;

    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::UI::Shell::CommandLineToArgvW;

    let wide: Vec<u16> = OsStr::new(raw)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();

    let mut argc: i32 = 0;
    // SAFETY: `wide` is a valid NUL-terminated UTF-16 string.
    let argv = unsafe { CommandLineToArgvW(wide.as_ptr(), &mut argc) };
    if argv.is_null() {
        return Err(PlatformError::CommandLine(raw.to_owned()));
    }

    let mut tokens = Vec::with_capacity(argc.max(0) as usize);
    for index in 0..argc.max(0) as usize {
        // SAFETY: `argv` has `argc` valid entries.
        let ptr = unsafe { *argv.add(index) };
        if ptr.is_null() {
            continue;
        }
        let mut len = 0usize;
        // SAFETY: entries are NUL-terminated UTF-16 strings owned by argv.
        while unsafe { *ptr.add(len) } != 0 {
            len += 1;
        }
        // SAFETY: `len` is the length up to the NUL.
        let slice = unsafe { std::slice::from_raw_parts(ptr, len) };
        tokens.push(String::from_utf16_lossy(slice));
    }

    // SAFETY: `argv` came from CommandLineToArgvW and must be LocalFree'd once.
    unsafe {
        LocalFree(argv as *mut _);
    }

    Ok(tokens)
}

#[cfg(not(windows))]
fn split_command_line(raw: &str) -> Result<Vec<String>, PlatformError> {
    let tokens: Vec<String> = raw.split_whitespace().map(str::to_owned).collect();
    if tokens.is_empty() {
        return Err(PlatformError::CommandLine(raw.to_owned()));
    }
    Ok(tokens)
}

/// Directory containing this shared library.
///
/// `GetModuleFileNameW(NULL, ...)` returns the *host executable*, not this
/// library, so ask for the module containing an address inside this crate.
#[cfg(windows)]
pub fn current_module_dir() -> Option<PathBuf> {
    use std::ffi::OsString;
    use std::os::windows::ffi::OsStringExt;

    use windows_sys::Win32::Foundation::HMODULE;
    use windows_sys::Win32::System::LibraryLoader::{
        GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
        GetModuleFileNameW, GetModuleHandleExW,
    };

    #[inline(never)]
    fn anchor() {}

    let mut module: HMODULE = std::ptr::null_mut();
    let flags =
        GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT;
    // SAFETY: `anchor` is a function inside this module; the handle is not
    // dereferenced.
    let ok = unsafe { GetModuleHandleExW(flags, anchor as *const () as *const u16, &mut module) };
    if ok == 0 {
        return None;
    }

    let mut buffer = vec![0u16; 260];
    loop {
        // SAFETY: `buffer` is writable for `buffer.len()` UTF-16 units.
        let written =
            unsafe { GetModuleFileNameW(module, buffer.as_mut_ptr(), buffer.len() as u32) };
        if written == 0 {
            return None;
        }
        if (written as usize) < buffer.len() {
            buffer.truncate(written as usize);
            let path = PathBuf::from(OsString::from_wide(&buffer));
            return path.parent().map(Path::to_path_buf);
        }
        if buffer.len() >= 32_768 {
            return None;
        }
        buffer.resize(buffer.len() * 2, 0);
    }
}

#[cfg(not(windows))]
pub fn current_module_dir() -> Option<PathBuf> {
    None
}

/// A host site whose thread can outlive the DLL.
#[cfg(windows)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PinSite {
    Presenter = 1,
    Launcher = 2,
    Transport = 3,
}

/// The sites that have pinned this module, as a bit per [`PinSite`].
#[cfg(windows)]
static PINNED_SITES: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// Pin this module in the process before a site starts its first thread.
///
/// A thread that outlives `SQLFreeHandle` must keep the DLL's code mapped, so
/// every site that spawns one pins the module once before its first spawn.
/// `GetModuleHandleExW` with `FROM_ADDRESS | PIN` makes the loader keep the
/// module loaded for the process lifetime; a later call for the same site is a
/// no-op.
#[cfg(windows)]
pub(crate) fn pin_module(site: PinSite) -> Result<(), PlatformError> {
    use std::sync::atomic::Ordering;
    use windows_sys::Win32::System::LibraryLoader::{
        GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GET_MODULE_HANDLE_EX_FLAG_PIN, GetModuleHandleExW,
    };

    let bit = 1u32 << site as u32;
    if PINNED_SITES.load(Ordering::Acquire) & bit != 0 {
        return Ok(());
    }
    let address = pin_module as *const () as *const u16;
    let mut handle = std::ptr::null_mut();
    // SAFETY: `address` lies inside this module's code, `handle` is a valid
    // out-parameter, and `PIN` keeps the module mapped for the process.
    let pinned = unsafe {
        GetModuleHandleExW(
            GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_PIN,
            address,
            &mut handle,
        )
    };
    if pinned == 0 {
        return Err(PlatformError::ModulePin(
            std::io::Error::last_os_error().to_string(),
        ));
    }
    PINNED_SITES.fetch_or(bit, Ordering::Release);
    Ok(())
}

/// The sites that have pinned this module, as a bit per [`PinSite`].
#[cfg(windows)]
#[cfg(test)]
pub(crate) fn pinned_sites() -> u32 {
    PINNED_SITES.load(std::sync::atomic::Ordering::Acquire)
}

/// Decode a string supplied through an ANSI ODBC entrypoint.
///
/// The `SQL...` functions (as opposed to `SQL...W`) receive characters in the
/// current ANSI code page, while protobuf `string` fields are UTF-8. Converting
/// here is what keeps non-ASCII DSN/UID/PWD values intact.
#[cfg(windows)]
pub fn decode_ansi(bytes: &[u8]) -> String {
    use windows_sys::Win32::Globalization::{CP_ACP, MultiByteToWideChar};

    if bytes.is_empty() {
        return String::new();
    }

    let length = i32::try_from(bytes.len()).unwrap_or(i32::MAX);
    // SAFETY: `bytes` is readable for `length` bytes and the output pointer is
    // null with a zero-sized destination, which asks for the required length.
    let needed =
        unsafe { MultiByteToWideChar(CP_ACP, 0, bytes.as_ptr(), length, std::ptr::null_mut(), 0) };
    if needed <= 0 {
        return String::from_utf8_lossy(bytes).into_owned();
    }

    let mut wide = vec![0u16; needed as usize];
    // SAFETY: `wide` is writable for `wide.len()` UTF-16 units.
    let written = unsafe {
        MultiByteToWideChar(
            CP_ACP,
            0,
            bytes.as_ptr(),
            length,
            wide.as_mut_ptr(),
            wide.len() as i32,
        )
    };
    if written <= 0 {
        return String::from_utf8_lossy(bytes).into_owned();
    }
    wide.truncate(written as usize);
    String::from_utf16_lossy(&wide)
}

#[cfg(not(windows))]
pub fn decode_ansi(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// Decode ANSI bytes strictly in the active code page.
///
/// Returns `None` when the bytes are not valid in the active code page. SQL
/// statement text uses this strict decode so an invalid byte sequence is
/// reported as `SQL_ERROR`/`22018` instead of being silently replaced.
#[cfg(windows)]
pub fn decode_ansi_strict(bytes: &[u8]) -> Option<String> {
    use windows_sys::Win32::Globalization::CP_ACP;

    decode_code_page_strict(CP_ACP, bytes)
}

/// The code-page-parameterized strict decode behind [`decode_ansi_strict`].
///
/// Parameterized so a test can exercise the `MB_ERR_INVALID_CHARS` error path
/// with a code page that has invalid bytes (CP1252 defines every byte).
#[cfg(windows)]
fn decode_code_page_strict(code_page: u32, bytes: &[u8]) -> Option<String> {
    use windows_sys::Win32::Globalization::{MB_ERR_INVALID_CHARS, MultiByteToWideChar};

    if bytes.is_empty() {
        return Some(String::new());
    }

    let length = i32::try_from(bytes.len()).ok()?;
    // SAFETY: `bytes` is readable for `length` bytes and the output pointer is
    // null with a zero-sized destination, which asks for the required length.
    let needed = unsafe {
        MultiByteToWideChar(
            code_page,
            MB_ERR_INVALID_CHARS,
            bytes.as_ptr(),
            length,
            std::ptr::null_mut(),
            0,
        )
    };
    if needed <= 0 {
        return None;
    }

    let mut wide = vec![0u16; needed as usize];
    // SAFETY: `wide` is writable for `wide.len()` UTF-16 units.
    let written = unsafe {
        MultiByteToWideChar(
            code_page,
            MB_ERR_INVALID_CHARS,
            bytes.as_ptr(),
            length,
            wide.as_mut_ptr(),
            wide.len() as i32,
        )
    };
    if written <= 0 {
        return None;
    }
    wide.truncate(written as usize);
    String::from_utf16(&wide).ok()
}

#[cfg(not(windows))]
pub fn decode_ansi_strict(bytes: &[u8]) -> Option<String> {
    std::str::from_utf8(bytes).ok().map(str::to_owned)
}

/// Encode a Rust string for an ANSI ODBC output buffer.
///
/// Characters that the active code page cannot represent become `?`, as ODBC
/// requires of a driver that cannot fail a diagnostic write.
#[cfg(windows)]
pub fn encode_ansi(text: &str) -> Vec<u8> {
    use windows_sys::Win32::Globalization::{CP_ACP, WideCharToMultiByte};

    let wide: Vec<u16> = text.encode_utf16().collect();
    if wide.is_empty() {
        return Vec::new();
    }

    let length = i32::try_from(wide.len()).unwrap_or(i32::MAX);
    // SAFETY: `wide` is readable for `length` units and the output pointer is
    // null with a zero-sized destination, which asks for the required length.
    let needed = unsafe {
        WideCharToMultiByte(
            CP_ACP,
            0,
            wide.as_ptr(),
            length,
            std::ptr::null_mut(),
            0,
            std::ptr::null(),
            std::ptr::null_mut(),
        )
    };
    if needed <= 0 {
        return text.as_bytes().to_vec();
    }

    let mut out = vec![0u8; needed as usize];
    // SAFETY: `out` is writable for `out.len()` bytes.
    let written = unsafe {
        WideCharToMultiByte(
            CP_ACP,
            0,
            wide.as_ptr(),
            length,
            out.as_mut_ptr(),
            out.len() as i32,
            std::ptr::null(),
            std::ptr::null_mut(),
        )
    };
    if written <= 0 {
        return text.as_bytes().to_vec();
    }
    out.truncate(written as usize);
    out
}

#[cfg(not(windows))]
pub fn encode_ansi(text: &str) -> Vec<u8> {
    text.as_bytes().to_vec()
}

/// Whether `byte` is a lead byte in the active ANSI code page.
///
/// A lead byte starts a two-byte character on a DBCS code page, so an ANSI
/// `SQL_C_CHAR` part-read boundary must not split it from its trail byte. On a
/// single-byte code page this is false for every byte.
#[cfg(windows)]
pub fn is_ansi_lead_byte(byte: u8) -> bool {
    use windows_sys::Win32::Globalization::{CP_ACP, IsDBCSLeadByteEx};

    // SAFETY: IsDBCSLeadByteEx has no preconditions; it only inspects its
    // arguments.
    unsafe { IsDBCSLeadByteEx(CP_ACP, byte) != 0 }
}

#[cfg(not(windows))]
pub fn is_ansi_lead_byte(_byte: u8) -> bool {
    false
}

/// A Job Object that kills every process in a setup provider tree.
///
/// The setup provider command may be a wrapper (`cmd /c ...`, a launcher) whose
/// grandchild is the real provider. Killing only the direct child would leave
/// the grandchild running, so `terminate` uses this job to reap the whole tree.
/// `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE` also kills the tree if the handle is
/// dropped without an explicit termination.
///
/// The handle is stored as a `usize` because `HANDLE` is a raw pointer and the
/// job must be movable.
#[cfg(windows)]
pub struct Job(usize);

#[cfg(windows)]
impl Job {
    /// Create an unnamed job that kills its members when the handle closes.
    pub fn create() -> Result<Self, PlatformError> {
        use windows_sys::Win32::Foundation::CloseHandle;
        use windows_sys::Win32::System::JobObjects::{
            CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
            JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
            SetInformationJobObject,
        };

        // SAFETY: both arguments may be null; the call creates an unnamed job
        // owned by this process.
        let job = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
        if job.is_null() {
            return Err(PlatformError::JobObject(format!(
                "CreateJobObjectW failed: {}",
                std::io::Error::last_os_error()
            )));
        }
        // SAFETY: a zeroed extended-limit structure is valid before the flag
        // and sizes are set.
        let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = unsafe { std::mem::zeroed() };
        info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        // SAFETY: `info` is a valid job-information structure for this class.
        let set = unsafe {
            SetInformationJobObject(
                job,
                JobObjectExtendedLimitInformation,
                std::ptr::addr_of!(info).cast(),
                std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            )
        };
        if set == 0 {
            let error = std::io::Error::last_os_error();
            // SAFETY: `job` was created above and is owned here.
            unsafe { CloseHandle(job) };
            return Err(PlatformError::JobObject(format!(
                "SetInformationJobObject failed: {error}"
            )));
        }
        Ok(Self(job as usize))
    }

    /// Put `child` and its future descendants in this job.
    pub fn assign(&self, child: &std::process::Child) -> Result<(), PlatformError> {
        use std::os::windows::io::AsRawHandle;

        use windows_sys::Win32::Foundation::HANDLE;
        use windows_sys::Win32::System::JobObjects::AssignProcessToJobObject;

        // SAFETY: `child` is a live child handle and `self.0` is the job handle
        // created in `create`.
        let assigned =
            unsafe { AssignProcessToJobObject(self.0 as HANDLE, child.as_raw_handle() as HANDLE) };
        if assigned == 0 {
            return Err(PlatformError::JobObject(
                std::io::Error::last_os_error().to_string(),
            ));
        }
        Ok(())
    }

    /// Kill every process in the job. Errors are swallowed: `terminate` is
    /// idempotent and must not fail a free.
    pub fn terminate(&self) {
        use windows_sys::Win32::Foundation::HANDLE;
        use windows_sys::Win32::System::JobObjects::TerminateJobObject;

        // SAFETY: `self.0` is the job handle created in `create`; a non-zero
        // exit code is required by the API.
        unsafe { TerminateJobObject(self.0 as HANDLE, 1) };
    }
}

#[cfg(windows)]
impl Drop for Job {
    fn drop(&mut self) {
        use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};

        // SAFETY: `self.0` came from CreateJobObjectW and is closed exactly
        // once here.
        unsafe { CloseHandle(self.0 as HANDLE) };
    }
}

/// No job objects on Unix yet; the direct child is all there is (issue #4).
#[cfg(not(windows))]
pub struct Job;

#[cfg(not(windows))]
impl Job {
    pub fn create() -> Result<Self, PlatformError> {
        Ok(Self)
    }

    pub fn assign(&self, _child: &std::process::Child) -> Result<(), PlatformError> {
        Ok(())
    }

    pub fn terminate(&self) {}
}

/// Spawn a sidecar process for host-launched mode (ADR 0021 decision 3).
///
/// The executable is the program (quoted as the first command-line token by
/// the platform layer) and `args` is appended verbatim as one raw tail: no
/// shell, no environment expansion, and no split by the host. The child's
/// current directory is the executable's directory; stdout and stderr are
/// inherited so sidecar output stays visible, and stdin is a pipe the host
/// writes the launch material to before closing it.
#[cfg(windows)]
pub fn spawn_child(
    program: &Path,
    args: Option<&str>,
) -> Result<(std::process::Child, std::process::ChildStdin), PlatformError> {
    use std::os::windows::process::CommandExt;

    let mut command = std::process::Command::new(program);
    if let Some(parent) = program.parent() {
        command.current_dir(parent);
    }
    command
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::inherit())
        .stderr(std::process::Stdio::inherit());
    if let Some(args) = args.filter(|args| !args.is_empty()) {
        command.raw_arg(args);
    }
    let mut child = command.spawn().map_err(|source| PlatformError::Spawn {
        program: program.display().to_string(),
        source,
    })?;
    let stdin = child.stdin.take().ok_or_else(|| PlatformError::Spawn {
        program: program.display().to_string(),
        source: std::io::Error::other("the child has no piped stdin"),
    })?;
    Ok((child, stdin))
}

/// Unix has no launch mode yet (issue #4).
#[cfg(not(windows))]
pub fn spawn_child(
    program: &Path,
    args: Option<&str>,
) -> Result<(std::process::Child, std::process::ChildStdin), PlatformError> {
    let mut command = std::process::Command::new(program);
    if let Some(parent) = program.parent() {
        command.current_dir(parent);
    }
    command
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::inherit())
        .stderr(std::process::Stdio::inherit());
    if let Some(args) = args.filter(|args| !args.is_empty()) {
        command.arg(args);
    }
    let mut child = command.spawn().map_err(|source| PlatformError::Spawn {
        program: program.display().to_string(),
        source,
    })?;
    let stdin = child.stdin.take().ok_or_else(|| PlatformError::Spawn {
        program: program.display().to_string(),
        source: std::io::Error::other("the child has no piped stdin"),
    })?;
    Ok((child, stdin))
}

/// Terminate and reap a launched child. Idempotent; every error is swallowed.
pub fn terminate_child(child: &mut std::process::Child) {
    drop(child.kill());
    drop(child.wait());
}

/// Whether a launched child has exited, reaping it when it has.
pub fn child_exited(child: &mut std::process::Child) -> bool {
    matches!(child.try_wait(), Ok(Some(_)))
}

/// Keep a spawned sidecar from outliving the host (ADR 0001 follow-up, #22).
///
/// Windows: assign the child to one process-wide Job Object created with
/// `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`. The job handle is held for the life of
/// the host, so when the host exits — normally or by crashing — Windows
/// terminates every process in the job. A failure is reported, not fatal: an
/// environment must still allocate if the host itself is already inside a job
/// that refuses nesting.
#[cfg(windows)]
pub fn keep_child_on_host_exit(child: &std::process::Child) -> Result<(), PlatformError> {
    use std::os::windows::io::AsRawHandle;
    use std::sync::OnceLock;

    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
        JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
        SetInformationJobObject,
    };

    // `HANDLE` is a raw pointer and is not `Sync`, so the job is stored as a
    // `usize`. The creation error is kept so a configure failure is not
    // misreported as a creation failure.
    static JOB: OnceLock<Result<usize, String>> = OnceLock::new();
    let job = match JOB.get_or_init(|| {
        // SAFETY: both arguments may be null; the call creates an unnamed job
        // owned by this process.
        let job = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
        if job.is_null() {
            return Err(format!(
                "CreateJobObjectW failed: {}",
                std::io::Error::last_os_error()
            ));
        }
        // SAFETY: a zeroed extended-limit structure is valid before the flag
        // and sizes are set.
        let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = unsafe { std::mem::zeroed() };
        info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        // SAFETY: `info` is a valid job-information structure for this class.
        let set = unsafe {
            SetInformationJobObject(
                job,
                JobObjectExtendedLimitInformation,
                std::ptr::addr_of!(info).cast(),
                std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            )
        };
        if set == 0 {
            let error = std::io::Error::last_os_error();
            // SAFETY: `job` was created above and is owned here.
            unsafe { CloseHandle(job) };
            return Err(format!("SetInformationJobObject failed: {error}"));
        }
        Ok(job as usize)
    }) {
        Ok(job) => *job,
        Err(message) => return Err(PlatformError::JobObject(message.clone())),
    };

    // SAFETY: `process` is the live child handle and `job` is the job created
    // above.
    let assigned =
        unsafe { AssignProcessToJobObject(job as HANDLE, child.as_raw_handle() as HANDLE) };
    if assigned == 0 {
        return Err(PlatformError::JobObject(
            std::io::Error::last_os_error().to_string(),
        ));
    }
    Ok(())
}

/// No process supervisor on Unix yet; see issue #4.
#[cfg(not(windows))]
pub fn keep_child_on_host_exit(_child: &std::process::Child) -> Result<(), PlatformError> {
    Ok(())
}

/// Open `url` in the user's default browser.
///
/// `ShellExecuteW` returns a value greater than 32 on success and an error
/// code at or below 32 on failure. The shell is never invoked through `cmd`.
#[cfg(windows)]
pub fn open_browser(url: &str) -> Result<(), PlatformError> {
    use std::os::windows::ffi::OsStrExt;

    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    let operation: Vec<u16> = std::ffi::OsStr::new("open")
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let target: Vec<u16> = std::ffi::OsStr::new(url)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();

    // SAFETY: both strings are NUL-terminated UTF-16 buffers that outlive the
    // call; the window handle, parameters, and directory are null, which
    // ShellExecuteW permits. The returned handle is only compared, never
    // dereferenced.
    let result = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            operation.as_ptr(),
            target.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        )
    };
    let code = result as isize;
    if code <= 32 {
        return Err(PlatformError::OpenBrowser(format!(
            "ShellExecuteW returned {code}"
        )));
    }
    Ok(())
}

/// The host is Windows-only; other platforms have no browser launcher yet.
#[cfg(not(windows))]
pub fn open_browser(_url: &str) -> Result<(), PlatformError> {
    Err(PlatformError::OpenBrowser(
        "the system browser is only available on Windows".to_owned(),
    ))
}

/// A Win32 message box shown on a dedicated thread, used for the device-code
/// prompt.
///
/// `present` returns once the thread has started; `dismiss` posts `WM_CLOSE`
/// so a completed flow closes the box. The text is copied into the thread, so
/// the caller may drop its buffers. This is the only OS-specific part of the
/// device-code presenter; `oauth/device.rs` keeps the flow and the prompt text.
#[cfg(windows)]
pub(crate) mod device_prompt {
    #[cfg(test)]
    use std::sync::atomic::AtomicBool;
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::sync::{Arc, Mutex};
    use std::thread;

    use windows_sys::Win32::Foundation::{HWND, LPARAM};
    use windows_sys::Win32::System::Threading::GetCurrentThreadId;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        EnumThreadWindows, MB_ICONINFORMATION, MB_OK, MB_SETFOREGROUND, MessageBoxW, PostMessageW,
        WM_CLOSE,
    };
    use windows_sys::core::BOOL;

    use crate::error::PlatformError;

    /// One prompt thread and the handle `dismiss` uses to end it.
    struct Prompt {
        /// The thread id once the real message box has started; `None` for a
        /// test body.
        thread_id: Option<Arc<AtomicU32>>,
        /// Releases a test body; `None` for a real message box.
        release: Option<std::sync::mpsc::Sender<()>>,
        handle: thread::JoinHandle<()>,
    }

    /// A test prompt body, released by `dismiss`.
    #[cfg(test)]
    type PromptBody = Box<dyn FnOnce(std::sync::mpsc::Receiver<()>) + Send>;

    /// A message box that stays open until it is dismissed or the user closes
    /// it.
    #[derive(Default)]
    pub(crate) struct Presenter {
        thread: Mutex<Option<Prompt>>,
        #[cfg(test)]
        body: Mutex<Option<PromptBody>>,
        #[cfg(test)]
        dismiss_probe: Option<Arc<AtomicBool>>,
    }

    impl Presenter {
        pub(crate) fn new() -> Self {
            Self::default()
        }

        /// A presenter whose prompt thread runs `body` instead of a message
        /// box, so tests can drive present/dismiss without a visible window.
        #[cfg(test)]
        pub(crate) fn with_body_for_test(
            body: impl FnOnce(std::sync::mpsc::Receiver<()>) + Send + 'static,
        ) -> Self {
            let presenter = Self::default();
            *presenter
                .body
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(Box::new(body));
            presenter
        }

        #[cfg(test)]
        pub(crate) fn set_dismiss_probe(&mut self, probe: Arc<AtomicBool>) {
            self.dismiss_probe = Some(probe);
        }

        /// Show `text` with `caption` and return once the thread has started.
        pub(crate) fn present(&self, text: &str, caption: &str) -> Result<(), PlatformError> {
            crate::platform::pin_module(crate::platform::PinSite::Presenter)?;
            #[cfg(test)]
            if let Some(body) = self
                .body
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .take()
            {
                let (release, released) = std::sync::mpsc::channel();
                let handle = thread::Builder::new()
                    .name("flex-odbc-device-code".to_owned())
                    .spawn(move || body(released))
                    .map_err(|error| PlatformError::DevicePrompt(error.to_string()))?;
                *self
                    .thread
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(Prompt {
                    thread_id: None,
                    release: Some(release),
                    handle,
                });
                return Ok(());
            }

            let message: Vec<u16> = text.encode_utf16().chain(Some(0)).collect();
            let caption: Vec<u16> = caption.encode_utf16().chain(Some(0)).collect();
            let thread_id = Arc::new(AtomicU32::new(0));
            let published = Arc::clone(&thread_id);
            // SAFETY: `GetCurrentThreadId` has no preconditions, and
            // `MessageBoxW` receives NUL-terminated UTF-16 buffers owned by the
            // thread for the duration of the call.
            let handle = thread::Builder::new()
                .name("flex-odbc-device-code".to_owned())
                .spawn(move || unsafe {
                    published.store(GetCurrentThreadId(), Ordering::SeqCst);
                    MessageBoxW(
                        std::ptr::null_mut(),
                        message.as_ptr(),
                        caption.as_ptr(),
                        MB_OK | MB_ICONINFORMATION | MB_SETFOREGROUND,
                    );
                })
                .map_err(|error| PlatformError::DevicePrompt(error.to_string()))?;
            *self
                .thread
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(Prompt {
                thread_id: Some(thread_id),
                release: None,
                handle,
            });
            Ok(())
        }

        /// End the prompt thread: post `WM_CLOSE` to a message box or release
        /// a test body, then join it under one second.
        ///
        /// A box the user is still looking at must not block
        /// `SQLFreeHandle`, so a thread that does not finish in time is
        /// detached; the module pin keeps its code mapped.
        pub(crate) fn dismiss(&self) {
            #[cfg(test)]
            if let Some(probe) = self.dismiss_probe.as_ref() {
                probe.store(true, Ordering::SeqCst);
            }
            let taken = self
                .thread
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .take();
            let Some(prompt) = taken else {
                return;
            };
            if let Some(release) = prompt.release {
                release.send(()).unwrap_or(());
            }
            if let Some(thread_id) = prompt.thread_id {
                let id = thread_id.load(Ordering::SeqCst);
                if id != 0 {
                    // SAFETY: `EnumThreadWindows` enumerates the live
                    // top-level windows of `id`; the callback only posts a
                    // close message.
                    unsafe {
                        EnumThreadWindows(id, Some(post_close), 0);
                    }
                }
            }
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(1);
            while !prompt.handle.is_finished() && std::time::Instant::now() < deadline {
                thread::sleep(std::time::Duration::from_millis(5));
            }
            if prompt.handle.is_finished() {
                drop(prompt.handle.join());
            }
        }
    }

    impl Drop for Presenter {
        fn drop(&mut self) {
            self.dismiss();
        }
    }

    /// Post `WM_CLOSE` to one enumerated window.
    unsafe extern "system" fn post_close(hwnd: HWND, _lparam: LPARAM) -> BOOL {
        // SAFETY: `hwnd` is supplied by `EnumThreadWindows` and is a live
        // top-level window.
        unsafe {
            PostMessageW(hwnd, WM_CLOSE, 0, 0);
        }
        1
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The environment variable naming the probe child's output file.
    #[cfg(windows)]
    const PROBE_ENV: &str = "FLEX_ODBC_SPAWN_CHILD_PROBE";

    /// An `#[ignore]` helper that runs as a launched child and records what the
    /// parent's spawn handed it: the current directory, its argument vector, and
    /// the identity of its three standard handles.
    #[cfg(windows)]
    #[test]
    #[ignore = "spawned as a probe child by the spawn_child tests"]
    fn spawn_child_probe() {
        use std::os::windows::io::AsRawHandle;

        let Some(path) = std::env::var_os(PROBE_ENV) else {
            return;
        };
        let mut output = String::new();
        if let Ok(cwd) = std::env::current_dir() {
            output.push_str(&format!("cwd={}\n", cwd.display()));
        }
        // Read the piped stdin to EOF so a spawn test can prove the host's
        // write end accepts a payload and closes.
        let mut stdin_bytes = Vec::new();
        drop(std::io::Read::read_to_end(
            &mut std::io::stdin(),
            &mut stdin_bytes,
        ));
        output.push_str(&format!("stdin_bytes={}\n", stdin_bytes.len()));
        for arg in std::env::args_os() {
            output.push_str(&format!("arg={}\n", arg.to_string_lossy()));
        }
        for (name, handle) in [
            ("stdin", std::io::stdin().as_raw_handle()),
            ("stdout", std::io::stdout().as_raw_handle()),
            ("stderr", std::io::stderr().as_raw_handle()),
        ] {
            output.push_str(&format!("{name}={}\n", handle as isize));
            output.push_str(&format!("{name}_type={}\n", file_type(handle)));
            output.push_str(&format!(
                "{name}_id={}\n",
                file_identity(handle).unwrap_or_else(|| "none".to_owned())
            ));
        }
        std::fs::write(path, output).expect("write the probe output");
    }

    /// A handle's file identity as `serial-high-low`, or `None` when the
    /// handle is not a disk file.
    ///
    /// `GetFileInformationByHandle` issues a volume query that blocks when the
    /// handle is a pipe whose peer never answers it (a test runner's inherited
    /// standard input, for example), so only a disk handle is queried: a
    /// non-disk handle has no file identity to report.
    #[cfg(windows)]
    fn file_identity(handle: std::os::windows::io::RawHandle) -> Option<String> {
        use windows_sys::Win32::Foundation::HANDLE;
        use windows_sys::Win32::Storage::FileSystem::{
            BY_HANDLE_FILE_INFORMATION, FILE_TYPE_DISK, GetFileInformationByHandle,
        };

        if file_type(handle) != FILE_TYPE_DISK {
            return None;
        }
        // SAFETY: a zeroed information structure is valid before the call.
        let mut info: BY_HANDLE_FILE_INFORMATION = unsafe { std::mem::zeroed() };
        // SAFETY: `handle` is live and `info` is writable.
        let ok = unsafe { GetFileInformationByHandle(handle as HANDLE, &mut info) };
        (ok != 0).then(|| {
            format!(
                "{}-{}-{}",
                info.dwVolumeSerialNumber, info.nFileIndexHigh, info.nFileIndexLow
            )
        })
    }

    #[cfg(windows)]
    fn file_type(handle: std::os::windows::io::RawHandle) -> u32 {
        use windows_sys::Win32::Foundation::HANDLE;
        use windows_sys::Win32::Storage::FileSystem::GetFileType;

        // SAFETY: `handle` is live; GetFileType only inspects it.
        unsafe { GetFileType(handle as HANDLE) }
    }

    /// The recorded probe output.
    #[cfg(windows)]
    struct Probe {
        cwd: Option<PathBuf>,
        args: Vec<String>,
        values: Vec<(String, String)>,
    }

    #[cfg(windows)]
    impl Probe {
        fn value(&self, name: &str) -> Option<&str> {
            self.values
                .iter()
                .find_map(|(key, value)| (key == name).then_some(value.as_str()))
        }
    }

    #[cfg(windows)]
    fn read_probe(path: &Path) -> Probe {
        let text = std::fs::read_to_string(path).expect("the probe wrote its output");
        let mut probe = Probe {
            cwd: None,
            args: Vec::new(),
            values: Vec::new(),
        };
        for line in text.lines() {
            if let Some(value) = line.strip_prefix("cwd=") {
                probe.cwd = Some(PathBuf::from(value));
            } else if let Some(value) = line.strip_prefix("arg=") {
                probe.args.push(value.to_owned());
            } else if let Some((key, value)) = line.split_once('=') {
                probe.values.push((key.to_owned(), value.to_owned()));
            }
        }
        probe
    }

    /// Copy the test executable into `dir` and spawn it with `tail` appended
    /// verbatim. The caller owns the stdin write end and waits for the child.
    #[cfg(windows)]
    fn spawn_probe(dir: &Path, tail: &str) -> (std::process::Child, std::process::ChildStdin) {
        let program = dir.join("probe.exe");
        std::fs::copy(
            std::env::current_exe().expect("current executable"),
            &program,
        )
        .expect("copy the test executable");
        let output = dir.join("probe-output.txt");

        // SAFETY: the crate's tests run with `--test-threads=1`. The child
        // inherits a copy of the environment at creation, so the variable is
        // removed again immediately.
        unsafe { std::env::set_var(PROBE_ENV, &output) };
        let spawned = spawn_child(&program, Some(tail)).expect("spawn the probe");
        // SAFETY: as above.
        unsafe { std::env::remove_var(PROBE_ENV) };
        spawned
    }

    /// How long a probe child may run before the parent stops waiting for it.
    #[cfg(windows)]
    const PROBE_EXIT_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(10);

    /// Wait for `child` to exit, at most `timeout`, polling every 10 ms.
    ///
    /// A child that never exits returns `false` so the caller can kill it and
    /// fail the test that spawned it instead of hanging the whole suite.
    #[cfg(windows)]
    fn wait_for_exit(child: &mut std::process::Child, timeout: std::time::Duration) -> bool {
        let deadline = std::time::Instant::now() + timeout;
        loop {
            match child.try_wait() {
                Ok(Some(_)) => return true,
                Ok(None) => {}
                // A wait failure is reported by the caller's `wait`.
                Err(_) => return true,
            }
            if std::time::Instant::now() >= deadline {
                return false;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    }

    /// Run the probe and return what it recorded.
    #[cfg(windows)]
    fn run_probe(dir: &Path, tail: &str) -> Probe {
        let (mut child, stdin) = spawn_probe(dir, tail);
        // Closing the write end gives the probe EOF on its piped stdin.
        drop(stdin);
        wait_for_probe(&mut child);
        read_probe(&dir.join("probe-output.txt"))
    }

    /// Wait for a probe child under [`PROBE_EXIT_TIMEOUT`] and assert it
    /// exited successfully. A wedged child is killed and the failure names the
    /// test that spawned it.
    #[cfg(windows)]
    fn wait_for_probe(child: &mut std::process::Child) {
        if !wait_for_exit(child, PROBE_EXIT_TIMEOUT) {
            terminate_child(child);
            panic!("the spawn probe child did not exit within {PROBE_EXIT_TIMEOUT:?}");
        }
        let status = child.wait().expect("wait for the probe");
        assert!(status.success(), "the probe exited with {status:?}");
    }

    #[cfg(windows)]
    #[test]
    fn spawn_child_quotes_the_program_and_keeps_args_verbatim() {
        let temp = tempfile::tempdir().expect("tempdir");
        let dir = temp.path().join("sidecar dir with spaces");
        std::fs::create_dir_all(&dir).expect("create the spaced directory");

        let probe = run_probe(
            &dir,
            r#"--ignored --exact platform::tests::spawn_child_probe "a b" & x"#,
        );

        assert_eq!(
            probe.cwd.as_deref(),
            Some(dir.as_path()),
            "the child's current directory is the executable's directory"
        );
        let program = dir.join("probe.exe");
        assert_eq!(
            probe.args.first().map(Path::new),
            Some(program.as_path()),
            "the spaced executable path is one argument: {:?}",
            probe.args
        );
        assert_eq!(
            &probe.args[probe.args.len() - 3..],
            ["a b", "&", "x"],
            "the argument tail is verbatim and not split: {:?}",
            probe.args
        );
    }

    /// A pipe has no file identity, and querying one can block on the pipe's
    /// peer, so a non-disk handle must be reported as `none` without a query.
    #[cfg(windows)]
    #[test]
    fn a_pipe_handle_has_no_file_identity() {
        use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
        use windows_sys::Win32::Storage::FileSystem::FILE_TYPE_PIPE;
        use windows_sys::Win32::System::Pipes::CreatePipe;

        let mut read: HANDLE = std::ptr::null_mut();
        let mut write: HANDLE = std::ptr::null_mut();
        // SAFETY: both out-parameters are writable, and a null security
        // attributes pointer asks for the default inheritable anonymous pipe.
        let created = unsafe { CreatePipe(&mut read, &mut write, std::ptr::null(), 0) };
        assert!(created != 0, "create an anonymous pipe");

        assert_eq!(file_type(read), FILE_TYPE_PIPE);
        assert!(
            file_identity(read).is_none(),
            "a pipe handle must not be queried for a file identity"
        );

        // SAFETY: both handles came from CreatePipe and are closed once here.
        unsafe {
            CloseHandle(read);
            CloseHandle(write);
        }
    }

    /// The probe wait is bounded: a child that never exits is reported to the
    /// spawning test instead of blocking the suite.
    #[cfg(windows)]
    #[test]
    fn a_probe_child_that_never_exits_is_reported() {
        let mut child = std::process::Command::new("cmd")
            .args(["/c", "ping", "-n", "30", "127.0.0.1"])
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .expect("spawn a long-lived child");

        let started = std::time::Instant::now();
        let exited = wait_for_exit(&mut child, std::time::Duration::from_millis(200));
        let elapsed = started.elapsed();
        terminate_child(&mut child);

        assert!(!exited, "a live child is not reported as exited");
        assert!(
            elapsed < std::time::Duration::from_secs(5),
            "the bounded wait returned after {elapsed:?}"
        );
    }

    #[cfg(windows)]
    #[test]
    fn spawn_child_inherits_the_standard_handles() {
        use std::os::windows::io::AsRawHandle;

        const STD_INPUT: u32 = -10_i32 as u32;
        const STD_OUTPUT: u32 = -11_i32 as u32;
        const STD_ERROR: u32 = -12_i32 as u32;

        let temp = tempfile::tempdir().expect("tempdir");
        let dir = temp.path().join("sidecar dir with spaces");
        std::fs::create_dir_all(&dir).expect("create the spaced directory");

        // Use ordinary file handles as the process standard handles: unlike a
        // console handle, a file handle carries the inheritable flag, so
        // `Command` passes it through unchanged instead of duplicating it.
        let input_path = temp.path().join("stdin.txt");
        std::fs::write(&input_path, b"").expect("create the stdin file");
        let input = std::fs::File::open(&input_path).expect("open the stdin file");
        let output = std::fs::File::create(temp.path().join("stdout.txt")).expect("create stdout");
        let error = std::fs::File::create(temp.path().join("stderr.txt")).expect("create stderr");
        let handles = [
            input.as_raw_handle(),
            output.as_raw_handle(),
            error.as_raw_handle(),
        ];
        for handle in handles {
            assert!(make_inheritable(handle), "a file handle is inheritable");
        }

        let saved = [
            get_std_handle(STD_INPUT),
            get_std_handle(STD_OUTPUT),
            get_std_handle(STD_ERROR),
        ];
        set_std_handle(STD_INPUT, handles[0]);
        set_std_handle(STD_OUTPUT, handles[1]);
        set_std_handle(STD_ERROR, handles[2]);

        let (mut child, stdin) =
            spawn_probe(&dir, "--ignored --exact platform::tests::spawn_child_probe");
        drop(stdin);

        set_std_handle(STD_INPUT, saved[0]);
        set_std_handle(STD_OUTPUT, saved[1]);
        set_std_handle(STD_ERROR, saved[2]);

        wait_for_probe(&mut child);
        let probe = read_probe(&dir.join("probe-output.txt"));
        let disk = windows_sys::Win32::Storage::FileSystem::FILE_TYPE_DISK.to_string();
        let pipe = windows_sys::Win32::Storage::FileSystem::FILE_TYPE_PIPE.to_string();

        // stdin is the host's pipe, not the inherited file: the launch material
        // is delivered through it.
        let recorded = probe.value("stdin").expect("the probe recorded stdin");
        assert_ne!(recorded, "0", "stdin must not be null");
        assert_eq!(
            probe.value("stdin_type"),
            Some(pipe.as_str()),
            "stdin must be the spawn's pipe, not the inherited file"
        );

        for (name, handle) in [("stdout", handles[1]), ("stderr", handles[2])] {
            let recorded = probe
                .value(name)
                .unwrap_or_else(|| panic!("the probe did not record {name}"));
            assert_ne!(recorded, "0", "{name} must not be null");
            assert_eq!(
                probe.value(&format!("{name}_type")),
                Some(disk.as_str()),
                "{name} must be the inherited file, not a new pipe"
            );
            let identity = file_identity(handle).expect("the parent handle is a file");
            assert_eq!(
                probe.value(&format!("{name}_id")),
                Some(identity.as_str()),
                "{name} must reference the parent's file"
            );
        }
    }

    /// The stdin write end accepts the framed launch payload and, once closed,
    /// gives the child EOF.
    #[cfg(windows)]
    #[test]
    fn spawn_child_stdin_write_end_accepts_the_payload_and_closes() {
        use std::io::Write;

        let temp = tempfile::tempdir().expect("tempdir");
        let dir = temp.path().join("sidecar dir with spaces");
        std::fs::create_dir_all(&dir).expect("create the spaced directory");

        let (mut child, mut stdin) =
            spawn_probe(&dir, "--ignored --exact platform::tests::spawn_child_probe");
        let payload = vec![0x5A_u8; 4096];
        stdin
            .write_all(&payload)
            .expect("the write end accepts the payload");
        drop(stdin);

        wait_for_probe(&mut child);
        let probe = read_probe(&dir.join("probe-output.txt"));
        let expected = payload.len().to_string();
        assert_eq!(
            probe.value("stdin_bytes"),
            Some(expected.as_str()),
            "the child reads the whole payload before EOF"
        );
    }

    /// Mark a standard handle inheritable so `Command` passes it through
    /// unchanged instead of duplicating it.
    #[cfg(windows)]
    fn make_inheritable(handle: std::os::windows::io::RawHandle) -> bool {
        use windows_sys::Win32::Foundation::{HANDLE, HANDLE_FLAG_INHERIT, SetHandleInformation};

        // SAFETY: `handle` is one of this process's live standard handles.
        unsafe {
            SetHandleInformation(handle as HANDLE, HANDLE_FLAG_INHERIT, HANDLE_FLAG_INHERIT) != 0
        }
    }

    #[cfg(windows)]
    fn get_std_handle(id: u32) -> std::os::windows::io::RawHandle {
        unsafe extern "system" {
            fn GetStdHandle(std_handle: u32) -> *mut core::ffi::c_void;
        }
        // SAFETY: GetStdHandle has no preconditions.
        unsafe { GetStdHandle(id) }
    }

    #[cfg(windows)]
    fn set_std_handle(id: u32, handle: std::os::windows::io::RawHandle) {
        unsafe extern "system" {
            fn SetStdHandle(std_handle: u32, handle: *mut core::ffi::c_void) -> i32;
        }
        // SAFETY: `handle` is a live handle for this process.
        unsafe {
            SetStdHandle(id, handle);
        }
    }

    #[cfg(windows)]
    #[test]
    fn terminate_child_kills_and_reaps() {
        let mut child = std::process::Command::new("cmd")
            .args(["/c", "ping", "-n", "30", "127.0.0.1"])
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .expect("spawn a long-lived child");

        terminate_child(&mut child);
        assert!(child_exited(&mut child), "the child is killed and reaped");
    }

    #[cfg(windows)]
    #[test]
    fn a_spawned_child_joins_the_host_job() {
        // A long-lived child so the assignment happens while it is alive.
        let mut child = std::process::Command::new("cmd")
            .args(["/c", "ping", "-n", "30", "127.0.0.1"])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .expect("spawn a long-lived child");
        let result = keep_child_on_host_exit(&child);
        drop(child.kill());
        drop(child.wait());
        result.expect("the child should join the host job");
    }

    #[test]
    fn splits_quoted_paths_and_arguments() {
        let tokens =
            split_command_line(r#""C:\Program Files\sidecar.exe" --verbose "a b""#).expect("split");
        assert_eq!(
            tokens,
            vec![
                r"C:\Program Files\sidecar.exe".to_owned(),
                "--verbose".to_owned(),
                "a b".to_owned()
            ]
        );
    }

    #[test]
    fn splits_a_bare_program() {
        assert_eq!(
            split_command_line("sidecar.exe").expect("split"),
            vec!["sidecar.exe"]
        );
    }

    #[test]
    fn parse_absolute_rejects_a_relative_or_bare_program() {
        for raw in [
            r"relative\provider.exe --flag",
            "provider.exe",
            "C:provider.exe",
            r"C:relative\provider.exe",
        ] {
            assert!(
                matches!(
                    CommandSpec::parse_absolute(raw),
                    Err(PlatformError::ProgramNotAbsolute { .. })
                ),
                "{raw}"
            );
        }
    }

    #[test]
    fn parse_absolute_accepts_an_existing_absolute_program() {
        let program = std::env::current_exe().expect("current executable path");
        let raw = format!("\"{}\" --flag value", program.display());
        let spec = CommandSpec::parse_absolute(&raw).expect("absolute spec");
        assert_eq!(spec.program, program);
        assert_eq!(spec.args, vec!["--flag".to_owned(), "value".to_owned()]);
    }

    #[test]
    fn ansi_round_trip_preserves_ascii() {
        let encoded = encode_ansi("DSN=mock;UID=user;");
        assert_eq!(decode_ansi(&encoded), "DSN=mock;UID=user;");
    }

    #[cfg(windows)]
    #[test]
    fn ansi_uses_the_active_code_page() {
        use windows_sys::Win32::Globalization::GetACP;

        // 0xE9 is `é` in Windows-1252, the code page used by the CI runner and
        // most en-US systems. Other code pages are not asserted here.
        // SAFETY: GetACP has no preconditions.
        if unsafe { GetACP() } != 1252 {
            return;
        }
        assert_eq!(decode_ansi(&[b'c', b'a', b'f', 0xE9]), "café");
        assert_eq!(encode_ansi("café"), vec![b'c', b'a', b'f', 0xE9]);
    }

    #[cfg(windows)]
    #[test]
    fn strict_decode_rejects_invalid_cp_acp() {
        use windows_sys::Win32::Globalization::{CP_UTF8, GetACP};

        // CP1252 defines every byte, so the error path is exercised through
        // the code-page-parameterized core with UTF-8 and an invalid byte.
        assert!(decode_code_page_strict(CP_UTF8, &[0xFF]).is_none());
        assert_eq!(
            decode_code_page_strict(CP_UTF8, "café".as_bytes()).as_deref(),
            Some("café")
        );

        // SAFETY: GetACP has no preconditions.
        if unsafe { GetACP() } == 1252 {
            assert_eq!(
                decode_ansi_strict(&[b'c', b'a', b'f', 0xE9]).as_deref(),
                Some("café")
            );
        }
    }

    #[cfg(windows)]
    #[test]
    fn dropping_a_presenter_calls_dismiss() {
        use std::sync::Arc;
        use std::sync::atomic::{AtomicBool, Ordering};

        let mut presenter = device_prompt::Presenter::new();
        let probe = Arc::new(AtomicBool::new(false));
        presenter.set_dismiss_probe(Arc::clone(&probe));
        drop(presenter);
        assert!(
            probe.load(Ordering::SeqCst),
            "Drop for Presenter must call dismiss so the prompt thread can exit"
        );
    }

    #[cfg(windows)]
    #[test]
    fn present_then_dismiss_joins_the_prompt_thread() {
        use std::time::{Duration, Instant};

        let presenter = device_prompt::Presenter::with_body_for_test(|release| {
            release
                .recv_timeout(Duration::from_secs(2))
                .expect("dismiss releases the prompt body");
        });
        presenter.present("text", "caption").expect("present");
        let start = Instant::now();
        presenter.dismiss();
        assert!(
            start.elapsed() < Duration::from_secs(1),
            "dismiss joins the prompt thread under one second"
        );
    }

    #[cfg(windows)]
    #[test]
    fn presenting_pins_the_module_before_the_thread_starts() {
        use std::time::Duration;

        let presenter = device_prompt::Presenter::with_body_for_test(|release| {
            release.recv_timeout(Duration::from_secs(2)).unwrap_or(());
        });
        presenter.present("text", "caption").expect("present");
        assert!(
            pinned_sites() & (1 << PinSite::Presenter as u32) != 0,
            "present pins this module before the first prompt thread starts"
        );
        presenter.dismiss();
    }
}
