# Test-quality audit — agreed findings

Cumulative ledger of test-quality-audit findings (`TST` IDs). The audit covers
tautological or assertion-free tests, flaky timing and process-global state,
missing refusal and error-path coverage, baseline and `PENDING_REPLAY` drift,
tier placement, duplication across tiers, and test isolation.

The audit is read-only for source, tests, specs, baselines, configuration, and
queue state. Each accepted finding maps to one reviewable PR through the normal
roles. The two stage snapshots (`docs/testing/test-quality-map.md` and
`docs/testing/test-quality-review.md`) are git-ignored.

## Run header

- Date: 2026-12-27.
- Base commit: `2120401d` (worktree HEAD `5b18e94b`; the diff since base is
  audit deliverables and docs only, not test-relevant).
- Inputs: `docs/testing/test-quality-map.md` (cartographer),
  `docs/testing/test-quality-review.md` (evaluator), and the committed ledger
  below. No source, test, spec, baseline, or configuration changed.
- Counts: **0 carried open, 0 closed this run, 15 new, 0 disputed.**
- New this run: **TST001** (high, `Q-FLAKE`, tight wall-clock upper bounds),
  **TST002**–**TST006** (medium: 2 s `WAIT` bounds, fixed sleeps, idle-close negative
  windows, pending-replay `is_err()` only, perf tests not in CI), **TST007**–**TST015**
  (low).
- Prior ledger: the committed deliverable recorded no prior `TST` IDs; nothing
  to re-verify.

## Accepted

| ID | Sev | Category | Evidence | One line | Owning area |
|---|---|---|---|---|---|
| TST001 | high | Q-FLAKE | code-path | Deadline tests assert elapsed bounds only 1–1.8x the deadline | `test-harness/tests`, `sdk/abi-tests/tests` |
| TST002 | medium | Q-FLAKE | code-path | 2 s `WAIT` upper bounds on local fails-fast/cancel assertions | `test-harness/tests`, `test-harness/src/grpc_conformance.rs` |
| TST003 | medium | Q-FLAKE | code-path | Fixed sleeps used as synchronization with mock or worker | `test-harness/tests`, `sdk/abi-tests/tests` |
| TST004 | medium | Q-TAUT | code-path | Idle-close negative windows and reconnect race never prove a close | `test-harness/tests/grpc_idle_reuse.rs` |
| TST005 | medium | Q-TAUT | code-path | `PENDING_REPLAY` test asserts only `is_err()`, not the deviation | `test-harness/tests/function_baseline_replay.rs` |
| TST006 | medium | Q-TIER | code-path | `tools/perf` tests have no CI runner; clippy excludes the crate | `.github/workflows/ci.yml`, `scripts/gate.ps1` |
| TST007 | low | Q-TAUT | code-path | Two `tools/perf` tests are `#[ignore]` and never run | `tools/perf/src/report.rs`, `tools/perf/tests/mock_acceptance.rs` |
| TST008 | low | Q-ISOLATION | code-path | `TestRoot::drop` discards registry delete error | `test-harness/tests/setup_config_dsn.rs` |
| TST009 | low | Q-ISOLATION | code-path | Harness doc comment falsely says each test binary runs one test | `test-harness/src/lib.rs` |
| TST010 | low | Q-ISOLATION | code-path | OAuth tests remove `FLEX_ODBC_OAUTH_CACHE_ROOT` without restoring | `test-harness/tests/oauth_flows.rs` |
| TST011 | low | Q-FLAKE | code-path | `replay-scenarios.ps1` waits for a scenario with no timeout | `scripts/replay-scenarios.ps1` |
| TST012 | low | Q-TIER | code-path | `check-fixture-freeze.ps1 -PrBase` is not run in CI | `scripts/check-fixture-freeze.ps1`, `.github/workflows/ci.yml` |
| TST013 | low | Q-TIER | code-path | Hermetic script self-tests are not in the CI self-test list | `.github/workflows/ci.yml`, `scripts/*.ps1` |
| TST014 | low | Q-COVER | code-path | Comment claims a registry lock-count proof that does not exist | `test-harness/tests/fetch_call_cost.rs` |
| TST015 | low | Q-COVER | code-path | `tools/dm-proxy` is built in CI but has no tests | `tools/dm-proxy` |

### TST001 — high — `Q-FLAKE` — `code-path` — resolved

