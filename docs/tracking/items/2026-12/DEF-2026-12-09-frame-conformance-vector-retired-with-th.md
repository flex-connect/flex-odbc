---
id: DEF-2026-12-09-frame-conformance-vector-retired-with-th
kind: def
state: resolved
status_text: resolved
title: Frame conformance vector retired with the pipe
date: 2026-12-09
track: docs
order: 183
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: docs
- Found by: architect, while landing `7-grpc-only-slice4-flip` (Phase 7)
- Observed: slice 4 removes the pipe codec, so
  `test-data/frame-conformance-vector.json` and
  `docs/test-specs/phase-7/frame-conformance-vector.md` were deleted with the
  host and sample `FrameCodec` implementations and their tests.
- Expected: ADR 0007 remains the historical record of the pipe wire; no
  current-facing surface references a frame vector.
- Needed: none. Slice 5 removes any remaining current-facing references.
