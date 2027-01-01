# Internal `odbc` module SCC refactor (Phase 0, tooling)

Plan task: `DP4`. Branch `feat/dp4-odbc-internal-scc`. Finding: internal
`odbc` module-boundary cycles; `docs/tracking/items/2026-12/DP4.md`.

This is a **tooling** fixture, not an ODBC function capture. There is no ODBC
reference URL and no Reference digest is needed: this is a behavior-preserving
module-boundary refactor with no ODBC behavior, SQLSTATE, or wire-protocol
change. There is no SQL Server scenario, no `ScenarioDefinition`, no
`REQUIRED_SCENARIOS` change, no baseline JSON, no `PENDING_REPLAY` work, and no
`docs/archive/deferred/open.md` change. No `docs/tracking` change. Nothing under
`tools/sqlserver-baseline/`, `test-data/expected/`, `proto/`, `samples/`,
`scripts/`, `docs/archive/deferred/open.md`, or `Cargo.toml`/`Cargo.lock` changes. The
tester changes only this spec and `test-harness/tests/odbc_internal_cycles.rs`;
the coder implements the refactor and updates the DP4 status in
`docs/audits/design-patterns/agreed-findings.md`; the architect closes the tracking
item and regenerates `docs/tracking/items.csv`.

## Base state (re-verified at `origin/main` `de583abe`)

The internal `odbc` SCC is the eight modules `sdk/src/odbc/`:
`async_exec`, `attributes`, `convert`, `descriptor`, `error`, `handles`,
`info`, and `result_set`. Production `crate::odbc::<submodule>` references
among them at base:

| From | To | Evidence |
| --- | --- | --- |
| `attributes` | `descriptor`, `result_set` | `attributes.rs:29-30` (`Descriptor`; `BookmarkMode`, `CursorType`) |
| `convert` | `descriptor`, `result_set` | `convert/parameter/mod.rs:45`, `convert/parameter/array.rs:19` (`ColumnBinding`, `ParameterBinding`, `Descriptor`, `RowsProcessedWidth`, `NUMERIC_SOURCE_PRECISION_DEFAULT`); `convert/parameter/array.rs:21` (`binding_element_size`, `bound_address`) |
| `descriptor` | `convert`, `handles`, `result_set` | `descriptor/mod.rs:24-34`, `descriptor/record.rs:487` (`convert::types`, `convert::interval::interval_type`); `descriptor/mod.rs:37` (`Connection`, `DescriptorParent`, `StmtId`, `lock`); `descriptor/mod.rs:38` (`BookmarkMode`) |
| `error` | `attributes`, `convert`, `descriptor`, `handles` | `error.rs:11-15` (`AttributeError`, `ConvertError`, `DescriptorSetError`, `Environment`, `Session`, `Connection`) |
| `handles` | `async_exec`, `attributes`, `convert`, `descriptor`, `error`, `info`, `result_set` | `handles/connection.rs:13-24`, `handles/env.rs:20-31`, `handles/statement.rs:12-27`, `handles/registry.rs:8-16` (`EntryFunction`; `AutocommitMirror`, `ConnectionAttributes`, `StatementAttributes`; `ParameterArray`; `Descriptor`, `ColumnBinding`, `ParameterBinding`, `DescriptorKind`, `ParameterMetadata`; `finish_dbc`; `InfoError`, `txn_capable_value`, `post_info_error`; `BookmarkMode`, `CursorType`, `FetchMode`, `FetchOrientation`, `FetchScratch`, `ReadState`, `ResultSet`, `RowsetPosition`) |
| `info` | `handles` | `info.rs:21` (`Connection`) |
| `result_set` | `convert`, `descriptor` | `result_set.rs:15-26` (`convert::*`, `convert::types`, `convert::interval::IntervalPrecision`, `convert::text`, `convert::to_c`; `ColumnBinding`, `Descriptor`) |
| `async_exec` | `handles` | `async_exec.rs:20` (`handles`, `AsyncPoll`, `HandleObject`); `handles/statement.rs:12` imports `async_exec::EntryFunction` |

Scanner base graph:
`async_exec -> [handles]; attributes -> [descriptor, result_set]; convert -> [descriptor, result_set]; descriptor -> [convert, handles, result_set]; error -> [attributes, convert, descriptor, handles]; handles -> [async_exec, attributes, convert, descriptor, error, info, result_set]; info -> [handles]; result_set -> [convert, descriptor]`.

Neutral shared types at base (all in non-neutral modules):

