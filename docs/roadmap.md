# Implementation roadmap and driver protocol

This is the durable master plan for growing flex-odbc from connection-level
support to a working execute/fetch driver. One **driver agent** (a Claude Code
session) executes it and may delegate bounded units to subagents. The ledger at
the bottom is the source of truth for progress across sessions: update it in the
same commit that completes a phase.

## Current ground truth

- The DLL exports 12 entrypoints, all environment/connection lifecycle,
  connect, and diagnostics (`tests/abi/tests/exports.rs`, `scripts/test.ps1`).
- Statement handles exist internally (`sdk/src/odbc/handles/`: `alloc_stmt`,
  `free_stmt`, free-with-live-children checks) but no statement entrypoint is
  exported. `SQLAllocHandle(SQL_HANDLE_STMT)` already works locally.
- The protocol v1 envelope carries only `hello`, `alloc_env`, `free_env`,
  `set_env_attr`, `alloc_connect`, `connect`, `disconnect`, `free_connect`.
  `ExecuteRequest`, `FetchRequest`, and `RowSet` are defined outside the
  envelope and unused.
- Three sidecar samples implement v1 (Rust, C#, Java). `test-harness` provides
  a reusable library and the `flex-odbc-test-harness` CLI to run the connection
  lifecycle against any sidecar (linked library or built DLL).
- No `SQLCancel`/`SQLCancelHandle`, request deadline, or ODBC asynchronous
  execution exists. One data request is outstanding per environment, and a hung
  sidecar blocks the caller (issue #1, ADR 0002).

## Decisions

**D1 — statement handles are host-local tokens, but allocation requires a
connected connection.** Captured SQL Server behavior
(`alloc_stmt_on_allocated_connection`) returns `SQL_ERROR`/`08003` when a
statement is allocated on a connection that is not connected, and
`SQLDisconnect` invalidates live statement handles. Keep the token host-local
(no sidecar round-trip), reject allocation while disconnected, and treat
statements as closed by disconnect. The sidecar learns a statement on its first
statement-scoped request and keys cursor state by
`(connection_id, statement_id)`. Statement ids may repeat across processes;
they are scoped to their connection in every message.

**D2 — one PR per phase.** Shared files (`proto/*.proto`, the dispatch `match`,
`ffi/`, the export lists in `tests/abi` and `scripts/test.ps1`,
`tools/sqlserver-baseline/Scenarios/`, and the three sample dispatchers) change
once per PR instead of colliding across functions. Implementation is sequential
within a phase; review fans out.

**D3 — every phase is gated** by `cargo fmt --all -- --check`, `cargo clippy
--workspace --all-targets -- -D warnings`, and `.\scripts\test.ps1`, plus the
external-sidecar conformance tier when sidecars are configured.

**D4 — deferred findings** are recorded in `docs/deferred.md` in the phase PR.
The driver files them as GitHub issues only in a batch the user approves.

**D5 — subagents that build or test use worktree isolation**, because the suite
requires `--test-threads=1` and mutates process-global `FLEX_ODBC_CONFIG` /
`MOCK_SIDECAR_*`; two agents in one tree also contend for `target/`.

**D6 — SQL Server baseline capture lives in one .NET tool.** `tools/sqlserver-baseline`
is a console app with `load`, `queries`, `functions`, and `all` commands. It
loads the fixture schema, writes `test-harness/data/expected/*.csv`, and writes
`test-harness/data/expected/function-baselines.json`. Inline PowerShell
`Add-Type` was rejected as unreviewable, and separate scripts would duplicate
the setup path; one tool owns the SQL Server side of both baselines.

**D7 — `statement_id` is the host registry token**, scoped by `connection_id`.
It is never sidecar-assigned.

**D8 — `SQLExecDirect` has its own `ExecDirectRequest` body.** One round-trip;
a later `SQLExecute` is a sequence error, matching the capture.

**D9 — each baseline step has a `match` policy.** Return code and SQLSTATE are
asserted where portable; SQL Server message text and native errors are recorded
but never asserted. Server-specific scenarios are `capture-only`.

**D10 — `SQLFreeStmt` options follow the capture.** CLOSE, UNBIND, and
RESET_PARAMS succeed; an unknown option is `SQL_ERROR`/`HY092`.

**D11 — host serialization is a choice, not a Driver Manager rule.** The Driver
Manager enforces per-handle function-sequence rules (`HY010`) but explicitly
permits out-of-band `SQLCancel`; different connection handles may run
concurrently subject to the driver's thread-safety level. The host keeps one
data request in flight per environment; cancellation is the only control
exception (ADR 0002).

**D12 — pipe is the only transport.** `ipc.mode=pipe` is the only implemented and
accepted value. A socket/gRPC/remote sidecar is not an `ipc.mode` switch: it
changes the trust boundary and needs a separate ADR covering localhost exposure,
per-spawn tokens, TLS/mTLS for remote, and authorization (ADR 0002).

**D13 — cancellation is same-pipe, single-slot control.** The first
implementation adds `CancelRequest`/`CancelResponse` and a worker-side cancel
hook; general multiplexing and per-connection concurrency are not adopted
(ADR 0002, #1).

**D14 — fetch is pull/unary.** The host sends a fetch request only when the
application calls `SQLFetch`; no server streaming or prefetch (ADR 0002).

**D15 — async execution and idle reuse are tracked, not implemented.** ODBC
async (`SQL_ATTR_ASYNC_ENABLE`, `SQL_STILL_EXECUTING`, `SQLCompleteAsync`) and
sidecar idle reuse/shutdown are future work (#1, #22).

## Definition of done per entrypoint

1. Export in `sdk/src/odbc/ffi/` under `guard_with_handle`, with handle
   validation, `SAFETY` comments, and diagnostics.
2. Proto messages, `Request`/`Response` oneof entries, and Rust dispatch.
3. Mock sidecar handler plus failure modes.
4. Rust, C#, and Java sample dispatchers (all three implement protocol v1).
5. `tests/abi` `EXPORTED` and behavior tests; `scripts/test.ps1` expected list.
6. Conformance tests for success and error paths.
7. Docs: README capability list, `DEVELOPMENT.md`, and the CLAUDE.md
   follow-up list where relevant.
8. fmt, clippy, and `.\scripts\test.ps1` green.
9. Expectations come from SQL Server: function-level codes and diagnostics from
   `function-baselines.json`, result rows from `data/expected/*.csv`. Never
   hand-write either; extend the capture catalog instead.
10. Cross-process entrypoints inherit the per-request deadline and cancellation
    rules from ADR 0002; add a timeout test and, for long-running operations, a
    cancel test.

## Phases

| Phase | Scope | Depends on | Main risk |
|---|---|---|---|
| 0a | Baseline capture: `tools/sqlserver-baseline` (load/queries/functions/all), checked-in CSVs and JSON, Rust schema/matcher validation | — | scenario catalog completeness |
| 0 | Statement spine: statement identity in the envelope, `SQLAllocStmt`, `SQLFreeStmt` (drop), `SQLPrepare`, `SQLExecDirect`, `SQLExecute` happy path | 0a | protocol shape |
| 1 | Result metadata: `SQLNumResultCols`, `SQLDescribeCol`, `SQLRowCount`, `SQLColAttribute` | 0 | descriptor semantics |
| 2 | Fetch path: `SQLFetch`, `SQLGetData`, `SQLBindCol`, `SQLCloseCursor`, `SQLFreeStmt` close/reset | 0, 1 | buffer/indicator handling |
| 3 | Parameters: `SQLBindParameter`, `SQLDescribeParam`, `SQLNumParams` | 2 | type conversions |
| 4 | Catalog/info: `SQLTables`, `SQLColumns`, `SQLGetInfo`, `SQLGetFunctions`, `SQLGetTypeInfo` | 0, 2 | repetitive, good Workflow candidate |
| 5 | Attributes and wide entrypoints: connect/stmt attrs, `SQL...W` | 1–4 | `SQLWCHAR` encoding |

Phase 4 is the one place a deterministic `Workflow` pipeline (implement →
review per function) is likely cheaper than sequential driver work, because the
functions share an identical shape.

Tracked separately, not in this plan: read timeouts and out-of-band cancellation
(#1; ADR 0002), sidecar reuse and idle shutdown (#22), ODBCINST.INI configuration
(#3), Linux/unixODBC (#4), a Windows setup DLL, ODBC asynchronous execution
(`SQL_ATTR_ASYNC_ENABLE`, `SQL_STILL_EXECUTING`, `SQLCompleteAsync`), and
remote/gRPC sidecars (future ADR).

| Follow-up | Tracking |
|---|---|
| Read timeouts and `SQLCancel`/`SQLCancelHandle` | #1, ADR 0002 |
| Sidecar reuse and idle shutdown | #22 |
| Windows Job Object / Unix reaping | #22, ADR 0001 |
| ODBC async execution | future ADR; out of scope in #1 |
| Remote/gRPC transport | future ADR; not an `ipc.mode` |
| Pull/unary fetch | Phase 2; ADR 0002 |

## Phase 0 specification

### Protocol additions

One response shape: extend `OperationResponse` with an optional `RowSet` so
execute and fetch replies reuse the ordered-dispatch contract (one data request
outstanding, response matched by `request_id`); the only control exception is the
`CancelRequest` frame defined in ADR 0002.

```proto
message PrepareRequest   { uint64 connection_id = 1; uint64 statement_id = 2; string query = 3; }
message ExecuteRequest   { uint64 connection_id = 1; uint64 statement_id = 2; uint32 max_rows = 3; }
message ExecDirectRequest{ uint64 connection_id = 1; uint64 statement_id = 2; string query = 3; uint32 max_rows = 4; }
message FetchRequest     { uint64 connection_id = 1; uint64 statement_id = 2; uint32 max_rows = 3; }
message FreeStmtRequest  { uint64 connection_id = 1; uint64 statement_id = 2; }

message OperationResponse {
  bool success = 1;
  string sql_state = 2;
  string error_message = 3;
  uint64 connection_id = 4;
  RowSet row_set = 5;
}
```

Envelope entries are `prepare = 18`, `execute = 19`, `exec_direct = 20`,
`fetch = 21`, and `free_stmt = 22`. `fetch` is defined in Phase 0 so the wire
contract changes once, but no Phase 0 entrypoint sends it; sidecars answer it
with the captured `HY010` semantics until Phase 2.

The existing `ExecuteRequest`/`FetchRequest`/`ExecuteResponse`/`FetchResponse`
messages outside the envelope are replaced by the entries above; the three
samples and the mock are updated in the same PR.

### Host behavior

- `SQLAllocStmt` / `SQLAllocHandle(STMT)` is a host-local token, but it returns
  `SQL_ERROR`/`08003` unless the connection is connected (captured).
- `SQLPrepare(stmt, sql, len)` sends `prepare`; an empty or invalid statement
  may still succeed at prepare and fail at execute (captured).
- `SQLExecDirect(stmt, sql, len)` sends `exec_direct` in one round-trip; a later
  `SQLExecute` is `HY010` (captured).
- `SQLExecute(stmt)` requires a successful prepare; a second execute after
  prepare is `24000`; execute before prepare is `HY010` (captured).
- `SQLExecute` buffers the initial `RowSet` for Phase 2 fetch.
- `SQLFreeStmt`: `SQL_DROP` releases the sidecar statement and frees the handle;
  `SQL_CLOSE`, `SQL_UNBIND`, and `SQL_RESET_PARAMS` succeed; an unknown option is
  `HY092` (captured).
- `SQLFreeHandle(SQL_HANDLE_STMT)` sends a best-effort `free_stmt` before the
  local free.
- `SQLDisconnect` invalidates live statement handles (captured); the sidecar
  drops all statement state for that connection, and later statement calls are
  `SQL_INVALID_HANDLE`.

### Out of scope for Phase 0

Binding, descriptors, parameters, row count (Phase 1), `SQLCloseCursor`,
scrollable fetch, and wide entrypoints.

## Orchestration protocol

- The **driver** owns the shared files in D2 and does all commits and PRs.
- Per phase: settle the protocol shape → scaffold shared files in one commit →
  implement entrypoints sequentially (one subagent per entrypoint or a bounded
  batch) → fan out reviewers in parallel (correctness, ODBC/ABI spec, tests) →
  apply fixes → run the D3 gate → commit → open the phase PR → stop for user
  review.
- Subagents return a structured report: files changed, commands run and their
  results, and `deferred` items as `{title, body, rationale}`.
- The driver may not push or open a PR without the user's explicit go for that
  phase; it never merges.
- Update the ledger below on every phase completion, including deferred items.

## Ledger

| Phase | Status | Branch / PR | Deferred items |
|---|---|---|---|
| 0a | done | `feature/function-baselines` | replay in 0; deviations in `docs/deferred.md` |
| 0 | planned | — | — |
| 1 | planned | — | — |
| 2 | planned | — | — |
| 3 | planned | — | — |
| 4 | planned | — | — |
| 5 | planned | — | — |
