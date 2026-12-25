---
paths:
  - "sdk/src/odbc/ffi/statement/**"
  - "sdk/src/odbc/ffi/statement/**/*"
  - "sdk/src/odbc/ffi/cancel.rs"
  - "sdk/src/odbc/ffi/allocation.rs"
  - "sdk/src/odbc/ffi/connection.rs"
  - "sdk/src/odbc/ffi/env.rs"
  - "sdk/src/odbc/handles/**"
  - "sdk/src/odbc/handles/**/*"
  - "sdk/src/odbc/response.rs"
  - "sdk/src/odbc/connect.rs"
  - "sdk/src/odbc/mod.rs"
  - "sdk/abi-tests/tests/statement_execution.rs"
  - "sdk/abi-tests/tests/connect.rs"
  - "docs/test-specs/**"
  - "docs/test-specs/**/*"
  - "tools/sqlserver-baseline/**"
  - "tools/sqlserver-baseline/**/*"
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
  and sends no request; a request that already finished is no longer in flight,
  so a cancel that loses the race is `SQL_SUCCESS`. A matching operation in
  flight when the sidecar did not advertise `HelloResponse.supports_cancel` is
  `SQL_ERROR`/`HYC00`, also with no request. With support, a matching cancel
  sends `CancelRequest` out of band (not behind the data round-trip slot), waits
  for `CancelResponse` under the target operation's deadline, and reports
  `SQL_SUCCESS` when the reply's `success` is true; a transport failure or
  missed acknowledgement is `SQL_ERROR`/`08001`, and the transport abandons the
  in-flight calls while the session stays usable. At most one cancel is
  outstanding: a concurrent cancel that cannot take the control slot is an
  advisory `SQL_SUCCESS` with no request. A request still queued for the data
  slot is tripped in place, so the original call returns `SQL_ERROR`/`HY008`
  without writing its frame. A statement cancel sends the request when support
  is advertised; the server answers the in-flight call with `HY008`, and a
  backend that cannot interrupt keeps running and its late result is discarded
  (ADR 0002 §5). It still returns `HYC00` when the sidecar lacks support and a
  statement operation is in flight. A statement cancel with no request in
  flight ends an open `SQL_NEED_DATA` sequence in the host and returns
  `SQL_SUCCESS`; the cancel leaves the original operation's diagnostic records
  in place (it resets only the `SQL_DIAG_ROW_COUNT` header), and the original
  operation owns any `HY008` record.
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
  returns `SQL_INVALID_HANDLE`. A statement in `SQL_NEED_DATA` on the
  connection is `SQL_ERROR`/`HY010` before any request. The `disconnect` notice
  is notification-only and never decides the host state: a sent or deferred
  notice tears the connection down locally and returns `SQL_SUCCESS`; a failed
  notice also tears down locally and returns `SQL_SUCCESS_WITH_INFO` with
  `01002` (the sidecar's own SQLSTATE is superseded by the warning); a missed
  `SQL_ATTR_CONNECTION_TIMEOUT` deadline is `SQL_ERROR`/`HYT01` and keeps the
  connection active with its children for a retry.
- `SQLExecDirect` validates the text pointer and length before the round trip:
  a null `StatementText` is `HY009`, and a `TextLength` that is zero or negative
  other than `SQL_NTS` is `HY090` (the length is `SQLINTEGER`, so lengths above
  `i16::MAX` are valid). The request carries the query, `max_rows =
  PAGE_SIZE`, and the current APD bindings as `repeated Parameter`; a
  fewer-bound-than-markers count mismatch is `SQL_ERROR`/`07002` before any
  round trip (markers are counted in the normalized query with the
  connection's `ScanRules`, like `SQLNumParams`, and every distinct APD
  parameter number counts — input, input/output, output-only, and
  data-at-execution bindings; an output-only binding occupies a marker
  position, and a DAE binding counts as bound, so 1 marker + 1 DAE binding
  still returns `SQL_NEED_DATA` while 2 markers + 1 DAE binding is `07002`
  before the DAE sequence starts; a parameter array writes processed count 0
  and no status entries). The host does not implement the greater-than
  direction, numbering/order alignment, or contiguity checks; those stay
  sidecar-owned, and an output-only binding on a marker-free query still
  succeeds; a bound C
  value that cannot be converted to its SQL type fails before the round trip:
  `HYC00` for a defined conversion this driver does not implement yet
  (`SQL_C_DEFAULT` to any target, and a character, exact-numeric, or
  `SQL_C_NUMERIC` source to an interval target), `07006` for a pair with no
  defined conversion, `22018` for a non-numeric literal, `22001` for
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
  current APD bindings (empty when nothing is bound); the host enforces the
  same fewer-bound-than-markers `SQL_ERROR`/`07002` rule before the request,
  counting markers in the stored prepared query, and the host conversion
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
  error are ignored for the return code, but a failed notice records `08S01` on
  the environment handle (and logs to stderr). A statement in `SQL_NEED_DATA`
  is `SQL_ERROR`/`HY010` and stays valid so the sequence can continue or be
  cancelled.
