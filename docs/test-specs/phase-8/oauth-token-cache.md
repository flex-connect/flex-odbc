# Protected OAuth2 token cache (Phase 8)

Tasks: `8-oauth-protected-cache-adr` (this frozen contract, lane 2) and
`8-oauth-protected-cache` (implementation, lane 1). The architect owns this
file; the coder implements against it and does not edit it.

Normative sources: ADR 0009 decision 6 (**Cache** and **Persistent cache
(protected store)**) and decision 10, the shared contract in `README.md`
(especially **`ProtectedTokenStore` seam**, **Redaction assertions**, and
**Determinism rules**), and the DPAPI pages cited below. The design in ADR 0009
decision 6 is frozen; this spec adds no behavior and weakens none.

There is no ODBC entrypoint and no SQL Server capture for this task.
`odbc-tester` baselines are not applicable: there is no `ScenarioDefinition`,
no `REQUIRED_SCENARIOS` change, no `function-baselines.json` /
`query-baselines.json` change, no `PENDING_REPLAY` entry, and no export-table
change. The oracle is the host tests named below. Persistence failure has no
SQLSTATE: ADR 0009 decision 6 makes it silent, so the ODBC reference introduces
nothing here.

## Reference digest

Verbatim from the pages below. Do not paraphrase.

- `CryptProtectData`: https://learn.microsoft.com/en-us/windows/win32/api/dpapi/nf-dpapi-cryptprotectdata
- `CryptUnprotectData`: https://learn.microsoft.com/en-us/windows/win32/api/dpapi/nf-dpapi-cryptunprotectdata

### Returns

Both functions:

> If the function succeeds, the function returns **TRUE**.
>
> If the function fails, it returns **FALSE**. For extended error information, call [GetLastError](...).

### Argument and behavior rules

`CryptProtectData`:

> Typically, only a user with logon credentials that match those of the user who encrypted the data can decrypt the data. In addition, decryption usually can only be done on the computer where the data was encrypted. However, a user with a roaming profile can decrypt the data from another computer on the network.

> The function creates a session key to perform the encryption. The session key is derived again when the data is to be decrypted.

> The function also adds a Message Authentication Code (MAC) (keyed integrity check) to the encrypted data to guard against data tampering.

> `pOptionalEntropy`: A pointer to a DATA_BLOB structure that contains a password or other additional entropy used to encrypt the data. The DATA_BLOB structure used in the encryption phase must also be used in the decryption phase.

> `pvReserved`: Reserved for future use and must be set to NULL.

> `CRYPTPROTECT_UI_FORBIDDEN`: This flag is used for remote situations where presenting a user interface (UI) is not an option. When this flag is set and a UI is specified for either the protect or unprotect operation, the operation fails and GetLastError returns the ERROR_PASSWORD_RESTRICTION code.

> `pDataOut`: ... When you have finished using the DATA_BLOB structure, free its pbData member by calling the LocalFree function.

`CryptUnprotectData`:

> The CryptUnprotectData function decrypts and does an integrity check of the data in a DATA_BLOB structure.

> The Message Authentication Code (MAC) hash added to the encrypted data is used to detect whether the encrypted data was altered in any way. However, the specific error code returned when tampering is detected may vary depending on the nature of the corruption. The function may return ERROR_INVALID_DATA, ERROR_INVALID_PARAMETER, or in some cases may succeed with corrupted output. Applications should not rely on a specific error code to detect data tampering. For robust tamper detection, consider implementing additional integrity checks at the application level.

> When you have finished using sensitive information, clear it from memory by calling the SecureZeroMemory function.

## Frozen contract

### Seam

`ProtectedTokenStore` in `sdk/src/oauth/protected_store.rs`:

```rust
pub(crate) trait ProtectedTokenStore {
    fn load(&self, key: &CacheKey, now: u64) -> Option<CacheEntry>;
    fn save(&self, key: &CacheKey, entry: &CacheEntry, now: u64);
    fn delete(&self, key: &CacheKey);
}
```

