# SQLSetCursorNameW (Phase 5)

## Reference

- [SQLSetCursorName function](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlsetcursorname-function?view=sql-server-ver17)
  (fetched 2026-12-05; source of the Summary, Syntax, all three Arguments
  paragraphs, the Returns line, the complete Diagnostics/SQLSTATE table, and
  the Comments)
- [Unicode Function Arguments](https://learn.microsoft.com/en-us/sql/odbc/reference/develop-app/unicode-function-arguments?view=sql-server-ver17)
  (fetched 2026-12-05; source of the W-form unit rule and the statement that
  `SQLSetCursorName` has ANSI and Unicode versions)

The SQL Server driver's ANSI form, `SQLSetCursorName`, is landed on `main`
(PR #120) with its fixture and capture; its spec is
`docs/test-specs/phase-5/sql-set-cursor-name.md`. This form is host-local and
sends nothing to the sidecar. It changes only the boundary: `CursorName` is
`SQLWCHAR *` (UTF-16LE) and `NameLength` counts `SQLWCHAR` (16-bit) units.

## Reference digest

Verbatim from the pages above. Do not paraphrase.

### Summary

**SQLSetCursorName** associates a cursor name with an active statement. If an
application does not call **SQLSetCursorName**, the driver generates cursor
names as needed for SQL statement processing.

### Syntax

The function page documents the ANSI prototype once:

```cpp
SQLRETURN SQLSetCursorName(  
     SQLHSTMT      StatementHandle,  
     SQLCHAR *     CursorName,  
     SQLSMALLINT   NameLength);  
```

The Unicode Function Arguments page lists `SQLSetCursorName` among "the ODBC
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
SQLRETURN SQLSetCursorNameW(
     SQLHSTMT      StatementHandle,
     SQLWCHAR *    CursorName,
     SQLSMALLINT   NameLength);
```

`NameLength` counts `SQLWCHAR` (16-bit) units; a non-BMP character is two
units, and an explicit length may select a prefix by units.

### Arguments

*StatementHandle* [Input] Statement handle.

*CursorName* [Input] Cursor name. For efficient processing, the cursor name
should not include any leading or trailing spaces in the cursor name, and if
the cursor name includes a delimited identifier, the delimiter should be
positioned as the first character in the cursor name.

*NameLength* [Input] Length in characters of \**CursorName*.

### Returns

SQL\_SUCCESS, SQL\_SUCCESS\_WITH\_INFO, SQL\_ERROR, or SQL\_INVALID\_HANDLE.

### SQLSTATE

When **SQLSetCursorName** returns SQL\_ERROR or SQL\_SUCCESS\_WITH\_INFO, an
associated SQLSTATE value can be obtained by calling **SQLGetDiagRec** with a
*HandleType* of SQL\_HANDLE\_STMT and a *Handle* of *StatementHandle*. The
following table lists the SQLSTATE values commonly returned by
**SQLSetCursorName** and explains each one in the context of this function;
the notation "(DM)" precedes the descriptions of SQLSTATEs returned by the
Driver Manager. The return code associated with each SQLSTATE value is
SQL\_ERROR, unless noted otherwise.

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01000 | General warning | Driver-specific informational message. (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
| 01004 | String data, right truncated | The cursor name exceeded the maximum limit, so only the maximum allowable number of characters was used. |
| 24000 | Invalid cursor state | The statement corresponding to *StatementHandle* was already in an executed or cursor-positioned state. |
| 34000 | Invalid cursor name | The cursor name specified in \**CursorName* was invalid because it exceeded the maximum length as defined by the driver, or it started with "SQLCUR" or "SQL\_CUR." |
| 3C000 | Duplicate cursor name | The cursor name specified in \**CursorName* already exists. |
| HY000 | General error | An error occurred for which there was no specific SQLSTATE and for which no implementation-specific SQLSTATE was defined. The error message returned by **SQLGetDiagRec** in the *\*MessageText* buffer describes the error and its cause. |
| HY001 | Memory allocation error | The driver was unable to allocate memory required to support execution or completion of the function. |
| HY009 | Invalid use of null pointer | (DM) The argument *CursorName* was a null pointer. |
| HY010 | Function sequence error | (DM) An asynchronously executing function was called for the connection handle that is associated with the *StatementHandle*. This asynchronous function was still executing when the **SQLSetCursorName** function was called. (DM) An asynchronously executing function was called for the *StatementHandle* and was still executing when this function was called. (DM) **SQLExecute**, **SQLExecDirect**, **SQLBulkOperations**, or **SQLSetPos** was called for the *StatementHandle* and returned SQL\_NEED\_DATA. This function was called before data was sent for all data-at-execution parameters or columns. |
| HY013 | Memory management error | The function call could not be processed because the underlying memory objects could not be accessed, possibly because of low memory conditions. |
| HY090 | Invalid string or buffer length | (DM) The argument *NameLength* was less than 0 but not equal to SQL\_NTS. |
| HY117 | Connection is suspended due to unknown transaction state. Only disconnect and read-only functions are allowed. | (DM) For more information about suspended state, see [SQLEndTran Function](sqlendtran-function). |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. The connection timeout period is set through **SQLSetConnectAttr**, SQL\_ATTR\_CONNECTION\_TIMEOUT. |
| IM001 | Driver does not support this function | (DM) The driver associated with the *StatementHandle* does not support the function. |

### Comments

Cursor names are used only in positioned update and delete statements (for
example, **UPDATE***table-name* ...**WHERE CURRENT OF***cursor-name*). ...
If the application does not call **SQLSetCursorName** to define a cursor name,
on execution of a query statement the driver generates a name that begins with
the letters SQL\_CUR and does not exceed 18 characters in length.

All cursor names within the connection must be unique. The maximum length of a
cursor name is defined by the driver. For maximum interoperability, it is
recommended that applications limit cursor names to no more than 18
characters. In ODBC 3\*.x\*, if a cursor name is a quoted identifier, it is
treated in a case-sensitive manner and it can contain characters that the
syntax of SQL would not permit or would treat specially, such as blanks or
reserved keywords. If a cursor name must be treated in a case-sensitive
manner, it must be passed as a quoted identifier.

A cursor name that is set either explicitly or implicitly remains set until
the statement with which it is associated is dropped, using **SQLFreeHandle**.
**SQLSetCursorName** can be called to rename a cursor on a statement as long
as the cursor is in an allocated or prepared state.

## Captured driver-defined rules

SQL Server ODBC driver 10.00.26100 (SQLSRV32.DLL), DBMS 16.00.4245, database
`flex_odbc_test`, ODBC 3 mode, captured through the Windows Driver Manager as
an application sees the wide call.

- **Maximum cursor-name length:** 128 SQLWCHAR units. 18 and 128 units
  succeed; 129 and 256 units are `SQL_ERROR`/`34000` ("[Microsoft][ODBC SQL
  Server Driver]Invalid cursor name"). The driver rejects; it never truncates
  and never returns `01004`, matching the ANSI capture.
- **Units, not bytes:** 128 `é` units (256 UTF-16 bytes) succeed and 129 units
  are `34000`, so the maximum counts SQLWCHAR units, not encoded bytes.
- **Units, not code points:** 126 ASCII units plus one non-BMP character
  (U+1F600, a surrogate pair) is 128 units but 127 code points and succeeds;
  127 ASCII units plus that character is 129 units but 128 code points and is
  `34000`. The maximum counts SQLWCHAR units, not Unicode scalar values.
- **Explicit length:** `NameLength` 1 over `"é_prefix"` applies `"é"` (proved
  by the second statement's `3C000` duplicate), so the count is SQLWCHAR
  units, not bytes or a partial unit.
- **Duplicate:** the second statement's identical wide name is
  `SQL_ERROR`/`3C000` ("[Microsoft][ODBC SQL Server Driver]Duplicate cursor
  name"). Bare identifiers compare case-insensitively (`W_CursorCase` vs
  `w_cursorcase` is `3C000`), and a name containing a surrogate pair matches
  itself (`dup😀name` is `3C000`), so comparison uses the SQLWCHAR sequence.
- **Reserved prefixes:** `SQLCURwprobe` and `SQL_CURwprobe` are both
  `SQL_ERROR`/`34000` from the SQL Server driver.
- **State rule:** after `SQLExecDirect` with an open unfetched cursor and after
  `SQLFetch`, the wide call is `SQL_ERROR`/`24000` with the Driver Manager's
  "Invalid cursor state" message, so the DM screens those calls.
- **Empty name:** the Driver Manager, not the driver, rejects a zero-length
  wide name with `SQL_ERROR`/`34000` ("[Microsoft][ODBC Driver Manager]
  Invalid cursor name"); it is distinct from a null pointer (`HY009`).
- **Null pointer / length:** a null `CursorName` is `HY009` and a negative
  `NameLength` other than `SQL_NTS` is `HY090`, both with the Driver Manager's
  messages.
- **Invalid handle:** a null or stale statement handle is
  `SQL_INVALID_HANDLE` before the driver.

## Scenarios

- `set_cursor_name_w_allocated_statement` - an allocated statement accepts a wide name (success).
- `set_cursor_name_w_prepared_statement` - a prepared statement accepts a wide name (success).
- `set_cursor_name_w_explicit_length` - `NameLength` 1 selects the SQLWCHAR unit `é` from `é_prefix` (stmt2's `é` is `3C000`).
- `set_cursor_name_w_duplicate` - the same wide name on a second statement is `3C000`.
- `set_cursor_name_w_duplicate_case_variant` - a bare case variant is a `3C000` duplicate.
- `set_cursor_name_w_sqlcur_prefix` - a wide name beginning `SQLCUR` is `34000`.
- `set_cursor_name_w_sql_cur_prefix` - a wide name beginning `SQL_CUR` is `34000`.
- `set_cursor_name_w_length_18` - 18 SQLWCHAR units succeed (reference guidance).
- `set_cursor_name_w_length_128` - 128 SQLWCHAR units succeed (driver maximum).
- `set_cursor_name_w_length_129` - 129 units are `34000` (no `01004`).
- `set_cursor_name_w_length_256` - 256 units are `34000`.
- `set_cursor_name_w_non_ascii_length_128` - 128 non-ASCII units (256 bytes) succeed, proving a unit maximum.
- `set_cursor_name_w_non_ascii_length_129` - 129 non-ASCII units are `34000`.
- `set_cursor_name_w_non_bmp_length_128` - 128 units / 127 code points succeeds.
- `set_cursor_name_w_non_bmp_length_129` - 129 units / 128 code points is `34000`, proving units not code points.
- `set_cursor_name_w_non_bmp_duplicate` - a surrogate-pair name matches itself on a second statement (`3C000`).
- `set_cursor_name_w_executed_cursor` - after `SQLExecDirect` with an open unfetched cursor the call is `24000` (DM-screened).
- `set_cursor_name_w_after_fetch` - after `SQLFetch` positions a row the call is `24000` (DM-screened).
- `set_cursor_name_w_empty` - a zero-length wide name is `34000` (DM-screened).
- `set_cursor_name_w_null_name` - a null `CursorName` is `HY009` (DM-screened).
- `set_cursor_name_w_negative_length` - a negative `NameLength` other than `SQL_NTS` is `HY090` (DM-screened).
- `set_cursor_name_w_null_handle` - a null statement handle is `SQL_INVALID_HANDLE` (DM-screened).
- `set_cursor_name_w_after_free` - a stale statement handle is `SQL_INVALID_HANDLE` (DM-screened).

## Expected outcomes

| Call | Return | SQLSTATE | Match |
| --- | --- | --- | --- |
| `set_cursor_name_w_allocated_statement` / `_prepared_statement` | SQL_SUCCESS | - | return |
| `set_cursor_name_w_explicit_length` first call | SQL_SUCCESS | - | return |
| `set_cursor_name_w_explicit_length` stmt2 `é` | SQL_ERROR | 3C000 | return, sql_state |
| `set_cursor_name_w_duplicate` first call | SQL_SUCCESS | - | return |
| `set_cursor_name_w_duplicate` stmt2 | SQL_ERROR | 3C000 | return, sql_state |
| `set_cursor_name_w_duplicate_case_variant` stmt2 | SQL_ERROR | 3C000 | return, sql_state |
| `set_cursor_name_w_sqlcur_prefix` / `_sql_cur_prefix` | SQL_ERROR | 34000 | return, sql_state |
| `set_cursor_name_w_length_18` | SQL_SUCCESS | - | return |
| `set_cursor_name_w_length_128` | SQL_SUCCESS | - | return, sql_state |
| `set_cursor_name_w_length_129` / `_256` | SQL_ERROR | 34000 | return, sql_state |
| `set_cursor_name_w_non_ascii_length_128` | SQL_SUCCESS | - | return, sql_state |
| `set_cursor_name_w_non_ascii_length_129` | SQL_ERROR | 34000 | return, sql_state |
| `set_cursor_name_w_non_bmp_length_128` | SQL_SUCCESS | - | return, sql_state |
| `set_cursor_name_w_non_bmp_length_129` | SQL_ERROR | 34000 | return, sql_state |
| `set_cursor_name_w_non_bmp_duplicate` first call | SQL_SUCCESS | - | return |
| `set_cursor_name_w_non_bmp_duplicate` stmt2 | SQL_ERROR | 3C000 | return, sql_state |
| `set_cursor_name_w_executed_cursor` / `_after_fetch` | SQL_ERROR | 24000 (DM) | return, sql_state |
| `set_cursor_name_w_empty` | SQL_ERROR | 34000 (DM) | return, sql_state |
| `set_cursor_name_w_null_name` | SQL_ERROR | HY009 (DM) | return, sql_state |
| `set_cursor_name_w_negative_length` | SQL_ERROR | HY090 (DM) | return, sql_state |
| `set_cursor_name_w_null_handle` / `_after_free` | SQL_INVALID_HANDLE | - | return |

## Replay plan

- `DriverApi` methods needed: add
  `set_cursor_name_w(&self, stmt: SQLHSTMT, name: Option<&mut [u16]>,
  name_length: SQLSMALLINT) -> SQLRETURN` (entrypoint minus the `SQL` prefix).
  The buffer is UTF-16LE SQLWCHAR units with a trailing NUL; `None` is a null
  `CursorName`; `name_length` is the recorded `nameLength` (`SQL_NTS` when
  absent). The recorded `appliedName` is reference-only. The existing
  `set_cursor_name` takes ANSI bytes and must not be reused for the wide arm.
- Call decoding: the handle is `"stmt"` / `"stmt2"` / `"null"`; `cursorName`
  is text or null. Decode the text to UTF-16 units, not ANSI bytes. A null
  handle goes to the driver (direct-FFI callers see `SQL_INVALID_HANDLE`); in
  the capture the DM screens it.
- Second statement: the `stmt2` replay slot added for the ANSI scenarios is
  reused; the second `alloc_stmt` step has no label in `args`, so allocate it
  in step order.
- Replay test location and scenario filter: `test-harness/src/function_baseline_replay.rs`
  (`--replay`), filtering the 16 `flex`/`portable` scenarios above. The seven
  `dm` scenarios are reference-only.
- Registry: `"SQLSetCursorNameW"` is added to `KNOWN_CALLS` in this fixture
  commit and deliberately **not** to `SUPPORTED_CALLS`. When the entrypoint
  lands, add it to `SUPPORTED_CALLS` with an `execute_step` arm.
- `PENDING_REPLAY` entries this spec adds or removes: none. The 16 portable
  scenarios are auto-pending on the missing replay mapping.
- Golden list: when the mapping lands and the 16 scenarios go green, add them
  to `replayable_scenarios_are_the_expected_set`; that test deliberately fails
  until the new replayable set is acknowledged.
- Assertions: `step_matches`; `match` is `["return"]` for every success and
  `["return", "sql_state"]` for `34000`, `3C000`, `24000`, `HY009`, and
  `HY090`. No `result` field is matched. DM scenarios assert only the return.
- Scenario outcomes: 16 flex/portable auto-pending (no mapping yet); 7
  flex/dm reference-only (`executed_cursor`, `after_fetch`, `empty`,
  `null_name`, `negative_length`, `null_handle`, `after_free`).

## Conflicts / pending

- The reference lists both `01004` (truncate to the driver maximum) and
  `34000` (over the driver maximum) for an over-length name. The SQL Server
  driver rejects with `34000` and never truncates on the wide path too; this
  is a documented driver-defined choice, not a reference/capture conflict. The
  host should mirror the captured 128-SQLWCHAR-unit maximum and `34000`.
- The captured `24000` for the executed and positioned states and the `34000`
  for the empty name carry the Driver Manager's message, so the DM screens
  those calls before the SQL Server driver. The reference still requires
  `24000` for an executed or cursor-positioned statement; the host should
  implement that rule for direct-FFI callers and cover it in the SDK tier, but
  this fixture does not replay it. These three scenarios are classified `dm`.
- The captured wide maximum and duplicate comparison count SQLWCHAR units.
  The host must treat `NameLength` and the maximum in units and compare the
  UTF-16 unit sequence; a byte or code-point implementation would fail
  `non_ascii_length_128`, `non_bmp_length_129`, `explicit_length`, or the
  surrogate-pair duplicate.
- `SQLGetCursorNameW` is out of scope and is not used by any flex/portable
  scenario; the stored wide name is proved only through duplicate and explicit
  prefix transitions.
