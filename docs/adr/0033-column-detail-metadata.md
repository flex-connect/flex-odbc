# 0033 — Additive column detail metadata on the result wire

- **Status:** Proposed
- **Implementation:** implemented — `sdk/src/odbc/descriptor/field.rs`, `proto/result.proto`
- **Date:** 2026-12-21
- **Deciders:** project owner (direction and sign-off), task architect (design)
- **Related:** ADR 0003 (ODBC object model; descriptors), ADR 0006
  (descriptor-field API), ADR 0007 (gRPC transport; additive evolution),
  ADR 0010 (cursors; the synthesized bookmark record), ADR 0026 (type-info
  request; the host's current type metadata), ADR 0028 (hello capability
  advertisement; the mechanism-present, default-empty mock precedent),
  `docs/test-specs/phase-1/sql-col-attribute.md`,
  `docs/test-specs/phase-1/sql-describe-col.md`,
  `docs/test-specs/phase-5/sql-get-desc-field.md`,
  `docs/test-specs/phase-5/sql-get-desc-rec.md`,
  `docs/test-specs/phase-10/column-detail-metadata.md` (the Slice 0 fixture
  contract), `docs/test-specs/phase-10/wire-evolution.md`,
  `docs/developer/sidecar-guide.md` §7, `proto/result.proto`,
  `sdk/src/odbc/descriptor/field.rs`, `sdk/src/odbc/descriptor/record.rs`,
  `sdk/src/odbc/descriptor/mod.rs`,
  `sdk/src/odbc/ffi/statement/{fetch.rs,descriptor.rs,exec.rs,catalog.rs,mod.rs}`,
  `sdk/src/odbc/handles/statement.rs`, `sdk/src/odbc/type_info.rs`,
  `test-harness/src/bin/mock_sidecar/`, `test-harness/src/lib.rs`,
  `test-harness/tests/{ffi_statement_split.rs,large_file_splits.rs}`,
  `crates/flex-odbc-proto/`, `crates/flex-odbc-server/`, `samples/`,
  `tools/perf/`
- **Amends:** the phase-1 SQLColAttribute derived-fields table and
  SQLDescribeCol IRD-materialization description, and the phase-5
  SQLGetDescField and SQLGetDescRec IRD descriptions, effective with Slice 1
  (ADR 0033): a result `Column` may now supply any of the thirteen detail
  values, which take precedence over the current host-derived value; the
  fallback for an absent value is the existing derived value, unchanged.
  `docs/test-specs/phase-10/column-detail-metadata.md` is this task's Slice 0
  fixture contract (revised with a `Fixture-Revision:` commit for the grill
  findings) and lands before this ADR commit; its contract sections are marked
  "effective with Slice 1 (ADR 0033)". No accepted ADR decision is rewritten.
- **Wire impact:** additive. `Column` in `proto/result.proto` gains
  `ColumnDetail detail = 7`; new `message ColumnDetail` with thirteen proto3
  `optional` fields (`type_name = 1`, `local_type_name = 2`,
  `base_catalog_name = 3`, `base_schema_name = 4`, `base_table_name = 5`,
  `base_column_name = 6`, `updatable = 7`, `searchable = 8`,
  `case_sensitive = 9`, `auto_unique_value = 10`, `fixed_prec_scale = 11`,
  `unsigned = 12`, `num_prec_radix = 13`). No new `Request.body` entry, no
  governed operation, no `crates/flex-odbc-proto/build.rs` classification
  change, no new request or response message, and no `PROTOCOL_VERSION` bump.
  Old sidecars omit `detail`; old hosts ignore unknown field 7.
- **Grill:** required — [notes](grill-notes/0033-column-detail-metadata-grill-notes.md)

## Context

`SQLDescribeCol`, `SQLColAttribute`, `SQLGetDescField`, and `SQLGetDescRec`
all read the statement's implementation row descriptor (IRD). The host
materializes the IRD once per result from the wire `Column` records
(`sdk/src/odbc/descriptor/mod.rs`: `Descriptor::materialize` at `:639`; the
record constructor `DescriptorRecord::metadata`), and every entrypoint reads
that one record:

