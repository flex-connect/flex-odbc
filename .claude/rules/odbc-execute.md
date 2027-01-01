---
paths:
  - "sdk/src/odbc/ffi/statement/exec.rs"
  - "sdk/src/odbc/ffi/statement/mod.rs"
  - "sdk/src/odbc/ffi/allocation.rs"
  - "sdk/src/odbc/ffi/complete_async.rs"
  - "sdk/src/odbc/async_exec.rs"
  - "sdk/src/odbc/parameters.rs"
  - "sdk/src/odbc/response.rs"
  - "sdk/src/odbc/statement_text.rs"
  - "sdk/src/odbc/sql_normalize/**"
  - "sdk/src/odbc/sql_normalize/**/*"
  - "sdk/src/odbc/handles/statement.rs"
  - "sdk/src/odbc/handles/weak_restore_tests.rs"
  - "sdk/src/odbc/mod.rs"
  - "sdk/abi-tests/tests/statement_execution.rs"
  - "docs/test-specs/phase-0/**"
  - "docs/test-specs/phase-0/**/*"
  - "docs/test-specs/phase-2/**"
  - "docs/test-specs/phase-2/**/*"
  - "docs/test-specs/phase-3/**"
  - "docs/test-specs/phase-3/**/*"
  - "tools/sqlserver-baseline/Scenarios/StatementScenarios.cs"
  - "tools/sqlserver-baseline/Scenarios/PrepareScenarios.cs"
  - "tools/sqlserver-baseline/Scenarios/ExecuteScenarios.cs"
---

## ODBC statement execution

- `SQLExecDirect` validates the text pointer and length before the round trip:
  a null `StatementText` is `HY009`, and a `TextLength` that is zero or negative
  other than `SQL_NTS` is `HY090` (the length is `SQLINTEGER`, so lengths above
  `i16::MAX` are valid). The request carries the query, `max_rows =
  PAGE_SIZE`, and the current APD bindings as `repeated Parameter`; a
  fewer-bound-than-markers count mismatch is `SQL_ERROR`/`07002` before any
  round trip (markers are counted in the normalized query with the
  same scan as `SQLNumParams`, and every distinct APD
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
  `SQLFreeStmt(SQL_CLOSE)` discard the remaining sets through `free_cursor`.
  With streamed outputs, a pending phase becomes active after the batch drains
  and returns `SQL_PARAM_DATA_AVAILABLE`; during an active streamed phase
  `SQLMoreResults` advances parameter-array sets host-locally, discards the
  remaining streamed outputs at the end, and reports `SQL_NO_DATA`. A sidecar
  rejection is mapped through the reply, an unexpected reply is `HY000`, and a
  transport failure is `08S01` with the sidecar shut down; a stale or
  disconnected handle is `SQL_INVALID_HANDLE`.
- `SQLFreeStmt` validates the handle and connection state like `SQLExecDirect`
  (a stale handle or a disconnected connection is `SQL_INVALID_HANDLE`).
  `SQL_CLOSE` discards the buffered cursor so the next `SQLFetch` is `HY010`
  and succeeds even with no cursor; an open cursor sends `free_cursor` to
  release the sidecar state first, while the no-cursor path sends nothing;
  closing an executed prepared statement
  returns it to the prepared state with its query and IRD restored, while a
  directly executed statement becomes idle. During a streamed-output phase
  `SQL_CLOSE`, `SQL_DROP`, and `SQL_UNBIND` are allowed: `SQL_CLOSE` and
  `SQL_DROP` discard pending outputs (`SQL_CLOSE` still succeeds), `SQL_UNBIND`
  leaves the phase active, and `SQL_RESET_PARAMS` is `HY010`. `SQL_UNBIND`
  succeeds with nothing bound; `SQL_RESET_PARAMS` clears every APD parameter
  binding and resets the APD's `SQL_DESC_COUNT` to 0; an unknown option is
  `SQL_ERROR`/`HY092`.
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
  which succeeds), including in the prepared state; during a streamed-output
  phase it is allowed and discards pending outputs, returning its normal code
  (`SQL_SUCCESS` with an open cursor, otherwise `24000`); a stale handle or a
  disconnected connection is `SQL_INVALID_HANDLE`. Closing an executed prepared
  statement's cursor restores the prepared query and IRD, so a later
  `SQLExecute` re-runs it; a directly executed statement returns to idle and
  can still execute and open a new cursor.
- `SQLFreeHandle(SQL_HANDLE_STMT)` sends the same best-effort `free_stmt` with
  the connection and statement ids before the local free; the reply and any IPC
  error are ignored for the return code, but a failed notice records `08S01` on
  the environment handle (and logs to stderr). A statement in `SQL_NEED_DATA`
  is `SQL_ERROR`/`HY010` and stays valid so the sequence can continue or be
  cancelled; during a streamed-output phase the free is allowed and discards
  pending outputs.
- `SQLNumParams` is host-local and sends nothing to the sidecar. It is
  `SQL_ERROR`/`HY010` before a successful prepare; afterwards it reports the
  number of `?` markers in the prepared text, counted by
  `sdk/src/odbc/parameters.rs` with string literals, double-quoted
  identifiers, and `--`/`/* */` comments skipped (an unterminated construct
  swallows the rest of the text; `[` is ordinary text for every profile, so a
  `?` inside `[...]` counts). Bindings do not change the reported count. A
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
- `SQLNativeSql` and `SQLNativeSqlW` are host-local: they return the
  dialect-neutral normalized text the host would put on the wire (ADR 0043),
  not the input unchanged for a recognized ODBC escape. Validation order:
  handle (`SQL_INVALID_HANDLE`), open connection
  (`08003`), then arguments (null input `HY009`, negative `TextLength1` other
  than `SQL_NTS` `HY090`, negative `BufferLength` only with a non-null
  `OutStatementText` `HY090`). `SQL_NTS` uses the NUL-terminated length and an
  explicit non-negative `TextLength1` selects that prefix. ANSI input is
  decoded strictly from the active code page (`MB_ERR_INVALID_CHARS`); invalid
  input is `SQL_ERROR`/`22018` and writes neither `OutStatementText` nor
  `TextLength2Ptr`; the normalized text is re-encoded to the active code page.
  `SQLNativeSqlW` normalizes the `SQLWCHAR` units directly and preserves lone
  surrogates. A null `OutStatementText` writes no text and succeeds; otherwise
  at most `BufferLength - 1` bytes (ANSI) or units (wide) plus a NUL are
  copied, `TextLength2Ptr` is the untruncated byte/unit count (reported even
  for a null output or zero `BufferLength`), and a buffer too small for the
  text plus terminator warns `01004`. The wide form truncates at a unit
  boundary and can split a surrogate pair.
- To add an entrypoint: implement it in `ffi/` under `guard_with_handle`,
  validate the handle, add proto messages and dispatch if it crosses the
  process boundary, then add one line to `sdk/abi-tests/exported-symbols.txt`,
  update `scripts/test.ps1` when the tier list changes, and update the docs.
