---
id: DEF-2026-12-21-column-detail-metadata-wire-rule
kind: def
state: resolved
status_text: resolved (2026-12-24, interactive apply)
title: `.claude/rules/wire-protocol.md` lacks the `ColumnDetail` wire rule
date: 2026-12-21
track: docs
order: 31
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: docs
- Found by: architect, while `column-detail-metadata` (Phase 10 Slice 1).
- Observed: `.claude/rules/wire-protocol.md` documents the `Column` nullability
  field but not the additive `ColumnDetail detail = 7` (ADR 0033) that the host
  now decodes and maps to the IRD; the lane cannot write `.claude/`.
- Expected: ADR 0033 §1 and `docs/test-specs/phase-10/column-detail-metadata.md`
  Part 1 (thirteen proto3 optional fields, no `PROTOCOL_VERSION` bump, absent
  fallback, verbatim supplied values, malformed numeric value `HY000`, mock
  default omits `detail`).
- Needed: an operator edit to `.claude/rules/wire-protocol.md`; the lane cannot
  write `.claude/`. Draft:
  `docs/agent-changes/column-detail-metadata-wire-rule.md`.
- Resolved (2026-12-24, interactive apply): `.claude/rules/wire-protocol.md`
  now carries the `ColumnDetail detail = 7` bullet (thirteen optional fields,
  additive with no `PROTOCOL_VERSION` bump, absent-field fallback, verbatim
  supplied values, malformed numeric value `HY000`, `base_table_name` feeding
  both table names, `local_type_name` fallback, mock default omits `detail`).
