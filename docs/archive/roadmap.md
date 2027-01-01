> **Archived 2026-12-31.** This file is a historical snapshot and is no longer
> updated; `docs/roadmap.md` redirects here. The development decisions D1–D21
> are recorded in `docs/adr/0045-development-decisions.md`; phases are in
> `docs/developer/phases.md`; agent briefs are in
> `docs/developer/agent-briefs.md`. The canonical tracking store is
> `docs/tracking/items/`; see `docs/tracking/README.md`.

# Implementation roadmap and driver protocol

This is the durable master plan for growing flex-odbc from connection-level
support to a working execute/fetch driver. One **driver agent** (a Claude Code
session) executes it and may delegate bounded units to subagents. The ledger at
the bottom is the source of truth for progress across sessions: update it in the
same commit that completes a phase.

## Current ground truth

- The DLL exports 96 entrypoints: environment/connection lifecycle
  (`SQLSetEnvAttr`/`SQLGetEnvAttr`), connect
  (ANSI/wide), `SQLPrepare(W)`, `SQLExecDirect(W)`, `SQLExecute`,
  `SQLFreeStmt`, `SQLCloseCursor`, `SQLMoreResults`, `SQLFetch`, `SQLGetData`, `SQLNumResultCols`,
  `SQLDescribeCol(W)`, `SQLColAttribute(W)`, `SQLRowCount`, `SQLBindCol`,
  `SQLBindParameter`, `SQLParamData`, `SQLPutData`, `SQLNumParams`,
  `SQLDescribeParam`, `SQLGetInfo(W)`,
  `SQLGetFunctions`, `SQLGetTypeInfo(W)`, `SQLTables(W)`, `SQLColumns(W)`,
  `SQLPrimaryKeys(W)`, `SQLForeignKeys(W)`, `SQLSetCursorName(W)`,
  `SQLGetCursorName(W)`, `SQLSetStmtAttr(W)`, `SQLGetStmtAttr(W)`,
  `SQLSetConnectAttr(W)`, `SQLGetConnectAttr(W)`, descriptor field/record access
  (`SQLGetDescField(W)`, `SQLSetDescField(W)`, `SQLGetDescRec(W)`,
  `SQLSetDescRec`, `SQLCopyDesc`), `SQLStatistics(W)`, `SQLProcedures(W)`,
  `SQLProcedureColumns(W)`, `SQLTablePrivileges(W)`, `SQLColumnPrivileges(W)`,
  `SQLSpecialColumns(W)`, `SQLNativeSql(W)`, cancellation, and
  diagnostics (`sdk/abi-tests/tests/`, `scripts/test.ps1`).
- `SQLPrepare` (ANSI) sends `prepare` with the query and installs the IRD from
  `OperationResponse.result`; it opens no cursor and caches no row count. An
  open cursor is `24000` before the request, text validation matches
  `SQLExecDirect` (`HY009`/`HY090`), and server-side validation is deferred to
  `SQLExecute`. The prepared state serves `SQLNumResultCols`, `SQLDescribeCol`,
  and `SQLColAttribute` while `SQLRowCount`/`SQLGetData` stay `HY010` and
  `SQLCloseCursor` stays `24000`. The 16 prepared-only flex/portable scenarios
  replay green against the mock and the samples.
- `SQLExecute` (ANSI) sends `execute` to re-run the query `SQLPrepare` stored.
  A never-prepared statement is `HY010` and an open cursor is `24000`, both
  before the request; a successful reply installs the `Result`/first `Page`
  while keeping the prepared state. Closing the cursor (either close path)
  restores the prepare-time IRD so the statement is re-executable and the
  metadata functions report the prepared columns. The execute-time row count
  is `-1` for a non-empty page, `0` for an empty initial page, and `0` for a
  prepared non-query (the direct non-query stays `-1`). The 18 execute
  flex/portable scenarios replay green against the mock and the samples.
- The object-model foundation landed (ADR 0003 step 1): `ResultSet`/`Cursor`
  own the result and the `SQLGetData` state machine, statements own the four
  implicit descriptors with the IRD materialized from result columns, and
  explicit connection-scoped `SQL_HANDLE_DESC` handles can be allocated and
  freed, block a parent free (`HY010`), and are invalidated by `SQLDisconnect`.
  Descriptor field/record access and row-wise/array binding have since landed.
- `SQLNumResultCols` is host-local: it reports the statement's IRD record count,
  including 0 after a successful non-query and before execute for a prepared
  statement. It is `HY010` before a successful prepare/execute and after closing
  a directly executed cursor; closing an executed prepared statement's cursor
  restores the prepared IRD. The statement tracks the prepared and executed
  states separately from the presence of a result set.
- `SQLDescribeCol` (ANSI) is host-local and reads the IRD: name, concise type,
  column size, decimal digits, and nullability, with `01004` truncation. State
  errors are `HY010` (not prepared/executed, or a directly executed cursor was
  closed), `07005` (successful non-query, checked before the index), `07009`
  (column 0 or out of range), and `HY090` (negative buffer). The prepared IRD is
  available before execute and restored after closing an executed prepared
  statement's cursor. The wide entrypoint has since landed.
- `SQLColAttribute` (ANSI) is host-local and derives the descriptor fields the
  wire does not carry (`TYPE_NAME`, `DISPLAY_SIZE`, `OCTET_LENGTH`, the
  `SQL_COLUMN_*` compatibility values, `UNSIGNED`, `UPDATABLE`, `SEARCHABLE`,
  …). `SQL_DESC_COUNT` ignores the column and is 0 after a successful non-query;
  other fields on a non-query are `07005`. Errors are `HY010`, `07009`, `HY091`,
  `HY090`, and `SQL_INVALID_HANDLE`; character output uses the reference ANSI
  `StringLength` with `01004` truncation. The wide entrypoint has since landed.
- `SQLRowCount` is host-local and returns the count cached at execute. A
  searched DML reports its count in `OperationResponse.affected_rows` (field 9,
  added for this task): `SQLExecDirect` and `SQLExecute` cache that value, and
  an explicit `0` accompanies the `SQL_NO_DATA` reply for a zero-row DML. A DML
  whose count the backend suppressed (`SET NOCOUNT ON`) sets
  `affected_rows_unavailable` (field 10) and caches `-1` on both execution
  paths. The fallback rules stay for replies that carry neither signal: `0` for
  an empty initial result page and for a prepared non-query, `-1` for a
  non-empty SELECT and a directly executed non-query. The count is `HY010`
  outside the executed state and fixed across fetches.
- `SQLBindCol` is host-local: bindings live on the statement's
  ARD, a null target with a null indicator unbinds (a non-null indicator is an
  indicator-only binding), column 0 is `07006` and out-of-range columns are
  `07009`, and `SQLFetch` writes the bound buffers with the SQLGetData
  conversion matrix (`SQL_NULL_DATA`, `22002` without an indicator, `01004`
  truncation). Bindings survive execute and both close paths; `SQL_UNBIND`
  clears them. Row-wise binding, bind offsets, and array binding are
  implemented: `SQL_ATTR_ROW_BIND_TYPE`/`SQL_ATTR_ROW_BIND_OFFSET_PTR` store the
  ARD headers and `SQL_ATTR_ROW_ARRAY_SIZE` its array size,
  `SQL_ATTR_ROW_STATUS_PTR`/`SQL_ATTR_ROWS_FETCHED_PTR` store the IRD output
  pointers, `SQLFetch` writes a block rowset with per-row statuses, and
  `SQLGetData` is `HY109` on a forward-only block rowset while a scrollable
  block rowset reads the positioned row (`SQL_GD_BLOCK` advertised).
