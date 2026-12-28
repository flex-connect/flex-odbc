---
id: DEF-2026-12-14-doc-audit-round-4-sample-test-harness-re
kind: def
state: resolved
status_text: resolved (2026-12-14, #608, #610)
title: Doc-audit round 4: sample/test-harness README drift (D77, D81)
date: 2026-12-14
track: docs
order: 102
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: docs
- Found by: document-audit round 4, while auditing docs against code at
  `9468c314`. Both files are outside this task's `touches`, so the edits are
  recorded here rather than applied.
- Observed and needed (doc-behind):
  - **D77** `test-harness/README.md:200-205` says the reduced Rust/C#/Java
    samples implement the three legacy cases and `:313-318` says the golden
    suite runs unchanged against C# and Java; `scripts/test.ps1:305-331` gives
    Rust and C# `--queries --case customer_types` only (no `--replay`) and Java
    `--replay --queries --parameters` over the full eight cases. State that
    Rust/C# implement `customer_types` and run the query tier, while Java runs
    the eight cases and the replay wave.
  - **D81** `samples/rust-sample/README.md:120-122` says `test.ps1` runs
    `--replay --queries` against the C# and Java samples; `scripts/test.ps1:326-327`
    shows C# is queries-only and Java runs `--replay --queries --parameters`.
    Edit to: "runs the lifecycle and `--queries --case customer_types` against
    this one, `--queries --case customer_types` against the C# starter, and
    `--replay --queries --parameters` against Java."
- Expected: apply in a docs change that includes `test-harness/` and `samples/`.
- Needed: none blocking; operator or a follow-up docs task.
- Resolution: the intake queued both as `doc-d77-harness-readme-sample-waves`
  (#608) and `doc-d81-rust-sample-readme-invocations` (#610).