- `SQLDescribeCol`/`SQLDescribeColW` read the five core outputs
  (`sdk/src/odbc/ffi/statement/fetch.rs`: `describe_col`).
- `SQLColAttribute`/`SQLColAttributeW` read numeric fields through
  `DescriptorRecord::numeric_attribute` and character fields through
  `DescriptorRecord::character_attribute`
  (`sdk/src/odbc/descriptor/record.rs:180-390`).
- `SQLGetDescField`/`SQLGetDescFieldW` read the same numeric and character
  attributes through `descriptor_numeric` and `character_attribute`
  (`sdk/src/odbc/ffi/statement/descriptor.rs`).
- `SQLGetDescRec`/`SQLGetDescRecW` read the seven fixed record fields
  (`SQL_DESC_NAME`, `TYPE`, `DATETIME_INTERVAL_CODE`, `OCTET_LENGTH`,
  `PRECISION`, `SCALE`, `NULLABLE`) through `desc_rec_numeric`.

Today the wire `Column` (`proto/result.proto:13-25`) carries only `name`,
`type_code`, `column_size`, `decimal_digits`, the legacy `nullable` bool, and
the additive `optional int32 nullability = 6`. The host therefore derives every
other descriptor field from `type_code` alone:

- `SQL_DESC_TYPE_NAME` and `SQL_DESC_LOCAL_TYPE_NAME` come from the fixed
  `type_name(type_code)` table in `sdk/src/odbc/descriptor/field.rs:329-352`
  (`SQL_TYPE_TIMESTAMP` -> `"datetime"`, `SQL_GUID` -> `""`, unknown codes ->
  `""`), and both fields return the same string.
- `SQL_DESC_CATALOG_NAME`, `SCHEMA_NAME`, `TABLE_NAME`, `BASE_TABLE_NAME`, and
  `BASE_COLUMN_NAME` are always `""`.
- `SQL_DESC_UPDATABLE` is always `2` (`SQL_ATTR_READWRITE_UNKNOWN`),
  `CASE_SENSITIVE`, `AUTO_UNIQUE_VALUE`, and `FIXED_PREC_SCALE` are always
  `0`, `SEARCHABLE`, `UNSIGNED`, and `NUM_PREC_RADIX` are derived from the
  type family.

The reference defines these as driver/sidecar-supplied metadata: the type
name is "data source-dependent" (`SQL_DESC_TYPE_NAME`), the base object names
identify the base table and column (`SQL_DESC_BASE_COLUMN_NAME`,
`BASE_TABLE_NAME`, `CATALOG_NAME`, `SCHEMA_NAME`, `TABLE_NAME`), and the
attributes describe the result column's updatability, searchability, case
sensitivity, auto-uniqueness, fixed precision/scale, signedness, and radix
(`SQL_DESC_UPDATABLE`, `SEARCHABLE`, `CASE_SENSITIVE`, `AUTO_UNIQUE_VALUE`,
`FIXED_PREC_SCALE`, `UNSIGNED`, `NUM_PREC_RADIX`). A sidecar backend knows its
own type names (for example SQL Server `uniqueidentifier` for `SQL_GUID`, or a
backend-specific timestamp spelling), base table/column, and column attributes;
the host has no way to learn them over the current wire. The host-derived
fallback stays necessary for every sidecar that predates this change, for
host-synthesized columns (the bookmark record and `SQLGetTypeInfo`), and for
any field a backend chooses not to report.

Two pre-existing host behaviors matter to this decision and are preserved, not
fixed, by it:

- `SQL_DESC_UPDATABLE` is declared `SQLSMALLINT` by the reference, but the
  host's existing `descriptor_field_width` writes 4 bytes (`SQLUINTEGER`) for
  it (`sdk/src/odbc/ffi/statement/descriptor.rs:1044-1067`). Slice 1 preserves
  the existing ABI width as a pre-existing deviation; this ADR does not change
  descriptor widths.
