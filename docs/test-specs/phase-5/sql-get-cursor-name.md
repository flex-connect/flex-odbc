# SQLGetCursorName (Phase 5)

## Reference
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetcursorname-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlsetcursorname-function?view=sql-server-ver17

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
The original ANSI scenarios were captured with the SQL Server ODBC driver
10.00.26100 (SQLSRV32.DLL). `get_cursor_name_ansi_multibyte_truncation` was
captured with ODBC Driver 18 for SQL Server 18.07.0001 (`msodbcsql18.dll`), DBMS
16.00.4245, database `flex_odbc_test`, ODBC 3 mode, through the Windows Driver
Manager as an application sees the call. The capture tool embeds `app.manifest`
with `<activeCodePage>UTF-8</activeCodePage>`, so its `capturedWith` header
records the most recent environment (`msodbcsql18.dll` 18.07.0001,
`activeCodePage` 65001).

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
- **Name length:** `NameLengthPtr` counts characters, not bytes (`5` for
  `"ab中cd"`). The ANSI name is encoded in the active code page. Earlier
  captures ran under CP1252 with ASCII names only; the multibyte scenario runs
  under CP_ACP 65001, where `"ab中cd"` is 7 ANSI bytes.
- **Multibyte truncation:** under the UTF-8 manifest (CP_ACP 65001), a name
  `"ab中cd"` (5 characters, 7 UTF-8 bytes: `ab` + 3-byte `中` + `cd`) read back
  with `BufferLength` 4 returns `SQL_SUCCESS_WITH_INFO`/`01004`, text `"ab"`,
  and `NameLengthPtr` 5. The 3-byte character does not fit the 3-byte text
  capacity (`BufferLength - 1` bytes), so truncation stops at the
  whole-character boundary while `NameLengthPtr` reports the untruncated
  character count. This backs the host's whole-character byte-truncation rule.
  A feasibility probe also saw Driver Manager behavior at `BufferLength` 5
  (splits the 3-byte UTF-8 sequence), 6, and 7 (`SQL_SUCCESS` with a partial
  name); those lengths are DM-owned and are not captured or replayed.
- **Active code page (capture environment):** the capture tool embeds
  `app.manifest` (`<activeCodePage>UTF-8</activeCodePage>`), so the tool
  process's `GetACP()` is 65001 and the ANSI ODBC entrypoints pass and return
  UTF-8 bytes in `CP_ACP`. The server and `flex_odbc_test` database collation
  remain `SQL_Latin1_General_CP1_CI_AS`; the client-side `CP_ACP` governs the
  ANSI conversion. Earlier captures recorded `GetACP()` 1252 under the legacy
  driver.

### Capture check
The manifest-selected code page was probed with a .NET test application:
`Encoding.GetEncoding(0).CodePage` and `GetACP()` were 65001, and the baseline
tool's `capturedWith.activeCodePage` records 65001. The tool detects ODBC
Driver 18 for SQL Server (`msodbcsql18.dll` 18.07.0001), DBMS 16.00.4245,
database `flex_odbc_test`. The earlier 2026-12-11 attempt ran under the legacy
SQL Server driver with `GetACP()` 1252 and the same
`SQL_Latin1_General_CP1_CI_AS` server/database, which could not carry a
multibyte name across the ANSI boundary; the manifest setting is
process-scoped and does not change the server collation.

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
- `get_cursor_name_ansi_multibyte_truncation` - under the UTF-8 manifest (CP_ACP 65001), a name `"ab中cd"` read back with `BufferLength` 4 truncates at the whole-character byte boundary to `"ab"` with `NameLengthPtr` 5 and `01004`.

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
| `get_cursor_name_ansi_multibyte_truncation` | SQL_SUCCESS_WITH_INFO | 01004 | return, sql_state, result |

## Replay plan
- `DriverApi` methods used: `set_cursor_name` and
  `get_cursor_name(&self, stmt: SQLHSTMT, buffer_length: SQLSMALLINT,
  null_name: bool) -> (SQLRETURN, Option<String>, SQLSMALLINT)` — the return
  code, the decoded text (`None` for a null `CursorName`), and the untruncated
  `NameLengthPtr`.
