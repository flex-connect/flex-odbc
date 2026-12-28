---
id: DEF-2026-12-06-sqlsetdescfield-does-not-enforce-22001-f
kind: def
state: resolved
status_text: resolved (reference-derived)
title: SQLSetDescField does not enforce `22001` for an over-long IPD `SQL_DESC_NAME`
date: 2026-12-06
track: odbc
order: 293
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLSetDescField
- Found by: task-reviewer, while reviewing `SQLSetDescField` (Phase 5)
- Observed: the reference's SQLSTATE table returns `22001` when
  `FieldIdentifier` is `SQL_DESC_NAME` and `BufferLength` exceeds the driver's
  `SQL_MAX_IDENTIFIER_LEN`, but the host stored any accepted name and modeled
  no identifier length. No capture or scenario exercises the over-length case
  (SQLSRV32 returns `HY092` for every IPD `SQL_DESC_NAME` write).
- Resolved (task `5-sql-set-desc-field-22001`): the driver's declared maximum
  identifier length is 128 characters (`MAX_IDENTIFIER_LEN`, naming
  `SQL_MAX_IDENTIFIER_LEN`). The ANSI `SQLSetDescField` now returns
  `SQL_ERROR`/`22001` for an IPD `SQL_DESC_NAME` write with an explicit
  `BufferLength` above 128, checked before the text is read; 128 is accepted,
  `SQL_NTS` is exempt, and a negative length other than `SQL_NTS` stays
  `HY090`. Field-validity errors keep precedence (`HY091` on ARD/APD, `HY016`
  on the IRD, `07009` for `RecNumber <= 0`). `SQLSetDescFieldW` is unchanged.
  Spec: `docs/test-specs/phase-5/sql-set-desc-field.md`; the ABI test
  `set_desc_field_identifier_length_through_the_dll` covers the boundary.
- Residual: `SQLGetInfo` still answers `SQL_ERROR`/`HYC00` for the
  `SQL_MAX_IDENTIFIER_LEN` InfoType (D18 keeps that entrypoint out of this
  change); 128 is the value a later implementation must report.
