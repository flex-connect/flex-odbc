# Rule split and config rule — applyable proposal

- Targets: `.claude/rules/odbc-behavior.md` (split and delete),
  `.claude/rules/wire-protocol.md` (paths), and new `.claude/rules/config.md`
- Status: applied 2026-12-25. Rebased onto current `main` after #966: the
  live `odbc-behavior.md` (72,165 bytes) and `wire-protocol.md` (27,751 bytes)
  were split into path-scoped files under the 15 KB budget, `test-harness/**`
  was dropped from the ODBC/wire lists, `sdk/abi-tests/**` and
  `crates/flex-odbc-server/**` were added, `.claude/rules/config.md` was
  created, and `.claude/rules/test-harness.md` points harness edits at the
  split files. The original six-file draft partition was widened where a
  grown bullet would have exceeded 15 KB.
- Contract: `CLAUDE.md`, `docs/ai-assisted-development.md` §8, and the
  per-area rule files below.
- Why: `odbc-behavior.md` is one 46,801-byte section and `test-harness/**`
  loads both broad rules; split it by area with narrow `paths:`, drop
  `test-harness/**` from the broad lists, add `crates/flex-odbc-server/**` to
  the wire rule and `sdk/abi-tests/**` to the ODBC rule, and move the
  configuration section out of `CLAUDE.md`.
- Verification: anchors checked against `cd4f5047` on 2026-12-18.

## `.claude/rules/odbc-behavior.md` — before (lines 1-13, verbatim)

```markdown
---
paths:
  - "sdk/src/odbc/**"
  - "sdk/src/odbc/**/*"
  - "test-harness/**"
  - "test-harness/**/*"
  - "docs/test-specs/**"
  - "docs/test-specs/**/*"
  - "tools/sqlserver-baseline/**"
  - "tools/sqlserver-baseline/**/*"
---

## ODBC behavior
```

## `.claude/rules/odbc-behavior.md` — after: six per-area files

Delete `.claude/rules/odbc-behavior.md` in the same operator change. Each file below is complete: the exact `paths:` frontmatter, the heading, and the bullets copied verbatim from the line ranges in the partition table.

### `.claude/rules/odbc-strings-wide.md` (new)

```markdown
---
paths:
  - "sdk/src/odbc/ffi/**"
  - "sdk/src/odbc/ffi/**/*"
  - "sdk/src/odbc/convert/**"
  - "sdk/src/odbc/convert/**/*"
  - "sdk/abi-tests/**"
  - "sdk/abi-tests/**/*"
  - "docs/test-specs/**"
  - "docs/test-specs/**/*"
  - "tools/sqlserver-baseline/**"
  - "tools/sqlserver-baseline/**/*"
---

## ODBC strings and wide forms

**ANSI and wide (Unicode) are both requirements, in two independent places.**
Entrypoint width: every character-bearing export needs an ANSI (`SQL...`) and a
wide (`SQL...W`) form; wide arguments and `BufferLength`/`TextLength` count
`SQLWCHAR` units except where the reference counts bytes —
`SQLColAttributeW`, `SQLGetInfoW`, and `SQLGetDiagFieldW`'s
`BufferLength`/`StringLengthPtr`, and the connection attribute forms'
`SQLSetConnectAttrW.StringLength` /
`SQLGetConnectAttrW.BufferLength`/`StringLengthPtr` (see the per-function
bullets) — ANSI counts bytes in the active code
page, and functions that
take only handles or numerics (`SQLAllocHandle`, `SQLFreeHandle`, `SQLFetch`,
`SQLRowCount`, `SQLNumResultCols`, `SQLSetEnvAttr`) have no wide form. C target
type: `SQLGetData` and `SQLBindCol` (and later `SQLBindParameter`) must accept
`SQL_C_WCHAR` as well as `SQL_C_CHAR`, independent of entrypoint width. Do not
rely on the Driver Manager for either: its ANSI/Unicode thunking converts
through `CP_ACP` (lossy), differs by DM version, does not exist for direct-FFI
callers (the ABI tests and the harness call the DLL directly), and never
converts `SQL_C_CHAR`/`SQL_C_WCHAR` result buffers. `SQLWCHAR` is 16-bit on
Windows and 32-bit on unixODBC. The ANSI `SQLGetData` and `SQLBindCol` accept
`SQL_C_WCHAR` as a C target; thirty wide entrypoints are implemented
(`SQLDriverConnectW`, `SQLConnectW`, `SQLExecDirectW`, `SQLPrepareW`,
`SQLSetCursorNameW`, `SQLGetCursorNameW`, `SQLNativeSqlW`, `SQLGetDiagRecW`,
`SQLGetDiagFieldW`, `SQLDescribeColW`, `SQLColAttributeW`, `SQLGetInfoW`,
`SQLGetTypeInfoW`, `SQLTablesW`, `SQLColumnsW`, `SQLColumnPrivilegesW`,
`SQLPrimaryKeysW`, `SQLForeignKeysW`, `SQLSpecialColumnsW`, `SQLStatisticsW`,
`SQLProceduresW`, `SQLProcedureColumnsW`, `SQLTablePrivilegesW`,
`SQLGetDescFieldW`, `SQLGetDescRecW`, `SQLSetDescFieldW`,
`SQLSetConnectAttrW`, `SQLGetConnectAttrW`, `SQLSetStmtAttrW`, and
`SQLGetStmtAttrW`). The reference's wide list is complete except where it
defines no wide form (`SQLSetDescRec`).

- To add an entrypoint: implement it in `ffi/` under `guard_with_handle`,
  validate the handle, add proto messages and dispatch if it crosses the
  process boundary, then add one line to `sdk/abi-tests/exported-symbols.txt`,
  update `scripts/test.ps1` when the tier list changes, and update the docs.
```

### `.claude/rules/odbc-diagnostics.md` (new)

```markdown
---
paths:
  - "sdk/src/odbc/diag.rs"
  - "sdk/src/odbc/ffi/diagnostics.rs"
  - "sdk/src/odbc/ffi/common.rs"
  - "sdk/abi-tests/tests/diagnostics.rs"
  - "docs/test-specs/phase-1/**"
  - "docs/test-specs/phase-1/**/*"
  - "docs/test-specs/phase-10/**"
  - "docs/test-specs/phase-10/**/*"
  - "tools/sqlserver-baseline/Scenarios/StatementScenarios.cs"
  - "tools/sqlserver-baseline/Scenarios/ConnectionScenarios.cs"
  - "tools/sqlserver-baseline/Scenarios/EnvironmentScenarios.cs"
---

## ODBC diagnostics

- Diagnostics are per handle: record numbers start at 1 (`SQLGetDiagRec` with
  `rec < 1` is `SQL_ERROR`), SQLSTATE is 5 bytes, truncation returns
  `SQL_SUCCESS_WITH_INFO` (with `01004` where a diagnostic is expected), and
  negative buffer lengths are `SQL_ERROR`. `SQLGetDiagFieldW` mirrors the ANSI
  form for the implemented fields (`NUMBER`, `RETURNCODE`, `SQLSTATE`, `NATIVE`,
  `MESSAGE_TEXT`): `SQLSTATE` and `MESSAGE_TEXT` are UTF-16LE, its
  `BufferLength` is a **byte** length that must be even and its
  `StringLengthPtr` is a byte count (10 for `SQLSTATE`, 2 x units for a
  message), unlike `SQLGetDiagRecW`'s unit counts; truncation is pair-safe
  `SQL_SUCCESS_WITH_INFO`, header fields ignore `RecNumber`, record below 1 and
  an unknown identifier are `SQL_ERROR`, past the end is `SQL_NO_DATA`, and it
  posts no diagnostic for itself.
```

