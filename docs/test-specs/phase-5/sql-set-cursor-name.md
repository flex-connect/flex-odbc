# SQLSetCursorName (Phase 5)

## Reference
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlsetcursorname-function?view=sql-server-ver17

## Reference digest
Verbatim from the page above. Do not paraphrase.

### Syntax
```cpp
SQLRETURN SQLSetCursorName(
     SQLHSTMT      StatementHandle,
     SQLCHAR *     CursorName,
     SQLSMALLINT   NameLength);
```

### Arguments
*StatementHandle* [Input] Statement handle.

*CursorName* [Input] Cursor name. For efficient processing, the cursor name
should not include any leading or trailing spaces in the cursor name, and if
the cursor name includes a delimited identifier, the delimiter should be
positioned as the first character in the cursor name.

*NameLength* [Input] Length in characters of \**CursorName*.

### Returns
SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_ERROR, or SQL_INVALID_HANDLE.

### SQLSTATE
The return code associated with each SQLSTATE value is SQL_ERROR, unless noted
otherwise.

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01000 | General warning | Driver-specific informational message. (Function returns SQL_SUCCESS_WITH_INFO.) |
| 01004 | String data, right truncated | The cursor name exceeded the maximum limit, so only the maximum allowable number of characters was used. |
| 24000 | Invalid cursor state | The statement corresponding to *StatementHandle* was already in an executed or cursor-positioned state. |
| 34000 | Invalid cursor name | The cursor name specified in \**CursorName* was invalid because it exceeded the maximum length as defined by the driver, or it started with "SQLCUR" or "SQL_CUR." |
| 3C000 | Duplicate cursor name | The cursor name specified in \**CursorName* already exists. |
| HY000 | General error | An error occurred for which there was no specific SQLSTATE and for which no implementation-specific SQLSTATE was defined. The error message returned by **SQLGetDiagRec** in the *\*MessageText* buffer describes the error and its cause. |
| HY001 | Memory allocation error | The driver was unable to allocate memory required to support execution or completion of the function. |
| HY009 | Invalid use of null pointer | (DM) The argument *CursorName* was a null pointer. |
| HY010 | Function sequence error | (DM) An asynchronously executing function was called for the connection handle that is associated with the *StatementHandle*. This asynchronous function was still executing when the **SQLSetCursorName** function was called. (DM) An asynchronously executing function was called for the *StatementHandle* and was still executing when this function was called. (DM) **SQLExecute**, **SQLExecDirect**, **SQLBulkOperations**, or **SQLSetPos** was called for the *StatementHandle* and returned SQL_NEED_DATA. This function was called before data was sent for all data-at-execution parameters or columns. |
| HY013 | Memory management error | The function call could not be processed because the underlying memory objects could not be accessed, possibly because of low memory conditions. |
| HY090 | Invalid string or buffer length | (DM) The argument *NameLength* was less than 0 but not equal to SQL_NTS. |
| HY117 | Connection is suspended due to unknown transaction state. Only disconnect and read-only functions are allowed. | (DM) For more information about suspended state, see SQLEndTran Function. |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. The connection timeout period is set through **SQLSetConnectAttr**, SQL_ATTR_CONNECTION_TIMEOUT. |
| IM001 | Driver does not support this function | (DM) The driver associated with the *StatementHandle* does not support the function. |

### Comments
Cursor names are used only in positioned update and delete statements (for
example, **UPDATE***table-name* ...**WHERE CURRENT OF***cursor-name*). For more
information, see Positioned Update and Delete Statements. If the application
does not call **SQLSetCursorName** to define a cursor name, on execution of a
query statement the driver generates a name that begins with the letters SQL_CUR
and does not exceed 18 characters in length.

All cursor names within the connection must be unique. The maximum length of a
cursor name is defined by the driver. For maximum interoperability, it is
recommended that applications limit cursor names to no more than 18 characters.
In ODBC 3*.x*, if a cursor name is a quoted identifier, it is treated in a
case-sensitive manner and it can contain characters that the syntax of SQL would
not permit or would treat specially, such as blanks or reserved keywords. If a
cursor name must be treated in a case-sensitive manner, it must be passed as a
quoted identifier.

A cursor name that is set either explicitly or implicitly remains set until the
statement with which it is associated is dropped, using **SQLFreeHandle**.
**SQLSetCursorName** can be called to rename a cursor on a statement as long as
the cursor is in an allocated or prepared state.

## Captured driver-defined rules
SQL Server ODBC driver 10.00.26100 (SQLSRV32.DLL), DBMS 16.00.4245,
database `flex_odbc_test`, ODBC 3 mode. Captured through the Windows Driver
Manager, as an application sees the call.

- **Maximum cursor-name length:** 128 characters. Lengths 18, 19, 32, 64, and
  128 succeed.
- **Over-length:** 129, 256, and 512 characters are `SQL_ERROR`/`34000`
  ("[Microsoft][ODBC SQL Server Driver]Invalid cursor name"). The driver
  rejects; it never truncates and never returns `01004`.
