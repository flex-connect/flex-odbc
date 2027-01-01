# SQLNativeSql (ANSI) (Phase 5)

## Reference
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlnativesql-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/develop-app/unicode-function-arguments?view=sql-server-ver17

## Reference digest
Verbatim from the page above. Do not paraphrase.

Summary: **SQLNativeSql** returns the SQL string as modified by the driver.
**SQLNativeSql** does not execute the SQL statement.

Syntax:

```cpp
SQLRETURN SQLNativeSql(
     SQLHDBC        ConnectionHandle,
     SQLCHAR *      InStatementText,
     SQLINTEGER     TextLength1,
     SQLCHAR *      OutStatementText,
     SQLINTEGER     BufferLength,
     SQLINTEGER *   TextLength2Ptr);
```

### Returns
SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_ERROR, or SQL_INVALID_HANDLE.

### SQLSTATE
When **SQLNativeSql** returns either SQL_ERROR or SQL_SUCCESS_WITH_INFO, an
associated SQLSTATE value can be obtained by calling **SQLGetDiagRec** with a
*HandleType* of SQL_HANDLE_DBC and a *Handle* of *ConnectionHandle*. The
notation "(DM)" precedes the descriptions of SQLSTATEs returned by the Driver
Manager. The return code associated with each SQLSTATE value is SQL_ERROR,
unless noted otherwise.

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01000 | General warning | Driver-specific informational message. (Function returns SQL_SUCCESS_WITH_INFO.) |
| 01004 | String data, right truncated | The buffer \**OutStatementText* was not large enough to return the entire SQL string, so the SQL string was truncated. The length of the untruncated SQL string is returned in \**TextLength2Ptr*. (Function returns SQL_SUCCESS_WITH_INFO.) |
| 08003 | Connection not open | The *ConnectionHandle* was not in a connected state. |
| 08S01 | Communication link failure | The communication link between the driver and the data source to which the driver was connected failed before the function completed processing. |
| 22007 | Invalid datetime format | \**InStatementText* contained an escape clause with an invalid date, time, or timestamp value. |
| 24000 | Invalid cursor state | The cursor referred to in the statement was positioned before the start of the result set or after the end of the result set. This error may not be returned by a driver having a native DBMS cursor implementation. |
| HY000 | General error | An error occurred for which there was no specific SQLSTATE and for which no implementation-specific SQLSTATE was defined. The error message returned by **SQLGetDiagRec** in the \**MessageText* buffer describes the error and its cause. |
| HY001 | Memory allocation error | The driver was unable to allocate memory required to support execution or completion of the function. |
| HY009 | Invalid use of null pointer | (DM) \**InStatementText* was a null pointer. |
| HY010 | Function sequence error | (DM) An asynchronously executing function was called for the *ConnectionHandle* and was still executing when this function was called. |
| HY013 | Memory management error | The function call could not be processed because the underlying memory objects could not be accessed, possibly because of low memory conditions. |
| HY090 | Invalid string or buffer length | (DM) The argument *TextLength1* was less than 0, but not equal to SQL_NTS. |
|  |  | (DM) The argument *BufferLength* was less than 0 and the argument *OutStatementText* was not a null pointer. |
| HY109 | Invalid cursor position | The current row of the cursor had been deleted or had not been fetched. This error may not be returned by a driver having a native DBMS cursor implementation. |
| HY117 | Connection is suspended due to unknown transaction state. Only disconnect and read-only functions are allowed. | (DM) For more information about suspended state, see [SQLEndTran Function](sqlendtran-function). |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. The connection timeout period is set through **SQLSetConnectAttr**, SQL_ATTR_CONNECTION_TIMEOUT. |
| IM001 | Driver does not support this function | (DM) The driver associated with the *ConnectionHandle* does not support the function. |

### Argument rules
- *ConnectionHandle* [Input] Connection handle.
- *InStatementText* [Input] SQL text string to be translated.
- *TextLength1* [Input] Length in characters of \**InStatementText* text string.
- *OutStatementText* [Output] Pointer to a buffer in which to return the translated SQL string. If *OutStatementText* is NULL, *TextLength2Ptr* will still return the total number of characters (excluding the null-termination character for character data) available to return in the buffer pointed to by *OutStatementText*.
- *BufferLength* [Input] Number of characters in the \**OutStatementText* buffer. Past versions of this documentation mistakenly implied that this count of characters must be even if the value returned in \**InStatementText* is a Unicode string (when calling **SQLNativeSqlW**). There is no such a restriction. For optimal interoperability, driver writers should expect any count of characters to be passed to this function, while application writers are recommended to always use an even count.
- *TextLength2Ptr* [Output] Pointer to a buffer in which to return the total number of characters (excluding null-termination) available to return in \**OutStatementText*. If the number of characters available to return is greater than or equal to *BufferLength*, the translated SQL string in \**OutStatementText* is truncated to *BufferLength* minus the length of a null-termination character.

