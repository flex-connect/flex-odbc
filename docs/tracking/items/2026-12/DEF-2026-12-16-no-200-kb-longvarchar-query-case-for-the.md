---
id: DEF-2026-12-16-no-200-kb-longvarchar-query-case-for-the
kind: def
state: resolved
status_text: resolved (2026-12-21, longvarchar-200kb-fixture)
title: No 200 KB LONGVARCHAR query case for the Part 2 cross-impl tier
date: 2026-12-16
track: cross-cutting
order: 76
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: cross-cutting
- Found by: task-coder, while phase-10 wire evolution (Part 2).
- Observed: the fixture commit `bdeb9e2a` adds no `test-data/expected`
  query case with a large `LONGVARCHAR` value, so the Part 2 cross-impl row
  ("three samples run the query tier with a 200 KB `LONGVARCHAR` case") cannot
  run; the byte-bounded page and streaming behavior are proven by the perf P9
  LOB phase and the SDK conformance tiers instead.
- Expected: a tester-authored query case (200,000-byte `LONGVARCHAR`, streamed
  by all three samples) added by a new fixture commit.
- Needed: tester fixture revision; the coder does not edit the baseline.
- Resolved: `longvarchar-200kb-fixture` added the `longvarchar_200kb` query
  case (one 200,000-byte `SQL_LONGVARCHAR` cell, captured from SQL Server),
  mirrored it in the mock sidecar, and served it from the Rust, C#, and Java
  samples; the Part 2 cross-impl row now names the case. The capture's
  SQL Server `text`/`varchar(max)` spelling is tracked separately as
  `DEF-2026-12-21-longvarchar-200kb-capture-uses-text-type`.
