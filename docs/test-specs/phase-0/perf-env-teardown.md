# Environment teardown: event-driven bounded dispatch-task close (perf finding G2-X4, Phase 0)

This spec covers queued task `perf-env-teardown-stall`. It is a **tooling /
performance** change, not an ODBC function capture: there is no SQL Server
scenario, no `ScenarioDefinition`, no `REQUIRED_SCENARIOS` change, no baseline
JSON, no `PENDING_REPLAY`, and no capture under `tools/sqlserver-baseline/` or
`test-data/expected/`. It adds no ODBC entrypoint, return code, or SQLSTATE, so
it has no reference digest and the tester fetches no ODBC page.

## Scope

In scope:

- `sdk/src/ipc/grpc.rs`: replace `GrpcAbort::close`'s 5 ms polling loop with an
  event-driven bounded wait (a `Condvar` signaled by a drop guard in the
  dispatch task), plus the unit tests below.
- `docs/test-specs/phase-0/perf-env-teardown.md` (this spec) and the G2-X4
  evidence/disposition and queue-mapping update in
  `docs/audits/performance/agreed-findings.md`.

Out of scope:

- any wire, proto, `PROTOCOL_VERSION`, capability, or ODBC behavior change;
- any change to `tools/perf`, `tools/perf/baselines/`, `test-data/`,
  `tools/sqlserver-baseline/`, `test-harness/`, `scripts/`, `samples/`,
  `proto/`, or the ODBC FFI and SQLSTATEs;
- shutting down, recreating, or adding worker threads to the shared runtime;
  adding a runtime `shutdown_timeout`; changing `shared_runtime` or starting a
  second runtime;
- changing `DISPATCH_CLOSE_WAIT` from 1 s, removing the detach-if-stuck
  behavior, or changing the per-call task spawn or `dispatch_loop`'s request
  handling;
- changing `Sidecar`, `Session`, or `SessionAbort` public behavior;
- opening or updating any `PENDING_REPLAY` entry or `docs/archive/deferred.md` entry
  (there is no captured ODBC behavior).

## Normative sources

- The architect's task goal for `perf-env-teardown-stall` (this spec is its
  fixture).
- `docs/audits/performance/agreed-findings.md` G2-X4 (the finding; its original
  evidence is stale), the P4 resolved-line format, and the Queue mapping.
- `docs/adr/0002-ipc-concurrency-cancellation.md`: §1 bounded per-request
  waiting (`:84-90`), §2 the per-request deadline and its teardown rule
  (`:92-140`), §9 environment free sends `free_env` (`:400-406`).
- `docs/adr/0007-grpc-transport.md`: decision 3 session fate on timeout
  (`:215`), decision 6 gRPC is the only transport (`:429-455`), decision 7
  request deadlines and the best-effort teardown row (`:456-500`).
- The current code: `sdk/src/ipc/grpc.rs`, `sdk/src/ipc/mod.rs`,
  `sdk/src/sync.rs`, `sdk/src/sidecar.rs`, `sdk/src/odbc/handles/env.rs`.
- `docs/test-specs/phase-0/perf-mock.md`: the `mock.env.handshake` phase
  (`:1414`) and the benchmark CLI (`:844-900`); `tools/perf/baselines/mock-release.json`.

**The Microsoft ODBC reference is not decisive for this task.** No entrypoint,
return code, SQLSTATE, argument rule, or timed call changes. The
`mock.env.handshake` timed calls are the existing happy paths (`SQLAllocHandle`
and `SQLFreeHandle` both `SQL_SUCCESS`). There is no SQL text to capture, so the
ANSI/ODBC SQL rule does not apply and there is no SQL Server capture question.

## Current code evidence

All line numbers are for the fixture worktree commit `7f3e8094`.

