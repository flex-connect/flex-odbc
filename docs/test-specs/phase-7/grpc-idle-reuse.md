# gRPC idle channel reuse and shutdown (Phase 7, issue #22)

Plan task: `7-grpc-idle-reuse`. This is a host transport-lifecycle change. It
has no SQL Server baseline: it adds no `tools/sqlserver-baseline` scenario, no
`REQUIRED_SCENARIOS` name, no capture, and no `test-data/expected/*` change.

## Reference

- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlallochandle-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlfreehandle-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlconnect-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqldisconnect-function?view=sql-server-ver17

## Reference digest

Verbatim from the pages above, with the Markdown escape backslashes removed.
Only the lifecycle statements the design must preserve are quoted. The
reference does not describe a channel at all: closing it is invisible at the
API level, so the ODBC handle invariants below are the whole contract.

### `alloc_handle` — SQLAllocHandle

Returns:

> SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_INVALID_HANDLE, or SQL_ERROR.

Environment handle:

> An environment handle provides access to global information such as valid connection handles and active connection handles.

> To request an environment handle, an application calls **SQLAllocHandle** with a *HandleType* of SQL_HANDLE_ENV and an *InputHandle* of SQL_NULL_HANDLE. The driver allocates memory for the environment information and passes the value of the associated handle back in the *\*OutputHandlePtr* argument. The application passes the *\*OutputHandle* value in all subsequent calls that require an environment handle argument.

Applicable SQLSTATE rows:

| SQLSTATE | Error | Description |
| --- | --- | --- |
| HY001 | Memory allocation error | (DM) The Driver Manager was unable to allocate memory for the specified handle. The driver was unable to allocate memory for the specified handle. |
| HY009 | Invalid use of null pointer | (DM) The *OutputHandlePtr* argument was a null pointer. |
| HY092 | Invalid attribute/option identifier | (DM) The *HandleType* argument was not: SQL_HANDLE_ENV, SQL_HANDLE_DBC, SQL_HANDLE_STMT, or SQL_HANDLE_DESC. |

### `free_handle` — SQLFreeHandle

Returns:

> SQL_SUCCESS, SQL_ERROR, or SQL_INVALID_HANDLE.

> If **SQLFreeHandle** returns SQL_ERROR, the handle is still valid.

Applicable SQLSTATE row and comments:

| SQLSTATE | Error | Description |
| --- | --- | --- |
| HY010 | Function sequence error | (DM) The *HandleType* argument was SQL_HANDLE_ENV, and at least one connection was in an allocated or connected state. **SQLDisconnect** and **SQLFreeHandle** with a *HandleType* of SQL_HANDLE_DBC must be called for each connection before calling **SQLFreeHandle** with a *HandleType* of SQL_HANDLE_ENV. |

> Before it calls **SQLFreeHandle** with a *HandleType* of SQL_HANDLE_ENV, an application must call **SQLFreeHandle** with a *HandleType* of SQL_HANDLE_DBC for all connections allocated under the environment. Otherwise, the call to **SQLFreeHandle** returns SQL_ERROR and the environment and any active connection remains valid.

### `connect` — SQLConnect

Returns:

> SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_ERROR, SQL_INVALID_HANDLE, or SQL_STILL_EXECUTING.

Applicable SQLSTATE rows:

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 08001 | Client unable to establish connection | The driver was unable to establish a connection with the data source. |
| 08002 | Connection name in use | (DM) The specified *ConnectionHandle* had already been used to establish a connection with a data source, and the connection was still open or the user was browsing for a connection. |
| 08S01 | Communication link failure | The communication link between the driver and the data source to which the driver was trying to connect failed before the function completed processing. |
| IM001 | Driver does not support this function | (DM) The driver specified by the data source name does not support the function. |

> When the application calls **SQLDisconnect**, the Driver Manager calls **SQLDisconnect** in the driver. However, it does not disconnect the driver. This keeps the driver in memory for applications that repeatedly connect to and disconnect from a data source.

### `disconnect` — SQLDisconnect

Summary and returns:

> **SQLDisconnect** closes the connection associated with a specific connection handle.

> SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_ERROR, SQL_INVALID_HANDLE, or SQL_STILL_EXECUTING.

Applicable SQLSTATE row:

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 08003 | Connection not open | (DM) The connection specified in the argument *ConnectionHandle* was not open. |

Statements on disconnect (relevant to the reconnect cycle):

> If an application calls **SQLDisconnect** before it has freed all statements associated with the connection, the driver, after it successfully disconnects from the data source, frees those statements and all descriptors that have been explicitly allocated on the connection.

