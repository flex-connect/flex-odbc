# SQLParamData / SQLPutData (Phase 3)

## Reference

- SQLParamData:
  https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlparamdata-function?view=sql-server-ver17
- SQLPutData:
  https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlputdata-function?view=sql-server-ver17
- SQLBindParameter ("Passing Parameter Values"):
  https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlbindparameter-function?view=sql-server-ver17
- SQLBulkOperations ("Providing Long Data for Bulk Inserts and Updates"):
  https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlbulkoperations-function?view=sql-server-ver17
- SQLSetPos ("Updating Data Using SQLSetPos"):
  https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlsetpos-function?view=sql-server-ver17

Exports (ANSI only; no wide form is defined for either function):

```cpp
SQLRETURN SQLParamData(SQLHSTMT StatementHandle, SQLPOINTER * ValuePtrPtr);
SQLRETURN SQLPutData(SQLHSTMT StatementHandle, SQLPOINTER DataPtr, SQLLEN StrLen_or_Ind);
```

## Reference digest

Verbatim from the SQLParamData page above. Do not paraphrase.

### SQLParamData — arguments

*StatementHandle* [Input] Statement handle.

*ValuePtrPtr* [Output] Pointer to a buffer in which to return the address of
the *ParameterValuePtr* buffer specified in **SQLBindParameter** (for parameter
data) or the address of the *TargetValuePtr* buffer specified in
**SQLBindCol** (for column data), as contained in the SQL_DESC_DATA_PTR
descriptor record field.

### SQLParamData — Returns

SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_NEED_DATA, SQL_NO_DATA,
SQL_STILL_EXECUTING, SQL_ERROR, SQL_INVALID_HANDLE, or
SQL_PARAM_DATA_AVAILABLE.

### SQLParamData — SQLSTATE

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01000 | General warning | Driver-specific informational message. (Function returns SQL_SUCCESS_WITH_INFO.) |
| 07006 | Restricted data type attribute violation | The data value identified by the *ValueType* argument in **SQLBindParameter** for the bound parameter could not be converted to the data type identified by the *ParameterType* argument in **SQLBindParameter**. The data value returned for a parameter bound as SQL_PARAM_INPUT_OUTPUT or SQL_PARAM_OUTPUT could not be converted to the data type identified by the *ValueType* argument in **SQLBindParameter**. (If the data values for one or more rows could not be converted, but one or more rows were successfully returned, this function returns SQL_SUCCESS_WITH_INFO.) |
| 08S01 | Communication link failure | The communication link between the driver and the data source to which the driver was connected failed before the function completed processing. |
| 22026 | String data, length mismatch | The SQL_NEED_LONG_DATA_LEN information type in **SQLGetInfo** was "Y", and less data was sent for a long parameter (the data type was SQL_LONGVARCHAR, SQL_LONGVARBINARY, or a long data source-specific data type) than was specified with the *StrLen_or_IndPtr* argument in **SQLBindParameter**. The SQL_NEED_LONG_DATA_LEN information type in **SQLGetInfo** was "Y", and less data was sent for a long column ... than was specified in the length buffer corresponding to a column in a row of data that was added or updated with **SQLBulkOperations** or updated with **SQLSetPos**. |
| 40001 | Serialization failure | The transaction was rolled back because of a resource deadlock with another transaction. |
| 40003 | Statement completion unknown | The associated connection failed during the execution of this function, and the state of the transaction cannot be determined. |
| HY000 | General error | An error occurred for which there was no specific SQLSTATE and for which no implementation-specific SQLSTATE was defined. The error message returned by **SQLGetDiagRec** in the *\*MessageText* buffer describes the error and its cause. |
| HY001 | Memory allocation error | The driver was unable to allocate memory that is required to support execution or completion of the function. |
| HY008 | Operation canceled | Asynchronous processing was enabled for the *StatementHandle*. The function was called, and before it completed execution, **SQLCancel** or **SQLCancelHandle** was called on the *StatementHandle*; the function was then called again on the *StatementHandle*. The function was called, and before it completed execution, **SQLCancel** or **SQLCancelHandle** was called on the *StatementHandle* from a different thread in a multithread application. |
| HY010 | Function sequence error | (DM) The previous function call was not a call to **SQLExecDirect**, **SQLExecute**, **SQLBulkOperations**, or **SQLSetPos** where the return code was SQL_NEED_DATA, or the previous function call was a call to **SQLPutData**. The previous function call was a call to **SQLParamData**. (DM) An asynchronously executing function was called for the connection handle that is associated with the *StatementHandle*. This asynchronous function was still executing when the **SQLParamData** function was called. (DM) An asynchronously executing function (not this one) was called for the *StatementHandle* and was still executing when this function was called.**SQLExecute**, **SQLExecDirect**, **SQLBulkOperations**, or **SQLSetPos** was called for the *StatementHandle* and returned SQL_NEED_DATA. **SQLCancel** was called before data was sent for all data-at-execution parameters or columns. |
| HY013 | Memory management error | The function call could not be processed because the underlying memory objects could not be accessed, possibly because of low memory conditions. |
| HY117 | Connection is suspended due to unknown transaction state. Only disconnect and read-only functions are allowed. | (DM) For more information about suspended state, see [SQLEndTran Function](sqlendtran-function). |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. The connection timeout period is set through **SQLSetConnectAttr**, SQL_ATTR_CONNECTION_TIMEOUT. |
| IM001 | Driver does not support this function | (DM) The driver that corresponds to the *StatementHandle* does not support the function. |
| IM017 | Polling is disabled in asynchronous notification mode | Whenever the notification model is used, polling is disabled. |
| IM018 | **SQLCompleteAsync** has not been called to complete the previous asynchronous operation on this handle. | If the previous function call on the handle returns SQL_STILL_EXECUTING and if notification mode is enabled, **SQLCompleteAsync** must be called on the handle to do post-processing and complete the operation. |

