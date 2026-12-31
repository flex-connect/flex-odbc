# CI1 — CI critical-path and gate parity (Phase 0, closes CI2, CI3, CI4, CI5, CI11)

Plan task: `CI1` (grouped CI-audit task closing `CI2`, `CI3`, `CI4`, `CI5`,
`CI11`). Workflow/scripts-only task. This is not an ODBC function: there is no
ODBC reference URL or Reference digest, no SQL Server capture, no
`ScenarioDefinition`, no `REQUIRED_SCENARIOS` change, no
`test-data/expected` baseline, and no `PENDING_REPLAY`. No ODBC scenario replay
or baseline capture applies. The `odbc-test-author` skill's capture/replay steps
do not apply.

Tester owns this spec and the red self-test cases in `scripts/gate.ps1`
(`Invoke-GateSelfTests`, with self-test-local ci.yml inspection helpers). The
coder implements `.github/workflows/ci.yml` and the `scripts/gate.ps1`
implementation changes (`Get-RustSurfaceDocs`, `Get-DocsCheckPlan`
`fixture-freeze`, `Get-ScriptSelfTestPlan` comment). The tester does not edit
implementation functions, `Get-DocsCheckPlan`, `Test-RustSurfaceDoc`, ci.yml,
`docs/ci/agreed-findings.md`, `docs/tracking/items/`, or `.claude/`.

## Scope

In scope:

- `.github/workflows/ci.yml`: `changes` rust-read docs array and
  classification; `unit_test`, `abi_test`, `perf_tests`,
  `queue_runner_selftest`, `scripts_selftest`; job `timeout-minutes`.
- `scripts/gate.ps1`: `Get-RustSurfaceDocs`, `fixture-freeze` docs check,
  self-test cases, `Get-ScriptSelfTestPlan` comment.
- This spec.

Out of scope:

- `sdk/`, `proto/`, `samples/`, `test-data/`, baselines, `.claude/**`,
  `docs/ci/agreed-findings.md`, and `docs/tracking/items/` (architect-owned).
- No other workflow file.

## Sub-item texts

### CI2 — Unit tests waits on Build (debug) only for a 9 s parity step

- Evidence: `.github/workflows/ci.yml:580` (`needs: build_debug`), `:591-595`
  (downloads debug binaries), `:741-744` (`Perf DLL transport parity` uses
  `FLEX_ODBC_DLL` from the artifact); run history: Build (debug) 137-209 s, Unit
  tests starts 166-230 s after run start and finishes last in every sampled run.
- Observed: The critical job waits ~3 min for an artifact it uses for one 9 s
  step.
- Expected: Unit tests starts after change detection and the parity step runs
  in a job that already stages `flex_odbc_test.dll`.
- Needed: Drop `needs: build_debug` from Unit tests, remove the debug-binary
  download, and move `Perf DLL transport parity` to ABI tests or the perf job.

### CI3 — Perf benchmark tests (204-236 s) run inside the critical Unit tests job

- Evidence: `.github/workflows/ci.yml:734-735`
  (`cargo test -p flex-odbc-perf -- --test-threads=1`); step duration
  204-236 s across four sampled runs; the rest of Unit tests is ~350 s.
- Observed: The largest step in the critical job serializes behind the host
  tests.
- Expected: Perf benchmark tests run in a parallel job and Unit tests drops to
  ~350 s.
- Needed: Run `cargo test -p flex-odbc-perf` in its own job (needs `changes`,
  not `build_debug`).

### CI4 — gate.ps1 never runs check-fixture-freeze.ps1

- Evidence: `scripts/gate.ps1:459,1003` run only
  `check-fixture-freeze.ps1 -SelfTest`; the check itself runs only in CI
  (`.github/workflows/ci.yml:851`, PR only) and the queue runner.
- Observed: A frozen-path edit passes the local gate and fails CI.
- Expected: The local gate runs the fixture-freeze check.
- Needed: Add `check-fixture-freeze.ps1 -PrBase` (or the branch-point
  equivalent) to the gate's docs checks.

### CI5 — Four CI jobs lack timeout-minutes