- **The stale finding cite.** `docs/audits/performance/agreed-findings.md` G2-X4
  (originally `:1119-1125`) cites
  `sdk/src/ipc/grpc.rs:458-460` calling `runtime.shutdown_timeout` with a
  100 ms budget. Those lines are now the end of the dead check and the
  `encoded_len` read in `GrpcSender::send` (the request-size check at
  `grpc.rs:460-464`), and the production teardown path has no runtime shutdown
  at all. The only `shutdown_timeout` left in this file is the test server's
  own runtime (`TestServer::stop`, `grpc.rs:913`), not the shared runtime.
- **One process-wide runtime, never shut down.** `shared_runtime`
  (`grpc.rs:76-86`) is a `OnceLock<Runtime>` built once with four
  `flex-odbc-grpc` worker threads and no runtime shutdown anywhere. Module doc
  `:9-11` and `:68-72` state the invariant: a transport close ends its dispatch
  task, which drops the channel; the runtime is never shut down.
- **Transport startup.** `GrpcTransport::start` (`grpc.rs:181-225`) connects
  the endpoint with `shared_runtime().block_on(endpoint.connect())` (`:193-195`),
  spawns the dispatch task on the shared runtime
  (`runtime.spawn(dispatch_loop(request_rx, client, Arc::clone(&shared)))`,
  `:215`), and stores the `JoinHandle` in `TransportState.dispatch`
  (`:218-223`).
- **`TransportState`.** `grpc.rs:408-415` holds `request_tx`,
  `results_rx`, `shared: Arc<Shared>`, and
  `dispatch: Mutex<Option<tokio::task::JoinHandle<()>>>`.
- **`dispatch_loop`.** `grpc.rs:583-596` receives `(Request, Option<Instant>)`
  from `requests.recv().await`, owns the `SidecarClient<Channel>` (and with it
  the channel), and spawns one `run_call` task per request. Ending or aborting
  the loop drops the `client`/channel.
- **`GrpcAbort::close`.** `grpc.rs:535-571`:
  - `close_sent.swap(true)` makes the close once-only (`:539-541`);
  - sets `dead`/`abort_sent`, calls `cancel_in_flight`, and queues a terminal
    `IpcError::Closed` (`:545-548`);
  - takes the dispatch handle (`:553-556`), calls `dispatch.abort()` (`:557`),
    then **polls** `dispatch.is_finished()` in `std::thread::sleep(5 ms)`
    increments until `DISPATCH_CLOSE_WAIT` (`:561-564`);
  - reaps the handle with `shared_runtime().block_on(dispatch)` only when it is
    finished and `tokio::runtime::Handle::try_current().is_err()` (`:565-570`);
    otherwise the taken handle is dropped (detached).
- **`DISPATCH_CLOSE_WAIT`.** `grpc.rs:60-66` sets the bound at 1 s and documents
  that the abort cancels the loop's `recv`, so it normally finishes at once;
  the bound keeps `SQLFreeHandle(ENV)` from hanging on a task that cannot be
  scheduled.
- **Environment-free path.** `Environment::dissolve`
  (`sdk/src/odbc/handles/env.rs:1162-1179`) sends `free_env` and calls
  `sidecar.shutdown()` (`:1177`). `Sidecar::terminate`
  (`sdk/src/sidecar.rs:1280-1290`) closes the writer, calls `abort.close()`
  (`:1286`), wakes waiters, and joins the writer/reader threads.
- **Existing synchronization helpers.** `crate::sync::CondvarExt` provides
  `wait_timeout_recover(guard, timeout)` (`sdk/src/sync.rs:44-70`, already
  poison-recovering), and `MutexExt::lock_recover` is at `sdk/src/sync.rs:12-23`;
  `grpc.rs:42` already imports `MutexExt`.
- **Existing tests.** `two_transports_share_one_process_runtime`
  (`grpc.rs:1995-2011`) pins the single shared runtime;
  `a_transport_close_keeps_the_shared_runtime_alive` (`:2013-2034`) pins that
  `close()` leaves the shared runtime usable and the server observes the
  channel close. `TestServer::live_connections` is `grpc.rs:895-898`; the test
  bound `WAIT` is 2 s (`:799`).

