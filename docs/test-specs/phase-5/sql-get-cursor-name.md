# SQLGetCursorName (Phase 5)

## Reference
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetcursorname-function?view=sql-server-ver17

## Reference digest
Verbatim from the page above. Do not paraphrase.

### Syntax
```cpp
SQLRETURN SQLGetCursorName(  
     SQLHSTMT        StatementHandle,  
     SQLCHAR *       CursorName,  
     SQLSMALLINT     BufferLength,  
     SQLSMALLINT *   NameLengthPtr);  
```

### Arguments
*StatementHandle* [Input] Statement handle.

*CursorName* [Output] Pointer to a buffer in which to return the cursor name.

If *CursorName* is NULL, *NameLengthPtr* will still return the total number of
characters (excluding the null-termination character for character data)
available to return in the buffer pointed to by *CursorName*.

*BufferLength* [Input] Length of \**CursorName*, in characters.

*NameLengthPtr* [Output] Pointer to memory in which to return the total number
of characters (excluding the null-termination character) available to return in
\**CursorName*. If the number of characters available to return is greater than
or equal to *BufferLength*, the cursor name in \**CursorName* is truncated to
*BufferLength* minus the length of a null-termination character.

### Returns
SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_ERROR, or SQL_INVALID_HANDLE.

### SQLSTATE
When **SQLGetCursorName** returns either SQL_ERROR or SQL_SUCCESS_WITH_INFO, an
associated SQLSTATE value can be obtained by calling **SQLGetDiagRec** with a
*HandleType* of SQL_HANDLE_STMT and a *Handle* of *StatementHandle*. The return
code associated with each SQLSTATE value is SQL_ERROR, unless noted otherwise.

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01000 | General warning | Driver-specific informational message. (Function returns SQL_SUCCESS_WITH_INFO.) |
| 01004 | String data, right truncated | The buffer \**CursorName* was not large enough to return the entire cursor name, so the cursor name was truncated. The length of the untruncated cursor name is returned in \**NameLengthPtr*. (Function returns SQL_SUCCESS_WITH_INFO.) |
| HY000 | General error | An error occurred for which there was no specific SQLSTATE and for which no implementation-specific SQLSTATE was defined. The error message returned by **SQLGetDiagRec** in the *\*MessageText* buffer describes the error and its cause. |
| HY001 | Memory allocation error | The driver was unable to allocate memory required to support execution or completion of the function. |
| HY010 | Function sequence error | (DM) An asynchronously executing function was called for the connection handle that is associated with the *StatementHandle*. This asynchronous function was still executing when the **SQLGetCursorName** function was called. (DM) **SQLExecute**, **SQLExecDirect**, or **SQLMoreResults** was called for the *StatementHandle* and returned SQL_PARAM_DATA_AVAILABLE. This function was called before data was retrieved for all streamed parameters. (DM) An asynchronously executing function was called for the *StatementHandle* and was still executing when this function was called. (DM) **SQLExecute**, **SQLExecDirect**, **SQLBulkOperations**, or **SQLSetPos** was called for the *StatementHandle* and returned SQL_NEED_DATA. This function was called before data was sent for all data-at-execution parameters or columns. |
| HY013 | Memory management error | The function call could not be processed because the underlying memory objects could not be accessed, possibly because of low memory conditions. |
| HY015 | No cursor name available | (DM) The driver was an ODBC 2*.x* driver, there was no open cursor on the statement, and no cursor name had been set with **SQLSetCursorName**. |
| HY090 | Invalid string or buffer length | (DM) The value specified in the argument *BufferLength* was less than 0. |
| HY117 | Connection is suspended due to unknown transaction state. Only disconnect and read-only functions are allowed. | (DM) For more information about suspended state, see SQLEndTran Function. |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. The connection timeout period is set through **SQLSetConnectAttr**, SQL_ATTR_CONNECTION_TIMEOUT. |
| IM001 | Driver does not support this function | (DM) The driver associated with the *StatementHandle* does not support the function. |

### Comments
Cursor names are used only in positioned update and delete statements (for
example, **UPDATE***table-name* ...**WHERE CURRENT OF***cursor-name*). For more
information, see Positioned Update and Delete Statements. If the application does
not call **SQLSetCursorName** to define a cursor name, the driver generates a
name. This name begins with the letters SQL_CUR.

Note

In ODBC 2*.x*, when there was no open cursor and no name had been set by a call
to **SQLSetCursorName**, a call to **SQLGetCursorName** returned SQLSTATE HY015
(No cursor name available). In ODBC 3*.x*, this is no longer true; regardless of
when **SQLGetCursorName** is called, the driver returns the cursor name.

**SQLGetCursorName** returns the name of a cursor whether or not the name was
created explicitly or implicitly. A cursor name is implicitly generated if
**SQLSetCursorName** is not called. **SQLSetCursorName** can be called to rename
a cursor on a statement as long as the cursor is in an allocated or prepared
state.

