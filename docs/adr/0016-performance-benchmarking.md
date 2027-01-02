# 0016 — Performance benchmarking

- **Status:** accepted (2026-12-12, project-owner direction)
- **Implementation:** implemented — `tools/perf/`, `scripts/test.ps1`
- **Date:** 2026-12-12
- **Deciders:** project owner (direction), task architect
- **Related:** `CI024-perf-ci-stage2-compare-enforce`,
  `docs/audits/performance/agreed-findings.md` PRF004,
  `docs/test-specs/phase-0/perf-ci-per-push.md`
- **Amends:** §4, §5, and §8 amended in place by owner decision 2026-12-24
  ([grill notes](grill-notes/0016-performance-benchmarking-grill-notes.md)); §1 and §6
  amended in place by owner decision 2026-12-29 (TST006); §5 and §8 amended in
  place by owner decision 2026-12-31 (Stage 3 promotion); §5 runtime note added
  2027-01-01 (CI speedup step 1); §1, §5, and §6 amended in place 2027-01-02
  (CI speedup lint and full warm-up)
- **Wire impact:** none. The benchmark is a test tool. The mock's bench mode
  is a test-only process mode (an environment variable), not a protocol
  change.
- **Grill:** required — [notes](grill-notes/0016-performance-benchmarking-grill-notes.md)

## Context

No benchmark tooling exists in the repository. The deliverable is the SDK: the
host DLL, its FFI and handle layers, the conversion code, and the gRPC
transport client. Sidecar implementations are user code. A benchmark run
against a real sidecar therefore measures the SDK plus someone else's backend,
and a regression cannot be attributed.

