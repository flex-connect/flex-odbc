# Array binding / block fetch (Phase 5)

Reference-derived, **no SQL Server capture**. The queue record for
`5-array-binding` mandates reference-derived behavior, so this spec adds no
`ScenarioDefinition`, no `REQUIRED_SCENARIOS` entry, and no
`test-data/expected/*` change. The fixture commit is this document; the coder
adds the ABI, unit, and harness tests with the implementation.

This is not a new entrypoint. It completes the behavior behind the existing
`SQLFetch` and `SQLSetStmtAttr`/`SQLGetStmtAttr` (ANSI and `...W`) exports and
adds the `SQLGetData` rowset-size gate; `SQL_GETDATA_EXTENSIONS` stays 3. It is
host-local: no protocol/wire change and no sample change.

## Reference

- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlfetch-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlsetstmtattr-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetstmtattr-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlbindcol-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetdata-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetinfo-function?view=sql-server-ver17

## Reference digest

Verbatim from the pages above. Do not paraphrase. Markdown escapes for
underscores/asterisks are rendered away.

### SQLFetch

#### Returns

SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_NO_DATA, SQL_STILL_EXECUTING,
SQL_ERROR, or SQL_INVALID_HANDLE.

#### SQLSTATE

When **SQLFetch** returns either SQL_ERROR or SQL_SUCCESS_WITH_INFO, an
associated SQLSTATE value can be obtained by calling SQLGetDiagRec Function with
a *HandleType* of SQL_HANDLE_STMT and a *Handle* of *StatementHandle*. The
following table lists the SQLSTATE values typically returned by **SQLFetch** and
explains each one in the context of this function; the notation "(DM)" precedes
the descriptions of SQLSTATEs returned by the Driver Manager. The return code
associated with each SQLSTATE value is SQL_ERROR, unless noted otherwise. If an
error occurs on a single column, SQLGetDiagField can be called with a
*DiagIdentifier* of SQL_DIAG_COLUMN_NUMBER to determine the column the error
occurred on; and **SQLGetDiagField** can be called with a *DiagIdentifier* of
SQL_DIAG_ROW_NUMBER to determine the row that contains that column.

For all those SQLSTATEs that can return SQL_SUCCESS_WITH_INFO or SQL_ERROR
(except 01xxx SQLSTATEs), SQL_SUCCESS_WITH_INFO is returned if an error occurs on
one or more, but not all, rows of a multirow operation, and SQL_ERROR is returned
if an error occurs on a single-row operation.

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01000 | General warning | Driver-specific informational message. (Function returns SQL_SUCCESS_WITH_INFO.) |
| 01004 | String data, right truncated | String or binary data returned for a column resulted in the truncation of nonblank character or non-NULL binary data. If it was a string value, it was right-truncated. |
| 01S01 | Error in row | An error occurred while fetching one or more rows. (If this SQLSTATE is returned when an ODBC 3.*x* application is working with an ODBC 2.*x* driver, it can be ignored.) |
| 01S07 | Fractional truncation | The data returned for a column was truncated. For numeric data types, the fractional part of the number was truncated. For time, timestamp, and interval data types that contain a time component, the fractional part of the time was truncated. (Function returns SQL_SUCCESS_WITH_INFO.) |
| 07006 | Restricted data type attribute violation | The data value of a column in the result set could not be converted to the data type specified by *TargetType* in **SQLBindCol**. Column 0 was bound with a data type of SQL_C_BOOKMARK, and the SQL_ATTR_USE_BOOKMARKS statement attribute was set to SQL_UB_VARIABLE. Column 0 was bound with a data type of SQL_C_VARBOOKMARK, and the SQL_ATTR_USE_BOOKMARKS statement attribute was not set to SQL_UB_VARIABLE. |
| 07009 | Invalid descriptor index | The driver was an ODBC 2.*x* driver that does not support **SQLExtendedFetch**, and a column number specified in the binding for a column was 0. Column 0 was bound, and the SQL_ATTR_USE_BOOKMARKS statement attribute was set to SQL_UB_OFF. |
| 08S01 | Communication link failure | The communication link between the driver and the data source to which the driver was connected failed before the function completed processing. |
| 22001 | String data, right truncated | A variable-length bookmark returned for a column was truncated. |
| 22002 | Indicator variable required but not supplied | NULL data was fetched into a column whose *StrLen_or_IndPtr* set by **SQLBindCol** (or SQL_DESC_INDICATOR_PTR set by **SQLSetDescField** or **SQLSetDescRec**) was a null pointer. |
| 22003 | Numeric value out of range | Returning the numeric value as numeric or string for one or more bound columns would have caused the whole (as opposed to fractional) part of the number to be truncated. For more information, see Converting Data from SQL to C Data Types in Appendix D: Data Types. |
| 22007 | Invalid datetime format | A character column in the result set was bound to a date, time, or timestamp C structure, and a value in the column was, respectively, an invalid date, time, or timestamp. |
| 22012 | Division by zero | A value from an arithmetic expression was returned, which resulted in division by zero. |
| 22015 | Interval field overflow | Assigning from an exact numeric or interval SQL type to an interval C type caused a loss of significant digits in the leading field. When fetching data to an interval C type, there was no representation of the value of the SQL type in the interval C type. |
| 22018 | Invalid character value for cast specification | A character column in the result set was bound to a character C buffer, and the column contained a character for which there was no representation in the character set of the buffer. The C type was an exact or approximate numeric, a datetime, or an interval data type; the SQL type of the column was a character data type; and the value in the column was not a valid literal of the bound C type. |
| 24000 | Invalid cursor state | The *StatementHandle* was in an executed state but no result set was associated with the *StatementHandle*. |
| 40001 | Serialization failure | The transaction in which the fetch was executed was terminated to prevent deadlock. |
| 40003 | Statement completion unknown | The associated connection failed during the execution of this function, and the state of the transaction cannot be determined. |
| HY000 | General error | An error occurred for which there was no specific SQLSTATE and for which no implementation-specific SQLSTATE was defined. The error message returned by **SQLGetDiagRec** in the *\*MessageText* buffer describes the error and its cause. |
| HY001 | Memory allocation error | The driver was unable to allocate memory that is required to support execution or completion of the function. |
| HY008 | Operation canceled | Asynchronous processing was enabled for the *StatementHandle*. The **SQLFetch** function was called, and before it completed execution, **SQLCancel** or **SQLCancelHandle** was called on the *StatementHandle*. Then the **SQLFetch** function was called again on the *StatementHandle*. Or, the **SQLFetch** function was called, and before it completed execution, **SQLCancel** or **SQLCancelHandle** was called on the *StatementHandle* from a different thread in a multithread application. |
| HY010 | Function sequence error | (DM) An asynchronously executing function was called for the connection handle that is associated with the *StatementHandle*. This asynchronous function was still executing when the **SQLFetch** function was called. (DM) **SQLExecute**, **SQLExecDirect**, or **SQLMoreResults** was called for the *StatementHandle* and returned SQL_PARAM_DATA_AVAILABLE. This function was called before data was retrieved for all streamed parameters. (DM) The specified *StatementHandle* was not in an executed state. The function was called without first calling **SQLExecDirect**, **SQLExecute** or a catalog function. (DM) An asynchronously executing function (not this one) was called for the *StatementHandle* and was still executing when this function was called. (DM) **SQLExecute**, **SQLExecDirect**, **SQLBulkOperations**, or **SQLSetPos** was called for the *StatementHandle* and returned SQL_NEED_DATA. This function was called before data was sent for all data-at-execution parameters or columns. (DM) **SQLFetch** was called for the *StatementHandle* after **SQLExtendedFetch** was called and before **SQLFreeStmt** with the SQL_CLOSE option was called. |
| HY013 | Memory management error | The function call could not be processed because the underlying memory objects could not be accessed, possibly because of low memory conditions. |
| HY090 | Invalid string or buffer length | The SQL_ATTR_USE_BOOKMARK statement attribute was set to SQL_UB_VARIABLE, and column 0 was bound to a buffer whose length was not equal to the maximum length for the bookmark for this result set. (This length is available in the SQL_DESC_OCTET_LENGTH field of the IRD and can be obtained by calling **SQLDescribeCol**, **SQLColAttribute**, or **SQLGetDescField**.) |
| HY107 | Row value out of range | The value specified with the SQL_ATTR_CURSOR_TYPE statement attribute was SQL_CURSOR_KEYSET_DRIVEN, but the value specified with the SQL_ATTR_KEYSET_SIZE statement attribute was greater than 0 and less than the value specified with the SQL_ATTR_ROW_ARRAY_SIZE statement attribute. |
| HY117 | Connection is suspended due to unknown transaction state. Only disconnect and read-only functions are allowed. | (DM) For more information about suspended state, see SQLEndTran Function. |
| HYC00 | Optional feature not implemented | The driver or data source does not support the conversion specified by the combination of the *TargetType* in **SQLBindCol** and the SQL data type of the corresponding column. |
| HYT00 | Timeout expired | The query timeout period expired before the data source returned the requested result set. The timeout period is set through SQLSetStmtAttr, SQL_ATTR_QUERY_TIMEOUT. |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. The connection timeout period is set through **SQLSetConnectAttr**, SQL_ATTR_CONNECTION_TIMEOUT. |
| IM001 | Driver does not support this function | (DM) The driver associated with the *StatementHandle* does not support the function. |
| IM017 | Polling is disabled in asynchronous notification mode | Whenever the notification model is used, polling is disabled. |
| IM018 | **SQLCompleteAsync** has not been called to complete the previous asynchronous operation on this handle. | If the previous function call on the handle returns SQL_STILL_EXECUTING and if notification mode is enabled, **SQLCompleteAsync** must be called on the handle to do post-processing and complete the operation. |

#### Positioning the Cursor

**SQLFetch** fetches the next rowset. It is equivalent to calling
**SQLFetchScroll** with *FetchOrientation* set to SQL_FETCH_NEXT.

The SQL_ATTR_ROW_ARRAY_SIZE statement attribute specifies the number of rows in
the rowset. If the rowset being fetched by **SQLFetch** overlaps the end of the
result set, **SQLFetch** returns a partial rowset. That is, if S + R - 1 is
greater than L, where S is the starting row of the rowset being fetched, R is the
rowset size, and L is the last row in the result set, then only the first
L - S + 1 rows of the rowset are valid. The remaining rows are empty and have a
status of SQL_ROW_NOROW.

