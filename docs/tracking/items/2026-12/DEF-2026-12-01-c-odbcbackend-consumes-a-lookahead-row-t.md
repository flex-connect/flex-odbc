---
id: DEF-2026-12-01-c-odbcbackend-consumes-a-lookahead-row-t
kind: def
state: resolved
status_text: resolved (2026-12-11, task `2-csharp-odbc-backend-has-more`)
title: C# OdbcBackend consumes a lookahead row to set has_more
date: 2026-12-01
track: odbc
order: 396
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLExecDirect
- Found by: reviewer, while reviewing `SQLExecDirect` (Phase 0)
- Observed: the C# sample's `OdbcBackend.ExecDirect` batch path calls
  `OdbcDataReader.Read()` once past the batch to set `HasMore`; that row is
  consumed and cannot be delivered until Phase 2 cursor state exists. The host
  now always requests `PAGE_SIZE` (100), so this is the default path for result
  sets larger than one page, and `OdbcBackend.Fetch` returns an empty page.
- Expected: `Page.has_more` reports that more rows exist without losing one;
  Phase 2 adds sidecar cursor state keyed by `(connection_id, statement_id)`
  that keeps the lookahead row.
- Needed: add cursor state (or a buffered lookahead row) in the C# sample
  before the SQLGetData/query-conformance work; the Rust/Java CSV backends
  implement cursor state and are not affected.
- Resolution: `OdbcBackend` keeps a `BufferedCursor` per
  `(connection_id, statement_id)`. A page reads at most `maxRows` rows and
  retains one lookahead row to set `has_more`; `Fetch` delivers that row first
  and recomputes `has_more` with its own lookahead; the final page disposes the
  reader. `FreeCursor`, `FreeStmt`, `Disconnect`, `FreeConnect`, `FreeEnv`,
  `Dispose`, and a replacement execute drop the reader and pending row. The
  xunit suite covers the page chain and release paths through an internal row
  source, without a DSN. Contract: `docs/test-specs/phase-2/query-tier.md`
  (“OdbcBackend cursor contract (`--odbc`)”).
