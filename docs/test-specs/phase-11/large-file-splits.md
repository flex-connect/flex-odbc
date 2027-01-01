# Large file splits (Phase 11, tooling)

Plan task: `11-large-file-splits`. Findings: Grok 07 G7-8 (H7).

This is a **tooling** fixture, not an ODBC function capture. There is no ODBC
reference URL and no Reference digest is needed. There is no SQL Server
scenario, no `ScenarioDefinition`, no `REQUIRED_SCENARIOS` change, no baseline
JSON, no `PENDING_REPLAY` work, and no `docs/archive/deferred.md` change. Nothing under
`tools/sqlserver-baseline/`, `test-data/expected/`, or `docs/archive/deferred.md`
changes. The tester changes only this spec and
`test-harness/tests/large_file_splits.rs`; the coder performs the four splits
and updates the manifests and module declarations.

## Scope

In scope (pure moves, no logic or behavior change):

1. **ABI tests split.** Split `sdk/abi-tests/tests/statement.rs` and
   `sdk/abi-tests/tests/catalog.rs` into per-function-group integration test
   files `sdk/abi-tests/tests/statement_*.rs` and
   `sdk/abi-tests/tests/catalog_*.rs`. Each split file is a separate test
   binary that declares `mod common;` and shares
   `sdk/abi-tests/tests/common/mod.rs`. The old `statement.rs` and `catalog.rs`
   are removed. Every test name and assertion is kept.
2. **Mock sidecar split.** Split `test-harness/src/bin/mock_sidecar.rs` into
   `test-harness/src/bin/mock_sidecar/mod.rs` plus
   `test-harness/src/bin/mock_sidecar/handlers/<operation>.rs` (at least two
   handler files). The old `mock_sidecar.rs` is removed.
   `test-harness/Cargo.toml` keeps `[[bin]] name = "flex-odbc-mock-sidecar"`
   and points its `path` at `src/bin/mock_sidecar/mod.rs`.
3. **`convert/parameter` split.** Split
   `sdk/src/odbc/convert/parameter.rs` into
   `sdk/src/odbc/convert/parameter/{mod.rs, character.rs, numeric.rs, binary.rs, interval.rs}`.
   The old `parameter.rs` is removed. Every public path keeps working via
   re-exports in `parameter/mod.rs`.
4. **`descriptor` split.** Split `sdk/src/odbc/descriptor.rs` into
   `sdk/src/odbc/descriptor/{mod.rs, record.rs, field.rs, binding.rs}`. The old
   `descriptor.rs` is removed. Every public path keeps working via re-exports
   in `descriptor/mod.rs`.

Out of scope:

- No logic, behavior, SQLSTATE, wire-protocol, or baseline change.
- No line-budget assertion (owned by `11-rs-line-budget`).
- No new dependencies (the test uses `std` only).
- No change to `scripts/`, `proto/`, `samples/`, or `test-data/`.
- No change to the mock sidecar's binary name, CLI, environment-variable modes,
  or handler behavior; the unified golden run passes unchanged.

## Target layout

### 1. ABI tests

- Remove `sdk/abi-tests/tests/statement.rs` and
  `sdk/abi-tests/tests/catalog.rs`.
- Create at least two `sdk/abi-tests/tests/statement_*.rs` files and at least
  two `sdk/abi-tests/tests/catalog_*.rs` files, grouped by function group.
- Each split file is a separate integration test binary that declares
  `mod common;` and uses the shared `sdk/abi-tests/tests/common/mod.rs`.
- Every test name and assertion is kept. The `#[test]` function count is 68
  across `statement_*.rs` and 21 across `catalog_*.rs` (see "Counts" below).
- The coder verifies `cargo test -p flex-odbc-abi-tests -- --list` reports the
  same total test count before and after the split.

### 2. Mock sidecar

- Remove `test-harness/src/bin/mock_sidecar.rs`.
- Create `test-harness/src/bin/mock_sidecar/mod.rs` and
  `test-harness/src/bin/mock_sidecar/handlers/<operation>.rs` with at least two
  handler files.
