# CI1 — CI critical-path and gate parity (Phase 0, closes CI4, CI5, CI11, W43; CI2 and CI3 wontfix)

Plan tasks: `CI1` (grouped CI-audit task closing `CI4`, `CI5`, `CI11`; `CI2`
and `CI3` are wontfix because `unit_test` depends on `build_debug` for the
warm debug target cache and the debug artifact) and `W43` (doc-consistency
assertions moved out of the Rust tier, ADR status/implementation trace).
Workflow/scripts-only task. This is not an ODBC function: there is no ODBC
reference URL or Reference digest, no SQL Server capture, no
`ScenarioDefinition`, no `REQUIRED_SCENARIOS` change, no `test-data/expected`
baseline, and no `PENDING_REPLAY`. No ODBC scenario replay or baseline
capture applies. The `odbc-test-author` skill's capture/replay steps do not
apply.

Tester owns this spec and the red self-test cases in `scripts/gate.ps1`
(`Invoke-GateSelfTests`, with self-test-local ci.yml inspection helpers). The
coder implements `.github/workflows/ci.yml`, the `scripts/gate.ps1`
implementation changes (`Get-RustSurfaceDocs`, `Test-RustSurfaceDoc`,
`Get-DocsCheckPlan`, `Get-ScriptSelfTestPlan`), `scripts/check-doc-consistency.ps1`,
`scripts/check-adr-status.ps1`, `scripts/queue-runner/triage.ps1`, the ADR
`Implementation:` lines, and the W43 tracking closure. The tester does not
edit implementation functions, ci.yml, `docs/tracking/items/`, ADRs, or
`.claude/`.

## Scope

In scope:

- `.github/workflows/ci.yml`: `changes` `rust_read_docs` array (now empty)
  and classification; `queue_runner_selftest`, `scripts_selftest`; `docs_checks`;
  job `timeout-minutes`; `unit_test` keeps `needs: build_debug`, the debug
  artifact download, the perf benchmark tests, and the parity step.
- `scripts/gate.ps1`: `Get-RustSurfaceDocs`, `Test-RustSurfaceDoc`,
  `Get-DocsCheckPlan`, `Get-ScriptSelfTestPlan`, self-test cases.
- `scripts/check-doc-consistency.ps1` and `scripts/check-adr-status.ps1`.
- `scripts/queue-runner/triage.ps1` `$rustDocs` and `Get-TriageGatePlan`.
- `docs/adr/*.md` header `- **Implementation:**` lines.
- `docs/developer/queue-lanes.md` Rust-surface description.
- `docs/tracking/items/2026-12/W43.md` closure.
- This spec.

Out of scope:

- `sdk/`, `proto/`, `samples/`, `test-data/`, baselines, `.claude/**`,
  `docs/audits/ci/agreed-findings.md`, and `docs/tracking/items/` edits outside W43's
  closure (architect-owned).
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
- Expected: Script self-tests split into two parallel jobs, each running its
  self-tests in a throttled parallel wave through the shared runner.
- Needed: Split queue-runner self-tests and script self-tests into two jobs and
  run their independent commands through `scripts/run-script-selftests.ps1`.

### W43 — Doc-consistency assertions live in the Rust tier; ADR status untraced

- Evidence: Rust unit/integration tests read `docs/developer/sidecar-guide.md`,
  `docs/developer/grpc-deployment.md`, `docs/adr/*`, `AGENTS.md`,
  `CONTRIBUTING.md`, `docs/archive/deferred.md`, `docs/archive/deferred/open.md`,
  `docs/archive/deferred/archive/2026-12.md`, `docs/archive/agent-changes/gitattributes-agent-dir-normalize.md`,
  `docs/audits/design-patterns/agreed-findings.md`, and
  `docs/adr/0016-performance-benchmarking.md` as test data.
- Observed: CI must classify those docs as Rust-surface (`rust_read_docs`), so
  a doc-only edit runs the full Rust tier; ADR implementation status is not
  traced to code.
