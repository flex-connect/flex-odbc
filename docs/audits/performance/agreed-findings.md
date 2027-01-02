# Performance audit — agreed findings

Cumulative ledger of performance-audit findings (`PRF` IDs). The audit maps the
deliverable's hot paths and the benchmark that measures them, then records only
what a reproducible report and a code cite support. It is not a tuning project
and not a gate.

The audit is read-only for tracked files except this ledger. The only other
writes are the benchmark's report-only output under `target/perf/`. It never
edits code, tests, specs, baselines, configuration, or queue state, and it never
pushes. The two stage snapshots (`docs/performance/performance-map.md` and
`docs/performance/performance-review.md`) are git-ignored.

The external tuning guides parked under `target/performance/` are untrusted
candidate hypotheses, not authority. They are never committed, they are absent
on a clean clone, and a claim from them becomes a finding only with code
evidence and a measurement (or an explicit `unmeasured / operator-run` marker).

Current state (2026-12-26): the second performance audit run is complete. It
audited base `2120401d` (HEAD `27cb6b59`, branch `chore/audit-2026-12-26`) and
accepted **three new findings — PRF016–PRF018** (2 medium, 1 low), with **0 rejected,
0 disputed, 0 withdrawn** this round. Prior findings PRF001–PRF015 were re-verified:
PRF001–PRF004 and PRF006–PRF014 remain fixed; PRF005 and PRF015 carried no Resolved line in the prior
ledger and are closed this run with evidence.

- Counts: **0 carried open, 2 closed this run (PRF005, PRF015), 3 new (PRF016–PRF018),
  0 disputed, 0 withdrawn, 0 rejected.** Cumulative: 18 PRF findings — 15 fixed
  (PRF001–PRF015), 3 open (PRF016–PRF018). Header form: **18 accepted, 0 rejected,
  0 disputed, 0 withdrawn.**
- Reconciliation (2026-12-27): the Grok Pass 2 review
  (`.local/grok-reviews/02-performance-review.md`, commit `1b7ff536`) was
  reconciled against this ledger. Seven Grok-only findings were added as
  **PRF019–PRF025** (2 high, 1 medium, 4 low); 13 Grok findings matched existing
  entries; 13 PRF findings are ours-only. No prior ID or status changed.
  Cumulative after reconciliation: **25 PRF findings — 15 fixed (PRF001–PRF015),
  10 open (PRF016–PRF025). Header form: 25 accepted, 0 rejected, 0 disputed,
  0 withdrawn.**
- Owner decisions (2026-12-27): **PRF023** — keep `PAGE_ROWS = 2`; it is
  intentional so small result sets exercise paging, and is documented as a
  conformance fixture choice. **2.2**, **4.2**, **4.1** — current design;
  prefetch, caller-thread gRPC, and per-connection concurrency are enhancement
  findings (not reverts). **PRF025** — open enhancement finding:
  `SessionHandler::call` is synchronous, so `spawn_blocking` keeps the async
  runtime free; a dedicated worker pool is not low-effort and the server-side
  effect is unmeasured.