- `test-harness/Cargo.toml` keeps `[[bin]] name = "flex-odbc-mock-sidecar"` and
  changes its `path` to `src/bin/mock_sidecar/mod.rs`.
- The binary name, CLI, environment-variable modes, and every handler behavior
  stay identical; the unified golden run passes unchanged.

### 3. `convert/parameter`

- Remove `sdk/src/odbc/convert/parameter.rs`.
- Create `sdk/src/odbc/convert/parameter/mod.rs`, `character.rs`, `numeric.rs`,
  `binary.rs`, and `interval.rs`.
- `parameter/mod.rs` declares the submodules and re-exports every public item so
  every existing path keeps working. The public surface (verified from the
  current file) is:
  - `is_character_sql_type`
  - `is_binary_sql_type`
  - `ParameterValues`
  - `apply_wide_decimal`
  - `is_output_capable`
  - `MAX_PARAMETER_BYTES` (`pub(crate)`)
  - `bound_column_value`
  - `parameter_values`
  - `parameter_values_with_capabilities`
  - `data_at_execution_numbers`
  - `validate_parameter_values`
  - `parameter_values_with_data_at_execution`
  - `write_output_parameters`
  - `current_date` (`pub(super)`)

### 4. `descriptor`

- Remove `sdk/src/odbc/descriptor.rs`.
- Create `sdk/src/odbc/descriptor/mod.rs`, `record.rs`, `field.rs`, and
  `binding.rs`.
- `descriptor/mod.rs` declares the submodules and re-exports every public item
  so every existing path keeps working. The public surface (verified from the
  current file) is:
  - `MAX_IDENTIFIER_LEN`
  - `NUMERIC_SOURCE_PRECISION_DEFAULT`
  - `DescriptorKind`
  - `RecordOverrides`
  - `DescriptorRecord`
  - `column_nullability`
  - `ColumnBinding`
  - `ParameterBinding`
  - `Descriptor`
  - `HeaderSnapshot`
  - `DescriptorFieldValueKind`
  - `DescriptorFieldValue`
  - `DescriptorSetError`
  - `set_field_value_kind`
  - `is_header_field`
  - `ParameterMetadata`

## Invariants

- Pure move: no logic, behavior, SQLSTATE, wire-protocol, or baseline change.
- Public paths preserved: every existing `crate::odbc::convert::parameter::*`
  and `crate::odbc::descriptor::*` path resolves after the split.
- Test count unchanged: 68 `#[test]` functions across `statement_*.rs` and 21
  across `catalog_*.rs`; the total `cargo test -p flex-odbc-abi-tests -- --list`
  count is unchanged.
- Golden run unchanged: the unified golden run passes unchanged.
- No new dependencies.

## Counts

The brief's "69 `#[test]` functions" for `statement.rs` and "22" for
`catalog.rs` count the header comment line
``// helper functions outside `#[test]`, ...`` in each file. The actual test
function counts, verified by `cargo test -p flex-odbc-abi-tests -- --list`, are
68 for `statement.rs` and 21 for `catalog.rs`. The test asserts the test
function counts (68 and 21) after stripping comments and strings, so the count
is independent of how the header comment is distributed across the split files.

## Acceptance

From the repository root in PowerShell 7:

```powershell
cargo fmt --all -- --check
cargo test -q -p flex-odbc-test-harness --test large_file_splits -- --test-threads=1
cargo test -p flex-odbc-abi-tests -- --list
cargo test -q -p flex-odbc-abi-tests -- --test-threads=1
cargo test -q -p flex-odbc --lib -- --test-threads=1
cargo build -q -p flex-odbc-test-harness
cargo run -q -p flex-odbc-test-harness -- --library --sidecar "$PWD\target\debug\flex-odbc-mock-sidecar.exe"
.\scripts\gate.ps1
```

All must be green. The `--list` count must match the pre-split count. The
unified golden run is the `cargo run` line (the same command as `CLAUDE.md`).

## Test contract