After **SQLFetch** returns, the current row is the first row of the rowset.

| Condition | First row of new rowset |
| --- | --- |
| Before start | 1 |
| *CurrRowsetStart* &lt;= *LastResultRow - RowsetSize*[1] | *CurrRowsetStart* + *RowsetSize*[2] |
| *CurrRowsetStart* &gt; *LastResultRow - RowsetSize*[1] | After end |
| After end | After end |

[1] If the rowset size is changed between fetches, this is the rowset size that
was used with the previous fetch.

[2] If the rowset size is changed between fetches, this is the rowset size that
was used with the new fetch.

| Notation | Meaning |
| --- | --- |
| Before start | The block cursor is positioned before the start of the result set. If the first row of the new rowset is before the start of the result set, **SQLFetch** returns SQL_NO_DATA. |
| After end | The block cursor is positioned after the end of the result set. If the first row of the new rowset is after the end of the result set, **SQLFetch** returns SQL_NO_DATA. |
| *CurrRowsetStart* | The number of the first row in the current rowset. |
| *LastResultRow* | The number of the last row in the result set. |
| *RowsetSize* | The rowset size. |

For example, suppose a result set has 100 rows and the rowset size is 5. The
following table shows the rowset and return code returned by **SQLFetch** for
different starting positions.

| Current rowset | Return code | New rowset | # of rows fetched |
| --- | --- | --- | --- |
| Before start | SQL_SUCCESS | 1 to 5 | 5 |
| 1 to 5 | SQL_SUCCESS | 6 to 10 | 5 |
| 52 to 56 | SQL_SUCCESS | 57 to 61 | 5 |
| 91 to 95 | SQL_SUCCESS | 96 to 100 | 5 |
| 93 to 97 | SQL_SUCCESS | 98 to 100. Rows 4 and 5 of the row status array are set to SQL_ROW_NOROW. | 3 |
| 96 to 100 | SQL_NO_DATA | None. | 0 |
| 99 to 100 | SQL_NO_DATA | None. | 0 |
| After end | SQL_NO_DATA | None. | 0 |

#### Returning Data in Bound Columns

As **SQLFetch** returns each row, it puts the data for each bound column in the
buffer bound to that column. If no columns are bound, **SQLFetch** returns no
data but does move the block cursor forward. The data can still be retrieved by
using **SQLGetData**. If the cursor is a multirow cursor (that is, the
SQL_ATTR_ROW_ARRAY_SIZE is greater than 1), **SQLGetData** can be called only if
SQL_GD_BLOCK is returned when **SQLGetInfo** is called with an *InfoType* of
SQL_GETDATA_EXTENSIONS.

For each bound column in a row, **SQLFetch** does the following:

1. Sets the length/indicator buffer to SQL_NULL_DATA and proceeds to the next
   column if the data is NULL. If the data is NULL and no length/indicator
   buffer was bound, **SQLFetch** returns SQLSTATE 22002 (Indicator variable
   required but not supplied) for the row and proceeds to the next row.
2. If the SQL_ATTR_MAX_LENGTH statement attribute is set to a nonzero value and
   the column contains character or binary data, the data is truncated to
   SQL_ATTR_MAX_LENGTH bytes.
3. Converts the data to the type specified by *TargetType* in **SQLBindCol**.
4. If the data was converted to a variable-length data type, such as character
   or binary, **SQLFetch** checks whether the length of the data exceeds the
   length of the data buffer. If the length of character data (including the
   null-termination character) exceeds the length of the data buffer,
   **SQLFetch** truncates the data to the length of the data buffer less the
   length of a null-termination character. It then null-terminates the data. If
   the length of binary data exceeds the length of the data buffer,
   **SQLFetch** truncates it to the length of the data buffer. The length of the
   data buffer is specified with *BufferLength* in **SQLBindCol**.

   **SQLFetch** never truncates data converted to fixed-length data types; it
   always assumes that the length of the data buffer is the size of the data
   type.

5. Puts the converted (and possibly truncated) data in the data buffer.
6. Puts the length of the data in the length/indicator buffer. If the indicator
   pointer and the length pointer were both set to the same buffer (as a call to
   **SQLBindCol** does), the length is written in the buffer for valid data and
   SQL_NULL_DATA is written in the buffer for NULL data. If no length/indicator
   buffer was bound, **SQLFetch** does not return the length.
7. If the data is truncated during conversion without a loss of significant
   digits (for example, the real number 1.234 is truncated to the integer 1 when
   converted), **SQLFetch** returns SQLSTATE 01S07 (Fractional truncation) and
   SQL_SUCCESS_WITH_INFO. If the data is truncated because the length of the
   data buffer is too small (for example, the string "abcdef" is put in a 4-byte
   buffer), **SQLFetch** returns SQLSTATE 01004 (Data truncated) and
   SQL_SUCCESS_WITH_INFO. If data is truncated because of the
   SQL_ATTR_MAX_LENGTH statement attribute, **SQLFetch** returns SQL_SUCCESS and
   does not return SQLSTATE 01S07 (Fractional truncation) or SQLSTATE 01004
   (Data truncated). If data is truncated during conversion with a loss of
   significant digits (for example, if an SQL_INTEGER value greater than 100,000
   were converted to an SQL_C_TINYINT), **SQLFetch** returns SQLSTATE 22003
   (Numeric value out of range) and SQL_ERROR (if the rowset size is 1) or
   SQL_SUCCESS_WITH_INFO (if the rowset size is greater than 1).

The contents of the bound data buffer and the length/indicator buffer are
undefined if **SQLFetch** or **SQLFetchScroll** does not return SQL_SUCCESS or
SQL_SUCCESS_WITH_INFO.

#### Row Status Array

The row status array is used to return the status of each row in the rowset. The
address of this array is specified with the SQL_ATTR_ROW_STATUS_PTR statement
attribute. The array is allocated by the application and must have as many
elements as are specified by the SQL_ATTR_ROW_ARRAY_SIZE statement attribute. Its
values are set by **SQLFetch**, **SQLFetchScroll**, and **SQLBulkOperations** or
**SQLSetPos** (except when they have been called after the cursor has been
positioned by **SQLExtendedFetch**). If the value of the SQL_ATTR_ROW_STATUS_PTR
statement attribute is a null pointer, these functions do not return the row
status.

The contents of the row status array buffer are undefined if **SQLFetch** or
**SQLFetchScroll** does not return SQL_SUCCESS or SQL_SUCCESS_WITH_INFO.

| Row status array value | Description |
| --- | --- |
| SQL_ROW_SUCCESS | The row was successfully fetched and has not changed since it was last fetched from this result set. |
| SQL_ROW_SUCCESS_WITH_INFO | The row was successfully fetched and has not changed since it was last fetched from this result set. However, a warning was returned about the row. |
| SQL_ROW_ERROR | An error occurred while fetching the row. |
| SQL_ROW_UPDATED[1],[2], and [3] | The row was successfully fetched and has changed since it was last fetched from this result set. If the row is fetched again from this result set or is refreshed by **SQLSetPos**, the status is changed to the row's new status. |
| SQL_ROW_DELETED[3] | The row has been deleted since it was last fetched from this result set. |
| SQL_ROW_ADDED[4] | The row was inserted by **SQLBulkOperations**. If the row is fetched again from this result set or is refreshed by **SQLSetPos**, its status is SQL_ROW_SUCCESS. |
| SQL_ROW_NOROW | The rowset overlapped the end of the result set, and no row was returned that corresponded to this element of the row status array. |

#### Rows Fetched Buffer

The rows fetched buffer is used to return the number of rows fetched, including
those rows for which no data was returned because an error occurred while they
were being fetched. In other words, it is the number of rows for which the value
in the row status array is not SQL_ROW_NOROW. The address of this buffer is
specified with the SQL_ATTR_ROWS_FETCHED_PTR statement attribute. The buffer is
allocated by the application. It is set by **SQLFetch** and **SQLFetchScroll**.
If the value of the SQL_ATTR_ROWS_FETCHED_PTR statement attribute is a null
pointer, these functions do not return the number of rows fetched. To determine
the number of the current row in the result set, an application can call
**SQLGetStmtAttr** with the SQL_ATTR_ROW_NUMBER attribute.

The contents of the rows fetched buffer are undefined if **SQLFetch** or
**SQLFetchScroll** does not return SQL_SUCCESS or SQL_SUCCESS_WITH_INFO, except
when SQL_NO_DATA is returned, in which case the value in the rows fetched buffer
is set to 0.

#### Error Handling

Errors and warnings can apply to individual rows or to the whole function.

If an error applies to the entire function, such as SQLSTATE HYT00 (Timeout
expired) or SQLSTATE 24000 (Invalid cursor state), **SQLFetch** returns
SQL_ERROR and the applicable SQLSTATE. The contents of the rowset buffers are
undefined and the cursor position is unchanged.

If a warning applies to the entire function, **SQLFetch** returns
SQL_SUCCESS_WITH_INFO and the applicable SQLSTATE. The status records for
warnings that apply to the entire function are returned before the status
records that apply to individual rows.

If an error (such as SQLSTATE 22012 (Division by zero)) or a warning (such as
SQLSTATE 01004 (Data truncated)) applies to a single row, **SQLFetch** does the
following:

- Sets the corresponding element of the row status array to SQL_ROW_ERROR for
  errors or SQL_ROW_SUCCESS_WITH_INFO for warnings.
- Adds zero or more status records that contain SQLSTATEs for the error or
  warning.
- Sets the row and column number fields in the status records. If **SQLFetch**
  cannot determine a row or column number, it sets that number to
  SQL_ROW_NUMBER_UNKNOWN or SQL_COLUMN_NUMBER_UNKNOWN, respectively. If the
  status record does not apply to a particular column, **SQLFetch** sets the
  column number to SQL_NO_COLUMN_NUMBER.

**SQLFetch** continues fetching rows until it has fetched all the rows in the
rowset. It returns SQL_SUCCESS_WITH_INFO unless an error occurs in every row of
the rowset (not including rows with status SQL_ROW_NOROW), in which case it
returns SQL_ERROR. In particular, if the rowset size is 1 and an error occurs in
that row, **SQLFetch** returns SQL_ERROR.

