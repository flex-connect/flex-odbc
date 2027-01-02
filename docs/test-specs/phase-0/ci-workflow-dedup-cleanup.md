# CI6 — CI workflow dedup and cache cleanup (Phase 0, closes CI7, CI8, CI9, CI10)

Plan task: `CI6` (grouped CI-audit task closing `CI7`, `CI8`, `CI9`, `CI10`).
Workflow/scripts-only task. This is not an ODBC function: there is no ODBC
reference URL or Reference digest, no SQL Server capture, no
`ScenarioDefinition`, no `REQUIRED_SCENARIOS` change, no
`test-data/expected` baseline, and no `PENDING_REPLAY`. No ODBC scenario replay
or baseline capture applies; the `odbc-test-author` skill's capture/replay
steps do not apply.

Tester owns this spec and the red self-test cases in `scripts/gate.ps1`
(`Invoke-GateSelfTests`, with self-test-local ci.yml inspection helpers). The
coder implements `scripts/restrict-launch-dacl.ps1`,
`.github/actions/install-rust/action.yml`,
`.github/actions/cargo-cache/action.yml`,
`.github/actions/stage-binaries/action.yml`, and `.github/workflows/ci.yml`.
The tester does not edit implementation functions, ci.yml,
`.github/actions/`, `docs/audits/ci/agreed-findings.md`, `docs/tracking/items/`, or
`.claude/`.

## Scope

In scope:

- `scripts/restrict-launch-dacl.ps1` (new).
- `.github/actions/install-rust/action.yml` (new).
- `.github/actions/cargo-cache/action.yml` (new).
- `.github/actions/stage-binaries/action.yml`.
- `.github/workflows/ci.yml`: `dependency_scan`, `lint`, `build_debug`,
  `build_release`, `installer_build`, `unit_test`, `client-simulator`,
  `abi_test`, `conformance`, `samples_rust`, `samples_csharp`, `perf`.
- `scripts/gate.ps1` self-test cases in `Invoke-GateSelfTests`.
- This spec.

Out of scope:

- `sdk/`, `proto/`, `samples/`, `test-data/`, baselines, `.claude/**`,
  `docs/audits/ci/agreed-findings.md`, and `docs/tracking/items/` (architect-owned).
- No other workflow file; no driver behavior.

## Sub-item texts

### CI6 — Launch-directory DACL block duplicated in two jobs

- Evidence: `.github/workflows/ci.yml:625-672` (Unit tests) and `:1076-1144`
  (Conformance) contain the same launch-directory DACL restriction block (~50
  lines each).
- Observed: Two copies of the ADR 0042 launch-path invariant drift
  independently.
- Expected: One shared implementation of the DACL restriction.
- Needed: Extract to a composite action or a script under `scripts/`.

### CI7 — Cargo cache restore duplicated 7x; Install Rust 10x

- Evidence: Cargo dependency cache restore at
  `.github/workflows/ci.yml:371-379`, `599-607`, `879-887`, `938-946`,
  `1048-1056`, `1170-1178`, `1294-1302`; debug target cache restore in six
  jobs; Install Rust in ten jobs (`:223`, `253`, `365`, `440`, `594`, `874`,
  `933`, `1043`, `1165`, `1288`).
- Observed: A cache key or path change must be edited in seven places.
- Expected: One composite action per repeated block.
- Needed: Extract `.github/actions/cargo-cache` and
  `.github/actions/install-rust` composite actions.

### CI8 — samples_rust rebuilds rust-sidecar.exe already in the debug artifact

- Evidence: Build (debug) builds `flex-odbc-rust-sample`
  (`.github/workflows/ci.yml:307-308`) and stages `rust-sidecar.exe` into the
  debug artifact (`:334`); `samples_rust` downloads that artifact (`:1162`) and
  rebuilds the sample (`:1194`) to place it at `target\debug\rust-sidecar.exe`
  (`:1200`).
- Observed: Redundant compile in the sample job.
- Expected: `samples_rust` uses the staged binary.
- Needed: Copy `artifacts\rust-sidecar.exe` to `target\debug\rust-sidecar.exe`
  instead of rebuilding.

### CI9 — cargo-deny installed from source every run, no cache