- **Evidence.** `test-harness/tests/ipc_deadline.rs:389` (`< 1800 ms` for a 1 s
  query timeout), `:452` (`< 1 s` for a 1 s teardown deadline), `:493`
  (`< 1800 ms`), `:519` (`< 600 ms` for a prompt `HY010`), `:92` (100 ms mock
  delay under a 2 s login deadline); `test-harness/tests/teardown_deadline.rs:26`
  (`UNDER_THE_FIXED_DEADLINE` 1500 ms), `:29` (`UNDER_THE_ATTRIBUTE_DEADLINE`
  1800 ms); `test-harness/tests/server_bounds.rs:318` (`< 1500 ms`), `:342`
  (`< 600 ms`); `test-harness/tests/grpc_conformance.rs:576` (1600 ms stub delay
  under a 1 s query timeout); `test-harness/tests/auth_wire.rs:1186,1208`
  (`>= 150 ms && < 2 s` for a 200 ms timeout);
  `sdk/abi-tests/tests/timeouts.rs:377` (`< 1 s`);
  `sdk/abi-tests/tests/launch.rs:620` (`< 15 s`), `:667` (20 s wait);
  `test-harness/tests/oauth_flows.rs:1781` (`>= 300 ms && < 2 s` for a 400 ms
  deadline).
- **Claim vs proof.** The tests claim to prove a 1 s (or 500 ms) deadline
  fires; they assert `elapsed` below a bound only 1–1.8x the deadline.
- **Problem.** Under parallel load a correct implementation can exceed the
  bound and fail spuriously. Repo memory records deadline tests and
  `launch_echoed_launch_material` flaking under parallel load. The SQLSTATE
  assertions already prove the deadline fired; the tight elapsed bound adds
  flake risk without adding proof.
- **Smallest proposed fix.** Raise the elapsed bounds to a generous multiple of
  the deadline (e.g., 5–10x) or assert the deadline via a deterministic
  clock/seam; keep the SQLSTATE and return-code assertions.
- **Scope.** One reviewable PR (`test-harness/tests/ipc_deadline.rs`,
  `test-harness/tests/teardown_deadline.rs`,
  `test-harness/tests/server_bounds.rs`,
  `test-harness/tests/grpc_conformance.rs`, `test-harness/tests/auth_wire.rs`,
  `test-harness/tests/oauth_flows.rs`, `sdk/abi-tests/tests/timeouts.rs`,
  `sdk/abi-tests/tests/launch.rs`).
- **Status.** resolved (2026-12-29, task TST001). Elapsed bounds raised to 5-10x or
  replaced with deterministic seams; SQLSTATE and return-code assertions kept.

### TST002 — medium — `Q-FLAKE` — `code-path` — resolved

- **Evidence.** `test-harness/src/grpc_conformance.rs:55` (`WAIT` = 2 s);
  `test-harness/tests/transport_runtime.rs:123,160,216,261`;
  `test-harness/tests/grpc_conformance.rs:354,423,490,536,643,981,994`;
  `test-harness/tests/oauth_flows.rs:1583,1646,1732,3165,3193`;
  `test-harness/tests/grpc_idle_reuse.rs:250` (`recv_timeout(WAIT)`).
- **Claim vs proof.** Fails-fast/cancel tests claim a local call returns
  promptly; they assert `elapsed < WAIT` where `WAIT` is 2 s.
- **Problem.** A 2 s ceiling on a local call can flake on a loaded runner; the
  tests already assert the SQLSTATE/return code, so the elapsed bound is a
  secondary promptness check.
- **Smallest proposed fix.** Raise the promptness ceiling to a generous value
  (e.g., 10 s) or use a deadline-based wait; keep the SQLSTATE assertions.
- **Scope.** One reviewable PR (`test-harness/tests/transport_runtime.rs`,
  `test-harness/tests/grpc_conformance.rs`,
  `test-harness/tests/oauth_flows.rs`,
  `test-harness/tests/grpc_idle_reuse.rs`).
- **Status.** resolved (2026-12-29, task TST002). `WAIT` raised from 2 s to 10 s
  in `test-harness/src/grpc_conformance.rs` and `test-harness/tests/oauth_flows.rs`;
  `join_bounded` in `transport_runtime.rs` now uses `WAIT`; SQLSTATE and
  return-code assertions kept.

### TST003 — medium — `Q-FLAKE` — `code-path` — resolved

- **Evidence.** `test-harness/tests/ipc_deadline.rs:579` (`sleep(200 ms)`
  before cancelling a queued statement); `test-harness/tests/teardown_deadline.rs:249`
  (`sleep(MOCK_HOLD)` 2 s); `test-harness/tests/statement_get_type_info.rs:1359`
  (`sleep(2 s)`), `:1396` (`sleep(800 ms)`), `:1445` (`sleep(200 ms)`);
  `test-harness/tests/stmt_state_conformance.rs:1724,1804` (`sleep(MOCK_HOLD)`);
  `sdk/abi-tests/tests/timeouts.rs:366` (`sleep(300 ms)` before freeing a spare
  statement).