**SQLFetch** returns the status records in row number order.

#### Descriptors and SQLFetch

The following descriptor fields are used by **SQLFetch**.

| Descriptor field | Desc. | Field in | Set through |
| --- | --- | --- | --- |
| SQL_DESC_ARRAY_SIZE | ARD | header | SQL_ATTR_ROW_ARRAY_SIZE statement attribute |
| SQL_DESC_ARRAY_STATUS_PTR | IRD | header | SQL_ATTR_ROW_STATUS_PTR statement attribute |
| SQL_DESC_BIND_OFFSET_PTR | ARD | header | SQL_ATTR_ROW_BIND_OFFSET_PTR statement attribute |
| SQL_DESC_BIND_TYPE | ARD | header | SQL_ATTR_ROW_BIND_TYPE statement attribute |
| SQL_DESC_COUNT | ARD | header | *ColumnNumber* argument of **SQLBindCol** |
| SQL_DESC_DATA_PTR | ARD | records | *TargetValuePtr* argument of **SQLBindCol** |
| SQL_DESC_INDICATOR_PTR | ARD | records | *StrLen_or_IndPtr* argument in **SQLBindCol** |
| SQL_DESC_OCTET_LENGTH | ARD | records | *BufferLength* argument in **SQLBindCol** |
| SQL_DESC_OCTET_LENGTH_PTR | ARD | records | *StrLen_or_IndPtr* argument in **SQLBindCol** |
| SQL_DESC_ROWS_PROCESSED_PTR | IRD | header | SQL_ATTR_ROWS_FETCHED_PTR statement attribute |
| SQL_DESC_TYPE | ARD | records | *TargetType* argument in **SQLBindCol** |

All descriptor fields can also be set through **SQLSetDescField**.

### SQLSetStmtAttr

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
| HY117 | Connection is suspended due to unknown transaction state. Only disconnect and read-only functions are allowed. | (DM) For more information about suspended state, see SQLEndTran Function. |
| HYC00 | Optional feature not implemented | The value specified for the argument *Attribute* was a valid ODBC statement attribute for the version of ODBC supported by the driver but was not supported by the driver. The *Attribute* argument was SQL_ATTR_ASYNC_ENABLE, and a call to **SQLGetInfo** with an *InfoType* of SQL_ASYNC_MODE returns SQL_AM_CONNECTION. The *Attribute* argument was SQL_ATTR_ENABLE_AUTO_IPD, and the value of the connection attribute SQL_ATTR_AUTO_IPD was SQL_FALSE. |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. The connection timeout period is set through **SQLSetConnectAttr**, SQL_ATTR_CONNECTION_TIMEOUT. |
| IM001 | Driver does not support this function | (DM) The driver associated with the *StatementHandle* does not support the function. |
| S1118 | Driver does not support asynchronous notification | If calling **SQLSetStmtAttr** to set SQL_ATTR_ASYNC_STMT_EVENT; asynchronous notification is not supported by the driver. |

#### Attribute table (applicable rows)

| Statement attribute | Attribute table mapping |
| --- | --- |
| SQL_ATTR_ROW_ARRAY_SIZE (ODBC 3.0) | An SQLULEN value that specifies the number of rows returned by each call to **SQLFetch** or **SQLFetchScroll**. It is also the number of rows in a bookmark array used in a bulk bookmark operation in **SQLBulkOperations**. The default value is 1. If the specified rowset size exceeds the maximum rowset size supported by the data source, the driver substitutes that value and returns SQLSTATE 01S02 (Option value changed). For more information, see Rowset Size. Setting this statement attribute sets the SQL_DESC_ARRAY_SIZE field in the ARD header. |
| SQL_ATTR_ROW_STATUS_PTR (ODBC 3.0) | An SQLUSMALLINT \* value that points to an array of SQLUSMALLINT values containing row status values after a call to **SQLFetch** or **SQLFetchScroll**. The array has as many elements as there are rows in the rowset. This statement attribute can be set to a null pointer, in which case the driver does not return row status values. This attribute can be set at any time, but the new value is not used until the next time **SQLBulkOperations**, **SQLFetch**, **SQLFetchScroll**, or **SQLSetPos** is called. For more information, see Number of Rows Fetched and Status. Setting this statement attribute sets the SQL_DESC_ARRAY_STATUS_PTR field in the IRD header. This attribute is mapped by an ODBC *2.x* driver to the *rgbRowStatus* array in a call to **SQLExtendedFetch**. |
| SQL_ATTR_ROWS_FETCHED_PTR (ODBC 3.0) | An SQLULEN \* value that points to a buffer in which to return the number of rows fetched after a call to **SQLFetch** or **SQLFetchScroll**; the number of rows affected by a bulk operation performed by a call to **SQLSetPos** with an *Operation* argument of SQL_REFRESH; or the number of rows affected by a bulk operation performed by **SQLBulkOperations**. This number includes error rows. For more information, see Number of Rows Fetched and Status. Setting this statement attribute sets the SQL_DESC_ROWS_PROCESSED_PTR field in the IRD header. If the call to **SQLFetch** or **SQLFetchScroll** that fills in the buffer pointed to by this attribute does not return SQL_SUCCESS or SQL_SUCCESS_WITH_INFO, the contents of the buffer are undefined. |

Mapping rows:

| Statement attribute | Descriptor header field | Descriptor |
| --- | --- | --- |
| SQL_ATTR_ROW_ARRAY_SIZE | SQL_DESC_ARRAY_SIZE | ARD |
| SQL_ATTR_ROW_STATUS_PTR | SQL_DESC_ARRAY_STATUS_PTR | IRD |
| SQL_ATTR_ROWS_FETCHED_PTR | SQL_DESC_ROWS_PROCESSED_PTR | IRD |

#### Host cap on the rowset size (`HY024`) — applicable reference rules

The reference leaves the maximum to the driver and requires the driver to verify
the value. Verbatim from the **SQLSetStmtAttr** page:

> | HY024 | Invalid attribute value | Given the specified *Attribute* value, an invalid value was specified in *ValuePtr*. (The Driver Manager returns this SQLSTATE only for connection and statement attributes that accept a discrete set of values, such as SQL_ATTR_ACCESS_MODE or SQL_ATTR_ASYNC_ENABLE. For all other connection and statement attributes, the driver must verify the value specified in *ValuePtr*.) The *Attribute* argument was SQL_ATTR_APP_ROW_DESC or SQL_ATTR_APP_PARAM_DESC, and *ValuePtr* was an explicitly allocated descriptor handle that is not on the same connection as the *StatementHandle* argument. |

The `SQL_ATTR_ROW_ARRAY_SIZE` attribute row (quoted above) adds: "If the
specified rowset size exceeds the maximum rowset size supported by the data
source, the driver substitutes that value and returns SQLSTATE 01S02 (Option
value changed)." That substitution is for a data-source maximum; the host cap
below is a driver memory bound and returns `HY024`, the SQLSTATE the reference
defines for an invalid value. The reference fixes no numeric maximum, so the cap
value is a documented host choice (no capture applies).

### SQLGetStmtAttr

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
| HY117 | Connection is suspended due to unknown transaction state. Only disconnect and read-only functions are allowed. | (DM) For more information about suspended state, see SQLEndTran Function. |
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

### SQLBindCol

#### Returns

SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_ERROR, or SQL_INVALID_HANDLE.

#### SQLSTATE (applicable rows)

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 07006 | Restricted data type attribute violation | (DM) The *ColumnNumber* argument was 0, and the *TargetType* argument was not SQL_C_BOOKMARK or SQL_C_VARBOOKMARK. |
| 07009 | Invalid descriptor index | The value specified for the argument *ColumnNumber* exceeded the maximum number of columns in the result set. |
| HY003 | Invalid application buffer type | The argument *TargetType* was neither a valid data type nor SQL_C_DEFAULT. |
| HY090 | Invalid string or buffer length | (DM) The value specified for the argument *BufferLength* was less than 0. (DM) The driver was an ODBC 2.*x* driver, the *ColumnNumber* argument was set to 0, and the value specified for the argument *BufferLength* was not equal to 4. |
| HYC00 | Optional feature not implemented | The driver or data source does not support the conversion specified by the combination of the *TargetType* argument and the driver-specific SQL data type of the corresponding column. The argument *ColumnNumber* was 0 and the driver does not support bookmarks. |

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

### SQLGetData

#### Returns

SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_NO_DATA, SQL_STILL_EXECUTING,
SQL_ERROR, or SQL_INVALID_HANDLE.

#### SQLSTATE (applicable rows)

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01004 | String data, right truncated | Not all of the data for the specified column, *Col_or_Param_Num*, could be retrieved in a single call to the function. SQL_NO_TOTAL or the length of the data remaining in the specified column prior to the current call to **SQLGetData** is returned in \**StrLen_or_IndPtr*. (Function returns SQL_SUCCESS_WITH_INFO.) |
| 01S07 | Fractional truncation | The data returned for one or more columns was truncated. For numeric data types, the fractional part of the number was truncated. For time, timestamp, and interval data types containing a time component, the fractional portion of the time was truncated. (Function returns SQL_SUCCESS_WITH_INFO.) |
| 07006 | Restricted data type attribute violation | The data value of a column in the result set cannot be converted to the C data type specified by the argument *TargetType*. |
| 07009 | Invalid descriptor index | The value specified for the argument *Col_or_Param_Num* was 0, and the SQL_ATTR_USE_BOOKMARKS statement attribute was set to SQL_UB_OFF. The value specified for the argument *Col_or_Param_Num* was greater than the number of columns in the result set. |
| 22002 | Indicator variable required but not supplied | *StrLen_or_IndPtr* was a null pointer and NULL data was retrieved. |
| 22003 | Numeric value out of range | Returning the numeric value (as numeric or string) for the column would have caused the whole (as opposed to fractional) part of the number to be truncated. |
| 24000 | Invalid cursor state | (DM) The function was called without first calling **SQLFetch** or **SQLFetchScroll** to position the cursor on the row of data required. (DM) The *StatementHandle* was in an executed state, but no result set was associated with the *StatementHandle*. A cursor was open on the *StatementHandle* and **SQLFetch** or **SQLFetchScroll** had been called, but the cursor was positioned before the start of the result set or after the end of the result set. |
| HY003 | Program type out of range | (DM) The argument *TargetType* was not a valid data type, SQL_C_DEFAULT, SQL_ARD_TYPE (in case of retrieving column data), or SQL_APD_TYPE (in case of retrieving parameter data). |
| HY009 | Invalid use of null pointer | (DM) The argument *TargetValuePtr* was a null pointer. |
| HY010 | Function sequence error | (DM) The specified *StatementHandle* was not in an executed state. The function was called without first calling **SQLExecDirect**, **SQLExecute** or a catalog function. |
| HY090 | Invalid string or buffer length | (DM) The value specified for argument *BufferLength* was less than 0. |
| HY109 | Invalid cursor position | The cursor was positioned (by **SQLSetPos**, **SQLFetch**, **SQLFetchScroll**, or **SQLBulkOperations**) on a row that had been deleted or could not be fetched. The cursor was a forward-only cursor, and the rowset size was greater than one. |
| HYC00 | Optional feature not implemented | The driver or data source does not support use of **SQLGetData** with multiple rows in **SQLFetchScroll**. This description does not apply to drivers that return the SQL_GD_BLOCK bitmask for the SQL_GETDATA_EXTENSIONS option in **SQLGetInfo**. |