`test-harness/tests/large_file_splits.rs` is the executable form of this spec.
It is a red config/structure assertion fixture: it fails on the current tree and
passes once the coder performs the four splits. It adds no dependencies and
reads repository files relative to `CARGO_MANIFEST_DIR`'s parent.

The test normalizes CRLF to LF, strips Rust comments and string literals before
counting `#[test]` attributes or scanning `mod common;` and `use` statements,
and parses `[[bin]]` tables from `test-harness/Cargo.toml` rather than matching
raw text.

| Test | Assertion |
| --- | --- |
| `abi_tests_are_split_by_function_group` | `statement.rs` and `catalog.rs` are absent; at least two `statement_*.rs` and two `catalog_*.rs` files exist; each split file declares `mod common;`; the `#[test]` count is 68 across `statement_*.rs` and 21 across `catalog_*.rs`; `common/mod.rs` exists |
| `mock_sidecar_is_split_into_handlers` | `mock_sidecar.rs` is absent; `mock_sidecar/mod.rs` exists; `mock_sidecar/handlers/` has at least two `.rs` files; `test-harness/Cargo.toml` has `[[bin]] name = "flex-odbc-mock-sidecar"` with `path = "src/bin/mock_sidecar/mod.rs"` |
| `parameter_module_is_split_by_responsibility` | `convert/parameter.rs` is absent; `parameter/{mod.rs, character.rs, numeric.rs, binary.rs, interval.rs}` exist and the four submodules are non-empty; `parameter/mod.rs` exposes all 14 public items (explicit `pub use`, a glob from a submodule that defines the item, or a `pub`-visibility definition in `mod.rs`) |
| `descriptor_module_is_split_by_responsibility` | `descriptor.rs` is absent; `descriptor/{mod.rs, record.rs, field.rs, binding.rs}` exist and the three submodules are non-empty; `descriptor/mod.rs` exposes all 16 public items (explicit `pub use`, a glob from a submodule that defines the item, or a `pub`-visibility definition in `mod.rs`) |

The test does not assert a line budget (owned by `11-rs-line-budget`) and does
not pin the coder's group names beyond the required `statement_*.rs` /
`catalog_*.rs` prefixes and the required module files.

## Replay plan

- No `ScenarioDefinition`, no `REQUIRED_SCENARIOS` entry, and no
  `PENDING_REPLAY` entry is added or removed: there is no captured ODBC
  behavior in this task.
- Classification: not applicable to tooling. Every test is a host-only tooling
  fixture (`replay: none`, `portability: host`). All run green in their own
  binary after implementation. No SQL Server capture, no baseline JSON, no
  deviation entry in `docs/archive/deferred.md`.
- Regression is frozen by
  `cargo test -q -p flex-odbc-test-harness --test large_file_splits -- --test-threads=1`
  plus the acceptance commands, which must stay green.

Per-scenario outcome:

| Scenario | Classification | Fixture commit (red) | After implementation |
| --- | --- | --- | --- |
| `abi_tests_are_split_by_function_group` | host-only tooling | red: `statement.rs` and `catalog.rs` still exist | **green** |
| `mock_sidecar_is_split_into_handlers` | host-only tooling | red: `mock_sidecar.rs` still exists | **green** |
| `parameter_module_is_split_by_responsibility` | host-only tooling | red: `parameter.rs` still exists | **green** |
| `descriptor_module_is_split_by_responsibility` | host-only tooling | red: `descriptor.rs` still exists | **green** |

## Conflicts / pending

- **Test-count off-by-one in the brief (resolved by verification).** The brief
  says `statement.rs` has 69 `#[test]` functions and `catalog.rs` has 22. Both
  files contain a header comment line
  ``// helper functions outside `#[test]`, ...``; counting raw `#[test]`
  occurrences includes that comment. The actual test function counts, verified
  by `cargo test -p flex-odbc-abi-tests -- --list`, are 68 and 21. The spec and
  test use 68 and 21 and strip comments before counting, so the contract is the
  number of test functions, not comment mentions.