- Expected: doc-consistency checks run in the docs checks, not the Rust tier;
  the real docs stay the single source of truth; `rust_read_docs`,
  `Get-RustSurfaceDocs`, and `$rustDocs` are empty; ADR implementation status
  is traceable and validated.

## Expected behavior (settled contract)

### CI1 — docs-only classification parity (empty Rust-read list)

- In `.github/workflows/ci.yml` `changes` job `Classify changed paths` step,
  `rust_read_docs=()` is an empty bash array (kept, empty).
- The `docs_only` while loop no longer special-cases `docs/archive/deferred/archive/*`
  or any `rust_read_docs` entries: the `rust_read_docs` loop remains (over the
  empty array) and the `docs/archive/deferred/archive/*` case is removed.
- In `scripts/gate.ps1`, `Get-RustSurfaceDocs` returns `@()`.
  `Test-RustSurfaceDoc` checks only `@(Get-RustSurfaceDocs) -contains
  $Normalized` (no `docs/archive/deferred/archive/*` wildcard).
- In `scripts/queue-runner/triage.ps1`, `Get-TriageGatePlan` sets `$rustDocs =
  @()` and drops the `docs/archive/deferred/archive/*` condition in both the docs-only
  and scripts-only loops.
- `docs/developer/queue-lanes.md` line ~1184 drops "and Rust-read docs" from the
  Rust-surface path list.
- The gate self-test asserts `Get-RustSurfaceDocs` is present and has count 0,
  ci.yml `rust_read_docs` is empty, triage.ps1 `$rustDocs` is empty, and the
  ci.yml `changes` block has no `docs/archive/deferred/archive/*`; and that
  `docs/developer/queue-lanes.md`, `docs/archive/deferred/archive/2026-12.md`,
  `docs/audits/design-patterns/agreed-findings.md`, and
  `docs/adr/0016-performance-benchmarking.md` are `Test-DocsOnly` true and
  `Test-RustSurfaceDoc` false.

### CI2 — Unit tests keeps Build (debug) (wontfix)

- `unit_test` is named `Rust tests` (renamed from `Unit tests`; the job runs
  host unit tests, proto/server/setup/test-support tests, perf acceptance
  tests, the DLL parity test, the proto schema guard, and the TLS 307 test).
- `unit_test` keeps `needs: build_debug`, the `Download debug binaries` step
  (`flex-odbc-debug-binaries`), and the `Perf DLL transport parity` step
  (`FLEX_ODBC_DLL: ${{ github.workspace }}\artifacts\flex_odbc_test.dll`,
  `cargo test -p flex-odbc-perf --test mock_acceptance dll_transport_parity -- --ignored --test-threads=1`).
- CI028 update: the package test binaries (including `flex-odbc-perf`) run in
  `.\scripts\run-test-binaries.ps1 -Package 'flex-odbc','flex-odbc-proto','flex-odbc-server','flex-odbc-setup','flex-odbc-test-support','flex-odbc-perf','client-simulator'`
  instead of the six sequential `cargo test` steps (plus the separate
  `client-simulator` step); the workspace guard, DACL step,
  perf parity step, proto schema guard, elevated-runner assert, TLS 307 step,
  and CA cleanup stay.
- CI032 update: `client-simulator` moves from the excluded list to the tested
  list; `unit_test` stages `artifacts\flex-odbc-mock-sidecar.exe` to
  `target\debug\flex-odbc-mock-sidecar.exe` and `artifacts\flex_odbc_test.dll`
  to `target\test-dll\debug\flex_odbc.dll` before the DACL step, so the
  client-simulator tests load the staged binaries without a cargo rebuild.
- CI033 update: `Perf DLL transport parity`, `Proto schema compatibility
  guard`, and `TLS 307 tests` now run concurrently in one `pwsh` tail step
  after `Unit tests` and `Assert an elevated runner`, before `Remove any
  leftover test CA`; each child gets only its own process environment
  (`FLEX_ODBC_DLL`, `PROTO_COMPAT_BASE`, `FLEX_ODBC_REAL_TLS`), with every
  `$env:` assignment inside the child block that runs its command and none in
  the parent shell.