### `.claude/rules/odbc-descriptors.md` (new)

```markdown
---
paths:
  - "sdk/src/odbc/descriptor.rs"
  - "sdk/src/odbc/attributes.rs"
  - "sdk/src/odbc/ffi/statement.rs"
  - "sdk/src/odbc/ffi/connection.rs"
  - "sdk/src/odbc/convert/parameter.rs"
  - "sdk/abi-tests/tests/statement.rs"
  - "docs/test-specs/phase-1/**"
  - "docs/test-specs/phase-1/**/*"
  - "docs/test-specs/phase-3/**"
  - "docs/test-specs/phase-3/**/*"
  - "docs/test-specs/phase-5/**"
  - "docs/test-specs/phase-5/**/*"
  - "tools/sqlserver-baseline/Scenarios/DescriptorScenarios.cs"
  - "tools/sqlserver-baseline/Scenarios/BindScenarios.cs"
  - "tools/sqlserver-baseline/Scenarios/StatementScenarios.cs"
  - "tools/sqlserver-baseline/Scenarios/ConnectionScenarios.cs"
---

## ODBC descriptors and attributes

- Descriptors: `SQLAllocHandle(SQL_HANDLE_DESC, dbc, &desc)` allocates an
  explicit connection-scoped descriptor and `SQLFreeHandle(SQL_HANDLE_DESC,
  desc)` frees it; the operations are host-local. Descriptors are connection
  children, so freeing the DBC while descriptors remain is
  `SQL_ERROR`/`HY010`. The four implicit statement descriptors (ARD/APD/IRD/
  IPD) are not registry handles; the IRD is materialized from result columns,
  the ARD holds column-wise `SQLBindCol` bindings, and the APD holds the
  `SQLBindParameter` bindings (C type, SQL type, kind, value/indicator
  pointers, buffer length, `ColumnSize`, and `DecimalDigits`). Descriptor field
  and record access is implemented host-local (ANSI and wide get/set, record
  get/set, `SQLCopyDesc`, and `SQL_ATTR_APP_ROW_DESC`/`SQL_ATTR_APP_PARAM_DESC`
  association); statement and connection attributes follow the ADR 0012 split
  (see below).
- `SQLBindCol` is host-local ARD state and sends nothing to the sidecar; the
  next `SQLFetch` writes the binding (column-wise, single-row only). A null
  `TargetValuePtr` unbinds and succeeds even when the column was not bound;
  column 0 (bookmarks off) and a column past an executed or prepared result
  are `07009`;
  an unknown C target is `HY003`; a negative `BufferLength` is `HY090`; a stale
  handle or disconnected connection is `SQL_INVALID_HANDLE`. Before an execute
  the column check is deferred. `SQL_C_DEFAULT`, `SQL_C_NUMERIC`,
  `SQL_C_BINARY`, `SQL_C_GUID`, and the interval C targets bind successfully
  and their fetch conversion is implemented; `SQL_C_BINARY` accepts a binary
  source only and reports `HYC00` for another source family. A failed bind
  leaves the earlier binding
  unchanged and does not grow `SQL_DESC_COUNT`. `SQL_DESC_COUNT` is the highest
  bound column; unbinding that column lowers the count to the highest remaining
  binding. Bindings survive `SQLPrepare`, `SQLExecDirect`, `SQLCloseCursor`, and
  `SQLFreeStmt(SQL_CLOSE)`; `SQLFreeStmt(SQL_UNBIND)` clears them and resets
  `SQL_DESC_COUNT` to 0, and statement free drops them. A
  bound fetch writes fixed targets at the C type's size (ignoring
  `BufferLength`) and character targets at `BufferLength` bytes with the
  converted length in the indicator; a NULL cell leaves the data buffer
  untouched and sets `SQL_NULL_DATA`. Row-wise and array binding are
  implemented: `SQL_ATTR_ROW_BIND_TYPE` stores a positive row size in the ARD
  header, and `SQL_ATTR_ROW_ARRAY_SIZE`, `SQL_ATTR_ROW_STATUS_PTR`,
  `SQL_ATTR_ROWS_FETCHED_PTR`, and `SQL_ATTR_ROW_BIND_OFFSET_PTR` are honored
  by the block-rowset fetch path.
- `SQLBindParameter` is host-local APD state and sends nothing to the sidecar
  at bind time. A `ParameterNumber` below
  1 is `07009`. `SQL_PARAM_INPUT`, `SQL_PARAM_INPUT_OUTPUT`, and
  `SQL_PARAM_OUTPUT` are implemented (ADR 0004); only the ODBC 3.8 streamed
  kinds (the Windows SDK values 8 and 16) are defined but unsupported
  (`HYC00`), and any other value is `HY105`. An unknown `ValueType` is `HY003`
  (the C targets above bind successfully) and an invalid `ParameterType` is
  `HY004`; a null
  `StrLen_or_IndPtr` is `HY009`; a negative `BufferLength` is `HY090`; a
  `ColumnSize` that does not fit the descriptor's `SQLLEN`, or a negative
  `DecimalDigits`, is `HY104`. A null
  `ParameterValuePtr` is not an unbind: it is a NULL parameter when the
  indicator is `SQL_NULL_DATA` or a data-at-execution marker, and any other
  indicator is `HY009`. A successful bind replaces an earlier binding for that
  number, grows the APD `SQL_DESC_COUNT` to the highest bound number, and
  records the C and SQL types, kind, value/indicator pointers, buffer length,
  `ColumnSize`, and `DecimalDigits`; a failed bind leaves the earlier binding
  unchanged. Each `SQLExecDirect`/`SQLExecute` snapshots the bindings and sends
  them as `repeated Parameter { number, sql_type, value }`, converting the C
  value to the bound SQL type (ADR 0004); bindings persist across executes until
  `SQL_RESET_PARAMS` clears the APD (`SQL_UNBIND` resets the ARD instead).
- `SQLSetStmtAttr` and `SQLGetStmtAttr` answer the attributes the host's own
  machinery needs and forward every other identifier by raw `SQL_ATTR_*` id and
  value to the sidecar as `set_attribute`/`get_attribute`, which owns the
  forwarded validation and read-back (ADR 0012; `sdk/src/odbc/attributes.rs`).
  Host-owned: `SQL_ATTR_MAX_ROWS` is stored and honored (0 is unlimited and a
  positive value caps the rows a result set returns, trimmed across `Page`
  boundaries and reported as `SQL_NO_DATA` once reached);
  `SQL_ATTR_QUERY_TIMEOUT` stores any non-negative value (0 means no deadline)
  and bounds the statement's query requests; `SQL_ATTR_RETRIEVE_DATA` accepts
  `SQL_RD_OFF`/`SQL_RD_ON`; the cursor family follows ADR 0010 decision 2 (a
  static request the sidecar does not support, and a keyset/dynamic or
  non-read-only concurrency request, are substituted with
  `SQL_SUCCESS_WITH_INFO`/`01S02` and read back as forward-only and read-only,
  and a substituted cursor value is restored on cursor close);
  `SQL_ATTR_ROW_BIND_TYPE` accepts `SQL_BIND_BY_COLUMN` or a non-negative row
  size; `SQL_ATTR_ROW_ARRAY_SIZE` (with the `SQL_ROWSET_SIZE` alias) accepts any
  value at or above 1; the row binding offset, row status, and rows-fetched
  pointers are stored in the descriptor headers.
  `SQL_ATTR_APP_ROW_DESC`/`SQL_ATTR_APP_PARAM_DESC` accept an explicitly
  allocated descriptor on the statement's connection (a null handle or the
  statement's own implicit handle reverts to the implicit descriptor; another
  implicit descriptor is `HY017`; a descriptor from another connection is
  `HY024`); setting `SQL_ATTR_IMP_ROW_DESC`/`SQL_ATTR_IMP_PARAM_DESC` is
  `HY017`. `SQL_ATTR_ROW_NUMBER` is read-only (`HY092` on set) and reports the
  positioned row with `SQL_SUCCESS`; with no cursor open, or before the first
  row or past the end, it is `SQL_ERROR`/`24000`. Setting `SQL_ATTR_CONCURRENCY`,
  `SQL_ATTR_CURSOR_TYPE`, `SQL_ATTR_SIMULATE_CURSOR`, or `SQL_ATTR_USE_BOOKMARKS`
  while a cursor is open is `24000`, and on a prepared statement is `HY011`,
  both before the value check (the last two are forwarded after that gate).
  Setting `SQL_ATTR_MAX_ROWS` while a cursor is open is
  `SQL_SUCCESS_WITH_INFO`/`01S02`: the open cursor keeps its limit and the new
  value applies to later result sets. The sidecar owns the forwarded policy:
  `SQL_ATTR_NOSCAN` stores off/on, bookmarks on and async on are `HYC00`, a
  positive `SQL_ATTR_KEYSET_SIZE` substitutes 0 with `01S02` and a negative one
  is `HY024`, `SQL_ATTR_AUTO_IPD`, `SQL_ATTR_METADATA_ID`,
  `SQL_ATTR_MAX_LENGTH`, `SQL_ATTR_SIMULATE_CURSOR`, and the
  parameter-array/bookmark-pointer group are `HYC00`, an out-of-set discrete
  value is `HY024`, and an unknown identifier is `HY092`. A forward rejection is
  mapped from the reply, a transport failure is `08S01` with the sidecar shut
  down, a missed deadline is `HYT01`, and an unexpected reply is `HY000`.
  Integer output uses `SQLULEN`
  for `MAX_ROWS`/`ROW_ARRAY_SIZE`/`ROW_NUMBER` and `SQLUINTEGER` otherwise; a
  null output pointer writes nothing and succeeds. A stale or disconnected
  statement is `SQL_INVALID_HANDLE`.
- `SQLSetConnectAttr` and `SQLGetConnectAttr` keep the host's handle and state
  gates and forward every other identifier by raw id and value to the sidecar
  as `set_attribute`/`get_attribute`, which owns the per-connection policy and
  read-back (ADR 0012); they work before connect and after disconnect except
  where the value is live. The host owns the `SQL_ATTR_CONNECTION_DEAD` report
  (`SQL_CD_FALSE` while open, `SQL_CD_TRUE` after disconnect; `HY092` on set),
  the pending-result `24000`, the post-connect `SQL_ATTR_PACKET_SIZE` `HY011`,
  and the `SQL_ATTR_CURRENT_CATALOG` character ABI:
  a null pointer is `HY009`, a negative `BufferLength` is `HY090`, a set while
  a result set is pending is `24000`, a read before it was set is
  `SQL_NO_DATA`, truncation is `SQL_SUCCESS_WITH_INFO`/`01004`, and
  `StringLengthPtr` gets the untruncated byte count. The sidecar owns the
  forwarded policy (access mode, timeouts, quiet mode, packet size,
  autocommit, transaction isolation, async enable, disconnect behavior,
  automatic IPD, `SQL_ATTR_METADATA_ID`, and the Driver Manager attributes —
  `HYC00`/`HY024`/`HY092`); a failed forward leaves the host unchanged, and
  only a successful `SQL_ATTR_LOGIN_TIMEOUT`/`SQL_ATTR_CONNECTION_TIMEOUT` set
  updates the deadline mirror the host's own requests use.
  A forward rejection is mapped from the reply, a transport failure is `08S01`
  with the sidecar shut down, a missed deadline is `HYT01`, and an unexpected
  reply is `HY000`; an illegal value is `HY024`, and a null handle is
  `SQL_INVALID_HANDLE`. The wide forms share this policy: only
  `SQL_ATTR_CURRENT_CATALOG` is character-valued, and its Set `StringLength` and
  Get `BufferLength`/`StringLengthPtr` are **byte** counts (reference), so a Get
  `BufferLength` must be even (negative or odd is `HY090`) and an odd
  non-`SQL_NTS` Set length is `HY090` (a documented reference gap).
  `SQLSetStmtAttrW`/`SQLGetStmtAttrW` are behaviorally ANSI because no accepted
  statement attribute is character-valued.
```

