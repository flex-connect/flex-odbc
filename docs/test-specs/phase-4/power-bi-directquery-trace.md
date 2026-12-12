# Power BI DirectQuery trace — simulator specification

The second captured real-application trace: Power BI Desktop's **DirectQuery**
session against the SQL Server ODBC driver. The raw 7.2 MB
`SQL.LOG` (`target\power-bi-only-20261211-224348.log`) is not checked in;
`tools/client-simulator` extracts a compact fixture from it.

Unlike the Import capture, DirectQuery sends parameterized analytics SQL:
`count(?)`, `count(distinct(...))`, `CASE`, `{ fn convert(...) }`, a
`left outer join` with `GROUP BY`, plain `GROUP BY`, and two filtered variants
of the join. It binds SLONG, DOUBLE, and TIMESTAMP parameters and calls
`SQLMoreResults` after every statement.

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

- Fixture: `test-data/power-bi/direct-query/power-bi-directquery.json`
  (schema version 1).
- Mock model: `test-data/power-bi/direct-query/direct-query-cases.json`
  (schema version 1), compiled into the mock sidecar with `include_str!`.
- Scenario registry: `test-data/power-bi/scenarios.json` entry
  `power-bi-direct-query`.
- Extractor/replay: `tools/client-simulator` (`extract` and `replay`).
- Spec: this document.

Regenerate the fixture with:

```powershell
cargo run -p client-simulator -- extract `
    --trace target\power-bi-only-20261211-224348.log `
    --sessions last-table-selects --mode direct-query `
    --out test-data\power-bi\direct-query\power-bi-directquery.json