### Count-of-characters (ANSI versus Unicode)

Verbatim from
https://learn.microsoft.com/en-us/sql/odbc/reference/develop-app/unicode-function-arguments?view=sql-server-ver17
(fetched 2026-12-12); the page lists `SQLNativeSql` among the ODBC API
functions that support both ANSI and Unicode versions:

> Count-of-characters refers to the number of bytes (octets) for ANSI
> functions and the number of WCHAR (16-bit words) for UNICODE functions. In
> particular, a double-byte character sequence (DBCS) or a multibyte character
> sequence (MBCS) can be composed of multiple bytes. A UTF-16 Unicode
> character sequence can be composed of multiple WCHARs.

### Settled ANSI length rule

The function page calls `TextLength1`, `BufferLength`, and `TextLength2Ptr`
"characters". The definition above fixes what that means for the ANSI
entrypoint: the count is bytes (octets) in the active code page, so a DBCS or
MBCS character counts as its multiple bytes. `BufferLength` is the byte
capacity of the `SQLCHAR` buffer (at most `BufferLength - 1` bytes plus a NUL
terminator), and `TextLength2Ptr` is the untruncated byte count. There is no
separate code-point count to reconcile: the ANSI byte count is the reference's
character count. The wide form counts `SQLWCHAR` (16-bit) units and is
specified in `sql-native-sql-w.md`.

## Scenarios
- `native_sql_passthrough` - a plain statement is returned unchanged with `SQL_NTS`.
- `native_sql_explicit_length_prefix` - an explicit `TextLength1` selects a prefix of the buffer.
- `native_sql_explicit_length_zero` - an explicit zero length carries an empty statement.
- `native_sql_exact_fit` - `BufferLength` of length + 1 returns the text with no warning.
- `native_sql_truncated` - a too-small buffer keeps `BufferLength - 1` bytes plus NUL, warns `01004`, and reports the untruncated length.
- `native_sql_zero_buffer_length` - `BufferLength` 0 writes no text, warns `01004`, and reports the untruncated length.
- `native_sql_null_output` - a null `OutStatementText` returns the length and no text.
- `native_sql_negative_buffer_length_null_output` - a negative `BufferLength` with a null output succeeds (HY090 applies only to a non-null output).
- `native_sql_unconnected_connection` - an allocated but unconnected DBC is `08003`.
- `native_sql_after_disconnect` - a disconnected DBC is `08003`.
- `native_sql_null_input` - a null `InStatementText` is `HY009` (DM).
- `native_sql_negative_text_length` - a negative `TextLength1` other than `SQL_NTS` is `HY090` (DM).
- `native_sql_negative_buffer_length` - a negative `BufferLength` with a non-null output is `HY090` (DM).
- `native_sql_null_handle` - a null DBC is `SQL_INVALID_HANDLE` (DM).
- `native_sql_after_free` - a disconnected-then-freed DBC is `SQL_INVALID_HANDLE` (DM).
- `native_sql_escape_clause` - captures the SQL Server text for an ODBC escape clause (reference-only; the text is not asserted).

The ANSI lengths are byte counts in the active code page, the reference's ANSI
count-of-characters (see the settled rule above). The checked-in captures use
ASCII, where bytes and characters coincide; on a DBCS or MBCS active code page
a single character spans multiple counted bytes, and truncation keeps the
first `BufferLength - 1` bytes plus a NUL and may therefore split a multibyte
sequence at a byte boundary. The capture host runs a single-byte active code
page ('中' encodes to '?' and the call reports `TextLength2Ptr` 10), so a
multibyte character is not representable in it and no multibyte capture can
discriminate the byte count from a code-point count here. The reference fixes
the rule, so no capture is needed to settle it and no scenario is added for it.

## Expected outcomes
| Call | Return | SQLSTATE | Match |
|---|---|---|---|
| `native_sql_passthrough` | SQL_SUCCESS | - | return, result |
| `native_sql_explicit_length_prefix` | SQL_SUCCESS | - | return, result |
| `native_sql_explicit_length_zero` | SQL_SUCCESS | - | return, result |
| `native_sql_exact_fit` | SQL_SUCCESS | - | return, result |
| `native_sql_truncated` | SQL_SUCCESS_WITH_INFO | 01004 | return, sql_state, result |
| `native_sql_zero_buffer_length` | SQL_SUCCESS_WITH_INFO | 01004 | return, sql_state, result |
| `native_sql_null_output` | SQL_SUCCESS | - | return, result |
| `native_sql_negative_buffer_length_null_output` | SQL_SUCCESS | - | return, result |
| `native_sql_unconnected_connection` | SQL_ERROR | 08003 | return, sql_state |
| `native_sql_after_disconnect` | SQL_ERROR | 08003 | return, sql_state |
| `native_sql_null_input` | SQL_ERROR | HY009 | return, sql_state |
| `native_sql_negative_text_length` | SQL_ERROR | HY090 | return, sql_state |
| `native_sql_negative_buffer_length` | SQL_ERROR | HY090 | return, sql_state |
| `native_sql_null_handle` | SQL_INVALID_HANDLE | - | return |
| `native_sql_after_free` | SQL_INVALID_HANDLE | - | return |
| `native_sql_escape_clause` | SQL_SUCCESS | - | return |

