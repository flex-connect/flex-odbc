# SQLBulkOperations and multirow SQLSetPos (Phase 10)

This spec covers `SQLBulkOperations` (`SQL_ADD`, `SQL_UPDATE_BY_BOOKMARK`,
`SQL_DELETE_BY_BOOKMARK`, `SQL_FETCH_BY_BOOKMARK`), `SQL_ATTR_ROW_OPERATION_PTR`,
the `SQLSetPos` `RowNumber = 0` multirow form (`SQL_REFRESH`, `SQL_UPDATE`,
`SQL_DELETE`), and `SQLSetPos(SQL_ADD)` as the ODBC 3.x backward-compatibility
alias, as frozen by ADR 0040 (all eight decisions) and its grill notes.

This is **reference-derived with no SQL Server capture**, like
`docs/test-specs/phase-9/sqlsetpos.md`: there is no `ScenarioDefinition`, no
`REQUIRED_SCENARIOS` name, no `test-data/expected` entry, and no
`tools/sqlserver-baseline` scenario for anything below. Do not add one.

Every scenario is a host-only test (SDK conformance, raw-gRPC/mock-sidecar
wire, ABI, Rust sample, or a guard test that reads the tree). No test SQL is
T-SQL; the mock's modeled ANSI queries are the fixtures.

## Reference

- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlbulkoperations-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlsetpos-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlsetstmtattr-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlfetch-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetinfo-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlbindcol-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetfunctions-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/block-cursors-scrollable-cursors-and-backward-compatibility?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/develop-app/updating-data-with-sqlbulkoperations?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/develop-app/updating-rows-in-the-rowset-with-sqlsetpos?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/develop-app/deleting-rows-in-the-rowset-with-sqlsetpos?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlparamdata-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlputdata-function?view=sql-server-ver17

## Reference digest

Verbatim from the pages above (fetched 2026-12-22; the column data-at-execution
text from the SQLParamData and SQLPutData pages was fetched 2026-12-24). Where
a page is silent or explicitly driver-defined, ADR 0040 fixes the choice; the
design-in-force section below names which sentences are driver-defined choices.

### `SQLBulkOperations`

Syntax:

```c
SQLRETURN SQLBulkOperations(
     SQLHSTMT      StatementHandle,
     SQLUSMALLINT  Operation);
```

Returns: `SQL_SUCCESS`, `SQL_SUCCESS_WITH_INFO`, `SQL_NEED_DATA`,
`SQL_STILL_EXECUTING`, `SQL_ERROR`, or `SQL_INVALID_HANDLE`.

Return-code rule: "SQL_SUCCESS_WITH_INFO is returned if an error occurs on one
or more, but not all, rows of a multirow operation, and SQL_ERROR is returned
if an error occurs on a single-row operation." For all SQLSTATEs that can
return `SQL_SUCCESS_WITH_INFO` or `SQL_ERROR` except `01xxx` SQLSTATEs, this
applies; `01xxx` warnings are `SQL_SUCCESS_WITH_INFO` regardless of row count.

SQLSTATE:

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01000 | Warning | Driver-specific informational message. (Function returns SQL_SUCCESS_WITH_INFO.) |
| 01004 | String data, right truncated | A string or binary data value returned for a bound character or binary column was truncated. (Function returns SQL_SUCCESS_WITH_INFO.) |
| 01S01 | Error in row | Error occurred in one or more rows. |
| 01S07 | Fractional truncation | For numeric or time, timestamp, or interval data returned from a column, the fractional part of the value was truncated; or for approximate numeric data, the fractional part of the value was truncated. (Function returns SQL_SUCCESS_WITH_INFO.) |
| 07006 | Restricted data type attribute violation | The data value for one or more bound columns could not be converted from the data type specified by SQL_DESC_CONCISE_TYPE in the application descriptor to the data type of the SQL data value. (Function returns SQL_SUCCESS_WITH_INFO.) |
| 07009 | Invalid descriptor index | ColumnNumber was bound such that it is greater than the number of result columns in the result set. |
| 21S02 | Degree of derived table does not match column list | SQL_UPDATE_BY_BOOKMARK: the number of columns specified in the column list was less than the number of columns in the result set, all of which were non-updatable, or the number of columns specified was less than the number of columns in the result set, and some of the columns were non-updatable. |
| 22001 | String data, right truncated | A string or binary data value assigned to a bound character or binary column was truncated. |
| 22003 | Numeric value out of range | A numeric value assigned to a bound numeric column was out of range. |
| 22007 | Invalid datetime format | A datetime value assigned to a bound datetime column had an invalid format. |
| 22008 | Datetime field overflow | A datetime value assigned to a bound datetime column had a value that represented an invalid time or date. (Function returns SQL_SUCCESS_WITH_INFO.) |
| 22015 | Interval field overflow | Assignment of a value to a bound interval column resulted in the loss of significant digits from the leading field. (Function returns SQL_SUCCESS_WITH_INFO.) |
| 22018 | Invalid character value for cast specification | A character value assigned to a bound character column had an invalid character. (Function returns SQL_SUCCESS_WITH_INFO.) |
| 23000 | Integrity constraint violation | Assignment of a value to a bound column resulted in a violation of an integrity constraint. (Function returns SQL_SUCCESS_WITH_INFO.) |
| 24000 | Invalid cursor state | SQL_ADD: no cursor open. SQL_UPDATE_BY_BOOKMARK/SQL_DELETE_BY_BOOKMARK/SQL_FETCH_BY_BOOKMARK: no cursor open. |
| 40001 | Serialization failure | Transaction was rolled back due to deadlock with another transaction. (Function returns SQL_SUCCESS_WITH_INFO.) |
| 40003 | Invalid transaction state | The transaction state was invalid. (Function returns SQL_SUCCESS_WITH_INFO.) |
| 42000 | Syntax error or access violation | The statement violated the access rules of the database. (Function returns SQL_SUCCESS_WITH_INFO.) |
| 44000 | WITH CHECK OPTION violation | A row was inserted, updated, or deleted but the view's CHECK OPTION prevented the operation. (Function returns SQL_SUCCESS_WITH_INFO.) |
| HY000 | General error | An error occurred for which there was no specific SQLSTATE. The error message returned by SQLGetDiagRec in the *MessageText buffer describes the error and its cause. (Function returns SQL_SUCCESS_WITH_INFO.) |
| HY001 | Memory allocation error | The driver was unable to allocate memory required to support execution or completion of the function. (Function returns SQL_SUCCESS_WITH_INFO.) |
| HY008 | Operation canceled | Asynchronous processing was enabled for the StatementHandle. The function was called and, before it completed execution, SQLCancel or SQLCancelHandle was called on the StatementHandle and the function returned SQL_ERROR. |
| HY010 | Function sequence error | (DM) An asynchronously executing function was called for the StatementHandle and was not yet completed when SQLBulkOperations was called. (DM) SQLExecute, SQLExecDirect, or SQLMoreResults was called and returned SQL_NEED_DATA. This was called before data was sent for all data-at-execution parameters or columns. This function was called while a cursor was not open on the StatementHandle. |
| HY011 | Attribute cannot be set now | SQL_ATTR_ROW_STATUS_PTR was set between the execute and fetch operations. |
| HY013 | Memory management error | The function call could not be processed because the underlying memory objects could not be accessed, possibly because of low memory. |
| HY090 | Invalid string or buffer length | The Operation argument was SQL_ADD or SQL_UPDATE_BY_BOOKMARK; a data value was not a null pointer; the C data type was SQL_C_BINARY or SQL_C_CHAR; and the column length value was less than 0, but not equal to SQL_DATA_AT_EXEC, SQL_COLUMN_IGNORE, SQL_NTS, or SQL_NULL_DATA, or less than or equal to SQL_LEN_DATA_AT_EXEC_OFFSET. The value in a length/indicator buffer was SQL_DATA_AT_EXEC; the SQL type was either SQL_LONGVARCHAR, SQL_LONGVARBINARY, or a long data source-specific data type; and the SQL_NEED_LONG_DATA_LEN information type in SQLGetInfo was "Y". The Operation argument was SQL_ADD, the SQL_ATTR_USE_BOOKMARK statement attribute was set to SQL_UB_VARIABLE, and column 0 was bound to a buffer whose length was not equal to the maximum length for the bookmark for this result set. (This length is available in the SQL_DESC_OCTET_LENGTH field of the IRD and can be obtained by calling SQLDescribeCol, SQLColAttribute, or SQLGetDescField.) |
| HY092 | Invalid attribute/option identifier | The operation specified was invalid. The SQL_ATTR_CONCURRENCY statement option was set to SQL_CONCUR_READ_ONLY, and the operation was SQL_UPDATE_BY_BOOKMARK or SQL_DELETE_BY_BOOKMARK. The SQL_ATTR_USE_BOOKMARKS statement option was set to SQL_UB_OFF, or the ColumnNumber argument was 0 and the SQL_DESC_INDICATOR_PTR in the application row descriptor was a null pointer, and the operation was SQL_DELETE_BY_BOOKMARK or SQL_FETCH_BY_BOOKMARK. (DM) The value specified for the Operation argument was not SQL_ADD, SQL_UPDATE_BY_BOOKMARK, SQL_DELETE_BY_BOOKMARK, or SQL_FETCH_BY_BOOKMARK. (DM) The StatementHandle was in the prepared state, never executed. |
| HY117 | Connection is suspended due to unknown transaction state. Only disconnect and read-only functions are allowed. | |
| HYC00 | Optional feature not implemented | The driver or data source does not support the SQL_ADD, SQL_UPDATE_BY_BOOKMARK, SQL_DELETE_BY_BOOKMARK, or SQL_FETCH_BY_BOOKMARK operation. |
| HYT00 | Timeout expired | The timeout period expired before the data source returned SQL_SUCCESS_WITH_INFO or SQL_SUCCESS. |
| HYT01 | Connection timeout expired | The timeout period expired before the data source returned SQL_SUCCESS_WITH_INFO or SQL_SUCCESS (the connection timeout). |
| IM001 | Driver does not support this function | (DM) The driver does not support the function. |
| IM017 | Polling is disabled in asynchronous notification mode | Whenever the notification method is used, polling is disabled. |
| IM018 | SQLCompleteAsync has not been called to complete the previous asynchronous operation on this handle. | If the previous call on the handle returned SQL_STILL_EXECUTING and notification mode is enabled, SQLCompleteAsync must be called on the handle to enable it to be processed asynchronously. |

Argument and comment rules (reference):

- "SQLBulkOperations operates on the current rowset, which is the set of rows
  returned by the last call to SQLFetch or SQLFetchScroll." The block cursor
  position is undefined after `SQLBulkOperations`; the application can only
  call `SQLFetchScroll` with `SQL_FETCH_FIRST`, `SQL_FETCH_LAST`,
  `SQL_FETCH_ABSOLUTE`, or `SQL_FETCH_BOOKMARK` to reposition the cursor.
- `SQL_COLUMN_IGNORE` is ignored for `SQL_ADD` and `SQL_UPDATE_BY_BOOKMARK`
  (the bound column is not part of the operation).
- `SQL_ATTR_ROW_OPERATION_PTR` is not necessary for `SQLBulkOperations`
  because rows cannot be ignored in bulk operations.
- `SQL_ATTR_ROWS_FETCHED_PTR` points to the number of rows affected by the
  call, including error rows.
- For `SQL_ADD`, the row status array reports each row as `SQL_ROW_ADDED` or
  `SQL_ROW_ERROR`. For a variable bookmark bound to column 0, the driver writes
  the bookmark to the column-0 buffer only if the application set
  `SQL_ATTR_USE_BOOKMARKS` to `SQL_UB_VARIABLE` before executing the statement.
- "It is not necessary for the application to call SQLFetch or SQLFetchScroll
  before it calls SQLBulkOperations (except when going against an ODBC 2.x
  driver, in which case SQLFetch or SQLFetchScroll must be called before
  SQLBulkOperations ...)."
- Long data: `SQLBulkOperations` can return `SQL_NEED_DATA` when a bound column
  is sent with `SQLParamData`/`SQLPutData`; the reference's rows
  22001/HY011/HY090 and the column data-at-execution paragraphs (below) apply.
  `SQL_NEED_LONG_DATA_LEN` is the reference default `"N"`, so the length in
  `SQL_LEN_DATA_AT_EXEC(length)` is ignored and no 22001/22026 length-mismatch
  checks apply.
- Row status array (summary): after `SQLBulkOperations`, the driver sets the
  row status array for every row in the rowset: `SQL_ROW_ADDED` for inserted
  rows, `SQL_ROW_UPDATED` for updated rows, `SQL_ROW_DELETED` for deleted rows,
  `SQL_ROW_SUCCESS` for fetched rows, `SQL_ROW_SUCCESS_WITH_INFO` when a row
  has a warning, and `SQL_ROW_ERROR` for failed rows.

### `SQLSetPos`

Syntax:

```c
SQLRETURN SQLSetPos(
     SQLHSTMT      StatementHandle,
     SQLSETPOSIROW RowNumber,
     SQLUSMALLINT  Operation,
     SQLUSMALLINT  LockType);
```

Returns: `SQL_SUCCESS`, `SQL_SUCCESS_WITH_INFO`, `SQL_NEED_DATA`,
`SQL_STILL_EXECUTING`, `SQL_ERROR`, or `SQL_INVALID_HANDLE`.

Return-code rule: same as `SQLBulkOperations` without the `01xxx` clause:
`SQL_SUCCESS_WITH_INFO` for an error on one or more but not all rows of a
multirow operation, `SQL_ERROR` for a single-row operation. Per-row errors set
that row's status to `SQL_ROW_ERROR` and post `SQL_DIAG_ROW_NUMBER`.

