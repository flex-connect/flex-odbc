# Async worker module pin (Phase 0, tooling)

Plan task: `refactor-m8-async-worker-pin`. Finding: accepted memory finding M8
(low) in `docs/audits/memory/agreed-findings.md` (section "### M8", lines 359-385;
the `M8` row at line 84 and the "Ours-only findings (missed by Grok)" row at
line 1361).

This is a **tooling** fixture, not an ODBC function capture. There is no ODBC
reference URL and no Reference digest is needed: this is a behavior-preserving
refactor with no ODBC behavior, SQLSTATE, or wire-protocol change. There is no
SQL Server scenario, no `ScenarioDefinition`, no `REQUIRED_SCENARIOS` change, no
baseline JSON, no `PENDING_REPLAY` work, and no `docs/archive/deferred/open.md` change.
Nothing under `tools/sqlserver-baseline/`, `test-data/expected/`, `proto/`,
`samples/`, `scripts/`, or `docs/archive/deferred/open.md` changes. The tester changes
only this spec and `test-harness/tests/async_worker_pin.rs`; the coder implements
the pin in `sdk/src/platform/windows.rs` and `sdk/src/odbc/async_exec.rs`, adds
the required unit tests in `sdk/src/odbc/async_exec.rs`, and updates the M8
status lines in `docs/audits/memory/agreed-findings.md` only.

## Scope

In scope (behavior-preserving refactor; no wire, server, or ODBC behavior
change):

1. **Pin the host module before spawning the async worker.** Add a `PinSite`
   variant for the async worker (`PinSite::AsyncWorker`, a distinct bit; the
   example value is `AsyncWorker = 4`) in `sdk/src/platform/windows.rs`, and
   call `crate::platform::pin_module(PinSite::AsyncWorker)` in `start_worker`
   (`sdk/src/odbc/async_exec.rs`) before `std::thread::Builder::new()`
   `.name("flex-odbc-async")` spawns the detached worker.
2. **Pin failure follows the existing failure pattern.** If `pin_module`
   returns `Err`, clear the in-flight async state (`stmt.clear_async()`), set
   the existing `SqlState::GeneralError` diagnostic with the existing
   "Internal error: the asynchronous worker could not be started" message on
   the statement, and return `SQL_ERROR` without spawning a thread. (`pin_module`
   returns `PlatformError::ModulePin`; its error text is not added to the
   diagnostic, matching the existing spawn-failure branch.) Do not add a fault
   injection seam.
3. **Order after the in-flight gate.** Call `pin_module` after `begin_async`
   succeeds and before the spawn, so the already-in-flight `SQL_ERROR`/`HY010`
   path (`async_exec.rs:99-106`) is unchanged and `clear_async` has a state to
   clear on a pin failure.
4. **Implementation surface.** `sdk/src/platform/windows.rs` (`PinSite` enum;
   the bit value `4` is the example, any unused bit is acceptable),
   `sdk/src/odbc/async_exec.rs` (the pin call plus the required unit tests),
   and the M8 status in `docs/audits/memory/agreed-findings.md`: the `**Status:** open.`
   line in the M8 section (the M9/M6 fixed-status pattern: `fixed (2026-12-28)`
   with code location, unit tests, and fixture) and the
   ``| M8 | Detached async worker holds `Arc<Statement>` and is not module-pinned | open |``
   row in the "Ours-only findings (missed by Grok)" table. No public API change
   is required; `PinSite` and `pin_module` are already `pub(crate)`.

Out of scope:

- No join/wait on `SQLFreeHandle(ENV)`, `SQLDisconnect`, or statement free, no
  change to the detached-worker lifetime, and no change to the `Arc<Statement>`
  hold; M8's fix boundary is the module pin only.
- No change to async startup, polling, completion, cancellation, deadlines,
  worker naming, panic handling, or diagnostics other than reusing the existing
  `GeneralError` message on pin failure.
- No new dependency; no change to `Cargo.toml`/`Cargo.lock`.
- No wire-protocol, sidecar, mock, sample, export-list, scenario, baseline, or
  conformance change.
- No change to `docs/archive/deferred/open.md` (M8 is a memory finding, not a DEF
  entry); no `.claude/` writes.

## Base state (re-verified at branch base `b17367c9`)

- `sdk/src/odbc/async_exec.rs:91-135` — `start_worker`; `:99-106` the
  `begin_async` gate returns `SQL_ERROR`/`HY010` when an operation is already in
  flight; `:107-124` clones `Arc<Statement>`, spawns the `flex-odbc-async`
  thread, and drops the `JoinHandle`; `:125-133` the spawn-failure arm calls
  `clear_async`, sets `SqlState::GeneralError` with "Internal error: the
  asynchronous worker could not be started", and returns `SQL_ERROR`.
