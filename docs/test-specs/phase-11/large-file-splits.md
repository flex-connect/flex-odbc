# Large file splits (Phase 11, tooling)

Plan task: `11-large-file-splits`. Findings: Grok 07 G7-8 (H7).

This is a **tooling** fixture, not an ODBC function capture. There is no ODBC
reference URL and no Reference digest is needed. There is no SQL Server
scenario, no `ScenarioDefinition`, no `REQUIRED_SCENARIOS` change, no baseline
JSON, no `PENDING_REPLAY` work, and no `docs/deferred.md` change. Nothing under
`tools/sqlserver-baseline/`, `test-data/expected/`, or `docs/deferred.md`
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
  deviation entry in `docs/deferred.md`.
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