If **SQLParamData** is called while sending data for a parameter in a SQL
statement, it can return any SQLSTATE that can be returned by the function
called to execute the statement (**SQLExecute** or **SQLExecDirect**).

### SQLParamData — SQL_NEED_DATA and completion rules (Comments, verbatim)

- "When an application calls **SQLExecute**, **SQLExecDirect**,
  **SQLBulkOperations**, or **SQLSetPos**, the driver returns SQL_NEED_DATA if
  it needs data-at-execution data. An application then calls **SQLParamData**
  to determine which data to send. If the driver requires parameter data, the
  driver returns in the *\*ValuePtrPtr* output buffer the value that the
  application put in the rowset buffer."
- "It also returns SQL_NEED_DATA, which is an indicator to the application that
  it should call **SQLPutData** to send the data."
- "After all the data has been sent for the column or parameter, the
  application calls **SQLParamData** again. If **SQLParamData** again returns
  SQL_NEED_DATA, data must be sent for another parameter or column. Therefore,
  the application again calls **SQLPutData**. If all data-at-execution data has
  been sent for all parameters or columns, then **SQLParamData** returns
  SQL_SUCCESS or SQL_SUCCESS_WITH_INFO, the value in *\*ValuePtrPtr* is
  undefined, and the SQL statement can be executed or the
  **SQLBulkOperations** or **SQLSetPos** call can be processed."
- "If **SQLParamData** supplies parameter data for a searched update or delete
  statement that does not affect any rows at the data source, the call to
  **SQLParamData** returns SQL_NO_DATA."

Verbatim from the SQLPutData page above. Do not paraphrase.

### SQLPutData — arguments

*StatementHandle* [Input] Statement handle.

*DataPtr* [Input] Pointer to a buffer containing the actual data for the
parameter or column. The data must be in the C data type specified in the
*ValueType* argument of **SQLBindParameter** (for parameter data) or the
*TargetType* argument of **SQLBindCol** (for column data).

*StrLen_or_Ind* [Input] Length of \**DataPtr*. Specifies the amount of data
sent in a call to **SQLPutData**. The amount of data can vary with each call
for a given parameter or column. *StrLen_or_Ind* is ignored unless it meets one
of the following conditions:

- *StrLen_or_Ind* is SQL_NTS, SQL_NULL_DATA, or SQL_DEFAULT_PARAM.
- The C data type specified in **SQLBindParameter** or **SQLBindCol** is
  SQL_C_CHAR or SQL_C_BINARY.
- The C data type is SQL_C_DEFAULT, and the default C data type for the
  specified SQL data type is SQL_C_CHAR or SQL_C_BINARY.

For all other types of C data, if *StrLen_or_Ind* is not SQL_NULL_DATA or
SQL_DEFAULT_PARAM, the driver assumes that the size of the \**DataPtr* buffer
is the size of the C data type specified with *ValueType* or *TargetType* and
sends the entire data value.

### SQLPutData — Returns

SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_STILL_EXECUTING, SQL_ERROR, or
SQL_INVALID_HANDLE.