- Rationale (note 2027-01-01: the cache key now hashes `Cargo.lock`, every
  `Cargo.toml`, and `rust-toolchain.toml`; note 2027-01-02 CI032: the debug
  key is `cargo-debug-<lock/manifest/toolchain hash>-<source hash>` over
  explicit source roots): `build_debug` is the only saver of the debug target
  cache; a `needs: changes` job can start before
  that cache is saved and rebuild from scratch. The wait buys the warm cache
  and the debug artifact, not only the 9 s parity step.

### CI3 — Perf benchmark tests stay in Unit tests (wontfix)

- No `perf_tests` job. `unit_test` runs the `flex-odbc-perf` test binaries
  through the shared `scripts/run-test-binaries.ps1` runner (previously the
  `Perf benchmark tests` step, `cargo test -p flex-odbc-perf -- --test-threads=1`).
- Rationale: the existing `perf` job (`Performance benchmark`) is the
  measurement job; a separate `perf_tests` job with `needs: changes` would miss
  the debug target cache saved by `build_debug`.

### CI4 — Local gate runs the fixture-freeze check

- Add a `fixture-freeze` entry to `Get-DocsCheckPlan` in `scripts/gate.ps1`
  invoking `scripts/check-fixture-freeze.ps1` with args `@('-PrBase', $MergeBase)`
  and a failure message.
- The gate self-test `docs-check-plan-count` is 10 (see W43), the expected
  names include `fixture-freeze`, and `Get-DocsCheckPlan -MergeBase 'abc'`
  includes `fixture-freeze` with `-PrBase abc`.

### CI5 — Every job sets timeout-minutes

- Add `timeout-minutes: 1` to `changes`.
- Add `timeout-minutes: 5` to `samples_rust`, `samples_csharp`, `samples_java`.
- Every job in ci.yml must set `timeout-minutes` (including the new
  `queue_runner_selftest` job, `timeout-minutes: 10`).

### CI11 — Script self-tests split into two parallel jobs

- Split `scripts_selftest` into two jobs:
  - `queue_runner_selftest` (name `Queue runner self-tests`) runs
    `scripts/run-script-selftests.ps1 -QueueRunnerOnly`: the runner discovers
    the queue-runner `-SelfTest*` switches, checks all ten required switches,
    and runs each switch as its own process.
  - `scripts_selftest` (name `Script self-tests`, kept — it is a required
    check) installs PSScriptAnalyzer and runs
    `scripts/run-script-selftests.ps1 -ScriptsOnly`: 31 commands (29 PowerShell
    commands — 28 script self-tests plus the runner's own `-SelfTest` — and 2
    python self-tests) plus PSScriptAnalyzer concurrently in the same throttle-3
    wave.
- Both `needs: changes`, both use
  `if: ${{ !cancelled() && (needs.changes.outputs.scripts == 'true' || needs.changes.result != 'success') }}`,
  `runs-on: windows-latest`, `timeout-minutes: 10` (or 20 for `scripts_selftest`,
  existing), checkout.
- The runner is the single source of truth for the commands and required
  queue-runner switches (`-Plan` JSON); `gate.ps1` `Get-ScriptSelfTestPlan`
  derives its plan from it (31 commands, see W43). `gate.ps1 -SelfTest`
  compares the runner plan directly against the hardcoded expected switch
  list and command list, requiring exact counts and no missing or extra
  entries.

### W43 — Doc-consistency and ADR status scripts

#### `scripts/check-doc-consistency.ps1`

Conventions: `param([string]$RepoRoot = (Split-Path -Parent $PSScriptRoot),
[switch]$SelfTest)`. Findings print `path:line: message`; exit 1 on any
finding; exit 0 with a one-line summary when clean. `-SelfTest` runs hermetic
temp-directory cases.

Moved assertions (Rust location -> new check script assertion):

