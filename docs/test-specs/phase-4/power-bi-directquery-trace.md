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

## Catalog reference digest

This change is simulator dispatch, not host behavior. The host semantics of
each function are specified in `docs/test-specs/phase-4/sql-tables.md`,
`sql-columns.md`, `sql-primary-keys.md`, `sql-get-type-info.md`, and
`docs/test-specs/phase-5/sql-foreign-keys-w.md` and `sql-get-diag-rec-w.md`;
the digests below are the contract for the simulator's argument extraction and
expected returns only.

### SQLTables

https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqltables-function?view=sql-server-ver17

```cpp
SQLRETURN SQLTables(
   SQLHSTMT       StatementHandle,
   SQLCHAR *      CatalogName,
   SQLSMALLINT    NameLength1,
   SQLCHAR *      SchemaName,
   SQLSMALLINT    NameLength2,
   SQLCHAR *      TableName,
   SQLSMALLINT    NameLength3,
   SQLCHAR *      TableType,
   SQLSMALLINT    NameLength4);
```

*StatementHandle* [Input] Statement handle for retrieved results.

*CatalogName* [Input] Catalog name. The *CatalogName* argument accepts search
patterns if the SQL_ODBC_VERSION environment attribute is SQL_OV_ODBC3; it does
not accept search patterns if SQL_OV_ODBC2 is set. If a driver supports
catalogs for some tables but not for others, such as when a driver retrieves
data from different DBMSs, an empty string ("") indicates those tables that do
not have catalogs.

If the SQL_ATTR_METADATA_ID statement attribute is set to SQL_TRUE,
*CatalogName* is treated as an identifier and its case is not significant. If
it is SQL_FALSE, *CatalogName* is a pattern value argument; it is treated
literally, and its case is significant.

*NameLength1* [Input] Length in characters of \**CatalogName*.

*SchemaName* [Input] String search pattern for schema names. If a driver
supports schemas for some tables but not for others, such as when the driver
retrieves data from different DBMSs, an empty string ("") indicates those
tables that do not have schemas.

*NameLength2* [Input] Length in characters of \**SchemaName*.

*TableName* [Input] String search pattern for table names.

*NameLength3* [Input] Length in characters of \**TableName*.

*TableType* [Input] List of table types to match.

Notice that the SQL_ATTR_METADATA_ID statement attribute has no effect upon the
*TableType* argument. *TableType* is a value list argument, regardless of the
setting of SQL_ATTR_METADATA_ID.

*NameLength4* [Input] Length in characters of \**TableType*.

#### Returns

SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_STILL_EXECUTING, SQL_ERROR, or
SQL_INVALID_HANDLE.