- **Intended host maximum:** 128 characters, over-length `34000`, no
  truncation. The 18-character value is only the reference's interoperability
  recommendation.
- **Duplicate:** the second statement's identical name is
  `SQL_ERROR`/`3C000` ("[Microsoft][ODBC SQL Server Driver]Duplicate cursor
  name"). Bare identifiers compare case-insensitively under the SQL Server
  collation (`CursorCase` vs `cursorcase` is `3C000`).
- **Reserved prefixes:** `SQLCURprobe` and `SQL_CURprobe` are both
  `SQL_ERROR`/`34000` from the SQL Server driver.
- **Empty name:** the Driver Manager, not the driver, rejects it with
  `SQL_ERROR`/`34000` ("[Microsoft][ODBC Driver Manager] Invalid cursor
  name"); it is distinct from a null pointer (`HY009`).
- **State rule:** after `SQLExecDirect` with an open unfetched cursor and after
  `SQLFetch`, the captured result is `SQL_ERROR`/`24000` with the Driver
  Manager's "Invalid cursor state" message, so the DM screens those calls.
  After `SQLCloseCursor` or `SQLFreeStmt(SQL_CLOSE)` the call succeeds.
- **Lifetime:** a name survives `SQLExecDirect`, `SQLCloseCursor`, and
  `SQLFreeStmt(SQL_CLOSE)` (a second statement cannot reuse it until
  `SQLFreeHandle`), and is released when the statement is freed. Renaming on
  the same statement replaces the name.
- **Explicit length:** `NameLength` 6 over `"prefix_length"` applies
  `"prefix"` (proved by the second statement's `3C000` duplicate).

## Scenarios
- `set_cursor_name_allocated_statement` - an allocated statement accepts a name (success).
- `set_cursor_name_prepared_statement` - a prepared statement accepts a name (success).
- `set_cursor_name_rename_same_statement` - renaming on the same statement succeeds and replaces the name (second statement's `rename_second` is `3C000`).
- `set_cursor_name_executed_cursor` - after `SQLExecDirect` with an open unfetched cursor the call is `24000` (DM-screened).
- `set_cursor_name_after_fetch` - after `SQLFetch` positions a row the call is `24000` (DM-screened).
- `set_cursor_name_after_close_cursor` - after `SQLCloseCursor` the statement is settable again (success).
- `set_cursor_name_after_free_stmt_close` - after `SQLFreeStmt(SQL_CLOSE)` the statement is settable (success).
- `set_cursor_name_duplicate` - the same name on a second statement of the connection is `3C000`.
- `set_cursor_name_duplicate_case_variant` - a bare case variant is a `3C000` duplicate.
- `set_cursor_name_sqlcur_prefix` - a name beginning `SQLCUR` is `34000`.
- `set_cursor_name_sql_cur_prefix` - a name beginning `SQL_CUR` is `34000`.
- `set_cursor_name_empty` - a zero-length name is `34000` (DM-screened).
- `set_cursor_name_explicit_length` - `NameLength` selects the prefix (duplicate proves `"prefix"` was applied).
- `set_cursor_name_length_18` - 18 characters succeed (reference guidance).
- `set_cursor_name_length_19` - 19 characters succeed.
- `set_cursor_name_length_32` - 32 characters succeed.
- `set_cursor_name_length_64` - 64 characters succeed.
- `set_cursor_name_length_128` - 128 characters succeed (driver maximum).
- `set_cursor_name_length_129` - 129 characters are `34000` (no `01004`).
- `set_cursor_name_length_256` - 256 characters are `34000`.
- `set_cursor_name_length_512` - 512 characters are `34000`.
- `set_cursor_name_persists_after_close_cursor` - the name survives cursor close; a second statement gets `3C000`.
- `set_cursor_name_released_on_free_handle` - freeing the statement releases its name; a second statement succeeds.
- `set_cursor_name_null_name` - a null `CursorName` is `HY009` (DM-screened).
- `set_cursor_name_negative_length` - a negative `NameLength` other than `SQL_NTS` is `HY090` (DM-screened).
- `set_cursor_name_null_handle` - a null statement handle is `SQL_INVALID_HANDLE` (DM-screened).
- `set_cursor_name_after_free` - a stale statement handle is `SQL_INVALID_HANDLE` (DM-screened).

## Expected outcomes
| Call | Return | SQLSTATE | Match |
| --- | --- | --- | --- |
| `set_cursor_name_allocated_statement` / `prepared_statement` | SQL_SUCCESS | - | return |
| `set_cursor_name_rename_same_statement` first two calls | SQL_SUCCESS | - | return |
| `set_cursor_name_rename_same_statement` stmt2 `rename_second` | SQL_ERROR | 3C000 | return, sql_state |
| `set_cursor_name_executed_cursor` | SQL_ERROR | 24000 (DM) | return, sql_state |
| `set_cursor_name_after_fetch` | SQL_ERROR | 24000 (DM) | return, sql_state |
| `set_cursor_name_after_close_cursor` / `after_free_stmt_close` | SQL_SUCCESS | - | return |
| `set_cursor_name_duplicate` second call | SQL_ERROR | 3C000 | return, sql_state |
| `set_cursor_name_duplicate_case_variant` second call | SQL_ERROR | 3C000 | return, sql_state |
| `set_cursor_name_sqlcur_prefix` / `sql_cur_prefix` | SQL_ERROR | 34000 | return, sql_state |
| `set_cursor_name_empty` | SQL_ERROR | 34000 (DM) | return, sql_state |
| `set_cursor_name_explicit_length` first call | SQL_SUCCESS | - | return |
| `set_cursor_name_explicit_length` stmt2 `prefix` | SQL_ERROR | 3C000 | return, sql_state |
| `set_cursor_name_length_18` .. `_128` | SQL_SUCCESS | - | return |
| `set_cursor_name_length_129` / `_256` / `_512` | SQL_ERROR | 34000 | return, sql_state |
| `set_cursor_name_persists_after_close_cursor` stmt2 | SQL_ERROR | 3C000 | return, sql_state |
| `set_cursor_name_released_on_free_handle` stmt2 | SQL_SUCCESS | - | return |
| `set_cursor_name_null_name` | SQL_ERROR | HY009 (DM) | return, sql_state |
| `set_cursor_name_negative_length` | SQL_ERROR | HY090 (DM) | return, sql_state |
| `set_cursor_name_null_handle` / `after_free` | SQL_INVALID_HANDLE | - | return |

## Replay plan
- `DriverApi` methods needed: none exists for `SQLSetCursorName`. Add
  `set_cursor_name(&self, stmt: SQLHSTMT, name: Option<&mut [u8]>,
  name_length: SQLSMALLINT) -> SQLRETURN` (entrypoint minus the `SQL` prefix).
  `None` is a null `CursorName`; `name_length` is the recorded `nameLength`
  (`SQL_NTS` when absent). The recorded `appliedName` is reference-only.
- Call decoding: the handle is `"stmt"` / `"stmt2"` / `"null"`; `cursorName`
  is text or null. A null handle goes to the driver (direct-FFI callers see
  `SQL_INVALID_HANDLE`); in the capture the DM screens it.
- Second statement: `ReplayState` tracks one statement and rejects a second
  allocation today. Extend it with a `stmt2` slot so the six two-statement
  scenarios can replay: `set_cursor_name_rename_same_statement`,
  `set_cursor_name_duplicate`, `set_cursor_name_duplicate_case_variant`,
  `set_cursor_name_explicit_length`,
  `set_cursor_name_persists_after_close_cursor`, and
  `set_cursor_name_released_on_free_handle`. The second `alloc_stmt` step has
  no label in `args`; allocate it in step order.
- Replay test location and scenario filter: `test-harness/src/function_baseline_replay.rs`
  (`--replay`), filtering the 20 `flex`/`portable` scenarios above. The seven
  `dm` scenarios are reference-only.
- Registry: `"SQLSetCursorName"` is added to `KNOWN_CALLS` in this fixture
  commit and deliberately **not** to `SUPPORTED_CALLS`. When the entrypoint
  lands, add it to `SUPPORTED_CALLS` with an `execute_step` arm.
- `PENDING_REPLAY` entries this spec adds or removes: none. The 20 portable
  scenarios are auto-pending on the missing replay mapping.
- Golden list: when the mapping and second-statement slot land and the 20
  scenarios go green, add them to
  `replayable_scenarios_are_the_expected_set`; that test deliberately fails
  until the new replayable set is acknowledged.
- Assertions: `step_matches`; `match` is `["return"]` for every success and
  `["return", "sql_state"]` for `34000`, `3C000`, `24000`, `HY009`, and
  `HY090`. No `result` field is matched. DM scenarios assert only the return.
- Scenario outcomes: 20 flex/portable auto-pending (no mapping yet); 7
  flex/dm reference-only (`executed_cursor`, `after_fetch`, `empty`,
  `null_name`, `negative_length`, `null_handle`, `after_free`).

## Conflicts / pending
- The reference lists both `01004` (truncate to the driver maximum) and
  `34000` (over the driver maximum) for an over-length name. The SQL Server
  driver rejects with `34000` and never truncates; this is a documented
  driver-defined choice, not a reference/capture conflict. The host should
  mirror the captured 128-character maximum and `34000`.
- The captured `24000` for the executed and positioned states and the `34000`
  for the empty name carry the Driver Manager's message, so the DM screens
  those calls before the SQL Server driver. The reference still requires
  `24000` for an executed or cursor-positioned statement; the host should
  implement that rule for direct-FFI callers and cover it in the SDK tier,
  but this fixture does not replay it. These three scenarios are classified
  `dm`.
- `SQLGetCursorName` is out of scope and is not used by any flex/portable
  scenario; the stored name is proved only through duplicate/rename/free
  transitions.
