# CI033 — CI speedup follow-ups (Phase 0)

Plan task: `CI033-ci-speedup-followups`. Host-local CI tooling task. This is not
an ODBC function: there is no ODBC reference URL or Reference digest, no SQL
Server capture, no `ScenarioDefinition`, no `REQUIRED_SCENARIOS` change, no
`test-data/expected` baseline, and no `PENDING_REPLAY`. No ODBC scenario replay
or baseline capture applies; the `odbc-test-author` skill's capture/replay steps
do not apply.

Tester owns this spec and the red self-test assertions in `scripts/gate.ps1`
(`Invoke-GateSelfTests`). The coder implements `.github/workflows/ci.yml`, the
`docs/tracking/items/2027-01/CI033-ci-speedup-followups.md` closure and
`docs/tracking/items.csv` regeneration, and the docs updates drafted below. The
tester does not edit `ci.yml`, `docs/tracking/items/`, `docs/audits/`,
`DEVELOPMENT.md`, `sdk/`, `proto/`, `samples/`, or `crates/`.

## Scope

In scope:

- `.github/workflows/ci.yml`: `build_debug` (combined cargo invocation) and
  `unit_test` (concurrent tail step).
- `scripts/gate.ps1` assertions in `Invoke-GateSelfTests`.
- This spec.
- Drafts (in this spec, applied by the coder):
  `docs/tracking/items/2027-01/CI033-ci-speedup-followups.md` closure,
  `DEVELOPMENT.md` CI description.

Out of scope:

- `scripts/run-test-binaries.ps1` (unchanged; the tail overlap is implemented
  inside the `unit_test` job, not in the runner).
- Wire, proto, ODBC behavior, `sdk/`, `samples/`.
- `crates/flex-odbc-server/src/tests.rs` is not in touches; a test-level flake
  fix is deferred to the architect (see Conflicts).
- Held follow-up: move the deps cache save (`save-deps: 'true'`) from
  `build_debug` to `build_release`. Not in this task; the item keeps the note.
- `docs/audits/ci/agreed-findings.md`: no new CI row. CI033 is a tracking item,
  not an audit ledger finding (the ledger's prior rows CI001-CI011 stay
  unchanged).

## Requirements and settled contract

### CI033-1 — `unit_test` tail commands overlap each other

Settled shape: the three commands that currently run as three sequential tail
steps (`Perf DLL transport parity`, `Proto schema compatibility guard`,
`TLS 307 tests`) run **concurrently in one `pwsh` step** placed after
`Unit tests` and `Assert an elevated runner`, and before
`Remove any leftover test CA`:

1. Step order in `unit_test`: `Unit tests` → `Assert an elevated runner` →
   `<tail step>` → `Remove any leftover test CA`. `Assert an elevated runner`
   stays a separate step before the tail step (the TLS 307 test needs
   elevation). `Remove any leftover test CA` keeps `if: always()` and stays
   last.
2. The tail step is one step with `shell: pwsh`, no step-level `env:` mapping,
   and its text contains the three labels `Perf DLL transport parity`,
   `Proto schema compatibility guard`, and `TLS 307 tests` (step name, comments
   or `Write-Host` lines) and the three commands verbatim as single lines:
   - `cargo test -p flex-odbc-perf --test mock_acceptance dll_transport_parity -- --ignored --test-threads=1`
   - `cargo test -p flex-odbc-proto --test schema_compat -- --test-threads=1`
   - `cargo test -p flex-odbc --lib winhttp_does_not_follow_a_307 -- --ignored --test-threads=1`
3. Environment isolation: each child gets only the variable its old step
   carried, set in the child process (not in the parent shell and not in a
   YAML `env:` map): perf gets `FLEX_ODBC_DLL` =
   `${{ github.workspace }}\artifacts\flex_odbc_test.dll` (the step text
   contains `FLEX_ODBC_DLL` and `artifacts\flex_odbc_test.dll`), proto gets
   `PROTO_COMPAT_BASE = origin/main`, TLS gets `FLEX_ODBC_REAL_TLS = 1`
   (regex `FLEX_ODBC_REAL_TLS\s*=\s*['"]?1`). `Start-Job` (separate pwsh
   process per job, `$env:` set inside the job scriptblock) and
   `Start-Process -PassThru -Environment @{...}` are both acceptable; a shared
   process that mutates `$env:` for all three children is not. No `$env:`
   assignment may appear outside the child blocks (no parent-shell assignment
   that every child would inherit), and with `Start-Job` each `$env:`
   assignment must sit in the child block that runs its command, one
   assignment per variable.
