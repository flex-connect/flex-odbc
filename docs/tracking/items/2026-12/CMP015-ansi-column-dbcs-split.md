---
id: CMP015-ansi-column-dbcs-split
kind: issue
state: resolved
status_text: resolved (2026-12-30, duplicate of CMP041-sqlgetdata-partial-reads-use-cp-acp-byte)
title: bound ANSI character columns can split a DBCS character.
date: 2026-12-27
track: compliance
priority: low
effort: L
rationale: bound ANSI character columns can split a DBCS character.
evidence: `sdk/src/odbc/result_set.rs`
action: no task; already tracked (resolved CMP041-sqlgetdata-partial-reads-use-cp-acp-byte); keep one-shot bound-column truncation unchanged
source: docs/compliance/agreed-findings.md
plan: PT-18
updated: 2026-12-30
---

- **Facts.** `write_bound_character` uses `capacity_bytes.min(encoded.len())`,
  a raw byte cut (`sdk/src/odbc/result_set.rs:1547-1578`), while
  `write_character` uses `ansi_part_boundary`.
- **Adjudication.** Already tracked. The reference is silent on multibyte
  truncation; `docs/deferred.md:4223-4238` and `:4110-4127` explicitly keep
  the one-shot bound-column truncation unchanged. This is an internal
  consistency issue, not a reference violation. No task.
- **Status (2026-12-26).** Still open / already tracked (Low); re-verified at
  `sdk/src/odbc/result_set.rs:2418-2425`.
- **Grok cross-reference (2026-12-27).** Grok 2026-12-24 Minor 1 (matched;
  still open).
- Resolved (2026-12-30, duplicate): the same finding is already tracked and
  resolved as `CMP041-sqlgetdata-partial-reads-use-cp-acp-byte`
  (`state: resolved`); the one-shot bound-column truncation stays unchanged by
  that decision. No separate work.
