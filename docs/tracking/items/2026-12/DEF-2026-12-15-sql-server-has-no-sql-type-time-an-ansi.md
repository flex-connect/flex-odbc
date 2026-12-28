---
id: DEF-2026-12-15-sql-server-has-no-sql-type-time-an-ansi
kind: def
state: resolved
status_text: resolved (2026-12-15, task `2-sql-time-type-capture`)
title: SQL Server has no SQL_TYPE_TIME; an ANSI TIME projection captures as SQL_SS_TIME2 (-154)
date: 2026-12-15
track: docs
order: 88
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: docs
- Found by: tester, while adding the SQL_TYPE_DATE/TIME result-cell scenarios
  (`2-sql-date-time-result-cells`).
- Observed: `describe_col_time` (`select cast('10:30:00' as time(0)) as t`)
  describes the column as the driver-specific `SQL_SS_TIME2` (-154), size 8,
  scale 0. The reference defines `SQL_TYPE_TIME` (92), and the host and the
  ANSI sidecars report 92. The scenario is an explicit `PENDING_REPLAY` entry
  in `test-harness/src/function_baseline_replay.rs` because the capture can
  never match the host's reference behavior.
- Expected: the SQL-to-C Time page and the ODBC SQL type codes; the host
  follows the reference (92).
- Needed: none for this slice; the deviation is permanent for SQL Server
  captures. A future capture-tool change could synthesize the reference type
  code for a `time` projection. The five new scenarios were captured with ODBC
  Driver 18 and merged into the existing baseline, whose `capturedWith.driver`
  still names the original `SQLSRV32.DLL` capture (`CaptureAndMerge` keeps the
  original header); a whole-file re-capture would refresh it.
- Resolved (2026-12-15, task `2-sql-time-type-capture`): the capture tool's
  `DescribeCol` helper now records a described SQL_SS_TIME2 (-154) as the
  reference's `SQL_TYPE_TIME` (92), leaving the name, column size, decimal
  digits, and nullable fields as captured. `describe_col_time` was re-captured
  through the merge path (size 8, scale 0, nullable 1, `capturedWith`
  unchanged) and moved out of `PENDING_REPLAY` into the golden set.
