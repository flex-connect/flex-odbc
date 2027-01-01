# SQLNativeSqlW (Phase 5)

## Reference

- [SQLNativeSql function](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlnativesql-function?view=sql-server-ver17)
  (fetched 2026-12-05; source of the Summary, Syntax, Arguments, Returns,
  Diagnostics/SQLSTATE, and Comments)
- [Unicode Function Arguments](https://learn.microsoft.com/en-us/sql/odbc/reference/develop-app/unicode-function-arguments?view=sql-server-ver17)
  (fetched 2026-12-05; source of the W-form unit rule and the statement that
  `SQLNativeSql` has ANSI and Unicode versions)

The ANSI form is on `main` (PR #124) with its fixture and capture; its spec is
`docs/test-specs/phase-5/sql-native-sql.md`. This form is additive (D18) and
changes only the FFI edge: `InStatementText` and `OutStatementText` are
`SQLWCHAR *` (UTF-16LE), and `TextLength1`, `BufferLength`, and
`TextLength2Ptr` count `SQLWCHAR` (16-bit) units, not bytes or code points.
`SQL_NTS` is still allowed. Translation is the same host-local passthrough the
ANSI form landed: the driver has no parser or dialect contract, so the input is
returned unchanged. The function sends nothing to the sidecar.

## Reference digest

Verbatim from the pages above. Do not paraphrase.

Summary: **SQLNativeSql** returns the SQL string as modified by the driver.
**SQLNativeSql** does not execute the SQL statement.

### Syntax

The function page documents the ANSI prototype once:

```cpp
SQLRETURN SQLNativeSql(  
     SQLHDBC        ConnectionHandle,  
     SQLCHAR *      InStatementText,  
     SQLINTEGER     TextLength1,  
     SQLCHAR *      OutStatementText,  
     SQLINTEGER     BufferLength,  
     SQLINTEGER *   TextLength2Ptr);  
```

The Unicode Function Arguments page lists `SQLNativeSql` among "the ODBC API
functions that support both Unicode (W) and ANSI (A) versions" and states:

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
SQLRETURN SQLNativeSqlW(
     SQLHDBC        ConnectionHandle,
     SQLWCHAR *     InStatementText,
     SQLINTEGER     TextLength1,
     SQLWCHAR *     OutStatementText,
     SQLINTEGER     BufferLength,
     SQLINTEGER *   TextLength2Ptr);
```

### Arguments

*ConnectionHandle* [Input] Connection handle.

*InStatementText* [Input] SQL text string to be translated.

*TextLength1* [Input] Length in characters of \**InStatementText* text string.

*OutStatementText* [Output] Pointer to a buffer in which to return the
translated SQL string.

If *OutStatementText* is NULL, *TextLength2Ptr* will still return the total
number of characters (excluding the null-termination character for character
data) available to return in the buffer pointed to by *OutStatementText*.

*BufferLength* [Input] Number of characters in the \**OutStatementText*
buffer. Past versions of this documentation mistakenly implied that this count
of characters must be even if the value returned in *\*InStatementText* is a
Unicode string (when calling **SQLNativeSqlW**). There is no such a
restriction. For optimal interoperability, driver writers should expect any
count of characters to be passed to this function, while application writers
are recommended to always use an even count.

*TextLength2Ptr* [Output] Pointer to a buffer in which to return the total
number of characters (excluding null-termination) available to return in
\**OutStatementText*. If the number of characters available to return is
greater than or equal to *BufferLength*, the translated SQL string in
\**OutStatementText* is truncated to *BufferLength* minus the length of a
null-termination character.

### Returns

SQL\_SUCCESS, SQL\_SUCCESS\_WITH\_INFO, SQL\_ERROR, or SQL\_INVALID\_HANDLE.

### SQLSTATE

When **SQLNativeSql** returns either SQL\_ERROR or SQL\_SUCCESS\_WITH\_INFO,
an associated SQLSTATE value can be obtained by calling **SQLGetDiagRec** with
a *HandleType* of SQL\_HANDLE\_DBC and a *Handle* of *ConnectionHandle*. The
following table lists the SQLSTATE values commonly returned by
**SQLNativeSql** and explains each one in the context of this function; the
notation "(DM)" precedes the descriptions of SQLSTATEs returned by the Driver
Manager. The return code associated with each SQLSTATE value is SQL\_ERROR,
unless noted otherwise.

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01000 | General warning | Driver-specific informational message. (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
| 01004 | String data, right truncated | The buffer \**OutStatementText* was not large enough to return the entire SQL string, so the SQL string was truncated. The length of the untruncated SQL string is returned in \**TextLength2Ptr*. (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
| 08003 | Connection not open | The *ConnectionHandle* was not in a connected state. |
| 08S01 | Communication link failure | The communication link between the driver and the data source to which the driver was connected failed before the function completed processing. |
| 22007 | Invalid datetime format | \**InStatementText* contained an escape clause with an invalid date, time, or timestamp value. |
| 24000 | Invalid cursor state | The cursor referred to in the statement was positioned before the start of the result set or after the end of the result set. This error may not be returned by a driver having a native DBMS cursor implementation. |
| HY000 | General error | An error occurred for which there was no specific SQLSTATE and for which no implementation-specific SQLSTATE was defined. The error message returned by **SQLGetDiagRec** in the *\*MessageText* buffer describes the error and its cause. |
| HY001 | Memory allocation error | The driver was unable to allocate memory required to support execution or completion of the function. |
| HY009 | Invalid use of null pointer | (DM) \**InStatementText* was a null pointer. |
| HY010 | Function sequence error | (DM) An asynchronously executing function was called for the *ConnectionHandle* and was still executing when this function was called. |
| HY013 | Memory management error | The function call could not be processed because the underlying memory objects could not be accessed, possibly because of low memory conditions. |
| HY090 | Invalid string or buffer length | (DM) The argument *TextLength1* was less than 0, but not equal to SQL\_NTS. |
|  |  | (DM) The argument *BufferLength* was less than 0 and the argument *OutStatementText* was not a null pointer. |
| HY109 | Invalid cursor position | The current row of the cursor had been deleted or had not been fetched. This error may not be returned by a driver having a native DBMS cursor implementation. |
| HY117 | Connection is suspended due to unknown transaction state. Only disconnect and read-only functions are allowed. | (DM) For more information about suspended state, see [SQLEndTran Function](sqlendtran-function). |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. The connection timeout period is set through **SQLSetConnectAttr**, SQL\_ATTR\_CONNECTION\_TIMEOUT. |
| IM001 | Driver does not support this function | (DM) The driver associated with the *ConnectionHandle* does not support the function. |

### Comments

The following are examples of what **SQLNativeSql** might return for the
following input SQL string containing the scalar function CONVERT. Assume that
the column empid is of type INTEGER in the data source:

```sql
SELECT { fn CONVERT (empid, SQL_SMALLINT) } FROM employee  
```

A driver for Microsoft SQL Server might return the following translated SQL
string:

```sql
SELECT convert (smallint, empid) FROM employee  
```

## Captured driver-defined rules

SQL Server ODBC driver 10.00.26100 (SQLSRV32.DLL), DBMS 16.00.4245, database
`flex_odbc_test`, ODBC 3 mode, captured through the Windows Driver Manager as
an application sees the wide call.

- **Round-trip:** `SELECT 1` (8 units) is returned unchanged with
  `TextLength2Ptr` 8 when `TextLength1` is `SQL_NTS` and `BufferLength` is 256.
- **Explicit length:** `TextLength1` 8 on `SELECT 1 -- ignored` returns
  `SELECT 1` and 8 units; `TextLength1` 0 on `SELECT 1` returns the empty
  string and 0.
- **Unit counts:** `TextLength1` 10 on `SELECT '😀'` (8 ASCII units plus a
  two-unit surrogate pair plus a quote) returns the 10-unit prefix
  `SELECT '😀`, not the five-unit string a byte count would select.
  `TextLength2Ptr` is 10. A non-BMP round trip (`BufferLength` 12) returns the
  11-unit string with `TextLength2Ptr` 11, not 22 UTF-16 bytes.
- **Exact fit:** `BufferLength` 9 on the 8-unit `SELECT 1` is `SQL_SUCCESS`
  with the whole string.
- **Truncation:** `BufferLength` 4 keeps three units (`SEL`), warns
  `01004`, and reports 8. `BufferLength` 0 is also `SQL_SUCCESS_WITH_INFO`/
  `01004` with empty text and 8, so zero counts as a truncation.
- **Null output:** a null `OutStatementText` is `SQL_SUCCESS` with no text and
  `TextLength2Ptr` 8; `BufferLength` is irrelevant. A negative `BufferLength`
  with a null output also succeeds (the reference's `HY090` needs a non-null
  pointer).
- **Surrogate-pair truncation:** `BufferLength` 10 on `SELECT '😀'` keeps
  nine units: the eight ASCII units plus the high surrogate. The driver splits
  the pair, returns `01004` with `TextLength2Ptr` 11, and the lone high
  surrogate decodes lossily to U+FFFD (`SELECT '�`). The host mirrors this
  captured unit-boundary split (see Conflicts).
- **Escape clause:** `SELECT { fn CONVERT (empid, SQL_SMALLINT) } FROM
  employee` is returned unchanged (57 units), matching the ANSI capture; the
  wide form applies no translation.
- **Open connection:** an allocated but unconnected DBC and a
  disconnected DBC are `SQL_ERROR`/`08003`.
- **Null input:** a null `InStatementText` is `SQL_ERROR`/`HY009` with the
  Driver Manager's "Invalid argument value" message.
- **Invalid lengths:** `TextLength1` -1 is `SQL_ERROR`/`HY090`, and
  `BufferLength` -1 with a non-null output is `SQL_ERROR`/`HY090`, both with
  the Driver Manager's "Invalid string or buffer length" message.
- **Invalid handle:** a null DBC is `SQL_INVALID_HANDLE` (origin `dm`). The
  Windows Driver Manager access-violates (`0xC0000005`) on the wide path for a
  disconnected-then-freed or never-issued non-null DBC because it dereferences
  the stale handle before calling the driver; that crash is DM-owned, not a
  host defect, so the catalog has no wide after-free scenario. Direct FFI
  bypasses the DM: the host's wide path resolves the DBC through the same
  `DbcCtx::resolve` gate as ANSI and returns `SQL_INVALID_HANDLE` for a
  disconnected-then-freed DBC and a never-issued token, matching the ANSI form
  and sending no sidecar request. The host-local test
  `native_sql_w_invalid_handle_direct_ffi` pins both cases (see Replay plan).

## Scenarios

- `native_sql_w_passthrough` - `SELECT 1` via `SQL_NTS` is returned unchanged with 8 units.
- `native_sql_w_explicit_length_prefix` - an explicit `TextLength1` of 8 selects `SELECT 1` from `SELECT 1 -- ignored`.
- `native_sql_w_explicit_text_length_units` - `TextLength1` 10 selects a 10-unit prefix containing a surrogate pair, proving unit counting.
- `native_sql_w_explicit_length_zero` - an explicit zero length carries an empty statement.
- `native_sql_w_exact_fit` - `BufferLength` 9 (units + 1) returns the text with no warning.
- `native_sql_w_truncated` - a too-small buffer keeps `BufferLength - 1` units plus NUL, warns `01004`, and reports the untruncated unit count.
- `native_sql_w_zero_buffer_length` - `BufferLength` 0 writes no text, warns `01004`, and reports 8 units.
- `native_sql_w_null_output` - a null `OutStatementText` returns 8 units and no text.
- `native_sql_w_negative_buffer_length_null_output` - a negative `BufferLength` with a null output succeeds.
- `native_sql_w_unconnected_connection` - an allocated but unconnected DBC is `08003`.
- `native_sql_w_after_disconnect` - a disconnected DBC is `08003`.
- `native_sql_w_non_bmp_round_trip` - an 11-unit string with a surrogate pair survives an exact-fit read and reports 11, not 22 bytes.
- `native_sql_w_truncated_surrogate_pair` - `BufferLength` 10 splits the pair; the captured text ends in a lone high surrogate (U+FFFD on decode) with `01004` and 11 units.
- `native_sql_w_null_input` - a null `InStatementText` is `HY009` (DM).
- `native_sql_w_negative_text_length` - a negative `TextLength1` other than `SQL_NTS` is `HY090` (DM).
- `native_sql_w_negative_buffer_length` - a negative `BufferLength` with a non-null output is `HY090` (DM).
- `native_sql_w_null_handle` - a null DBC is `SQL_INVALID_HANDLE` (DM).
- `native_sql_w_escape_clause` - captures the wide SQL Server text for an ODBC escape clause (reference-only; not asserted).

## Expected outcomes

| Call | Return | SQLSTATE | Match |
|---|---|---|---|
| `native_sql_w_passthrough` | SQL_SUCCESS | - | return, result |
| `native_sql_w_explicit_length_prefix` | SQL_SUCCESS | - | return, result |
| `native_sql_w_explicit_text_length_units` | SQL_SUCCESS | - | return, result |
| `native_sql_w_explicit_length_zero` | SQL_SUCCESS | - | return, result |
| `native_sql_w_exact_fit` | SQL_SUCCESS | - | return, result |
| `native_sql_w_truncated` | SQL_SUCCESS_WITH_INFO | 01004 | return, sql_state, result |
| `native_sql_w_zero_buffer_length` | SQL_SUCCESS_WITH_INFO | 01004 | return, sql_state, result |
| `native_sql_w_null_output` | SQL_SUCCESS | - | return, result |
| `native_sql_w_negative_buffer_length_null_output` | SQL_SUCCESS | - | return, result |
| `native_sql_w_unconnected_connection` | SQL_ERROR | 08003 | return, sql_state |
| `native_sql_w_after_disconnect` | SQL_ERROR | 08003 | return, sql_state |
| `native_sql_w_non_bmp_round_trip` | SQL_SUCCESS | - | return, result |
| `native_sql_w_truncated_surrogate_pair` | SQL_SUCCESS_WITH_INFO | 01004 | return, sql_state, result |
| `native_sql_w_null_input` | SQL_ERROR | HY009 | return, sql_state |
| `native_sql_w_negative_text_length` | SQL_ERROR | HY090 | return, sql_state |
| `native_sql_w_negative_buffer_length` | SQL_ERROR | HY090 | return, sql_state |
| `native_sql_w_null_handle` | SQL_INVALID_HANDLE | - | return |
| `native_sql_w_escape_clause` | SQL_SUCCESS | - | return |

Captured `result` values for the portable scenarios: `"SELECT 1"` with
`textLength` 8 (passthrough, explicit prefix, exact fit); `"SELECT '😀"` with
10 (explicit unit prefix); `""` with 0 (zero length); `"SEL"` with 8
(truncated); `""` with 8 (zero buffer); `null` with 8 (both null-output
calls); `"SELECT '😀'"` with 11 (non-BMP round trip); and
`"SELECT '�"` with 11 (surrogate truncation, the captured split,
see Conflicts).

## Replay plan

- `DriverApi` methods needed: add
  `native_sql_w(&self, dbc: SQLHDBC, text: Option<&mut [u16]>,
  text_length: SQLINTEGER, buffer_length: SQLINTEGER, null_output: bool) ->
  (SQLRETURN, Option<String>, SQLINTEGER)`. The input is UTF-16LE code units,
  `TextLength1` and `BufferLength` are unit counts passed unchanged, and the
  returned length is the untruncated `TextLength2Ptr` in units. The ANSI
  `native_sql` takes bytes and must not be reused for the wide arm.
- Call decoding: the handle is `"dbc"` / `"null"`; `args.input` is the SQL
  text (`null` passes a null pointer); `args.bufferLength` is the captured
  `BufferLength` in units (allocate `max(BufferLength, 1)` SQLWCHAR units);
  `args.textLength` is `TextLength1` (`SQL_NTS` = -3 when absent);
  `args.outStatementText == "null"` passes a null output. Decode at most
  `min(TextLength2Ptr, BufferLength - 1)` units with lossy UTF-16, stopping at
  the NUL unit, so a split pair yields U+FFFD like the capture.
- Replay test location and scenario filter: `test-harness/src/function_baseline_replay.rs`
  dispatch arm for `SQLNativeSqlW`; the `native_sql_w_*` scenarios run in
  `--replay` and in `cargo test -p flex-odbc-test-harness`.
- Registry: `"SQLNativeSqlW"` is added to `KNOWN_CALLS` in this fixture commit
  and deliberately not to `SUPPORTED_CALLS` (D2: the fixture adds no replay
  assertion). When the entrypoint lands, add it to `SUPPORTED_CALLS` with an
  `execute_step` arm.
- `PENDING_REPLAY` entries this spec adds or removes: none. The 13
  flex/portable scenarios auto-pend on the missing `SQLNativeSqlW` replay
  mapping, and the implementation commit makes all 13 golden (their entry into
  the replayable set is acknowledged there, not in this fixture commit).
- Golden list: unchanged; no wide scenario replays today.
- Assertions: `step_matches`.
- Direct-FFI invalid-handle test: `native_sql_w_invalid_handle_direct_ffi` in
  `test-harness/tests/sql_normalization_passthrough.rs` (host-local, not a
  baseline scenario; no replay mapping changes). It creates a mock-sidecar
  environment, allocates and connects a DBC, disconnects and frees it, then
  calls `SQLNativeSqlW` with that freed handle and asserts
  `SQL_INVALID_HANDLE`. It also calls `SQLNativeSqlW` with a non-null token
  the host never issued and asserts `SQL_INVALID_HANDLE`. Both calls pass a
  valid `SELECT 1` input, `SQL_NTS`, a 64-unit output buffer, and a valid
  `TextLength2Ptr`, so the shared `DbcCtx::resolve` handle gate is the only
  rejection; the test captures the mock's reported request log before and
  after and asserts it is unchanged (no sidecar request). The ANSI form
  returns the same `SQL_INVALID_HANDLE` for the same handles.
- Scenario outcomes:
  - 13 flex/portable auto-pending on the missing `SQLNativeSqlW` replay
    mapping: `native_sql_w_passthrough`, `native_sql_w_explicit_length_prefix`,
    `native_sql_w_explicit_text_length_units`,
    `native_sql_w_explicit_length_zero`, `native_sql_w_exact_fit`,
    `native_sql_w_truncated`, `native_sql_w_zero_buffer_length`,
    `native_sql_w_null_output`,
    `native_sql_w_negative_buffer_length_null_output`,
    `native_sql_w_unconnected_connection`, `native_sql_w_after_disconnect`,
    `native_sql_w_non_bmp_round_trip`,
    `native_sql_w_truncated_surrogate_pair`.
  - 4 flex/dm, reference-only, never replay: `native_sql_w_null_input`,
    `native_sql_w_negative_text_length`, `native_sql_w_negative_buffer_length`,
    `native_sql_w_null_handle`.
  - 1 capture-only/server, never replays: `native_sql_w_escape_clause`.

## Conflicts / pending

- **Surrogate-pair truncation: resolved by mirroring the capture.** The
  architect decided that the capture is the oracle: the reference only requires
  truncation to `BufferLength` minus the NUL unit and is silent on surrogate
  boundaries, and `SQLGetCursorNameW` already set the precedent by splitting a
  straddling pair. The host therefore copies `BufferLength - 1` SQLWCHAR units
  even when the last one is a lone high surrogate. The captured legacy driver
  does exactly that (`BufferLength` 10 on `SELECT '😀'` returns nine units
  ending in the lone high surrogate, `01004`, and 11 units), so the scenario is
  flex/portable and auto-pends only on the missing replay mapping. Recorded as
  resolved in `docs/archive/deferred.md`.
- **Wide invalid-handle behavior is DM-screened; the host gate is pinned
  host-locally.** Calling `SQLNativeSqlW` through the Windows Driver Manager
  with a disconnected-then-freed DBC, or a token it never issued,
  access-violates (`0xC0000005`) during the capture; the DM dereferences the
  stale handle before calling the driver, so the crash is DM-owned and not a
  host defect. The ANSI form returns `SQL_INVALID_HANDLE` for the same
  sequence through the DM. The case is undefined behavior and
  Driver-Manager-screened (reference-only), so the catalog keeps no wide
  after-free scenario and `native_sql_w_null_handle` pins the DM's null-handle
  `SQL_INVALID_HANDLE`. Direct FFI bypasses the DM: the host's wide path
  shares the ANSI `DbcCtx::resolve` gate and returns `SQL_INVALID_HANDLE` for
  a disconnected-then-freed DBC and a never-issued token, sending no sidecar
  request. The host-local test `native_sql_w_invalid_handle_direct_ffi` (see
  Replay plan) pins both cases. This closes
  `DEF-2026-12-05-the-wide-dm-path-access-violates-on-a-no`.
- **The reference's character wording is now pinned for the wide form.**
  `TextLength1` and `TextLength2Ptr` are SQLWCHAR unit counts in every
  capture, including the non-BMP cases. The ANSI byte-vs-character reading
  remains a separate open item.
- The `HY009` and `HY090` captures carry the Driver Manager's messages and are
  reference-only (`dm`); direct-FFI callers may differ.