- `SQLBindParameter` is host-local APD state: it validates the reference's
  argument rules (`07009`, `HY105`, `HY003`, `HY004`, `HY009`, `HY090`,
  `HY104`) and stores the binding. Input, input/output, and output parameters
  are implemented; the ODBC 3.8 streamed kinds bind (`SQL_SUCCESS`) and map to
  wire `input_output_type` 2/4. A kind-8 input bound buffer is `07007` at
  execute; a kind-8 data-at-execution marker enters `SQL_NEED_DATA` and the
  final data-at-execution `SQLParamData` returns the execute code. The streamed
  slice returns `SQL_PARAM_DATA_AVAILABLE` (101) when execute has no result set
  or warning, reports each streamed parameter's bound `ParameterValuePtr` token
  through `SQLParamData` in ascending parameter order, serves parameter values
  through `SQLGetData` with the SQL-to-C matrix, activates a pending stream
  after `SQLMoreResults` drains the batch, supports per-set streams for
  parameter arrays, and defers bound kinds 2/4 write-back to the final streamed
  `SQLParamData` (unchanged at execute, nothing written on failure, cancel,
  close, drop, or discard). Output-capable bindings (including kinds 2, 4, 8,
  and 16) require the sidecar's `supports_output_parameters` (`HYC00` before
  any request after the kind-8 `07007` check). Output values are written back
  through the SQLGetData conversion matrix; `SQL_GETDATA_EXTENSIONS` reports
  `SQL_GD_ANY_COLUMN | SQL_GD_ANY_ORDER | SQL_GD_BLOCK | SQL_GD_OUTPUT_PARAMS`
  (23).
  `SQLExecDirect` and `SQLExecute` snapshot the bindings, convert each C value
  to the bound SQL type, and send them as `repeated Parameter` (ADR 0004); the
  mock and the three samples substitute each marker with the value's SQL
  literal. The C-to-SQL conversion matrix follows the reference's tables for
  the character, approximate, binary, and temporal C sources; the implemented
  and `HYC00`-deferred pairs are listed in
  `docs/test-specs/phase-3/sql-bind-parameter.md`. A null value pointer binds a
  NULL parameter (or a data-at-execution one); it does not unbind.
  `SQL_RESET_PARAMS` clears the bindings. `SQLParamData` and `SQLPutData`
  implement data-at-execution input parameters host-side: a
  `SQL_DATA_AT_EXEC`/`SQL_LEN_DATA_AT_EXEC` binding makes execute return
  `SQL_NEED_DATA` with no request, `SQLParamData` reports the bound token in
  ascending parameter order, and the call after the last value assembles the
  chunks and executes once. Character C data may be chunked; `HY019`, `HY020`,
  `07S01`, `HY090`, `HY009`, and `HY010` cover the reference's argument rules. `SQLNumParams` counts the prepared
  text's `?` markers (`HY010` before a successful prepare). `SQLDescribeParam`
  is sidecar-backed: it sends a
  `describe_param` request and reports the sidecar's per-parameter SQL type,
  size, digits, and nullability; the mock and the samples parse markers;
  `07009` covers numbers below 1 and numbers past the markers. A SQL Server
  capture covers the bound-value execute path (thirteen `SQLBindParameter` +
  `SQLExecute` scenarios; six replay green and seven are `PENDING_REPLAY`);
  `SQLNumParams` and `SQLDescribeParam` remain reference-derived and
  mock-verified (`docs/test-specs/phase-3/sql-bind-parameter.md`).
- `SQLGetTypeInfo` is host-local and sends nothing to the sidecar. It installs
  the host's seven basic types (`SQL_WVARCHAR`, `SQL_BIT`, `SQL_DECIMAL`,
  `SQL_INTEGER`, `SQL_DOUBLE`, `SQL_VARCHAR`, `SQL_TYPE_TIMESTAMP`) as the
  reference's 19-column result set in `DATA_TYPE` order; `SQL_ALL_TYPES` or one
  type code selects the rows, a valid but unsupported type returns an empty
  result set, and an invalid type is `HY004`. An open cursor is `24000`, a
  successful call clears prepared state (`SQLExecute` then `HY010`), and the
  catalog is read through the existing fetch and metadata functions. The 15
  flex/portable scenarios replay green against the mock and the samples.
- `SQLTables` (ANSI) is sidecar-backed. The host forwards the four filters
  verbatim in `GetTablesRequest` (proto3 `optional` strings, so presence keeps
  the null-pointer vs zero-length distinction) with `max_rows = PAGE_SIZE`;
  the backend owns the catalog and the `%`/`_` pattern and comma-separated
  table-type value-list semantics. A successful reply installs the five-column
  `Result` and first `Page` with the execute row-count rule, clears the
  prepared state, and later pages use the existing `fetch`. An open cursor is
  `24000`, a negative filter length other than `SQL_NTS` is `HY090`, a stale or
  disconnected handle is `SQL_INVALID_HANDLE`, and a transport failure is
  `08S01`. The mock and the CSV samples expose `customers`/`orders` as
  `TABLE`, and the ten flex/portable scenarios replay green.
- `SQLColumns` (ANSI) is sidecar-backed. The host forwards the four filters
  verbatim in `GetColumnsRequest` (proto3 `optional` strings) with
  `max_rows = PAGE_SIZE`; the backend owns the column catalog and the literal
  catalog plus `%`/`_` pattern semantics for schema/table/column. A successful
  reply installs the eighteen reference columns (`TABLE_CAT` through
  `IS_NULLABLE`) and first `Page` with the execute row-count rule, clears the
  prepared state, and later pages use the existing `fetch`. An open cursor is
  `24000`, a negative filter length other than `SQL_NTS` is `HY090`, a stale or
  disconnected handle is `SQL_INVALID_HANDLE`, and a transport failure is
  `08S01`. The mock and the CSV samples expose the `customers`/`orders`
  columns, and the eleven flex/portable scenarios replay green.
- Statement handles are host-local tokens (`sdk/src/odbc/handles/`:
  `alloc_stmt`, `free`, free-with-live-children checks), and `SQLExecDirect` is
  exported. `SQLAllocHandle(SQL_HANDLE_STMT)` enforces the connected gate with
  `SQL_ERROR`/`08003` both before the first connect and after `SQLDisconnect`.
  Both gate scenarios (`alloc_stmt_on_allocated_connection`,
  `alloc_stmt_after_disconnect`) replay green. `SQLDisconnect` invalidates a
  connection's live statement handles (D1), so a subsequent statement call on
  one returns `SQL_INVALID_HANDLE`.
- `SQLFetch` landed early in Phase 2 (D19). It advances a cursor over the
  `Page` that `SQLExecDirect` or `SQLExecute` buffered on the statement: a
  never-executed or prepared-not-executed statement is `SQL_ERROR`/`HY010`, an
  executed statement with no result set is `SQL_ERROR`/`24000`, a buffered row
  advances and returns `SQL_SUCCESS`, and the end of the result set returns
  `SQL_NO_DATA` and stays there. A `FetchRequest` is sent only when the page
  reports `has_more`.