- Call decoding: the handle is `"stmt"` / `"null"`; `args.bufferLength` is the
  captured `BufferLength`; `args.cursorName == "null"` passes a null pointer.
  The runner allocates `max(BufferLength, 1)` bytes, passes `BufferLength`
  unchanged, and reads at most `BufferLength - 1` bytes, stopping at the NUL
  terminator (the buffer is bytes; `NameLengthPtr` is a character count and is
  not a byte bound).
- Replay test location and scenario filter:
  `test-harness/src/function_baseline_replay.rs` (`--replay`), filtering the 17
  `flex`/`portable` scenarios below.
- Registry: `"SQLSetCursorName"` and `"SQLGetCursorName"` are in `KNOWN_CALLS`
  and `SUPPORTED_CALLS` with `execute_step` arms.
- `PENDING_REPLAY` entries this spec adds or removes: none.
- Golden list: the 16 existing `flex`/`portable` scenarios are in
  `replayable_scenarios_are_the_expected_set`. The coder adds
  `get_cursor_name_ansi_multibyte_truncation` to that list when the harness fix
  lands; it is expected to replay green. The fix has two parts: the
  `SQLSetCursorName` mapping must encode `args.cursorName` with
  `crate::encode_ansi(text)` (CP_ACP, not `text.as_bytes()`), and the
  `flex-odbc-test-harness` CLI binary must embed an application manifest with
  `<activeCodePage>UTF-8</activeCodePage>` so the replay process runs with
  CP_ACP 65001, matching the capture. If the fix reveals a real capture/host
  deviation, record it in `docs/archive/deferred.md` and move the scenario to
  `PENDING_REPLAY` instead.
- Assertions: `step_matches`. `match` includes `result` only for an explicitly
  set name (and for the null-buffer length); the generated-default scenarios
  match `return` only, because the generated text is unstable across captures.
  The multibyte scenario matches `return`, `sql_state`, and `result` (text
  `"ab"`, `nameLength` 5).
- Scenario outcomes: 17 flex/portable — the 16 existing scenarios (`after_set`,
  `after_rename`, `prepared_after_set`, `after_execute`, `after_fetch`,
  `after_close_cursor`, `after_free_stmt_close`, `truncated`,
  `buffer_length_one`, `exact_fit`, `zero_buffer_length`, `null_buffer`,
  `default_allocated`, `default_prepared`, `default_after_execute`,
  `after_disconnect`) are in the golden list, and
  `get_cursor_name_ansi_multibyte_truncation` joins the golden list after the
  coder's CP_ACP encoding and CLI manifest fix (no `PENDING_REPLAY` entry); 4
  flex/dm reference-only (`null_handle`, `after_free`,
  `negative_buffer_length`, `sql_nts_buffer_length`).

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
- **Multibyte ANSI truncation (resolved by capture).** The reference calls
  `BufferLength`/`NameLengthPtr` character counts; the ANSI ABI passes
  `SQLCHAR` bytes in the client's `CP_ACP`. With the tool's UTF-8 manifest
  (`GetACP()` 65001), `"ab中cd"` read with `BufferLength` 4 captures
  `SQL_SUCCESS_WITH_INFO`/`01004`, text `"ab"`, `NameLengthPtr` 5, which backs
  the host's whole-character byte-truncation rule. The earlier blocker
  (client `GetACP()` 1252, legacy SQLSRV32) is removed. The Driver Manager
  behavior at `BufferLength` 5/6/7 is a DM quirk and is not captured.
- **Deferred entry:** `DEF-2026-12-05-multibyte-ansi-cursor-name-truncation-is`
  is resolved by this capture (archive updated; removed from
  `docs/archive/deferred/open.md`).
- **Pending replay dependency:** `get_cursor_name_ansi_multibyte_truncation`
  expects the coder's harness CP_ACP encoding fix and UTF-8 manifest in the
  harness CLI (see Replay plan); it is not a `PENDING_REPLAY` deviation.
