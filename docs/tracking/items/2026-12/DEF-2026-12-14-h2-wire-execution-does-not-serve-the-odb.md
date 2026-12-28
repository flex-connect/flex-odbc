---
id: DEF-2026-12-14-h2-wire-execution-does-not-serve-the-odb
kind: def
state: resolved
status_text: resolved (2026-12-14, java-h2-arbitrary-sql)
title: H2 wire execution does not serve the ODBC escapes
date: 2026-12-14
track: docs
order: 106
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: docs
- Found by: architect, while `java-h2-default-flip`
- Observed: the H2 backend serves `{call ...}`, `{escape ...}`, and
  `{guid '...'}` from the catalog through its seam, but the inherited wire
  layer resolves a query through `QueryCatalog` before the `evaluate` hook
  runs, so those texts are `HYC00` when they arrive over the wire. No
  function-replay or query fixture executes them, so the required strict tiers
  are unaffected; the seam behavior stays pinned by
  `docs/test-specs/phase-0/java-h2-procedures-escapes.md`.
- Resolution: `java-h2-arbitrary-sql` removes the wire layer's
  `QueryCatalog` admission gate for ordinary SQL and delegates the catalog miss
  to the seam, whose `EscapeCatalog` runs first. A recognized escape spelling
  now serves the same catalog-owned records over the wire, and an unrecognized
  escape spelling stays `HYC00` with the escape layer; see
  `docs/test-specs/phase-0/java-h2-arbitrary-sql.md`.
