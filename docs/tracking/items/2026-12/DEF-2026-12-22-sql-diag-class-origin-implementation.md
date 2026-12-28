---
id: DEF-2026-12-22-sql-diag-class-origin-implementation
kind: def
state: resolved
status_text: resolved (2026-12-23, sql-diag-class-origin-hy-iso)
title: ADR 0035 owner approval and `default_class_origin` implementation follow-up
date: 2026-12-22
track: odbc
order: 28
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLGetDiagField
- Found by: reviewer, while `sqlsetpos-positioning` (deferred-log audit).
- Observed: ADR 0035 (`docs/adr/0035-sql-diag-class-origin.md`) decides class
  `HY` (including `HYT00`/`HYT01`) derives `"ISO 9075"` and only class `IM`
  derives `"ODBC 3.0"`, but the ADR was still `Proposed` (owner sign-off
  pending; the owner approved it on 2026-12-23) and `default_class_origin("HY000")` in
  `sdk/src/odbc/ffi/diagnostics.rs` still returns `"ODBC 3.0"`, pinned by its
  unit test and the specs.
- Expected: after the owner accepts ADR 0035, `default_class_origin` returns
  `"ISO 9075"` for class `HY`, and its unit test and the specs
  (`docs/test-specs/phase-5/sql-get-diag-field-w.md`,
  `docs/test-specs/phase-5/sql-get-diag-field-record-fields.md`,
  `docs/test-specs/phase-10/wire-evolution.md`) follow the decision.
- Needed: none — the owner approved ADR 0035 on 2026-12-23; follow-up task
  `sql-diag-class-origin-hy-iso` is queued to implement the change and update
  the unit test and specs.
- Resolved: task `sql-diag-class-origin-hy-iso` changed `default_class_origin`
  in `sdk/src/odbc/ffi/diagnostics.rs` to return `"ODBC 3.0"` only for class
  `IM` and `"ISO 9075"` for every other class including `HY`/`HYTxx`; updated
  the unit tests (`class_origin_defaults_follow_the_sqlstate_class`,
  `subclass_origin_follows_the_reference_list`) and the ABI assertions
  (`get_diag_field_record_fields_through_the_dll` ENV `HY024`/DBC `HY095`/STMT
  `HY092`, `diag_message_prefix_through_the_dll`); and updated the specs and
  docs (ADR 0035, phase-5/phase-10 specs, conformance matrix, sidecar guide,
  odbc-support, operator rule drafts).
