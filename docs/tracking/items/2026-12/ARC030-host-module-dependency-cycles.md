---
id: ARC030-host-module-dependency-cycles
kind: issue
state: resolved
status_text: resolved (2026-12-30, task F30, PR #1121)
title: Host modules form production dependency cycles (`oauth`↔`odbc`, `platform`↔`oauth`, `launcher`↔`odbc`, `config`↔`odbc`/`setup_engine`, `trace`↔`odbc`)
date: 2026-12-27
track: architecture
priority: medium
effort: L
rationale: Host modules form production dependency cycles (`oauth`↔`odbc`, `platform`↔`oauth`, `launcher`↔`odbc`, `config`↔`odbc`/`setup_engine`, `trace`↔`odbc`)
evidence: `sdk/src/{oauth,odbc,platform,launcher,config,setup_engine,trace}`
action: move `AuthError`, `SqlDialect`, and the ODBC constants that `config`/`oauth`/`trace` need into neutral modules (next to `connstr`, `secret`, `error`); make `config` import `Schema` from `connstr` directly (`setup_engine/schema.rs:7` already re-exports it from there); give `launcher` a small callback trait instead of `Channel`.
source: docs/architecture/agreed-findings.md
plan: PT-16
updated: 2026-12-31
---

- Evidence (production code only):
  - `oauth` → `odbc`: `sdk/src/oauth/browser.rs:17`, `oauth/config.rs:18`,
    `oauth/device.rs:24`, `oauth/discovery.rs:19`, `oauth/http.rs:17`,
    `oauth/mod.rs:161`, `oauth/token.rs:20`, `oauth/cache.rs:26`,
    `oauth/interactive.rs:22`, `oauth/pkce.rs:20` import
    `crate::odbc::auth::AuthError` (and `odbc::SQLUSMALLINT`). `odbc` → `oauth`:
    `sdk/src/odbc/auth.rs:21-43`, `odbc/auth/oauth_flow.rs:13-19`,
    `odbc/auth/seams.rs:9-19`, `odbc/handles/connection.rs:12-13`.
  - `platform` → `oauth`: `sdk/src/platform/token_store.rs:18-19`,
    `platform/winhttp.rs:37`. `oauth` → `platform`: `oauth/browser.rs:30`,
    `oauth/cache.rs:202`, `oauth/device.rs:98`, `oauth/http.rs:1034`.
  - `launcher` → `odbc`: `sdk/src/launcher.rs:28` (`use crate::odbc::handles::Channel`).
    `odbc` → `launcher`: `odbc/handles/channel.rs:19`, `odbc/handles/env.rs:18`.
  - `config` → `odbc`: `sdk/src/config.rs:24-26`; `config` → `setup_engine`:
    `config.rs:28`. `setup_engine` → `config`: `setup_engine/engine.rs:23`;
    `setup_engine` → `odbc`: `setup_engine/engine.rs:1321`
    (`crate::odbc::sql_normalize::SqlDialect`).
  - `trace` → `odbc`: `sdk/src/trace.rs:24-25`. `odbc` → `trace`:
    `odbc/handles/channel.rs:512`, `odbc/ffi/allocation.rs:95`,
    `odbc/auth/echo.rs:759`.
- Problem: lower layers depend on the ODBC domain for error types, constants,
  and small enums, and the domain depends back on them. Modules cannot be
  understood, tested, or moved on their own; a change in `odbc` can ripple into
  `config`, `oauth`, and `trace`.
- Smallest fix: move `AuthError`, `SqlDialect`, and the ODBC constants that
  `config`/`oauth`/`trace` need into neutral modules (next to `connstr`,
  `secret`, `error`); make `config` import `Schema` from `connstr` directly
  (`setup_engine/schema.rs:7` already re-exports it from there); give
  `launcher` a small callback trait instead of `Channel`.
- Scope: one PR per cycle group, or one module-boundary PR; overlaps the
  existing `11-connstr-neutral`, `11-auth-split`, `11-platform-split`,
  `11-trace-facade`, and `11-adr-sidecar-client-seam` tasks (ARC057, ARC060, ARC061,
  ARC066, ARC085).
- Decision (2026-12-27, owner): still open; needs a follow-up task. The five
  named tasks are landed and closed and did not break the import cycles; queue
  a new module-boundary task (or one per cycle group) to move `AuthError`,
  `SqlDialect`, and the shared ODBC constants into neutral modules, make
  `config` import `Schema` from `connstr`, and give `launcher` a callback trait
  instead of `Channel`.
- Classification: module boundaries / dependency cycles (judgment call).
- Counter-round: accepted (medium) from the Grok review reconciliation (Grok
  M2); re-verified at `b91f730c`.
- Status: open (medium).
- PR: #1121
- Resolved (2026-12-30, task F30): moved the shared token-cache types into
  neutral `sdk/src/token_cache.rs` and the HTTP policy types into neutral
  `sdk/src/http_policy.rs` (re-exported at their old `oauth` paths), so
  `platform` no longer imports `oauth`; `oauth/config.rs` imports
  `ConnectionString` from `connstr`, so `oauth` no longer imports
  `setup_engine`. The production graph among the seven host modules is acyclic,
  pinned by `test-harness/tests/host_module_cycles.rs`.
