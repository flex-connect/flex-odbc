# Statement call lifetime (Phase 10, host/server infrastructure)

Plan task: `10-call-lifetime`. This slice is host/server concurrency
infrastructure, not a new ODBC entrypoint. It has no SQL Server capture: it
adds no baseline scenario and changes no `test-data/expected/*`,
`REQUIRED_SCENARIOS`, the golden replay set, or `PENDING_REPLAY`. The baseline
tool is not run.

Methods are named after the ODBC entrypoint without the `SQL` prefix:
`set_stmt_attr`, `set_connect_attr`, `cancel_handle`, `num_result_cols`, `execute`, `free_handle`,
`disconnect`, `exec_direct`, `prepare`, `fetch`, `get_data`, `bind_parameter`,
`close_cursor`; host infrastructure adds `acquire_until`, `try_acquire`,
`wait_until`, `request_with_refresh_until`, `notify` (with
`NotifyOutcome::{Sent, Deferred, Failed}`), `begin_reopen_until`,
`enqueue`/`cancel_queued`, `with_deadline`, and `IpcError::transport_applied_fate`
(the fatal/non-fatal error predicate; the Part 5 page-retention unit test is
`a_release_failure_keeps_the_page_for_every_error_class` in the inline
`#[cfg(test)] mod tests` block of `sdk/src/odbc/ffi/statement/mod.rs`).

## Reference

- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlsetstmtattr-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlsetconnectattr-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlcancelhandle-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlnumresultcols-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlexecute-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlfreehandle-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqldisconnect-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlexecdirect-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlprepare-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlfetch-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetdata-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlbindparameter-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlclosecursor-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/develop-app/retrieving-output-parameters-using-sqlgetdata?view=sql-server-ver17
  (the `SQL_PARAM_DATA_AVAILABLE` function-sequence whitelist, fetched
  2026-12-24)

## Reference digest

Verbatim from the pages above. Do not paraphrase.

### `set_stmt_attr` — SQLSetStmtAttr

Returns:

> SQL\_SUCCESS, SQL\_SUCCESS\_WITH\_INFO, SQL\_ERROR, or SQL\_INVALID\_HANDLE.

