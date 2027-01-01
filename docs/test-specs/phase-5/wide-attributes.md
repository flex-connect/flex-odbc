# Wide attribute forms: SQLSetConnectAttrW, SQLGetConnectAttrW, SQLSetStmtAttrW, SQLGetStmtAttrW (Phase 5)

> **STATUS: UNBLOCKED.** The architect confirmed **bytes** (2026-12-05), reversing
> the brief's original "SQLWCHAR units" instruction. The Microsoft reference
> pages and `sqlucode.h` say bytes for all four W forms; the tester correctly
> stopped instead of silently reversing it. The tables below are written for the
> reference (byte) rule and stand as-is.

## Reference

- [SQLSetConnectAttr function](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlsetconnectattr-function?view=sql-server-ver17)
  (fetched 2026-12-04; re-verified 2026-12-11)
- [SQLGetConnectAttr function](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetconnectattr-function?view=sql-server-ver17)
  (fetched 2026-12-04; re-verified 2026-12-11)
- [SQLSetStmtAttr function](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlsetstmtattr-function?view=sql-server-ver17)
  (fetched 2026-12-04)
- [SQLGetStmtAttr function](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetstmtattr-function?view=sql-server-ver17)
  (fetched 2026-12-04)
- [Unicode Function Arguments](https://learn.microsoft.com/en-us/sql/odbc/reference/develop-app/unicode-function-arguments?view=sql-server-ver17)
  (fetched 2026-12-04)
- Windows SDK `um/sqlucode.h` (10.0.26100.0): `SQLGetConnectAttrW` line 133,
  `SQLSetConnectAttrW` line 230, `SQLGetStmtAttrW` line 368,
  `SQLSetStmtAttrW` line 375, and the `UNICODE` mapping macros at lines
  918-929. `um/sql.h` / `um/sqlext.h` for the attribute identifiers and
  values.

This is a **reference-derived spec**. There is no SQL Server capture for any
wide attribute export and none is needed: the connection attributes follow the
ADR 0012 split like the statement attributes (the host owns only the
`SQL_ATTR_CONNECTION_DEAD` report, the `24000`/`HY011`/handle gates, the
catalog character ABI, and the timeout deadline mirror; every other connection
attribute forwards by raw ODBC identifier/value to a per-connection sidecar
store, `sql-attributes.md`), and the statement attributes follow the same
split. The attribute surface is not server-derived, so the ANSI forms are the
behavioral template. No `ScenarioDefinition` is added and
`test-data/expected/function-baselines.json` is unchanged. The test of record
is the direct-FFI ABI test `wide_attributes_through_the_dll`, with the ANSI
connection coverage in `sdk/abi-tests/tests/connect.rs`.

**Delivery boundary (D18 exception).** All four exports land in one PR, like
Phase 3's three parameter functions. They share this one spec and one surface,
and any intermediate state leaves an ANSI/wide pair half-done and touches the
same shared files (`connection.rs`, `statement.rs`, `common.rs`,
and the four counts) twice. The architect decided this; it is recorded here so
the reviewer does not split the block.

## Reference digest

Verbatim from the pages above. Do not paraphrase.

### SQLSetConnectAttr

#### Syntax

```cpp
SQLRETURN SQLSetConnectAttr(  
     SQLHDBC       ConnectionHandle,  
     SQLINTEGER    Attribute,  
     SQLPOINTER    ValuePtr,  
     SQLINTEGER    StringLength);  
```

#### Arguments

*ConnectionHandle* [Input] Connection handle.

*Attribute* [Input] Attribute to set, listed in "Comments."

*ValuePtr* [Input] Pointer to the value to be associated with *Attribute*.
Depending on the value of *Attribute*, *ValuePtr* will be an unsigned integer
value or will point to a null-terminated character string. Note that the
integral type of the *Attribute* argument may not be fixed length, see the
Comments section for detail.

*StringLength* [Input] If *Attribute* is an ODBC-defined attribute and
*ValuePtr* points to a character string or a binary buffer, this argument
should be the length of \**ValuePtr*. For character string data, this argument
should contain the number of bytes in the string.

If *Attribute* is an ODBC-defined attribute and *ValuePtr* is an integer,
*StringLength* is ignored.

#### Returns

SQL\_SUCCESS, SQL\_SUCCESS\_WITH\_INFO, SQL\_ERROR, SQL\_INVALID\_HANDLE, or
SQL\_STILL\_EXECUTING.

#### SQLSTATE

When **SQLSetConnectAttr** returns SQL\_ERROR or SQL\_SUCCESS\_WITH\_INFO, an
associated SQLSTATE value can be obtained by calling **SQLGetDiagRec** with a
*HandleType* of SQL\_HANDLE\_DBC and a *Handle* of *ConnectionHandle*. The
following table lists the SQLSTATE values commonly returned by
**SQLSetConnectAttr** and explains each one in the context of this function;
the notation "(DM)" precedes the descriptions of SQLSTATEs returned by the
Driver Manager. The return code associated with each SQLSTATE value is
SQL\_ERROR, unless noted otherwise.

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

When *Attribute* is a statement attribute, **SQLSetConnectAttr** can return
any SQLSTATEs returned by **SQLSetStmtAttr**.

#### Applicable argument rules

- "For character string data, this argument should contain the number of bytes
  in the string." (`StringLength`)
- "Character strings pointed to by the *ValuePtr* argument of
  **SQLSetConnectAttr** have a length of *StringLength* bytes." (Comments)
- `SQL_ATTR_CURRENT_CATALOG` is "A character string containing the name of the
  catalog to be used by the data source."
- `SQL_ATTR_PACKET_SIZE`: "If the application sets packet size after a
  connection has already been made, the driver will return SQLSTATE HY011
  (Attribute cannot be set now)."
- The `24000` row: "*Attribute* argument was SQL_ATTR_CURRENT_CATALOG, and a
  result set was pending."

### SQLGetConnectAttr

#### Syntax

```cpp
SQLRETURN SQLGetConnectAttr(  
     SQLHDBC        ConnectionHandle,  
     SQLINTEGER     Attribute,  
     SQLPOINTER     ValuePtr,  
     SQLINTEGER     BufferLength,  
     SQLINTEGER *   StringLengthPtr);  
```

#### Arguments

*ConnectionHandle* [Input] Connection handle.

*Attribute* [Input] Attribute to retrieve.

*ValuePtr* [Output] A pointer to memory in which to return the current value
of the attribute specified by *Attribute*. For integer-type attributes, some
drivers may only write the lower 32-bit or 16-bit of a buffer and leave the
higher-order bit unchanged. Therefore, applications should use a buffer of
SQLULEN and initialize the value to 0 before calling this function.

If *ValuePtr* is NULL, *StringLengthPtr* will still return the total number of
bytes (excluding the null-termination character for character data) available
to return in the buffer pointed to by *ValuePtr*.

*BufferLength* [Input] If *Attribute* is an ODBC-defined attribute and
*ValuePtr* points to a character string or a binary buffer, this argument
should be the length of \**ValuePtr*. If *Attribute* is an ODBC-defined
attribute and *\*ValuePtr* is an integer, *BufferLength* is ignored. If the
value in *\*ValuePtr* is a Unicode string (when calling
**SQLGetConnectAttrW**), the *BufferLength* argument must be an even number.

*StringLengthPtr* [Output] A pointer to a buffer in which to return the total
number of bytes (excluding the null-termination character) available to return
in \**ValuePtr*. If the attribute value is a character string and the number
of bytes available to return is greater than *BufferLength* minus the length
of the null-termination character, the data in *\*ValuePtr* is truncated to
*BufferLength* minus the length of the null-termination character and is
null-terminated by the driver.

#### Returns

SQL\_SUCCESS, SQL\_SUCCESS\_WITH\_INFO, SQL\_NO\_DATA, SQL\_ERROR, or
SQL\_INVALID\_HANDLE.

#### SQLSTATE

When **SQLGetConnectAttr** returns SQL\_ERROR or SQL\_SUCCESS\_WITH\_INFO, an
associated SQLSTATE value can be obtained from the diagnostic data structure
by calling **SQLGetDiagRec** with a *HandleType* of SQL\_HANDLE\_DBC and a
*Handle* of *ConnectionHandle*. The following table lists the SQLSTATE values
typically returned by **SQLGetConnectAttr** and explains each one in the
context of this function; the notation "(DM)" precedes the descriptions of
SQLSTATEs returned by the Driver Manager. The return code associated with each
SQLSTATE value is SQL\_ERROR, unless noted otherwise.

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01000 | General warning | Driver-specific informational message. (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
| 01004 | String data, right truncated | The data returned in \**ValuePtr* was truncated to be *BufferLength* minus the length of a null-termination character. The length of the untruncated string value is returned in *\*StringLengthPtr*. (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
| 08003 | Connection not open | (DM) An *Attribute* value that required an open connection was specified. |
| 08S01 | Communication link failure | The communication link between the driver and the data source to which the driver was connected failed before the function completed processing. |
| HY000 | General error | An error occurred for which there was no specific SQLSTATE and for which no implementation-specific SQLSTATE was defined. The error message returned from the diagnostic data structure by the argument *MessageText* in **SQLGetDiagField** describes the error and its cause. |
| HY001 | Memory allocation error | The driver was unable to allocate memory that is required to support execution or completion of the function. |
| HY010 | Function sequence error | (DM) **SQLBrowseConnect** was called for the *ConnectionHandle* and returned SQL\_NEED\_DATA. This function was called before **SQLBrowseConnect** returned SQL\_SUCCESS\_WITH\_INFO or SQL\_SUCCESS. (DM) **SQLExecute**, **SQLExecDirect**, or **SQLMoreResults** was called for the *ConnectionHandle* and returned SQL\_PARAM\_DATA\_AVAILABLE. This function was called before data was retrieved for all streamed parameters. |
| HY013 | Memory management error | The function call could not be processed because the underlying memory objects could not be accessed, possibly because of low memory conditions. |
| HY090 | Invalid string or buffer length | (DM) *\*ValuePtr* is a character string, and BufferLength was less than zero but not equal to SQL\_NTS. |
| HY092 | Invalid attribute/option identifier | The value specified for the argument *Attribute* was not valid for the version of ODBC supported by the driver. |
| HY114 | Driver does not support connection-level asynchronous function execution | (DM) An application attempted to enable asynchronous function execution with SQL\_ATTR\_ASYNC\_DBC\_FUNCTIONS\_ENABLE for a driver that does not support asynchronous connection operations. |
| HY117 | Connection is suspended due to unknown transaction state. Only disconnect and read-only functions are allowed. | (DM) For more information about suspended state, see [SQLEndTran Function](sqlendtran-function). |
| HYC00 | Optional feature not implemented | The value specified for the argument *Attribute* was a valid ODBC connection attribute for the version of ODBC supported by the driver, but was not supported by the driver. |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. The connection timeout period is set through **SQLSetConnectAttr**, SQL\_ATTR\_CONNECTION\_TIMEOUT. |
| IM001 | Driver does not support this function | (DM) The driver that corresponds to the *ConnectionHandle* does not support the function. |

#### Applicable argument rules

- "If the value in *\*ValuePtr* is a Unicode string (when calling
  **SQLGetConnectAttrW**), the *BufferLength* argument must be an even number."
- "If *ValuePtr* is NULL, *StringLengthPtr* will still return the total number
  of bytes (excluding the null-termination character for character data)
  available to return in the buffer pointed to by *ValuePtr*."
- "If **SQLGetConnectAttr** is called and the specified attribute does not have
  a default and has not been set by a prior call to **SQLSetConnectAttr**,
  **SQLGetConnectAttr** will return SQL\_NO\_DATA."
- "Notice that if *Attribute* specifies an attribute that returns a string,
  *ValuePtr* must be a pointer to a buffer for the string. The maximum length
  of the returned string, including the null-termination character, will be
  *BufferLength* bytes."

### SQLSetStmtAttr

#### Syntax

```cpp
SQLRETURN SQLSetStmtAttr(  
     SQLHSTMT      StatementHandle,  
     SQLINTEGER    Attribute,  
     SQLPOINTER    ValuePtr,  
     SQLINTEGER    StringLength);  
```

#### Arguments

*StatementHandle* [Input] Statement handle.

*Attribute* [Input] Option to set, listed in "Comments."

*ValuePtr* [Input] Value to be associated with *Attribute*. Depending on the
value of *Attribute*, *ValuePtr* will be one of the following:

- An ODBC descriptor handle.
- A SQLUINTEGER value.
- A SQLULEN value.
- A pointer to one of the following:

    - A null-terminated character string.
    - A binary buffer.
    - A value or array of type SQLLEN, SQLULEN, or SQLUSMALLINT.
    - A driver-defined value.

If the *Attribute* argument is a driver-specific value, *ValuePtr* may be a
signed integer.

*StringLength* [Input] If *Attribute* is an ODBC-defined attribute and
*ValuePtr* points to a character string or a binary buffer, this argument
should be the length of \**ValuePtr*. If *Attribute* is an ODBC-defined
attribute and *ValuePtr* is an integer, *StringLength* is ignored.

#### Returns

SQL\_SUCCESS, SQL\_SUCCESS\_WITH\_INFO, SQL\_ERROR, or SQL\_INVALID\_HANDLE.

#### SQLSTATE

When **SQLSetStmtAttr** returns SQL\_ERROR or SQL\_SUCCESS\_WITH\_INFO, an
associated SQLSTATE value may be obtained by calling **SQLGetDiagRec** with a
*HandleType* of SQL\_HANDLE\_STMT and a *Handle* of *StatementHandle*. The
following table lists the SQLSTATE values commonly returned by
**SQLSetStmtAttr** and explains each one in the context of this function; the
notation "(DM)" precedes the descriptions of SQLSTATEs returned by the Driver
Manager. The return code associated with each SQLSTATE value is SQL\_ERROR,
unless noted otherwise.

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

#### Applicable argument rules

- `StringLength` is the length of `*ValuePtr`; "If *Attribute* is an
  ODBC-defined attribute and *ValuePtr* is an integer, *StringLength* is
  ignored."
- "Character strings pointed to by the *ValuePtr* argument of
  **SQLSetStmtAttr** have a length of *StringLength*."
- `24000` and `HY011` apply only to the four cursor-shaping attributes
  (CONCURRENCY, CURSOR_TYPE, SIMULATE_CURSOR, USE_BOOKMARKS) and only when a
  cursor is open / the statement is prepared.

The page gives no W-specific unit sentence for `StringLength`. No accepted
statement attribute in this host is character-valued (see decision 4), so the
unit is unobservable on this export.

### SQLGetStmtAttr

#### Syntax

```cpp
SQLRETURN SQLGetStmtAttr(  
     SQLHSTMT        StatementHandle,  
     SQLINTEGER      Attribute,  
     SQLPOINTER      ValuePtr,  
     SQLINTEGER      BufferLength,  
     SQLINTEGER *    StringLengthPtr);  
```

#### Arguments

*StatementHandle* [Input] Statement handle.

*Attribute* [Input] Attribute to retrieve.

*ValuePtr* [Output] Pointer to a buffer in which to return the value of the
attribute specified in *Attribute*.

If *ValuePtr* is NULL, *StringLengthPtr* will still return the total number of
bytes (excluding the null-termination character for character data) available
to return in the buffer pointed to by *ValuePtr*.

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

#### Returns

SQL\_SUCCESS, SQL\_SUCCESS\_WITH\_INFO, SQL\_ERROR, or SQL\_INVALID\_HANDLE.

#### SQLSTATE

When **SQLGetStmtAttr** returns SQL\_ERROR or SQL\_SUCCESS\_WITH\_INFO, an
associated SQLSTATE value may be obtained by calling **SQLGetDiagRec** with a
*HandleType* of SQL\_HANDLE\_STMT and a *Handle* of *StatementHandle*. The
following table lists the SQLSTATE values commonly returned by
**SQLGetStmtAttr** and explains each one in the context of this function; the
notation "(DM)" precedes the descriptions of SQLSTATEs returned by the Driver
Manager. The return code associated with each SQLSTATE value is SQL\_ERROR,
unless noted otherwise.

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01000 | General warning | Driver-specific informational message. (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
| 01004 | String data, right truncated | The data returned in *\*ValuePtr* was truncated to *BufferLength* minus the length of a null-termination character. The length of the untruncated string value is returned in \**StringLengthPtr*. (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
| 24000 | Invalid cursor state | The argument *Attribute* was SQL\_ATTR\_ROW\_NUMBER and the cursor was not open, or the cursor was positioned before the start of the result set or after the end of the result set. |
| HY000 | General error | An error occurred for which there was no specific SQLSTATE and for which no implementation-specific SQLSTATE was defined. The error message returned by **SQLGetDiagRec** in the argument *MessageText* describes the error and its cause. |
| HY001 | Memory allocation error | The driver was unable to allocate memory required to support execution or completion of the function. |
| HY010 | Function sequence error | (DM) An asynchronously executing function was called for the connection handle that is associated with the *StatementHandle*. This asynchronous function was still executing when the **SQLGetStmtAttr** function was called. (DM) An asynchronously executing function was called for the *StatementHandle* and was still executing when this function was called. (DM) **SQLExecute**, **SQLExecDirect**, **SQLBulkOperations**, or **SQLSetPos** was called for the *StatementHandle* and returned SQL\_NEED\_DATA. This function was called before data was sent for all data-at-execution parameters or columns. |
| HY013 | Memory management error | The function call could not be processed because the underlying memory objects could not be accessed, possibly because of low memory conditions. |
| HY090 | Invalid string or buffer length | *(DM) \*ValuePtr* is a character string, and BufferLength was less than zero, but not equal to SQL\_NTS. |
| HY092 | Invalid attribute/option identifier | The value specified for the argument *Attribute* was not valid for the version of ODBC supported by the driver. |
| HY109 | Invalid cursor position | The *Attribute* argument was SQL\_ATTR\_ROW\_NUMBER and the row had been deleted or could not be fetched. |
| HY117 | Connection is suspended due to unknown transaction state. Only disconnect and read-only functions are allowed. | (DM) For more information about suspended state, see [SQLEndTran Function](sqlendtran-function). |
| HYC00 | Optional feature not implemented | The value specified for the argument *Attribute* was a valid ODBC statement attribute for the version of ODBC supported by the driver, but was not supported by the driver. |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. The connection timeout period is set through **SQLSetConnectAttr**, SQL\_ATTR\_CONNECTION\_TIMEOUT. |
| IM001 | Driver does not support this function | (DM) The driver corresponding to the *StatementHandle* does not support the function. |

#### Applicable argument rules

- "If the value returned in *\*ValuePtr* is a Unicode string (when calling
  **SQLGetStmtAttrW**), the *BufferLength* argument must be an even number."
- "If *ValuePtr* is NULL, *StringLengthPtr* will still return the total number
  of bytes (excluding the null-termination character for character data)
  available to return in the buffer pointed to by *ValuePtr*."
- "If the value is a SQLULEN value, some drivers may only write the lower
  32-bit or 16-bit of a buffer and leave the higher-order bit unchanged. ...
  Also, the *BufferLength* and *StringLengthPtr* arguments are not used."

### Unicode Function Arguments

Verbatim:

> For Unicode functions that always return or take strings or length arguments,
> the arguments are passed as count-of-characters. For functions that return
> length information for server data, the display size and precision are
> described in number of characters. When a length (transfer size of the data)
> could refer to string or nonstring data, the length is described in octet
> lengths. For example, **SQLGetInfoW** will still take the length as
> count-of-bytes, but **SQLExecDirectW** will use count-of-characters.
>
> Count-of-characters refers to the number of bytes (octets) for ANSI functions
> and the number of WCHAR (16-bit words) for UNICODE functions. In particular, a
> double-byte character sequence (DBCS) or a multibyte character sequence (MBCS)
> can be composed of multiple bytes. A UTF-16 Unicode character sequence can be
> composed of multiple WCHARs.

All four functions appear in that page's list of functions with ANSI and W
versions: "**SQLGetConnectAttr** ... **SQLGetStmtAttr** ... **SQLSetConnectAttr**
... **SQLSetStmtAttr** ...".

### Windows SDK `sqlucode.h` declarations (signature evidence)

```cpp
SQLRETURN SQL_API SQLGetConnectAttrW
(
    SQLHDBC     hdbc,
    SQLINTEGER  fAttribute,
    _Out_writes_opt_(_Inexpressible_(cbValueMax))
    SQLPOINTER  rgbValue,
    SQLINTEGER  cbValueMax,
    _Out_opt_
    SQLINTEGER* pcbValue
);

SQLRETURN SQL_API SQLSetConnectAttrW(
    SQLHDBC            hdbc,
    SQLINTEGER         fAttribute,
    _In_reads_bytes_opt_(cbValue)
    SQLPOINTER         rgbValue,
    SQLINTEGER         cbValue);

SQLRETURN SQL_API SQLGetStmtAttrW(
    SQLHSTMT           hstmt,
    SQLINTEGER         fAttribute,
    SQLPOINTER         rgbValue,
    SQLINTEGER         cbValueMax,
    SQLINTEGER     *pcbValue);

SQLRETURN SQL_API SQLSetStmtAttrW(
    SQLHSTMT           hstmt,
    SQLINTEGER         fAttribute,
    SQLPOINTER         rgbValue,
    SQLINTEGER         cbValueMax);
```

Two facts from the header: (a) all four have the ANSI ABI — `SQLPOINTER` plus
`SQLINTEGER` — and (b) the character Set form is annotated
`_In_reads_bytes_opt_(cbValue)` and the length parameter is named `cbValue`,
not `cchValue`; the comparable wide catalog functions use `cch...` and
`_In_reads_opt_(cch...)`.

## Resolved decisions

### 1. The length unit is BYTES (confirmed 2026-12-05)

The architect's original brief said `SQLWCHAR` units. The tester checked the
reference and found it says **bytes**, and correctly stopped rather than
reversing the decision silently. The architect then re-read the four function
pages and `sqlucode.h` and confirmed **bytes**. This decision supersedes the
brief's decision 1.

Evidence that the reference and header say bytes:

- `SQLSetConnectAttr` `StringLength`: "For character string data, this
  argument should contain the number of bytes in the string." The Comments add:
  "Character strings pointed to by the *ValuePtr* argument of
  **SQLSetConnectAttr** have a length of *StringLength* bytes."
- `SQLGetConnectAttr` `BufferLength`: "If the value in *\*ValuePtr* is a
  Unicode string (when calling **SQLGetConnectAttrW**), the *BufferLength*
  argument must be an even number." An even-length requirement is only
  meaningful for a byte count.
- `SQLGetConnectAttr` `StringLengthPtr`: "the total number of **bytes**
  (excluding the null-termination character)"; the Comments repeat "will be
  *BufferLength* bytes."
- `SQLGetStmtAttr` `BufferLength`: "If the value returned in *\*ValuePtr* is a
  Unicode string (when calling **SQLGetStmtAttrW**), the *BufferLength*
  argument must be an even number." `StringLengthPtr`: "the total number of
  **bytes**".
- `sqlucode.h`: `SQLSetConnectAttrW` is declared
  `_In_reads_bytes_opt_(cbValue)` with `cbValue`, not `cchValue`.

The Unicode Function Arguments page does not override this. Its
count-of-characters rule applies to "Unicode functions that **always** return
or take strings or length arguments"; the attribute functions take either a
string or an integer, and their length "could refer to string or nonstring
data," which that page says is "described in octet lengths." The named
`SQLGetInfoW` example is the same class, not a unique exception. The brief's
premise that `SQLGetInfoW`/`SQLColAttributeW`/`SQLGetDiagFieldW` are the only
byte-counted forms is therefore not supported by the four function pages.

Confirmed by the architect; the tables below assume this:

- All four W forms count bytes: `SQLSetConnectAttrW.StringLength`,
  `SQLGetConnectAttrW.BufferLength`/`StringLengthPtr`, and the unused
  statement-side arguments.
- `SQLGetConnectAttrW` buffers must be even; an odd `BufferLength` is invalid.
  The copy is `write_wide_output_string_bytes` (the existing
  `SQLColAttributeW`/`SQLGetInfoW` helper), pair-safe, with `01004`.
- `SQLSetConnectAttrW` must convert the byte length to units
  (`StringLength / 2`) before calling the unit-counted `read_wide_string`;
  `SQL_NTS` still scans. An odd `StringLength` cannot be a whole unit.
- This reverses the brief's original decision 1; the reference governs.

### 2. Signatures are identical to ANSI (confirmed)

`sqlucode.h` declares all four with `SQLPOINTER rgbValue` and
`SQLINTEGER cbValue`/`cbValueMax`, exactly the ANSI extern-"system" ABI
(`sdk/abi-tests/tests/statement.rs` `SetAttrFn`/`GetAttrFn` already match).
The width lives in the pointed-to value, so the ABI test resolves each symbol
with the existing aliases; no new alias is needed.

### 3. Each export keeps its own `guard_with_handle` (confirmed)

`SQLSetConnectAttr`/`SQLGetConnectAttr` (`sdk/src/odbc/ffi/connection.rs`
lines 729 and 793) and `SQLSetStmtAttr`/`SQLGetStmtAttr`
(`sdk/src/odbc/ffi/statement.rs` lines 2421 and 2498) each open with
`guard_with_handle`. The four W exports must do the same, even if the body is
factored into a shared unguarded helper (precedent: `tables(...)` serves
`SQLTables`/`SQLTablesW`, `columns(...)` serves `SQLColumns`/`SQLColumnsW`).

### 4. Only the character-valued path differs; statement forms are behaviorally ANSI

The accepted connection and statement attribute surface contains exactly one
character-valued attribute: `SQL_ATTR_CURRENT_CATALOG`, on the connection.
Every accepted statement attribute is an integer or pointer
(`MAX_ROWS`, `NOSCAN`, `RETRIEVE_DATA`, `QUERY_TIMEOUT`, `ROW_ARRAY_SIZE`,
`ROW_BIND_TYPE`, `ROW_BIND_OFFSET_PTR`, `USE_BOOKMARKS`, `ASYNC_ENABLE`,
`CURSOR_TYPE`,
`CONCURRENCY`, `CURSOR_SCROLLABLE`, `CURSOR_SENSITIVITY`, `ENABLE_AUTO_IPD`,
`ROW_NUMBER`). Confirmed against the ANSI spec's statement table
(`docs/test-specs/phase-5/sql-attributes.md` lines 49-67). Therefore
`SQLSetStmtAttrW`/`SQLGetStmtAttrW` have no character path: their
`BufferLength`/`StringLength`/`StringLengthPtr` are ignored exactly as ANSI,
and they cannot produce `HY009`, `HY090`, or `01004` through an accepted
attribute. Their behavior is byte-identical to ANSI; only the exported symbol
and its `guard_with_handle` are new.

### 5. `SQLGetFunctions` ids are shared, and the bitmap does not move

`sdk/src/odbc/functions.rs`: `SQL_API_SQLGETCONNECTATTR = 1007` (line 147),
`SQL_API_SQLGETSTMTATTR = 1014` (line 153),
`SQL_API_SQLSETCONNECTATTR = 1016` (line 154), and
`SQL_API_SQLSETSTMTATTR = 1020` (line 158); all four are already `true`.
Each W symbol shares its ANSI id, exactly as the other wide symbols do.
`test-harness/tests/connection_get_functions.rs` keeps
`assert_eq!(set_bits, 38)`. Only the comment's wide-id list gains 1007, 1014,
1016, and 1020, and "twelve W symbols" becomes "sixteen."

### 6. Null pointer vs length and the validation order

Mirror the ANSI host exactly, now with the connection pass-through split:

- `SQLSetConnectAttrW(CURRENT_CATALOG)`: the pending-result `24000` gate runs
  before the string read; a null `ValuePtr` sends the `null` oneof and the
  sidecar answers `HY009`; a non-null pointer with a negative length other
  than `SQL_NTS` or an odd byte count is host `HY090` with no frame. `SQL_NTS`
  scans to the first NUL unit; a positive length selects exactly that many
  bytes/units (no NUL scan, interior NULs preserved).
- `SQLSetConnectAttrW(PACKET_SIZE)` after connect is `HY011` before the value
  check (the host gate), so a negative size after connect is `HY011`, not
  `HY024`.
- `SQLGetConnectAttrW(CURRENT_CATALOG)` before it was ever set is the sidecar's
  `NO_DATA`, mapped to `SQL_NO_DATA` before any buffer/length check and with
  nothing written.
- `SQLGetConnectAttrW` validates `BufferLength` before the null-output check
  (`write_attribute_output`'s Text branch checks `buffer_length < 0` first). A
  null `ValuePtr` with a valid length writes nothing but still sets
  `StringLengthPtr` (the reference's null-pointer sentence).

### 7. Odd `StringLength` on the Set character path (reference gap)

The `SQLSetConnectAttr` page states bytes but, unlike the Get pages, gives no
even-length rule. An odd byte count cannot encode a whole `SQLWCHAR`. This
spec proposes `HY090` (nothing recorded), matching the explicit Get even rule
and the host's existing `SQLGetInfoW`/`SQLColAttributeW` treatment. The
reference is silent; this is a documented gap, not a capture conflict. If the
architect prefers floor (`n / 2`), record that choice before implementation.

## Host behavior contract

`SQLSetConnectAttrW` / `SQLGetConnectAttrW` mirror the ANSI entrypoints
(`set_connect_attr` / `get_connect_attr`) and the connection pass-through split
(`sql-attributes.md`, "Connection attribute scope"): only the
`SQL_ATTR_CURRENT_CATALOG` string is decoded/encoded as UTF-16LE, and (per the
reference) its length is byte-counted. Every other connection attribute
forwards by raw identifier/value. `SQLSetStmtAttrW` / `SQLGetStmtAttrW` are
behaviorally identical to ANSI.

### `SQLSetConnectAttrW`

1. **Handle.** `guard_with_handle(SQL_HANDLE_DBC, ...)`; null, wrong-type,
   bogus, freed, or stale -> `SQL_INVALID_HANDLE`, no diagnostic.
2. **Clear diagnostics** (`dbc.diags.clear()`).
3. **Host gates, before any frame.** `SQL_ATTR_CURRENT_CATALOG` with any live
   statement on the connection holding a result -> `SQL_ERROR`/`24000`
   (before the null/length checks); `SQL_ATTR_PACKET_SIZE` while connected ->
   `SQL_ERROR`/`HY011` (before the value check); `SQL_ATTR_CONNECTION_DEAD` ->
   `SQL_ERROR`/`HY092` (read-only).
4. **Current catalog.** A null `ValuePtr` sends the `null` oneof (the sidecar
   answers `HY009`). A non-null pointer with a negative length other than
   `SQL_NTS`, or an odd non-negative byte count, is `HY090` with nothing
   recorded and no frame (decision 7). Otherwise
   `read_wide_string(ptr, string_length / 2)` (`SQL_NTS` still scans) decodes
   the text and sends `text`.
5. **Every other attribute.** Send `integer` with `ValuePtr as isize`
   zero-extended; `StringLength` is ignored. The sidecar owns the
   `HY092`/`HYC00`/`HY024` policy. On `SQL_SUCCESS` the host updates its
   `LOGIN_TIMEOUT`/`CONNECTION_TIMEOUT` deadline mirror; a failure leaves it
   unchanged. No forwarded value is pre-checked.

### `SQLGetConnectAttrW`

1. **Handle.** `guard_with_handle(SQL_HANDLE_DBC, ...)`; invalid -> as above.
2. **Clear diagnostics.**
3. **CONNECTION_DEAD** is answered locally (no frame): `SQL_CD_FALSE` while
   connected, `SQL_CD_TRUE` otherwise (an allocated-but-unconnected DBC and
   after disconnect).
4. **Every other attribute** forwards a `get_attribute` with connection scope
   and maps the reply; `NO_DATA` (an unset `CURRENT_CATALOG`) is
   `SQL_NO_DATA`, nothing written.
5. **Write output** (byte rule): integer attributes use `value_width`
   (`SQLULEN` / `SQLPOINTER` / `SQLUINTEGER`) and ignore `BufferLength` and
   `StringLengthPtr`. The catalog requires a non-negative, **even**
   `BufferLength`; negative or odd -> `HY090` with nothing written. Emit
   UTF-16LE with `write_wide_output_string_bytes`: copy at most
   `BufferLength - 2` bytes of whole units, pair-safe, NUL-terminate, set
   `StringLengthPtr` to the untruncated **byte** count (excluding NUL), and
   post `01004` when truncated (`SQL_SUCCESS_WITH_INFO`). A null `ValuePtr`
   writes no text but still sets `StringLengthPtr` (after the length check).

### `SQLSetStmtAttrW`

Byte-identical to ANSI `SQLSetStmtAttr` (`statement.rs`):

1. `guard_with_handle(SQL_HANDLE_STMT, ...)`; resolve the statement and its
   connection; a stale handle or a statement whose connection is disconnected
   is `SQL_INVALID_HANDLE`.
2. Clear diagnostics.
3. Cursor-open `24000` and prepared `HY011` gates for `CONCURRENCY`,
   `CURSOR_TYPE`, `SIMULATE_CURSOR`, and `USE_BOOKMARKS`, before the value
   check; `SIMULATE_CURSOR`/`USE_BOOKMARKS` send no frame when gated.
4. Host-owned attributes: `set(attribute, ValuePtr as isize)`; `Applied` ->
   `SQL_SUCCESS` (`SQL_SUCCESS_WITH_INFO`/`01S02` for `MAX_ROWS` with an open
   cursor), `Substituted` -> `SQL_SUCCESS_WITH_INFO`/`01S02`, `Err` -> `HY024`
   / `HYC00` / `HY092`. `QUERY_TIMEOUT` stores every non-negative value and
   `ROW_ARRAY_SIZE` every value at least 1 (no substitution).
5. Forwarded attributes (ADR 0012): send `SetAttributeRequest` with the raw
   identifier and integer value; map the reply per ADR 0012 decision 5
   (`SQL_SUCCESS`, `SQL_SUCCESS_WITH_INFO`/`01S02`, `SQL_ERROR` with the
   reply's SQLSTATE/message, `HY000` for a malformed reply, `08S01` for a
   transport failure).
6. `StringLength` is ignored (every accepted attribute is integer/pointer); no
   character path, so no `HY009`/`HY090`/`01004`.

### `SQLGetStmtAttrW`

Byte-identical to ANSI `SQLGetStmtAttr` (`statement.rs`):

1. Same handle/connection validation, `SQL_INVALID_HANDLE` on failure.
2. Clear diagnostics.
3. `SQL_ATTR_ROW_NUMBER` (host-owned) -> `SQL_SUCCESS` with the 1-based current
   row while a row is positioned, otherwise `SQL_ERROR`/`24000` (no cursor
   open, before the first row, or past the end), ignoring `BufferLength`. This
   is the ANSI rule in `docs/test-specs/phase-5/sql-get-stmt-attr.md`; the wide
   form inherits it.
4. Other host-owned attributes: `get(attribute)` with `HY092`/`HYC00`.
   Forwarded attributes (ADR 0012): send `GetAttributeRequest` with the raw
   identifier and write the reply value at the attribute's output width;
   failure maps to `SQL_ERROR` with the reply's SQLSTATE/message, `HY000` for a
   malformed reply, and `08S01` for a transport failure.
5. `write_attribute_output` writes the integer at `value_width`; `BufferLength`
   and `StringLengthPtr` are not used. No character path, so no `01004`. The
   only `24000` is `SQL_ATTR_ROW_NUMBER` with no positioned row, as in ANSI.

### SQLSTATEs this block can produce

- **`SQLSetConnectAttrW`:** `HY009` (the sidecar's reply to a `null` catalog),
  `HY090` (negative/odd catalog length, host-side), `HY011` (packet size after
  connect), `24000` (catalog set with a pending result), and the sidecar's
  `HY024`/`HYC00`/`HY092`; `08S01` (a transport failure), `HYT01` (a missed
  connection-timeout deadline), and `HY000` (a malformed reply or the panic
  firewall). Not produced: `01S02`, `08002`, `08003`, `25000`, `3D000`,
  `HY001`, `HY008`, `HY010`, `HY013`, `HY114`, `HY117`, `HY121`, `IM001`,
  `IM009`, `IM017`, `IM018`, `S1118`.
- **`SQLGetConnectAttrW`:** `SQL_NO_DATA` (the sidecar reports no stored
  catalog), `01004` (truncation, host-side), `HY090` (negative/odd character
  `BufferLength`, host-side), and the sidecar's `HY092`/`HYC00`; `08S01` (a
  transport failure), `HYT01` (a missed connection-timeout deadline), and
  `HY000` (a malformed reply or the firewall). Not produced: `01000`, `08003`,
  `HY001`, `HY010`, `HY013`, `HY114`, `HY117`, `IM001`.
- **`SQLSetStmtAttrW`:** `01S02`, `24000`, `HY011`, `HY024`, `HYC00`, `HY092`,
  `08S01` (a forwarded call's transport failure), `HYT01` (a forwarded call's
  missed `SQL_ATTR_QUERY_TIMEOUT` deadline), `HY000` (a malformed reply or
  the panic firewall). `HY009`/`HY090` are unreachable (no accepted character
  attribute). Not produced: `HY001`, `HY010`, `HY013`, `HY017`, `HY117`,
  `IM001`, `S1118`.
- **`SQLGetStmtAttrW`:** `24000` (`SQL_ATTR_ROW_NUMBER` with no positioned row),
  `HYC00`, `HY092`, `08S01` (a forwarded call's transport failure), `HYT01`
  (a forwarded call's missed `SQL_ATTR_QUERY_TIMEOUT` deadline), `HY000` (a
  malformed reply or the firewall). `01004`/`HY090`/`HY109` are unreachable
  (all accepted attributes are integer and no row can be deleted). Not
  produced: `01000`, `HY001`, `HY010`, `HY013`, `HY117`, `IM001`.
- **Return code only:** `SQL_INVALID_HANDLE` on every export (null,
  wrong-type, stale/freed; a disconnected statement for the statement forms),
  with no diagnostic. `SQL_STILL_EXECUTING` is never returned (no async).

## Scenarios

No `ScenarioDefinition` is added: on the connection side the host owns only
`SQL_ATTR_CONNECTION_DEAD`, the `24000`/`HY011`/handle gates, the catalog
character ABI, and the timeout deadline mirror, and every other connection
attribute forwards to the per-connection sidecar store; the statement
attributes follow the same ADR 0012 split. The existing ANSI capture set
already covers the attribute surface. Each row is a host/ABI scenario,
classified for replay. All rows are exercised in
`sdk/abi-tests/tests/statement.rs::wide_attributes_through_the_dll` (with the
ANSI connection coverage in `sdk/abi-tests/tests/connect.rs`) unless noted.

| Scenario | What it proves | Replay / portability | Test step |
|---|---|---|---|
| `wide_attr_set_get_integer` | `SQL_ATTR_ACCESS_MODE`, `LOGIN_TIMEOUT`, `CONNECTION_TIMEOUT`, and `QUIET_MODE` round-trip through the W forms with the ANSI widths; the report lists `request set_attribute`/`request get_attribute` (connection scope). | none / portable | 1 |
| `wide_attr_current_catalog_ascii_bytes` | Set `"catalog"` with `StringLength` 14 (bytes) and read it back as `"catalog"` with length 14 through the sidecar, pinning the byte unit. | none / portable | 2 |
| `wide_attr_current_catalog_non_ascii` | `"数据库"` (3 units, 6 bytes) and `"a😀b"` (4 units, 8 bytes) round-trip exactly through the sidecar. | none / portable | 3 |
| `wide_attr_catalog_unset` | Reading the catalog before any set is the sidecar's `NO_DATA`, mapped to `SQL_NO_DATA`; nothing is written. | none / portable | 4 |
| `wide_attr_catalog_null_pointer` | A null catalog `ValuePtr` sends the `null` oneof; the sidecar answers `HY009`. | none / portable | 5 |
| `wide_attr_catalog_negative_length` | A non-null catalog with `-5` is host `HY090`, records nothing, and sends no frame. | none / portable | 5 |
| `wide_attr_catalog_odd_length` | A non-null catalog with an odd byte `StringLength` is host `HY090` and sends no frame (decision 7). | none / portable | 6 |
| `wide_attr_catalog_truncation_even` | `"abcdef"` with `BufferLength` 6 yields `"ab"`, length 12, `01004` (host output). | none / portable | 7 |
| `wide_attr_catalog_truncation_pair_safe` | `"a😀b"` with `BufferLength` 6 backs off the split surrogate, yields `"a"`, length 8, `01004` (host output). | none / portable | 8 |
| `wide_attr_catalog_exact_fit` | `"abc"` with `BufferLength` 8 copies all units, `SQL_SUCCESS`, length 6. | none / portable | 9 |
| `wide_attr_catalog_odd_buffer` | `BufferLength` 5 (odd) is host `HY090` and writes nothing. | none / portable | 10 |
| `wide_attr_catalog_zero_buffer` | `BufferLength` 0 writes no text and still reports length 6. | none / portable | 10 |
| `wide_attr_catalog_null_output` | A null `ValuePtr` writes no text but reports length 6. | none / portable | 11 |
| `wide_attr_integer_ignores_buffer` | `SQLGetConnectAttrW(ACCESS_MODE)` with `BufferLength` -7 succeeds and writes the `SQLUINTEGER`; `SQLGetStmtAttrW(MAX_ROWS)` with -7 writes the `SQLULEN`. | none / portable | 12 |
| `wide_attr_connection_errors` | The sidecar's `HY024` (bad `ACCESS_MODE`, out-of-set `METADATA_ID` 2), `HYC00` (trace/translation), and `HY092` (unknown, read-only `AUTO_IPD`); `METADATA_ID` 0/1 stores and reads back at 4 bytes. | none / portable | 13 |
| `wide_attr_connect_sidecar_failure` | With `MOCK_SIDECAR_MODE=set-attribute-fail`/`get-attribute-fail`, a host-legal connection set/get returns the mock's SQLSTATE and message, proving the host maps the reply instead of pre-checking (connection scope included). | none / portable | 13 |
| `wide_attr_stmt_set_get` | `SQL_ATTR_MAX_ROWS` 3 round-trips; `ROW_ARRAY_SIZE` 0 is `HY024`, 2 stores and reads back 2; `QUERY_TIMEOUT` 5 stores and reads back 5. | none / portable | 14 |
| `wide_attr_stmt_errors` | `HY024` (`METADATA_ID` 2), `HYC00` (forwarded trace/translation per ADR 0012), `HY092` (unknown, read-only `ROW_NUMBER`); `METADATA_ID` 0/1 round-trips, and a statement get returns the effective value (statement override, else connection, else `SQL_FALSE`). | none / portable | 14 |
| `wide_attr_cursor_open_gates` | An open cursor makes the four cursor-shaping statement sets `24000` and a catalog set `24000`; the cursor is untouched; the gated sets send no frame. | none / portable | 15 |
| `wide_attr_prepared_gate` | A prepared statement makes the four cursor-shaping sets `HY011`; `PACKET_SIZE` after connect is host `HY011` with no frame. | none / portable | 16 |
| `wide_attr_ansi_parity` | The ASCII catalog round-trip and integer attributes are identical through the ANSI forms. | none / portable | 17 |
| `wide_attr_get_functions` | `SQLGetFunctions` reports ids 1007, 1014, 1016, 1020 as `SQL_TRUE`; `set_bits` stays 38. | none / portable | 18 |
| `wide_attr_invalid_handles` | Null, DBC-as-STMT, freed, and (statement forms) post-disconnect handles are `SQL_INVALID_HANDLE`. | none / dm (reference-only; the DM gates invalid handles) | 19 |

The mechanical replay rules in the skill apply to `ScenarioDefinition`s only,
so these rows carry no `flex`/`capture-only` value. The golden `PENDING_REPLAY`
table and the pinned flex/portable set do not change.

## Expected outcomes

Setup: allocate the ENV, set `SQL_ATTR_ODBC_VERSION` to 3, allocate the DBC,
`SQLDriverConnect` with `DSN=mock;` (`SQL_NTS`, 128-byte output), allocate one
STMT. Buffers are `wide(text)` (UTF-16LE plus NUL). Lengths below are byte
counts, per decision 1.

| Call | Condition | Return | SQLSTATE | Output |
|---|---|---|---|---|
| `SQLSetConnectAttrW` | `ACCESS_MODE`, `SQL_MODE_READ_ONLY` | `SQL_SUCCESS` | — | stored |
| `SQLGetConnectAttrW` | `ACCESS_MODE`, `BufferLength` -7 | `SQL_SUCCESS` | — | `SQLUINTEGER` 1; `BufferLength` ignored |
| `SQLSetConnectAttrW` | `CURRENT_CATALOG` `"catalog"`, `StringLength` 14 | `SQL_SUCCESS` | — | stored `"catalog"` |
| `SQLGetConnectAttrW` | after that set, `BufferLength` 32 | `SQL_SUCCESS` | — | `"catalog"`, `StringLengthPtr` 14 |
| `SQLSetConnectAttrW` | `CURRENT_CATALOG` `"数据库"`, `StringLength` 6 | `SQL_SUCCESS` | — | stored 3 units |
| `SQLGetConnectAttrW` | after that set, `BufferLength` 16 | `SQL_SUCCESS` | — | `"数据库"`, `StringLengthPtr` 6 |
| `SQLSetConnectAttrW` | `CURRENT_CATALOG` `"a😀b"`, `StringLength` 8 | `SQL_SUCCESS` | — | stored 4 units |
| `SQLGetConnectAttrW` | after that set, `BufferLength` 16 | `SQL_SUCCESS` | — | `"a😀b"`, `StringLengthPtr` 8 |
| `SQLGetConnectAttrW` | `CURRENT_CATALOG` never set | `SQL_NO_DATA` | — | nothing written |
| `SQLSetConnectAttrW` | `CURRENT_CATALOG` null `ValuePtr`, 0 | `SQL_ERROR` | `HY009` | nothing recorded |
| `SQLSetConnectAttrW` | `CURRENT_CATALOG` `"x"`, `StringLength` -5 | `SQL_ERROR` | `HY090` | nothing recorded |
| `SQLSetConnectAttrW` | `CURRENT_CATALOG` `"catalog"`, `StringLength` 3 (odd) | `SQL_ERROR` | `HY090` | nothing recorded |
| `SQLGetConnectAttrW` | `"abcdef"`, `BufferLength` 6 | `SQL_SUCCESS_WITH_INFO` | `01004` | `"ab"`, `StringLengthPtr` 12 |
| `SQLGetConnectAttrW` | `"a😀b"`, `BufferLength` 6 | `SQL_SUCCESS_WITH_INFO` | `01004` | `"a"` (pair-safe), `StringLengthPtr` 8 |
| `SQLGetConnectAttrW` | `"abc"`, `BufferLength` 8 | `SQL_SUCCESS` | — | `"abc"`, `StringLengthPtr` 6 |
| `SQLGetConnectAttrW` | `"abc"`, `BufferLength` 5 (odd) | `SQL_ERROR` | `HY090` | nothing written; `StringLengthPtr` untouched |
| `SQLGetConnectAttrW` | `"abc"`, `BufferLength` 0 | `SQL_SUCCESS` | — | no text, `StringLengthPtr` 6 |
| `SQLGetConnectAttrW` | `"abc"`, null `ValuePtr`, `BufferLength` 0 | `SQL_SUCCESS` | — | no text, `StringLengthPtr` 6 |
| `SQLSetConnectAttrW` | `ACCESS_MODE` 99 | `SQL_ERROR` | `HY024` | unchanged |
| `SQLSetConnectAttrW` | `METADATA_ID` `SQL_TRUE` | `SQL_SUCCESS` | — | stored; reads back 1 at 4 bytes |
| `SQLSetConnectAttrW` | `METADATA_ID` 2 | `SQL_ERROR` | `HY024` | unchanged |
| `SQLSetConnectAttrW` | unknown `0x7FFF` | `SQL_ERROR` | `HY092` | unchanged |
| `SQLSetConnectAttrW` | `AUTO_IPD` (read-only) | `SQL_ERROR` | `HY092` | unchanged |
| `SQLSetConnectAttrW` | `PACKET_SIZE`, connected | `SQL_ERROR` | `HY011` | unchanged |
| `SQLSetConnectAttrW` | `CURRENT_CATALOG` with a stmt result installed | `SQL_ERROR` | `24000` | unchanged |
| `SQLSetStmtAttrW` | `MAX_ROWS` 3 | `SQL_SUCCESS` | — | reads back `SQLULEN` 3 |
| `SQLGetStmtAttrW` | `MAX_ROWS`, `BufferLength` -7 | `SQL_SUCCESS` | — | `SQLULEN` 3; `BufferLength` ignored |
| `SQLSetStmtAttrW` | `QUERY_TIMEOUT` 5 | `SQL_SUCCESS` | — | reads back `SQLULEN` 5 |
| `SQLSetStmtAttrW` | `METADATA_ID` 1 | `SQL_SUCCESS` | — | stored as the statement override; reads back 1 at 4 bytes |
| `SQLSetStmtAttrW` | `METADATA_ID` 2 | `SQL_ERROR` | `HY024` | unchanged (forwarded) |
| `SQLSetStmtAttrW` | unknown `0x7FFF` | `SQL_ERROR` | `HY092` | unchanged |
| `SQLSetStmtAttrW` | `ROW_NUMBER` (read-only) | `SQL_ERROR` | `HY092` | unchanged |
| `SQLSetStmtAttrW` | `ROW_ARRAY_SIZE` 0 | `SQL_ERROR` | `HY024` | unchanged |
| `SQLSetStmtAttrW` | `ROW_ARRAY_SIZE` 2 | `SQL_SUCCESS` | — | reads back 2 |
| `SQLSetStmtAttrW` | `CURSOR_TYPE` with an open cursor | `SQL_ERROR` | `24000` | cursor untouched |
| `SQLSetStmtAttrW` | `CONCURRENCY` on a prepared statement | `SQL_ERROR` | `HY011` | prepared state untouched |
| `SQLSetConnectAttrW`/`SQLGetConnectAttrW` | freed DBC | `SQL_INVALID_HANDLE` | — | no diagnostic |
| `SQLSetStmtAttrW`/`SQLGetStmtAttrW` | null / DBC-as-STMT / freed / post-disconnect STMT | `SQL_INVALID_HANDLE` | — | no diagnostic |
| ANSI `SQLSetConnectAttr`/`SQLGetConnectAttr` | same ASCII catalog and integers | same | same | same as the W result |
| `SQLGetFunctions` | ids 1007, 1014, 1016, 1020 | `SQL_SUCCESS` | — | `SQL_TRUE`; `set_bits` 38 |
| `SQLGetConnectAttrW` | `ACCESS_MODE` after the forwarded set | `SQL_SUCCESS` | — | report has `request get_attribute` (connection scope) |
| `SQLSetConnectAttrW`/`SQLGetConnectAttrW` | a forwarded value before connect and after disconnect | `SQL_SUCCESS` | — | the per-connection store persists; no `08003` |
| `SQLSetConnectAttrW` | mock `set-attribute-fail`, host-legal `ACCESS_MODE` | `SQL_ERROR` | `MOCK_SIDECAR_SQLSTATE` | the mock's message |
| `SQLGetConnectAttrW` | mock `get-attribute-fail`, `ACCESS_MODE` | `SQL_ERROR` | `MOCK_SIDECAR_SQLSTATE` | the mock's message |
| `SQLSetConnectAttrW`/`SQLGetConnectAttrW` | the sidecar has exited | `SQL_ERROR` | `08S01` | sidecar shut down |

## Test plan

### One clearly sectioned test: `sdk/abi-tests/tests/statement.rs::wide_attributes_through_the_dll`

One test, not four. The four exports share the same `CONFIG_ENV_LOCK` +
temporary `driver.properties` + `mock_sidecar_path()` + `library()` setup, and
the ABI suite serializes on `CONFIG_ENV_LOCK`; four tests would duplicate the
setup and re-acquire the lock. The precedent is the single
`attributes_through_the_dll` (line 3573) covering all four ANSI forms.

Add to `sdk/abi-tests/exported-symbols.txt`:
`"SQLSetConnectAttrW"`, `"SQLGetConnectAttrW"`, `"SQLSetStmtAttrW"`,
`"SQLGetStmtAttrW"` beside their ANSI entries. The ABI test
(`sdk/abi-tests/tests/export_table.rs`) and `scripts/test.ps1` compare the
actual DLL export table against this shared list in both directions; there is
no `EXPORTED` array or script export array to grow. Resolve them
with the existing `SetAttrFn` (line 201) and `GetAttrFn` (line 202); no new
alias is needed. Reuse `wide` (line 974) and `diagnostic_state` (line
986).

Steps:

1. **Integer round-trip.** Set and get `ACCESS_MODE`, `LOGIN_TIMEOUT`,
   `CONNECTION_TIMEOUT`, `QUIET_MODE` pre-connect; assert values and widths.
2. **Catalog ASCII bytes.** `let buf = wide("catalog")`; pass
   `StringLength` **14** (bytes). Get with `BufferLength` 32 -> `"catalog"`,
   `StringLengthPtr` 14. (A unit reading would consume 14 units; the round-trip
   assert distinguishes the two.)
3. **Catalog non-ASCII.** `"数据库"` with 6 bytes; `"a😀b"` with 8 bytes; get
   each back exactly with the full `StringLengthPtr` (6, 8).
4. **Unset catalog.** On a fresh DBC (before any set), get ->
   `SQL_NO_DATA`; prefill the output buffer with a sentinel and assert it is
   unchanged.
5. **Null / negative.** Null `ValuePtr` -> `HY009`; non-null `"x"` with -5 ->
   `HY090`; assert the earlier catalog is unchanged.
6. **Odd length.** Non-null `"catalog"` with `StringLength` 3 -> `HY090`.
7. **Even truncation.** Set `"abcdef"` (12 bytes); get with `BufferLength` 6
   -> `SQL_SUCCESS_WITH_INFO`, `01004`, buffer `"ab\0"`, `StringLengthPtr`
   12.
8. **Pair-safe truncation.** Set `"a😀b"` (8 bytes); get with `BufferLength`
   6 -> `SQL_SUCCESS_WITH_INFO`, `01004`, buffer `"a\0"` (the high surrogate
   is dropped), `StringLengthPtr` 8.
9. **Exact fit.** Set `"abc"` (6 bytes); get with `BufferLength` 8 ->
   `SQL_SUCCESS`, `"abc"`, `StringLengthPtr` 6.
10. **Odd / zero buffer.** `BufferLength` 5 -> `HY090`, buffer untouched;
    `BufferLength` 0 -> `SQL_SUCCESS`, no text, `StringLengthPtr` 6.
11. **Null output.** `ValuePtr` null, `BufferLength` 0 -> `SQL_SUCCESS`,
    buffer absent, `StringLengthPtr` 6.
12. **Integer ignores BufferLength.** `SQLGetConnectAttrW(ACCESS_MODE, ..., -7)`
    -> `SQL_SUCCESS`, `SQLUINTEGER` 1; `SQLGetStmtAttrW(MAX_ROWS, ..., -7)`
    -> `SQL_SUCCESS`, `SQLULEN` 3.
13. **Connection policy errors and forwarding.** `HY024` (`ACCESS_MODE` 99,
    `METADATA_ID` 2), `HYC00` (a trace id), `HY092` (unknown `0x7FFF`,
    `AUTO_IPD` set); `METADATA_ID` `SQL_TRUE` and `SQL_FALSE` store and read
    back 1/0; the report has `request set_attribute`/`request get_attribute`
    for a connection round-trip. With `MOCK_SIDECAR_MODE=set-attribute-fail` and
    `get-attribute-fail`, a host-legal `ACCESS_MODE` set/get returns the mock's
    SQLSTATE and message, proving the form forwards rather than pre-checks
    (the fault-mode rows are asserted in
    `test-harness/tests/connection_attributes.rs`; the W and ANSI forms share
    the mapping path).
14. **Statement set/get and errors.** `MAX_ROWS` 3 round-trip; `ROW_ARRAY_SIZE`
    0 -> `HY024`; 2 stores and reads back 2; `QUERY_TIMEOUT` 5 stores and reads
    back 5; forwarded `METADATA_ID` 1 stores and reads back 1, 2 -> `HY024`,
    and with the connection set to 1 the statement get reports the connection
    value until a statement set overrides it; unknown -> `HY092`;
    `ROW_NUMBER` set -> `HY092`.
15. **Cursor-open gates.** `SQLExecDirect` a two-column select; then
    `SQLSetStmtAttrW(CURSOR_TYPE)` -> `24000` and
    `SQLSetConnectAttrW(CURRENT_CATALOG)` -> `24000`; `SQLNumResultCols` still
    2; `SQLCloseCursor`.
16. **Prepared gate.** `SQLPrepare`; `SQLSetStmtAttrW(CONCURRENCY)` ->
    `HY011`; `SQLSetConnectAttrW(PACKET_SIZE)` on the connected DBC ->
    `HY011`.
17. **ANSI parity.** Repeat the ASCII catalog round-trip and the integer
    attributes with `SQLSetConnectAttr`/`SQLGetConnectAttr` and compare.
18. **Function ids.** `SQLGetFunctions(dbc, 1007/1014/1016/1020, ...)` ->
    `SQL_TRUE`; optionally read the `SQL_API_ODBC3_ALL_FUNCTIONS` bitmap and
    assert the ids are set.
19. **Invalid handles.** Null -> `SQL_INVALID_HANDLE`; DBC token passed as a
    statement handle -> `SQL_INVALID_HANDLE`; freed handle ->
    `SQL_INVALID_HANDLE`; after `SQLDisconnect`, the statement forms ->
    `SQL_INVALID_HANDLE` (the DBC forms still work; post-disconnect is a
    documented host choice, not invalid). Free the live handles and remove
    `FLEX_ODBC_CONFIG`.

### Unit tests

The existing `write_wide_output_string_bytes` and `read_wide_string` tests
cover the encoding and pair-safe truncation. This slice adds the byte-to-unit
division in the Set path (`StringLength / 2`), the odd-length rejection, and
the `LOGIN_TIMEOUT`/`CONNECTION_TIMEOUT` deadline mirror in
`sdk/src/odbc/attributes.rs` (a successful forwarded set updates it; a
rejected set leaves it unchanged). Any new helper beyond this frozen spec
routes through the architect.

### ANSI tests this spec mirrors

- `test-harness/tests/connection_attributes.rs` (the host-owned
  `SQL_ATTR_CONNECTION_DEAD`/`24000`/`HY011`/handle gates, the forwarded
  connection policy and store, pre/post connect, catalog text and truncation,
  `SQL_NO_DATA` before set, the report lines, the fault modes, and the
  transport failure).
- `sdk/abi-tests/tests/connect.rs::connection_attributes_through_the_dll` (the
  ANSI connection forms through the DLL).
- `test-harness/tests/statement_attributes.rs` (defaults, read-backs,
  `01S02`, `24000`/`HY011`, error paths).
- `sdk/abi-tests/tests/statement.rs::attributes_through_the_dll`.
- `test-harness/tests/connection_get_functions.rs` (ids supported; `set_bits`
  38).

## Replay plan

- `DriverApi` methods needed: none. No baseline scenario is added for either
  scope, so `test-harness/src/lib.rs`, `function_baseline_replay.rs`,
  `SUPPORTED_CALLS`, `KNOWN_CALLS`, and `REQUIRED_SCENARIOS` are unchanged; the
  replay runner keeps driving the captured ANSI forms only.
- Replay test location and scenario filter: unchanged
  (`test-harness/tests/function_baselines.rs`, flex/portable set). The
  `replayable_scenarios_are_the_expected_set` list is unchanged.
- `PENDING_REPLAY` entries this spec adds or removes: none.
  `set_env_attr_invalid_attribute`, `connect_empty_connection_string`, and
  `diag_rec_iteration` are unchanged.
- Every scenario above is host/ABI-only ("none / portable"), so it does not
  enter the captured replay set; `wide_attr_invalid_handles` is
  `dm`/reference-only like `sql_columns_null_handle`. State: all rows are
  green in the ABI test once implemented; none is pending.
- Assertions: direct `assert_eq!` in the ABI test for return codes, values,
  lengths, and buffers; `diagnostic_state` for `HY009`, `HY090`, `HY011`,
  `24000`, `HY024`, `HYC00`, `HY092`, and `01004`. No `step_matches` changes.

## Shared-file updates (coder)

Relative to `main` at 45d3c71 (recompute if `main` moved by diffing each
count):

- `sdk/src/odbc/ffi/connection.rs`: add `SQLSetConnectAttrW` and
  `SQLGetConnectAttrW`, each under `guard_with_handle(SQL_HANDLE_DBC, ...)`.
  Prefer factoring the shared body out of the ANSI functions with a `wide`
  flag. The Set catalog branch decodes UTF-16LE with `read_wide_string` and
  byte-length conversion; the Get path passes the wide flag to
  `write_attribute_output`. No protocol change.
- `sdk/src/odbc/ffi/statement.rs`: add `SQLSetStmtAttrW` and
  `SQLGetStmtAttrW`, each under `guard_with_handle(SQL_HANDLE_STMT, ...)`.
  Factor the shared body (a `wide` flag is unused behaviorally; a shared
  helper is enough). No protocol change.
- `sdk/src/odbc/ffi/common.rs`: extend `write_attribute_output` with a `wide:
  bool` (or add `write_attribute_output_wide`). The Text branch dispatches to
  `write_wide_output_string_bytes` (byte-counted, even-only, pair-safe);
  Integer branch unchanged.
- `sdk/src/odbc/ffi/mod.rs`: add the four to the `connection`/`statement`
  re-export lists.
- `sdk/abi-tests/exported-symbols.txt`: add the four names beside their ANSI
  entries. `sdk/abi-tests/tests/export_table.rs` compares the actual DLL export
  table against this shared list in both directions, and `scripts/test.ps1`
  reads the same list; there is no `EXPORTED` array or script export array to
  grow. `exports_all_entrypoints` then covers them. Add
  `wide_attributes_through_the_dll` (one sectioned test).
- `scripts/test.ps1`: no change; it reads the shared `exported-symbols.txt`
  list and compares the actual export table in both directions.
- `docs/developer/conformance-matrix.md`: title "the 48 exports" -> "the 52 exports"
  (line 1); add four rows after the ANSI attribute rows (lines 66-69) with the
  byte-counted catalog rule, the integer widths, the `24000`/`HY011` gates,
  the error maps, and the ABI test name; extend the no-capture note (line 96
  onward) from twelve to sixteen wide entrypoints and name the four.
- `docs/handoff.md`: "48 exports" -> 52 (line 29); add the four to the surface
  list (line 34) and to both wide lists (lines 37-41); "twelve Phase 5 wide
  entrypoints" -> sixteen.
- `DEVELOPMENT.md`: the ABI test count 31 -> 32 (line 147, one combined test);
  "the 48 exports" -> 52 (line 178).
- `docs/archive/roadmap.md`: Phase 5 ledger line — add the four to the landed wide
  list and update the trailing clause: after this block the wide attribute
  forms have landed, so name the remaining reference W-list functions (e.g.
  `SQLGetCursorNameW`/`SQLSetCursorNameW`, `SQLNativeSqlW`, the descriptor
  field/rec forms, `SQLPrimaryKeysW`/`SQLForeignKeysW`, and the
  statistics/procedure/privilege catalog W forms) rather than repeating "the
  wide attribute forms remain".
- `sdk/src/odbc/functions.rs`: **no change.** The four ANSI ids are already
  `true`.
- `test-harness/tests/connection_get_functions.rs`: keep
  `assert_eq!(set_bits, 38)` (line 147). Update the comment (lines 143-144) to
  "the sixteen W symbols share ids 6, 7, 8, 11, 19, 40, 41, 45, 47, 54, 1007,
  1010, 1011, 1014, 1016, and 1020."
- `.claude/rules/odbc-behavior.md`: not part of this slice. Writes under
  `.claude/` are denied to the implementation roles; the rule-file update
  (four wide entrypoints, the character-only `SQL_ATTR_CURRENT_CATALOG` byte
  rule, and the connection pass-through split) is recorded as residual
  staleness in `docs/archive/deferred.md` (2026-12-11) and applied separately.

For the connection pass-through slice (`5-sql-connect-attr-sidecar-passthrough`,
no new proto message):

- `sdk/src/odbc/ffi/connection.rs`: the shared Set body forwards every
  non-host-owned connection id as `SetAttributeRequest` with
  `ATTRIBUTE_SCOPE_CONNECTION`, `connection_id`, `statement_id = 0`, and the
  raw `integer`/`text`/`null` value under the mirrored connection-timeout
  deadline; the shared Get body forwards and maps the reply
  (`SUCCESS`/`SUCCESS_WITH_INFO`/`NO_DATA`/failure/`HY000`/`08S01`). The
  `24000`/`HY011`/`HY092` gates, the handle gate, the catalog character ABI,
  and the deadline mirror stay.
- `test-harness/src/bin/mock_sidecar.rs`, the Rust/C#/Java sample backends and
  routers: add the per-connection attribute store and the policy table, clear it
  on `free_connect`, and route `ATTRIBUTE_SCOPE_CONNECTION` to it. The existing
  `request set_attribute`/`request get_attribute` report and the
  `set-attribute-fail`/`get-attribute-fail` modes apply to both scopes.

## Conflicts / pending

- **The length unit is bytes (resolved 2026-12-05).** The reference pages and
  `sqlucode.h` state bytes for all four W forms (decision 1 has the verbatim
  sentences). The architect's original brief said `SQLWCHAR` units; the tester
  reported the conflict and the architect confirmed bytes. All tables here use
  the byte rule.
- **Reference gap: odd `StringLength` on `SQLSetConnectAttrW`.** The page gives
  no even-length rule; this spec proposes `HY090` (decision 7). Not a capture
  conflict.
- **Null `ValuePtr` with an invalid `BufferLength`.** The reference says a null
  `ValuePtr` still reports the length; the ANSI host checks `BufferLength`
  first (`common.rs` line 105). This spec mirrors the ANSI host: a negative or
  odd `BufferLength` is `HY090` even when `ValuePtr` is null. Recorded, not
  silent.
- **`SQLGetStmtAttrW` `SQL_ATTR_ROW_NUMBER` `24000`.** The wide form inherits
  the ANSI behavior in `docs/test-specs/phase-5/sql-get-stmt-attr.md`:
  `SQL_SUCCESS` with the 1-based row while a row is positioned, otherwise
  `SQL_ERROR`/`24000`. The ANSI conformance test exercises the states; the wide
  ABI test continues to pin only the read-only set rejection.
- **No SQL Server capture exists** for any wide attribute export, and none is
  needed: the connection attributes and the statement attributes follow the
  same ADR 0012 split (host-owned or forwarded by raw identifier/value), so the
  surface is not server-derived. The capture-based replay set is unchanged; the
  forwarded policy is proved by the mock's report/fault mode in
  `sql-attributes.md`, and the connection store is per connection.
- **Only the catalog is character-valued on the connection form.** The W
  connection forms forward `text`/`null` for `SQL_ATTR_CURRENT_CATALOG` and
  `integer` for everything else; the host keeps the byte-counted application
  length and the output truncation. The forwarded values reach the sidecar as
  UTF-8/text or a zero-extended integer, so the ANSI and W forms send the same
  message for every integer attribute.
- **The statement W forms have no observable width behavior.** No accepted
  statement attribute is character-valued, so their `StringLength` /
  `BufferLength` / `StringLengthPtr` are ignored exactly as ANSI; they cannot
  produce `HY009`, `HY090`, or `01004`. Forwarded attributes carry an integer
  `value` (ADR 0012 decision 1), so the wide and ANSI forms send the same
  message.
