---
id: DEF-2026-12-16-sample-cursors-retain-the-whole-result-n
kind: def
state: resolved
status_text: resolved (2026-12-20, sample-cursors-page-provider)
title: Sample cursors retain the whole result, not one page
date: 2026-12-16
track: cross-cutting
order: 75
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: cross-cutting
- Found by: task-coder, while phase-10 wire evolution (Part 5).
- Observed: `samples/rust-sample/src/model/row_cursor.rs` (and the C# and Java
  cursors) hold the full `Vec<DataRow>` the backend built and clone one page
  out of it, so a sample's peak still includes every row of every open cursor.
  The host-side `Cursor::finish` does release its buffered page (implemented in
  this phase).
- Expected: `docs/test-specs/phase-10/wire-evolution.md` Part 5 asks the
  samples to keep at most one page (or a bounded lookahead) and re-fetch the
  next page from the backend.
- Needed: a backend page-provider seam per sample, so the cursor owns a query
  handle instead of the rows. Deferred because it changes the sample backend
  interface and its tests, and the fixture result sets are six rows; the host
  behavior and the query-tier rows are unaffected.
- Resolved: `sample-cursors-page-provider` landed the backend page-provider
  seam in the Rust, C#, and Java samples; each cursor owns a query handle and
  retains at most one page, re-fetching the next page from the backend.