- Evidence: `.github/workflows/ci.yml:230-231` runs `cargo install cargo-deny
  --locked --version 0.22.3` with no cache; Dependency scan takes 111-144 s.
- Observed: Every run recompiles cargo-deny.
- Expected: Dependency scan restores a cached cargo-deny binary.
- Needed: Cache the installed binary keyed by version, or use a prebuilt
  release download.

### CI10 — samples_csharp builds tools/sqlserver-baseline, unreferenced by sample tests

- Evidence: `.github/workflows/ci.yml:1227-1228` builds
  `tools/sqlserver-baseline/SqlServerBaseline.csproj` in `samples_csharp`; no
  file under `samples/csharp-sample` references the tool; step duration 4 s.
- Observed: Dead build step in the sample job.
- Expected: `samples_csharp` builds only what the sample tests use.
- Needed: Remove the step, or document why the compile check belongs there.

## Expected behavior (settled contract)

### CI6 — one shared launch-DACL script

- New `scripts/restrict-launch-dacl.ps1`:
  - `param([string[]]$Executable = @())` and
    `$ErrorActionPreference = 'Stop'`.
  - Pins each `-Executable` file's DACL to the current user, SYSTEM
    (`S-1-5-18`), and Administrators (`S-1-5-32-544`), `FullControl` `Allow`
    with no inheritance flags (`SetAccessRuleProtection($true, $false)`).
  - Pins the launch directory chain — workspace `(Get-Location).Path`,
    `target\debug`, `$env:TEMP` when on the same volume, and every ancestor up
    to the volume root — with inheritable
    `ContainerInherit|ObjectInherit` `FullControl` `Allow` for the same
    principals.
  - Skips the volume root on `Set-Acl` failure with a message; throws
    otherwise.
- `.github/workflows/ci.yml` `unit_test` runs `.\scripts\restrict-launch-dacl.ps1`.
- `.github/workflows/ci.yml` `conformance` runs
  `.\scripts\restrict-launch-dacl.ps1 -Executable 'target\debug\flex-odbc-stub-provider.exe','target\debug\flex-odbc-mock-sidecar.exe'`.
- `.github/actions/stage-binaries/action.yml` runs
  `.\scripts\restrict-launch-dacl.ps1 -Executable 'target\debug\flex-odbc-mock-sidecar.exe'`.
- No inline `SetAccessRuleProtection` remains in `ci.yml` or
  `stage-binaries/action.yml`.

### CI7 — install-rust and cargo-cache composite actions

- New `.github/actions/install-rust/action.yml`:
  - Composite action with input `components` default `''`.
  - Step uses `dtolnay/rust-toolchain@d915a31d3cb64096b97269d1c7dd6373c82e7d31`
    with `toolchain: 1.100.1` and `components: ${{ inputs.components }}`.
- New `.github/actions/cargo-cache/action.yml`:
  - Composite action with inputs `save-deps` default `'false'`, `save-target`
    default `'false'`, `target` default `'debug'`, `test-dll` default `'false'`
    (no single `save` input).
  - Dependency cache when `save-deps == 'true'` uses
    `actions/cache@55cc8345863c7cc4c66a329aec7e433d2d1c52a9`; otherwise
    `actions/cache/restore@55cc8345863c7cc4c66a329aec7e433d2d1c52a9`; path
    `~/.cargo/registry` and `~/.cargo/git`, key
    `${{ runner.os }}-cargo-deps-${{ hashFiles('**/Cargo.lock', '**/Cargo.toml', 'rust-toolchain.toml') }}`,
    restore-keys `${{ runner.os }}-cargo-deps-`.
  - Debug target cache when `target == 'debug'`: path `target/debug` plus
    `target/test-dll` when `test-dll == 'true'`, key
    `${{ runner.os }}-cargo-debug-${{ hashFiles('**/Cargo.lock', '**/Cargo.toml', 'rust-toolchain.toml') }}-${{ hashFiles('sdk/**/*.rs', 'crates/**/*.rs', 'setup/**/*.rs', 'test-harness/**/*.rs', 'samples/**/*.rs', 'tools/client-simulator/**/*.rs', 'tools/perf/**/*.rs', 'proto/**/*.proto', 'config/setup-schema.json', 'sdk/abi-tests/exported-symbols.txt', 'tools/client-simulator/power-bi/direct-query/direct-query-cases.json', 'test-data/expected/sql-normalization.json', 'setup/flex_odbc_setup.def', 'test-harness/app.manifest', '**/build.rs') }}`
    (CI032: the source hash uses explicit roots, never `**/*.rs` or
    `tools/**/*.rs`, which can match generated files under a nested
    standalone-workspace target such as `tools/dm-proxy/target/`; it includes
    the compile-time inputs `direct-query-cases.json`,
    `sql-normalization.json`, `flex_odbc_setup.def`, and `app.manifest`),
    restore-keys `${{ runner.os }}-cargo-debug-`; uses `actions/cache` when
    `save-target == 'true'`, otherwise `actions/cache/restore`.
  - Release target cache when `target == 'release'`: path `target/release`, key
    `${{ runner.os }}-cargo-release-${{ hashFiles('**/Cargo.lock', '**/Cargo.toml', 'rust-toolchain.toml') }}`,
    restore-keys `${{ runner.os }}-cargo-release-`; uses `actions/cache` when
    `save-target == 'true'`, otherwise `actions/cache/restore`.
