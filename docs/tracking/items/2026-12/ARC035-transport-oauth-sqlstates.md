---
id: ARC035-transport-oauth-sqlstates
kind: grooming
state: resolved
status_text: resolved (2026-12-28, task refactor-g1-1-sqlstate-layer, PR #1007)
title: transport runs OAuth and creates SQLSTATEs
date: 2026-12-27
track: architecture
priority: low
effort: S
rationale: transport runs OAuth and creates SQLSTATEs
evidence: `sdk/src/sidecar.rs:25` imports `odbc::auth`; `:323` `request_with_refresh`; `:347` `refresh_oauth2`; `:350,355,364,396,408,423,436,439` SQLSTATE literals; `:332` `body.clone()` precedes the refresh check at `:333`. `sdk/src/session.rs:192-206` (`HYC00`/`08001`), `:484-503` (`HY000`).
action: `Sidecar` speaks envelopes only; move refresh/retry to `odbc::auth::RetryPolicy` called from `Environment::request_with_refresh`; clone only when `refresh.is_some() && supports_auth_refresh()`; move SQLSTATE creation to the ODBC layer. Tasked with 3.3.
source: docs/architecture/agreed-findings.md
plan: PT-17
updated: 2026-12-28
---

- Defect: `Sidecar::request_with_refresh` owns the OAuth refresh/retry loop and
  synthesizes ODBC SQLSTATEs; `CancelOutcome::sql_state` does the same in
  `session.rs`. Every data request pays a `request::Body` clone even without a
  refresh context.
- Evidence: `sdk/src/sidecar.rs:25` imports `odbc::auth`; `:323`
  `request_with_refresh`; `:347` `refresh_oauth2`; `:350,355,364,396,408,423,436,439`
  SQLSTATE literals; `:332` `body.clone()` precedes the refresh check at `:333`.
  `sdk/src/session.rs:192-206` (`HYC00`/`08001`), `:484-503` (`HY000`).
- Scope expansion: the layering defect is in `session.rs` too, not only
  `sidecar.rs`; the refresh path re-arms the deadline at `sidecar.rs:383,412,495`.
- Correction: no behaviour defect; the review's medium is low. The review's
  "the DBC branch avoids this" claim is false and is corrected under ARC048.
- Fix shape: `Sidecar` speaks envelopes only; move refresh/retry to
  `odbc::auth::RetryPolicy` called from `Environment::request_with_refresh`;
  clone only when `refresh.is_some() && supports_auth_refresh()`; move SQLSTATE
  creation to the ODBC layer. Tasked with 3.3.
- Grok 2026-12-23: Minor 5 (matched; residual `sdk/src/ipc/grpc.rs:717-721`
  `CallGuard` records `HY000` for a panicked call task, and the guard test at
  `sdk/src/sidecar.rs:3040-3062` scans only `sidecar.rs` and `session.rs`).
- Resolved (2026-12-28, task refactor-g1-1-sqlstate-layer, PR #1007): moved the transport-level failure mapping to the ODBC layer.