- **Claim vs proof.** Tests use fixed sleeps to synchronize with the mock or a
  worker; they claim the state is ready after the sleep.
- **Problem.** Under load the sleep can be too short (race) or too long (slow
  suite). In `sdk/abi-tests/tests/timeouts.rs:366` the test can pass vacuously
  if the request has not reached the mock before the free; in
  `ipc_deadline.rs:579` and `statement_get_type_info.rs:1445` the cancel can
  miss the queued statement.
- **Smallest proposed fix.** Replace fixed sleeps with report/state polling
  (`wait_for_report`, `process_exited`, `wait_for_live`) or the mock's
  release-file protocol.
- **Scope.** One reviewable PR (`test-harness/tests/ipc_deadline.rs`,
  `test-harness/tests/teardown_deadline.rs`,
  `test-harness/tests/statement_get_type_info.rs`,
  `test-harness/tests/stmt_state_conformance.rs`,
  `sdk/abi-tests/tests/timeouts.rs`).
- **Status.** resolved (2026-12-29, task TST003). Fixed sleeps replaced with
  `wait_for_report`/state polling and the mock's release-file protocol across
  the listed harness tests; `sdk/abi-tests/tests/timeouts.rs` already waits for
  the `async-hold entered exec_direct` report before freeing the spare
  statement, with only a poll interval left in the wait helpers.

### TST004 — medium — `Q-TAUT` — `code-path` — resolved

- **Evidence.** `test-harness/tests/grpc_idle_reuse.rs:112-122` (`stays_live`
  only checks `live_connections()` during a fixed window), `:178,206,242`
  (250–300 ms window with a 50 ms idle timeout), `:268-315`
  (`reconnect_racing_an_idle_close_loses_nothing`).
- **Claim vs proof.** `stays_live` claims to prove the idle close is prevented;
  it only observes `live_connections()` for 250–300 ms with a 50 ms idle
  timeout. `reconnect_racing_an_idle_close_loses_nothing` claims to exercise a
  reconnect racing an idle close but never asserts an idle close occurred.
- **Problem.** A bug that delays the idle close past the window passes the
  negative tests; the race test can pass without exercising the race.
- **Smallest proposed fix.** Assert the close actually happens after disconnect
  in the positive test (`idle_close_reopens_on_the_next_connect` already waits
  for `live_connections() == 0`), and in the race test assert at least one
  cycle observed a close (or use a deterministic clock/seam).
- **Scope.** One reviewable PR (`test-harness/tests/grpc_idle_reuse.rs`).
- **Status.** resolved (2026-12-30, task TST004). The positive test waits for
  `live_connections() == 0` after disconnect; each negative test waits for the
  close after removing its preventing condition (disconnect for the connected
  handle and in-flight request, a 50 ms control env for the zero timeout); the
  race test waits for a close in cycle 0 and asserts at least one cycle
  observed a close.
- **Resolved.** task TST004, fixture commit `53985fa3`
  (`test-harness/tests/grpc_idle_reuse.rs`).

### TST005 — medium — `Q-TAUT` — `code-path` — resolved

- **Evidence.** `test-harness/tests/function_baseline_replay.rs:105-128`
  (`explicit_pending_entries_still_fail_replay` asserts only
  `replayed.is_err()` at `:121-126`);
  `test-harness/src/function_baseline_replay.rs:1036-1104` (`replay_scenario`
  returns `Err` for both a step mismatch and a runner error).
- **Claim vs proof.** The test claims every `PENDING_REPLAY` entry still fails
  for its documented deviation; it asserts only `replayed.is_err()`.
- **Problem.** A pending scenario that fails for a new/different reason (or a
  runner error) still passes; the documented deviation is not verified.
- **Smallest proposed fix.** Assert the error is a step mismatch (the
  step-mismatch error starts with `scenario '<name>':`; runner errors do not)
  and record/compare the failing step's SQLSTATE/return against the documented
  deviation; optionally add a structured expected-failure field to
  `PENDING_REPLAY`.
- **Scope.** One reviewable PR (`test-harness/tests/function_baseline_replay.rs`,
  `test-harness/src/function_baseline_replay.rs`).
