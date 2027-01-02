# CI audit — agreed findings

Cumulative ledger of CI-audit findings (`CI` IDs). The audit covers
`.github/workflows/` against the local gate and test scripts, branch-protection
required checks, path classification, job timeouts, redundant steps across
jobs, and wall-time bottlenecks read from GitHub Actions run history.

The audit is read-only for source, tests, specs, baselines, configuration, and
queue state. Each accepted finding maps to one reviewable PR through the normal
roles. This run was operator-driven; no cartographer/evaluator agent pair is
registered yet.

## Run header

- Date: 2026-12-31.
- Base commit: `26caa8c6` (`origin/main`).
- Inputs: `.github/workflows/*.yml`, `scripts/gate.ps1`, `scripts/test.ps1`,
  `scripts/check-audit-deliverable.ps1`, branch-protection required contexts,
  and `gh run view --json jobs` for nine recent `ci.yml` runs (2026-12-31).
- Counts: **0 carried open, 0 closed this run, 11 new, 0 disputed.**
- New this run: **CI001**–**CI003** (high: docs-only classification drift, Unit
  tests critical-path dependency, perf tests inside the critical job),
  **CI004**–**CI005** (medium: fixture-freeze missing from gate, missing job
  timeouts), **CI006**–**CI011** (low: duplicated blocks, redundant rebuilds,
  uncached tool install, near-critical script self-tests).
- Prior ledger: none; this is the first CI-audit run.

## Accepted

| ID | Sev | Category | Evidence | One line | Owning area |
|---|---|---|---|---|---|
| CI001 | high | CI-PARITY | code-path | `ci.yml` docs-only classification ignores Rust-read docs | `.github/workflows/ci.yml`, `scripts/gate.ps1` |
| CI002 | high | CI-CRITICAL | code-path | Unit tests waits on Build (debug) only for a 9 s parity step | `.github/workflows/ci.yml` |
| CI003 | high | CI-CRITICAL | code-path | `Perf benchmark tests` (204–236 s) runs inside the critical Unit tests job | `.github/workflows/ci.yml` |
| CI004 | medium | CI-PARITY | code-path | `gate.ps1` never runs `check-fixture-freeze.ps1` | `scripts/gate.ps1` |
| CI005 | medium | CI-TIMEOUT | code-path | Four jobs lack `timeout-minutes` | `.github/workflows/ci.yml` |
| CI006 | low | CI-DUP | code-path | Launch-directory DACL block duplicated in two jobs | `.github/workflows/ci.yml` |
| CI007 | low | CI-DUP | code-path | Cargo cache restore duplicated 7×; `Install Rust` 10× | `.github/workflows/ci.yml` |
| CI008 | low | CI-DUP | code-path | `samples_rust` rebuilds `rust-sidecar.exe` already in the debug artifact | `.github/workflows/ci.yml` |
| CI009 | low | CI-CACHE | code-path | `cargo-deny` installed from source every run, no cache | `.github/workflows/ci.yml` |
| CI010 | low | CI-DUP | code-path | `samples_csharp` builds `tools/sqlserver-baseline`, unreferenced by sample tests | `.github/workflows/ci.yml` |
| CI011 | low | CI-CRITICAL | code-path | Script self-tests (369 s) become near-critical after CI002/CI003 | `.github/workflows/ci.yml` |

### CI001 — high — `CI-PARITY` — `code-path` — fixed

- **Evidence.** `.github/workflows/ci.yml:66-92` treats every `docs/*` and
  `*.md` path as docs-only; `scripts/gate.ps1:98-117` (`Test-RustSurfaceDoc`)
  lists 12 Rust-read docs plus `docs/deferred/archive/*` that force the full
  gate. Rust tests read those files at runtime:
  `crates/flex-odbc-server/tests/server_sdk_router.rs:2881-3027` asserts on
  `docs/developer/sidecar-guide.md`, `docs/developer/grpc-deployment.md`,
  `docs/adr/0023-server-sdk-router.md`, `docs/deferred/open.md`,
  `docs/deferred/archive/2026-12.md`, and `docs/deferred.md`;
  `sdk/src/odbc/sql_normalize/mod.rs:923` reads
  `docs/developer/sidecar-guide.md`.
- **Claim vs proof.** The `changes` job claims a docs-only diff cannot affect
  the Rust tiers; the Rust tests read those docs.
- **Problem.** A PR touching only a Rust-read doc skips Build, Unit tests,
  Conformance, ABI, E2E, perf, and samples in CI while the local gate runs
  them.
