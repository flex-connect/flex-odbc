# ADR 0003: ODBC object model, descriptors, and the host query pipeline

- **Status:** Accepted; the object model, explicit descriptor handles, the
  Phase 1 metadata functions, column-wise `SQLBindCol`, row-wise/array binding,
  and the descriptor field API are implemented. Searched-DML row counts use
  `OperationResponse.affected_rows`.
- **Implementation:** implemented — `sdk/src/odbc/handles/`, `sdk/src/odbc/descriptor/`
- **Date:** 2026-12-02
- **Deciders:** project owner
- **Related:** ADR 0001 (sidecar lifecycle and envelope), ADR 0002 (IPC
  concurrency), `docs/roadmap.md` Phases 1–3, `docs/deferred.md`
- **Wire impact:** none. Descriptors are application-side, host-local ODBC
  state; the result wire types stay the transport payload.

## Context

The host currently has handle objects but no object model for execution:

- `Environment`, `Connection`, and `Statement` are handle objects in
  `sdk/src/odbc/handles/`, each owning a per-handle `DiagSink`; a global registry
  maps opaque tokens to them (`handles/registry.rs`). Children hold parent
  **tokens** (`Statement.connection: usize`), and the registry enforces
  lifetime and parent/child rules.
- Result state is a `Cursor` living beside the statement in
  `handles/statement.rs`: metadata, the current `Page`, row position, and
  part-read state. The cursor holds the generated protobuf types (`Result`,
  `Page`, `Row`, `Cell`, `Column`) directly.
- `SQLGetData` logic lives in a free-function state machine
  (`sdk/src/odbc/get_data.rs`) that takes `&mut Cursor`.
- There was no `Query` object when this ADR was accepted: `SQLExecDirect` read
  the SQL text and sent it verbatim in `ExecDirectRequest`, and
  `SQLPrepare`/`SQLExecute` were unimplemented. Decision 2's query lifecycle is
  now `Statement`-owned state (amendment, 2026-12-12).
- There are no descriptor objects. `SQL_HANDLE_DESC` and `SQLHDESC` exist only
  as constants/aliases; `SQLAllocHandle(SQL_HANDLE_DESC)` is `SQL_ERROR`, and
  the descriptor functions are absent.
- The metadata functions (`SQLNumResultCols`, `SQLDescribeCol`,
  `SQLColAttribute`, `SQLRowCount`) are unimplemented; their captures are
  pending. `SQLCreateCol`-style names are not ODBC entrypoints; the target
  functions are the four above.

The project owner has decided to introduce a real object model for query
execution and metadata, and to parse/rewrite/optimize SQL on the host in a
later change. This ADR records that design and its boundaries. It does not
change the wire, the exported entrypoint set, or any behavior by itself.

## Decisions

### 1. Handle objects stay the identity/lifetime layer

`Environment`, `Connection`, `Statement`, and the new `Descriptor` are handle
objects. Each owns its own `DiagSink`; diagnostics are never inherited from a
parent. The registry owns identity:

- Handles remain monotonic, non-reused integer tokens cast to `SQLHANDLE`;
  stale tokens miss the registry and yield `SQL_INVALID_HANDLE`.
- A child holds its parent's **token**, not an owning reference. The parent
  tracks children (`Environment.connections`, `Connection.statements`,
  `Connection.descriptors`), and freeing a parent with live children remains
  `SQL_ERROR`/`HY010`.
- `SQLDisconnect` continues to invalidate a connection's statements; the
  descriptor lifetime interaction is captured before it is pinned.

Explicit descriptors are allocated from a **connection**
(`SQLAllocHandle(SQL_HANDLE_DESC, dbc)`), added to `Connection.descriptors`,
and registered as `HandleObject::Desc(Arc<Descriptor>)`. They carry their own
diagnostics and parent token.

### 2. Domain objects own the behavior

- **Query lifecycle** — the SQL text plus lifecycle state (`Direct`,
  `Prepared`, `Executed`), owned by `Statement` as its execution state rather
  than a separate `Query` type. `SQLExecDirect` records and executes a direct
  query; `SQLPrepare` records the prepared text and its IRD; `SQLExecute`
  re-runs the prepared text. A direct execution retains its text only while its
  cursor is live, so `SQLDescribeParam` can parse its markers. A future parser
  error is carried in the prepared state and surfaced at execute, matching the
  capture that `SQLPrepare` may succeed where `SQLExecute` fails.
- **`ResultSet`** — owns the execution's result state: the cursor and the
  shared implementation row descriptor.
- **`Cursor`** — owns the current `Page`, row position, exhaustion, and the
  part-read state. The `SQLGetData` state machine becomes a cursor/result
  method; the FFI entrypoint remains a thin adapter.
- **`Descriptor`** — the descriptor object. Four implicit descriptors exist per
  statement: ARD (application row), APD (application parameter), IRD
  (implementation row), and IPD (implementation parameter). They are objects on
  the statement, not registry tokens. Explicit connection-scoped descriptors
  are registry handles and can later be bound as a statement's ARD/APD.
- **`SqlValue` and `convert/`** — the value/type layer, unchanged in role.