- Every method is best-effort and returns no error, and must not panic: every
  adapter failure, including an unexpected OS error, becomes a miss or a
  no-op, because a panic would surface through the FFI guard as a failed
  connect. A load failure is a miss; a save or delete failure is an ignored
  no-op. Persistence never fails a connect and posts no diagnostic.
- `now` is Unix seconds and is the same injected clock the cache uses for the
  60-second margin and the 30-day cap. `save` receives that same `now` and
  writes `last_written_at = now`; the store holds no clock of its own. Tests
  never sleep.
- Production is the DPAPI file adapter in `sdk/src/platform.rs`: user-scope
  `CryptProtectData` with `CRYPTPROTECT_UI_FORBIDDEN`, a fixed non-empty
  application entropy blob used for both phases, and atomic
  `MoveFileExW(MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH)` replacement
  through a unique temporary file in the same directory. Tests inject
  `ScriptedStore`, an in-memory store with call counters and per-operation
  fault injection.
- The cache calls `load` only after the in-memory tier misses, under the
  existing per-key single-flight. A loaded entry enters the in-memory tier and
  then follows the ordinary rules unchanged: reuse while
  `expires_at - now > 60`; refresh when expired or inside the margin and a
  refresh token exists; discard when expired with no refresh token. A
  successful acquisition or refresh of a persistable entry calls
  `save(key, entry, now)` with the caller's injected `now`; a plain memory or
  store reuse does not rewrite. A successful refresh in the reactive
  mid-session path (`auth-refresh-wire.md`) is a successful refresh of a
  persistable entry and rewrites the file, including a rotated refresh token.
  `invalid_grant` calls `delete` before the decision-6 fallback. These are the
  only cache-initiated calls to the seam; store-internal deletion during load
  validation and the write-time prune stays inside the adapter.
- The in-memory tier is bounded at `MAX_ENTRIES` (64), the same bound as the
  persistent store. On insert the entry with the smallest `expires_at` is
  evicted, never the entry just inserted, so an unknown or expired entry goes
  first and eviction runs the zeroizing `Drop`. Idle per-key flight locks are
  pruned on every acquisition; a flight a holder or waiter still holds is never
  removed, preserving single-flight. Behavior below the bound is unchanged, and
  the discovery metadata cache applies the same 64-entry bound, evicting the
  oldest `fetched_at`.

### Partitions and payload

