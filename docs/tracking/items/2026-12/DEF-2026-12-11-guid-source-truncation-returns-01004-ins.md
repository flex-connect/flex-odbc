---
id: DEF-2026-12-11-guid-source-truncation-returns-01004-ins
kind: def
state: resolved
status_text: resolved
title: GUID source truncation returns 01004 instead of 22003
date: 2026-12-11
track: odbc
order: 144
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLGetData
- Found by: reviewer, while reviewing the remaining SQL-to-C targets (Phase 2)
- Observed: `to_c.rs` converted a GUID source to `SQL_C_CHAR`/`SQL_C_WCHAR` with
  right truncation (`01004`) when `BufferLength < 37`, and to `SQL_C_BINARY`
  with `01004` when `BufferLength < 16`.
- Expected: the [SQL to C: GUID](https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/sql-to-c-guid?view=sql-server-ver17)
  table requires `22003` and leaves the target undefined when the full form
  does not fit.
- Resolved 2026-12-12 by `2-guid-truncation-22003`: the GUID-specific buffer
  rule returns `22003` for a character target below the 36-character form plus
  terminator (37 ANSI bytes, or 37 `SQLWCHAR` units / 74 bytes) and for
  `SQL_C_BINARY` below 16 bytes; a non-GUID binary source keeps the
  entrypoint's `01004` part read. No captured scenario exercises a short GUID
  buffer; the `sdk/src/odbc/convert/to_c.rs` unit tests are the coverage.
