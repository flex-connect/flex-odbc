---
id: DEF-2026-12-03-the-samples-answer-sqldescribeparam-with
kind: def
state: resolved
status_text: resolved
title: The samples answer SQLDescribeParam with HYC00
date: 2026-12-03
track: odbc
order: 345
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLBindParameter
- Found by: architect, on the user's direction (sidecar-backed, mock only)
- Observed: `SQLDescribeParam` forwards `describe_param` to the sidecar. The
  mock parses the prepared text's `?` markers and returns a deterministic
  record per parameter; the three CSV samples did not parse markers and
  answered `HYC00` "parameter metadata is not implemented".
- Expected: the [SQLDescribeParam
  reference](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqldescribeparam-function?view=sql-server-ver17)
  reads the IPD fields populated from the data source; a backend that cannot
  describe a parameter may return `HYC00`.
- Resolution: the Rust, C#, and Java `CsvBackend`s scan the stored prepared text
  for markers outside single-quoted strings and report `VARCHAR(10 * n)`,
  decimal digits 0, and nullable, matching the mock; an unprepared statement is
  `HY010`, a disconnected connection `08003`, and a number below 1 or past the
  markers `07009`. Each sample has unit tests and the router dispatch is
  covered. The C# `OdbcBackend` still answers `HYC00` because
  `System.Data.Odbc` exposes no parameter metadata before execution. Value
  substitution at execute now matches the mock (see the resolved entry above).
