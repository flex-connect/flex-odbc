# ADR 0002: IPC concurrency, timeouts, and cancellation

- **Status:** Accepted; the reader/dispatcher, the per-request deadline, and
  cancellation are implemented (ADR 0007 decision 7 moves the deadline source to
  the ODBC timeout attributes). Section 7 is superseded by ADR 0007 decision 6
  (gRPC-only); sidecar reuse and idle shutdown are closed as option C (#22).
  Amended 2026-12-24: §8 records the host-local statement-level asynchronous
  execution design (grill notes
  `grill-notes/0002-ipc-concurrency-cancellation-grill-notes.md`); no other section
  changes.
- **Implementation:** partial — `sdk/src/ipc/`, `sdk/src/odbc/async_exec.rs`; notification mode is not implemented
- **Date:** 2026-11-30
- **Deciders:** project owner
- **Related:** #1 (timeouts and cancellation), #22 (sidecar reuse and idle shutdown), #4 (Linux/unixODBC)
- **Amends:** 0001 (serialization rationale in section 1, dispatch ordering in section 3)
- **Amended by:** 0007 (remote/gRPC transport: sections 2 and 7 for a
  transport with native deadlines; the pipe behavior here is unchanged); 0044
  (the host deadline is the ODBC attribute only; a `0` attribute has no host
  deadline); and amended in place 2026-12-24 (§8: statement-level asynchronous
  execution is host-local; grill notes
  `grill-notes/0002-ipc-concurrency-cancellation-grill-notes.md`)
- **Wire impact:** §4 added `CancelRequest`/`CancelResponse`, the
  `supports_cancel` hello bits, and the `Request`/`Response` body field 30; the
  2026-12-24 §8 amendment adds none — statement-level asynchronous execution
  runs over the existing unary `Sidecar.Call` with no new proto field, request
  name, capability bit, or RPC.
- **Grill:** required — [notes](grill-notes/0002-ipc-concurrency-cancellation-grill-notes.md)

## Context

The host owns one sidecar process per ODBC environment and talks to it over a
single blocking stdin/stdout pipe.

- `sdk/src/ipc/mod.rs` defines `Transport` as a `&mut self` `send_frame` /
  `recv_frame` pair. It has no request id, timeout, or non-blocking variant.
- `sdk/src/ipc/frame.rs` reads with `Read::read_exact` and no deadline.
- `sdk/src/sidecar.rs` sends one frame and then blocks in `recv_frame`.
- `sdk/src/odbc/handles/env.rs` holds `Mutex<Option<Sidecar>>` across
  the entire send/receive round trip and allocates `request_id` under the lock.
- One sidecar serves every connection under an environment, so a slow or hung
  sidecar blocks every connection and `Environment::shutdown`.
- `SQLFreeHandle(ENV)` sends `free_env` and then kills and reaps the child.
  `SQLDisconnect` leaves it running; `SQLFreeHandle(DBC)` does not kill it.
- The host exports no `SQLCancel`/`SQLCancelHandle`, implements no
  `SQL_ATTR_ASYNC_ENABLE` or `SQL_STILL_EXECUTING`, and has no request deadline.

This ADR records the concurrency and cancellation model. It amends ADR 0001's
statement that connection requests "must be serialized inside the host": that
serialization is a host choice, not a Driver Manager requirement.

## Driver Manager rules

These rules constrain any cancellation or async design:

1. While a statement operation returns `SQL_STILL_EXECUTING`, only these calls
   are allowed: the original function (to poll completion), `SQLCancel`,
   `SQLCancelHandle(SQL_HANDLE_STMT)`, `SQLGetDiagField`, and `SQLGetDiagRec`
   (on the statement or its parent connection/environment).
2. While a connection operation returns `SQL_STILL_EXECUTING`, only the original
   function, `SQLCancelHandle(SQL_HANDLE_DBC)`, `SQLGetDiagField`, and
   `SQLGetDiagRec` are allowed.
3. `SQLCancel` is an out-of-band cancellation entry point. It may be called
   from another thread while a long statement function is executing.
   `SQLCancelHandle` generalizes cancellation to a statement or connection
   handle. Driver thread-safety levels govern how safely threads interact
   with shared handles.
4. After `SQLCancel`/`SQLCancelHandle`, call the original function again to
   observe completion: `SQL_ERROR`/`HY008` if cancelled, or another completion
   code if it finished first.
5. `SQLCancel` with no active operation is driver-specific and may close
   cursors. `SQLCloseCursor` is the normal way to close a cursor.
6. The Driver Manager enforces per-handle function-sequence rules and returns
   `HY010` for most re-entrant calls, but it explicitly permits out-of-band
   cancel. Different connection handles may run concurrently, subject to the
   driver's thread-safety level.

## Decisions

### 1. Keep one data request in flight per environment

Data requests remain serialized per environment. The host keeps a round-trip
slot for data operations. This is a deliberate v1 simplification that avoids
general multiplexing; it is not a Driver Manager rule. General per-connection
concurrency remains out of scope.

The slot is a fair ticket queue. A caller with an operation deadline waits no
later than that deadline and reports the operation's timeout SQLSTATE on
expiry, so a call queued behind another request's round trip cannot wait
without limit. Notification-only teardown (`free_stmt`, `disconnect`,
`free_connect`) is not a data request: it uses a non-blocking acquisition and
defers its frame when the slot is busy; the deferred frame is written when the
slot next frees.

### 2. Per-request deadline

Add the `IpcTimeoutMs` value to the `ODBCINST.INI` driver key (formerly the
`ipc.timeout.ms` property; ADR 0007 decision 1a):

- optional; default `30000`; `0` means no deadline;
- validate it in `sdk/src/config.rs`; a non-numeric or negative value fails
  `SQLAllocHandle(ENV)` with a clear message;
- one deadline per request, not per sidecar;
- applies to every cross-process request, including `free_env` and future
  `free_stmt`.

On expiry: record the transport-failure SQLSTATE on the calling handle, kill and
reap the sidecar, mark the environment transport dead, and return `SQL_ERROR`.
Later calls fail without blocking. `SQLFreeHandle(ENV)` remains idempotent and
does not block on a dead child.

The deadline covers the frame write as well as the response. A dedicated writer
thread owns the pipe write half and receives encoded frames from an unbounded
channel, so a sidecar that stops reading cannot block the caller in
`write_frame`. On expiry the child is killed, which closes the pipe and
unblocks the writer thread before `terminate` joins it.

The SQLSTATE follows the phase, matching the host's existing transport rule:
`08001` when the timed-out request was establishing the environment or a
connection (`SQLAllocHandle(ENV)`, `SQLConnect`/`SQLDriverConnect`), and
`08S01` when it interrupted an operation on an already-established connection
(the reference's "communication link failure … before the function completed
processing"). A timeout is a transport failure, not a special case: a hard pipe
break and a missed deadline on the same operation report the same state. The
diagnostic message names the deadline.

**Superseded by ADR 0007 decisions 6 and 7.** `IpcTimeoutMs` is retired. Each
request's deadline comes from the ODBC timeout attribute
(`SQL_ATTR_LOGIN_TIMEOUT`, `SQL_ATTR_QUERY_TIMEOUT`, or
`SQL_ATTR_CONNECTION_TIMEOUT`), `0` waits without a deadline, and a missed
deadline maps to the reference SQLSTATE (`HYT00`/`HYT01`) instead of a generic
transport failure. The pipe transport, and with it the kill-and-reap response
to a missed deadline, is removed by decision 6.

The deadline is computed once at operation entry as an absolute instant and
covers the whole operation: the wait for the round-trip slot, the wait for
another caller's channel reopen (the reopen handshake itself keeps its fixed
30 s bound), the first request, the `refresh_auth` stage, and the retry. A
multi-stage operation does not re-arm the attribute. The outgoing gRPC call
carries the remaining bound as `grpc-timeout`, and the server keeps its data
slot busy until the handler really returns, so a request sent while an
abandoned handler still runs is `HY010` rather than queueing on the handler
mutex.

### 3. Reader/dispatcher and writer separation

Replace the whole-round-trip environment mutex with a sidecar handle that owns:

- a **writer thread** fed by an unbounded channel, so frames stay atomic and
  FIFO without blocking the caller; a short writer mutex orders the in-flight
  record publication with the enqueue so a cancel frame cannot overtake its
  target;
- a **reader thread**, which decodes responses and dispatches by `request_id`;
- a **pending map** (`request_id` to waiter);
- a **round-trip slot**, which preserves one data request at a time;
- an **in-flight record** (`request_id`, target connection/statement), readable
  by cancel without taking the round-trip slot.
- a **per-environment Job Object** (Windows), so `terminate` reaps a wrapper's
  grandchildren rather than only the direct child.

`Environment::request` must not hold `Mutex<Option<Sidecar>>` across the wait.
It clones the sidecar handle, registers a waiter, releases the environment
lock, enqueues the request, and waits with a deadline. The pipe
`SessionTransport` can remain the blocking core; `Sidecar` owns the
orchestration.

### 4. Out-of-band cancellation is same-pipe, single-slot control

One data request plus at most one cancel control request may be outstanding.
This adds no OS endpoint, no Windows handle inheritance, and no named-pipe ACL,
and it reuses the existing framing and `request_id`.

Protocol additions, negotiated by capability rather than a version bump:

```proto
message HelloRequest {
  uint32 min_version = 1;
  uint32 max_version = 2;
  bool supports_cancel = 3;      // host can send CancelRequest
}

message HelloResponse {
  uint32 version = 1;
  string implementation = 2;
  bool supports_cancel = 3;      // sidecar can process CancelRequest
}

message CancelRequest {
  uint64 target_request_id = 1;
}

message CancelResponse {
  uint64 target_request_id = 1;
  bool accepted = 2;
  bool success = 3;
  string sql_state = 4;
  string error_message = 5;
}
```

`Request.body` gains `CancelRequest cancel = 30`; `Response.body` gains
`CancelResponse cancel = 30`. Field 30 is outside the statement range 18–22.

The host sends a cancel frame only when the sidecar advertised
`supports_cancel`. A sidecar that does not advertise it never receives an
unknown body and therefore never closes on it.

Exports: `SQLCancel(SQLHSTMT)` and `SQLCancelHandle(SQLSMALLINT, SQLHANDLE)`.
With the 52-entry export table at the time cancellation landed, these bring the
total to 54.

Semantics:

| Situation | Original call | Cancel call |
|---|---|---|
| Cancelled | `SQL_ERROR`/`HY008` | `SQL_SUCCESS` |
| Finished first | normal result | `SQL_SUCCESS` |
| Idle or wrong handle | unchanged | `SQL_SUCCESS`, no frame written |
| Sidecar lacks support, operation in flight | unchanged until deadline | `SQL_ERROR`/`HYC00` |
| Cancel ack timeout or transport failure | not cancelled; reports its own deadline or transport SQLSTATE (the transport abandons the in-flight calls and the session stays usable) | `SQL_ERROR`/`08001` |
| Request timeout | `SQL_ERROR`/`08001` (establishing) or `08S01` (mid-operation) | n/a |
| Valid `SQL_HANDLE_ENV` / `SQL_HANDLE_DESC` | n/a | `SQL_ERROR`/`HY092` |
| Invalid handle of the named type | n/a | `SQL_INVALID_HANDLE` |

The `HY092` row follows the
[SQLCancelHandle reference](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlcancelhandle-function?view=sql-server-ver17):
"*HandleType* was set to SQL\_HANDLE\_ENV or SQL\_HANDLE\_DESC" is `HY092`, and
a handle that is not valid for the named type is `SQL_INVALID_HANDLE`.

`SQLCancelHandle(DBC)` targets the in-flight request for that connection.
`SQLCancelHandle(STMT)` targets a statement request, and `SQLCancel(stmt)`
delegates to the statement form. When the target matches the in-flight record
and the sidecar advertised `supports_cancel`, the statement form sends the same
`CancelRequest` as the connection form; the sidecar worker interrupts the
operation (or the server SDK intercepts the cancel) and the original call
reports `SQL_ERROR`/`HY008` when the cancel wins. A statement cancel also
reaches a request queued for the round-trip slot: the host trips its queued
marker, so the queued call returns `HY008` without writing its frame. When the
statement is in `SQL_NEED_DATA` there is no request in flight, so the cancel
ends the sequence host-side. A matching in-flight request on a sidecar that did
not advertise support is `SQL_ERROR`/`HYC00`, with no frame. A statement cancel
is no longer an advisory no-op.

The server answers a cancel for a target that already finished with
`success = true` and no SQLSTATE: with no operation in progress the cancel
"has no effect" (the reference), so the host reports `SQL_SUCCESS` and the
original call keeps its result.

The cancel ack uses the same per-request deadline (`ipc.timeout.ms`). On a
missed acknowledgement the host reports `SQL_ERROR`/`08001`; the gRPC transport
aborts the registered RPCs (the cancel call and any data call still in flight),
which is its per-request fate: the requests are lost, the session stays usable,
and a truly closed channel is marked dead by the transport on its own. A data
call caught by that abort is not reported as cancelled; it reports its own
deadline or transport SQLSTATE.

### 5. Sidecar responsibilities

- Keep reading frames while an operation runs (a worker thread or executor).
- One data operation in flight per environment; a second data request is
  `HY010` and does not close the session.
- On `CancelRequest`, match `target_request_id`, invoke the backend cancel hook,
  reply `CancelResponse` promptly, and let the original operation finish with
  `HY008`.
- Synchronize response writes between the read loop and the worker.
- Keep the data slot busy until the handler really returns, even after a cancel
  or a dropped client RPC. The handshake and the notification-only lifecycle
  frames (`hello`, `free_stmt`, `disconnect`, `free_connect`, `free_env`) are
  not data requests and are admitted while a data call is in flight; the
  handler mutex still serializes them after it.
- A backend that cannot interrupt keeps running; its late result is discarded
  and the original call still reports `HY008` once the cancel is accepted. The
  host deadline, when the ODBC attribute sets one, remains the backstop (ADR
  0044: a `0` attribute has no host deadline).

Backend hooks are sidecar-specific: `OdbcCommand.Cancel()` in C#, `Statement.cancel()`
or `Connection.abort(executor)` in Java, and the underlying ODBC cancel or a
cooperative flag in the Rust sample.

The mock and the Rust sample implement the worker and cancel hook first. The C#
and Java samples keep working by advertising `supports_cancel=false` until
their hooks land; the host never sends them cancel frames.

### 6. Fetch stays pull/unary

The host sends a `FetchRequest` only when the application calls `SQLFetch`. Each
response carries one bounded `Page` with `has_more`. There is no prefetch, no
server-initiated streaming, and no background row push. This is the contract to
preserve when execute/fetch land.

### 7. Pipe is the only transport; remote/gRPC is not an `ipc.mode` switch

Pipe is selected by `transport.type` absent or `pipe`, together with
`implementation.cmd` and `protocol.type`. `ipc.mode` is not a configuration key;
unknown keys, including `ipc.mode`, are ignored, so a configuration that still
sets `ipc.mode=pipe` keeps loading. Remote/gRPC is selected by
`transport.type=grpc`, not by a mode value (ADR 0007).

gRPC or a socket transport changes the trust boundary:

- a localhost listener is reachable by other local processes; stdin/stdout is
  private to the parent-child relationship;
- a per-spawn token passed through the environment is weak against same-user
  processes; an inherited handle or restricted-ACL bootstrap is stronger;
- remote sidecars need TLS/mTLS, certificate provisioning and rotation, and
  authorization for who may submit SQL and use stored credentials;
- the sidecar holds DSN/UID/PWD and returns row data, so encryption, replay
  protection, logging, and credential storage all become part of the threat
  model;
- remote lifecycle differs: no Job Object kill-on-close and no child reaping;
  deadlines and cancellation map to protocol or transport mechanisms.

A gRPC transport would be a separate ADR and a separate sidecar SDK surface. The
message-level transport seam (`SessionTransport` in `sdk/src/ipc/`) is the seam,
but the wire protocol and error model differ.

ADR 0007 supersedes this section. The `Request`/`Response` envelope is the
protocol contract; the length-prefix framing and the pipe transport are
removed. ADR 0007 decision 6 makes gRPC the only transport, and decision 7
replaces the per-environment `IpcTimeoutMs` deadline with the ODBC timeout
attributes while preserving the session-fate change from kill to cancel.

### 8. Statement-level asynchronous execution is host-local

Statement-level asynchronous execution (`SQL_ATTR_ASYNC_ENABLE`,
`SQL_STILL_EXECUTING`, `SQLCompleteAsync`, and `SQL_ASYNC_MODE =
SQL_AM_STATEMENT`) is implemented host-locally over the existing single data
round-trip slot; notification mode is not implemented. With effective
`SQL_ATTR_ASYNC_ENABLE` ON, an async-capable statement operation runs its
normal synchronous body until the first sidecar request would be sent; a probe
unwinds that body (dropping its locks and guards), and a host worker thread
reruns the same body to completion, returning `SQL_STILL_EXECUTING` (2) to the
caller. Pre-request state changes therefore run twice; the body's pre-request
side effects must be idempotent. The worker takes the DBC's bound session's
single data round-trip slot (per-environment for the default session; section
1 serialization is preserved), publishes the existing sidecar in-flight record
and a statement-level async record (original function, running flag, final
return code), and completes through polling with the original function
(arguments ignored after the handle check) or `SQLCompleteAsync`.
`SQLCancel`/`SQLCancelHandle` remain out of band (section 4) and cancel the
worker's request; the completed operation reports `SQL_ERROR`/`HY008` when the
cancel wins. There is no server streaming and no wire protocol change.

The async-capable set is `SQLExecDirect`/`W`, `SQLPrepare`/`W`, `SQLExecute`,
`SQLMoreResults` (only when it sends a request), the ten catalog functions and
their `W` forms, `SQLFetch`/`SQLFetchScroll` (only when a page fetch is
needed), and `SQLDescribeParam`. Host-local functions, `SQLExtendedFetch`,
`SQLSetPos` wire operations, `SQLBulkOperations`, and `SQLParamData` stay
synchronous in this slice.

While an async operation is in flight on a statement, the original function,
`SQLCompleteAsync`, `SQLCancel`/`SQLCancelHandle` on that statement, and the
reference's allowed list are callable without `HY010`; every other statement
or connection operation on the in-flight statement or its connection is
`SQL_ERROR`/`HY010` (the per-connection in-flight gate), and any allowed call
on that connection that would need the occupied data round-trip slot is
`HY010`. Descriptor entrypoints are host-local and are not gated. Calls on
other connections in the environment are not blocked by the gate; they
serialize through the single data slot. The gate clears only when the
application retrieves the final return code (poll or `SQLCompleteAsync`);
`SQLCancel` alone does not clear it.

Documented deviations from the reference:

- **Per-connection gate.** The reference's polling page allows calls on other
  statements of the same connection (its prose says "any other statements" and
  its example runs `SQLExecDirect(hstmt2, ...)` on `hdbc1`); flex deliberately
  returns `HY010` for them and allows only the list above.
- **Allowed list and the occupied slot.** The reference's allowed list includes
  `SQLGetInfo`, `SQLNativeSql`, `SQLDataSources`, and `SQLDrivers`, while its
  own example marks `SQLGetInfo` on the associated connection as `HY010`; flex
  lets host-local allowed calls succeed and returns `HY010` for any allowed
  call that would need the occupied data slot.
- **`SQL_ATTR_ASYNC_ENABLE` scope.** The reference's `SQLSetStmtAttr` page says
  the statement attribute is read-only for statement-level drivers and equals
  the connection value at allocation time, while its polling page says to set
  it with `SQLSetStmtAttr`; flex stores a statement override over a connection
  default and accepts the connection-scope value at any time (the reference
  says it must be set before there is an active statement).
- **`SQLCompleteAsync`.** The reference marks it ODBC 3.8 and says it is only
  implemented in the Driver Manager; flex implements it host-locally so direct
  FFI and ABI callers can complete a polling operation (a 3.8-vs-3.5
  conformance gap).
- **Notification mode.** Notification mode is not implemented. The event
  attributes (`SQL_ATTR_ASYNC_STMT_EVENT`, `SQL_ATTR_ASYNC_DBC_EVENT`) are not
  host-owned and are forwarded, so the sidecar rejects them as unknown
  (`HY092`) rather than the reference's `S1118`; `SQL_ATTR_ASYNC_DBC_FUNCTIONS_ENABLE`
  is connection-level and out of scope, and
  `SQL_ATTR_ASYNC_DBC_PCALLBACK`/`SQL_ATTR_ASYNC_DBC_PCONTEXT` and
  `SQL_ATTR_ASYNC_STMT_PCALLBACK`/`SQL_ATTR_ASYNC_STMT_PCONTEXT` are
  Driver-Manager-only and out of scope.
- **Cancel diagnostics.** The reference says `SQLCancel` on an async function
  clears the canceled function's diagnostic records and posts its own; flex
  leaves the original operation's diagnostic records in place (the cancel
  resets only the `SQL_DIAG_ROW_COUNT` header), and the original operation owns
  `HY008`. `HY018` (server declined cancel) is not implemented; the host maps
  the cancel reply's success/failure and the original operation reports
  `HY008`.
