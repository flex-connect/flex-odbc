---
id: CON001-oauth-shared-flight-mutex-io
kind: issue
state: resolved
status_text: resolved (2026-12-29, task feat-t1-oauth-flight-cancel, PR #1082)
title: OAuth shared-flight wait holds a per-key mutex across network/consent I/O and ignores cancel
date: 2026-12-27
track: concurrency
priority: medium
effort: M
rationale: OAuth shared-flight wait holds a per-key mutex across network/consent I/O and ignores cancel
evidence: `sdk/src/oauth`
action: Pass the caller's cancellation predicate into `TokenCache::acquire`/`refresh_rejected` and `DiscoveryCache::acquire`; wait on a condvar with a short timeout (or a `try_lock` loop) that checks the predicate and returns `AuthError::timeout` (HY008) when cancelled, leaving the leader running.
source: docs/concurrency/agreed-findings.md
plan: PT-29
updated: 2026-12-31
---

- **Evidence.** `sdk/src/oauth/cache.rs:234-235` (`TokenCache::acquire` locks
  the per-key `flight` mutex and holds it through `fresh()` at `:277`),
  `:304-305` (`refresh_rejected` locks it through `refresh()` at `:333`);
  `sdk/src/oauth/discovery.rs:169-175` (follower waits on `flight.done`);
  `sdk/src/odbc/auth/oauth_flow.rs:231-237` (no cancel predicate passed into
  `acquire`); `sdk/src/odbc/connect.rs:936` (cancel checked only after
  `acquire` returns); timeouts `sdk/src/oauth/config.rs:23,25`
  (`DEFAULT_INTERACTIVE_TIMEOUT_MS` 300,000 ms; `http_timeout` 30,000 ms).
- **Interleaving.** Thread A (connection A) calls `TokenCache::acquire` for key
  K and holds the per-key `flight` mutex across `fresh()`/`refresh()`
  (interactive browser/device consent, up to 300 s, or a network POST). Thread
  B (connection B, same key K) calls `acquire` and blocks at
  `flight.lock_recover()` (`cache.rs:235`). Thread C calls
  `SQLCancelHandle(SQL_HANDLE_DBC, dbc_B)`; `cancel_handle_impl`
  (`ffi/cancel.rs:95-108`) sees `in_connect`, `cancel_on` returns `NoOperation`
  (no sidecar request in flight), and `ConnectCancel::signal` sets B's
  `cancelled` flag and notifies B's condvar. B is blocked on a
  `std::sync::Mutex`, not that condvar, so it stays blocked until A releases
  the flight lock. Only then does `connect_forwarded_inner_result` check
  `cancel.is_cancelled()` at `connect.rs:936` and return HY008. The same class
  exists in `DiscoveryCache::acquire`: a follower waits on `flight.done`
  (`discovery.rs:169-175`) with no cancel check, bounded by `http_timeout`.
- **Consequence.** A cancelled connect can hang up to the leader's acquisition
  time (up to 300 s for interactive consent; 30 s for discovery) before
  returning HY008. A non-interactive connect (`allow_interactive=false`) can
  block behind another connection's interactive consent.
- **Problem.** The shared-flight wait is not cancellable; the caller's
  `ConnectCancel` is only checked inside the leader's closures and after
  `acquire` returns.
- **Smallest proposed fix.** Pass the caller's cancellation predicate into
  `TokenCache::acquire`/`refresh_rejected` and `DiscoveryCache::acquire`; wait
  on a condvar with a short timeout (or a `try_lock` loop) that checks the
  predicate and returns `AuthError::timeout` (HY008) when cancelled, leaving
  the leader running.
- **Scope.** One reviewable PR (`sdk/src/oauth/cache.rs`,
  `sdk/src/oauth/discovery.rs`, `sdk/src/odbc/auth/oauth_flow.rs`,
  `sdk/src/odbc/connect.rs`).
- **Status.** resolved.

- PR: #1082
- Resolved (2026-12-29, task feat-t1-oauth-flight-cancel): `TokenCache::acquire`/`refresh_rejected` wait for the per-key flight with a bounded `try_lock` loop and `DiscoveryCache::acquire` waits on `flight.done` with `wait_timeout_recover`; both check the caller's cancellation predicate and return `AuthError::timeout` (HY008) while the leader keeps running.

- Task: feat-t1-oauth-flight-cancel