- **Smallest proposed fix.** Mirror `Test-RustSurfaceDoc` in the `changes`
  job's `docs_only` loop (or extract the list to one shared file both read).
- **Scope.** One reviewable PR (`.github/workflows/ci.yml`, optionally
  `scripts/gate.ps1`).
- **Status.** fixed (2026-12-31, task CI001).

### CI002 — high — `CI-CRITICAL` — `code-path` — wontfix

- **Evidence.** `.github/workflows/ci.yml:580` (`needs: build_debug`),
  `:591-595` (downloads debug binaries), `:741-744` (`Perf DLL transport
  parity` uses `FLEX_ODBC_DLL` from the artifact). Run history: Build (debug)
  137–209 s; Unit tests starts 166–230 s after run start and is the last job to
  finish in every sampled run (437–605 s).
- **Claim vs proof.** Unit tests compiles from source and needs the debug
  artifact only for the 9 s parity step.
- **Problem.** The critical job waits ~3 min for an artifact it uses for one
  step.
- **Smallest proposed fix.** Drop `needs: build_debug` from Unit tests, remove
  the debug-binary download, and move `Perf DLL transport parity` to ABI tests
  (already stages `flex_odbc_test.dll`) or the perf job.
- **Scope.** One reviewable PR (`.github/workflows/ci.yml`).
- **Status.** wontfix (2026-12-31, task CI001; note 2027-01-01: cache key now
  hashes `Cargo.lock`, every `Cargo.toml`, and `rust-toolchain.toml`; note
  2027-01-02: the debug key is `cargo-debug-v2-<lock/manifest/toolchain
  hash>-<source hash>` over explicit source roots).
  `build_debug` is the only saver of the debug target cache
  (`cargo-debug-v2-<hash>`); a `needs:
  changes` job can start before that cache is saved and rebuild from scratch.
  The wait buys the warm cache and the debug artifact, not only the 9 s parity
  step. `unit_test` keeps `needs: build_debug`, the download, and the parity
  step.

### CI003 — high — `CI-CRITICAL` — `code-path` — wontfix

- **Evidence.** `.github/workflows/ci.yml:734-735` (`cargo test -p
  flex-odbc-perf -- --test-threads=1`). Step duration 204–236 s across four
  sampled runs; the rest of Unit tests is ~350 s.
- **Claim vs proof.** The perf crate tests are independent of the host lib
  tests and share only the debug target cache.
- **Problem.** The largest step in the critical job serializes behind the host
  tests.
- **Smallest proposed fix.** Run `cargo test -p flex-odbc-perf` in its own job
  (needs `changes`, not `build_debug`), or split it into a parallel job with
  the host tests.
- **Scope.** One reviewable PR (`.github/workflows/ci.yml`).
- **Status.** wontfix (2026-12-31, task CI001). The existing `perf` job
  (`Performance benchmark`) is the measurement job; a separate `perf_tests`
  job with `needs: changes` would miss the debug target cache saved by
  `build_debug`. `Perf benchmark tests` stays in `unit_test`.

### CI004 — medium — `CI-PARITY` — `code-path` — fixed

- **Evidence.** `scripts/gate.ps1:459,1003` run only
  `check-fixture-freeze.ps1 -SelfTest`; the check itself runs only in CI
  (`.github/workflows/ci.yml:851`, PR only) and the queue runner.
- **Claim vs proof.** The gate claims to be the pre-handoff check; a frozen-path
  edit passes the local gate and fails CI.
- **Problem.** Local gate and CI disagree on the fixture-freeze guard.
- **Smallest proposed fix.** Add `check-fixture-freeze.ps1 -PrBase` (or the
  branch-point equivalent) to the gate's docs checks.
- **Scope.** One reviewable PR (`scripts/gate.ps1`).
- **Status.** fixed (2026-12-31, task CI001).

### CI005 — medium — `CI-TIMEOUT` — `code-path` — fixed

- **Evidence.** `.github/workflows/ci.yml:44` (`changes`), `:1152`
  (`samples_rust`), `:1204` (`samples_csharp`), `:1242` (`samples_java`) have
  no `timeout-minutes`; the other 13 jobs set one.
- **Claim vs proof.** Every job is expected to bound its runtime; these four
  fall back to the 360-minute default.
- **Problem.** A hung sample job holds the run for up to 6 hours.
- **Smallest proposed fix.** Add `timeout-minutes` (10 for `changes`, 20–30 for
  the samples).
