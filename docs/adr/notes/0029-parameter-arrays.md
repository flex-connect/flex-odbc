# ADR 0029 notes — Parameter arrays and the multi-row execute wire shape

Companion notes for [ADR 0029](../0029-parameter-arrays.md). Extracted 2027-01-01.
The ADR is the decision record; this file holds non-decision material only
(implementation status, staged slices, effect lists, follow-ups, migration,
roadmap amendment, tests and documentation).

## 7. Effect on the mock, the server crate, the samples, tests, and docs

- **Mock sidecar.** `handlers/attributes.rs` keeps the six ids in the
  forwarded `HYC00` group (an old host still sees `HYC00`; the new host never
  forwards them); `handlers/statement.rs` handles `Parameter.values` (per-set
  substitution and execution, `parameter_rows`, the `07002`/`HY000` rules);
  `HelloResponse` advertises `supports_parameter_arrays = 22`; `HelloRequest`
  accepts the bit; `OperationResponse` literals gain
  `parameter_rows: Vec::new()`; `MOCK_SIDECAR_WITHHOLD_PARAMETER_ARRAYS`
  withholds the response bit (the `MOCK_SIDECAR_WITHHOLD_CANCEL` pattern at
  `test-harness/src/bin/mock_sidecar/mod.rs:3668`);
  `test-harness/tests/statement_attributes.rs` updates the array-size tests
  (with the capability: an array executes; without: `HYC00` at set time for
  `SQL_ATTR_PARAMSET_SIZE` above one and at execute for a descriptor-set
  `SQL_DESC_ARRAY_SIZE` above one with a bound parameter;
  `SQLSetStmtAttr(SQL_ATTR_PARAMSET_SIZE)` with no bound parameter succeeds
  host-side); `test-harness/src/bin/mock_sidecar/mod.rs` constants.
- **Server crate.** `authorization.rs` is unchanged (the same `execute`/
  `exec_direct` entries); the `Capabilities`/hello mapping (ADR 0023) gains
  `supports_parameter_arrays` if the server crate maps hello bits; `tests.rs`
  exhaustive `HelloResponse`/`OperationResponse` literals gain the new fields;
  the router passes the extended `Parameter`/`OperationResponse` through
  unchanged; `crates/flex-odbc-proto/build.rs` needs no classification change
  (`hello` is exempt; `Parameter`/`OperationResponse` are additive and pass
  the schema-compat guard).
- **Samples.** Java (`WireBackend.java`, `AttributePolicyTest.java`) keeps the
  six ids in the forwarded `HYC00` group, handles `Parameter.values` in
  `ParameterSubstitution`, advertises `supports_parameter_arrays = 22`, and
  updates `AttributePolicyTest`. The Rust sample's `HelloResponse` literal
  (`samples/rust-sample/src/view/response_factory.rs:218`) gains
  `supports_parameter_arrays: false` and its `OperationResponse` literals
  (`response_factory.rs:55,72,88`) gain `parameter_rows: Vec::new()`; its
  `csv_backend.rs` returns `HYC00` for every statement attribute (unchanged).
  The C# sample uses object initializers for `HelloResponse`
  (`samples/csharp-sample/src/View/ResponseFactory.cs:178-206`) and
  `OperationResponse` (`ResponseFactory.cs:36`), so no exhaustive literal
  update is required (the new fields default to absent/false); its
  `CsvBackend.cs` returns `HYC00` for every statement attribute (unchanged).
  The reduced CSV starters keep the bit false; the host keeps the `HYC00` gate
  against them, and their attribute policy tests are unaffected because the
  host no longer forwards the six ids. The Java sample implements the value
  list and advertises the bit; the mock implements it and advertises the bit.
- **Host capability plumbing and exhaustive literals.** `sdk/src/sidecar.rs`
  (`SidecarCapabilities`, `From<&HelloResponse>`, the `HelloRequest` literal at
  `:781-795`) gains `supports_parameter_arrays`. The exhaustive Rust literals
  that need the new fields: `crates/flex-odbc-proto/tests/wire.rs:119,143,149,335,593,667,879`;
  `sdk/src/sidecar.rs:781-795,1234`; `sdk/src/ipc/grpc.rs:1361`;
  `sdk/src/odbc/connect.rs:845`; `sdk/src/odbc/auth/material.rs:968,1648`;
  `sdk/src/odbc/ffi/cancel.rs:453`; `sdk/src/odbc/ffi/env.rs:594,651,846`;
  `sdk/src/odbc/ffi/statement/mod.rs:1821`;
  `sdk/src/setup_engine/enumerate.rs:144`;
  `test-harness/src/grpc_conformance.rs:616,675`;
  `tools/perf/src/mock/server.rs:343`;
  `samples/rust-sample/src/view/response_factory.rs:55,72,88,218`;
  `sdk/src/odbc/convert/parameter/mod.rs:727`;
  `test-harness/src/bin/mock_sidecar/mod.rs:3331,3398,3419,3661,5866`;
  `crates/flex-odbc-server/src/tests.rs:169,272`.
