---
id: PRF023-reference-samples-two-row-pages
kind: issue
state: resolved
status_text: resolved (2026-12-30, documented)
title: The reference samples cap pages at 2 rows.
date: 2026-12-27
track: performance
priority: low
effort: M
rationale: The reference samples cap pages at 2 rows.
evidence: `samples/rust-sample/src/model/page_policy.rs`
action: document the 2-row cap as a conformance fixture choice, or raise the sample default while keeping the fixture override.
source: docs/performance/agreed-findings.md
plan: PT-28
updated: 2026-12-30
---

- **Category:** benchmark coverage / samples. **Owning area:**
  `samples/rust-sample/src/model/page_policy.rs`.
- **Source:** Grok review reconciliation (2026-12-27), Grok Minor 7.
- **Measurement:** no phase; sample code.
- **Code evidence:** `PAGE_ROWS: usize = 2`
  (`samples/rust-sample/src/model/page_policy.rs:2`), used by
  `PagePolicy::page_size` in `samples/rust-sample/src/model/row_cursor.rs:70`
  and `:113`.
- **Problem:** this is a conformance fixture choice, but anyone who copies the
  sample as a sidecar template gets 250× more round trips than 500-row pages.
- **Smallest fix:** document the 2-row cap as a conformance fixture choice, or
  raise the sample default while keeping the fixture override.
- **Expected effect:** no host change; a template that does not mislead.
- **Acceptance metric:** docs-only or sample test; no wire change.
- **One-PR scope:** `samples/rust-sample/src/model/page_policy.rs` and its
  docs.
- **Constraint:** sample conformance fixtures; no wire change.
- **Decision (2026-12-27):** keep `PAGE_ROWS = 2` — intentional so small
  result sets exercise paging; document the 2-row cap as a conformance fixture
  choice. **Status:** decided — accepted by design (keep 2; document).
- Resolved (2026-12-30, documented): expanded the doc comment on `PAGE_ROWS`
  in `samples/rust-sample/src/model/page_policy.rs:1-8` to record the owner
  decision: the 2-row cap is an intentional conformance fixture choice so small
  result sets exercise paging; the host/protocol page size is 500 (`PAGE_SIZE`
  in `sdk/src/odbc_types.rs:335`, re-exported at `sdk/src/odbc/mod.rs:42`).
