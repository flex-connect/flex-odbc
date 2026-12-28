---
id: DEF-2026-12-11-c-odbc-sample-backend-does-not-materiali
kind: def
state: resolved
status_text: resolved (sample removed)
title: C# `--odbc` sample backend does not materialize batch result sets
date: 2026-12-11
track: odbc
order: 136
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLMoreResults
- Found by: reviewer, while reviewing the SQLMoreResults slice
- Observed: `samples/csharp-sample/src/Backend/OdbcBackend.cs` retains no
  `OdbcDataReader` across execute/fetch, so its `more_results` reply is always
  `NoData`. The CSV backend (the cross-implementation tier's path) implements
  batch stepping.
- Expected: `SQLMoreResults` should advance the retained reader with
  `NextResult` and return the next set's metadata and page or row count.
- Needed: implement reader retention and disposal across execute, fetch,
  `free_cursor`, `free_stmt`, disconnect, and `free_connect`. No tier or unit
  test exercises a live ODBC provider in this repository (`OdbcBackendTests`
  covers only allocation and rejection paths and `--odbc` needs a provider
  DSN), so the gap is documented rather than implemented untested.
- Resolution: closed 2026-12-15. The `OdbcBackend` and the `--odbc` flag were
  removed by the phase-0 `csharp-starter` reduction (ADR 0015), so there is no
  backend left to materialize batch results. `samples/csharp-sample/src/Backend`
  holds only the CSV backend, and `--odbc` is now a usage error
  (`samples/csharp-sample/test/Server/GrpcServerTests.cs` asserts
  `unknown flag: --odbc`). `docs/test-specs/phase-2/query-tier.md` marks the
  `--odbc` contracts historical.