- The existing fallback for `SQL_DESC_NUM_PREC_RADIX` returns 10 for
  `SQL_BIT`, while the reference says 0 for every non-numeric type. The
  fallback is preserved for absent-field compatibility; a sidecar that wants
  the reference value supplies `num_prec_radix = 0`.

The phase-10 `column-detail-metadata` fixture spec
(`docs/test-specs/phase-10/column-detail-metadata.md`) pins the observable
contract: the exact wire shape, per-entrypoint behavior, the fallback table,
the malformed-value rule, the test matrix, and the staged slices. This ADR
records the decision and its consequences. It is docs-only; the wire change
and implementation are the follow-up task `column-detail-metadata`.

## Decision

### 1. Wire shape: one additive `ColumnDetail` submessage on `Column`

Add to `proto/result.proto` (field 7 on `Column` is next free; no existing
field is renumbered or reused):

```proto
message Column {
    // ... existing fields 1..6 unchanged ...
    // Optional column detail metadata (ADR 0033). Absent or absent fields
    // fall back to the host-derived values; a present field is reported
    // verbatim. Additive, no PROTOCOL_VERSION bump.
    ColumnDetail detail = 7;
}

// One result column's sidecar-supplied descriptor metadata (ADR 0033).
// Every field is optional: absence selects the host-derived fallback, and a
// present empty string is a value, not an absence.
message ColumnDetail {
    optional string type_name = 1;
    optional string local_type_name = 2;
    optional string base_catalog_name = 3;
    optional string base_schema_name = 4;
    optional string base_table_name = 5;
    optional string base_column_name = 6;
    optional int32 updatable = 7;
    optional int32 searchable = 8;
    optional bool case_sensitive = 9;
    optional bool auto_unique_value = 10;
    optional bool fixed_prec_scale = 11;
    optional bool unsigned = 12;
    optional int32 num_prec_radix = 13;
}
```

- **Message placement and classification.** `ColumnDetail` lives in
  `proto/result.proto` beside `Column`; `Result.columns` is already carried by
  `OperationResponse.result` for prepare, execute, `SQLMoreResults`, and
  catalog replies. No `Request.body` oneof arm is added, so
  `crates/flex-odbc-proto/build.rs`'s `GOVERNED`/`EXEMPT` lists and
  `authorization.rs` are unchanged.
- **Field numbering.** `Column` field 7 is new. `ColumnDetail` fields 1–13
  are new in their own message namespace; no existing field in any message
  moves. If a later change needs another detail field, it takes field 14 in
  `ColumnDetail` or a new additive `Column` field.
- **Presence.** `Column.detail` is a message field: an absent `detail` means
  all thirteen fields take the fallback. Every scalar field inside
  `ColumnDetail` is proto3 `optional`, so presence is explicit per field: a
  present `detail` with an absent field falls back for that field alone. A
  present empty string (`type_name = ""`) is a value, not an absence; the host
  reports `""` and does not fall back to the derived name. Boolean attributes
  are `optional bool`, so `false` is a supplied value distinct from absence.