- `sdk/src/odbc/async_exec.rs` has no `pin_module` call and no `mod tests`.
- `sdk/src/platform/windows.rs:109-116` — `PinSite` enum has `Presenter = 1`,
  `Launcher = 2`, `Transport = 3` (no async-worker variant).
- `sdk/src/platform/windows.rs:118-120` — `PINNED_SITES` bitmask;
  `:122-158` `pin_module(site)` sets the site's bit with
  `GetModuleHandleExW(FROM_ADDRESS | PIN)`, is idempotent per site, and returns
  `PlatformError::ModulePin` on failure; `:160-165` `pinned_sites()` is
  `pub(crate)` and `#[cfg(test)]`.
- `sdk/src/platform.rs:48` re-exports `PinSite`, `pin_module`; `:49-50`
  re-exports `pinned_sites` for `cfg(all(windows, test))`.
- Existing long-lived-thread patterns: `sdk/src/ipc/grpc.rs:183-190`
  (`PinSite::Transport`), `sdk/src/launcher.rs:727-732` and `:1253`
  (`PinSite::Launcher`), `sdk/src/platform/windows.rs:774` (`PinSite::Presenter`).
  Existing pin-test patterns: `sdk/src/ipc/grpc.rs:2418-2427`,
  `sdk/src/launcher.rs:1691-1699`, `sdk/src/platform.rs:850-855`.

## Target contract

- `PinSite` has an async-worker variant (`PinSite::AsyncWorker`, for example
  `AsyncWorker = 4`), distinct from `Presenter`, `Launcher`, and `Transport`.
- `start_worker` calls `crate::platform::pin_module(PinSite::AsyncWorker)`
  before spawning the worker thread, after `begin_async` succeeds.
- On pin failure: `stmt.clear_async()`, the existing `SqlState::GeneralError`
  diagnostic ("Internal error: the asynchronous worker could not be started"),
  and `SQL_ERROR`; no thread is spawned; the statement is not left in flight.