- **New host constants (Slice 1).** `SQL_PARAM_SUCCESS` (0),
  `SQL_PARAM_SUCCESS_WITH_INFO` (1), `SQL_PARAM_ERROR` (2),
  `SQL_PARAM_UNUSED` (3), `SQL_PARAM_DIAG_UNAVAILABLE` (4),
  `SQL_PARAM_PROCEED` (0), `SQL_PARAM_IGNORE` (1),
  `SQL_PARAM_BIND_BY_COLUMN` (0), `SQL_PARC_BATCH` (1),
  `SQL_PARC_NO_BATCH` (2), `SQL_PAS_BATCH` (1), `SQL_PAS_NO_BATCH` (2),
  `SQL_PAS_NO_SELECT` (3) in `sdk/src/odbc/mod.rs` (the `SQL_ROW_*` constants
  already exist at `:351-357`).
- **Docs.** `docs/developer/sidecar-guide.md` §5–§6 (wire contract),
  `docs/developer/conformance-matrix.md` (parameter-array rows),
  `docs/audits/compliance/agreed-findings.md` C4-19 (addressed),
  `docs/test-specs/phase-3/sql-bind-parameter.md` (Slice 0 contract),
  `docs/test-specs/phase-10/type-binding-conformance.md` Part 4 4.7–4.10
  (gate disposition revised by the implementation task's Slice 0 fixture
  commit), `docs/test-specs/phase-5/sql-array-binding.md` (deferred list
  updated). The deferred entry
  `DEF-2026-12-17-parameter-arrays-are-single-row-an-apd-a` is closed by lane
  2's `close-deferred-entries-lane1` after this ADR lands; this task does not
  edit `docs/tracking/items/` or `docs/tracking/items/2026-12/`.

## 8. Staged implementation slices

- **Slice 0 (spec fixture, the `parameter-arrays` task's fixture commit).**
  Revise `docs/test-specs/phase-3/sql-bind-parameter.md` (and the phase-10
  Part 4 4.7–4.10 gate disposition) to pin the contract: the host-owned
  attributes, the capability bit, the wire shape, the status/processed/
  operation arrays, the `07002`/`HY000` rules, the per-row diagnostics, the
  `SQLGetInfo` values, and the mock/sample behavior. This ADR task does not
  edit the spec (touches `docs/adr/` only).
- **Slice 1 (host-owned attributes + capability + wire + mock/samples/
  server-crate + tests).** Move the six `SQL_ATTR_PARAM*` attributes to
  host-owned APD/IPD header state (including the `rows_processed_width` tag
  and the `SQLGetStmtAttr` widths); add the new constants; add the two
  capability bits, `Parameter.values`, `OperationResponse.parameter_rows`, and
  `ParameterRowResult` in `proto/driver.proto`; update `sdk/src/sidecar.rs`
  capability plumbing and the exhaustive literals listed in §7; update the
  mock (including `MOCK_SIDECAR_WITHHOLD_PARAMETER_ARRAYS`), Java sample,
  C#/Rust sample literals, server-crate literals, and the attribute tests; the
  host sends `values` and handles the reply when the sidecar advertises the
  bit, and keeps the `HYC00` gate otherwise. The Slice 1 tests cover the
  operation-array ignore/proceed values and the `SQL_ROW_NOROW`/unrecognized
  fallback. Data-at-execution arrays and output-capable arrays are gated with
  `HYC00` before any request until Slice 3 (the host checks
  `data_at_execution`/`has_output` with an array size above one). This is the
  core implementation.
- **Slice 2 (per-set results and row counts).** `SQL_PAS_BATCH`/
  `SQL_PARC_BATCH` per-set results and row counts through the batch queue
  (`more_results`), `SQLRowCount` per set, `SQLMoreResults` stepping,
  `SQLGetInfo` `SQL_PARAM_ARRAY_ROW_COUNTS`/`SQL_PARAM_ARRAY_SELECTS` values.
- **Slice 3 (output parameters and data-at-execution).** Per-set
  output-parameter write-back; data-at-execution with arrays (`SQL_NEED_DATA`
  processed pointer, `SQLParamData` scalar token, per-set assembly).
- **Slice 4 (docs).** Update `docs/developer/sidecar-guide.md`,
  `docs/developer/conformance-matrix.md`, `docs/audits/compliance/agreed-findings.md`
  C4-19, and the deferred closure (lane 2's `close-deferred-entries-lane1`).

## Follow-ups

- The `parameter-arrays` implementation task (depends on this ADR) implements
  the slices in §8.
- The phase-3 spec revision (Slice 0) and the phase-10 Part 4 gate disposition
  update.
- The deferred entry closure (`close-deferred-entries-lane1`).
- The `SQL_NEED_DATA` array path and per-set output parameters if not in the
  first implementation slice.
- The `SQL_PARAM_ARRAY_ROW_COUNTS`/`SQL_PARAM_ARRAY_SELECTS` values and the
  `SQLGetInfo` tests.
- The dual-path removal (owner decides the timing; after every supported
  sidecar advertises `supports_parameter_arrays`).
- The `SQL_ATTR_PARAMSET_SIZE` set-time `HYC00` probe test and the
  `MOCK_SIDECAR_WITHHOLD_PARAMETER_ARRAYS` test.