### SQLPutData — SQLSTATE

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01000 | General warning | Driver-specific informational message. (Function returns SQL_SUCCESS_WITH_INFO.) |
| 01004 | String data, right truncated | String or binary data returned for an output parameter resulted in the truncation of nonblank character or non-NULL binary data. If it was a string value, it was right-truncated. (Function returns SQL_SUCCESS_WITH_INFO.) |
| 07006 | Restricted data type attribute violation | The data value identified by the *ValueType* argument in **SQLBindParameter** for the bound parameter could not be converted to the data type identified by the *ParameterType* argument in **SQLBindParameter**. |
| 07S01 | Invalid use of default parameter | A parameter value, set with **SQLBindParameter**, was SQL_DEFAULT_PARAM, and the corresponding parameter did not have a default value. |
| 08S01 | Communication link failure | The communication link between the driver and the data source to which the driver was connected failed before the function completed processing. |
| 22001 | String data, right truncation | The assignment of a character or binary value to a column resulted in the truncation of nonblank (character) or non-null (binary) characters or bytes. The SQL_NEED_LONG_DATA_LEN information type in **SQLGetInfo** was "Y", and more data was sent for a long parameter ... than was specified with the *StrLen_or_IndPtr* argument in **SQLBindParameter**. ... |
| 22003 | Numeric value out of range | The data sent for a bound numeric parameter or column caused the whole (as opposed to fractional) part of the number to be truncated when assigned to the associated table column. Returning a numeric value (as numeric or string) for one or more input/output or output parameters would have caused the whole (as opposed to fractional) part of the number to be truncated. |
| 22007 | Invalid datetime format | The data sent for a parameter or column that was bound to a date, time, or timestamp structure was, respectively, an invalid date, time, or timestamp. An input/output or output parameter was bound to a date, time, or timestamp C structure, and a value in the returned parameter was, respectively, an invalid date, time, or timestamp. (Function returns SQL_SUCCESS_WITH_INFO.) |
| 22008 | Datetime field overflow | A datetime expression computed for an input/output or output parameter resulted in a date, time, or timestamp C structure that was invalid. |
| 22012 | Division by zero | An arithmetic expression calculated for an input/output or output parameter resulted in division by zero. |
| 22015 | Interval field overflow | The data sent for an exact numeric or interval column or parameter to an interval SQL data type caused a loss of significant digits. ... |
| 22018 | Invalid character value for cast specification | The C type was an exact or approximate numeric, a datetime, or an interval data type; the SQL type of the column was a character data type; and the value in the column or parameter was not a valid literal of the bound C type. The SQL type was an exact or approximate numeric, a datetime, or an interval data type; the C type was SQL_C_CHAR; and the value in the column or parameter was not a valid literal of the bound SQL type. |
| HY000 | General error | An error occurred for which there was no specific SQLSTATE and for which no implementation-specific SQLSTATE was defined. The error message returned by **SQLGetDiagRec** in the *\*MessageText* buffer describes the error and its cause. |
| HY001 | Memory allocation error | The driver was unable to allocate memory required to support execution or completion of the function. |
| HY008 | Operation canceled | Asynchronous processing was enabled for the *StatementHandle*. The function was called, and before it completed execution, **SQLCancel** or **SQLCancelHandle** was called on the *StatementHandle*. Then the function was called again on the *StatementHandle*. The function was called, and before it completed execution, **SQLCancel** or **SQLCancelHandle** was called on the *StatementHandle* from a different thread in a multithread application. |
| HY009 | Invalid use of null pointer | (DM) The argument *DataPtr* was a null pointer, and the argument *StrLen_or_Ind* was not 0, SQL_DEFAULT_PARAM, or SQL_NULL_DATA. |
| HY010 | Function sequence error | (DM) The previous function call was not a call to **SQLPutData** or **SQLParamData**. (DM) An asynchronously executing function was called for the connection handle that is associated with the *StatementHandle*. This asynchronous function was still executing when the SQLPutData function was called. (DM) **SQLExecute**, **SQLExecDirect**, or **SQLMoreResults** was called for the *StatementHandle* and returned SQL_PARAM_DATA_AVAILABLE. This function was called before data was retrieved for all streamed parameters. (DM) An asynchronously executing function (not this one) was called for the *StatementHandle* and was still executing when this function was called. |
| HY013 | Memory management error | The function call could not be processed because the underlying memory objects could not be accessed, possibly because of low memory conditions. |
| HY019 | Non-character and non-binary data sent in pieces | **SQLPutData** was called more than once for a parameter or column, and it was not being used to send character C data to a column with a character, binary, or data source-specific data type or to send binary C data to a column with a character, binary, or data source-specific data type. |
| HY020 | Attempt to concatenate a null value | **SQLPutData** was called more than once since the call that returned SQL_NEED_DATA, and in one of those calls, the *StrLen_or_Ind* argument contained SQL_NULL_DATA or SQL_DEFAULT_PARAM. |
| HY090 | Invalid string or buffer length | The argument *DataPtr* was not a null pointer, and the argument *StrLen_or_Ind* was less than 0 but not equal to SQL_NTS or SQL_NULL_DATA. |
| HY117 | Connection is suspended due to unknown transaction state. Only disconnect and read-only functions are allowed. | (DM) For more information about suspended state, see [SQLEndTran Function](sqlendtran-function). |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. The connection timeout period is set through **SQLSetConnectAttr**, SQL_ATTR_CONNECTION_TIMEOUT. |
| IM001 | Driver does not support this function | (DM) The driver associated with the *StatementHandle* does not support the function. |
| IM017 | Polling is disabled in asynchronous notification mode | Whenever the notification model is used, polling is disabled. |
| IM018 | **SQLCompleteAsync** has not been called to complete the previous asynchronous operation on this handle. | If the previous function call on the handle returns SQL_STILL_EXECUTING and if notification mode is enabled, **SQLCompleteAsync** must be called on the handle to do post-processing and complete the operation. |

If **SQLPutData** is called while sending data for a parameter in a SQL
statement, it can return any SQLSTATE that can be returned by the function
called to execute the statement (**SQLExecute** or **SQLExecDirect**).

### SQLPutData — chunking rule (Comments, verbatim)

"An application can use **SQLPutData** to send data in parts only when sending
character C data to a column with a character, binary, or data source-specific
data type or when sending binary C data to a column with a character, binary,
or data source-specific data type. If **SQLPutData** is called more than once
under any other conditions, it returns SQL_ERROR and SQLSTATE HY019
(Non-character and non-binary data sent in pieces)."

### SQLBindParameter — Passing Parameter Values (verbatim)

"An application can pass the value for a parameter either in the
\**ParameterValuePtr* buffer or with one or more calls to **SQLPutData**.
Parameters whose data is passed with **SQLPutData** are known as
*data-at-execution* parameters. These are typically used to send data for
SQL_LONGVARBINARY and SQL_LONGVARCHAR parameters, and can be mixed with other
parameters."

1. "Calls **SQLBindParameter** for each parameter to bind buffers for the
   parameter's value (*ParameterValuePtr* argument) and length/indicator
   (*StrLen_or_IndPtr* argument). For data-at-execution parameters,
   *ParameterValuePtr* is an application-defined pointer value such as a
   parameter number or a pointer to data. The value will be returned later and
   can be used to identify the parameter."
2. "For data-at-execution parameters, the application puts the result of the
   SQL_LEN_DATA_AT_EXEC(*length*) macro (when calling an ODBC 2.0 driver) in
   the \**StrLen_or_IndPtr* buffer."
3. "Calls **SQLExecute** or **SQLExecDirect** to execute the SQL statement. ...
   If there are any data-at-execution parameters, the function returns
   SQL_NEED_DATA."
4. "Calls **SQLParamData** to retrieve the application-defined value specified
   in the *ParameterValuePtr* argument of **SQLBindParameter** for the first
   data-at-execution parameter to be processed. **SQLParamData** returns
   SQL_NEED_DATA."
5. "Calls **SQLPutData** one or more times to send data for the parameter. More
   than one call is needed if the data value is larger than the
   \**ParameterValuePtr* buffer specified in **SQLPutData**; multiple calls to
   **SQLPutData** for the same parameter are allowed only when sending
   character C data to a column with a character, binary, or data
   source-specific data type or when sending binary C data to a column with a
   character, binary, or data source-specific data type."
