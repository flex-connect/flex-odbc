---
id: DEF-2026-12-01-sqlgetdata-partial-reads-use-cp-acp-byte
kind: def
state: resolved
status_text: resolved
title: SQLGetData partial reads use CP_ACP byte offsets
date: 2026-12-01
track: odbc
order: 401
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLGetData
- Found by: reviewer, while reviewing `SQLGetData` (Phase 2)
- Observed: read offsets index encoded CP_ACP bytes, so on a DBCS active code
  page a buffer boundary can split a two-byte character across calls and
  continue mid-character. The captures are ASCII.
- Expected: `SQLGetData` should not split characters; truncation is
  character-aware for character data.
- Resolved: the ANSI `SQL_C_CHAR` part read now copies the longest whole
  character prefix that fits in `BufferLength - 1` bytes and resumes on that
  boundary, with `IsDBCSLeadByteEx(CP_ACP, _)` as the active-code-page
  predicate. The reference defines truncation in bytes and is silent on
  multibyte boundaries; the capture machine's active code page (1252) cannot
  exercise a DBCS split, so the rule is the task decision pinned by
  `docs/test-specs/phase-2/sql-get-data.md` and deterministic unit tests with a
  synthetic lead-byte predicate. `SQL_C_WCHAR` pair safety and the one-shot
  bound-column truncation are unchanged. No baseline or replay change.