- Evidence: `.github/workflows/ci.yml:44` (`changes`), `:1152`
  (`samples_rust`), `:1204` (`samples_csharp`), `:1242` (`samples_java`) have no
  `timeout-minutes`; the other 13 jobs set one.
- Observed: A hung sample job holds the run for up to the 360-minute default.
- Expected: Every job sets `timeout-minutes`.
- Needed: Add `timeout-minutes` sized from CI run history (1 for `changes`,
  5 for the samples).

### CI11 — Script self-tests (369 s) become near-critical after CI2/CI3

- Evidence: `.github/workflows/ci.yml:139-183` runs all script self-tests in
  one step (369 s) plus PSScriptAnalyzer (57 s); job total 401-551 s.
- Observed: After CI2 and CI3, Script self-tests (~456 s) is the second longest
  job and near the critical path.
- Expected: Script self-tests split into two parallel jobs.
- Needed: Split queue-runner self-tests and script self-tests into two jobs.

## Expected behavior (settled contract)

### CI1 — docs-only classification parity

- In `.github/workflows/ci.yml` `changes` job `Classify changed paths` step,
  define a bash array `rust_read_docs=( ... )` with the 12 exact paths from
  `scripts/gate.ps1` `Test-RustSurfaceDoc`, one per line:
  `docs/developer/sidecar-guide.md`, `docs/developer/grpc-deployment.md`,
  `docs/adr/0003-odbc-object-model.md`,
  `docs/adr/0005-dsn-setup-dialog.md`, `docs/adr/0007-grpc-transport.md`,
  `docs/adr/0007-grpc-transport-grill-notes.md`,
  `docs/adr/0023-server-sdk-router.md`,
  `docs/agent-changes/gitattributes-agent-dir-normalize.md`,
  `docs/deferred.md`, `docs/deferred/open.md`, `AGENTS.md`, `CONTRIBUTING.md`.
- In the `docs_only` while loop, before the `docs/*` and `*.md` cases, treat a
  path matching any `rust_read_docs` entry or `docs/deferred/archive/*` as code
  (`docs_only=false`, break).
- In `scripts/gate.ps1`, add `Get-RustSurfaceDocs` returning the exact list;
  `Test-RustSurfaceDoc` uses it plus the `docs/deferred/archive/*` prefix.
- The gate self-test asserts parity between `Get-RustSurfaceDocs`, the ci.yml
  `rust_read_docs` array, and `scripts/queue-runner/triage.ps1` `$rustDocs`
  (all three identical), and asserts `docs/deferred/archive/*` is handled in
  ci.yml.

### CI2 — Unit tests no longer waits on Build (debug)

- `unit_test` job: `needs: changes` (not `build_debug`), add
  `if: github.event_name != 'schedule' && needs.changes.outputs.docs_only != 'true'`,
  remove the `Download debug binaries` step, remove the `Perf DLL transport
  parity` step.
- Move `Perf DLL transport parity` to the `abi_test` job (it already
  downloads/stages `flex_odbc_test.dll`): step name `Perf DLL transport
  parity`, env `FLEX_ODBC_DLL: ${{ github.workspace }}\artifacts\flex_odbc_test.dll`,
  run `cargo test -p flex-odbc-perf --test mock_acceptance dll_transport_parity -- --ignored --test-threads=1`.

### CI3 — Perf benchmark tests run in their own job

- Add a new job `perf_tests` (name `Perf tests`) with `needs: changes`, the same
  docs-only/schedule `if`, `runs-on: windows-latest`, `timeout-minutes: 10`,
  checkout, Install Rust, Cargo deps cache, Cargo debug target cache, and step
  `Perf benchmark tests` running
  `cargo test -p flex-odbc-perf -- --test-threads=1`.
- Remove the `Perf benchmark tests` step from `unit_test`.

### CI4 — Local gate runs the fixture-freeze check

- Add a `fixture-freeze` entry to `Get-DocsCheckPlan` in `scripts/gate.ps1`
  invoking `scripts/check-fixture-freeze.ps1` with args `@('-PrBase', $MergeBase)`
  and a failure message.