6. "Calls **SQLParamData** again to signal that all data has been sent for the
   parameter. If there are more data-at-execution parameters, **SQLParamData**
   returns SQL_NEED_DATA and the application-defined value for the next
   data-at-execution parameter to be processed. ... If there are no more
   data-at-execution parameters, the process is complete. If the statement was
   successfully executed, **SQLParamData** returns SQL_SUCCESS or
   SQL_SUCCESS_WITH_INFO; if the execution failed, it returns SQL_ERROR. At
   this point, **SQLParamData** can return any SQLSTATE that can be returned by
   the function that is used to execute the statement (**SQLExecDirect** or
   **SQLExecute**)."

The *StrLen_or_IndPtr* data-at-execution rows (verbatim):

- "The result of the SQL_LEN_DATA_AT_EXEC(*length*) macro. The data for the
  parameter will be sent with **SQLPutData**. If the *ParameterType* argument
  is SQL_LONGVARBINARY, SQL_LONGVARCHAR, or a long, data source-specific data
  type, and the driver returns "Y" for the SQL_NEED_LONG_DATA_LEN information
  type in **SQLGetInfo**, *length* is the number of bytes of data to be sent
  for the parameter; otherwise, *length* must be a nonnegative value and is
  ignored."
- "For example, to specify that 10,000 bytes of data will be sent with
  **SQLPutData** in one or more calls, for an SQL_LONGVARCHAR parameter, an
  application sets \**StrLen_or_IndPtr* to SQL_LEN_DATA_AT_EXEC(10000)."
- "SQL_DATA_AT_EXEC. The data for the parameter will be sent with
  **SQLPutData**. This value is used by ODBC 1.0 applications when they call
  ODBC 3.*x* drivers."

### Column data-at-execution (SQLBulkOperations, SQLSetPos, SQLParamData, SQLPutData; fetched 2026-12-24)

