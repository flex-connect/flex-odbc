---
id: DEF-2026-12-02-power-bi-import-trace-pins-the-phase-4-5
kind: def
state: resolved
status_text: resolved (2026-12-12)
title: Power BI Import trace pins the Phase 4/5 gap as PENDING, not failure
date: 2026-12-02
track: cross-cutting
order: 355
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: cross-cutting
- Found by: coder, while implementing `tools/client-simulator`
- Observed: the captured Power BI Desktop Import sessions
  (`test-data/power-bi/import/power-bi-import.json`, threads `7250-48a4` and
  `18f4-66cc`) call the wide entrypoints and `SQLGetInfoW`, `SQLGetFunctions`,
  `SQLSetConnectAttrW`, `SQLSetStmtAttrW`, and `SQLMoreResults`. As of
  2026-12-05 direct replay of the checked-in fixture (Rust sample sidecar)
  reports 220 PASS (53 unasserted: the trace lost the EXIT record), 0 DIFF,
  8 PENDING, 0 FAIL; the PENDING set is `SQLSetConnectAttrW`,
  `SQLSetStmtAttrW`, `SQLMoreResults` (two each) and the DM-screened
  `SQLSetEnvAttr(SQL_ATTR_CONNECTION_POOLING)` (two). `SQLGetInfoW`,
  `SQLGetFunctions`, and the `SQL_ATTR_LOGIN_TIMEOUT` `SQLSetConnectAttrW`
  calls are now PASS.
- The trace also probes `SQLTablesW`/`SQLColumnsW`/`SQLPrimaryKeysW`/
  `SQLForeignKeysW`/`SQLGetTypeInfo` on Power BI's metadata threads. Those calls
  **are** in the raw `SQL.LOG` (6/5/4/7/3 occurrences, with full ENTER/EXIT
  records), but `extract` selects only the last two threads that execute a
  table SELECT, so they are not among the two data-session steps; they are
  recorded in `knownMissingFunctions`, which replay filters through
  `direct::supports_call`.
- Correction (2026-12-05): the earlier note here said those catalog calls
  "appear in `knownMissingFunctions`, not as steps" because they were absent
  from the source. They are present in the trace; the extractor simply does not
  select their threads. `SQLGetTypeInfo` and `SQLGetDiagRecW` do occur without
  a surrounding session, so they could not be replayed even if selected.
- Expected: `docs/test-specs/phase-4/power-bi-import-trace.md`; Phase 4 adds
  `SQLGetInfo`/`SQLGetFunctions`/attributes/`SQLMoreResults`, Phase 5 adds the
  wide forms.
- Needed: keep the fixture as a regression input and update the spec's counts
  when the replay changes. Extracting the catalog threads is a separate,
  bounded follow-up (see the next item), not required for this fixture's value.
- Deferred (2026-12-05, user decision): option A — accept the current fixture
  as the acceptance record and keep its prose accurate. Extending `extract` to
  select catalog threads and mapping Power BI's catalog queries onto the sample
  catalog is option B, a bounded follow-up only if the metadata path should be
  exercised for real.
- Resolved (2026-12-12, task `7-simulator-attribute-replay`): direct replay now
  dispatches `SQLSetConnectAttrW` and `SQLSetStmtAttrW`, forwarding the captured
  `ValuePtr` as the pointer value itself with the captured `StringLength`, so
  the Import fixture reports 226 PASS (53 unasserted: the lost EXIT record),
  0 DIFF, 0 FAIL, and 2 PENDING; the PENDING set is only the two DM-screened
  `SQLSetEnvAttr(SQL_ATTR_CONNECTION_POOLING)` calls. The DirectQuery fixture
  reports 396 PASS (1 unasserted) / 2 PENDING the same way; the unasserted step
  is the trailing fetch (`349-fetch`) of a parameterized statement whose row
  count depends on bound values the trace does not record (curated
  2026-12-14, task `java-power-bi-gaps`). The fixtures stay
  frozen and `knownMissingFunctions` still names the wide calls; both trace
  specs pin the counts. The catalog-thread follow-up below remains open.
- Option B outline (if taken): (1) let `extract` take the catalog-thread ids
  `164c-8b08`, `763c-3604`, `b14-7548`, `58e0-7334`, `6434-42b0`, `4e34-2f38`,
  `7f44-7100`, `818c-4128` (they are all `Microsoft.Mashu`); (2) add catalog
  filter fields to `StepArgs` (`column` currently means a column *number*) and
  extract them in `trace.rs`; (3) add `tables`/`columns`/`get_type_info` to the
  simulator `Backend` trait over `DriverApi` (already present) for both
  `DirectBackend` and `DmBackend`; (4) map each captured catalog query to a
  sample `sampleSql`, as the two data sessions already do. Do not half-dispatch
  a catalog call: a PENDING that names the missing function is more honest than
  a PASS that did not execute it.
- Resolved (2026-12-12, task `7-simulator-catalog-replay`): the catalog
  metadata path is replayed for real. `extract --sessions <id,...>` selects
  explicit threads; `SQLTablesW`, `SQLColumnsW`, `SQLPrimaryKeysW`,
  `SQLForeignKeysW`, `SQLGetTypeInfo`, and `SQLGetDiagRecW` are marked `direct`
  and carry their captured filter fields, and replay dispatches them. The new
  DirectQuery catalog fixture
  (`test-data/power-bi/direct-query/power-bi-directquery-catalog.json`, threads
  `68dc-3d10`, `1d78-701c`, `be4-1f34`, 257 steps) reports 254 PASS, 0
  unasserted, 0 DIFF, 0 FAIL, and 3 PENDING (the DM-only pooling sets). This
  covers the follow-up because it exercises all six metadata entrypoints and
  the metadata-to-data handoff on the same capture, so selecting the Import
  trace's catalog threads would add no new dispatch coverage; the Import
  fixture keeps option A's acceptance record and its `knownMissingFunctions`
  stays frozen.
- Coverage deviation: the capture's `SQLNumResultCols` after `SQLColumnsW` is
  29 and after `SQLGetTypeInfo` is 20, while the host implements the reference
  widths 18 and 19. The fixture asserts those steps on their return codes only;
  the representative first result column exists in both widths. The mock's
  sample catalog has no SQL Server catalog name, so the retained catalog calls
  are the ones whose rows can be modeled; captured row text and message text
  are never asserted.
