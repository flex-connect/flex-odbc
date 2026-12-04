# IPC timeouts, cancellation, and idle shutdown — implementation plan

Status: **in progress** (slice 1 started 2026-12-05).
Source of truth for behavior: `docs/adr/0002-ipc-concurrency-cancellation.md`
(accepted). This file only sequences the work into reviewable PRs; the ADR wins
on any conflict.

## Why slices

ADR 0002 changes the IPC spine (reader thread, pending map, protocol additions,
two new exports) plus the sidecar lifecycle (#22). One PR would span `proto/`,
`sdk/`, three samples, the mock, and the export tables — unreviewable and
harder to bisect. Split along the ADR's decisions:

| Slice | ADR decisions | Delivers | Protocol change | New exports |
|---|---|---|---|---|
| **1** | 2, 3 | Per-request deadline `ipc.timeout.ms`; reader thread + pending map + writer lock; no more unbounded block | none | none |
| **2** | 4, 5 | `supports_cancel`, `CancelRequest`/`CancelResponse`, in-flight record, mock + Rust sample cancel hook, `SQLCancel`/`SQLCancelHandle` | yes | 2 |
| **3** | 9 (#22) | Idle shutdown + Job Object kill-on-close; respawn on next request | none | none |

Slices are independent enough to land in order; slice 2 depends on slice 1's
dispatcher. #22 does not depend on cancellation.

## Slice 1 — per-request deadline (ADR 0002 decisions 2 and 3)

### Config
- `ipc.timeout.ms`, optional, default `30000`; `0` disables the deadline.
- Parsed in `sdk/src/config.rs`. A non-numeric or negative value fails
  `SQLAllocHandle(ENV)` with a clear message naming the property and value.
- One deadline per request, not per sidecar. Applies to every cross-process
  request, including `handshake`, `free_env`, and `free_stmt`.

### Structure
- `Sidecar` gains a **reader thread** that owns the stdout pipe, decodes each
  frame, and dispatches by `request_id` through a **pending map**
  (`request_id -> Sender`). A **writer mutex** makes writes atomic.
- The environment keeps its one-request-in-flight rule (ADR decision 1): a
  round-trip slot still serializes data requests. `Environment::request` must
  not hold `Mutex<Option<Sidecar>>` across the wait — it takes a cloneable
  handle, registers a waiter, releases the environment lock, sends, and waits
  on the channel with the deadline.
- Keep the `Transport` trait as the blocking pipe core. `Sidecar` owns the
  orchestration.

### Timeout behavior (ADR decision 2)
On expiry: record the transport-failure SQLSTATE on the calling handle, kill and
reap the sidecar, mark the environment transport dead, return `SQL_ERROR`. Later
calls fail without blocking. `SQLFreeHandle(ENV)` stays idempotent and does not
block on a dead child.

The SQLSTATE follows the phase (amended in ADR 0002): `08001` when the timed-out
request was establishing the environment/connection, `08S01` when it interrupted
an operation on an established connection — the same state a hard pipe break
reports there. The message names the deadline.

Add an `IpcError::Timeout { .. }` (or equivalent) distinct from `Closed` so
callers/tests can tell them apart; all call sites already map `Timeout` to the
transport-failure SQLSTATE, which `08001` at establishment and `08S01`
mid-operation.

### Tests
- Config: absent -> 30000; `0` -> disabled; negative and non-numeric -> error.
- A mock `hang` fault mode (reads a request, never replies) proves the call
  returns `08001` after the configured (small) deadline rather than hanging;
  assert it returns within a bound, and that a subsequent call fails fast
  `08001` without the sidecar.
- `ipc.timeout.ms=0` + `hang` still blocks (do **not** test this by hanging the
  suite — assert the disabled path by config/unit, not by an unbounded wait).
- A normal request still round-trips; a slow-but-in-time reply succeeds.
- `free_env` on a timed-out environment returns promptly.

### Out of scope for slice 1
Cancel frames, `SQLCancel`/`SQLCancelHandle`, `supports_cancel`, the sidecar
worker, and idle shutdown. Do not add them here.

## Slice 2a — cancellation protocol, capability, and exports (no interruption yet)

Protocol: `HelloRequest.supports_cancel`, `HelloResponse.supports_cancel`,
`CancelRequest { target_request_id }`, `CancelResponse`; `Request.body` gains
`cancel = 30`, `Response.body` gains `cancel = 30`. The host sends a cancel
frame only when the sidecar advertised `supports_cancel`.

Exports `SQLCancel(SQLHSTMT)` and `SQLCancelHandle(SQLSMALLINT, SQLHANDLE)`,
with the ADR's semantics table. In this slice no sidecar advertises support, so:
- idle handle or no operation in flight -> `SQL_SUCCESS`, no frame written;
- operation in flight and the sidecar lacks support -> `SQL_ERROR`/`HYC00`;
- invalid handle or `SQL_HANDLE_ENV` -> `SQL_INVALID_HANDLE`;
- a statement cancel is a no-op success (the ADR's interim rule).

The host gains an in-flight record (`request_id`, target connection) readable
without the round-trip slot, and a `Sidecar::cancel` that writes a
`CancelRequest` and waits for its `CancelResponse` under the same deadline.
Because nothing advertises support, those paths are unit-tested rather than
exercised end to end.

`send_cancel`'s frame exchange is not unit-tested: its transport is the concrete
`PipeWriter`/`PipeReader` over child stdio, so a meaningful test needs an
injected transport or a real child. Slice 2b's end-to-end cancel test covers the
send/acknowledge path, including the ack-timeout-kills-the-sidecar rule; the pure
`plan_cancel`/`cancel_outcome`/`dispatch_response` logic is unit-tested here.

Two function-table facts this slice changes: `SQL_API_SQLCANCEL` is **5** and
`SQL_API_SQLCANCELHANDLE` is **1550**, both currently `false`. `set_bits` goes
38 -> 40, and `test-harness/tests/connection_get_functions.rs` currently asserts
the 1550 bit **must be clear** — that assertion flips. The export count goes
52 -> 54; the wide count is unchanged.

## Slice 2b — mock worker and end-to-end cancellation

The mock gains a `cancel-hang` fault mode: `Hello` advertises
`supports_cancel=true`; a `Connect` request is held (its id recorded) while the
loop keeps reading; a matching `CancelRequest` is answered with
`CancelResponse { accepted: true, success: true }` and then the held `Connect`
is answered `OperationResponse { success: false, sql_state: "HY008" }`. A
concurrent second data request is still `HY010`-eligible / not queued.

End-to-end ABI test: allocate an environment in `cancel-hang` mode, call
`SQLDriverConnect` on one thread, call `SQLCancelHandle(SQL_HANDLE_DBC, dbc)` on
another, and assert the connect returns `SQL_ERROR`/`HY008` while the cancel
returns `SQL_SUCCESS`; also assert an idle cancel is `SQL_SUCCESS` with no frame
(report file). `SQLCancel`'s statement delegation is covered by the existing
exports test (idle success and wrong-type handling); `cancel-hang` cannot
allocate a statement after a cancelled connect, so it is not repeated there.

C#/Java remain `supports_cancel=false` and are untouched.

## Slice 2c — Rust sample worker

The Rust sample implements the same worker and cancel hook, advertises
`supports_cancel=true`, and passes the existing cross-implementation tier plus a
cancel scenario. The sample's `server::serve` grows a per-request worker; the
read loop remains free to take a `CancelRequest`.

## Slice 3a — Job Object (landed)

`sdk/src/platform.rs::keep_child_on_host_exit` assigns every spawned sidecar to
one process-wide Windows Job Object created with
`JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`. The job handle lives for the host process,
so a crashed host no longer leaves an orphan. Assignment is best-effort: a
failure is logged and allocation continues, because a host already inside a job
that refuses nesting must still work. Unit test: a spawned child joins the job.
The kill-on-close guarantee itself is the documented Job Object behaviour and is
not exercised by the suite (it needs a host that exits abruptly).

Known limitation: the child is assigned after it has already started, so a
process the sidecar itself spawns in that short window is not in the job.
`std::process::Command` does not expose the primary thread for
`CREATE_SUSPENDED`; closing that window would need a raw `CreateProcess`.

## Slice 3b — reuse and idle shutdown (needs a decision)

Reuse requires `free_env` to be a guaranteed full reset of connection,
statement, and session state, and every sample to honor it. The issue itself
says "if a sidecar cannot guarantee reset, prefer a fresh process," so this is
gated on an explicit decision: reuse (with a documented reset contract) or keep
one process per environment and defer the idle-timeout criterion.

If reuse is chosen: add `ipc.idle.timeout.ms` (default TBD; `0` = never
self-exit) owned by a host supervisor, reset on every request, close stdin on
expiry, and kill after a grace period. Preserve spawn-at-allocation and
`free_env`; `SQLDisconnect` keeps leaving the process up. A reused sidecar must
not expose the previous environment's connections, statements, credentials, or
session state.

## Notes for the coder

- Follow ADR 0003 placement: the reader thread and pending map live in
  `sdk/src/sidecar.rs` (process/lifecycle), not in `sdk/src/odbc/ffi/`.
- No ODBC function spec applies here (this is infrastructure, not an entrypoint
  with a reference page); the ADR is the contract. Test with unit tests in
  `sdk/src/**` and harness-level tests against the mock.
- Wire rules in `.claude/rules/wire-protocol.md` still apply to any protocol
  addition (slice 2 only).