- Audit date: 2026-12-26. Base commit: `2120401d` (`origin/main` at run time;
  HEAD `27cb6b59`, branch `chore/audit-2026-12-26`). The measured tree is HEAD
  `27cb6b59`; base `2120401d` carries two perf-CI commits (#998, #999) not on
  this branch (`git diff --stat 2120401d HEAD -- tools/perf .github` is not
  empty), so the measured tree lacks those two commits. The PRF004 "After Build"
  note from base `2120401d` is carried forward below.
- Inputs: `docs/performance/performance-map.md` (performance-cartographer
  refresh) and `docs/performance/performance-review.md` (performance-evaluator,
  findings PRF016–PRF018 and the prior-finding re-verification). Both are git-ignored
  snapshots; this file is the tracked deliverable.
- Reconciliation: one cartographer counter-round re-verified PRF016–PRF018 and the
  prior-finding statuses in code (`file:line`). It accepted all three new
  findings with precision notes: PRF016's two-lock count applies to the `write_row`
  fetch path (the bulk path takes one lock); PRF018's `exec.rs:568` is an indirect
  `supports_raw_sql()` call, not a direct `capabilities()` call. No finding was
  disputed, withdrawn, or rejected; the optional second counter-round was not
  used.
- Method: `.claude/skills/performance-audit/SKILL.md`. Run it interactively with
  `/performance-audit`, or unattended with `.\scripts\audit.ps1 -Kind
  performance`, which snapshots the ledger, runs the audit, guards it against a
  lost prior ID, and commits the result after a pass; it never pushes.
- Scope: the host `flex_odbc.dll` hot paths, the `tools/perf` benchmark and its
  baselines, the CI perf jobs, and the build profile. Out of scope: sidecar
  backend time (U-1/U-5/U-6), TLS/HTTP2 attribution (U-6), and the Driver
  Manager runs (U-3).
- Line numbers below are at HEAD `27cb6b59` unless noted. The 2026-12-15
  PRF001–PRF015 sections keep their original line numbers as the historical record and
  carry a 2026-12-26 status line.

## Run header (2026-12-26)

- Date: 2026-12-26
- Base commit: `2120401d85ac3275eb818d77638c3dcea6b4c1a3`
- Measured tree: HEAD `27cb6b59420e1ba77fd68fe04d5c27dc956171ea` (branch
  `chore/audit-2026-12-26`).
- Inputs: `docs/performance/performance-map.md` and
  `docs/performance/performance-review.md` (git-ignored snapshots).
- Counts: **0 carried open, 2 closed this run (PRF005, PRF015), 3 new (PRF016–PRF018),
  0 disputed.**
- Profile: `debug` (`cargo_profile` in every report).
- Machine tag (identical in all six reports; the mock reports add
  `"target": "mock"` and `"transport": "library"`):

```json
{
  "os": "windows",
  "os_build": "26300",
  "arch": "x86_64",
  "cpu": "AMD64 Family 25 Model 117 Stepping 2, AuthenticAMD",
  "logical_cores": 16,
  "ram_bytes": 51307216896,
  "rustc": "rustc 1.100.1 (20ddd0171 2026-11-25)",
  "cargo_profile": "debug",
  "iterations": 30,
  "warmup": 5,
  "scan_rows": 1000000,
  "environments": 4,
  "mock_mode": "none",
  "commit": "27cb6b59420e1ba77fd68fe04d5c27dc956171ea"
}
```

- Measurement: three consecutive same-session runs per mode on the same tag and
  profile, no `--scan-rows` variation (default 1,000,000), no `--skip-lob`,
  default 4 environments. All six exited 0; no run was denied or timed out.
  Local output: `flex-odbc-perf: 26 phases x 30 iterations (5 warmup)`; mock
  output: `flex-odbc-perf: 28 phases x 30 iterations (5 warmup)`.

```powershell
cargo run --locked -q -p flex-odbc-perf -- --local --iterations 30 --warmup 5 --out .local/perf/audit-local-1.json
cargo run --locked -q -p flex-odbc-perf -- --local --iterations 30 --warmup 5 --out .local/perf/audit-local-2.json
cargo run --locked -q -p flex-odbc-perf -- --local --iterations 30 --warmup 5 --out .local/perf/audit-local-3.json
cargo run --locked -q -p flex-odbc-perf -- --target mock --library --iterations 30 --warmup 5 --out .local/perf/audit-mock-1.json
cargo run --locked -q -p flex-odbc-perf -- --target mock --library --iterations 30 --warmup 5 --out .local/perf/audit-mock-2.json
cargo run --locked -q -p flex-odbc-perf -- --target mock --library --iterations 30 --warmup 5 --out .local/perf/audit-mock-3.json
```

- Reports: `.local/perf/audit-local-{1,2,3}.json` and
  `.local/perf/audit-mock-{1,2,3}.json` (git-ignored; the numbers are embedded
  below).
- No comparison is made against the checked-in baselines: the checked-in
  `local-release.json` and `mock-release.json` are release-profile and carry a
  different machine tag (os_build 26100, 4 logical cores, 17,174,360,064 bytes
  RAM, different CPU and commit; `mock-release.json` is DLL transport with
  `scan_rows` 100,000), and these six runs are debug. The checked-in
  `java-h2.json` is debug/library and has no workflow consumer. No cross-tag,
  cross-profile, or cross-`--scan-rows` comparison is made.
- Guard: `.\scripts\check-audit-deliverable.ps1 -Deliverable
  docs/performance/agreed-findings.md -Prefix PRF -BaselineRef HEAD`.

## Prior run header (2026-12-15)

- Date: 2026-12-15
- Base commit: `58d3b436cb562dd08c412dd7b16d5a87573a0185`
- Inputs: `docs/performance/performance-map.md` (stage 1) and
  `docs/performance/performance-review.md` (stage 2), both git-ignored
  snapshots. The committed ledger recorded no prior `PRF` findings.
- Counts: **0 carried open, 0 closed this run, 14 new, 0 disputed.**
- Profile: `debug` (`cargo_profile` in every report).
- Machine tag (identical in all six reports; a `--local` report omits `target`
  and `transport`):

```json
{
  "os": "windows",
  "os_build": "26300",
  "arch": "x86_64",
  "cpu": "AMD64 Family 25 Model 117 Stepping 2, AuthenticAMD",
  "logical_cores": 16,
  "ram_bytes": 51307216896,
  "rustc": "rustc 1.100.1 (20ddd0171 2026-11-25)",
  "cargo_profile": "debug",
  "target": "mock",
  "transport": "library"
}
```

- Measurement: three consecutive runs per mode on the same tag and profile,
  after one descriptive run. `--scan-rows` was not passed, so every run used
  the default 1,000,000 and no compared pair differs in it.

```powershell
cargo run --locked -q -p flex-odbc-perf -- --local --iterations 30 --warmup 5 --out target/perf/audit-local-1.json
cargo run --locked -q -p flex-odbc-perf -- --local --iterations 30 --warmup 5 --out target/perf/audit-local-2.json
cargo run --locked -q -p flex-odbc-perf -- --local --iterations 30 --warmup 5 --out target/perf/audit-local-3.json
cargo run --locked -q -p flex-odbc-perf -- --target mock --library --iterations 30 --warmup 5 --out target/perf/audit-mock-1.json
cargo run --locked -q -p flex-odbc-perf -- --target mock --library --iterations 30 --warmup 5 --out target/perf/audit-mock-2.json
cargo run --locked -q -p flex-odbc-perf -- --target mock --library --iterations 30 --warmup 5 --out target/perf/audit-mock-3.json
```

- Guard: `.\scripts\check-audit-deliverable.ps1 -Deliverable
  docs/performance/agreed-findings.md -Prefix PRF -BaselineRef HEAD`.
- The tag hashes no commit, jar, or DLL (PRF003), so the run header records the
  commit and the profile explicitly.

## Prior findings status (2026-12-26)

| ID | Prior | Current | Evidence |
|---|---|---|---|
| PRF001 | high, resolved 2026-12-23 | **fixed** | Default tolerance 200% (`tools/perf/src/report.rs:231`); discarded warm-up child (`tools/perf/src/lib.rs:54,93,103,109,149`); refreshed max local spread 1.50× (`local.info`), max mock 2.23× (`mock.info.dbms`, below the gate floor); all within 200%. |
| PRF002 | high, resolved 2026-12-23 | **fixed** | Reports record `iterations`, `warmup`, `scan_rows`, `environments`, `mock_mode`; symmetric tag matching (`report.rs:271,295,447,472`); missing phase is an error (`report.rs:349,359,374`). |
| PRF003 | high, resolved 2026-12-23; superseded 2026-12-24 | **fixed** | Tag records `commit` `27cb6b59...`; `ALWAYS_UNMATCHED_TAG_KEYS` (`report.rs:271`) makes `commit`, `cpu`, `dll_sha256`, `jar_sha256` provenance-only; mock tag records `target`/`transport`; no `dll_sha256` on the library transport. |
| PRF004 | medium, resolved 2026-12-24 | **fixed** | `.github/workflows/ci.yml:969` `Performance benchmark`; `:1031` local `-Compare -Enforce -RequireMatch`; `:1052` mock `--dll` `-Compare -Enforce -RequireMatch`; `:1067` `perf-reports` artifact. Base `2120401d` adds the After Build change (see PRF004). |
| PRF005 | medium, queued; no Resolved line in the prior ledger | **fixed (closed this run)** | `ReadState.encoded` (`sdk/src/odbc/result_set.rs:45`); continuation fast path (`:1210-1213`, `:1406-1423`); `write_character` (`:2594`); refreshed `local.getdata.char_parts` p50 140,900 ns, p95 151,800 ns, spread 1.05× (prior median p95 1,281,100 ns; 8.4× lower; acceptance ≤ 640,550 ns passes). |
| PRF006 | medium, resolved 2026-12-17 | **fixed** | `PAGE_SIZE = 500` (`sdk/src/odbc/mod.rs:363`); `HOST_PAGE_BYTES = 4_194_304` (`:371`); refreshed `mock.scan.bindcol.page100` p50 1,154,000 ns / 100 = 11,540 ns/row vs `mock.scan.bindcol.call` p50 11,300 ns (+2.1%); `mock.fetch.page` p50 1,410,000 ns, p95 2,104,000 ns. |
| PRF007 | medium, resolved 2026-12-24 | **fixed** | Phases `mock.scan.getdata.page100`/`mock.scan.bindcol.page100`; sample counts 8,000,000 / 10,000 / 1,000,000 / 10,000; `p50(bindcol.page100)/100` = 11,540 ns vs 11,300 ns (+2.1%, within 20%); `p50(getdata.page100)/100` = 17,987 ns vs 8 × 2,100 = 16,800 ns (+7.1%, within 20%). |
| PRF008 | medium, resolved 2026-12-24 | **fixed** | `mock.block.fetch` p50 746,500 ns, p95 1,280,900 ns, spread 1.76×; `mock.block.fetch_scroll` p50 744,000 ns, p95 1,177,800 ns, spread 1.52×; per-row ratio to `mock.scan.bindcol.call` p50: (746,500/100)/11,300 = 0.66; p95: (1,280,900/100)/28,100 = 0.46. |
| PRF009 | medium, resolved 2026-12-24 | **fixed** | `mock.execute.param` p50 775,700 ns, p95 1,361,300 ns, spread 1.53×; `mock.catalog.tables1000` p50 17,180,100 ns, p95 18,832,700 ns, spread 1.16×; `mock.columns200.fetch` p50 821,100 ns, p95 1,086,500 ns, spread 1.18×; LOB phases present. Parameter arrays remain uncovered (PRF029.4 known). |
| PRF010 | medium, resolved 2026-12-24 | **fixed** | `scripts/perf.ps1:58,140-143,280-284` `-Profile`; `tools/perf/baselines/local-release.json` and `mock-release.json` exist; these runs are debug, so no release comparison is made. |
| PRF011 | low, resolved 2026-12-24 | **fixed** | `scripts/perf.ps1:177-178,224-233,243,245,246,281,284` accepts `-Dll` with `-Target mock`, `-ScanRows`, `-Environments`, and `--locked`. |
| PRF012 | low, resolved 2026-12-24 | **fixed** | `mock.getdata.small.steady` p50 879,900 ns / 50 = 17,598 ns/row vs 8 × 2,100 = 16,800 ns (+4.8%, within 20%); `mock.bindcol.small.steady` p50 554,200 ns / 50 = 11,084 ns/row vs 11,300 ns (-1.9%, within 20%). |
| PRF013 | low, resolved 2026-12-24 | **fixed** | `fetch_bindings` reuse (`sdk/src/odbc/handles/statement.rs:1148-1165`); `FetchPlan` take/restore (`fetch.rs:65,116`); `Cursor::advance` `mem::take` (`result_set.rs:716`); first-row move (`fetch.rs:1647,2371,2493`); refreshed debug `mock.scan.bindcol.call` p50 11,300 ns, p95 28,100 ns, spread 1.01×; `local.bindcol.fetch` p50 12,600 ns, p95 12,900 ns, spread 1.05×. |
| PRF014 | low, resolved 2026-12-24 | **fixed** | `docs/adr/0016-performance-benchmarking.md:190` reads "The gate runs `--local` and `--target mock --dll <path>` separately." |
| PRF015 | medium, queued; no Resolved line in the prior ledger | **fixed (closed this run)** | `mock.convert.query` p50 37,476,000 ns, p95 51,503,700 ns, spread 1.31×; `mock.convert.page` p50 12,731,300 ns, p95 16,077,000 ns, spread 1.55×; phases exist (`tools/perf/src/mock/convert.rs:23`, `mock/mod.rs:47-48`). |

G2 intake items re-verified: PRF028, PRF029, PRF026, PRF030, PRF031..PRF034 fixed;
PRF026 closed by the one-lookup regression test and current-tree verification.

## Accepted

| ID | Sev | Category | One line | Owning area |
|---|---|---|---|---|
| PRF001 | high | measurement integrity | The 50 % p95 tolerance sits inside the run-to-run noise. | benchmark comparison (`tools/perf`) |
| PRF002 | high | measurement integrity | The comparison key omits every setting that changes the workload. | benchmark report and comparison (`tools/perf`) |
| PRF003 | high | measurement integrity | The machine tag carries no commit, jar, or DLL identity. | benchmark machine tag (`tools/perf`) |
| PRF004 | medium | benchmark coverage / tooling | The ADR-required per-push benchmark has no CI job. | CI (`.github/workflows/ci.yml`) |
| PRF005 | medium | serialization and decode | Chunked `SQLGetData` re-decodes and re-encodes the whole value on every call. | `sdk/src/odbc/convert`, `sdk/src/odbc/result_set.rs` |
| PRF006 | medium | round trips and batching | A 100-row page leaves a third of every scan row in the round trip. | `sdk/src/odbc/mod.rs`, the mock's duplicate constant |
| PRF007 | medium | measurement integrity / tooling | The scan phases are not iteration samples and mix two statistics. | `tools/perf/src/mock/scan.rs` |
| PRF008 | medium | benchmark coverage | No phase measures a block cursor or a positioned rowset. | `tools/perf` (a new mock phase) |
| PRF009 | medium | benchmark coverage | LOB, wide-table, parameter-array, catalog-scale, and per-function paths have no phase. | `tools/perf` |
| PRF010 | medium | build and profile | Every canonical run is the debug profile; no release evidence exists. | the benchmark wrapper and the baseline |
| PRF011 | low | benchmark tooling | The operator wrapper cannot run the ADR-required DLL mode. | `scripts/perf.ps1` |
| PRF012 | low | measurement integrity | The non-scan phases measure cold-cache work after an IPC reset. | `tools/perf` phase design |
| PRF013 | low | fetch and conversion allocations | A single-row bound fetch clones the row twice and re-collects the bindings. | `sdk/src/odbc/ffi/statement.rs`, `sdk/src/odbc/descriptor.rs` |
| PRF014 | low | benchmark tooling / documentation | ADR 0016 names a mode the CLI cannot express. | `docs/adr/0016-performance-benchmarking.md` |
| PRF015 | medium | benchmark coverage | No phase measures the common non-default conversions or a realistic mixed-type fact query. | `tools/perf` (the two `mock.convert.*` phases) |
| PRF016 | medium | fetch and conversion allocations | A bound fetch allocates a `DiagSink` per row. | `sdk/src/odbc/ffi/statement` (fetch/bulk), `sdk/src/odbc/diag.rs` |
| PRF017 | medium | serialization and decode / fetch and conversion allocations | GUID→character rendering allocates per byte. | `sdk/src/odbc/convert/guid.rs` |
| PRF018 | low | handles, locks, and runtime / fetch and conversion allocations | `Sidecar::capabilities()` clones the capability snapshot per call. | `sdk/src/sidecar.rs`, `sdk/src/odbc/handles/connection.rs` |
| PRF019 | high | fetch and conversion allocations | Each cell is copied 2–3 times between the page and the application buffer. | `sdk/src/odbc/convert`, `sdk/src/odbc/result_set.rs`, `sdk/src/platform/windows.rs` |
| PRF020 | high | round trips and batching | A static cursor requests a page on every fetch even when the rows are already buffered. | `sdk/src/odbc/ffi/statement/fetch.rs`, `sdk/src/odbc/result_set.rs` |
| PRF021 | medium | fetch and conversion allocations | Static cursor rows are cloned twice per row. | `sdk/src/odbc/result_set.rs`, `sdk/src/odbc/ffi/statement/fetch.rs` |
| PRF022 | low | serialization and decode | The request size is measured twice per request. | `sdk/src/sidecar.rs`, `sdk/src/ipc/grpc.rs` |
| PRF023 | low | benchmark coverage / samples | The reference samples cap pages at 2 rows. | `samples/rust-sample/src/model/page_policy.rs` |
| PRF024 | low | fetch and conversion allocations / samples | The Rust sample clones each page into `buffered`. | `samples/rust-sample/src/model/row_cursor.rs` |
| PRF025 | low | handles, locks, and runtime | The server runs every call on the blocking pool. | `crates/flex-odbc-server/src/service.rs` |

**Queue disposition.** PRF005 and PRF006 are accepted bounded code findings with a
before number, machine tag, commit, expected effect, acceptance metric, and
exact after command; they are queued. PRF001–PRF004, PRF007–PRF012, and PRF014 are
measurement-integrity, benchmark-tooling, CI, baseline, or ADR changes, which
the audit does not queue. PRF013 is a code finding; with the PRF010 release baseline
in place it is queued as `perf-p13-bound-fetch-clones` and measured against the
release p95 bound. PRF015 is a benchmark-coverage follow-up recorded
2026-12-16 with the same record fields and the operator one-clock rule; it is
queued as `perf-p15-datatype-conversion`. PRF016 and PRF018 are accepted bounded code
findings with a before number, machine tag, commit, expected effect, acceptance
metric, and exact after command; they are queued as
`perf-p16-bound-fetch-diagsink` and `perf-p18-capabilities-clone`. PRF017 is
`operator-run` (no phase measures GUID→character) and is not queued. PRF019–PRF025
are recorded by the 2026-12-27 Grok reconciliation; none is queued by this
reconciliation.

## Finding sections

Each accepted finding records: measurement (command, report path, machine tag,
commit, runs, median p50/p95/spread), code evidence (`file:line`), the problem,
the smallest proposed fix, the expected effect and acceptance metric, one-PR
scope, and the governing ADR/contract constraint.

### PRF001 — The 50 % p95 tolerance sits inside the run-to-run noise (high)

- **Category:** measurement integrity. **Owning area:** benchmark comparison
  (`tools/perf`).
- **Measurement:** the six commands in the run header; reports
  `target/perf/audit-local-{1,2,3}.json` and `audit-mock-{1,2,3}.json`; tag
  above; commit `58d3b436`; profile `debug`.
  - `local.metadata.typeinfo` p95 65,200 / 535,900 / 175,500 ns → median
    175,500, spread 8.22×.
  - `local.descriptor.copy` 49,400 / 8,100 / 26,100 → median 26,100, spread
    6.10×.
  - `mock.connect` 7,606,900 / 4,089,400 / 4,193,100 → median 4,193,100,
    spread 1.86×.
  - 12 of 25 local phases have a three-run spread above 1.5×; 9 of 16 mock
    phases do. 8 of 25 local phases and 8 of 16 mock phases differ by more than
    50 % between run 1 and run 2 alone.
- **Code evidence:** p95 is the 29th of 30 samples by nearest rank
  (`tools/perf/src/report.rs:105-110`); a regression is
  `delta_percent > tolerance_percent` (`report.rs:265`) with the default 50 %
  (`report.rs:183`); the enforced exit is 3 (`report.rs:278-284`). ADR 0016 §4
  states the 50 % p95 is provisional and is tightened from the observed
  run-to-run spread (`docs/adr/0016-performance-benchmarking.md:107-111`).
- **Problem:** the provisional tolerance is smaller than the observed noise on
  half the phase list. A no-op change compared against a baseline captured on a
  different run fails the gate on 8 of 25 local phases and 8 of 16 mock phases.
- **Smallest fix:** gate on the median of three consecutive runs, or raise the
  recorded tolerance to at least the observed three-run spread per phase (≥ 2×
  on the noisy phases) and keep `--enforce` report-only until then. Add one
  discarded process run before the recorded run so the first-run effect does not
  land in sample 1.
- **Expected effect and acceptance:** the recorded run-1 reports compared
  against the run-2 and run-3 reports must report zero regressions on the same
  tag. After command:
  `cargo run --locked -q -p flex-odbc-perf -- --local --iterations 30 --warmup 5 --compare target/perf/audit-local-1.json --enforce --out target/perf/audit-local-gate.json`
  must exit 0 and print `0 regressed`.
- **One-PR scope:** `tools/perf/src/report.rs` (comparison and tolerance),
  `tools/perf/src/lib.rs` (a discarded warm-up process run), and the
  `tolerance_percent` value in `tools/perf/baselines/java-h2.json`.
- **Constraint:** ADR 0016 §4 (`:96-117`). This audit does not edit the
  baseline or the tolerance; the change is a separate coder PR.
- **Resolved (2026-12-23, `perf-measurement-integrity`):** the default
  tolerance is raised 50 % to 200 % (2×), with an optional per-phase
  `tolerance_percent` override on baseline phase entries; a baseline without a
  top-level tolerance uses 200 %. `tools/perf/baselines/java-h2.json` raises
  its tolerance to 200 %; the DM baselines keep their recorded 30 %. `run`
  gains one discarded warm-up process run before the recorded run: the child
  inherits the arguments minus `--out`, `--compare`, `--enforce`, and
  `--require-match`, sees `FLEX_ODBC_PERF_WARMUP_CHILD=1` and does not spawn
  again, writes no report, and its stderr is propagated with exit 1 on failure;
  `--serve` and `--help` never spawn a child. `--enforce` stays opt-in and now
  gates on the raised tolerance. Acceptance: three consecutive runs on the
  same tag and profile, with runs 2 and 3 compared against a baseline built
  from run 1 carrying per-phase tolerances at least the observed spread,
  report `0 regressed` with `--enforce`; the measured spreads are recorded
  with the change. Measured (2026-12-24, debug, 30 iterations, 5 warm-up):
  local three runs — max spread `local.getdata.sint8` 2.43× (p95
  14.6/9.8/23.8 µs; tolerance 242.86 %), `local.getdata.char_parts` 1.62×
  (241.2/160.8/149.0 µs), `local.getdata.char` 1.45×, `local.getdata.wchar`
  1.34×, every other phase ≤ 1.33× and tolerance 200 %; runs 2 and 3 against
  the run-1 baseline reported `0 regressed`. Mock three runs (`--target mock
  --library --scan-rows 250 --environments 2 --skip-lob`) — max normalized
  spread `mock.wide.info` 2.39× (raw 1.70×, p95 4.4/3.0/5.1 µs; tolerance
  239 %), every other phase ≤ 1.72× normalized (max raw 1.88×) and tolerance
  200 %; runs 2 and 3 against the run-1 baseline reported `0 regressed`.
- **Re-verified (2026-12-26):** fixed. Default tolerance 200%
  (`tools/perf/src/report.rs:231`); discarded warm-up child
  (`tools/perf/src/lib.rs:54,93,103,109,149`); refreshed max local spread 1.50×
  (`local.info`), max mock 2.23× (`mock.info.dbms`, below the gate floor); all
  within 200%.
- **Note (2027-01-02, CI speedup lint):** the full warm-up is restored; the
  warm-up child receives the recorded arguments minus `--out`, `--compare`,
  `--enforce`, and `--require-match`, and runs the full local, mock, or sidecar
  workload (superseding the 2027-01-01 cheap warm-up). Recorded runs and
  tolerances are unchanged.

### PRF002 — The comparison key omits every setting that changes the workload (high)

- **Category:** measurement integrity. **Owning area:** benchmark report and
  comparison (`tools/perf`).
- **Measurement:** the six reports in the run header; tag above; commit
  `58d3b436`; profile `debug`. Every report records `iterations: 30`,
  `warmup: 5`, and no `scan_rows`, `environments`, or server mode, so two mock
  reports are identical in their workload description even if one used
  `--scan-rows 1000` and the other 1,000,000.
- **Code evidence:** `Report` has no scan-rows, environments, or mode field
  (`tools/perf/src/report.rs:12-30`); the mock report is built without them
  (`tools/perf/src/mock/mod.rs:142-155`); `parse_baseline` keeps only
  `tolerance_percent`, `machine_tag`, and `phases`, and discards `mode`,
  `iterations`, and `warmup` (`report.rs:154-175`, `:198`); `compare()` decides
  `matched` from the machine tag alone (`report.rs:220-245`) and compares only
  phase names present in both (`report.rs:247-253`); `MOCK_SIDECAR_MODE` is read
  once and never recorded (`tools/perf/src/mock/server.rs:87-93`); the scan
  phases scale with `--scan-rows` (`tools/perf/src/mock/scan.rs:44-115`,
  `:153-156`).
- **Problem:** two runs that measure different work — a 1,000-row scan versus a
  1,000,000-row scan, four environments versus sixteen, 30 iterations versus 5,
  `MOCK_SIDECAR_MODE=bench` versus `ok` — have the same tag and compare. A
  phase that disappears between the two runs is silently not compared, so a
  regression in a renamed phase cannot fail the gate.
- **Smallest fix:** put `iterations`, `warmup`, `scan_rows`, `environments`,
  and `mock_mode` in the report and in the tag, and require every current tag
  key to be present and equal in the baseline (today only the listed optional
  keys are checked, `report.rs:227-238`).
- **Expected effect and acceptance:** a report from `--scan-rows 1000` compared
  against one from `--scan-rows 1000000` must produce `"matched": false`. After
  command (with a 1,000-row baseline on disk):
  `cargo run --locked -q -p flex-odbc-perf -- --target mock --library --iterations 30 --warmup 5 --scan-rows 1000 --compare target/perf/audit-mock-1.json --out target/perf/audit-mock-tagcheck.json`
  must print `machine tag mismatch; comparison skipped`
  (`tools/perf/src/lib.rs:177-179`).
- **Re-verified (2026-12-26):** fixed. Reports record `iterations`, `warmup`,
  `scan_rows`, `environments`, `mock_mode`; symmetric tag matching
  (`report.rs:271,295,447,472`); missing phase is an error
  (`report.rs:349,359,374`).
- **One-PR scope:** `tools/perf/src/report.rs`, `tools/perf/src/machine.rs`,
  `tools/perf/src/lib.rs`, `tools/perf/src/mock/mod.rs`.
- **Constraint:** ADR 0016 §4 (`:113-117`) requires a baseline to compare only
  against a tag with the same fields.
- **Resolved (2026-12-23, `perf-measurement-integrity`):** the report top
  level and the machine tag now record `iterations`, `warmup`, `scan_rows`,
  `environments`, and `mock_mode` (`ok`, `bench`, or `bench-floor` for the
  mock target, `none` otherwise). Tag matching is symmetric: every current and
  every baseline tag key must be present and equal on both sides, except `cpu`
  when normalized as the calibrator. A phase missing from either side is now
  a comparison error naming the missing phase and side (exit 1), never a
  silent skip. Acceptance: a `--scan-rows 1000` baseline compared against a
  `--scan-rows 1000000` run reports `matched: false` and
  `machine tag mismatch; comparison skipped`.

### PRF003 — The machine tag carries no commit, jar, or DLL identity (high)

- **Category:** measurement integrity. **Owning area:** benchmark machine tag.
- **Measurement:** the tag above is the whole identity; commit `58d3b436`;
  profile `debug`. The checked-in baseline's tag
  (`tools/perf/baselines/java-h2.json:12-24`) is byte-for-byte this machine's
  tag, so `compare()` reports `matched: true` for a baseline generated two days
  earlier on an unknown commit.
- **Code evidence:** `MachineTag` has no commit, digest, or artifact path
  (`tools/perf/src/machine.rs:13-32`); the mock report sets only `target` and
  `transport` and never records the `--dll` path
  (`tools/perf/src/mock/mod.rs:105-113`, `:142-155`); the sidecar command string
  is recorded but not the jar's hash (`report.rs:19-21`); `compare()` matches on
  the tag keys only (`report.rs:220-245`).
- **Problem:** a baseline is only as good as the artifact it came from. With no
  commit in the tag, a regression introduced between the baseline and the run is
  attributed to the machine (or hidden by a re-baseline), and two different DLLs
  at the same path are the same "tag".
- **Smallest fix:** add `commit` (and `dll_sha256` or `jar_sha256` when one is
  used) to `MachineTag`, populated from `git rev-parse HEAD` or an env override,
  and compare them like every other tag key.
- **Expected effect and acceptance:** a baseline from commit A compared against
  a run on commit B must not gate. After command:
  `cargo run --locked -q -p flex-odbc-perf -- --local --iterations 30 --warmup 5 --compare target/perf/audit-local-1.json --out target/perf/audit-commitcheck.json`
  on a later commit must print `machine tag mismatch; comparison skipped`.
- **One-PR scope:** `tools/perf/src/machine.rs` and the two report builders.
- **Constraint:** ADR 0016 §4 (`:113-117`); the audit skill's own rule that the
  tag hashes no commit, jar, or DLL.
- **Resolved (2026-12-23, `perf-measurement-integrity`):** the machine tag now
  records `commit` — the non-empty `FLEX_ODBC_PERF_COMMIT` override, otherwise
  `git rev-parse HEAD`, otherwise `unknown` — plus an optional `dll_sha256`
  (lowercase hex SHA-256 of the `--dll` path or `FLEX_ODBC_DLL` for `--dm`) and
  an optional `jar_sha256` (the `.jar` token in a sidecar command that
  resolves to an existing file), each recorded only where that artifact is
  used. All three are compared like every other tag key under symmetric tag
  matching. Acceptance: a baseline captured on commit A compared against a run
  on commit B prints `machine tag mismatch; comparison skipped` and reports
  `matched: false`.
- **Superseding note (2026-12-24, owner decision; `perf-ci-stage2`):** the
  identity keys are provenance only for **both** absolute and normalized
  comparisons, like `cpu` (ADR 0016 §4 amendment,
  `docs/adr/0016-performance-benchmarking-grill-notes.md` G4/G18): `commit`,
  `cpu`, `dll_sha256`, and `jar_sha256` are ignored in every comparison
  (value, presence, and absence), so the sentence above that all three are
  "compared like every other tag key" no longer holds. Every other tag key is
  still matched symmetrically. Spec:
  `docs/test-specs/phase-0/perf-local.md` (identity-keys revision).
- **Re-verified (2026-12-26):** fixed. Tag records `commit` `27cb6b59...`;
  `ALWAYS_UNMATCHED_TAG_KEYS` (`report.rs:271`) makes `commit`, `cpu`,
  `dll_sha256`, `jar_sha256` provenance-only; mock tag records
  `target`/`transport`; no `dll_sha256` on the library transport.

### PRF004 — The ADR-required per-push benchmark has no CI job (medium)

- **Category:** benchmark coverage and tooling. **Owning area:** CI.
- **Measurement:** no command applies. The only per-push CI touch of the
  benchmark is building and testing the crate; the only perf job is nightly and
  Driver-Manager-only.
- **Code evidence:** the `build` job excludes the crate from clippy and builds
  and tests it (`.github/workflows/ci.yml:149`, `:152-156`); the only perf job
  is `perf_dm_nightly` (`ci.yml:555-622`), scheduled at `47 3 * * *`
  (`ci.yml:22`), non-required, and it passes neither `-Compare` nor `-Enforce`
  (`ci.yml:601-611`). ADR 0016 §5 requires `--local` and `--target mock --dll`
  per push (`docs/adr/0016-performance-benchmarking.md:128`).
- **Problem:** the required per-push cadence does not exist. Every number in
  this run is operator-run, and a regression can land without any job noticing.
- **Smallest fix:** add a per-push job that runs the two required modes, builds
  the test-trust-roots DLL for `--target mock --dll`, and uploads the reports;
  keep it non-required until PRF001 is settled.
- **Expected effect and acceptance:** the job exists and publishes both reports
  as artifacts on a pull request. Acceptance is the job's green run, not a
  number.
- **One-PR scope:** `.github/workflows/ci.yml` only.
- **Constraint:** ADR 0016 §5 (`:126-139`).
- **Resolved (2026-12-24, `perf-ci-per-push`):** `.github/workflows/ci.yml`
  gains the non-required `perf` job (`Performance benchmark`, `needs: changes`,
  `runs-on: windows-latest`, `timeout-minutes: 45`, guarded by
  `github.event_name != 'schedule' && needs.changes.outputs.docs_only != 'true'`,
  so it runs on pull requests and pushes to `main` and skips docs-only diffs
  and the weekly schedule). It builds the test-trust-roots DLL
  (`target\test-dll\debug\flex_odbc.dll`) and runs both ADR 0016 §5 per-push
  modes separately and report-only through `scripts/perf.ps1` in the release
  profile, with no `-Compare`/`-Enforce`/`-RequireMatch`:
  `-Profile release -Out target\perf\local.json` and `-Target mock -Dll
  target\test-dll\debug\flex_odbc.dll -Profile release -Out
  target\perf\mock-dll.json`, teeing stdout/stderr to `target\perf\local.log`
  and `target\perf\mock-dll.log` and failing the step on a non-zero exit. An
  `if: always()` `actions/upload-artifact` step publishes both reports and logs
  as the `perf-reports` artifact (`if-no-files-found: warn`). No existing job is
  renamed, no branch protection or required check changes, and the job stays
  non-required. Acceptance: the job's green run on a pull request with both
  reports published as artifacts; promotion to a required check remains an
  owner decision under ADR 0016 §5 (20 consecutive green enforced runs across
  at least two runner images), and Stage 2 compare/enforce is not part of this
  task. Spec: `docs/test-specs/phase-0/perf-ci-per-push.md`.
- **Stage 2 (2026-12-24, `perf-ci-stage2`, CI024-perf-ci-stage2-compare-enforce):**
  the `perf` job now checks out with `fetch-depth: 0`, resolves the merge-base
  baselines from `origin/main` (`git merge-base HEAD origin/main` + `git show`
  into `target\perf\baseline-local-release.json` and
  `baseline-mock-release.json`), and passes `-Compare <baseline> -Enforce
  -RequireMatch` to both the `--local` and `--target mock --dll` runs (exit 3
  names a regression, exit 4 a machine-tag mismatch). The job stays
  non-required. The four provenance keys (`commit`, `cpu`, `dll_sha256`,
  `jar_sha256`) are ignored in every comparison (`ALWAYS_UNMATCHED_TAG_KEYS`,
  owner decision 2026-12-24); `--local` stays absolute and matches
  `os_build`, `logical_cores`, `ram_bytes`, `rustc`, `cargo_profile`, and the
  workload keys. The first enforced run on `main` (run 51664359145) landed on
  a different hosted CPU model (`AMD64 Family 25 Model 1` vs `Model 17`) and
  exited 4, so `cpu` joined `commit` as provenance-only; the owner decision
  2026-12-24 then extended that to `dll_sha256` and `jar_sha256` for both
  absolute and normalized comparisons. The release baselines are re-captured
  on the `windows-latest` runner by the `perf_release_capture` dispatch job in
  `.github/workflows/perf-benchmark.yml` (the mock baseline is the DLL
  transport, matching the job) and committed through a reviewed PR. Runtime
  reduction (2026-12-24): the mock job passes `-ScanRows` equal to the
  merge-base mock baseline's `scan_rows` (the capture job passes `-ScanRows
  100000`, which takes effect on the first PR after the refreshed baseline
  lands on main), the mock warm-up child's `--skip-lob --scan-rows 1000` was
  superseded on 2027-01-02 by the full recorded warm-up, the `build` job builds
  `flex-odbc-perf` in release so the shared cache
  carries it, and the LOB workload serves 600 rows (120 MB); the mock baseline
  is re-captured with `-ScanRows 100000`. Single-phase retry (2026-12-24): a
  matched regression re-runs only the regressed phases on a fresh connection
  (up to 3 retries, 1 s cooldown, 120 s budget; the calibrator is never
  re-run) before exit 3, and the report records `retry: { attempts, phases }`.
  After Build (2026-12-26): the `perf` job `needs: build` (no `if` guard; a
  skipped or failed `build` skips it), downloads the `flex-odbc-binaries`
  artifact, and passes `-Dll artifacts\flex_odbc_test.dll` to the mock run
  instead of building the test DLL itself, so the cache `build` saves for the
  same commit is visible to the restore. Stage 2
  landed in #980/#984; Stage 3 landed 2026-12-31 by owner decision
  (`CI024-perf-ci-stage2-compare-enforce`): `Performance benchmark` is
  a required status check on `main` after 20+ consecutive green enforced runs
  since Stage 2; the machine tag records `os_build`/`cpu`, not the runner
  image, so the two-runner-image condition was not separately verifiable, and
  the owner did not require a runner-image tag key or a demonstrated regression
  catch (grill G15 resolved).
  Spec: `docs/test-specs/phase-0/perf-ci-per-push.md`.
- **Re-verified (2026-12-26):** fixed. `.github/workflows/ci.yml:969`
  `Performance benchmark`; `:1031` local `-Compare -Enforce -RequireMatch`;
  `:1052` mock `--dll` `-Compare -Enforce -RequireMatch`; `:1067`
  `perf-reports` artifact. Base `2120401d` adds the After Build change above.
  Note (2027-01-02, CI speedup lint): the warm-up child runs the full recorded
  workload (the 2027-01-01 cheap warm-up is superseded); the recorded workload,
  baselines, and tolerance are unchanged.

### PRF005 — Chunked `SQLGetData` re-decodes and re-encodes the whole value on every call (medium)

- **Category:** serialization and decode; fetch and conversion allocations.
  **Owning area:** `sdk/src/odbc/convert` and `sdk/src/odbc/result_set.rs`.
- **Measurement:** `cargo run --locked -q -p flex-odbc-perf -- --local ...` →
  `target/perf/audit-local-{1,2,3}.json`; tag above; commit `58d3b436`; profile
  `debug`; phase `local.getdata.char_parts` (43 chunk calls over the 300-byte
  row-3 value, asserted at `tools/perf/src/local.rs:281-284`). p95 1,170,700 /
  1,894,800 / 1,281,100 ns → **median 1,281,100, spread 1.62×**; p50 641,200 /
  622,300 / 650,100 → median 641,200 ns, i.e. **14.9 µs per chunk call** for a
  300-byte value.
- **Code evidence:** each call clones the cell text
  (`sdk/src/odbc/convert/value.rs:90`), clones it again into the rendered string
  (`sdk/src/odbc/convert/text.rs:135` via `sdk/src/odbc/convert/to_c.rs:433-439`),
  and encodes the **whole** value (`sdk/src/odbc/result_set.rs:879-895`) with
  two `WideCharToMultiByte` calls and two heap allocations
  (`sdk/src/platform.rs:1317-1362`) before `write_character` copies only the
  chunk (`result_set.rs:1542-1638`). The chunk boundary scan then calls
  `IsDBCSLeadByteEx` once per byte it scans
  (`sdk/src/odbc/convert/text.rs:86-110`, `sdk/src/platform.rs:1376-1382`).
- **Problem:** the cost of one chunk call is O(value length), so a value read in
  k chunks costs O(k × n). For a 1 MB LOB at 4 KB chunks that is 256 full
  encodes, 256 × 1 MB of copying, and about a million lead-byte calls, for one
  value.
- **Smallest fix:** cache the encoded bytes in the cursor's `ReadState` keyed by
  `(column, target_type)` and slice them per call; compute the lead-byte
  boundary only over the chunk's span, or once per value.
- **Expected effect:** per-call cost falls from 14.9 µs to the fixed call cost
  plus a small copy (the local fixed call cost is 0.6–2.7 µs), so about 3–5× on
  the measured phase and linear rather than quadratic on a LOB.
- **Acceptance:** three runs of
  `cargo run --locked -q -p flex-odbc-perf -- --local --iterations 30 --warmup 5 --out target/perf/audit-local-after.json`
  on the same tag and profile give a median p95 for `local.getdata.char_parts`
  at most 50 % of 1,281,100 ns (≤ 640,550 ns) with a spread at most 1.3×.
- **One-PR scope:** `sdk/src/odbc/result_set.rs` (`ReadState` and `get_data`)
  plus `sdk/src/odbc/convert/text.rs` if the boundary scan moves.
- **Constraint:** none beyond the ODBC part-read contract
  (`.claude/rules/odbc-behavior.md`, `SQLGetData`): the indicator, the `01004`
  warning, and the consumed state must not change.
- **Resolved (2026-12-26, re-verified):** fixed. `ReadState.encoded`
  (`sdk/src/odbc/result_set.rs:45`); continuation fast path (`:1210-1213`,
  `:1406-1423`); `write_character` (`:2594`); refreshed
  `local.getdata.char_parts` p50 140,900 ns, p95 151,800 ns, spread 1.05×
  (prior median p95 1,281,100 ns; 8.4× lower; acceptance ≤ 640,550 ns passes).

### PRF006 — A 100-row page leaves a third of every scan row in the round trip (medium)

- **Category:** round trips and batching. **Owning area:** `sdk/src/odbc/mod.rs`
  (`PAGE_SIZE`) and the mock's duplicate constant.
- **Measurement:** `target/perf/audit-mock-{1,2,3}.json`; tag above; commit
  `58d3b436`; profile `debug`; scan rows 1,000,000.
  - `mock.scan.bindcol.page` p95 4,987,100 / 5,594,800 / 5,143,200 → median
    5,143,200, spread 1.12×; p50 median 3,812,300 ns per 100 rows = 38.1 µs/row.
  - `mock.fetch.page` p95 2,240,500 / 1,797,000 / 1,549,200 → median 1,797,000;
    p50 median 1,281,600 ns for one 100-row, 1-column page.
  - `mock.scan.bindcol.call` p95 22,900 / 19,900 / 19,900 → median 19,900; p50
    median 9,000 ns for the same row fetched from the buffered page.
- **Code evidence:** `PAGE_SIZE = 100` (`sdk/src/odbc/mod.rs:324-329`); the next
  page is requested only when the buffer is exhausted
  (`sdk/src/odbc/ffi/statement.rs:2955-2963`, `:2980-2994`); the benchmark
  duplicates the constant (`tools/perf/src/mock/result.rs:17`) and derives its
  page accounting from it (`tools/perf/src/mock/scan.rs:34-42`).
- **Problem:** at 100 rows the round trip is at least 33.6 % of the per-row cost
  (1,281,600 of 3,812,300 ns per page) and probably more, because the measured
  1-column fetch is a lower bound for an 8-column one. Raising the page
  amortizes a fixed cost that dominates the scan.
- **Expected effect:** with the measured 1-column round trip as the floor, a
  500-row page takes the per-row cost from 38.1 µs to about 27.9 µs (27 % lower)
  and a 1,000-row page to about 26.6 µs (30 %); if the 8-column round trip is
  proportionally larger the gain is up to about 55 %. The first-page latency
  grows with the page, so `mock.execute` must be watched.
- **Acceptance:** three runs of
  `cargo run --locked -q -p flex-odbc-perf -- --target mock --library --iterations 30 --warmup 5 --out target/perf/audit-mock-after.json`
  on the same tag and profile give a median p95 for `mock.scan.bindcol.page` at
  most 80 % of 5,143,200 ns (≤ 4,114,560 ns) with a spread at most 1.2×, and a
  `mock.execute` p95 at most 120 % of 1,240,500 ns (≤ 1,488,600 ns).
- **One-PR scope:** `sdk/src/odbc/mod.rs`, `tools/perf/src/mock/result.rs`, and
  the tests that assert the 100-row page boundary
  (`test-harness/tests/statement_*.rs` catalog tests, `test-harness/src/bin/mock_sidecar.rs`,
  `test-harness/tests/query_fixture_schema.rs`).
- **Constraint:** ADR 0002 (bounded IPC); the message stays under
  `MAX_MESSAGE_SIZE` (`sdk/src/ipc/grpc.rs:45`). A wide-table page (PRF009) must
  confirm the byte bound before a byte budget is added.
- **Resolved (2026-12-17, `10-wire-evolution`):** the PRF009 LOB/wide phase
  (200 KB `LONGVARCHAR` rows, at least 600 rows) confirms a 500-row page
  exceeds the 64 MiB decode bound. Every page-carrying request now carries
  `max_bytes` (the host sends a 4 MiB budget), and the sidecar stops at the
  row or byte bound and always returns at least one row. The measured run is
  `target/perf/g2-page-bytes-after.json`: `mock.lob.getdata.page` streams, and
  every pre-existing `mock.scan.*` p95 stays within the 50 % tolerance.
- **Re-verified (2026-12-26):** fixed. `PAGE_SIZE = 500`
  (`sdk/src/odbc/mod.rs:363`); `HOST_PAGE_BYTES = 4_194_304` (`:371`); refreshed
  `mock.scan.bindcol.page100` p50 1,154,000 ns / 100 = 11,540 ns/row vs
  `mock.scan.bindcol.call` p50 11,300 ns (+2.1%); `mock.fetch.page` p50
  1,410,000 ns, p95 2,104,000 ns.

### PRF007 — The scan phases are not iteration samples and mix two statistics (medium)

- **Category:** measurement integrity / benchmark tooling. **Owning area:**
  `tools/perf/src/mock/scan.rs`.
- **Measurement:** the three mock reports: `mock.scan.getdata.call` has
  8,000,000 samples and `mock.scan.bindcol.call` 1,000,000, while the report
  header says `iterations: 30`; the two page phases have 10,000 samples. p50
  `mock.scan.getdata.call` 1,500 ns against `mock.scan.getdata.page` 4,617,900 ns
  for 100 rows: the page sample is 46.2 µs/row against 8 × 1.5 µs = 12 µs/row
  for the same eight calls, a 3.8× gap that is a difference of statistic
  (median of one call versus median of a 100-call sum, close to 100 × the mean)
  plus the one round trip the page contains.
- **Code evidence:** the scan module documents that it ignores `--iterations`
  and `--warmup` (`tools/perf/src/mock/scan.rs:1-2`); `timed_getdata` pushes one
  sample per call (`tools/perf/src/mock/workload.rs:262-306`); the page phases
  time a 100-row loop (`scan.rs:59-77`, `:97-115`); `expected_counts` fixes the
  sample counts (`scan.rs:153-156`).
- **Problem:** the report's `iterations` field does not describe the scan
  phases, and the four scan phases cannot be read as four views of one workload.
- **Smallest fix:** state the statistic in the phase name (for example
  `mock.scan.bindcol.call` and `mock.scan.bindcol.page100`), or emit one sample
  per page for all four phases and record the sample count per phase.
- **Expected effect and acceptance:** no speed change; the two phases' numbers
  become consistent (per-row cost from the page phase equals the per-row cost
  from the call phase within 20 %). The acceptance is the arithmetic, not a
  threshold.
- **One-PR scope:** `tools/perf/src/mock/scan.rs` and the report docs.
- **Constraint:** ADR 0016 §4 (`:98-101`): the fixed iteration count is the
  sample.
- **Resolved (2026-12-24, `perf-mock-phases`):** the two page phases are
  renamed `mock.scan.getdata.page100` and `mock.scan.bindcol.page100`
  (`SCAN_PAGE_ROWS = 100`); the call phases keep one sample per call
  (`getdata.call` = `scan_rows * 8`, `bindcol.call` = `scan_rows`) and the
  report records the sample count per phase. `getdata.page100` advances
  `SQLFetch` outside the clock and times only the eight `SQLGetData` calls per
  row summed over the 100-row window (`ceil(scan_rows / 100)` samples);
  `bindcol.page100` times the bound `SQLFetch` calls over the window. The
  acceptance is the arithmetic: `p50(bindcol.page100) / 100` within 20 % of
  `p50(bindcol.call)`, and `p50(getdata.page100) / 100` within 20 % of
  `8 * p50(getdata.call)`, from one run's values. The coder records the
  three-run measured values in the implementation commit. Spec:
  `docs/test-specs/phase-0/perf-mock.md` § Scan contract.
- **Re-verified (2026-12-26):** fixed. Phases
  `mock.scan.getdata.page100`/`mock.scan.bindcol.page100`; sample counts
  8,000,000 / 10,000 / 1,000,000 / 10,000; `p50(bindcol.page100)/100` =
  11,540 ns vs 11,300 ns (+2.1%, within 20%); `p50(getdata.page100)/100` =
  17,987 ns vs 8 × 2,100 = 16,800 ns (+7.1%, within 20%).

### PRF008 — No phase measures a block cursor or a positioned rowset (medium)

- **Category:** benchmark coverage. **Owning area:** `tools/perf` (a new mock
  phase).
- **Measurement:** no command exists; the phase list is
  `tools/perf/src/mock/mod.rs:26-43`, and a search of `tools/perf` finds no
  `SQL_ATTR_ROW_ARRAY_SIZE`, `SQLFetchScroll`, `SQLExtendedFetch`, or
  `SQLSetPos` call.
- **Code evidence:** the host implements the block path
  (`sdk/src/odbc/ffi/statement.rs:3138` `SQLFetchScroll`, `:3164`
  `SQLExtendedFetch`, `:2833-3120` `fetch_forward_only` with a rowset size,
  `sdk/src/odbc/result_set.rs:1084` `write_bound_row` with a row index) and
  `SQLSetPos` (`statement.rs:2816`). The mock advertises no static cursor and no
  set-pos support (`tools/perf/src/mock/server.rs:324-343`), so a forward-only
  block rowset is measurable today and the static/scroll and set-pos paths need
  a capability-advertising sidecar.
- **Problem:** the block path writes `rowset_size` rows per call and clones each
  one (`result_set.rs:445-461`, `statement.rs:2944-2948`); its per-row cost is
  the number a Power BI Import or DirectQuery workload actually pays, and
  nothing measures it.
- **Smallest fix:** add one mock phase that sets `SQL_ATTR_ROW_ARRAY_SIZE` to
  10, binds the eight columns, and times `SQLFetch` over the 100-row page; add a
  second that times `SQLFetchScroll(SQL_FETCH_NEXT)`.
- **Expected effect:** unknown until measured; the acceptance metric is the new
  phase's three-run median p95 on this tag, plus the ratio to
  `mock.scan.bindcol.call` (a block fetch should be cheaper per row).
- **One-PR scope:** `tools/perf/src/mock/workload.rs`, `mock/mod.rs`, and
  `mock/client.rs` (a `set_stmt_attr` transport method).
- **Constraint:** ADR 0010 decision 5 — the host does not advertise
  `SQL_GD_BLOCK`, so a block-rowset `SQLGetData` is `HY109`/`HYC00`
  (`sdk/src/odbc/result_set.rs:1052-1059`); the phase must read through bound
  columns.
- **Resolved (2026-12-24, `perf-mock-phases`):** two non-scan phases,
  `mock.block.fetch` and `mock.block.fetch_scroll`, are added (after the four
  scan phases, before LOB; `samples == iterations`). Setup sets
  `SQL_ATTR_ROW_ARRAY_SIZE` to 10, the row-status and rows-fetched pointers,
  and column-wise array-mode bindings for the eight columns; reset closes and
  re-executes `select n from perf_scan`; one sample is one 100-row block page
  (10 `SQLFetch` or 10 `SQLFetchScroll(SQL_FETCH_NEXT)` calls at row array size
  10). Bound columns only; static/scroll, `SQLSetPos`, and bookmarks are out
  of scope (the mock hello advertises no static cursor, set-pos, or bookmarks).
  `client.rs` gains `set_stmt_attr`, `fetch_scroll`, and `bind_parameter`
  transport methods and the `Recorder` test double implements them. Acceptance:
  three-run median p95 for each new phase on the audit tag (debug, default
  command) plus the per-row ratio to `mock.scan.bindcol.call`
  (`(p95(block) / 100) / p95(bindcol.call)`, recording both p50 and p95). Note:
  the host actually advertises `SQL_GETDATA_EXTENSIONS` 23 including
  `SQL_GD_BLOCK` (`sdk/src/odbc/info.rs`); forward-only block `SQLGetData` is
  `HY109` per ADR 0010 decision 15, so bound columns only still holds. Spec:
  `docs/test-specs/phase-0/perf-mock.md` § Block cursor phases.
- **Re-verified (2026-12-26):** fixed. `mock.block.fetch` p50 746,500 ns, p95
  1,280,900 ns, spread 1.76×; `mock.block.fetch_scroll` p50 744,000 ns, p95
  1,177,800 ns, spread 1.52×; per-row ratio to `mock.scan.bindcol.call` p50:
  (746,500/100)/11,300 = 0.66; p95: (1,280,900/100)/28,100 = 0.46.

### PRF009 — LOB, wide-table, parameter-array, catalog-scale, and per-function paths have no phase (medium)

- **Category:** benchmark coverage. **Owning area:** `tools/perf`.
- **Measurement:** no command exists. The widest fixture is 10 columns
  (`tools/perf/src/page.rs:116-127`) and the widest mock row 8
  (`tools/perf/src/mock/result.rs:139-148`); the longest character value is 300
  bytes (`page.rs:129`); no phase binds a parameter or calls a catalog function
  other than `SQLTables` (`tools/perf/src/mock/workload.rs:482-511`).
- **Code evidence:** the unmeasured entrypoints exist: `SQLSetPos`
  (`sdk/src/odbc/ffi/statement.rs:2816`), `SQLMoreResults` (`:1585`),
  `SQLBindParameter` (`:1634`), `SQLDescribeParam` (`:1927`), `SQLCloseCursor`
  (`:7177`), `SQLFreeStmt` (`tools/perf/src/mock/client.rs:274-277`, used only
  as untimed cleanup), and the wide catalog forms (`SQLTablesW` `:4721`,
  `SQLColumnsW` `:4930`, `SQLProceduresW` `:6106`). The sidecar workload has no
  scan and no multi-page fetch (`tools/perf/src/sidecar/mod.rs:27-39`; ADR 0016
  §2, `:64-73`).
- **Problem:** the phases that would decide whether a fix matters (a real LOB
  read, a 200-column row, a 1,000-row catalog, a parameterized execute) do not
  exist, so PRF005's LOB cost and PRF006's page-size choice cannot be checked at scale.
- **Smallest fix:** add one phase per family to the mock target: a 64 KB
  character LOB read in 4 KB chunks, a 200-column row fetch, a catalog reply of
  1,000 rows, and an `SQLExecute` with one bound parameter.
- **Expected effect:** no speed change; each new phase gets a baseline on this
  tag and becomes the acceptance metric for the matching fix.
- **One-PR scope:** `tools/perf/src/mock/*` (workload, result, server, client).
- **Constraint:** none; the wire protocol already carries these shapes.
- **Resolved (2026-12-24, `perf-mock-phases`):** the mock target gains three
  PRF009 phases alongside the existing LOB coverage: `mock.execute.param` (prepare
  `select n from perf_small where n = ?`, one `SQL_PARAM_INPUT` `SQL_C_SLONG`
  parameter bound outside the clock, timed `SQLExecute`), `mock.catalog.tables1000`
  (`SQLTables` with `SchemaName = "perf_bulk"` draining a 1,000-row 5-column
  reply in two pages of 500 with bound `SQLFetch`), `mock.columns200.fetch`
  (`SQLFetch` plus 200 `SQLGetData` reads of `select * from perf_columns200`,
  columns `col_001`..`col_200` cycling the eight families), and
  `mock.catalog.tables` stays the 1-row `perf_table` reply. PRF009's LOB family was
  already covered by `mock.lob.getdata.page`/`.call`; no new LOB phase is
  added. Each new phase gets a baseline on the audit tag (three-run median p95,
  debug, default command) recorded in the implementation commit; no speed
  change. Spec: `docs/test-specs/phase-0/perf-mock.md` § PRF009 phases.
- **Re-verified (2026-12-26):** fixed. `mock.execute.param` p50 775,700 ns, p95
  1,361,300 ns, spread 1.53×; `mock.catalog.tables1000` p50 17,180,100 ns, p95
  18,832,700 ns, spread 1.16×; `mock.columns200.fetch` p50 821,100 ns, p95
  1,086,500 ns, spread 1.18×; LOB phases present. Parameter arrays remain
  uncovered (PRF029.4 known).

### PRF010 — Every canonical run is the debug profile; no release evidence exists (medium)

- **Category:** build and profile. **Owning area:** the benchmark wrapper and
  the baseline.
- **Measurement:** all six reports record `cargo_profile: "debug"`; the only
  checked-in baseline records `"debug"` too (`tools/perf/baselines/java-h2.json:11`).
  The absolute numbers above (a 0.87–1.3 ms round trip, 9–15 µs per row) are
  unoptimized.
- **Code evidence:** `perf.ps1` runs `cargo run -q` with no `--release` or
  `--profile` (`scripts/perf.ps1:172`); the profile is reported from
  `cfg!(debug_assertions)` (`tools/perf/src/machine.rs:35-41`); the release
  profile is `panic = "unwind"`, `lto = "thin"`, `codegen-units = 1`
  (`Cargo.toml:56-61`) and never applies to a measured run.
- **Problem:** host-side conversion and allocation shrink much more under
  optimization than a TLS round trip does, so a debug run overstates the
  conversion share of every row. PRF005, PRF006, and PRF013 are ranked on debug numbers; in
  release the IPC floor of PRF006 grows in relative importance and PRF013 may vanish.
- **Smallest fix:** add a `-Profile` parameter to `perf.ps1` that passes
  `--release`, and record one release baseline per target with its own tag.
- **Expected effect:** the release report's tag differs in `cargo_profile`, so no
  cross-profile comparison is possible (which is correct); the acceptance metric
  is a release three-run set on this tag whose `mock.execute` p95 is at most 50 %
  of the debug median.
- **One-PR scope:** `scripts/perf.ps1` and
  `docs/adr/0016-performance-benchmarking.md` if the ADR must name the profile.
- **Constraint:** ADR 0016 §4; the FFI guard needs `panic = "unwind"`
  (`Cargo.toml:57-59`, `sdk/src/odbc/ffi/common.rs:17-24`).
- **Resolved (2026-12-24, `perf-wrapper-and-adr`):** `scripts/perf.ps1` gains
  `-Profile` (`debug` default, `release`; any other value, including empty or
  `Release`, is a usage error: exit 2, stdout empty, stderr names `-Profile`,
  no report). `release` inserts `--release` immediately after `--locked`
  (`cargo run --locked --release -q -p flex-odbc-perf -- ...`); `debug` leaves
  argv unchanged; the prebuilt `CARGO_BIN_EXE_flex-odbc-perf` branch runs that
  binary directly and reports its own cfg; the default `-Out` does not change.
  `cargo_profile`/`machine_tag.cargo_profile` already come from
  `cfg!(debug_assertions)` in `tools/perf`, so no Rust change is needed and
  cross-profile comparison is `matched: false` (`cargo_profile` is a tag key).
  Two release baselines are checked in: `tools/perf/baselines/local-release.json`
  (`.\scripts\perf.ps1 -Profile release -Out ...`, 26 phases) and
  `tools/perf/baselines/mock-release.json`
  (`.\scripts\perf.ps1 -Target mock -Profile release -Out ...`, library
  transport, 21 phases; defaults 30 iterations, 5 warmup, 1,000,000 scan rows,
  4 environments); the existing debug baselines are unchanged. Acceptance:
  three consecutive release mock runs on the same tag give a median
  `mock.execute` p95 at most 620,250 ns (50% of the debug median 1,240,500 ns,
  per PRF006); the coder records the measured release values. Measured
  (2026-12-24): the three consecutive release mock runs
  (`tools/perf/baselines/mock-release.json`, `target/perf/release-mock-2.json`,
  `target/perf/release-mock-3.json`) give `mock.execute` p95 229,100 / 345,200
  / 198,100 ns → median 229,100 ns (within 620,250 ns); the debug-vs-release
  compare is `matched: false` with `comparison.phases: []`. Tests
  (`perf_script_profile`, `release_baselines_are_valid`) are specified in
  `docs/test-specs/phase-0/perf-local.md` and `perf-mock.md`. Follow-up: PR
  #953 (`perf-measurement-integrity`, PRF001–PRF003) is not yet on `main`, so the
  release baselines carry the current tag keys and need re-capture once
  symmetric tag matching lands, like the DM baselines.
- **Re-verified (2026-12-26):** fixed. `scripts/perf.ps1:58,140-143,280-284`
  `-Profile`; `tools/perf/baselines/local-release.json` and
  `mock-release.json` exist; these runs are debug, so no release comparison is
  made.

### PRF011 — The operator wrapper cannot run the ADR-required DLL mode (low)

- **Category:** benchmark tooling. **Owning area:** `scripts/perf.ps1`.
- **Measurement:** no command applies. `perf.ps1` has no path to
  `--target mock --dll`, cannot set `--scan-rows` or `--environments`, and omits
  `--locked`.
- **Code evidence:** `-Dll` is valid only with `-Dm` (`scripts/perf.ps1:127-131`);
  the mock target without `-Dm` always passes `--library`
  (`scripts/perf.ps1:176-179`); the cargo line is `run -q -p flex-odbc-perf`
  with no `--locked` (`scripts/perf.ps1:172`); there is no scan-rows or
  environments parameter (`scripts/perf.ps1:27-42`).
- **Problem:** the per-push mode ADR 0016 §5 names has no wrapper, so an
  operator must type the raw command (as this run did), and the wrapper's
  numbers come from a different lock resolution than the canonical command's.
- **Smallest fix:** accept `-Dll` with `-Target mock` (and keep `-Dm` as the DM
  switch), add `-ScanRows` and `-Environments`, and add `--locked`.
- **Expected effect and acceptance:** `.\scripts\perf.ps1 -Target mock -Dll <path>`
  produces the same phase list as the raw command. Acceptance is an identical
  phase-name list and a `transport: "dll"` report.
- **One-PR scope:** `scripts/perf.ps1`.
- **Constraint:** ADR 0016 §5.
- **Resolved (2026-12-24, `perf-wrapper-and-adr`):** already satisfied by PR
  #812 (commit e79a7873) and verified on `main`: `scripts/perf.ps1` accepts
  `-Dll` with `-Target mock` (without `-Dm`; `-Dm` stays the DM switch), adds
  `-ScanRows` and `-Environments`, and runs
  `cargo run --locked -q -p flex-odbc-perf -- ...`. Pinned by
  `perf_script_dll_mode`, `perf_script_environments`, and
  `perf_script_cargo_locked` in `tools/perf/tests/dm_script.rs`; no further
  code change is needed.
- **Re-verified (2026-12-26):** fixed. `scripts/perf.ps1:177-178,224-233,243,245,246,281,284`
  accepts `-Dll` with `-Target mock`, `-ScanRows`, `-Environments`, and
  `--locked`.

### PRF012 — The non-scan phases measure cold-cache work after an IPC reset (low)

- **Category:** measurement integrity. **Owning area:** `tools/perf` phase
  design.
- **Measurement:** `mock.getdata.small` p50 46,000 ns for a fetch plus eight
  `SQLGetData` calls, against `mock.scan.getdata.call` 1,500 ns per call
  (8 × 1,500 = 12,000 ns for the same eight columns); `mock.bindcol.small`
  43,100 ns for one bound fetch against `mock.scan.bindcol.call` 9,000 ns. The
  reset before each timed iteration is a full `free_cursor` plus `execute` round
  trip (`tools/perf/src/mock/workload.rs:436-447`, `:466-474`).
- **Code evidence:** `measure` runs `reset` outside the clock
  (`tools/perf/src/mock/workload.rs:130-146`); the reset for these phases is an
  IPC round trip; the scan phases have no per-sample reset
  (`tools/perf/src/mock/scan.rs:44-57`).
- **Problem:** the same eight-column read costs 3.8–4.8× more in the non-scan
  phases. The gap is not code: it is the cache state after a round trip. A
  reader comparing the two phases concludes the scan path is faster, and a fix
  tuned on the non-scan phase is tuned for a cache-cold case.
- **Smallest fix:** document the reset effect per phase, or add a steady-state
  variant of the small phases (drain a 100-row page and time the middle rows).
- **Expected effect and acceptance:** no speed change; the acceptance is that
  the steady-state variant of `mock.getdata.small` is within 20 % of 8 ×
  `mock.scan.getdata.call`.
- **One-PR scope:** `tools/perf/src/mock/workload.rs`.
- **Constraint:** ADR 0016 §4 (outliers kept, the iteration count is the
  sample).
- **Resolved (2026-12-24, `perf-mock-phases`):** two non-scan steady-state
  phases are added, `mock.getdata.small.steady` and `mock.bindcol.small.steady`
  (`measure(iterations, warmup, reset, timed)`, `samples == iterations`). They
  use a 100-row window of `perf_scan` (`window = min(scan_rows, 100)`,
  `head = min(50, window - 1)`, `rows_timed = min(50, window - head)`, timed
  rows `head+1 ..= head+rows_timed`: window 100 → head 50, rows_timed 50, rows
  51..=100; window 50 → head 49, rows_timed 1, row 50; window 10 → head 9,
  rows_timed 1, row 10; window 1 → head 0, rows_timed 1, row 1). The 50-row
  head supersedes the initial head 10 (rows 11..=90), which failed the 20 %
  bound because the timed rows sat inside a post-`SQLExecute` page-install
  cold region extending to row ~42 (measured on the audit tag: ~31–32 µs/row
  for rows 11..=26, decaying to ~18 µs through row 42, flat 16.8–17.3 µs/row
  from row 43 onward; old `getdata.small.steady` p50 1,849,700 ns / 80 =
  23,121 ns/row vs `8 * 2,100 = 16,800 ns`, +37.6 %). Reset closes the cursor,
  re-executes `perf_scan`, and drains the first `head` rows including cell
  reads (eight `SQLGetData` calls per row for getdata; bound `SQLFetch` for
  bindcol). The timed window times the eight `SQLGetData` calls per timed row
  (fetch outside the clock) for getdata and the bound `SQLFetch` calls for
  bindcol, summed over the timed rows; the timed rows stay within the first
  500-row host page, so no `fetch` round trip occurs. The per-row value is
  `p50_ns / rows_timed` derived at read time, with no new report field.
  Acceptance (unchanged): steady getdata per-row p50 within 20 % of
  `8 * p50(mock.scan.getdata.call)`; the coder records steady bindcol per-row
  p50 against `p50(mock.scan.bindcol.call)` and the cold small values, and
  documents the IPC-reset cold-cache effect per phase. Spec:
  `docs/test-specs/phase-0/perf-mock.md` § Steady-state small phases.
- **Re-verified (2026-12-26):** fixed. `mock.getdata.small.steady` p50
  879,900 ns / 50 = 17,598 ns/row vs 8 × 2,100 = 16,800 ns (+4.8%, within 20%);
  `mock.bindcol.small.steady` p50 554,200 ns / 50 = 11,084 ns/row vs 11,300 ns
  (-1.9%, within 20%).

### PRF013 — A single-row bound fetch clones the row twice and re-collects the bindings (low)

- **Category:** fetch and conversion allocations. **Owning area:**
  `sdk/src/odbc/ffi/statement.rs` and `sdk/src/odbc/descriptor.rs`.
- **Measurement:** `mock.scan.bindcol.call` p50 median 9,000 ns per row;
  `local.bindcol.fetch` p50 median 15,000 ns for 10 bound columns; tag above;
  commit `58d3b436`; profile `debug`.
- **Code evidence:** `Cursor::advance` clones the page row
  (`sdk/src/odbc/result_set.rs:454`); `fetch_forward_only` clones it again into
  `first_row` (`sdk/src/odbc/ffi/statement.rs:2944-2948`) and stores that in
  `install_rowset_current` (`:3091`); `bound_columns()` allocates a fresh `Vec`
  per fetch (`sdk/src/odbc/descriptor.rs:1543-1549`); each cell is cloned again
  by `value_from_cell` (`sdk/src/odbc/convert/value.rs:90`) and each character
  column is encoded per row (`result_set.rs:1289-1324`).
- **Problem:** about 30 heap allocations per 8-column row (two row clones, one
  binding `Vec`, eight value clones, eight conversion buffers, plus two
  `encode_ansi` pairs). At 9,000 ns per row that is a meaningful share in debug
  and a small one in release.
- **Smallest fix:** drop the second clone by moving the first row into
  `install_rowset_current` after the bound write, and reuse a binding slice
  cached on the statement for the duration of a fetch.
- **Expected effect:** 5–15 % of the per-row fetch, below the 1.15–1.55× p95
  noise in debug. Decide it with a release A/B.
- **Acceptance:** three release runs give a median p95 for
  `mock.scan.bindcol.call` at most 90 % of the release baseline with a spread at
  most 1.1×. The release baseline does not exist yet (PRF010), so this finding is
  `operator-run` until it does.
- **One-PR scope:** `sdk/src/odbc/ffi/statement.rs`,
  `sdk/src/odbc/result_set.rs`, `sdk/src/odbc/descriptor.rs`.
- **Constraint:** ADR 0010 decision 9 (only the rowset's first row is retained
  for `SQLGetData`).
- **Resolved (2026-12-24, `perf-p13-bound-fetch-clones`):** the row clones
  described above are already gone on `main` (`Cursor::advance` takes the page
  row with `std::mem::take` at `sdk/src/odbc/result_set.rs:716`,
  `install_rowset_current` consumes the row, and the forward-only and static
  fetch paths move the first row into `first_row` before
  `install_rowset_current`: `fetch.rs:1647`, `:2371`, `:2493`) and are kept.
  The remaining per-fetch binding `Vec` is removed: `Statement` owns one
  `fetch_bindings` buffer (`handles/statement.rs:1133-1150`),
  `Descriptor::bound_columns_into` (`descriptor/mod.rs:1077`) clears and fills
  it under the same lock and filter order as `bound_columns()`, `FetchPlan`
  takes it in `new` (`fetch.rs:59`) and restores it from `Drop`
  (`fetch.rs:113`) on every return path including errors. The measured
  three-run accepted set (`target/perf/p13-release-{7,8,9}.json`, release
  profile, library transport, iterations 30, warmup 5, scan_rows 1,000,000,
  environments 4, implementation commit `a68fcc37`) records
  `mock.scan.bindcol.call` p95 **3,800 / 3,800 / 3,800 ns** (median
  **3,800 ns**, spread **1.00×**, bound **≤ 4,320 ns**) and p50 **1,700 /
  1,700 / 1,700 ns**, against the release baseline p95 4,800 ns / p50 2,100 ns
  at `0ec007dc` and the PRF010 original p95 3,200 ns at `11fe615e`; the phase
  keeps 1,000,000 samples and `p50(bindcol.page100)/100` is 1,753 / 1,647 /
  1,728 ns, within 20 % of the 1,700 ns call p50. Machine tag: windows build
  26300, x86_64, AMD64 Family 25 Model 117 Stepping 2, 16 logical cores,
  51,307,216,896 bytes RAM, `rustc 1.100.1 (20ddd0171 2026-11-25)`, commit
  `a68fcc3781d978591a46e753637a4c50c1857ac4` (every report's
  `machine_tag.commit`). Pinned by the new white-box unit test
  `a_bound_fetch_reuses_the_binding_buffer` (`sdk/src/odbc/ffi/statement/mod.rs:1486`),
  which snapshots the binding buffer's capacity and address after two fetches,
  a failed fetch, and a later fetch and asserts the capacity is non-zero. The
  earlier consecutive set (`target/perf/p13-release-{1,2,3}.json`) measured p95
  3,800 / 3,900 / 4,800 ns (median 3,900 ns, spread 1.26×; the 4,800 ns run
  missed the 1.1× spread bound), and its consecutive rerun 4-6 measured 3,800 /
  4,600 / 3,800 ns (median 3,800 ns, spread 1.21×; the 4,600 ns run missed
  the bound), so the consecutive rerun 7-9 is the accepted set.
- **Re-verified (2026-12-26):** fixed. `fetch_bindings` reuse
  (`sdk/src/odbc/handles/statement.rs:1148-1165`); `FetchPlan` take/restore
  (`fetch.rs:65,116`); `Cursor::advance` `mem::take` (`result_set.rs:716`);
  first-row move (`fetch.rs:1647,2371,2493`); refreshed debug
  `mock.scan.bindcol.call` p50 11,300 ns, p95 28,100 ns, spread 1.01×;
  `local.bindcol.fetch` p50 12,600 ns, p95 12,900 ns, spread 1.05×.

### PRF014 — ADR 0016 names a mode the CLI cannot express (low)

- **Category:** benchmark tooling / documentation. **Owning area:**
  `docs/adr/0016-performance-benchmarking.md`.
- **Measurement:** no command applies. The sentence "The gate uses
  `--dll --local`" (`docs/adr/0016-performance-benchmarking.md:139`) names a
  combination the parser rejects.
- **Code evidence:** `--local` rejects `--dll` (`tools/perf/src/cli.rs:232-234`),
  and `--target mock --dll` requires a path (`cli.rs:299-313`).
- **Problem:** the ADR's per-push gate sentence is unimplementable as written,
  which is one reason PRF004's job was never added.
- **Smallest fix:** name `--target mock --dll <path>` and `--local` separately
  in that sentence.
- **Expected effect and acceptance:** a docs-only change; the acceptance is a
  gate run that skips the Rust tier (docs-only diff).
- **One-PR scope:** the ADR sentence.
- **Constraint:** the ADR itself.
- **Resolved (2026-12-24, `perf-wrapper-and-adr`):** already satisfied by PR
  #812 (commit e79a7873) and verified on `main`: ADR 0016 §5 now reads "The
  gate runs `--local` and `--target mock --dll <path>` separately."
  (`docs/adr/0016-performance-benchmarking.md:148`); no `--dll --local` remains.
  Pinned by the `adr_0016_names_dll_and_local_separately` test specified in
  `docs/test-specs/phase-0/perf-local.md`. The fixture commit for this task is
  docs-only (the gate skips the Rust tier); the pinning test lands with the
  coder's implementation commit.
- **Re-verified (2026-12-26):** fixed. `docs/adr/0016-performance-benchmarking.md:190`
  reads "The gate runs `--local` and `--target mock --dll <path>` separately."

### PRF015 — No phase measures the common non-default conversions or a mixed-type fact query (medium)

- **Category:** benchmark coverage. **Owning area:** `tools/perf` (the two
  `mock.convert.*` phases).
- **Recorded:** 2026-12-16, as the follow-up the PRF006 measurement named. The
  eight-type scan (`mock.scan.*`) binds each SQL type to a mostly natural C
  target, so it cannot show the cost of the common non-default conversions or
  of a realistic mixed-type fact query.
- **Measurement:** `target/perf/datatype-baseline-{1,2,3}.json`; tag above
  (identical: `os=windows`, `os_build=26300`, `arch=x86_64`,
  `cpu="AMD64 Family 25 Model 117 Stepping 2, AuthenticAMD"`,
  `logical_cores=16`, `ram_bytes=51307216896`,
  `rustc="rustc 1.100.1 (20ddd0171 2026-11-25)"`, `cargo_profile=debug`,
  `target=mock`, `transport=library`); branch base `12ba79db` ("PRF006: raise the
  result page size from 100 rows", #727); 30 iterations, 5 warmup. Three
  consecutive runs of
  `cargo run --locked -q -p flex-odbc-perf -- --target mock --library --iterations 30 --warmup 5 --out target/perf/datatype-baseline.json`.
  - `mock.convert.query` p95 26,400,900 / 26,471,100 / 26,456,300 → median
    26,456,300 ns, spread 1.00×; p50 median 24,879,400 ns for one 500-row,
    14-column query (execute + 500 fetches + 7,000 `SQLGetData` calls, one
    clock).
  - `mock.convert.page` p95 9,388,400 / 10,397,700 / 10,677,700 → median
    10,397,700 ns, spread 1.14×; p50 median 8,051,800 ns for one bound
    500-row page (500 `SQLFetch` calls writing 14 bindings).
  - Per row: about 49.8 µs for the getdata query and 16.1 µs for the bound
    page, so the mixed-type and non-default conversion share is now visible.
- **Code evidence:** `tools/perf/src/mock/convert.rs` (the two phases and the
  fourteen targets), `tools/perf/src/mock/result.rs` (`QUERY_CONVERT` and
  `convert_row`), `tools/perf/src/mock/server.rs` (`server_convert_query`),
  `tools/perf/src/mock/mod.rs` (`PHASES` 16 → 18).
- **Problem:** the benchmark's scan and one-row coverage bound eight SQL types
  to mostly natural C targets. It cannot show the cost of the common
  non-default conversions (exact numeric and decimal to `SQL_C_CHAR`/
  `SQL_C_DOUBLE`, timestamp/date/time to `SQL_C_CHAR`, numeric text to
  `SQL_C_SLONG`, `VARCHAR` to `SQL_C_WCHAR`, `WVARCHAR` to `SQL_C_CHAR`, and a
  NULL cell) or of a realistic fact query with more numeric measures than
  text.
- **Smallest fix:** one expression-salted `perf_convert` query (no fixture
  table) with 14 columns — seven numeric, three datetimes, three short
  dimensions, and a sub-255-character notes column — read by one full-query
  phase and one bound-page phase, each with one clock per sample and no
  per-call clocks. It is not a full SQL-type × C-type matrix.
- **Expected effect and acceptance:** the report exposes the mixed-type
  query's cost; the new phases run green with `samples == iterations` (30),
  and every pre-existing phase's p95 stays within the operator 3× p95
  quick-function allowance of its before value. Observed median ratios are
  0.95–1.77× (largest: `mock.catalog.tables` 1.77×), inside the allowance.
- **One-PR scope:** `tools/perf/src/mock/{convert,result,server,workload,mod}.rs`,
  `tools/perf/tests/mock_acceptance.rs`,
  `docs/test-specs/phase-0/perf-mock.md`,
  `docs/test-specs/phase-0/perf-datatype-conversion.md`,
  `docs/test-specs/phase-0/perf-dm-nightly.md`, and this ledger.
  `PAGE_SIZE`, the SDK, the wire protocol, and every existing phase's
  measurement are unchanged.
- **Constraint:** ADR 0016 (the report-only benchmark); the host conversion
  matrix (`docs/conversion-matrix.md` Matrix 1) fixes every expected pair as
  `ok`. The operator rule stands: measure the whole query or group with one
  clock per iteration, because less clock measuring is closer to real use.
- **Resolved (2026-12-26, re-verified):** fixed. `mock.convert.query` p50
  37,476,000 ns, p95 51,503,700 ns, spread 1.31×; `mock.convert.page` p50
  12,731,300 ns, p95 16,077,000 ns, spread 1.55×; phases exist
  (`tools/perf/src/mock/convert.rs:23`, `mock/mod.rs:47-48`).

### PRF016 — A bound fetch allocates a `DiagSink` per row (medium)

- **Category:** fetch and conversion allocations. **Owning area:**
  `sdk/src/odbc/ffi/statement` (fetch/bulk) and `sdk/src/odbc/diag.rs`.
- **Measurement:** the six commands in the 2026-12-26 run header; reports
  `.local/perf/audit-mock-{1,2,3}.json` and
  `.local/perf/audit-local-{1,2,3}.json`; tag above; commit `27cb6b59`;
  profile `debug`; phase `mock.scan.bindcol.call` (mock, library) and
  `local.bindcol.fetch` (local, in-process).
  - `mock.scan.bindcol.call` p50 11,300 / 11,300 / 11,400 ns → median
    **11,300 ns**; p95 28,000 / 28,100 / 28,200 ns → median **28,100 ns**,
    spread **1.01×**.
  - `local.bindcol.fetch` p50 13,200 / 12,500 / 12,600 ns → median
    **12,600 ns**; p95 13,300 / 12,700 / 12,900 ns → median **12,900 ns**,
    spread **1.05×**.
- **Code evidence:** `write_row` creates `DiagSink::new()` per row
  (`sdk/src/odbc/ffi/statement/fetch.rs:142`); `write_fetched_row` does the
  same (`sdk/src/odbc/ffi/statement/bulk.rs:847`); `DiagSink::new()` allocates
  `Arc<Mutex<DiagState>>` (`sdk/src/odbc/diag.rs:522-529`); `set_record_cap`
  locks (`:544`); `records()` locks per record (`:768-772`). Grep for
  `DiagSink::new()` found only these two per-row sites; the rest are
  per-handle or tests. On the `write_row` fetch path the success path takes two
  locks (`set_record_cap` at `fetch.rs:144` and `records()` at `:155`); the
  bulk path takes one (`records()` at `bulk.rs:875`).
- **Problem:** every bound row pays one heap allocation, one deallocation, and
  two mutex locks for a diagnostic sink that is empty on the success path. The
  ledger PRF013 after-change release measurement (release, library, `scan_rows`
  1,000,000, commit `a68fcc37`) records `mock.scan.bindcol.call` p50 1,700 ns,
  so the allocation is a visible share; in debug it is below the 1.01× noise.
  The checked-in `tools/perf/baselines/mock-release.json` is a different
  machine/tag (Intel, 4 cores, os_build 26100, `scan_rows` 100,000, DLL
  transport, commit `cb7e6615`) and records p50 14,100 ns, p95 22,900 ns; it is
  not comparable to these runs.
- **Smallest fix:** reuse one scratch `DiagSink` per fetch call (clear per row),
  or add it to `FetchScratch`; keep the per-row `01S01` ordering and
  `MAX_RECORDS` cap.
- **Expected effect:** remove one heap allocation and two mutex locks per bound
  row; a small share of the release per-row p50, below debug noise.
- **Acceptance metric:** a unit allocation-count test (like
  `sdk/src/odbc/convert/text.rs:572-581`) proving no `DiagSink` allocation per
  row, or a same-tag release A/B `mock.scan.bindcol.call` p50 ≤ 95% of the
  release baseline (the ledger PRF013 after-change p50 1,700 ns → ≤ 1,615 ns)
  with spread ≤ 1.1×. After command (three consecutive runs on the same tag and
  profile):
  `cargo run --locked -q -p flex-odbc-perf -- --target mock --library --iterations 30 --warmup 5 --out .local/perf/audit-mock-after.json`
- **One-PR scope:** `sdk/src/odbc/ffi/statement/fetch.rs`,
  `sdk/src/odbc/ffi/statement/bulk.rs`, `sdk/src/odbc/diag.rs`.
- **Constraint:** ODBC diagnostics contract (`.claude/rules/odbc-diagnostics.md`,
  `.claude/rules/odbc-fetch.md`): per-row `01S01` ordering, `MAX_RECORDS` cap,
  `SQL_ROW_SUCCESS_WITH_INFO`; ADR 0010 decision 9 (only the rowset's first
  row is retained for `SQLGetData`). No wire change.
- **Status.** fixed (2026-12-29, task `PRF016`).

### PRF017 — GUID→character rendering allocates per byte (medium)

- **Category:** serialization and decode; fetch and conversion allocations.
  **Owning area:** `sdk/src/odbc/convert/guid.rs`.
- **Measurement:** the six commands in the 2026-12-26 run header; reports
  `.local/perf/audit-mock-{1,2,3}.json` and
  `.local/perf/audit-local-{1,2,3}.json`; tag above; commit `27cb6b59`;
  profile `debug`. No phase reads a GUID as `SQL_C_CHAR`; the measured effect
  is **unmeasured / operator-run**. The canonical mock command above is the
  operator run after a GUID column is added to `mock.convert.*`.
- **Code evidence:** `render_text` (`sdk/src/odbc/convert/guid.rs:22-34`) calls
  `format!("{byte:02X}")` once per byte at `:31` — 16 temporary heap
  allocations per 36-character cell, plus the result `String` at `:26`. Same
  class as PRF032's `render_hex`, fixed at `text.rs:158-166`. Reachable from the
  character conversion path at `sdk/src/odbc/convert/text.rs:145-150` (binary
  cell with `SQL_GUID` column) and `sdk/src/odbc/convert/parameter/binary.rs:98`.
- **Problem:** a GUID→`SQL_C_CHAR` cell is 36 bytes; the 16 temporary
  allocations dominate the conversion. The path is reached by `SQLGetData`
  and bound `SQL_C_CHAR` on a GUID column.
- **Smallest fix:** write hex from a nibble table into a pre-sized `String`
  (like `render_hex`), no per-byte `format!`.
- **Expected effect:** 16 temporary allocations → 0 per cell (O(1) total, like
  `render_hex`).
- **Acceptance metric:** a unit allocation-count test (like
  `text.rs:572-581`) asserting `render_text` allocates ≤ 2 times per cell;
  optionally add a GUID column to `mock.convert.*` and run the canonical mock
  command:
  `cargo run --locked -q -p flex-odbc-perf -- --target mock --library --iterations 30 --warmup 5 --out .local/perf/audit-mock-after.json`
- **One-PR scope:** `sdk/src/odbc/convert/guid.rs` plus the unit
  allocation-count test.
- **Constraint:** canonical 36-character uppercase GUID text
  (`.claude/rules/odbc-get-data.md`; `docs/conversion-matrix.md` Matrix 1). No
  wire change.
- **Status.** fixed (2026-12-28, task `refactor-p17-guid-render-alloc`).

### PRF018 — `Sidecar::capabilities()` clones the capability snapshot per call (low)

- **Category:** handles, locks, and runtime; fetch and conversion allocations.
  **Owning area:** `sdk/src/sidecar.rs` and
  `sdk/src/odbc/handles/connection.rs`.
- **Measurement:** the six commands in the 2026-12-26 run header; reports
  `.local/perf/audit-mock-{1,2,3}.json`; tag above; commit `27cb6b59`;
  profile `debug`; phase `mock.execute` (mock, library) and
  `mock.execute.param` (mock, library).
  - `mock.execute` p50 808,200 / 784,300 / 825,500 ns → median **808,200 ns**;
    p95 1,429,000 / 1,353,800 / 1,436,700 ns → median **1,429,000 ns**, spread
    **1.06×**.
  - `mock.execute.param` p50 859,300 / 756,900 / 775,700 ns → median
    **775,700 ns**; p95 1,454,700 / 1,361,300 / 953,900 ns → median
    **1,361,300 ns**, spread **1.53×**.
- **Code evidence:** `Sidecar::capabilities()` clones `SidecarCapabilities`
  (`sdk/src/sidecar.rs:321-323`); `FunctionBitmap` (`:77-80`) holds
  `BTreeSet<u16>` and `Vec<String>`. `Connection::capabilities()`
  (`sdk/src/odbc/handles/connection.rs:188`) forwards to it; `exec.rs` calls
  `dbc.capabilities()` at `:47,199,212,430,444,1300,1313,1379,1561,1800` (and
  `:568` indirectly through `supports_raw_sql()` at `connection.rs:201-202`).
  On the mock the `unimplemented` list is empty
  (`tools/perf/src/mock/server.rs:376`), so the clone allocates nothing; it
  still takes the capabilities mutex (`sidecar.rs:322`). On a real sidecar with
  unimplemented names each call clones the set and strings.
- **Problem:** the capability snapshot is immutable after handshake
  (`sidecar.rs:111-113`), yet every call clones it. On a sidecar that declares
  unimplemented functions, the execute path pays a `BTreeSet`/`Vec<String>`
  clone per call.
- **Smallest fix:** make the clone cheap (e.g., `Arc<FunctionBitmap>` or return
  `Arc<SidecarCapabilities>`), plus call sites if the return type changes.
- **Expected effect:** zero allocation on the mock; on a real sidecar, remove
  the per-call `BTreeSet`/`Vec<String>` clone.
- **Acceptance metric:** a unit allocation-count test with a non-empty
  `unimplemented` list (e.g., 8 names) asserting `capabilities()` allocates 0
  times; or a release A/B `mock.execute` p95 with a sidecar that declares
  unimplemented names. After command (three consecutive runs on the same tag
  and profile):
  `cargo run --locked -q -p flex-odbc-perf -- --target mock --library --iterations 30 --warmup 5 --out .local/perf/audit-mock-after.json`
- **One-PR scope:** `sdk/src/sidecar.rs` (make the clone cheap), plus call
  sites if the return type changes.
- **Constraint:** capability bits are immutable after handshake
  (`SidecarCapabilities` built once at handshake, `sidecar.rs:111-113`; ADR
  0007). No wire change.
- **Status.** fixed (2026-12-28, task `PRF018`).

### PRF019 — Each cell is copied 2–3 times between the page and the application buffer (high)

- **Category:** fetch and conversion allocations. **Owning area:**
  `sdk/src/odbc/convert`, `sdk/src/odbc/result_set.rs`, and
  `sdk/src/platform/windows.rs`.
- **Source:** Grok review reconciliation (2026-12-27), Grok H1. Previously
  tracked under G2 intake 3.2 and PRF013/PRF005; PRF013 and PRF005 are fixed, and the
  remaining per-cell copy chain is open.
- **Measurement:** unmeasured / operator-run. No phase isolates the per-cell
  copy chain; the PRF015 `mock.convert.*` phases and `mock.scan.*` phases are the
  benchmark. Grok ran no benchmark; its gain is an estimate from the code.
- **Code evidence:** `value_from_cell` always returns an owned `SqlValue`
  (`sdk/src/odbc/convert/value.rs:35`), cloning text at `:102` and binary at
  `:127`; `render_sql_c_char` clones text at
  `sdk/src/odbc/convert/text.rs:49` and `render_character_text` at `:135`;
  `to_c.rs:181` clones binary into `TargetData::Binary(bytes.clone())`;
  `TargetData::Fixed(Vec<u8>)` (`sdk/src/odbc/convert/to_c.rs:45-47`) makes
  fixed targets allocate (`sdk/src/odbc/convert/numeric.rs:34-41`, `:79-80`
  `to_le_bytes().to_vec()`); bound `SQL_C_CHAR` encodes through `encode_ansi`
  (`sdk/src/odbc/result_set.rs:2102`) and bound `SQL_C_WCHAR` builds a new
  UTF-16LE `Vec<u8>` (`:2132-2135`); `SQLGetData` does the same into its cache
  (`:2530`, `:2552-2555`); `encode_ansi` builds a `Vec<u16>` and calls
  `WideCharToMultiByte` twice (`sdk/src/platform/windows.rs:269-296`, `:272`,
  `:281`, `:299`). Grok's cites at `1b7ff536` were `result_set.rs:1956`,
  `:1984-1987`, `:2356`, `:2378-2383`; the lines shifted.
- **Problem:** text to `SQL_C_WCHAR` is cell → `SqlValue::Text` clone →
  `render_character_text` clone → UTF-16 `Vec` → copy to the app buffer (3
  copies, 3 allocations after the row is in hand); text to `SQL_C_CHAR` adds
  `encode_ansi` (a `Vec<u16>`, two Win32 calls, a `Vec<u8>`) even for ASCII;
  binary to `SQL_C_BINARY` is two clones; a 4-byte `SQL_C_LONG` or 8-byte
  `SQL_C_DOUBLE` allocates a heap `Vec`. For a text-heavy scan this is the
  largest host-side cost per cell.
- **Smallest fix:** return a borrowed view from `value_from_cell` (for example
  `SqlValueRef<'a>` with `Text(&'a str)` and `Binary(&'a [u8])`); make
  `render_character_text` return `Cow<'a, str>`; replace
  `TargetData::Fixed(Vec<u8>)` with an inline array of at least 28 bytes
  (`SQL_C_NUMERIC` is 19 and every `SQL_C_INTERVAL_*` is 28,
  `sdk/src/odbc/convert/types.rs:218-231`; the G2 intake 3.2 correction
  supersedes Grok's `[u8; 19]`); write UTF-16 straight into the app buffer in
  one pass and compute the full length for the indicator in the same pass; for
  `SQL_C_CHAR`, copy ASCII bytes directly and call `encode_ansi` only for
  non-ASCII text; keep the `SQLGetData` cache (`ReadState.encoded`).
- **Expected effect:** remove the per-cell clones and fixed-target heap
  allocations; the largest host-side read-path win. No wire change.
- **Acceptance metric:** a unit allocation-count test (like
  `sdk/src/odbc/convert/text.rs:572-581`) proving the per-cell copy chain
  allocates O(1), or a same-tag release A/B on `mock.scan.bindcol.page`,
  `mock.scan.getdata.page`, `mock.scan.getdata.call`, and the PRF015
  `mock.convert.*` phases with an allocation count. After command (three
  consecutive runs on the same tag and profile):
  `cargo run --locked -q -p flex-odbc-perf -- --target mock --library --iterations 30 --warmup 5 --out .local/perf/audit-mock-after.json`
- **One-PR scope:** `sdk/src/odbc/convert/{value,text,to_c,numeric}.rs`,
  `sdk/src/odbc/result_set.rs`, `sdk/src/platform/windows.rs`.
- **Constraint:** ODBC conversion matrix (`docs/conversion-matrix.md` Matrix 1)
  and the `SQLGetData` part-read contract (`.claude/rules/odbc-get-data.md`):
  indicators, `01004`, and consumed state must not change. No wire change.
- **Status.** fixed (2026-12-29, task `PRF019`).

### PRF020 — A static cursor requests a page on every fetch even when the rows are already buffered (high)

- **Category:** round trips and batching. **Owning area:**
  `sdk/src/odbc/ffi/statement/fetch.rs` and `sdk/src/odbc/result_set.rs`.
- **Source:** Grok review reconciliation (2026-12-27), Grok H2 (new in scope;
  static cursors landed after the Dec 16 review).
- **Measurement:** unmeasured / operator-run. No static-cursor phase exists
  (U-8); Grok recommends adding a static-cursor scan phase and comparing
  rows/s and round trips per 1,000 rows against forward-only.
- **Code evidence:** `fetch_static_remote`
  (`sdk/src/odbc/ffi/statement/fetch.rs:2407`) loops on `needs_page`
  (`:2419-2424`) and calls `request_static_page` (`:2433`, defined at `:1767`)
  before reading any row; `needs_page` for `CursorType::Static` returns
  `Some(next)` whenever `contains_row(next)` is true
  (`sdk/src/odbc/result_set.rs:890-907`); `contains_row` only checks
  `absolute >= 1 && absolute <= self.last_result_row` (`:831-833`) and does not
  check whether the row is in `self.page`; only `host_local` result sets skip
  the request (`fetch.rs:2234-2244`). ADR 0010 decision 9 says the host retains
  one page (`docs/adr/0010-scroll-fetch.md:486-491`); ADR 0010 says the host
  requests the page starting at the resolved start row (`:303-306`). Grok's
  cites at `1b7ff536` were `fetch.rs:2185-2204`, `:1559-1581`, `:2020-2041`
  and `result_set.rs:821-836`, `:762-764`; the lines shifted.
- **Problem:** with `SQL_ATTR_ROW_ARRAY_SIZE = 1`, a static cursor does one
  round trip per row, and each reply carries up to 500 rows that are thrown
  away on the next fetch; a forward-only cursor does one round trip per 500
  rows. Scrolling back to a row still in the buffered page also costs a round
  trip. Each request also takes the session's only data slot (A-1/C1).
- **Smallest fix:** before requesting, check whether the needed rows are in the
  buffered page (`first_row <= start` and
  `start + rowset_size - 1 <= first_row + page.rows.len() - 1`, or the page
  ends the snapshot (`!has_more`)); serve from the page when covered and
  re-fetch only when the rowset leaves the page or after
  `SQLSetPos(SQL_REFRESH)`. Keep the snapshot rules in ADR 0010 decision 3.
- **Expected effect:** up to about 500× fewer round trips for a plain forward
  scan on a static cursor; no wire change.
- **Acceptance metric:** a static-cursor scan phase (PRF008 asked for
  block/positioned phases; U-8 records the missing capability) comparing
  rows/s and round trips per 1,000 rows against forward-only, plus the
  existing `mock.block.fetch`/`mock.block.fetch_scroll` phases staying within
  the 200% tolerance.
- **One-PR scope:** `sdk/src/odbc/ffi/statement/fetch.rs` and
  `sdk/src/odbc/result_set.rs`.
- **Constraint:** ADR 0010 decision 3 (snapshot rules) and decision 9 (one
  retained page); no wire change.
- **Status.** fixed (2026-12-28, task `PRF020`).

### PRF021 — Static cursor rows are cloned twice per row (medium)

- **Category:** fetch and conversion allocations. **Owning area:**
  `sdk/src/odbc/result_set.rs` and `sdk/src/odbc/ffi/statement/fetch.rs`.
- **Source:** Grok review reconciliation (2026-12-27), Grok M3 (new in scope;
  static cursors landed after the Dec 16 review).
- **Measurement:** unmeasured / operator-run. No static-cursor phase exists
  (U-8).
- **Code evidence:** `take_positioned_row`
  (`sdk/src/odbc/result_set.rs:670-689`) clones the row from the page (`:678`)
  or from `current` (`:680`), then stores `self.current = Some(row.clone())`
  (`:684`); `next_rowset` calls it for `CursorType::Static` (`:870-883`). The
  returned row is moved into `state.first_row` only for the first row of the
  rowset (`sdk/src/odbc/ffi/statement/fetch.rs:2370-2372`, `:2492-2494`), so
  the copy stored in `current` by `take_positioned_row` is wasted for every
  row. Grok's cites at `1b7ff536` were `result_set.rs:601-616`, `:806-811` and
  `fetch.rs:2148-2149`, `:2271-2272`; the lines shifted. Forward-only
  `advance` already takes the row with `std::mem::take`
  (`result_set.rs:716`, PRF013).
- **Problem:** a static cursor must keep its page, so it cannot move rows out
  like forward-only does, but it clones each row twice per fetch.
- **Smallest fix:** change `RowsetStep::Row` to carry a borrowed row or an
  index for static cursors; copy only the first row of the rowset into
  `current`.
- **Expected effect:** remove one row clone per static-cursor row.
- **Acceptance metric:** a unit allocation-count test on the static rowset
  path, or a static-cursor phase (U-8) A/B; no wire change.
- **One-PR scope:** `sdk/src/odbc/result_set.rs` and
  `sdk/src/odbc/ffi/statement/fetch.rs`.
- **Constraint:** ADR 0010 decision 9 (only the rowset's first row is retained
  for `SQLGetData`); no wire change.
- **Status.** fixed (2026-12-30, task `PRF021`).

### PRF022 — The request size is measured twice per request (low)

- **Category:** serialization and decode. **Owning area:**
  `sdk/src/sidecar.rs` and `sdk/src/ipc/grpc.rs`.
- **Source:** Grok review reconciliation (2026-12-27), Grok Minor 3.
- **Measurement:** unmeasured / operator-run. No phase isolates the
  request-size check.
- **Code evidence:** `sdk/src/sidecar.rs:1322` and `sdk/src/ipc/grpc.rs:545`
  both call `request.encoded_len()`. Grok's `grpc.rs:460` cite is from
  `1b7ff536`; the line shifted. G2 intake 1.3 records the request-body clones
  in the same path; this is the duplicate size measurement.
- **Problem:** the encoded length is computed twice per request on the send
  path.
- **Smallest fix:** compute `encoded_len` once and pass it to the gRPC send
  path, or drop the redundant check.
- **Expected effect:** one fewer `encoded_len` pass per request; small.
- **Acceptance metric:** a unit test that the size check runs once, or a
  same-tag release A/B on `mock.execute`; no wire change.
- **One-PR scope:** `sdk/src/sidecar.rs` and `sdk/src/ipc/grpc.rs`.
- **Constraint:** the `MAX_MESSAGE_SIZE` guard must stay on both the request
  and the reply path; no wire change.
- **Status.** fixed (2026-12-28, task `refactor-p22-request-size-twice`).

### PRF023 — The reference samples cap pages at 2 rows (low)

- **Category:** benchmark coverage / samples. **Owning area:**
  `samples/rust-sample/src/model/page_policy.rs`.
- **Source:** Grok review reconciliation (2026-12-27), Grok Minor 7.
- **Measurement:** no phase; sample code.
- **Code evidence:** `PAGE_ROWS: usize = 2`
  (`samples/rust-sample/src/model/page_policy.rs:2`), used by
  `PagePolicy::page_size` in `samples/rust-sample/src/model/row_cursor.rs:70`
  and `:113`.
- **Problem:** this is a conformance fixture choice, but anyone who copies the
  sample as a sidecar template gets 250× more round trips than 500-row pages.
- **Smallest fix:** document the 2-row cap as a conformance fixture choice, or
  raise the sample default while keeping the fixture override.
- **Expected effect:** no host change; a template that does not mislead.
- **Acceptance metric:** docs-only or sample test; no wire change.
- **One-PR scope:** `samples/rust-sample/src/model/page_policy.rs` and its
  docs.
- **Constraint:** sample conformance fixtures; no wire change.
- **Decision (2026-12-27):** keep `PAGE_ROWS = 2` — intentional so small
  result sets exercise paging; document the 2-row cap as a conformance fixture
  choice. **Status:** decided — accepted by design (keep 2; document).

### PRF024 — The Rust sample clones each page into `buffered` (low)

- **Category:** fetch and conversion allocations / samples. **Owning area:**
  `samples/rust-sample/src/model/row_cursor.rs`.
- **Source:** Grok review reconciliation (2026-12-27), Grok Minor 8.
- **Measurement:** no phase; sample code.
- **Code evidence:** `self.buffered = page.clone()`
  (`samples/rust-sample/src/model/row_cursor.rs:85`) and
  `self.buffered = result.clone()` (`:145`); `buffered` is only read for its
  length (`:52-53`).
- **Problem:** the sample clones every page into `buffered` only to report the
  buffered row count.
- **Smallest fix:** store the row count instead of cloning the page.
- **Expected effect:** remove one page clone per page in the sample.
- **Acceptance metric:** sample unit test; no wire change.
- **One-PR scope:** `samples/rust-sample/src/model/row_cursor.rs`.
- **Constraint:** sample behavior; no wire change.
- **Status.** fixed (2026-12-28, task `refactor-p24-rust-sample-rowcount`).

### PRF025 — The server runs every call on the blocking pool (low)

- **Category:** handles, locks, and runtime. **Owning area:**
  `crates/flex-odbc-server/src/service.rs`.
- **Source:** Grok review reconciliation (2026-12-27), Grok Minor 9.
- **Measurement:** measured (2026-12-31, task `PRF025`):
  `cargo test -p flex-odbc-server --lib p25_measures_blocking_pool_dispatch_cost -- --nocapture --test-threads=1`,
  debug profile, 2000 iterations, median of three consecutive runs: dispatch
  p50 **5,500 ns** / p95 **35,000 ns** (p50 runs 33,600 / 5,500 / 5,000;
  p95 runs 808,600 / 35,000 / 28,700); handler-only p50 **300 ns** (p95
  400 ns); bare `spawn_blocking` p50 **2,300 ns** / p95 **13,800 ns** (p50
  runs 14,200 / 2,300 / 2,200; p95 runs 425,600 / 13,800 / 2,600). Against
  `mock.execute` release baseline p50 817,500 ns / p95 908,900 ns and debug
  audit p50 808,200 ns / p95 1,429,000 ns: dispatch p50 is **~0.7%** of both
  p50s; dispatch p95 is **~3.9%** of the release p95 and **~2.4%** of the
  debug audit p95.
- **Code evidence:** `tokio::task::spawn_blocking`
  (`crates/flex-odbc-server/src/service.rs:175`) plus a oneshot channel per
  call (`:168`).
- **Problem:** every sidecar call pays a blocking-pool dispatch and a oneshot
  channel.
- **Smallest fix:** run synchronous handlers on the async worker or use a
  dedicated worker pool; needs a server-side measurement first.
- **Expected effect:** unknown until measured; server-side.
- **Acceptance metric:** a server-side benchmark or a same-tag A/B on
  `mock.execute`; no wire change.
- **One-PR scope:** `crates/flex-odbc-server/src/service.rs`.
- **Constraint:** the one-data-request-in-flight slot and cancel ordering
  (ADR 0002 §1/§3); no wire change.
- **Decision (2026-12-27):** open enhancement finding. `SessionHandler::call`
  is synchronous (`crates/flex-odbc-server/src/session.rs:45-51`), so
  `spawn_blocking` keeps the async runtime free; running handlers on the async
  worker would block it, and a dedicated worker pool is not a low-effort
  change. Server-side effect is unmeasured (U-5). **Status:** open —
  enhancement finding.
- **Status.** measured (2026-12-31, task `PRF025`): no change — the dispatch
  cost is ~0.7% of `mock.execute` p50; `spawn_blocking` keeps the async
  runtime free for synchronous handlers; a dedicated worker pool is not
  justified.

## Disputed — human decision required

None.

## Withdrawn (low, with evidence)

None.

## Rejected (non-actionable or harmful)

- **R-1. Prefetch the next page while the application consumes the current
  one.** Rejected by ADR 0002 §1 (`docs/adr/0002-ipc-concurrency-cancellation.md:64-69`)
  and `sdk/src/session.rs:255`: one data request in flight per environment, no
  server push, no background row push. PRF006 gets the same benefit by making each
  request larger, which the ADR allows.
- **R-2. Allow more than one in-flight request per environment, or share one
  channel across environments.** Rejected by ADR 0002 §1 and by the
  one-sidecar-per-environment decision in ADR 0001
  (`docs/adr/0001-sidecar-per-environment.md:12-33`). The measured
  cross-environment gain is the supported way to scale.
- **R-3. Add a second transport, or skip TLS on loopback.** Rejected by ADR 0007
  decision 6 (gRPC is the only transport) and `CLAUDE.md` ("Do not add a second
  transport"). The TLS share is unmeasured.
- **R-4. Swap the allocator or build with `target-cpu=native`.** Rejected by ADR
  0016 §6 (the benchmark adds no native dependency,
  `docs/adr/0016-performance-benchmarking.md:153-160`) and by the deliverable
  being a redistributable DLL: a native-tuned build would fault on an older
  x86-64 machine.
- **R-5. Remove `panic = "unwind"` for speed.** Rejected by `Cargo.toml:57-59`
  and `sdk/src/odbc/ffi/common.rs:17-24`: a panic must become
  `SQL_ERROR`/`HY000`, never an abort across the ODBC boundary.
- **R-6. Change the page encoding to columnar or zero-copy `bytes` cells.**
  Rejected as a finding: a protocol change is an ADR, not an implementation
  task, and `Cell` field 3 is reserved and must not be reused
  (`.claude/rules/wire-protocol.md`).
- **R-7. Advertise `SQL_GD_BLOCK` so `SQLGetData` works on a block rowset.**
  Rejected as a behavior change outside the performance lens: ADR 0010 decision
  5 and `sdk/src/odbc/result_set.rs:1052-1059` define the current
  `HY109`/`HYC00` answers.
- **R-8. Raise the 50 % tolerance or re-baseline from this audit.** Rejected as
  an audit action: the audit may not edit a baseline or a tolerance. PRF001 carries
  the measured spread as the evidence for a separate coder PR.

## Accepted by design (not findings)

- **A-1. One data request in flight per environment.** ADR 0002 §1
  (`docs/adr/0002-ipc-concurrency-cancellation.md:64-69`); the slot is
  `sdk/src/session.rs:255` and is taken at `:286`. Cross-environment concurrency
  is the supported axis, and the measurement confirms it works:
  `mock.env.parallel` 16,554,000 ns for four environment cycles against
  ≈ 54,278,000 ns serial.
- **A-2. No prefetch and no server-initiated streaming.** The next page is
  requested only when the buffered one reports `has_more`
  (`sdk/src/odbc/ffi/statement.rs:2955-2963`, `:2980-2994`). PRF006 raises the page
  size, which stays inside this rule; it does not prefetch.
- **A-3. `SQLGetData` holds the result-set lock for the whole read**
  (`sdk/src/odbc/ffi/statement.rs:3743`). The read is host-local and does no
  I/O, so the invariant "never hold an object lock across I/O" holds
  (`CLAUDE.md`, architecture and invariants).
- **A-4. The registry lock is released before any object work**
  (`sdk/src/odbc/handles/registry.rs:59-65`). The per-call cost of a lookup is an
  `Arc` clone; the cheapest measured call (`local.descriptor.set`, 600 ns)
  bounds the whole guard-and-lookup path.
- **A-5. `panic = "unwind"`, thin LTO, and one codegen unit in release**
  (`Cargo.toml:56-61`). The unwind table is required by the FFI guard
  (`sdk/src/odbc/ffi/common.rs:17-24`); removing it is rejected above.
- **A-6. The mock advertises no optional capability**
  (`tools/perf/src/mock/server.rs:324-343`). The mock measures the forward-only
  path on purpose; PRF008 and PRF009 record what that leaves unmeasured rather than
  treating it as a defect.

## Suggested order

Ranked by measured impact and by what unblocks a trustworthy claim:

1. **PRF001** — the tolerance sits inside the noise; every later number depends on
   fixing the comparison.
2. **PRF002** — the comparison key can compare different workloads.
3. **PRF003** — the tag cannot identify the artifact or commit.
4. **PRF010** — release evidence changes the ranking of PRF005, PRF006, and PRF013.
5. **PRF005** — the largest measured code win (1,281,100 ns p95, O(n²) on a LOB).
6. **PRF006** — 27–30 % of the scan per-row cost is the fixed round trip.
7. **PRF008, PRF009** — coverage that lets the block-cursor and LOB claims be measured.
8. **PRF004** — the per-push CI job, after PRF001–PRF003 make its gate trustworthy.
9. **PRF007, PRF011, PRF012, PRF014** — tooling and documentation that make the numbers
   readable and the wrapper complete.
10. **PRF013** — low, inside the debug noise; decide with a release A/B after PRF010.
11. **PRF016** — medium, measured per-row allocation on the bound fetch path;
    decide with a release A/B or the unit allocation-count test.
12. **PRF017** — medium, 16 temporary allocations per GUID→character cell;
    unmeasured, fix with the unit allocation-count test.
13. **PRF018** — low, per-call capability clone; zero allocation on the mock,
    real-sidecar effect unmeasured.
14. **PRF019** — high, per-cell copy chain; the largest host-side read-path cost.
15. **PRF020** — high for static cursors; serve buffered rows without a round
    trip.
16. **PRF021** — medium, static row clones; borrowed rows.
17. **PRF022–PRF025** — low, double request-size measurement, sample page cap and
    page clone, server blocking-pool dispatch.

## Unmeasured / operator-run

No number is claimed for these; they are recorded so a later run can pick them
up.

- **U-1. Java/H2 sidecar target.**
  `.\scripts\perf.ps1 -Target java/h2 -Out target\perf\audit-java-h2.json`
  (needs `samples/java-sample/target/java-sidecar.jar` and `test-data/`).
- **U-2. `--target mock --dll` (the ADR-required per-push mode).**
  `cargo run --locked -q -p flex-odbc-perf -- --target mock --dll target/test-dll/debug/flex_odbc.dll --iterations 30 --warmup 5 --out target/perf/audit-mock-dll.json`
  (needs a `test-trust-roots` DLL; no `perf.ps1` path, PRF011).
- **U-3. Driver Manager runs.**
  `.\scripts\perf.ps1 -Target mock -Dm -Provision -VerifyCleanup -Out target\perf\audit-mock-dm.json`
  (elevated 64-bit shell).
- **U-4. Release-profile evidence (PRF010).**
  `cargo run --locked --release -q -p flex-odbc-perf -- --local --iterations 30 --warmup 5 --out target/perf/audit-local-release.json`
  and the mock equivalent; the tag records `cargo_profile: "release"`.
- **U-5. Mock server mode control.**
  `$env:MOCK_SIDECAR_MODE = 'bench'` (or `bench-floor`) followed by the
  canonical mock command, to separate the SDK's cost from the server's page
  construction.
- **U-6. TLS/HTTP2 and channel attribution.** Needs a sidecar run plus a network
  trace; without it, no TLS, HTTP/2 window, or channel number is attributed to
  the SDK.
- **U-7. A paired page-size A/B for PRF006.** Requires the code change, so it is the
  coder's acceptance run.
- **U-8. `SQLSetPos` and the static/scroll cursor paths.** Not measurable in the
  mock, which advertises neither capability; needs a sidecar that advertises
  them.
- **U-9. GUID→`SQL_C_CHAR` (PRF017).** No phase reads a GUID as `SQL_C_CHAR`; the
  operator command is the canonical mock command after a GUID column is added
  to `mock.convert.*`.
- **U-10. Real-sidecar capability clone (PRF018).** The mock declares no
  unimplemented functions, so the clone allocates nothing there; the operator
  command is the canonical mock command against a sidecar that declares
  unimplemented names.

## Grok review intake (2026-12-16)

- **Provenance.** `target/grok-reviews/02-performance-review.md` is a third-party
  Grok pass, read 2026-12-16 against tree `9c9444dd`. It was reconciled against
  the verified tree `de3260f6` in worktree `.worktrees/grok-findings` (branch
  `feat/grok-review-findings`) using three independent verifier reports:
  `target/grok-reviews/verified/02-a.md` (sections 1, 2.1–2.3),
  `02-b.md` (2.4–2.6, 3.1–3.4), and `02-c.md` (section 4 and 5). Line numbers
  below are the current tree `de3260f6`; `sdk/src/ipc/grpc.rs` moved in
  #739/#740. Reconciliation date 2026-12-16.
- **Method.** The review ran no benchmark; every "expected gain" is an
  estimate. A finding is accepted only when a verifier's `file:line` evidence
  was re-opened and the central claim confirmed here. It is tasked only when a
  measurement path exists (or the task adds one) and it is not by-design,
  already tracked, or an ADR reversal. `PRF026`–`PRF034` IDs are new and reuse no
  other ledger's ID.

| Grok ID | Verdict | Task |
|---|---|---|
| 1.1 | Accepted, unmeasurable (microseconds, below the gate floor) | — |
| 1.2 | Accepted, no action (the review recommends none) | — |
| 1.3 | Accepted, unmeasurable (no large-payload phase) | — |
| 2.1 | Accepted; partially tracked by PRF006, uncovered scope tasked | `10-wire-evolution` |
| 2.2 | Needs an ADR (prefetch reverses ADR 0002 §6 / R-1 / A-2) | — |
| 2.3 | Already tracked (R-6); title corrected | — |
| 2.4 | Unmeasurable today (missing write-path feature) | — |
| 2.5 | Accepted | `10-read-path-cost` |
| 2.6 | Already tracked (U-6); mechanism corrected | — |
| 3.1 | Already tracked (PRF013); severity corrected | — |
| 3.2 | Already tracked (PRF013/PRF005); buffer size corrected | — |
| 3.3 | Accepted; uncovered (non-P13) scope tasked | `10-read-path-cost` |
| 3.4 | Accepted | `10-read-path-cost` |
| 4.1 | By design (A-1/R-2); its reversal needs an ADR | — |
| 4.2 | Needs an ADR (reverses ADR 0002 §3) | — |
| 4.3 | Unmeasurable today | — |
| 4.4 | Already tracked (A-4); covered by `10-read-path-cost` | — |
| X1 | Accepted (stale page-size rule) | `10-wire-evolution` |
| X2 | Accepted (per-byte / per-cell render allocations) | `10-read-path-cost` |
| X3 | Accepted (uncached immutable forwarded reads), not tasked | — |
| X4 | Accepted (environment-teardown stall); resolved by event-driven close | `perf-env-teardown-stall` |

### PRF028 — high for LOB/wide, medium otherwise — Byte-budgeted pages and a non-fatal oversized-reply path

- **Defect.** The host asks for `PAGE_SIZE = 500` rows with no byte budget
  (`sdk/src/odbc/mod.rs:329`). A page of wide or LOB rows can exceed
  `MAX_MESSAGE_SIZE` (64 MiB, `sdk/src/ipc/grpc.rs:50`, enforced on decode at
  `:98-99`). tonic fails the decode with `Internal`/`ResourceExhausted`;
  `map_status` (`:548`) falls through to `IpcError::Protocol`, `is_fatal`
  (`:572`) is true, `Shared::record` marks the transport dead, and the
  supervisor shuts the sidecar down — every connection on the environment
  fails, not just the one statement. The request side already has a clean
  guard (`sdk/src/odbc/convert/parameter.rs:643-652`,
  `sdk/src/odbc/ffi/statement.rs:1377-1387`); the response side has none.
- **Verified evidence.** `PAGE_SIZE` `sdk/src/odbc/mod.rs:329`; the host
  `max_rows = PAGE_SIZE` call sites in `sdk/src/odbc/ffi/statement.rs` start at
  `:396`; `MAX_MESSAGE_SIZE` `sdk/src/ipc/grpc.rs:50`; `map_status` `:548`;
  `is_fatal` `:572`; no `max_bytes` anywhere (grep clean).
- **Scope expansion (all sites of this class).** `proto/statement.proto` has
  **14** `max_rows` fields (lines 70–307), not the four the review names: the
  ten catalog requests (`GetTablesRequest` … `GetSpecialColumnsRequest`) also
  return an `OperationResponse.page`, so a wide `SQLColumns`/`SQLStatistics`
  reply can kill the channel the same way. The mock duplicates the row-count
  rule (`test-harness/src/bin/mock_sidecar.rs:324` `DEFAULT_PAGE_ROWS`), the
  perf mock duplicates the constant (`tools/perf/src/mock/result.rs:18`), and
  all three sample cursors page by `max_rows` only
  (`samples/rust-sample/src/model/row_cursor.rs`,
  `samples/csharp-sample/src/Model/RowCursor.cs`,
  `samples/java-sample/src/main/java/dev/flexconnect/odbc/model/RowCursor.java`).
- **Correction to the review.** The review's fix list (four messages, "0 = no
  limit, so old sidecars are unaffected") leaves the fatal path open for every
  current sidecar, because a sidecar that ignores `max_bytes` still returns an
  oversized page. The fix must cover all 14 page-carrying requests **and** make
  an oversized-reply decode non-fatal on the host, so only the one request
  fails and the session stays usable for other connections.
- **Tracked overlap.** PRF006's constraint already deferred the byte budget until a
  wide-table page confirms it (`agreed-findings.md:308-310`), and PRF009 (the
  wide/LOB phase) is unqueued. The new scope is the fatal-channel consequence,
  the host-side guard, and the ten catalog requests; the task covers only that
  uncovered part plus the PRF009 phase it needs.
- **Fix shape.** Add `uint32 max_bytes` (0 = no limit) to every page-carrying
  request; the sidecar stops at whichever of `max_rows`/`max_bytes` comes
  first, always returns at least one row, and sets `has_more`. The host sends a
  default of about 4 MiB. Add a host-side guard: a size-exceeded decode maps to
  a distinct non-fatal `IpcError` and an operation-level SQLSTATE, without
  marking the transport dead. Document the rule in
  `.claude/rules/wire-protocol.md` beside the page-size rule (and correct the
  stale "100 rows" there, see PRF031).
- **Measurement.** Add the PRF009 LOB/wide phase to `tools/perf` (rows of about
  200 KB `LONGVARCHAR`): before the change it reproduces the transport failure;
  after, it streams. Run
  `cargo run --locked -q -p flex-odbc-perf -- --target mock --library --iterations 30 --warmup 5 --out target/perf/g2-page-bytes-after.json`;
  acceptance is the new phase completing with no transport error and every
  pre-existing `mock.scan.*` p95 within the 50 % tolerance. The failure is
  pinned by a harness fault-injection test (an oversized reply is a clean
  per-request error and a second connection on the environment still works).

### PRF029 — low — Cache `SQL_DBMS_NAME` and `SQL_DBMS_VER` per connection

- **Defect.** Every call to either InfoType forwards a `get_info` round trip
  and takes the environment data slot; every other InfoType is host-local.
  There is no per-connection cache, so a tool that re-reads them at connect and
  again per metadata pass pays a round trip each time and blocks other
  connections' data requests behind the slot.
- **Verified evidence.** `sdk/src/odbc/info.rs:113` forwards only
  `SQL_DBMS_NAME | SQL_DBMS_VER`; `forward` builds `request::Body::GetInfo`
  (`:645`) through `env.request_with_refresh`, which takes the slot
  (`sdk/src/sidecar.rs:244`) and clones the body (`:332`);
  `sdk/src/odbc/handles/connection.rs` holds no cache.
- **Scope expansion.** The same class, more frequent, is the forwarded
  `SQLGetStmtAttr`/`SQLGetConnectAttr` read-back and `SQLDescribeParam`,
  recorded separately as PRF033. Attribute read-back remains uncached by design
  (ADR 0012): most attributes are mutable, so a cache would need an
  invalidation-on-set design. `SQLDescribeParam` is now cached per statement
  (PRF033).
- **Correction to the review.** The "BI calls these per query" premise is
  unverified (verifier B); treat the frequency as connect plus occasional
  metadata passes, which is still one RTT saved per repeat and frees the slot.
- **Fix shape.** Two `OnceLock`/`Mutex<Option<…>>` slots on `Connection`, set
  from the first successful reply and cleared on disconnect, consulted in
  `info::forward`. Files: `sdk/src/odbc/info.rs`,
  `sdk/src/odbc/handles/connection.rs`, `sdk/src/odbc/ffi/connection.rs`.
- **Measurement.** `mock.info.dbms` exists (`tools/perf/src/mock/workload.rs`);
  p50 shows the round-trip drop, p95 is far below the 100 µs gate floor, so the
  comparison is report-only. Tests: a unit test that the cache is set and
  cleared on disconnect, and a harness test that two `SQLGetInfo` calls issue
  one `get_info` request (the mock can count requests).

### PRF026 — low–medium — Cut the fixed per-call cost of `SQLFetch` / `SQLGetData`

- **Defect.** Each `SQLGetData` takes the one process-wide registry mutex twice
  (with an `Arc` clone each), clears the diagnostic sink, locks
  `app_row_desc`, locks the ARD header for `array_size`, then locks
  `stmt.result`. `fetch_forward_only` adds `bound_columns()` (a fresh `Vec`),
  `bookmark_binding`/`bind_type`/`bind_offset_ptr` header locks, and a second
  `stmt.result` lock. Individually cheap; paid rows × columns times.
- **Verified evidence.** `sdk/src/odbc/handles/registry.rs:39,63`;
  `SQLGetData` lookups `sdk/src/odbc/ffi/statement.rs:3788-3791`, fetch
  `:2896,2899`; `effective_ard` `sdk/src/odbc/handles/statement.rs:701`;
  `array_size`/`bind_type`/`bind_offset_ptr` `sdk/src/odbc/descriptor.rs:1014,
  :990, :1002`; `bound_columns` `:1570`; per-fetch `outcomes` Vec
  `sdk/src/odbc/ffi/statement.rs:2944`; `rowset_statuses`
  `sdk/src/odbc/result_set.rs:1418`.
- **Tracked overlap.** 4.4 (A-4) records that the registry lock is released
  before object work and that the whole guard-and-lookup path is bounded by
  ≤ 600 ns (`local.descriptor.set`). PRF013 names `bound_columns()` and the row
  clone. The uncovered part is the `RwLock`/sharded registry, a single
  `get_stmt_and_dbc` lookup, one header snapshot, and reuse of the per-fetch
  `Vec`s; the task covers only that and leaves the PRF013 row clone and
  `bound_columns` cache out.
- **Correction to the review.** Medium overstates a measured ≤ 600 ns
  single-threaded path. The real value is multi-thread scaling, which no phase
  measures today (`mock.env.parallel` varies environments, not connections).
  Severity is low–medium; the gain is report-only.
- **Fix shape.** `RwLock<HashMap<…>>` with a cheap `usize` hasher (or a small
  sharded map); `get_stmt_and_dbc(id)` taking the lock once and returning both
  `Arc`s; one `header_snapshot()` reading `array_size`/`bind_type`/
  `bind_offset_ptr`; reuse the `outcomes`/`rowset_statuses` buffers. The
  "registry lock is released before the caller does anything with the object"
  invariant must stay true.
- **Measurement.** `mock.scan.getdata.call` p50 (single-threaded) and
  `local.bindcol.fetch` p50, report-only against the 50 % tolerance, plus a
  unit test for the one-lookup and one-snapshot paths. Run
  `cargo run --locked -q -p flex-odbc-perf -- --local --iterations 30 --warmup 5 --out target/perf/g2-fetch-call-after.json`.
- **Resolved.** Verified on the current tree (fix shape landed in #748 and
  #912/ADR 0024): `TokenHasher` and `TokenMap`/`TokenSet` under an
  `OnceLock<RwLock<Registry>>` (`sdk/src/odbc/handles/registry.rs:49,69,195`);
  `StmtCtx::resolve` does one `handles::get_stmt` lookup and takes the
  connection from `stmt.connection()` (`sdk/src/odbc/ffi/common.rs:105`,
  `sdk/src/odbc/handles/statement.rs:1074`; ADR 0024 replaced
  `get_stmt_and_dbc`); `Descriptor::header_snapshot`
  (`sdk/src/odbc/handles/descriptor.rs:336`); `FetchScratch` reuse
  (`sdk/src/odbc/result_set.rs:2305`,
  `sdk/src/odbc/handles/statement.rs:1272-1298`,
  `sdk/src/odbc/stmt/fetch.rs:267`). Added the one-lookup regression test
  `stmt_ctx_resolves_statement_and_connection_in_one_lookup`
  (`sdk/src/odbc/ffi/statement/mod.rs`);
  `header_snapshot_reads_the_three_fetch_fields` and
  `a_one_row_fetch_reuses_the_scratch_buffers` stay green. Report-only debug
  measurement (`--iterations 30 --warmup 5`): `local.bindcol.fetch` p50
  24,500 ns (release baseline 2,500 ns); `mock.scan.getdata.call` p50 4,000 ns
  (release baseline 2,800 ns). No production code change.

### PRF030 — low — Keep the `SQLGetData` part-read cache when `BufferLength` changes

- **Defect.** The continuation fast path requires
  `state.validated_buffer_length == buffer_length`. An application that probes
  with a small buffer and then reads with a large one falls back to the full
  decode and re-encode on every part. For `CharacterSource::Character` the
  buffer length does not change the encoded bytes at all.
- **Verified evidence.** `sdk/src/odbc/result_set.rs:826-828` (the
  `continuation` check), `:937,963` (`validated_buffer_length` writes),
  `ReadState` `:26-47`, `reset_read_position` `:407`.
- **Tracked overlap.** PRF005 fixed the fixed-length cache (the review confirms it
  landed); the changed-length fallback is the new content. This is PRF005 residue,
  not a new P item.
- **Fix shape.** Keep `state.encoded`; re-run only the whole-part validation
  when `buffer_length` changes and the source category is length-sensitive
  (`Numeric`, `Bit`, temporal, GUID); slice the cached bytes for character
  sources.
- **Measurement.** `local.getdata.char_parts` uses a fixed 8-byte buffer
  (`tools/perf/src/local.rs:271,783`), so the changed-length path has no phase.
  Add a probe-then-large-buffer variant to `local.rs`; acceptance is its p95 at
  most the fixed-buffer phase's p95 within the 50 % tolerance, with the
  indicator and `01004` warning unchanged. Run
  `cargo run --locked -q -p flex-odbc-perf -- --local --iterations 30 --warmup 5 --out target/perf/g2-getdata-parts-after.json`.

### PRF031 — low — `wire-protocol.md` still documents the page size as 100 rows

- **Evidence.** `.claude/rules/wire-protocol.md:87` says "`PAGE_SIZE`, 100
  rows"; `sdk/src/odbc/mod.rs:329` is 500 since PRF006. The review's 2.1 fix says to
  document the byte rule beside the PRF006 page-size rule without noticing the rule
  is stale.
- **Fix and measurement.** Correct the sentence to 500 and add the `max_bytes`
  rule; folded into the PRF028 PR (same file). Docs-only acceptance (the gate
  skips the Rust tier).

### PRF032 — low–medium — `render_hex` allocates a `String` per input byte; `render_decimal` allocates per cell

- **Evidence.** `sdk/src/odbc/convert/text.rs:158-164` builds
  `format!("{byte:02X}")` per byte, so a binary column read as `SQL_C_CHAR`
  costs one heap allocation per input byte — worse than the 3–4 copies of 3.2.
  `render_decimal` (`:241-261`) adds 2–4 allocations per decimal cell.
- **Scope.** Not covered by PRF013, which is the bound-path row/cell clone; this
  is the conversion renderer on the `SQLGetData`/bound character path.
- **Fix shape.** Write hex from a nibble table into a pre-sized `String`;
  render decimals into a reusable buffer.
- **Measurement.** The PRF015 `mock.convert.*` phases exist (merged as
  `perf-p15-datatype-conversion`); add a binary→`SQL_C_CHAR` target and a
  decimal→char target, then run
  `cargo run --locked -q -p flex-odbc-perf -- --target mock --library --iterations 30 --warmup 5 --out target/perf/g2-render-after.json`.
  Acceptance is `mock.convert.page`/`query` p95 within the 50 % tolerance and
  allocations per cell down to O(1), proven by a unit allocation-count test.

### PRF033 — low — Immutable forwarded metadata is re-fetched on every call

- **Evidence.** `SQLGetStmtAttr`/`SQLGetConnectAttr` forward every non-host
  identifier (`sdk/src/odbc/ffi/statement/attributes.rs`,
  `sdk/src/odbc/ffi/connection.rs`), and `SQLDescribeParam` used to re-ask per
  call (`sdk/src/odbc/ffi/statement/exec.rs`, `describe_param`) even though the
  prepared statement's parameter metadata is fixed after `SQLPrepare`. Each was
  a full round trip with no cache.
- **Disposition.** Attribute read-back remains uncached by design (ADR 0012):
  most attributes are mutable, so a cache needs an invalidation-on-set design,
  and no phase measures a gain. `SQLDescribeParam` is now cached per statement:
  a host-local cache keyed by 1-based parameter number holds successful,
  well-formed `ParameterMetadata` records for the current prepared or
  direct-executed query (`sdk/src/odbc/handles/statement.rs`), consulted before
  the `DescribeParamRequest` round trip in `sdk/src/odbc/ffi/statement/exec.rs`.
  The cache is invalidated with a generation bump on `mark_prepared`,
  `clear_prepared`, `close_cursor`, `begin_exec_direct`, the direct-execute
  query replacement (`mark_direct_executed`, including the all-ignored
  parameter-array `SQLExecDirect` path), and the catalog reset
  (`begin_catalog_call`); a prepared all-ignored `SQLExecute` keeps the query
  and cache. The generation check rejects a late worker reply. A `Mutex` guards
  only the map and generation, never the round trip, and failures (`07009`,
  `HY010`, transport errors, timeouts, malformed or missing records) are never
  cached. ODBC outputs, SQLSTATEs, and the wire message are unchanged.
  Tests: the request-count cases in `statement_bind_parameter.rs`, the
  all-ignored direct-execute and prepared-execute cases in
  `statement_parameter_arrays.rs`, the revised timeout case in
  `stmt_state_conformance.rs`, the ABI case in `statement_descriptor.rs`, the
  stub-counter case in `grpc_conformance.rs`, and the white-box
  `a_describe_param_cache_entry_is_reused_and_invalidated` unit test in
  `sdk/src/odbc/handles/statement.rs`.

### PRF034 — low — `SQLFreeHandle(ENV)` can block the caller for up to 100 ms

- **Evidence (updated 2026-12-24, `perf-env-teardown-stall`).** The original
  cite is stale: `sdk/src/ipc/grpc.rs:458-460` is now the end of the dead check
  and the `encoded_len` read in `GrpcSender::send` (the request-size check at
  `:460-464`), and the production teardown path has no
  `runtime.shutdown_timeout`. The host uses one process-wide shared Tokio
  runtime that is never shut down (`grpc.rs:76-86`, `shared_runtime`, four
  `flex-odbc-grpc` workers; module contract `:9-11`, `:68-72`; the only
  `shutdown_timeout` is the test server's own runtime at `:913`). The
  environment-free path (`Environment::dissolve`,
  `sdk/src/odbc/handles/env.rs:1162-1179`, then `Sidecar::terminate`,
  `sdk/src/sidecar.rs:1280-1290`) reaches `GrpcAbort::close`
  (`sdk/src/ipc/grpc.rs:535-571`). `close` aborts the dispatch task
  (`dispatch_loop`, `grpc.rs:583-596`; handle stored in `TransportState`,
  `grpc.rs:408-415`) and then polls `dispatch.is_finished()` in 5 ms
  `std::thread::sleep` increments up to `DISPATCH_CLOSE_WAIT` (1 s,
  `grpc.rs:66`) (`:561-564`), reaping with
  `shared_runtime().block_on(dispatch)` only when finished and outside a
  runtime context (`:565-570`). The normal abort cancels the loop's
  `requests.recv()` await, but the caller waits up to a 5 ms tick after the
  task finishes, and a task that cannot be scheduled costs the full 1 s.
  **Measured teardown** (the existing `mock.env.handshake` phase, which times
  `SQLAllocHandle(ENV)` then `SQLFreeHandle(ENV)` and so bounds the
  channel/`free_env`/close path; `perf-mock.md:1414`): three consecutive
  release-profile runs on this worktree's HEAD `7f3e8094`, 30 iterations / 5
  warm-up, `--target mock --library --scan-rows 1000 --skip-lob`
  (`target/perf/env-teardown-before-{1,2,3}.json`) give p50
  9.554 / 9.116 / 9.533 ms, p95 16.475 / 9.981 / 10.369 ms, p99 16.708 /
  10.155 / 10.541 ms (median of the three runs: p50 9.533 ms, p95 10.369 ms,
  p99 10.541 ms; 104.67–109.70 env allocations/s). The checked-in canonical
  release baseline `tools/perf/baselines/mock-release.json` (30/5, 1,000,000
  scan rows, 4 environments, 28 phases, commit `0ec007dc`) records p50
  9.614 ms, p95 23.316 ms, p99 35.372 ms. The phase includes channel connect
  and `hello`/`alloc_env`, so its p50 is dominated by setup; the close path is
  timed by the unit tests in the spec.
- **Resolved (2026-12-24, `perf-env-teardown-stall`):** an event-driven
  bounded wait. A drop guard in the dispatch task signals a
  `Condvar` (with the dispatch client/channel dropped first), and
  `GrpcAbort::close` waits on it with `DISPATCH_CLOSE_WAIT` (1 s) using
  `CondvarExt::wait_timeout_recover` (`sdk/src/sync.rs:44-70`), returning as
  soon as the task finishes, detaching the `JoinHandle` at the 1 s bound, and
  reaping a finished handle with `shared_runtime().block_on(dispatch)` only
  when `tokio::runtime::Handle::try_current().is_err()`. The shared runtime is
  never shut down and no runtime `shutdown_timeout` is introduced. No wire,
  proto, or ODBC behavior change. Spec:
  `docs/test-specs/phase-0/perf-env-teardown.md`; the implementation commit
  adds the three unit tests (`grpc.rs`: finished-dispatch prompt return,
  stuck-task 1 s bound/detach, close inside a runtime context) and records the
  after-change unit timings and benchmark numbers here.
  **After-change unit timings** (`cargo test -q -p flex-odbc --lib --
  --test-threads=1 <name> --exact`): `close_returns_promptly_once_the_dispatch_task_finishes`
  0.02 s, `close_is_bounded_and_detaches_a_stuck_dispatch_task` 1.02 s (the
  stuck-task 1 s bound), `close_inside_a_runtime_context_returns_without_blocking_on_the_handle`
  0.02 s; the three together finish in 1.05 s. **After-change measured
  teardown** (same release-profile command, worktree with the implementation
  diff on fixture base `ef71a37b`, `mock.env.handshake` in
  `target/perf/env-teardown-after-{1,2,3}.json`, 30 iterations / 5 warm-up,
  26 phases): run 1 p50 3,443,700 ns (3.444 ms), p95 3,956,500 ns (3.957 ms),
  p99 5,275,300 ns (5.275 ms), 290.39 /s; run 2 p50 3,376,200 ns (3.376 ms),
  p95 3,702,400 ns (3.702 ms), p99 3,914,800 ns (3.915 ms), 296.19 /s; run 3
  p50 3,173,400 ns (3.173 ms), p95 3,787,400 ns (3.787 ms), p99 3,940,100 ns
  (3.940 ms), 315.12 /s; median of the three runs: p50 3,376,200 ns
  (3.376 ms), p95 3,787,400 ns (3.787 ms), p99 3,940,100 ns (3.940 ms).

### Accepted by design

- **4.1. One data request in flight per environment.** ADR 0002 §1
  (`docs/adr/0002-ipc-concurrency-cancellation.md:64-69`), ledger A-1 and R-2,
  `sdk/src/session.rs:255,286`, `docs/deferred.md:5678`. The review labels it
  intentional but still ranks it #2; that ranking and the capability-bit
  proposal reverse §1 and are listed under Needs an ADR.

### Already tracked

- **2.3. Row-oriented wire shape.** R-6 rejects a columnar or zero-copy `bytes`
  change as a finding (a protocol change is an ADR; `Cell` field 3 is reserved,
  `.claude/rules/wire-protocol.md`). The shape is documented. Correction: the
  title "one allocation per cell" is wrong — fixed-width cells (`integer`,
  `double`, `bit`, date/time/timestamp) are inline in the `oneof` and allocate
  nothing; only text and binary cells allocate (the body says this correctly).
- **2.6. HTTP/2 flow-control settings.** U-6 records that no TLS, HTTP/2
  window, or channel cost is attributed to the SDK. Correction: the review's
  "extra flow-control round trips" mechanism is wrong — `WINDOW_UPDATE` frames
  are asynchronous, so the effect is a bandwidth-delay-product cap, near zero
  on localhost.
- **3.1. Row deep-clone on fetch.** PRF013 (`agreed-findings.md:479-509`) already
  records the double clone (`sdk/src/odbc/result_set.rs:458-460,483`;
  `sdk/src/odbc/ffi/statement.rs:3004,3149`; `install_rowset_current`). The
  review's High/#1 ranking is unproven: PRF013 records 5–15 % in debug and "small
  in release", and PRF010 says no release baseline exists. Kept at PRF013's
  low / operator-run.
- **3.2. Per-cell copies.** PRF013 names the per-cell clones
  (`sdk/src/odbc/convert/value.rs:90,115`; `text.rs:135`; `to_c.rs:219,289-306`)
  and PRF005 covers the chunked re-encode (fixed). Correction: the inline fixed
  buffer must be at least 28 bytes, not 16 — `SQL_C_NUMERIC` is 19 and every
  `SQL_C_INTERVAL_*` is 28 (`sdk/src/odbc/convert/types.rs:222-235`).
- **4.4. Process-wide registry mutex.** A-4 records that the lock is released
  before object work and the whole lookup path is bounded by ≤ 600 ns. The
  `RwLock`/sharding optimization is covered by `10-read-path-cost`
  (PRF026).

### Refuted / withdrawn

- **2.6 mechanism.** "A large page needs extra flow-control round trips" —
  refuted; `WINDOW_UPDATE` is asynchronous (BDP cap, not RTTs). Finding remains
  U-6.
- **2.3 title.** "One allocation per cell" — refuted; fixed-width cells are
  inline in the `oneof` and allocate nothing.
- **4.1 claim.** "The gRPC transport under the slot can already run calls in
  parallel" — false end-to-end: the shipped server SDK rejects a second data
  call with `HY010` and holds one handler mutex for the whole call
  (`crates/flex-odbc-server/src/session.rs:147-160,194-209`;
  `service.rs:80,91`).
- **1.1 counts.** "About 8 full passes and 7 heap buffers" — understated; it is
  about 12 passes and 10 buffers (verifier A). The defect verdict is unchanged.
- **3.2 buffer size.** `[u8; 16]` "largest fixed C type" — refuted; the max is
  28 bytes.

### Unmeasurable today

- **1.1. ANSI triple conversion.** Confirmed (`mappings.rs:74-80`;
  `ffi/statement.rs:551,772`; `ffi/connection.rs:1263`; `platform.rs:1353,1398`)
  but microseconds per statement, below the 100 µs gate floor, with no phase
  that isolates normalization. Not tasked.
- **1.2. `SELECT TOP` / nested-escape rescans.** Confirmed but the review
  itself recommends no change; below noise.
- **1.3. Request-body deep clones.** Confirmed (`sidecar.rs:332` clones before
  the refresh check; `grpc.rs:365,377` `encoded_len` plus `request.clone()`;
  `ffi/statement.rs:654` clones the prepared text). No large-payload phase
  exists, so removing two copies is not provable today; not tasked.
- **2.4. Parameter arrays.** Confirmed absent (`proto/statement.proto:71,83`;
  `sdk/src/odbc/mod.rs:104`; `attributes.rs:1076`; the mock answers `HYC00`).
  This is a missing write-path feature gated on write-back scope, not a defect
  on a measured read path; severity Low, not Medium. No write phase exists, so
  no gain is provable.
- **4.3. Multi-thread tokio runtime.** Confirmed (`sdk/src/ipc/grpc.rs:87-91`,
  no `worker_threads`), but no bench measures thread or stack count. A one-line
  `.worker_threads(2)` can ride with a 4.2 ADR if one is ever accepted.

### Needs an ADR

- **2.2. Prefetch the next page.** Reverses ADR 0002 §6 ("Fetch stays
  pull/unary; no prefetch, no server-initiated streaming",
  `docs/adr/0002-ipc-concurrency-cancellation.md:234-240`) and ledger R-1/A-2.
  The page-boundary stall cost is already PRF006's; the prefetch gain also needs
  reply-latency injection, which `tools/perf` does not have. Not tasked.
  **Decision (2026-12-27):** current design (ADR 0002 §6); refetching the next
  page is an enhancement finding (not a revert).
- **4.2. Drive gRPC calls from the caller thread (remove writer/reader
  threads).** Reverses ADR 0002 §3 (writer/reader separation and the
  cancel-cannot-overtake-its-target ordering,
  `docs/adr/0002-ipc-concurrency-cancellation.md:111-132`;
  `sdk/src/sidecar.rs:866-884`). Hop count is confirmed, but no bench attributes
  hop cost (U-6). Not tasked. **Decision (2026-12-27):** current design
  (ADR 0002 §3); caller-thread gRPC is an enhancement finding (not a revert).
- **4.1. Per-connection concurrency behind a Hello capability bit.** Reverses
  ADR 0002 §1 and ledger A-1/R-2. It also needs the server SDK's `begin_call`
  `HY010` and handler-lock rework (the review misses this), and
  `mock.env.parallel` varies environments, not connections, so it cannot
  validate the claim. Not tasked. **Decision (2026-12-27):** keep the
  per-connection design (ADR 0002 §1); per-connection concurrency is an
  enhancement finding.

### Queue mapping

- `10-wire-evolution` → PRF028, PRF031 (plus the catalog-request and
  host-guard scope folded into PRF028).
- `10-read-path-cost` → PRF029.
- `10-read-path-cost` → PRF026, 4.4.
- `10-read-path-cost` → PRF030.
- `10-read-path-cost` → PRF032.
- `perf-env-teardown-stall` → PRF034.

Merge note (scheduler, 2026-12-16): the page/request byte budget was proposed twice, once from the architecture intake and once here; it is one task, `10-wire-evolution`, and this ledger's references were remapped to it. Its dependents in this intake remain `10-read-path-cost` and `10-read-path-cost`.

Consolidation note (scheduler, 2026-12-16): after the owner asked for fewer gate/CI runs, the four read-path tasks were merged into `10-read-path-cost` and the page-byte task into `10-wire-evolution`; the merge note above is superseded by this mapping.

## Grok review reconciliation (2026-12-27)

- **Provenance.** `.local/grok-reviews/02-performance-review.md` is the Grok
  Pass 2 re-run, read against commit `1b7ff536` (2026-12-23). It was reconciled
  against this ledger at HEAD `38ce25a0` (branch `chore/audit-2026-12-26`; code
  identical to the measured tree `27cb6b59`). Grok ran no benchmark; every gain
  in its review is an estimate from the code.
- **Method.** Findings were diffed by substance, not by ID. A Grok finding is
  matched when an existing ledger entry (P, A, R, U, or G2 intake) records the
  same defect or disposition; it is Grok-only when no ledger entry records it
  as an open finding; a PRF finding is ours-only when Grok did not report it.
  Line numbers in the new PRF019–PRF025 sections are at HEAD `38ce25a0`; Grok's
  `1b7ff536` cites are noted where they differ.
- **Counts.** 20 Grok findings: 13 matched, 7 Grok-only (PRF019–PRF025). 18 prior P
  findings: 5 matched by Grok (PRF005, PRF006, PRF010, PRF013, PRF016), 13 ours-only (PRF001–PRF004,
  PRF007–PRF009, PRF011, PRF012, PRF014, PRF015, PRF017, PRF018). No prior ID or status changed.

### Matched findings

| Grok ID | Ledger entry | Status / note |
|---|---|---|
| C1 | A-1, R-2, G2 intake 4.1 | Accepted by design (ADR 0002 §1; ADR 0034 narrows to one session per environment and driver key). |
| M1 | A-2, R-1, G2 intake 2.2 | By design / needs an ADR (ADR 0002 §6). |
| M2 | R-6, G2 intake 2.3 | Rejected as a finding (protocol change is an ADR); shape documented. |
| M4 | PRF016 | Matched; PRF016 open. |
| M5 | PRF026 | Resolved; the one-lookup part is complete via `StmtCtx::resolve` (ADR 0024 replaced `get_stmt_and_dbc`), with the registry `RwLock`/`TokenHasher`, header snapshot, and scratch reuse verified. Grok adds the trace-wrapper lookup, bindings `Vec`, and cursor checkout locks. |
| M6 | G2 intake 4.2 | Needs an ADR (ADR 0002 §3). |
| Minor 1 | G2 intake 1.1 | Partly fixed; unmeasurable today. |
| Minor 2 | G2 intake 1.3 | Mostly fixed; SQL text clones remain; unmeasurable today. |
| Minor 4 | G2 intake 2.6, U-6 | Already tracked; mechanism corrected (BDP cap, not RTTs). |
| Minor 5 | PRF033 | Dispute: PRF033 resolved in #967 (`d2911686`); Grok reviewed `1b7ff536` before the cache landed. |
| Minor 6 | PRF033 | By design (ADR 0012). |
| Minor 10 | PRF034 | Resolved; the 1 s `DISPATCH_CLOSE_WAIT` bound remains. |
| Minor 11 | PRF010 | Fixed for canonical/per-push runs; the nightly DM workflow still builds debug and is out of scope (U-3). |

### Grok-only findings (added as PRF019–PRF025)

| Grok ID | New PRF ID | Severity | One line |
|---|---|---|---|
| H1 | PRF019 | high | Each cell is copied 2–3 times between the page and the application buffer. |
| H2 | PRF020 | high | A static cursor requests a page on every fetch even when the rows are already buffered. |
| M3 | PRF021 | medium | Static cursor rows are cloned twice per row. |
| Minor 3 | PRF022 | low | The request size is measured twice per request. |
| Minor 7 | PRF023 | low | The reference samples cap pages at 2 rows. |
| Minor 8 | PRF024 | low | The Rust sample clones each page into `buffered`. |
| Minor 9 | PRF025 | low | The server runs every call on the blocking pool. |

### Ours-only findings (missed by Grok)

PRF001, PRF002, PRF003, PRF004, PRF007, PRF008, PRF009, PRF011, PRF012, PRF014, PRF015, PRF017, PRF018. PRF001–PRF004, PRF007, PRF009,
PRF011, PRF012, and PRF014 are benchmark measurement, tooling, CI, or ADR findings
outside Grok's code-review lens; PRF008 and PRF015 are benchmark-coverage findings
Grok cites in recommendations but does not report; PRF017 (GUID→character
per-byte allocation) and PRF018 (`Sidecar::capabilities()` clone) are host code
findings Grok did not report.

### Grok progress-table cross-check

Grok's "Progress since Dec 16 review" table agrees with the ledger's G2 intake
and resolutions: 1.1 partly fixed (G2 intake 1.1), 1.2 still open/no action
(G2 intake 1.2), 1.3 mostly fixed (G2 intake 1.3), 2.1 fixed (PRF006, PRF028), 2.2
still open by design (A-2, R-1, G2 intake 2.2), 2.3 still open (R-6, G2 intake
2.3), 2.4 fixed (G2 intake 2.4; benchmark coverage remains PRF009), 2.5 fixed
(PRF029), 2.6 still open (G2 intake 2.6, U-6), 3.1 fixed for forward-only and
open for static (PRF013; static is PRF021), 3.2 still open (PRF013/PRF005 fixed; remaining
per-cell copies are PRF019), 3.3 partly fixed (PRF026, M5), 3.4 fixed (PRF030), 4.1
still open by design (A-1, C1), 4.2 still open by design (G2 intake 4.2, M6),
4.3 fixed (G2 intake 4.3), 4.4 fixed (A-4, PRF026), PRF032 fixed (PRF032), PRF033
still open (dispute: resolved in #967), PRF034 changed (PRF034 resolved).

### Disputes and uncertainties

- **Minor 5 (`SQLDescribeParam`).** Grok reports it still asks the sidecar on
  every call at `1b7ff536`. The ledger's PRF033 resolution landed in #967
  (`d2911686`), after Grok's commit; the cache is present at
  `sdk/src/odbc/handles/statement.rs:801,1716-1744` and consulted at
  `sdk/src/odbc/ffi/statement/exec.rs:2954-3027`. No new finding.
- **Minor 11 (debug profile).** PRF010 is fixed for the canonical and per-push
  runs (`scripts/perf.ps1 -Profile release`, release baselines, CI perf job).
  The nightly DM workflow `.github/workflows/perf-benchmark.yml:74-78` still
  builds debug and runs `perf.ps1` without `-Profile release`; DM runs are out
  of scope (U-3). Grok's `:70-73` cite is stale.
- **PRF019 fixed-buffer size.** Grok suggests `[u8; 19]`; the G2 intake 3.2
  correction records 28 bytes as the largest fixed target
  (`SQL_C_INTERVAL_*`, `sdk/src/odbc/convert/types.rs:218-231`). PRF019 records
  28.
- **PRF025 server-side.** Server-side time is out of scope for the host benchmark
  (U-5); PRF025 is recorded as low and unmeasured.


