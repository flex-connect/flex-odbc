# SQLSetPos (Phase 9)

This spec covers the `SQLSetPos` entrypoint for the four single-row operations
`SQL_POSITION`, `SQL_REFRESH`, `SQL_UPDATE`, and `SQL_DELETE` on an open static
snapshot, as frozen by ADR 0010 decision 13 **as amended by ADR 0041**
(capability-gated live cursors, key/row-number addressing, optimistic
concurrency via `SQL_CONCUR_ROWVER`/`SQL_CONCUR_VALUES`, the `01001` conflict,
the one-row `Page` splice on live UPDATE/REFRESH, host-owned
`SQL_ATTR_SIMULATE_CURSOR`, and the static+LOCK sensitivity correction). It is
**reference-derived with no SQL Server capture**: every scenario is a host-only
SDK conformance test and there is no `ScenarioDefinition`, no
`REQUIRED_SCENARIOS` name, and no `test-data/expected` entry. Do not add a
`tools/sqlserver-baseline` scenario for anything below.

**Merged task `static-cursor-self-update-detection`.** The row-lock, static
self-update detection, standard `SQLGetInfo` mask, and cross-page follow-up
REFRESH failure-branch revisions are frozen in
`docs/test-specs/phase-9/static-cursor-self-update-detection.md` (host-only,
ABI tests, mock knob). That spec supersedes the old statements below that
`SQL_LOCK_EXCLUSIVE`/`SQL_LOCK_UNLOCK` are always `HYC00`, that
`SQL_POSITION` never crosses the wire, and that the non-standard CA1/CRC
constants remain; the sections below are updated to match.