- `ci.yml` has 9 `./.github/actions/install-rust` uses (CI032: `installer_build`
  and `client-simulator` reuse build artifacts and install no Rust):
  - `lint` passes `components: rustfmt, clippy` (CI029); the dedicated Lint
    job owns workspace and custom-action formatting and clippy.
  - The other 8 (`dependency_scan`, `build_debug`, `build_release`,
    `unit_test`, `abi_test`, `conformance`, `samples_rust`, `perf`) pass no
    components.
- `ci.yml` has 7 `./.github/actions/cargo-cache` uses (the `perf` job
  downloads the release benchmark binary artifact instead; step 1 CI speedup;
  CI032 drops `client-simulator`):
  - `build_debug`: `save-deps: 'true'`, `save-target: 'true'`, `target: debug`,
    `test-dll: 'true'`.
  - `lint`: `target: debug`, `test-dll: 'true'` (restore-only: no save flags;
    CI029; CI032: `test-dll` keeps the cache path list, and so the cache
    version, identical to `build_debug`).
  - `build_release`: `save-target: 'true'`, `target: release` (no
    `save-deps`).
  - `unit_test`: `target: debug`, `test-dll: 'true'` (no save flags; CI032:
    same cache version as `build_debug`).
  - `abi_test`, `conformance`, `samples_rust`: `target: debug`,
    `test-dll: 'true'` (no save flags).
- No inline `dtolnay/rust-toolchain` remains in `ci.yml`. No cargo-cache
  consumer job (`build_debug`, `lint`, `build_release`, `unit_test`,
  `abi_test`, `conformance`, `samples_rust`) uses `actions/cache` inline;
  `dependency_scan` keeps its CI9 `actions/cache` step.

### CI8 — samples_rust uses the debug artifact

- `samples_rust` removes the `Build Rust sample` step
  (`cargo build -p flex-odbc-rust-sample`).
- Adds a step copying `artifacts\rust-sidecar.exe` to
  `target\debug\rust-sidecar.exe`.
- Keeps `cargo test -p flex-odbc-rust-sample -- --test-threads=1` and
  `sidecar-path: 'target\debug\rust-sidecar.exe'`.
- CI028 left the `samples_rust` test command unchanged; the shared test-binary
  runner covers `unit_test`, `abi_test`, and `conformance`.

### CI9 — dependency_scan caches cargo-deny

- `dependency_scan` adds a cache step `id: cargo-deny-cache` using
  `actions/cache@55cc8345863c7cc4c66a329aec7e433d2d1c52a9` with path
  `~/.cargo/bin/cargo-deny` and key
  `${{ runner.os }}-cargo-deny-0.22.3`.
- The `Install cargo-deny` step gets
  `if: steps.cargo-deny-cache.outputs.cache-hit != 'true'` and keeps
  `cargo install cargo-deny --locked --version 0.22.3`.

### CI10 — samples_csharp has no baseline-tool build

- `samples_csharp` removes the `Build the SQL Server baseline tool` step
  (`dotnet build tools/sqlserver-baseline/SqlServerBaseline.csproj ...`).
