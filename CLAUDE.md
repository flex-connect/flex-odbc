# CLAUDE.md

Project instructions for Claude Code in this repository. `DEVELOPMENT.md` has
the full layout and test strategy; `BUILD.md` has prerequisites and build steps.

## What this is

flex-odbc is an open-source ODBC driver framework (an alternative to SimbaEngine
and Progress DataDirect). A Rust host library, `flex_odbc.dll`, exports the ODBC
C ABI and delegates database work to a per-environment **sidecar** process — in
Rust, C#, Java, or any language — over length-prefixed protobuf on
stdin/stdout. The goals are language-agnostic driver development, memory-safe
FFI, opaque handles, and bounded IPC.

The conformance target is **ODBC 3.5** (the Microsoft ODBC 3.5 Programmer's
Reference). `SQL_ATTR_ODBC_VERSION` still accepts only `SQL_OV_ODBC2` and
`SQL_OV_ODBC3` because ODBC defines no 3.5 attribute value; 3.5 is the
conformance target, not an environment attribute value.

## Supported platform

64-bit Windows (MSVC) only today; 32-bit is rejected at compile time. Linux and
unixODBC are tracked in issue #4 (note that `SQLWCHAR` is 16-bit on Windows but
32-bit on unixODBC). Keep OS-specific code in `sdk/src/platform.rs` and
`sdk/src/ipc/`.

## Build, lint, test

Run from the repository root (PowerShell):

- `cargo fmt --all -- --check`
- `cargo clippy --workspace --all-targets -- -D warnings`
- `.\scripts\test.ps1` — builds the release DLL and mock sidecar, runs the
  suite (which builds the Rust sample for its conformance test), and verifies
  the export table
- `cargo build --release -p flex-odbc` → `target\release\flex_odbc.dll`
- `.\scripts\build-sdk.ps1` — builds the DLL and sample sidecar and stages
  `config\driver.properties` beside the DLL

Always run workspace tests with `--test-threads=1`: the conformance and config
tests mutate process-global environment variables (`FLEX_ODBC_CONFIG`,
`MOCK_SIDECAR_*`).