#### Using SQLGetData (applicable rules)

- SQL_GD_BLOCK. If this option is returned by **SQLGetInfo** for the
  SQL_GETDATA_EXTENSIONS InfoType, the driver supports calls to **SQLGetData**
  when the rowset size is greater than 1 and the application can call
  **SQLSetPos** with the SQL_POSITION option to position the cursor on the
  correct row before calling **SQLGetData.**

There are two exceptions to these restrictions and a driver's ability to relax
them. First, **SQLGetData** should never be called for a forward-only cursor
when the rowset size is greater than 1. Second, if a driver supports bookmarks,
it must always support the ability to call **SQLGetData** for column 0, even if
it does not allow applications to call **SQLGetData** for other columns before
the last bound column.

### SQLGetInfo

The `SQL_GETDATA_EXTENSIONS` row, verbatim:

> | SQL_GETDATA_EXTENSIONS | 2.0 | An SQLUINTEGER bitmask enumerating extensions to **SQLGetData**. The following bitmasks are used together with the flag to determine what common extensions the driver supports for **SQLGetData**: SQL_GD_ANY_COLUMN = **SQLGetData** can be called for any unbound column, including those before the last bound column. Note that the columns must be called in order of ascending column number unless SQL_GD_ANY_ORDER is also returned. SQL_GD_ANY_ORDER = **SQLGetData** can be called for unbound columns in any order. Note that **SQLGetData** can be called only for columns after the last bound column unless SQL_GD_ANY_COLUMN is also returned. SQL_GD_BLOCK = **SQLGetData** can be called for an unbound column in any row in a block (where the rowset size is greater than 1) of data after positioning to that row with **SQLSetPos**. SQL_GD_BOUND = **SQLGetData** can be called for bound columns in addition to unbound columns. A driver cannot return this value unless it also returns SQL_GD_ANY_COLUMN. SQL_GD_OUTPUT_PARAMS = **SQLGetData** can be called to return output parameter values. For more information, see Retrieving Output Parameters Using SQLGetData. **SQLGetData** is required to return data only from unbound columns that occur after the last bound column, are called in order of increasing column number, and are not in a row in a block of rows. If a driver supports bookmarks (either fixed-length or variable-length), it must support calling **SQLGetData** on column 0. This support is required regardless of what the driver returns for a call to **SQLGetInfo** with the SQL_GETDATA_EXTENSIONS *InfoType*. |

## Host scope and rules

No capture applies. The three attributes are host state stored in the
statement's implicit descriptors; `SQLFetch` is host state plus the existing
`fetch` request (`FetchRequest { connection_id, statement_id, max_rows:
PAGE_SIZE }`). There is no wire change.

### SQL_ATTR_ROW_ARRAY_SIZE (27) — ARD `SQL_DESC_ARRAY_SIZE`

- A fresh statement reads 1. The host caps the rowset size at
  `MAX_ROW_ARRAY_SIZE = 65535` (`sdk/src/odbc/attributes.rs`), which bounds the
  per-fetch `SQLUSMALLINT` row-status array to 128 KiB. Setting a value in
  `1..=65535` succeeds, returns `SQL_SUCCESS` (no `01S02`), and stores the value
  in the ARD header `SQL_DESC_ARRAY_SIZE`. The value is read back at `SQLULEN`
  (8-byte) width.
- A value above `65535` (for example `65536`) is `SQL_ERROR`/`HY024` and leaves
  the previous value unchanged. The `SQL_ROWSET_SIZE` alias shares the same cap
  and the same `HY024` rejection. This is a host memory bound, not a data-source
  maximum, so the reference's `01S02` substitution does not apply.
- 0, a null `ValuePtr` (which is 0 through the ABI), and a negative native value
  (including `(SQLPOINTER)-1`) are `SQL_ERROR`/`HY024` and leave the previous
  value unchanged. A value with the host integer's high bit set is read as a
  negative native value and is also `HY024` (see "Conflicts").
- There is no cursor or prepared sequencing gate. The new rowset size applies to
  the next `SQLFetch`; the reference's positioning table uses the previous
  rowset size for the previous start and the new rowset size for the new fetch.
- `SQLGetStmtAttr` writes `SQLULEN` and ignores `BufferLength` and
  `StringLengthPtr`; a null `ValuePtr` writes nothing and succeeds.
- `SQLSetStmtAttrW`/`SQLGetStmtAttrW` behave identically.

### SQL_ATTR_ROW_STATUS_PTR (25) — IRD `SQL_DESC_ARRAY_STATUS_PTR`

- Any pointer, including the null pointer, is accepted and stored in the IRD
  header `SQL_DESC_ARRAY_STATUS_PTR`. The default is the null pointer.
  `SQLGetStmtAttr` reads the stored pointer at `SQLPOINTER` (8-byte) width; a
  null `ValuePtr` writes nothing and succeeds.
- The pointer is not dereferenced or validated by `SQLSetStmtAttr` or
  `SQLGetStmtAttr`. `SQLFetch` writes one `SQLUSMALLINT` per rowset element when
  the pointer is non-null; a null pointer suppresses the status write.
- There is no cursor or prepared sequencing gate. The pointer is read fresh on
  each `SQLFetch`.
- The `...W` forms behave identically.

### SQL_ATTR_ROWS_FETCHED_PTR (26) — IRD `SQL_DESC_ROWS_PROCESSED_PTR`

- Any pointer, including the null pointer, is accepted and stored in the IRD
  header `SQL_DESC_ROWS_PROCESSED_PTR`. The default is the null pointer.
  `SQLGetStmtAttr` reads the stored pointer at `SQLPOINTER` (8-byte) width; a
  null `ValuePtr` writes nothing and succeeds.
- The pointer is not dereferenced or validated by the setters. `SQLFetch` writes
  one `SQLULEN` (8-byte) count when the pointer is non-null; a null pointer
  suppresses the write.
- There is no cursor or prepared sequencing gate. The pointer is read fresh on
  each `SQLFetch`.
- The `...W` forms behave identically.

### SQLFetch rowset behavior

Let `D` be the number of rows delivered before the call (0 initially), `R` the
rowset size read from `SQL_DESC_ARRAY_SIZE`, and `L` the number of the last
result row. The next rowset starts at `D + 1` (1-based).

- If `D + 1 > L`, the fetch is `SQL_NO_DATA`, the rows-fetched buffer is set to
  0, and the status array is not written (its contents are undefined). Further
  fetches stay `SQL_NO_DATA`.
- Otherwise the fetch is `SQL_SUCCESS` (or `SQL_SUCCESS_WITH_INFO`/`SQL_ERROR`
  per the per-row rules below), and it returns `min(R, L - D)` real rows: the
  rows `D + 1 .. D + real`. The remaining `R - real` elements of the status
  array are `SQL_ROW_NOROW`. A partial rowset is `SQL_SUCCESS`, not
  `SQL_SUCCESS_WITH_INFO`.
- After the call, the current row is the **first** row of the new rowset
  (`D + 1`), not the last row written. `SQL_ATTR_ROW_NUMBER` reports `D + 1`.
  While `SQL_ATTR_ROW_ARRAY_SIZE > 1`, `SQLGetData` on that row is
  `SQL_ERROR`/`HY109`; after the rowset size is set back to 1, `SQLGetData`
  reads it (see "SQLGetData and SQL_GETDATA_EXTENSIONS").
- When no columns are bound, the fetch writes no data but still advances the
  rowset, writes the status array, and writes the rows-fetched count.
- The rowset may span buffered pages. Request the next sidecar page only when
  the rowset still needs rows and the buffered page reports `has_more`; release
  the statement's result lock before the sidecar round trip. End-of-result is
  defined by the rowset position, not by a page boundary. The `fetch` request
  keeps `max_rows = PAGE_SIZE`; the rowset size is a host-side consumption
  bound, not a wire field.
- The three rowset attributes are read once at the start of the call and are
  used for the whole rowset, including rows that arrive from a later page.

### Per-row outcomes

- A row is `SQL_ROW_SUCCESS` when every bound column converts and writes
  without a warning.
- A row is `SQL_ROW_SUCCESS_WITH_INFO` when a bound column produced a conversion
  warning (`01004` string right truncation or `01S07` fractional truncation).
  The fetch returns `SQL_SUCCESS_WITH_INFO` for the call (unless the call is
  `SQL_ERROR` per the all-error rule).
- A row is `SQL_ROW_ERROR` when a bound column produced a conversion error (for
  example `22002` indicator required, `07006` restricted conversion, or `22003`
  numeric out of range). The fetch continues with the later rows of the rowset.
- The numeric status values are the Windows SDK `sqlext.h` ODBC definitions
  (`SQL_ROW_SUCCESS` 0, `SQL_ROW_SUCCESS_WITH_INFO` 6, `SQL_ROW_ERROR` 5,
  `SQL_ROW_NOROW` 3); the reference page lists only the symbolic names.
- The rows-fetched count is the number of elements whose status is not
  `SQL_ROW_NOROW`; error rows are counted.
