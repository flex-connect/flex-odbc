---
id: PRF021-static-cursor-row-double-clone
kind: issue
state: resolved
status_text: resolved (2026-12-30, task P21, PR #1113)
title: Static cursor rows are cloned twice per row.
date: 2026-12-27
track: performance
priority: medium
effort: M
rationale: Static cursor rows are cloned twice per row.
evidence: `sdk/src/odbc/result_set.rs`, `sdk/src/odbc/ffi/statement/fetch.rs`
action: change `RowsetStep::Row` to carry a borrowed row or an index for static cursors; copy only the first row of the rowset into `current`.
source: docs/performance/agreed-findings.md
plan: PT-14
updated: 2026-12-31
---

- **Category:** fetch and conversion allocations. **Owning area:**
  `sdk/src/odbc/result_set.rs` and `sdk/src/odbc/ffi/statement/fetch.rs`.
- **Source:** Grok review reconciliation (2026-12-27), Grok M3 (new in scope;
  static cursors landed after the Dec 16 review).
- **Measurement:** unmeasured / operator-run. No static-cursor phase exists
  (U-8).
- **Code evidence:** `take_positioned_row`
  (`sdk/src/odbc/result_set.rs:670-689`) clones the row from the page (`:678`)
  or from `current` (`:680`), then stores `self.current = Some(row.clone())`
  (`:684`); `next_rowset` calls it for `CursorType::Static` (`:870-883`). The
  returned row is moved into `state.first_row` only for the first row of the
  rowset (`sdk/src/odbc/ffi/statement/fetch.rs:2370-2372`, `:2492-2494`), so
  the copy stored in `current` by `take_positioned_row` is wasted for every
  row. Grok's cites at `1b7ff536` were `result_set.rs:601-616`, `:806-811` and
  `fetch.rs:2148-2149`, `:2271-2272`; the lines shifted. Forward-only
  `advance` already takes the row with `std::mem::take`
  (`result_set.rs:716`, P13).
- **Problem:** a static cursor must keep its page, so it cannot move rows out
  like forward-only does, but it clones each row twice per fetch.
- **Smallest fix:** change `RowsetStep::Row` to carry a borrowed row or an
  index for static cursors; copy only the first row of the rowset into
  `current`.
- **Expected effect:** remove one row clone per static-cursor row.
- **Acceptance metric:** a unit allocation-count test on the static rowset
  path, or a static-cursor phase (U-8) A/B; no wire change.
- **One-PR scope:** `sdk/src/odbc/result_set.rs` and
  `sdk/src/odbc/ffi/statement/fetch.rs`.
- **Constraint:** ADR 0010 decision 9 (only the rowset's first row is retained
  for `SQLGetData`); no wire change.

- PR: #1113
- Resolved (2026-12-30, task P21): Static `next_rowset` clones only the rowset's first row into `current` and returns later buffered rows as `RowSource::Buffered(page_index)`, read in place by the FFI without a second clone; no wire change.
