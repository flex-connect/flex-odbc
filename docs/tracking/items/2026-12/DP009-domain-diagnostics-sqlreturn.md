---
id: DP009-domain-diagnostics-sqlreturn
kind: issue
state: resolved
status_text: resolved (2026-12-30, task DP9, PR #1131; connect family; fetch/exec/common/array/bulk/descriptor/result_set follow-ups)
title: Domain code still posts diagnostics and returns `SQLRETURN` as a side effect
date: 2026-12-27
track: design-patterns
priority: medium
effort: L
rationale: Domain code still posts diagnostics and returns `SQLRETURN` as a side effect
evidence: `sdk/src/odbc/connect.rs`, `sdk/src/odbc/result_set.rs`, `sdk/src/odbc/ffi/`
action: Return `Result<T, OdbcError>` (or a small `ResolveError` for invalid handles) and let `finish` post the diagnostic.
source: docs/design-patterns/agreed-findings.md
plan: PT-22
updated: 2026-12-31
---

- **Evidence.** 35 `Result<_, SQLRETURN>` signatures in `sdk/src/odbc` at HEAD
  (Grok counted 40 at `17758d42`): `ffi/statement/fetch.rs` 13, `connect.rs`
  6, `ffi/common.rs` 5, `ffi/statement/exec.rs` 6, `array.rs` 2, `bulk.rs` 1,
  `descriptor.rs` 1, `result_set.rs` 1. Example: `connect.rs:987-997`
  `session_for_connect` calls `dbc.diags().set(failure.sql_state, ...)` and
  returns `Err(SQL_ERROR)`. `result_set.rs:1156` `get_data` takes
  `diags: &DiagSink` and returns `SQLRETURN` (31 direct `diags.set/push` calls
  in `result_set.rs`). Some are fine: `StmtCtx::resolve` (`ffi/common.rs:105-110`)
  returns `SQL_INVALID_HANDLE` with no diagnostic.
- **Pattern / anti-pattern.** Errors as side effects.
- **Problem.** `Err(SQLRETURN)` hides which diagnostic was posted. Callers
  cannot use `?` into `OdbcError`, and tests must read the sink to know the
  cause.
- **Smallest proposed fix.** Return `Result<T, OdbcError>` (or a small
  `ResolveError` for invalid handles) and let `finish` post the diagnostic.
- **Scope.** One reviewable PR per module family.
- **Status.** open. From the Grok review reconciliation (Grok 2026-12-24 M3);
  re-verified at HEAD `45489c17`.
- PR: #1131
- Resolved (2026-12-30, task DP9, PR #1131): converted the eight connect-family
  functions in `sdk/src/odbc/connect.rs` to `Result<_, OdbcError>`, moved
  diagnostic posting out of their bodies, and posted the converted errors at
  the caller boundary through `finish`/`finish_dbc`/`finish_session` with
  behavior preserved; `fetch`, `exec`, `common`, `array`, `bulk`, `descriptor`,
  and `result_set` remain follow-up tasks per the one-PR-per-family scope.
