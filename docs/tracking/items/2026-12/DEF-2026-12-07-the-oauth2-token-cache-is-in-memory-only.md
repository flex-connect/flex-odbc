---
id: DEF-2026-12-07-the-oauth2-token-cache-is-in-memory-only
kind: def
state: resolved
status_text: resolved (2026-12-09, task `8-oauth-protected-cache-adr`)
title: The OAuth2 token cache is in-memory only
date: 2026-12-07
track: security
order: 238
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: security
- Found by: architect, while writing ADR 0009
- Observed: the landed v1 cache (`sdk/src/oauth/cache.rs`) is in-memory and
  process-global, partitioned by a SHA-256 key over the client identity and
  grant, with a 60-second reuse margin, single-flight, and refresh. It
  persists nothing; save-password and a protected store are not implemented
  (ADR 0005 already defers secret persistence).
- Expected: a persistent, protected cache would need a storage design and a
  threat model; v1 accepts one interactive consent per process lifetime.
- Resolved (2026-12-09, task `8-oauth-protected-cache-adr`): ADR 0009
  decision 6 (**Persistent cache (protected store)**) and
  `docs/test-specs/phase-8/oauth-token-cache.md` freeze a DPAPI per-user file
  store under `%LOCALAPPDATA%\flex-odbc\oauth2-token-cache\` as the
  second tier behind the unchanged in-memory cache. It persists only
  authorization-code and device-code entries that carry a refresh token and a
  known expiry; it never stores the client secret, `code_verifier`, `state`,
  `device_code`, or any static credential. The partition key is validated
  after decryption, entries are deleted at a 30-day cap or on `invalid_grant`,
  the directory is bounded at 64 entries, and any store failure degrades to
  the in-memory tier without failing the connect. Windows Credential Manager
  is rejected (blob size, user-visible entries, roaming) and "no persistence"
  is rejected (it forces consent every process). The
  `FLEX_ODBC_OAUTH_CACHE_ROOT` test/deployment override keeps the gate
  hermetic. Save-password and DSN secret persistence stay out under ADR 0013
  and ADR 0014.
- Needed: the lane-1 task `8-oauth-protected-cache` implements the store and
  its seam tests; no further design decision is required.
- Implemented (2026-12-10, task `8-oauth-protected-cache`): the DPAPI per-user
  file store, the persisted-field set, the partition-key validation, the
  30-day/64-entry eviction, `invalid_grant` deletion, the store-unavailable
  fallback, and the `FLEX_ODBC_OAUTH_CACHE_ROOT` override landed. The frozen
  spec's redaction clause named `DriverConfig`; the test asserts
  `OAuth2Config`, `CacheEntry`, and `CacheKey` instead (corrected in task
  `7-token-cache-redaction-spec-type`).
