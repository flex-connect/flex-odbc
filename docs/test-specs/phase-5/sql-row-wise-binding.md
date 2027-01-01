# Row-wise binding and bind offsets (Phase 5)

Reference-derived, **no SQL Server capture**. The queue record for
`5-row-wise-binding` mandates "Reference-derived; no SQL Server capture", so
this spec adds no `ScenarioDefinition`, no `REQUIRED_SCENARIOS` entry, and no
`test-data/expected/*` change. The fixture commit is this document; the coder
adds the ABI and unit tests with the implementation.

This is not a new entrypoint. It completes the behavior behind the existing
`SQLSetStmtAttr`/`SQLGetStmtAttr` (ANSI and `...W`) and `SQLFetch` exports.

## Reference

- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlbindcol-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlsetstmtattr-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetstmtattr-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlsetdescfield-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetdescfield-function?view=sql-server-ver17

## Reference digest

Verbatim from the pages above. Do not paraphrase. Markdown escapes for
underscores/asterisks are rendered away.

### SQLBindCol

#### Returns

SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_ERROR, or SQL_INVALID_HANDLE.

#### SQLSTATE

When **SQLBindCol** returns SQL_ERROR or SQL_SUCCESS_WITH_INFO, an associated
SQLSTATE value can be obtained by calling **SQLGetDiagRec** with a *HandleType*
of SQL_HANDLE_STMT and a *Handle* of *StatementHandle*. The following table
lists the SQLSTATE values typically returned by **SQLBindCol** and explains
each one in the context of this function; the notation "(DM)" precedes the
descriptions of SQLSTATEs returned by the Driver Manager. The return code
associated with each SQLSTATE value is SQL_ERROR, unless noted otherwise.

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01000 | General warning | Driver-specific informational message. (Function returns SQL_SUCCESS_WITH_INFO.) |
| 07006 | Restricted data type attribute violation | (DM) The *ColumnNumber* argument was 0, and the *TargetType* argument was not SQL_C_BOOKMARK or SQL_C_VARBOOKMARK. |
| 07009 | Invalid descriptor index | The value specified for the argument *ColumnNumber* exceeded the maximum number of columns in the result set. |
| HY000 | General error | An error occurred for which there was no specific SQLSTATE and for which no implementation-specific SQLSTATE was defined. The error message returned by **SQLGetDiagRec** in the *\*MessageText* buffer describes the error and its cause. |
| HY001 | Memory allocation error | The driver was unable to allocate memory that is required to support execution or completion of the function. |
| HY003 | Invalid application buffer type | The argument *TargetType* was neither a valid data type nor SQL_C_DEFAULT. |
| HY010 | Function sequence error | (DM) An asynchronously executing function was called for the connection handle that is associated with the *StatementHandle*. This asynchronous function was still executing when **SQLBindCol** was called. (DM) **SQLExecute**, **SQLExecDirect**, or **SQLMoreResults** was called for the *StatementHandle* and returned SQL_PARAM_DATA_AVAILABLE. This function was called before data was retrieved for all streamed parameters. (DM) An asynchronously executing function was called for the *StatementHandle* and was still executing when this function was called. (DM) **SQLExecute**, **SQLExecDirect**, **SQLBulkOperations**, or **SQLSetPos** was called for the *StatementHandle* and returned SQL_NEED_DATA. This function was called before data was sent for all data-at-execution parameters or columns. |
| HY013 | Memory management error | The function call could not be processed because the underlying memory objects could not be accessed, possibly because of low memory conditions. |
| HY090 | Invalid string or buffer length | (DM) The value specified for the argument *BufferLength* was less than 0. (DM) The driver was an ODBC 2.*x* driver, the *ColumnNumber* argument was set to 0, and the value specified for the argument *BufferLength* was not equal to 4. |
| HY117 | Connection is suspended due to unknown transaction state. Only disconnect and read-only functions are allowed. | (DM) For more information about suspended state, see [SQLEndTran Function](sqlendtran-function). |
| HYC00 | Optional feature not implemented | The driver or data source does not support the conversion specified by the combination of the *TargetType* argument and the driver-specific SQL data type of the corresponding column. The argument *ColumnNumber* was 0 and the driver does not support bookmarks. The driver supports only ODBC 2.*x* and the argument *TargetType* was one of the following: SQL_C_NUMERIC SQL_C_SBIGINT SQL_C_UBIGINT and any of the interval C data types listed in [C Data Types](../appendixes/c-data-types) in Appendix D: Data Types. The driver only supports ODBC versions prior to 3.50, and the argument *TargetType* was SQL_C_GUID. |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. The connection timeout period is set through **SQLSetConnectAttr**, SQL_ATTR_CONNECTION_TIMEOUT. |
| IM001 | Driver does not support this function | (DM) The driver associated with the *StatementHandle* does not support the function. |

#### Arguments (binding rules)

*TargetValuePtr* [Deferred Input/Output] Pointer to the data buffer to bind to
the column. **SQLFetch** and **SQLFetchScroll** return data in this buffer.

If *TargetValuePtr* is a null pointer, the driver unbinds the data buffer for
the column. An application can unbind all columns by calling **SQLFreeStmt**
with the SQL_UNBIND option. An application can unbind the data buffer for a
column but still have a length/indicator buffer bound for the column, if the
*TargetValuePtr* argument in the call to **SQLBindCol** is a null pointer but
the *StrLen_or_IndPtr* argument is a valid value.

*BufferLength* [Input] Length of the \**TargetValuePtr* buffer in bytes.

*StrLen_or_IndPtr* [Deferred Input/Output] Pointer to the length/indicator
buffer to bind to the column. **SQLFetch** and **SQLFetchScroll** return a
value in this buffer.

If *StrLen_or_IndPtr* is a null pointer, no length or indicator value is used.
This is an error when fetching data and the data is NULL.

#### Binding Offsets

A binding offset is a value that is added to the addresses of the data and
length/indicator buffers (as specified in the *TargetValuePtr* and
*StrLen_or_IndPtr* argument) before they are dereferenced. When offsets are
used, the bindings are a "template" of how the application's buffers are laid
out, and the application can move this "template" to different areas of memory
by changing the offset. Because the same offset is added to each address in
each binding, the relative offsets between buffers for different columns must
be the same within each set of buffers. This is always true when row-wise
binding is used; the application must carefully lay out its buffers for this
to be true when column-wise binding is used.

Using a binding offset has basically the same effect as rebinding a column by
calling **SQLBindCol**. The difference is that a new call to **SQLBindCol**
specifies new addresses for the data buffer and length/indicator buffer,
whereas use of a binding offset does not change the addresses but just adds an
offset to them. The application can specify a new offset whenever it wants, and
this offset is always added to the originally bound addresses. In particular,
if the offset is set to 0 or if the statement attribute is set to a null
pointer, the driver uses the originally bound addresses.

To specify a binding offset, the application sets the
SQL_ATTR_ROW_BIND_OFFSET_PTR statement attribute to the address of an
SQLINTEGER buffer. Before the application calls a function that uses bindings,
it puts an offset in bytes in this buffer. To determine the address of the
buffer to use, the driver adds the offset to the address in the binding. The
sum of the address and the offset must be a valid address, but the address to
which the offset is added does not have to be valid. For more information about
how binding offsets are used, see "Buffer Addresses," later in this section.

#### Binding Arrays

If the rowset size (the value of the SQL_ATTR_ROW_ARRAY_SIZE statement
attribute) is greater than 1, the application binds arrays of buffers instead
of single buffers.

The application can bind arrays in two ways:

- Bind an array to each column. This is referred to as *column-wise binding*
  because each data structure (array) contains data for a single column.
- Define a structure to hold the data for a whole row and bind an array of
  these structures. This is referred to as *row-wise binding* because each data
  structure contains the data for a single row.

Each array of buffers must have at least as many elements as the size of the
rowset.

#### Column-Wise Binding

In column-wise binding, the application binds separate data and
length/indicator arrays to each column.

To use column-wise binding, the application first sets the
SQL_ATTR_ROW_BIND_TYPE statement attribute to SQL_BIND_BY_COLUMN. (This is the
default.) For each column to be bound, the application performs the following
steps:

1. Allocates a data buffer array.
2. Allocates an array of length/indicator buffers.
3. Calls **SQLBindCol** with the following arguments:

    - *TargetType* is the type of a single element in the data buffer array.
    - *TargetValuePtr* is the address of the data buffer array.
    - *BufferLength* is the size of a single element in the data buffer array.
      The *BufferLength* argument is ignored when the data is fixed-length data.
    - *StrLen_or_IndPtr* is the address of the length/indicator array.