A cursor name that is set either explicitly or implicitly remains set until the
*StatementHandle* with which it is associated is dropped, using
**SQLFreeHandle** with a *HandleType* of SQL_HANDLE_STMT.

## Captured driver-defined rules
SQL Server ODBC driver 10.00.26100 (SQLSRV32.DLL), DBMS 16.00.4245, database
`flex_odbc_test`, ODBC 3 mode. Captured through the Windows Driver Manager, as an
application sees the call.

- **Round-trip:** a name set with `SQLSetCursorName` (SQL_NTS) reads back
  unchanged. `NameLengthPtr` is the character count (14 for `read_back_name`).
  Renaming replaces the name.
- **Lifetime:** the name survives `SQLPrepare`, `SQLExecDirect`, `SQLFetch`,
  `SQLCloseCursor`, and `SQLFreeStmt(SQL_CLOSE)`; only `SQLFreeHandle` releases
  it, matching the Comments.
- **ODBC 3.x always returns a name:** with an open unfetched cursor and after a
  fetch the call succeeds; the captured driver never returns `HY015`.
- **Truncation:** buffer lengths 4, 1, and 0 return
  `SQL_SUCCESS_WITH_INFO`/`01004` with `NameLengthPtr` = 14 (untruncated) and
  the text `"rea"`, `""`, and `""`. `BufferLength` = 15 (name + terminator) is
  `SQL_SUCCESS` with the whole name. Zero is a truncation, not a success.
- **Null `CursorName`:** `SQL_SUCCESS` with no text and `NameLengthPtr` = 14;
  the buffer length is irrelevant. This is reference-defined and portable.
- **Generated default:** with no `SQLSetCursorName` the driver returns e.g.
  `SQL_CURCD42A2F0`, 15 characters, beginning `SQL_CUR`, in the allocated,
  prepared, and executed states. The value changes on every connection
  (address-derived), so the capture records only the return code; the host must
  generate its own `SQL_CUR`-prefixed name. (The SQLSetCursorName page adds that
  a generated name does not exceed 18 characters; the observation is consistent.)
- **After disconnect:** `SQL_INVALID_HANDLE` (origin `dm`), matching the D1
  statement invalidation and the `close_cursor_after_disconnect` capture.
- **Invalid handles:** a null statement handle and a stale (freed) handle are
  `SQL_INVALID_HANDLE` (DM-screened).
- **Invalid buffer lengths:** `BufferLength` -1 and `SQL_NTS` (-3) are
  `SQL_ERROR`/`HY090` with the Driver Manager's "Invalid string or buffer
  length" message; the reference marks this (DM), so both are reference-only.
- **Name length:** `NameLengthPtr` counts characters, not bytes; the ANSI name
  is encoded in the active code page. The captured explicit names are ASCII.
- **Active code page (capture environment):** the client's `GetACP()` is 1252
  (en-US, single-byte) and both the server and the `flex_odbc_test` database
  collation are `SQL_Latin1_General_CP1_CI_AS` (CP1252, single-byte). The ANSI
  entrypoint therefore cannot receive or return a multibyte (DBCS) name here,
  so the truncation rule below is oracle-backed for single-byte text only; a
  multibyte `BufferLength - 1` boundary that straddles an encoded character
  stays uncaptured.

### Capture check
Checked with a probe built against the same ODBC connection the baseline tool
uses. `GetACP()` (not the .NET `Encoding.Default`, which is UTF-8 on .NET 10)
is 1252; the only installed SQL Server driver is the legacy `SQL Server`
(SQLSRV32), `SERVERPROPERTY('Collation')` and
`DATABASEPROPERTYEX('flex_odbc_test','Collation')` are both
`SQL_Latin1_General_CP1_CI_AS`, and the container sets no `MSSQL_COLLATION`.
The reference's character wording and the host's byte-capacity rule coincide
in every captured call, so no baseline scenario was added merely to record
single-byte non-ASCII text; the multibyte scenario below waits for a
DBCS-capable client.

