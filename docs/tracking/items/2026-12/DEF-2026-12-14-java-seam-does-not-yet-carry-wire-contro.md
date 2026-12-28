---
id: DEF-2026-12-14-java-seam-does-not-yet-carry-wire-contro
kind: def
state: resolved
status_text: resolved (2026-12-14, java-h2-default-flip)
title: Java seam does not yet carry wire control operations
date: 2026-12-14
track: docs
order: 105
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: docs
- Found by: architect, while `java-csv-backend-seam`
- Observed: `CsvBackend` now implements the sample seam
  (`ConnectionFactory` → `Connection` → `Statement`, ADR 0018) for direct
  execution, fetch, the catalog calls, and `SQLGetInfo`, and the transitional
  `controller.SessionBackend` lets one constructed backend serve both the seam
  and the unchanged `SidecarBackend`. The seam does not yet expose prepared
  execution, non-query outcomes (affected rows, row-count results, batches),
  attributes, `freeCursor`, `moreResults`, `setPos`, `describeParam`, or
  environment/authentication, so `RequestRouter` and the handlers still
  dispatch those on `SidecarBackend`.
- Resolution: `java-h2-default-flip` routes the wire surface without growing
  the seam. `H2Backend` extends `CsvBackend` and inherits the proven
  `SidecarBackend` implementation; `CsvBackend` exposes a protected
  `evaluate(spec, sql, cancel)` hook that the H2 backend overrides to drain its
  seam. The wire layer therefore serves H2 by default while CSV keeps its exact
  behavior, and the handlers stay on `SidecarBackend` (ADR 0018 §1 permits the
  two surfaces to coexist). A future slice may still move the handlers onto
  seam objects; no wire change is implied by doing so.