4. Concurrency: the step launches the three children without `-Wait` before
   waiting on any of them (`Start-Job` or `Start-Process -PassThru`).
5. Wait and failure: the step waits for all three (`Wait-Job`/`Receive-Job` or
   `Wait-Process`/`WaitForExit(`), surfaces failure from any non-zero exit
   (`$LASTEXITCODE` or `.ExitCode`, then `throw` or `exit <non-zero>`), and
   still reports the other children's result.
6. Coverage unchanged: same three cargo commands with same packages, tests,
   filters and `--test-threads=1`; `Unit tests` still runs the seven-package
   wave through `.\scripts\run-test-binaries.ps1 -Package ...`; no sequential
   per-package `cargo test -p ... -- --test-threads=1` command is added; the
   workspace member coverage guard is unchanged.

Chosen alternative: overlap the tail commands **with each other**, not with the
unit test wave. The wave runs cargo per binary through
`run-test-binaries.ps1` on the same `target` directory; launching the tail
cargo invocations while the wave is still compiling or running would contend
on the cargo target-dir lock and couple failure reporting, and would require
changing the runner (out of scope). The three tail commands already have all
their test binaries built by `Unit tests`, so concurrent freshness checks take
the cargo lock only briefly.

### CI033-2 — `build_debug` setup DLL build stays separate (combination investigated and rejected)

Original task action: combine the debug setup DLL build with the
harness/perf/sample/client-simulator cargo invocation. **Rejected after
investigation (review finding 0002, architect decision 0004).** Evidence:
`flex-odbc-setup` requests `flex-odbc` with `default-features = false`, but
`flex-odbc-test-harness`, `flex-odbc-perf`, and `flex-odbc-rust-sample` request
`default` (`driver-exports`), `sdk-internals`, `test-seams`, and
`test-trust-roots`; cargo unifies features across the shared `flex-odbc` rlib
in one invocation, so the combined build's setup DLL links that rlib and its
`flex_odbc_setup.dll.exp` lists the full ODBC driver ABI (`SQLAllocConnect`,
`SQLAllocEnv`, `SQLAllocHandle`, ... plus `ConfigDSN`/`ConfigDSNW`), while the
separate build's `.exp` lists only `ConfigDSN` and `ConfigDSNW`. That changes
the staged `flex_odbc_setup_debug.dll` exports and violates the task's "without
changing staged artifacts" and "no ODBC behavior change" constraints and the
setup DLL export invariant (`setup/flex_odbc_setup.def`, `sdk/Cargo.toml`
driver-exports comment, `sdk/abi-tests/tests/setup_exports.rs`
`setup_dll_exports_exactly_config_dsn_and_config_dsnw`).

Settled shape:

1. `flex-odbc-setup` keeps its own invocation, exactly
   `run: cargo build -p flex-odbc-setup` (no other `-p`, no other flags, same
   `target\debug` output so the staging step reads `flex_odbc_setup.dll`).
2. The harness, perf tool, Rust sample, and client simulator stay in one
   four-package invocation: `run: cargo build` with `-p flex-odbc-test-harness`,
   `-p flex-odbc-perf`, `-p flex-odbc-rust-sample`, `-p client-simulator`
   (package order is not significant). No `flex-odbc-setup` may appear in that
   line or in any `cargo build` line alongside another `-p` package.
3. No other separate builds: no `cargo build -p flex-odbc-test-harness -p flex-odbc-perf`,
   no separate `-p flex-odbc-rust-sample`, no separate `-p client-simulator`,
   no `Build Rust sample sidecar` step, and no fifth `cargo build` line.
4. `build_debug` has exactly four `cargo build` lines:
   - `cargo build -p flex-odbc --features test-trust-roots --target-dir target\test-dll`
   - `cargo build -p flex-odbc-setup`
   - the four-package combined line above
   - `cargo build --release --manifest-path tools\dm-proxy\Cargo.toml`