- If every real row in the rowset errored, the call returns `SQL_ERROR`; this
  preserves the existing single-row behavior (`R = 1` with an error row is
  `SQL_ERROR`). Otherwise, if any real row warned or errored, the call returns
  `SQL_SUCCESS_WITH_INFO`; an all-success rowset returns `SQL_SUCCESS`.
- Diagnostics get one record per row failure, in row order. `SQL_DIAG_ROW_NUMBER`
  and `SQL_DIAG_COLUMN_NUMBER` are out of scope (deferred); the SQLSTATE and
  message are recorded as today.
- The contents of a row's bound data and indicator buffers are undefined for a
  row whose status is `SQL_ROW_ERROR`; only the status value is asserted.

### Buffer addresses

The reference formula is `Bound Address + Binding Offset + ((Row Number - 1) x
Element Size)`. The host uses a 0-based row index `i` within the rowset, so the
address is:

`bound_address + (row_wise ? *offset_ptr : 0) + (i x element_size)`

- Row-wise (`SQL_ATTR_ROW_BIND_TYPE > 0`): `element_size` is the bind type for
  both the data and indicator buffers. The binding offset is added once per row,
  even when `i = 0` (the row-wise slice already applies it only in row-wise
  mode).
- Column-wise (`SQL_BIND_BY_COLUMN`, 0): the data element size is
  `BufferLength` for variable-length targets (`SQL_C_CHAR`, `SQL_C_WCHAR`,
  `SQL_C_BINARY`) and the C type's size for fixed targets (for example 4 for
  `SQL_C_SLONG`, 8 for `SQL_C_DOUBLE`/`SQL_C_SBIGINT`, 6 for `SQL_C_TYPE_DATE`,
  16 for `SQL_C_TYPE_TIMESTAMP`). The indicator element size is the host's
  `sizeof(SQLLEN)` = 8. The binding offset is 0 and is not dereferenced.
- A bound address of 0 (no indicator pointer) stays 0, so the `22002` rule still
  fires for that row.
- Conversion, NULL, truncation, and fixed-target rules are unchanged from the
  single-row fetch; they now run once per row at that row's addresses.
- `SQL_ATTR_MAX_ROWS` caps the total number of real rows across the result set.
  A rowset that reaches the limit delivers the remaining real rows, marks the
  rest `SQL_ROW_NOROW`, returns `SQL_SUCCESS` (or a per-row warning/error
  return), and the next fetch is `SQL_NO_DATA` with rows-fetched 0.

### SQLGetData and SQL_GETDATA_EXTENSIONS

- `SQLGetInfo(SQL_GETDATA_EXTENSIONS)` stays
  `SQL_GD_ANY_COLUMN | SQL_GD_ANY_ORDER` = 3. The host does **not** advertise
  `SQL_GD_BLOCK`: the reference ties that bit to `SQLSetPos` positioning, and
  `SQLGetData` says the function should never be called for a forward-only
  cursor when the rowset size is greater than 1.
- `SQLGetData` gains the reference's `HY109` gate. The executed-state checks are
  unchanged first (a never-executed/no-result statement is `HY010`; an executed
  statement with no positioned row is `24000`). Then, if the current
  `SQL_ATTR_ROW_ARRAY_SIZE` is greater than 1 and a row is positioned,
  `SQLGetData` returns `SQL_ERROR`/`HY109` ("Invalid cursor position") **before**
  the column-number and C-type checks.
- If the application sets `SQL_ATTR_ROW_ARRAY_SIZE` back to 1 after a block
  fetch, `SQLGetData` reads the current row (the first row of the last rowset)
  normally; the partial read state was reset by that fetch.
- After the `HY109` gate, the remaining errors are unchanged: a column outside
  the result set is `07009`, an unknown C type is `HY003`, a deferred C type is
  `HYC00`, and so on.

## Scenarios

Each line is a behavior the coder implements and tests; there is no capture
scenario. Classification: **reference-derived, no capture** for every line.
Each line names the planned test in parentheses.

### SQL_ATTR_ROW_ARRAY_SIZE

- `row_array_size_default` — a fresh statement reads 1 at `SQLULEN` width (`set_stmt_attr_row_array_size_through_the_dll`).
- `row_array_size_set` — set 4 succeeds and reads back 4 (`set_stmt_attr_row_array_size_through_the_dll`).
- `row_array_size_large` — set 1000 succeeds and reads back 1000 (within the cap; `set_stmt_attr_row_array_size_through_the_dll`).
- `row_array_size_above_cap` — set `65536` is `SQL_ERROR`/`HY024` and leaves the previous value unchanged; the boundary `65535` succeeds and stores (`set_stmt_attr_row_array_size_through_the_dll`; `attributes.rs::row_array_size_rejects_values_above_the_host_cap`).
- `row_array_size_zero` — set 0 or a null `ValuePtr` is `SQL_ERROR`/`HY024` and leaves the previous value (`set_stmt_attr_row_array_size_through_the_dll`; `attributes.rs::row_array_size_rejects_zero_and_negatives`).
- `row_array_size_negative` — `(SQLPOINTER)-1` is `SQL_ERROR`/`HY024`, previous unchanged (`set_stmt_attr_row_array_size_through_the_dll`).
- `row_array_size_prepared_and_open_cursor` — set while prepared and while a cursor is open succeeds (`set_stmt_attr_row_array_size_through_the_dll`).
- `row_array_size_invalid_handle` — null/stale/disconnected statement is `SQL_INVALID_HANDLE` on set and get (`set_stmt_attr_row_array_size_through_the_dll`).
- `row_array_size_get_null_output` — a null `ValuePtr` get succeeds and writes nothing (`set_stmt_attr_row_array_size_through_the_dll`).
- `row_array_size_change_between_fetches` — the value is read fresh by each `SQLFetch`; changing it changes the next rowset (`fetch_block_rowset_through_the_dll`).

### Row-status and rows-fetched pointers

- `row_status_ptr_default` — a fresh statement reads the null pointer (`set_stmt_attr_row_status_and_rows_fetched_ptr_through_the_dll`).
- `row_status_ptr_set_clear` — set an address, read it back, set null, read null (`set_stmt_attr_row_status_and_rows_fetched_ptr_through_the_dll`).
- `rows_fetched_ptr_default` — a fresh statement reads the null pointer (`set_stmt_attr_row_status_and_rows_fetched_ptr_through_the_dll`).
- `rows_fetched_ptr_set_clear` — set an address, read it back, set null, read null (`set_stmt_attr_row_status_and_rows_fetched_ptr_through_the_dll`).
- `block_ptr_attributes_no_deref` — an arbitrary non-null pointer is stored and read but never dereferenced at set/get (`set_stmt_attr_row_status_and_rows_fetched_ptr_through_the_dll`).
- `block_ptr_attributes_prepared_open_cursor` — set both while prepared and while a cursor is open succeeds (`set_stmt_attr_row_status_and_rows_fetched_ptr_through_the_dll`).
- `block_ptr_attributes_invalid_handle` — null/stale/disconnected statement is `SQL_INVALID_HANDLE` on set and get (`set_stmt_attr_row_status_and_rows_fetched_ptr_through_the_dll`).
- `block_ptr_attributes_get_null_output` — a null `ValuePtr` get succeeds and writes nothing (`set_stmt_attr_row_status_and_rows_fetched_ptr_through_the_dll`).
- `wide_set_get_block_attributes` — `SQLSetStmtAttrW`/`SQLGetStmtAttrW` produce the same results (`wide_stmt_attr_block_attributes_through_the_dll`).
- `descriptor_header_shared_storage` — an internal unit proves `SQL_ATTR_ROW_ARRAY_SIZE` is the ARD `SQL_DESC_ARRAY_SIZE` header and the two pointers are the IRD headers; `SQL_ATTR_APP_ROW_DESC` stays `HYC00` (`descriptor.rs::set_stmt_attr_and_desc_field_share_the_block_headers`).

### Buffer addresses

- `fetch_single_row_unchanged` — rowset 1 keeps today's single-row write (`fetch_block_rowset_through_the_dll`).
- `fetch_column_wise_rowset` — `R = 3` column-wise: character data stride `BufferLength`, fixed data stride the C type size, indicator stride 8; rows 1..3 land in their slots (`fetch_block_rowset_through_the_dll`).
- `fetch_row_wise_rowset` — `R = 3` row-wise: data and indicator stride `SQL_ATTR_ROW_BIND_TYPE` (`fetch_block_rowset_through_the_dll`).
- `fetch_row_wise_offset_and_rowset` — address is `bound + offset + i x BIND_TYPE` (`result_set.rs::bind_offset_applies_to_every_row`; ABI `fetch_block_rowset_through_the_dll`).
- `fetch_column_wise_offset_ignored` — a non-zero offset cell is not applied in column-wise mode (`result_set.rs::bind_offset_is_ignored_in_column_wise_mode`; ABI same).
- `fetch_fixed_target_buffer_length_ignored` — a fixed target's element size is the C type size (`result_set.rs::column_wise_element_sizes`).
- `fetch_variable_target_stride_is_buffer_length` — a character target's element size is `BufferLength` (`result_set.rs::column_wise_element_sizes`).
- `fetch_rowset_null_indicator` — a NULL cell writes `SQL_NULL_DATA` in that row's indicator slot (`fetch_block_rowset_through_the_dll`).
- `fetch_rowset_missing_indicator_row_error` — NULL with no indicator is a row error `22002`; later rows are still fetched (`fetch_block_rowset_row_errors_through_the_dll`).
- `fetch_rowset_truncation_warning_row` — a truncated character cell sets `SQL_ROW_SUCCESS_WITH_INFO` and the fetch warns `01004` (`fetch_block_rowset_row_errors_through_the_dll`).
- `fetch_rowset_conversion_error_row` — a `22003` cell sets `SQL_ROW_ERROR` and later rows are fetched (`fetch_block_rowset_row_errors_through_the_dll`).
- `fetch_no_bindings_still_writes_status` — with no bound columns the cursor advances the rowset and the status/rows-fetched buffers are written (`fetch_block_rowset_through_the_dll`).

### End of result, partial rowsets, and MAX_ROWS

