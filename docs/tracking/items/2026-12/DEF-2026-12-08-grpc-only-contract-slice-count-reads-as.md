---
id: DEF-2026-12-08-grpc-only-contract-slice-count-reads-as
kind: def
state: resolved
status_text: resolved
title: gRPC-only contract slice count reads as four and as five
date: 2026-12-08
track: docs
order: 200
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: docs
- Found by: task-reviewer, while reviewing `7-grpc-only-slice1-contract`
  (Phase 7)
- Observed: the split entry above and ADR 0007's implementation status say
  "four slices"/"all four", counting only the implementation slices, while
  `docs/test-specs/phase-7/grpc-only-transport.md` §4 numbers five including the
  docs-only contract slice and says "slices 1–5".
- Expected: one count in the current-facing text.
- Needed: none. Slice 5 rewrites the current-facing wording; the frozen spec and
  ADR stay historical.
