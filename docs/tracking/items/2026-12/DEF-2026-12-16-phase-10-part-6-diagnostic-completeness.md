---
id: DEF-2026-12-16-phase-10-part-6-diagnostic-completeness
kind: def
state: resolved
status_text: resolved (2026-12-22, sql-get-diag-field-record-fields + phase-10-part-6-diagnostics)
title: Phase-10 Part 6 (diagnostic completeness and SQLSTATE validity) is not in the frozen fixture
date: 2026-12-16
track: docs
order: 69
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: docs
- Task: sql-get-diag-field-record-fields, phase-10-part-6-diagnostics
- Found by: coder, while implementing phase-10 wire evolution.
- Observed: the task goal's Part 6 (D2 sanitize, D3 every `SQLGetDiagField`
  field, D4 ranking/eviction, D5 `08S01`-vs-`08001`, D6 prefix, B1
  `SQL_MAX_STATEMENT_LEN`) is not in
  `docs/test-specs/phase-10/wire-evolution.md`, which covers Parts 1-5. The host
  therefore implements none of it in this change.
- Expected: a follow-up queue task with its own spec and fixture, per one
  function/phase per PR (D18).
- Needed: the scheduler queues a phase-10 Part 6 task and the owner prioritizes
  it.
- Resolved: the D3 `SQLGetDiagField` field set (the remaining record and header
  fields, the defined-but-undefined rule, and the Windows DM copy sequence) is
  implemented and tested on both forms by `sql-get-diag-field-record-fields`
  (`docs/test-specs/phase-5/sql-get-diag-field-record-fields.md`). D2, D4, D5,
  and D6 are implemented and tested by `phase-10-part-6-diagnostics`
  (`docs/test-specs/phase-10/diagnostic-completeness.md`); B1 was already
  satisfied by `10-statement-text-cap` (#817) and is verified here.