The mock sidecar is deterministic and its per-request work is nearly constant.
A benchmark against it isolates the SDK and the transport client: changes in
the numbers come from our code, not from a database. A separate benchmark
against a real sidecar (the Java/H2 sample, or an implementer's sidecar) gives
end-to-end numbers and is useful to implementers, but it must not gate the
SDK.

The repository already has the two transport modes a benchmark needs:
`libloading` against the built DLL (as `sdk/abi-tests` does) and the Windows
Driver Manager through `odbc32.dll` (the opt-in `--dm` flow).

## Decision

### 1. One tool, one driver

Add a Rust benchmark crate (`flex-odbc-perf`, at `tools/perf`) that links the
SDK crate for the in-process mode and loads the built DLL with
`libloading` for the export path, and drives the Driver Manager with
`odbc32` when asked. The crate is a workspace member so
`cargo run -p flex-odbc-perf` works from the repository root.
`scripts/gate.ps1` and the CI `Lint` job's clippy pass include
`flex-odbc-perf`, and the CI `Perf tests` job runs
`cargo test -p flex-odbc-perf -- --test-threads=1`. Both
`cargo test --workspace` invocations in `scripts/test.ps1` still pass
`--exclude flex-odbc-perf`; CI still builds the crate and runs a bounded mock
smoke run explicitly.

Targets and transports are orthogonal:

- target: host-local timing after an in-process mock setup (`--local`), the
  perf-owned mock sidecar (`--target mock`), or an external sidecar process
  (`--target sidecar --sidecar "<command line>"`);
- transport: in-process library (`--library`), direct DLL (`--dll`), or
  Driver Manager (`--dm`).

### 2. Modes

| Mode | What it times | Cadence | Gates |
|---|---|---|---|
| `--local` | Host-local hot paths only: `SQLGetData`/`SQLBindCol` conversion for every C target, `SQLFetch` over a buffered page, descriptor get/set and copy, host-local metadata and `SQLGetInfo`/`SQLGetFunctions`, diagnostics | Per push | Yes |
| `--target mock` | SDK + IPC + a canned server response | Per push (`--dll`) | Yes |
| `--target sidecar` | End-to-end, including the backend (`--sidecar "<command line>"`) | Nightly (Java/H2) / on demand | No |

`--local` means an in-process mock setup followed by host-local timing, not
"no sidecar": the tool sets up a prepared result once, then times only the
local calls. It is stable enough to gate tightly in CI and gives attribution
the end-to-end number cannot: a conversion or descriptor regression appears
here, not as a blur in a TLS round trip.

`--target sidecar` spawns the process named by `--sidecar "<command line>"`,
appends the TLS flags, and drives it over the linked SDK or a built DLL. The
reference target is the Java/H2 sample; the workload is the sample data model
(`customers`/`orders`) so an implementer's sidecar answers the same queries. It
covers the handshake, connect, prepare/execute, a per-row `SQLGetData` and
`SQLBindCol` row, the catalog and info calls, the wide entry points, and N
independent environments. It has no synthetic scan and no multi-page fetch (the
sample data is a single page), so those stay mock-target phases. Its checked-in
baseline is `tools/perf/baselines/java-h2.json`, machine-tagged, carrying the
shared default 200% p95 tolerance from §4 (with per-phase override); the run
is report-only.

`MOCK_SIDECAR_MODE` defaults to `ok`. The `bench` mode is opt-in and
test-only: it returns a prebuilt page without model or page construction. The
DirectQuery JSON is parsed once through a `OnceLock`, so bench mode removes
model and page construction, not protobuf or TLS. A test asserts `bench`
returns the same golden rows as `ok`, and a floor/null control asserts the
bench result is not empty.

### 3. Workloads

The driver covers the paths that carry the deliverable's cost:

- environment allocation and the TLS/gRPC handshake;
- connect and disconnect;
- prepare and execute of a small result;
- first page and subsequent pages (above `PAGE_SIZE`);
- per-row `SQLGetData` versus bound `SQLBindCol` fetches;
- catalog calls and host-local info/functions;
- ANSI and wide entrypoints;
- N independent environments (per-environment serialization means
  concurrency is across environments).

### 4. Metrics, comparison, and gate definition

Each workload runs a warm-up, then at least 30 fixed iterations. A JSON report
carries the per-phase p50/p95/p99 and throughput, plus the raw sample count and
the iterations setting. Outliers are not discarded; the fixed iteration count
is the sample.

The gated metric is p95 per phase, for phases at or above the 100 µs gate
floor (decision 9), and the nightly Driver Manager comparison is normalized by
the target's calibrator phase (`mock.calibrate.cpu` / `sidecar.calibrate.cpu`,
with `env.parallel` as the legacy fallback; decision 9). Throughput is reported and
compared, not gated. The tool's `--compare <baseline.json>` compares against a
baseline with a matching machine tag, and the script's `-Enforce` switch makes
the run exit non-zero when a phase's p95 exceeds the baseline by more than the
tolerance. The default enforced tolerance is a deliberately loose **200% p95**,
carried in the baseline file (top-level `tolerance_percent`, default 200.0 when
absent) with an optional per-phase `tolerance_percent` override so each
baseline tightens independently. It is tightened from the observed run-to-run
spread once at least a dozen matched machine-tag runs exist; because `cpu` is
ignored for matching (§4), the spread is measured on runs that share the
recorded `cpu` model (or the cross-model spread, whichever is larger), so CPU
variance is not read as run noise. The CI `perf` job
is the authoritative gate, and local runs are report-only by default and never
tune the CI baselines. The nightly Driver Manager baselines use the same
default and per-phase override (decision 9).

The machine tag records at least the OS build, CPU model, logical core count,
RAM, rustc version, cargo profile, and, for `--dm`, `dm_version` (the loaded
`odbc32.dll` file version) and `driver_registered` (the DSN resolves through
the ODBC registry to a driver DLL). A baseline compares against every tag key
except the four provenance keys (`commit`, `cpu`, `dll_sha256`, `jar_sha256`),
which are ignored in every comparison (value, presence, and absence); a
mismatch on any other key is a report, not a gate failure, unless the run
passes `--require-match`, which the nightly gate does (decision 9).

Amendment (owner decision, 2026-12-24, Stage 2): `commit` is provenance only
and is ignored in **every** comparison, absolute and normalized, because the
git HEAD changes on every push and would otherwise make every per-push run a
tag mismatch. The per-push `--local` comparison remains absolute and matches
`os_build`, `logical_cores`, `ram_bytes`, `rustc`, and the workload keys.