## Design contract: event-driven bounded close

The implementation is confined to `sdk/src/ipc/grpc.rs` (and its test module).
The behavior below is normative.

1. **Signal state.** Add close-completion state reachable by both `close()` and
   the dispatch task (for example a `Mutex<bool>` plus a `Condvar` on
   `TransportState`, or an `Arc<DispatchDone>` holding them). Initialize it
   false when the transport starts.
2. **Drop guard in the dispatch task.** The dispatch task's future owns a drop
   guard for its whole lifetime. On `Drop` the guard sets the done flag true
   under the mutex and calls `notify_all()`. This runs on normal completion, on
   abort/cancellation (future drop), and on panic unwind. The guard must not
   panic (use `lock_recover`); it must not do I/O or take any other lock.
3. **Channel dropped before the signal.** The signal must fire only after the
   dispatch task's `SidecarClient<Channel>` (and with it the channel) has been
   dropped, so a signaled task has already released the peer connection.
   Structure the task so the client drops first: either hold the client in a
   wrapper struct whose `client` field is declared before the guard field
   (struct fields drop in declaration order), or explicitly take/drop the
   client before signaling in the wrapper's `Drop`. `dispatch_loop` itself keeps
   its receive/spawn behavior unchanged.
4. **`close()` wait.** Keep the existing once-only `close_sent` guard, `dead` /
   `abort_sent` stores, `cancel_in_flight`, terminal `Closed` sentinel, handle
   take, and `dispatch.abort()`. Replace the polling loop with:
   - compute `let deadline = Instant::now() + DISPATCH_CLOSE_WAIT;`
   - lock the done mutex; while the flag is false, compute the remaining time to
     `deadline`, and `wait_timeout_recover(guard, remaining)` on a `Condvar`;
     re-check the flag; stop when the flag is true or the deadline has elapsed;
   - no `std::thread::sleep` polling in `close()`.
5. **Return as soon as the task finishes; bound the stuck case.** With a normal
   dispatch task, the guard fires when the aborted future is dropped and
   `close()` returns immediately (no 5 ms tick). If the task is stuck (its
   future cannot be dropped or run within the bound), `close()` returns at
   `DISPATCH_CLOSE_WAIT` (1 s) and drops the `JoinHandle` (detach) exactly as
   today.
6. **Reap only when safe.** After the wait, reap the handle with
   `shared_runtime().block_on(dispatch)` only when `dispatch.is_finished()` and
   `tokio::runtime::Handle::try_current().is_err()`. Never call `block_on` from
   inside a runtime context (it would panic on the same runtime); a task whose
   future has already been dropped but is not yet marked finished is detached,
   which is safe because its future (and channel) is already gone.
7. **Runtime invariants.** Never shut down the shared runtime; introduce no
   `shutdown_timeout` for it; never start a second runtime; leave no per-call or
   dispatch task running on the normal path (the normal path is abort → future
   dropped → guard signals → handle reaped or detached after the future is
   dropped).
8. **No protocol change.** Per-request `tokio::spawn(run_call(...))`, the
   envelope, deadlines, cancellation, error mapping, and SQLSTATEs are
   unchanged.

## Unit tests the coder must add (`sdk/src/ipc/grpc.rs`)

All tests live in the existing `#[cfg(test)] mod tests` of `grpc.rs` (a child
module, so it can construct the private `TransportState`/`Shared`/`GrpcAbort`).
They run with `--test-threads=1`. Every wait is bounded, and a test that can
leave a task blocked uses a drop guard so an assertion failure still releases
it.

These are contract guards, green before and after the change: the old 5 ms
polling also normally returns under 250 ms and also detaches at 1 s. There is
no honest red-first unit test for the event-driven wait itself; the improvement
is structural (no polling sleep) and is measured by the benchmark. The tests
pin the prompt-return, 1 s bound, detach, and never-`block_on`-in-runtime
contract so the rewrite cannot regress it.

