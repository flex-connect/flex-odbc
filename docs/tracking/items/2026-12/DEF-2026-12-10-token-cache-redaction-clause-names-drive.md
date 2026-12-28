---
id: DEF-2026-12-10-token-cache-redaction-clause-names-drive
kind: def
state: resolved
status_text: resolved (2026-12-11, task `7-token-cache-redaction-spec-type`)
title: Token-cache redaction clause names `DriverConfig`, which holds no OAuth2 tokens
date: 2026-12-10
track: docs
order: 162
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: docs
- Found by: task-coder, while closing an `task-reviewer` finding on task
  `8-oauth-protected-cache`
- Observed: `docs/test-specs/phase-8/oauth-token-cache.md` requires
  `sentinel_token_is_absent_from_debug_diagnostics_and_file_bytes` to assert
  `DriverConfig` `Debug`; `DriverConfig` (`sdk/src/config.rs`) carries only
  registry transport values, while OAuth2 access and refresh tokens live in
  `OAuth2Config` (`sdk/src/oauth/config.rs`). The test asserts the redaction of
  `CacheEntry`, `CacheKey`, and `OAuth2Config` `Debug` instead.
- Expected: the same redaction guarantee, applied to the type that actually
  carries the tokens; no behavior or SQLSTATE change.
- Needed: correct the frozen spec's type name when it is next touched; no code
  change.
- Resolved (2026-12-11, task `7-token-cache-redaction-spec-type`): the
  redaction clauses in `oauth-token-cache.md`, `README.md`,
  `auth-refresh-wire.md`, and `auth-wire.md` now name `OAuth2Config`, the
  type that carries the literal OAuth2 access and refresh tokens. The
  guarantee is unchanged; the landed test still asserts `CacheEntry`,
  `CacheKey`, and `OAuth2Config` `Debug`. Documentation-only.