SQLSTATE (verbatim rows):

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01000 | General warning | Driver-specific informational message. (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
| 01S02 | Option value changed | The driver did not support the value specified in *ValuePtr*, or the value specified in *ValuePtr* was invalid because of implementation working conditions, so the driver substituted a similar value. (**SQLGetStmtAttr** can be called to determine the temporarily substituted value.) The substitute value is valid for the *StatementHandle* until the cursor is closed, at which point the statement attribute reverts to its previous value. The statement attributes that can be changed are: SQL\_ATTR\_CONCURRENCY SQL\_ATTR\_CURSOR\_TYPE SQL\_ATTR\_KEYSET\_SIZE SQL\_ATTR\_MAX\_LENGTH SQL\_ATTR\_MAX\_ROWS SQL\_ATTR\_QUERY\_TIMEOUT SQL\_ATTR\_ROW\_ARRAY\_SIZE SQL\_ATTR\_SIMULATE\_CURSOR (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
| 08S01 | Communication link failure | The communication link between the driver and the data source to which the driver was connected failed before the function completed processing. |
| 24000 | Invalid cursor state | The *Attribute* was SQL\_ATTR\_CONCURRENCY, SQL\_ATTR\_CURSOR\_TYPE, SQL\_ATTR\_SIMULATE\_CURSOR, or SQL\_ATTR\_USE\_BOOKMARKS, and the cursor was open. |
| HY000 | General error | An error occurred for which there was no specific SQLSTATE and for which no implementation-specific SQLSTATE was defined. The error message returned by **SQLGetDiagRec** in the *\*MessageText* buffer describes the error and its cause. |
| HY001 | Memory allocation error | The driver was unable to allocate memory required to support execution or completion of the function. |
| HY009 | Invalid use of null pointer | The *Attribute* argument identified a statement attribute that required a string attribute, and the *ValuePtr* argument was a null pointer. |
| HY010 | Function sequence error | (DM) An asynchronously executing function was called for the connection handle that is associated with the *StatementHandle*. This asynchronous function was still executing when the **SQLSetStmtAttr** function was called. (DM) **SQLExecute**, **SQLExecDirect**, or **SQLMoreResults** was called for the *StatementHandle* and returned SQL\_PARAM\_DATA\_AVAILABLE. This function was called before data was retrieved for all streamed parameters. (DM) An asynchronously executing function was called for the *StatementHandle* and was still executing when this function was called. (DM) **SQLExecute**, **SQLExecDirect**, **SQLBulkOperations**, or **SQLSetPos** was called for the *StatementHandle* and returned SQL\_NEED\_DATA. This function was called before data was sent for all data-at-execution parameters or columns. |
| HY011 | Attribute cannot be set now | The *Attribute* was SQL\_ATTR\_CONCURRENCY, SQL\_ ATTR\_CURSOR\_TYPE, SQL\_ ATTR\_SIMULATE\_CURSOR, or SQL\_ ATTR\_USE\_BOOKMARKS, and the statement was prepared. |
| HY013 | Memory management error | The function call could not be processed because the underlying memory objects could not be accessed, possibly because of low memory conditions. |
| HY017 | Invalid use of an automatically allocated descriptor handle | (DM) The *Attribute* argument was SQL\_ATTR\_IMP\_ROW\_DESC or SQL\_ATTR\_IMP\_PARAM\_DESC. (DM) The *Attribute* argument was SQL\_ATTR\_APP\_ROW\_DESC or SQL\_ATTR\_APP\_PARAM\_DESC, and the value in *ValuePtr* was an implicitly allocated descriptor handle other than the handle originally allocated for the ARD or APD. |
| HY024 | Invalid attribute value | Given the specified *Attribute* value, an invalid value was specified in *ValuePtr*. (The Driver Manager returns this SQLSTATE only for connection and statement attributes that accept a discrete set of values, such as SQL\_ATTR\_ACCESS\_MODE or SQL\_ ATTR\_ASYNC\_ENABLE. For all other connection and statement attributes, the driver must verify the value specified in *ValuePtr*.) The *Attribute* argument was SQL\_ATTR\_APP\_ROW\_DESC or SQL\_ATTR\_APP\_PARAM\_DESC, and *ValuePtr* was an explicitly allocated descriptor handle that is not on the same connection as the *StatementHandle* argument. |
| HY090 | Invalid string or buffer length | (DM) *\*ValuePtr* is a character string, and the *StringLength* argument was less than 0 but was not SQL\_NTS. |
| HY092 | Invalid attribute/option identifier | (DM) The value specified for the argument *Attribute* was not valid for the version of ODBC supported by the driver. (DM) The value specified for the argument *Attribute* was a read-only attribute. |
| HY117 | Connection is suspended due to unknown transaction state. Only disconnect and read-only functions are allowed. | (DM) For more information about suspended state, see [SQLEndTran Function](sqlendtran-function). |
| HYC00 | Optional feature not implemented | The value specified for the argument *Attribute* was a valid ODBC statement attribute for the version of ODBC supported by the driver but was not supported by the driver. The *Attribute* argument was SQL\_ATTR\_ASYNC\_ENABLE, and a call to **SQLGetInfo** with an *InfoType* of SQL\_ASYNC\_MODE returns SQL\_AM\_CONNECTION. The *Attribute* argument was SQL\_ATTR\_ENABLE\_AUTO\_IPD, and the value of the connection attribute SQL\_ATTR\_AUTO\_IPD was SQL\_FALSE. |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. The connection timeout period is set through **SQLSetConnectAttr**, SQL\_ATTR\_CONNECTION\_TIMEOUT. |
| IM001 | Driver does not support this function | (DM) The driver associated with the *StatementHandle* does not support the function. |
| S1118 | Driver does not support asynchronous notification | If calling **SQLSetStmtAttr** to set SQL\_ATTR\_ASYNC\_STMT\_EVENT; asynchronous notification is not supported by the driver. |

Applicable argument rule:

> *StringLength* [Input] If *Attribute* is an ODBC-defined attribute and
> *ValuePtr* points to a character string or a binary buffer, this argument
> should be the length of \**ValuePtr*. If *Attribute* is an ODBC-defined
> attribute and *ValuePtr* is an integer, *StringLength* is ignored.

`SQL_ATTR_QUERY_TIMEOUT` (verbatim from the same page's statement-attribute
table):

> SQL\_ATTR\_QUERY\_TIMEOUT (ODBC 1.0) | An SQLULEN value corresponding to the
> number of seconds to wait for a SQL statement to execute before returning to
> the application. If *ValuePtr* is equal to 0 (default), there is no timeout.
> If the specified timeout exceeds the maximum timeout in the data source or is
> smaller than the minimum timeout, **SQLSetStmtAttr** substitutes that value
> and returns SQLSTATE 01S02 (Option value changed). Note that the application
> need not call **SQLCloseCursor** to reuse the statement if a **SELECT**
> statement timed out. The query timeout set in this statement attribute is
> valid in both synchronous and asynchronous modes.

The attribute is "the number of seconds to wait for a SQL statement to
execute"; the host's implementation choice is that the wait covers the whole
call — the round-trip slot, the channel reopen, and the response — not only the
response wait. `0` stays "no timeout".

### `cancel_handle` — SQLCancelHandle

Returns:

> SQL\_SUCCESS, SQL\_SUCCESS\_WITH\_INFO, SQL\_ERROR, or SQL\_INVALID\_HANDLE.

SQLSTATE (verbatim rows):

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01000 | General warning | Driver-specific informational message. (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
| HY000 | General error | An error occurred for which there was no specific SQLSTATE and for which no implementation-specific SQLSTATE was defined. The error message returned by [SQLGetDiagRec](sqlgetdiagrec-function) in the argument *\*MessageText* buffer describes the error and its cause. |
| HY001 | Memory allocation error | The driver was unable to allocate memory required to support execution or completion of the function. |
| HY010 | Function sequence error | An asynchronously executing, statement-related function was called for one of the statement handles associated with the *Handle*, and *HandleType* was set to SQL\_HANDLE\_DBC. The asynchronous function was still executing when **SQLCancelHandle** was called. (DM) The *HandleType* argument was SQL\_HANDLE\_STMT; an asynchronously executing function was called on the associated connection handle; and the function was still executing when this function was called. (DM) **SQLExecute**, **SQLExecDirect**, or **SQLMoreResults** was called for one of the statement handles associated with the *Handle* and *HandleType* was set to SQL\_HANDLE\_DBC, and returned SQL\_PARAM\_DATA\_AVAILABLE. This function was called before data was retrieved for all streamed parameters.**SQLBrowseConnect** was called for *ConnectionHandle*, and returned SQL\_NEED\_DATA. This function was called before the browsing process completed. |
| HY013 | Memory management error | The function call could not be processed because the underlying memory objects could not be accessed, possibly because of low memory conditions. |
| HY092 | Invalid attribute/option identifier | *HandleType* was set to SQL\_HANDLE\_ENV or SQL\_HANDLE\_DESC. |
| HY117 | Connection is suspended due to unknown transaction state. Only disconnect and read-only functions are allowed. | (DM) For more information about suspended state, see [SQLEndTran Function](sqlendtran-function). |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. The connection timeout period is set through **SQLSetConnectAttr**, SQL\_ATTR\_CONNECTION\_TIMEOUT. |
| IM001 | Driver does not support this function | (DM) The driver associated with the *Handle* does not support the function. |

> If **SQLCancelHandle** is called with *HandleType* set to SQL\_HANDLE\_STMT,
> it can return any SQLSTATE that can be returned by the function **SQLCancel**.

Applicable argument rules and comments (verbatim):

> *HandleType* [Input] The type of the handle on which to cancel processing.
> Valid values are SQL\_HANDLE\_DBC or SQL\_HANDLE\_STMT.

> *Handle* [Input] The handle on which to cancel processing.

> If *Handle* is not a valid handle of the type specified by *HandleType*,
> **SQLCancelHandle** returns SQL\_INVALID\_HANDLE.

> If there are no operations in progress on *Handle* the call to
> **SQLCancelHandle** has no effect.

> When **SQLCancelHandle** is called to cancel a function running asynchronously
> in a connection, diagnostic records posted by **SQLCancelHandle** are appended
> to those returned by the operation being canceled; **SQLCancelHandle** does
> not return diagnostic records, however, when canceling a function running on a
> connection on another thread.

> If a function is being executed when **SQLCancelHandle** is called on another
> thread to cancel the function, it is possible for the function to succeed and
> return SQL\_SUCCESS before the cancel can take effect. A call to
> **SQLCancelHandle** has no effect if the operation completed before
> **SQLCancelHandle** was able to cancel the operation.

The last two comments are the authority for Part 2: a cancel with nothing to
cancel — including a target that already finished — is `SQL_SUCCESS`, and the
cancel must not post or clear the original operation's records.

### `num_result_cols` — SQLNumResultCols

Returns:

> SQL\_SUCCESS, SQL\_SUCCESS\_WITH\_INFO, SQL\_STILL\_EXECUTING, SQL\_ERROR, or
> SQL\_INVALID\_HANDLE.

SQLSTATE (verbatim rows):

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01000 | General warning | Driver-specific informational message. (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
| 08S01 | Communication link failure | The communication link between the driver and the data source to which the driver was connected failed before the function completed processing. |
| HY000 | General error | An error occurred for which there was no specific SQLSTATE and for which no implementation-specific SQLSTATE was defined. The error message returned by **SQLGetDiagRec** in the *\*MessageText* buffer describes the error and its cause. |
| HY001 | Memory allocation error | The driver was unable to allocate memory required to support execution or completion of the function. |
| HY008 | Operation canceled | Asynchronous processing was enabled for the *StatementHandle*. The function was called, and before it completed execution, **SQLCancel** or **SQLCancelHandle** was called on the *StatementHandle*; the function was then called again on the *StatementHandle*. The function was called, and before it completed execution, **SQLCancel** or **SQLCancelHandle** was called on the *StatementHandle* from a different thread in a multithread application. |
| HY010 | Function sequence error | (DM) An asynchronously executing function was called for the connection handle that is associated with the *StatementHandle*. This asynchronous function was still executing when the **SQLNumResultsCols** function was called. (DM) **SQLExecute**, **SQLExecDirect**, or **SQLMoreResults** was called for the *StatementHandle* and returned SQL\_PARAM\_DATA\_AVAILABLE. This function was called before data was retrieved for all streamed parameters. (DM) The function was called prior to calling **SQLPrepare** or **SQLExecDirect** for the *StatementHandle*. (DM) An asynchronously executing function (not this one) was called for the *StatementHandle* and was still executing when this function was called. (DM) **SQLExecute**, **SQLExecDirect**, **SQLBulkOperations**, or **SQLSetPos** was called for the *StatementHandle* and returned SQL\_NEED\_DATA. This function was called before data was sent for all data-at-execution parameters or columns. See [SQLPrepare Function](sqlprepare-function) for details on when a statement handle can be freed. |
| HY013 | Memory management error | The function call could not be processed because the underlying memory objects could not be accessed, possibly because of low memory conditions. |
| HY117 | Connection is suspended due to unknown transaction state. Only disconnect and read-only functions are allowed. | (DM) For more information about suspended state, see [SQLEndTran Function](sqlendtran-function). |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. The connection timeout period is set through **SQLSetConnectAttr**, SQL\_ATTR\_CONNECTION\_TIMEOUT. |
| IM001 | Driver does not support this function | (DM) The driver associated with the *StatementHandle* does not support the function. |
| IM017 | Polling is disabled in asynchronous notification mode | Whenever the notification model is used, polling is disabled. |
| IM018 | **SQLCompleteAsync** has not been called to complete the previous asynchronous operation on this handle. | If the previous function call on the handle returns SQL\_STILL\_EXECUTING and if notification mode is enabled, **SQLCompleteAsync** must be called on the handle to do post-processing and complete the operation. |

Comments (verbatim):

> **SQLNumResultCols** can return any SQLSTATE that can be returned by
> **SQLPrepare** or **SQLExecute** when called after **SQLPrepare** and before
> **SQLExecute**, depending on when the data source evaluates the SQL statement
> associated with the statement.

> **SQLNumResultCols** can be called successfully only when the statement is in
> the prepared, executed, or positioned state.

> If the statement associated with *StatementHandle* does not return columns,
> **SQLNumResultCols** sets \**ColumnCountPtr* to 0.

> The number of columns returned by **SQLNumResultCols** is the same value as
> the SQL\_DESC\_COUNT field of the IRD.

A failed `SQLExecute` leaves the statement in the prepared state, so the count
is the prepare-time IRD count; the reference's `HY010` row covers a statement
that is neither prepared nor executed.

### `execute` — SQLExecute

Returns:

> SQL\_SUCCESS, SQL\_SUCCESS\_WITH\_INFO, SQL\_NEED\_DATA, SQL\_STILL\_EXECUTING,
> SQL\_ERROR, SQL\_NO\_DATA, SQL\_INVALID\_HANDLE, or SQL\_PARAM\_DATA\_AVAILABLE.

SQLSTATE rows this slice depends on (verbatim):

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 08S01 | Communication link failure | The communication link between the driver and the data source to which the driver was connected failed before the function completed processing. |
| 24000 | Invalid cursor state | A cursor was positioned on the *StatementHandle* by **SQLFetch** or **SQLFetchScroll**. This error is returned by the Driver Manager if **SQLFetch** or **SQLFetchScroll** has not returned SQL\_NO\_DATA, and is returned by the driver if **SQLFetch** or **SQLFetchScroll** has returned SQL\_NO\_DATA. A cursor was open on the *StatementHandle*. The prepared statement associated with the *StatementHandle* contained a positioned update or delete statement, and the cursor was positioned before the start of the result set or after the end of the result set. |
| HY000 | General error | An error occurred for which there was no specific SQLSTATE and for which no implementation-specific SQLSTATE was defined. The error message returned by **SQLGetDiagRec** in the *\*MessageText* buffer describes the error and its cause. |
| HY008 | Operation canceled | Asynchronous processing was enabled for the *StatementHandle*. The function was called, and before it completed execution, **SQLCancel** or **SQLCancelHandle** was called on the *StatementHandle*. Then the function was called again on the *StatementHandle*. The function was called, and before it completed execution, **SQLCancel** or **SQLCancelHandle** was called on the *StatementHandle* from a different thread in a multithread application. |
| HY010 | Function sequence error | (DM) An asynchronously executing function was called for the connection handle that is associated with the *StatementHandle*. This asynchronous function was still executing when the **SQLExecute** function was called. (DM) **SQLExecute**, **SQLExecDirect**, or **SQLMoreResults** was called for the *StatementHandle* and returned SQL\_PARAM\_DATA\_AVAILABLE. This function was called before data was retrieved for all streamed parameters. (DM) An asynchronously executing function (not this one) was called for the *StatementHandle* and was still executing when this function was called. (DM) **SQLExecute**, **SQLExecDirect**, **SQLBulkOperations**, or **SQLSetPos** was called for the *StatementHandle* and returned SQL\_NEED\_DATA. This function was called before data was sent for all data-at-execution parameters or columns. (DM) The *StatementHandle* was not prepared. |
| HYT00 | Timeout expired | The query timeout period expired before the data source returned the result set. The timeout period is set through **SQLSetStmtAttr**, SQL\_ATTR\_QUERY\_TIMEOUT. |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. The connection timeout period is set through **SQLSetConnectAttr**, SQL\_ATTR\_CONNECTION\_TIMEOUT. |
| IM001 | Driver does not support this function | (DM) The driver associated with the *StatementHandle* does not support the function. |

Comment (verbatim):

> **SQLExecute** executes a statement prepared by **SQLPrepare**. After the
> application processes or discards the results from a call to **SQLExecute**,
> the application can call **SQLExecute** again with new parameter values.

A failed `SQLExecute` changes no statement state, so the prepare-time IRD stays
installed.

### `free_handle` — SQLFreeHandle

Returns:

> SQL\_SUCCESS, SQL\_ERROR, or SQL\_INVALID\_HANDLE.

> If **SQLFreeHandle** returns SQL\_ERROR, the handle is still valid.

SQLSTATE (verbatim rows):

| SQLSTATE | Error | Description |
| --- | --- | --- |
| HY000 | General error | An error occurred for which there was no specific SQLSTATE and for which no implementation-specific SQLSTATE was defined. The error message returned by **SQLGetDiagRec** in the *\*MessageText* buffer describes the error and its cause. |
| HY001 | Memory allocation error | The driver was unable to allocate memory that is required to support execution or completion of the function. |
| HY010 | Function sequence error | (DM) The *HandleType* argument was SQL\_HANDLE\_ENV, and at least one connection was in an allocated or connected state. **SQLDisconnect** and **SQLFreeHandle** with a *HandleType* of SQL\_HANDLE\_DBC must be called for each connection before calling **SQLFreeHandle** with a *HandleType* of SQL\_HANDLE\_ENV. (DM) The *HandleType* argument was SQL\_HANDLE\_DBC, and the function was called before calling **SQLDisconnect** for the connection. (DM) The *HandleType* argument was SQL\_HANDLE\_DBC. An asynchronously executing function was called with *Handle* and the function was still executing when this function was called. (DM) The *HandleType* argument was SQL\_HANDLE\_STMT. **SQLExecute**, **SQLExecDirect**, **SQLBulkOperations**, or **SQLSetPos** was called with the statement handle and returned SQL\_NEED\_DATA. This function was called before data was sent for all data-at-execution parameters or columns. (DM) The *HandleType* argument was SQL\_HANDLE\_STMT. An asynchronously executing function was called on the statement handle or on the associated connection handle and the function was still executing when this function was called. (DM) The *HandleType* argument was SQL\_HANDLE\_DESC. An asynchronously executing function was called on the associated connection handle; and the function was still executing when this function was called. (DM) All subsidiary handles and other resources were not released before **SQLFreeHandle** was called. (DM) **SQLExecute**, **SQLExecDirect**, or **SQLMoreResults** was called for one of the statement handles associated with the *Handle* and *HandleType* was set to SQL\_HANDLE\_STMT or SQL\_HANDLE\_DESC returned SQL\_PARAM\_DATA\_AVAILABLE. This function was called before data was retrieved for all streamed parameters. |
| HY013 | Memory management error | The *HandleType* argument was SQL\_HANDLE\_STMT or SQL\_HANDLE\_DESC, and the function call could not be processed because the underlying memory objects could not be accessed, possibly because of low memory conditions. |
| HY017 | Invalid use of an automatically allocated descriptor handle. | (DM) The *Handle* argument was set to the handle for an automatically allocated descriptor. |
| HY117 | Connection is suspended due to unknown transaction state. Only disconnect and read-only functions are allowed. | (DM) For more information about suspended state, see [SQLEndTran Function](sqlendtran-function). |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. The connection timeout period is set through **SQLSetConnectAttr**, SQL\_ATTR\_CONNECTION\_TIMEOUT. |
| IM001 | Driver does not support this function | (DM) The *HandleType* argument was SQL\_HANDLE\_DESC, and the driver was an ODBC 2\*.x\* driver. (DM) The *HandleType* argument was SQL\_HANDLE\_STMT, and the driver was not a valid ODBC driver. |

Comments (verbatim):

> A call to **SQLFreeHandle** with a *HandleType* of SQL\_HANDLE\_STMT frees all
> resources that were allocated by a call to **SQLAllocHandle** with a
> *HandleType* of SQL\_HANDLE\_STMT. When an application calls **SQLFreeHandle**
> to free a statement that has pending results, the pending results are deleted.

> Notice that **SQLDisconnect** automatically drops any statements and
> descriptors open on the connection.

Freeing a statement is `SQL_SUCCESS` even while another request runs: the
reference's `HY010` rows are about *asynchronous* execution of this handle, and
the host's notification is not a data request (ADR 0002 decision 4).

### `disconnect` — SQLDisconnect

Returns:

> SQL\_SUCCESS, SQL\_SUCCESS\_WITH\_INFO, SQL\_ERROR, SQL\_INVALID\_HANDLE, or
> SQL\_STILL\_EXECUTING.

SQLSTATE rows this slice depends on (verbatim):

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01002 | Disconnect error | An error occurred during the disconnect. However, the disconnect succeeded. (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
| 08003 | Connection not open | (DM) The connection specified in the argument *ConnectionHandle* was not open. |
| 25000 | Invalid transaction state | There was a transaction in process on the connection specified by the argument *ConnectionHandle*. The transaction remains active. |
| HY008 | Operation canceled | Asynchronous processing was enabled for the *ConnectionHandle*. The function was called, and before it finished executing [SQLCancelHandle Function](sqlcancelhandle-function) was called on the *ConnectionHandle*. Then the function was called again on the *ConnectionHandle*. The function was called, and before it finished executing **SQLCancelHandle** was called on the *ConnectionHandle* from a different thread in a multithread application. |
| HY010 | Function sequence error | (DM) An asynchronously executing function was called for a *StatementHandle* associated with the *ConnectionHandle* and was still executing when **SQLDisconnect** was called. (DM) An asynchronously executing function (not this one) was called for the *ConnectionHandle* and was still executing when this function was called. (DM) **SQLExecute**, **SQLExecDirect**, **SQLBulkOperations**, or **SQLSetPos** was called for a *StatementHandle* associated with the *ConnectionHandle* and returned SQL\_NEED\_DATA. This function was called before data was sent for all data-at-execution parameters or columns. |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request, and the connection is still active. The connection timeout period is set through **SQLSetConnectAttr**, SQL\_ATTR\_CONNECTION\_TIMEOUT. |

Comment (verbatim):

> If an application calls **SQLDisconnect** before it has freed all statements
> associated with the connection, the driver, after it successfully disconnects
> from the data source, frees those statements and all descriptors that have
> been explicitly allocated on the connection. However, if one or more of the
> statements associated with the connection are still executing asynchronously,
> **SQLDisconnect** returns SQL\_ERROR with a SQLSTATE value of HY010 (Function
> sequence error).

### Need-data gate (Part 6 H5) — the remaining gated entrypoints

The `SQLExecute`, `SQLSetStmtAttr`, `SQLFreeHandle`, `SQLNumResultCols`, and
`SQLDisconnect` digests above each carry the same clause:

> (DM) **SQLExecute**, **SQLExecDirect**, **SQLBulkOperations**, or
> **SQLSetPos** was called for the *StatementHandle* and returned
> SQL\_NEED\_DATA. This function was called before data was sent for all
> data-at-execution parameters or columns.

Verbatim from the pages below. Do not paraphrase.

`exec_direct` — SQLExecDirect, Returns:

> SQL\_SUCCESS, SQL\_SUCCESS\_WITH\_INFO, SQL\_NEED\_DATA, SQL\_STILL\_EXECUTING, SQL\_ERROR, SQL\_NO\_DATA, SQL\_INVALID\_HANDLE, or SQL\_PARAM\_DATA\_AVAILABLE.

| SQLSTATE | Error | Description |
| --- | --- | --- |
| HY010 | Function sequence error | (DM) An asynchronously executing function was called for the connection handle that is associated with the *StatementHandle*. This asynchronous function was still executing when the **SQLExecDirect** function was called. (DM) **SQLExecute**, **SQLExecDirect**, or **SQLMoreResults** was called for the *StatementHandle* and returned SQL\_PARAM\_DATA\_AVAILABLE. This function was called before data was retrieved for all streamed parameters. (DM) An asynchronously executing function (not this one) was called for the *StatementHandle* and was still executing when this function was called. (DM) **SQLExecute**, **SQLExecDirect**, **SQLBulkOperations**, or **SQLSetPos** was called for the *StatementHandle* and returned SQL\_NEED\_DATA. This function was called before data was sent for all data-at-execution parameters or columns. |

`prepare` — SQLPrepare, Returns:

> SQL\_SUCCESS, SQL\_SUCCESS\_WITH\_INFO, SQL\_STILL\_EXECUTING, SQL\_ERROR, or SQL\_INVALID\_HANDLE.

| SQLSTATE | Error | Description |
| --- | --- | --- |
| HY010 | Function sequence error | (DM) An asynchronously executing function was called for the connection handle that is associated with the *StatementHandle*. This asynchronous function was still executing when the **SQLPrepare** function was called. (DM) **SQLExecute**, **SQLExecDirect**, or **SQLMoreResults** was called for the *StatementHandle* and returned SQL\_PARAM\_DATA\_AVAILABLE. This function was called before data was retrieved for all streamed parameters. (DM) An asynchronously executing function (not this one) was called for the *StatementHandle* and was still executing when this function was called. (DM) **SQLExecute**, **SQLExecDirect**, **SQLBulkOperations**, or **SQLSetPos** was called for the *StatementHandle* and returned SQL\_NEED\_DATA. This function was called before data was sent for all data-at-execution parameters or columns. |

`fetch` — SQLFetch, Returns:

> SQL\_SUCCESS, SQL\_SUCCESS\_WITH\_INFO, SQL\_NO\_DATA, SQL\_STILL\_EXECUTING, SQL\_ERROR, or SQL\_INVALID\_HANDLE.

| SQLSTATE | Error | Description |
| --- | --- | --- |
| HY010 | Function sequence error | (DM) An asynchronously executing function was called for the connection handle that is associated with the *StatementHandle*. This asynchronous function was still executing when the **SQLFetch** function was called. (DM) **SQLExecute**, **SQLExecDirect**, or **SQLMoreResults** was called for the *StatementHandle* and returned SQL\_PARAM\_DATA\_AVAILABLE. This function was called before data was retrieved for all streamed parameters. (DM) The specified *StatementHandle* was not in an executed state. The function was called without first calling **SQLExecDirect**, **SQLExecute** or a catalog function. (DM) An asynchronously executing function (not this one) was called for the *StatementHandle* and was still executing when this function was called. (DM) **SQLExecute**, **SQLExecDirect**, **SQLBulkOperations**, or **SQLSetPos** was called for the *StatementHandle* and returned SQL\_NEED\_DATA. This function was called before data was sent for all data-at-execution parameters or columns. (DM) **SQLFetch** was called for the *StatementHandle* after **SQLExtendedFetch** was called and before **SQLFreeStmt** with the SQL\_CLOSE option was called. |

`get_data` — SQLGetData, Returns:

> SQL\_SUCCESS, SQL\_SUCCESS\_WITH\_INFO, SQL\_NO\_DATA, SQL\_STILL\_EXECUTING, SQL\_ERROR, or SQL\_INVALID\_HANDLE.

| SQLSTATE | Error | Description |
| --- | --- | --- |
| HY010 | Function sequence error | (DM) The specified *StatementHandle* was not in an executed state. The function was called without first calling **SQLExecDirect**, **SQLExecute** or a catalog function. (DM) An asynchronously executing function was called for the connection handle that is associated with the *StatementHandle*. This asynchronous function was still executing when the **SQLGetData** function was called. (DM) An asynchronously executing function (not this one) was called for the *StatementHandle* and was still executing when this function was called. (DM) **SQLExecute**, **SQLExecDirect**, **SQLBulkOperations**, or **SQLSetPos** was called for the *StatementHandle* and returned SQL\_NEED\_DATA. This function was called before data was sent for all data-at-execution parameters or columns. (DM) The *StatementHandle* was in an executed state, but no result set was associated with the *StatementHandle*. A call to **SQLExecute**, **SQLExecDirect**, or **SQLMoreResults** returned SQL\_PARAM\_DATA\_AVAILABLE, but **SQLGetData** was called, instead of **SQLParamData**. |

`bind_parameter` — SQLBindParameter, Returns:

> SQL\_SUCCESS, SQL\_SUCCESS\_WITH\_INFO, SQL\_ERROR, or SQL\_INVALID\_HANDLE.

| SQLSTATE | Error | Description |
| --- | --- | --- |
| HY010 | Function sequence error | (DM) An asynchronously executing function was called for the connection handle that is associated with the *StatementHandle*. This asynchronous function was still executing when **SQLBindParameter** was called. (DM) **SQLExecute**, **SQLExecDirect**, or **SQLMoreResults** was called for the *StatementHandle* and returned SQL\_PARAM\_DATA\_AVAILABLE. This function was called before data was retrieved for all streamed parameters. (DM) An asynchronously executing function was called for the *StatementHandle* and was still executing when this function was called. (DM) **SQLExecute**, **SQLExecDirect**, **SQLBulkOperations**, or **SQLSetPos** was called for the *StatementHandle* and returned SQL\_NEED\_DATA. This function was called before data was sent for all data-at-execution parameters or columns. |

`close_cursor` — SQLCloseCursor, Returns:

> SQL\_SUCCESS, SQL\_SUCCESS\_WITH\_INFO, SQL\_ERROR, or SQL\_INVALID\_HANDLE.

| SQLSTATE | Error | Description |
| --- | --- | --- |
| HY010 | Function sequence error | (DM) An asynchronously executing function was called for the connection handle associated with the *StatementHandle* and was still executing when this function was called. (DM) An asynchronously executing function was called for the *StatementHandle* and was still executing when this function was called. (DM) **SQLExecute**, **SQLExecDirect**, **SQLBulkOperations**, or **SQLSetPos** was called for the *StatementHandle* and returned SQL\_NEED\_DATA. This function was called before data was sent for all data-at-execution parameters or columns. |

`set_connect_attr` — SQLSetConnectAttr, Returns:

> SQL\_SUCCESS, SQL\_SUCCESS\_WITH\_INFO, SQL\_ERROR, SQL\_INVALID\_HANDLE, or SQL\_STILL\_EXECUTING.

| SQLSTATE | Error | Description |
| --- | --- | --- |
| HY010 | Function sequence error | (DM) An asynchronously executing function was called for a *StatementHandle* associated with the *ConnectionHandle* and was still executing when **SQLSetConnectAttr** was called. (DM) An asynchronously executing function (not this one) was called for the *ConnectionHandle* and was still executing when this function was called. (DM) **SQLExecute**, **SQLExecDirect**, or **SQLMoreResults** was called for one of the statement handles associated with the *ConnectionHandle* and returned SQL\_PARAM\_DATA\_AVAILABLE. This function was called before data was retrieved for all streamed parameters. (DM) **SQLExecute**, **SQLExecDirect**, **SQLBulkOperations**, or **SQLSetPos** was called for a *StatementHandle* associated with the *ConnectionHandle* and returned SQL\_NEED\_DATA. This function was called before data was sent for all data-at-execution parameters or columns. (DM) **SQLBrowseConnect** was called for the *ConnectionHandle* and returned SQL\_NEED\_DATA. This function was called before **SQLBrowseConnect** returned SQL\_SUCCESS\_WITH\_INFO or SQL\_SUCCESS. |

`SQLSetConnectAttrW` shares the same path and gate. The gate is connection-level:
any live statement on the connection in `SQL_NEED_DATA` makes both forms return
`SQL_ERROR`/`HY010` on the DBC handle before any request or state change.

`SQLFreeHandle(STMT)` is the one entrypoint whose gate also has a
handle-lifetime consequence: the reference's Returns rule says "If
**SQLFreeHandle** returns SQL\_ERROR, the handle is still valid." A gated free
therefore leaves the statement handle and its need-data state intact.

`set_env_attr` — SQLSetEnvAttr, the `SQL_PARAM_DATA_AVAILABLE` whitelist
(fetched 2026-12-24, verbatim):

> After **SQLExecute**, **SQLExecDirect**, or **SQLMoreResults** returns SQL\_PARAM\_DATA\_AVAILABLE, a function sequence error will result if an application calls a function that is not in the following list:
>
> - **SQLAllocHandle** / **SQLAllocHandleStd**
> - **SQLDataSources** / **SQLDrivers**
> - **SQLGetInfo** / **SQLGetFunctions**
> - **SQLGetConnectAttr** / **SQLGetEnvAttr** / **SQLGetDescField** / **SQLGetDescRec**
> - **SQLNumParams**
> - **SQLDescribeParam**
> - **SQLNativeSql**
> - **SQLParamData**
> - **SQLMoreResults**
> - **SQLGetDiagField** / **SQLGetDiagRec**
> - **SQLCancel**
> - **SQLCancelHandle** (with statement handle)
> - **SQLFreeStmt** (with Option = SQL\_CLOSE, SQL\_DROP or SQL\_UNBIND)
> - **SQLCloseCursor**
> - **SQLDisconnect**
> - **SQLFreeHandle** (with HandleType = SQL\_HANDLE\_STMT)
> - **SQLGetStmtAttr**

`SQLSetEnvAttr` is not in the list (`SQLGetEnvAttr` is), and the SQLSetEnvAttr
page's `HY010` row ("Function sequence error") is the SQLSTATE for a function
called out of sequence. The gate is environment-wide: any live statement under
any connection allocated on the environment triggers it, in either the
streamed-output phase or the `SQL_NEED_DATA` phase.

## Decision sources

- ADR 0002 decision 1: one data request in flight per environment. The host
  keeps a round-trip slot for data operations; the wait for that slot is a host
  choice, not a Driver Manager rule.
- ADR 0002 decision 4: out-of-band cancellation is same-pipe, single-slot
  control and never takes the data slot. Notification-only teardown is likewise
  not a data request and must not wait behind one.
- ADR 0002 decision 5: a cancel with no matching operation in flight is
  `SQL_SUCCESS` and sends no request; a finished target is the same case (the
  reference: the call "has no effect").
- ADR 0002 decision 3: the in-flight record is readable by cancel without the
  data slot.
- ADR 0003: placement — a method on the owning object plus a thin FFI adapter.
- ADR 0007: gRPC is the only transport.
- `sdk/src/odbc/handles/mod.rs` `TEARDOWN_TIMEOUT` (1 s): the fixed host
  deadline for notification-only frees. It applies only *after* the slot is
  held, so it cannot bound a teardown that is waiting for the slot.
- The reference's `SQL_ATTR_QUERY_TIMEOUT` is "the number of seconds to wait
  for a SQL statement to execute", so it bounds the whole call, not one
  internal wait.

## Part 5 — teardown release contract

Teardown notices are fire-and-forget by design: `SQLFreeHandle(STMT)` /
`SQLFreeStmt(SQL_DROP)` send `free_stmt`; `Connection::release` (called from
`SQLFreeHandle(DBC)`) sends `disconnect` when the DBC is still connected and
then `free_connect`; both use `Environment::notify` under the fixed
`TEARDOWN_TIMEOUT` (1 s), never the DBC connection timeout. A failed send
currently leaves the server cursor or the whole server connection and its
statements allocated until the session ends, and nothing records it.

The contract this slice adds:

1. `Sidecar::notify` reports the send as `NotifyOutcome::Sent`,
   `NotifyOutcome::Deferred` (slot busy; written when the slot frees), or
   `NotifyOutcome::Failed(IpcError)`. A failed send is therefore a value, not a
   silently discarded result. The free paths record it as an `08S01`
   diagnostic on the environment handle (the surviving handle, which outlives
   the freed statement or DBC) and on stderr, so an operator and a test can see
   the leak.
2. A failed teardown send never changes the local outcome: the statement or
   DBC is still freed, `SQLFreeHandle` still returns `SQL_SUCCESS`, and a
   second connection on the same environment keeps working. A release failure
   is per-connection, not fatal to the environment.
3. `SQLDisconnect` sends exactly one `disconnect` frame and then frees the
   connection's statements and descriptors locally; the sidecar's obligation is
   to end that connection's session state (statements, cursors, prepared text,
   attributes) on `disconnect`. `SQLFreeHandle(DBC)` then sends `free_connect`,
   which is idempotent and must succeed for a connection that is already
   disconnected. `docs/developer/sidecar-guide.md` §6 records this obligation beside the
   `disconnect`/`free_connect` rows.
4. A failed `SQLDisconnect` notice is observable through the ODBC result (Part
   6 H1, `01002`/`SQL_SUCCESS_WITH_INFO`); a failed `free_stmt`/`free_connect`
   send has no ODBC result surface (the handle is freed), so it is observable
   as the environment's `08S01` diagnostic and, for an immediate send, through
   `NotifyOutcome::Failed`; a deferred send reports the same diagnostic when
   the slot frees (item 5).
5. A deferred notice whose write fails when the slot frees records the same
   `08S01` diagnostic on the environment handle as
   `Environment::record_teardown_failure` (frame name and error, message
   `The {frame} teardown notice failed: {error}`, native error 0) and keeps the
   stderr log, so `SQLGetDiagRec(SQL_HANDLE_ENV, ...)` observes the leak even
   though the free call already returned `NotifyOutcome::Deferred`. A
   successful deferred write records nothing. The deferred notice still goes
   out ahead of the next frame, and `Sidecar::notify` still returns
   `NotifyOutcome::Deferred` without blocking.

## Part 6 H1 — SQLDisconnect result

`SQLDisconnect` tears the connection down locally first: on any failure it
sets `connected = false`, calls `env.connection_disconnected()`, clears the
refresh context, and frees the connection's statements and descriptors. The
reference's `01002` row is exactly this case: "An error occurred during the
disconnect. However, the disconnect succeeded. (Function returns
SQL\_SUCCESS\_WITH\_INFO.)". Therefore:

- The transport-error arm (`Err` non-timeout) and the unexpected-response arm
  return `SQL_SUCCESS_WITH_INFO` with `01002` after the local teardown; they do
  not return `08S01` or `HY000`, because the local disconnect succeeded.
- The sidecar-error arm (an `OperationResponse` with `success = false`) also
  tears down locally and returns `SQL_SUCCESS_WITH_INFO`/`01002`; the sidecar's
  SQLSTATE is superseded by the reference's disconnect-succeeded warning.
- The timeout arm stays `SQL_ERROR`/`HYT01` and leaves the connection active
  (the reference's `HYT01` row: "the connection is still active"). The host
  keeps the DBC connected and its children for a retry.
- A later `SQLDisconnect` on the now-closed connection is `SQL_ERROR`/`08003`
  (the reference's `(DM)` "not open" row); the direct-FFI host returns it.

## Defect summary

1. **Deadline scope.** `Sidecar::request_as` takes
   `self.session.request_slot()` (a blocking `Mutex<()>`, `Session::request_slot`)
   *before* `Session::wait`/`wait_for`; `wait_for` arms `recv_timeout` with a
   `Duration`; the multi-stage `request_with_refresh` re-arms the full
   attribute per stage; and `Channel::begin_reopen` is a second unbounded
   condvar wait.
2. **Cancel reach.** `Session::plan_cancel` reads only `in_flight` and the
   record is published only after the slot is held (in `Sidecar::request_as`),
   so a queued request is uncancellable and then runs; the statement branch of
   `SQLCancelHandle` (`sdk/src/odbc/ffi/cancel.rs`) never clears
   `data_at_execution`, although need-data is entered with no request in
   flight (`sdk/src/odbc/ffi/statement.rs`); both branches clear diagnostics
   from the cancelling thread; and the server answers `success=false`/`HY008`
   when the target already finished (`crates/flex-odbc-server/src/service.rs`),
   which `cancel_outcome` maps to `Rejected` → `SQL_ERROR`.
3. **Server slot lifetime.** The host's ODBC deadline never reaches the server
   (`sdk/src/ipc/grpc.rs` adds only authorization metadata), and the server
   `dispatch` drops the slot guard as soon as the cancel signal or the host's
   dropped RPC fires (`crates/flex-odbc-server/src/service.rs`), while
   `SessionSlot::run_call` holds `lock(&self.handler)` for the whole call
   (`crates/flex-odbc-server/src/session.rs`). The next request passes
   `begin_call` and stalls on the handler mutex until the backend returns.
4. **IRD before result set.** `install_result` materializes the IRD first and
   only then calls `ResultSet::with_cursor`
   (`sdk/src/odbc/ffi/statement.rs`), so a malformed static page leaves the
   rejected result's columns in the IRD with no cursor.
   `install_catalog_result` already does the reverse
   (`sdk/src/odbc/handles/statement.rs`).
5. **Teardown retention.** `release_cursor`'s error arm never takes
   `stmt.result` (`sdk/src/odbc/ffi/statement/mod.rs`;
   `sdk/src/odbc/response.rs`), retaining up to 64 MiB until free, disconnect,
   or re-execute. (Superseded by phase-11 divergence 7 / #806: a failed
   `free_cursor` now keeps the buffered cursor for every error class; see
   Required behavior item 8.)

## Required behavior

1. One `Instant` is computed once at operation entry and covers the slot-acquire
   wait, the reopen wait, and the response wait. An expired queue wait reports
   the operation's timeout SQLSTATE (`HYT00` under `SQL_ATTR_QUERY_TIMEOUT`).
2. A multi-stage operation (first request + `refresh_auth` + retry) consumes one
   deadline, not one per stage.
3. Notification-only teardown (`free_stmt`, `Disconnect`/`FreeConnect`) never
   blocks behind an in-flight query: it uses a non-blocking slot acquisition and
   defers the notice when the slot is busy; the deferred notice is written when
   the slot frees.
4. `begin_reopen` is bounded by the same deadline and never waits forever.
5. A cancel reaches a statement queued for the slot: the queued call returns
   `HY008` without sending its frame. A statement cancel ends a
   `SQL_NEED_DATA` sequence. Neither branch clears the original operation's
   diagnostics. A cancel whose target already finished is `SQL_SUCCESS` with no
   request.
6. The host's deadline reaches the server as the gRPC request timeout, and the
   server keeps the data slot busy until the handler really returns, so a
   request sent while the abandoned handler runs is `HY010`.
7. On the execute path the result set is installed before (or with) the IRD, so
   a rejected static page installs neither; the statement keeps its prepare-time
   IRD and `SQLNumResultCols` reports the prepare-time count (or `HY010`).
8. A failed `free_cursor` keeps the buffered cursor for every error class
   (fatal and non-fatal), so a retry can release it and read the buffered rows.
   `IpcError::transport_applied_fate` is true for the non-fatal classes
   (`Timeout`, `Aborted`, `Cancelled`, `Server`, `OversizeRequest`,
   `Reestablish`) and false for the fatal classes (`Closed`, `Protocol`,
   `Unauthenticated`, `Decode`); a fatal error shuts the sidecar down and posts
   `08S01`, while a non-fatal error leaves the session usable (`Timeout` ->
   `HYT00`, `Cancelled` -> `HY008`, `Server`/`OversizeRequest` -> `HY000`,
   `Aborted`/`Reestablish` -> `08S01` without shutdown). Supersedes the
   earlier rule (phase-11 divergence 7 / #806): the earlier rule retained the
   page only when `transport_applied_fate` was true.
9. A notification-only teardown send reports `NotifyOutcome::Failed(error)` on
   failure and records `08S01` on the environment handle; a deferred notice
   whose write fails when the slot frees records the same `08S01` diagnostic
   on the environment handle (frame name and error) and keeps the stderr log,
   while a successful deferred write records nothing; the local handle is
   still freed, and another connection on the same environment is unaffected.
10. `SQLDisconnect` posts `01002`/`SQL_SUCCESS_WITH_INFO` after its local
    teardown in the transport and sidecar-error arms; the timeout arm stays
    `HYT01`/`SQL_ERROR` with the connection active.
11. While a statement is in `SQL_NEED_DATA`, `SQLExecDirect`, `SQLExecute`,
    `SQLPrepare`, `SQLFetch`, `SQLGetData`, `SQLBindParameter`,
    `SQLSetStmtAttr`, and `SQLCloseCursor` return `SQL_ERROR`/`HY010` after the
    handle and connection gates and before any request or state change.
    `SQLFreeHandle(SQL_HANDLE_STMT)` returns `SQL_ERROR`/`HY010` and leaves the
    handle valid. While a statement on the connection is in `SQL_NEED_DATA`,
    `SQLSetConnectAttr` and `SQLSetConnectAttrW` return `SQL_ERROR`/`HY010` on
    the DBC handle after the handle and connection gates and before any request
    or state change.
12. `SQLSetEnvAttr` returns `SQL_ERROR`/`HY010` on the ENV handle while ANY
    live statement under ANY connection of the environment is in
    `SQL_NEED_DATA` or has a streamed output parameter available (the
    `SQL_PARAM_DATA_AVAILABLE` phase). The gate runs after handle validation
    and diagnostic clear, and before attribute/value validation and before any
    request or state change, for every attribute id (`SQL_ATTR_ODBC_VERSION`,
    `SQL_ATTR_OUTPUT_NTS`, `SQL_ATTR_CP_MATCH`, and unknown ids). After the
    phase ends the existing setter behavior returns. `SQLGetEnvAttr` stays
    allowed during both phases.

## Scenarios

One line per test; every test is a host test, not a `ScenarioDefinition`. Each
line names how the potentially blocking wait is bounded.

Unit — `cargo test -p flex-odbc --lib`:

- `set_stmt_attr`/`acquire_until`: `acquire_until_expires_while_another_request_holds_the_slot` — with `request_slot()` held, `acquire_until(now + 50 ms)` returns `IpcError::Timeout`; the call is the bounded wait.
- `set_stmt_attr`/`try_acquire`: `try_acquire_returns_none_while_another_request_holds_the_slot` — a free slot yields `Some`, a held slot `None`; no wait.
- `set_stmt_attr`/`wait_until`: `wait_until_expires_at_the_absolute_instant` — an unanswered channel with `Some(now + 50 ms)` returns `IpcError::Timeout`; the call is the bounded wait.
- `cancel_handle`/`enqueue`: `a_queued_request_is_tripped_by_its_target_cancel` — a queued marker is tripped by its own target; no wait.
- `cancel_handle`/`cancel_queued`: `a_queued_request_for_another_target_is_not_tripped` — another statement's cancel leaves the marker waiting; no wait.
- `set_stmt_attr`/`request_with_refresh_until`: `one_absolute_deadline_covers_the_first_request_and_the_refresh_stage` — a 400 ms entry deadline with 300 ms spent on the first reply and the refresh reply withheld returns under 550 ms; the responder thread uses `recv_timeout(2 s)` and `thread::scope` joins it.
- `free_handle`/`notify`: `a_teardown_notice_is_deferred_while_the_slot_is_busy_and_delivered_after_release` — `Deferred` under 1 s with nothing written; the deferred `free_stmt` precedes the next frame, received with `recv_timeout(2 s)` inside `thread::scope`.
- `free_handle`/`notify`: `a_failed_deferred_teardown_notice_records_08s01_on_the_environment` — a `free_stmt` notice deferred while the slot is held and flushed after the writer closes records one `08S01` record on the environment (the sink `SQLGetDiagRec(SQL_HANDLE_ENV, ...)` reads) naming `free_stmt` and the error; a deferred notice flushed with the writer alive records nothing; the deferred frame still precedes the next frame; bounded by `recv_timeout(2 s)` inside `thread::scope`.
- `set_stmt_attr`/`begin_reopen_until`: `begin_reopen_until_expires_while_another_caller_reopens` — an `IdleClosed` channel whose reopen is claimed returns `IpcError::Timeout` for `Some(now + 50 ms)`; the call is the bounded wait.
- `cancel_handle`: `cancel_handle_stmt_ends_a_need_data_sequence` — a statement in need-data returns `SQL_SUCCESS` and leaves need-data; no wait.
- `cancel_handle`: `cancel_leaves_the_original_operation_diagnostics_in_place` — statement and DBC branches preserve the original `HY008` record; no wait.
- `execute`/`install_result`: `install_result_leaves_no_ird_records_for_a_rejected_static_page` — a two-column reply with a malformed static page installs no IRD records and no cursor; no wait.
- `close_cursor`/`free_handle`/`release_cursor`: `a_release_failure_keeps_the_page_for_every_error_class` — in the inline `#[cfg(test)] mod tests` block of `sdk/src/odbc/ffi/statement/mod.rs`; `transport_applied_fate` is true for `Timeout`/`Aborted`/`Cancelled`/`Server`/`OversizeRequest`/`Reestablish` and false for `Closed`/`Protocol`/`Unauthenticated`/`Decode`; a failed `free_cursor` keeps the buffered page for every error class (fatal and non-fatal), so a retry can release it and read buffered rows; fatal errors shut the sidecar down and post `08S01`, non-fatal errors leave the session usable (`Timeout` -> `HYT00`, `Cancelled` -> `HY008`, `Server`/`OversizeRequest` -> `HY000`, `Aborted`/`Reestablish` -> `08S01` without shutdown); no wait.
- `execute`/`with_deadline`: `an_absolute_deadline_becomes_the_grpc_request_timeout` — a bounded call carries `grpc-timeout`, an unbounded call carries none; no wait.
- `free_handle`/`notify`: `a_failed_teardown_send_reports_failed` — with the writer receiver dropped, `notify` returns `NotifyOutcome::Failed(_)` under 1 s; no wait.
- `exec_direct`/`execute`/`prepare`/`fetch`/`get_data`/`bind_parameter`/`set_stmt_attr`/`close_cursor`/`free_handle`: `need_data_blocks_the_statement_entrypoints` — a statement in `SQL_NEED_DATA` (with a prepared query and an installed result set so each call would otherwise succeed) returns `SQL_ERROR`/`HY010` from all nine entrypoints; `SQLFreeHandle(STMT)` leaves the handle valid; no wait.

Server unit — `cargo test -p flex-odbc-server`:

- `cancel_handle`: `cancel_for_a_completed_request_reports_success` — a cancel for a finished request is accepted with `success = true` and no SQLSTATE; the client call is bounded by `WAIT` (2 s).
- `execute`: `second_data_request_while_one_is_in_flight_is_hy010` (existing) — unchanged, pins the busy rule.
- `cancel_handle`: `cancel_wins_and_the_original_call_reports_hy008` (revised) — after the cancel, while the gated handler still runs, a second data request is `HY010`; the call is bounded by `WAIT`.
- `execute`: `client_cancellation_keeps_the_data_slot_until_the_handler_returns` (revised) — a client deadline drops the call but the slot stays busy; the second request is `HY010`, bounded by `WAIT`; the gate is released before any assertion.

SDK conformance — `test-harness/tests/ipc_deadline.rs` (mock `hang-exec-direct`, 2 s hold):

- `set_stmt_attr`: `a_query_queued_behind_a_long_query_times_out_with_hyt00` — connection B times out under 1.8 s and the report shows one `exec_direct`; A is joined with `join_bounded` (10 s) after the report is polled to 5 s.
- `free_handle`: `free_handle_stmt_returns_promptly_during_a_long_query` — the free returns under 1 s; the query worker is joined with `join_bounded` (10 s).
- `execute`: `a_second_request_gets_hy010_until_the_timed_out_handler_returns` — after A's `HYT00`, B is `HY010` under 0.6 s; B is joined with `join_bounded` (10 s).
- `cancel_handle`: `cancel_reaches_a_queued_statement_without_sending_it` — B's queued call returns `HY008` and the report shows one `exec_direct`; both workers are joined with `join_bounded` (10 s).

SDK conformance — `test-harness/tests/statement_execute.rs` (mock `execute-malformed-static-page`):

- `num_result_cols`: `a_rejected_static_page_leaves_the_prepared_ird_in_place` — a prepared two-column query (`select customer_id, name from customers ...`), then `SQLExecute` is `HY000` for the malformed page whose reply names a third column; `SQLNumResultCols` reports the prepare-time 2 (or `HY010`); no wait.

SDK conformance — `test-harness/tests/statement_free.rs` (mock `free-stmt-fail`):

- `free_handle`: `a_failed_statement_release_frees_locally_and_leaves_another_connection_usable` — a statement with a loaded page is freed with the mock returning a `free_stmt` failure; `SQLFreeHandle(STMT)` is `SQL_SUCCESS`, the token is invalid afterwards, the environment reports `08S01`, the report shows the `free_stmt` send, and a second connection's `SQLExecDirect` succeeds; bounded by `wait_for_report` (5 s).

SDK conformance — `test-harness/tests/connection_release.rs` (mock `free-connect-fail`):

- `free_handle`/`disconnect`: `a_failed_connection_release_leaves_another_connection_usable` — a connected DBC is freed with the mock returning a `free_connect` failure; `SQLFreeHandle(DBC)` is `SQL_SUCCESS`, the environment reports `08S01`, the report shows `disconnect` before `free_connect`, and a second connection's `SQLExecDirect` succeeds; bounded by `wait_for_report` (5 s).

SDK conformance — `test-harness/tests/transport_failures.rs` (mock `die-after-connect`, `disconnect-wrong-body`, `disconnect-fail`):

- `disconnect`: `a_transport_disconnect_failure_reports_01002_after_local_teardown` — after the sidecar exits, `SQLDisconnect` is `SQL_SUCCESS_WITH_INFO` with `01002`; the DBC is disconnected; no wait.
- `disconnect`: `an_unexpected_disconnect_reply_reports_01002_after_local_teardown` — the wrong-body reply is `SQL_SUCCESS_WITH_INFO`/`01002`, not `HY000`; no wait.
- `disconnect`: `a_sidecar_disconnect_failure_reports_01002_after_local_teardown` — a `success = false` reply is `SQL_SUCCESS_WITH_INFO`/`01002` and the local teardown happens; no wait.

SDK conformance — `test-harness/tests/need_data_gate.rs` (mock `ok`):

- `need_data`: `need_data_blocks_the_statement_entrypoints_through_the_dll` — `SQLPrepare` + a `SQL_DATA_AT_EXEC` binding, `SQLExecute` returns `SQL_NEED_DATA`, each gated statement entrypoint returns `SQL_ERROR`/`HY010`, `SQLSetConnectAttr` and `SQLSetConnectAttrW` return `SQL_ERROR`/`HY010` on the DBC handle with no new `request set_attribute` report line, `SQLFreeHandle(STMT)` is `SQL_ERROR`/`HY010`, then `SQLParamData`/`SQLPutData` finish the sequence and the handles free; no wait.
- `set_env_attr`: `set_env_attr_is_hy010_during_need_data_phase` — with a statement in `SQL_NEED_DATA` on a connection of the environment, `SQLSetEnvAttr` for `SQL_ATTR_ODBC_VERSION`, `SQL_ATTR_OUTPUT_NTS` (`SQL_TRUE`), `SQL_ATTR_CP_MATCH`, and an unknown id is `SQL_ERROR`/`HY010` on the ENV handle with no new `request set_env_attr` report line and no state change; a second connection on the same environment also triggers the gate; `SQLGetEnvAttr` stays `SQL_SUCCESS`; after `SQLParamData`/`SQLPutData` finish the sequence, `SQL_ATTR_OUTPUT_NTS` `SQL_TRUE` is `SQL_SUCCESS`, `SQL_ATTR_CP_MATCH` is `HYC00`, and an unknown id is `HY092`; no wait.

SDK conformance — `test-harness/tests/statement_streamed_output.rs` (mock `ok`):

- `set_env_attr`: `set_env_attr_is_hy010_during_streamed_output_phase` — while a live statement under a connection of the environment has a streamed output parameter available (`SQL_PARAM_DATA_AVAILABLE`), `SQLSetEnvAttr` for `SQL_ATTR_ODBC_VERSION`, `SQL_ATTR_OUTPUT_NTS` (`SQL_TRUE`), `SQL_ATTR_CP_MATCH`, and an unknown id is `SQL_ERROR`/`HY010` on the ENV handle with no new `request set_env_attr` report line and no state change; a statement on another connection of the same environment also triggers the gate; `SQLGetEnvAttr` stays `SQL_SUCCESS`; after the streamed output is consumed, `SQL_ATTR_OUTPUT_NTS` `SQL_TRUE` is `SQL_SUCCESS`, `SQL_ATTR_CP_MATCH` is `HYC00`, and an unknown id is `HY092`; no wait.

ABI — `sdk/abi-tests/tests/timeouts.rs` (real DLL):

- `free_handle`: `free_handle_stmt_is_prompt_during_a_long_query_through_the_dll` — the free returns under 1 s; the exec worker is joined with `join_bounded` (10 s) after a 300 ms settle.

## Expected outcomes

| Call | Return | SQLSTATE | Handle | Match |
| --- | --- | --- | --- | --- |
| `acquire_until` with the slot held | `IpcError::Timeout` under 5 s | n/a | n/a | n/a |
| `try_acquire` with the slot held | `None` | n/a | n/a | n/a |
| `wait_until` unanswered | `IpcError::Timeout` under 5 s | n/a | n/a | n/a |
| `enqueue` then `cancel_queued` (same target) | `true`, marker tripped | n/a | n/a | n/a |
| `cancel_queued` (other target) | `false`, marker untouched | n/a | n/a | n/a |
| `request_with_refresh_until`, 400 ms deadline | returns under 550 ms | `08S01` or `IpcError::Timeout` (mapping unchanged) | n/a | n/a |
| `notify` with the slot held | `NotifyOutcome::Deferred` under 1 s | n/a | n/a | n/a |
| `begin_reopen_until`, concurrent reopen | `IpcError::Timeout` under 5 s | n/a | n/a | n/a |
| `cancel_handle` on a need-data statement | `SQL_SUCCESS`, need-data cleared | none | STMT | n/a |
| `cancel_handle` with nothing in flight | `SQL_SUCCESS`, record preserved | none | STMT/DBC | n/a |
| `install_result` with a malformed static page | `SQL_ERROR`, IRD unchanged, no cursor | `HY000` | STMT | n/a |
| failed `free_cursor` (every error class) | `SQL_ERROR`; page retained; fatal shuts the sidecar down, non-fatal leaves the session usable | fatal `08S01`; non-fatal `HYT00`/`HY008`/`HY000`/`08S01` | STMT | n/a |
| `with_deadline` | `grpc-timeout` present/absent | n/a | n/a | n/a |
| B `exec_direct` queued behind A, query timeout 1 s | `SQL_ERROR` under 1.8 s | `HYT00` | STMT | n/a |
| `free_handle(SQL_HANDLE_STMT)` during A's query | `SQL_SUCCESS` under 1 s | none asserted | STMT | n/a |
| B `exec_direct` after A's `HYT00` | `SQL_ERROR` under 0.6 s | `HY010` | STMT | n/a |
| `SQLCancel` on B's queued statement | `SQL_SUCCESS`; B returns `SQL_ERROR` | `HY008` on B | STMT | n/a |
| prepared `execute` with a malformed static page | `SQL_ERROR`; count = prepare-time (or `HY010`) | `HY000` | STMT | n/a |
| `free_handle(SQL_HANDLE_STMT)` through the DLL during A's query | `SQL_SUCCESS` under 1 s | none asserted | STMT | n/a |
| server cancel for a finished request | accepted, `success = true` | empty | n/a | n/a |
| server second data request while gated | `HY010` (Operation) | `HY010` | n/a | n/a |
| `notify` with the writer closed | `NotifyOutcome::Failed(_)` under 1 s | n/a | n/a | n/a |
| deferred `free_stmt` notice, failed flush | `NotifyOutcome::Deferred`; env `08S01` naming `free_stmt` and the error | `08S01` on ENV | ENV | n/a |
| deferred `free_stmt` notice, successful flush | `NotifyOutcome::Deferred`; env diagnostics empty | none | ENV | n/a |
| each gated entrypoint in need-data | `SQL_ERROR` | `HY010` | STMT | n/a |
| `SQLSetConnectAttr` in need-data | `SQL_ERROR`, no request | `HY010` | DBC | n/a |
| `SQLSetConnectAttrW` in need-data | `SQL_ERROR`, no request | `HY010` | DBC | n/a |
| `SQLSetEnvAttr` in need-data (any connection of the env) | `SQL_ERROR`, no request, no state change | `HY010` | ENV | n/a |
| `SQLSetEnvAttr` in streamed-output phase (any connection of the env) | `SQL_ERROR`, no request, no state change | `HY010` | ENV | n/a |
| `SQLGetEnvAttr` in either phase | `SQL_SUCCESS` | none | ENV | n/a |
| `SQLSetEnvAttr` after the phase ends | existing behavior: OUTPUT_NTS true `SQL_SUCCESS`; CP_MATCH `HYC00`; unknown `HY092` | — / `HYC00` / `HY092` | ENV | n/a |
| `SQLFreeHandle(STMT)` in need-data | `SQL_ERROR`, handle valid | `HY010` | STMT | n/a |
| `SQLFreeHandle(STMT)` with `free-stmt-fail` | `SQL_SUCCESS`; token invalid; env `08S01`; report has `free_stmt` | `08S01` on ENV | STMT | n/a |
| second connection after the failed statement release | `SQL_SUCCESS` | none | STMT | n/a |
| `SQLFreeHandle(DBC)` with `free-connect-fail` | `SQL_SUCCESS`; env `08S01`; report `disconnect` then `free_connect` | `08S01` on ENV | DBC | n/a |
| second connection after the failed connection release | `SQL_SUCCESS` | none | STMT | n/a |
| `SQLDisconnect` after the sidecar exits | `SQL_SUCCESS_WITH_INFO` | `01002` | DBC | n/a |
| `SQLDisconnect` on a wrong-body reply | `SQL_SUCCESS_WITH_INFO` | `01002` | DBC | n/a |
| `SQLDisconnect` on a `success = false` reply | `SQL_SUCCESS_WITH_INFO` | `01002` | DBC | n/a |
| second `SQLDisconnect` on a closed connection | `SQL_ERROR` | `08003` | DBC | n/a |

## Replay plan

- `DriverApi` methods needed: none. No `ScenarioDefinition` is added, so no
  P/Invoke wrapper or `ScenarioContext` change is needed.
- Replay test location and scenario filter: unit tests in `sdk/src/session.rs`,
  `sdk/src/sidecar.rs`, `sdk/src/odbc/handles/channel.rs`,
  `sdk/src/odbc/ffi/allocation.rs`, `sdk/src/odbc/ffi/cancel.rs`,
  `sdk/src/odbc/ffi/statement/mod.rs` (the inline `#[cfg(test)] mod tests`
  block next to `release_cursor`; the Part 5 page-retention test is
  `a_release_failure_keeps_the_page_for_every_error_class`), and
  `sdk/src/ipc/grpc.rs`; server unit tests
  in `crates/flex-odbc-server/src/tests.rs`; SDK conformance in
  `test-harness/tests/ipc_deadline.rs`, `statement_execute.rs`,
  `statement_free.rs`, `connection_release.rs`, `transport_failures.rs`,
  `need_data_gate.rs`, and `statement_streamed_output.rs`; ABI in
  `sdk/abi-tests/tests/timeouts.rs`. No scenario
  filter. The deferred-notice test in `sdk/src/sidecar.rs` installs the test
  sidecar into an `Environment` through the registry and asserts
  `env.diags().records()`, the sink `SQLGetDiagRec(SQL_HANDLE_ENV, ...)` reads.
  `REQUIRED_SCENARIOS`, the golden `replayable_scenarios_are_the_expected_set`,
  and the `PENDING_REPLAY` table are unchanged. The SQL Server baseline tool is
  not run.
- `PENDING_REPLAY` entries this spec adds or removes: none.
- **Environment-wide `SQLSetEnvAttr` gate
  (`DEF-2026-12-23-sqlsetenvattr-streamed-phase-gate`).** No replay scenario;
  host-local tests `set_env_attr_is_hy010_during_need_data_phase` in
  `test-harness/tests/need_data_gate.rs` and
  `set_env_attr_is_hy010_during_streamed_output_phase` in
  `test-harness/tests/statement_streamed_output.rs` (plus the after-phase
  assertions in `test-harness/tests/environment_attributes.rs`, named in
  `docs/test-specs/phase-5/sql-get-env-attr.md`). Outcome: red until the host
  adds the environment-wide scan and gate; green after implementation.
  `replay: n/a`, `portability: n/a` (host-local mock-sidecar tests).
- Assertions: `IpcError::Timeout` variants, `NotifyOutcome::Deferred`, frame
  order on the writer channel, elapsed-time bounds, `SQLGetDiagRec` SQLSTATEs,
  `SQLNumResultCols`, mock report line counts, and the `grpc-timeout` metadata.
  `step_matches` is not used.
- Outcome for every scenario: no scenario is a baseline case. Every scenario is
  a host test whose replay class is `replay: n/a`, `portability: n/a`.
  - RED before implementation, by seam: the four `set_stmt_attr`/`cancel_handle`
    session unit tests, the two sidecar unit tests, the channel unit test, the
    `with_deadline` metadata test, and the `a_failed_teardown_send_reports_failed`
    test call `unimplemented!()` seams.
  - RED before implementation, by behavior: the two `cancel_handle` unit tests
    (need-data is not cleared; diagnostics are cleared), the `install_result`
    unit test (IRD holds the rejected columns), the
    `need_data_blocks_the_statement_entrypoints` matrix (no gate; the calls
    reach the request/state path), the
    `free_handle_stmt_is_hy010_during_need_data_and_keeps_the_handle` unit
    test (the free succeeds), the four SDK
    conformance tests (unbounded slot wait, blocking free, no `HY010`,
    uncancellable queued request), the need-data gate conformance test (the
    statement gates return `SQL_SUCCESS` and the DBC-level
    `SQLSetConnectAttr`/`SQLSetConnectAttrW` calls return `SQL_SUCCESS` and
    forward the attribute), the two environment-wide `SQLSetEnvAttr` gate
    conformance tests (`set_env_attr_is_hy010_during_need_data_phase` and
    `set_env_attr_is_hy010_during_streamed_output_phase`: `SQLSetEnvAttr`
    succeeds or returns the pre-gate SQLSTATE instead of `HY010`), the ABI free test, the two revised server
    tests, the completed-cancel server test, the Part 4 SDK conformance test,
    the failed-statement/connection-release conformance tests (the send failure
    is not observable and the second connection is not asserted), the
    deferred-teardown-notice test
    (`a_failed_deferred_teardown_notice_records_08s01_on_the_environment`: the
    deferred write failure is only logged to stderr, so the environment's
    diagnostic sink stays empty), and the three `SQLDisconnect` conformance
    tests (`08S01`/`HY000` instead of `01002`/SWI).
  - Fault injection: the release conformance tests use the fixture's
    `free-stmt-fail` and the new `free-connect-fail`; the disconnect tests use
    `die-after-connect`, `disconnect-wrong-body`, and the new `disconnect-fail`.
    With the modes in the fixture, the red reason is the missing host
    observation (no `08S01` on the environment; `08S01`/`HY000` instead of
    `01002`), not an unrecognized mode.
  - GREEN before implementation, regression pins (no behavior change in this
    slice): `second_data_request_while_one_is_in_flight_is_hy010`,
    `a_teardown_notice_is_deferred_while_the_slot_is_busy_and_delivered_after_release`
    (notice order and non-blocking `Deferred` return),
    `a_failed_teardown_send_reports_failed` (immediate failure value), and the
    new test's successful-deferred-write case (a successful deferred write
    already records nothing). The Part 5 page-retention test
    `a_release_failure_keeps_the_page_for_every_error_class` is also a
    regression pin for the post-#806 behavior (phase-11 divergence 7): it
    covers the `transport_applied_fate` predicate truth table and the
    retained-page behavior for the fatal and non-fatal error classes (both
    retain; fatal shuts the sidecar down, non-fatal leaves the session usable).
- Cross-implementation: the SDK conformance tests drive the mock, which is built
  on `flex-odbc-server`, so Part 3's server-side slot rule is exercised through
  the real server crate. The cross-implementation binary has no fault-injection
  surface for a hung handler, so no new cross-implementation scenario is added.

## Test seams the coder must wire

The tests name the smallest surface that pins each behavior. The coder owns the
final shape; if a name changes, the test changes with it. Every seam is an
`unimplemented!()` body in an implementation file.

- `Session::acquire_until(&self, deadline: Instant) -> Result<MutexGuard<'_, ()>, IpcError>`
  — bounded slot acquisition; expiry is `IpcError::Timeout`. An operation with
  no deadline (`SQL_ATTR_QUERY_TIMEOUT` 0) keeps using the existing unbounded
  `request_slot()`, so this seam only has the bounded form.
- `Session::try_acquire(&self) -> Option<MutexGuard<'_, ()>>` — non-blocking
  acquisition for notification-only teardown.
- `Session::wait_until(&self, receiver, deadline: Option<Instant>) -> Result<Response, IpcError>`
  — absolute-instant response wait.
- `Session::enqueue(&self, target: CancelTarget) -> QueuedRequest` and
  `Session::cancel_queued(&self, target: CancelTarget) -> bool`, with
  `QueuedRequest::is_cancelled()` — a queued request's cancellation marker.
- `Sidecar::request_with_refresh_until(&self, next_request_id, connection_id, body, deadline: Option<Instant>, refresh)`
  — one absolute deadline across the first request, `refresh_auth`, and the
  retry. `Environment::request_with_refresh` computes the instant once and
  passes it here.
- `Sidecar::notify(&self, request_id, body, deadline: Option<Instant>) -> NotifyOutcome`
  with `NotifyOutcome::{Sent, Deferred}` — non-blocking slot use; the deferred
  frame is written when the slot next frees.
- `Channel::begin_reopen_until(&self, deadline: Option<Instant>) -> Result<Reopen, IpcError>`
  — bounded reopen/stop-claim wait; expiry is `IpcError::Timeout`.
- No `retains_result_after_release_failure` predicate: phase-11 divergence 7 /
  #806 removed it. `release_cursor` in `sdk/src/odbc/ffi/statement/mod.rs`
  keeps the buffered cursor on every `free_cursor` error (fatal and non-fatal),
  so a retry can release it and read buffered rows. `IpcError::transport_applied_fate`
  in `sdk/src/error.rs` is the fatal/non-fatal predicate: true for `Timeout`,
  `Aborted`, `Cancelled`, `Server`, `OversizeRequest`, and `Reestablish`; false
  for `Closed`, `Protocol`, `Unauthenticated`, and `Decode`. The unit test
  `a_release_failure_keeps_the_page_for_every_error_class` lives in the inline
  `#[cfg(test)] mod tests` block of `sdk/src/odbc/ffi/statement/mod.rs` next to
  `release_cursor` and covers the predicate truth table and the retained-page
  behavior for both classes (fatal shuts the sidecar down and posts `08S01`;
  non-fatal leaves the session usable).
- `with_deadline(request: tonic::Request<Request>, deadline: Option<Instant>) -> tonic::Request<Request>`
  in `sdk/src/ipc/grpc.rs` — carries the ODBC deadline as `grpc-timeout`.
- `NotifyOutcome::Failed(IpcError)` in `sdk/src/sidecar.rs` — a failed
  notification-only send is a value the free paths record; `notify` already
  returns `NotifyOutcome`, so this extends the existing seam.
- Deferred teardown failure reporting — the deferred queue entry carries the
  frame name and a failure reporter for the environment that queued the notice
  (supplied by `Environment::notify`). When `flush_deferred`'s write fails, it
  invokes the reporter with the `IpcError`; the reporter records the same
  `08S01` diagnostic as `Environment::record_teardown_failure` (message
  `The {frame} teardown notice failed: {error}`, native error 0) on the
  environment's `DiagSink` and keeps the stderr log. A successful deferred
  write invokes nothing. `Sidecar::notify` still returns
  `NotifyOutcome::Deferred` without blocking, and the deferred frame still
  precedes the next frame. This extends the existing `Sidecar::notify` seam.
  The test installs a `test_sidecar` into an `Environment` via
  `install_sidecar`, holds `session.request_slot()`, calls
  `Environment::notify` with a `free_stmt` body, drops the writer receiver,
  releases the slot, and triggers the flush with a following request; it
  asserts `env.diags().records()` holds one `08S01` record naming `free_stmt`
  and the error. The success case keeps the writer alive, flushes the deferred
  notice, and asserts `env.diags().is_empty()`.
- The need-data gate is a behavior change, not a new API: after the handle and
  connection gates and `diags.clear`, each named entrypoint (and `fetch_rowset`,
  `set_stmt_attr`, and the `SQL_HANDLE_STMT` arm of `SQLFreeHandle`) checks
  `stmt.has_data_at_execution()` and posts `HY010` before any request or state
  change. `SQLFreeHandle` returns `SQL_ERROR` without freeing the handle.
  `set_connect_attr` (shared by `SQLSetConnectAttr` and `SQLSetConnectAttrW`)
  checks `has_pending_need_data(&dbc)` and posts `HY010` on the DBC handle
  before any request or state change.
- The environment-wide phase gate is a behavior change, not a new API:
  `SQLSetEnvAttr` in `sdk/src/odbc/ffi/env.rs` checks, after handle validation
  and `diags.clear` and before attribute/value validation or any request, every
  live connection in `env.connections()` and every live statement on each
  connection for `has_data_at_execution()` or `has_streamed_phase()` (the same
  predicates the connection-level gate uses), and posts `HY010` on the ENV
  handle for every attribute id. `SQLGetEnvAttr` keeps its path unchanged.
- `SQLDisconnect`'s transport, unexpected-response, and sidecar-error arms tear
  down locally and return `SQL_SUCCESS_WITH_INFO`/`01002`; the timeout arm is
  unchanged.

## Conflicts / pending

- No SQL Server capture applies: the behavior is a host/server deadline and
  cancel rule, and no server response can express a hung sidecar. The mock's
  bounded 2 s `hang-exec-direct` hold and the new
  `execute-malformed-static-page` mode are the fault injection.
- The refresh-stage timeout SQLSTATE is not asserted. The existing host mapping
  reports a refresh-stage transport or deadline failure as `08S01`; the
  contract this slice adds is the single absolute deadline and its elapsed
  bound, not a change to that mapping.
- `SQLDisconnect` keeps its `SQL_ATTR_CONNECTION_TIMEOUT` behavior (including 0
  meaning no deadline) from `docs/test-specs/phase-7/teardown-deadline.md`; this
  slice only removes the unbounded *slot* wait in front of it.
- Part 5's page-retention decision (`free_cursor` error arm) is superseded by
  phase-11 divergence 7 / #806
  (`docs/test-specs/phase-11/stmt-state-conformance.md`): `release_cursor` now
  keeps the buffered cursor on every error class (fatal and non-fatal), so a
  retry can release it and read buffered rows. The `transport_applied_fate`
  predicate still separates the classes: true for the non-fatal `Timeout`,
  `Aborted`, `Cancelled`, `Server`, `OversizeRequest`, and `Reestablish`
  (session stays usable; `Timeout` -> `HYT00`, `Cancelled` -> `HY008`,
  `Server`/`OversizeRequest` -> `HY000`, `Aborted`/`Reestablish` -> `08S01`
  without shutdown), false for the fatal `Closed`, `Protocol`,
  `Unauthenticated`, and `Decode` (sidecar shut down, `08S01`). The unit test
  `a_release_failure_keeps_the_page_for_every_error_class` in the inline
  `#[cfg(test)] mod tests` block of `sdk/src/odbc/ffi/statement/mod.rs` covers
  the predicate truth table and the retained-page behavior for both classes.
  The Part 5 conformance tests still observe the *teardown* release
  (`free_stmt`, `free_connect`) instead: the local statement or DBC is freed,
  the injected server failure is recorded, and a second connection is
  unaffected. The deferred entry
  `DEF-2026-12-16-part-5-page-retention-has-no-sdk-conform` still records the
  pre-#806 premise (page dropped on fatal errors); it is stale and is not
  edited by this fixture.
- The Part 6 H1 wording "a second disconnect is `01002`" is read as the
  disconnect whose notice failed after its local teardown. The reference's
  `08003` row is `(DM)` "The connection ... was not open", so a later
  `SQLDisconnect` on an already-closed connection stays `SQL_ERROR`/`08003`;
  the direct-FFI host returns it. The spec's expected-outcomes table records
  both.
- Part 5's documentation items (`docs/developer/sidecar-guide.md` disconnect/teardown
  obligation, `docs/developer/odbc-support.md` `SQLCancel` row, ADR 0002 advisory
  sentences) are the coder's implementation-time edits; this fixture changes no
  docs beyond this spec.
- This slice resolves `DEF-2026-12-16-a-deferred-teardown-notice-s-failed-writ`
  (the deferred notice's failed write is now recorded on the environment
  handle); the deferred entry itself is closed outside this fixture.
- **Resolved deviation (`DEF-2026-12-23-sqlsetenvattr-streamed-phase-gate`).**
  `SQLSetEnvAttr` is gated to `SQL_ERROR`/`HY010` while any live statement
  under any connection of the environment has a streamed output parameter
  available (`SQL_PARAM_DATA_AVAILABLE`) or is in `SQL_NEED_DATA`. The
  reference's `SQL_PARAM_DATA_AVAILABLE` whitelist above omits `SQLSetEnvAttr`
  and includes `SQLGetEnvAttr`; the SQL_NEED_DATA gate is the same parity rule
  as the connection and statement gates. The reference is silent on validation
  order, so the host runs the gate after handle validation and diagnostic
  clear and before attribute/value validation, for every attribute id. No
  capture applies, so no `PENDING_REPLAY` entry is added.
