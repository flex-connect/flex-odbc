---
id: DEF-2026-12-16-sql-diag-class-origin-for-the-odbc-defin
kind: def
state: resolved
status_text: resolved (2026-12-22, task sql-diag-class-origin-decision)
title: `SQL_DIAG_CLASS_ORIGIN` for the ODBC-defined `HY` class is ambiguous in the reference
date: 2026-12-16
track: docs
order: 70
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: docs
- Task: sql-diag-class-origin-decision, sql-get-diag-field-record-fields
- Found by: reviewer, while reviewing phase-10 wire evolution.
- Observed: the SQLGetDiagField reference defines `"ODBC 3.0"` as the class
  origin for "ODBC-specific SQLSTATEs (all those whose SQLSTATE class is 'IM')"
  and `"ISO 9075"` for SQLSTATEs defined by Open Group/ISO, so the ODBC-defined
  class `HY` (including `HYT00`/`HYT01`) falls in neither stated category. The
  host derives `"ODBC 3.0"` for class `HY`; see
  `docs/test-specs/phase-10/wire-evolution.md` Part 3.
- Expected:
  https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetdiagfield-function?view=sql-server-ver17
  `SQL_DIAG_CLASS_ORIGIN` row. The reference is silent for class `HY`, so the
  driver keeps `"ODBC 3.0"` because the class is ODBC-defined.
- Needed: an owner decision on the intended `HY`/`HYT` class origin; until then
  the host keeps `"ODBC 3.0"`, pinned by the unit test in
  `sdk/src/odbc/ffi/diagnostics.rs` and the mock's
  `MOCK_SIDECAR_DIAGNOSTIC_MULTI` records.
- Resolved: the ambiguity is decided by ADR 0035 (accepted 2026-12-23):
  class `HY` (including `HYT00`/`HYT01`) derives `"ISO 9075"` and only class
  `IM` derives `"ODBC 3.0"`. The implementation follow-up (change
  `default_class_origin`, its unit test, and the specs) landed in task
  `sql-diag-class-origin-hy-iso`
  (`DEF-2026-12-22-sql-diag-class-origin-implementation`, resolved).
