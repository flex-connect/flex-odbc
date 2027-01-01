---
id: CON006-descriptor-free-associate-race
kind: issue
state: wontfix
status_text: retired (2026-12-30, task T6, PR #1149) — not a valid ODBC client case
title: Descriptor free vs `SQLSetStmtAttr(APP_ROW_DESC/APP_PARAM_DESC)` associate race
date: 2026-12-27
track: concurrency
priority: low
effort: M
rationale: Descriptor free vs `SQLSetStmtAttr(APP_ROW_DESC/APP_PARAM_DESC)` associate race
evidence: `sdk/src/odbc/handles/registry.rs`, `sdk/src/odbc/ffi/statement/attributes.rs`
action: Serialize descriptor free and association under a per-connection descriptor lock (or re-check `is_live` under the association lock and have free take it).
source: docs/concurrency/agreed-findings.md
plan: PT-19
updated: 2026-12-31
---

- **Evidence.** `sdk/src/odbc/handles/registry.rs:369-379`;
  `sdk/src/odbc/ffi/statement/attributes.rs:601-634`;
  `sdk/src/odbc/handles/statement.rs:1237`.
- **Interleaving.** `SQLFreeHandle(DESC)` snapshots `dbc.statements()`, calls
  `stmt.dissociate_descriptor` for each (`registry.rs:370-376`), removes the
  descriptor from `dbc.descriptors()`, then removes the token from the
  registry (`:377-379`). A concurrent
  `SQLSetStmtAttr(STMT, SQL_ATTR_APP_ROW_DESC/APP_PARAM_DESC, desc)` resolves
  the descriptor (`DescCtx::resolve`, `attributes.rs:601-603`), checks
  kind/parent, and calls `associate_app_descriptor` at `:634` (stores without
  a live check, `statement.rs:1237`) after the dissociate loop but before the
  registry removal. The statement ends up associated with a descriptor whose
  handle is freed.
- **Consequence.** The statement keeps using the freed descriptor's settings;
  the application's descriptor handle is invalid. The descriptor Arc stays
  alive, so no use-after-free.
- **Problem.** Descriptor free and statement association are not serialized;
  the dissociate loop is a snapshot.
- **Smallest proposed fix.** Serialize descriptor free and association under a
  per-connection descriptor lock (or re-check `is_live` under the association
  lock and have free take it).
- **Scope.** One reviewable PR (`sdk/src/odbc/handles/registry.rs`,
  `sdk/src/odbc/handles/statement.rs`,
  `sdk/src/odbc/ffi/statement/attributes.rs`).
- **Status.** retired (2026-12-30, task T6) — not a valid ODBC client case.
  The only trigger is two threads calling
  `SQLSetStmtAttr(hstmt, SQL_ATTR_APP_ROW_DESC/APP_PARAM_DESC, hdesc)` and
  `SQLFreeHandle(SQL_HANDLE_DESC, hdesc)` concurrently on the same connection.
  ODBC clients serialize calls per connection except out-of-band
  `SQLCancel`/`SQLCancelHandle`; no single-threaded path reaches the race.
  PR #1149 closed.
- PR: #1149