- No ODBC reference or capture conflict applies; this is a tooling contract.

---

# G7-8 narrowed scope (Phase 11, tooling follow-up)

Plan task: `G7-8` (Phase 11 tooling, narrowed scope). This is a **tooling**
fixture, not an ODBC function capture. There is no ODBC reference URL, no
Reference digest, no SQL Server scenario, no `ScenarioDefinition`, no
`REQUIRED_SCENARIOS` change, no baseline JSON, no `PENDING_REPLAY` work, and no
`docs/archive/deferred.md` change. The tester edits only this spec and
`test-harness/tests/large_file_splits.rs`; the coder performs the splits and
dedupe. The existing four test contracts above stay in place and green.

## Scope

In scope (pure moves and helper extraction, no logic or behavior change):

1. **Catalog ABI tests split by function.** Split
   `sdk/abi-tests/tests/catalog_procedures_privileges.rs` and
   `sdk/abi-tests/tests/catalog_tables_columns.rs` into per-function files
   `sdk/abi-tests/tests/catalog_<function>.rs`. Both old files are removed.
   `catalog_type_info.rs` stays unchanged. Each new file is its own test binary
   that declares `mod common;` and uses `common::*`.
2. **Descriptor tests split by responsibility.** Move the `#[cfg(test)] mod tests`
   of `sdk/src/odbc/descriptor/mod.rs` into
   `sdk/src/odbc/descriptor/tests/`. `descriptor/mod.rs` declares
   `#[cfg(test)] mod tests;` and stays under 3,000 lines. Public paths and the
   existing descriptor submodules are unchanged.
3. **Parameter tests split by responsibility.** Move the `#[cfg(test)] mod tests`
   of `sdk/src/odbc/convert/parameter/mod.rs` into
   `sdk/src/odbc/convert/parameter/tests/`. `parameter/mod.rs` declares
   `#[cfg(test)] mod tests;` and stays under 3,000 lines. Public paths and the
   existing parameter submodules are unchanged.
4. **Test-harness library split by responsibility.** Split
   `test-harness/src/lib.rs` into `test-harness/src/harness/` submodules with
   `lib.rs` re-exporting the public surface. `lib.rs` stays under 3,000 lines.
   The binary name and behavior are unchanged.
5. **Function-baseline replay split by responsibility.** Convert
   `test-harness/src/function_baseline_replay.rs` into
   `test-harness/src/function_baseline_replay/` with `mod.rs` plus
   responsibility submodules. The old single file is removed. `mod.rs` stays
   under 3,000 lines.
6. **ABI test helper dedupe without splitting.** Keep
   `sdk/abi-tests/tests/statement_descriptor.rs`,
   `sdk/abi-tests/tests/statement_attributes.rs`, and
   `sdk/abi-tests/tests/connect.rs` as single files. Consolidate repeated
   setup/teardown and near-identical case bodies into shared helpers (for
   example in `sdk/abi-tests/tests/common/mod.rs`) or table-driven cases,
   keeping every test name and assertion.

Out of scope:

- `sdk/src/setup_engine/dialog.rs`, `test-harness/src/bin/mock_sidecar/`,
  `sdk/src/odbc/ffi/statement.rs`, and `scripts/queue-runner/`.
- Any change to `scripts/check-rs-line-budget.ps1` (it scans `sdk/src` and is
  warning-only for grandfathered files).
- No logic, behavior, SQLSTATE, wire-protocol, or baseline change; no new
  dependencies; no test-binary removal or rename beyond the listed files.

## Target layout

### 1. Catalog ABI tests

Remove `sdk/abi-tests/tests/catalog_procedures_privileges.rs` and
`sdk/abi-tests/tests/catalog_tables_columns.rs`. Create exactly:

