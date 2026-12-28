---
id: DEF-2026-12-02-host-sql-parsing-rewriting-and-optimizat
kind: def
state: resolved
status_text: resolved (2026-12-20, ADR 0017)
title: Host SQL parsing, rewriting, and optimization
date: 2026-12-02
track: cross-cutting
order: 392
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: cross-cutting
- Found by: architect, while designing the object model (ADR 0003)
- Observed: the host sends the SQL text verbatim to the sidecar; there is no
  parser, rewriter, or optimizer, and no `Query` object yet. The project owner
  has decided the host will eventually parse/rewrite/optimize and re-emit SQL
  text to the sidecar; a serialized protobuf plan/AST is a later alternative.
- Expected: ADR 0003 section 7. Parser errors must be retained in the `Query`
  and surfaced at `SQLExecute`, matching the captured prepare/execute timing.
- Needed: choose and pin a parser, define the rewrite rules and the dialect
  boundary, keep the protocol on SQL text for the first form, and treat the
  protobuf plan (with sidecar plan execution) as a separate future ADR.
- Resolved: ADR 0017 (accepted 2026-12-12) decided the host SQL normalization:
  a conservative scanner and mapping layer
  (`sdk/src/odbc/sql_normalize/{engine,mappings}.rs`) rewrites recognized
  T-SQL/ODBC constructs to ANSI and passes everything else through, with SQL
  text kept on the wire; a full AST parser and a protobuf plan were rejected
  or deferred to a separate future ADR. The normalizer is unconditional (stage
  2, 2026-12-13) and `SQLNativeSql` returns the normalized text.