| Type | Base definition | Owner |
| --- | --- | --- |
| `AttributeError` | `attributes.rs:84` | `attributes` |
| `DescriptorSetError` | `descriptor/field.rs:166` | `descriptor` |
| `BookmarkMode` | `result_set.rs:173` | `result_set` |
| `CursorType` | `result_set.rs:163` | `result_set` |
| `ColumnBinding` | `descriptor/binding.rs:10` | `descriptor` |

Test-only files excluded by the scanner: `descriptor/tests/*.rs`
(`descriptor/mod.rs:1837-1838`), `convert/parameter/tests/*.rs`
(`convert/parameter/mod.rs:1560-1561`), and `convert/alloc_counter.rs`
(`convert/mod.rs:9-10`).

## Scope

In scope (behavior-preserving host-local module-boundary refactor under
`sdk/src/odbc/`; no wire, server, or ODBC behavior change):

1. **Break every cycle in the eight-module internal `odbc` SCC** so the
   production `crate::odbc::<submodule>` graph among `{async_exec, attributes,
   convert, descriptor, error, handles, info, result_set}` is acyclic.
2. **Move shared types into neutral modules.** `AttributeError`,
   `DescriptorSetError`, `BookmarkMode`, `CursorType`, and `ColumnBinding` must
   each be defined in a module with no production references to any of the
   eight SCC modules. `Descriptor` may live in a non-neutral module (for
   example `handles`) as long as the graph is acyclic and the absent edges hold.
   A `descriptor` module that still has production files must itself be neutral.
3. **Behavior preservation.** All existing unit tests in `odbc` stay green;
   keep the moved types' behavior, re-exports, and tests.
4. **Docs.** The coder updates the DP4 status in
   `docs/audits/design-patterns/agreed-findings.md` only.

Out of scope:

- No behavior, SQLSTATE, wire-protocol, baseline, test-data, or conformance
  change.
- No new dependency and no `Cargo.toml`/`Cargo.lock` change.
- No change to `proto/`, `samples/`, `scripts/`, `tools/sqlserver-baseline/`,
  `test-data/expected/`, `docs/archive/deferred/open.md`, `docs/tracking/`, or
  `.claude/`.
- The `connect <-> setup_glue` internal `odbc` cycle (`connect.rs:42-46`,
  `setup_glue.rs:8-12`) is not part of the eight-module SCC; it is a follow-up
  and is not asserted by this test.
- The `odbc <-> sidecar` cycle (`functions`/`auth` refresh) is left for a
  follow-up task.
- New neutral module names and exact file layout are the coder's choice; the
  test does not pin them, nor re-export shapes.

## Target contract

- **Acyclic production graph.** The direct `crate::odbc::<submodule>` (and
  resolved `super::<submodule>`) dependency graph among the eight SCC modules
  built from non-test code is acyclic, and any cycle path is reported on
  failure. Each of the eight modules must still have production source files
  (no vacuous pass). The test fails if the scanner finds no edges or no type
  definitions (no silent empty pass).
- **Removed edges absent.** No production references for: `attributes ->
  descriptor`, `attributes -> result_set`, `convert -> descriptor`, `convert ->
  result_set`, `descriptor -> convert`, `descriptor -> handles`, `descriptor ->
  result_set`, `error -> attributes`, `error -> descriptor`, `error ->
  handles`, `handles -> async_exec`, `handles -> info`, `result_set ->
  descriptor`. Offending files are reported.
- **Neutral shared types.** `AttributeError`, `DescriptorSetError`,
  `BookmarkMode`, `CursorType`, and `ColumnBinding` are each defined in a
  neutral module with no production reference to any of the eight SCC modules.
  `Descriptor` is not required to be neutral. If `descriptor` still has
  production files, its production code references none of the other seven SCC
  modules.
- **No layout pinning.** The test discovers modules from `sdk/src/odbc` paths
  and checks only the graph, the absent edges, and the type definitions. It
  does not pin neutral module names, file layout, or re-export shapes.
- **No behavior change otherwise.** All existing `odbc` unit tests stay green.

## Required coder tests

No new behavior test is required: this is a behavior-preserving module-boundary
refactor. The coder keeps the existing `odbc` unit tests green (moving a test
with its type when the type moves, or keeping it through the re-export); the
structural test in `test-harness/tests/odbc_internal_cycles.rs` is the red
fixture.

## Acceptance