- One file per partition key: `%LOCALAPPDATA%\flex-odbc\oauth2-token-cache\`
  with name `<lowercase hex of the 32-byte key>.bin`. The `CacheKey` digest is
  unchanged: a SHA-256 over issuer (or token endpoint), client id, scope, flow,
  the client SHA-256 secret hash when configured, and the application `UID`
  when supplied. The key exposes its non-secret flow through a
  `CacheKey::flow()` accessor; the store validates the payload's flow against
  `key.flow()`.
- The plaintext payload is exactly, in order, with no trailing bytes:
  an 8-byte tag `FXOTOK01`; the 32-byte partition key; a one-byte flow tag
  (`1` authorization_code, `2` device_code); u32-little-endian-length-prefixed
  UTF-8 `access_token`, `token_type`, `refresh_token`, and `scope`; then
  little-endian u64 `expires_at` and `last_written_at` (Unix seconds). A wrong
  tag, a bad flow byte, a short or truncated field, or a trailing byte is a
  miss and the file is deleted.
- After decryption the embedded key and flow must equal the recomputed key and
  `key.flow()`, the tag must be `FXOTOK01`, the payload must parse with no
  trailing bytes, and `token_type` must equal `Bearer` case-insensitively. Any
  failure is a miss and the file is deleted best effort, exactly as for an
  undecryptable file. A missing file is just a miss. A file copied under
  another key's name is therefore rejected, including a file for the same
  client and scope under a different flow. The observable contract is the
  miss, never a particular DPAPI error code (see the `CryptUnprotectData`
  remark above).
- `last_written_at` is set to the `now` passed to `save` on every successful
  write. `load` uses the decrypted payload's `last_written_at` as the
  authoritative 30-day check. The write-time directory scan uses the file
  last-write time (mtime, set by the atomic replace) for both its 30-day prune
  and its 64-entry oldest-first ordering; `load` never prunes the directory.

### Persist vs never persist

| Entry | Source | Persisted |
|---|---|---|
| Authorization-code token with non-empty `refresh_token` and known `expires_at` | code exchange | yes |
| Device-code token with non-empty `refresh_token` and known `expires_at` | token poll after authorization | yes |
| Client-credentials token (re-acquirable without interaction) | client credentials | never |
| Any flow with no or empty `refresh_token` | any | never |
| Any flow with unknown expiry (no `expires_in`, `expires_at == 0`) | any | never |
| In-flight device authorization (`device_code`, `user_code`, before a token) | device authorization | never |
| `AccessToken` | static | never |
| `ApiKey` | static | never |
| `PWD`, Basic, UID-only | static | never |
| Explicit `OAuth2AccessToken` | static | never |
| Client secret, `code_verifier`, `state`, `UID` text, issuer text | any | never (not payload fields) |

A literal token is never cached at either tier. An entry
that fails the positive row is kept in memory where the in-memory rules allow
it (for example a client-credentials token is still reused for 60 seconds) but
is never written.

### Invalidation, eviction, and failure

- `invalid_grant` on a refresh deletes the persisted file and evicts the
  in-memory entry before the decision-6 fallback. A `28000` from the sidecar or
  data source after a successful acquisition leaves both tiers unchanged.
- Load deletes a file whose `last_written_at` is at or past 30 days
  (`now - last_written_at >= 30 * 86400`). A 30-day-old entry that is merely
  reused from memory is not rewritten and is deleted the next time it is read
  from the store.
- Any store failure degrades to the in-memory tier: an unresolved
  `LocalAppData`, denied directory creation or ACL, a protect/unprotect
  failure, a locked, missing, or corrupt file, disk full, a read-only profile,
  or no DPAPI. The connect still succeeds with the acquired token and no
  diagnostic is posted. Denying write access is the operational opt-out.
- `FLEX_ODBC_OAUTH_CACHE_ROOT`, when set to a non-empty value, replaces the
  `%LOCALAPPDATA%` root. Empty or unset means production, the same convention
  as `FLEX_ODBC_ODBCINST_ROOT`.
- There is no cross-process lock. Each process may load and refresh. With
  refresh-token rotation the loser receives `invalid_grant` and follows the
  decision-6 fallback.

### Threat model (frozen, from ADR 0009 decision 6)

Protected: another local user without the user's DPAPI master key; an offline
disk or backup copy of the ciphertext on another account or machine, unless
the master key is included or roamed; casual file inspection; logs and
diagnostics, which never contain a token.

Not protected: any process in the same user's security context, including
malware, a debugger, and the application itself, which can call
`CryptUnprotectData`; an administrator who extracts the master key; a
compromised authorization server. A redirected `LocalAppData` or roaming DPAPI
master keys make the ciphertext decryptable on another machine for the same
user; a backup containing the master key recovers the tokens. A manipulated
system clock can extend the apparent cache lifetime but not an access token's
validity at the data source. This section is documentation; no test asserts
these properties.

## Required tests

All names are frozen. Tests use a throwaway directory and an injected clock;
no test sleeps. Tests that mutate `FLEX_ODBC_OAUTH_CACHE_ROOT` run with
`--test-threads=1`.

### Unit (`sdk/src/oauth/protected_store.rs`, `sdk/src/oauth/cache.rs`, `sdk/src/platform.rs`)

| Test | Contract |
|---|---|
| `save_and_load_round_trips_a_persistable_entry` | An authorization-code entry with refresh token and expiry saved under a throwaway root loads under the same key and `now` with equal token, type, expiry, refresh token, scope, and flow. |
| `authorization_code_and_device_code_entries_with_refresh_and_expiry_are_persisted` | Both persistable rows write one file each under `<hex>.bin`. |
| `load_is_consulted_only_on_an_in_memory_miss` | A warm in-memory hit performs zero store loads; a fresh `TokenCache` over the same store performs one load and returns the entry. |
| `client_credentials_is_never_persisted` | A successful client-credentials acquisition writes no file and calls no `save`. |
| `entry_without_a_refresh_token_is_never_persisted` | A code-flow entry with an empty or absent refresh token writes no file. |
| `unknown_expiry_is_never_persisted` | A code-flow entry with `expires_at == 0` writes no file. |
| `static_credential_families_are_never_persisted` | Bearer (`AccessToken`), API-key (`ApiKey`), PWD/Basic, UID-only, and explicit `OAuth2AccessToken` paths write no file. All of these are literal values. |
| `in_flight_device_code_is_never_persisted` | A device authorization before the token poll writes no file; only the acquired token with refresh and expiry is written. |
| `persisted_entry_is_not_loaded_under_a_different_partition_key` | Changing client id, scope, secret hash, `UID`, or flow yields a miss, so a different identity never reads the entry. |
| `renamed_file_or_embedded_key_mismatch_is_deleted_and_is_a_miss` | A valid file copied under another key's `<hex>.bin`, and a payload whose embedded key differs, both miss and delete. |
| `embedded_flow_mismatch_and_wrong_version_are_misses_and_deleted` | A payload with the other flow or a tag other than `FXOTOK01` misses and deletes. |
| `non_bearer_token_type_is_a_miss_and_is_deleted` | A decrypted payload with a non-`Bearer` type misses and deletes. |
| `corrupt_foreign_and_truncated_payloads_are_deleted_and_are_misses` | Random bytes, foreign ciphertext protected under a different entropy/key, and a truncated file each miss and delete; no specific DPAPI error code is asserted. |
| `loaded_entry_with_more_than_60_seconds_remaining_is_reused_across_a_restart` | A fresh cache over the store reuses at `expires_at - now = 61`; at exactly `60` it is not reused and takes the refresh path with the stored refresh token (every persistable entry has one). |
| `loaded_expired_entry_with_a_refresh_token_refreshes_and_rewrites_the_file` | Loading an entry past its expiry refreshes with the stored refresh token and writes the new token back. |
| `expired_entry_without_a_refresh_token_is_discarded` | An expired in-memory or scripted-store entry with no refresh token is discarded; persisted entries always carry one, so this is the in-memory rule. |
| `entry_at_30_days_is_deleted_on_load` | `now - last_written_at == 30 * 86400` deletes on load; one second less loads; assert the boundary. |
| `write_prunes_entries_past_30_days_and_the_oldest_beyond_64` | The test sets file mtimes explicitly; with 65 existing files, a write prunes past-30-day mtimes and reduces to the 64 newest by mtime; the oldest extra is gone. |
| `last_written_at_resets_on_every_successful_write` | An acquisition and a rotation each advance `last_written_at`, so an entry rewritten before 30 days survives. |
| `invalid_grant_deletes_the_persisted_and_in_memory_entries` | A refresh returning `invalid_grant` deletes the file and the memory entry before the fallback; with a permitted fresh flow the new entry is written, without one the connect is `28000` and the file is gone. |
| `post_acquisition_28000_leaves_both_tiers_unchanged` | A `28000` from the sidecar or data source after a successful acquisition leaves the file and the memory entry intact. |
| `refresh_token_rotation_rewrites_the_file` | A rotated `refresh_token` replaces the persisted token in the same atomic write; a later load refreshes with the new one. |
| `cross_process_rotation_loser_gets_invalid_grant_and_deletes` | Two cache instances over one scripted store share a key; A rotates, B's stale refresh receives `invalid_grant` and deletes, then follows the fallback. Simulates two processes; no real cross-process lock. |
| `store_load_failure_is_an_in_memory_miss` | A `load` fault or a missing/corrupt root yields a miss and a normal fresh acquisition. |
| `store_save_and_delete_failures_are_ignored` | Faulted `save` and `delete` return the acquired token, leave the connect successful, and post no diagnostic. |
| `connect_succeeds_when_the_cache_root_is_unusable` | `FLEX_ODBC_OAUTH_CACHE_ROOT` pointing at a regular file, or at a directory whose ACL denies writes to the current user, still connects, with no diagnostic. |
| `cache_root_override_takes_precedence_and_empty_is_unset` | A `cache_root()` path-resolution helper returns the non-empty override when set and the `%LOCALAPPDATA%` default when empty; the test asserts only the resolved path and never writes to the real profile. |
| `loaded_and_rejected_plaintext_is_zeroized` | A zeroize probe proves the loaded payload, a validation-rejected payload, the serialized plaintext buffer, and the `CryptUnprotectData` output buffer (before `LocalFree`) are cleared. |
| `sentinel_token_is_absent_from_debug_diagnostics_and_file_bytes` | A unique sentinel access and refresh token never appears in `CacheEntry`/`CacheKey`/`OAuth2Config` `Debug`, any diagnostic text, or the protected file bytes. |
| `dpapi_adapter_round_trips_under_a_throwaway_root` | The real `platform.rs` adapter under a temp `FLEX_ODBC_OAUTH_CACHE_ROOT` saves, loads, and deletes; the ciphertext bytes do not contain the sentinel; the directory is removed on cleanup. |

### SDK conformance (`test-harness/tests/oauth_flows.rs`)

The persistence is host-local, so these tests use the mock OIDC
`ScriptedTransport`, an in-process sidecar, and a temp cache root. No real
network, browser, or profile write.

| Test | Contract |
|---|---|
| `persisted_authorization_code_token_is_reused_after_an_in_memory_miss` | First connect persists; clearing the in-memory tier and connecting again reuses the file with no new token request or consent. |
| `persisted_token_refreshes_when_expired` | With the injected clock past expiry, a later connect sends `grant_type=refresh_token` and rewrites the file. |
| `reactive_refresh_rewrites_the_persisted_entry` | `auth-refresh` mock: a post-connect `28000` triggers the reactive refresh; the rotated refresh token and new access token are written back, and a later connect reuses the file. |
| `invalid_grant_deletes_the_persisted_entry_before_reacquiring` | The mock returns `invalid_grant`; the file is deleted before the fallback; NOPROMPT surfaces `28000`. |
| `unusable_cache_root_does_not_fail_connect` | A bad override still connects and posts no diagnostic. |
| `persisted_sentinel_token_is_absent_from_the_file_and_diagnostics` | End to end, a sentinel token is not in the ciphertext, any `SQLGetDiagRec` text, or the mock report. |

### ABI, wire, and cross-implementation

Not required. This task changes no DLL entrypoint, proto message, `PROTOCOL_VERSION`,
mock wire mode, or sample behavior. No ABI test, export-table entry, or
sidecar test is added unless the coder exposes a new public surface, in which
case the architect must amend this spec first.

All contract questions are resolved: ADR 0009 decision 6 and the README seam
section freeze the non-secret flow accessor on `CacheKey`, `save(..., now)`,
the `FXOTOK01` payload layout, deletion of an undecryptable file, and
persistence on a reactive mid-session refresh.

## Determinism

- No real network and no real TLS. The OAuth2 HTTP path is the in-process
  `ScriptedTransport` or the mock OIDC server; the store test uses the DPAPI
  adapter only under a temp override.
- No real user-profile writes in the default gate. Every test that exercises
  the file adapter sets `FLEX_ODBC_OAUTH_CACHE_ROOT` to a unique throwaway
  directory and removes it; seam tests use `ScriptedStore` and touch no disk.
- Time is injected; the 60-second margin, expiry, rotation, and the 30-day cap
  are tested without sleeping.
- Tests that mutate `FLEX_ODBC_OAUTH_CACHE_ROOT` or a process-global cache run
  with `--test-threads=1`; waits are bounded and short.

## Definition of done for the coder

- The `ProtectedTokenStore` seam, the DPAPI adapter in `sdk/src/platform.rs`,
  and the second-tier wiring in `TokenCache` exist, with all unit and SDK
  conformance tests above present and passing.
- No wire or proto change: `PROTOCOL_VERSION` stays 1, no new message, mock
  mode, or sample change. No ABI test is required and no export changes.
- No `test-data/expected/*`, baseline, or `REQUIRED_SCENARIOS` change.
- Gate (PowerShell): `cargo fmt --all -- --check`,
  `cargo clippy --workspace --all-targets -- -D warnings`, and
  `.\scripts\test.ps1`, with `--test-threads=1` for the cache-root and
  process-global tests. No `dotnet` capture and no `REQUIRED_SCENARIOS` step.