### `.claude/rules/odbc-statement.md` (new)

```markdown
---
paths:
  - "sdk/src/odbc/ffi/statement.rs"
  - "sdk/src/odbc/ffi/cancel.rs"
  - "sdk/src/odbc/ffi/allocation.rs"
  - "sdk/src/odbc/ffi/connection.rs"
  - "sdk/src/odbc/ffi/env.rs"
  - "sdk/src/odbc/handles/**"
  - "sdk/src/odbc/handles/**/*"
  - "sdk/src/odbc/parameters.rs"
  - "sdk/src/odbc/response.rs"
  - "sdk/src/odbc/connect.rs"
  - "sdk/src/odbc/mod.rs"
  - "sdk/abi-tests/tests/statement.rs"
  - "sdk/abi-tests/tests/connect.rs"
  - "docs/test-specs/phase-0/**"
  - "docs/test-specs/phase-0/**/*"
  - "docs/test-specs/phase-2/**"
  - "docs/test-specs/phase-2/**/*"
  - "docs/test-specs/phase-3/**"
  - "docs/test-specs/phase-3/**/*"
  - "docs/test-specs/phase-9/**"
  - "docs/test-specs/phase-9/**/*"
  - "tools/sqlserver-baseline/Scenarios/StatementScenarios.cs"
  - "tools/sqlserver-baseline/Scenarios/PrepareScenarios.cs"
  - "tools/sqlserver-baseline/Scenarios/ExecuteScenarios.cs"
  - "tools/sqlserver-baseline/Scenarios/ConnectionScenarios.cs"
  - "tools/sqlserver-baseline/Scenarios/EnvironmentScenarios.cs"
---

## ODBC statement and connection

- **Synchronization is a host choice, not a Driver Manager rule.** The DM
  enforces per-handle function-sequence rules (`HY010`) but explicitly permits
  out-of-band `SQLCancel`/`SQLCancelHandle`; different connection handles may run
  concurrently subject to the driver's thread-safety level. The per-environment
  serialization in this host is deliberate (one data request, ADR 0002). Do not
  add locks "because ODBC requires them", do not put the cancel path behind the
  data-channel mutex, and do not claim the DM serializes cross-handle calls.
- `SQLCancel`/`SQLCancelHandle` are out-of-band cancellation entrypoints.
  `SQLCancel(stmt)` delegates to `SQLCancelHandle(SQL_HANDLE_STMT, stmt)`. A
  valid `SQL_HANDLE_ENV` or `SQL_HANDLE_DESC` handle is `SQL_ERROR`/`HY092`; a
  freed or unknown token, a null handle, or a handle that does not match
  `HandleType` is `SQL_INVALID_HANDLE`. With no matching operation in
  flight (idle, or a different connection/statement) the call is `SQL_SUCCESS`
  and sends no request. A matching operation in flight when the sidecar did not
  advertise `HelloResponse.supports_cancel` is `SQL_ERROR`/`HYC00`, also with no
  request. With support, a matching cancel sends `CancelRequest` out of band
  (not behind the data round-trip slot), waits for `CancelResponse` under the
  target operation's deadline, and reports `SQL_SUCCESS` when the reply's
  `success` is true; a transport failure or missed acknowledgement is
  `SQL_ERROR`/`08001`, and the transport abandons the in-flight calls while the
  session stays usable. At most one cancel is outstanding: a concurrent cancel
  that cannot take the control slot is an advisory `SQL_SUCCESS` with no
  request. A statement cancel sends the request when support is advertised; the
  server answers the in-flight call with `HY008`, and a backend that cannot
  interrupt keeps running and its late result is discarded (ADR 0002 §5). It
  still returns `HYC00` when the sidecar lacks support and a statement
  operation is in flight.
- Connection: `SQLAllocHandle(ENV)` (`SQLAllocEnv` through the Driver Manager)
  opens the TLS gRPC channel and runs the `hello`/`alloc_env` handshake. A
  configuration discovery failure does not fail allocation: the environment is
  host-only, and the four connect entrypoints report `IM002` (missing
  configuration) or `IM001` (present but unusable) on the DBC before DSN
  resolution or any request. Only a channel, TLS/authentication, or handshake
  failure fails the allocation (details on stderr, since there is no handle).
  Host-owned `SQLGetInfo` values are available on an allocated-but-never-
  connected DBC so the Driver Manager can classify the driver as 3.x; after a
  later disconnect they are `08003`. Empty connection string → `08001`;
  reconnect while open → `08002`; disconnect when closed → `08003`; empty
  `SQLConnect` DSN → `IM002`.
  `SQLDriverConnectW` mirrors `SQLDriverConnect` at the boundary: the input and
  echoed connection strings are UTF-16LE, `StringLength1`/`BufferLength`/
  `StringLength2Ptr` are `SQLWCHAR` (16-bit unit) counts, a null input is
  `08001`, a negative input length is `HY090`, a negative `BufferLength` is
  `SQL_ERROR` with no diagnostic (ANSI parity; the reference's `HY090` is (DM)),
  and truncation is pair-safe with `01004`.
  `SQLAllocHandle(SQL_HANDLE_STMT)` and `SQLAllocHandle(SQL_HANDLE_DESC)`
  require an open connection (`SQL_ERROR`/`08003` otherwise).
- `SQLDisconnect` invalidates a connection's live statement and explicit
  descriptor handles (D1); a statement or descriptor call on one afterwards
  returns `SQL_INVALID_HANDLE`.
- `SQLExecDirect` validates the text pointer and length before the round trip:
  a null `StatementText` is `HY009`, and a `TextLength` that is zero or negative
  other than `SQL_NTS` is `HY090` (the length is `SQLINTEGER`, so lengths above
  `i16::MAX` are valid). The request carries the query, `max_rows =
  PAGE_SIZE`, and the current APD bindings as `repeated Parameter`; a bound C
  value that cannot be converted to its SQL type fails before the round trip:
  `HYC00` for a conversion this driver does not implement yet (data-at-execution,
  the date/time SQL targets, approximate-to-decimal, and binary values), `07006`
  for a pair with no defined conversion, `22018` for a non-numeric literal, `22001` for
  fractional or whole-digit truncation of character data (including data longer
  than the bound `ColumnSize`), `22003` for an out-of-range numeric value, `07S01`
  for `SQL_DEFAULT_PARAM`, and `HY090` for an invalid length. An approximate
  value converts to an exact numeric target by truncating fractional digits.
  A successful reply stores its `Result` and first `Page` on the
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
  max_rows: PAGE_SIZE, parameters }` re-runs the prepared query with the
  current APD bindings (empty when nothing is bound); the host conversion
  errors are the same SQLSTATEs as `SQLExecDirect` and leave the statement
  unchanged. A successful reply installs
  the `Result` and first `Page` like `SQLExecDirect` while keeping the prepared
  state, so the statement is re-executable after its cursor is closed. The
  execute-time row count is `-1` for a non-empty page, `0` for an empty initial
  page, and `0` for a prepared non-query with no page (the direct
  `SQLExecDirect` non-query stays `-1`). A sidecar failure is mapped through
  the operation reply, an unexpected response is `HY000`, and a transport
  failure is `08S01` with the sidecar shut down.