| File | `#[test]` names (kept verbatim) |
| --- | --- |
| `catalog_statistics.rs` | `statistics_through_the_dll`, `statistics_w_through_the_dll` |
| `catalog_special_columns.rs` | `special_columns_through_the_dll`, `special_columns_w_through_the_dll` |
| `catalog_procedures.rs` | `procedures_through_the_dll`, `procedures_w_through_the_dll` |
| `catalog_procedure_columns.rs` | `procedure_columns_through_the_dll`, `procedure_columns_w_through_the_dll` |
| `catalog_table_privileges.rs` | `table_privileges_through_the_dll`, `table_privileges_w_through_the_dll` |
| `catalog_column_privileges.rs` | `column_privileges_through_the_dll`, `column_privileges_w_through_the_dll` |
| `catalog_tables.rs` | `tables_through_the_dll`, `tables_w_through_the_dll`, `tables_metadata_id_true_table_type_unaffected`, `tables_metadata_id_true_all_catalogs_literal` |
| `catalog_columns.rs` | `columns_through_the_dll`, `columns_w_through_the_dll` |
| `catalog_primary_keys.rs` | `primary_keys_through_the_dll`, `primary_keys_w_through_the_dll` |
| `catalog_foreign_keys.rs` | `foreign_keys_w_through_the_dll` |
| `catalog_metadata_id.rs` | `metadata_id_scope_inherit_and_override_in_catalog`, `wide_metadata_id_true_identifier_semantics` |
| `catalog_type_info.rs` (unchanged) | `get_type_info_through_the_dll`, `get_type_info_w_through_the_dll`, `get_type_info_sidecar_through_the_dll`, `get_type_info_w_sidecar_modes_through_the_dll` |

Every `catalog_*.rs` file declares `mod common;` and uses `common::*`. The
`catalog_*.rs` `#[test]` total stays 27 (12 + 11 + 4).

### 2. Descriptor tests

- `sdk/src/odbc/descriptor/mod.rs`: production code plus
  `#[cfg(test)] mod tests;`, under 3,000 lines.
- `sdk/src/odbc/descriptor/tests/mod.rs`: shared test helpers and
  `mod` declarations for the submodules.
- `sdk/src/odbc/descriptor/tests/materialize.rs`
- `sdk/src/odbc/descriptor/tests/bindings.rs`
- `sdk/src/odbc/descriptor/tests/fields.rs`
- `sdk/src/odbc/descriptor/tests/header.rs`
- `sdk/src/odbc/descriptor/tests/copy.rs`
- `sdk/src/odbc/descriptor/tests/records.rs`

The 109 `#[test]` names in `descriptor/mod.rs`'s tests module are kept
verbatim across `descriptor/mod.rs` plus `descriptor/tests/**/*.rs`. Existing
public descriptor items keep working through the existing re-exports.

### 3. Parameter tests

- `sdk/src/odbc/convert/parameter/mod.rs`: production code plus
  `#[cfg(test)] mod tests;`, under 3,000 lines.
- `sdk/src/odbc/convert/parameter/tests/mod.rs`: shared test helpers and
  `mod` declarations for the submodules.
- `sdk/src/odbc/convert/parameter/tests/character.rs`
- `sdk/src/odbc/convert/parameter/tests/numeric.rs`
- `sdk/src/odbc/convert/parameter/tests/binary.rs`
- `sdk/src/odbc/convert/parameter/tests/interval.rs`
- `sdk/src/odbc/convert/parameter/tests/output.rs`
- `sdk/src/odbc/convert/parameter/tests/data_at_execution.rs`
- `sdk/src/odbc/convert/parameter/tests/pairs.rs`
- `sdk/src/odbc/convert/parameter/tests/guid.rs`
- `sdk/src/odbc/convert/parameter/tests/temporal.rs`
- `sdk/src/odbc/convert/parameter/tests/odbc2.rs`
- `sdk/src/odbc/convert/parameter/tests/diagnostics.rs`

The 116 `#[test]` names in `parameter/mod.rs`'s tests module are kept verbatim
across `parameter/mod.rs` plus `parameter/tests/**/*.rs`. The nine tests in the
existing `parameter/{array,binary,character}.rs` submodules stay where they
are (125 tests across `parameter/*.rs` in total). Existing public parameter
items keep working through the existing re-exports.

### 4. Test-harness library

