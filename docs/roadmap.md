# Implementation roadmap and driver protocol

This is the durable master plan for growing flex-odbc from connection-level
support to a working execute/fetch driver. One **driver agent** (a Claude Code
session) executes it and may delegate bounded units to subagents. The ledger at
the bottom is the source of truth for progress across sessions: update it in the
same commit that completes a phase.

## Current ground truth

- The DLL exports 12 entrypoints, all environment/connection lifecycle,
  connect, and diagnostics (`tests/abi/tests/exports.rs`, `scripts/test.ps1`).
- Statement handles exist internally (`sdk/src/odbc/handles.rs`: `alloc_stmt`,
  `free_stmt`, free-with-live-children checks) but no statement entrypoint is
  exported. `SQLAllocHandle(SQL_HANDLE_STMT)` already works locally.
- The protocol v1 envelope carries only `hello`, `alloc_env`, `free_env`,
  `set_env_attr`, `alloc_connect`, `connect`, `disconnect`, `free_connect`.
  `ExecuteRequest`, `FetchRequest`, and `RowSet` are defined outside the
  envelope and unused.
- Three sidecar samples implement v1 (Rust, C#, Java). `test-harness` provides
  a reusable library and the `flex-odbc-test-harness` CLI to run the connection
  lifecycle against any sidecar (linked library or built DLL).

## Decisions

**D1 — statement handles stay host-local tokens.** ODBC allows allocating a
statement on a connection that is not connected (only prepare/execute fail), so
allocation must not require a sidecar round-trip. The sidecar learns a statement
on its first statement-scoped request and keys cursor state by
`(connection_id, statement_id)`. Statement ids may repeat across processes;
they are scoped to their connection in every message.

**D2 — one PR per phase.** Shared files (`proto/driver.proto`, the dispatch
`match`, `ffi.rs`, the export lists in `tests/abi` and `scripts/test.ps1`, and
the three sample dispatchers) change once per PR instead of colliding across
functions. Implementation is sequential within a phase; review fans out.

**D3 — every phase is gated** by `cargo fmt --all -- --check`, `cargo clippy
--workspace --all-targets -- -D warnings`, and `.\scripts\test.ps1`, plus the
external-sidecar conformance tier when sidecars are configured.

**D4 — deferred findings** are recorded in `docs/deferred.md` in the phase PR.
The driver files them as GitHub issues only in a batch the user approves.

**D5 — subagents that build or test use worktree isolation**, because the suite
requires `--test-threads=1` and mutates process-global `FLEX_ODBC_CONFIG` /
`MOCK_SIDECAR_*`; two agents in one tree also contend for `target/`.

## Definition of done per entrypoint

1. Export in `sdk/src/odbc/ffi.rs` under `guard_with_handle`, with handle
   validation, `SAFETY` comments, and diagnostics.
2. Proto messages, `Request`/`Response` oneof entries, and Rust dispatch.
3. Mock sidecar handler plus failure modes.
4. Rust, C#, and Java sample dispatchers (all three implement protocol v1).
5. `tests/abi` `EXPORTED` and behavior tests; `scripts/test.ps1` expected list.
6. Conformance tests for success and error paths.
7. Docs: README capability list, `DEVELOPMENT.md`, and the CLAUDE.md
   follow-up list where relevant.
8. fmt, clippy, and `.\scripts\test.ps1` green.

## Phases

| Phase | Scope | Depends on | Main risk |
|---|---|---|---|
| 0 | Statement spine: statement identity in the envelope, `SQLAllocStmt`, `SQLFreeStmt` (drop), `SQLPrepare`, `SQLExecDirect`, `SQLExecute` happy path | — | protocol shape |
| 1 | Result metadata: `SQLNumResultCols`, `SQLDescribeCol`, `SQLRowCount`, `SQLColAttribute` | 0 | descriptor semantics |
| 2 | Fetch path: `SQLFetch`, `SQLGetData`, `SQLBindCol`, `SQLCloseCursor`, `SQLFreeStmt` close/reset | 0, 1 | buffer/indicator handling |
| 3 | Parameters: `SQLBindParameter`, `SQLDescribeParam`, `SQLNumParams` | 2 | type conversions |
| 4 | Catalog/info: `SQLTables`, `SQLColumns`, `SQLGetInfo`, `SQLGetFunctions`, `SQLGetTypeInfo` | 0, 2 | repetitive, good Workflow candidate |
| 5 | Attributes and wide entrypoints: connect/stmt attrs, `SQL...W` | 1–4 | `SQLWCHAR` encoding |

Phase 4 is the one place a deterministic `Workflow` pipeline (implement →
review per function) is likely cheaper than sequential driver work, because the
functions share an identical shape.

Tracked separately, not in this plan: read timeouts/cancel (#1), ODBCINST.INI
configuration (#3), Linux/unixODBC (#4), a Windows setup DLL, and `SQLCancel`.

## Phase 0 specification

### Protocol additions

One response shape: extend `OperationResponse` with an optional `RowSet` so
execute and fetch replies reuse the ordered-dispatch contract (one request
outstanding, response matched by `request_id`).

```proto
message PrepareRequest  { uint64 connection_id = 1; uint64 statement_id = 2; string query = 3; }
message ExecuteRequest  { uint64 connection_id = 1; uint64 statement_id = 2; int32 max_rows = 3; }
message FetchRequest    { uint64 connection_id = 1; uint64 statement_id = 2; int32 max_rows = 3; }
message FreeStmtRequest { uint64 connection_id = 1; uint64 statement_id = 2; }

message OperationResponse {
  bool success = 1;
  string sql_state = 2;
  string error_message = 3;
  uint64 connection_id = 4;
  RowSet row_set = 5;
}
```

The existing `ExecuteRequest`/`FetchRequest`/`ExecuteResponse`/`FetchResponse`
messages outside the envelope are replaced by the entries above; the three
samples and the mock are updated in the same PR.

### Host behavior

- `SQLAllocStmt(connection, &stmt)` → the existing local `alloc_stmt`.
- `SQLPrepare(stmt, sql, len)` → `prepare` request; tracks a prepared flag and
  reports sequence errors on a disconnected connection.
- `SQLExecDirect(stmt, sql, len)` → `prepare` (or a combined exec-direct path)
  then `execute`.
- `SQLExecute(stmt)` → `execute`; returns the initial `RowSet` to an internal
  buffer for Phase 2 fetch/drain.
- `SQLFreeStmt(stmt, SQL_DROP)` → local free plus best-effort `free_stmt`;
  other options return `HY092` until Phase 2.
- `SQLFreeHandle(SQL_HANDLE_STMT)` → same best-effort `free_stmt` before the
  local free.

### Out of scope for Phase 0

Binding, descriptors, parameters, row count, close/reset semantics, scrollable
fetch, and wide entrypoints.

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
| 0 | planned | — | — |
| 1 | planned | — | — |
| 2 | planned | — | — |
| 3 | planned | — | — |
| 4 | planned | — | — |
| 5 | planned | — | — |