SQLSTATE:

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01000 | Warning | Driver-specific informational message. (Function returns SQL_SUCCESS_WITH_INFO.) |
| 01004 | String data, right truncated | A string or binary data value returned for a bound character or binary column was truncated. (Function returns SQL_SUCCESS_WITH_INFO.) |
| 01S01 | Error in row | Error occurred in one or more rows. |
| 01S07 | Fractional truncation | For numeric or time, timestamp, or interval data returned from a column, the fractional part of the value was truncated; or for approximate numeric data, the fractional part was truncated. (Function returns SQL_SUCCESS_WITH_INFO.) |
| 07006 | Restricted data type attribute violation | The data value for one or more bound columns could not be converted from the data type specified by SQL_DESC_CONCISE_TYPE in the application descriptor to the data type of the SQL data value. (Function returns SQL_SUCCESS_WITH_INFO.) |
| 07009 | Invalid descriptor index | ColumnNumber was bound such that it is greater than the number of result columns in the result set. |
| 21S02 | Degree of derived table does not match column list | The number of columns specified in the column list was less than the number of columns in the result set, all of which were non-updatable, or the number of columns specified was less than the number of columns in the result set, and some of the columns were non-updatable. |
| 22001 | String data, right truncated | A string or binary data value assigned to a bound character or binary column was truncated. |
| 22003 | Numeric value out of range | A numeric value assigned to a bound numeric column was out of range. |
| 22007 | Invalid datetime format | A datetime value assigned to a bound datetime column had an invalid format. |
| 22008 | Datetime field overflow | A datetime value assigned to a bound datetime column had a value that represented an invalid time or date. (Function returns SQL_SUCCESS_WITH_INFO.) |
| 22015 | Interval field overflow | Assignment of a value to a bound interval column resulted in the loss of significant digits from the leading field. (Function returns SQL_SUCCESS_WITH_INFO.) |
| 22018 | Invalid character value for cast specification | A character value assigned to a bound character column had an invalid character. (Function returns SQL_SUCCESS_WITH_INFO.) |
| 23000 | Integrity constraint violation | Assignment of a value to a bound column resulted in a violation of an integrity constraint. (Function returns SQL_SUCCESS_WITH_INFO.) |
| 24000 | Invalid cursor state | The StatementHandle had no open cursor, or the cursor was positioned before the first row or after the last row. |
| 40001 | Serialization failure | Transaction was rolled back due to deadlock with another transaction. (Function returns SQL_SUCCESS_WITH_INFO.) |
| 40003 | Invalid transaction state | The transaction state was invalid. (Function returns SQL_SUCCESS_WITH_INFO.) |
| 42000 | Syntax error or access violation | The statement violated the access rules of the database. (Function returns SQL_SUCCESS_WITH_INFO.) |
| 44000 | WITH CHECK OPTION violation | A row was inserted, updated, or deleted but the view's CHECK OPTION prevented the operation. (Function returns SQL_SUCCESS_WITH_INFO.) |
| HY000 | General error | An error occurred for which there was no specific SQLSTATE. (Function returns SQL_SUCCESS_WITH_INFO.) |
| HY001 | Memory allocation error | The driver was unable to allocate memory required to support execution or completion of the function. (Function returns SQL_SUCCESS_WITH_INFO.) |
| HY008 | Operation canceled | Asynchronous processing was enabled for the StatementHandle and the function did not complete before SQLCancel/SQLCancelHandle was called. |
| HY010 | Function sequence error | An asynchronously executing function was called for the StatementHandle and was not yet completed when SQLSetPos was called; SQLExecute, SQLExecDirect, or SQLMoreResults returned SQL_NEED_DATA and SQLSetPos was called before data was sent for all data-at-execution parameters or columns; or the function was called while a cursor was not open. |
| HY011 | Attribute cannot be set now | SQL_ATTR_ROW_STATUS_PTR was set between the execute and fetch operations. |
| HY013 | Memory management error | The underlying memory objects could not be accessed, possibly because of low memory. |
| HY090 | Invalid string or buffer length | The Operation argument was SQL_UPDATE, a data value was a null pointer, and the column length value was not 0, SQL_DATA_AT_EXEC, SQL_COLUMN_IGNORE, SQL_NULL_DATA, or less than or equal to SQL_LEN_DATA_AT_EXEC_OFFSET. The Operation argument was SQL_UPDATE; a data value was not a null pointer; the C data type was SQL_C_BINARY or SQL_C_CHAR; and the column length value was less than 0 but not equal to SQL_DATA_AT_EXEC, SQL_COLUMN_IGNORE, SQL_NTS, or SQL_NULL_DATA, or less than or equal to SQL_LEN_DATA_AT_EXEC_OFFSET. The value in a length/indicator buffer was SQL_DATA_AT_EXEC; the SQL type was either SQL_LONGVARCHAR, SQL_LONGVARBINARY, or a long data source-specific data type; and the SQL_NEED_LONG_DATA_LEN information type in SQLGetInfo was "Y". |
| HY092 | Invalid attribute/option identifier | The SQL_ATTR_CONCURRENCY option was SQL_CONCUR_READ_ONLY and the operation was SQL_UPDATE or SQL_DELETE; or the Operation argument was invalid. |
| HY107 | Row value out of range | The value specified in the RowNumber argument was greater than the number of rows in the rowset. |
| HY109 | Invalid cursor position | The row identified by RowNumber was deleted or could not be fetched; the cursor was forward-only or the cursor position was not valid; `RowNumber` was 0 and `Operation` was `SQL_POSITION`. |
| HY117 | Connection is suspended due to unknown transaction state. Only disconnect and read-only functions are allowed. | |
| HYC00 | Optional feature not implemented | The driver or data source does not support the requested operation. |
| HYT00 | Timeout expired | The timeout period expired before the data source returned SQL_SUCCESS_WITH_INFO or SQL_SUCCESS. |
| HYT01 | Connection timeout expired | The timeout period expired before the data source returned SQL_SUCCESS_WITH_INFO or SQL_SUCCESS (the connection timeout). |
| IM001 | Driver does not support this function | (DM) The driver does not support the function. |
| IM017 | Polling is disabled in asynchronous notification mode | Whenever the notification method is used, polling is disabled. |
| IM018 | SQLCompleteAsync has not been called to complete the previous asynchronous operation on this handle. | If the previous call on the handle returned SQL_STILL_EXECUTING and notification mode is enabled, SQLCompleteAsync must be called on the handle to enable it to be processed asynchronously. |

Argument and comment rules (reference):

- `RowNumber`: "If RowNumber is 0, the operation applies to every row in the
  rowset. RowNumber must be a value from 0 to the number of rows in the
  rowset." A value past the rowset is `HY107`. "All operations position the
  cursor on the row specified by RowNumber." `SQL_POSITION` with
  `RowNumber = 0` is `HY109`.
- `Operation` table: `SQL_POSITION` (0) positions; `SQL_REFRESH` (1) refreshes
  the bound buffers of the row(s) from the data source, does not change a
  `SQL_ROW_DELETED` status, changes `SQL_ROW_ADDED` and `SQL_ROW_UPDATED` to
  `SQL_ROW_SUCCESS` (or the new status), sets failed rows `SQL_ROW_ERROR`, and
  ignores the row operation array; `SQL_UPDATE` (2) updates the data source
  from bound buffers (`SQL_COLUMN_IGNORE` skips a column, `SQL_NULL_DATA`
  sends NULL), sets status `SQL_ROW_UPDATED` or `SQL_ROW_SUCCESS_WITH_INFO`,
  and uses the row operation array; `SQL_DELETE` (3) deletes the row(s) and
  sets status `SQL_ROW_DELETED` or `SQL_ROW_ERROR`, and uses the row operation
  array; `SQL_ADD` (4) is deprecated in ODBC 3.x but drivers must support it
  for backward compatibility: "It has been replaced by SQLBulkOperations with
  an Operation argument of SQL_ADD. ... When an ODBC 3.x application calls
  SQLBulkOperations with an Operation of SQL_ADD, the Driver Manager maps this
  call to SQLSetPos with an Operation of SQL_ADD."
- `LockType`: `SQL_LOCK_NO_CHANGE` (0), `SQL_LOCK_EXCLUSIVE` (1),
  `SQL_LOCK_UNLOCK` (2). Bulk operations require `SQL_LOCK_NO_CHANGE`; other
  lock types are `HYC00` (not supported) or `HY092` (invalid option).
- Performing Bulk Operations (RowNumber 0): "If RowNumber is 0, the operation
  applies to every row in the rowset" for `SQL_DELETE`, `SQL_REFRESH`, and
  `SQL_UPDATE` (not `SQL_POSITION`, which is `HY109`). "The row operation array
  is used to specify which rows in the rowset are to be ignored." A whole-rowset
  error (for example `HYT00`) returns `SQL_ERROR`, leaves the rowset buffers
  undefined, and leaves the cursor position unchanged. A single-row error sets
  that status to `SQL_ROW_ERROR`, sets `SQL_DIAG_ROW_NUMBER` to the row, and
  the driver either completes the remaining rows (`SQL_SUCCESS_WITH_INFO`) or
  stops (`SQL_ERROR`); warnings are recorded before errors. The rows-fetched
  pointer receives the number of rows affected for a RowNumber-0
  `SQL_UPDATE`, `SQL_REFRESH`, or `SQL_DELETE`. The current row after the
  operation is the same as before the operation.
- Ignoring a Row in a Bulk Operation: the row operation array holds
  `SQL_ROW_PROCEED` (0) or `SQL_ROW_IGNORE` (1). It applies only to
  RowNumber-0 `SQL_DELETE` and `SQL_UPDATE`, not `SQL_REFRESH` or
  `SQL_POSITION`. "If the pointer to the row operation array is NULL, all rows
  are updated as if SQL_ROW_PROCEED were specified." `SQL_ROW_PROCEED` does
  not guarantee the row is updated; `SQL_ROW_IGNORE` ignores the row, leaving
  it unchanged in the data source and in the rowset.
- Ignoring a Column: for `SQL_UPDATE`, a bound column whose
  `StrLen_or_IndPtr` is `SQL_COLUMN_IGNORE` is skipped.
- Status and Operation Arrays: the row operation array corresponds in size
  and number of elements to the row status array.

### `SQLSetStmtAttr` (rows relied on)

Returns: `SQL_SUCCESS`, `SQL_SUCCESS_WITH_INFO`, `SQL_ERROR`, or
`SQL_INVALID_HANDLE`.

SQLSTATE rows relied on: `01000` (warning), `01S02` (option value changed),
`24000` (invalid cursor state), `HY000` (general error), `HY001` (memory
allocation error), `HY009` (invalid use of null pointer), `HY010` (function
sequence error), `HY011` (attribute cannot be set now), `HY013` (memory
management error), `HY017` (invalid use of an automatically allocated
descriptor handle), `HY024` (invalid attribute value), `HY090` (invalid string
or buffer length), `HY092` (invalid attribute/option identifier), `HY117`
(connection suspended), `HYC00` (optional feature not implemented), `HYT01`
(connection timeout expired), `IM001` (driver does not support this function),
`S1118` (driver does not support asynchronous notification).

Descriptor-field mapping: `SQL_ATTR_ROW_OPERATION_PTR` is the ARD header
`SQL_DESC_ARRAY_STATUS_PTR`; `SQL_ATTR_ROW_STATUS_PTR` is the IRD header
`SQL_DESC_ARRAY_STATUS_PTR`; `SQL_ATTR_ROWS_FETCHED_PTR` is the IRD header
`SQL_DESC_ROWS_PROCESSED_PTR`; `SQL_ATTR_ROW_ARRAY_SIZE` is the ARD header
`SQL_DESC_ARRAY_SIZE`; `SQL_ATTR_ROW_BIND_TYPE` is `SQL_DESC_BIND_TYPE`;
`SQL_ATTR_ROW_BIND_OFFSET_PTR` is `SQL_DESC_BIND_OFFSET_PTR`.

Attribute cells relied on:

- `SQL_ATTR_CONCURRENCY`: `SQL_CONCUR_READ_ONLY`, `SQL_CONCUR_LOCK`,
  `SQL_CONCUR_ROWVER`, `SQL_CONCUR_VALUES`; setting it while a cursor is open
  is `24000`.
- `SQL_ATTR_ROW_ARRAY_SIZE`: the number of rows in the rowset; default 1; a
  value outside `1..=65535` is `HY024`.
- `SQL_ATTR_ROWS_FETCHED_PTR`: pointer to the number of rows affected by
  SQLBulkOperations or SQLSetPos; can be set to a null pointer, in which case
  no value is written.
- `SQL_ATTR_ROW_OPERATION_PTR`: "A pointer to an array of SQLUSMALLINT values
  used to indicate whether a row in a block operation is ignored"; "This
  statement attribute can be set to a null pointer, in which case the driver
  does not return row status values." (The reference's wording here is
  inconsistent with the SQLSetPos page; see Conflicts.)
- `SQL_ATTR_ROW_STATUS_PTR`: pointer to the row status array; can be a null
  pointer.
- `SQL_ATTR_ROW_BIND_TYPE`, `SQL_ATTR_ROW_BIND_OFFSET_PTR`: row-wise binding
  and binding offset.
- `SQL_ATTR_USE_BOOKMARKS`: `SQL_UB_OFF` (0), `SQL_UB_ON`/`SQL_UB_FIXED` (1),
  `SQL_UB_VARIABLE` (2); setting while a cursor is open is `24000`.
- `SQL_ATTR_FETCH_BOOKMARK_PTR`: pointer to the bookmark for
  `SQL_FETCH_BOOKMARK`. "This attribute is not used for SQLBulkOperations
  operations performed using bookmarks; SQLBulkOperations uses the bookmarks
  cached in the rowset buffers."

### `SQLFetch` (rows relied on)

Returns: `SQL_SUCCESS`, `SQL_SUCCESS_WITH_INFO`, `SQL_NO_DATA`,
`SQL_STILL_EXECUTING`, `SQL_ERROR`, or `SQL_INVALID_HANDLE`.

SQLSTATE rows relied on: `01000`, `01004`, `01S01`, `01S07`, `07006`,
`07009`, `22001`, `22002`, `22003`, `22007`, `22008`, `22012`, `22015`,
`22018`, `24000`, `HY000`, `HY001`, `HY008`, `HY010` (function sequence
error, including mixing `SQLFetch`/`SQLFetchScroll` with `SQLExtendedFetch`
on one statement), `HY013`, `HY090`, `HY117`, `HYT00`, `HYT01`, `IM001`,
`IM017`, `IM018`. A string conversion truncation is `SQL_SUCCESS_WITH_INFO` /
`01004`; fractional truncation is `01S07`.

Row status array values written by `SQLFetch`:

| Value | Meaning |
| --- | --- |
| SQL_ROW_SUCCESS | Row fetched successfully. |
| SQL_ROW_SUCCESS_WITH_INFO | Row fetched with a warning. |
| SQL_ROW_ERROR | Row could not be fetched. |
| SQL_ROW_UPDATED | Row was updated since it was fetched. |
| SQL_ROW_DELETED | Row was deleted since it was fetched. |
| SQL_ROW_ADDED | Row was added since it was fetched. (Returned by SQLBulkOperations, not SQLFetch.) |
| SQL_ROW_NOROW | No row at this position. |

Rows-fetched pointer: the driver writes the number of rows fetched in the
block; a null pointer writes nothing. Comment: mixing `SQLFetch`/`SQLFetchScroll`
with `SQLExtendedFetch` on the same statement is `HY010`. The block cursor's
positioning after a fetch is the current row.

### `SQLGetInfo` (rows relied on)

Returns: `SQL_SUCCESS`, `SQL_SUCCESS_WITH_INFO`, `SQL_NO_DATA`, `SQL_ERROR`,
or `SQL_INVALID_HANDLE`.

SQLSTATE rows relied on: `01000`, `01004`, `08003` (connection not open),
`08S01` (communication link failure), `HY000`, `HY001`, `HY010`, `HY013`,
`HY024`, `HY090`, `HY096` (invalid information type), `HY117`, `HYC00`,
`HYT01`, `IM001`.

Cells relied on:

- `SQL_CA1_BULK_ADD` (0x00010000L): `SQLBulkOperations` with `SQL_ADD`
  supported on a static cursor.
- `SQL_CA1_BULK_UPDATE_BY_BOOKMARK` (0x00020000L): `SQLBulkOperations` with
  `SQL_UPDATE_BY_BOOKMARK` supported on a static cursor.
- `SQL_CA1_BULK_DELETE_BY_BOOKMARK` (0x00040000L): `SQLBulkOperations` with
  `SQL_DELETE_BY_BOOKMARK` supported on a static cursor.
- `SQL_CA1_BULK_FETCH_BY_BOOKMARK` (0x00080000L): `SQLBulkOperations` with
  `SQL_FETCH_BY_BOOKMARK` supported on a static cursor.