```

The capture used the SQL Server ODBC driver (`msodbcsql18.dll`, 18.07.0001,
SQL Server 16.00.4245). Extract the DirectQuery flow the same way as Import:
enable 64-bit ODBC tracing, clear `%TEMP%\SQL.LOG`, run the dashboard's
DirectQuery visual load, disable tracing, and keep the raw trace local.

## Selected sessions

`--sessions last-table-selects` selects the last two sessions that execute a
table SELECT. For this capture they are the two analytics threads:

| Session | Process / thread | Steps | Query statements |
|---|---|---|---|
| `7980-398c` | `Microsoft.Mashu` / `7980-398c` | 47 | 1 |
| `25e0-7db0` | `Microsoft.Mashu` / `25e0-7db0` | 351 | 8 |

The session name is the thread id because no statement matches the simple
import mapping (see below). Both sessions allocate their own environment. The
second thread connects, runs the first statement, disconnects, frees the DBC,
then allocates a second DBC and connection for the remaining seven statements.
Each statement is a fresh `SQLAllocHandle(SQL_HANDLE_STMT)` /
`SQLFreeHandle(SQL_HANDLE_STMT)` pair.

The preview/catalog threads (`68dc-3d10`, `1d78-701c`, `be4-1f34`) are out of
scope for this pass, as in the Import fixture.

## Captured sequence

Both sessions: `SQLAllocHandle(ENV)`, `SQLSetEnvAttr(SQL_ATTR_ODBC_VERSION)`,
`SQLSetEnvAttr(SQL_ATTR_CONNECTION_POOLING)`, `SQLAllocHandle(DBC)`, one or two
`SQLDriverConnectW`, `SQLGetInfoW` probes, `SQLGetFunctions`, and
`SQLSetConnectAttrW`. Per statement: `SQLAllocHandle(STMT)`, zero or more
`SQLBindParameter`, `SQLExecDirectW`, `SQLNumResultCols`, 14-15
`SQLColAttributeW` probes (including `SQL_DESC_CONCISE_TYPE`, `SQL_DESC_NAME`,
`SQL_DESC_NULLABLE`, `SQL_DESC_TYPE_NAME`, `SQL_DESC_LENGTH`,
`SQL_DESC_SCALE`, `SQL_DESC_NUM_PREC_RADIX`, and `SQL_DESC_OCTET_LENGTH`),
`SQLSetStmtAttrW(SQL_ATTR_ROWS_FETCHED_PTR)`, `SQLFetch` + unbound
`SQLGetData` per row, `SQLFetch` → `SQL_NO_DATA`, `SQLMoreResults` →
`SQL_NO_DATA`, and `SQLFreeHandle(STMT)`.

Call counts: 9 `SQLExecDirectW`, 10 `SQLBindParameter`, 41 `SQLFetch`, 64
`SQLGetData`, 141 `SQLColAttributeW`, 61 `SQLGetInfoW`, 10 `SQLGetFunctions`,
9 `SQLSetStmtAttrW`, 3 `SQLSetConnectAttrW`, 4 `SQLSetEnvAttr`.

## Query model

Ten binds, in order: three `SQL_C_SLONG`/`SQL_INTEGER` for the two `count(?)`
statements; one `SQL_C_SLONG` for `count(?)` in the `created_at` group; one
`SQL_C_TYPE_TIMESTAMP`/`SQL_TYPE_TIMESTAMP` for `created_at >= ?`; and one
timestamp plus one `SQL_C_DOUBLE`/`SQL_FLOAT` for the rating-filtered join.

The trace prints the value pointer, not the bound value, so the fixture carries
synthesized values (`0`, `0.0`, `2023-01-01T00:00:00`) and the mock model
reproduces the **captured row counts**, not a re-evaluation of the SQL under
those values. Rows and metadata:

| Model name | Statement | Columns (C targets) | Rows |
|---|---|---|---|
| `count-case-customers` | `count(?)` + `convert(count(distinct(...)))` + `CASE` from `customers` | C1 INTEGER (`SLONG`), C2 FLOAT (`DOUBLE`) | 1 |
| `count-case-orders` | same shape from `orders` | C1 INTEGER (`SLONG`), C2 FLOAT (`DOUBLE`) | 1 |
| `country-group` | `select top 501 "country" ... group by "country" order by "country"` | country VARCHAR (`WCHAR`) | 4 |
| `join-quantity` | `left outer join` + `sum(convert(quantity, SQL_FLOAT)) as C1` | country (`WCHAR`), C1 FLOAT (`DOUBLE`) | 4 |
| `join-revenue-quantity` | `left outer join` + `sum(revenue) as C1` + `sum(convert(quantity)) as C2` | country (`WCHAR`), C1 DECIMAL scale 2 (`WCHAR`), C2 FLOAT (`DOUBLE`) | 4 |
| `created-at-count` | `created_at, count(?) ... group by created_at` | created_at TIMESTAMP (`TIMESTAMP`), C1 INTEGER (`SLONG`) | 6 |
| `created-at-group` | `created_at ... group by created_at` | created_at TIMESTAMP (`TIMESTAMP`) | 6 |
| `join-revenue-quantity-created-at-filtered` | the join with `created_at >= ?` | as `join-revenue-quantity` | 4 |
| `join-revenue-quantity-rating-filtered` | the join with `created_at >= ? and rating >= ?` | as `join-revenue-quantity` | 2 |

The unfiltered join returns `CA 50.25`, `DE 300.00`, `FR 100.00`, `US 400.00`;
the `created_at`-filtered join returns the same countries with `US 200.00`; the
rating-filtered join returns `CA 50.25` and `FR 100.00`. Those text values are
what the trace's `SQLGetData` lines print and are mirrored exactly. Numeric
`SQLGetData` results are not printed by the DM trace, so the integer and double
cells carry the values the sample CSVs produce for the same aggregates
(quantity sums `CA 5`, `DE 10`, `FR 2`, `US 6`; counts `customers 6`,
`orders 7`, `distinct customer_id 5`).

`direct-query-cases.json` matches with lowercase `contains` fragments against
the mock's normalized SQL after parameter substitution; the entries are ordered
most-specific first (rating-filtered, `created_at`-filtered, then unfiltered),
and the first model whose fragments all match answers the query.

## No sample-SQL mapping

No DirectQuery statement is the exact simple import shape (`SELECT` of a
table's full column list from one three-part name), so the fixture carries no
`args.sampleSql` and direct replay sends the captured SQL unchanged. The mock
model — not the CSV sample catalog — answers it. `--check-data` is not used for
this scenario; the replay asserts return codes and the modeled column/row
shapes.

## Wide calls and PENDING

Every character-bearing call is the wide form. Direct replay normalizes
`SQLDriverConnectW`, `SQLExecDirectW`, `SQLColAttributeW`, `SQLGetInfoW`,
`SQLSetConnectAttrW`, and `SQLSetStmtAttrW` to their ANSI exports and notes the
thunk. Only `SQLSetEnvAttr(SQL_ATTR_CONNECTION_POOLING)` remains PENDING: it is
screened by the Driver Manager and never reaches the driver.

## Captured attribute calls

Every captured attribute step, with its classification after
`SQLSetConnectAttrW` and `SQLSetStmtAttrW` are marked `direct` and dispatched:

| Steps | Call | Attribute (id / name) | ValuePtr as captured | StringLength | Classification |
|---|---|---|---|---|---|
| `005-set_connect_attr` (both sessions), `046-set_connect_attr` (second connection of `25e0-7db0`) | `SQLSetConnectAttrW` | 103 / `SQL_ATTR_LOGIN_TIMEOUT` | unsigned integer `15`, forwarded as the pointer value itself (`(SQLPOINTER)15`), not dereferenced | -5 (`SQL_IS_UINTEGER`); the reference ignores it for an integer attribute | PASS after the change |
| `041-set_stmt_attr` and the eight later `*-set_stmt_attr` steps (`036`, `067`, `104`, `152`, `198`, `237`, `286`, `340`) | `SQLSetStmtAttrW` | 26 / `SQL_ATTR_ROWS_FETCHED_PTR` | null pointer (`SQLPOINTER NULL`) | 0 (ignored; the attribute is pointer-valued) | PASS after the change |
| `003-set_env_connection_pooling` (both sessions) | `SQLSetEnvAttr` | 201 / `SQL_ATTR_CONNECTION_POOLING` | integer `2` (`SQL_CP_ONE_PER_HENV`) | n/a (`SQLSetEnvAttr` takes no `StringLength`) | PENDING: DM-only, never reaches the driver |

The two `SQLSetEnvAttr(SQL_ATTR_ODBC_VERSION = SQL_OV_ODBC3)` steps are already
dispatched host-locally and PASS.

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
- Replay test: `tools/client-simulator/tests/replay_direct.rs` asserts
  DirectQuery 396 PASS / 0 unasserted / 0 DIFF / 0 FAIL / 2 PENDING and keeps
  the frozen `knownMissingFunctions` assertions.
- `PENDING_REPLAY` entries this spec adds or removes: none in the
  function-baseline harness; the two DM-only pooling calls stay PENDING in the
  simulator report.
- Assertions: `step_matches` for every asserted attribute step; the two pooling
  steps remain unsupervised because the Driver Manager handles them.

## Replay result

Direct replay of the checked-in fixture against the mock sidecar reports 396
PASS, 0 unasserted, 0 DIFF, 0 FAIL, and 2 PENDING (the two
`SQLSetEnvAttr(SQL_ATTR_CONNECTION_POOLING)` calls). The twelve attribute calls
moved from PENDING to PASS: 3 `SQLSetConnectAttrW` (`SQL_ATTR_LOGIN_TIMEOUT`)
and 9 `SQLSetStmtAttrW` (`SQL_ATTR_ROWS_FETCHED_PTR`). Every captured return
was asserted; unlike the Import trace, this capture lost no `ENTER`/`EXIT`
records. `tools/client-simulator/tests/replay_direct.rs` asserts these counts
and the PENDING function set.

The fixture's `knownMissingFunctions` still names `SQLSetConnectAttrW` and
`SQLSetStmtAttrW` because it is frozen at extraction time; direct replay now
dispatches both. The remaining entries are the catalog probes seen in the raw
trace (`SQLColumnsW`, `SQLForeignKeysW`, `SQLPrimaryKeysW`, `SQLTablesW`,
`SQLGetTypeInfo`, `SQLGetDiagRecW`); they are on the metadata threads outside
the selected sessions and are filtered through `direct::supports_call`.
Extracting the catalog threads remains the bounded follow-up recorded in
`docs/deferred.md`.

## Deviations

- Bound parameter values are synthesized; the trace does not print the bytes
  behind the value pointer. The mock model reproduces the captured row counts
  and the captured text values rather than recomputing rows from the
  synthesized parameters.
- Numeric `SQLGetData` values are not captured (the DM trace prints only
  character buffers and fixed values as pointers), so integer and double cells
  use the values the sample CSVs produce for the same aggregates.
- The catalog/preview sessions are not extracted; their functions stay in
  `knownMissingFunctions`.