| Test | Setup | Assertions |
| --- | --- | --- |
| `close_returns_promptly_once_the_dispatch_task_finishes` | `TestServer::start(Echo)`, `GrpcTransport::connect_plaintext(server.endpoint())`, `into_split()`. Wait (bounded by `WAIT`) for `server.live_connections() == 1` so the open channel is real. | Time `parts.abort.close()` with `Instant::now()`: elapsed `< Duration::from_millis(250)` and `< DISPATCH_CLOSE_WAIT`. Wait (bounded by `WAIT`) for `server.live_connections() == 0`: the peer observed the channel close. A second `close()` returns promptly (once-only guard). |
| `close_is_bounded_and_detaches_a_stuck_dispatch_task` | Build a `TransportState` directly with `tokio_mpsc::unbounded_channel()`, a `std::sync::mpsc` results pair, a fresh `Shared`, and a `dispatch` `JoinHandle` spawned on `shared_runtime()` whose async body signals `started`, blocks **synchronously** on `release_rx.recv_timeout(WAIT)` (no `.await`, so abort cannot preempt it), then marks a completion flag; wrap the body in a drop guard that sets a `dropped` `AtomicBool`. A test-side release guard sends on the release channel on `Drop`, so a panic releases the worker. Wait for `started` (bounded by `WAIT`). | Time `GrpcAbort { state }.close()`: elapsed `>= DISPATCH_CLOSE_WAIT - 100 ms` (>= 0.9 s) and `<= DISPATCH_CLOSE_WAIT + 500 ms` (<= 1.5 s). At return the task is still blocked (`dropped` false): the handle was detached, not joined. Release the task (through the guard) and wait up to `WAIT` for `dropped` true: the stuck task finishes and no task is left running in the test process. |
| `close_inside_a_runtime_context_returns_without_blocking_on_the_handle` | `TestServer::start(Echo)`, plaintext transport, `into_split()`; wait for `live_connections() == 1`. On the plain `#[test]` thread (outside any runtime worker), call `shared_runtime().block_on(async { let started = Instant::now(); parts.abort.close(); started.elapsed() })`. | Returns without panicking (a nested `block_on` on the same runtime would panic) and elapsed `< 250 ms`. Wait (bounded by `WAIT`) for `server.live_connections() == 0`. The shared runtime remains usable afterwards (as in `a_transport_close_keeps_the_shared_runtime_alive`). |

How the stuck task is made stuck, and how it is cleaned up: it is a direct
`TransportState` whose dispatch task is a synchronous block inside one poll
(a blocking `recv_timeout` on a worker thread), so `abort()` cannot drop the
future and the drop guard cannot fire. The receive has a `WAIT` timeout and the
release sender is held by a drop guard, so the worker is always released within
2 s even if an assertion panics; the test waits for the `dropped` flag so no
task outlives the test.

Existing tests that must remain green: `two_transports_share_one_process_runtime`
and `a_transport_close_keeps_the_shared_runtime_alive` (and the rest of the
`flex-odbc` library test suite).

## Measurement protocol and current teardown

The existing `mock.env.handshake` phase times one sample as
`SQLAllocHandle(SQL_HANDLE_ENV, NULL, &env)` then
`SQLFreeHandle(SQL_HANDLE_ENV, env)` with no reset outside the clock
(`docs/test-specs/phase-0/perf-mock.md:1414`). Each sample opens its own
channel/handshake and runs `free_env` then `GrpcAbort::close`, so the phase
bounds the teardown path.

- Worktree: `.worktrees/lane1`, branch `feat/perf-env-teardown-stall`, HEAD
  `7f3e809460043576989f3432f2536ca582486644` (fixture base).
- Profile: release (`cargo_profile: "release"` in the report and machine tag).
- Command, three consecutive runs in one session (quick variant permitted by
  the task; `mock.env.handshake` does not depend on `--scan-rows` or the LOB
  phases):

