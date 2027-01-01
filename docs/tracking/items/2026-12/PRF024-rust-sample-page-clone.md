---
id: PRF024-rust-sample-page-clone
kind: issue
state: resolved
status_text: resolved (2026-12-28, task refactor-p24-rust-sample-rowcount, PR #1009)
title: The Rust sample clones each page into `buffered`.
date: 2026-12-27
track: performance
priority: low
effort: M
rationale: The Rust sample clones each page into `buffered`.
evidence: `samples/rust-sample/src/model/row_cursor.rs`
action: store the row count instead of cloning the page.
source: docs/performance/agreed-findings.md
plan: PT-24
updated: 2026-12-28
---

- **Category:** fetch and conversion allocations / samples. **Owning area:**
  `samples/rust-sample/src/model/row_cursor.rs`.
- **Source:** Grok review reconciliation (2026-12-27), Grok Minor 8.
- **Measurement:** no phase; sample code.
- **Code evidence:** `self.buffered = page.clone()`
  (`samples/rust-sample/src/model/row_cursor.rs:85`) and
  `self.buffered = result.clone()` (`:145`); `buffered` is only read for its
  length (`:52-53`).
- **Problem:** the sample clones every page into `buffered` only to report the
  buffered row count.
- **Smallest fix:** store the row count instead of cloning the page.
- **Expected effect:** remove one page clone per page in the sample.
- **Acceptance metric:** sample unit test; no wire change.
- **One-PR scope:** `samples/rust-sample/src/model/row_cursor.rs`.
- **Constraint:** sample behavior; no wire change.
- Resolved (2026-12-28, task refactor-p24-rust-sample-rowcount, PR #1009): removed the Rust sample per-page clone.