- **Field-to-descriptor mapping.** Each field supplies one ODBC descriptor
  field, except `base_table_name`, which supplies both `SQL_DESC_TABLE_NAME`
  and `SQL_DESC_BASE_TABLE_NAME`:

  | `ColumnDetail` field | Descriptor field(s) |
  |---|---|
  | `type_name` | `SQL_DESC_TYPE_NAME` |
  | `local_type_name` | `SQL_DESC_LOCAL_TYPE_NAME` |
  | `base_catalog_name` | `SQL_DESC_CATALOG_NAME` |
  | `base_schema_name` | `SQL_DESC_SCHEMA_NAME` |
  | `base_table_name` | `SQL_DESC_TABLE_NAME` and `SQL_DESC_BASE_TABLE_NAME` |
  | `base_column_name` | `SQL_DESC_BASE_COLUMN_NAME` |
  | `updatable` | `SQL_DESC_UPDATABLE` |
  | `searchable` | `SQL_DESC_SEARCHABLE` |
  | `case_sensitive` | `SQL_DESC_CASE_SENSITIVE` |
  | `auto_unique_value` | `SQL_DESC_AUTO_UNIQUE_VALUE` |
  | `fixed_prec_scale` | `SQL_DESC_FIXED_PREC_SCALE` |
  | `unsigned` | `SQL_DESC_UNSIGNED` |
  | `num_prec_radix` | `SQL_DESC_NUM_PREC_RADIX` |

  One `base_table_name` feeds both table-name fields because the reference
  defines `SQL_DESC_BASE_TABLE_NAME` as the base table that contains the
  column. The SQLColAttribute page defines `SQL_DESC_TABLE_NAME` as "the name
  of the table that contains the column" (driver-dependent for a view), so for
  a view the two can legitimately differ; this slice collapses that
  distinction as a recorded limitation. Split rule: a future additive
  `table_name` field supplies `SQL_DESC_TABLE_NAME` and overrides the dual
  mapping, while `base_table_name` remains the source of
  `SQL_DESC_BASE_TABLE_NAME`.
- **Value sets.** `updatable` is `SQL_ATTR_READ_ONLY` 0, `SQL_ATTR_WRITE` 1,
  or `SQL_ATTR_READWRITE_UNKNOWN` 2. `searchable` is `SQL_PRED_NONE` 0,
  `SQL_PRED_CHAR` 1, `SQL_PRED_BASIC` 2, or `SQL_PRED_SEARCHABLE` 3.
  `num_prec_radix` is 0, 2, or 10. Boolean fields map `SQL_FALSE` 0 /
  `SQL_TRUE` 1. The reference spelling variance
  (`SQL_ATTR_READONLY`/`SQL_ATTR_WRITE` on the SQLColAttribute page,
  `SQL_ATTR_READ_ONLY`/`SQL_ATTR_WRITE` on the SQLSetDescField page) denotes
  the same 0/1/2 values; the host uses the numeric values.
- **No cross-validation.** Supplied values are the backend's reported
  attributes and are used verbatim; the host validates only the documented
  value sets above and does not check a value against `type_code`,
  `column_size`, or another field. A sidecar is responsible for sending values
  consistent with the reference's type rules for its reported SQL type (for
  example `num_prec_radix = 0` for `SQL_BIT`, `fixed_prec_scale = true` only
  for an exact numeric column with fixed precision and nonzero scale, or
  `unsigned = true` for a non-numeric or unsigned type); a reference-
  inconsistent supplied value is a sidecar defect, not a host fallback, and
  the host reports it verbatim.
- **Strings and ABI encoding.** Strings are any valid UTF-8, including empty
  and longer than the reference's advisory `VARCHAR(128)` width for
  `SQL_DESC_LOCAL_TYPE_NAME` (`SQL_DESC_CATALOG_NAME` and
  `SQL_DESC_SCHEMA_NAME` are explicitly not limited to 128 characters). There
  is no semantic length cap; the wire message's existing 64 MiB bound is the
  limit, and the implementation encodes each supplied string once (a single
  pass, not per-character re-encoding). The internal descriptor value is the
  supplied UTF-8 string verbatim; at the ABI boundary the existing character
  rules apply: ANSI encodes to the active code page (`CP_ACP`, unrepresentable
  characters become `?`, `StringLengthPtr` is the CP_ACP byte count), wide is
  exact UTF-16LE, and `BufferLength` controls truncation (`01004`).
- **No `PROTOCOL_VERSION` bump.** This is additive optional data on an
  existing message. An old sidecar omits field 7 and the host falls back; an
  old host ignores field 7 and keeps its derived values. No new request or
  capability bit is needed because the host never asks for the metadata: it
  is part of the `Result` the sidecar already returns. Forward-compatibility
  consequence: an old host succeeds on a result carrying `detail`, while a
  new host rejects a present out-of-set numeric value with `HY000`; a sidecar
  must therefore send only the documented value sets (or omit the field). A
  Slice 2 backend sends valid sets and needs no capability detection.