- **Status.** resolved.
- **Resolved.** Fixture commits `ab4e5476`, `1386cb66`, and `a11754ba`;
  `explicit_pending_entries_still_fail_replay` asserts the step-mismatch prefix
  and failing step, and compares call/return/SQLSTATE against the structured
  expected failure on every `PENDING_REPLAY` entry. The mock sidecar now models
  the seven-column IRD query so the five IRD entries reach their documented
  LengthPtr deviation; `bind_parameter_execute_output_guid` stays pending with
  its documented expected failure (SQLExecute, SQL_ERROR, HY000) until the mock
  procedure output and Java sample land.

### TST006 — medium — `Q-TIER` — `code-path` — resolved

- **Evidence.** `.github/workflows/ci.yml:252` (clippy excludes
  `flex-odbc-perf`), `:561-578` (test jobs omit perf), `:968` (`perf` job runs
  `scripts/perf.ps1`); `scripts/gate.ps1` excludes perf.
- **Claim vs proof.** `tools/perf` unit and integration tests (74 src + 39
  tests) claim coverage of the perf tooling; no CI job runs
  `cargo test -p flex-odbc-perf`.
- **Problem.** Regressions in the perf crate's unit/integration tests are not
  caught by CI; the crate is also excluded from clippy.
- **Smallest proposed fix.** Add a `cargo test -p flex-odbc-perf --
  --test-threads=1` step (or a dedicated job) and include perf in clippy.
- **Scope.** One reviewable PR (`.github/workflows/ci.yml`,
  `scripts/gate.ps1`).
- **Status.** resolved (2026-12-29, task TST006). CI's `Unit tests` job runs
  `cargo test -p flex-odbc-perf -- --test-threads=1`, and `scripts/gate.ps1`
  and the CI `Build (debug)` job's clippy pass include `flex-odbc-perf`.

### TST007 — low — `Q-TAUT` — `code-path` — resolved

- **Evidence.** `tools/perf/src/report.rs:1569` (`#[ignore = "requires the
  checked-in Java/H2 baseline committed after implementation"]`);
  `tools/perf/tests/mock_acceptance.rs:1500` (`#[ignore]`); no CI command runs
  `cargo test -p flex-odbc-perf` (`.github/workflows/ci.yml:561-578,968`).
- **Claim vs proof.** The two tests claim Java/H2 baseline and DLL-trust-roots
  parity; their assertions never execute in CI.
- **Problem.** Even if TST006 adds `cargo test -p flex-odbc-perf`, these two tests
  remain unrun; the Java/H2 baseline and DLL-trust-roots parity assertions are
  unverified.
- **Smallest proposed fix.** Add a CI step that runs them with the required
  environment (checked-in Java/H2 baseline; `FLEX_ODBC_DLL` test-trust-roots
  DLL) or document them as manual.
- **Scope.** One reviewable PR (`tools/perf/src/report.rs`,
  `tools/perf/tests/mock_acceptance.rs`, `.github/workflows/ci.yml`).
- **Status.** resolved (2026-12-30, task TST007). Fixture commit `fef05ac5`
  removed the `#[ignore]` from `report.rs::java_h2_baseline_is_valid`, so CI's
  `Perf benchmark tests` step runs it, and made
  `mock_acceptance.rs::fetch_scan_rows` free the statement before
  `SQLDisconnect`. `dll_transport_parity` stays `#[ignore]` and now fails when
  `FLEX_ODBC_DLL` is unset; CI's `Unit tests` job downloads the
  `flex-odbc-debug-binaries` artifact from `Build (debug)` and runs the parity
  test with `FLEX_ODBC_DLL` pointed at `flex_odbc_test.dll`.

### TST008 — low — `Q-ISOLATION` — `code-path` — resolved

- **Evidence.** `test-harness/tests/setup_config_dsn.rs:79-83`
  (`platform_registry::delete(...).unwrap_or(())` in `TestRoot::drop`).
- **Claim vs proof.** `TestRoot::drop` claims to clean up the unique HKCU tree;
  it discards the delete error.
- **Problem.** A failed registry delete leaks HKCU keys silently; later runs
  see stale state.
- **Smallest proposed fix.** Record/assert the delete error (e.g., panic in
  `Drop` or log and fail the test).
- **Scope.** One reviewable PR (`test-harness/tests/setup_config_dsn.rs`).
- **Status.** resolved. `TestRoot::drop` panics with the path and Win32 error
  code on delete failure, and logs to stderr when already panicking.

### TST009 — low — `Q-ISOLATION` — `code-path` — resolved