5. Staged artifacts unchanged (the staging step keeps every copy and check):
   `flex-odbc-test-harness.exe`, `flex-odbc-mock-sidecar.exe`,
   `rust-sidecar.exe`, `client-simulator.exe`,
   `target\test-dll\debug\flex_odbc.dll` → `flex_odbc_test.dll`,
   `target\debug\flex_odbc_setup.dll` → `flex_odbc_setup_debug.dll`,
   `tools\dm-proxy\target\release\flex_odbc_dm_proxy.dll`, upload
   `flex-odbc-debug-binaries` with `path: artifacts`.

A separate `--target-dir` for the setup build would also avoid feature
unification in principle, but the gate pins the plain separate
`cargo build -p flex-odbc-setup` form because it keeps the staging path
unchanged; revisit only with a new fixture revision.

### CI033-3 — `flex-odbc-server/flex_odbc_server` flake investigated and fixed or documented

Evidence (main CI run 53309881736, 2027-01-02, commit e465fc79): the
`flex-odbc-server/flex_odbc_server` test binary failed its first attempt in
the throttle-3 wave (15.0 s, exit 101) and passed on the serial retry (11.8 s).
The binary has 111 tests and passes single-threaded in ~10.1-11.5 s locally.
The +3.2 s failure run is consistent with a run that reached an assertion
failure late, not a compile or launch error.

Source review (`crates/flex-odbc-server/src/tests.rs`,
`crates/flex-odbc-server/src/server.rs`, `session.rs`, `test_support.rs`): the
suite uses real timers (`WAIT = 10 s`, `wait_live` 10 ms polling, 50-300 ms
sleeps) and asserts timing windows that shrink under CPU contention with two
other test binaries in the throttle-3 wave. Candidate tests, strongest first:

1. `connected_session_activity_resets_the_connected_idle_timer` (cap 200 ms;
   sleeps 100 ms + call + sleeps 100 ms, asserts live == 1; only ~100 ms slack
   before the idle watcher closes the session, and a stalled first call can
   pass the cap before `touch()`).
2. `reap_finished_tasks_removes_only_completed_entries` (two 50 ms sleeps
   followed by `is_finished()` asserts).
3. `idle_channel_is_closed_and_cleaned_up` (idle 100 ms; `wait_live(1)` after
   the call can miss the live window under a stall).
4. Call-deadline tests (call timeout 100 ms vs 800 ms bound: 8x margin).
5. `run_concurrency_limit_case` (300 ms sleep then snapshot `finished_early`).

Local reproduction attempts (all passed, 0 failures, no reproduction):
39 full `flex_odbc_server` single-threaded binary runs (1 baseline, 6 + 12 +
20 under concurrent `flex-odbc` host test/build load); 24 runs of the four
`connected_session` tests; 16 runs of the activity-restart test alone; 16 runs
of that test under a background build. The flake did not reproduce locally.

Best-supported hypothesis (documented, not fixed): under throttle-3 wave load,
`flex_odbc_server`'s timing-window tests contend for CPU and one of the
200 ms / 100 ms / 50 ms windows above closes before the test observes it,
failing late (~15 s run) with exit 101; the serial retry passes because it
runs alone. `connected_session_activity_resets_the_connected_idle_timer` is
the strongest candidate.

Acceptance (either is valid; `documented` is the expected disposition because
`crates/flex-odbc-server/src/tests.rs` is outside touches):

- `fixed`: the coder changes the flaky test's synchronization (e.g. derives
  the sleep from the cap with margin or waits on a deterministic condition)
  and the item's `- Flake:` record names the test and the fix; or
- `documented`: the item closing the task carries a `- Flake:` bullet with
  `flex_odbc_server`, the observed run evidence (`exit 101`, `serial retry`),
  the candidate test name
  `connected_session_activity_resets_the_connected_idle_timer`, the cause or
  hypothesis, and the word `documented` (and the local-repro evidence).
  A fix must not only raise a timeout; it must name the race it closes.