- `SQL_STATIC_CURSOR_ATTRIBUTES1` carries the `SQL_CA1_*` bits, including
  `SQL_CA1_POS_POSITION`, `SQL_CA1_POS_UPDATE`, `SQL_CA1_POS_DELETE`,
  `SQL_CA1_POS_REFRESH`, `SQL_CA1_LOCK_NO_CHANGE`, `SQL_CA1_BOOKMARK`, and
  the four bulk bits above. `SQL_STATIC_CURSOR_ATTRIBUTES2` carries the
  `SQL_CA2_*` bits, including `SQL_CA2_LOCK_CONCURRENCY`, `SQL_CA2_CRC_EXACT`,
  `SQL_CA2_CRC_APPROXIMATE`.
- `SQL_FORWARD_ONLY_CURSOR_ATTRIBUTES1` lists forward-only capabilities.
- `SQL_BOOKMARK_PERSISTENCE`: a bitmask of `SQL_BP_*` describing bookmark
  persistence; the host's `SQLCloseCursor`/`SQLFreeStmt(SQL_CLOSE)` end the
  snapshot so the value is 0.
- `SQL_FETCH_DIRECTION`: bitmask including `SQL_FD_FETCH_BOOKMARK`.
- `SQL_SCROLL_OPTIONS`, `SQL_SCROLL_CONCURRENCY`, `SQL_STATIC_SENSITIVITY`,
  `SQL_ROW_UPDATES`.

### `SQLBindCol` (rows relied on)

Returns: `SQL_SUCCESS`, `SQL_SUCCESS_WITH_INFO`, `SQL_ERROR`, or
`SQL_INVALID_HANDLE`.

SQLSTATE rows relied on: `01000`, `01S02`, `07006` (restricted data type
attribute violation), `07009` (invalid descriptor index), `HY000`, `HY001`,
`HY003` (invalid application buffer type), `HY010`, `HY013`, `HY090` (invalid
string or buffer length), `HY091` (invalid descriptor field identifier),
`HY117`, `HYC00`, `IM001`.

Argument and binding rules:

- `ColumnNumber` 0 is the bookmark column; 1..N are result columns, and a
  number greater than the number of result columns is `07009`.
- `TargetValuePtr` is the bound data buffer; `StrLen_or_IndPtr` is the bound
  length/indicator array. For `SQLBulkOperations` and `SQLSetPos`, the driver
  reads the indicator to decide `SQL_NULL_DATA` and `SQL_COLUMN_IGNORE`, and
  reads/writes the bound buffer at the address computed from the binding
  offset.
- Buffer address formula: for column-wise binding
  `Address = TargetValuePtr + BufferLength * RowNumber` (with
  `BufferLength` the binding length for the column); for row-wise binding
  `Address = TargetValuePtr + SQL_ATTR_ROW_BIND_TYPE * RowNumber` plus the
  column offset; `SQL_ATTR_ROW_BIND_OFFSET_PTR` adds its value to every buffer
  address.
- Column 0 with `SQL_UB_VARIABLE` takes an 8-byte variable bookmark; with
  `SQL_UB_FIXED` a 4-byte fixed bookmark; `SQL_COLUMN_IGNORE` can be put in
  a column's length/indicator to skip it in `SQLSetPos` update.

### `SQLGetFunctions` (rows relied on)

Syntax:

```c
SQLRETURN SQLGetFunctions(
     SQLHDBC       ConnectionHandle,
     SQLUSMALLINT  FunctionId,
     SQLUSMALLINT  *SupportedPtr);
```

Returns: `SQL_SUCCESS`, `SQL_SUCCESS_WITH_INFO`, `SQL_ERROR`, or
`SQL_INVALID_HANDLE`.

SQLSTATE rows relied on: `01000`, `08S01`, `HY000`, `HY001`, `HY010` (function
sequence error, including an unconnected/disconnected connection), `HY013`,
`HY095` (function type out of range), `HY117`, `HYT00`, `HYT01`, `IM001`.

Argument rules:

- `FunctionId` selects one function (`SQL_TRUE`/`SQL_FALSE` in one
  `SQLUSMALLINT`), or `SQL_API_ODBC3_ALL_FUNCTIONS` (999) fills the 250-word
  ODBC 3.x bitmap, or `SQL_API_ALL_FUNCTIONS` (0) fills the 100-element ODBC
  2.x array indexed by function id.
- "The driver must support SQLGetFunctions, SQLDataSources, and SQLDrivers,
  and always return SQL_TRUE for these functions."
- `SQL_API_SQLBULKOPERATIONS` (24) is in the valid list; footnote [1] notes an
  ODBC 2.x driver implements bulk add through `SQLSetPos` with
  `SQL_POS_OPERATIONS` `SQL_POS_ADD`, while ODBC 3.x has
  `SQLBulkOperations`. `SQL_FUNC_EXISTS(SupportedPtr, FunctionId)` reads the
  bitmap (`(SupportedPtr[(id >> 4)] & (1 << (id & 0xF)))`).
- A null `SupportedPtr` writes nothing and succeeds.

### Block Cursors, Scrollable Cursors, and Backward Compatibility

The page is an introduction (API versus SPI; `SQLFetchScroll` versus
`SQLExtendedFetch`; ODBC 3.x applications may call `SQLExtendedFetch` on an
ODBC 2.x driver through the DM). Its consequence for this spec, fixed by
ADR 0040 and existing `SQLExtendedFetch` rules: the ODBC 3.x rowset entrypoints
(`SQLBulkOperations`, `SQLSetPos`) and `SQLExtendedFetch` cannot be mixed on one
cursor; mixing is `HY010`.

### Updating Data with SQLBulkOperations

Verbatim points:

- "SQLBulkOperations operates on the current rowset"; rows are added, updated,
  deleted, or refreshed in the data source using data in the bound rowset
  buffers.
- A block cursor is required; the rowset size is set with
  `SQL_ATTR_ROW_ARRAY_SIZE` (unlike `SQLSetPos`, which uses the current rowset
  and the `RowNumber` argument).
- "The application can use the SQL_STATIC_CURSOR_ATTRIBUTES1 information type
  in SQLGetInfo to determine which operations the driver supports."
- The operation uses bookmarks bound to column 0 for the by-bookmark forms;
  the bookmark is taken from the bound column 0 buffer for each row, not from
  `SQL_ATTR_FETCH_BOOKMARK_PTR`.

### Updating Rows in the Rowset with SQLSetPos

Verbatim points:

- `SQLSetPos(SQL_UPDATE)` sends the bound buffer values to the data source.
  `SQL_COLUMN_IGNORE` in the indicator skips that column; `SQL_NULL_DATA`
  sends NULL.
- With `RowNumber = 0` and `SQL_UPDATE`, the driver updates every row in the
  rowset whose row operation array element is `SQL_ROW_PROCEED` (or every row
  when the pointer is null). For a single row, the current row is set to the
  updated row; for a block operation, the current row is unchanged.
- "The row operation array corresponds in size and number of elements to the
  row status array."
- Example: with a rowset size of 10, `SQLSetPos` with `RowNumber = 11` and
  `SQL_ADD` inserts the element at rowset index 10 (the extra-row convention of
  ODBC 2.x).

### Deleting Rows in the Rowset with SQLSetPos

Verbatim points:

- `SQLSetPos(SQL_DELETE)` deletes the row at `RowNumber`, or with
  `RowNumber = 0` every row in the rowset whose row operation array element
  is `SQL_ROW_PROCEED` (or every row when the pointer is null).
- For a single-row delete, the deleted row becomes the current row and its
  status becomes `SQL_ROW_DELETED`; a deleted row cannot be used in later
  positioned operations (`HY109`).
- Rows with status `SQL_ROW_DELETED`, `SQL_ROW_ERROR`, or `SQL_ROW_NOROW`
  should not be targets; a per-row failure sets `SQL_ROW_ERROR` and
  `SQL_DIAG_ROW_NUMBER`.

### Column data-at-execution (`SQLBulkOperations`, `SQLSetPos`, `SQLParamData`, `SQLPutData`)