From the repository root in PowerShell 7:

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test -q -p flex-odbc-test-harness --test odbc_internal_cycles -- --test-threads=1
cargo test -q -p flex-odbc --lib odbc:: -- --test-threads=1
.\scripts\gate.ps1
```

All must be green. The existing unit, ABI, SDK conformance, and golden suites
in `gate.ps1` are the behavior regression oracle and must stay green.

## Test contract

`test-harness/tests/odbc_internal_cycles.rs` is the executable form of this
spec. It compiles on the current tree and is a red structural assertion fixture.
It reads `sdk/src/odbc/**/*.rs` relative to `CARGO_MANIFEST_DIR`'s parent,
normalizes CRLF to LF, strips Rust comments and string-literal contents,
tokenizes the source, removes inline `#[cfg(test)]` items, and excludes external
module files declared only under `#[cfg(test)] mod <name>;`. It assigns each
file to its owning internal `odbc` submodule by the first path component under
`sdk/src/odbc` (or the file stem for `sdk/src/odbc/<name>.rs`; then root
`mod.rs` is unowned), extracts `crate::odbc::<submodule>` and
`crate::odbc::{<submodule>, ...}` references, resolves `super::<submodule>`
relative to the file's module path, ignores self-references, and builds the
production edge set. Type definitions are found from `struct`/`enum`/`union`/
`type` tokens in non-test production code. The test does not pin neutral module
names, file layout, formatting, or re-export shapes.

| Test | Assertion | Base |
| --- | --- | --- |
| `odbc_internal_production_graph_is_acyclic` | Every one of the eight modules has production files; the scanner sees at least one edge; the production graph among the eight is acyclic (DFS reports the cycle path and the edge set) | red: `async_exec -> handles -> async_exec` (also `handles <-> info`, `descriptor <-> convert`, and the remaining cycles) |
| `removed_odbc_internal_cycle_edges_stay_absent` | The scanner sees production sources and at least one edge; no production references for the 13 removed edges, reporting offending files | red: all 13 removed edges are present at base (`attributes.rs:29-30`, `convert/parameter/mod.rs:45`, `convert/parameter/array.rs:19-21`, `descriptor/mod.rs:24-38`, `descriptor/record.rs:487`, `error.rs:11-15`, `handles/connection.rs:13-24`, `handles/env.rs:20-31`, `handles/statement.rs:12-27`, `handles/registry.rs:8-16`, `result_set.rs:15-26`) |
| `neutral_shared_types_live_in_neutral_modules` | Each of the five shared types has at least one production definition under `sdk/src/odbc`, and every definition's owning module has no production reference to any of the eight SCC modules (self excluded); the root `mod.rs` is not neutral; a remaining `descriptor` module is neutral | red: all five types live in non-neutral modules (`attributes`, `descriptor`, `result_set`) and `descriptor` references `convert`, `handles`, `result_set` |

## Replay plan

- No `ScenarioDefinition`, no `REQUIRED_SCENARIOS` entry, and no
  `PENDING_REPLAY` entry is added or removed: there is no captured ODBC
  behavior in this task.
- Classification: not applicable to tooling. Every test is a host-only tooling
  fixture (`replay: none`, `portability: host`). All run green in their own
  binary after implementation. No SQL Server capture, no baseline JSON, no
  deviation entry in `docs/archive/deferred/open.md`.

Per-test outcome:

| Test | Classification | Fixture commit (red) | After implementation |
| --- | --- | --- | --- |
| `odbc_internal_production_graph_is_acyclic` | host-only tooling | red: `async_exec -> handles -> async_exec` cycle reported | **green** |
| `removed_odbc_internal_cycle_edges_stay_absent` | host-only tooling | red: 13 removed edges present | **green** |
| `neutral_shared_types_live_in_neutral_modules` | host-only tooling | red: five types in non-neutral modules; `descriptor` non-neutral | **green** |

## Conflicts / pending

- Out of scope (follow-up): the separate internal `odbc` cycle
  `connect <-> setup_glue` (`connect.rs:42-46`, `setup_glue.rs:8-12`) is not in
  the eight-module SCC; the acyclicity and absent-edge assertions do not include
  it, and `connect`/`setup_glue` are not one of the eight modules.
- Out of scope (follow-up): the `odbc <-> sidecar` cycle
  (`functions`/`auth` refresh).
- `Descriptor` may live in a non-neutral module (for example `handles`); the
  test does not require `Descriptor` itself to be neutral.
- If `descriptor` retains production files it must be neutral; the acyclicity
  test separately requires all eight SCC modules, including `descriptor`, to
  keep production source files. A coder who removes every production file from
  `descriptor` fails the acyclicity test.
- Neutral module names, file layout, and re-export shapes are the coder's
  choice; the test discovers modules from `sdk/src/odbc` paths.
