---
id: DEF-2026-12-02-sqlcolattribute-stringlengthptr-is-wide
kind: def
state: resolved
status_text: resolved
title: SQLColAttribute StringLengthPtr is wide bytes on truncation through the Driver Manager
date: 2026-12-02
track: odbc
order: 373
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLColAttribute
- Found by: tester, while capturing `SQLColAttribute` (Phase 1)
- Observed: `col_attribute_name_truncated` (`SQL_DESC_NAME` `"customer_id"`,
  11 ASCII characters, `BufferLength` 4) returns
  `SQL_SUCCESS_WITH_INFO`/`01004` with text `"cus"` and `StringLengthPtr` 22;
  `col_attribute_null_character_buffer` (null `CharacterAttributePtr`) returns
  `SQL_SUCCESS` with `StringLengthPtr` 22. The non-truncated `SQL_DESC_NAME`
  read in `col_attribute_character_integer` records 11.
- Expected: the
  [SQLColAttribute reference](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlcolattribute-function?view=sql-server-ver17)
  defines `StringLengthPtr` as the total number of bytes available (excluding
  the NUL) in the ANSI entrypoint, which is 11 here.
- Needed: the 22 is the Driver Manager's ANSI-to-Unicode thunk leaving the wide
  byte count behind on the truncation/null-buffer paths. The fixture records the
  captured values but matches only the return and the truncation SQLSTATE; the
  host should implement the reference's 11.
- Decision (architect): implement the reference's ANSI byte count (11) and the
  truncated text `"cus"`; the captured 22 is not pinned, and a conformance test
  asserts 11. Pinning 22 would require emulating the Driver Manager thunk.
