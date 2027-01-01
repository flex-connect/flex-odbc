---
id: MEM010-fetch-diagnostic-cap-growth
kind: issue
state: resolved
status_text: resolved (2026-12-29, task M10, PR #1090)
title: A fetch raises the statement diagnostic cap to `fetch_record_cap`, up to 262,140 records; they stay until the next statement call.
date: 2026-12-27
track: memory
priority: medium
effort: M
rationale: A fetch raises the statement diagnostic cap to `fetch_record_cap`, up to 262,140 records; they stay until the next statement call.
evidence: `odbc/diag.rs`, `odbc/ffi/statement/fetch.rs`
action: Lower `MAX_FETCH_RECORDS` to a fixed cap (for example 1,024) and keep per-row status in the row status array, or reset the cap and drop records when the fetch returns. One file plus the fetch call.
source: docs/memory/agreed-findings.md
plan: PT-15, PT-25
updated: 2026-12-31
---

**Provenance.** Grok review reconciliation (2026-12-27), Grok M4 ("One fetch
can keep up to 262,140 diagnostic records on a statement"). Not present in the
2026-12-26 audit deliverable.

**Evidence (allocation/retention edge).** `MAX_FETCH_RECORDS =
MAX_ROW_ARRAY_SIZE * 4` = 262,140 (`sdk/src/odbc/diag.rs:22`);
`fetch_record_cap` clamps `rowset_size * (2 * bound_columns + 2)` to
`MAX_RECORDS..=MAX_FETCH_RECORDS` (`:26-30`). `SQLFetch`/`SQLFetchScroll`/
`SQLExtendedFetch` raise the statement sink cap to that value before the fetch
(`sdk/src/odbc/ffi/statement/fetch.rs:2141-2145`). `DiagSink::clear` resets
the cap to `MAX_RECORDS = 16` and drops records only at the start of the next
non-diagnostic statement call (`sdk/src/odbc/diag.rs:537-548`;
`sdk/src/odbc/ffi/statement/mod.rs:211-214`). Each message is capped at 4 KiB
(test `oversized_message_is_truncated_to_4_kib`, `diag.rs:1403`).

**Release edges.** Records drop on the next statement call's `clear`, on
statement free, and with the statement `Arc`; they are retained between the
fetch return and the next call.

**Proof status.** `code-path` — the cap raise, the retention window, and the
clear edge are read from control flow; no byte count asserted.

**Problem.** A 65,535-row rowset with a warning or error per row can retain up
to 262,140 diagnostic records on one statement until the next call.

**Smallest fix (one PR).** Lower `MAX_FETCH_RECORDS` to a fixed cap (for
example 1,024) and keep per-row status in the row status array, or reset the
cap and drop records when the fetch returns. One file plus the fetch call.

**Scope.** One reviewable PR. **Status:** open.

- PR: #1090
- Resolved (2026-12-29, task M10, PR #1090): `MAX_FETCH_RECORDS` is the fixed constant `1_024` (`sdk/src/odbc/diag.rs`), so `fetch_record_cap` clamps to `16..=1_024` and one fetch retains at most 1,024 diagnostic records until the next statement call; the formula, eviction rule, row-number ordering, and per-row status array are unchanged.