#### SQLSTATE

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01000 | General warning | Driver-specific informational message. (Function returns SQL_SUCCESS_WITH_INFO.) |
| 08S01 | Communication link failure | The communication link between the driver and the data source to which the driver was connected failed before the function completed processing. |
| 24000 | Invalid cursor state | A cursor was open on the *StatementHandle*, and **SQLFetch** or **SQLFetchScroll** had been called. This error is returned by the Driver Manager if **SQLFetch** or **SQLFetchScroll** has not returned SQL_NO_DATA and is returned by the driver if **SQLFetch** or **SQLFetchScroll** has returned SQL_NO_DATA. A cursor was open on the *StatementHandle*, but **SQLFetch** or **SQLFetchScroll** had not been called. |
| 40001 | Serialization failure | The transaction was rolled back because of a resource deadlock with another transaction. |
| 40003 | Statement completion unknown | The associated connection failed during the execution of this function, and the state of the transaction cannot be determined. |
| HY000 | General error | An error occurred for which there was no specific SQLSTATE and for which no implementation-specific SQLSTATE was defined. The error message returned by **SQLGetDiagRec** in the *\*MessageText* buffer describes the error and its cause. |
| HY001 | Memory allocation error | The driver was unable to allocate memory that is required to support execution or completion of the function. |
| HY008 | Operation canceled | Asynchronous processing was enabled for the *StatementHandle*. The function was called, and before it completed execution, **SQLCancel** or **SQLCancelHandle** was called on the *StatementHandle*. Then the function was called again on the *StatementHandle*. The function was called, and before it completed execution, **SQLCancel** or **SQLCancelHandle** was called on the *StatementHandle* from a different thread in a multithread application. |
| HY009 | Invalid use of null pointer | The SQL_ATTR_METADATA_ID statement attribute was set to SQL_TRUE, the *CatalogName* argument was a null pointer, and the SQL_CATALOG_NAME *InfoType* returns that catalog names are supported. (DM) The SQL_ATTR_METADATA_ID statement attribute was set to SQL_TRUE, and the *SchemaName* or *TableName* argument was a null pointer. |
| HY010 | Function sequence error | (DM) An asynchronously executing function was called for the connection handle that is associated with the *StatementHandle*. This asynchronous function was still executing when SQLTables was called. (DM) **SQLExecute**, **SQLExecDirect**, or **SQLMoreResults** was called for the *StatementHandle* and returned SQL_PARAM_DATA_AVAILABLE. This function was called before data was retrieved for all streamed parameters. (DM) An asynchronously executing function (not this one) was called for the *StatementHandle* and was still executing when this function was called. (DM) **SQLExecute**, **SQLExecDirect**, **SQLBulkOperations**, or **SQLSetPos** was called for the *StatementHandle* and returned SQL_NEED_DATA. This function was called before data was sent for all data-at-execution parameters or columns. |
| HY013 | Memory management error | The function call could not be processed because the underlying memory objects could not be accessed, possibly because of low memory conditions. |
| HY090 | Invalid string or buffer length | (DM) The value of one of the length arguments was less than 0 but not equal to SQL_NTS. The value of one of the name length arguments exceeded the maximum length value for the corresponding name. |
| HY117 | Connection is suspended due to unknown transaction state. Only disconnect and read-only functions are allowed. | (DM) For more information about suspended state, see **SQLEndTran**. |
| HYC00 | Optional feature not implemented | A catalog was specified, and the driver or data source does not support catalogs. A schema was specified, and the driver or data source does not support schemas. A string search pattern was specified for the catalog name, table schema, or table name, and the data source does not support search patterns for one or more of those arguments. The combination of the current settings of the SQL_ATTR_CONCURRENCY and SQL_ATTR_CURSOR_TYPE statement attributes was not supported by the driver or data source. The SQL_ATTR_USE_BOOKMARKS statement attribute was set to SQL_UB_VARIABLE, and the SQL_ATTR_CURSOR_TYPE statement attribute was set to a cursor type for which the driver does not support bookmarks. |
| HYT00 | Timeout expired | The query timeout period expired before the data source returned the requested result set. The timeout period is set through **SQLSetStmtAttr**, SQL_ATTR_QUERY_TIMEOUT. |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. The connection timeout period is set through **SQLSetConnectAttr**, SQL_ATTR_CONNECTION_TIMEOUT. |
| IM001 | Driver does not support this function | (DM) The driver associated with the *StatementHandle* does not support the function. |
| IM017 | Polling is disabled in asynchronous notification mode | Whenever the notification model is used, polling is disabled. |
| IM018 | **SQLCompleteAsync** has not been called to complete the previous asynchronous operation on this handle. | If the previous function call on the handle returns SQL_STILL_EXECUTING and if notification mode is enabled, **SQLCompleteAsync** must be called on the handle to do post-processing and complete the operation. |

#### Comments

The *SchemaName* and *TableName* arguments accept search patterns. The
*CatalogName* argument accepts search patterns if the SQL_ODBC_VERSION
environment attribute is SQL_OV_ODBC3; it does not accept search patterns if
SQL_OV_ODBC2 is set.

To support enumeration of catalogs, schemas, and table types, the following
special semantics are defined for the *CatalogName*, *SchemaName*, *TableName*,
and *TableType* arguments of **SQLTables**:

- If *CatalogName* is SQL_ALL_CATALOGS and *SchemaName* and *TableName* are
  empty strings, the result set contains a list of valid catalogs for the data
  source. (All columns except the TABLE_CAT column contain NULLs.)