- `fetch_partial_rowset_success` — a rowset overlapping the end returns `SQL_SUCCESS`; valid rows then `SQL_ROW_NOROW`; rows-fetched is the real count (`fetch_block_rowset_end_and_max_rows_through_the_dll`).
- `fetch_past_end_no_data` — a first row past the end is `SQL_NO_DATA`, rows-fetched 0; later fetches stay `SQL_NO_DATA` (`fetch_block_rowset_end_and_max_rows_through_the_dll`).
- `fetch_exact_multiple_end` — `L` a multiple of `R`: the fetch after the last full rowset is `SQL_NO_DATA` (`fetch_block_rowset_end_and_max_rows_through_the_dll`).
- `fetch_max_rows_caps_rowset` — `SQL_ATTR_MAX_ROWS` truncates the rowset, marks the rest `SQL_ROW_NOROW`, returns `SQL_SUCCESS`, and the next fetch is `SQL_NO_DATA` (`fetch_block_rowset_end_and_max_rows_through_the_dll`; `result_set.rs::max_rows_caps_a_rowset`).
- `fetch_max_rows_already_reached` — `SQL_NO_DATA`, rows-fetched 0 (`fetch_block_rowset_end_and_max_rows_through_the_dll`).
- `fetch_rowset_spans_pages` — a rowset larger than the buffered page pulls the next page only when needed and does not hold the result lock across the round trip (`statement_fetch` `fetch-batches` section; ABI when the mock page is smaller than the rowset).
- `fetch_end_by_position_not_page` — a page boundary with more rows does not end the rowset (`result_set.rs::rowset_stops_at_end_and_marks_norow`; harness).

### Row status, rows fetched, and current row

- `fetch_row_status_values` — success 0, warning 6, error 5, `SQL_ROW_NOROW` 3 (`fetch_block_rowset_row_errors_through_the_dll`).
- `fetch_rows_fetched_counts_error_rows` — error rows counted, `SQL_ROW_NOROW` not (`result_set.rs::rowset_counts_rows_fetched`; ABI same).
- `fetch_null_status_and_rows_fetched_ptrs` — null pointers suppress the writes; the fetch still succeeds (`fetch_block_rowset_through_the_dll`).
- `fetch_current_row_is_first_of_rowset` — the second rowset's current row is its first; `SQL_ATTR_ROW_NUMBER` reports it (`fetch_block_rowset_getdata_and_row_number_through_the_dll`).
- `getdata_rowset_size_gate` — while `SQL_ATTR_ROW_ARRAY_SIZE > 1` and a row is positioned, `SQLGetData` is `SQL_ERROR`/`HY109`, before the column/C-type checks (`fetch_block_rowset_getdata_and_row_number_through_the_dll`; harness `statement_fetch`; unit `result_set.rs::getdata_is_blocked_while_a_rowset_is_positioned`).
- `getdata_reads_current_row_when_rowset_is_one` — after setting `SQL_ATTR_ROW_ARRAY_SIZE` back to 1, `SQLGetData` reads the current row (the first row of the last rowset) (`fetch_block_rowset_getdata_and_row_number_through_the_dll`; harness `statement_fetch`).

### Per-row error handling

- `fetch_all_rows_error_returns_error` — every real row errored is `SQL_ERROR`; statuses all `SQL_ROW_ERROR`; rows-fetched is the real count (`fetch_block_rowset_row_errors_through_the_dll`).
- `fetch_single_row_error_stays_error` — `R = 1` with an error row is `SQL_ERROR` (same test; existing behavior preserved).
- `fetch_mixed_row_outcomes_success_with_info` — a warning or a partial error returns `SQL_SUCCESS_WITH_INFO`; all success returns `SQL_SUCCESS` (`fetch_block_rowset_row_errors_through_the_dll`).
- `fetch_invalid_handle` — null/stale/disconnected statement is `SQL_INVALID_HANDLE` (existing `statement_fetch`).

## Expected outcomes

`SQLFetch`/`SQLSetStmtAttr`/`SQLGetStmtAttr` are host-local; no capture oracle
exists. "Stored/observed" is the asserted value.

| Call | Input | Return | SQLSTATE | Stored/observed |
|---|---|---|---|---|
| SetStmtAttr(ROW_ARRAY_SIZE) | 1 | SQL_SUCCESS | — | ARD header 1; get 1 |
| SetStmtAttr(ROW_ARRAY_SIZE) | 4 | SQL_SUCCESS | — | ARD header 4; get 4 |
| SetStmtAttr(ROW_ARRAY_SIZE) | 1000 | SQL_SUCCESS | — | get 1000 at SQLULEN width (within the cap) |
| SetStmtAttr(ROW_ARRAY_SIZE) | 65535 | SQL_SUCCESS | — | get 65535 (cap boundary) |
| SetStmtAttr(ROW_ARRAY_SIZE) | 65536 | SQL_ERROR | HY024 | previous value unchanged |
| SetStmtAttr(ROW_ARRAY_SIZE) | 0 / null / -1 | SQL_ERROR | HY024 | previous value unchanged |
| GetStmtAttr(ROW_ARRAY_SIZE) | default | SQL_SUCCESS | — | 1 |
| GetStmtAttr(ROW_ARRAY_SIZE) | null output | SQL_SUCCESS | — | nothing written |
| Set/GetStmtAttr(ROW_ARRAY_SIZE) | prepared/open cursor | SQL_SUCCESS | — | stored value |
| SetStmtAttr(ROW_STATUS_PTR) | address | SQL_SUCCESS | — | IRD header stores it; get returns it |
| SetStmtAttr(ROW_STATUS_PTR) | null | SQL_SUCCESS | — | cleared (0) |
| GetStmtAttr(ROW_STATUS_PTR) | default | SQL_SUCCESS | — | null pointer |
| SetStmtAttr(ROWS_FETCHED_PTR) | address | SQL_SUCCESS | — | IRD header stores it; get returns it |
| SetStmtAttr(ROWS_FETCHED_PTR) | null | SQL_SUCCESS | — | cleared (0) |
| GetStmtAttr(ROWS_FETCHED_PTR) | default | SQL_SUCCESS | — | null pointer |
| Set/GetStmtAttr(both pointers) | null/stale/disconnected stmt | SQL_INVALID_HANDLE | — | no diagnostic, no write |
| SQLFetch | R=1, one row | SQL_SUCCESS | — | existing single-row buffers |
| SQLFetch | R=3 column-wise, 3 rows | SQL_SUCCESS | — | row i at data + i*element, indicator + i*8 |
| SQLFetch | R=3 row-wise | SQL_SUCCESS | — | row i at bound + offset + i*BIND_TYPE |
| SQLFetch | R=3, column-wise, non-zero offset cell | SQL_SUCCESS | — | offset not applied |
| SQLFetch | R=3, L=5, second fetch | SQL_SUCCESS | — | rows 4-5 valid, third NOROW; rows-fetched 2 |
| SQLFetch | first row past L | SQL_NO_DATA | — | rows-fetched 0; status undefined |
| SQLFetch | R=3, all real rows error | SQL_ERROR | row SQLSTATEs | all real statuses SQL_ROW_ERROR; rows-fetched real count |
| SQLFetch | R=1, error row | SQL_ERROR | row SQLSTATE | status SQL_ROW_ERROR (existing) |
| SQLFetch | R=3, one error + successes | SQL_SUCCESS_WITH_INFO | row SQLSTATEs | statuses ERROR/SUCCESS; later rows written |
| SQLFetch | R=3, one warning + successes | SQL_SUCCESS_WITH_INFO | 01004/01S07 | status SUCCESS_WITH_INFO/SUCCESS |
| SQLFetch | R=3, MAX_ROWS cuts to 2 | SQL_SUCCESS | — | 2 real rows, third NOROW; next fetch NO_DATA |
| SQLFetch | MAX_ROWS already reached | SQL_NO_DATA | — | rows-fetched 0 |
| SQLFetch | no bound columns, R=3 | SQL_SUCCESS | — | cursor advances 3; status/rows-fetched written |
| SQLFetch | R=3, current row | SQL_SUCCESS | — | SQL_ATTR_ROW_NUMBER = first row of the rowset |
| SQLGetData | after R=3 fetch, row positioned | SQL_ERROR | HY109 | no data written; column/C-type checks not reached |
| SQLGetData | ARRAY_SIZE back to 1, row positioned | SQL_SUCCESS | — | reads the current row (first row of the last rowset) |
| SQLGetInfo(GETDATA_EXTENSIONS) | — | SQL_SUCCESS | — | 3 (ANY_COLUMN\|ANY_ORDER); SQL_GD_BLOCK not advertised |

## ABI test plan (`sdk/abi-tests/tests/statement.rs`)

All tests use the mock sidecar and the existing fixture harness, like
`fetch_applies_bind_offset_through_the_dll`.

- `set_stmt_attr_row_array_size_through_the_dll`
  - a fresh statement gets `SQL_ATTR_ROW_ARRAY_SIZE` into `usize` as
    `SQL_SUCCESS` and 1;
  - set 4 and 1000 are `SQL_SUCCESS`; the get returns the same value;
  - set `65535` (the cap boundary) is `SQL_SUCCESS` and reads back 65535; set
    `65536` is `SQL_ERROR`, diag `HY024`, and the get still reports the previous
    value;
  - set 0, null `ValuePtr`, and `(-1isize) as SQLPOINTER` are `SQL_ERROR`, diag
    `HY024`, and the get still reports the previous value;
  - set succeeds while prepared and while a cursor is open;
  - get with a null `ValuePtr` is `SQL_SUCCESS`;
  - null, freed, and disconnected statements are `SQL_INVALID_HANDLE` for set
    and get.
- `set_stmt_attr_row_status_and_rows_fetched_ptr_through_the_dll`
  - fresh statement: each get into `*mut c_void` is `SQL_SUCCESS` and null;
  - set each to the address of a local variable, get returns the same address;
    set null, get null;
  - an arbitrary non-null pointer is stored and read without being dereferenced;
  - set succeeds while prepared and while a cursor is open;
  - get with a null `ValuePtr` is `SQL_SUCCESS`;
  - null/freed/disconnected statements are `SQL_INVALID_HANDLE` for set and get.