The CI033 item must be closed: `state: resolved`,
`status_text: resolved (2027-01-02)`, and a
`- Resolved (2027-01-02):` bullet naming the tail overlap (`tail`,
`concurrent`) and `flex-odbc-setup`.

## Gate self-test assertions

Self-test-local helpers added in `Invoke-GateSelfTests`:

- `Get-CiJobStepBlocks` — splits a job block into steps on `^ {6}- ` lines
  (ci.yml job steps); `Get-CiActionStepBlocks` only splits 4-space composite
  action steps and is not used for ci.yml job steps.
- `Find-CiStepIndex` — index of the first step containing a given substring.

Assertions:

- `ci-unit-tests-tail-overlap` (new, revised for review finding 0003): finds
  the steps containing the three commands and requires the same index, after
  `Unit tests` and `Assert an elevated runner`, before
  `Remove any leftover test CA`; step `shell: pwsh`; no `^ {8}env:` mapping;
  the three labels; `FLEX_ODBC_DLL` + `artifacts\flex_odbc_test.dll`,
  `PROTO_COMPAT_BASE` + `origin/main`, `FLEX_ODBC_REAL_TLS = 1`; per-child
  env isolation (every `$env:` assignment sits inside a `Start-Job` /
  `Start-Process` child block, never in the parent shell; with `Start-Job`
  each variable is assigned once inside the child block that runs its
  command; a `Start-Process -Environment` implementation has no `$env:`
  assignments and passes via the zero-assignment branch); a concurrent launch
  (`Start-Process` with `-PassThru` and no `-Wait`, or `Start-Job`); a wait
  (`Wait-Process`, `Wait-Job`, `WaitForExit(`, or `Receive-Job`); exit
  aggregation (`.ExitCode` or `$LASTEXITCODE`, and `throw` or `exit <n>`).
- `ci-build-debug-single-rust-build` (updated for review finding 0002):
  requires exactly one `cargo build -p flex-odbc-setup` line (own invocation,
  no other flags) and exactly one four-package `cargo build` line whose `-p`
  set is exactly `flex-odbc-test-harness`, `flex-odbc-perf`,
  `flex-odbc-rust-sample`, `client-simulator`, with no `flex-odbc-setup`
  combined into any multi-package `cargo build` line; exactly four `cargo
  build` lines in `build_debug` with the test-DLL and dm-proxy lines
  unchanged; no `Build Rust sample sidecar`, no separate rust-sample or
  client-simulator builds; the full staging list and
  `flex-odbc-debug-binaries` / `path: artifacts` unchanged.
- `ci033-server-flake-documented` (new): the CI033 item is `state: resolved`,
  `status_text: resolved`, has a `- Flake:` bullet containing
  `flex_odbc_server`,
  `connected_session_activity_resets_the_connected_idle_timer`, `exit 101`,
  `serial retry`, `cause` or `hypothesis`, and `documented` or `fixed`; and a
  `- Resolved (...):` bullet containing `tail`, `concurrent`,
  `flex-odbc-setup`, `rejected`, and `feature` (records that combining the
  setup build was rejected because feature unification changes the setup DLL
  exports).
- `ci-unit-tests-keep-build-debug` (updated, stays green): the
  `PROTO_COMPAT_BASE` / `FLEX_ODBC_REAL_TLS` checks accept either YAML
  `KEY: value` or PowerShell `KEY = value` form so the env vars can move
  inside the combined tail step; all other checks unchanged.

Red-before evidence:
- Original fixture run against the pre-implementation `ci.yml` and open item:
  `ci-unit-tests-tail-overlap` failed (sameStep=False perf=8 proto=9 tls=11);
  `ci-build-debug-single-rust-build` failed (combined=False
  packageBuildLines=2, otherBuilds=False buildLines=4);
  `ci033-server-flake-documented` failed (state=False flake=False
  resolved=False); all other self-tests passed.