```powershell
cargo run --locked -q -p flex-odbc-perf --release -- --target mock --library --iterations 30 --warmup 5 --scan-rows 1000 --skip-lob --out target/perf/env-teardown-before-1.json
cargo run --locked -q -p flex-odbc-perf --release -- --target mock --library --iterations 30 --warmup 5 --scan-rows 1000 --skip-lob --out target/perf/env-teardown-before-2.json
cargo run --locked -q -p flex-odbc-perf --release -- --target mock --library --iterations 30 --warmup 5 --scan-rows 1000 --skip-lob --out target/perf/env-teardown-before-3.json
```

- Report shape: `schema: 1`, `mode: "mock"`, `target: "mock"`,
  `transport: "library"`, `cargo_profile: "release"`, `iterations: 30`,
  `warmup: 5`, `scan_rows: 1000`, `environments: 4`, `mock_mode: "ok"`,
  `machine_tag.commit` `7f3e8094…`, 26 phases (`--skip-lob` omits the two LOB
  phases).

Measured `mock.env.handshake` (30 samples per run):

| Run | p50 | p95 | p99 | throughput |
| --- | --- | --- | --- | --- |
| 1 (`env-teardown-before-1.json`) | 9,553,800 ns (9.554 ms) | 16,475,100 ns (16.475 ms) | 16,707,900 ns (16.708 ms) | 104.67 /s |
| 2 (`env-teardown-before-2.json`) | 9,115,600 ns (9.116 ms) | 9,980,900 ns (9.981 ms) | 10,155,100 ns (10.155 ms) | 109.70 /s |
| 3 (`env-teardown-before-3.json`) | 9,532,600 ns (9.533 ms) | 10,369,000 ns (10.369 ms) | 10,541,200 ns (10.541 ms) | 104.90 /s |
| Median of the three | 9,532,600 ns (9.533 ms) | 10,369,000 ns (10.369 ms) | 10,541,200 ns (10.541 ms) | — |

- Cross-check, checked-in canonical baseline `tools/perf/baselines/mock-release.json`
  (release, library, 30 iterations, 5 warm-up, 1,000,000 scan rows, 4
  environments, 28 phases including LOB, generated 2026-12-24T10:40:56Z,
  `commit: 0ec007dc…`): `mock.env.handshake` p50 9,614,100 ns (9.614 ms),
  p95 23,315,700 ns (23.316 ms), p99 35,371,600 ns (35.372 ms), 30 samples.
  That commit is not an ancestor of this worktree's HEAD; it is cited as the
  canonical reference point only.
- Interpretation: the phase includes TLS channel setup, `hello`/`alloc_env`,
  `free_env`, and the close wait, so its p50 (~9.5 ms) is dominated by
  connection setup; it does not isolate the 5 ms polling tick. The close path
  itself is timed by the unit tests above. No numeric pass/fail threshold is
  set for this tooling change; the coder records the after-change unit timings
  and benchmark numbers beside these.

## G2-X4 update requirements

`docs/audits/performance/agreed-findings.md`:

- Replace G2-X4's stale Evidence bullet (`grpc.rs:458-460`
  `runtime.shutdown_timeout` 100 ms) with the current code evidence: the
  process-wide `shared_runtime` is never shut down; the environment-free path
  is `GrpcAbort::close` aborting the dispatch task and polling
  `dispatch.is_finished()` in 5 ms sleeps up to `DISPATCH_CLOSE_WAIT` (1 s),
  reaping only outside a runtime context; cite `grpc.rs:66`, `:76-86`,
  `:408-415`, `:535-571`, `:583-596` and the environment-free path.
- Replace the Disposition bullet ("Recorded, not tasked") with the disposition
  per the resolved-ledger format: queued as `perf-env-teardown-stall`, resolved
  by the event-driven bounded wait (drop guard → `Condvar`, 1 s bound,
  detach-if-stuck, no `block_on` from a runtime worker, shared runtime never
  shut down, no wire/proto/ODBC change), with the spec path and this measured
  teardown.
- Update the G2 verdict table row `X4` from "not tasked" to
  `perf-env-teardown-stall`.