Scope: the validation order, the row status transitions, the capability gate
(`supports_set_pos`, and ADR 0041's `positioned_operations =
supports_static_cursor && supports_set_pos` (6 && 11) and live gate
`HelloResponse.supports_live_cursors = 26`), the concurrency rules that make
update/delete reachable (including ADR 0041's optimistic concurrencies), the
`HY090`/`21S02` update-value rules, the single-row `SQL_UPDATE` column
data-at-execution flow (`SQL_NEED_DATA`, `SQLParamData`, `SQLPutData`; the
shared flow is frozen in `docs/test-specs/phase-3/sql-param-data-put-data.md`
and the column cases are below), and the export / `SQLGetFunctions`
surface. Out of scope: `SQL_ADD` and `SQLBulkOperations`, the multirow form
(`RowNumber = 0`) with the row-operation array, and positioning on a
forward-only cursor (ADR 0040 owns bulk/multirow; ADR 0010 decision 13's
"Deferred" list). Optimistic
concurrency is no longer out of scope: ADR 0041 specifies it in the
capability-gated follow-up section below, which is **not yet implemented**.
The existing scenarios for a no-live sidecar keep their expectations except
the two Slice 1/3 corrections marked below; no behavior is implemented by this
spec revision.

## Reference

- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlsetpos-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlsetstmtattr-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlparamdata-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlputdata-function?view=sql-server-ver17

## Reference digest

Verbatim from the pages above (fetched 2026-12-12; the column
data-at-execution text from the `SQLSetPos`, `SQLParamData`, and `SQLPutData`
pages was fetched 2026-12-24). The page names the third argument *Operation*
(the task brief calls it `fOption`) and the fourth *LockType* (the brief calls
it `fLock`).

### Syntax

```cpp
SQLRETURN SQLSetPos(
     SQLHSTMT        StatementHandle,
     SQLSETPOSIROW   RowNumber,
     SQLUSMALLINT    Operation,
     SQLUSMALLINT    LockType);
```

### Returns

> SQL\_SUCCESS, SQL\_SUCCESS\_WITH\_INFO, SQL\_NEED\_DATA,
> SQL\_STILL\_EXECUTING, SQL\_ERROR, or SQL\_INVALID\_HANDLE.

### SQLSTATE (rows relied on, verbatim)

> | SQLSTATE | Error | Description |
> | --- | --- | --- |
> | 01000 | General warning | Driver-specific informational message. (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
> | 01001 | Cursor operation conflict | The *Operation* argument was SQL\_DELETE or SQL\_UPDATE, and no rows or more than one row were deleted or updated. ... (Function returns SQL\_SUCCESS\_WITH\_INFO.) The *Operation* argument was SQL\_DELETE or SQL\_UPDATE, and the operation failed because of optimistic concurrency. (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
> | 01004 | String data right truncation | The *Operation* argument was SQL\_REFRESH, and string or binary data returned for a column or columns with a data type of SQL\_C\_CHAR or SQL\_C\_BINARY resulted in the truncation of nonblank character or non-NULL binary data. |
> | 01S01 | Error in row | The *RowNumber* argument was 0, and an error occurred in one or more rows while performing the operation specified with the *Operation* argument. ... (This SQLSTATE is returned only when **SQLSetPos** is called after **SQLExtendedFetch**, if the driver is an ODBC *2.x* driver and the cursor library is not used.) |
> | 01S07 | Fractional truncation | The *Operation* argument was SQL\_REFRESH, the data type of the application buffer was not SQL\_C\_CHAR or SQL\_C\_BINARY, and the data returned to application buffers for one or more columns was truncated. ... (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
> | 07006 | Restricted data type attribute violation | The data value of a column in the result set could not be converted to the data type specified by *TargetType* in the call to **SQLBindCol**. |
> | 07009 | Invalid descriptor index | The argument *Operation* was SQL\_REFRESH or SQL\_UPDATE, and a column was bound with a column number greater than the number of columns in the result set. |
> | 21S02 | Degree of derived table does not match column list | The argument *Operation* was SQL\_UPDATE, and no columns were updatable because all columns were either unbound, read-only, or the value in the bound length/indicator buffer was SQL\_COLUMN\_IGNORE. |
> | 22001 | String data, right truncation | The *Operation* argument was SQL\_UPDATE, and the assignment of a character or binary value to a column resulted in the truncation of nonblank (for characters) or non-null (for binary) characters or bytes. |
> | 22003 | Numeric value out of range | The argument *Operation* was SQL\_UPDATE, and the assignment of a numeric value to a column in the result set caused the whole (as opposed to fractional) part of the number to be truncated. ... |
> | 24000 | Invalid cursor state | The *StatementHandle* was in an executed state, but no result set was associated with the *StatementHandle*. (DM) A cursor was open on the *StatementHandle*, but **SQLFetch** or **SQLFetchScroll** had not been called. A cursor was open on the *StatementHandle*, and **SQLFetch** or **SQLFetchScroll** had been called, but the cursor was positioned before the start of the result set or after the end of the result set. The argument *Operation* was SQL\_DELETE, SQL\_REFRESH, or SQL\_UPDATE, and the cursor was positioned before the start of the result set or after the end of the result set. |
> | HY000 | General error | An error occurred for which there was no specific SQLSTATE and for which no implementation-specific SQLSTATE was defined. ... |
> | HY001 | Memory allocation error | The driver was unable to allocate memory required to support execution or completion of the function. |
> | HY008 | Operation canceled | Asynchronous processing was enabled for the *StatementHandle*. ... |
> | HY010 | Function sequence error | (DM) ... (DM) The specified *StatementHandle* was not in an executed state. The function was called without first calling **SQLExecDirect**, **SQLExecute**, or a catalog function. ... |
> | HY011 | Attribute cannot be set now | (DM) The driver was an ODBC *2.x* driver; the SQL\_ATTR\_ROW\_STATUS\_PTR statement attribute was set; then **SQLSetPos** was called before **SQLFetch**, **SQLFetchScroll**, or **SQLExtendedFetch** was called. |
> | HY013 | Memory management error | The function call could not be processed because the underlying memory objects could not be accessed, possibly because of low memory conditions. |
> | HY090 | Invalid string or buffer length | The *Operation* argument was SQL\_UPDATE, a data value was a null pointer, and the column length value was not 0, SQL\_DATA\_AT\_EXEC, SQL\_COLUMN\_IGNORE, SQL\_NULL\_DATA, or less than or equal to SQL\_LEN\_DATA\_AT\_EXEC\_OFFSET. The *Operation* argument was SQL\_UPDATE; a data value was not a null pointer; the C data type was SQL\_C\_BINARY or SQL\_C\_CHAR; and the column length value was less than 0 but not equal to SQL\_DATA\_AT\_EXEC, SQL\_COLUMN\_IGNORE, SQL\_NTS, or SQL\_NULL\_DATA, or less than or equal to SQL\_LEN\_DATA\_AT\_EXEC\_OFFSET. ... |
> | HY092 | Invalid attribute identifier | (DM) The value specified for the *Operation* argument was invalid. (DM) The value specified for the *LockType* argument was invalid. The *Operation* argument was SQL\_UPDATE or SQL\_DELETE, and the SQL\_ATTR\_CONCURRENCY statement attribute was SQL\_ATTR\_CONCUR\_READ\_ONLY. |
> | HY107 | Row value out of range | The value specified for the argument *RowNumber* was greater than the number of rows in the rowset. |
> | HY109 | Invalid cursor position | The cursor associated with the *StatementHandle* was defined as forward-only, so the cursor could not be positioned within the rowset. ... The *Operation* argument was SQL\_UPDATE, SQL\_DELETE, or SQL\_REFRESH, and the row identified by the *RowNumber* argument had been deleted or had not been fetched. (DM) The *RowNumber* argument was 0, and the *Operation* argument was SQL\_POSITION. ... |
> | HY117 | Connection is suspended due to unknown transaction state. Only disconnect and read-only functions are allowed. | (DM) ... |
> | HYC00 | Optional feature not implemented | The driver or data source does not support the operation requested in the *Operation* argument or the *LockType* argument. |
> | HYT00 | Timeout expired | The query timeout period expired before the data source returned the result set. ... |
> | HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. ... |
> | IM001 | Driver does not support this function | (DM) The driver associated with the *StatementHandle* does not support the function. |
> | IM017 | Polling is disabled in asynchronous notification mode | Whenever the notification model is used, polling is disabled. |
> | IM018 | **SQLCompleteAsync** has not been called to complete the previous asynchronous operation on this handle. | ... |

### RowNumber argument rules (verbatim)

> The *RowNumber* argument specifies the number of the row in the rowset on
> which to perform the operation specified by the *Operation* argument. If
> *RowNumber* is 0, the operation applies to every row in the rowset.
> *RowNumber* must be a value from 0 to the number of rows in the rowset.
>
> Note
>
> In the C language, arrays are 0-based and the *RowNumber* argument is 1-based.
> ...
>
> All operations position the cursor on the row specified by *RowNumber*.

### Operation (fOption) argument rules (verbatim)

> | *Operation*argument | Operation |
> | --- | --- |
> | SQL\_POSITION | The driver positions the cursor on the row specified by *RowNumber*. The contents of the row status array pointed to by the SQL\_ATTR\_ROW\_OPERATION\_PTR statement attribute are ignored for the SQL\_POSITION *Operation*. |
> | SQL\_REFRESH | The driver positions the cursor on the row specified by *RowNumber* and refreshes data in the rowset buffers for that row. ... A successful refresh with **SQLSetPos** will not change a row status of SQL\_ROW\_DELETED. ... A successful refresh with **SQLSetPos** will change a row status of SQL\_ROW\_ADDED to SQL\_ROW\_SUCCESS (if the row status array exists). A successful refresh with **SQLSetPos** will change a row status of SQL\_ROW\_UPDATED to the row's new status (if the row status array exists). If an error occurs in a **SQLSetPos** operation on a row, the row status is set to SQL\_ROW\_ERROR (if the row status array exists). ... |
> | SQL\_UPDATE | The driver positions the cursor on the row specified by *RowNumber* and updates the underlying row of data with the values in the rowset buffers (the *TargetValuePtr* argument in **SQLBindCol**). It retrieves the lengths of the data from the length/indicator buffers (the *StrLen\_or\_IndPtr* argument in **SQLBindCol**). If the length of any column is SQL\_COLUMN\_IGNORE, the column is not updated. After updating the row, the driver changes the corresponding element of the row status array to SQL\_ROW\_UPDATED or SQL\_ROW\_SUCCESS\_WITH\_INFO (if the row status array exists). ... |
> | SQL\_DELETE | The driver positions the cursor on the row specified by *RowNumber* and deletes the underlying row of data. It changes the corresponding element of the row status array to SQL\_ROW\_DELETED. After the row has been deleted, the following are not valid for the row: positioned update and delete statements, calls to **SQLGetData**, and calls to **SQLSetPos** with *Operation* set to anything except SQL\_POSITION. ... |

Deprecation note (verbatim):

> The SQL\_ADD value for the *Operation* argument has been deprecated for ODBC
> *3.x*. ODBC *3.x* drivers will need to support SQL\_ADD for backward
> compatibility. This functionality has been replaced by a call to
> **SQLBulkOperations** with an *Operation* of SQL\_ADD. ...

### LockType (fLock) argument rules (verbatim)

> The *LockType* argument specifies the lock state of the row after
> **SQLSetPos** has been executed. If the driver is unable to lock the row
> either to perform the requested operation or to satisfy the *LockType*
> argument, it returns SQL\_ERROR and SQLSTATE 42000 (Syntax error or access
> violation).
>
> | *LockType*argument | Lock type |
> | --- | --- |
> | SQL\_LOCK\_NO\_CHANGE | The driver or data source ensures that the row is in the same locked or unlocked state as it was before **SQLSetPos** was called. ... |
> | SQL\_LOCK\_EXCLUSIVE | The driver or data source locks the row exclusively. ... |
> | SQL\_LOCK\_UNLOCK | The driver or data source unlocks the row. |

Concurrency use (verbatim):

> - If the application sets *LockType* to SQL\_LOCK\_NO\_CHANGE, the driver
>   guarantees that an update or delete operation will succeed only if the
>   application specified SQL\_CONCUR\_LOCK for the SQL\_ATTR\_CONCURRENCY
>   statement attribute.
> - If the application specifies SQL\_CONCUR\_ROWVER or SQL\_CONCUR\_VALUES for
>   the SQL\_ATTR\_CONCURRENCY statement attribute, the driver compares row
>   versions or values and rejects the operation if the row has changed since
>   the application fetched the row.
> - If the application specifies SQL\_CONCUR\_READ\_ONLY for the
>   SQL\_ATTR\_CONCURRENCY statement attribute, the driver rejects any update
>   or delete operation.

### Status array rules (verbatim)

> The row status array (as pointed to by the SQL\_DESC\_ARRAY\_STATUS\_PTR field
> in the IRD and the SQL\_ATTR\_ROW\_STATUS\_ARRAY statement attribute) contains
> status values for each row of data in the rowset. The driver sets the status
> values in this array after a call to **SQLFetch**, **SQLFetchScroll**,
> **SQLBulkOperations**, or **SQLSetPos**. ...
>
> If an error occurs that pertains to a single row, the driver:
>
> - Sets the element for the row in the row status array pointed to by the
>   SQL\_ATTR\_ROW\_STATUS\_PTR statement attribute to SQL\_ROW\_ERROR.
> - Posts one or more additional SQLSTATEs for the error in the error queue and
>   sets the SQL\_DIAG\_ROW\_NUMBER field in the diagnostic data structure.

`SQLSetPos` with `SQL_POSITION` and `RowNumber = 0` (verbatim):

> **SQLSetPos** with an *Operation* of SQL\_POSITION and a *RowNumber* equal to
> 0 will return SQLSTATE HY109 (Invalid cursor position).

### SQLSetStmtAttr `SQL_ATTR_CONCURRENCY` digest (verbatim)

Attribute rule:

> **SQL\_ATTR\_CONCURRENCY** (ODBC 2.0) An SQLULEN value that specifies the
> cursor concurrency: SQL\_CONCUR\_READ\_ONLY = Cursor is read-only. No updates
> are allowed. SQL\_CONCUR\_LOCK = Cursor uses the lowest level of locking
> sufficient to ensure that the row can be updated. SQL\_CONCUR\_ROWVER =
> Cursor uses optimistic concurrency control, comparing row versions ...
> SQL\_CONCUR\_VALUES = Cursor uses optimistic concurrency control, comparing
> values. The default value for SQL\_ATTR\_CONCURRENCY is
> SQL\_CONCUR\_READ\_ONLY. This attribute cannot be specified for an open
> cursor. ... If the specified concurrency is not supported by the data source,
> the driver substitutes a different concurrency and returns SQLSTATE 01S02
> (Option value changed). For SQL\_CONCUR\_VALUES, the driver substitutes
> SQL\_CONCUR\_ROWVER, and vice versa. For SQL\_CONCUR\_LOCK, the driver
> substitutes, in order, SQL\_CONCUR\_ROWVER or SQL\_CONCUR\_VALUES.

SQLSTATE row used here:

> | 01S02 | Option value changed | The driver did not support the value specified in *ValuePtr*, or the value specified in *ValuePtr* was invalid because of implementation working conditions, so the driver substituted a similar value. (**SQLGetStmtAttr** can be called to determine the temporarily substituted value.) The substitute value is valid for the *StatementHandle* until the cursor is closed, at which point the statement attribute reverts to its previous value. The statement attributes that can be changed are: SQL\_ATTR\_CONCURRENCY ... (Function returns SQL\_SUCCESS\_WITH\_INFO.) |

### Column data-at-execution (`SQLSetPos` "Updating Data Using SQLSetPos", `SQLParamData`, `SQLPutData`)

Verbatim from the `SQLSetPos` page ("Updating Data Using SQLSetPos"):

- "An application can pass the value for a column either in the bound data
  buffer or with one or more calls to SQLPutData. Columns whose data is passed
  with SQLPutData are known as data-at-execution columns. These are commonly
  used to send data for SQL_LONGVARBINARY and SQL_LONGVARCHAR columns and can
  be mixed with other columns."
- Step 1: "For data-at-execution columns, the application places an
  application-defined value, such as the column number, in the
  \**TargetValuePtr* buffer. The value can be used later to identify the
  column. The application places the result of the SQL_LEN_DATA_AT_EXEC(*length*)
  macro in the \**StrLen_or_IndPtr* buffer ..."
- Step 2: "Calls SQLSetPos with the Operation argument set to SQL_UPDATE to
  update the row of data. - If there are no data-at-execution columns, the
  process is complete. - If there are any data-at-execution columns, the
  function returns SQL_NEED_DATA and proceeds to step 3."
- Step 3: "Calls SQLParamData to retrieve the address of the \**TargetValuePtr*
  buffer for the first data-at-execution column to be processed. SQLParamData
  returns SQL_NEED_DATA. The application retrieves the application-defined
  value from the \**TargetValuePtr* buffer." Note: "Data-at-execution columns
  are columns in a rowset for which data will be sent with SQLPutData when a
  row is updated with SQLSetPos. They are bound with SQLBindCol. The value
  returned by SQLParamData is the address of the row in the \**TargetValuePtr*
  buffer that is being processed."
- Step 4: "The application calls SQLPutData one or more times to send data for
  the column. More than one call is needed if all the data value cannot be
  returned in the \**TargetValuePtr* buffer specified in SQLPutData; multiple
  calls to SQLPutData for the same column are allowed only when sending
  character C data to a column with a character, binary, or data
  source-specific data type or when sending binary C data to a column with a
  character, binary, or data source-specific data type."
- Step 5: "The application calls SQLParamData again to signal that all data
  has been sent for the column. - If there are more data-at-execution columns,
  SQLParamData returns SQL_NEED_DATA and the address of the TargetValuePtr
  buffer for the next data-at-execution column to be processed. The
  application repeats steps 4 and 5. - If there are no more data-at-execution
  columns, the process is complete. If the statement was executed
  successfully, SQLParamData returns SQL_SUCCESS or SQL_SUCCESS_WITH_INFO; if
  the execution failed, it returns SQL_ERROR. At this point, SQLParamData can
  return any SQLSTATE that can be returned by SQLSetPos."

Cancel/error rule: "If the operation is canceled or an error occurs in
SQLParamData or SQLPutData after SQLSetPos returns SQL_NEED_DATA and before
data is sent for all data-at-execution columns, the application can call only
SQLCancel, SQLGetDiagField, SQLGetDiagRec, SQLGetFunctions, SQLParamData, or
SQLPutData for the statement or the connection associated with the statement.
If it calls any other function for the statement or the connection associated
with the statement, the function returns SQL_ERROR and SQLSTATE HY010 (Function
sequence error)." "If the application calls SQLCancel while the driver still
needs data for data-at-execution columns, the driver cancels the operation. The
application can then call SQLSetPos again; canceling does not affect the cursor
state or the current cursor position."

Verbatim from the `SQLParamData` page:

- "If the driver requires column data, the driver returns in the *ValuePtrPtr
  buffer the address that the column was originally bound to, as follows:
  Bound Address + Binding Offset + ((Row Number - 1) x Element Size) where
  Bound Address = address specified with TargetValuePtr in SQLBindCol; Binding
  Offset = value stored at address specified with SQL_ATTR_ROW_BIND_OFFSET_PTR;
  Row Number = the 1-based number of the row in the rowset. For single-row
  fetches, which are the default, this is 1; Element Size = the value of the
  SQL_ATTR_ROW_BIND_TYPE statement attribute for both data and length/indicator
  buffers."
- "After all the data has been sent for the column or parameter, the
  application calls SQLParamData again. If SQLParamData again returns
  SQL_NEED_DATA, data must be sent for another parameter or column. ... If all
  data-at-execution data has been sent for all parameters or columns, then
  SQLParamData returns SQL_SUCCESS or SQL_SUCCESS_WITH_INFO, the value in
  *ValuePtrPtr is undefined, and the SQL statement can be executed or the
  SQLBulkOperations or SQLSetPos call can be processed."
- "If SQLParamData is called while sending data for a column being updated or
  added with SQLBulkOperations or being updated with SQLSetPos, it can return
  any SQLSTATE that can be returned by SQLBulkOperations or SQLSetPos."

Verbatim from the `SQLPutData` page:

- "SQLPutData can be called to supply data-at-execution data for two uses:
  parameter data to be used in a call to SQLExecute or SQLExecDirect, or column
  data to be used when a row is updated or added with SQLBulkOperations or is
  updated by a call to SQLSetPos."
- "If SQLPutData is called while sending data for a column being updated or
  added with SQLBulkOperations or being updated with SQLSetPos, it can return
  any SQLSTATE that can be returned by SQLBulkOperations or SQLSetPos."
- Chunking: "An application can use SQLPutData to send data in parts only when
  sending character C data to a column with a character, binary, or data
  source-specific data type or when sending binary C data to a column with a
  character, binary, or data source-specific data type. If SQLPutData is called
  more than once under any other conditions, it returns SQL_ERROR and SQLSTATE
  HY019 (Non-character and non-binary data sent in pieces)."
- SQLSTATE rows relied on (verbatim): `07S01` "A parameter value, set with
  SQLBindParameter, was SQL_DEFAULT_PARAM, and the corresponding parameter did
  not have a default value."; `HY009` "The argument DataPtr was a null pointer,
  and the argument StrLen_or_Ind was not 0, SQL_DEFAULT_PARAM, or
  SQL_NULL_DATA."; `HY019` as quoted above; `HY020` "SQLPutData was called more
  than once since the call that returned SQL_NEED_DATA, and in one of those
  calls, the StrLen_or_Ind argument contained SQL_NULL_DATA or
  SQL_DEFAULT_PARAM."; `HY090` "The argument DataPtr was not a null pointer, and
  the argument StrLen_or_Ind was less than 0 but not equal to SQL_NTS or
  SQL_NULL_DATA." The `SQLParamData` page's `HY010` row includes "SQLExecute,
  SQLExecDirect, SQLBulkOperations, or SQLSetPos was called for the
  StatementHandle and returned SQL_NEED_DATA. SQLCancel was called before data
  was sent for all data-at-execution parameters or columns."

## Design in force (ADR 0010 decision 13, as amended by ADR 0041)

Capability: the hello exchange gains `supports_set_pos` (field 11) on
`HelloRequest` and `HelloResponse`. `SQLSetPos` is exported and reported by
`SQLGetFunctions` (`SQL_API_SQLSETPOS = 68`) regardless of the capability.

Validation order (the reference leaves precedence open; the host fixes it):

1. statement not executed with an open cursor — `HY010`;
2. invalid `Operation`, or unknown `LockType` — `HY092`; `SQL_ADD` — `HYC00`;
3. no rowset positioned (before the start or past the end) — `24000`;
4. forward-only cursor — `HY109`;
5. `RowNumber = 0`: `SQL_POSITION` — `HY109`; multirow
   `SQL_REFRESH`/`SQL_UPDATE`/`SQL_DELETE` — `HYC00`;
6. `RowNumber` greater than the rowset size — `HY107`;
7. the target row status is `SQL_ROW_NOROW`/`SQL_ROW_DELETED` for
   REFRESH/UPDATE/DELETE, and for `SQL_POSITION` with a non-`NO_CHANGE` lock —
   `HY109`, and the element becomes `SQL_ROW_ERROR`;
8. UPDATE/DELETE on effective `SQL_CONCUR_READ_ONLY` — `HY092`;
9. REFRESH/UPDATE/DELETE, or any LockType other than `SQL_LOCK_NO_CHANGE`,
   without `supports_set_pos` — `HYC00`;
10. UPDATE value rules: `SQL_NULL_DATA` sends a null cell, `SQL_COLUMN_IGNORE`
    omits the column, an invalid negative length or a null data pointer with a
    nonzero length is `HY090`, a data-at-execution indicator
    (`SQL_DATA_AT_EXEC` or `SQL_LEN_DATA_AT_EXEC(length)` <=
    `SQL_LEN_DATA_AT_EXEC_OFFSET`) enters the column data-at-execution flow
    below; no updatable column is `21S02`.
11. **UPDATE bound-column conversion.** For each updatable bound column the
    `SQLBindCol` C value is converted to the column's SQL type with the shared
    C-to-SQL converter (the `SQLBindParameter` matrix): `SQL_C_DEFAULT`
    resolves to the bound SQL type's default C type (`SqlType::default_c_type`)
    before classification; a `SQL_C_NUMERIC` bound column reads its precision
    and scale from the **ARD** record (`SQL_DESC_PRECISION`/`SQL_DESC_SCALE`,
    default 38/0), never the struct's precision/scale bytes (the APD governs a
    `SQLBindParameter` parameter, the ARD a bound column); the struct's bytes
    are still decoded as the little-endian scaled integer and sign. An
    undefined source/target pair is `07006`, a defined but deferred pair is
    `HYC00` (D3), range/fraction rules give `22003`/`01S07`, the same SQLSTATEs
    as `SQLExecDirect`; a rejected conversion sends no `SetPosRequest` and
    sets `SQL_ROW_ERROR`.

**Single-row `SQL_UPDATE` column data-at-execution.** The reference steps
(digest above) with the driver-defined choices pinned here; the shared
`SQLParamData`/`SQLPutData` rules are in
`docs/test-specs/phase-3/sql-param-data-put-data.md`, and the multirow
`RowNumber = 0` / `SQL_ADD` alias column flow is in
`docs/test-specs/phase-10/sql-bulk-operations.md`.

- Only `SQL_UPDATE` reads bound values for data-at-execution. `SQL_POSITION`,
  `SQL_REFRESH`, and `SQL_DELETE` never enter `SQL_NEED_DATA` and ignore a
  data-at-execution indicator in a bound column.
- After the validation order above (steps 1–11, including `21S02`), if the
  target element's bound column has indicator `SQL_DATA_AT_EXEC` or
  `SQL_LEN_DATA_AT_EXEC(length)` (`<= SQL_LEN_DATA_AT_EXEC_OFFSET`),
  `SQLSetPos` returns `SQL_NEED_DATA` (99) without sending a `SetPosRequest`
  and without changing the status array, bound buffers, cursor position, or
  `SQL_ATTR_ROW_NUMBER`. A `SQL_COLUMN_IGNORE` or `SQL_NULL_DATA` cell is not a
  data-at-execution cell; column 0 is never one (driver-defined).
- `SQLParamData` reports the data-at-execution columns in ascending column
  number, returning `SQL_NEED_DATA` and writing the cell's bound address to
  `*ValuePtrPtr`: `Bound Address + Binding Offset + ((Row Number - 1) x
  Element Size)` with the existing host `bound_address`/`binding_element_size`
  rule (row-wise binding uses `SQL_ATTR_ROW_BIND_TYPE` for data and indicator
  buffers and applies the binding offset; column-wise binding uses
  `BufferLength` for `SQL_C_CHAR`/`SQL_C_WCHAR`/`SQL_C_BINARY` and the C type
  size otherwise). The application's application-defined value stays in the
  `TargetValuePtr` buffer at that address.
- `SQLPutData` supplies chunks under the parameter rules: character C data to
  a character/binary SQL target may be chunked, any other second call is
  `HY019`; `SQL_NULL_DATA` supplies a null cell (`HY020` for data after NULL or
  NULL after data); `SQL_DEFAULT_PARAM` is `07S01` (a column has no default);
  null `DataPtr` with non-zero length `HY009`; negative length other than
  `SQL_NTS`/`SQL_NULL_DATA` `HY090`; `SQLPutData` before the token or outside
  a sequence `HY010`; a second `SQLParamData` without `SQLPutData` `HY010`;
  null `ValuePtrPtr` while active `HY009`. `SQL_NEED_LONG_DATA_LEN` is `"N"`,
  so the macro length is ignored and `22001`/`22026` length checks do not
  apply.
- The final `SQLParamData` assembles the values and sends the same
  `SetPosRequest` as a direct `SQL_UPDATE`, returning its code: on success
  `SQL_SUCCESS` (or `SQL_SUCCESS_WITH_INFO` with a warning), status
  `SQL_ROW_UPDATED`, the buffered row refreshed and the cursor positioned on
  the target row (ADR 0010 decision 13); on failure the `UPDATE` SQLSTATE and
  `SQL_ROW_ERROR` (no request for a conversion error). The sequence is cleared
  whether the final operation succeeds or fails.
- `SQLCancel`/`SQLCancelHandle` during the sequence ends it with `SQL_SUCCESS`
  and no request, leaving cursor state, current position, status array, and
  bound buffers unchanged; `SQLSetPos` can be called again. While the sequence
  is open the statement is in `SQL_NEED_DATA`, so the call-lifetime gated
  entrypoints apply (statement entrypoints, `SQLSetConnectAttr`/
  `SQLSetConnectAttrW`, and the environment-wide `SQLSetEnvAttr` gate);
  `SQLParamData`, `SQLPutData`, and `SQLCancel` stay available.

`SQL_LOCK_EXCLUSIVE` and `SQL_LOCK_UNLOCK` are accepted with
`supports_set_pos` (no separate hello bit); the lock applies after the
operation, persists in the static snapshot until `SQL_LOCK_UNLOCK` or cursor
close, and is cleared by a delete. `SQL_POSITION` + lock crosses the wire;
`SQL_POSITION` + `SQL_LOCK_NO_CHANGE` stays host-local. Locking a deleted or
out-of-range target is `HY109` before any request. A sidecar lock failure maps
`42000`.

Concurrency: READ_ONLY stays the default. With `supports_set_pos` a static
cursor accepts `SQL_CONCUR_LOCK`; a requested VALUES/ROWVER substitutes LOCK
with `01S02`; without the capability any non-READ_ONLY request substitutes
READ_ONLY with `01S02`.

Status array: POSITION (including a lock-carrying POSITION) leaves the element
unchanged; REFRESH sets `SQL_ROW_SUCCESS`; UPDATE sets `SQL_ROW_UPDATED`;
DELETE sets `SQL_ROW_DELETED`; a failed operation sets `SQL_ROW_ERROR`. A null
status pointer is not an error. Static fetch reports the cursor's own changes:
`SQL_ROW_UPDATED` (current cells written) and `SQL_ROW_DELETED` (buffer
untouched, `SQLGetData` `HY109`, counts toward rows fetched); REFRESH clears an
updated mark and DELETE overrides it (see
`static-cursor-self-update-detection.md`). The reference's "successful refresh ... will not
change a row status of SQL_ROW_DELETED" is why REFRESH on a deleted row is a
failure (`HY109`) rather than a preserved status.

Positioning: every operation positions the cursor on `RowNumber` (ADR 0010
decision 13). `SQL_UPDATE` positions the cursor on the target row and refreshes
that row's buffered values from the updated row (reading the bound buffers at
`RowNumber`'s rowset element), so a following `SQLGetData` reads the new value
without an intervening `SQL_REFRESH` and `SQL_ATTR_ROW_NUMBER` reports the
target row. `SQL_DELETE` positions the cursor on the deleted row, so
`SQL_ATTR_ROW_NUMBER` and a following `SQLGetData` are `SQL_ERROR`/`HY109`
(ADR 0010 decision 15; the deleted row is not readable, not even the previously
current row). The fix scenarios below are frozen in
`docs/test-specs/phase-9/sqlsetpos-positioning.md`.

Wire: `Request.set_pos = 42` carries `SetPosRequest { connection_id,
statement_id, row_number (1-based absolute row), operation, lock_type,
repeated SetPosValue }`; `SetPosValue { column, value: Cell }`. `SQL_POSITION`
crosses the wire only when its `LockType` is not `SQL_LOCK_NO_CHANGE` (then the
request carries the operation and raw `lock_type` and no update values); a
plain `SQL_POSITION` never crosses the wire. The reply is `OperationResponse`:
a REFRESH reply carries a one-row `Page`; UPDATE/DELETE carry `affected_rows =
1`; POSITION + lock carries no page and no data work. The sidecar mutates its
snapshot in place (cells, delete tombstone, and per-row exclusive lock state); a
deleted row is tombstoned so a later REFRESH or lock of it is `HY109`.

### ADR 0041 amendments (capability-gated, NOT YET IMPLEMENTED)

> **Status: NOT YET IMPLEMENTED — implementation follow-up (ADR 0041 section
> 10, Slices 1-4).** The shipped design above remains the behavior for a
> sidecar without `supports_live_cursors = 26` and without `positioned_operations`
> (6 && 11), except the static+LOCK sensitivity and `SQL_CA1_POS_POSITION`
> corrections marked below (applied in Slices 1/3). No behavior is implemented
> by this spec revision.

- **Capabilities.** `HelloRequest.supports_live_cursors = 19` /
  `HelloResponse.supports_live_cursors = 26`; 26 requires
  `supports_static_cursor = 6` (26 without 6 is ignored); `positioned_operations
  = supports_static_cursor && supports_set_pos` (6 && 11). With 26 the live
  cursor types are keyset-driven (mixed when `SQL_ATTR_KEYSET_SIZE > 0`) and
  dynamic; static stays the snapshot. A 26-without-11 sidecar serves live
  cursors read-only: `SQLSetPos` `REFRESH`/`UPDATE`/`DELETE` stays `HYC00` and
  updatable concurrencies substitute `READ_ONLY` with `01S02`.
- **Addressing.** `SQL_POSITION` stays host-local. `SQL_REFRESH`,
  `SQL_UPDATE`, and `SQL_DELETE` send `SetPosRequest` when the sidecar
  advertises 11 (static or live). Static sends `row_number` = absolute
  snapshot row. Live sends `row_key` when the target row is in the host's one
  buffered `Page`, else `row_number` = 1-based absolute position resolved by
  the sidecar from its retained cursor state. Expected version/values come
  from the buffered page row when present, else the sidecar's last-delivered
  record for that row in the current rowset; the host keeps no rowset map.
  Conditional `SetPosRequest` fields: `row_key = 7`, `concurrency = 8`,
  `expected_version = 9`, `expected_values = 10`.
- **Concurrency.** `SQL_CONCUR_READ_ONLY`: `UPDATE`/`DELETE` `HY092` (unchanged).
  `SQL_CONCUR_LOCK`: accepted with 6 + 11 on any cursor type; request carries
  `concurrency = UNSPECIFIED` and no expected fields; the sidecar applies the
  operation unconditionally; gone row or keyset hole `HY109`; lock failure
  `42000`; failure status `SQL_ROW_ERROR`. `SQL_CONCUR_ROWVER` (26 + 6 + 11):
  `concurrency = ROWVER` and `expected_version` = the last-delivered
  `Row.version`; the sidecar compares it atomically with the current row's
  version. `SQL_CONCUR_VALUES` (26 + 6 + 11): `concurrency = VALUES` and
  `expected_values` = every result column's last-delivered cell (not the
  application's modified bound buffers); comparison rules: NULL equals NULL;
  integer/bit by value; decimal numerically (`1.0` equals `1.00`); approximate
  by IEEE-754 bit pattern; text, binary, and timestamp by exact bytes
  (trailing spaces significant). Without 26 + 6 + 11 the ADR 0010 decision 13
  fallback chain applies (no-live: `LOCK` with 6 + 11 else `READ_ONLY`, `01S02`;
  26 without 11: `READ_ONLY`, `01S02`).
- **`01001` conflict.** A version/value mismatch or a missing row performs no
  change and the sidecar replies `OperationStatus::SUCCESS_WITH_INFO`,
  `success = true`, `sql_state = "01001"`, `affected_rows = 0`. The host
  returns `SQL_SUCCESS_WITH_INFO` with `01001`, sets the target row's status to
  `SQL_ROW_ERROR`, sets `SQL_DIAG_ROW_NUMBER`, and leaves the buffered row and
  the sidecar row unchanged. If the encoded request would exceed
  `MAX_MESSAGE_SIZE`, the host returns `SQL_ERROR`/`HY000` without sending,
  leaving the session usable.
- **Live `SQL_UPDATE`.** The reply carries a one-row `Page` with the updated
  row (new cells, key, and version); the host splices that row into the target
  row's slot of the buffered page (`replace_rowset_row`) so a following
  `ROWVER`/`VALUES` operation uses the fresh token, leaving the page metadata
  (`first_row`/`row_count`/`has_more`) and the current position unchanged.
  Installing the fresh token after `SQL_UPDATE` is driver-defined. A
  static-only reply keeps `affected_rows = 1` and no page. On success the
  status is `SQL_ROW_UPDATED`; on `SQL_DELETE` it is `SQL_ROW_DELETED` (a keyset
  cursor keeps the key, so the next fetch shows the hole).
- **`SQL_REFRESH`.** The sidecar returns the current row as a one-row `Page`
  (cells, key, version, change); the host splices it into the target row's
  slot, writes bound buffers, sets status `SQL_ROW_SUCCESS` (or
  `SQL_ROW_SUCCESS_WITH_INFO` on a conversion warning), and updates its cached
  version/values for optimistic concurrency. Deleted/missing row `HY109` and
  status `SQL_ROW_ERROR`; a keyset hole is rejected with `HY109` before any
  request; a dynamic row no longer in the result set is `HY109`. For a static
  cursor the refresh replaces the snapshot row and its cached version/cells;
  static snapshot rows carry key/version, and static `ROWVER`/`VALUES` compare
  the snapshot version/cells with the underlying row.
- **`SQL_ATTR_SIMULATE_CURSOR` is host-owned.** ADR 0012's pass-through list
  loses it. State gates unchanged: open cursor `24000`, prepared `HY011`,
  before the value check; invalid value `HY024`. With 6 + 11:
  `SQL_SC_UNIQUE` `SQL_SUCCESS`; `SQL_SC_TRY_UNIQUE`/`SQL_SC_NON_UNIQUE`
  `SQL_SUCCESS_WITH_INFO`/`01S02` substituting and reading back
  `SQL_SC_UNIQUE`, restored on close. Without 6 + 11: `HYC00`.
  `SQL_CA2_SIMULATE_*` bits stay clear.
- **Static+LOCK sensitivity correction (Slice 1/3).** A static cursor with
  `SQL_CONCUR_LOCK` reads back `SQL_SENSITIVITY_UNSPECIFIED`, not `INSENSITIVE`,
  where LOCK is kept (static + 6 + 11 or live + 11); incapable sidecars keep
  `INSENSITIVE` on the read-only substitute. `SQL_ATTR_CURSOR_SENSITIVITY =
  INSENSITIVE` sets `SQL_CONCUR_READ_ONLY`.
- **`SQLGetInfo` correction (Slice 1/3).** `SQL_STATIC_CURSOR_ATTRIBUTES1`
  includes `SQL_CA1_POS_POSITION` whenever static is supported (6), even
  without 11; `POS_UPDATE`/`POS_DELETE`/`POS_REFRESH`/`LOCK_NO_CHANGE` still
  require 6 + 11. With 26 the cursor masks follow ADR 0041 section 7 (see
  `sql-fetch-scroll.md`); no `SQL_CA2_SIMULATE_*` bits anywhere.
- **Validation order.** The single-row validation order above is unchanged;
  `SQL_UPDATE` with no updatable column is `21S02`, lock failure `42000`,
  `RowNumber` past the rowset `HY107`, deleted/unfetched/forward-only target
  `HY109`, read-only update/delete or invalid operation/lock `HY092`, and
  no-capability/no-updatable support `HYC00`. Multirow `RowNumber = 0` and
  `SQL_ADD` remain ADR 0040's scope.

## Required implementation (coder)

Export / ABI:

- `SQLSetPos` (ANSI only; no wide form is defined) exported from
  `sdk/src/odbc/ffi/` with signature `(SQLHSTMT, SQLSETPOSIROW, SQLUSMALLINT,
  SQLUSMALLINT)`. Append the exact line `SQLSetPos` to the end of
  `sdk/abi-tests/exported-symbols.txt` (the list is append-ordered; its current
  tail is `SQLSetStmtAttr`, `SQLSetStmtAttrW`, `SQLGetStmtAttr`,
  `SQLGetStmtAttrW`, `SQLSetConnectAttr`, `SQLGetConnectAttrW`). The export list held 91 symbols before this slice, so
  the addition makes 92 (30 wide); the architect has already moved the stated
  counts to 92 in `docs/developer/odbc-support.md` line 4, `docs/developer/conformance-matrix.md`
  line 1, and `README.md` line 20, and `scripts/check-docs-export-surface.ps1`
  checks them. The conformance-matrix `SQLSetPos` row
  and the `docs/developer/odbc-support.md` "Supported" row already exist.
- `sdk/src/odbc/functions.rs`: change `SQL_API_SQLSETPOS = 68` from
  unsupported (`false`) to supported (`true`).
- Constants to add to `sdk/src/odbc/mod.rs` (values from the Windows SDK
  `sqlext.h`; `SQLSETPOSIROW` is `SQLULEN` (`UINT64` on `_WIN64`) — this spec
  supersedes the earlier `SQLUSMALLINT` parenthetical):
  `SQL_POSITION` 0, `SQL_REFRESH` 1, `SQL_UPDATE` 2, `SQL_DELETE` 3,
  `SQL_ADD` 4; `SQL_LOCK_NO_CHANGE` 0, `SQL_LOCK_EXCLUSIVE` 1,
  `SQL_LOCK_UNLOCK` 2; `SQL_ROW_DELETED` 1, `SQL_ROW_UPDATED` 2,
  `SQL_ROW_ADDED` 4; `SQL_COLUMN_IGNORE` (use the `sqlext.h` value verbatim;
  it was not readable in this environment). `SQL_ROW_SUCCESS`, `SQL_ROW_ERROR`,
  `SQL_ROW_NOROW`, and `SQL_CONCUR_LOCK` already exist. The standard CA1/CA2
  bit values are listed in `static-cursor-self-update-detection.md`: the old
  non-standard `SQL_CA1_POS_*`/`SQL_CA1_LOCK_NO_CHANGE`/`SQL_CA2_CRC_EXACT`
  host constants (`0x20/0x80/0x100/0x200/0x400`, `0x1000`) are corrected to
  `0x40/0x200/0x400/0x800/0x1000`, `0x2000` (and
  `SQL_CA2_CRC_APPROXIMATE` to `0x4000`); `SQL_CA1_LOCK_EXCLUSIVE` (`0x80`),
  `SQL_CA1_LOCK_UNLOCK` (`0x100`), `SQL_CA2_SENSITIVITY_UPDATES` (`0x40`),
  `SQL_CA2_SENSITIVITY_DELETIONS` (`0x20`), and `SQL_SS_UPDATES` (`0x4`)/
  `SQL_SS_DELETIONS` (`0x2`)/`SQL_SS_ADDITIONS` (`0x1`) are added.
- `SQLGetInfo` cursor masks, gated on static cursor + positioned updates
  (`supports_static_cursor && supports_set_pos`, 6 && 11): with the gate,
  `SQL_STATIC_CURSOR_ATTRIBUTES1` adds `SQL_CA1_LOCK_EXCLUSIVE` (`0x80`),
  `SQL_CA1_LOCK_UNLOCK` (`0x100`), `SQL_CA1_POS_UPDATE` (`0x400`),
  `SQL_CA1_POS_DELETE` (`0x800`), `SQL_CA1_POS_REFRESH` (`0x1000`), and
  `SQL_CA1_LOCK_NO_CHANGE` (`0x40`); `SQL_CA1_POS_POSITION` (`0x200`) is
  advertised whenever static is supported (6), even without
  `supports_set_pos` (ADR 0041 section 11 correction: `SQL_POSITION` is
  host-local and works without 11);
  `SQL_STATIC_CURSOR_ATTRIBUTES2` adds `SQL_CA2_LOCK_CONCURRENCY` (`0x2`)
  and `SQL_CA2_SENSITIVITY_UPDATES` (`0x40`) /
  `SQL_CA2_SENSITIVITY_DELETIONS` (`0x20`); `SQL_SCROLL_CONCURRENCY` adds
  `SQL_SCCO_LOCK` (`0x2`); `SQL_STATIC_SENSITIVITY` is
  `SQL_SS_UPDATES | SQL_SS_DELETIONS` (`0x6`); `SQL_ROW_UPDATES` is `"Y"`.
  Without the gate: `SQL_STATIC_SENSITIVITY` 0, `SQL_ROW_UPDATES` `"N"`, no
  lock or sensitivity bits; default static + bookmarks A1 `0x20F`, A2
  `0x2881`; set-pos A1 `0x1FCF`, A2 `0x28E3`; bulk A1 `0xF1FCF`, A2 `0x28E3`;
  bulk without set-pos A1 `0x8020F`, A2 `0x2881`; no-bookmarks A1 `0x207`;
  no-static 0/0. Forward-only keeps today's bits (A1 `0x1`, A2 `0x881`). With
  `supports_live_cursors = 26` the masks follow ADR 0041 section 7 (static
  adds `OPT_ROWVER_CONCURRENCY`/`OPT_VALUES_CONCURRENCY` with 26 + 6 + 11;
  keyset/dynamic masks per section 7; no `SQL_CA2_SIMULATE_*` bits anywhere).
  (Decision 13 spells the CA1 bits in the SDK's `SQL_CA1_POS_*` names. See
  Conflicts.)

Mock sidecar (`test-harness/src/bin/mock_sidecar.rs`) — human oracle only, no
baseline:

- hello: advertise `supports_set_pos: mode == "set-pos"` and in `bulk` mode
  (unless `MOCK_SIDECAR_BULK_NO_SET_POS`); every other mode (including the
  default `ok`) leaves it false, so the existing concurrency-substitution tests
  in `statement_attributes.rs` keep their current expectations.
- serve `request::Body::SetPos`: mutate `static_snapshots` in place. REFRESH
  returns a one-row `Page` at the absolute row; UPDATE applies the
  `SetPosValue` cells; DELETE tombstones the row so a later REFRESH/UPDATE/lock
  of it answers `HY109`; POSITION applies the lock only. The snapshot tracks a
  per-row exclusive-lock state: EXCLUSIVE/UNLOCK (idempotent) apply after the
  operation, DELETE clears the lock, and an unknown lock is `HY092`. Report
  lines are `set_pos row=<n> operation=<wire op> lock_type=<n>` and
  `set_pos_state row=<n> locked=<bool> deleted=<bool>`. The
  `MOCK_SIDECAR_SET_POS_REFRESH_FAIL` knob fails a follow-up REFRESH:
  `empty-page`, `no-data`, `error` (with `MOCK_SIDECAR_SQLSTATE`/
  `MOCK_SIDECAR_MESSAGE`), `unexpected`, `cursor-closed`, `hang`, or
  `transport` (first set-pos succeeds, mock exits before the next request).
  Details and failure-branch tests:
  `docs/test-specs/phase-9/static-cursor-self-update-detection.md`.
- `proto/driver.proto`: add `supports_set_pos = 11` to both hello messages,
  `set_pos = 42` to `Request.body`, the `SetPosRequest`/`SetPosValue` messages,
  and the operation enum.

ADR decision 13's remaining coder-owned surfaces (named by the existing
`docs/developer/conformance-matrix.md` `SQLSetPos` row; not authored here): the ABI test
`set_pos_through_the_dll`, the `set_pos` handler and `supports_set_pos` flag in
the Rust, C#, and Java CSV backends, and the sample dispatchers.

**ADR 0041 follow-up.** The live-cursor, optimistic-concurrency, and
`SQL_ATTR_SIMULATE_CURSOR` work is a separate implementation follow-up (ADR
0041 section 10, Slices 1-4: host + wire + mock, samples, existing-test
corrections, docs/operator-applied rule drafts). This spec revision is the
task's fixture commit and implements no behavior. Slice 1 updates the mock
sidecar with live mode, and Slice 3 updates the existing expectations named
above.

## Scenarios

Names follow the entrypoint without the `SQL` prefix (`set_pos`). One line per
scenario; all are host-only SDK conformance tests in
`test-harness/tests/statement_set_pos.rs`.

- `set_pos_update_then_refresh_reads_new_value` - capability on, static,
  `SQL_CONCUR_LOCK`, rowset 1: UPDATE the bound column to 42 -> `SQL_SUCCESS`,
  status `SQL_ROW_UPDATED`; REFRESH -> `SQL_SUCCESS`, status `SQL_ROW_SUCCESS`,
  bound value 42 (the snapshot mutated).
- `set_pos_refresh_preserves_value_and_sets_success` - capability on, static,
  fetch row 1; REFRESH -> `SQL_SUCCESS`, status `SQL_ROW_SUCCESS`, value still 1.
- `set_pos_delete_then_refresh_is_hy109` - capability on, static, fetch row 1;
  DELETE -> `SQL_SUCCESS`, status `SQL_ROW_DELETED`; REFRESH of the deleted row
  -> `SQL_ERROR`/`HY109`, status `SQL_ROW_ERROR`.
- `set_pos_position_succeeds_without_capability` - default mode (no
  `supports_set_pos`), static, rowset 1, fetch row 1; POSITION -> `SQL_SUCCESS`
  (host-local, never on the wire), status unchanged, a following
  `SQLGetData(1)` reads 1.
- `set_pos_position_zero_is_hy109` - `SQL_POSITION` with `RowNumber = 0` ->
  `SQL_ERROR`/`HY109`.
- `set_pos_multirow_without_bulk_is_hyc00` - `RowNumber = 0` with REFRESH and
  with UPDATE -> `SQL_ERROR`/`HYC00` (bulk deferred).
- `set_pos_row_number_beyond_rowset_is_hy107` - rowset 2, fetch; `RowNumber` 3
  -> `SQL_ERROR`/`HY107`.
- `set_pos_forward_only_is_hy109` - default forward-only cursor, fetch;
  POSITION and UPDATE -> `SQL_ERROR`/`HY109` (forward-only precedes the
  concurrency gate).
- `set_pos_no_cursor_is_hy010` - a never-executed statement -> `SQL_ERROR`/
  `HY010`.
- `set_pos_before_start_and_after_end_are_24000` - static cursor executed but
  not fetched: REFRESH -> `SQL_ERROR`/`24000`; then fetch six rows plus one
  `SQL_NO_DATA` (after end): DELETE -> `SQL_ERROR`/`24000`.
- `set_pos_invalid_operation_and_lock_are_hy092` - operation 99 -> `HY092`;
  valid operation with lock 99 -> `HY092` (before the positioned-row check).
- `set_pos_unsupported_locks_are_hyc00` - default mode (no
  `supports_set_pos`): `SQL_LOCK_EXCLUSIVE` and `SQL_LOCK_UNLOCK`, including
  with `SQL_POSITION`, -> `SQL_ERROR`/`HYC00`; with the capability they are
  accepted (new scenarios in `static-cursor-self-update-detection.md`).
- `set_pos_add_is_hyc00` - `SQL_ADD` -> `SQL_ERROR`/`HYC00`.
- `set_pos_update_delete_read_only_concurrency_is_hy092` - default READ_ONLY
  concurrency, static, fetch; UPDATE and DELETE -> `SQL_ERROR`/`HY092`.
- `set_pos_refresh_without_capability_is_hyc00` - default mode, static, fetch;
  REFRESH -> `SQL_ERROR`/`HYC00`.
- `set_pos_update_no_updatable_columns_is_21s02` - capability on, static, LOCK:
  UPDATE with no bound columns -> `SQL_ERROR`/`21S02`; then a bound column whose
  indicator is `SQL_COLUMN_IGNORE` -> `SQL_ERROR`/`21S02`.
- `set_pos_update_bound_default_converts` - capability on, static, LOCK, bind
  the integer column with `SQL_C_DEFAULT` and a 4-byte value 42: UPDATE ->
  `SQL_SUCCESS`, `SetPosRequest` cell integer 42.
- `set_pos_update_bound_numeric_uses_ard_scale` - bind the decimal column with
  `SQL_C_NUMERIC`, set the ARD `SQL_DESC_PRECISION` 5 / `SQL_DESC_SCALE` 2,
  struct mag 12345 with a deliberate struct scale byte 0: UPDATE ->
  `SQL_SUCCESS`, `SetPosRequest` cell decimal 123.45 (ARD scale governs).
- `set_pos_update_bound_numeric_struct_bytes_ignored` - `SQL_C_NUMERIC` bound
  column with ARD unset (default 38/0), struct precision byte 9 and scale byte
  7: UPDATE -> `SQL_SUCCESS`, cell value at scale 0; the struct bytes do not
  affect the conversion.
- `set_pos_update_bound_conversion_error_07006` - bind a character/date column
  with a C target the matrix does not define for that SQL type: UPDATE ->
  `SQL_ERROR`/`07006`, status `SQL_ROW_ERROR`, no `SetPosRequest`.
- `set_pos_update_bound_conversion_error_22003` - `SQL_C_NUMERIC` bound value
  whose whole digits do not fit the target decimal precision: UPDATE ->
  `SQL_ERROR`/`22003`, status `SQL_ROW_ERROR`, no `SetPosRequest`.
- `set_pos_update_negative_length_is_hy090` - capability on, static, LOCK, bind
  `SQL_C_CHAR`; indicator -7 (not a special value) -> UPDATE `SQL_ERROR`/
  `HY090`.
- `set_pos_update_data_at_execution_need_data` - capability on, static, LOCK,
  bind a column with indicator `SQL_LEN_DATA_AT_EXEC(0)` (-100) or
  `SQL_DATA_AT_EXEC`: UPDATE 1 returns `SQL_NEED_DATA` (99) with no
  `SetPosRequest`, status/buffers/current row unchanged; `SQLParamData` writes
  the bound `TargetValuePtr` address as the token and returns `SQL_NEED_DATA`;
  `SQLPutData` supplies the value (chunked); the final `SQLParamData` sends one
  `SetPosRequest` with the assembled value and returns `SQL_SUCCESS`; status
  `SQL_ROW_UPDATED`, `SQL_ATTR_ROW_NUMBER` 1, and a following `SQLGetData`
  reads the new value; an UPDATE with no data-at-execution cell never returns
  `SQL_NEED_DATA` (`DEF-2026-12-22-bulk-data-at-execution-need-data`).
- `set_pos_update_data_at_execution_multiple_columns_and_param_data_rules` -
  two data-at-execution bound columns: `SQLParamData` reports tokens in
  ascending column number and values are assembled into one `SetPosRequest`;
  character C data is concatenated across `SQLPutData` calls; a fixed-width C
  type second call is `HY019`; `SQL_NULL_DATA` sends a null cell;
  `SQL_DEFAULT_PARAM` is `07S01`; null `DataPtr` with non-zero length `HY009`;
  negative non-`SQL_NTS`/non-`SQL_NULL_DATA` length `HY090`; data after NULL
  (and NULL after data) `HY020`; `SQLPutData` before the token or outside a
  sequence `HY010`; a second `SQLParamData` without `SQLPutData` `HY010`; null
  `ValuePtrPtr` while active `HY009`; `SQL_NEED_LONG_DATA_LEN` is `"N"` so the
  macro length is ignored (`DEF-2026-12-22-bulk-data-at-execution-need-data`).
- `set_pos_update_data_at_execution_cancel_and_final_failure` - `SQLCancel`
  during the column sequence returns `SQL_SUCCESS` with no `SetPosRequest` and
  leaves cursor state/position, status array, and bound buffers unchanged; a
  later UPDATE succeeds; a final `SQLParamData` whose UPDATE fails returns that
  `UPDATE` SQLSTATE (for example a conversion error `07006`/`22003` or a
  sidecar failure) with status `SQL_ROW_ERROR` and no request for a conversion
  error; the sequence is cleared after failure
  (`DEF-2026-12-22-bulk-data-at-execution-need-data`).
- `set_pos_refresh_delete_and_position_ignore_data_at_execution_indicator` -
  capability on, static, LOCK, a bound column with a data-at-execution
  indicator: `SQL_POSITION`, `SQL_REFRESH`, and `SQL_DELETE` proceed with no
  `SQL_NEED_DATA` (values are not read for these operations)
  (`DEF-2026-12-22-bulk-data-at-execution-need-data`).
- `set_pos_null_status_pointer_succeeds` - capability on, static, LOCK, no
  `SQL_ATTR_ROW_STATUS_PTR`; UPDATE -> `SQL_SUCCESS` (a null status array is not
  an error).
- `set_pos_row_status_norow_target_is_hy109` - capability on, static, rowset 4
  over six rows, status array; second `NEXT` leaves `[SUCCESS, SUCCESS, NOROW,
  NOROW]`; REFRESH `RowNumber` 3 -> `SQL_ERROR`/`HY109`, status[2]
  `SQL_ROW_ERROR`.
- `set_pos_get_functions_reports_supported` - `SQLGetFunctions(dbc, 68)` ->
  `SQL_SUCCESS` with `SQL_TRUE` even without the capability.
- `set_pos_concurrency_with_capability` - capability on: set LOCK ->
  `SQL_SUCCESS`, read back LOCK; set VALUES -> `SQL_SUCCESS_WITH_INFO`/`01S02`,
  read back LOCK (ADR substitute).
- `set_pos_concurrency_without_capability` - default mode: set LOCK and set
  VALUES each `SQL_SUCCESS_WITH_INFO`/`01S02`, read back READ_ONLY.
- `set_pos_update_positions_on_row_and_refreshes_buffered_row` - fix scenario
  (`sqlsetpos-positioning.md`): rowset 2, fetch rows 1-2, bind column 1 as a
  two-element `SQL_C_SLONG` array, set element 1 to 42; UPDATE 2 -> status
  `[SUCCESS, UPDATED]`, `ROW_NUMBER` 2, `SQLGetData(1)` = 42 without REFRESH;
  POSITION 1 then `SQLGetData(1)` = 1.
- `set_pos_delete_positions_on_deleted_row` - fix scenario: rowset 2, fetch rows
  1-2; DELETE 2 -> status `[SUCCESS, DELETED]`, `ROW_NUMBER` `SQL_ERROR`/`HY109`,
  `SQLGetData(1)` `SQL_ERROR`/`HY109`.
- `set_pos_update_rowset_one_refreshes_buffered_row` - fix scenario: rowset 1,
  fetch row 1, bind 42, UPDATE 1 -> `SQL_SUCCESS`, `SQLGetData(1)` = 42 without
  REFRESH.
- `set_pos_update_row_wise_with_bind_offset_reads_target_element` - fix
  scenario: rowset 2, row-wise binding (stride 16) with a bind offset cell of 8
  and base addresses 8 bytes into padded arrays, fetch rows 1-2, set element 1
  to 42; UPDATE 2 -> status `[SUCCESS, UPDATED]`, `ROW_NUMBER` 2,
  `SQLGetData(1)` = 42 (element 1, not element 0); POSITION 1 then
  `SQLGetData(1)` = 1. Covers the row-wise and bind-offset addressing of
  `sqlsetpos-positioning.md` consequence 2.
- `set_pos_update_across_page_boundary_positions_target_row` - fix scenario:
  static, `SQL_CONCUR_LOCK`, query `select n from many_rows` (1250 rows; static
  page cap 500), rowset 600; `SQLFetchScroll(SQL_FETCH_NEXT)` brings rows 1-600
  across pages 1-500 and 501-1000 (buffered page 501-1000, current row 1),
  asserting `data[0] == 1`, `data[1] == 2`, `data[599] == 600` and statuses
  `SUCCESS`; set element 1 to 42, UPDATE 2 -> status `[SUCCESS, UPDATED]`,
  `ROW_NUMBER` 2, `SQLGetData(1)` = 42 without REFRESH; POSITION 501 then
  `SQLGetData(1)` = 501. Covers the O(one page) consequence 4 (ADR 0010
  decision 9).

### ADR 0041 follow-up scenarios (NOT YET IMPLEMENTED)

These are capability-gated host-only SDK conformance scenarios for ADR 0041
(Slices 1/3); none is implemented by this spec revision. Names follow the same
`set_pos` prefix; one line per scenario. No capture, no `ScenarioDefinition`,
no `REQUIRED_SCENARIOS` or baseline entry, no `PENDING_REPLAY` change.

- `set_pos_live_lock_unconditional` - 26 + 6 + 11, static/keyset/dynamic,
  `SQL_CONCUR_LOCK`, live row: UPDATE/DELETE -> `SQL_SUCCESS`, status
  `SQL_ROW_UPDATED`/`SQL_ROW_DELETED`; the request carries `concurrency =
  UNSPECIFIED` and no expected fields; gone row or keyset hole -> `HY109`;
  lock failure -> `42000`; failure status `SQL_ROW_ERROR`.
- `set_pos_live_rowver_compare` - 26 + 6 + 11, `SQL_CONCUR_ROWVER`:
  `expected_version` = last-delivered `Row.version`; match applies the
  UPDATE/DELETE; mismatch or missing row -> `SQL_SUCCESS_WITH_INFO`/`01001`,
  no change.
- `set_pos_live_values_compare` - 26 + 6 + 11, `SQL_CONCUR_VALUES`:
  `expected_values` = every result column's last-delivered cell; match applies;
  mismatch -> `01001`; comparison rules NULL = NULL, integer/bit by value,
  decimal numerically (`1.0` = `1.00`), approximate IEEE-754 bits,
  text/binary/timestamp exact bytes with trailing spaces significant.
- `set_pos_live_conflict_01001` - conflict -> `SQL_SUCCESS_WITH_INFO`/`01001`,
  target status `SQL_ROW_ERROR`, `SQL_DIAG_ROW_NUMBER` set, buffered row and
  sidecar row unchanged.
- `set_pos_live_update_splices_one_row_page` - live UPDATE reply one-row `Page`
  spliced into the target slot of the buffered page (fresh key/version);
  `first_row`/`row_count`/`has_more` and current position unchanged; status
  `SQL_ROW_UPDATED`; a following `ROWVER`/`VALUES` operation uses the fresh
  token; static-only reply keeps `affected_rows = 1` and no page.
- `set_pos_live_refresh_updates_token` - REFRESH one-row `Page` spliced; cached
  version/cells updated; status `SQL_ROW_SUCCESS` (or
  `SQL_ROW_SUCCESS_WITH_INFO`); deleted/missing `HY109` and `SQL_ROW_ERROR`;
  dynamic absent `HY109`; keyset hole rejected `HY109` before any request;
  static replaces the snapshot row and its cached version/cells.
- `set_pos_live_static_snapshot_rowver_values` - static snapshot `ROWVER`/
  `VALUES` compare the snapshot version/cells with the underlying row; REFRESH
  updates the snapshot's cached version/cells.
- `set_pos_live_values_oversize_hy000` - encoded request over
  `MAX_MESSAGE_SIZE` -> `SQL_ERROR`/`HY000` without sending; session usable.
- `set_pos_live_key_addressing_in_and_outside_page` - live target in the
  buffered page sends `row_key`; a target outside the page (block rowset
  spanning pages) sends `row_number` resolved by the sidecar; expected
  version/values from the buffered page or the sidecar's last-delivered
  record; host keeps no rowset map.
- `set_pos_live_validation_order_unchanged` - existing validation order kept:
  `21S02` (no updatable column), `42000` (lock failure), `HY107` (`RowNumber`
  past the rowset), `HY109` (deleted/unfetched/forward-only/hole), `HY092`
  (read-only update/delete, invalid operation/lock), `HYC00` (no positioned
  operations).
- `set_pos_live_26_without_11_is_hyc00` - 26 + 6 without 11: REFRESH/UPDATE/
  DELETE -> `SQL_ERROR`/`HYC00`; updatable concurrencies substitute `READ_ONLY`
  with `01S02`.
- `set_pos_static_lock_sensitivity_is_unspecified` - Slice 1/3 correction:
  no-live sidecar with 6 + 11, static + `SQL_CONCUR_LOCK` -> `SQL_SUCCESS`,
  read back `SQL_CONCUR_LOCK` and `SQL_SENSITIVITY_UNSPECIFIED`; an incapable
  sidecar substitutes `READ_ONLY` with `01S02` and reads back `INSENSITIVE`.
- `set_simulate_cursor_host_owned_with_6_11` - Slice 1/3 correction:
  `SQL_ATTR_SIMULATE_CURSOR` is host-owned; with 6 + 11 `SQL_SC_UNIQUE` ->
  `SQL_SUCCESS`, `SQL_SC_TRY_UNIQUE`/`SQL_SC_NON_UNIQUE` ->
  `SQL_SUCCESS_WITH_INFO`/`01S02` reading back `SQL_SC_UNIQUE` (restored on
  close); without 6 + 11 -> `HYC00`; open cursor `24000`, prepared `HY011`
  before the value check; invalid `HY024`; `SQL_CA2_SIMULATE_*` bits clear.
- `set_pos_live_26_without_6_ignored` - 26 without 6 is treated as no-live:
  no live cursor, no live concurrency, no live `SQLGetInfo` values.

## Expected outcomes

Result set: `select customer_id from customers order by customer_id` (six rows,
1-6). Expected return/SQLSTATE per scenario; no capture column because there is
no SQL Server capture.

| Scenario | Expected outcome (flex) |
| --- | --- |
| `set_pos_update_then_refresh_reads_new_value` | UPDATE `SQL_SUCCESS`, status UPDATED; REFRESH `SQL_SUCCESS`, status SUCCESS, value 42 |
| `set_pos_refresh_preserves_value_and_sets_success` | REFRESH `SQL_SUCCESS`, status SUCCESS, value 1 |
| `set_pos_delete_then_refresh_is_hy109` | DELETE `SQL_SUCCESS`, status DELETED; REFRESH `SQL_ERROR`/`HY109`, status ERROR |
| `set_pos_position_succeeds_without_capability` | POSITION `SQL_SUCCESS`, status unchanged, `SQLGetData` = 1 |
| `set_pos_position_zero_is_hy109` | `SQL_ERROR`/`HY109` |
| `set_pos_multirow_without_bulk_is_hyc00` | REFRESH and UPDATE `SQL_ERROR`/`HYC00` |
| `set_pos_row_number_beyond_rowset_is_hy107` | `SQL_ERROR`/`HY107` |
| `set_pos_forward_only_is_hy109` | POSITION and UPDATE `SQL_ERROR`/`HY109` |
| `set_pos_no_cursor_is_hy010` | `SQL_ERROR`/`HY010` |
| `set_pos_before_start_and_after_end_are_24000` | REFRESH before start and DELETE after end `SQL_ERROR`/`24000` |
| `set_pos_invalid_operation_and_lock_are_hy092` | `SQL_ERROR`/`HY092` for each |
| `set_pos_unsupported_locks_are_hyc00` | default mode EXCLUSIVE and UNLOCK (including POSITION) `SQL_ERROR`/`HYC00` |
| `set_pos_add_is_hyc00` | `SQL_ERROR`/`HYC00` |
| `set_pos_update_delete_read_only_concurrency_is_hy092` | UPDATE and DELETE `SQL_ERROR`/`HY092` |
| `set_pos_refresh_without_capability_is_hyc00` | `SQL_ERROR`/`HYC00` |
| `set_pos_update_no_updatable_columns_is_21s02` | `SQL_ERROR`/`21S02` for no bindings and for an ignored column |
| `set_pos_update_bound_default_converts` | UPDATE `SQL_SUCCESS`, `SetPosValue` integer 42 (`SQL_C_DEFAULT` resolves to the SQL type default C type) |
| `set_pos_update_bound_numeric_uses_ard_scale` | UPDATE `SQL_SUCCESS`, `SetPosValue` decimal 123.45 from ARD precision 5 / scale 2; struct scale byte ignored |
| `set_pos_update_bound_numeric_struct_bytes_ignored` | UPDATE `SQL_SUCCESS`, ARD default 38/0 governs, struct precision/scale bytes ignored |
| `set_pos_update_bound_conversion_error_07006` | UPDATE `SQL_ERROR`/`07006`, status `SQL_ROW_ERROR`, no request sent |
| `set_pos_update_bound_conversion_error_22003` | UPDATE `SQL_ERROR`/`22003`, status `SQL_ROW_ERROR`, no request sent |
| `set_pos_update_negative_length_is_hy090` | `SQL_ERROR`/`HY090` |
| `set_pos_update_data_at_execution_need_data` | `SQL_NEED_DATA` (99), no request; token = bound `TargetValuePtr` address; final `SQLParamData` sends `SetPosRequest` and returns `SQL_SUCCESS`; status `SQL_ROW_UPDATED`, new value readable; no-DAE call never `SQL_NEED_DATA` |
| `set_pos_update_data_at_execution_multiple_columns_and_param_data_rules` | ascending column tokens; values assembled; chunks concatenated; `HY019`/`07S01`/`HY009`/`HY090`/`HY020`/`HY010`; macro length ignored (`SQL_NEED_LONG_DATA_LEN` `"N"`) |
| `set_pos_update_data_at_execution_cancel_and_final_failure` | cancel `SQL_SUCCESS`, no request, cursor/status/buffers unchanged, retry works; final failure returns `UPDATE` SQLSTATE and `SQL_ROW_ERROR` |
| `set_pos_refresh_delete_and_position_ignore_data_at_execution_indicator` | POSITION/REFRESH/DELETE succeed without `SQL_NEED_DATA` |
| `set_pos_null_status_pointer_succeeds` | `SQL_SUCCESS` |
| `set_pos_row_status_norow_target_is_hy109` | `SQL_ERROR`/`HY109`, status[2] `SQL_ROW_ERROR` |
| `set_pos_get_functions_reports_supported` | `SQL_SUCCESS`, `SQL_TRUE` |
| `set_pos_concurrency_with_capability` | LOCK `SQL_SUCCESS`/LOCK; VALUES `01S02`/LOCK |
| `set_pos_concurrency_without_capability` | LOCK and VALUES `01S02`/READ_ONLY |
| `set_pos_update_positions_on_row_and_refreshes_buffered_row` | UPDATE `SQL_SUCCESS`, status `[SUCCESS, UPDATED]`, `ROW_NUMBER` 2, `SQLGetData` 42; POSITION 1 then `SQLGetData` 1 |
| `set_pos_delete_positions_on_deleted_row` | DELETE `SQL_SUCCESS`, status `[SUCCESS, DELETED]`, `ROW_NUMBER` `SQL_ERROR`/`HY109`, `SQLGetData` `SQL_ERROR`/`HY109` |
| `set_pos_update_rowset_one_refreshes_buffered_row` | UPDATE `SQL_SUCCESS`, `SQLGetData` 42 |
| `set_pos_update_row_wise_with_bind_offset_reads_target_element` | UPDATE `SQL_SUCCESS`, status `[SUCCESS, UPDATED]`, `ROW_NUMBER` 2, `SQLGetData` 42; POSITION 1 then `SQLGetData` 1 |
| `set_pos_update_across_page_boundary_positions_target_row` | UPDATE `SQL_SUCCESS`, status `[SUCCESS, UPDATED]`, `ROW_NUMBER` 2, `SQLGetData` 42; POSITION 501 then `SQLGetData` 501 |

### ADR 0041 follow-up expected outcomes (NOT YET IMPLEMENTED)

Every row below is host-only, no capture, and not yet implemented. Existing
scenarios above keep their expectations for a no-live sidecar, except the
`SQL_CA1_POS_POSITION` and static+LOCK sensitivity corrections applied in
Slices 1/3 (`set_pos_static_lock_sensitivity_is_unspecified`).

| Scenario | Expected outcome (flex) |
| --- | --- |
| `set_pos_live_lock_unconditional` | LOCK UPDATE/DELETE `SQL_SUCCESS`; unconditional; gone/hole `HY109`; lock failure `42000`; failure status `SQL_ROW_ERROR` |
| `set_pos_live_rowver_compare` | match applies; mismatch/missing `SQL_SUCCESS_WITH_INFO`/`01001`, no change |
| `set_pos_live_values_compare` | typed comparison rules; match applies; mismatch `SQL_SUCCESS_WITH_INFO`/`01001` |
| `set_pos_live_conflict_01001` | `SQL_SUCCESS_WITH_INFO`/`01001`, status `SQL_ROW_ERROR`, `SQL_DIAG_ROW_NUMBER` set, buffered and sidecar rows unchanged |
| `set_pos_live_update_splices_one_row_page` | one-row `Page` spliced, fresh key/version, page metadata/position unchanged, status `SQL_ROW_UPDATED`; static-only reply `affected_rows = 1`, no page |
| `set_pos_live_refresh_updates_token` | one-row `Page` spliced, cached version/cells updated, status `SQL_ROW_SUCCESS` (or `_WITH_INFO`); deleted/missing `HY109`/`ERROR`; dynamic absent `HY109`; static replaces snapshot |
| `set_pos_live_static_snapshot_rowver_values` | snapshot version/cells compared with underlying row; REFRESH updates cached version/cells |
| `set_pos_live_values_oversize_hy000` | `SQL_ERROR`/`HY000` without sending; session usable |
| `set_pos_live_key_addressing_in_and_outside_page` | `row_key` in the buffered page, `row_number` outside; sidecar resolves; no host rowset map |
| `set_pos_live_validation_order_unchanged` | `21S02`, `42000`, `HY107`, `HY109`, `HY092`, `HYC00` in existing order |
| `set_pos_live_26_without_11_is_hyc00` | REFRESH/UPDATE/DELETE `SQL_ERROR`/`HYC00`; updatable concurrency `01S02`/`READ_ONLY` |
| `set_pos_static_lock_sensitivity_is_unspecified` | static + LOCK (6 + 11) `SQL_SUCCESS`, read back LOCK + `SQL_SENSITIVITY_UNSPECIFIED`; incapable sidecar `01S02`/`READ_ONLY` + `INSENSITIVE` |
| `set_simulate_cursor_host_owned_with_6_11` | UNIQUE `SQL_SUCCESS`; TRY/NON_UNIQUE `01S02`/UNIQUE read-back (restored on close); no 6 + 11 `HYC00`; gates `24000`/`HY011`; invalid `HY024`; `SQL_CA2_SIMULATE_*` clear |
| `set_pos_live_26_without_6_ignored` | no-live behavior throughout (26 ignored) |

## Replay plan

- **Class**: every scenario is host-only, no capture. It is not a
  `ScenarioDefinition`, so it carries no `replay`/`portability` field and is not
  added to `REQUIRED_SCENARIOS` or `function-baselines.json`. Were it a baseline
  scenario, each would be `replay: "flex"` / `portability: "portable"`.
- **`DriverApi` methods needed**: none. These are direct-FFI SDK conformance
  tests (`flex_odbc_test_harness::*`); they call `SQLSetPos` and the existing
  `SQLSetStmtAttr`/`SQLGetStmtAttr`/`SQLGetFunctions` entrypoints directly.
- **Replay test location and filter**: `test-harness/tests/statement_set_pos.rs`,
  cargo test target `statement_set_pos` (run with `--test-threads=1`).
- **`PENDING_REPLAY` entries added or removed**: none. There is no baseline
  scenario and no capture (the baseline tool has no `SQLSetPos` wrapper), so no
  `function_baseline_replay.rs` change.
- **UPDATE bound-column conversion outcomes**: the five
  `set_pos_update_bound_*` scenarios are replayed green through the host
  conformance suite and mock-sidecar wire assertions (`SetPosRequest`
  `SetPosValue` cells); `SQL_C_DEFAULT` and `SQL_C_NUMERIC` ARD precision/scale
  are host-local conversion tests, while `07006`/`22003` assert no request is
  sent.
- **Assertions**: direct conformance assertions; `step_matches` does not apply.
- **Column data-at-execution (`DEF-2026-12-22-bulk-data-at-execution-need-data`)**:
  no replay scenario (host-local, no baseline capture, no `REQUIRED_SCENARIOS`
  name). Its host-local tests are the four scenarios above in
  `test-harness/tests/statement_set_pos.rs`
  (`set_pos_update_data_at_execution_need_data`,
  `set_pos_update_data_at_execution_multiple_columns_and_param_data_rules`,
  `set_pos_update_data_at_execution_cancel_and_final_failure`,
  `set_pos_refresh_delete_and_position_ignore_data_at_execution_indicator`);
  they replace the removed `set_pos_update_data_at_execution_length_is_hyc00`
  deviation assertion, are red until the coder implements the single-row column
  flow, and then pass.
- **Per-scenario outcome**: the original 23 scenarios landed with the Phase 9
  `SQLSetPos` slice and are green (the old
  `set_pos_update_data_at_execution_length_is_hyc00` deviation assertion is
  replaced by the four column data-at-execution scenarios above). The five positioning/refresh fix scenarios
  are frozen in `docs/test-specs/phase-9/sqlsetpos-positioning.md`: they are
  green once the fix task `sqlsetpos-positioning` lands; none is pending after
  that. The cross-page scenario
  `set_pos_update_across_page_boundary_positions_target_row` is green against
  `26cb67de` and is expected to stay green when the host switches to the
  REFRESH follow-up. The ADR 0041 follow-up scenarios above are **not yet
  implemented**: they run in the same host-only `statement_set_pos` target
  (or a new live-cursor conformance target in Slice 1), add no capture, no
  `REQUIRED_SCENARIOS`/baseline entry, and no `PENDING_REPLAY` change; they
  are expected green once Slices 1/3 land. The two Slice 1/3 corrections
  (`SQL_CA1_POS_POSITION` and static+LOCK sensitivity read-back) update
  existing expectations when those slices land. The merged task
  `static-cursor-self-update-detection` adds the host-only lock,
  self-change, standard-mask, and follow-up-refresh failure scenarios (and ABI
  counterparts) listed in
  `docs/test-specs/phase-9/static-cursor-self-update-detection.md`; the seven
  follow-up failure scenarios are green now, the lock/self-change/mask ones are
  red until that implementation lands, and none adds a baseline or
  `PENDING_REPLAY` entry.

## Conflicts / pending

1. **`SQL_ADD`.** The reference says ODBC 3.x drivers must support `SQL_ADD` for
   backward compatibility, but ADR decision 13 defers it to `HYC00`. This spec
   follows the brief's explicit `HYC00` expectation and records the conflict
   for the architect; the ADR is not edited.
2. **Multirow `RowNumber = 0`.** The reference says REFRESH/UPDATE/DELETE with
   `RowNumber = 0` are valid bulk operations; ADR defers them to `HYC00`. The
   `HYC00` outcome is a driver-defined "optional feature not implemented", not a
   contradiction of a required state; the brief specifies `HYC00`.
3. **Concurrency substitution direction.** The reference's stated order
   (VALUES<->ROWVER; LOCK->ROWVER/VALUES) presumes a driver that supports
   optimistic concurrency. Flex supports only READ_ONLY and LOCK without live
   cursors, so the reference does not say what to substitute when
   VALUES/ROWVER are unsupported. ADR's VALUES/ROWVER->LOCK (capability on)
   and ->READ_ONLY (capability off) is a driver-defined fallback the reference
   does not forbid. ADR 0041 section 2 amends this for a no-live sidecar
   (`LOCK` when 6 + 11 else `READ_ONLY`, `01S02`; 26 without 11 substitutes
   `READ_ONLY` with `01S02`) and makes `ROWVER`/`VALUES` native with
   26 + 6 + 11. This supersedes the older
   `docs/archive/deferred.md`/`sql-fetch-scroll.md` note that flex substitutes
   read-only because it supports neither; the reference-order deviation
   remains recorded.
4. **Capability bit names.** Decision 13 writes `SQL_CA1_POSITION`/
   `SQL_CA1_REFRESH`/`SQL_CA1_UPDATE`/`SQL_CA1_DELETE` and
   `SQL_CA2_UPDATEABLE`/`SQL_CA2_DELETEABLE`. The ODBC 3.5 SDK spells the CA1
   bits `SQL_CA1_POS_POSITION`/`SQL_CA1_POS_UPDATE`/`SQL_CA1_POS_DELETE`/
   `SQL_CA1_POS_REFRESH`, and has no `SQL_CA2_UPDATEABLE`/`SQL_CA2_DELETEABLE`
   bits (positioned update/delete support is the CA1 POS bits plus
   `SQL_CA2_LOCK_CONCURRENCY` and `SQL_SCCO_LOCK`). The spec uses the SDK names;
   the architect should correct decision 13's wording. The merged task
   `static-cursor-self-update-detection` corrects the constants to the standard
   `um/sqlext.h` values and pins the exact `SQLGetInfo` masks in the host-local
   and ABI tests.
5. **`SQL_COLUMN_IGNORE` value.** The exact macro value could not be read from
   the Windows SDK in this environment; the coder takes it from `sqlext.h`.
6. **`SQL_DIAG_ROW_NUMBER`.** The reference and ADR require a failed row
   operation to set it. These original tests assert the SQLSTATE and the
   `SQL_ROW_ERROR` status only; setting the diagnostic field is required
   behavior but is not asserted here (no new `SQLGetDiagField` surface is part
   of this slice). The ADR 0041 follow-up `set_pos_live_conflict_01001`
   asserts `SQL_DIAG_ROW_NUMBER` on the `01001` conflict.
7. **Resolved deviation (`DEF-2026-12-22-bulk-data-at-execution-need-data`).**
   The old `HYC00` at value collection for data-at-execution columns is replaced
   by the reference `SQL_NEED_DATA` flow above (single-row `SQL_UPDATE` here;
   bulk/multirow in `docs/test-specs/phase-10/sql-bulk-operations.md`; shared
   `SQLParamData`/`SQLPutData` rules in
   `docs/test-specs/phase-3/sql-param-data-put-data.md`). Driver-defined
   choices pinned there: ascending column token order, column 0 never a
   data-at-execution column, `SQL_DEFAULT_PARAM` `07S01`, and `SQL_NEED_LONG_DATA_LEN`
   `"N"` (macro length ignored). No baseline capture is involved.
8. **ADR 0041 recorded reference conflicts and deviations.** The follow-up
   section inherits the ADR 0041 section 11 list: read-only keyset/dynamic
   read back `UNSPECIFIED`; a per-result-set live failure is `HY001`/`HY000`,
   not a `01S02` substitution; `01S06` is not emitted for unknown
   `row_count`; `SQL_ROW_ADDED` fetch status is deferred to ADR 0040;
   `SQL_FETCH_BOOKMARK` on a live cursor is `HY106`; static own-change
   statuses remain deferred; the post-`SQL_UPDATE` fresh-token splice, the
   open-to-first-fetch `SQL_ROW_UPDATED` baseline, and the
   `SQL_ATTR_SIMULATE_CURSOR` `SQL_SC_UNIQUE` read-back are driver-defined
   choices. None is implemented by this spec revision.