#### Row-Wise Binding

In row-wise binding, the application defines a structure that contains data
and length/indicator buffers for each column to be bound.

To use row-wise binding, the application performs the following steps:

1. Defines a structure to hold a single row of data (including both data and
   length/indicator buffers) and allocates an array of these structures.
2. Sets the SQL_ATTR_ROW_BIND_TYPE statement attribute to the size of the
   structure that contains a single row of data or to the size of an instance
   of a buffer into which the results columns will be bound. The length must
   include space for all the bound columns, and any padding of the structure or
   buffer, to make sure that when the address of a bound column is incremented
   with the specified length, the result will point to the beginning of the
   same column in the next row. When using the *sizeof* operator in ANSI C,
   this behavior is guaranteed.
3. Calls **SQLBindCol** with the following arguments for each column to be
   bound:

    - *TargetType* is the type of the data buffer member to be bound to the column.
    - *TargetValuePtr* is the address of the data buffer member in the first
      array element.
    - *BufferLength* is the size of the data buffer member.
    - *StrLen_or_IndPtr* is the address of the length/indicator member to be
      bound.

#### Buffer Addresses

The *buffer address* is the actual address of the data or length/indicator
buffer. The driver calculates the buffer address just before it writes to the
buffers (such as during fetch time). It is calculated from the following
formula, which uses the addresses specified in the *TargetValuePtr* and
*StrLen_or_IndPtr* arguments, the binding offset, and the row number:

*Bound Address* + *Binding Offset* + ((*Row Number* - 1) x *Element Size*)

where the formula's variables are defined as described in the following table.

| Variable | Description |
| --- | --- |
| *Bound Address* | For data buffers, the address specified with the *TargetValuePtr* argument in **SQLBindCol**. For length/indicator buffers, the address specified with the *StrLen_or_IndPtr* argument in **SQLBindCol**. For more information, see "Additional Comments" in the "Descriptors and SQLBindCol" section. If the bound address is 0, no data value is returned, even if the address as calculated by the previous formula is nonzero. |
| *Binding Offset* | If row-wise binding is used, the value stored at the address specified with the SQL_ATTR_ROW_BIND_OFFSET_PTR statement attribute. If column-wise binding is used or if the value of the SQL_ATTR_ROW_BIND_OFFSET_PTR statement attribute is a null pointer, *Binding Offset* is 0. |
| *Row Number* | The 1-based number of the row in the rowset. For single-row fetches, which are the default, this is 1. |
| *Element Size* | The size of an element in the bound array. If column-wise binding is used, this is **sizeof(SQLINTEGER)** for length/indicator buffers. For data buffers, it is the value of the *BufferLength* argument in **SQLBindCol** if the data type is variable length, and the size of the data type if the data type is fixed length. If row-wise binding is used, this is the value of the SQL_ATTR_ROW_BIND_TYPE statement attribute for both data and length/indicator buffers. |

### SQLSetStmtAttr

#### Arguments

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

SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_ERROR, or SQL_INVALID_HANDLE.

#### SQLSTATE

When **SQLSetStmtAttr** returns SQL_ERROR or SQL_SUCCESS_WITH_INFO, an
associated SQLSTATE value may be obtained by calling **SQLGetDiagRec** with a
*HandleType* of SQL_HANDLE_STMT and a *Handle* of *StatementHandle*. The
following table lists the SQLSTATE values commonly returned by
**SQLSetStmtAttr** and explains each one in the context of this function; the
notation "(DM)" precedes the descriptions of SQLSTATEs returned by the Driver
Manager. The return code associated with each SQLSTATE value is SQL_ERROR,
unless noted otherwise.

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01000 | General warning | Driver-specific informational message. (Function returns SQL_SUCCESS_WITH_INFO.) |
| 01S02 | Option value changed | The driver did not support the value specified in *ValuePtr*, or the value specified in *ValuePtr* was invalid because of implementation working conditions, so the driver substituted a similar value. (**SQLGetStmtAttr** can be called to determine the temporarily substituted value.) The substitute value is valid for the *StatementHandle* until the cursor is closed, at which point the statement attribute reverts to its previous value. The statement attributes that can be changed are: SQL_ATTR_CONCURRENCY SQL_ATTR_CURSOR_TYPE SQL_ATTR_KEYSET_SIZE SQL_ATTR_MAX_LENGTH SQL_ATTR_MAX_ROWS SQL_ATTR_QUERY_TIMEOUT SQL_ATTR_ROW_ARRAY_SIZE SQL_ATTR_SIMULATE_CURSOR (Function returns SQL_SUCCESS_WITH_INFO.) |
| 08S01 | Communication link failure | The communication link between the driver and the data source to which the driver was connected failed before the function completed processing. |
| 24000 | Invalid cursor state | The *Attribute* was SQL_ATTR_CONCURRENCY, SQL_ATTR_CURSOR_TYPE, SQL_ATTR_SIMULATE_CURSOR, or SQL_ATTR_USE_BOOKMARKS, and the cursor was open. |
| HY000 | General error | An error occurred for which there was no specific SQLSTATE and for which no implementation-specific SQLSTATE was defined. The error message returned by **SQLGetDiagRec** in the *\*MessageText* buffer describes the error and its cause. |
| HY001 | Memory allocation error | The driver was unable to allocate memory required to support execution or completion of the function. |
| HY009 | Invalid use of null pointer | The *Attribute* argument identified a statement attribute that required a string attribute, and the *ValuePtr* argument was a null pointer. |
| HY010 | Function sequence error | (DM) An asynchronously executing function was called for the connection handle that is associated with the *StatementHandle*. This asynchronous function was still executing when the **SQLSetStmtAttr** function was called. (DM) **SQLExecute**, **SQLExecDirect**, or **SQLMoreResults** was called for the *StatementHandle* and returned SQL_PARAM_DATA_AVAILABLE. This function was called before data was retrieved for all streamed parameters. (DM) An asynchronously executing function was called for the *StatementHandle* and was still executing when this function was called. (DM) **SQLExecute**, **SQLExecDirect**, **SQLBulkOperations**, or **SQLSetPos** was called for the *StatementHandle* and returned SQL_NEED_DATA. This function was called before data was sent for all data-at-execution parameters or columns. |
| HY011 | Attribute cannot be set now | The *Attribute* was SQL_ATTR_CONCURRENCY, SQL_ATTR_CURSOR_TYPE, SQL_ATTR_SIMULATE_CURSOR, or SQL_ATTR_USE_BOOKMARKS, and the statement was prepared. |
| HY013 | Memory management error | The function call could not be processed because the underlying memory objects could not be accessed, possibly because of low memory conditions. |
| HY017 | Invalid use of an automatically allocated descriptor handle | (DM) The *Attribute* argument was SQL_ATTR_IMP_ROW_DESC or SQL_ATTR_IMP_PARAM_DESC. (DM) The *Attribute* argument was SQL_ATTR_APP_ROW_DESC or SQL_ATTR_APP_PARAM_DESC, and the value in *ValuePtr* was an implicitly allocated descriptor handle other than the handle originally allocated for the ARD or APD. |
| HY024 | Invalid attribute value | Given the specified *Attribute* value, an invalid value was specified in *ValuePtr*. (The Driver Manager returns this SQLSTATE only for connection and statement attributes that accept a discrete set of values, such as SQL_ATTR_ACCESS_MODE or SQL_ATTR_ASYNC_ENABLE. For all other connection and statement attributes, the driver must verify the value specified in *ValuePtr*.) The *Attribute* argument was SQL_ATTR_APP_ROW_DESC or SQL_ATTR_APP_PARAM_DESC, and *ValuePtr* was an explicitly allocated descriptor handle that is not on the same connection as the *StatementHandle* argument. |
| HY090 | Invalid string or buffer length | (DM) *\*ValuePtr* is a character string, and the *StringLength* argument was less than 0 but was not SQL_NTS. |
| HY092 | Invalid attribute/option identifier | (DM) The value specified for the argument *Attribute* was not valid for the version of ODBC supported by the driver. (DM) The value specified for the argument *Attribute* was a read-only attribute. |
| HY117 | Connection is suspended due to unknown transaction state. Only disconnect and read-only functions are allowed. | (DM) For more information about suspended state, see [SQLEndTran Function](sqlendtran-function). |
| HYC00 | Optional feature not implemented | The value specified for the argument *Attribute* was a valid ODBC statement attribute for the version of ODBC supported by the driver but was not supported by the driver. The *Attribute* argument was SQL_ATTR_ASYNC_ENABLE, and a call to **SQLGetInfo** with an *InfoType* of SQL_ASYNC_MODE returns SQL_AM_CONNECTION. The *Attribute* argument was SQL_ATTR_ENABLE_AUTO_IPD, and the value of the connection attribute SQL_ATTR_AUTO_IPD was SQL_FALSE. |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. The connection timeout period is set through **SQLSetConnectAttr**, SQL_ATTR_CONNECTION_TIMEOUT. |
| IM001 | Driver does not support this function | (DM) The driver associated with the *StatementHandle* does not support the function. |
| S1118 | Driver does not support asynchronous notification | If calling **SQLSetStmtAttr** to set SQL_ATTR_ASYNC_STMT_EVENT; asynchronous notification is not supported by the driver. |