## Scenarios
- `get_cursor_name_after_set` - a name set with `SQLSetCursorName` (SQL_NTS) reads back unchanged with `NameLengthPtr` 14.
- `get_cursor_name_after_rename` - renaming replaces the name, so the read-back returns the second name.
- `get_cursor_name_prepared_after_set` - the name survives `SQLPrepare` and reads back on the prepared statement.
- `get_cursor_name_after_execute` - an open unfetched cursor still returns the name (ODBC 3.x, no `HY015`).
- `get_cursor_name_after_fetch` - a positioned row still reports the name.
- `get_cursor_name_after_close_cursor` - `SQLCloseCursor` leaves the name set.
- `get_cursor_name_after_free_stmt_close` - `SQLFreeStmt(SQL_CLOSE)` leaves the name set.
- `get_cursor_name_truncated` - `BufferLength` 4 truncates to `"rea"` with `01004` and reports 14.
- `get_cursor_name_buffer_length_one` - `BufferLength` 1 holds only the terminator and reports `01004` with 14.
- `get_cursor_name_exact_fit` - `BufferLength` = name + terminator is not a truncation.
- `get_cursor_name_zero_buffer_length` - `BufferLength` 0 writes no text and reports `01004` with 14.
- `get_cursor_name_null_buffer` - a null `CursorName` returns the length but no text.
- `get_cursor_name_default_allocated` - an allocated statement with no set name returns a generated `SQL_CUR` name.
- `get_cursor_name_default_prepared` - a prepared statement with no set name also returns a generated default.
- `get_cursor_name_default_after_execute` - a name is generated on execution and still returned with an open cursor.
- `get_cursor_name_after_disconnect` - `SQLDisconnect` invalidates the statement; the call is `SQL_INVALID_HANDLE`.
- `get_cursor_name_null_handle` - a null statement handle is `SQL_INVALID_HANDLE` (DM-screened).
- `get_cursor_name_after_free` - a stale statement handle is `SQL_INVALID_HANDLE` (DM-screened).
- `get_cursor_name_negative_buffer_length` - `BufferLength` -1 is `HY090` (DM-screened).
- `get_cursor_name_sql_nts_buffer_length` - `BufferLength` `SQL_NTS` (-3) is `HY090` (DM-screened).
- `get_cursor_name_ansi_multibyte_truncation` - planned, **not captured**: a name `"ab"` + one DBCS character + `"cd"` read back with `BufferLength` 4, whose 3-byte capacity straddles the encoded character; it distinguishes whole-character byte truncation (text `"ab"`, `NameLengthPtr` 5) from the reference's `BufferLength - 1` character count (text three characters). Blocked: no DBCS client code page in this environment (see Capture check and Conflicts / pending).

## Expected outcomes
| Call | Return | SQLSTATE | Match |
| --- | --- | --- | --- |
| `get_cursor_name_after_set` / `after_rename` / `prepared_after_set` | SQL_SUCCESS | - | return, result |
| `get_cursor_name_after_execute` / `after_fetch` | SQL_SUCCESS | - | return, result |
| `get_cursor_name_after_close_cursor` / `after_free_stmt_close` | SQL_SUCCESS | - | return, result |
| `get_cursor_name_exact_fit` | SQL_SUCCESS | - | return, result |
| `get_cursor_name_truncated` | SQL_SUCCESS_WITH_INFO | 01004 | return, sql_state, result |
| `get_cursor_name_buffer_length_one` | SQL_SUCCESS_WITH_INFO | 01004 | return, sql_state, result |
| `get_cursor_name_zero_buffer_length` | SQL_SUCCESS_WITH_INFO | 01004 | return, sql_state, result |
| `get_cursor_name_null_buffer` | SQL_SUCCESS | - | return, result |
| `get_cursor_name_default_allocated` / `default_prepared` / `default_after_execute` | SQL_SUCCESS | - | return |
| `get_cursor_name_after_disconnect` | SQL_INVALID_HANDLE | - | return, sql_state |
| `get_cursor_name_null_handle` / `after_free` | SQL_INVALID_HANDLE | - | return |
| `get_cursor_name_negative_buffer_length` | SQL_ERROR | HY090 (DM) | return, sql_state |
| `get_cursor_name_sql_nts_buffer_length` | SQL_ERROR | HY090 (DM) | return, sql_state |
| `get_cursor_name_ansi_multibyte_truncation` | (not captured — capture blocker; expected `SQL_SUCCESS_WITH_INFO`/`01004`) | 01004 | return, sql_state, result |

## Replay plan
- `DriverApi` methods needed: add
  `get_cursor_name(&self, stmt: SQLHSTMT, buffer_length: SQLSMALLINT,
  null_name: bool) -> (SQLRETURN, Option<String>, SQLSMALLINT)` — the return
  code, the decoded text (`None` for a null `CursorName`), and the untruncated
  `NameLengthPtr`, mirroring `describe_col`'s shape.
- Call decoding: the handle is `"stmt"` / `"null"`; `args.bufferLength` is the
  captured `BufferLength`; `args.cursorName == "null"` passes a null pointer.
  The runner allocates `max(BufferLength, 1)` bytes, passes `BufferLength`
  unchanged, and reads at most `min(NameLengthPtr, BufferLength - 1)` characters.
- Replay test location and scenario filter:
  `test-harness/src/function_baseline_replay.rs` (`--replay`), filtering the 16
  `flex`/`portable` scenarios below.