Verbatim from the `SQLBulkOperations` page ("Providing Long Data for Bulk
Inserts and Updates"):

1. "When it binds the data by using SQLBindCol, the application places an
   application-defined value, such as the column number, in the
   \**TargetValuePtr* buffer for data-at-execution columns. ... places the
   result of the SQL_LEN_DATA_AT_EXEC(*length*) macro in the
   \**StrLen_or_IndPtr* buffer ..."
2. "When SQLBulkOperations is called, if there are data-at-execution columns,
   the function returns SQL_NEED_DATA and proceeds to step 3."
3. "The application calls SQLParamData to retrieve the address of the
   \**TargetValuePtr* buffer for the first data-at-execution column to be
   processed. SQLParamData returns SQL_NEED_DATA. The application retrieves the
   application-defined value from the \**TargetValuePtr* buffer."
   Note: "Data-at-execution columns are columns in a rowset for which data will
   be sent with SQLPutData when a row is updated or inserted with
   SQLBulkOperations. They are bound with SQLBindCol. The value returned by
   SQLParamData is the address of the row in the \**TargetValuePtr* buffer that
   is being processed."
4. "The application calls SQLPutData one or more times to send data for the
   column. More than one call is needed if all the data value cannot be
   returned in the \**TargetValuePtr* buffer specified in SQLPutData; multiple
   calls to SQLPutData for the same column are allowed only when sending
   character C data to a column with a character, binary, or data
   source-specific data type or when sending binary C data to a column with a
   character, binary, or data source-specific data type."
5. "The application calls SQLParamData again to signal that all data has been
   sent for the column. - If there are more data-at-execution columns,
   SQLParamData returns SQL_NEED_DATA and the address of the TargetValuePtr
   buffer for the next data-at-execution column to be processed. The
   application repeats steps 4 and 5. - If there are no more data-at-execution
   columns, the process is complete. If the statement was executed
   successfully, SQLParamData returns SQL_SUCCESS or SQL_SUCCESS_WITH_INFO; if
   the execution failed, it returns SQL_ERROR. At this point, SQLParamData can
   return any SQLSTATE that can be returned by SQLBulkOperations."

Cancel/error rule: "If the operation is canceled or an error occurs in
SQLParamData or SQLPutData after SQLBulkOperations returns SQL_NEED_DATA and
before data is sent for all data-at-execution columns, the application can call
only SQLCancel, SQLGetDiagField, SQLGetDiagRec, SQLGetFunctions, SQLParamData,
or SQLPutData for the statement or the connection associated with the
statement. If it calls any other function for the statement or the connection
associated with the statement, the function returns SQL_ERROR and SQLSTATE
HY010 (Function sequence error)." "If the application calls SQLCancel while the
driver still needs data for data-at-execution columns, the driver cancels the
operation. The application can then call SQLBulkOperations again; canceling
does not affect the cursor state or the current cursor position."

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
- Step 4: the same multiple-`SQLPutData` chunking sentence as `SQLBulkOperations`
  step 4.
- Step 5: the same next-column/final sentence as `SQLBulkOperations` step 5,
  ending "At this point, SQLParamData can return any SQLSTATE that can be
  returned by SQLSetPos."
- Cancel/error rule and cancel sentence: same as `SQLBulkOperations` above, with
  `SQLSetPos` in place of `SQLBulkOperations`.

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
- "It also returns SQL_NEED_DATA, which is an indicator to the application
  that it should call SQLPutData to send the data."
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

## Design in force (ADR 0040)

The reference fixes the SQLSTATEs above and leaves precedence, bookmark
errors, post-bulk fetch orientation, and the `SQLSetStmtAttr` null-pointer
sentence open. ADR 0040 fixes those choices as follows; tests assert them.

### 1. Capability gating

- Hello: `HelloRequest.supports_bulk_operations = 18` (the host sets it on
  every hello, like the other request bits); `HelloResponse.supports_bulk_operations
  = 25`.
- Effective bulk read = `supports_static_cursor && supports_bulk_operations`.
- Effective bulk write = effective bulk read `&& supports_set_pos`.
- By-bookmark operations also require `supports_bookmarks` (the existing
  `SQL_ATTR_USE_BOOKMARKS` gate already refuses a non-OFF value without it, so
  a by-bookmark call on such a sidecar reaches the bookmark-off `HY092` rule).
- `SQL_ADD`, `SQL_UPDATE_BY_BOOKMARK`, `SQL_DELETE_BY_BOOKMARK`, and multirow
  `SQL_UPDATE`/`SQL_DELETE` require effective bulk write; `SQL_FETCH_BY_BOOKMARK`
  and multirow `SQL_REFRESH` require effective bulk read (multirow
  `SQL_REFRESH` additionally keeps the existing `supports_set_pos` gate for
  `SQLSetPos`).
- `SQLBulkOperations` is exported and reported by `SQLGetFunctions`
  (`SQL_API_SQLBULKOPERATIONS = 24` true, supported ids 64 → 65) regardless of
  capability, like `SQLSetPos`. `sdk/abi-tests/exported-symbols.txt` grows
  102 → 103 lines, 92 → 93 exports, 30 wide unchanged.
  `SQL_API_SQLBULKOPERATIONS` joins `SIDECAR_BACKED` (classification, not a
  gate).
- `SQLGetInfo` `SQL_STATIC_CURSOR_ATTRIBUTES1`: `SQL_CA1_BULK_ADD` (0x10000)
  with effective bulk write; `SQL_CA1_BULK_UPDATE_BY_BOOKMARK` (0x20000) |
  `SQL_CA1_BULK_DELETE_BY_BOOKMARK` (0x40000) with effective bulk write and
  `supports_bookmarks`; `SQL_CA1_BULK_FETCH_BY_BOOKMARK` (0x80000) with
  effective bulk read and `supports_bookmarks`. Forward-only and
  capability-less static cursors keep their current bits. No new bit is added
  for multirow `SQLSetPos`. The `SQL_CA1_POS_*`/`SQL_CA1_LOCK_*` constants now
  use the standard `um/sqlext.h` values (POS_POSITION 0x200, POS_UPDATE 0x400,
  POS_DELETE 0x800, POS_REFRESH 0x1000, LOCK_NO_CHANGE 0x40, LOCK_EXCLUSIVE
  0x80, LOCK_UNLOCK 0x100) and `supports_set_pos` adds LOCK_EXCLUSIVE |
  LOCK_UNLOCK, per `static-cursor-self-update-detection`
  (`DEF-2026-12-22-sqlgetinfo-ca1-bit-values` resolved). With `bulk` mode
  (which advertises `supports_set_pos`) the static CA1 mask is `0xF1FCF`,
  read-only bulk `0x8020F`.

### 2. Wire shape (additive, no `PROTOCOL_VERSION` bump)

`Request.bulk = 46` in `proto/statement.proto`:

```proto
enum BulkOperation {
    BULK_OPERATION_UNSPECIFIED = 0;
    BULK_OPERATION_ADD = 1;
    BULK_OPERATION_UPDATE_BY_BOOKMARK = 2;
    BULK_OPERATION_DELETE_BY_BOOKMARK = 3;
    BULK_OPERATION_FETCH_BY_BOOKMARK = 4;
    BULK_OPERATION_REFRESH_ROWS = 5;
    BULK_OPERATION_UPDATE_ROWS = 6;
    BULK_OPERATION_DELETE_ROWS = 7;
}

message BulkRow {
    uint64 bookmark = 1;   // 1-based snapshot position for by-bookmark ops; 0 otherwise
    uint64 row_number = 2; // 1-based absolute snapshot row for multirow SQLSetPos; 0 otherwise
    repeated SetPosValue values = 3; // ADD/UPDATE_BY_BOOKMARK/UPDATE_ROWS bound values
}

message BulkRequest {
    uint64 connection_id = 1;
    uint64 statement_id = 2;
    BulkOperation operation = 3;
    repeated BulkRow rows = 4;
}
```

Reply reuses `Response.operation = 11` (`OperationResponse`), adding
`repeated BulkRowResult bulk_rows = 14` (fields 1–13 are used):

```proto
message BulkRowResult {
    bool success = 1;
    string sql_state = 2;
    string error_message = 3;
    repeated Diagnostic diagnostics = 4;
    Row row = 5;         // FETCH_BY_BOOKMARK / REFRESH_ROWS: the refreshed row
    uint64 bookmark = 6; // ADD: the new bookmark; by-bookmark ops echo the request bookmark
}
```

- `bulk_rows` has one result per request row, in request order. A per-row
  failure is `success = false` with its SQLSTATE/message/diagnostics; the host
  maps it to `SQL_ROW_ERROR`, posts diagnostics with `SQL_DIAG_ROW_NUMBER` =
  the 1-based rowset element, and caps retained records at `MAX_RECORDS` (16).
- A whole-request failure uses top-level `OperationResponse.success = false`
  with SQLSTATE/message/diagnostics and empty `bulk_rows`; the host maps it
  through the reply and returns `SQL_ERROR` with rowset buffers undefined and
  cursor position unchanged.
- Governed: `crates/flex-odbc-proto/build.rs` `GOVERNED` 25 → 26;
  `authorization.rs` extracts `connection_id`/`statement_id`;
  `crates/flex-odbc-proto/src/lib.rs` operation list becomes 37 names
  (governed partition 26/11).
- No new `Response.body` entry, no `ServerConfig` flag, no new attribute id.
  The host sends `bulk` only to a sidecar that advertised bit 25 and a static
  cursor.

### 3. `SQLBulkOperations` validation and semantics

Fixed validation order (reference leaves precedence open):

1. Handle and connection: stale/freed/null or disconnected statement
   `SQL_INVALID_HANDLE`; need-data gate `HY010`.
2. Not executed (never executed, or prepared but not executed): `HY010`.
3. Executed but no open cursor (non-query, or closed by `SQLCloseCursor`/
   `SQLFreeStmt(SQL_CLOSE)`): `24000`.
4. Invalid `Operation` (not 4/5/6/7): `HY092`.
5. Forward-only cursor: `HYC00` (not `HY109`).
6. No effective bulk capability: `HYC00` (write ops include `supports_set_pos`;
   `SQL_FETCH_BY_BOOKMARK` needs only effective bulk read).
7. `SQL_ADD`, `SQL_UPDATE_BY_BOOKMARK`, or `SQL_DELETE_BY_BOOKMARK` at
   effective `SQL_CONCUR_READ_ONLY`: `HY092`; `SQL_FETCH_BY_BOOKMARK` allowed.
8. By-bookmark operation with `SQL_ATTR_USE_BOOKMARKS` `SQL_UB_OFF` or column
   0 unbound: `HY092`.
9. `SQL_ADD` with a bound column greater than the result column count: `07009`
   (whole-call).
10. `SQL_UPDATE_BY_BOOKMARK` with no updatable bound column (all unbound or
    read-only per `ColumnDetail.updatable`): `21S02` (whole-call). A row whose
    bound updatable columns are all `SQL_COLUMN_IGNORE` is a per-row `21S02`.
    `SQL_ADD` has no `21S02`: all-ignore inserts defaults.
11. Per-row value and bookmark validation, then the request.

The operation applies to all `N = SQL_ATTR_ROW_ARRAY_SIZE` elements
(`1..=65535`), with row-wise/column-wise binding and bind offset.
`SQL_ATTR_ROW_OPERATION_PTR` is ignored.

Bulk value collector (distinct from single-row `collect_update_values`, which
rejects column 0 with `07009` and returns `21S02` on empty values): skip column
0; reject bound column > result columns with `07009`; `SQL_COLUMN_IGNORE`
omits; `SQL_NULL_DATA` is a null cell; a data-at-execution indicator
(`SQL_DATA_AT_EXEC` or `SQL_LEN_DATA_AT_EXEC(length)` <=
`SQL_LEN_DATA_AT_EXEC_OFFSET`) enters the column data-at-execution flow below
instead of collecting a value at call time; with a non-null data pointer,
`SQL_NTS` on `SQL_C_CHAR`/`SQL_C_WCHAR`/`SQL_C_BINARY` reads NUL-terminated
data and is not an error, and any other negative length is `HY090` (the
reference names `SQL_C_CHAR`/`SQL_C_BINARY`; `SQL_C_WCHAR` is its Unicode
twin); a null data pointer on a non-NULL, non-ignore column is `HY009`
(host-defined: the reference is silent for `SQLBulkOperations` and its HY090
negative-length clause applies only when the data value is not a null pointer).
Per-row value errors are row errors; a read-only column with a non-ignore
indicator is sent and rejected per-row by the sidecar.

#### Column data-at-execution flow (`SQL_ADD`, `SQL_UPDATE_BY_BOOKMARK`, multirow `SQL_UPDATE`, `SQLSetPos(SQL_ADD)`)

Reference steps (digest above) with the driver-defined choices pinned here:

- **Operations.** Only value-carrying operations inspect bound column
  indicators for data-at-execution: `SQLBulkOperations(SQL_ADD)`,
  `SQLBulkOperations(SQL_UPDATE_BY_BOOKMARK)`, multirow
  `SQLSetPos(SQL_UPDATE, RowNumber = 0)`, and the `SQLSetPos(SQL_ADD)` alias
  (which follows `SQL_ADD`). `SQL_DELETE_BY_BOOKMARK`,
  `SQL_FETCH_BY_BOOKMARK`, `SQL_REFRESH`, and `SQL_DELETE` never read bound
  values and never enter `SQL_NEED_DATA`.
- **Trigger and order of validation.** All whole-call validation above
  (steps 1–10, including `07009` and `21S02`) runs first. Then, if any
  *targeted* cell has a length/indicator of `SQL_DATA_AT_EXEC` or
  `SQL_LEN_DATA_AT_EXEC(length)` (`<= SQL_LEN_DATA_AT_EXEC_OFFSET`), the call
  returns `SQL_NEED_DATA` (99) without sending a `bulk` request and without
  writing row statuses, rows-fetched, bound buffers, or
  `bulk_position_undefined`; cursor position is unchanged. A cell whose
  indicator is `SQL_COLUMN_IGNORE` or `SQL_NULL_DATA` is not a data-at-execution
  cell. Column 0 (the bookmark) is never a data-at-execution column (driver-
  defined; the bookmark is read directly from the bound column-0 buffer). For
  `SQL_ADD` and `SQL_UPDATE_BY_BOOKMARK` every rowset element `1..N` is
  targeted; for multirow `SQL_UPDATE` only rows whose row operation array
  element is `SQL_ROW_PROCEED` and whose status is not
  `SQL_ROW_NOROW`/`SQL_ROW_DELETED`/`SQL_ROW_ERROR` are targeted. Per-row
  errors on other cells (bookmarks, non-DAE values) are deferred to the final
  operation result rather than suppressing `SQL_NEED_DATA`.
- **Token order (driver-defined; the reference says "first"/"next"
  column).** Row-major: targeted rowset elements in ascending 1-based order,
  and within a row bound columns in ascending column number. Each
  `SQLParamData` while cells remain returns `SQL_NEED_DATA` and writes the
  cell's bound address to `*ValuePtrPtr`: `Bound Address + Binding Offset +
  ((Row Number - 1) x Element Size)` using the existing host `bound_address` /
  `binding_element_size` rule (row-wise binding uses `SQL_ATTR_ROW_BIND_TYPE`
  as the stride for both data and indicator buffers and applies the binding
  offset; column-wise binding uses `BufferLength` as the element size for
  `SQL_C_CHAR`/`SQL_C_WCHAR`/`SQL_C_BINARY` and the C type's size otherwise).
  The application's application-defined value stays in the
  `TargetValuePtr` buffer at that address, so the returned pointer addresses
  the token the application stored.
- **Chunks.** `SQLPutData` supplies data for the current cell under the
  existing parameter rules: character C data to a character/binary SQL target
  may be sent in several calls; any other second call is `HY019`;
  `SQL_NULL_DATA` supplies a NULL cell (`HY020` for data after NULL or NULL
  after data); `SQL_DEFAULT_PARAM` is `07S01` (a column has no default value);
  a null `DataPtr` with non-zero length is `HY009`; any negative length other
  than `SQL_NTS`/`SQL_NULL_DATA` is `HY090`; `SQLPutData` before the cell's
  token is reported or outside a sequence is `HY010`. A second `SQLParamData`
  without an intervening `SQLPutData` is `HY010`; a null `ValuePtrPtr` while a
  sequence is active is `HY009`; `SQLParamData` with no active sequence is
  `HY010`. The host advertises `SQL_NEED_LONG_DATA_LEN = "N"`, so the length in
  `SQL_LEN_DATA_AT_EXEC(length)` is ignored and the `22001`/`22026` length-
  mismatch rules do not apply.
- **Completion.** The `SQLParamData` after the last cell's data assembles all
  collected cells with the existing per-row value rules and performs the
  operation exactly as a direct call: it builds the same `BulkRequest`, sends
  it, maps per-row and whole outcomes, writes statuses/rows-fetched/bookmarks,
  sets `bulk_position_undefined` for a wire-reaching call, and returns the
  operation's return code (the multirow return-code rule). Per-row errors
  deferred from validation, assembled-value conversion errors, and sidecar
  per-row/whole failures appear in that final result. The sequence is cleared
  whether the final operation succeeds or fails.
- **Cancel.** `SQLCancel`/`SQLCancelHandle` on the statement during the
  sequence ends it and returns `SQL_SUCCESS` with no request, leaving cursor
  state, current position, statuses, rows-fetched, bound buffers, and
  `bulk_position_undefined` unchanged; the application can call
  `SQLBulkOperations`/`SQLSetPos` again.
- **Gates.** While the sequence is open the statement is in `SQL_NEED_DATA`,
  so the call-lifetime gated entrypoints apply (statement entrypoints,
  `SQLSetConnectAttr`/`SQLSetConnectAttrW`, and the environment-wide
  `SQLSetEnvAttr` gate). `SQLParamData`, `SQLPutData`, and `SQLCancel` stay
  available.

Operations:

- `SQL_ADD`: each element inserts a row; the sidecar inserts it into the base
  table and the snapshot's inserted-row set with bookmark `row_count + k`
  (beyond the static fetch range, monotonically increasing). Inserted rows are
  addressable by bookmark but do not join the fetch order; `Page.row_count`
  is unchanged. The new bookmark is written to bound column 0 (8-byte LE) only
  when `SQL_ATTR_USE_BOOKMARKS` is `SQL_UB_VARIABLE` and column 0 is bound;
  fixed mode writes nothing back (driver-defined). Status `SQL_ROW_ADDED` /
  `SQL_ROW_ERROR`. No `SQLFetch`/`SQLFetchScroll` required first.
- `SQL_UPDATE_BY_BOOKMARK`: column-0 bookmark selects the target; bound
  columns are the values (same value rules). Status `SQL_ROW_UPDATED` /
  `SQL_ROW_ERROR`.
- `SQL_DELETE_BY_BOOKMARK`: column-0 bookmark selects the target; the sidecar
  deletes it from the base table and tombstones the snapshot row. Status
  `SQL_ROW_DELETED` / `SQL_ROW_ERROR`.
- `SQL_FETCH_BY_BOOKMARK`: column-0 bookmark selects the snapshot row
  (including inserted rows); the host writes bound buffers at that element
  (including column 0 bookmark) and maps per-row `01004`/`01S07` warnings to
  `SQL_ROW_SUCCESS_WITH_INFO`; status `SQL_ROW_SUCCESS` /
  `SQL_ROW_SUCCESS_WITH_INFO` / `SQL_ROW_ERROR`.

Self-change fetch marks (`static-cursor-self-update-detection.md`):
`SQL_UPDATE_BY_BOOKMARK` marks each successfully updated snapshot row updated
and `SQL_DELETE_BY_BOOKMARK` marks deleted rows deleted in the host cursor;
`SQL_FETCH_BY_BOOKMARK` clears the updated mark for the rows it refreshes
(their subsequent fetch status is `SQL_ROW_SUCCESS`); deleted marks persist
until cursor close. A row's updated mark is consumed by the first fetch that
includes it, regardless of that fetch's outcome (success, warning, or error).

Bookmarks (driver-defined): zero, null (`SQL_NULL_DATA`), or out-of-range
bookmark → per-row `HY111`; deleted row → per-row `HY109`; a bookmark of a row
inserted by `SQL_ADD` is valid for the by-bookmark operations.
`SQLFetchScroll(SQL_FETCH_BOOKMARK)` and `FetchRequest.bookmark` accept only
`1..=row_count`; an inserted-row bookmark is `HY111` for `SQLFetchScroll`.

Row status and rows fetched: status is written for all `N` elements; a null
status pointer is not an error. `SQL_ATTR_ROWS_FETCHED_PTR` receives `N`,
including error rows; a null pointer writes nothing.

Return code: `SQL_SUCCESS` when every row succeeds with no warning;
`SQL_SUCCESS_WITH_INFO` when any `01xxx` warning occurs (regardless of row
count, including `N = 1` and all-rows-warn) or a non-`01xxx` error occurs on
one or more but not all rows; `SQL_ERROR` when every row fails (including
`N = 1`) or a whole-call error occurs. Whole-call errors leave buffers
undefined and cursor position unchanged.

Cursor position and `bulk_position_undefined`: after any call that reaches the
wire (including an all-fail `SQL_ERROR` reply), the block position is
undefined. The host leaves the rowset position unchanged, applies the same
in-place updates to the buffered page as single-row `SQLSetPos` (update cells,
mark deleted rows), and sets `bulk_position_undefined`. It is not set when
validation fails before the request. While set, `SQLSetPos` (any operation,
including `SQL_ADD`) returns `HY109`. Cleared by `SQLFetch`, `SQLFetchScroll`,
`SQLCloseCursor`, `SQLFreeStmt(SQL_CLOSE)`, a new execute
(`SQLExecDirect`/`SQLExecute`), and `SQLPrepare`; a fetch call that reaches the
cursor clears it (including `SQL_NO_DATA`), while a call rejected before
touching the cursor leaves it set. A second `SQLBulkOperations` is allowed and
keeps the flag set. `SQL_ADD` does not add rows to the buffered page.

Post-bulk fetch orientations: host leaves the rowset position unchanged;
`SQLFetch` and `SQLFetchScroll` `NEXT`/`PRIOR`/`RELATIVE` continue from the
unchanged position (driver-defined), and `FIRST`/`LAST`/`ABSOLUTE`/`BOOKMARK`
reposition as usual.

`SQLExtendedFetch` mixing: `SQLBulkOperations` after `SQLExtendedFetch` on the
same cursor is `HY010`.

`SQLSetPos(SQL_ADD)` alias: accepted when effective bulk write capability is
present. `RowNumber = 0` inserts all `N` elements; `RowNumber = n` (1-based)
inserts only element `n`; `n = rowset_size + 1` is allowed (the reference's
extra-row convention, element at index `rowset_size`); `n > rowset_size + 1`
is `HY107`. `LockType` must be `SQL_LOCK_NO_CHANGE`; in bulk/set-pos mode
(where `supports_set_pos` makes `SQL_LOCK_EXCLUSIVE`/`SQL_LOCK_UNLOCK` valid
locks and `SQL_CONCUR_LOCK` is accepted) the lock gate runs before the
concurrency check: an unknown lock (e.g. 99) is `HY092` and a valid
non-`NO_CHANGE` lock is `HY092` before any `SQL_CONCUR_READ_ONLY` check; when
the sidecar does not advertise `supports_set_pos` the call stays `HYC00` from
the bulk-write capability check (effective bulk write capability requires
`supports_set_pos`). Validation, status, rows-fetched, and cursor-position rules
are `SQLBulkOperations(SQL_ADD)`'s. Without effective bulk write capability it
stays `HYC00` (existing behavior). Routed before the `SQLSetPos` cursor checks,
so a forward-only cursor is `HYC00`, not `HY109`; the
`bulk_position_undefined` check still runs first, so `SQLSetPos(SQL_ADD)` after
`SQLBulkOperations` is `HY109`.

### 4. `SQLSetPos` multirow (`RowNumber = 0`)

`RowNumber = 0` with `SQL_POSITION` is `HY109` (existing). `RowNumber = 0`
with `SQL_REFRESH`/`SQL_UPDATE`/`SQL_DELETE` requires the existing
`supports_set_pos` gate and the effective bulk capability; without it, `HYC00`
(existing). Validation order: existing cursor-shape checks (forward-only
`HY109`, no positioned rowset `24000`) precede the `RowNumber = 0` capability
check. `LockType` must be `SQL_LOCK_NO_CHANGE`: with `supports_set_pos` (the
only mode that reaches multirow), a valid `SQL_LOCK_EXCLUSIVE`/`SQL_LOCK_UNLOCK`
is `HYC00` with no request and leaves statuses, buffers, and rows-fetched
unchanged (multirow row locking is not supported; the `BulkRequest` carries no
lock type); an unknown lock is `HY092` from the existing lock validation.
`NO_CHANGE` is unchanged.

Row operation array: applies only to multirow `SQL_UPDATE`/`SQL_DELETE`.
`REFRESH_ROWS` ignores it and targets all `N`; `SQL_POSITION`, single-row
`SQLSetPos`, and `SQLBulkOperations` ignore it. For `UPDATE_ROWS`/
`DELETE_ROWS`, elements with `SQL_ROW_PROCEED` (0) — or every element when the
pointer is null — are targeted; `SQL_ROW_IGNORE` (1) excludes the row and
leaves its data and status untouched; any other value proceeds (driver-defined,
ADR 0029).

Target of element `i` (0-based) is absolute row `rowset_first_row + i`. For
`UPDATE_ROWS`/`DELETE_ROWS`, a target with status `SQL_ROW_NOROW`,
`SQL_ROW_DELETED`, or `SQL_ROW_ERROR`, or not in the snapshot, is a per-row
`HY109` (status `SQL_ROW_ERROR`, diagnostic `SQL_DIAG_ROW_NUMBER`), not a
whole-call error. For `REFRESH_ROWS`, `SQL_ROW_DELETED` is skipped (status
remains `SQL_ROW_DELETED`, no `HY109`/`ERROR`), `SQL_ROW_NOROW` is skipped
(status remains `SQL_ROW_NOROW`), and remaining elements are refreshed.

The host sends one `BulkRequest` with `REFRESH_ROWS`/`UPDATE_ROWS`/
`DELETE_ROWS` and one `BulkRow { row_number: absolute }` per targeted row
(`UPDATE_ROWS` carries bound values, same value rules). Per-row success:
`REFRESH_ROWS` writes the returned row into the bound buffers (including
column 0 bookmark; `01004`/`01S07` → `SQL_ROW_SUCCESS_WITH_INFO`) and sets
`SQL_ROW_SUCCESS`/`SQL_ROW_SUCCESS_WITH_INFO`; `UPDATE_ROWS` merges updated
cells into the buffered page and sets `SQL_ROW_UPDATED`/
`SQL_ROW_SUCCESS_WITH_INFO`; `DELETE_ROWS` marks the cursor row deleted and
sets `SQL_ROW_DELETED`. Per-row failure is `SQL_ROW_ERROR` with
`SQL_DIAG_ROW_NUMBER`. Whole-rowset error (sidecar whole-request failure,
timeout, transport) is `SQL_ERROR`, buffers undefined, cursor unchanged.
Self-change fetch marks (`static-cursor-self-update-detection.md`):
`UPDATE_ROWS` marks each successfully updated cursor row updated,
`DELETE_ROWS` marks deleted rows deleted, and `REFRESH_ROWS` (like
`SQLSetPos(SQL_REFRESH)`) clears the updated mark for refreshed rows so a
later fetch reports `SQL_ROW_SUCCESS`; an updated mark is still consumed by
the first fetch that includes the row.

Current row: same before and after; the host does not change the cursor
current row/position and `SQL_ATTR_ROW_NUMBER` is unchanged. Rows fetched:
number of targeted rows including errors (UPDATE/DELETE exclude `SQL_ROW_IGNORE`;
REFRESH all `N` except `SQL_ROW_NOROW`/`SQL_ROW_DELETED`); null pointer writes
nothing. Return code: `SQL_SUCCESS` when all targeted succeed with no warning;
`SQL_SUCCESS_WITH_INFO` when any `01xxx` warning occurs (regardless of row
count) or a non-`01xxx` error occurs on one or more but not all targeted rows;
`SQL_ERROR` when every targeted row fails or a whole-rowset error occurs. Zero
targeted rows is `SQL_SUCCESS` with rows-fetched 0.

`SQL_UPDATE` value rules (single-row and multirow `UPDATE_ROWS`, matching the
reference HY090 row): `SQL_NULL_DATA` sends null; `SQL_COLUMN_IGNORE` omits
the column; a data-at-execution indicator enters the column
data-at-execution flow above (multirow) or the single-row flow in
`docs/test-specs/phase-9/sqlsetpos.md`; a null data pointer with a length
other than 0 (and not `SQL_NULL_DATA`, `SQL_COLUMN_IGNORE`, or
data-at-execution) is `HY090`; a null data pointer with length 0 is `HY009`
(host-defined: the reference is silent); with a non-null data pointer,
`SQL_NTS` reads NUL-terminated data for `SQL_C_CHAR`/`SQL_C_WCHAR`/
`SQL_C_BINARY` (the reference names `SQL_C_CHAR`/`SQL_C_BINARY`; `SQL_C_WCHAR`
is its Unicode twin) and any other negative length is `HY090`; no updatable
column is `21S02`.

Existing single-row `SQLSetPos` (`RowNumber != 0`, not `SQL_ADD`) is unchanged
except `SQL_ADD` is the alias, `bulk_position_undefined` returns `HY109`, and
the `SQL_UPDATE` value rules above (SQL_NTS accepted as NUL-terminated for
`SQL_C_CHAR`/`SQL_C_WCHAR`/`SQL_C_BINARY`; a null data pointer with a non-zero,
non-NULL, non-ignore, non-data-at-execution length is `HY090`, and with length
0 is `HY009`; a data-at-execution indicator follows the single-row column flow
in `docs/test-specs/phase-9/sqlsetpos.md`).

### 5. `SQL_ATTR_ROW_OPERATION_PTR` ownership

Host-owned, stored in the effective ARD header `SQL_DESC_ARRAY_STATUS_PTR`
(like `SQL_ATTR_PARAM_OPERATION_PTR`, ADR 0029). `SQLSetStmtAttr` stores any
address including null; `SQLGetStmtAttr` reads it back; ARD
`SQLSetDescField`/`SQLGetDescField` `SQL_DESC_ARRAY_STATUS_PTR` share the same
store. Never forwarded to the sidecar; the mock drops it from its `HYC00` arm.
`value_width` adds it to the pointer-width list. The host reads `SQLUSMALLINT`
elements for the rowset size at `SQLSetPos` call time; only `SQL_ROW_IGNORE`
ignores; filtering happens before building `BulkRequest`.

### 6. Sidecar, mock, samples, guards, docs

- Sidecar snapshot: `SQL_ADD` inserts into the base table and snapshot
  inserted-row set with bookmark `row_count + k`; `SQL_UPDATE_BY_BOOKMARK`
  updates base table and snapshot cells; `SQL_DELETE_BY_BOOKMARK` deletes from
  base and tombstones snapshot; `SQL_FETCH_BY_BOOKMARK` reads the snapshot
  including inserted rows. A later execute sees the base table (inserted rows
  visible, deleted rows gone). Inserted rows are bookmark-addressable but not
  in fetch order; `Page.row_count` unchanged; `FetchRequest.bookmark` accepts
  only `1..=row_count`. Existing tombstones apply to inserted rows. The handler
  validates connection, statement, snapshot, operation, capability; whole
  failures top-level `OperationResponse`, per-row via `BulkRowResult`; the
  sidecar is unaware of the row operation pointer.
- Mock: gains mode `bulk` advertising `supports_static_cursor`,
  `supports_bookmarks`, `supports_set_pos`, `supports_bulk_operations`; the
  existing `set-pos` mode keeps `supports_bulk_operations = false`. The `bulk`
  handler implements `ADD`, `UPDATE_BY_BOOKMARK`, `DELETE_BY_BOOKMARK`,
  `FETCH_BY_BOOKMARK`, `REFRESH_ROWS`, `UPDATE_ROWS`, `DELETE_ROWS`, with
  per-row outcomes and failure modes (out-of-range/deleted bookmark, invalid
  column, whole-request failure). No separate base table: the handler mutates
  the snapshot rows and inserted-row set, and re-execute rebuilds the snapshot
  from the mock's query result (pinned mock approximation). `request_name` maps
  `Bulk` → `"bulk"`; `server_operation_enum` adds `"bulk"` (`ffi_hot_path`
  `NAMED_FUNCTIONS` is Rust function names; add a new long function's Rust
  name only if one is added).
  Failure knobs pinned for tests: `MOCK_SIDECAR_BULK_FAIL_ROW` (1-based request
  row → `success = false` with `MOCK_SIDECAR_BULK_FAIL_SQLSTATE`, default
  `HY000`), `MOCK_SIDECAR_BULK_WARN_ROW` (1-based request row → row result
  carries a warning diagnostic, default `01004`), `MOCK_SIDECAR_BULK_WHOLE_FAIL`
  (every `bulk` request fails at top level with `MOCK_SIDECAR_SQLSTATE`,
  default `HY000`), and `MOCK_SIDECAR_BULK_NO_SET_POS=1` (bulk mode advertises
  `supports_bulk_operations` with `supports_set_pos = false`, for the
  read-only-effective path). The per-row bookmark outcomes come from the
  snapshot itself (missing/deleted bookmark); an invalid column can be requested
  with `BulkRow.values` containing a column past the result (raw-gRPC test).
- Rust sample: implements the `bulk` request over its CSV snapshot and
  advertises `supports_bulk_operations`; shared snapshot mutation also covers
  the existing `set_pos` path (closing the advertised-but-`HYC00` gap);
  `UNIMPLEMENTED_FUNCTIONS` does not add `SQLBulkOperations` or `SQLSetPos`.
- C#/Java: follow-ups `sample-csharp-bulk-operations` and
  `sample-java-bulk-operations` (C# follow-up also closes the C# `set_pos` gap).
  In this PR: map `Bulk` → `"bulk"` in `GovernedOperation`/`governedOperation`
  (and `buildContext` ids); `server_operation_enum.rs` `fields.len()` 36 → 37
  and `GOVERNED` 25 → 26; update hello literals to compile.
  `RequestRouter.cs`/`RequestRouter.java` already have `default:` arms. They do
  not advertise `supports_bulk_operations` in this PR.
- Guards: `test-harness/tests/statement_attributes.rs`
  `SQL_ATTR_ROW_OPERATION_PTR` `HYC00` assertion becomes a host-owned
  round-trip test; `CursorCapabilities` stays three fields
  (`test-harness/tests/domain_types.rs` guard stays).
- Docs: `docs/developer/sidecar-guide.md` (capability, request, reply,
  snapshot contract); `docs/developer/odbc-support.md`,
  `docs/developer/conformance-matrix.md`, `README.md` counts,
  `docs/archive/roadmap.md` (Phase 9 note and out-of-scope bullet);
  `docs/archive/deferred/open.md` + archive (resolve
  `DEF-2026-12-12-bulk-operations-are-out-of-v1`; add
  `DEF-2026-12-22-sqlgetinfo-ca1-bit-values` and
  `DEF-2026-12-22-bulk-data-at-execution-need-data`; the follow-up task
  `data-at-execution-phase-gaps` resolves
  `DEF-2026-12-22-bulk-data-at-execution-need-data` with the column
  data-at-execution flow and `DEF-2026-12-23-sqlsetenvattr-streamed-phase-gate`
  with the environment phase gate, and amends ADR 0040 decision 8 and its grill
  notes). Operator drafts under `docs/archive/agent-changes/` update
  `.claude/rules/wire-protocol.md` and `.claude/rules/odbc-behavior.md`.

### 7. Memory and bounds

Rowset capped at `MAX_ROW_ARRAY_SIZE` (65,535) by the existing
`SQL_ATTR_ROW_ARRAY_SIZE` rule. The host applies the existing parameter byte
budget (`MAX_MESSAGE_SIZE - skeleton.encoded_len()`) before allocating bulk
values: builds the request incrementally and stops with `SQL_ERROR`/`HY000`
before allocating the next row's values when exceeded; the final
`Request::encoded_len() <= MAX_MESSAGE_SIZE` check remains; a host-built
oversize request never marks the transport dead. The sidecar bounds the
encoded reply by `MAX_MESSAGE_SIZE` and returns a whole-request `HY000` with
empty `bulk_rows` when exceeded. Each `BulkRowResult` carries at most one row;
the host retains at most `MAX_RECORDS` (16) diagnostic records. Host allocates
proportional to rowset size; sidecar processes rows in order without retaining
beyond the snapshot.

### 8. Deferred

- Data-at-execution columns: implemented by the follow-up task
  `data-at-execution-phase-gaps` (ADR 0040 decision 8 amended) with the
  `SQL_NEED_DATA` flow above; `DEF-2026-12-22-bulk-data-at-execution-need-data`
  is resolved and is no longer a deviation.
- Optimistic concurrency (`SQL_CONCUR_VALUES`/`SQL_CONCUR_ROWVER`): existing
  substitution to `SQL_CONCUR_LOCK` with `01S02`; no version/value comparison.
- `SQL_ATTR_ROW_OPERATION_PTR` ignored by `SQLBulkOperations`.
- C#/Java full support: follow-up tasks.
- `SQL_ATTR_ROW_STATUS_PTR` set between `SQLFetch` and `SQLBulkOperations`
  (`HY011`): 2.x DM rule, not enforced; host reads the pointer at call time.
- `SQL_ROW_SUCCESS_WITH_INFO` for `SQL_UPDATE` per-row warnings: host maps the
  warning; the mock update path produces none (the mapping is pinned).
- Non-standard `SQL_CA1_POS_*`/`SQL_CA1_LOCK_NO_CHANGE` constants and
  `SQL_CA2_CRC_EXACT` verification (`DEF-2026-12-22-sqlgetinfo-ca1-bit-values`):
  resolved by the merged task `static-cursor-self-update-detection`
  (standard constants, `supports_set_pos` lock bits, exact mask tests; see its
  spec and `get_info_static_cursor_bulk_bits` below).

## Required implementation (coder)

No `tools/sqlserver-baseline` scenario and no baseline capture. The coder lands
decisions 1–8 and these test surfaces. The follow-up task
`data-at-execution-phase-gaps` amends decision 8 and its grill notes for the
column data-at-execution flow: `bulk.rs`/`fetch.rs` value collection enters the
`SQL_NEED_DATA` state instead of returning `HYC00`, `SQLParamData`/`SQLPutData`
drive the column chunks, the final `SQLParamData` sends the `BulkRequest`, and
the host tests replace the old `HYC00` assertions (no wire shape change).

- **SDK host**: `sdk/src/odbc/functions.rs` (`SQL_API_SQLBULKOPERATIONS = 24`
  true, add to `SIDECAR_BACKED`), a `SQLBulkOperations` FFI export under
  `guard_with_handle`, the new `SQLBulkOperations` entry and multirow/alias
  `SQLSetPos` paths, the bulk value collector, the effective-capability helper
  over `SidecarCapabilities`, `SQL_ATTR_ROW_OPERATION_PTR` host storage and
  `value_width`, `SQLGetInfo` CA1 bulk bits, the `bulk` request and
  `OperationResponse.bulk_rows` handling, the `bulk_position_undefined` flag,
  and the budget checks.
- **Proto/wire**: `proto/statement.proto` (and the `Request`/`Response`
  envelope) with the exact field numbers above; `crates/flex-odbc-proto`
  `GOVERNED` 25 → 26, `authorization.rs` extraction, operation list 37 names;
  schema compatibility guard stays green with no `PROTOCOL_VERSION` bump.
- **Mock sidecar**: mode `bulk`, the handler and failure knobs in §6, `Bulk` →
  `"bulk"` naming, `HYC00` arm without `SQL_ATTR_ROW_OPERATION_PTR`; `set-pos`
  mode keeps `supports_bulk_operations = false`.
- **Rust sample**: `bulk` request over the CSV snapshot, hello advertises
  `supports_bulk_operations`, shared snapshot mutation for `set_pos`,
  `UNIMPLEMENTED_FUNCTIONS` unchanged.
- **C#/Java**: `GovernedOperation`/`governedOperation` add `Bulk` → `"bulk"` and
  build-context ids; hello literals compile; no `supports_bulk_operations`
  advertisement.
- **ABI**: `sdk/abi-tests/exported-symbols.txt` 103 lines (93 exports, 30 wide),
  `sdk/abi-tests/tests/connect.rs` updated for id 24 true (individual, ODBC 3.x
  bitmap, ODBC 2.x `array[24]`) and the sidecar-unimplemented override case.
- **Guards**: `statement_attributes.rs` host-owned round-trip;
  `server_operation_enum.rs` 36/25/26 and the `"bulk"` list; `domain_types.rs`
  `CursorCapabilities` stays three fields; `ffi_hot_path.rs` `NAMED_FUNCTIONS`
  gains a Rust function name only if a new long function is added.
- **Docs**: the list in §6 at `docs/developer/sidecar-guide.md`,
  `odbc-support.md` (93 entrypoints), `conformance-matrix.md`, `README.md`,
  `roadmap.md`, `docs/archive/deferred/open.md` + archive; operator drafts under
  `docs/archive/agent-changes/` for `.claude/rules/wire-protocol.md` and
  `.claude/rules/odbc-behavior.md`.

## Scenarios

One line each; all are host-only, reference-derived tests. Test-file ownership:
`statement_bulk_operations.rs` for the `bulk_operations_*` and
`set_pos_multirow_*`/`set_pos_sql_add_alias_*` scenarios;
`statement_set_pos.rs` for the single-row `set_pos_*` scenarios;
`sdk/abi-tests/tests/connect.rs` for `get_functions_bulk_operations_supported`;
`samples/rust-sample` tests for `bulk_operations_rust_sample_bulk_support`;
guards in `test-harness/tests/` for the guard scenarios. Tests needing the mock
use the `bulk` mode; raw-gRPC tests use the `statement_parameter_arrays.rs`
pattern (direct `SidecarClient`, `Pki`, `HelloRequest`).

- `bulk_operations_handle_and_connection_validation` — null, freed/stale, and disconnected-connection statement handles return `SQL_INVALID_HANDLE` with no request.
- `bulk_operations_need_data_gate_is_hy010` — a statement inside an active `SQL_NEED_DATA` sequence returns `HY010` with no request.
- `bulk_operations_not_executed_is_hy010` — a never-executed statement and a prepared-not-executed statement return `HY010`.
- `bulk_operations_executed_without_open_cursor_is_24000` — a non-query execute, and a query after `SQLCloseCursor` or `SQLFreeStmt(SQL_CLOSE)`, returns `24000`.
- `bulk_operations_invalid_operation_is_hy092` — operation 99 on a forward-only open cursor returns `HY092` (step 4 before step 5), and each of 4/5/6/7 is accepted past step 4.
- `bulk_operations_forward_only_is_hyc00` — valid operations on the default forward-only cursor return `HYC00`, not `HY109`.
- `bulk_operations_without_capability_is_hyc00` — in default and `set-pos` modes (no `supports_bulk_operations`) every valid operation returns `HYC00` and the mock report shows no `bulk` request.
- `bulk_operations_read_only_writes_are_hy092_fetch_allowed` — `SQL_CONCUR_READ_ONLY` in bulk mode: `SQL_ADD`/`SQL_UPDATE_BY_BOOKMARK`/`SQL_DELETE_BY_BOOKMARK` return `HY092`; `SQL_FETCH_BY_BOOKMARK` succeeds.
- `bulk_operations_by_bookmark_requires_bookmarks_and_column_zero` — `SQL_UB_OFF`, or bookmarks on with column 0 unbound, returns `HY092` for the three by-bookmark operations (and `SQL_ADD` still succeeds unbound).
- `bulk_operations_add_bound_column_past_result_is_07009` — `SQL_ADD` with a bound column greater than the result column count is whole-call `07009`, buffers and `bulk_position_undefined` unchanged.
- `bulk_operations_update_no_updatable_bound_column_is_21s02` — `SQL_UPDATE_BY_BOOKMARK` with no bound updatable column (unbound, or only read-only per `ColumnDetail.updatable`) is whole-call `21S02`.
- `bulk_operations_update_all_ignored_columns_is_per_row_21s02` — a row whose bound updatable columns are all `SQL_COLUMN_IGNORE` is per-row `21S02` (`SQL_ROW_ERROR` with row number), mixing with a successful row under the multirow return rule.
- `bulk_operations_value_rules_are_per_row` — `SQL_NTS` on `SQL_C_CHAR` reads the NUL-terminated string and is accepted; any other negative length `HY090` and null pointer with non-NULL/non-ignore `HY009` are row errors mixed with a good row; a data-at-execution indicator is not a value error and enters the column data-at-execution flow below; `SQL_NULL_DATA` sends null; `SQL_COLUMN_IGNORE` omits; `N = 1` failure is `SQL_ERROR`.
- `bulk_operations_add_inserts_rows_and_assigns_bookmarks` — rowset 2 `SQL_ADD` returns `SQL_SUCCESS`, statuses `[ADDED, ADDED]`, rows fetched 2; variable column-0 buffers receive `row_count+1`/`row_count+2` (8-byte LE); `SQL_FETCH_BY_BOOKMARK` reads them; `Page.row_count` and static fetch order unchanged.
- `bulk_operations_add_before_fetch_succeeds` — `SQL_ADD` without a prior `SQLFetch`/`SQLFetchScroll` succeeds and inserts the rows.
- `bulk_operations_add_fixed_bookmarks_no_write_back` — `SQL_UB_FIXED`/`SQL_UB_ON` with column 0 bound writes no bookmark back (driver-defined); variable mode keeps the bind-time `BufferLength` 8 `HY090` rule.
- `bulk_operations_add_ignored_columns_inserts_defaults` — `SQL_ADD` with all bound columns `SQL_COLUMN_IGNORE` inserts a row of defaults, status `SQL_ROW_ADDED`, no `21S02`.
- `bulk_operations_add_column_zero_unbound_succeeds` — variable bookmarks on and column 0 unbound: `SQL_ADD` succeeds without write-back.
- `bulk_operations_add_per_row_and_whole_call_failures` — mock per-row failure on one of two rows → `SQL_SUCCESS_WITH_INFO`, `[ERROR, ADDED]`, diagnostic row number; all-fail and `N = 1` fail → `SQL_ERROR`; whole-request failure → `SQL_ERROR`, buffers undefined, `SQL_ATTR_ROW_NUMBER` unchanged, flag set.
- `bulk_operations_update_by_bookmark_updates_rows` — bookmarks `[1,2]` update both rows, `[UPDATED, UPDATED]`, rows fetched 2; `SQL_FETCH_BY_BOOKMARK` reads the new values.
- `bulk_operations_delete_by_bookmark_deletes_rows` — bookmark `[1]` deletes the row, `[DELETED]`, rows fetched 1; a later `SQL_FETCH_BY_BOOKMARK(1)` is per-row `HY109`; re-execute sees the row gone.
- `bulk_operations_fetch_by_bookmark_reads_rows` — bookmarks `[1,2]` fetch into the bound buffers including column 0; `N = 1` writes rows fetched 1.
- `bulk_operations_fetch_by_bookmark_warning_is_success_with_info` — mock warning on one row, all rows, and `N = 1` gives `SQL_SUCCESS_WITH_INFO` and `SQL_ROW_SUCCESS_WITH_INFO`; null status pointer succeeds.
- `bulk_operations_bookmark_validation` — zero, `SQL_NULL_DATA`, and out-of-range bookmarks are per-row `HY111`; a deleted bookmark is per-row `HY109`; an inserted-row bookmark works for fetch/update/delete by bookmark; `SQLFetchScroll(SQL_FETCH_BOOKMARK)` with an inserted-row bookmark is `HY111`.
- `bulk_operations_partial_failure_return_code_and_rows_fetched` — one good/one bad → `SQL_SUCCESS_WITH_INFO` `[SUCCESS, ERROR]`; all bad and `N = 1` bad → `SQL_ERROR`; rows fetched is `N` including errors; null rows-fetched pointer writes nothing; null status pointer accepted.
- `bulk_operations_row_wise_and_column_wise_binding` — row-wise `SQL_ATTR_ROW_BIND_TYPE` stride, column-wise arrays, and `SQL_ATTR_ROW_BIND_OFFSET_PTR` select the right buffers for add/update/fetch.
- `bulk_operations_cursor_position_undefined_lifecycle` — after a wire-reaching call `SQLSetPos` (all five operations) returns `HY109`; a second `SQLBulkOperations` succeeds; cleared by `SQLFetch`/`SQLFetchScroll` (including `SQL_NO_DATA`), `SQLCloseCursor`, `SQLFreeStmt(SQL_CLOSE)`, new execute, `SQLPrepare`; pre-request validation failure leaves `SQLSetPos` usable; all-fail wire reply sets the flag.
- `bulk_operations_post_bulk_fetch_orientations` — host position unchanged: `NEXT`/`PRIOR`/`RELATIVE` continue, `FIRST`/`LAST`/`ABSOLUTE`/`BOOKMARK` reposition, and the window/pointer matches.
- `bulk_operations_after_extended_fetch_is_hy010` — `SQLExtendedFetch` then `SQLBulkOperations` on the same cursor is `HY010`.
- `bulk_operations_add_does_not_join_buffered_page` — after `SQL_ADD` the buffered page rows/statuses are unchanged and the inserted rows are not in fetch order.
- `bulk_operations_request_budget_and_reply_bounds` — host unit test of incremental budget stop (`HY000` before next row's values, transport usable after), final `encoded_len` check, rowset cap 65535, sidecar oversize reply whole-request `HY000` with empty `bulk_rows`, and `MAX_RECORDS` 16 diagnostic retention.
- `bulk_operations_data_at_execution_need_data` — bulk mode, static cursor, rowset 1: a bound column whose indicator is `SQL_DATA_AT_EXEC` or `SQL_LEN_DATA_AT_EXEC(length)` makes `SQL_ADD` and `SQL_UPDATE_BY_BOOKMARK` return `SQL_NEED_DATA` (99) with no `bulk` request and no status/buffer/`bulk_position_undefined`/cursor change; `SQLParamData` writes the bound `TargetValuePtr` address as the token and returns `SQL_NEED_DATA`; `SQLPutData` supplies the value; the final `SQLParamData` sends one `bulk` request with the assembled value and returns the operation's code (`SQL_SUCCESS`, status `SQL_ROW_ADDED`/`SQL_ROW_UPDATED`, `bulk_position_undefined` set); an operation with no data-at-execution cell never returns `SQL_NEED_DATA` (`DEF-2026-12-22-bulk-data-at-execution-need-data`).
- `bulk_operations_data_at_execution_multiple_columns_and_binding_offset` — rowset 2, two bound columns both data-at-execution, row-wise binding (`SQL_ATTR_ROW_BIND_TYPE` stride) with `SQL_ATTR_ROW_BIND_OFFSET_PTR`: `SQL_NEED_DATA`; tokens come row-major (row 1 column 1, row 1 column 2, row 2 column 1, row 2 column 2); each token equals `TargetValuePtr + binding offset + (row - 1) x stride` and the application's marker is readable at that address; values are assembled into the two request rows; column-wise binding tokens use `BufferLength` (variable C target) or the C type size; a `SQL_COLUMN_IGNORE` or `SQL_NULL_DATA` cell is not a data-at-execution cell and column 0 is never one (`DEF-2026-12-22-bulk-data-at-execution-need-data`).
- `bulk_operations_data_at_execution_chunking_and_param_data_rules` — a data-at-execution column: character C data sent in several `SQLPutData` calls is concatenated; a fixed-width C type second call is `HY019`; `SQL_NULL_DATA` supplies a null cell; `SQL_DEFAULT_PARAM` is `07S01`; null `DataPtr` with non-zero length `HY009`; negative non-`SQL_NTS`/non-`SQL_NULL_DATA` length `HY090`; data after `SQL_NULL_DATA` (and NULL after data) `HY020`; `SQLPutData` before the token or outside a sequence `HY010`; a second `SQLParamData` without `SQLPutData` `HY010`; null `ValuePtrPtr` while active `HY009`; `SQLParamData` with no sequence `HY010`; `SQL_NEED_LONG_DATA_LEN` is `"N"` so the macro length is ignored (`DEF-2026-12-22-bulk-data-at-execution-need-data`).
- `bulk_operations_data_at_execution_cancel_and_final_failure` — `SQLCancel` during the column sequence returns `SQL_SUCCESS` with no `bulk` request and leaves cursor state/position, statuses, rows-fetched, buffers, and `bulk_position_undefined` unchanged; a later `SQLBulkOperations` succeeds; a final `SQLParamData` whose operation fails per-row/whole returns the multirow return code (`SQL_SUCCESS_WITH_INFO` mixed, `SQL_ERROR` all/`N=1`/whole) with the operation's SQLSTATE and `SQL_DIAG_ROW_NUMBER`; the sequence is cleared after failure (`DEF-2026-12-22-bulk-data-at-execution-need-data`).
- `set_pos_multirow_update_data_at_execution_need_data` — bulk mode, static cursor, rowset 2, `SQL_CONCUR_LOCK`, row operation array `[SQL_ROW_PROCEED, SQL_ROW_IGNORE]` (and a variant with two targeted rows): multirow `SQLSetPos(0, SQL_UPDATE, SQL_LOCK_NO_CHANGE)` with a data-at-execution column returns `SQL_NEED_DATA` with no `bulk` request; only targeted rows' data-at-execution cells are collected in ascending row then column order (ignored/`SQL_ROW_NOROW`/`SQL_ROW_DELETED` rows are not targeted); tokens are the bound `TargetValuePtr` addresses; the final `SQLParamData` sends one `UPDATE_ROWS` request with assembled values and returns the multirow return code; statuses, rows fetched, and updated values follow the non-DAE multirow rules (`DEF-2026-12-22-bulk-data-at-execution-need-data`).
- `set_pos_sql_add_alias_data_at_execution_need_data` — bulk mode, `SQL_CONCUR_LOCK`, rowset 2: `SQLSetPos(0, SQL_ADD, SQL_LOCK_NO_CHANGE)` with a data-at-execution column follows the `SQL_ADD` column data-at-execution flow: `SQL_NEED_DATA`, row-major tokens, `SQLPutData` chunks, final `SQLParamData` sends `BULK_OPERATION_ADD` with assembled values, statuses `SQL_ROW_ADDED`, bookmark write-back, rows fetched 2, `bulk_position_undefined` set (`DEF-2026-12-22-bulk-data-at-execution-need-data`).
- `set_pos_multirow_without_bulk_is_hyc00` — `set-pos` mode (and default): `RowNumber = 0` `SQL_REFRESH`/`SQL_UPDATE`/`SQL_DELETE` on a positioned static cursor returns `HYC00`; the existing `set_pos_multirow_without_bulk_is_hyc00` stays green.
- `set_pos_multirow_validation_order` — forward-only cursor returns `HY109` and an unfetched static cursor `24000` before the capability check; positioned static without bulk is `HYC00`; `RowNumber = 0` with `SQL_POSITION` is `HY109` (also in bulk mode).
- `set_pos_multirow_locks_are_hyc00` — bulk mode, rowset 2: multirow `SQL_REFRESH`/`SQL_UPDATE`/`SQL_DELETE` with `SQL_LOCK_EXCLUSIVE`/`SQL_LOCK_UNLOCK` return `SQL_ERROR`/`HYC00` with no `bulk` request, statuses and buffers unchanged; `SQL_REFRESH` + `SQL_LOCK_NO_CHANGE` succeeds.
- `set_pos_sql_add_lock_requires_no_change` — bulk mode with `SQL_CONCUR_LOCK`: `SQLSetPos(0, SQL_ADD, SQL_LOCK_EXCLUSIVE)` and `SQL_LOCK_UNLOCK` return `SQL_ERROR`/`HY092` with no `bulk` request and statuses/buffers/rows-fetched unchanged; `SQL_LOCK_NO_CHANGE` inserts the rows (`[ADDED, ADDED]`).
- `set_pos_multirow_refresh_rows_refreshes_all` — rowset 2: `SQL_REFRESH` 0 → `SQL_SUCCESS`, `[SUCCESS, SUCCESS]`, rows fetched 2, current row and `SQL_ATTR_ROW_NUMBER` unchanged; row operation array `[IGNORE, PROCEED]` ignored; `DELETED`/`NOROW` elements remain and are skipped.
- `set_pos_multirow_update_rows_applies_row_operation_array` — rowset 3 `[PROCEED, IGNORE, PROCEED]`: `SQL_UPDATE` 0 → `SQL_SUCCESS`, `[UPDATED, untouched, UPDATED]`, rows fetched 2, ignored element data and status untouched, current row unchanged.
- `set_pos_multirow_delete_rows_applies_row_operation_array` — same for `SQL_DELETE`: `[DELETED, untouched, DELETED]`, rows fetched 2, current row unchanged; deleted rows are `HY109` afterwards.
- `set_pos_multirow_null_and_nonstandard_operation_values` — null operation pointer targets all rows; values other than `SQL_ROW_IGNORE` (e.g. 2) proceed.
- `set_pos_multirow_per_row_errors_and_rows_fetched` — `SQL_UPDATE`/`SQL_DELETE` targeting `NOROW`/`DELETED`/`ERROR`/not-in-snapshot is per-row `HY109` with status `ERROR` and row number; rows fetched is targeted count; null rows-fetched pointer writes nothing; sidecar failure on one of several rows gives `SWI`; all fail gives `SQL_ERROR`.
- `set_pos_multirow_return_code_rules` — `01xxx` warning on one/all rows and `N = 1` is `SQL_SUCCESS_WITH_INFO`; zero targeted rows is `SQL_SUCCESS` with rows-fetched 0; null status pointer accepted.
- `set_pos_multirow_whole_rowset_error` — mock whole-request failure, timeout, or transport failure returns `SQL_ERROR`, buffers undefined, cursor position/current row unchanged.
- `set_pos_sql_add_alias_inserts_all_rows` — bulk mode `SQLSetPos(0, SQL_ADD, SQL_LOCK_NO_CHANGE)` inserts all `N` rows like `SQLBulkOperations(SQL_ADD)`, statuses `ADDED`, bookmark write-back, rows fetched `N`, sets `bulk_position_undefined`.
- `set_pos_sql_add_alias_honors_row_number` — rowset size 2 (extra buffers for 3): `RowNumber = 2` inserts element 2 only; `RowNumber = 3` inserts the extra element at index 2 (reference example); `RowNumber = 4` is `HY107`; statuses/rows fetched/flag match.
- `set_pos_sql_add_alias_capability_and_validation_order` — without bulk write capability `SQL_ADD` stays `HYC00` (existing `set_pos_add_is_hyc00` stays green); with capability a forward-only cursor is `HYC00` not `HY109`; a non-`SQL_LOCK_NO_CHANGE` lock is `HY092` in bulk/set-pos mode (bulk advertises `supports_set_pos`, so EXCLUSIVE/UNLOCK are valid locks; `SQL_ADD` requires `SQL_LOCK_NO_CHANGE`) before the `SQL_CONCUR_READ_ONLY` check; without `supports_set_pos` it stays `HYC00` from the bulk-write capability check; unknown lock `HY092` in bulk/set-pos mode; value/result-column rules match `SQLBulkOperations(SQL_ADD)`.
- `set_pos_sql_add_alias_rejected_after_bulk_operations` — after a wire-reaching `SQLBulkOperations`, `SQLSetPos(SQL_ADD)` returns `HY109` (flag check first).
- `set_pos_single_row_unchanged_in_bulk_mode` — existing single-row `SQL_POSITION`/`REFRESH`/`DELETE` behavior and validation are unchanged with bulk capability on, except that REFRESH with `SQL_LOCK_EXCLUSIVE` now succeeds (bulk advertises `supports_set_pos`, which enables the lock, per `static-cursor-self-update-detection`); `SQL_UPDATE` follows the reference value rules: `SQL_NTS` accepted for `SQL_C_CHAR`/`SQL_C_WCHAR`/`SQL_C_BINARY`, any other negative length `HY090`, a null data pointer with length 0 is `HY009` (host-defined), a null data pointer with any other non-NULL/non-ignore/non-data-at-execution length is `HY090`, and a data-at-execution indicator follows the single-row column flow in `docs/test-specs/phase-9/sqlsetpos.md`.
- `set_pos_optimistic_concurrency_substitution_unchanged` — `SQL_CONCUR_VALUES`/`ROWVER` still substitute `LOCK` (bulk mode) with `01S02` and make no version/value comparison; without `supports_set_pos` they substitute `READ_ONLY`.
- `set_stmt_attr_row_operation_ptr_host_owned` — `SQLSetStmtAttr`/`SQLGetStmtAttr` round-trip any address including null; ARD header `SQL_DESC_ARRAY_STATUS_PTR` set/get shares the store; `value_width` treats it as pointer width; succeeds with no sidecar support and the mock no longer answers `HYC00`.
- `set_stmt_attr_row_operation_ptr_read_at_call_time` — the array is read at the `SQLSetPos` call; changing the pointer between fetches changes targeting; `SQLBulkOperations` and `SQL_POSITION` ignore it.
- `get_info_static_cursor_bulk_bits` — standard masks per capability: bulk mode A1 `0xF1FCF` / A2 `0x28E3` / `SQL_ROW_UPDATES` `"Y"` / sensitivity `0x6` / scroll concurrency `3`; bulk-without-set-pos A1 `0x8020F` / A2 `0x2881` / `"N"` / 0 / 1; without bookmarks A1 `0x207`; set-pos A1 `0x1FCF` / A2 `0x28E3`; default A1 `0x20F` / A2 `0x2881` / `"N"` / 0 / 1; no-static A1 0 / A2 0; no new multirow bit.
- `get_info_effective_bulk_capability_matrix` — host unit test over all `SidecarCapabilities` static/bulk/set_pos/bookmarks combinations: effective read = static && bulk; write = read && set_pos; by-bookmark gating; the CA1 bits follow.
- `get_functions_bulk_operations_supported` — `SQLGetFunctions` id 24 is `SQL_TRUE` in every mode (individual, ODBC 3.x bitmap via `SQL_FUNC_EXISTS`, ODBC 2.x `array[24]`); `SQLBulkOperations` is in `exported-symbols.txt` (103 lines, 93 exports, 30 wide); `connect.rs` sidecar-unimplemented override case updated.
- `bulk_operations_wire_shape_and_governed_classification` — red contract over proto sources and generated descriptors: `Request.bulk = 46`, `BulkRequest`/`BulkRow`/`BulkOperation`/`BulkRowResult` field numbers as §2, `OperationResponse.bulk_rows = 14`, hello fields 18/25, `GOVERNED` 26, operation list 37 (26/11), `authorization.rs` extraction, no version bump; mock `request_name` maps `Bulk` to `"bulk"`.
- `bulk_operations_host_wire_gating` — raw-gRPC test: host hello sets bit 18; the host sends `bulk` only when the mock advertised bit 25 and static; default/`set-pos` never receive it; `bulk` is governed.
- `bulk_operations_mock_bulk_mode_contract` — mock `bulk` advertises the four capabilities, `set-pos` keeps bulk false, handler implements all seven operations with snapshot mutation/inserted-row bookmarks and re-execute rebuilding the snapshot; failure knobs behave as §6 pins.
- `bulk_operations_bulk_read_only_capability` — `MOCK_SIDECAR_BULK_NO_SET_POS=1`: `SQL_FETCH_BY_BOOKMARK` succeeds, write operations return `HY092` at effective read-only, multirow `SQL_REFRESH`/`SQL_UPDATE`/`SQL_DELETE` return `HYC00` at the existing `supports_set_pos` gate (no `BulkRequest` sent), and `SQLGetInfo` has only `0x80000`.
- `bulk_operations_rust_sample_bulk_support` — sample hello advertises `supports_bulk_operations`; `bulk` requests are routed over the CSV snapshot; all seven operations and re-execute visibility work; advertised `set_pos` no longer returns `HYC00`; `UNIMPLEMENTED_FUNCTIONS` still excludes `SQLBulkOperations`/`SQLSetPos`.
- `bulk_operations_csharp_java_dispatcher_updates` — `GovernedOperation`/`governedOperation` map `Bulk` to `"bulk"` and build-context ids; `server_operation_enum.rs` asserts 37 fields, `GOVERNED` 26 and `"bulk"` in the list; samples do not advertise `supports_bulk_operations`.
- `bulk_operations_guard_test_and_docs_updates` — `statement_attributes.rs` row-operation test is the host-owned round-trip; `domain_types.rs` `CursorCapabilities` guard unchanged; docs listed in §6 updated; `DEF-2026-12-12-bulk-operations-are-out-of-v1` resolved/archived, `DEF-2026-12-22-sqlgetinfo-ca1-bit-values` resolved, and `DEF-2026-12-22-bulk-data-at-execution-need-data` resolved by the follow-up task `data-at-execution-phase-gaps`; operator drafts updated.
- `bulk_operations_bound_numeric_uses_ard_precision_scale` — bulk mode, decimal column bound with `SQL_C_NUMERIC`, ARD `SQL_DESC_PRECISION` 5 / `SQL_DESC_SCALE` 2, struct magnitude 12345 with deliberate struct precision/scale bytes 9/7: `SQL_ADD` (or `SQL_UPDATE_BY_BOOKMARK`) succeeds and the raised `SetPosValue` decimal is 123.45, matching `SQLSetPos` UPDATE (`DEF-2026-12-23-sqlbulkoperations-numeric-ard-precision`); host-local test in `statement_bulk_operations.rs`, mirroring `set_pos_update_bound_numeric_uses_ard_scale` in `test-harness/tests/statement_set_pos.rs`.

## Expected outcomes

| Scenario | Expected outcome (flex, host-only) |
| --- | --- |
| bulk_operations_handle_and_connection_validation | `SQL_INVALID_HANDLE`, no request |
| bulk_operations_need_data_gate_is_hy010 | `HY010`, no request |
| bulk_operations_not_executed_is_hy010 | `HY010` |
| bulk_operations_executed_without_open_cursor_is_24000 | `24000` |
| bulk_operations_invalid_operation_is_hy092 | `HY092` for 99; 4/5/6/7 pass step 4 |
| bulk_operations_forward_only_is_hyc00 | `HYC00` |
| bulk_operations_without_capability_is_hyc00 | `HYC00`, no `bulk` request |
| bulk_operations_read_only_writes_are_hy092_fetch_allowed | writes `HY092`; fetch `SQL_SUCCESS` |
| bulk_operations_by_bookmark_requires_bookmarks_and_column_zero | `HY092` for 5/6/7; `SQL_ADD` succeeds |
| bulk_operations_add_bound_column_past_result_is_07009 | `07009` whole-call |
| bulk_operations_update_no_updatable_bound_column_is_21s02 | `21S02` whole-call |
| bulk_operations_update_all_ignored_columns_is_per_row_21s02 | per-row `21S02`, status `ERROR`; return per multirow rule |
| bulk_operations_value_rules_are_per_row | `SQL_NTS` accepted; per-row `HY090`/`HY009`; data-at-execution indicator enters the column flow; null/ignore sent; `N=1` `SQL_ERROR` |
| bulk_operations_add_inserts_rows_and_assigns_bookmarks | `SQL_SUCCESS`, `[ADDED, ADDED]`, fetched 2, bookmarks `row_count+k` |
| bulk_operations_add_before_fetch_succeeds | `SQL_SUCCESS` without prior fetch |
| bulk_operations_add_fixed_bookmarks_no_write_back | `SQL_SUCCESS`, no write-back in fixed mode |
| bulk_operations_add_ignored_columns_inserts_defaults | `SQL_SUCCESS`, `ADDED`, defaults row |
| bulk_operations_add_column_zero_unbound_succeeds | `SQL_SUCCESS` |
| bulk_operations_add_per_row_and_whole_call_failures | partial `SWI`; all/`N=1` `SQL_ERROR`; whole `SQL_ERROR`, flag set |
| bulk_operations_update_by_bookmark_updates_rows | `SQL_SUCCESS`, `[UPDATED, UPDATED]`, values visible |
| bulk_operations_delete_by_bookmark_deletes_rows | `SQL_SUCCESS`, `[DELETED]`, later `HY109`, re-execute gone |
| bulk_operations_fetch_by_bookmark_reads_rows | `SQL_SUCCESS`, values + column 0, fetched `N` |
| bulk_operations_fetch_by_bookmark_warning_is_success_with_info | `SWI`, `SUCCESS_WITH_INFO`; null status pointer ok |
| bulk_operations_bookmark_validation | zero/null/out-of-range `HY111`; deleted `HY109`; inserted valid; fetch-scroll inserted `HY111` |
| bulk_operations_partial_failure_return_code_and_rows_fetched | mixed `SWI`; all/`N=1` `SQL_ERROR`; fetched `N`; null pointers safe |
| bulk_operations_row_wise_and_column_wise_binding | correct element buffers with stride/offset |
| bulk_operations_cursor_position_undefined_lifecycle | `HY109` after wire call; cleared by fetch/close/execute/prepare; rejected call leaves unset |
| bulk_operations_post_bulk_fetch_orientations | position unchanged; NEXT/PRIOR/RELATIVE continue; FIRST/LAST/ABSOLUTE/BOOKMARK reposition |
| bulk_operations_after_extended_fetch_is_hy010 | `HY010` |
| bulk_operations_add_does_not_join_buffered_page | buffered page/fetch order unchanged |
| bulk_operations_request_budget_and_reply_bounds | `HY000` before next row; transport usable; reply bound whole failure; 16 diags |
| bulk_operations_data_at_execution_need_data | `SQL_NEED_DATA` (99), no `bulk` request; token = bound `TargetValuePtr` address; final `SQLParamData` sends `bulk` and returns its code; no-DAE call never `SQL_NEED_DATA` |
| bulk_operations_data_at_execution_multiple_columns_and_binding_offset | row-major token order; token address = bound + offset + (row - 1) x element size; column-wise element sizes; ignore/null/column 0 not DAE |
| bulk_operations_data_at_execution_chunking_and_param_data_rules | chunks concatenated; `HY019`/`07S01`/`HY009`/`HY090`/`HY020`/`HY010`; macro length ignored (`SQL_NEED_LONG_DATA_LEN` `"N"`) |
| bulk_operations_data_at_execution_cancel_and_final_failure | cancel `SQL_SUCCESS`, no request, state unchanged, retry works; final failure returns multirow code/SQLSTATE and row number |
| set_pos_multirow_update_data_at_execution_need_data | `SQL_NEED_DATA`; only targeted rows' cells, ascending row then column; final `UPDATE_ROWS` with assembled values; multirow return/status rules |
| set_pos_sql_add_alias_data_at_execution_need_data | `SQL_NEED_DATA`; row-major tokens; final `ADD` with assembled values; `[ADDED, ADDED]`, bookmarks, flag set |
| set_pos_multirow_without_bulk_is_hyc00 | `HYC00` (existing test stays green) |
| set_pos_multirow_validation_order | forward-only `HY109`; unfetched `24000`; then `HYC00`; `SQL_POSITION` 0 `HY109` |
| set_pos_multirow_locks_are_hyc00 | EXCLUSIVE/UNLOCK `HYC00`, no `bulk` request, statuses/buffers unchanged; `NO_CHANGE` succeeds |
| set_pos_sql_add_lock_requires_no_change | EXCLUSIVE/UNLOCK `HY092`, no `bulk` request; `NO_CHANGE` `[ADDED, ADDED]` |
| set_pos_multirow_refresh_rows_refreshes_all | `SQL_SUCCESS`, `[SUCCESS, SUCCESS]`, fetched 2; DELETED/NOROW skipped |
| set_pos_multirow_update_rows_applies_row_operation_array | `[UPDATED, untouched, UPDATED]`, fetched 2 |
| set_pos_multirow_delete_rows_applies_row_operation_array | `[DELETED, untouched, DELETED]`, fetched 2 |
| set_pos_multirow_null_and_nonstandard_operation_values | null = all proceed; non-IGNORE proceeds |
| set_pos_multirow_per_row_errors_and_rows_fetched | per-row `HY109`/`ERROR`; fetched = targeted; partial `SWI`; all `SQL_ERROR` |
| set_pos_multirow_return_code_rules | `01xxx` → `SWI` any count; zero targeted `SQL_SUCCESS`, fetched 0 |
| set_pos_multirow_whole_rowset_error | `SQL_ERROR`, buffers undefined, cursor unchanged |
| set_pos_sql_add_alias_inserts_all_rows | `SQL_SUCCESS`, `[ADDED × N]`, bookmarks written, flag set |
| set_pos_sql_add_alias_honors_row_number | 1-based element; `n = N+1` allowed; `n > N+1` `HY107` |
| set_pos_sql_add_alias_capability_and_validation_order | no cap `HYC00`; forward-only `HYC00`; EXCLUSIVE/UNLOCK lock valid in bulk mode so `SQL_ADD` rejects it `HY092` before `READ_ONLY`; without `supports_set_pos` stays `HYC00`; unknown lock `HY092`; bulk add rules |
| set_pos_sql_add_alias_rejected_after_bulk_operations | `HY109` |
| set_pos_single_row_unchanged_in_bulk_mode | single-row position/refresh/delete unchanged, REFRESH+EXCLUSIVE now succeeds in bulk mode; UPDATE `SQL_NTS` ok, other negative length `HY090`, null pointer length 0 `HY009` / non-zero `HY090`; DAE indicator enters single-row column flow |
| set_pos_optimistic_concurrency_substitution_unchanged | `01S02` substitution unchanged, no version compare |
| set_stmt_attr_row_operation_ptr_host_owned | round-trip + ARD header shared; no sidecar request; mock no `HYC00` |
| set_stmt_attr_row_operation_ptr_read_at_call_time | read at call time; bulk/position ignore |
| get_info_static_cursor_bulk_bits | exact standard A1/A2/sensitivity/ROW_UPDATES/scroll-concurrency table per capability (see §1 and `static-cursor-self-update-detection.md`) |
| get_info_effective_bulk_capability_matrix | read = static && bulk; write = read && set_pos |
| get_functions_bulk_operations_supported | id 24 true in every mode; 103 symbols / 93 exports |
| bulk_operations_wire_shape_and_governed_classification | field numbers, 26/11 lists, 37 names, no version bump |
| bulk_operations_host_wire_gating | bit 18 on hello; `bulk` only with bit 25 + static |
| bulk_operations_mock_bulk_mode_contract | `bulk` advertises four bits; seven ops; knobs behave |
| bulk_operations_bulk_read_only_capability | FETCH ok; writes `HY092`; bulk-without-set-pos A1 `0x8020F` / A2 `0x2881` / `"N"` / sensitivity 0 / concurrency 1; multirow `HYC00` |
| bulk_operations_rust_sample_bulk_support | advertises; seven ops; `set_pos` works; list unchanged |
| bulk_operations_csharp_java_dispatcher_updates | `Bulk` → `"bulk"`; 37/26; no advertisement |
| bulk_operations_guard_test_and_docs_updates | guards pass with new counts; docs/deferred/drafts updated |
| bulk_operations_bound_numeric_uses_ard_precision_scale | `SQL_SUCCESS`; `SetPosValue` decimal 123.45 from ARD precision 5 / scale 2; struct precision/scale bytes ignored |

## Replay plan

Every scenario above is a host-only direct test (SDK conformance, raw-gRPC /
mock-sidecar wire, ABI, sample, or tree guard). None has a `ScenarioDefinition`
or a baseline capture; none is on the golden list, none has a `PENDING_REPLAY`
entry, and none is auto-pending. There is no `REQUIRED_SCENARIOS` name and no
`test-data/expected` change, and `SQLBulkOperations` is never captured against
SQL Server.

Per-scenario outcome: all 67 scenarios fail on the pre-Phase-10 tree (red
contract: export, capability, `bulk` mode, wire messages, and host paths are
absent) and pass once the coder lands ADR 0040 decisions 1–8. Expected outcomes
are asserted directly (no `step_matches`; no DriverApi methods). The two
round-1 revision scenarios added for
`static-cursor-self-update-detection` (`set_pos_multirow_locks_are_hyc00`,
`set_pos_sql_add_lock_requires_no_change`) and the fetch-mark assertions added
in `statement_bulk_operations.rs` are red until that task's host rules land
(multirow lock `HYC00`, `SQL_ADD` lock `HY092`, updated-mark consumption);
their other assertions are green now.

`DEF-2026-12-22-bulk-data-at-execution-need-data`: no replay scenario (host-
local, no baseline capture, no `REQUIRED_SCENARIOS` name). Its host-local
tests are the six column data-at-execution scenarios above in
`test-harness/tests/statement_bulk_operations.rs`
(`bulk_operations_data_at_execution_need_data`,
`bulk_operations_data_at_execution_multiple_columns_and_binding_offset`,
`bulk_operations_data_at_execution_chunking_and_param_data_rules`,
`bulk_operations_data_at_execution_cancel_and_final_failure`,
`set_pos_multirow_update_data_at_execution_need_data`,
`set_pos_sql_add_alias_data_at_execution_need_data`); they replace the removed
`bulk_operations_data_at_execution_is_hyc00` deviation assertion and are red
until the coder implements the column flow, then green.

`bulk_operations_bound_numeric_uses_ard_precision_scale` covers
`DEF-2026-12-23-sqlbulkoperations-numeric-ard-precision`: its host-local test in
`test-harness/tests/statement_bulk_operations.rs` is red until the coder reads
the ARD `SQL_DESC_PRECISION`/`SQL_DESC_SCALE` in the `SQLBulkOperations`
bound-column `SQL_C_NUMERIC` path (today it uses the defaults 38/0) and green
after, matching `SQLSetPos` UPDATE's `set_pos_update_bound_numeric_uses_ard_scale`.
It has no `ScenarioDefinition`, no baseline capture, no `REQUIRED_SCENARIOS`
name, and no golden-list or `PENDING_REPLAY` entry.

Run with PowerShell 7 from the repo root, `--test-threads=1` because the tests
mutate `MOCK_SIDECAR_*`:

- `cargo test -p flex-odbc-test-harness --test statement_bulk_operations -- --test-threads=1`
- `cargo test -p flex-odbc-test-harness --test statement_set_pos -- --test-threads=1`
- `cargo test -p flex-odbc-test-harness --test statement_attributes --test server_operation_enum --test domain_types --test connection_get_info --test connection_get_functions --test ffi_hot_path -- --test-threads=1`
- `cargo test -p flex-odbc-abi-tests --test connect -- --test-threads=1`
- `cargo test -p flex-odbc-proto --test schema_compat` with
  `PROTO_COMPAT_BASE=main`
- Rust sample tests: `cargo test --manifest-path samples/rust-sample/Cargo.toml -- --test-threads=1`
- Host unit tests in `sdk` (effective-capability matrix, budget accounting).

The mock-sidecar tests spawn `mock_sidecar` with `MOCK_SIDECAR_MODE=bulk` (and
`set-pos`/default for the capability-absent paths), use the existing
`MOCK_SIDECAR_REPORT` to check `request bulk` presence/absence, and the raw
gRPC tests drive `Sidecar.Call` directly. No `dotnet`/`mvn` run is required for
this fixture; the C#/Java checks are source-reading guards plus the existing
builds.

## Conflicts / pending

- **Reference inconsistency (fetch before bulk)**: the develop-app "Updating
  Data with SQLBulkOperations" page says the call "can be used only after a
  call to SQLFetch or SQLFetchScroll", while the function page and the Block
  Cursors page say an ODBC 3.x application may call
  `SQLBulkOperations(SQL_ADD)` before fetching. ADR 0040 follows the function
  page; the spec tests no-prior-fetch `SQL_ADD`.
- **Reference inconsistency (`SQL_ATTR_ROW_OPERATION_PTR` null pointer)**: the
  `SQLSetStmtAttr` page says a null pointer means "the driver does not return
  row status values", while the `SQLSetPos` page says a null pointer means all
  rows proceed. ADR 0040 follows `SQLSetPos`; tests assert all-proceed and that
  the row status array is still written.
- **Driver-defined choices (reference silent)**: bookmark validation (`HY111`
  for zero/null/out-of-range, `HY109` for deleted), inserted-row bookmarks, the
  post-bulk fetch orientation (host leaves position unchanged), `SQL_ADD`
  bookmark write-back only in variable mode, and `SQLGetFunctions` returning
  true regardless of capability. All are pinned in Design in force.
- **Resolved deviation**: `DEF-2026-12-22-bulk-data-at-execution-need-data`
  (data-at-execution columns returned `HYC00` at value collection instead of
  `SQL_NEED_DATA`) is resolved by the follow-up task
  `data-at-execution-phase-gaps` with the column data-at-execution flow in
  Design in force and the host-local scenarios above; no baseline capture is
  involved. The same task resolves
  `DEF-2026-12-23-sqlsetenvattr-streamed-phase-gate` with the environment
  phase gate in `docs/test-specs/phase-5/sql-get-env-attr.md` and
  `docs/test-specs/phase-10/call-lifetime.md`.
- **Reference HY090 and host-defined HY009 value rules**: the reference HY090
  rows name only `SQL_C_CHAR`/`SQL_C_BINARY` in the negative-length clause; the
  host treats `SQL_C_WCHAR` as the Unicode twin of `SQL_C_CHAR` and returns
  `HY090` for a negative non-`SQL_NTS` length on all C targets with a non-null
  data pointer. The reference is silent on a null data pointer for
  `SQLBulkOperations` and for `SQLSetPos` with length 0 (host-defined `HY009` in
  both cases); `SQLSetPos` null pointer with a length other than 0 (and not
  `SQL_NULL_DATA`/`SQL_COLUMN_IGNORE`/data-at-execution) is the reference's
  `HY090`.
- **Deferred defects**: non-standard `SQL_CA1_POS_*`/`SQL_CA1_LOCK_NO_CHANGE`
  constants and `SQL_CA2_CRC_EXACT` verification
  (`DEF-2026-12-22-sqlgetinfo-ca1-bit-values`, resolved by the merged task
  `static-cursor-self-update-detection`); optimistic concurrency
  substitution (no version/value compare); `HY011` for
  `SQL_ATTR_ROW_STATUS_PTR` between fetch and bulk not enforced (2.x DM rule);
  `SQL_ROW_SUCCESS_WITH_INFO` for `SQL_UPDATE` warnings mapped host-side though
  the mock produces none; C#/Java full support follow-ups.
- **Resolved deferred entry**: `DEF-2026-12-12-bulk-operations-are-out-of-v1`
  is resolved and archived by this phase; the roadmap out-of-scope bullet and
  Phase 9 note are updated accordingly.
- **No capture, no capture conflict**: nothing in this spec is captured; no
  baseline JSON or CSV is read or written.




