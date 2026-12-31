---
id: DEF-2026-12-02-parameter-markers-are-captured-bind-exec
kind: def
state: resolved
status_text: resolved (2026-12-24, host-local `07002`, PR #960)
title: Parameter markers are captured; bind/execute capture landed (2026-12-15)
date: 2026-12-02
track: odbc
order: 351
source: docs/deferred/archive/2026-12.md
updated: 2026-12-31
---

- Function: SQLPrepare
- Found by: tester, while capturing `SQLPrepare` (Phase 0)
- Observed (updated 2026-12-15): the Phase 0 marker fixture
  (`docs/test-specs/phase-0/sql-prepare.md`) captures seven scenarios through
  `odbc32.dll` against SQL Server. `SQLPrepare` succeeds with markers;
  `SQLNumParams` reports 1 for `customer_id = ?`, 3 for three markers, and 0
  when the only `?` is inside a string literal, a double-quoted or bracketed
  identifier, a `--` line comment, or a `/* */` block comment. `SQLDescribeParam`
  returns a data-source-defined `SQL_INTEGER` size 10 / digits 0 /
  `SQL_NO_NULLS` record for `customer_id = ?`, `SQL_BIT` size 1 / digits 0 /
  `SQL_NO_NULLS` for `active = ?`, and `07009` past the markers.
  `SQLExecDirect` of a marker with nothing bound is `07002`; a following
  `SQLNumParams` is `HY010` (Driver-Manager-screened). The host's
  `sdk/src/odbc/parameters.rs` scan implements the same literal/identifier/
  comment rules.
- Expected: the
  [SQLPrepare reference](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlprepare-function?view=sql-server-ver17)
  allows one or more parameter markers in `StatementText` and says parameter
  information may be checked at prepare or execute; the
  [SQLNumParams reference](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlnumparams-function?view=sql-server-ver17)
  defines the count as the IPD `SQL_DESC_COUNT` and permits the call only after
  `SQLPrepare`; the
  [SQLDescribeParam reference](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqldescribeparam-function?view=sql-server-ver17)
  reads data-source-defined IPD values and lists `07009` past the markers; the
  [SQLExecDirect reference](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlexecdirect-function?view=sql-server-ver17)
  lists `07002` for fewer bound parameters than markers.
- Task: sqlprepare-deferred-closeout
- PR: #960
- Resolved (2026-12-15, task `3-sql-bind-parameter-execute-capture`):
  `docs/test-specs/phase-3/sql-bind-parameter.md` now carries thirteen
  `SQLBindParameter`+`SQLExecute` scenarios captured through `odbc32.dll`
  against SQL Server with real bound values (character/numeric/approximate,
  NULL, and a procedure input/output and output write-back). Six replay green
  against the mock; seven are `PENDING_REPLAY` with the reasons recorded in
  the spec.
- Remaining gap (closed 2026-12-24, task `sqlprepare-deferred-closeout`): the
  host now enforces the reference's fewer-bound-than-markers `07002` locally
  before any round trip on `SQLExecDirect`/`SQLExecDirectW` and `SQLExecute`
  (including the parameter-array path). It counts `?` markers in the normalized
  query with the connection's `ScanRules` (the `SQLNumParams` scan) and every
  distinct APD parameter number (input, input/output, output-only, and
  data-at-execution bindings; an output-only binding occupies a marker
  position, and a DAE binding counts as bound). A mismatch is `SQL_ERROR`/
  `07002` with no request, unchanged execution state, and processed count 0 /
  no status entries for arrays. The sidecar keeps the ordering, greater-than,
  and per-parameter-number array checks. The host-local direct SDK tests cover
  `SQLExecDirect` and `SQLExecute` with no request sent, DAE and output-only
  counting, a `?` inside a literal or comment, and the array pre-execution
  error; `docs/test-specs/phase-0/sql-prepare.md` and
  `docs/test-specs/phase-3/sql-bind-parameter.md` carry the rule and replay
  plan. No capture, scenario, or baseline change.
- Resolved (2026-12-24, task `sqlprepare-deferred-closeout`): the host now
  enforces the fewer-bound-than-markers `07002` locally before any round trip;
  the capture resolution above stands.