- Registry: `"SQLGetCursorName"` is added to `KNOWN_CALLS` in this fixture
  commit and deliberately **not** to `SUPPORTED_CALLS` (D2: the fixture adds no
  replay assertion). When the entrypoint lands, add it to `SUPPORTED_CALLS` with
  an `execute_step` arm.
- `PENDING_REPLAY` entries this spec adds or removes: none. The 16 portable
  scenarios are auto-pending on the missing replay mapping.
- Golden list: when the mapping lands and the 16 scenarios go green, add them to
  `replayable_scenarios_are_the_expected_set`; that test deliberately fails
  until the new replayable set is acknowledged.
- Assertions: `step_matches`. `match` includes `result` only for an explicitly
  set name (and for the null-buffer length); the generated-default scenarios
  match `return` only, because the generated text is unstable across captures.
- Scenario outcomes: 16 flex/portable auto-pending (`after_set`,
  `after_rename`, `prepared_after_set`, `after_execute`, `after_fetch`,
  `after_close_cursor`, `after_free_stmt_close`, `truncated`,
  `buffer_length_one`, `exact_fit`, `zero_buffer_length`, `null_buffer`,
  `default_allocated`, `default_prepared`, `default_after_execute`,
  `after_disconnect`); 4 flex/dm reference-only (`null_handle`, `after_free`,
  `negative_buffer_length`, `sql_nts_buffer_length`).
- Multibyte ANSI truncation (blocked): no fixture scenario was added, so the
  golden set and `PENDING_REPLAY` are unchanged. When a DBCS-capable client
  captures `get_cursor_name_ansi_multibyte_truncation`, classify it
  `flex`/`portable`, but do not expect the current mapping to replay it
  unchanged: `SQLSetCursorName` encodes `args.cursorName` with
  `str::as_bytes()` (UTF-8) while the host decodes ANSI with CP_ACP, and
  `SQLGetCursorName` decodes the result with `decode_ansi`; a non-ASCII name
  needs the harness to encode the captured text in CP_ACP first. If it then
  replays green, add it to `replayable_scenarios_are_the_expected_set`;
  otherwise record a real capture/host deviation. It must not be added as a
  `PENDING_REPLAY` entry before a capture exists, because that would invent its
  expectation.

## Conflicts / pending
- No reference/capture conflict. The zero `BufferLength` capture is consistent
  with the reference's "truncated to *BufferLength* minus the length of a
  null-termination character": no text fits, so the result is `01004` with an
  empty name and the untruncated length.
- The generated default name is driver-specific and changes on every
  connection, so it cannot be part of the oracle. The host must implement the
  reference rule (a name beginning `SQL_CUR`; the SQLSetCursorName page bounds
  it at 18 characters); replay asserts only that the call succeeds.
- `get_cursor_name_after_disconnect` captures `SQL_INVALID_HANDLE` with origin
  `dm`, but is classified `flex`/`portable` because D1 makes it host behavior:
  a direct-FFI caller on an invalidated statement gets the same result. This
  mirrors the existing `close_cursor_after_disconnect` scenario.
- The `HY090` buffer-length cases carry the Driver Manager's message and are
  reference-only (`dm`); direct-FFI callers may differ.
- **Multibyte ANSI truncation is uncaptured — capture blocker.** The reference
  calls `BufferLength`/`NameLengthPtr` character counts; the ANSI ABI passes
  `SQLCHAR` bytes in the client's CP_ACP, and the host copies the longest
  whole-character ANSI prefix that fits `BufferLength - 1` bytes with `01004`
  when the encoded name does not fit. The two readings coincide for every
  ASCII capture. With `GetACP()` 1252 and a `SQL_Latin1_General_CP1_CI_AS`
  server/database, no multibyte name can cross the ANSI boundary. Changing the
  database collation alone does not help: the conversion uses the client's
  per-process CP_ACP. So the byte-boundary rule stays a task decision backed by
  unit tests, not a captured oracle, until a DBCS client runs the scenario.
- **Smallest viable enablement:** run the baseline tool on a client whose
  active code page is DBCS — for example a Windows VM with system locale
  Chinese (Simplified, CP936) and a `Chinese_PRC_CI_AS` database — and capture
  one scenario (`get_cursor_name_ansi_multibyte_truncation`, above). A
  per-process alternative is an application manifest `activeCodePage=65001`
  (UTF-8) on the capture tool, but that changes the code page for every ANSI
  scenario and needs its own tooling review; it was not done in this
  capture-only task.
- **Deferred wording for the architect (not applied here):** replace the
  2026-12-05 "Multibyte ANSI cursor-name truncation is uncaptured — open"
  entry's evidence with this capture result — client `GetACP()` 1252, legacy
  SQLSRV32, server/database `SQL_Latin1_General_CP1_CI_AS`, no
  `MSSQL_COLLATION` — and keep it open, pointing at the DBCS-client scenario.
