---
id: DEF-2026-12-21-column-detail-metadata-behavior-rule
kind: def
state: resolved
status_text: resolved (2026-12-24, interactive apply)
title: `.claude/rules/odbc-behavior.md` `SQLColAttribute` bullet still calls `TYPE_NAME` purely derived
date: 2026-12-21
track: docs
order: 32
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: docs
- Found by: architect, while `column-detail-metadata` (Phase 10 Slice 1).
- Observed: the `SQLColAttribute` bullet lists `TYPE_NAME` among the derived
  fields and does not mention the supplied `Column.detail` path, which now
  supplies all fourteen detail descriptor fields (including `TYPE_NAME` and
  `LOCAL_TYPE_NAME` for GUID/TIMESTAMP) with the derived fallback when absent;
  the lane cannot write `.claude/`.
- Expected: ADR 0033 §2-§3 and `docs/test-specs/phase-10/column-detail-metadata.md`
  Part 3 (supplied value verbatim, fallback table, malformed numeric `HY000`).
- Needed: an operator edit to `.claude/rules/odbc-behavior.md`; the lane cannot
  write `.claude/`. Draft:
  `docs/agent-changes/column-detail-metadata-behavior-rule.md`.
- Resolved (2026-12-24, interactive apply): the `SQLColAttribute` bullet now
  lists the fourteen detail descriptor fields, the supplied `Column.detail`
  path with the Part 3 derived fallback, and the malformed numeric `HY000`
  rejection.
