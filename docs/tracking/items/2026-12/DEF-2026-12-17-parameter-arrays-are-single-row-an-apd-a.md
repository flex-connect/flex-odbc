---
id: DEF-2026-12-17-parameter-arrays-are-single-row-an-apd-a
kind: def
state: resolved
status_text: resolved (2026-12-22, task parameter-arrays)
title: Parameter arrays are single-row; an APD array size above 1 is `HYC00`
date: 2026-12-17
track: cross-cutting
order: 60
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: cross-cutting
- Task: parameter-arrays
- Found by: coder, task `10-type-binding-conformance` (B4/F2).
- Observed: `SQLBindCol` record overrides synthesize a fetch binding per record,
  but `SQLExecDirect`/`SQLExecute` reject an APD `SQL_DESC_ARRAY_SIZE` above 1
  with `SQL_ERROR`/`HYC00` before any request. The wire carries one
  `repeated Parameter { number, sql_type, value }` per bound number, so only a
  single parameter set can be sent; `SQL_ATTR_PARAMSET_SIZE` has no array
  execution path, status array, or processed-count output.
- Needed: an ADR and wire support for a value list per parameter number
  (`SQL_ATTR_PARAMS_PROCESSED_PTR`, the parameter status array, per-row
  diagnostics, and the `07002`/`HY000` rules for a partial array). Full array
  binding is outside this slice; the gate is deliberate, not a regression.
- Also: `SQLSetStmtAttr(SQL_ATTR_PARAMSET_SIZE)` above one with no bound
  parameter still returns `HYC00` from the forwarded sidecar policy (ADR 0012
  decision 3), so the reference's "ignored when no parameter is bound" rule is
  honored only for a descriptor-set `SQL_DESC_ARRAY_SIZE`.
- Proposed: ADR 0029 (`docs/adr/0029-parameter-arrays.md`, grill notes
  `docs/adr/grill-notes/0029-parameter-arrays-grill-notes.md`) is Proposed (2026-12-21;
  PR #874, commit `0cf3d1c4`): `HelloRequest.supports_parameter_arrays = 16`,
  `HelloResponse.supports_parameter_arrays = 22`, `Parameter.values = 5`
  (`repeated Cell`), and `OperationResponse.parameter_rows = 13` (new
  `ParameterRowResult`), with the `SQL_ATTR_PARAMSET_SIZE` set-time forwarded
  policy gap resolved; no `PROTOCOL_VERSION` bump, and absent or false keeps
  the current single-row behavior and `HYC00` gate. No proto or host behavior
  changed yet.
- Needed: the owner approves ADR 0029 (Status to `Accepted`), then the
  follow-up `parameter-arrays` implementation task implements the ADR's staged
  slices (§8: host-owned attributes, the value list, status array, processed
  count, per-row diagnostics, and the partial-array `07002`/`HY000` rules) and
  the phase-3 spec revision.
- Resolved: task `parameter-arrays` implements parameter arrays and multi-row
  execute per ADR 0029 (PR #907): the capability-gated value list, host-owned
  `SQL_ATTR_PARAMSET_SIZE` policy, status array, processed count, per-row
  diagnostics, and the partial-array `07002`/`HY000` rules.
