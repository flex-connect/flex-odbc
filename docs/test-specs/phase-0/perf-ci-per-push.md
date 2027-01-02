# Per-push benchmark CI job: the non-required `perf` job in `ci.yml` (Phase 0)

This spec covers queued task `perf-ci-per-push`, the performance finding P4
fixture (`docs/audits/performance/agreed-findings.md`). It adds one job to
`.github/workflows/ci.yml` that runs the two ADR 0016 §5 per-push benchmark
modes and publishes their reports and logs as an artifact. The tooling it
drives (`tools/perf`, `scripts/perf.ps1`, the checked-in release baselines,
and the test-trust-roots DLL) already exists; the original Stage 1 task was the
CI wiring only, report-only. The Stage 2 revisions below record the
compare/enforce wiring that landed in #980/#984 and the identity-keys rule;
the job was promoted to a required check on 2026-12-31 (Stage 3 revision
below).

This is a **tooling/CI fixture**, not an ODBC function capture, on the
precedent of `docs/test-specs/phase-0/perf-mock-bench.md` and
`docs/test-specs/phase-0/perf-dm-nightly.md`. There is no ODBC reference URL,
no reference digest, no SQL Server scenario, no `ScenarioDefinition`, no
`REQUIRED_SCENARIOS` change, no `test-data/expected/` baseline, and no
`PENDING_REPLAY` work. The Stage 1 tester artifacts were this spec and the P4
resolved line in `docs/audits/performance/agreed-findings.md`; the Stage 2 revisions
touch this spec, the four perf specs, the ledger, the DEF entry, the two
workflows, `tools/perf`, and the release baselines as recorded there. Nothing
under `tools/sqlserver-baseline/`, `test-data/`, `sdk/`, `proto/`, `samples/`,
`test-harness/`, or `scripts/` changes, no harness test is added, and no
existing job or required check name changes.

**Revision (Stage 2, DEF-2026-12-24-perf-ci-stage2-compare-enforce).** The
`perf` job now compares both runs against the merge-base release baselines and
enforces them, still non-required (ADR 0016 §8 Stage 2):

