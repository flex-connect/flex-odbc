# Harness fixture path resolution (Phase 12, tooling)

Plan task: `harness-fixture-path-resolution`. Branch:
`feat/harness-fixture-path-resolution`. Design: ADR 0025 decision 8
(`docs/adr/0025-windows-installer.md`, lines 183-211).

This is a **tooling** fixture, not an ODBC function capture. There is no ODBC
reference URL and no Reference digest is needed: this is a behavior-neutral
harness change with no ODBC reference. There is no SQL Server scenario, no
`ScenarioDefinition`, no `REQUIRED_SCENARIOS` change, no baseline JSON, no
`PENDING_REPLAY` work, and no `docs/archive/deferred.md` change. Nothing under
`tools/sqlserver-baseline/`, `test-data/`, or `docs/archive/deferred.md` changes. The
tester changes only this spec and
`test-harness/tests/fixture_path_resolution.rs`; the coder implements the
runtime resolution in `test-harness/src/` and updates `test-harness/README.md`.

## Scope

In scope (behavior-neutral; no wire, host, mock, or sample change):

1. **Runtime fixture resolution.** Replace the compile-time
   `env!("CARGO_MANIFEST_DIR")` fixture paths with a runtime resolution so a
   prebuilt `flex-odbc-test-harness.exe` can run from the developer bundle
   (ADR 0025 decision 8).
2. **Call sites.** Apply the same resolved data directory to:
   - `query_baselines::data_dir()` (the single resolved data directory);
   - `query_baselines::query_baselines_path()` (resolved data dir +
     `expected/query-baselines.json`, already derived from `data_dir()`);
   - `function_baselines::baselines_path()` (resolved data dir +
     `expected/function-baselines.json`);
   - `parameter_baselines::parameter_baselines_path()` (resolved data dir +
     `expected/parameter-baselines.json`, already derived from `data_dir()`);
   - the `FLEX_ODBC_SAMPLE_DATA` value the harness sets for spawned sidecars
     and the in-process CSV server (`lib.rs` `SidecarConfig::with_config`,
     `grpc_conformance.rs` `GrpcConfig::build` and `run_cli_sidecars`, and the
     `dm.rs` fallback when the variable is unset). These already call
     `query_baselines::data_dir()`; the coder must verify no compile-time
     fixture path remains.
3. **Unit tests.** Add unit tests for the resolution order in
   `test-harness/src/`. The resolution must be a pure function taking the
   environment value, the executable directory, and the manifest directory, so
   the order is unit-testable without process-global state. The unit tests
   cover: env set and non-empty (including a non-existent path), env empty,
   beside-exe directory present, parent directory present, and the manifest
   fallback.
4. **README.** Update `test-harness/README.md` to document the resolution order
   and `FLEX_ODBC_TEST_DATA`.

Out of scope:

- No wire, host, mock, or sample behavior change. No change to `sdk/`,
  `proto/`, `samples/`, `scripts/`, `test-data/`, or any baseline.
- No change to `docs/archive/deferred.md` or `docs/archive/deferred/open.md`.
- No new dependencies.
- `target_dir()` keeps its dev-only behavior: `CARGO_TARGET_DIR` when set,
  otherwise `CARGO_MANIFEST_DIR/../target`; it is unaffected by
  `FLEX_ODBC_TEST_DATA` or the executable location.

## Resolution order

The resolved fixture directory is the first applicable entry:

1. `FLEX_ODBC_TEST_DATA` when set and non-empty. Use it unconditionally: no
   existence check and no fallback. An empty value is treated as unset.
2. Otherwise `exe_dir/test-data` when it is a directory.
3. Otherwise `exe_dir/../test-data` when it is a directory.
4. Otherwise `CARGO_MANIFEST_DIR/../test-data` (the current in-repo behavior).