- **`SQL_MAX_ASYNC_CONCURRENT_STATEMENTS`.** `SQLGetInfo(10022)` returns the
  reference default 0 (the host's default for a defined InfoType it does not
  override); the single data slot still serializes in-flight async work, and
  the per-connection gate allows one in-flight async operation per connection.

### 9. Sidecar lifetime and idle shutdown

Keep the current lifetime: spawn at environment allocation;
`free_env` + kill/reap at environment free. Reuse and idle shutdown are tracked
in #22. The Windows Job Object
(`JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`) has landed
(`platform.rs::keep_child_on_host_exit`); Unix reaping remains open under #4.

## Alternatives considered

- **Overlapped I/O or waiting on the pipe handle.** Workable, but it requires
  different handle setup and diverges from the portable pipe transport.
- **A second control pipe, named pipe, or socket.** Truly out-of-band, but it
  adds a new OS endpoint, Windows handle inheritance or named-pipe ACLs, a
  second reader/writer in every sidecar language, and a second lifecycle.
  Same-pipe cancel frames are sufficient for one data request plus one cancel.
- **Full request multiplexing.** A much larger state machine and test surface.
  The Driver Manager does not require it, and general per-connection concurrency
  is out of scope.
- **Closing stdin to cancel.** A sidecar blocked in the backend does not read
  stdin, so this does not interrupt it; it destroys the channel and forces a
  respawn.