### 2. Fallback: absent means the current host-derived value

When `detail` or a field is absent, the host reproduces the current value
exactly (the fixture's Part 3 table pins every row from
`descriptor/record.rs` and `descriptor/field.rs`):

- `type_name` falls back to `type_name(type_code)` (`SQL_TYPE_TIMESTAMP` ->
  `"datetime"`, `SQL_GUID` -> `""`, unknown -> `""`). A sidecar that supplies
  `type_name` for a `SQL_GUID` column reports that string verbatim (for
  example `"uniqueidentifier"`); a supplied `type_name` for
  `SQL_TYPE_TIMESTAMP` replaces `"datetime"` verbatim.
- `local_type_name` falls back to the resolved `type_name`: a supplied
  `local_type_name`, else the supplied `type_name` if present, else
  `type_name(type_code)`. This preserves the current host behavior when
  `type_name` is absent and avoids a misleading localized name when a sidecar
  supplies a native `type_name`; a sidecar that wants a distinct localized
  name supplies it (and `""` for "no localized name").
- The base names fall back to `""`.
- `updatable` falls back to 2; `searchable` falls back to 3 for character
  families and 2 otherwise; `case_sensitive`, `auto_unique_value`, and
  `fixed_prec_scale` fall back to 0; `unsigned` falls back to 0 for exact and
  approximate numeric families and 1 otherwise (including `SQL_BIT`);
  `num_prec_radix` falls back to 2 for approximate numeric, 10 for exact
  numeric or `SQL_BIT`, and 0 otherwise (the `SQL_BIT` 10 is the pre-existing
  deviation noted above; a supplied 0 corrects it).
- Host-synthesized `Column`s carry no `detail` and therefore take the
  fallback: the bookmark record (column 0, synthesized in
  `descriptor/mod.rs`) and the `SQLGetTypeInfo` catalog result
  (`sdk/src/odbc/type_info.rs:358`). Sidecar-backed catalog replies
  (`SQLTables`, `SQLColumns`, `SQLPrimaryKeys`, and the other catalog
  requests) carry the sidecar's `Result.columns` and follow the same presence
  rules and malformed-detail gate as any other result; a sidecar may supply
  detail on a catalog reply, and an old sidecar omits it.
- The mock sidecar's default replies omit `detail`; no existing scenario,
  mock reply, sample, or capture changes its outcome. Only new tests that opt
  in populate `detail`.

### 3. Host materialization: one IRD record, all entrypoints agree

- `Descriptor::materialize` changes its return type from `bool` to
  `Result<(), MaterializeError>` with `Nullability` and `Detail` variants
  (name illustrative), so the caller can keep the existing "invalid column
  nullability" message for malformed nullability and report a detail-specific
  message for malformed detail. Production callers to update:
  `sdk/src/odbc/ffi/statement/exec.rs:473`,
  `sdk/src/odbc/ffi/statement/mod.rs:348`,
  `sdk/src/odbc/handles/statement.rs:1144,1209`,
  `sdk/src/odbc/ffi/statement/catalog.rs:83`; update the `debug_assert!`
  call sites and the existing `assert!(...materialize(...))` tests.
- `DescriptorRecord` carries the resolved detail values;
  `DescriptorRecord::metadata(Column)` resolves each field once — supplied
  value or fallback — when the IRD is materialized. `numeric_attribute` and
  `character_attribute` read the resolved value before their existing
  derivation, so `SQLColAttribute`/`W` and `SQLGetDescField`/`W` return
  identical **values** for the thirteen detail fields; each entrypoint keeps
  its existing ABI width and ODBC-version mapping (for example
  `SQL_DESC_CONCISE_TYPE` is mapped by `SQLColAttribute` for ODBC 2.x and
  numeric widths differ by descriptor field). `descriptor_numeric` keeps its
  application-override precedence for the fields it already overrides.