- Add the Queue mapping line `- \`perf-env-teardown-stall\` → G2-X4.`
- The coder's implementation commit appends the after-change unit-test timings
  and the after-change `mock.env.handshake` numbers (same command/profile,
  three runs, median and per-run p50/p95/p99, with the report paths) to the
  G2-X4 disposition. No `P` finding is removed or renumbered.

## Acceptance

Red/green: the three new unit tests are contract guards (green both before and
after; see above). After implementation, from the repository root (PowerShell):

```powershell
cargo test -q -p flex-odbc --lib -- --test-threads=1
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all -- --check
.\scripts\gate.ps1
```

The after-change benchmark runs use the same three commands as the measurement
protocol above with `--out target/perf/env-teardown-after-{1,2,3}.json`, and the
coder records the numbers in G2-X4.

Verification of this fixture commit:

```powershell
.\scripts\check-agent-docs.ps1
.\scripts\check-audit-deliverable.ps1 -Deliverable docs/audits/performance/agreed-findings.md -Prefix P -BaselineRef HEAD
.\scripts\check-secrets.ps1
```

## Replay plan

- No `ScenarioDefinition`, no `REQUIRED_SCENARIOS` entry, no
  `test-data/expected/` baseline, no `PENDING_REPLAY` entry, and no capture:
  there is no captured ODBC behavior in this task.
- Classification: every item is host-only tooling (`replay: none`,
  `portability: host`). None needs SQL Server, a DSN, a driver registration,
  or elevation.
- The `mock.env.handshake` timed calls are unchanged happy paths already
  specified by `perf-mock.md`; the reference is not decisive and there is no
  deviation to record.

Per-outcome table:

| Item | Classification | Fixture commit | After implementation |
| --- | --- | --- | --- |
| `close_returns_promptly_once_the_dispatch_task_finishes` | host-only unit test | red: test does not exist; old code polls 5 ms | **green** (elapsed < 250 ms; `live_connections() == 0`) |
| `close_is_bounded_and_detaches_a_stuck_dispatch_task` | host-only unit test | red: test does not exist; old code polls 1 s | **green** (0.9–1.5 s, task released and finished) |
| `close_inside_a_runtime_context_returns_without_blocking_on_the_handle` | host-only unit test | red: test does not exist | **green** (no panic, < 250 ms, channel closed) |
| existing `two_transports_share_one_process_runtime` | host-only unit test | green | **green** (unchanged) |
| existing `a_transport_close_keeps_the_shared_runtime_alive` | host-only unit test | green | **green** (unchanged) |
| `mock.env.handshake` benchmark | host-only perf measurement | measured before (above) | **green**; after numbers recorded by the coder |
| `check-agent-docs.ps1` / `check-audit-deliverable.ps1` / `check-secrets.ps1` | host-only docs checks | green | **green** |

## Conflicts / pending

- **The checked-in baseline's commit is not an ancestor of HEAD.**
  `tools/perf/baselines/mock-release.json` records `commit: 0ec007dc…`, while
  this worktree is at `7f3e8094…`; the measured three-run numbers above are at
  HEAD and are the figures G2-X4 records. The baseline figures are a canonical
  cross-check only. No baseline is edited (out of scope by the task).
- **The phase does not isolate `free_env`.** `mock.env.handshake` includes
  `SQLAllocHandle(ENV)` and `SQLFreeHandle(ENV)`; the close path is timed by
  the unit tests rather than split from setup in the tool. Adding a phase is
  out of scope (no `tools/perf` change).
- **No red-first unit test for event-driven behavior.** The old polling also
  meets the 250 ms prompt bound and 1–1.5 s stuck bound; the new tests pin the
  contract rather than prove the tick is gone. The structural check is the
  contract in this spec (`CondvarExt::wait_timeout_recover`, no polling sleep
  in `close()`).
- **No deferred or conflict item with the ODBC reference or the captures.**
  There is no ODBC behavior change and no SQL capture.