- Revised fixture run against the current implementation commit 2b5e7d55
  (five-package combined build incl. `flex-odbc-setup`, concurrent Start-Job
  tail step with `$env:` inside each scriptblock, item resolved with the old
  combined-build resolution bullet): `ci-unit-tests-tail-overlap` passes (env
  isolation verified); `ci-build-debug-single-rust-build` fails red
  (setup=False combined=False noCombinedSetup=False otherBuilds=False
  buildLines=3 staging=True); `ci033-server-flake-documented` fails
  (resolved=False, missing `rejected`/`feature`); all other self-tests pass.
  After the coder moves `flex-odbc-setup` back to its own invocation and
  updates the `- Resolved` bullet and DEVELOPMENT.md/frozen-spec text, all
  three pass.

## Docs drafts (applied by the coder)

`DEVELOPMENT.md` (`build_debug` paragraph): state that `build_debug` keeps the
debug setup DLL in its own `cargo build -p flex-odbc-setup` invocation (the
combination with the other debug packages was investigated and rejected because
cargo feature unification would change the setup DLL exports), builds the test
harness, mock sidecar, Rust sample sidecar, client simulator, and debug perf
tool in one cargo invocation (plus the test DLL and dm-proxy), and that the
`Rust tests` job runs the perf DLL transport parity, proto schema
compatibility guard, and TLS 307 checks concurrently in one step after the
unit test wave with each child in its own process environment.

`docs/tracking/items/2027-01/CI033-ci-speedup-followups.md` closure (replace
`state:`/`status_text:` and append bullets before `- Landed in:`; the `- Flake:`
bullet must stay on one top-level `- Flake:` line for the gate extraction):

```markdown
state: resolved
status_text: resolved (2027-01-02)
```

```markdown
- Flake: flex_odbc_server failed once in main CI run 53309881736 (exit 101, 15.0 s) and passed on the serial retry (11.8 s; 111 tests, ~10-11.5 s single-threaded). Local reproduction attempts (39 full binary runs, 24 connected_session runs, 32 activity-restart runs including under build/test load) all passed. Best-supported hypothesis: under throttle-3 wave CPU contention a real-timer window closes late in the run, strongest candidate connected_session_activity_resets_the_connected_idle_timer (200 ms cap with ~100 ms slack), then reap_finished_tasks_removes_only_completed_entries (50 ms), idle_channel_is_closed_and_cleaned_up (100 ms), and the 100 ms call-deadline tests; documented here; a deterministic-wait fix in crates/flex-odbc-server/src/tests.rs is deferred because that file is outside this task's touches.
- Resolved (2027-01-02): unit_test runs the perf DLL parity, proto schema compatibility guard, and TLS 307 commands concurrently in one pwsh tail step after Unit tests and the elevated-runner assert, each child in its own process with only its own environment variable and any-failure exit; combining the debug setup DLL build with the harness/perf/Rust sample/client simulator cargo invocation was investigated and rejected because flex-odbc feature unification changes the setup DLL exports (full ODBC ABI instead of ConfigDSN/ConfigDSNW), so build_debug keeps flex-odbc-setup as its own cargo build -p flex-odbc-setup invocation alongside the four-package invocation, with the test DLL, dm-proxy, and staged artifacts unchanged; the flex_odbc_server flake is documented above; gate assertions (ci-unit-tests-tail-overlap, ci-build-debug-single-rust-build, ci033-server-flake-documented) and docs updated.
```

Frozen spec annotations (revised for review finding 0002):
`docs/test-specs/phase-0/ci-workflow-dedup-cleanup.md` — the CI033 note on
`ci-build-debug-single-rust-build` must say `flex-odbc-setup` stays its own
`cargo build -p flex-odbc-setup` invocation (combining it into the
four-package invocation was investigated and rejected because feature
unification changes the setup DLL exports), not that the same invocation
builds five packages. `docs/test-specs/phase-0/ci-critical-path-gate-parity.md`
— the CI033 tail note adds that each child's `$env:` assignment is checked
inside its own child block. `docs/test-specs/phase-11/ci-gate-parity.md` —
the CI033 note on `PROTO_COMPAT_BASE` stays as written (child process env).

Regenerate `docs/tracking/items.csv` with `.\scripts\update-tracking.ps1`
(do not hand-edit it) and check with `.\scripts\check-tracking.ps1`.

## Replay / verification plan

Workflow/scripts task: no ODBC scenario replay, no SQL Server capture, no
baseline fixture, no `PENDING_REPLAY`. Each requirement maps to one gate
self-test ID:

| Requirement | Test ID | Command |
|---|---|---|
| CI033-1 tail commands concurrent in one pwsh step, ordered after elevated assert and before CA cleanup, per-child env isolation (`$env:` only inside child blocks), any-failure exit | `ci-unit-tests-tail-overlap` | `.\scripts\gate.ps1 -SelfTest` |
| CI033-1 coverage/env isolation unchanged (runner packages, no sequential commands, perf/proto/TLS commands and env values present, guard, staging, CA cleanup) | `ci-unit-tests-keep-build-debug` | `.\scripts\gate.ps1 -SelfTest` |
| CI033-2 separate `cargo build -p flex-odbc-setup` plus four-package combined build (harness+perf+sample+client simulator), setup never combined, four cargo builds total, staged artifacts unchanged | `ci-build-debug-single-rust-build` | `.\scripts\gate.ps1 -SelfTest` |
| CI033-3 flake investigated and item closed with `- Flake:` (or fixed) and `- Resolved` records incl. rejected combined setup build | `ci033-server-flake-documented` | `.\scripts\gate.ps1 -SelfTest` |
| Runner and script self-tests unchanged by this task | existing `test-runner-wiring` plus runner self-test | `.\scripts\gate.ps1 -SelfTest`; `.\scripts\run-test-binaries.ps1 -SelfTest` |
| Docs/tracking consistency after coder applies drafts | docs checks | `.\scripts\check-tracking.ps1`; `.\scripts\gate.ps1` |

## Verification commands

- `.\scripts\gate.ps1 -SelfTest` — before implementation:
  `ci-unit-tests-tail-overlap`, `ci-build-debug-single-rust-build`, and
  `ci033-server-flake-documented` fail; everything else passes. On the revised
  fixture against the coder's 2b5e7d55 implementation: tail-overlap passes,
  build-debug fails red until the setup build is separated, and the closure
  assertion fails until the `- Resolved` bullet records the rejected
  combination. After the revision all pass.
- `.\scripts\run-test-binaries.ps1 -SelfTest` — runner unchanged, passes.
- `.\scripts\check-tracking.ps1` — after `update-tracking.ps1`, item state and
  CSV agree.
- `.\scripts\gate.ps1` — full local gate (docs/scripts diff skips Rust tiers).

## Conflicts / pending

- Reviewer finding 0002 (medium, accepted by architect decision 0004):
  combining `-p flex-odbc-setup` into the four-package invocation was
  investigated and rejected — feature unification adds `driver-exports`,
  `sdk-internals`, `test-seams`, and `test-trust-roots` to the setup DLL, so
  its exports change from `ConfigDSN`/`ConfigDSNW` to the full ODBC ABI. The
  setup DLL build stays its own `cargo build -p flex-odbc-setup` invocation.
- Reviewer finding 0003 (low, accepted): `ci-unit-tests-tail-overlap` now
  checks per-child env isolation (no `$env:` assignment outside child blocks;
  each variable assigned inside the child block running its command).
- `crates/flex-odbc-server/src/tests.rs` is outside touches, so a test-level
  fix for the timing race cannot land in this task; the item documents the
  flake and the candidate test. If the architect wants the deterministic-wait
  fix, route a follow-up item for `crates/flex-odbc-server/src/tests.rs`.
- `docs/audits/ci/agreed-findings.md` gets no new row: CI033 is a tracking
  item, and `scripts/check-audit-deliverable.ps1` keeps prior CI001-CI011
  rows. Record if the architect disagrees.
- Held follow-up stays out of scope: move `save-deps: 'true'` from
  `build_debug` to `build_release` only after re-measuring.
- Existing frozen specs `docs/test-specs/phase-0/ci-critical-path-gate-parity.md`,
  `docs/test-specs/phase-0/ci-workflow-dedup-cleanup.md`, and
  `docs/test-specs/phase-11/ci-gate-parity.md` describe the old sequential
  tail steps and four-package combined build; the coder (or a follow-up
  fixture revision) adds short CI033 annotations to those CJ/CI rows.
- No capture contradicts an ODBC reference; no ODBC reference applies.
