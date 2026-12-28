---
id: DEF-2026-12-06-sqlsetdescrec-implicit-apd-recnumber-0-r
kind: def
state: resolved
status_text: resolved (follow the reference)
title: SQLSetDescRec implicit-APD RecNumber 0 returns `07006`, not `07009`
date: 2026-12-06
track: odbc
order: 300
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLSetDescRec
- Found by: task-tester, while capturing `SQLSetDescRec` (Phase 5)
- Observed: the reference's `07009` row says RecNumber 0 on an implicitly
  allocated APD is `SQL_ERROR`/`07009`, for every pointer combination. SQLSRV32
  returns `SQL_ERROR`/`07006` ("Restricted data type attribute violation") for
  a write with non-null data/indicator/octet-length pointers and `SQL_SUCCESS`
  when all three are null. `set_desc_rec_implicit_apd_rec_zero` keeps the 07006
  answer (non-null pointers).
- Decision (architect, 2026-12-06): follow the reference. The host returns
  `SQL_ERROR`/`07009` for RecNumber 0 on an implicitly allocated APD regardless
  of the pointers; an explicitly allocated application descriptor is not subject
  to this error. The capture is unchanged and the scenario is an explicit
  `PENDING_REPLAY` entry recording the captured `07006` as the documented
  deviation. The coder implements the rule and its unit tests; no host
  implementation is added by the fixture.
