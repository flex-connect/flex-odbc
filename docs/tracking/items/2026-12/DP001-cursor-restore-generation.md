---
id: DP001-cursor-restore-generation
kind: issue
state: resolved
status_text: resolved (2026-12-28, task refactor-dp1-cursor-generation, PR #1031)
title: Cursor checkout/restore has no generation, so `restore_cursor` can resurrect a closed cursor or overwrite a concurrent state change
date: 2026-12-27
track: design-patterns
priority: medium
effort: M
rationale: Cursor checkout/restore has no generation, so `restore_cursor` can resurrect a closed cursor or overwrite a concurrent state change
evidence: `sdk/src/odbc/handles/statement.rs`, `sdk/src/odbc/ffi/statement/fetch.rs`
action: Add a `generation: u64` to `StmtState` (incremented on every transition), return it from `take_cursor`, and have `restore_cursor` restore only when the generation matches; otherwise drop the cursor.
source: docs/design-patterns/agreed-findings.md
plan: PT-08
updated: 2026-12-28
---

- **Evidence.** `take_cursor` 7 lines (`sdk/src/odbc/handles/statement.rs:1041-1047`),
  `restore_cursor` 29 lines (`:1050-1078`), `CursorGuard` 33 lines
  (`sdk/src/odbc/ffi/statement/fetch.rs:1430-1462`); `StmtState` has no
  generation field (`statement.rs:629-648`). `CursorGuard` is held across fetch
  I/O (`fetch.rs:1486-1522`), while `close_cursor`/`reset_execution`
  (`statement.rs:1272-1278,1791-1797`) and `mark_prepared` (`:1753-1755`) do
  not know a cursor is checked out.
- **Pattern / anti-pattern.** Checkout/restore without a version.
- **Problem.** `take_cursor` removes the `ResultSet` from `StmtState`;
  `restore_cursor` re-installs it by matching the current state. The `Prepared`
  and `Allocated` arms (`:1060-1075`) convert those states back to `Executed`
  when `cursor` is `Some`, so a state change made while the cursor was checked
  out (a concurrent `SQLCloseCursor`/`SQLPrepare`/`SQLFreeStmt`, or a panic
  path) is overwritten and a closed cursor can be resurrected. No generation is
  captured at checkout, so `restore_cursor` cannot tell whether the state it is
  restoring into is the one it took from.
- **Smallest proposed fix.** Add a `generation: u64` to `StmtState`
  (incremented on every transition), return it from `take_cursor`, and have
  `restore_cursor` restore only when the generation matches; otherwise drop the
  cursor.
- **Scope.** One reviewable PR.
- **Status.** open.
- Resolved (2026-12-28, task refactor-dp1-cursor-generation, PR #1031): added a
  generation to `StmtState`; `take_cursor` returns it and `restore_cursor`
  restores only on a match, otherwise dropping the cursor.
- **Grok cross-reference (2026-12-27).** Grok 2026-12-24 M8 (matched; same
  finding, Medium in Grok's scale). Grok cites `handles/statement.rs:908-941`
  and `ffi/statement/fetch.rs:1224-1255` at `17758d42`; at HEAD the sites are
  `statement.rs:1041-1078` and `fetch.rs:1430-1462`.