- `SQLMoreResults` advances to the next result set or row count of the batch an
  execute returned. It is host-local `SQL_NO_DATA` with no request for a
  never-executed, prepared-but-not-executed, or cursor-closed statement (the
  captured oracle); an executed statement sends `MoreResultsRequest
  { connection_id, statement_id, max_rows: PAGE_SIZE }` and installs the next
  batch result like an execute, discarding the current result and its fetch
  state even with unfetched rows. A result-set reply replaces the current
  `Result`/`Page` and IRD; a row-count-only reply (`affected_rows`, no
  result/page) caches its count and clears the result set; `OperationStatus
  NO_DATA` clears the result set and returns `SQL_NO_DATA` (a repeated call asks
  again and stays `SQL_NO_DATA`). After a zero-row intermediate searched DML,
  `SQLRowCount` is the reference's `SQL_NO_DATA` (the captured
  `SQL_SUCCESS`/0 is a documented deviation). `SQLCloseCursor` and
  `SQLFreeStmt(SQL_CLOSE)` discard the remaining sets through `free_cursor`. A
  sidecar rejection is mapped through the reply, an unexpected reply is
  `HY000`, and a transport failure is `08S01` with the sidecar shut down; a
  stale or disconnected handle is `SQL_INVALID_HANDLE`.