| Rust location | `check-doc-consistency.ps1` assertion |
|---|---|
| `sdk/src/odbc/sql_normalize/mod.rs` `sidecar_guide_5b_dialect_neutral_normalizer_documented` | `docs/developer/sidecar-guide.md` contains all 24 needles: `dialect-neutral`, `` | `tsql` ``, `` | `postgres` ``, `` | `ansi` ``, `` `{d ``, `` `{t ``, `` `{ts ``, `` `{interval ``, `` `{oj ``, `` `{fn ``, `UCASE`, `CONVERT`, `SQL_INTEGER`, `` `{call ``, `` `{escape ``, `` `{guid ``, `` `TOP` ``, `` `COUNT_BIG` ``, `` `[identifier]` ``, `SQLNumParams`, `select [?] from t`, `MAX_ESCAPE_DEPTH`, `supports_raw_sql`, `raw`. |
| `crates/flex-odbc-server/tests/server_sdk_router.rs` `check_docs` / `check_deferred` | sidecar-guide §12 (`# 12.`/`## 12.` to `# 13.`/`## 13.`) contains `Router`, `RouterBuilder`, `Capabilities`, `Shared`, `RouterSessionFactory`, `RouterError`, `EnvironmentBackend`, `ConnectionBackend`, `StatementBackend`, `CatalogBackend`, `AttributeBackend`, `InfoBackend`, `SetPosBackend`, `AuthRefreshBackend`, `EnumerationBackend`, `AuthConfigBackend`, `TypeInfoBackend`, `EndTranBackend`, `SessionHandler`, `SessionFactory`; `docs/developer/grpc-deployment.md` `## Server side` section contains `Router`, `RouterBuilder`, `Capabilities`, `Shared`, `RouterSessionFactory`, `EnvironmentBackend`, `ConnectionBackend`, `StatementBackend`, `SessionHandler`, `SessionFactory`; `docs/adr/0023-server-sdk-router.md` first 12 lines contain `- **Status:** Proposed`; `docs/archive/deferred/open.md` has no `DEF-2026-12-18-server-sdk-router-adr`; `docs/archive/deferred/archive/2026-12.md` entry heading contains `resolved (` and does not end with `open`, and the entry has `Resolved:`; `docs/archive/deferred.md` has a line containing `2026-12` and `docs/archive/deferred/archive/2026-12.md`. |
| `test-harness/tests/crate_surface.rs` `repo_hygiene_docs_and_gitattributes` | `AGENTS.md` contains `CLAUDE.md` and has at most 20 lines; `CONTRIBUTING.md` lower-case contains `pwsh`, `gate.ps1`, `worktree`, and `.worktrees`, and does not contain `cargo test --workspace`. The `.gitattributes` assertions stay in Rust. |
| `test-harness/tests/ffi_statement_split.rs` `adr_0003_allows_sub_domain_ffi_modules` | ADR 0003 §4 normalized words contain `sub domain` or `subdomain`, `module`, an allows word (`allowed`/`permitted`/`may be`/`can be`), and negate `module per function`/`per function module` (same 80-character before/after negation logic). |
| `test-harness/tests/gitattributes_normalize.rs` | `docs/archive/agent-changes/gitattributes-agent-dir-normalize.md` contains `git add --renormalize .claude`, `git checkout -- .claude`, `.claude/`, and `18`; `docs/archive/deferred/open.md` has no `DEF-2026-12-18-gitattributes-normalize`; `docs/archive/deferred/archive/2026-12.md` entry heading contains `resolved` and the entry contains `docs/archive/agent-changes/gitattributes-agent-dir-normalize.md`. |
| `test-harness/tests/module_boundaries.rs` | `CLAUDE.md` and `docs/adr/0005-dsn-setup-dialog.md` contain `sdk/src/platform.rs`. |
| `test-harness/tests/server_operation_enum.rs` `adr_0007_section_4a_records_the_operation_enum` | ADR 0007 `### 4a.` section contains identifier `Operation`, lower-case contains `generated` and `exhaustive`, does not contain `operation name (the frozen`, contains `C#` and `Java`, and contains `Amendment`; `docs/adr/grill-notes/0007-grpc-transport-grill-notes.md` must not exist. |
| `test-harness/tests/dp9_connect_odbc_error.rs` `dp9_status_updated` and `test-harness/tests/stmt_fetch_domain.rs` `dp8_status_updated` | `docs/audits/design-patterns/agreed-findings.md` `### DP8` / `### DP9` section has `- **Status.**` lines, none starts with `open`, each contains `fixed`; the `### Grok-only findings` table has a row with cell `DP8` / `DP9` whose last cell does not start with `open`. |
| `tools/perf/tests/release_baselines.rs` `adr_0016_names_dll_and_local_separately` | ADR 0016 collapsed whitespace with backticks removed contains `The gate runs --local and --target mock --dll <path> separately.`; the text has no `--dll --local` and no `--local --dll`. |

Structural guard in `check-doc-consistency.ps1`: scan `.rs` files under
`sdk/`, `crates/`, `test-harness/`, `tools/`, `samples/` for doc-read patterns
`join("docs/`, `join("../docs/`, `join("docs")`, `join("AGENTS.md"`,
`join("CONTRIBUTING.md"`, `join("CLAUDE.md"` and report a finding for each
remaining match. The moved assertions above are deleted from the Rust tests
in the same change.

#### `scripts/check-adr-status.ps1`

Same conventions (`-RepoRoot`, `-SelfTest`, `path:line: message`, exit 1 on
findings, one-line summary exit 0).

`- **Implementation:**` header format and rules:

- Scope: every `docs/adr/NNNN-*.md` excluding `*-grill-notes.md` has header
  (before the first `##`) lines `- **Status:**` and `- **Implementation:**`.
- Status starts with `Proposed`, `Accepted`, or `Superseded` (case-insensitive).
- Implementation starts with `implemented`, `partial`, `not implemented`,
  `no code`, or `superseded`.
- `implemented` / `partial` must name at least one backticked repo-relative
  path that exists.
- `not implemented` / `no code` must have a non-empty reason.
- `superseded` must name an existing `ADR NNNN`.
- `Superseded` status requires `superseded` or `partial` implementation.
- `superseded` implementation requires `Superseded` status.
- `Proposed` + `implemented` prints a warning (not a failure).
- The coder adds the `Implementation:` line to all ADRs; ADR 0013 gets a code
  reference, e.g. `` `sdk/src/secret.rs` ``, `` `sdk/src/redact.rs` ``,
  `` `sdk/src/oauth/protected_store.rs` ``.

#### Wiring and lists

- `.github/workflows/ci.yml`: `changes` `rust_read_docs=()`, no
  `docs/archive/deferred/archive/*` case; `docs_checks` has two new steps invoking
  `.\scripts\check-doc-consistency.ps1` and `.\scripts\check-adr-status.ps1`;
  `scripts_selftest` adds `@('.\scripts\check-doc-consistency.ps1', 'SelfTest')`
  and `@('.\scripts\check-adr-status.ps1', 'SelfTest')`.
- `scripts/gate.ps1`: `Get-RustSurfaceDocs` returns `@()`;
  `Test-RustSurfaceDoc` drops the archive wildcard; `Get-DocsCheckPlan` gains
  entries `doc-consistency` (`scripts/check-doc-consistency.ps1`, no args,
  failure message) and `adr-status` (`scripts/check-adr-status.ps1`, no args,
  failure message), count 10; `Get-ScriptSelfTestPlan` gains both `-SelfTest`
  commands, count 30.
- `scripts/queue-runner/triage.ps1`: `$rustDocs = @()` and no archive wildcard
  in `Get-TriageGatePlan`.
- `docs/developer/queue-lanes.md` line ~1184 drops "and Rust-read docs".
- W43 closure in the same PR: `docs/tracking/items/2026-12/W43.md` state
  `resolved`, status_text `resolved (2026-12-31, task W43)`, a
  `- Resolved (2026-12-31, task W43): ...` bullet, then run
  `.\scripts\update-tracking.ps1` with no `- PR:` line.

## Tests

All tests are red self-test cases in `scripts/gate.ps1` `Invoke-GateSelfTests`.
The self-test defines local helpers to extract ci.yml job blocks and arrays,
parses `scripts/queue-runner/triage.ps1` `$rustDocs`, inspects
`Get-DocsCheckPlan` invocations, and scans `.rs` files for doc-read patterns;
no implementation function is edited by the tester. Hermetic: reads repository
files only.

CI1-CI11 cases (existing, updated where needed):

- `ci-docs-only-rust-read-docs-parity`: `Get-RustSurfaceDocs` (guarded with
  `Get-Command` so the red run fails cleanly) is present with count 0; ci.yml
  `changes` job `rust_read_docs` array is empty; triage.ps1 `$rustDocs` is
  empty; ci.yml `changes` job has no `docs/archive/deferred/archive/*`.
- `ci-docs-only-rust-read-doc-classification`: `docs/developer/queue-lanes.md`,
  `docs/archive/deferred/archive/2026-12.md`,
  `docs/audits/design-patterns/agreed-findings.md`, and
  `docs/adr/0016-performance-benchmarking.md` are `Test-DocsOnly` true and
  `Test-RustSurfaceDoc` false.
- `ci-unit-tests-keep-build-debug`: `unit_test` block has `name: Rust tests`,
  `needs: build_debug`,
  `Download debug binaries`/`flex-odbc-debug-binaries`, the shared runner
  command over the six tested packages, no sequential package `cargo test`
  commands, `Perf DLL transport parity`/`FLEX_ODBC_DLL`/
  `artifacts\flex_odbc_test.dll`/the `dll_transport_parity` command, and the
  kept workspace guard, DACL, schema guard, elevated-runner assert, and CA
  cleanup steps; no `perf_tests` job exists. CI033: the three tail commands
  share one `pwsh` step (asserted by `ci-unit-tests-tail-overlap`) and the
  check accepts the `KEY = value` child-process env form.
- `ci-jobs-timeout-minutes`: every job block under `jobs:` has
  `timeout-minutes: <int>`; `changes` is 1; `samples_rust`/`samples_csharp`/
  `samples_java` are 5; `queue_runner_selftest` is 10.
- `ci-selftest-jobs-split`: `scripts_selftest` has no
  `queue-runner.ps1`/`-SelfTestCheckWait`, keeps `Run script self-tests`/the
  PSScriptAnalyzer install step, invokes `.\scripts\run-script-selftests.ps1
  -ScriptsOnly`, and keeps `name: Script self-tests`, `needs: changes`, the
  `scripts == 'true'`/`result != 'success'` `if`, and
  `timeout-minutes: 20`; `queue_runner_selftest` invokes the runner with
  `-QueueRunnerOnly`, requires at least ten runner switches, and keeps
  `needs: changes`, the `if`, and `timeout-minutes`.
- `gate-docs-check-fixture-freeze`: `Get-DocsCheckPlan -MergeBase 'abc'`
  includes `fixture-freeze` invoking `scripts/check-fixture-freeze.ps1` with
  `-PrBase abc` and a failure message; `docs-check-plan-count` is 10 and the
  names list includes `fixture-freeze`.
- Updated docs-only/reuse/scripts-only/rust-surface cases now expect the
  formerly Rust-read docs (`docs/archive/deferred/open.md`,
  `docs/archive/deferred/archive/2026-12.md`,
  `docs/archive/agent-changes/gitattributes-agent-dir-normalize.md`, `AGENTS.md`,
  `CONTRIBUTING.md`, `docs/developer/sidecar-guide.md`) to be docs-only and
  not Rust-surface.
- Fixture revision: `scripts/queue-runner/selftest.ps1` `triage-gate-scope`
  was updated so the formerly Rust-read docs are docs-only/scripts-only in
  `Get-TriageGatePlan` (`scripts/gate.ps1` + `docs/archive/deferred/open.md` is
  `scripts`; `docs/archive/deferred/open.md`,
  `docs/archive/agent-changes/gitattributes-agent-dir-normalize.md`, `AGENTS.md`, and
  `CONTRIBUTING.md` are each `docs`).

W43 cases (new/updated):

- `gate-docs-check-doc-consistency`: `Get-DocsCheckPlan -MergeBase 'abc'`
  includes `doc-consistency` invoking `scripts/check-doc-consistency.ps1` with
  a failure message.
- `gate-docs-check-adr-status`: `Get-DocsCheckPlan -MergeBase 'abc'` includes
  `adr-status` invoking `scripts/check-adr-status.ps1` with a failure message.
- `docs-check-plan-count`: 10; `docs-check-plan-doc-consistency` and
  `docs-check-plan-adr-status` names present.
- `script-plan-command-count`: 31; `script-plan-commands` expects
  `scripts/check-doc-consistency.ps1 -SelfTest`,
  `scripts/check-adr-status.ps1 -SelfTest`, and
  `scripts/run-script-selftests.ps1 -SelfTest`; `script-plan-runner-parity`
  compares the runner's `-Plan` output directly against the hardcoded expected
  switch and command lists (exact counts, no missing or extra entries).
- `ci-docs-checks-run-doc-consistency`: ci.yml `docs_checks` block contains
  `.\scripts\check-doc-consistency.ps1`.
- `ci-docs-checks-run-adr-status`: ci.yml `docs_checks` block contains
  `.\scripts\check-adr-status.ps1`.
- `ci-selftest-runs-doc-consistency`: ci.yml `scripts_selftest` invokes the
  runner, whose plan contains `scripts/check-doc-consistency.ps1 -SelfTest`.
- `ci-selftest-runs-adr-status`: ci.yml `scripts_selftest` invokes the
  runner, whose plan contains `scripts/check-adr-status.ps1 -SelfTest`.
- `doc-consistency-scripts-exist`: `scripts/check-doc-consistency.ps1` and
  `scripts/check-adr-status.ps1` exist.
- `doc-consistency-no-rust-doc-reads`: no `.rs` file under `sdk/`, `crates/`,
  `test-harness/`, `tools/`, `samples/` matches the doc-read patterns.

Red before implementation: `Get-RustSurfaceDocs`, ci.yml `rust_read_docs`, and
triage.ps1 `$rustDocs` have 12 entries; ci.yml handles
`docs/archive/deferred/archive/*`; `Test-RustSurfaceDoc` treats the archive wildcard as
Rust-surface; both new scripts are absent; `Get-DocsCheckPlan` has 9 entries
and no `doc-consistency`/`adr-status`; `Get-ScriptSelfTestPlan` has 28 commands
(31 after CI031 adds the shared runner and `-SelfTestSplit`); ci.yml lacks both
docs-check steps and both self-test commands; the Rust tests
still contain the doc-read patterns. `ci-unit-tests-keep-build-debug` is green
before and after: it guards the reverted CI2/CI3 state.

## Replay plan

This is a workflow/scripts task; no ODBC scenario replay, no SQL Server
capture, no baseline fixture, and no `PENDING_REPLAY` entries. Each
requirement maps to gate self-tests:

| Requirement / task | Test ID | Command |
|---|---|---|
| CI1 — empty `Get-RustSurfaceDocs`/`rust_read_docs`/`$rustDocs` parity; no archive wildcard | `ci-docs-only-rust-read-docs-parity` | `.\scripts\gate.ps1 -SelfTest` |
| CI1 — doc-consistency inputs not Rust-surface and docs-only | `ci-docs-only-rust-read-doc-classification` | `.\scripts\gate.ps1 -SelfTest` |
| CI2/CI3 — `unit_test` keeps `needs: build_debug`, the debug artifact download, the perf benchmark tests, and the parity step; no `perf_tests` job | `ci-unit-tests-keep-build-debug` | `.\scripts\gate.ps1 -SelfTest` |
| CI4 — `Get-DocsCheckPlan` includes `fixture-freeze` with `-PrBase $MergeBase` | `gate-docs-check-fixture-freeze` | `.\scripts\gate.ps1 -SelfTest` |
| CI5 — every job sets `timeout-minutes`; `changes` 1; sample jobs 5; `queue_runner_selftest` 10 | `ci-jobs-timeout-minutes` | `.\scripts\gate.ps1 -SelfTest` |
| CI11 — queue-runner self-tests split into `queue_runner_selftest`; `scripts_selftest` runs the shared runner with script/python/PSScriptAnalyzer | `ci-selftest-jobs-split`, `ci-selftest-runs-test-runner` | `.\scripts\gate.ps1 -SelfTest` |
| CI4/W43 — docs check plan has 10 entries including `doc-consistency` and `adr-status` with failure messages | `docs-check-plan-count`, `docs-check-plan-doc-consistency`, `docs-check-plan-adr-status`, `gate-docs-check-doc-consistency`, `gate-docs-check-adr-status` | `.\scripts\gate.ps1 -SelfTest` |
| W43/CI031 — script self-test plan has 31 commands including both new `-SelfTest` scripts and the runner; runner plan matches the hardcoded expected switch and command lists | `script-plan-command-count`, `script-plan-commands`, `script-plan-runner-parity`, `script-plan-queue-switches` | `.\scripts\gate.ps1 -SelfTest` |
| W43 — ci.yml `docs_checks` runs both new scripts | `ci-docs-checks-run-doc-consistency`, `ci-docs-checks-run-adr-status` | `.\scripts\gate.ps1 -SelfTest` |
| W43/CI031 — ci.yml `scripts_selftest` invokes the runner whose plan runs both new `-SelfTest` commands | `ci-selftest-runs-doc-consistency`, `ci-selftest-runs-adr-status` | `.\scripts\gate.ps1 -SelfTest` |
| W43 — both new scripts exist | `doc-consistency-scripts-exist` | `.\scripts\gate.ps1 -SelfTest` |
| W43 — no Rust test reads docs directly | `doc-consistency-no-rust-doc-reads` | `.\scripts\gate.ps1 -SelfTest` |
| W43 — moved assertions pass under the new scripts | `.\scripts\check-doc-consistency.ps1`, `.\scripts\check-adr-status.ps1` | each script exits 0 clean |
| W43 — W43 tracking item closed | `check-tracking.ps1` | `.\scripts\check-tracking.ps1 -SkipQueue -BaselineRef main` |

## Verification commands

- `.\scripts\gate.ps1 -SelfTest` — the new/updated test IDs pass after
  implementation; red before (except `ci-unit-tests-keep-build-debug`, which
  guards the reverted CI2/CI3 state). All unrelated self-test IDs stay green.
- `.\scripts\check-doc-consistency.ps1` and
  `.\scripts\check-doc-consistency.ps1 -SelfTest` — clean check and hermetic
  self-test; exit 0.
- `.\scripts\check-adr-status.ps1` and `.\scripts\check-adr-status.ps1 -SelfTest`
  — every ADR has valid Status/Implementation; clean check and hermetic
  self-test; exit 0.
- `.\scripts\gate.ps1` — full local gate, including the two new docs checks
  and script self-tests; a docs/scripts diff skips the Rust tiers.
- `.\scripts\check-fixture-freeze.ps1 -PrBase main` — the check itself exits 0
  on the task branch when no frozen path is edited (this spec is the fixture
  commit and carries `Fixture-Revision:` in a later implementation commit).

## Conflicts / pending

- CI11's `Get-ScriptSelfTestPlan` comment update and W43's `Get-DocsCheckPlan`
  / `Get-RustSurfaceDocs` / `Test-RustSurfaceDoc` / `Get-ScriptSelfTestPlan`
  changes are in implementation functions and are left to the coder; the
  self-test command count is 30 and the docs check count is 10.
- W43's `docs/tracking/items/2026-12/W43.md` closure is coder-owned in the
  same PR (the tester does not edit tracking items), with
  `.\scripts\update-tracking.ps1` run and no `- PR:` line.
- `docs/audits/ci/agreed-findings.md`, `docs/tracking/items/`, ADRs, and `.claude/`
  are architect/coder-owned; the tester does not edit them.
- No capture contradicts the ODBC reference because no ODBC reference,
  capture, or baseline applies to this task.
