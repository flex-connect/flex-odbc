---
id: DEF-2026-12-01-c-odbcbackend-execdirect-uses-placeholde
kind: def
state: resolved
status_text: resolved
title: C# OdbcBackend ExecDirect uses placeholder column metadata
date: 2026-12-01
track: odbc
order: 397
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLExecDirect
- Found by: reviewer, while reviewing `SQLExecDirect` (Phase 0)
- Observed: the C# sample's `OdbcBackend.ExecDirect` fills `Column` with
  zero type/size/decimal digits and `nullable = true`, and encodes every value
  as UTF-8 text. The type code is now `SQL_VARCHAR` (12) so the typed-wire host
  keeps accepting the text cells; the size/scale/nullability placeholders
  remain. Nothing in Phase 0 consumes the metadata or cells.
- Expected: Phase 1 `SQLDescribeCol`/`SQLColAttribute` and Phase 2
  `SQLGetData` need real descriptors and typed values.
- Needed: map the reader schema/type information into the protocol in
  Phase 1-2; until then the sample is illustrative only.
- Resolved: task 2-csharp-odbc-backend-metadata maps the reader schema and
  typed cells per “OdbcBackend metadata contract (`--odbc`)” in
  `docs/test-specs/phase-2/query-tier.md`.