- `fetch_block_rowset_through_the_dll`
  - column-wise: bind an ANSI text column as an array of `R = 3` elements with
    `BufferLength` stride and an indicator array of 3 `SQLLEN`; bind a fixed
    integer column as a 3-element C array; `SQLFetch` writes rows 1..3 into the
    expected slots, indicators at `ind + 8*i`, and the status array is
    0/0/0;
  - row-wise: set `SQL_ATTR_ROW_BIND_TYPE` to the row-structure size and bind
    one data/indicator member pair; `SQLFetch` writes row i at
    `base + offset + i*BIND_TYPE`;
  - row-wise offset + rowset: set a non-zero offset cell and prove the offset is
    added to every row (including row 1);
  - column-wise offset: set a non-zero offset cell and prove it is not applied;
  - a NULL cell writes `SQL_NULL_DATA` in that row's indicator slot;
  - no bindings: the fetch succeeds and the status array is 0/0/0.
- `fetch_block_rowset_end_and_max_rows_through_the_dll`
  - `R = 3` on a 5-row result: the second fetch returns `SQL_SUCCESS` with rows
    4-5 and the third status element `SQL_ROW_NOROW`, rows-fetched 2; the third
    fetch is `SQL_NO_DATA` and rows-fetched 0;
  - `R = 3` on a 6-row result: the third fetch is `SQL_NO_DATA`;
  - `SQL_ATTR_MAX_ROWS = 5` with `R = 3`: the second fetch delivers 2 real rows
    and one NOROW, returns `SQL_SUCCESS`, and the next fetch is `SQL_NO_DATA`;
  - `SQL_ATTR_MAX_ROWS` already reached: `SQL_NO_DATA`, rows-fetched 0;
  - `R` changed between fetches: the new value sizes the next rowset;
  - null status/rows-fetched pointers suppress those writes and the fetch
    still succeeds.
- `fetch_block_rowset_row_errors_through_the_dll`
  - bind a text column with a short buffer to force `01004` on a row: status
    `SQL_ROW_SUCCESS_WITH_INFO`, fetch `SQL_SUCCESS_WITH_INFO`, later rows still
    written;
  - bind a NULL cell with no indicator to force `22002` on one row and a
    conversion error such as `22003` on another: those statuses are
    `SQL_ROW_ERROR`, the fetch returns `SQL_SUCCESS_WITH_INFO`, and later rows
    are fetched;
  - a rowset where every real row errors returns `SQL_ERROR`, with all real
    statuses `SQL_ROW_ERROR` and rows-fetched equal to the real count;
  - `R = 1` with an error row is `SQL_ERROR` (existing behavior);
  - rows-fetched counts error rows and excludes `SQL_ROW_NOROW`.
- `fetch_block_rowset_getdata_and_row_number_through_the_dll`
  - after a first `R = 3` fetch the row number is 1; after the second fetch it
    is 4 (the first row of the new rowset), not 6;
  - with `R = 3` and a row positioned, `SQLGetData` for column 1 is
    `SQL_ERROR`/`HY109`, before the column/C-type checks (a bad column number
    also yields `HY109`);
  - set `SQL_ATTR_ROW_ARRAY_SIZE` back to 1; `SQLGetData` for column 1 now
    succeeds and reads row 4's value, proving the current row is the first row
    of the last rowset;
  - after `SQL_NO_DATA`, `SQL_ATTR_ROW_NUMBER` is `SQL_ERROR`/`24000`;
  - `SQLGetInfo(SQL_GETDATA_EXTENSIONS)` still returns 3.
- `wide_stmt_attr_block_attributes_through_the_dll`
  - `SQLSetStmtAttrW`/`SQLGetStmtAttrW` for the three attributes return the same
    values as ANSI, including the `HY024` zero case and the pointer round-trips.

## Unit test plan

- `attributes.rs::row_array_size_rejects_zero_and_negatives` — 1, 4, 1000 are
  `Applied` and store the value; 0 and -1 are `InvalidValue` (`HY024`).
- `attributes.rs::row_array_size_rejects_values_above_the_host_cap` — 65535 is
  `Applied` and stores 65535; 65536 is `InvalidValue` (`HY024`) and leaves the
  previous value unchanged. `MAX_ROW_ARRAY_SIZE` is 65535.
- `attributes.rs::row_status_and_rows_fetched_ptr_are_pointer_attributes` — set
  stores an address, null clears it, and
  `value_width(SQL_ATTR_ROW_STATUS_PTR) ==
  value_width(SQL_ATTR_ROWS_FETCHED_PTR) == size_of::<SQLPOINTER>()`.
- `attributes.rs::value_widths_match_the_reference` — update: `ROW_ARRAY_SIZE`
  stays `SQLULEN`; the two pointers are `SQLPOINTER`.
- `descriptor.rs::array_size_header_defaults_and_round_trips` — the ARD header
  defaults to 1, stores 4, reads 4; the statement-attribute get reads the same
  header.
- `descriptor.rs::ird_pointer_headers_default_to_null_and_round_trip` — the IRD
  `SQL_DESC_ARRAY_STATUS_PTR` and `SQL_DESC_ROWS_PROCESSED_PTR` default null,
  store an address, read it, and clear it.
- `descriptor.rs::set_stmt_attr_and_desc_field_share_the_block_headers` — the
  statement attributes and `SQLSetDescField`/`SQLGetDescField` use one ARD
  header for `SQL_DESC_ARRAY_SIZE` and one IRD pair for the two pointers
  (internal only; `SQL_ATTR_APP_ROW_DESC` stays `HYC00`).
- `result_set.rs::bound_address_applies_the_row_index` — a 0-based row index
  multiplies the element size and adds it to the base.
- `result_set.rs::column_wise_element_sizes` — a character target uses
  `BufferLength`; a fixed target uses its C size; an indicator uses 8.
- `result_set.rs::bind_offset_applies_to_every_row` — the row-wise offset is
  added to row index 0 and to every later row.
- `result_set.rs::bind_offset_is_ignored_in_column_wise_mode` — bind type 0
  never reads the offset cell.
- `result_set.rs::rowset_stops_at_end_and_marks_norow` — a fetch that starts at
  or before the last row returns a partial rowset; one that starts past it is
  `NoData`.
- `result_set.rs::rowset_counts_rows_fetched` — error rows are counted and
  `SQL_ROW_NOROW` is not.
- `result_set.rs::max_rows_caps_a_rowset` — the limit stops the rowset, fills
  the rest with NOROW, and the next step is `NoData`.
- `info.rs::host_values_cover_the_implemented_information_types` — unchanged:
  `SQL_GETDATA_EXTENSIONS` stays 3; no `SQL_GD_BLOCK` constant is added.
- `result_set.rs::getdata_is_blocked_while_a_rowset_is_positioned` — the gate
  predicate is true when the rowset size is greater than 1 and a row is
  positioned, and false after the size returns to 1 (the FFI check and its
  SQLSTATE/ordering are covered by the ABI and harness tests).

## Existing expectations that change

- `sdk/src/odbc/attributes.rs`
  - `StatementAttributes::set`/`get` for `SQL_ATTR_ROW_ARRAY_SIZE` no longer
    substitute `01S02`; route it to the ARD header, accept `1..=65535`, and
    reject a value above `MAX_ROW_ARRAY_SIZE = 65535` (and the `SQL_ROWSET_SIZE`
    alias) with `InvalidValue` (`HY024`), leaving the stored header unchanged.
  - `SQL_ATTR_ROW_STATUS_PTR`/`SQL_ATTR_ROWS_FETCHED_PTR` no longer return
    `HYC00`; route them to the IRD headers.
  - `value_width` gains the two pointer widths.
  - `statement_unhonored_values_are_substituted` (line ~633) uses
    `SQL_ATTR_ROW_ARRAY_SIZE = 2` as its substitution example; switch it to a
    still-substituted attribute (for example `SQL_ATTR_CURSOR_TYPE` static) and
    add the array-size unit test.
  - the module doc comment (lines 9-16) says block cursors are not implemented;
    update it.
- `sdk/src/odbc/descriptor.rs` — expose the existing `array_status_ptr` and
  `rows_processed_ptr` header stores through statement-attribute accessors; add
  the header round-trip tests above. The `SQL_DESC_ARRAY_SIZE` header write
  rejects a value above `MAX_ROW_ARRAY_SIZE = 65535` with `HY092` and leaves the
  previous value unchanged: the same cap the statement-attribute path uses, but
  the descriptor write reports the SQLSTATE its own **SQLSetDescField** table
  lists (`HY092`, "the value in *\*ValuePtr* was not valid for the
  *FieldIdentifier* argument") rather than the statement-attribute path's
  `HY024` (see `docs/test-specs/phase-5/sql-set-desc-field.md`).
- `sdk/src/odbc/info.rs` / `sdk/src/odbc/mod.rs` — **no change**:
  `SQL_GETDATA_EXTENSIONS` stays 3 and no `SQL_GD_BLOCK` constant is added.
- `sdk/src/odbc/result_set.rs` — `Cursor`/`ResultSet` gain rowset stepping and
  the first-row-of-rowset current-row rule; `write_bound_columns` gains a row
  index and per-row outcomes; `Cursor::advance`/`replace_page` and the
  MAX_ROWS interaction change. The existing single-row (`R = 1`) unit tests
  stay; add the rowset tests above.
- `sdk/src/odbc/ffi/statement.rs` — `SQLFetch` loops the rowset, writes the
  status/rows-fetched buffers, and pulls pages without holding the result lock;
  `set_stmt_attr`/`get_stmt_attr` route the three attributes. `SQLGetData` gains
  the `HY109` gate: after the executed-state/`HY010`/`24000` checks, if
  `SQL_ATTR_ROW_ARRAY_SIZE > 1` and a row is positioned, return
  `SQL_ERROR`/`HY109` before the column/C-type checks.
- `sdk/src/odbc/handles/statement.rs` — `row_number()` reports the first row of
  the new rowset; the cursor needs a first-row-of-rowset position, not
  `next_row - 1`.
- `test-harness/tests/statement_attributes.rs`
  - line 96's default `get_ulen(SQL_ATTR_ROW_ARRAY_SIZE) == 1` stays;
  - lines 278-286: set 0 is still `SQL_ERROR`/`HY024`; set 2 becomes
    `SQL_SUCCESS`, and the get returns 2 instead of 1;
  - add pointer defaults/round-trips for the two new attributes;
  - `statement_row_number` (lines 496-548): the single-row expectations stay;
    add a block case where `SQL_ATTR_ROW_NUMBER` is the first row of the rowset.
- `test-harness/tests/statement_fetch.rs` — extend `statement_fetch` (the
  `fetch-batches` section) with a rowset/end/MAX_ROWS section and the
  `SQLGetData` gate: with `ARRAY_SIZE > 1` and a row positioned it is
  `SQL_ERROR`/`HY109`; after setting the size back to 1 it reads the current
  row.
- `test-harness/tests/connection_get_info.rs` — **no change**:
  `SQL_GETDATA_EXTENSIONS` stays 3.
- `sdk/abi-tests/tests/statement.rs`
  - `wide_attributes_through_the_dll` (line 4829) currently expects a null
    `ValuePtr` to be `HY024` (unchanged) and set 2 to be
    `SQL_SUCCESS_WITH_INFO`/`01S02` with get 1; set 2 becomes `SQL_SUCCESS`
    with get 2.
  - `get_diag_field_w_through_the_dll` (in `sdk/abi-tests/tests/diagnostics.rs`): the warning-only
    assertion uses `SQL_ATTR_ROW_ARRAY_SIZE = 2` as a
    substituted warning vehicle; switch it to a still-substituted attribute
    (for example `SQL_ATTR_CURSOR_TYPE` static) or assert the new success.
  - `attributes_through_the_dll` (line 3573): the single-row row-number
    expectations stay; block cases are added in the new tests.
- Documentation outside this fixture (architect/coder): the row-wise spec's
  deferred list, `docs/archive/deferred.md`'s row-wise/array entry (narrow it to array
  binding, now reference-derived), `.claude/rules/odbc-behavior.md`'s
  `SQLBindCol`/`SQLSetStmtAttr` paragraphs, and the Phase 5 ledger's deferred
  list.