Captured `result` values for the portable scenarios are the input text for the
passthrough forms (`"select customer_id from customers order by customer_id"`,
`"SELECT 1"`, `""`), `"SEL"` for the truncated call, `""` for the zero-length
buffer, and `null` plus `textLength` for the null-output calls. The untruncated
length for `SELECT 1` is 8.

## Replay plan
- `DriverApi` methods needed: `native_sql(handle: SQLHDBC, text: Option<&mut [u8]>, text_length: SQLINTEGER, buffer_length: SQLINTEGER, null_output: bool) -> (SQLRETURN, Option<String>, SQLINTEGER)`. The ANSI DBC call takes the connection handle, the input bytes, `TextLength1`, `BufferLength`, and the null-output flag, and returns the return code, the decoded text that fits, and the untruncated byte `TextLength2Ptr`. The replay passes the JSON string's raw UTF-8 bytes, which equal the capture tool's active-code-page (`AnsiCodePage`) bytes for these ASCII scenarios; a future non-ASCII replay scenario would need the active-code-page encoder before comparing.
- Replay test location and scenario filter: `test-harness/src/function_baseline_replay.rs` dispatch arm for `SQLNativeSql`; `SQLNativeSql` is in `SUPPORTED_CALLS`, and the `native_sql_*` scenarios run in `--replay` and in `cargo test -p flex-odbc-test-harness`.
- `PENDING_REPLAY` entries this spec adds or removes (with reasons): none added or removed. All 10 flex/portable scenarios are in the golden `replayable_scenarios_are_the_expected_set` list and replay green against the byte-counting host.
- Assertions: `step_matches`.

Per-scenario outcome: `native_sql_passthrough`, `native_sql_explicit_length_prefix`,
`native_sql_explicit_length_zero`, `native_sql_exact_fit`,
`native_sql_truncated`, `native_sql_zero_buffer_length`,
`native_sql_null_output`, `native_sql_negative_buffer_length_null_output`,
`native_sql_unconnected_connection`, and `native_sql_after_disconnect` are
flex/portable and golden (green). `native_sql_null_input`,
`native_sql_negative_text_length`, `native_sql_negative_buffer_length`,
`native_sql_null_handle`, and `native_sql_after_free` are flex/dm and never
replay. `native_sql_escape_clause` is capture-only/server and never replays.
No scenario is added by this revision: the host's single-byte active code page
cannot represent a multibyte character, so a discriminating capture is not
possible here.

The wide form's host-local direct-FFI test `native_sql_w_invalid_handle_direct_ffi`
(`sql-native-sql-w.md` Replay plan) pins the stale/freed and never-issued DBC
behavior that `native_sql_after_free` covers through the Driver Manager,
bypassing the DM.

## Conflicts / pending
- The reference's Comments show a SQL Server driver "might return" a translated
  `CONVERT` for `{ fn CONVERT (...) }`. The captured legacy SQL Server driver
  (SQLSRV32.DLL 10.00.26100) returned the escape clause unchanged. "Might return"
  is illustrative, not normative, so this is not a conflict; the capture is
  recorded as capture-only/server and its text is never asserted.
- The function page says "characters", but the ODBC Unicode Function Arguments
  page defines count-of-characters as bytes (octets) for ANSI functions, DBCS
  and MBCS characters included. The host's ANSI byte counts are therefore the
  reference behavior, not a deviation; the 2026-12-05 `docs/archive/deferred.md` entry
  ("ANSI SQLNativeSql lengths are bytes, not the reference's characters") is
  resolved by that definition and should be closed with no driver change.
- The capture host runs a single-byte active code page ('中' encodes to '?' and
  the call reports `TextLength2Ptr` 10), so the requested multibyte capture
  cannot discriminate bytes from code points here. The reference settles the
  rule, so this is not a `PENDING_REPLAY` item and no scenario is added. A
  future DBCS or UTF-8 active-code-page host could add one without changing
  the host expectation; the replay also passes the JSON input as raw UTF-8
  bytes today, which would need the active-code-page encoder for such a
  scenario.