#### Attribute table (applicable rows)

| Statement attribute | Attribute table mapping |
| --- | --- |
| SQL_ATTR_PARAM_BIND_OFFSET_PTR (ODBC 3.0) | An SQLULEN \* value that points to an offset added to pointers to change binding of dynamic parameters. If this field is non-null, the driver dereferences the pointer, adds the dereferenced value to each of the deferred fields in the descriptor record (SQL_DESC_DATA_PTR, SQL_DESC_INDICATOR_PTR, and SQL_DESC_OCTET_LENGTH_PTR), and uses the new pointer values when binding. It is set to null by default. The bind offset is always added directly to the SQL_DESC_DATA_PTR, SQL_DESC_INDICATOR_PTR, and SQL_DESC_OCTET_LENGTH_PTR fields. If the offset is changed to a different value, the new value is still added directly to the value in the descriptor field. The new offset is not added to the field value plus any earlier offsets. For more information, see [Parameter Binding Offsets](../develop-app/parameter-binding-offsets). Setting this statement attribute sets the SQL_DESC_BIND_OFFSET_PTR field in the APD header. |
| SQL_ATTR_PARAM_BIND_TYPE (ODBC 3.0) | An SQLULEN value that indicates the binding orientation to be used for dynamic parameters. This field is set to SQL_PARAM_BIND_BY_COLUMN (the default) to select column-wise binding. To select row-wise binding, this field is set to the length of the structure or an instance of a buffer that will be bound to a set of dynamic parameters. This length must include space for all of the bound parameters and any padding of the structure or buffer to ensure that when the address of a bound parameter is incremented with the specified length, the result will point to the beginning of the same parameter in the next set of parameters. When using the *sizeof* operator in ANSI C, this behavior is guaranteed. For more information, see [Binding Arrays of Parameters](../develop-app/binding-arrays-of-parameters). Setting this statement attribute sets the SQL_DESC_BIND_TYPE field in the APD header. |
| SQL_ATTR_ROW_ARRAY_SIZE (ODBC 3.0) | An SQLULEN value that specifies the number of rows returned by each call to **SQLFetch** or **SQLFetchScroll**. It is also the number of rows in a bookmark array used in a bulk bookmark operation in **SQLBulkOperations**. The default value is 1. If the specified rowset size exceeds the maximum rowset size supported by the data source, the driver substitutes that value and returns SQLSTATE 01S02 (Option value changed). For more information, see [Rowset Size](../develop-app/rowset-size). Setting this statement attribute sets the SQL_DESC_ARRAY_SIZE field in the ARD header. |
| SQL_ATTR_ROW_BIND_OFFSET_PTR (ODBC 3.0) | An SQLULEN \* value that points to an offset added to pointers to change binding of column data. If this field is non-null, the driver dereferences the pointer, adds the dereferenced value to each of the deferred fields in the descriptor record (SQL_DESC_DATA_PTR, SQL_DESC_INDICATOR_PTR, and SQL_DESC_OCTET_LENGTH_PTR), and uses the new pointer values when binding. It is set to null by default. Setting this statement attribute sets the SQL_DESC_BIND_OFFSET_PTR field in the ARD header. |
| SQL_ATTR_ROW_BIND_TYPE (ODBC 1.0) | An SQLULEN value that sets the binding orientation to be used when **SQLFetch** or **SQLFetchScroll** is called on the associated statement. Column-wise binding is selected by setting the value to SQL_BIND_BY_COLUMN. Row-wise binding is selected by setting the value to the length of a structure or an instance of a buffer into which result columns will be bound. If a length is specified, it must include space for all of the bound columns and any padding of the structure or buffer to ensure that when the address of a bound column is incremented with the specified length, the result will point to the beginning of the same column in the next row. When using the **sizeof** operator with structures or unions in ANSI C, this behavior is guaranteed. Column-wise binding is the default binding orientation for **SQLFetch** and **SQLFetchScroll**. For more information, see [Binding Columns for Use with Block Cursors](../develop-app/binding-columns-for-use-with-block-cursors). Setting this statement attribute sets the SQL_DESC_BIND_TYPE field in the ARD header. |

Mapping rows:

| Statement attribute | Descriptor header field | Descriptor |
| --- | --- | --- |
| SQL_ATTR_PARAM_BIND_OFFSET_PTR | SQL_DESC_BIND_OFFSET_PTR | APD |
| SQL_ATTR_PARAM_BIND_TYPE | SQL_DESC_BIND_TYPE | APD |
| SQL_ATTR_ROW_ARRAY_SIZE | SQL_DESC_ARRAY_SIZE | ARD |
| SQL_ATTR_ROW_BIND_OFFSET_PTR | SQL_DESC_BIND_OFFSET_PTR | ARD |
| SQL_ATTR_ROW_BIND_TYPE | SQL_DESC_BIND_TYPE | ARD |

### SQLGetStmtAttr

#### Arguments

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

SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_ERROR, or SQL_INVALID_HANDLE.

#### SQLSTATE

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

#### Comments (applicable rules)

A call to **SQLGetStmtAttr** returns in *\*ValuePtr* the value of the statement
attribute specified in *Attribute*. That value can either be a SQLULEN value or
a null-terminated character string. If the value is a SQLULEN value, some
drivers may only write the lower 32-bit or 16-bit of a buffer and leave the
higher-order bit unchanged. Therefore, applications should use a buffer of
SQLULEN and initialize the value to 0 before calling this function. Also, the
*BufferLength* and *StringLengthPtr* arguments are not used. If the value is a
null-terminated string, the application specifies the maximum length of that
string in the *BufferLength* argument, and the driver returns the length of
that string in the *\*StringLengthPtr* buffer.

### SQLSetDescField

#### Arguments (applicable rules)

*RecNumber* [Input] Indicates the descriptor record containing the field that
the application seeks to set. Descriptor records are numbered from 0, with
record number 0 being the bookmark record. The *RecNumber* argument is ignored
for header fields.

*ValuePtr* [Input] Pointer to a buffer containing the descriptor information, or
an integer value. The data type depends on the value of *FieldIdentifier*. If
*ValuePtr* is an integer value, it may be considered as 8 bytes (SQLLEN), 4
bytes (SQLINTEGER) or 2 bytes (SQLSMALLINT), depending on the value of the
*FieldIdentifier* argument.

*BufferLength* [Input] If *FieldIdentifier* is an ODBC-defined field and
*ValuePtr* points to a character string or a binary buffer, this argument
should be the length of \**ValuePtr*. For character string data, this argument
should contain the number of bytes in the string.

If *FieldIdentifier* is an ODBC-defined field and *ValuePtr* is an integer,
*BufferLength* is ignored.

#### Returns

SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_ERROR, or SQL_INVALID_HANDLE.

#### SQLSTATE