- `SQLFreeStmt` validates the handle and connection state like `SQLExecDirect`
  (a stale handle or a disconnected connection is `SQL_INVALID_HANDLE`).
  `SQL_CLOSE` discards the buffered cursor so the next `SQLFetch` is `HY010`
  and succeeds even with no cursor; an open cursor sends `free_cursor` to
  release the sidecar state first, while the no-cursor path sends nothing;
  closing an executed prepared statement
  returns it to the prepared state with its query and IRD restored, while a
  directly executed statement becomes idle. `SQL_UNBIND` succeeds with nothing
  bound; `SQL_RESET_PARAMS` clears every APD parameter binding and resets the
  APD's `SQL_DESC_COUNT` to 0; an unknown option is `SQL_ERROR`/`HY092`.
  `SQL_DROP`
  sends the best-effort `free_stmt` notification and frees the local handle, so
  later calls are `SQL_INVALID_HANDLE`.
- `SQLCloseCursor` closes the cursor opened on the statement and discards the
  buffered `Page`. An open cursor sends `free_cursor { connection_id,
  statement_id }` and clears the buffer once the release succeeds; a sidecar
  error reply keeps the buffered cursor open (so a retry can release it) and is
  mapped through `OperationResponse`, a transport failure is `08S01` with the
  sidecar shut down, and a missed query deadline is `HYT00`. With no cursor
  open it sends nothing and is `SQL_ERROR`/`24000` (unlike
  `SQLFreeStmt(SQL_CLOSE)`,
  which succeeds), including in the prepared state; a stale handle or a
  disconnected connection is `SQL_INVALID_HANDLE`. Closing an executed prepared
  statement's cursor restores the prepared query and IRD, so a later
  `SQLExecute` re-runs it; a directly executed statement returns to idle and
  can still execute and open a new cursor.
- `SQLFreeHandle(SQL_HANDLE_STMT)` sends the same best-effort `free_stmt` with
  the connection and statement ids before the local free; the reply and any IPC
  error are ignored.
- `SQLNumParams` is host-local and sends nothing to the sidecar. It is
  `SQL_ERROR`/`HY010` before a successful prepare; afterwards it reports the
  number of `?` markers in the prepared text, counted by
  `sdk/src/odbc/parameters.rs` with string literals, quoted and bracketed
  identifiers, and `--`/`/* */` comments skipped (an unterminated construct
  swallows the rest of the text). Bindings do not change the reported count. A
  null `ParameterCountPtr` is guarded. The wide entrypoint does not
  exist (no wide form is needed for this function).
- `SQLDescribeParam` is sidecar-backed. It is `SQL_ERROR`/`HY010` before a
  successful prepare (a directly executed statement is also `HY010`; describing
  after `SQLExecDirect` is deferred) and `07009` for a parameter number below 1,
  both checked
  before any request. It sends `DescribeParamRequest { connection_id,
  statement_id, parameter_number }`; the sidecar parses the prepared statement's
  markers and answers with one `ParameterMetadata` record or a failure. A
  successful reply reports the record's `data_type`, `column_size`,
  `decimal_digits`, and `nullable`; a failure is mapped from the reply's
  SQLSTATE (for example `07009` for a number past the markers, `08003`, or
  `HY010`), an empty or missing record is `HY000`, a malformed record (unknown
  SQL type, negative decimal digits, unrepresentable size, or an invalid
  nullability) is `HY000`, an unexpected response is `HY000`, and a transport
  failure is `08S01` with the sidecar shut down. Null output pointers are
  guarded. The mock and the three CSV samples parse the markers and report one
  `VARCHAR(10 * n)` nullable record each, so the SDK, ABI, and
  cross-implementation tiers all exercise the channel. The wide entrypoint does
  not exist (no wide form is needed for this function).
- `SQLEndTran` is the autocommit-only no-op: a connected DBC returns
  `SQL_SUCCESS` for `SQL_COMMIT` or `SQL_ROLLBACK`, and an ENV always returns
  `SQL_SUCCESS` for a valid completion type. An unconnected or disconnected DBC
  is `SQL_ERROR`/`08003`; a bad `CompletionType` is `SQL_ERROR`/`HY012`; a valid
  handle of any other type is `SQL_ERROR`/`HY092`; a null, freed, or
  `HandleType`-mismatched token is `SQL_INVALID_HANDLE`. Cursor and prepared
  state are preserved, and the call sends nothing to the sidecar.
- `SQLSetEnvAttr` / `SQLGetEnvAttr` are host-local. `SQL_ATTR_ODBC_VERSION`
  (`SQL_OV_ODBC2`/`SQL_OV_ODBC3`) is set before connections are allocated (a
  later set is `HY010`; an unknown version is `HY024`), and the getter
  defaults to `SQL_OV_ODBC3`. `SQL_ATTR_OUTPUT_NTS` accepts `SQL_TRUE` at any
  time with no request or stored state, `SQL_FALSE` is `HYC00`, and any other
  value is `HY024`; the getter always reports the fixed `SQL_TRUE`.
  `SQL_ATTR_CP_MATCH` is `HYC00` on both the getter and the setter
  (Driver-Manager-owned; the id is matched before the value and stores no
  state). Any
  other attribute id is `HY092`. Integer output ignores `BufferLength` and
  `StringLengthPtr`, and a null `ValuePtr` succeeds.
```

### `.claude/rules/odbc-fetch.md` (new)

```markdown
---
paths:
  - "sdk/src/odbc/result_set.rs"
  - "sdk/src/odbc/ffi/statement.rs"
  - "sdk/src/odbc/convert/**"
  - "sdk/src/odbc/convert/**/*"
  - "sdk/abi-tests/tests/statement.rs"
  - "docs/test-specs/phase-1/**"
  - "docs/test-specs/phase-1/**/*"
  - "docs/test-specs/phase-2/**"
  - "docs/test-specs/phase-2/**/*"
  - "docs/test-specs/phase-9/**"
  - "docs/test-specs/phase-9/**/*"
  - "tools/sqlserver-baseline/Scenarios/FetchScenarios.cs"
  - "tools/sqlserver-baseline/Scenarios/StatementScenarios.cs"
  - "tools/sqlserver-baseline/Scenarios/BindScenarios.cs"