## Configuration contract

`TransportIdleTimeoutMs` is a new `REG_SZ` driver-key value holding decimal
milliseconds. It is read once at `SQLAllocHandle(SQL_HANDLE_ENV)` with the rest
of the configuration (ADR 0008 decision 2: material is read once per
environment).

- Absent or empty -> `300000` ms (300 s, matching the server SDK's
  `DEFAULT_IDLE_TIMEOUT`).
- `0` -> the host idle close is disabled; the channel stays open until
  `SQLFreeHandle(ENV)`.
- Present but unusable (negative, non-numeric, overflow) -> the environment is
  present-but-unusable configuration: `SQLAllocHandle(ENV)` returns
  `SQL_SUCCESS` with a host-only environment, and the connect entrypoints
  report `IM001` on the DBC before DSN resolution or any request (the existing
  ADR 0007 rule; the reference's SQLConnect `IM001` row is (DM) and this is the
  driver's own unusable-configuration convention).

One channel per environment is unchanged: no cross-environment pooling, no
per-connection channels, and one data request slot (D11/ADR 0002).

## Idle-close and reuse policy

The host closes the environment channel only when all of these hold:

1. no request is in flight (data, cancel, or auth refresh);
2. no connection under the environment is connected;
3. at least `TransportIdleTimeoutMs` has elapsed since the last request
   completed.

An idle close ends the server-side session by closing the channel. No
`free_env` is sent for an idle close.

Reuse: the environment handle and its allocated (disconnected) connection
handles stay valid. The next sidecar-backed call transparently re-establishes
the channel and reruns `hello` + `alloc_env` with the same resolved
plan/material (the token is not re-read), then sends the operation. A connected
connection prevents an idle close.

No request loss: the close decision and channel acquisition are serialized. A
call either starts on the still-open channel (which is then not idle) or
reopens it; a close never happens with a call in flight.

Re-establish failure: reported by the calling operation with the existing
classification — connect entrypoint `08001`; later data call `08S01`. The
environment is not permanently host-only; a later call may retry.

`SQLFreeHandle(ENV)` stops and joins the idle timer; if the channel is already
idle-closed, no `free_env` is sent and the free still succeeds. A cancel with no
operation in flight on an idle-closed environment is the usual advisory
`SQL_SUCCESS` with no request.

There is no new wire message and no protocol bump.

## Test matrix

File: `test-harness/tests/grpc_idle_reuse.rs`. One test per row; each drives the
real linked SDK (`LibraryDriver`) through `flex_odbc_test_harness::grpc_conformance`
helpers against an in-process listener whose own idle close is disabled
(`server_config` uses `idle_timeout: Duration::ZERO`), so any close observed is
host-driven.

- `idle_close_reopens_on_the_next_connect` (a) — timeout 100 ms; alloc env, connect, disconnect; wait for `live_connections()==0`; reconnect on the same DBC succeeds, `live_connections()==1`, and a statement executes and fetches a row. Env and DBC handles stay valid.
- `connected_handle_prevents_the_idle_close` (b) — timeout 50 ms; stay connected, wait 300 ms (> 4x), `live_connections()` stays 1 and a query still works.
- `zero_idle_timeout_disables_the_close` (c) — `TransportIdleTimeoutMs=0`; connect, disconnect, wait 300 ms (> 4x the 50 ms control timeout), `live_connections()` stays 1.
- `in_flight_request_prevents_the_idle_close` (d) — timeout 50 ms; `StubFactory::block_until_released(StubCall::ExecDirect)`; run `SQLExecDirect` on a thread, wait for `BlockControl.started`, wait 250 ms (> 4x), assert `live_connections()==1` and the call has not returned; release; assert `SQL_SUCCESS`.
- `reconnect_racing_an_idle_close_loses_nothing` (e) — timeout 25 ms; 20 cycles of connect -> allocate statement -> query -> fetch -> free statement -> disconnect -> immediate reconnect; every connect succeeds and every query returns a row; under a few seconds.
- `free_env_after_an_idle_close_succeeds` (f) — timeout 50 ms; idle-close the channel, free the DBC, then `SQLFreeHandle(ENV)` is `SQL_SUCCESS` and does not block.
- `invalid_idle_timeout_is_im001` (g) — `TransportIdleTimeoutMs` set to `not-a-number`, `-1`, and an overflow value in turn: `SQLAllocHandle(ENV)` succeeds, no channel opens, and `SQLConnect` is `SQL_ERROR` with SQLSTATE `IM001` on the DBC.

## Expected outcomes (post-implementation contract)

| Case | Call | Return | SQLSTATE | Observation |
| --- | --- | --- | --- | --- |
| a | `alloc_handle(ENV)` | `SQL_SUCCESS` | — | host-only or live per configuration; channel live |
| a | `connect` (first) | `SQL_SUCCESS` | — | `live_connections()==1` |
| a | `disconnect` | `SQL_SUCCESS` | — | channel closes after 100 ms idle |
| a | `connect` (after close) | `SQL_SUCCESS` | — | `live_connections()==1`; handles still valid |
| a | `exec_direct` + `fetch` + `get_data` | `SQL_SUCCESS` | — | one row |
| b | any call during 300 ms | `SQL_SUCCESS` | — | `live_connections()` stays 1 |
| c | any call during 300 ms | `SQL_SUCCESS` | — | `live_connections()` stays 1 (disabled) |
| d | `exec_direct` while blocked | not returned | — | `live_connections()==1` for > 4x timeout |
| d | `exec_direct` after release | `SQL_SUCCESS` | — | request was not lost |
| e | each `connect`/`exec_direct`/`fetch`/`get_data` | `SQL_SUCCESS` | — | 20/20 cycles, one row each |
| f | `free_handle(ENV)` after idle close | `SQL_SUCCESS` | — | bounded, no `free_env` sent |
| g | `alloc_handle(ENV)` | `SQL_SUCCESS` | — | host-only; no channel opens |
| g | `connect` | `SQL_ERROR` | `IM001` | on the DBC, before DSN resolution |

## Failure classification

- Re-establish failure at a connect entrypoint: `08001` (reference SQLConnect
  row; ADR 0007 §3 establish rule).
- Re-establish failure at a later data call: `08S01` (reference SQLConnect row;
  ADR 0007 §3 established-session rule).
- A present-but-unusable `TransportIdleTimeoutMs`: environment allocation is
  `SQL_SUCCESS` host-only and the connect entrypoints are `IM001` (existing
  discovery rule; see Conflicts).
- An idle close itself reports nothing: it is invisible at the API level, and
  the next call re-establishes under the operation's normal classification.

## Commands

```powershell
cargo test -q -p flex-odbc-test-harness --test grpc_idle_reuse -- --test-threads=1
cargo test -q -p flex-odbc-test-harness --test grpc_conformance -- --test-threads=1
```

## Replay plan

- No `ScenarioDefinition` is added or replaced; no `tools/sqlserver-baseline`
  edit and no capture. There is no `replay`/`portability` classification
  because these are SDK conformance tests, not baseline scenarios.
- `PENDING_REPLAY` entries added or removed: none.
- Assertions are Rust test assertions, not `step_matches`.
- Outcomes per scenario (current state 2026-12-11, before implementation; the
  coder moves every row to green without changing this spec's contract):
  - `idle_close_reopens_on_the_next_connect` — RED: no host idle close.
  - `connected_handle_prevents_the_idle_close` — green today, trivially (no
    close exists); becomes a real guard with the feature.
  - `zero_idle_timeout_disables_the_close` — green today, trivially; becomes a
    real guard with the feature.
  - `in_flight_request_prevents_the_idle_close` — green today, trivially (the
    open connection already implies no close); becomes a real guard.
  - `reconnect_racing_an_idle_close_loses_nothing` — green today, trivially (no
    close to race); becomes a real race guard.
  - `free_env_after_an_idle_close_succeeds` — RED: no idle close to free after.
  - `invalid_idle_timeout_is_im001` — RED: the value is ignored and the connect
    succeeds.
- `test-harness/tests/grpc_conformance.rs` stays green unchanged; the only
  support change is the additive `GrpcConfig::set(name, value)` test hook.

## Conflicts / pending

- `docs/archive/deferred.md` still records "#22 is closed as option C: reuse and idle
  shutdown are deferred" and "Idle channel reuse/shutdown is tracked in #22".
  This task reopens #22 under the settled design contract; the architect should
  update those entries when the slice lands. They are not a reference conflict.
- `docs/developer/sidecar-guide.md` §3 says "There is no reconnect: a closed or failed
  channel makes later calls fail fast, and the application must allocate a new
  environment." Under this contract a *host-initiated idle close* is
  transparently re-established; a server-initiated close or transport failure
  still fails fast. The guide needs that distinction when the feature lands.
- The ODBC reference is silent on channel lifetime, so it is the source for
  handle validity only. No capture is or can be an oracle for this behavior.