- The gate self-test `docs-check-plan-count` is 9, the expected names include
  `fixture-freeze`, and `Get-DocsCheckPlan -MergeBase 'abc'` includes
  `fixture-freeze` with `-PrBase abc`.

### CI5 — Every job sets timeout-minutes

- Add `timeout-minutes: 1` to `changes`.
- Add `timeout-minutes: 5` to `samples_rust`, `samples_csharp`, `samples_java`.
- Every job in ci.yml must set `timeout-minutes` (including the new `perf_tests`
  and `queue_runner_selftest` jobs, both `timeout-minutes: 10`).

### CI11 — Script self-tests split into two parallel jobs

- Split `scripts_selftest` into two jobs:
  - `queue_runner_selftest` (name `Queue runner self-tests`) runs the
    queue-runner `-SelfTest*` switch discovery, required-switch check, and
    loop.
  - `scripts_selftest` (name `Script self-tests`, kept — it is a required
    check) keeps the script self-test commands, python self-tests, and
    PSScriptAnalyzer.
- Both `needs: changes`, both use
  `if: ${{ !cancelled() && (needs.changes.outputs.scripts == 'true' || needs.changes.result != 'success') }}`,
  `runs-on: windows-latest`, `timeout-minutes: 10`, checkout.
- Update the `gate.ps1` `Get-ScriptSelfTestPlan` comment to name both jobs (the
  plan still runs both sets; the 27-command count is unchanged).

## Tests

All tests are red self-test cases in `scripts/gate.ps1` `Invoke-GateSelfTests`.
The self-test defines local helpers to extract ci.yml job blocks and arrays and
parses `scripts/queue-runner/triage.ps1` `$rustDocs`; no implementation function
is edited by the tester. Hermetic: reads repository files only.

- `ci-docs-only-rust-read-docs-parity`: `Get-RustSurfaceDocs` (guarded with
  `Get-Command` so the red run fails cleanly) has 12 paths; ci.yml `changes`
  job `rust_read_docs` array equals it; triage.ps1 `$rustDocs` equals it;
  ci.yml `changes` job handles `docs/deferred/archive/*`.
- `ci-docs-only-rust-read-doc-classification`: every `Get-RustSurfaceDocs`
  path and `docs/deferred/archive/2026-12.md` is `Test-RustSurfaceDoc` true and
  `Test-DocsOnly` false; `docs/queue-lanes.md` is docs-only.
- `ci-unit-tests-no-build-debug`: `unit_test` block has `needs: changes`, the
  docs-only/schedule `if`, no `build_debug` need, no `Download debug
  binaries`/`flex-odbc-debug-binaries`, no `Perf DLL transport
  parity`/`dll_transport_parity`, no `Perf benchmark tests`/`cargo test -p
  flex-odbc-perf -- --test-threads=1`.
- `ci-perf-dll-parity-in-abi-tests`: `abi_test` block has `Perf DLL transport
  parity`, `FLEX_ODBC_DLL` `artifacts\flex_odbc_test.dll`, and the
  `dll_transport_parity` command.
- `ci-perf-tests-own-job`: `perf_tests` block exists with `needs: changes`,
  docs-only/schedule `if`, `timeout-minutes`, and
  `cargo test -p flex-odbc-perf -- --test-threads=1`; `unit_test` has no
  `Perf benchmark tests`.
- `ci-jobs-timeout-minutes`: every job block under `jobs:` has
  `timeout-minutes: <int>`; `changes` is 1; `samples_rust`/`samples_csharp`/
  `samples_java` are 5; `perf_tests` and `queue_runner_selftest` are 10.
- `ci-selftest-jobs-split`: `scripts_selftest` has no
  `queue-runner.ps1`/`-SelfTestCheckWait`, keeps `Run script self-tests`/
  `PSScriptAnalyzer`/`check-secrets.ps1`/python self-tests;
  `queue_runner_selftest` exists with `queue-runner.ps1`,
  `-SelfTestCheckWait`, `-SelfTestFixtureFreeze`, `needs: changes`, the
  `scripts == 'true'`/`result != 'success'` `if`, `timeout-minutes`;
  `name: Script self-tests` still exists.