---

## ODBC fetch and result metadata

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
- `SQLFetchScroll` positions and fetches a rowset over the static snapshot or
  the forward-only buffer. `SQL_FETCH_NEXT` is always available; `FIRST`,
  `LAST`, `PRIOR`, `ABSOLUTE`, and `RELATIVE` require the sidecar's static
  cursor. An invalid orientation, a non-NEXT orientation on a forward-only or
  non-scrollable cursor, `SQL_FETCH_BOOKMARK` with bookmarks off, and
  `SQL_FETCH_RESUME` are `HY106`; an executed statement with no result set is
  `24000`; an overlap with the start of the result is `01S06`; `SQL_NO_DATA`
  writes rows-fetched 0 and leaves the row statuses untouched. Bound-row and
  transport SQLSTATEs are `SQLFetch`'s.
- `SQLExtendedFetch` is the ODBC 2.x rowset entrypoint over the same
  positioning engine (ADR 0010 decision 7). `SQL_ROWSET_SIZE` and
  `SQL_ATTR_ROW_ARRAY_SIZE` both set the rowset size; the call's `RowCountPtr`
  and per-row status array replace the 3.x attribute outputs, which are left
  untouched. `SQL_ATTR_ROW_BIND_OFFSET_PTR` is ignored. A per-row warning is
  `SQL_ROW_SUCCESS` and an all-error rowset is `SQL_SUCCESS_WITH_INFO`, each
  opening its diagnostic group with `01S01`. Mixing with `SQLFetch` or
  `SQLFetchScroll` on one cursor is `HY010`.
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
  pointers are guarded, never dereferenced. The wide form, `SQLDescribeColW`,
  encodes `ColumnName` as UTF-16LE, counts `BufferLength`/`NameLengthPtr` in
  `SQLWCHAR` units, and truncates pair-safely with the same `01004` warning;
  `ColumnSizePtr` stays a character count.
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
  numeric. Null output pointers are guarded. The wide form, `SQLColAttributeW`,
  writes `CharacterAttributePtr` as UTF-16LE and counts `BufferLength` and
  `StringLengthPtr` in **bytes** (not `SQLWCHAR` units, unlike
  `SQLDescribeColW`); `BufferLength` must be even, and a negative or odd value
  on a character field is `HY090` with nothing written. Numeric fields,
  including `SQL_DESC_COUNT`, ignore the character arguments entirely, so a
  negative or odd `BufferLength` there succeeds. Truncation keeps
  `BufferLength - 2` bytes of whole units, is pair-safe, and warns `01004`; a
  null `CharacterAttributePtr` or a zero `BufferLength` writes no text but still
  reports the byte count.
- `SQLRowCount` is host-local and reads the count cached by the last successful
  execute; it sends nothing to the sidecar. The count is fixed when the result
  is installed: a searched DML caches `OperationResponse.affected_rows` (an
  explicit `0` accompanies the `SQL_NO_DATA` reply for a zero-row DML); a
  searched DML whose count the backend cannot report sets
  `OperationResponse.affected_rows_unavailable`, and the host caches `-1`
  (`UNKNOWN_ROW_COUNT`) instead of the page fallback; a reply
  without a count uses `0` when the initial result page is empty (a zero-row
  SELECT), `-1` for a non-empty SELECT, `-1` for a successful direct non-query,
  and `0` for a prepared non-query executed by `SQLExecute`. A prepared searched
  DML whose reply omits the count therefore caches `0` where the reference
  expects `-1` (recorded deviation, `docs/deferred.md`). A prepared but not
  executed statement, a never-executed or failed execute, and a statement whose
  executed cursor was closed with `SQLCloseCursor` or `SQLFreeStmt(SQL_CLOSE)`,
  is `SQL_ERROR`/`HY010`; a stale
  handle or disconnected connection is `SQL_INVALID_HANDLE`. Later fetches do
  not change the cached count. A null `RowCountPtr` is guarded, never
  dereferenced.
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
  returns `SQL_SUCCESS`; a null `StrLen_or_IndPtr` on NULL data is
  `SQL_ERROR`/`22002` before the column is consumed. A successful read consumes
  the column, so any later read of that column is `SQL_NO_DATA`, whatever the C
  target. Character text is
  canonical ODBC: bit `0`/`1`, decimals at their exact scale, doubles in
  shortest round-trip form, and timestamps `YYYY-MM-DD HH:MM:SS[.f...]` using
  the column's fractional digits. Error precedence: an unknown C identifier is
  `HY003`; `SQL_C_BINARY` on a non-binary source is `HYC00` (the appendix
  defines the pair but this driver implements no byte layout); a source/target
  pair the appendix does not define is `07006`;
  whole-part loss is `22003`; fractional truncation is `01S07`; right
  truncation is `01004`. A negative buffer length is `HY090` and a null target
  is `HY009`. Read state is keyed by `(column, target type)`: fixed targets are
  consumed after one successful read, character part reads continue, and
  fetch/execute/page replacement reset the read. A consumed column — including
  a NULL cell — answers `SQL_NO_DATA` for every target. `SQLGetData` still reads a
  cell for a column that is also bound (the captured bound-column `07009` is
  Driver-Manager-only). There is no `SQLGetDataW`; `SQL_C_WCHAR` is the wide
  result target.
```

### `.claude/rules/odbc-catalog.md` (new)

```markdown
---
paths:
  - "sdk/src/odbc/info.rs"
  - "sdk/src/odbc/functions.rs"
  - "sdk/src/odbc/type_info.rs"
  - "sdk/src/odbc/ffi/connection.rs"
  - "sdk/src/odbc/ffi/statement.rs"
  - "sdk/abi-tests/tests/catalog.rs"
  - "docs/test-specs/phase-4/**"
  - "docs/test-specs/phase-4/**/*"
  - "tools/sqlserver-baseline/Scenarios/InfoScenarios.cs"
  - "tools/sqlserver-baseline/Scenarios/FunctionsScenarios.cs"
  - "tools/sqlserver-baseline/Scenarios/TypeInfoScenarios.cs"
  - "tools/sqlserver-baseline/Scenarios/TablesScenarios.cs"
  - "tools/sqlserver-baseline/Scenarios/ColumnsScenarios.cs"
  - "tools/sqlserver-baseline/Scenarios/PrimaryKeysScenarios.cs"
  - "tools/sqlserver-baseline/Scenarios/ForeignKeysScenarios.cs"
  - "tools/sqlserver-baseline/Scenarios/StatisticsScenarios.cs"
  - "tools/sqlserver-baseline/Scenarios/SpecialColumnsScenarios.cs"
  - "tools/sqlserver-baseline/Scenarios/ProceduresScenarios.cs"
  - "tools/sqlserver-baseline/Scenarios/ProcedureColumnsScenarios.cs"
  - "tools/sqlserver-baseline/Scenarios/TablePrivilegesScenarios.cs"
  - "tools/sqlserver-baseline/Scenarios/ColumnPrivilegesScenarios.cs"
  - "tools/sqlserver-baseline/Scenarios/MetadataScenarios.cs"
