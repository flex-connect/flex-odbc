---
id: DEF-2026-12-12-connectionfactory-seam-adr
kind: def
state: resolved
status_text: resolved (2026-12-13, scheduled first in the Java epic)
title: `ConnectionFactory` seam ADR
date: 2026-12-12
track: docs
order: 119
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: docs
- Found by: architect, while `0-adr-migration-sections` (ADR 0015 amendment)
- Observed: ADR 0015 §7 defers the sample-level `ConnectionFactory` →
  `Connection` → `Statement` seam to its own ADR; `SidecarBackend` remains the
  implementer surface until then.
- Expected: the deferred ADR states the seam's contract and adds a shared
  golden test that runs one scenario through both the seam and
  `SidecarBackend`.
- Resolution: the owner scheduled the ADR as the first slice of the Java epic
  on 2026-12-13 (see the 2026-12-13 "Java epic" entry), interface-first.