Amendment (owner decision, 2026-12-24, after the first enforced run on `main`):
`cpu` is also provenance only and is ignored in **every** comparison. The
first enforced run on `main` (run 51664359145) landed on a runner with
`AMD64 Family 25 Model 1` while the baseline was captured on `AMD64 Family 25
Model 17`, with identical OS build, core count, RAM, and rustc; the absolute
`--local` comparison exited 4 on the CPU model alone. The hosted
`windows-latest` pool mixes CPU models (decision 9), so an absolute CPU match
cannot hold for the per-push job either. The 200% default tolerance absorbs
the model difference; the run's only gated phase (`local.info`) was +34%.

Amendment (owner decision, 2026-12-24, identity keys): the machine-tag
identity keys (`commit`, `dll_sha256`, `jar_sha256`) are provenance only for
**both** absolute and normalized comparisons, like `cpu`. All four are ignored
in every comparison (value, presence, and absence), so an absolute comparison
is not tied to one commit, artifact build, or runner CPU model. This is a
general consistency rule: the per-push `--local` run carries no artifact
digests, and the per-push mock run is normalized, but any absolute comparison
(a manual `--dll`/`--dm` run, or a future absolute target) uses the same rule.
`cargo_profile` is the perf tool's profile, not the DLL build; pinning an
artifact build would need a separate matched key (for example `dll_build`) as
a future decision. The per-push `--local` comparison remains absolute and
matches every tag key except the four provenance keys; the 200% default
tolerance absorbs the CPU model difference.

Checked-in baselines are machine-tagged. The direct-DLL numbers gate. The
nightly Driver Manager numbers gate against their own machine-tagged baselines
(decision 9); a baseline is compared only on a matching tag, so DM and machine
variance cannot produce a false regression. The comparison base is the
merge-base baseline, never the PR's own updated baseline. A baseline refresh is
a reviewed pull request, and direct commits to `main` stay forbidden.

### 5. Cadence and staged gating

- Per push: `--local` and `--target mock --dll`.
- Nightly: `--target mock --dm --dsn <name>` and `--target sidecar
  --sidecar "java -jar ..." --dm --dsn <name>`, in the non-required
  `Performance benchmark (nightly)` job in
  `.github/workflows/perf-benchmark.yml`. `scripts/perf.ps1 -Dm -Provision`
  provisions a throwaway driver and DSN, runs both, and removes exactly what it
  created.
- On demand: the full matrix and comparison report.

The benchmark is not part of `scripts/gate.ps1`. It runs from
`scripts/perf.ps1`, which is report-only by default: its `-Compare <baseline>`
switch passes `--compare` to the tool, and `-Enforce` makes a regression exit
non-zero. The gate runs `--local` and `--target mock --dll <path>` separately.

Stage 2 wiring (2026-12-24): the CI `perf` job checks out with `fetch-depth: 0`,
resolves the merge-base release baselines from `origin/main` (`git merge-base
HEAD origin/main` + `git show`), and passes `-Compare <baseline> -Enforce
-RequireMatch` to both the `--local` and `--target mock --dll` runs; the job
stays non-required. The release baselines are captured on the `windows-latest`
runner by the `perf_release_capture` dispatch job in
`.github/workflows/perf-benchmark.yml` and committed through a reviewed PR.
The machine-tag identity keys (`commit`, `dll_sha256`, `jar_sha256`) and `cpu`
are provenance only and are ignored in every comparison (§4).

Runtime reduction (2026-12-24): the CI `perf` job's mock run passes
`-ScanRows` equal to the merge-base mock baseline's `scan_rows`, so the run's
workload always matches the baseline it is compared against (the refreshed
baseline is captured with `-ScanRows 100000`, which takes effect on the first
PR after it lands on main), the mock warm-up child runs `--skip-lob
--scan-rows 1000`, the `build` job also builds `flex-odbc-perf` in release so
the shared cache carries the binary, and the LOB workload serves 600 rows
(120 MB). The recorded workload and the 200% tolerance are unchanged; the mock
baseline is re-captured with `-ScanRows 100000`.

