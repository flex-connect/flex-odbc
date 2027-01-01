# SQLGetStmtAttr (Phase 5)

## Reference
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetstmtattr-function?view=sql-server-ver17

## Reference digest
Verbatim from the page above. Do not paraphrase.

### Syntax
```cpp
SQLRETURN SQLGetStmtAttr(
     SQLHSTMT        StatementHandle,
     SQLINTEGER      Attribute,
     SQLPOINTER      ValuePtr,
     SQLINTEGER      BufferLength,
     SQLINTEGER *    StringLengthPtr);
```

### Arguments
*StatementHandle* [Input] Statement handle.

*Attribute* [Input] Attribute to retrieve.

*ValuePtr* [Output] Pointer to a buffer in which to return the value of the
attribute specified in *Attribute*.

If *ValuePtr* is NULL, *StringLengthPtr* will still return the total number of
bytes (excluding the null-termination character for character data) available to
return in the buffer pointed to by *ValuePtr*.

*BufferLength* [Input] If *Attribute* is an ODBC-defined attribute and
*ValuePtr* points to a character string or a binary buffer, this argument
should be the length of \**ValuePtr*. If *Attribute* is an ODBC-defined
attribute and \**ValuePtr* is an integer, *BufferLength* is ignored. If the
value returned in *\*ValuePtr* is a Unicode string (when calling
**SQLGetStmtAttrW**), the *BufferLength* argument must be an even number.

*StringLengthPtr* [Output] A pointer to a buffer in which to return the total
number of bytes (excluding the null-termination character) available to return
in *\*ValuePtr*. If the attribute value is a character string, and the number
of bytes available to return is greater than or equal to *BufferLength*, the
data in *\*ValuePtr* is truncated to *BufferLength* minus the length of a
null-termination character and is null-terminated by the driver.

### Returns
SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_ERROR, or SQL_INVALID_HANDLE.

### SQLSTATE
When **SQLGetStmtAttr** returns SQL_ERROR or SQL_SUCCESS_WITH_INFO, an
associated SQLSTATE value may be obtained by calling **SQLGetDiagRec** with a
*HandleType* of SQL_HANDLE_STMT and a *Handle* of *StatementHandle*. The
following table lists the SQLSTATE values commonly returned by
**SQLGetStmtAttr** and explains each one in the context of this function; the
notation "(DM)" precedes the descriptions of SQLSTATEs returned by the Driver
Manager. The return code associated with each SQLSTATE value is SQL_ERROR,
unless noted otherwise.

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01000 | General warning | Driver-specific informational message. (Function returns SQL_SUCCESS_WITH_INFO.) |
| 01004 | String data, right truncated | The data returned in *\*ValuePtr* was truncated to be *BufferLength* minus the length of a null-termination character. The length of the untruncated string value is returned in \**StringLengthPtr*. (Function returns SQL_SUCCESS_WITH_INFO.) |
| 24000 | Invalid cursor state | The argument *Attribute* was SQL_ATTR_ROW_NUMBER and the cursor was not open, or the cursor was positioned before the start of the result set or after the end of the result set. |
| HY000 | General error | An error occurred for which there was no specific SQLSTATE and for which no implementation-specific SQLSTATE was defined. The error message returned by **SQLGetDiagRec** in the argument *MessageText* describes the error and its cause. |
| HY001 | Memory allocation error | The driver was unable to allocate memory required to support execution or completion of the function. |
| HY010 | Function sequence error | (DM) An asynchronously executing function was called for the connection handle that is associated with the *StatementHandle*. This asynchronous function was still executing when the **SQLGetStmtAttr** function was called. (DM) An asynchronously executing function was called for the *StatementHandle* and was still executing when this function was called. (DM) **SQLExecute**, **SQLExecDirect**, **SQLBulkOperations**, or **SQLSetPos** was called for the *StatementHandle* and returned SQL_NEED_DATA. This function was called before data was sent for all data-at-execution parameters or columns. |
| HY013 | Memory management error | The function call could not be processed because the underlying memory objects could not be accessed, possibly because of low memory conditions. |
| HY090 | Invalid string or buffer length | *(DM) \*ValuePtr* is a character string, and BufferLength was less than zero, but not equal to SQL_NTS. |
| HY092 | Invalid attribute/option identifier | The value specified for the argument *Attribute* was not valid for the version of ODBC supported by the driver. |
| HY109 | Invalid cursor position | The *Attribute* argument was SQL_ATTR_ROW_NUMBER and the row had been deleted or could not be fetched. |
| HY117 | Connection is suspended due to unknown transaction state. Only disconnect and read-only functions are allowed. | (DM) For more information about suspended state, see [SQLEndTran Function](sqlendtran-function). |
| HYC00 | Optional feature not implemented | The value specified for the argument *Attribute* was a valid ODBC statement attribute for the version of ODBC supported by the driver, but was not supported by the driver. |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. The connection timeout period is set through **SQLSetConnectAttr**, SQL_ATTR_CONNECTION_TIMEOUT. |
| IM001 | Driver does not support this function | (DM) The driver corresponding to the *StatementHandle* does not support the function. |