- `test-harness/src/lib.rs`: module declarations, re-exports, and shared
  doc-level crate attributes, under 3,000 lines. It declares `mod harness;` and
  re-exports the public surface, including the existing `pub use flex_odbc::odbc::ffi::*;`
  and `pub use flex_odbc::odbc::*;` globs and the public modules (`dm`,
  `function_baseline_replay`, `function_baselines`, `grpc_conformance`,
  `parameter_baseline_replay`, `parameter_baselines`, `query_baseline_replay`,
  `query_baselines`, `setup_sql`, `back_compat`).
- `test-harness/src/harness/mod.rs`
- `test-harness/src/harness/connection.rs` (connection strings, DSN parsing,
  connection inputs/resolution, user DSN fixture)
- `test-harness/src/harness/sidecar.rs` (sidecar command parsing, baseline
  paths, `SidecarConfig`)
- `test-harness/src/harness/buffers.rs` (`FilterArg`/`FilterKind`, `BoundValue`,
  `FetchBookmarkSource`, `ExtendedFetchOutcome`, `ParameterValuePointer`,
  retained buffers)
- `test-harness/src/harness/driver_api.rs` (`DriverApi` trait and shared
  expectations/lifecycle config)
- `test-harness/src/harness/library_driver.rs` (`LibraryDriver`)
- `test-harness/src/harness/dll_driver.rs` (`DllDriver`)
- `test-harness/src/harness/helpers.rs` (library-level ODBC wrappers,
  diagnostics, `back_compat`)
- `test-harness/src/harness/run.rs` (`DriverMode`, `run_commands`,
  `run_ok_path`, `process_exited`, panic handling)

All public items currently exported from `test-harness/src/lib.rs` remain at
the same crate-root paths. The nine `#[test]` names in `lib.rs` are kept
verbatim across `lib.rs` plus `harness/**/*.rs` (tests may move with their
responsibility). The binary name and behavior are unchanged.

### 5. Function-baseline replay

- Remove `test-harness/src/function_baseline_replay.rs`.
- Create `test-harness/src/function_baseline_replay/mod.rs` (module docs,
  module declarations, public re-exports, under 3,000 lines) plus:
  - `policy.rs` (replay policy, `PENDING_REPLAY`, `JAVA_PENDING`,
    classification and coverage, call attribution, skip rules, options and
    summary)
  - `replay.rs` (`replay_document`, `replay_document_with`, `replay_scenario`,
    `ReplayState`, `ReplayConnection`, teardown, `execute_step`)
  - `step.rs` (per-step outcome helpers and result encoding)
  - `codes.rs` (ODBC argument/identifier-to-code decoders and step decoders)
  - `tests.rs` (the 10 tests and their helper document)

The 18 public items keep working through `mod.rs`: `PENDING_REPLAY`,
`JAVA_PENDING`, `replay_policy_allows`, `ReplayStatus`, `classify_scenario`,
`ReplayCoverage`, `replay_coverage`, `CallAttribution`, `call_attribution`,
`call_attribution_with_type_info`, `baseline_expects_success`,
`skip_for_unsupported`, `Skipped`, `ReplayOptions`, `ReplaySummary`,
`replay_document`, `replay_document_with`, `replay_scenario`. The 10 `#[test]`
names are kept verbatim.

### 6. ABI test dedupe

- `sdk/abi-tests/tests/statement_descriptor.rs` stays a single file with its 27
  tests, fewer than its current 7,685 lines.
- `sdk/abi-tests/tests/statement_attributes.rs` stays a single file with its 25
  tests, fewer than its current 6,820 lines.
- `sdk/abi-tests/tests/connect.rs` stays a single file with its 40 tests, fewer
  than its current 6,375 lines.
- Repeated setup is consolidated so `mock_sidecar_path` and
  `DriverConfigFixture::with_sidecar` each appear at most once per file (in
  comments/strings stripped code). No split siblings (`statement_descriptor_*.rs`,
  `statement_attributes_*.rs`, `connect_*.rs`) are created.