- **Scope.** One reviewable PR (`.github/workflows/ci.yml`).
- **Status.** fixed (2026-12-31, task CI001).

### CI006 — low — `CI-DUP` — `code-path` — fixed

- **Evidence.** `.github/workflows/ci.yml:625-672` (Unit tests) and
  `:1076-1144` (Conformance) contain the same launch-directory DACL
  restriction block (~50 lines each).
- **Claim vs proof.** Both jobs claim the same ADR 0042 launch-path invariant.
- **Problem.** Two copies drift independently.
- **Smallest proposed fix.** Extract to a composite action or a script under
  `scripts/`.
- **Scope.** One reviewable PR (`.github/workflows/ci.yml`, new action or
  script).
- **Status.** fixed (2026-12-31, task CI006).

### CI007 — low — `CI-DUP` — `code-path` — fixed

- **Evidence.** Cargo dependency cache restore duplicated at
  `.github/workflows/ci.yml:371-379, 599-607, 879-887, 938-946, 1048-1056,
  1170-1178, 1294-1302`; debug target cache restore in six jobs; `Install Rust`
  in ten jobs (`:223, 253, 365, 440, 594, 874, 933, 1043, 1165, 1288`).
- **Claim vs proof.** Each job repeats the same cache key and restore-keys.
- **Problem.** A key or path change must be edited in seven places.
- **Smallest proposed fix.** Extract `.github/actions/cargo-cache` and
  `.github/actions/install-rust` composite actions.
- **Scope.** One reviewable PR (`.github/workflows/ci.yml`, `.github/actions/`).
- **Status.** fixed (2026-12-31, task CI006).

### CI008 — low — `CI-DUP` — `code-path` — fixed

- **Evidence.** Build (debug) builds `flex-odbc-rust-sample`
  (`.github/workflows/ci.yml:307-308`) and stages `rust-sidecar.exe` into the
  debug artifact (`:334`); `samples_rust` downloads that artifact (`:1162`) and
  rebuilds the sample (`:1194`) to place it at `target\debug\rust-sidecar.exe`
  (`:1200`).
- **Claim vs proof.** The artifact already carries the binary.
- **Problem.** Redundant compile in the sample job.
- **Smallest proposed fix.** Copy `artifacts\rust-sidecar.exe` to
  `target\debug\rust-sidecar.exe` instead of rebuilding.
- **Scope.** One reviewable PR (`.github/workflows/ci.yml`).
- **Status.** fixed (2026-12-31, task CI006).

### CI009 — low — `CI-CACHE` — `code-path` — fixed

- **Evidence.** `.github/workflows/ci.yml:230-231` runs `cargo install
  cargo-deny --locked --version 0.22.3` with no cache; Dependency scan takes
  111–144 s.
- **Claim vs proof.** The version is pinned, so the binary is reproducible.
- **Problem.** Every run recompiles cargo-deny.
- **Smallest proposed fix.** Cache the installed binary keyed by version, or
  use a prebuilt release download.
- **Scope.** One reviewable PR (`.github/workflows/ci.yml`).
- **Status.** fixed (2026-12-31, task CI006).

### CI010 — low — `CI-DUP` — `code-path` — fixed

- **Evidence.** `.github/workflows/ci.yml:1227-1228` builds
  `tools/sqlserver-baseline/SqlServerBaseline.csproj` in `samples_csharp`; no
  file under `samples/csharp-sample` references the tool. Step duration 4 s.
- **Claim vs proof.** The step claims the sample needs the baseline tool.
- **Problem.** Dead build step in the sample job.
- **Smallest proposed fix.** Remove the step, or document why the compile check
  belongs there.
- **Scope.** One reviewable PR (`.github/workflows/ci.yml`).
- **Status.** fixed (2026-12-31, task CI006).

### CI011 — low — `CI-CRITICAL` — `code-path` — fixed

- **Evidence.** `.github/workflows/ci.yml:139-183` runs all script self-tests
  in one step (369 s) plus PSScriptAnalyzer (57 s); job total 401–551 s.
- **Claim vs proof.** The self-tests are independent scripts.
- **Problem.** After CI002 and CI003, Script self-tests (~456 s) is the second
  longest job and near the critical path.
- **Smallest proposed fix.** Split queue-runner self-tests and script
  self-tests into two jobs.
- **Scope.** One reviewable PR (`.github/workflows/ci.yml`).
- **Status.** fixed (2026-12-31, task CI001).
