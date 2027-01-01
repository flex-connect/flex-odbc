---
id: ARC031-cursor-guard-state-overwrite
kind: issue
state: resolved
status_text: resolved (2026-12-29, task F31, PR #1089)
title: `CursorGuard` takes the cursor out of `StmtState` and `restore_cursor` can overwrite a state change made during a fetch
date: 2026-12-27
track: architecture
priority: medium
effort: M
rationale: `CursorGuard` takes the cursor out of `StmtState` and `restore_cursor` can overwrite a state change made during a fetch
evidence: `sdk/src/odbc/ffi/statement/fetch.rs`, `sdk/src/odbc/handles/statement.rs`
action: add a `cursor_checked_out` flag (or an `Executing` state); make `restore_cursor` drop the cursor if the state changed while it was out.
source: docs/architecture/agreed-findings.md
plan: PT-08
updated: 2026-12-31
---

- Evidence:
  - `sdk/src/odbc/ffi/statement/fetch.rs:1430-1462` (`CursorGuard`) takes the
    cursor with `statement.take_cursor()` and returns it on drop with
    `statement.restore_cursor(...)`; callers at `:1184`, `:1264`, `:1321`,
    `:1486`, `:2186`, `:2765`, and `ffi/statement/bulk.rs:849`.
  - `sdk/src/odbc/handles/statement.rs:1017-1025` (`has_open_cursor`) is false
    while the cursor is out; `:1041-1047` (`take_cursor`) leaves `cursor: None`;
    `:1050-1078` (`restore_cursor`) writes the cursor back and can rebuild
    `Executed` from `Prepared` or `Allocated`.
  - `sdk/src/odbc/ffi/statement/mod.rs:285`, `:837-840`, `:1896-1899` also
    take/restore the cursor.
- Problem: taking the cursor out avoids holding the state lock across I/O,
  which is good, but while a fetch runs the statement looks like it has no open
  cursor. `restore_cursor` does not check whether another call changed the
  state in between; it can put the old cursor back into a `Prepared` or
  `Allocated` state. ODBC forbids most concurrent calls on one statement but
  allows `SQLCancel`/`SQLCancelHandle` from another thread; any path that
  changes statement state during a fetch can be overwritten by the restore.
  Today cancel does not change cursor state, so this is latent.
- Smallest fix: add a `cursor_checked_out` flag (or an `Executing` state); make
  `restore_cursor` drop the cursor if the state changed while it was out.
- Scope: one PR in `sdk/src/odbc/handles/statement.rs` and
  `sdk/src/odbc/ffi/statement/fetch.rs` plus a regression test; overlaps the
  DP021-statement-lifecycle-state-machine `StmtState` design debt and ARC079 cursor ownership.
- Decision (2026-12-27, owner): confirmed bug/latent race; no test covers
  execute → fetch with the cursor out → an ODBC function that checks the open
  cursor. Current `StmtState` is `Allocated`, `Prepared { query, columns }`,
  `Executed { origin, row_count, cursor: Option<ResultSet> }`, and
  `NeedData { prior, dae }` (`statement.rs:629-648`). Keep `Executed` as the
  post-execution state: it may or may not hold a cursor/result set (a query
  with no result has no cursor, and `SQLMoreResults` may close or open a
  cursor); do not add a separate `CursorOpen` state. Add an `Executing` state
  for an in-flight query (cancel is allowed only while the query is executing);
  optionally add a `Preparing` state so a prepare can be cancelled too. The
  statement owns the cursor and delegates; while a fetch has the cursor checked
  out, the statement stays in `Executed` (with a checked-out flag or
  equivalent) so `has_open_cursor` stays true and `restore_cursor` cannot
  overwrite a state change made during the fetch. Add a regression test:
  execute, fetch with the cursor out, call an ODBC function that checks the
  open cursor (e.g. `SQLPrepare`/`SQLExecute` → `24000`), plus a concurrent
  cancel case.
- Classification: concurrency / latent race (judgment call).
- Counter-round: accepted (medium, latent) from the Grok review reconciliation
  (Grok M4); re-verified at `b91f730c`.
- Status: open (medium, latent).
- PR: #1089
- Resolved (2026-12-29, task F31): `Executed` keeps a `cursor_checked_out` flag so `has_open_cursor` stays true during a fetch and `restore_cursor` restores only into the same generation and checked-out state; `Executing`/`Preparing` states gate active-phase calls to `HY010` while allowing `SQLCancel`; `clear_data_at_execution`/`advance_data_at_execution` leave a non-`NeedData` state and its generation untouched. Regression tests cover the checked-out cursor with `SQLPrepare`/`SQLExecute` `24000` and a concurrent cancel.