- Keeps the C# sample test and build steps.

## Tests

All tests are red self-test cases in `scripts/gate.ps1` `Invoke-GateSelfTests`.
The self-test defines local helpers to extract ci.yml job blocks
(`Get-CiYamlJobNames`, `Get-CiYamlJobBlock`), action `uses:` blocks and their
`with:` values, and action input defaults. No implementation function is edited
by the tester. Hermetic: reads repository files only.

- `ci-dacl-script-extracted`: `scripts/restrict-launch-dacl.ps1` exists with
  `param([string[]]$Executable = @())`, `$ErrorActionPreference = 'Stop'`, the
  three principals (`S-1-5-18`, `S-1-5-32-544`), `FullControl`,
  `SetAccessRuleProtection`, `ContainerInherit`/`ObjectInherit`, `Set-Acl`, and
  the volume-root skip; `unit_test` calls the script; `conformance` calls it
  with both executables; `stage-binaries/action.yml` calls it with the mock
  sidecar; no inline `SetAccessRuleProtection` remains in `ci.yml` or
  `stage-binaries/action.yml`.
- `ci-install-rust-action`: `.github/actions/install-rust/action.yml` is a
  composite action with input `components` default `''`, using
  `dtolnay/rust-toolchain@d915a31d3cb64096b97269d1c7dd6373c82e7d31`,
  `toolchain: 1.100.1`, and `components: ${{ inputs.components }}`; `ci.yml`
  has 9 uses, only `lint` passes `components: rustfmt, clippy`, the other 8
  pass none, and no inline `dtolnay/rust-toolchain` remains.
- `ci-cargo-cache-action`: `.github/actions/cargo-cache/action.yml` is a
  composite action with defaults `save-deps` `'false'`, `save-target`
  `'false'`, `target` `'debug'`, `test-dll` `'false'` (and no `save` input);
  deps path/key/restore-keys with `save-deps == 'true'` choosing
  `actions/cache` vs `actions/cache/restore@55cc8345863c7cc4c66a329aec7e433d2d1c52a9`;
  debug and release target cache blocks (path, key, restore-keys,
  `target == 'debug'`/`'release'`, `test-dll == 'true'` adding
  `target/test-dll`) with `save-target == 'true'` choosing `actions/cache` vs
  `actions/cache/restore`; the debug key is the CI032 `cargo-debug-` key
  with the explicit source-root and compile-time-input hash and no `**/*.rs`
  or `tools/**/*.rs`; `ci.yml` has 7 uses
  with the per-job inputs above (only `build_debug` sets `save-deps: 'true'`;
  `build_release` sets `save-target: 'true'` and neither sets `save`); none of
  those 7 consumer jobs uses `actions/cache` inline (`dependency_scan`'s CI9
  cache step is allowed).
- `ci-lint-job` (CI029): `lint` (`Lint`) needs `changes`, uses the same `if`
  as `build_debug`, runs on `windows-latest` with `timeout-minutes: 30`,
  checks out the repository, installs Rust with
  `components: rustfmt, clippy`, restores the debug cargo cache
  (`target: debug`, `test-dll: 'true'`, no save flags), runs
  `cargo fmt --all -- --check`,
  `cargo clippy --workspace --all-targets -- -D warnings`,
  `cargo fmt --manifest-path installer\custom-action\Cargo.toml -- --check`,
  and `cargo clippy --manifest-path installer\custom-action\Cargo.toml -- -D warnings`,
  and uses neither inline `actions/cache` nor `dtolnay/rust-toolchain`;
  no job other than `lint` runs `cargo fmt` or `cargo clippy`, and
  `build_debug` passes no `components`; `installer_build` has no
  `install-rust` use and no cargo command (CI032).
- `ci-samples-rust-uses-artifact`: `samples_rust` has no `Build Rust sample`
  step and no `cargo build -p flex-odbc-rust-sample`; it copies
  `artifacts\rust-sidecar.exe` to `target\debug\rust-sidecar.exe` and keeps
  `cargo test -p flex-odbc-rust-sample -- --test-threads=1` and
  `sidecar-path: 'target\debug\rust-sidecar.exe'`.
