# Server accept-loop JoinSet reap (Phase 0, tooling)

Plan task: `refactor-m13-server-joinset`. Finding: accepted memory finding
M13 (low) in `docs/audits/memory/agreed-findings.md` (Grok Minor 4, "The server
accept loop keeps finished connection tasks").

This is a **tooling** fixture, not an ODBC function capture. There is no ODBC
reference URL and no Reference digest is needed: this is a behavior-preserving
refactor with no ODBC reference. There is no SQL Server scenario, no
`ScenarioDefinition`, no `REQUIRED_SCENARIOS` change, no baseline JSON, no
`PENDING_REPLAY` work, and no `docs/archive/deferred.md` change. Nothing under
`tools/sqlserver-baseline/`, `test-data/expected/`, `sdk/`, `proto/`,
`samples/`, `scripts/`, or `docs/archive/deferred.md` changes. The tester changes only
this spec and `test-harness/tests/server_joinset.rs`; the coder implements the
accept-loop reap in `crates/flex-odbc-server/src/server.rs`, adds the required
tests, and updates the M13 status in `docs/audits/memory/agreed-findings.md` only.

## Scope

In scope (behavior-preserving refactor; no wire, server, or ODBC behavior
change):

1. **Reap finished connection tasks while serving.**
   `BoundServer::serve` in `crates/flex-odbc-server/src/server.rs` creates a
   `JoinSet` for connection tasks (`:127`), spawns each accepted connection's
   `serve_connection` task into it (`:145`), and today calls `join_next` only
   after the accept loop ends (`:162`). Tokio's `JoinSet` keeps a finished task
   entry until it is joined, so every closed connection retains an entry until
   shutdown (M13). The accept loop must reap finished tasks while it is still
   running, using a non-blocking `try_join_next` every iteration or a periodic
   `join_next` bounded by a deadline/tick so it can never block the accept of
   new connections.
2. **Implementation surface.** `crates/flex-odbc-server/src/server.rs` only,
   apart from tests and the M13 status line in
   `docs/audits/memory/agreed-findings.md`. No new dependency and no public API change
   is required.
3. **Behavior unchanged.** Same accept path, same per-connection task spawn
   and `serve_connection` arguments, same TCP keepalive handling, same
   `shutdown` break out of the accept loop, same `shutdown_tx.send(true)`
   after the loop, and same post-loop drain that waits for live connection
   tasks to finish before returning `Ok(())`. Accept errors still log and keep
   the loop running. Idle-timeout, `max_connections`, and session cleanup are
   untouched.

Out of scope:

- No wire-protocol change: no proto field, message, or capability bit changes.
- No ODBC behavior, SQLSTATE, baseline, capture, or conformance mock change.
- No new dependency; no change to `Cargo.toml`/`Cargo.lock`.
- No change to connection caps (M14 is separate) or session lifecycle.
- No change to `docs/archive/deferred.md` or `docs/audits/memory/agreed-findings.md` other
  than the M13 status update by the coder.
- No `.claude/` writes.

## Target contract

- `BoundServer::serve` creates the connection-task `JoinSet`, accepts on the
  listener, and spawns `serve_connection` into the `JoinSet` inside the accept
  loop.
- The accept loop reaps finished connection tasks while it is running:
  either a `try_join_next` call inside the loop (for example a drain
  `while let Some(_) = tasks.try_join_next() {}` or a `select!` arm) or a
  periodic `join_next` driven by a bounded timer that does not block accepting
  new connections. The reap must not await a still-running connection task
  before accepting new ones.
- A helper function used by the loop to reap is allowed; its name is not
  pinned. Only the behavior and the call into a reap path in the loop are
  required.
- The loop keeps the `shutdown` arm that breaks out of `select!`.
- After the loop, `serve` keeps `shutdown_tx.send(true)` and then drains the
  remaining connection tasks (`join_next`/`drain`) before returning `Ok(())`.
- Shutdown still joins all live connection tasks; a closed connection's task
  is joined and its `JoinSet` entry removed during normal serving, not only at
  shutdown.
- No observable change to `BoundServer::local_addr`, `live_connections`, bind
  validation, TLS, or `serve_blocking`.

## Required coder unit tests

The coder writes unit tests in `crates/flex-odbc-server` covering:

- **Reap removes finished tasks without blocking on live ones.** A test with a
  `JoinSet` (or the extracted reap step the accept loop calls) containing one
  completed task and one still-pending task: one reap pass removes the
  finished entry and leaves the pending task untouched; a later pass, after
  the pending task completes, removes it; with only pending tasks the reap
  returns immediately.
- **Accept, connection, and shutdown behavior unchanged.** Existing server
  tests (`crates/flex-odbc-server/tests/server_sdk_router.rs`,
  `launch_material.rs`) stay green, and a bounded-wait test that opens and
  closes a connection while the server is serving, opens another connection
  afterward, and shuts down cleanly (all waits bounded) proves accept, spawn,
  shutdown notification, and post-loop drain are preserved.

The structural test in `test-harness/tests/server_joinset.rs` is the red
fixture; the coder's tests are the behavior oracle for the reap step and
unchanged serve/shutdown behavior.

## Acceptance

From the repository root in PowerShell 7:

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test -q -p flex-odbc-server -- --test-threads=1
cargo test -q -p flex-odbc-test-harness --test server_joinset -- --test-threads=1
.\scripts\gate.ps1
```

All must be green. The existing unit, ABI, SDK conformance, and golden suites
in `gate.ps1` are the behavior regression oracle and must stay green.

## Test contract

`test-harness/tests/server_joinset.rs` is the executable form of this spec. It
is a red structural assertion fixture: it fails on the current tree and passes
once the coder reaps finished connection tasks inside the accept loop. It adds
no dependencies, reads `crates/flex-odbc-server/src/server.rs` relative to
`CARGO_MANIFEST_DIR`'s parent, normalizes CRLF to LF, strips Rust comments and
string-literal contents, and tokenizes the source. It does not reference server
types at compile time, so it compiles on the current tree.

| Test | Assertion |
| --- | --- |
| `serve_accept_loop_reaps_finished_tasks_while_running` | `BoundServer::serve` creates the connection-task `JoinSet`; its accept loop keeps `listener.accept(`, spawns `serve_connection` into the task set, keeps the `shutdown` arm that breaks the loop, and reaps finished tasks inside the loop (`try_join_next`, `join_next`, or a call to a helper defined in `server.rs` whose body calls one of them); after the loop it keeps `shutdown_tx.send(true)` followed by the drain (`join_next` or `drain`) |

The test does not pin the exact reap formatting (`try_join_next` in a `while`
loop, a `select!` arm, a periodic `join_next` timer), the helper name, or any
other formatting beyond the preserved accept/spawn/shutdown/drain calls.

## Replay plan

- No `ScenarioDefinition`, no `REQUIRED_SCENARIOS` entry, and no
  `PENDING_REPLAY` entry is added or removed: there is no captured ODBC
  behavior in this task.
- Classification: not applicable to tooling. Every test is a host-only tooling
  fixture (`replay: none`, `portability: host`). All run green in their own
  binary after implementation. No SQL Server capture, no baseline JSON, no
  deviation entry in `docs/archive/deferred.md`.
- Behavior regression is frozen by the existing server tests and the full
  suite in the acceptance commands, which must stay green.

Per-scenario outcome:

| Scenario | Classification | Fixture commit (red) | After implementation |
| --- | --- | --- | --- |
| `serve_accept_loop_reaps_finished_tasks_while_running` | host-only tooling | red: the accept loop has no `try_join_next`/`join_next` reap; `join_next` runs only after the loop ends | **green** |

## Conflicts / pending

- None. The M13 fix is a single-file behavior-preserving refactor with no
  reference conflict and no capture dependency.
- The structural test proves the reap call is inside the accept loop; the
  coder's unit test proves the reap removes finished entries without blocking
  on live tasks, since `JoinSet` capacity is not observable from outside.