Runtime reduction (2026-12-26): the mock scan variants and the LOB phases each
run one pass that records both their `.call` and `.page`/`.page100` phases
instead of one pass per phase, with the same phase names, order, sample
counts, and p95 semantics; the mock warm-up child also runs `--iterations 1
--warmup 0`; and the workflows pin `RUSTUP_TOOLCHAIN` to the installed
toolchain so jobs that do not install `rustfmt`/`clippy` skip rustup's lazy
component download from `rust-toolchain.toml`. The recorded workload, sample
counts, and the 200% tolerance are unchanged; no baseline refresh is needed.

Runtime reduction (2027-01-01, CI speedup step 1): Build (release) builds the
benchmark tool with `cargo build --release --locked -p flex-odbc-perf` and
uploads it as the `flex-odbc-perf-release` artifact; the `perf` job downloads
that artifact and sets the job-level `CARGO_BIN_EXE_flex-odbc-perf` instead of
restoring a release target cargo cache or rebuilding the tool, while keeping
`Install Rust` for the `rustc -vV` machine-tag key. `scripts/perf.ps1` fails
fast (exit 1 naming the path) when that variable is set to a missing file.
Build (release) also calls `build-sdk.ps1 -SkipSample` because Build (debug)
already stages `rust-sidecar.exe`. The workload, phase names, baselines, and
the 200% tolerance are unchanged.

Runtime reduction (2027-01-01, CI speedup step 2): the `--local` warm-up child
also runs `--iterations 1 --warmup 0`, so a local run does not pay for the
recorded iteration count twice; the mock child keeps `--skip-lob --scan-rows
1000 --iterations 1 --warmup 0`, and the sidecar child is unchanged. The
recorded workload, phase names, baselines, and the 200% tolerance are
unchanged.

Warm-up supersession (2027-01-02, CI speedup lint): the cheap warm-up settings
in the 2026-12-24, 2026-12-26, and 2027-01-01 step 2 notes above are withdrawn.
The warm-up child receives the recorded arguments minus `--out <path>`,
`--compare <path>`, `--enforce`, and `--require-match`, so it runs the full
local, mock, or sidecar workload; the child still writes no report and does no
comparison. This restores a fully warmed process; the recorded workload, phase
names, baselines, and the 200% tolerance are unchanged.

Single-phase retry (2026-12-24): when a matched comparison reports a regressed
phase, the tool re-runs only that phase on a fresh connection before failing —
up to 3 retries per phase, a 1 s cooldown before each retry, and a 120 s total
retry budget. The calibrator is never re-run, so `comparison.scale` stays the
recorded run's; a transient spike clears on the retry, while a real regression
or a systematic CPU-model bias stays regressed and still exits 3. The report
records `retry: { attempts, phases }` when a retry ran. The tolerance and the
gate verdict are unchanged.