## Invariants

- Pure move and helper extraction: no logic, behavior, SQLSTATE, wire-protocol,
  or baseline change.
- Every test name and assertion is preserved. Catalog `#[test]` total stays 27;
  descriptor tests module count stays 109; parameter tests module count stays
  116 (125 with the existing submodule tests); `test-harness/src/lib.rs` count
  stays 9; function-baseline replay count stays 10; dedupe file counts stay
  27/25/40. `cargo test -p flex-odbc-abi-tests -- --list` total is unchanged;
  `cargo test -p flex-odbc --lib -- --list` and
  `cargo test -p flex-odbc-test-harness --lib -- --list` totals are unchanged.
- Public paths kept via re-exports; test-harness binary name and behavior
  identical; no new dependencies.
- `scripts/check-rs-line-budget.ps1` is not edited.

## Counts

Verified from the current tree: `catalog_procedures_privileges.rs` has 12
`#[test]` functions, `catalog_tables_columns.rs` has 11, and
`catalog_type_info.rs` has 4 (total 27). `descriptor/mod.rs` has 109 `#[test]`
functions in its tests module. `parameter/mod.rs` has 116 `#[test]` functions in
its tests module plus 9 in `parameter/{array,binary,character}.rs` (125 total
across `parameter/*.rs`). `test-harness/src/lib.rs` has 9 `#[test]` functions.
`function_baseline_replay.rs` has 10. The dedupe files have 27/25/40.

## Test contract (G7-8)

`test-harness/tests/large_file_splits.rs` is the executable form of this spec.
The existing four tests keep their earlier contract. Six new tests are red on
the current tree and green after the coder performs the splits and dedupe. They
use `std` only and read repository files relative to `CARGO_MANIFEST_DIR`'s
parent. All counting strips Rust comments and string literals first.

| Test | Assertion |
| --- | --- |
| `catalog_abi_tests_are_split_by_function` | `catalog_procedures_privileges.rs` and `catalog_tables_columns.rs` are absent; the exact 11 new `catalog_*.rs` files plus `catalog_type_info.rs` exist; each declares `mod common;` (the new files also use `common::*`); each file has exactly its pinned `#[test]` name set (27 total) |
| `descriptor_tests_are_split_by_responsibility` | `descriptor/mod.rs` is under 3,000 lines and declares `mod tests;`; `descriptor/tests/{mod,materialize,bindings,fields,header,copy,records}.rs` exist and are non-empty; `tests/mod.rs` declares the six submodules; the `#[test]` name set across `descriptor/mod.rs` and `descriptor/tests/**/*.rs` is the pinned 109 names |
| `parameter_tests_are_split_by_responsibility` | `parameter/mod.rs` is under 3,000 lines and declares `mod tests;`; `parameter/tests/{mod,character,numeric,binary,interval,output,data_at_execution,pairs,guid,temporal,odbc2,diagnostics}.rs` exist and are non-empty; `tests/mod.rs` declares the 11 submodules; the `#[test]` name set across `parameter/mod.rs` and `parameter/tests/**/*.rs` is the pinned 116 names |
| `test_harness_is_split_by_responsibility` | `test-harness/src/lib.rs` is under 3,000 lines, declares `mod harness;`, re-exports all pinned public items and public modules, and keeps the `flex_odbc::odbc` glob re-exports; `harness/{mod,connection,sidecar,buffers,driver_api,library_driver,dll_driver,helpers,run}.rs` exist and are non-empty; `harness/mod.rs` declares the eight submodules; the `#[test]` name set across `lib.rs` and `harness/**/*.rs` is the pinned 9 names |
| `function_baseline_replay_is_split_by_responsibility` | `test-harness/src/function_baseline_replay.rs` is absent; `function_baseline_replay/{mod,policy,replay,step,codes,tests}.rs` exist and are non-empty; `mod.rs` is under 3,000 lines, declares the five submodules, and re-exports the 18 pinned public items; the `#[test]` name set is the pinned 10 names |
| `abi_test_helpers_are_deduplicated_without_splitting` | `statement_descriptor.rs`, `statement_attributes.rs`, and `connect.rs` exist with no split siblings; each has its pinned `#[test]` name set (27/25/40), fewer lines than 7,685/6,820/6,375, and at most one occurrence of `mock_sidecar_path` and `DriverConfigFixture::with_sidecar` |

