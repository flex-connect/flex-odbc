---
id: DEF-2026-12-07-phase-5-function-specs-still-describe-th
kind: def
state: resolved
status_text: resolved (2026-12-10 docs sweep)
title: Phase 5 function specs still describe the removed `EXPORTED`
date: 2026-12-07
track: cross-cutting
order: 259
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: cross-cutting
- Found by: architect, while landing `5-export-check-bidirectional` (F7)
- Observed: the phase-5 per-function specs (for example
  `docs/test-specs/phase-5/wide-attributes.md` and the catalog specs) tell the
  coder to grow `EXPORTED` to a new `[&str; N]`. That array no longer exists;
  adding an entrypoint now adds one line to
  `sdk/abi-tests/exported-symbols.txt`, and the gates compare the actual table
  rather than a declared length.
- Expected: future coder briefs and specs name the shared list.
- Needed: updated the phase-4/phase-5 specs and coder instructions to name
  `sdk/abi-tests/exported-symbols.txt` and the actual-table comparison. No code
  change.