- `ci-cargo-deny-cache`: `dependency_scan` has a `cargo-deny-cache` step using
  `actions/cache@55cc8345863c7cc4c66a329aec7e433d2d1c52a9`, path
  `~/.cargo/bin/cargo-deny`, key `${{ runner.os }}-cargo-deny-0.22.3`; the
  `Install cargo-deny` step has
  `if: steps.cargo-deny-cache.outputs.cache-hit != 'true'` and keeps
  `cargo install cargo-deny --locked --version 0.22.3`.
- `ci-samples-csharp-no-baseline-build`: `samples_csharp` has no `Build the SQL
  Server baseline tool` step and no `SqlServerBaseline.csproj`; keeps
  `Sidecar.Tests.csproj` and `samples/csharp-sample/src/Sidecar.csproj`.
- `ci-perf-uses-release-artifact` (CI026): `perf` keeps `install-rust`, has no
  `cargo-cache` or `actions/cache`, `needs: [build_debug, build_release]`,
  sets `CARGO_BIN_EXE_flex-odbc-perf` to
  `${{ github.workspace }}\artifacts\flex-odbc-perf.exe`, downloads
  `flex-odbc-debug-binaries` before `flex-odbc-perf-release` into `artifacts`,
  and runs both enforced `perf.ps1` commands (local release and mock DLL
  release against the merge-base baselines); `build_release` runs
  `cargo build --release --locked -p flex-odbc-perf`, stages
  `Join-Path $release "flex-odbc-perf.exe"` into `artifacts-perf`, and uploads
  `flex-odbc-perf-release`.
- `ci-build-release-skip-sample` (CI026): `build_release` runs
  `.\scripts\build-sdk.ps1 -SkipSample` and no bare
  `run: .\scripts\build-sdk.ps1`.
- `ci-build-debug-single-rust-build` (CI026, CI032): `build_debug` runs one
  `cargo build -p flex-odbc-test-harness -p flex-odbc-perf -p flex-odbc-rust-sample -p client-simulator`
  with no separate harness+perf build, no separate
  `cargo build -p flex-odbc-rust-sample`, no separate
  `cargo build -p client-simulator`, no `Build Rust sample sidecar` step, and
  stages `client-simulator.exe`. CI033: `flex-odbc-setup` stays in its own
  `cargo build -p flex-odbc-setup` invocation; combining it into the
  four-package invocation was investigated and rejected because cargo feature
  unification changes the setup DLL exports (full ODBC ABI instead of
  `ConfigDSN`/`ConfigDSNW`), so the gate requires the separate setup build,
  the four-package invocation without `flex-odbc-setup`, four `cargo build`
  lines total, and the test-DLL/dm-proxy builds and staged artifacts
  unchanged.
- `ci-e2e-no-rust` (CI032): `client-simulator` has no `install-rust`, no
  `cargo-cache`, no `actions/cache`, no `dtolnay/rust-toolchain`, and no cargo
  command; it keeps `needs: [build_debug, build_release]`, downloads both
  artifacts, uses `stage-binaries`, and runs
  `.\scripts\replay-scenarios.ps1 -Parallel -SkipBuild` and
  `.\scripts\test-dm.ps1 -Provision -RequireRun -VerifyCleanup -ClientSimulator -SkipBuild`.