- `gate-docs-check-fixture-freeze`: `Get-DocsCheckPlan -MergeBase 'abc'`
  includes `fixture-freeze` invoking `scripts/check-fixture-freeze.ps1` with
  `-PrBase abc` and a failure message; `docs-check-plan-count` is 9 and the
  names list includes `fixture-freeze`.

Red before implementation: `Get-RustSurfaceDocs` is absent; the ci.yml
`rust_read_docs` array and archive handling are absent; `unit_test` still needs
`build_debug`, downloads the artifact, and runs the perf and parity steps;
`abi_test` has no parity step; `perf_tests` does not exist; four jobs lack
`timeout-minutes`; `scripts_selftest` still runs queue-runner self-tests and
`queue_runner_selftest` does not exist; `Get-DocsCheckPlan` has 8 entries and
no `fixture-freeze`. Green after the coder implements the ci.yml and
`scripts/gate.ps1` changes.

## Replay plan

This is a workflow/scripts task; no ODBC scenario replay, no SQL Server
capture, no baseline fixture, and no `PENDING_REPLAY` entries. Each sub-item
maps to one gate self-test ID:

| Requirement / sub-item | Test ID | Command |
|---|---|---|
| CI1 — `Get-RustSurfaceDocs`, ci.yml `rust_read_docs`, and triage.ps1 `$rustDocs` parity; archive wildcard handled | `ci-docs-only-rust-read-docs-parity` | `.\scripts\gate.ps1 -SelfTest` |
| CI1 — Rust-read paths not docs-only; ordinary docs still docs-only | `ci-docs-only-rust-read-doc-classification` | `.\scripts\gate.ps1 -SelfTest` |
| CI2 — `unit_test` needs only `changes`, docs-only/schedule `if`, no debug artifact or perf steps | `ci-unit-tests-no-build-debug` | `.\scripts\gate.ps1 -SelfTest` |
| CI2 — `Perf DLL transport parity` moved to `abi_test` against `artifacts\flex_odbc_test.dll` | `ci-perf-dll-parity-in-abi-tests` | `.\scripts\gate.ps1 -SelfTest` |
| CI3 — `perf_tests` job runs the perf benchmarks; `unit_test` no longer does | `ci-perf-tests-own-job` | `.\scripts\gate.ps1 -SelfTest` |
| CI4 — `Get-DocsCheckPlan` includes `fixture-freeze` with `-PrBase $MergeBase`; count 9 and name present | `gate-docs-check-fixture-freeze` | `.\scripts\gate.ps1 -SelfTest` |
| CI5 — every job sets `timeout-minutes`; `changes` 1; sample jobs 5; `perf_tests` and `queue_runner_selftest` 10 | `ci-jobs-timeout-minutes` | `.\scripts\gate.ps1 -SelfTest` |
| CI11 — queue-runner self-tests split into `queue_runner_selftest`; `scripts_selftest` keeps script/python/PSScriptAnalyzer | `ci-selftest-jobs-split` | `.\scripts\gate.ps1 -SelfTest` |

## Verification commands

- `.\scripts\gate.ps1 -SelfTest` — the eight new/updated test IDs pass after
  implementation; red before. The existing `docs-check-plan-fixture-freeze` and
  `docs-check-plan-count` assertions are also red until CI4 lands.
- `.\scripts\gate.ps1` — full local gate, including the new `fixture-freeze`
  docs check (`scripts/check-fixture-freeze.ps1 -PrBase $MergeBase`) and script
  self-tests; a docs/scripts diff skips the Rust tiers.
- `.\scripts\check-fixture-freeze.ps1 -PrBase main` — the check itself exits 0
  on the task branch when no frozen path is edited.
- `.\scripts\gate.ps1 -SelfTest` for all other self-test IDs — unchanged and
  green.

## Conflicts / pending

- CI11's `Get-ScriptSelfTestPlan` comment update is in an implementation
  function and is left to the coder; the 27-command count in
  `script-plan-command-count` is unchanged and stays green.
- `docs/ci/agreed-findings.md`, `docs/tracking/items/`, and `.claude/` are
  architect-owned; the tester does not edit them.
- No capture contradicts the ODBC reference because no ODBC reference,
  capture, or baseline applies to this task.