## Classification

Every behavior in this spec is **reference-derived, no capture**. There is no
`ScenarioDefinition`, so no `replay`/`portability` value is added, no
`REQUIRED_SCENARIOS` entry changes, and no `PENDING_REPLAY` entry is added or
removed. The `function_baseline_replay` golden set is unchanged. This is not a
deviation from a capture; the reference is the only oracle.

| Behavior group | Scenarios | Classification | Outcome |
|---|---|---|---|
| `SQL_ATTR_ROW_ARRAY_SIZE` defaults, set, get, values, and the `65535` host cap (`HY024` above it) | `row_array_size_*` | reference-derived, no capture | exercised by `set_stmt_attr_row_array_size_through_the_dll` and the `attributes.rs` units (`row_array_size_rejects_values_above_the_host_cap`); not replayed |
| `SQL_ATTR_ROW_STATUS_PTR` / `SQL_ATTR_ROWS_FETCHED_PTR` | `row_status_ptr_*`, `rows_fetched_ptr_*`, `block_ptr_*` | reference-derived, no capture | exercised by `set_stmt_attr_row_status_and_rows_fetched_ptr_through_the_dll`; not replayed |
| Buffer addresses and rowset writes | `fetch_*_rowset*`, `fetch_*_offset*`, `fetch_fixed_*`, `fetch_variable_*` | reference-derived, no capture | exercised by `fetch_block_rowset_through_the_dll` and the `result_set.rs` units; not replayed |
| End of result, partial rowsets, MAX_ROWS | `fetch_partial_*`, `fetch_past_end_*`, `fetch_exact_*`, `fetch_max_rows_*`, `fetch_rowset_spans_pages`, `fetch_end_by_position_*` | reference-derived, no capture | exercised by `fetch_block_rowset_end_and_max_rows_through_the_dll`, the `statement_fetch` harness section, and the `result_set.rs` units; not replayed |
| Per-row status, rows-fetched, current row, `SQLGetData` gate | `fetch_row_status_*`, `fetch_rows_fetched_*`, `fetch_current_row_*`, `getdata_*` | reference-derived, no capture | exercised by `fetch_block_rowset_row_errors_through_the_dll`, `fetch_block_rowset_getdata_and_row_number_through_the_dll`, the `statement_fetch` harness section, and `result_set.rs::getdata_is_blocked_while_a_rowset_is_positioned`; not replayed |
| Wide forms | `wide_set_get_block_attributes` | reference-derived, no capture | exercised by `wide_stmt_attr_block_attributes_through_the_dll`; not replayed |
| Shared descriptor headers | `descriptor_header_shared_storage` | reference-derived, no capture | internal unit `descriptor.rs::set_stmt_attr_and_desc_field_share_the_block_headers`; not replayed (no ABI test: `SQL_ATTR_APP_ROW_DESC` stays `HYC00`) |

## Replay plan

- `DriverApi` methods needed: none new for the baseline replay. The new
  coverage lives in `sdk/abi-tests/tests/statement.rs`, the unit tests under
  `sdk/src/odbc/`, and `test-harness/tests/statement_fetch.rs`.
- Replay test location and scenario filter: none; no baseline scenario is
  added. Do not run the baseline capture tool for this task.
- `PENDING_REPLAY` entries this spec adds or removes: none.
- Assertions: the ABI tests assert return codes, SQLSTATEs, the stored
  attribute values, the status array, the rows-fetched count, and the rowset
  buffer contents at the expected addresses (column-wise element strides,
  row-wise bind type, and the row-wise offset); the unit tests assert the
  address and rowset arithmetic exactly.
- Commands: `cargo test -p flex-odbc-abi-tests -- --test-threads=1`,
  `cargo test -p flex-odbc --lib -- --test-threads=1`,
  `cargo test -p flex-odbc-test-harness --test statement_attributes --
  --test-threads=1`,
  `cargo test -p flex-odbc-test-harness --test statement_fetch --
  --test-threads=1`.

## Conflicts / pending

1. **Column-wise indicator element size — documented conflict.** The reference
   says the column-wise indicator element size is **sizeof(SQLINTEGER)** (4).
   This host uses `sizeof(SQLLEN)` = 8 because `SQLBindCol` types
   `StrLen_or_IndPtr` as `SQLLEN *` on ODBC 3.5/x64 and the existing fetch
   writes an `SQLLEN` indicator. The data element sizes follow the reference
   (variable = `BufferLength`, fixed = C type size), and the row-wise element
   size is `SQL_ATTR_ROW_BIND_TYPE` for both buffers.
2. **`SQL_GD_BLOCK` and the forward-only cursor — resolved by the reference.**
   The `SQLGetData` SQLSTATE table makes the rule explicit: `HY109` is returned
   when "The cursor was a forward-only cursor, and the rowset size was greater
   than one." The host therefore does **not** advertise `SQL_GD_BLOCK`
   (`SQL_GETDATA_EXTENSIONS` stays 3), and `SQLGetData` returns
   `SQL_ERROR`/`HY109` when `SQL_ATTR_ROW_ARRAY_SIZE > 1` and a row is
   positioned, before the column/C-type checks. Setting the rowset size back to
   1 makes `SQLGetData` read the current row (the first row of the last rowset)
   normally. `SQL_GD_BLOCK`, `SQLSetPos`, and positioning to other rows of the
   rowset stay out of scope.
3. **`SQL_ATTR_ROW_ARRAY_SIZE` value width and the host cap.** The reference
   types the value as `SQLULEN`. The host reads the ABI `ValuePtr` as a signed
   native integer, so a value with the high bit set is seen as negative and is
   `HY024`. The host additionally caps the value at `MAX_ROW_ARRAY_SIZE = 65535`
   (bounds the per-fetch `SQLUSMALLINT` status array to 128 KiB); `1..=65535` is
   stored, and a value above the cap is `SQL_ERROR`/`HY024` with the previous
   value unchanged. The reference fixes no numeric maximum and requires the
   driver to verify the value (the HY024 row), so the cap is a documented host
   choice, not a capture deviation. No capture applies.
4. **`SQL_ATTR_ROW_ARRAY_SIZE` no longer substituted.** The previous
   `SQL_SUCCESS_WITH_INFO`/`01S02` substitution for a value above 1 is removed;
   the value is honored. `01S02` stays available for the other substituted
   attributes (`CURSOR_TYPE`, `CONCURRENCY`, etc.) and for `MAX_ROWS` set on an
   open cursor.
5. **Diagnostics lack row/column numbers.** The reference sets
   `SQL_DIAG_ROW_NUMBER` and `SQL_DIAG_COLUMN_NUMBER` for per-row status
   records. This slice records the row SQLSTATE/message only; the row/column
   numbers are deferred and no test asserts them.
6. **No capture.** The queue record mandates reference-derived behavior, so the
   earlier `docs/archive/deferred.md` request for a SQL Server capture of array binding
   is superseded. The reference is the only oracle; no capture reconciliation
   is possible or required.

## Deferred / out of scope

- `SQLFetchScroll`, `SQLSetPos`, and `SQLBulkOperations`.
- `SQL_ATTR_ROW_OPERATION_PTR` and the bulk-operation status values
  (`SQL_ROW_UPDATED`, `SQL_ROW_DELETED`, `SQL_ROW_ADDED`).
- Bookmark arrays and bulk bookmark operations.
- Parameter arrays: `SQL_ATTR_PARAMSET_SIZE`, the APD/IPD status and
  rows-processed pointers, and `SQL_ATTR_PARAM_OPERATION_PTR` are implemented
  by ADR 0029 and the phase-3 contract in
  `docs/test-specs/phase-3/sql-bind-parameter.md` (host-owned attributes,
  `Parameter.values`, `OperationResponse.parameter_rows`, per-set results and
  row counts through the batch queue, per-set output parameters, and
  data-at-execution with arrays).
- `SQL_ATTR_APP_ROW_DESC`/`SQL_ATTR_APP_PARAM_DESC` explicit descriptor
  assignment (still `HYC00`).
- `SQL_DIAG_ROW_NUMBER` / `SQL_DIAG_COLUMN_NUMBER` for per-row diagnostics.
- `SQL_C_WCHAR` and wide result targets are unchanged.
- Any SQL Server capture for this slice; no wire/protocol change.

## Testing

The coder adds the ABI, unit, and harness tests with the implementation, in the
same change set: the new `sdk/abi-tests/tests/statement.rs` tests named above, the
`sdk/src/odbc/` unit tests, and the extended harness tests. This fixture adds no
baseline scenario; no capture command is run.
