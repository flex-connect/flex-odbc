---
id: DEF-2026-12-02-sqlcolattribute-for-an-unnamed-expressio
kind: def
state: resolved
status_text: resolved
title: SQLColAttribute for an unnamed expression is not captured
date: 2026-12-02
track: odbc
order: 377
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLColAttribute
- Found by: coder, while implementing `SQLColAttribute` (Phase 1)
- Observed: every captured column is named or aliased, so `SQL_DESC_UNNAMED`
  records 0 (`SQL_NAMED`). The host derives 1 (`SQL_UNNAMED`) from an empty
  wire name, but no capture pinned that path.
- Expected: the
  [SQLColAttribute reference](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlcolattribute-function?view=sql-server-ver17)
  defines `SQL_UNNAMED` for a column with no name or alias.
- Resolved 2026-12-11 by `col_attribute_unnamed_expression` (`select 1 + 1`):
  the capture records `SQL_DESC_UNNAMED` 1, empty `SQL_DESC_NAME` and
  `SQL_DESC_LABEL` (`StringLengthPtr` 0), `SQL_DESC_TYPE_NAME` `"int"`, the
  INTEGER type/display/octet fields (4/11/4), and `SQL_DESC_NULLABLE` 1. This
  confirms the host's empty-name derivation; no host change is needed. The
  mock sidecar and the three samples model the unnamed expression, so the
  scenario replays green and is pinned in the golden expected set. The
  re-capture also
  refreshed the unmatched `SQL_DRIVER_HDBC` pointer value in the pre-existing
  `get_info_default_driver_hdbc` (dm, never replayed).