`Statement` owns its query lifecycle state (the direct or prepared text and
the executed flag), its `ResultSet`, and its four implicit `Descriptor`s.
`Environment` owns the sidecar process; `Connection` owns its statements and
explicit descriptors.

**Amendment (2026-12-12).** A distinct `Query` type is not required. The
Direct/Prepared/Executed lifecycle is statement-owned state in
`sdk/src/odbc/handles/statement.rs`; `ResultSet` and `Cursor` own result
behavior. The ownership split in this decision — the statement owns its query
state, result state, and four implicit descriptors — is unchanged.

### 3. Hybrid data representation

Behavior objects **own the protobuf payloads** rather than duplicating every
field into a parallel hierarchy:

- The `ResultSet`/`Cursor` keep the generated `Page`/`Row`/`Cell` payloads.
- The IRD is the domain wrapper for column metadata. Its records own the
  corresponding `Column` payload and add the derived descriptor fields the
  metadata functions expose (`TYPE_NAME`, `DISPLAY_SIZE`, `OCTET_LENGTH`, and
  the unsigned/updatable information the capture pins). The IRD is materialized
  from `Result.columns` when a result set is installed and is the host's single
  source for column metadata and conversion.
- ARD/APD records add the binding fields (`DATA_PTR`, `INDICATOR_PTR`,
  `OCTET_LENGTH_PTR`, bound C type, buffer length) when `SQLBindCol` /
  `SQLBindParameter` land.

No protobuf descriptor messages are added. Descriptors describe application
buffers and driver-reported columns; they are not sidecar wire state.

### 4. The FFI layer remains thin

`sdk/src/odbc/ffi/` keeps the C ABI entrypoints, `guard_with_handle`, handle
validation, and pointer marshalling. It calls methods on the handle/domain
objects. There is no object per function: `get_data.rs`'s policy moves onto the
cursor/result object, leaving only the C-shaped buffer work at the boundary.
Sub-domain FFI modules are allowed: a large entrypoint family may be split into
sub-domain modules (for example, `ffi/statement/` with `exec`, `fetch`,
`catalog`, `descriptor`, and `attributes`), while there is no module per
function.

Connection-open behavior follows the same rule. The completion-mode plan, DSN
resolution, prompt run, and forwarded `connect` live in
`sdk/src/odbc/connect.rs`; the C-ABI entrypoints validate handles and arguments,
call that module, and write the echoed connection string. Sidecar
operation-reply mapping lives in `sdk/src/odbc/response.rs`, which both the
domain and adapter layers use, so the domain never depends on an `ffi/` module.

### 5. Descriptors: minimal foundation now, field API with binding

The first foundation change introduces the descriptor **object model and
handles**:

- `HandleObject::Desc`, `Connection.descriptors`, registry allocation/free, and
  `SQLAllocHandle(SQL_HANDLE_DESC)` / `SQLFreeHandle(SQL_HANDLE_DESC)` through
  the existing exports.
- The four implicit descriptors on `Statement`, with the IRD materialized from
  a result set.
- No `SQLSetDescField`/`SQLGetDescField`, `SQLSetDescRec`/`SQLGetDescRec`,
  `SQLCopyDesc`, `SQLSetStmtAttr`, or `SQLGetStmtAttr` yet.

Column-wise `SQLBindCol` has landed with an internal ARD binding store. The
descriptor field API, descriptor binding via `SQL_ATTR_APP_ROW_DESC` /
`SQL_ATTR_APP_PARAM_DESC`, row-wise/array binding, and `SQLGetStmtAttr`-based
access to implicit descriptor handles arrive with `SQLBindParameter` and the
general statement-attribute work. Each ODBC function still
gets its own PR (D18). Descriptor lifetime semantics — freeing a connection
with live descriptors, disconnect, and freeing a bound descriptor — are
captured before they are pinned.

### 6. Metadata functions read the IRD; SQLRowCount is interim

Phases 1 functions are implemented one per PR, reading the statement's IRD:

- `SQLNumResultCols` — the IRD record count.
- `SQLDescribeCol` — name, concise type, size, scale, nullability from the IRD
  record; ANSI now, wide with the wide-entrypoint phase.
- `SQLColAttribute` — the IRD's numeric and string attributes; the tester adds
  and captures the attribute set (`SQL_DESC_CONCISE_TYPE`, `TYPE_NAME`,
  `NULLABLE`, `PRECISION`, `SCALE`, `DISPLAY_SIZE`, …), including any
  Driver-Manager-screened behavior.
- `SQLRowCount` — `-1` for a non-empty SELECT, and `0` when the initial result
  page is empty (a zero-row result set). A successful direct `SQLExecDirect`
  non-query reports `-1`, while a prepared non-query executed by `SQLExecute`
  reports `0` (each path follows its capture; see `docs/deferred.md`). The
  count is fixed when the result is installed so later fetches do not change
  it. Searched-DML row counts need `OperationResponse` to express
  `SQL_NO_DATA`/`SQL_SUCCESS_WITH_INFO`; that response-shape change and the DML
  semantics are deferred.

