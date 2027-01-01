---
id: PRF020-static-cursor-redundant-page
kind: issue
state: resolved
status_text: resolved (2026-12-28, task P20, PR #1070)
title: A static cursor requests a page on every fetch even when the rows are already buffered.
date: 2026-12-27
track: performance
priority: high
effort: S
rationale: A static cursor requests a page on every fetch even when the rows are already buffered.
evidence: `sdk/src/odbc/ffi/statement/fetch.rs`, `sdk/src/odbc/result_set.rs`
action: before requesting, check whether the needed rows are in the buffered page (`first_row <= start` and `start + rowset_size - 1 <= first_row + page.rows.len() - 1`, or the page ends the snapshot (`!has_more`)); serve from the page when covered and re-fetch only when the rowset leaves the page or after `SQLSetPos(SQL_REFRESH)`. Keep the snapshot rules in ADR 0010 decision 3.
source: docs/performance/agreed-findings.md
plan: PT-03
updated: 2026-12-31
---

- **Category:** round trips and batching. **Owning area:**
  `sdk/src/odbc/ffi/statement/fetch.rs` and `sdk/src/odbc/result_set.rs`.
- **Source:** Grok review reconciliation (2026-12-27), Grok H2 (new in scope;
  static cursors landed after the Dec 16 review).
- **Measurement:** unmeasured / operator-run. No static-cursor phase exists
  (U-8); Grok recommends adding a static-cursor scan phase and comparing
  rows/s and round trips per 1,000 rows against forward-only.
- **Code evidence:** `fetch_static_remote`
  (`sdk/src/odbc/ffi/statement/fetch.rs:2407`) loops on `needs_page`
  (`:2419-2424`) and calls `request_static_page` (`:2433`, defined at `:1767`)
  before reading any row; `needs_page` for `CursorType::Static` returns
  `Some(next)` whenever `contains_row(next)` is true
  (`sdk/src/odbc/result_set.rs:890-907`); `contains_row` only checks
  `absolute >= 1 && absolute <= self.last_result_row` (`:831-833`) and does not
  check whether the row is in `self.page`; only `host_local` result sets skip
  the request (`fetch.rs:2234-2244`). ADR 0010 decision 9 says the host retains
  one page (`docs/adr/0010-scroll-fetch.md:486-491`); ADR 0010 says the host
  requests the page starting at the resolved start row (`:303-306`). Grok's
  cites at `1b7ff536` were `fetch.rs:2185-2204`, `:1559-1581`, `:2020-2041`
  and `result_set.rs:821-836`, `:762-764`; the lines shifted.
- **Problem:** with `SQL_ATTR_ROW_ARRAY_SIZE = 1`, a static cursor does one
  round trip per row, and each reply carries up to 500 rows that are thrown
  away on the next fetch; a forward-only cursor does one round trip per 500
  rows. Scrolling back to a row still in the buffered page also costs a round
  trip. Each request also takes the session's only data slot (A-1/C1).
- **Smallest fix:** before requesting, check whether the needed rows are in the
  buffered page (`first_row <= start` and
  `start + rowset_size - 1 <= first_row + page.rows.len() - 1`, or the page
  ends the snapshot (`!has_more`)); serve from the page when covered and
  re-fetch only when the rowset leaves the page or after
  `SQLSetPos(SQL_REFRESH)`. Keep the snapshot rules in ADR 0010 decision 3.
- **Expected effect:** up to about 500× fewer round trips for a plain forward
  scan on a static cursor; no wire change.
- **Acceptance metric:** a static-cursor scan phase (P8 asked for
  block/positioned phases; U-8 records the missing capability) comparing
  rows/s and round trips per 1,000 rows against forward-only, plus the
  existing `mock.block.fetch`/`mock.block.fetch_scroll` phases staying within
  the 200% tolerance.
- **One-PR scope:** `sdk/src/odbc/ffi/statement/fetch.rs` and
  `sdk/src/odbc/result_set.rs`.
- **Constraint:** ADR 0010 decision 3 (snapshot rules) and decision 9 (one
  retained page); no wire change.
- PR: #1070
- Resolved (2026-12-28, task P20): A static cursor rowset is served from the buffered page, requesting a page only when the rowset leaves it or after `SQLSetPos(SQL_REFRESH)` moves the current row outside it.