## Replay plan (G7-8)

- No `ScenarioDefinition`, `REQUIRED_SCENARIOS` entry, baseline JSON, or
  `PENDING_REPLAY` entry is added or removed: there is no captured ODBC behavior
  in this task.
- Classification: not applicable to tooling. Every test is a host-only tooling
  fixture (`replay: none`, `portability: host`). All run green in their own
  binary after implementation. No SQL Server capture, no baseline JSON, no
  deviation entry in `docs/archive/deferred.md`.
- Regression is frozen by
  `cargo test -q -p flex-odbc-test-harness --test large_file_splits -- --test-threads=1`
  plus the acceptance commands, which must stay green.

Per-test outcome:

| Test | Classification | Fixture commit (red) | After implementation |
| --- | --- | --- | --- |
| `catalog_abi_tests_are_split_by_function` | host-only tooling | red: old catalog files still exist; new files missing | **green** |
| `descriptor_tests_are_split_by_responsibility` | host-only tooling | red: `descriptor/mod.rs` is 7,233 lines; `descriptor/tests/` missing | **green** |
| `parameter_tests_are_split_by_responsibility` | host-only tooling | red: `parameter/mod.rs` is 5,421 lines; `parameter/tests/` missing | **green** |
| `test_harness_is_split_by_responsibility` | host-only tooling | red: `lib.rs` is 7,889 lines; `harness/` missing | **green** |
| `function_baseline_replay_is_split_by_responsibility` | host-only tooling | red: old single file still exists | **green** |
| `abi_test_helpers_are_deduplicated_without_splitting` | host-only tooling | red: setup patterns repeat and line counts are 7,685/6,820/6,375 | **green** |

## Acceptance (G7-8)

From the repository root in PowerShell 7:

```powershell
cargo fmt --all -- --check
cargo test -q -p flex-odbc-test-harness --test large_file_splits -- --test-threads=1
cargo test -p flex-odbc-abi-tests -- --list
cargo test -q -p flex-odbc-abi-tests -- --test-threads=1
cargo test -q -p flex-odbc --lib -- --test-threads=1
cargo test -q -p flex-odbc-test-harness --lib -- --test-threads=1
cargo build -q -p flex-odbc-test-harness
.\scripts\gate.ps1
```

All must be green. The `--list` totals must match the pre-split counts.

## Conflicts / pending (G7-8)

- No ODBC reference, capture, or baseline conflict applies; the building
  captures and golden runs were not exercised by the 11-large-file-splits
  fixture either.
- The task record's suggested parameter tests layout listed
  `{mod,character,numeric,binary,interval,output,data_at_execution,pairs}.rs`.
  The actual 116 tests also include GUID, temporal conversion, ODBC 2.x numeric
  alias, and diagnostic-redaction groups, so the pinned layout adds
  `guid.rs`, `temporal.rs`, `odbc2.rs`, and `diagnostics.rs` (11 submodules).
  Descriptor bookmark tests fit under `bindings.rs`/`records.rs`; no extra
  submodule is pinned.
- The dedupe files' shared helper location and names are not pinned beyond the
  per-file occurrence limits, the preserved test names, and the line shrink;
  the coder may place helpers in `sdk/abi-tests/tests/common/mod.rs` or use
  table-driven cases.
- `scripts/check-rs-line-budget.ps1` stays unchanged (warning-only for
  grandfathered files); the under-3,000-line contract here is enforced by this
  fixture, not the script.
- Out-of-scope files (`sdk/src/setup_engine/dialog.rs`,
  `test-harness/src/bin/mock_sidecar/`, `sdk/src/odbc/ffi/statement.rs`,
  `scripts/queue-runner/`) are not touched or asserted.
