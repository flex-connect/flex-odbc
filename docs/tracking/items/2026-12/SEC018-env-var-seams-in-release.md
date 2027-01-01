---
id: SEC018-env-var-seams-in-release
kind: grooming
state: wontfix
status_text: resolved (2026-12-30, documented seam)
title: env-var seams compiled into release
date: 2026-12-27
track: security
priority: low
effort: M
rationale: env-var seams compiled into release
evidence: Three path-moving variables, not two: `FLEX_ODBC_ODBCINST_ROOT` (`sdk/src/config.rs:35,275-283`), `FLEX_ODBC_OAUTH_CACHE_ROOT` (`sdk/src/platform.rs:49,139-156`), and `FLEX_ODBC_ODBCINI_ROOT` (`sdk/src/setup_engine/registry.rs:23,92-95`). `FLEX_ODBC_SCHEME_ROOT` was removed with the custom-scheme redirect removal (`8-remove-oauth-custom-scheme`, owner decision 2026-12-17).
action: No task (documented seam). Ledger note: `ODBCINI_ROOT` is broader than its ADR; a future consistency change. `FLEX_ODBC_SCHEME_ROOT` is removed with the custom-scheme redirect removal.
source: docs/security/agreed-findings.md
plan: PT-25
updated: 2026-12-30
---

- **Evidence.** Three path-moving variables, not two: `FLEX_ODBC_ODBCINST_ROOT`
  (`sdk/src/config.rs:35,275-283`), `FLEX_ODBC_OAUTH_CACHE_ROOT`
  (`sdk/src/platform.rs:49,139-156`), and `FLEX_ODBC_ODBCINI_ROOT`
  (`sdk/src/setup_engine/registry.rs:23,92-95`). `FLEX_ODBC_SCHEME_ROOT` was
  removed with the custom-scheme redirect removal
  (`8-remove-oauth-custom-scheme`, owner decision 2026-12-17).
- **Correction.** The code matches the documented deployment/test seam
  (ADR 0007:141, ADR 0021:86, CLAUDE.md; ADR 0005:234 calls `ODBCINI_ROOT`
  test-only). The cache-swap detail is refuted: DPAPI user-scope blobs
  cannot be decrypted by another user; only deletion/DoS is possible.
- **Disposition.** No task (documented seam). Ledger note: `ODBCINI_ROOT` is
  broader than its ADR; a future consistency change. `FLEX_ODBC_SCHEME_ROOT`
  is removed with the custom-scheme redirect removal.
- **Status update (2026-12-26): still open (documented seam).**
  `sdk/src/config.rs:36`; `sdk/src/platform/token_store.rs:25`;
  `sdk/src/setup_engine/registry.rs:23,92-95`; not `cfg(test)`-gated.
- **Grok cross-reference (2026-12-27).** Grok 2026-12-24 progress table §4.1
  and m1 (matched; still open documented seam).
- Resolved (2026-12-30, documented seam): the three path-moving variables
  (`FLEX_ODBC_ODBCINST_ROOT` at `sdk/src/config.rs:36`,
  `FLEX_ODBC_OAUTH_CACHE_ROOT` at `sdk/src/platform/token_store.rs:25`, and
  `FLEX_ODBC_ODBCINI_ROOT` at `sdk/src/setup_engine/registry.rs:23`) match the
  documented deployment/test seam (ADR 0007:141, ADR 0021:86, CLAUDE.md;
  ADR 0005:234 calls `ODBCINI_ROOT` test-only). The cache-swap detail is
  refuted: DPAPI user-scope blobs cannot be decrypted by another user; only
  deletion/DoS is possible. `FLEX_ODBC_SCHEME_ROOT` was removed with the
  custom-scheme redirect removal (owner decision 2026-12-17). Ledger note:
  `ODBCINI_ROOT` is broader than its ADR; a future consistency change. Closed
  as wontfix; no task.
