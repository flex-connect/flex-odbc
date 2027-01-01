# restore_connections_on concurrent DBC free (Phase 0, host/tooling)

Plan task: `refactor-t5-restore-connections-free-race`. Finding: accepted
concurrency finding T5 (low) in `docs/audits/concurrency/agreed-findings.md`
(`:213-234`, "`restore_connections_on` vs concurrent DBC free leaks a sidecar
connection").

This is a **host/tooling** fixture, not an ODBC function capture. There is no
ODBC reference URL and no Reference digest is needed: this is a host-internal
concurrency fix with no ODBC behavior change. There is no SQL Server scenario,
no `ScenarioDefinition`, no `REQUIRED_SCENARIOS` change, no baseline JSON, no
`PENDING_REPLAY` work, and no `docs/archive/deferred/open.md` change. Nothing under
`tools/sqlserver-baseline/`, `test-data/expected/`, `proto/`, `samples/`,
`scripts/`, or `docs/archive/deferred/open.md` changes. The tester changes only this
spec and the red unit tests in the `mod tests` block of
`sdk/src/odbc/handles/env.rs`; the coder implements the fix and unit tests in
`sdk/src/odbc/handles/env.rs` and updates the T5 status in
`docs/audits/concurrency/agreed-findings.md` and
`docs/tracking/items/2026-12/T5.md` in the implementation commit.

## Scope

In scope (behavior-preserving concurrency fix; no wire, server, or ODBC
behavior change):

1. **Close the restore/free race in `restore_connections_on`.** At the branch
   base, `restore_connections_on` (`sdk/src/odbc/handles/env.rs:1036`) snapshots
   the environment's connections, checks `registry::is_live(id)` (`:1053`),
   sends `AllocConnect` on the new sidecar (`:1069`), and on success calls
   `dbc.set_connection_id(...)` (`:1077`) and resets state. A concurrent
   `SQLFreeHandle(DBC)` removes the token from the registry and runs
   `dbc.release()`; the channel is not yet installed with the new sidecar, so
   the release sends no `free_connect` for the restored connection id. The new
   sidecar connection is never freed and leaks until the session closes.
2. **Implementation surface.** `sdk/src/odbc/handles/env.rs` only, apart from
   this fixture/spec and the T5 status lines in
   `docs/audits/concurrency/agreed-findings.md` and
   `docs/tracking/items/2026-12/T5.md`. No new dependency and no public API
   change is required.

Out of scope:

- No change to `Connection::release`, `free_handle_impl`, `handles::free`,
  `registry`, `channel`, `notify_on`, or `notify_on_impl`.
- No change to the wire protocol, sidecar, mock, samples, exports, or
  `SQLAllocHandle`/`SQLFreeHandle` ODBC behavior.
- No change to `install_reopened_sidecar_on`'s handshake, install, or failure
  rollback sequence.
- No existing test expectation, spec, baseline, or test-data change.
- No change to `docs/archive/deferred/open.md` (no DEF entries).
- No `.claude/` writes and no `Cargo.toml`/`Cargo.lock` change.

## Target contract

Chosen contract (the finding's smallest proposed fix):

- **Re-check liveness after `AllocConnect` succeeds.** When `AllocConnect`
  returns a new connection id on the new `sidecar` argument, re-check
  `registry::is_live(id)`. If the DBC was freed concurrently (the token is no
  longer live), send `free_connect` for the new connection id on the new
  sidecar (the `sidecar` argument, which is not yet installed in the channel)
  and do not leave the new id on the freed DBC.
- **A live DBC is restored normally.** When the token is still live, the
  existing behavior is unchanged: `set_connection_id(new_id)`,
  `clear_pending_statement_frees`, `reset_autocommit`, and `clear_dbms_cache`
  run, and no `free_connect` is sent.
- **No new failure mode.** Restore still fails through the existing
  `EstablishFailure` paths for a failed reply or transport error; the
  `free_connect` send on the freed-DBC path does not change the success result
  of `restore_connections_on` (the DBC is already gone; the free is cleanup of
  the orphaned server connection).

The coder may make the check/set atomic or add a per-connection
free/restore gate if needed, but the observable contract above stays the same:
a DBC freed while `AllocConnect` is in flight causes a `free_connect` for the
new id on the new sidecar; a live DBC is restored normally with no
`free_connect`.

## Required coder unit tests

The coder keeps the tester's two tests in the `mod tests` block of
`sdk/src/odbc/handles/env.rs` and may add focused unit tests of the chosen
mechanism (for example repeated concurrent runs or a gate test) covering:

- **A DBC freed while `AllocConnect` is in flight is not leaked.** Free the
  DBC handle (`free_handle(SQL_HANDLE_DBC, ...)`, which runs `handles::free` and
  `dbc.release()`) after the responder has received the `AllocConnect` request
  and before it dispatches the `AllocConnect` reply; reply with a new
  connection id; assert the new sidecar receives `FreeConnect` with the new
  connection id and the freed DBC does not hold the new id.
- **A live DBC is restored without `free_connect`.** Run the same restore with
  the DBC still live; assert the new id is set and no `FreeConnect` is sent.
- **Existing restore behavior stays green.**
  `environment_restore_connections_reallocates_only_the_sessions_bound_dbcs`
  and the other `env` tests stay green.

Every wait is bounded (`recv_timeout`, a bounded `done` channel, and a
deadline in the responder loop); no unbounded waits.

## Acceptance

From the repository root in PowerShell 7:

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test -q -p flex-odbc --lib handles::env::tests -- --test-threads=1
.\scripts\gate.ps1
```

All must be green after implementation. The existing unit, ABI, SDK
conformance, and golden suites in `gate.ps1` are the behavior regression oracle
and must stay green. On the branch base, the first test below is red (see the
replay plan).

## Test contract

The tests live in the `mod tests` block of `sdk/src/odbc/handles/env.rs` (test
code only; no non-test code is changed by the tester). They use the existing
`test_sidecar` / `stub_session`, `response`, `operation`, and `free_handle`
helpers. `restore_connections_on` is `pub(crate)`, so the tests call it
directly with the session bound to the DBC and a test sidecar installed on that
session.

The freed-DBC test uses a responder thread and a freer thread so the free is
deterministic: the responder receives the `AllocConnect` request, spawns the
freer to call `free_handle(SQL_HANDLE_DBC, ...)` (the restore holds the
session's round-trip slot while waiting, so the free's teardown notice is
deferred and no `FreeConnect(7)` request is written), waits for the free to
complete on a bounded channel, then dispatches the `AllocConnect` reply
(`connection_id = 42`). It then serves any follow-up request with a bounded
`recv_timeout` loop until the restore returns or a 5-second limit elapses.
The live-DBC test dispatches the reply, waits on a bounded `done` channel for
the restore to return, and drains any extra request.

| Test | Assertion | Current tree | After fix |
| --- | --- | --- | --- |
| `restore_connections_on_frees_the_new_connection_when_the_dbc_is_freed_concurrently` | Free succeeds while restore is in flight; restore completes; the new sidecar receives `FreeConnect` with `connection_id == 42`; the freed DBC still reports connection id 7 (the new id is not left on it) | **red**: no `FreeConnect` request is sent; the freed DBC is left with id 42 | **green** |
| `restore_connections_on_restores_a_live_dbc_without_free_connect` | A live DBC restore sends exactly one request (`AllocConnect`), sends no `FreeConnect`, and sets the connection id to 42 | green (regression pin) | **green** |

The tests do not pin the exact request id used for the `free_connect`, the
send mechanism (`sidecar.request` or `sidecar.notify`), or any helper name; the
responder answers any request with a successful `Operation` reply. They pin
only the observable contract: a `FreeConnect` for the new id on the new sidecar
when the DBC was freed concurrently, and no `FreeConnect` when it is live.

## Replay plan

- No `ScenarioDefinition`, no `REQUIRED_SCENARIOS` entry, and no
  `PENDING_REPLAY` entry is added or removed: there is no captured ODBC
  behavior in this task.
- Classification: not applicable to ODBC capture. Every test is a host-only
  tooling fixture (`replay: none`, `portability: host`). All run green after
  implementation. No SQL Server capture, no baseline JSON, no deviation entry
  in `docs/archive/deferred/open.md`.
- Behavior regression is frozen by `handles::env::tests` and the full suite in
  the acceptance commands, which must stay green.

Per-test outcome:

| Test | Classification | Fixture commit (red) | After implementation |
| --- | --- | --- | --- |
| `restore_connections_on_frees_the_new_connection_when_the_dbc_is_freed_concurrently` | host-only tooling (`replay: none`, `portability: host`) | red: no `free_connect` for the new id is sent | **green** |
| `restore_connections_on_restores_a_live_dbc_without_free_connect` | host-only tooling (`replay: none`, `portability: host`) | green (regression pin) | **green** |

## Conflicts / pending

- None. The T5 fix is a single-file host concurrency fix with no reference
  conflict and no capture dependency.
- The freed-DBC test pins the observable contract (a `FreeConnect` for the new
  id on the new sidecar, not left on the freed DBC). If the coder instead
  chooses an atomic check/set or a per-connection gate, the test still passes
  as long as the observable outcome matches; if the coder believes a different
  observable outcome is required, raise the spec/test defect through the
  architect (bounded iteration per roadmap).
- The free happens while restore holds the session's round-trip slot, so the
  concurrent free's own notice is deferred (`Sidecar::notify`), not written;
  the test therefore asserts only the restored-id `FreeConnect`, not the
  original connection id's notice.