Verbatim from the SQLBulkOperations page ("Providing Long Data for Bulk Inserts
and Updates"):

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
   application-defined value from the \**TargetValuePtr* buffer." Note:
   "Data-at-execution columns are columns in a rowset for which data will be
   sent with SQLPutData when a row is updated or inserted with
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

Verbatim from the SQLSetPos page ("Updating Data Using SQLSetPos"):

- "An application can pass the value for a column either in the bound data
  buffer or with one or more calls to SQLPutData. Columns whose data is passed
  with SQLPutData are known as data-at-execution columns. These are commonly
  used to send data for SQL_LONGVARBINARY and SQL_LONGVARCHAR columns and can
  be mixed with other columns."
- Steps 1–5: the same as the `SQLBulkOperations` steps above with `SQLSetPos`
  in place of `SQLBulkOperations`, step 2 "Calls SQLSetPos with the Operation
  argument set to SQL_UPDATE to update the row of data. - If there are no
  data-at-execution columns, the process is complete. - If there are any
  data-at-execution columns, the function returns SQL_NEED_DATA and proceeds to
  step 3." and step 5 ending "At this point, SQLParamData can return any
  SQLSTATE that can be returned by SQLSetPos."
- Cancel/error rule and cancel sentence: same as above with `SQLSetPos` in
  place of `SQLBulkOperations`.

Verbatim from the SQLParamData page:

- "If the driver requires column data, the driver returns in the *ValuePtrPtr
  buffer the address that the column was originally bound to, as follows:
  Bound Address + Binding Offset + ((Row Number - 1) x Element Size) where
  Bound Address = address specified with TargetValuePtr in SQLBindCol; Binding
  Offset = value stored at address specified with SQL_ATTR_ROW_BIND_OFFSET_PTR;
  Row Number = the 1-based number of the row in the rowset. For single-row
  fetches, which are the default, this is 1; Element Size = the value of the
  SQL_ATTR_ROW_BIND_TYPE statement attribute for both data and length/indicator
  buffers."
- "If SQLParamData is called while sending data for a column being updated or
  added with SQLBulkOperations or being updated with SQLSetPos, it can return
  any SQLSTATE that can be returned by SQLBulkOperations or SQLSetPos."

Verbatim from the SQLPutData page:

- "SQLPutData can be called to supply data-at-execution data for two uses:
  parameter data to be used in a call to SQLExecute or SQLExecDirect, or column
  data to be used when a row is updated or added with SQLBulkOperations or is
  updated by a call to SQLSetPos."
- "If SQLPutData is called while sending data for a column being updated or
  added with SQLBulkOperations or being updated with SQLSetPos, it can return
  any SQLSTATE that can be returned by SQLBulkOperations or SQLSetPos."

## Scope of this slice

Data-at-execution input parameters and column data, host-side. The reference
values decide the behavior and SQLSTATEs; the SQL Server capture (SQLSRV32 /
driver 10.00.26100) is the oracle only for the returns and states the reference
leaves driver-defined.

- **Wire shape unchanged.** No new proto message or frame. The host collects
  each data-at-execution parameter's chunks and snapshots the assembled values
  into the existing `ExecDirectRequest.parameters` / `ExecuteRequest.parameters`
  `repeated Parameter` when the final `SQLParamData` triggers execution.
  Column chunks are likewise collected host-side and sent in the existing
  `BulkRequest` (`SQLBulkOperations`, multirow `SQLSetPos`, `SQLSetPos(SQL_ADD)`)
  or `SetPosRequest` (`SQLSetPos(SQL_UPDATE)`) on the final `SQLParamData`.
  `SQLParamData` and `SQLPutData` are host-local state transitions until then;
  only the final call sends a request.
- **ANSI only.** `SQLParamData(SQLHSTMT, SQLPOINTER*)` and
  `SQLPutData(SQLHSTMT, SQLPOINTER, SQLLEN)`. The reference defines no wide
  form.
- **Entering SQL_NEED_DATA.** `SQLExecDirect`/`SQLExecute` validates its
  bindings as today; when any bound input parameter carries the
  `SQL_DATA_AT_EXEC` (-2) or `SQL_LEN_DATA_AT_EXEC(length)` (-100 - length)
  indicator, the call returns `SQL_NEED_DATA` (99) without sending a request.
  For column data, after all whole-call validation,
  `SQLBulkOperations(SQL_ADD)`/`SQLBulkOperations(SQL_UPDATE_BY_BOOKMARK)`,
  `SQLSetPos(SQL_UPDATE)` (single-row and multirow `RowNumber = 0`), and
  `SQLSetPos(SQL_ADD)` return `SQL_NEED_DATA` without a request when any
  targeted bound column (column 1..N, not `SQL_COLUMN_IGNORE`/`SQL_NULL_DATA`,
  column 0 never) carries `SQL_DATA_AT_EXEC` or
  `SQL_LEN_DATA_AT_EXEC(length)`; no status, buffer, cursor, or
  `bulk_position_undefined` change happens until the final `SQLParamData`.
  `SQL_DELETE_BY_BOOKMARK`/`SQL_FETCH_BY_BOOKMARK`/`SQL_REFRESH`/`SQL_DELETE`/
  `SQL_POSITION` never enter `SQL_NEED_DATA` and ignore the indicator.
- **Gated entrypoints.** While the sequence is open, `SQLExecDirect`,
  `SQLExecute`, `SQLPrepare`, `SQLFetch`, `SQLGetData`, `SQLBindParameter`,
  `SQLSetStmtAttr`, `SQLCloseCursor`, and `SQLFreeHandle(SQL_HANDLE_STMT)` are
  `SQL_ERROR`/`HY010`; the free leaves the handle valid so the sequence can
  continue or be cancelled. While a statement on the connection is in
  `SQL_NEED_DATA`, `SQLSetConnectAttr`/`SQLSetConnectAttrW` are `HY010`; while
  any live statement under any connection of the environment is in
  `SQL_NEED_DATA` (or has a streamed output parameter available),
  `SQLSetEnvAttr` is `HY010` on the environment handle. `SQLParamData`,
  `SQLPutData`, and `SQLCancel` remain available. The phase-10 call-lifetime
  spec freezes the matrix.
- **Token order.** For parameters, `SQLParamData` reports, in the *ValuePtrPtr*
  output, the bound `ParameterValuePtr` token for each data-at-execution
  parameter in ascending parameter-number order. For columns, the token is the
  cell's bound address per the reference formula (`Bound Address + Binding
  Offset + ((Row Number - 1) x Element Size)`, using the host's existing
  `bound_address`/`binding_element_size` rule: row-wise stride
  `SQL_ATTR_ROW_BIND_TYPE` with binding offset; column-wise `BufferLength` for
  `SQL_C_CHAR`/`SQL_C_WCHAR`/`SQL_C_BINARY` and the C type size otherwise);
  tokens are reported row-major (ascending 1-based targeted rowset element,
  then ascending column number). The application's application-defined value
  stays in the `TargetValuePtr` buffer at the returned address. Column 0 is
  never a data-at-execution column.
- **Assembly and execution.** `SQLPutData` appends the chunk for the current
  parameter or column. Character C data may be sent in several chunks; a
  fixed-width C type may be sent only once (HY019 otherwise). `SQL_NULL_DATA`
  supplies NULL; `SQL_DEFAULT_PARAM` is `07S01` (a column has no default);
  null `DataPtr` with non-zero length is `HY009`; negative length other than
  `SQL_NTS`/`SQL_NULL_DATA` is `HY090`; data after NULL (and NULL after data)
  is `HY020`; `SQLPutData` before the token or outside a sequence is `HY010`;
  a second `SQLParamData` without `SQLPutData` is `HY010`; null `ValuePtrPtr`
  while active is `HY009`. `SQL_NEED_LONG_DATA_LEN` is `"N"`, so the macro
  length is ignored and `22001`/`22026` length checks do not apply. The
  `SQLParamData` call after the last chunk of the last parameter assembles
  every data-at-execution value into the parameter snapshot, executes through
  the existing `exec_direct`/`execute` request, and returns the execution code.
  The final column `SQLParamData` assembles every collected cell with the
  existing per-row value rules and performs the bulk or `SQLSetPos` operation,
  sending the same request as a direct call and returning that operation's
  return code (including its per-row outcomes, statuses, rows-fetched,
  bookmarks, and `bulk_position_undefined` rule). The sequence is cleared
  whether the final operation succeeds or fails.
- **Completion codes.** The final `SQLParamData` returns `SQL_SUCCESS` or
  `SQL_SUCCESS_WITH_INFO` on successful execution, the execution SQLSTATE on a
  failed execute, and `SQL_NO_DATA` for a searched update/delete that affected
  no rows (reference, verbatim above). For columns it returns the
  `SQLBulkOperations`/`SQLSetPos` return code (`SQL_SUCCESS`,
  `SQL_SUCCESS_WITH_INFO`, or `SQL_ERROR` per that operation's rules) and can
  return any SQLSTATE those functions can return.
- **Cancel.** `SQLCancel`/`SQLCancelHandle` on the statement during a column
  sequence ends it with `SQL_SUCCESS` and no request, leaving cursor state,
  current position, statuses, rows-fetched, bound buffers, and
  `bulk_position_undefined` unchanged; the application can call
  `SQLBulkOperations`/`SQLSetPos` again (reference, verbatim above).
- **Constants.** `SQL_NEED_DATA` 99, `SQL_DATA_AT_EXEC` -2,
  `SQL_LEN_DATA_AT_EXEC(length)` = `-100 - length` (offset -100).

## Scenarios

Appended to `Scenarios.Statement` in `tools/sqlserver-baseline/Scenarios/StatementScenarios.cs`
after the existing statement scenarios. New P/Invokes in `Odbc32.cs` and helpers
in `ScenarioContext.cs` (`ParamData`, `ParamDataNullOutput`, `PutData`,
`PutDataInteger`, `PutDataNullPointer`, the `valueToken` binding argument).

- `param_data_length_known_multi_chunk` - `SQL_LEN_DATA_AT_EXEC(2)` with two one-byte chunks; the final `SQLParamData` assembles `"01"` and executes.
- `param_data_unknown_length` - `SQL_DATA_AT_EXEC` with an `SQL_NTS` chunk; the final `SQLParamData` executes.
- `param_data_two_parameters_order` - two data-at-execution parameters; `SQLParamData` returns token 11 then token 22 in ascending number order, and the third call executes.
- `param_data_prepared_path` - `SQLPrepare` then `SQLExecute` returns `SQL_NEED_DATA` like the direct path; the final call executes.
- `param_data_null_value_ptr` - a null `ValuePtrPtr` output pointer (reference page silent; general rule and DM behavior).
- `param_data_zero_row_searched_dml` - a searched `UPDATE` whose data-at-execution value affects no rows; the final `SQLParamData` is `SQL_NO_DATA`.
- `param_data_wrong_state` - `SQLParamData` with no preceding `SQL_NEED_DATA` execute is `HY010`.
- `put_data_null_value` - `SQLPutData` with `SQL_NULL_DATA` supplies a NULL parameter value, and the final call executes.
- `put_data_negative_length` - a negative `StrLen_or_Ind` other than `SQL_NTS`/`SQL_NULL_DATA` is `HY090`.
- `put_data_null_data_ptr` - a null `DataPtr` with a positive length is `HY009` (DM).
- `put_data_multiple_non_character` - a second `SQLPutData` for a fixed-width `SQL_C_SLONG` parameter is `HY019`.
- `put_data_null_then_data` - data after a `SQL_NULL_DATA` chunk is `HY020` (reference; the capture differs, see Conflicts).
- `put_data_wrong_state` - `SQLPutData` with no preceding `SQLParamData`/`SQLPutData` is `HY010`.
- `put_data_insert_multi_chunk_verified` - a chunked `INSERT` into a temp table, verified by a `SELECT` that reads back `"abcdefghij"` (capture-only).

### Column data-at-execution (host-local, no capture)

These are host-local SDK conformance tests owned by the bulk and `SQLSetPos`
specs (`docs/test-specs/phase-10/sql-bulk-operations.md`,
`docs/test-specs/phase-9/sqlsetpos.md`); they pin the shared
`SQLParamData`/`SQLPutData` rules for columns. No `ScenarioDefinition`, no
`REQUIRED_SCENARIOS` name, no baseline capture.

- `bulk_operations_data_at_execution_need_data` - `SQL_ADD`/`SQL_UPDATE_BY_BOOKMARK` returns `SQL_NEED_DATA`, `SQLParamData` reports the bound `TargetValuePtr` address, `SQLPutData` supplies the value, final `SQLParamData` sends `BulkRequest` and returns its code.
- `bulk_operations_data_at_execution_multiple_columns_and_binding_offset` - row-major tokens, two columns, row-wise binding/offset token formula, column-wise element sizes, ignore/null/column 0 not DAE.
- `bulk_operations_data_at_execution_chunking_and_param_data_rules` - chunked character data, `HY019`/`07S01`/`HY009`/`HY090`/`HY020`/`HY010`, macro length ignored.
- `bulk_operations_data_at_execution_cancel_and_final_failure` - `SQLCancel` ends the sequence without state change; final failure returns the operation's code/SQLSTATE.
- `set_pos_multirow_update_data_at_execution_need_data` - multirow `SQLSetPos(SQL_UPDATE, 0)`: targeted rows only, ascending row then column, final `UPDATE_ROWS`.
- `set_pos_sql_add_alias_data_at_execution_need_data` - `SQLSetPos(SQL_ADD)` alias follows the `SQL_ADD` column flow.
- `set_pos_update_data_at_execution_need_data` - single-row `SQLSetPos(SQL_UPDATE)`: `SQL_NEED_DATA`, token, `SQLPutData`, final `SetPosRequest` and code.
- `set_pos_update_data_at_execution_multiple_columns_and_param_data_rules` - ascending column tokens; chunks and the same `SQLPutData`/`SQLParamData` rules.
- `set_pos_update_data_at_execution_cancel_and_final_failure` - cancel leaves cursor/status/buffers unchanged; final failure returns the `UPDATE` SQLSTATE.
- `set_pos_refresh_delete_and_position_ignore_data_at_execution_indicator` - `SQL_POSITION`/`SQL_REFRESH`/`SQL_DELETE` never enter `SQL_NEED_DATA`.

## Expected outcomes

| Call | Return | SQLSTATE | Match |
|---|---|---|---|
| `ExecDirect` with a data-at-execution binding | `SQL_NEED_DATA` | none | `return` |
| `Execute` with a data-at-execution binding | `SQL_NEED_DATA` | none | `return` |
| `ParamData` (first data-at-execution parameter) | `SQL_NEED_DATA` | none | `return`, `result.valuePtr` (token) |
| `ParamData` (a following data-at-execution parameter) | `SQL_NEED_DATA` | none | `return`, `result.valuePtr` (next token) |
| `PutData` chunk, character C data | `SQL_SUCCESS` | none | `return` |
| `PutData` with `SQL_NULL_DATA` | `SQL_SUCCESS` | none | `return` |
| `PutData` chunk, fixed-width C data | `SQL_SUCCESS` | none | `return` |
| `PutData` negative length | `SQL_ERROR` | `HY090` | `return`, `sql_state` |
| `PutData` null `DataPtr`, positive length | `SQL_ERROR` | `HY009` | `return`, `sql_state` |
| `PutData` second call, non-character C data | `SQL_ERROR` | `HY019` | `return`, `sql_state` |
| `PutData` after `SQL_NULL_DATA` chunk | `SQL_ERROR` | `HY020` (host; capture `SQL_NEED_DATA`) | `return`, `sql_state` |
| `ParamData`/`PutData` wrong state | `SQL_ERROR` | `HY010` | `return`, `sql_state` |
| Final `ParamData`, successful execute | `SQL_SUCCESS` | none | `return` |
| Final `ParamData`, zero-row searched DML | `SQL_NO_DATA` | none | `return`, `sql_state` |
| Final `ParamData`, failed execute | execution SQLSTATE | execution SQLSTATE | `return`, `sql_state` |
| `Fetch` after the chunked insert | `SQL_SUCCESS` | none | `return`, `result.bindings` (indicator 10, text `abcdefghij`) |
| `SQLBulkOperations`/`SQLSetPos` with a data-at-execution column | `SQL_NEED_DATA` | none | `return`, no request until final `SQLParamData` |
| Column `SQLParamData` token | `SQL_NEED_DATA` | none | `return`, `*ValuePtrPtr` = bound cell address |
| Column `SQLPutData` chunk / `SQL_NULL_DATA` | `SQL_SUCCESS` | none | `return` |
| Column `SQLPutData` `SQL_DEFAULT_PARAM` / fixed-width repeat / null pointer / negative length / after NULL | `SQL_ERROR` | `07S01` / `HY019` / `HY009` / `HY090` / `HY020` | `return`, `sql_state` |
| Column `SQLParamData`/`SQLPutData` wrong state or null `ValuePtrPtr` | `SQL_ERROR` | `HY010` / `HY009` | `return`, `sql_state` |
| Final column `SQLParamData`, operation succeeds | `SQL_SUCCESS` | none | `return`, request sent with assembled values |
| Final column `SQLParamData`, operation fails | operation return code | operation SQLSTATE | `return`, `sql_state` |

## Replay plan

- **Fixture commit.** The 14 scenarios are in `function-baselines.json` and
  `REQUIRED_SCENARIOS` (`test-harness/src/function_baselines.rs`). The replay
  catalog (`test-harness/src/function_baseline_replay.rs`) adds `SQLParamData`
  and `SQLPutData` to `KNOWN_CALLS` only, so every flex/portable scenario is
  pending until the host exports both entrypoints and the replay mapping lands.
  No scenario is added to the golden set in this commit.
- Classification and outcome for each scenario:

| Scenario | Replay / portability | Replay outcome |
|---|---|---|
| `param_data_length_known_multi_chunk` | flex / portable | pending on `SQLParamData`/`SQLPutData` (auto); host must replay green after implementation |
| `param_data_unknown_length` | flex / portable | pending on `SQLParamData`/`SQLPutData` (auto); green after implementation |
| `param_data_two_parameters_order` | flex / portable | pending on `SQLParamData`/`SQLPutData` (auto); green after implementation |
| `param_data_prepared_path` | flex / portable | pending on `SQLParamData`/`SQLPutData` (auto); green after implementation |
| `param_data_null_value_ptr` | flex / dm | not replayed (DM output-pointer screening); reference gap recorded in `docs/archive/deferred.md` |
| `param_data_zero_row_searched_dml` | flex / portable | pending on `SQLParamData`/`SQLPutData` (auto); green after implementation |
| `param_data_wrong_state` | flex / portable | pending on `SQLParamData`/`SQLPutData` (auto); green after implementation |
| `put_data_null_value` | flex / portable | pending on `SQLParamData`/`SQLPutData` (auto); green after implementation |
| `put_data_negative_length` | flex / portable | pending on `SQLParamData`/`SQLPutData` (auto); green after implementation |
| `put_data_null_data_ptr` | flex / dm | not replayed (DM `HY009`); the host may still implement the same check |
| `put_data_multiple_non_character` | flex / portable | pending on `SQLParamData`/`SQLPutData` (auto); green after implementation |
| `put_data_null_then_data` | flex / portable | explicit `PENDING_REPLAY`: capture `SQL_NEED_DATA`, reference/host `HY020` |
| `put_data_wrong_state` | flex / portable | pending on `SQLParamData`/`SQLPutData` (auto); green after implementation |
| `put_data_insert_multi_chunk_verified` | capture-only / server | not replayed (server state) |

- **`PENDING_REPLAY` entries this spec adds:** `put_data_null_then_data`, with
  the reason "capture deviation: the second SQLPutData after a SQL_NULL_DATA
  chunk returns SQL_NEED_DATA on SQLSRV32; the reference defines HY020, which
  the host follows (docs/archive/deferred.md)". The host returns `HY020`; the scenario
  stays pending against the captured `SQL_NEED_DATA` as the accepted capture
  deviation until a re-capture. All other new scenarios are pending through
  the call-coverage rule, not an explicit entry.
- **`DriverApi` methods needed:** `param_data` (returns the token written to
  `ValuePtrPtr`), `put_data` (character/binary chunk with an explicit length or
  `SQL_NTS`, a NULL chunk, and the fixed-width form), plus the existing
  `bind_parameter` (already carries an indicator value and a value pointer
  token), `exec_direct`, `prepare`, `execute`, `bind_col`, and `fetch`.
- Replay test location and scenario filter: the golden `--replay` tier over
  `function-baselines.json`; no separate file. The mock must assemble the
  chunks and substitute the parameter, or report the captured error state, for
  the green scenarios.
- Assertions: `step_matches` over the captured `match` fields (`return`,
  `sql_state`, `result.valuePtr`, and the insert scenario's
  `result.bindings`). The state-reproduction `connect` step is `role: "setup"`
  and matched only on `return`.
- **Column data-at-execution (`DEF-2026-12-22-bulk-data-at-execution-need-data`).**
  No replay scenario; host-local tests
  `bulk_operations_data_at_execution_need_data`,
  `bulk_operations_data_at_execution_multiple_columns_and_binding_offset`,
  `bulk_operations_data_at_execution_chunking_and_param_data_rules`,
  `bulk_operations_data_at_execution_cancel_and_final_failure`,
  `set_pos_multirow_update_data_at_execution_need_data`,
  `set_pos_sql_add_alias_data_at_execution_need_data` in
  `test-harness/tests/statement_bulk_operations.rs` and
  `set_pos_update_data_at_execution_need_data`,
  `set_pos_update_data_at_execution_multiple_columns_and_param_data_rules`,
  `set_pos_update_data_at_execution_cancel_and_final_failure`,
  `set_pos_refresh_delete_and_position_ignore_data_at_execution_indicator` in
  `test-harness/tests/statement_set_pos.rs`. Each uses the mock sidecar
  (`MOCK_SIDECAR_MODE=bulk`); no `ScenarioDefinition`, no `REQUIRED_SCENARIOS`
  change, no capture. Outcome: red until the host implements the column flow
  (replacing the existing `HYC00` assertions), green after implementation.
  Portability: portable (direct FFI and DM).

- **Closeout `DEF-2026-12-12-sqlparamdata-with-a-null-valueptrptr-pag`
  (null `ValuePtrPtr`, reference gap).** The SQLParamData page's SQLSTATE table
  does not name a null `ValuePtrPtr`; the general ODBC output-pointer rule makes
  it `HY009`. The host returns `SQL_ERROR`/`HY009` while the data-at-execution
  parameter or streamed-output phase is active, leaving the phase unchanged and
  sending no request, and `SQL_ERROR`/`HY010` when no such phase is active. The
  SQLSRV32 capture's `SQL_NEED_DATA` stays a reference gap in
  `param_data_null_value_ptr`, which remains `flex`/`dm` and not replayed (no
  scenario, capture, or baseline change). Existing host-local coverage:
  `sql_param_data_token_pointer_and_phase_errors` in
  `test-harness/tests/statement_streamed_output.rs` (streamed-output phase
  `HY009`, phase recovers, outside-phase `HY010`);
  `bulk_operations_data_at_execution_chunking_and_param_data_rules` in
  `test-harness/tests/statement_bulk_operations.rs` and
  `set_pos_update_data_at_execution_multiple_columns_and_param_data_rules` in
  `test-harness/tests/statement_set_pos.rs` (column data-at-execution phase);
  `param_data_twice_in_a_row_is_hy010` and
  `param_data_validation_does_not_mutate_need_data` in
  `test-harness/tests/stmt_state_conformance.rs`, and
  `execute_rejects_deferred_and_unconvertible_parameter_values` /
  `a_data_at_execution_binding_counts_as_bound_for_07002` in
  `test-harness/tests/statement_parameter_execution.rs` (parameter DAE phase
  and no-request checks). The coder adds
  `param_data_null_value_ptr_is_hy009_during_data_at_execution` in
  `test-harness/tests/statement_parameter_execution.rs`: bind a parameter with
  `SQL_DATA_AT_EXEC`, execute to `SQL_NEED_DATA`, call `SQLParamData` with a
  null `ValuePtrPtr`, assert `SQL_ERROR`/`HY009` and no new request
  (`config.reported()` unchanged), then confirm the phase is still active and
  recovers (a non-null `SQLParamData` reports the token, `SQLPutData` supplies
  the chunk, the final `SQLParamData` executes).

## Conflicts / pending

- **Null `ValuePtrPtr` — reference gap (flex/dm)
  (`DEF-2026-12-12-sqlparamdata-with-a-null-valueptrptr-pag`).** The
  SQLParamData page's SQLSTATE table does not name a null `ValuePtrPtr`; the
  general ODBC output-
  pointer rule makes it `HY009`. The SQLSRV32 capture returns `SQL_NEED_DATA`
  for `param_data_null_value_ptr`. Because the page is silent, this is a
  reference gap, not a contradiction; the scenario is flex/dm and is not
  replayed. Recorded in `docs/archive/deferred.md`.
- **`SQL_NULL_DATA` then data — capture contradiction (flex/portable).**
  SQLPutData defines `HY020` when `SQLPutData` is called more than once since
  `SQL_NEED_DATA` and one call carried `SQL_NULL_DATA`. SQLSRV32 returns
  `SQL_NEED_DATA` for the second call. The reference decides, so the host
  returns `HY020`; `put_data_null_then_data` is explicit `PENDING_REPLAY` and
  recorded in `docs/archive/deferred.md`. No other scenario is affected.
- **Reference/spec silent on the token lifetime.** The page says the final
  `SQLParamData` leaves `*ValuePtrPtr` undefined; the scenarios assert a token
  only on the `SQL_NEED_DATA` calls, never on the final call.
- **Resolved deviation (`DEF-2026-12-22-bulk-data-at-execution-need-data`).**
  The earlier `SQLBulkOperations`/`SQLSetPos` `HYC00` on a data-at-execution
  column is removed; those calls now enter the `SQL_NEED_DATA` column flow
  described above. Driver-defined choices where the reference is silent: the
  token is the host's computed bound-cell address (row-wise stride
  `SQL_ATTR_ROW_BIND_TYPE` plus bind offset; column-wise C-type or
  `BufferLength` element size), columns are reported in row-major order, and
  whole-call validation runs before `SQL_NEED_DATA` while per-row errors are
  deferred to the final `SQLParamData`. ADR 0040 decision 8 is amended by the
  implementation task.