On Windows, run Rust builds and tests with PowerShell, not the Bash tool: in
Git Bash `link` resolves to coreutils' `/usr/bin/link`, which makes `cargo
build`/`cargo test` fail with a misleading linker error. Subagents inherit
this rule (`.claude/agents/*`).

Test tiers:

- unit — `#[cfg(test)]` modules in `sdk/src/**`, plus `samples/rust-sample`'s
  backend tests
- ABI — `sdk/abi-tests`, loads the built DLL with `libloading` and calls exports
  (environment allocation needs `FLEX_ODBC_CONFIG` pointing at the mock sidecar)
- SDK conformance — `test-harness/tests/`, drives the API against the mock
  sidecar binary (`test-harness/src/bin/mock_sidecar.rs`). The golden suites
  (`--replay` and `--queries`) run here too: the mock returns hard-coded rows
  that mirror the captured query baselines. Fault-injection and host-only tests
  stay in this layer.
- cross-implementation conformance — the `flex-odbc-test-harness` CLI in
  `test-harness/`, run with `--library` or `--dll <path>` against commands in
  `FLEX_ODBC_CONFORMANCE_SIDECARS`; `--replay` runs the captured function
  scenarios and `--queries` runs the captured query cases. These two suites
  are the golden set and are run unchanged against the Rust, C#, and Java
  samples. `scripts/test.ps1` builds the samples and runs the CLI against them.
  Samples are compiled first and never depend on the harness.
- C# sample — `samples/csharp-sample/test`, xunit tests for the request router
  and both backends
- Java sample — `samples/java-sample/src/test/java/dev/flexconnect/odbc`, JUnit
  tests for the request router and `CsvBackend`

Rust is pinned by `rust-toolchain.toml` (1.100.1, with rustfmt and clippy). All
three samples implement protocol v1; the C# sample requires .NET 10 (its
default backend is CSV-backed; `--odbc` selects `OdbcBackend`), and the Java
sample requires JDK 21 + Maven and packages an executable `java-sidecar.jar`.
The CSV samples require `FLEX_ODBC_SAMPLE_DATA` to name the fixture directory;
the harness sets it for every sidecar it spawns.

## Architecture and invariants

Layers: `sdk/src/odbc/ffi/` (C ABI) → `sdk/src/odbc/handles/` (registry) →
`sdk/src/sidecar.rs` (process) → `sdk/src/ipc/` (framing/transport) → child
process.

- Every export is `extern "system"`, `#[unsafe(no_mangle)]`, and wrapped in
  `guard`/`guard_with_handle`: a panic becomes `SQL_ERROR` with a `HY000`
  diagnostic and must never unwind into the host.
- Handles are opaque monotonic tokens cast to `SQLHANDLE`; they are never
  dereferenced. Stale or bogus handles return `SQL_INVALID_HANDLE`; freeing a
  parent with live children returns `SQL_ERROR`/`HY010`.
- The environment owns the sidecar process; a connection holds the
  sidecar-assigned `connection_id` and a connected flag.
- Parent handles track children in `Environment.connections`,
  `Connection.statements`, and `Connection.descriptors`; freeing a parent with
  live children is `SQL_ERROR`/`HY010`. Concurrent child allocation against a parent free is
  expected to be gated by the Driver Manager; direct-FFI callers must not race a
  parent free until the future transport close marker lands.
- Never hold the registry lock while taking an object lock or doing I/O.
- The DLL must not import the ODBC Driver Manager (`odbc32`) — it is a driver.
- Keep `unsafe` at the FFI boundary with a `SAFETY` comment. Prefer borrowing,
  and validate lengths before allocating.
- Do not add a second transport (`ipc.mode` other than `pipe`), export
  `SQLCancel`/`SQLCancelHandle`, or treat the per-environment serialization as a
  Driver Manager rule without following ADR 0002 and #1. Cancellation is
  negotiated with the sidecar; a sidecar that does not advertise
  `supports_cancel` must not receive cancel frames.

## Wire protocol

- The wire format is protocol version 1: a 4-byte **little-endian** length,
  then a `Request`/`Response` envelope (`protocol_version`, `request_id`, and a
  `oneof` body). 64 MiB maximum, checked before allocation.
- The envelope carries `hello`, `alloc_env`, `free_env`, `set_env_attr`,
  `alloc_connect`, `connect`, `disconnect`, `free_connect`, `get_info = 23`,
  `get_tables = 24`, `get_columns = 25`, and the statement
  entries `prepare = 18`, `execute = 19`, `exec_direct = 20`, `fetch = 21`, and
  `free_stmt = 22`. The host sends the lifecycle entries as well as `connect`,
  `disconnect`, `exec_direct`, `fetch`, `free_stmt`, `get_info`,
  `get_tables`, and `get_columns` today; the other statement entries are
  reserved and answered `HY010` until their entrypoints land.
  `GetTablesRequest` and `GetColumnsRequest` carry their filter strings as
  proto3 `optional` fields, so presence distinguishes the application's null
  pointer from a valid zero-length filter, plus `max_rows` for the first page;
  the reply is the existing `OperationResponse` `Result`/`Page` and later pages
  use `fetch`. The response
  carries `hello = 10`, `operation = 11`, and `get_info = 12`.
  `OperationResponse.result` carries `Result`/`Column`
  metadata and `OperationResponse.page` carries a bounded `Page`/`Row`/`Cell`
  batch with `has_more`. A `Cell` is `{ null = 1; reserved 2, 3; value = 4 }`:
  `null` is explicit, and a non-NULL cell carries a typed `Value` (integer,
  decimal, double, bit, text, timestamp, or binary). The variant must belong to
  the SQL type family named by the column's `type_code`; a mismatch or malformed
  value is a protocol error (`SQL_ERROR`/`HY000`). Fields 2 (`indicator`) and 3
  (raw bytes) are reserved; field 3 must not be reused because `bytes` and a
  nested message share wire type 2, so an old decoder could silently read a
  typed value as text. Bulk reads are host-driven: `ExecDirectRequest.max_rows`
  and `FetchRequest.max_rows` carry the host's page size (`PAGE_SIZE`, 100 rows
  in `sdk/src/odbc/mod.rs`), and a page is requested only when the buffered one
  reports `has_more`.
- One sidecar process per ODBC environment. It is spawned during
  `SQLAllocHandle(ENV)`, the host runs a `hello` handshake and `alloc_env`, and
  `SQLFreeHandle(ENV)` runs `free_env` and reaps it. Connections under the
  environment share the process, so data requests serialize through one
  transport. This serialization is a host choice, not a Driver Manager
  requirement; the DM permits out-of-band `SQLCancel` (ADR 0002).
- Data dispatch is ordered: one data request is outstanding per environment and
  the sidecar answers in order. `request_id` is echoed and validated. There is
  no deadline, cancel frame, or reader dispatcher yet; a hung sidecar blocks the
  caller and every other request under the environment (issue #1, ADR 0002).
- There is no empty-frame disconnect: every operation is carried in the
  envelope, and a zero-length frame is a protocol error.
- Protobuf `string` fields are UTF-8. ANSI ODBC entrypoints receive characters
  in the active code page; use `platform::decode_ansi`/`encode_ansi` (`CP_ACP`)
  instead of assuming UTF-8.
- stdout is the protocol stream; sidecars must log to stderr only.
- The schema is the flat `proto/*.proto` set: `driver.proto` holds the
  versioned envelope and the other files hold domain messages (env, connection,
  statement, result, page, row), all in package `dev.flexconnect.odbc`. Every
  implementation generates its bindings at build time and none are checked in:
  Rust via `crates/flex-odbc-proto/build.rs`, C# via `Grpc.Tools`, Java via
  `protobuf-maven-plugin`.
- The three samples are CSV-backed: they read `customers.csv` and `orders.csv`
  from the directory named by `FLEX_ODBC_SAMPLE_DATA` at startup and fail with
  a stderr message and non-zero exit if it is unset, missing, or malformed.
  `test-harness` sets the variable for every sidecar it spawns. The harness
  `--queries` tier drives execute → fetch → `SQLGetData` for
  `query_baselines::query_cases()` and compares the rows with
  `expected/query-baselines.json`. The function replay (`--replay`) and the
  query tier are the golden suite: the same scenarios run against the mock in
  `test-harness/tests` and against the samples here.

## ODBC behavior

**ANSI and wide (Unicode) are both requirements, in two independent places.**
Entrypoint width: every character-bearing export needs an ANSI (`SQL...`) and a
wide (`SQL...W`) form; wide arguments and `BufferLength`/`TextLength` count
`SQLWCHAR` units, ANSI counts bytes in the active code page, and functions that
take only handles or numerics (`SQLAllocHandle`, `SQLFreeHandle`, `SQLFetch`,
`SQLRowCount`, `SQLNumResultCols`, `SQLSetEnvAttr`) have no wide form. C target
type: `SQLGetData` and `SQLBindCol` (and later `SQLBindParameter`) must accept
`SQL_C_WCHAR` as well as `SQL_C_CHAR`, independent of entrypoint width. Do not
rely on the Driver Manager for either: its ANSI/Unicode thunking converts
through `CP_ACP` (lossy), differs by DM version, does not exist for direct-FFI
callers (the ABI tests and the harness call the DLL directly), and never
converts `SQL_C_CHAR`/`SQL_C_WCHAR` result buffers. `SQLWCHAR` is 16-bit on
Windows and 32-bit on unixODBC. The ANSI `SQLGetData` and `SQLBindCol` accept
`SQL_C_WCHAR` as a C target; the wide entrypoints (`SQL...W`) are not
implemented yet (Phase 5 in `docs/roadmap.md`).

- **Synchronization is a host choice, not a Driver Manager rule.** The DM
  enforces per-handle function-sequence rules (`HY010`) but explicitly permits
  out-of-band `SQLCancel`/`SQLCancelHandle`; different connection handles may run
  concurrently subject to the driver's thread-safety level. The per-environment
  serialization in this host is deliberate (one data request, ADR 0002). Do not
  add locks "because ODBC requires them", do not put the cancel path behind the
  data-channel mutex, and do not claim the DM serializes cross-handle calls.
- Connection: `SQLAllocEnv` spawns the sidecar and can fail if the
  configuration or handshake fails (details on stderr, since there is no handle
  yet); empty connection string → `08001`; reconnect while open → `08002`;
  disconnect when closed → `08003`; empty `SQLConnect` DSN → `IM002`.
  `SQLAllocHandle(SQL_HANDLE_STMT)` and `SQLAllocHandle(SQL_HANDLE_DESC)`
  require an open connection (`SQL_ERROR`/`08003` otherwise).
- `SQLDisconnect` invalidates a connection's live statement and explicit
  descriptor handles (D1); a statement or descriptor call on one afterwards
  returns `SQL_INVALID_HANDLE`.
- `SQLExecDirect` validates the text pointer and length before the round trip:
  a null `StatementText` is `HY009`, and a `TextLength` that is zero or negative
  other than `SQL_NTS` is `HY090` (the length is `SQLINTEGER`, so lengths above
  `i16::MAX` are valid). The request carries the query and `max_rows =
  PAGE_SIZE`; a successful reply stores its `Result` and first `Page` on the
  statement, and a transport failure is `08S01` with the sidecar shut down.
- `SQLPrepare` validates the text pointer and length like `SQLExecDirect`
  (null `StatementText` → `HY009`; zero or negative `TextLength` other than
  `SQL_NTS` → `HY090`; a positive explicit length selects that prefix) and
  sends `PrepareRequest { connection_id, statement_id, query }`. An open cursor
  on the statement is `SQL_ERROR`/`24000` before any request, whether or not it
  was fetched; close it first. A successful reply installs the IRD from
  `OperationResponse.result` (empty for a non-query) and records the prepared
  query and its columns, opening no cursor and caching no row count; it
  replaces the previous query and execution state but keeps the ARD bindings.
  A sidecar failure is mapped through the operation reply, an unexpected
  response is `HY000`, and a transport failure is `08S01` with the sidecar shut
  down. Server-side validation is deferred to `SQLExecute`, so SQL the backend
  will reject still prepares successfully.
- `SQLExecute` executes the query a successful `SQLPrepare` stored. A stale
  handle or disconnected connection is `SQL_INVALID_HANDLE`; a statement that
  was not prepared (an `SQLExecDirect` handle or a failed prepare) is
  `SQL_ERROR`/`HY010`, and an open cursor is `SQL_ERROR`/`24000`, both checked
  before any request. The `ExecuteRequest { connection_id, statement_id,
  max_rows: PAGE_SIZE }` re-runs the prepared query; a successful reply installs
  the `Result` and first `Page` like `SQLExecDirect` while keeping the prepared
  state, so the statement is re-executable after its cursor is closed. The
  execute-time row count is `-1` for a non-empty page, `0` for an empty initial
  page, and `0` for a prepared non-query with no page (the direct
  `SQLExecDirect` non-query stays `-1`). A sidecar failure is mapped through
  the operation reply, an unexpected response is `HY000`, and a transport
  failure is `08S01` with the sidecar shut down.
- `SQLFreeStmt` validates the handle and connection state like `SQLExecDirect`
  (a stale handle or a disconnected connection is `SQL_INVALID_HANDLE`).
  `SQL_CLOSE` discards the buffered cursor so the next `SQLFetch` is `HY010`
  and succeeds even with no cursor; closing an executed prepared statement
  returns it to the prepared state with its query and IRD restored, while a
  directly executed statement becomes idle. `SQL_UNBIND` and
  `SQL_RESET_PARAMS` succeed
  with nothing bound; an unknown option is `SQL_ERROR`/`HY092`. `SQL_DROP`
  sends the best-effort `free_stmt` notification and frees the local handle, so
  later calls are `SQL_INVALID_HANDLE`.
- `SQLCloseCursor` closes the cursor opened on the statement and discards the
  buffered `Page`. It is host-local and sends nothing to the sidecar (D19).
  With no cursor open it is `SQL_ERROR`/`24000` (unlike `SQLFreeStmt(SQL_CLOSE)`,
  which succeeds), including in the prepared state; a stale handle or a
  disconnected connection is `SQL_INVALID_HANDLE`. Closing an executed prepared
  statement's cursor restores the prepared query and IRD, so a later
  `SQLExecute` re-runs it; a directly executed statement returns to idle and
  can still execute and open a new cursor.
- `SQLFreeHandle(SQL_HANDLE_STMT)` sends the same best-effort `free_stmt` with
  the connection and statement ids before the local free; the reply and any IPC
  error are ignored.
- Descriptors: `SQLAllocHandle(SQL_HANDLE_DESC, dbc, &desc)` allocates an
  explicit connection-scoped descriptor and `SQLFreeHandle(SQL_HANDLE_DESC,
  desc)` frees it; the operations are host-local. Descriptors are connection
  children, so freeing the DBC while descriptors remain is
  `SQL_ERROR`/`HY010`. The four implicit statement descriptors (ARD/APD/IRD/
  IPD) are not registry handles; the IRD is materialized from result columns
  and the ARD holds column-wise `SQLBindCol` bindings. Descriptor field access
  and statement attributes are not implemented.
- `SQLFetch` advances the cursor over the `Page` buffered by the last
  successful execute, keeping the statement's `Result` metadata. No open cursor
  (nothing executed, or a statement with no result set) → `SQL_ERROR`/`HY010`; a
  buffered row → `SQL_SUCCESS`; the end of the result set → `SQL_NO_DATA`, and
  further fetches stay `SQL_NO_DATA`. `FetchRequest { connection_id,
  statement_id, max_rows: PAGE_SIZE }` is sent only when the buffered page
  reports `has_more`; a transport failure is `08S01` with the
  sidecar shut down. Do not hold an object lock across the round trip. When a
  row is positioned, `SQLFetch` writes every ARD binding in column order with
  the `SQLGetData` conversion matrix (NULL data with no indicator is
  `22002`; character truncation is `SQL_SUCCESS_WITH_INFO`/`01004` with the
  converted length). `SQLFetch` landed early in Phase 2 (roadmap D19), before
  `SQLExecute`.
- `SQLNumResultCols` is host-local and reads the statement's IRD record count; it
  sends nothing to the sidecar. A successful prepare or execute reports the IRD
  count (0 for a prepared or successfully executed non-query); a statement that
  is neither prepared nor executed, and a directly executed statement whose
  cursor was closed with `SQLCloseCursor` or `SQLFreeStmt(SQL_CLOSE)`, is
  `SQL_ERROR`/`HY010`; closing an executed prepared statement's cursor
  restores the prepared IRD, so the prepared count is available again. A stale
  handle or disconnected connection is `SQL_INVALID_HANDLE`. Closing with no
  open cursor has no effect on the count: `SQLFreeStmt(SQL_CLOSE)` succeeds and
  preserves a prepared count, while `SQLCloseCursor` reports `24000`. A null
  `ColumnCountPtr` is not dereferenced (the captured behavior is
  undefined/reference-only).
- `SQLDescribeCol` is host-local and reads the statement's IRD record; it sends
  nothing to the sidecar. It maps `name`/`type_code`/`column_size`/
  `decimal_digits`/`nullable` to `ColumnName`/`NameLengthPtr`, `DataTypePtr`,
  `ColumnSizePtr`, `DecimalDigitsPtr`, and `NullablePtr` (`SQL_NO_NULLS` 0 /
  `SQL_NULLABLE` 1). A statement that is neither prepared nor executed, or
  whose directly executed cursor was closed, is `HY010`; closing an executed
  prepared statement's cursor restores the prepared IRD, so the described
  columns are available again. A prepared or executed non-query is
  `07005` (checked before the column index); column 0
  (bookmarks off) and a number past the result columns are `07009`; a negative
  `BufferLength` is `HY090`; a stale handle or disconnected connection is
  `SQL_INVALID_HANDLE`. The ANSI name is encoded in the active code page, at
  most `BufferLength` bytes including the NUL, and `NameLengthPtr` is the
  untruncated byte length; truncation is `SQL_SUCCESS_WITH_INFO`/`01004`. A null
  `ColumnName` writes no name but still sets `NameLengthPtr`. Null output
  pointers are guarded, never dereferenced. The wide entrypoint is Phase 5.
- `SQLColAttribute` is host-local and reads the statement's IRD field; it sends
  nothing to the sidecar. `SQL_DESC_COUNT` reports the IRD record count and
  ignores `ColumnNumber`; a prepared or executed non-query reports 0 for the
  count and `07005` for every other field. A statement that is neither prepared
  nor executed, or whose directly executed cursor was closed, is `HY010`;
  closing an executed prepared statement's cursor restores the prepared IRD,
  so its fields are available again. Column 0 (bookmarks off) and a number past
  the result columns are
  `07009`; an unknown field identifier is `HY091`; a negative `BufferLength` is
  `HY090`; a stale handle or disconnected connection is `SQL_INVALID_HANDLE`.
  Character fields use `CharacterAttributePtr`/`BufferLength`/`StringLengthPtr`
  and numeric fields use `NumericAttributePtr`; the unused arguments are
  ignored. ANSI text is encoded in the active code page at most
  `BufferLength` bytes including the NUL, `StringLengthPtr` is the untruncated
  ANSI byte count, truncation is `SQL_SUCCESS_WITH_INFO`/`01004`, and a null
  `CharacterAttributePtr` writes no text but still sets the length. Derived
  fields (`TYPE_NAME`, `DISPLAY_SIZE`, `OCTET_LENGTH`, the `SQL_COLUMN_*`
  aliases, and the informational fields) follow the captured table in
  `docs/test-specs/phase-1/sql-col-attribute.md`; BIT is treated as exact
  numeric. Null output pointers are guarded. The wide entrypoint is Phase 5.
- `SQLRowCount` is host-local and reads the count cached by the last successful
  execute; it sends nothing to the sidecar. The count is fixed when the result is
  installed: `0` when the initial result page is empty (a zero-row SELECT),
  `-1` for a non-empty SELECT, `-1` for a successful direct non-query, and `0`
  for a prepared non-query executed by `SQLExecute`. A prepared but not
  executed statement, a never-executed or failed execute, and a statement whose
  executed cursor was closed with `SQLCloseCursor` or `SQLFreeStmt(SQL_CLOSE)`,
  is `SQL_ERROR`/`HY010`; a stale
  handle or disconnected connection is `SQL_INVALID_HANDLE`. Later fetches do
  not change the cached count. A null `RowCountPtr` is guarded, never
  dereferenced. Searched-DML counts wait for the `OperationResponse` status
  shape.
- `SQLBindCol` is host-local ARD state and sends nothing to the sidecar; the
  next `SQLFetch` writes the binding (column-wise, single-row only). A null
  `TargetValuePtr` unbinds and succeeds even when the column was not bound;
  column 0 (bookmarks off) and a column past an executed or prepared result
  are `07009`;
  an unknown C target is `HY003`; a negative `BufferLength` is `HY090`; a stale
  handle or disconnected connection is `SQL_INVALID_HANDLE`. Before an execute
  the column check is deferred. Known-but-deferred C targets
  (`SQL_C_DEFAULT`/`BINARY`/`NUMERIC`/`GUID`/interval) bind successfully but
  their fetch conversion is `HYC00`. A failed bind leaves the earlier binding
  unchanged and does not grow `SQL_DESC_COUNT`. Bindings survive `SQLPrepare`,
  `SQLExecDirect`, `SQLCloseCursor`, and `SQLFreeStmt(SQL_CLOSE)`;
  `SQLFreeStmt(SQL_UNBIND)` clears them, and statement free drops them. A
  bound fetch writes fixed targets at the C type's size (ignoring
  `BufferLength`) and character targets at `BufferLength` bytes with the
  converted length in the indicator; a NULL cell leaves the data buffer
  untouched and sets `SQL_NULL_DATA`. Row-wise/array binding and
  `SQL_ATTR_ROW_BIND_*` are deferred.
- `SQLGetInfo` is connection-scoped. `SQL_DRIVER_NAME` (`"flex_odbc.dll"`),
  `SQL_DRIVER_VER` (the crate version in `##.##.####` form),
  `SQL_DRIVER_ODBC_VER` (`"03.52"`), `SQL_MAX_CONCURRENT_ACTIVITIES` and its
  ODBC 2.0 alias `SQL_ACTIVE_STATEMENTS` (both InfoType 1, `SQLUSMALLINT` 1),
  and `SQL_GETDATA_EXTENSIONS` (`SQL_GD_ANY_COLUMN | SQL_GD_ANY_ORDER`,
  `SQLUINTEGER` 3) are host-local; `SQL_DBMS_NAME` and `SQL_DBMS_VER` are
  forwarded to the sidecar through the `get_info` request. Every other InfoType
  is `SQL_ERROR`/`HYC00`. An open connection is required (`08003` before
  connect or after disconnect; a stale token is `SQL_INVALID_HANDLE`).
  Character output always reports the untruncated ANSI byte count in
  `StringLengthPtr` (even for a null `InfoValuePtr`), copies at most
  `BufferLength - 1` bytes plus a terminator, and is
  `SQL_SUCCESS_WITH_INFO`/`01004` on truncation; `BufferLength` 0 writes no
  text and is `SQL_SUCCESS`. Numeric output ignores `BufferLength` and writes
  the C width the InfoType names. A negative `BufferLength` is `HY090` for
  character output with a non-null `InfoValuePtr`; numeric output and a null
  `InfoValuePtr` ignore it. A transport failure is `08S01` and shuts the
  sidecar down; a malformed reply is `HY000`. The wide entrypoint is Phase 5.
- `SQLGetFunctions` is host-local and sends nothing to the sidecar. The single
  domain table in `sdk/src/odbc/functions.rs` is the SDK-defined `SQL_API_*`
  ids; the supported column is the DLL's 29 exported entrypoints plus the
  Driver Manager's always-supported `SQLDataSources` and `SQLDrivers`. An individual `FunctionId` returns `SQL_SUCCESS` with
  `SQL_TRUE`/`SQL_FALSE` (a defined but unimplemented function is `SQL_FALSE`);
  an undefined id is `SQL_ERROR`/`HY095`. `SQL_API_ODBC3_ALL_FUNCTIONS` (999)
  fills the 250-word, 4,000-bit bitmap (`SQL_FUNC_EXISTS` reads word `id >> 4`,
  bit `id & 0xF`), and `SQL_API_ALL_FUNCTIONS` (0) fills the 100-element ODBC
  2.x array indexed directly by id (ids at or above 100 are not representable).
  An allocated but unconnected or disconnected connection is
  `SQL_ERROR`/`HY010`; a stale or null handle is `SQL_INVALID_HANDLE`. A null
  `SupportedPtr` is guarded, writes nothing, and returns `SQL_SUCCESS`.
- `SQLGetTypeInfo` is host-local and sends nothing to the sidecar. It builds the
  host's basic-type catalog in `sdk/src/odbc/type_info.rs`: the reference's 19
  columns (`TYPE_NAME` through `INTERVAL_PRECISION`) and seven basic types in
  `DATA_TYPE` order (`SQL_WVARCHAR` -9, `SQL_BIT` -7, `SQL_DECIMAL` 3,
  `SQL_INTEGER` 4, `SQL_DOUBLE` 8, `SQL_VARCHAR` 12, `SQL_TYPE_TIMESTAMP` 93).
  `SQL_ALL_TYPES` (0) returns every type, one of the seven codes returns its
  row, and a valid ODBC SQL type outside the seven returns the same 19 columns
  with zero rows (`SQL_SUCCESS`); any other value is `SQL_ERROR`/`HY004`. An
  open cursor is `SQL_ERROR`/`24000` before any state change; a stale handle or
  disconnected connection is `SQL_INVALID_HANDLE`. A successful call replaces
  the result and clears any prepared state, so a following `SQLExecute` is
  `HY010`, and installs the catalog IRD and page with the execute row-count rule
  (`-1` for a non-empty page, `0` for an empty one) for `SQLFetch`,
  `SQLGetData`, `SQLNumResultCols`, `SQLDescribeCol`, `SQLColAttribute`, and
  `SQLRowCount`. The wide entrypoint is Phase 5.
- `SQLTables` is sidecar-backed: the host forwards the four filters verbatim in
  a `get_tables` request and the backend owns the catalog and the
  pattern/value-list semantics (a null filter is unconstrained, a zero-length
  filter matches only the empty string, `%`/`_` are wildcards, and `TableType`
  is a comma-separated list with an empty list applying no restriction). A null
  filter pointer is the unconstrained filter; a non-negative length (or
  `SQL_NTS`) reads that text in the active code page, and any other negative
  length is `SQL_ERROR`/`HY090`. An open cursor is `SQL_ERROR`/`24000` before
  any state change, and a stale handle or disconnected connection is
  `SQL_INVALID_HANDLE`. A successful call installs the reply's five-column
  `Result` and first `Page` with the execute row-count rule, clears any prepared
  state (a following `SQLExecute` is `HY010`), and later pages are fetched
  through the existing `fetch` request keyed by
  `(connection_id, statement_id)`. A sidecar rejection is mapped from the
  operation reply, an unexpected response is `HY000`, and a transport failure
  is `08S01` with the sidecar shut down. The ANSI entrypoint only; the wide
  form is Phase 5, and `SQLPrimaryKeys`/`SQLForeignKeys` remain.
- `SQLColumns` is sidecar-backed like `SQLTables`: the host forwards the four
  filters (a literal `CatalogName` and pattern `SchemaName`/`TableName`/
  `ColumnName`) verbatim in a `get_columns` request and the backend owns the
  catalog and pattern semantics. A null filter pointer is unconstrained; a
  non-negative length (or `SQL_NTS`) reads that text in the active code page,
  and any other negative length is `SQL_ERROR`/`HY090`. An open cursor is
  `SQL_ERROR`/`24000` before any state change, and a stale handle or
  disconnected connection is `SQL_INVALID_HANDLE`. A successful call installs
  the reply's eighteen reference columns (`TABLE_CAT` through `IS_NULLABLE`)
  and first `Page` with the execute row-count rule, clears any prepared state
  (a following `SQLExecute` is `HY010`), and later pages use the existing
  `fetch` keyed by `(connection_id, statement_id)`. A sidecar rejection is
  mapped from the operation reply, an unexpected response is `HY000`, and a
  transport failure is `08S01` with the sidecar shut down. The ANSI entrypoint
  only; the wide form is Phase 5.
- `SQLGetData` reads the buffered `Page` without IPC. A never-executed/no-result
  statement, including a prepared but not executed statement, is `HY010`; an
  executed statement without a fetched row (nothing
  fetched, or the cursor ran past the end) is `24000`; a column outside
  `1..=result.columns.len()` is `07009`. The ANSI entrypoint supports the C
  targets in `docs/test-specs/phase-2/sql-get-data-c-data-types.md`:
  `SQL_C_CHAR`, `SQL_C_WCHAR`, the integer family (`STINYINT` through
  `UBIGINT`), `SQL_C_FLOAT`, `SQL_C_DOUBLE`, `SQL_C_BIT`, and
  `SQL_C_TYPE_DATE`/`TIME`/`TIMESTAMP`. Fixed targets ignore `BufferLength`,
  write exactly the C type's size, and report that size as the indicator.
  Character targets use `BufferLength` bytes, NUL-terminate, and report the
  converted byte length available before this call's truncation (the remaining
  length on a continuation). `SQL_C_WCHAR` is UTF-16LE and both its
  `BufferLength` and indicator are bytes. A NULL cell sets `SQL_NULL_DATA` and
  returns `SQL_SUCCESS` (it does not consume the column yet). Character text is
  canonical ODBC: bit `0`/`1`, decimals at their exact scale, doubles in
  shortest round-trip form, and timestamps `YYYY-MM-DD HH:MM:SS[.f...]` using
  the column's fractional digits. Error precedence: an unknown C identifier is
  `HY003`; a known but deferred target (`SQL_C_DEFAULT`, `SQL_C_NUMERIC`,
  `SQL_C_BINARY`, `SQL_C_GUID`, the interval C types) is `HYC00`; an
  implemented target with no conversion for the source family is `07006`;
  whole-part loss is `22003`; fractional truncation is `01S07`; right
  truncation is `01004`. A negative buffer length is `HY090` and a null target
  is `HY009`. Read state is keyed by `(column, target type)`: fixed targets are
  consumed after one successful read, character part reads continue, and
  fetch/execute/page replacement reset the read. `SQLGetData` still reads a
  cell for a column that is also bound (the captured bound-column `07009` is
  Driver-Manager-only). The wide entrypoints are still pending.
- `SQLSetEnvAttr`: only `SQL_ATTR_ODBC_VERSION` (ODBC 2/3), set before
  connections are allocated; unknown attribute → `HY092`, bad value → `HY024`,
  too late → `HY010`.
- Diagnostics are per handle: record numbers start at 1 (`SQLGetDiagRec` with
  `rec < 1` is `SQL_ERROR`), SQLSTATE is 5 bytes, truncation returns
  `SQL_SUCCESS_WITH_INFO` (with `01004` where a diagnostic is expected), and
  negative buffer lengths are `SQL_ERROR`.
- To add an entrypoint: implement it in `ffi/` under `guard_with_handle`,
  validate the handle, add proto messages and dispatch if it crosses the
  process boundary, then update `sdk/abi-tests`'s `EXPORTED`, `scripts/test.ps1`,
  and the docs.

## Specification precedence and test-first workflow

The normative rule of truth for ODBC behavior is the Microsoft ODBC
Programmer's Reference:
https://learn.microsoft.com/en-us/sql/odbc/reference/odbc-programmer-s-reference?view=sql-server-ver17

- **Every tester, coder, and reviewer reads the reference page for each target
  function before starting**, for example
  https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqldriverconnect-function?view=sql-server-ver17.
  It is the source of truth for semantics, arguments, return codes, and names;
  cite it in the test spec.
- Use the reference to resolve agent disagreements and ambiguous docs.
- The checked-in SQL Server captures
  (`test-data/expected/function-baselines.json` and
  `test-data/expected/query-baselines.json`) are the concrete test
  oracle for observed SQL Server and Driver Manager behavior. The
  `test-data/expected/*.csv` files are generated human-readable views; tests read the
  JSON, never the CSVs.
- If the reference and a capture conflict, do not change behavior or the
  capture silently. Record the conflict in `docs/deferred.md` and escalate to
  the user before changing behavior.
- Tests come first: the tester adds scenarios and captures before the coder
  implements. See `.claude/skills/odbc-test-author/SKILL.md`.

Roles: architect (the main session), tester (`odbc-tester`), coder
(`odbc-coder`), reviewer (`odbc-reviewer`). The full sequence and handoff
artifacts are in `docs/roadmap.md#orchestration-protocol`.

### Agent sequencing and consultation

- For one function, run the pipeline sequentially: tester → fixture commit →
  coder → reviewer. Do not run the tester and coder in parallel for the same
  function: the fixture is the coder's contract, the fixture commit must
  precede implementation (D2), and both edit shared files and the same build
  tree (D5).
- Parallelism is allowed only for independent functions on architect-chosen
  worktree isolation with disjoint shared files, or for read-only reviewer
  fan-out. Same-tree `cargo`/`dotnet`/`mvn` runs, the harness's process-global
  environment variables, and the SQL Server capture/test share make parallel
  builds flaky.
- Keep the tester resumable as a consultant. The coder routes questions about
  a captured step or the spec through the architect, who resumes the tester and
  relays the answer. The tester does not edit implementation; the coder does
  not edit the spec or baseline, and never asks for an expectation to be
  changed so code can pass.
- Once implementation starts, the fixture commit is frozen. A genuine
  capture/spec defect stops the work and is resolved by a new fixture
  commit/re-capture before implementation continues; never hand-edit the
  baseline.

Guardrails:

- Never hand-edit `function-baselines.json`, `query-baselines.json`, or the
  `test-data/expected/*.csv` rows; change a scenario under
  `tools/sqlserver-baseline/Scenarios/` (or a query case's `# name:`/`# query:`
  lines) and re-capture.
- One ODBC function per branch and PR (D18), with one commit pair per function;
  the tester's fixture commit precedes the implementation commit, and shared
  files change once per PR (D2). If work on the function reveals a minor bug in
  an already-implemented function, land a separate fix PR first and base the
  new function PR on it; record a major bug in `docs/deferred.md`, queue it as
  a GitHub issue, and defer it (D4).
- Worktree isolation is an architect decision made at spawn time; sequential
  agents share the main tree (D5).
- The architect never pushes, opens, or merges a PR without the user's explicit
  go for that phase.

## Configuration and lifecycle

- Discovery: `FLEX_ODBC_CONFIG` (strict when set) → `<dll>\config\driver.properties`
  → `<dll>\driver.properties`. The process CWD is never searched.
- `implementation.cmd` is a full command line; relative programs resolve against
  the config file's directory first, then the CWD. `protocol.type` must be
  `protobuf` (case-insensitive); `ipc.mode` must be `pipe`. `ipc.mode=pipe` is
  the only accepted value; a socket/gRPC/remote sidecar is not a mode switch and
  needs its own ADR and security model (ADR 0002).
- Sidecars are spawned at environment allocation with stderr separate from the
  protocol pipe. `SQLDisconnect` leaves the process running; `SQLFreeHandle(DBC)`
  sends `free_connect`; `SQLFreeHandle(ENV)` sends `free_env` and reaps the
  child. Do not leave zombies.
- Known follow-ups (issues): read timeouts and cancellation (#1, ADR 0002),
  sidecar reuse/idle shutdown (#22), `ODBCINST.INI` configuration (#3),
  Linux/unixODBC (#4), a Windows setup DLL, wide (`SQL...W`) entrypoints and
  `SQL_C_WCHAR` (required; Phase 5), and ODBC asynchronous execution (future;
  out of scope).

## Repository map

- `sdk/` — Rust driver crate (`flex_odbc.dll`)
- `crates/flex-odbc-proto/` — prost-generated protocol types
- `proto/*.proto` — canonical contract (`driver.proto` envelope plus domain files)
- `test-harness/` — shared harness (library + CLI), the mock sidecar binary,
  and the SDK conformance tests (`tests/`)
- `tools/sqlserver-baseline/` — console app that captures query and
  function-level baselines from the SQL Server driver
- `tools/client-simulator/` — extracts a compact, credential-free fixture
  from a Windows Driver Manager `SQL.LOG` and replays the captured application
  call sequence against flex-odbc (direct library/DLL or opt-in `--dm`). The
  checked-in Power BI Import fixture is
  `test-data/power-bi/import/power-bi-import.json`; see its README and
  `docs/test-specs/phase-4/power-bi-import-trace.md`
- `sdk/abi-tests/` — ABI tests that load the built DLL
- `samples/` — sidecar samples; each sample owns its source and tests and shares
  the layout `model` (protobuf-free domain), `data` (CSV loading), `view`
  (protobuf projection and responses), `backend` (implementer surface),
  `controller` (routing and handlers), `transport` (framing), and `server`
  (loop). The Rust sample is a library (`src/lib.rs`) plus a thin `src/main.rs`;
  `samples/csharp-sample/src/Program.cs` and the Java `Main` are the other
  entry points. The C# and Java unit tests live in `samples/csharp-sample/test`
  and `samples/java-sample/src/test`; the harness CLI drives the compiled Rust
  sample.
- `samples/rust-sample/`, `samples/csharp-sample/`, `samples/java-sample/`
- `scripts/` — build, test, development environment setup
- `config/driver.properties` — default configuration template

## Working conventions

- Idiomatic Rust (edition 2024); `cargo fmt` and
  `cargo clippy --workspace --all-targets -- -D warnings` must pass.
- Follow ODBC function names. Wrappers that mirror an entrypoint use the ODBC
  name without the `SQL` prefix (`SQLDriverConnect` → `driver_connect`,
  `SQLAllocHandle` → `alloc_handle`); do not invent prefixes or suffixes such as
  `try_` or `_raw`. Helpers that are not entrypoints are named for what they do.
- Place host code by object and domain, not by ODBC function (ADR 0003):
  `sdk/src/odbc/ffi/` is a thin C-ABI adapter; handle objects
  (`Env`/`Dbc`/`Stmt`/`Desc`) own identity, lifetime, and per-handle
  diagnostics; domain objects (`Query`/`ResultSet`/`Cursor`) own behavior; value
  conversion lives in `sdk/src/odbc/convert/`. Do not add a module per
  entrypoint or an object per function; a new function adds a method to the
  object that owns the state plus a thin FFI adapter. The samples keep the
  documented `model`/`data`/`view`/`backend`/`controller`/`transport`/`server`
  layout, and tests stay flat and domain-named (D16).
- Do not add the fully mapped ODBC 2.x allocation/free entrypoints
  (`SQLAllocEnv`, `SQLAllocConnect`, `SQLAllocStmt`, `SQLFreeEnv`,
  `SQLFreeConnect`) to the DLL; the Driver Manager maps them to
  `SQLAllocHandle`/`SQLFreeHandle`. `SQLFreeStmt` stays exported because only
  `SQL_DROP` is mapped, so CLOSE/UNBIND/RESET_PARAMS pass through to the driver
  (D10). The existing 2.x exports are retained for back-compat;
  removing them is a separate planned change.
- Do not leave history comments in code (for example "legacy v0",
  "formerly", "used to", "not used by version 1"). Comments describe current
  behavior; project history belongs in the ADR and git history.
- Add tests for new behavior and update `BUILD.md`/`DEVELOPMENT.md` when
  behavior or commands change.
- Test expectations are captured from the Microsoft SQL Server ODBC driver,
  never guessed. The machine oracles are
  `test-data/expected/function-baselines.json` (function-level return
  codes, SQLSTATEs, diagnostics, handle state) and
  `test-data/expected/query-baselines.json` (query SQL, columns, and
  rows). The `expected/*.csv` files are generated human-readable views of the
  query baselines; the test layers read the JSON, never CSV. All are produced
  by `tools/sqlserver-baseline`
  (`dotnet run --project tools\sqlserver-baseline -c Release -- all`). To add
  an expectation, add a scenario to
  `tools/sqlserver-baseline/Scenarios/<Domain>Scenarios.cs` (or a query case
  with `# name:` / `# query:` lines) and re-capture; never hand-edit the
  generated JSON or CSV rows. The mock sidecar hard-codes rows mirroring the
  query baselines; the SDK query tier fails if the two drift.