- `SQLGetData` reads a column of the current fetched row from the buffered
  `Page`, and the same SQL-to-C matrix backs the bound fetch. The ANSI
  entrypoint converts the typed wire value to the full target matrix:
  `SQL_C_DEFAULT` (the appendix default for the column's concise SQL type),
  `SQL_C_CHAR`, `SQL_C_WCHAR`, the integer family, `SQL_C_FLOAT`/`SQL_C_DOUBLE`,
  `SQL_C_BIT`, `SQL_C_TYPE_DATE`/`TIME`/`TIMESTAMP`,
  `SQL_C_NUMERIC`/`SQL_NUMERIC_STRUCT`, `SQL_C_BINARY`, `SQL_C_GUID`/`SQLGUID`,
  and every `SQL_C_INTERVAL_*`/`SQL_INTERVAL_STRUCT` (see
  `docs/test-specs/phase-2/sql-get-data-c-data-types.md`). Character numeric
  and temporal text parses into the matching typed target; binary and GUID
  sources render as uppercase hexadecimal and canonical GUID text. Fixed
  targets ignore `BufferLength`; character targets and `SQL_C_BINARY` from a
  character or binary source part-read and return `01004` with the remaining
  length, while `SQL_C_BINARY` from every other family rejects an undersized
  buffer with `22003`; conversion failures use `HY003`,
  `07006`, `22018`, `22007`, `22003`, `01S07`, and `22015`. NULL cells return
  `SQL_NULL_DATA`, and a consumed column returns `SQL_NO_DATA`. A
  never-executed or prepared-not-executed statement is `HY010`; an executed
  statement with no result set, or with no fetched row, is `24000`; column
  numbers outside the result are `07009`.
- The real data path landed: the Rust, C#, and Java samples are CSV-backed,
  load `customers.csv`/`orders.csv` from `FLEX_ODBC_SAMPLE_DATA`, page results
  in two-row pages, and answer the fixture queries. The harness `--queries`
  tier drives execute → fetch → `SQLGetData` for `query_cases()` and compares
  the rows with the SQL Server-captured `query-baselines.json`; the expected
  CSVs are generated human-readable views. It derives the column count from the
  captured column descriptor until `SQLNumResultCols` exists. The same cases
  run against the mock in `test-harness/tests`.
- The protocol v1 envelope carries `hello`, `alloc_env`, `free_env`,
  `set_env_attr`, `alloc_connect`, `connect`, `disconnect`, `free_connect`,
  `get_info = 23`, `get_tables = 24`, `get_columns = 25`, and the Phase 0
  statement entries `prepare = 18`, `execute = 19`, `exec_direct = 20`,
  `fetch = 21`, and `free_stmt = 22`; additive statement entries since then are
  `free_cursor = 40` (D17) and `more_results = 41` (D20); the host sends
  `connect`, `disconnect`, `prepare`, `execute`, `exec_direct`, `fetch`,
  `free_stmt`, `free_cursor`, `more_results`, `get_info`, `get_tables`, and
  `get_columns` today.
- The result shape is split: `OperationResponse.result` carries `Result`/`Column`
  metadata and `OperationResponse.page` carries a bounded `Page`/`Row`/`Cell`
  batch with `has_more`. The host drives bulk reads: it asks for at most
  `PAGE_SIZE` (500) rows in `ExecDirectRequest.max_rows` and
  `FetchRequest.max_rows`, and `exec_direct` stores the `Result` and first
  `Page` on the statement for Phase 1 metadata and Phase 2 fetch.
- `SQLFreeHandle(SQL_HANDLE_STMT)` and `SQLFreeStmt(SQL_DROP)` send a
  best-effort `free_stmt` before the local free; the reply and any IPC error
  are ignored. `SQL_CLOSE` clears the buffered cursor so the next `SQLFetch` is
  `HY010`; with no cursor open it has no effect, so an executed non-query keeps
  its executed state and the next `SQLFetch`/`SQLGetData` is `24000`;
  `SQL_UNBIND` and `SQL_RESET_PARAMS` succeed with nothing bound; an unknown
  option is `SQL_ERROR`/`HY092`.
- `SQLCloseCursor` closes the cursor opened on the statement and discards the
  buffered `Page`; an open cursor sends the D17 `free_cursor` and releases the
  sidecar cursor state, while with no cursor open it stays host-local at
  `SQL_ERROR`/`24000` and sends nothing. A stale handle or a disconnected
  connection is `SQL_INVALID_HANDLE`, and a closed statement can still execute
  and open a new cursor. `SQLFreeStmt(SQL_CLOSE)` shares the release but
  succeeds with no cursor and sends nothing. Six of its scenarios replay green
  (`close_cursor_*`); the null and after-free paths are Driver-Manager
  reference-only.
- `SQLMoreResults` steps through a multi-statement batch (D20). The sidecar
  keeps the sets remaining after an execute and answers the `more_results`
  request with the next result set's `Result`/first `Page`, a row-count-only
  `affected_rows` reply, or `OperationStatus NO_DATA`. The host returns
  `SQL_NO_DATA` locally (no request) for a never-executed,
  prepared-but-not-executed, or cursor-closed statement, and advancing discards
  the current set even with unfetched rows. `SQLCloseCursor` and
  `SQLFreeStmt(SQL_CLOSE)` discard every remaining set through `free_cursor`.
  `SQLRowCount` after a zero-row intermediate searched DML is the reference's
  `SQL_NO_DATA`; the captured `SQL_SUCCESS`/0 stays a documented deviation
  (`more_results_zero_row_searched_dml` is `PENDING_REPLAY`). The other fourteen
  scenarios replay green against the mock and all three samples.
- Three sidecar samples implement v1 (Rust, C#, Java). `test-harness` provides
  a reusable library and the `flex-odbc-test-harness` CLI to run the connection
  lifecycle against any sidecar (linked library or built DLL), and `--replay`
  to run the captured function baselines (`test-harness/src/function_baseline_replay.rs`):
  flex/portable scenarios assert through the matcher, everything else is
  pending with a reason, and `test-harness/tests` replays against the mock.
- The test tiers call the driver directly (linked library, `libloading` on the
  DLL, or sidecar servers); none go through the ODBC Driver Manager. A
  DM-mediated end-to-end tier is required for real-application compatibility;
  it is planned in "Driver Manager end-to-end testing".
- The ADR 0002 cancellation protocol and exports landed:
  `SQLCancel`/`SQLCancelHandle`, `supports_cancel` capability negotiation, the
  in-flight record, and the out-of-band `CancelRequest`/`CancelResponse` call.
  The server SDKs advertise support and intercept a cancel for any in-flight
  request. A matching connection or statement cancel sends `CancelRequest`,
  the cancelled execute, fetch, or connect reports `HY008`, and a missed
  acknowledgement reports `08001` without ending the session. ODBC
  asynchronous execution does not exist. One data request is
  outstanding per environment, and a missed deadline cancels the in-flight RPC
  and keeps the session (issue #1, ADR 0002).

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

**D2 — one PR per function, one commit pair per function.** An intake batch may
bundle at most 5 functions in one PR (D18 exception); each function keeps its
own fixture commit, implementation commit, and reviewer pass. Shared files
(`proto/*.proto`, the dispatch `match`, `ffi/`, the export list
`sdk/abi-tests/exported-symbols.txt` (read by `sdk/abi-tests/tests/export_table.rs`
and `scripts/test.ps1`), `tools/sqlserver-baseline/`, and the three sample
dispatchers) change once per PR instead of colliding across functions. Within
the function PR: the tester's fixture commit (scenarios, captured JSON,
`REQUIRED_SCENARIOS`, test spec — green, adds no replay assertion) precedes
every implementation commit, there is one implementation commit per function,
and shared spine files change only in the first implementation commit.
D18 makes the function the branch/PR boundary; implementation is sequential
within a phase and review fans out.

**D18 — one ODBC function per branch and PR.** Each function gets its own
branch and PR; a second function is never bundled into a function branch/PR.
Intake-batch exception: an intake batch may bundle at most 5 functions in one
PR when they are one intake batch; each function gets its own commit pair
(fixture commit then implementation commit) and its own reviewer pass. If work
on the function reveals a minor defect in an already-implemented function, land
a separate fix PR first and base the new function PR on it. A major defect is
recorded in `docs/deferred/open.md`, filed as a GitHub issue in the next
approved batch (D4), and deferred rather than blocking the function.

**D19 — one narrow vertical slice first, then horizontal expansion.** The driver
grows by making a single end-to-end query path work with the smallest possible
feature set: connect → `SQLExecDirect` → `SQLFetch` → `SQLGetData` →
`SQLFreeHandle(SQL_HANDLE_STMT)`, with every argument, option, and C target type
reduced to the minimum that path needs to return rows. Only after that slice is
green end to end (host, samples, and the golden suites) does support widen one
axis at a time: a function (`SQLPrepare`/`SQLExecute`, `SQLCloseCursor`,
`SQLFreeStmt`), bound columns (`SQLBindCol`), parameters (`SQLBindParameter`),
scrollable fetch (`SQLFetchScroll`/`SQLExtendedFetch`), a C target type
(`SQL_C_WCHAR`), or a wide entrypoint. Each widening step is one function
across every layer (proto, host, mock, three samples, tests, docs) rather than
one layer for many functions. Minimum-viable support is acceptable when the
spec records the deferred arguments and types; this is why `SQLFetch`,
`SQLGetData`, and `SQLFreeStmt` landed before `SQLExecute`.

**D3 — every phase is gated** by `cargo fmt --all -- --check`, `cargo clippy
--workspace --all-targets -- -D warnings`, and `.\scripts\test.ps1`, plus the
external-sidecar conformance tier when sidecars are configured. Run the gate
once per commit: the reviewer does not repeat a full gate that the coder (or
the architect) already ran green on the same tree when review changes nothing.
Any review fix starts a new commit, so it gets a fresh full gate before
`reviewed`.

**D4 — deferred findings** are recorded in `docs/deferred/open.md` in the phase PR.
The driver files them as GitHub issues only in a batch the user approves.

**D5 — every agent works in its own worktree on its own branch.** The primary
checkout is never used for agent work. Sequential tester → coder → reviewer
share the task's worktree and branch because they hand off commits in order;
agents running at the same time get disjoint worktrees and branches. The
branch and worktree are deleted once the PR merges. Queue-runner tasks always
run in their dedicated `.worktrees\lane<N>` worktrees, which the runner owns.
Any other agent-created worktree lives under `.worktrees\<slug>`; the agent
that creates it owns its cleanup and removes it with `git worktree remove`
(and deletes the branch) after its PR merges or closes.
`scripts\cleanup-local.ps1` removes merged, clean ad-hoc worktrees as a
backstop.

Same-tree parallelism stays rejected for two pairs, even though the gate now
overlaps the PR with review:

- **tester with coder** — the fixture is the coder's contract and must be
  committed first; a capture written while the coder reads the spec is not a
  contract.
- **gate with reviewer** — both build in the same `target/` and run the
  harness's process-global environment (`FLEX_ODBC_ODBCINST_ROOT`,
  `MOCK_SIDECAR_*`), and the SQL Server capture is a single shared resource.
  The measured gate is 3-6 minutes; two same-tree gates double that CPU and
  can flip timing-sensitive deadline tests, so the reviewer's second gate is
  removed by policy rather than run beside the first.

**D6 — SQL Server baseline capture lives in one .NET tool.** `tools/sqlserver-baseline`
is a console app with `load`, `queries`, `functions`, and `all` commands. It
loads the fixture schema, writes `test-data/expected/*.csv` and `query-baselines.json`, and writes
`test-data/expected/function-baselines.json`. Inline PowerShell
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

**D12 — gRPC over TLS is the only transport.** The transport is a TLS gRPC
client built unconditionally and selected by the registry grammar rather than a
`transport.type` key: `TransportEndpoint=https://host[:port]` and
`ProtocolType=protobuf` are required, with `TransportTls*` material or a
`TransportTokenFile`. `transport.type` and `ipc.mode` are not configuration
keys; a stale `TransportType`, `SidecarCommand`, or `IpcTimeoutMs` is ignored.
A loopback endpoint needs a client certificate and key pair or a token file,
and a remote endpoint requires mutual TLS. Requests carry deadlines derived
from the ODBC attributes (`SQL_ATTR_LOGIN_TIMEOUT`, `SQL_ATTR_QUERY_TIMEOUT`,
`SQL_ATTR_CONNECTION_TIMEOUT`), and the environment handshake is bounded by a
fixed host constant. ADR 0007 records the transport, session fate, and security
model; ADR 0008 the authentication material. The transport, the Rust server
SDK, and end-to-end conformance have landed (Phase 7).

**D13 — cancellation is a single-slot, capability-negotiated control call.**
The first implementation adds `CancelRequest`/`CancelResponse` and a worker-side
cancel hook over gRPC, out of band from the data slot; general multiplexing and
per-connection concurrency are not adopted (ADR 0002, #1).

**D14 — fetch is pull/unary.** The host sends a fetch request only when the
application calls `SQLFetch`; no server streaming or prefetch (ADR 0002).

**D15 — statement-level async execution is implemented host-locally; idle
reuse is implemented.** ODBC async (`SQL_ATTR_ASYNC_ENABLE`,
`SQL_STILL_EXECUTING`, `SQLCompleteAsync`) landed as host-local statement-level
polling (`SQL_ASYNC_MODE = SQL_AM_STATEMENT`) over the existing single data
round-trip slot with no wire change; the ADR 0002 §8 amendment landed
2026-12-24 (grill notes
`docs/adr/0002-ipc-concurrency-cancellation-grill-notes.md`). The
per-environment channel closes after an idle timeout and reopens transparently
on the next call (#22, ADR 0007 §5).

**D16 — tests and the scenario catalog are divided by domain; scripts are
pipeline orchestration.** Protos are flat domain files with one shared package;
conformance tests are flat files under `test-harness/tests/`; SQL Server
scenarios live in `Scenarios/<Domain>Scenarios.cs` with `Catalog.All`
reproducing the checked-in JSON order. `setup-env.py`, `build-sdk.ps1`, and
`test.ps1` are pipeline stages and are not split by object.

**D17 — one active statement per connection; statement handles are unlimited.**
`SQLGetInfo` reports `SQL_MAX_CONCURRENT_ACTIVITIES = 1` and its ODBC 2.x
alias `SQL_ACTIVE_STATEMENTS = 1` (Phase 4). Allocation is not
limited: any number of statement handles may exist under a connection. "Active"
follows ODBC (results pending). The sidecar enforces the limit: a
cursor-opening exec, execute, or catalog call from another statement on the
same connection returns `SQL_ERROR`/`HY000` "Connection is busy with results for
another hstmt" (captured 2026-12-07; `concurrency_limit_second_statement_busy`).
A non-query on the active statement, `free_stmt`, disconnect, and `free_connect`
release the slot. The host will not duplicate the check; the per-environment
transport serialization (D11) is unrelated. `SQLCloseCursor` and
`SQLFreeStmt(SQL_CLOSE)` send the additive `free_cursor` when a cursor is open,
so the sidecar releases the slot on a close as well as on statement free,
disconnect, and `free_connect`; the two close paths' release scenarios
(`concurrency_limit_close_cursor_releases` and
`concurrency_limit_free_stmt_close_releases`) replay green.
`SQLAllocHandle(SQL_HANDLE_STMT)` returns `SQL_ERROR`/`08003` unless the
connection is open (D1).

**D20 — multiple result sets use an additive `more_results` request.**
Execute/`exec_direct` returns the first result set and the sidecar keeps the
rest keyed by `(connection_id, statement_id)`. `SQLMoreResults` sends
`MoreResultsRequest { connection_id, statement_id, max_rows }` (request body
field 41) and receives the next result set's `Result` and first bounded `Page`,
a row-count-only `affected_rows`/`affected_rows_unavailable` reply with no
result or page, or `OperationStatus NO_DATA`. The host discards the current set
when it advances, and `free_cursor`/`free_stmt` discard the remainder. The entry
is additive with no protocol version bump and no hello capability, following the
D17 `free_cursor` precedent; pulling each set instead of returning a list in the
execute reply keeps pages bounded and the message-size rule uniform (D14).

**D21 — CI passes one pre-built command-line string to the harness.** The
sample conformance `--sidecar` value is itself a command line: the harness
re-splits it with `CommandLineToArgvW` before spawning, so a workspace path
containing spaces must stay quoted through that second parse too.
`scripts/sample-conformance.ps1` builds the value once
(`New-SidecarCommandLine`) and launches the harness through `ProcessStartInfo`
with a CRT-escaped argument string instead of PowerShell's native `&`
marshalling, so the result does not depend on the caller's
`$PSNativeCommandArgumentPassing` mode (Legacy, Standard, or Windows, including
Windows PowerShell 5.1). Its `-SelfTest` stages the mock under a path with
spaces and probes every mode the host supports, and `scripts/test.ps1` runs it
in the D3 gate. The construction and launch helpers live in
`scripts/harness-invocation.ps1`; the local sample tiers in `scripts/test.ps1`
share them (`Invoke-SampleHarness` for the sequential tiers and `Invoke-Process`
for the `Start-Job` matrix), so those launches are safe on a workspace path with
spaces too. Do not reintroduce a pre-quoted `Start-Process -ArgumentList`
argument, an unquoted path, or a native `&` launch of a pre-quoted `--sidecar`
value.

## Definition of done per entrypoint

1. Export in `sdk/src/odbc/ffi/` under `guard_with_handle`, with handle
   validation, `SAFETY` comments, and diagnostics.
2. Proto messages, `Request`/`Response` oneof entries, and Rust dispatch.
3. Mock sidecar handler plus failure modes.
4. Rust sample dispatcher in the function PR; the runner queues per-sample
   follow-up tasks `sample-csharp-<fn>` and `sample-java-<fn>` that depend on
   the function task (all three implement protocol v1).
5. One line in `sdk/abi-tests/exported-symbols.txt` and the ABI behavior tests;
   `scripts/test.ps1` reads the same list.
6. Conformance tests for success and error paths.
7. Docs: README capability list, `DEVELOPMENT.md`, and the CLAUDE.md
   follow-up list where relevant.
8. fmt, clippy, and `.\scripts\test.ps1` green.
9. Expectations come from the reference; where it is silent or explicitly
   driver-defined, function-level codes and diagnostics come from
   `function-baselines.json` and result rows from
   `test-data/expected/query-baselines.json`. Never hand-write either; extend
   the capture catalog instead. A capture that contradicts the reference is a
   documented deviation, not the expectation.
10. Cross-process entrypoints record their timeout and cancellation status:
    until #1 lands the per-request deadline and cancellation (ADR 0002), the
    spec and `docs/deferred/open.md` note the pending timeout test (and cancel test
    for long-running operations) instead of adding it.
11. Before implementation, the tester extends the domain scenario catalog,
    captures SQL Server responses, and writes the test spec; the coder adds the
    replay test and implementation.
12. Placement follows ADR 0003: behavior lives on the owning handle/domain
    object, `ffi/` stays a thin adapter, and no module-per-entrypoint or
    object-per-function is introduced. The samples keep their documented
    layout and tests follow D16.

## Phases

| Phase | Scope | Depends on | Main risk |
|---|---|---|---|
| 0a | Baseline capture: `tools/sqlserver-baseline` (load/queries/functions/all), checked-in CSVs and JSON, Rust schema/matcher validation | — | scenario catalog completeness |
| 0 | Statement spine: statement identity in the envelope, the `SQLAllocHandle(STMT)` connected-connection gate, `SQLFreeStmt`, `SQLPrepare`, `SQLExecDirect`, `SQLExecute` happy path | 0a | protocol shape |
| 1 | Result metadata: `SQLNumResultCols`, `SQLDescribeCol`, `SQLRowCount`, `SQLColAttribute` | 0 | descriptor semantics |
| 2 | Fetch path: `SQLFetch`, `SQLGetData`, `SQLBindCol`, `SQLCloseCursor`, `SQLMoreResults`, `SQLFreeStmt` close/reset | 0, 1 | buffer/indicator handling |
| 3 | Parameters: `SQLBindParameter`, `SQLDescribeParam`, `SQLNumParams`, `SQLParamData`, `SQLPutData` | 2 | type conversions |
| 4 | Catalog/info: `SQLTables`, `SQLColumns`, `SQLPrimaryKeys`, `SQLGetInfo`, `SQLGetFunctions`, `SQLGetTypeInfo` | 0, 2 | repetitive, good Workflow candidate |
| 5 | Attributes and wide entrypoints: connect/stmt attrs, `SQL...W` | 1–4 | `SQLWCHAR` encoding |

The existing phases are delivery boundaries, not a slice-then-widen split. The
D19 slice is a subset of Phases 0 and 2 (connect, `SQLExecDirect`, `SQLFetch`,
`SQLGetData`, `SQLFreeHandle(SQL_HANDLE_STMT)`, and the minimum lifecycle and
diagnostics), while widening steps also live inside those phases —
`SQLPrepare`/`SQLExecute` in Phase 0, result metadata in Phase 1, and
`SQLBindCol` in Phase 2 (with `SQLCloseCursor` now landed). Phases 3–5 remain
the larger horizontal additions.

Phase 4 is the one place a deterministic `Workflow` pipeline (implement →
review per function) is likely cheaper than sequential driver work, because the
functions share an identical shape.

Phase 9 is the scrollable-cursor design (ADR 0010): forward-only stays the
default; static/insensitive scrollable cursors, `SQLExtendedFetch`,
static-cursor bookmarks (decision 12), and positioned
`SQL_POSITION`/`SQL_REFRESH`/`SQL_UPDATE`/`SQL_DELETE` through `SQLSetPos`
(decision 13) are implemented. Phase 10 (ADR 0040) adds `SQLBulkOperations`,
the multirow `SQLSetPos` row-operation array, and the `SQLSetPos(SQL_ADD)`
alias; column data-at-execution is implemented and optimistic concurrency
stays deferred.

### Explicitly out of scope / future

These are not phases and have no implementation or capture today:

- **Bulk optimistic concurrency** — version/value comparison for
  `SQL_CONCUR_VALUES`/`SQL_CONCUR_ROWVER`. Column data-at-execution for
  `SQLBulkOperations`/`SQLSetPos` landed in the `data-at-execution-phase-gaps`
  follow-up (`DEF-2026-12-22-bulk-data-at-execution-need-data` resolved);
  `SQLBulkOperations` and the multirow `SQLSetPos` row-operation array landed
  in Phase 10 (ADR 0040); positioned updates landed in Phase 9 (ADR 0010
  decision 13).
- **Setup dialog and connect prompting** — designed in ADR 0005 and
  `docs/setup-dialog-plan.md`, and implemented in phases 1–4: the setup
  engine, `ConfigDSN`/`ConfigDSNW` (headless and generic dialog), all four
  `SQLDriverConnect` completion modes, the dialog Test button, and the opt-in
  `scripts/test-dm.ps1` smoke. Database/schema enumeration is accepted in
  ADR 0019, frozen in `docs/test-specs/phase-6/schema-enumeration.md`, and
  implemented in five slices (proto/mock, host service, dialog seam, provider
  exchange, and sample adoption with the cross-implementation probe);
  `ConfigDriver` is declined for the setup DLL by ADR 0020 decision 1, and the
  no-export contract, its export-table guard, and the conditional contract are
  frozen in `docs/test-specs/phase-6/config-driver.md` (owner sign-off on the
  ADR remains pending; `docs/deferred/open.md`). File DSNs and `SAVEFILE` are decided
  by ADR 0014: the Driver Manager and `odbccp32` own the `.dsn`, the host reads
  and writes no file, and `SAVEFILE` omits secret keywords from
  `OutConnectionString`. Save-password is out of scope per ADR 0013.

### Driver Manager end-to-end testing (required)

Real applications reach the driver through a Driver Manager, so the direct-ABI
tiers are necessary but not sufficient. Today the ABI tests, the linked SDK
harness, the DLL-mode harness, and the sidecar replays all bypass
`odbc32.dll`; they prove the driver/host/sidecar path but not that a DM can
load, register, connect, and drive it.

Add a hybrid, required DM tier:

- Keep `scripts/test.ps1` hermetic and DM-free as the default local gate.
- Add an opt-in `scripts/test-dm.ps1` (or a `--dm` mode on the harness) that
  uses a registered driver/DSN and runs a representative flow through the DM:
  environment/connection lifecycle, `SQLExecDirect` → metadata → mixed
  `SQLBindCol` → `SQLFetch` → `SQLGetData`, NULL/truncation, diagnostics, and
  disconnect. Register/unregister the driver only when explicitly asked, or use
  a pre-provisioned runner; skip with a clear message otherwise.
- Make it a required CI job on a provisioned Windows runner (the local D3 gate
  stays hermetic), and keep the trace demo as a diagnostic tool.
- Expect it to expose DM-only behavior: `SQLGetInfo`/`SQLGetFunctions`, the
  DM's ANSI↔Unicode thunking and the wide `SQL...W` entrypoints, 2.x mapping,
  DM-screened SQLSTATEs, and the output connection string. Record and resolve
  those gaps in Phases 4–5 rather than hiding them.
- Extend the same tier to unixODBC when Linux support lands (#4): registration
  via `odbcinst.ini`, the 32-bit `SQLWCHAR` difference, and DM-specific
  behavior must be covered there as well.

Prerequisites: the Phase 4 catalog/info functions (`SQLGetInfo`,
`SQLGetFunctions`, `SQLGetTypeInfo`, `SQLTables`, `SQLColumns`, and
`SQLPrimaryKeys`) have
landed, and the ANSI statement/connection attributes have landed; the wide
entrypoints and array binding have since landed as well. The DM tier runs in the
`abi-test` job, and the `E2E tests` job replays the Power BI fixture over the DM.

**Resolved (2026-12-08): the DM 3.x classification path.** The Windows DM probes
`SQLGetInfo(SQL_DRIVER_ODBC_VER)` on the allocated-but-unconnected DBC. The host
answers its host-owned info values there so the DM classifies flex-odbc as ODBC
3.x; this is the one DM-required deviation from the reference's open-connection
rule (PR #194), while forwarded info and the host-owned values after a later
disconnect still require an open connection (`08003`). The 3.x statement path is
pinned by the opt-in DM run: it asserts the classification, checks that
`SQL_C_TYPE_TIMESTAMP` (93) reaches the driver unchanged, and executes the ANSI
and wide `SQLExecDirect` cases through `odbc32.dll`
(`docs/test-specs/phase-6/dm-3x-classification.md`, PR #258). The former
pre-driver `SQLExecDirect` fault no longer reproduces; no single missing
entrypoint can be named retroactively because no native stack was captured.
Details: `docs/deferred/open.md`.

The first real-application evidence is Power BI Desktop's Import trace,
documented in `docs/test-specs/phase-4/power-bi-import-trace.md` and replayed by
`tools/client-simulator` (`replay --dm --dsn <name> --sample-sql`), which the
required `E2E tests` job runs over the Driver Manager. It records the
Unicode-first call sequence, the pre-connect `SQLGetInfo` probe, the remaining
attribute/catalog gap (with `SQLGetFunctions` now landed), and the missing
catalog functions; it is the diagnostic starting point for this tier. The
second is the DirectQuery trace
(`docs/test-specs/phase-4/power-bi-directquery-trace.md`): nine parameterized
aggregate statements with SLONG/DOUBLE/TIMESTAMP binds, a left outer join with
grouping, and fetch/get-data over the modeled result sets, replayed direct
against the mock.

Tracked separately, not in this plan: read timeouts and out-of-band cancellation
(#1; ADR 0002, landed over gRPC), ODBCINST.INI configuration (#3),
Linux/unixODBC (#4), ODBC asynchronous
execution (`SQL_ATTR_ASYNC_ENABLE`, `SQL_STILL_EXECUTING`, `SQLCompleteAsync`),
and the remaining gRPC work (remote audit shipping and per-certificate caller
identity; ADR 0007, ADR 0008; see `docs/deferred/open.md`). Idle channel
reuse/shutdown (#22) landed per ADR 0007 §5, and the sample servers load the
intermediate certificate chain from the configured PEM (2026-12-11, task
`7-grpc-server-chain-loading`).
The setup dialog and connect prompting are implemented per ADR 0005 and
`docs/setup-dialog-plan.md`.

| Follow-up | Tracking |
|---|---|
| Read timeouts and `SQLCancel`/`SQLCancelHandle` | #1, ADR 0002 (landed over gRPC; sidecar interruption deferred) |
| Idle channel reuse and shutdown | #22 (landed; ADR 0007 §5) |
| Unix reaping | #4 |
| ODBC async execution | Phase 5 statement-level polling landed host-locally; ADR 0002 §8 amended 2026-12-24 (grill notes `docs/adr/0002-ipc-concurrency-cancellation-grill-notes.md`) |
| gRPC transport and server SDKs | ADR 0007, ADR 0008; gRPC-only transport, the Rust SDK, the full C#/Java conformance matrix, the server-side authorization decision point, and explicit intermediate-chain loading landed (Phase 7); remote audit shipping remains operator-owned |
| Pull/unary fetch | Phase 2; ADR 0002 |
| Driver Manager end-to-end conformance (Windows DM now, unixODBC in #4) | "Driver Manager end-to-end testing"; CI provisioning; Phases 4–5 |
| Setup dialog and `SQLDriverConnect` prompting | ADR 0005; `docs/setup-dialog-plan.md` |
| Database/schema enumeration (optional setup aid) | ADR 0019 (accepted 2026-12-15); frozen contract in `docs/test-specs/phase-6/schema-enumeration.md` and sample split in `docs/test-specs/phase-6/schema-enumeration-samples.md`; implemented in five slices (proto/mock, host service, dialog seam, provider exchange, sample adoption and cross-implementation probe) |
| `ConfigDriver` install/uninstall (setup DLL) | ADR 0020 (proposed; decision 1 declines the setup-DLL export); no-export contract and export-table guard frozen in `docs/test-specs/phase-6/config-driver.md`; owner sign-off on ADR 0020 §1 pending; the conditional contract is deferred in `docs/deferred/open.md` |
| File DSNs and `SAVEFILE` | ADR 0014 (Driver Manager / `odbccp32` owned; no host file surface). `SAVEFILE` secret omission landed in Phase 8 (`docs/test-specs/phase-8/auth-wire.md`); the host still writes no file |
| Save-password and persisted secrets | Out of scope per ADR 0013; a future store needs a named consumer |
| DM 3.x classification path (pre-connect `SQLGetInfo` probe; 3.x `SQLExecDirect` fault) | resolved (2026-12-08, PR #258); the pre-connect host-owned answer is the DM-required deviation (PR #194); `docs/test-specs/phase-6/dm-3x-classification.md` |

## Phase 0 specification

### Protocol additions

One response shape: extend `OperationResponse` with an optional `Result` and
`Page` so execute and fetch replies reuse the ordered-dispatch contract (one
data request outstanding, response matched by `request_id`); the only control
exception is the out-of-band `CancelRequest` call defined in ADR 0002.

```proto
message PrepareRequest   { uint64 connection_id = 1; uint64 statement_id = 2; string query = 3; }
message ExecuteRequest   { uint64 connection_id = 1; uint64 statement_id = 2; uint32 max_rows = 3; }
message ExecDirectRequest{ uint64 connection_id = 1; uint64 statement_id = 2; string query = 3; uint32 max_rows = 4; }
message FetchRequest     { uint64 connection_id = 1; uint64 statement_id = 2; uint32 max_rows = 3; }
message FreeStmtRequest  { uint64 connection_id = 1; uint64 statement_id = 2; }

message Column {
  string name = 1;
  sint32 type_code = 2;      // ODBC SQL_TYPE_*
  uint64 column_size = 3;
  sint32 decimal_digits = 4;
  bool nullable = 5;
}

message Result {
  repeated Column columns = 1; // Phase 1 metadata rides here
}

message Cell {
  bool null = 1;             // SQL_NULL_DATA marker
  reserved 2, 3;             // 2 was indicator; 3 was raw text bytes
  Value value = 4;           // typed value (see proto/row.proto)
}

message Row {
  repeated Cell cells = 1;
}

message Page {
  repeated Row rows = 1;
  bool has_more = 2;
}

message OperationResponse {
  bool success = 1;
  string sql_state = 2;
  string error_message = 3;
  uint64 connection_id = 4;
  reserved 5;                // was row_set before Result/Page were split
  Result result = 6;
  Page page = 7;
}
```

The result shape is settled in the same PR, not deferred to Phase 1–2: the
current `Row` (`repeated bytes columns`) cannot represent a NULL cell, a
column type, or an indicator at all, so `SQLDescribeCol`/`SQLGetData` would
force a second wire change. `Result`/`Page`/`Row`/`Cell` replace the combined
`RowSet` in `result.proto`/`page.proto`/`row.proto`, and the pinned-bytes test
(`crates/flex-odbc-proto/tests/wire.rs`) is updated with them.

Envelope entries are `prepare = 18`, `execute = 19`, `exec_direct = 20`,
`fetch = 21`, and `free_stmt = 22`. `fetch` is defined in Phase 0 so the wire
contract changes once, but no Phase 0 entrypoint sends it; sidecars answer it
with the captured `HY010` semantics until Phase 2.

The existing `ExecuteRequest`/`FetchRequest`/`ExecuteResponse`/`FetchResponse`
messages outside the envelope are replaced by the entries above; the three
samples and the mock are updated in the same PR.

### Host behavior

- `SQLAllocHandle(STMT)` is a host-local token, but it returns
  `SQL_ERROR`/`08003` unless the connection is connected (captured; D1). No
  literal `SQLAllocStmt` export is added: the Driver Manager maps
  `SQLAllocStmt` to `SQLAllocHandle` for ODBC 3 drivers. `SQLFreeStmt` is
  exported, because the Driver Manager passes CLOSE, UNBIND, and
  RESET_PARAMS through to it (it maps only SQL_DROP to
  `SQLFreeHandle(STMT)`, so DROP must be handled in both paths).
- `SQLPrepare(stmt, sql, len)` sends `prepare`; an empty or invalid statement
  may still succeed at prepare and fail at execute (captured).
- `SQLExecDirect(stmt, sql, len)` sends `exec_direct` in one round-trip; a later
  `SQLExecute` is `HY010` (captured).
- `SQLExecute(stmt)` requires a successful prepare; a second execute with an
  open cursor is `24000`; execute before prepare is `HY010` (captured).
- `SQLExecute` buffers the initial `Result` and `Page` for Phase 2 fetch and
  keeps the prepared state; both close paths restore the prepared IRD so the
  statement is re-executable. A prepared non-query has no cursor, executes
  again, and reports a row count of 0 (the direct non-query is -1).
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

- **Ownership.** The **architect** (the main session as scheduler, or the
  fresh `task-architect` process for one queued task) settles the protocol
  shape and spine changes, sequences work, and commits. The runner opens the
  PR and merges after the architect's `reviewed` checkpoint. Within an
  approved plan: the **coder** implements `sdk/`, `proto/`, the mock, the
  samples, and the export lists; the **tester** owns
  `tools/sqlserver-baseline/` — the `Scenarios/` domain files, and (with the
  architect's approval in the plan) the P/Invoke wrappers and context helpers
  in `Odbc32.cs`/`ScenarioContext.cs` that new scenarios need — plus
  `REQUIRED_SCENARIOS` and `docs/test-specs/`; the **reviewer** edits nothing.
  A shared file changes once per PR (D2) inside the plan that needs it; the
  architect reviews that change. The coder lands the host, mock, and tests in
  the function PR; the Rust sample stays in the function PR. The runner queues
  per-sample follow-up tasks `sample-csharp-<fn>` and `sample-java-<fn>` that
  depend on the function task.
- Per function or phase, in order:
  1. **Tester** fetches the ODBC reference once, writes a verbatim Reference
     digest into the spec, adds scenarios, captures SQL Server responses,
     updates `REQUIRED_SCENARIOS`, and writes the rest of the spec. Handoff
     is the skill report (40 lines or fewer).
  2. **Coder** implements against the digest and the captured expectations and
     adds the replay test and `DriverApi` surface. Fetch the reference only
     when the digest and the captures leave a question open, and say so.
     Handoff: files changed, commands and pass/fail, `deferred` items
     (40 lines or fewer).
  3. **Reviewer** fetches the reference independently, verifies code, tests,
     spec/capture agreement, and wire neutrality, and runs the D3 gate once —
     except when the coder's green gate already covers the same tree and the
     review changes nothing; a review fix re-runs the full gate (D3).
     Read/test-only. Findings are severity, `file:line`, and a one-line fix.
     A security-relevant slice also gets the five-point checklist in
     `docs/security-review.md`.
- **Sequencing and consultation.** The tester and coder are sequential for the
  same function: the fixture is the coder's contract and precedes
  implementation (D2). Parallel work is limited to independent functions on
  disjoint worktrees with disjoint shared files, and read-only
  reviewer fan-out; same-tree builds, the harness's process-global environment
  variables, and the SQL Server capture/test share make parallel runs flaky
  (D5). Keep the tester resumable as a consultant: the coder routes questions
  through the architect, who resumes the tester and relays the answer. The
  tester does not edit implementation; the coder does not hand-edit the spec or
  baseline to make code pass. Once implementation starts the fixture is frozen
  unless a genuine capture/spec defect surfaces; the coder raises it through
  the architect, the tester revises the spec/test code and re-captures, and a
  new fixture commit is made before implementation continues. Iteration is
  bounded: at most 3 rounds of coder-tester spec/test revision and 3 rounds of
  coder-reviewer finding resolution; then the architect decides, and
  checkpoints `architect-blocked` if human input is needed.
- **Delivery overlap and the review gate.** The runner watches the record and
  submits the PR as soon as the architect checkpoints `implemented`: it pushes
  the branch, opens or finds the PR, records `pr-submitted`, and leaves the
  stage alone. CI therefore runs during review, while merge remains gated on
  `reviewed` plus green checks. The reviewer does not repeat a full D3 gate
  when the coder's green gate covers the same tree and review changes nothing;
  any review fix commit gets a fresh full gate before `reviewed`. Same-tree
  parallelism stays rejected for tester/coder and gate/reviewer (D5).

### Agent briefs (spawn prompts)

The architect spawns each agent with a brief like the ones below. Fill in the
`<placeholders>`; do not paraphrase away the constraints. Agents never
commit — the architect makes the fixture and implementation commits (D2) from
the handoff reports.

**Tester** (before implementation):

```text
Target: <function> (Phase <n>).
Read the section for the target phase in docs/roadmap.md. Do not read that file whole.
Read .claude/agents/task-tester.md and follow
.claude/skills/odbc-test-author/SKILL.md exactly.
Reference: <ODBC reference URL(s) for the function>. Fetch the page once and
write the spec's verbatim Reference digest (Returns, SQLSTATE, argument rules).
Plan constraints: <the decisions that govern this function, e.g. D1/D8/D10>.
Add scenarios to tools/sqlserver-baseline/Scenarios/<Domain>Scenarios.cs
(append; Catalog order is fixed), capture with the baseline tool, update
REQUIRED_SCENARIOS, classify every scenario per the skill's replay policy,
and write docs/test-specs/<phase>/<function>.md. One line per scenario.
Do not implement driver behavior. Do not commit. Stay available after the
handoff for questions routed through the architect.
Report the skill's handoff in 40 lines or fewer: files changed; commands and
pass/fail; scenario names; spec path; per-scenario classification (golden
list, PENDING_REPLAY entry, or auto-pending call); deferred/conflict items.
No plan recap, logs, or diffs.
```

**Coder** (after the tester's report):

```text
Target: <function> (Phase <n>).
Read the section for the target phase in docs/roadmap.md. Do not read that file whole.
Read .claude/agents/task-coder.md and the spec at
docs/test-specs/<phase>/<function>.md, including its Reference digest.
Extract only this function's scenarios from
test-data/expected/function-baselines.json (do not read the file whole).
Fetch the ODBC reference page only if the digest and the captures leave a
question open, and say so: <ODBC reference URL(s) for the function>.
Plan constraints: <same decisions, plus any spine files allowed in this
commit per D2>.
Implement per the spec: ffi/ under guard_with_handle, proto messages and
dispatch, mock handler with failure modes, the three sample dispatchers,
export lists, the DriverApi surface, and the replay runner mapping. Move the
function's scenarios out of PENDING_REPLAY in the same change and update the
golden lists; the staleness test names anything left behind.
If a captured step or the spec is ambiguous or looks wrong, stop and report
the question instead of guessing; the architect will consult the tester and
relay the answer. Do not edit the spec or baseline, and never change an
expectation to make the implementation pass.
Publish coder sub-stage progress through queue-control's locked checkpoint as
each sub-stage completes. Pass `-QueuePath '<queue path>'` when running in a
lane worktree:
`.\scripts\queue-control.ps1 -Checkpoint <task-id> -Event <slug> -Detail '<one-line text>' -QueuePath '<queue path>'`.
Slugs in order:
`sdk-implemented`, `mock-implemented`, `sample-rust`, `gate-start`,
`gate-done`; each marks completion, so the interval from the previous event is
that sub-stage's duration. The coder lands the host, mock, tests, and the Rust
sample in the function PR; the runner queues `sample-csharp-<fn>` and
`sample-java-<fn>` follow-up tasks that depend on the function task, so the
coder does not emit `sample-csharp` or `sample-java` in the function PR.
Host-local functions skip the sample event; wide forms normally skip
`mock-implemented` and the sample event. Write `gate-start` right before the D3
gate and `gate-done` when it is green. Missing events are valid. Publish
progress only through `-Checkpoint`; never print progress to stdout.
While iterating, run only the affected tests quietly. Run the D3 gate once
right before handoff (`.\scripts\gate.ps1`; fmt, clippy, and
`.\scripts\test.ps1`, skipped when the diff is documentation-only) with
PowerShell. Do not commit. Report in 40 lines or fewer: files changed; commands
and pass/fail; deferred items as {title, body, rationale}. No logs or diffs.
```

**Reviewer** (after the coder's report):

```text
Review the diff for <function> (Phase <n>): <commit range>.
Read the section for the target phase in docs/roadmap.md. Do not read that file whole.
Read .claude/agents/task-reviewer.md and fetch the ODBC reference page(s)
yourself: <ODBC reference URL(s) for the function>.
Verify: the fixture commit precedes the implementation commit; no baseline
was hand-edited; replay assertions come from captured Step data and
step_matches; PENDING_REPLAY is consistent (every entry still fails); wire
neutrality if proto files moved; and the ODBC reference for disputed
behavior.
When the diff touches the FFI boundary, authentication, TLS, token handling,
diagnostics, configuration or registry parsing, samples, or dependencies,
read docs/security-review.md and apply its five-point reviewer checklist: no
secrets in logs, SQLSTATE text, or error strings; zeroize on token paths; TLS
verification never disabled; validate lengths before allocating or reading;
registry and configuration values untrusted. Report a security finding as its
own line, `security: <severity> <file:line> — <one-line fix>`, and treat it as
blocking until the architect fixes it or records an explicit deferral in
docs/deferred/open.md. Dependency additions also run `cargo deny check` via
`.\scripts\gate.ps1 -Security` against `deny.toml`.
Run the D3 gate once with PowerShell (`.\scripts\gate.ps1`; not once per
finding) and the replay CLI
(--library --replay --sidecar "<mock>"); expected: <passed> passed,
<pending> pending, 0 failed. Skip the full gate only when the architect says
the coder's green gate covers this exact tree and you change nothing; after
any fix you make, run the full gate yourself.
Report in 40 lines or fewer. Findings only: severity, file:line, one-line
fix (a security finding is prefixed `security:`). One line if every check
passes. Do not edit, commit, push, or merge.
```

The architect triages the reviewer's findings, applies or defers fixes
(`docs/deferred/open.md`), and updates the ledger with the phase completion.
- Test-first without a red `main`: commit the scenario, captured JSON,
  `REQUIRED_SCENARIOS`, and test spec first; that commit is green because it adds
  no replay assertion. Then commit the implementation and replay test. A PR may
  contain both commits, but the fixture commit must precede the implementation
  commit. Do not merge red tests or commit an `#[ignore]` placeholder; when
  replay depends on a later phase, record the pending assertion in the spec.
- **Replay policy.** Replay tests run scenarios with
  `replay == "flex" && portability == "portable"`. `portability == "dm"`
  captures are reference-only: the Driver Manager screens those calls before
  the driver sees them. The `origin` field is advisory only — its capture
  heuristic mislabels Driver-Manager diagnostics as `driver`. Any
  flex/portable scenario that cannot replay yet is pending with a reason:
  either an explicit entry in the harness's `PENDING_REPLAY` table (a known
  capture/host deviation) or an automatic pending on a call the runner cannot
  execute yet (the entrypoint has not landed). The coverage tests fail if a
  flex/portable scenario is neither replayed nor pending, and the conformance
  suite replays every explicit `PENDING_REPLAY` entry and requires it to
  still fail — a green entry is stale and must be removed in the same commit
  as the implementation or deviation fix that made it green.
- Every agent works in its own worktree on its own branch (D5); sequential
  agents on one task share that task's worktree, and the branch and worktree
  are deleted once the PR merges. Reviewers do not edit.
- Queue runs use one fresh process per task
  (`.\scripts\queue-runner.ps1`, state under `.local/queue/`). The queue
  checkpoints each stage, so a timeout or kill resumes at that stage; a
  `blocked` task is skipped rather than stopping the queue. The architect
  stops at `reviewed`; the runner delivers the push, PR, checks, and merge.
- The architect approves the change once the gate is green, the findings are
  resolved or explicitly deferred, and the branch is clean (`CLAUDE.md`).
  Direct pushes to `main` stay forbidden. Under the task queue, the fresh
  `task-architect` process records `stage: reviewed` and the runner performs
  the push, PR, checks, and merge.
- Update the ledger below on every phase completion, including deferred items.

The domain structure and agent workflow refactor is not a roadmap phase and does
not change the ledger.

## Ledger

| Phase | Status | Branch / PR | Deferred items |
|---|---|---|---|
| 0a | done | `main` | replay in 0; deviations in `docs/deferred/open.md` |
| 0 | done | `main` (`SQLPrepare` and `SQLExecute` landed; the statement spine is complete) | `docs/deferred/open.md` |
| 1 | done | `main` (object-model foundation, explicit descriptor handles, and all four metadata functions landed) | `docs/deferred/open.md` |
| 2 | done | `main` (`SQLFetch`, `SQLGetData`, `SQLBindCol`, `SQLCloseCursor`, `SQLMoreResults`, and `SQLFreeStmt` close/reset landed; wide entrypoints have since landed) | `docs/deferred/open.md` (zero-row intermediate searched DML `SQLRowCount` deviation) |
| 3 | done (bind, data-at-execution input parameters, marker counting, sidecar-backed describe, parameter execution against the mock, and marker parsing plus substitution in the samples; cross-implementation bound-value scenarios landed; the ODBC 3.8 streamed kinds bind and enforce the execute-time 07007/HYC00 boundary) | `main` | `docs/deferred/open.md` (bound-value execute capture landed, with the date/time-target SQLSRV32 deviation and the mock-modeling replay gaps; HY009 deviation, the deferred streaming slice, conversion subset) |
| 4 | done | `main` (all six catalog/info functions landed: `SQLGetInfo`, `SQLGetFunctions`, `SQLGetTypeInfo`, `SQLTables`, `SQLColumns`, and `SQLPrimaryKeys`; attributes and wide entrypoints have since landed) | `docs/deferred/open.md` |
| 5 | done | `main` (the ANSI `SQLSetStmtAttr`/`SQLGetStmtAttr`/`SQLSetConnectAttr`/`SQLGetConnectAttr` landed host-local; the wide `SQLDriverConnectW`, `SQLConnectW`, `SQLExecDirectW`, `SQLPrepareW`, `SQLGetDiagRecW`, `SQLDescribeColW`, `SQLColAttributeW`, `SQLGetDiagFieldW`, `SQLGetInfoW`, `SQLTablesW`, `SQLColumnsW`, `SQLGetTypeInfoW`, `SQLSetConnectAttrW`, `SQLGetConnectAttrW`, `SQLSetStmtAttrW`, `SQLGetStmtAttrW`, `SQLPrimaryKeysW`, `SQLForeignKeysW`, `SQLSpecialColumnsW`, `SQLSetCursorNameW`, `SQLGetCursorNameW`, `SQLNativeSqlW`, `SQLGetDescFieldW`, `SQLSetDescFieldW`, `SQLStatisticsW`, `SQLProceduresW`, `SQLGetDescRecW`, `SQLProcedureColumnsW`, `SQLTablePrivilegesW`, and `SQLColumnPrivilegesW` landed; the ANSI `SQLForeignKeys` catalog function landed; the ANSI `SQLSetCursorName`, `SQLGetCursorName`, and `SQLNativeSql` host-local functions landed, and the wide `SQLNativeSqlW` landed (both now gated on the sidecar normalization capability); the ANSI `SQLSetDescField` descriptor write landed host-local (sharing the `SQLGetDescField` model); the ANSI `SQLCopyDesc` descriptor copy landed host-local; the ANSI `SQLGetDescRec` descriptor record read landed host-local and the wide `SQLGetDescRecW` landed; the ANSI `SQLSetDescRec` descriptor record write landed host-local; the ANSI `SQLSetStmtAttr` explicit `SQL_ATTR_APP_ROW_DESC`/`SQL_ATTR_APP_PARAM_DESC` descriptor association landed host-local; the ANSI `SQLStatistics` catalog function landed; the ANSI `SQLSpecialColumns` catalog function landed; the ANSI `SQLProcedures` catalog function landed; the ANSI `SQLProcedureColumns` catalog function landed; the ANSI `SQLTablePrivileges` catalog function landed; the ANSI `SQLColumnPrivileges` catalog function landed; the ADR 0002 slice 2a cancellation protocol, capability negotiation, in-flight record, and `SQLCancel`/`SQLCancelHandle` exports landed, including sidecar interruption (slice 2b); the reference W-list is complete, and the descriptor record form `SQLSetDescRec` has no wide form because the reference defines only the ANSI function and `odbc32.dll` exports no `SQLSetDescRecW`; row-wise binding, bind offsets, and array binding landed (`SQL_ATTR_ROW_BIND_TYPE`/`SQL_ATTR_ROW_BIND_OFFSET_PTR` store the ARD `SQL_DESC_BIND_TYPE`/`SQL_DESC_BIND_OFFSET_PTR` headers, and `SQL_ATTR_ROW_ARRAY_SIZE`/`SQL_ATTR_ROW_STATUS_PTR`/`SQL_ATTR_ROWS_FETCHED_PTR` store the ARD array size and the IRD output pointers; `SQLFetch` writes a block rowset with per-row statuses and the row-wise offset, and `SQLGetData` is `HY109` while a block rowset is positioned); the ADR 0012 statement-attribute pass-through landed (the host keeps only the attributes its own machinery needs and forwards every other statement attribute by raw `SQL_ATTR_*` id/value; the mock and the Rust, C#, and Java samples share the same store and policy; the wide forms share the ANSI path); the ADR 0012 connection-attribute pass-through landed (the ANSI and wide `SQLSetConnectAttr`/`SQLGetConnectAttr` forward every connection attribute except the host-owned `SQL_ATTR_CONNECTION_DEAD` report, the pending-result `24000`, the post-connect `SQL_ATTR_PACKET_SIZE` `HY011`, and the `SQL_ATTR_LOGIN_TIMEOUT`/`SQL_ATTR_CONNECTION_TIMEOUT` deadline mirror, to a per-connection sidecar store; the mock and the three samples share the policy) | `docs/deferred/open.md` |
| 6 | in progress (ADR 0005; setup dialog and prompting done, DM tier landed with the 3.x classification pinned; ADR 0019 optional database/schema enumeration accepted and implemented; ADR 0020 declines the ConfigDriver setup-DLL export and freezes the no-export contract) | `main` (setup engine: schema/DSN, ODBC.INI registry, provider contract, mode matrix; setup DLL `ConfigDSN`/`ConfigDSNW` headless path; generic Win32 dialog with tabs, scrolling, masked secrets, provider precedence, overwrite/remove confirmations, and the reference-aligned ConfigDSN Add-name read-only rule; connect-time DSN resolution and `OutConnectionString` completion; handle-bearing `IM002`/`IM001` diagnostics for a bad driver entry, reported by the four connect entrypoints on a host-only DBC). `SQLDriverConnect` prompting, the dialog Test button, and the opt-in DM smoke are implemented | `docs/deferred/open.md` (explicit DRIVER with DSN, ConfigDriver (ADR 0020 declines the setup-DLL export; no-export contract and guard frozen in `docs/test-specs/phase-6/config-driver.md`; owner sign-off pending), DM observation of the config-failure record, remaining ConfigDSN Configure/blank-name rules) |
| 7 | in progress (ADR 0007, ADR 0008; gRPC is the only transport — the pipe, its configuration, the process supervisor, and the `grpc` feature are removed; session fate, TLS/token client authentication, the Rust, C#, and Java server SDKs, end-to-end gRPC conformance, the deployment guide, the server-side authorization decision point (ADR 0007 §4a), and the host idle close with transparent reopen (ADR 0007 §5) landed; the current-facing documentation pass landed (2026-12-09), and credential provisioning and rotation automation is operator-owned tooling outside this repository) | `main` | `docs/deferred/open.md` (remote audit shipping, per-certificate caller identity) |
| 8 | done (ADR 0009 implemented: the wire shape and static families (#226), the OAuth2 engine (#240), the interactive flow (#242), the connect integration and SQLSTATE mapping (#243), and the follow-ups — the device authorization grant, cancel-during-connect, reactive mid-session refresh, the DPAPI-protected persistent cache, the bare-value credential surface, sidecar-driven discovery, discovery TTL, the system-trust-only HTTP policy with `OAuth2Proxy`, ABI coverage, and the docs reconciliation (custom-scheme redirects were removed by `8-remove-oauth-custom-scheme` under the owner decision of 2026-12-17: desktop loopback is the only supported OAuth2 redirect); ADR 0011 is accepted 2026-12-11 and the Windows integrated family is implemented (`8-oauth-integrated-auth`: highest-precedence `Trusted_Connection`/`Integrated Security` inference, `IntegratedAuth { allow_ui }` wire, the dual capability gate, the completion-mode policy, mock outcome modes, three-sample routing, and ABI/SDK/sample tests); the certificate-family test contract is frozen in `docs/test-specs/phase-8/certificate-auth.md` (`8-certificate-auth-spec`), and the certificate family is implemented (`8-certificate-auth`: the five-key inference and grammar matrix, the store/file `CertificateAuth` wire, the `supports_certificate_auth` gate, the auth-config merge, mock outcome modes and report lines, three-sample routing, and ABI/SDK/sample tests); the JWT bearer grant, token exchange, DPoP/token binding, and OAuth2 over mutual TLS are explicitly not supported and won't be done (owner decision 2026-12-24)) | `main` (ADR 0009 #218; test specs #220) | `docs/deferred/open.md` (proactive refresh near expiry, certificate data-source follow-ups (a connect-time picker/enumeration, subject/issuer selection, a custom data-source CA or revocation policy, combined certificate plus user/password, rotation without a new connection, passphrase sources other than the literal key, a host→sidecar transport store, real certificate loading in a sample, and the setup-schema `secret` mark), encrypted secrets/Credential Manager (ADR 0013 keeps them out of v1), proxy authentication and an `https://` proxy, sidecar-owned remote audit shipping (authorization policy landed for gRPC per ADR 0007 §4a)) |
| 9 | done (ADR 0010: the cursor wire, cursor attributes and `SQLGetInfo` values, `SQLFetchScroll`, `SQLExtendedFetch`, `SQL_DIAG_CURSOR_ROW_COUNT` with the CRC availability bits, and decision 12 static-cursor bookmarks — the bookmark hello bit, `Row.bookmark`, bookmark-positioned fetch, host-owned `SQL_ATTR_USE_BOOKMARKS`/`SQL_ATTR_FETCH_BOOKMARK_PTR`, `SQLBindCol(0)`/`SQLGetData(0)`, `SQL_FETCH_BOOKMARK` in both fetch entrypoints, the `SQLGetInfo` bookmark bits, mock/sample support, and decision 14's bookmark descriptor record (column 0 in the IRD and record 0 in an implicit or explicit application descriptor) — landed) | `main` | none |
| 10 | done (ADR 0040: `SQLBulkOperations`, the multirow `SQLSetPos` row-operation array, and the `SQLSetPos(SQL_ADD)` alias landed; column data-at-execution for `SQLBulkOperations`/`SQLSetPos` landed; wire evolution (page byte budget, multi-record diagnostics, schema guard), read-path cost, type-binding conformance, call lifetime, transport runtime, server resource bounds, secrets/auth hardening, FFI/ABI safety, SQL rewrite safety, column detail metadata, the phase-10 Part 6 diagnostics, and the real-TLS 30x no-resend tier landed (`winhttp_does_not_follow_a_307`, GH `TLS 307 tests` step in the `Unit tests` job); optimistic concurrency stays deferred) | `main` | `docs/deferred/open.md` (longvarchar 200 KB capture spelling, secrets/auth accepted limitations; optimistic concurrency deferred) |
| 11 | done (ADR 0022 SQL normalization seam and ANSI/ODBC profile, ADR 0023 typed server SDK router, and ADR 0024 sidecar client seam landed; workspace lint guardrails, CI/gate parity, large-file splits, rulebook consolidation, module boundaries, repo hygiene checks, queue-runner hardening and split, handle encapsulation, crate surface, domain types, catalog-call template, SQLSTATE/diagnostic and ODBC error models, statement state, FFI hot path and statement split, mechanical sweeps, gitattributes normalization, server operation enum, and the second-family reviewer landed) | `main` | none |
| 12 | in progress (ADR 0025; WiX v5 MSI project, Rust validation custom action, build/test scripts, CI installer jobs, and docs landed) | `feat/windows-installer` | none |

The Phase 3 entry keeps its parameter functions in one branch and PR. That is a
delivery-boundary exception to D18: `SQLBindParameter`, `SQLNumParams`,
`SQLDescribeParam`, `SQLParamData`, and `SQLPutData` are one parameter surface,
share the spec, and cannot be implemented or reviewed independently.