- `ci-stage-binaries-client-simulator` (CI032): `stage-binaries/action.yml`
  copies `artifacts\client-simulator.exe` to `target\debug\`.
- `ci-build-release-installer-custom-action` (CI032): `build_release` runs
  `cargo build --release --locked --manifest-path installer\custom-action\Cargo.toml --target-dir target\installer-custom-action`
  and stages `target\installer-custom-action\release\flex_odbc_installer_ca.dll`.
- `ci-installer-build-reuses-artifacts` (CI032): `installer_build` has no
  `install-rust` and no cargo command, stages
  `artifacts\flex_odbc_installer_ca.dll` to
  `target\installer-custom-action\release\flex_odbc_installer_ca.dll`, runs
  `.\scripts\build-installer.ps1 -SkipBuild -SkipCustomAction` and
  `.\scripts\build-installer.ps1 -SkipBuild -Version $next -SkipCustomAction -SkipToolRestore`,
  and keeps `actions/setup-dotnet@`.
- `ci-script-skip-build-switches` (CI032): `scripts/replay-scenarios.ps1` and
  `scripts/test-dm.ps1` declare `[switch]$SkipBuild`; `scripts/build-installer.ps1`
  declares `[switch]$SkipCustomAction` and `[switch]$SkipToolRestore`.

Red before implementation: `scripts/restrict-launch-dacl.ps1`,
`.github/actions/install-rust/action.yml`, and
`.github/actions/cargo-cache/action.yml` are absent; `ci.yml` still has inline
`dtolnay/rust-toolchain`, inline `actions/cache` in the seven cargo-cache
consumer jobs, inline `SetAccessRuleProtection` in `unit_test`/`conformance` and in
`stage-binaries/action.yml`; `dependency_scan` has no `cargo-deny-cache`;
`samples_rust` still runs `Build Rust sample`; `samples_csharp` still builds
`SqlServerBaseline.csproj`. Green after the coder implements the changes.

## Replay plan

This is a workflow/scripts task; no ODBC scenario replay, no SQL Server
capture, no baseline fixture, and no `PENDING_REPLAY` entries. Each sub-item
maps to one gate self-test ID:

| Requirement / sub-item | Test ID | Command |
|---|---|---|
| CI6 — shared DACL script extracted; unit_test/conformance/stage-binaries call it; no inline block | `ci-dacl-script-extracted` | `.\scripts\gate.ps1 -SelfTest` |
| CI7 — `install-rust` composite action; 9 uses in ci.yml; no inline dtolnay | `ci-install-rust-action` | `.\scripts\gate.ps1 -SelfTest` |
| CI7 — `cargo-cache` composite action with `save-deps`/`save-target`; 7 uses with per-job inputs; debug key v2 with explicit source hash; no inline `actions/cache` in those 7 jobs | `ci-cargo-cache-action` | `.\scripts\gate.ps1 -SelfTest` |
| CI029 — dedicated `lint` job owns workspace and custom-action fmt/clippy; restore-only debug cache; build jobs drop lint | `ci-lint-job` | `.\scripts\gate.ps1 -SelfTest` |
| CI8 — samples_rust copies the staged `rust-sidecar.exe` instead of rebuilding | `ci-samples-rust-uses-artifact` | `.\scripts\gate.ps1 -SelfTest` |
| CI9 — dependency_scan caches `cargo-deny` binary keyed by version | `ci-cargo-deny-cache` | `.\scripts\gate.ps1 -SelfTest` |
| CI10 — samples_csharp no longer builds `SqlServerBaseline.csproj` | `ci-samples-csharp-no-baseline-build` | `.\scripts\gate.ps1 -SelfTest` |
| CI026 — perf downloads the release perf artifact; build_release skips the sample; build_debug builds harness+perf+sample in one invocation | `ci-perf-uses-release-artifact`, `ci-build-release-skip-sample`, `ci-build-debug-single-rust-build` | `.\scripts\gate.ps1 -SelfTest` |
| CI032 — E2E job runs no Rust and passes `-SkipBuild`; stage-binaries copies client-simulator; build_release builds/stages the installer custom action; installer_build reuses it; scripts declare the skip switches | `ci-e2e-no-rust`, `ci-stage-binaries-client-simulator`, `ci-build-release-installer-custom-action`, `ci-installer-build-reuses-artifacts`, `ci-script-skip-build-switches` | `.\scripts\gate.ps1 -SelfTest` |

## Verification commands

- `.\scripts\gate.ps1 -SelfTest` — the new test IDs fail before
  implementation and pass after; all existing IDs stay green.
- `.\scripts\gate.ps1` — full local gate; a docs/scripts diff skips the Rust
  tiers and runs the docs checks and the script self-tests through the shared
  runner `scripts/run-script-selftests.ps1`.
- `.\scripts\PSScriptAnalyzerSettings.psd1` findings — the new
  `scripts/restrict-launch-dacl.ps1` passes PSScriptAnalyzer.

## Conflicts / pending

- `docs/audits/ci/agreed-findings.md`, `docs/tracking/items/`, and `.claude/` are
  architect-owned; the tester does not edit them.
- No capture contradicts the ODBC reference because no ODBC reference,
  capture, or baseline applies to this task.
- No deferred or pending replay items.