- **Evidence.** `test-harness/src/lib.rs:8-10` ("Each test binary runs a single
  test, so the process-global environment variables ... cannot race with
  another test in the same process"); `DEVELOPMENT.md:1174-1176`
  (`--test-threads=1` requirement).
- **Claim vs proof.** The comment claims each test binary runs a single test;
  test binaries contain many tests and isolation depends on `--test-threads=1`.
- **Problem.** The comment can mislead a future test author into adding a
  parallel test.
- **Smallest proposed fix.** Correct the comment to state the
  `--test-threads=1` requirement.
- **Scope.** One reviewable PR (`test-harness/src/lib.rs`).
- **Status.** resolved. The harness doc comment now states that test binaries
  contain many tests and that isolation depends on `--test-threads=1`.

### TST010 — low — `Q-ISOLATION` — `code-path` — resolved

- **Evidence.** `test-harness/tests/oauth_flows.rs:96,154`
  (`remove_var(OAUTH_CACHE_ROOT)` on drop), `:111` and `:126` (direct
  `set_var`), `:2055` (direct `set_var` relying on `_seams` drop).
- **Claim vs proof.** `oauth_flows.rs` mutates `FLEX_ODBC_OAUTH_CACHE_ROOT` and
  removes it on drop; it does not save/restore a prior value.
- **Problem.** A pre-existing value (e.g., set by the developer or CI) is lost
  after the suite; `unusable_cache_root_does_not_fail_connect` sets the var
  directly at `:2055` and relies on `_seams` Drop to remove it.
- **Smallest proposed fix.** Use `EnvGuard` or save/restore the prior value in
  `begin()`/`CacheRoot`/the direct `set_var`.
- **Scope.** One reviewable PR (`test-harness/tests/oauth_flows.rs`).
- **Status.** resolved. `Seams` and `CacheRoot` now save the prior
  `FLEX_ODBC_OAUTH_CACHE_ROOT` via `EnvGuard` and restore it on drop.

### TST011 — low — `Q-FLAKE` — `code-path` — resolved

- **Evidence.** `scripts/replay-scenarios.ps1:120`
  (`$Run.Process.WaitForExit()` with no timeout); `Complete-Scenario`
  (`:117-134`); CI `client-simulator` job runs this script
  (`.github/workflows/ci.yml:693`).
- **Claim vs proof.** The script claims to run each scenario and report its
  exit; it waits unbounded for the process.
- **Problem.** A hung scenario hangs the CI `client-simulator` job until the
  job timeout; no per-scenario failure is reported.
- **Smallest proposed fix.** Add a bounded wait (e.g., `WaitForExit($timeoutMs)`
  and kill the process on timeout).
- **Scope.** One reviewable PR (`scripts/replay-scenarios.ps1`).
- **Status.** resolved. Each scenario is bounded by
  `-ScenarioTimeoutSeconds` (default 300 s); on expiry the process tree is
  killed, the log header records exit 124 and the timeout, and the async pipe
  drains are bounded after the kill.

### TST012 — low — `Q-TIER` — `code-path` — open

- **Evidence.** `scripts/check-fixture-freeze.ps1:11,19,156` (`-PrBase` PR
  mode); `.github/workflows/ci.yml:159` (CI runs only `-SelfTest`);
  `scripts/gate.ps1` does not run it; only caller found is
  `scripts/queue-runner/delivery.ps1:1996`.
- **Claim vs proof.** The script claims to guard frozen paths on PRs; CI runs
  only its self-test.
- **Problem.** A hand-edit of a frozen baseline/spec in a non-queue PR is not
  gated by CI; only the queue runner calls it.
- **Smallest proposed fix.** Add a CI step running
  `check-fixture-freeze.ps1 -PrBase` on pull_request events.
- **Scope.** One reviewable PR (`.github/workflows/ci.yml`).
- **Status.** open.

### TST013 — low — `Q-TIER` — `code-path` — resolved

- **Evidence.** `.github/workflows/ci.yml:164-189` (selected self-test list);
  hermetic switches not in that list: `scripts/build-sdk.ps1:55`,
  `scripts/dm-provisioning.ps1:596`, `scripts/test-dm.ps1:69`,
  `scripts/sample-conformance.ps1:38`, and the check guards' self-tests.
- **Claim vs proof.** The self-tests claim to cover the scripts; several
  hermetic `-SelfTest` switches have no CI runner.
- **Problem.** A regression in those scripts' self-test logic is not caught.
- **Smallest proposed fix.** Add the hermetic self-tests to the CI list or
  document why they are local-only.
- **Scope.** One reviewable PR (`.github/workflows/ci.yml`).
- **Status.** resolved. The CI Script self-tests job now runs the hermetic
  self-tests for `scripts/build-sdk.ps1`, `scripts/dm-provisioning.ps1`,
  `scripts/test-dm.ps1`, `scripts/start-sidecar.ps1`, and the check guards
  (`check-adr-grill`, `check-agent-docs`, `check-audit-deliverable`,
  `check-docs-export-surface`, `check-rs-line-budget`, `check-secrets`);
  `scripts/gate.ps1` mirrors the same list. `scripts/test-dm.ps1 -SelfTest` was
  repaired to run green on PowerShell 7.5+ (pass the key path to
  `CreateFromPemFile`, normalize `ConvertFrom-Json` timestamps back to ISO
  strings, and remove the throwaway parent key after the run-context case);
  `scripts/check-rs-line-budget.ps1` no longer coerces the `git show` line
  array to a string in `Get-LineCount`, so its `-SelfTest` passes.
  `scripts/sample-conformance.ps1 -SelfTest` stays local-only: it needs the
  built `flex-odbc-test-harness.exe` and `flex-odbc-mock-sidecar.exe`, which
  the Script self-tests job does not build; the sample-conformance jobs
  exercise the script against samples.

### TST014 — low — `Q-COVER` — `code-path` — resolved

- **Evidence.** `test-harness/tests/fetch_call_cost.rs:5-6` ("The registry lock
  count and the reused scratch buffers ... are proven by `sdk/` unit tests");
  scratch proof `sdk/src/odbc/ffi/statement/mod.rs:1415`; allocation proof
  `sdk/src/odbc/convert/text.rs:574,613`; no registry lock-count test found in
  `sdk/src`.
- **Claim vs proof.** The comment claims the registry lock count is proven by
  SDK unit tests; no such test exists.
- **Problem.** The lock-count claim is unverified; a regression in registry
  locking during fetch would not be caught.
- **Smallest proposed fix.** Add a unit test that counts registry locks during
  a fetch, or correct the comment.
- **Scope.** One reviewable PR (`test-harness/tests/fetch_call_cost.rs` or
  `sdk/src`).
- **Status.** resolved. The comment now states that the reused scratch buffers
  and the O(1) per-cell text allocations are proven by `sdk/` unit tests, and
  that the registry lock is released before any round trip by construction; no
  unit test counts registry locks.

### TST015 — low — `Q-COVER` — `code-path` — resolved

- **Evidence.** `tools/dm-proxy/src/lib.rs:1-60` (no `#[test]`/`#[cfg(test)]`);
  `.github/workflows/ci.yml:285` (built in CI).
- **Claim vs proof.** `tools/dm-proxy` is built in CI but has no tests; its
  env/log/forwarding logic is unverified.
- **Problem.** A bug in the diagnostic tool can mislead DM debugging.
- **Smallest proposed fix.** Add unit tests for `env_or`/`log_path`/
  `shim_diag_fields` and a smoke test that the DLL forwards a call.
- **Scope.** One reviewable PR (`tools/dm-proxy`).
- **Status.** resolved. `tools/dm-proxy/src/lib.rs` now covers `env_or`,
  `log_path`, and `shim_diag_fields` with unit tests, a `SQLGetDiagField` shim
  test, and a hermetic forwarding smoke test that compiles a fixture target
  cdylib and checks the forwarded call and log.

## Disputed — human decision required

None. The cartographer accepted all 15 findings in the counter-round; no
finding was rejected or disputed.

## Withdrawn (low, with evidence)

None.

## Rejected (non-actionable)

Refuted candidates from the evaluator's cold-read pass (the check that killed
each):

- `DEVELOPMENT.md:1208-1211` says async execution "Not covered yet":
  `test-harness/tests/async_execution.rs` has 17 tests in `conformance`; doc
  drift, not test quality.
- `DEVELOPMENT.md:332-402` test counts are stale: doc drift; counts may
  include/exclude Theory/Parameterized cases.
- `test-harness/tests/test_isolation.rs:17` proves only the fixture: specific
  leakage findings are TST008 and TST010.
- `scripts/test.ps1:305` `Invoke-ParallelEnvSelfTest` invocation unclear:
  called at `scripts/test.ps1:511` inside `Invoke-JobTimeoutSelfTest`.
- 74 `PENDING_REPLAY` reasons cite `docs/deferred.md`: `docs/deferred.md`
  exists and is tracked; `docs/deferred.md:1-6` says references remain valid;
  reasons are self-contained.
- `test-harness/tests/oauth_device_code.rs:456,499-501,568` timing: fake clock
  durations; no wall-clock assertion.
- `test-harness/tests/setup_provider.rs:208,212` 200 ms override: assertion
  bound is 3 s; 200 ms is the configured timeout under test.
- `tools/perf/tests/dm_script.rs:107` spawns 17 probes concurrently: no timing
  assertion; independent probes; covered by TST006.
- `DEVELOPMENT.md:336` rust-sample counts: doc drift.

## Accepted by design (not findings)

- `test-harness/tests/function_baseline_replay.rs:76` `pending > 0` guard:
  staleness guard; 74 entries are documented deviations
  (`test-harness/src/function_baseline_replay.rs:338-635`; CLAUDE.md deviation
  rule).
- `test-harness/tests/query_baseline_replay.rs:12` mock-vs-baseline circular:
  test claims SDK translation; JSON is the oracle (CLAUDE.md); mock mirrors it
  (`DEVELOPMENT.md:1194-1197`).
- `test-harness/tests/parameter_baseline_replay.rs:13` only 2 cases: golden
  parameter tier; conversion matrix is `statement_parameter_conversions.rs`
  (95 tests).
- `test-harness/tests/dm_cli.rs:41-191` usage errors only: `DEVELOPMENT.md:390`;
  DM tier is CI-only `test-dm.ps1` (CLAUDE.md).
- `sdk/abi-tests/tests/export_table.rs:119` helper/seam test: live export check
  is `:62-74`; helper test is a unit test of the seam classifier.
- `sdk/src/platform/winhttp.rs:763-768` real-TLS 307 `#[ignore]` and env-gated:
  documented `docs/test-specs/phase-10/secrets-auth.md:1118-1121`; CI runs it
  with `FLEX_ODBC_REAL_TLS=1` (`.github/workflows/ci.yml:597-598`).
- `test-harness/tests/one_run_cli.rs:76,96,120` error-message substrings: CLI
  wording is the contract.
- `sdk/abi-tests/tests/export_table.rs:77` no independent export oracle:
  checked-in export list is the contract; PE table is the actual.
- `test-harness/tests/workspace_lints.rs:1-7` and nine sibling source-scanning
  red-contract tests: red-contract tests for phase-11 specs.
- `test-harness/tests/function_baseline_replay.rs:68` `passed > 0` weak: exact
  replayable set pinned at `test-harness/src/function_baseline_replay.rs:4334`.
- `test-harness/src/function_baselines.rs:1161-1167` `step_matches` skips
  `role == "setup"`: setup return codes belong to SQL Server driver and are not
  portable.
- `test-harness/src/function_baseline_replay.rs:643` `JAVA_PENDING` empty:
  pinned by `java_pending_is_empty` at `:5205`.
- `test-harness/tests/query_fixture_schema.rs:6-12` red-contract test: frozen
  phase-0 spec contract.
- `test-harness/tests/cli_usage.rs:8` only retired `--grpc`: CLI is a test
  tool; `one_run_cli.rs` covers main paths.
- `test-harness/tests/cancel.rs:29-31,77-90,100-112` `WAIT` 10 s / retry loop:
  failure ceiling, not latency expectation.
- `test-harness/tests/async_execution.rs:3-6,20-21,98-115` `WAIT` 10 s /
  `POLL` 5 ms: deterministic release-file protocol.
- `test-harness/tests/setup_engine.rs:323` 200 ms provider timeout: configured
  timeout; asserts `ProviderError::Timeout`.
- `test-harness/tests/fixture_path_resolution.rs:33` 60 s `WAIT`: generous
  failure ceiling.
- `test-harness/tests/grpc_fixture.rs:19` 10 s `LISTEN_WAIT`: generous failure
  ceiling.
- `< 10s` bounds (`statement_more_results.rs:142`,
  `setup_schema_enumeration.rs:291`, `connection_browse_connect.rs:1149`,
  `statement_set_pos.rs:5446`, `stmt_state_conformance.rs:1694,1716,1765,1792`,
  `statement_get_type_info.rs:1350`, `ipc_deadline.rs:148,178,231,284,326`):
  loose failure ceilings.
- `join_bounded` 10 s (`sdk/abi-tests/tests/timeouts.rs:15-25`;
  `test-harness/tests/server_bounds.rs:74-83`): failure ceilings.
- `sdk/abi-tests/tests/common/mod.rs:644-689` `dll_path()` picks newest
  release/debug: documented `DEVELOPMENT.md:1168-1170`; `scripts/test.ps1`
  builds release first.
- `scripts/test.ps1:255` 900/1200 s job bounds: job timeouts; self-test asserts
  exit 124 and no live child.
- Process-global env/seams require `--test-threads=1`
  (`DEVELOPMENT.md:1174-1176`; file comments): documented; `test.ps1 -Parallel`
  uses process separation.
- `test-harness/src/lib.rs:424-637` `SidecarConfig` report synchronization:
  bounded polling; failure panics with report.
- Real DM behavior only in `scripts/test-dm.ps1`: CI-only DM tier (CLAUDE.md);
  `dm_cli.rs` hermetic.
- Real SQL Server/capture (`tools/sqlserver-baseline`): manual capture tool;
  frozen baselines; JSON oracle.
- Real OAuth network/browser/DPAPI (`oauth_flows.rs`, `oauth_device_code.rs`):
  scripted seams; real-TLS 307 is CI-only.
- Real Windows setup dialog/`odbcad32`
  (`connection_driver_connect_prompt.rs`): scripted dialog; `-SetupSmoke`
  manual.
- Installer tests skip non-elevated (`scripts/test-installer.ps1`): elevated CI
  job.
- Fuzz targets have no assertions (`fuzz/fuzz_targets/*`): weekly/manual
  workflow; not PR gate.
- Phase 12 specs map to scripts/CI/docs (`docs/test-specs/phase-12`): no
  dedicated Rust harness assertions.
- `scripts/sample-conformance.ps1:38` `-SelfTest` not in CI: script is
  exercised in CI against samples; self-test is local.
- `sdk/abi-tests/tests/common/mod.rs:644-689` stale release DLL guard:
  `dll_path()` documented.
- `tools/sqlserver-baseline` no tests: manual capture tool.
- `scripts/test-installer.ps1` fixed HKLM paths: elevated CI job; cleanup
  asserted.
- `scripts/test-dm.ps1` global registry: CI-only; `-VerifyCleanup`.

## Already known (owned by other ledgers)

None. The architecture (`F`), memory (`M`), security (`S`), and compliance (`C`)
ledgers were checked; none owns a test-quality concern raised here.

## Suggested order

Ranked by gate risk and coverage impact:

1. **TST001** — high; tight deadline bounds can fail the gate under parallel load.
2. **TST002** — medium; 2 s promptness bounds on local calls can flake the gate.
3. **TST003** — medium; fixed sleeps can race or pass vacuously.
4. **TST004** — medium; idle-close negative tests can pass when the close is broken.
5. **TST005** — medium; pending-replay test can pass on a runner error.
6. **TST006** — medium; perf crate tests and clippy are not in CI.
7. **TST007** — low; two ignored perf tests never run.
8. **TST011** — low; unbounded scenario wait can hang the CI job.
9. **TST012** — low; frozen-path guard not in CI for non-queue PRs.
10. **TST013** — low; hermetic script self-tests not in CI.
11. **TST008** — low; registry cleanup error discarded.
12. **TST010** — low; OAuth env var not restored.
13. **TST009** — low; misleading harness doc comment.
14. **TST014** — low; missing registry lock-count proof.
15. **TST015** — low; `tools/dm-proxy` untested.

## Queue handoff

Accepted bounded code findings TST001–TST015 are queued by the operator with
`scripts/queue-control.ps1 -AddTask` (this run printed the commands and task
JSON instead of editing `.local/queue/tasks.json`). Task IDs:
`test-quality-q1-deadline-bounds`, `test-quality-q2-wait-bounds`,
`test-quality-q3-fixed-sleeps`, `test-quality-q4-idle-close-proof`,
`test-quality-q5-pending-replay-deviation`,
`test-quality-q6-perf-tests-in-ci`, `test-quality-q7-ignored-perf-tests`,
`test-quality-q8-registry-cleanup-error`,
`test-quality-q9-harness-isolation-comment`,
`test-quality-q10-oauth-env-restore`,
`test-quality-q11-replay-scenario-timeout`,
`test-quality-q12-fixture-freeze-in-ci`,
`test-quality-q13-script-selftests-in-ci`,
`test-quality-q14-registry-lock-count-proof`,
`test-quality-q15-dm-proxy-tests`.

## Cumulative rule

This ledger is append-only. A repeated or scheduled run must merge, not
replace. Re-verify every prior `TST` ID, mark it `fixed` only with evidence, and
never renumber, reuse, or delete an ID. New findings continue the `TST` numbering
from the highest ID in this file.

Run the audit with `.\scripts\audit.ps1 -Kind test-quality` or
`/test-quality-audit`. The guard is
`.\scripts\check-audit-deliverable.ps1 -Deliverable docs/testing/agreed-findings.md -Prefix TST -BaselineRef HEAD`.
