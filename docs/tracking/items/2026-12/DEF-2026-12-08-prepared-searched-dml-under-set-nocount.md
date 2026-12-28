---
id: DEF-2026-12-08-prepared-searched-dml-under-set-nocount
kind: def
state: resolved
status_text: resolved (2026-12-10, task `1-sql-row-count-nocount-prepared`)
title: Prepared searched DML under SET NOCOUNT ON reports 0 instead of -1
date: 2026-12-08
track: cross-cutting
order: 217
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: cross-cutting
- Found by: reviewer, while reviewing task `1-sql-row-count-searched-dml`
- Observed: a searched DML replied without `affected_rows` (the sidecar honored
  `SET NOCOUNT ON`) caches the page-less prepared fallback `0` when it was
  prepared and run through `SQLExecute`. The reference says an unavailable
  affected-row count is `-1`. The wire cannot distinguish this reply from the
  captured prepared non-query (`0`), because both are a success with no count.
- Expected: [SQLRowCount reference](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlrowcount-function?view=sql-server-ver17) —
  "returns -1 if the number of rows affected is not available".
- Needed: a wire signal that separates a count that was suppressed from one
  that does not apply (for example an explicit status on the DML reply), then
  capture a prepared searched DML under NOCOUNT and replay it. The directly
  executed NOCOUNT scenario (`row_count_after_update_nocount`, `-1`) is
  captured and green; no scenario exercises the prepared form yet.
- Resolution: `OperationResponse.affected_rows_unavailable` (field 10,
  `optional bool`) separates a suppressed count from one that does not apply.
  The host caches `-1` when field 9 is absent and field 10 is true, for both
  `SQLExecDirect` and `SQLExecute`; the mock and the three CSV backends set it
  for a DML suppressed by connection-scoped `SET NOCOUNT ON`, and a DDL or
  other non-query whose count does not apply leaves it unset. The prepared
  scenario `row_count_after_execute_update_nocount` captured `-1` and replays
  green; the spec is `docs/test-specs/phase-1/sql-row-count.md`.
