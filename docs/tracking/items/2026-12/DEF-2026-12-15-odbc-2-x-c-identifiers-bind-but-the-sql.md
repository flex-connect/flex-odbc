---
id: DEF-2026-12-15-odbc-2-x-c-identifiers-bind-but-the-sql
kind: def
state: resolved
status_text: resolved (task `2-sql-get-data-2x-c-ids`)
title: ODBC 2.x C identifiers bind but the SQL-to-C output path does not alias them
date: 2026-12-15
track: odbc
order: 94
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLBindParameter
- Found by: reviewer, on `3-sql-bind-parameter-input-conversion`
- Observed: `SQL_C_DATE` (9), `SQL_C_TIME` (10), and `SQL_C_TIMESTAMP` (11)
  are now in the shared `is_known_c_type`, so `SQLBindCol`, `SQLGetData`, and an
  output or input/output `SQLBindParameter` accept them. The SQL-to-C path
  (`sdk/src/odbc/convert/to_c.rs` and `temporal.rs`) still matches only
  `SQL_C_TYPE_DATE`/`TIME`/`TIMESTAMP` (91/92/93), so a 2.x C target binds and
  then fails at fetch or output write-back with `07006` instead of converting.
- Expected: the ODBC 2.x names share the same conversion rows and behavior as
  their 3.x equivalents (spec "Table selection and ODBC 2.x aliasing"); a
  `SQL_C_DATE` output target should convert exactly like `SQL_C_TYPE_DATE`.
- Needed: alias 9/10/11 to 91/92/93 in the SQL-to-C output path, in the
  output-conversion slice. That aliasing is a separate change (D18, one function
  per PR); the input matrix here does not change and `is_known_c_type` stays
  as-is.
- Resolved: `sdk/src/odbc/convert/to_c.rs` normalizes 9/10/11 to 91/92/93
  before dispatch, so `SQLGetData`, the `SQLBindCol`/`SQLFetch` write-back, and
  output-parameter write-back share the same 6/6/16 layouts, conversion rows,
  and SQLSTATEs as the 3.x identifiers. `is_known_c_type` and the input matrix
  are unchanged (spec section "ODBC 2.x datetime C identifiers
  (SQL_C_DATE/TIME/TIMESTAMP) (Phase 2, host-local)").
