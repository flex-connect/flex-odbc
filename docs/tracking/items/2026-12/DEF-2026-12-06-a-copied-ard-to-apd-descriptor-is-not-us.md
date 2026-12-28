---
id: DEF-2026-12-06-a-copied-ard-to-apd-descriptor-is-not-us
kind: def
state: resolved
status_text: resolved (2-sql-copy-desc-usable-binding)
title: A copied ARD-to-APD descriptor is not usable for execution
date: 2026-12-06
track: odbc
order: 298
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLCopyDesc
- Found by: task-reviewer, while reviewing `SQLCopyDesc` (Phase 5)
- Observed: `Descriptor::copy_from` copies the source record state, but an
  ARD record carries a `ColumnBinding`, not the APD `ParameterBinding`. A copy
  from the ARD to the APD reads back the expected `SQL_DESC_*` fields (the
  captured contract), but `bound_parameters()` stays empty, so the reference's
  row-to-parameter use case (copy ARD bindings to an APD, then `SQLExecute`)
  sends no parameters.
- Decision (architect, 2026-12-06): the queue task is the host-local field
  copy, and no capture or scenario exercises execution after a copy. The field
  contract is delivered; the executable mapping is deferred rather than
  guessed.
- Needed: capture an execute-after-copy scenario, then map the copied binding
  into the APD's parameter state (and the reverse for IRD-to-IPD); deferred.
- Resolved (2026-12-11, `2-sql-copy-desc-usable-binding`): the captured
  `copy_desc_ard_to_apd_executes_parameter` defines the use case, and the host
  rule in `docs/test-specs/phase-5/sql-copy-desc.md` materializes each copied
  record that presents both `SQL_DESC_DATA_PTR` and `SQL_DESC_INDICATOR_PTR`
  on an APD target as a `SQL_PARAM_INPUT` binding. The C side is the copied
  record; the SQL side is a pre-copy `SQLBindParameter` binding when one
  exists, otherwise the copied effective `SQL_DESC_TYPE` with
  `SQL_PARAM_INPUT`, 0, and 0. The scenario is golden, with unit, SDK, and ABI
  coverage.
