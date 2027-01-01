# ADR 0033 notes — Additive column detail metadata on the result wire

Companion notes for [ADR 0033](../0033-column-detail-metadata.md). Extracted 2027-01-01.
The ADR is the decision record; this file holds non-decision material only
(implementation status, staged slices, effect lists, follow-ups, migration,
roadmap amendment, tests and documentation).

## 5. Impact on the proto crate, mock, server crate, and samples

- **Proto crate.** `crates/flex-odbc-proto` generates Rust bindings only
  (`build.rs:218`); `tests/wire.rs` adds round-trip and presence tests;
  `tests/schema_compat.rs` (`PROTO_COMPAT_BASE=main`) passes because the
  change is additive with no `PROTOCOL_VERSION` change. No field is
  renumbered or removed. C# and Java generate their bindings from
  `proto/*.proto` at their own build (`samples/csharp-sample/src/Sidecar.csproj`,
  `samples/java-sample/pom.xml`); no bindings are checked in and no source
  edit is required there.
- **Mock sidecar.** `test-harness/src/bin/mock_sidecar/mod.rs` holds the bulk
  of the production `Column` literals (`demo_result`, `batch_select_result`,
  `direct_query_result`, and fixture columns); `handlers/statement.rs`
  constructs them in `known_result` and `handlers/catalog.rs` in its catalog
  closures (`modeled_batch_select` is a predicate, not a `Column` site).
  Every literal gains `detail: None` (or `..Default::default()`). The default
  reply omits detail, so every existing conformance test reads the fallback
  unchanged; new tests opt in through the mock (a fixture/detail path and the
  new `test-harness/tests/statement_column_detail.rs`). The direct-FFI harness
  currently does not load `SQLColAttributeW` (`test-harness/src/lib.rs:2997`)
  and has no `col_attribute_character_w` method (`:1303-1313`); Slice 1 adds
  the symbol load/field and the `DriverApi`/free-function method (the DM proxy
  already loads it at `dm.rs:322`).
- **Server crate.** `crates/flex-odbc-server` builds no `Column` today and
  passes `Result` through; it compiles against the regenerated proto with no
  behavior change. Any test literal that constructs `Column` adds
  `detail: None`.
- **Samples.** `samples/rust-sample/src/view/result_projection.rs` constructs
  an exhaustive `Column` literal and adds `detail: None` (or
  `..Default::default()`); the C# and Java samples use generated
  initializers/builders and keep their current behavior (no detail supplied).
  No sample behavior change is required in Slice 1.
- **Perf mock.** `tools/perf/src/mock/result.rs` and `tools/perf/src/page.rs`
  construct `Column` literals; they gain `detail: None` so the workspace
  compiles (the perf crate's tests stay outside the gate; CI's Build job is
  the authority).
- **Every exhaustive Rust `Column` literal in the workspace (production and
  test)** gains `detail: None` (or `..Default::default()`). Besides the sites
  above this includes the production host-synthesis literal in
  `sdk/src/odbc/type_info.rs:358` and the test literals in
  `sdk/src/odbc/descriptor/mod.rs`, `sdk/src/odbc/ffi/statement/mod.rs`,
  `crates/flex-odbc-proto/tests/wire.rs`,
  `test-harness/tests/grpc_conformance.rs`, and
  `test-harness/tests/statement_column_nullability.rs`.
- **Guard tests.** The new split tests update
  `test-harness/tests/ffi_statement_split.rs` (`STATEMENT_TESTS`) and
  `test-harness/tests/large_file_splits.rs` (`STATEMENT_TEST_COUNT`/
  `CATALOG_TEST_COUNT`).
- **Documentation.** Slice 1 updates `docs/developer/sidecar-guide.md` §7
  with the optional fields, the fallback table, the ANSI/wide encoding rule,
  and the malformed rule, and reconciles the phase-1/phase-5 specs where they
  list the derived/empty values. Any `.claude/rules/wire-protocol.md` wording
  change is an operator-applied draft through the architect, not a lane edit.

## 6. Staged implementation slices

- **Slice 0 (this task, docs-only).** This ADR and the phase-10 fixture spec
  `docs/test-specs/phase-10/column-detail-metadata.md` (with its
  `Fixture-Revision:` commit for the grill findings). No code, proto,
  baseline, mock, sample, or `.claude/` change.
- **Slice 1 (follow-up task `column-detail-metadata`).** Add `ColumnDetail`
  and `Column.detail = 7` to `proto/result.proto`; implement the host
  materialization (`materialize` error enum), validation, and fallback in
  `sdk/src/odbc/descriptor/` and `sdk/src/odbc/ffi/statement/`; update every
  exhaustive Rust `Column` literal in production and tests (including
  `sdk/src/odbc/type_info.rs:358`), the mock, server crate, samples, and perf
  mock; add the proto wire/schema tests, host unit tests (including
  `materialize` error and non-ASCII ANSI/wide strings), ABI tests (asserting
  the existing host width for `SQL_DESC_UPDATABLE`), and the mock-sidecar
  conformance tests from the phase-10 spec (including catalog detail and
  malformed replies for prepare/execute/exec-direct/more-results/catalog);
  update the harness `SQLColAttributeW` symbol/method and the guard test
  lists; update `docs/developer/sidecar-guide.md` §7 and reconcile the
  phase-1/phase-5 specs. No `PROTOCOL_VERSION` bump and no capture change.
- **Slice 2 (future, separate task).** Have sidecar backends populate the
  detail fields where they know native type names, base objects, and column
  attributes (for example SQL Server `uniqueidentifier` for `SQL_GUID`, real
  base table/column names, updatability, and searchability). No host or wire
  change is required; this ADR's fallback keeps absent fields working until a
  backend opts in. A backend must send only the documented value sets.

## Follow-ups

- Implement Slice 1 as the queued task `column-detail-metadata` against the
  phase-10 fixture spec.
- Reconcile the phase-1 `sql-col-attribute.md` / `sql-describe-col.md` and
  phase-5 `sql-get-desc-field.md` / `sql-get-desc-rec.md` derived-value
  descriptions in Slice 1.
- Update `docs/developer/sidecar-guide.md` §7 in Slice 1.
- Add a separate future ADR/task for optional IPD/`ParameterMetadata` detail
  (the reference's IPD `TYPE_NAME`, `LOCAL_TYPE_NAME`, `CASE_SENSITIVE`,
  `FIXED_PREC_SCALE`, `UNSIGNED`, `NUM_PREC_RADIX`) and the IRD/IPD
  type-name divergence risk.
- Record the pre-existing `SQL_DESC_UPDATABLE` 4-byte host write and the
  `SQL_BIT` `num_prec_radix` fallback 10 as documented deviations in the
  deferred log through the operator/later task (this lane task does not edit
  `docs/tracking/items/` or its archive).
- Any `.claude/rules/wire-protocol.md` rule text for the new `ColumnDetail`
  fields is an operator-applied draft through the architect, not a lane edit.