The CI `perf` job was promoted to a required check by owner decision
2026-12-31 (`CI024-perf-ci-stage2-compare-enforce`) after 20+
consecutive green enforced runs since Stage 2 landed (2026-12-24); the machine
tag records `os_build`/`cpu`, not the runner image, so the two-runner-image
condition was not separately verifiable, and the owner did not require a
runner-image tag key or a demonstrated regression catch (grill G15 resolved).
The nightly Driver Manager job (`perf_dm_nightly`, "Performance benchmark
(nightly)") runs on the nightly schedule, is
non-required, publishes machine-tagged reports (`dm_version` and
`driver_registered`) and artifacts, and enforces its own baselines (decision
9): a regression or a machine-tag mismatch fails the scheduled run. Promotion
to a required check still follows the same evidence rule, and a required-check
change remains an owner decision recorded in `docs/deferred.md`.

### 6. Dependency policy

The benchmark adds no native dependency to the workspace. It uses the existing
SDK, `libloading`, and `odbc32`. The mock bench mode is test-only.
`tools/perf` is a workspace member: `scripts/gate.ps1` and the CI
`Lint` job's clippy pass include `flex-odbc-perf`; both
`cargo test --workspace` invocations in `scripts/test.ps1` still pass
`--exclude flex-odbc-perf`; and the CI `Perf tests` job runs
`cargo test -p flex-odbc-perf -- --test-threads=1`. CI still builds the crate
and runs a bounded mock smoke run.

### 7. Driver Manager provisioning

`--dm` needs a provisioned driver and DSN. `scripts/perf.ps1 -Dm -Provision`
models `scripts/test-dm.ps1`: it registers the built `test-trust-roots` DLL
under `ODBCINST.INI\<driver>` in HKLM and creates a user DSN under `ODBC.INI` in
HKCU, refuses to modify a registration it did not create, and removes exactly
what it created in `finally` (`-VerifyCleanup` asserts the removal). The tool
loads `odbc32.dll` with `libloading` in its own process; the SDK never imports
the Driver Manager. The `--dm` connection text is `DSN=<dsn>;` with
`SQL_DRIVER_NOPROMPT`, and the minted test certificate reaches the DM-loaded
driver through the `FLEX_ODBC_DLL` trust seam. DM runs are reported and
compared but not gated.

### 8. Migration and compatibility

The gate is introduced in stages so it never blocks a PR before it is proven
stable:

- **Stage 1 — report-only.** `scripts/perf.ps1` lands report-only. The CI
  `perf` job is non-required and publishes the JSON report as an artifact.
- **Stage 2 — compare and enforce.** `-Compare` and `-Enforce` run on every
  push against the merge-base baseline with a matching machine tag; the job is
  still non-required and failures are visible in the report. Landed 2026-12-24
  (`CI024-perf-ci-stage2-compare-enforce`): the CI `perf` job passes
  `-Compare <merge-base baseline> -Enforce -RequireMatch` for both `--local`
  and `--target mock --dll`, and the release baselines are captured on the
  `windows-latest` runner by the `perf_release_capture` dispatch job in
  `.github/workflows/perf-benchmark.yml` and committed through a reviewed PR.
  The machine-tag identity keys (`commit`, `dll_sha256`, `jar_sha256`) and
  `cpu` are provenance only and ignored in every comparison (§4), so the
  per-push HEAD and hosted CPU model do not mismatch the baseline, and any
  absolute comparison is not tied to one artifact build. Implemented by task
  `perf-ci-stage2-enforce`.
- **Stage 3 — required.** Promoted 2026-12-31 by owner decision
  (`CI024-perf-ci-stage2-compare-enforce`): `Performance benchmark` is
  a required status check on `main`. The job had 20+ consecutive green enforced
  runs since Stage 2 landed (2026-12-24); the machine tag records `os_build`
  and `cpu`, not the runner image, so the two-runner-image condition was not
  separately verifiable. The owner did not add a runner-image tag key and did
  not require a demonstrated regression catch (grill G15 resolved). The
  evidence rule and the 200% default tolerance (with per-phase override) are
  fixed in §4 and §5.
- **Baseline updates.** A scheduled job may open a baseline-refresh PR; a
  reviewer approves the numbers and machine tag, and `main` is never committed
  to directly. The gate always compares against the merge-base baseline, not
  the PR's own update.

`tools/perf` and the `perf` job are outside `scripts/gate.ps1` throughout, so a
performance regression never changes the exit status of the normal PR gate
until Stage 3.

### 9. Nightly Driver Manager gate

Owner decision, 2026-12-16. It supersedes the report-only staging for the
nightly job in §5 and the "DM numbers are not gated" rule in §4.

- The nightly job passes `-Compare <baseline> -Enforce -RequireMatch` for both
  targets, against the checked-in machine-tagged baselines
  `tools/perf/baselines/mock-dm.json` and `tools/perf/baselines/java-h2-dm.json`.
- The comparison is **machine-normalized**. Each phase's p95 is divided by the
  run's `env.parallel` p95 over the baseline's, and the normalized ratio is
  compared; the calibrator phase is the scale and is not itself compared. The
  CPU model is recorded in the tag but not matched. The hosted `windows-latest`
  pool mixes CPU models — the 2026-12-16 captures found Intel Family 6, AMD
  Family 25, and AMD Family 26 runners with identical OS build, core count,
  RAM, rustc version, and DM version, whose absolute p95s differ by up to
  1.7x, while the normalized ratios agree within about 10%. One baseline per
  target therefore serves every runner class, and a new CPU model is not a
  mismatch.
- `--require-match` (script `-RequireMatch`) makes a machine-tag mismatch exit
  `4`. A baseline that no longer matches the runner fails the run instead of
  skipping the comparison, so the gate cannot silently stop gating when a
  runner image or toolchain changes. The response is to refresh the baseline,
  not to widen the match.
- A regression (a phase's normalized p95 above the baseline's by more than
  `tolerance_percent`) exits `3` and fails the run. The tolerance is carried in
  the baseline file.
- The gate floor is 100 µs of baseline p95. A sub-floor phase is compared and
  reported with `gated: false` and never regresses, because at 2–99 µs the
  p95 measures timer granularity and syscall jitter rather than driver work
  (one 2026-12-16 capture showed an 18.7 µs p95 with a 2.3 ms p99). The gated
  set is the RPC and page-level phases at and above the floor.
- A ratio gate is blind to a slowdown that scales the calibrator too: a
  regression confined to the parallel path, or one that slows every phase
  uniformly, leaves the ratios unchanged. Catching it needs a calibration
  phase that does not run through the driver; that is a recorded follow-up,
  and the absolute per-phase deltas stay in the report for a human to read.
- Baselines are captured from a `workflow_dispatch` run of the same job in
  `.github/workflows/perf-benchmark.yml` (`perf_compare=false`) and committed
  through a reviewed pull request. `perf_compare=true` runs the enforced path
  on demand, so a baseline refresh can be validated before it lands.
- Failure notification needs no workflow code: GitHub sends scheduled-workflow
  notifications to the user who last modified the cron lines, at that account's
  notification email. A workflow-sent mail would need an Actions allowlist
  entry and SMTP credentials, which this public repository does not hold.
- The job stays non-required; it does not block a pull request. Promotion to a
  required check still needs the §5 evidence rule.
- The tolerance follows the shared contract: a 200% default with an optional
  per-phase `tolerance_percent` override, carried in the baseline file. The
  2026-12-16 validation run landed on the baseline's own CPU model yet ran
  15–25% faster, and its largest gated normalized delta was 17.7%, so the 200%
  default leaves headroom without silencing real regressions. The refreshed DM
  baselines carry 200.0. It is adjusted from the spread of matched runs as an
  owner decision.

## Consequences

- The workspace gains a small benchmark crate; the default gate lints it with
  the workspace but still excludes it from `scripts/test.ps1`'s
  `cargo test --workspace`, and CI runs its tests.
- CI gains a performance job with published artifacts, promoted to a required
  check 2026-12-31 (§8 Stage 3).
- Regressions are attributed by phase, and the Driver Manager difference to
  the direct path becomes visible. The direct path gates; the nightly DM path
  gates its own machine tag and fails on a mismatch.
- Implementers get a documented command to profile their own sidecar against
  the same workloads.

## Alternatives considered

- **A performance mode inside the mock sidecar.** Rejected: it conflates the
  conformance double's role with measurement and would add test-only state to
  a component whose determinism is its value.
- **Benchmark only real sidecars.** Rejected: it measures user code and
  prevents attribution.
- **Criterion microbenchmarks of individual functions.** Rejected: they do not
  measure the end-to-end call path, which is the contract.
- **Gate on Driver Manager numbers.** Rejected here because DM and machine
  variance make a naive gate flaky. Decision 9 reverses this for the nightly
  only, by normalizing each phase against the run's `env.parallel` phase and
  failing loudly when the tag does not match.

## Follow-ups

- This ADR incorporates the 2026-12-12 grill review
  (`docs/adr/grill-notes/0015-0017-grill-notes.md`).
- The perf-gate promotion and any tolerance change are owner decisions
  recorded in `docs/deferred.md`. Decision 9 records the 2026-12-16 nightly
  promotion.
- The Java/H2 benchmark target depends on the sample work in ADR 0015.