---

## ODBC catalog and information

- `SQLGetInfo` is connection-scoped. `SQL_DRIVER_NAME` (`"flex_odbc.dll"`),
  `SQL_DRIVER_VER` (the crate version in `##.##.####` form),
  `SQL_DRIVER_ODBC_VER` (`"03.50"`), `SQL_MAX_CONCURRENT_ACTIVITIES` and its
  ODBC 2.0 alias `SQL_ACTIVE_STATEMENTS` (both InfoType 1, `SQLUSMALLINT` 1),
  and `SQL_GETDATA_EXTENSIONS` (`SQL_GD_ANY_COLUMN | SQL_GD_ANY_ORDER`,
  `SQLUINTEGER` 3) are host-local; `SQL_DBMS_NAME` and `SQL_DBMS_VER` are
  forwarded to the sidecar through the `get_info` request. The ADR 0010 §8
  cursor values are host-local but connection-scoped because they depend on
  the sidecar's `supports_static_cursor` bit: `SQL_SCROLL_OPTIONS`,
  `SQL_SCROLL_CONCURRENCY`, `SQL_FETCH_DIRECTION`, `SQL_STATIC_SENSITIVITY`,
  `SQL_ROW_UPDATES`, the forward-only and static cursor attribute pairs, the
  keyset/dynamic attribute pairs, and
  `SQL_CURSOR_COMMIT_BEHAVIOR`/`SQL_CURSOR_ROLLBACK_BEHAVIOR`
  (`SQL_CB_PRESERVE`). Every other ODBC 3.5-defined InfoType returns the
  reference default at its named width; ODBC-reserved-undefined values
  (0-999 and 10000-19999) are `HY096`, and an unsupported driver-specific
  value is `HYC00`. An open
  connection is required for sidecar-forwarded and cursor values (`08003`
  before connect or after disconnect; a stale token is `SQL_INVALID_HANDLE`);
  host-owned values are available on an
  allocated-but-never-connected DBC because the Windows DM probes
  `SQL_DRIVER_ODBC_VER` before connect to classify the driver as ODBC 3.x, and
  are `08003` after a later disconnect.
  Character output always reports the untruncated ANSI byte count in
  `StringLengthPtr` (even for a null `InfoValuePtr`), copies at most
  `BufferLength - 1` bytes plus a terminator, and is
  `SQL_SUCCESS_WITH_INFO`/`01004` on truncation; `BufferLength` 0 writes no
  text and is `SQL_SUCCESS`. Numeric output ignores `BufferLength` and writes
  the C width the InfoType names. A negative `BufferLength` is `HY090` for
  character output with a non-null `InfoValuePtr`; numeric output and a null
  `InfoValuePtr` ignore it. A transport failure is `08S01` and shuts the
  sidecar down; a malformed reply is `HY000`. The wide form, `SQLGetInfoW`,
  writes character output as UTF-16LE and counts `BufferLength` and
  `StringLengthPtr` in **bytes** (not `SQLWCHAR` units); `BufferLength` must be
  even, and a negative or odd value with a non-null `InfoValuePtr` on a
  character InfoType is `HY090` with nothing written. A null `InfoValuePtr`
  ignores `BufferLength` and still reports the untruncated byte count (26 for
  `SQL_DRIVER_NAME`, 40 for `SQL_DBMS_NAME`). Numeric InfoTypes keep the ANSI
  ABI and ignore `BufferLength`. Truncation keeps `BufferLength - 2` bytes of
  whole units, is pair-safe, and warns `01004`; a zero `BufferLength` writes no
  text and succeeds.
- `SQLGetFunctions` is host-local and sends nothing to the sidecar. The single
  domain table in `sdk/src/odbc/functions.rs` is the SDK-defined `SQL_API_*`
  ids; the supported column is 64 supported ids (92 exported symbols, 30 of
  them wide forms that share ids with their ANSI forms), including the Driver
  Manager's always-supported `SQLDataSources` and `SQLDrivers`. An individual
  `FunctionId` returns `SQL_SUCCESS` with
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
  `SQLRowCount`. The wide form, `SQLGetTypeInfoW`, has the identical
  `(SQLHSTMT, SQLSMALLINT)` signature and no wide arguments, installs the
  identical 19-column result set (the character columns stay `SQL_VARCHAR`),
  and reaches the text through `SQL_C_WCHAR` in `SQLGetData`/`SQLBindCol`.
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
  is `08S01` with the sidecar shut down. `SQLTablesW` mirrors it at the
  boundary: the four name pointers are UTF-16LE and `NameLength1..4` count
  `SQLWCHAR` units, a null pointer is unconstrained (its length is ignored),
  `""` matches only the empty name, and a negative length other than `SQL_NTS`
  is `HY090`; the open-cursor `24000` gate precedes the filter reads.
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
  transport failure is `08S01` with the sidecar shut down. `SQLColumnsW`
  mirrors it at the boundary: the four name pointers are UTF-16LE and
  `NameLength1..4` count `SQLWCHAR` units; `CatalogName` is a literal value
  while `SchemaName`/`TableName`/`ColumnName` are string search patterns; a null
  pointer is unconstrained (its length is ignored), `""` matches only the empty
  name, and a negative length other than `SQL_NTS` is `HY090`; the open-cursor
  `24000` gate precedes the filter reads. Both forms install the same
  eighteen-column result set.
- `SQLPrimaryKeys` is sidecar-backed like `SQLTables`/`SQLColumns`: the host
  forwards the three filters verbatim in a `get_primary_keys` request and the
  backend owns the catalog. All three names are **literal value arguments**,
  not search patterns, so `%` and `_` match themselves. `CatalogName` and
  `SchemaName` are proto3 `optional` strings (a null pointer is unconstrained;
  a zero-length string denotes a table with no catalog/schema); `TableName` is
  required, so a null pointer is `SQL_ERROR`/`HY009` and the wire field is a
  plain string. The filters are read left to right; a negative length other
  than `SQL_NTS` is `SQL_ERROR`/`HY090`. An open cursor is `SQL_ERROR`/`24000`
  before any state change, and a stale handle or disconnected connection is
  `SQL_INVALID_HANDLE`. A successful call installs the reply's six reference
  columns (`TABLE_CAT`, `TABLE_SCHEM`, `TABLE_NAME`, `COLUMN_NAME`,
  `KEY_SEQ`, `PK_NAME`) and first `Page` with the execute row-count rule,
  clears any prepared state (a following `SQLExecute` is `HY010`), and later
  pages use the existing `fetch` keyed by `(connection_id, statement_id)`. A
  sidecar rejection is mapped from the operation reply, an unexpected response
  is `HY000`, and a transport failure is `08S01` with the sidecar shut down.
  `SQLPrimaryKeysW` mirrors the ANSI form at the boundary and installs the same
  six-column result set.