- `SQLDescribeCol`/`W` and `SQLGetDescRec`/`W` expose no detail field: their
  outputs are unchanged for the same core `Column` fields. They share the
  IRD, so they stay consistent with the record and the malformed-reply gate.
- Materialization happens once per result on prepare, execute,
  `SQLExecDirect`, `SQLMoreResults`, catalog install, and when
  `SQLCloseCursor`/`SQLFreeStmt(SQL_CLOSE)` restores a prepared statement's
  IRD. No entrypoint performs a second derivation.
- Non-IRD descriptors (ARD, APD, IPD, explicit descriptors) have no wire
  detail and are unchanged; the IPD parameter metadata path
  (`ParameterMetadata`) is out of scope for this ADR and named as a follow-up.
  The driver-defined IRD fields `SQL_DESC_LITERAL_PREFIX`,
  `SQL_DESC_LITERAL_SUFFIX`, `SQL_DESC_DISPLAY_SIZE`, and `SQL_DESC_LABEL`
  also stay host-derived in this slice; a later additive field can cover them
  if a backend needs to override them.

### 4. Malformed detail values: `HY000`, nothing installed

The existing malformed-nullability rule extends to the detail fields:

- A present `updatable` outside `{0, 1, 2}`, a present `searchable` outside
  `{0, 1, 2, 3}`, or a present `num_prec_radix` outside `{0, 2, 10}`
  (including any negative value) makes the result malformed.
- The host validates the whole result inside the `materialize` gate before
  any record is installed, so a malformed detail value in any column rejects
  the whole result and the gate itself leaves existing IRD records untouched;
  there is no partial fallback and no per-column or per-entrypoint behavior.
  The operation-level post-failure state follows the existing path:
  - `SQLPrepare` clears the IRD before the request (`exec.rs:447-449`), so a
    malformed detail leaves an empty IRD and the statement unprepared; a
    later describe is `HY010`.
  - `SQLExecDirect` clears the IRD via `begin_exec_direct`
    (`handles/statement.rs:1159-1162`) before the request, leaving no result
    and no IRD.
  - A sidecar-backed catalog call clears the IRD before the request
    (`handles/statement.rs:1172-1176`, `ffi/catalog.rs:390`), leaving an
    empty IRD.
  - `SQLExecute` keeps the prepared IRD on a failed execute
    (`exec.rs:842`).
  - `SQLMoreResults` discards the current result per the existing next-result
    rule.
- The operation that would have installed the result returns
  `SQL_ERROR`/`HY000` with a message naming the invalid column detail (the
  existing "The sidecar returned an invalid column nullability" message stays
  for malformed nullability).
- Booleans are proto `bool` and strings are valid UTF-8 by proto3, so they
  have no malformed case beyond the wire decoder's existing handling.

### 5. Impact on the proto crate, mock, server crate, and samples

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

### 6. Staged implementation slices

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

## Consequences

- Every existing sidecar, mock reply, sample, scenario, and capture keeps its
  current behavior: absent `detail` reproduces the host-derived values
  exactly, and the fallback table is the fixture.
- A sidecar can report backend-specific type names (including GUID and
  TIMESTAMP spellings), base catalog/schema/table/column, and column
  attributes through all four entrypoints without a new request, a capability
  bit, or a `PROTOCOL_VERSION` bump. Old hosts ignore field 7 harmlessly.
- `SQLDescribeCol` and `SQLGetDescRec` remain unchanged by design; the detail
  metadata is observable through `SQLColAttribute` and `SQLGetDescField`,
  which now share one materialized IRD record.
- A malformed present detail value is a `HY000` malformed reply and installs
  nothing, consistent with malformed nullability; a sidecar must omit a
  field it does not know rather than send a placeholder outside the value
  sets. An old host ignores the field and succeeds, so a Slice 2 sidecar must
  not rely on a new host's validation to catch a bad value.
