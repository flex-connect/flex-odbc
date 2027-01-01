---
id: CMP004-free-handle-dbc-connected-check
kind: issue
state: resolved
status_text: resolved (2026-12-30, duplicate of CI014-dm-diagnostics-and-cleanup-coverage-is-i)
title: SQLFreeHandle(DBC) does not check `connected`.
date: 2026-12-27
track: compliance
priority: low
effort: M
rationale: SQLFreeHandle(DBC) does not check `connected`.
evidence: `sdk/src/odbc/ffi/allocation.rs`
action: no task; already tracked (resolved CI014-dm-diagnostics-and-cleanup-coverage-is-i); host behavior stays as is
source: docs/compliance/agreed-findings.md
plan: PT-19
updated: 2026-12-30
---

- **Defect (fact).** The DBC arm checks only live statements and descriptors,
  then releases (`sdk/src/odbc/ffi/allocation.rs:110-131`;
  `handles/registry.rs:215-238`).
- **Adjudication.** Already recorded. The reference marks the
  before-`SQLDisconnect` `HY010` row `(DM)`, and `docs/deferred.md:2765-2788`
  records the accepted divergence: the direct host frees a childless connected
  DBC, the DM tier pins the DM's `HY010` with a `NOTE`, and "the host behavior
  stays as is".
- **Status (2026-12-26).** Still open / already tracked (Low); re-verified at
  `sdk/src/odbc/ffi/allocation.rs:199-219`. No task.
- **Grok cross-reference (2026-12-27).** Grok 2026-12-24 Minor 4 (matched;
  tracked).
- Resolved (2026-12-30, duplicate): the same finding is already tracked and
  resolved as `CI014-dm-diagnostics-and-cleanup-coverage-is-i`
  (`state: resolved`); the host behavior stays as is by that decision. No
  separate work.
