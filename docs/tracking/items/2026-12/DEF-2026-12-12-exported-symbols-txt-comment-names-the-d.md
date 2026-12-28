---
id: DEF-2026-12-12-exported-symbols-txt-comment-names-the-d
kind: def
state: resolved
status_text: resolved
title: `exported-symbols.txt` comment names the deleted ABI test file
date: 2026-12-12
track: docs
order: 122
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: docs
- Found by: architecture-evaluator, while `7-architecture-audit-round`
- Observed: `sdk/abi-tests/exported-symbols.txt:8` says
  `sdk/abi-tests/tests/exports.rs` reads the file, but F6 split that file into
  nine domain test files under `sdk/abi-tests/tests/`.
- Expected: the comment names the current consumers or no file.
- Needed: a one-line comment fix in a normal docs PR.
- Resolved 2026-12-12 by fix/exported-symbols-comment: the comment now names
  the real consumers (client-simulator, the ABI export table test,
  `scripts/test.ps1`, and `scripts/check-docs-export-surface.ps1`); no symbol,
  order, marker, or behavior changed.