### Comments (applicable rules)
A call to **SQLGetStmtAttr** returns in *\*ValuePtr* the value of the statement
attribute specified in *Attribute*. That value can either be a SQLULEN value or
a null-terminated character string. If the value is a SQLULEN value, some
drivers may only write the lower 32-bit or 16-bit of a buffer and leave the
higher-order bit unchanged. Therefore, applications should use a buffer of
SQLULEN and initialize the value to 0 before calling this function. Also, the
*BufferLength* and *StringLengthPtr* arguments are not used.

The following statement attributes are read-only, so can be retrieved by
**SQLGetStmtAttr**, but not set by **SQLSetStmtAttr**:

- SQL_ATTR_IMP_PARAM_DESC
- SQL_ATTR_IMP_ROW_DESC
- SQL_ATTR_ROW_NUMBER

## Scope

`SQL_ATTR_ROW_NUMBER` stays host-owned (ADR 0012 decision 2): it is answered
from the statement's cursor and sends no sidecar frame. The other statement
attribute gets forward to the sidecar by raw ODBC identifier under the ADR 0012
contract (see `docs/test-specs/phase-5/sql-attributes.md`), which owns the
stored value or the `HYC00`/`HY092` rejection. The host still owns the output
width, the `SQL_INVALID_HANDLE` handle/connection gate, and the `HY092`
set-side rejection for `SQL_ATTR_ROW_NUMBER` (it is read-only). No SQL Server
capture applies to the row number; the direct-FFI conformance tests are the
contract. This spec covers only the row-number behavior the reference defines;
the forwarded gets and the set-side rejections are pinned by
`docs/test-specs/phase-5/sql-attributes.md`.

The reference's rule for `SQL_ATTR_ROW_NUMBER` is:

- `SQL_SUCCESS` with the 1-based number of the current row while a row is
  positioned.
- `SQL_ERROR`/`24000` when the cursor is not open, or is positioned before the
  start of the result set or after the end of the result set.

The host states map as follows. A statement has no open cursor when it was
never prepared, was only prepared, was executed as a non-query, or had its
cursor closed with `SQLCloseCursor` or `SQLFreeStmt(SQL_CLOSE)`. A successful
`SQLExecDirect`/`SQLExecute` of a query opens the cursor before the first row.
After `SQLFetch` returns a row the cursor is positioned on that row. After
`SQLFetch` returns `SQL_NO_DATA` it is past the end, and further fetches stay
`SQL_NO_DATA`.

The value is written at `SQLULEN` width; `BufferLength` and `StringLengthPtr`
are ignored. `SQLGetStmtAttrW` inherits this behavior (see
`docs/test-specs/phase-5/wide-attributes.md`).

Out of scope: `HY109` (a forward-only cursor never deletes or skips a row) and
the set-side `HY092`, which stay as already specified.