When **SQLSetDescField** returns SQL_ERROR or SQL_SUCCESS_WITH_INFO, an
associated SQLSTATE value can be obtained by calling **SQLGetDiagRec** with a
*HandleType* of SQL_HANDLE_DESC and a *Handle* of *DescriptorHandle*. The
following table lists the SQLSTATE values commonly returned by
**SQLSetDescField** and explains each one in the context of this function; the
notation "(DM)" precedes the descriptions of SQLSTATEs returned by the Driver
Manager. The return code associated with each SQLSTATE value is SQL_ERROR,
unless noted otherwise.

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01000 | General warning | Driver-specific informational message. (Function returns SQL_SUCCESS_WITH_INFO.) |
| 01S02 | Option value changed | The driver did not support the value specified in *\*ValuePtr* (if *ValuePtr* was a pointer) or the value in *ValuePtr* (if *ValuePtr* was an integer value), or *\*ValuePtr* was invalid because of implementation working conditions, so the driver substituted a similar value. (Function returns SQL_SUCCESS_WITH_INFO.) |
| 07009 | Invalid descriptor index | The *FieldIdentifier* argument was a record field, the *RecNumber* argument was 0, and the *DescriptorHandle* argument referred to an IPD handle. The *RecNumber* argument was less than 0, and the *DescriptorHandle* argument referred to an ARD or an APD. The *RecNumber* argument was greater than the maximum number of columns or parameters that the data source can support, and the *DescriptorHandle* argument referred to an APD or ARD. (DM) The *FieldIdentifier* argument was SQL_DESC_COUNT, and *\*ValuePtr* argument was less than 0. The *RecNumber* argument was equal to 0, and the *DescriptorHandle* argument referred to an implicitly allocated APD. (This error does not occur with an explicitly allocated application descriptor, because it is not known whether an explicitly allocated application descriptor is an APD or ARD until execute time.) |
| 08S01 | Communication link failure | The communication link between the driver and the data source to which the driver was connected failed before the function completed processing. |
| 22001 | String data, right truncated | The *FieldIdentifier* argument was SQL_DESC_NAME, and the *BufferLength* argument was a value larger than SQL_MAX_IDENTIFIER_LEN. |
| HY000 | General error | An error occurred for which there was no specific SQLSTATE and for which no implementation-specific SQLSTATE was defined. The error message returned by **SQLGetDiagRec** in the *\*MessageText* buffer describes the error and its cause. |
| HY001 | Memory allocation error | The driver was unable to allocate memory required to support execution or completion of the function. |
| HY010 | Function sequence error | (DM) The *DescriptorHandle* was associated with a *StatementHandle* for which an asynchronously executing function (not this one) was called and was still executing when this function was called. (DM) **SQLExecute**, **SQLExecDirect**, **SQLBulkOperations**, or **SQLSetPos** was called for the *StatementHandle* with which the *DescriptorHandle* was associated and returned SQL_NEED_DATA. This function was called before data was sent for all data-at-execution parameters or columns. (DM) An asynchronously executing function was called for the connection handle that is associated with the *DescriptorHandle*. This asynchronous function was still executing when the **SQLSetDescField** function was called. (DM) **SQLExecute**, **SQLExecDirect**, or **SQLMoreResults** was called for one of the statement handles associated with the *DescriptorHandle* and returned SQL_PARAM_DATA_AVAILABLE. This function was called before data was retrieved for all streamed parameters. |
| HY013 | Memory management error | The function call could not be processed because the underlying memory objects could not be accessed, possibly because of low memory conditions. |
| HY016 | Cannot modify an implementation row descriptor | The *DescriptorHandle* argument was associated with an IRD, and the *FieldIdentifier* argument was not SQL_DESC_ARRAY_STATUS_PTR or SQL_DESC_ROWS_PROCESSED_PTR. |
| HY021 | Inconsistent descriptor information | The SQL_DESC_TYPE and SQL_DESC_DATETIME_INTERVAL_CODE fields do not form a valid ODBC SQL type or a valid driver-specific SQL type (for IPDs) or a valid ODBC C type (for APDs or ARDs). Descriptor information checked during a consistency check was not consistent. (See "Consistency Check" in **SQLSetDescRec**.) |
| HY090 | Invalid string or buffer length | (DM) *\*ValuePtr* is a character string, and *BufferLength* was less than zero but was not equal to SQL_NTS. (DM) The driver was an ODBC 2.*x* driver, the descriptor was an ARD, the *ColumnNumber* argument was set to 0, and the value specified for the argument *BufferLength* was not equal to 4. |
| HY091 | Invalid descriptor field identifier | The value specified for the *FieldIdentifier* argument was not an ODBC-defined field and was not an implementation-defined value. The *FieldIdentifier* argument was invalid for the *DescriptorHandle* argument. The *FieldIdentifier* argument was a read-only, ODBC-defined field. |
| HY092 | Invalid attribute/option identifier | The value in *\*ValuePtr* was not valid for the *FieldIdentifier* argument. The *FieldIdentifier* argument was SQL_DESC_UNNAMED, and *ValuePtr* was SQL_NAMED. |
| HY105 | Invalid parameter type | (DM) The value specified for the SQL_DESC_PARAMETER_TYPE field was invalid. (For more information, see the "*InputOutputType* Argument" section in **SQLBindParameter**.) |
| HY117 | Connection is suspended due to unknown transaction state. Only disconnect and read-only functions are allowed. | (DM) For more information about suspended state, see [What's New in ODBC 3.8](../what-s-new-in-odbc-3-8). |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. The connection timeout period is set through **SQLSetConnectAttr**, SQL_ATTR_CONNECTION_TIMEOUT. |
| IM001 | Driver does not support this function | (DM) The driver associated with the *DescriptorHandle* does not support the function. |

#### Header field table (applicable rows)

| Header field | Type | Applicability | Default |
| --- | --- | --- | --- |
| SQL_DESC_BIND_OFFSET_PTR | SQLLEN\* | ARD: R/W APD: R/W IRD: Unused IPD: Unused | ARD: Null ptr APD: Null ptr IRD: Unused IPD: Unused |
| SQL_DESC_BIND_TYPE | SQLINTEGER | ARD: R/W APD: R/W IRD: Unused IPD: Unused | ARD: SQL_BIND_BY_COLUMN APD: SQL_BIND_BY_COLUMN IRD: Unused IPD: Unused |

#### Header field descriptions

**SQL_DESC_BIND_OFFSET_PTR [Application descriptors]** This SQLLEN \* header
field points to the binding offset. It is set to a null pointer by default. If
this field is not a null pointer, the driver dereferences the pointer and adds
the dereferenced value to each of the deferred fields that has a non-null value
in the descriptor record (SQL_DESC_DATA_PTR, SQL_DESC_INDICATOR_PTR, and
SQL_DESC_OCTET_LENGTH_PTR) at fetch time and uses the new pointer values when
binding.

The binding offset is always added directly to the values in the
SQL_DESC_DATA_PTR, SQL_DESC_INDICATOR_PTR, and SQL_DESC_OCTET_LENGTH_PTR fields.
If the offset is changed to a different value, the new value is still added
directly to the value in each descriptor field. The new offset is not added to
the field value plus any earlier offset.

This field is a *deferred field*: It is not used at the time it is set but is
used at a later time by the driver when it needs to determine addresses for
data buffers.

This field in the ARD can also be set by calling **SQLSetStmtAttr** with the
SQL_ATTR_ROW_BIND_OFFSET_PTR attribute. This field in the ARD can also be set
by calling **SQLSetStmtAttr** with the SQL_ATTR_PARAM_BIND_OFFSET_PTR
attribute.

**SQL_DESC_BIND_TYPE [Application descriptors]** This SQLUINTEGER header field
sets the binding orientation to be used for binding either columns or
parameters.

In ARDs, this field specifies the binding orientation when **SQLFetchScroll**
or **SQLFetch** is called on the associated statement handle.

To select column-wise binding for columns, this field is set to
SQL_BIND_BY_COLUMN (the default).

This field in the ARD can also be set by calling **SQLSetStmtAttr** with the
SQL_ATTR_ROW_BIND_TYPE *Attribute*.

In APDs, this field specifies the binding orientation to be used for dynamic
parameters.

To select column-wise binding for parameters, this field is set to
SQL_BIND_BY_COLUMN (the default).

This field in the APD can also be set by calling **SQLSetStmtAttr** with the
SQL_ATTR_PARAM_BIND_TYPE *Attribute*.

### SQLGetDescField

#### Arguments (applicable rules)

*RecNumber* [Input] ... If the *FieldIdentifier* argument indicates a header
field, *RecNumber* is ignored. ...

*ValuePtr* [Output] Pointer to a buffer in which to return the descriptor
information. The data type depends on the value of *FieldIdentifier*.

If *ValuePtr* is integer type, applications should use a buffer of SQLULEN and
initialize the value to 0 before calling this function as some drivers may only
write the lower 32-bit or 16-bit of a buffer and leave the higher-order bit
unchanged.

If *ValuePtr* is NULL, *StringLengthPtr* will still return the total number of
bytes (excluding the null-termination character for character data) available
to return in the buffer pointed to by *ValuePtr*.

*BufferLength* [Input] If *FieldIdentifier* is an ODBC-defined field and
*ValuePtr* points to a character string or a binary buffer, this argument
should be the length of \**ValuePtr*. If *FieldIdentifier* is an ODBC-defined
field and \**ValuePtr* is an integer, *BufferLength* is ignored.

#### Returns

SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_ERROR, SQL_NO_DATA, or
SQL_INVALID_HANDLE.

SQL_NO_DATA is returned if *RecNumber* is greater than the current number of
descriptor records.

SQL_NO_DATA is returned if *DescriptorHandle* is an IRD handle and the
statement is in the prepared or executed state but there was no open cursor
associated with it.

#### SQLSTATE

When **SQLGetDescField** returns SQL_ERROR or SQL_SUCCESS_WITH_INFO, an
associated SQLSTATE value can be obtained by calling **SQLGetDiagRec** with a
*HandleType* of SQL_HANDLE_STMT and a *Handle* of *StatementHandle*. The
following table lists the SQLSTATE values commonly returned by
**SQLGetDescField** and explains each one in the context of this function; the
notation "(DM)" precedes the descriptions of SQLSTATEs returned by the Driver
Manager. The return code associated with each SQLSTATE value is SQL_ERROR,
unless noted otherwise.

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01000 | General warning | Driver-specific informational message. (Function returns SQL_SUCCESS_WITH_INFO.) |
| 01004 | String data, right truncated | The buffer *\*ValuePtr* was not large enough to return the entire descriptor field, so the field was truncated. The length of the untruncated descriptor field is returned in *\*StringLengthPtr*. (Function returns SQL_SUCCESS_WITH_INFO.) |
| 07009 | Invalid descriptor index | (DM) The *RecNumber* argument was equal to 0, the SQL_ATTR_USE_BOOKMARK statement attribute was SQL_UB_OFF, and the *DescriptorHandle* argument was an IRD handle. (This error can be returned for an explicitly allocated descriptor only if the descriptor is associated with a statement handle.) The *FieldIdentifier* argument was a record field, the *RecNumber* argument was 0, and the *DescriptorHandle* argument was an IPD handle. The *RecNumber* argument was less than 0. |
| 08S01 | Communication link failure | The communication link between the driver and the data source to which the driver was connected failed before the function completed processing. |
| HY000 | General error | An error occurred for which there was no specific SQLSTATE and for which no implementation-specific SQLSTATE was defined. The error message returned by **SQLGetDiagRec** in the *\*MessageText* buffer describes the error and its cause. |
| HY001 | Memory allocation error | The driver was unable to allocate the memory required to support execution or completion of the function. |
| HY007 | Associated statement is not prepared | *DescriptorHandle* was associated with a *StatementHandle* as an IRD, and the associated statement handle had not been prepared or executed. |
| HY010 | Function sequence error | (DM) *DescriptorHandle* was associated with a *StatementHandle* for which an asynchronously executing function (not this one) was called and was still executing when this function was called. (DM) *DescriptorHandle* was associated with a *StatementHandle* for which **SQLExecute**, **SQLExecDirect**, **SQLBulkOperations**, or **SQLSetPos** was called and returned SQL_NEED_DATA. This function was called before data was sent for all data-at-execution parameters or columns. (DM) An asynchronously executing function was called for the connection handle that is associated with the *DescriptorHandle*. This asynchronous function was still executing when the **SQLGetDescField** function was called. |
| HY013 | Memory management error | The function call could not be processed because the underlying memory objects could not be accessed, possibly because of low memory conditions. |
| HY021 | Inconsistent descriptor information | The SQL_DESC_TYPE and SQL_DESC_DATETIME_INTERVAL_CODE fields do not form a valid ODBC SQL type, a valid driver-specific SQL type (for IPDs), or a valid ODBC C type (for APDs or ARDs). |
| HY090 | Invalid string or buffer length | (DM) *\*ValuePtr* was a character string, and *BufferLength* was less than zero. |
| HY091 | Invalid descriptor field identifier | *FieldIdentifier* was not an ODBC-defined field and was not an implementation-defined value.*FieldIdentifier* was undefined for the *DescriptorHandle*. |
| HY117 | Connection is suspended due to unknown transaction state. Only disconnect and read-only functions are allowed. | (DM) For more information about the suspended state, see [SQLEndTran Function](sqlendtran-function). |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. The connection timeout period is set through **SQLSetConnectAttr**, SQL_ATTR_CONNECTION_TIMEOUT. |
| IM001 | Driver does not support this function | (DM) The driver associated with the *DescriptorHandle* does not support the function. |

## Host scope and rules

No capture applies. Both attributes are host state; `SQLFetch` is host state
plus the already-defined `fetch` request. No wire change.

### SQL_ATTR_ROW_BIND_TYPE (5)

- Setting `SQL_BIND_BY_COLUMN` (0) or any positive `SQLUINTEGER` row size
  succeeds and stores the value in the ARD header field
  `SQL_DESC_BIND_TYPE`. `SQLGetStmtAttr` reads that header back.
- A negative `ValuePtr` (including `(SQLPOINTER)-1`) is `SQL_ERROR`/`HY024`
  and leaves the previous value unchanged. The reference's `HY024` note says
  the driver "must verify the value specified in *ValuePtr*" for attributes
  that are not a discrete set.
- The descriptor field table types `SQL_DESC_BIND_TYPE` as `SQLINTEGER` and
  describes it as a `SQLUINTEGER` header field, while the statement-attribute
  table types the set value as `SQLULEN`. The host accepts any non-negative
  value representable in `SQLLEN` and stores it in the ARD header. The
  `SQLGetStmtAttr` output keeps the existing `SQLUINTEGER` (4-byte) width; the
  reference's `SQLGetStmtAttr` comment permits a driver to write only the lower
  32 bits, so a stored value above `SQLUINTEGER::MAX` reads back its low 32
  bits. See "Conflicts".
- There is no cursor/prepared sequencing gate for this attribute (unlike the
  four cursor-shaping attributes). It takes effect on the next `SQLFetch`.
- `SQLGetStmtAttr` writes `SQLUINTEGER` (4 bytes) and ignores `BufferLength`
  and `StringLengthPtr`; a null `ValuePtr` writes nothing and succeeds.
- `SQLSetStmtAttrW`/`SQLGetStmtAttrW` behave identically: this is not a
  character-valued attribute.

### SQL_ATTR_ROW_BIND_OFFSET_PTR (23)

- Setting a non-null pointer stores it in the ARD header field
  `SQL_DESC_BIND_OFFSET_PTR`; setting a null pointer clears it. The default is
  the null pointer. `SQLGetStmtAttr` reads the header back.
- The pointer is not dereferenced or validated by `SQLSetStmtAttr`; the
  application owns the pointed-to storage and guarantees the resulting fetch
  addresses are valid (reference: "The sum of the address and the offset must
  be a valid address, but the address to which the offset is added does not
  have to be valid.").
- `SQLGetStmtAttr` writes `SQLPOINTER` (8 bytes on Windows x64) and ignores
  `BufferLength` and `StringLengthPtr`; a null `ValuePtr` writes nothing and
  succeeds. This attribute is pointer-valued, not `SQLUINTEGER`-valued; the
  host's width table gains it.
- There is no cursor/prepared sequencing gate. The pointer and the value it
  points to are read fresh on each `SQLFetch`.
- The `...W` forms behave identically.

### SQLFetch address arithmetic

The reference formula is `Bound Address + Binding Offset + ((Row Number - 1) x
Element Size)`. The host keeps `SQL_ATTR_ROW_ARRAY_SIZE` at 1 (above 1 remains
`SQL_SUCCESS_WITH_INFO`/`01S02`), and a single-row fetch has `Row Number` 1, so
the element term is `0`. The formula's *Binding Offset* is defined only for
row-wise binding: "If row-wise binding is used, the value stored at the address
specified with the SQL_ATTR_ROW_BIND_OFFSET_PTR statement attribute. If
column-wise binding is used or if the value of the SQL_ATTR_ROW_BIND_OFFSET_PTR
statement attribute is a null pointer, *Binding Offset* is 0." Therefore:

- With a positive `SQL_ATTR_ROW_BIND_TYPE` (row-wise), `address = bound_address
  + *offset_ptr`, or `bound_address` when the pointer is null.
- With `SQL_BIND_BY_COLUMN` (0, column-wise), the offset is 0: the pointer is
  still stored and read back by `SQLGetStmtAttr`, but `SQLFetch` neither applies
  nor dereferences it, even when it is non-null.

In row-wise mode the same offset is added to each bound column's data address
and indicator address. `SQL_DESC_OCTET_LENGTH_PTR` aliases the indicator pointer
in this host (`SQLBindCol` sets both), so one address covers it.

- In row-wise mode the offset is read once per `SQLFetch` call, after the
  handle/connection checks and before the first bound write, and is used for
  every binding in that fetch, including a row that arrives from a later sidecar
  page. In column-wise mode it is not read at all.
- Reading the offset fresh means (row-wise): change `*offset_ptr` between
  fetches and the next fetch uses the new value; change the stored offset
  pointer itself and the next fetch dereferences the new address; clear the
  pointer and the next fetch uses the bound addresses.
- Apply the offset (row-wise) before the existing conversion, NULL, and
  truncation rules. Those rules are unchanged: a NULL cell writes
  `SQL_NULL_DATA` at `indicator + offset` and leaves the data buffer untouched;
  a NULL cell with no indicator is still `22002`; character truncation is still
  `SQL_SUCCESS_WITH_INFO`/`01004` at the shifted data address and reports the
  same converted length; conversion errors keep their matrix SQLSTATEs.
- A positive `SQL_ATTR_ROW_BIND_TYPE` does not itself shift a single-row
  fetch: the element size is multiplied by `Row Number - 1 = 0`. It selects
  row-wise mode (so the offset applies) and is stored and read back for the
  array binding that stays deferred.
- With no bound columns the offset is not dereferenced in either mode and the
  fetch succeeds as today.
- `SQL_INVALID_HANDLE` precedence is unchanged: a null, stale, freed, or
  disconnected statement fails `SQLSetStmtAttr`/`SQLGetStmtAttr`/`SQLFetch`
  before any attribute or offset logic.

### Offset value width and signedness

The reference is internally inconsistent: `SQLBindCol` says
`SQL_ATTR_ROW_BIND_OFFSET_PTR` is "the address of an SQLINTEGER buffer";
`SQLSetStmtAttr` says "An SQLULEN \* value"; `SQLSetDescField`'s field table
and description say `SQLLEN *`. On Windows x64 `SQLLEN` and `SQLULEN` are both
8 bytes, and adding either interpretation to an address is the same
two's-complement operation, so in row-wise mode the host reads the pointed-to
value as a pointer-sized (8-byte) native integer and adds it as a signed native
offset. A negative pointed-to value subtracts. `SQLBindCol`'s 32-bit
`SQLINTEGER` wording is treated as a legacy (ODBC 2.x-era) statement; see
"Conflicts".

## Scenarios

Each line is a behavior the coder implements and tests; there is no capture
scenario. Classification: **reference-derived, no capture** for every line.
Each line names the planned test in parentheses.

- `row_bind_type_default` — a fresh statement reads `SQL_ATTR_ROW_BIND_TYPE` as 0 (`set_stmt_attr_row_bind_type_through_the_dll`).
- `row_bind_type_set_column_wise` — set 0 after a positive value; succeeds and reads back 0 (`set_stmt_attr_row_bind_type_through_the_dll`).
- `row_bind_type_set_positive` — set 8; succeeds, reads back 8 (`set_stmt_attr_row_bind_type_through_the_dll`).
- `row_bind_type_set_uint_max` — set `SQLUINTEGER::MAX`; succeeds and reads back 4294967295 (`set_stmt_attr_row_bind_type_through_the_dll`).
- `row_bind_type_negative` — set `(SQLPOINTER)-1`; `SQL_ERROR`/`HY024`, previous value unchanged (`set_stmt_attr_row_bind_type_through_the_dll`).
- `row_bind_type_above_uinteger_low_bits` — set `SQLUINTEGER::MAX + 1`; `SQL_SUCCESS`, stored in the ARD header, and the get reports its low 32 bits (0) (`set_stmt_attr_row_bind_type_through_the_dll`).
- `row_bind_type_prepared_and_open_cursor` — set while prepared and while a cursor is open; `SQL_SUCCESS` both times (`set_stmt_attr_row_bind_type_through_the_dll`).
- `row_bind_type_invalid_handle` — null/stale/disconnected statement is `SQL_INVALID_HANDLE` on set and get (`set_stmt_attr_row_bind_type_through_the_dll`).
- `row_bind_type_get_null_output` — a null `ValuePtr` get succeeds and writes nothing (`set_stmt_attr_row_bind_type_through_the_dll`).
- `row_bind_offset_default` — a fresh statement reads `SQL_ATTR_ROW_BIND_OFFSET_PTR` as the null pointer (`set_stmt_attr_row_bind_offset_ptr_through_the_dll`).
- `row_bind_offset_set_and_clear` — set the address of an `SQLLEN`; reads back the same address; set null; reads back null (`set_stmt_attr_row_bind_offset_ptr_through_the_dll`).
- `row_bind_offset_prepared_and_open_cursor` — set while prepared and while a cursor is open; `SQL_SUCCESS` (`set_stmt_attr_row_bind_offset_ptr_through_the_dll`).
- `row_bind_offset_invalid_handle` — null/stale/disconnected statement is `SQL_INVALID_HANDLE` on set and get (`set_stmt_attr_row_bind_offset_ptr_through_the_dll`).
- `row_bind_offset_get_null_output` — a null `ValuePtr` get succeeds and writes nothing (`set_stmt_attr_row_bind_offset_ptr_through_the_dll`).
- `fetch_offset_zero` — offset 0 writes at the bound addresses (existing behavior) (`fetch_applies_bind_offset_through_the_dll`).
- `fetch_offset_null_pointer` — a null offset pointer writes at the bound addresses (`fetch_applies_bind_offset_through_the_dll`).
- `fetch_offset_shifts_data_and_indicator` — row-wise, offset 8 shifts both the data and indicator writes; length is unchanged (`fetch_applies_bind_offset_through_the_dll`).
- `fetch_offset_column_wise` — `SQL_BIND_BY_COLUMN` plus a non-zero offset writes at the bound addresses; the offset is not applied or dereferenced (`fetch_applies_bind_offset_through_the_dll`).
- `fetch_offset_row_wise` — a positive `SQL_ATTR_ROW_BIND_TYPE` plus a non-zero offset shifts both addresses; no element-size shift for row 1 (`fetch_applies_bind_offset_through_the_dll`).
- `fetch_offset_changed_value` — row-wise, change the pointed-to value between fetches; the next fetch uses the new offset (`fetch_applies_bind_offset_through_the_dll`).
- `fetch_offset_changed_pointer` — row-wise, point the attribute at a different offset cell between fetches; the next fetch dereferences the new cell (`fetch_applies_bind_offset_through_the_dll`).
- `fetch_offset_cleared` — row-wise, clear the pointer after a shifted fetch; the next fetch uses the bound addresses (`fetch_applies_bind_offset_through_the_dll`).
- `fetch_offset_null_cell` — row-wise, a NULL cell writes `SQL_NULL_DATA` at `indicator + offset` and leaves the data buffer untouched (`fetch_applies_bind_offset_through_the_dll`).
- `fetch_offset_truncation` — row-wise, a truncated character value writes at `data + offset` and still returns `01004` (`fetch_applies_bind_offset_through_the_dll`).
- `fetch_offset_no_bindings` — a non-null offset with nothing bound is not dereferenced and the fetch succeeds (`fetch_applies_bind_offset_through_the_dll`).
- `fetch_offset_negative_value` — unit arithmetic test only: a negative pointed-to value subtracts (`result_set.rs::negative_bind_offset_subtracts`).
- `wide_set_get_bind_attributes` — `SQLSetStmtAttrW`/`SQLGetStmtAttrW` produce the same results (`wide_stmt_attr_bind_attributes_through_the_dll`).
- `descriptor_header_shared_storage` — an internal unit test proves `SQLSetStmtAttr`/`SQLGetStmtAttr` and `SQLSetDescField` write/read the same ARD header; `SQL_ATTR_APP_ROW_DESC` stays `HYC00`, so this is not an ABI test (`descriptor.rs::set_stmt_attr_and_desc_field_share_the_bind_header`).

## Expected outcomes

`SQLFetch`/`SQLSetStmtAttr`/`SQLGetStmtAttr` are host-local; no capture oracle
exists. "Stored/read" is the asserted value.

| Call | Input | Return | SQLSTATE | Stored/read |
|---|---|---|---|---|
| SetStmtAttr(ROW_BIND_TYPE) | 0 | SQL_SUCCESS | — | header BIND_TYPE 0 |
| SetStmtAttr(ROW_BIND_TYPE) | 8 | SQL_SUCCESS | — | header BIND_TYPE 8; get returns 8 |
| SetStmtAttr(ROW_BIND_TYPE) | `SQLUINTEGER::MAX` | SQL_SUCCESS | — | get returns `SQLUINTEGER::MAX` |
| SetStmtAttr(ROW_BIND_TYPE) | `SQLUINTEGER::MAX + 1` | SQL_SUCCESS | — | stored in the ARD header; get reports low 32 bits (0) |
| SetStmtAttr(ROW_BIND_TYPE) | -1 | SQL_ERROR | HY024 | previous value unchanged |
| SetStmtAttr(ROW_BIND_TYPE) | null `ValuePtr` | SQL_SUCCESS | — | 0 (column-wise) |
| GetStmtAttr(ROW_BIND_TYPE) | default | SQL_SUCCESS | — | 0 |
| GetStmtAttr(ROW_BIND_TYPE) | null output | SQL_SUCCESS | — | nothing written |
| GetStmtAttr(ROW_BIND_TYPE) | prepared/open cursor | SQL_SUCCESS | — | stored value |
| SetStmtAttr(ROW_BIND_OFFSET_PTR) | address of `SQLLEN` | SQL_SUCCESS | — | stored pointer |
| SetStmtAttr(ROW_BIND_OFFSET_PTR) | null pointer | SQL_SUCCESS | — | cleared (0) |
| GetStmtAttr(ROW_BIND_OFFSET_PTR) | default | SQL_SUCCESS | — | null pointer |
| GetStmtAttr(ROW_BIND_OFFSET_PTR) | set, then null | SQL_SUCCESS | — | same address, then null |
| GetStmtAttr(ROW_BIND_OFFSET_PTR) | null output | SQL_SUCCESS | — | nothing written |
| Set/GetStmtAttr(ROW_BIND_OFFSET_PTR) | prepared/open cursor | SQL_SUCCESS | — | stored pointer |
| Set/GetStmtAttr(both) | null/stale/disconnected stmt | SQL_INVALID_HANDLE | — | no diagnostic, no write |
| SQLFetch | null offset pointer | unchanged | — | bound addresses |
| SQLFetch | offset 8, column-wise (bind type 0) | SQL_SUCCESS | — | bound addresses; offset not applied or dereferenced |
| SQLFetch | offset 8, row-wise (bind type > 0) | SQL_SUCCESS | — | `*(data+8)`, `*(ind+8)` written |
| SQLFetch | row-wise offsets 0 then 8 | SQL_SUCCESS twice | — | row 1 at base, row 2 at base+8 |
| SQLFetch | row-wise offset pointer changed between fetches | SQL_SUCCESS twice | — | second fetch uses the new cell |
| SQLFetch | row-wise offset cleared between fetches | SQL_SUCCESS twice | — | second fetch uses the base |
| SQLFetch | row-wise NULL cell, offset 8 | SQL_SUCCESS | — | `ind+8` = SQL_NULL_DATA; data untouched |
| SQLFetch | row-wise truncated char, offset 8 | SQL_SUCCESS_WITH_INFO | 01004 | `data+8` holds the truncated text |
| SQLFetch | non-null offset, no bindings | SQL_SUCCESS | — | offset not dereferenced |

## ABI test plan (sdk/abi-tests/tests/statement.rs)

All tests use the mock sidecar and the existing fixture harness, like
`attributes_through_the_dll`. Assertions:

- `set_stmt_attr_row_bind_type_through_the_dll`
  - fresh statement: get into `SQLUINTEGER` is `SQL_SUCCESS` and 0;
  - set 8 is `SQL_SUCCESS`; get is 8; set 0 is `SQL_SUCCESS`; get is 0;
  - set `SQLUINTEGER::MAX` succeeds and reads back unchanged;
  - set `SQLUINTEGER::MAX + 1` succeeds; the get writes the low 32 bits (0);
  - set `(-1isize) as SQLPOINTER` is `SQL_ERROR`, diag `HY024`, and the get
    still reports the previous value;
  - `SQLPrepare` then set 16 succeeds; `SQLExecDirect` + `SQLFetch` then set 32
    succeeds;
  - get with a null `ValuePtr` is `SQL_SUCCESS`;
  - null handle, freed handle, and a statement after `SQLDisconnect` are
    `SQL_INVALID_HANDLE` for set and get.
- `set_stmt_attr_row_bind_offset_ptr_through_the_dll`
  - fresh statement: get into `*mut c_void` is `SQL_SUCCESS` and null;
  - set `&mut offset` is `SQL_SUCCESS`; get returns the same address;
  - set null is `SQL_SUCCESS`; get returns null;
  - set succeeds while prepared and while a cursor is open;
  - get with a null `ValuePtr` is `SQL_SUCCESS`;
  - null/freed/disconnected statement is `SQL_INVALID_HANDLE` for set and get.
- `fetch_applies_bind_offset_through_the_dll`
  - column-wise (`SQL_BIND_BY_COLUMN`, the default): bind an ANSI text column at
    `data = &mut buf[8]` with `indicator = &mut ind[1]`; set the offset cell to
    8; `SQLFetch` writes `"Alice\0"` at `buf[8]`, writes 5 at `ind[1]`, and
    leaves `buf[..8]` and `ind[0]` at their sentinels, proving the offset is not
    applied;
  - row-wise: set `SQL_ATTR_ROW_BIND_TYPE` 32, bind `data = &mut buf[8]` and
    `indicator = &mut ind[1]`, set the offset cell to 8; `SQLFetch` writes at
    `buf[16]` and `ind[2]`, proving both shifted addresses; the row 1 element
    term contributes no `BIND_TYPE` shift;
  - row-wise freshness: change the offset cell to 0 before a second fetch on
    the next row; it writes at `buf[8]` and `ind[1]`; point the attribute at a
    second offset cell between fetches and prove the next fetch uses it; then
    set the attribute to null and prove the fetch uses the base addresses;
  - row-wise NULL cell with offset 8: `ind[2] == SQL_NULL_DATA`, data buffer
    untouched;
  - row-wise short character buffer with offset 8: `SQL_SUCCESS_WITH_INFO`/
    `01004` at the shifted data address;
  - no bindings plus a non-null offset: `SQL_SUCCESS`.
- `wide_stmt_attr_bind_attributes_through_the_dll` (or extend
  `wide_attributes_through_the_dll`)
  - `SQLSetStmtAttrW`/`SQLGetStmtAttrW` for both attributes return the same
    values as ANSI, including the `HY024` negative case and the pointer
    round-trip.

## Unit test plan

Focus the arithmetic on a small helper (for example on the ARD header or a
`ColumnBinding` address method) so it can be tested without a sidecar:

- `attributes.rs::row_bind_type_accepts_column_and_positive_sizes` — 0 and 8
  are `Applied`; `SQLUINTEGER::MAX + 1` is `Applied` and the get reports its low
  32 bits; -1 is `InvalidValue` (`HY024`).
- `attributes.rs::row_bind_offset_ptr_is_a_pointer_attribute` — set stores the
  address, null clears it, and `value_width(SQL_ATTR_ROW_BIND_OFFSET_PTR) ==
  size_of::<SQLPOINTER>()`.
- `attributes.rs::value_widths_match_the_reference` — update: `ROW_BIND_TYPE`
  stays `SQLUINTEGER`; `ROW_BIND_OFFSET_PTR` is `SQLPOINTER`.
- `descriptor.rs::bind_type_header_defaults_and_round_trips` — default 0,
  store 8, read 8; the same header is read by the statement-attribute get.
- `descriptor.rs::bind_offset_ptr_header_defaults_and_round_trips` — default
  null, store an address, read it, clear it.
- `descriptor.rs::set_stmt_attr_and_desc_field_share_the_bind_header` — the
  statement-attribute set/get and `SQLSetDescField`/`SQLGetDescField` use one
  ARD header for `SQL_DESC_BIND_TYPE` and `SQL_DESC_BIND_OFFSET_PTR`
  (internal only; `SQL_ATTR_APP_ROW_DESC` stays `HYC00`).
- `result_set.rs::null_bind_offset_uses_the_bound_addresses` — address equals
  the bound address when there is no offset.
- `result_set.rs::bind_offset_shifts_data_and_indicator_addresses` — row-wise
  (positive bind type) with an offset of 8: the data write lands at `data + 8`
  and the indicator write at `indicator + 8`; the indicator value is unchanged.
- `result_set.rs::bind_offset_is_ignored_in_column_wise_mode` — bind type 0
  uses the bound addresses even when the offset cell holds a non-zero value;
  the fetch address arithmetic never reads the offset in this mode.
- `result_set.rs::row_wise_element_size_does_not_shift_a_single_row_fetch` —
  bind type 32 with row index 0 equals the unshifted address.
- `result_set.rs::bind_offset_reads_the_current_value_each_fetch` — two writes
  with the pointed-to value changed between them use the two offsets.
- `result_set.rs::bind_offset_preserves_null_and_truncation_rules` — a NULL
  cell writes SQL_NULL_DATA at the shifted indicator and leaves data alone; a
  short character target still returns `01004` at the shifted address.
- `result_set.rs::negative_bind_offset_subtracts` — a negative native offset
  subtracts (arithmetic only; no ABI call).

## Existing expectations that change

- `test-harness/tests/statement_attributes.rs::statement_attributes`:
  - line 93's default `get_uinteger(SQL_ATTR_ROW_BIND_TYPE) == 0` stays.
  - lines 218-219 currently assert set 8 is `SQL_ERROR`/`HYC00` with the
    message "row-wise binding"; replace with `SQL_SUCCESS`, then
    `get_uinteger(...) == 8`, and add set 0, negative `HY024`, and the offset
    pointer round-trip/clear.
  - add prepared/open-cursor success and the `SQL_INVALID_HANDLE` cases for
    both attributes.
- `sdk/src/odbc/attributes.rs::statement_unhonored_values_are_substituted`:
  the `SQL_ATTR_ROW_ARRAY_SIZE` substitution message says "row-wise binding
  and block cursors are not implemented"; drop the row-wise clause because
  row-wise binding now exists (the substitution itself stays).
- `sdk/src/odbc/attributes.rs` doc comment lines 11-13: the fixed-value
  `HYC00` rule no longer covers `ROW_BIND_TYPE`; adjust the wording.
- `sdk/src/odbc/attributes.rs::value_widths_match_the_reference`: add the
  pointer width for `SQL_ATTR_ROW_BIND_OFFSET_PTR`.
- `docs/test-specs/phase-5/wide-attributes.md` (section 4 accepted-attribute
  list) gains `SQL_ATTR_ROW_BIND_OFFSET_PTR`; its "integer or pointer" claim
  already covers both. `docs/test-specs/phase-5/sql-attributes.md` is updated
  by this fixture; `.claude/rules/odbc-behavior.md`'s `SQLBindCol` and
  `SQLSetStmtAttr` paragraphs still say row-wise/offsets are deferred and
  need the architect/coder wording update outside this fixture.
- `docs/archive/deferred.md` entries "SQLBindCol before execute and the ARD field API
  are not captured" and "Row-wise and array binding are not captured" describe
  row-wise/offset as unresolved; the architect should mark the row-wise part
  resolved (reference-derived) and keep array binding, rows-fetched/status
  pointers, APD offsets, and explicit descriptor assignment open.
- `docs/archive/roadmap.md` Phase 5 ledger's deferred list still says
  "row-wise/array binding"; the architect should narrow it to array binding.

## Classification

Every behavior in this spec is **reference-derived, no capture**. There is no
`ScenarioDefinition`, so no `replay`/`portability` value is added, no
`REQUIRED_SCENARIOS` entry changes, and no `PENDING_REPLAY` entry is added or
removed. The `function_baseline_replay` golden set is unchanged. This is not a
deviation from a capture; the reference is the only oracle.

| Behavior group | Scenarios | Classification | Outcome |
|---|---|---|---|
| `SQL_ATTR_ROW_BIND_TYPE` defaults, set, get, values | `row_bind_type_*` | reference-derived, no capture | exercised by `set_stmt_attr_row_bind_type_through_the_dll`; not replayed |
| `SQL_ATTR_ROW_BIND_OFFSET_PTR` defaults, set, clear, get | `row_bind_offset_*` | reference-derived, no capture | exercised by `set_stmt_attr_row_bind_offset_ptr_through_the_dll`; not replayed |
| Fetch offset arithmetic, freshness, NULL/truncation | `fetch_offset_*` | reference-derived, no capture | exercised by `fetch_applies_bind_offset_through_the_dll` and the `result_set.rs` units; not replayed |
| Wide forms | `wide_set_get_bind_attributes` | reference-derived, no capture | exercised by `wide_stmt_attr_bind_attributes_through_the_dll`; not replayed |
| Shared ARD header | `descriptor_header_shared_storage` | reference-derived, no capture | internal unit test `descriptor.rs::set_stmt_attr_and_desc_field_share_the_bind_header`; not replayed (no ABI test: `SQL_ATTR_APP_ROW_DESC` stays `HYC00`) |

## Replay plan

- `DriverApi` methods needed: none new for the baseline replay. The new
  coverage lives in `sdk/abi-tests/tests/statement.rs` and unit tests under
  `sdk/src/odbc/`.
- Replay test location and scenario filter: none; no baseline scenario is
  added. Do not run the baseline capture tool for this task.
- `PENDING_REPLAY` entries this spec adds or removes: none.
- Assertions: the ABI tests assert return codes, SQLSTATEs, the stored
  attribute values, and the buffer/indicator contents at the expected addresses
  (bound, or shifted in row-wise mode); the unit tests assert the address
  arithmetic exactly.
- Commands: `cargo test -p flex-odbc-abi-tests -- --test-threads=1`,
  `cargo test -p flex-odbc --lib -- --test-threads=1`, and the harness
  conformance test `cargo test -p flex-odbc-test-harness --test
  statement_attributes -- --test-threads=1`.

## Conflicts / pending

1. **Column-wise offset — resolved.** Follow the `SQLBindCol` "Buffer Addresses"
   formula: *Binding Offset* is 0 when column-wise binding is used. The pointer
   is stored and read back regardless of mode, but `SQLFetch` applies it only
   with a positive `SQL_ATTR_ROW_BIND_TYPE` (row-wise) and neither applies nor
   dereferences it in column-wise mode. `SQLSetStmtAttr`/`SQLSetDescField` only
   describe the stored header field; the fetch formula governs.
2. **Offset value type.** `SQLBindCol` says the offset cell is an
   `SQLINTEGER`; `SQLSetStmtAttr` says `SQLULEN *`; `SQLSetDescField` says
   `SQLLEN *`. The host reads native pointer-sized (8-byte) and adds it as a
   signed native value; the 32-bit `SQLINTEGER` wording is treated as legacy.
3. **`SQL_DESC_BIND_TYPE` type — resolved.** The reference types the set value
   as `SQLULEN`. The host accepts any non-negative value representable in
   `SQLLEN` and stores it in the ARD header; negative remains `HY024`. The get
   keeps the existing `SQLUINTEGER` (4-byte) width, and the `SQLGetStmtAttr`
   comment permits writing only the low 32 bits, so a stored value above
   `SQLUINTEGER::MAX` reads back its low 32 bits. No new SQLSTATE.
4. **Descriptor-path validation.** This slice does not change
   `SQLSetDescField`'s value validation: the statement-attribute setter
   enforces `HY024`, while the descriptor path keeps its current behavior. If
   a negative `SQL_DESC_BIND_TYPE` reaches the shared header through the
   descriptor API, `SQLGetStmtAttr` reports the stored header value. The
   shared-header cross-check is an internal unit test, not an ABI test, because
   `SQL_ATTR_APP_ROW_DESC` stays `HYC00`; it uses legal values only.
5. **No capture.** The queue record mandates reference-derived behavior, so
   `docs/archive/deferred.md`'s request for a SQL Server capture of row-wise/array
   behavior is superseded for the row-wise/offset slice; array binding and the
   row-status/rows-fetched pointers stay deferred.

## Deferred / out of scope

- `SQL_ATTR_ROW_ARRAY_SIZE` above 1 (still `01S02` and stays 1); block cursors,
  `SQLFetchScroll`, `SQLSetPos`, `SQLBulkOperations`, multirow writes, and the
  `(Row Number - 1) x Element Size` term.
- `SQL_ATTR_ROWS_FETCHED_PTR`, `SQL_ATTR_ROW_STATUS_PTR`,
  `SQL_ATTR_ROW_OPERATION_PTR`, and the row/bookmark status arrays.
- `SQL_ATTR_APP_ROW_DESC`/`SQL_ATTR_APP_PARAM_DESC` explicit descriptor
  assignment (still `HYC00`).
- `SQL_ATTR_PARAM_BIND_OFFSET_PTR`/`SQL_ATTR_PARAM_BIND_TYPE`, parameter
  arrays, and APD offsets.
- `SQL_ATTR_FETCH_BOOKMARK_PTR` and bookmarks.
- Indicator-only bindings (a null `TargetValuePtr` with a non-null indicator):
  the host still unbinds the column; the reference permits the indicator-only
  state, and changing it is out of this slice.
- Validation of the offset pointer's address or of the resulting data
  addresses (caller responsibility per the reference); no new SQLSTATE.
- Any wire/protocol change; the offset and bind type are host-local.
- `SQL_C_WCHAR` and wide result targets are unchanged.