If *TableType* is not an empty string, it must contain a list of comma-separated
values for the types of interest; each value can be enclosed in single quotation
marks (') or unquoted, for example, 'TABLE', 'VIEW' or TABLE, VIEW.

**SQLTables** returns the results as a standard result set, ordered by
TABLE_TYPE, TABLE_CAT, TABLE_SCHEM, and TABLE_NAME.

| Column name | Column number | Data type | Comments |
| --- | --- | --- | --- |
| TABLE_CAT (ODBC 1.0) | 1 | Varchar | Catalog name; NULL if not applicable to the data source. |
| TABLE_SCHEM (ODBC 1.0) | 2 | Varchar | Schema name; NULL if not applicable to the data source. |
| TABLE_NAME (ODBC 1.0) | 3 | Varchar | Table name. |
| TABLE_TYPE (ODBC 1.0) | 4 | Varchar | Table type name; one of the following: "TABLE", "VIEW", "SYSTEM TABLE", "GLOBAL TEMPORARY", "LOCAL TEMPORARY", "ALIAS", "SYNONYM", or a data source-specific type name. |
| REMARKS (ODBC 1.0) | 5 | Varchar | A description of the table. |

Additional columns beyond column 5 (REMARKS) can be defined by the driver.

### SQLColumns

https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlcolumns-function?view=sql-server-ver17

Returns: SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_STILL_EXECUTING, SQL_ERROR,
or SQL_INVALID_HANDLE.

*CatalogName* [Input] Catalog name. ... *CatalogName* cannot contain a string
search pattern. *SchemaName* [Input] String search pattern for schema names.
*TableName* [Input] String search pattern for table names. *ColumnName*
[Input] String search pattern for column names. An empty string ("")
indicates those tables that do not have catalogs (or schemas).

SQLSTATE entries that differ from SQLTables: HY009 names
*SchemaName*, *TableName*, or *ColumnName* as a null pointer only when
SQL_ATTR_METADATA_ID is SQL_TRUE; HYC00 covers a catalog or schema name
specified when the data source does not support catalogs or schemas and a
search pattern specified when search patterns are unsupported. All other rows
are SQLTables' rows.

The result set has 18 reference columns (TABLE_CAT through IS_NULLABLE).
Additional columns beyond column 18 can be defined by the driver.

### SQLPrimaryKeys

https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlprimarykeys-function?view=sql-server-ver17

Returns: SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_STILL_EXECUTING, SQL_ERROR,
or SQL_INVALID_HANDLE.

*CatalogName* [Input] Catalog name. ... *CatalogName* cannot contain a string
search pattern. *SchemaName* [Input] Schema name. ... *SchemaName* cannot
contain a string search pattern. *TableName* [Input] Table name. This argument
cannot be a null pointer. *TableName* cannot contain a string search pattern.

HY009: (DM) The *TableName* argument was a null pointer. ...

The result set has six reference columns (TABLE_CAT, TABLE_SCHEM, TABLE_NAME,
COLUMN_NAME, KEY_SEQ, PK_NAME). Additional columns beyond column 6 can be
defined by the driver.

### SQLForeignKeys

https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlforeignkeys-function?view=sql-server-ver17

Returns: SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_STILL_EXECUTING, SQL_ERROR,
or SQL_INVALID_HANDLE.

*PKCatalogName*, *PKSchemaName*, *PKTableName*, *FKCatalogName*,
*FKSchemaName*, *FKTableName* [Input]. Each name "cannot contain a string
search pattern." An empty string ("") denotes those tables that do not have a
catalog (or schema).

HY009: (DM) The arguments *PKTableName* and *FKTableName* were both null
pointers. ...

If \**PKTableName* contains a table name, **SQLForeignKeys** returns a result
set that contains the primary key of the specified table and all the foreign
keys that refer to it. If \**FKTableName* contains a table name,
**SQLForeignKeys** returns a result set that contains all the foreign keys in
the specified table that point to primary keys in other tables, and the primary
keys in the other tables to which they refer. If both \**PKTableName* and
\**FKTableName* contain table names, **SQLForeignKeys** returns the foreign
keys in the table specified in \**FKTableName* that refer to the primary key of
the table specified in \**PKTableName*.

The result set has 14 reference columns (PKTABLE_CAT through DEFERRABILITY).
Additional columns beyond column 14 can be defined by the driver.

### SQLGetTypeInfo

https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgettypeinfo-function?view=sql-server-ver17

Returns: SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_STILL_EXECUTING, SQL_ERROR,
or SQL_INVALID_HANDLE.

*DataType* [Input] The SQL data type. This must be one of the values in the SQL
Data Types section of Appendix D: Data Types, or a driver-specific SQL data
type. SQL_ALL_TYPES specifies that information about all data types should be
returned.

HY004 | Invalid SQL data type | The value specified for the argument *DataType*
was neither a valid ODBC SQL data type identifier nor a driver-specific data
type identifier supported by the driver.

If the *DataType* argument specifies a data type which is valid for the version
of ODBC supported by the driver, but is not supported by the driver, then it
will return an empty result set.

The result set has 19 reference columns (TYPE_NAME through INTERVAL_PRECISION).
Additional columns beyond column 19 can be defined by the driver.

### SQLGetDiagRec

https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetdiagrec-function?view=sql-server-ver17

Returns: SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_ERROR, SQL_NO_DATA, or
SQL_INVALID_HANDLE.

*HandleType* [Input] A handle type identifier ... Must be one of the following:
SQL_HANDLE_DBC, SQL_HANDLE_DBC_INFO_TOKEN, SQL_HANDLE_DESC, SQL_HANDLE_ENV,
SQL_HANDLE_STMT. *RecNumber* [Input] Indicates the status record from which the
application seeks information. Status records are numbered from 1.

**SQLGetDiagRec** does not post diagnostic records for itself. It uses the
following return values to report the outcome of its own execution:

- SQL_SUCCESS: The function successfully returned diagnostic information.
- SQL_SUCCESS_WITH_INFO: The \**MessageText* buffer was too small to hold the
  requested diagnostic message. ...
- SQL_INVALID_HANDLE: The handle indicated by *HandleType* and *Handle* was not
  a valid handle.
- SQL_ERROR: One of the following occurred: *RecNumber* was negative or 0;
  *BufferLength* was less than zero; ...
- SQL_NO_DATA: *RecNumber* was greater than the number of diagnostic records
  that existed for the handle specified in *Handle*. The function also returns
  SQL_NO_DATA for any positive *RecNumber* if there are no diagnostic records
  for *Handle*.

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

The preview/catalog threads (`68dc-3d10`, `1d78-701c`, `be4-1f34`) are not part
of this 398-step query fixture. They are extracted into the separate distilled
catalog fixture specified under **Catalog replay** below.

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
  DirectQuery 396 PASS / 1 unasserted / 0 DIFF / 0 FAIL / 2 PENDING and keeps
  the frozen `knownMissingFunctions` assertions. The unasserted step is the
  parameterized statement's trailing fetch; see **Deviations**.
- `PENDING_REPLAY` entries this spec adds or removes: none in the
  function-baseline harness; the two DM-only pooling calls stay PENDING in the
  simulator report.
- Assertions: `step_matches` for every asserted attribute step; the two pooling
  steps remain unsupervised because the Driver Manager handles them.

## Replay result

Direct replay of the checked-in fixture against the mock sidecar reports 396
PASS, 1 unasserted, 0 DIFF, 0 FAIL, and 2 PENDING (the two
`SQLSetEnvAttr(SQL_ATTR_CONNECTION_POOLING)` calls). The unasserted step is
the trailing `SQLFetch` (`349-fetch`) of the last rating-filtered
parameterized statement: its row count depends on bound values the trace does
not record, so the model reproduces the captured row counts rather than
re-evaluating the SQL. The step still executes; only its return is
unasserted. The twelve attribute calls moved from PENDING to PASS: 3
`SQLSetConnectAttrW` (`SQL_ATTR_LOGIN_TIMEOUT`) and 9 `SQLSetStmtAttrW`
(`SQL_ATTR_ROWS_FETCHED_PTR`). Every other captured return was asserted;
unlike the Import trace, this capture lost no `ENTER`/`EXIT` records.
`tools/client-simulator/tests/replay_direct.rs` asserts these counts and the
PENDING function set.

The fixture's `knownMissingFunctions` still names `SQLSetConnectAttrW` and
`SQLSetStmtAttrW` because it is frozen at extraction time; direct replay now
dispatches both. The remaining entries are the catalog probes seen in the raw
trace (`SQLColumnsW`, `SQLForeignKeysW`, `SQLPrimaryKeysW`, `SQLTablesW`,
`SQLGetTypeInfo`, `SQLGetDiagRecW`); they are on the metadata threads outside
the selected sessions and are filtered through `direct::supports_call`.
The catalog threads are now covered by the distilled catalog fixture below,
whose `knownMissingFunctions` lists none of the six catalog symbols once they
are marked `direct`.

## Catalog replay (distilled fixture)

The three preview/catalog threads are extracted into one curated,
schema-version-1 fixture. The raw capture is the source of call shapes,
argument values, and return codes; the fixture is not a raw session dump.

### Selected sessions

All three threads run in `Microsoft.Mashu`. Each owns its environment and
connection; each catalog call is a fresh
`SQLAllocHandle(SQL_HANDLE_STMT)` / `SQLFreeHandle(SQL_HANDLE_STMT)` pair.

| Session (thread id) | Raw `ENTER` calls | Fixture steps | Catalog calls kept |
|---|---|---|---|
| `68dc-3d10` | 7353 | 111 | 11 |
| `1d78-701c` | 2078 | 79 | 7 |
| `be4-1f34` | 1750 | 67 | 5 |

The fixture names each session by its thread id. The raw counts are for scale
only; the fixture counts are the contract below.

### Captured shapes

State-establishing run, per session (coalesced to distinct shapes in
first-occurrence order):

| Session | Lifecycle steps | Failed `SQLGetInfoW` | `SQLGetDiagRecW` | Total |
|---|---|---|---|---|
| `68dc-3d10` | 9 | 1 | 2 | 12 |
| `1d78-701c` | 6 | 1 | 2 | 9 |
| `be4-1f34` | 6 | 0 | 0 | 6 |

The six lifecycle steps are `SQLAllocHandle(ENV)`,
`SQLSetEnvAttr(SQL_ATTR_ODBC_VERSION)`,
`SQLSetEnvAttr(SQL_ATTR_CONNECTION_POOLING)`, `SQLAllocHandle(DBC)`,
`SQLSetConnectAttrW(SQL_ATTR_LOGIN_TIMEOUT = 103, value 15)`, and
`SQLDriverConnectW`. `68dc-3d10` allocates a second connection between its
first two `SQLTablesW` groups; its `SQLAllocHandle(DBC)`,
`SQLSetConnectAttrW(SQL_ATTR_LOGIN_TIMEOUT = 103, value 15)`, and
`SQLDriverConnectW` are kept in place (three more lifecycle steps) because the
later groups allocate their statements from that connection. Its
`SQLSetConnectAttrW(SQL_ATTR_CURRENT_CATALOG)` is dropped (character connect
attribute extraction is out of this fixture's scope; the mock ignores the
current catalog and every kept catalog call passes its catalog explicitly).
The discovery probes are dropped as capability discovery, not state
establishment: `68dc-3d10` and `1d78-701c` keep only the capture's single failed
`SQLGetInfoW(InfoType 180, SQL_ERROR/HY096)` and the two `SQLGetDiagRecW` calls
that follow it: `(SQL_HANDLE_DBC, 1)` returns `SQL_SUCCESS` with SQLSTATE
`HY096`, and `(SQL_HANDLE_DBC, 2)` returns `SQL_NO_DATA` (100). `be4-1f34`
probes only successful InfoTypes and has no diagnostic pair, so its state run is
the six lifecycle steps alone.

Every catalog call, in first-occurrence order:

| # | Session | Call (argument shape) | Result columns | Rows | First fetch |
|---|---|---|---|---|---|
| 1 | `68dc-3d10` | `SQLTablesW("%", "", "", "")` (`SQL_ALL_CATALOGS`) | 5 | 5 | `SQL_SUCCESS` |
| 2 | `68dc-3d10` | `SQLTablesW(null, null, null, "TABLE,VIEW")` | 5 | 610 | `SQL_SUCCESS` |
| 3 | `68dc-3d10` | `SQLColumnsW("flex_odbc_test", "dbo", "customers", null)` | 29 captured / 18 reference | 7 | `SQL_SUCCESS` |
| 4 | `68dc-3d10` | `SQLGetTypeInfo(SQL_ALL_TYPES)` | 20 captured / 19 reference | 37 | `SQL_SUCCESS` |
| 5 | `68dc-3d10` | `SQLPrimaryKeysW("flex_odbc_test", "dbo", "customers")` | 6 | 1 | `SQL_SUCCESS` |
| 6 | `68dc-3d10` | `SQLForeignKeysW(null, null, null, "flex_odbc_test", "dbo", "customers")` | 14 | 0 | `SQL_NO_DATA` |
| 7 | `68dc-3d10` | `SQLForeignKeysW("flex_odbc_test", "dbo", "customers", null, null, null)` | 14 | 1 | `SQL_SUCCESS` |
| 8 | `68dc-3d10` | `SQLColumnsW("flex_odbc_test", "dbo", "orders", null)` | 29 captured / 18 reference | 7 | `SQL_SUCCESS` |
| 9 | `68dc-3d10` | `SQLPrimaryKeysW("flex_odbc_test", "dbo", "orders")` | 6 | 1 | `SQL_SUCCESS` |
| 10 | `68dc-3d10` | `SQLForeignKeysW(null, null, null, "flex_odbc_test", "dbo", "orders")` | 14 | 1 | `SQL_SUCCESS` |
| 11 | `68dc-3d10` | `SQLForeignKeysW("flex_odbc_test", "dbo", "orders", null, null, null)` | 14 | 0 | `SQL_NO_DATA` |
| 12 | `1d78-701c` | `SQLColumnsW("flex_odbc_test", "dbo", "customers", null)` | 29 captured / 18 reference | 7 | `SQL_SUCCESS` |
| 13 | `1d78-701c` | `SQLGetTypeInfo(SQL_ALL_TYPES)` | 20 captured / 19 reference | 37 | `SQL_SUCCESS` |
| 14 | `1d78-701c` | `SQLPrimaryKeysW("flex_odbc_test", "dbo", "customers")` | 6 | 1 | `SQL_SUCCESS` |
| 15 | `1d78-701c` | `SQLForeignKeysW(null, null, null, "flex_odbc_test", "dbo", "customers")` | 14 | 0 | `SQL_NO_DATA` |
| 16 | `1d78-701c` | `SQLForeignKeysW("flex_odbc_test", "dbo", "customers", null, null, null)` | 14 | 1 | `SQL_SUCCESS` |
| 17 | `1d78-701c` | `SQLForeignKeysW(null, null, null, "flex_odbc_test", "dbo", "orders")` | 14 | 1 | `SQL_SUCCESS` |
| 18 | `1d78-701c` | `SQLForeignKeysW("flex_odbc_test", "dbo", "orders", null, null, null)` | 14 | 0 | `SQL_NO_DATA` |
| 19 | `be4-1f34` | `SQLColumnsW("flex_odbc_test", "dbo", "orders", null)` | 29 captured / 18 reference | 7 | `SQL_SUCCESS` |
| 20 | `be4-1f34` | `SQLGetTypeInfo(SQL_ALL_TYPES)` | 20 captured / 19 reference | 37 | `SQL_SUCCESS` |
| 21 | `be4-1f34` | `SQLPrimaryKeysW("flex_odbc_test", "dbo", "orders")` | 6 | 1 | `SQL_SUCCESS` |
| 22 | `be4-1f34` | `SQLForeignKeysW(null, null, null, "flex_odbc_test", "dbo", "orders")` | 14 | 1 | `SQL_SUCCESS` |
| 23 | `be4-1f34` | `SQLForeignKeysW("flex_odbc_test", "dbo", "orders", null, null, null)` | 14 | 0 | `SQL_NO_DATA` |

There are six catalog filter shapes in total: the `SQL_ALL_CATALOGS`
enumeration, the `TABLE,VIEW` value list, `SQLColumnsW` for each table, and
each `SQLForeignKeysW` direction for each table. Every `SQLGetTypeInfo` call
uses `SQL_ALL_TYPES` (0); no other data-type id is captured. The only
`SQLGetDiagRecW` shapes are (DBC, record 1, `SQL_SUCCESS`, `HY096`) and
(DBC, record 2, `SQL_NO_DATA`).

Result processing is a bounded representative sample, not a per-column replay.
For exactly one sample per catalog family per session (first `SQLTablesW`,
first `SQLColumnsW`, `SQLGetTypeInfo`, first `SQLPrimaryKeysW`, first
`SQLForeignKeysW`), the fixture keeps the `SQLNumResultCols` step and the
`SQLColAttributeW` probes for the FIRST result column only, plus the first
successful `SQLGetData` step for that first result column (one target) when the
capture has one. The first result column is character-valued in every family
and carries the seven common fields (`SQL_DESC_CONCISE_TYPE` 2,
`SQL_DESC_TYPE_NAME` 14, `SQL_DESC_LENGTH` 1003, `SQL_DESC_SCALE` 1006,
`SQL_DESC_NULLABLE` 1008, `SQL_DESC_NAME` 1011, `SQL_DESC_NUM_PREC_RADIX` 32)
plus `SQL_DESC_OCTET_LENGTH` 1013, eight probes per sample. Every other call of
the same family keeps only alloc-STMT, the catalog call, `SQLNumResultCols`,
one `SQLFetch` (the captured first-round return), and free-STMT. The
representative `SQLForeignKeysW` sample is the family's first call; it returns
`SQL_NO_DATA` for `68dc-3d10` and `1d78-701c`, so those samples have no
`SQLGetData` step, while `be4-1f34`'s first foreign-key call succeeds and has
one.

### Distilled fixture contract

- Path: `test-data/power-bi/direct-query/power-bi-directquery-catalog.json`.
- `schemaVersion` 1; `capturedWith` records the SQL Server driver, mode
  `direct-query`, and the three thread ids.
- Sessions are named by thread id: `68dc-3d10`, `1d78-701c`, `be4-1f34`.
- Step counts: 111, 79, 67 (total 257).
- `knownMissingFunctions` lists none of the six catalog symbols: the six are
  marked `direct` before extraction.
- Coalescing: keep the state-establishing run, then one group per distinct
  catalog call shape in first-occurrence order. Every group is one
  `SQLAllocHandle(STMT)`, the catalog call, one `SQLNumResultCols`, one
  `SQLFetch` (the captured first-round return), and one `SQLFreeHandle(STMT)`.
  The first call of each catalog family per session additionally keeps the
  first result column's `SQLColAttributeW` probes and, when that first fetch
  succeeds and the capture reads it, one `SQLGetData` for that column.
  Repeated calls, repeated rows and fetch rounds, discovery and per-statement
  probes, `SQLMoreResults`, and the query/teardown tail are dropped.
  `68dc-3d10`'s second connection (three lifecycle steps) stays between its
  first two groups (the two `SQLTablesW` calls); its
  `SQL_ATTR_CURRENT_CATALOG` set is dropped.
- Args fields (serde camelCase): `SQLTablesW` uses
  `catalogName`/`schemaName`/`tableName`/`tableType`; `SQLColumnsW` uses
  `catalogName`/`schemaName`/`tableName`/`columnName`; `SQLPrimaryKeysW` uses
  `catalogName`/`schemaName`/`tableName`; `SQLForeignKeysW` uses
  `pkCatalogName`/`pkSchemaName`/`pkTableName` and
  `fkCatalogName`/`fkSchemaName`/`fkTableName`; `SQLGetTypeInfo` uses
  `dataType` (0) and `dataTypeName` (`"SQL_ALL_TYPES"`); `SQLGetDiagRecW` uses
  the existing `handleType` (`2`) and `handle` (`"dbc"`), plus
  `recordNumber`. A null filter pointer is an omitted field; a zero-length
  filter is `""`. `column` stays numeric for `SQLColAttributeW`/`SQLGetData`.
- `SQLGetDiagRecW` expectations: `expect.returnCode` and
  `expect.sqlState` carry the capture (`0`/`HY096`; `100`/none). `expect.text`
  is documented but never compared. The replay's classification compares
  `expect.sqlState` for a `SQLGetDiagRecW` step even when the return is a
  success code.
- `SQLNumResultCols`: assert the captured count for `SQLTables` (5),
  `SQLPrimaryKeys` (6), and `SQLForeignKeys` (14). Omit
  `expect.columnCount` for the `SQLColumns` and `SQLGetTypeInfo` runs; see
  Deviations.
- Catalog `SQLGetData` steps carry the captured return code only; text and
  indicators are omitted because the values are SQL Server data. No
  SQL Server message text is asserted.

Per-group and per-session counts:

| Session | Groups | Structural | `SQLColAttributeW` | `SQLGetData` | Catalog subtotal | State | Total |
|---|---|---|---|---|---|---|---|
| `68dc-3d10` | 11 | 55 | 40 | 4 | 99 | 12 | 111 |
| `1d78-701c` | 7 | 35 | 32 | 3 | 70 | 9 | 79 |
| `be4-1f34` | 5 | 25 | 32 | 4 | 61 | 6 | 67 |

Expected replay: **254 PASS, 0 unasserted, 0 DIFF, 0 FAIL, 3 PENDING**. The
three PENDING steps are the DM-only
`SQLSetEnvAttr(SQL_ATTR_CONNECTION_POOLING)` calls, one per session.

### Mock model requirements

- Catalog/schema matching must accept the captured literal catalog
  `flex_odbc_test` and schema `dbo` for `SQLTables`, `SQLColumns`,
  `SQLPrimaryKeys`, `SQLForeignKeys`, `SQLStatistics`,
  `SQLSpecialColumns`, and the privilege functions, while a null filter stays
  unconstrained and the existing null-filter conformance results are
  unchanged. An empty filter keeps its current meaning.
- `SQLTables("%", "", "", "")` must return at least one catalog row (the
  `SQL_ALL_CATALOGS` enumeration: TABLE_CAT non-NULL, other columns NULL) so
  the kept first fetch succeeds.
- `SQLTables(null, null, null, "TABLE,VIEW")` returns the sample tables
  (`customers`, `orders`).
- `SQLColumns` exposes the capture's distinct column names and types per
  table: `customers` — `customer_id` INTEGER, `name` WVARCHAR(64), `country`
  VARCHAR(2), `created_at` TIMESTAMP(3), `credit_limit` DECIMAL(10,2),
  `active` BIT, `rating` DOUBLE; `orders` — `order_id` INTEGER,
  `customer_id` INTEGER, `revenue` DECIMAL(10,2), `order_ts` TIMESTAMP(3),
  `discount_rate` DOUBLE, `quantity` INTEGER, `paid` BIT. The existing
  `SAMPLE_COLUMNS` already mirrors this schema.
- `SQLPrimaryKeys` returns one row per sample table (`PK_customers`,
  `PK_orders`); `SQLForeignKeys` returns the `orders.customer_id →
  customers.customer_id` row for (pk `customers`, fk null) and (pk null, fk
  `orders`) and no row in the other direction.
- Every kept `SQL_SUCCESS` first fetch needs at least one mock row; every kept
  `SQL_NO_DATA` first fetch needs zero rows. The zero-row shapes are the
  foreign-key calls for `fk=customers` and `pk=orders` (68dc-3d10 records two,
  1d78-701c two, be4-1f34 one); `SQLFetch` returns `SQL_NO_DATA` for them.
- `SQLGetTypeInfo` is host-local; the mock is not involved.

### Replay plan

- Scenario manifest: add `power-bi-direct-query-catalog` →
  `direct-query/power-bi-directquery-catalog.json` in
  `test-data/power-bi/scenarios.json`.
- `Backend`/`DirectBackend`: add `tables`, `columns`, `primary_keys`,
  `foreign_keys`, `get_type_info`, and `get_diag_rec` methods forwarding to
  the existing `DriverApi` methods with `FilterArg` values built from the
  captured fields (`FilterArg::null()` for an omitted field,
  `FilterArg::explicit` for a zero-length filter).
- Direct dispatch: mark `SQLTablesW`, `SQLColumnsW`, `SQLPrimaryKeysW`,
  `SQLForeignKeysW`, `SQLGetTypeInfo`, and `SQLGetDiagRecW` `direct` in
  `sdk/abi-tests/exported-symbols.txt` (the capture uses the ANSI
  `SQLGetTypeInfo`; `SQLGetTypeInfoW` also exists and is not needed here).
  The five ANSI siblings `SQLTables`, `SQLColumns`, `SQLPrimaryKeys`,
  `SQLForeignKeys`, and `SQLGetDiagRec` are also marked `direct`, because the
  export-table test requires a dispatched wide call to cover its ANSI base.
  Wide calls replay through the ANSI export with the `W→ANSI thunk` note.
- New test: `tools/client-simulator/tests/replay_catalog.rs` loads the
  fixture, replays against the mock, and asserts the three session names and
  step counts, 0 FAIL, 0 DIFF, the PASS/PENDING counts above, the PENDING set
  `{SQLSetEnvAttr}`, that `knownMissingFunctions` lists none of the six
  catalog symbols, and a PASS outcome for each `(session, catalog function)`
  pair: `68dc-3d10` — all six; `1d78-701c` — all but `SQLTablesW`;
  `be4-1f34` — `SQLColumnsW`, `SQLPrimaryKeysW`, `SQLForeignKeysW`,
  `SQLGetTypeInfo`.
- Hermetic trace tests: extend `tools/client-simulator/tests/trace_parse.rs`
  with synthetic `Microsoft.Mashu <thread>` ENTER/EXIT blocks copied from the
  raw formats for the six functions. Assert the Args extraction above, the
  `SQLGetDiagRecW` handle/record/state, that the six functions are absent
  from `knownMissingFunctions` once marked direct, and that
  `cli::run(["extract", "--sessions", "68dc-3d10,1d78-701c", ...])` accepts
  explicit thread ids.
- `PENDING_REPLAY` entries: none in the function-baseline harness. The three
  pooling steps stay PENDING in the simulator report.

### Deviations

- The capture's `SQLNumResultCols` after `SQLColumnsW` is 29 and after
  `SQLGetTypeInfo` is 20. The reference result sets have 18 and 19 columns and
  the host implements the reference widths; the extra columns are SQL Server
  driver-specific. The fixture keeps those steps asserted on their return
  codes only; the representative sample probes only the first result column,
  which exists in both result sets. This is an explicit capture deviation, not
  a host expectation.
- Catalog row values (catalog `flex_odbc_test`, schema `dbo`, table and column
  names, five catalogs) are SQL Server data. The mock answers its own sample
  catalog; replay compares return codes and reference column counts, never
  row text.
- SQL Server diagnostic message text is not portable and is not asserted; only
  the SQLSTATE (`HY096`) and the return codes are.

### Regeneration

The raw session is the source; the distilled fixture is curated by the
coalescing rule above. Extract with explicit thread ids (the `--sessions`
value is a comma-separated list):

```powershell
cargo run -p client-simulator -- extract `
    --trace target\power-bi-only-20261211-224348.log `
    --sessions 68dc-3d10,1d78-701c,be4-1f34 --mode direct-query `
    --out test-data\power-bi\direct-query\power-bi-directquery-catalog.json
```

The checked-in fixture is the manual distillation, not the raw `extract`
output. Do not hand-edit `test-data/expected/*`; re-capture or re-extract
instead.

## Deviations

- Bound parameter values are synthesized; the trace does not print the bytes
  behind the value pointer. The mock model reproduces the captured row counts
  and the captured text values rather than recomputing rows from the
  synthesized parameters.
- Numeric `SQLGetData` values are not captured (the DM trace prints only
  character buffers and fixed values as pointers), so integer and double cells
  use the values the sample CSVs produce for the same aggregates.
- A parameterized statement's trailing fetch return is unasserted when it
  depends on bound values the trace does not record. The step stays in the
  fixture and still executes; the executions and the non-tail steps stay
  asserted. `349-fetch` is the one such step in this fixture.
- The catalog/preview sessions are not part of this query fixture. Their
  distilled fixture and deviations are in **Catalog replay** above.
