---
id: TST010-oauth-test-env-not-restored
kind: issue
state: resolved
status_text: resolved (2026-12-28, task Q10, PR #1047)
title: OAuth tests remove `FLEX_ODBC_OAUTH_CACHE_ROOT` without restoring
date: 2026-12-27
track: testing
priority: low
effort: M
rationale: OAuth tests remove `FLEX_ODBC_OAUTH_CACHE_ROOT` without restoring
evidence: `test-harness/tests/oauth_flows.rs`
action: Use `EnvGuard` or save/restore the prior value in `begin()`/`CacheRoot`/the direct `set_var`.
source: docs/testing/agreed-findings.md
plan: PT-30
updated: 2026-12-31
---

- **Evidence.** `test-harness/tests/oauth_flows.rs:96,154`
  (`remove_var(OAUTH_CACHE_ROOT)` on drop), `:111` and `:126` (direct
  `set_var`), `:2055` (direct `set_var` relying on `_seams` drop).
- **Claim vs proof.** `oauth_flows.rs` mutates `FLEX_ODBC_OAUTH_CACHE_ROOT` and
  removes it on drop; it does not save/restore a prior value.
- **Problem.** A pre-existing value (e.g., set by the developer or CI) is lost
  after the suite; `unusable_cache_root_does_not_fail_connect` sets the var
  directly at `:2055` and relies on `_seams` Drop to remove it.
- **Smallest proposed fix.** Use `EnvGuard` or save/restore the prior value in
  `begin()`/`CacheRoot`/the direct `set_var`.
- **Scope.** One reviewable PR (`test-harness/tests/oauth_flows.rs`).
- **Status.** open.
- PR: #1047
- Resolved (2026-12-28, task Q10): `Seams` and `CacheRoot` in
  `test-harness/tests/oauth_flows.rs` now save the prior
  `FLEX_ODBC_OAUTH_CACHE_ROOT` via `EnvGuard` and restore it on drop.