`exe_dir` is the directory containing the running executable
(`std::env::current_exe()`'s parent). The manifest fallback is the
compile-time `CARGO_MANIFEST_DIR` of the `test-harness` crate joined with
`../test-data`.

## Invariants

- Behavior unchanged: no logic, SQLSTATE, wire-protocol, or baseline change.
  The existing unit, ABI, SDK conformance, and golden suites are the behavior
  oracle and must stay green.
- `FLEX_ODBC_TEST_DATA` set and non-empty is used unconditionally, even when
  the path does not exist; there is no existence check and no fallback.
- Beside-exe candidates are accepted only when they are directories.
- The manifest fallback preserves the current in-repo behavior.
- `target_dir()` is unchanged and unaffected by `FLEX_ODBC_TEST_DATA` or the
  executable location.
- The harness sets `FLEX_ODBC_SAMPLE_DATA` from the same resolved directory for
  spawned sidecars and the in-process CSV server.
- The resolution function is pure (environment value, executable directory,
  manifest directory as inputs) and unit-tested without process-global state.
- No new dependencies; no change to `test-data/`, baselines, `sdk/`, `proto/`,
  `samples/`, or `scripts/`.

## Acceptance

From the repository root in PowerShell 7:

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --exclude flex-odbc-perf -- -D warnings
cargo test -q -p flex-odbc-test-harness --test fixture_path_resolution -- --test-threads=1
cargo test -q -p flex-odbc-test-harness --lib -- --test-threads=1
cargo test -q -p flex-odbc-test-harness -- --test-threads=1
.\scripts\gate.ps1
```

All must be green. The `--lib` line runs the coder's new resolution unit tests;
the full harness suite runs the existing CLI, replay, and conformance tests
plus the new integration test.

## Test contract

`test-harness/tests/fixture_path_resolution.rs` is the executable form of this
spec. It is a red integration fixture: it compiles against the current public
API and fails on the current tree, and passes once the coder implements runtime
resolution. It adds no dependencies and uses
`flex_odbc_test_support::EnvGuard` for process-global environment mutation.
Run it with `--test-threads=1`.

The beside-exe cases copy `CARGO_BIN_EXE_flex-odbc-test-harness` into a
temporary directory, write a minimal `test-data/` (`customers.csv`,
`orders.csv`, and `expected/query-baselines.json`), and run the copied binary
with `--library --queries --case <unique>` and `FLEX_ODBC_TEST_DATA`,
`FLEX_ODBC_CONFORMANCE_SIDECARS`, and `FLEX_ODBC_SAMPLE_DATA` removed. The
fixture uses the `customer_types` query shape the in-process CSV server (the
Rust starter sample) implements, with a distinctive customer name (`BesideExe`, `AboveExe`,
`EnvOverride`) and matching expected rows, so a passing run also proves
`FLEX_ODBC_SAMPLE_DATA` resolves to the same directory. Every spawned child is
bounded by a deadline and killed and reaped in a drop guard.

| Test | Assertion |
| --- | --- |
| `flex_odbc_test_data_selects_all_fixture_paths` | `FLEX_ODBC_TEST_DATA` set to a non-existent path selects `query_baselines::data_dir()`, `query_baselines::query_baselines_path()`, `function_baselines::baselines_path()`, and `parameter_baselines::parameter_baselines_path()`; `target_dir()` is unchanged and equals `CARGO_TARGET_DIR` or `CARGO_MANIFEST_DIR/../target`; an empty value falls through to the manifest directory |
| `copied_harness_finds_test_data_beside_executable` | a copied harness binary finds `test-data/` beside itself; `--library --queries --case beside_exe_case` succeeds and prints `SUMMARY tier=queries passed=1 failed=0`; the in-process CSV server reads the beside-exe `customers.csv` |
| `copied_harness_finds_test_data_one_level_above_executable` | a copied harness binary in `temp/bin/` finds `temp/test-data/` one level above; `--library --queries --case above_exe_case` succeeds and prints `SUMMARY tier=queries passed=1 failed=0` |
| `flex_odbc_test_data_overrides_beside_exe_fixtures` | with a beside-exe `test-data/` holding a different case and a `FLEX_ODBC_TEST_DATA` directory holding `env_override_case`, the env case runs and succeeds; the beside-exe case is not used |
| `in_repo_manifest_fallback_still_works` | with `FLEX_ODBC_TEST_DATA` removed, `query_baselines::data_dir()` equals `CARGO_MANIFEST_DIR/../test-data`; the built binary run from its normal target location with `--library --queries --case customer_types` succeeds and prints `SUMMARY tier=queries passed=1 failed=0` |

The test does not pin the pure resolution function's name or signature; it
observes behavior through the public path functions and the copied binary.

## Replay plan

- No `ScenarioDefinition`, no `REQUIRED_SCENARIOS` entry, and no
  `PENDING_REPLAY` entry is added or removed: there is no captured ODBC
  behavior in this task.
- Classification: not applicable to tooling. Every test is a host-only tooling
  fixture (`replay: none`, `portability: host`). All run green in their own
  binary after implementation. No SQL Server capture, no baseline JSON, no
  deviation entry in `docs/archive/deferred.md`.
- Behavior regression is frozen by the existing unit, ABI, SDK conformance,
  and golden suites in the acceptance commands, which must stay green.

Per-scenario outcome:

| Scenario | Classification | Fixture commit (red) | After implementation |
| --- | --- | --- | --- |
| `flex_odbc_test_data_selects_all_fixture_paths` | host-only tooling | red: `data_dir()` ignores `FLEX_ODBC_TEST_DATA` and returns the manifest path | **green** |
| `copied_harness_finds_test_data_beside_executable` | host-only tooling | red: the copied binary resolves the build machine's manifest path, so `beside_exe_case` is unknown | **green** |
| `copied_harness_finds_test_data_one_level_above_executable` | host-only tooling | red: the copied binary resolves the build machine's manifest path, so `above_exe_case` is unknown | **green** |
| `flex_odbc_test_data_overrides_beside_exe_fixtures` | host-only tooling | red: the copied binary ignores `FLEX_ODBC_TEST_DATA`, so `env_override_case` is unknown | **green** |
| `in_repo_manifest_fallback_still_works` | host-only tooling | green on the current tree (regression guard) | **green** |

## Conflicts / pending

- **Pure resolution function name and signature not pinned.** The test checks
  observable behavior through the public path functions and the copied binary;
  the coder chooses the function name, module, and signature (it must take the
  environment value, executable directory, and manifest directory).
- **Process-global environment and spawned children.** The integration tests
  mutate `FLEX_ODBC_TEST_DATA` and spawn the harness binary; run them with
  `--test-threads=1`. Every child wait is bounded and the child is killed and
  reaped in a drop guard.
- **In-process CSV server query shape.** The in-process CSV server is the Rust
  starter sample and implements only the `customer_types` and
  `longvarchar_20kb` SQL shapes. The
  beside-exe fixtures use that shape with a distinctive customer name so the
  test also proves `FLEX_ODBC_SAMPLE_DATA` resolves to the beside-exe
  directory; the expected rows are schema-version-1 strings, so the query tier
  compares rows without metadata assertions.
- **Test binary location.** The integration test binary's own
  `current_exe()` is under `target/debug/deps`, with no beside-exe `test-data/`
  directory, so in-process resolution with no environment override falls back
  to the manifest directory. The beside-exe and parent-directory cases are
  exercised by copying the harness binary.
- No ODBC reference or capture conflict applies; this is a tooling contract.