### 7. Host SQL parse/rewrite/optimize is deferred; SQL text is re-emitted

The host will eventually parse, rewrite, and optimize SQL before sending it to
the sidecar. The first form is:

- Parse and rewrite on the host with a third-party parser, then **re-emit SQL
  text** in `ExecDirectRequest`/`ExecuteRequest`. Sidecars remain SQL
  executors; no protocol change.
- Parser errors must be carried in the statement's prepared query state and
  surfaced at `SQLExecute` where the capture shows execution-time failure, not
  at `SQLPrepare`.
- Sidecar catalogs currently match normalized SQL text; either the rewritten
  text stays within what they accept or the samples are taught the rewritten
  forms. The golden query tier detects any mismatch.
- A serialized AST/plan in protobuf (with sidecar plan execution) is a later
  alternative, tracked as a follow-up, not an `ipc.mode` change.

Parameter markers (`?`) and `SQLBindParameter` interaction are part of the
later parameter work.

## Sequencing

1. **Foundation PR** — extract `ResultSet`/`Cursor` from
   `handles/statement.rs`; turn the `SQLGetData` state machine into a cursor/
   result method; introduce the implicit descriptor objects (with IRD
   materialization) and the explicit descriptor handle infrastructure.
   Wire-neutral; no new entrypoint names; tests and ABI updated. (Option A:
   extract before the metadata functions so they are written once against the
   final shape.)
2. **Metadata PRs** — `SQLNumResultCols`, `SQLDescribeCol`, `SQLColAttribute`,
   then `SQLRowCount` (`-1` for a non-empty SELECT, `0` for an empty result
   set), one function per PR. The tester captures
   `SQLColAttribute` (and any missing descriptor behavior) first.
3. **Binding and descriptors** — `SQLBindCol`/`SQLBindParameter` with the
   ARD/APD, the `SQL*Desc*` field API, and `SQLSetStmtAttr` descriptor
   attributes, one function per PR. The project owner places binding before
   the query lifecycle so bound-column retrieval is complete on the direct
   path first.
4. **Query lifecycle PRs** — `SQLPrepare` and `SQLExecute` via statement-owned
   query state (no separate `Query` type; see the amendment in decision 2), the
   horizontal counterpart to `SQLExecDirect`; `SQLExecDirect` remains the direct
   path.
5. **Host SQL pipeline** — parse/rewrite/optimize with SQL-text re-emission,
   after the object model and metadata work; the protobuf-plan alternative is
   a follow-up.

## Consequences

- Metadata functions have a conceptually correct source (the IRD) and do not
  grow ad-hoc proto-field readers.
- The `Statement`/`ResultSet` extraction changes the locking around
  `SQLExecDirect`, `SQLFetch`, `SQLGetData`, `SQLCloseCursor`, and
  `SQLFreeStmt`; those tests move with the objects.
- Descriptor handles exist before their field API; explicit descriptors are
  allocated and freed but not yet populated or bound. This is deliberate and
  documented so no caller assumes more.
- The IRD must be populated with fields the current wire does not carry
  (`TYPE_NAME`, `DISPLAY_SIZE`, `UNSIGNED`, `UPDATABLE`, …) derived from ODBC
  rules and pinned by captures; anything not derivable is captured from SQL
  Server before being reported.
- The host SQL pipeline adds a parser dependency and dialect semantics to the
  host; it is deferred and bounded to SQL-text re-emission first.

## Alternatives considered

- **Proto types as the whole domain** — rejected: metadata functions and
  descriptor semantics would keep reaching into wire fields, and descriptor
  state has no wire representation.
- **Full parallel domain wrappers for every field** — rejected: duplicated
  shape, mapping cost, and drift from the pinned wire contract.
- **Metadata functions before the object extraction** — rejected: they would be
  written against a transient `Cursor` shape and moved immediately afterwards.
- **Full descriptor API in the foundation** — rejected: most of it is unusable
  until binding exists; it would bundle several ODBC functions and captures
  into one change.
- **Protobuf plan/AST now** — rejected for now: it requires a plan schema,
  versioning, and plan execution in every sidecar; SQL-text re-emission is the
  smaller path.

## Follow-ups

Recorded in `docs/deferred.md` and queued for a user-approved issue batch:

- Host SQL parsing/rewriting/optimization and the protobuf plan/AST alternative.
- Sidecar query-catalog coordination with host-rewritten SQL.
- `SQLRowCount` for searched DML and the `OperationResponse` status shape.

## References

- `sdk/src/odbc/handles/` (handle objects and registry)
- `sdk/src/odbc/result_set.rs` (`ResultSet`/`Cursor` and the `SQLGetData`
  state machine)
- `sdk/src/odbc/convert/` (SQL/C value conversion)
- `proto/result.proto`, `proto/page.proto`, `proto/row.proto`
- ODBC reference: descriptor types and functions, `SQLDescribeCol`,
  `SQLColAttribute`, `SQLGetData`, `SQLBindCol`, `SQLBindParameter`
- ADR 0001, ADR 0002; `docs/roadmap.md` Phases 1–3