## Scenarios
- `get_stmt_attr_row_number_never_prepared` - an allocated statement with no query has no cursor, so the get is `SQL_ERROR`/`24000`.
- `get_stmt_attr_row_number_prepared_not_executed` - a successful `SQLPrepare` opens no cursor, so the get is `SQL_ERROR`/`24000`.
- `get_stmt_attr_row_number_executed_not_fetched` - a successful query execute opens the cursor before the first row, so the get is `SQL_ERROR`/`24000`.
- `get_stmt_attr_row_number_positioned` - for an uncapped result with at least two rows, after the first and second successful `SQLFetch` calls the get is `SQL_SUCCESS` with `SQLULEN` 1 and 2.
- `get_stmt_attr_row_number_past_end` - after `SQLFetch` returns `SQL_NO_DATA` the cursor is past the end, so the get is `SQL_ERROR`/`24000`, and a repeated fetch stays `SQL_NO_DATA` and the get stays `24000`.
- `get_stmt_attr_row_number_closed_cursor` - after `SQLCloseCursor` (and again after `SQLFreeStmt(SQL_CLOSE)`) there is no cursor, so the get is `SQL_ERROR`/`24000`.
- `get_stmt_attr_row_number_non_query` - a successful non-query execute (the harness's `set nocount on`) installs no result set, so the get is `SQL_ERROR`/`24000`.

## Expected outcomes
| Scenario | State | Return | SQLSTATE | Output |
| --- | --- | --- | --- | --- |
| `get_stmt_attr_row_number_never_prepared` | allocated, no query | `SQL_ERROR` | `24000` | not asserted |
| `get_stmt_attr_row_number_prepared_not_executed` | `SQLPrepare` of a select | `SQL_ERROR` | `24000` | not asserted |
| `get_stmt_attr_row_number_executed_not_fetched` | executed select, no fetch | `SQL_ERROR` | `24000` | not asserted |
| `get_stmt_attr_row_number_positioned` | after fetch 1 / fetch 2 | `SQL_SUCCESS` | — | `SQLULEN` 1 / 2 |
| `get_stmt_attr_row_number_past_end` | `SQLFetch` returned `SQL_NO_DATA` | `SQL_ERROR` | `24000` | not asserted |
| `get_stmt_attr_row_number_closed_cursor` | after `SQLCloseCursor` / `SQLFreeStmt(SQL_CLOSE)` | `SQL_ERROR` | `24000` | not asserted |
| `get_stmt_attr_row_number_non_query` | successful non-query execute | `SQL_ERROR` | `24000` | not asserted |

Every scenario is `none` / `portable`: host-local, no `ScenarioDefinition` and
no capture. The output buffer is not asserted on error because the reference
does not define its contents.

The forwarded gets (ADR 0012) are the same entrypoint but a different contract:
the host sends `GetAttributeRequest { scope = statement, connection_id,
statement_id, attribute }`, maps the `AttributeResponse` value at the
attribute's output width, and maps a failure's `sql_state`/`error_message` to
`SQL_ERROR`. A transport failure is `SQL_ERROR`/`08S01`; a malformed reply is
`SQL_ERROR`/`HY000`. They are tested in `statement_attributes.rs` per
`docs/test-specs/phase-5/sql-attributes.md`; no capture is added.

## Replay plan
- `DriverApi` methods needed: none. No `tools/sqlserver-baseline` scenario or
  function baseline is added; the behavior is host-defined.
- Replay test location and scenario filter: `test-harness/tests/statement_attributes.rs`
  (SDK conformance, direct FFI) for all seven scenarios; the same states for the
  ANSI entrypoint in `sdk/abi-tests/tests/statement.rs::attributes_through_the_dll`.
  No `--replay` scenario filter changes.
- `PENDING_REPLAY` entries this spec adds or removes: none. The golden
  `flex`/`portable` set is unchanged.
- Assertions: plain Rust `assert_eq!` on the return code and
  `expect_sqlstate(SQL_HANDLE_STMT, stmt, "24000", ...)`, not `step_matches`.
  `SQL_ATTR_ROW_NUMBER` is read at `SQLULEN` width with `BufferLength` set to
  `size_of::<SQLULEN>()` and `StringLengthPtr` ignored.
- Scenario outcomes: all seven are `replay: none` / `portability: portable`
  (host-local, no `ScenarioDefinition`); none is replayed by `--replay` and
  none is pending. The forwarded gets are the same classification and add no
  `ScenarioDefinition`.

## Conflicts / pending
- No reference/capture conflict. The reference is explicit and no capture
  exists; `SQL_ATTR_ROW_NUMBER` reports the positioned row and `24000` otherwise.
- `docs/archive/deferred.md` lists the former `SQL_SUCCESS`/0 host deviation as
  resolved; this spec records the reference behavior.
- `SQLGetStmtAttrW` has the identical behavior; the wide spec's `24000` note is
  updated to match. The forwarded gets are identical in the wide form because
  no accepted statement attribute is character-valued (ADR 0012 decision 1).
