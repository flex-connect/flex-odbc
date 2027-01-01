# FFI statement split (Phase 11, tooling)

Plan task: `11-ffi-statement-split`. Findings: Grok 08 G8-1 (H7)
re-evaluation.

This is a **tooling** fixture, not an ODBC function capture. There is no ODBC
reference URL and no Reference digest is needed: this is a behavior-neutral
refactor with no ODBC reference. There is no SQL Server scenario, no
`ScenarioDefinition`, no `REQUIRED_SCENARIOS` change, no baseline JSON, no
`PENDING_REPLAY` work, and no `docs/archive/deferred.md` change. Nothing under
`tools/sqlserver-baseline/`, `test-data/expected/`, or `docs/archive/deferred.md`
changes. The tester changes only this spec and
`test-harness/tests/ffi_statement_split.rs`; the coder splits
`sdk/src/odbc/ffi/statement.rs` into sub-domain modules and amends ADR 0003 §4.

## Scope

In scope (pure move, no logic or behavior change):

1. **Split `ffi/statement.rs` by sub-domain.** Remove
   `sdk/src/odbc/ffi/statement.rs` and create
   `sdk/src/odbc/ffi/statement/{mod.rs, exec.rs, fetch.rs, catalog.rs,
   descriptor.rs, attributes.rs}`. `mod.rs` declares the five submodules and
   re-exports every entrypoint so `ffi/mod.rs`'s `mod statement;` and
   `pub use statement::{...}` keep working unchanged. The coder chooses which
   entrypoints go in which sub-domain file; the six files are required.
2. **Amend ADR 0003 §4.** State that sub-domain FFI modules are allowed (no
   module per function). This clarifies the existing decision; ADR 0003 is
   grandfathered by `scripts/check-adr-grill.ps1`, so no grill notes are
   required. The coder makes this edit in the implementation commit.

Out of scope:

- No logic, behavior, SQLSTATE, wire-protocol, or baseline change. The existing
  unit, ABI, SDK conformance, and golden suites are the behavior oracle and
  must stay green.
- No change to the export table: `sdk/abi-tests/exported-symbols.txt` (92
  symbols) and the 63 statement entrypoints re-exported from `ffi/mod.rs` stay
  identical.
- No change to the 41 required `#[test]` functions in `STATEMENT_TESTS` (23
  from the original split plus 18 added since); they may live in `mod.rs` or a
  `tests.rs` submodule, but the test bodies and assertions do not change.
  Additional tests may be added to the statement module (new tests do not have
  to appear in the required list).
- No change to `scripts/`, `proto/`, `samples/`, `test-data/`,
  `tools/sqlserver-baseline/`, or `docs/archive/deferred.md`.
- No new dependencies (the test uses `std` only).

## Measured current tree

`sdk/src/odbc/ffi/statement.rs` is 9,463 lines (the goal's 9,839 is from an
older tree, before `11-ffi-hot-path`). It defines 63 `SQL*` entrypoints
(`pub unsafe extern "system" fn`), re-exported by `sdk/src/odbc/ffi/mod.rs`,
and holds one `#[cfg(test)] mod tests` with 23 `#[test]` functions (the
guard's required set `STATEMENT_TESTS` has 41 names: those 23 plus 18 added
since the split).
`sdk/abi-tests/exported-symbols.txt` lists 92 symbols, 63 of them statement
entrypoints.

## Target layout

### 1. Statement module split

- Remove `sdk/src/odbc/ffi/statement.rs`.
- Create `sdk/src/odbc/ffi/statement/mod.rs`, `exec.rs`, `fetch.rs`,
  `catalog.rs`, `descriptor.rs`, and `attributes.rs`; all six are non-empty.
- `statement/mod.rs` declares `mod exec;`, `mod fetch;`, `mod catalog;`,
  `mod descriptor;`, and `mod attributes;` (any visibility), and re-exports
  every entrypoint so `ffi/mod.rs`'s `mod statement;` and
  `pub use statement::{...}` keep working unchanged.
- Each of the 63 `SQL*` entrypoints is defined exactly once across the
  statement module files.
- `sdk/src/odbc/ffi/mod.rs` still declares `mod statement;` and re-exports the
  same 63 statement entrypoints.
- `sdk/abi-tests/exported-symbols.txt` still lists the same 92 symbols,
  including all 63 statement symbols.

### 2. Tests

- The 41 required `#[test]` functions in `STATEMENT_TESTS` (23 from the
  original split plus 18 added since) are preserved across the statement
  module files (all 41 names present, no duplicate test names). Additional
  tests are allowed.
- Every test lives in a `#[cfg(test)]` module (inline in `mod.rs` or a
  `tests.rs` submodule declared by `#[cfg(test)] mod tests;`).

### 3. ADR 0003 §4

- `docs/adr/0003-odbc-object-model.md` §4 states that sub-domain FFI modules
  are allowed and keeps the no-module-per-function rule.

Not pinned: which entrypoints go in which sub-domain file; whether the tests
live in `mod.rs` or `tests.rs`; the exact prose of the ADR amendment; the
visibility of the submodule declarations; whether `mod.rs` re-exports
explicitly or with a glob.

## Invariants

- Pure move: no logic, behavior, SQLSTATE, wire-protocol, or baseline change.
  The existing unit, ABI, SDK conformance, and golden suites are the behavior
  oracle and must stay green.
- Export table unchanged: 92 symbols in `exported-symbols.txt`; 63 statement
  entrypoints re-exported from `ffi/mod.rs`; each defined exactly once.
- Required tests preserved: all 41 `#[test]` names in `STATEMENT_TESTS`
  present, no duplicate test names, bodies/assertions unchanged; additional
  tests allowed.
- ADR 0003 §4 allows sub-domain FFI modules and keeps the no-module-per-function
  rule.
