---
id: DEF-2026-12-07-es-number-still-permits-pasted-non-digit
kind: def
state: resolved
status_text: resolved (2026-12-10, task `6-setup-numeric-input`)
title: `ES_NUMBER` still permits pasted non-digits and blocks a leading minus
date: 2026-12-07
track: tooling
order: 248
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: tooling
- Found by: coder, while implementing `6-setup-dialog-property-controls`
- Observed: a numeric property renders as an `EDIT` with `ES_NUMBER`. Win32
  still permits pasting non-digits into that control, and `ES_NUMBER` blocks a
  leading minus, so a schema with a negative `min` cannot be entered as a
  negative value.
- Expected: `engine::validate_values` remains the authority for numeric input;
  a pasted or otherwise out-of-range value is rejected on submit with the
  matching `ProblemKind`, so the dialog never persists an invalid number.
- Resolved: the `Int` control drops `ES_NUMBER` and renders as a plain `EDIT`
  (`WS_BORDER | ES_AUTOHSCROLL`), so a leading minus can be typed. No
  `EN_CHANGE` handler or edit subclass is added; submit-time
  `engine::validate_values` stays the sole authority (`InvalidType` for a
  pasted non-integer, `OutOfBounds` outside a negative `min`/`max`), and
  `DialogModel::try_submit` returns `None` before the write path. Unit tests
  pin the style and the accept/reject cases. Landed in #345 (commit 124159e).
