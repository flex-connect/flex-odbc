# Deferred work

Items discovered while implementing a phase that are intentionally not fixed in
that phase. The driver agent records them here; they become GitHub issues in a
batch the user approves (roadmap D4).

## How to record an item

Any role (tester, coder, reviewer, architect) may add an item; the architect
curates this file and is the only one who files GitHub issues, in a batch the
user approves. Use this format — a single `###` heading per item, newest first:

```markdown
### <YYYY-MM-DD> — <short title> — <open|resolved>
- Found by: <role>, while <phase / scenario / function>
- Observed: <capture or host behavior, with file/scenario references>
- Expected: <ODBC reference section, or the decision that governs it>
- Needed: <what must be decided or done, and by when / by whom>
```

Spec-vs-capture conflicts are recorded the same way and escalated to the user
before any behavior or capture changes. Never change a capture or driver
behavior to resolve an item silently.

## SQLExecDirect (Phase 0)

### 2026-12-01 — OperationResponse cannot represent SQL_NO_DATA or success-with-info — open
- Found by: coder, while implementing `SQLExecDirect` (Phase 0)
- Observed: `OperationResponse` carries `success`, one SQLSTATE, and optional
  `Result`/`Page` payloads. A zero-row searched DML (reference `SQL_NO_DATA`) or
  a successful call with an informational SQLSTATE (`SQL_SUCCESS_WITH_INFO`,
  for example `01S02`) has no wire representation; `handle_operation` maps every
  `success = false` reply to `SQL_ERROR`.
- Expected: the [SQLExecDirect reference](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlexecdirect-function?view=sql-server-ver17)
  lists `SQL_SUCCESS_WITH_INFO` and `SQL_NO_DATA` among its return values; the
  capture catalog has no such scenario yet.
- Needed: extend the response shape (a status enum or an explicit return code)
  before `SQLExecute`, `SQLRowCount`, or searched-DML scenarios replay; settle
  the mapping with the architect.

### 2026-12-01 — C# OdbcBackend consumes a lookahead row to set has_more — open
- Found by: reviewer, while reviewing `SQLExecDirect` (Phase 0)
- Observed: the C# sample's `OdbcBackend.ExecDirect` batch path calls
  `OdbcDataReader.Read()` once past the batch to set `HasMore`; that row is
  consumed and cannot be delivered until Phase 2 cursor state exists. The host
  now always requests `PAGE_SIZE` (100), so this is the default path for result
  sets larger than one page, and `OdbcBackend.Fetch` returns an empty page.
- Expected: `Page.has_more` reports that more rows exist without losing one;
  Phase 2 adds sidecar cursor state keyed by `(connection_id, statement_id)`
  that keeps the lookahead row.
- Needed: add cursor state (or a buffered lookahead row) in the C# sample
  before the SQLGetData/query-conformance work; the Rust/Java demo backends
  return their whole demo page and are not affected.

### 2026-12-01 — C# OdbcBackend ExecDirect uses placeholder column metadata — open
- Found by: reviewer, while reviewing `SQLExecDirect` (Phase 0)
- Observed: the C# sample's `OdbcBackend.ExecDirect` fills `Column` with
  zero type/size/decimal digits and `nullable = true`, and encodes every value
  as UTF-8 text. Nothing in Phase 0 consumes the metadata or cells.
- Expected: Phase 1 `SQLDescribeCol`/`SQLColAttribute` and Phase 2
  `SQLGetData` need real descriptors and typed values.
- Needed: map the reader schema/type information into the protocol in
  Phase 1-2; until then the sample is illustrative only.

## SQLGetData (Phase 2)

### 2026-12-01 — SQL Server reports source-byte indicators for NVARCHAR-to-SQL_C_CHAR partial reads — open
- Found by: tester, while capturing `SQLGetData` (Phase 2)
- Observed: in `get_data_truncation`, `select name` (NVARCHAR(64)) is read with
  `SQL_C_CHAR`. `BufferLength` 3 returns `SQL_SUCCESS_WITH_INFO`/`01004` with
  indicator 9 and text `"A"`; the follow-up `BufferLength` 64 call returns
  `SQL_SUCCESS` with indicator 4 and text `"lice"`. In
  `get_data_buffer_length_zero`, `BufferLength` 0 on the same column returns
  `SQL_SUCCESS_WITH_INFO`/`01004` with indicator 10 and empty text. For
  `"Alice"` the reference says the indicator is "the length of the data after
  conversion and before truncation due to BufferLength" (5 as ANSI text), while
  the capture reports 9/10 (and 4 on the final call).
- Expected: [SQLGetData reference](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetdata-function?view=sql-server-ver17),
  "Retrieving Data with SQLGetData" step 7.
- Needed: decide whether flex-odbc reproduces the SQL Server indicator values or
  follows the reference. The fixture's `match` lists deliberately exclude
  `result` for the truncation and zero-buffer steps, so replay does not pin the
  indicator; decide before the host's SQLGetData indicator semantics are fixed.

## Function baselines (Phase 0a)

- **Replay the captured scenarios against flex-odbc.** The JSON and matcher live
  in `test-harness/src/functions.rs`; replay starts with Phase 0, when
  `DriverApi` gains statement calls.
