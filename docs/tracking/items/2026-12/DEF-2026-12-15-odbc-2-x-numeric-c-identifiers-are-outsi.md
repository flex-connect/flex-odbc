---
id: DEF-2026-12-15-odbc-2-x-numeric-c-identifiers-are-outsi
kind: def
state: resolved
status_text: resolved (2026-12-17, task `10-type-binding-conformance`)
title: ODBC 2.x numeric C identifiers are outside the known-C-type set
date: 2026-12-15
track: odbc
order: 91
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLBindParameter
- Found by: tester, on `3-sql-bind-parameter-input-conversion`
- Observed: the C to SQL: Numeric table names the ODBC 2.x numeric identifiers
  `SQL_C_LONG` (4), `SQL_C_SHORT` (5), and `SQL_C_TINYINT` (-6). The shared
  `is_known_c_type` (`sdk/src/odbc/convert/types.rs`) listed only the 3.x family
  (`SQL_C_SLONG` -16, `SQL_C_SSHORT` -15, `SQL_C_STINYINT` -26), so binding a
  2.x numeric identifier was `HY003` before conversion, and the frozen matrix
  used `SQL_C_SLONG` for the 2.x `SQL_C_LONG` row.
- Expected: the 2.x numeric names share their 3.x conversion rows, like
  9/10/11 do for the datetime identifiers (spec "Table selection and ODBC 2.x
  aliasing").
- Resolved: `is_known_c_type` accepts 4/5/-6 and
  `normalize_output_c_type` maps them to the signed 3.x layouts before every
  output conversion (`SQLGetData`, `SQLBindCol`, the fetch write-back, and the
  output-parameter write-back); the descriptor keeps the application's
  identifier. The input gate already accepted them. No conversion-row change was
  needed.