- **gRPC now.** It solves multiplexing and gives standard cancellation, but it
  does not by itself make the host concurrent or the backend cancellable, and it
  adds a listener, a token, an async runtime, and heavier dependencies.

## Consequences and risks

- The host gains a reader thread, a writer thread that owns the pipe, a pending
  map, a short writer mutex that orders the in-flight publish with the enqueue,
  a round-trip slot, an in-flight record, and two new exports.
- Sidecars must run operations concurrently to be cancellable. A sidecar that
  cannot cancel still works, with `HYC00` and the host deadline, when the ODBC
  attribute sets one, as the backstop (ADR 0044).
- A slow-but-healthy sidecar can be killed by the deadline; the default is
  configurable and `0` disables it.
- Timeout kills lose session state and mark the environment transport dead.
- Diagnostics can race between the original call and `SQLCancel`; the original
  call owns `HY008`/`08001`/`08S01` (by phase, as above), and cancel reports
  only its own outcome.
- Idle reuse makes orphan prevention more important; the Windows Job Object now
  kills children with the host, and Unix reaping is part of #4.

## Implementation status

- Timeouts, the reader/dispatcher, and cancellation: landed on the host
  (slice 1 deadline; slice 2a protocol/exports; slice 2b mock worker and an
  end-to-end test). The gRPC server SDK advertises `supports_cancel=true` and
  the three samples implement the server contract; a backend whose handler
  cannot be interrupted answers `HY008` and discards the late result. The
  server also holds one data request in flight per session: a second one is
  answered `HY010` in its own reply shape without closing the session or
  interrupting the first.
- Call lifetime (Phase 10): one absolute deadline covers the slot wait, the
  channel reopen, the first request, `refresh_auth`, and the retry; a cancel
  reaches a queued request and ends a `SQL_NEED_DATA` sequence; the server
  holds its data slot until the handler returns and honours the `grpc-timeout`;
  notification-only teardown defers behind a busy slot and records a failed
  notice as `08S01`.
- Sidecar reuse and idle shutdown: **obsolete** (the pipe process was removed
  by ADR 0007 decision 6; #22 is closed as option C).
- ODBC asynchronous execution: statement-level polling landed host-locally in
  Phase 5 (`SQL_ATTR_ASYNC_ENABLE` at statement and connection scope,
  `SQL_STILL_EXECUTING`, `SQLCompleteAsync`, and `SQL_ASYNC_MODE =
  SQL_AM_STATEMENT`); notification mode is not implemented; no wire change.
- Remote/gRPC transport: landed as ADR 0007; gRPC is the only transport.
