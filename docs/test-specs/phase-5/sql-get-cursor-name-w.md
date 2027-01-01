# SQLGetCursorNameW (Phase 5)

## Reference

- [SQLGetCursorName function](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetcursorname-function?view=sql-server-ver17)
  (fetched 2026-12-05; source of the Syntax, all four Arguments paragraphs,
  the Returns line, the complete Diagnostics/SQLSTATE table, and the Comments)
- [Unicode Function Arguments](https://learn.microsoft.com/en-us/sql/odbc/reference/develop-app/unicode-function-arguments?view=sql-server-ver17)
  (fetched 2026-12-05; source of the W-form unit rule and the statement that
  `SQLGetCursorName` has ANSI and Unicode versions)

The SQL Server driver's ANSI form, `SQLGetCursorName`, is landed on `main`
(PR #121) with its fixture and capture; its spec is
`docs/test-specs/phase-5/sql-get-cursor-name.md`. This form is host-local and
sends nothing to the sidecar. It changes only the boundary: `CursorName` is
`SQLWCHAR *` (UTF-16LE) and `BufferLength`/`NameLengthPtr` count `SQLWCHAR`
(16-bit) units. Truncation follows the captured unit-boundary rule: copy at
most `BufferLength - 1` SQLWCHAR units of the stored name (a surrogate pair
straddling that boundary is split), NUL-terminate, return the untruncated unit
count in `NameLengthPtr`, and warn `01004` whenever the full name does not fit,
including `BufferLength` 0 and 1.

## Reference digest

Verbatim from the pages above. Do not paraphrase.

### Syntax

The function page documents the ANSI prototype once:

```cpp
SQLRETURN SQLGetCursorName(  
     SQLHSTMT        StatementHandle,  
     SQLCHAR *       CursorName,  
     SQLSMALLINT     BufferLength,  
     SQLSMALLINT *   NameLengthPtr);  
```

The Unicode Function Arguments page lists `SQLGetCursorName` among "the ODBC
API functions that support both Unicode (W) and ANSI (A) versions" and states:

> The Unicode functions are implemented as functions (with a suffix of *W*),
> not as macros. The ANSI functions (which can be called with or without a
> suffix of *A*) are identical to the current ODBC API functions.
>
> For Unicode functions that always return or take strings or length
> arguments, the arguments are passed as count-of-characters. ...
>
> Count-of-characters refers to the number of bytes (octets) for ANSI
> functions and the number of WCHAR (16-bit words) for UNICODE functions. In
> particular, a double-byte character sequence (DBCS) or a multibyte character
> sequence (MBCS) can be composed of multiple bytes. A UTF-16 Unicode
> character sequence can be composed of multiple WCHARs.

So the wide prototype is:

```cpp
SQLRETURN SQLGetCursorNameW(
     SQLHSTMT        StatementHandle,
     SQLWCHAR *      CursorName,
     SQLSMALLINT     BufferLength,
     SQLSMALLINT *   NameLengthPtr);
```

`BufferLength` and `NameLengthPtr` count `SQLWCHAR` (16-bit) units; a non-BMP
character is two units.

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

SQL\_SUCCESS, SQL\_SUCCESS\_WITH\_INFO, SQL\_ERROR, or SQL\_INVALID\_HANDLE.

### SQLSTATE

When **SQLGetCursorName** returns either SQL\_ERROR or SQL\_SUCCESS\_WITH\_INFO,
an associated SQLSTATE value can be obtained by calling **SQLGetDiagRec** with a
*HandleType* of SQL\_HANDLE\_STMT and a *Handle* of *StatementHandle*. The
following table lists the SQLSTATE values commonly returned by
**SQLGetCursorName** and explains each one in the context of this function; the
notation "(DM)" precedes the descriptions of SQLSTATEs returned by the Driver
Manager. The return code associated with each SQLSTATE value is SQL\_ERROR,
unless noted otherwise.

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01000 | General warning | Driver-specific informational message. (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
| 01004 | String data, right truncated | The buffer \**CursorName* was not large enough to return the entire cursor name, so the cursor name was truncated. The length of the untruncated cursor name is returned in \**NameLengthPtr*. (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
| HY000 | General error | An error occurred for which there was no specific SQLSTATE and for which no implementation-specific SQLSTATE was defined. The error message returned by **SQLGetDiagRec** in the *\*MessageText* buffer describes the error and its cause. |
| HY001 | Memory allocation error | The driver was unable to allocate memory required to support execution or completion of the function. |
| HY010 | Function sequence error | (DM) An asynchronously executing function was called for the connection handle that is associated with the *StatementHandle*. This asynchronous function was still executing when the **SQLGetCursorName** function was called. (DM) **SQLExecute**, **SQLExecDirect**, or **SQLMoreResults** was called for the *StatementHandle* and returned SQL\_PARAM\_DATA\_AVAILABLE. This function was called before data was retrieved for all streamed parameters. (DM) An asynchronously executing function was called for the *StatementHandle* and was still executing when this function was called. (DM) **SQLExecute**, **SQLExecDirect**, **SQLBulkOperations**, or **SQLSetPos** was called for the *StatementHandle* and returned SQL\_NEED\_DATA. This function was called before data was sent for all data-at-execution parameters or columns. |
| HY013 | Memory management error | The function call could not be processed because the underlying memory objects could not be accessed, possibly because of low memory conditions. |
| HY015 | No cursor name available | (DM) The driver was an ODBC 2\*.x\* driver, there was no open cursor on the statement, and no cursor name had been set with **SQLSetCursorName**. |
| HY090 | Invalid string or buffer length | (DM) The value specified in the argument *BufferLength* was less than 0. |
| HY117 | Connection is suspended due to unknown transaction state. Only disconnect and read-only functions are allowed. | (DM) For more information about suspended state, see SQLEndTran Function. |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. The connection timeout period is set through **SQLSetConnectAttr**, SQL\_ATTR\_CONNECTION\_TIMEOUT. |
| IM001 | Driver does not support this function | (DM) The driver associated with the *StatementHandle* does not support the function. |

### Comments

Cursor names are used only in positioned update and delete statements (for
example, **UPDATE***table-name* ...**WHERE CURRENT OF***cursor-name*). ... If the
application does not call **SQLSetCursorName** to define a cursor name, the
driver generates a name. This name begins with the letters SQL\_CUR.

Note

In ODBC 2\*.x\*, when there was no open cursor and no name had been set by a call
to **SQLSetCursorName**, a call to **SQLGetCursorName** returned SQLSTATE HY015
(No cursor name available). In ODBC 3\*.x\*, this is no longer true; regardless
of when **SQLGetCursorName** is called, the driver returns the cursor name.

**SQLGetCursorName** returns the name of a cursor whether or not the name was
created explicitly or implicitly. A cursor name is implicitly generated if
**SQLSetCursorName** is not called. **SQLSetCursorName** can be called to rename
a cursor on a statement as long as the cursor is in an allocated or prepared
state.

A cursor name that is set either explicitly or implicitly remains set until the
*StatementHandle* with which it is associated is dropped, using
**SQLFreeHandle** with a *HandleType* of SQL\_HANDLE\_STMT.

## Captured driver-defined rules

SQL Server ODBC driver 10.00.26100 (SQLSRV32.DLL), DBMS 16.00.4245, database
`flex_odbc_test`, ODBC 3 mode, captured through the Windows Driver Manager as
an application sees the wide call.

- **Round-trip:** a wide name set with `SQLSetCursorNameW` (SQL_NTS) reads back
  unchanged. `NameLengthPtr` is the SQLWCHAR unit count (14 for
  `read_back_name`). Renaming replaces the name.
- **Encoding:** a BMP non-ASCII name (`é_wïde`, 6 units) reads back unchanged,
  proving the buffer is UTF-16LE and the count is units, not bytes. Truncating
  it to `BufferLength` 3 keeps two units plus the NUL (`é_`, `01004`, length
  6), so the buffer is measured in units, not UTF-16 bytes.
- **Surrogate pairs:** a non-BMP name (`ab😀cd`, 6 units) reads back intact on
  an exact-fit read (`BufferLength` 7). The wide name maximum set earlier is
  128 SQLWCHAR units; the get path returns the stored name.
- **Lifetime:** the name survives `SQLPrepare`, `SQLExecDirect`, `SQLFetch`,
  `SQLCloseCursor`, and `SQLFreeStmt(SQL_CLOSE)`; only `SQLFreeHandle` releases
  it, matching the Comments.
- **ODBC 3.x always returns a name:** with an open unfetched cursor and after a
  fetch the call succeeds; the captured driver never returns `HY015`.
- **Truncation:** `BufferLength` 4, 1, and 0 return
  `SQL_SUCCESS_WITH_INFO`/`01004` with `NameLengthPtr` = 14 (untruncated) and
  the text `"rea"`, `""`, and `""`. `BufferLength` = 15 (name + terminator) is
  `SQL_SUCCESS` with the whole name. Zero is a truncation, not a success.
- **Surrogate-pair truncation:** `ab😀cd` (units 3-4 are the surrogate pair)
  with `BufferLength` 4 returns `01004`/`NameLengthPtr` 6 and writes `"ab"`
  plus the lone high surrogate. The driver truncates on the SQLWCHAR unit
  boundary and splits the straddling pair; the host mirrors this
  unit-boundary rule (see the intro and Conflicts). The lone surrogate decodes
  lossily to U+FFFD in the replay text.
- **Null `CursorName`:** `SQL_SUCCESS` with no text and `NameLengthPtr` = 14;
  the buffer length is irrelevant. This is reference-defined and portable.
- **Generated default:** with no `SQLSetCursorNameW` the driver returns a
  generated name beginning `SQL_CUR` in the allocated, prepared, and executed
  states. The value changes on every connection (address-derived), so the
  capture records only the return code; the host must generate its own
  `SQL_CUR`-prefixed name of at most 18 characters.
- **After disconnect:** `SQL_INVALID_HANDLE` (origin `dm`), matching the D1
  statement invalidation and the ANSI capture.
- **Invalid handles:** a null statement handle and a stale (freed) handle are
  `SQL_INVALID_HANDLE` (DM-screened).
- **Invalid buffer lengths:** `BufferLength` -1 and `SQL_NTS` (-3) are
  `SQL_ERROR`/`HY090` with the Driver Manager's "Invalid string or buffer
  length" message; the reference marks this (DM), so both are reference-only.
- **Name length:** `NameLengthPtr` counts SQLWCHAR units, not UTF-16 bytes.

## Scenarios

- `get_cursor_name_w_after_set` - a wide name set with `SQLSetCursorNameW` (SQL_NTS) reads back unchanged with `NameLengthPtr` 14 units.
- `get_cursor_name_w_after_rename` - renaming replaces the wide name, so the read-back returns the second name.
- `get_cursor_name_w_prepared_after_set` - the wide name survives `SQLPrepare` and reads back on the prepared statement.
- `get_cursor_name_w_after_execute` - an open unfetched cursor still returns the name (ODBC 3.x, no `HY015`).
- `get_cursor_name_w_after_fetch` - a positioned row still reports the wide name.
- `get_cursor_name_w_after_close_cursor` - `SQLCloseCursor` leaves the wide name set.
- `get_cursor_name_w_after_free_stmt_close` - `SQLFreeStmt(SQL_CLOSE)` leaves the wide name set.
- `get_cursor_name_w_truncated` - `BufferLength` 4 truncates to `"rea"` with `01004` and reports 14 units.
- `get_cursor_name_w_buffer_length_one` - `BufferLength` 1 holds only the terminator and reports `01004` with 14.
- `get_cursor_name_w_exact_fit` - `BufferLength` = units + terminator is not a truncation.
- `get_cursor_name_w_zero_buffer_length` - `BufferLength` 0 writes no text and reports `01004` with 14.
- `get_cursor_name_w_null_buffer` - a null `CursorName` returns the unit length but no text.
- `get_cursor_name_w_default_allocated` - an allocated statement with no set name returns a generated `SQL_CUR` name.
- `get_cursor_name_w_default_prepared` - a prepared statement with no set name also returns a generated default.
- `get_cursor_name_w_default_after_execute` - a name is generated on execution and still returned with an open cursor.
- `get_cursor_name_w_after_disconnect` - `SQLDisconnect` invalidates the statement; the call is `SQL_INVALID_HANDLE`.
- `get_cursor_name_w_truncated_surrogate_pair` - `BufferLength` 4 splits `ab😀cd` after the high surrogate, with `01004` and 6 units (captured split, see Conflicts).
- `get_cursor_name_w_non_ascii_round_trip` - a 6-unit BMP non-ASCII name reads back unchanged, proving UTF-16LE and unit counts.
- `get_cursor_name_w_non_ascii_truncated` - `BufferLength` 3 on the 12-byte, 6-unit name keeps two units (`é_`) with `01004`, proving a unit buffer.
- `get_cursor_name_w_non_bmp_round_trip` - a surrogate pair survives an exact-fit read (`BufferLength` 7).
- `get_cursor_name_w_null_handle` - a null statement handle is `SQL_INVALID_HANDLE` (DM-screened).
- `get_cursor_name_w_after_free` - a stale statement handle is `SQL_INVALID_HANDLE` (DM-screened).
- `get_cursor_name_w_negative_buffer_length` - `BufferLength` -1 is `HY090` (DM-screened).
- `get_cursor_name_w_sql_nts_buffer_length` - `BufferLength` `SQL_NTS` (-3) is `HY090` (DM-screened).

## Expected outcomes

| Call | Return | SQLSTATE | Match |
| --- | --- | --- | --- |
| `get_cursor_name_w_after_set` / `_after_rename` / `_prepared_after_set` | SQL_SUCCESS | - | return, result |
| `get_cursor_name_w_after_execute` / `_after_fetch` | SQL_SUCCESS | - | return, result |
| `get_cursor_name_w_after_close_cursor` / `_after_free_stmt_close` | SQL_SUCCESS | - | return, result |
| `get_cursor_name_w_exact_fit` | SQL_SUCCESS | - | return, result |
| `get_cursor_name_w_non_ascii_round_trip` / `_non_bmp_round_trip` | SQL_SUCCESS | - | return, result |
| `get_cursor_name_w_truncated` | SQL_SUCCESS_WITH_INFO | 01004 | return, sql_state, result |
| `get_cursor_name_w_buffer_length_one` | SQL_SUCCESS_WITH_INFO | 01004 | return, sql_state, result |
| `get_cursor_name_w_zero_buffer_length` | SQL_SUCCESS_WITH_INFO | 01004 | return, sql_state, result |
| `get_cursor_name_w_non_ascii_truncated` | SQL_SUCCESS_WITH_INFO | 01004 | return, sql_state, result |
| `get_cursor_name_w_truncated_surrogate_pair` | SQL_SUCCESS_WITH_INFO | 01004 | return, sql_state, result |
| `get_cursor_name_w_null_buffer` | SQL_SUCCESS | - | return, result |
| `get_cursor_name_w_default_allocated` / `_default_prepared` / `_default_after_execute` | SQL_SUCCESS | - | return |
| `get_cursor_name_w_after_disconnect` | SQL_INVALID_HANDLE | - | return, sql_state |
| `get_cursor_name_w_null_handle` / `_after_free` | SQL_INVALID_HANDLE | - | return |
| `get_cursor_name_w_negative_buffer_length` | SQL_ERROR | HY090 (DM) | return, sql_state |
| `get_cursor_name_w_sql_nts_buffer_length` | SQL_ERROR | HY090 (DM) | return, sql_state |

## Replay plan

- `DriverApi` methods needed: add
  `get_cursor_name_w(&self, stmt: SQLHSTMT, buffer_length: SQLSMALLINT,
  null_name: bool) -> (SQLRETURN, Option<String>, SQLSMALLINT)` — the return
  code, the decoded text (`None` for a null `CursorName`), and the untruncated
  `NameLengthPtr` in SQLWCHAR units, mirroring the ANSI `get_cursor_name` and
  `describe_col` shapes. The ANSI method takes bytes and must not be reused for
  the wide arm.
- Call decoding: the handle is `"stmt"` / `"null"`; `args.bufferLength` is the
  captured `BufferLength` (units); `args.cursorName == "null"` passes a null
  pointer. The runner allocates `max(BufferLength, 1)` SQLWCHAR units (two
  bytes each), passes `BufferLength` unchanged, and decodes at most
  `min(NameLengthPtr, BufferLength - 1)` units, stopping at the NUL unit.
- Replay test location and scenario filter: `test-harness/src/function_baseline_replay.rs`
  (`--replay`), filtering the 20 `flex`/`portable` scenarios below.
- Registry: `"SQLGetCursorNameW"` is added to `KNOWN_CALLS` in this fixture
  commit and deliberately **not** to `SUPPORTED_CALLS` (D2: the fixture adds no
  replay assertion). When the entrypoint lands, add it to `SUPPORTED_CALLS`
  with an `execute_step` arm.
- `PENDING_REPLAY` entries this spec adds or removes: none. The 20 portable
  scenarios are auto-pending on the missing replay mapping.
- Golden list: unchanged. When the mapping lands and the 20 scenarios go green,
  add them to `replayable_scenarios_are_the_expected_set`; that test
  deliberately fails until the new replayable set is acknowledged.
- Assertions: `step_matches`. `match` includes `result` for an explicitly set
  name (and the null-buffer length); the generated-default scenarios match
  `return` only, because the generated text is unstable across captures.
- Scenario outcomes: 20 flex/portable auto-pending (`after_set`,
  `after_rename`, `prepared_after_set`, `after_execute`, `after_fetch`,
  `after_close_cursor`, `after_free_stmt_close`, `truncated`,
  `buffer_length_one`, `exact_fit`, `zero_buffer_length`, `null_buffer`,
  `default_allocated`, `default_prepared`, `default_after_execute`,
  `after_disconnect`, `truncated_surrogate_pair`, `non_ascii_round_trip`,
  `non_ascii_truncated`, `non_bmp_round_trip`); 4 flex/dm reference-only
  (`null_handle`, `after_free`, `negative_buffer_length`,
  `sql_nts_buffer_length`).

## Conflicts / pending

- **Surrogate-pair truncation: resolved by following the capture.** The
  architect decided that the capture is the oracle. The reference requires
  truncation to `BufferLength` minus the NUL and counts W-function lengths in
  16-bit units; it does not require pair-safe truncation. The SQL Server driver
  splits a straddling pair: `ab😀cd` with `BufferLength` 4 writes `"ab"` plus
  the lone high surrogate and returns `01004` with 6 units, and the result
  match is unchanged. Precedent: `SQLGetData` `SQL_C_WCHAR` part reads also
  split and are tracked open in `docs/archive/deferred.md`. The lone surrogate decodes
  lossily to U+FFFD in the replay text, which is what the captured result
  records.
- The zero `BufferLength` capture is consistent with the reference's
  "truncated to *BufferLength* minus the length of a null-termination
  character": no text fits, so the result is `01004` with an empty name and the
  untruncated length.
- The generated default name is driver-specific and changes on every
  connection, so it cannot be part of the oracle. The host must implement the
  reference rule (a name beginning `SQL_CUR`; the SQLSetCursorName page bounds
  it at 18 characters); replay asserts only that the call succeeds.
- `get_cursor_name_w_after_disconnect` captures `SQL_INVALID_HANDLE` with
  origin `dm`, but is classified `flex`/`portable` because D1 makes it host
  behavior: a direct-FFI caller on an invalidated statement gets the same
  result. This mirrors the existing `close_cursor_after_disconnect` scenario.
- The `HY090` buffer-length cases carry the Driver Manager's message and are
  reference-only (`dm`); direct-FFI callers may differ.
- The deferred ANSI multibyte-truncation item (`docs/archive/deferred.md`,
  SQLGetCursorName) remains open for the ANSI form. The wide path now has an
  oracle for a non-ASCII truncation (`non_ascii_truncated`), which pins
  whole-unit truncation and unit counting.
- The wide name maximum captured for `SQLSetCursorNameW` (PR #122) is 128
  SQLWCHAR units. The get path must return and truncate the stored name, not
  reject an over-18-unit name; the 14-unit and 6-unit read-backs exercise the
  return path, not the set-path maximum.