- The change is additive across the proto, mock, server crate, and samples;
  no baseline or `REQUIRED_SCENARIOS` change is needed. The phase-10 spec is
  the fixture for the follow-up task.
- Three pre-existing/limited behaviors are preserved and recorded here rather
  than changed: the 4-byte `SQL_DESC_UPDATABLE` host write (reference declares
  `SQLSMALLINT`), the `SQL_BIT` `num_prec_radix` fallback 10 (reference says 0
  for non-numeric), and one `base_table_name` collapsing
  `SQL_DESC_TABLE_NAME`/`SQL_DESC_BASE_TABLE_NAME` for views. They are
  candidates for a separate cleanup/deferred task; Slice 1 does not change
  them.
- The IRD can report a backend-native type name while the IPD
  (`ParameterMetadata`, four fields) stays host-derived until the separate
  IPD follow-up; no host or wire change to the IPD is made here.
- No deferred entry is needed for this decision; the implementation is queued
  as `column-detail-metadata`.

## Alternatives

- **Direct optional fields on `Column` (fields 7–19) instead of a
  `ColumnDetail` submessage.** Rejected: either is additive and wire-safe,
  but a submessage groups the thirteen related metadata fields, keeps
  `Column`'s core identity fields (name, type, size, digits, nullability)
  together, lets one absent message mean "all fallback", and leaves room for
  future detail fields without extending `Column` itself. The fixture
  contract is identical either way.
- **A separate `base_table_name`/`table_name` pair in this slice.** Rejected
  for this slice: the reference's `SQL_DESC_BASE_TABLE_NAME` is the base
  table that contains the result column, and one wire field keeps the logical
  set at thirteen; the SQLColAttribute wording difference for views is
  recorded as a limitation with a future split rule.
- **A capability bit or a new `describe_column` request.** Rejected: the
  metadata rides on the existing `Result`; a request would add a round trip,
  contradict the host-local descriptor model (`SQLDescribeCol` and
  `SQLGetDescField` send nothing today), and require a new governed
  operation. Additive presence on `Column` is sufficient for old/new peers.
- **Cross-validating detail values against `type_code` or the ODBC
  reference.** Rejected: the backend owns its type names and attributes;
  cross-checks would reject legitimate backend truth (for example an
  unsigned character column or a backend-specific type name). Only the
  documented numeric value sets are validated as malformed; a sidecar is
  responsible for reference-consistent values.
- **Strict per-field `local_type_name` fallback to `type_name(type_code)`
  even when `type_name` is supplied.** Rejected: it would report a misleading
  localized name (for example `""` for a supplied GUID type name or `"int"`
  for a supplied `"INTEGER"`). The fallback uses the resolved type name,
  which is still the current host-derived value when `type_name` is absent.
- **Per-field fallback for out-of-set detail values instead of `HY000`.**
  Rejected: malformed nullability already rejects a malformed present value
  with `HY000`, the value sets are small and ODBC-fixed, and an absent field
  remains the compatible path. The forward-compat consequence (old host
  succeeds, new host rejects) is recorded above and Slice 2 backends must
  send valid sets.
- **`int32` booleans / enum-typed numeric fields.** Rejected: proto `bool`
  expresses the ODBC `SQL_TRUE`/`SQL_FALSE` fields naturally and cannot be
  malformed; `int32` keeps the ODBC numeric value sets (`updatable`,
  `searchable`, `num_prec_radix`) explicit and validated.
- **A semantic string length cap (for example 128).** Rejected: the
  reference's `VARCHAR(128)` is advisory and only `SQL_DESC_LOCAL_TYPE_NAME`
  has it (`SQL_DESC_CATALOG_NAME`/`SCHEMA_NAME` are explicitly unlimited);
  the host has no semantic reason to reject a longer name, and single-pass
  encoding plus the existing 64 MiB wire bound address the cost concern.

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
  `docs/deferred/open.md` or its archive).
- Any `.claude/rules/wire-protocol.md` rule text for the new `ColumnDetail`
  fields is an operator-applied draft through the architect, not a lane edit.
