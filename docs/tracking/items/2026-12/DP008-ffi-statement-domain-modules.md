---
id: DP008-ffi-statement-domain-modules
kind: issue
state: resolved
status_text: resolved (2026-12-30, task DP8, PR #1127; fetch family; exec/set_pos/bulk follow-ups)
title: FFI statement modules still hold the statement domain; `fetch.rs` and `exec.rs` exceed 3,000 lines
date: 2026-12-27
track: design-patterns
priority: medium
effort: L
rationale: FFI statement modules still hold the statement domain; `fetch.rs` and `exec.rs` exceed 3,000 lines
evidence: `sdk/src/odbc/ffi/statement/`
action: Move the non-export logic into `odbc::stmt::{exec, fetch, set_pos, bulk}` that takes typed inputs and returns `Result<SqlOk, OdbcError>`; drive it with the existing `FakeSidecar` seam.
source: docs/design-patterns/agreed-findings.md
plan: PT-22
updated: 2026-12-31
---

- **Evidence.** `sdk/src/odbc/ffi/statement/`: `fetch.rs` 3,493 lines,
  `exec.rs` 3,260, `mod.rs` 2,767, `catalog.rs` 1,812, `bulk.rs` 1,699,
  `descriptor.rs` 1,233, `attributes.rs` 1,052, `array.rs` 624 (15,940 total).
  Domain logic sits in non-export functions such as `exec_direct`
  (`exec.rs:122`), `run_exec_direct` (`:413`), `run_execute` (`:1362`),
  `finish_data_at_execution` (`:1790`), `set_pos` (`fetch.rs:554`),
  `fetch_forward_only` (`:1467`), `fetch_rowset` (`:1974`), `fetch_static`
  (`:2174`), and `bulk_operations` (`bulk.rs:186`). There is no `odbc::stmt`
  domain module.
- **Pattern / anti-pattern.** Adapter that holds the domain.
- **Problem.** The file split (#803) cut merge conflicts, but the logic is
  still tied to raw pointers, `SQLRETURN`, and the global registry, so it
  cannot be unit-tested without the ABI. `fetch.rs` and `exec.rs` exceed the
  3,000-line budget and are grandfathered
  (`scripts/check-rs-line-budget.ps1`). This overlaps the "Accepted by design"
  entry for the file split (ADR 0003 §4 sub-domain split; ARC056); Grok's
  concern is domain placement, not file size.
- **Smallest proposed fix.** Move the non-export logic into
  `odbc::stmt::{exec, fetch, set_pos, bulk}` that takes typed inputs and
  returns `Result<SqlOk, OdbcError>`; drive it with the existing
  `FakeSidecar` seam.
- **Scope.** One reviewable PR per family.
- **Status.** open. From the Grok review reconciliation (Grok 2026-12-24 M1);
  re-verified at HEAD `45489c17`. Overlaps the Accepted by design entry; see
  Disputes.
- **Decision (2026-12-27):** real issue, needs a fix; kept open as a finding
  (not folded into the accepted file-split entry). **Status:** open —
  confirmed.
- PR: #1127
- Resolved (2026-12-30, task DP8, PR #1127): moved the fetch family
  (`fetch_rowset`, `fetch_forward_only`, `fetch_static`, `fetch_static_remote`,
  `serve_static_buffered_rows`, page requests, bound-row writes, and
  `FetchPlan`/`FetchContract`/`StaticFetch`) into `sdk/src/odbc/stmt/fetch.rs`
  with typed inputs and `Result<SqlOk, OdbcError>` outcomes, kept `SQLFetch`,
  `SQLFetchScroll`, and `SQLExtendedFetch` as thin FFI adapters, and added a
  `FakeSidecar` seam test; `exec`, `set_pos`, and `bulk` remain follow-up
  tasks per the one-PR-per-family scope.
