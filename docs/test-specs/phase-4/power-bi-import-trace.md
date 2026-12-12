# Power BI Import trace — simulator specification

The first captured real-application trace: Power BI Desktop's Import-mode load
of `customers` and `orders` through the Windows ODBC Driver Manager
(`odbc32.dll`). The raw 11.5 MB `%TEMP%\SQL.LOG` is not checked in;
`tools/client-simulator` extracts a compact fixture from it.

## Reference

- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlsetconnectattr-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlsetstmtattr-function?view=sql-server-ver17

## Reference digest

Verbatim from the pages above. Do not paraphrase. The `SQL_IS_*` numeric
values are Windows ODBC header values, not page text; the page names the
constants.

### SQLSetConnectAttr

```cpp
SQLRETURN SQLSetConnectAttr(
   SQLHDBC       ConnectionHandle,
   SQLINTEGER    Attribute,
   SQLPOINTER    ValuePtr,
   SQLINTEGER    StringLength);
```

#### Returns

SQL\_SUCCESS, SQL\_SUCCESS\_WITH\_INFO, SQL\_ERROR, SQL\_INVALID\_HANDLE, or SQL\_STILL\_EXECUTING.

#### SQLSTATE

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01000 | General warning | Driver-specific informational message. (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
| 01S02 | Option value changed | The driver did not support the value specified in *ValuePtr* and substituted a similar value. (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
| 08002 | Connection name in use | The *Attribute* argument was SQL\_ATTR\_ODBC\_CURSORS, and the driver was already connected to the data source. |
| 08003 | Connection not open | (DM) An *Attribute* value was specified that required an open connection, but the *ConnectionHandle* was not in a connected state. |
| 08S01 | Communication link failure | The communication link between the driver and the data source to which the driver was connected failed before the function completed processing. |
| 24000 | Invalid cursor state | The *Attribute* argument was SQL\_ATTR\_CURRENT\_CATALOG, and a result set was pending. |
| 25000 | Illegal operation while in a local transaction | A connection was in a local transaction while attempting to enlist in a distributed transaction connection (DTC) by setting the connection attribute SQL\_ATTR\_ENLIST\_IN\_DTC. A connection is already enlisted in a DTC. A connection has been enlisted in a distributed transaction connection and a local transaction was started by setting SQL\_ATTR\_AUTOCOMMIT to SQL\_AUTOCOMMIT\_OFF. |
| 3D000 | Invalid catalog name | The *Attribute* argument was SQL\_CURRENT\_CATALOG, and the specified catalog name was invalid. |
| HY000 | General error | An error occurred for which there was no specific SQLSTATE and for which no implementation-specific SQLSTATE was defined. The error message returned by **SQLGetDiagRec** in the *\*MessageText* buffer describes the error and its cause. |
| HY001 | Memory allocation error | The driver was unable to allocate memory required to support execution or completion of the function. |
| HY008 | Operation canceled | Asynchronous processing was enabled for the *ConnectionHandle*. The **SQLSetConnectAttr** function was called, and before it completed execution, the [SQLCancelHandle function](sqlcancelhandle-function) was called on the *ConnectionHandle*, and then the **SQLSetConnectAttr** function was called again on the *ConnectionHandle*. Or, the **SQLSetConnectAttr** function was called, and before it completed execution, **SQLCancelHandle** was called on the *ConnectionHandle* from a different thread in a multithread application. |
| HY009 | Invalid use of null pointer | The *Attribute* argument identified a connection attribute that required a string value, and the *ValuePtr* argument was a null pointer. |
| HY010 | Function sequence error | (DM) An asynchronously executing function was called for a *StatementHandle* associated with the *ConnectionHandle* and was still executing when **SQLSetConnectAttr** was called. (DM) An asynchronously executing function (not this one) was called for the *ConnectionHandle* and was still executing when this function was called. (DM) **SQLExecute**, **SQLExecDirect**, or **SQLMoreResults** was called for one of the statement handles associated with the *ConnectionHandle* and returned SQL\_PARAM\_DATA\_AVAILABLE. This function was called before data was retrieved for all streamed parameters. (DM) **SQLExecute**, **SQLExecDirect**, **SQLBulkOperations**, or **SQLSetPos** was called for a *StatementHandle* associated with the *ConnectionHandle* and returned SQL\_NEED\_DATA. This function was called before data was sent for all data-at-execution parameters or columns. (DM) **SQLBrowseConnect** was called for the *ConnectionHandle* and returned SQL\_NEED\_DATA. This function was called before **SQLBrowseConnect** returned SQL\_SUCCESS\_WITH\_INFO or SQL\_SUCCESS. |
| HY011 | Attribute cannot be set now | The *Attribute* argument was SQL\_ATTR\_TXN\_ISOLATION, and a transaction was open. |
| HY013 | Memory management error | The function call could not be processed because the underlying memory objects could not be accessed, possibly because of low memory conditions. |
| HY024 | Invalid attribute value | Given the specified *Attribute* value, an invalid value was specified in *ValuePtr*. (The Driver Manager returns this SQLSTATE only for connection and statement attributes that accept a discrete set of values, such as SQL\_ATTR\_ACCESS\_MODE or SQL\_ATTR\_ASYNC\_ENABLE. For all other connection and statement attributes, the driver must verify the value specified in *ValuePtr*.) The *Attribute* argument was SQL\_ATTR\_TRACEFILE or SQL\_ATTR\_TRANSLATE\_LIB, and *ValuePtr* was an empty string. |
| HY090 | Invalid string or buffer length | *(DM) \*ValuePtr* is a character string, and the *StringLength* argument was less than 0 but was not SQL\_NTS. |
| HY092 | Invalid attribute/option identifier | (DM) The value specified for the argument *Attribute* was not valid for the version of ODBC supported by the driver. (DM) The value specified for the argument *Attribute* was a read-only attribute. |
| HY114 | Driver does not support connection-level asynchronous function execution | (DM) An application attempted to enable asynchronous function execution with SQL\_ATTR\_ASYNC\_DBC\_FUNCTIONS\_ENABLE for a driver that does not support asynchronous connection operations. |
| HY117 | Connection is suspended due to unknown transaction state. Only disconnect and read-only functions are allowed. | (DM) For more information about the suspended state, see [SQLEndTran Function](sqlendtran-function). |
| HY121 | Cursor Library and Driver-Aware Pooling cannot be enabled at the same time | For more information, see [Driver-Aware Connection Pooling](../develop-app/driver-aware-connection-pooling). |
| HYC00 | Optional feature not implemented | The value specified for the argument *Attribute* was a valid ODBC connection or statement attribute for the version of ODBC supported by the driver but was not supported by the driver. |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. The connection timeout period is set through **SQLSetConnectAttr**, SQL\_ATTR\_CONNECTION\_TIMEOUT. |
| IM001 | Driver does not support this function | (DM) The driver associated with the *ConnectionHandle* does not support the function. |
| IM009 | Unable to load translation DLL | The driver was unable to load the translation DLL that was specified for the connection. This error can be returned only when *Attribute* is SQL\_ATTR\_TRANSLATE\_LIB. |
| IM017 | Polling is disabled in asynchronous notification mode | Whenever the notification model is used, polling is disabled. |
| IM018 | **SQLCompleteAsync** has not been called to complete the previous asynchronous operation on this handle. | If the previous function call on the handle returns SQL\_STILL\_EXECUTING and if notification mode is enabled, **SQLCompleteAsync** must be called on the handle to do post-processing and complete the operation. |
| S1118 | Driver does not support asynchronous notification | SQL\_ATTR\_ASYNC\_DBC\_EVENT was set (after the connection was made) but asynchronous notification is not supported by the driver. |

When *Attribute* is a statement attribute, **SQLSetConnectAttr** can return any
SQLSTATEs returned by **SQLSetStmtAttr**.

#### Argument rules

- *ValuePtr* [Input] Pointer to the value to be associated with *Attribute*.
  Depending on the value of *Attribute*, *ValuePtr* will be an unsigned integer
  value or will point to a null-terminated character string. Note that the
  integral type of the *Attribute* argument may not be fixed length, see the
  Comments section for detail.
- *StringLength* [Input] If *Attribute* is an ODBC-defined attribute and
  *ValuePtr* points to a character string or a binary buffer, this argument
  should be the length of \**ValuePtr*. For character string data, this
  argument should contain the number of bytes in the string.
- If *Attribute* is an ODBC-defined attribute and *ValuePtr* is an integer,
  *StringLength* is ignored.
- If *Attribute* is a driver-defined attribute, the application indicates the
  nature of the attribute to the Driver Manager by setting the *StringLength*
  argument. *StringLength* can have the following values:
  - If *ValuePtr* is a pointer to a character string, then *StringLength* is
    the length of the string or SQL\_NTS.
  - If *ValuePtr* is a pointer to a binary buffer, then the application places
    the result of the SQL\_LEN\_BINARY\_ATTR(*length*) macro in *StringLength*.
    This places a negative value in *StringLength*.
  - If *ValuePtr* is a pointer to a value other than a character string or a
    binary string, then *StringLength* should have the value SQL\_IS\_POINTER.
  - If *ValuePtr* contains a fixed-length value, then *StringLength* is either
    SQL\_IS\_INTEGER or SQL\_IS\_UINTEGER, as appropriate.
- Character strings pointed to by the *ValuePtr* argument of
  **SQLSetConnectAttr** have a length of *StringLength* bytes.
- The *StringLength* argument is ignored if the length is defined by the
  attribute, as is the case for all attributes introduced in ODBC 2.x or
  earlier.

Header values: `SQL_IS_POINTER` = -4, `SQL_IS_UINTEGER` = -5,
`SQL_IS_INTEGER` = -6. `SQL_ATTR_LOGIN_TIMEOUT` is an SQLUINTEGER value, so
the captured `StringLength` -5 is `SQL_IS_UINTEGER`.

### SQLSetStmtAttr

```cpp
SQLRETURN SQLSetStmtAttr(
   SQLHSTMT      StatementHandle,
   SQLINTEGER    Attribute,
   SQLPOINTER    ValuePtr,
   SQLINTEGER    StringLength);
```

#### Returns

SQL\_SUCCESS, SQL\_SUCCESS\_WITH\_INFO, SQL\_ERROR, or SQL\_INVALID\_HANDLE.

#### SQLSTATE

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

#### Argument rules

- *ValuePtr* [Input] Value to be associated with *Attribute*. Depending on the
  value of *Attribute*, *ValuePtr* will be one of the following:
  - An ODBC descriptor handle.
  - A SQLUINTEGER value.
  - A SQLULEN value.
  - A pointer to one of the following:
    - A null-terminated character string.
    - A binary buffer.
    - A value or array of type SQLLEN, SQLULEN, or SQLUSMALLINT.
    - A driver-defined value.
- If the *Attribute* argument is a driver-specific value, *ValuePtr* may be a
  signed integer.
- *StringLength* [Input] If *Attribute* is an ODBC-defined attribute and
  *ValuePtr* points to a character string or a binary buffer, this argument
  should be the length of \**ValuePtr*. If *Attribute* is an ODBC-defined
  attribute and *ValuePtr* is an integer, *StringLength* is ignored.
- If *Attribute* is a driver-defined attribute, the application indicates the
  nature of the attribute to the Driver Manager by setting the *StringLength*
  argument. *StringLength* can have the following values:
  - If *ValuePtr* is a pointer to a character string, then *StringLength* is
    the length of the string or SQL\_NTS.
  - If *ValuePtr* is a pointer to a binary buffer, then the application places
    the result of the SQL\_LEN\_BINARY\_ATTR(*length*) macro in *StringLength*.
    This places a negative value in *StringLength*.
  - If *ValuePtr* is a pointer to a value other than a character string or a
    binary string, then *StringLength* should have the value SQL\_IS\_POINTER.
  - If *ValuePtr* contains a fixed-length value, then *StringLength* is either
    SQL\_IS\_INTEGER or SQL\_IS\_UINTEGER, as appropriate.
- Character strings pointed to by the *ValuePtr* argument of
  **SQLSetStmtAttr** have a length of *StringLength*.

Captured attribute forms: `SQL_ATTR_LOGIN_TIMEOUT` is "An SQLUINTEGER value
corresponding to the number of seconds to wait for a login request to complete
before returning to the application." `SQL_ATTR_ROWS_FETCHED_PTR` is "An
SQLULEN \* value that points to a buffer in which to return the number of rows
fetched after a call to **SQLFetch** or **SQLFetchScroll**"; setting it
"sets the SQL\_DESC\_ROWS\_PROCESSED\_PTR field in the IRD header."

## Artifacts

- Fixture: `test-data/power-bi/import/power-bi-import.json` (schema version 1).
- Extractor/replay: `tools/client-simulator` (`extract` and `replay`).
- Capture tool: the Windows ODBC Data Source Administrator trace, driven by
  Power BI Desktop and the SQL Server ODBC driver (`SQLSRV32.DLL`, 10.00.26100,
  SQL Server 16.00.4245).

Regenerate the fixture with:

```powershell
cargo run -p client-simulator -- extract `
    --trace "$env:TEMP\SQL.LOG" `
    --out test-data\power-bi\import\power-bi-import.json
```

The extractor auto-selects the last two sessions that execute a table SELECT.
For this capture they are:

| Session | Process / thread | Query |
|---|---|---|
| `orders` | `Microsoft.Mashu` / `7250-48a4` | `orders` (7 columns) |
| `customers` | `Microsoft.Mashu` / `18f4-66cc` | `customers` (7 columns) |

## Captured sequence

The two data sessions run concurrently in separate threads but share the
process, so the trace interleaves their lines. Each session is one environment,
one connection, and one statement:

1. `SQLAllocHandle(SQL_HANDLE_ENV)`.
2. `SQLSetEnvAttr(SQL_ATTR_ODBC_VERSION = SQL_OV_ODBC3)`.
3. `SQLSetEnvAttr(SQL_ATTR_CONNECTION_POOLING = SQL_CP_ONE_PER_HENV)`.
4. `SQLAllocHandle(SQL_HANDLE_DBC)` (the customers thread's line is lost in the
   trace; the extractor synthesizes it from the later handle use).
5. `SQLSetConnectAttrW(SQL_ATTR_LOGIN_TIMEOUT = 15)`.
6. `SQLDriverConnectW` with a masked connection string.
7. `SQLGetInfoW` for `SQL_DRIVER_NAME`, `SQL_DRIVER_VER`, `SQL_DBMS_NAME`,
   `SQL_DBMS_VER`, and `SQL_DRIVER_ODBC_VER` (repeated after the statement
   allocation and after `SQLGetFunctions`).
8. `SQLAllocHandle(SQL_HANDLE_STMT)`.
9. `SQLExecDirectW` with Power BI's quoted, three-part SQL.
10. `SQLNumResultCols` (7).
11. 45 `SQLColAttributeW` probes per connection
    (`SQL_DESC_CONCISE_TYPE`, `SQL_DESC_UNSIGNED`, `SQL_DESC_NAME`,
    `SQL_DESC_TYPE_NAME`, `SQL_DESC_LENGTH`, `SQL_DESC_NULLABLE`,
    `SQL_DESC_SCALE`, `SQL_DESC_OCTET_LENGTH`, `SQL_DESC_NUM_PREC_RADIX`).
12. `SQLGetFunctions(1021)`.
13. `SQLSetStmtAttrW(SQL_ATTR_ROWS_FETCHED_PTR, NULL)`.
14. `SQLFetch` + seven unbound `SQLGetData` calls per row; the C targets are
    `SQL_C_SLONG`, `SQL_C_WCHAR`, `SQL_C_TYPE_TIMESTAMP`, `SQL_C_DOUBLE`, and
    `SQL_C_BIT`, with 2048-byte buffers and an `SQLLEN` indicator
    (`-1` for NULL). End of result set is `SQL_NO_DATA`.
15. `SQLMoreResults` → `SQL_NO_DATA`.
16. `SQLFreeHandle(SQL_HANDLE_STMT)`, `SQLDisconnect`,
    `SQLFreeHandle(SQL_HANDLE_DBC)`; the environment is freed at teardown.

The trace is lossy: `ENTER`/`EXIT` lines and whole calls can be missing (the
customers DBC allocation is completely absent). The extractor pairs calls per
thread in file order (the process prefix can be truncated), synthesizes
unpaired calls, and rejects nothing
that can still be replayed. A synthesized step is marked `"synthesized": true`;
a call with a missing `EXIT` has no captured return.

## Power BI is Unicode-first

Every character-bearing call in the capture is the wide form:
`SQLDriverConnectW`, `SQLExecDirectW`, `SQLColAttributeW`, `SQLGetInfoW`,
`SQLSetConnectAttrW`, `SQLSetStmtAttrW`, and the catalog probes
(`SQLTablesW`, `SQLColumnsW`, `SQLPrimaryKeysW`, `SQLForeignKeysW`). The
application never calls the ANSI exports; a DM that thunks would still hand the
driver wide calls.

flex-odbc had no wide entrypoints when this trace was captured (Phase 5). The
simulator therefore:

- normalizes a wide call to its ANSI export when the call is marked `direct`
  in the checked-in export list (`SQLDriverConnectW`, `SQLExecDirectW`,
  `SQLColAttributeW`, `SQLGetInfoW`, `SQLSetConnectAttrW`, and
  `SQLSetStmtAttrW`), decodes the captured UTF-16 text where the argument is
  text, and notes the thunk;
- reports a call in the checked-in export list that is not marked `direct` as
  PENDING because direct replay does not dispatch it (`SQLGetDiagRecW` and the
  catalog functions);
- reports a wide call whose W form is absent from the checked-in export list
  but whose ANSI base is exported as a missing W entrypoint.

The two attribute entrypoints are behaviorally ANSI: no accepted attribute in
this capture is character-valued, so the thunk forwards the captured `ValuePtr`
as the pointer value itself and the captured `StringLength` unchanged.

`SQLGetData` is not a wide entrypoint, but the fixture uses `SQL_C_WCHAR` as a
C target. The ANSI `SQLGetData` supports it; the simulator decodes the UTF-16
result buffer and records the byte indicator.

## Missing surface observed in the trace

The extraction-time missing surface, and what direct replay does with it now so
the frozen fixture's marks are not read as failures:

- `SQLGetFunctions` — now dispatched; its two calls PASS.
- `SQLSetConnectAttrW` / `SQLSetStmtAttrW` — now dispatched (both wide symbols
  are marked `direct`); their four captured calls PASS.
- `SQLMoreResults` — now dispatched; its two captured calls PASS (the fixture
  predates the dispatch marker and keeps the recorded missing entry).
- Catalog probes: `SQLTablesW`, `SQLColumnsW`, `SQLPrimaryKeysW`,
  `SQLForeignKeysW`, `SQLGetTypeInfo` (the catalog calls are on Power BI's
  metadata threads, not the two data sessions, so they appear in the fixture's
  `knownMissingFunctions`, not as steps).
- `SQLGetDiagRecW` is exported but direct replay does not dispatch it.
  `SQLDriverConnectW`, `SQLExecDirectW`, `SQLColAttributeW`, `SQLGetInfoW`,
  `SQLSetConnectAttrW`, and `SQLSetStmtAttrW` are normalized to ANSI and
  replayed.

The catalog calls are in the raw trace — `SQLTablesW` 6, `SQLColumnsW` 5,
`SQLPrimaryKeysW` 4, `SQLForeignKeysW` 7, `SQLGetTypeInfo` 3 occurrences — but
`extract` selects only the last two threads that execute a table SELECT
(`Trace::select_sessions`, the `--sessions last-table-selects` heuristic),
which are the data threads, so the metadata
threads never become sessions. `SQLGetTypeInfo` and `SQLGetDiagRecW` appear
without a surrounding session (3 and 6 calls), so they could not be replayed
even if their threads were selected. Extracting the catalog threads is a
bounded follow-up, not part of this fixture.

`SQLGetInfoW`, `SQLGetFunctions`, `SQLMoreResults`, `SQLSetConnectAttrW`, and
`SQLSetStmtAttrW` were in this set when the trace was captured; all are now
dispatched, so their calls PASS. The checked-in fixture is frozen and still
records the extraction-time set.

The fixture's `knownMissingFunctions` records the functions direct replay did
not dispatch when it was extracted: `SQLColumnsW`, `SQLForeignKeysW`,
`SQLGetDiagRecW`, `SQLGetTypeInfo`, `SQLMoreResults`, `SQLPrimaryKeysW`,
`SQLSetConnectAttrW`, `SQLSetStmtAttrW`, `SQLTablesW`. The fixture is frozen,
so the list still names `SQLSetConnectAttrW` and `SQLSetStmtAttrW`; direct
replay now dispatches those two wide calls.

## SQL mapping

The sample catalogs do not accept Power BI's quoted, three-part SQL. The
fixture keeps both forms:

- `args.sql`: the captured statement, for the report and DM mode.
- `args.sampleSql`: the sample-catalog query direct replay executes.

| Table | `sampleSql` |
|---|---|
| `orders` | `select order_id, customer_id, revenue, order_ts, discount_rate, quantity, paid from orders order by order_id` |
| `customers` | `select customer_id, name, country, created_at, credit_limit, active, rating from customers order by customer_id` |

The samples and the mock sidecar already answer both queries; no sample catalog
change is part of this work.

## Captured attribute calls

Every captured attribute step, with its classification after
`SQLSetConnectAttrW` and `SQLSetStmtAttrW` are marked `direct` and dispatched:

| Steps | Call | Attribute (id / name) | ValuePtr as captured | StringLength | Classification |
|---|---|---|---|---|---|
| `005-set_connect_attr` (orders), `004-set_connect_attr` (customers) | `SQLSetConnectAttrW` | 103 / `SQL_ATTR_LOGIN_TIMEOUT` | unsigned integer `15`, forwarded as the pointer value itself (`(SQLPOINTER)15`), not dereferenced | -5 (`SQL_IS_UINTEGER`); the reference ignores it for an integer attribute | PASS after the change |
| `063-set_stmt_attr` (orders), `062-set_stmt_attr` (customers) | `SQLSetStmtAttrW` | 26 / `SQL_ATTR_ROWS_FETCHED_PTR` | null pointer (`SQLPOINTER NULL`) | 0 (ignored; the attribute is pointer-valued) | PASS after the change |
| `003-set_env_connection_pooling` (both sessions) | `SQLSetEnvAttr` | 201 / `SQL_ATTR_CONNECTION_POOLING` | integer `2` (`SQL_CP_ONE_PER_HENV`) | n/a (`SQLSetEnvAttr` takes no `StringLength`) | PENDING: DM-only, never reaches the driver |

The two `SQLSetEnvAttr(SQL_ATTR_ODBC_VERSION = SQL_OV_ODBC3)` steps are already
dispatched host-locally; they remain unasserted because the trace lost their
`ENTER`/`EXIT` record.

The reference does not state a `StringLength` rule for a pointer-valued
ODBC-defined attribute and does not forbid a null rows-fetched buffer; the
capture's `SQL_SUCCESS` is the oracle for those points. No capture contradicts
the reference.

## Replay plan

- `DriverApi` methods needed: generic `set_connect_attr` and `set_stmt_attr`,
  forwarding the captured `ValuePtr` as the pointer value itself and the
  captured `StringLength`.
- Direct dispatch: mark `SQLSetConnectAttrW` and `SQLSetStmtAttrW` `direct` in
  `sdk/abi-tests/exported-symbols.txt`; direct replay normalizes the wide call
  to the ANSI export like the other character-bearing calls.
- Replay test: `tools/client-simulator/tests/replay_direct.rs` asserts Import
  226 PASS / 53 unasserted / 0 DIFF / 0 FAIL / 2 PENDING and keeps the frozen
  `knownMissingFunctions` assertions.
- `PENDING_REPLAY` entries this spec adds or removes: none in the
  function-baseline harness; the two DM-only pooling calls stay PENDING in the
  simulator report.
- Assertions: `step_matches` for every asserted attribute step; the two pooling
  steps remain unsupervised because the Driver Manager handles them.

## Replay result

Direct replay of the checked-in fixture against the Rust sample or the mock
sidecar reports:

- 226 PASS, of which 53 are **unasserted**: the captured
  alloc/env/connect/exec/num-cols/col-attribute/get-info/fetch/get-data/free/
  disconnect sequence, including the `SQL_C_WCHAR` reads. The unasserted calls
  lost their `ENTER`/`EXIT` record in the interleaved trace (for example 12 of
  45 `SQLColAttributeW` per connection, 11/8 `SQLGetData`, 2/1 `SQLFetch`, and
  2 `SQLGetInfoW`; the rest are the orders connect, two `SQLSetEnvAttr` calls,
  the synthesized customers DBC allocation, and the customers
  `SQLNumResultCols`). They execute but are not compared. The summary prints
  `PASS 226 (53 unasserted: captured EXIT lost)`.
- 0 DIFF and 0 FAIL.
- 2 PENDING: the two `SQLSetEnvAttr` calls for `SQL_ATTR_CONNECTION_POOLING`,
  which the Driver Manager screens, so the driver never sees them. The four
  attribute calls moved from PENDING to PASS: 2 `SQLSetConnectAttrW`
  (`SQL_ATTR_LOGIN_TIMEOUT`) and 2 `SQLSetStmtAttrW`
  (`SQL_ATTR_ROWS_FETCHED_PTR`). The 14 `SQLGetInfoW` calls moved from PENDING
  to PASS when Phase 4 added `SQLGetInfo`; `SQLGetFunctions` (2) and
  `SQLMoreResults` (2) also now PASS.

`--check-data` also passes: the captured row values are the sample fixture
values. The comparison remains opt-in.

## DM decision

Implementing the remaining wide entrypoints, `SQLGetDiagRecW`, or the catalog
functions is Phase 4/5 work; direct replay now dispatches the two wide attribute
calls and the rest of the captured surface above. This fixture is evidence, not
a driver change. The DM tier can consume the same
fixture later with `--dm --dsn <name>`; until Phase 4/5 land, that run is
diagnostic and skips when the DSN is not registered.