- `SQLForeignKeys`, `SQLStatistics`, `SQLSpecialColumns`, `SQLProcedures`,
  `SQLProcedureColumns`, `SQLTablePrivileges`, and `SQLColumnPrivileges` are
  sidecar-backed like `SQLTables`: the host forwards their filters verbatim in
  their request messages (literal-value versus search-pattern semantics, the
  special-column scope and nullability arguments, and the statistics unique
  flag are owned by the backend as the reference defines), plus `max_rows` for
  the first page. An open cursor is `SQL_ERROR`/`24000` before any state
  change, and a stale or disconnected handle is `SQL_INVALID_HANDLE`. A
  successful call installs the reply's reference columns and first `Page` with
  the execute row-count rule, clears any prepared state (a following
  `SQLExecute` is `HY010`), and later pages use the existing `fetch` keyed by
  `(connection_id, statement_id)`. A sidecar rejection is mapped from the
  operation reply, an unexpected response is `HY000`, and a transport failure
  is `08S01` with the sidecar shut down. Each function's ANSI and wide forms
  install the same result set; see `docs/conformance-matrix.md` for the
  per-function column lists.
```

## `.claude/rules/wire-protocol.md` — paths

### Before (lines 1-14, verbatim)

```yaml
---
paths:
  - "proto/**"
  - "proto/**/*"
  - "sdk/src/ipc/**"
  - "sdk/src/ipc/**/*"
  - "sdk/src/sidecar.rs"
  - "crates/flex-odbc-proto/**"
  - "crates/flex-odbc-proto/**/*"
  - "samples/**"
  - "samples/**/*"
  - "test-harness/**"
  - "test-harness/**/*"
---
```

### After

```yaml
---
paths:
  - "proto/**"
  - "proto/**/*"
  - "sdk/src/ipc/**"
  - "sdk/src/ipc/**/*"
  - "sdk/src/sidecar.rs"
  - "crates/flex-odbc-proto/**"
  - "crates/flex-odbc-proto/**/*"
  - "crates/flex-odbc-server/**"
  - "crates/flex-odbc-server/**/*"
  - "samples/**"
  - "samples/**/*"
---
```

## New `.claude/rules/config.md` (verbatim)

```markdown
---
paths:
  - "sdk/src/config.rs"
  - "sdk/src/transport.rs"
  - "sdk/src/sidecar.rs"
  - "sdk/src/launcher.rs"
  - "sdk/src/setup_engine/**"
  - "sdk/src/setup_engine/**/*"
  - "sdk/src/ipc/**"
  - "sdk/src/ipc/**/*"
  - "docs/test-specs/phase-6/**"
  - "docs/test-specs/phase-6/**/*"
  - "docs/test-specs/phase-7/**"
  - "docs/test-specs/phase-7/**/*"
---

## Configuration and lifecycle

- Discovery: the resolved `HKLM\SOFTWARE\ODBC\ODBCINST.INI\<driver>` key is the
  only source. There is no `driver.properties` and no `FLEX_ODBC_CONFIG`. A
  test/deployment override, `FLEX_ODBC_ODBCINST_ROOT`, names a registry path
  relative to `HKCU`; production never sets it. The process CWD is never
  searched.
- Discovery yields a TLS gRPC client configuration: `ProtocolType=protobuf`
  (case-insensitive) and `TransportEndpoint=https://host[:port]` are required,
  with optional `TransportTls*` material and `TransportTokenFile` (the only
  token source). Server trust comes from the Windows system store. Stale
  pipe-era values, including `TransportType`, `SidecarCommand`, `IpcMode`, and
  `IpcTimeoutMs`, are ignored. A missing or unusable configuration allocates a
  host-only environment reporting `IM002`/`IM001` (ADR 0007; see also ADR 0002
  §7).
- `SQLAllocHandle(ENV)` opens the channel and runs `hello`/`alloc_env`.
  `SQLDisconnect` leaves the channel up. `SQLFreeHandle(DBC)` sends
  `free_connect`. `SQLFreeHandle(ENV)` sends `free_env` and closes the channel.
- Follow-ups: Linux/unixODBC (#4) and async execution (out of scope).
```

## Path isolation after the split

ODBC `paths:` name the specific `sdk/src/odbc/ffi/` and
`sdk/src/odbc/handles/` files each rule governs. `odbc-strings-wide.md` stays
on the character-bearing FFI files plus specs and captures.

Wire files isolate proto domains where possible: `wire-protocol.md` owns
`driver.proto`/`service.proto`/`env.proto`/`connection.proto` and
`sdk/src/ipc/**`; `wire-capabilities.md` owns `auth.proto`;
`wire-results.md` owns `result.proto`/`page.proto`/`row.proto`/
`diagnostic.proto`/`statement.proto`. Overlap is intentional for
`sdk/src/sidecar.rs`, `crates/flex-odbc-server/**`, and `samples/**`: those
implement the envelope, capabilities, and result decoding together.
`proto/driver.proto` and `proto/connection.proto` are shared by
`wire-protocol.md` and `wire-capabilities.md` because the hello bits and the
connection handshake live on the envelope.

## Existing drafts targeting the old rule files

The ten drafts listed in the 2026-12-18 proposal were already applied on
2026-12-20. Six later drafts still targeted the deleted files and were
rebased onto the split names on 2026-12-25:

- `bulk-operations-wire-rule.md` → `wire-protocol.md`, `wire-capabilities.md`
- `get-info-advertisement-rule.md` → `wire-capabilities.md`, `odbc-info.md`
- `host-local-07002-rule.md` → `odbc-execute.md`, `wire-protocol.md`
- `static-cursor-self-update-detection-rules.md` → `odbc-cursor.md`,
  `odbc-fetch.md`, `odbc-info.md`, `wire-results.md`
- `txn-capable-forwarding-rule.md` → `wire-capabilities.md`, `odbc-info.md`
- `type-info-request-rule.md` → `wire-protocol.md`, `wire-capabilities.md`,
  `odbc-info.md`

## Verification

The applied split keeps every original rule line. Each rule file is under
15 KB. `test-harness/**` loads only `test-harness.md`. `sdk/abi-tests/**` is
on the ODBC strings rule, and `crates/flex-odbc-server/**` is on the wire
rules.