- No new dependencies.

## Acceptance

From the repository root in PowerShell 7:

```powershell
cargo fmt --all -- --check
cargo test -q -p flex-odbc-test-harness --test ffi_statement_split -- --test-threads=1
cargo test -q -p flex-odbc --lib -- --test-threads=1
cargo test -q -p flex-odbc-test-harness -- --test-threads=1
cargo build -q -p flex-odbc-test-harness
cargo run -q -p flex-odbc-test-harness -- --library --sidecar "$PWD\target\debug\flex-odbc-mock-sidecar.exe"
.\scripts\gate.ps1
```

All must be green. The unified golden run is the `cargo run` line (the same
command as `CLAUDE.md`). The existing unit, ABI, SDK conformance, and golden
suites in these commands are the behavior oracle.

## Test contract

`test-harness/tests/ffi_statement_split.rs` is the executable form of this
spec. It is a red structural assertion fixture: it fails on the current tree
and passes once the coder splits the statement module and amends ADR 0003 §4.
It adds no dependencies and reads repository files relative to
`CARGO_MANIFEST_DIR`'s parent.

The test normalizes CRLF to LF, strips Rust comments and string literals
(including raw strings) before scanning identifiers and paths, and strips
`#[cfg(test)]` items for "non-test code" assertions. It tokenizes cleaned
source for module declarations, re-exports, function definitions, attributes,
and test names, so formatting and whitespace do not matter.

| Test | Assertion |
| --- | --- |
| `statement_module_is_split_by_sub_domain` | `sdk/src/odbc/ffi/statement.rs` is absent; `sdk/src/odbc/ffi/statement/{mod.rs, exec.rs, fetch.rs, catalog.rs, descriptor.rs, attributes.rs}` exist and are non-empty; `mod.rs` declares `mod exec;`, `mod fetch;`, `mod catalog;`, `mod descriptor;`, and `mod attributes;` |
| `statement_exports_are_preserved` | `sdk/src/odbc/ffi/mod.rs` declares `mod statement;` and re-exports the same 63 statement entrypoints (explicit list or glob); each of the 63 `SQL*` entrypoints is defined exactly once across the statement module files and no unexpected `fn SQL*` definition exists; `sdk/abi-tests/exported-symbols.txt` lists 92 unique symbols including all 63 statement symbols |
| `statement_tests_are_preserved` | all 41 required `#[test]` functions in `STATEMENT_TESTS` are present across the statement module files (every required name present, no duplicate `#[test]` function names; additional tests allowed); every `#[test]` function is inside a `#[cfg(test)]` module (inline or a `tests.rs` submodule declared by `#[cfg(test)] mod tests;`) |
| `adr_0003_allows_sub_domain_ffi_modules` | `docs/adr/0003-odbc-object-model.md` §4 exists and states that sub-domain FFI modules are allowed (mentions sub-domain, module, allowed/permitted) and keeps the no-module-per-function rule |

The test does not pin which entrypoints go in which sub-domain file, whether
the tests live in `mod.rs` or `tests.rs`, the exact ADR prose, the visibility
of the submodule declarations, or whether `mod.rs` re-exports explicitly or
with a glob.

## Replay plan

- No `ScenarioDefinition`, no `REQUIRED_SCENARIOS` entry, and no
  `PENDING_REPLAY` entry is added or removed: there is no captured ODBC
  behavior in this task.
- Classification: not applicable to tooling. Every test is a host-only tooling
  fixture (`replay: none`, `portability: host`). All run green in their own
  binary after implementation. No SQL Server capture, no baseline JSON, no
  deviation entry in `docs/archive/deferred.md`.
- Behavior regression is frozen by the existing unit, ABI, SDK conformance, and
  golden suites in the acceptance commands, which must stay green.

Per-scenario outcome:

| Scenario | Classification | Fixture commit (red) | After implementation |
| --- | --- | --- | --- |
| `statement_module_is_split_by_sub_domain` | host-only tooling | red: `statement.rs` still exists and `statement/{mod.rs, exec.rs, fetch.rs, catalog.rs, descriptor.rs, attributes.rs}` are absent | **green** |
| `statement_exports_are_preserved` | host-only tooling | red: `statement/` is absent, so the 63 entrypoints are not defined across the statement module files | **green** |
| `statement_tests_are_preserved` | host-only tooling | red: `statement/` is absent, so the 41 required tests are not present | **green** |
| `adr_0003_allows_sub_domain_ffi_modules` | host-only tooling | red: ADR 0003 §4 has no sub-domain-module amendment and no module-per-function rule | **green** |

## Conflicts / pending

- **Goal line count differs from the current tree.** The goal cites 9,839
  lines for `sdk/src/odbc/ffi/statement.rs`; the measured count after
  `11-ffi-hot-path` is 9,463. The test does not assert a line count.
- **Sub-domain boundaries not pinned.** The task allows the coder to choose
  which entrypoints go in which sub-domain file; the test requires the six
  files, the 63 entrypoints, and the 41 required test names, not a specific
  placement.
- **Test location not pinned.** The tests may live in `mod.rs` or a
  `tests.rs` submodule; the test accepts either as long as they are inside a
  `#[cfg(test)]` module.
- **Additional tests allowed (2026-12-28 fixture revision).** G3-3 added four
  unit tests to `statement/mod.rs`. The guard now requires the 41 required
  names in `STATEMENT_TESTS` and rejects duplicates and ungated tests, instead
  of an exact count and exact name set.
- **ADR grill notes not required.** ADR 0003 is grandfathered by
  `scripts/check-adr-grill.ps1`; the amendment is a clarification of the
  existing decision, not a new decision.
- No ODBC reference or capture conflict applies; this is a tooling contract.