- On pin success the behavior is unchanged: the worker thread is named
  `flex-odbc-async`, enters `WorkerGuard`, runs the body under
  `catch_unwind` (a panic posts the existing `GeneralError` "Internal error: a
  panic was caught at the ODBC boundary" and returns `SQL_ERROR`), calls
  `finish_async(return_code)`, and `start_worker` returns
  `SQL_STILL_EXECUTING`.
- The in-flight gate (`begin_async` false) still returns `SQL_ERROR`/`HY010`
  with the existing "Function sequence error: an asynchronous operation is
  already in flight" diagnostic, unchanged.
- The spawn-failure branch is unchanged (`clear_async`, the same `GeneralError`
  message, `SQL_ERROR`).
- `pin_module` remains idempotent per site; a second worker start in the same
  process does not fail or re-pin.

## Required coder unit tests

The pin bit cannot be observed from the test-harness crate: `pinned_sites()` is
`pub(crate)` and `#[cfg(test)]`. The **red pin assertion** is therefore an
in-crate unit test in a new `#[cfg(test)] mod tests` in
`sdk/src/odbc/async_exec.rs`; the `test-harness` fixture is a green
behavior-preservation guard.

- **Red pin assertion — `start_worker_pins_the_module_before_spawning` (in
  `sdk/src/odbc/async_exec.rs`):** construct an `Arc<Statement>` with
  `Statement::new(StmtId::from(1), Connection::for_test(2))`, call
  `start_worker(&stmt, "SQLExecDirect", || SQL_SUCCESS)`, assert it returns
  `SQL_STILL_EXECUTING`, and assert
  `crate::platform::pinned_sites() & (1 << crate::platform::PinSite::AsyncWorker as u32) != 0`.
  Then poll `stmt.poll_async()` with a bounded deadline until
  `AsyncPoll::Done(SQL_SUCCESS)` so the worker finishes before the test
  returns. Do not assert the bit is clear before `start_worker`:
  `PINNED_SITES` is a monotonic process-global and another test may have set
  it. Fails before implementation (no `AsyncWorker` variant and no pin call);
  green after. Pattern: `sdk/src/ipc/grpc.rs:2418-2427`,
  `sdk/src/launcher.rs:1691-1699`.
- **Green guard — `start_worker_keeps_the_in_flight_gate_before_pinning` (in
  `sdk/src/odbc/async_exec.rs`):** with `stmt.begin_async("SQLExecDirect")` set,
  `start_worker` still returns `SQL_ERROR`, the original tag is retained
  (`stmt.async_tag() == Some("SQLExecDirect")`), and `poll_async()` is still
  `AsyncPoll::Running` (no worker was started). Clear with `stmt.clear_async()`.
  Green on the current tree; guards that inserting the pin does not disturb the
  existing gate or overwrite an in-flight operation.
- **Pin-failure arm:** no `GetModuleHandleExW` fault-injection seam exists and
  none is required. The coder implements the `Err` arm exactly as the spawn
  failure arm (clear async state, existing `GeneralError` diagnostic, return
  `SQL_ERROR`, no spawn); there is no unit test for a forced pin failure, and
  the acceptance is code review plus the compile-time pin test above.
- Existing `Transport`, `Launcher`, and `Presenter` pin tests
  (`the_transport_pins_the_module_before_the_first_spawn`,
  `starting_the_idle_thread_pins_the_module_first`, and the presenter test)
  stay green unchanged.

## Acceptance

From the repository root in PowerShell 7:

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test -q -p flex-odbc --lib odbc::async_exec::tests -- --test-threads=1
cargo test -q -p flex-odbc-test-harness --test async_worker_pin -- --test-threads=1
.\scripts\gate.ps1
```

All must be green. The existing unit, ABI, SDK conformance, and golden suites
in `gate.ps1` are the behavior regression oracle and must stay green.

## Test contract

`test-harness/tests/async_worker_pin.rs` is the executable form of the
behavior-preservation half of this spec. It cannot observe the pin bit
(`pinned_sites()` is `pub(crate)` and `#[cfg(test)]`), so it does not replace
the red in-crate unit test above. It drives the linked SDK through FFI
(`LibraryDriver`) against the mock sidecar's deterministic
`async-hold-exec-direct` mode with a release file (no wall-clock hold) and
reads the mock report (`async-hold entered exec_direct`, `request exec_direct`,
`async-hold released exec_direct`). Every wait is bounded by a 10 s deadline
with a 5 ms poll; the release file is removed after each operation; handles
and the fixture environment guard are cleaned up. Tests hold a `static Mutex`
for their whole body because `SidecarConfig` mutates process-global
`MOCK_SIDECAR_*` variables; acceptance also runs `--test-threads=1` like
`async_execution.rs`. No dependency is added and no internal helper is pinned.

| Test | Assertion |
| --- | --- |
| `async_exec_direct_success_is_unchanged` | With async ON and the mock holding `exec_direct`: first `SQLExecDirect` returns `SQL_STILL_EXECUTING`, the mock reports the hold entered, a repeated poll stays `SQL_STILL_EXECUTING` with exactly 1 `request exec_direct` and diagnostic count 0; after the release file appears it completes `SQL_SUCCESS`, `SQLNumResultCols` is 1, still 1 request, diagnostic count 0, and the mock reports the hold released (green guard on the current tree) |
| `async_exec_direct_failure_diagnostics_are_unchanged` | With async ON, `MOCK_SIDECAR_SQLSTATE=42000`, and the mock holding `exec_direct`: `SQLExecDirect("FAIL select 1")` returns `SQL_STILL_EXECUTING`; after release it completes `SQL_ERROR` with exactly 1 diagnostic record whose SQLSTATE is `42000`, and exactly 1 `request exec_direct` (green guard on the current tree) |

## Replay plan

- No `ScenarioDefinition`, no `REQUIRED_SCENARIOS` entry, and no
  `PENDING_REPLAY` entry is added or removed: there is no captured ODBC
  behavior in this task.
- Classification: not applicable to ODBC capture. Every test is a host-only
  tooling test (`replay: none`, `portability: host`). No SQL Server capture, no
  baseline JSON, no deviation entry in `docs/archive/deferred/open.md`.
- Behavior regression is frozen by `odbc::async_exec::tests` and the full
  suite in the acceptance commands, which must stay green.

Per-test outcome:

| Test | Classification | Fixture commit (red) | After implementation |
| --- | --- | --- | --- |
| `start_worker_pins_the_module_before_spawning` (in-crate unit test) | host-only tooling | **red**: no `PinSite::AsyncWorker` variant and no pin call in `start_worker` | **green** |
| `start_worker_keeps_the_in_flight_gate_before_pinning` (in-crate unit test) | host-only tooling | green; guards the existing `HY010` gate and in-flight state | **green** |
| `async_exec_direct_success_is_unchanged` | host-only tooling (`replay: none`, `portability: host`) | green; behavior-preservation guard | **green** |
| `async_exec_direct_failure_diagnostics_are_unchanged` | host-only tooling (`replay: none`, `portability: host`) | green; behavior-preservation guard | **green** |

## Conflicts / pending

- None. The M8 fix is a single behavior-preserving pin before the worker spawn;
  it matches the other long-lived-thread sites and has no reference conflict
  and no capture dependency.
- The pin-failure arm has no fault-injection seam; it is verified by review,
  not by a forced-failure test.
- The coder updates the M8 status line and the "Ours-only findings" table row
  in `docs/audits/memory/agreed-findings.md` in the same PR (M9/M6 fixed-status
  pattern). No `docs/archive/deferred/open.md` entry and no delivery-tracking change.