- **Reconcile captured deviations with the current connection surface.** The
  SQL Server driver differs from the host in two captured places:
  - `SQLDriverConnect` with an empty string: SQL Server returns `IM002`;
    the host returns `08001`.
  - `SQLSetEnvAttr` with an unknown attribute: SQL Server returns `HY011`;
    the host returns `HY092`. (The too-late case, after a connection is
    allocated, matches: both return `HY010`.)
  Resolve each in the phase that touches it, using the captured scenario; do not
  change behavior in the capture-only change.
- **Server-specific scenarios are capture-only.** SQL syntax and object errors
  (`42S02`), native errors, and message text depend on the SQL Server driver
  version. `captured_with` records the driver and DBMS versions used to produce
  the file; matched steps assert only the portable fields.
- **Capture tool credentials.** The SA password is read from
  `FLEX_ODBC_BASELINE_PASSWORD`/`MSSQL_SA_PASSWORD` and never written to the
  JSON; the harness schema test rejects credential markers.
- **Java toolchain parity.** The local `JAVA_HOME` points at JDK 17 while the
  docs and CI use 21; the POM targets 17. Unrelated to this work.

## IPC and concurrency (cross-cutting)

- **No request has a deadline.** `Environment::request` holds the environment's
  sidecar mutex across the whole send/receive round trip, so a hung sidecar also
  blocks `free_stmt` and teardown. Timeouts, out-of-band cancellation, and the
  reader/dispatcher design are tracked in #1 and ADR 0002.
- **General multiplexing and per-connection parallelism are not implemented.**
  The host serializes data requests per environment by choice; the Driver Manager
  permits out-of-band `SQLCancel` and does not require the host mutex. The first
  cancellation design is same-pipe and single-slot (ADR 0002, #1).
- **Remote/gRPC sidecars are future work.** `ipc.mode=pipe` is the only accepted
  transport. A socket or gRPC transport is not a mode switch: it exposes a local
  endpoint, needs a per-spawn token and TLS/mTLS for remote use, and changes
  process/lifecycle semantics (ADR 0002).
- **ODBC asynchronous execution is out of scope.** `SQL_ATTR_ASYNC_ENABLE`,
  `SQL_STILL_EXECUTING`, `SQLCompleteAsync`, and polling are not implemented; the
  Driver Manager's per-handle rules are recorded in ADR 0002.
- **Parent teardown is not locally atomic.** `SQLFreeHandle` checks the child
  set and then tears down; the Driver Manager is expected to serialize that
  against child allocation. Direct-FFI callers must not race a parent free. A
  future transport-level close marker (gRPC or equivalent) will restore the
  local reservation before the RPC.
- **Idle sidecar reuse/shutdown is tracked in #22.** Today `SQLFreeHandle(ENV)`
  sends `free_env` and kills/reaps the child; there is no idle pool. The Windows
  Job Object follow-up from ADR 0001 remains open.
- **Fetch is pull/unary.** When implemented, the host asks for rows only from
  `SQLFetch`; there is no server-initiated streaming.

## Statement surface (Phase 0+)

### 2026-12-01 — SQLFetch advances the cursor but cannot return column data — open
- Found by: coder, while implementing `SQLFetch` (Phase 2, early)
- Observed: `SQLFetch` returns `SQL_SUCCESS`/`SQL_NO_DATA` and advances the
  cursor over the `Page` buffered by `SQLExecDirect`, but no column value is
  exposed: there is no `SQLBindCol` binding and no `SQLGetData`.
- Expected: the
  [SQLFetch reference](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlfetch-function?view=sql-server-ver17)
  says fetch returns no data when no columns are bound but still moves the
  cursor; column retrieval belongs to `SQLGetData`/`SQLBindCol`.
- Needed: implement `SQLGetData` and `SQLBindCol` in Phase 2; then
  `get_data_by_column` and `get_data_truncation` can leave the pending replay
  set.

### 2026-12-01 — SQLFetch conflates never-executed and executed-without-result — open
- Found by: reviewer, while reviewing `SQLFetch` (Phase 2, early)
- Observed: `sdk/src/odbc/ffi/fetch.rs` returns `SQL_ERROR`/`HY010` whenever
  the statement has no cursor. The captured `fetch_before_exec_direct` proves
  the never-executed case; there is no capture for a statement that executed
  successfully but produced no result set.
- Expected: the
  [SQLFetch reference](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlfetch-function?view=sql-server-ver17)
  returns `24000` (invalid cursor state) when the statement is in an executed
  state but has no result set, and `HY010` when the statement was never
  executed.
- Needed: add a SQL Server scenario that executes a statement with no result
  set and then fetches, confirm the SQLSTATE, and track the executed state on
  the statement; defer until the capture exists.

- Typed and NULL cells: the fixture CSV format has no quoting and no NULL
  representation; comparison is textual with numeric/boolean normalization.
- Fetch is pull/unary: the host sends a fetch request only from `SQLFetch`
  when the buffered `Page` reports `has_more`, with no server streaming or
  prefetch.