- Checkout uses `fetch-depth: 0`; a new step `Resolve the merge-base baselines`
  fetches `origin/main`, computes `git merge-base HEAD origin/main`, and writes
  `target\perf\baseline-local-release.json` and
  `target\perf\baseline-mock-release.json` from that commit with `git show`
  (ADR 0016 §8: the gate compares against the merge-base baseline, never the
  PR's own update).
- The local step passes `-Compare target\perf\baseline-local-release.json
  -Enforce -RequireMatch`; the mock DLL step passes `-Compare
  target\perf\baseline-mock-release.json -Enforce -RequireMatch`. Exit 3 names
  a performance regression; exit 4 names a machine-tag mismatch and asks for a
  baseline refresh.
- The upload adds `target/perf/baseline-*.json`.
- `tools/perf/baselines/local-release.json` and `mock-release.json` are
  re-captured on the `windows-latest` runner by the `perf_release_capture`
  dispatch job in `.github/workflows/perf-benchmark.yml` (input
  `perf_release_capture: true`; the nightly DM job is skipped for that
  dispatch) and committed through a reviewed PR. The mock baseline is the DLL
  transport (`-Target mock -Dll target\test-dll\debug\flex_odbc.dll -Profile
  release`), matching the job.
- `commit` and `cpu` are ignored in every comparison
  (`ALWAYS_UNMATCHED_TAG_KEYS`), so the per-push HEAD and the hosted pool's
  mixed CPU models do not mismatch the baseline; `--local` stays absolute and
  matches `os_build`, `logical_cores`, `ram_bytes`, `rustc`, and the workload
  keys. The mock comparison stays normalized by `mock.calibrate.cpu`. The
  identity-keys revision below folds `dll_sha256` and `jar_sha256` into the
  same always-ignored set.
- The job stayed non-required at Stage 2; promoted to a required check
  2026-12-31 (Stage 3 revision below).

**Revision (Stage 2 follow-up, 2026-12-24).** The first enforced run on `main`
(run 51664359145) landed on a runner with `AMD64 Family 25 Model 1` while the
baseline was captured on `AMD64 Family 25 Model 17`, with identical OS build,
core count, RAM, and rustc; the local step exited 4 on the CPU model alone.
`cpu` is now ignored in every comparison, like `commit`
(`ALWAYS_UNMATCHED_TAG_KEYS = ["commit", "cpu"]`), so the hosted pool's mixed
CPU models do not mismatch the baseline; `--local` still matches `os_build`,
`logical_cores`, `ram_bytes`, `rustc`, and the workload keys, and the 200%
default tolerance absorbs the model difference. No workflow change.

**Revision (identity keys, owner decision 2026-12-24).** The machine-tag
identity keys (`commit`, `dll_sha256`, `jar_sha256`) are provenance only for
**both** absolute and normalized comparisons, like `cpu` (ADR 0016 §4, §8).
All four are ignored in every comparison (value, presence, and absence):
`ALWAYS_UNMATCHED_TAG_KEYS = ["commit", "cpu", "dll_sha256", "jar_sha256"]`,
and `NORMALIZED_UNMATCHED_TAG_KEYS` and the `normalized` matching parameter
are removed. The per-push `--local` run carries no artifact digests and the
mock run is normalized, so this is a general consistency rule for absolute
comparisons (a manual `--dll`/`--dm` run or a future absolute target); the
`--local` comparison still matches `os_build`, `logical_cores`, `ram_bytes`,
`rustc`, `cargo_profile`, and the workload keys. No workflow change. The job
stayed non-required at Stage 2; promoted to a required check 2026-12-31
(Stage 3 revision below). The fixture commit edits this
spec, the four perf specs, the ledger, and the DEF entry; the coder folds the
digests into `ALWAYS_UNMATCHED_TAG_KEYS` in `tools/perf/src/report.rs` and
updates the tests named in `perf-local.md`.

**Revision (single-phase retry, 2026-12-24).** An enforced run that reports a
regressed phase now re-runs only that phase (on a fresh connection) before
failing, so a transient spike on a shared runner does not fail the job: up to
3 retries per phase, a 1 s cooldown before each retry, and a 120 s total retry
budget; the calibrator is never re-run, so `comparison.scale` stays the
recorded run's. A phase still regressed after the retries exits 3 as before; a
real regression or a systematic CPU-model bias is not hidden. The report
carries `retry: { attempts, phases }` when a retry ran and stderr prints
`flex-odbc-perf: retried N phase(s) in M attempt(s): <names>`. No workflow
change; the job stays non-required.

**Revision (after Build, 2026-12-26; updated by CI speedup step 1,
2027-01-01).** The `perf` job now needs both build jobs and runs alongside
the other test jobs instead of in parallel with the builds:

- `needs: [build_debug, build_release]` replaces `needs: changes`; the `if`
  guard is dropped because both build jobs already skip docs-only diffs and
  the weekly `schedule`, and a skipped dependency skips `perf`. A failed build
  job now also skips `perf`.
- The job downloads the `flex-odbc-debug-binaries` artifact and passes
  `-Dll artifacts\flex_odbc_test.dll` to the mock run instead of building the
  test-trust-roots DLL itself; the artifact is the same
  `target\test-dll\debug\flex_odbc.dll` that `build_debug` builds and stages
  as `flex_odbc_test.dll`.
- `build_release` builds the release benchmark binary
  (`cargo build --release --locked -p flex-odbc-perf`) and uploads it as
  `flex-odbc-perf-release`; the `perf` job downloads it and sets
  `CARGO_BIN_EXE_flex-odbc-perf`, with no cargo-cache step.
- At this revision the job stayed non-required; Stage 3 below promoted it. No
  other job changes.

**Revision (Stage 3, 2026-12-31, owner decision).** `Performance benchmark` is
promoted to a required status check on `main` (owner decision 2026-12-31; only
the `perf` job was promoted). Evidence: 20+ consecutive green enforced `perf`
runs since Stage 2 landed (#992, 2026-12-24), all on `windows-latest`
(`os_build` 26100); the machine tag records `os_build`/`cpu`, not the runner
image, so the ≥2-runner-image condition was not separately verifiable. The
owner promoted without adding a runner-image tag key or requiring a
demonstrated regression catch (grill G15 resolved). No workflow change; no
other job's required status changes.

**Revision (CI speedup step 1, 2027-01-01).** The `perf` job reuses the
release benchmark binary as an artifact instead of restoring a release target
cache:

- Build (release) builds the tool with
  `cargo build --release --locked -p flex-odbc-perf`, stages
  `target\release\flex-odbc-perf.exe` into `artifacts-perf`, and uploads it as
  the `flex-odbc-perf-release` artifact; `build_release` keeps
  `save-target: 'true'` for its own release target cache, which the `perf` job
  no longer restores.
- The `perf` job drops its `Cache Cargo` step and keeps `Install Rust` (the
  tool calls `rustc -vV` for the machine tag's `rustc` key). It downloads
  `flex-odbc-perf-release` into `artifacts` and sets the job-level
  `CARGO_BIN_EXE_flex-odbc-perf` to
  `${{ github.workspace }}\artifacts\flex-odbc-perf.exe`. `scripts/perf.ps1`
  runs that binary directly and exits 1 naming the path when the variable is
  set to a missing file.
- Build (release) calls `build-sdk.ps1 -SkipSample` (Build (debug) already
  stages `rust-sidecar.exe`), and Build (debug) builds the harness, perf tool,
  and Rust sample in one cargo invocation.
- `gate.ps1 -SelfTest` asserts this contract with
  `ci-perf-uses-release-artifact`, `ci-build-release-skip-sample`, and
  `ci-build-debug-single-rust-build`.

## Scope

In scope:

- one new top-level job `perf` in `.github/workflows/ci.yml`, named
  `Performance benchmark`, with the settled guard, runner, timeout, steps, and
  artifact upload below;
- the P4 resolved status line in `docs/audits/performance/agreed-findings.md` (added
  in the fixture commit, not the implementation commit);
- the Stage 2 revisions above (compare/enforce against the merge-base release
  baselines, the runner-captured DLL-transport mock baseline, and the
  identity-keys rule), landed in #980/#984;
- the Stage 3 revision above (promotion of `perf` to a required check, owner
  decision 2026-12-31).

Out of scope:

- branch-protection changes beyond the Stage 3 promotion of `perf`, or
  CODEOWNERS changes; Stage 2 compare/enforce and Stage 3 promotion have
  landed and are recorded in the revisions above;
- renaming or changing any existing job, its guard, its steps, or its required
  status (the `perf` job itself is changed only as the Stage 2 revisions
  record);
- the nightly Driver Manager job in `.github/workflows/perf-benchmark.yml`
  except the `perf_release_capture` dispatch job added by Stage 2,
  `scripts/perf.ps1`, `tools/perf`, the release baselines, or the test-trust
  seam beyond the Stage 2 revisions;
- any new test code, baseline, deferred entry, or crate/dependency change in
  the Stage 1 fixture.

## Normative sources

- The architect's settled contract for this task (the job shape, guard, step
  order, exact wrapper commands, artifact paths, and the P4 resolved-line
  content reproduced below).
- `docs/adr/0016-performance-benchmarking.md` §4 (the four provenance keys
  `commit`, `cpu`, `dll_sha256`, `jar_sha256` are ignored in every comparison),
  §5 ("Per push: `--local` and `--target mock --dll`"; "The gate runs
  `--local` and `--target mock --dll <path>` separately"; the CI `perf` job
  was promoted to a required check by owner decision 2026-12-31),
  §8 Stage 1 ("`scripts/perf.ps1` lands report-only. The CI `perf` job is
  non-required and publishes the JSON report as an artifact."), §8 Stage 2
  (the merge-base `-Compare ... -Enforce -RequireMatch` wiring and the
  runner-captured release baselines), and §8 Stage 3 (promoted 2026-12-31).
- `docs/audits/performance/agreed-findings.md` P4 ("add a per-push job that runs the
  two required modes, builds the test-trust-roots DLL for `--target mock
  --dll`, and uploads the reports; keep it non-required until P1 is settled";
  acceptance is the job's green run, not a number; the Stage 2 line records
  compare/enforce). P1-P3 are settled.
- `.github/workflows/ci.yml`: the `changes` job outputs (`docs_only`,
  `scripts`), the build-job guards and conventions, the Rust/checkout/cache pins,
  the `test` and `abi_test` cache restore shape, and the existing job names.
- `.github/workflows/perf-benchmark.yml`: the nightly job's teed-log and
  `if: always()` upload pattern (the artifact name and paths differ) and the
  `perf_release_capture` dispatch job that captures the release baselines on
  `windows-latest`.
- `docs/test-specs/phase-0/perf-local.md`: the `-Profile` switch, the
  runner-captured release baselines, the report schema, the identity-key
  matching rule, and the `--local` workload and defaults.
- `docs/test-specs/phase-0/perf-mock.md`: the mock target, the `--dll`
  transport, the test-trust-roots seam, the 28 mock phases, the report fields,
  and the machine-tag `dll_sha256`/`cargo_profile`.
- `docs/test-specs/phase-0/perf-dm-nightly.md`: the `scripts/perf.ps1` switch
  matrix (`-Target`, `-Dll`, `-Out`), the machine tag, and the CI conventions
  this job follows (`-Profile` is in `perf-local.md`).
- `scripts/perf.ps1`: the `-Profile debug|release` switch and the
  `--target mock --dll <path>` invocation; `tools/perf/baselines/`:
  `local-release.json` and `mock-release.json`.

**The Microsoft ODBC reference is not decisive for this task.** No entrypoint,
return code, SQLSTATE, argument rule, or timed call changes: the job invokes
the existing benchmark and the timed calls are the happy paths already frozen
by `perf-local.md` and `perf-mock.md` (every timed call `SQL_SUCCESS`). The
reference decides nothing new here, so this spec carries no Reference digest
and the tester fetches no ODBC page. There is no SQL Server capture and no
capture question to escalate.

## Settled CI contract

### Job shape

One new top-level job in `.github/workflows/ci.yml`:

```yaml
  perf:
    name: Performance benchmark
    needs: [build_debug, build_release]
    runs-on: windows-latest
    timeout-minutes: 45
```

- Job key `perf`, display name `Performance benchmark` (no existing job or
  check uses either; the nightly job is `Performance benchmark (nightly)` in
  `perf-benchmark.yml`).
- `needs: [build_debug, build_release]` waits for both build jobs and inherits
  their guard: both run on `pull_request` and on `push` to `main`, skip a
  docs-only diff (`docs_only == 'true'`), and skip the weekly `schedule` run
  (`github.event_name == 'schedule'`); a skipped or failed build job skips
  `perf`. No `if` guard is needed.
- `runs-on: windows-latest`, `timeout-minutes: 45`.
- No new workflow trigger, permission, or concurrency is added; the job
  inherits the workflow's `permissions: contents: read`, concurrency group,
  and `CARGO_TERM_COLOR`/`CARGO_INCREMENTAL` env, and sets the job-level
  `CARGO_BIN_EXE_flex-odbc-perf` to the downloaded
  `artifacts\flex-odbc-perf.exe`.
- Placement among the existing jobs is free; no existing job's key, name, or
  guard changes. `build_release` builds `flex-odbc-perf` with
  `cargo build --release --locked -p flex-odbc-perf` and uploads it as the
  `flex-odbc-perf-release` artifact; the `perf` job downloads that artifact
  and runs the binary through `CARGO_BIN_EXE_flex-odbc-perf`, with no cargo
  cache or build step.

### Steps, in order

The exact pins are the ones the other jobs use in this tree:

| # | Step | Uses / run | Notes |
| --- | --- | --- | --- |
| 1 | Checkout | `actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1 # v7` with `fetch-depth: 0` | Stage 1 used a plain checkout; Stage 2 adds full history for the merge-base baseline step (`git rev-parse HEAD` still works). |
| 2 | Install Rust | `dtolnay/rust-toolchain@d915a31d3cb64096b97269d1c7dd6373c82e7d31 # v1` with `toolchain: 1.100.1` | Same pin and toolchain as the other jobs; no `components` (no rustfmt/clippy step). |
| 3 | Download binaries | `actions/download-artifact@9000827ccba6bdab643e8b6fd33ac0654aef8333 # v8` with `name: flex-odbc-debug-binaries`, `path: artifacts` | Provides `artifacts\flex_odbc_test.dll`, the `build_debug` job's `target\test-dll\debug\flex_odbc.dll` with the ADR 0008 decision 11 trust seam for the `--dll` transport. |
| 4 | Download the release perf benchmark tool | `actions/download-artifact@9000827ccba6bdab643e8b6fd33ac0654aef8333 # v8` with `name: flex-odbc-perf-release`, `path: artifacts` | Provides `artifacts\flex-odbc-perf.exe`, built by `build_release`, and the job-level `CARGO_BIN_EXE_flex-odbc-perf` points `scripts/perf.ps1` at it; the job has no cargo-cache step. |
| 5 | Resolve the merge-base baselines (Stage 2) | `shell: pwsh`; `git fetch --no-tags origin +refs/heads/main:refs/remotes/origin/main`; `git merge-base HEAD origin/main`; `git show "${base}:tools/perf/baselines/<name>"` into `target\perf\baseline-local-release.json` and `target\perf\baseline-mock-release.json` | Fails if the fetch, merge base, or either baseline file is missing; the gate compares against the merge-base baseline, never the PR's own update. |
| 6 | Benchmark the local workload | `shell: pwsh`; create `target\perf`; `& pwsh -NoProfile -File .\scripts\perf.ps1 -Profile release -Compare target\perf\baseline-local-release.json -Enforce -RequireMatch -Out target\perf\local.json 2>&1 \| Tee-Object -FilePath target\perf\local.log`; fail the step on a non-zero exit | Enforced against the merge-base local baseline; exit 3 names a regression, exit 4 a machine-tag mismatch. |
| 7 | Benchmark the mock target over the DLL transport | `shell: pwsh`; create `target\perf`; read `$scanRows` from the merge-base `target\perf\baseline-mock-release.json` (`scan_rows`); `& pwsh -NoProfile -File .\scripts\perf.ps1 -Target mock -Dll artifacts\flex_odbc_test.dll -Profile release -ScanRows $scanRows -Compare target\perf\baseline-mock-release.json -Enforce -RequireMatch -Out target\perf\mock-dll.json 2>&1 \| Tee-Object -FilePath target\perf\mock-dll.log`; fail the step on a non-zero exit | Separate invocation; enforced against the merge-base mock DLL baseline; the scan workload matches the baseline's `scan_rows` (1,000,000 against the pre-refresh baseline, 100,000 once the refreshed baseline is on main), so the machine tag's `scan_rows` key matches the baseline it is compared against. |
| 8 | Upload the performance reports | `if: always()`; `actions/upload-artifact@cf430e030ddbb5b0abf93d22962f4752f3646cd9 # v7`; `name: perf-reports`; `path` `target/perf/local.json`, `target/perf/mock-dll.json`, `target/perf/baseline-*.json`, `target/perf/*.log`; `if-no-files-found: warn` | Runs even when a benchmark step fails. |

Implementation notes the coder must preserve:

- The two benchmark steps run the two modes as **separate** wrapper
  invocations (`--local` and `--target mock --dll <path>`), matching ADR 0016
  §5's amended sentence. They do not combine the modes in one command.
- Each step sets `$ErrorActionPreference = "Stop"` (mirroring the nightly job),
  runs `pwsh -NoProfile -File .\scripts\perf.ps1`, redirects the child's
  stdout and stderr into `Tee-Object` so the wrapper/tool stderr summary is in
  the log and the job log, and checks `$LASTEXITCODE` after the pipeline; a
  non-zero exit throws a message naming the mode and the exit code (Stage 2
  names exit 3 as a performance regression and exit 4 as a machine-tag
  mismatch, asking to update the branch to the current `origin/main` baseline
  or refresh the baseline). A successful run writes nothing to stdout and its
  summary to stderr.
- Each benchmark step creates `target\perf` before teeing
  (`New-Item -ItemType Directory -Force -Path target\perf | Out-Null`), as the
  nightly job does; the tool also creates its `--out` parent, but `Tee-Object`
  opens the log path before the tool runs.
- The upload step's paths use forward slashes exactly as written; the artifact
  is named `perf-reports` (distinct from the nightly `perf-dm-reports`).

### Wrapper invocations, defaults, and report contents

- The local invocation is exactly
  `.\scripts\perf.ps1 -Profile release -Compare target\perf\baseline-local-release.json -Enforce -RequireMatch -Out target\perf\local.json`.
  With no `-Target`, it is `-Target local`, and the wrapper passes
  `--local --iterations 30 --warmup 5 --compare <baseline> --enforce
  --require-match --out <Out>` to the tool, built with
  `cargo run --locked --release -q -p flex-odbc-perf -- ...`. Defaults are the
  wrapper's canonical measurement defaults: 30 iterations, 5 warm-up, 1,000,000
  scan rows, 4 environments, LOB phases included.
- The mock invocation is exactly
  `.\scripts\perf.ps1 -Target mock -Dll artifacts\flex_odbc_test.dll -Profile release -ScanRows $scanRows -Compare target\perf\baseline-mock-release.json -Enforce -RequireMatch -Out target\perf\mock-dll.json`,
  where `$scanRows` is the merge-base baseline's `scan_rows` (1,000,000
  against the pre-refresh baseline, 100,000 once the refreshed baseline is on
  main). The script resolves the non-rooted `-Dll` path against the repository
  root, requires the file to exist, exports `FLEX_ODBC_DLL`, and passes
  `--target mock --dll <absolute path> --iterations 30 --warmup 5 --scan-rows
  <scanRows> --compare <baseline> --enforce --require-match --out <Out>` to the
  release tool. No `-Environments` is passed, so the tool default (4
  environments) applies; no `--skip-lob`, so the two LOB phases run.
- Both invocations pass `-Compare`, `-Enforce`, and `-RequireMatch` (Stage 2),
  so the wrapper passes `--compare`/`--enforce`/`--require-match`. The job is
  enforced against the merge-base release baselines (ADR 0016 §8 Stage 2) and
  was promoted to a required check 2026-12-31 (Stage 3).
- The release profile matches the checked-in baselines
  `tools/perf/baselines/local-release.json` and `mock-release.json`: both are
  runner-captured release-profile captures at 30 iterations and 5 warm-up
  (captured by the `perf_release_capture` dispatch job), and the mock baseline
  is the DLL transport (`transport: "dll"`, `machine_tag.dll_sha256` of the
  test DLL) matching the per-push mock report, with the 28-phase `mock::PHASES`
  order including the LOB phases. The identity keys (`commit`, `cpu`,
  `dll_sha256`, `jar_sha256`) are provenance only and are ignored in every
  comparison, so the runner's HEAD and CPU model and the test DLL digest do not
  mismatch the baseline.
- The uploaded reports are expected to contain:
  - `local.json`: `schema: 1`, `mode: "local"`, `cargo_profile: "release"`,
    `machine_tag.cargo_profile: "release"`, `iterations: 30`, `warmup: 5`,
    `scan_rows: 1000000`, `environments: 4`, `mock_mode: "none"`, all 26
    `local.*` phases in `local::PHASES` order, `samples == 30` for
    iteration-counted phases, and a `comparison` object with `matched: true`
    and the 26 compared phases; no top-level `target`/`transport`.
  - `mock-dll.json`: `schema: 1`, `mode: "mock"`, `target: "mock"`,
    `transport: "dll"`, `cargo_profile: "release"`,
    `machine_tag.target: "mock"`, `machine_tag.transport: "dll"`,
    `machine_tag.cargo_profile: "release"`, `machine_tag.dll_sha256` equal to
    the lowercase hex SHA-256 of `artifacts\flex_odbc_test.dll` (the `build_debug`
    job's `target\test-dll\debug\flex_odbc.dll`),
    `iterations: 30`, `warmup: 5`, `scan_rows` equal to the merge-base
    baseline's `scan_rows` (1,000,000 against the pre-refresh baseline,
    100,000 once the refreshed baseline is on main), `environments: 4`,
    `mock_mode: "ok"`, all 28 `mock.*` phases in `mock::PHASES` order including
    `mock.lob.getdata.page` and `mock.lob.getdata.call`; the scan phases use
    that `scan_rows` value and ignore `iterations` (`mock.scan.getdata.call`
    `scan_rows * 8` samples, `mock.scan.getdata.page100`
    `ceil(scan_rows / 100)`, `mock.scan.bindcol.call` `scan_rows`,
    `mock.scan.bindcol.page100` `ceil(scan_rows / 100)`),
    the 22 non-scan/non-LOB phases have `samples == 30`, and the two LOB
    phases have `[30, 2_400]`; a `comparison` object with `matched: true`,
    `calibrator: "mock.calibrate.cpu"`, and the 27 compared phases (the
    calibrator is not compared).
  - `baseline-local-release.json` and `baseline-mock-release.json`: the
    merge-base copies of the two checked-in baselines, uploaded alongside the
    reports.
  - `local.log` and `mock-dll.log`: the wrapper/tool stderr summary (stdout
    empty), written by `Tee-Object`.

### Enforced and required (Stage 3)

- The `perf` job was non-required at Stage 2 and was promoted to a required
  check on `main` by owner decision 2026-12-31 (`Performance benchmark`); no
  other job's required status changes and no CODEOWNERS change is part of this
  task. Stage 2 (#980) landed the merge-base `-Compare ... -Enforce
  -RequireMatch` wiring and the runner-captured DLL baseline.
- Evidence: 20+ consecutive green enforced `perf` runs since Stage 2 landed
  (#992, 2026-12-24), all on `windows-latest` (`os_build` 26100); the machine
  tag records `os_build`/`cpu`, not the runner image, so the ≥2-runner-image
  condition was not separately verifiable. The owner promoted without adding a
  runner-image tag key or requiring a demonstrated regression catch (grill G15
  resolved). The P4 resolved line and the DEF entry record this.

### One-PR scope

- The Stage 1 fixture commit (tester) contains this spec and the P4 resolved
  line in `docs/audits/performance/agreed-findings.md`; the implementation commit
  (coder) edits `.github/workflows/ci.yml` only.
- The Stage 2 and identity-keys revisions were implemented in #980/#984 (and
  the following implementation commit): the two workflows, the release
  baselines, `tools/perf`, and the tests named in `perf-local.md`. No harness
  or SQL Server test is added. Acceptance is the job's green enforced run on a
  pull request and the published `perf-reports` artifact; local verification
  is the checks in the Verification plan.

## Expected outcomes

| Scenario | Expected |
| --- | --- |
| Pull request with code changes | `perf` job `Performance benchmark` is scheduled after both build jobs, runs on `windows-latest`, and finishes green. |
| Push to `main` with code changes | `perf` job runs after both build jobs and finishes green. |
| Docs-only pull request or push (`changes.outputs.docs_only == 'true'`) | both build jobs are skipped, so `perf` is skipped. |
| Weekly `schedule` run (`17 4 * * 1`) | both build jobs are skipped, so `perf` is skipped; `dependency_scan` still runs. |
| Failed build job | `perf` is skipped. |
| Download binaries step | `artifacts\flex_odbc_test.dll` exists before either benchmark step. |
| Merge-base baseline step | `fetch-depth: 0`; the step fetches `origin/main`, computes `git merge-base HEAD origin/main`, and writes `target\perf\baseline-local-release.json` and `target\perf\baseline-mock-release.json` from that commit; a failed fetch, missing merge base, or missing baseline file fails the job. |
| Local benchmark step | `scripts/perf.ps1 -Profile release -Compare target\perf\baseline-local-release.json -Enforce -RequireMatch -Out target\perf\local.json` exits 0; `target\perf\local.json` and `target\perf\local.log` exist; the report's `comparison.matched` is true; a regressed phase is retried alone (up to 3 times, 1 s cooldown, 120 s budget) before exit 3. |
| Mock DLL benchmark step | `scripts/perf.ps1 -Target mock -Dll artifacts\flex_odbc_test.dll -Profile release -ScanRows $scanRows -Compare target\perf\baseline-mock-release.json -Enforce -RequireMatch -Out target\perf\mock-dll.json` (with `$scanRows` read from the merge-base baseline's `scan_rows`) exits 0; `target\perf\mock-dll.json` and `target\perf\mock-dll.log` exist; `comparison.matched` is true and `comparison.calibrator` is `mock.calibrate.cpu`; a regressed phase is retried alone (up to 3 times, 1 s cooldown, 120 s budget, calibrator never re-run) before exit 3. |
| Non-zero exit from either benchmark | Exit 3 (a performance regression) or 4 (a machine-tag mismatch) throws a message naming the mode and reason; any other non-zero exit names the mode and exit code; the job fails; the upload step still runs. |
| Upload step | Runs `if: always()`; uploads `perf-reports` with `local.json`, `mock-dll.json`, `baseline-*.json`, and the logs; a missing file warns (`if-no-files-found: warn`). |
| Compare/enforce check | Both benchmark commands carry `-Compare <merge-base baseline> -Enforce -RequireMatch`; both reports carry a `comparison` object; the identity keys (`commit`, `cpu`, `dll_sha256`, `jar_sha256`) are ignored in every comparison; a matched regression re-runs only the regressed phases (up to 3 retries, 1 s cooldown, 120 s budget, calibrator never re-run) and records `retry: { attempts, phases }` when a retry ran. |
| Required check (Stage 3) | `Performance benchmark` is a required status check on `main` (owner decision 2026-12-31); no other required check name changes. |
| Existing checks | `Build`, `Unit tests`, `ABI tests`, `Conformance tests`, `Docs checks`, `Dependency scan`, `Driver Manager tier`, and every other existing job keep their keys, names, and required status; no other branch-protection change. |
| Timed calls | Unchanged from `perf-local.md`/`perf-mock.md`: every timed call `SQL_SUCCESS`; the job adds no ODBC behavior. |

### Timed calls (unchanged)

The job adds no timed call and changes none. The calls the two modes time are
the happy paths frozen by `perf-local.md` and `perf-mock.md`; every timed call
is `SQL_SUCCESS` with no diagnostic, as in those specs:

| Call | Return | SQLSTATE | Match |
| --- | --- | --- | --- |
| `--local` timed phases (host-local workload, e.g. `SQLGetData`, `SQLBindCol`, `SQLFetch`, `SQLDescribeCol`, `SQLColAttribute`, `SQLGetInfo`, `SQLGetFunctions`, `SQLGetTypeInfo`, `SQLGetDiagRec`, `SQLGetDiagField`, descriptor get/set/copy) | `SQL_SUCCESS` | none | n/a (tooling; unchanged from `perf-local.md`) |
| `--target mock --dll` timed phases (e.g. `SQLAllocHandle`, `SQLSetEnvAttr`, `SQLDriverConnect("DSN=mock;", SQL_DRIVER_NOPROMPT)`, `SQLPrepare`, `SQLExecute`, `SQLExecDirect`/`SQLExecDirectW`, `SQLFetch`, `SQLGetData`, `SQLBindCol`, `SQLTables`, `SQLGetInfo`/`SQLGetInfoW`, `SQLDisconnect`, `SQLFreeHandle` through the DLL) | `SQL_SUCCESS` | none | n/a (tooling; unchanged from `perf-mock.md`) |

Any other return from the tool aborts the run with a stderr message and exit 1;
the wrapper propagates it and the benchmark step fails (the error path is not a
timed sample).

## Scenarios

- `ci_perf_job_runs_on_pr_and_main_push` — a code-changing pull request and a push to `main` both run the `perf` job named `Performance benchmark`.
- `ci_perf_job_skips_docs_only` — a docs-only diff (`changes.outputs.docs_only == 'true'`) skips both build jobs, so the `perf` job is skipped.
- `ci_perf_job_skips_schedule` — the weekly schedule run skips both build jobs, so the `perf` job is skipped while `dependency_scan` keeps its weekly guard.
- `ci_perf_job_uses_build_test_dll` — the job downloads the `flex-odbc-debug-binaries` artifact and uses `artifacts\flex_odbc_test.dll` (the `build_debug` job's test-trust-roots DLL) for the mock benchmark; it does not build the test DLL itself.
- `ci_perf_job_resolves_merge_base_baselines` — the job checks out full history, fetches `origin/main`, computes `git merge-base HEAD origin/main`, and writes `target\perf\baseline-local-release.json` and `target\perf\baseline-mock-release.json` from that commit; the merge-base baseline is never the PR's own update.
- `ci_perf_job_runs_local_release` — the job runs `.\scripts\perf.ps1 -Profile release -Compare target\perf\baseline-local-release.json -Enforce -RequireMatch -Out target\perf\local.json` and tees stdout/stderr to `target\perf\local.log`.
- `ci_perf_job_runs_mock_dll_release` — the job reads `$scanRows` from the merge-base `target\perf\baseline-mock-release.json` (`scan_rows`) and runs `.\scripts\perf.ps1 -Target mock -Dll artifacts\flex_odbc_test.dll -Profile release -ScanRows $scanRows -Compare target\perf\baseline-mock-release.json -Enforce -RequireMatch -Out target\perf\mock-dll.json` as a separate invocation and tees to `target\perf\mock-dll.log`.
- `ci_perf_job_fails_on_nonzero` — exit 3 (regression), exit 4 (machine-tag mismatch), or any other non-zero exit from either benchmark step fails that step with a named reason and the job; the upload step still runs.
- `ci_perf_job_uploads_reports` — the `if: always()` upload publishes both JSON reports, the merge-base baseline copies (`baseline-*.json`), and logs as the `perf-reports` artifact with `if-no-files-found: warn`.
- `ci_perf_job_enforced_nonrequired` — both benchmark commands pass `-Compare <merge-base baseline> -Enforce -RequireMatch`; the identity keys (`commit`, `cpu`, `dll_sha256`, `jar_sha256`) are ignored in every comparison; a matched regression re-runs only the regressed phases (up to 3 retries, 1 s cooldown, 120 s budget, calibrator never re-run) before exit 3; the job renames no existing job; it was non-required at Stage 2 and was promoted to a required check on 2026-12-31 (Stage 3, owner decision).

## Verification plan

This task adds no executable test. The fixture commit's local checks and the
implementation's local checks:

| Command | Expected |
| --- | --- |
| `.\scripts\check-agent-docs.ps1` | exit 0; the spec's paths and the unchanged job names agree with the tree. |
| `.\scripts\check-audit-deliverable.ps1 -Deliverable docs/audits/performance/agreed-findings.md -Prefix P -BaselineRef origin/main` | exit 0; every prior `P` finding ID is preserved (P4 gains its resolved line; no ID is removed or renumbered). |
| `.\scripts\check-secrets.ps1` | exit 0; no secret-like content in the spec or ledger line. |
| YAML parse of `.github/workflows/ci.yml` (any YAML parser; GitHub also rejects invalid workflow YAML on push) | parses; one new `perf` job; no existing job renamed. |
| Contract grep below (PowerShell, from the repository root) | exit 0; the `perf` job block has the settled shape, steps in order, the merge-base baseline step, exact enforced commands, and the artifact settings. |

Contract grep (PowerShell 7):

```powershell
$ci = Get-Content -Raw -LiteralPath .github\workflows\ci.yml
$m = [regex]::Match($ci, '(?ms)^  perf:\r?\n(.*?)(?=^  [A-Za-z0-9_-]+:\r?\n|\z)')
if (-not $m.Success) { throw 'missing perf job' }
$job = $m.Groups[1].Value
foreach ($needle in @(
    'name: Performance benchmark',
    'needs: [build_debug, build_release]',
    'runs-on: windows-latest',
    'timeout-minutes: 45',
    'fetch-depth: 0',
    'toolchain: 1.100.1',
    '${{ github.workspace }}\artifacts\flex-odbc-perf.exe',
    'actions/download-artifact@9000827ccba6bdab643e8b6fd33ac0654aef8333',
    'name: flex-odbc-debug-binaries',
    'name: flex-odbc-perf-release',
    'Resolve the merge-base baselines',
    'git merge-base HEAD origin/main',
    '-Profile release -Compare target\perf\baseline-local-release.json -Enforce -RequireMatch -Out target\perf\local.json',
    '$scanRows = [int](Get-Content -Raw -LiteralPath target\perf\baseline-mock-release.json | ConvertFrom-Json).scan_rows',
    '-Target mock -Dll artifacts\flex_odbc_test.dll -Profile release -ScanRows $scanRows -Compare target\perf\baseline-mock-release.json -Enforce -RequireMatch -Out target\perf\mock-dll.json',
    'name: perf-reports',
    'target/perf/local.json',
    'target/perf/mock-dll.json',
    'target/perf/baseline-*.json',
    'target/perf/*.log',
    'if-no-files-found: warn',
    'if: always()',
    'actions/upload-artifact@cf430e030ddbb5b0abf93d22962f4752f3646cd9')) {
    if ($job -notmatch [regex]::Escape($needle)) { throw "perf job missing: $needle" }
}
if ($job -match 'needs: changes') { throw 'perf job must not need changes' }
if ($job -match 'target-dir target\\test-dll') { throw 'perf job must not build the test DLL' }
if ($job -match 'actions/cache') { throw 'perf job must not restore a cargo cache' }
$last = -1
foreach ($token in @('actions/checkout@', 'toolchain: 1.100.1',
    'Download binaries', 'name: flex-odbc-perf-release',
    'Resolve the merge-base baselines', 'local.json',
    'mock-dll.json', 'name: perf-reports')) {
    $i = $job.IndexOf($token)
    if ($i -le $last) { throw "perf step order wrong at: $token" }
    $last = $i
}
# CI031 keeps the 'Script self-tests' job name (now invoking the shared runner).
foreach ($existing in @('Change detection', 'Script self-tests', 'Dependency scan', 'Build',
    'Installer build', 'Installer test', 'Developer bundle build', 'Unit tests', 'Docs checks',
    'E2E tests', 'ABI tests', 'Conformance tests', 'Rust sample', 'C# sample', 'Java sample')) {
    if ($ci -notmatch [regex]::Escape("name: $existing")) { throw "renamed or missing job: $existing" }
}
```

The implementation's acceptance is the pull request's CI run: the
`Performance benchmark` check appears and is green, and the run's
`perf-reports` artifact contains `local.json`, `mock-dll.json`,
`baseline-local-release.json`, `baseline-mock-release.json`, `local.log`, and
`mock-dll.log` with the report contents above.

## Tests the coder must write

None for the Stage 1 CI fixture. The Stage 2 and identity-keys implementation
commits update the `tools/perf` tests named in `perf-local.md`
(`symmetric_tag_match`, `normalized_ignores_identity_keys`,
`artifact_digest_presence_and_comparison`,
`identity_keys_mismatch_is_not_a_tag_mismatch`, and
`release_baselines_are_valid`) and the `perf_release_capture` dispatch job; no
harness or SQL Server test is added. The acceptance is the job's green
enforced run on a pull request and the published artifact; the local checks
above verify the YAML contract before pushing.

## Replay plan

- No `ScenarioDefinition`, no `REQUIRED_SCENARIOS` entry, no
  `test-data/expected/` baseline, no `PENDING_REPLAY` entry, and no capture:
  there is no captured ODBC behavior in this task.
- Classification: every scenario is host-only CI tooling (`replay: none`,
  `portability: host`). None is a `cargo test`; none requires SQL Server, a
  driver registration, a DSN, or elevation.
- The timed calls are unchanged happy paths already specified by
  `perf-local.md`/`perf-mock.md`; the reference is not decisive and there is no
  deviation to record.
- Regression is frozen by the existing required checks (the `perf` job was
  non-required at Stage 2 and is a required check since 2026-12-31), by the
  `tools/perf` unit and integration tests named in `perf-local.md`, and by the
  contract grep.
- Stage 2 scenarios (`ci_perf_job_resolves_merge_base_baselines`,
  `ci_perf_job_runs_local_release`, `ci_perf_job_runs_mock_dll_release`,
  `ci_perf_job_fails_on_nonzero`, `ci_perf_job_uploads_reports`, and
  `ci_perf_job_enforced_nonrequired`) are host-only tooling too; the identity
  keys (`commit`, `cpu`, `dll_sha256`, `jar_sha256`) are ignored in every
  comparison and `mock-release.json` is the runner-captured DLL baseline
  (`transport: "dll"`). Stage 3 landed 2026-12-31 by owner decision: the job is
  a required check after 20+ consecutive green enforced runs since Stage 2.

Per-scenario outcome:

| Scenario | Classification | Fixture commit (red) | After implementation |
| --- | --- | --- | --- |
| `ci_perf_job_runs_on_pr_and_main_push` | host-only tooling (CI) | red: no `perf` job in `ci.yml` | **green** on the PR's CI run |
| `ci_perf_job_skips_docs_only` | host-only tooling (CI) | red: no `perf` job | **green** (both build jobs skipped when `docs_only == 'true'`, so `perf` is skipped) |
| `ci_perf_job_skips_schedule` | host-only tooling (CI) | red: no `perf` job | **green** (both build jobs skipped on `schedule`, so `perf` is skipped; `dependency_scan` unchanged) |
| `ci_perf_job_uses_build_test_dll` | host-only tooling (CI) | red: no `perf` job | **green** (`artifacts\flex_odbc_test.dll` downloaded from `flex-odbc-debug-binaries` before the benchmarks) |
| `ci_perf_job_resolves_merge_base_baselines` | host-only tooling (CI) | red: no merge-base step (Stage 1) | **green** (Stage 2: `fetch-depth: 0`, fetch `origin/main`, `git merge-base HEAD origin/main`, `git show` both baselines) |
| `ci_perf_job_runs_local_release` | host-only tooling (CI) | red: no `perf` job | **green** (`local.json` + `local.log`, release profile, 26 phases, `-Compare ... -Enforce -RequireMatch`, `comparison.matched == true`) |
| `ci_perf_job_runs_mock_dll_release` | host-only tooling (CI) | red: no `perf` job | **green** (`mock-dll.json` + `mock-dll.log`, `transport: "dll"`, `dll_sha256`, 28 phases, enforced against the merge-base DLL baseline) |
| `ci_perf_job_fails_on_nonzero` | host-only tooling (CI) | red: no `perf` job | **green** (exit 3/4/other non-zero throws a named failure; upload still runs) |
| `ci_perf_job_uploads_reports` | host-only tooling (CI) | red: no `perf` job | **green** (`perf-reports` artifact with both reports, `baseline-*.json`, and logs) |
| `ci_perf_job_enforced_nonrequired` | host-only tooling (CI) | red: no `perf` job (then red: report-only Stage 1) | **green** (both commands pass `-Compare ... -Enforce -RequireMatch`; identity keys ignored; non-required at Stage 2; promoted to a required check 2026-12-31; no existing job renamed) |
| `check-agent-docs.ps1` | host-only tooling | green (no agent-facing path changes) | **green** |
| `check-audit-deliverable.ps1 -Prefix P` | host-only tooling | green (P4 preserved, resolved line added) | **green** |
| `check-secrets.ps1` | host-only tooling | green | **green** |
| contract grep / YAML parse | host-only tooling | red: no `perf` job | **green** |

## Conflicts / pending

- **Wrapper default `-Out` is `.local/perf/...` in this tree.** P10 keeps the
  default `-Out` at `<RepoRoot>/.local/perf/...` (`perf-local.md`), while
  `perf-dm-nightly.md`'s older prose says `target/perf/...`. The settled job
  steps pass explicit `-Out target\perf\local.json` and
  `-Out target\perf\mock-dll.json`, so the default is never used and this is
  not a defect for this task; no spec or script change is made.
- **P4's code-evidence line cites are stale.** The finding text cites
  `perf_dm_nightly` at `ci.yml:555-622`; the nightly job now lives in
  `.github/workflows/perf-benchmark.yml`. The P4 ID, text, and count are not
  changed; only the resolved line is added.
- **Stage 2 landed (#980/#984); Stage 3 landed 2026-12-31.** The per-push job
  passes `-Compare <merge-base baseline> -Enforce -RequireMatch` against the
  runner-captured baselines; `tools/perf/baselines/mock-release.json` is the
  DLL transport (`transport: "dll"`, `machine_tag.dll_sha256` of the test DLL)
  matching the job, and no separate `mock-dll-release.json` is added. Both
  baselines carry the #953 tag keys (`commit`, `scan_rows`, `environments`,
  `mock_mode`, ...), and the identity keys (`commit`, `cpu`, `dll_sha256`,
  `jar_sha256`) are ignored in every comparison (owner decision 2026-12-24).
  Stage 3 promotion landed 2026-12-31 by owner decision: `Performance
  benchmark` is a required status check on `main` after 20+ consecutive green
  enforced runs since Stage 2; the machine tag records `os_build`/`cpu`, not
  the runner image, so the ≥2-runner-image condition was not separately
  verifiable, and the owner did not require a runner-image tag key or a
  demonstrated regression catch (grill G15 resolved).
- **Deferred item.** `DEF-2026-12-24-perf-ci-stage2-compare-enforce` is
  resolved (2026-12-31, owner decision): the per-push `perf` job is a required
  check on `main`.
- **Directory creation before teeing.** The benchmark steps create
  `target\perf` before `Tee-Object` (mirroring the nightly job), because the
  tool's own parent-directory creation happens after the pipeline starts.
  This is an implementation detail consistent with the settled commands.
- **Guard inherited from both build jobs:** no `if` guard; a failed `changes`
  job skips both build jobs and therefore `perf` rather than running it.
  This is the settled guard; no defect.
