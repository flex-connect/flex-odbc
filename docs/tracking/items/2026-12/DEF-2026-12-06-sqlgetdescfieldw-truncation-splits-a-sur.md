---
id: DEF-2026-12-06-sqlgetdescfieldw-truncation-splits-a-sur
kind: def
state: resolved
status_text: resolved (follow the capture)
title: SQLGetDescFieldW truncation splits a surrogate pair
date: 2026-12-06
track: odbc
order: 290
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLGetDescField
- Found by: task-tester, while capturing `SQLGetDescFieldW` (Phase 5)
- Observed: `SQLGetDescFieldW` for an IRD `SQL_DESC_NAME` whose alias is
  `"😀ab"` (first code point U+1F600) with `BufferLength` 4 writes only the
  high surrogate: `get_desc_field_w_truncation_across_surrogate` returns
  `SQL_SUCCESS_WITH_INFO`/`01004` with `StringLengthPtr` 8 and text decoded as
  U+FFFD. The reference requires `01004` on truncation but says nothing about
  pair safety.
- Decision (architect): follow the capture. The reference is silent on
  surrogate boundaries, so the capture is the oracle, exactly as resolved for
  `SQLNativeSqlW` and `SQLGetCursorNameW`. The host copies
  `floor((BufferLength - 2) / 2)` whole units and mirrors the captured
  unit-boundary split even when the last unit is a lone high surrogate. The
  queue-goal "pair-safe" wording is superseded; the capture is unchanged and
  the scenario is a golden target with no `PENDING_REPLAY` entry.
- Needed: none.
