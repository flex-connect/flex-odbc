---
id: DEF-2026-12-09-documentation-audit-rows-d1-d21-closed
kind: def
state: resolved
status_text: resolved
title: Documentation audit rows D1–D21 closed
date: 2026-12-09
track: docs
order: 182
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: docs
- Found by: architect, while closing the 2026-12-09 audit backlog
- Observed: `docs/architecture/doc-code-audit.md` recorded D1–D21 as deferred.
  D1 and D3–D12, D15–D18, and D20 had already been refreshed on `main`; D13
  and D19 were current; D14 is a dated spike with no change. The remaining
  rows were D2 (a false positive: the export table has 30 wide symbols, so the
  README's "30 wide" is correct), D11 (`CLAUDE.md`), D16 (the behavior rule),
  and D21 (stale `docs/deferred.md` transport bullets).
- Resolved: this PR updates `CLAUDE.md`, the two rule files, `docs/roadmap.md`,
  and the remaining `docs/deferred.md` transport bullets, and refreshes the
  audit's disposition table.
- Needed: nothing.
